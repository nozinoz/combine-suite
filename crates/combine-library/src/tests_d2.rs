// Q-46 D2: cues and a grid from another app for a song the library already has. Included at the end of tests.rs (`include!`).

fn cue_banks(d: &std::path::Path, uid: Uid) -> Vec<(Option<String>, i64)> {
    let c = Connection::open(d.join("crate.db")).unwrap();
    let mut st = c.prepare("SELECT k.bank, count(*) FROM cue k JOIN record r ON r.id = k.record WHERE r.uid = ?1 GROUP BY k.bank ORDER BY k.bank").unwrap();
    let v = st.query_map([&uid[..]], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().map(|x| x.unwrap()).collect();
    v
}

#[test]
fn replacing_cues_keeps_the_old_ones_in_history_a_second_set_leaves_them_alone_and_a_repeat_changes_nothing() {
    let d = dir("d2cues");
    let (svc, h) = start(&d);
    let run = h.begin_import(Role::Prep, "test", "synthetic").unwrap();
    let rec = irec(1);
    h.import_records(Role::Prep, run, vec![rec.clone()]).unwrap();
    h.finish_import(Role::Prep, run, "{}").unwrap();
    let uid = h.find_by_path(&rec.path).unwrap().unwrap();
    let mine_before = h.get_cues(uid).unwrap();
    assert!(!mine_before.is_empty());
    let theirs = vec![ImportCue { kind: "cue".into(), slot: Some(0), name: "Drop".into(), pos_ms: 61000.0, len_ms: None }, ImportCue { kind: "loop".into(), slot: None, name: "L".into(), pos_ms: 1000.0, len_ms: Some(2000.0) }];
    // a second set: the song's own cues are untouched
    assert_eq!(h.add_cues(Role::Prep, uid, theirs.clone(), CueMode::SecondSet("From Mixxx".into()), true).unwrap(), 2);
    assert_eq!(h.get_cues(uid).unwrap(), mine_before, "the cue list is still the song's own");
    assert_eq!(h.add_cues(Role::Prep, uid, theirs.clone(), CueMode::SecondSet("From Mixxx".into()), true).unwrap(), 0, "a set of that name is there already");
    assert!(cue_banks(&d, uid).iter().any(|(b, n)| b.as_deref() == Some("set:From Mixxx") && *n == 2));
    // nothing to bring: nothing changes
    assert_eq!(h.add_cues(Role::Prep, uid, vec![], CueMode::Replace, true).unwrap(), 0);
    assert_eq!(h.get_cues(uid).unwrap(), mine_before);
    // replace: theirs are the cue list, the old ones are in history
    let old_count = mine_before.len() as i64;
    assert_eq!(h.add_cues(Role::Prep, uid, theirs.clone(), CueMode::Replace, true).unwrap(), 2);
    let now = h.get_cues(uid).unwrap();
    assert_eq!(now.len(), 2);
    assert_eq!((now[0].name.as_str(), now[0].slot, now[0].pos_ms), ("Drop", Some(0), Some(61000.0)));
    let banks = cue_banks(&d, uid);
    assert_eq!(banks.iter().find(|(b, _)| b.as_deref() == Some("history")).map(|x| x.1), Some(old_count));
    // the same cues again: nothing is replaced, no second history
    assert_eq!(h.add_cues(Role::Prep, uid, theirs, CueMode::Replace, true).unwrap(), 0);
    assert_eq!(cue_banks(&d, uid), banks);
    assert!(h.add_cues(Role::Prep, [9; 16], vec![ImportCue { kind: "cue".into(), slot: None, name: String::new(), pos_ms: 1.0, len_ms: None }], CueMode::Replace, true).is_err(), "an unknown song is refused");
    h.close().unwrap();
    svc.join();
}

#[test]
fn a_grid_is_replaced_with_the_old_one_kept_and_the_same_grid_changes_nothing() {
    let d = dir("d2grid");
    let (svc, h) = start(&d);
    let run = h.begin_import(Role::Prep, "test", "synthetic").unwrap();
    let rec = irec(2);
    h.import_records(Role::Prep, run, vec![rec.clone()]).unwrap();
    let uid = h.find_by_path(&rec.path).unwrap().unwrap();
    let before = h.get_grid(uid).unwrap().unwrap();
    assert_eq!(before.bpm, Some(124.0));
    let same = ImportGrid { kind: "constant".into(), bpm: 124.0, offset_ms: 34.5, locked: false, anchors: vec![] };
    assert!(!h.set_grid(Role::Prep, run, uid, same, false).unwrap(), "the same grid: nothing written");
    let theirs = ImportGrid { kind: "constant".into(), bpm: 126.5, offset_ms: 100.0, locked: true, anchors: vec![] };
    assert!(h.set_grid(Role::Prep, run, uid, theirs, false).unwrap());
    let g = h.get_grid(uid).unwrap().unwrap();
    assert_eq!((g.bpm, g.first_ms, g.locked), (Some(126.5), Some(100.0), true));
    let c = Connection::open(d.join("crate.db")).unwrap();
    let hist: String = c.query_row("SELECT source_value FROM origin WHERE target = 'grid:before'", [], |r| r.get(0)).unwrap();
    assert!(hist.contains("\"bpm\":124") && hist.contains("\"first_ms\":34.5"), "the old grid is kept: {hist}");
    drop(c);
    assert!(h.set_grid(Role::Prep, run, [9; 16], ImportGrid { kind: "constant".into(), bpm: 1.0, offset_ms: 0.0, locked: false, anchors: vec![] }, false).is_err());
    h.close().unwrap();
    svc.join();
}
