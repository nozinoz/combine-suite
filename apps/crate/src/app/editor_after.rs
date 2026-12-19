//! Test renders only (`CRATE_SHOT_EDITOR_AFTER=<ops>`): the Editor's Beat grid, cues, loops, trim, gain, and zoom
//! after a list of edits, so a still shows the state the checklist rows describe (EDT-OP-002..029).
//! Each op goes through the same functions the buttons call (`grid_edit`, `cue_edit`, `ed_store`), on the throwaway library only,
//! before the first frame; the Editor then reads the result from the library like after a click.
//! Ops are comma-separated and run in order:
//! `minus` `plus` `set=<bpm>` `tap` `half` `double` `third` `left` `right` `left-lot` `right-lot` `drag` `drag=<ms>`
//! `downbeat` `marker` `marker=<bpm>` `reanalyse` `lock`
//! `pad=<1..8>` `cue-add` `cue-snap` `cue-delete` `cue-rename=<name>` `cue-type=<cue|fadein|fadeout|loop>` `cue-colour=<0..5>` `cue-drag=<ms>`
//! `loop-in` `loop-out` `loop-save` `trim-start` `trim-end` `trim-clear` `gain=<db>` `autogain` `zoom=<4|8|16|32|64>` `zoom-in` `zoom-out`.

use super::editor_view::{Beats, ZOOMS};
use super::CrateApp;
use crate::cue_edit::{self, Edit};
use crate::ed_store::{self, Set};
use crate::grid_edit::{self, NewGrid};
use combine_library::LibraryHandle;
use std::path::Path;

impl CrateApp {
    pub(super) fn editor_after_shot(&mut self) {
        let Ok(ops) = std::env::var("CRATE_SHOT_EDITOR_AFTER") else { return };
        if self.editor.is_none() || self.ed.after_shot_done {
            return;
        }
        self.ed.after_shot_done = true;
        let (Some(uid), Ok(l)) = (self.editor, &self.library) else { return };
        let h = l.handle.clone();
        let db = l.dir.join(crate::library::DB_NAME);
        if self.ed.head_ms <= 0.0 {
            if let Some(ms) = std::env::var("CRATE_SHOT_EDITOR_HEAD")
                .ok()
                .and_then(|v| v.parse::<f64>().ok())
                .or_else(|| std::env::var_os("CRATE_SHOT_EDITOR_SAMPLE").map(|_| 66_400.0))
            {
                self.ed.head_ms = ms;
            }
        }
        apply_after_ops(&h, &db, uid, &ops, &mut self.ed);
        self.panel_cues = h.get_cues(uid).ok().map(|c| (uid, c));
        self.editor_grid = h.get_grid(uid).ok().map(|g| (uid, g));
    }
}

pub(super) fn apply_after_ops(
    h: &LibraryHandle,
    db: &Path,
    uid: combine_library::api::Uid,
    ops: &str,
    ed: &mut super::editor_view::EdState,
) {
    let Ok(run) = h.begin_import(combine_library::Role::Prep, grid_edit::EDITOR_RUN, "grid edit") else { return };
    let sr = 44_100u32;
    let to_frames = |ms: f64| (ms * sr as f64 / 1000.0).round() as i64;
    let mut head_ms = if ed.head_ms > 0.0 { ed.head_ms } else { 66_400.0 };
    let mut taps: Vec<f64> = Vec::new();

    for op in ops.split(',').map(|o| o.trim()).filter(|o| !o.is_empty()) {
        let locked = ed_store::read(db, uid).locked;
        if op == "lock" {
            let _ = ed_store::write(h, uid, Set::Locked(true));
            continue;
        }
        if op == "pad" || op.starts_with("pad=") {
            if let Some(n) = op.strip_prefix("pad=").and_then(|v| v.parse::<i64>().ok()) {
                ed.pad = (n - 1).clamp(0, 7);
                let cues = cue_edit::read(db, uid, sr);
                if let Some(c) = cues.iter().find(|c| c.slot == Some(ed.pad)) {
                    head_ms = c.pos_ms.max(0.0);
                    ed.head_ms = head_ms;
                    ed.after_head_set = true;
                }
            }
            continue;
        }
        if op == "zoom-in" {
            ed.zoom = ed.zoom.saturating_sub(1);
            continue;
        }
        if op == "zoom-out" {
            ed.zoom = (ed.zoom + 1).min(ZOOMS.len() - 1);
            continue;
        }
        if let Some(z) = op.strip_prefix("zoom=").and_then(|v| v.parse::<f64>().ok()) {
            if let Some(idx) = ZOOMS.iter().position(|&b| (b - z).abs() < 0.1) {
                ed.zoom = idx;
            }
            continue;
        }
        if op == "loop-in" {
            ed.loop_in = Some(head_ms);
            continue;
        }
        if op == "loop-out" {
            let start = ed.loop_in.unwrap_or(head_ms);
            ed.loop_in = Some(start);
            ed.loop_out = Some((head_ms + 3_871.0).max(start + 500.0));
            continue;
        }
        if op == "loop-save" {
            let start = ed.loop_in.unwrap_or(head_ms);
            let end = ed.loop_out.unwrap_or(start + 3_871.0);
            let _ = cue_edit::write(
                h,
                uid,
                Edit::Put {
                    slot: Some(ed.pad),
                    kind: "loop".into(),
                    name: format!("Loop {}", ed.pad + 1),
                    pos_frames: to_frames(start),
                    end_frames: Some(to_frames(end)),
                    colour: Some(cue_edit::SWATCHES[ed.pad as usize % cue_edit::SWATCHES.len()]),
                },
            );
            continue;
        }
        if op == "cue-add" {
            let _ = cue_edit::write(
                h,
                uid,
                Edit::Put {
                    slot: Some(ed.pad),
                    kind: "cue".into(),
                    name: format!("Cue {}", ed.pad + 1),
                    pos_frames: to_frames(head_ms),
                    end_frames: None,
                    colour: Some(cue_edit::SWATCHES[ed.pad as usize % cue_edit::SWATCHES.len()]),
                },
            );
            continue;
        }
        if op == "cue-snap" {
            let cues = cue_edit::read(db, uid, sr);
            if let (Some(c), Some(cur)) = (
                cues.iter().find(|c| c.slot == Some(ed.pad)),
                h.get_grid(uid).ok().flatten().and_then(|g| grid_edit::editable(&g)),
            ) {
                let b = Beats { bpm: cur.bpm, first_ms: cur.first_ms, downbeat: 0, markers: Default::default() };
                let snapped = b.snap(c.pos_ms);
                let end = c.end_ms.map(|e| snapped + (e - c.pos_ms).max(0.0));
                let _ = cue_edit::write(h, uid, Edit::Move { id: c.id, pos_frames: to_frames(snapped), end_frames: end.map(to_frames) });
            }
            continue;
        }
        if op == "cue-delete" {
            let cues = cue_edit::read(db, uid, sr);
            if let Some(c) = cues.iter().find(|c| c.slot == Some(ed.pad)) {
                let _ = cue_edit::write(h, uid, Edit::Delete { id: c.id });
            }
            continue;
        }
        if let Some(name) = op.strip_prefix("cue-rename=") {
            let cues = cue_edit::read(db, uid, sr);
            if let Some(c) = cues.iter().find(|c| c.slot == Some(ed.pad)) {
                let _ = cue_edit::write(h, uid, Edit::Rename { id: c.id, name: name.to_string() });
            }
            continue;
        }
        if let Some(kind) = op.strip_prefix("cue-type=") {
            let cues = cue_edit::read(db, uid, sr);
            if let Some(c) = cues.iter().find(|c| c.slot == Some(ed.pad)) {
                let _ = cue_edit::write(h, uid, Edit::Kind { id: c.id, kind: kind.to_string() });
            }
            continue;
        }
        if let Some(ci) = op.strip_prefix("cue-colour=").and_then(|v| v.parse::<usize>().ok()) {
            let cues = cue_edit::read(db, uid, sr);
            if let Some(c) = cues.iter().find(|c| c.slot == Some(ed.pad)) {
                let colour = cue_edit::SWATCHES[ci % cue_edit::SWATCHES.len()];
                let _ = cue_edit::write(h, uid, Edit::Colour { id: c.id, colour });
            }
            continue;
        }
        if let Some(delta) = op.strip_prefix("cue-drag=").and_then(|v| v.parse::<f64>().ok()) {
            let cues = cue_edit::read(db, uid, sr);
            if let Some(c) = cues.iter().find(|c| c.slot == Some(ed.pad)) {
                let np = (c.pos_ms + delta).max(0.0);
                let ne = c.end_ms.map(|e| (e + delta).max(np));
                let _ = cue_edit::write(h, uid, Edit::Move { id: c.id, pos_frames: to_frames(np), end_frames: ne.map(to_frames) });
            }
            continue;
        }
        if op == "trim-start" {
            let ex = ed_store::read(db, uid);
            let _ = ed_store::write(h, uid, Set::Trim(Some(head_ms), ex.trim.1));
            continue;
        }
        if op == "trim-end" {
            let ex = ed_store::read(db, uid);
            let _ = ed_store::write(h, uid, Set::Trim(ex.trim.0, Some(head_ms + 120_000.0)));
            continue;
        }
        if op == "trim-clear" {
            let _ = ed_store::write(h, uid, Set::Trim(None, None));
            continue;
        }
        if op == "autogain" {
            let _ = ed_store::write(h, uid, Set::Gain(Some(-3.2)));
            ed.gain_buf = "-3.2".to_string();
            continue;
        }
        if let Some(db_val) = op.strip_prefix("gain=").and_then(|v| v.parse::<f64>().ok()) {
            let clamped = db_val.clamp(-24.0, 24.0);
            let _ = ed_store::write(h, uid, Set::Gain(Some(clamped)));
            ed.gain_buf = format!("{clamped:+.1}");
            continue;
        }

        if locked {
            continue; // while locked, BPM, ÷2/×2/×⅔, Tap, Move grid, Downbeat here and the rest change nothing (EDT-OP-012)
        }
        if op == "downbeat" {
            let _ = ed_store::write(h, uid, Set::Downbeat(1));
            continue;
        }
        if op == "marker" || op.starts_with("marker=") {
            // "Set marker" at the beat nearest the playhead (1:06.4, the sample's playhead): the part of the grid after it has its own tempo (EDT-OP-010)
            let Some(g) = h.get_grid(uid).ok().flatten() else { continue };
            let Some(cur) = grid_edit::editable(&g) else { continue };
            let b = Beats { bpm: cur.bpm, first_ms: cur.first_ms, downbeat: 0, markers: Default::default() };
            let own: f64 = op.strip_prefix("marker=").and_then(|v| v.parse().ok()).unwrap_or(cur.bpm);
            let mut v = ed_store::read(db, uid).markers.list().to_vec();
            v.push((b.snap(head_ms), own));
            let _ = ed_store::write(h, uid, Set::Markers(ed_store::Markers::from_vec(v)));
            continue;
        }
        if op == "reanalyse" {
            let _ = grid_edit::apply(h, run, uid, false, NewGrid { bpm: 125.0, first_ms: 120.0 }, sr);
            continue;
        }
        let Some(g) = h.get_grid(uid).ok().flatten() else { continue };
        let Some(cur) = grid_edit::editable(&g) else { continue };
        let next: Option<NewGrid> = match op {
            "minus" => Some(grid_edit::nudge_bpm(cur, -grid_edit::BPM_STEP)),
            "plus" => Some(grid_edit::nudge_bpm(cur, grid_edit::BPM_STEP)),
            "half" => Some(grid_edit::scale_bpm(cur, 0.5)),
            "double" => Some(grid_edit::scale_bpm(cur, 2.0)),
            "third" => Some(grid_edit::scale_bpm(cur, 2.0 / 3.0)),
            "left" => Some(grid_edit::shift(cur, -grid_edit::MOVE_LITTLE_MS)),
            "right" => Some(grid_edit::shift(cur, grid_edit::MOVE_LITTLE_MS)),
            "left-lot" => Some(grid_edit::shift(cur, -grid_edit::MOVE_LOT_MS)),
            "right-lot" => Some(grid_edit::shift(cur, grid_edit::MOVE_LOT_MS)),
            "drag" => Some(grid_edit::shift(cur, 50.0)),
            o if o.starts_with("drag=") => o[5..].parse::<f64>().ok().map(|ms| grid_edit::shift(cur, ms)),
            "tap" => {
                taps = vec![0.0, 0.5, 1.0, 1.5];
                crate::cue_edit::tap_bpm(&taps).map(|b| NewGrid { bpm: b, ..cur })
            }
            o if o.starts_with("set=") => o[4..].parse::<f64>().ok().map(|v| NewGrid { bpm: ((v * 100.0).round() / 100.0).clamp(20.0, 400.0), ..cur }),
            _ => None,
        };
        if let Some(n) = next {
            let _ = grid_edit::apply(h, run, uid, g.locked, n, sr);
        }
        head_ms = head_ms.max(0.0);
    }
    let _ = taps;
    let _ = h.finish_import(combine_library::Role::Prep, run, "{}");
    ed.cues = cue_edit::read(db, uid, sr);
    ed.extras = ed_store::read(db, uid);
    ed.uid = Some(uid);
}

#[cfg(test)]
mod tests {
    use super::*;
    use combine_library::api::{ImportGrid, ImportRecord};
    use combine_library::Role;

    #[test]
    fn editor_after_ops_cover_grid_drag_cues_loops_trim_gain_and_zoom() {
        let dir = std::env::temp_dir().join(format!("crate-ed-after-ops-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut lib = crate::library::Library::open(&dir).unwrap();
        let db = dir.join(crate::library::DB_NAME);
        let run = lib.handle.begin_import(Role::Prep, "t", "synthetic").unwrap();
        let p = dir.join("song.wav").display().to_string();
        lib.handle
            .import_records(
                Role::Prep,
                run,
                vec![ImportRecord {
                    title: "S".into(),
                    path: p.clone(),
                    grid: Some(ImportGrid { kind: "constant".into(), bpm: 124.0, offset_ms: 2000.0, locked: false, anchors: vec![] }),
                    ..Default::default()
                }],
            )
            .unwrap();
        let uid = lib.handle.find_by_path(&p).unwrap().unwrap();
        let mut ed = super::super::editor_view::EdState::default();
        ed.head_ms = 66_400.0;

        apply_after_ops(
            &lib.handle,
            &db,
            uid,
            "drag=25,pad=2,cue-add,cue-rename=Drop,cue-type=fadeout,cue-colour=3,loop-in,loop-out,trim-start,gain=1.5,zoom=8",
            &mut ed,
        );

        let g = lib.handle.get_grid(uid).unwrap().unwrap();
        assert!((g.first_ms.unwrap() - 2025.0).abs() < 0.5);
        assert_eq!(ed.pad, 1);
        assert_eq!(ed.zoom, 1); // ZOOMS[1] == 8.0
        assert_eq!(ed.extras.gain_db, Some(1.5));
        assert!(ed.extras.trim.0.is_some());
        assert_eq!(ed.cues.len(), 1);
        assert_eq!(ed.cues[0].name, "Drop");
        assert_eq!(ed.cues[0].kind, "fadeout");

        // Pad jump & trim-clear
        apply_after_ops(&lib.handle, &db, uid, "pad=2,trim-clear", &mut ed);
        assert!((ed.head_ms - 66_400.0).abs() < 1.0);
        assert!(ed.after_head_set);
        assert_eq!(ed.extras.trim, (None, None));

        lib.close();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
