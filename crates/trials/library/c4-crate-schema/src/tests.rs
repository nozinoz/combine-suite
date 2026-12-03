use super::*;

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join("crate-schema-tests").join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d.join("crate.db")
}

/// A record with a path, cues, a grid, analysis, a section, a playlist entry, a tag and a play.
fn add_song(c: &Connection, title: &str, bpm: f64) -> i64 {
    let rev = next_rev(c).unwrap();
    let t = now_ms();
    c.execute(
        "INSERT INTO record(uid, title, artist, genre, bpm, key_index, created_at, modified_at, rev, first_imported, duration_frames, sample_rate) VALUES (?1, ?2, 'Artist', 'House', ?3, 8, ?4, ?4, ?5, ?4, 13230000, 44100)",
        params![&new_uid()[..], title, bpm, t, rev],
    )
    .unwrap();
    let id = c.last_insert_rowid();
    c.execute("INSERT INTO record_path(record, rel_path, path_key, is_primary, modified_at, rev) VALUES (?1, ?2, lower(?2), 1, ?3, ?4)", params![id, format!("Music\\{title}.mp3"), t, rev]).unwrap();
    for (k, slot) in [("hot", 0), ("hot", 1), ("load", -1)] {
        c.execute("INSERT INTO cue(uid, record, kind, bank, slot, pos_frames, name, modified_at, rev) VALUES (?1, ?2, ?3, 'hot', ?4, 44100, 'n', ?5, ?6)", params![&new_uid()[..], id, k, slot, t, rev]).unwrap();
    }
    c.execute("INSERT INTO grid(record, kind, bpm, anchor_count, first_frame, modified_at, rev) VALUES (?1, 'constant', ?2, 1, 1234, ?3, ?4)", params![id, bpm, t, rev]).unwrap();
    c.execute("INSERT INTO analysis(record, kind, algorithm, result, made_at, rev) VALUES (?1, 'tempo', 'hv2-0.1', '{\"bpm\":124}', ?2, ?3)", params![id, t, rev]).unwrap();
    c.execute("INSERT INTO section(record, owner, section_version, schema_id, payload, modified_at, rev) VALUES (?1, 'trellis', 1, 'trellis/1', '{\"lanes\":[]}', ?2, ?3)", params![id, t, rev]).unwrap();
    let pl: i64 = match c.query_row("SELECT id FROM playlist WHERE name = 'Saturday'", [], |r| r.get(0)).optional().unwrap() {
        Some(p) => p,
        None => {
            c.execute("INSERT INTO playlist(uid, name, kind, modified_at, rev) VALUES (?1, 'Saturday', 'list', ?2, ?3)", params![&new_uid()[..], t, rev]).unwrap();
            c.last_insert_rowid()
        }
    };
    c.execute("INSERT INTO playlist_item(playlist, position, record, added_at, rev) VALUES (?1, ?2 * 1024, ?2, ?3, ?4)", params![pl, id, t, rev]).unwrap();
    c.execute("INSERT INTO play(uid, record, played_at, deck, rev) VALUES (?1, ?2, ?3, 'A', ?4)", params![&new_uid()[..], id, t, rev]).unwrap();
    id
}

// ---- test migrations: an additive step, then a data step in batches ------------------------

const V2_SQL: &str = "ALTER TABLE record ADD COLUMN energy REAL; CREATE TABLE note (id INTEGER PRIMARY KEY, record INTEGER NOT NULL REFERENCES record(id) ON DELETE CASCADE, text TEXT NOT NULL, rev INTEGER NOT NULL);";

fn v3_rows(c: &Connection) -> rusqlite::Result<i64> {
    c.query_row("SELECT count(*) FROM record WHERE energy IS NULL", [], |r| r.get(0))
}
fn v3_batch(tx: &Transaction, after: i64, limit: usize) -> rusqlite::Result<Option<i64>> {
    let ids: Vec<i64> = tx.prepare("SELECT id FROM record WHERE id > ?1 ORDER BY id LIMIT ?2")?.query_map(params![after, limit as i64], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    let Some(&last) = ids.last() else { return Ok(None) };
    tx.execute("UPDATE record SET energy = round(bpm / 20.0) WHERE id > ?1 AND id <= ?2", params![after, last])?;
    Ok(Some(last))
}
fn v3_check(c: &Connection) -> Result<(), String> {
    let missing: i64 = c.query_row("SELECT count(*) FROM record WHERE energy IS NULL", [], |r| r.get(0)).map_err(|e| e.to_string())?;
    if missing > 0 { Err(format!("{missing} records without energy")) } else { Ok(()) }
}
fn v3_bad_check(_: &Connection) -> Result<(), String> {
    Err("a sample record read back differently".into())
}

fn migs_v3(check: CheckFn) -> Vec<Migration> {
    let mut m = v1_only();
    m.push(Migration { to: 2, name: "energy column and notes", step: Step::Sql(V2_SQL), changes_rows: &[], writer_min: None, reader_min: None });
    m.push(Migration { to: 3, name: "energy from tempo", step: Step::Data { rows: v3_rows, batch: v3_batch, check: Some(check) }, changes_rows: &[], writer_min: Some(3), reader_min: None });
    m
}
/// The migrations of a build that knows only schema 1 (the tests below add their own steps on top).
fn v1_only() -> Vec<Migration> {
    migrations().into_iter().take(1).collect()
}
/// A library created by a build that knows only schema 1 (the migration tests start from one).
fn open_v1(db: &Path) -> Library {
    open_with(db, build(1), &v1_only(), &MigrateOpts::default()).unwrap()
}
fn build(n: u32) -> Build {
    Build { schema: n, id: "test" }
}

#[test]
fn a_new_library_has_schema_1_the_settings_and_its_meta() {
    let db = tmp("new");
    let lib = open(&db).unwrap();
    let c = &lib.conn;
    assert_eq!(lib.schema, 6);
    assert_eq!(lib.access, Access::ReadWrite);
    let q = |p: &str| -> String { c.query_row(&format!("PRAGMA {p}"), [], |r| r.get::<_, rusqlite::types::Value>(0)).map(|v| format!("{v:?}")).unwrap() };
    assert_eq!(q("journal_mode"), "Text(\"wal\")");
    assert_eq!(q("synchronous"), "Integer(1)", "NORMAL");
    assert_eq!(q("foreign_keys"), "Integer(1)");
    assert_eq!(q("wal_autocheckpoint"), "Integer(1000)");
    assert_eq!(q("journal_size_limit"), format!("Integer({})", 64i64 << 20));
    assert_eq!(q("application_id"), format!("Integer({APPLICATION_ID})"));
    assert_eq!(q("user_version"), "Integer(6)");
    for (k, v) in [("schema", "6"), ("standard", STANDARD), ("writer_min", "3"), ("reader_min", "1"), ("kind", "library")] {
        assert_eq!(meta_get(c, k).unwrap().as_deref(), Some(v), "{k}");
    }
    assert_eq!(meta_get(c, "library_id").unwrap().map(|s| s.len()), Some(32));
    let tables = table_counts(c).unwrap();
    for t in ["record", "record_path", "root", "identity_history", "analysis", "stem_cache", "cue", "flip", "grid", "section", "section_registry", "section_history", "origin", "import_run", "play", "gig", "playlist", "playlist_item", "tag_group", "tag", "record_tag", "recording_info", "recording_track", "sound_info", "clip", "blob", "blob_content", "library_meta", "migration_log", "migration_state"] {
        assert!(tables.contains_key(t), "table {t}");
    }
    assert_eq!(tables["migration_log"], 1, "the creation is journaled");
    drop(lib);
    // opening again runs nothing
    let lib = open(&db).unwrap();
    assert!(lib.migrated.is_empty());
}

#[test]
fn the_schema_holds_a_song_and_its_parts_and_deleting_it_cascades() {
    let db = tmp("smoke");
    let lib = open(&db).unwrap();
    let c = &lib.conn;
    let id = add_song(c, "Call It A Night", 124.0);
    add_song(c, "Lionel's Jam", 124.0);
    let n = |t: &str| -> i64 { c.query_row(&format!("SELECT count(*) FROM {t}"), [], |r| r.get(0)).unwrap() };
    assert_eq!((n("record"), n("cue"), n("playlist_item"), n("play")), (2, 6, 2, 2));
    // search through the trigram index
    let hit: i64 = c.query_row("SELECT count(*) FROM record_fts WHERE record_fts MATCH '\"Nigh\"'", [], |r| r.get(0)).unwrap();
    assert_eq!(hit, 1);
    // one primary path per record
    assert!(c.execute("INSERT INTO record_path(record, rel_path, path_key, is_primary, modified_at, rev) VALUES (?1, 'b', 'b', 1, 0, 0)", [id]).is_err());
    // a cue with no position must be pending; a name over 255 bytes is refused
    assert!(c.execute("INSERT INTO cue(uid, record, kind, modified_at, rev) VALUES (x'01', ?1, 'hot', 0, 0)", [id]).is_err());
    assert!(c.execute("INSERT INTO cue(uid, record, kind, pos_frames, name, modified_at, rev) VALUES (x'02', ?1, 'hot', 1, ?2, 0, 0)", params![id, "x".repeat(256)]).is_err());
    // a section over 4 MB is refused
    assert!(c.execute("INSERT INTO section(record, owner, section_version, schema_id, payload, modified_at, rev) VALUES (?1, 'big', 1, 'b/1', ?2, 0, 0)", params![id, "x".repeat(4_194_305)]).is_err());
    // deleting the record takes its parts, never other records
    c.execute("DELETE FROM record WHERE id = ?1", [id]).unwrap();
    assert_eq!((n("record"), n("cue"), n("grid"), n("section"), n("playlist_item"), n("play"), n("record_path")), (1, 3, 1, 1, 1, 1, 1));
    let fk: Vec<String> = c.prepare("PRAGMA foreign_key_check").unwrap().query_map([], |r| r.get(0)).unwrap().filter_map(|x| x.ok()).collect();
    assert!(fk.is_empty());
}

#[test]
fn unknown_enum_values_are_kept_as_x() {
    let known = ["cue", "hot", "load", "loop"];
    assert_eq!(enum_value(&known, "hot"), "hot");
    assert_eq!(enum_value(&known, "remix"), "x:remix");
    assert_eq!(enum_value(&known, "x:serato.flip"), "x:serato.flip");
    let db = tmp("enum");
    let lib = open(&db).unwrap();
    let id = add_song(&lib.conn, "A", 120.0);
    lib.conn.execute("INSERT INTO cue(uid, record, kind, pos_frames, modified_at, rev) VALUES (x'09', ?1, ?2, 5, 0, 0)", params![id, enum_value(&known, "automix")]).unwrap();
    let k: String = lib.conn.query_row("SELECT kind FROM cue WHERE uid = x'09'", [], |r| r.get(0)).unwrap();
    assert_eq!(k, "x:automix", "kept, never rejected");
}

#[test]
fn migrating_takes_a_backup_journals_and_verifies() {
    let db = tmp("migrate");
    {
        let lib = open_v1(&db);
        for i in 0..25 {
            add_song(&lib.conn, &format!("Song {i}"), 100.0 + i as f64);
        }
    }
    let migs = migs_v3(v3_check);
    // the dry run first
    let p = plan(&db, build(3), &migs).unwrap();
    assert_eq!((p.from, p.to), (1, 3));
    assert_eq!(p.steps.iter().map(|s| (s.to, s.kind)).collect::<Vec<_>>(), vec![(2, "schema"), (3, "data")]);
    assert_eq!(p.counts["record"], 25);
    assert!(p.backup_bytes > 0);
    // open with a newer build: it migrates
    let lib = open_with(&db, build(3), &migs, &MigrateOpts { batch: 7, ..Default::default() }).unwrap();
    assert_eq!(lib.schema, 3);
    let r = &lib.migrated[0];
    assert_eq!((r.from, r.to, r.resumed), (1, 3, false));
    assert!(r.steps[1].contains("4 batches"), "{:?}", r.steps);
    let bk = r.backup.clone().unwrap();
    assert!(bk.exists() && bk.to_string_lossy().contains("schema1"));
    let c = &lib.conn;
    let missing: i64 = c.query_row("SELECT count(*) FROM record WHERE energy IS NULL", [], |r| r.get(0)).unwrap();
    assert_eq!(missing, 0);
    assert_eq!(meta_get(c, "writer_min").unwrap().as_deref(), Some("3"), "raised by migration 3");
    assert_eq!(meta_get(c, "reader_min").unwrap().as_deref(), Some("1"), "not raised");
    let log: Vec<(String, String)> = c.prepare("SELECT name, result FROM migration_log ORDER BY id").unwrap().query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().filter_map(|x| x.ok()).collect();
    assert_eq!(log.last().unwrap(), &("migrate".to_string(), "ok".to_string()));
    let uv: u32 = c.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
    assert_eq!(uv, 3);
    // the backup is the library as it was: schema 1, the same 25 songs, no energy column
    let b = Connection::open(&bk).unwrap();
    assert_eq!(meta_get(&b, "schema").unwrap().as_deref(), Some("1"));
    assert!(b.query_row("SELECT energy FROM record LIMIT 1", [], |r| r.get::<_, Option<f64>>(0)).is_err());
}

#[test]
fn a_step_that_breaks_the_plan_is_rolled_back() {
    let db = tmp("rollback");
    {
        let lib = open_v1(&db);
        add_song(&lib.conn, "Keep me", 120.0);
    }
    let mut migs = v1_only();
    // deletes cues, but does not say so: the row count check stops it
    migs.push(Migration { to: 2, name: "a careless step", step: Step::Sql("ALTER TABLE record ADD COLUMN energy REAL; DELETE FROM cue;"), changes_rows: &[], writer_min: None, reader_min: None });
    let e = open_with(&db, build(2), &migs, &MigrateOpts::default()).err().unwrap();
    let OpenError::Migration(msg) = e else { panic!() };
    assert!(msg.contains("row count of cue") && msg.contains("rolled back"), "{msg}");
    let c = Connection::open(&db).unwrap();
    let cues: i64 = c.query_row("SELECT count(*) FROM cue", [], |r| r.get(0)).unwrap();
    assert_eq!(cues, 3, "nothing changed");
    assert_eq!(meta_get(&c, "schema").unwrap().as_deref(), Some("1"));
    assert!(c.query_row("SELECT energy FROM record", [], |r| r.get::<_, Option<f64>>(0)).is_err(), "the column was rolled back too");
    let res: String = c.query_row("SELECT result FROM migration_log ORDER BY id DESC LIMIT 1", [], |r| r.get(0)).unwrap();
    assert!(res.starts_with("failed:"), "journaled: {res}");
}

#[test]
fn a_data_step_whose_check_fails_restores_the_backup() {
    let db = tmp("restore");
    {
        let lib = open_v1(&db);
        for i in 0..10 {
            add_song(&lib.conn, &format!("S{i}"), 120.0);
        }
    }
    let migs = migs_v3(v3_bad_check);
    let e = open_with(&db, build(3), &migs, &MigrateOpts { batch: 3, ..Default::default() }).err().unwrap();
    let OpenError::Migration(msg) = e else { panic!() };
    assert!(msg.contains("restored from its backup"), "{msg}");
    let c = Connection::open(&db).unwrap();
    assert_eq!(meta_get(&c, "schema").unwrap().as_deref(), Some("1"), "the library is the backup again");
    let n: i64 = c.query_row("SELECT count(*) FROM record", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 10);
    let res: String = c.query_row("SELECT result FROM migration_log ORDER BY id DESC LIMIT 1", [], |r| r.get(0)).unwrap();
    assert!(res.starts_with("rolled_back:"), "{res}");
}

#[test]
fn a_data_step_stopped_in_the_middle_continues_at_the_next_open() {
    let db = tmp("resume");
    {
        let lib = open_v1(&db);
        for i in 0..20 {
            add_song(&lib.conn, &format!("S{i}"), 100.0 + i as f64);
        }
    }
    let migs = migs_v3(v3_check);
    // a crash after 2 batches of 5
    let e = open_with(&db, build(3), &migs, &MigrateOpts { batch: 5, stop_after_batches: Some(2) }).err().unwrap();
    let OpenError::Migration(msg) = e else { panic!() };
    assert!(msg.contains("next open continues from row 10"), "{msg}");
    {
        let c = Connection::open(&db).unwrap();
        let done: i64 = c.query_row("SELECT count(*) FROM record WHERE energy IS NOT NULL", [], |r| r.get(0)).unwrap();
        assert_eq!(done, 10, "the two batches stay");
        assert_eq!(meta_get(&c, "schema").unwrap().as_deref(), Some("2"), "the schema step is in");
    }
    // the plan names the step to finish
    let p = plan(&db, build(3), &migs).unwrap();
    assert_eq!(p.steps.len(), 1);
    assert_eq!(p.steps[0].rows, 10, "ten rows left");
    let lib = open_with(&db, build(3), &migs, &MigrateOpts { batch: 5, ..Default::default() }).unwrap();
    assert_eq!(lib.schema, 3);
    assert!(lib.migrated[0].resumed);
    assert!(lib.migrated[0].steps[0].contains("2 batches, resumed"), "{:?}", lib.migrated[0].steps);
    let missing: i64 = lib.conn.query_row("SELECT count(*) FROM record WHERE energy IS NULL", [], |r| r.get(0)).unwrap();
    assert_eq!(missing, 0);
    let backups = std::fs::read_dir(backup_dir(&db)).unwrap().count();
    assert_eq!(backups, 1, "a resumed run keeps the backup it started with");
}

#[test]
fn no_migration_without_a_backup() {
    let db = tmp("nobackup");
    {
        open_v1(&db);
    }
    // the backup folder cannot be made: a file stands where it would go
    std::fs::write(backup_dir(&db), b"in the way").unwrap();
    let migs = migs_v3(v3_check);
    let e = open_with(&db, build(3), &migs, &MigrateOpts::default()).err().unwrap();
    let OpenError::Migration(msg) = e else { panic!() };
    assert!(msg.starts_with("no migration without a backup"), "{msg}");
    let c = Connection::open(&db).unwrap();
    assert_eq!(meta_get(&c, "schema").unwrap().as_deref(), Some("1"), "untouched");
}

#[test]
fn an_older_build_reads_writes_or_refuses_as_the_library_says() {
    let db = tmp("older");
    {
        let lib = open_v1(&db);
        add_song(&lib.conn, "A", 120.0);
    }
    let migs = migs_v3(v3_check);
    open_with(&db, build(3), &migs, &MigrateOpts { batch: 10, ..Default::default() }).unwrap();
    // a build that knows only schema 1: writer_min is 3, so read-only; never migrated down
    let lib = open_with(&db, build(1), &v1_only(), &MigrateOpts::default()).unwrap();
    assert!(matches!(&lib.access, Access::ReadOnly(why) if why.contains("needs schema 3 to write")), "{:?}", lib.access);
    assert_eq!(lib.schema, 3);
    // it can read what it knows; unknown columns are simply not asked for
    let t: String = lib.conn.query_row("SELECT title FROM record", [], |r| r.get(0)).unwrap();
    assert_eq!(t, "A");
    assert!(lib.conn.execute("UPDATE record SET title = 'B'", []).is_err(), "read-only");
    drop(lib);
    assert!(migrate(&db, build(1), &v1_only(), &MigrateOpts::default()).unwrap_err().contains("no downgrade"));
    // reader_min above the build: refused, naming a backup it can open
    Connection::open(&db).unwrap().execute("UPDATE library_meta SET v = '3' WHERE k = 'reader_min'", []).unwrap();
    let e = open_with(&db, build(1), &v1_only(), &MigrateOpts::default()).err().unwrap();
    let OpenError::Refused(msg) = e else { panic!() };
    assert!(msg.contains("schema 3 or later") && msg.contains("schema1"), "{msg}");
    // a newer schema whose writer_min still allows this build: opens for writing
    let db2 = tmp("newer-minor");
    {
        open_v1(&db2);
    }
    let mut migs2 = v1_only();
    migs2.push(Migration { to: 2, name: "an additive column", step: Step::Sql("ALTER TABLE record ADD COLUMN mood TEXT;"), changes_rows: &[], writer_min: None, reader_min: None });
    open_with(&db2, build(2), &migs2, &MigrateOpts::default()).unwrap();
    let lib = open_with(&db2, build(1), &v1_only(), &MigrateOpts::default()).unwrap();
    assert_eq!((lib.access, lib.schema), (Access::ReadWrite, 2));
    add_song(&lib.conn, "Written by the older build", 120.0);
}

#[test]
fn a_file_that_is_not_a_crate_library_is_refused() {
    let db = tmp("notcrate");
    {
        let c = Connection::open(&db).unwrap();
        c.execute_batch("CREATE TABLE t (x); INSERT INTO t VALUES (1);").unwrap();
    }
    assert!(matches!(open(&db), Err(OpenError::NotCrate)));
    let c = Connection::open(&db).unwrap();
    let x: i64 = c.query_row("SELECT x FROM t", [], |r| r.get(0)).unwrap();
    assert_eq!(x, 1, "left untouched");
}

#[test]
fn uids_are_unique_and_sort_by_time() {
    let a = new_uid();
    std::thread::sleep(std::time::Duration::from_millis(3));
    let b = new_uid();
    assert!(b > a, "time-ordered");
    let set: std::collections::HashSet<[u8; 16]> = (0..10_000).map(|_| new_uid()).collect();
    assert_eq!(set.len(), 10_000);
}

// ---- schema 2: import undo rows ------------------------------------------------------------

fn run(c: &Connection, n: i64, finished: Option<i64>) -> i64 {
    c.execute(
        "INSERT INTO import_run(uid, source_app, started, finished, backup_id, rev, undo_state) VALUES (?1, 'rekordbox', ?2, ?3, ?4, 0, 'available')",
        params![&new_uid()[..], n, finished, format!("bk{n}")],
    )
    .unwrap();
    c.last_insert_rowid()
}

#[test]
fn a_schema_1_library_migrates_to_2_with_a_backup_and_keeps_every_row() {
    let db = tmp("undo-mig");
    {
        let lib = open_with(&db, build(1), &v1_only(), &MigrateOpts::default()).unwrap();
        assert_eq!(lib.schema, 1);
        add_song(&lib.conn, "Old Song", 120.0);
        add_song(&lib.conn, "Another", 124.0);
        lib.conn.execute("INSERT INTO import_run(uid, source_app, started, rev) VALUES (?1, 'rekordbox', 1, 0)", [&new_uid()[..]]).unwrap();
    }
    // work on a COPY, as the plan says
    let copy = db.with_file_name("copy.db");
    std::fs::copy(&db, &copy).unwrap();
    let before = {
        let c = Connection::open(&copy).unwrap();
        table_counts(&c).unwrap()
    };
    let m2: Vec<Migration> = migrations().into_iter().take(2).collect();
    let lib = open_with(&copy, build(2), &m2, &MigrateOpts::default()).unwrap();
    assert_eq!((lib.schema, lib.migrated.len()), (2, 1));
    assert!(backup_dir(&copy).exists() && std::fs::read_dir(backup_dir(&copy)).unwrap().count() >= 1, "a backup was taken first");
    let after = table_counts(&lib.conn).unwrap();
    for (t, n) in &before {
        if t == "migration_log" {
            assert_eq!(after[t], n + 1, "the migration is journaled");
        } else {
            assert_eq!(after[t], *n, "{t} keeps its rows");
        }
    }
    assert_eq!(after["import_undo_row"], 0);
    let st: String = lib.conn.query_row("SELECT undo_state FROM import_run", [], |r| r.get(0)).unwrap();
    assert_eq!(st, "none", "an old run has no undo");
    assert_eq!(meta_get(&lib.conn, "writer_min").unwrap().as_deref(), Some("2"));
    // an older build that knows only schema 1 can read but no longer write
    drop(lib);
    let old = open_with(&copy, build(1), &v1_only(), &MigrateOpts::default()).unwrap();
    assert!(matches!(&old.access, Access::ReadOnly(_)), "{:?}", old.access);
}

#[test]
fn retention_keeps_the_last_five_runs_undo_rows_and_a_finished_undo_deletes_its_own() {
    let db = tmp("undo-ret");
    let mut lib = open(&db).unwrap();
    let mut ids = Vec::new();
    for n in 1..=6 {
        let tx = lib.conn.transaction().unwrap();
        let id = run(&tx, n, Some(1000 + n));
        for seq in 1..=3 {
            tx.execute("INSERT INTO import_undo_row(run, seq, op, record, key, old, new) VALUES (?1, ?2, 1, NULL, x'6b', NULL, 5)", params![id, seq]).unwrap();
        }
        let expired = expire_old_undo(&tx, UNDO_RUNS_KEPT).unwrap();
        assert_eq!(expired, usize::from(n == 6), "only the 6th run pushes one out");
        tx.commit().unwrap();
        ids.push(id);
    }
    let c = &lib.conn;
    let rows = |id: i64| -> i64 { c.query_row("SELECT count(*) FROM import_undo_row WHERE run = ?1", [id], |r| r.get(0)).unwrap() };
    assert_eq!(rows(ids[0]), 0);
    for id in &ids[1..] {
        assert_eq!(rows(*id), 3);
    }
    let (st, bk): (String, String) = c.query_row("SELECT undo_state, backup_id FROM import_run WHERE id = ?1", [ids[0]], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
    assert_eq!((st.as_str(), bk.as_str()), ("expired", "bk1"), "its backup stays listed");
    // a finished undo
    let tx = lib.conn.transaction().unwrap();
    finish_undo(&tx, ids[3]).unwrap();
    tx.commit().unwrap();
    let st: String = lib.conn.query_row("SELECT undo_state FROM import_run WHERE id = ?1", [ids[3]], |r| r.get(0)).unwrap();
    assert_eq!(st, "used");
    let n: i64 = lib.conn.query_row("SELECT count(*) FROM import_undo_row WHERE run = ?1", [ids[3]], |r| r.get(0)).unwrap();
    assert_eq!(n, 0);
    // deleting a run takes its undo rows with it
    lib.conn.execute("DELETE FROM import_run WHERE id = ?1", [ids[4]]).unwrap();
    let n: i64 = lib.conn.query_row("SELECT count(*) FROM import_undo_row WHERE run = ?1", [ids[4]], |r| r.get(0)).unwrap();
    assert_eq!(n, 0);
}

#[test]
fn the_undo_rows_of_a_100k_track_import_fit_in_60_mb() {
    let db = tmp("undo-size");
    let mut lib = open(&db).unwrap();
    lib.conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE)").ok();
    let size = |p: &Path| std::fs::metadata(p).map(|m| m.len()).unwrap_or(0);
    let before = size(&db);
    let tx = lib.conn.transaction().unwrap();
    let id = run(&tx, 1, Some(1));
    {
        let mut st = tx
            .prepare("INSERT INTO import_undo_row(run, seq, op, record, key, old, new, extra, written_rev) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)")
            .unwrap();
        let mut seq = 0i64;
        for rec in 1..=100_000i64 {
            // about 7 rows a track: 4 field rows, 2 cues, 1 grid
            let rows: [(i64, Vec<u8>, Option<&str>, &str, Option<&str>, Option<i64>); 7] = [
                (1, b"title".to_vec(), Some("Some Old Title"), "Some New Title", None, None),
                (1, b"artist".to_vec(), None, "An Artist", None, None),
                (1, b"bpm".to_vec(), None, "124.0", None, None),
                (1, b"key_index".to_vec(), None, "8", None, None),
                (2, vec![7u8; 16], None, "44100", Some("88200|Intro"), Some(rec * 7)),
                (2, vec![9u8; 16], None, "441000", Some("0|Drop"), Some(rec * 7 + 1)),
                (3, Vec::new(), None, "124.0", Some("constant|1234|1"), Some(rec * 7 + 2)),
            ];
            for (op, key, old, new, extra, wr) in rows {
                seq += 1;
                let key = if key.is_empty() { None } else { Some(key) };
                st.execute(params![id, seq, op, rec, key, old, new, extra, wr]).unwrap();
            }
        }
    }
    tx.commit().unwrap();
    lib.conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE)").ok();
    let grew = size(&db).saturating_sub(before);
    let rows: i64 = lib.conn.query_row("SELECT count(*) FROM import_undo_row", [], |r| r.get(0)).unwrap();
    assert_eq!(rows, 700_000);
    println!("undo size: {} bytes for {rows} rows = {:.1} B/row", grew, grew as f64 / rows as f64);
    assert!(grew <= 60 * 1024 * 1024, "grew {grew} bytes (limit 60 MB)");
}

// ---- schema 3: blob_content, and op 6 ------------------------------------------------------

fn bytes_of(seed: u64, n: usize) -> Vec<u8> {
    // cheap deterministic pseudo-random bytes (not compressible by accident)
    let mut x = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
    (0..n)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x >> 24) as u8
        })
        .collect()
}

fn put_blob(c: &Connection, kind: &str, data: &[u8], content: bool) -> Vec<u8> {
    let hash = {
        let mut h = Vec::with_capacity(32);
        let mut s = 0xcbf29ce484222325u64;
        for (i, b) in data.iter().enumerate() {
            s = (s ^ *b as u64).wrapping_mul(0x100000001b3);
            if i % 8 == 0 {
                s = s.rotate_left(5);
            }
        }
        for k in 0..4u64 {
            h.extend_from_slice(&(s ^ k.wrapping_mul(0x9e3779b97f4a7c15)).to_le_bytes());
        }
        h
    };
    c.execute("INSERT INTO blob(hash, kind, size, first_seen, rev) VALUES (?1, ?2, ?3, 1, 0)", params![&hash, kind, data.len() as i64]).unwrap();
    if content {
        c.execute("INSERT INTO blob_content(hash, data) VALUES (?1, ?2)", params![&hash, data]).unwrap();
    }
    hash
}

#[test]
fn a_schema_2_library_migrates_to_3_with_a_backup_keeps_every_row_and_a_schema_2_build_reads_it() {
    let m2: Vec<Migration> = migrations().into_iter().take(2).collect();
    let db = tmp("blobc-mig");
    {
        let lib = open_with(&db, build(2), &m2, &MigrateOpts::default()).unwrap();
        assert_eq!(lib.schema, 2);
        add_song(&lib.conn, "Old Song", 120.0);
        add_song(&lib.conn, "Another", 124.0);
        put_blob(&lib.conn, "raw_import", &bytes_of(1, 1500), false);
        let rec = add_song(&lib.conn, "With a grid", 128.0);
        let _ = rec;
        let r = run(&lib.conn, 1, Some(2));
        lib.conn.execute("INSERT INTO import_undo_row(run, seq, op, record, key) VALUES (?1, 1, 1, NULL, x'6b')", [r]).unwrap();
    }
    let copy = db.with_file_name("copy.db"); // on a COPY, as the plan says
    std::fs::copy(&db, &copy).unwrap();
    let before = table_counts(&Connection::open(&copy).unwrap()).unwrap();
    let m3: Vec<Migration> = migrations().into_iter().take(3).collect();
    let lib = open_with(&copy, build(3), &m3, &MigrateOpts::default()).unwrap();
    assert_eq!((lib.schema, lib.migrated.len()), (3, 1));
    assert!(std::fs::read_dir(backup_dir(&copy)).unwrap().count() >= 1, "a backup was taken first");
    let after = table_counts(&lib.conn).unwrap();
    for (t, n) in &before {
        if t == "migration_log" {
            assert_eq!(after[t], n + 1, "the migration is journaled");
        } else {
            assert_eq!(after[t], *n, "{t} keeps its rows");
        }
    }
    assert_eq!(after["blob_content"], 0);
    let (g, fm, pend, unv): (i64, Option<f64>, i64, i64) = lib.conn.query_row("SELECT count(*), max(first_ms), max(pending), max(unverified) FROM grid", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).unwrap();
    assert!(g >= 2 && fm.is_none() && pend == 0 && unv == 0, "old grids keep their rows; first_ms NULL, pending 0, unverified 0");
    lib.conn.execute("UPDATE grid SET first_ms = 1102.5, pending = 1, unverified = 1 WHERE record = (SELECT min(record) FROM grid)", []).unwrap();
    assert_eq!(meta_get(&lib.conn, "writer_min").unwrap().as_deref(), Some("3"));
    assert_eq!(meta_get(&lib.conn, "reader_min").unwrap().as_deref(), Some("1"), "reader_min unchanged");
    drop(lib);
    let old = open_with(&copy, build(2), &m2, &MigrateOpts::default()).unwrap();
    assert!(matches!(&old.access, Access::ReadOnly(_)), "a schema-2 build opens it read-only: {:?}", old.access);
    let n: i64 = old.conn.query_row("SELECT count(*) FROM record", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 3, "and can read it");
}

#[test]
fn blob_content_follows_its_blob_row_and_op_6_needs_no_migration() {
    let db = tmp("blobc-rows");
    let lib = open(&db).unwrap();
    let c = &lib.conn;
    let h = put_blob(c, "raw_import", &bytes_of(2, 1500), true);
    let (enc, len): (i64, i64) = c.query_row("SELECT enc, length(data) FROM blob_content WHERE hash = ?1", [&h], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
    assert_eq!((enc, len), (0, 1500), "plain by default");
    assert!(c.execute("INSERT INTO blob_content(hash, data) VALUES (x'00', x'01')", []).is_err(), "no content without its blob row");
    c.execute("DELETE FROM blob WHERE hash = ?1", [&h]).unwrap();
    let n: i64 = c.query_row("SELECT count(*) FROM blob_content", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 0, "deleting the blob row takes its content");
    // op 6 'record created': the schema accepts it as it is (no CHECK on op)
    let rec = add_song(c, "Created by an import", 126.0);
    let r = run(c, 1, Some(2));
    c.execute("INSERT INTO import_undo_row(run, seq, op, record, key) VALUES (?1, 1, 6, ?2, ?3)", params![r, rec, &new_uid()[..]]).unwrap();
    let op: i64 = c.query_row("SELECT op FROM import_undo_row WHERE run = ?1", [r], |r| r.get(0)).unwrap();
    assert_eq!(op, 6);
    c.execute("DELETE FROM import_run WHERE id = ?1", [r]).unwrap();
    let n: i64 = c.query_row("SELECT count(*) FROM import_undo_row", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 0, "op 6 rows cascade with their run");
}

#[test]
fn the_blob_content_of_a_100k_track_library_is_measured() {
    use std::time::Instant;
    let m2: Vec<Migration> = migrations().into_iter().take(2).collect();
    let db = tmp("blobc-size");
    let size = |p: &Path| std::fs::metadata(p).map(|m| m.len()).unwrap_or(0);
    // a schema-2 library with the blob rows of 100k tracks (metadata only, as before this change)
    let data: Vec<(Vec<u8>, &str, Vec<u8>)> = {
        let mut v = Vec::new();
        for t in 0..100_000u64 {
            let raw = bytes_of(t * 2 + 10, 1024 + (t as usize * 37) % 1024); // 1-2 KB
            v.push((blake_like(&raw), "raw_import", raw));
            if t % 10 < 3 {
                let a = bytes_of(t * 2 + 11, 1000); // 30% of tracks: a variable grid, ~1 KB of anchors
                v.push((blake_like(&a), "grid_anchors", a));
            }
        }
        v
    };
    let (raw_bytes, anchor_bytes) = data.iter().fold((0u64, 0u64), |(r, a), (_, k, d)| if *k == "raw_import" { (r + d.len() as u64, a) } else { (r, a + d.len() as u64) });
    {
        let mut lib = open_with(&db, build(2), &m2, &MigrateOpts::default()).unwrap();
        let tx = lib.conn.transaction().unwrap();
        {
            let mut st = tx.prepare("INSERT INTO blob(hash, kind, size, first_seen, rev) VALUES (?1, ?2, ?3, 1, 0)").unwrap();
            for (h, k, d) in &data {
                st.execute(params![h, k, d.len() as i64]).unwrap();
            }
        }
        tx.commit().unwrap();
        lib.conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE)").ok();
    }
    let at2 = size(&db);
    let t = Instant::now();
    let m3: Vec<Migration> = migrations().into_iter().take(3).collect();
    let mut lib = open_with(&db, build(3), &m3, &MigrateOpts::default()).unwrap(); // backup first, then 2 -> 3
    let mig = t.elapsed();
    assert_eq!((lib.schema, lib.migrated.len()), (3, 1));
    let scan = |c: &Connection| -> (std::time::Duration, i64) {
        let t = Instant::now();
        let n: i64 = c.query_row("SELECT count(*) + sum(size) FROM blob WHERE kind = 'raw_import'", [], |r| r.get(0)).unwrap();
        (t.elapsed(), n)
    };
    let (scan_empty, n1) = scan(&lib.conn);
    // the scan's plan names no blob_content
    let plan: Vec<String> = {
        let mut st = lib.conn.prepare("EXPLAIN QUERY PLAN SELECT count(*) + sum(size) FROM blob WHERE kind = 'raw_import'").unwrap();
        st.query_map([], |r| r.get::<_, String>(3)).unwrap().map(|x| x.unwrap()).collect()
    };
    assert!(plan.iter().all(|p| !p.contains("blob_content")), "{plan:?}");
    // fill the content
    lib.conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE)").ok();
    let before = size(&db);
    let tx = lib.conn.transaction().unwrap();
    {
        let mut st = tx.prepare("INSERT INTO blob_content(hash, data) VALUES (?1, ?2)").unwrap();
        for (h, _, d) in &data {
            st.execute(params![h, d]).unwrap();
        }
    }
    tx.commit().unwrap();
    lib.conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE)").ok();
    let grew = size(&db).saturating_sub(before);
    let (scan_full, n2) = scan(&lib.conn);
    assert_eq!(n1, n2);
    let n: i64 = lib.conn.query_row("SELECT count(*) FROM blob_content", [], |r| r.get(0)).unwrap();
    println!("schema-2 library with {} blob rows: {:.1} MB; open + migrate 2 -> 3 (with backup): {:?}", data.len(), at2 as f64 / 1048576.0, mig);
    println!("blob scan (plan: {plan:?}): {scan_empty:?} before content, {scan_full:?} with {n} content rows ({n1})");
    println!(
        "blob_content: {raw_bytes} raw + {anchor_bytes} anchor bytes; file grew {grew} bytes = {:.0} B/track = {:.1} MB, plain (random bytes: the worst case for compression)",
        grew as f64 / 100_000.0,
        grew as f64 / 1048576.0
    );
    println!("(over 300 MB: {})", grew > 300 * 1024 * 1024);
}

/// 32 distinct bytes per input (a stand-in key for the test; the importer uses BLAKE3).
fn blake_like(data: &[u8]) -> Vec<u8> {
    let mut s = 0xcbf29ce484222325u64;
    for b in data {
        s = (s ^ *b as u64).wrapping_mul(0x100000001b3);
    }
    let mut h = Vec::with_capacity(32);
    for k in 0..4u64 {
        h.extend_from_slice(&(s ^ k.wrapping_mul(0x9e3779b97f4a7c15)).rotate_left(k as u32 * 7).to_le_bytes());
    }
    h
}

#[test]
fn page_size_decides_how_much_overflow_wastes_on_1_to_2_kb_blobs() {
    // the same 130k blobs in a bare table, at three page sizes (informational: SQLite spills a row over
    // ~1/4 page onto whole overflow pages, so a 1.5 KB row costs ~5 KB at 4 KB pages)
    for ps in [4096, 8192, 16384] {
        let p = tmp(&format!("ps{ps}"));
        let c = Connection::open(&p).unwrap();
        c.execute_batch(&format!("PRAGMA page_size={ps}; CREATE TABLE t(hash BLOB PRIMARY KEY, enc INTEGER NOT NULL DEFAULT 0, data BLOB NOT NULL) WITHOUT ROWID;")).unwrap();
        c.execute_batch("BEGIN").unwrap();
        {
            let mut st = c.prepare("INSERT INTO t(hash, data) VALUES (?1, ?2)").unwrap();
            for t in 0..100_000u64 {
                let raw = bytes_of(t * 2 + 10, 1024 + (t as usize * 37) % 1024);
                st.execute(params![blake_like(&raw), raw]).unwrap();
                if t % 10 < 3 {
                    let a = bytes_of(t * 2 + 11, 1000);
                    st.execute(params![blake_like(&a), a]).unwrap();
                }
            }
        }
        c.execute_batch("COMMIT").unwrap();
        drop(c);
        let sz = std::fs::metadata(&p).unwrap().len();
        println!("page_size {ps}: {} bytes = {:.0} B/track = {:.1} MB", sz, sz as f64 / 100_000.0, sz as f64 / 1048576.0);
    }
}

// ---- schema 3b: page size 16384 for new libraries, zstd for blob content -----------------------

fn page_size_of(c: &Connection) -> i64 {
    c.query_row("PRAGMA page_size", [], |r| r.get(0)).unwrap()
}

#[test]
fn a_new_library_has_page_size_16384_and_a_migrated_older_copy_keeps_its_own() {
    let db = tmp("ps-new");
    let lib = open(&db).unwrap();
    assert_eq!(page_size_of(&lib.conn), 16384);
    drop(lib);
    // an older library: a schema-2 library at the old 4096, made by VACUUM INTO at that size
    let m2: Vec<Migration> = migrations().into_iter().take(2).collect();
    let db2 = tmp("ps-old");
    {
        let lib = open_with(&db2, build(2), &m2, &MigrateOpts::default()).unwrap();
        add_song(&lib.conn, "Old Song", 120.0);
        lib.conn.pragma_update(None, "page_size", 4096).unwrap();
        let old = db2.with_file_name("old4k.db");
        lib.conn.execute("VACUUM INTO ?1", [old.to_string_lossy()]).unwrap();
    }
    let old = db2.with_file_name("old4k.db");
    assert_eq!(page_size_of(&Connection::open(&old).unwrap()), 4096, "the test library really has 4096");
    let m3: Vec<Migration> = migrations().into_iter().take(3).collect();
    let lib = open_with(&old, build(3), &m3, &MigrateOpts::default()).unwrap(); // migrates 2 -> 3
    assert_eq!(lib.schema, 3);
    assert_eq!(page_size_of(&lib.conn), 4096, "a migrated copy keeps its page size");
}

#[test]
fn blob_content_round_trips_plain_and_zstd_and_the_hash_and_size_are_of_the_plain_bytes() {
    let db = tmp("bc-rt");
    let lib = open(&db).unwrap();
    let c = &lib.conn;
    let text: Vec<u8> = "<ENTRY TITLE=\"Some song\" ARTIST=\"An artist\"><LOCATION DIR=\"/:Music/:\" FILE=\"x.mp3\"/></ENTRY>".repeat(20).into_bytes();
    let h0 = put_blob_content(c, "raw_import", &text, false, 1, 1).unwrap();
    let mut text2 = text.clone();
    text2.push(b'!');
    let h1 = put_blob_content(c, "raw_import", &text2, true, 1, 1).unwrap();
    let enc = |h: &[u8; 32]| -> (i64, i64, i64) { c.query_row("SELECT bc.enc, length(bc.data), b.size FROM blob_content bc JOIN blob b USING(hash) WHERE bc.hash = ?1", [&h[..]], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap() };
    assert_eq!(enc(&h0), (0, text.len() as i64, text.len() as i64));
    let (e1, stored1, size1) = enc(&h1);
    assert_eq!((e1, size1), (1, text2.len() as i64), "compressed; blob.size is the plain size");
    assert!(stored1 < size1);
    assert_eq!(h0, *blake3::hash(&text).as_bytes());
    assert_eq!(get_blob_content(c, &h0).unwrap().unwrap(), text);
    assert_eq!(get_blob_content(c, &h1).unwrap().unwrap(), text2, "both come back as the plain bytes");
    // bytes that do not shrink stay plain even when compression was asked for
    let random = bytes_of(7, 600);
    let h2 = put_blob_content(c, "raw_import", &random, true, 1, 1).unwrap();
    assert_eq!(enc(&h2).0, 0);
    assert_eq!(get_blob_content(c, &h2).unwrap().unwrap(), random);
    // a blob with no content row (a file in the blobs folder) is None; damaged content is refused
    c.execute("INSERT INTO blob(hash, kind, size, first_seen) VALUES (x'aa', 'waveform_overview', 5, 1)", []).unwrap();
    assert_eq!(get_blob_content(c, &[0xaa]).unwrap(), None);
    c.execute("UPDATE blob_content SET data = x'00' || substr(data, 2) WHERE hash = ?1", [&h1[..]]).unwrap();
    assert!(get_blob_content(c, &h1).is_err());
    c.execute("UPDATE blob_content SET enc = 9 WHERE hash = ?1", [&h0[..]]).unwrap();
    assert!(get_blob_content(c, &h0).unwrap_err().contains("newer Crate"));
}

/// Every `<ENTRY ...>...</ENTRY>` of a Traktor collection, as written.
fn entries_of(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(a) = rest.find("<ENTRY") {
        let Some(b) = rest[a..].find("</ENTRY>") else { break };
        let one = &rest[a..a + b + "</ENTRY>".len()];
        if one.contains("<LOCATION") {
            out.push(one.to_string()); // a collection entry (playlist ENTRYs only point at one)
        }
        rest = &rest[a + b + "</ENTRY>".len()..];
    }
    out
}

/// Anchors as the importer writes them: ascending frames about one beat apart, a tempo that drifts.
fn real_looking_anchors(t: u64) -> Vec<u8> {
    let mut b = Vec::from(&b"CGRD\x01\x00\x00\x00"[..]);
    b.extend_from_slice(&62u32.to_le_bytes());
    let mut frame = 1102 + (t as i64 % 5000);
    for k in 0..62u64 {
        b.extend_from_slice(&frame.to_le_bytes());
        let bpm = 126.0 + ((t + k) % 7) as f64 * 0.5;
        b.extend_from_slice(&bpm.to_le_bytes());
        frame += 20_600 + ((t * 31 + k * 17) % 90) as i64;
    }
    b
}

#[test]
fn real_traktor_entries_plain_vs_zstd_and_the_100k_projection() {
    use std::time::Instant;
    let dir = Path::new(r"C:\Claude\Combine\code\crate\tests\fixtures");
    let mut entries: Vec<String> = Vec::new();
    for f in ["collection-3.11.1.nml", "collection-4.0.0.nml", "collection-small.nml"] {
        let Ok(text) = std::fs::read_to_string(dir.join(f)) else {
            println!("fixture {f} not found: skipped");
            return;
        };
        let e = entries_of(&text);
        let bytes: usize = e.iter().map(|x| x.len()).sum();
        println!("{f}: {} ENTRY, {} bytes plain = {:.0} B/entry", e.len(), bytes, bytes as f64 / e.len().max(1) as f64);
        entries.extend(e);
    }
    let plain: usize = entries.iter().map(|e| e.len()).sum();
    for level in [3, 9, 19] {
        let t = Instant::now();
        let z: usize = entries.iter().map(|e| zstd::bulk::compress(e.as_bytes(), level).unwrap().len()).sum();
        println!("zstd level {level}: {} entries {} -> {} bytes = {:.0} -> {:.0} B/entry ({:.2}x), {:?}", entries.len(), plain, z, plain as f64 / entries.len() as f64, z as f64 / entries.len() as f64, plain as f64 / z as f64, t.elapsed());
    }
    // the 100k projection at the new page size: enc 0 vs enc 1 (level 3), anchors on 30% of tracks
    for compress in [false, true] {
        let db = tmp(if compress { "proj-z" } else { "proj-p" });
        let mut lib = open(&db).unwrap();
        assert_eq!(page_size_of(&lib.conn), 16384);
        lib.conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE)").ok();
        let before = std::fs::metadata(&db).unwrap().len();
        let tx = lib.conn.transaction().unwrap();
        let t = Instant::now();
        for n in 0..100_000u64 {
            let mut e = entries[n as usize % entries.len()].clone().into_bytes();
            e.extend_from_slice(format!("<!--{n}-->").as_bytes()); // every track's entry is its own blob
            put_blob_content(&tx, "raw_import", &e, compress, 0, 1).unwrap();
            if n % 10 < 3 {
                put_blob_content(&tx, "grid_anchors", &real_looking_anchors(n), compress, 0, 1).unwrap();
            }
        }
        tx.commit().unwrap();
        let wrote = t.elapsed();
        lib.conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE)").ok();
        let grew = std::fs::metadata(&db).unwrap().len().saturating_sub(before);
        println!("100k tracks, page 16384, enc {}: file grew {:.1} MB = {:.0} B/track (write {:?})", compress as i32, grew as f64 / 1048576.0, grew as f64 / 100_000.0, wrote);
    }
}

// ---- schema 4: sort indexes -----------------------------------------------------------------

fn plan_of(c: &Connection, sql: &str) -> String {
    let mut st = c.prepare(&format!("EXPLAIN QUERY PLAN {sql}")).unwrap();
    st.query_map([], |r| r.get::<_, String>(3)).unwrap().map(|x| x.unwrap()).collect::<Vec<_>>().join(" | ")
}

const NEW_INDEXES: [&str; 5] = ["record_year", "record_length", "record_play_count", "record_colour", "record_path_sort"];

#[test]
fn every_sort_of_the_picker_pages_by_an_index_in_value_then_id_order() {
    let db = tmp("idx-plans");
    let lib = open(&db).unwrap();
    let c = &lib.conn;
    assert_eq!(lib.schema, 6);
    for (col, idx) in [("year", "record_year"), ("duration_ms", "record_length"), ("play_count", "record_play_count"), ("colour", "record_colour"), ("key_index", "record_key"), ("genre COLLATE NOCASE", "record_genre"), ("rating", "record_rating")] {
        for dir in ["", " DESC"] {
            // first page, and a keyset page after (value, id)
            let first = plan_of(c, &format!("SELECT id FROM record ORDER BY {col}{dir}, id{dir} LIMIT 50"));
            assert!(first.contains(idx) && !first.contains("TEMP B-TREE"), "{col}{dir}: {first}");
            let op = if dir.is_empty() { ">" } else { "<" };
            let v = if col.starts_with("genre") { "'a'" } else { "1" };
            let after = plan_of(c, &format!("SELECT id FROM record WHERE ({col}, id) {op} ({v}, 5) ORDER BY {col}{dir}, id{dir} LIMIT 50"));
            assert!(after.contains(idx) && !after.contains("TEMP B-TREE"), "{col}{dir} keyset: {after}");
        }
    }
    let p = plan_of(c, "SELECT record FROM record_path WHERE is_primary = 1 ORDER BY path_key, record LIMIT 50");
    assert!(p.contains("record_path_sort") && !p.contains("TEMP B-TREE"), "{p}");
    let p = plan_of(c, "SELECT record FROM record_path WHERE is_primary = 1 AND (path_key, record) > ('a', 5) ORDER BY path_key, record LIMIT 50");
    assert!(p.contains("record_path_sort") && !p.contains("TEMP B-TREE"), "{p}");
}

#[test]
fn a_schema_3_library_migrates_to_4_keeps_every_row_and_a_schema_3_build_still_opens_and_writes_it() {
    let m3: Vec<Migration> = migrations().into_iter().take(3).collect();
    let db = tmp("idx-mig");
    {
        let lib = open_with(&db, build(3), &m3, &MigrateOpts::default()).unwrap();
        add_song(&lib.conn, "Old Song", 120.0);
        add_song(&lib.conn, "Another", 124.0);
    }
    let copy = db.with_file_name("copy.db"); // on a COPY, as the plan says
    std::fs::copy(&db, &copy).unwrap();
    let before = table_counts(&Connection::open(&copy).unwrap()).unwrap();
    let m4: Vec<Migration> = migrations().into_iter().take(4).collect();
    let lib = open_with(&copy, build(4), &m4, &MigrateOpts::default()).unwrap();
    assert_eq!((lib.schema, lib.migrated.len()), (4, 1));
    assert!(std::fs::read_dir(backup_dir(&copy)).unwrap().count() >= 1, "a backup was taken first");
    let after = table_counts(&lib.conn).unwrap();
    for (t, n) in &before {
        if t == "migration_log" {
            assert_eq!(after[t], n + 1, "the migration is journaled");
        } else {
            assert_eq!(after[t], *n, "{t} keeps its rows");
        }
    }
    for i in NEW_INDEXES {
        let n: i64 = lib.conn.query_row("SELECT count(*) FROM sqlite_master WHERE type = 'index' AND name = ?1", [i], |r| r.get(0)).unwrap();
        assert_eq!(n, 1, "{i}");
    }
    assert_eq!(meta_get(&lib.conn, "writer_min").unwrap().as_deref(), Some("3"), "an index-only migration does not raise writer_min");
    drop(lib);
    // a schema-3 build opens the schema-4 library and may write (SQLite keeps the indexes right for any writer)
    let old = open_with(&copy, build(3), &m3, &MigrateOpts::default()).unwrap();
    assert_eq!(old.access, Access::ReadWrite);
    add_song(&old.conn, "Written by an older build", 130.0);
    let ok: String = old.conn.query_row("PRAGMA integrity_check", [], |r| r.get(0)).unwrap();
    assert_eq!(ok, "ok");
    let n: i64 = old.conn.query_row("SELECT count(*) FROM record WHERE year IS NULL", [], |r| r.get(0)).unwrap();
    assert!(n >= 1);
    // and a schema-2 build is still read-only (writer_min 3)
    drop(old);
    let m2: Vec<Migration> = migrations().into_iter().take(2).collect();
    let older = open_with(&copy, build(2), &m2, &MigrateOpts::default()).unwrap();
    assert!(matches!(&older.access, Access::ReadOnly(_)));
}

#[test]
fn the_new_indexes_at_100k_tracks_cost_and_migration_time() {
    use std::time::Instant;
    let m3: Vec<Migration> = migrations().into_iter().take(3).collect();
    let db = tmp("idx-100k");
    {
        let mut lib = open_with(&db, build(3), &m3, &MigrateOpts::default()).unwrap();
        let tx = lib.conn.transaction().unwrap();
        {
            let mut r = tx.prepare("INSERT INTO record(uid, title, artist, album, genre, year, duration_frames, play_count, colour, key_index, rating, bpm, created_at, modified_at, rev) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, 1, 1, 1)").unwrap();
            let mut p = tx.prepare("INSERT INTO record_path(record, rel_path, path_key, is_primary, modified_at, rev) VALUES (?1, ?2, ?3, 1, 1, 1)").unwrap();
            for n in 0..100_000i64 {
                let uid = new_uid();
                r.execute(params![&uid[..], format!("Track title number {n}"), format!("Artist {}", n % 5000), format!("Album {}", n % 9000), ["House", "Techno", "Disco", "Drum & Bass"][(n % 4) as usize], 1990 + n % 35, 8_000_000 + (n * 7919) % 6_000_000, n % 40, n % 9, n % 24, n % 6, 100.0 + (n % 80) as f64]).unwrap();
                let id = n + 1;
                let path = format!("d:/music/collection {}/artist {}/track number {n}.mp3", n % 50, n % 5000);
                p.execute(params![id, path, path.to_lowercase()]).unwrap();
            }
        }
        tx.commit().unwrap();
        lib.conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE)").ok();
    }
    let size = |p: &Path| std::fs::metadata(p).map(|m| m.len()).unwrap_or(0);
    let without = size(&db);
    let t = Instant::now();
    let m4: Vec<Migration> = migrations().into_iter().take(4).collect();
    let lib = open_with(&db, build(4), &m4, &MigrateOpts::default()).unwrap(); // backup first, then 3 -> 4
    let mig = t.elapsed();
    assert_eq!((lib.schema, lib.migrated.len()), (4, 1));
    lib.conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE)").ok();
    let with = size(&db);
    let page: i64 = page_size_of(&lib.conn);
    println!(
        "100k tracks (page {page}): file {:.1} MB without the 5 new indexes, {:.1} MB with = +{:.1} MB (+{:.0} B/track); open + migrate 3 -> 4 with backup: {:?}",
        without as f64 / 1048576.0,
        with as f64 / 1048576.0,
        (with - without) as f64 / 1048576.0,
        (with - without) as f64 / 100_000.0,
        mig
    );
}

// ---- schema 5: duration_ms ------------------------------------------------------------------

#[test]
fn a_schema_4_library_migrates_to_5_with_a_backfill_an_index_swap_and_a_schema_4_build_still_writes_it() {
    let m4: Vec<Migration> = migrations().into_iter().take(4).collect();
    let db = tmp("ms-mig");
    {
        let lib = open_with(&db, build(4), &m4, &MigrateOpts::default()).unwrap();
        let a = add_song(&lib.conn, "With frames", 120.0);
        let b = add_song(&lib.conn, "No rate", 124.0);
        let c = add_song(&lib.conn, "No frames", 126.0);
        lib.conn.execute("UPDATE record SET duration_frames = 13230000, sample_rate = 44100 WHERE id = ?1", [a]).unwrap(); // 300.000 s
        lib.conn.execute("UPDATE record SET duration_frames = 1000, sample_rate = NULL WHERE id = ?1", [b]).unwrap();
        lib.conn.execute("UPDATE record SET duration_frames = NULL, sample_rate = 48000 WHERE id = ?1", [c]).unwrap();
    }
    let copy = db.with_file_name("copy.db"); // on a COPY, as the plan says
    std::fs::copy(&db, &copy).unwrap();
    let before = table_counts(&Connection::open(&copy).unwrap()).unwrap();
    let m5: Vec<Migration> = migrations().into_iter().take(5).collect();
    let lib = open_with(&copy, build(5), &m5, &MigrateOpts::default()).unwrap();
    assert_eq!((lib.schema, lib.migrated.len()), (5, 1));
    assert!(std::fs::read_dir(backup_dir(&copy)).unwrap().count() >= 1, "a backup was taken first");
    let after = table_counts(&lib.conn).unwrap();
    for (t, n) in &before {
        if t == "migration_log" {
            assert_eq!(after[t], n + 1, "the migration is journaled");
        } else {
            assert_eq!(after[t], *n, "{t} keeps its rows");
        }
    }
    let ms = |title: &str| -> Option<i64> { lib.conn.query_row("SELECT duration_ms FROM record WHERE title = ?1", [title], |r| r.get(0)).unwrap() };
    assert_eq!(ms("With frames"), Some(300_000), "backfilled from frames and rate");
    assert_eq!(ms("No rate"), None, "no sample rate: stays NULL");
    assert_eq!(ms("No frames"), None, "no frames: stays NULL");
    assert_eq!(meta_get(&lib.conn, "writer_min").unwrap().as_deref(), Some("3"), "not raised");
    // the Length sort pages by (duration_ms, id), both ways, first page and keyset, no TEMP B-TREE
    for dir in ["", " DESC"] {
        let first = plan_of(&lib.conn, &format!("SELECT id FROM record ORDER BY duration_ms{dir}, id{dir} LIMIT 50"));
        assert!(first.contains("record_length") && !first.contains("TEMP B-TREE"), "{first}");
        let op = if dir.is_empty() { ">" } else { "<" };
        let after = plan_of(&lib.conn, &format!("SELECT id FROM record WHERE (duration_ms, id) {op} (1, 5) ORDER BY duration_ms{dir}, id{dir} LIMIT 50"));
        assert!(after.contains("record_length") && !after.contains("TEMP B-TREE"), "{after}");
    }
    let old_idx: String = lib.conn.query_row("SELECT sql FROM sqlite_master WHERE name = 'record_length'", [], |r| r.get(0)).unwrap();
    assert!(old_idx.contains("duration_ms") && !old_idx.contains("duration_frames"), "{old_idx}");
    drop(lib);
    // a schema-4 build opens the schema-5 library read-write and keeps the index right
    let old = open_with(&copy, build(4), &m4, &MigrateOpts::default()).unwrap();
    assert_eq!(old.access, Access::ReadWrite);
    add_song(&old.conn, "Written by an older build", 130.0);
    let ok: String = old.conn.query_row("PRAGMA integrity_check", [], |r| r.get(0)).unwrap();
    assert_eq!(ok, "ok");
    // a schema-2 build still opens it read-only
    drop(old);
    let m2: Vec<Migration> = migrations().into_iter().take(2).collect();
    assert!(matches!(&open_with(&copy, build(2), &m2, &MigrateOpts::default()).unwrap().access, Access::ReadOnly(_)));
}

#[test]
fn duration_ms_at_100k_tracks_cost_and_migration_time() {
    use std::time::Instant;
    let m4: Vec<Migration> = migrations().into_iter().take(4).collect();
    let db = tmp("ms-100k");
    {
        let mut lib = open_with(&db, build(4), &m4, &MigrateOpts::default()).unwrap();
        let tx = lib.conn.transaction().unwrap();
        {
            let mut r = tx.prepare("INSERT INTO record(uid, title, artist, album, genre, year, duration_frames, sample_rate, play_count, colour, key_index, rating, bpm, created_at, modified_at, rev) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 44100, ?8, ?9, ?10, ?11, ?12, 1, 1, 1)").unwrap();
            for n in 0..100_000i64 {
                r.execute(params![&new_uid()[..], format!("Track title number {n}"), format!("Artist {}", n % 5000), format!("Album {}", n % 9000), ["House", "Techno", "Disco", "Drum & Bass"][(n % 4) as usize], 1990 + n % 35, 8_000_000 + (n * 7919) % 6_000_000, n % 40, n % 9, n % 24, n % 6, 100.0 + (n % 80) as f64]).unwrap();
            }
        }
        tx.commit().unwrap();
        lib.conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE)").ok();
    }
    let size = |p: &Path| std::fs::metadata(p).map(|m| m.len()).unwrap_or(0);
    let without = size(&db);
    let t = Instant::now();
    let m5: Vec<Migration> = migrations().into_iter().take(5).collect();
    let lib = open_with(&db, build(5), &m5, &MigrateOpts::default()).unwrap(); // backup first, then 4 -> 5
    let mig = t.elapsed();
    assert_eq!((lib.schema, lib.migrated.len()), (5, 1));
    lib.conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE)").ok();
    let filled: i64 = lib.conn.query_row("SELECT count(*) FROM record WHERE duration_ms IS NOT NULL", [], |r| r.get(0)).unwrap();
    assert_eq!(filled, 100_000);
    println!(
        "100k tracks (page {}): file {:.1} MB at schema 4, {:.1} MB at schema 5 (+{:.1} MB: the column, and the new index replacing the old); open + migrate 4 -> 5 with backup and the backfill of 100k rows: {:?}",
        page_size_of(&lib.conn),
        without as f64 / 1048576.0,
        size(&db) as f64 / 1048576.0,
        (size(&db) as f64 - without as f64) / 1048576.0,
        mig
    );
}
include!("tests_schema6.rs");
include!("tests_schema6b.rs");
