// Tests of the 0.0.2 edit calls. Included at the end of tests.rs (`include!`), so the helpers there are in scope.

fn edit_one(h: &LibraryHandle, uid: Uid, f: Field, v: FieldValue) -> EditSaved {
    h.edit_fields(Role::Prep, uid, None, vec![FieldEdit { field: f, value: v }]).unwrap()
}

#[test]
fn edit_fields_is_one_guarded_write_with_previous_values_edited_fields_search_and_no_undo_row() {
    let d = dir("edit");
    let (svc, h) = start(&d);
    let run = h.begin_import(Role::Prep, "t", "synthetic").unwrap();
    let uid = cs::new_uid();
    let mut r = irec(1);
    r.uid = Some(uid);
    r.title = "Original Title".into();
    h.import_records(Role::Prep, run, vec![r]).unwrap();
    h.finish_import(Role::Prep, run, "{}").unwrap();
    let rev0 = h.get_record(uid).unwrap().rev;
    let undo_rows = || -> i64 { Connection::open(d.join("crate.db")).unwrap().query_row("SELECT count(*) FROM import_undo_row", [], |x| x.get(0)).unwrap() };
    let before_undo = undo_rows();
    // several fields in one call, one rev, previous values come back
    let e = h
        .edit_fields(
            Role::Prep,
            uid,
            Some(rev0),
            vec![
                FieldEdit { field: Field::Title, value: FieldValue::Text("Brand New Title".into()) },
                FieldEdit { field: Field::Year, value: FieldValue::Int(1999) },
                FieldEdit { field: Field::Rating, value: FieldValue::Int(4) },
            ],
        )
        .unwrap();
    assert_eq!(e.saved.count, 1);
    assert!(e.saved.rev > rev0 && h.get_record(uid).unwrap().rev == e.saved.rev, "one rev, above the import");
    assert!(e.previous.contains(&FieldEdit { field: Field::Title, value: FieldValue::Text("Original Title".into()) }));
    // the old rev is now stale: refused, nothing written
    let stale = h.edit_fields(Role::Prep, uid, Some(rev0), vec![FieldEdit { field: Field::Title, value: FieldValue::Text("X".into()) }]).unwrap_err();
    assert_eq!(stale.code, ErrorCode::Conflict { current_rev: e.saved.rev });
    // edited_fields: the tag fields only (title, year), once each; rating is user data
    edit_one(&h, uid, Field::Title, FieldValue::Text("Third Title".into()));
    let c = Connection::open(d.join("crate.db")).unwrap();
    let ef: String = c.query_row("SELECT edited_fields FROM record", [], |x| x.get(0)).unwrap();
    assert_eq!(ef, "[\"title\",\"year\"]");
    let (t, y, ra): (String, i64, i64) = c.query_row("SELECT title, year, rating FROM record", [], |x| Ok((x.get(0)?, x.get(1)?, x.get(2)?))).unwrap();
    assert_eq!((t.as_str(), y, ra), ("Third Title", 1999, 4));
    // the search index follows: the new title is found, the old ones are not
    let n = |t: &str| h.count(Filter { text: Some(t.into()), ..Default::default() }).unwrap();
    assert_eq!((n("third title"), n("original title"), n("brand new")), (1, 0, 0));
    // undo = another edit with the previous values; a no-op edit writes nothing
    let back = h.edit_fields(Role::Prep, uid, None, e.previous.clone()).unwrap();
    assert_eq!(back.saved.count, 1);
    assert_eq!(n("original title"), 1);
    let noop = edit_one(&h, uid, Field::Title, FieldValue::Text("Original Title".into()));
    assert_eq!(noop.saved.count, 0);
    // validation and unknown song
    assert!(h.edit_fields(Role::Prep, uid, None, vec![FieldEdit { field: Field::Rating, value: FieldValue::Int(9) }]).is_err());
    assert!(h.edit_fields(Role::Prep, uid, None, vec![FieldEdit { field: Field::Rating, value: FieldValue::Null }]).is_err());
    assert!(h.edit_fields(Role::Prep, uid, None, vec![FieldEdit { field: Field::Year, value: FieldValue::Text("x".into()) }]).is_err());
    assert_eq!(h.edit_fields(Role::Prep, [3u8; 16], None, vec![]).unwrap_err().code, ErrorCode::NotFound);
    // an edit writes no import undo row
    assert_eq!(undo_rows(), before_undo);
    // performance mode refuses
    h.set_performance_mode(true).unwrap();
    assert_eq!(h.edit_fields(Role::Prep, uid, None, vec![FieldEdit { field: Field::Title, value: FieldValue::Text("Q".into()) }]).unwrap_err().code, ErrorCode::PerformanceMode);
    h.set_performance_mode(false).unwrap();
    drop(c);
    h.close().unwrap();
    svc.join();
}

#[test]
fn revert_field_restores_the_file_value_and_drops_the_edit_mark() {
    let d = dir("revert");
    let (svc, h) = start(&d);
    let run = h.begin_import(Role::Prep, "t", "synthetic").unwrap();
    let uid = cs::new_uid();
    let mut r = irec(1);
    r.uid = Some(uid);
    r.title = "Imported".into();
    h.import_records(Role::Prep, run, vec![r]).unwrap();
    {
        // the tags of the file as read (a flat value, and an object with a format), as a reader would store them
        let c = Connection::open(d.join("crate.db")).unwrap();
        c.execute("UPDATE record SET tags_read = ?1", ["{\"title\":\"File Title\",\"year\":{\"value\":\"2001\",\"format\":\"id3v2\"}}"]).unwrap();
    }
    edit_one(&h, uid, Field::Title, FieldValue::Text("Mine".into()));
    edit_one(&h, uid, Field::Year, FieldValue::Int(1980));
    edit_one(&h, uid, Field::Album, FieldValue::Text("Mine Too".into()));
    h.revert_field(Role::Prep, uid, Field::Title).unwrap();
    h.revert_field(Role::Prep, uid, Field::Year).unwrap();
    let c = Connection::open(d.join("crate.db")).unwrap();
    let (t, y, ef): (String, i64, String) = c.query_row("SELECT title, year, edited_fields FROM record", [], |x| Ok((x.get(0)?, x.get(1)?, x.get(2)?))).unwrap();
    assert_eq!((t.as_str(), y, ef.as_str()), ("File Title", 2001, "[\"album\"]"));
    assert!(h.revert_field(Role::Prep, uid, Field::Album).is_err(), "no file value for album");
    assert!(h.revert_field(Role::Prep, uid, Field::Title).is_err(), "not edited any more");
    assert!(h.revert_field(Role::Prep, uid, Field::Rating).is_err(), "user data is not a tag field");
    drop(c);
    h.close().unwrap();
    svc.join();
}

#[test]
fn edits_during_a_gig_keep_the_gig_wait_under_budget() {
    let _lat = latency_guard();
    let d = dir("editlat");
    let (svc, h) = start(&d);
    let run = h.begin_import(Role::Prep, "t", "synthetic").unwrap();
    let uids: Vec<Uid> = (0..300usize)
        .map(|i| {
            let mut u = [0u8; 16];
            u[..8].copy_from_slice(&(i as u64 + 1).to_be_bytes());
            u
        })
        .collect();
    h.import_records(
        Role::Prep,
        run,
        uids.iter()
            .enumerate()
            .map(|(i, u)| {
                let mut r = irec(i);
                r.uid = Some(*u);
                r
            })
            .collect(),
    )
    .unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let waits = Arc::new(Mutex::new(Vec::<Duration>::new()));
    let g = {
        let (h, stop, waits, song) = (h.clone(), stop.clone(), waits.clone(), uids[0]);
        std::thread::spawn(move || {
            while !stop.load(Ordering::SeqCst) {
                let t = Instant::now();
                h.add_play(Role::Gig, song, "A").unwrap();
                waits.lock().unwrap().push(t.elapsed());
                std::thread::sleep(Duration::from_millis(2));
            }
        })
    };
    for round in 0..6 {
        for u in &uids {
            edit_one(&h, *u, Field::Comment, FieldValue::Text(format!("note {round}")));
        }
    }
    stop.store(true, Ordering::SeqCst);
    g.join().unwrap();
    let mut w = waits.lock().unwrap().clone();
    w.sort();
    let p99 = w[(w.len() * 99 / 100).min(w.len() - 1)];
    let st = h.status().unwrap();
    eprintln!("gig wait during 1800 edits: {} requests, p99 {:?}, max {:?}, slow batches {}", w.len(), p99, w.last().unwrap(), st.slow_batches);
    assert!(p99 < Duration::from_millis(50), "p99 {p99:?}");
    h.close().unwrap();
    svc.join();
}
