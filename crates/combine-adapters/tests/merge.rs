//! The apply step and per-run undo (write path, sub-slice 2): synthetic libraries in temp dirs, no
//! music file is opened.

use combine_adapters::anchors;
use combine_adapters::diff::{diff, Action, ImportDiff};
use combine_adapters::matcher::{plan, LibView};
use combine_adapters::merge::{apply, ApplyError, ApplyOptions};
use combine_adapters::rekordbox_xml::{self, Collection};
use combine_adapters::undo::undo;
use rusqlite::{params, types::ValueRef, Connection};
use std::cell::Cell;
use std::path::{Path, PathBuf};

fn tmp_dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join("combine-adapters-merge-tests").join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

struct Lib {
    conn: Connection,
    db: PathBuf,
    n: u64,
}

fn new_lib(name: &str) -> Lib {
    let db = tmp_dir(name).join("crate.db");
    let l = crate_schema::open(&db).unwrap();
    Lib { conn: l.conn, db, n: 0 }
}

impl Lib {
    fn rec(&mut self, path: &str, set: &str) -> i64 {
        self.n += 1;
        let mut u = [0u8; 16];
        u[..8].copy_from_slice(&self.n.to_le_bytes());
        self.conn.execute("INSERT INTO record(uid, created_at, modified_at, rev) VALUES (?1, 0, 0, 1)", params![&u[..]]).unwrap();
        let id = self.conn.last_insert_rowid();
        self.conn
            .execute("INSERT INTO record_path(record, rel_path, path_key, is_primary, modified_at, rev) VALUES (?1, ?2, lower(?2), 1, 0, 1)", params![id, path])
            .unwrap();
        if !set.is_empty() {
            self.conn.execute_batch(&format!("UPDATE record SET {set} WHERE id = {id}")).unwrap();
        }
        id
    }
    fn cue(&mut self, rec: i64, kind: &str, slot: Option<i64>, pos: i64, locked: bool) {
        self.n += 1;
        let mut u = [0u8; 16];
        u[..8].copy_from_slice(&(1000 + self.n).to_le_bytes());
        self.conn
            .execute(
                "INSERT INTO cue(uid, record, kind, bank, slot, pos_frames, locked, modified_at, rev) VALUES (?1, ?2, ?3, 'hot', ?4, ?5, ?6, 0, 1)",
                params![&u[..], rec, kind, slot, pos, locked as i64],
            )
            .unwrap();
    }
    fn grid(&mut self, rec: i64, bpm: f64, first: i64, locked: bool) {
        self.conn
            .execute("INSERT INTO grid(record, kind, bpm, first_frame, locked, modified_at, rev) VALUES (?1, 'constant', ?2, ?3, ?4, 0, 1)", params![rec, bpm, first, locked as i64])
            .unwrap();
    }
}

fn uri(p: &str) -> String {
    format!("file://localhost/{}", p.replace('\\', "/").replace(' ', "%20"))
}

fn wrap(tracks: &str, playlists: &str) -> String {
    format!("<DJ_PLAYLISTS><PRODUCT Name=\"rekordbox\" Version=\"7.2.20\"/><COLLECTION Entries=\"9\">{tracks}</COLLECTION><PLAYLISTS><NODE Type=\"0\" Name=\"ROOT\" Count=\"1\">{playlists}</NODE></PLAYLISTS></DJ_PLAYLISTS>")
}

fn run(l: &Lib, xml: &str) -> (Collection, ImportDiff) {
    let col = rekordbox_xml::read(xml.as_bytes()).unwrap();
    let view = LibView::from_conn(&l.conn).unwrap();
    let p = plan(&col, &view);
    let d = diff(&col, &p, &l.db).unwrap();
    (col, d)
}

/// All rows of the given tables as sorted text, without the columns that change with every write
/// (times and the change counter).
fn dump(c: &Connection, tables: &[&str]) -> String {
    let skip = ["modified_at", "rev", "added_at", "first_seen", "started", "finished"];
    let mut out = String::new();
    for t in tables {
        let mut st = c.prepare(&format!("SELECT * FROM {t}")).unwrap();
        let names: Vec<String> = st.column_names().iter().map(|s| s.to_string()).collect();
        let mut rows: Vec<String> = Vec::new();
        let mut q = st.query([]).unwrap();
        while let Some(r) = q.next().unwrap() {
            let mut line = String::new();
            for (i, n) in names.iter().enumerate() {
                if skip.contains(&n.as_str()) {
                    continue;
                }
                let v = match r.get_ref(i).unwrap() {
                    ValueRef::Null => "NULL".to_string(),
                    ValueRef::Integer(x) => x.to_string(),
                    ValueRef::Real(x) => format!("{x}"),
                    ValueRef::Text(x) => String::from_utf8_lossy(x).to_string(),
                    ValueRef::Blob(x) => format!("blob:{}", crate_schema::hex(x)),
                };
                line.push_str(&format!("{n}={v}|"));
            }
            rows.push(line);
        }
        rows.sort();
        out.push_str(&format!("== {t} ({})\n{}\n", rows.len(), rows.join("\n")));
    }
    out
}

const DATA: [&str; 6] = ["record", "cue", "grid", "playlist", "playlist_item", "origin"];
const ALL: [&str; 10] = ["record", "cue", "grid", "playlist", "playlist_item", "origin", "import_run", "import_undo_row", "blob", "library_meta"];

fn ok_backup(calls: &Cell<u32>) -> impl FnMut() -> Result<String, String> + '_ {
    move || {
        calls.set(calls.get() + 1);
        Ok("test-backup".to_string())
    }
}

/// A library with three records and an import that exercises every rule.
fn scenario(name: &str) -> (Lib, String) {
    let mut l = new_lib(name);
    let a = l.rec("D:\\Music\\a.mp3", "sample_rate=44100, title='Old', genre='House', edited_fields='[\"label\"]', label='Mine'");
    let _b = l.rec("D:\\Music\\b.mp3", "sample_rate=44100");
    let c = l.rec("D:\\Music\\c.mp3", "sample_rate=44100");
    let p = |s: f64| (s * 44100.0).round() as i64;
    l.cue(a, "hot", Some(2), p(35.899) + 20_000, true); // locked, differs: never touched
    l.grid(c, 120.0, 1102, true); // locked, differs: never touched
    let t1 = format!(
        "<TRACK TrackID=\"1\" Name=\"New\" Artist=\"Art\" Genre=\"House\" Label=\"Theirs\" Rating=\"204\" Kind=\"MP3 File\" Location=\"{}\">\
         <TEMPO Inizio=\"0.025\" Bpm=\"128.00\" Metro=\"4/4\" Battito=\"1\"/>\
         <POSITION_MARK Name=\"\" Type=\"0\" Start=\"14.520\" Num=\"0\" Red=\"255\" Green=\"55\" Blue=\"111\"/>\
         <POSITION_MARK Name=\"\" Type=\"0\" Start=\"23.485\" Num=\"1\" Red=\"1\" Green=\"2\" Blue=\"3\"/>\
         <POSITION_MARK Name=\"\" Type=\"0\" Start=\"35.899\" Num=\"2\" Red=\"1\" Green=\"2\" Blue=\"3\"/>\
         <POSITION_MARK Name=\"\" Type=\"0\" Start=\"5.000\" Num=\"-1\"/></TRACK>",
        uri("D:\\Music\\a.mp3")
    );
    let t2 = format!(
        "<TRACK TrackID=\"2\" Location=\"{}\"><TEMPO Inizio=\"0.025\" Bpm=\"128.00\" Metro=\"4/4\" Battito=\"1\"/><TEMPO Inizio=\"30.000\" Bpm=\"130.00\" Metro=\"4/4\" Battito=\"1\"/>\
         <POSITION_MARK Name=\"loop\" Type=\"4\" Start=\"29.003\" End=\"31.761\" Num=\"-1\" Red=\"255\" Green=\"140\" Blue=\"0\"/></TRACK>",
        uri("D:\\Music\\b.mp3")
    );
    let t3 = format!("<TRACK TrackID=\"3\" Location=\"{}\"><TEMPO Inizio=\"0.025\" Bpm=\"128.00\" Metro=\"4/4\" Battito=\"1\"/></TRACK>", uri("D:\\Music\\c.mp3"));
    let pls = "<NODE Name=\"F\" Type=\"0\" Count=\"1\"><NODE Name=\"L\" Type=\"1\" KeyType=\"0\" Entries=\"3\"><TRACK Key=\"1\"/><TRACK Key=\"2\"/><TRACK Key=\"3\"/></NODE></NODE>";
    (l, wrap(&format!("{t1}{t2}{t3}"), pls))
}

#[test]
fn a_stale_library_rev_is_refused_and_nothing_is_written() {
    let (mut l, xml) = scenario("stale");
    let (col, d) = run(&l, &xml);
    crate_schema::next_rev(&l.conn).unwrap(); // somebody wrote after the diff was made
    let before = dump(&l.conn, &ALL);
    let calls = Cell::new(0);
    let r = apply(&mut l.conn, &col, &d, &mut ok_backup(&calls), &ApplyOptions::default());
    assert!(matches!(r, Err(ApplyError::Stale { .. })), "{r:?}");
    assert_eq!(calls.get(), 0, "no backup is made for a refused run");
    assert_eq!(dump(&l.conn, &ALL), before);
}

#[test]
fn a_failing_backup_stops_everything_and_writes_nothing() {
    let (mut l, xml) = scenario("nobackup");
    let (col, d) = run(&l, &xml);
    let before = dump(&l.conn, &ALL);
    let r = apply(&mut l.conn, &col, &d, &mut || Err("disk full".to_string()), &ApplyOptions::default());
    assert_eq!(r.unwrap_err(), ApplyError::BackupFailed("disk full".to_string()));
    assert_eq!(dump(&l.conn, &ALL), before, "not even an import_run row");
}

#[test]
fn performance_or_dj_power_mode_refuses() {
    let (mut l, xml) = scenario("refuse");
    let (col, d) = run(&l, &xml);
    let before = dump(&l.conn, &ALL);
    let calls = Cell::new(0);
    let opts = ApplyOptions { refuse_reason: Some("performance mode is on".into()), ..Default::default() };
    let r = apply(&mut l.conn, &col, &d, &mut ok_backup(&calls), &opts);
    assert_eq!(r.unwrap_err(), ApplyError::Refused("performance mode is on".to_string()));
    assert_eq!(calls.get(), 0);
    assert_eq!(dump(&l.conn, &ALL), before);
}

#[test]
fn apply_writes_exactly_what_the_diff_showed() {
    let (mut l, xml) = scenario("exact");
    let (col, d) = run(&l, &xml);
    let fills: usize = d.tracks.iter().map(|t| t.fields.iter().filter(|f| f.action == Action::Fill).count()).sum();
    let cue_adds: usize = d.tracks.iter().map(|t| t.cues.iter().filter(|c| c.action == Action::Add).count()).sum();
    let grid_adds: usize = d.tracks.iter().filter(|t| t.grid.as_ref().map(|g| g.action) == Some(Action::Add)).count();
    let items: usize = d.playlists.iter().map(|p| p.items.len()).sum();
    let cues_before: i64 = l.conn.query_row("SELECT count(*) FROM cue", [], |r| r.get(0)).unwrap();
    let calls = Cell::new(0);
    let rep = apply(&mut l.conn, &col, &d, &mut ok_backup(&calls), &ApplyOptions::default()).unwrap();
    assert_eq!(calls.get(), 1, "one backup before the first write");
    assert_eq!((rep.fields, rep.cues, rep.grids, rep.items, rep.playlists), (fills, cue_adds, grid_adds, items, 2));
    let cues_after: i64 = l.conn.query_row("SELECT count(*) FROM cue", [], |r| r.get(0)).unwrap();
    assert_eq!(cues_after - cues_before, cue_adds as i64);
    // the values are the ones the diff listed
    let (artist, rating, genre): (String, i64, String) = l.conn.query_row("SELECT artist, rating, genre FROM record WHERE rowid = 1", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap();
    assert_eq!((artist.as_str(), rating, genre.as_str()), ("Art", 4, "House"));
    // diffing again: nothing is left to write
    let (_, d2) = run(&l, &xml);
    assert_eq!(d2.tracks.iter().map(|t| t.fields.iter().filter(|f| f.action.writes()).count() + t.cues.iter().filter(|c| c.action.writes()).count()).sum::<usize>(), 0);
    assert!(d2.playlists.iter().all(|p| p.items.is_empty() && p.exists));
    // the run is recorded and finished, with its undo rows in the library (no undo blob)
    let (finished, state, rows): (Option<i64>, String, i64) = l.conn.query_row("SELECT finished, undo_state, (SELECT count(*) FROM import_undo_row WHERE run = import_run.id) FROM import_run", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap();
    assert!(finished.is_some() && state == "available");
    assert_eq!(rows as usize, rep.fields + rep.cues + rep.grids + rep.playlists + rep.items, "one undo row per change");
}

#[test]
fn conflicts_stay_ours_and_are_listed_and_protected_values_are_never_touched() {
    let (mut l, xml) = scenario("protect");
    let (col, d) = run(&l, &xml);
    let calls = Cell::new(0);
    let rep = apply(&mut l.conn, &col, &d, &mut ok_backup(&calls), &ApplyOptions::default()).unwrap();
    let title: String = l.conn.query_row("SELECT title FROM record WHERE rowid = 1", [], |r| r.get(0)).unwrap();
    assert_eq!(title, "Old", "both had a value: ours stays");
    assert!(rep.conflicts.iter().any(|c| c.contains("title") && c.contains("New")), "theirs is listed: {:?}", rep.conflicts);
    let label: String = l.conn.query_row("SELECT label FROM record WHERE rowid = 1", [], |r| r.get(0)).unwrap();
    assert_eq!(label, "Mine", "an edited field is never touched");
    assert!(rep.conflicts.iter().any(|c| c.contains("label") && c.contains("SkipEdited")));
    let pos: i64 = l.conn.query_row("SELECT pos_frames FROM cue WHERE kind='hot' AND slot=2", [], |r| r.get(0)).unwrap();
    assert_eq!(pos, (35.899f64 * 44100.0).round() as i64 + 20_000, "a locked cue is never touched");
    assert!(rep.conflicts.iter().any(|c| c.contains("SkipLocked")));
    let (bpm, first): (f64, i64) = l.conn.query_row("SELECT bpm, first_frame FROM grid WHERE record = 3", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
    assert_eq!((bpm, first), (120.0, 1102), "a locked grid is never touched");
}

#[test]
fn every_write_has_an_origin_row() {
    let (mut l, xml) = scenario("origin");
    let (col, d) = run(&l, &xml);
    let calls = Cell::new(0);
    let rep = apply(&mut l.conn, &col, &d, &mut ok_backup(&calls), &ApplyOptions::default()).unwrap();
    let run_id = rep.import_run.unwrap();
    let n = |like: &str| -> usize { l.conn.query_row("SELECT count(*) FROM origin WHERE import_run = ?1 AND target LIKE ?2", params![run_id, like], |r| r.get::<_, i64>(0)).unwrap() as usize };
    assert_eq!(n("field:%"), rep.fields);
    assert_eq!(n("cue:%"), rep.cues);
    assert_eq!(n("grid"), rep.grids);
    assert_eq!(n("playlist_item:%"), rep.items);
    let total: i64 = l.conn.query_row("SELECT count(*) FROM origin", [], |r| r.get(0)).unwrap();
    assert_eq!(total as usize, rep.fields + rep.cues + rep.grids + rep.items);
    // the origin says where it came from
    let (app, ver, unit, mp3): (String, String, Option<String>, Option<String>) = l
        .conn
        .query_row("SELECT source_app, source_version, source_unit, mp3_profile FROM origin WHERE target LIKE 'cue:%' AND mp3_profile IS NOT NULL LIMIT 1", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
        .unwrap();
    assert_eq!((app.as_str(), ver.as_str(), unit.as_deref(), mp3.as_deref()), ("rekordbox-xml", "7.2.20", Some("seconds"), Some("unverified")));
}

#[test]
fn a_second_run_changes_no_table_at_all() {
    let (mut l, xml) = scenario("idem");
    let (col, d) = run(&l, &xml);
    let calls = Cell::new(0);
    apply(&mut l.conn, &col, &d, &mut ok_backup(&calls), &ApplyOptions::default()).unwrap();
    let after_first = dump(&l.conn, &ALL);
    let blobs_before: i64 = l.conn.query_row("SELECT count(*) FROM blob_content", [], |r| r.get(0)).unwrap();
    let (col2, d2) = run(&l, &xml);
    let r = apply(&mut l.conn, &col2, &d2, &mut ok_backup(&calls), &ApplyOptions::default()).unwrap();
    assert!(r.nothing_to_do);
    assert_eq!(calls.get(), 1, "no second backup: there was nothing to write");
    assert_eq!(dump(&l.conn, &ALL), after_first, "every table, including the ledger and the change counter");
    assert_eq!(l.conn.query_row("SELECT count(*) FROM blob_content", [], |r| r.get::<_, i64>(0)).unwrap(), blobs_before);
    // conflicts are still reported on a run with nothing to do
    assert!(!r.conflicts.is_empty());
}

#[test]
fn undo_restores_the_library_exactly_and_is_idempotent() {
    let (mut l, xml) = scenario("undo");
    let before = dump(&l.conn, &DATA);
    let (col, d) = run(&l, &xml);
    let calls = Cell::new(0);
    let rep = apply(&mut l.conn, &col, &d, &mut ok_backup(&calls), &ApplyOptions::default()).unwrap();
    assert_ne!(dump(&l.conn, &DATA), before);
    let u = undo(&mut l.conn, rep.import_run.unwrap()).unwrap();
    assert!(u.skipped.is_empty(), "{:?}", u.skipped);
    assert_eq!(u.restored, rep.fields + rep.cues + rep.grids + rep.items + rep.playlists);
    assert_eq!(dump(&l.conn, &DATA), before, "records, cues, grids, playlists, items and origins are back");
    let again = undo(&mut l.conn, rep.import_run.unwrap()).unwrap();
    assert!(again.already_undone && again.restored == 0);
    assert_eq!(dump(&l.conn, &DATA), before);
}

#[test]
fn undo_skips_and_lists_what_the_user_changed_after_the_import() {
    let (mut l, xml) = scenario("undoedit");
    let (col, d) = run(&l, &xml);
    let calls = Cell::new(0);
    let rep = apply(&mut l.conn, &col, &d, &mut ok_backup(&calls), &ApplyOptions::default()).unwrap();
    // after the import the user edits the filled artist, moves an imported cue, and adds a track
    // of their own to the imported list
    l.conn.execute("UPDATE record SET artist = 'My own' WHERE rowid = 1", []).unwrap();
    l.conn.execute("UPDATE cue SET pos_frames = pos_frames + 5000 WHERE kind = 'hot' AND slot = 0", []).unwrap();
    let list: i64 = l.conn.query_row("SELECT id FROM playlist WHERE name = 'L'", [], |r| r.get(0)).unwrap();
    l.conn.execute("INSERT INTO playlist_item(playlist, position, record, added_at, rev) VALUES (?1, 999999, 1, 0, 1)", [list]).unwrap();
    let u = undo(&mut l.conn, rep.import_run.unwrap()).unwrap();
    assert!(u.restored > 0);
    let text = u.skipped.join("\n");
    assert!(text.contains("artist"), "{text}");
    assert!(text.contains("cue"), "{text}");
    let artist: String = l.conn.query_row("SELECT artist FROM record WHERE rowid = 1", [], |r| r.get(0)).unwrap();
    assert_eq!(artist, "My own");
    let moved: i64 = l.conn.query_row("SELECT count(*) FROM cue WHERE kind = 'hot' AND slot = 0", [], |r| r.get(0)).unwrap();
    assert_eq!(moved, 1, "the edited cue stays");
    // the other imported things are gone
    let rating: i64 = l.conn.query_row("SELECT rating FROM record WHERE rowid = 1", [], |r| r.get(0)).unwrap();
    assert_eq!(rating, 0);
    let kept: i64 = l.conn.query_row("SELECT count(*) FROM playlist WHERE name = 'L'", [], |r| r.get(0)).unwrap();
    assert_eq!(kept, 1, "a list that now holds the user's own item is kept");
    assert!(text.contains("playlist"), "{text}");
}

#[test]
fn restoring_the_backup_returns_the_library_to_before_the_import() {
    let (mut l, xml) = scenario("restore");
    let (col, d) = run(&l, &xml);
    let before = dump(&l.conn, &ALL);
    let db = l.db.clone();
    let rep = apply(&mut l.conn, &col, &d, &mut || crate_schema::backup(&db, "pre-import").map(|p| p.display().to_string()), &ApplyOptions::default()).unwrap();
    let backup = PathBuf::from(rep.backup.clone().unwrap());
    assert!(backup.exists());
    assert_ne!(dump(&l.conn, &ALL), before);
    drop(l);
    crate_schema::restore(&db, &backup).unwrap();
    let c = Connection::open(&db).unwrap();
    assert_eq!(dump(&c, &ALL), before);
}

#[test]
fn a_memory_cue_within_5_ms_is_the_same_cue_and_one_further_away_is_added() {
    let mut l = new_lib("memory");
    l.rec("D:\\Music\\m.mp3", "sample_rate=44100");
    let xml = |s: &str| wrap(&format!("<TRACK TrackID=\"1\" Location=\"{}\"><POSITION_MARK Name=\"\" Type=\"0\" Start=\"{s}\" Num=\"-1\"/></TRACK>", uri("D:\\Music\\m.mp3")), "");
    let calls = Cell::new(0);
    let go = |l: &mut Lib, x: &str| {
        let (col, d) = run(l, x);
        apply(&mut l.conn, &col, &d, &mut ok_backup(&calls), &ApplyOptions::default()).unwrap()
    };
    assert_eq!(go(&mut l, &xml("5.000")).cues, 1);
    let kinds = |l: &Lib| -> (i64, String, Option<i64>) {
        l.conn.query_row("SELECT count(*), min(bank), min(slot) FROM cue WHERE kind = 'cue'", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap()
    };
    assert_eq!(kinds(&l), (1, "memory".to_string(), None), "kind cue, bank memory, slot NULL");
    let r = go(&mut l, &xml("5.002"));
    assert!(r.nothing_to_do, "2 ms away: the same memory cue");
    assert_eq!(kinds(&l).0, 1);
    assert_eq!(go(&mut l, &xml("5.050")).cues, 1, "50 ms away: another memory cue");
    assert_eq!(kinds(&l).0, 2);
}

#[test]
fn a_variable_grid_is_written_with_its_anchors_blob() {
    let (mut l, xml) = scenario("anchors");
    let (col, d) = run(&l, &xml);
    let calls = Cell::new(0);
    apply(&mut l.conn, &col, &d, &mut ok_backup(&calls), &ApplyOptions::default()).unwrap();
    let (kind, n, hash, first): (String, i64, Vec<u8>, i64) = l
        .conn
        .query_row("SELECT kind, anchor_count, anchors, first_frame FROM grid WHERE record = 2", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
        .unwrap();
    assert_eq!((kind.as_str(), n), ("variable", 2));
    let bytes = crate_schema::get_blob_content(&l.conn, &hash).unwrap().expect("the anchors are in the library");
    let a = anchors::decode(&bytes).unwrap();
    let f = |s: f64| (s * 44100.0).round() as i64;
    assert_eq!(a, vec![anchors::Anchor { frame: f(0.025), bpm: 128.0 }, anchors::Anchor { frame: f(30.0), bpm: 130.0 }]);
    assert_eq!(first, f(0.025));
    let (bk,): (String,) = l.conn.query_row("SELECT kind FROM blob WHERE hash = ?1", [&hash[..]], |r| Ok((r.get(0)?,))).unwrap();
    assert_eq!(bk, "grid_anchors");
    // the raw tempo list is kept as its own blob kind
    let raw: i64 = l.conn.query_row("SELECT count(*) FROM blob WHERE kind = 'raw_import'", [], |r| r.get(0)).unwrap();
    assert!(raw >= 1);
    let raw_ref: Option<Vec<u8>> = l.conn.query_row("SELECT raw FROM origin WHERE target = 'grid' AND record = 2", [], |r| r.get(0)).unwrap();
    assert!(raw_ref.is_some());
}

/// The window export end to end: apply, run again (nothing), undo (back to before).
#[test]
fn the_window_export_applies_runs_again_to_nothing_and_undoes() {
    let Ok(p) = std::env::var("COMBINE_RBXML_WINDOW") else {
        eprintln!("skipped: COMBINE_RBXML_WINDOW not set");
        return;
    };
    let col0 = rekordbox_xml::read_file(Path::new(&p)).unwrap();
    let mut l = new_lib("window");
    for t in &col0.tracks {
        l.rec(t.location.as_deref().unwrap(), "sample_rate=44100");
    }
    let before = dump(&l.conn, &DATA);
    let xml = std::fs::read_to_string(&p).unwrap();
    let (col, d) = run(&l, &xml);
    let calls = Cell::new(0);
    let rep = apply(&mut l.conn, &col, &d, &mut ok_backup(&calls), &ApplyOptions::default()).unwrap();
    eprintln!("applied: fields {} cues {} grids {} playlists {} items {}; conflicts {}; warnings {:?}", rep.fields, rep.cues, rep.grids, rep.playlists, rep.items, rep.conflicts.len(), rep.warnings);
    assert_eq!((rep.cues, rep.playlists, rep.items), (40, 3, 29));
    let grids: i64 = l.conn.query_row("SELECT count(*) FROM grid", [], |r| r.get(0)).unwrap();
    let variable: i64 = l.conn.query_row("SELECT count(*) FROM grid WHERE kind = 'variable'", [], |r| r.get(0)).unwrap();
    assert_eq!((grids, variable), (266, 62));
    let (col2, d2) = run(&l, &xml);
    assert!(apply(&mut l.conn, &col2, &d2, &mut ok_backup(&calls), &ApplyOptions::default()).unwrap().nothing_to_do);
    let u = undo(&mut l.conn, rep.import_run.unwrap()).unwrap();
    assert!(u.skipped.is_empty(), "{:?}", u.skipped);
    assert_eq!(dump(&l.conn, &DATA), before);
}

#[test]
fn a_colour_only_edit_of_an_imported_cue_is_kept_and_listed() {
    let (mut l, xml) = scenario("undocolour");
    let (col, d) = run(&l, &xml);
    let calls = Cell::new(0);
    let rep = apply(&mut l.conn, &col, &d, &mut ok_backup(&calls), &ApplyOptions::default()).unwrap();
    // the user recolours an imported cue: position and name are untouched, but a later edit bumps rev
    let rev: i64 = l.conn.query_row("SELECT max(rev) + 1 FROM cue", [], |r| r.get(0)).unwrap();
    let n = l.conn.execute("UPDATE cue SET colour_rgb = 123456, rev = ?1 WHERE kind = 'hot' AND slot = 0 AND created_by = 'import:rekordbox'", [rev]).unwrap();
    assert_eq!(n, 1);
    let u = undo(&mut l.conn, rep.import_run.unwrap()).unwrap();
    assert!(u.skipped.iter().any(|s| s.contains("cue")), "listed: {:?}", u.skipped);
    let kept: i64 = l.conn.query_row("SELECT count(*) FROM cue WHERE kind = 'hot' AND slot = 0 AND colour_rgb = 123456", [], |r| r.get(0)).unwrap();
    assert_eq!(kept, 1, "the recoloured cue stays");
}

#[test]
fn only_the_last_five_runs_keep_undo_and_an_expired_run_says_so() {
    let (mut l, xml) = scenario("undoexpire");
    let (col, d) = run(&l, &xml);
    let calls = Cell::new(0);
    let rep = apply(&mut l.conn, &col, &d, &mut ok_backup(&calls), &ApplyOptions::default()).unwrap();
    let first = rep.import_run.unwrap();
    let rows_of = |l: &Lib, id: i64| -> i64 { l.conn.query_row("SELECT count(*) FROM import_undo_row WHERE run = ?1", [id], |r| r.get(0)).unwrap() };
    assert!(rows_of(&l, first) > 0);
    // five later finished runs (as if five more imports followed), then the retention the apply runs at its end
    for n in 2..=6 {
        l.conn
            .execute("INSERT INTO import_run(uid, source_app, started, finished, rev, undo_state) VALUES (?1, 'rekordbox-xml', ?2, ?2, 0, 'available')", params![&crate_schema::new_uid()[..], crate_schema::now_ms() + n * 1000])
            .unwrap();
    }
    let tx = l.conn.transaction().unwrap();
    assert_eq!(crate_schema::expire_old_undo(&tx, crate_schema::UNDO_RUNS_KEPT).unwrap(), 1);
    tx.commit().unwrap();
    assert_eq!(rows_of(&l, first), 0, "the oldest run's rows are gone");
    let e = undo(&mut l.conn, first).unwrap_err();
    assert!(e.contains("dropped"), "{e}");
    let st: String = l.conn.query_row("SELECT undo_state FROM import_run WHERE id = ?1", [first], |r| r.get(0)).unwrap();
    assert_eq!(st, "expired");
}
