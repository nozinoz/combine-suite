//! rc.40 (Yoga soak, 13 Nov 2026: a 120-225 ms UI frame on each track load and one 1,008 ms
//! frame): where a slow UI frame spends its time. The frame's code marks its steps; a frame
//! whose code takes longer than `SLOW_MS` logs "slow_frame" with the steps that took longest,
//! and a long wait between frames whose code was quick logs "frame_gap" (the time went to
//! drawing, presenting or Windows, not to Harvesta's code). Marks are cheap: an `Instant` and a
//! static name in a reused vector, on the UI thread only.

use std::cell::RefCell;
use std::time::Instant;

/// A frame's code slower than this is logged with its steps.
const SLOW_MS: f64 = 80.0;
/// A wait between frames longer than this, with the frame's code quick, is logged.
const GAP_MS: f64 = 250.0;

/// HV-086, light mode: when the frame's own code averages over this, the waveforms are drawn with
/// half the columns (a simple laptop keeps its frame rate before audio is ever at risk).
const LIGHT_ON_MS: f64 = 12.0;
/// ... and back to full detail when it averages under this for `LIGHT_OFF_SECS` seconds. HV-214: counted in
/// TIME, not frames (it was 600 frames, 10 s at 60 a second; at the idle screen rates of 30 and 10 frames a
/// second the same count lasted 20 to 60 s).
const LIGHT_OFF_MS: f64 = 6.0;
const LIGHT_OFF_SECS: f64 = 10.0;
/// One frame counts at most this much time (a window that drew nothing for a while does not release it at once).
const LIGHT_MAX_DT: f64 = 0.5;

/// The average time of a frame's code over the run's recent frames (ms), 0 before any.
pub fn average_ms() -> f64 {
    S.with(|s| s.borrow().avg_ms)
}

/// Is the light mode on (waveforms with half the columns)? Kept with the frame times it follows,
/// per thread: in the app that is the user interface's thread, which draws the waveforms; in the
/// tests each test's frames decide for that test alone (a process-wide flag let one slow test
/// turn it on for the screenshots of another, 14 Nov 2026).
/// Light drawing for the waveforms: the frame-time light mode (HV-086), or the heat guard's level 1 (waveform detail shed).
pub fn detail_light() -> bool {
    light() || crate::heatguard::is_shed(crate::heatguard::Shed::WaveformDetail)
}

pub fn light() -> bool {
    S.with(|s| s.borrow().light)
}

/// One frame's code time in: moves the average and the light mode. Returns a change to log.
fn light_step(avg: &mut f64, calm: &mut f64, frame_ms: f64, dt: f64, on: bool) -> Option<bool> {
    // the running average forgets at the same pace in TIME as it did at 60 frames a second (0.95 a frame): at 10 frames a second
    // a frame-count weight would take six times longer to settle (HV-214)
    let keep = 0.95_f64.powf((dt.clamp(0.0, LIGHT_MAX_DT) * 60.0).max(1.0));
    *avg = if *avg == 0.0 { frame_ms } else { *avg * keep + frame_ms * (1.0 - keep) };
    if !on {
        *calm = 0.0;
        return (*avg > LIGHT_ON_MS).then_some(true);
    }
    if *avg < LIGHT_OFF_MS {
        *calm += dt.clamp(0.0, LIGHT_MAX_DT);
        if *calm >= LIGHT_OFF_SECS {
            *calm = 0.0;
            return Some(false);
        }
    } else {
        *calm = 0.0;
    }
    None
}

struct State {
    avg_ms: f64,
    light: bool,
    /// Tests only: the light mode may switch on this thread.
    #[cfg(test)]
    test_light: bool,
    calm: f64,
    start: Option<Instant>,
    last: Option<Instant>,
    steps: Vec<(&'static str, f64)>,
    /// The previous frame: when its code ended and how long it took.
    prev_end: Option<Instant>,
    prev_code_ms: f64,
    /// How long the screen asked to wait before this frame (screen_rate.rs).
    expected_ms: f64,
}

thread_local! {
    static S: RefCell<State> = const { RefCell::new(State { start: None, last: None, steps: Vec::new(), prev_end: None, prev_code_ms: 0.0, expected_ms: 0.0, avg_ms: 0.0, light: false, #[cfg(test)] test_light: false, calm: 0.0 }) };
}

/// The next frame was asked for after this many milliseconds (0 = at once).
pub fn expect_gap(ms: f64) {
    S.with(|s| s.borrow_mut().expected_ms = ms);
}

/// A gap between frames is a stall when it is longer than the wait the screen asked for plus `GAP_MS` (HV-214 step 6: a still
/// screen's one-second tick is not a stall; before, it logged a frame_gap line every second, 240 bytes, a third of the log).
fn gap_is_a_stall(gap_ms: f64, expected_ms: f64) -> bool {
    gap_ms > GAP_MS + expected_ms
}

/// The frame's code starts.
pub fn begin() {
    let now = Instant::now();
    S.with(|s| {
        let mut s = s.borrow_mut();
        if let Some(e) = s.prev_end {
            let gap = now.duration_since(e).as_secs_f64() * 1000.0;
            if gap_is_a_stall(gap, s.expected_ms) {
                crate::health::event("frame_gap", &format!("{gap:.0} ms between the end of one frame's code and the next (the frame before took {:.0} ms in Harvesta's code): drawing, presenting or Windows held the UI thread", s.prev_code_ms));
            }
        }
        s.start = Some(now);
        s.last = Some(now);
        s.steps.clear();
    });
}

/// The step `name` of the frame's code has just finished.
pub fn mark(name: &'static str) {
    let now = Instant::now();
    S.with(|s| {
        let mut s = s.borrow_mut();
        if let Some(l) = s.last {
            let ms = now.duration_since(l).as_secs_f64() * 1000.0;
            s.steps.push((name, ms));
            s.last = Some(now);
        }
    });
}

/// Tests only: let the light mode switch on this thread (it never does in the other tests).
#[cfg(test)]
pub fn test_allow_light() {
    S.with(|s| s.borrow_mut().test_light = true);
}

/// The frame's code ends: a slow one is logged with its longest steps.
pub fn end() {
    let now = Instant::now();
    S.with(|s| {
        let mut s = s.borrow_mut();
        let Some(st) = s.start.take() else { return };
        let total = now.duration_since(st).as_secs_f64() * 1000.0;
        if total > SLOW_MS {
            if let Some(line) = describe(total, &s.steps) {
                crate::health::event("slow_frame", &line);
            }
        }
        let before = s.prev_end;
        s.prev_end = Some(now);
        s.prev_code_ms = total;
        let (mut avg, mut calm) = (s.avg_ms, s.calm);
        let on = s.light;
        let dt = before.map_or(0.0, |e| now.duration_since(e).as_secs_f64());
        let step = light_step(&mut avg, &mut calm, total, dt, on);
        // the tests' screenshots always draw full detail, however busy the machine; a test of
        // the light mode itself turns it back on for its thread (`test_allow_light`)
        #[cfg(test)]
        let step = step.filter(|_| s.test_light);
        if let Some(to) = step {
            s.light = to;
            crate::health::event("light_mode", &format!("{} (the frame's code averages {avg:.1} ms)", if to { "on: waveforms drawn with half the columns" } else { "off: full detail again" }));
        }
        s.avg_ms = avg;
        s.calm = calm;
    });
}

/// Ends the frame's measurement when the frame's code returns (whichever way it returns).
pub struct EndOnDrop;
impl Drop for EndOnDrop {
    fn drop(&mut self) {
        end();
    }
}

/// "N ms in the frame's code: step a ms, step b ms, ..." with the steps over 5 ms, longest first.
fn describe(total: f64, steps: &[(&'static str, f64)]) -> Option<String> {
    let mut v: Vec<(&str, f64)> = Vec::new();
    for &(n, ms) in steps {
        match v.iter_mut().find(|x| x.0 == n) {
            Some(x) => x.1 += ms,
            None => v.push((n, ms)),
        }
    }
    let marked: f64 = v.iter().map(|x| x.1).sum();
    v.retain(|x| x.1 >= 5.0);
    v.sort_by(|a, b| b.1.total_cmp(&a.1));
    let mut parts: Vec<String> = v.iter().take(8).map(|(n, ms)| format!("{n} {ms:.0} ms")).collect();
    let rest = total - marked;
    if rest >= 5.0 {
        parts.push(format!("after the last mark {rest:.0} ms"));
    }
    Some(format!("{total:.0} ms in the frame's code: {}", if parts.is_empty() { "no step over 5 ms".into() } else { parts.join(", ") }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn light_mode_comes_on_when_frames_run_long_and_off_after_a_calm_spell() {
        let (mut avg, mut calm, mut on) = (0.0, 0.0, false);
        for _ in 0..200 {
            if let Some(to) = light_step(&mut avg, &mut calm, 5.0, 1.0 / 60.0, on) {
                on = to;
            }
        }
        assert!(!on, "quick frames: full detail");
        let mut came = false;
        for _ in 0..200 {
            if let Some(to) = light_step(&mut avg, &mut calm, 25.0, 1.0 / 60.0, on) {
                on = to;
                came |= to;
            }
        }
        assert!(came && on, "slow frames: light mode");
        for _ in 0..2000 {
            if let Some(to) = light_step(&mut avg, &mut calm, 3.0, 1.0 / 60.0, on) {
                on = to;
            }
        }
        assert!(!on, "a calm spell: back to full detail");
    }

    #[test]
    fn the_light_mode_releases_after_the_same_time_at_any_frame_rate() {
        // HV-214: the calm spell is seconds, not frames: 60, 30 and 10 frames a second all release after about 10 s
        for fps in [60.0_f64, 30.0, 10.0] {
            let dt = 1.0 / fps;
            let (mut avg, mut calm, mut on) = (0.0, 0.0, false);
            for _ in 0..200 {
                if let Some(to) = light_step(&mut avg, &mut calm, 25.0, dt, on) {
                    on = to;
                }
            }
            assert!(on, "{fps} fps: slow frames switch it on");
            let mut t = 0.0;
            let mut released_at = None;
            while released_at.is_none() && t < 60.0 {
                t += dt;
                if light_step(&mut avg, &mut calm, 3.0, dt, on) == Some(false) {
                    on = false;
                    released_at = Some(t);
                }
            }
            let at = released_at.unwrap_or_else(|| panic!("{fps} fps: never released"));
            // the 10 s of calm start once the running average has settled under 6 ms (about 0.5 s at any rate: it forgets in time)
            assert!(at >= LIGHT_OFF_SECS && at <= LIGHT_OFF_SECS + 1.5, "{fps} fps: released after {at:.2} s");
        }
        // a long gap counts for at most half a second
        let (mut avg, mut calm) = (3.0, 0.0);
        assert_eq!(light_step(&mut avg, &mut calm, 3.0, 30.0, true), None);
        assert!(calm <= LIGHT_MAX_DT + 1e-9);
    }

    #[test]
    fn light_mode_belongs_to_the_thread_whose_frames_ran_long() {
        // slow frames on another thread (another test drawing the app) leave this one alone
        std::thread::spawn(|| {
            test_allow_light();
            for _ in 0..200 {
                S.with(|s| s.borrow_mut().start = Some(Instant::now() - std::time::Duration::from_millis(30)));
                end();
            }
            assert!(light(), "that thread's own frames ran long");
        })
        .join()
        .unwrap();
        assert!(!light(), "this thread's waveforms keep full detail");
        // and a test thread that has not asked for it never goes light, however slow its frames
        std::thread::spawn(|| {
            for _ in 0..200 {
                S.with(|s| s.borrow_mut().start = Some(Instant::now() - std::time::Duration::from_millis(30)));
                end();
            }
            assert!(!light(), "the screenshots keep full detail");
        })
        .join()
        .unwrap();
    }

    #[test]
    fn a_slow_frame_names_its_longest_steps() {
        let s = describe(150.0, &[("poll", 2.0), ("browser", 120.0), ("decks", 20.0), ("browser", 3.0)]).unwrap();
        assert_eq!(s, "150 ms in the frame's code: browser 123 ms, decks 20 ms, after the last mark 5 ms");
    }

    /// HV-214 step 6: a still screen's 1 s tick is not a stall (a frame_gap line every second was a third of the log); a real
    /// stall still is one, in every tier.
    #[test]
    fn hv214s6_a_still_screens_tick_is_no_stall_but_a_real_stall_is() {
        // a minute of still ticks: the wait is 1000 ms, frames come 1001 ms apart
        let lines = (0..60).filter(|_| gap_is_a_stall(1001.0, 1000.0)).count();
        assert_eq!(lines, 0, "{lines} frame_gap lines in a minute of a still screen");
        assert!(!gap_is_a_stall(34.0, 33.3), "an ordinary 30 fps frame");
        assert!(gap_is_a_stall(400.0, 33.3), "a 400 ms stall at 30 fps");
        assert!(gap_is_a_stall(400.0, 0.0), "a 400 ms stall at full rate");
        assert!(gap_is_a_stall(1600.0, 1000.0), "a 600 ms stall on top of a still tick");
        // a log line is 240 bytes: over an hour of still screen the old rule is far over the 2 MB budget
        let old = (0..3600).filter(|_| 1001.0 > GAP_MS).count() * 240;
        assert!(old > 800_000, "the old rule would have written {old} bytes of frame_gap lines an hour");
    }
}
