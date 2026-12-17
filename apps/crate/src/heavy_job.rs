//! NB-001: Pre-flight cost, processing-time, CPU-impact, and disk-cost estimation
//! + mandatory user confirmation gate for all whole-library heavy operations:
//! - Hunt All Unmatched (online metadata & cover art lookup)
//! - Full-library stem generation (4-stem separation)
//! - Whole-library fingerprint / duplicate hash scans

use std::path::PathBuf;

/// Tracks queued for full-library stem separation: `(uid, audio_path, title)`.
pub type StemTarget = ([u8; 16], PathBuf, String);

/// Kind of whole-library heavy operation gated by [`ConfirmHeavyJob`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HeavyJobKind {
    HuntAllUnmatched { uids: Vec<[u8; 16]> },
    FullLibraryStems { tracks: Vec<StemTarget> },
    DuplicateHashScan { track_count: usize, total_audio_bytes: u64 },
}

/// Pre-flight cost, time, CPU, and disk estimate shown in the confirmation modal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HeavyJobEstimate {
    pub title: &'static str,
    pub track_count: usize,
    pub estimated_secs: u64,
    pub cpu_impact: &'static str,
    pub disk_cost_bytes: u64,
    pub summary_line: String,
    pub safety_note: &'static str,
}

/// Confirmation gate state for NB-001 heavy whole-library operations.
/// Execution is strictly refused until [`ConfirmHeavyJob::confirm`] is called.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfirmHeavyJob {
    pub kind: HeavyJobKind,
    pub estimate: HeavyJobEstimate,
    pub confirmed: bool,
    pub cancelled: bool,
}

impl ConfirmHeavyJob {
    pub fn for_hunt_all(uids: Vec<[u8; 16]>) -> Self {
        let count = uids.len();
        let estimate = estimate_hunt_all(count);
        Self {
            kind: HeavyJobKind::HuntAllUnmatched { uids },
            estimate,
            confirmed: false,
            cancelled: false,
        }
    }

    pub fn for_full_stems(tracks: Vec<StemTarget>) -> Self {
        let count = tracks.len();
        let estimate = estimate_full_stems(count);
        Self {
            kind: HeavyJobKind::FullLibraryStems { tracks },
            estimate,
            confirmed: false,
            cancelled: false,
        }
    }

    pub fn for_duplicate_scan(track_count: usize, total_audio_bytes: u64) -> Self {
        let estimate = estimate_duplicate_scan(track_count, total_audio_bytes);
        Self {
            kind: HeavyJobKind::DuplicateHashScan {
                track_count,
                total_audio_bytes,
            },
            estimate,
            confirmed: false,
            cancelled: false,
        }
    }

    /// Marks the job as explicitly confirmed by the user.
    pub fn confirm(&mut self) {
        if !self.cancelled {
            self.confirmed = true;
        }
    }

    /// Marks the job as cancelled; cancelled jobs can never execute.
    pub fn cancel(&mut self) {
        self.cancelled = true;
        self.confirmed = false;
    }

    /// Returns `true` only when the user explicitly confirmed and has not cancelled.
    pub fn can_execute(&self) -> bool {
        self.confirmed && !self.cancelled
    }

    /// Confirmation gate helper: refuses execution (`None`) until explicitly confirmed.
    /// When confirmed, consumes `slot` and returns the job payload to start.
    pub fn try_take_confirmed(slot: &mut Option<ConfirmHeavyJob>) -> Option<HeavyJobKind> {
        let ready = slot.as_ref().is_some_and(ConfirmHeavyJob::can_execute);
        if !ready {
            return None;
        }
        slot.take().map(|j| j.kind)
    }

    /// Deterministic sample state for `CRATE_SHOT_HEAVY_WARN` screenshot verification.
    pub fn sample_for_shot(mode: &str) -> Self {
        match mode.trim().to_ascii_lowercase().as_str() {
            "hunt" => Self::for_hunt_all((0..312u32).map(|i| {
                let mut u = [0u8; 16];
                u[..4].copy_from_slice(&i.to_le_bytes());
                u
            }).collect()),
            "duplicates" | "dups" => Self::for_duplicate_scan(3_311, 98_400_000_000),
            _ => Self {
                kind: HeavyJobKind::FullLibraryStems { tracks: Vec::new() },
                estimate: estimate_full_stems(412),
                confirmed: false,
                cancelled: false,
            },
        }
    }
}

pub fn estimate_hunt_all(track_count: usize) -> HeavyJobEstimate {
    // 1 req/s rate-limited worker across MusicBrainz / Cover Art Archive / Discogs / Beatport / iTunes.
    let estimated_secs = track_count as u64;
    let disk_cost_bytes = (track_count as u64).saturating_mul(256 * 1024);
    HeavyJobEstimate {
        title: "Hunt All Unmatched Metadata & Art",
        track_count,
        estimated_secs,
        cpu_impact: "Low (1 req/s background network worker)",
        disk_cost_bytes,
        summary_line: format!(
            "Looks up missing tags & cover art for {} unmatched track(s) and caches covers in art-cache.",
            format_count(track_count)
        ),
        safety_note: "Original audio files on disk are never modified.",
    }
}

pub fn estimate_full_stems(track_count: usize) -> HeavyJobEstimate {
    // ~18 s per track for 4-stem ONNX separation; ~45 MB per track for 4 FLAC stems.
    let estimated_secs = (track_count as u64).saturating_mul(18);
    let disk_cost_bytes = (track_count as u64).saturating_mul(45 * 1024 * 1024);
    HeavyJobEstimate {
        title: "Full-Library Stem Generation",
        track_count,
        estimated_secs,
        cpu_impact: "High (multi-core ONNX neural separation; pauses while DECKS plays)",
        disk_cost_bytes,
        summary_line: format!(
            "Separates 4 lossless FLAC stems (Drums, Bass, Vocals, Other) for {} track(s) into the stems store.",
            format_count(track_count)
        ),
        safety_note: "Original audio files on disk are read-only and never modified.",
    }
}

pub fn estimate_duplicate_scan(track_count: usize, total_audio_bytes: u64) -> HeavyJobEstimate {
    // Streaming SHA-256 hash scan at ~180 MB/s, minimum 1s for non-empty libraries.
    let estimated_secs = if track_count == 0 {
        0
    } else if total_audio_bytes > 0 {
        ((total_audio_bytes as f64) / 180_000_000.0).ceil().max(1.0) as u64
    } else {
        ((track_count as f64) * 0.25).ceil().max(1.0) as u64
    };
    HeavyJobEstimate {
        title: "Whole-Library Fingerprint & Duplicate Scan",
        track_count,
        estimated_secs,
        cpu_impact: "Medium (sequential disk I/O + SHA-256 hashing)",
        disk_cost_bytes: 0,
        summary_line: format!(
            "Scans {} track(s) ({}) for probable tag duplicates and exact SHA-256 audio file matches.",
            format_count(track_count),
            if total_audio_bytes > 0 {
                format_bytes(total_audio_bytes)
            } else {
                "size checked on disk".to_string()
            }
        ),
        safety_note: "Read-only scan; no files are moved or deleted until you confirm archiving.",
    }
}

pub fn format_count(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (idx, ch) in s.chars().rev().enumerate() {
        if idx > 0 && idx % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out.chars().rev().collect()
}

pub fn format_duration(secs: u64) -> String {
    if secs < 60 {
        format!("~{secs} s")
    } else if secs < 3600 {
        let m = secs / 60;
        let rem = secs % 60;
        if rem == 0 {
            format!("~{m} min")
        } else {
            format!("~{m} min {rem} s")
        }
    } else {
        let h = secs / 3600;
        let m = (secs % 3600) / 60;
        if m == 0 {
            format!("~{h} h")
        } else {
            format!("~{h} h {m} min")
        }
    }
}

pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    if bytes == 0 {
        "0 B (read-only)".to_string()
    } else if (bytes as f64) < MB {
        format!("~{:.0} KB", (bytes as f64) / KB)
    } else if (bytes as f64) < GB {
        format!("~{:.1} MB", (bytes as f64) / MB)
    } else {
        format!("~{:.1} GB", (bytes as f64) / GB)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nb_001_cost_estimation_scales_per_job_kind() {
        let hunt = estimate_hunt_all(120);
        assert_eq!(hunt.track_count, 120);
        assert_eq!(hunt.estimated_secs, 120);
        assert_eq!(hunt.disk_cost_bytes, 120 * 256 * 1024);
        assert!(hunt.cpu_impact.contains("Low"));

        let stems = estimate_full_stems(100);
        assert_eq!(stems.track_count, 100);
        assert_eq!(stems.estimated_secs, 1800);
        assert_eq!(stems.disk_cost_bytes, 100 * 45 * 1024 * 1024);
        assert!(stems.cpu_impact.contains("High"));

        let dups = estimate_duplicate_scan(500, 1_800_000_000);
        assert_eq!(dups.track_count, 500);
        assert_eq!(dups.estimated_secs, 10);
        assert_eq!(dups.disk_cost_bytes, 0);
        assert!(dups.cpu_impact.contains("Medium"));
    }

    #[test]
    fn nb_001_confirmation_gate_refuses_execution_until_confirmed() {
        let mut slot = Some(ConfirmHeavyJob::for_hunt_all(vec![[1u8; 16], [2u8; 16]]));
        assert!(!slot.as_ref().unwrap().can_execute());
        // Must refuse execution before confirmation.
        assert!(ConfirmHeavyJob::try_take_confirmed(&mut slot).is_none());
        assert!(slot.is_some());

        // Cancelling refuses execution even if confirm() is attempted afterwards.
        slot.as_mut().unwrap().cancel();
        slot.as_mut().unwrap().confirm();
        assert!(!slot.as_ref().unwrap().can_execute());
        assert!(ConfirmHeavyJob::try_take_confirmed(&mut slot).is_none());

        // Fresh prompt: once explicitly confirmed, execution is allowed exactly once.
        let mut slot2 = Some(ConfirmHeavyJob::for_duplicate_scan(250, 500_000_000));
        assert!(ConfirmHeavyJob::try_take_confirmed(&mut slot2).is_none());
        slot2.as_mut().unwrap().confirm();
        assert!(slot2.as_ref().unwrap().can_execute());
        let taken = ConfirmHeavyJob::try_take_confirmed(&mut slot2);
        assert!(matches!(
            taken,
            Some(HeavyJobKind::DuplicateHashScan { track_count: 250, .. })
        ));
        assert!(slot2.is_none());
    }

    #[test]
    fn formatting_helpers_are_human_readable() {
        assert_eq!(format_count(3311), "3,311");
        assert_eq!(format_duration(45), "~45 s");
        assert_eq!(format_duration(1800), "~30 min");
        assert_eq!(format_duration(5400), "~1 h 30 min");
        assert_eq!(format_bytes(0), "0 B (read-only)");
        assert_eq!(format_bytes(45 * 1024 * 1024), "~45.0 MB");
    }
}
