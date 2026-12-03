//! The background hasher (2.2 "Cost"): level 2 for a list of files, at background priority
//! (Windows' background mode lowers the thread's CPU and I/O priority), with progress, a stop
//! flag, and a journal of finished files so a later run continues where it stopped.

use crate::{audio_hash_stop, hex, payload, stat_key, IdError};
use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq)]
pub struct Done {
    pub path: PathBuf,
    pub size: u64,
    pub mtime_ns: i128,
    pub payload_bytes: u64,
    pub audio_hash: String,
}

/// Progress shared with the screen.
#[derive(Default)]
pub struct Progress {
    pub files_done: AtomicU64,
    pub bytes_done: AtomicU64,
    pub failed: AtomicU64,
}

#[cfg(windows)]
fn background(on: bool) {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentThread() -> isize;
        fn SetThreadPriority(h: isize, p: i32) -> i32;
    }
    const THREAD_MODE_BACKGROUND_BEGIN: i32 = 0x0001_0000;
    const THREAD_MODE_BACKGROUND_END: i32 = 0x0002_0000;
    unsafe {
        SetThreadPriority(GetCurrentThread(), if on { THREAD_MODE_BACKGROUND_BEGIN } else { THREAD_MODE_BACKGROUND_END });
    }
}
#[cfg(not(windows))]
fn background(_on: bool) {}

/// The journal: one line per finished file, `audio_hash \t size \t mtime_ns \t payload \t path`.
/// A file whose size or modified time changed since is hashed again.
pub fn read_journal(j: &Path) -> HashMap<PathBuf, Done> {
    let mut out = HashMap::new();
    let Ok(t) = std::fs::read_to_string(j) else { return out };
    for l in t.lines() {
        let p: Vec<&str> = l.splitn(5, '\t').collect();
        if p.len() != 5 {
            continue; // a line cut short by a crash
        }
        let (Ok(size), Ok(mt), Ok(pl)) = (p[1].parse(), p[2].parse(), p[3].parse()) else { continue };
        let d = Done { path: PathBuf::from(p[4]), size, mtime_ns: mt, payload_bytes: pl, audio_hash: p[0].to_string() };
        out.insert(d.path.clone(), d);
    }
    out
}

/// Hash `files` not yet in the journal `j` (or changed since), appending each result to it.
/// Stops between pieces when `stop` is set. Returns what this run did, and the files that failed.
pub fn run(files: &[PathBuf], j: &Path, stop: Arc<AtomicBool>, prog: Arc<Progress>) -> (Vec<Done>, Vec<(PathBuf, String)>) {
    background(true);
    let known = read_journal(j);
    let mut journal = std::fs::OpenOptions::new().create(true).append(true).open(j).expect("the journal");
    // a line cut short by a crash has no newline: end it, or the next line would be glued to it
    if std::fs::read(j).map(|b| !b.is_empty() && !b.ends_with(b"\n")).unwrap_or(false) {
        let _ = journal.write_all(b"\n");
    }
    let mut did = Vec::new();
    let mut bad = Vec::new();
    for f in files {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        let Ok((size, mt)) = stat_key(f) else {
            bad.push((f.clone(), "missing".into()));
            prog.failed.fetch_add(1, Ordering::Relaxed);
            continue;
        };
        if known.get(f).is_some_and(|d| d.size == size && d.mtime_ns == mt) {
            continue;
        }
        let r = payload(f).and_then(|p| {
            let s = stop.clone();
            audio_hash_stop(f, &p, &move || s.load(Ordering::Relaxed)).map(|h| (p, h))
        });
        match r {
            Ok((p, Some(h))) => {
                let d = Done { path: f.clone(), size, mtime_ns: mt, payload_bytes: p.len(), audio_hash: hex(&h) };
                let _ = writeln!(journal, "{}\t{}\t{}\t{}\t{}", d.audio_hash, d.size, d.mtime_ns, d.payload_bytes, d.path.display());
                let _ = journal.flush();
                prog.files_done.fetch_add(1, Ordering::Relaxed);
                prog.bytes_done.fetch_add(p.len(), Ordering::Relaxed);
                did.push(d);
            }
            Ok((_, None)) => break, // stopped in the middle of a file: it is hashed again next time
            Err(e) => {
                let why = match e {
                    IdError::Io(s) | IdError::Bad(s) => s,
                    IdError::Unknown => "not an audio format Crate reads".into(),
                };
                bad.push((f.clone(), why));
                prog.failed.fetch_add(1, Ordering::Relaxed);
            }
        }
    }
    background(false);
    (did, bad)
}
