//! HV-262: moving Harvesta's own saved loops to another folder (Preferences > Loop Recorder > Folder).
//!
//! The order is the whole safety: (1) check the target, (2) COPY every loop folder into a `.tmp-move-<id>` folder of the target with its
//! `loop.json` written LAST, (3) VERIFY every file (size and SHA-256 against the source), (4) rename the temp folder to `<id>` (so a
//! half-copied loop never looks valid: it is a `.tmp-*` folder, which `LoopStore::open` throws away as unfinished), (5) the caller switches
//! its store and saves the new folder in the settings, (6) ONLY THEN `remove_old` deletes the source loop folders, each one only if its
//! copy verified. Nothing is deleted before the verify; a power cut at any point leaves the loops in the old folder, or in both (identical),
//! never in neither. Only loop folders (a folder holding `loop.json`) are touched, never a music file and never the old Loops root itself.
//! A second run after an interruption skips loops whose copy is already complete and identical.
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

const MANIFEST: &str = "loop.json";
const TMP_PREFIX: &str = ".tmp-move-";

/// The steps, named so a test can make one of them fail (a stand-in for a crash or a full disk at that point).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Copy,
    Verify,
    Rename,
    Remove,
}

/// What a copy pass did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Copied {
    /// the ids whose copy in the target is complete and verified (copied now, or already there and identical)
    pub verified: Vec<String>,
    /// of those, how many were already complete in the target (a resumed move)
    pub already_there: usize,
    /// folders that were not moved (a loop folder with a sub-folder, a name that is not plain): reported, left alone
    pub left_alone: Vec<String>,
}

fn sha_and_len(p: &Path) -> std::io::Result<([u8; 32], u64)> {
    let mut f = fs::File::open(p)?;
    let mut h = Sha256::new();
    let (mut buf, mut n) = (vec![0u8; 1 << 20], 0u64);
    loop {
        let k = f.read(&mut buf)?;
        if k == 0 {
            break;
        }
        h.update(&buf[..k]);
        n += k as u64;
    }
    Ok((h.finalize().into(), n))
}

/// The plain files of a loop folder (names only); None when it holds anything else (a sub-folder).
fn loop_files(dir: &Path) -> Option<Vec<String>> {
    let mut v = Vec::new();
    for e in fs::read_dir(dir).ok()?.flatten() {
        if !e.file_type().ok()?.is_file() {
            return None;
        }
        v.push(e.file_name().to_string_lossy().to_string());
    }
    v.sort();
    // the manifest goes last
    v.sort_by_key(|n| n == MANIFEST);
    Some(v)
}

/// The loop folders of `root`: (id, folder), skipping unfinished `.tmp-*` ones and anything without a `loop.json`.
pub fn loop_folders(root: &Path) -> Vec<(String, PathBuf)> {
    let mut v: Vec<(String, PathBuf)> = fs::read_dir(root)
        .map(|rd| {
            rd.flatten()
                .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
                .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
                .filter(|e| e.path().join(MANIFEST).is_file())
                .map(|e| (e.file_name().to_string_lossy().to_string(), e.path()))
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

/// True when every file of `a` is in `b` with the same size and SHA-256 (and `b` holds nothing else).
fn identical(a: &Path, b: &Path) -> bool {
    let (Some(fa), Some(fb)) = (loop_files(a), loop_files(b)) else { return false };
    fa == fb && fa.iter().all(|n| matches!((sha_and_len(&a.join(n)), sha_and_len(&b.join(n))), (Ok(x), Ok(y)) if x == y))
}

fn lower(p: &Path) -> String {
    let s = fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf()).to_string_lossy().replace('\\', "/").to_lowercase();
    s.trim_start_matches("//?/").trim_end_matches('/').to_string()
}

/// Why `to` may not take the loops, in plain words (None when it may). `music` are the user's music folders.
pub fn refusal(from: &Path, to: &Path, music: &[PathBuf], free_bytes: Option<u64>, need_bytes: u64) -> Option<String> {
    let (f, t) = (lower(from), lower(to));
    if f == t {
        return Some("That is the folder the loops are in already.".into());
    }
    if t.starts_with(&format!("{f}/")) {
        return Some("The new folder can't be inside the current loops folder.".into());
    }
    if f.starts_with(&format!("{t}/")) {
        return Some("The new folder can't contain the current loops folder.".into());
    }
    if let Some(m) = crate::recorder::inside_music(to, music) {
        return Some(format!("Loops can't go in {}: it is inside your music folder {}, which Harvesta never changes. Choose another folder.", to.display(), m.display()));
    }
    // a target that already exists must hold only loop folders (and unfinished temp folders of an earlier move), nothing else
    if let Ok(rd) = fs::read_dir(to) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            let is_loop = e.path().join(MANIFEST).is_file() && e.file_type().map(|t| t.is_dir()).unwrap_or(false);
            if !(is_loop || name.starts_with(TMP_PREFIX) || name.starts_with(".tmp-")) {
                return Some(format!("The folder {} already holds other files ({name}). Choose an empty folder.", to.display()));
            }
        }
    }
    if let Some(free) = free_bytes {
        let want = need_bytes + need_bytes / 10 + (16 << 20);
        if free < want {
            return Some(format!("There is not enough room on that drive: the loops need about {} MB.", want / (1 << 20)));
        }
    }
    None
}

/// Total size of the loop folders (for the room check and the progress).
pub fn total_bytes(root: &Path) -> u64 {
    loop_folders(root).iter().map(|(_, p)| fs::read_dir(p).map(|rd| rd.flatten().filter_map(|e| e.metadata().ok()).map(|m| m.len()).sum::<u64>()).unwrap_or(0)).sum()
}

/// Steps 2 to 4: copy, verify and rename every loop folder of `from` into `to`. Never changes `from`. `inject` can fail a named step for the
/// loop at that index (tests). `progress(done, total)` is called after each loop.
pub fn copy_loops(from: &Path, to: &Path, inject: &dyn Fn(Step, usize) -> Result<(), String>, progress: &dyn Fn(usize, usize)) -> Result<Copied, String> {
    fs::create_dir_all(to).map_err(|e| format!("The new folder can't be made: {e}"))?;
    let loops = loop_folders(from);
    let total = loops.len();
    let mut out = Copied::default();
    for (i, (id, src)) in loops.into_iter().enumerate() {
        let Some(files) = loop_files(&src) else {
            out.left_alone.push(id);
            continue;
        };
        let dst = to.join(&id);
        if dst.is_dir() {
            if identical(&src, &dst) {
                // a resumed move: this one is complete
                out.verified.push(id);
                out.already_there += 1;
                progress(i + 1, total);
                continue;
            }
            return Err(format!("The new folder already has a different loop with the id {id}; nothing was changed."));
        }
        let tmp = to.join(format!("{TMP_PREFIX}{id}"));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).map_err(|e| format!("The new folder can't be written: {e}"))?;
        let step = (|| -> Result<(), String> {
            inject(Step::Copy, i)?;
            for n in &files {
                fs::copy(src.join(n), tmp.join(n)).map_err(|e| format!("Copying {id}/{n} failed: {e}"))?;
                if n == MANIFEST {
                    // closed before the folder is renamed
                    fs::OpenOptions::new().write(true).open(tmp.join(n)).and_then(|f| f.sync_all()).map_err(|e| e.to_string())?;
                }
            }
            inject(Step::Verify, i)?;
            if !identical(&src, &tmp) {
                return Err(format!("The copy of loop {id} does not match the original; it was not kept."));
            }
            inject(Step::Rename, i)?;
            fs::rename(&tmp, &dst).map_err(|e| format!("Renaming the copy of {id} failed: {e}"))
        })();
        if let Err(e) = step {
            // the half copy goes; the original is untouched
            let _ = fs::remove_dir_all(&tmp);
            return Err(e);
        }
        out.verified.push(id);
        progress(i + 1, total);
    }
    Ok(out)
}

/// Step 6, after the caller has switched to the new folder: remove each source loop folder whose copy verified (re-checked here, byte for
/// byte, right before the delete). Returns how many were removed. Never removes `from` itself, never a folder not in `verified`.
pub fn remove_old(from: &Path, to: &Path, verified: &[String], inject: &dyn Fn(Step, usize) -> Result<(), String>) -> Result<usize, String> {
    let mut removed = 0;
    for (i, id) in verified.iter().enumerate() {
        let (src, dst) = (from.join(id), to.join(id));
        if !src.is_dir() {
            continue;
        }
        inject(Step::Remove, i)?;
        if !identical(&src, &dst) {
            return Err(format!("Loop {id} differs between the two folders now; the old one was kept."));
        }
        fs::remove_dir_all(&src).map_err(|e| format!("The old copy of {id} could not be removed: {e}"))?;
        removed += 1;
    }
    Ok(removed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::loop_store::{DEFAULT_LIMIT, LoopStore, NewLoop};
    use std::cell::Cell;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("hv262-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn make(n: usize, v: f32) -> NewLoop {
        NewLoop { samples: vec![[v, -v]; n], sample_rate: 44100, bpm: 125.0, beats: 4, source: "Main".into(), ..Default::default() }
    }

    /// A Loops folder with `n` real loops (kept through the store, so the files are the real ones).
    fn loops(name: &str, n: usize) -> (PathBuf, Vec<String>) {
        let d = tmp(name).join("Loops");
        let s = LoopStore::open(&d, DEFAULT_LIMIT).unwrap();
        let ids = (0..n)
            .map(|i| {
                std::thread::sleep(std::time::Duration::from_millis(3));
                s.keep(&make(2000 + i * 100, 0.1 + i as f32 * 0.01)).unwrap()
            })
            .collect();
        (d, ids)
    }

    const OK: fn(Step, usize) -> Result<(), String> = |_, _| Ok(());
    fn nothing(_: usize, _: usize) {}

    fn bytes(d: &Path) -> Vec<(String, Vec<u8>)> {
        let mut v: Vec<(String, Vec<u8>)> = Vec::new();
        for (id, p) in loop_folders(d) {
            for e in fs::read_dir(&p).unwrap().flatten() {
                v.push((format!("{id}/{}", e.file_name().to_string_lossy()), fs::read(e.path()).unwrap()));
            }
        }
        v.sort();
        v
    }

    #[test]
    fn a_move_copies_verifies_switches_then_removes_and_the_new_folder_lists_the_same_loops() {
        let (from, ids) = loops("full", 4);
        let to = from.parent().unwrap().join("NewLoops");
        let before = bytes(&from);
        let c = copy_loops(&from, &to, &OK, &nothing).unwrap();
        assert_eq!((c.verified.len(), c.already_there, c.left_alone.len()), (4, 0, 0));
        assert_eq!(bytes(&to), before, "byte for byte");
        assert_eq!(bytes(&from), before, "the originals are untouched until the switch");
        // the new folder opens as a loop store and lists the same ids
        let s = LoopStore::open(&to, DEFAULT_LIMIT).unwrap();
        let mut listed: Vec<String> = s.list().into_iter().map(|i| i.id).collect();
        listed.sort();
        let mut want = ids.clone();
        want.sort();
        assert_eq!(listed, want);
        assert_eq!(remove_old(&from, &to, &c.verified, &OK).unwrap(), 4);
        assert!(loop_folders(&from).is_empty() && from.is_dir(), "the old loops are gone, the old Loops folder itself stays");
        assert_eq!(bytes(&to), before);
        let _ = fs::remove_dir_all(from.parent().unwrap());
    }

    /// A failure at any step of any loop leaves every original in place and no half loop looking valid; a retry completes.
    #[test]
    fn a_failing_step_leaves_the_originals_whole_nothing_half_valid_and_a_retry_finishes() {
        for step in [Step::Copy, Step::Verify, Step::Rename] {
            for at in [0usize, 2] {
                let (from, ids) = loops(&format!("fail-{step:?}-{at}"), 3);
                let to = from.parent().unwrap().join("NewLoops");
                let before = bytes(&from);
                let fail = move |s: Step, i: usize| if s == step && i == at { Err("disk full (test)".to_string()) } else { Ok(()) };
                let r = copy_loops(&from, &to, &fail, &nothing);
                assert!(r.is_err(), "{step:?} at {at} fails the move");
                assert_eq!(bytes(&from), before, "the originals are intact after a failure at {step:?}/{at}");
                // nothing half-copied is a loop: the new folder lists only complete ones (those before the failure)
                let listed = LoopStore::open(&to, DEFAULT_LIMIT).unwrap().list();
                assert_eq!(listed.len(), at, "only the loops completed before the failure are in the new folder");
                assert!(listed.iter().all(|i| i.error.is_none()));
                assert!(fs::read_dir(&to).unwrap().flatten().all(|e| !e.file_name().to_string_lossy().starts_with(TMP_PREFIX)), "no temp folder left behind");
                // a retry resumes: the finished ones are skipped as identical, the rest are copied
                let c = copy_loops(&from, &to, &OK, &nothing).unwrap();
                assert_eq!((c.verified.len(), c.already_there), (3, at));
                assert_eq!(bytes(&to), before);
                assert_eq!(ids.len(), 3);
                let _ = fs::remove_dir_all(from.parent().unwrap());
            }
        }
    }

    #[test]
    fn a_corrupted_copy_is_never_trusted_and_the_original_is_never_removed_for_it() {
        let (from, _) = loops("corrupt", 2);
        let to = from.parent().unwrap().join("NewLoops");
        let c = copy_loops(&from, &to, &OK, &nothing).unwrap();
        // a byte flips in one copy after the move: the removal re-checks and keeps that original
        let bad = &c.verified[0];
        let wav = to.join(bad).join("loop.wav");
        let mut b = fs::read(&wav).unwrap();
        let k = b.len() / 2;
        b[k] ^= 0xFF;
        fs::write(&wav, b).unwrap();
        let r = remove_old(&from, &to, &c.verified, &OK);
        assert!(r.is_err(), "the differing loop stops the removal");
        assert!(from.join(bad).is_dir(), "its original stays");
        let _ = fs::remove_dir_all(from.parent().unwrap());
    }

    #[test]
    fn a_failure_while_removing_keeps_the_rest_in_both_places_never_in_neither() {
        let (from, _) = loops("rmfail", 3);
        let to = from.parent().unwrap().join("NewLoops");
        let c = copy_loops(&from, &to, &OK, &nothing).unwrap();
        let before = bytes(&to);
        let fail = |s: Step, i: usize| if s == Step::Remove && i == 1 { Err("power cut (test)".to_string()) } else { Ok(()) };
        assert!(remove_old(&from, &to, &c.verified, &fail).is_err());
        assert_eq!(loop_folders(&from).len(), 2, "one removed, two still in the old folder");
        assert_eq!(bytes(&to), before, "all three are in the new folder");
        let _ = fs::remove_dir_all(from.parent().unwrap());
    }

    #[test]
    fn a_target_inside_a_music_folder_inside_the_source_or_with_foreign_files_is_refused() {
        let (from, _) = loops("refuse", 1);
        let base = from.parent().unwrap().to_path_buf();
        let music = vec![base.join("Music")];
        assert!(refusal(&from, &base.join("Music").join("Loops"), &music, None, 0).unwrap().contains("music folder"));
        assert!(refusal(&from, &from.join("sub"), &music, None, 0).unwrap().contains("inside the current loops folder"));
        assert!(refusal(&from, &base, &music, None, 0).unwrap().contains("contain the current loops folder"));
        assert!(refusal(&from, &from, &music, None, 0).is_some());
        let foreign = base.join("Docs");
        fs::create_dir_all(&foreign).unwrap();
        fs::write(foreign.join("tax.xlsx"), b"x").unwrap();
        assert!(refusal(&from, &foreign, &music, None, 0).unwrap().contains("other files"));
        assert!(refusal(&from, &base.join("Empty"), &music, Some(1 << 40), 100).is_none(), "a new folder with room is fine");
        assert!(refusal(&from, &base.join("Empty"), &music, Some(1000), 1 << 30).unwrap().contains("not enough room"));
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn a_different_loop_with_the_same_id_in_the_target_stops_the_move_untouched() {
        let (from, ids) = loops("clash", 2);
        let to = from.parent().unwrap().join("NewLoops");
        fs::create_dir_all(to.join(&ids[0])).unwrap();
        fs::write(to.join(&ids[0]).join("loop.json"), b"{}").unwrap();
        let before = bytes(&from);
        assert!(copy_loops(&from, &to, &OK, &nothing).is_err());
        assert_eq!(bytes(&from), before);
        let _ = fs::remove_dir_all(from.parent().unwrap());
    }

    #[test]
    fn progress_counts_each_loop_and_a_folder_with_a_sub_folder_is_left_alone() {
        let (from, ids) = loops("prog", 3);
        fs::create_dir_all(from.join(&ids[1]).join("nested")).unwrap();
        let to = from.parent().unwrap().join("NewLoops");
        let seen = Cell::new(0usize);
        let c = copy_loops(&from, &to, &OK, &|d, t| {
            assert_eq!(t, 3);
            seen.set(d);
        })
        .unwrap();
        assert_eq!((c.verified.len(), c.left_alone.len()), (2, 1));
        assert!(seen.get() >= 2);
        // the odd one is not removed from the source
        remove_old(&from, &to, &c.verified, &OK).unwrap();
        assert!(from.join(&ids[1]).is_dir());
        let _ = fs::remove_dir_all(from.parent().unwrap());
    }
}
