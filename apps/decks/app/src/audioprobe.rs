//! HV-144(b) probe for the late callbacks (test builds, HARVESTA_STREAM_PROBE=1): what the AUDIO thread itself does in a callback.
//! - every allocation and free made on the audio thread (a counting global allocator that only counts while a callback runs);
//! - the callback's own time, and in a slow callback (over 8 ms) the process's page faults taken meanwhile;
//! - the time the deck render section took when a streamed deck was in it.
//! Logged once a second by the user interface thread (`drain`), as `audio_probe`. Nothing here locks or allocates on the audio thread.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::time::Instant;

thread_local! {
    static ON_AUDIO: Cell<bool> = const { Cell::new(false) };
}

static ENABLED: AtomicBool = AtomicBool::new(false);
static CALLBACKS: AtomicU64 = AtomicU64::new(0);
static MAX_CB_NS: AtomicU64 = AtomicU64::new(0);
static SLOW: AtomicU64 = AtomicU64::new(0);
static SLOW_PF: AtomicU64 = AtomicU64::new(0);
static SLOW_MAX_PF: AtomicU64 = AtomicU64::new(0);
static ALLOCS: AtomicU64 = AtomicU64::new(0);
static ALLOC_BYTES: AtomicU64 = AtomicU64::new(0);
static FREES: AtomicU64 = AtomicU64::new(0);
static FREE_BYTES: AtomicU64 = AtomicU64::new(0);
static MAX_ALLOC: AtomicU64 = AtomicU64::new(0);
static STREAM_RENDER_NS_MAX: AtomicU64 = AtomicU64::new(0);
static STREAM_RENDER_BLOCKS: AtomicU64 = AtomicU64::new(0);

/// Counts what the audio thread allocates and frees (only while `enter` is in force on that thread, only when the probe is on).
pub struct ProbeAlloc;

#[inline]
fn on_audio() -> bool {
    ENABLED.load(Relaxed) && ON_AUDIO.try_with(|c| c.get()).unwrap_or(false)
}

unsafe impl GlobalAlloc for ProbeAlloc {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        if on_audio() {
            ALLOCS.fetch_add(1, Relaxed);
            ALLOC_BYTES.fetch_add(l.size() as u64, Relaxed);
            MAX_ALLOC.fetch_max(l.size() as u64, Relaxed);
        }
        unsafe { System.alloc(l) }
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        if on_audio() {
            ALLOCS.fetch_add(1, Relaxed);
            ALLOC_BYTES.fetch_add(l.size() as u64, Relaxed);
            MAX_ALLOC.fetch_max(l.size() as u64, Relaxed);
        }
        unsafe { System.alloc_zeroed(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        if on_audio() {
            FREES.fetch_add(1, Relaxed);
            FREE_BYTES.fetch_add(l.size() as u64, Relaxed);
        }
        unsafe { System.dealloc(p, l) }
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        if on_audio() {
            ALLOCS.fetch_add(1, Relaxed);
            ALLOC_BYTES.fetch_add(n as u64, Relaxed);
            FREES.fetch_add(1, Relaxed);
            FREE_BYTES.fetch_add(l.size() as u64, Relaxed);
            MAX_ALLOC.fetch_max(n as u64, Relaxed);
        }
        unsafe { System.realloc(p, l, n) }
    }
}

pub fn enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        let on = std::env::var("HARVESTA_STREAM_PROBE").ok().is_some_and(|v| v.trim() == "1") && crate::build_info::test_build();
        ENABLED.store(on, Relaxed);
        if on {
            crate::health::event("audio_probe", "HARVESTA_STREAM_PROBE: counting the audio thread's allocations, frees, slow callbacks and page faults (test build only)");
        }
        on
    })
}

/// A callback in progress: marks the thread, times the callback, and takes the page-fault count around it.
pub struct Callback {
    t0: Instant,
    pf0: u64,
}

#[inline]
pub fn enter() -> Option<Callback> {
    if !enabled() {
        return None;
    }
    ON_AUDIO.with(|c| c.set(true));
    Some(Callback { t0: Instant::now(), pf0: crate::sys::process_page_faults().unwrap_or(0) })
}

impl Drop for Callback {
    fn drop(&mut self) {
        // (the guard is dropped on the audio thread: only atomics here)
        ON_AUDIO.with(|c| c.set(false));
        let ns = self.t0.elapsed().as_nanos() as u64;
        CALLBACKS.fetch_add(1, Relaxed);
        MAX_CB_NS.fetch_max(ns, Relaxed);
        if ns > 8_000_000 {
            let pf = crate::sys::process_page_faults().unwrap_or(0).saturating_sub(self.pf0);
            SLOW.fetch_add(1, Relaxed);
            SLOW_PF.fetch_add(pf, Relaxed);
            SLOW_MAX_PF.fetch_max(pf, Relaxed);
        }
    }
}

/// The time the deck render section took in a block that had a streamed deck playing in it.
#[inline]
pub fn stream_render(ns: u64) {
    STREAM_RENDER_BLOCKS.fetch_add(1, Relaxed);
    STREAM_RENDER_NS_MAX.fetch_max(ns, Relaxed);
}

/// The user interface thread, once a frame: a line a second when something happened.
pub fn drain() {
    if !enabled() {
        return;
    }
    static LAST: std::sync::Mutex<Option<Instant>> = std::sync::Mutex::new(None);
    let Ok(mut l) = LAST.lock() else { return };
    let now = Instant::now();
    if l.is_some_and(|t| now.duration_since(t).as_secs_f64() < 1.0) {
        return;
    }
    *l = Some(now);
    let cb = CALLBACKS.swap(0, Relaxed);
    let max = MAX_CB_NS.swap(0, Relaxed);
    let (slow, spf, smax) = (SLOW.swap(0, Relaxed), SLOW_PF.swap(0, Relaxed), SLOW_MAX_PF.swap(0, Relaxed));
    let (a, ab, f, fb, ma) = (ALLOCS.swap(0, Relaxed), ALLOC_BYTES.swap(0, Relaxed), FREES.swap(0, Relaxed), FREE_BYTES.swap(0, Relaxed), MAX_ALLOC.swap(0, Relaxed));
    let (sb, sn) = (STREAM_RENDER_BLOCKS.swap(0, Relaxed), STREAM_RENDER_NS_MAX.swap(0, Relaxed));
    if slow > 0 || a > 0 || f > 0 || max > 4_000_000 {
        crate::health::event(
            "audio_probe",
            &format!(
                "last second: {cb} callbacks, longest {:.2} ms, {slow} over 8 ms (page faults in them: {spf}, worst one {smax}); on the audio thread {a} allocations ({ab} B, largest {ma} B) and {f} frees ({fb} B); deck render with a streamed deck: {sb} blocks, longest {:.2} ms",
                max as f64 / 1e6,
                sn as f64 / 1e6
            ),
        );
    }
}
