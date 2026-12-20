//! HV-172: the Preferences tidy-up, checked on the real pages with no window: every setting sits in a panel, plain words find
//! the settings, the panels' states persist, and a closed panel's summary matches the value.

use std::path::PathBuf;
use std::sync::atomic::Ordering;

use eframe::egui;

use crate::prefs_tidy::{Item, PanelInfo};
use crate::ui_settings::PAGES;

fn on_big_stack<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    let _one_at_a_time = crate::visual_tests::render_lock().lock().unwrap_or_else(|e| e.into_inner());
    std::thread::Builder::new().name("prefs tidy".into()).stack_size(256 << 20).spawn(f).unwrap().join().expect("the prefs test panicked")
}

/// The real App with Preferences open on `page`, after `frames` frames; `setup` runs first.
fn run(page: usize, frames: usize, setup: impl FnOnce(&mut crate::app::App)) -> crate::app::App {
    crate::app::HEADLESS.store(true, Ordering::SeqCst);
    let ctx = egui::Context::default();
    let cc = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut app = crate::app::App::new(&cc, Some(PathBuf::from("headless.png")), false);
    crate::app::ShotOpts { layout: Some("Mixer".into()), decks: None, deck_size: None, external: false, no_mixer: false, wave_mode: None }.apply(&mut app);
    app.show_settings = true;
    app.prefs_full = false;
    app.settings_page = page;
    setup(&mut app);
    let mut frame = eframe::Frame::_new_kittest();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, 800.0));
    let mut t = 0.0f64;
    for _ in 0..frames {
        let mut raw = egui::RawInput { screen_rect: Some(screen), time: Some(t), ..Default::default() };
        raw.viewports.insert(
            egui::ViewportId::ROOT,
            egui::ViewportInfo { native_pixels_per_point: Some(1.0), focused: Some(true), inner_rect: Some(screen), outer_rect: Some(screen), ..Default::default() },
        );
        t += 1.0 / 60.0;
        crate::ui_settings::EXTENTS.lock().unwrap().clear();
        let mut out = ctx.run_ui(raw, |ui| eframe::App::ui(&mut app, ui, &mut frame));
        out.textures_delta.clear();
    }
    app
}

fn index(app: &crate::app::App) -> (Vec<Item>, Vec<PanelInfo>) {
    app.prefs_index.clone().expect("the pages were read for the search index")
}

#[test]
fn every_setting_sits_in_exactly_one_panel_and_panel_keys_are_unique() {
    let (items, panels) = on_big_stack(|| index(&run(0, 8, |_| {})));
    assert!(panels.len() > 60, "only {} panels were found: the pages are not all drawn", panels.len());
    let mut keys = std::collections::BTreeSet::new();
    for p in &panels {
        assert!(keys.insert(p.key.clone()), "two panels share the key {:?}", p.key);
    }
    // a setting outside any panel would not fold away (and could not be opened by the search)
    let loose: Vec<String> = items.iter().filter(|i| i.extra != "page" && i.panel_key.is_empty()).map(|i| format!("{} > {:?}", PAGES[i.page], i.label)).collect();
    assert!(loose.is_empty(), "settings outside every panel:\n{}", loose.join("\n"));
    for i in items.iter().filter(|i| !i.panel_key.is_empty()) {
        assert!(keys.contains(&i.panel_key), "{:?} names a panel that was not drawn: {:?}", i.label, i.panel_key);
    }
    // every page but the Controller Manager has at least one panel
    for (n, name) in PAGES.iter().enumerate().filter(|(n, _)| *n != 22) {
        assert!(panels.iter().any(|p| p.page == n), "the page {name} has no panel");
    }
}

fn found(items: &[Item], q: &str) -> Vec<(usize, String)> {
    crate::prefs_search::search(q, items).into_iter().map(|h| (items[h.item].page, items[h.item].label.clone())).collect()
}

#[test]
fn plain_words_find_settings_on_the_real_pages() {
    let (items, _) = on_big_stack(|| index(&run(0, 8, |_| {})));
    let page = |name: &str| PAGES.iter().position(|p| *p == name).unwrap();
    let has = |q: &str, pg: &str, label: &str| {
        let f = found(&items, q);
        assert!(f.iter().any(|(p, l)| *p == page(pg) && l.contains(label)), "searching {q:?} did not find {label:?} on {pg}; it found {:?}", f.iter().take(12).collect::<Vec<_>>());
    };
    has("latency", "Audio Setup", "Buffer Size");
    has("buffer", "Audio Setup", "Buffer Size");
    has("headphones", "Output Routing", "Monitor");
    has("updates", "Global Settings", "Check for Updates");
    has("crossfader", "Mixer", "Crossfader");
    has("font", "Browser Details", "Font");
    has("microphone", "Input Routing", "");
    // a page name finds its page
    assert!(found(&items, "controller").iter().any(|(p, _)| *p == page("Controller Manager")));
}

#[test]
fn the_panel_states_persist_through_the_saved_settings() {
    crate::prefs_tidy::load("");
    crate::prefs_tidy::open_panel("Audio Setup/Phono / Line");
    let s = crate::prefs_tidy::save();
    assert_eq!(s, "Audio Setup/Phono / Line=1");
    let mut p = crate::app::Prefs::default();
    p.panels = s.clone();
    let kv = p.global_kv();
    assert!(kv.iter().any(|(k, v)| k == "g_panels" && v == &s));
    let mut q = crate::app::Prefs::default();
    for (k, v) in &kv {
        q.load_global_kv(k, v);
    }
    assert_eq!(q.panels, s, "a restart reads the states back");
    crate::prefs_tidy::load(&q.panels);
    assert_eq!(crate::prefs_tidy::save(), s);
    crate::prefs_tidy::load("");
}

#[test]
fn a_closed_panels_summary_matches_the_value() {
    let sums = on_big_stack(|| {
        let app = run(6, 3, |a| {
            a.prefs.bars_per_phrase = 16;
            a.prefs.autodetect_secs = 12;
        });
        let eng = app.engine.lock().unwrap();
        crate::prefs_summary::build(&app, &eng)
    });
    assert!(sums["Transport/Beat Counter"].0.starts_with("16 bars"), "{:?}", sums["Transport/Beat Counter"]);
    assert!(sums["Transport/Beat Counter"].1, "a value that differs from the default marks the panel");
    assert!(sums["Transport/Loops"].0.contains("12 sec"), "{:?}", sums["Transport/Loops"]);
    // the summaries use plain words
    for (k, (text, _)) in &sums {
        assert!(!text.contains("{:") && !text.contains("::"), "{k}: {text}");
    }
}

#[test]
fn the_search_index_reads_closed_panels_too() {
    // Transport > Loops starts closed, so its rows are not drawn on the page; the index still holds them
    let closed = on_big_stack(|| {
        crate::prefs_tidy::load("");
        let app = run(6, 6, |_| {});
        let (items, _) = index(&app);
        items.iter().any(|i| i.panel_key == "Transport/Loops")
    });
    // the index is a collect pass, which draws every panel's rows whatever its state
    assert!(closed, "the collect pass reads closed panels too (so the search can find them)");
}

#[test]
fn every_panel_has_a_summary_and_no_summary_is_left_over() {
    let (panels, sums) = on_big_stack(|| {
        let app = run(0, 8, |_| {});
        let eng = app.engine.lock().unwrap();
        (index(&app).1, crate::prefs_summary::build(&app, &eng))
    });
    // External mixing's per-deck output panels only exist in that mode; the rest must all be here
    let missing: Vec<&str> = panels.iter().filter(|p| !sums.contains_key(&p.key)).map(|p| p.key.as_str()).collect();
    assert!(missing.is_empty(), "panels with no summary:\n{}", missing.join("\n"));
    let seen: std::collections::BTreeSet<&str> = panels.iter().map(|p| p.key.as_str()).collect();
    // panels that exist only in some states: External mixing's output panels (and the loop recorder's), and the notice about a graphics mode that was turned off
    let external_only = |k: &str| (k.starts_with("Output Routing/Output ") && !k.ends_with("Monitor") && !k.ends_with("Master") && !k.ends_with("Record")) || k == "Output Routing/Loop Recorder output" || k == "Audio Setup/Graphics";
    let stale: Vec<&String> = sums.keys().filter(|k| !seen.contains(k.as_str()) && !external_only(k)).collect();
    assert!(stale.is_empty(), "summaries for panels that no page draws:\n{stale:?}");
    for (k, (text, _)) in &sums {
        assert!(!text.trim().is_empty() && !text.ends_with(" settings"), "{k}: {text:?}");
    }
}

#[test]
fn a_page_with_a_changed_value_gets_a_marker_in_the_page_list() {
    let (marks, panels) = on_big_stack(|| {
        let app = run(6, 8, |a| {
            a.prefs.bars_per_phrase = 16;
        });
        (app.prefs_marks.clone(), index(&app).1)
    });
    let transport = PAGES.iter().position(|p| *p == "Transport").unwrap();
    let maximizer = PAGES.iter().position(|p| *p == "Maximizer").unwrap();
    assert!(marks[transport], "Transport has a changed value but no marker");
    assert!(panels.iter().any(|p| p.key == "Transport/Beat Counter" && p.changed));
    assert!(!marks[maximizer], "Maximizer has no changed value but shows a marker");
}

#[test]
fn the_advanced_panels_hold_exactly_the_chosen_settings_and_the_search_finds_them() {
    let (items, panels) = on_big_stack(|| index(&run(0, 8, |_| {})));
    // an Advanced panel only on the pages that have such settings, never an empty one, none anywhere else
    let adv: Vec<&PanelInfo> = panels.iter().filter(|p| p.title == "Advanced").collect();
    let mut pages: Vec<&str> = adv.iter().map(|p| PAGES[p.page]).collect();
    pages.sort();
    assert_eq!(pages, vec!["Analyze Options", "Effects", "File Management", "Global Settings"], "Advanced panels on the wrong pages");
    for p in &adv {
        assert!(items.iter().any(|i| i.panel_key == p.key), "{} is empty", p.key);
    }
    let in_adv = |page: &str, label: &str| items.iter().any(|i| PAGES[i.page] == page && i.panel == "Advanced" && i.label.contains(label));
    assert!(in_adv("File Management", "Show Consistency Check Report on Startup"));
    assert!(in_adv("Global Settings", "Reset Hidden Dialogs"));
    assert!(in_adv("Analyze Options", "Experimental"));
    assert!(in_adv("Effects", "Traktor port"));
    // the settings were moved, not copied: each appears once on its page
    let count = |label: &str| items.iter().filter(|i| i.label.contains(label)).count();
    assert_eq!(count("Show Consistency Check Report"), 1);
    assert_eq!(count("Reset Hidden Dialogs"), 1);
    assert_eq!(count("Experimental"), 1);
    // and the search finds a moved setting by plain words
    let f = found(&items, "consistency");
    assert!(f.iter().any(|(_, l)| l.contains("Consistency Check Report")), "{f:?}");
    assert!(found(&items, "hidden dialogs").iter().any(|(_, l)| l == "Reset Hidden Dialogs"));
}

#[test]
fn stem_separation_and_the_output_panels_are_their_own_panels_not_hidden_inside_another() {
    let (_, panels) = on_big_stack(|| index(&run(0, 8, |_| {})));
    // every panel is drawn by the page itself: Analyze Options holds all of these as siblings
    let analyze: Vec<&str> = panels.iter().filter(|p| PAGES[p.page] == "Analyze Options").map(|p| p.title.as_str()).collect();
    assert_eq!(analyze, vec!["Analyze Options", "Musical Key", "Stem Separation", "Advanced"]);
    let global: Vec<&str> = panels.iter().filter(|p| PAGES[p.page] == "Global Settings").map(|p| p.title.as_str()).collect();
    assert_eq!(global.last().copied(), Some("Advanced"));
    assert!(global.contains(&"Dark booth"));
    let effects: Vec<&str> = panels.iter().filter(|p| PAGES[p.page] == "Effects").map(|p| p.title.as_str()).collect();
    assert_eq!(effects.last().copied(), Some("Advanced"), "{effects:?}");
}

/// HV-276: what runs off the right edge of a Preferences page (content wider than the page's view), for every page with every section
/// open and the Controller Manager in both its tabs with Advanced open, at each window size in `SIZES`. One App per size.
/// Writes the findings to `HV276_OUT` (default: the temp folder) and returns them.
fn overflow_findings() -> Vec<String> {
    let mut cases: Vec<(String, usize, bool, bool)> = PAGES.iter().enumerate().map(|(i, n)| (n.to_string(), i, false, false)).collect();
    cases.push(("Controller Manager (Keyboard and MIDI tab)".into(), 22, true, true));
    cases.push(("Controller Manager (Built-in controllers tab)".into(), 22, true, false));
    let mut found = Vec::new();
    for size in SIZES {
        let cases = cases.clone();
        found.extend(on_big_stack(move || {
            *crate::ui_settings::TEST_WINDOW.lock().unwrap() = Some(egui::vec2(size.0, size.1));
            crate::app::HEADLESS.store(true, Ordering::SeqCst);
            let ctx = egui::Context::default();
            let cc = eframe::CreationContext::_new_kittest(ctx.clone());
            let mut app = crate::app::App::new(&cc, Some(PathBuf::from("headless.png")), false);
            crate::app::ShotOpts { layout: Some("Mixer".into()), decks: None, deck_size: None, external: false, no_mixer: false, wave_mode: None }.apply(&mut app);
            app.show_settings = true;
            app.prefs_full = false;
            // HV-277: two X1 units are found, so "Your controllers" lists them with the keyboard
            crate::ui_controller::test_fake_x1_units(&[("KOQMMTS7", [0, 2], crate::x1::UnitState::Reading), ("MX0P8RO2", [1, 3], crate::x1::UnitState::Searching)]);
            let mut frame = eframe::Frame::_new_kittest();
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, 800.0));
            let mut t = 0.0f64;
            let mut found = Vec::new();
            for (name, page, advanced, keyboard) in cases {
                app.settings_page = page;
                crate::prefs_tidy::expand_all(page, true);
                if advanced {
                    app.kb.add.show_advanced = true;
                    app.kb.show_keyboard = keyboard;
                }
                for _ in 0..4 {
                    let mut raw = egui::RawInput { screen_rect: Some(screen), time: Some(t), ..Default::default() };
                    raw.viewports.insert(
                        egui::ViewportId::ROOT,
                        egui::ViewportInfo { native_pixels_per_point: Some(1.0), focused: Some(true), inner_rect: Some(screen), outer_rect: Some(screen), ..Default::default() },
                    );
                    t += 1.0 / 60.0;
                    crate::ui_settings::EXTENTS.lock().unwrap().clear();
                    let mut out = ctx.run_ui(raw, |ui| eframe::App::ui(&mut app, ui, &mut frame));
                    out.textures_delta.clear();
                }
                let ex = crate::ui_settings::EXTENTS.lock().unwrap().clone();
                if ex.is_empty() {
                    found.push(format!("{name} @ {}x{}: NOT MEASURED (no scroll area drawn)", size.0, size.1));
                }
                for (tag, c, v) in ex.iter().filter(|(_, c, v)| *c > *v + 0.5) {
                    found.push(format!("{name} @ {}x{}: [{tag}] content {c:.0} px wide in a view of {v:.0} px: {:.0} px run off the right edge", size.0, size.1, c - v));
                }
            }
            *crate::ui_settings::TEST_WINDOW.lock().unwrap() = None;
            found
        }));
    }
    let out = std::env::var_os("HV276_OUT").map(PathBuf::from).unwrap_or_else(|| std::env::temp_dir().join("hv276-overflow-findings.txt"));
    let _ = std::fs::write(&out, found.join("
"));
    found
}

/// The window sizes tried: the smallest, the default, and what the default becomes on a 1280 x 720 screen.
const SIZES: [(f32, f32); 4] = [(704.0, 540.0), (720.0, 700.0), (1000.0, 900.0), (720.0, 624.0)];

#[test]
fn nothing_runs_off_the_right_edge_of_a_preferences_page_at_any_window_size() {
    let f = overflow_findings();
    assert!(f.is_empty(), "runs off a Preferences page ({}):
{}", f.len(), f.join("
"));
}

/// HV-276: the window's size on a screen: 720 x 700 where it fits, smaller (never below 560 x 540) where the screen is small, and its
/// opening place keeps the whole window, title bar included, on the screen.
#[test]
fn the_preferences_window_fits_the_screen_it_opens_on() {
    use crate::ui_settings::{PREFS_DEFAULT, PREFS_MIN, clamp_prefs_pos, prefs_window_size};
    assert_eq!(prefs_window_size(egui::vec2(1920.0, 1080.0)), PREFS_DEFAULT, "a full HD screen gets the default");
    let yoga = prefs_window_size(egui::vec2(1280.0, 720.0));
    assert!(yoga.x <= 1280.0 - 48.0 && yoga.y <= 720.0 - 48.0 - 48.0 && yoga.x >= PREFS_MIN.x && yoga.y >= PREFS_MIN.y, "{yoga:?}");
    let tiny = prefs_window_size(egui::vec2(600.0, 500.0));
    assert_eq!(tiny, PREFS_MIN, "never below the minimum");
    // the place: moved back onto the screen
    let p = clamp_prefs_pos(egui::pos2(1500.0, 900.0), yoga, egui::vec2(1280.0, 720.0));
    assert!(p.x + yoga.x <= 1280.0 && p.y + yoga.y <= 720.0 - 48.0, "{p:?}");
    let q = clamp_prefs_pos(egui::pos2(-50.0, -20.0), yoga, egui::vec2(1280.0, 720.0));
    assert!(q.x >= 0.0 && q.y >= 0.0, "{q:?}");
}

/// HV-277: Controller Manager > Your controllers lists each X1 that is set up (here two fake units), with which one it is and its serial,
/// besides the keyboard mapping; reading only.
#[test]
fn your_controllers_lists_each_x1_with_its_serial_and_the_keyboard() {
    let (rows, items) = on_big_stack(|| {
        let app = run(22, 4, |_| {
            crate::ui_controller::test_fake_x1_units(&[("KOQMMTS7", [0, 2], crate::x1::UnitState::Reading), ("MX0P8RO2", [1, 3], crate::x1::UnitState::Searching)]);
        });
        (crate::ui_addctl::x1_rows(), index(&app).0)
    });
    let got: Vec<(String, String, String)> = rows.iter().map(|r| (r.which.clone(), r.serial.clone(), r.decks.clone())).collect();
    assert_eq!(got, vec![("1st controller".into(), "KOQMMTS7".into(), "A+C".into()), ("2nd controller".into(), "MX0P8RO2".into(), "B+D".into())], "{got:?}");
    assert!(rows[0].state.contains("driving") && rows[1].state.contains("not connected"), "{:?}", rows.iter().map(|r| r.state.clone()).collect::<Vec<_>>());
    let _ = items;
}

/// HV-277: a picture of Controller Manager with two fake X1 units at 704 x 540 into `HV277_OUT` (nothing is written without it).
#[test]
fn hv277_picture_of_your_controllers() {
    let Some(out) = std::env::var_os("HV277_OUT").map(PathBuf::from) else { return };
    on_big_stack(move || {
        *crate::ui_settings::TEST_WINDOW.lock().unwrap() = Some(egui::vec2(704.0, 540.0));
        let spec = crate::visual_tests::RenderSpec { layout: "Mixer".into(), size: [1000, 800], decks: None, deck_size: None, external: false, no_mixer: false, empty_decks: true, adv_page: None, load: None, load_pos_ms: None };
        let r = crate::visual_tests::render_with(&spec, |app| {
            app.prefs_full = false;
            app.show_settings = true;
            app.settings_page = 22;
            crate::ui_controller::test_fake_x1_units(&[("KOQMMTS7", [0, 2], crate::x1::UnitState::Reading), ("MX0P8RO2", [1, 3], crate::x1::UnitState::Searching)]);
        })
        .expect("render");
        r.image.save(out).unwrap();
        *crate::ui_settings::TEST_WINDOW.lock().unwrap() = None;
    });
}

/// HV-282: pictures of Controller Manager with driver links, the confirm line and the saved line at 704 x 540: `HV282_OUT` is a
/// file name stem, `<stem>-confirm.png` and `<stem>-saved.png` are written (nothing is written without it).
#[test]
fn hv282_picture_of_the_driver_links() {
    let Some(out) = std::env::var_os("HV282_OUT").map(PathBuf::from) else { return };
    on_big_stack(move || {
        *crate::ui_settings::TEST_WINDOW.lock().unwrap() = Some(egui::vec2(704.0, 540.0));
        for (tag, state) in [
            ("confirm", crate::ui_addctl::DrvUi::Confirm { link: 4, file: "DDJ-FLX4_Driver_Win.exe".into(), size: 40_000_000, host: "pioneerdj.com".into(), page: "https://www.pioneerdj.com/en/support/software/".into() }),
            ("saved", crate::ui_addctl::DrvUi::Saved { file: "DDJ-FLX4_Driver_Win.exe".into(), size: 40_000_000, path: PathBuf::from(r"C:\Users\dj\AppData\Local\Harvesta\drivers\DDJ-FLX4_Driver_Win.exe") }),
        ] {
            crate::ui_addctl::drv_set(state);
            let spec = crate::visual_tests::RenderSpec { layout: "Mixer".into(), size: [1000, 800], decks: None, deck_size: None, external: false, no_mixer: false, empty_decks: true, adv_page: None, load: None, load_pos_ms: None };
            let r = crate::visual_tests::render_with(&spec, |app| {
                app.prefs_full = false;
                app.show_settings = true;
                app.settings_page = 22;
                app.kb.maps.push(crate::ui_addctl::build_mapping("Numark Mixtrack Pro FX", "Mixtrack", ""));
                app.kb.maps.push(crate::ui_addctl::build_mapping("Pioneer DJ DDJ-FLX4", "DDJ-FLX4", ""));
                crate::ui_controller::test_fake_x1_units(&[("KOQMMTS7", [0, 2], crate::x1::UnitState::Reading)]);
            })
            .expect("render");
            r.image.save(out.with_file_name(format!("{}-{tag}.png", out.file_name().unwrap().to_string_lossy()))).unwrap();
        }
        crate::ui_addctl::drv_set(crate::ui_addctl::DrvUi::Idle);
        *crate::ui_settings::TEST_WINDOW.lock().unwrap() = None;
    });
}

/// HV-283: pictures of Controller Manager with the status badges, and with the note open under an unrecognised controller, at 704 x 540:
/// `HV283_OUT` is a file name stem (`<stem>-badges.png` and `<stem>-note.png`; nothing is written without it).
#[test]
fn hv283_picture_of_the_status_badges() {
    let Some(out) = std::env::var_os("HV283_OUT").map(PathBuf::from) else { return };
    on_big_stack(move || {
        *crate::ui_settings::TEST_WINDOW.lock().unwrap() = Some(egui::vec2(704.0, 540.0));
        for (tag, open) in [("badges", false), ("note", true)] {
            crate::ui_addctl::note_set(open.then(|| "Mystery Pad|USB MIDI · no serial".to_string()));
            let spec = crate::visual_tests::RenderSpec { layout: "Mixer".into(), size: [1000, 800], decks: None, deck_size: None, external: false, no_mixer: false, empty_decks: true, adv_page: None, load: None, load_pos_ms: None };
            let r = crate::visual_tests::render_with(&spec, |app| {
                app.prefs_full = false;
                app.show_settings = true;
                app.settings_page = 22;
                app.kb.maps.push(crate::ui_addctl::build_mapping("Pioneer DJ DDJ-FLX4", "DDJ-FLX4", ""));
                app.kb.maps.push(crate::ui_addctl::build_mapping("Reloop Mixon 4", "MIDIIN2 (Reloop Mixon 4)", ""));
                app.kb.maps.push(crate::ui_addctl::build_mapping("Mystery Pad", "Mystery Pad", ""));
                crate::ui_controller::test_fake_x1_units(&[("KOQMMTS7", [0, 2], crate::x1::UnitState::Reading)]);
            })
            .expect("render");
            r.image.save(out.with_file_name(format!("{}-{tag}.png", out.file_name().unwrap().to_string_lossy()))).unwrap();
        }
        crate::ui_addctl::note_set(None);
        *crate::ui_settings::TEST_WINDOW.lock().unwrap() = None;
    });
}

/// HV-286: pictures of Controller Manager with the Decks column: a unit on another unit's decks (the default stays visible, the change is
/// marked), and the picker open on it, at 704 x 540: `HV286_OUT` is a file name stem (`<stem>-closed.png`, `<stem>-open.png`, `<stem>-map.png`).
#[test]
fn hv286_picture_of_the_decks_picker() {
    let Some(out) = std::env::var_os("HV286_OUT").map(PathBuf::from) else { return };
    on_big_stack(move || {
        *crate::ui_settings::TEST_WINDOW.lock().unwrap() = Some(egui::vec2(704.0, 540.0));
        for (tag, open) in [("closed", None), ("open", Some("Traktor Kontrol X1 MK1|Unit 2 · SN MX0P8RO2")), ("map", Some("Numark Mixtrack Pro FX|USB MIDI · no serial"))] {
            crate::ui_addctl::pick_set(open.map(String::from));
            let spec = crate::visual_tests::RenderSpec { layout: "Mixer".into(), size: [1000, 800], decks: None, deck_size: None, external: false, no_mixer: false, empty_decks: true, adv_page: None, load: None, load_pos_ms: None };
            let r = crate::visual_tests::render_with(&spec, |app| {
                app.prefs_full = false;
                app.show_settings = true;
                app.settings_page = 22;
                let mut m = crate::controllers::mixtrack_pro_fx(Some("Mixtrack Pro FX"), None);
                m.deck_map = [1, 0, 2, 3];
                app.kb.maps.push(m);
                crate::ui_controller::test_fake_x1_units(&[("KOQMMTS7", [0, 2], crate::x1::UnitState::Reading), ("MX0P8RO2", [0, 2], crate::x1::UnitState::Reading)]);
                crate::ui_controller::with_x1(|st| {
                    st.settings.first = [0, 2];
                    st.settings.second = [0, 2];
                });
            })
            .expect("render");
            r.image.save(out.with_file_name(format!("{}-{tag}.png", out.file_name().unwrap().to_string_lossy()))).unwrap();
        }
        crate::ui_addctl::pick_set(None);
        *crate::ui_settings::TEST_WINDOW.lock().unwrap() = None;
    });
}

/// HV-289: pictures of the Layout Manager with its Skin column: `HV289_OUT` is a file name stem (`<stem>-1-704-vinyl.png`, `-2-704-open.png`,
/// `-3-704-other.png`, `-4-1000-wide.png`; nothing is written without it).
#[test]
fn hv289_pictures_of_the_layout_manager() {
    let Some(out) = std::env::var_os("HV289_OUT").map(PathBuf::from) else { return };
    on_big_stack(move || {
        use crate::app::Layout;
        for (tag, win, vinyl, open) in [("1-704-vinyl", (704.0, 540.0), true, false), ("2-704-open", (704.0, 540.0), true, true), ("3-704-other", (704.0, 540.0), false, false), ("4-1000-wide", (1000.0, 700.0), true, false)] {
            *crate::ui_settings::TEST_WINDOW.lock().unwrap() = Some(egui::vec2(win.0, win.1));
            crate::ui_prefs2::LM_SKIN_OPEN.store(open, Ordering::SeqCst);
            let spec = crate::visual_tests::RenderSpec { layout: "Mixer".into(), size: [1000, 800], decks: None, deck_size: None, external: false, no_mixer: false, empty_decks: true, adv_page: None, load: None, load_pos_ms: None };
            let r = crate::visual_tests::render_with(&spec, |app| {
                app.prefs_full = false;
                app.show_settings = true;
                app.settings_page = 19;
                crate::prefs_tidy::expand_all(19, true);
                let v = app.prefs.layouts.list.iter().position(|l| l.base == Layout::Vinyl).expect("a Vinyl layout");
                app.prefs.layouts.list[v].skin = Some(crate::setups::Skin { full: true, four: false, mixer: false });
                let o = app.prefs.layouts.list.iter().position(|l| l.base == Layout::Essential).expect("an Essential layout");
                app.mx.lm_sel = if vinyl { v } else { o };
                app.mx.lm_name = app.prefs.layouts.list[app.mx.lm_sel].name.clone();
            })
            .expect("render");
            r.image.save(out.with_file_name(format!("{}-{tag}.png", out.file_name().unwrap().to_string_lossy()))).unwrap();
        }
        crate::ui_prefs2::LM_SKIN_OPEN.store(false, Ordering::SeqCst);
        *crate::ui_settings::TEST_WINDOW.lock().unwrap() = None;
    });
}

/// HV-289 (Rig board): pictures of the rigs at 704 x 540: the Layout Manager with its Rig column and drop-down, the Controller Manager's Rigs panel
/// (the original, then its copy with the add list open) and the header's Rig menu. `HV289R_OUT` is a file name stem (`<stem>-1-layouts.png`,
/// `-2-original.png`, `-3-copy.png`, `-4-header.png`); nothing is written without it.
#[test]
fn hv289_pictures_of_the_rigs() {
    let Some(out) = std::env::var_os("HV289R_OUT").map(PathBuf::from) else { return };
    on_big_stack(move || {
        use crate::ctl_rigs::{CtlRig, Dev, Kind};
        let dev = |k, id: &str, l: &str, link: &str| Dev { kind: k, id: id.into(), label: l.into(), link: link.into() };
        let mut booth = CtlRig::new("Booth rig").unwrap();
        for d in [dev(Kind::X1, "KOQMMTS7", "X1 MK1 left", "USB"), dev(Kind::X1, "MX0P8RO2", "X1 MK1 right", "USB"), dev(Kind::Mapping, "Mixer", "Xone:DB2 as MIDI", "USB"), dev(Kind::Screen, "Tablet", "Samsung tablet screen", "network"), dev(Kind::Mapping, "Keyboard", "Computer keyboard keys", "built in")] {
            booth.add(d);
        }
        booth.views = crate::ctl_rigs::Views { layout: "Mixer".into(), skin: Some(crate::setups::Skin { full: true, four: false, mixer: false }), decks: 2 };
        let mut copy = booth.copy(&["Booth rig".to_string()]);
        copy.add(dev(Kind::Mapping, "Pad", "Mixtrack Pro FX extra deck", "USB"));
        let dir = std::env::temp_dir().join(format!("harvesta-hv289r-pics-{}", std::process::id()));
        for (tag, page, sel, add_open, win) in [("1-layouts", 19, 1, false, (704.0, 540.0)), ("2-original", 22, 0, false, (704.0, 540.0)), ("3-copy", 22, 1, false, (704.0, 540.0)), ("5-add-list", 22, 1, true, (704.0, 540.0)), ("4-header", 0, 1, false, (1000.0, 700.0)), ("6-header-wide", 0, 1, false, (1500.0, 700.0))] {
            *crate::ui_settings::TEST_WINDOW.lock().unwrap() = Some(egui::vec2(win.0, win.1));
            let spec = crate::visual_tests::RenderSpec { layout: "Mixer".into(), size: [if page == 0 { win.0 as u32 } else { 1000 }, 800], decks: None, deck_size: None, external: false, no_mixer: false, empty_decks: true, adv_page: None, load: None, load_pos_ms: None };
            let (b, c, d) = (booth.clone(), copy.clone(), dir.clone());
            let r = crate::visual_tests::render_with(&spec, move |app| {
                app.kb.rigs.dir = Some(d);
                app.kb.rigs.list = vec![b, c];
                app.kb.rigs.loaded = true;
                app.kb.rigs.active = Some("Booth rig copy".into());
                app.kb.rigs.sel = sel;
                if add_open {
                    app.kb.rigs.add_open = true;
                    app.kb.rigs.found = vec![dev(Kind::Mapping, "MIDI keyboard", "MIDI keyboard", "USB found")];
                }
                if page > 0 {
                    app.prefs_full = false;
                    app.show_settings = true;
                    app.settings_page = page;
                    crate::prefs_tidy::expand_all(page, true);
                }
                if page == 19 {
                    app.prefs.layouts.list[0].rig = Some("Booth rig".into());
                    app.prefs.layouts.list[1].rig = Some("Booth rig copy".into());
                    app.mx.lm_sel = 1;
                    app.mx.lm_name = app.prefs.layouts.list[1].name.clone();
                }
            })
            .expect("render");
            r.image.save(out.with_file_name(format!("{}-{tag}.png", out.file_name().unwrap().to_string_lossy()))).unwrap();
        }
        // the header at 1000 px with a low battery (no charger) and with a recording running (the RigHeaderParts board names both in text only)
        *crate::ui_settings::TEST_WINDOW.lock().unwrap() = Some(egui::vec2(1000.0, 700.0));
        for tag in ["7-low-battery", "8-recording", "9-switched-back", "10-mixer-eq-fader-only"] {
            let spec = crate::visual_tests::RenderSpec { layout: "Mixer".into(), size: [1000, 800], decks: None, deck_size: None, external: false, no_mixer: false, empty_decks: true, adv_page: None, load: None, load_pos_ms: None };
            let (b, c, d) = (booth.clone(), copy.clone(), dir.clone());
            let r = crate::visual_tests::render_with(&spec, move |app| {
                app.kb.rigs.dir = Some(d);
                app.kb.rigs.list = vec![b, c];
                app.kb.rigs.loaded = true;
                app.kb.rigs.active = Some(if tag == "9-switched-back" { "Booth rig" } else { "Booth rig copy" }.into());
                app.mx.battery_at = Some(std::time::Instant::now());
                if tag == "10-mixer-eq-fader-only" {
                    app.prefs.mixer_fkgcb = false;
                }
                if tag == "11-mixer-outer-off" {
                    app.prefs.mixer_outer = false;
                }
                if tag == "7-low-battery" {
                    app.mx.battery = Some(crate::sys::Battery { ac: false, percent: Some(9) });
                } else if tag == "8-recording" {
                    app.mx.battery = Some(crate::sys::Battery { ac: true, percent: Some(80) });
                    let z = || std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
                    app.recording = Some(crate::recorder::RecInfo { path: Default::default(), bytes: z(), done: Default::default(), frames: Default::default(), finished: Default::default(), error: Default::default() });
                    let mut eng = app.engine.lock().unwrap();
                    eng.rec_frames = (754.0 * eng.out_sr as f64) as u64;
                }
            })
            .expect("render");
            r.image.save(out.with_file_name(format!("{}-{tag}.png", out.file_name().unwrap().to_string_lossy()))).unwrap();
        }
        let _ = std::fs::remove_dir_all(&dir);
        *crate::ui_settings::TEST_WINDOW.lock().unwrap() = None;
    });
}
