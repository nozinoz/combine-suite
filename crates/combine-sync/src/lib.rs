//! Core LAN library/gig sync protocol, UDP peer discovery, delta check, atomic streaming,
//! and direct Crate SQLite import for Combine Link and Combine Crate.

pub mod delta;
pub mod discovery;
pub mod hash;
pub mod protocol;
pub mod sqlite_import;
pub mod transfer;

pub use delta::compute_missing;
pub use discovery::{
    default_device_id, default_device_name, default_transfer_port, derive_pairing_code,
    BeaconPayload, DiscoveryConfig, DiscoveryHandle, PeerRegistry,
};
pub use hash::{atomic_write_verified, sanitize_rel_path, sha256_bytes, sha256_file};
pub use protocol::{
    format_bytes, DeltaReport, PeerDevice, SyncCueEntry, SyncError, SyncGigEntry, SyncGridEntry,
    SyncManifest, SyncPlaylistEntry, SyncScope, SyncTrackEntry, TransferPhase,
    DEFAULT_DISCOVERY_PORT, DEFAULT_MULTICAST_ADDR, DEFAULT_TRANSFER_PORT, PROTOCOL_VERSION,
    SERVICE_TYPE,
};
pub use sqlite_import::{
    build_manifest_from_library, import_manifest_to_library, write_ipc_refresh_signal,
    SqliteImportSummary,
};
pub use transfer::{
    send_manifest_and_files, HandshakeRequest, HandshakeResponse, IncomingTransferRequest,
    ServerTransferEvent, SyncServerConfig, SyncServerHandle, TransferCompleteResponse,
    TransferDecision,
};

#[cfg(test)]
mod tests {
    use super::*;
    use combine_library::api::{Column, ColumnSet, Dir, Filter, ListQuery, SortKey};
    use combine_library::LibraryService;
    use std::sync::atomic::Ordering;
    use std::collections::HashMap;
    use std::path::{Path, PathBuf};
    use std::sync::mpsc::channel;
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    fn scratch_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "combine-sync-test-{label}-{}-{nanos}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write_sample_audio(dir: &Path, name: &str, contents: &[u8]) -> (PathBuf, SyncTrackEntry) {
        let path = dir.join(name);
        if let Some(p) = path.parent() {
            std::fs::create_dir_all(p).unwrap();
        }
        std::fs::write(&path, contents).unwrap();
        let (sha256, size_bytes) = sha256_file(&path).unwrap();
        let uid_hex = sha256[..32].to_string();
        let file_name = path.file_name().unwrap().to_string_lossy().to_string();
        let entry = SyncTrackEntry {
            uid_hex,
            relative_path: name.replace('\\', "/"),
            file_name,
            size_bytes,
            mtime_ms: 1_700_000_000_000,
            sha256,
            title: format!("Title {name}"),
            artist: "Test Artist".to_string(),
            album: "Test Album".to_string(),
            genre: "House".to_string(),
            label: "Combine".to_string(),
            bpm: Some(126.0),
            key: "8A".to_string(),
            rating: Some(5),
            year: Some(2026),
            duration_s: Some(210.5),
            comment: "Sync test".to_string(),
            cues: vec![SyncCueEntry {
                kind: "cue".to_string(),
                slot: Some(1),
                name: "Drop".to_string(),
                pos_ms: 32_000.0,
                len_ms: None,
            }],
            grid: Some(SyncGridEntry {
                kind: "constant".to_string(),
                bpm: 126.0,
                offset_ms: 125.0,
                locked: true,
            }),
            artwork_rel_path: None,
            artwork_sha256: None,
            artwork_bytes: 0,
        };
        (path, entry)
    }

    #[test]
    fn manifest_roundtrip_and_summary() {
        let mut m = SyncManifest::new("dev-1", "Mini PC", "Crate", SyncScope::Gig);
        m.gig_names.push("Saturday Club".to_string());
        m.playlist_names = vec!["Warmup".into(), "Peak".into()];
        m.tracks.push(SyncTrackEntry {
            uid_hex: "00112233445566778899aabbccddeeff".into(),
            relative_path: "Warmup/track1.flac".into(),
            file_name: "track1.flac".into(),
            size_bytes: 1_048_576,
            sha256: "abc".into(),
            ..Default::default()
        });
        m.recompute_totals();

        assert_eq!(m.total_bytes, 1_048_576);
        assert_eq!(m.summary_text(), "1 Gig (\"Saturday Club\") + 2 Playlists");

        let json = serde_json::to_string(&m).unwrap();
        let decoded: SyncManifest = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded, m);
    }

    #[test]
    fn delta_check_detects_missing_and_present_files() {
        let root = scratch_dir("delta");
        let src = root.join("src");
        let dest = root.join("dest");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::create_dir_all(&dest).unwrap();

        let (_, t1) = write_sample_audio(&src, "track_one.mp3", b"FAKE-MP3-PAYLOAD-ONE");
        let (_, t2) = write_sample_audio(&src, "sub/track_two.flac", b"FAKE-FLAC-PAYLOAD-TWO");
        // Place t1 already at dest with matching contents.
        std::fs::write(dest.join("track_one.mp3"), b"FAKE-MP3-PAYLOAD-ONE").unwrap();

        let mut manifest = SyncManifest::new("mini", "Mini PC", "Crate", SyncScope::WholeLibrary);
        manifest.tracks = vec![t1.clone(), t2.clone()];
        manifest.recompute_totals();

        let report = compute_missing(&manifest, &dest, None).unwrap();
        assert_eq!(report.total_tracks, 2);
        assert_eq!(report.present_count(), 1);
        assert_eq!(report.missing_count(), 1);
        assert_eq!(report.missing_tracks[0].relative_path, "sub/track_two.flac");
        assert_eq!(report.missing_bytes, t2.size_bytes);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn sanitize_rejects_traversal_and_atomic_write_never_corrupts_live_files() {
        assert!(sanitize_rel_path("../secret.mp3").is_err());
        assert!(sanitize_rel_path("C:\\Windows\\system.wav").is_err());
        assert!(sanitize_rel_path("/rooted.flac").is_err());
        assert_eq!(
            sanitize_rel_path("Artist\\Track.mp3").unwrap(),
            PathBuf::from("Artist").join("Track.mp3")
        );

        let root = scratch_dir("atomic");
        let target = root.join("live.mp3");
        std::fs::write(&target, b"ORIGINAL-LIVE-AUDIO").unwrap();
        let live_sha = sha256_bytes(b"DIFFERENT-PAYLOAD");

        // Refuse overwriting an existing differing file.
        let mut reader = &b"DIFFERENT-PAYLOAD"[..];
        let res = atomic_write_verified(&target, 17, &live_sha, &mut reader);
        assert!(res.is_err());
        assert_eq!(std::fs::read(&target).unwrap(), b"ORIGINAL-LIVE-AUDIO");

        // Hash mismatch cleans up .tmp and creates nothing.
        let target2 = root.join("new_track.mp3");
        let mut bad_reader = &b"CORRUPT-DATA"[..];
        let res2 = atomic_write_verified(&target2, 12, "0000", &mut bad_reader);
        assert!(matches!(res2, Err(SyncError::HashMismatch { .. })));
        assert!(!target2.exists());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn discovery_loopback_beacon_registers_peer() {
        let reg_a = PeerRegistry::new();
        let reg_b = PeerRegistry::new();

        let cfg_a =
            DiscoveryConfig::loopback_test("dev-a", "Mini PC", vec!["Crate".into()], 47422);
        cfg_a.track_count.store(3311, Ordering::Relaxed);
        let cfg_b =
            DiscoveryConfig::loopback_test("dev-b", "YOGA", vec!["DECKS".into()], 47423);

        let mut handle_a = DiscoveryHandle::start(cfg_a, reg_a.clone()).unwrap();
        let mut handle_b = DiscoveryHandle::start(cfg_b, reg_b.clone()).unwrap();

        handle_a.add_target(handle_b.local_addr());

        let mut found = None;
        for _ in 0..30 {
            let peers = reg_b.online_peers(5_000, crate::protocol::now_ms());
            if let Some(p) = peers.into_iter().find(|p| p.device_id == "dev-a") {
                found = Some(p);
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }

        let peer = found.expect("dev-b should discover dev-a via UDP loopback beacon");
        assert_eq!(peer.name, "Mini PC");
        assert_eq!(peer.display_label(), "Mini PC (Crate)");
        assert_eq!(peer.track_count, 3311);
        assert_eq!(peer.sync_port, 47422);

        handle_a.stop();
        handle_b.stop();
    }

    #[test]
    fn loopback_transfer_with_prompt_and_scratch_sqlite_import() {
        let root = scratch_dir("loopback-e2e");
        let sender_dir = root.join("sender_audio");
        let receiver_dir = root.join("receiver_incoming");
        let db_dir = root.join("receiver_crate_db");
        std::fs::create_dir_all(&sender_dir).unwrap();
        std::fs::create_dir_all(&receiver_dir).unwrap();
        std::fs::create_dir_all(&db_dir).unwrap();

        let (p1, t1) = write_sample_audio(&sender_dir, "warmup/alpha.wav", b"WAV-ALPHA-BYTES-001");
        let (p2, t2) = write_sample_audio(&sender_dir, "peak/beta.flac", b"FLAC-BETA-BYTES-002");

        // Pre-populate t1 at receiver to verify delta skip!
        std::fs::create_dir_all(receiver_dir.join("warmup")).unwrap();
        std::fs::write(receiver_dir.join("warmup/alpha.wav"), b"WAV-ALPHA-BYTES-001").unwrap();

        let mut manifest = SyncManifest::new("mini-pc", "Mini PC", "Crate", SyncScope::Gig);
        manifest.gig_names.push("Saturday Club".into());
        manifest.playlist_names.push("Peak Hour".into());
        manifest.tracks = vec![t1.clone(), t2.clone()];
        manifest.playlists = vec![SyncPlaylistEntry {
            name: "Peak Hour".into(),
            kind: "list".into(),
            track_uids: vec![t1.uid_hex.clone(), t2.uid_hex.clone()],
        }];
        manifest.gigs = vec![SyncGigEntry {
            name: "Saturday Club".into(),
            date: Some("2026-12-06".into()),
            venue: "Club".into(),
            notes: "Headliner".into(),
            track_uids: vec![t1.uid_hex.clone(), t2.uid_hex.clone()],
        }];
        manifest.recompute_totals();

        let mut source_files = HashMap::new();
        source_files.insert(t1.relative_path.clone(), p1);
        source_files.insert(t2.relative_path.clone(), p2);

        let db_path = db_dir.join("library.db");
        let sess_path = db_dir.join("session.db");

        let (prompt_tx, prompt_rx) = channel();
        let (event_tx, event_rx) = channel();

        let mut server = SyncServerHandle::start(
            SyncServerConfig {
                bind_addr: "127.0.0.1:0".parse().unwrap(),
                default_dest_dir: receiver_dir.clone(),
                library_db_path: Some(db_path.clone()),
                session_db_path: Some(sess_path.clone()),
                accept_timeout: Duration::from_secs(10),
            },
            prompt_tx,
            Some(event_tx),
        )
        .unwrap();

        let dest_for_prompt = receiver_dir.clone();
        let responder = std::thread::spawn(move || {
            let req = prompt_rx
                .recv_timeout(Duration::from_secs(5))
                .expect("receiver prompt should arrive");
            assert_eq!(req.delta_preview.present_count(), 1);
            assert_eq!(req.delta_preview.missing_count(), 1);
            req.accept(dest_for_prompt, true);
        });

        let mut phases = Vec::new();
        let complete = send_manifest_and_files(
            server.local_addr(),
            &manifest,
            &source_files,
            Some("123456"),
            &mut |p| phases.push(p),
        )
        .unwrap();

        responder.join().unwrap();
        server.stop();

        // Only the 1 missing file (peak/beta.flac) should have been streamed.
        assert_eq!(complete.files_written, 1);
        assert_eq!(complete.imported_created, 2);
        assert_eq!(complete.playlists_created, 2); // Peak Hour + Saturday Club
        assert_eq!(complete.gigs_recorded, 1);
        assert!(receiver_dir.join("peak/beta.flac").is_file());
        assert_eq!(
            std::fs::read(receiver_dir.join("peak/beta.flac")).unwrap(),
            b"FLAC-BETA-BYTES-002"
        );
        assert!(phases
            .iter()
            .any(|p| matches!(p, TransferPhase::WaitingForAcceptance)));
        assert!(phases
            .iter()
            .any(|p| matches!(p, TransferPhase::Completed { .. })));

        // Verify IPC refresh signal was written.
        assert!(db_dir.join("sync/link-import.json").is_file());

        // Verify scratch SQLite DB contents using combine_library::LibraryService.
        let (service, handle) = LibraryService::start(&db_path, &sess_path).unwrap();
        let page = handle
            .list_page(ListQuery {
                sort: SortKey::Title,
                dir: Dir::Asc,
                after: None,
                limit: Some(50),
                filter: Filter::default(),
                columns: ColumnSet(vec![Column::Title, Column::Path, Column::Cues]),
            })
            .unwrap();
        assert_eq!(page.rows.len(), 2);
        assert_eq!(page.rows[0].cues, Some(1));

        let tree = handle.playlist_tree().unwrap();
        assert!(tree.iter().any(|p| p.name == "Peak Hour" && p.items == 2));
        assert!(tree.iter().any(|p| p.name == "Saturday Club" && p.items == 2));

        let _ = handle.close();
        service.join();

        // Drain server events sanity check.
        let events: Vec<_> = event_rx.try_iter().collect();
        assert!(events
            .iter()
            .any(|e| matches!(e, ServerTransferEvent::Completed { .. })));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn declined_transfer_writes_no_files_and_returns_declined() {
        let root = scratch_dir("declined");
        let sender_dir = root.join("src");
        let receiver_dir = root.join("dst");
        std::fs::create_dir_all(&sender_dir).unwrap();
        std::fs::create_dir_all(&receiver_dir).unwrap();

        let (p1, t1) = write_sample_audio(&sender_dir, "song.mp3", b"DATA");
        let mut manifest = SyncManifest::new("mini", "Mini PC", "Crate", SyncScope::Tracks);
        manifest.tracks = vec![t1.clone()];
        manifest.recompute_totals();

        let mut source_files = HashMap::new();
        source_files.insert(t1.relative_path.clone(), p1);

        let (prompt_tx, prompt_rx) = channel();
        let mut server = SyncServerHandle::start(
            SyncServerConfig {
                bind_addr: "127.0.0.1:0".parse().unwrap(),
                default_dest_dir: receiver_dir.clone(),
                library_db_path: None,
                session_db_path: None,
                accept_timeout: Duration::from_secs(5),
            },
            prompt_tx,
            None,
        )
        .unwrap();

        let responder = std::thread::spawn(move || {
            let req = prompt_rx.recv_timeout(Duration::from_secs(5)).unwrap();
            req.decline("User busy on stage");
        });

        let mut phases = Vec::new();
        let err = send_manifest_and_files(
            server.local_addr(),
            &manifest,
            &source_files,
            None,
            &mut |p| phases.push(p),
        )
        .unwrap_err();

        responder.join().unwrap();
        server.stop();

        assert!(matches!(err, SyncError::Declined(_)));
        assert!(!receiver_dir.join("song.mp3").exists());
        assert!(phases
            .iter()
            .any(|p| matches!(p, TransferPhase::Declined { .. })));

        let _ = std::fs::remove_dir_all(&root);
    }
}
