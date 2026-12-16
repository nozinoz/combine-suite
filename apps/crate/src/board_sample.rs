//! Test renders only (`CRATE_SHOT_BOARD=1`): the Library board's sixteen sample songs (LIB-034..049), imported into an empty throwaway library with the
//! board's tempo, key, length, genre, stars, colour and state (Analysed, Unverified, File missing), and the board's playlist tree and device rows
//! (LIB-013..019). Never runs on a library that already has songs.
use combine_library::api::{Field, FieldEdit, FieldValue, ImportRecord};
use combine_library::{Progress, Role};

use crate::library::Library;

/// (bpm, key, length in seconds, genre, stars, colour index 1..7 (blue 5, green 4, amber 2, purple 6), state: 0 analysed, 1 unverified, 2 file missing)
const ROWS: [(f64, &str, f64, &str, i64, i64, u8); 16] = [
    (122.0, "8A", 401.0, "Deep house", 4, 5, 0),
    (124.0, "9A", 432.0, "Deep house", 5, 5, 0),
    (124.0, "8A", 365.0, "Deep house", 3, 2, 0),
    (125.0, "8B", 478.0, "Tech house", 4, 4, 0),
    (126.0, "10A", 382.0, "Deep house", 4, 5, 1),
    (126.0, "9A", 490.0, "Melodic", 3, 6, 0),
    (127.0, "7A", 408.0, "Melodic", 5, 6, 0),
    (120.0, "8A", 359.0, "Deep house", 2, 5, 2),
    (123.0, "8A", 450.0, "Deep house", 4, 5, 0),
    (128.0, "9B", 375.0, "Tech house", 3, 4, 0),
    (121.0, "7A", 425.0, "Deep house", 4, 5, 0),
    (125.0, "8A", 393.0, "Deep house", 3, 2, 0),
    (124.0, "9A", 524.0, "Melodic", 4, 6, 0),
    (122.0, "8A", 362.0, "Deep house", 3, 5, 1),
    (126.0, "10A", 439.0, "Tech house", 4, 4, 0),
    (127.0, "9A", 417.0, "Deep house", 5, 5, 0),
];

pub fn on() -> bool {
    std::env::var_os("CRATE_SHOT_BOARD").is_some()
}

pub fn make(lib: &Library) {
    let h = &lib.handle;
    let dir = lib.dir.join("board-sample");
    let _ = std::fs::create_dir_all(&dir);
    let Ok(run) = h.begin_import(Role::Prep, "board", "Traktor") else { return };
    let mut recs = Vec::new();
    for (i, (bpm, key, len, genre, stars, _, state)) in rows().iter().enumerate() {
        let n = i + 1;
        let p = dir.join(format!("{n:02}.mp3"));
        if *state != 2 {
            let _ = std::fs::write(&p, b"x");
        }
        recs.push(ImportRecord {
            title: format!("Sample track {n:02}"),
            artist: format!("Artist {n:02}"),
            genre: genre.to_string(),
            bpm: Some(*bpm),
            key: key.to_string(),
            rating: Some(*stars),
            length_s: Some(*len),
            path: p.display().to_string(),
            original_path: p.display().to_string(),
            facts: vec![("Title".to_string(), format!("Sample track {n:02}"))],
            // EDT-053: the board's plain Track info values on Sample track 03
            mix: if n == 3 { "Original mix".into() } else { String::new() },
            album: if n == 3 { "Sample album".into() } else { String::new() },
            label: if n == 3 { "Sample label".into() } else { String::new() },
            catalog_no: if n == 3 { "SMP-003".into() } else { String::new() },
            comment: if n == 3 { "vocal at 2:10".into() } else { String::new() },
            track_no: if n == 3 { Some(3) } else { None },
            year: if n == 3 { Some(2024) } else { None },
            // LIB-071: the board's "Added 10 Nov" on Sample track 03
            first_imported: if n == 3 { Some(1_794_312_000_000) } else { None },
            ..Default::default()
        });
    }
    if h.import_records(Role::Prep, run, recs).is_err() {
        return;
    }
    for (i, (_, _, _, _, _, colour, state)) in rows().iter().enumerate() {
        let path = dir.join(format!("{:02}.mp3", i + 1)).display().to_string();
        let Ok(Some(uid)) = h.find_by_path(&path) else { continue };
        let _ = h.edit_fields(Role::Prep, uid, None, vec![FieldEdit { field: Field::Colour, value: FieldValue::Int(*colour) }]);
        // LIB-070: Sample track 03 carries the board's four cue rows (Intro 0:00, First drop 1:04, Breakdown 3:12, Loop 16 beats 4:48)
        if i == 2 {
            for (name, v) in [("composer", ""), ("colour", "Amber"), ("grouping", "Warm-up"), ("tags", "vocal, groovy, sunset")] {
                if !v.is_empty() {
                    let _ = crate::extras::set(&lib.dir, &uid, name, v);
                }
            }
            let cues: [(i64, &str, &str, f64, Option<f64>); 4] = [(0, "cue", "Intro", 0.0, None), (1, "cue", "First drop", 64000.0, None), (2, "cue", "Breakdown", 192000.0, None), (3, "loop", "Loop 16 beats", 288000.0, Some(295742.0))];
            for (slot, kind, name, ms, end) in cues {
                let f = |m: f64| (m * 44.1).round() as i64;
                let _ = crate::cue_edit::write(h, uid, crate::cue_edit::Edit::Put { slot: Some(slot), kind: kind.into(), name: name.into(), pos_frames: f(ms), end_frames: end.map(f), colour: Some(crate::cue_edit::SWATCHES[slot as usize % 6]) });
            }
        }
        let state = *state;
        let mut done = false;
        let _ = h.run_write(Role::Prep, move |b| {
            if done {
                return Ok(Progress::Done);
            }
            done = true;
            let tx = b.tx();
            let _ = tx.execute("UPDATE record SET analyzed = ?2 WHERE uid = ?1", rusqlite::params![uid.to_vec(), (state != 2) as i64]);
            // LIB-071: "Source Traktor 3.11.1"
            let _ = tx.execute("UPDATE origin SET source_app = 'Traktor', source_version = '3.11.1' WHERE record = (SELECT id FROM record WHERE uid = ?1)", [uid.to_vec()]);
            if state == 1 {
                let _ = tx.execute("UPDATE record_path SET status = 'changed' WHERE record = (SELECT id FROM record WHERE uid = ?1)", [uid.to_vec()]);
            }
            Ok(Progress::Done)
        });
    }
}

/// LIB-015, 016: the board's Prep folder and smart playlist (the tree shows these instead of the library's own; the two gig lists under "Gigs" are drawn by the sidebar).
pub fn tree() -> Vec<combine_library::api::PlaylistNode> {
    use combine_library::api::{PlaylistKind, PlaylistNode};
    let n = |id: i64, parent: Option<i64>, name: &str, kind: PlaylistKind, items: u64, rule: Option<&str>, prep: bool| PlaylistNode { id, parent, name: name.into(), kind, is_prep: prep, rule: rule.map(|r| r.to_string()), items, position: id };
    vec![
        n(4, None, "Prep", PlaylistKind::Folder, 0, None, true),
        n(5, None, "Smart: 124-128, 4+ stars", PlaylistKind::Smart, 211, Some("bpm:124-128 stars:4+"), false),
    ]
}

type Row = (f64, &'static str, f64, &'static str, i64, i64, u8);

/// The base fixture follows the Library board (Main). The GigAdd board draws Sample track 12 at 124 and adds Sample track 18 (9B, 125, 5:48);
/// under CRATE_SHOT_ADDGIG only, those values replace the base (17 is not drawn there and is a plain filler row). Boards are never mixed.
fn rows() -> Vec<Row> {
    let on = |k: &str| std::env::var_os(k).is_some();
    rows_with_flags(
        on("CRATE_SHOT_ADDGIG"),
        on("CRATE_SHOT_PAGE_ORGANISE"),
        on("CRATE_SHOT_PAGE_GIGS") || on("CRATE_SHOT_GIGS"),
    )
}

fn rows_with_flags(addgig: bool, organise: bool, gigs: bool) -> Vec<Row> {
    let mut v: Vec<Row> = ROWS.to_vec();
    if addgig {
        v[11].0 = 124.0;
        v.push((126.0, "8A", 380.0, "Deep house", 3, 5, 0));
        v.push((125.0, "9B", 348.0, "Deep house", 3, 5, 0));
    }
    // Organise board: 11 = 122 7A, 12 = 125 9A, 16 = 127 9A
    if organise {
        v[10].0 = 122.0;
        v[11].1 = "9A";
        v[15].1 = "9A";
    }
    // GigPrep board: 02 = 123 9A, 11 = 122 8A, 16 = 127 8B (only when not on Organise)
    if gigs && !organise {
        v[1].0 = 123.0;
        v[10] = (122.0, "8A", v[10].2, v[10].3, v[10].4, v[10].5, v[10].6);
        v[15].1 = "8B";
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn org_031_row4_sample_track_16_keeps_9a_on_organise_and_8b_only_for_gigs() {
        assert_eq!(ROWS[15].1, "9A");
        assert_eq!(rows_with_flags(false, false, false)[15].1, "9A");
        assert_eq!(rows_with_flags(false, true, false)[15].1, "9A");
        assert_eq!(rows_with_flags(false, true, true)[15].1, "9A");
        assert_eq!(rows_with_flags(false, false, true)[15].1, "8B");
    }
}
