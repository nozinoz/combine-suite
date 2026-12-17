//! Shared Library Sync bridge between Combine Crate and DECKS (`<library_dir>/sync/`).
use combine_api::crate_sync::{CrateSyncAck, CrateSyncDelta, CrateSyncOp};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static SYNC_SEQ: AtomicU64 = AtomicU64::new(0);

pub fn next_seq() -> u64 {
    SYNC_SEQ.fetch_add(1, Ordering::Relaxed) + 1
}

pub fn current_seq() -> u64 {
    SYNC_SEQ.load(Ordering::Relaxed)
}

pub fn sync_seq_from(library_dir: &Path) -> u64 {
    let path = sync_dir(library_dir).join("crate-deltas.jsonl");
    let max_seq = std::fs::read_to_string(&path)
        .ok()
        .map(|raw| {
            raw.lines()
                .filter_map(|l| {
                    let rest = l.split("\"seq\":").nth(1)?;
                    rest.split(|c: char| !c.is_ascii_digit()).next()?.parse::<u64>().ok()
                })
                .max()
                .unwrap_or(0)
        })
        .unwrap_or(0);
    let mut cur = SYNC_SEQ.load(Ordering::Relaxed);
    while max_seq > cur {
        match SYNC_SEQ.compare_exchange_weak(cur, max_seq, Ordering::Relaxed, Ordering::Relaxed) {
            Ok(_) => break,
            Err(c) => cur = c,
        }
    }
    SYNC_SEQ.load(Ordering::Relaxed)
}

pub struct SyncTrackPayload<'a> {
    pub audio_path: &'a str,
    pub title: Option<&'a str>,
    pub artist: Option<&'a str>,
    pub bpm: Option<f32>,
    pub key: Option<&'a str>,
    pub cues: &'a [(u8, f64, String)],
}

fn json_escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

pub fn emit_track_delta(library_dir: &Path, delta: &CrateSyncDelta, payload: &SyncTrackPayload<'_>) -> Result<(), String> {
    let dir = sync_dir(library_dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join("crate-deltas.jsonl");
    let (op_name, fhi, flo, rev) = match delta.op {
        CrateSyncOp::UpsertTrack { fingerprint_hi, fingerprint_lo } => ("UpsertTrack", fingerprint_hi, fingerprint_lo, 0),
        CrateSyncOp::UpdateTrellis { fingerprint_hi, fingerprint_lo, revision } => ("UpdateTrellis", fingerprint_hi, fingerprint_lo, revision),
        CrateSyncOp::UpdateGrid { fingerprint_hi, fingerprint_lo, revision } => ("UpdateGrid", fingerprint_hi, fingerprint_lo, revision),
    };
    let epoch_ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
    let mut line = format!(
        "{{\"peer_id\":{},\"seq\":{},\"policy\":\"{:?}\",\"op\":\"{}\",\"fingerprint_hi\":{},\"fingerprint_lo\":{},\"revision\":{},\"audio_path\":\"{}\"",
        delta.peer_id, delta.seq, delta.policy, op_name, fhi, flo, rev, json_escape(payload.audio_path),
    );
    if let Some(t) = payload.title {
        line.push_str(&format!(",\"title\":\"{}\"", json_escape(t)));
    }
    if let Some(a) = payload.artist {
        line.push_str(&format!(",\"artist\":\"{}\"", json_escape(a)));
    }
    if let Some(b) = payload.bpm {
        line.push_str(&format!(",\"bpm\":{b}"));
    }
    if let Some(k) = payload.key {
        line.push_str(&format!(",\"key\":\"{}\"", json_escape(k)));
    }
    let cues_json: Vec<String> = payload.cues.iter().map(|(slot, pos_sec, label)| format!("{{\"slot\":{slot},\"pos_sec\":{pos_sec},\"label\":\"{}\"}}", json_escape(label))).collect();
    line.push_str(&format!(",\"cues\":[{}],\"updated_epoch_ms\":{epoch_ms}}}\n", cues_json.join(",")));
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(&path).map_err(|e| e.to_string())?;
    f.write_all(line.as_bytes()).map_err(|e| e.to_string())
}

pub fn sync_dir(library_dir: &Path) -> PathBuf {
    library_dir.join("sync")
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn emit_delta(library_dir: &Path, delta: &CrateSyncDelta) -> Result<(), String> {
    let dir = sync_dir(library_dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join("crate-deltas.jsonl");
    let (op_name, fhi, flo, rev) = match delta.op {
        CrateSyncOp::UpsertTrack { fingerprint_hi, fingerprint_lo } => ("UpsertTrack", fingerprint_hi, fingerprint_lo, 0),
        CrateSyncOp::UpdateTrellis { fingerprint_hi, fingerprint_lo, revision } => ("UpdateTrellis", fingerprint_hi, fingerprint_lo, revision),
        CrateSyncOp::UpdateGrid { fingerprint_hi, fingerprint_lo, revision } => ("UpdateGrid", fingerprint_hi, fingerprint_lo, revision),
    };
    let line = format!(
        "{{\"peer_id\":{},\"seq\":{},\"policy\":\"{:?}\",\"op\":\"{}\",\"fingerprint_hi\":{},\"fingerprint_lo\":{},\"revision\":{}}}\n",
        delta.peer_id, delta.seq, delta.policy, op_name, fhi, flo, rev,
    );
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(&path).map_err(|e| e.to_string())?;
    f.write_all(line.as_bytes()).map_err(|e| e.to_string())
}

pub fn read_acks(library_dir: &Path) -> Vec<CrateSyncAck> {
    let path = sync_dir(library_dir).join("decks-acks.jsonl");
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return Vec::new();
    };
    raw.lines()
        .filter_map(|l| {
            let l = l.trim();
            if l.is_empty() {
                return None;
            }
            let get_u64 = |k: &str| -> Option<u64> {
                let pat = format!("\"{k}\":");
                let rest = l.split(&pat).nth(1)?;
                rest.split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()
            };
            let get_bool = |k: &str| -> Option<bool> {
                let pat = format!("\"{k}\":");
                let rest = l.split(&pat).nth(1)?.trim_start();
                if rest.starts_with("true") { Some(true) } else if rest.starts_with("false") { Some(false) } else { None }
            };
            Some(CrateSyncAck {
                peer_id: get_u64("peer_id")? as u32,
                acked_seq: get_u64("acked_seq")?,
                accepted: get_bool("accepted").unwrap_or(true),
            })
        })
        .collect()
}

pub fn sync_status(library_dir: &Path, last_seq: u64) -> String {
    if last_seq == 0 {
        return "DECKS sync: up to date".to_string();
    }
    let acked = read_acks(library_dir).into_iter().filter(|a| a.accepted).map(|a| a.acked_seq).max().unwrap_or(0);
    let pending = last_seq.saturating_sub(acked);
    if pending == 0 {
        "DECKS sync: up to date".to_string()
    } else {
        format!("DECKS sync: {pending} pending")
    }
}

/// Signal written atomically by `combine_sync::write_ipc_refresh_signal` into `<library_dir>/sync/link-import.json`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LinkImportSignal {
    pub transfer_id: String,
    pub sender_name: String,
    pub scope: String,
    pub created: usize,
    pub existing: usize,
    pub playlists_created: usize,
    pub gigs_recorded: usize,
    pub db_rev: i64,
    pub updated_at_ms: i64,
}

impl LinkImportSignal {
    pub fn notice_text(&self) -> String {
        let mut parts = Vec::new();
        if self.created > 0 {
            parts.push(if self.created == 1 {
                "1 new track".to_string()
            } else {
                format!("{} new tracks", self.created)
            });
        } else if self.existing > 0 {
            parts.push(if self.existing == 1 {
                "1 track updated".to_string()
            } else {
                format!("{} tracks synced", self.existing)
            });
        }
        if self.playlists_created > 0 {
            parts.push(if self.playlists_created == 1 {
                "1 playlist".to_string()
            } else {
                format!("{} playlists", self.playlists_created)
            });
        }
        if self.gigs_recorded > 0 {
            parts.push(if self.gigs_recorded == 1 {
                "1 gig".to_string()
            } else {
                format!("{} gigs", self.gigs_recorded)
            });
        }
        let detail = if parts.is_empty() {
            "library refreshed".to_string()
        } else {
            parts.join(", ")
        };
        if self.sender_name.trim().is_empty() {
            format!("Combine Link: {detail}")
        } else {
            format!("Combine Link from {}: {detail}", self.sender_name)
        }
    }

    fn key(&self) -> (String, i64, i64) {
        (self.transfer_id.clone(), self.updated_at_ms, self.db_rev)
    }
}

pub fn link_import_signal_path(library_dir: &Path) -> PathBuf {
    sync_dir(library_dir).join("link-import.json")
}

fn json_string_field(raw: &str, key: &str) -> Option<String> {
    let pat = format!("\"{key}\"");
    let after_key = raw.split(&pat).nth(1)?;
    let after_colon = after_key.split(':').nth(1)?.trim_start();
    if !after_colon.starts_with('"') {
        return None;
    }
    let mut out = String::new();
    let mut escaped = false;
    for ch in after_colon[1..].chars() {
        if escaped {
            match ch {
                '\\' => out.push('\\'),
                '"' => out.push('"'),
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                other => out.push(other),
            }
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else if ch == '"' {
            return Some(out);
        } else {
            out.push(ch);
        }
    }
    None
}

fn json_i64_field(raw: &str, key: &str) -> Option<i64> {
    let pat = format!("\"{key}\"");
    let after_key = raw.split(&pat).nth(1)?;
    let after_colon = after_key.split(':').nth(1)?.trim_start();
    let token: String = after_colon
        .chars()
        .take_while(|c| *c == '-' || c.is_ascii_digit())
        .collect();
    token.parse::<i64>().ok()
}

pub fn read_link_import_signal(library_dir: &Path) -> Option<LinkImportSignal> {
    let raw = std::fs::read_to_string(link_import_signal_path(library_dir)).ok()?;
    let transfer_id = json_string_field(&raw, "transfer_id").unwrap_or_default();
    let updated_at_ms = json_i64_field(&raw, "updated_at_ms").unwrap_or(0);
    let db_rev = json_i64_field(&raw, "db_rev").unwrap_or(0);
    if transfer_id.is_empty() && updated_at_ms == 0 && db_rev == 0 {
        return None;
    }
    Some(LinkImportSignal {
        transfer_id,
        sender_name: json_string_field(&raw, "sender_name").unwrap_or_default(),
        scope: json_string_field(&raw, "scope").unwrap_or_default(),
        created: json_i64_field(&raw, "created").unwrap_or(0).max(0) as usize,
        existing: json_i64_field(&raw, "existing").unwrap_or(0).max(0) as usize,
        playlists_created: json_i64_field(&raw, "playlists_created").unwrap_or(0).max(0) as usize,
        gigs_recorded: json_i64_field(&raw, "gigs_recorded").unwrap_or(0).max(0) as usize,
        db_rev,
        updated_at_ms,
    })
}

/// Watches `<library_dir>/sync/link-import.json` for new imports written by Combine Link.
pub struct LinkImportWatcher {
    library_dir: PathBuf,
    last_seen: Option<(String, i64, i64)>,
    last_checked: Option<std::time::Instant>,
}

impl LinkImportWatcher {
    pub fn new(library_dir: &Path) -> Self {
        let last_seen = read_link_import_signal(library_dir).map(|s| s.key());
        Self {
            library_dir: library_dir.to_path_buf(),
            last_seen,
            last_checked: None,
        }
    }

    pub fn poll(&mut self) -> Option<LinkImportSignal> {
        if self
            .last_checked
            .is_some_and(|t| t.elapsed() < std::time::Duration::from_millis(400))
        {
            return None;
        }
        self.force_check()
    }

    pub fn force_check(&mut self) -> Option<LinkImportSignal> {
        self.last_checked = Some(std::time::Instant::now());
        let sig = read_link_import_signal(&self.library_dir)?;
        let key = sig.key();
        if self.last_seen.as_ref() == Some(&key) {
            return None;
        }
        self.last_seen = Some(key);
        Some(sig)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use combine_api::crate_sync::SyncConflictPolicy;

    #[test]
    fn emit_delta_and_read_acks_roundtrip() {
        let dir = std::env::temp_dir().join(format!("crate-sync-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let delta = CrateSyncDelta {
            peer_id: 1,
            seq: 1,
            policy: SyncConflictPolicy::LastWriteWins,
            op: CrateSyncOp::UpsertTrack { fingerprint_hi: 0, fingerprint_lo: 0 },
        };
        emit_delta(&dir, &delta).unwrap();
        assert_eq!(sync_status(&dir, 1), "DECKS sync: 1 pending");

        std::fs::write(
            sync_dir(&dir).join("decks-acks.jsonl"),
            "{\"peer_id\":2,\"acked_seq\":1,\"accepted\":true,\"updated_epoch_ms\":1764840001000}\n",
        )
        .unwrap();
        assert_eq!(sync_status(&dir, 1), "DECKS sync: up to date");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn link_import_watcher_reads_combine_sync_ipc_signal_once_per_transfer() {
        let dir = std::env::temp_dir().join(format!("crate-link-ipc-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let mut watcher = LinkImportWatcher::new(&dir);
        assert_eq!(watcher.force_check(), None);

        let mut manifest = combine_sync::SyncManifest::new("yoga-1", "YOGA", "DECKS", combine_sync::SyncScope::Gig);
        manifest.transfer_id = "tx-1001".into();
        let summary = combine_sync::SqliteImportSummary {
            created: 5,
            existing: 2,
            playlists_created: 1,
            gigs_recorded: 1,
            db_rev: 42,
        };
        combine_sync::write_ipc_refresh_signal(&dir, &summary, &manifest).unwrap();

        let sig = watcher.force_check().expect("watcher should detect new IPC refresh signal");
        assert_eq!(sig.transfer_id, "tx-1001");
        assert_eq!(sig.sender_name, "YOGA");
        assert_eq!((sig.created, sig.existing, sig.playlists_created, sig.gigs_recorded, sig.db_rev), (5, 2, 1, 1, 42));
        assert_eq!(sig.notice_text(), "Combine Link from YOGA: 5 new tracks, 1 playlist, 1 gig");

        // Second check without a new signal returns None.
        assert_eq!(watcher.force_check(), None);

        // Baseline watcher created after signal already exists ignores old signal.
        let mut fresh_watcher = LinkImportWatcher::new(&dir);
        assert_eq!(fresh_watcher.force_check(), None);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
