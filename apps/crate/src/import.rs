//! Import > Traktor collection: the steps around the reader. Read on a worker thread (the window stays responsive), then the dry-run
//! report and the one-time drive mapping, then (on the user's confirm) the backup, then the write. The file picked is only ever read.
use crate::nml::map::PathMap;
use crate::nml::reader::{read_nml, NmlNode, NmlReport};
#[cfg(test)]
use crate::nml::reader::NmlTrack;
use crate::nml::report::{DryBuilder, DryRun};
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;

/// A collection read all at once. Tests and small tools only: the window and the import stream (`scan_file`, `write_import`) and never hold the tracks.
#[cfg(test)]
#[allow(dead_code)]
pub struct Loaded {
    pub tracks: Vec<NmlTrack>,
    pub tree: Vec<NmlNode>,
    pub report: NmlReport,
}

#[cfg(test)]
#[allow(dead_code)]
pub struct ReadJob {
    pub path: PathBuf,
    pub progress: Arc<AtomicU64>,
    rx: Receiver<Result<Loaded, String>>,
}

#[cfg(test)]
impl ReadJob {
    pub fn start(path: &Path) -> ReadJob {
        let (tx, rx) = channel();
        let progress = Arc::new(AtomicU64::new(0));
        let (p, pr) = (path.to_path_buf(), progress.clone());
        std::thread::spawn(move || {
            let r = std::fs::File::open(&p).map_err(|e| format!("could not open the file: {e}")).map(|f| {
                let mut tracks = Vec::new();
                let (tree, report) = read_nml(BufReader::with_capacity(1 << 20, f), |t| {
                    tracks.push(t);
                    pr.store(tracks.len() as u64, Relaxed);
                });
                Loaded { tracks, tree, report }
            });
            let _ = tx.send(r);
        });
        ReadJob { path: path.to_path_buf(), progress, rx }
    }

    pub fn done(&self) -> Option<Result<Loaded, String>> {
        match self.rx.try_recv() {
            Ok(r) => Some(r),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err("the reading stopped unexpectedly".into())),
        }
    }
}

/// What a pass over the file found, as counts only (the tracks are not kept): the dry-run report and the playlist tree.
#[allow(dead_code)] // tree and report stay for the result screen that lists what the file held
pub struct Scan {
    pub dry: DryRun,
    pub tree: Vec<NmlNode>,
    pub report: NmlReport,
}

/// One streaming pass: the file is read once, each track is counted into the dry run and dropped.
pub fn scan_file(path: &Path, map: &PathMap, progress: &AtomicU64) -> Result<Scan, String> {
    scan_file_with(path, map, progress, None, None)
}

/// The same pass, also counting the songs a library lookup says it has already (`known`).
pub fn scan_file_with(path: &Path, map: &PathMap, progress: &AtomicU64, known: Option<&dyn Fn(&str) -> bool>, different: Option<&dyn Fn(&str, Option<f64>, &str, &str) -> bool>) -> Result<Scan, String> {
    let f = std::fs::File::open(path).map_err(|e| format!("could not open the file: {e}"))?;
    let exists = |p: &str| Path::new(p).exists();
    let mut b = DryBuilder::new(map, &exists);
    if let Some(k) = known {
        b = b.with_known(k);
    }
    if let Some(f) = different {
        b = b.with_different(f);
    }
    let (tree, report) = read_nml(BufReader::with_capacity(1 << 20, f), |t| {
        b.add(&t);
        progress.fetch_add(1, Relaxed);
    });
    let dry = b.finish(&report, &tree);
    Ok(Scan { dry, tree, report })
}

/// A scan under way on its own thread: poll `done` from the window's frame.
pub struct ScanJob {
    pub path: PathBuf,
    pub bytes: u64,
    /// tracks seen so far
    pub progress: Arc<AtomicU64>,
    /// the drive mapping this scan was made with
    pub map: PathMap,
    rx: Receiver<Result<Scan, String>>,
}

impl ScanJob {
    pub fn start(path: &Path, map: PathMap) -> ScanJob {
        Self::start_known(path, map, None)
    }

    /// A scan that also counts the songs the library already has.
    pub fn start_known(path: &Path, map: PathMap, library: Option<combine_library::LibraryHandle>) -> ScanJob {
        let (tx, rx) = channel();
        let progress = Arc::new(AtomicU64::new(0));
        let (p, pr, m) = (path.to_path_buf(), progress.clone(), map.clone());
        let bytes = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
        std::thread::spawn(move || {
            let known = library.as_ref().map(|h| move |q: &str| h.find_by_path(q).ok().flatten().is_some());
            // the library's songs, read once, to count the ones the file lists as a different music file
            let view = library.as_ref().and_then(|h| crate::stage::LibView::load(h).ok());
            let different = view.as_ref().map(|v| move |q: &str, secs: Option<f64>, title: &str, artist: &str| matches!(v.judge_track(q, secs, title, artist), crate::stage::Verdict::NameLength(_) | crate::stage::Verdict::TitleLength(_)));
            let _ = tx.send(scan_file_with(&p, &m, &pr, known.as_ref().map(|k| k as &dyn Fn(&str) -> bool), different.as_ref().map(|f| f as &dyn Fn(&str, Option<f64>, &str, &str) -> bool)));
        });
        ScanJob { path: path.to_path_buf(), bytes, progress, map, rx }
    }

    pub fn done(&self) -> Option<Result<Scan, String>> {
        match self.rx.try_recv() {
            Ok(r) => Some(r),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err("the reading stopped unexpectedly".into())),
        }
    }
}

/// Where the window is in an import.
pub enum Stage {
    Idle,
    Reading(ScanJob),
    /// the dry-run report, with the drive mapping the user may type
    Report { scan: Scan, from: String, to: String, map: PathMap, source: PathBuf },
    /// the same two steps for a Mixxx library
    ReadingMixxx(crate::mixxx_import::Job),
    ReportMixxx(Box<crate::mixxx_import::Report>),
    Importing(crate::import_run::ImportRun),
    Done(String),
    Failed(String),
}

impl Stage {
    pub fn report(scan: Scan, source: PathBuf, map: PathMap) -> Stage {
        Stage::Report { scan, from: String::new(), to: String::new(), map, source }
    }
}

/// Where Traktor keeps its collection by default (the newest "Native Instruments\Traktor *" folder under Documents), if it is there.
/// Only lists folders; opens nothing.
pub fn default_collection_dir() -> Option<PathBuf> {
    let docs = std::env::var_os("USERPROFILE").map(|u| PathBuf::from(u).join("Documents").join("Native Instruments"))?;
    let mut best: Option<PathBuf> = None;
    for e in std::fs::read_dir(&docs).ok()?.flatten() {
        let p = e.path();
        if p.is_dir() && p.file_name().map(|n| n.to_string_lossy().starts_with("Traktor")).unwrap_or(false) && best.as_ref().map(|b| p > *b).unwrap_or(true) {
            best = Some(p);
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join(name)
    }

    #[test]
    fn a_collection_is_read_on_a_thread_and_the_file_is_not_touched() {
        let p = fixture("collection-3.11.1.nml");
        let before = std::fs::metadata(&p).unwrap();
        let job = ReadJob::start(&p);
        let t0 = std::time::Instant::now();
        let loaded = loop {
            if let Some(r) = job.done() {
                break r.expect("reads");
            }
            assert!(t0.elapsed().as_secs() < 30, "the read finishes");
            std::thread::sleep(std::time::Duration::from_millis(5));
        };
        assert_eq!(loaded.tracks.len() as u64, job.progress.load(Relaxed));
        assert!(loaded.tracks.len() > 200);
        let after = std::fs::metadata(&p).unwrap();
        assert_eq!((before.len(), before.modified().unwrap()), (after.len(), after.modified().unwrap()), "read-only");
    }

    #[test]
    fn a_missing_file_is_a_message_not_a_panic() {
        let job = ReadJob::start(&fixture("nothing.nml"));
        let t0 = std::time::Instant::now();
        let r = loop {
            if let Some(r) = job.done() {
                break r;
            }
            assert!(t0.elapsed().as_secs() < 10);
            std::thread::sleep(std::time::Duration::from_millis(5));
        };
        assert!(r.is_err());
    }

    #[test]
    fn the_report_stage_is_built_from_a_scan_that_keeps_no_tracks() {
        let p = fixture("collection-small.nml");
        let progress = AtomicU64::new(0);
        let scan = scan_file(&p, &PathMap::new(), &progress).unwrap();
        assert_eq!(scan.dry.tracks, progress.load(Relaxed));
        match Stage::report(scan, p, PathMap::new()) {
            Stage::Report { scan, .. } => assert!(scan.dry.tracks > 0 && scan.dry.text().contains("tracks")),
            _ => panic!("a report"),
        }
    }
}
