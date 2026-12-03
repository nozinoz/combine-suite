//! A test-build-only UI-frame stall, so HV-140's jog merge can be felt on the X1 across real stalls:
//! `HARVESTA_TEST_STALL_MS=<ms>` makes the UI frame sleep that long every `HARVESTA_TEST_STALL_EVERY_S=<seconds>`
//! (default 10). Ignored in a release build (only a release candidate or a 0.x version honours it); the setting
//! is logged once at start.

use std::sync::Mutex;
use std::time::{Duration, Instant};

/// The stall (length, interval) asked for by the two settings; None when off, a release build, or nonsense.
/// The length is limited to 5 s so a typo cannot hang the window.
pub fn stall_from(ms: Option<&str>, every_s: Option<&str>, test_build: bool) -> Option<(Duration, Duration)> {
    if !test_build {
        return None;
    }
    let ms: u64 = ms?.trim().parse().ok().filter(|m| (1..=5000).contains(m))?;
    let every: f64 = every_s.and_then(|s| s.trim().parse().ok()).filter(|e: &f64| *e >= 0.5 && *e <= 3600.0).unwrap_or(10.0);
    Some((Duration::from_millis(ms), Duration::from_secs_f64(every)))
}

fn configured() -> Option<(Duration, Duration)> {
    static C: std::sync::OnceLock<Option<(Duration, Duration)>> = std::sync::OnceLock::new();
    *C.get_or_init(|| {
        let s = stall_from(
            std::env::var("HARVESTA_TEST_STALL_MS").ok().as_deref(),
            std::env::var("HARVESTA_TEST_STALL_EVERY_S").ok().as_deref(),
            crate::build_info::test_build(),
        );
        if let Some((len, every)) = s {
            crate::health::event("test_stall", &format!("HARVESTA_TEST_STALL_MS: every {:.1} s the UI frame stalls {} ms (test build only)", every.as_secs_f64(), len.as_millis()));
        }
        s
    })
}

/// Called once per UI frame: sleeps the configured stall when its interval is due.
pub fn tick() {
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    let Some((len, every)) = configured() else { return };
    let now = Instant::now();
    let due = match LAST.lock() {
        Ok(mut g) => {
            let due = g.is_none_or(|t| now.duration_since(t) >= every);
            if due {
                *g = Some(now);
            }
            due
        }
        Err(_) => false,
    };
    if due {
        std::thread::sleep(len);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The stall exists in a test build only, and only for sensible numbers.
    #[test]
    fn the_stall_is_a_test_build_switch_and_a_release_ignores_it() {
        assert_eq!(stall_from(Some("300"), None, true), Some((Duration::from_millis(300), Duration::from_secs(10))));
        assert_eq!(stall_from(Some(" 250 "), Some("4"), true), Some((Duration::from_millis(250), Duration::from_secs(4))));
        assert_eq!(stall_from(Some("300"), Some("4"), false), None, "a release build ignores both");
        assert_eq!(stall_from(None, Some("4"), true), None);
        for bad in ["", "0", "-5", "abc", "6000"] {
            assert_eq!(stall_from(Some(bad), None, true), None, "{bad}");
        }
        // a nonsense interval falls back to 10 s
        assert_eq!(stall_from(Some("300"), Some("0"), true).map(|s| s.1), Some(Duration::from_secs(10)));
    }
}
