//! HV-214 step 1 (the user, 25 Nov 2026: "Sounds good. Proceed"): the screen's frame-rate governor.
//!
//! Until now `ui()` asked for another frame at once, every frame, so the whole window was drawn at the
//! display's rate (60 a second) even when nothing moved: about 16 points of a core and 6 % of the GPU
//! on an empty window (planning reference/research/app-cpu-idle-load-2026-11-24.md). The rate now
//! follows what the screen has to show:
//!
//! | state                                   | frames per second |
//! |-----------------------------------------|-------------------|
//! | a deck or a loop plays or records        | 60 (45 at heat level 2 and up; 40 when the window is not in front) |
//! | input in the last second (mouse, keys)   | 60                |
//! | background work in motion (a load, a scan, an analysis, stems, a recording) | 30 (20 at heat level 1, 10 at level 2 and up; 10 when the window is not in front) |
//! | nothing moves (HV-214 step 3)            | 1: a safety tick, the header clock |
//!
//! Anything that needs more still asks for it itself (egui draws at the earliest of all the requests:
//! the Flux pulse, the MIDI flash, the pattern player, a drag), so this only removes the free
//! full-rate repaint, never an animation that asks. The heat guard's levels (heatguard.rs) lower the
//! rate here: before this the guard could shed work but never the number of frames.

use std::sync::Mutex;
use std::time::{Duration, Instant};

pub const FULL_FPS: u32 = 60;
pub const IDLE_FPS: u32 = 30;
/// A still screen redraws once a second (the header clock, and any change no signal announced).
pub const STILL_FPS: u32 = 1;
/// How long after the last input the screen counts as being used.
pub const ACTIVE_FOR: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Inputs {
    /// A deck plays, or a Loop Deck / the loop recorder plays or records.
    pub playing: bool,
    /// The window is in front (has the keyboard focus).
    pub focused: bool,
    /// Input arrived in the last `ACTIVE_FOR` (long enough for a meter to fall back).
    pub active: bool,
    /// Background work shows progress on the screen (see `Sources`).
    pub moving: bool,
    /// The heat guard's level (0 to 5, `heatguard::shed_level`).
    pub heat: u8,
}

/// Frames per second the screen needs now.
pub fn fps(i: &Inputs) -> u32 {
    let mut f = if i.playing {
        if i.heat >= 2 {
            45
        } else {
            FULL_FPS
        }
    } else if i.active {
        FULL_FPS
    } else if !i.moving {
        STILL_FPS
    } else if i.heat >= 2 {
        10
    } else if i.heat == 1 {
        20
    } else {
        IDLE_FPS
    };
    if !i.focused && !i.active {
        // not in front: a playing deck keeps most of its smoothness (a controller may be driving it), a still screen drops far
        f = f.min(if i.playing { 40 } else if i.moving { 10 } else { STILL_FPS });
    }
    f
}

/// What can change the screen without input and without a deck playing: threads that report progress
/// do not ask for a frame themselves, so while any of them runs the screen keeps the idle rate.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sources {
    pub loading: bool,
    pub scanning: bool,
    pub analysing: bool,
    pub stems: bool,
    pub recording: bool,
    /// A gain knob glides to its target (stepped once per frame).
    pub gliding: bool,
    /// Cruise is on (its fade and timers are stepped per frame).
    pub cruising: bool,
    /// A soak or test run is active (its script clock is frame time).
    pub testing: bool,
}

impl Sources {
    pub fn any(&self) -> bool {
        self.loading || self.scanning || self.analysing || self.stems || self.recording || self.gliding || self.cruising || self.testing
    }
}

/// The wait before the next frame; `None` = as soon as the display allows (the full rate).
pub fn wait(f: u32) -> Option<Duration> {
    if f >= FULL_FPS {
        None
    } else {
        Some(Duration::from_micros(1_000_000 / f.max(1) as u64))
    }
}

/// The time between two frames, measured on a clock (HV-214 step 5). egui's `stable_dt` is NOT that: after a frame that
/// asked for its next frame `after` a delay (every governed rate under 60), egui does not trust the gap and gives its
/// *predicted* dt, a fixed 1/60 s (egui input_state: `stable_dt = predicted_dt` when no immediate repaint was requested).
/// Anything timed by it runs at frames/60 of real time: 0.65 at 39 fps, 0.17 at 10 fps. The soak and test runner count
/// their script clock with this instead.
#[derive(Default)]
pub struct FrameClock {
    last: Option<Instant>,
}

/// A frame gap longer than this (the machine slept, the window was dragged) counts as this much script time.
pub const MAX_RUN_DT: f64 = 2.0;

impl FrameClock {
    /// Seconds since the previous call (0 on the first), at most `MAX_RUN_DT`.
    pub fn tick(&mut self, now: Instant) -> f64 {
        let dt = self.last.map_or(0.0, |t| now.saturating_duration_since(t).as_secs_f64().min(MAX_RUN_DT));
        self.last = Some(now);
        dt
    }
}

static RUN_CLOCK: Mutex<FrameClock> = Mutex::new(FrameClock { last: None });

/// The most a stall may move a fade, a glide or a held-button ramp in one frame (a longer gap is a stall, not time passing on the deck).
pub const MAX_PRODUCT_DT: f64 = 0.25;

/// The step of the fades, glides and ramps for a frame that came `raw` seconds after the last (HV-214 step 6).
pub fn product_dt(raw: f64) -> f64 {
    raw.clamp(0.0, MAX_PRODUCT_DT)
}

/// (the frame's real seconds, once a frame by `begin_frame`)
static FRAME_RAW: Mutex<f64> = Mutex::new(0.0);

/// Called once at the top of every frame, from the UI thread: reads the clock for this frame's `frame_dt` and `run_dt`.
pub fn begin_frame() {
    let raw = RUN_CLOCK.lock().unwrap_or_else(|e| e.into_inner()).tick(Instant::now());
    *FRAME_RAW.lock().unwrap_or_else(|e| e.into_inner()) = raw;
}

/// Real seconds since the last frame, for the soak and the test runner (at most 2 s).
pub fn run_dt() -> f64 {
    *FRAME_RAW.lock().unwrap_or_else(|e| e.into_inner())
}

/// This frame's step for Cruise's fade, the held-button bend and the gain knob's glide: real time, at most `MAX_PRODUCT_DT`.
pub fn frame_dt() -> f64 {
    product_dt(run_dt())
}

static LAST_INPUT: Mutex<Option<Instant>> = Mutex::new(None);

/// Records input (the frame saw an event or the pointer moving or pressed); true while it is recent.
pub fn active(saw_input: bool, now: Instant) -> bool {
    let mut g = LAST_INPUT.lock().unwrap_or_else(|e| e.into_inner());
    if saw_input {
        *g = Some(now);
    }
    g.is_some_and(|t| now.saturating_duration_since(t) < ACTIVE_FOR)
}

/// Called once per frame from `ui()`: asks egui for the next frame at the governed rate.
pub fn request(ctx: &eframe::egui::Context, playing: bool, src: Sources) {
    let (focused, saw) = ctx.input(|i| (i.focused, !i.events.is_empty() || i.pointer.is_moving() || i.pointer.any_down()));
    ask(ctx, playing, focused, active(saw, Instant::now()), src);
}

fn ask(ctx: &eframe::egui::Context, playing: bool, focused: bool, active: bool, src: Sources) {
    let inputs = Inputs { playing, focused, active, moving: src.any(), heat: crate::heatguard::shed_level() };
    // while the display is failing nothing can be drawn: at most a few frames a second (surface_guard.rs)
    let w = wait(crate::surface_guard::episode_cap(fps(&inputs), crate::surface_guard::in_episode()));
    // the gap detector (frameprof) must know how long this frame's wait is: a still screen's 1 s tick is not a stall
    crate::frameprof::expect_gap(w.map_or(0.0, |d| d.as_secs_f64() * 1000.0));
    match w {
        None => ctx.request_repaint(),
        Some(d) => ctx.request_repaint_after(d),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn i(playing: bool, focused: bool, active: bool, heat: u8) -> Inputs {
        Inputs { playing, focused, active, moving: true, heat }
    }

    #[test]
    fn a_still_screen_ticks_once_a_second_and_work_in_motion_keeps_thirty() {
        let still = Inputs { playing: false, focused: true, active: false, moving: false, heat: 0 };
        assert_eq!(fps(&still), 1);
        assert_eq!(fps(&Inputs { focused: false, ..still }), 1);
        assert_eq!(fps(&Inputs { moving: true, ..still }), 30);
        assert_eq!(fps(&Inputs { active: true, ..still }), 60, "input still gets the full rate");
        assert_eq!(fps(&Inputs { playing: true, ..still }), 60);
        assert_eq!(wait(1), Some(Duration::from_secs(1)));
    }

    #[test]
    fn each_source_of_background_motion_keeps_the_screen_awake() {
        let none = Sources::default();
        assert!(!none.any());
        for s in [
            Sources { loading: true, ..none },
            Sources { scanning: true, ..none },
            Sources { analysing: true, ..none },
            Sources { stems: true, ..none },
            Sources { recording: true, ..none },
        ] {
            assert!(s.any(), "{s:?}");
            let f = fps(&Inputs { playing: false, focused: true, active: false, moving: s.any(), heat: 0 });
            assert_eq!(f, 30, "{s:?}");
        }
    }

    #[test]
    fn a_still_screen_asks_for_the_next_frame_no_sooner_than_a_second() {
        let ctx = eframe::egui::Context::default();
        let screen = eframe::egui::Rect::from_min_size(Default::default(), eframe::egui::vec2(200.0, 100.0));
        let raw = || eframe::egui::RawInput { screen_rect: Some(screen), focused: true, ..Default::default() };
        // the first frame of a context always asks for a second one (fonts, layout): the still screen is judged on the next
        let _ = ctx.run_ui(raw(), |ui| ask(ui.ctx(), false, true, false, Sources::default()));
        let _ = ctx.run_ui(raw(), |ui| ask(ui.ctx(), false, true, false, Sources::default()));
        let out = ctx.run_ui(raw(), |ui| ask(ui.ctx(), false, true, false, Sources::default()));
        let d = out.viewport_output[&eframe::egui::ViewportId::ROOT].repaint_delay;
        assert!(d >= Duration::from_millis(900), "a still screen asked for a frame after {d:?}");
        let out = ctx.run_ui(raw(), |ui| ask(ui.ctx(), false, true, false, Sources { loading: true, ..Default::default() }));
        assert!(out.viewport_output[&eframe::egui::ViewportId::ROOT].repaint_delay <= Duration::from_millis(40));
    }

    #[test]
    fn a_moving_screen_runs_at_thirty_and_a_playing_deck_at_sixty() {
        assert_eq!(fps(&i(false, true, false, 0)), 30);
        assert_eq!(fps(&i(true, true, false, 0)), 60);
        assert_eq!(fps(&i(false, true, true, 0)), 60, "input in the last two seconds keeps the full rate");
    }

    #[test]
    fn a_window_not_in_front_drops_when_still_and_keeps_most_when_a_deck_plays() {
        assert_eq!(fps(&i(false, false, false, 0)), 10);
        assert_eq!(fps(&i(true, false, false, 0)), 40);
    }

    #[test]
    fn the_heat_levels_lower_the_rate() {
        assert_eq!(fps(&i(false, true, false, 1)), 20);
        assert_eq!(fps(&i(false, true, false, 2)), 10);
        assert_eq!(fps(&i(false, true, false, 5)), 10);
        assert_eq!(fps(&i(true, true, false, 1)), 60);
        assert_eq!(fps(&i(true, true, false, 2)), 45);
        assert_eq!(fps(&i(true, false, false, 3)), 40);
    }

    #[test]
    fn the_wait_is_the_frame_time_and_none_at_the_full_rate() {
        assert_eq!(wait(60), None);
        assert_eq!(wait(30), Some(Duration::from_micros(33_333)));
        assert_eq!(wait(10), Some(Duration::from_millis(100)));
    }

    #[test]
    fn input_counts_for_two_seconds() {
        let t0 = Instant::now();
        assert!(active(true, t0));
        assert!(active(false, t0 + Duration::from_millis(1900)));
        assert!(!active(false, t0 + Duration::from_millis(2100)));
    }

    fn eng() -> crate::engine::Engine {
        crate::engine::Engine::new(44100.0)
    }

    #[test]
    fn a_gain_glide_keeps_the_screen_awake_until_it_is_there() {
        let mut e = eng();
        assert!(!crate::app::App::frame_stepped_sources(&e, false, false).any(), "nothing to step: still");
        e.decks[0].gain_target = Some(0.9);
        let s = crate::app::App::frame_stepped_sources(&e, false, false);
        assert!(s.gliding && s.any(), "a deck gliding its gain knob must keep the screen moving");
        e.decks[0].gain_target = None;
        assert!(!crate::app::App::frame_stepped_sources(&e, false, false).any(), "arrived: the screen may rest");
    }

    #[test]
    fn cruise_on_keeps_the_screen_awake_even_with_every_deck_paused() {
        let e = eng();
        assert!(!e.decks.iter().any(|d| d.playing));
        let s = crate::app::App::frame_stepped_sources(&e, true, false);
        assert!(s.cruising && s.any());
    }

    #[test]
    fn a_soak_or_test_run_forces_the_screen_to_keep_the_idle_rate() {
        let e = eng();
        let s = crate::app::App::frame_stepped_sources(&e, false, true);
        assert!(s.testing && s.any());
    }

    /// Frames at 60, 10 and 1 a second over the same 6 s of wall time give the same script time (injected clock).
    #[test]
    fn the_run_clock_counts_real_time_whatever_the_frame_rate() {
        for fps in [60u32, 10, 1] {
            let t0 = Instant::now();
            let mut c = FrameClock::default();
            let mut script = 0.0;
            for k in 0..=(6 * fps) {
                script += c.tick(t0 + Duration::from_micros(k as u64 * 1_000_000 / fps as u64));
            }
            assert!((script - 6.0).abs() < 0.01, "at {fps} fps 6 s of wall time gave {script} s of script time");
        }
    }

    #[test]
    fn a_long_stall_counts_for_at_most_two_seconds_of_script_time() {
        let t0 = Instant::now();
        let mut c = FrameClock::default();
        assert_eq!(c.tick(t0), 0.0);
        assert_eq!(c.tick(t0 + Duration::from_secs(600)), MAX_RUN_DT);
    }

    /// What the old step did: egui's dt after a delayed repaint is 1/60 whatever the rate, so the script clock ran at fps/60.
    #[test]
    fn the_old_fixed_step_would_have_run_slow_at_ten_frames_a_second() {
        let old: f64 = (0..=60).map(|_| 1.0 / 60.0).sum(); // 6 s of wall time at 10 fps = 60 frames
        assert!(old < 1.1, "the fixed step gives {old} s for 6 s of wall time: a sixth");
    }
}
