//! NB-011: Non-destructive duplicate track scanner and safe copy archiver.
//!
//! Scans the Crate library read-only via `LibraryHandle`, groups probable and
//! byte-exact duplicates (`combine_sync::sha256_file`), ranks the highest-quality
//! copy to keep first, and archives confirmed duplicate files into
//! `<library>/Archive/Duplicates/` after verifying SHA-256 integrity before soft-removing
//! the duplicate library record via `LibraryHandle::remove_records`.

use combine_library::api::{Column, ColumnSet, Dir, Filter, ListQuery, PlaylistKind, Uid, Visibility, PAGE_MAX};
use combine_library::{LibraryHandle, Role};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq)]
pub struct DuplicateEntry {
    pub uid: Uid,
    pub title: String,
    pub artist: String,
    pub path: String,
    pub format: String,
    pub size_bytes: Option<u64>,
    pub duration_s: Option<f64>,
    pub bpm: Option<f64>,
    pub bitrate_kbps: Option<u32>,
    pub sample_rate_hz: Option<u32>,
    pub cue_count: usize,
    pub playlist_count: usize,
    pub file_exists: bool,
    pub sha256: Option<String>,
    pub quality_score: i64,
    pub recommended_keep: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DuplicateGroup {
    pub key: String,
    pub label: String,
    pub reason: String,
    pub exact_hash_match: bool,
    pub entries: Vec<DuplicateEntry>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArchiveOutcome {
    pub archived_to: Option<PathBuf>,
    pub verified_sha256: Option<String>,
    pub records_removed: usize,
}

pub fn normalize_tag(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut prev_space = false;
    for ch in raw.chars() {
        if ch.is_alphanumeric() {
            for lc in ch.to_lowercase() {
                out.push(lc);
            }
            prev_space = false;
        } else if !out.is_empty() && !prev_space {
            out.push(' ');
            prev_space = true;
        }
    }
    out.trim().to_string()
}

fn format_of(path: &str) -> String {
    Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_uppercase())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "AUDIO".to_string())
}

fn format_rank(fmt: &str) -> i64 {
    match fmt {
        "FLAC" | "WAV" | "AIFF" | "AIF" | "ALAC" => 4_000_000_000,
        "M4A" | "AAC" | "OGG" | "OPUS" => 2_000_000_000,
        "MP3" => 1_000_000_000,
        _ => 500_000_000,
    }
}

fn score_entry(entry: &DuplicateEntry) -> i64 {
    let mut score = format_rank(&entry.format);
    if entry.file_exists {
        score += 10_000_000_000;
    }
    if let Some(br) = entry.bitrate_kbps {
        score += (br as i64) * 1_000;
    }
    if let Some(sr) = entry.sample_rate_hz {
        score += sr as i64;
    }
    if let Some(sz) = entry.size_bytes {
        score += (sz / 1024).min(900_000_000) as i64;
    }
    if entry.bpm.is_some_and(|b| b > 0.0) {
        score += 50_000;
    }
    score += (entry.cue_count as i64) * 100_000;
    score += (entry.playlist_count as i64) * 100_000;
    score
}

fn collect_playlist_counts(handle: &LibraryHandle) -> HashMap<Uid, usize> {
    let mut counts: HashMap<Uid, usize> = HashMap::new();
    let Ok(nodes) = handle.playlist_tree() else {
        return counts;
    };
    for node in nodes {
        if node.kind != PlaylistKind::List {
            continue;
        }
        let mut after = None;
        loop {
            let Ok(page) = handle.list_page(ListQuery {
                sort: SortKeyForDupScan::sort_key(),
                dir: Dir::Asc,
                after: after.take(),
                limit: Some(PAGE_MAX),
                filter: Filter {
                    visibility: Visibility::Visible,
                    playlist: Some(node.id),
                    ..Default::default()
                },
                columns: ColumnSet(vec![Column::Title]),
            }) else {
                break;
            };
            for r in &page.rows {
                *counts.entry(r.uid).or_insert(0) += 1;
            }
            after = page.next;
            if after.is_none() {
                break;
            }
        }
    }
    counts
}

fn probe_audio_props(path: &Path) -> (Option<u32>, Option<u32>) {
    use lofty::file::AudioFile;
    let Ok(f) = lofty::probe::Probe::open(path).and_then(|p| p.read()) else {
        return (None, None);
    };
    let props = f.properties();
    (props.audio_bitrate().filter(|&b| b > 0), props.sample_rate().filter(|&r| r > 0))
}

/// Lists all visible library tracks via `LibraryHandle` and builds candidate entries.
pub fn collect_visible_tracks(handle: &LibraryHandle) -> Result<Vec<DuplicateEntry>, String> {
    let playlist_counts = collect_playlist_counts(handle);
    let mut out = Vec::new();
    let mut after = None;
    loop {
        let page = handle
            .list_page(ListQuery {
                sort: SortKeyForDupScan::sort_key(),
                dir: Dir::Asc,
                after: after.take(),
                limit: Some(PAGE_MAX),
                filter: Filter {
                    visibility: Visibility::Visible,
                    ..Default::default()
                },
                columns: ColumnSet(vec![
                    Column::Title,
                    Column::Artist,
                    Column::Path,
                    Column::Length,
                    Column::Bpm,
                    Column::Cues,
                ]),
            })
            .map_err(|r| r.plain)?;
        for row in page.rows {
            let path = row.path.unwrap_or_default();
            let fmt = format_of(&path);
            let meta = if path.is_empty() {
                None
            } else {
                fs::metadata(&path).ok()
            };
            let mut entry = DuplicateEntry {
                uid: row.uid,
                title: row.title.unwrap_or_default(),
                artist: row.artist.unwrap_or_default(),
                path,
                format: fmt,
                size_bytes: meta.as_ref().map(|m| m.len()),
                duration_s: row.length_s,
                bpm: row.bpm,
                bitrate_kbps: None,
                sample_rate_hz: None,
                cue_count: row.cues.unwrap_or(0) as usize,
                playlist_count: playlist_counts.get(&row.uid).copied().unwrap_or(0),
                file_exists: meta.is_some(),
                sha256: None,
                quality_score: 0,
                recommended_keep: false,
            };
            entry.quality_score = score_entry(&entry);
            out.push(entry);
        }
        after = page.next;
        if after.is_none() {
            break;
        }
    }
    Ok(out)
}

struct SortKeyForDupScan;
impl SortKeyForDupScan {
    fn sort_key() -> combine_library::api::SortKey {
        combine_library::api::SortKey::Title
    }
}

/// Scans `tracks` for byte-exact SHA-256 duplicates (same existing file size) and
/// normalized metadata/duration duplicates, returning sorted groups with recommended keep flags.
pub fn find_duplicate_groups(mut tracks: Vec<DuplicateEntry>) -> Vec<DuplicateGroup> {
    let mut size_buckets: HashMap<u64, Vec<usize>> = HashMap::new();
    for (idx, t) in tracks.iter().enumerate() {
        if let (true, Some(sz)) = (t.file_exists, t.size_bytes) {
            if sz > 0 {
                size_buckets.entry(sz).or_default().push(idx);
            }
        }
    }

    // Compute SHA-256 only for tracks sharing an exact non-zero byte length.
    for indices in size_buckets.values() {
        if indices.len() < 2 {
            continue;
        }
        for &idx in indices {
            if tracks[idx].sha256.is_none() {
                if let Ok((hex, _)) = combine_sync::sha256_file(Path::new(&tracks[idx].path)) {
                    tracks[idx].sha256 = Some(hex);
                }
            }
        }
    }

    let mut groups = Vec::new();
    let mut assigned = vec![false; tracks.len()];

    // 1. Exact SHA-256 byte matches first.
    let mut hash_buckets: HashMap<String, Vec<usize>> = HashMap::new();
    for (idx, t) in tracks.iter().enumerate() {
        if let Some(ref sha) = t.sha256 {
            hash_buckets.entry(sha.clone()).or_default().push(idx);
        }
    }
    for (sha, idxs) in hash_buckets {
        if idxs.len() < 2 {
            continue;
        }
        let mut entries = Vec::with_capacity(idxs.len());
        for idx in idxs {
            assigned[idx] = true;
            entries.push(tracks[idx].clone());
        }
        sort_and_mark_keep(&mut entries);
        let label = format_group_label(&entries[0]);
        groups.push(DuplicateGroup {
            key: format!("sha:{sha}"),
            label,
            reason: "Exact SHA-256 audio file match".to_string(),
            exact_hash_match: true,
            entries,
        });
    }

    // 2. Normalized (artist, title) + compatible duration (within 2.5s when both known).
    let mut meta_buckets: HashMap<(String, String), Vec<usize>> = HashMap::new();
    for (idx, t) in tracks.iter().enumerate() {
        if assigned[idx] {
            continue;
        }
        let title_k = normalize_tag(&t.title);
        if title_k.is_empty() {
            continue;
        }
        let artist_k = normalize_tag(&t.artist);
        meta_buckets.entry((artist_k, title_k)).or_default().push(idx);
    }

    for ((artist_k, title_k), idxs) in meta_buckets {
        if idxs.len() < 2 {
            continue;
        }
        // Filter into duration-compatible cluster against anchor duration if present.
        let mut entries: Vec<DuplicateEntry> = Vec::new();
        let mut anchor_dur: Option<f64> = None;
        for idx in idxs {
            let candidate_dur = tracks[idx].duration_s;
            let matches_dur = match (anchor_dur, candidate_dur) {
                (Some(a), Some(b)) => (a - b).abs() <= 2.5,
                _ => true,
            };
            if matches_dur {
                if anchor_dur.is_none() {
                    anchor_dur = candidate_dur;
                }
                entries.push(tracks[idx].clone());
            }
        }
        if entries.len() < 2 {
            continue;
        }
        sort_and_mark_keep(&mut entries);
        let label = format_group_label(&entries[0]);
        groups.push(DuplicateGroup {
            key: format!("meta:{artist_k}:{title_k}"),
            label,
            reason: "Matching Artist + Title (format/copy comparison)".to_string(),
            exact_hash_match: false,
            entries,
        });
    }

    groups.sort_by(|a, b| {
        b.exact_hash_match
            .cmp(&a.exact_hash_match)
            .then_with(|| a.label.to_lowercase().cmp(&b.label.to_lowercase()))
    });
    groups
}

fn sort_and_mark_keep(entries: &mut [DuplicateEntry]) {
    entries.sort_by(|a, b| {
        b.quality_score
            .cmp(&a.quality_score)
            .then_with(|| a.path.cmp(&b.path))
    });
    for (idx, e) in entries.iter_mut().enumerate() {
        e.recommended_keep = idx == 0;
    }
}

fn format_group_label(e: &DuplicateEntry) -> String {
    match (e.artist.trim().is_empty(), e.title.trim().is_empty()) {
        (false, false) => format!("{} - {}", e.artist.trim(), e.title.trim()),
        (_, false) => e.title.trim().to_string(),
        (false, true) => e.artist.trim().to_string(),
        (true, true) => Path::new(&e.path)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("Untitled duplicate")
            .to_string(),
    }
}

pub fn scan_library_duplicates(handle: &LibraryHandle) -> Result<Vec<DuplicateGroup>, String> {
    let tracks = collect_visible_tracks(handle)?;
    let mut groups = find_duplicate_groups(tracks);
    for g in &mut groups {
        for e in &mut g.entries {
            if e.file_exists && (e.bitrate_kbps.is_none() || e.sample_rate_hz.is_none()) {
                let (br, sr) = probe_audio_props(Path::new(&e.path));
                e.bitrate_kbps = br;
                e.sample_rate_hz = sr;
                e.quality_score = score_entry(e);
            }
        }
        sort_and_mark_keep(&mut g.entries);
    }
    Ok(groups)
}

fn uid_short_hex(uid: Uid) -> String {
    uid.iter().take(6).map(|b| format!("{b:02x}")).collect()
}

/// Safely archives `src_path` into `<lib_dir>/Archive/Duplicates/` with SHA-256 verification
/// and soft-removes `uid` via `LibraryHandle::remove_records` so future folder rescans do not
/// re-import the archived duplicate while preserving every byte of the audio file.
pub fn archive_duplicate_copy(
    lib_dir: &Path,
    handle: &LibraryHandle,
    uid: Uid,
    src_path: &Path,
) -> Result<ArchiveOutcome, String> {
    if src_path.as_os_str().is_empty() || !src_path.exists() {
        let removed = handle
            .remove_records(Role::Prep, vec![uid])
            .map_err(|r| r.plain)?;
        return Ok(ArchiveOutcome {
            archived_to: None,
            verified_sha256: None,
            records_removed: removed,
        });
    }

    let (src_sha, _) = combine_sync::sha256_file(src_path)
        .map_err(|e| format!("Failed hashing source duplicate: {e}"))?;

    let archive_dir = lib_dir.join("Archive").join("Duplicates");
    fs::create_dir_all(&archive_dir)
        .map_err(|e| format!("Could not create Archive/Duplicates folder: {e}"))?;

    let stem = src_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("track");
    let ext = src_path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| format!(".{e}"))
        .unwrap_or_default();
    let short = uid_short_hex(uid);
    let dest = archive_dir.join(format!("{stem}_{short}{ext}"));
    let part = archive_dir.join(format!("{stem}_{short}{ext}.part"));

    fs::copy(src_path, &part).map_err(|e| {
        let _ = fs::remove_file(&part);
        format!("Could not copy duplicate to archive: {e}")
    })?;
    let (dst_sha, _) = combine_sync::sha256_file(&part).map_err(|e| {
        let _ = fs::remove_file(&part);
        format!("Could not verify archived copy hash: {e}")
    })?;
    if dst_sha != src_sha {
        let _ = fs::remove_file(&part);
        return Err("Archive verification mismatch; original file untouched".into());
    }
    if dest.exists() {
        let _ = fs::remove_file(&dest);
    }
    fs::rename(&part, &dest).map_err(|e| {
        let _ = fs::remove_file(&part);
        format!("Could not finalize archived file: {e}")
    })?;

    let records_removed = handle
        .remove_records(Role::Prep, vec![uid])
        .map_err(|r| r.plain)?;

    fs::remove_file(src_path).map_err(|e| {
        format!(
            "Archived safely at {} (DB record updated), but original could not be moved out: {e}",
            dest.display()
        )
    })?;

    Ok(ArchiveOutcome {
        archived_to: Some(dest),
        verified_sha256: Some(src_sha),
        records_removed,
    })
}

pub fn sample_groups_for_shot() -> Vec<DuplicateGroup> {
    vec![
        DuplicateGroup {
            key: "sha:sample1".into(),
            label: "Roy Davis Jr. - Gabriel (Live Garage Mix)".into(),
            reason: "Exact SHA-256 audio file match".into(),
            exact_hash_match: true,
            entries: vec![
                DuplicateEntry {
                    uid: [1; 16],
                    title: "Gabriel (Live Garage Mix)".into(),
                    artist: "Roy Davis Jr.".into(),
                    path: r"D:\Music\House\Roy Davis Jr. - Gabriel (Live Garage Mix).flac".into(),
                    format: "FLAC".into(),
                    size_bytes: Some(48_234_496),
                    duration_s: Some(438.0),
                    bpm: Some(124.0),
                    bitrate_kbps: Some(920),
                    sample_rate_hz: Some(44100),
                    cue_count: 4,
                    playlist_count: 2,
                    file_exists: true,
                    sha256: Some("abc123".into()),
                    quality_score: 14_047_104,
                    recommended_keep: true,
                },
                DuplicateEntry {
                    uid: [2; 16],
                    title: "Gabriel (Live Garage Mix)".into(),
                    artist: "Roy Davis Jr.".into(),
                    path: r"D:\Music\Downloads\Gabriel (Live Garage Mix) (1).flac".into(),
                    format: "FLAC".into(),
                    size_bytes: Some(48_234_496),
                    duration_s: Some(438.0),
                    bpm: None,
                    bitrate_kbps: Some(920),
                    sample_rate_hz: Some(44100),
                    cue_count: 0,
                    playlist_count: 0,
                    file_exists: true,
                    sha256: Some("abc123".into()),
                    quality_score: 14_047_000,
                    recommended_keep: false,
                },
            ],
        },
        DuplicateGroup {
            key: "meta:kerri chandler:rain".into(),
            label: "Kerri Chandler - Rain (Original Mix)".into(),
            reason: "Matching Artist + Title (format/copy comparison)".into(),
            exact_hash_match: false,
            entries: vec![
                DuplicateEntry {
                    uid: [3; 16],
                    title: "Rain (Original Mix)".into(),
                    artist: "Kerri Chandler".into(),
                    path: r"D:\Music\Deep House\Kerri Chandler - Rain.flac".into(),
                    format: "FLAC".into(),
                    size_bytes: Some(42_910_000),
                    duration_s: Some(412.0),
                    bpm: Some(123.0),
                    bitrate_kbps: Some(895),
                    sample_rate_hz: Some(44100),
                    cue_count: 3,
                    playlist_count: 1,
                    file_exists: true,
                    sha256: None,
                    quality_score: 14_041_900,
                    recommended_keep: true,
                },
                DuplicateEntry {
                    uid: [4; 16],
                    title: "Rain (Original Mix)".into(),
                    artist: "Kerri Chandler".into(),
                    path: r"D:\Music\MP3_Old\Kerri Chandler - Rain.mp3".into(),
                    format: "MP3".into(),
                    size_bytes: Some(11_420_000),
                    duration_s: Some(411.5),
                    bpm: Some(123.0),
                    bitrate_kbps: Some(320),
                    sample_rate_hz: Some(44100),
                    cue_count: 1,
                    playlist_count: 0,
                    file_exists: true,
                    sha256: None,
                    quality_score: 11_011_150,
                    recommended_keep: false,
                },
            ],
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use combine_library::api::ImportRecord;
    use combine_library::LibraryService;

    #[test]
    fn scan_finds_exact_and_near_duplicates_and_ranks_lossless_first() {
        let dir = std::env::temp_dir().join(format!("crate-dup-scan-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let p_flac = dir.join("song_a.flac");
        let p_flac_dup = dir.join("song_a_copy.flac");
        let p_mp3 = dir.join("song_b.mp3");
        let p_wav = dir.join("song_b.wav");
        fs::write(&p_flac, b"identical-audio-bytes-payload").unwrap();
        fs::write(&p_flac_dup, b"identical-audio-bytes-payload").unwrap();
        fs::write(&p_mp3, b"mp3-smaller").unwrap();
        fs::write(&p_wav, b"wav-lossless-bigger-payload").unwrap();

        let (svc, h) = LibraryService::start(&dir.join("library.db"), &dir.join("session.db")).unwrap();
        let mut r1 = ImportRecord::default();
        r1.title = "Exact Track".into();
        r1.artist = "Artist One".into();
        r1.path = p_flac.to_string_lossy().into_owned();
        let mut r2 = ImportRecord::default();
        r2.title = "Exact Track".into();
        r2.artist = "Artist One".into();
        r2.path = p_flac_dup.to_string_lossy().into_owned();
        let mut r3 = ImportRecord::default();
        r3.title = "Near Track (Mix)".into();
        r3.artist = "Artist Two".into();
        r3.length_s = Some(300.0);
        r3.path = p_mp3.to_string_lossy().into_owned();
        let mut r4 = ImportRecord::default();
        r4.title = "Near Track Mix".into();
        r4.artist = "Artist Two".into();
        r4.length_s = Some(301.0);
        r4.path = p_wav.to_string_lossy().into_owned();

        let run = h.begin_import(Role::Prep, "dup-test", "test").unwrap();
        h.import_records(Role::Prep, run, vec![r1, r2, r3, r4]).unwrap();

        let groups = scan_library_duplicates(&h).unwrap();
        assert_eq!(groups.len(), 2);
        assert!(groups[0].exact_hash_match);
        assert!(!groups[1].exact_hash_match);
        assert_eq!(groups[1].entries[0].format, "WAV");
        assert!(groups[1].entries[0].recommended_keep);
        assert!(!groups[1].entries[1].recommended_keep);

        drop(svc);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn archive_duplicate_copy_verifies_sha256_and_soft_removes_record() {
        let dir = std::env::temp_dir().join(format!("crate-dup-arch-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let p_dup = dir.join("extra_copy.flac");
        let payload = b"crate-duplicate-archive-verification-bytes";
        fs::write(&p_dup, payload).unwrap();

        let (svc, h) = LibraryService::start(&dir.join("library.db"), &dir.join("session.db")).unwrap();
        let mut rec = ImportRecord::default();
        rec.title = "Copy".into();
        rec.artist = "Tester".into();
        rec.path = p_dup.to_string_lossy().into_owned();
        let run = h.begin_import(Role::Prep, "dup-arch", "test").unwrap();
        h.import_records(Role::Prep, run, vec![rec]).unwrap();

        let tracks = collect_visible_tracks(&h).unwrap();
        assert_eq!(tracks.len(), 1);
        let uid = tracks[0].uid;

        let out = archive_duplicate_copy(&dir, &h, uid, &p_dup).unwrap();
        assert_eq!(out.records_removed, 1);
        assert!(!p_dup.exists(), "source duplicate moved out of watched folder");
        let archived = out.archived_to.expect("archived path returned");
        assert!(archived.exists());
        assert_eq!(fs::read(&archived).unwrap(), payload);
        assert!(collect_visible_tracks(&h).unwrap().is_empty());

        drop(svc);
        let _ = fs::remove_dir_all(&dir);
    }
}
