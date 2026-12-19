//! 1.0.2: no tooltip leaves the window. A pointer sweeps the main screen (the Mixer layout with the Loop Recorder and
//! the Audio Recorder open) at 1278 and 1024 pixels wide; at every stop, every tooltip that is showing must lie inside
//! the window. (The rc.1 delta found the Loop Recorder GAIN tip as one line running off the left edge.)

use std::path::PathBuf;
use std::sync::atomic::Ordering;

use eframe::egui;

/// The tooltips showing now: the rectangle of every visible area on the tooltip layer.
fn tooltip_rects(ctx: &egui::Context) -> Vec<egui::Rect> {
    ctx.memory(|m| {
        m.areas()
            .visible_layer_ids()
            .into_iter()
            .filter(|l| l.order == egui::Order::Tooltip)
            .filter_map(|l| m.area_rect(l.id))
            .collect()
    })
}

/// Every piece of text drawn this frame that reaches past the window: (its text, its rectangle).
fn text_outside(shapes: &[egui::epaint::ClippedShape], screen: egui::Rect) -> Vec<(String, egui::Rect)> {
    fn walk(s: &egui::epaint::Shape, screen: egui::Rect, out: &mut Vec<(String, egui::Rect)>) {
        match s {
            egui::epaint::Shape::Vec(v) => v.iter().for_each(|x| walk(x, screen, out)),
            egui::epaint::Shape::Text(t) => {
                let r = t.galley.rect.translate(t.pos.to_vec2());
                if r.min.x < screen.min.x - 0.5 || r.max.x > screen.max.x + 0.5 || r.min.y < screen.min.y - 0.5 || r.max.y > screen.max.y + 0.5 {
                    out.push((t.galley.text().to_string(), r));
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    for cs in shapes {
        walk(&cs.shape, screen, &mut out);
    }
    out
}

/// Sweeps the pointer over the screen in steps of `step` points; returns (tooltips seen, those outside the window).
fn sweep(w: f32, h: f32, step: f32, page: Option<usize>) -> (usize, Vec<String>) {
    crate::app::HEADLESS.store(true, Ordering::SeqCst);
    let ctx = egui::Context::default();
    let cc = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut app = crate::app::App::new(&cc, Some(PathBuf::from("headless.png")), false);
    crate::app::ShotOpts { layout: Some("Mixer".into()), decks: None, deck_size: None, external: true, no_mixer: false, wave_mode: None }.apply(&mut app);
    app.global[0] = crate::app::GlobalPanel::LoopRecorder;
    app.global[1] = crate::app::GlobalPanel::AudioRecorder;
    if let Some(p) = page {
        // the Preferences dialog on that page
        app.show_settings = true;
        app.prefs_full = false;
        app.settings_page = p;
    }
    let mut frame = eframe::Frame::_new_kittest();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(w, h));
    let mut t = 0.0f64;
    let mut run = |events: Vec<egui::Event>, app: &mut crate::app::App, frame: &mut eframe::Frame, t: &mut f64| -> Vec<egui::epaint::ClippedShape> {
        let mut raw = egui::RawInput { screen_rect: Some(screen), time: Some(*t), events, ..Default::default() };
        raw.viewports.insert(
            egui::ViewportId::ROOT,
            egui::ViewportInfo { native_pixels_per_point: Some(1.0), focused: Some(true), inner_rect: Some(screen), outer_rect: Some(screen), ..Default::default() },
        );
        *t += 1.0 / 60.0;
        let mut out = ctx.run_ui(raw, |ui| eframe::App::ui(app, ui, frame));
        out.textures_delta.clear();
        out.shapes
    };
    for _ in 0..24 {
        run(Vec::new(), &mut app, &mut frame, &mut t);
    }
    // the text that already runs past the window with no pointer over it (clipped by design) is not a hover's doing
    let baseline: Vec<String> = text_outside(&run(Vec::new(), &mut app, &mut frame, &mut t), screen).into_iter().map(|(s, _)| s).collect();
    // (after the app has set its own 0.5 s delay on its first frames) a tooltip shows at once, and with the pointer still or moving
    ctx.all_styles_mut(|s| {
        s.interaction.tooltip_delay = 0.0;
        s.interaction.show_tooltips_only_when_still = false;
    });
    let (mut seen, mut outside) = (0usize, Vec::new());
    let mut layers = std::collections::BTreeSet::new();
    let mut hovers = 0usize;
    let mut y = step / 2.0;
    while y < h {
        let mut x = step / 2.0;
        while x < w {
            run(vec![egui::Event::PointerMoved(egui::pos2(x, y))], &mut app, &mut frame, &mut t);
            let shapes = run(Vec::new(), &mut app, &mut frame, &mut t);
            for (txt, r) in text_outside(&shapes, screen) {
                if !baseline.contains(&txt) {
                    outside.push(format!("pointer at ({x:.0}, {y:.0}): hover text {:?} runs outside the window at {r:?}", txt.chars().take(60).collect::<String>()));
                }
            }
            for l in ctx.memory(|m| m.areas().visible_layer_ids()) {
                layers.insert(format!("{:?}", l.order));
            }
            if ctx.input(|i| i.pointer.hover_pos()).is_some() {
                hovers += 1;
            }
            for r in tooltip_rects(&ctx) {
                seen += 1;
                // half a point of rounding is not a defect
                if r.min.x < screen.min.x - 0.5 || r.min.y < screen.min.y - 0.5 || r.max.x > screen.max.x + 0.5 || r.max.y > screen.max.y + 0.5 {
                    outside.push(format!("pointer at ({x:.0}, {y:.0}): tooltip {r:?} leaves the {w:.0} x {h:.0} window"));
                }
            }
            x += step;
        }
        y += step;
    }
    if seen == 0 {
        outside.push(format!("diagnostic: pointer position known at {hovers} stops; layer orders seen: {layers:?}"));
    }
    (seen, outside)
}

/// Runs on a thread with a big stack, as the visual renders do (the UI needs one).
fn on_big_stack<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    let _one_at_a_time = crate::visual_tests::render_lock().lock().unwrap_or_else(|e| e.into_inner());
    std::thread::Builder::new().name("tooltip sweep".into()).stack_size(256 << 20).spawn(f).unwrap().join().expect("the sweep panicked")
}

#[test]
fn no_tooltip_leaves_the_window_at_1278_and_1024_wide() {
    for (w, h) in [(1278.0f32, 760.0f32), (1024.0, 700.0)] {
        let (seen, outside) = on_big_stack(move || sweep(w, h, 14.0, None));
        assert!(seen > 20, "the sweep at {w:.0} px found only {seen} tooltips: it is not reaching the controls ({})", outside.join("; "));
        assert!(outside.is_empty(), "{} tooltip(s) outside the window at {w:.0} px:\n{}", outside.len(), outside.iter().take(10).cloned().collect::<Vec<_>>().join("\n"));
    }
}

#[test]
fn the_text_check_finds_text_that_runs_off_the_window() {
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 300.0));
    let ctx = egui::Context::default();
    let mut shapes = Vec::new();
    let mut out = ctx.run_ui(egui::RawInput { screen_rect: Some(screen), ..Default::default() }, |ui| {
        let p = ui.painter();
        // the GAIN tip as it was: one long line from the knob, off the left edge
        p.text(egui::pos2(-120.0, 50.0), egui::Align2::LEFT_CENTER, "At +2.5 dB to match a mixer with faders and EQs open; adjust the GAIN dial for your rig.", egui::FontId::proportional(10.0), egui::Color32::WHITE);
        p.text(egui::pos2(20.0, 80.0), egui::Align2::LEFT_CENTER, "inside", egui::FontId::proportional(10.0), egui::Color32::WHITE);
    });
    out.textures_delta.clear();
    shapes.extend(out.shapes);
    let found = text_outside(&shapes, screen);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].0.starts_with("At +2.5 dB"));
}

/// Every Preferences page (the most text-heavy part of the app), at both widths. A coarser sweep than the main screen's:
/// the pages are made of rows of controls, not small knobs.
/// Slow (about 9 minutes), so it is not in the normal suite: run it before a release with
/// `cargo test --features asio,stems no_hover_text_leaves_the_window_on_any_preferences_page -- --ignored`.
#[test]
#[ignore = "perf-gate: renders every screen across permutations (~9 minutes, run before a release)"]
fn no_hover_text_leaves_the_window_on_any_preferences_page() {
    let pages = crate::ui_settings::PAGES.len();
    let mut seen_total = 0usize;
    let mut bad: Vec<String> = Vec::new();
    for (w, h) in [(1278.0f32, 760.0f32), (1024.0, 700.0)] {
        let (seen, outside) = on_big_stack(move || (0..pages).fold((0usize, Vec::new()), |(n, mut o), p| {
            let (s, out) = sweep(w, h, 20.0, Some(p));
            o.extend(out.into_iter().filter(|l| !l.starts_with("diagnostic")).map(|l| format!("page {} at {w:.0} px: {l}", crate::ui_settings::PAGES[p])));
            (n + s, o)
        }));
        seen_total += seen;
        bad.extend(outside);
    }
    assert!(seen_total > 50, "the Preferences sweep found only {seen_total} tooltips");
    assert!(bad.is_empty(), "{} hover text(s) outside the window:
{}", bad.len(), bad.iter().take(12).cloned().collect::<Vec<_>>().join("
"));
}
