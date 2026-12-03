//! HV-094: Multi-Core Processing. A few worker threads that take decks' blocks (track reading,
//! key lock, stems) off the audio thread, so four Stem Decks with key lock no longer have to fit
//! one core inside the 10.7 ms period.
//!
//! Rules that keep it safe for the audio thread:
//! * The audio thread never waits for a job that has not started. It takes jobs itself from the
//!   same queue, so a worker that wakes late (or never) just means the audio thread does more,
//!   which is what a single core does today. It only waits for a job a worker is already running.
//! * The audio thread allocates nothing and takes no lock: the job table is made once; a wake-up
//!   is `Thread::unpark`.
//! * A job that panics is counted as done (the deck is left as the panic left it), so the audio
//!   thread cannot wait for ever.
//! * The workers are audio threads too: MMCSS "Pro Audio", not power-throttled, and on the audio
//!   processors (off CPU 0, where the USB controller's interrupts land). They start before those
//!   processors are chosen at start-up, so they follow them on every wake (HV-094 on the Yoga,
//!   14 Nov 2026: 4.4 % late callbacks, worst 35.5 ms, with the workers left wherever Windows
//!   put them, CPU 0 included).
//! * How long the audio thread waited for a job already running is kept (`waits`), for the soak
//!   log: a worker held up by Windows shows there. It cannot stop waiting instead: the job is
//!   writing that deck and its buffers, which the rest of the callback reads.
//! * Each job is one deck, and decks share nothing while they render, so the sound is the same
//!   as with one core (test: `multicore_renders_the_same_as_one_core`).

use std::cell::UnsafeCell;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::*};
use std::sync::Arc;
use std::thread::{self, JoinHandle};

use crate::engine::Deck;

/// The audio thread's waits for jobs already running: the longest (ns) and how many passed
/// 5 ms, since the last `take_waits`. Global so the soak can read the audio side's pool.
static WAIT_MAX_NS: AtomicU64 = AtomicU64::new(0);
static WAITS_OVER_5MS: AtomicU64 = AtomicU64::new(0);
/// Each worker's `boost_audio_thread` bits and processors once it first woke (for the log).
static WORKER_BOOST: [AtomicU64; 4] = [AtomicU64::new(u64::MAX), AtomicU64::new(u64::MAX), AtomicU64::new(u64::MAX), AtomicU64::new(u64::MAX)];

/// HV-179 circuit breaker: a wait for a worker that is already running a deck cannot be cut short (the job is writing that deck), but
/// when one lasts longer than `TRIP_NS` the pool is left alone for `BREAKER_NS`: the audio thread renders every deck itself (what one core
/// does), so the next blocks cannot wait on a worker that Windows is holding up. Times are ns since `BASE` (made with the pool, off the
/// audio thread); the audio thread only reads and writes atomics.
static BASE: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
static BREAKER_UNTIL_NS: AtomicU64 = AtomicU64::new(0);
static BREAKER_TRIPS: AtomicU64 = AtomicU64::new(0);
#[cfg(test)]
thread_local! {
    /// Blocks handed to the pool by THIS thread (a test's own: the tests run in parallel threads, so a process-wide count would also see the
    /// other tests' pools).
    static THREAD_RUNS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}
/// The longest wait that tripped the breaker (the tripping block itself is not saved: it waited this long), since the last call.
static TRIP_WAIT_NS: AtomicU64 = AtomicU64::new(0);
const TRIP_NS: u64 = 3_000_000;
/// The breaker holds the pool off only for blocks of this many decks or fewer (the four decks: M1 measured four Stem Decks with key lock
/// on one core of the Yoga at a median 1.87 ms, p99 5.0 ms against the 10.67 ms period).
const BREAKER_MAX_JOBS: usize = 4;
const BREAKER_NS: u64 = 3_000_000_000;

/// How many times the breaker has tripped since the last call (the soak log says so).
pub fn take_trips() -> u64 {
    BREAKER_TRIPS.swap(0, Relaxed)
}

/// The longest wait (ms) that tripped the breaker since the last call.
pub fn take_trip_wait() -> f64 {
    TRIP_WAIT_NS.swap(0, Relaxed) as f64 / 1e6
}

/// How many blocks THIS thread has handed to the pool (tests: a stopped deck does not make the pool run).
#[cfg(test)]
pub fn pool_runs() -> u64 {
    THREAD_RUNS.with(|c| c.get())
}

/// The longest wait (ms) and the waits over 5 ms since the last call; both start again at 0.
pub fn take_waits() -> (f64, u64) {
    (WAIT_MAX_NS.swap(0, Relaxed) as f64 / 1e6, WAITS_OVER_5MS.swap(0, Relaxed))
}

/// The workers' boost as words for the log ("worker 0: MMCSS, not throttled, CPUs 2-7"), once
/// they have woken.
pub fn describe_workers() -> String {
    let mut parts = Vec::new();
    for (i, w) in WORKER_BOOST.iter().enumerate() {
        let v = w.load(Relaxed);
        if v == u64::MAX {
            continue;
        }
        let (bits, cpus) = ((v >> 48) as u32, (v & 0xffff_ffff_ffff) as usize);
        let mut s = format!("worker {i}:");
        s += if bits & crate::sys::BOOST_MMCSS != 0 { " MMCSS Pro Audio" } else { " no MMCSS" };
        s += if bits & crate::sys::BOOST_NO_THROTTLE != 0 { ", not throttled" } else { ", may be throttled" };
        s += &if cpus != 0 { format!(", processors {}", crate::sys::cpu_list(cpus)) } else { ", any processor".to_string() };
        parts.push(s);
    }
    if parts.is_empty() { "no worker has woken yet".into() } else { parts.join("; ") }
}

/// The most workers there are (the four decks: three on workers, one on the audio thread).
pub const MAX_WORKERS: usize = 3;

/// The workers for `logical` processors and `audio_cores` physical cores for audio (0: unknown):
/// up to three by processors; capped at the audio cores less one (at least one) only when those
/// are two or fewer.
pub fn workers_for(logical: usize, audio_cores: usize) -> usize {
    let by_threads = logical.saturating_sub(2).min(MAX_WORKERS);
    if by_threads == 0 || audio_cores == 0 || audio_cores > 2 {
        return by_threads;
    }
    by_threads.min(audio_cores.saturating_sub(1).max(1))
}

/// Tests only: workers sleep this long (ms) before each job they take (a worker held up).
#[cfg(test)]
pub static TEST_STALL_MS: AtomicU64 = AtomicU64::new(0);

/// Tests only: held by a test while it stalls the workers, so two such tests never share `TEST_STALL_MS`.
#[cfg(test)]
/// A test needing both this and the allocation watch lock takes THIS one first (`rt::tests::alloc::both_locks`).
pub static STALL_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Tests only: forgets a tripped breaker and its counts (the breaker is process-wide and stays open for `BREAKER_NS`, so a test that
/// trips it more than once would otherwise find the pool held off the second time).
#[cfg(test)]
pub fn reset_breaker_for_tests() {
    BREAKER_UNTIL_NS.store(0, Relaxed);
    BREAKER_TRIPS.store(0, Relaxed);
    TRIP_WAIT_NS.store(0, Relaxed);
}

/// Most decks a block can hand over (the four decks).
pub const MAX_JOBS: usize = 8;

/// One deck's block: where its deck and its two buffers are, what to render.
#[derive(Clone, Copy)]
pub struct Job {
    pub deck: *mut Deck,
    pub buf: *mut Vec<[f32; 2]>,
    pub dry: *mut Vec<[f32; 2]>,
    pub frames: usize,
    pub sr: f64,
}

impl Job {
    const EMPTY: Job = Job { deck: std::ptr::null_mut(), buf: std::ptr::null_mut(), dry: std::ptr::null_mut(), frames: 0, sr: 0.0 };
}

struct Shared {
    /// The job table. Written only by `run` while no job is running; read by whoever claims one.
    jobs: UnsafeCell<[Job; MAX_JOBS]>,
    /// What each job's render said ("the stems join after the FX" flag).
    live: [AtomicBool; MAX_JOBS],
    /// Generation (high 32 bits) and the next job to claim (low 32 bits).
    state: AtomicU64,
    count: AtomicUsize,
    done: AtomicUsize,
    shutdown: AtomicBool,
}

// SAFETY: the job table is written only while no one can claim (see `run`); a claimed job is
// run by exactly one thread, on a deck no other job touches.
unsafe impl Sync for Shared {}
unsafe impl Send for Shared {}

/// Top bit of the claim word: while the breaker is open `run` opens the queue with it set, and a worker's claim then finds nothing, even
/// a worker that is already awake or woke on a stale park token. It is in the same word the claim swaps, so no worker can claim a job of a
/// block that was opened for the audio thread alone.
const AUDIO_ONLY: u64 = 1 << 63;

impl Shared {
    /// `audio`: the audio thread's claim (always allowed); a worker's is refused when the block is audio-only.
    fn claim(&self, audio: bool) -> Option<usize> {
        loop {
            let s = self.state.load(Acquire);
            if !audio && s & AUDIO_ONLY != 0 {
                return None;
            }
            let idx = (s & 0xffff_ffff) as usize;
            if idx >= self.count.load(Acquire) {
                return None;
            }
            if self.state.compare_exchange_weak(s, s + 1, AcqRel, Acquire).is_ok() {
                return Some(idx);
            }
        }
    }
    fn work(&self, k: usize) {
        // SAFETY: k was claimed, so the table entry is final and the deck is ours until `done`.
        let j = unsafe { (*self.jobs.get())[k] };
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            // SAFETY: the three pointers point at this deck's own deck and buffers.
            unsafe { (*j.deck).render_frames(&mut *j.buf, &mut *j.dry, j.frames, j.sr) }
        }));
        self.live[k].store(r.unwrap_or(false), Release);
        self.done.fetch_add(1, AcqRel);
    }
    fn help(&self) {
        while let Some(k) = self.claim(true) {
            self.work(k);
        }
    }

    /// A worker's turn: like `help`, but a test can hold it up after it claimed a job.
    fn help_as_worker(&self) {
        while let Some(k) = self.claim(false) {
            #[cfg(test)]
            {
                let ms = TEST_STALL_MS.load(Relaxed);
                if ms > 0 {
                    thread::sleep(std::time::Duration::from_millis(ms));
                }
            }
            self.work(k);
        }
    }
}

pub struct Pool {
    shared: Arc<Shared>,
    threads: Vec<JoinHandle<()>>,
}

impl Pool {
    /// `workers` threads (made here, off the audio thread). None when there are no cores to spare.
    pub fn new(workers: usize) -> Option<Pool> {
        if workers == 0 {
            return None;
        }
        let _ = BASE.get_or_init(std::time::Instant::now);
        let shared = Arc::new(Shared {
            jobs: UnsafeCell::new([Job::EMPTY; MAX_JOBS]),
            live: Default::default(),
            state: AtomicU64::new(0),
            count: AtomicUsize::new(0),
            done: AtomicUsize::new(0),
            shutdown: AtomicBool::new(false),
        });
        let mut threads = Vec::new();
        for i in 0..workers {
            let sh = shared.clone();
            let t = thread::Builder::new()
                .name(format!("deck worker {i}"))
                .spawn(move || {
                    // at the audio thread's priority, and on its processors once they are chosen
                    let bits = crate::sys::boost_audio_thread(u64::MAX - i as u64);
                    let mut cpus = if bits & crate::sys::BOOST_CPUS != 0 { crate::sys::audio_cpus_now() } else { 0 };
                    let mut told = false;
                    loop {
                        thread::park();
                        if sh.shutdown.load(Acquire) {
                            return;
                        }
                        crate::sys::follow_audio_cpus(&mut cpus);
                        if !told && i < WORKER_BOOST.len() {
                            told = true;
                            WORKER_BOOST[i].store(((bits as u64) << 48) | (cpus as u64 & 0xffff_ffff_ffff), Relaxed);
                        }
                        sh.help_as_worker();
                    }
                })
                .ok()?;
            threads.push(t);
        }
        Some(Pool { shared, threads })
    }

    /// How many workers to make on this computer: up to three, leaving the audio thread and the
    /// rest of the program a core; on a computer whose audio processors span only one or two
    /// physical cores, one fewer than those cores (at least one) so the audio thread keeps one
    /// (Packaging, 14 Nov 2026: the Yoga and the mini PC keep three until measured otherwise).
    /// Test runs: HARVESTA_WORKERS=<n> (0-3) sets it, to compare on the Yoga.
    pub fn default_workers() -> usize {
        if let Some(n) = std::env::var("HARVESTA_WORKERS").ok().and_then(|v| v.trim().parse::<usize>().ok()) {
            return n.min(MAX_WORKERS);
        }
        let logical = thread::available_parallelism().map(|n| n.get()).unwrap_or(1);
        workers_for(logical, crate::sys::audio_physical_cores())
    }

    /// Render the jobs, some here and some on the workers, and return when all are done.
    /// `lives[k]` is job k's result. Allocates nothing, takes no lock.
    pub fn run(&self, jobs: &[Job], lives: &mut [bool; MAX_JOBS]) {
        let n = jobs.len().min(MAX_JOBS);
        let s = &*self.shared;
        // close the queue first (a claim index no count reaches), so that a worker still looking
        // from the last block can claim nothing while the table is rewritten
        let g = ((s.state.load(Acquire) >> 32) + 1) & 0x7fff_ffff;
        s.state.store((g << 32) | 0xffff_ffff, SeqCst);
        // SAFETY: no job is running (the last `run` ended with done == count) and none can be
        // claimed; workers only read the table after claiming.
        unsafe { std::ptr::copy_nonoverlapping(jobs.as_ptr(), s.jobs.get() as *mut Job, n) };
        s.done.store(0, Release);
        s.count.store(n, Release);
        #[cfg(test)]
        THREAD_RUNS.with(|c| c.set(c.get() + 1));
        let base = BASE.get().copied();
        let now_ns = base.map_or(0, |b| b.elapsed().as_nanos() as u64);
        // the breaker is open: the workers are not woken, the audio thread takes every job (as one core)
        // (any number of decks: four Stem Decks with key lock take about half a period on one core on the Yoga, measured, M1)
        let held_off = n <= BREAKER_MAX_JOBS && base.is_some() && now_ns < BREAKER_UNTIL_NS.load(Relaxed);
        // open the queue; for an audio-only block (breaker open) a worker that is awake anyway, or woke on an old park token, claims nothing
        s.state.store((g << 32) | if held_off { AUDIO_ONLY } else { 0 }, SeqCst);
        if !held_off {
            for t in &self.threads {
                t.thread().unpark();
            }
        }
        s.help();
        // what is left is running on a worker already: wait for it (it writes that deck), and
        // keep how long that took
        let mut spins = 0u32;
        let mut t0: Option<std::time::Instant> = None;
        while s.done.load(Acquire) < n {
            if t0.is_none() {
                t0 = Some(std::time::Instant::now());
            }
            spins += 1;
            if spins < 20_000 {
                std::hint::spin_loop();
            } else {
                thread::yield_now();
            }
        }
        if let Some(t) = t0 {
            let ns = t.elapsed().as_nanos() as u64;
            WAIT_MAX_NS.fetch_max(ns, Relaxed);
            if ns > 5_000_000 {
                WAITS_OVER_5MS.fetch_add(1, Relaxed);
            }
            if ns > TRIP_NS {
                if let Some(b) = base {
                    BREAKER_UNTIL_NS.store(b.elapsed().as_nanos() as u64 + BREAKER_NS, Relaxed);
                    BREAKER_TRIPS.fetch_add(1, Relaxed);
                    TRIP_WAIT_NS.fetch_max(ns, Relaxed);
                }
            }
        }
        for k in 0..n {
            lives[k] = s.live[k].load(Acquire);
        }
    }
}

impl Drop for Pool {
    fn drop(&mut self) {
        self.shared.shutdown.store(true, Release);
        for t in &self.threads {
            t.thread().unpark();
        }
        for t in self.threads.drain(..) {
            let _ = t.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shared(count: usize) -> Shared {
        Shared {
            jobs: UnsafeCell::new([Job::EMPTY; MAX_JOBS]),
            live: Default::default(),
            state: AtomicU64::new(0),
            count: AtomicUsize::new(count),
            done: AtomicUsize::new(0),
            shutdown: AtomicBool::new(false),
        }
    }

    /// HV-179: a block opened for the audio thread alone (breaker open) can be claimed only by the audio thread, so a worker that is awake
    /// (or woke on a stale park token) can never hold the audio thread waiting.
    #[test]
    fn an_audio_only_block_can_be_claimed_only_by_the_audio_thread() {
        let sh = shared(3);
        sh.state.store((7 << 32) | AUDIO_ONLY, SeqCst);
        for _ in 0..50 {
            assert_eq!(sh.claim(false), None, "a worker claimed a job of an audio-only block");
        }
        assert_eq!(sh.claim(true), Some(0));
        assert_eq!(sh.claim(true), Some(1));
        assert_eq!(sh.claim(false), None);
        assert_eq!(sh.claim(true), Some(2));
        assert_eq!(sh.claim(true), None);
        assert_ne!(sh.state.load(Acquire) & AUDIO_ONLY, 0, "the flag stays through the claims");
    }

    #[test]
    fn an_ordinary_block_can_be_claimed_by_a_worker() {
        let sh = shared(2);
        sh.state.store(5 << 32, SeqCst);
        assert_eq!(sh.claim(false), Some(0));
        assert_eq!(sh.claim(true), Some(1));
        assert_eq!(sh.claim(false), None);
    }

    /// With the breaker open, workers kept awake by repeated unparks (the stale-token case) and slowed by a stall never run a job, and the
    /// audio thread's wait stays far below the stall.
    #[test]
    fn with_the_breaker_open_an_awake_worker_never_holds_the_audio_thread() {
        let _stall = STALL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let pool = Pool::new(2).expect("pool");
        let base = BASE.get().copied().expect("base");
        reset_breaker_for_tests();
        BREAKER_UNTIL_NS.store(base.elapsed().as_nanos() as u64 + 20_000_000_000, Relaxed);
        TEST_STALL_MS.store(200, Relaxed);
        let stop = Arc::new(AtomicBool::new(false));
        let hs: Vec<_> = pool.threads.iter().map(|t| t.thread().clone()).collect();
        let st = stop.clone();
        let kicker = thread::spawn(move || {
            while !st.load(Relaxed) {
                for h in &hs {
                    h.unpark();
                }
                thread::yield_now();
            }
        });
        let mut eng = Box::new(crate::engine::Engine::new(48_000.0));
        let (mut bufs, mut drys) = (vec![vec![[0.0f32; 2]; 64]; 3], vec![vec![[0.0f32; 2]; 64]; 3]);
        let dp = eng.decks.as_mut_ptr();
        let jobs: Vec<Job> = (0..3).map(|i| Job { deck: unsafe { dp.add(i) }, buf: &mut bufs[i], dry: &mut drys[i], frames: 64, sr: 48_000.0 }).collect();
        let mut lives = [false; MAX_JOBS];
        let _ = take_waits();
        let t = std::time::Instant::now();
        for _ in 0..20 {
            pool.run(&jobs, &mut lives);
        }
        let took = t.elapsed();
        stop.store(true, Relaxed);
        kicker.join().unwrap();
        TEST_STALL_MS.store(0, Relaxed);
        reset_breaker_for_tests();
        let (max_wait_ms, _) = take_waits();
        assert!(took.as_millis() < 150, "20 blocks took {took:?}: a worker held the audio thread (one stall is 200 ms)");
        assert!(max_wait_ms < 5.0, "the audio thread waited {max_wait_ms} ms with the breaker open");
    }
}
