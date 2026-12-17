//! The apply step on the library service (write path, sub-slice 3): `apply_via_service` runs the import as
//! `run_write` batches (Role::Background), whole or absent, with the undo rows in each batch's transaction.

use combine_adapters::diff::{diff, ImportDiff};
use combine_adapters::matcher::{plan, LibView};
use combine_adapters::merge::{apply, apply_via_service, ApplyError, ApplyOptions};
use combine_adapters::rekordbox_xml::{self, Collection};
use combine_adapters::undo::undo;
use combine_library::{LibraryHandle, LibraryService, Role};
use rusqlite::{params, types::ValueRef, Connection, OpenFlags};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn tmp_dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join("combine-adapters-service-tests").join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn uri(p: &str) -> String {
    format!("file://localhost/{}", p.replace('\\', "/").replace(' ', "%20"))
}

fn song_path(i: usize) -> String {
    format!("D:/Music/t{i}.mp3")
}

/// A library of `n` songs (each with a path and a sample rate) and the rekordbox export that adds a title,
/// an artist, two hot cues, a grid and a playlist entry to each.
fn world(name: &str, n: usize) -> (PathBuf, String) {
    let d = tmp_dir(name);
    let db = d.join("crate.db");
    {
        let mut l = crate_schema::open(&db).unwrap();
        let tx = l.conn.transaction().unwrap();
        for i in 0..n {
            let mut u = [0u8; 16];
            u[..8].copy_from_slice(&(i as u64 + 1).to_le_bytes());
            tx.execute("INSERT INTO record(uid, sample_rate, created_at, modified_at, rev) VALUES (?1, 44100, 0, 0, 1)", params![&u[..]]).unwrap();
            let id = tx.last_insert_rowid();
            let p = song_path(i);
            tx.execute("INSERT INTO record_path(record, rel_path, path_key, is_primary, modified_at, rev) VALUES (?1, ?2, lower(?2), 1, 0, 1)", params![id, p]).unwrap();
        }
        tx.commit().unwrap();
    }
    let mut tracks = String::new();
    let mut keys = String::new();
    for i in 0..n {
        tracks.push_str(&format!(
            "<TRACK TrackID=\"{id}\" Name=\"Title {i}\" Artist=\"Artist {a}\" Location=\"{loc}\"><TEMPO Inizio=\"0.025\" Bpm=\"128.00\" Metro=\"4/4\" Battito=\"1\"/>\
             <POSITION_MARK Name=\"\" Type=\"0\" Start=\"10.000\" Num=\"0\" Red=\"255\" Green=\"55\" Blue=\"111\"/>\
             <POSITION_MARK Name=\"\" Type=\"0\" Start=\"20.000\" Num=\"1\" Red=\"1\" Green=\"2\" Blue=\"3\"/></TRACK>",
            id = i + 1,
            a = i % 50,
            loc = uri(&song_path(i))
        ));
        keys.push_str(&format!("<TRACK Key=\"{}\"/>", i + 1));
    }
    let xml = format!(
        "<DJ_PLAYLISTS><PRODUCT Name=\"rekordbox\" Version=\"7.2.20\"/><COLLECTION Entries=\"{n}\">{tracks}</COLLECTION><PLAYLISTS><NODE Type=\"0\" Name=\"ROOT\" Count=\"1\">\
         <NODE Name=\"All\" Type=\"1\" KeyType=\"0\" Entries=\"{n}\">{keys}</NODE></NODE></PLAYLISTS></DJ_PLAYLISTS>"
    );
    (db, xml)
}

fn make_diff(db: &Path, xml: &str) -> (Collection, ImportDiff) {
    let col = rekordbox_xml::read(xml.as_bytes()).unwrap();
    let c = Connection::open_with_flags(db, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    let view = LibView::from_conn(&c).unwrap();
    let p = plan(&col, &view);
    let d = diff(&col, &p, db).unwrap();
    (col, d)
}

fn start(db: &Path) -> (LibraryService, LibraryHandle) {
    LibraryService::start(db, &db.with_file_name("session.db")).unwrap()
}

fn opts(db: &Path) -> ApplyOptions {
    ApplyOptions { backup_dir: Some(db.with_file_name("backups")), ..Default::default() }
}

fn scalar(db: &Path, sql: &str) -> i64 {
    let c = Connection::open_with_flags(db, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    c.query_row(sql, [], |r| r.get(0)).unwrap()
}

/// Rows of the data tables as sorted text, without times and the change counter.
fn dump(db: &Path) -> String {
    let c = Connection::open_with_flags(db, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    let skip = ["modified_at", "rev", "added_at", "first_seen", "started", "finished", "written_rev", "import_run"];
    let mut out = String::new();
    for t in ["record", "cue", "grid", "playlist", "playlist_item", "origin", "import_undo_row", "blob"] {
        let mut st = c.prepare(&format!("SELECT * FROM {t}")).unwrap();
        let names: Vec<String> = st.column_names().iter().map(|s| s.to_string()).collect();
        let mut rows = Vec::new();
        let mut q = st.query([]).unwrap();
        while let Some(r) = q.next().unwrap() {
            let mut line = String::new();
            for (i, n) in names.iter().enumerate() {
                if skip.contains(&n.as_str()) {
                    continue;
                }
                let v = match r.get_ref(i).unwrap() {
                    ValueRef::Null => "NULL".to_string(),
                    ValueRef::Integer(x) => x.to_string(),
                    ValueRef::Real(x) => format!("{x}"),
                    ValueRef::Text(x) => String::from_utf8_lossy(x).to_string(),
                    ValueRef::Blob(x) => format!("blob:{}", crate_schema::hex(x)),
                };
                line.push_str(&format!("{n}={v}|"));
            }
            rows.push(line);
        }
        rows.sort();
        out.push_str(&format!("== {t} ({})\n{}\n", rows.len(), rows.join("\n")));
    }
    out
}

#[test]
fn the_service_route_writes_exactly_what_the_plain_route_writes() {
    let (db_a, xml) = world("same-a", 120);
    let (db_b, _) = world("same-b", 120);
    // plain route on A
    let (col, d) = make_diff(&db_a, &xml);
    let mut conn = Connection::open(&db_a).unwrap();
    conn.execute_batch("PRAGMA foreign_keys = ON").unwrap();
    let ra = apply(&mut conn, &col, &d, &mut || Ok("bk".to_string()), &ApplyOptions::default()).unwrap();
    drop(conn);
    // service route on B
    let (col, d) = make_diff(&db_b, &xml);
    let (svc, h) = start(&db_b);
    let rb = apply_via_service(&h, Arc::new(col), Arc::new(d), &opts(&db_b)).unwrap();
    assert_eq!((ra.fields, ra.cues, ra.grids, ra.items, ra.playlists), (rb.fields, rb.cues, rb.grids, rb.items, rb.playlists));
    assert!(rb.batch_ms.len() >= 4, "run row + 6 batches of 20 + playlist + finish: {}", rb.batch_ms.len());
    h.close().unwrap();
    svc.join();
    assert_eq!(dump(&db_a), dump(&db_b), "records, cues, grids, playlists, items, origin, undo rows and blobs are the same");
    // finished, with undo available and one undo row per change
    let c = Connection::open(&db_b).unwrap();
    let (fin, st, rows): (i64, String, i64) = c
        .query_row("SELECT finished IS NOT NULL, undo_state, (SELECT count(*) FROM import_undo_row) FROM import_run", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap();
    assert_eq!((fin, st.as_str()), (1, "available"));
    assert_eq!(rows as usize, rb.fields + rb.cues + rb.grids + rb.playlists + rb.items);
    drop(c);
    // and undo through a plain connection restores the data
    let mut conn = Connection::open(&db_b).unwrap();
    conn.execute_batch("PRAGMA foreign_keys = ON").unwrap();
    let u = undo(&mut conn, rb.import_run.unwrap()).unwrap();
    assert!(u.skipped.is_empty(), "{:?}", u.skipped);
    assert_eq!(scalar(&db_b, "SELECT count(*) FROM cue"), 0);
}

#[test]
fn refusals_write_nothing_and_ask_for_no_backup() {
    let (db, xml) = world("refuse", 60);
    let (col, d) = make_diff(&db, &xml);
    let (col, d) = (Arc::new(col), Arc::new(d));
    let (svc, h) = start(&db);
    let o = ApplyOptions { refuse_reason: Some("DJ power mode is on".into()), ..opts(&db) };
    assert_eq!(apply_via_service(&h, col.clone(), d.clone(), &o).unwrap_err(), ApplyError::Refused("DJ power mode is on".into()));
    h.set_performance_mode(true).unwrap();
    assert!(matches!(apply_via_service(&h, col.clone(), d.clone(), &opts(&db)), Err(ApplyError::Refused(_))));
    h.set_performance_mode(false).unwrap();
    // no backup folder: refused before any write
    assert!(matches!(apply_via_service(&h, col.clone(), d.clone(), &ApplyOptions::default()), Err(ApplyError::BackupFailed(_))));
    // stale: somebody wrote after the diff
    h.insert_records(Role::Prep, vec![combine_library::NewRecord { uid: None, title: "x".into(), artist: "y".into() }]).unwrap();
    assert!(matches!(apply_via_service(&h, col.clone(), d.clone(), &opts(&db)), Err(ApplyError::Stale { .. })));
    assert_eq!(scalar(&db, "SELECT count(*) FROM import_run"), 0);
    assert_eq!(scalar(&db, "SELECT count(*) FROM cue"), 0);
    h.close().unwrap();
    svc.join();
    // a closed service
    let (db2, xml2) = world("closed", 10);
    let (col, d) = make_diff(&db2, &xml2);
    let (svc, h) = start(&db2);
    h.close().unwrap();
    svc.join();
    assert!(apply_via_service(&h, Arc::new(col), Arc::new(d), &opts(&db2)).is_err());
}

#[test]
fn performance_mode_switched_on_mid_import_keeps_whole_batches_and_a_rerun_completes() {
    let (db, xml) = world("perf-mid", 1500);
    let (col, d) = make_diff(&db, &xml);
    let (col, d) = (Arc::new(col), Arc::new(d));
    let (svc, h) = start(&db);
    let h2 = h.clone();
    let dbp = db.clone();
    let flip = std::thread::spawn(move || {
        // wait for some batches to land, then switch performance mode on (a gig write runs between batches)
        let t = Instant::now();
        while t.elapsed() < Duration::from_secs(60) {
            let c = Connection::open_with_flags(&dbp, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
            let cues: i64 = c.query_row("SELECT count(*) FROM cue", [], |r| r.get(0)).unwrap_or(0);
            if cues >= 400 {
                break;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        h2.set_performance_mode(true).unwrap();
    });
    let r = apply_via_service(&h, col.clone(), d.clone(), &opts(&db));
    flip.join().unwrap();
    assert!(matches!(r, Err(ApplyError::Refused(_))), "{r:?}");
    let cues = scalar(&db, "SELECT count(*) FROM cue");
    assert!((400..3000).contains(&cues), "some batches landed, not all: {cues}");
    assert_eq!(cues % 40, 0, "whole batches only (20 tracks x 2 cues): {cues}");
    assert_eq!(scalar(&db, "SELECT finished IS NULL FROM import_run"), 1, "the run is unfinished");
    let undo_rows = scalar(&db, "SELECT count(*) FROM import_undo_row");
    let origin_rows = scalar(&db, "SELECT count(*) FROM origin");
    assert_eq!(undo_rows, origin_rows, "every landed change has its undo row and origin row (same transaction)");
    // performance mode off: a re-run (a new diff: only what is still missing) completes the import
    h.set_performance_mode(false).unwrap();
    let (col2, d2) = make_diff(&db, &xml);
    let rep = apply_via_service(&h, Arc::new(col2), Arc::new(d2), &ApplyOptions { resume: true, ..opts(&db) }).unwrap();
    assert!(rep.cues > 0 && rep.cues < 3000);
    assert_eq!(scalar(&db, "SELECT count(*) FROM cue"), 3000);
    assert_eq!(scalar(&db, "SELECT count(*) FROM grid"), 1500);
    h.close().unwrap();
    svc.join();
}

/// A gig request is served between batches: while a 3000-track import runs, a gig thread writes and reads
/// the library; its answers must stay fast (p99 <= 50 ms; a batch above 25 ms is listed in the report).
#[test]
fn a_gig_request_during_an_import_is_answered_between_batches() {
    // five runs: is the slowest batch / gig wait reproducible, and which step is it?
    for round in 0..5 {
        gig_round(round);
    }
}

fn step_label(idx: usize, batches: usize) -> &'static str {
    if idx == 0 {
        "run-row batch"
    } else if idx == batches - 1 {
        "finishing batch (counts, retention)"
    } else if idx > 150 {
        "playlist batch (100 items)"
    } else {
        "10-track batch"
    }
}

fn gig_round(round: usize) {
    let (db, xml) = world(&format!("gig{round}"), 3000);
    let (col, d) = make_diff(&db, &xml);
    let (col, d) = (Arc::new(col), Arc::new(d));
    let (svc, h) = start(&db);
    let stop = Arc::new(AtomicBool::new(false));
    let (h2, stop2) = (h.clone(), stop.clone());
    let go = Arc::new(AtomicBool::new(false));
    let go2 = go.clone();
    let mut uid = [0u8; 16];
    uid[..8].copy_from_slice(&1u64.to_le_bytes());
    let t = Instant::now();
    let wal = db.with_file_name("crate.db-wal");
    let gig = std::thread::spawn(move || {
        let mut lat = Vec::new();
        while !go.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(1)); // wait for the import to start: a gig write before it would make its diff stale
        }
        let mut slow: Vec<(f64, f64, u64)> = Vec::new(); // (ms since the import began, wait ms, WAL bytes then)
        while !stop2.load(Ordering::SeqCst) {
            let at = t.elapsed().as_secs_f64() * 1000.0;
            let t1 = Instant::now();
            h2.add_play(Role::Gig, uid, "A").unwrap();
            let w = t1.elapsed().as_secs_f64() * 1000.0;
            lat.push(w);
            if w > 20.0 {
                slow.push((at, w, std::fs::metadata(&wal).map(|m| m.len()).unwrap_or(0)));
            }
            let t1 = Instant::now();
            h2.get_record(uid).unwrap();
            lat.push(t1.elapsed().as_secs_f64() * 1000.0);
            std::thread::sleep(Duration::from_millis(3));
        }
        (lat, slow)
    });
    let hook = combine_adapters::merge::BatchHook(Arc::new(move |step| {
        if step >= 1 {
            go2.store(true, Ordering::SeqCst); // the import is past its stale check and backup
        }
    }));
    let rep = apply_via_service(&h, col, d, &ApplyOptions { on_batch: Some(hook), ..opts(&db) }).unwrap();
    let took = t.elapsed();
    stop.store(true, Ordering::SeqCst);
    let (mut lat, slow) = gig.join().unwrap();
    lat.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let p = |q: f64| lat[((lat.len() as f64 * q) as usize).min(lat.len() - 1)];
    let mut top: Vec<(usize, f64)> = rep.batch_ms.iter().cloned().enumerate().collect();
    top.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
    let nb = rep.batch_ms.len();
    println!(
        "round {round}: slowest batches: {}",
        top.iter().take(3).map(|(i, ms)| format!("#{i} {:.1} ms ({})", ms, step_label(*i, nb))).collect::<Vec<_>>().join("; ")
    );
    for (at, w, wal) in slow.iter().take(6) {
        println!("round {round}:   gig wait {w:.1} ms at {at:.0} ms into the import, WAL {:.1} MB", *wal as f64 / 1048576.0);
    }
    let mut b = rep.batch_ms.clone();
    b.sort_by(|a, b| a.partial_cmp(b).unwrap());
    println!(
        "import 3000 tracks via the service: {:?}, {} batches (median {:.1} ms, max {:.1} ms); gig: {} calls, p50 {:.2} ms, p99 {:.2} ms, max {:.2} ms",
        took,
        b.len(),
        b[b.len() / 2],
        b[b.len() - 1],
        lat.len(),
        p(0.5),
        p(0.99),
        lat[lat.len() - 1]
    );
    assert!(lat.len() >= 20, "the gig thread really ran: {}", lat.len());
    assert!(p(0.99) <= 50.0, "gig p99 {:.2} ms", p(0.99));
    h.close().unwrap();
    svc.join();
    assert_eq!(scalar(&db, "SELECT count(*) FROM cue"), 6000);
}

// ---- the 100k apply budget (run on its own: cargo test --release --test service apply_100k -- --ignored --nocapture) ----

#[cfg(windows)]
fn mem_mb() -> (f64, f64) {
    #[repr(C)]
    struct Pmc {
        cb: u32,
        page_faults: u32,
        peak_ws: usize,
        ws: usize,
        a: usize,
        b: usize,
        c: usize,
        d: usize,
        pagefile: usize,
        peak_pagefile: usize,
    }
    extern "system" {
        fn GetCurrentProcess() -> isize;
        fn K32GetProcessMemoryInfo(h: isize, p: *mut Pmc, cb: u32) -> i32;
    }
    unsafe {
        let mut m = std::mem::zeroed::<Pmc>();
        m.cb = std::mem::size_of::<Pmc>() as u32;
        if K32GetProcessMemoryInfo(GetCurrentProcess(), &mut m, m.cb) == 0 {
            return (0.0, 0.0);
        }
        (m.ws as f64 / 1048576.0, m.peak_ws as f64 / 1048576.0)
    }
}
#[cfg(not(windows))]
fn mem_mb() -> (f64, f64) {
    (0.0, 0.0)
}

/// 100k tracks through the service: Strategy's budget is <= 60 s and <= 300 MB for the apply.
#[test]
#[ignore = "100k track adapter service scale benchmark; run --ignored explicitly"]
fn apply_100k_tracks_via_the_service_inside_the_budget() {
    const N: usize = 100_000;
    let t = Instant::now();
    let (db, xml) = world("apply100k", N);
    eprintln!("setup: {N} records + export ({:.0} MB of XML) in {:.1} s", xml.len() as f64 / 1048576.0, t.elapsed().as_secs_f64());
    let (col, d) = make_diff(&db, &xml);
    drop(xml);
    let (col, d) = (Arc::new(col), Arc::new(d));
    let size = |p: &Path| std::fs::metadata(p).map(|m| m.len()).unwrap_or(0);
    let db_before = size(&db);
    let (ws0, peak0) = mem_mb();
    let (svc, h) = start(&db);
    // sample the working set every 50 ms while the apply runs: the true memory of the apply phase
    let stop = Arc::new(AtomicBool::new(false));
    let sampler = {
        let stop = stop.clone();
        std::thread::spawn(move || {
            let mut max = 0.0f64;
            while !stop.load(Ordering::SeqCst) {
                max = max.max(mem_mb().0);
                std::thread::sleep(Duration::from_millis(50));
            }
            max
        })
    };
    let t = Instant::now();
    let rep = apply_via_service(&h, col, d, &opts(&db)).unwrap();
    stop.store(true, Ordering::SeqCst);
    let ws_max = sampler.join().unwrap();
    let took = t.elapsed();
    let (ws1, peak1) = mem_mb();
    h.close().unwrap();
    svc.join();
    let c = Connection::open_with_flags(&db, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    let undo_rows: i64 = c.query_row("SELECT count(*) FROM import_undo_row", [], |r| r.get(0)).unwrap();
    let mut b = rep.batch_ms.clone();
    b.sort_by(|a, b| a.partial_cmp(b).unwrap());
    eprintln!(
        "apply {N} tracks via the service: {:.1} s ({} batches, median {:.1} ms, max {:.1} ms); fields {} cues {} grids {} items {}; undo rows {undo_rows}",
        took.as_secs_f64(),
        b.len(),
        b[b.len() / 2],
        b[b.len() - 1],
        rep.fields,
        rep.cues,
        rep.grids,
        rep.items
    );
    eprintln!(
        "memory: working set {ws0:.0} MB before, {ws_max:.0} MB at most during the apply, {ws1:.0} MB after (+{:.0} MB end); process peak {peak0:.0} -> {peak1:.0} MB; library file {:.0} -> {:.0} MB (+{:.0} MB) in {:?}",
        ws1 - ws0,
        db_before as f64 / 1048576.0,
        size(&db) as f64 / 1048576.0,
        (size(&db) - db_before) as f64 / 1048576.0,
        took
    );
    assert!(took.as_secs_f64() <= 60.0, "apply took {:.1} s (budget 60 s)", took.as_secs_f64());
    // the budget as measured: what the apply phase adds (the staged export and diff, ~150 MB, are the caller's inputs)
    eprintln!("the apply added {:.0} MB; absolute working set during the apply {ws_max:.0} MB (budget: absolute <= 300 MB, Strategy ruling)", ws_max - ws0);
    assert!(ws_max <= 300.0, "working set during the apply {ws_max:.0} MB (budget 300 MB)");
    assert_eq!(rep.cues, 2 * N);
    assert_eq!(rep.items, N);
}

// ---- crash-resume: an interrupted run is resumed, never silently duplicated ------------------------------

/// Start an import and interrupt it after `at` batches (performance mode switches on between batches, from
/// another thread, signalled by the progress hook). Returns the service handle with the run left unfinished.
fn interrupted(name: &str, n: usize, at: usize) -> (PathBuf, String, LibraryService, LibraryHandle) {
    let (db, xml) = world(name, n);
    let (col, d) = make_diff(&db, &xml);
    let (svc, h) = start(&db);
    let (tx, rx) = std::sync::mpsc::channel::<()>();
    let h2 = h.clone();
    let flipper = std::thread::spawn(move || {
        if rx.recv().is_ok() {
            h2.set_performance_mode(true).unwrap();
        }
    });
    let tx = std::sync::Mutex::new(tx);
    let hook = combine_adapters::merge::BatchHook(Arc::new(move |step| {
        if step == at {
            let _ = tx.lock().unwrap().send(());
        }
    }));
    let r = apply_via_service(&h, Arc::new(col), Arc::new(d), &ApplyOptions { on_batch: Some(hook), ..opts(&db) });
    flipper.join().unwrap();
    assert!(matches!(r, Err(ApplyError::Refused(_))), "{r:?}");
    h.set_performance_mode(false).unwrap();
    assert_eq!(scalar(&db, "SELECT count(*) FROM import_run WHERE finished IS NULL"), 1, "an unfinished run is left");
    (db, xml, svc, h)
}

fn backups(db: &Path) -> usize {
    std::fs::read_dir(db.with_file_name("backups")).map(|d| d.count()).unwrap_or(0)
}

#[test]
fn an_interrupted_run_is_refused_until_resumed_and_a_resume_continues_the_same_run_with_no_second_backup() {
    let (db, xml, svc, h) = interrupted("resume", 600, 5);
    assert_eq!(backups(&db), 1);
    let before_cues = scalar(&db, "SELECT count(*) FROM cue");
    assert!(before_cues > 0 && before_cues < 1200, "{before_cues}");
    // a plain re-run is refused, naming the run and its backup; nothing is written
    let (col, d) = make_diff(&db, &xml);
    let (col, d) = (Arc::new(col), Arc::new(d));
    match apply_via_service(&h, col.clone(), d.clone(), &opts(&db)) {
        Err(ApplyError::UnfinishedRun { run, backup }) => {
            assert_eq!(run, scalar(&db, "SELECT id FROM import_run"));
            assert!(backup.is_some());
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(scalar(&db, "SELECT count(*) FROM cue"), before_cues);
    // resuming: the SAME run, no second backup, undo rows continue its numbering
    let rep = apply_via_service(&h, col, d, &ApplyOptions { resume: true, ..opts(&db) }).unwrap();
    assert_eq!(backups(&db), 1, "no second backup");
    assert_eq!(scalar(&db, "SELECT count(*) FROM import_run"), 1, "the same run");
    assert_eq!(rep.import_run, Some(scalar(&db, "SELECT id FROM import_run")));
    assert_eq!(scalar(&db, "SELECT finished IS NOT NULL FROM import_run"), 1);
    assert_eq!(scalar(&db, "SELECT count(*) FROM cue"), 1200);
    assert_eq!(scalar(&db, "SELECT count(*) FROM playlist_item"), 600);
    assert_eq!(scalar(&db, "SELECT max(seq) - count(*) FROM import_undo_row"), 0, "undo numbering continues without gaps");
    let (r, o, p) = (scalar(&db, "SELECT count(*) FROM import_undo_row"), scalar(&db, "SELECT count(*) FROM origin"), scalar(&db, "SELECT count(*) FROM import_undo_row WHERE op = 4"));
    assert_eq!(r - p, o);
    h.close().unwrap();
    svc.join();
    // ONE undo of that one run returns everything
    let mut conn = Connection::open(&db).unwrap();
    conn.execute_batch("PRAGMA foreign_keys = ON").unwrap();
    let u = undo(&mut conn, rep.import_run.unwrap()).unwrap();
    assert!(u.skipped.is_empty(), "{:?}", u.skipped);
    assert_eq!(scalar(&db, "SELECT count(*) FROM cue"), 0);
    assert_eq!(scalar(&db, "SELECT count(*) FROM record WHERE title IS NOT NULL"), 0);
    assert_eq!(scalar(&db, "SELECT count(*) FROM playlist"), 0);
}

#[test]
fn lost_undo_rows_of_an_interrupted_run_mean_restore_the_backup() {
    let (db, xml, svc, h) = interrupted("needsrestore", 600, 5);
    // somebody deleted some of the run's undo rows by hand
    let c = Connection::open(&db).unwrap();
    let n = c.execute("DELETE FROM import_undo_row WHERE seq % 7 = 0", []).unwrap();
    assert!(n > 0);
    drop(c);
    let (col, d) = make_diff(&db, &xml);
    let (col, d) = (Arc::new(col), Arc::new(d));
    let cues = scalar(&db, "SELECT count(*) FROM cue");
    // without resume it is still the plain refusal; with resume it says restore the backup
    assert!(matches!(apply_via_service(&h, col.clone(), d.clone(), &opts(&db)), Err(ApplyError::UnfinishedRun { .. })));
    match apply_via_service(&h, col, d, &ApplyOptions { resume: true, ..opts(&db) }) {
        Err(ApplyError::NeedsRestore { backup, why, .. }) => {
            assert!(backup.is_some());
            assert!(why.contains("undo rows"), "{why}");
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(scalar(&db, "SELECT count(*) FROM cue"), cues, "nothing was written");
    h.close().unwrap();
    svc.join();
}

#[test]
fn a_user_edit_between_the_interruption_and_the_resume_survives_both() {
    let (db, xml, svc, h) = interrupted("resume-edit", 600, 5);
    // the user edits a title the import has not reached (the last record) and one it has (the first)
    let w = Connection::open(&db).unwrap();
    w.execute("UPDATE record SET title = 'User one', edited_fields = '[\"title\"]' WHERE id = 1", []).unwrap();
    w.execute("UPDATE record SET title = 'User last', edited_fields = '[\"title\"]' WHERE id = 600", []).unwrap();
    drop(w);
    let (col, d) = make_diff(&db, &xml);
    let rep = apply_via_service(&h, Arc::new(col), Arc::new(d), &ApplyOptions { resume: true, ..opts(&db) }).unwrap();
    let title = |id: i64| -> String { Connection::open(&db).unwrap().query_row("SELECT title FROM record WHERE id = ?1", [id], |r| r.get(0)).unwrap() };
    assert_eq!(title(1), "User one");
    assert_eq!(title(600), "User last", "the import did not overwrite an edit");
    h.close().unwrap();
    svc.join();
    let mut conn = Connection::open(&db).unwrap();
    conn.execute_batch("PRAGMA foreign_keys = ON").unwrap();
    let u = undo(&mut conn, rep.import_run.unwrap()).unwrap();
    assert!(u.skipped.iter().all(|s| s.contains("record 1 title")), "{:?}", u.skipped);
    assert_eq!(title(1), "User one");
    assert_eq!(title(600), "User last");
    assert_eq!(scalar(&db, "SELECT count(*) FROM cue"), 0);
}
