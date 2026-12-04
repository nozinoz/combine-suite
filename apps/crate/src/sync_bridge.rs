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

pub fn sync_dir(library_dir: &Path) -> PathBuf {
    library_dir.join("sync")
}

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
}
