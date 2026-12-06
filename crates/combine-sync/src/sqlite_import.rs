use crate::hash::{sanitize_rel_path, sha256_file};
use crate::protocol::{
    now_ms, SyncCueEntry, SyncError, SyncGigEntry, SyncGridEntry, SyncManifest, SyncPlaylistEntry,
    SyncScope, SyncTrackEntry,
};
use combine_library::api::{
    ColumnSet, Dir, Filter, ImportCue, ImportGrid, ImportRecord, ListQuery, PlaylistKind, SortKey,
    Uid,
};
use combine_library::{LibraryHandle, LibraryService, Role};
use crate_schema as cs;
use rusqlite::{params, Connection, OpenFlags, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// Summary of importing a [`SyncManifest`] directly into Crate's shared SQLite database.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SqliteImportSummary {
    pub created: usize,
    pub existing: usize,
    pub playlists_created: usize,
    pub gigs_recorded: usize,
    pub db_rev: i64,
}

/// Imports tracks, cues, beatgrids, playlists, and gig records from `manifest` directly into
/// Crate's SQLite schema (`db_path` + `session_path`), mapping each track's path into `dest_dir`.
///
/// Uses `combine_library::LibraryService` for schema-compliant batched writes (`rev`, `record`,
/// `record_path`, `cue`, `grid`, `playlist`, `playlist_item`, `import_run`, `record_fts`).
pub fn import_manifest_to_library(
    db_path: &Path,
    session_path: &Path,
    dest_dir: &Path,
    manifest: &SyncManifest,
) -> Result<SqliteImportSummary, SyncError> {
    let (service, handle) =
        LibraryService::start(db_path, session_path).map_err(|e| SyncError::Database(e.plain))?;

    let mut summary = SqliteImportSummary::default();

    let run_result = (|| -> Result<(), SyncError> {
        let run = handle
            .begin_import(Role::Prep, &manifest.summary_text(), "Combine Link")
            .map_err(|e| SyncError::Database(e.plain))?;

        let mut import_records = Vec::with_capacity(manifest.tracks.len());
        let mut manifest_uid_to_path: HashMap<String, PathBuf> = HashMap::new();

        for track in &manifest.tracks {
            let rel = sanitize_rel_path(&track.relative_path)?;
            let target_path = dest_dir.join(&rel);
            let exists_on_disk = target_path.is_file();
            let path_str = target_path.to_string_lossy().to_string();

            if !track.uid_hex.is_empty() {
                manifest_uid_to_path.insert(track.uid_hex.clone(), target_path.clone());
            }

            let cues = track
                .cues
                .iter()
                .map(|c| ImportCue {
                    kind: c.kind.clone(),
                    slot: c.slot,
                    name: c.name.clone(),
                    pos_ms: c.pos_ms,
                    len_ms: c.len_ms,
                })
                .collect();

            let grid = track.grid.as_ref().map(|g| ImportGrid {
                kind: g.kind.clone(),
                bpm: g.bpm,
                offset_ms: g.offset_ms,
                locked: g.locked,
                anchors: Vec::new(),
            });

            import_records.push(ImportRecord {
                uid: parse_uid_hex(&track.uid_hex),
                title: if track.title.is_empty() {
                    track.file_name.clone()
                } else {
                    track.title.clone()
                },
                artist: track.artist.clone(),
                album: track.album.clone(),
                genre: track.genre.clone(),
                label: track.label.clone(),
                comment: track.comment.clone(),
                key: track.key.clone(),
                bpm: track.bpm,
                rating: track.rating,
                year: track.year,
                length_s: track.duration_s,
                original_path: track.relative_path.clone(),
                path: path_str,
                unverified: !exists_on_disk,
                positions_unverified: true,
                cues,
                grid,
                ..Default::default()
            });
        }

        let saved = handle
            .import_records(Role::Prep, run, import_records)
            .map_err(|e| SyncError::Database(e.plain))?;
        summary.created = saved.created;
        summary.existing = saved.existing;

        // Resolve actual UIDs stored in the library by mapped destination path so playlist items
        // attach cleanly both for newly created tracks and pre-existing tracks.
        let mut resolved_uid_map: HashMap<String, Uid> = HashMap::new();
        for track in &manifest.tracks {
            let rel = sanitize_rel_path(&track.relative_path)?;
            let target_path = dest_dir.join(&rel);
            let path_str = target_path.to_string_lossy().to_string();
            if let Ok(Some(uid)) = handle.find_by_path(&path_str) {
                if !track.uid_hex.is_empty() {
                    resolved_uid_map.insert(track.uid_hex.clone(), uid);
                }
            } else if let Some(uid) = parse_uid_hex(&track.uid_hex) {
                resolved_uid_map.insert(track.uid_hex.clone(), uid);
            }
        }

        let existing_playlists = handle
            .playlist_tree()
            .map_err(|e| SyncError::Database(e.plain))?;
        let mut playlist_ids_by_name: HashMap<String, i64> = existing_playlists
            .into_iter()
            .filter(|p| p.kind == PlaylistKind::List)
            .map(|p| (p.name, p.id))
            .collect();

        for pl in &manifest.playlists {
            let pid = if let Some(&existing_id) = playlist_ids_by_name.get(&pl.name) {
                existing_id
            } else {
                let id = handle
                    .create_playlist_in_run(
                        Role::Prep,
                        Some(run),
                        None,
                        &pl.name,
                        PlaylistKind::List,
                        None,
                    )
                    .map_err(|e| SyncError::Database(e.plain))?;
                playlist_ids_by_name.insert(pl.name.clone(), id);
                summary.playlists_created += 1;
                id
            };

            let raw_uids: Vec<Uid> = pl
                .track_uids
                .iter()
                .filter_map(|u| resolved_uid_map.get(u).copied())
                .collect();
            let already_in_playlist = load_existing_playlist_uids(&handle, pid)?;
            let mut seen = already_in_playlist;
            let uids: Vec<Uid> = raw_uids
                .into_iter()
                .filter(|u| seen.insert(*u))
                .collect();
            if !uids.is_empty() {
                handle
                    .add_playlist_items_in_run(Role::Prep, Some(run), pid, uids)
                    .map_err(|e| SyncError::Database(e.plain))?;
            }
        }

        // Also create or merge playlists for transferred gigs so gig sets are always visible.
        for gig in &manifest.gigs {
            if gig.name.trim().is_empty() {
                continue;
            }
            let pid = if let Some(&existing_id) = playlist_ids_by_name.get(&gig.name) {
                existing_id
            } else {
                let id = handle
                    .create_playlist_in_run(
                        Role::Prep,
                        Some(run),
                        None,
                        &gig.name,
                        PlaylistKind::List,
                        None,
                    )
                    .map_err(|e| SyncError::Database(e.plain))?;
                playlist_ids_by_name.insert(gig.name.clone(), id);
                summary.playlists_created += 1;
                id
            };
            let raw_uids: Vec<Uid> = gig
                .track_uids
                .iter()
                .filter_map(|u| resolved_uid_map.get(u).copied())
                .collect();
            let mut seen = load_existing_playlist_uids(&handle, pid)?;
            let uids: Vec<Uid> = raw_uids
                .into_iter()
                .filter(|u| seen.insert(*u))
                .collect();
            if !uids.is_empty() {
                handle
                    .add_playlist_items_in_run(Role::Prep, Some(run), pid, uids)
                    .map_err(|e| SyncError::Database(e.plain))?;
            }
        }

        let report_json = format!(
            "{{\"created\":{},\"existing\":{},\"playlists\":{}}}",
            summary.created, summary.existing, summary.playlists_created
        );
        handle
            .finish_import(Role::Prep, run, &report_json)
            .map_err(|e| SyncError::Database(e.plain))?;

        summary.db_rev = handle
            .status()
            .map_err(|e| SyncError::Database(e.plain))?
            .rev;
        Ok(())
    })();

    let _ = handle.close();
    service.join();
    run_result?;

    // Record gig metadata in Crate's `gig` table cleanly after LibraryService stops.
    if !manifest.gigs.is_empty() {
        let lib = cs::open(db_path).map_err(|e| SyncError::Database(format!("{e:?}")))?;
        let tx = lib
            .conn
            .unchecked_transaction()
            .map_err(|e| SyncError::Database(e.to_string()))?;
        for gig in &manifest.gigs {
            let rev = cs::next_rev(&tx).map_err(|e| SyncError::Database(e.to_string()))?;
            let existing_id: Option<i64> = tx
                .query_row(
                    "SELECT id FROM gig WHERE coalesce(name, '') = ?1 AND coalesce(notes, '') = ?2 LIMIT 1",
                    params![gig.name, gig.notes],
                    |r| r.get(0),
                )
                .optional()
                .map_err(|e| SyncError::Database(e.to_string()))?;
            if let Some(id) = existing_id {
                tx.execute("UPDATE gig SET rev = ?1 WHERE id = ?2", params![rev, id])
                    .map_err(|e| SyncError::Database(e.to_string()))?;
            } else {
                let uid = cs::new_uid();
                tx.execute(
                    "INSERT INTO gig(uid, name, started, notes, rev) VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![&uid[..], gig.name, now_ms(), gig.notes, rev],
                )
                .map_err(|e| SyncError::Database(e.to_string()))?;
                summary.gigs_recorded += 1;
            }
            summary.db_rev = rev;
        }
        tx.commit().map_err(|e| SyncError::Database(e.to_string()))?;
    }

    Ok(summary)
}

/// Payload written atomically to `<library_dir>/sync/link-import.json` on import completion.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IpcRefreshSignal {
    pub transfer_id: String,
    pub sender_name: String,
    pub scope: SyncScope,
    pub created: usize,
    pub existing: usize,
    pub playlists_created: usize,
    pub gigs_recorded: usize,
    pub db_rev: i64,
    pub updated_at_ms: i64,
}

/// Writes an atomic JSON refresh notification into `<library_dir>/sync/link-import.json` so a
/// running Crate or DECKS instance can pick up the new SQLite records immediately.
pub fn write_ipc_refresh_signal(
    library_dir: &Path,
    summary: &SqliteImportSummary,
    manifest: &SyncManifest,
) -> Result<PathBuf, SyncError> {
    let sync_dir = library_dir.join("sync");
    std::fs::create_dir_all(&sync_dir)?;
    let target = sync_dir.join("link-import.json");
    let tmp = sync_dir.join(format!(".link-import.{}.tmp", std::process::id()));
    let payload = IpcRefreshSignal {
        transfer_id: manifest.transfer_id.clone(),
        sender_name: manifest.sender_name.clone(),
        scope: manifest.scope,
        created: summary.created,
        existing: summary.existing,
        playlists_created: summary.playlists_created,
        gigs_recorded: summary.gigs_recorded,
        db_rev: summary.db_rev,
        updated_at_ms: now_ms(),
    };
    let bytes = serde_json::to_vec_pretty(&payload).map_err(|e| SyncError::Protocol(e.to_string()))?;
    std::fs::write(&tmp, &bytes)?;
    std::fs::rename(&tmp, &target)?;
    Ok(target)
}

/// Reads the latest IPC refresh notification written by Combine Link, if present and valid.
pub fn read_ipc_refresh_signal(library_dir: &Path) -> Option<IpcRefreshSignal> {
    let target = library_dir.join("sync").join("link-import.json");
    let raw = std::fs::read_to_string(target).ok()?;
    serde_json::from_str(&raw).ok()
}

/// Builds a [`SyncManifest`] and local source file map (`relative_path -> local_path`) directly
/// from an existing Crate SQLite library database (`db_path`).
pub fn build_manifest_from_library(
    db_path: &Path,
    sender_device_id: &str,
    sender_name: &str,
    sender_app: &str,
    scope: SyncScope,
    playlist_ids: &[i64],
    gig_entries: &[SyncGigEntry],
    track_uid_filter: Option<&[String]>,
) -> Result<(SyncManifest, HashMap<String, PathBuf>), SyncError> {
    let conn = Connection::open_with_flags(db_path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| SyncError::Database(e.to_string()))?;

    let mut manifest = SyncManifest::new(sender_device_id, sender_name, sender_app, scope);
    let mut source_files = HashMap::new();

    // Determine which record IDs are in scope.
    let mut included_record_ids: Option<HashSet<i64>> = None;
    let mut playlists = Vec::new();

    match scope {
        SyncScope::WholeLibrary => {
            let mut st = conn
                .prepare("SELECT id, name, kind FROM playlist WHERE kind = 'list' ORDER BY sort_order, id")
                .map_err(|e| SyncError::Database(e.to_string()))?;
            let rows = st
                .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))
                .map_err(|e| SyncError::Database(e.to_string()))?;
            for row in rows.flatten() {
                let (pid, name, kind) = row;
                let uids = load_playlist_track_uids(&conn, pid)?;
                manifest.playlist_names.push(name.clone());
                playlists.push(SyncPlaylistEntry {
                    name,
                    kind,
                    track_uids: uids,
                });
            }
        }
        SyncScope::Playlists => {
            let mut set = HashSet::new();
            for &pid in playlist_ids {
                if let Ok((name, kind)) = conn.query_row(
                    "SELECT name, kind FROM playlist WHERE id = ?1",
                    [pid],
                    |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
                ) {
                    let mut st = conn
                        .prepare("SELECT i.record, r.uid FROM playlist_item i JOIN record r ON r.id = i.record WHERE i.playlist = ?1 ORDER BY i.position")
                        .map_err(|e| SyncError::Database(e.to_string()))?;
                    let mut uids = Vec::new();
                    let rows = st
                        .query_map([pid], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Vec<u8>>(1)?)))
                        .map_err(|e| SyncError::Database(e.to_string()))?;
                    for (rec_id, uid_bytes) in rows.flatten() {
                        set.insert(rec_id);
                        uids.push(crate::hash::hex_lower(&uid_bytes));
                    }
                    manifest.playlist_names.push(name.clone());
                    playlists.push(SyncPlaylistEntry {
                        name,
                        kind,
                        track_uids: uids,
                    });
                }
            }
            included_record_ids = Some(set);
        }
        SyncScope::Gig => {
            let mut set = HashSet::new();
            let mut uid_filter = HashSet::new();
            for g in gig_entries {
                manifest.gig_names.push(g.name.clone());
                manifest.gigs.push(g.clone());
                for u in &g.track_uids {
                    uid_filter.insert(u.to_ascii_lowercase());
                }
            }
            for &pid in playlist_ids {
                if let Ok((name, kind)) = conn.query_row(
                    "SELECT name, kind FROM playlist WHERE id = ?1",
                    [pid],
                    |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
                ) {
                    let mut st = conn
                        .prepare("SELECT i.record, r.uid FROM playlist_item i JOIN record r ON r.id = i.record WHERE i.playlist = ?1 ORDER BY i.position")
                        .map_err(|e| SyncError::Database(e.to_string()))?;
                    let mut uids = Vec::new();
                    let rows = st
                        .query_map([pid], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Vec<u8>>(1)?)))
                        .map_err(|e| SyncError::Database(e.to_string()))?;
                    for (rec_id, uid_bytes) in rows.flatten() {
                        set.insert(rec_id);
                        uids.push(crate::hash::hex_lower(&uid_bytes));
                    }
                    manifest.playlist_names.push(name.clone());
                    playlists.push(SyncPlaylistEntry {
                        name,
                        kind,
                        track_uids: uids,
                    });
                }
            }
            if !uid_filter.is_empty() {
                let mut st = conn
                    .prepare("SELECT id, uid FROM record WHERE state NOT IN ('hidden', 'removed')")
                    .map_err(|e| SyncError::Database(e.to_string()))?;
                let rows = st
                    .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Vec<u8>>(1)?)))
                    .map_err(|e| SyncError::Database(e.to_string()))?;
                for (id, uid_bytes) in rows.flatten() {
                    if uid_filter.contains(&crate::hash::hex_lower(&uid_bytes)) {
                        set.insert(id);
                    }
                }
            }
            included_record_ids = Some(set);
        }
        SyncScope::Tracks => {
            if let Some(uids) = track_uid_filter {
                let wanted: HashSet<String> =
                    uids.iter().map(|u| u.to_ascii_lowercase()).collect();
                let mut set = HashSet::new();
                let mut st = conn
                    .prepare("SELECT id, uid FROM record WHERE state NOT IN ('hidden', 'removed')")
                    .map_err(|e| SyncError::Database(e.to_string()))?;
                let rows = st
                    .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Vec<u8>>(1)?)))
                    .map_err(|e| SyncError::Database(e.to_string()))?;
                for (id, uid_bytes) in rows.flatten() {
                    if wanted.contains(&crate::hash::hex_lower(&uid_bytes)) {
                        set.insert(id);
                    }
                }
                included_record_ids = Some(set);
            }
        }
    }

    let mut st = conn
        .prepare(
            "SELECT r.id, r.uid, coalesce(r.title, ''), coalesce(r.artist, ''), coalesce(r.album, ''),
                    coalesce(r.genre, ''), coalesce(r.label, ''), r.bpm, coalesce(r.key_text, ''),
                    r.rating, r.year, r.duration_ms, coalesce(r.comment, ''), p.rel_path
             FROM record r
             JOIN record_path p ON p.record = r.id AND p.is_primary = 1
             WHERE r.state NOT IN ('hidden', 'removed')
             ORDER BY r.id",
        )
        .map_err(|e| SyncError::Database(e.to_string()))?;

    let rows = st
        .query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, Vec<u8>>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, String>(5)?,
                row.get::<_, String>(6)?,
                row.get::<_, Option<f64>>(7)?,
                row.get::<_, String>(8)?,
                row.get::<_, Option<i64>>(9)?,
                row.get::<_, Option<i64>>(10)?,
                row.get::<_, Option<i64>>(11)?,
                row.get::<_, String>(12)?,
                row.get::<_, String>(13)?,
            ))
        })
        .map_err(|e| SyncError::Database(e.to_string()))?;

    let mut used_rel_paths = HashSet::new();

    for row in rows.flatten() {
        let (
            rec_id,
            uid_bytes,
            title,
            artist,
            album,
            genre,
            label,
            bpm,
            key,
            rating,
            year,
            duration_ms,
            comment,
            src_path_str,
        ) = row;

        if let Some(ref filter) = included_record_ids {
            if !filter.contains(&rec_id) {
                continue;
            }
        }

        let src_path = PathBuf::from(&src_path_str);
        if !src_path.is_file() {
            continue;
        }
        let (sha256, size_bytes) = sha256_file(&src_path)?;
        let mtime_ms = std::fs::metadata(&src_path)
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);

        let file_name = src_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("track.audio")
            .to_string();
        let uid_hex = crate::hash::hex_lower(&uid_bytes);

        let rel_path = if used_rel_paths.insert(file_name.clone()) {
            file_name.clone()
        } else {
            let short = &uid_hex[..uid_hex.len().min(8)];
            let unique = format!("{short}/{file_name}");
            used_rel_paths.insert(unique.clone());
            unique
        };

        let cues = load_cues(&conn, rec_id)?;
        let grid = load_grid(&conn, rec_id)?;

        source_files.insert(rel_path.clone(), src_path);
        manifest.tracks.push(SyncTrackEntry {
            uid_hex,
            relative_path: rel_path,
            file_name,
            size_bytes,
            mtime_ms,
            sha256,
            title,
            artist,
            album,
            genre,
            label,
            bpm,
            key,
            rating,
            year,
            duration_s: duration_ms.map(|ms| ms as f64 / 1000.0),
            comment,
            cues,
            grid,
            artwork_rel_path: None,
            artwork_sha256: None,
            artwork_bytes: 0,
        });
    }

    manifest.playlists = playlists;
    manifest.recompute_totals();

    Ok((manifest, source_files))
}

fn load_existing_playlist_uids(
    handle: &LibraryHandle,
    playlist_id: i64,
) -> Result<HashSet<Uid>, SyncError> {
    let mut existing = HashSet::new();
    let mut after = None;
    loop {
        let page = handle
            .list_page(ListQuery {
                sort: SortKey::Title,
                dir: Dir::Asc,
                after,
                limit: Some(500),
                filter: Filter {
                    playlist: Some(playlist_id),
                    ..Default::default()
                },
                columns: ColumnSet(Vec::new()),
            })
            .map_err(|e| SyncError::Database(e.plain))?;
        for row in page.rows {
            existing.insert(row.uid);
        }
        match page.next {
            Some(cursor) => after = Some(cursor),
            None => break,
        }
    }
    Ok(existing)
}

fn load_playlist_track_uids(conn: &Connection, playlist_id: i64) -> Result<Vec<String>, SyncError> {
    let mut st = conn
        .prepare("SELECT r.uid FROM playlist_item i JOIN record r ON r.id = i.record WHERE i.playlist = ?1 ORDER BY i.position")
        .map_err(|e| SyncError::Database(e.to_string()))?;
    let rows = st
        .query_map([playlist_id], |r| r.get::<_, Vec<u8>>(0))
        .map_err(|e| SyncError::Database(e.to_string()))?;
    Ok(rows
        .flatten()
        .map(|b| crate::hash::hex_lower(&b))
        .collect())
}

fn load_cues(conn: &Connection, record_id: i64) -> Result<Vec<SyncCueEntry>, SyncError> {
    let mut st = conn
        .prepare(
            "SELECT kind, slot, coalesce(name, ''), json_extract(extra, '$.pos_ms'), json_extract(extra, '$.len_ms')
             FROM cue
             WHERE record = ?1 AND coalesce(bank, '') != 'history'
             ORDER BY sort_order, id",
        )
        .map_err(|e| SyncError::Database(e.to_string()))?;
    let rows = st
        .query_map([record_id], |r| {
            Ok(SyncCueEntry {
                kind: r.get(0)?,
                slot: r.get(1)?,
                name: r.get(2)?,
                pos_ms: r.get::<_, Option<f64>>(3)?.unwrap_or(0.0),
                len_ms: r.get(4)?,
            })
        })
        .map_err(|e| SyncError::Database(e.to_string()))?;
    Ok(rows.flatten().collect())
}

fn load_grid(conn: &Connection, record_id: i64) -> Result<Option<SyncGridEntry>, SyncError> {
    let row: Option<(String, Option<f64>, Option<f64>, i64)> = conn
        .query_row(
            "SELECT kind, bpm, first_ms, locked FROM grid WHERE record = ?1",
            [record_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .ok();
    Ok(row.and_then(|(kind, bpm, first_ms, locked)| {
        bpm.map(|bpm_val| SyncGridEntry {
            kind,
            bpm: bpm_val,
            offset_ms: first_ms.unwrap_or(0.0),
            locked: locked != 0,
        })
    }))
}

fn parse_uid_hex(hex: &str) -> Option<Uid> {
    let clean = hex.trim();
    if clean.len() != 32 {
        return None;
    }
    let mut out = [0u8; 16];
    for i in 0..16 {
        let byte = u8::from_str_radix(&clean[i * 2..i * 2 + 2], 16).ok()?;
        out[i] = byte;
    }
    Some(out)
}

/// Counts visible tracks in an existing Crate SQLite database without modifying or creating it.
pub fn count_library_tracks(db_path: &Path) -> Option<u64> {
    if !db_path.is_file() {
        return None;
    }
    let conn = Connection::open_with_flags(db_path, OpenFlags::SQLITE_OPEN_READ_ONLY).ok()?;
    let count: i64 = conn
        .query_row(
            "SELECT count(*) FROM record WHERE state NOT IN ('hidden', 'removed')",
            [],
            |r| r.get(0),
        )
        .ok()?;
    u64::try_from(count).ok()
}
