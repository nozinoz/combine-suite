//! The main window remembers its position, size and maximised state between runs (HV-009).
//!
//! eframe's own window persistence needs its `persistence` feature (not enabled here), so the
//! state is kept in `window.txt` next to the settings (`%APPDATA%\Harvesta`). It is written a
//! moment after the window stops changing and again when it closes, and read before the window
//! is created. Rects are stored in physical pixels (what the monitors are measured in), with the
//! scale they were measured at, so a saved window can be checked against the screens that exist
//! now: if it would be off every screen (a monitor was unplugged, the resolution changed), the
//! window opens at its default size instead.

use eframe::egui;

/// The window's normal (not maximised) outer position and inner size, in physical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WinState {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// Physical pixels per logical point when this was saved.
    pub ppp: f32,
    pub maximized: bool,
}

/// A screen (or any rectangle) in physical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PxRect {
    pub l: f32,
    pub t: f32,
    pub r: f32,
    pub b: f32,
}

/// What the window is created with (logical points, as eframe wants them).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plan {
    pub size: [f32; 2],
    /// `None`: the system places it.
    pub pos: Option<[f32; 2]>,
    pub maximized: bool,
}

/// At least this much of the title bar (physical pixels) must be on a screen to grab the window.
const MIN_GRAB_W: f32 = 120.0;
const MIN_GRAB_H: f32 = 24.0;
/// Height of the strip along the top of the window that counts as its title bar.
const TITLE_H: f32 = 40.0;
/// Saved sizes outside these are damage (a half-written file, a minimised window).
const MIN_SIZE: f32 = 200.0;
const MAX_SIZE: f32 = 20000.0;

impl WinState {
    pub fn to_text(&self) -> String {
        format!("x={}\ny={}\nw={}\nh={}\nppp={}\nmaximized={}\n", self.x, self.y, self.w, self.h, self.ppp, u8::from(self.maximized))
    }

    /// Reads the file's text; `None` if anything is missing or not a sane number.
    pub fn from_text(text: &str) -> Option<WinState> {
        let (mut x, mut y, mut w, mut h, mut ppp, mut max) = (None, None, None, None, None, false);
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            let n = || v.trim().parse::<f32>().ok().filter(|n| n.is_finite());
            match k.trim() {
                "x" => x = n(),
                "y" => y = n(),
                "w" => w = n(),
                "h" => h = n(),
                "ppp" => ppp = n(),
                "maximized" => max = v.trim() == "1",
                _ => {}
            }
        }
        let s = WinState { x: x?, y: y?, w: w?, h: h?, ppp: ppp?, maximized: max };
        let sane = (MIN_SIZE..=MAX_SIZE).contains(&s.w) && (MIN_SIZE..=MAX_SIZE).contains(&s.h) && s.ppp > 0.25 && s.ppp < 16.0 && s.x.abs() < 100_000.0 && s.y.abs() < 100_000.0;
        sane.then_some(s)
    }

    /// The title-bar strip of the window, to test against the screens.
    fn grab_strip(&self) -> PxRect {
        PxRect { l: self.x, t: self.y, r: self.x + self.w, b: self.y + TITLE_H.min(self.h) }
    }
}

/// The window can be reached: a usable piece of its title bar lies on some screen. With no screen
/// list (not Windows, or the query failed) the window is trusted.
pub fn on_screen(strip: PxRect, monitors: &[PxRect]) -> bool {
    monitors.is_empty()
        || monitors.iter().any(|m| {
            let w = strip.r.min(m.r) - strip.l.max(m.l);
            let h = strip.b.min(m.b) - strip.t.max(m.t);
            w >= MIN_GRAB_W && h >= MIN_GRAB_H
        })
}

/// How to create the window: the saved one if it is still on a screen, else the default.
pub fn plan(saved: Option<&WinState>, monitors: &[PxRect], default_size: [f32; 2], min_size: [f32; 2]) -> Plan {
    let default = Plan { size: default_size, pos: None, maximized: false };
    let Some(s) = saved else { return default };
    if !on_screen(s.grab_strip(), monitors) {
        return default;
    }
    Plan {
        size: [(s.w / s.ppp).max(min_size[0]), (s.h / s.ppp).max(min_size[1])],
        pos: Some([s.x / s.ppp, s.y / s.ppp]),
        maximized: s.maximized,
    }
}

fn file() -> std::path::PathBuf {
    crate::library::data_file("window.txt")
}

/// The saved window state, if any.
pub fn load() -> Option<WinState> {
    WinState::from_text(&std::fs::read_to_string(file()).ok()?)
}

fn store(s: &WinState) {
    crate::library::write_data("window.txt", &s.to_text());
}

/// The screens, in physical pixels (virtual-desktop coordinates, as windows are placed in).
#[cfg(windows)]
pub fn monitors() -> Vec<PxRect> {
    #[repr(C)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }
    #[link(name = "user32")]
    unsafe extern "system" {
        fn EnumDisplayMonitors(hdc: isize, clip: *const Rect, cb: unsafe extern "system" fn(isize, isize, *const Rect, isize) -> i32, data: isize) -> i32;
    }
    unsafe extern "system" fn each(_mon: isize, _hdc: isize, r: *const Rect, data: isize) -> i32 {
        // SAFETY: `data` is the Vec passed below and `r` the monitor rectangle Windows hands over.
        unsafe {
            let list = &mut *(data as *mut Vec<PxRect>);
            let r = &*r;
            list.push(PxRect { l: r.left as f32, t: r.top as f32, r: r.right as f32, b: r.bottom as f32 });
        }
        1
    }
    let mut list: Vec<PxRect> = Vec::new();
    // SAFETY: the callback runs inside this call, while `list` is alive.
    unsafe { EnumDisplayMonitors(0, std::ptr::null(), each, &mut list as *mut Vec<PxRect> as isize) };
    list
}

#[cfg(not(windows))]
pub fn monitors() -> Vec<PxRect> {
    Vec::new()
}

/// Watches the live window each frame and keeps `window.txt` current.
#[derive(Default)]
pub struct Tracker {
    /// The newest normal-window state seen, and since when it has not changed.
    pending: Option<(WinState, f64)>,
    /// What is in the file.
    saved: Option<WinState>,
    /// The first frames have been checked that the window is reachable.
    checked: bool,
    /// The last normal (not maximised) rect, kept while the window is maximised.
    normal: Option<WinState>,
}

/// The state must hold still this long (seconds) before it is written (a drag is many changes).
const SETTLE: f64 = 0.6;

impl Tracker {
    /// Starts from what the file held, so an unchanged window is not rewritten.
    pub fn new(saved: Option<WinState>) -> Tracker {
        Tracker { saved, normal: saved, ..Default::default() }
    }

    /// Call once per frame. `closing`: the window is being closed (write now).
    pub fn step(&mut self, ctx: &egui::Context, closing: bool) {
        let (inner, outer, minimized, maximized, fullscreen, native) = ctx.input(|i| {
            let v = i.viewport();
            (v.inner_rect, v.outer_rect, v.minimized.unwrap_or(false), v.maximized.unwrap_or(false), v.fullscreen.unwrap_or(false), v.native_pixels_per_point)
        });
        let (Some(inner), Some(outer)) = (inner, outer) else { return };
        // points -> physical pixels: egui's own scale (it includes the zoom factor)
        let ppp = ctx.pixels_per_point();
        let native = native.unwrap_or(ppp).max(0.01);
        self.check_reachable(ctx, outer, ppp);
        if minimized || fullscreen {
            // Windows reports a minimised window far off screen: keep what was known
            return;
        }
        let now = ctx.input(|i| i.time);
        let cur = if maximized {
            // only the flag changes; the rect to return to stays the last normal one
            match self.normal {
                Some(n) => WinState { maximized: true, ..n },
                None => return,
            }
        } else {
            let s = WinState { x: outer.min.x * ppp, y: outer.min.y * ppp, w: inner.width() * ppp, h: inner.height() * ppp, ppp: native, maximized: false };
            self.normal = Some(s);
            s
        };
        if Some(cur) != self.pending.map(|p| p.0) {
            self.pending = Some((cur, now));
        }
        let Some((p, since)) = self.pending else { return };
        let differs = self.saved.is_none_or(|s| !close_enough(&s, &p));
        if differs && (closing || now - since >= SETTLE) && WinState::from_text(&p.to_text()).is_some() {
            store(&p);
            self.saved = Some(p);
        }
    }

    /// A few frames in: if the window ended up where no screen shows its title bar (the screens
    /// changed in a way the check at start could not see, e.g. another scale), bring it back to
    /// the default size in the middle of its screen.
    fn check_reachable(&mut self, ctx: &egui::Context, outer: egui::Rect, ppp: f32) {
        if self.checked || ctx.cumulative_frame_nr() < 3 {
            return;
        }
        self.checked = true;
        let strip = PxRect { l: outer.min.x * ppp, t: outer.min.y * ppp, r: outer.max.x * ppp, b: outer.min.y * ppp + TITLE_H.min(outer.height() * ppp) };
        if on_screen(strip, &monitors()) {
            return;
        }
        let screen = ctx.input(|i| i.viewport().monitor_size).unwrap_or(egui::vec2(1920.0, 1080.0));
        let size = egui::vec2(outer.width().min(screen.x), outer.height().min(screen.y));
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
        ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(egui::pos2(((screen.x - size.x) / 2.0).max(0.0), ((screen.y - size.y) / 2.0).max(0.0))));
    }
}

/// Same window, give or take a pixel (rounding between points and pixels).
fn close_enough(a: &WinState, b: &WinState) -> bool {
    a.maximized == b.maximized && (a.x - b.x).abs() < 1.5 && (a.y - b.y).abs() < 1.5 && (a.w - b.w).abs() < 1.5 && (a.h - b.h).abs() < 1.5
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(l: f32, t: f32, r: f32, b: f32) -> PxRect {
        PxRect { l, t, r, b }
    }
    fn state(x: f32, y: f32) -> WinState {
        WinState { x, y, w: 1600.0, h: 1000.0, ppp: 1.25, maximized: false }
    }
    const DEF: [f32; 2] = [1280.0, 990.0];
    const MIN: [f32; 2] = [1100.0, 700.0];

    #[test]
    fn text_round_trip() {
        let s = WinState { x: -1920.0, y: 35.5, w: 1600.0, h: 1000.0, ppp: 1.25, maximized: true };
        assert_eq!(WinState::from_text(&s.to_text()), Some(s));
    }

    #[test]
    fn damaged_text_is_refused() {
        assert_eq!(WinState::from_text(""), None);
        assert_eq!(WinState::from_text("x=10\ny=10\nw=1000\n"), None);
        assert_eq!(WinState::from_text("x=10\ny=10\nw=1000\nh=NaN\nppp=1\n"), None);
        // a minimised window's size
        assert_eq!(WinState::from_text("x=-32000\ny=-32000\nw=160\nh=28\nppp=1\n"), None);
        assert_eq!(WinState::from_text("x=0\ny=0\nw=1000\nh=800\nppp=0\n"), None);
    }

    #[test]
    fn saved_window_on_a_screen_is_reused() {
        let screens = [screen(0.0, 0.0, 2560.0, 1440.0)];
        let p = plan(Some(&state(100.0, 50.0)), &screens, DEF, MIN);
        assert_eq!(p.pos, Some([80.0, 40.0]));
        assert_eq!(p.size, [1280.0, 800.0]);
        assert!(!p.maximized);
    }

    #[test]
    fn maximised_flag_is_kept() {
        let screens = [screen(0.0, 0.0, 2560.0, 1440.0)];
        let s = WinState { maximized: true, ..state(100.0, 50.0) };
        assert!(plan(Some(&s), &screens, DEF, MIN).maximized);
    }

    #[test]
    fn window_on_an_unplugged_monitor_falls_back_to_the_default() {
        // it was on a second screen to the right; now only the first is there
        let screens = [screen(0.0, 0.0, 1920.0, 1080.0)];
        let p = plan(Some(&state(2200.0, 100.0)), &screens, DEF, MIN);
        assert_eq!(p, Plan { size: DEF, pos: None, maximized: false });
        // a maximised window of that screen does not come back maximised either
        let s = WinState { maximized: true, ..state(2200.0, 100.0) };
        assert_eq!(plan(Some(&s), &screens, DEF, MIN), Plan { size: DEF, pos: None, maximized: false });
    }

    #[test]
    fn window_on_a_screen_left_of_the_main_one_is_found() {
        let screens = [screen(-1920.0, 0.0, 0.0, 1080.0), screen(0.0, 0.0, 1920.0, 1080.0)];
        assert!(plan(Some(&state(-1800.0, 40.0)), &screens, DEF, MIN).pos.is_some());
    }

    #[test]
    fn only_the_title_bar_must_be_reachable() {
        let screens = [screen(0.0, 0.0, 1920.0, 1080.0)];
        // most of the window hangs off the right and bottom, but the title bar's left end shows
        assert!(on_screen(state(1700.0, 1000.0).grab_strip(), &screens));
        // 60 px of title bar is too little to grab
        assert!(!on_screen(state(1860.0, 100.0).grab_strip(), &screens));
        // title bar above the top of the screen
        assert!(!on_screen(state(100.0, -200.0).grab_strip(), &screens));
        // the minimised-window position
        assert!(!on_screen(state(-32000.0, -32000.0).grab_strip(), &screens));
    }

    #[test]
    fn no_saved_state_or_no_screen_list() {
        assert_eq!(plan(None, &[], DEF, MIN), Plan { size: DEF, pos: None, maximized: false });
        // the screens could not be listed: the saved window is trusted
        assert!(plan(Some(&state(100.0, 50.0)), &[], DEF, MIN).pos.is_some());
    }

    #[test]
    fn size_never_goes_below_the_minimum() {
        let s = WinState { w: 500.0, h: 300.0, ppp: 1.0, ..state(100.0, 50.0) };
        assert_eq!(plan(Some(&s), &[], DEF, MIN).size, MIN);
    }
}
