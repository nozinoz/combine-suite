use crate::hash::{sanitize_rel_path, sha256_file};
use crate::protocol::{
    now_ms, SyncCueEntry, SyncError, SyncGigEntry, SyncGridEntry, SyncManifest, SyncPlaylistEntry,
    SyncPlaylistNode, SyncScope, SyncTrackEntry,
};
use combine_library::api::{
    ColumnSet, Dir, Filter, ImportCue, ImportGrid, ImportRecord, ListQuery, PlaylistKind, SortKey,
    Uid,
};
use combine_library::{LibraryHandle, LibraryService, Role};
use crate_schema as cs;
use rusqlite::{params, Connection, OpenFlags, OptionalExtension};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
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
                anchors: g.anchors.clone(),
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
        let mut existing_by_key: HashMap<(Option<i64>, String, &'static str), i64> = HashMap::new();
        let mut playlist_ids_by_name: HashMap<String, i64> = HashMap::new();
        for p in existing_playlists {
            existing_by_key.insert((p.parent, p.name.clone(), playlist_kind_str(p.kind)), p.id);
            if p.kind == PlaylistKind::List {
                playlist_ids_by_name.entry(p.name).or_insert(p.id);
            }
        }

        if !manifest.playlist_tree.is_empty() {
            import_playlist_tree(
                &handle,
                run,
                &manifest.playlist_tree,
                &resolved_uid_map,
                &mut existing_by_key,
                &mut playlist_ids_by_name,
                &mut summary,
            )?;
        } else {
            for pl in &manifest.playlists {
                let kind = parse_playlist_kind(&pl.kind);
                let kind_key = playlist_kind_str(kind);
                let pid = if let Some(&existing_id) = existing_by_key.get(&(None, pl.name.clone(), kind_key)) {
                    existing_id
                } else if kind == PlaylistKind::List {
                    if let Some(&existing_id) = playlist_ids_by_name.get(&pl.name) {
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
                        existing_by_key.insert((None, pl.name.clone(), kind_key), id);
                        playlist_ids_by_name.insert(pl.name.clone(), id);
                        summary.playlists_created += 1;
                        id
                    }
                } else {
                    let id = handle
                        .create_playlist_in_run(
                            Role::Prep,
                            Some(run),
                            None,
                            &pl.name,
                            kind,
                            None,
                        )
                        .map_err(|e| SyncError::Database(e.plain))?;
                    existing_by_key.insert((None, pl.name.clone(), kind_key), id);
                    summary.playlists_created += 1;
                    id
                };

                if kind == PlaylistKind::List {
                    add_missing_playlist_items(&handle, run, pid, &pl.track_uids, &resolved_uid_map)?;
                }
            }
        }

        // Also create or merge playlists for transferred gigs so gig sets are always visible.
        for gig in &manifest.gigs {
            if gig.name.trim().is_empty() {
                continue;
            }
            if manifest.scope != SyncScope::Gig && gig.track_uids.is_empty() {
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
            add_missing_playlist_items(&handle, run, pid, &gig.track_uids, &resolved_uid_map)?;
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

    // Record gig metadata and cached file hashes in Crate's SQLite DB cleanly after LibraryService stops.
    let need_hash_cache_update = manifest.tracks.iter().any(|t| t.sha256.len() == 64);
    if !manifest.gigs.is_empty() || need_hash_cache_update {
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
        for track in &manifest.tracks {
            let Some(hash_bytes) = parse_sha256_hex(&track.sha256) else {
                continue;
            };
            let Ok(rel) = sanitize_rel_path(&track.relative_path) else {
                continue;
            };
            let target_path = dest_dir.join(&rel);
            let Ok(meta) = std::fs::metadata(&target_path) else {
                continue;
            };
            if !meta.is_file() || meta.len() != track.size_bytes {
                continue;
            }
            let path_key = local_path_key(&target_path.to_string_lossy());
            let rec_id: Option<i64> = tx
                .query_row(
                    "SELECT record FROM record_path WHERE path_key = ?1 AND is_primary = 1 LIMIT 1",
                    [&path_key],
                    |r| r.get(0),
                )
                .optional()
                .map_err(|e| SyncError::Database(e.to_string()))?;
            if let Some(rec_id) = rec_id {
                let mtime_ns = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .and_then(|d| i64::try_from(d.as_nanos()).ok());
                tx.execute(
                    "UPDATE record SET file_size = coalesce(file_size, ?1), audio_hash = coalesce(audio_hash, ?2) WHERE id = ?3",
                    params![track.size_bytes as i64, &hash_bytes[..], rec_id],
                )
                .map_err(|e| SyncError::Database(e.to_string()))?;
                tx.execute(
                    "UPDATE record_path SET size = coalesce(size, ?1), mtime_ns = coalesce(mtime_ns, ?2) WHERE record = ?3 AND is_primary = 1",
                    params![track.size_bytes as i64, mtime_ns, rec_id],
                )
                .map_err(|e| SyncError::Database(e.to_string()))?;
            }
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
                .prepare(
                    "SELECT id, parent, name, kind, sort_order, is_prep, rule
                     FROM playlist
                     WHERE kind IN ('list', 'folder', 'smart')
                     ORDER BY coalesce(parent, 0), sort_order, id",
                )
                .map_err(|e| SyncError::Database(e.to_string()))?;
            let rows = st
                .query_map([], |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, Option<i64>>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, i64>(4)?,
                        r.get::<_, i64>(5)?,
                        r.get::<_, Option<String>>(6)?,
                    ))
                })
                .map_err(|e| SyncError::Database(e.to_string()))?;
            for row in rows.flatten() {
                let (pid, parent_id, name, kind, sort_order, is_prep, rule) = row;
                let uids = if kind == "list" {
                    load_playlist_track_uids(&conn, pid)?
                } else {
                    Vec::new()
                };
                if kind != "folder" {
                    manifest.playlist_names.push(name.clone());
                }
                manifest.playlist_tree.push(SyncPlaylistNode {
                    id: pid,
                    parent_id,
                    name: name.clone(),
                    kind: kind.clone(),
                    sort_order,
                    is_prep: is_prep != 0,
                    rule,
                    track_uids: uids.clone(),
                });
                playlists.push(SyncPlaylistEntry {
                    name,
                    kind,
                    track_uids: uids,
                });
            }

            // Capture active gigs from Crate's `gig` table (where `ended IS NULL`).
            let mut seen_gigs: HashSet<(String, String)> = HashSet::new();
            let mut gst = conn
                .prepare(
                    "SELECT id, coalesce(name, ''), coalesce(notes, '')
                     FROM gig
                     WHERE ended IS NULL
                     ORDER BY started, id",
                )
                .map_err(|e| SyncError::Database(e.to_string()))?;
            let gig_rows = gst
                .query_map([], |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                    ))
                })
                .map_err(|e| SyncError::Database(e.to_string()))?;
            for row in gig_rows.flatten() {
                let (gid, gname, gnotes) = row;
                let track_uids = load_gig_track_uids(&conn, gid)?;
                seen_gigs.insert((gname.clone(), gnotes.clone()));
                if !gname.trim().is_empty() {
                    manifest.gig_names.push(gname.clone());
                }
                manifest.gigs.push(SyncGigEntry {
                    name: gname,
                    date: None,
                    venue: String::new(),
                    notes: gnotes,
                    track_uids,
                });
            }
            for g in gig_entries {
                if seen_gigs.insert((g.name.clone(), g.notes.clone())) {
                    if !g.name.trim().is_empty() {
                        manifest.gig_names.push(g.name.clone());
                    }
                    manifest.gigs.push(g.clone());
                }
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
                    r.rating, r.year, r.duration_ms, coalesce(r.comment, ''), p.rel_path,
                    r.file_size, r.audio_hash, p.size, p.mtime_ns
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
                row.get::<_, Option<i64>>(14)?,
                row.get::<_, Option<Vec<u8>>>(15)?,
                row.get::<_, Option<i64>>(16)?,
                row.get::<_, Option<i64>>(17)?,
            ))
        })
        .map_err(|e| SyncError::Database(e.to_string()))?;

    let mut used_rel_paths = HashSet::new();
    let mut art_hash_cache: HashMap<PathBuf, (String, u64)> = HashMap::new();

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
            rec_file_size,
            audio_hash,
            path_size,
            path_mtime_ns,
        ) = row;

        if let Some(ref filter) = included_record_ids {
            if !filter.contains(&rec_id) {
                continue;
            }
        }

        let src_path = resolve_source_path(db_path, &src_path_str);
        if !src_path.is_file() {
            continue;
        }
        let meta = std::fs::metadata(&src_path)?;
        let disk_size = meta.len();
        let modified = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok());
        let mtime_ms = modified.map(|d| d.as_millis() as i64).unwrap_or(0);
        let disk_mtime_ns = modified.and_then(|d| i64::try_from(d.as_nanos()).ok());

        // Fast hash reuse when DB has a 32-byte hash and matching size (+ mtime if recorded).
        let size_matches =
            rec_file_size == Some(disk_size as i64) || path_size == Some(disk_size as i64);
        let mtime_matches = match path_mtime_ns {
            Some(expected_ns) => disk_mtime_ns == Some(expected_ns),
            None => true,
        };
        let (sha256, size_bytes) = match audio_hash {
            Some(ref bytes) if bytes.len() == 32 && size_matches && mtime_matches => {
                (crate::hash::hex_lower(bytes), disk_size)
            }
            _ => sha256_file(&src_path)?,
        };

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
        let (artwork_rel_path, artwork_sha256, artwork_bytes) =
            if let Some((art_rel, art_sha, art_sz, art_local)) =
                find_cached_artwork(db_path, &src_path, &uid_hex, &mut art_hash_cache)?
            {
                source_files.entry(art_rel.clone()).or_insert(art_local);
                (Some(art_rel), Some(art_sha), art_sz)
            } else {
                (None, None, 0)
            };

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
            artwork_rel_path,
            artwork_sha256,
            artwork_bytes,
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
    let row: Option<(String, Option<f64>, Option<f64>, i64, Option<Vec<u8>>)> = conn
        .query_row(
            "SELECT kind, bpm, first_ms, locked, anchors FROM grid WHERE record = ?1",
            [record_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .ok();
    Ok(row.and_then(|(kind, bpm, first_ms, locked, anchors_blob)| {
        let anchors = anchors_blob
            .and_then(|raw| {
                if raw.starts_with(b"CGRD") {
                    Some(raw)
                } else if raw.len() == 32 {
                    cs::get_blob_content(conn, &raw).ok().flatten()
                } else {
                    None
                }
            })
            .map(|plain| decode_grid_anchors(&plain))
            .unwrap_or_default();

        bpm.map(|bpm_val| SyncGridEntry {
            kind,
            bpm: bpm_val,
            offset_ms: first_ms.unwrap_or(0.0),
            locked: locked != 0,
            anchors,
        })
    }))
}

fn decode_grid_anchors(bytes: &[u8]) -> Vec<(i64, f64)> {
    if bytes.len() < 12 || &bytes[0..4] != b"CGRD" {
        return Vec::new();
    }
    let version = u16::from_le_bytes([bytes[4], bytes[5]]);
    if version != 1 {
        return Vec::new();
    }
    let count = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]) as usize;
    let max_possible = (bytes.len() - 12) / 16;
    let n = count.min(max_possible);
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let off = 12 + i * 16;
        let frame = i64::from_le_bytes(bytes[off..off + 8].try_into().unwrap());
        let bpm = f64::from_le_bytes(bytes[off + 8..off + 16].try_into().unwrap());
        out.push((frame, bpm));
    }
    out
}

fn load_gig_track_uids(conn: &Connection, gig_id: i64) -> Result<Vec<String>, SyncError> {
    let mut st = conn
        .prepare(
            "SELECT DISTINCT r.uid
             FROM play p
             JOIN record r ON r.id = p.record
             WHERE p.gig = ?1 AND r.state NOT IN ('hidden', 'removed')
             ORDER BY p.played_at, p.id",
        )
        .map_err(|e| SyncError::Database(e.to_string()))?;
    let rows = st
        .query_map([gig_id], |r| r.get::<_, Vec<u8>>(0))
        .map_err(|e| SyncError::Database(e.to_string()))?;
    Ok(rows.flatten().map(|b| crate::hash::hex_lower(&b)).collect())
}

fn playlist_kind_str(kind: PlaylistKind) -> &'static str {
    match kind {
        PlaylistKind::Folder => "folder",
        PlaylistKind::Smart => "smart",
        PlaylistKind::List => "list",
    }
}

fn local_path_key(p: &str) -> String {
    let p = p.strip_prefix("\\\\?\\").unwrap_or(p);
    p.replace('\\', "/").to_lowercase()
}

fn parse_playlist_kind(kind: &str) -> PlaylistKind {
    match kind.trim().to_ascii_lowercase().as_str() {
        "folder" => PlaylistKind::Folder,
        "smart" => PlaylistKind::Smart,
        _ => PlaylistKind::List,
    }
}

fn add_missing_playlist_items(
    handle: &LibraryHandle,
    run: i64,
    pid: i64,
    track_uids: &[String],
    resolved_uid_map: &HashMap<String, Uid>,
) -> Result<(), SyncError> {
    let raw_uids: Vec<Uid> = track_uids
        .iter()
        .filter_map(|u| resolved_uid_map.get(u).copied())
        .collect();
    if raw_uids.is_empty() {
        return Ok(());
    }
    let mut seen = load_existing_playlist_uids(handle, pid)?;
    let uids: Vec<Uid> = raw_uids.into_iter().filter(|u| seen.insert(*u)).collect();
    if !uids.is_empty() {
        handle
            .add_playlist_items_in_run(Role::Prep, Some(run), pid, uids)
            .map_err(|e| SyncError::Database(e.plain))?;
    }
    Ok(())
}

fn import_playlist_tree(
    handle: &LibraryHandle,
    run: i64,
    nodes: &[SyncPlaylistNode],
    resolved_uid_map: &HashMap<String, Uid>,
    existing_by_key: &mut HashMap<(Option<i64>, String, &'static str), i64>,
    playlist_ids_by_name: &mut HashMap<String, i64>,
    summary: &mut SqliteImportSummary,
) -> Result<(), SyncError> {
    let mut id_map: HashMap<i64, i64> = HashMap::new();

    // Pass 1: Create folders top-down so nested folder hierarchies map parent IDs accurately.
    let folder_nodes: Vec<&SyncPlaylistNode> =
        nodes.iter().filter(|n| n.kind == "folder").collect();
    let mut pending_folders = folder_nodes;
    while !pending_folders.is_empty() {
        let mut next_pending = Vec::new();
        let mut progressed = false;
        for node in pending_folders {
            let parent_ready = node
                .parent_id
                .map(|pid| id_map.contains_key(&pid))
                .unwrap_or(true);
            if !parent_ready {
                next_pending.push(node);
                continue;
            }
            let target_parent = node.parent_id.and_then(|pid| id_map.get(&pid).copied());
            let pid = if let Some(&existing_id) =
                existing_by_key.get(&(target_parent, node.name.clone(), "folder"))
            {
                existing_id
            } else {
                let id = handle
                    .create_playlist_in_run(
                        Role::Prep,
                        Some(run),
                        target_parent,
                        &node.name,
                        PlaylistKind::Folder,
                        None,
                    )
                    .map_err(|e| SyncError::Database(e.plain))?;
                existing_by_key.insert((target_parent, node.name.clone(), "folder"), id);
                summary.playlists_created += 1;
                id
            };
            id_map.insert(node.id, pid);
            progressed = true;
        }
        if !progressed {
            // Break cycles or missing parent links by placing remaining folders at root.
            for node in next_pending {
                let pid = if let Some(&existing_id) =
                    existing_by_key.get(&(None, node.name.clone(), "folder"))
                {
                    existing_id
                } else {
                    let id = handle
                        .create_playlist_in_run(
                            Role::Prep,
                            Some(run),
                            None,
                            &node.name,
                            PlaylistKind::Folder,
                            None,
                        )
                        .map_err(|e| SyncError::Database(e.plain))?;
                    existing_by_key.insert((None, node.name.clone(), "folder"), id);
                    summary.playlists_created += 1;
                    id
                };
                id_map.insert(node.id, pid);
            }
            break;
        }
        pending_folders = next_pending;
    }

    // Pass 2: Create plain lists under their mapped parent folders and add track items.
    for node in nodes.iter().filter(|n| n.kind == "list") {
        let target_parent = node.parent_id.and_then(|pid| id_map.get(&pid).copied());
        let pid = if let Some(&existing_id) =
            existing_by_key.get(&(target_parent, node.name.clone(), "list"))
        {
            existing_id
        } else if target_parent.is_none() {
            if let Some(&existing_id) = playlist_ids_by_name.get(&node.name) {
                existing_id
            } else {
                let id = handle
                    .create_playlist_in_run(
                        Role::Prep,
                        Some(run),
                        None,
                        &node.name,
                        PlaylistKind::List,
                        None,
                    )
                    .map_err(|e| SyncError::Database(e.plain))?;
                existing_by_key.insert((None, node.name.clone(), "list"), id);
                playlist_ids_by_name.insert(node.name.clone(), id);
                summary.playlists_created += 1;
                id
            }
        } else {
            let id = handle
                .create_playlist_in_run(
                    Role::Prep,
                    Some(run),
                    target_parent,
                    &node.name,
                    PlaylistKind::List,
                    None,
                )
                .map_err(|e| SyncError::Database(e.plain))?;
            existing_by_key.insert((target_parent, node.name.clone(), "list"), id);
            playlist_ids_by_name.entry(node.name.clone()).or_insert(id);
            summary.playlists_created += 1;
            id
        };
        id_map.insert(node.id, pid);
        add_missing_playlist_items(handle, run, pid, &node.track_uids, resolved_uid_map)?;
    }

    // Pass 3: Create smart playlists in dependency passes (smart lists can reference other lists).
    let mut pending_smart: Vec<&SyncPlaylistNode> =
        nodes.iter().filter(|n| n.kind == "smart").collect();
    while !pending_smart.is_empty() {
        let mut next_pending = Vec::new();
        let mut progressed = false;
        for node in pending_smart {
            let target_parent = node.parent_id.and_then(|pid| id_map.get(&pid).copied());
            if let Some(&existing_id) =
                existing_by_key.get(&(target_parent, node.name.clone(), "smart"))
            {
                id_map.insert(node.id, existing_id);
                progressed = true;
                continue;
            }
            let rule_str = node.rule.as_deref().unwrap_or("");
            if rule_str.trim().is_empty() {
                continue;
            }
            match handle.create_playlist_in_run(
                Role::Prep,
                Some(run),
                target_parent,
                &node.name,
                PlaylistKind::Smart,
                Some(rule_str),
            ) {
                Ok(id) => {
                    existing_by_key.insert((target_parent, node.name.clone(), "smart"), id);
                    id_map.insert(node.id, id);
                    summary.playlists_created += 1;
                    progressed = true;
                }
                Err(_) => next_pending.push(node),
            }
        }
        if !progressed {
            if let Some(first) = next_pending.first() {
                handle
                    .create_playlist_in_run(
                        Role::Prep,
                        Some(run),
                        first.parent_id.and_then(|pid| id_map.get(&pid).copied()),
                        &first.name,
                        PlaylistKind::Smart,
                        first.rule.as_deref(),
                    )
                    .map_err(|e| SyncError::Database(e.plain))?;
            }
            break;
        }
        pending_smart = next_pending;
    }

    Ok(())
}

fn find_cached_artwork(
    db_path: &Path,
    track_path: &Path,
    uid_hex: &str,
    art_hash_cache: &mut HashMap<PathBuf, (String, u64)>,
) -> Result<Option<(String, String, u64, PathBuf)>, SyncError> {
    let mut roots = Vec::new();
    if let Some(lib_dir) = db_path.parent() {
        roots.push(lib_dir.join("art-cache"));
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        roots.push(
            PathBuf::from(local)
                .join("Combine")
                .join("Crate")
                .join("art-cache"),
        );
    }

    let track_dir = track_path.parent();
    let folder_key_upper = track_dir.map(|dir| {
        let digest = Sha256::digest(dir.to_string_lossy().to_lowercase().as_bytes());
        digest
            .iter()
            .take(8)
            .map(|b| format!("{b:02X}"))
            .collect::<String>()
    });
    let folder_key_full = track_dir.map(|dir| {
        let digest = Sha256::digest(dir.to_string_lossy().as_bytes());
        crate::hash::hex_lower(&digest)
    });

    for root in roots {
        if !root.is_dir() {
            continue;
        }
        let mut found: Option<(String, PathBuf)> = None;
        if let Some(ref key) = folder_key_upper {
            let folder = root.join(key);
            'search_upper: for kind in ["sleeve", "label"] {
                for ext in ["jpg", "jpeg", "png", "webp"] {
                    let p = folder.join(format!("{kind}.{ext}"));
                    if p.is_file() {
                        found = Some((format!("art-cache/{key}/{kind}.{ext}"), p));
                        break 'search_upper;
                    }
                }
            }
        }
        if found.is_none() {
            if let Some(ref full_key) = folder_key_full {
                'search_flat: for kind in ["sleeve", "label"] {
                    for ext in ["jpg", "jpeg", "png", "webp"] {
                        let p = root.join(format!("{full_key}_{kind}.{ext}"));
                        if p.is_file() {
                            found = Some((format!("art-cache/{full_key}_{kind}.{ext}"), p));
                            break 'search_flat;
                        }
                    }
                }
            }
        }
        if found.is_none() && !uid_hex.is_empty() {
            for ext in ["jpg", "jpeg", "png", "webp"] {
                let p = root.join(format!("{uid_hex}.{ext}"));
                if p.is_file() {
                    found = Some((format!("art-cache/{uid_hex}.{ext}"), p));
                    break;
                }
            }
        }
        if let Some((rel_path, local_path)) = found {
            let (sha, bytes) = if let Some(cached) = art_hash_cache.get(&local_path) {
                cached.clone()
            } else {
                let hashed = sha256_file(&local_path)?;
                art_hash_cache.insert(local_path.clone(), hashed.clone());
                hashed
            };
            return Ok(Some((rel_path, sha, bytes, local_path)));
        }
    }
    Ok(None)
}

fn resolve_source_path(db_path: &Path, raw_path: &str) -> PathBuf {
    let p = Path::new(raw_path);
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

fn parse_sha256_hex(hex: &str) -> Option<[u8; 32]> {
    let clean = hex.trim();
    if clean.len() != 64 {
        return None;
    }
    let mut out = [0u8; 32];
    for i in 0..32 {
        out[i] = u8::from_str_radix(&clean[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(out)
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

/// Reads a paginated, searchable read-only catalog snapshot from `db_path` (`NB-010`).
pub fn browse_library_readonly(
    db_path: &Path,
    device_name: &str,
    query: Option<&str>,
    playlist_id: Option<i64>,
    offset: usize,
    limit: usize,
) -> crate::protocol::LibraryBrowseResponse {
    use crate::protocol::{LibraryBrowsePlaylist, LibraryBrowseResponse, LibraryBrowseTrack};

    let mut resp = LibraryBrowseResponse {
        available: false,
        device_name: device_name.to_string(),
        ..Default::default()
    };
    if !db_path.is_file() {
        resp.error = Some(format!("No Crate library database found at {}", db_path.display()));
        return resp;
    }
    let conn = match Connection::open_with_flags(db_path, OpenFlags::SQLITE_OPEN_READ_ONLY) {
        Ok(c) => c,
        Err(e) => {
            resp.error = Some(format!("Cannot open library read-only: {e}"));
            return resp;
        }
    };
    resp.available = true;
    resp.total_tracks = conn
        .query_row(
            "SELECT count(*) FROM record WHERE state NOT IN ('hidden', 'removed')",
            [],
            |r| r.get::<_, i64>(0),
        )
        .ok()
        .and_then(|n| u64::try_from(n).ok())
        .unwrap_or(0);

    if let Ok(mut pst) = conn.prepare(
        "SELECT p.id, p.parent, coalesce(p.name, ''), coalesce(p.kind, 'list'),
                (SELECT count(*) FROM playlist_item i JOIN record r ON r.id = i.record
                 WHERE i.playlist = p.id AND r.state NOT IN ('hidden', 'removed'))
         FROM playlist p
         WHERE p.kind IN ('list', 'folder', 'smart')
         ORDER BY coalesce(p.parent, 0), p.sort_order, p.id",
    ) {
        if let Ok(rows) = pst.query_map([], |r| {
            Ok(LibraryBrowsePlaylist {
                id: r.get(0)?,
                parent_id: r.get(1)?,
                name: r.get(2)?,
                kind: r.get(3)?,
                track_count: usize::try_from(r.get::<_, i64>(4).unwrap_or(0)).unwrap_or(0),
            })
        }) {
            resp.playlists = rows.flatten().collect();
        }
    }

    let q_lower = query
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_ascii_lowercase());
    let capped_limit = limit.clamp(1, 250);

    let sql = if playlist_id.is_some() {
        "SELECT r.uid, coalesce(r.title, ''), coalesce(r.artist, ''), coalesce(r.album, ''),
                coalesce(r.genre, ''), r.bpm, coalesce(r.key_text, ''), r.duration_ms,
                r.rating, coalesce(p.rel_path, ''), coalesce(r.file_size, p.size, 0)
         FROM playlist_item i
         JOIN record r ON r.id = i.record
         LEFT JOIN record_path p ON p.record = r.id AND p.is_primary = 1
         WHERE i.playlist = ?1 AND r.state NOT IN ('hidden', 'removed')
         ORDER BY i.position, r.id"
    } else {
        "SELECT r.uid, coalesce(r.title, ''), coalesce(r.artist, ''), coalesce(r.album, ''),
                coalesce(r.genre, ''), r.bpm, coalesce(r.key_text, ''), r.duration_ms,
                r.rating, coalesce(p.rel_path, ''), coalesce(r.file_size, p.size, 0)
         FROM record r
         LEFT JOIN record_path p ON p.record = r.id AND p.is_primary = 1
         WHERE r.state NOT IN ('hidden', 'removed')
         ORDER BY r.artist COLLATE NOCASE, r.title COLLATE NOCASE, r.id"
    };

    let mut st = match conn.prepare(sql) {
        Ok(s) => s,
        Err(e) => {
            resp.error = Some(format!("Library browse query failed: {e}"));
            return resp;
        }
    };

    let mut matched = 0usize;
    let map_row = |row: &rusqlite::Row<'_>| -> rusqlite::Result<(String, LibraryBrowseTrack)> {
        let uid_bytes: Vec<u8> = row.get(0)?;
        let title: String = row.get(1)?;
        let artist: String = row.get(2)?;
        let album: String = row.get(3)?;
        let genre: String = row.get(4)?;
        let bpm: Option<f64> = row.get(5)?;
        let key: String = row.get(6)?;
        let duration_ms: Option<i64> = row.get(7)?;
        let rating: Option<i64> = row.get(8)?;
        let path: String = row.get(9)?;
        let size_i: i64 = row.get(10)?;
        let file_name = Path::new(&path)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(&path)
            .to_string();
        let hay = format!(
            "{} {} {} {} {} {}",
            title, artist, album, genre, key, file_name
        )
        .to_ascii_lowercase();
        Ok((
            hay,
            LibraryBrowseTrack {
                uid_hex: crate::hash::hex_lower(&uid_bytes),
                title,
                artist,
                album,
                genre,
                bpm,
                key,
                duration_s: duration_ms.map(|ms| ms as f64 / 1000.0),
                rating,
                file_name,
                size_bytes: u64::try_from(size_i).unwrap_or(0),
            },
        ))
    };

    let mut rows_vec = Vec::new();
    let mut collect_row = |item: (String, LibraryBrowseTrack)| {
        let (hay, track) = item;
        if let Some(ref needle) = q_lower {
            if !hay.contains(needle) {
                return;
            }
        }
        if matched >= offset && rows_vec.len() < capped_limit {
            rows_vec.push(track);
        }
        matched += 1;
    };

    if let Some(pid) = playlist_id {
        if let Ok(iter) = st.query_map([pid], map_row) {
            for item in iter.flatten() {
                collect_row(item);
            }
        }
    } else if let Ok(iter) = st.query_map([], map_row) {
        for item in iter.flatten() {
            collect_row(item);
        }
    }

    resp.total_matched = matched;
    resp.tracks = rows_vec;
    resp
}
