//! Q-55c: changing a song's beat grid from the Editor. The grid is the library's own (imported from Traktor and others, `get_grid`); an edit goes through
//! the library's grid API (`set_grid`, Q-46 D2), which keeps the grid it replaces as an origin row "grid:before" of the import run named, so the old grid
//! is never lost. Only a constant grid is edited (a variable one has anchors that are not edited here), and a song with no grid gets none made up.
use combine_library::api::{GridView, ImportGrid, Uid};
use combine_library::{LibraryHandle, Role};

/// The smallest tempo step the Editor's "−" and "+" make.
pub const BPM_STEP: f64 = 0.01;
/// "Move grid" distances: a little and a lot, in milliseconds.
pub const MOVE_LITTLE_MS: f64 = 5.0;
pub const MOVE_LOT_MS: f64 = 50.0;

/// The grid after an edit: the new tempo and the first beat in milliseconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NewGrid {
    pub bpm: f64,
    pub first_ms: f64,
}

/// Tempo changed by `delta` (kept to hundredths, within 20..400).
pub fn nudge_bpm(g: NewGrid, delta: f64) -> NewGrid {
    NewGrid { bpm: (((g.bpm + delta) * 100.0).round() / 100.0).clamp(20.0, 400.0), ..g }
}

/// Tempo doubled or halved, the first beat kept. Not rounded, so that ÷2 and then ×2 gives the original tempo back exactly (the display rounds).
pub fn scale_bpm(g: NewGrid, factor: f64) -> NewGrid {
    NewGrid { bpm: (g.bpm * factor).clamp(20.0, 400.0), ..g }
}

/// The label of the import runs the Editor's grid edits are written under. They are kept in the library (audit trail and undo point) but are not imports:
/// any import-history view lists runs through `import_history`.
pub const EDITOR_RUN: &str = "Crate Editor";

/// The import runs that are real imports (the Editor's grid-edit runs left out).
pub fn import_history(runs: Vec<combine_library::api::ImportRunView>) -> Vec<combine_library::api::ImportRunView> {
    runs.into_iter().filter(|r| r.label.as_deref() != Some(EDITOR_RUN)).collect()
}

/// The first beat moved by `ms` (negative: earlier), never before the start of the song.
pub fn shift(g: NewGrid, ms: f64) -> NewGrid {
    NewGrid { first_ms: (g.first_ms + ms).max(0.0), ..g }
}

/// What the Editor edits from a grid the library holds: a constant grid with a tempo and a first position.
pub fn editable(g: &GridView) -> Option<NewGrid> {
    (g.kind == "constant").then_some(())?;
    Some(NewGrid { bpm: g.bpm?, first_ms: g.first_ms.or_else(|| None)? })
}

/// Writes `new` as the song's grid under import run `run` (the old grid becomes "grid:before"), then gives it frames at `sample_rate`. Returns whether anything changed.
pub fn apply(h: &LibraryHandle, run: i64, uid: Uid, locked: bool, new: NewGrid, sample_rate: u32) -> Result<bool, String> {
    let g = ImportGrid { kind: "constant".into(), bpm: new.bpm, offset_ms: new.first_ms, locked, anchors: Vec::new() };
    let wrote = h.set_grid(Role::Prep, run, uid, g, false).map_err(|e| e.plain)?;
    if wrote {
        h.convert_pending(Role::Prep, uid, sample_rate, 0).map_err(|e| e.plain)?;
    }
    Ok(wrote)
}

#[cfg(test)]
mod tests {
    use super::*;
    use combine_library::api::ImportRecord;

    #[test]
    fn nudges_scales_and_shifts_stay_in_range() {
        let g = NewGrid { bpm: 124.0, first_ms: 20.0 };
        assert_eq!(nudge_bpm(g, 0.01).bpm, 124.01);
        assert_eq!(nudge_bpm(g, -0.01).bpm, 123.99);
        assert_eq!(scale_bpm(g, 2.0).bpm, 248.0);
        assert_eq!(scale_bpm(g, 0.5).bpm, 62.0);
        let odd = NewGrid { bpm: 123.45, first_ms: 20.0 };
        assert_eq!(scale_bpm(scale_bpm(odd, 0.5), 2.0), odd, "÷2 then ×2 gives the tempo back exactly, odd hundredths too");
        assert_eq!(scale_bpm(NewGrid { bpm: 300.0, ..g }, 2.0).bpm, 400.0, "clamped");
        assert_eq!(shift(g, -50.0).first_ms, 0.0, "not before the start");
        assert_eq!(shift(g, 5.0).first_ms, 25.0);
    }

    #[test]
    fn an_edit_keeps_the_old_grid_as_grid_before_and_gives_the_new_one_frames() {
        let dir = std::env::temp_dir().join(format!("crate-gridedit-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut lib = crate::library::Library::open(&dir).unwrap();
        let run = lib.handle.begin_import(Role::Prep, "t", "synthetic").unwrap();
        let rec = ImportRecord { title: "A".into(), artist: "B".into(), path: dir.join("a.wav").display().to_string(), grid: Some(ImportGrid { kind: "constant".into(), bpm: 124.0, offset_ms: 500.0, locked: false, anchors: vec![] }), ..Default::default() };
        lib.handle.import_records(Role::Prep, run, vec![rec]).unwrap();
        let uid = lib.handle.find_by_path(&dir.join("a.wav").display().to_string()).unwrap().expect("in");
        lib.handle.convert_pending(Role::Prep, uid, 48_000, 0).unwrap();
        let g = lib.handle.get_grid(uid).unwrap().unwrap();
        let cur = editable(&g).expect("a constant grid is editable");
        assert_eq!(cur, NewGrid { bpm: 124.0, first_ms: 500.0 });
        // no change: nothing is written
        assert!(!apply(&lib.handle, run, uid, false, cur, 48_000).unwrap());
        // a change: written, with frames, and the old grid kept
        let edit_run = lib.handle.begin_import(Role::Prep, EDITOR_RUN, "grid edit").unwrap();
        assert!(apply(&lib.handle, edit_run, uid, false, shift(nudge_bpm(cur, 0.01), 5.0), 48_000).unwrap());
        let g = lib.handle.get_grid(uid).unwrap().unwrap();
        assert_eq!((g.bpm, g.first_ms, g.pending, g.first_frame), (Some(124.01), Some(505.0), false, Some(24_240)));
        lib.handle.finish_import(Role::Prep, edit_run, "{}").unwrap();
        lib.close();
        let c = rusqlite::Connection::open_with_flags(dir.join(crate::library::DB_NAME), rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
        let before: String = c.query_row("SELECT source_value FROM origin WHERE target = 'grid:before'", [], |r| r.get(0)).unwrap();
        assert!(before.contains("\"bpm\":124") && before.contains("\"first_ms\":500"), "{before}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn halving_then_doubling_in_the_library_restores_the_grid_and_each_edit_keeps_its_before() {
        let dir = std::env::temp_dir().join(format!("crate-gridhalf-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut lib = crate::library::Library::open(&dir).unwrap();
        let run = lib.handle.begin_import(Role::Prep, "t", "synthetic").unwrap();
        let p = dir.join("a.wav").display().to_string();
        let rec = ImportRecord { title: "A".into(), artist: "B".into(), path: p.clone(), grid: Some(ImportGrid { kind: "constant".into(), bpm: 123.45, offset_ms: 500.0, locked: false, anchors: vec![] }), ..Default::default() };
        lib.handle.import_records(Role::Prep, run, vec![rec]).unwrap();
        let uid = lib.handle.find_by_path(&p).unwrap().expect("in");
        lib.handle.convert_pending(Role::Prep, uid, 44_100, 0).unwrap();
        let first = lib.handle.get_grid(uid).unwrap().unwrap();
        let orig = editable(&first).unwrap();
        let edit_run = lib.handle.begin_import(Role::Prep, EDITOR_RUN, "grid edit").unwrap();
        assert!(apply(&lib.handle, edit_run, uid, false, scale_bpm(orig, 0.5), 44_100).unwrap());
        let half = editable(&lib.handle.get_grid(uid).unwrap().unwrap()).unwrap();
        assert_eq!(half.bpm, 61.725);
        assert!(apply(&lib.handle, edit_run, uid, false, scale_bpm(half, 2.0), 44_100).unwrap());
        let back = lib.handle.get_grid(uid).unwrap().unwrap();
        assert_eq!((back.bpm, back.first_ms, back.first_frame, back.kind.as_str()), (first.bpm, first.first_ms, first.first_frame, "constant"), "the original grid is back");
        lib.handle.finish_import(Role::Prep, edit_run, "{}").unwrap();
        // the Editor's run is in the library but not in the import history
        let runs = lib.handle.list_import_runs().unwrap();
        assert!(runs.iter().any(|r| r.label.as_deref() == Some(EDITOR_RUN)), "kept as the audit trail");
        assert!(import_history(runs).iter().all(|r| r.label.as_deref() != Some(EDITOR_RUN)));
        lib.close();
        let c = rusqlite::Connection::open_with_flags(dir.join(crate::library::DB_NAME), rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
        let n: i64 = c.query_row("SELECT count(*) FROM origin WHERE target = 'grid:before' AND import_run = ?1", [edit_run], |r| r.get(0)).unwrap();
        assert_eq!(n, 2, "each of the two edits kept the grid it replaced");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_variable_grid_is_not_edited() {
        let g = GridView { kind: "variable".into(), bpm: Some(120.0), first_frame: None, first_ms: Some(0.0), pending: false, unverified: false, locked: false, anchor_count: 3 };
        assert!(editable(&g).is_none());
    }
}
