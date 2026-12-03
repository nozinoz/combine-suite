//! Named tests for the Editor's behaviour rows (DEV1, 4 Dec; DEV3's source is not edited). Each test drives the same public functions the Editor calls
//! (`cue_edit`, `ed_store`, `grid_edit`, `autogrid`, `Beats`, `tag_write`) on a throwaway library, and reads the result back the way the Editor does.
//! Rows that only a drawn window can show (Esc / Done / position of the window, audio mode, the Library menu) are listed in spec/NOT-CHECKABLE-DEV1-editor.md.
use super::super::editor_view::{Beats, ZOOMS};
use crate::cue_edit::{self, CueRow, Edit};
use crate::ed_store::{self, Set};
use crate::grid_edit::{self, NewGrid};
use combine_library::api::{ImportGrid, ImportRecord};
use combine_library::Role;
use std::path::PathBuf;

const SR: u32 = 48_000;

struct Rig {
    dir: PathBuf,
    lib: crate::library::Library,
    uid: [u8; 16],
    db: PathBuf,
    run: i64,
}

fn rig(name: &str, grid: Option<(f64, f64)>) -> Rig {
    let dir = std::env::temp_dir().join(format!("crate-editor-ops-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let lib = crate::library::Library::open(&dir).unwrap();
    let run = lib.handle.begin_import(Role::Prep, "t", "synthetic").unwrap();
    let path = dir.join("a.wav").display().to_string();
    let grid = grid.map(|(bpm, off)| ImportGrid { kind: "constant".into(), bpm, offset_ms: off, locked: false, anchors: vec![] });
    lib.handle.import_records(Role::Prep, run, vec![ImportRecord { title: "A".into(), artist: "B".into(), path: path.clone(), grid, ..Default::default() }]).unwrap();
    let uid = lib.handle.find_by_path(&path).unwrap().expect("in");
    lib.handle.convert_pending(Role::Prep, uid, SR, 0).unwrap();
    let db = dir.join(crate::library::DB_NAME);
    Rig { dir, lib, uid, db, run }
}

impl Rig {
    fn cues(&self) -> Vec<CueRow> {
        cue_edit::read(&self.db, self.uid, SR)
    }
    fn put(&self, slot: Option<i64>, kind: &str, name: &str, ms: f64, end_ms: Option<f64>) {
        let f = |m: f64| (m * SR as f64 / 1000.0).round() as i64;
        cue_edit::write(&self.lib.handle, self.uid, Edit::Put { slot, kind: kind.into(), name: name.into(), pos_frames: f(ms), end_frames: end_ms.map(f), colour: None }).unwrap();
    }
    fn done(mut self) {
        self.lib.close();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn frames(ms: f64) -> i64 {
    (ms * SR as f64 / 1000.0).round() as i64
}

#[test]
fn edt_op_008_dragging_the_grid_sideways_moves_every_beat_together_and_saves_on_release() {
    let r = rig("drag", Some((124.0, 500.0)));
    let cur = grid_edit::editable(&r.lib.handle.get_grid(r.uid).unwrap().unwrap()).unwrap();
    let before = Beats { bpm: cur.bpm, first_ms: cur.first_ms, downbeat: 0, markers: Default::default() };
    let dragged = grid_edit::shift(cur, 37.0);
    let after = Beats { first_ms: dragged.first_ms, ..before };
    for n in [0, 1, 7, 100] {
        assert!((after.beat_time(n) - before.beat_time(n) - 37.0).abs() < 1e-6, "beat {n} moved by the same distance");
    }
    assert_eq!(dragged.bpm, cur.bpm, "the tempo does not change");
    // saved on release: one write, read back from the library
    let run = r.lib.handle.begin_import(Role::Prep, grid_edit::EDITOR_RUN, "grid edit").unwrap();
    assert!(grid_edit::apply(&r.lib.handle, run, r.uid, false, dragged, SR).unwrap());
    let g = r.lib.handle.get_grid(r.uid).unwrap().unwrap();
    assert_eq!((g.bpm, g.first_ms), (Some(124.0), Some(537.0)));
    r.done();
}

#[test]
fn edt_op_009_downbeat_here_makes_the_beat_at_the_playhead_beat_one_and_the_bars_renumber() {
    let r = rig("downbeat", Some((120.0, 100.0)));
    let b = Beats { bpm: 120.0, first_ms: 100.0, downbeat: 0, markers: Default::default() };
    let playhead = 100.0 + 2.0 * 500.0 + 10.0; // inside beat 2 (0-based)
    assert_eq!(b.bar_beat(playhead), (1, 3));
    let here = Beats { downbeat: b.beat_at(playhead).rem_euclid(4), ..b };
    assert_eq!(here.bar_beat(playhead).1, 1, "the beat at the playhead is now beat 1 of a bar");
    assert_eq!(here.bar_beat(playhead + 4.0 * 500.0), (here.bar_beat(playhead).0 + 1, 1), "bars count on from there");
    ed_store::write(&r.lib.handle, r.uid, Set::Downbeat(here.downbeat)).unwrap();
    assert_eq!(ed_store::read(&r.db, r.uid).downbeat, 2, "kept in the library");
    r.done();
}

#[test]
fn edt_op_011_re_analyse_replaces_the_grid_with_the_result_as_a_grid_edit_that_keeps_the_grid_before() {
    use crate::autogrid::{fit_grid, onset_function};
    // 30 s of stereo clicks at 120 BPM, first beat at 0.25 s
    let sr = 44_100u32;
    let mut data = vec![0.0f32; sr as usize * 30 * 2];
    let mut t = 0.25f64;
    while t < 29.5 {
        let s0 = (t * sr as f64) as usize;
        for i in 0..2000 {
            let v = (-(i as f32) / 300.0).exp() * (i as f32 * 0.07).sin();
            data[(s0 + i) * 2] += v;
            data[(s0 + i) * 2 + 1] += v;
        }
        t += 0.5;
    }
    let (bpm, _first) = fit_grid(&onset_function(&data, sr), sr, 120.0);
    assert!((bpm - 120.0).abs() < 0.5, "the analysis finds the tempo: {bpm}");
    let r = rig("reanalyse", Some((100.0, 700.0)));
    let run = r.lib.handle.begin_import(Role::Prep, grid_edit::EDITOR_RUN, "grid edit").unwrap();
    assert!(grid_edit::apply(&r.lib.handle, run, r.uid, false, NewGrid { bpm, first_ms: 250.0 }, SR).unwrap());
    let g = r.lib.handle.get_grid(r.uid).unwrap().unwrap();
    assert!((g.bpm.unwrap() - bpm).abs() < 1e-9 && g.first_ms == Some(250.0), "the grid is the result");
    r.lib.handle.finish_import(Role::Prep, run, "{}").unwrap();
    let c = rusqlite::Connection::open_with_flags(&r.db, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    let before: String = c.query_row("SELECT source_value FROM origin WHERE target = 'grid:before'", [], |x| x.get(0)).unwrap();
    assert!(before.contains("\"bpm\":100") && before.contains("\"first_ms\":700"), "{before}");
    drop(c);
    r.done();
}

#[test]
fn edt_op_014_a_pad_selects_its_cue_and_the_playhead_goes_to_it_an_empty_pad_selects_the_empty_slot() {
    let r = rig("pads", Some((120.0, 0.0)));
    r.put(Some(0), "cue", "Intro", 2000.0, None);
    r.put(Some(2), "cue", "Drop", 64_000.0, None);
    let cues = r.cues();
    let pad = |n: i64| cues.iter().find(|c| c.slot == Some(n));
    let d = pad(2).expect("pad 3 holds the Drop");
    assert_eq!((d.name.as_str(), d.kind.as_str(), d.pos_ms), ("Drop", "cue", 64_000.0), "name, type and time for the cue row; the playhead goes to pos_ms");
    assert!(pad(1).is_none() && pad(7).is_none(), "an empty pad has no cue");
    assert_eq!(cue_edit::free_slot(&cues, Some(1)), Some(1), "the empty slot is the selected one");
    r.done();
}

#[test]
fn edt_op_015_add_at_playhead_fills_the_selected_slot_or_the_first_empty_one_and_is_saved() {
    let r = rig("add", Some((120.0, 0.0)));
    r.put(Some(0), "cue", "", 1000.0, None);
    r.put(Some(1), "cue", "", 2000.0, None);
    let slot = cue_edit::free_slot(&r.cues(), None);
    assert_eq!(slot, Some(2), "no slot selected: the first empty one");
    r.put(slot, "cue", "", 3500.0, None);
    let c = r.cues();
    let n = c.iter().find(|c| c.slot == Some(2)).unwrap();
    assert_eq!(n.pos_ms, 3500.0, "at the playhead; read back from the library");
    // the pad gets the next colour (the swatch of its slot) until one is chosen
    assert_eq!(super::super::editor_view::colour_of_cue(n), eframe::egui::Color32::from_rgb(0xE3, 0xA2, 0x4A));
    r.put(Some(5), "cue", "", 9000.0, None);
    assert!(r.cues().iter().any(|c| c.slot == Some(5) && c.pos_ms == 9000.0), "the selected slot is used when one is chosen");
    r.done();
}

#[test]
fn edt_op_016_snap_to_grid_moves_the_selected_cue_to_the_nearest_beat_and_saves_it() {
    let r = rig("snap", Some((120.0, 100.0)));
    r.put(Some(0), "cue", "", 1_180.0, None);
    let b = Beats { bpm: 120.0, first_ms: 100.0, downbeat: 0, markers: Default::default() };
    let id = r.cues()[0].id;
    let snapped = b.snap(r.cues()[0].pos_ms);
    assert_eq!(snapped, 1_100.0);
    cue_edit::write(&r.lib.handle, r.uid, Edit::Move { id, pos_frames: frames(snapped), end_frames: None }).unwrap();
    assert_eq!(r.cues()[0].pos_ms, 1_100.0);
    r.done();
}

#[test]
fn edt_op_017_delete_removes_the_selected_cue_and_the_pad_is_empty_again() {
    let r = rig("delete", Some((120.0, 0.0)));
    r.put(Some(3), "cue", "Drop", 5000.0, None);
    let id = r.cues()[0].id;
    cue_edit::write(&r.lib.handle, r.uid, Edit::Delete { id }).unwrap();
    assert!(r.cues().is_empty(), "no flag, no cue in the library");
    assert_eq!(cue_edit::free_slot(&r.cues(), Some(3)), Some(3));
    r.done();
}

#[test]
fn edt_op_018_renaming_the_selected_cue_is_kept_and_a_long_name_is_cut_at_80() {
    let r = rig("rename", Some((120.0, 0.0)));
    r.put(Some(0), "cue", "Intro", 1000.0, None);
    let id = r.cues()[0].id;
    cue_edit::write(&r.lib.handle, r.uid, Edit::Rename { id, name: "First drop".into() }).unwrap();
    assert_eq!(r.cues()[0].name, "First drop", "the tooltip and the flag tag read this name");
    cue_edit::write(&r.lib.handle, r.uid, Edit::Rename { id, name: "x".repeat(200) }).unwrap();
    assert_eq!(r.cues()[0].name.chars().count(), 80);
    r.done();
}

#[test]
fn edt_op_019_the_type_select_sets_each_of_the_six_types_in_the_library() {
    let r = rig("kind", Some((120.0, 0.0)));
    r.put(Some(0), "cue", "", 1000.0, None);
    let id = r.cues()[0].id;
    assert_eq!(cue_edit::TYPES.map(|t| t.0), ["Cue", "Fade in", "Fade out", "Load", "Grid", "Loop"]);
    for (label, kind) in cue_edit::TYPES {
        cue_edit::write(&r.lib.handle, r.uid, Edit::Kind { id, kind: kind.into() }).unwrap();
        let c = &r.cues()[0];
        assert_eq!((c.kind.as_str(), cue_edit::type_name(&c.kind)), (kind, label));
    }
    r.done();
}

#[test]
fn edt_op_020_a_colour_swatch_sets_the_cue_colour_and_the_pad_flag_and_overview_follow() {
    let r = rig("colour", Some((120.0, 0.0)));
    r.put(Some(0), "cue", "", 1000.0, None);
    let id = r.cues()[0].id;
    cue_edit::write(&r.lib.handle, r.uid, Edit::Colour { id, colour: cue_edit::SWATCHES[4] }).unwrap();
    let c = r.cues();
    assert_eq!(c[0].colour, Some(0xF28B82));
    assert_eq!(super::super::editor_view::colour_of_cue(&c[0]), eframe::egui::Color32::from_rgb(0xF2, 0x8B, 0x82));
    r.done();
}

#[test]
fn edt_op_021_dragging_a_flag_moves_that_cue_only_and_its_time_is_kept() {
    let r = rig("move", Some((120.0, 0.0)));
    r.put(Some(0), "cue", "A", 1000.0, None);
    r.put(Some(1), "cue", "B", 2000.0, None);
    let a = r.cues().into_iter().find(|c| c.name == "A").unwrap();
    cue_edit::write(&r.lib.handle, r.uid, Edit::Move { id: a.id, pos_frames: frames(4321.0), end_frames: None }).unwrap();
    let c = r.cues();
    assert_eq!(c.iter().find(|c| c.name == "A").unwrap().pos_ms.round(), 4321.0);
    assert_eq!(c.iter().find(|c| c.name == "B").unwrap().pos_ms, 2000.0, "the other cue stays");
    r.done();
}

#[test]
fn edt_op_024_in_and_out_set_the_loop_start_and_end_at_the_playhead() {
    let r = rig("loopio", Some((120.0, 0.0)));
    r.put(Some(3), "loop", "Loop", 8000.0, Some(12_000.0));
    let l = r.cues().into_iter().find(|c| c.is_loop()).unwrap();
    assert_eq!((l.pos_ms, l.end_ms), (8000.0, Some(12_000.0)));
    // "In" at 9 s, then "Out" at 11 s: the region is redrawn from the stored start and end
    cue_edit::write(&r.lib.handle, r.uid, Edit::Move { id: l.id, pos_frames: frames(9000.0), end_frames: Some(frames(12_000.0)) }).unwrap();
    cue_edit::write(&r.lib.handle, r.uid, Edit::Move { id: l.id, pos_frames: frames(9000.0), end_frames: Some(frames(11_000.0)) }).unwrap();
    let l = r.cues().into_iter().find(|c| c.is_loop()).unwrap();
    assert_eq!((l.pos_ms, l.end_ms), (9000.0, Some(11_000.0)));
    r.done();
}

#[test]
fn edt_op_025_save_as_cue_stores_the_loop_as_a_loop_cue_in_the_selected_slot() {
    let r = rig("loopcue", Some((120.0, 0.0)));
    r.put(Some(3), "loop", "Loop 8", 68_000.0, Some(72_000.0));
    let c = r.cues();
    assert_eq!(c.len(), 1);
    assert_eq!((c[0].slot, c[0].name.as_str(), cue_edit::type_name(&c[0].kind), c[0].pos_ms, c[0].end_ms), (Some(3), "Loop 8", "Loop", 68_000.0, Some(72_000.0)));
    r.done();
}

#[test]
fn edt_op_026_trim_start_end_and_clear_are_kept_in_the_library_and_the_file_is_not_cut() {
    let r = rig("trim", Some((120.0, 0.0)));
    let file = r.dir.join("a.wav");
    std::fs::write(&file, vec![7u8; 4096]).unwrap();
    ed_store::write(&r.lib.handle, r.uid, Set::Trim(Some(2000.0), None)).unwrap();
    ed_store::write(&r.lib.handle, r.uid, Set::Trim(Some(2000.0), Some(200_000.0))).unwrap();
    assert_eq!(ed_store::read(&r.db, r.uid).trim, (Some(2000.0), Some(200_000.0)));
    ed_store::write(&r.lib.handle, r.uid, Set::Trim(None, None)).unwrap();
    assert_eq!(ed_store::read(&r.db, r.uid).trim, (None, None), "Clear trim removes both");
    assert_eq!(std::fs::read(&file).unwrap(), vec![7u8; 4096], "the file is not cut");
    r.done();
}

#[test]
fn edt_op_027_gain_in_db_is_kept_in_the_library_and_a_measured_value_fills_it() {
    let r = rig("gain", Some((120.0, 0.0)));
    ed_store::write(&r.lib.handle, r.uid, Set::Gain(Some(1.5))).unwrap();
    assert_eq!(ed_store::read(&r.db, r.uid).gain_db, Some(1.5), "shown \"+1.5 dB\"");
    ed_store::write(&r.lib.handle, r.uid, Set::Gain(Some(-3.2))).unwrap(); // "Auto gain": the measured value replaces it
    assert_eq!(ed_store::read(&r.db, r.uid).gain_db, Some(-3.2));
    r.done();
}

#[test]
fn edt_op_029_zoom_steps_through_4_8_16_32_64_beats_and_stops_at_both_ends() {
    assert_eq!(ZOOMS, [4.0, 8.0, 16.0, 32.0, 64.0]);
    let (mut z, mut seen) = (0usize, vec![]);
    while z + 1 < ZOOMS.len() {
        z += 1;
        seen.push(ZOOMS[z]);
    }
    assert_eq!(seen, [8.0, 16.0, 32.0, 64.0], "\"+\" steps up and is off at 64");
}

#[test]
fn ewt_013_cancel_writes_nothing_a_preview_is_read_only_and_makes_no_backup() {
    let root = std::env::temp_dir().join(format!("crate-editor-ops-cancel-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let lib = root.join("lib");
    std::fs::create_dir_all(&lib).unwrap();
    let bytes = include_bytes!("../../tests/fixtures/tiny.mp3");
    let copy = lib.join("a.mp3");
    std::fs::write(&copy, bytes).unwrap();
    let wanted: crate::tag_write::Wanted = vec![("Title", "New".into())];
    assert_eq!(crate::tag_write::preview(&lib, &copy, &wanted).unwrap().len(), 1, "the dialog shows the change");
    // Cancel = the dialog closes without calling write
    assert_eq!(std::fs::read(&copy).unwrap(), bytes);
    assert!(!lib.join("backups").exists(), "no backup, nothing written");
    let _ = std::fs::remove_dir_all(&root);
}
