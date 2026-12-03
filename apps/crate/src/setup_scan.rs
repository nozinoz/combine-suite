//! Q-63a: what the setup guide (steps 1 to 5) knows, all of it READ ONLY: the places music lives (a quick scan of the known places, plus folders the user adds), a count of
//! what is in them, where the library may live, how the folders would look, and the plan (every file's planned place). Nothing here writes, moves, renames or deletes
//! anything; the copy is the next row (Q-64b). Audio is recognised by its extension; a file Crate cannot open is "unreadable"; a OneDrive-style placeholder (its data
//! is not on this computer) is "online-only".

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

/// The audio file types the guide looks for.
pub const AUDIO: [&str; 10] = ["mp3", "wav", "aif", "aiff", "flac", "m4a", "aac", "ogg", "opus", "wma"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    ThisPc,
    Usb,
    Network,
    Cloud,
}

impl Kind {
    /// The kind column of the board: "This PC", "USB", "Network", "Cloud".
    pub fn label(self) -> &'static str {
        match self {
            Kind::ThisPc => "This PC",
            Kind::Usb => "USB",
            Kind::Network => "Network",
            Kind::Cloud => "Cloud",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub path: PathBuf,
    pub size: u64,
    pub online_only: bool,
    pub unreadable: bool,
}

/// One place with what a scan found in it.
#[derive(Clone, Debug)]
pub struct Place {
    pub kind: Kind,
    pub path: PathBuf,
    pub files: Vec<Found>,
}

impl Place {
    pub fn tracks(&self) -> usize {
        self.files.len()
    }

    pub fn bytes(&self) -> u64 {
        self.files.iter().map(|f| f.size).sum()
    }

    pub fn online_only(&self) -> (usize, u64) {
        self.files.iter().filter(|f| f.online_only).fold((0, 0), |a, f| (a.0 + 1, a.1 + f.size))
    }

    pub fn unreadable(&self) -> usize {
        self.files.iter().filter(|f| f.unreadable).count()
    }

    /// The note column of the board, only where it is true: a USB drive, a network share, online-only files.
    pub fn note(&self) -> &'static str {
        if self.online_only().0 > 0 {
            return "Online-only: needs download";
        }
        match self.kind {
            Kind::Usb => "USB drive",
            Kind::Network => "Network share",
            _ => "",
        }
    }
}

/// Windows file attributes of a placeholder whose data is not on this computer (OFFLINE, RECALL_ON_OPEN, RECALL_ON_DATA_ACCESS).
pub fn is_online_only(attrs: u32) -> bool {
    attrs & (0x1000 | 0x40000 | 0x400000) != 0
}

#[cfg(windows)]
fn attrs_of(m: &std::fs::Metadata) -> u32 {
    use std::os::windows::fs::MetadataExt;
    m.file_attributes()
}

#[cfg(not(windows))]
fn attrs_of(_: &std::fs::Metadata) -> u32 {
    0
}

fn is_audio(p: &Path) -> bool {
    p.extension().map(|e| AUDIO.contains(&e.to_string_lossy().to_lowercase().as_str())).unwrap_or(false)
}

/// Walks `root` down to `depth` folders (the root is depth 0) and lists its audio files; only reads. Stops early when `cancel` is set. Folders it cannot open are skipped.
pub fn scan(root: &Path, depth: usize, cancel: &AtomicBool) -> Vec<Found> {
    let mut out = Vec::new();
    let mut stack = vec![(root.to_path_buf(), 0usize)];
    while let Some((dir, d)) = stack.pop() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        let mut entries: Vec<_> = rd.flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            let p = e.path();
            let Ok(m) = e.metadata() else { continue };
            if m.is_dir() {
                // folders of a DJ app's own library data are not music
                let name = e.file_name().to_string_lossy().to_lowercase();
                if d < depth && name != "_serato_" && name != "$recycle.bin" && name != "system volume information" {
                    stack.push((p, d + 1));
                }
            } else if m.is_file() && is_audio(&p) {
                let online_only = is_online_only(attrs_of(&m));
                let unreadable = !online_only && std::fs::File::open(&p).is_err();
                out.push(Found { path: p, size: m.len(), online_only, unreadable });
            }
        }
    }
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out
}

/// The format counts of the report: MP3, AIFF / WAV, FLAC (ALAC lives in .m4a, which a file name cannot tell from AAC, so it is not counted here).
pub fn formats(files: &[Found]) -> (usize, usize, usize) {
    let ext = |f: &Found| f.path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    (files.iter().filter(|f| ext(f) == "mp3").count(), files.iter().filter(|f| matches!(ext(f).as_str(), "aif" | "aiff" | "wav")).count(), files.iter().filter(|f| ext(f) == "flac").count())
}

#[cfg(windows)]
pub mod win {
    use std::os::windows::ffi::OsStrExt;

    extern "system" {
        fn GetLogicalDrives() -> u32;
        fn GetDriveTypeW(root: *const u16) -> u32;
        fn GetDiskFreeSpaceExW(dir: *const u16, free_to_caller: *mut u64, total: *mut u64, total_free: *mut u64) -> i32;
    }

    /// (root, DRIVE_ type): 2 removable, 3 fixed, 4 network.
    pub fn drives() -> Vec<(String, u32)> {
        // SAFETY: both calls only read drive information.
        let mask = unsafe { GetLogicalDrives() };
        (0..26u32)
            .filter(|i| mask & (1 << i) != 0)
            .filter_map(|i| {
                let root = format!("{}:\\", (b'A' + i as u8) as char);
                let w: Vec<u16> = std::ffi::OsStr::new(&root).encode_wide().chain(Some(0)).collect();
                let t = unsafe { GetDriveTypeW(w.as_ptr()) };
                matches!(t, 2 | 3 | 4).then_some((root, t))
            })
            .collect()
    }

    /// The free bytes on the drive that holds `path` (0 when it cannot be read).
    pub fn free_bytes(path: &str) -> u64 {
        let w: Vec<u16> = std::ffi::OsStr::new(path).encode_wide().chain(Some(0)).collect();
        let (mut a, mut b, mut c) = (0u64, 0u64, 0u64);
        if unsafe { GetDiskFreeSpaceExW(w.as_ptr(), &mut a, &mut b, &mut c) } == 0 { 0 } else { a.max(c) }
    }
}

#[cfg(not(windows))]
pub mod win {
    pub fn drives() -> Vec<(String, u32)> {
        Vec::new()
    }

    pub fn free_bytes(_: &str) -> u64 {
        0
    }
}

fn kind_of_path(p: &Path) -> Kind {
    if crate::library::is_cloud_synced(p) {
        return Kind::Cloud;
    }
    let s = p.to_string_lossy();
    if s.starts_with("\\\\") {
        return Kind::Network;
    }
    let root = s.get(..3).unwrap_or("");
    match win::drives().into_iter().find(|(r, _)| r.eq_ignore_ascii_case(root)).map(|d| d.1) {
        Some(2) => Kind::Usb,
        Some(4) => Kind::Network,
        _ => Kind::ThisPc,
    }
}

/// The places the quick scan looks at, with how deep: the user's Music, Downloads, Desktop and Documents, and the top level of every other drive. Only places that exist.
pub fn known_places() -> Vec<(Kind, PathBuf, usize)> {
    let mut out: Vec<(Kind, PathBuf, usize)> = Vec::new();
    if let Some(home) = std::env::var_os("USERPROFILE").map(PathBuf::from) {
        for f in ["Music", "Downloads", "Desktop", "Documents"] {
            let p = home.join(f);
            if p.is_dir() {
                out.push((kind_of_path(&p), p, 8));
            }
        }
    }
    let system = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into()).to_lowercase();
    for (root, t) in win::drives() {
        if root.to_lowercase().starts_with(&system) {
            continue;
        }
        let k = match t {
            2 => Kind::Usb,
            4 => Kind::Network,
            _ => Kind::ThisPc,
        };
        out.push((k, PathBuf::from(&root), 2));
    }
    out
}

/// A place from a folder the user added (or a deep scan of a whole drive).
pub fn scan_place(path: &Path, depth: usize, cancel: &AtomicBool) -> Place {
    Place { kind: kind_of_path(path), path: path.to_path_buf(), files: scan(path, depth, cancel) }
}

// ---- where the library may live --------------------------------------------------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct Loc {
    pub path: String,
    pub note: &'static str,
    /// free space on its drive, when known
    pub free: Option<u64>,
    /// refused: not chosen, shown greyed with its reason
    pub blocked: bool,
    /// shown in amber (a warning) rather than green
    pub warn: bool,
}

/// The candidates for the library's place, only the ones that exist on this computer: C:\CrateLibrary (recommended), the internal drive with the most room, a refused
/// cloud-synced place, a USB drive.
pub fn locations() -> Vec<Loc> {
    let mut out = Vec::new();
    let system = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
    let default = crate::library::DEFAULT_DIR.to_string();
    let free_of = |root: &str| Some(win::free_bytes(root)).filter(|f| *f > 0);
    out.push(Loc { path: default.clone(), note: "Recommended. On this computer, not synced by any cloud service.", free: free_of(&format!("{system}\\")), blocked: false, warn: false });
    let mut best: Option<(String, u64)> = None;
    for (root, t) in win::drives() {
        if t == 3 && !root.to_lowercase().starts_with(&system.to_lowercase()) {
            let f = win::free_bytes(&root);
            if best.as_ref().map_or(true, |b| f > b.1) {
                best = Some((root, f));
            }
        }
    }
    if let Some((root, f)) = best {
        out.push(Loc { path: format!("{root}CrateLibrary"), note: "Internal drive with the most free space. Also safe.", free: Some(f).filter(|f| *f > 0), blocked: false, warn: false });
    }
    if let Some(od) = std::env::var_os("OneDrive").map(PathBuf::from).filter(|p| p.is_dir()) {
        out.push(Loc { path: od.join("Documents").join("Music").join("CrateLibrary").display().to_string(), note: "Not allowed: OneDrive would copy the library off this computer.", free: None, blocked: true, warn: false });
    }
    if let Some((root, _)) = win::drives().into_iter().find(|(_, t)| *t == 2) {
        out.push(Loc { path: format!("{root}CrateLibrary"), note: "Not recommended: a USB drive can be unplugged.", free: Some(win::free_bytes(&root)).filter(|f| *f > 0), blocked: false, warn: true });
    }
    out
}

// ---- the folder layout and the plan ----------------------------------------------------------------------------------------------------------------------

pub const TEMPLATES: [(&str, &str); 3] = [
    ("Artist, then file (recommended)", "Music\\Artist\\Artist - Title (Mix).ext"),
    ("Artist and album", "Music\\Artist\\Album\\No - Title.ext"),
    ("Keep source folders", "Music\\<source>\\<original folders>"),
];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tags {
    pub artist: String,
    pub title: String,
    pub album: String,
    pub track_no: Option<u32>,
}

/// The tags of an audio file (read only); empty when it has none or cannot be read.
pub fn tags_of(p: &Path) -> Tags {
    use lofty::file::TaggedFileExt;
    use lofty::prelude::Accessor;
    let Ok(f) = lofty::read_from_path(p) else { return Tags::default() };
    let Some(t) = f.primary_tag().or_else(|| f.first_tag()) else { return Tags::default() };
    Tags { artist: t.artist().map(|s| s.trim().to_string()).unwrap_or_default(), title: t.title().map(|s| s.trim().to_string()).unwrap_or_default(), album: t.album().map(|s| s.trim().to_string()).unwrap_or_default(), track_no: t.track() }
}

fn clean(s: &str) -> String {
    crate::export_write::safe(s)
}

/// The name a place gives its songs under "Keep source folders": its path without the system drive, "-" for every separator, the drive letter first for any other drive.
pub fn source_name(place: &Path) -> String {
    let s = place.to_string_lossy().replace('/', "\\");
    let system = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into()).to_lowercase();
    let (drive, rest) = match s.split_once(':') {
        Some((d, r)) if d.len() == 1 => (d.to_lowercase(), r.to_string()),
        _ => (String::new(), s.clone()),
    };
    let rest = rest.trim_matches('\\').replace('\\', "-");
    if drive.is_empty() || format!("{drive}:") == system { rest } else { format!("{}-{rest}", drive.to_uppercase()) }
}

/// Where one file would go under `lib`, and the note for it ("copy"). A song with no artist or no title goes to Unsorted\<its place's folder name>.
pub fn target(lib: &Path, template: usize, place: &Path, file: &Path, tags: &Tags) -> (PathBuf, &'static str) {
    let ext = file.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let poor = tags.artist.is_empty() || tags.title.is_empty();
    if template == 2 {
        let rel = file.strip_prefix(place).ok().and_then(|r| r.parent()).map(|p| p.to_path_buf()).unwrap_or_default();
        let mut p = lib.join("Music").join(clean(&source_name(place)));
        for c in rel.components() {
            p = p.join(clean(&c.as_os_str().to_string_lossy()));
        }
        return (p.join(clean(&name)), "copy");
    }
    if poor {
        let leaf = place.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "Drive".into());
        return (lib.join("Unsorted").join(clean(&leaf)).join(clean(&name)), "copy");
    }
    let file_name = if template == 1 {
        let no = tags.track_no.map(|n| format!("{n:02} - ")).unwrap_or_default();
        format!("{no}{}{ext}", clean(&tags.title))
    } else {
        format!("{} - {}{ext}", clean(&tags.artist), clean(&tags.title))
    };
    let mut p = lib.join("Music").join(clean(&tags.artist));
    if template == 1 && !tags.album.is_empty() {
        p = p.join(clean(&tags.album));
    }
    (p.join(file_name), "copy")
}

/// The song a verified copy becomes in the library: its tags, length and bitrate read from the COPY (read only), at the copy's place; the original's path is kept as where it came from.
pub fn import_record(from: &Path, to: &Path) -> combine_library::api::ImportRecord {
    use lofty::file::{AudioFile, TaggedFileExt};
    use lofty::prelude::Accessor;
    let mut r = combine_library::api::ImportRecord { path: to.display().to_string(), original_path: from.display().to_string(), ..Default::default() };
    if let Ok(f) = lofty::read_from_path(to) {
        let p = f.properties();
        r.length_s = Some(p.duration().as_secs_f64()).filter(|d| *d > 0.0);
        r.bitrate_kbps = p.audio_bitrate().map(|b| b as i64);
        if let Some(t) = f.primary_tag().or_else(|| f.first_tag()) {
            r.title = t.title().map(|s| s.trim().to_string()).unwrap_or_default();
            r.artist = t.artist().map(|s| s.trim().to_string()).unwrap_or_default();
            r.album = t.album().map(|s| s.trim().to_string()).unwrap_or_default();
            r.genre = t.genre().map(|s| s.trim().to_string()).unwrap_or_default();
            r.track_no = t.track().map(|n| n as i64);
            r.year = t.year().map(|y| y as i64);
        }
    }
    if r.title.is_empty() {
        r.title = to.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    }
    r
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub from: PathBuf,
    /// None: not copied (unreadable)
    pub to: Option<PathBuf>,
    pub note: &'static str,
    pub size: u64,
}

/// The plan for the files of `places` (each with its own root): one row per file; a file that cannot be read is listed, not copied; two files that would land on the same
/// path get a number added so none is overwritten. `progress` is called after every file with the rows so far (read only: it only reads tags).
pub fn plan(lib: &Path, template: usize, places: &[Place], cancel: &AtomicBool, mut progress: impl FnMut(&[Row])) -> Vec<Row> {
    let mut rows: Vec<Row> = Vec::new();
    let mut taken = std::collections::HashSet::new();
    for pl in places {
        for f in &pl.files {
            if cancel.load(Ordering::Relaxed) {
                return rows;
            }
            if f.unreadable {
                rows.push(Row { from: f.path.clone(), to: None, note: "", size: f.size });
            } else {
                // an online-only file has no data here to read tags from: it is planned by its name
                let tags = if f.online_only { Tags::default() } else { tags_of(&f.path) };
                let (mut to, mut note) = target(lib, template, &pl.path, &f.path, &tags);
                if f.online_only {
                    note = "online-only, download first";
                }
                let mut n = 1;
                while !taken.insert(to.to_string_lossy().to_lowercase()) {
                    n += 1;
                    let stem = to.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                    let ext = to.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
                    to = to.with_file_name(format!("{stem} {n}{ext}"));
                }
                rows.push(Row { from: f.path.clone(), to: Some(to), note, size: f.size });
            }
            if rows.len() % 25 == 0 {
                progress(&rows);
            }
        }
    }
    progress(&rows);
    rows
}

/// The cloud service a path is in, by its folder name ("OneDrive"); None for a path in none.
pub fn cloud_name(p: &Path) -> Option<&'static str> {
    let s = p.to_string_lossy().to_lowercase();
    [("onedrive", "OneDrive"), ("dropbox", "Dropbox"), ("google drive", "Google Drive"), ("googledrive", "Google Drive"), ("icloud", "iCloud")].iter().find(|(k, _)| s.contains(k)).map(|(_, n)| *n)
}

/// "98.4 GB" style sizes (the board's).
pub fn size_text(b: u64) -> String {
    crate::gigcopy::size_text(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("crate-setup-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_scan_counts_audio_by_type_to_the_depth_given_and_changes_nothing() {
        let d = scratch("scan");
        std::fs::create_dir_all(d.join("a").join("b").join("c")).unwrap();
        std::fs::create_dir_all(d.join("_Serato_")).unwrap();
        for (f, n) in [("one.mp3", 10), ("a/two.wav", 20), ("a/b/three.flac", 30), ("a/b/c/deep.mp3", 40), ("a/notes.txt", 5), ("_Serato_/x.mp3", 7)] {
            std::fs::write(d.join(f), vec![0u8; n]).unwrap();
        }
        let before: Vec<_> = walk(&d);
        let f = scan(&d, 2, &AtomicBool::new(false));
        assert_eq!(f.iter().map(|x| x.path.file_name().unwrap().to_string_lossy().into_owned()).collect::<Vec<_>>(), ["three.flac", "two.wav", "one.mp3"], "depth 2, no notes, no _Serato_ folder");
        assert_eq!(f.iter().map(|x| x.size).sum::<u64>(), 60);
        assert_eq!(formats(&f), (1, 1, 1));
        assert_eq!(scan(&d, 8, &AtomicBool::new(false)).len(), 4);
        assert_eq!(walk(&d), before, "the scan changed nothing");
        // cancelled: nothing more is read
        assert!(scan(&d, 8, &AtomicBool::new(true)).is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }

    fn walk(d: &Path) -> Vec<(PathBuf, u64)> {
        let mut v = Vec::new();
        let mut stack = vec![d.to_path_buf()];
        while let Some(p) = stack.pop() {
            for e in std::fs::read_dir(&p).unwrap().flatten() {
                let m = e.metadata().unwrap();
                if m.is_dir() {
                    stack.push(e.path());
                } else {
                    v.push((e.path(), m.len()));
                }
            }
        }
        v.sort();
        v
    }

    #[test]
    fn placeholders_are_online_only() {
        assert!(is_online_only(0x400000) && is_online_only(0x1000) && is_online_only(0x40000 | 0x20));
        assert!(!is_online_only(0x20) && !is_online_only(0));
    }

    #[test]
    fn a_file_goes_where_the_template_says() {
        let lib = Path::new("C:\\CrateLibrary");
        let place = Path::new("C:\\Users\\you\\Music");
        let file = Path::new("C:\\Users\\you\\Music\\House\\01 x.mp3");
        let t = Tags { artist: "Art:ist".into(), title: "Tit/le (Dub)".into(), album: "Alb".into(), track_no: Some(3) };
        assert_eq!(target(lib, 0, place, file, &t), (lib.join("Music").join("Art_ist").join("Art_ist - Tit_le (Dub).mp3"), "copy"));
        assert_eq!(target(lib, 1, place, file, &t).0, lib.join("Music").join("Art_ist").join("Alb").join("03 - Tit_le (Dub).mp3"));
        assert_eq!(target(lib, 2, place, file, &t).0, lib.join("Music").join("Users-you-Music").join("House").join("01 x.mp3"));
        // no artist: Unsorted, under the place's folder name, with a note
        let poor = Tags { title: "x".into(), ..Default::default() };
        assert_eq!(target(lib, 0, place, file, &poor), (lib.join("Unsorted").join("Music").join("01 x.mp3"), "copy"));
        assert_eq!(source_name(Path::new("D:\\Music")), "D-Music");
    }

    #[test]
    fn the_plan_lists_every_file_never_overwrites_and_reads_tags_only() {
        let d = scratch("plan");
        let (src, lib) = (d.join("src"), d.join("lib"));
        std::fs::create_dir_all(&src).unwrap();
        let tiny = include_bytes!("../tests/fixtures/tiny.mp3");
        std::fs::write(src.join("a.mp3"), tiny).unwrap();
        std::fs::write(src.join("b.mp3"), tiny).unwrap();
        let found = scan(&src, 3, &AtomicBool::new(false));
        let place = Place { kind: Kind::ThisPc, path: src.clone(), files: found };
        let before = walk(&d);
        let rows = plan(&lib, 0, &[place.clone()], &AtomicBool::new(false), |_| {});
        assert_eq!(rows.len(), 2);
        // the fixtures carry no tags: both go to Unsorted, with different names, and the note is the board's "copy"
        assert!(rows.iter().all(|r| r.note == "copy"));
        let to: Vec<_> = rows.iter().map(|r| r.to.clone().unwrap()).collect();
        assert_ne!(to[0], to[1]);
        assert!(to[0].starts_with(lib.join("Unsorted")));
        assert!(!lib.exists(), "the plan made nothing");
        assert_eq!(walk(&d), before);
        // two files for one target: the second gets a number
        let mut twin = place.clone();
        twin.files = vec![place.files[0].clone(), place.files[0].clone()];
        let r2 = plan(&lib, 0, &[twin], &AtomicBool::new(false), |_| {});
        assert_ne!(r2[0].to, r2[1].to);
        // an unreadable file is listed, not copied
        let mut bad = place.clone();
        bad.files[0].unreadable = true;
        let r3 = plan(&lib, 0, &[bad], &AtomicBool::new(false), |_| {});
        assert_eq!((r3[0].to.clone(), r3[0].note), (None, ""));
        // an online-only file is planned with the board's note
        let mut cloud = place.clone();
        cloud.files[0].online_only = true;
        assert_eq!(plan(&lib, 0, &[cloud], &AtomicBool::new(false), |_| {})[0].note, "online-only, download first");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_library_may_not_live_in_a_synced_folder_and_the_default_is_offered() {
        let l = locations();
        assert_eq!(l[0].path, crate::library::DEFAULT_DIR);
        assert!(!l[0].blocked);
        assert!(l.iter().filter(|x| x.blocked).all(|x| crate::library::is_cloud_synced(Path::new(&x.path))));
    }
}

#[cfg(test)]
mod real_scan {
    /// Not a test of the code: a real-data scan by hand (`cargo test --release real_scan_of -- --ignored --nocapture`) of the folder in CRATE_REAL_SCAN; only reads.
    #[test]
    #[ignore]
    fn real_scan_of() {
        let Some(dir) = std::env::var_os("CRATE_REAL_SCAN") else { return };
        let t = std::time::Instant::now();
        let files = super::scan(std::path::Path::new(&dir), 64, &std::sync::atomic::AtomicBool::new(false));
        eprintln!("REAL SCAN: {} files, {} bytes, in {:?}", files.len(), files.iter().map(|f| f.size).sum::<u64>(), t.elapsed());
    }
}
