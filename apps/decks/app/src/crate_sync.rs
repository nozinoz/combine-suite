//! Shared Library Sync Consumer (`combine_api::crate_sync`) & Play-History Mirror for DECKS <-> Combine Crate.
//!
//! Reads `<library_dir>/sync/crate-deltas.jsonl` off the audio thread, updates DECKS's
//! in-memory `Entry` list (strictly read-only on audio files), writes `CrateSyncAck`
//! JSON lines to `<library_dir>/sync/decks-acks.jsonl`, and mirrors `history_*.m3u`
//! into `<library_dir>/History/`.

use std::collections::HashSet;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use combine_api::crate_sync::CrateSyncAck;

fn norm_path(p: &str) -> String {
    p.replace('\\', "/").to_ascii_lowercase()
}

pub fn library_dir() -> PathBuf {
    if let Some(p) = std::env::var_os("CRATE_LIBRARY_DIR") {
        let pb = PathBuf::from(p);
        if !pb.as_os_str().is_empty() {
            return pb;
        }
    }
    PathBuf::from(r"C:\CrateLibrary")
}

pub fn sync_dir_from(library_dir: &Path) -> PathBuf {
    library_dir.join("sync")
}

/// Parse Camelot (`1A`..`12B`), OpenKey (`1m`..`12d`), or numeric `0..23` into DECKS key index.
pub fn parse_key_index(k: &str) -> Option<u8> {
    let s = k.trim();
    if let Ok(n) = s.parse::<u8>() {
        return (n < 24).then_some(n);
    }
    let upper = s.to_ascii_uppercase();
    if let Some(num_str) = upper.strip_suffix('A').or_else(|| upper.strip_suffix('M')) {
        let n: u8 = num_str.parse().ok()?;
        if (1..=12).contains(&n) {
            return Some((n - 1) * 2);
        }
    }
    if let Some(num_str) = upper.strip_suffix('B').or_else(|| upper.strip_suffix('D')) {
        let n: u8 = num_str.parse().ok()?;
        if (1..=12).contains(&n) {
            return Some((n - 1) * 2 + 1);
        }
    }
    None
}

fn json_str(line: &str, key: &str) -> Option<String> {
    let pat = format!("\"{key}\":\"");
    let start = line.find(&pat)? + pat.len();
    let rest = &line[start..];
    let mut out = String::new();
    let mut esc = false;
    for ch in rest.chars() {
        if esc {
            match ch {
                '\\' => out.push('\\'),
                '"' => out.push('"'),
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                other => out.push(other),
            }
            esc = false;
        } else if ch == '\\' {
            esc = true;
        } else if ch == '"' {
            return Some(out);
        } else {
            out.push(ch);
        }
    }
    None
}

fn json_u64(line: &str, key: &str) -> Option<u64> {
    let pat = format!("\"{key}\":");
    let start = line.find(&pat)? + pat.len();
    let rest = line[start..].trim_start();
    let end = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
    rest[..end].parse::<u64>().ok()
}

fn json_f64(line: &str, key: &str) -> Option<f64> {
    let pat = format!("\"{key}\":");
    let start = line.find(&pat)? + pat.len();
    let rest = line[start..].trim_start();
    let end = rest
        .find(|c: char| !c.is_ascii_digit() && c != '.' && c != '-')
        .unwrap_or(rest.len());
    rest[..end].parse::<f64>().ok()
}

/// Poll `<library_dir>/sync/crate-deltas.jsonl`, apply any un-acked deltas to `entries`,
/// and append `CrateSyncAck` lines to `<library_dir>/sync/decks-acks.jsonl`.
pub fn poll_deltas(library_dir: &Path, entries: &mut [crate::library::Entry]) -> usize {
    let dir = sync_dir_from(library_dir);
    let deltas_path = dir.join("crate-deltas.jsonl");
    let acks_path = dir.join("decks-acks.jsonl");

    let Ok(raw) = fs::read_to_string(&deltas_path) else {
        return 0;
    };

    let mut acked = HashSet::new();
    if let Ok(ack_raw) = fs::read_to_string(&acks_path) {
        for line in ack_raw.lines() {
            if let Some(seq) = json_u64(line, "acked_seq") {
                acked.insert(seq);
            }
        }
    }

    let mut applied = 0usize;
    let mut new_acks = Vec::new();

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Some(seq) = json_u64(trimmed, "seq") else {
            continue;
        };
        let Some(audio_path) = json_str(trimmed, "audio_path") else {
            continue;
        };
        if acked.contains(&seq) {
            continue;
        }

        let target = norm_path(&audio_path);
        let title = json_str(trimmed, "title");
        let artist = json_str(trimmed, "artist");
        let bpm = json_f64(trimmed, "bpm");
        let key_idx = json_str(trimmed, "key").and_then(|k| parse_key_index(&k));

        for entry in entries.iter_mut() {
            let Some(ep) = entry.path.as_ref() else { continue };
            if norm_path(&ep.to_string_lossy()) == target {
                if let Some(t) = &title {
                    entry.title = t.clone();
                }
                if let Some(a) = &artist {
                    entry.artist = a.clone();
                }
                if let Some(b) = bpm {
                    entry.bpm = Some(b);
                }
                if let Some(k) = key_idx {
                    entry.key = Some(k);
                }
            }
        }

        new_acks.push(CrateSyncAck {
            peer_id: 2,
            acked_seq: seq,
            accepted: true,
        });
        acked.insert(seq);
        applied += 1;
    }

    if !new_acks.is_empty() {
        let _ = fs::create_dir_all(&dir);
        if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&acks_path) {
            for ack in &new_acks {
                let _ = writeln!(
                    f,
                    "{{\"peer_id\":{},\"acked_seq\":{},\"accepted\":{}}}",
                    ack.peer_id, ack.acked_seq, ack.accepted
                );
            }
        }
    }

    applied
}

/// Mirror a saved `history_*.m3u` into `<library_dir>/History/<filename>` (honoring `DECKS_HISTORY_DIR`).
pub fn mirror_history(library_dir: &Path, filename: &str, text: &str) {
    let dir = std::env::var_os("DECKS_HISTORY_DIR")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| library_dir.join("History"));
    let _ = fs::create_dir_all(&dir);
    let _ = crate::safe_write::write_atomic(&dir.join(filename), text.as_bytes(), false);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn poll_deltas_applies_metadata_and_writes_ack() {
        let tmp = std::env::temp_dir().join(format!("decks-crate-sync-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let sync = sync_dir_from(&tmp);
        fs::create_dir_all(&sync).unwrap();

        let delta_line = r#"{"peer_id":1,"seq":42,"policy":"LastWriteWins","op":"UpsertTrack","fingerprint_hi":0,"fingerprint_lo":0,"revision":1,"audio_path":"C:\\Music\\TestTrack.flac","title":"Synced Title","artist":"Synced Artist","bpm":126.0,"key":"9A","cues":[{"slot":0,"pos_sec":12.5,"label":"Intro"}],"updated_epoch_ms":1764840000000}"#;
        fs::write(sync.join("crate-deltas.jsonl"), format!("{delta_line}\n")).unwrap();

        let mut e = crate::library::demo_entries().into_iter().next().unwrap();
        e.path = Some(PathBuf::from("C:/Music/TestTrack.flac"));
        e.title = "Old Title".into();
        e.artist = "Old Artist".into();
        e.bpm = Some(120.0);
        e.key = None;
        let mut entries = vec![e];

        let count = poll_deltas(&tmp, &mut entries);
        assert_eq!(count, 1);
        assert_eq!(entries[0].title, "Synced Title");
        assert_eq!(entries[0].artist, "Synced Artist");
        assert_eq!(entries[0].bpm, Some(126.0));
        assert_eq!(entries[0].key, parse_key_index("9A"));

        // Second poll should be idempotent (already acked)
        assert_eq!(poll_deltas(&tmp, &mut entries), 0);

        let ack_raw = fs::read_to_string(sync.join("decks-acks.jsonl")).unwrap();
        let line = ack_raw.lines().next().unwrap();
        assert_eq!(json_u64(line, "peer_id"), Some(2));
        assert_eq!(json_u64(line, "acked_seq"), Some(42));
        assert!(line.contains("\"accepted\":true"));

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn mirror_history_writes_m3u_into_history_dir() {
        let tmp = std::env::temp_dir().join(format!("decks-history-mirror-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        mirror_history(&tmp, "history_2026-12-04.m3u", "#EXTM3U\nC:\\Music\\A.flac\n");
        let mirrored = fs::read_to_string(tmp.join("History").join("history_2026-12-04.m3u")).unwrap();
        assert!(mirrored.contains("#EXTM3U"));
        let _ = fs::remove_dir_all(&tmp);
    }
}
