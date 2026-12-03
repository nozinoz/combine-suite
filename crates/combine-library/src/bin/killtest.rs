//! T2 kill test (gate a). `killtest parent <dir> <kills> <seed> <max_ms>` starts a child
//! (`killtest child <dir>`) that runs the library service under a mixed load, kills it at a
//! random moment, then checks the library: it opens, integrity_check is ok, every write the
//! child had acknowledged (and fsynced to ack.log) is present, no batch is half there, the
//! service opens it again. Synthetic data only. Run through the build slot, in a window the
//! Mini PC tester has scheduled. Results go to <dir>/killtest-results.txt.

use combine_library::api::{ImportCue, ImportGrid, ImportRecord, PlaylistKind};
use combine_library::*;
use rusqlite::{Connection, OpenFlags};
use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const BATCH_ROWS: usize = BATCH; // every import request is exactly one batch of 50

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn uid_from_hex(s: &str) -> Option<Vec<u8>> {
    if s.len() != 32 {
        return None;
    }
    (0..16).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).ok()).collect()
}

fn ack(f: &std::sync::Mutex<std::fs::File>, line: &str) {
    let mut g = f.lock().unwrap();
    let _ = writeln!(g, "{line}");
    let _ = g.sync_data(); // acknowledged means on disk in the side file before the next write
}

fn child(dir: &Path) {
    let (svc, h) = LibraryService::start(&dir.join("crate.db"), &dir.join("session.db")).expect("start");
    let _ = svc; // the child is killed, never closed
    let ackf = std::sync::Arc::new(std::sync::Mutex::new(std::fs::OpenOptions::new().create(true).append(true).open(dir.join("ack.log")).unwrap()));
    // one song for the gig plays (acknowledged before the loops start)
    let song = cs_uid_hex(&h, &ackf);
    let mut ts = Vec::new();
    for (role, name) in [(Role::Prep, "p"), (Role::Background, "b")] {
        let (h, ackf) = (h.clone(), ackf.clone());
        ts.push(std::thread::spawn(move || {
            let mut n = 0u64;
            loop {
                n += 1;
                let batch = format!("{name}{}-{n}", std::process::id());
                let uids: Vec<[u8; 16]> = (0..BATCH_ROWS).map(|i| fresh(n, i, name)).collect();
                let recs = uids.iter().enumerate().map(|(i, u)| NewRecord { uid: Some(*u), title: format!("{batch}|{i}"), artist: "K".into() }).collect();
                if h.insert_records(role, recs).is_ok() {
                    ack(&ackf, &format!("batch {batch} {}", uids.iter().map(|u| hex(u)).collect::<Vec<_>>().join(",")));
                }
                if name == "b" {
                    std::thread::sleep(Duration::from_millis(30));
                }
            }
        }));
    }
    {
        let (h, ackf) = (h.clone(), ackf.clone());
        ts.push(std::thread::spawn(move || loop {
            if h.add_play(Role::Gig, song, "A").is_ok() {
                ack(&ackf, "play");
            }
            std::thread::sleep(Duration::from_millis(100));
        }));
    }
    for t in ts {
        let _ = t.join();
    }
}

/// Child for the backup / FoldIn kills: gig plays into the journal in performance mode, then
/// FoldIn and a backup, round and round.
fn child_fold(dir: &Path) {
    let (svc, h) = LibraryService::start(&dir.join("crate.db"), &dir.join("session.db")).expect("start");
    let _ = svc;
    let ackf = std::sync::Mutex::new(std::fs::OpenOptions::new().create(true).append(true).open(dir.join("ack.log")).unwrap());
    let song = cs_uid_hex(&h, &ackf);
    loop {
        if h.set_performance_mode(true).is_err() {
            continue;
        }
        for _ in 0..40 {
            if h.add_play(Role::Gig, song, "A").is_ok() {
                ack(&ackf, "play");
            }
        }
        let _ = h.set_performance_mode(false);
        let _ = h.fold_in(Role::Prep);
        let _ = h.backup(&dir.join("backups"));
    }
}

fn check_fold(dir: &Path) -> Result<(u128, usize, usize), String> {
    let db = dir.join("crate.db");
    let t = Instant::now();
    let (svc, h) = LibraryService::start(&db, &dir.join("session.db")).map_err(|e| format!("does not open: {e:?}"))?;
    h.status().map_err(|e| format!("no status: {e:?}"))?;
    let open_ms = t.elapsed().as_millis();
    // finish the interrupted fold, as the app would on the next start
    h.fold_in(Role::Prep).map_err(|e| format!("fold after kill: {e:?}"))?;
    h.close().map_err(|e| format!("close: {e:?}"))?;
    svc.join();
    let c = Connection::open_with_flags(&db, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(|e| e.to_string())?;
    let ic: String = c.query_row("PRAGMA integrity_check", [], |r| r.get(0)).map_err(|e| e.to_string())?;
    if ic != "ok" {
        return Err(format!("integrity_check: {ic}"));
    }
    let text = std::fs::read_to_string(dir.join("ack.log")).unwrap_or_default();
    let plays = text.lines().filter(|l| *l == "play").count();
    let n: i64 = c.query_row("SELECT count(*) FROM play", [], |r| r.get(0)).map_err(|e| e.to_string())?;
    // after the follow-up fold every acknowledged play is in the library (none lost, none doubled:
    // the journal uid is the play uid), and the journal holds none
    if (n as usize) < plays {
        return Err(format!("{plays} plays acknowledged, {n} in the library after the fold"));
    }
    let dup: i64 = c.query_row("SELECT count(*) FROM (SELECT uid FROM play GROUP BY uid HAVING count(*) > 1)", [], |r| r.get(0)).map_err(|e| e.to_string())?;
    if dup > 0 {
        return Err(format!("{dup} doubled plays"));
    }
    let left: i64 = Connection::open(dir.join("session.db")).and_then(|s| s.query_row("SELECT count(*) FROM session_play", [], |r| r.get(0))).unwrap_or(0);
    if left != 0 {
        return Err(format!("{left} journal plays left after the fold"));
    }
    // every finished backup opens and checks; a .part may be left, a half-named backup may not
    let mut backups = 0;
    if let Ok(rd) = std::fs::read_dir(dir.join("backups")) {
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().is_some_and(|x| x == "db") {
                let b = Connection::open_with_flags(&p, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(|e| e.to_string())?;
                let q: String = b.query_row("PRAGMA quick_check", [], |r| r.get(0)).map_err(|e| e.to_string())?;
                if q != "ok" {
                    return Err(format!("backup {} fails quick_check: {q}", p.display()));
                }
                backups += 1;
            }
        }
    }
    Ok((open_ms, backups, plays))
}

fn fresh(n: u64, i: usize, tag: &str) -> [u8; 16] {
    let mut u = [0u8; 16];
    u[..8].copy_from_slice(&n.to_be_bytes());
    u[8] = i as u8;
    u[9] = tag.as_bytes()[0];
    u[10..14].copy_from_slice(&std::process::id().to_be_bytes());
    u
}

fn cs_uid_hex(h: &LibraryHandle, ackf: &std::sync::Mutex<std::fs::File>) -> [u8; 16] {
    let mut u = [0u8; 16];
    u[0] = 0xEE;
    u[10..14].copy_from_slice(&std::process::id().to_be_bytes());
    if h.insert_records(Role::Prep, vec![NewRecord { uid: Some(u), title: "gig song".into(), artist: "K".into() }]).is_ok() {
        ack(ackf, &format!("song {}", hex(&u)));
    }
    u
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

fn check(dir: &Path) -> Result<(u128, usize, usize), String> {
    let db = dir.join("crate.db");
    // 1. it opens through the service, timed
    let t = Instant::now();
    let (svc, h) = LibraryService::start(&db, &dir.join("session.db")).map_err(|e| format!("does not open: {e:?}"))?;
    let st = h.status().map_err(|e| format!("no status: {e:?}"))?;
    let open_ms = t.elapsed().as_millis();
    h.close().map_err(|e| format!("close: {e:?}"))?;
    svc.join();
    let _ = st;
    let c = Connection::open_with_flags(&db, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(|e| e.to_string())?;
    // 2. integrity
    let ic: String = c.query_row("PRAGMA integrity_check", [], |r| r.get(0)).map_err(|e| e.to_string())?;
    if ic != "ok" {
        return Err(format!("integrity_check: {ic}"));
    }
    // 3. every acknowledged write is there
    let text = std::fs::read_to_string(dir.join("ack.log")).unwrap_or_default();
    let (mut songs, mut batches, mut plays) = (0usize, 0usize, 0usize);
    for line in text.lines() {
        let mut it = line.splitn(3, ' ');
        match (it.next(), it.next(), it.next()) {
            (Some("song"), Some(u), _) => {
                let n: i64 = c.query_row("SELECT count(*) FROM record WHERE uid = ?1", [uid_from_hex(u).unwrap_or_default()], |r| r.get(0)).map_err(|e| e.to_string())?;
                if n != 1 {
                    return Err(format!("acknowledged song {u} missing"));
                }
                songs += 1;
            }
            (Some("batch"), Some(b), Some(us)) => {
                for u in us.split(',') {
                    let n: i64 = c.query_row("SELECT count(*) FROM record WHERE uid = ?1", [uid_from_hex(u).unwrap_or_default()], |r| r.get(0)).map_err(|e| e.to_string())?;
                    if n != 1 {
                        return Err(format!("acknowledged batch {b}: song {u} missing"));
                    }
                }
                batches += 1;
            }
            (Some("play"), _, _) => plays += 1,
            _ => {}
        }
    }
    let n_plays: i64 = c.query_row("SELECT count(*) FROM play", [], |r| r.get(0)).map_err(|e| e.to_string())?;
    if (n_plays as usize) < plays {
        return Err(format!("{plays} plays acknowledged, {n_plays} present"));
    }
    // 4. no batch half there: every title prefix "<batch>|" has 0 or exactly 50 rows
    let mut per: HashMap<String, i64> = HashMap::new();
    let mut st2 = c.prepare("SELECT substr(title, 1, instr(title, '|') - 1), count(*) FROM record WHERE instr(title, '|') > 0 GROUP BY 1").map_err(|e| e.to_string())?;
    let rows = st2.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))).map_err(|e| e.to_string())?;
    for r in rows {
        let (b, n) = r.map_err(|e| e.to_string())?;
        per.insert(b, n);
    }
    if let Some((b, n)) = per.iter().find(|(_, n)| **n != BATCH_ROWS as i64) {
        return Err(format!("half a batch: {b} has {n} of {BATCH_ROWS}"));
    }
    Ok((open_ms, songs + batches, plays))
}

fn parent(dir: &Path, kills: usize, seed: u64, max_ms: u64, mode: &str) {
    std::fs::create_dir_all(dir).unwrap();
    let mut rng = Rng(seed.max(1));
    let mut out = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("killtest-results.txt")).unwrap();
    let exe = std::env::current_exe().unwrap();
    let (mut ok, mut worst_open) = (0usize, 0u128);
    for k in 1..=kills {
        let delay = 200 + rng.next() % max_ms.saturating_sub(200).max(1);
        let mut c = Command::new(&exe).arg(match mode { "fold" => "childfold", "hook" => "childhook", "state" => "childstate", "undo" => "childundo", _ => "child" }).arg(dir).stdout(Stdio::null()).stderr(Stdio::null()).spawn().expect("spawn child");
        std::thread::sleep(Duration::from_millis(delay));
        let _ = c.kill();
        let _ = c.wait();
        let line = match match mode { "fold" => check_fold(dir), "hook" => check_hook(dir), "state" => check_state(dir), "undo" => check_undo(dir), _ => check(dir) } {
            Ok((open_ms, acked, plays)) => {
                ok += 1;
                worst_open = worst_open.max(open_ms);
                format!("kill {k:3} after {delay:5} ms: OK open {open_ms} ms, acknowledged groups {acked}, plays {plays}")
            }
            Err(e) => format!("kill {k:3} after {delay:5} ms: FAIL {e}"),
        };
        println!("{line}");
        let _ = writeln!(out, "{line}");
    }
    let sum = format!("SUMMARY kills {kills}, ok {ok}, failed {}, worst reopen {worst_open} ms, max delay {max_ms} ms, seed {seed}", kills - ok);
    println!("{sum}");
    let _ = writeln!(out, "{sum}");
    std::process::exit(if ok == kills { 0 } else { 1 });
}

/// Timed runs for the Mini PC tester. `soak <dir> <secs> concurrency`: writers (prep, background,
/// gig) and readers at once for `secs`; passes when no thread hangs (each op under 5 s), no read
/// sees a rev older than one already acknowledged, and the closed library checks out.
/// `soak <dir> <secs> perf`: a library with songs is closed, then performance mode runs for `secs`
/// with gig writes and reads; passes when crate.db is byte-identical afterwards (zero writes), every
/// gig write is in session.db, and prep writes were all refused.
fn soak(dir: &Path, secs: u64, perf: bool) {
    use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};
    use std::sync::Arc;
    std::fs::create_dir_all(dir).unwrap();
    let db = dir.join("crate.db");
    let mut out = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("soak-results.txt")).unwrap();
    let mut say = |l: String| {
        println!("{l}");
        let _ = writeln!(out, "{l}");
    };
    let t0 = Instant::now();
    let mut fail: Vec<String> = Vec::new();
    let mut songs = Vec::new();
    {
        let (svc, h) = LibraryService::start(&db, &dir.join("session.db")).unwrap();
        for i in 0..200u32 {
            let mut u = [0u8; 16];
            u[..4].copy_from_slice(&i.to_be_bytes());
            u[15] = 0x5A;
            let _ = h.insert_records(Role::Prep, vec![NewRecord { uid: Some(u), title: format!("s{i}"), artist: "S".into() }]);
            songs.push(u);
        }
        h.close().unwrap();
        svc.join();
    }
    let before = if perf { std::fs::read(&db).unwrap() } else { Vec::new() };
    let (svc, h) = LibraryService::start(&db, &dir.join("session.db")).unwrap();
    if perf {
        h.set_performance_mode(true).unwrap();
    }
    let stop = Arc::new(AtomicBool::new(false));
    let worst_ms = Arc::new(AtomicU64::new(0));
    let ops = Arc::new(AtomicU64::new(0));
    let committed = Arc::new(AtomicI64::new(0));
    let stale = Arc::new(AtomicU64::new(0));
    let refused_n = Arc::new(AtomicU64::new(0));
    let unexpected = Arc::new(AtomicU64::new(0));
    let gig_ok = Arc::new(AtomicU64::new(0));
    let mut ts = Vec::new();
    for kind in 0..5u32 {
        let (h, stop, ops, worst, committed, stale, refused_n, unexpected, gig_ok, songs) =
            (h.clone(), stop.clone(), ops.clone(), worst_ms.clone(), committed.clone(), stale.clone(), refused_n.clone(), unexpected.clone(), gig_ok.clone(), songs.clone());
        ts.push(std::thread::spawn(move || {
            let mut n = 0u64;
            while !stop.load(Ordering::SeqCst) {
                n += 1;
                let t = Instant::now();
                match kind {
                    0 | 1 => {
                        let role = if kind == 0 { Role::Prep } else { Role::Background };
                        let recs = (0..BATCH_ROWS).map(|i| NewRecord { uid: None, title: format!("k{kind}-{n}-{i}"), artist: "S".into() }).collect();
                        match h.insert_records(role, recs) {
                            Ok(s) => {
                                committed.fetch_max(s.rev, Ordering::SeqCst);
                            }
                            Err(e) if e.code == ErrorCode::PerformanceMode => {
                                refused_n.fetch_add(1, Ordering::SeqCst);
                                std::thread::sleep(Duration::from_millis(50));
                            }
                            Err(_) => {
                                unexpected.fetch_add(1, Ordering::SeqCst);
                            }
                        }
                        std::thread::sleep(Duration::from_millis(30));
                    }
                    2 => {
                        match h.add_play(Role::Gig, songs[(n % 200) as usize], "A") {
                            Ok(_) => {
                                gig_ok.fetch_add(1, Ordering::SeqCst);
                            }
                            Err(_) => {
                                unexpected.fetch_add(1, Ordering::SeqCst);
                            }
                        }
                        std::thread::sleep(Duration::from_millis(20));
                    }
                    _ => {
                        let before = committed.load(Ordering::SeqCst);
                        match h.status() {
                            Ok(st) => {
                                if !perf && st.rev < before {
                                    stale.fetch_add(1, Ordering::SeqCst);
                                }
                            }
                            Err(_) => {
                                unexpected.fetch_add(1, Ordering::SeqCst);
                            }
                        }
                        let _ = h.get_record(songs[(n % 200) as usize]);
                    }
                }
                worst.fetch_max(t.elapsed().as_millis() as u64, Ordering::SeqCst);
                ops.fetch_add(1, Ordering::SeqCst);
            }
        }));
    }
    std::thread::sleep(Duration::from_secs(secs));
    stop.store(true, Ordering::SeqCst);
    let (tx, rx) = std::sync::mpsc::channel();
    let _joiner = std::thread::spawn(move || {
        for t in ts {
            let _ = t.join();
        }
        let _ = tx.send(());
    });
    if rx.recv_timeout(Duration::from_secs(30)).is_err() {
        fail.push("deadlock: threads did not end within 30 s of the stop".into());
    }
    h.close().unwrap();
    svc.join();
    if worst_ms.load(Ordering::SeqCst) > 5000 {
        fail.push(format!("one request took {} ms (limit 5000)", worst_ms.load(Ordering::SeqCst)));
    }
    if stale.load(Ordering::SeqCst) > 0 {
        fail.push(format!("{} stale reads", stale.load(Ordering::SeqCst)));
    }
    if unexpected.load(Ordering::SeqCst) > 0 {
        fail.push(format!("{} unexpected errors", unexpected.load(Ordering::SeqCst)));
    }
    let c = Connection::open_with_flags(&db, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    let ic: String = c.query_row("PRAGMA integrity_check", [], |r| r.get(0)).unwrap();
    if ic != "ok" {
        fail.push(format!("integrity_check {ic}"));
    }
    if perf {
        if std::fs::read(&db).unwrap() != before {
            fail.push("crate.db changed during performance mode".into());
        }
        let sp: i64 = Connection::open_with_flags(dir.join("session.db"), OpenFlags::SQLITE_OPEN_READ_ONLY).and_then(|s| s.query_row("SELECT count(*) FROM session_play", [], |r| r.get(0))).unwrap_or(-1);
        if sp != gig_ok.load(Ordering::SeqCst) as i64 {
            fail.push(format!("{} gig writes acknowledged, {sp} in session.db", gig_ok.load(Ordering::SeqCst)));
        }
        if refused_n.load(Ordering::SeqCst) == 0 {
            fail.push("no prep/background write was refused".into());
        }
    }
    say(format!(
        "SOAK {} {} s: ops {}, worst request {} ms, gig writes {}, refused {}, stale {}, unexpected {}, run {:.0} s",
        if perf { "perf" } else { "concurrency" },
        secs,
        ops.load(Ordering::SeqCst),
        worst_ms.load(Ordering::SeqCst),
        gig_ok.load(Ordering::SeqCst),
        refused_n.load(Ordering::SeqCst),
        stale.load(Ordering::SeqCst),
        unexpected.load(Ordering::SeqCst),
        t0.elapsed().as_secs_f64()
    ));
    say(if fail.is_empty() { "RESULT PASS".to_string() } else { format!("RESULT FAIL: {}", fail.join("; ")) });
    std::process::exit(if fail.is_empty() { 0 } else { 1 });
}

/// Child for the hook kills: import-style runs of 5 batches of 50 through `run_write`. A run is
/// acknowledged only after every batch committed.
fn child_hook(dir: &Path) {
    let (svc, h) = LibraryService::start(&dir.join("crate.db"), &dir.join("session.db")).expect("start");
    let _ = svc;
    let ackf = std::sync::Mutex::new(std::fs::OpenOptions::new().create(true).append(true).open(dir.join("ack.log")).unwrap());
    let pid = std::process::id() as u64;
    let mut run = 0u64;
    loop {
        run += 1;
        let tag = format!("r{pid}-{run}");
        let t2 = tag.clone();
        let mut b_no = 0u64;
        let r = h.run_write(Role::Prep, move |b| {
            b_no += 1;
            for i in 0..BATCH_ROWS {
                let rev = b.next_rev()?;
                let u = fresh((pid << 24) | (run << 4) | b_no, i, "h");
                b.tx()
                    .execute(
                        "INSERT INTO record(uid, title, artist, created_at, modified_at, rev, first_imported) VALUES (?1, ?2, 'K', 1, 1, ?3, 1)",
                        rusqlite::params![&u[..], format!("{t2}|{b_no}|{i}"), rev],
                    )
                    .map_err(|e| Refused { code: ErrorCode::Storage(e.to_string()), plain: "write".into() })?;
            }
            Ok(if b_no == 5 { Progress::Done } else { Progress::More })
        });
        if r.is_ok() {
            ack(&ackf, &format!("run {tag}"));
        }
    }
}

fn check_hook(dir: &Path) -> Result<(u128, usize, usize), String> {
    let db = dir.join("crate.db");
    let t = Instant::now();
    let (svc, h) = LibraryService::start(&db, &dir.join("session.db")).map_err(|e| format!("does not open: {e:?}"))?;
    h.status().map_err(|e| format!("no status: {e:?}"))?;
    let open_ms = t.elapsed().as_millis();
    h.close().map_err(|e| format!("close: {e:?}"))?;
    svc.join();
    let c = Connection::open_with_flags(&db, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(|e| e.to_string())?;
    let ic: String = c.query_row("PRAGMA integrity_check", [], |r| r.get(0)).map_err(|e| e.to_string())?;
    if ic != "ok" {
        return Err(format!("integrity_check: {ic}"));
    }
    // no half batch: every (run, batch) has 0 or 50 rows
    let half: i64 = c
        .query_row(
            "SELECT count(*) FROM (SELECT substr(title, 1, instr(substr(title, instr(title, '|') + 1), '|') + instr(title, '|')) AS g, count(*) AS n FROM record WHERE title LIKE 'r%|%|%' GROUP BY g HAVING n <> 50)",
            [],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    if half > 0 {
        return Err(format!("{half} half batches"));
    }
    // every acknowledged run has all 250 rows
    let text = std::fs::read_to_string(dir.join("ack.log")).unwrap_or_default();
    let mut runs = 0;
    for l in text.lines().filter_map(|l| l.strip_prefix("run ")) {
        let n: i64 = c.query_row("SELECT count(*) FROM record WHERE title LIKE ?1", [format!("{l}|%")], |r| r.get(0)).map_err(|e| e.to_string())?;
        if n != 250 {
            return Err(format!("acknowledged run {l} has {n} of 250 rows"));
        }
        runs += 1;
    }
    Ok((open_ms, runs, 0))
}

/// Child for the bulk state kills: 1000 songs are seeded once, 50 per rev group, then every song is
/// removed and restored again and again. A kill must leave whole batches: every rev group still
/// holds exactly 50 songs, all in one state.
fn child_state(dir: &Path) {
    let (svc, h) = LibraryService::start(&dir.join("crate.db"), &dir.join("session.db")).expect("start");
    let _ = svc;
    let seeded = h.status().map(|s| s.records).unwrap_or(0);
    let uids: Vec<[u8; 16]> = (0..1000u32)
        .map(|i| {
            let mut u = [0u8; 16];
            u[..4].copy_from_slice(&i.to_be_bytes());
            u[15] = 0x7A;
            u
        })
        .collect();
    if seeded == 0 {
        let mut at = 0usize;
        let seed_uids = uids.clone();
        h.run_write(Role::Prep, move |b| {
            let rev = b.next_rev()?;
            for u in &seed_uids[at..at + 50] {
                b.tx()
                    .execute(
                        "INSERT INTO record(uid, title, artist, created_at, modified_at, rev, first_imported) VALUES (?1, 'k', 'K', 1, 1, ?2, 1)",
                        rusqlite::params![&u[..], rev],
                    )
                    .map_err(|e| Refused { code: ErrorCode::Storage(e.to_string()), plain: "seed".into() })?;
            }
            at += 50;
            Ok(if at >= 1000 { Progress::Done } else { Progress::More })
        })
        .expect("seed");
    }
    let ackf = std::sync::Mutex::new(std::fs::OpenOptions::new().create(true).append(true).open(dir.join("ack.log")).unwrap());
    ack(&ackf, "seeded");
    loop {
        if h.remove_records(Role::Prep, uids.clone()).is_ok() {
            ack(&ackf, "removed");
        }
        if h.restore_records(Role::Background, uids.clone()).is_ok() {
            ack(&ackf, "restored");
        }
    }
}

fn check_state(dir: &Path) -> Result<(u128, usize, usize), String> {
    let db = dir.join("crate.db");
    let t = Instant::now();
    let (svc, h) = LibraryService::start(&db, &dir.join("session.db")).map_err(|e| format!("does not open: {e:?}"))?;
    h.status().map_err(|e| format!("no status: {e:?}"))?;
    let open_ms = t.elapsed().as_millis();
    h.close().map_err(|e| format!("close: {e:?}"))?;
    svc.join();
    let c = Connection::open_with_flags(&db, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(|e| e.to_string())?;
    let ic: String = c.query_row("PRAGMA integrity_check", [], |r| r.get(0)).map_err(|e| e.to_string())?;
    if ic != "ok" {
        return Err(format!("integrity_check: {ic}"));
    }
    let n: i64 = c.query_row("SELECT count(*) FROM record", [], |r| r.get(0)).map_err(|e| e.to_string())?;
    if n != 0 && n != 1000 {
        return Err(format!("{n} songs: the seed batch is not whole"));
    }
    if n == 1000 {
        // every rev group is a whole batch of 50 songs in ONE state
        let mut st = c.prepare("SELECT rev, count(*), count(DISTINCT state) FROM record GROUP BY rev").map_err(|e| e.to_string())?;
        let rows: Vec<(i64, i64, i64)> = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map_err(|e| e.to_string())?.collect::<Result<_, _>>().map_err(|e| e.to_string())?;
        for (rev, cnt, states) in &rows {
            if *cnt != 50 || *states != 1 {
                return Err(format!("rev group {rev}: {cnt} songs in {states} states (a half batch)"));
            }
        }
    }
    let text = std::fs::read_to_string(dir.join("ack.log")).unwrap_or_default();
    let acks = text.lines().filter(|l| *l == "removed" || *l == "restored").count();
    Ok((open_ms, n as usize, acks))
}

/// Child for the undo kills: import 100 songs (with cues, a grid and a playlist made inside the run),
/// finish the run, undo it, round and round. After a kill the check finishes the interrupted undo (or
/// undoes the interrupted import) and the library must come out empty: no song, cue, grid, path,
/// playlist, undo row or blob left, and no half batch (the integrity check).
fn child_undo(dir: &Path) {
    let (svc, h) = LibraryService::start(&dir.join("crate.db"), &dir.join("session.db")).expect("start");
    let _ = svc;
    let pid = std::process::id();
    let mut round = 0u64;
    loop {
        round += 1;
        let Ok(run) = h.begin_import(Role::Prep, "undo kill", "synthetic") else { continue };
        let recs: Vec<ImportRecord> = (0..100usize)
            .map(|i| ImportRecord {
                title: format!("u{pid}-{round}-{i}"),
                artist: "K".into(),
                path: format!("C:/Music/u{pid}/{round}/{i}.mp3"),
                cues: vec![ImportCue { kind: "cue".into(), slot: Some(1), name: "n".into(), pos_ms: 1000.0, len_ms: None }],
                grid: Some(ImportGrid { kind: "constant".into(), bpm: 124.0, offset_ms: 10.0, locked: false, anchors: vec![] }),
                raw: format!("<ENTRY TITLE=\"{pid}-{round}-{i}\"/>").into_bytes(),
                ..Default::default()
            })
            .collect();
        let uids_ok = h.import_records(Role::Prep, run, recs).is_ok();
        if uids_ok {
            if let Ok(pl) = h.create_playlist_in_run(Role::Prep, Some(run), None, &format!("p{round}"), PlaylistKind::List, None) {
                let uids: Vec<[u8; 16]> = (0..100usize).filter_map(|i| h.find_by_path(&format!("C:/Music/u{pid}/{round}/{i}.mp3")).ok().flatten()).collect();
                let _ = h.add_playlist_items_in_run(Role::Prep, Some(run), pl, uids);
            }
        }
        let _ = h.finish_import(Role::Prep, run, "{}");
        let _ = h.undo_import(Role::Background, run);
    }
}

fn check_undo(dir: &Path) -> Result<(u128, usize, usize), String> {
    let db = dir.join("crate.db");
    let t = Instant::now();
    let (svc, h) = LibraryService::start(&db, &dir.join("session.db")).map_err(|e| format!("does not open: {e:?}"))?;
    h.status().map_err(|e| format!("no status: {e:?}"))?;
    let open_ms = t.elapsed().as_millis();
    // finish whatever the kill interrupted: an unfinished import is closed, then every run is undone
    let runs = h.list_import_runs().map_err(|e| format!("list: {e:?}"))?;
    let mut finished_runs = 0;
    for r in &runs {
        if r.finished.is_none() {
            h.finish_import(Role::Prep, r.id, "{}").map_err(|e| format!("finish: {e:?}"))?;
        }
    }
    for r in &runs {
        if r.undo_state == "available" {
            let rep = h.undo_import(Role::Background, r.id).map_err(|e| format!("undo run {}: {e:?}", r.id))?;
            if !rep.skipped.is_empty() {
                return Err(format!("undo skipped {:?}", rep.skipped.iter().take(2).collect::<Vec<_>>()));
            }
            finished_runs += 1;
        }
    }
    h.close().map_err(|e| format!("close: {e:?}"))?;
    svc.join();
    let c = Connection::open_with_flags(&db, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(|e| e.to_string())?;
    let ic: String = c.query_row("PRAGMA integrity_check", [], |r| r.get(0)).map_err(|e| e.to_string())?;
    if ic != "ok" {
        return Err(format!("integrity_check: {ic}"));
    }
    for t in ["record", "cue", "grid", "record_path", "origin", "playlist", "playlist_item", "import_undo_row", "blob", "blob_content"] {
        let n: i64 = c.query_row(&format!("SELECT count(*) FROM {t}"), [], |r| r.get(0)).map_err(|e| e.to_string())?;
        if n != 0 {
            return Err(format!("{n} rows left in {t} after the undo"));
        }
    }
    Ok((open_ms, runs.len(), finished_runs))
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    match a.get(1).map(String::as_str) {
        Some("child") => child(&PathBuf::from(&a[2])),
        Some("soak") => soak(&PathBuf::from(&a[2]), a[3].parse().unwrap(), a.get(4).is_some_and(|m| m == "perf")),
        Some("childfold") => child_fold(&PathBuf::from(&a[2])),
        Some("childhook") => child_hook(&PathBuf::from(&a[2])),
        Some("childstate") => child_state(&PathBuf::from(&a[2])),
        Some("childundo") => child_undo(&PathBuf::from(&a[2])),
        Some("parent") => parent(&PathBuf::from(&a[2]), a[3].parse().unwrap(), a[4].parse().unwrap(), a.get(5).and_then(|s| s.parse().ok()).unwrap_or(8000), a.get(6).map(String::as_str).unwrap_or("")),
        _ => eprintln!("killtest parent <dir> <kills> <seed> [max_ms] | child <dir>"),
    }
}
