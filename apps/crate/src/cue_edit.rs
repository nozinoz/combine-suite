//! EDT-OP-015..021, 024, 025: the Editor's cue and loop edits, kept in the library (never in the music file). Reads go through a read-only connection
//! (the colour and the row id are not in the API's CueView); writes go through the library's own hook (`run_write`, one transaction, revisions from the
//! service). A cue made here is a user cue: `created_by` 'user'. Positions are frames at the song's sample rate; the Editor converts from milliseconds.
use combine_library::{LibraryHandle, Progress, Role};
use rusqlite::{params, Connection, OpenFlags};
use std::path::Path;

#[derive(Clone, Debug, PartialEq)]
pub struct CueRow {
    pub id: i64,
    /// 'cue' | 'fadein' | 'fadeout' | 'load' | 'grid' | 'loop'
    pub kind: String,
    /// hot-cue slot 0..7; None for a memory cue
    pub slot: Option<i64>,
    pub name: String,
    pub pos_ms: f64,
    pub end_ms: Option<f64>,
    pub colour: Option<i64>,
}

impl CueRow {
    pub fn is_loop(&self) -> bool {
        self.kind.to_lowercase().contains("loop")
    }
}

/// The cues the library holds for a song (hot and memory), by slot. `sr` turns frames into milliseconds.
pub fn read(db: &Path, uid: [u8; 16], sr: u32) -> Vec<CueRow> {
    let Ok(c) = Connection::open_with_flags(db, OpenFlags::SQLITE_OPEN_READ_ONLY) else { return Vec::new() };
    let _ = c.busy_timeout(std::time::Duration::from_millis(200));
    let sql = "SELECT c.id, c.kind, c.slot, c.name, c.pos_frames, c.end_frames, c.colour_rgb, json_extract(c.extra, '$.pos_ms'), json_extract(c.extra, '$.len_ms') \
               FROM cue c JOIN record r ON r.id = c.record WHERE r.uid = ?1 AND (c.bank IS NULL OR c.bank IN ('hot', 'memory')) ORDER BY c.slot IS NULL, c.slot, c.pos_frames";
    let Ok(mut st) = c.prepare(sql) else { return Vec::new() };
    let rows = st.query_map([uid.to_vec()], |r| {
        let frames: Option<i64> = r.get(4)?;
        let end: Option<i64> = r.get(5)?;
        let x_pos: Option<f64> = r.get(7)?;
        let x_len: Option<f64> = r.get(8)?;
        let ms = |f: i64| f as f64 * 1000.0 / sr.max(1) as f64;
        let pos_ms = frames.map(ms).or(x_pos).unwrap_or(0.0);
        let end_ms = end.map(ms).or(x_len.map(|l| pos_ms + l));
        Ok(CueRow { id: r.get(0)?, kind: r.get(1)?, slot: r.get(2)?, name: r.get::<_, Option<String>>(3)?.unwrap_or_default(), pos_ms, end_ms, colour: r.get(6)? })
    });
    rows.map(|r| r.flatten().collect()).unwrap_or_default()
}

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

fn new_uid() -> [u8; 16] {
    use std::hash::{BuildHasher, Hasher};
    let mut out = [0u8; 16];
    for half in 0..2 {
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_i64(now_ms());
        h.write_u8(half);
        out[half as usize * 8..half as usize * 8 + 8].copy_from_slice(&h.finish().to_le_bytes());
    }
    out
}

/// One change to a song's cues.
pub enum Edit {
    /// a cue in `slot` (hot) or none (memory) at `pos_frames`, replacing the cue already in that slot
    Put { slot: Option<i64>, kind: String, name: String, pos_frames: i64, end_frames: Option<i64>, colour: Option<i64> },
    Move { id: i64, pos_frames: i64, end_frames: Option<i64> },
    Rename { id: i64, name: String },
    Kind { id: i64, kind: String },
    Colour { id: i64, colour: i64 },
    Delete { id: i64 },
}

/// Write one change in a single transaction.
pub fn write(h: &LibraryHandle, uid: [u8; 16], e: Edit) -> Result<(), String> {
    let mut e = Some(e);
    h.run_write(Role::Prep, move |b| {
        let Some(e) = e.take() else { return Ok(Progress::Done) };
        let rev = b.next_rev()?;
        let tx = b.tx();
        let t = now_ms();
        let rec: Option<i64> = tx.query_row("SELECT id FROM record WHERE uid = ?1", [uid.to_vec()], |r| r.get(0)).ok();
        let Some(rec) = rec else { return Ok(Progress::Done) };
        let _ = match e {
            Edit::Put { slot, kind, name, pos_frames, end_frames, colour } => {
                if let Some(s) = slot {
                    let _ = tx.execute("DELETE FROM cue WHERE record = ?1 AND slot = ?2 AND bank = 'hot'", params![rec, s]);
                }
                tx.execute(
                    "INSERT INTO cue(uid, record, kind, bank, slot, pos_frames, end_frames, name, colour_rgb, created_by, pending, extra, modified_at, rev) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 'user', 0, '{}', ?10, ?11)",
                    params![&new_uid()[..], rec, kind, if slot.is_some() { "hot" } else { "memory" }, slot, pos_frames, end_frames, name, colour, t, rev],
                )
            }
            Edit::Move { id, pos_frames, end_frames } => tx.execute("UPDATE cue SET pos_frames = ?2, end_frames = ?3, pending = 0, modified_at = ?4, rev = ?5 WHERE id = ?1 AND record = ?6", params![id, pos_frames, end_frames, t, rev, rec]),
            Edit::Rename { id, name } => tx.execute("UPDATE cue SET name = ?2, modified_at = ?3, rev = ?4 WHERE id = ?1 AND record = ?5", params![id, name.chars().take(80).collect::<String>(), t, rev, rec]),
            Edit::Kind { id, kind } => tx.execute("UPDATE cue SET kind = ?2, modified_at = ?3, rev = ?4 WHERE id = ?1 AND record = ?5", params![id, kind, t, rev, rec]),
            Edit::Colour { id, colour } => tx.execute("UPDATE cue SET colour_rgb = ?2, modified_at = ?3, rev = ?4 WHERE id = ?1 AND record = ?5", params![id, colour, t, rev, rec]),
            Edit::Delete { id } => tx.execute("DELETE FROM cue WHERE id = ?1 AND record = ?2", params![id, rec]),
        };
        Ok(Progress::Done)
    })
    .map(|_| ())
    .map_err(|e| e.plain)
}

/// The cue colours of the swatches (EDT-068), as 0xRRGGBB.
pub const SWATCHES: [i64; 6] = [0x4C9AFF, 0x5CC98A, 0xE3A24A, 0xB98CF5, 0xF28B82, 0xE8E9EB];

/// The "type" names the select offers (EDT-066) and the library's kind for each.
pub const TYPES: [(&str, &str); 6] = [("Cue", "cue"), ("Fade in", "fadein"), ("Fade out", "fadeout"), ("Load", "load"), ("Grid", "grid"), ("Loop", "loop")];

pub fn type_name(kind: &str) -> &'static str {
    let k = kind.to_lowercase();
    TYPES.iter().find(|(_, v)| *v == k || (k.contains("loop") && *v == "loop")).map(|(n, _)| *n).unwrap_or("Cue")
}

/// The slot a new cue goes into: the chosen slot, or the first empty one (None when all eight are full).
pub fn free_slot(cues: &[CueRow], chosen: Option<i64>) -> Option<i64> {
    chosen.or_else(|| (0..8).find(|s| !cues.iter().any(|c| c.slot == Some(*s))))
}

/// A tap tempo from the times (seconds) of successive taps: the mean gap of the last few; None with fewer than two taps.
pub fn tap_bpm(taps: &[f64]) -> Option<f64> {
    let t: Vec<f64> = taps.iter().rev().take(8).rev().copied().collect();
    if t.len() < 2 {
        return None;
    }
    let gap = (t[t.len() - 1] - t[0]) / (t.len() - 1) as f64;
    (gap > 0.0).then(|| (60.0 / gap * 100.0).round() / 100.0).filter(|b| (20.0..=400.0).contains(b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn taps_give_the_tempo_and_a_first_tap_gives_none() {
        assert_eq!(tap_bpm(&[1.0]), None);
        assert_eq!(tap_bpm(&[0.0, 0.5, 1.0, 1.5]), Some(120.0));
    }

    #[test]
    fn the_first_empty_slot_is_chosen_unless_one_is_given() {
        let c = |s| CueRow { id: s, kind: "cue".into(), slot: Some(s), name: String::new(), pos_ms: 0.0, end_ms: None, colour: None };
        assert_eq!(free_slot(&[c(0), c(1), c(3)], None), Some(2));
        assert_eq!(free_slot(&[c(0)], Some(5)), Some(5));
        assert_eq!(free_slot(&(0..8).map(c).collect::<Vec<_>>(), None), None);
    }

    #[test]
    fn a_cue_put_renamed_recoloured_moved_and_deleted_is_read_back() {
        use combine_library::api::ImportRecord;
        let dir = std::env::temp_dir().join(format!("crate-cue-edit-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut lib = crate::library::Library::open(&dir).unwrap();
        let run = lib.handle.begin_import(Role::Prep, "t", "synthetic").unwrap();
        let rec = ImportRecord { title: "A".into(), artist: "B".into(), path: dir.join("a.wav").display().to_string(), ..Default::default() };
        lib.handle.import_records(Role::Prep, run, vec![rec]).unwrap();
        let uid = lib.handle.find_by_path(&dir.join("a.wav").display().to_string()).unwrap().expect("in");
        let db = dir.join(crate::library::DB_NAME);
        write(&lib.handle, uid, Edit::Put { slot: Some(1), kind: "cue".into(), name: "Drop".into(), pos_frames: 48_000, end_frames: None, colour: None }).unwrap();
        let c = read(&db, uid, 48_000);
        assert_eq!(c.len(), 1);
        assert_eq!((c[0].slot, c[0].name.as_str(), c[0].pos_ms), (Some(1), "Drop", 1000.0));
        let id = c[0].id;
        write(&lib.handle, uid, Edit::Rename { id, name: "Big drop".into() }).unwrap();
        write(&lib.handle, uid, Edit::Colour { id, colour: SWATCHES[1] }).unwrap();
        write(&lib.handle, uid, Edit::Kind { id, kind: "fadeout".into() }).unwrap();
        write(&lib.handle, uid, Edit::Move { id, pos_frames: 96_000, end_frames: None }).unwrap();
        let c = read(&db, uid, 48_000);
        assert_eq!((c[0].name.as_str(), c[0].colour, c[0].kind.as_str(), c[0].pos_ms), ("Big drop", Some(SWATCHES[1]), "fadeout", 2000.0));
        // the same slot again replaces the cue in it
        write(&lib.handle, uid, Edit::Put { slot: Some(1), kind: "cue".into(), name: "New".into(), pos_frames: 1, end_frames: None, colour: None }).unwrap();
        assert_eq!(read(&db, uid, 48_000).len(), 1);
        write(&lib.handle, uid, Edit::Delete { id: read(&db, uid, 48_000)[0].id }).unwrap();
        assert!(read(&db, uid, 48_000).is_empty());
        lib.close();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
