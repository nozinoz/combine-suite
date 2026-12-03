// Tests of relink and tags. Included at the end of tests.rs (`include!`).

#[test]
fn relink_changes_only_the_stored_path_refuses_bad_and_taken_paths_and_never_touches_a_file() {
    let d = dir("relink");
    let (svc, h) = start(&d);
    // a real music stand-in on disk: its bytes and times must be identical at the end
    let music = d.join("real song.mp3");
    std::fs::write(&music, b"not really music, but the bytes must never change").unwrap();
    let (bytes0, mtime0) = (std::fs::read(&music).unwrap(), std::fs::metadata(&music).unwrap().modified().unwrap());
    let run = h.begin_import(Role::Prep, "t", "synthetic").unwrap();
    let (a, b2) = ([1u8; 16], [2u8; 16]);
    let mut ra = irec(1);
    ra.uid = Some(a);
    let mut rb = irec(2);
    rb.uid = Some(b2);
    h.import_records(Role::Prep, run, vec![ra, rb]).unwrap();
    let rev0 = h.get_record(a).unwrap().rev;
    // bad paths are refused as text, before anything is read
    for bad in ["", "   ", "song.mp3", "Music\\song.mp3", "C:\\Music\\..\\x.mp3", "C:\\Music\\", "/", "C:\\Mu\tsic\\a.mp3", " C:\\a.mp3"] {
        assert!(h.relink(Role::Prep, a, None, bad).is_err(), "{bad:?} must be refused");
    }
    // another song's path is refused (any spelling of it)
    let taken = h.relink(Role::Prep, a, None, "C:/MUSIC/synthetic/song 2.mp3").unwrap_err();
    assert!(matches!(taken.code, ErrorCode::Conflict { .. }));
    // a stale rev is refused
    assert!(matches!(h.relink(Role::Prep, a, Some(rev0 - 1), "D:\\Moved\\song 1.mp3").unwrap_err().code, ErrorCode::Conflict { .. }));
    // the real relink: to the stand-in file's path, then somewhere else
    let target = music.to_string_lossy().to_string();
    let s = h.relink(Role::Prep, a, Some(rev0), &target).unwrap();
    assert!(s.count == 1 && s.rev > rev0);
    assert_eq!(h.find_by_path(&target).unwrap(), Some(a));
    assert_eq!(h.find_by_path("c:/music/synthetic/song 1.mp3").unwrap(), None, "the old path is no longer the primary one");
    assert_eq!(h.relink(Role::Prep, a, None, &target).unwrap().count, 0, "same path: no change");
    h.relink(Role::Prep, a, None, "E:\\Elsewhere\\Song One.mp3").unwrap();
    // a missing song becomes ok when it is relinked
    Connection::open(d.join("crate.db")).unwrap().execute("UPDATE record SET state = 'missing' WHERE uid = ?1", [&b2[..]]).unwrap();
    h.relink(Role::Prep, b2, None, "F:\\Back\\Two.mp3").unwrap();
    let c = Connection::open(d.join("crate.db")).unwrap();
    let st: String = c.query_row("SELECT state FROM record WHERE uid = ?1", [&b2[..]], |x| x.get(0)).unwrap();
    assert_eq!(st, "ok");
    // history: old and new path per relink; the primary path row is updated in place (one row per song)
    let (hist, rows): (i64, i64) = c
        .query_row("SELECT (SELECT count(*) FROM identity_history WHERE kind = 'path' AND why = 'relink'), (SELECT count(*) FROM record_path)", [], |x| Ok((x.get(0)?, x.get(1)?)))
        .unwrap();
    assert_eq!((hist, rows), (3, 2));
    let (old, new): (Vec<u8>, Vec<u8>) = c.query_row("SELECT old_value, new_value FROM identity_history ORDER BY id LIMIT 1", [], |x| Ok((x.get(0)?, x.get(1)?))).unwrap();
    assert_eq!(String::from_utf8(old).unwrap(), "C:\\Music\\Synthetic\\Song 1.mp3");
    assert_eq!(String::from_utf8(new).unwrap(), target);
    // the music file itself is untouched
    assert_eq!(std::fs::read(&music).unwrap(), bytes0);
    assert_eq!(std::fs::metadata(&music).unwrap().modified().unwrap(), mtime0);
    // performance mode refuses
    h.set_performance_mode(true).unwrap();
    assert_eq!(h.relink(Role::Prep, a, None, "G:\\x\\y.mp3").unwrap_err().code, ErrorCode::PerformanceMode);
    h.set_performance_mode(false).unwrap();
    drop(c);
    h.close().unwrap();
    svc.join();
}

#[test]
fn tags_groups_exclusive_bulk_tagging_counts_visible_songs_and_the_tag_search_term() {
    let d = dir("tags");
    let (svc, h) = start(&d);
    let uids = song_uids(120);
    import_songs(&h, &uids);
    let genre = h.create_tag_group(Role::Prep, "Mood", true).unwrap();
    assert_eq!(h.create_tag_group(Role::Prep, "mood", false).unwrap(), genre, "idempotent by name");
    let (warm, cold) = (h.create_tag(Role::Prep, genre, "Warm", Some(0xFF8800)).unwrap(), h.create_tag(Role::Prep, genre, "Cold", None).unwrap());
    assert_eq!(h.create_tag(Role::Prep, genre, "Warm", None).unwrap(), warm);
    let free = h.create_tag_group(Role::Prep, "Free", false).unwrap();
    let any = h.create_tag(Role::Prep, free, "Any", None).unwrap();
    assert!(h.create_tag(Role::Prep, 9999, "x", None).is_err());
    assert!(h.create_tag_group(Role::Prep, "  ", false).is_err());
    // bulk tag 120 songs (3 batches); tagging again adds nothing
    assert_eq!(h.tag_records(Role::Prep, warm, uids.clone()).unwrap(), 120);
    assert_eq!(h.tag_records(Role::Prep, warm, uids.clone()).unwrap(), 0);
    // an exclusive group: Cold replaces Warm on the first 30 songs
    assert_eq!(h.tag_records(Role::Prep, cold, uids[..30].to_vec()).unwrap(), 30);
    assert_eq!(h.tag_records(Role::Prep, any, uids[..10].to_vec()).unwrap(), 10);
    let tags_of = |u: Uid| h.get_tags(u).unwrap().iter().map(|t| t.name.clone()).collect::<Vec<_>>();
    assert_eq!(tags_of(uids[0]), vec!["Cold".to_string(), "Any".to_string()]);
    assert_eq!(tags_of(uids[50]), vec!["Warm".to_string()]);
    // the tree: counts per tag, only visible songs count
    h.remove_records(Role::Prep, uids[..10].to_vec()).unwrap();
    let tree = h.tag_tree().unwrap();
    let g = tree.iter().find(|g| g.id == genre).unwrap();
    assert!(g.exclusive);
    let count = |name: &str| g.tags.iter().find(|t| t.name == name).unwrap().count;
    assert_eq!((count("Warm"), count("Cold")), (90, 20));
    assert_eq!(tree.iter().find(|g| g.id == free).unwrap().tags[0].count, 0, "all ten tagged songs are removed");
    assert_eq!(g.tags.iter().find(|t| t.name == "Warm").unwrap().colour_rgb, Some(0xFF8800));
    // the C6 tag term finds them
    let n = h.count(Filter { text: Some("tag:cold".into()), ..Default::default() }).unwrap();
    assert_eq!(n, 20);
    // untag
    assert_eq!(h.untag_records(Role::Prep, cold, uids[10..30].to_vec()).unwrap(), 20);
    assert_eq!(h.untag_records(Role::Prep, cold, uids[10..30].to_vec()).unwrap(), 0);
    assert!(h.tag_records(Role::Prep, 9999, uids.clone()).is_err());
    h.set_performance_mode(true).unwrap();
    assert_eq!(h.tag_records(Role::Prep, warm, vec![uids[0]]).unwrap_err().code, ErrorCode::PerformanceMode);
    h.set_performance_mode(false).unwrap();
    h.close().unwrap();
    svc.join();
}
