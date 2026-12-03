//! HV-032, soaks only (HARVESTA_WITNESS=1, off by default): a "witness" thread on a core away from
//! CPU 0 (the last one, or HARVESTA_WITNESS_CPU) that wakes every millisecond and logs every wake
//! more than 20 ms late. It tells the two readings of the DB2's 85 ms pause of 6 Nov apart:
//! - a late wake at the same time as a USB gap on CPU 0: the whole machine stopped (an SMI, say);
//! - on-time wakes through the gap: CPU 0 alone was held by some driver;
//! - a late wake with no USB gap: the witness's own core was busy, which says nothing.
//! The audio path is not touched. The times logged are the precise system time (the clock of the
//! ETW USB trace, to line them up) and the performance counter.
//!
//! HV-032, soaks only (HARVESTA_WITNESS_SPIN=1): a second witness that needs no timer. In Modern
//! Standby (the soak of 6 Nov) every core's timers waited for CPU 0, so a late timer wake could not
//! tell a whole-machine stop from CPU 0 held. This one spins at idle priority on the core before the
//! last (or HARVESTA_WITNESS_SPIN_CPU), reading the performance counter, and logs every gap over
//! 20 ms between two reads ("witness_spin_gap"):
//! - a gap at the same time as a long DPC on CPU 0: the whole machine stopped (an SMI, say);
//! - no gap through it: CPU 0 alone was held, and the kernel trace names the driver;
//! - a gap with nothing on CPU 0: another thread or driver had its core, which says nothing.
//! It keeps that core busy whenever nothing else needs it.

use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

/// A wake this late is logged ("witness_late").
pub const LATE_NS: u64 = 20_000_000;
/// The wake period.
pub const PERIOD_MS: u64 = 1;

/// The latest wake since the health thread last looked (ns), and whether the witness runs.
static LATE_MAX_NS: AtomicU64 = AtomicU64::new(0);
static RUNNING: AtomicU64 = AtomicU64::new(0);
/// The same for the spinning witness: its longest gap since the health thread last looked (ns).
static SPIN_MAX_NS: AtomicU64 = AtomicU64::new(0);
static SPINNING: AtomicU64 = AtomicU64::new(0);
/// The spinning witness logs at most this many gaps (a busy core could log one every few ms).
pub const SPIN_LOG_MAX: u32 = 5000;

/// The spinning witness's longest gap since the last call (ms), or None when it does not run.
pub fn take_spin_max_ms() -> Option<f64> {
    (SPINNING.load(Relaxed) != 0).then(|| SPIN_MAX_NS.swap(0, Relaxed) as f64 / 1e6)
}

/// The witness's latest wake since the last call (ms), or None when it does not run.
pub fn take_late_max_ms() -> Option<f64> {
    (RUNNING.load(Relaxed) != 0).then(|| LATE_MAX_NS.swap(0, Relaxed) as f64 / 1e6)
}

/// The core the witness runs on: HARVESTA_WITNESS_CPU (not CPU 0), else the last one, away from
/// CPU 0 and its sibling (on the laptop's i7-1260P an E-core). Measured on the mini PC (Ryzen 9
/// 8945HS) with a 1 ms high-resolution timer at time-critical priority: CPU 2 was up to 36 ms late
/// without Harvesta and 15.9 ms with it (72 wakes over 10 ms in 4.6 s); the last core 3.1 and 6.2 ms.
/// The status line's witness_late_max_ms shows how quiet the chosen core is.
fn core(count: usize) -> usize {
    let asked = std::env::var("HARVESTA_WITNESS_CPU").ok().and_then(|v| v.parse::<usize>().ok());
    asked.filter(|&c| c < count && c != 0).unwrap_or(count.saturating_sub(1))
}

/// The core the spinning witness runs on: HARVESTA_WITNESS_SPIN_CPU (not CPU 0), else the one
/// before the last (the timer witness has the last), else the last.
fn spin_core(count: usize) -> usize {
    let asked = std::env::var("HARVESTA_WITNESS_SPIN_CPU").ok().and_then(|v| v.parse::<usize>().ok());
    asked.filter(|&c| c < count && c != 0).unwrap_or(if count > 2 { count - 2 } else { count.saturating_sub(1) })
}

/// The health line for one gap of the spinning witness.
fn gap_text(gap_ns: u64, filetime: u64, qpc: u64, qpc_hz: u64, cpu: u32) -> String {
    format!("no counter read for {:.1} ms on processor {cpu}; system time {filetime} (FILETIME, 100 ns) at its end, QPC {qpc} at {qpc_hz} Hz", gap_ns as f64 / 1e6)
}

/// The health line for one late wake.
fn late_text(late_ns: u64, filetime: u64, qpc: u64, qpc_hz: u64, cpu: u32) -> String {
    format!("woke {:.1} ms late on processor {cpu}; system time {filetime} (FILETIME, 100 ns), QPC {qpc} at {qpc_hz} Hz", late_ns as f64 / 1e6)
}

/// Start the witness when HARVESTA_WITNESS=1, and the spinning one when HARVESTA_WITNESS_SPIN=1.
pub fn start_if_enabled() {
    if std::env::var("HARVESTA_WITNESS_SPIN").ok().as_deref() == Some("1") {
        #[cfg(windows)]
        {
            let count = std::thread::available_parallelism().map_or(1, |n| n.get());
            let cpu = spin_core(count);
            if std::thread::Builder::new().name("witness spin".into()).spawn(move || win::spin(cpu)).is_err() {
                crate::health::event("witness", "could not start the spinning witness's thread");
            }
        }
    }
    if std::env::var("HARVESTA_WITNESS").ok().as_deref() != Some("1") {
        return;
    }
    #[cfg(windows)]
    {
        let count = std::thread::available_parallelism().map_or(1, |n| n.get());
        let cpu = core(count);
        let spawned = std::thread::Builder::new().name("witness".into()).spawn(move || win::run(cpu));
        if spawned.is_err() {
            crate::health::event("witness", "could not start its thread");
        }
    }
    #[cfg(not(windows))]
    crate::health::event("witness", "not on this platform");
}

#[cfg(windows)]
mod win {
    use super::*;
    use std::time::{Duration, Instant};

    const CREATE_WAITABLE_TIMER_HIGH_RESOLUTION: u32 = 2;
    const TIMER_ALL_ACCESS: u32 = 0x1F_0003;
    const THREAD_PRIORITY_TIME_CRITICAL: i32 = 15;
    const THREAD_PRIORITY_IDLE: i32 = -15;
    const INFINITE: u32 = 0xFFFF_FFFF;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateWaitableTimerExW(attr: *mut u8, name: *const u16, flags: u32, access: u32) -> isize;
        fn SetWaitableTimer(timer: isize, due: *const i64, period: i32, routine: *mut u8, arg: *mut u8, resume: i32) -> i32;
        fn WaitForSingleObject(h: isize, ms: u32) -> u32;
        fn GetCurrentThread() -> isize;
        fn SetThreadAffinityMask(thread: isize, mask: usize) -> usize;
        fn SetThreadIdealProcessor(thread: isize, cpu: u32) -> u32;
        fn SetThreadPriority(thread: isize, priority: i32) -> i32;
        fn QueryPerformanceCounter(count: *mut i64) -> i32;
        fn QueryPerformanceFrequency(hz: *mut i64) -> i32;
        fn GetSystemTimePreciseAsFileTime(ft: *mut u64);
    }

    pub fn spin(cpu: usize) {
        // SAFETY: plain Win32 calls on this thread; every pointer passed is to a local that
        // outlives the call.
        unsafe {
            let me = GetCurrentThread();
            let pinned = cpu < usize::BITS as usize && SetThreadAffinityMask(me, 1usize << cpu) != 0;
            SetThreadIdealProcessor(me, cpu as u32);
            let idle = SetThreadPriority(me, THREAD_PRIORITY_IDLE) != 0;
            let mut hz = 0i64;
            QueryPerformanceFrequency(&mut hz);
            let hz = hz.max(1) as u64;
            let limit = LATE_NS * hz / 1_000_000_000;
            crate::health::event(
                "witness",
                &format!(
                    "spinning witness started on processor {cpu} ({}), {}; logs each gap over {} ms between counter reads (at most {SPIN_LOG_MAX})",
                    if pinned { "pinned" } else { "not pinned" },
                    if idle { "idle priority" } else { "normal priority" },
                    LATE_NS / 1_000_000
                ),
            );
            SPINNING.store(1, Relaxed);
            let mut logged = 0u32;
            let mut prev = 0i64;
            QueryPerformanceCounter(&mut prev);
            loop {
                let mut now = 0i64;
                QueryPerformanceCounter(&mut now);
                let gap = now.saturating_sub(prev) as u64;
                prev = now;
                if gap > limit / 8 {
                    let gap_ns = (gap as u128 * 1_000_000_000 / hz as u128) as u64;
                    SPIN_MAX_NS.fetch_max(gap_ns, Relaxed);
                    if gap > limit && logged < SPIN_LOG_MAX {
                        logged += 1;
                        let mut ft = 0u64;
                        GetSystemTimePreciseAsFileTime(&mut ft);
                        crate::health::event("witness_spin_gap", &gap_text(gap_ns, ft, now as u64, hz, crate::sys::current_processor()));
                        if logged == SPIN_LOG_MAX {
                            crate::health::event("witness", "the spinning witness logged its last gap; it keeps measuring for the status line");
                        }
                        QueryPerformanceCounter(&mut prev);
                    }
                }
            }
        }
    }

    pub fn run(cpu: usize) {
        // SAFETY: plain Win32 calls on this thread and on a timer it owns; every pointer passed is
        // to a local that outlives the call.
        unsafe {
            let me = GetCurrentThread();
            let pinned = cpu < usize::BITS as usize && SetThreadAffinityMask(me, 1usize << cpu) != 0;
            SetThreadIdealProcessor(me, cpu as u32);
            let critical = SetThreadPriority(me, THREAD_PRIORITY_TIME_CRITICAL) != 0;
            let timer = CreateWaitableTimerExW(std::ptr::null_mut(), std::ptr::null(), CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS);
            if timer == 0 {
                crate::health::event("witness", "no high-resolution timer: not started");
                return;
            }
            let mut hz = 0i64;
            QueryPerformanceFrequency(&mut hz);
            crate::health::event(
                "witness",
                &format!(
                    "started: wakes every {PERIOD_MS} ms on processor {cpu} ({}), {}; logs each wake over {} ms late",
                    if pinned { "pinned" } else { "not pinned" },
                    if critical { "time-critical priority" } else { "normal priority" },
                    LATE_NS / 1_000_000
                ),
            );
            RUNNING.store(1, Relaxed);
            let period = Duration::from_millis(PERIOD_MS);
            let due = -((PERIOD_MS * 10_000) as i64); // relative, in 100 ns
            loop {
                let armed = Instant::now();
                if SetWaitableTimer(timer, &due, 0, std::ptr::null_mut(), std::ptr::null_mut(), 0) == 0 {
                    crate::health::event("witness", "the timer could not be set: stopped");
                    RUNNING.store(0, Relaxed);
                    return;
                }
                WaitForSingleObject(timer, INFINITE);
                let late = armed.elapsed().saturating_sub(period).as_nanos() as u64;
                LATE_MAX_NS.fetch_max(late, Relaxed);
                if late > LATE_NS {
                    let (mut ft, mut qpc) = (0u64, 0i64);
                    GetSystemTimePreciseAsFileTime(&mut ft);
                    QueryPerformanceCounter(&mut qpc);
                    crate::health::event("witness_late", &late_text(late, ft, qpc as u64, hz as u64, crate::sys::current_processor()));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_witness_keeps_off_cpu_0_and_its_sibling() {
        assert_eq!(core(16), 15);
        assert_eq!(core(2), 1);
        assert_eq!(core(1), 0);
    }

    #[test]
    fn the_spinning_witness_takes_the_core_before_the_last() {
        assert_eq!(spin_core(16), 14);
        assert_eq!(spin_core(3), 1);
        assert_eq!(spin_core(2), 1);
        assert_eq!(spin_core(1), 0);
        assert_eq!(take_spin_max_ms(), None);
    }

    #[test]
    fn a_spin_gap_names_its_time_and_processor() {
        assert_eq!(
            gap_text(54_800_000, 134_384_324_281_298_838, 1_168_235_706_825, 10_000_000, 14),
            "no counter read for 54.8 ms on processor 14; system time 134384324281298838 (FILETIME, 100 ns) at its end, QPC 1168235706825 at 10000000 Hz"
        );
    }

    #[test]
    fn a_late_wake_names_its_time_and_processor() {
        assert_eq!(
            late_text(85_400_000, 134_437_967_801_234_567, 123_456_789, 10_000_000, 2),
            "woke 85.4 ms late on processor 2; system time 134437967801234567 (FILETIME, 100 ns), QPC 123456789 at 10000000 Hz"
        );
    }

    #[test]
    fn the_status_line_has_no_witness_value_while_it_does_not_run() {
        assert_eq!(take_late_max_ms(), None);
    }
}
