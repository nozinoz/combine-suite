use crate::hash::{sanitize_rel_path, sha256_file};
use crate::protocol::{DeltaReport, SyncError, SyncManifest};
use rusqlite::{Connection, OpenFlags};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// Compares an incoming [`SyncManifest`] against both the receiver's `dest_dir` and (optionally)
/// an existing Crate SQLite library database (`library_db`).
///
/// Tracks already present on disk at `dest_dir` (matching size + SHA-256) or already indexed
/// in `library_db` with a live file on disk are placed into `present_tracks`; everything else is
/// returned in `missing_tracks` so only missing payloads are streamed.
pub fn compute_missing(
    manifest: &SyncManifest,
    dest_dir: &Path,
    library_db: Option<&Path>,
) -> Result<DeltaReport, SyncError> {
    let known = match library_db {
        Some(db_path) if db_path.exists() => load_known_library_files(db_path)?,
        _ => KnownLibraryFiles::default(),
    };

    let mut report = DeltaReport {
        total_tracks: manifest.tracks.len(),
        ..Default::default()
    };
    let mut seen_art_total: HashSet<String> = HashSet::new();
    let mut seen_art_missing: HashSet<String> = HashSet::new();

    for track in &manifest.tracks {
        report.total_bytes = report.total_bytes.saturating_add(track.size_bytes);

        let rel = sanitize_rel_path(&track.relative_path)?;
        let candidate = dest_dir.join(&rel);

        let on_dest = file_matches_track(&candidate, track.size_bytes, &track.sha256)?;
        let in_db = known.matches(track);

        if on_dest || in_db {
            report.present_tracks.push(track.clone());
        } else {
            report.missing_bytes = report.missing_bytes.saturating_add(track.size_bytes);
            report.missing_tracks.push(track.clone());
        }

        if let Some(art_rel) = &track.artwork_rel_path {
            let clean_art = sanitize_rel_path(art_rel)?;
            if seen_art_total.insert(art_rel.clone()) {
                report.total_artwork_bytes =
                    report.total_artwork_bytes.saturating_add(track.artwork_bytes);
                report.total_bytes = report.total_bytes.saturating_add(track.artwork_bytes);

                let art_candidate = dest_dir.join(&clean_art);
                let expected_art_sha = track.artwork_sha256.as_deref().unwrap_or("");
                let art_on_dest =
                    file_matches_track(&art_candidate, track.artwork_bytes, expected_art_sha)?;
                if !art_on_dest && seen_art_missing.insert(art_rel.clone()) {
                    report.missing_artwork_paths.push(art_rel.clone());
                    report.missing_artwork_bytes =
                        report.missing_artwork_bytes.saturating_add(track.artwork_bytes);
                    report.missing_bytes = report.missing_bytes.saturating_add(track.artwork_bytes);
                }
            }
        }
    }

    Ok(report)
}

#[derive(Default)]
struct KnownLibraryFiles {
    /// Lowercase SHA-256 hashes of verified live tracks in `library_db` (`audio_hash` or size+name).
    hashes: HashSet<String>,
    /// `(file_size, lowercase_file_name)` for live files tracked in `record_path`.
    size_and_names: HashSet<(u64, String)>,
}

impl KnownLibraryFiles {
    fn matches(&self, track: &crate::protocol::SyncTrackEntry) -> bool {
        if !track.sha256.is_empty() && self.hashes.contains(&track.sha256.to_ascii_lowercase()) {
            return true;
        }
        let fname = track.file_name.trim().to_ascii_lowercase();
        !fname.is_empty()
            && track.size_bytes > 0
            && self.size_and_names.contains(&(track.size_bytes, fname))
    }
}

pub(crate) fn file_matches_track(path: &Path, expected_size: u64, expected_sha256: &str) -> Result<bool, SyncError> {
    if !path.is_file() {
        return Ok(false);
    }
    let meta = std::fs::metadata(path)?;
    if meta.len() != expected_size {
        return Ok(false);
    }
    if expected_sha256.is_empty() {
        return Ok(true);
    }
    let (actual_sha, _) = sha256_file(path)?;
    Ok(actual_sha.eq_ignore_ascii_case(expected_sha256))
}

fn load_known_library_files(db_path: &Path) -> Result<KnownLibraryFiles, SyncError> {
    let conn = Connection::open_with_flags(db_path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| SyncError::Database(e.to_string()))?;
    let mut known = KnownLibraryFiles::default();

    let mut stmt = conn
        .prepare(
            "SELECT r.file_size, r.audio_hash, p.rel_path, p.size
             FROM record r
             JOIN record_path p ON p.record = r.id AND p.is_primary = 1
             WHERE r.state NOT IN ('hidden', 'removed')",
        )
        .map_err(|e| SyncError::Database(e.to_string()))?;

    let rows = stmt
        .query_map([], |row| {
            let rec_size: Option<i64> = row.get(0)?;
            let audio_hash: Option<Vec<u8>> = row.get(1)?;
            let rel_path: String = row.get(2)?;
            let path_size: Option<i64> = row.get(3)?;
            Ok((rec_size, audio_hash, rel_path, path_size))
        })
        .map_err(|e| SyncError::Database(e.to_string()))?;

    for row in rows.flatten() {
        let (rec_size, audio_hash, rel_path, path_size) = row;
        let path_obj = resolve_record_path(db_path, &rel_path);
        // Only treat a DB entry as already present if the referenced file still exists on disk.
        if !path_obj.is_file() {
            continue;
        }
        if let Some(hash_bytes) = audio_hash {
            if hash_bytes.len() == 32 {
                known.hashes.insert(crate::hash::hex_lower(&hash_bytes));
            }
        }
        let disk_size = std::fs::metadata(&path_obj).map(|m| m.len()).ok();
        let effective_size = disk_size
            .or_else(|| path_size.and_then(|s| u64::try_from(s).ok()))
            .or_else(|| rec_size.and_then(|s| u64::try_from(s).ok()));
        if let (Some(sz), Some(fname)) = (
            effective_size,
            path_obj.file_name().and_then(|n| n.to_str()),
        ) {
            known
                .size_and_names
                .insert((sz, fname.to_ascii_lowercase()));
        }
    }

    Ok(known)
}

fn resolve_record_path(db_path: &Path, rel_path: &str) -> PathBuf {
    let p = Path::new(rel_path);
    if p.is_absolute() {
        return p.to_path_buf();
    }
    if let Some(parent) = db_path.parent() {
        let joined = parent.join(p);
        if joined.is_file() {
            return joined;
        }
    }
    p.to_path_buf()
}
