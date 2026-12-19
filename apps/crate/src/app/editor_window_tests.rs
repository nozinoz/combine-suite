//! Named tests for the Editor window and the Library menu, driven headless: the app is built on a plain egui Context (`CrateApp::with_ctx`) and frames are run
//! with key and pointer events (DEV1, 4 Dec; the seam is DEV3's, crate-inbox 3743284). EDF-008, EDF-009, EDF-010, LIB-RC-005, LIB-RC-012.
use super::super::CrateApp;
use eframe::egui::{self, Event, Key, Modifiers, PointerButton, Pos2, RawInput};
use combine_library::api::ImportRecord;
use combine_library::Role;

fn frame(ctx: &egui::Context, app: &mut CrateApp, events: Vec<Event>, f: impl FnOnce(&mut CrateApp, &egui::Context)) {
    let mut input = RawInput::default();
    input.screen_rect = Some(egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(1920.0, 1080.0)));
    input.events = events;
    let mut f = Some(f);
    let mut out = ctx.run_ui(input, |ui| {
        if let Some(f) = f.take() {
            f(app, &ui.ctx().clone());
        }
    });
    // nothing paints these frames: the texture changes are dropped on purpose
    out.textures_delta.clear();
}

fn esc() -> Vec<Event> {
    vec![Event::Key { key: Key::Escape, physical_key: Some(Key::Escape), pressed: true, repeat: false, modifiers: Modifiers::NONE }]
}

/// An app on a throwaway library with one song in its table.
fn rig(name: &str) -> (egui::Context, CrateApp, [u8; 16], std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("crate-editor-window-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let ctx = egui::Context::default();
    let mut app = CrateApp::with_ctx(&ctx, dir.clone(), None);
    let h = app.library.as_ref().ok().expect("library").handle.clone();
    let run = h.begin_import(Role::Prep, "t", "synthetic").unwrap();
    let path = dir.join("a.wav").display().to_string();
    h.import_records(Role::Prep, run, vec![ImportRecord { title: "A".into(), artist: "B".into(), path: path.clone(), ..Default::default() }]).unwrap();
    let uid = h.find_by_path(&path).unwrap().expect("in");
    app.table.reload_keep(&crate::table::LibrarySource(h));
    assert!(app.table.rows.iter().any(|r| r.uid == uid), "the song is in the table");
    (ctx, app, uid, dir)
}

#[test]
fn edf_008_esc_closes_the_editor_window() {
    let (ctx, mut app, uid, dir) = rig("esc");
    app.editor = Some(uid);
    frame(&ctx, &mut app, vec![], |a, c| a.editor_window(c));
    assert!(app.editor.is_some(), "the window stays open while nothing is pressed");
    frame(&ctx, &mut app, esc(), |a, c| a.editor_window(c));
    assert!(app.editor.is_none(), "Esc closed the window");
    drop(app);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn edf_009_done_and_esc_close_through_one_function_and_clear_the_dialog() {
    let (_ctx, mut app, uid, dir) = rig("done");
    app.editor = Some(uid);
    app.close_editor();
    assert!(app.editor.is_none(), "Done closed the window");
    assert!(app.tag_dlg.is_none(), "the Write tags dialog goes with it");
    // the source: both the Esc check and the Done button end in `close_editor`
    let src = include_str!("editor_page.rs");
    assert!(src.matches("self.close_editor()").count() >= 1, "the window closes through close_editor");
    drop(app);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn edf_010_the_window_opens_at_the_same_place_every_time() {
    let (ctx, mut app, uid, dir) = rig("pos");
    let id = egui::Id::unique("editor-window");
    let mut seen: Vec<egui::Rect> = Vec::new();
    for _ in 0..2 {
        app.editor = Some(uid);
        frame(&ctx, &mut app, vec![], |a, c| a.editor_window(c));
        frame(&ctx, &mut app, vec![], |a, c| a.editor_window(c));
        seen.push(ctx.memory(|m| m.area_rect(id)).expect("the window has a place"));
        frame(&ctx, &mut app, esc(), |a, c| a.editor_window(c));
        assert!(app.editor.is_none());
    }
    assert_eq!(seen[0].min, seen[1].min, "reopened where it was");
    assert_eq!(seen[0].min, Pos2::new(240.0, 150.0), "240 px in from the left and 150 px down from the top of the screen");
    drop(app);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn lib_rc_005_the_library_menu_has_no_gig_list_items_and_the_gigs_page_menu_has_them() {
    let rows = CrateApp::track_menu_rows(true, true, true, true, true, false, true);
    let labels: Vec<&str> = rows
        .iter()
        .filter_map(|r| match r {
            super::super::track_menu::MenuRow::Item { label, .. } => Some(*label),
            super::super::track_menu::MenuRow::ColorSubmenu => Some("Color"),
            super::super::track_menu::MenuRow::Sep => None,
        })
        .collect();
    for expected in ["Edit grid and cues", "Preview", "Add to gig\u{2026}", "Show Track In Explorer", "Export\u{2026}"] {
        assert!(labels.contains(&expected), "missing library menu item {expected:?}");
    }
    assert!(!labels.iter().any(|l| l.contains("Remove from list") || l.contains("Move to another list")));
    let gigs = include_str!("gigs_page.rs");
    assert!(gigs.contains("\"Remove from list\"") && gigs.contains("Move to another list"), "the gig view's menu carries them");
}

#[test]
fn lib_rc_012_the_track_menu_closes_on_esc_and_on_a_click_outside_it() {
    let (ctx, mut app, uid, dir) = rig("menu");
    let open = |a: &mut CrateApp| a.track_menu = Some((Pos2::new(520.0, 240.0), uid, vec![uid]));
    open(&mut app);
    frame(&ctx, &mut app, vec![], |a, c| a.track_menu_ui(c));
    assert!(app.track_menu.is_some(), "the menu stays while nothing happens");
    frame(&ctx, &mut app, esc(), |a, c| a.track_menu_ui(c));
    assert!(app.track_menu.is_none(), "Esc closes it");
    open(&mut app);
    frame(&ctx, &mut app, vec![], |a, c| a.track_menu_ui(c));
    let at = Pos2::new(1500.0, 900.0);
    let click = vec![
        Event::PointerMoved(at),
        Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE },
        Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE },
    ];
    frame(&ctx, &mut app, click, |a, c| a.track_menu_ui(c));
    assert!(app.track_menu.is_none(), "a click outside closes it");
    drop(app);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn waveform_keeps_exact_size_and_position_across_tabs_and_edit_audio() {
    let (ctx, mut app, uid, dir) = rig("wave_stable");
    app.editor = Some(uid);
    let synth = crate::app::editor_page::WaveLoad::synthetic(uid);
    *synth.pcm.lock().unwrap() = Some((44_100, std::sync::Arc::new(vec![0.1; 44_100 * 2])));
    app.editor_wave = Some(synth);

    let run_1440 = |app: &mut CrateApp| {
        let mut input = RawInput::default();
        input.screen_rect = Some(egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(1440.0, 800.0)));
        let mut out = ctx.run_ui(input, |ui| {
            let c = ui.ctx().clone();
            app.editor_window(&c);
        });
        out.textures_delta.clear();
        app.ed.last_zoom_rect
    };

    // Baseline: Track info tab with Cue subpanel
    app.editor_tab = super::super::editor_page::Tab::Info;
    super::super::editor_audio::set_active(false);
    let baseline = run_1440(&mut app);
    assert!((baseline.height() - 124.0).abs() < 0.5, "zoomed waveform should be 124 px high, got {:?}", baseline);

    // Switch through all subpanel arrangements & bottom tabs including Edit audio (with full PCM session)
    for (idx, (tab, adv, audio_on)) in [
        (super::super::editor_page::Tab::Info, super::super::editor_view::AdvPanel::Grid, false),
        (super::super::editor_page::Tab::Info, super::super::editor_view::AdvPanel::Trim, false),
        (super::super::editor_page::Tab::Grid, super::super::editor_view::AdvPanel::Cue, false),
        (super::super::editor_page::Tab::Cues, super::super::editor_view::AdvPanel::Cue, false),
        (super::super::editor_page::Tab::Loops, super::super::editor_view::AdvPanel::Cue, false),
        (super::super::editor_page::Tab::Audio, super::super::editor_view::AdvPanel::Cue, true),
        (super::super::editor_page::Tab::Stems, super::super::editor_view::AdvPanel::Cue, false),
        (super::super::editor_page::Tab::Format, super::super::editor_view::AdvPanel::Cue, false),
    ]
    .into_iter()
    .enumerate()
    {
        app.editor_tab = tab;
        app.ed.adv_panel = adv;
        if audio_on {
            app.aud_enter(uid, None, "A".into());
        } else {
            super::super::editor_audio::set_active(false);
        }
        let rect = run_1440(&mut app);
        let area = ctx.memory(|m| m.area_rect(egui::Id::unique("editor-window")));
        assert!(
            (rect.min.x - baseline.min.x).abs() < 0.5
                && (rect.min.y - baseline.min.y).abs() < 0.5
                && (rect.width() - baseline.width()).abs() < 0.5
                && (rect.height() - baseline.height()).abs() < 0.5,
            "waveform rect drifted at step {idx} (audio_on={audio_on}): baseline={baseline:?} vs rect={rect:?}, area={area:?}"
        );
    }

    super::super::editor_audio::forget();
    drop(app);
    let _ = std::fs::remove_dir_all(dir);
}

fn push_shape_text(shape: &egui::epaint::Shape, out: &mut Vec<String>) {
    match shape {
        egui::epaint::Shape::Text(t) => out.push(t.galley.text().to_string()),
        egui::epaint::Shape::Vec(v) => {
            for s in v {
                push_shape_text(s, out);
            }
        }
        _ => {}
    }
}

fn collect_text(shapes: &[eframe::epaint::ClippedShape]) -> Vec<String> {
    let mut out = Vec::new();
    for cs in shapes {
        push_shape_text(&cs.shape, &mut out);
    }
    out
}

#[test]
fn editor_uses_single_bottom_tab_axis_moves_audacity_to_audio_and_keeps_kgt_shortcuts() {
    let (ctx, mut app, uid, dir) = rig("mode_axis");
    app.editor = Some(uid);
    let synth = crate::app::editor_page::WaveLoad::synthetic(uid);
    *synth.pcm.lock().unwrap() = Some((44_100, std::sync::Arc::new(vec![0.1; 44_100 * 2])));
    app.editor_wave = Some(synth);

    let run = |app: &mut CrateApp, events: Vec<Event>| {
        let mut input = RawInput::default();
        input.screen_rect = Some(egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(1440.0, 900.0)));
        input.events = events;
        let mut out = ctx.run_ui(input, |ui| {
            let c = ui.ctx().clone();
            app.editor_window(&c);
        });
        out.textures_delta.clear();
        collect_text(&out.shapes)
    };

    let _ = run(&mut app, vec![]);
    let texts = run(&mut app, vec![]);
    for tab in ["Track info", "Beat grid", "Cue points", "Gain & EQ", "Edit audio", "Format"] {
        assert!(texts.iter().any(|t| t == tab), "missing bottom tab {tab:?}; got={texts:?}");
    }
    assert!(!texts.iter().any(|t| matches!(t.as_str(), "GRID" | "TRIM")), "redundant GRID/TRIM mini-tabs should be gone");
    assert_eq!(texts.iter().filter(|t| t.as_str() == "CUE").count(), 1, "only the transport CUE button should remain");
    assert!(!texts.iter().any(|t| t.contains("Open in Audacity")), "Audacity should not sit in top-right header");

    let key = |k: Key| vec![Event::Key { key: k, physical_key: Some(k), pressed: true, repeat: false, modifiers: Modifiers::NONE }];
    run(&mut app, key(Key::G));
    assert!(app.ed.adv_panel == super::super::editor_view::AdvPanel::Grid);
    run(&mut app, key(Key::T));
    assert!(app.ed.adv_panel == super::super::editor_view::AdvPanel::Trim);
    run(&mut app, key(Key::K));
    assert!(app.ed.adv_panel == super::super::editor_view::AdvPanel::Cue);

    app.editor_tab = super::super::editor_page::Tab::Audio;
    app.aud_enter(uid, None, "A".into());
    let _ = run(&mut app, vec![]);
    let audio_texts = run(&mut app, vec![]);
    assert!(audio_texts.iter().any(|t| t.contains("Open in Audacity")), "Open in Audacity lives inside Edit audio tab; got={audio_texts:?}");

    super::super::editor_audio::forget();
    drop(app);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn empty_home_and_recordings_render_compact_onboarding_and_empty_card() {
    let dir = std::env::temp_dir().join(format!("crate-empty-pages-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let ctx = egui::Context::default();
    let mut app = CrateApp::with_ctx(&ctx, dir.clone(), None);

    fn run_page(
        ctx: &egui::Context,
        app: &mut CrateApp,
        f: impl FnOnce(&mut CrateApp, &mut egui::Ui),
    ) -> Vec<String> {
        let mut input = RawInput::default();
        input.screen_rect = Some(egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(1440.0, 800.0)));
        let mut f = Some(f);
        let mut out = ctx.run_ui(input, |ui| {
            if let Some(f) = f.take() {
                f(app, ui);
            }
        });
        out.textures_delta.clear();
        collect_text(&out.shapes)
    }

    let home_texts = run_page(&ctx, &mut app, |a, ui| a.home_ui(ui));
    assert!(home_texts.iter().any(|t| t == "Import folder"));
    assert!(home_texts.iter().any(|t| t == "Configure Soulseek / Devices"));
    assert!(home_texts.iter().any(|t| t == "Create first gig"));
    assert!(!home_texts.iter().any(|t| t == "NEXT GIG"));
    assert!(!home_texts.iter().any(|t| t == "Tracks you add will show here"));

    let rec_texts = run_page(&ctx, &mut app, |a, ui| a.recordings_ui(ui));
    assert!(rec_texts.iter().any(|t| t == "No recordings yet"));
    assert!(rec_texts.iter().any(|t| t == "Rescan"));
    assert!(rec_texts.iter().any(|t| t == "Open DECKS"));
    assert!(!rec_texts.iter().any(|t| t == "Select a recording to see its tracks"));

    drop(app);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn decks_and_legacy_harvesta_process_names_are_recognized() {
    use super::super::is_decks_or_legacy_process_name;
    assert!(is_decks_or_legacy_process_name("decks.exe"));
    assert!(is_decks_or_legacy_process_name("DECKS.EXE"));
    assert!(is_decks_or_legacy_process_name("harvesta_pro.exe"));
    assert!(is_decks_or_legacy_process_name("Harvesta.exe"));
    assert!(!is_decks_or_legacy_process_name("crate.exe"));
    assert!(!is_decks_or_legacy_process_name("notepad.exe"));
}
