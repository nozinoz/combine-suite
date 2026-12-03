//! Gig safety (HV-214 follow-up, Strategy 25 Nov): a lost, outdated or invalid display must never stop the music.
//!
//! Until now nothing replaced wgpu's default uncaptured-error handler, which PANICS ("Handling wgpu errors as fatal by default",
//! wgpu-30.0.1 `backend/wgpu_core.rs:692`), and egui-wgpu's default surface policy asks for an immediate repaint after every
//! `Outdated` (a tight loop while the display is gone). `Surface::configure` on an invalid surface sends its error to that handler
//! (`wgpu_core.rs:3975-3981`), and a panic on the main thread ends the process, audio threads included. Released 1.0.2 has the same
//! path (same eframe 0.37.0 / wgpu 30.0.1, no handler).
//!
//! What this module does:
//! * `install_handler`: a device error handler that never panics; one health line per EPISODE ("surface_error: <text>"), and
//!   "display_back" after 2 s without an error;
//! * `install_policy`: our own `on_surface_status`: Outdated reconfigures at most every 250 ms; Lost recreates the surface at once the
//!   first time, then after 1 s, doubling to 5 s; Occluded, Timeout and anything else skip the frame; no repaint request is made here, so
//!   there is no tight loop while the display is gone;
//! * while an episode lasts the screen's frame rate is capped (`EPISODE_FPS`): the UI is not drawn anyway and the engine keeps its link.
//!
//! Cost when the display is fine: `tick()` is one atomic load a frame; nothing else runs.

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use eframe::egui_wgpu::SurfaceErrorAction;

/// Reconfigure after `Outdated` at most this often.
pub const RECONFIGURE_EVERY: Duration = Duration::from_millis(250);
/// The first wait before a second recreate of a lost surface; doubles up to `RECREATE_MAX`.
pub const RECREATE_FIRST: Duration = Duration::from_secs(1);
pub const RECREATE_MAX: Duration = Duration::from_secs(5);
/// An episode ends after this long without an error.
pub const CLEAN_FOR: Duration = Duration::from_secs(2);
/// The most frames a second the screen asks for during an episode.
pub const EPISODE_FPS: u32 = 5;

/// What the surface said (a copy of wgpu's `CurrentSurfaceTexture` without the texture).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Status {
    Outdated,
    Lost,
    Occluded,
    Timeout,
    Other,
}

/// What the policy asks for (egui-wgpu's own `SurfaceErrorAction` has neither `Debug` nor `PartialEq`, so the tests could not compare it).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    Reconfigure,
    Recreate,
    Skip,
}

impl Act {
    pub fn to_wgpu(self) -> SurfaceErrorAction {
        match self {
            Act::Reconfigure => SurfaceErrorAction::Reconfigure,
            Act::Recreate => SurfaceErrorAction::RecreateSurface,
            Act::Skip => SurfaceErrorAction::SkipFrame,
        }
    }
}

/// What is written to the health log.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Started(String),
    Back { episodes: u32 },
}

/// The policy and the episode counter, with the clock passed in (so the tests drive it).
#[derive(Default, Debug)]
pub struct Policy {
    last_reconfigure: Option<Instant>,
    last_recreate: Option<Instant>,
    recreate_wait: Duration,
    last_error: Option<Instant>,
    in_episode: bool,
    pub episodes: u32,
}

impl Policy {
    /// The action for a surface status that is not a success, and the log line it makes, if any.
    pub fn on_status(&mut self, s: Status, now: Instant) -> (Act, Option<Event>) {
        match s {
            Status::Outdated => {
                // routine on a resize: no episode, but never a tight reconfigure loop
                if self.last_reconfigure.is_none_or(|t| now.duration_since(t) >= RECONFIGURE_EVERY) {
                    self.last_reconfigure = Some(now);
                    (Act::Reconfigure, None)
                } else {
                    (Act::Skip, None)
                }
            }
            Status::Lost => {
                let ev = self.error(now, "the surface was lost");
                if self.last_recreate.is_none_or(|t| now.duration_since(t) >= self.recreate_wait) {
                    self.last_recreate = Some(now);
                    self.recreate_wait = if self.recreate_wait.is_zero() { RECREATE_FIRST } else { (self.recreate_wait * 2).min(RECREATE_MAX) };
                    (Act::Recreate, ev)
                } else {
                    (Act::Skip, ev)
                }
            }
            Status::Occluded => (Act::Skip, None),
            Status::Timeout => (Act::Skip, self.error(now, "the surface timed out")),
            Status::Other => (Act::Skip, self.error(now, "the surface gave no frame")),
        }
    }

    /// An error from the device's uncaptured-error handler (a failed configure, an invalid surface, ...).
    pub fn device_error(&mut self, text: &str, now: Instant) -> Option<Event> {
        self.error(now, text)
    }

    fn error(&mut self, now: Instant, text: &str) -> Option<Event> {
        self.last_error = Some(now);
        if self.in_episode {
            return None;
        }
        self.in_episode = true;
        self.episodes += 1;
        self.recreate_wait = Duration::ZERO;
        self.last_recreate = None;
        Some(Event::Started(flatten(text)))
    }

    /// Called now and then: the episode ends after `CLEAN_FOR` without an error.
    pub fn tick(&mut self, now: Instant) -> Option<Event> {
        if self.in_episode && self.last_error.is_some_and(|t| now.duration_since(t) >= CLEAN_FOR) {
            self.in_episode = false;
            return Some(Event::Back { episodes: self.episodes });
        }
        None
    }

    pub fn in_episode(&self) -> bool {
        self.in_episode
    }
}

/// One line of text (wgpu's messages carry newlines and blank lines).
pub fn flatten(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The frame rate under an episode: at most `EPISODE_FPS`.
pub fn episode_cap(fps: u32, in_episode: bool) -> u32 {
    if in_episode { fps.min(EPISODE_FPS) } else { fps }
}

static GUARD: OnceLock<Mutex<Policy>> = OnceLock::new();
static IN_EPISODE: AtomicBool = AtomicBool::new(false);

fn guard() -> &'static Mutex<Policy> {
    GUARD.get_or_init(|| Mutex::new(Policy::default()))
}

fn log(ev: Option<Event>) {
    match ev {
        Some(Event::Started(text)) => crate::health::event("surface_error", &format!("the display or its surface failed: {text}; the screen is skipped and retried, the sound goes on")),
        Some(Event::Back { episodes }) => crate::health::event("display_back", &format!("no surface error for {} s: the display works again (episode {episodes} of this run)", CLEAN_FOR.as_secs())),
        None => {}
    }
}

/// A frame came back without a texture: the policy's action. Never panics.
pub fn status_action(s: &eframe::wgpu::CurrentSurfaceTexture) -> SurfaceErrorAction {
    use eframe::wgpu::CurrentSurfaceTexture as C;
    let st = match s {
        C::Outdated => Status::Outdated,
        C::Lost => Status::Lost,
        C::Occluded => Status::Occluded,
        C::Timeout => Status::Timeout,
        _ => Status::Other,
    };
    let (action, ev) = {
        let mut g = guard().lock().unwrap_or_else(|e| e.into_inner());
        let r = g.on_status(st, Instant::now());
        IN_EPISODE.store(g.in_episode(), Relaxed);
        r
    };
    log(ev);
    action.to_wgpu()
}

/// The device reported an error that wgpu would otherwise have turned into a panic.
pub fn device_error(text: &str) {
    let ev = {
        let mut g = guard().lock().unwrap_or_else(|e| e.into_inner());
        let ev = g.device_error(text, Instant::now());
        IN_EPISODE.store(g.in_episode(), Relaxed);
        ev
    };
    log(ev);
}

/// Once a frame: one atomic load when the display is fine.
pub fn tick() {
    if !IN_EPISODE.load(Relaxed) {
        return;
    }
    let ev = {
        let mut g = guard().lock().unwrap_or_else(|e| e.into_inner());
        let ev = g.tick(Instant::now());
        IN_EPISODE.store(g.in_episode(), Relaxed);
        ev
    };
    log(ev);
}

/// An episode is going on (the screen's rate is capped).
pub fn in_episode() -> bool {
    IN_EPISODE.load(Relaxed)
}

/// Our surface policy instead of egui-wgpu's default.
pub fn install_policy(options: &mut eframe::NativeOptions) {
    options.wgpu_options.on_surface_status = Arc::new(|s| status_action(s));
}

/// Our error handler on the device instead of wgpu's panicking default.
pub fn install_handler(device: &eframe::wgpu::Device) {
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    device.on_uncaptured_error(Arc::new(|e| {
        let text = e.to_string().replace(char::from(10), " ");
        // HV-095: the first 20 errors and then every 100th also go to the log as gpu_error, so a storm cannot fill it
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if n < 20 || n % 100 == 0 {
            crate::health::event("gpu_error", &format!("{text} (graphics error {}; the window carries on)", n + 1));
        }
        device_error(&text);
    }));
}

/// Test builds only: `HARVESTA_TEST_SURFACE_FAULT=<seconds>` makes wgpu raise a real validation error through the device's error sink
/// every half second for that long (an invalid texture, the same sink a failed `Surface::configure` uses), so a run can show that the
/// app keeps running, the audio callbacks go on and exactly one episode is logged.
pub fn start_test_fault(device: eframe::wgpu::Device) {
    if !crate::build_info::test_build() {
        return;
    }
    let Some(secs) = std::env::var("HARVESTA_TEST_SURFACE_FAULT").ok().and_then(|v| v.trim().parse::<u64>().ok()).filter(|s| *s > 0) else { return };
    crate::health::event("test_run", &format!("HARVESTA_TEST_SURFACE_FAULT: a device error every 0.5 s for {secs} s, starting in 20 s"));
    let _ = std::thread::Builder::new().name("surface-fault".into()).spawn(move || {
        std::thread::sleep(Duration::from_secs(20));
        for _ in 0..secs * 2 {
            let _ = device.create_texture(&eframe::wgpu::TextureDescriptor {
                label: Some("surface fault"),
                size: eframe::wgpu::Extent3d { width: 0, height: 1, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: eframe::wgpu::TextureDimension::D2,
                format: eframe::wgpu::TextureFormat::Rgba8Unorm,
                usage: eframe::wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            std::thread::sleep(Duration::from_millis(500));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The script's injection (20 errors, 0.5 s apart) as the handler's closure feeds it (`Policy::device_error`): ONE surface_error, the screen at the 5 fps cap, display_back after 2 s clean.
    #[test]
    fn twenty_injected_errors_make_one_episode_capped_at_5_fps_then_display_back() {
        let (mut p, t0) = (Policy::default(), Instant::now());
        let mut started = 0;
        for i in 0..20u64 {
            if let Some(Event::Started(_)) = p.device_error("surface fault", at(t0, i * 500)) {
                started += 1;
            }
        }
        assert_eq!(started, 1, "one surface_error per episode");
        assert!(p.in_episode());
        assert_eq!(episode_cap(60, true), EPISODE_FPS);
        assert!(p.tick(at(t0, 9_500 + 1_000)).is_none(), "1 s clean: still in the episode");
        assert!(matches!(p.tick(at(t0, 9_500 + 2_100)), Some(Event::Back { .. })), "2 s clean: display_back");
        assert!(!p.in_episode());
    }

    /// int.61: App::new registered a second handler after main.rs's, so the guard never saw a device error. Exactly one registration may exist.
    #[test]
    fn only_this_module_registers_the_device_error_handler() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut found = Vec::new();
        for e in std::fs::read_dir(&dir).unwrap().flatten() {
            let p = e.path();
            if p.extension().map_or(false, |x| x == "rs") {
                let text = std::fs::read_to_string(&p).unwrap();
                for l in text.lines() {
                    let t = l.trim_start();
                    if !t.starts_with("//") && !t.contains("contains(") && t.contains(".on_uncaptured_error(") {
                        found.push(p.file_name().unwrap().to_string_lossy().to_string());
                    }
                }
            }
        }
        assert_eq!(found, vec!["surface_guard.rs".to_string()], "a later handler replaces ours: {found:?}");
    }

    fn at(t0: Instant, ms: u64) -> Instant {
        t0 + Duration::from_millis(ms)
    }

    #[test]
    fn outdated_reconfigures_at_most_every_250_ms_and_is_no_episode() {
        let (mut p, t0) = (Policy::default(), Instant::now());
        assert_eq!(p.on_status(Status::Outdated, t0).0, Act::Reconfigure);
        // a burst of Outdated in the next 240 ms: skipped, no repaint loop
        for ms in [1, 16, 100, 240] {
            assert_eq!(p.on_status(Status::Outdated, at(t0, ms)).0, Act::Skip, "{ms} ms");
        }
        assert_eq!(p.on_status(Status::Outdated, at(t0, 250)).0, Act::Reconfigure);
        assert!(!p.in_episode() && p.episodes == 0, "a resize is routine, not an episode");
    }

    #[test]
    fn a_lost_surface_is_recreated_at_once_then_after_1_2_4_5_seconds() {
        let (mut p, t0) = (Policy::default(), Instant::now());
        let mut when = vec![];
        let mut last = 0;
        // frames every 100 ms for 20 s
        for k in 0..200u64 {
            if p.on_status(Status::Lost, at(t0, k * 100)).0 == Act::Recreate {
                when.push(k * 100 - last);
                last = k * 100;
            }
        }
        // first at 0, then +1 s, +2 s, +4 s, then +5 s each
        assert_eq!(&when[..5], &[0, 1000, 2000, 4000, 5000], "{when:?}");
        assert!(when[4..].iter().all(|w| *w == 5000), "{when:?}");
    }

    #[test]
    fn occluded_is_skipped_silently_timeout_and_the_rest_are_skipped_and_counted() {
        let (mut p, t0) = (Policy::default(), Instant::now());
        assert_eq!(p.on_status(Status::Occluded, t0), (Act::Skip, None));
        assert!(!p.in_episode(), "a minimised window is no failure");
        let (a, ev) = p.on_status(Status::Timeout, at(t0, 10));
        assert_eq!(a, Act::Skip);
        assert!(matches!(ev, Some(Event::Started(_))) && p.in_episode());
        assert_eq!(p.on_status(Status::Other, at(t0, 20)).0, Act::Skip);
    }

    #[test]
    fn many_errors_are_one_episode_that_ends_two_seconds_after_the_last() {
        let (mut p, t0) = (Policy::default(), Instant::now());
        let mut started = 0;
        // a device error every 500 ms for 10 s
        for k in 0..20u64 {
            if let Some(Event::Started(_)) = p.device_error("Validation Error\n\nCaused by:\n  In Surface::configure\n    Invalid surface", at(t0, k * 500)) {
                started += 1;
            }
        }
        assert_eq!(started, 1, "exactly one episode line");
        assert!(p.tick(at(t0, 9_500 + 1_999)).is_none(), "not yet: 2 s without an error are needed");
        assert_eq!(p.tick(at(t0, 9_500 + 2_000)), Some(Event::Back { episodes: 1 }));
        assert!(p.tick(at(t0, 20_000)).is_none() && !p.in_episode(), "said once");
        // a later failure is a second episode
        assert!(matches!(p.device_error("again", at(t0, 30_000)), Some(Event::Started(_))));
        assert_eq!(p.episodes, 2);
    }

    #[test]
    fn the_logged_text_is_one_line() {
        assert_eq!(flatten("Validation Error\n\nCaused by:\n  In Surface::configure\n    Invalid surface"), "Validation Error Caused by: In Surface::configure Invalid surface");
    }

    #[test]
    fn an_episode_caps_the_screen_at_five_frames_a_second() {
        assert_eq!(episode_cap(60, true), 5);
        assert_eq!(episode_cap(40, true), 5);
        assert_eq!(episode_cap(1, true), 1, "a still tick stays a still tick");
        assert_eq!(episode_cap(60, false), 60, "a working display is not touched");
    }
}
