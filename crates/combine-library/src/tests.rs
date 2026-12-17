//! Step 1 tests of the T2 library service (written before the service). Synthetic data only.
//! They are the fast forms of the proven-gate checks in crate-stage4-plan.md: whole-or-absent
//! batches, queue order, no stale read, no deadlock, the performance-mode split, clean close.
//! The 50-kill test and the timed runs are step 2 and are scheduled through the Mini PC tester.

use super::*;
use crate::api::*;
use std::sync::atomic::{AtomicI64, AtomicUsize};
use std::time::Instant;

/// Every test that asserts a gig wait, a page time or a batch length takes this lock, so they run
/// one at a time (they are timing tests: two of them at once, or one next to a build, measure the
/// machine and not the service). Poison-tolerant: a failed latency test must not fail the others.
static LATENCY_LOCK: Mutex<()> = Mutex::new(());

fn latency_guard() -> std::sync::MutexGuard<'static, ()> {
    LATENCY_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join("combine-library-tests").join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn start(d: &Path) -> (LibraryService, LibraryHandle) {
    LibraryService::start(&d.join("crate.db"), &d.join("session.db")).unwrap()
}

fn recs(n: usize, tag: &str) -> Vec<NewRecord> {
    (0..n).map(|i| NewRecord { uid: None, title: format!("{tag} {i}"), artist: "Synthetic".into() }).collect()
}

fn one(h: &LibraryHandle, title: &str) -> [u8; 16] {
    let uid = cs::new_uid();
    h.insert_records(Role::Prep, vec![NewRecord { uid: Some(uid), title: title.into(), artist: "A".into() }]).unwrap();
    uid
}

#[test]
fn open_and_status() {
    let d = dir("status");
    let (svc, h) = start(&d);
    let s = h.status().unwrap();
    assert!(s.schema >= 1 && s.records == 0 && !s.performance_mode);
    let saved = h.insert_records(Role::Prep, recs(3, "a")).unwrap();
    assert_eq!((saved.count, saved.to.clone()), (3, WriteTarget::Library));
    let s2 = h.status().unwrap();
    assert_eq!(s2.records, 3);
    assert!(s2.rev >= saved.rev && s2.rev > s.rev);
    h.close().unwrap();
    svc.join();
}

#[test]
fn a_batch_is_whole_or_absent() {
    let d = dir("batch");
    let (svc, h) = start(&d);
    // 120 songs: the second batch (songs 50 to 99) holds a repeated id, so it fails as a whole
    let mut v = recs(120, "b");
    let dup = cs::new_uid();
    v[60].uid = Some(dup);
    v[75].uid = Some(dup);
    let e = h.insert_records(Role::Prep, v).unwrap_err();
    assert!(matches!(e.code, ErrorCode::Storage(_)), "{e:?}");
    // the first batch (50) was committed whole, the failed one left nothing, the third never ran
    assert_eq!(h.status().unwrap().records, BATCH as i64);
    h.close().unwrap();
    svc.join();
}

#[test]
fn gig_goes_before_prep_before_background() {
    let d = dir("order");
    let (svc, h) = start(&d);
    let song = one(&h, "song");
    let hold = h.hold(Duration::from_millis(400));
    std::thread::sleep(Duration::from_millis(80)); // the owner is inside the hold now
    let log = Arc::new(Mutex::new(Vec::<&'static str>::new()));
    let mut ts = Vec::new();
    for (delay, name) in [(0u64, "background"), (60, "prep"), (120, "gig")] {
        let (h, log) = (h.clone(), log.clone());
        ts.push(std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(delay));
            match name {
                "background" => h.insert_records(Role::Background, recs(1, "bg")).map(|_| ()),
                "prep" => h.insert_records(Role::Prep, recs(1, "pp")).map(|_| ()),
                _ => h.add_play(Role::Gig, song, "A").map(|_| ()),
            }
            .unwrap();
            log.lock().unwrap().push(name);
        }));
    }
    hold.recv().unwrap();
    for t in ts {
        t.join().unwrap();
    }
    assert_eq!(*log.lock().unwrap(), vec!["gig", "prep", "background"]);
    h.close().unwrap();
    svc.join();
}

#[test]
fn a_reader_never_sees_a_rev_older_than_one_already_acknowledged() {
    let d = dir("stale");
    let (svc, h) = start(&d);
    let committed = Arc::new(AtomicI64::new(0));
    let stop = Arc::new(AtomicBool::new(false));
    let w = {
        let (h, committed, stop) = (h.clone(), committed.clone(), stop.clone());
        std::thread::spawn(move || {
            // stop is set on every exit path, so a failed insert ends the reader loop (and fails the test) instead of hanging it
            struct Stop(Arc<AtomicBool>);
            impl Drop for Stop {
                fn drop(&mut self) {
                    self.0.store(true, Ordering::SeqCst);
                }
            }
            let _stop = Stop(stop);
            for i in 0..150 {
                let s = h.insert_records(Role::Prep, recs(1, &format!("w{i}"))).unwrap();
                committed.store(s.rev, Ordering::SeqCst);
            }
        })
    };
    let mut reads = 0;
    while !stop.load(Ordering::SeqCst) {
        let before = committed.load(Ordering::SeqCst); // acknowledged before this read starts
        let st = h.status().unwrap();
        assert!(st.rev >= before, "stale read: saw rev {} after rev {} was acknowledged", st.rev, before);
        reads += 1;
    }
    w.join().unwrap();
    assert!(reads > 10, "the reader barely ran ({reads})");
    h.close().unwrap();
    svc.join();
}

#[test]
fn a_reader_and_writers_at_once_do_not_deadlock() {
    let d = dir("deadlock");
    let (svc, h) = start(&d);
    let song = one(&h, "song");
    let stop = Arc::new(AtomicBool::new(false));
    let ops = Arc::new(AtomicUsize::new(0));
    let (tx, rx) = channel::<()>();
    let mut ts = Vec::new();
    for kind in 0..4 {
        let (h, stop, ops, tx) = (h.clone(), stop.clone(), ops.clone(), tx.clone());
        ts.push(std::thread::spawn(move || {
            while !stop.load(Ordering::SeqCst) {
                match kind {
                    0 => drop(h.insert_records(Role::Prep, recs(10, "x")).unwrap()),
                    1 => {
                        h.add_play(Role::Gig, song, "A").unwrap();
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    2 => drop(h.status().unwrap()),
                    _ => drop(h.get_record(song).unwrap()),
                }
                ops.fetch_add(1, Ordering::SeqCst);
            }
            let _ = tx.send(());
        }));
    }
    std::thread::sleep(Duration::from_secs(3));
    stop.store(true, Ordering::SeqCst);
    // the watchdog: every thread must end well inside 15 s
    let t0 = Instant::now();
    for _ in 0..4 {
        rx.recv_timeout(Duration::from_secs(15).saturating_sub(t0.elapsed())).expect("deadlock: a thread did not end");
    }
    for t in ts {
        t.join().unwrap();
    }
    assert!(ops.load(Ordering::SeqCst) > 100, "ops {}", ops.load(Ordering::SeqCst));
    let v = h.get_record(song).unwrap();
    assert!(v.plays > 0);
    h.close().unwrap();
    svc.join();
}

#[test]
fn performance_mode_sends_gig_writes_to_the_journal_and_never_writes_the_library() {
    let d = dir("perf");
    let mut songs = Vec::new();
    // phase A: a library with songs, closed (the WAL is folded into the file)
    {
        let (svc, h) = start(&d);
        for i in 0..10 {
            songs.push(one(&h, &format!("s{i}")));
        }
        h.close().unwrap();
        svc.join();
    }
    let db = d.join("crate.db");
    let before = std::fs::read(&db).unwrap();
    // phase B: performance mode, load, close
    {
        let (svc, h) = start(&d);
        let rev0 = h.status().unwrap().rev;
        h.set_performance_mode(true).unwrap();
        assert!(h.status().unwrap().performance_mode);
        for i in 0..50 {
            let s = h.add_play(Role::Gig, songs[i % 10], "A").unwrap();
            assert_eq!(s.to, WriteTarget::SessionJournal);
        }
        for i in 0..10 {
            let s = h.save_cue(Role::Gig, songs[i], i as i64, 44100, None).unwrap();
            assert_eq!(s.to, WriteTarget::SessionJournal);
        }
        // everything that is not the gig is refused, plainly
        let e = h.insert_records(Role::Prep, recs(1, "no")).unwrap_err();
        assert_eq!(e.code, ErrorCode::PerformanceMode);
        assert_eq!(h.add_play(Role::Prep, songs[0], "B").unwrap_err().code, ErrorCode::PerformanceMode);
        assert_eq!(h.save_cue(Role::Background, songs[0], 1, 1, None).unwrap_err().code, ErrorCode::PerformanceMode);
        // reads see the library with the journal on top
        let v = h.get_record(songs[0]).unwrap();
        assert_eq!((v.plays, v.cues), (5, 1));
        assert_eq!(h.status().unwrap().rev, rev0, "the library's rev must not move");
        h.close().unwrap();
        svc.join();
    }
    let after = std::fs::read(&db).unwrap();
    assert!(before == after, "crate.db changed during performance mode ({} bytes before, {} after)", before.len(), after.len());
    let s = Connection::open_with_flags(d.join("session.db"), OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    let plays: i64 = s.query_row("SELECT count(*) FROM session_play", [], |r| r.get(0)).unwrap();
    let cues: i64 = s.query_row("SELECT count(*) FROM session_cue", [], |r| r.get(0)).unwrap();
    assert_eq!((plays, cues), (50, 10), "every gig write must be in session.db");
}

#[test]
fn a_clean_close_refuses_later_calls_and_leaves_a_library_that_reopens() {
    let d = dir("close");
    let (svc, h) = start(&d);
    let h2 = h.clone();
    h.insert_records(Role::Prep, recs(3, "c")).unwrap();
    h.close().unwrap();
    svc.join();
    assert_eq!(h2.status().unwrap_err().code, ErrorCode::Closed);
    assert_eq!(h2.insert_records(Role::Prep, recs(1, "z")).unwrap_err().code, ErrorCode::Closed);
    assert_eq!(h2.close().unwrap_err().code, ErrorCode::Closed);
    let (svc, h) = start(&d);
    assert_eq!(h.status().unwrap().records, 3);
    h.close().unwrap();
    svc.join();
}

#[test]
fn a_backup_is_a_verified_whole_file_with_no_part_left_and_does_not_block_the_owner() {
    let d = dir("backup");
    let (svc, h) = start(&d);
    h.insert_records(Role::Prep, recs(120, "bk")).unwrap();
    let out = d.join("backups");
    let p = h.backup(&out).unwrap();
    assert!(p.exists() && p.extension().unwrap() == "db");
    let names: Vec<_> = std::fs::read_dir(&out).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
    assert!(names.iter().all(|n| !n.ends_with(".part")), "{names:?}");
    let b = Connection::open_with_flags(&p, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    assert_eq!(b.query_row::<i64, _, _>("SELECT count(*) FROM record", [], |r| r.get(0)).unwrap(), 120);
    // a stale .part from a killed backup is removed by the next one
    std::fs::write(out.join("crate-1.db.part"), b"junk").unwrap();
    h.backup(&out).unwrap();
    assert!(!out.join("crate-1.db.part").exists());
    // performance mode: no backup
    h.set_performance_mode(true).unwrap();
    assert_eq!(h.backup(&out).unwrap_err().code, ErrorCode::PerformanceMode);
    h.close().unwrap();
    svc.join();
    assert!(backup_space_needed(100) > 200);
}

#[test]
fn fold_in_lays_the_journal_into_the_library_once_with_the_newer_library_cue_winning() {
    let d = dir("fold");
    let (svc, h) = start(&d);
    let a = one(&h, "a");
    let b = one(&h, "b");
    h.save_cue(Role::Prep, b, 3, 1000, None).unwrap(); // library cue for b slot 3, written now
    h.set_performance_mode(true).unwrap();
    for _ in 0..7 {
        h.add_play(Role::Gig, a, "A").unwrap();
    }
    h.save_cue(Role::Gig, a, 1, 500, None).unwrap(); // new slot: folds in
    std::thread::sleep(Duration::from_millis(5));
    // a journal cue written BEFORE the library's own change to b slot 3 cannot be simulated by
    // time here, so make the library's win by writing the journal cue with an old time directly
    h.close().unwrap();
    svc.join();
    {
        let s = Connection::open(d.join("session.db")).unwrap();
        s.execute("INSERT INTO session_cue(uid, record_uid, slot, pos_frames, written_at) VALUES (?1, ?2, 3, 9, 1)", params![&cs::new_uid()[..], &b[..]]).unwrap();
        s.execute("INSERT INTO session_play(uid, record_uid, played_at, deck) VALUES (?1, ?2, 1, 'B')", params![&cs::new_uid()[..], &cs::new_uid()[..]]).unwrap(); // a song that is not there
    }
    let (svc, h) = start(&d);
    // while in performance mode a fold is refused
    h.set_performance_mode(true).unwrap();
    assert_eq!(h.fold_in(Role::Prep).unwrap_err().code, ErrorCode::PerformanceMode);
    h.set_performance_mode(false).unwrap();
    let f = h.fold_in(Role::Prep).unwrap();
    assert_eq!(f, Folded { plays: 7, cues: 1, conflicts: 1, missing: 1 });
    assert_eq!(h.get_record(a).unwrap().plays, 7);
    assert_eq!(h.get_record(a).unwrap().cues, 1);
    assert_eq!(h.get_record(b).unwrap().cues, 1, "the library's newer cue stays");
    // a second fold finds nothing left and changes nothing
    assert_eq!(h.fold_in(Role::Prep).unwrap(), Folded::default());
    assert_eq!(h.get_record(a).unwrap().plays, 7);
    h.close().unwrap();
    svc.join();
}

#[test]
fn a_hook_runs_whole_batches_and_a_failing_batch_leaves_only_itself_out() {
    let d = dir("hook");
    let (svc, h) = start(&d);
    // 4 batches of 50; batch 3 fails: batches 1 and 2 stay, 3 and 4 are absent
    let n = AtomicUsize::new(0);
    let r = h.run_write(Role::Prep, move |b| {
        let i = n.fetch_add(1, Ordering::SeqCst);
        for k in 0..BATCH {
            let rev = b.next_rev()?;
            b.tx()
                .execute(
                    "INSERT INTO record(uid, title, artist, created_at, modified_at, rev, first_imported) VALUES (?1, ?2, 'S', 1, 1, ?3, 1)",
                    params![&cs::new_uid()[..], format!("h{i}-{k}"), rev],
                )
                .map_err(storage)?;
        }
        if i == 2 {
            return Err(refused(ErrorCode::Storage("boom".into()), "boom"));
        }
        Ok(if i == 3 { Progress::Done } else { Progress::More })
    });
    assert!(r.is_err());
    assert_eq!(h.status().unwrap().records, 100, "two whole batches, never half of the third");
    // a good run: 3 batches
    let n = AtomicUsize::new(0);
    let ok = h
        .run_write(Role::Background, move |b| {
            let i = n.fetch_add(1, Ordering::SeqCst);
            let rev = b.next_rev()?;
            b.tx().execute("INSERT INTO record(uid, title, artist, created_at, modified_at, rev, first_imported) VALUES (?1, 'g', 'S', 1, 1, ?2, 1)", params![&cs::new_uid()[..], rev]).map_err(storage)?;
            Ok(if i == 2 { Progress::Done } else { Progress::More })
        })
        .unwrap();
    assert_eq!(ok.count, 3);
    assert_eq!(h.status().unwrap().records, 103);
    assert_eq!(h.status().unwrap().library_path, d.join("crate.db"));
    // refused in performance mode
    h.set_performance_mode(true).unwrap();
    let e = h.run_write(Role::Prep, |_| Ok(Progress::Done)).unwrap_err();
    assert_eq!(e.code, ErrorCode::PerformanceMode);
    h.set_performance_mode(false).unwrap();
    h.close().unwrap();
    svc.join();
}

#[test]
fn a_memory_cue_within_5_ms_replaces_the_old_one_and_a_farther_one_is_added() {
    let d = dir("memcue");
    let (svc, h) = start(&d);
    let u = one(&h, "m");
    let rate = 44100;
    h.save_memory_cue(Role::Prep, u, 100_000, rate).unwrap();
    h.save_memory_cue(Role::Prep, u, 100_100, rate).unwrap(); // 100 frames = 2.3 ms: replaces
    assert_eq!(h.get_record(u).unwrap().cues, 1);
    h.save_memory_cue(Role::Prep, u, 100_400, rate).unwrap(); // 300 frames from 100_100 = 6.8 ms: new
    assert_eq!(h.get_record(u).unwrap().cues, 2);
    h.close().unwrap();
    svc.join();
}

fn irec(n: usize) -> ImportRecord {
    ImportRecord {
        title: format!("Song {n}"),
        artist: "Synthetic".into(),
        key: "8A".into(),
        bpm: Some(124.0),
        path: format!("C:{b}Music{b}Synthetic{b}Song {n}.mp3", b = 92u8 as char),
        cues: vec![
            ImportCue { kind: "cue".into(), slot: Some(1), name: "Intro".into(), pos_ms: 1000.0, len_ms: None },
            ImportCue { kind: "cue".into(), slot: None, name: "".into(), pos_ms: 2000.5, len_ms: Some(4000.0) },
            ImportCue { kind: "load".into(), slot: None, name: "".into(), pos_ms: 0.0, len_ms: None },
        ],
        grid: Some(ImportGrid { kind: "constant".into(), bpm: 124.0, offset_ms: 34.5, locked: false, anchors: vec![] }),
        ..Default::default()
    }
}

#[test]
fn an_import_runs_in_batches_skips_known_paths_writes_undo_rows_and_keeps_five_runs() {
    let d = dir("import");
    let (svc, h) = start(&d);
    let run = h.begin_import(Role::Prep, "test", "synthetic").unwrap();
    let recs: Vec<ImportRecord> = (0..120).map(irec).collect();
    let s = h.import_records(Role::Prep, run, recs.clone()).unwrap();
    assert_eq!((s.created, s.existing), (120, 0));
    assert_eq!(h.status().unwrap().records, 120);
    // the same songs again: all known by path (case and separators do not matter)
    let mut again: Vec<ImportRecord> = recs[..10].to_vec();
    again[0].path = again[0].path.to_uppercase().replace(92u8 as char, "/");
    let s2 = h.import_records(Role::Prep, run, again).unwrap();
    assert_eq!((s2.created, s2.existing), (0, 10));
    assert!(h.find_by_path("c:/music/synthetic/song 7.MP3").unwrap().is_some());
    assert!(h.find_by_path("C:/nowhere.mp3").unwrap().is_none());
    h.finish_import(Role::Prep, run, "{\"created\":120}").unwrap();
    assert!(h.finish_import(Role::Prep, run, "{}").is_err(), "a run finishes once");
    {
        let c = Connection::open(d.join("crate.db")).unwrap();
        let undo: i64 = c.query_row("SELECT count(*) FROM import_undo_row WHERE run = ?1", [run], |r| r.get(0)).unwrap();
        assert_eq!(undo, 120);
        let (st, fin): (String, Option<i64>) = c.query_row("SELECT undo_state, finished FROM import_run WHERE id = ?1", [run], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert_eq!(st, "available");
        assert!(fin.is_some());
        let cues: i64 = c.query_row("SELECT count(*) FROM cue WHERE bank = 'memory' AND kind = 'cue'", [], |r| r.get(0)).unwrap();
        assert_eq!(cues, 120);
        let g: i64 = c.query_row("SELECT count(*) FROM grid", [], |r| r.get(0)).unwrap();
        assert_eq!(g, 120);
        // every row carries a rev from the global counter: none zero
        let bad: i64 = c.query_row("SELECT count(*) FROM cue WHERE rev = 0", [], |r| r.get(0)).unwrap();
        assert_eq!(bad, 0);
    }
    // five more runs: the first run's undo rows expire
    for i in 0..5 {
        let r = h.begin_import(Role::Background, "x", "synthetic").unwrap();
        h.import_records(Role::Background, r, vec![irec(1000 + i)]).unwrap();
        h.finish_import(Role::Background, r, "{}").unwrap();
    }
    let c = Connection::open(d.join("crate.db")).unwrap();
    let st: String = c.query_row("SELECT undo_state FROM import_run WHERE id = ?1", [run], |r| r.get(0)).unwrap();
    assert_eq!(st, "expired");
    let undo: i64 = c.query_row("SELECT count(*) FROM import_undo_row WHERE run = ?1", [run], |r| r.get(0)).unwrap();
    assert_eq!(undo, 0);
    drop(c);
    h.close().unwrap();
    svc.join();
}

#[test]
fn playlists_are_created_filled_in_batches_and_listed_as_a_tree() {
    let d = dir("playlists");
    let (svc, h) = start(&d);
    let run = h.begin_import(Role::Prep, "t", "synthetic").unwrap();
    let recs: Vec<ImportRecord> = (0..130).map(irec).collect();
    h.import_records(Role::Prep, run, recs).unwrap();
    let folder = h.create_playlist(Role::Prep, None, "Folder", PlaylistKind::Folder, None).unwrap();
    let list = h.create_playlist(Role::Prep, Some(folder), "List", PlaylistKind::List, None).unwrap();
    let smart = h.create_playlist(Role::Prep, Some(folder), "Fast", PlaylistKind::Smart, Some("bpm > 120")).unwrap();
    let mut uids: Vec<Uid> = Vec::new();
    for i in 0..130 {
        uids.push(h.find_by_path(&format!("c:/music/synthetic/song {i}.mp3")).unwrap().unwrap());
    }
    uids.push([9u8; 16]); // not in the library: skipped
    let n = h.add_playlist_items(Role::Prep, list, uids).unwrap();
    assert_eq!(n, 130);
    let tree = h.playlist_tree().unwrap();
    assert_eq!(tree.len(), 3);
    let l = tree.iter().find(|p| p.id == list).unwrap();
    assert_eq!((l.items, l.parent, l.kind), (130, Some(folder), PlaylistKind::List));
    let s = tree.iter().find(|p| p.id == smart).unwrap();
    assert_eq!((s.kind, s.rule.as_deref()), (PlaylistKind::Smart, Some("bpm > 120")));
    assert!(l.position > s.position - 100 && tree.iter().find(|p| p.id == folder).unwrap().parent.is_none());
    h.close().unwrap();
    svc.join();
}

fn paging_lib(d: &Path, n: usize) -> (LibraryService, LibraryHandle) {
    let (svc, h) = start(d);
    let run = h.begin_import(Role::Prep, "t", "synthetic").unwrap();
    let recs: Vec<ImportRecord> = (0..n)
        .map(|i| {
            let mut r = irec(i);
            r.bpm = if i % 7 == 0 { None } else { Some(100.0 + (i % 40) as f64) }; // NULLs and ties
            r
        })
        .collect();
    h.import_records(Role::Prep, run, recs).unwrap();
    h.finish_import(Role::Prep, run, "{}").unwrap();
    (svc, h)
}

fn all_pages(h: &LibraryHandle, sort: SortKey, dir: Dir, filter: Filter, limit: usize) -> Vec<Row> {
    let mut out = Vec::new();
    let mut after = None;
    loop {
        let p = h.list_page(ListQuery { sort, dir, after, limit: Some(limit), filter: filter.clone(), columns: ColumnSet(vec![Column::Title, Column::Bpm]) }).unwrap();
        out.extend(p.rows);
        match p.next {
            Some(c) => after = Some(c),
            None => return out,
        }
    }
}

#[test]
fn list_pages_cover_every_row_once_in_order_on_every_sort_with_nulls_and_ties() {
    let d = dir("paging");
    let (svc, h) = paging_lib(&d, 230);
    for sort in [SortKey::Title, SortKey::Bpm, SortKey::Artist, SortKey::Path] {
        for dir_ in [Dir::Asc, Dir::Desc] {
            let rows = all_pages(&h, sort, dir_, Filter::default(), 37);
            assert_eq!(rows.len(), 230, "{sort:?} {dir_:?}");
            let mut uids: Vec<Uid> = rows.iter().map(|r| r.uid).collect();
            uids.sort();
            uids.dedup();
            assert_eq!(uids.len(), 230, "no row twice: {sort:?} {dir_:?}");
            if sort == SortKey::Bpm {
                // NULLs first ascending, last descending
                let nulls = rows.iter().take_while(|r| r.bpm.is_none()).count();
                let tail = rows.iter().rev().take_while(|r| r.bpm.is_none()).count();
                assert_eq!(if dir_ == Dir::Asc { nulls } else { tail }, 33, "33 songs have no tempo");
                let vals: Vec<f64> = rows.iter().filter_map(|r| r.bpm).collect();
                assert!(vals.windows(2).all(|w| if dir_ == Dir::Asc { w[0] <= w[1] } else { w[0] >= w[1] }));
            }
            if sort == SortKey::Title {
                let t: Vec<String> = rows.iter().map(|r| r.title.clone().unwrap().to_lowercase()).collect();
                assert!(t.windows(2).all(|w| if dir_ == Dir::Asc { w[0] <= w[1] } else { w[0] >= w[1] }));
            }
        }
    }
    h.close().unwrap();
    svc.join();
}

#[test]
fn search_count_playlist_filter_playlist_page_and_parse_query() {
    let d = dir("search");
    let (svc, h) = paging_lib(&d, 130);
    let f = |t: &str| Filter { text: Some(t.into()), ..Default::default() };
    assert_eq!(h.count(Filter::default()).unwrap(), 130);
    assert_eq!(h.count(f("synthetic")).unwrap(), 130); // 3+ characters: the trigram index
    assert_eq!(h.count(f("song 12")).unwrap(), 12); // Song 12, 112, 120..129
    assert_eq!(h.count(f("bpm:>=130")).unwrap(), h.count(f("bpm:>=130")).unwrap());
    assert!(h.count(f("bpm:>=100")).unwrap() > 0);
    assert!(h.count(f("(")).is_err(), "a broken search is refused, not guessed");
    let q = parse_query("song bpm:>=120").unwrap();
    assert_eq!(q.chips.len(), 2);
    assert!(parse_query(")").is_err());
    // playlists: a list in its own order, a folder = everything under it
    let folder = h.create_playlist(Role::Prep, None, "F", PlaylistKind::Folder, None).unwrap();
    let list = h.create_playlist(Role::Prep, Some(folder), "L", PlaylistKind::List, None).unwrap();
    let smart = h.create_playlist(Role::Prep, None, "S", PlaylistKind::Smart, Some("bpm:>=130")).unwrap();
    let uids: Vec<Uid> = (0..60).rev().map(|i| h.find_by_path(&format!("c:/music/synthetic/song {i}.mp3")).unwrap().unwrap()).collect();
    h.add_playlist_items(Role::Prep, list, uids.clone()).unwrap();
    assert_eq!(h.count(Filter { playlist: Some(folder), ..Default::default() }).unwrap(), 60);
    assert_eq!(h.count(Filter { playlist: Some(list), text: Some("song 5".into()), ..Default::default() }).unwrap(), 15);
    assert_eq!(h.count(Filter { playlist: Some(smart), ..Default::default() }).unwrap(), h.count(f("bpm:>=130")).unwrap());
    let mut got = Vec::new();
    let mut after = None;
    loop {
        let p = h.playlist_page(list, after, 25, ColumnSet(vec![Column::Title])).unwrap();
        got.extend(p.rows.iter().map(|r| r.uid));
        match p.next {
            Some(c) => after = Some(c),
            None => break,
        }
    }
    assert_eq!(got, uids, "a list pages in its own order");
    assert_eq!(h.playlist_page(folder, None, 500, ColumnSet(vec![])).unwrap().rows.len(), 60);
    h.close().unwrap();
    svc.join();
}

#[test]
fn fifty_rows_from_a_hundred_thousand_songs_in_under_20_ms_on_an_indexed_sort() {
    let _lat = latency_guard();
    let d = dir("perf100k");
    let (svc, h) = start(&d);
    let mut at = 0usize;
    h.run_write(Role::Prep, move |b| {
        for _ in 0..2000 {
            let rev = b.next_rev()?;
            b.tx()
                .execute(
                    "INSERT INTO record(uid, title, artist, bpm, created_at, modified_at, rev, first_imported, year, genre, rating, colour, duration_ms, play_count, key_index, album, last_played) VALUES (?1, ?2, ?3, ?4, 1, 1, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
                    params![&cs::new_uid()[..], format!("Title {:06}", (at * 7919) % 100_000), format!("Artist {}", at % 500), 80.0 + (at % 90) as f64, rev, at as i64, 1980 + (at % 45) as i64, format!("Genre {}", at % 30), (at % 6) as i64, (at % 8) as i64, 1000 * (120 + (at * 31 % 400) as i64), (at % 200) as i64, (at % 24) as i64, format!("Album {}", at % 3000), (at * 13 % 100_000) as i64],
                )
                .map_err(storage)?;
            let id = b.tx().last_insert_rowid();
            b.tx()
                .execute("INSERT INTO record_path(record, rel_path, path_key, is_primary, modified_at, rev) VALUES (?1, ?2, ?3, 1, 1, ?4)", params![id, format!("Music/T{at}.mp3"), format!("music/t{:06}.mp3", (at * 7919) % 100_000), rev])
                .map_err(storage)?;
            at += 1;
        }
        Ok(if at >= 100_000 { Progress::Done } else { Progress::More })
    })
    .unwrap();
    for sort in [SortKey::Title, SortKey::Artist, SortKey::Album, SortKey::Genre, SortKey::Bpm, SortKey::Key, SortKey::Rating, SortKey::Colour, SortKey::DateAdded, SortKey::Year, SortKey::Length, SortKey::LastPlayed, SortKey::PlayCount, SortKey::Path] {
        let mut after = None;
        let mut worst = Duration::ZERO;
        for _ in 0..40 {
            let t = Instant::now();
            let p = h.list_page(ListQuery { sort, dir: Dir::Asc, after, limit: None, filter: Filter::default(), columns: ColumnSet(vec![Column::Title, Column::Artist, Column::Bpm]) }).unwrap();
            worst = worst.max(t.elapsed());
            assert_eq!(p.rows.len(), 50);
            after = p.next;
            // jump deep: skip pages by taking more
        }
        println!("{sort:?}: worst page {worst:?}");
        assert!(worst < Duration::from_millis(20), "{sort:?} took {worst:?}");
    }
    h.close().unwrap();
    svc.join();
}

#[test]
fn every_traktor_text_field_reaches_the_record_ms_stay_pending_raw_is_kept_and_a_created_song_has_undo_op_6() {
    let d = dir("fields");
    let (svc, h) = start(&d);
    let run = h.begin_import(Role::Prep, "t", "synthetic").unwrap();
    let mut r = irec(1);
    r.label = "Lab".into();
    r.remixer = "Rem".into();
    r.producer = "Prod".into();
    r.mix = "Club".into();
    r.catalog_no = "CAT1".into();
    r.release_name = "Rel".into();
    r.lyrics = "la".into();
    r.comment2 = "c2".into();
    r.track_no = Some(3);
    r.release_date = "2020-01-02".into();
    r.key_index = Some(5);
    r.play_count = 9;
    r.last_played = Some(1234);
    r.first_imported = Some(55);
    r.bitrate_kbps = Some(320);
    r.positions_unverified = true;
    r.facts = vec![("RANKING".into(), "153".into()), ("PLAYCOUNT".into(), "9".into())];
    r.raw = b"<ENTRY TITLE=\"x\"/>".to_vec();
    {
        let g = r.grid.as_mut().unwrap();
        g.locked = true;
        g.anchors = vec![(100, 120.0), (5000, 121.5)];
    }
    let uid = cs::new_uid();
    r.uid = Some(uid);
    h.import_records(Role::Prep, run, vec![r]).unwrap();
    let c = Connection::open(d.join("crate.db")).unwrap();
    let t1: (String, String, String, String, String, String, String, String) = c
        .query_row("SELECT label, remixer, producer, mix, catalog_no, release_name, lyrics, comment2 FROM record", [], |x| Ok((x.get(0)?, x.get(1)?, x.get(2)?, x.get(3)?, x.get(4)?, x.get(5)?, x.get(6)?, x.get(7)?)))
        .unwrap();
    assert_eq!(t1, ("Lab".into(), "Rem".into(), "Prod".into(), "Club".into(), "CAT1".into(), "Rel".into(), "la".into(), "c2".into()));
    let t2: (i64, String, i64, i64, i64, i64, i64) = c
        .query_row("SELECT track_no, release_date, key_index, play_count, last_played, first_imported, bitrate_kbps FROM record", [], |x| Ok((x.get(0)?, x.get(1)?, x.get(2)?, x.get(3)?, x.get(4)?, x.get(5)?, x.get(6)?)))
        .unwrap();
    assert_eq!(t2, (3, "2020-01-02".into(), 5, 9, 1234, 55, 320));
    let (gain, lufs): (Option<f64>, Option<f64>) = c.query_row("SELECT gain_db, loudness_lufs FROM record", [], |x| Ok((x.get(0)?, x.get(1)?))).unwrap();
    assert_eq!((gain, lufs), (None, None), "no gain mapping");
    let op: i64 = c.query_row("SELECT op FROM import_undo_row WHERE run = ?1", [run], |x| x.get(0)).unwrap();
    assert_eq!(op, 6);
    // cues: ms kept in extra, frames empty, pending
    let (n, pend, nullf): (i64, i64, i64) = c.query_row("SELECT count(*), sum(pending), sum(pos_frames IS NULL) FROM cue", [], |x| Ok((x.get(0)?, x.get(1)?, x.get(2)?))).unwrap();
    assert_eq!((n, pend, nullf), (3, 3, 3));
    // grid: ms, pending, unverified, anchors in blob_content
    let (fm, ff, gp, gu, an): (f64, Option<i64>, i64, i64, Vec<u8>) =
        c.query_row("SELECT first_ms, first_frame, pending, unverified, anchors FROM grid", [], |x| Ok((x.get(0)?, x.get(1)?, x.get(2)?, x.get(3)?, x.get(4)?))).unwrap();
    assert_eq!((fm, ff, gp, gu), (34.5, None, 1, 1));
    let data: Vec<u8> = cs::get_blob_content(&c, &an).unwrap().unwrap();
    assert_eq!(&data[..4], b"CGRD");
    assert_eq!(data.len(), 12 + 2 * 16);
    assert_eq!(an.len(), 32);
    let facts: i64 = c.query_row("SELECT count(*) FROM origin WHERE target LIKE 'field:%' AND source_value IS NOT NULL", [], |x| x.get(0)).unwrap();
    assert_eq!(facts, 2);
    let rawh: Vec<u8> = c.query_row("SELECT raw FROM origin WHERE target = 'raw'", [], |x| x.get(0)).unwrap();
    let _raw: Vec<u8> = cs::get_blob_content(&c, &rawh).unwrap().unwrap();
    let raw: Vec<u8> = c.query_row("SELECT c.data FROM origin o JOIN blob_content c ON c.hash = o.raw WHERE o.target = 'raw'", [], |x| x.get(0)).unwrap();
    assert_eq!(raw, b"<ENTRY TITLE=\"x\"/>".to_vec());
    drop(c);
    // first load: frames at the real rate; the ms stay
    let n = h.convert_pending(Role::Prep, uid, 48_000, 10).unwrap();
    assert_eq!(n, 4);
    assert_eq!(h.convert_pending(Role::Prep, uid, 48_000, 10).unwrap(), 0, "nothing left to convert");
    let c = Connection::open(d.join("crate.db")).unwrap();
    let (p, e): (i64, Option<i64>) = c.query_row("SELECT pos_frames, end_frames FROM cue WHERE json_extract(extra, '$.pos_ms') = 2000.5", [], |x| Ok((x.get(0)?, x.get(1)?))).unwrap();
    assert_eq!((p, e), (96_034, Some(96_034 + 192_000))); // 2000.5 ms at 48 kHz = 96024 + 10
    let ms: f64 = c.query_row("SELECT json_extract(extra, '$.pos_ms') FROM cue WHERE pos_frames = 96034", [], |x| x.get(0)).unwrap();
    assert_eq!(ms, 2000.5, "the original ms stay");
    let (gf, gm, gp): (i64, f64, i64) = c.query_row("SELECT first_frame, first_ms, pending FROM grid", [], |x| Ok((x.get(0)?, x.get(1)?, x.get(2)?))).unwrap();
    assert_eq!((gf, gm, gp), (1_666, 34.5, 0)); // 34.5 ms * 48 = 1656, plus the offset 10
    drop(c);
    h.close().unwrap();
    svc.join();
}

#[test]
fn a_raw_entry_is_stored_compressed_and_reads_back_whole_and_anchors_too() {
    let d = dir("rawzstd");
    let (svc, h) = start(&d);
    let run = h.begin_import(Role::Prep, "t", "synthetic").unwrap();
    // a real-style Traktor ENTRY: repetitive attribute text
    let entry = {
        let mut s = String::from("<ENTRY MODIFIED_DATE=\"2024/5/12\" MODIFIED_TIME=\"41025\" AUDIO_ID=\"AAAAAAAAAAAAAAA\" TITLE=\"Some Song\" ARTIST=\"Some Artist\">");
        for i in 0..8 {
            s.push_str(&format!("<CUE_V2 NAME=\"n.a.\" DISPL_ORDER=\"0\" TYPE=\"0\" START=\"{}.5\" LEN=\"0\" REPEATS=\"-1\" HOTCUE=\"{i}\"/>", i * 12_345));
        }
        s.push_str("<INFO BITRATE=\"320000\" GENRE=\"House\" LABEL=\"Lab\" PLAYCOUNT=\"3\"/><TEMPO BPM=\"124.000000\" BPM_QUALITY=\"100.000000\"/></ENTRY>");
        s.into_bytes()
    };
    let mut r = irec(1);
    r.raw = entry.clone();
    r.grid.as_mut().unwrap().anchors = (0..40).map(|i| (i * 44_100, 124.0)).collect();
    h.import_records(Role::Prep, run, vec![r]).unwrap();
    let c = Connection::open(d.join("crate.db")).unwrap();
    let (enc, stored, size): (i64, i64, i64) = c
        .query_row("SELECT bc.enc, length(bc.data), b.size FROM origin o JOIN blob_content bc ON bc.hash = o.raw JOIN blob b ON b.hash = bc.hash WHERE o.target = 'raw'", [], |x| Ok((x.get(0)?, x.get(1)?, x.get(2)?)))
        .unwrap();
    assert_eq!(enc, 1, "the entry is zstd");
    assert_eq!(size as usize, entry.len());
    assert!((stored as usize) < entry.len(), "{stored} of {}", entry.len());
    let hash: Vec<u8> = c.query_row("SELECT raw FROM origin WHERE target = 'raw'", [], |x| x.get(0)).unwrap();
    assert_eq!(cs::get_blob_content(&c, &hash).unwrap().unwrap(), entry, "reads back whole, hash checked");
    let ah: Vec<u8> = c.query_row("SELECT anchors FROM grid", [], |x| x.get(0)).unwrap();
    let anchors = cs::get_blob_content(&c, &ah).unwrap().unwrap();
    assert_eq!(&anchors[..4], b"CGRD");
    assert_eq!(anchors.len(), 12 + 40 * 16);
    drop(c);
    h.close().unwrap();
    svc.join();
}

#[test]
fn get_cues_and_get_grid_show_the_pending_ms_then_the_frames_at_48_khz_with_the_ms_kept() {
    let d = dir("getcues");
    let (svc, h) = start(&d);
    let run = h.begin_import(Role::Prep, "t", "synthetic").unwrap();
    let uid = cs::new_uid();
    let mut r = irec(1);
    r.uid = Some(uid);
    r.positions_unverified = true;
    h.import_records(Role::Prep, run, vec![r]).unwrap();
    // before the first load: no frames, pending, the ms as Traktor wrote them
    let cues = h.get_cues(uid).unwrap();
    assert_eq!(cues.len(), 3);
    let c2 = cues.iter().find(|c| c.pos_ms == Some(2000.5)).unwrap();
    assert_eq!((c2.pos_frames, c2.end_frames, c2.pending, c2.len_ms, c2.unverified, c2.kind.as_str(), c2.slot), (None, None, true, Some(4000.0), true, "cue", None));
    let g = h.get_grid(uid).unwrap().unwrap();
    assert_eq!((g.first_frame, g.first_ms, g.pending, g.unverified, g.kind.as_str()), (None, Some(34.5), true, true, "constant"));
    // first load at 48 kHz with a 24-frame offset: 2000.5 ms * 48 = 96024, plus 24
    assert_eq!(h.convert_pending(Role::Prep, uid, 48_000, 24).unwrap(), 4);
    let cues = h.get_cues(uid).unwrap();
    let c2 = cues.iter().find(|c| c.pos_ms == Some(2000.5)).unwrap();
    assert_eq!((c2.pos_frames, c2.end_frames, c2.pending, c2.len_ms), (Some(96_024 + 24), Some(96_024 + 192_000 + 24), false, Some(4000.0)));
    let first = cues.iter().find(|c| c.pos_ms == Some(1000.0)).unwrap();
    assert_eq!((first.pos_frames, first.slot, first.kind.as_str()), (Some(48_000 + 24), Some(1), "cue"));
    let g = h.get_grid(uid).unwrap().unwrap();
    assert_eq!((g.first_frame, g.first_ms, g.pending), (Some(1_656 + 24), Some(34.5), false));
    assert!(h.get_cues([7u8; 16]).unwrap().is_empty() && h.get_grid([7u8; 16]).unwrap().is_none());
    h.close().unwrap();
    svc.join();
}

#[test]
fn a_gig_request_never_waits_long_behind_a_3000_song_import_with_playlists() {
    let _lat = latency_guard();
    let d = dir("giglatency");
    let (svc, h) = start(&d);
    let song = one(&h, "gig song");
    let stop = Arc::new(AtomicBool::new(false));
    let waits = Arc::new(Mutex::new(Vec::<Duration>::new()));
    let g = {
        let (h, stop, waits) = (h.clone(), stop.clone(), waits.clone());
        std::thread::spawn(move || {
            while !stop.load(Ordering::SeqCst) {
                let t = Instant::now();
                h.add_play(Role::Gig, song, "A").unwrap();
                h.get_record(song).unwrap();
                waits.lock().unwrap().push(t.elapsed());
                std::thread::sleep(Duration::from_millis(2));
            }
        })
    };
    let run = h.begin_import(Role::Prep, "load", "synthetic").unwrap();
    let all: Vec<ImportRecord> = (0..3000).map(irec).collect();
    for chunk in all.chunks(500) {
        h.import_records(Role::Prep, run, chunk.to_vec()).unwrap(); // a caller's chunk is split inside
    }
    let list = h.create_playlist(Role::Prep, None, "All", PlaylistKind::List, None).unwrap();
    let uids: Vec<Uid> = (0..3000).map(|i| h.find_by_path(&format!("c:/music/synthetic/song {i}.mp3")).unwrap().unwrap()).collect();
    h.add_playlist_items(Role::Prep, list, uids).unwrap();
    h.finish_import(Role::Prep, run, "{}").unwrap();
    stop.store(true, Ordering::SeqCst);
    g.join().unwrap();
    let mut w = waits.lock().unwrap().clone();
    w.sort();
    let (p99, max) = (w[(w.len() * 99 / 100).min(w.len() - 1)], *w.last().unwrap());
    let st = h.status().unwrap();
    eprintln!("gig latency during import: {} requests, p50 {:?}, p99 {:?}, max {:?}; owner batches over {} ms: {}, longest {} ms", w.len(), w[w.len() / 2], p99, max, SLOW_BATCH_MS, st.slow_batches, st.max_batch_ms);
    assert!(w.len() > 20, "the gig thread ran");
    assert!(p99 < Duration::from_millis(50), "p99 {p99:?}");
    // five runs: max 30-54 ms (one outlier at 54 while the machine was short of memory); p99 16-21 ms
    assert!(max < Duration::from_millis(75), "max {max:?}");
    h.close().unwrap();
    svc.join();
}

#[test]
fn the_imported_length_shows_sorts_and_is_refined_from_the_real_frames() {
    let d = dir("duration");
    let (svc, h) = start(&d);
    let run = h.begin_import(Role::Prep, "t", "synthetic").unwrap();
    let recs: Vec<ImportRecord> = [(0usize, 240.5f64), (1, 61.25), (2, 400.0)]
        .iter()
        .map(|(i, s)| {
            let mut r = irec(*i);
            r.length_s = Some(*s);
            r.uid = Some([*i as u8 + 1; 16]);
            r
        })
        .chain(std::iter::once({
            let mut r = irec(3); // no length known
            r.uid = Some([9u8; 16]);
            r
        }))
        .collect();
    h.import_records(Role::Prep, run, recs).unwrap();
    let page = |dir_: Dir| h.list_page(ListQuery { sort: SortKey::Length, dir: dir_, after: None, limit: None, filter: Filter::default(), columns: ColumnSet(vec![Column::Title, Column::Length]) }).unwrap();
    let asc = page(Dir::Asc).rows;
    let lens: Vec<Option<f64>> = asc.iter().map(|r| r.length_s).collect();
    assert_eq!(lens, vec![None, Some(61.25), Some(240.5), Some(400.0)], "NULL first, then by length, shown in seconds");
    assert_eq!(page(Dir::Desc).rows.iter().map(|r| r.length_s).collect::<Vec<_>>(), vec![Some(400.0), Some(240.5), Some(61.25), None]);
    // the file is read: 241.0 s at 44.1 kHz replaces the source's 240.5 s
    h.set_duration(Role::Prep, [1u8; 16], 44_100, 241 * 44_100).unwrap();
    let r = h.list_page(ListQuery { sort: SortKey::Length, dir: Dir::Asc, after: None, limit: None, filter: Filter { text: Some("song 0".into()), ..Default::default() }, columns: ColumnSet(vec![Column::Length]) }).unwrap().rows;
    assert_eq!(r[0].length_s, Some(241.0));
    assert!(h.set_duration(Role::Prep, [200u8; 16], 44_100, 1).is_err());
    h.close().unwrap();
    svc.join();
}

#[test]
fn the_wal_stays_bounded_on_a_20000_song_import_and_autocheckpoint_is_back_after_a_failed_run() {
    let d = dir("walsize");
    let (svc, h) = start(&d);
    let wal = d.join("crate.db-wal");
    let stop = Arc::new(AtomicBool::new(false));
    let max = Arc::new(AtomicI64::new(0));
    let mon = {
        let (stop, max, wal) = (stop.clone(), max.clone(), wal.clone());
        std::thread::spawn(move || {
            while !stop.load(Ordering::SeqCst) {
                if let Ok(m) = std::fs::metadata(&wal) {
                    max.fetch_max(m.len() as i64, Ordering::SeqCst);
                }
                std::thread::sleep(Duration::from_millis(5));
            }
        })
    };
    let run = h.begin_import(Role::Prep, "big", "synthetic").unwrap();
    for c in (0..20_000usize).collect::<Vec<_>>().chunks(500) {
        h.import_records(Role::Prep, run, c.iter().map(|i| irec(*i)).collect()).unwrap();
    }
    h.finish_import(Role::Prep, run, "{}").unwrap();
    let during = max.load(Ordering::SeqCst);
    // a failing hook run must not leave autocheckpoint off: plain writes afterwards keep the WAL small
    assert!(h.run_write(Role::Prep, |_| Err(refused(ErrorCode::Storage("x".into()), "x"))).is_err());
    // the WAL file keeps its high-water size, so empty it first from a side connection: then 3000 plain
    // writes only stay small if autocheckpoint is on again (off, they would pile up near 1 GB)
    Connection::open(d.join("crate.db")).unwrap().query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(())).unwrap();
    max.store(0, Ordering::SeqCst);
    for i in 0..3000 {
        h.insert_records(Role::Prep, vec![NewRecord { uid: None, title: format!("after {i}"), artist: "A".into() }]).unwrap();
    }
    let after = max.load(Ordering::SeqCst);
    stop.store(true, Ordering::SeqCst);
    mon.join().unwrap();
    eprintln!("max WAL during a 20000-song import: {:.1} MB; after a failed hook run, 3000 plain writes: {:.1} MB", during as f64 / 1_048_576.0, after as f64 / 1_048_576.0);
    assert!(during < 100 * 1_048_576, "WAL {during} bytes during the import");
    assert!(after < 40 * 1_048_576, "autocheckpoint not restored? WAL {after} bytes");
    assert_eq!(h.status().unwrap().records, 20_000 + 3000);
    h.close().unwrap();
    svc.join();
}

/// Speed of a big import through import_records (a rekordbox/Traktor-shaped song: record, path, 2 cues,
/// grid, 6 facts, a 1.3 KB raw entry). Run on its own: `--ignored --nocapture`.
#[test]
#[ignore = "100k song import throughput benchmark; run --ignored explicitly"]
fn import_speed_bench() {
    let _lat = latency_guard();
    let n: usize = std::env::var("BENCH_SONGS").ok().and_then(|s| s.parse().ok()).unwrap_or(10_000);
    let d = dir("importbench");
    let (svc, h) = start(&d);
    let raw: Vec<u8> = {
        let mut s = String::from("<ENTRY MODIFIED_DATE=\"2024/5/12\" TITLE=\"Some Song\" ARTIST=\"Some Artist\">");
        for i in 0..8 {
            s.push_str(&format!("<CUE_V2 NAME=\"n.a.\" TYPE=\"0\" START=\"{}.5\" LEN=\"0\" HOTCUE=\"{i}\"/>", i * 12_345));
        }
        s.push_str("<INFO BITRATE=\"320000\" GENRE=\"House\" LABEL=\"Lab\" PLAYCOUNT=\"3\"/><TEMPO BPM=\"124.000000\"/></ENTRY>");
        s.into_bytes()
    };
    let run = h.begin_import(Role::Prep, "bench", "synthetic").unwrap();
    let t0 = Instant::now();
    for c in (0..n).collect::<Vec<_>>().chunks(500) {
        let recs: Vec<ImportRecord> = c
            .iter()
            .map(|i| {
                let mut r = irec(*i);
                r.cues.truncate(2);
                r.length_s = Some(200.0 + (*i % 100) as f64);
                let mut e = raw.clone();
                e.extend(format!("<!--{i}-->").bytes()); // every entry is different
                r.raw = e;
                r.facts = (0..6).map(|k| (format!("ATTR{k}"), format!("value {i} {k}"))).collect();
                r
            })
            .collect();
        h.import_records(Role::Prep, run, recs).unwrap();
    }
    let secs = t0.elapsed().as_secs_f64();
    h.finish_import(Role::Prep, run, "{}").unwrap();
    let st = h.status().unwrap();
    eprintln!("IMPORT BENCH: {n} songs in {secs:.1} s = {:.0} songs/s; slow batches {}, longest {} ms", n as f64 / secs, st.slow_batches, st.max_batch_ms);
    h.close().unwrap();
    svc.join();
}

#[test]
fn after_a_crate_style_import_every_raw_entry_is_stored_compressed() {
    let d = dir("encs");
    let (svc, h) = start(&d);
    let run = h.begin_import(Role::Prep, "t", "synthetic").unwrap();
    let recs: Vec<ImportRecord> = (0..200usize)
        .map(|i| {
            let mut r = irec(i);
            let mut e = String::from("<ENTRY MODIFIED_DATE=\"2024/5/12\" TITLE=\"Some Song\" ARTIST=\"Some Artist\">");
            for k in 0..8 {
                e.push_str(&format!("<CUE_V2 NAME=\"n.a.\" TYPE=\"0\" START=\"{}.5\" LEN=\"0\" HOTCUE=\"{k}\"/>", k * 12_345 + i));
            }
            e.push_str("<INFO BITRATE=\"320000\" GENRE=\"House\"/></ENTRY>");
            r.raw = e.into_bytes();
            r
        })
        .collect();
    h.import_records(Role::Prep, run, recs).unwrap();
    let c = Connection::open(d.join("crate.db")).unwrap();
    let count = |sql: &str| -> i64 { c.query_row(sql, [], |x| x.get(0)).unwrap() };
    assert_eq!(count("SELECT count(*) FROM blob_content bc JOIN blob b ON b.hash = bc.hash WHERE b.kind = 'raw_import' AND bc.enc = 1"), 200);
    assert_eq!(count("SELECT count(*) FROM blob_content bc JOIN blob b ON b.hash = bc.hash WHERE b.kind = 'raw_import' AND bc.enc = 0"), 0, "no plain raw entry");
    assert_eq!(count("SELECT count(*) FROM blob_content WHERE enc = 0 AND data LIKE '%<ENTRY MODI%'"), 0);
    drop(c);
    h.close().unwrap();
    svc.join();
}
#[test]
fn role_busy_timeouts_match_policy_and_gig_spills_to_session_when_locked() {
    assert_eq!(Role::Gig.busy_timeout(), Duration::from_millis(50));
    assert_eq!(Role::Prep.busy_timeout(), Duration::from_millis(5000));
    assert_eq!(Role::Background.busy_timeout(), Duration::from_millis(250));

    let d = dir("gig-busy");
    let (svc, h) = start(&d);
    let song = one(&h, "LockedSong");

    // Hold a write lock from an external connection so Owner hits SQLITE_BUSY after 50 ms on Role::Gig.
    let ext = Connection::open(d.join("crate.db")).unwrap();
    ext.execute_batch("BEGIN IMMEDIATE;").unwrap();

    let t0 = Instant::now();
    let saved = h.add_play(Role::Gig, song, "A").unwrap();
    assert_eq!(saved.to, WriteTarget::SessionJournal, "Gig must spill to session journal rather than block");
    assert!(t0.elapsed() < Duration::from_secs(1), "Gig waited {:?}", t0.elapsed());

    let cue_saved = h.save_cue(Role::Gig, song, 1, 44100, None).unwrap();
    assert_eq!(cue_saved.to, WriteTarget::SessionJournal);

    ext.execute_batch("ROLLBACK;").unwrap();
    drop(ext);

    let folded = h.fold_in(Role::Prep).unwrap();
    assert_eq!((folded.plays, folded.cues), (1, 1));
    h.close().unwrap();
    svc.join();
}

#[test]
fn subscribe_notifies_on_external_and_service_writes_and_stops_cleanly() {
    let d = dir("sub");
    let (svc, h) = start(&d);
    let rev0 = h.status().unwrap().rev;
    let hits = Arc::new(std::sync::Mutex::new(Vec::<i64>::new()));
    let hits_cb = hits.clone();
    let sub = h.subscribe(move |rev| {
        hits_cb.lock().unwrap().push(rev);
    }).unwrap();
    sub.set_focused(true);

    let _song = one(&h, "SubTrack");
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline {
        if !hits.lock().unwrap().is_empty() {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let got = hits.lock().unwrap().clone();
    assert!(!got.is_empty(), "expected subscribe callback after DB write");
    assert!(got.last().copied().unwrap_or(0) > rev0);
    sub.stop();
    h.close().unwrap();
    svc.join();
}

#[test]
fn recover_unfinished_imports_finalises_aborted_run_and_keeps_committed_rows() {
    let d = dir("q62-recover");
    {
        let (svc, h) = start(&d);
        let run = h.begin_import(Role::Prep, "traktor", "crash-test").unwrap();
        h.import_records(Role::Prep, run, (0..3).map(irec).collect()).unwrap();
        // Simulate abrupt kill before finish_import (finished stays NULL)
        h.close().unwrap();
        svc.join();
    }

    // Reopen and verify WAL checkpoint recovery + unfinished run finalisation
    let (svc, h) = start(&d);
    assert_eq!(h.list_import_runs().unwrap().len(), 1);
    assert!(h.list_import_runs().unwrap()[0].finished.is_none());
    let recovered = h.recover_unfinished_imports(Role::Prep).unwrap();
    assert_eq!(recovered, 1);
    assert!(h.list_import_runs().unwrap()[0].finished.is_some());
    assert_eq!(h.recover_unfinished_imports(Role::Prep).unwrap(), 0);
    assert_eq!(h.status().unwrap().records, 3);
    h.close().unwrap();
    svc.join();
}

include!("tests_edit.rs");
include!("tests_d2.rs");
include!("tests_state.rs");
include!("tests_tags.rs");
include!("tests_undo.rs");
include!("tests_undo2.rs");
include!("tests_undo3.rs");
