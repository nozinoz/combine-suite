//! Make gig copy, part 1 (V2-085): a frozen, read-only copy of one gig in a folder the user picks. The folder holds a snapshot of the library
//! (the library's own backup), every track list of the gig (`lists.json`), and a copy of each listed music file under `music`. The sources are
//! only ever read: nothing is moved, renamed or deleted, and a source whose size or time changed while it was copied fails the copy.

use crate::gigs::TrackList;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// What a copy of these lists would hold, worked out from the lists and the files on disk.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Figures {
    /// different tracks across all the lists
    pub tracks: usize,
    /// of those, the ones whose file is on disk
    pub files: usize,
    /// the summed size of those files
    pub bytes: u64,
}

/// The different music files of the lists, in list order (a track in two lists is copied once).
fn unique_paths(lists: &[TrackList]) -> Vec<&str> {
    let mut seen = HashSet::new();
    lists.iter().flat_map(|l| l.tracks.iter()).map(|t| t.path.as_str()).filter(|p| seen.insert(*p)).collect()
}

pub fn figures(lists: &[TrackList]) -> Figures {
    let paths = unique_paths(lists);
    let mut f = Figures { tracks: paths.len(), ..Default::default() };
    for p in paths {
        if let Ok(m) = std::fs::metadata(p) {
            if m.is_file() {
                f.files += 1;
                f.bytes += m.len();
            }
        }
    }
    f
}

/// "7.9 GB", "412 MB", "3 KB".
pub fn size_text(b: u64) -> String {
    let (gb, mb, kb) = (1u64 << 30, 1u64 << 20, 1u64 << 10);
    if b >= gb {
        format!("{:.1} GB", b as f64 / gb as f64)
    } else if b >= mb {
        format!("{} MB", (b + mb / 2) / mb)
    } else {
        format!("{} KB", (b + kb / 2) / kb)
    }
}

#[derive(Clone, Debug, Default)]
pub struct Report {
    pub folder: PathBuf,
    pub tracks: usize,
    pub copied: usize,
    pub bytes: u64,
    /// listed files that were not on disk (not copied)
    pub missing: Vec<String>,
}

fn json_str(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

/// A file name with nothing a file system refuses.
fn safe(name: &str) -> String {
    let s: String = name.chars().map(|c| if "<>:\"/\\|?*".contains(c) || (c as u32) < 0x20 { '_' } else { c }).collect();
    let s = s.trim().trim_end_matches('.').to_string();
    if s.is_empty() { "gig".to_string() } else { s }
}

/// Copies the gig into a new folder under `dest`. `backup` writes the library snapshot into the folder it is given and returns its path.
/// `done` counts the tracks handled so far (copied, or found missing), up to `figures(lists).tracks`. The folder is new each time (an existing one is never written into).
pub fn make(gig: &str, lists: &[TrackList], backup: &dyn Fn(&Path) -> Result<PathBuf, String>, dest: &Path, done: &AtomicU64) -> Result<Report, String> {
    let base = format!("{} gig copy", safe(gig));
    let mut folder = dest.join(&base);
    let mut n = 1;
    while folder.exists() {
        n += 1;
        folder = dest.join(format!("{base} {n}"));
    }
    std::fs::create_dir_all(folder.join("music")).map_err(|e| format!("The copy folder could not be made: {e}"))?;
    // a snapshot that fails leaves nothing behind: the folder was made just now, by this copy
    let snap = match backup(&folder.join("library")) {
        Ok(p) => p,
        Err(e) => {
            let _ = std::fs::remove_dir_all(&folder);
            return Err(e);
        }
    };

    let mut rep = Report { folder: folder.clone(), ..Default::default() };
    let mut placed: Vec<(String, Option<String>)> = Vec::new();
    for (i, p) in unique_paths(lists).into_iter().enumerate() {
        rep.tracks += 1;
        let src = Path::new(p);
        let Ok(before) = std::fs::metadata(src) else {
            rep.missing.push(p.to_string());
            placed.push((p.to_string(), None));
            done.fetch_add(1, Ordering::Relaxed);
            continue;
        };
        let name = format!("{:04} {}", i + 1, safe(&src.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default()));
        let to = folder.join("music").join(&name);
        std::fs::copy(src, &to).map_err(|e| format!("{p} could not be copied: {e}"))?;
        let after = std::fs::metadata(src).map_err(|e| e.to_string())?;
        let copy_len = std::fs::metadata(&to).map_err(|e| e.to_string())?.len();
        if copy_len != before.len() || after.len() != before.len() || after.modified().ok() != before.modified().ok() {
            return Err(format!("{p} changed while it was copied; the copy was stopped"));
        }
        rep.copied += 1;
        rep.bytes += copy_len;
        done.fetch_add(1, Ordering::Relaxed);
        placed.push((p.to_string(), Some(format!("music/{name}"))));
    }

    let mut j = format!("{{\n  \"gig\": {},\n  \"library\": {},\n  \"lists\": [\n", json_str(gig), json_str(&format!("library/{}", snap.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default())));
    for (k, l) in lists.iter().enumerate() {
        j.push_str(&format!("    {{ \"name\": {}, \"slot\": {}, \"rule\": {}, \"tracks\": [\n", json_str(&l.name), l.slot, l.rule.as_deref().map_or("null".to_string(), json_str)));
        for (m, t) in l.tracks.iter().enumerate() {
            let copy = placed.iter().find(|(p, _)| *p == t.path).and_then(|(_, c)| c.clone());
            j.push_str(&format!(
                "      {{ \"title\": {}, \"artist\": {}, \"key\": {}, \"bpm\": {}, \"source\": {}, \"copy\": {} }}{}\n",
                json_str(&t.title),
                json_str(&t.artist),
                json_str(&t.key),
                t.bpm.map_or("null".to_string(), |b| format!("{b}")),
                json_str(&t.path),
                copy.as_deref().map_or("null".to_string(), json_str),
                if m + 1 < l.tracks.len() { "," } else { "" }
            ));
        }
        j.push_str(&format!("    ] }}{}\n", if k + 1 < lists.len() { "," } else { "" }));
    }
    j.push_str("  ]\n}\n");
    std::fs::write(folder.join("lists.json"), j).map_err(|e| format!("The lists could not be written: {e}"))?;
    Ok(rep)
}

/// A copy running on its own thread: the tracks done so far of the total, and the result once it ends.
pub struct Job {
    pub gig: i64,
    pub total: u64,
    pub done: std::sync::Arc<AtomicU64>,
    rx: std::sync::mpsc::Receiver<Result<Report, String>>,
    pub result: Option<Result<Report, String>>,
    /// a copy of all the gig's track lists (not one list): only that one is the "gig laptop copy" the profile remembers
    pub whole: bool,
    /// the finished copy has been written to the gig's record
    pub recorded: bool,
}

/// Where a gig copy goes (GCP-011): the gig laptop over the home network first; the USB stick when the laptop is not reachable.
#[cfg_attr(not(test), allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    Network,
    Usb,
}

/// The destination of a copy: `network` (the gig laptop's shared folder, when one is known) if `reachable` says it can be written, else `usb` (a stick's
/// folder) if that can be; None when neither can. `reachable` is the only thing that touches the world, so a test can mock the network present or absent.
#[cfg_attr(not(test), allow(dead_code))]
pub fn pick_destination(network: Option<&Path>, usb: Option<&Path>, reachable: &dyn Fn(&Path) -> bool) -> Option<(Route, PathBuf)> {
    if let Some(n) = network.filter(|n| reachable(n)) {
        return Some((Route::Network, n.to_path_buf()));
    }
    usb.filter(|u| reachable(u)).map(|u| (Route::Usb, u.to_path_buf()))
}

impl Job {
    pub fn start(gig: i64, name: String, lists: Vec<TrackList>, h: combine_library::LibraryHandle, dest: PathBuf) -> Job {
        let done = std::sync::Arc::new(AtomicU64::new(0));
        let d2 = done.clone();
        let total = figures(&lists).tracks as u64;
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let snap = |dir: &Path| h.backup(dir).map_err(|e| format!("The library snapshot failed, so nothing was copied: {e:?}"));
            let _ = tx.send(make(&name, &lists, &snap, &dest, &d2));
        });
        Job { gig, total, done, rx, result: None, whole: false, recorded: false }
    }

    /// Test renders only (CRATE_SHOT_GIGCOPY_STATE=mid|done|partial): the board's three states of the Gig library copy card. Nothing is copied.
    pub fn sample(gig: i64, state: &str) -> Job {
        let (tx, rx) = std::sync::mpsc::channel::<Result<Report, String>>();
        let report = |copied: usize, missing: usize| Report { folder: PathBuf::from(r"D:\Gig laptop copy"), tracks: 212, copied, bytes: 8_160_000_000, missing: (0..missing).map(|i| format!("missing {i}")).collect() };
        let (done, result) = match state {
            "done" => (212, Some(Ok(report(212, 0)))),
            "partial" => (208, Some(Ok(report(208, 4)))),
            _ => (84, None),
        };
        if result.is_none() {
            // the sender stays alive so the copy reads as still running
            std::mem::forget(tx);
        }
        Job { gig, total: 212, done: std::sync::Arc::new(AtomicU64::new(done)), rx, result, whole: false, recorded: true }
    }

    /// True while the copy still runs; takes its result when it ends.
    pub fn running(&mut self) -> bool {
        if self.result.is_none() {
            if let Ok(r) = self.rx.try_recv() {
                self.result = Some(r);
            }
        }
        self.result.is_none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gigs::ListTrack;

    fn track(path: &str, n: u8) -> ListTrack {
        ListTrack { record: [n; 16], title: format!("T{n}"), artist: "A \"q\"".into(), key: "8A".into(), bpm: Some(124.0), secs: None, path: path.into() }
    }

    #[test]
    fn copies_the_listed_files_and_lists_and_leaves_the_sources_alone() {
        let root = std::env::temp_dir().join(format!("crate-gigcopy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (src, dest) = (root.join("src"), root.join("dest"));
        std::fs::create_dir_all(&src).unwrap();
        std::fs::create_dir_all(&dest).unwrap();
        let (a, b) = (src.join("a.flac"), src.join("b.mp3"));
        std::fs::write(&a, vec![1u8; 5000]).unwrap();
        std::fs::write(&b, vec![2u8; 300]).unwrap();
        let gone = src.join("gone.wav").display().to_string();
        let stamp = |p: &Path| {
            let m = std::fs::metadata(p).unwrap();
            (m.len(), m.modified().unwrap())
        };
        let (sa, sb) = (stamp(&a), stamp(&b));
        let lists = vec![
            TrackList { id: 1, rule: None, slot: 0, name: "Warm-up".into(), tracks: vec![track(&a.display().to_string(), 1), track(&b.display().to_string(), 2)] },
            // a track in two lists is copied once; a missing one is listed, not copied
            TrackList { id: 2, rule: Some("bpm:120-126".into()), slot: 1, name: "Peak".into(), tracks: vec![track(&a.display().to_string(), 1), track(&gone, 3)] },
        ];
        let f = figures(&lists);
        assert_eq!((f.tracks, f.files, f.bytes), (3, 2, 5300));
        let snap = |dir: &Path| -> Result<PathBuf, String> {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
            let p = dir.join("crate-1");
            std::fs::write(&p, b"snapshot").map_err(|e| e.to_string())?;
            Ok(p)
        };
        let done = AtomicU64::new(0);
        let r = make("Sat: club/night", &lists, &snap, &dest, &done).unwrap();
        assert_eq!((r.tracks, r.copied, r.bytes, r.missing.len()), (3, 2, 5300, 1));
        assert_eq!(done.load(Ordering::Relaxed), 3, "every listed track is counted, the missing one too");
        assert_eq!(r.folder.file_name().unwrap().to_string_lossy(), "Sat_ club_night gig copy");
        assert!(r.folder.join("library").join("crate-1").exists());
        let music: Vec<_> = std::fs::read_dir(r.folder.join("music")).unwrap().flatten().collect();
        assert_eq!(music.len(), 2);
        assert_eq!(std::fs::read(r.folder.join("music").join("0001 a.flac")).unwrap(), vec![1u8; 5000]);
        let j = std::fs::read_to_string(r.folder.join("lists.json")).unwrap();
        assert!(j.contains("\"Warm-up\"") && j.contains("\"Peak\"") && j.contains("A \\\"q\\\"") && j.contains("\"copy\": null"));
        // the sources are unchanged
        assert_eq!((stamp(&a), stamp(&b)), (sa, sb));
        assert_eq!(std::fs::read(&a).unwrap(), vec![1u8; 5000]);
        // a second copy goes in a new folder
        let r2 = make("Sat: club/night", &lists, &snap, &dest, &done).unwrap();
        assert_ne!(r.folder, r2.folder);
        // a failed snapshot copies nothing more and reports it
        let bad = |_: &Path| -> Result<PathBuf, String> { Err("no".into()) };
        assert_eq!(make("x", &lists, &bad, &dest, &done).unwrap_err(), "no");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// GCP-010: the count the card shows ("Copying X of Y") is the shared counter, which rises with each file while the copy runs and ends at the total.
    #[test]
    fn the_copy_count_rises_while_the_copy_runs_and_ends_at_the_total() {
        let root = std::env::temp_dir().join(format!("crate-gigcopy-live-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (src, dest) = (root.join("src"), root.join("dest"));
        std::fs::create_dir_all(&src).unwrap();
        std::fs::create_dir_all(&dest).unwrap();
        let tracks: Vec<ListTrack> = (0u8..80).map(|n| {
            let p = src.join(format!("t{n}.mp3"));
            std::fs::write(&p, vec![n; 20_000]).unwrap();
            track(&p.display().to_string(), n)
        }).collect();
        let lists = vec![TrackList { id: 1, rule: None, slot: 0, name: "Night".into(), tracks }];
        let done = std::sync::Arc::new(AtomicU64::new(0));
        let worker = {
            let (done, dest, lists) = (done.clone(), dest.clone(), lists.clone());
            std::thread::spawn(move || {
                let snap = |d: &Path| -> Result<PathBuf, String> {
                    std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
                    let p = d.join("crate-1");
                    std::fs::write(&p, b"s").map_err(|e| e.to_string())?;
                    Ok(p)
                };
                make("Night", &lists, &snap, &dest, &done)
            })
        };
        let mut seen = vec![0u64];
        while !worker.is_finished() {
            seen.push(done.load(Ordering::Relaxed));
        }
        let r = worker.join().unwrap().unwrap();
        seen.push(done.load(Ordering::Relaxed));
        assert!(seen.windows(2).all(|w| w[0] <= w[1]), "the count never goes back: {seen:?}");
        assert_eq!((*seen.last().unwrap(), r.copied), (80, 80), "it ends at the total");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// GCP-011: the network is tried first and the USB stick is the fallback.
    #[test]
    fn the_copy_goes_over_the_network_first_and_falls_back_to_the_usb_stick() {
        let (net, usb) = (PathBuf::from(r"\GIGLAPTOP\copies"), PathBuf::from(r"E:\Gig copies"));
        let both = |_: &Path| true;
        let no_net = |p: &Path| p != net.as_path();
        let nothing = |_: &Path| false;
        assert_eq!(pick_destination(Some(&net), Some(&usb), &both), Some((Route::Network, net.clone())), "the network is there: it is used even with a stick in");
        assert_eq!(pick_destination(Some(&net), Some(&usb), &no_net), Some((Route::Usb, usb.clone())), "the network fails: the stick");
        assert_eq!(pick_destination(None, Some(&usb), &both), Some((Route::Usb, usb.clone())), "no laptop known: the stick");
        assert_eq!(pick_destination(Some(&net), None, &no_net), None, "neither: nothing, the card says so");
        assert_eq!(pick_destination(Some(&net), Some(&usb), &nothing), None);
    }

    #[test]
    fn sizes_read_as_the_board_does() {
        assert_eq!(size_text(8_484_000_000), "7.9 GB");
        assert_eq!(size_text(412 << 20), "412 MB");
        assert_eq!(size_text(3 << 10), "3 KB");
    }

    #[test]
    fn a_job_copies_with_a_real_library_snapshot() {
        let root = std::env::temp_dir().join(format!("crate-gigjob-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let lib = crate::library::Library::open(&root.join("lib")).unwrap();
        let f = root.join("song.wav");
        std::fs::write(&f, vec![7u8; 1234]).unwrap();
        let lists = vec![TrackList { id: 1, rule: None, slot: 0, name: "L".into(), tracks: vec![track(&f.display().to_string(), 1)] }];
        let mut j = Job::start(5, "Gig".into(), lists, lib.handle.clone(), root.join("out"));
        while j.running() {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let r = j.result.take().unwrap().unwrap();
        assert_eq!((r.copied, r.bytes, j.total, j.done.load(std::sync::atomic::Ordering::Relaxed)), (1, 1234, 1, 1));
        let snap: Vec<_> = std::fs::read_dir(r.folder.join("library")).unwrap().flatten().collect();
        assert_eq!(snap.len(), 1, "the library snapshot is in the copy");
        drop(lib);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Not a test of the code: a real-data run, started by hand (`cargo test real_library_gig_copy -- --ignored`) with CRATE_REAL_LIB set to a COPY of a library
    /// folder (never the live one). The library's first 50 songs go into one gig list and are copied into a temp folder; the sources are only read.
    #[test]
    #[ignore = "manual real-data runner; requires CRATE_REAL_LIB"]
    fn real_library_gig_copy_run() {
        let Some(dir) = std::env::var_os("CRATE_REAL_LIB").map(PathBuf::from) else { return };
        let lib = crate::library::Library::open(&dir).unwrap();
        let tracks = crate::app::add_songs::real_tracks(&lib);
        assert!(!tracks.is_empty(), "the copy of the library has songs");
        let stamp = |p: &str| std::fs::metadata(p).ok().map(|m| (m.len(), m.modified().ok()));
        let before: Vec<_> = tracks.iter().map(|t| stamp(&t.path)).collect();
        let out = std::env::temp_dir().join(format!("crate-real-copy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&out);
        let lists = vec![TrackList { id: 1, rule: None, slot: 0, name: "Real songs".into(), tracks: tracks.clone() }];
        let f = figures(&lists);
        let t0 = std::time::Instant::now();
        let mut j = Job::start(1, "Real gig".into(), lists, lib.handle.clone(), out.clone());
        while j.running() {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let r = j.result.take().unwrap().unwrap();
        eprintln!("real copy took {:?}", t0.elapsed());
        eprintln!("real copy: {} tracks, {} copied, {} bytes, {} missing, figures {:?}", r.tracks, r.copied, r.bytes, r.missing.len(), (f.tracks, f.files, f.bytes));
        assert_eq!(r.copied + r.missing.len(), f.files);
        assert!(r.folder.join("lists.json").is_file() && r.folder.join("library").read_dir().unwrap().count() == 1);
        assert_eq!(before, tracks.iter().map(|t| stamp(&t.path)).collect::<Vec<_>>(), "the sources are unchanged");
        drop(lib);
        let _ = std::fs::remove_dir_all(&out);
    }
}
