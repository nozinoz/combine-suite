//! HV-087: songs dragged in from Windows Explorer.
//!
//! A dropped song is copied (never moved, renamed or changed) into `Music\Harvesta Inbox`, or into
//! the disk folder of the Browser Tree it was dropped on. A name that is taken in that folder gets
//! a number (`Name (2).mp3`), so nothing is ever overwritten. A song the collection has already
//! (the same file, or the same file name with the same length) is asked about first.
//!
//! The file work is here, in small functions the tests drive with a temporary folder; the browser
//! (ui_browser.rs, browser_logic.rs) and the question dialog (ui_dialogs.rs) call them.

use std::io;
use std::path::{Path, PathBuf};

use crate::library::{self, Entry};

/// The one flat folder (in the Music folder) dropped songs are copied into.
pub const INBOX: &str = "Harvesta Inbox";

/// What the pointer was over when the songs were dropped.
#[derive(Clone, Debug, PartialEq)]
pub enum DropOn {
    Deck(usize),
    Playlist(u64),
    /// A folder on disk (an Explorer or Music Folders item of the tree).
    Folder(PathBuf),
    Elsewhere,
}

impl DropOn {
    /// Short words for the health log (no paths).
    pub fn describe(&self) -> String {
        match self {
            DropOn::Deck(d) => format!("deck {}", crate::app::deck_name(*d)),
            DropOn::Playlist(_) => "playlist".into(),
            DropOn::Folder(_) => "disk folder".into(),
            DropOn::Elsewhere => "elsewhere".into(),
        }
    }
}

/// The Inbox inside a Music folder.
pub fn inbox(music: &Path) -> PathBuf {
    music.join(INBOX)
}

/// Where the copies go: the disk folder dropped on, otherwise the Inbox.
pub fn target_folder(on: &DropOn, inbox: &Path) -> PathBuf {
    match on {
        DropOn::Folder(p) => p.clone(),
        _ => inbox.to_path_buf(),
    }
}

/// Dropped paths: (audio files, everything else). Folders and playlist files keep the old way
/// (import in place, playlists become playlists).
pub fn split_drop(paths: Vec<PathBuf>) -> (Vec<PathBuf>, Vec<PathBuf>) {
    paths.into_iter().partition(|p| !p.is_dir() && library::is_audio(p))
}

/// The name with a number before the extension: `a.mp3`, 2 -> `a (2).mp3`.
fn numbered(name: &str, n: u32) -> String {
    if n < 2 {
        return name.to_string();
    }
    let p = Path::new(name);
    let stem = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| name.to_string());
    match p.extension() {
        Some(e) => format!("{stem} ({n}).{}", e.to_string_lossy()),
        None => format!("{stem} ({n})"),
    }
}

/// The first free name in a folder: `a.mp3`, then `a (2).mp3`, `a (3).mp3` ...
pub fn unique_name(dir: &Path, name: &str) -> PathBuf {
    let mut n = 1;
    loop {
        let p = dir.join(numbered(name, n));
        if !p.exists() {
            return p;
        }
        n += 1;
    }
}

/// The file is in this folder already (dropped from the Inbox, or from the folder dropped on).
pub fn already_in(src: &Path, dir: &Path) -> bool {
    let canon = |p: &Path| std::fs::canonicalize(p).ok();
    match (src.parent().and_then(canon), canon(dir)) {
        (Some(a), Some(b)) => a == b,
        _ => false,
    }
}

/// Rename that fails (AlreadyExists) instead of replacing a file that is there.
#[cfg(windows)]
fn rename_new(from: &Path, to: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn MoveFileExW(from: *const u16, to: *const u16, flags: u32) -> i32;
    }
    let wide = |p: &Path| p.as_os_str().encode_wide().chain(std::iter::once(0)).collect::<Vec<u16>>();
    let (f, t) = (wide(from), wide(to));
    // SAFETY: two NUL-terminated paths; no flags, so an existing target is never replaced.
    if unsafe { MoveFileExW(f.as_ptr(), t.as_ptr(), 0) } != 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
}

#[cfg(not(windows))]
fn rename_new(from: &Path, to: &Path) -> io::Result<()> {
    std::fs::hard_link(from, to)?;
    std::fs::remove_file(from)
}

/// Copy a song into a folder (made if missing) under a free name. The copy is written to a
/// temporary name first and then renamed, so a half-copied file never shows under the real
/// name; an existing file is never overwritten. The original is only read.
pub fn copy_in(src: &Path, dir: &Path) -> io::Result<PathBuf> {
    let name = src.file_name().map(|s| s.to_string_lossy().to_string()).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "no file name"))?;
    std::fs::create_dir_all(dir)?;
    let tmp = unique_name(dir, &format!("~{name}.{}.harvesta-part", std::process::id()));
    if let Err(e) = std::fs::copy(src, &tmp) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    let mut n = 1;
    while n < 100_000 {
        let dest = dir.join(numbered(&name, n));
        if !dest.exists() {
            match rename_new(&tmp, &dest) {
                Ok(()) => return Ok(dest),
                // taken in the meantime: the next number
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists || dest.exists() => {}
                Err(e) => {
                    let _ = std::fs::remove_file(&tmp);
                    return Err(e);
                }
            }
        }
        n += 1;
    }
    let _ = std::fs::remove_file(&tmp);
    Err(io::Error::other("no free file name"))
}

/// A path as one comparable string (Windows paths do not care about case or slashes).
fn path_key(p: &Path) -> String {
    p.to_string_lossy().replace('/', "\\").to_lowercase()
}

/// The collection's entry for this song, if it has one: the same file, or the same song
/// elsewhere (the same file name and the same length within 1 s). A file that is there wins over
/// a missing one.
pub fn find_duplicate(entries: &[Entry], src: &Path, seconds: Option<f64>) -> Option<usize> {
    let want = path_key(src);
    let mine = |e: &Entry| e.in_collection && e.path.is_some();
    if let Some(i) = entries.iter().position(|e| mine(e) && e.path.as_deref().map(path_key).as_deref() == Some(want.as_str())) {
        return Some(i);
    }
    let s = seconds?;
    let name = src.file_name()?.to_string_lossy().to_lowercase();
    entries
        .iter()
        .enumerate()
        .filter(|(_, e)| mine(e) && e.file_name().to_lowercase() == name && e.seconds.is_some_and(|t| (t - s).abs() <= 1.0))
        .min_by_key(|(_, e)| e.missing)
        .map(|(i, _)| i)
}

/// What to do with one dropped song.
#[derive(Clone, Debug, PartialEq)]
pub enum Choice {
    /// The collection has it (this entry ref): the user is asked.
    Ask(String),
    Copy,
    /// Use the collection's entry (ref) instead of a copy.
    Use(String),
    /// Cancelled: nothing is copied, nothing changes.
    Skip,
}

pub struct DropItem {
    pub src: PathBuf,
    pub choice: Choice,
}

/// One drop of songs, waiting for its questions or its copies.
pub struct DropBatch {
    pub on: DropOn,
    /// Folder the copies go into.
    pub dest: PathBuf,
    pub items: Vec<DropItem>,
}

impl DropBatch {
    /// The first song still waiting for an answer.
    pub fn asking(&self) -> Option<usize> {
        self.items.iter().position(|it| matches!(it.choice, Choice::Ask(_)))
    }
}

/// What happened to one dropped song.
#[derive(Clone, Debug, PartialEq)]
pub enum Done {
    Copied(PathBuf),
    /// Already in the target folder: used where it is (no second copy).
    InPlace(PathBuf),
    Used(String),
    Skipped,
    /// (file name, error)
    Failed(String, String),
}

/// The copies of a batch whose questions are answered (run on a background thread).
pub fn run_copies(dest: &Path, items: &[DropItem]) -> Vec<Done> {
    items
        .iter()
        .map(|it| match &it.choice {
            Choice::Use(r) => Done::Used(r.clone()),
            Choice::Skip | Choice::Ask(_) => Done::Skipped,
            Choice::Copy if already_in(&it.src, dest) => Done::InPlace(it.src.clone()),
            Choice::Copy => match copy_in(&it.src, dest) {
                Ok(p) => Done::Copied(p),
                Err(e) => Done::Failed(it.src.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(), e.to_string()),
            },
        })
        .collect()
}

/// The outcome in short words for the health log and the status line (folder and file names
/// only, never full paths).
pub fn outcome(dest: &Path, done: &[Done]) -> String {
    let folder = dest.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| dest.to_string_lossy().to_string());
    let count = |f: fn(&Done) -> bool| done.iter().filter(|d| f(d)).count();
    let mut parts = Vec::new();
    let copied = count(|d| matches!(d, Done::Copied(_)));
    if copied > 0 {
        parts.push(format!("copied {copied} to {folder}"));
    }
    let inplace = count(|d| matches!(d, Done::InPlace(_)));
    if inplace > 0 {
        parts.push(format!("{inplace} already in {folder}"));
    }
    let used = count(|d| matches!(d, Done::Used(_)));
    if used > 0 {
        parts.push(format!("used existing {used}"));
    }
    let skipped = count(|d| matches!(d, Done::Skipped));
    if skipped > 0 {
        parts.push(format!("cancelled {skipped}"));
    }
    for d in done {
        if let Done::Failed(n, e) = d {
            parts.push(format!("error {n}: {e}"));
        }
    }
    parts.join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("harvesta_dropin_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_taken_name_gets_the_next_number() {
        let d = temp("names");
        assert_eq!(unique_name(&d, "a.mp3"), d.join("a.mp3"));
        std::fs::write(d.join("a.mp3"), b"1").unwrap();
        assert_eq!(unique_name(&d, "a.mp3"), d.join("a (2).mp3"));
        std::fs::write(d.join("a (2).mp3"), b"2").unwrap();
        assert_eq!(unique_name(&d, "a.mp3"), d.join("a (3).mp3"));
        assert_eq!(numbered("no ext", 2), "no ext (2)");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_copy_leaves_the_original_and_never_overwrites() {
        let d = temp("copy");
        let src_dir = d.join("Downloads");
        std::fs::create_dir_all(&src_dir).unwrap();
        let src = src_dir.join("song.mp3");
        let bytes: Vec<u8> = (0..20_000u32).map(|i| (i * 7 % 251) as u8).collect();
        std::fs::write(&src, &bytes).unwrap();
        let inbox = inbox(&d.join("Music"));
        // the Inbox is made, the copy is identical, the original is unchanged and still there
        let c = copy_in(&src, &inbox).unwrap();
        assert_eq!(c, inbox.join("song.mp3"));
        assert_eq!(std::fs::read(&c).unwrap(), bytes);
        assert_eq!(std::fs::read(&src).unwrap(), bytes);
        // a file of that name in the Inbox is never overwritten
        std::fs::write(inbox.join("song (2).mp3"), b"keep me").unwrap();
        let c2 = copy_in(&src, &inbox).unwrap();
        assert_eq!(c2, inbox.join("song (3).mp3"));
        assert_eq!(std::fs::read(&c).unwrap(), bytes);
        assert_eq!(std::fs::read(inbox.join("song (2).mp3")).unwrap(), b"keep me");
        assert_eq!(std::fs::read(&c2).unwrap(), bytes);
        // no temporary files are left
        let left: Vec<String> = std::fs::read_dir(&inbox).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
        assert!(left.iter().all(|n| !n.ends_with(".harvesta-part")), "{left:?}");
        assert_eq!(left.len(), 3);
        // rename_new refuses to replace
        std::fs::write(d.join("x"), b"x").unwrap();
        assert_eq!(rename_new(&d.join("x"), &c).unwrap_err().kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(std::fs::read(&c).unwrap(), bytes);
        // copies of a batch: a song in the target folder already is used where it is
        let items = vec![DropItem { src: src.clone(), choice: Choice::Copy }, DropItem { src: c.clone(), choice: Choice::Copy }, DropItem { src: src.clone(), choice: Choice::Skip }];
        let done = run_copies(&inbox, &items);
        assert_eq!(done, vec![Done::Copied(inbox.join("song (4).mp3")), Done::InPlace(c.clone()), Done::Skipped]);
        assert_eq!(outcome(&inbox, &done), "copied 1 to Harvesta Inbox, 1 already in Harvesta Inbox, cancelled 1");
        assert_eq!(std::fs::read(&src).unwrap(), bytes);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_target_folder_is_the_inbox_unless_dropped_on_a_disk_folder() {
        let inbox = PathBuf::from(r"C:\m\Music\Harvesta Inbox");
        let disk = PathBuf::from(r"D:\Crates\House");
        assert_eq!(target_folder(&DropOn::Deck(1), &inbox), inbox);
        assert_eq!(target_folder(&DropOn::Playlist(7), &inbox), inbox);
        assert_eq!(target_folder(&DropOn::Folder(disk.clone()), &inbox), disk);
        assert_eq!(target_folder(&DropOn::Elsewhere, &inbox), inbox);
        assert!(super::inbox(Path::new(r"C:\m\Music")).ends_with(INBOX));
        assert_eq!(DropOn::Folder(disk).describe(), "disk folder");
    }

    #[test]
    fn duplicates_are_the_same_file_or_the_same_name_and_length() {
        let mk = |p: &str, secs: Option<f64>| {
            let mut e = Entry::new_file(Path::new(p));
            e.in_collection = true;
            e.seconds = secs;
            e
        };
        let entries = vec![mk(r"C:\Music\A\Song.mp3", Some(200.0)), mk(r"C:\Music\B\other.mp3", None)];
        // the same path (any case and slashes)
        assert_eq!(find_duplicate(&entries, Path::new("c:/music/a/song.mp3"), None), Some(0));
        // the same name elsewhere, length within 1 s
        assert_eq!(find_duplicate(&entries, Path::new(r"E:\Downloads\song.mp3"), Some(200.8)), Some(0));
        assert_eq!(find_duplicate(&entries, Path::new(r"E:\Downloads\Song.mp3"), Some(199.0)), Some(0));
        // a different length, or no length known: not the same song
        assert_eq!(find_duplicate(&entries, Path::new(r"E:\Downloads\Song.mp3"), Some(203.0)), None);
        assert_eq!(find_duplicate(&entries, Path::new(r"E:\Downloads\Song.mp3"), None), None);
        assert_eq!(find_duplicate(&entries, Path::new(r"E:\Downloads\other.mp3"), Some(10.0)), None);
        // an entry outside the collection does not count
        let mut out = entries.clone();
        out[0].in_collection = false;
        assert_eq!(find_duplicate(&out, Path::new(r"C:\Music\A\Song.mp3"), Some(200.0)), None);
    }

    #[test]
    fn folders_and_playlist_files_keep_the_old_way() {
        let d = temp("split");
        let song = d.join("a.mp3");
        let list = d.join("set.m3u");
        let nml = d.join("collection.nml");
        let sub = d.join("Album.mp3");
        std::fs::write(&song, b"x").unwrap();
        std::fs::write(&list, b"a.mp3").unwrap();
        std::fs::write(&nml, b"<NML/>").unwrap();
        std::fs::create_dir_all(&sub).unwrap();
        let (songs, rest) = split_drop(vec![song.clone(), list.clone(), sub.clone(), nml.clone()]);
        assert_eq!(songs, vec![song]);
        assert_eq!(rest, vec![list, sub, nml]);
        let _ = std::fs::remove_dir_all(&d);
    }
}
