//! Crash-safe file writes (HV-052): the new text goes to a temporary file next to the target,
//! is flushed to disk, then renamed over the target, so a crash or power cut leaves either the
//! old file or the new one, never half of one. Reading falls back to the last good copy.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// One writer at a time: the autosave thread and a save on closing never share a temp file.
static WRITING: Mutex<()> = Mutex::new(());

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut s = path.as_os_str().to_os_string();
    s.push(suffix);
    PathBuf::from(s)
}

/// Write `bytes` to `path` atomically (temp file + flush + rename). With `keep_backup`, the file
/// being replaced is first copied to `<path>.bak` (the copy `read_recovering` falls back to).
pub fn write_atomic(path: &Path, bytes: &[u8], keep_backup: bool) -> std::io::Result<()> {
    let _guard = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(dir) = path.parent() {
        if !dir.as_os_str().is_empty() {
            std::fs::create_dir_all(dir)?;
        }
    }
    // Same text as the file already holds: nothing to write, and the backup must not become a copy
    // of the current file (an autosave and the save on closing would otherwise leave the `.bak`
    // holding the very version that needs recovering from).
    if keep_backup && std::fs::read(path).is_ok_and(|old| old == bytes) {
        return Ok(());
    }
    let tmp = with_suffix(path, ".tmp");
    {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
    }
    if keep_backup && path.exists() {
        // copied aside and renamed, so a cut during the copy leaves the old backup whole
        let (bak, bak_tmp) = (with_suffix(path, ".bak"), with_suffix(path, ".bak.tmp"));
        if std::fs::copy(path, &bak_tmp).is_ok() && std::fs::rename(&bak_tmp, &bak).is_err() {
            let _ = std::fs::remove_file(&bak_tmp);
        }
    }
    // a virus scanner or indexer can hold the target for a moment: try a few times
    let mut last = None;
    for _ in 0..5 {
        match std::fs::rename(&tmp, path) {
            Ok(()) => return Ok(()),
            Err(e) => {
                last = Some(e);
                std::thread::sleep(std::time::Duration::from_millis(40));
            }
        }
    }
    let _ = std::fs::remove_file(&tmp);
    Err(last.unwrap())
}

/// The text of `path` if `valid` accepts it, else of the leftover temp file (a complete write
/// that never got renamed), else of the `.bak` copy. `None` when no copy is usable.
pub fn read_recovering(path: &Path, valid: impl Fn(&str) -> bool) -> Option<String> {
    read_recovering_strict(path, &valid, &valid)
}

/// Like `read_recovering`, but the leftover temp file must pass `complete`, a stricter test than
/// `valid` (for a file that ends in a trailer, one that proves the write finished): a temp file is
/// a write that may have stopped anywhere, so it is not trusted as far as the target or the
/// `.bak` copy, which were whole when they were renamed into place.
pub fn read_recovering_strict(path: &Path, valid: &dyn Fn(&str) -> bool, complete: &dyn Fn(&str) -> bool) -> Option<String> {
    for (p, ok) in [(path.to_path_buf(), valid), (with_suffix(path, ".tmp"), complete), (with_suffix(path, ".bak"), valid)] {
        if let Ok(t) = std::fs::read_to_string(&p) {
            if ok(&t) {
                return Some(t);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmpdir(n: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("harvesta_safe_write_{n}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn writes_replace_and_leave_no_temp() {
        let d = tmpdir("replace");
        let f = d.join("a.txt");
        write_atomic(&f, b"one", true).unwrap();
        write_atomic(&f, b"two", true).unwrap();
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "two");
        assert_eq!(std::fs::read_to_string(with_suffix(&f, ".bak")).unwrap(), "one");
        assert!(!with_suffix(&f, ".tmp").exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_backup_is_the_last_different_version_not_a_copy_of_the_current_one() {
        let d = tmpdir("bakrot");
        let f = d.join("a.txt");
        write_atomic(&f, b"good", true).unwrap();
        write_atomic(&f, b"mistake", true).unwrap();
        // the autosave and the save on closing write the same text again
        write_atomic(&f, b"mistake", true).unwrap();
        write_atomic(&f, b"mistake", true).unwrap();
        assert_eq!(std::fs::read_to_string(with_suffix(&f, ".bak")).unwrap(), "good");
        write_atomic(&f, b"next", true).unwrap();
        assert_eq!(std::fs::read_to_string(with_suffix(&f, ".bak")).unwrap(), "mistake");
        assert!(!with_suffix(&f, ".bak.tmp").exists() && !with_suffix(&f, ".tmp").exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn creates_missing_folder() {
        let d = tmpdir("mkdir");
        let f = d.join("sub").join("deep").join("a.txt");
        write_atomic(&f, b"x", false).unwrap();
        assert!(f.exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn crash_mid_write_keeps_the_old_file() {
        // a crash while the temp file is half written: the target is untouched
        let d = tmpdir("crash");
        let f = d.join("a.txt");
        write_atomic(&f, b"#GOOD\nfull", true).unwrap();
        std::fs::write(with_suffix(&f, ".tmp"), b"#GO").unwrap();
        let t = read_recovering(&f, |t| t.starts_with("#GOOD")).unwrap();
        assert_eq!(t, "#GOOD\nfull");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn recovers_from_a_damaged_target_via_tmp_or_bak() {
        let d = tmpdir("recover");
        let f = d.join("a.txt");
        write_atomic(&f, b"#GOOD 1", true).unwrap();
        write_atomic(&f, b"#GOOD 2", true).unwrap();
        // target damaged (empty), a complete temp file waiting: the newer data wins
        std::fs::write(&f, b"").unwrap();
        std::fs::write(with_suffix(&f, ".tmp"), b"#GOOD 3").unwrap();
        assert_eq!(read_recovering(&f, |t| t.starts_with("#GOOD")).unwrap(), "#GOOD 3");
        // no usable temp: the backup is used
        std::fs::remove_file(with_suffix(&f, ".tmp")).unwrap();
        assert_eq!(read_recovering(&f, |t| t.starts_with("#GOOD")).unwrap(), "#GOOD 1");
        // nothing usable
        std::fs::remove_file(with_suffix(&f, ".bak")).unwrap();
        assert!(read_recovering(&f, |t| t.starts_with("#GOOD")).is_none());
        let _ = std::fs::remove_dir_all(&d);
    }
}
