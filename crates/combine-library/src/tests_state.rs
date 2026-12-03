// Tests of hide / remove / restore and Visibility. Included at the end of tests.rs (`include!`).

fn song_uids(n: usize) -> Vec<Uid> {
    (0..n)
        .map(|i| {
            let mut u = [0u8; 16];
            u[..8].copy_from_slice(&(i as u64 + 1).to_be_bytes());
            u[15] = 0x51;
            u
        })
        .collect()
}

fn import_songs(h: &LibraryHandle, uids: &[Uid]) {
    let run = h.begin_import(Role::Prep, "t", "synthetic").unwrap();
    for chunk in uids.chunks(500) {
        let recs: Vec<ImportRecord> = chunk
            .iter()
            .map(|u| {
                let i = u64::from_be_bytes(u[..8].try_into().unwrap()) as usize - 1;
                let mut r = irec(i);
                r.uid = Some(*u);
                r
            })
            .collect();
        h.import_records(Role::Prep, run, recs).unwrap();
    }
    h.finish_import(Role::Prep, run, "{}").unwrap();
}

fn state_of(d: &Path, u: Uid) -> String {
    Connection::open(d.join("crate.db")).unwrap().query_row("SELECT state FROM record WHERE uid = ?1", [&u[..]], |x| x.get(0)).unwrap()
}

#[test]
fn hidden_and_removed_songs_leave_every_list_count_search_and_playlist_and_come_back_whole() {
    let d = dir("visibility");
    let (svc, h) = start(&d);
    let uids = song_uids(60);
    import_songs(&h, &uids);
    let list = h.create_playlist(Role::Prep, None, "L", PlaylistKind::List, None).unwrap();
    h.add_playlist_items(Role::Prep, list, uids.clone()).unwrap();
    let vis = |v: Visibility| Filter { visibility: v, ..Default::default() };
    assert_eq!(h.count(vis(Visibility::Visible)).unwrap(), 60);
    // hide 10, then remove 5 of which two were hidden: 8 stay hidden, 5 are removed, 47 are visible
    assert_eq!(h.set_hidden(Role::Prep, uids[0..10].to_vec(), true).unwrap(), 10);
    assert_eq!(h.set_hidden(Role::Prep, uids[0..10].to_vec(), true).unwrap(), 0, "already hidden: nothing changes");
    assert_eq!(h.remove_records(Role::Prep, uids[8..13].to_vec()).unwrap(), 5);
    assert_eq!(h.remove_records(Role::Prep, uids[8..13].to_vec()).unwrap(), 0);
    assert_eq!(h.set_hidden(Role::Prep, uids[8..13].to_vec(), true).unwrap(), 0, "a removed song is never hidden");
    // counts per view
    let (visible, hidden, removed, all) = (
        h.count(vis(Visibility::Visible)).unwrap(),
        h.count(vis(Visibility::Hidden)).unwrap(),
        h.count(vis(Visibility::Removed)).unwrap(),
        h.count(vis(Visibility::All)).unwrap(),
    );
    assert_eq!(all, 60);
    assert_eq!(visible + hidden + removed, 60);
    assert_eq!(removed, 5);
    // the default read shows only visible songs, in list_page, in a text search and in the playlist
    let page = h.list_page(ListQuery { sort: SortKey::Title, dir: Dir::Asc, after: None, limit: Some(500), filter: Filter::default(), columns: ColumnSet(vec![Column::Title]) }).unwrap();
    assert_eq!(page.rows.len() as u64, visible);
    assert!(!page.rows.iter().any(|r| uids[8..13].contains(&r.uid)));
    assert_eq!(h.count(Filter { text: Some("synthetic".into()), ..Default::default() }).unwrap(), visible);
    assert_eq!(h.playlist_page(list, None, 500, ColumnSet(vec![])).unwrap().rows.len() as u64, visible);
    assert_eq!(h.playlist_tree().unwrap().iter().find(|p| p.id == list).unwrap().items, visible);
    // the Hidden and Removed views show them (and a removed song keeps its cues, grid, path and playlist item)
    let rem = h.list_page(ListQuery { sort: SortKey::Title, dir: Dir::Asc, after: None, limit: Some(500), filter: vis(Visibility::Removed), columns: ColumnSet(vec![Column::Title]) }).unwrap();
    assert_eq!(rem.rows.len(), 5);
    assert_eq!(h.get_cues(uids[9]).unwrap().len(), 3);
    assert!(h.get_grid(uids[9]).unwrap().is_some());
    assert!(h.find_by_path("c:/music/synthetic/song 9.mp3").unwrap().is_some(), "its path is still known, so a re-import does not duplicate it");
    assert_eq!(state_of(&d, uids[9]), "removed");
    // restore: removed -> ok, nothing else changes
    assert_eq!(h.restore_records(Role::Prep, uids[8..13].to_vec()).unwrap(), 5);
    assert_eq!(state_of(&d, uids[9]), "ok");
    assert_eq!(h.get_cues(uids[9]).unwrap().len(), 3);
    assert_eq!(h.count(vis(Visibility::Removed)).unwrap(), 0);
    // un-hide
    let still_hidden = h.count(vis(Visibility::Hidden)).unwrap();
    assert_eq!(h.set_hidden(Role::Prep, uids.clone(), false).unwrap() as u64, still_hidden);
    assert_eq!(h.count(vis(Visibility::Visible)).unwrap(), 60);
    // the revs moved up, so an import undo would keep these rows
    let c = Connection::open(d.join("crate.db")).unwrap();
    let r: i64 = c.query_row("SELECT count(*) FROM record WHERE rev <= (SELECT max(written_rev) FROM import_undo_row) AND uid = ?1", [&uids[9][..]], |x| x.get(0)).unwrap();
    assert_eq!(r, 0, "a restored song has a rev above its import row");
    // performance mode refuses all three
    h.set_performance_mode(true).unwrap();
    assert_eq!(h.set_hidden(Role::Prep, vec![uids[0]], true).unwrap_err().code, ErrorCode::PerformanceMode);
    assert_eq!(h.remove_records(Role::Prep, vec![uids[0]]).unwrap_err().code, ErrorCode::PerformanceMode);
    assert_eq!(h.restore_records(Role::Prep, vec![uids[0]]).unwrap_err().code, ErrorCode::PerformanceMode);
    h.set_performance_mode(false).unwrap();
    drop(c);
    h.close().unwrap();
    svc.join();
}

#[test]
fn a_bulk_hide_of_5000_songs_keeps_the_gig_wait_under_budget_and_the_batches_short() {
    let _lat = latency_guard();
    let d = dir("bulkhide");
    let (svc, h) = start(&d);
    let uids = song_uids(5000);
    import_songs(&h, &uids);
    let slow_before = h.status().unwrap().slow_batches;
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
    assert_eq!(h.set_hidden(Role::Prep, uids.clone(), true).unwrap(), 5000);
    assert_eq!(h.remove_records(Role::Background, uids.clone()).unwrap(), 5000);
    assert_eq!(h.restore_records(Role::Prep, uids.clone()).unwrap(), 5000);
    stop.store(true, Ordering::SeqCst);
    g.join().unwrap();
    let mut w = waits.lock().unwrap().clone();
    w.sort();
    let p99 = w[(w.len() * 99 / 100).min(w.len() - 1)];
    let st = h.status().unwrap();
    eprintln!("gig wait during 3 bulk state changes of 5000 songs: {} requests, p99 {:?}, max {:?}, slow batches {}", w.len(), p99, w.last().unwrap(), st.slow_batches - slow_before);
    assert!(p99 < Duration::from_millis(50), "p99 {p99:?}");
    assert!(st.slow_batches - slow_before <= 2, "slow batches {}", st.slow_batches - slow_before);
    h.close().unwrap();
    svc.join();
}
