// Tests of undo_import and list_import_runs. Included at the end of tests.rs (`include!`).

fn count_rows(d: &Path, sql: &str) -> i64 {
    Connection::open(d.join("crate.db")).unwrap().query_row(sql, [], |x| x.get(0)).unwrap()
}

fn raw_entry(i: usize) -> Vec<u8> {
    format!("<ENTRY TITLE=\"Some Song {i}\" ARTIST=\"Some Artist\"><INFO GENRE=\"House\" LABEL=\"Lab\"/><TEMPO BPM=\"124.0\"/></ENTRY>").into_bytes()
}

/// Import `uids` as one run with a raw entry each and a playlist made inside the run; returns the run.
fn import_with_playlist(h: &LibraryHandle, uids: &[Uid]) -> (i64, i64) {
    let run = h.begin_import(Role::Prep, "t", "synthetic").unwrap();
    for chunk in uids.chunks(500) {
        let recs: Vec<ImportRecord> = chunk
            .iter()
            .map(|u| {
                let i = u64::from_be_bytes(u[..8].try_into().unwrap()) as usize - 1;
                let mut r = irec(i);
                r.uid = Some(*u);
                r.raw = raw_entry(i);
                r.grid.as_mut().unwrap().anchors = vec![(0, 120.0), (44_100, 121.0)];
                r
            })
            .collect();
        h.import_records(Role::Prep, run, recs).unwrap();
    }
    let pl = h.create_playlist_in_run(Role::Prep, Some(run), None, "From the import", PlaylistKind::List, None).unwrap();
    h.add_playlist_items_in_run(Role::Prep, Some(run), pl, uids.to_vec()).unwrap();
    h.finish_import(Role::Prep, run, "{\"created\":1}").unwrap();
    (run, pl)
}

#[test]
fn undoing_a_service_import_removes_everything_it_made_and_a_second_call_changes_nothing() {
    let d = dir("undo1");
    let (svc, h) = start(&d);
    let uids = song_uids(120);
    let (run, _pl) = import_with_playlist(&h, &uids);
    assert_eq!(count_rows(&d, "SELECT count(*) FROM record"), 120);
    assert!(count_rows(&d, "SELECT count(*) FROM blob") >= 120 && count_rows(&d, "SELECT count(*) FROM blob_content") >= 120);
    let runs = h.list_import_runs().unwrap();
    assert_eq!((runs.len(), runs[0].id, runs[0].undo_state.as_str()), (1, run, "available"));
    assert_eq!(runs[0].report_json.as_deref(), Some("{\"created\":1}"));
    assert!(runs[0].undo_rows >= 120 + 1 + 120, "ops 6, 4 and 5 are held");
    let rep = h.undo_import(Role::Background, run).unwrap();
    assert!(rep.skipped.is_empty(), "{:?}", rep.skipped);
    assert_eq!(rep.restored, 120 + 1 + 120, "songs, the playlist and its items");
    for t in ["record", "cue", "grid", "record_path", "origin", "playlist", "playlist_item", "blob", "blob_content", "import_undo_row"] {
        assert_eq!(count_rows(&d, &format!("SELECT count(*) FROM {t}")), 0, "{t} is empty after the undo");
    }
    let runs = h.list_import_runs().unwrap();
    assert_eq!((runs[0].undo_state.as_str(), runs[0].undo_rows), ("used", 0));
    let again = h.undo_import(Role::Background, run).unwrap();
    assert_eq!((again.already_undone, again.restored), (true, 0));
    assert_eq!(h.status().unwrap().records, 0);
    assert!(h.undo_import(Role::Background, 999).is_err());
    h.close().unwrap();
    svc.join();
}

#[test]
fn songs_the_user_touched_are_kept_with_the_reason_and_a_shared_blob_stays() {
    let d = dir("undo2");
    let (svc, h) = start(&d);
    let uids = song_uids(8);
    // two songs carry the SAME raw entry: their blob is shared
    let run = h.begin_import(Role::Prep, "t", "synthetic").unwrap();
    let recs: Vec<ImportRecord> = uids
        .iter()
        .map(|u| {
            let i = u64::from_be_bytes(u[..8].try_into().unwrap()) as usize - 1;
            let mut r = irec(i);
            r.uid = Some(*u);
            r.raw = if i < 2 { raw_entry(0) } else { raw_entry(i) };
            r
        })
        .collect();
    h.import_records(Role::Prep, run, recs).unwrap();
    h.finish_import(Role::Prep, run, "{}").unwrap();
    // touch songs after the import: edit, tag, play, put in a user playlist, hide
    edit_one(&h, uids[2], Field::Title, FieldValue::Text("Mine".into()));
    let g = h.create_tag_group(Role::Prep, "G", false).unwrap();
    let t = h.create_tag(Role::Prep, g, "T", None).unwrap();
    h.tag_records(Role::Prep, t, vec![uids[3]]).unwrap();
    h.add_play(Role::Prep, uids[4], "A").unwrap();
    let mine = h.create_playlist(Role::Prep, None, "Mine", PlaylistKind::List, None).unwrap();
    h.add_playlist_items(Role::Prep, mine, vec![uids[5]]).unwrap();
    h.set_hidden(Role::Prep, vec![uids[6]], true).unwrap();
    // song 0 is kept too (edited), song 1 shares its raw entry and is NOT touched
    edit_one(&h, uids[0], Field::Year, FieldValue::Int(2000));
    let rep = h.undo_import(Role::Background, run).unwrap();
    let all = rep.skipped.join(" | ");
    assert_eq!(rep.restored, 2, "songs 1 and 7 had nothing of the user on them: {all}");
    assert_eq!(rep.skipped.len(), 6, "{all}");
    for why in ["edited", "tagged", "played", "in a playlist the import did not make", "hidden"] {
        assert!(all.contains(why), "the reason '{why}' is listed: {all}");
    }
    assert_eq!(count_rows(&d, "SELECT count(*) FROM record"), 6);
    // the raw entry shared by song 1 (undone) and song 0 (kept) is still there and readable
    let c = Connection::open(d.join("crate.db")).unwrap();
    let h0: Vec<u8> = c.query_row("SELECT o.raw FROM origin o JOIN record r ON r.id = o.record WHERE r.uid = ?1 AND o.target = 'raw'", [&uids[0][..]], |x| x.get(0)).unwrap();
    assert_eq!(cs::get_blob_content(&c, &h0).unwrap().unwrap(), raw_entry(0));
    // the kept songs keep their cues and grids; the run is finished
    assert_eq!(h.get_cues(uids[2]).unwrap().len(), 3);
    assert_eq!(h.list_import_runs().unwrap()[0].undo_state, "used");
    drop(c);
    h.close().unwrap();
    svc.join();
}

#[test]
fn undo_waits_while_another_import_runs_and_expired_or_missing_undo_data_is_explained() {
    let d = dir("undo3");
    let (svc, h) = start(&d);
    let uids = song_uids(6);
    let (run, _) = import_with_playlist(&h, &uids);
    let running = h.begin_import(Role::Prep, "second", "synthetic").unwrap();
    let e = h.undo_import(Role::Background, run).unwrap_err();
    assert!(matches!(e.code, ErrorCode::Conflict { .. }), "{e:?}");
    assert_eq!(h.status().unwrap().records, 6, "nothing was undone");
    h.finish_import(Role::Prep, running, "{}").unwrap();
    assert!(h.undo_import(Role::Background, run).is_ok());
    // five more finished runs expire the oldest undo data; undoing an expired run says to use the backup
    let oldest = h.begin_import(Role::Prep, "o", "synthetic").unwrap();
    h.finish_import(Role::Prep, oldest, "{}").unwrap();
    for _ in 0..5 {
        let r = h.begin_import(Role::Prep, "x", "synthetic").unwrap();
        h.finish_import(Role::Prep, r, "{}").unwrap();
    }
    let e = h.undo_import(Role::Background, oldest).unwrap_err();
    assert!(e.plain.contains("restore its backup"), "{}", e.plain);
    // a run with no undo data at all
    Connection::open(d.join("crate.db")).unwrap().execute("UPDATE import_run SET undo_state = 'none' WHERE id = ?1", [running]).unwrap();
    assert!(h.undo_import(Role::Background, running).unwrap_err().plain.contains("no undo data"));
    // performance mode refuses
    h.set_performance_mode(true).unwrap();
    assert_eq!(h.undo_import(Role::Background, run).unwrap_err().code, ErrorCode::PerformanceMode);
    h.set_performance_mode(false).unwrap();
    h.close().unwrap();
    svc.join();
}

#[test]
fn undoing_a_5000_song_import_keeps_the_gig_wait_under_budget() {
    let _lat = latency_guard();
    let d = dir("undolat");
    let (svc, h) = start(&d);
    let uids = song_uids(5000);
    let (run, _) = import_with_playlist(&h, &uids);
    let slow_before = h.status().unwrap().slow_batches;
    let stop = Arc::new(AtomicBool::new(false));
    let waits = Arc::new(Mutex::new(Vec::<Duration>::new()));
    let gig_song = cs::new_uid();
    h.insert_records(Role::Prep, vec![NewRecord { uid: Some(gig_song), title: "gig".into(), artist: "G".into() }]).unwrap();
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
    let t0 = Instant::now();
    let rep = h.undo_import(Role::Background, run).unwrap();
    let secs = t0.elapsed().as_secs_f64();
    stop.store(true, Ordering::SeqCst);
    g.join().unwrap();
    assert!(rep.skipped.is_empty(), "{:?}", rep.skipped.iter().take(3).collect::<Vec<_>>());
    assert_eq!(rep.restored, 5000 + 1 + 5000);
    assert_eq!(h.status().unwrap().records, 1, "only the gig song is left");
    let mut w = waits.lock().unwrap().clone();
    w.sort();
    let p99 = w[(w.len() * 99 / 100).min(w.len() - 1)];
    let st = h.status().unwrap();
    eprintln!("gig wait during a 5000-song undo ({secs:.1} s): {} requests, p99 {:?}, max {:?}, slow batches {}", w.len(), p99, w.last().unwrap(), st.slow_batches - slow_before);
    assert!(p99 < Duration::from_millis(50), "p99 {p99:?}");
    // about 2000 batches: under 1 % over 25 ms (10-row batches gave 90, 5-row batches gave 7)
    assert!(st.slow_batches - slow_before <= 20, "slow batches {}", st.slow_batches - slow_before);
    h.close().unwrap();
    svc.join();
}
