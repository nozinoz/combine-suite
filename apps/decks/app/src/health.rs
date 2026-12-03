//! Health log for long sets: once a second a plain thread reads the counters the audio callback
//! keeps (atomics only, nothing else is shared with it) and appends one JSON line to
//! `logs/health-YYYYMMDD-HHMMSS.jsonl` in the app's data folder. Device loss, reopening and
//! failed track loads are written as event lines in the same file.

use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Counters updated by the audio callback (and the audio supervisor), read by the health thread.
#[derive(Default)]
pub struct Stats {
    pub callbacks: AtomicU64,
    pub frames: AtomicU64,
    /// Time spent in callbacks since the health thread last looked: sum and longest (ns).
    pub busy_sum_ns: AtomicU64,
    pub busy_max_ns: AtomicU64,
    /// HV-086: the same over the whole run (the health thread does not reset these).
    pub run_busy_sum_ns: AtomicU64,
    pub run_busy_max_ns: AtomicU64,
    /// Callbacks that took longer than their buffer's own length.
    pub late: AtomicU64,
    /// Callbacks that came more than twice a buffer length after the one before (the device
    /// was not fed in time).
    pub gaps: AtomicU64,
    /// Callbacks that came more than 1.5 buffer lengths after the one before (the stricter count
    /// the 3-hour soak is judged on), and the longest interval since the last status line (ns).
    pub gaps_short: AtomicU64,
    pub interval_max_ns: AtomicU64,
    /// HV-032: callbacks that came more than `LONG_GAP_NS` after the one before (in the 1.2.0
    /// stall of 6 Nov, an 87 ms gap came just before the DB2 stopped, the only one over 20 ms in
    /// 105 minutes), the longest of them since the health thread last looked (ns), and the
    /// callback that ended it.
    pub long_gaps: AtomicU64,
    long_gap_max_ns: AtomicU64,
    long_gap_at: AtomicU64,
    /// ... and the processors: the one the callback before the gap ended on (high half), the one
    /// the callback after it started on (low half).
    long_gap_cpu: AtomicU64,
    /// ... the cycles the audio thread ran in that gap (between the two callbacks, in its driver),
    /// and its priority after it (`sys::thread_priority`).
    long_gap_cycles: AtomicU64,
    long_gap_prio: AtomicU64,
    long_gap_qpc: AtomicU64,
    /// HV-032 (v0.4.7): the longest interval over 1.5 periods since the health thread last looked
    /// ("callback_wobble", at most one line a second), with what the thread did around it: the
    /// callback before (its wall time and its own cycles), the gap's cycles, the processors (the
    /// one the callback before ended on, high half; this one's start, low half), this callback's
    /// wall time, its priority, and the performance counter at its end (the kernel trace's clock).
    wobble_max_ns: AtomicU64,
    wobble_at: AtomicU64,
    wobble_cpu: AtomicU64,
    wobble_prev_busy_ns: AtomicU64,
    wobble_prev_cycles: AtomicU64,
    wobble_gap_cycles: AtomicU64,
    wobble_busy_ns: AtomicU64,
    wobble_prio: AtomicU64,
    wobble_qpc: AtomicU64,
    /// HV-032: callbacks that ran longer than `SLOW_NS` (86.9 ms at the stall of 6 Nov 16:39, 12 ms
    /// at most otherwise in 180 minutes), the slowest since the health thread last looked (ns), its
    /// callback number and its processors at the start (high half) and the end (low half).
    pub slow_callbacks: AtomicU64,
    slow_max_ns: AtomicU64,
    slow_at: AtomicU64,
    slow_cpu: AtomicU64,
    /// ... the cycles the thread ran in it, and its priority at its end.
    slow_cycles: AtomicU64,
    slow_prio: AtomicU64,
    slow_qpc: AtomicU64,
    /// HV-192 diagnostic: callbacks that ran past half their period, the slowest since the health
    /// thread last looked (ns), its section times (`cbmarks`), the decks playing (bit per deck) and
    /// the loops playing at that moment.
    marks_n: AtomicU64,
    marks_max_ns: AtomicU64,
    marks: [AtomicU64; crate::cbmarks::N],
    marks_decks: AtomicU64,
    marks_lanes: AtomicU64,
    /// int.62: the callback whose marks were just kept is the one `callback` is about to be told of: its thread cycles (audio.rs reads
    /// `sys::thread_cycles` before and after every callback already) are kept beside the marks: no call of its own on the audio thread.
    marks_pending: AtomicBool,
    marks_cycles: AtomicU64,
    /// The processor the previous callback ended on, and the thread's cycle count then.
    last_cpu: AtomicU32,
    last_cycles: AtomicU64,
    /// The previous callback's wall time (ns) and its own cycles.
    last_busy_ns: AtomicU64,
    last_ran_cycles: AtomicU64,
    /// HV-038: when the stream's first callback came (Unix time, ms; 0 = none yet).
    pub first_callback_ms: AtomicU64,
    pub stream_errors: AtomicU64,
    pub xruns: AtomicU64,
    /// Streams the audio supervisor's watchdog found silent (no callback for its threshold, with
    /// no error from the driver) and reopened.
    pub stalls: AtomicU64,
    /// Commands the audio thread took from the user interface.
    pub commands: AtomicU64,
    /// Replaced objects that could not be handed back (queue full) and were leaked rather than
    /// freed on the audio thread.
    pub leaked: AtomicU64,
    /// Samples that did not fit a full ring (headphone device, recorder).
    pub dropped: AtomicU64,
    /// Commands the user interface has sent that the audio thread has not taken yet (written by
    /// the user interface each frame).
    pub backlog: AtomicU64,
    /// Bytes of samples of the tracks on the decks and the Preview Player (written by the user
    /// interface each frame): memory that grows with longer tracks, not a leak.
    pub tracks_bytes: AtomicU64,
    pub rate: AtomicU32,
    pub buffer: AtomicU32,
    /// Start of the previous callback, ns since `epoch` (0 = none yet).
    last_start_ns: AtomicU64,
}

/// A callback gap this long (30 ms, almost three buffers at 512 frames and 48 kHz) gets its own
/// line in the health log ("callback_gap").
pub const LONG_GAP_NS: u64 = 30_000_000;
/// A callback that runs this long (20 ms, almost two buffers) gets its own line ("slow_callback").
pub const SLOW_NS: u64 = 20_000_000;
/// A health tick this late against its schedule gets its own line ("sampler_late"). With a callback
/// gap on another processor, it means the whole machine stopped.
pub const TICK_LATE_NS: u64 = 20_000_000;

impl Stats {
    /// HV-192 diagnostic: a callback past half its period (only these call this): relaxed stores,
    /// nothing allocated, no lock.
    pub fn slow_marks(&self, total_ns: u64, marks: &[u64; crate::cbmarks::N], decks: u64, lanes: u64) {
        self.marks_n.fetch_add(1, Relaxed);
        if total_ns > self.marks_max_ns.load(Relaxed) {
            for (a, m) in self.marks.iter().zip(marks.iter()) {
                a.store(*m, Relaxed);
            }
            self.marks_decks.store(decks, Relaxed);
            self.marks_lanes.store(lanes, Relaxed);
            self.marks_max_ns.store(total_ns, Relaxed);
            self.marks_pending.store(true, Relaxed);
        }
    }

    /// One finished callback of `frames` at `rate`: started `start_ns` after the stream's epoch,
    /// busy for `busy_ns`, on processor `cpu[0]` at its start and `cpu[1]` at its end, with the
    /// thread's cycle count (`sys::thread_cycles`) at both.
    pub fn callback(&self, frames: usize, rate: u32, start_ns: u64, busy_ns: u64, cpu: [u32; 2], cycles: [u64; 2]) {
        if self.marks_pending.swap(false, Relaxed) {
            self.marks_cycles.store(cycles[1].saturating_sub(cycles[0]), Relaxed);
        }
        self.callbacks.fetch_add(1, Relaxed);
        self.frames.fetch_add(frames as u64, Relaxed);
        self.busy_sum_ns.fetch_add(busy_ns, Relaxed);
        self.busy_max_ns.fetch_max(busy_ns, Relaxed);
        self.run_busy_sum_ns.fetch_add(busy_ns, Relaxed);
        self.run_busy_max_ns.fetch_max(busy_ns, Relaxed);
        self.buffer.store(frames as u32, Relaxed);
        self.rate.store(rate, Relaxed);
        let period_ns = frames as u64 * 1_000_000_000 / rate.max(1) as u64;
        if busy_ns > period_ns {
            self.late.fetch_add(1, Relaxed);
        }
        // the callback is the only writer of the slow_ and long_gap_ records
        if busy_ns > SLOW_NS {
            self.slow_callbacks.fetch_add(1, Relaxed);
            if busy_ns > self.slow_max_ns.load(Relaxed) {
                self.slow_at.store(self.callbacks.load(Relaxed), Relaxed);
                self.slow_cpu.store(((cpu[0] as u64) << 32) | cpu[1] as u64, Relaxed);
                self.slow_cycles.store(cycles[1].saturating_sub(cycles[0]), Relaxed);
                self.slow_prio.store(crate::sys::thread_priority(), Relaxed);
                self.slow_qpc.store(crate::sys::qpc(), Relaxed);
                self.slow_max_ns.store(busy_ns, Relaxed);
            }
        }
        let prev_cpu = self.last_cpu.swap(cpu[1], Relaxed);
        let prev_cycles = self.last_cycles.swap(cycles[1], Relaxed);
        let ran = cycles[1].saturating_sub(cycles[0]);
        let prev_busy = self.last_busy_ns.swap(busy_ns, Relaxed);
        let prev_ran = self.last_ran_cycles.swap(ran, Relaxed);
        // 0 when the driver called back on a new thread
        let gap_cycles = if prev_cycles <= cycles[0] { cycles[0] - prev_cycles } else { 0 };
        let prev = self.last_start_ns.swap(start_ns.max(1), Relaxed);
        if prev == 0 {
            // once per stream: the clock is read only here
            self.first_callback_ms.store(unix_ms(), Relaxed);
        }
        if prev != 0 && start_ns > prev {
            let gap = start_ns - prev;
            self.interval_max_ns.fetch_max(gap, Relaxed);
            if gap > 2 * period_ns {
                self.gaps.fetch_add(1, Relaxed);
            }
            if 2 * gap > 3 * period_ns {
                self.gaps_short.fetch_add(1, Relaxed);
                if gap > self.wobble_max_ns.load(Relaxed) {
                    self.wobble_at.store(self.callbacks.load(Relaxed), Relaxed);
                    self.wobble_cpu.store(((prev_cpu as u64) << 32) | cpu[0] as u64, Relaxed);
                    self.wobble_prev_busy_ns.store(prev_busy, Relaxed);
                    self.wobble_prev_cycles.store(prev_ran, Relaxed);
                    self.wobble_gap_cycles.store(gap_cycles, Relaxed);
                    self.wobble_busy_ns.store(busy_ns, Relaxed);
                    self.wobble_prio.store(crate::sys::thread_priority(), Relaxed);
                    self.wobble_qpc.store(crate::sys::qpc(), Relaxed);
                    self.wobble_max_ns.store(gap, Relaxed);
                }
            }
            if gap > LONG_GAP_NS {
                self.long_gaps.fetch_add(1, Relaxed);
                if gap > self.long_gap_max_ns.load(Relaxed) {
                    self.long_gap_at.store(self.callbacks.load(Relaxed), Relaxed);
                    self.long_gap_cpu.store(((prev_cpu as u64) << 32) | cpu[0] as u64, Relaxed);
                    self.long_gap_cycles.store(gap_cycles, Relaxed);
                    self.long_gap_prio.store(crate::sys::thread_priority(), Relaxed);
                    self.long_gap_qpc.store(crate::sys::qpc(), Relaxed);
                    self.long_gap_max_ns.store(gap, Relaxed);
                }
            }
        }
    }
    /// A new stream starts: the gap check starts over.
    pub fn new_stream(&self) {
        self.last_start_ns.store(0, Relaxed);
        self.last_cycles.store(0, Relaxed);
        self.last_busy_ns.store(0, Relaxed);
        self.last_ran_cycles.store(0, Relaxed);
        self.first_callback_ms.store(0, Relaxed);
    }
}

/// Now, as Unix time in ms (the health log's millisecond times).
pub fn unix_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// Device name and the like, kept by the audio supervisor for the log (never touched by the
/// audio callback).
#[derive(Clone, Default)]
pub struct DeviceInfo {
    pub name: String,
    pub connected: bool,
    /// The sound system ("ASIO", "WASAPI") and the output channels of the open stream.
    pub host: String,
    pub channels: u16,
}

static EVENTS: OnceLock<Mutex<Option<Sender<(String, String)>>>> = OnceLock::new();

/// Log a discrete event (device lost, reopened, track load failed ...). Does nothing until the
/// health log runs (tests). Never call it from the audio callback.
pub fn event(kind: &str, detail: &str) {
    #[cfg(test)]
    SEEN.with(|s| s.borrow_mut().push((kind.to_string(), detail.to_string())));
    if let Some(m) = EVENTS.get() {
        if let Ok(g) = m.lock() {
            if let Some(tx) = g.as_ref() {
                let _ = tx.send((kind.to_string(), detail.to_string()));
                return;
            }
        }
    }
    // the log has not started yet (the settings are read before it does): kept, and written when it starts
    // (in the tests each test thread has its own list, so the tests cannot fill each other's)
    #[cfg(test)]
    PENDING_T.with(|p| {
        let mut p = p.borrow_mut();
        if p.len() < 64 {
            p.push((kind.to_string(), detail.to_string()));
        }
    });
    #[cfg(not(test))]
    if let Ok(mut p) = PENDING.lock() {
        if p.len() < 64 {
            p.push((kind.to_string(), detail.to_string()));
        }
    }
}

#[cfg(test)]
thread_local! {
    static PENDING_T: std::cell::RefCell<Vec<(String, String)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Events from before the log started (rc.64: `settings_migrated` was lost because the settings are read
/// first), written right after its first lines.
static PENDING: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());

/// The events waiting for the log to start (tests).
#[cfg(test)]
pub fn pending_events() -> Vec<(String, String)> {
    PENDING_T.with(|p| p.borrow().clone())
}

#[cfg(test)]
thread_local! {
    /// Events logged on this thread (the tests read them; the health log does not run there).
    static SEEN: std::cell::RefCell<Vec<(String, String)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The events logged on this thread so far, taken out.
#[cfg(test)]
pub fn take_events() -> Vec<(String, String)> {
    SEEN.with(|s| std::mem::take(&mut *s.borrow_mut()))
}

/// The log folder: `logs` in the app's data folder.
pub fn log_dir() -> PathBuf {
    crate::library::data_dir().join("logs")
}

/// Start the health thread. Returns the file it writes.
pub fn start(stats: Arc<Stats>, device: Arc<Mutex<DeviceInfo>>) -> Option<PathBuf> {
    let dir = log_dir();
    std::fs::create_dir_all(&dir).ok()?;
    let (y, m, d, h, mi, s) = crate::library::local_now();
    let path = dir.join(format!("health-{y:04}{m:02}{d:02}-{h:02}{mi:02}{s:02}.jsonl"));
    let file = std::fs::OpenOptions::new().create(true).append(true).open(&path).ok()?;
    // HV-080: a crash report ends with this log's last lines
    crate::crash::set_health_log(&path);
    let (tx, rx) = std::sync::mpsc::channel();
    *EVENTS.get_or_init(|| Mutex::new(None)).lock().ok()? = Some(tx);
    let p = path.clone();
    let p2 = path.clone();
    std::thread::Builder::new()
        .name("health log".into())
        .spawn(move || {
            // HV-220: old logs go once at the start (a directory read), never while the app plays
            let (n, bytes) = prune_logs(&log_dir(), Some(&p2), LOGS_MAX_BYTES, LOGS_MAX_AGE, std::time::SystemTime::now());
            if n > 0 {
                event("logs_pruned", &format!("{n} old health logs removed ({:.1} MB): the folder is kept under {} MB and {} days", bytes as f64 / 1048576.0, LOGS_MAX_BYTES >> 20, LOGS_MAX_AGE.as_secs() / 86400));
            }
            run(file, stats, device, rx)
        })
        .ok()?;
    event("start", &format!("Harvesta v{}, health log {}", crate::version(), p.to_string_lossy()));
    // HV-032: the performance counter (the QPC in the lines below, and the kernel trace's clock)
    // against the system time, to line the two up
    let (qpc, ft) = (crate::sys::qpc(), crate::sys::precise_filetime());
    event("clock", &format!("QPC {qpc} at {} Hz is system time {ft} (FILETIME, 100 ns)", crate::sys::qpc_hz()));
    // what happened before the log started
    let early = PENDING.lock().map(|mut p| std::mem::take(&mut *p)).unwrap_or_default();
    for (k, d) in early {
        event(&k, &format!("{d} (before the log started)"));
    }
    Some(path)
}

fn run(mut file: std::fs::File, stats: Arc<Stats>, device: Arc<Mutex<DeviceInfo>>, rx: Receiver<(String, String)>) {
    let t0 = Instant::now();
    let mut next = t0 + Duration::from_secs(1);
    let mut prev_calls = 0u64;
    let mut prev_late = 0u64;
    let mut prev_long = 0u64;
    let mut prev_slow = 0u64;
    let mut prev_wobble = 0u64;
    let mut prev_marks = 0u64;
    let mut marks_cap = EventCap::new(MARKS_PER_MINUTE);
    let mut wobble_log = WobbleLog::new(WOBBLES_PER_MINUTE);
    let mut prev_faults = crate::sys::process_page_faults();
    loop {
        // events as they come, the counters once a second
        let wait = next.saturating_duration_since(Instant::now());
        match rx.recv_timeout(wait) {
            Ok((kind, detail)) => {
                let line = format!("{{\"t\":\"{}\",\"event\":\"{}\",\"detail\":\"{}\"}}\n", now_text(), esc(&kind), esc(&detail));
                let _ = file.write_all(line.as_bytes());
                continue;
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                std::thread::sleep(wait);
            }
        }
        // HV-032: how late this tick is against its schedule
        let tick_late = Instant::now().saturating_duration_since(next);
        next += Duration::from_secs(1);
        let dev = device.lock().map(|d| d.clone()).unwrap_or_default();
        // int.62: the process's page faults in the second that ended (this thread asks; the audio thread makes no call for it)
        let faults_now = crate::sys::process_page_faults();
        let page_faults = faults_now.zip(prev_faults).map(|(a, b)| a.saturating_sub(b));
        prev_faults = faults_now;
        let events = [
            ("callback_marks", callback_marks(&stats, &mut prev_marks, &mut marks_cap, page_faults)),
            ("callback_gap", long_gaps(&stats, &mut prev_long)),
            ("slow_callback", slow_callbacks(&stats, &mut prev_slow)),
            ("sampler_late", sampler_late(tick_late, crate::sys::current_processor())),
        ];
        for (kind, detail) in events {
            if let Some(detail) = detail {
                let line = format!("{{\"t\":\"{}\",\"event\":\"{kind}\",\"detail\":\"{}\"}}\n", now_text(), esc(&detail));
                let _ = file.write_all(line.as_bytes());
            }
        }
        for (kind, detail) in wobble_log.step(wobbles(&stats, &mut prev_wobble), Instant::now()) {
            let line = format!("{{\"t\":\"{}\",\"event\":\"{kind}\",\"detail\":\"{}\"}}\n", now_text(), esc(&detail));
            let _ = file.write_all(line.as_bytes());
        }
        let secs = t0.elapsed().as_secs();
        if secs % 60 == 0 {
            let _ = file.write_all(device_status_line(&stats, &dev).as_bytes());
        }
        let line = line(&stats, &dev, secs, tick_late, &mut prev_calls, &mut prev_late);
        let _ = file.write_all(line.as_bytes());
        let _ = file.flush();
    }
}

/// The callback gaps over `LONG_GAP_NS` since the last look, if there were any.
fn long_gaps(st: &Stats, prev: &mut u64) -> Option<String> {
    let n = st.long_gaps.load(Relaxed);
    let new = n - *prev;
    *prev = n;
    let max = st.long_gap_max_ns.swap(0, Relaxed);
    let at = st.long_gap_at.load(Relaxed);
    let cpu = st.long_gap_cpu.load(Relaxed);
    let thread = thread_text(st.long_gap_cycles.load(Relaxed), st.long_gap_prio.load(Relaxed), crate::sys::cpu_mhz(), "in the gap");
    let qpc = qpc_text(st.long_gap_qpc.load(Relaxed));
    (new > 0).then(|| {
        let what = if new == 1 { "1 callback came".to_string() } else { format!("{new} callbacks came") };
        format!(
            "{what} over {} ms after the one before; the longest gap {:.1} ms, before callback {at} (the one before ended on processor {}, this one started on {}); {thread}; {qpc}; {}",
            LONG_GAP_NS / 1_000_000,
            max as f64 / 1e6,
            cpu >> 32,
            cpu & 0xffff_ffff,
            crate::sys::timer_and_priority()
        )
    })
}

/// The intervals over 1.5 periods since the last look, if there were any: the longest, with what
/// the thread did around it (HV-032, sorted against the kernel trace by tools/segment_report.py).
fn wobbles(st: &Stats, prev: &mut u64) -> Option<Wobble> {
    let n = st.gaps_short.load(Relaxed);
    let new = n - *prev;
    *prev = n;
    let max = st.wobble_max_ns.swap(0, Relaxed);
    (new > 0 && max > 0).then(|| {
        let mhz = crate::sys::cpu_mhz();
        let cpu = st.wobble_cpu.load(Relaxed);
        let what = if new == 1 { "1 interval".to_string() } else { format!("{new} intervals") };
        let busy_ms = st.wobble_prev_busy_ns.load(Relaxed) as f64 / 1e6;
        let ran_ms = (mhz > 0).then(|| st.wobble_prev_cycles.load(Relaxed) as f64 / mhz as f64 / 1000.0);
        let text = format!(
            "{what} over 1.5 periods; the longest {:.2} ms, before callback {}: the callback before took {:.2} ms ({}) and ended on processor {}; {}; this one started on processor {} and took {:.2} ms; {}; {}",
            max as f64 / 1e6,
            st.wobble_at.load(Relaxed),
            st.wobble_prev_busy_ns.load(Relaxed) as f64 / 1e6,
            ran_text(st.wobble_prev_cycles.load(Relaxed), mhz, "of it"),
            cpu >> 32,
            thread_text(st.wobble_gap_cycles.load(Relaxed), st.wobble_prio.load(Relaxed), mhz, "in the gap"),
            cpu & 0xffff_ffff,
            st.wobble_busy_ns.load(Relaxed) as f64 / 1e6,
            qpc_text(st.wobble_qpc.load(Relaxed)),
            crate::sys::timer_and_priority()
        );
        Wobble { text, interval_ms: max as f64 / 1e6, busy_ms, ran_ms }
    })
}

/// A wobble found by `wobbles`: its line, and the numbers the summary of the lines left out keeps (the longest interval, the callback
/// before it, and how much of that callback the thread ran: the evidence that a long callback was the thread kept off the processor).
pub struct Wobble {
    pub text: String,
    pub interval_ms: f64,
    pub busy_ms: f64,
    pub ran_ms: Option<f64>,
}

/// callback_wobble in the log: the first minute in full, then at most `max` lines a minute; the lines left out are kept as numbers and said
/// in ONE summary line a minute (their count and the spread of the interval, of the callback before it, and of what the thread ran of it).
pub struct WobbleLog {
    cap: EventCap,
    start: Option<Instant>,
    summary_from: Option<Instant>,
    held: Vec<(f64, f64, Option<f64>)>,
}

impl WobbleLog {
    pub fn new(max: u32) -> WobbleLog {
        WobbleLog { cap: EventCap::new(max), start: None, summary_from: None, held: Vec::new() }
    }

    /// What to write now for the wobble found this second (if any): nothing, its line, and/or the summary of the minute that ended.
    pub fn step(&mut self, w: Option<Wobble>, now: Instant) -> Vec<(&'static str, String)> {
        let start = *self.start.get_or_insert(now);
        let from = *self.summary_from.get_or_insert(now);
        let mut out = Vec::new();
        if let Some(w) = w {
            if now.duration_since(start) < Duration::from_secs(60) || self.cap.allow(now).0 {
                out.push(("callback_wobble", w.text));
            } else {
                self.held.push((w.interval_ms, w.busy_ms, w.ran_ms));
            }
        }
        if now.duration_since(from) >= Duration::from_secs(60) {
            self.summary_from = Some(now);
            if !self.held.is_empty() {
                out.push(("callback_wobble_summary", self.summary()));
                self.held.clear();
            }
        }
        out
    }

    fn summary(&self) -> String {
        let spread = |mut v: Vec<f64>| -> String {
            if v.is_empty() {
                return "not measured".to_string();
            }
            v.sort_by(|a, b| a.total_cmp(b));
            format!("{:.2} / {:.2} / {:.2} ms", v[0], v[v.len() / 2], v[v.len() - 1])
        };
        format!(
            "{} more callback_wobble lines in the last minute were not written (after the first minute at most {WOBBLES_PER_MINUTE} a minute); min / median / max of their longest interval {}; of the callback before it {}; of what the thread ran of that callback {}",
            self.held.len(),
            spread(self.held.iter().map(|h| h.0).collect()),
            spread(self.held.iter().map(|h| h.1).collect()),
            spread(self.held.iter().filter_map(|h| h.2).collect()),
        )
    }
}

/// "ended at QPC n (f Hz)": the performance counter at the end of the callback, the clock of the
/// kernel trace.
fn qpc_text(qpc: u64) -> String {
    format!("ended at QPC {qpc} ({} Hz)", crate::sys::qpc_hz())
}

/// "the thread ran 1.2 ms of it" without the priority.
fn ran_text(cycles: u64, mhz: u32, when: &str) -> String {
    let t = thread_text(cycles, 0, mhz, when);
    t.split(", at priority").next().unwrap_or(&t).trim_start_matches("the thread ").to_string()
}

/// HV-032: what the audio thread did in a gap or a slow callback: the time it ran on a processor
/// (its cycles at `mhz`, the processor's rated clock; raw cycles when that is not known), and its
/// priority after (kernel 0–31 in the high half of `prio`, the priority level in the low).
fn thread_text(cycles: u64, prio: u64, mhz: u32, when: &str) -> String {
    let ran = if mhz > 0 { format!("{:.1} ms", cycles as f64 / mhz as f64 / 1000.0) } else { format!("{:.1} million cycles", cycles as f64 / 1e6) };
    format!("the thread ran {ran} {when}, at priority {} (level {})", (prio >> 32) as u32 as i32, prio as u32 as i32)
}

/// At most this many "callback_marks" lines a minute (the rest are counted and said once): with
/// about 330 bytes a line that is 0.6 MB an hour at most, inside the 2 MB an hour of the health log.
pub const MARKS_PER_MINUTE: u32 = 30;
/// callback_wobble lines a minute after the first minute (~407 bytes each: at most ~146 KB an hour; the int.61 gate logs had ~10 a minute,
/// ~240 KB an hour). The rest are summarised once a minute (`WobbleLog`).
pub const WOBBLES_PER_MINUTE: u32 = 6;

/// A cap on how often a kind of line is written: `max` a minute, then one line saying how many more.
pub struct EventCap {
    max: u32,
    window: Option<Instant>,
    used: u32,
    over: u32,
}

impl EventCap {
    pub fn new(max: u32) -> EventCap {
        EventCap { max, window: None, used: 0, over: 0 }
    }
    /// Whether a line may be written at `now`, and how many were held back in the minute that has just ended.
    pub fn allow(&mut self, now: Instant) -> (bool, u32) {
        let mut held = 0;
        if self.window.is_none_or(|w| now.duration_since(w) >= Duration::from_secs(60)) {
            held = self.over;
            self.window = Some(now);
            self.used = 0;
            self.over = 0;
        }
        if self.used < self.max {
            self.used += 1;
            (true, held)
        } else {
            self.over += 1;
            (false, held)
        }
    }
}

/// HV-192 diagnostic: the slowest callback past half its period since the last look, with where its time went.
fn callback_marks(st: &Stats, prev: &mut u64, cap: &mut EventCap, page_faults: Option<u64>) -> Option<String> {
    let n = st.marks_n.load(Relaxed);
    let new = n - *prev;
    *prev = n;
    let total = st.marks_max_ns.swap(0, Relaxed);
    if new == 0 {
        return None;
    }
    let (ok, held) = cap.allow(Instant::now());
    if !ok {
        return None;
    }
    let mut marks = [0u64; crate::cbmarks::N];
    for (m, a) in marks.iter_mut().zip(st.marks.iter()) {
        *m = a.load(Relaxed);
    }
    let decks: Vec<String> = (0..4).filter(|i| st.marks_decks.load(Relaxed) >> i & 1 == 1).map(|i| ["A", "B", "C", "D"][i].to_string()).collect();
    let snap = crate::heatguard::snapshot();
    let heat = if snap.sampled { format!("heat level {}{}", snap.level, snap.reading.cpu_c.map_or(String::new(), |c| format!(" ({c:.0} C)"))) } else { "no heat sample yet".to_string() };
    let more = if held > 0 { format!("; {held} more of these lines in the last minute were not written") } else { String::new() };
    // int.62: wall time against what the thread RAN of it (its cycles at the processor's rated clock): about equal = our code ran; much less =
    // the thread was kept off the processor (waiting, pre-empted); and the process's page faults in that second (all threads)
    let cycles = st.marks_cycles.load(Relaxed);
    let ran = if cycles == 0 {
        "the thread's run time was not measured".to_string()
    } else {
        let mhz = crate::sys::cpu_mhz();
        if mhz > 0 {
            let ms = cycles as f64 / mhz as f64 / 1000.0;
            format!("the thread ran {ms:.2} ms of it ({:.0} %)", ms * 1e6 / total.max(1) as f64 * 100.0)
        } else {
            format!("the thread ran {:.1} million cycles of it", cycles as f64 / 1e6)
        }
    };
    let faults = page_faults.map_or(String::new(), |n| format!("; the process had {n} page faults in that second"));
    Some(format!(
        "{new} callback{} past half the period; the slowest {:.2} ms of a {:.2} ms period: {}; {ran}{faults}; decks playing: {}; loops playing: {}; {heat}; {}{more}",
        if new == 1 { "" } else { "s" },
        total as f64 / 1e6,
        st.buffer.load(Relaxed) as f64 * 1000.0 / st.rate.load(Relaxed).max(1) as f64,
        crate::cbmarks::text(total, &marks),
        if decks.is_empty() { "none".to_string() } else { decks.join(", ") },
        st.marks_lanes.load(Relaxed),
        crate::sys::timer_and_priority(),
    ))
}

/// The callbacks slower than `SLOW_NS` since the last look, if there were any.
fn slow_callbacks(st: &Stats, prev: &mut u64) -> Option<String> {
    let n = st.slow_callbacks.load(Relaxed);
    let new = n - *prev;
    *prev = n;
    let max = st.slow_max_ns.swap(0, Relaxed);
    let at = st.slow_at.load(Relaxed);
    let cpu = st.slow_cpu.load(Relaxed);
    let thread = thread_text(st.slow_cycles.load(Relaxed), st.slow_prio.load(Relaxed), crate::sys::cpu_mhz(), "of it");
    let qpc = qpc_text(st.slow_qpc.load(Relaxed));
    (new > 0).then(|| {
        let what = if new == 1 { "1 callback ran".to_string() } else { format!("{new} callbacks ran") };
        format!("{what} over {} ms; the slowest {:.1} ms, callback {at}, on processor {} at its start and {} at its end; {thread}; {qpc}; {}", SLOW_NS / 1_000_000, max as f64 / 1e6, cpu >> 32, cpu & 0xffff_ffff, crate::sys::timer_and_priority())
    })
}

/// A health tick later than `TICK_LATE_NS` against its schedule, on processor `cpu`.
fn sampler_late(late: Duration, cpu: u32) -> Option<String> {
    (late.as_nanos() as u64 > TICK_LATE_NS).then(|| format!("the health tick came {:.1} ms late, on processor {cpu}", late.as_secs_f64() * 1000.0))
}

/// The facts of the open device that do not change from one second to the next, said once a minute (and at the first look) instead of in
/// every status line (HV-215: a 64-character device name made the per-second line 200 bytes longer, 0.7 MB an hour).
pub fn device_status_line(st: &Stats, dev: &DeviceInfo) -> String {
    let detail = format!("{}: {}, {} output channels, {} Hz, buffer {} frames, connected {}", dev.host, dev.name, dev.channels, st.rate.load(Relaxed), st.buffer.load(Relaxed), dev.connected);
    format!("{{\"t\":\"{}\",\"event\":\"device_status\",\"detail\":\"{}\"}}\n", now_text(), esc(&detail))
}

/// The witness core's two readings as fields of the status line, each only when there is one: in a normal run neither has a value and the
/// two `null`s would cost 54 bytes a line, 0.19 MB an hour of the 2 MB budget (1.1.1 gate: 2.09 MB an hour).
fn witness_fields(late_max_ms: Option<f64>, spin_max_ms: Option<f64>) -> String {
    let mut s = String::new();
    if let Some(ms) = late_max_ms {
        s += &format!(",\"witness_late_max_ms\":{ms:.1}");
    }
    if let Some(ms) = spin_max_ms {
        s += &format!(",\"witness_spin_max_ms\":{ms:.1}");
    }
    s
}

/// One status line; the per-second values (callback times) start over.
fn line(st: &Stats, dev: &DeviceInfo, uptime: u64, tick_late: Duration, prev_calls: &mut u64, prev_late: &mut u64) -> String {
    let calls = st.callbacks.load(Relaxed);
    let late = st.late.load(Relaxed);
    let sum = st.busy_sum_ns.swap(0, Relaxed);
    let max = st.busy_max_ns.swap(0, Relaxed);
    let interval_max = st.interval_max_ns.swap(0, Relaxed);
    let n = calls - *prev_calls;
    let late_now = late - *prev_late;
    *prev_calls = calls;
    *prev_late = late;
    let rate = st.rate.load(Relaxed);
    let buffer = st.buffer.load(Relaxed);
    let period_ms = if rate > 0 { buffer as f64 * 1000.0 / rate as f64 } else { 0.0 };
    let mean_ms = if n > 0 { sum as f64 / n as f64 / 1e6 } else { 0.0 };
    let heat = heat_fields(&crate::heatguard::snapshot(), Instant::now());
    let witness = witness_fields(crate::witness::take_late_max_ms(), crate::witness::take_spin_max_ms());
    let rss = crate::sys::process_rss_bytes().map(|b| format!("{:.1}", b as f64 / 1048576.0)).unwrap_or_else(|| "null".into());
    format!(
        "{{\"t\":\"{}\",\"uptime_s\":{uptime},\"callbacks\":{calls},\"frames\":{},\"cb_max_ms\":{:.3},\"cb_mean_ms\":{mean_ms:.3},\"period_ms\":{period_ms:.3},\"late\":{late},\"late_1s\":{late_now},\"gaps\":{},\"gaps_15\":{},\"gaps_30\":{},\"slow_20\":{},\"tick_late_ms\":{:.1}{witness},\"interval_max_ms\":{:.3},\"stream_errors\":{},\"xruns\":{},\"stalls\":{},\"connected\":{},\"commands\":{},\"cmd_backlog\":{},\"dropped\":{},\"leaked\":{},\"rss_mb\":{rss},\"tracks_mb\":{:.1}{heat}}}\n",
        now_text(),
        st.frames.load(Relaxed),
        max as f64 / 1e6,
        st.gaps.load(Relaxed),
        st.gaps_short.load(Relaxed),
        st.long_gaps.load(Relaxed),
        st.slow_callbacks.load(Relaxed),
        tick_late.as_secs_f64() * 1000.0,
        interval_max as f64 / 1e6,
        st.stream_errors.load(Relaxed),
        st.xruns.load(Relaxed),
        st.stalls.load(Relaxed),
        dev.connected,
        st.commands.load(Relaxed),
        st.backlog.load(Relaxed),
        st.dropped.load(Relaxed),
        st.leaked.load(Relaxed),
        st.tracks_bytes.load(Relaxed) as f64 / 1048576.0,
    )
}

/// HV-225: the heat guard's last reading (it samples every 2 s; this reads what it published, no
/// sensor is asked) as two more fields of the status line: `cpu_c` (null when the computer
/// reports no temperature, or it is not believed) and `heat_level` (null before the first sample).
const HEAT_AGE_SAYS: Duration = Duration::from_secs(3);

fn heat_fields(snap: &crate::heatguard::Snapshot, now: Instant) -> String {
    let c = snap.reading.cpu_c.map_or("null".to_string(), |c| format!("{c:.0}"));
    let level = if snap.sampled { snap.level.to_string() } else { "null".to_string() };
    // the guard reads every 2 s, so a reading 1-2 s old is the normal state (and said 17 bytes a second, ~30-60 KB an hour, for nothing):
    // only a reading older than 3 s says how old (the guard has missed a sample)
    let age = snap.at.map(|t| now.saturating_duration_since(t)).filter(|a| *a > HEAT_AGE_SAYS).map_or(String::new(), |a| format!(",\"heat_age_s\":{:.1}", a.as_secs_f32()));
    format!(",\"cpu_c\":{c},\"heat_level\":{level}{age}")
}

/// HV-220: the folder of health logs is kept under `LOGS_MAX_BYTES` and `LOGS_MAX_AGE`.
pub const LOGS_MAX_BYTES: u64 = 200 * 1024 * 1024;
pub const LOGS_MAX_AGE: Duration = Duration::from_secs(30 * 24 * 3600);

/// HV-220: deletes health logs (`health-*.jsonl` in `dir`, nothing else, and never `keep`) that
/// are older than `max_age`, then the oldest ones until the rest (with `keep`) fit `max_bytes`.
/// Returns how many files and bytes went.
pub fn prune_logs(dir: &std::path::Path, keep: Option<&std::path::Path>, max_bytes: u64, max_age: Duration, now: std::time::SystemTime) -> (usize, u64) {
    let Ok(rd) = std::fs::read_dir(dir) else { return (0, 0) };
    let mut files: Vec<(std::time::SystemTime, u64, PathBuf)> = rd
        .filter_map(|e| e.ok())
        .filter(|e| {
            let n = e.file_name();
            let n = n.to_string_lossy();
            n.starts_with("health-") && n.ends_with(".jsonl")
        })
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            m.is_file().then(|| (m.modified().unwrap_or(now), m.len(), e.path()))
        })
        .collect();
    files.sort_by_key(|f| f.0);
    let mut total: u64 = files.iter().map(|f| f.1).sum();
    let (mut n, mut bytes) = (0, 0);
    for (at, len, path) in files {
        if keep.is_some_and(|k| k == path) {
            continue;
        }
        let old = now.duration_since(at).is_ok_and(|a| a > max_age);
        if (old || total > max_bytes) && std::fs::remove_file(&path).is_ok() {
            total -= len;
            n += 1;
            bytes += len;
        }
    }
    (n, bytes)
}

fn now_text() -> String {
    let (y, m, d, h, mi, s) = crate::library::local_now();
    format!("{y:04}-{m:02}-{d:02}T{h:02}:{mi:02}:{s:02}")
}

/// JSON string escaping.
fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_line_is_json_with_the_counters() {
        let st = Stats::default();
        // 512 frames at 48 kHz = 10.7 ms; one callback in time, one late, then a gap
        st.callback(512, 48000, 1_000_000, 2_000_000, [0, 0], [0, 0]);
        st.callback(512, 48000, 12_000_000, 11_000_000, [0, 0], [0, 0]);
        st.callback(512, 48000, 60_000_000, 1_000_000, [0, 0], [0, 0]);
        let dev = DeviceInfo { name: "Speakers \"X\"".into(), connected: true, host: "ASIO".into(), channels: 8 };
        let (mut pc, mut pl) = (0, 0);
        let l = line(&st, &dev, 3, Duration::ZERO, &mut pc, &mut pl);
        assert!(l.starts_with('{') && l.ends_with("}\n"), "{l}");
        for want in ["\"callbacks\":3", "\"frames\":1536", "\"late\":1", "\"gaps\":1", "\"cb_max_ms\":11.000", "\"cb_mean_ms\":4.667", "\"stalls\":0", "\"connected\":true"] {
            assert!(l.contains(want), "{want} missing in {l}");
        }
        // the per-second values start over
        let l = line(&st, &dev, 4, Duration::ZERO, &mut pc, &mut pl);
        assert!(l.contains("\"cb_max_ms\":0.000") && l.contains("\"late_1s\":0"), "{l}");
    }

    /// The witness readings are written only when there is one: a quiet run's status line is 54 bytes shorter, every other key stays, and a
    /// reading shows up with the same key and format as before.
    #[test]
    fn the_witness_fields_are_written_only_when_they_have_a_value() {
        assert_eq!(witness_fields(None, None), "");
        assert_eq!(witness_fields(Some(1.25), None), ",\"witness_late_max_ms\":1.2");
        assert_eq!(witness_fields(None, Some(0.04)), ",\"witness_spin_max_ms\":0.0");
        assert_eq!(witness_fields(Some(3.0), Some(21.5)), ",\"witness_late_max_ms\":3.0,\"witness_spin_max_ms\":21.5");
        // the whole line: with no reading the two keys are gone, the rest of the line is unchanged and still one JSON object
        let st = Stats::default();
        st.callback(512, 48000, 1_000_000, 2_000_000, [0, 0], [0, 0]);
        let dev = DeviceInfo { name: "X".into(), connected: true, host: "ASIO".into(), channels: 2 };
        let (mut pc, mut pl) = (0, 0);
        let l = line(&st, &dev, 5, Duration::ZERO, &mut pc, &mut pl);
        assert!(!l.contains("witness_"), "{l}");
        assert!(l.starts_with('{') && l.ends_with("}\n") && l.matches('{').count() == 1, "{l}");
        for key in ["\"t\"", "\"uptime_s\"", "\"callbacks\"", "\"tick_late_ms\"", "\"interval_max_ms\"", "\"xruns\"", "\"rss_mb\"", "\"tracks_mb\""] {
            assert!(l.contains(key), "{key} missing in {l}");
        }
        // 54 bytes shorter than the line that carried the two nulls
        let with_nulls = l.replace("\"interval_max_ms\"", "\"witness_late_max_ms\":null,\"witness_spin_max_ms\":null,\"interval_max_ms\"");
        assert_eq!(with_nulls.len() - l.len(), 54);
    }

    /// HV-215: the device's fixed facts are in a line of their own once a minute, not in every per-second line; with a 64-character
    /// device name the per-second line stays under the 555-byte cap of the 2 MB-an-hour budget.
    #[test]
    fn the_device_facts_ride_a_once_a_minute_line_and_the_per_second_line_stays_short() {
        let st = Stats::default();
        st.callback(512, 48000, 1_000_000, 2_000_000, [0, 0], [0, 0]);
        let name = "Headset Earphone (Plantronics Blackwire 3220 Series) (WASAPI) x".repeat(1);
        let name: String = name.chars().cycle().take(64).collect();
        assert_eq!(name.chars().count(), 64);
        let dev = DeviceInfo { name: name.clone(), connected: true, host: "WASAPI".into(), channels: 2 };
        let (mut pc, mut pl) = (0, 0);
        let l = line(&st, &dev, 61, Duration::ZERO, &mut pc, &mut pl);
        assert!(l.len() < 555, "{} bytes a second is over 2 MB an hour: {l}", l.len());
        for gone in [name.as_str(), "\"host\"", "\"channels\"", "\"sample_rate\"", "\"buffer_frames\"", "\"device\""] {
            assert!(!l.contains(gone), "{gone} is still in every per-second line: {l}");
        }
        let d = device_status_line(&st, &dev);
        assert!(d.contains("\"event\":\"device_status\"") && d.contains(&name) && d.contains("WASAPI") && d.contains("2 output channels"), "{d}");
        assert!(d.contains("48000 Hz") && d.contains("buffer 512 frames") && d.ends_with("}\n"), "{d}");
        // one such line a minute is nothing against the budget
        assert!(d.len() * 60 < 20_000, "{} bytes an hour", d.len() * 60);
    }

    /// int.62: the slow-callback line says how much of its wall time the thread RAN (the cycles audio.rs already reads around every callback,
    /// kept for the callback whose marks were kept: no call of its own on the audio thread), and the process's page faults of that second.
    #[test]
    fn a_slow_callback_line_has_the_thread_cycles_and_the_page_faults_of_the_second() {
        let st = Stats::default();
        st.buffer.store(512, Relaxed);
        st.rate.store(48000, Relaxed);
        let m = [0u64; crate::cbmarks::N];
        let mut prev = 0;
        let mut cap = EventCap::new(MARKS_PER_MINUTE);
        // a 16 ms callback that ran 0.5 ms (a million cycles at 2 GHz would be 0.5 ms): the cycles come with `callback`, the next call
        st.slow_marks(16_000_000, &m, 0, 6);
        let mhz = crate::sys::cpu_mhz();
        st.callback(512, 48000, 1_000_000, 16_000_000, [3, 3], [5_000, 5_000 + 1_000_000]);
        let l = callback_marks(&st, &mut prev, &mut cap, Some(1234)).unwrap_or_default();
        if mhz > 0 {
            let ms = 1_000_000.0 / mhz as f64 / 1000.0;
            assert!(l.contains(&format!("the thread ran {ms:.2} ms of it (")), "{l}");
        } else {
            assert!(l.contains("the thread ran 1.0 million cycles of it"), "{l}");
        }
        assert!(l.contains("the process had 1234 page faults in that second"), "{l}");
        // a callback that is not the slowest kept does not take the cycles; no sample of page faults: no field
        st.slow_marks(12_000_000, &m, 0, 6);
        st.callback(512, 48000, 2_000_000, 12_000_000, [3, 3], [9_000_000, 9_000_000 + 7_000_000]);
        let l2 = callback_marks(&st, &mut prev, &mut cap, None).unwrap_or_default();
        assert!(!l2.contains("page faults"), "{l2}");
        // the cycles of an ordinary callback are not kept
        let before = st.marks_cycles.load(Relaxed);
        st.callback(512, 48000, 3_000_000, 1_000_000, [3, 3], [20_000_000, 21_000_000]);
        assert_eq!(st.marks_cycles.load(Relaxed), before);
        // cost: the audio thread makes no call for this: `callback` is the only code of it and does one relaxed swap
        let t0 = Instant::now();
        for k in 0..200_000u64 {
            st.callback(512, 48000, k, 1_000_000, [3, 3], [k, k + 1]);
        }
        assert!(t0.elapsed().as_nanos() / 200_000 < 2_000, "callback() costs {} ns", t0.elapsed().as_nanos() / 200_000);
    }

    /// int.62: callback_wobble: the first minute in full, then at most 6 a minute, the rest in ONE summary line a minute with the spread of
    /// the interval, the callback before it and what the thread ran of it; nothing extra when it is quiet.
    #[test]
    fn callback_wobble_lines_are_capped_after_the_first_minute_and_the_rest_is_summarised_with_their_spread() {
        let t0 = Instant::now();
        let at = |s: u64| t0 + Duration::from_secs(s);
        let w = |k: u64| Wobble { text: format!("w{k}"), interval_ms: 16.0 + k as f64, busy_ms: 10.0 + k as f64, ran_ms: Some(0.5 + k as f64 / 10.0) };
        let mut log = WobbleLog::new(WOBBLES_PER_MINUTE);
        // the first minute: 40 wobbles, every one written, no summary
        let mut lines = Vec::new();
        for k in 0..40u64 {
            lines.extend(log.step(Some(w(k)), at(k)));
        }
        assert_eq!(lines.len(), 40, "the first minute is in full");
        assert!(lines.iter().all(|l| l.0 == "callback_wobble"));
        // the second minute (t 60..120): a wobble every second: 6 written, 54 held
        let mut second = Vec::new();
        for k in 60..120u64 {
            second.extend(log.step(Some(w(k)), at(k)));
        }
        let written = second.iter().filter(|l| l.0 == "callback_wobble").count();
        assert_eq!(written, WOBBLES_PER_MINUTE as usize, "{second:?}");
        // the summary comes when the minute has ended (the held ones are k = 66..=119)
        let end = log.step(None, at(120));
        assert_eq!(end.len(), 1, "{end:?}");
        assert_eq!(end[0].0, "callback_wobble_summary");
        let d = &end[0].1;
        assert!(d.starts_with("54 more callback_wobble lines in the last minute were not written"), "{d}");
        assert!(d.contains("longest interval 82.00 / 109.00 / 135.00 ms"), "{d}");
        assert!(d.contains("callback before it 76.00 / 103.00 / 129.00 ms"), "{d}");
        assert!(d.contains("thread ran of that callback 7.10 / 9.80 / 12.40 ms"), "{d}");
        // quiet: no wobbles for minutes: nothing written, no empty summary
        let mut quiet = Vec::new();
        for k in 121..260u64 {
            quiet.extend(log.step(None, at(k)));
        }
        assert!(quiet.is_empty(), "{quiet:?}");
        // no measured ran time: the summary says so
        let mut none = WobbleLog::new(0);
        none.step(Some(Wobble { text: "x".into(), interval_ms: 20.0, busy_ms: 18.0, ran_ms: None }), at(0));
        let s = none.step(Some(Wobble { text: "y".into(), interval_ms: 22.0, busy_ms: 19.0, ran_ms: None }), at(61));
        assert!(s.len() == 1 && s[0].0 == "callback_wobble_summary" && s[0].1.starts_with("1 more") && s[0].1.contains("thread ran of that callback not measured"), "{s:?}");
    }

    /// HV-225: the line carries the heat guard's last reading, null when there is none; HV-220:
    /// and stays under 2 MB an hour (about 555 bytes a second).
    #[test]
    fn the_line_carries_the_temperature_and_level_and_stays_small() {
        use crate::heatguard::{Reading, Snapshot};
        let blank = heat_fields(&Snapshot::default(), Instant::now());
        assert_eq!(blank, ",\"cpu_c\":null,\"heat_level\":null");
        let no_sensor = Snapshot { sampled: true, level: 1, ..Default::default() };
        assert_eq!(heat_fields(&no_sensor, Instant::now()), ",\"cpu_c\":null,\"heat_level\":1");
        let hot = Snapshot { sampled: true, level: 2, reading: Reading { cpu_c: Some(83.6), ..Default::default() }, ..Default::default() };
        assert_eq!(heat_fields(&hot, Instant::now()), ",\"cpu_c\":84,\"heat_level\":2");
        let t = Instant::now();
        let aged = Snapshot { at: Some(t), ..hot.clone() };
        assert_eq!(heat_fields(&aged, t + Duration::from_millis(900)), ",\"cpu_c\":84,\"heat_level\":2");
        // int.62: a reading 1-2 s old is normal at the guard's 2 s cadence: no field; older than 3 s: the age
        assert_eq!(heat_fields(&aged, t + Duration::from_millis(1800)), ",\"cpu_c\":84,\"heat_level\":2");
        assert_eq!(heat_fields(&aged, t + Duration::from_millis(3000)), ",\"cpu_c\":84,\"heat_level\":2");
        assert_eq!(heat_fields(&aged, t + Duration::from_millis(3500)), ",\"cpu_c\":84,\"heat_level\":2,\"heat_age_s\":3.5");
        let st = Stats::default();
        let dev = DeviceInfo { name: "Xone:DB2".into(), connected: true, host: "ASIO".into(), channels: 8 };
        let (mut pc, mut pl) = (0, 0);
        let l = line(&st, &dev, 3, Duration::ZERO, &mut pc, &mut pl);
        assert!(l.contains("\"heat_level\":") && l.ends_with("}\n"), "{l}");
        assert!(l.len() < 555, "{} bytes a second is over 2 MB an hour: {l}", l.len());
    }

    /// HV-220: the folder of health logs is kept to its size and age; only health logs go, never the
    /// one being written, and the oldest first.
    #[test]
    fn old_and_surplus_health_logs_are_pruned_and_nothing_else() {
        let dir = std::env::temp_dir().join(format!("hv220-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let now = std::time::SystemTime::now();
        let day = Duration::from_secs(86400);
        let mk = |name: &str, kb: usize, age: Duration| {
            let p = dir.join(name);
            let f = std::fs::File::create(&p).unwrap();
            f.set_len(kb as u64 * 1024).unwrap();
            f.set_modified(now - age).unwrap();
            p
        };
        let ancient = mk("health-20260101-000000.jsonl", 10, day * 40);
        let big_old = mk("health-20261101-000000.jsonl", 600, day * 20);
        let mid = mk("health-20261110-000000.jsonl", 600, day * 10);
        let cur = mk("health-20261124-000000.jsonl", 300, Duration::ZERO);
        let other = mk("bench.txt", 900, day * 90);
        // 1 MB cap: the ancient one goes for its age, then the oldest until it fits; the current one stays
        let (n, bytes) = prune_logs(&dir, Some(&cur), 1024 * 1024, day * 30, now);
        assert_eq!(n, 2, "removed {n}");
        assert_eq!(bytes, (10 + 600) * 1024);
        assert!(!ancient.exists() && !big_old.exists());
        assert!(mid.exists() && cur.exists() && other.exists(), "kept files went");
        // nothing over: nothing goes
        assert_eq!(prune_logs(&dir, Some(&cur), 1024 * 1024, day * 30, now), (0, 0));
        // even over the cap the current log stays
        assert_eq!(prune_logs(&dir, Some(&cur), 100 * 1024, day * 30, now).0, 1);
        assert!(cur.exists() && !mid.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_callback_gap_over_30_ms_gets_its_own_line_once() {
        let st = Stats::default();
        let mut prev = 0;
        // 10.7 ms apart, then 29 ms (not long), then 87.5 ms and 40 ms
        let mut t = 1_000_000;
        for (k, step) in [10_667_000, 10_667_000, 29_000_000, 87_500_000, 40_000_000, 10_667_000].into_iter().enumerate() {
            // callback 4 ends on processor 2; callback 5 (after the 87.5 ms) starts on 0
            st.callback(512, 48000, t, 1_000_000, if k == 3 { [2, 2] } else { [0, 0] }, [0, 0]);
            t += step;
        }
        st.callback(512, 48000, t, 1_000_000, [0, 0], [0, 0]);
        let gap = long_gaps(&st, &mut prev).unwrap_or_default();
        assert!(
            gap.starts_with("2 callbacks came over 30 ms after the one before; the longest gap 87.5 ms, before callback 5 (the one before ended on processor 2, this one started on 0); the thread ran 0.0 "),
            "{gap}"
        );
        assert_eq!(long_gaps(&st, &mut prev), None);
        let dev = DeviceInfo::default();
        let l = line(&st, &dev, 1, Duration::from_millis(3), &mut 0, &mut 0);
        assert!(l.contains("\"gaps_30\":2") && l.contains("\"tick_late_ms\":3.0"), "{l}");
        // a new stream does not count the time it was away
        st.new_stream();
        st.callback(512, 48000, t + 5_000_000_000, 1_000_000, [0, 0], [0, 0]);
        assert_eq!(long_gaps(&st, &mut prev), None);
    }

    #[test]
    fn the_first_callback_of_each_stream_is_timed() {
        let st = Stats::default();
        assert_eq!(st.first_callback_ms.load(Relaxed), 0);
        let before = unix_ms();
        st.callback(512, 48000, 1_000_000, 1_000_000, [0, 0], [0, 0]);
        let first = st.first_callback_ms.load(Relaxed);
        assert!(first >= before && first <= unix_ms(), "{first}");
        // the next callbacks keep it
        std::thread::sleep(Duration::from_millis(5));
        st.callback(512, 48000, 11_000_000, 1_000_000, [0, 0], [0, 0]);
        assert_eq!(st.first_callback_ms.load(Relaxed), first);
        // a new stream times its own first callback
        st.new_stream();
        assert_eq!(st.first_callback_ms.load(Relaxed), 0);
        st.callback(512, 48000, 1_000_000, 1_000_000, [0, 0], [0, 0]);
        assert!(st.first_callback_ms.load(Relaxed) > first);
    }

    #[test]
    fn an_interval_over_one_and_a_half_periods_gets_a_wobble_line_with_the_callbacks_around_it() {
        let st = Stats::default();
        let mut prev = 0;
        // 10.67 ms periods; callbacks at 0, 10.7, 21.3 ms (on time), then 38.0 (16.7 ms: a wobble)
        // and 48.7; the callback before the wobble ran 3 ms, with 1 million cycles
        st.callback(512, 48000, 1_000, 1_000_000, [2, 2], [0, 100]);
        st.callback(512, 48000, 10_667_000, 1_000_000, [2, 2], [200, 300]);
        assert!(wobbles(&st, &mut prev).is_none());
        st.callback(512, 48000, 21_334_000, 3_000_000, [2, 3], [400, 1_000_400]);
        st.callback(512, 48000, 38_000_000, 1_500_000, [5, 5], [1_200_400, 1_300_000]);
        st.callback(512, 48000, 48_667_000, 1_000_000, [5, 5], [1_400_000, 1_500_000]);
        let w = wobbles(&st, &mut prev).map(|w| w.text).unwrap_or_default();
        assert!(w.starts_with("1 interval over 1.5 periods; the longest 16.67 ms, before callback 4: the callback before took 3.00 ms ("), "{w}");
        assert!(w.contains(") and ended on processor 3; the thread ran ") && w.contains(" in the gap, at priority "), "{w}");
        assert!(w.contains("; this one started on processor 5 and took 1.50 ms; ended at QPC "), "{w}");
        assert!(wobbles(&st, &mut prev).is_none());
        assert_eq!(ran_text(2_500_000, 2500, "of it"), "ran 1.0 ms of it");
    }

    /// HV-192 diagnostic: a callback past half its period gets one line naming where the time went,
    /// the slowest of the second; at most 30 lines a minute, so an hour stays far under 2 MB.
    #[test]
    fn a_callback_past_half_its_period_gets_a_line_with_its_sections() {
        let st = Stats::default();
        st.buffer.store(512, Relaxed);
        st.rate.store(48000, Relaxed);
        let mut prev = 0;
        let mut cap = EventCap::new(MARKS_PER_MINUTE);
        assert_eq!(callback_marks(&st, &mut prev, &mut cap, None), None);
        let mut m = [0u64; crate::cbmarks::N];
        m[crate::cbmarks::Sec::Loops as usize] = 4_200_000;
        m[crate::cbmarks::Sec::Decks as usize] = 1_100_000;
        st.slow_marks(6_000_000, &m, 0b1100, 8);
        m[crate::cbmarks::Sec::Loops as usize] = 9_000_000;
        st.slow_marks(11_000_000, &m, 0b0100, 6); // the slower one is kept
        st.slow_marks(7_000_000, &m, 0, 0);
        let l = callback_marks(&st, &mut prev, &mut cap, None).unwrap_or_default();
        assert!(l.starts_with("3 callbacks past half the period; the slowest 11.00 ms of a 10.67 ms period"), "{l}");
        assert!(l.contains("loops 9.00 ms") && l.contains("decks 1.10 ms") && l.contains("not marked 0.90 ms"), "{l}");
        assert!(l.contains("decks playing: C") && l.contains("loops playing: 6"), "{l}");
        assert_eq!(callback_marks(&st, &mut prev, &mut cap, None), None, "once, then quiet");
        // an hour of slow callbacks, one every second: at most 30 lines a minute
        let t0 = Instant::now();
        let (mut lines, mut bytes) = (0usize, 0usize);
        for k in 0..3600u64 {
            st.slow_marks(8_000_000, &m, 0b1, 8);
            let (ok, held) = cap.allow(t0 + Duration::from_secs(k));
            if ok {
                lines += 1;
                bytes += 330 + if held > 0 { 60 } else { 0 };
            }
        }
        assert!(lines <= 30 * 60, "{lines} lines");
        assert!(bytes < 2 * 1024 * 1024 / 3, "{bytes} bytes an hour");
    }

    #[test]
    fn a_slow_callback_and_a_late_health_tick_get_their_own_lines() {
        let st = Stats::default();
        let mut prev = 0;
        st.callback(512, 48000, 1_000_000, 12_000_000, [0, 0], [0, 0]);
        assert_eq!(slow_callbacks(&st, &mut prev), None);
        // the 86.9 ms of 6 Nov, here started on processor 0 and ended on 4
        st.callback(512, 48000, 20_000_000, 86_882_000, [0, 4], [0, 0]);
        let line1 = slow_callbacks(&st, &mut prev).unwrap_or_default();
        assert!(line1.starts_with("1 callback ran over 20 ms; the slowest 86.9 ms, callback 2, on processor 0 at its start and 4 at its end; the thread ran "), "{line1}");
        // 2.5 GHz: 50 million cycles are 20 ms on a processor; the kernel's 26 at level 15
        assert_eq!(thread_text(50_000_000, (26 << 32) | 15, 2500, "of it"), "the thread ran 20.0 ms of it, at priority 26 (level 15)");
        assert_eq!(thread_text(50_000_000, (8 << 32) | (-2i32 as u32 as u64), 0, "in the gap"), "the thread ran 50.0 million cycles in the gap, at priority 8 (level -2)");
        assert_eq!(slow_callbacks(&st, &mut prev), None);
        assert!(line1.contains("; ended at QPC "), "{line1}");
        assert!(line(&st, &DeviceInfo::default(), 1, Duration::ZERO, &mut 0, &mut 0).contains("\"slow_20\":1"));
        assert_eq!(sampler_late(Duration::from_millis(5), 3), None);
        assert_eq!(sampler_late(Duration::from_millis(85), 3).as_deref(), Some("the health tick came 85.0 ms late, on processor 3"));
    }
}

#[cfg(test)]
mod early_event_tests {
    /// An event logged before the log starts is kept for it, not dropped (the settings migration line).
    #[test]
    fn an_event_before_the_log_starts_is_kept() {
        // in the tests the log never starts, so it waits in the pending list (the list holds 64: other tests running at the
        // same time may have filled it, so it is emptied first)
        if let Ok(mut p) = super::PENDING.lock() {
            p.clear();
        }
        super::event("early_test", "kept for the log");
        assert!(super::pending_events().iter().any(|(k, d)| k == "early_test" && d == "kept for the log"));
    }
}
