//! HV-142 item 3: the guard around OpenVINO's compiled-model cache (`stems.rs` hands the cache folder to
//! OpenVINO; this module decides whether a cache may be used).
//!
//! OpenVINO keeps a compiled blob of the model so the next separation loads it instead of compiling it
//! again (the model load 2.4 s -> 1.6 s, same stems, nothing held in memory while idle, about 210 MB of disk).
//! A cache must never be trusted blindly, so it lives in a folder named for what it was built from:
//!
//! `<root>\<key>\`   with `complete.txt` written (atomically) only after a session was created from it.
//!
//! The key covers the cache format of this module, the model file (size and time), the OpenVINO runtime
//! files (size and time of onnxruntime.dll and openvino.dll) and the processor, so a different OpenVINO
//! version, model or CPU gives a different key and the old cache is never used (its folder is removed).
//! A folder without `complete.txt` (a crash or a power cut in the middle of the first compile) is
//! cleared and built again. Two separations never build the same cache at once: a fresh `building.lock`
//! means "compile without the cache this time".

use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// Changes when this module's rules change (an old cache is then rebuilt).
const FORMAT: u32 = 1;
const MARKER: &str = "complete.txt";
const LOCK: &str = "building.lock";
/// A lock this old is from a separation that died: it is taken over.
pub const STALE_LOCK: Duration = Duration::from_secs(10 * 60);

/// What `stems.rs` does with the cache this time.
#[derive(Debug, PartialEq)]
pub enum Plan {
    /// a complete cache built from the same files and processor: use it
    Use(PathBuf),
    /// none yet (or a broken one was cleared): compile into this folder, then call `finish`
    Build(PathBuf),
    /// another separation is building it: compile without a cache this time
    Skip,
}

fn stamp(p: &Path) -> String {
    match std::fs::metadata(p) {
        Ok(m) => {
            let t = m.modified().ok().and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0);
            format!("{}:{}", m.len(), t)
        }
        Err(_) => "missing".into(),
    }
}

/// The key of the cache for this model, this OpenVINO runtime (the folder holding onnxruntime.dll and
/// openvino.dll) and this processor (`cpu`: the processor's identifier text).
pub fn key(model: &Path, runtime_dir: &Path, cpu: &str) -> String {
    let text = format!("fmt{FORMAT}|model {}|ort {}|ov {}|cpu {cpu}", stamp(model), stamp(&runtime_dir.join("onnxruntime.dll")), stamp(&runtime_dir.join("openvino.dll")));
    Sha256::digest(text.as_bytes()).iter().take(10).map(|b| format!("{b:02x}")).collect()
}

/// The processor as Windows names it (`PROCESSOR_IDENTIFIER` and `PROCESSOR_REVISION`).
pub fn cpu_text() -> String {
    format!("{} {}", std::env::var("PROCESSOR_IDENTIFIER").unwrap_or_default(), std::env::var("PROCESSOR_REVISION").unwrap_or_default())
}

/// Decide what to do with the cache under `root` for `key`. Folders of other keys are removed (they were
/// built from other files or another processor and are never used again).
pub fn plan(root: &Path, key: &str) -> Plan {
    if std::fs::create_dir_all(root).is_err() {
        return Plan::Skip;
    }
    if let Ok(rd) = std::fs::read_dir(root) {
        for e in rd.flatten() {
            if e.file_name().to_string_lossy() != key && e.path().is_dir() {
                let _ = std::fs::remove_dir_all(e.path());
            }
        }
    }
    let dir = root.join(key);
    if dir.join(MARKER).is_file() {
        return Plan::Use(dir);
    }
    // no marker: nothing in this folder can be trusted (a crash in the middle of the first compile)
    let lock = dir.join(LOCK);
    if let Ok(m) = std::fs::metadata(&lock) {
        let age = m.modified().ok().and_then(|t| t.elapsed().ok()).unwrap_or(STALE_LOCK);
        if age < STALE_LOCK {
            return Plan::Skip;
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    if std::fs::create_dir_all(&dir).is_err() {
        return Plan::Skip;
    }
    // create_new: of two separations that arrive together, one gets the lock
    match std::fs::OpenOptions::new().write(true).create_new(true).open(&lock) {
        Ok(_) => Plan::Build(dir),
        Err(_) => Plan::Skip,
    }
}

/// After the session was created from a `Build` folder: `ok` marks it complete (written under a temporary
/// name and renamed, so the marker is there whole or not at all); not `ok` clears the folder. The lock goes.
pub fn finish(dir: &Path, ok: bool) {
    if ok {
        let tmp = dir.join("complete.tmp");
        if std::fs::write(&tmp, format!("format {FORMAT}\n")).is_ok() && std::fs::rename(&tmp, dir.join(MARKER)).is_ok() {
            let _ = std::fs::remove_file(dir.join(LOCK));
            return;
        }
    }
    let _ = std::fs::remove_dir_all(dir);
}

/// The size of the cache folder in bytes (for the storage display, HV-146).
pub fn size(root: &Path) -> u64 {
    fn walk(p: &Path) -> u64 {
        std::fs::read_dir(p).map(|rd| rd.flatten().map(|e| e.metadata().map(|m| if m.is_dir() { walk(&e.path()) } else { m.len() }).unwrap_or(0)).sum()).unwrap_or(0)
    }
    walk(root)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("hv_ovcache_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }
    fn files(dir: &Path, model: &[u8], ort: &[u8], ov: &[u8]) -> (PathBuf, PathBuf) {
        let rt = dir.join("openvino");
        std::fs::create_dir_all(&rt).unwrap();
        std::fs::write(dir.join("htdemucs.onnx"), model).unwrap();
        std::fs::write(rt.join("onnxruntime.dll"), ort).unwrap();
        std::fs::write(rt.join("openvino.dll"), ov).unwrap();
        (dir.join("htdemucs.onnx"), rt)
    }

    #[test]
    fn the_key_follows_the_model_the_openvino_files_and_the_processor() {
        let d = tmp("key");
        let (m, rt) = files(&d, b"model-a", b"ort-1", b"ov-1");
        let k = key(&m, &rt, "Intel i7 rev 1");
        assert_eq!(k, key(&m, &rt, "Intel i7 rev 1"), "the same inputs give the same key");
        assert_ne!(k, key(&m, &rt, "AMD Ryzen rev 2"), "another processor");
        std::fs::write(&m, b"model-b-longer").unwrap();
        assert_ne!(k, key(&m, &rt, "Intel i7 rev 1"), "another model file");
        let (m, rt) = files(&d, b"model-a", b"ort-1", b"ov-1");
        assert_eq!(k, key(&m, &rt, "Intel i7 rev 1"));
        std::fs::write(rt.join("openvino.dll"), b"ov-2-newer").unwrap();
        assert_ne!(k, key(&m, &rt, "Intel i7 rev 1"), "another OpenVINO version");
        std::fs::write(rt.join("openvino.dll"), b"ov-1").unwrap();
        std::fs::write(rt.join("onnxruntime.dll"), b"ort-2-newer").unwrap();
        assert_ne!(k, key(&m, &rt, "Intel i7 rev 1"), "another ONNX Runtime");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_first_build_becomes_a_cache_that_is_used_and_a_mismatched_cache_is_never_used() {
        let root = tmp("plan");
        // nothing yet: build, then mark it complete (the blob OpenVINO wrote is a fake file here)
        let Plan::Build(dir) = plan(&root, "keyA") else { panic!("expected a build") };
        std::fs::write(dir.join("model.blob"), vec![7u8; 1000]).unwrap();
        assert_eq!(plan(&root, "keyA"), Plan::Skip, "while it is being built another separation compiles without it");
        finish(&dir, true);
        assert!(!dir.join(LOCK).exists() && !dir.join("complete.tmp").exists(), "no lock or temporary file is left");
        assert_eq!(plan(&root, "keyA"), Plan::Use(dir.clone()));
        assert!(size(&root) >= 1000);
        // a cache from a different OpenVINO version, model or processor has another key: it is detected, removed, rebuilt
        let Plan::Build(new_dir) = plan(&root, "keyB") else { panic!("a mismatched cache must be rebuilt") };
        assert!(!dir.exists(), "the old cache is gone");
        assert!(new_dir.ends_with("keyB") && !new_dir.join("model.blob").exists());
        // and going back does not resurrect it
        finish(&new_dir, true);
        let Plan::Build(_) = plan(&root, "keyA") else { panic!("keyA's cache was removed") };
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_crash_in_the_middle_of_the_first_compile_leaves_nothing_that_is_used() {
        let root = tmp("crash");
        let Plan::Build(dir) = plan(&root, "k") else { panic!() };
        // the compile wrote half a blob and the process died: no marker, a lock that is old
        std::fs::write(dir.join("model.blob"), b"half a blob").unwrap();
        let lock = dir.join(LOCK);
        let old = SystemTime::now() - STALE_LOCK - Duration::from_secs(5);
        std::fs::File::options().write(true).open(&lock).unwrap().set_modified(old).unwrap();
        let Plan::Build(again) = plan(&root, "k") else { panic!("a dead build is taken over and started again") };
        assert!(!again.join("model.blob").exists(), "the half blob was cleared");
        // the marker is never there without finish(): a dir with a blob and no marker is never Use
        std::fs::write(again.join("model.blob"), b"x").unwrap();
        std::fs::remove_file(again.join(LOCK)).unwrap();
        let Plan::Build(third) = plan(&root, "k") else { panic!("no marker, no use") };
        assert!(!third.join("model.blob").exists());
        // a failed session clears the folder instead of marking it
        finish(&third, false);
        assert!(!third.exists());
        let _ = std::fs::remove_dir_all(&root);
    }
}
