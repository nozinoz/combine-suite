// Undo statements must use the indexes that make them cheap. Included at the end of tests.rs (`include!`).

/// With schema 6 `origin` has an index on import_run alone (every origin row of a run has the same
/// value): a delete that names import_run, record and target must still walk (record, target), or an
/// undo of a big run scans the whole run for every row it removes (measured: 100k undo 236 s on schema 5
/// with the blob indexes, 1130 s on schema 6).
#[test]
fn the_undo_deletes_of_origin_rows_walk_the_record_target_index_not_the_import_run_index() {
    let d = dir("undoplan");
    let (svc, h) = start(&d);
    h.close().unwrap();
    svc.join();
    let c = Connection::open(d.join("crate.db")).unwrap();
    for sql in [
        "DELETE FROM origin WHERE +import_run = 1 AND record = 2 AND target = 'x'",
        "DELETE FROM origin WHERE import_run = 1 AND record = 2 AND target = 'x'",
    ] {
        let plan: Vec<String> = c
            .prepare(&format!("EXPLAIN QUERY PLAN {sql}"))
            .unwrap()
            .query_map([], |r| r.get::<_, String>(3))
            .unwrap()
            .map(|x| x.unwrap())
            .collect();
        eprintln!("{sql}\n   {plan:?}");
        if sql.contains("+import_run") {
            assert!(plan.iter().any(|p| p.contains("origin_record")), "the plan of the hinted statement: {plan:?}");
        } else {
            // the statement undo.rs really runs: an index that names record as well as import_run
            // (the composite origin_import_run(import_run, record, target)) or origin_record
            let sel = plan.iter().any(|p| p.contains("record=?"));
            assert!(sel, "undo's origin delete is not point-selective (schema 6 needs the composite origin_import_run): {plan:?}");
        }
    }
}
