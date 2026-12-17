//! HV-172: the save path. A setting changed with every other Preferences panel closed (so the page's last panel is closed
//! too) is saved, and a restart reads it back. The panel-order tests prove the layout; this proves that no save waits for a
//! panel to be open (commit 2 had left the saves of three pages inside their last panel, and several panels inside others).
//!
//! The window is driven with real pointer events, with no screen and no sound card; the data folder of a test process is its
//! own temporary folder, so nothing of the user's is touched.

use std::path::PathBuf;
use std::sync::atomic::Ordering;

use eframe::egui;

use crate::ui_settings::PAGES;

fn on_big_stack<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    let _one_at_a_time = crate::visual_tests::render_lock().lock().unwrap_or_else(|e| e.into_inner());
    std::thread::Builder::new().name("prefs save".into()).stack_size(256 << 20).spawn(f).unwrap().join().expect("the prefs save test panicked")
}

/// One Preferences window driven with real pointer events.
struct Session {
    ctx: egui::Context,
    app: crate::app::App,
    frame: eframe::Frame,
    t: f64,
    shapes: Vec<egui::epaint::ClippedShape>,
}

impl Session {
    fn new(page: &str, external: bool) -> Session {
        crate::app::HEADLESS.store(true, Ordering::SeqCst);
        let ctx = egui::Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = crate::app::App::new(&cc, Some(PathBuf::from("headless.png")), false);
        crate::app::ShotOpts { layout: Some("Mixer".into()), decks: None, deck_size: None, external, no_mixer: false, wave_mode: None }.apply(&mut app);
        app.show_settings = true;
        app.prefs_full = false;
        app.settings_page = PAGES.iter().position(|p| *p == page).unwrap();
        let mut s = Session { ctx, app, frame: eframe::Frame::_new_kittest(), t: 0.0, shapes: Vec::new() };
        s.frames(8);
        s
    }

    fn frame(&mut self, events: Vec<egui::Event>) {
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, 800.0));
        let mut raw = egui::RawInput { screen_rect: Some(screen), time: Some(self.t), events, ..Default::default() };
        raw.viewports.insert(
            egui::ViewportId::ROOT,
            egui::ViewportInfo { native_pixels_per_point: Some(1.0), focused: Some(true), inner_rect: Some(screen), outer_rect: Some(screen), ..Default::default() },
        );
        self.t += 1.0 / 60.0;
        let app = &mut self.app;
        let frame = &mut self.frame;
        let mut out = self.ctx.run_ui(raw, |ui| eframe::App::ui(app, ui, frame));
        out.textures_delta.clear();
        self.shapes = out.shapes;
    }

    fn frames(&mut self, n: usize) {
        for _ in 0..n {
            self.frame(Vec::new());
        }
    }

    /// Every panel closed except `open` (the panel states a restart would read).
    fn close_all_but(&mut self, open: &str) {
        let (_, panels) = self.app.prefs_index.clone().expect("the pages were read");
        let mut keys: Vec<String> = panels.iter().map(|p| p.key.clone()).collect();
        keys.push(open.to_string());
        keys.sort();
        keys.dedup();
        self.app.prefs.panels = keys.iter().map(|k| format!("{}={}", k.replace(['|', '='], " "), if k == open { 1 } else { 0 })).collect::<Vec<_>>().join("|");
        self.frames(4);
    }

    /// The centre of the `nth` text of exactly this wording on screen.
    fn find(&self, text: &str, nth: usize) -> Option<egui::Pos2> {
        fn walk(s: &egui::epaint::Shape, text: &str, out: &mut Vec<egui::Pos2>) {
            match s {
                egui::epaint::Shape::Vec(v) => v.iter().for_each(|x| walk(x, text, out)),
                egui::epaint::Shape::Text(t) if t.galley.text() == text => out.push(t.galley.rect.translate(t.pos.to_vec2()).center()),
                _ => {}
            }
        }
        let mut found = Vec::new();
        for cs in &self.shapes {
            walk(&cs.shape, text, &mut found);
        }
        found.get(nth).copied()
    }

    fn click(&mut self, text: &str, nth: usize) -> Result<(), String> {
        let pos = self.find(text, nth).ok_or_else(|| format!("no text {text:?} (number {nth}) on screen: its panel is not open or the wording changed"))?;
        let ev = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        self.frame(vec![egui::Event::PointerMoved(pos)]);
        self.frame(vec![ev(true)]);
        self.frame(vec![ev(false)]);
        self.frames(4);
        Ok(())
    }
}

/// A new start: a fresh App with nothing from the last one, then what the saved files say.
fn restarted() -> (crate::app::App, crate::collection::BrowserPrefs) {
    crate::app::HEADLESS.store(true, Ordering::SeqCst);
    let ctx = egui::Context::default();
    let cc = eframe::CreationContext::_new_kittest(ctx);
    let mut app = crate::app::App::new(&cc, Some(PathBuf::from("headless.png")), false);
    let engine = app.engine.clone();
    {
        let mut e = engine.lock().unwrap();
        app.apply_settings(crate::app::Settings::load(), &mut e);
    }
    let browser = crate::collection::BrowserPrefs::load().unwrap_or_default();
    (app, browser)
}

type Check = fn(&crate::app::App, &crate::engine::Engine, &crate::collection::BrowserPrefs) -> bool;

struct Case {
    what: &'static str,
    page: &'static str,
    external: bool,
    panel: &'static str,
    /// What to click, in order: (text, which one of that text).
    clicks: &'static [(&'static str, usize)],
    changed: Check,
}

fn cases() -> Vec<Case> {
    use crate::app::StemSpeed;
    vec![
        Case { what: "Stem Separation: Speed while playing", page: "Analyze Options", external: false, panel: "Analyze Options/Stem Separation", clicks: &[("Instant", 0)], changed: |a, _, _| a.prefs.stems_speed == StemSpeed::Instant },
        Case { what: "Stem Separation: Eco stems (fewer threads)", page: "Analyze Options", external: false, panel: "Analyze Options/Stem Separation", clicks: &[("Eco stems (fewer threads)", 0)], changed: |a, _, _| a.prefs.stems_eco },
        Case { what: "Analyze Options: the stems vocal model (Advanced)", page: "Analyze Options", external: false, panel: "Analyze Options/Advanced", clicks: &[("Vocal model (slower)", 0)], changed: |a, _, _| a.prefs.stems_vocal },
        Case { what: "Browser Details: Allow Inline Editing", page: "Browser Details", external: false, panel: "Browser Details/Editing", clicks: &[("Allow Inline Editing in List Window", 0)], changed: |_, _, b| b.inline_edit != crate::collection::BrowserPrefs::default().inline_edit },
        Case { what: "File Management: Import Music-Folders at Startup", page: "File Management", external: false, panel: "File Management/File Management", clicks: &[("Import Music-Folders at Startup", 0)], changed: |_, _, b| b.import_at_startup != crate::collection::BrowserPrefs::default().import_at_startup },
        Case { what: "Output Monitor: Mono", page: "Output Routing", external: false, panel: "Output Routing/Output Monitor", clicks: &[("Mono", 0)], changed: |_, e, _| e.monitor_mono },
        Case { what: "Output Master: Mono", page: "Output Routing", external: false, panel: "Output Routing/Output Master", clicks: &[("Mono", 0)], changed: |_, e, _| e.master_mono },
        Case { what: "Output Record: the left channel", page: "Output Routing", external: false, panel: "Output Routing/Output Record", clicks: &[("- not connected -", 0), ("1: Out 1", 0)], changed: |_, e, _| e.outputs.record[0] == Some(0) },
        Case { what: "Loop Recorder output: Follow its source deck", page: "Output Routing", external: true, panel: "Output Routing/Loop Recorder output", clicks: &[("As now (Output Send, else the main output)", 0), ("Follow its source deck", 0)], changed: |_, e, _| e.ext.loop_output == crate::outputs::LoopOutput::Source },
        Case { what: "Multi-Core (the panel the Graphics notice was nested in)", page: "Audio Setup", external: false, panel: "Audio Setup/Multi-Core", clicks: &[("Multi-Core Processing", 0)], changed: |_, e, _| e.multicore },
        Case { what: "DJ Power Mode: No sleep and no screen-off", page: "Global Settings", external: false, panel: "Global Settings/DJ Power Mode", clicks: &[("No sleep and no screen-off", 0)], changed: |a, _, _| a.prefs.dj.on(crate::djmode::Feature::NoSleep) },
    ]
}

#[test]
fn a_setting_changed_with_every_other_panel_closed_is_saved_and_read_back_after_a_restart() {
    let results: Vec<String> = on_big_stack(|| {
        let mut bad = Vec::new();
        for c in cases() {
            let mut s = Session::new(c.page, c.external);
            if c.external {
                s.app.engine.lock().unwrap().mixing = crate::outputs::MixingMode::External;
                s.frames(4);
            }
            s.close_all_but(c.panel);
            // the target panel is the only one open, so the page's last panel is closed: a save that waited for it would be lost
            let before_ok = {
                let e = s.app.engine.lock().unwrap();
                (c.changed)(&s.app, &e, &s.app.lib.prefs)
            };
            let mut clicked = Ok(());
            for (text, nth) in c.clicks {
                clicked = clicked.and_then(|_| s.click(text, *nth));
            }
            if let Err(e) = clicked {
                bad.push(format!("{}: {e}", c.what));
                continue;
            }
            let now_ok = {
                let e = s.app.engine.lock().unwrap();
                (c.changed)(&s.app, &e, &s.app.lib.prefs)
            };
            if before_ok || !now_ok {
                bad.push(format!("{}: the click did not change the setting (before {before_ok}, after {now_ok})", c.what));
                continue;
            }
            // a restart reads it back from the saved files
            let (app2, browser2) = restarted();
            let e2 = app2.engine.lock().unwrap();
            if !(c.changed)(&app2, &e2, &browser2) {
                bad.push(format!("{}: changed, but NOT there after save and restart", c.what));
            }
        }
        bad
    });
    assert!(results.is_empty(), "{}", results.join("\n"));
}
