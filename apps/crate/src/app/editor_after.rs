//! Test renders only (`CRATE_SHOT_EDITOR_AFTER=<ops>`, DEV1): the Editor's Beat grid after a list of edits, so a still shows the state the checklist rows describe
//! (EDT-OP-002..007, 012). Each op goes through the same functions the buttons call (`grid_edit`, `cue_edit::tap_bpm`, `ed_store`), on the throwaway library only,
//! before the first frame; the Editor then reads the result from the library like after a click. The ops are comma separated and run in order:
//! `minus` `plus` `set=<bpm>` `tap` `half` `double` `third` `left` `right` `left-lot` `right-lot` `downbeat` `marker` `marker=<bpm>` `lock` (a locked grid refuses every later op, as the Editor does).
use super::CrateApp;
use crate::grid_edit::{self, NewGrid};

impl CrateApp {
    pub(super) fn editor_after_shot(&mut self) {
        static DONE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        let Ok(ops) = std::env::var("CRATE_SHOT_EDITOR_AFTER") else { return };
        if self.editor.is_none() || DONE.swap(true, std::sync::atomic::Ordering::Relaxed) {
            return;
        }
        let (Some(uid), Ok(l)) = (self.editor, &self.library) else { return };
        let h = l.handle.clone();
        let db = l.dir.join(crate::library::DB_NAME);
        let Ok(run) = h.begin_import(combine_library::Role::Prep, grid_edit::EDITOR_RUN, "grid edit") else { return };
        let mut taps: Vec<f64> = Vec::new();
        for op in ops.split(',').map(|o| o.trim()).filter(|o| !o.is_empty()) {
            let locked = crate::ed_store::read(&db, uid).locked;
            if op == "lock" {
                let _ = crate::ed_store::write(&h, uid, crate::ed_store::Set::Locked(true));
                continue;
            }
            if locked {
                continue; // while locked, BPM, ÷2/×2/×⅔, Tap, Move grid, Downbeat here and the rest change nothing (EDT-OP-012)
            }
            if op == "downbeat" {
                let _ = crate::ed_store::write(&h, uid, crate::ed_store::Set::Downbeat(1));
                continue;
            }
            if op == "marker" || op.starts_with("marker=") {
                // "Set marker" at the beat nearest the playhead (1:06.4, the sample's playhead): the part of the grid after it has its own tempo (EDT-OP-010)
                let Some(g) = h.get_grid(uid).ok().flatten() else { continue };
                let Some(cur) = grid_edit::editable(&g) else { continue };
                let b = super::editor_view::Beats { bpm: cur.bpm, first_ms: cur.first_ms, downbeat: 0, markers: Default::default() };
                let own: f64 = op.strip_prefix("marker=").and_then(|v| v.parse().ok()).unwrap_or(cur.bpm);
                let mut v = crate::ed_store::read(&db, uid).markers.list().to_vec();
                v.push((b.snap(66_400.0), own));
                let _ = crate::ed_store::write(&h, uid, crate::ed_store::Set::Markers(crate::ed_store::Markers::from_vec(v)));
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
                "tap" => {
                    // four taps half a second apart: 120 BPM
                    taps = vec![0.0, 0.5, 1.0, 1.5];
                    crate::cue_edit::tap_bpm(&taps).map(|b| NewGrid { bpm: b, ..cur })
                }
                o if o.starts_with("set=") => o[4..].parse::<f64>().ok().map(|v| NewGrid { bpm: ((v * 100.0).round() / 100.0).clamp(20.0, 400.0), ..cur }),
                _ => None,
            };
            if let Some(n) = next {
                let _ = grid_edit::apply(&h, run, uid, g.locked, n, 44_100);
            }
        }
        let _ = taps;
        let _ = h.finish_import(combine_library::Role::Prep, run, "{}");
    }
}
