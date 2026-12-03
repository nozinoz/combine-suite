//! rbkill: the kill test of the rekordbox import on the library service (write path, sub-slice 4).
//!
//! `rbkill parent <dir> <kills> <seed> <max_ms> [tracks]` makes a synthetic library and rekordbox export per
//! round, starts a child (`rbkill child <round dir>`) that runs `apply_via_service`, kills it at a random,
//! logged moment (1 ms .. max_ms, so also during the backup and before the first batch), and then checks:
//!   - the library opens through the service, integrity_check ok, foreign_key_check empty;
//!   - no half track and no half batch: every record has 0 or 2 cues, a cue and a grid go together, title
//!     and artist go together, tracks with cues are a multiple of the batch size (or all);
//!   - every batch the child acknowledged (fsynced to ack.log at the start of the next batch) is present;
//!   - the undo rows are consistent: seq contiguous, one undo row per origin row (+ the playlist rows);
//!   - a re-run (new diff, nothing but what is missing) completes the import to the exact end state;
//!   - undoing every run (newest first) returns the data tables to before the import.
//! Every fifth round the "user" edits a title between the kill and the re-run: it must survive both.
//! Synthetic data only. Results go to <dir>/rbkill-results.txt. Run through the build slot.

use combine_adapters::diff::{diff, ImportDiff};
use combine_adapters::matcher::{plan, LibView};
use combine_adapters::merge::{apply_via_service, ApplyOptions, BatchHook, SERVICE_BATCH_TRACKS};
use combine_adapters::rekordbox_xml::{self, Collection};
use combine_adapters::undo::undo;
use combine_library::LibraryService;
use rusqlite::{params, Connection, OpenFlags};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn splitmix(x: &mut u64) -> u64 {
    *x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *x;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn uri(p: &str) -> String {
    format!("file://localhost/{}", p.replace(' ', "%20"))
}

fn song_path(i: usize) -> String {
    format!("D:/Music/t{i}.mp3")
}

/// The marker rbkill writes into every folder it creates; it deletes nothing that does not carry it.
const MARKER: &str = ".rbkill-scratch";

/// May rbkill use `dir` as its scratch folder? It must live under the system temp folder or carry "rbkill" or
/// "scratch" in its path, and if it exists it must be empty or already be an rbkill scratch folder (marker).
/// A mistyped folder with other people's files in it is refused.
fn scratch_ok(dir: &Path) -> Result<(), String> {
    let s = dir.to_string_lossy().to_lowercase().replace('\\', "/");
    let tmp = std::env::temp_dir().to_string_lossy().to_lowercase().replace('\\', "/");
    let tmp = tmp.trim_end_matches('/').to_string();
    if s.trim_end_matches('/') == tmp {
        return Err("the system temp folder itself is not a scratch folder".into());
    }
    if !(s.starts_with(&format!("{tmp}/")) || s.contains("rbkill") || s.contains("scratch")) {
        return Err(format!("{} is not under the system temp folder and has no 'rbkill' or 'scratch' in its path", dir.display()));
    }
    if dir.exists() {
        let empty = std::fs::read_dir(dir).map(|mut d| d.next().is_none()).unwrap_or(false);
        if !empty && !dir.join(MARKER).exists() {
            return Err(format!("{} exists, is not empty and is not an rbkill scratch folder (no {MARKER} marker): refusing, nothing was touched", dir.display()));
        }
    }
    Ok(())
}

/// Claim `dir` as a scratch folder: check it, create it, write the marker.
fn claim(dir: &Path) -> Result<(), String> {
    scratch_ok(dir)?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    std::fs::write(dir.join(MARKER), "written by rbkill: this folder may be emptied and deleted by rbkill\n").map_err(|e| e.to_string())
}

/// Delete a folder rbkill made (one that carries the marker); anything else is left alone.
fn clear_scratch(dir: &Path) -> Result<(), String> {
    if !dir.exists() {
        return Ok(());
    }
    if !dir.join(MARKER).exists() {
        return Err(format!("{} has no {MARKER} marker: not deleted", dir.display()));
    }
    std::fs::remove_dir_all(dir).map_err(|e| e.to_string())
}

/// A fresh, empty, marked folder for one round: an old one is replaced only if rbkill made it.
fn fresh_round_dir(dir: &Path) -> Result<(), String> {
    clear_scratch(dir)?;
    claim(dir)
}

/// A library of `n` songs and the export that adds title, artist, two hot cues, a grid and a playlist entry to each.
fn world(dir: &Path, n: usize) {
    fresh_round_dir(dir).expect("scratch folder for the round");
    let db = dir.join("crate.db");
    {
        let mut l = crate_schema::open(&db).unwrap();
        let tx = l.conn.transaction().unwrap();
        for i in 0..n {
            let mut u = [0u8; 16];
            u[..8].copy_from_slice(&(i as u64 + 1).to_le_bytes());
            tx.execute("INSERT INTO record(uid, sample_rate, created_at, modified_at, rev) VALUES (?1, 44100, 0, 0, 1)", params![&u[..]]).unwrap();
            let id = tx.last_insert_rowid();
            tx.execute("INSERT INTO record_path(record, rel_path, path_key, is_primary, modified_at, rev) VALUES (?1, ?2, lower(?2), 1, 0, 1)", params![id, song_path(i)]).unwrap();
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
    std::fs::write(dir.join("export.xml"), xml).unwrap();
}

fn make_diff(dir: &Path) -> (Collection, ImportDiff) {
    let xml = std::fs::read_to_string(dir.join("export.xml")).unwrap();
    let col = rekordbox_xml::read(xml.as_bytes()).unwrap();
    let db = dir.join("crate.db");
    let c = Connection::open_with_flags(&db, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    let view = LibView::from_conn(&c).unwrap();
    let p = plan(&col, &view);
    let d = diff(&col, &p, &db).unwrap();
    (col, d)
}

fn opts(dir: &Path, hook: Option<BatchHook>) -> ApplyOptions {
    ApplyOptions { backup_dir: Some(dir.join("backups")), on_batch: hook, ..Default::default() }
}

fn ack(f: &std::sync::Mutex<std::fs::File>, line: &str) {
    let mut g = f.lock().unwrap();
    let _ = writeln!(g, "{line}");
    let _ = g.sync_data(); // acknowledged = on disk in the side file
}

fn child(dir: &Path) {
    let (col, d) = make_diff(dir);
    let (svc, h) = LibraryService::start(&dir.join("crate.db"), &dir.join("session.db")).expect("start");
    let _ = svc; // the child is killed, never closed
    let f = Arc::new(std::sync::Mutex::new(std::fs::OpenOptions::new().create(true).append(true).open(dir.join("ack.log")).unwrap()));
    ack(&f, "started");
    let f2 = f.clone();
    let hook = BatchHook(Arc::new(move |step| ack(&f2, &format!("committed {step}"))));
    let r = apply_via_service(&h, Arc::new(col), Arc::new(d), &opts(dir, Some(hook)));
    ack(&f, if r.is_ok() { "done" } else { "failed" });
}

#[derive(Default)]
struct Round {
    acked_batches: usize,
    done: bool,
    tracks: i64,
    runs: i64,
    resumed_cues: usize,
}

fn q(c: &Connection, sql: &str) -> i64 {
    c.query_row(sql, [], |r| r.get(0)).unwrap_or_else(|e| panic!("{sql}: {e}"))
}

fn read_ack(dir: &Path) -> (usize, bool) {
    let t = std::fs::read_to_string(dir.join("ack.log")).unwrap_or_default();
    let mut n = 0usize;
    let mut done = false;
    for l in t.lines() {
        if let Some(k) = l.strip_prefix("committed ") {
            n = n.max(k.parse().unwrap_or(0));
        }
        if l == "done" {
            done = true;
        }
    }
    (n, done)
}

fn check_and_finish(dir: &Path, n: usize, user_edit: bool, say: &mut dyn FnMut(String)) -> Result<Round, String> {
    let db = dir.join("crate.db");
    let (acked, done) = read_ack(dir);
    let mut round = Round { acked_batches: acked, done, ..Default::default() };
    // 1. it opens through the service
    {
        let (svc, h) = LibraryService::start(&db, &dir.join("session.db")).map_err(|e| format!("does not open: {e:?}"))?;
        h.status().map_err(|e| format!("no status: {e:?}"))?;
        h.close().map_err(|e| format!("close: {e:?}"))?;
        svc.join();
    }
    let c = Connection::open_with_flags(&db, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(|e| e.to_string())?;
    let ic: String = c.query_row("PRAGMA integrity_check", [], |r| r.get(0)).map_err(|e| e.to_string())?;
    if ic != "ok" {
        return Err(format!("integrity_check: {ic}"));
    }
    let fk: i64 = c.query_row("SELECT count(*) FROM pragma_foreign_key_check", [], |r| r.get(0)).map_err(|e| e.to_string())?;
    if fk != 0 {
        return Err(format!("foreign_key_check: {fk} rows"));
    }
    // 2. no half track, no half batch
    let bad_cues = q(&c, "SELECT count(*) FROM (SELECT record, count(*) n FROM cue GROUP BY record HAVING n <> 2)");
    let cue_no_grid = q(&c, "SELECT count(*) FROM cue c LEFT JOIN grid g ON g.record = c.record WHERE g.record IS NULL");
    let grid_no_cue = q(&c, "SELECT count(*) FROM grid g WHERE NOT EXISTS (SELECT 1 FROM cue WHERE record = g.record)");
    let half_fields = q(&c, "SELECT count(*) FROM record WHERE (title IS NULL) <> (artist IS NULL)");
    if bad_cues + cue_no_grid + grid_no_cue + half_fields != 0 {
        return Err(format!("half track: {bad_cues} records with other than 2 cues, {cue_no_grid} cues without grid, {grid_no_cue} grids without cues, {half_fields} half-filled fields"));
    }
    let tracks = q(&c, "SELECT count(DISTINCT record) FROM cue");
    round.tracks = tracks;
    if tracks % SERVICE_BATCH_TRACKS as i64 != 0 && tracks != n as i64 {
        return Err(format!("half batch: {tracks} tracks with cues is not a multiple of {SERVICE_BATCH_TRACKS}"));
    }
    // 3. every acknowledged batch is present (batch k-1 committed when batch k started: tracks = (k-1)*10)
    let acked_tracks = if acked <= 1 { 0 } else { (((acked - 1) * SERVICE_BATCH_TRACKS) as i64).min(n as i64) };
    if tracks < acked_tracks {
        return Err(format!("an acknowledged batch is missing: {tracks} tracks present, {acked_tracks} acknowledged"));
    }
    // 4. undo rows consistent
    round.runs = q(&c, "SELECT count(*) FROM import_run");
    if round.runs > 1 {
        return Err(format!("{} import runs after one run", round.runs));
    }
    let undo_rows = q(&c, "SELECT count(*) FROM import_undo_row");
    let max_seq = q(&c, "SELECT COALESCE(max(seq), 0) FROM import_undo_row");
    let playlist_rows = q(&c, "SELECT count(*) FROM import_undo_row WHERE op = 4");
    let origin = q(&c, "SELECT count(*) FROM origin");
    if max_seq != undo_rows {
        return Err(format!("undo seq has gaps: {undo_rows} rows, max seq {max_seq}"));
    }
    if undo_rows - playlist_rows != origin {
        return Err(format!("undo rows {undo_rows} (playlist rows {playlist_rows}) do not match origin rows {origin}"));
    }
    let items = q(&c, "SELECT count(*) FROM playlist_item");
    if items % combine_adapters::merge::SERVICE_BATCH_ITEMS as i64 != 0 && items != n as i64 {
        return Err(format!("half playlist batch: {items} items"));
    }
    if items != 0 && tracks != n as i64 {
        return Err("playlist items before all tracks".to_string());
    }
    if done && (round.runs != 1 || q(&c, "SELECT finished IS NOT NULL FROM import_run") != 1) {
        return Err("the child said done but the run is not finished".to_string());
    }
    drop(c);
    // the "user" edits a title between the kill and the re-run
    if user_edit {
        let w = Connection::open(&db).map_err(|e| e.to_string())?;
        w.execute("UPDATE record SET title = 'User edit', edited_fields = '[\"title\"]', rev = rev + 1000000 WHERE id = 1", []).map_err(|e| e.to_string())?;
    }
    // 5. a re-run completes the import
    {
        let (col, d) = make_diff(dir);
        let (svc, h) = LibraryService::start(&db, &dir.join("session.db")).map_err(|e| format!("restart: {e:?}"))?;
        let r = apply_via_service(&h, Arc::new(col), Arc::new(d), &ApplyOptions { resume: true, ..opts(dir, None) });
        h.close().map_err(|e| format!("close: {e:?}"))?;
        svc.join();
        match r {
            Ok(rep) => round.resumed_cues = rep.cues,
            Err(e) => return Err(format!("the re-run failed: {e:?}")),
        }
    }
    let c = Connection::open_with_flags(&db, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(|e| e.to_string())?;
    let (cues, grids, items) = (q(&c, "SELECT count(*) FROM cue"), q(&c, "SELECT count(*) FROM grid"), q(&c, "SELECT count(*) FROM playlist_item"));
    if (cues, grids, items) != (2 * n as i64, n as i64, n as i64) {
        return Err(format!("after the re-run: {cues} cues, {grids} grids, {items} items (want {}, {n}, {n})", 2 * n));
    }
    let unfinished = q(&c, "SELECT count(*) FROM import_run WHERE finished IS NULL");
    let last_finished = q(&c, "SELECT finished IS NOT NULL FROM import_run ORDER BY id DESC LIMIT 1");
    if last_finished != 1 {
        return Err("the completing run is not finished".to_string());
    }
    if user_edit {
        let t: String = c.query_row("SELECT title FROM record WHERE id = 1", [], |r| r.get(0)).map_err(|e| e.to_string())?;
        if t != "User edit" {
            return Err(format!("the user's title was overwritten: {t}"));
        }
    }
    let ids: Vec<i64> = {
        let mut st = c.prepare("SELECT id FROM import_run ORDER BY id DESC").map_err(|e| e.to_string())?;
        let v = st.query_map([], |r| r.get(0)).map_err(|e| e.to_string())?.collect::<Result<Vec<i64>, _>>().map_err(|e| e.to_string())?;
        v
    };
    drop(c);
    // 6. undo every run, newest first: the data is back to before the import
    let mut w = Connection::open(&db).map_err(|e| e.to_string())?;
    w.execute_batch("PRAGMA foreign_keys = ON").map_err(|e| e.to_string())?;
    for id in &ids {
        let u = undo(&mut w, *id).map_err(|e| format!("undo run {id}: {e}"))?;
        if !u.skipped.is_empty() && !(user_edit && u.skipped.iter().all(|s| s.contains("record 1 title"))) {
            return Err(format!("undo run {id} skipped: {:?}", u.skipped));
        }
    }
    let (cues, grids, items, lists) = (q(&w, "SELECT count(*) FROM cue"), q(&w, "SELECT count(*) FROM grid"), q(&w, "SELECT count(*) FROM playlist_item"), q(&w, "SELECT count(*) FROM playlist"));
    let titled = q(&w, "SELECT count(*) FROM record WHERE title IS NOT NULL OR artist IS NOT NULL");
    let want_titled = i64::from(user_edit);
    if (cues, grids, items, lists, titled) != (0, 0, 0, 0, want_titled) {
        return Err(format!("after undo: {cues} cues, {grids} grids, {items} items, {lists} lists, {titled} titled records (want 0,0,0,0,{want_titled})"));
    }
    let _ = unfinished;
    say(format!("    ok: {} tracks landed, {} batch ack(s), done={}, re-run added {} cues, undone", round.tracks, round.acked_batches, round.done, round.resumed_cues));
    Ok(round)
}

fn parent(dir: &Path, kills: u32, seed: u64, max_ms: u64, n: usize) {
    if let Err(e) = claim(dir) {
        eprintln!("rbkill: refusing: {e}");
        std::process::exit(2);
    }
    let mut out = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("rbkill-results.txt")).unwrap();
    let mut say = |s: String| {
        println!("{s}");
        let _ = writeln!(out, "{s}");
    };
    say(format!("rbkill: {kills} kills, seed {seed}, delay 1..{max_ms} ms, {n} tracks, batch {SERVICE_BATCH_TRACKS} tracks"));
    let exe = std::env::current_exe().unwrap();
    let t0 = Instant::now();
    let mut fail = Vec::new();
    let (mut before_run, mut mid, mut finished) = (0, 0, 0);
    for i in 0..kills {
        let mut s = seed ^ (u64::from(i) + 1).wrapping_mul(0x9E37_79B9);
        let delay = 1 + splitmix(&mut s) % max_ms;
        let rd = dir.join(format!("round-{i}"));
        world(&rd, n);
        let mut ch = Command::new(&exe).arg("child").arg(&rd).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
        std::thread::sleep(Duration::from_millis(delay));
        let _ = ch.kill();
        let _ = ch.wait();
        say(format!("round {i}: seed {s}, kill after {delay} ms"));
        let user_edit = i % 5 == 0;
        match check_and_finish(&rd, n, user_edit, &mut say) {
            Ok(r) => {
                if r.runs == 0 {
                    before_run += 1;
                } else if r.done {
                    finished += 1;
                } else {
                    mid += 1;
                }
                let _ = clear_scratch(&rd);
            }
            Err(e) => {
                say(format!("    FAIL round {i} (seed {s}, delay {delay} ms): {e}; kept {}", rd.display()));
                fail.push(format!("round {i}: {e}"));
            }
        }
    }
    say(format!(
        "killed before the run row: {before_run}, mid-import: {mid}, after completion: {finished}; {:.1} s",
        t0.elapsed().as_secs_f64()
    ));
    say(if fail.is_empty() { "RESULT PASS".to_string() } else { format!("RESULT FAIL: {}", fail.join("; ")) });
    std::process::exit(i32::from(!fail.is_empty()));
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    match a.get(1).map(String::as_str) {
        Some("child") => child(&PathBuf::from(&a[2])),
        Some("parent") => parent(&PathBuf::from(&a[2]), a[3].parse().unwrap(), a[4].parse().unwrap(), a[5].parse().unwrap(), a.get(6).and_then(|s| s.parse().ok()).unwrap_or(600)),
        _ => eprintln!("rbkill parent <dir> <kills> <seed> <max_ms> [tracks] | child <dir>"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join("rbkill-guard-tests").join(format!("{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d); // our own test path under temp, built from a literal
        d
    }

    #[test]
    fn a_folder_with_foreign_files_is_refused_and_nothing_is_deleted() {
        let d = temp("foreign");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("my-music.flac"), b"not rbkill's").unwrap();
        std::fs::create_dir_all(d.join("Album")).unwrap();
        std::fs::write(d.join("Album").join("a.mp3"), b"x").unwrap();
        assert!(claim(&d).is_err());
        assert!(fresh_round_dir(&d).is_err());
        assert!(clear_scratch(&d).is_err());
        assert!(d.join("my-music.flac").exists() && d.join("Album").join("a.mp3").exists(), "nothing was deleted");
        assert!(!d.join(MARKER).exists(), "no marker was written into a foreign folder");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn an_empty_folder_is_claimed_a_marked_one_is_reused_and_cleared() {
        let d = temp("own");
        std::fs::create_dir_all(&d).unwrap();
        claim(&d).unwrap();
        assert!(d.join(MARKER).exists());
        std::fs::write(d.join("round-file"), b"ours").unwrap();
        fresh_round_dir(&d).unwrap(); // marked: replaced
        assert!(d.join(MARKER).exists() && !d.join("round-file").exists());
        clear_scratch(&d).unwrap();
        assert!(!d.exists());
        // a path that does not exist yet is created
        claim(&d).unwrap();
        clear_scratch(&d).unwrap();
        let _ = std::fs::remove_dir_all(d.parent().unwrap());
    }

    #[test]
    fn a_path_outside_temp_without_rbkill_or_scratch_in_it_is_refused_even_if_empty_or_missing() {
        assert!(scratch_ok(Path::new("D:/Music/library")).is_err());
        assert!(scratch_ok(Path::new("C:/Users/someone/Documents")).is_err());
        assert!(scratch_ok(&std::env::temp_dir()).is_err(), "the temp folder itself");
        assert!(scratch_ok(Path::new("C:/no-such-folder-9f3/rbkill-run")).is_ok());
        assert!(scratch_ok(Path::new("E:/scratch/x")).is_ok());
    }
}
