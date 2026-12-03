//! The Inbox watch (V2-058 step 1), read-only: new arrivals are the audio files in the library's `Inbox` folder that came after the last import. Nothing is
//! moved, renamed, imported or deleted; the folder is only listed. (Choosing another watched folder, and accepting arrivals, are later rows.)
use std::path::{Path, PathBuf};

/// Audio files only: a partly downloaded file keeps its own extension (.part, .!ut ...) until it is whole, so it is not listed.
const EXT: [&str; 9] = ["mp3", "flac", "wav", "aif", "aiff", "m4a", "ogg", "opus", "wma"];
const MAX_DEPTH: usize = 3;

#[derive(Debug, Clone, PartialEq)]
pub struct Arrival {
    pub name: String,
    pub size: u64,
    pub modified_ms: i64,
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
}
