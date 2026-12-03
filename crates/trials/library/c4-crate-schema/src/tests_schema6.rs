// ---- schema 6: foreign-key child indexes (included from tests.rs) ---------------------------------

const FK_INDEXES: [&str; 10] = [
    "origin_raw",
    "grid_anchors",
    "record_fuzzy_fp",
    "analysis_result_blob",
    "section_history_payload",
    "import_run_report",
    "recording_track_track",
    "clip_rendered",
    "sound_info_clip_of",
    "origin_import_run",
];

/// Foreign-key child columns (table.column -> parent) with no index that starts with that column (the rowid alias
/// and a WITHOUT ROWID primary key count as indexes).
fn unindexed_foreign_keys(c: &Connection) -> Vec<String> {
    let tables: Vec<String> = c
        .prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(|x| x.unwrap())
        .collect();
    let mut out = Vec::new();
    for t in tables {
        let fks: Vec<(String, String)> = c
            .prepare(&format!("SELECT \"from\", \"table\" FROM pragma_foreign_key_list('{t}')"))
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .map(|x| x.unwrap())
            .collect();
        for (col, parent) in fks {
            let mut ok = false;
            let idx: Vec<String> = c.prepare(&format!("SELECT name FROM pragma_index_list('{t}')")).unwrap().query_map([], |r| r.get(0)).unwrap().map(|x| x.unwrap()).collect();
            for i in idx {
                let first: Option<String> = c.query_row(&format!("SELECT name FROM pragma_index_info('{i}') WHERE seqno = 0"), [], |r| r.get(0)).ok();
                if first.as_deref() == Some(col.as_str()) {
                    ok = true;
                }
            }
            // an INTEGER PRIMARY KEY column is the rowid
            let pk_rowid: i64 = c.query_row(&format!("SELECT count(*) FROM pragma_table_info('{t}') WHERE name = '{col}' AND pk = 1 AND type = 'INTEGER'"), [], |r| r.get(0)).unwrap();
            let pk_count: i64 = c.query_row(&format!("SELECT count(*) FROM pragma_table_info('{t}') WHERE pk > 0"), [], |r| r.get(0)).unwrap();
            if pk_rowid == 1 && pk_count == 1 {
                ok = true;
            }
            if !ok {
                out.push(format!("{t}.{col} -> {parent}"));
            }
        }
    }
    out.sort();
    out
}

#[test]
fn every_foreign_key_child_column_has_an_index_after_schema_6() {
    let db = tmp("fk-audit");
    let lib = open(&db).unwrap();
    for i in FK_INDEXES {
        let n: i64 = lib.conn.query_row("SELECT count(*) FROM sqlite_master WHERE type = 'index' AND name = ?1", [i], |r| r.get(0)).unwrap();
        assert_eq!(n, 1, "{i}");
    }
    let left = unindexed_foreign_keys(&lib.conn);
    println!("foreign keys without an index after schema 6: {left:?}");
    assert!(left.is_empty(), "unindexed foreign keys: {left:?}");
}

#[test]
fn a_schema_5_library_migrates_to_6_keeps_every_row_and_an_older_build_still_writes_it() {
    let m5: Vec<Migration> = migrations().into_iter().take(5).collect();
    let db = tmp("fk-mig");
    {
        let lib = open_with(&db, build(5), &m5, &MigrateOpts::default()).unwrap();
        add_song(&lib.conn, "Old Song", 120.0);
        add_song(&lib.conn, "Another", 124.0);
    }
    let copy = db.with_file_name("copy.db"); // on a COPY, as the plan says
    std::fs::copy(&db, &copy).unwrap();
    let before = table_counts(&Connection::open(&copy).unwrap()).unwrap();
    let lib = open(&copy).unwrap();
    assert_eq!((lib.schema, lib.migrated.len()), (6, 1));
    assert!(std::fs::read_dir(backup_dir(&copy)).unwrap().count() >= 1, "a backup was taken first");
    let after = table_counts(&lib.conn).unwrap();
    for (t, n) in &before {
        if t == "migration_log" {
            assert_eq!(after[t], n + 1, "the migration is journaled");
        } else {
            assert_eq!(after[t], *n, "{t} keeps its rows");
        }
    }
    assert_eq!(meta_get(&lib.conn, "writer_min").unwrap().as_deref(), Some("3"), "not raised");
    for i in FK_INDEXES {
        let n: i64 = lib.conn.query_row("SELECT count(*) FROM sqlite_master WHERE type = 'index' AND name = ?1", [i], |r| r.get(0)).unwrap();
        assert_eq!(n, 1, "{i}");
    }
    drop(lib);
    let old = open_with(&copy, build(5), &m5, &MigrateOpts::default()).unwrap();
    assert_eq!(old.access, Access::ReadWrite);
    add_song(&old.conn, "Written by an older build", 130.0);
    let ok: String = old.conn.query_row("PRAGMA integrity_check", [], |r| r.get(0)).unwrap();
    assert_eq!(ok, "ok");
    drop(old);
    let m2: Vec<Migration> = migrations().into_iter().take(2).collect();
    assert!(matches!(&open_with(&copy, build(2), &m2, &MigrateOpts::default()).unwrap().access, Access::ReadOnly(_)));
}

/// 100k songs with a raw entry and a grid-anchors blob each, plus orphan blobs, at schema 5 (no child indexes);
/// then the same file three ways and the time to delete the orphans with foreign_keys = ON.
#[test]
fn deleting_blobs_with_foreign_keys_on_is_fast_with_the_new_indexes_and_the_size_cost_at_100k() {
    use std::time::Instant;
    let m5: Vec<Migration> = migrations().into_iter().take(5).collect();
    let db = tmp("fk-100k");
    let size = |p: &Path| std::fs::metadata(p).map(|m| m.len()).unwrap_or(0);
    {
        let mut lib = open_with(&db, build(5), &m5, &MigrateOpts::default()).unwrap();
        let tx = lib.conn.transaction().unwrap();
        {
            let mut r = tx.prepare("INSERT INTO record(uid, title, created_at, modified_at, rev) VALUES (?1, ?2, 1, 1, 1)").unwrap();
            let mut b = tx.prepare("INSERT INTO blob(hash, kind, size, first_seen, rev) VALUES (?1, ?2, 100, 1, 1)").unwrap();
            let mut o = tx.prepare("INSERT INTO origin(record, target, import_run, source_app, raw, modified_at, rev) VALUES (?1, 'grid', NULL, 'test', ?2, 1, 1)").unwrap();
            let mut g = tx.prepare("INSERT INTO grid(record, kind, bpm, anchor_count, anchors, first_frame, modified_at, rev) VALUES (?1, 'variable', 120.0, 2, ?2, 0, 1, 1)").unwrap();
            for n in 0..100_000i64 {
                r.execute(params![&new_uid()[..], format!("Song {n}")]).unwrap();
                let id = n + 1;
                let raw = blake_like(format!("raw{n}").as_bytes());
                let anc = blake_like(format!("anc{n}").as_bytes());
                b.execute(params![&raw, "raw_import"]).unwrap();
                b.execute(params![&anc, "grid_anchors"]).unwrap();
                o.execute(params![id, &raw]).unwrap();
                g.execute(params![id, &anc]).unwrap();
            }
            for n in 0..200i64 {
                b.execute(params![blake_like(format!("orphan{n}").as_bytes()), "orphan"]).unwrap();
            }
        }
        tx.commit().unwrap();
        lib.conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE)").ok();
    }
    let a = db.with_file_name("a-none.db");
    let b = db.with_file_name("b-partial.db");
    let c = db.with_file_name("c-plain.db");
    std::fs::copy(&db, &a).unwrap();
    std::fs::copy(&db, &b).unwrap();
    std::fs::copy(&db, &c).unwrap();
    let base = size(&a);
    let t = Instant::now();
    drop(open(&b).unwrap()); // the migration: partial indexes
    let mig = t.elapsed();
    {
        let w = Connection::open(&c).unwrap();
        w.execute_batch(
            "CREATE INDEX x1 ON origin(raw); CREATE INDEX x2 ON grid(anchors); CREATE INDEX x3 ON record(fuzzy_fp); CREATE INDEX x4 ON analysis(result_blob);
             CREATE INDEX x5 ON section_history(payload_blob); CREATE INDEX x6 ON import_run(report); CREATE INDEX x7 ON recording_track(track);
             CREATE INDEX x8 ON clip(rendered); CREATE INDEX x9 ON sound_info(clip_of); CREATE INDEX x10 ON origin(import_run, record, target);",
        )
        .unwrap();
        w.execute_batch("PRAGMA wal_checkpoint(TRUNCATE)").ok();
    }
    for p in [&b, &c] {
        Connection::open(p).unwrap().execute_batch("PRAGMA wal_checkpoint(TRUNCATE)").ok();
    }
    let time_deletes = |p: &Path| -> f64 {
        let mut w = Connection::open(p).unwrap();
        apply_settings(&w, true).unwrap(); // foreign_keys = ON
        let hashes: Vec<Vec<u8>> = w.prepare("SELECT hash FROM blob WHERE kind = 'orphan'").unwrap().query_map([], |r| r.get(0)).unwrap().map(|x| x.unwrap()).collect();
        assert_eq!(hashes.len(), 200);
        let t = Instant::now();
        let tx = w.transaction().unwrap();
        for h in &hashes {
            tx.execute("DELETE FROM blob WHERE hash = ?1", [h]).unwrap();
        }
        tx.commit().unwrap();
        t.elapsed().as_secs_f64() * 1000.0
    };
    let (ta, tb, tc) = (time_deletes(&a), time_deletes(&b), time_deletes(&c));
    println!(
        "delete 200 blobs, foreign_keys ON, 100k songs: no indexes {:.0} ms ({:.1} ms each), partial indexes (schema 6) {:.0} ms ({:.2} ms each), plain indexes {:.0} ms ({:.2} ms each)",
        ta,
        ta / 200.0,
        tb,
        tb / 200.0,
        tc,
        tc / 200.0
    );
    println!(
        "100k songs (page 16384): file {:.1} MB at schema 5; with the schema-6 partial indexes {:.1} MB (+{:.1} MB); with plain indexes {:.1} MB (+{:.1} MB); open + migrate 5 -> 6 with backup: {:?}",
        base as f64 / 1048576.0,
        size(&b) as f64 / 1048576.0,
        (size(&b) as f64 - base as f64) / 1048576.0,
        size(&c) as f64 / 1048576.0,
        (size(&c) as f64 - base as f64) / 1048576.0,
        mig
    );
    assert!(tb * 10.0 < ta, "the partial indexes are not used by the foreign-key check: {tb:.0} ms vs {ta:.0} ms without");
}
