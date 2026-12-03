// ---- schema 6: the origin(import_run, record, target) composite (included from tests.rs) ---------------------

fn plan_text(c: &Connection, sql: &str) -> String {
    let mut st = c.prepare(&format!("EXPLAIN QUERY PLAN {sql}")).unwrap();
    st.query_map([], |r| r.get::<_, String>(3)).unwrap().map(|x| x.unwrap()).collect::<Vec<_>>().join(" | ")
}

#[test]
fn undos_origin_delete_is_point_selective_and_never_scans_a_runs_rows() {
    let db = tmp("origin-plan");
    let lib = open(&db).unwrap();
    // the three statement shapes undo uses (merge/undo: fields, cues and items with a parameter target; grids with a literal)
    for sql in [
        "DELETE FROM origin WHERE import_run = 1 AND record = 2 AND target = 'field:title'",
        "DELETE FROM origin WHERE import_run = 1 AND record = 2 AND target = 'grid'",
        "DELETE FROM origin WHERE import_run = 1 AND record = 2 AND target = 'cue:00ff'",
        "DELETE FROM origin WHERE import_run = 1 AND record = 2 AND target = 'playlist_item:7'",
    ] {
        let p = plan_text(&lib.conn, sql);
        assert!(p.contains("origin_import_run") || p.contains("origin_record"), "{p}");
        assert!(!p.contains("SCAN"), "never a scan of the run's rows: {p}");
        assert!(p.contains("import_run=? AND record=?") || p.contains("record=? AND target=?"), "all of the equalities are used: {p}");
    }
    // counting a run's origin rows and the foreign-key lookup use the leftmost column
    let p = plan_text(&lib.conn, "SELECT count(*) FROM origin WHERE import_run = 1");
    assert!(p.contains("origin_import_run") && !p.contains("SCAN"), "{p}");
}

/// 100k origin rows that all belong to ONE run (as in a real import), at schema 5 and at schema 6: undo-style
/// deletes stay fast, and deleting a run row with foreign_keys ON uses the index instead of scanning the origin table.
#[test]
fn origin_deletes_and_run_deletes_at_100k_with_the_composite_index() {
    use std::time::Instant;
    let m5: Vec<Migration> = migrations().into_iter().take(5).collect();
    let db = tmp("origin-100k");
    let size = |p: &Path| std::fs::metadata(p).map(|m| m.len()).unwrap_or(0);
    {
        let mut lib = open_with(&db, build(5), &m5, &MigrateOpts::default()).unwrap();
        let tx = lib.conn.transaction().unwrap();
        for n in [1i64, 2] {
            tx.execute("INSERT INTO import_run(uid, source_app, started, rev) VALUES (?1, 'rekordbox-xml', ?2, 1)", params![&new_uid()[..], n]).unwrap();
        }
        {
            let mut r = tx.prepare("INSERT INTO record(uid, title, created_at, modified_at, rev) VALUES (?1, ?2, 1, 1, 1)").unwrap();
            let mut o = tx.prepare("INSERT INTO origin(record, target, import_run, source_app, modified_at, rev) VALUES (?1, ?2, 1, 'rekordbox-xml', 1, 1)").unwrap();
            for n in 0..100_000i64 {
                r.execute(params![&new_uid()[..], format!("Song {n}")]).unwrap();
                let id = n + 1;
                o.execute(params![id, "grid"]).unwrap();
                o.execute(params![id, "field:title"]).unwrap();
            }
        }
        tx.commit().unwrap();
        lib.conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE)").ok();
    }
    let a = db.with_file_name("a-schema5.db");
    let b = db.with_file_name("b-schema6.db");
    std::fs::copy(&db, &a).unwrap();
    std::fs::copy(&db, &b).unwrap();
    let base = size(&a);
    let t = Instant::now();
    drop(open(&b).unwrap()); // 5 -> 6
    let mig = t.elapsed();
    Connection::open(&b).unwrap().execute_batch("PRAGMA wal_checkpoint(TRUNCATE)").ok();
    let timed = |p: &Path| -> (f64, f64, f64) {
        let mut w = Connection::open(p).unwrap();
        apply_settings(&w, true).unwrap(); // foreign_keys = ON
        // undo-style deletes of one record's origin rows
        let t = Instant::now();
        {
            let tx = w.transaction().unwrap();
            for rec in 1..=2000i64 {
                tx.execute("DELETE FROM origin WHERE import_run = ?1 AND record = ?2 AND target = ?3", params![1, rec, "grid"]).unwrap();
            }
            tx.commit().unwrap();
        }
        let undo_ms = t.elapsed().as_secs_f64() * 1000.0;
        // deleting a run that no origin row points at: the foreign-key check must not scan origin
        let t = Instant::now();
        w.execute("DELETE FROM import_run WHERE id = 2", []).unwrap();
        let run_ms = t.elapsed().as_secs_f64() * 1000.0;
        // counting a run's rows
        let t = Instant::now();
        let n: i64 = w.query_row("SELECT count(*) FROM origin WHERE import_run = 1", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 200_000 - 2000);
        (undo_ms, run_ms, t.elapsed().as_secs_f64() * 1000.0)
    };
    let (ua, ra, ca) = timed(&a);
    let (ub, rb, cb) = timed(&b);
    println!("100k songs, 200k origin rows of ONE run, foreign_keys ON; schema 5 (no index) vs schema 6 (composite):");
    println!("  2000 undo-style origin deletes: {ua:.0} ms vs {ub:.0} ms");
    println!("  delete an unreferenced import_run row: {ra:.1} ms vs {rb:.2} ms");
    println!("  count a run's origin rows: {ca:.0} ms vs {cb:.0} ms");
    println!(
        "  file {:.1} MB at schema 5 -> {:.1} MB at schema 6 (+{:.1} MB for the composite index on 200k origin rows); open + migrate 5 -> 6 with backup: {:?}",
        base as f64 / 1048576.0,
        size(&b) as f64 / 1048576.0,
        (size(&b) as f64 - base as f64) / 1048576.0,
        mig
    );
    assert!(ub < 1000.0, "2000 undo deletes took {ub:.0} ms with the composite index");
    assert!(rb * 10.0 < ra, "deleting a run row still scans origin: {rb:.1} ms vs {ra:.1} ms without the index");
}
