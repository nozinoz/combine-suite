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
    // album had no scanned file value: the value it had before the first edit is what it goes back to
    let album_before: Option<String> = c.query_row("SELECT json_extract(tags_read, '$.album') FROM record", [], |x| x.get(0)).unwrap();
    h.revert_field(Role::Prep, uid, Field::Album).unwrap();
    let album_now: Option<String> = c.query_row("SELECT album FROM record", [], |x| x.get(0)).unwrap();
    assert_eq!(album_now.unwrap_or_default(), album_before.unwrap_or_default());
    assert!(h.revert_field(Role::Prep, uid, Field::Title).is_err(), "not edited any more");
    assert!(h.revert_field(Role::Prep, uid, Field::Rating).is_err(), "user data is not a tag field");
    drop(c);
    h.close().unwrap();
    svc.join();
}

#[test]
fn the_first_edit_of_a_tag_keeps_the_value_it_had_so_revert_works_without_a_scan() {
    let d = dir("editfirst");
    let (svc, h) = start(&d);
    let run = h.begin_import(Role::Prep, "t", "synthetic").unwrap();
    let uid = cs::new_uid();
    let mut r = irec(1);
    r.uid = Some(uid);
    r.title = "As Imported".into();
    r.genre = "".into();
    h.import_records(Role::Prep, run, vec![r]).unwrap();
    h.finish_import(Role::Prep, run, "{}").unwrap();
    let c = Connection::open(d.join("crate.db")).unwrap();
    let read = |col: &str| -> Option<String> { c.query_row(&format!("SELECT {col} FROM record"), [], |x| x.get(0)).unwrap() };
    edit_one(&h, uid, Field::Title, FieldValue::Text("First".into()));
    edit_one(&h, uid, Field::Title, FieldValue::Text("Second".into()));
    assert_eq!(read("json_extract(tags_read, '$.title')").as_deref(), Some("As Imported"), "kept once, not overwritten by the second edit");
    edit_one(&h, uid, Field::Genre, FieldValue::Text("House".into()));
    edit_one(&h, uid, Field::Rating, FieldValue::Int(3));
    assert_eq!(read("json_type(tags_read, '$.rating')"), None, "user data has no file value");
    h.revert_field(Role::Prep, uid, Field::Title).unwrap();
    h.revert_field(Role::Prep, uid, Field::Genre).unwrap();
    assert_eq!(read("title").as_deref(), Some("As Imported"));
    assert_eq!(read("genre").unwrap_or_default(), "", "a field that was empty goes back to empty");
    assert_eq!(read("edited_fields").as_deref(), Some("[]"));
    // a value a scan stored is not replaced by the first edit
    c.execute("UPDATE record SET tags_read = '{\"artist\":\"Scanned\"}'", []).unwrap();
    edit_one(&h, uid, Field::Artist, FieldValue::Text("Mine".into()));
    h.revert_field(Role::Prep, uid, Field::Artist).unwrap();
    assert_eq!(read("artist").as_deref(), Some("Scanned"));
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

#[test]
fn a_smart_list_rule_can_be_changed_and_a_cycle_a_missing_list_or_a_fifth_level_is_refused_with_nothing_written() {
    let d = dir("smartrule");
    let (svc, h) = start(&d);
    let smart = |name: &str, rule: &str| h.create_playlist(Role::Prep, None, name, PlaylistKind::Smart, Some(rule));
    let l1 = smart("L1", "bpm:>100").unwrap();
    let l2 = smart("L2", "crate:L1 bpm:<170").unwrap();
    let l3 = smart("L3", "crate:L2 rating:>=3").unwrap();
    let l4 = smart("L4", "crate:L3 year:>1990").unwrap();
    // a fifth level is refused when made, and when an existing list is changed to reach it
    assert!(smart("L5", "crate:L4").is_err(), "five levels");
    assert!(h.set_playlist_rule(Role::Prep, l1, "crate:L4").is_err(), "a cycle through the others");
    assert!(h.set_playlist_rule(Role::Prep, l1, "crate:L1").is_err(), "a list that names itself");
    assert!(h.set_playlist_rule(Role::Prep, l2, "crate:Nowhere").is_err(), "a list that does not exist");
    assert!(h.set_playlist_rule(Role::Prep, l2, "((").is_err(), "a rule that does not read");
    // changing a middle list so that the chain above it would pass four levels is refused too
    let other = h.create_playlist(Role::Prep, None, "Other", PlaylistKind::Smart, Some("crate:L1")).unwrap();
    assert!(h.set_playlist_rule(Role::Prep, l1, "crate:Other").is_err(), "cycle");
    assert!(h.set_playlist_rule(Role::Prep, l3, "crate:Other").is_ok(), "L3 over Other over L1 is three levels: fine");
    assert!(h.set_playlist_rule(Role::Prep, l4, "crate:L3").is_ok());
    // a plain list has no rule
    let plain = h.create_playlist(Role::Prep, None, "Plain", PlaylistKind::List, None).unwrap();
    assert!(h.set_playlist_rule(Role::Prep, plain, "bpm:>1").is_err());
    // an accepted change is stored as typed (trimmed), the refused ones left the old text
    h.set_playlist_rule(Role::Prep, l1, "  bpm:>90  ").unwrap();
    let t = h.playlist_tree().unwrap();
    let rule = |id: i64| t.iter().find(|n| n.id == id).unwrap().rule.clone();
    assert_eq!(rule(l1).as_deref(), Some("bpm:>90"));
    assert_eq!(rule(l2).as_deref(), Some("crate:L1 bpm:<170"), "a refused change wrote nothing");
    assert_eq!(rule(other).as_deref(), Some("crate:L1"));
    h.close().unwrap();
    svc.join();
}

#[test]
fn songs_come_out_of_a_plain_list_and_stay_in_the_library_and_a_folder_or_smart_list_refuses() {
    let d = dir("rmitems");
    let (svc, h) = start(&d);
    let run = h.begin_import(Role::Prep, "t", "synthetic").unwrap();
    let uids: Vec<Uid> = (0..5usize)
        .map(|i| {
            let u = cs::new_uid();
            let mut r = irec(i);
            r.uid = Some(u);
            h.import_records(Role::Prep, run, vec![r]).unwrap();
            u
        })
        .collect();
    h.finish_import(Role::Prep, run, "{}").unwrap();
    let list = h.create_playlist(Role::Prep, None, "L", PlaylistKind::List, None).unwrap();
    let other = h.create_playlist(Role::Prep, None, "Other", PlaylistKind::List, None).unwrap();
    h.add_playlist_items(Role::Prep, list, uids.clone()).unwrap();
    h.add_playlist_items(Role::Prep, other, uids.clone()).unwrap();
    let n = h.remove_playlist_items(Role::Prep, list, vec![uids[1], uids[3], cs::new_uid()]).unwrap();
    assert_eq!(n, 2, "two were in it; the unknown uid is skipped");
    let t = h.playlist_tree().unwrap();
    let items = |id: i64| t.iter().find(|x| x.id == id).unwrap().items;
    assert_eq!((items(list), items(other)), (3, 5), "the other list is not touched");
    assert_eq!(h.status().unwrap().records, 5, "the songs are still in the library");
    let folder = h.create_playlist(Role::Prep, None, "F", PlaylistKind::Folder, None).unwrap();
    let smart = h.create_playlist(Role::Prep, None, "S", PlaylistKind::Smart, Some("bpm:>1")).unwrap();
    assert!(h.remove_playlist_items(Role::Prep, folder, vec![uids[0]]).is_err());
    assert!(h.remove_playlist_items(Role::Prep, smart, vec![uids[0]]).is_err());
    h.close().unwrap();
    svc.join();
}

#[test]
fn mark_written_makes_the_library_value_the_file_value_and_drops_the_mark() {
    let d = dir("markwritten");
    let (svc, h) = start(&d);
    let run = h.begin_import(Role::Prep, "t", "synthetic").unwrap();
    let uid = cs::new_uid();
    let mut r = irec(1);
    r.uid = Some(uid);
    r.title = "As Imported".into();
    h.import_records(Role::Prep, run, vec![r]).unwrap();
    h.finish_import(Role::Prep, run, "{}").unwrap();
    let c = Connection::open(d.join("crate.db")).unwrap();
    let read = |col: &str| -> Option<String> { c.query_row(&format!("SELECT {col} FROM record"), [], |x| x.get(0)).unwrap() };
    edit_one(&h, uid, Field::Title, FieldValue::Text("Mine".into()));
    edit_one(&h, uid, Field::Genre, FieldValue::Text("House".into()));
    assert!(h.mark_written(Role::Prep, uid, vec![Field::Rating]).is_err(), "user data is not a tag field");
    let saved = h.mark_written(Role::Prep, uid, vec![Field::Title, Field::Album]).unwrap();
    assert_eq!(saved.count, 1, "Album was not edited, so only Title is cleared");
    assert_eq!(read("title").as_deref(), Some("Mine"), "the value is unchanged");
    assert_eq!(read("json_extract(tags_read, '$.title')").as_deref(), Some("Mine"), "and is now the file value");
    assert_eq!(read("edited_fields").as_deref(), Some("[\"genre\"]"), "Genre is still edited");
    assert!(h.revert_field(Role::Prep, uid, Field::Title).is_err(), "no longer edited");
    // an edit after the write is marked again and reverts to what was written
    edit_one(&h, uid, Field::Title, FieldValue::Text("Later".into()));
    h.revert_field(Role::Prep, uid, Field::Title).unwrap();
    assert_eq!(read("title").as_deref(), Some("Mine"));
    assert_eq!(h.mark_written(Role::Prep, uid, vec![Field::Title]).unwrap().count, 0);
    drop(c);
    h.close().unwrap();
    svc.join();
}
