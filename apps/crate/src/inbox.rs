//! The Inbox watch (V2-058 step 1), read-only: new arrivals are the audio files in the library's `Inbox` folder that came after the last import. Nothing is
//! moved, renamed, imported or deleted; the folder is only listed. (Choosing another watched folder, and accepting arrivals, are later rows.)
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// Audio files only: a partly downloaded file keeps its own extension (.part, .!ut ...) until it is whole, so it is not listed.
const EXT: [&str; 9] = ["mp3", "flac", "wav", "aif", "aiff", "m4a", "ogg", "opus", "wma"];
const MAX_DEPTH: usize = 3;
const TRIAGE_FILE: &str = "inbox-triage.txt";

#[derive(Debug, Clone, PartialEq)]
pub struct Arrival {
    pub name: String,
    pub size: u64,
    pub modified_ms: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TriageState {
    pub done: HashSet<String>,
    pub hide_from_library: bool,
}

/// Stable non-destructive identifier for an Inbox arrival.
pub fn arrival_key(a: &Arrival) -> String {
    format!("{}:{}:{}", a.name, a.size, a.modified_ms)
}

/// Reads persisted Inbox triage state (`done` keys and `hide_from_library`) from `<library_dir>/inbox-triage.txt`.
pub fn load_triage(library_dir: &Path) -> TriageState {
    let mut out = TriageState::default();
    let Ok(raw) = std::fs::read_to_string(library_dir.join(TRIAGE_FILE)) else {
        return out;
    };
    for line in raw.lines() {
        if let Some(v) = line.strip_prefix("hide_from_library\t") {
            out.hide_from_library = v.trim() == "1";
        } else if let Some(k) = line.strip_prefix("done\t") {
            let k = k.trim();
            if !k.is_empty() {
                out.done.insert(k.to_string());
            }
        }
    }
    out
}

/// Persists Inbox triage state atomically inside `<library_dir>/inbox-triage.txt` without touching audio files.
pub fn save_triage(library_dir: &Path, state: &TriageState) -> std::io::Result<()> {
    let _ = std::fs::create_dir_all(library_dir);
    let mut buf = String::new();
    buf.push_str(if state.hide_from_library {
        "hide_from_library\t1\n"
    } else {
        "hide_from_library\t0\n"
    });
    let mut keys: Vec<&str> = state.done.iter().map(String::as_str).collect();
    keys.sort_unstable();
    for k in keys {
        buf.push_str("done\t");
        buf.push_str(k);
        buf.push('\n');
    }
    let target = library_dir.join(TRIAGE_FILE);
    let tmp = library_dir.join(format!("{TRIAGE_FILE}.tmp"));
    std::fs::write(&tmp, buf)?;
    if let Err(e) = std::fs::rename(&tmp, &target) {
        let _ = std::fs::write(&target, std::fs::read(&tmp)?);
        let _ = std::fs::remove_file(&tmp);
        let _ = e;
    }
    Ok(())
}

/// Filters `arrivals` to only those not yet marked Done in `state`.
pub fn pending(arrivals: &[Arrival], state: &TriageState) -> Vec<Arrival> {
    arrivals
        .iter()
        .filter(|a| !state.done.contains(&arrival_key(a)))
        .cloned()
        .collect()
}

/// Marks the given arrivals as Done without modifying or deleting any audio files.
pub fn mark_done(state: &mut TriageState, items: &[&Arrival]) {
    for a in items {
        state.done.insert(arrival_key(a));
    }
}

/// Marks all given arrivals as Done without modifying or deleting any audio files.
pub fn mark_all_done(state: &mut TriageState, items: &[Arrival]) {
    for a in items {
        state.done.insert(arrival_key(a));
    }
}

/// Returns true when `track_path` points inside `<library_dir>/Inbox`.
pub fn is_inbox_path(library_dir: &Path, track_path: &str) -> bool {
    if track_path.trim().is_empty() {
        return false;
    }
    let inbox_dir = dir(library_dir);
    let norm = |p: &Path| {
        p.to_string_lossy()
            .replace('/', "\\")
            .trim_end_matches('\\')
            .to_ascii_lowercase()
    };
    let prefix = norm(&inbox_dir);
    let target = norm(Path::new(track_path));
    !prefix.is_empty()
        && (target == prefix
            || target
                .strip_prefix(&prefix)
                .is_some_and(|rest| rest.starts_with('\\')))
}

/// The watched folder: `Inbox` inside the library folder.
pub fn dir(library: &Path) -> PathBuf {
    library.join("Inbox")
}

fn walk(d: &Path, depth: usize, since_ms: i64, out: &mut Vec<Arrival>) {
    let Ok(rd) = std::fs::read_dir(d) else { return };
    for e in rd.flatten() {
        let p = e.path();
        let Ok(md) = e.metadata() else { continue };
        if md.is_dir() {
            if depth < MAX_DEPTH {
                walk(&p, depth + 1, since_ms, out);
            }
        } else if p.extension().and_then(|x| x.to_str()).is_some_and(|x| EXT.contains(&x.to_ascii_lowercase().as_str())) {
            let modified_ms = md.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis() as i64);
            if modified_ms > since_ms {
                out.push(Arrival { name: p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), size: md.len(), modified_ms });
            }
        }
    }
}

/// The new arrivals of `inbox` (files changed after `since_ms`; 0 = all), newest first. An Inbox that does not exist gives none.
pub fn arrivals(inbox: &Path, since_ms: i64) -> Vec<Arrival> {
    let mut v = Vec::new();
    walk(inbox, 0, since_ms, &mut v);
    v.sort_by(|a, b| b.modified_ms.cmp(&a.modified_ms).then_with(|| a.name.cmp(&b.name)));
    v
}

/// "41.2 MB" the way the Get music board writes sizes.
pub fn size_text(bytes: u64) -> String {
    format!("{:.1} MB", bytes as f64 / 1_048_576.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_audio_files_after_the_last_import_are_listed_and_nothing_is_changed() {
        let root = std::env::temp_dir().join(format!("crate-inbox-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let inbox = dir(&root);
        std::fs::create_dir_all(inbox.join("sub")).unwrap();
        for f in ["a.mp3", "B.FLAC", "sub/c.wav", "d.mp3.part", "notes.txt"] {
            std::fs::write(inbox.join(f), b"12345").unwrap();
        }
        let v = arrivals(&inbox, 0);
        let names: Vec<_> = v.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(v.len(), 3, "{names:?}");
        assert!(names.contains(&"a.mp3") && names.contains(&"B.FLAC") && names.contains(&"c.wav"));
        assert!(v.iter().all(|a| a.size == 5));
        assert!(arrivals(&inbox, i64::MAX).is_empty(), "files from before the last import are not new");
        assert!(arrivals(&root.join("nothing"), 0).is_empty(), "no Inbox folder: none");
        assert_eq!(std::fs::read_dir(&inbox).unwrap().count(), 5, "only listed, never moved: a.mp3, B.FLAC, d.mp3.part, notes.txt and sub remain");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn sizes_read_like_the_board() {
        assert_eq!(size_text(43_200_000), "41.2 MB");
    }

    #[test]
    fn triage_state_marks_done_persists_and_identifies_inbox_paths() {
        let root = std::env::temp_dir().join(format!("crate-inbox-triage-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();

        let a1 = Arrival { name: "one.flac".into(), size: 100, modified_ms: 1000 };
        let a2 = Arrival { name: "two.mp3".into(), size: 200, modified_ms: 2000 };
        let all = vec![a1.clone(), a2.clone()];

        let mut st = load_triage(&root);
        assert!(!st.hide_from_library);
        assert_eq!(pending(&all, &st).len(), 2);

        mark_done(&mut st, &[&a1]);
        st.hide_from_library = true;
        save_triage(&root, &st).unwrap();

        let loaded = load_triage(&root);
        assert!(loaded.hide_from_library);
        let rem = pending(&all, &loaded);
        assert_eq!(rem, vec![a2.clone()]);

        let mut st2 = loaded;
        mark_all_done(&mut st2, &rem);
        assert!(pending(&all, &st2).is_empty());

        let in_box = root.join("Inbox").join("sub").join("one.flac");
        let outside = root.join("Music").join("one.flac");
        assert!(is_inbox_path(&root, &in_box.to_string_lossy()));
        assert!(!is_inbox_path(&root, &outside.to_string_lossy()));

        let _ = std::fs::remove_dir_all(&root);
    }
}
