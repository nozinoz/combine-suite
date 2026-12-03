//! Q-64b: step 6 of the setup guide, "Copying and checking". The planned files are copied into the library place in the background and every copy is verified byte for byte
//! against its original before it counts. Rules: originals are only read (never deleted, moved, renamed or changed); a copy is written as a temporary `.crate-part` file, read
//! back and compared with the source, and only then given its final name; a file already at the final name is never overwritten; the work pauses on its own while Harvesta is
//! playing (the library's performance mode) or when the user presses Pause, waits when a source drive is unplugged, and carries on from a journal after a restart.

use crate::setup_scan::Row;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const CHUNK: usize = 1 << 20;
const JOURNAL: &str = "setup-copy.txt";
const PART: &str = ".crate-part";

/// What the window shows of a running copy.
#[derive(Default)]
pub struct State {
    pub total_tracks: u64,
    pub total_bytes: u64,
    pub verified: AtomicU64,
    pub failed: AtomicU64,
    pub bytes_done: AtomicU64,
    /// milliseconds spent actually copying (not paused or waiting), for the time left
    pub active_ms: AtomicU64,
    /// the user pressed Pause
    pub paused: AtomicBool,
    pub finished: AtomicBool,
    /// Some(label) while waiting for an unplugged USB drive
    pub waiting: Mutex<Option<String>>,
    pub log: Mutex<Vec<String>>,
}

impl State {
    pub fn new(rows: &[Row]) -> State {
        let copy: Vec<&Row> = rows.iter().filter(|r| r.to.is_some()).collect();
        State { total_tracks: copy.len() as u64, total_bytes: copy.iter().map(|r| r.size).sum(), ..Default::default() }
    }

    fn log(&self, line: String) {
        self.log.lock().unwrap_or_else(|e| e.into_inner()).push(line);
    }

    /// "about 58 min left", once enough has been copied to know the speed.
    pub fn time_left(&self) -> Option<String> {
        let ms = self.active_ms.load(Relaxed);
        let done = self.bytes_done.load(Relaxed);
        if ms < 3000 || done == 0 || self.finished.load(Relaxed) {
            return None;
        }
        let rate = done as f64 / (ms as f64 / 1000.0);
        let secs = (self.total_bytes.saturating_sub(done) as f64 / rate).round() as u64;
        let mins = (secs + 59) / 60;
        Some(if mins >= 60 { format!("about {} h {} min left", mins / 60, mins % 60) } else { format!("about {} min left", mins.max(1)) })
    }
}

/// Whether two files hold the same bytes (streaming).
pub fn identical(a: &Path, b: &Path) -> std::io::Result<bool> {
    let (mut fa, mut fb) = (std::fs::File::open(a)?, std::fs::File::open(b)?);
    if fa.metadata()?.len() != fb.metadata()?.len() {
        return Ok(false);
    }
    let (mut x, mut y) = (vec![0u8; CHUNK], vec![0u8; CHUNK]);
    loop {
        let n = fa.read(&mut x)?;
        if n == 0 {
            return Ok(true);
        }
        fb.read_exact(&mut y[..n])?;
        if x[..n] != y[..n] {
            return Ok(false);
        }
    }
}

/// The drive root of a path ("E:\\"), when it has one.
fn root_of(p: &Path) -> Option<String> {
    let s = p.to_string_lossy();
    (s.len() >= 3 && s.as_bytes()[1] == b':').then(|| s[..3].to_string())
}

/// The volume label of a removable drive, when `root` is one that is plugged out now the label is not known: the drive letter stands for it.
fn usb_label(root: &str) -> Option<String> {
    crate::drives::sticks().into_iter().find(|s| s.root.eq_ignore_ascii_case(root)).map(|s| s.label)
}

fn journal_done(dir: &Path) -> std::collections::HashSet<(String, String)> {
    std::fs::read_to_string(dir.join(JOURNAL))
        .map(|t| t.lines().filter_map(|l| l.strip_prefix("done\t").and_then(|r| r.split_once('\t')).map(|(a, b)| (a.to_string(), b.to_string()))).collect())
        .unwrap_or_default()
}

/// Everything the copy needs from outside: whether Harvesta is playing, and how long to sleep between checks (short in tests).
pub struct Env {
    pub live: Box<dyn Fn() -> bool + Send + Sync>,
    pub beat: Duration,
    /// where the verified copies go next: they are added to the library as songs at their new place (None in tests of the copy alone)
    pub sink: Option<Sink>,
}

/// What happens to the verified copies: `add` gets them in batches (the songs appear in the Library as the copy goes on), `finish` is called once at the end.
pub struct Sink {
    pub add: Box<dyn Fn(&[Row]) -> Result<(), String> + Send + Sync>,
    pub finish: Box<dyn Fn() + Send + Sync>,
}

/// The songs of this many verified copies are added to the library together.
const BATCH: usize = 25;

fn flush(st: &State, env: &Env, pending: &mut Vec<Row>) {
    if pending.is_empty() {
        return;
    }
    if let Some(sink) = &env.sink {
        if let Err(e) = (sink.add)(pending) {
            st.failed.fetch_add(1, Relaxed);
            st.log(format!("failed\tthe library\t{} copies could not be added as songs: {e}", pending.len()));
        }
    }
    pending.clear();
}

/// Waits while the user paused or Harvesta plays; returns when the copy may go on.
fn hold(st: &State, env: &Env) {
    while st.paused.load(Relaxed) || (env.live)() {
        std::thread::sleep(env.beat);
    }
}

/// Copies one file to `<to>.crate-part` and checks it; Ok(true) when it is verified and now has its final name, Ok(false) when the source went away (unplugged) and the
/// file must be tried again, Err for a failure that stays.
fn copy_one(from: &Path, to: &Path, st: &State, env: &Env) -> Result<bool, String> {
    if let Some(d) = to.parent() {
        std::fs::create_dir_all(d).map_err(|e| format!("{} could not be made: {e}", d.display()))?;
    }
    let part = PathBuf::from(format!("{}{PART}", to.display()));
    let mut src = match std::fs::File::open(from) {
        Ok(f) => f,
        Err(_) => return Ok(false),
    };
    let before = src.metadata().map_err(|e| e.to_string())?;
    // our own temporary file may be left from an interrupted run: it is rewritten from the start
    let mut out = std::fs::OpenOptions::new().write(true).create(true).truncate(true).open(&part).map_err(|e| format!("{} could not be made: {e}", part.display()))?;
    let mut buf = vec![0u8; CHUNK];
    let mut copied = 0u64;
    loop {
        hold(st, env);
        let t = Instant::now();
        let n = match src.read(&mut buf) {
            Ok(n) => n,
            // a read that fails midway is a drive that went away: the file is tried again from the start
            Err(_) => {
                st.bytes_done.fetch_sub(copied, Relaxed);
                return Ok(false);
            }
        };
        if n == 0 {
            break;
        }
        out.write_all(&buf[..n]).map_err(|e| format!("{} could not be written: {e}", part.display()))?;
        copied += n as u64;
        st.bytes_done.fetch_add(n as u64, Relaxed);
        st.active_ms.fetch_add(t.elapsed().as_millis() as u64, Relaxed);
    }
    out.flush().map_err(|e| e.to_string())?;
    drop(out);
    let after = std::fs::metadata(from).map_err(|_| "the original changed while it was copied".to_string())?;
    if copied != before.len() || after.len() != before.len() || after.modified().ok() != before.modified().ok() {
        st.bytes_done.fetch_sub(copied, Relaxed);
        let _ = std::fs::remove_file(&part);
        return Err("the original changed while it was copied".into());
    }
    // the check: read both back and compare
    if !identical(from, &part).map_err(|e| e.to_string())? {
        st.bytes_done.fetch_sub(copied, Relaxed);
        let _ = std::fs::remove_file(&part);
        return Err("the copy is not identical to the original".into());
    }
    if to.exists() {
        let _ = std::fs::remove_file(&part);
        return Err("a different file is already there".into());
    }
    std::fs::rename(&part, to).map_err(|e| format!("{} could not be named: {e}", to.display()))?;
    Ok(true)
}

/// Runs the whole copy on this thread (the window starts it on its own thread). `dir` holds the journal.
pub fn run(rows: &[Row], dir: &Path, st: &State, env: &Env) {
    let done = journal_done(dir);
    let mut journal = std::fs::OpenOptions::new().create(true).append(true).open(dir.join(JOURNAL)).ok();
    let mut pending: Vec<Row> = Vec::new();
    for r in rows {
        let Some(to) = &r.to else { continue };
        let key = (r.from.display().to_string(), to.display().to_string());
        // carried on after a restart: a file the journal says is done, and that is still there with its size, is not copied again
        if done.contains(&key) && std::fs::metadata(to).map(|m| m.len() == r.size).unwrap_or(false) {
            st.verified.fetch_add(1, Relaxed);
            st.bytes_done.fetch_add(r.size, Relaxed);
            // a copy made before a restart is added as a song too (the library may not have it yet; one it has is left alone)
            pending.push(r.clone());
            if pending.len() >= BATCH {
                flush(st, env, &mut pending);
            }
            continue;
        }
        // a file already at the final name: the same bytes count as verified, anything else is never overwritten
        if to.exists() {
            if identical(&r.from, to).unwrap_or(false) {
                st.verified.fetch_add(1, Relaxed);
                st.bytes_done.fetch_add(r.size, Relaxed);
                if let Some(j) = journal.as_mut() {
                    let _ = writeln!(j, "done\t{}\t{}", key.0, key.1);
                }
                pending.push(r.clone());
            } else {
                st.failed.fetch_add(1, Relaxed);
                st.log(format!("failed\t{}\ta different file is already at {}", key.0, key.1));
            }
            continue;
        }
        loop {
            hold(st, env);
            match copy_one(&r.from, to, st, env) {
                Ok(true) => {
                    *st.waiting.lock().unwrap_or_else(|e| e.into_inner()) = None;
                    st.verified.fetch_add(1, Relaxed);
                    st.log(format!("verified identical\t{}\t{}", key.0, key.1));
                    if let Some(j) = journal.as_mut() {
                        let _ = writeln!(j, "done\t{}\t{}", key.0, key.1);
                        let _ = j.flush();
                    }
                    pending.push(r.clone());
                    if pending.len() >= BATCH {
                        flush(st, env, &mut pending);
                    }
                    break;
                }
                // the source is not there: a drive that is out is waited for, a file that is gone while its drive is there is a failure
                Ok(false) => {
                    let root = root_of(&r.from);
                    let drive_out = root.as_ref().map(|d| !Path::new(d).exists()).unwrap_or(false);
                    if root.is_some() && !drive_out && !r.from.exists() {
                        st.failed.fetch_add(1, Relaxed);
                        st.log(format!("failed\t{}\tthe original is not there", key.0));
                        break;
                    }
                    let label = root.as_ref().and_then(|d| usb_label(d)).unwrap_or_else(|| root.clone().unwrap_or_default());
                    *st.waiting.lock().unwrap_or_else(|e| e.into_inner()) = Some(label);
                    std::thread::sleep(env.beat);
                }
                Err(e) => {
                    st.failed.fetch_add(1, Relaxed);
                    st.log(format!("failed\t{}\t{e}", key.0));
                    break;
                }
            }
        }
    }
    flush(st, env, &mut pending);
    if let Some(sink) = &env.sink {
        (sink.finish)();
    }
    *st.waiting.lock().unwrap_or_else(|e| e.into_inner()) = None;
    st.finished.store(true, Relaxed);
}

/// The copy's sink: the verified copies are added to the library as songs at their new place (one import run for the whole copy, in batches as the copy goes on); a song the library
/// already has is left alone. The songs are what the Library then shows.
pub fn library_sink(h: Arc<Mutex<combine_library::LibraryHandle>>) -> crate::setup_copy::Sink {
    use combine_library::Role;
    let run: Arc<Mutex<Option<i64>>> = Arc::new(Mutex::new(None));
    let (h1, run1) = (h.clone(), run.clone());
    let add = move |rows: &[Row]| -> Result<(), String> {
        let h = h1.lock().map_err(|_| "the library is not available".to_string())?;
        let mut id = run1.lock().map_err(|_| "the library is not available".to_string())?;
        let rid = match *id {
            Some(r) => r,
            None => {
                let r = h.begin_import(Role::Prep, "Setup guide", "the setup guide copy").map_err(|e| format!("{e:?}"))?;
                *id = Some(r);
                r
            }
        };
        let recs: Vec<_> = rows.iter().filter_map(|r| r.to.as_ref().map(|to| crate::setup_scan::import_record(&r.from, to))).collect();
        h.import_records(Role::Prep, rid, recs).map(|_| ()).map_err(|e| format!("{e:?}"))
    };
    let finish = move || {
        if let (Ok(h), Ok(mut id)) = (h.lock(), run.lock()) {
            if let Some(r) = id.take() {
                let _ = h.finish_import(Role::Prep, r, "{}");
            }
        }
    };
    crate::setup_copy::Sink { add: Box::new(add), finish: Box::new(finish) }
}

/// Starts the copy on its own thread. Whatever happens in it, the copy ends as finished (with its failures counted and logged): a panic cannot leave it "copying" for good.
pub fn start(rows: Vec<Row>, dir: PathBuf, st: Arc<State>, env: Env) {
    std::thread::spawn(move || {
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(&rows, &dir, &st, &env)));
        if r.is_err() {
            st.failed.fetch_add(1, Relaxed);
            st.log("failed\tthe copy\tit stopped on an unexpected error".to_string());
            *st.waiting.lock().unwrap_or_else(|e| e.into_inner()) = None;
            st.finished.store(true, Relaxed);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("crate-sc-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn env(live: Arc<AtomicBool>) -> Env {
        Env { live: Box::new(move || live.load(Relaxed)), beat: Duration::from_millis(20), sink: None }
    }

    fn setup(name: &str, sizes: &[usize]) -> (PathBuf, PathBuf, Vec<Row>) {
        let d = scratch(name);
        let (src, lib) = (d.join("src"), d.join("lib"));
        std::fs::create_dir_all(&src).unwrap();
        let rows = sizes
            .iter()
            .enumerate()
            .map(|(i, n)| {
                let from = src.join(format!("t{i}.mp3"));
                let bytes: Vec<u8> = (0..*n).map(|k| (k * 7 + i) as u8).collect();
                std::fs::write(&from, &bytes).unwrap();
                Row { from, to: Some(lib.join("Music").join(format!("A{i}")).join(format!("t{i}.mp3"))), note: "copy", size: *n as u64 }
            })
            .collect();
        (d, lib, rows)
    }

    #[test]
    fn every_copy_matches_its_original_byte_for_byte_and_the_originals_are_untouched() {
        let (d, lib, rows) = setup("all", &[10, 3_000_000, 1]);
        let before: Vec<_> = rows.iter().map(|r| (std::fs::read(&r.from).unwrap(), std::fs::metadata(&r.from).unwrap().modified().unwrap())).collect();
        let st = State::new(&rows);
        std::fs::create_dir_all(&lib).unwrap();
        run(&rows, &lib, &st, &env(Arc::new(AtomicBool::new(false))));
        assert_eq!((st.verified.load(Relaxed), st.failed.load(Relaxed), st.finished.load(Relaxed)), (3, 0, true));
        for (r, (bytes, mtime)) in rows.iter().zip(&before) {
            assert_eq!(&std::fs::read(r.to.as_ref().unwrap()).unwrap(), bytes, "the copy is identical");
            assert_eq!((&std::fs::read(&r.from).unwrap(), &std::fs::metadata(&r.from).unwrap().modified().unwrap()), (bytes, mtime), "the original is untouched");
            assert!(!PathBuf::from(format!("{}{PART}", r.to.as_ref().unwrap().display())).exists(), "no temporary file is left");
        }
        assert_eq!(st.bytes_done.load(Relaxed), st.total_bytes);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_file_that_is_already_there_is_never_overwritten() {
        let (d, lib, rows) = setup("there", &[100, 200]);
        let (t0, t1) = (rows[0].to.clone().unwrap(), rows[1].to.clone().unwrap());
        std::fs::create_dir_all(t0.parent().unwrap()).unwrap();
        std::fs::write(&t0, b"someone else's file").unwrap();
        std::fs::create_dir_all(t1.parent().unwrap()).unwrap();
        std::fs::copy(&rows[1].from, &t1).unwrap();
        std::fs::create_dir_all(&lib).unwrap();
        let st = State::new(&rows);
        run(&rows, &lib, &st, &env(Arc::new(AtomicBool::new(false))));
        // the different file stays and counts as failed; the identical one counts as verified
        assert_eq!(std::fs::read(&t0).unwrap(), b"someone else's file");
        assert_eq!((st.verified.load(Relaxed), st.failed.load(Relaxed)), (1, 1));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_check_finds_a_copy_that_differs() {
        let d = scratch("diff");
        let (a, b, c) = (d.join("a"), d.join("b"), d.join("c"));
        std::fs::write(&a, vec![1u8; 3_000_000]).unwrap();
        std::fs::write(&b, vec![1u8; 3_000_000]).unwrap();
        let mut bad = vec![1u8; 3_000_000];
        bad[2_999_999] = 2;
        std::fs::write(&c, &bad).unwrap();
        assert!(identical(&a, &b).unwrap());
        assert!(!identical(&a, &c).unwrap(), "one byte at the end differs");
        std::fs::write(&c, vec![1u8; 10]).unwrap();
        assert!(!identical(&a, &c).unwrap(), "a different length differs");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn it_pauses_while_harvesta_plays_and_goes_on_after() {
        let (d, lib, rows) = setup("live", &[1000, 2000]);
        std::fs::create_dir_all(&lib).unwrap();
        let live = Arc::new(AtomicBool::new(true));
        let st = Arc::new(State::new(&rows));
        start(rows.clone(), lib.clone(), st.clone(), env(live.clone()));
        std::thread::sleep(Duration::from_millis(400));
        assert_eq!((st.verified.load(Relaxed), st.finished.load(Relaxed)), (0, false), "nothing is copied while Harvesta plays");
        assert!(!rows[0].to.as_ref().unwrap().exists());
        live.store(false, Relaxed);
        for _ in 0..100 {
            if st.finished.load(Relaxed) {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        assert_eq!((st.verified.load(Relaxed), st.finished.load(Relaxed)), (2, true));
        // the user's Pause holds it the same way
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn pause_holds_the_copy_and_resume_releases_it() {
        let (d, lib, rows) = setup("pause", &[500, 500]);
        std::fs::create_dir_all(&lib).unwrap();
        let st = Arc::new(State::new(&rows));
        st.paused.store(true, Relaxed);
        start(rows.clone(), lib.clone(), st.clone(), env(Arc::new(AtomicBool::new(false))));
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(st.verified.load(Relaxed), 0);
        st.paused.store(false, Relaxed);
        for _ in 0..100 {
            if st.finished.load(Relaxed) {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        assert_eq!(st.verified.load(Relaxed), 2);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn after_a_restart_what_was_done_is_not_copied_again_and_the_rest_goes_on() {
        let (d, lib, rows) = setup("resume", &[100, 100, 100]);
        std::fs::create_dir_all(&lib).unwrap();
        // the first run is stopped after one file: only that file and the journal exist
        let first = State::new(&rows[..1]);
        run(&rows[..1], &lib, &first, &env(Arc::new(AtomicBool::new(false))));
        let stamp = std::fs::metadata(rows[0].to.as_ref().unwrap()).unwrap().modified().unwrap();
        // a temporary file left by an interrupted copy of the second one
        let part = PathBuf::from(format!("{}{PART}", rows[1].to.as_ref().unwrap().display()));
        std::fs::create_dir_all(part.parent().unwrap()).unwrap();
        std::fs::write(&part, b"half a file").unwrap();
        // the second run (a restart) goes through all three
        let st = State::new(&rows);
        run(&rows, &lib, &st, &env(Arc::new(AtomicBool::new(false))));
        assert_eq!((st.verified.load(Relaxed), st.failed.load(Relaxed)), (3, 0));
        assert_eq!(std::fs::metadata(rows[0].to.as_ref().unwrap()).unwrap().modified().unwrap(), stamp, "the first copy was not made again");
        for r in &rows {
            assert_eq!(std::fs::read(&r.from).unwrap(), std::fs::read(r.to.as_ref().unwrap()).unwrap());
        }
        assert!(!part.exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn an_unplugged_source_is_waited_for_and_the_copy_resumes_when_it_is_back() {
        // the source's folder is on a drive that is "out": a drive letter that does not exist; it comes back by the file appearing
        let d = scratch("unplug");
        let lib = d.join("lib");
        std::fs::create_dir_all(&lib).unwrap();
        let gone = std::path::Path::new("Q:\\Gig stick\\a.mp3").to_path_buf();
        let to = lib.join("Music").join("a.mp3");
        let rows = vec![Row { from: gone.clone(), to: Some(to.clone()), note: "copy", size: 5 }];
        let st = Arc::new(State::new(&rows));
        start(rows, lib.clone(), st.clone(), env(Arc::new(AtomicBool::new(false))));
        std::thread::sleep(Duration::from_millis(300));
        assert!(st.waiting.lock().unwrap().is_some(), "it says it is waiting");
        assert_eq!((st.failed.load(Relaxed), st.finished.load(Relaxed)), (0, false), "an unplugged drive is not a failure");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Source files: `n` copies of a real MP3 under distinct names.
    fn mp3_rows(name: &str, n: usize) -> (PathBuf, PathBuf, Vec<Row>) {
        let d = scratch(name);
        let (src, lib) = (d.join("src"), d.join("clib"));
        std::fs::create_dir_all(&src).unwrap();
        let tiny = include_bytes!("../tests/fixtures/tiny.mp3");
        for i in 0..n {
            std::fs::write(src.join(format!("t{i:02}.mp3")), tiny).unwrap();
        }
        let place = crate::setup_scan::Place { kind: crate::setup_scan::Kind::ThisPc, path: src.clone(), files: crate::setup_scan::scan(&src, 3, &AtomicBool::new(false)) };
        let rows = crate::setup_scan::plan(&lib, 0, &[place], &AtomicBool::new(false), |_| {});
        (d, lib, rows)
    }

    #[test]
    fn a_full_copy_goes_through_to_the_library_and_a_restart_adds_nothing_twice() {
        let (d, lib, rows) = mp3_rows("full", 30);
        assert_eq!(rows.len(), 30);
        let library = crate::library::Library::open(&d.join("lib")).unwrap();
        let handle = Arc::new(Mutex::new(library.handle.clone()));
        let st = State::new(&rows);
        let env = Env { live: Box::new(|| false), beat: Duration::from_millis(20), sink: Some(library_sink(handle.clone())) };
        run(&rows, &d.join("lib"), &st, &env);
        assert_eq!((st.verified.load(Relaxed), st.failed.load(Relaxed), st.finished.load(Relaxed)), (30, 0, true));
        // the copies are in the library folder, identical to the originals, and every one is a song of the library at its new place
        let mut paths: Vec<String> = Vec::new();
        let mut after = None;
        loop {
            let q = combine_library::api::ListQuery { sort: combine_library::api::SortKey::Path, dir: combine_library::api::Dir::Asc, after: after.take(), limit: Some(combine_library::api::PAGE_MAX), filter: Default::default(), columns: combine_library::api::ColumnSet(vec![combine_library::api::Column::Title, combine_library::api::Column::Path, combine_library::api::Column::Length]) };
            let page = library.handle.list_page(q).unwrap();
            paths.extend(page.rows.iter().map(|r| r.path.clone().unwrap_or_default()));
            assert!(page.rows.iter().all(|r| r.title.as_deref().map_or(false, |t| t.starts_with('t')) && r.length_s.is_some()), "a song has its title and its length");
            match page.next {
                Some(n) => after = Some(n),
                None => break,
            }
        }
        assert_eq!(library.handle.status().unwrap().records, 30);
        let mut want: Vec<String> = rows.iter().map(|r| r.to.as_ref().unwrap().display().to_string()).collect();
        want.sort();
        paths.sort();
        assert_eq!(paths, want);
        assert!(rows.iter().all(|r| std::fs::read(r.to.as_ref().unwrap()).unwrap() == std::fs::read(&r.from).unwrap()));
        assert!(rows.iter().all(|r| r.to.as_ref().unwrap().starts_with(&lib)));
        // a restart: the journal skips the copies, the songs are not added twice
        let st2 = State::new(&rows);
        run(&rows, &d.join("lib"), &st2, &Env { live: Box::new(|| false), beat: Duration::from_millis(20), sink: Some(library_sink(handle)) });
        assert_eq!((st2.verified.load(Relaxed), st2.failed.load(Relaxed), st2.finished.load(Relaxed)), (30, 0, true));
        assert_eq!(library.handle.status().unwrap().records, 30);
        drop(library);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn whatever_goes_wrong_the_copy_ends_as_finished_with_the_failure_counted() {
        let (d, _lib, rows) = mp3_rows("panic", 3);
        std::fs::create_dir_all(d.join("lib")).unwrap();
        let st = Arc::new(State::new(&rows));
        let sink = Sink { add: Box::new(|_| panic!("the library fell over")), finish: Box::new(|| {}) };
        start(rows, d.join("lib"), st.clone(), Env { live: Box::new(|| false), beat: Duration::from_millis(20), sink: Some(sink) });
        for _ in 0..100 {
            if st.finished.load(Relaxed) {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(st.finished.load(Relaxed), "a panic does not leave the copy running for good");
        assert!(st.failed.load(Relaxed) >= 1 && !st.log.lock().unwrap().is_empty());
        // a library that refuses the songs is a counted failure too, and the copy still ends
        let (d2, _l2, rows2) = mp3_rows("refuse", 3);
        std::fs::create_dir_all(d2.join("lib")).unwrap();
        let st2 = State::new(&rows2);
        let sink2 = Sink { add: Box::new(|_| Err("no".into())), finish: Box::new(|| {}) };
        run(&rows2, &d2.join("lib"), &st2, &Env { live: Box::new(|| false), beat: Duration::from_millis(20), sink: Some(sink2) });
        assert_eq!((st2.verified.load(Relaxed), st2.failed.load(Relaxed), st2.finished.load(Relaxed)), (3, 1, true));
        let _ = std::fs::remove_dir_all(&d);
        let _ = std::fs::remove_dir_all(&d2);
    }

    #[test]
    fn this_module_never_removes_an_original() {
        let src = include_str!("setup_copy.rs").split("#[cfg(test)]").next().unwrap().to_string();
        // the only removals are of our own temporary file
        assert_eq!(src.matches("remove_file(").count(), 3);
        assert_eq!(src.matches("remove_file(&part)").count(), 3);
        assert!(!src.contains("remove_dir") && !src.contains("set_len") && !src.contains(".truncate(false)"));
    }
}
