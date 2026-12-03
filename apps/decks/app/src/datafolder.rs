//! The app's data folder (settings, collection, playlists, Stripes, Analysis, window.txt, logs)
//! is `%APPDATA%\Harvesta` (HV-045). Versions up to v0.4.7 kept it under an older name
//! (`LEGACY_DATA_DIR`); the first start of a newer version moves it, once, before anything reads
//! it:
//!
//! - only the old folder: one rename of the folder (atomic on the same volume). If that fails
//!   (a file in use ...), the files are copied one by one, each through a temporary name and
//!   checked (size, and content for files up to `VERIFY_BYTES`). Only when every file is in the
//!   new folder are the originals removed; until then the app keeps running on the old folder,
//!   the new one holds `MOVING` and the next start goes on.
//! - both folders, with `MOVING` in the new one (a move that did not finish): the old folder is
//!   the one the app ran on, so its files replace the copies that differ.
//! - both folders, no `MOVING`: the new folder is the one in use, so only files it lacks are
//!   copied; an old file that differs from the new one is left where it is.
//!
//! The old folder is removed only once it is empty (`remove_dir`, never `remove_dir_all`), so a
//! file that cannot be copied or removed (locked or in use) stays in it, with the folder, and
//! the next start tries again. What happened goes to the health log ("data_folder") and, if
//! something is left, to the status line.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// The data folder's name in `%APPDATA%`.
pub const DATA_DIR: &str = "Harvesta";
/// The folder name of earlier versions (the only place it is named).
pub const LEGACY_DATA_DIR: &str = "BakeryDJ";
/// In the new folder while a copy has not finished.
const MOVING: &str = ".move-in-progress";
/// A file being copied in, before it is checked and takes its name.
const TMP_SUFFIX: &str = ".harvesta-move.tmp";
/// Files up to this size are compared byte for byte after the copy (larger ones by size).
const VERIFY_BYTES: u64 = 4 << 20;

static CHOSEN: OnceLock<PathBuf> = OnceLock::new();

/// The folder `%APPDATA%` (or `$HOME`) the data folder is in.
pub fn base() -> PathBuf {
    // HV-085: a separate data folder (a "fresh machine" for the first-run guide's tests and
    // cold-rig checks, without touching the user's settings)
    if let Some(d) = std::env::var_os("HARVESTA_DATA_DIR").filter(|d| !d.is_empty()) {
        return PathBuf::from(d);
    }
    // Tests never touch the real %APPDATA%\Harvesta (several test processes, from worktrees side by
    // side, would share and overwrite settings, collection and window files, and the user's own
    // data would be read by them): each test process has a folder of its own in the temp folder
    #[cfg(test)]
    {
        static TEST_BASE: OnceLock<PathBuf> = OnceLock::new();
        return TEST_BASE
            .get_or_init(|| {
                let d = std::env::temp_dir().join(format!("harvesta-test-data-{}", std::process::id()));
                let _ = std::fs::create_dir_all(&d);
                d
            })
            .clone();
    }
    #[cfg(not(test))]
    std::env::var_os("APPDATA").or_else(|| std::env::var_os("HOME")).map(PathBuf::from).unwrap_or_default()
}

pub fn new_dir(base: &Path) -> PathBuf {
    base.join(DATA_DIR)
}
pub fn legacy_dir(base: &Path) -> PathBuf {
    base.join(LEGACY_DATA_DIR)
}

/// The data folder in use: the one `move_at_start` chose, or (screenshot and soak runs, tests,
/// Setup) the new folder if it is complete, else the old one if there is one.
pub fn current() -> PathBuf {
    CHOSEN.get().cloned().unwrap_or_else(|| choose(&base()))
}

fn choose(base: &Path) -> PathBuf {
    let (new, old) = (new_dir(base), legacy_dir(base));
    let complete = new.is_dir() && !new.join(MOVING).exists();
    if !complete && old.is_dir() {
        return old;
    }
    // the Root Dir chosen in Preferences, once the move there is done (`ROOT_FILE` is written
    // only then); a folder that is not there (a drive not plugged in) falls back to the default
    match root_pointer(base) {
        Some(r) if r.is_dir() => r,
        _ => new,
    }
}

/// What the move did.
#[derive(Debug, Default)]
pub struct Outcome {
    /// The folder to run on.
    pub dir: PathBuf,
    /// For the health log (empty: there was nothing to move).
    pub log: String,
    /// For the status line, when something was left behind or the move did not finish.
    pub warn: Option<String>,
}

/// Move the old data folder at start (not for screenshot or soak runs, which run next to a copy
/// that may be using it), then to the Root Dir chosen in Preferences, and keep the folder to run
/// on for `current`.
pub fn move_at_start() -> Outcome {
    let b = base();
    let legacy = migrate(&b, |a, b| std::fs::rename(a, b));
    let rel = relocate_with(&b, &program_dirs(), &crate::library::user_music_folder(), &collection_folders, |a, b| std::fs::rename(a, b));
    let out = join(legacy, rel);
    let _ = CHOSEN.set(out.dir.clone());
    out
}

/// The folders holding a track of the collection in the folder in use (HV-050): the Root Dir chosen
/// in Preferences may have become one of them since it was chosen. Read only when a move is due.
fn collection_folders() -> Vec<PathBuf> {
    let parsed = crate::collection::read_collection_text().and_then(|t| crate::collection::parse_collection(&t));
    parsed.map(|(entries, _)| crate::library::music_folders(&entries, &crate::library::user_music_folder())).unwrap_or_default()
}

/// Both moves' outcomes in one; the folder to run on is the second's.
fn join(a: Outcome, b: Outcome) -> Outcome {
    let log = [a.log, b.log].into_iter().filter(|l| !l.is_empty()).collect::<Vec<_>>().join("; ");
    let warn = match (a.warn, b.warn) {
        (Some(x), Some(y)) => Some(format!("{x} {y}")),
        (x, y) => x.or(y),
    };
    Outcome { dir: b.dir, log, warn }
}

/// The move in `base`, with `rename` for the one-step folder rename (tests make it fail).
pub fn migrate(base: &Path, rename: impl Fn(&Path, &Path) -> io::Result<()>) -> Outcome {
    let (new, old) = (new_dir(base), legacy_dir(base));
    if !old.is_dir() {
        return Outcome { dir: choose(base), ..Default::default() };
    }
    // a copy that starts now or goes on: the old folder stays the one in use until it is done
    let opts = Opts { skip: &[], keep_old: false, old_in_use: new.join(MOVING).exists() || !new.exists() };
    move_folder(&old, &new, &rename, opts, &|| Ok(()))
}

/// How `move_folder` treats the two folders.
struct Opts<'a> {
    /// Top-level files of the old folder that stay (the Root Dir files of the default folder).
    skip: &'a [&'a str],
    /// The old folder itself stays (it is the default folder, holding the Root Dir files).
    keep_old: bool,
    /// The app runs on the old folder until the move is done, so its files replace differing
    /// copies; otherwise the new folder is in use and its files win.
    old_in_use: bool,
}

/// Move the files of `old` into `new`: one rename when `new` is not there, else file by file,
/// each copy checked. The originals go only once every file is in `new` and `switch` (which makes
/// `new` the folder in use) has succeeded.
fn move_folder(old: &Path, new: &Path, rename: &dyn Fn(&Path, &Path) -> io::Result<()>, o: Opts, switch: &dyn Fn() -> io::Result<()>) -> Outcome {
    let old_s = old.to_string_lossy().to_string();
    let new_s = new.to_string_lossy().to_string();
    let mut log = String::new();
    if !new.exists() && o.skip.is_empty() && !o.keep_old {
        match rename(old, new) {
            Ok(()) => {
                let mut log = format!("moved {old_s} to {new_s} (renamed)");
                if let Err(e) = switch() {
                    log.push_str(&format!(", the Root Dir file could not be saved ({e})"));
                }
                return Outcome { dir: new.to_path_buf(), log, warn: None };
            }
            Err(e) => log = format!("renaming {old_s} to {new_s} failed ({e}), copying file by file; "),
        }
    }
    let old_in_use = o.old_in_use;
    if old_in_use {
        if let Err(e) = std::fs::create_dir_all(new).and_then(|_| std::fs::write(new.join(MOVING), b"moving the old data folder here\n")) {
            log.push_str(&format!("could not create {new_s} ({e}); still using {old_s}"));
            return Outcome { dir: old.to_path_buf(), log, warn: Some(still_old_msg()) };
        }
    }
    let mut files = Vec::new();
    walk(old, Path::new(""), &mut files);
    files.retain(|r| r.components().count() > 1 || !o.skip.iter().any(|n| r.as_os_str() == *n));
    let (mut copied, mut same, mut kept, mut failed) = (0usize, 0usize, 0usize, Vec::new());
    let mut removable = Vec::new();
    for rel in &files {
        let (src, dst) = (old.join(rel), new.join(rel));
        let tmp = tmp_name(&dst);
        if dst.is_file() {
            let _ = std::fs::remove_file(&tmp);
            if identical(&src, &dst) {
                same += 1;
                removable.push(src);
                continue;
            }
            if !old_in_use {
                // the new folder is the one in use: its file wins, the old one stays
                kept += 1;
                continue;
            }
        }
        match copy_checked(&src, &dst) {
            Ok(()) => {
                copied += 1;
                removable.push(src);
            }
            Err(e) => failed.push(format!("{} ({e})", rel.to_string_lossy())),
        }
    }
    log.push_str(&format!("{} files: {copied} copied, {same} already there", files.len()));
    if kept > 0 {
        log.push_str(&format!(", {kept} differ from newer ones in {new_s} and stay in {old_s}"));
    }
    if !failed.is_empty() {
        log.push_str(&format!(", {} could not be copied: {}", failed.len(), failed.join("; ")));
    }
    if old_in_use && !failed.is_empty() {
        // not complete: nothing is removed, the app runs on the old folder, the next start goes on
        log.push_str(&format!("; still using {old_s}, the move goes on at the next start"));
        return Outcome { dir: old.to_path_buf(), log, warn: Some(still_old_msg()) };
    }
    if let Err(e) = switch() {
        // every file is copied but the new folder cannot be made the one in use: both stay
        log.push_str(&format!("; the Root Dir file could not be saved ({e}), still using {old_s}, the move goes on at the next start"));
        return Outcome { dir: old.to_path_buf(), log, warn: Some(still_old_msg()) };
    }
    let _ = std::fs::remove_file(new.join(MOVING));
    let mut stuck = 0usize;
    for src in &removable {
        if std::fs::remove_file(src).is_err() {
            stuck += 1;
        }
    }
    remove_empty_dirs(old);
    if stuck > 0 {
        log.push_str(&format!(", {stuck} could not be removed from {old_s}"));
    }
    log.push_str(&format!("; using {new_s}"));
    let left = stuck + kept + failed.len();
    let gone = if o.keep_old { left == 0 } else { std::fs::remove_dir(old).is_ok() || !old.exists() };
    let warn = if gone {
        if !o.keep_old {
            log.push_str(&format!(", {old_s} removed"));
        }
        None
    } else {
        log.push_str(&format!(", {old_s} kept (not empty)"));
        Some(format!(
            "Harvesta moved its data to {new_s}, but {left} file(s) stayed in the old folder {old_s}, which was kept. Nothing is lost; it tries again at the next start."
        ))
    };
    Outcome { dir: new.to_path_buf(), log, warn }
}

// ---------------------------------------------------------------- Root Dir
//
// Preferences > File Management > Root Dir chooses where the data folder lives. The choice is
// kept in the default folder (`ROOT_NEXT`) and carried out at the next start, before anything
// reads the folder, through the same move as above. Once every file is in the chosen folder,
// `ROOT_FILE` in the default folder names it (no file: the default folder is in use), and only
// then are the originals removed. The default folder keeps just these two small files.

/// In the default folder: the Root Dir in use when it is not the default (one line, its path).
pub const ROOT_FILE: &str = "root_dir.txt";
/// In the default folder: the Root Dir chosen in Preferences, moved to at the next start.
pub const ROOT_NEXT: &str = "root_dir_next.txt";

fn read_ptr(f: &Path) -> Option<PathBuf> {
    let s = std::fs::read_to_string(f).ok()?;
    let p = PathBuf::from(s.trim());
    p.is_absolute().then_some(p)
}

fn write_ptr(f: &Path, dir: &Path) -> io::Result<()> {
    crate::safe_write::write_atomic(f, format!("{}\n", dir.to_string_lossy()).as_bytes(), false)
}

/// The Root Dir that `ROOT_FILE` names, if any.
pub fn root_pointer(base: &Path) -> Option<PathBuf> {
    read_ptr(&new_dir(base).join(ROOT_FILE))
}

/// The Root Dir chosen for the next start, if any.
pub fn root_next(base: &Path) -> Option<PathBuf> {
    read_ptr(&new_dir(base).join(ROOT_NEXT))
}

/// The folders the data may never go into: Program Files (each name Windows gives it).
pub fn program_dirs() -> Vec<PathBuf> {
    ["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432"].iter().filter_map(|v| std::env::var_os(v)).map(PathBuf::from).collect()
}

/// `a` is `b` or inside it.
fn inside(a: &Path, b: &Path) -> bool {
    crate::library::inside_music_folder(a, &[b.to_path_buf()]).is_some()
}
fn same_dir(a: &Path, b: &Path) -> bool {
    inside(a, b) && inside(b, a)
}

/// A folder the data can move into: not there yet, empty, or one a move into did not finish.
/// The default folder may hold the Root Dir files.
fn usable_target(dir: &Path, default: &Path) -> bool {
    match std::fs::read_dir(dir) {
        Err(_) => !dir.exists(),
        Ok(rd) => {
            let names: Vec<_> = rd.flatten().map(|e| e.file_name()).collect();
            let is_default = same_dir(dir, default);
            names.iter().any(|n| n == MOVING) || names.iter().all(|n| is_default && (n == ROOT_FILE || n == ROOT_NEXT))
        }
    }
}

/// Check a folder picked as the Root Dir and return the folder the data goes into: the picked
/// folder itself when it is empty (or new), else a `Harvesta` folder in it. Never inside Program
/// Files or the user's Music folder (the caller also checks the collection's music folders),
/// never inside the data folder in use, nor the data folder inside it.
pub fn check_root(picked: &Path, current: &Path, default: &Path, programs: &[PathBuf], music: &Path) -> Result<PathBuf, String> {
    if !picked.is_absolute() {
        return Err(format!("{} is not a full folder path.", picked.to_string_lossy()));
    }
    if let Some(pf) = programs.iter().find(|p| !p.as_os_str().is_empty() && inside(picked, p)) {
        return Err(format!("Harvesta's data cannot go inside {}. Choose a folder outside Program Files, for example in Documents.", pf.to_string_lossy()));
    }
    crate::library::check_outside(picked, &[music.to_path_buf()])?;
    let keep = same_dir(picked, default) || same_dir(picked, current) || usable_target(picked, default);
    let target = if keep { picked.to_path_buf() } else { picked.join(DATA_DIR) };
    if same_dir(&target, current) {
        return Ok(current.to_path_buf());
    }
    if !usable_target(&target, default) {
        return Err(format!("{} already holds other files. Choose an empty folder.", target.to_string_lossy()));
    }
    if inside(&target, current) || inside(current, &target) {
        return Err(format!("{} and the data folder in use ({}) are inside each other. Choose a folder elsewhere.", target.to_string_lossy(), current.to_string_lossy()));
    }
    Ok(target)
}

/// Keep `dir` as the Root Dir for the next start (the folder in use cancels a choice). Returns
/// the folder in use after the next start.
pub fn set_root_next(base: &Path, current: &Path, dir: &Path) -> io::Result<PathBuf> {
    let next = new_dir(base).join(ROOT_NEXT);
    if same_dir(dir, current) {
        match std::fs::remove_file(&next) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => return Ok(current.to_path_buf()),
        }
    }
    write_ptr(&next, dir)?;
    Ok(dir.to_path_buf())
}

/// At start: carry out a Root Dir chosen in Preferences (`ROOT_NEXT`), from the folder in use to
/// the chosen one. The choice is checked again (Program Files, the Music folder, a folder that
/// filled up since); one that is not allowed is dropped and the folder in use stays.
pub fn relocate(base: &Path, programs: &[PathBuf], music: &Path, rename: impl Fn(&Path, &Path) -> io::Result<()>) -> Outcome {
    relocate_with(base, programs, music, &Vec::new, rename)
}

/// `relocate`, also refusing a Root Dir inside any of the `music_folders()` (the folders holding the
/// collection's tracks, asked only when a move is due).
pub fn relocate_with(base: &Path, programs: &[PathBuf], music: &Path, music_folders: &dyn Fn() -> Vec<PathBuf>, rename: impl Fn(&Path, &Path) -> io::Result<()>) -> Outcome {
    let default = new_dir(base);
    let next_file = default.join(ROOT_NEXT);
    // the folder in use: the one the Root Dir file names, even when it is not there (a drive
    // not plugged in: the app then runs on the default folder and says so)
    let from = match root_pointer(base) {
        Some(p) if !p.is_dir() && !legacy_dir(base).is_dir() => p,
        _ => choose(base),
    };
    let to = match root_next(base) {
        Some(t) if !same_dir(&t, &from) => t,
        _ => {
            let _ = std::fs::remove_file(&next_file);
            return if from.is_dir() { Outcome { dir: from, ..Default::default() } } else { gone_root(base, &from) };
        }
    };
    let (from_s, to_s) = (from.to_string_lossy().to_string(), to.to_string_lossy().to_string());
    let switch = || -> io::Result<()> {
        if same_dir(&to, &default) {
            match std::fs::remove_file(default.join(ROOT_FILE)) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
                _ => {}
            }
        } else {
            write_ptr(&default.join(ROOT_FILE), &to)?;
        }
        let _ = std::fs::remove_file(&next_file);
        Ok(())
    };
    // a rename into the chosen folder that finished just before the app stopped
    if !from.exists() && to.is_dir() && !to.join(MOVING).exists() {
        let mut log = format!("Root Dir: {from_s} is gone and {to_s} is there, using it");
        if let Err(e) = switch() {
            log.push_str(&format!(" (the Root Dir file could not be saved: {e})"));
        }
        return Outcome { dir: to, log, warn: None };
    }
    let refused = |why: String| {
        let _ = std::fs::remove_file(&next_file);
        Outcome {
            dir: from.clone(),
            log: format!("Root Dir {to_s} not used ({why}); still using {from_s}"),
            warn: Some(format!("The Root Dir {to_s} was not used: {why} Harvesta goes on with {from_s}.")),
        }
    };
    if !from.is_dir() {
        // the choice stays for a start with the folder there
        return gone_root(base, &from);
    }
    match check_root(&to, &from, &default, programs, music) {
        Ok(t) if same_dir(&t, &to) => {}
        Ok(_) => return refused("it holds other files.".into()),
        Err(e) => return refused(e),
    }
    if let Err(e) = crate::library::check_outside(&to, &music_folders()) {
        return refused(e);
    }
    let from_default = same_dir(&from, &default);
    let skip: &[&str] = if from_default { &[ROOT_FILE, ROOT_NEXT] } else { &[] };
    let opts = Opts { skip, keep_old: from_default, old_in_use: true };
    let mut out = move_folder(&from, &to, &rename, opts, &switch);
    out.log = format!("Root Dir: {}", out.log);
    out
}

/// The Root Dir in use is not there: the app runs on the default folder (nothing is moved or
/// removed) and the Root Dir file stays, so the next start with the folder back uses it again.
fn gone_root(base: &Path, root: &Path) -> Outcome {
    let (r, d) = (root.to_string_lossy(), new_dir(base));
    Outcome {
        log: format!("Root Dir {r} is not there; using {} for now", d.to_string_lossy()),
        warn: Some(format!("The Root Dir {r} is not there (a drive not plugged in?). Harvesta runs on {} for now; nothing is lost.", d.to_string_lossy())),
        dir: d,
    }
}

fn still_old_msg() -> String {
    "Harvesta could not move its data folder yet and goes on with the old one; nothing is lost, it tries again at the next start.".into()
}

/// Every file under `dir`, relative to it.
fn walk(dir: &Path, rel: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir.join(rel)) else { return };
    let mut items: Vec<_> = rd.flatten().collect();
    items.sort_by_key(|e| e.file_name());
    for e in items {
        let r = rel.join(e.file_name());
        match e.file_type() {
            Ok(t) if t.is_dir() => walk(dir, &r, out),
            Ok(_) => out.push(r),
            Err(_) => {}
        }
    }
}

fn tmp_name(dst: &Path) -> PathBuf {
    let mut s = dst.as_os_str().to_owned();
    s.push(TMP_SUFFIX);
    PathBuf::from(s)
}

/// Same size, and (up to `VERIFY_BYTES`) the same bytes.
fn identical(a: &Path, b: &Path) -> bool {
    let (Ok(ma), Ok(mb)) = (std::fs::metadata(a), std::fs::metadata(b)) else { return false };
    if ma.len() != mb.len() {
        return false;
    }
    if ma.len() > VERIFY_BYTES {
        return true;
    }
    matches!((std::fs::read(a), std::fs::read(b)), (Ok(x), Ok(y)) if x == y)
}

/// Copy `src` to `dst` through a temporary name, check it, then give it its name.
fn copy_checked(src: &Path, dst: &Path) -> io::Result<()> {
    if let Some(p) = dst.parent() {
        std::fs::create_dir_all(p)?;
    }
    let tmp = tmp_name(dst);
    let res = (|| {
        std::fs::copy(src, &tmp)?;
        // a read-only original would make the copy read-only too, and the app could not save it
        let mut perm = std::fs::metadata(&tmp)?.permissions();
        if perm.readonly() {
            #[allow(clippy::permissions_set_readonly_false)]
            perm.set_readonly(false);
            std::fs::set_permissions(&tmp, perm)?;
        }
        if !identical(src, &tmp) {
            return Err(io::Error::other("the copy differs"));
        }
        std::fs::rename(&tmp, dst)
    })();
    if res.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    res
}

/// Remove the empty folders under `dir` (not `dir` itself), deepest first.
fn remove_empty_dirs(dir: &Path) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        if e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            remove_empty_dirs(&e.path());
            let _ = std::fs::remove_dir(e.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_base(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("harvesta_datafolder_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }
    fn put(dir: &Path, rel: &str, text: &str) {
        let p = dir.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
    fn read(dir: &Path, rel: &str) -> Option<String> {
        std::fs::read_to_string(dir.join(rel)).ok()
    }
    /// A data folder as the old versions left it.
    fn old_data(base: &Path) -> PathBuf {
        let old = legacy_dir(base);
        put(&old, "settings.txt", "defaults_v=2\nbpm_range=1\n");
        put(&old, "collection.nml", "<NML/>");
        put(&old, "window.txt", "x=1");
        put(&old, "Stripes/abc.stripe", "stripe");
        put(&old, "Analysis/def.txt", "analysis");
        put(&old, "logs/health-20261107-120000.jsonl", "{}\n");
        old
    }
    fn fail_rename(_: &Path, _: &Path) -> io::Result<()> {
        Err(io::Error::other("in use"))
    }
    fn all_in_new(new: &Path) {
        assert_eq!(read(new, "settings.txt").as_deref(), Some("defaults_v=2\nbpm_range=1\n"));
        assert_eq!(read(new, "Stripes/abc.stripe").as_deref(), Some("stripe"));
        assert_eq!(read(new, "Analysis/def.txt").as_deref(), Some("analysis"));
        assert_eq!(read(new, "logs/health-20261107-120000.jsonl").as_deref(), Some("{}\n"));
        assert!(!new.join(MOVING).exists());
    }

    #[test]
    fn fresh_move_renames_the_folder() {
        let b = temp_base("fresh");
        let old = old_data(&b);
        let out = migrate(&b, |a, c| std::fs::rename(a, c));
        assert_eq!(out.dir, new_dir(&b));
        all_in_new(&new_dir(&b));
        assert!(!old.exists());
        assert!(out.warn.is_none());
        assert!(out.log.contains("renamed"), "{}", out.log);
        let _ = std::fs::remove_dir_all(&b);
    }

    #[test]
    fn rename_fails_so_it_copies_file_by_file() {
        let b = temp_base("copy");
        let old = old_data(&b);
        let out = migrate(&b, fail_rename);
        assert_eq!(out.dir, new_dir(&b));
        all_in_new(&new_dir(&b));
        assert!(!old.exists(), "the emptied old folder is removed");
        assert!(out.warn.is_none(), "{:?}", out.warn);
        assert!(out.log.contains("6 copied"), "{}", out.log);
        let _ = std::fs::remove_dir_all(&b);
    }

    #[test]
    fn an_interrupted_move_goes_on() {
        let b = temp_base("resume");
        let old = old_data(&b);
        let new = new_dir(&b);
        // the earlier start copied two files (one of them is stale now: the app ran on the old
        // folder and saved its settings again) and left a half-copied temporary file
        put(&new, MOVING, "");
        put(&new, "window.txt", "x=1");
        put(&new, "settings.txt", "older");
        put(&new, "collection.nml.harvesta-move.tmp", "<NM");
        assert_eq!(current_in(&b), old, "a move that did not finish runs on the old folder");
        let out = migrate(&b, fail_rename);
        assert_eq!(out.dir, new);
        all_in_new(&new);
        assert_eq!(read(&new, "collection.nml").as_deref(), Some("<NML/>"));
        assert!(!new.join("collection.nml.harvesta-move.tmp").exists());
        assert!(!old.exists());
        assert!(out.log.contains("1 already there"), "{}", out.log);
        let _ = std::fs::remove_dir_all(&b);
    }

    fn current_in(b: &Path) -> PathBuf {
        choose(b)
    }

    #[test]
    fn both_present_only_missing_files_move() {
        let b = temp_base("both");
        let old = old_data(&b);
        let new = new_dir(&b);
        // the new folder is in use (no marker): its newer settings must not be overwritten
        put(&new, "settings.txt", "newer");
        put(&new, "window.txt", "x=1");
        let out = migrate(&b, fail_rename);
        assert_eq!(out.dir, new);
        assert_eq!(read(&new, "settings.txt").as_deref(), Some("newer"));
        assert_eq!(read(&new, "Stripes/abc.stripe").as_deref(), Some("stripe"));
        // the differing old settings stay, so the old folder is kept
        assert_eq!(read(&old, "settings.txt").as_deref(), Some("defaults_v=2\nbpm_range=1\n"));
        assert!(!old.join("window.txt").exists(), "identical files are removed from the old folder");
        assert!(!old.join("Stripes").exists());
        assert!(out.warn.is_some());
        assert!(out.log.contains("1 differ"), "{}", out.log);
        let _ = std::fs::remove_dir_all(&b);
    }

    #[test]
    fn nothing_to_move() {
        let b = temp_base("nothing");
        let out = migrate(&b, fail_rename);
        assert_eq!(out.dir, new_dir(&b));
        assert!(out.log.is_empty() && out.warn.is_none());
        assert!(!legacy_dir(&b).exists());
        put(&new_dir(&b), "settings.txt", "s");
        let out = migrate(&b, fail_rename);
        assert_eq!(out.dir, new_dir(&b));
        assert!(out.log.is_empty());
        let _ = std::fs::remove_dir_all(&b);
    }

    #[test]
    fn a_read_only_file_moves_and_its_copy_can_be_saved() {
        let b = temp_base("readonly");
        let old = old_data(&b);
        let ro = old.join("Analysis/def.txt");
        let mut p = std::fs::metadata(&ro).unwrap().permissions();
        p.set_readonly(true);
        std::fs::set_permissions(&ro, p.clone()).unwrap();
        let out = migrate(&b, fail_rename);
        let new = new_dir(&b);
        assert_eq!(out.dir, new);
        all_in_new(&new);
        assert!(!std::fs::metadata(new.join("Analysis/def.txt")).unwrap().permissions().readonly());
        if ro.exists() {
            // where a read-only file cannot be removed it stays, with the old folder
            assert!(old.is_dir() && out.warn.is_some());
            #[allow(clippy::permissions_set_readonly_false)]
            p.set_readonly(false);
            std::fs::set_permissions(&ro, p).unwrap();
        } else {
            assert!(!old.exists() && out.warn.is_none(), "{:?}", out.warn);
        }
        let _ = std::fs::remove_dir_all(&b);
    }

    // ---- Root Dir

    /// A data folder in use at the default place.
    fn default_data(base: &Path) -> PathBuf {
        let d = new_dir(base);
        put(&d, "settings.txt", "defaults_v=2\nbpm_range=1\n");
        put(&d, "collection.nml", "<NML/>");
        put(&d, "Stripes/abc.stripe", "stripe");
        put(&d, "Analysis/def.txt", "analysis");
        put(&d, "logs/health-20261107-120000.jsonl", "{}\n");
        d
    }
    fn all_in(dir: &Path) {
        assert_eq!(read(dir, "settings.txt").as_deref(), Some("defaults_v=2\nbpm_range=1\n"));
        assert_eq!(read(dir, "collection.nml").as_deref(), Some("<NML/>"));
        assert_eq!(read(dir, "Stripes/abc.stripe").as_deref(), Some("stripe"));
        assert_eq!(read(dir, "Analysis/def.txt").as_deref(), Some("analysis"));
        assert!(!dir.join(MOVING).exists());
    }
    fn names(dir: &Path) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
        v.sort();
        v
    }
    fn no_music(b: &Path) -> PathBuf {
        b.join("Music")
    }
    fn choose_next(b: &Path, picked: &Path) -> Result<PathBuf, String> {
        let cur = choose(b);
        let t = check_root(picked, &cur, &new_dir(b), &[b.join("Program Files")], &no_music(b))?;
        set_root_next(b, &cur, &t).map_err(|e| e.to_string())
    }

    #[test]
    fn a_root_dir_that_became_a_collection_folder_since_it_was_chosen_is_not_moved_into() {
        // HV-050: chosen when it was free, then a track from it was added to the collection
        let b = temp_base("rootmusic");
        let d = default_data(&b);
        let custom = b.join("D").join("DJ data");
        assert_eq!(choose_next(&b, &custom).unwrap(), custom);
        let holding = vec![custom.join("..").join("DJ data")];
        let out = relocate_with(&b, &[], &no_music(&b), &|| holding.clone(), |a, c| std::fs::rename(a, c));
        assert_eq!(out.dir, d, "{}", out.log);
        assert!(out.warn.is_some_and(|w| w.contains("never writes into your music folders")));
        assert!(!custom.exists(), "nothing may be created in a folder holding music");
        all_in(&d);
        assert_eq!(root_next(&b), None, "the refused choice is dropped");
        let _ = std::fs::remove_dir_all(&b);
    }

    #[test]
    fn root_dir_moves_at_the_next_start_and_back() {
        let b = temp_base("root");
        let d = default_data(&b);
        let custom = b.join("D").join("DJ data");
        // chosen: nothing moves yet, the folder in use stays
        assert_eq!(choose_next(&b, &custom).unwrap(), custom);
        assert_eq!(root_next(&b), Some(custom.clone()));
        assert_eq!(choose(&b), d);
        assert!(!custom.exists());
        // the next start: every file moves, the default folder keeps only the Root Dir file
        let out = relocate(&b, &[], &no_music(&b), |a, c| std::fs::rename(a, c));
        assert_eq!(out.dir, custom, "{}", out.log);
        assert!(out.warn.is_none(), "{:?} {}", out.warn, out.log);
        all_in(&custom);
        assert_eq!(names(&d), vec![ROOT_FILE.to_string()]);
        assert_eq!(root_pointer(&b), Some(custom.clone()));
        assert_eq!(root_next(&b), None);
        assert_eq!(choose(&b), custom, "data_dir() returns the chosen folder");
        // a start with nothing chosen changes nothing
        let out = relocate(&b, &[], &no_music(&b), |a, c| std::fs::rename(a, c));
        assert_eq!(out.dir, custom);
        assert!(out.log.is_empty());
        // on to another folder: one rename
        let other = b.join("E");
        assert_eq!(choose_next(&b, &other).unwrap(), other);
        let out = relocate(&b, &[], &no_music(&b), |a, c| std::fs::rename(a, c));
        assert_eq!(out.dir, other);
        assert!(out.log.contains("renamed"), "{}", out.log);
        all_in(&other);
        assert!(!custom.exists());
        assert_eq!(choose(&b), other);
        // Default: back to %APPDATA%\Harvesta, file by file (the default folder is there)
        assert_eq!(choose_next(&b, &d).unwrap(), d);
        let out = relocate(&b, &[], &no_music(&b), fail_rename);
        assert_eq!(out.dir, d, "{}", out.log);
        assert!(out.warn.is_none(), "{:?}", out.warn);
        all_in(&d);
        assert!(!d.join(ROOT_FILE).exists() && !d.join(ROOT_NEXT).exists());
        assert!(!other.exists(), "the emptied chosen folder is removed");
        assert_eq!(choose(&b), d);
        let _ = std::fs::remove_dir_all(&b);
    }

    /// The guide's Files step "Change…" (1a): choosing a folder only records it; nothing moves until the next start.
    #[test]
    fn choosing_a_folder_in_the_guide_moves_nothing_until_the_next_start() {
        let b = temp_base("guidechange");
        let d = default_data(&b);
        put(&d, "settings.txt", "defaults_v=5
");
        let e = b.join("E");
        assert_eq!(choose_next(&b, &e).unwrap(), e);
        assert_eq!(root_next(&b), Some(e.clone()), "the choice is kept for the next start");
        assert_eq!(read(&d, "settings.txt").as_deref(), Some("defaults_v=5
"), "the data is still where it was");
        assert!(!e.exists() || std::fs::read_dir(&e).map(|r| r.count() == 0).unwrap_or(true), "nothing was copied yet");
        let _ = std::fs::remove_dir_all(&b);
    }

    #[test]
    fn root_dir_choice_is_checked() {
        let b = temp_base("rootcheck");
        let d = default_data(&b);
        let (pf, music) = (b.join("Program Files"), no_music(&b));
        let check = |p: &Path| check_root(p, &d, &d, &[pf.clone()], &music);
        assert!(check(&pf.join("Harvesta")).unwrap_err().contains("Program Files"));
        assert!(check(&music.join("Techno")).unwrap_err().contains("music"));
        assert!(check(Path::new("relative")).is_err());
        assert!(check(&d.join("sub")).unwrap_err().contains("inside each other"));
        assert_eq!(check(&d).unwrap(), d, "the folder in use: nothing to do");
        // a folder with other files: a Harvesta folder in it; refused when that is taken too
        let docs = b.join("Docs");
        put(&docs, "letter.txt", "x");
        assert_eq!(check(&docs).unwrap(), docs.join(DATA_DIR));
        put(&docs, "Harvesta/other.txt", "x");
        assert!(check(&docs).unwrap_err().contains("other files"));
        // the folder in use, picked again, cancels a choice
        let e = b.join("E");
        assert_eq!(choose_next(&b, &e).unwrap(), e);
        assert_eq!(choose_next(&b, &d).unwrap(), d);
        assert_eq!(root_next(&b), None);
        let _ = std::fs::remove_dir_all(&b);
    }

    #[test]
    fn root_dir_refused_at_start_keeps_the_folder_in_use() {
        let b = temp_base("rootrefuse");
        let d = default_data(&b);
        let pf = b.join("Program Files");
        set_root_next(&b, &d, &pf.join("Harvesta")).unwrap();
        let out = relocate(&b, &[pf.clone()], &no_music(&b), |a, c| std::fs::rename(a, c));
        assert_eq!(out.dir, d);
        assert!(out.warn.is_some() && out.log.contains("not used"), "{}", out.log);
        assert_eq!(root_next(&b), None, "the refused choice is dropped");
        all_in(&d);
        assert!(!pf.exists());
        // the chosen folder filled up since it was chosen
        let full = b.join("Full");
        set_root_next(&b, &d, &full).unwrap();
        put(&full, "x.txt", "x");
        let out = relocate(&b, &[], &no_music(&b), |a, c| std::fs::rename(a, c));
        assert_eq!(out.dir, d);
        assert!(out.warn.is_some());
        assert_eq!(read(&full, "x.txt").as_deref(), Some("x"));
        let _ = std::fs::remove_dir_all(&b);
    }

    #[test]
    fn root_dir_not_there_falls_back_to_the_default() {
        let b = temp_base("rootgone");
        let d = default_data(&b);
        put(&d, ROOT_FILE, &b.join("Unplugged").to_string_lossy());
        assert_eq!(choose(&b), d);
        let out = relocate(&b, &[], &no_music(&b), fail_rename);
        assert_eq!(out.dir, d);
        assert!(out.warn.as_deref().unwrap_or("").contains("not there"), "{:?}", out.warn);
        assert!(d.join(ROOT_FILE).exists(), "kept for when the folder is back");
        let _ = std::fs::remove_dir_all(&b);
    }

    #[test]
    fn root_dir_rename_that_finished_before_the_pointer() {
        let b = temp_base("rootrenamed");
        let d = default_data(&b);
        let (x, y) = (b.join("X"), b.join("Y"));
        // the data is in X (in use); the move to Y was renamed but the app stopped before the
        // Root Dir file named Y
        std::fs::create_dir_all(&x).unwrap();
        put(&d, ROOT_FILE, &x.to_string_lossy());
        put(&d, ROOT_NEXT, &y.to_string_lossy());
        put(&y, "settings.txt", "moved");
        std::fs::remove_dir(&x).unwrap();
        let out = relocate(&b, &[], &no_music(&b), fail_rename);
        assert_eq!(out.dir, y);
        assert_eq!(root_pointer(&b), Some(y.clone()));
        assert_eq!(choose(&b), y);
        let _ = std::fs::remove_dir_all(&b);
    }

    #[cfg(windows)]
    #[test]
    fn root_dir_locked_file_stays_until_the_next_start() {
        use std::os::windows::fs::OpenOptionsExt;
        let b = temp_base("rootlocked");
        let d = default_data(&b);
        let c = b.join("C");
        set_root_next(&b, &d, &c).unwrap();
        let lock = std::fs::OpenOptions::new().read(true).share_mode(0).open(d.join("collection.nml")).unwrap();
        let out = relocate(&b, &[], &no_music(&b), |a, c| std::fs::rename(a, c));
        // not complete: nothing removed, still on the default folder, the choice kept
        assert_eq!(out.dir, d);
        assert!(out.warn.is_some());
        assert!(d.join("settings.txt").exists() && d.join("Stripes/abc.stripe").exists());
        assert!(c.join(MOVING).exists());
        assert_eq!(root_next(&b), Some(c.clone()));
        assert_eq!(choose(&b), d);
        drop(lock);
        let out = relocate(&b, &[], &no_music(&b), |a, c| std::fs::rename(a, c));
        assert_eq!(out.dir, c, "{}", out.log);
        all_in(&c);
        assert_eq!(names(&d), vec![ROOT_FILE.to_string()]);
        let _ = std::fs::remove_dir_all(&b);
    }

    #[cfg(windows)]
    #[test]
    fn a_file_in_use_stays_with_the_old_folder() {
        use std::os::windows::fs::OpenOptionsExt;
        let b = temp_base("inuse");
        let old = old_data(&b);
        // open for reading by another program, as a log being written: it can be copied but not removed
        let held = old.join("logs/health-20261107-120000.jsonl");
        let f = std::fs::OpenOptions::new().read(true).share_mode(1).open(&held).unwrap();
        let out = migrate(&b, fail_rename);
        let new = new_dir(&b);
        // everything is in the new folder, which is used; the file in use and its folder stay
        assert_eq!(out.dir, new);
        all_in_new(&new);
        assert!(held.exists() && old.is_dir());
        assert!(!old.join("settings.txt").exists() && !old.join("Stripes").exists());
        assert!(out.warn.as_deref().unwrap_or("").contains("1 file(s) stayed"), "{:?}", out.warn);
        assert_eq!(current_in(&b), new);
        // the next start tries again; once it is free, the old folder goes
        drop(f);
        let out = migrate(&b, fail_rename);
        assert_eq!(out.dir, new);
        assert!(out.warn.is_none(), "{:?}", out.warn);
        assert!(!old.exists());
        let _ = std::fs::remove_dir_all(&b);
    }

    #[cfg(windows)]
    #[test]
    fn a_locked_file_keeps_the_app_on_the_old_folder() {
        use std::os::windows::fs::OpenOptionsExt;
        let b = temp_base("locked");
        let old = old_data(&b);
        let lock = std::fs::OpenOptions::new().read(true).share_mode(0).open(old.join("collection.nml")).unwrap();
        let out = migrate(&b, fail_rename);
        // the copy did not finish: nothing is removed, the app runs on the old folder
        assert_eq!(out.dir, old);
        assert!(out.warn.is_some());
        assert_eq!(read(&old, "settings.txt").as_deref(), Some("defaults_v=2\nbpm_range=1\n"));
        assert!(old.join("Stripes/abc.stripe").exists());
        assert!(new_dir(&b).join(MOVING).exists());
        assert_eq!(current_in(&b), old);
        drop(lock);
        // the next start finishes it
        let out = migrate(&b, fail_rename);
        assert_eq!(out.dir, new_dir(&b));
        all_in_new(&new_dir(&b));
        assert_eq!(read(&new_dir(&b), "collection.nml").as_deref(), Some("<NML/>"));
        assert!(!old.exists());
        let _ = std::fs::remove_dir_all(&b);
    }
}
