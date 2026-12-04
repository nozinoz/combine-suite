//! Shared Library Sync Consumer (`combine_api::crate_sync`) for DECKS <-> Combine Crate.
//!
//! Reads `<library_dir>/sync/crate-deltas.jsonl` off the audio thread, updates DECKS's
//! in-memory `Library` (strictly read-only on audio files), and writes `CrateSyncAck`
//! JSON lines to `<library_dir>/sync/decks-acks.jsonl`.

use std::collections::HashSet;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use combine_api::crate_sync::CrateSyncAck;

fn norm_path(p: &str) -> String {
    p.replace('\\', "/").to_ascii_lowercase()
}

pub fn sync_dir_from(library_dir: &Path) -> PathBuf {
    library_dir.join("sync")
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn poll_deltas_applies_metadata_and_writes_ack() {
        let tmp = std::env::temp_dir().join(format!("decks-crate-sync-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let sync = sync_dir_from(&tmp);
        fs::create_dir_all(&sync).unwrap();

        let delta_line = r#"{"peer_id":1,"seq":42,"policy":"LastWriteWins","op":"UpsertTrack","fingerprint_hi":0,"fingerprint_lo":0,"revision":1,"audio_path":"C:\\Music\\TestTrack.flac","title":"Synced Title","artist":"Synced Artist","bpm":126.0,"key":"9A","cues":[],"updated_epoch_ms":1764840000000}"#;
        fs::write(sync.join("crate-deltas.jsonl"), format!("{delta_line}\n")).unwrap();

        let mut e = crate::library::demo_entries().into_iter().next().unwrap();
        e.path = Some(PathBuf::from("C:/Music/TestTrack.flac"));
        e.title = "Old Title".into();
        e.artist = "Old Artist".into();
        e.bpm = Some(120.0);
        let mut entries = vec![e];

        let count = poll_deltas(&tmp, &mut entries);
        assert_eq!(count, 1);
        assert_eq!(entries[0].title, "Synced Title");
        assert_eq!(entries[0].artist, "Synced Artist");
        assert_eq!(entries[0].bpm, Some(126.0));

        // Second poll should be idempotent (already acked)
        assert_eq!(poll_deltas(&tmp, &mut entries), 0);

        let ack_raw = fs::read_to_string(sync.join("decks-acks.jsonl")).unwrap();
        let line = ack_raw.lines().next().unwrap();
        assert_eq!(json_u64(line, "peer_id"), Some(2));
        assert_eq!(json_u64(line, "acked_seq"), Some(42));
        assert!(line.contains("\"accepted\":true"));

        let _ = fs::remove_dir_all(&tmp);
    }
}
