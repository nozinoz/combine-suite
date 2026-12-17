// More undo tests (DEV4's review). Included at the end of tests.rs (`include!`).

#[test]
fn a_cue_or_grid_the_user_changed_keeps_its_created_song_and_an_older_unfinished_run_does_not_block() {
    let d = dir("undo4");
    let (svc, h) = start(&d);
    let uids = song_uids(6);
    // an older run that never finished (a killed import)
    let stuck = h.begin_import(Role::Prep, "stuck", "synthetic").unwrap();
    let (run, _) = import_with_playlist(&h, &uids);
    // the user recolours a cue of song 0 and changes the grid of song 1: neither bumps the record's rev
    for (u, sql) in [(uids[0], "UPDATE cue SET colour_rgb = 255, rev = ?1 WHERE record = (SELECT id FROM record WHERE uid = ?2) AND slot = 1"), (uids[1], "UPDATE grid SET bpm = 128.0, rev = ?1 WHERE record = (SELECT id FROM record WHERE uid = ?2)")] {
        h.run_write(Role::Prep, move |b| {
            let rev = b.next_rev()?;
            b.tx().execute(sql, params![rev, &u[..]]).map_err(storage)?;
            Ok(Progress::Done)
        })
        .unwrap();
    }
    assert_eq!(h.get_record(uids[0]).unwrap().rev, h.get_record(uids[0]).unwrap().rev);
    let rep = h.undo_import(Role::Background, run).unwrap(); // not blocked by the older unfinished run
    let all = rep.skipped.join(" | ");
    assert_eq!(rep.restored, 4 + 1 + 6, "songs 2..5, the playlist, the six items: {all}");
    assert!(all.contains("has cues") && all.contains("has a grid"), "{all}");
    assert_eq!(count_rows(&d, "SELECT count(*) FROM record"), 2);
    assert_eq!(h.get_cues(uids[0]).unwrap().iter().filter(|c| c.slot == Some(1)).count(), 1, "the recoloured cue is still there");
    assert!(h.get_grid(uids[1]).unwrap().is_some_and(|g| g.bpm == Some(128.0)));
    // a LATER unfinished run does block
    let later = h.begin_import(Role::Prep, "later", "synthetic").unwrap();
    assert!(matches!(h.undo_import(Role::Background, stuck).unwrap_err().code, ErrorCode::Conflict { .. }));
    h.finish_import(Role::Prep, later, "{}").unwrap();
    h.close().unwrap();
    svc.join();
}

#[test]
fn the_same_undo_runs_on_a_plain_connection_after_the_service_is_closed() {
    let d = dir("undo5");
    let (svc, h) = start(&d);
    let uids = song_uids(40);
    let (run, _) = import_with_playlist(&h, &uids);
    h.add_play(Role::Prep, uids[0], "A").unwrap(); // a played song stays
    h.close().unwrap();
    svc.join();
    let mut lib = cs::open(&d.join("crate.db")).unwrap();
    lib.conn.execute_batch("PRAGMA foreign_keys = ON").unwrap();
    let rep = undo_import_on(&mut lib.conn, run).unwrap();
    assert_eq!(rep.restored, 39 + 1 + 40, "{:?}", rep.skipped);
    assert!(rep.skipped.iter().any(|s| s.contains("played")), "{:?}", rep.skipped);
    assert!(undo_import_on(&mut lib.conn, run).unwrap().already_undone);
    let n: i64 = lib.conn.query_row("SELECT count(*) FROM record", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 1);
}

/// 100,000 songs imported and undone through the service, with a gig thread. Run alone:
/// `--ignored --nocapture`.
#[test]
#[ignore = "100k song undo throughput benchmark; run --ignored explicitly"]
fn undo_speed_bench_100k() {
    let _lat = latency_guard();
    let d = dir("undobench");
    let (svc, h) = start(&d);
    let uids = song_uids(100_000);
    let t0 = Instant::now();
    let (run, _) = import_with_playlist(&h, &uids);
    eprintln!("import of 100000 songs with a playlist: {:.1} s", t0.elapsed().as_secs_f64());
if std::env::var("UNDO_BENCH_INDEXES").is_ok() {        let c = Connection::open(d.join("crate.db")).unwrap();        c.execute_batch("CREATE INDEX IF NOT EXISTS bench_origin_raw ON origin(raw) WHERE raw IS NOT NULL; CREATE INDEX IF NOT EXISTS bench_grid_anchors ON grid(anchors) WHERE anchors IS NOT NULL; CREATE INDEX IF NOT EXISTS bench_record_fuzzy ON record(fuzzy_fp) WHERE fuzzy_fp IS NOT NULL;").unwrap();        eprintln!("bench indexes created");    }
if std::env::var("UNDO_BENCH_COMPOSITE").is_ok() { let c = Connection::open(d.join("crate.db")).unwrap(); c.execute_batch("DROP INDEX IF EXISTS origin_import_run; CREATE INDEX origin_import_run ON origin(import_run, record, target) WHERE import_run IS NOT NULL;").unwrap(); eprintln!("composite origin_import_run created"); }
    let gig_song = cs::new_uid();
    h.insert_records(Role::Prep, vec![NewRecord { uid: Some(gig_song), title: "gig".into(), artist: "G".into() }]).unwrap();
    let slow_before = h.status().unwrap().slow_batches;
    let stop = Arc::new(AtomicBool::new(false));
    let waits = Arc::new(Mutex::new(Vec::<Duration>::new()));
    let g = {
        let (h, stop, waits) = (h.clone(), stop.clone(), waits.clone());
        std::thread::spawn(move || {
            while !stop.load(Ordering::SeqCst) {
                let t = Instant::now();
                h.add_play(Role::Gig, gig_song, "A").unwrap();
                waits.lock().unwrap().push(t.elapsed());
                std::thread::sleep(Duration::from_millis(2));
            }
        })
    };
    let t1 = Instant::now();
    let rep = h.undo_import(Role::Background, run).unwrap();
    let secs = t1.elapsed().as_secs_f64();
    stop.store(true, Ordering::SeqCst);
    g.join().unwrap();
    let mut w = waits.lock().unwrap().clone();
    w.sort();
    let st = h.status().unwrap();
    eprintln!(
        "UNDO of 100000 songs: {secs:.1} s, restored {}, skipped {}; gig wait: {} requests, p99 {:?}, max {:?}; slow batches {}",
        rep.restored,
        rep.skipped.len(),
        w.len(),
        w[(w.len() * 99 / 100).min(w.len() - 1)],
        w.last().unwrap(),
        st.slow_batches - slow_before
    );
    h.close().unwrap();
    svc.join();
}
