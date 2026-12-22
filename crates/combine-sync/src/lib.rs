//! Core LAN library/gig sync protocol, UDP peer discovery, delta check, atomic streaming,
//! and direct Crate SQLite import for Combine Link and Combine Crate.

pub mod delta;
pub mod discovery;
pub mod hash;
pub mod prolink;
pub mod protocol;
pub mod security;
pub mod sqlite_import;
pub mod stage_link;
pub mod transfer;
pub mod ws_guest;

pub use combine_api::audiolink::AudioLinkRole;
pub use delta::compute_missing;
pub use discovery::{
    decode_mdns_service_packet, default_device_id, default_device_name, default_transfer_port,
    derive_pairing_code, encode_mdns_service_announcement, encode_mdns_service_query,
    BeaconPayload, DiscoveryConfig, DiscoveryHandle, MdnsDecodedPacket, PeerRegistry,
    DEFAULT_MDNS_ADDR, DEFAULT_MDNS_PORT,
};
pub use hash::{atomic_write_verified, sanitize_rel_path, sha256_bytes, sha256_file};
pub use prolink::{
    decode_prolink_packet, pitch_percent_to_raw, query_dbserver_track_metadata,
    raw_to_pitch_percent, read_dbserver_message, write_dbserver_message, CdjTrackMetadata,
    DbMediaSlot, DbServerField, DbServerMessage, DbServerMockResponder, DbServerPortQuery,
    ProlinkBeatPacket, ProlinkConfig, ProlinkEmulatorPlayer, ProlinkHandle, ProlinkKeepalivePacket,
    ProlinkPacket, ProlinkPeer, ProlinkPeerTable, ProlinkRole, ProlinkStatus, ProlinkStatusPacket,
    ProlinkSyncMachine, ProlinkTickOutput, ProlinkTransport, DBSERVER_MAGIC,
    DEFAULT_DBSERVER_DISCOVERY_PORT, DEFAULT_PROLINK_BEAT_PORT, DEFAULT_PROLINK_KEEPALIVE_PORT,
    DEFAULT_PROLINK_STATUS_PORT, PROLINK_MAGIC,
};
pub use protocol::{
    format_bytes, DeltaReport, LibraryBrowsePlaylist, LibraryBrowseResponse, LibraryBrowseTrack,
    LibraryPullOfferRequest, LibraryPullOfferResponse, PeerDevice, SyncConflict, SyncCueEntry,
    SyncDelta, SyncDeltaExchangeResponse, SyncDeltaMergeReport, SyncDeltaPolicy, SyncEditOrigin,
    SyncError, SyncFieldId, SyncFieldPatch, SyncFieldValue, SyncGigEntry, SyncGridEntry,
    SyncManifest, SyncPlaylistEntry, SyncPlaylistNode, SyncScope, SyncTrackDelta, SyncTrackEntry,
    TransferPhase, DEFAULT_DISCOVERY_PORT, DEFAULT_MULTICAST_ADDR, DEFAULT_TRANSFER_PORT,
    PROTOCOL_VERSION, SERVICE_TYPE,
};
pub use security::{
    constant_time_eq, is_private_lan_or_loopback, sanitize_network_error, sanitize_text_field,
    validate_http_origin, SlidingRateLimiter,
};
pub use sqlite_import::{
    apply_local_field_edits, apply_sync_delta_to_library, browse_library_readonly,
    build_manifest_from_library, build_sync_delta_from_library, clear_sync_conflict,
    count_library_tracks, import_manifest_to_library, read_ipc_refresh_signal,
    read_sync_conflicts, resolve_sync_conflict, resolve_track_audio_path_readonly,
    write_ipc_refresh_signal, IpcRefreshSignal, SqliteImportSummary, SyncConflictResolution,
};
pub use stage_link::{
    audiolink_role_str, parse_audiolink_role, run_stage_link_preflight, ClockBeaconPacket,
    ClockDriftEstimator, StageAudioConfig, StageAudioJitterBuffer, StageAudioJitterStats,
    StageAudioPacket, StageAudioPacketHeader, StageAudioStreamHandle, StageClockConfig,
    StageClockHandle, StageClockPeerInfo, StageClockStatus, StageLinkPreflightReport,
    StageSampleFormat, DEFAULT_STAGE_AUDIO_PORT, DEFAULT_STAGE_CLOCK_MULTICAST,
    DEFAULT_STAGE_CLOCK_PORT,
};
pub use transfer::{
    exchange_sync_delta, fetch_remote_library, fetch_remote_track_preview,
    fetch_sender_offer_manifest, pull_from_sender_offer, request_remote_pull_offer,
    send_manifest_and_files, send_pull_offer_notice, HandshakeRequest, HandshakeResponse,
    IncomingTransferRequest, OfferServerHandle, PairingPolicy, PullOfferNotice, PullOfferOptions,
    RemoteTrackPreview, ServerTransferEvent, SyncServerConfig, SyncServerHandle,
    TransferCompleteResponse, TransferDecision, MAX_CONTROL_BODY_BYTES, MAX_MANIFEST_BYTES,
    MAX_TRANSFER_FILE_BYTES,
};
pub use ws_guest::{
    CompanionSnapshot, GuestQueueEntry, GuestRequestStatus, NowPlayingTrack, WsGuestServerConfig,
    WsGuestServerHandle, WsLoopbackClient, DEFAULT_WS_GUEST_PORT,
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
                anchors: Vec::new(),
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

    #[test]
    fn two_servers_whole_library_playlists_and_delta_skip_end_to_end() {
        let root = scratch_dir("two-servers-e2e");
        let sender_audio = root.join("sender_audio");
        let sender_db_dir = root.join("sender_db");
        let receiver_dest = root.join("receiver_incoming");
        let receiver_db_dir = root.join("receiver_db");
        std::fs::create_dir_all(&sender_audio).unwrap();
        std::fs::create_dir_all(&sender_db_dir).unwrap();
        std::fs::create_dir_all(&receiver_dest).unwrap();
        std::fs::create_dir_all(&receiver_db_dir).unwrap();

        let (p1, t1) = write_sample_audio(&sender_audio, "track_a.wav", b"AUDIO-A-1111");
        let (p2, t2) = write_sample_audio(&sender_audio, "track_b.flac", b"AUDIO-B-2222");
        let (p3, t3) = write_sample_audio(&sender_audio, "track_c.mp3", b"AUDIO-C-3333");

        // Populate sender's Crate SQLite library with all 3 tracks and 2 playlists.
        let s_db = sender_db_dir.join("library.db");
        let s_sess = sender_db_dir.join("session.db");
        let (s_service, s_handle) = LibraryService::start(&s_db, &s_sess).unwrap();
        let run = s_handle
            .begin_import(combine_library::Role::Prep, "Seed", "Local")
            .unwrap();
        let mut import_recs = Vec::new();
        for (p, t) in [(&p1, &t1), (&p2, &t2), (&p3, &t3)] {
            import_recs.push(combine_library::api::ImportRecord {
                title: t.title.clone(),
                artist: t.artist.clone(),
                bpm: t.bpm,
                key: t.key.clone(),
                path: p.to_string_lossy().to_string(),
                ..Default::default()
            });
        }
        s_handle
            .import_records(combine_library::Role::Prep, run, import_recs)
            .unwrap();
        let uid1 = s_handle
            .find_by_path(&p1.to_string_lossy())
            .unwrap()
            .unwrap();
        let uid2 = s_handle
            .find_by_path(&p2.to_string_lossy())
            .unwrap()
            .unwrap();
        let uid3 = s_handle
            .find_by_path(&p3.to_string_lossy())
            .unwrap()
            .unwrap();
        let pl_warmup = s_handle
            .create_playlist_in_run(
                combine_library::Role::Prep,
                Some(run),
                None,
                "Warmup Set",
                combine_library::api::PlaylistKind::List,
                None,
            )
            .unwrap();
        s_handle
            .add_playlist_items_in_run(
                combine_library::Role::Prep,
                Some(run),
                pl_warmup,
                vec![uid1, uid2],
            )
            .unwrap();
        let pl_peak = s_handle
            .create_playlist_in_run(
                combine_library::Role::Prep,
                Some(run),
                None,
                "Peak Set",
                combine_library::api::PlaylistKind::List,
                None,
            )
            .unwrap();
        s_handle
            .add_playlist_items_in_run(
                combine_library::Role::Prep,
                Some(run),
                pl_peak,
                vec![uid2, uid3],
            )
            .unwrap();
        s_handle
            .finish_import(combine_library::Role::Prep, run, "{}")
            .unwrap();
        let _ = s_handle.close();
        s_service.join();

        // Start two localhost servers (Sender-side standby + Receiver).
        let (s_prompt_tx, _s_prompt_rx) = channel();
        let mut sender_server = SyncServerHandle::start(
            SyncServerConfig {
                bind_addr: "127.0.0.1:0".parse().unwrap(),
                default_dest_dir: sender_audio.clone(),
                library_db_path: Some(s_db.clone()),
                session_db_path: Some(s_sess),
                accept_timeout: Duration::from_secs(5),
            },
            s_prompt_tx,
            None,
        )
        .unwrap();

        let r_db = receiver_db_dir.join("library.db");
        let r_sess = receiver_db_dir.join("session.db");
        let (r_prompt_tx, r_prompt_rx) = channel();
        let mut receiver_server = SyncServerHandle::start(
            SyncServerConfig {
                bind_addr: "127.0.0.1:0".parse().unwrap(),
                default_dest_dir: receiver_dest.clone(),
                library_db_path: Some(r_db.clone()),
                session_db_path: Some(r_sess.clone()),
                accept_timeout: Duration::from_secs(5),
            },
            r_prompt_tx,
            None,
        )
        .unwrap();

        let dest_clone = receiver_dest.clone();
        let auto_acceptor = std::thread::spawn(move || {
            for _ in 0..2 {
                let req = r_prompt_rx.recv_timeout(Duration::from_secs(5)).unwrap();
                req.accept(dest_clone.clone(), true);
            }
        });

        // Transfer 1: Playlists scope ("Warmup Set" -> 2 tracks).
        let (pl_manifest, pl_files) = build_manifest_from_library(
            &s_db,
            "mini-pc",
            "Mini PC",
            "Crate",
            SyncScope::Playlists,
            &[pl_warmup],
            &[],
            None,
        )
        .unwrap();
        assert_eq!(pl_manifest.tracks.len(), 2);
        let res1 = send_manifest_and_files(
            receiver_server.local_addr(),
            &pl_manifest,
            &pl_files,
            None,
            &mut |_| {},
        )
        .unwrap();
        assert_eq!(res1.files_written, 2);
        assert_eq!(res1.imported_created, 2);
        assert_eq!(res1.playlists_created, 1);

        // Transfer 2: WholeLibrary scope (all 3 tracks) -> delta check must skip the 2 identical
        // files already on receiver and stream ONLY the 1 missing track (`track_c.mp3`).
        let (all_manifest, all_files) = build_manifest_from_library(
            &s_db,
            "mini-pc",
            "Mini PC",
            "Crate",
            SyncScope::WholeLibrary,
            &[],
            &[],
            None,
        )
        .unwrap();
        assert_eq!(all_manifest.tracks.len(), 3);
        let res2 = send_manifest_and_files(
            receiver_server.local_addr(),
            &all_manifest,
            &all_files,
            None,
            &mut |_| {},
        )
        .unwrap();
        assert_eq!(res2.files_written, 1);
        assert_eq!(res2.imported_created, 1);
        assert_eq!(res2.imported_existing, 2);
        assert_eq!(res2.playlists_created, 1); // Peak Set added; Warmup Set reused

        auto_acceptor.join().unwrap();
        sender_server.stop();
        receiver_server.stop();

        // Verify receiver library has all 3 tracks and both playlists, plus IPC refresh signal.
        let (r_service, r_handle) = LibraryService::start(&r_db, &r_sess).unwrap();
        assert_eq!(r_handle.status().unwrap().records, 3);
        let tree = r_handle.playlist_tree().unwrap();
        assert!(tree.iter().any(|p| p.name == "Warmup Set" && p.items == 2));
        assert!(tree.iter().any(|p| p.name == "Peak Set" && p.items == 2));
        let _ = r_handle.close();
        r_service.join();

        assert!(receiver_db_dir.join("sync/link-import.json").is_file());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn two_servers_gig_scope_from_library_and_delta_skip_idempotent_resync() {
        let root = scratch_dir("gig-e2e");
        let sender_audio = root.join("sender_audio");
        let sender_db_dir = root.join("sender_db");
        let receiver_dest = root.join("receiver_incoming");
        let receiver_db_dir = root.join("receiver_db");
        std::fs::create_dir_all(&sender_audio).unwrap();
        std::fs::create_dir_all(&sender_db_dir).unwrap();
        std::fs::create_dir_all(&receiver_dest).unwrap();
        std::fs::create_dir_all(&receiver_db_dir).unwrap();

        let (p1, t1) = write_sample_audio(&sender_audio, "gig_open.wav", b"GIG-OPEN-AUDIO-111");
        let (p2, t2) = write_sample_audio(&sender_audio, "gig_peak.flac", b"GIG-PEAK-AUDIO-222");

        let s_db = sender_db_dir.join("library.db");
        let s_sess = sender_db_dir.join("session.db");
        let (s_service, s_handle) = LibraryService::start(&s_db, &s_sess).unwrap();
        let run = s_handle
            .begin_import(combine_library::Role::Prep, "Gig Seed", "Local")
            .unwrap();
        s_handle
            .import_records(
                combine_library::Role::Prep,
                run,
                vec![
                    combine_library::api::ImportRecord {
                        title: t1.title.clone(),
                        artist: t1.artist.clone(),
                        bpm: t1.bpm,
                        key: t1.key.clone(),
                        path: p1.to_string_lossy().to_string(),
                        ..Default::default()
                    },
                    combine_library::api::ImportRecord {
                        title: t2.title.clone(),
                        artist: t2.artist.clone(),
                        bpm: t2.bpm,
                        key: t2.key.clone(),
                        path: p2.to_string_lossy().to_string(),
                        ..Default::default()
                    },
                ],
            )
            .unwrap();
        let uid1 = s_handle.find_by_path(&p1.to_string_lossy()).unwrap().unwrap();
        let uid2 = s_handle.find_by_path(&p2.to_string_lossy()).unwrap().unwrap();
        let uid1_hex = crate::hash::hex_lower(&uid1);
        let uid2_hex = crate::hash::hex_lower(&uid2);
        s_handle
            .finish_import(combine_library::Role::Prep, run, "{}")
            .unwrap();
        let _ = s_handle.close();
        s_service.join();

        let (s_prompt_tx, _s_prompt_rx) = channel();
        let mut sender_server = SyncServerHandle::start(
            SyncServerConfig {
                bind_addr: "127.0.0.1:0".parse().unwrap(),
                default_dest_dir: sender_audio.clone(),
                library_db_path: Some(s_db.clone()),
                session_db_path: Some(s_sess),
                accept_timeout: Duration::from_secs(5),
            },
            s_prompt_tx,
            None,
        )
        .unwrap();

        let r_db = receiver_db_dir.join("library.db");
        let r_sess = receiver_db_dir.join("session.db");
        let (r_prompt_tx, r_prompt_rx) = channel();
        let mut receiver_server = SyncServerHandle::start(
            SyncServerConfig {
                bind_addr: "127.0.0.1:0".parse().unwrap(),
                default_dest_dir: receiver_dest.clone(),
                library_db_path: Some(r_db.clone()),
                session_db_path: Some(r_sess.clone()),
                accept_timeout: Duration::from_secs(5),
            },
            r_prompt_tx,
            None,
        )
        .unwrap();

        let dest_clone = receiver_dest.clone();
        let acceptor = std::thread::spawn(move || {
            for _ in 0..2 {
                let req = r_prompt_rx.recv_timeout(Duration::from_secs(5)).unwrap();
                req.accept(dest_clone.clone(), true);
            }
        });

        let gig_entry = SyncGigEntry {
            name: "Warehouse Afterhours".into(),
            date: Some("2026-12-07".into()),
            venue: "Warehouse".into(),
            notes: "Headliner set".into(),
            track_uids: vec![uid1_hex, uid2_hex],
        };
        let (gig_manifest, gig_files) = build_manifest_from_library(
            &s_db,
            "mini-pc",
            "Mini PC",
            "Crate",
            SyncScope::Gig,
            &[],
            &[gig_entry],
            None,
        )
        .unwrap();
        assert_eq!(gig_manifest.tracks.len(), 2);
        assert_eq!(gig_manifest.gigs.len(), 1);

        // First transfer streams both files and records 1 gig + 1 playlist.
        let res1 = send_manifest_and_files(
            receiver_server.local_addr(),
            &gig_manifest,
            &gig_files,
            None,
            &mut |_| {},
        )
        .unwrap();
        assert_eq!(res1.files_written, 2);
        assert_eq!(res1.imported_created, 2);
        assert_eq!(res1.gigs_recorded, 1);

        // Second identical Gig transfer skips all audio payloads and stays idempotent in SQLite.
        let res2 = send_manifest_and_files(
            receiver_server.local_addr(),
            &gig_manifest,
            &gig_files,
            None,
            &mut |_| {},
        )
        .unwrap();
        assert_eq!(res2.files_written, 0);
        assert_eq!(res2.imported_created, 0);
        assert_eq!(res2.imported_existing, 2);
        assert_eq!(res2.gigs_recorded, 0);

        acceptor.join().unwrap();
        sender_server.stop();
        receiver_server.stop();

        let sig = read_ipc_refresh_signal(&receiver_db_dir).expect("IPC signal must exist");
        assert_eq!(sig.scope, SyncScope::Gig);
        assert_eq!(sig.sender_name, "Mini PC");

        let conn = rusqlite::Connection::open(&r_db).unwrap();
        let gig_count: i64 = conn
            .query_row("SELECT count(*) FROM gig WHERE name = 'Warehouse Afterhours'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(gig_count, 1);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn corrupt_stream_hash_mismatch_cleans_up_tmp_and_keeps_dest_clean() {
        let root = scratch_dir("corrupt-stream");
        let sender_dir = root.join("src");
        let receiver_dir = root.join("dst");
        std::fs::create_dir_all(&sender_dir).unwrap();
        std::fs::create_dir_all(&receiver_dir).unwrap();

        let (p1, mut t1) = write_sample_audio(&sender_dir, "bad.flac", b"ACTUAL-BYTES-123");
        // Corrupt the expected SHA-256 in the manifest so server rejects the stream.
        t1.sha256 = "ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff".into();

        let mut manifest = SyncManifest::new("mini", "Mini PC", "Crate", SyncScope::Tracks);
        manifest.tracks = vec![t1.clone()];
        manifest.recompute_totals();

        let mut source_files = HashMap::new();
        source_files.insert(t1.relative_path.clone(), p1);

        let (prompt_tx, prompt_rx) = channel();
        let (event_tx, event_rx) = channel();
        let mut server = SyncServerHandle::start(
            SyncServerConfig {
                bind_addr: "127.0.0.1:0".parse().unwrap(),
                default_dest_dir: receiver_dir.clone(),
                library_db_path: None,
                session_db_path: None,
                accept_timeout: Duration::from_secs(5),
            },
            prompt_tx,
            Some(event_tx),
        )
        .unwrap();

        let dst_clone = receiver_dir.clone();
        let responder = std::thread::spawn(move || {
            let req = prompt_rx.recv_timeout(Duration::from_secs(5)).unwrap();
            req.accept(dst_clone, false);
        });

        let err = send_manifest_and_files(
            server.local_addr(),
            &manifest,
            &source_files,
            None,
            &mut |_| {},
        )
        .unwrap_err();
        responder.join().unwrap();
        server.stop();

        assert!(matches!(err, SyncError::Protocol(_)));
        assert!(!receiver_dir.join("bad.flac").exists());
        let leftover_entries: Vec<_> = std::fs::read_dir(&receiver_dir).unwrap().collect();
        assert!(leftover_entries.is_empty(), "no .tmp files should remain");
        let events: Vec<_> = event_rx.try_iter().collect();
        assert!(events
            .iter()
            .any(|e| matches!(e, ServerTransferEvent::Failed { .. })));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn server_exposes_health_and_peers_endpoints_and_live_dest_update() {
        use std::io::{Read, Write};
        use std::net::TcpStream;

        let root = scratch_dir("http-endpoints");
        let dest1 = root.join("dest1");
        let dest2 = root.join("dest2");
        std::fs::create_dir_all(&dest1).unwrap();
        std::fs::create_dir_all(&dest2).unwrap();

        let reg = PeerRegistry::new();
        reg.upsert_manual(PeerDevice {
            device_id: "peer-1".into(),
            name: "Studio".into(),
            apps: vec!["Crate".into()],
            addr: "192.168.1.50".into(),
            sync_port: 47422,
            protocol_version: PROTOCOL_VERSION,
            track_count: 100,
            last_seen_ms: crate::protocol::now_ms(),
            online: true,
            trusted: true,
            pairing_code: Some("123456".into()),
        });

        let (prompt_tx, _prompt_rx) = channel();
        let mut server = SyncServerHandle::start_with_registry(
            SyncServerConfig {
                bind_addr: "127.0.0.1:0".parse().unwrap(),
                default_dest_dir: dest1,
                library_db_path: None,
                session_db_path: None,
                accept_timeout: Duration::from_secs(5),
            },
            prompt_tx,
            None,
            Some(reg),
        )
        .unwrap();

        server.set_default_dest_dir(dest2.clone());
        let addr = server.local_addr();

        let mut s = TcpStream::connect(addr).unwrap();
        s.write_all(b"GET /v1/health HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
            .unwrap();
        let mut raw = String::new();
        s.read_to_string(&mut raw).unwrap();
        assert!(raw.contains("200 OK"));
        assert!(raw.contains("\"online_peers\":1"));
        assert!(raw.contains("dest2"));

        let mut s2 = TcpStream::connect(addr).unwrap();
        s2.write_all(b"GET /v1/peers HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
            .unwrap();
        let mut raw2 = String::new();
        s2.read_to_string(&mut raw2).unwrap();
        assert!(raw2.contains("200 OK"));
        assert!(raw2.contains("Studio"));

        server.stop();
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn serde_backwards_compatibility_accepts_legacy_manifest_and_delta_json() {
        let legacy_manifest = r#"{
            "protocol_version": 1,
            "transfer_id": "tx-legacy",
            "sender_device_id": "dev-old",
            "sender_name": "Old Mac",
            "sender_app": "Crate",
            "scope": "WholeLibrary",
            "scope_label": "Whole Library",
            "gig_names": [],
            "playlist_names": ["OldList"],
            "tracks": [{
                "uid_hex": "00112233445566778899aabbccddeeff",
                "relative_path": "old.wav",
                "file_name": "old.wav",
                "size_bytes": 123,
                "mtime_ms": 1000,
                "sha256": "deadbeef",
                "title": "Old",
                "artist": "DJ",
                "album": "",
                "genre": "",
                "label": "",
                "bpm": 124.0,
                "key": "8A",
                "rating": null,
                "year": null,
                "duration_s": null,
                "comment": "",
                "cues": [],
                "grid": {"kind": "constant", "bpm": 124.0, "offset_ms": 10.0, "locked": false},
                "artwork_rel_path": null,
                "artwork_sha256": null,
                "artwork_bytes": 0
            }],
            "playlists": [{"name": "OldList", "kind": "list", "track_uids": ["00112233445566778899aabbccddeeff"]}],
            "gigs": [],
            "total_bytes": 123,
            "created_at_ms": 1000
        }"#;
        let decoded: SyncManifest = serde_json::from_str(legacy_manifest).unwrap();
        assert!(decoded.playlist_tree.is_empty());
        assert_eq!(
            decoded.tracks[0].grid.as_ref().unwrap().anchors,
            Vec::<(i64, f64)>::new()
        );

        let legacy_delta = r#"{"total_tracks":1,"missing_tracks":[],"present_tracks":[],"missing_bytes":0,"total_bytes":123}"#;
        let d: DeltaReport = serde_json::from_str(legacy_delta).unwrap();
        assert!(d.missing_artwork_paths.is_empty());
        assert_eq!(d.missing_artwork_bytes, 0);
    }

    #[test]
    fn whole_library_captures_folders_smart_gigs_artwork_anchors_and_fast_hash_reuse() {
        use combine_library::api::{ImportGrid, ImportRecord, PlaylistKind};
        use combine_library::Role;
        use sha2::{Digest, Sha256};

        let root = scratch_dir("whole-lib-item6");
        let audio_dir = root.join("music/ClubAlbum");
        let sender_db_dir = root.join("sender_db");
        let receiver_dest = root.join("receiver_dest");
        let receiver_db_dir = root.join("receiver_db");
        std::fs::create_dir_all(&audio_dir).unwrap();
        std::fs::create_dir_all(&sender_db_dir).unwrap();
        std::fs::create_dir_all(&receiver_dest).unwrap();
        std::fs::create_dir_all(&receiver_db_dir).unwrap();

        let p1 = audio_dir.join("anthem.wav");
        let p2 = audio_dir.join("bside.flac");
        std::fs::write(&p1, b"ANTHEM-AUDIO-DATA-001").unwrap();
        std::fs::write(&p2, b"BSIDE-AUDIO-DATA-0002").unwrap();
        let (real_sha1, size1) = sha256_file(&p1).unwrap();

        // Seed art-cache inside sender_db/art-cache/<8-byte-upper-key>/sleeve.jpg
        let dir_digest = Sha256::digest(audio_dir.to_string_lossy().to_lowercase().as_bytes());
        let folder_key: String = dir_digest.iter().take(8).map(|b| format!("{b:02X}")).collect();
        let art_file = sender_db_dir
            .join("art-cache")
            .join(&folder_key)
            .join("sleeve.jpg");
        std::fs::create_dir_all(art_file.parent().unwrap()).unwrap();
        let art_bytes = b"FAKE-JPEG-SLEEVE-DATA";
        std::fs::write(&art_file, art_bytes).unwrap();
        let (art_sha, art_len) = sha256_file(&art_file).unwrap();

        let s_db = sender_db_dir.join("library.db");
        let s_sess = sender_db_dir.join("session.db");
        let (s_svc, s_handle) = LibraryService::start(&s_db, &s_sess).unwrap();
        let run = s_handle
            .begin_import(Role::Prep, "Seed", "Local")
            .unwrap();
        let anchors = vec![(0, 124.0), (44_100, 128.0)];
        s_handle
            .import_records(
                Role::Prep,
                run,
                vec![
                    ImportRecord {
                        title: "Anthem".into(),
                        artist: "Artist A".into(),
                        bpm: Some(124.0),
                        key: "8A".into(),
                        path: p1.to_string_lossy().to_string(),
                        grid: Some(ImportGrid {
                            kind: "variable".into(),
                            bpm: 124.0,
                            offset_ms: 15.0,
                            locked: true,
                            anchors: anchors.clone(),
                        }),
                        ..Default::default()
                    },
                    ImportRecord {
                        title: "B-Side".into(),
                        artist: "Artist B".into(),
                        bpm: Some(130.0),
                        key: "9A".into(),
                        path: p2.to_string_lossy().to_string(),
                        ..Default::default()
                    },
                ],
            )
            .unwrap();

        let uid1 = s_handle.find_by_path(&p1.to_string_lossy()).unwrap().unwrap();
        let uid2 = s_handle.find_by_path(&p2.to_string_lossy()).unwrap().unwrap();

        let folder_root = s_handle
            .create_playlist_in_run(Role::Prep, Some(run), None, "Club", PlaylistKind::Folder, None)
            .unwrap();
        let folder_nested = s_handle
            .create_playlist_in_run(
                Role::Prep,
                Some(run),
                Some(folder_root),
                "Peak Folder",
                PlaylistKind::Folder,
                None,
            )
            .unwrap();
        let nested_list = s_handle
            .create_playlist_in_run(
                Role::Prep,
                Some(run),
                Some(folder_nested),
                "Peak Picks",
                PlaylistKind::List,
                None,
            )
            .unwrap();
        s_handle
            .add_playlist_items_in_run(Role::Prep, Some(run), nested_list, vec![uid1, uid2])
            .unwrap();
        let _smart_id = s_handle
            .create_playlist_in_run(
                Role::Prep,
                Some(run),
                Some(folder_root),
                "Fast Tracks",
                PlaylistKind::Smart,
                Some("bpm:>=128"),
            )
            .unwrap();
        s_handle.finish_import(Role::Prep, run, "{}").unwrap();
        let _ = s_handle.close();
        s_svc.join();

        // Add active gig + play, closed gig, AND sentinel audio_hash for fast-hash reuse verification.
        {
            let conn = rusqlite::Connection::open(&s_db).unwrap();
            let rec1_id: i64 = conn
                .query_row("SELECT id FROM record WHERE uid = ?1", [&uid1[..]], |r| r.get(0))
                .unwrap();
            let sentinel_hash = vec![0xABu8; 32];
            conn.execute(
                "UPDATE record SET file_size = ?1, audio_hash = ?2 WHERE id = ?3",
                rusqlite::params![size1 as i64, sentinel_hash, rec1_id],
            )
            .unwrap();

            conn.execute(
                "INSERT INTO gig(uid, name, started, ended, notes, rev) VALUES (?1, 'Active Residency', 1000, NULL, 'Main room', 100)",
                [&[0x11u8; 16][..]],
            )
            .unwrap();
            let active_gig_id = conn.last_insert_rowid();
            conn.execute(
                "INSERT INTO play(uid, record, played_at, gig, rev) VALUES (?1, ?2, 1050, ?3, 101)",
                rusqlite::params![&[0x22u8; 16][..], rec1_id, active_gig_id],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO gig(uid, name, started, ended, notes, rev) VALUES (?1, 'Closed Past Gig', 500, 900, 'Done', 102)",
                [&[0x33u8; 16][..]],
            )
            .unwrap();
        }

        let (manifest, source_files) = build_manifest_from_library(
            &s_db,
            "mini-pc",
            "Mini PC",
            "Crate",
            SyncScope::WholeLibrary,
            &[],
            &[],
            None,
        )
        .unwrap();

        // 1. Fast-hash reuse used sentinel hash because file_size matched disk size.
        let t1_entry = manifest
            .tracks
            .iter()
            .find(|t| t.file_name == "anthem.wav")
            .unwrap();
        assert_eq!(t1_entry.sha256, "ab".repeat(32));
        // 2. Artwork captured from art-cache + mapped in source_files.
        let expected_art_rel = format!("art-cache/{folder_key}/sleeve.jpg");
        assert_eq!(
            t1_entry.artwork_rel_path.as_deref(),
            Some(expected_art_rel.as_str())
        );
        assert_eq!(t1_entry.artwork_sha256.as_deref(), Some(art_sha.as_str()));
        assert_eq!(t1_entry.artwork_bytes, art_len);
        assert!(source_files.contains_key(&expected_art_rel));
        // 3. Variable grid anchors captured.
        assert_eq!(t1_entry.grid.as_ref().unwrap().anchors, anchors);
        // 4. Folders + smart playlists + lists captured.
        assert_eq!(manifest.playlist_tree.len(), 4);
        assert!(manifest
            .playlist_tree
            .iter()
            .any(|p| p.name == "Club" && p.kind == "folder" && p.parent_id.is_none()));
        assert!(manifest
            .playlist_tree
            .iter()
            .any(|p| p.name == "Peak Folder" && p.kind == "folder" && p.parent_id.is_some()));
        assert!(manifest
            .playlist_tree
            .iter()
            .any(|p| p.name == "Fast Tracks" && p.kind == "smart" && p.rule.as_deref() == Some("bpm:>=128")));
        // 5. Only active gig captured.
        assert_eq!(manifest.gigs.len(), 1);
        assert_eq!(manifest.gigs[0].name, "Active Residency");
        assert_eq!(manifest.gigs[0].track_uids.len(), 1);

        // Mutate file size on disk -> fast-hash reuse must invalidate and re-hash from disk!
        std::fs::write(&p1, b"ANTHEM-AUDIO-DATA-001-MODIFIED").unwrap();
        let (manifest_modified, _) = build_manifest_from_library(
            &s_db,
            "mini-pc",
            "Mini PC",
            "Crate",
            SyncScope::WholeLibrary,
            &[],
            &[],
            None,
        )
        .unwrap();
        let t1_rehashed = manifest_modified
            .tracks
            .iter()
            .find(|t| t.file_name == "anthem.wav")
            .unwrap();
        assert_ne!(t1_rehashed.sha256, "ab".repeat(32));
        // Restore original file & real SHA-256 in DB so import & delta checks match real bytes.
        std::fs::write(&p1, b"ANTHEM-AUDIO-DATA-001").unwrap();
        {
            let conn = rusqlite::Connection::open(&s_db).unwrap();
            let real_bytes = (0..32)
                .map(|i| u8::from_str_radix(&real_sha1[i * 2..i * 2 + 2], 16).unwrap())
                .collect::<Vec<_>>();
            conn.execute(
                "UPDATE record SET audio_hash = ?1 WHERE file_size = ?2",
                rusqlite::params![real_bytes, size1 as i64],
            )
            .unwrap();
        }
        let (manifest_real, _) = build_manifest_from_library(
            &s_db,
            "mini-pc",
            "Mini PC",
            "Crate",
            SyncScope::WholeLibrary,
            &[],
            &[],
            None,
        )
        .unwrap();

        // Put both audio files at receiver_dest, leaving artwork MISSING -> DeltaReport must report
        // 0 missing tracks, 1 missing artwork path, and missing_bytes == art_len!
        std::fs::write(receiver_dest.join("anthem.wav"), b"ANTHEM-AUDIO-DATA-001").unwrap();
        std::fs::write(receiver_dest.join("bside.flac"), b"BSIDE-AUDIO-DATA-0002").unwrap();
        let delta = compute_missing(&manifest_real, &receiver_dest, None).unwrap();
        assert_eq!(delta.missing_count(), 0);
        assert_eq!(delta.present_count(), 2);
        assert_eq!(delta.missing_artwork_count(), 1);
        assert_eq!(delta.missing_artwork_paths, vec![expected_art_rel]);
        assert_eq!(delta.missing_artwork_bytes, art_len);
        assert_eq!(delta.missing_bytes, art_len);
        assert_eq!(delta.total_artwork_bytes, art_len);

        // Import into receiver SQLite DB and verify folder hierarchy, smart playlist, gig, and grid anchors.
        let r_db = receiver_db_dir.join("library.db");
        let r_sess = receiver_db_dir.join("session.db");
        let summary =
            import_manifest_to_library(&r_db, &r_sess, &receiver_dest, &manifest_real).unwrap();
        assert_eq!(summary.created, 2);
        assert_eq!(summary.gigs_recorded, 1);

        let (r_svc, r_handle) = LibraryService::start(&r_db, &r_sess).unwrap();
        let tree = r_handle.playlist_tree().unwrap();
        let club = tree.iter().find(|n| n.name == "Club").unwrap();
        assert_eq!(club.kind, PlaylistKind::Folder);
        let peak_folder = tree.iter().find(|n| n.name == "Peak Folder").unwrap();
        assert_eq!(peak_folder.kind, PlaylistKind::Folder);
        assert_eq!(peak_folder.parent, Some(club.id));
        let peak_picks = tree.iter().find(|n| n.name == "Peak Picks").unwrap();
        assert_eq!(peak_picks.kind, PlaylistKind::List);
        assert_eq!(peak_picks.parent, Some(peak_folder.id));
        assert_eq!(peak_picks.items, 2);
        let fast_smart = tree.iter().find(|n| n.name == "Fast Tracks").unwrap();
        assert_eq!(fast_smart.kind, PlaylistKind::Smart);
        assert_eq!(fast_smart.parent, Some(club.id));
        assert_eq!(fast_smart.rule.as_deref(), Some("bpm:>=128"));
        // Smart playlist evaluates bpm >= 128 -> matches only B-Side (130 bpm).
        assert_eq!(
            r_handle
                .count(Filter {
                    playlist: Some(fast_smart.id),
                    ..Default::default()
                })
                .unwrap(),
            1
        );
        let _ = r_handle.close();
        r_svc.join();

        // Verify variable grid anchors persisted in receiver DB.
        let (rebuilt_back, _) = build_manifest_from_library(
            &r_db,
            "recv",
            "Recv",
            "Crate",
            SyncScope::WholeLibrary,
            &[],
            &[],
            None,
        )
        .unwrap();
        let r_t1 = rebuilt_back
            .tracks
            .iter()
            .find(|t| t.file_name == "anthem.wav")
            .unwrap();
        assert_eq!(r_t1.grid.as_ref().unwrap().anchors, anchors);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn pairing_code_verification_and_startup_trust_sync() {
        use std::io::{Read, Write};
        use std::net::TcpStream;

        let root = scratch_dir("pairing-trust");
        let src_dir = root.join("src");
        let dst_dir = root.join("dst");
        std::fs::create_dir_all(&src_dir).unwrap();
        std::fs::create_dir_all(&dst_dir).unwrap();

        let (p1, t1) = write_sample_audio(&src_dir, "pair_track.wav", b"PAIRING-TEST-AUDIO");
        let mut source_files = HashMap::new();
        source_files.insert(t1.relative_path.clone(), p1);

        let reg = PeerRegistry::new();
        let (prompt_tx, prompt_rx) = channel();
        let mut server = SyncServerHandle::start_with_registry(
            SyncServerConfig {
                bind_addr: "127.0.0.1:0".parse().unwrap(),
                default_dest_dir: dst_dir.clone(),
                library_db_path: None,
                session_db_path: None,
                accept_timeout: Duration::from_secs(5),
            },
            prompt_tx,
            None,
            Some(reg.clone()),
        )
        .unwrap();

        // Seed trusted device at startup BEFORE any beacons arrive.
        server.seed_trusted_devices(["trusted-dev".to_string()]);
        server.set_require_pairing_code_for_untrusted(true, Some("424242".to_string()));

        // Discovery beacon arrives for trusted-dev -> /v1/peers reflects trusted: true immediately.
        reg.upsert_from_beacon(
            BeaconPayload {
                service: SERVICE_TYPE.into(),
                device_id: "trusted-dev".into(),
                name: "Studio Mini".into(),
                apps: vec!["Crate".into()],
                sync_port: 47422,
                protocol_version: PROTOCOL_VERSION,
                track_count: 10,
                pairing_code: None,
            },
            "127.0.0.1".parse().unwrap(),
            crate::protocol::now_ms(),
        );
        let mut peers_sock = TcpStream::connect(server.local_addr()).unwrap();
        peers_sock
            .write_all(b"GET /v1/peers HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
            .unwrap();
        let mut peers_raw = String::new();
        peers_sock.read_to_string(&mut peers_raw).unwrap();
        assert!(peers_raw.contains("\"device_id\":\"trusted-dev\""));
        assert!(peers_raw.contains("\"trusted\":true"));

        // 1. Untrusted sender with NO pairing code -> rejected with structured JSON status:"rejected".
        let mut untrusted_m = SyncManifest::new("stranger-1", "Stranger", "DECKS", SyncScope::Tracks);
        untrusted_m.tracks = vec![t1.clone()];
        untrusted_m.recompute_totals();

        let err_missing = send_manifest_and_files(
            server.local_addr(),
            &untrusted_m,
            &source_files,
            None,
            &mut |_| {},
        )
        .unwrap_err();
        assert!(matches!(err_missing, SyncError::Declined(_)));

        // Raw HTTP check for structured rejection payload.
        let hs_body = serde_json::to_vec(&HandshakeRequest {
            manifest: untrusted_m.clone(),
            pairing_code: Some("999999".into()),
        })
        .unwrap();
        let mut raw_sock = TcpStream::connect(server.local_addr()).unwrap();
        let req_str = format!(
            "POST /v1/handshake HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            hs_body.len()
        );
        raw_sock.write_all(req_str.as_bytes()).unwrap();
        raw_sock.write_all(&hs_body).unwrap();
        let mut raw_resp = String::new();
        raw_sock.read_to_string(&mut raw_resp).unwrap();
        assert!(raw_resp.contains("403 Forbidden"));
        assert!(raw_resp.contains("\"status\":\"rejected\""));
        assert!(raw_resp.contains("Invalid pairing code"));

        // 2. Untrusted sender with matching code "424242" -> succeeds & prompts user.
        // 3. Trusted sender ("trusted-dev") with NO pairing code -> succeeds without pairing code.
        let dst_for_accept = dst_dir.clone();
        let acceptor = std::thread::spawn(move || {
            for _ in 0..2 {
                let req = prompt_rx.recv_timeout(Duration::from_secs(5)).unwrap();
                req.accept(dst_for_accept.clone(), false);
            }
        });

        let ok_untrusted = send_manifest_and_files(
            server.local_addr(),
            &untrusted_m,
            &source_files,
            Some("424242"),
            &mut |_| {},
        )
        .unwrap();
        assert_eq!(ok_untrusted.files_written, 1);

        let mut trusted_m =
            SyncManifest::new("trusted-dev", "Studio Mini", "Crate", SyncScope::Tracks);
        trusted_m.tracks = vec![t1];
        trusted_m.recompute_totals();
        let ok_trusted = send_manifest_and_files(
            server.local_addr(),
            &trusted_m,
            &source_files,
            None,
            &mut |_| {},
        )
        .unwrap();
        assert_eq!(ok_trusted.files_written, 0); // already downloaded above!

        acceptor.join().unwrap();
        server.stop();
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn outbound_pull_offer_transfer_and_range_chunks_into_scratch_sqlite() {
        use std::io::{Read, Write};
        use std::net::TcpStream;

        let root = scratch_dir("outbound-pull");
        let sender_dir = root.join("sender_audio");
        let receiver_dest = root.join("receiver_incoming");
        let receiver_db_dir = root.join("receiver_db");
        std::fs::create_dir_all(&sender_dir).unwrap();
        std::fs::create_dir_all(&receiver_dest).unwrap();
        std::fs::create_dir_all(&receiver_db_dir).unwrap();

        let (p1, mut t1) = write_sample_audio(&sender_dir, "pull_one.wav", b"PULL-ONE-AUDIO-BYTES-0123456789");
        let (p2, t2) = write_sample_audio(&sender_dir, "sub/pull_two.flac", b"PULL-TWO-FLAC-PAYLOAD-ABCDEFGHIJKLMNOPQRSTUVWXYZ");

        let art_src = sender_dir.join("art-cache/0011223344556677/sleeve.jpg");
        std::fs::create_dir_all(art_src.parent().unwrap()).unwrap();
        std::fs::write(&art_src, b"OFFER-ARTWORK-JPEG-DATA").unwrap();
        let (art_sha, art_size) = sha256_file(&art_src).unwrap();
        t1.artwork_rel_path = Some("art-cache/0011223344556677/sleeve.jpg".into());
        t1.artwork_sha256 = Some(art_sha);
        t1.artwork_bytes = art_size;

        // Pre-populate t1 audio on receiver (but NOT artwork or t2) to test delta skip on pull.
        std::fs::write(
            receiver_dest.join("pull_one.wav"),
            b"PULL-ONE-AUDIO-BYTES-0123456789",
        )
        .unwrap();

        let mut manifest = SyncManifest::new("sender-1", "Mini PC", "Crate", SyncScope::Playlists);
        manifest.transfer_id = "offer-pull-e2e".into();
        manifest.playlist_names.push("Pull Set".into());
        manifest.tracks = vec![t1.clone(), t2.clone()];
        manifest.playlists = vec![SyncPlaylistEntry {
            name: "Pull Set".into(),
            kind: "list".into(),
            track_uids: vec![t1.uid_hex.clone(), t2.uid_hex.clone()],
        }];
        manifest.recompute_totals();

        let mut source_files = HashMap::new();
        source_files.insert(t1.relative_path.clone(), p1);
        source_files.insert(t2.relative_path.clone(), p2);
        source_files.insert("art-cache/0011223344556677/sleeve.jpg".into(), art_src);

        let mut offer_server = OfferServerHandle::start("127.0.0.1:0".parse().unwrap()).unwrap();
        let offer_id = offer_server
            .register_offer(manifest.clone(), &source_files)
            .unwrap();
        let offer_addr = offer_server.local_addr();

        // Also test notice push onto a SyncServerHandle.
        let (r_prompt_tx, _r_prompt_rx) = channel();
        let mut notify_server = SyncServerHandle::start(
            SyncServerConfig {
                bind_addr: "127.0.0.1:0".parse().unwrap(),
                default_dest_dir: receiver_dest.clone(),
                library_db_path: None,
                session_db_path: None,
                accept_timeout: Duration::from_secs(5),
            },
            r_prompt_tx,
            None,
        )
        .unwrap();
        send_pull_offer_notice(
            notify_server.local_addr(),
            &PullOfferNotice {
                offer_id: offer_id.clone(),
                sender_device_id: "sender-1".into(),
                sender_name: "Mini PC".into(),
                sender_addr: offer_addr.ip().to_string(),
                sender_port: offer_addr.port(),
                scope: manifest.scope,
                scope_label: manifest.summary_text(),
                total_tracks: manifest.tracks.len(),
                total_bytes: manifest.total_bytes,
                pairing_code: None,
            },
        )
        .unwrap();
        let notices = notify_server.take_offer_notices();
        assert_eq!(notices.len(), 1);
        assert_eq!(notices[0].offer_id, offer_id);
        notify_server.stop();

        // Direct HTTP Range test on GET /v1/offer/<id>/file?index=1
        let mut range_sock = TcpStream::connect(offer_addr).unwrap();
        let range_req = format!(
            "GET /v1/offer/{offer_id}/file?index=1 HTTP/1.1\r\nHost: localhost\r\nRange: bytes=9-17\r\nConnection: close\r\n\r\n"
        );
        range_sock.write_all(range_req.as_bytes()).unwrap();
        let mut range_resp = String::new();
        range_sock.read_to_string(&mut range_resp).unwrap();
        assert!(range_resp.contains("206 Partial Content"));
        assert!(range_resp.contains("Content-Range: bytes 9-17/"));
        assert!(range_resp.ends_with("FLAC-PAYL"));

        // End-to-end pull with chunked Range downloads into scratch SQLite DB!
        let r_db = receiver_db_dir.join("library.db");
        let r_sess = receiver_db_dir.join("session.db");
        let mut phases = Vec::new();
        let done = pull_from_sender_offer(
            offer_addr,
            &offer_id,
            PullOfferOptions {
                dest_dir: receiver_dest.clone(),
                library_db_path: Some(r_db.clone()),
                session_db_path: Some(r_sess.clone()),
                pairing_code: None,
                range_chunk_bytes: Some(12),
            },
            &mut |p| phases.push(p),
        )
        .unwrap();

        offer_server.stop();

        // Only t2 audio + artwork should have been downloaded (t1 audio was skipped by delta!).
        assert_eq!(done.files_written, 2);
        assert_eq!(done.imported_created, 2);
        assert_eq!(done.playlists_created, 1);
        assert_eq!(
            std::fs::read(receiver_dest.join("sub/pull_two.flac")).unwrap(),
            b"PULL-TWO-FLAC-PAYLOAD-ABCDEFGHIJKLMNOPQRSTUVWXYZ"
        );
        assert_eq!(
            std::fs::read(receiver_dest.join("art-cache/0011223344556677/sleeve.jpg")).unwrap(),
            b"OFFER-ARTWORK-JPEG-DATA"
        );
        assert!(phases.iter().any(|p| matches!(p, TransferPhase::Completed { .. })));
        assert!(receiver_db_dir.join("sync/link-import.json").is_file());

        let (r_svc, r_handle) = LibraryService::start(&r_db, &r_sess).unwrap();
        assert_eq!(r_handle.status().unwrap().records, 2);
        let tree = r_handle.playlist_tree().unwrap();
        assert!(tree.iter().any(|p| p.name == "Pull Set" && p.items == 2));
        let _ = r_handle.close();
        r_svc.join();

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn oversized_content_length_rejected_without_oom() {
        use std::io::{Read, Write};
        use std::net::TcpStream;

        let root = scratch_dir("max-bytes");
        let (prompt_tx, _prompt_rx) = channel();
        let mut server = SyncServerHandle::start(
            SyncServerConfig {
                bind_addr: "127.0.0.1:0".parse().unwrap(),
                default_dest_dir: root.clone(),
                library_db_path: None,
                session_db_path: None,
                accept_timeout: Duration::from_secs(5),
            },
            prompt_tx,
            None,
        )
        .unwrap();

        let mut sock = TcpStream::connect(server.local_addr()).unwrap();
        let req = format!(
            "POST /v1/handshake HTTP/1.1\r\nHost: localhost\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            MAX_MANIFEST_BYTES + 1024
        );
        sock.write_all(req.as_bytes()).unwrap();
        let mut raw = String::new();
        sock.read_to_string(&mut raw).unwrap();
        assert!(raw.contains("413 Payload Too Large"));

        server.stop();
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn remote_library_browse_and_pull_offer_roundtrip() {
        let root = scratch_dir("browse-pull");
        let sender_audio = root.join("sender_audio");
        let sender_db_dir = root.join("sender_db");
        let receiver_dest = root.join("receiver_incoming");
        let receiver_db_dir = root.join("receiver_db");
        std::fs::create_dir_all(&sender_audio).unwrap();
        std::fs::create_dir_all(&sender_db_dir).unwrap();
        std::fs::create_dir_all(&receiver_dest).unwrap();
        std::fs::create_dir_all(&receiver_db_dir).unwrap();

        let (_p1, mut t1) = write_sample_audio(&sender_audio, "sunset_groove.wav", b"AUDIO-SUNSET-123456");
        let (_p2, mut t2) = write_sample_audio(&sender_audio, "midnight_acid.wav", b"AUDIO-ACID-654321");
        t1.title = "Sunset Groove".into();
        t1.artist = "Artist Alpha".into();
        t1.genre = "Deep House".into();
        t1.key = "8A".into();
        t2.title = "Midnight Acid".into();
        t2.artist = "Artist Beta".into();
        t2.genre = "Techno".into();
        t2.key = "6A".into();

        let mut seed_manifest = SyncManifest::new("remote-dev", "Remote Studio", "Crate", SyncScope::Playlists);
        seed_manifest.tracks = vec![t1.clone(), t2.clone()];
        seed_manifest.playlists = vec![SyncPlaylistEntry {
            name: "Warmup Crate".into(),
            kind: "list".into(),
            track_uids: vec![t1.uid_hex.clone()],
        }];
        seed_manifest.recompute_totals();

        let s_db = sender_db_dir.join("library.db");
        let s_sess = sender_db_dir.join("session.db");
        import_manifest_to_library(&s_db, &s_sess, &sender_audio, &seed_manifest).unwrap();

        let (prompt_tx, _prompt_rx) = channel();
        let mut server = SyncServerHandle::start(
            SyncServerConfig {
                bind_addr: "127.0.0.1:0".parse().unwrap(),
                default_dest_dir: receiver_dest.clone(),
                library_db_path: Some(s_db),
                session_db_path: Some(s_sess),
                accept_timeout: Duration::from_secs(5),
            },
            prompt_tx,
            None,
        )
        .unwrap();
        server.set_pairing_policy(PairingPolicy {
            require_pairing_code_for_untrusted: true,
            expected_pairing_code: Some("424242".to_string()),
            local_device_id: Some("remote-dev".to_string()),
        });
        let addr = server.local_addr();

        // Untrusted requester without code is rejected cleanly (403).
        let unauth = fetch_remote_library(addr, "local-dev", None, None, None, 0, 50);
        assert!(matches!(unauth, Err(SyncError::Declined(_))));

        // Valid pairing code returns full catalog + search + playlist filters.
        let all = fetch_remote_library(addr, "local-dev", Some("424242"), None, None, 0, 50).unwrap();
        assert!(all.available);
        assert_eq!(all.total_tracks, 2);
        assert_eq!(all.tracks.len(), 2);
        assert_eq!(all.playlists.len(), 1);
        assert_eq!(all.playlists[0].name, "Warmup Crate");

        let filtered = fetch_remote_library(addr, "local-dev", Some("424242"), Some("acid"), None, 0, 50).unwrap();
        assert_eq!(filtered.total_matched, 1);
        assert_eq!(filtered.tracks[0].title, "Midnight Acid");

        let by_pl = fetch_remote_library(
            addr,
            "local-dev",
            Some("424242"),
            None,
            Some(all.playlists[0].id),
            0,
            50,
        )
        .unwrap();
        assert_eq!(by_pl.total_matched, 1);
        assert_eq!(by_pl.tracks[0].uid_hex, t1.uid_hex);

        // Request an offer for the filtered track and pull it into a fresh local library DB.
        let offer_resp = request_remote_pull_offer(
            addr,
            Some("424242"),
            &LibraryPullOfferRequest {
                requester_device_id: "local-dev".into(),
                requester_name: "Yoga".into(),
                scope: SyncScope::Tracks,
                playlist_ids: Vec::new(),
                track_uids: vec![t2.uid_hex.clone()],
            },
        )
        .unwrap();
        assert!(offer_resp.accepted);
        assert_eq!(offer_resp.track_count, 1);

        let r_db = receiver_db_dir.join("library.db");
        let r_sess = receiver_db_dir.join("session.db");
        let pull_done = pull_from_sender_offer(
            addr,
            &offer_resp.offer_id,
            PullOfferOptions {
                dest_dir: receiver_dest.clone(),
                library_db_path: Some(r_db.clone()),
                session_db_path: Some(r_sess.clone()),
                pairing_code: Some("424242".into()),
                ..Default::default()
            },
            &mut |_| {},
        )
        .unwrap();
        assert_eq!(pull_done.imported_created, 1);
        assert!(receiver_dest.join("midnight_acid.wav").is_file());
        assert_eq!(count_library_tracks(&r_db), Some(1));

        server.stop();
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn two_db_bidirectional_delta_sync_merges_fields_cues_and_flags_conflicts() {
        use combine_library::api::{CueMode, ImportCue};

        let root = scratch_dir("two-way-sync");
        let dir_a = root.join("machine_a");
        let dir_b = root.join("machine_b");
        std::fs::create_dir_all(&dir_a).unwrap();
        std::fs::create_dir_all(&dir_b).unwrap();

        // Write identical audio payload at TWO DIFFERENT paths on Machine A and Machine B (L12: path != identity)
        let audio_bytes = b"IDENTICAL-WAV-AUDIO-PAYLOAD-FOR-L12-MATCHING";
        let (path_a, _) = write_sample_audio(&dir_a, "crate_a/folder_one/anthem.wav", audio_bytes);
        let (path_b, _) = write_sample_audio(&dir_b, "yoga_b/renamed_anthem.wav", audio_bytes);
        let (shared_sha, shared_size) = sha256_file(&path_a).unwrap();

        let db_a = dir_a.join("library.db");
        let sess_a = dir_a.join("session.db");
        let db_b = dir_b.join("library.db");
        let sess_b = dir_b.join("session.db");

        // Import independently into DB A and DB B (different generated UIDs, same content SHA-256)
        let uid_a = {
            let (svc, h) = LibraryService::start(&db_a, &sess_a).unwrap();
            let run = h.begin_import(combine_library::Role::Prep, "Seed A", "Crate").unwrap();
            h.import_records(
                combine_library::Role::Prep,
                run,
                vec![combine_library::api::ImportRecord {
                    title: "Anthem".into(),
                    artist: "Original Artist".into(),
                    path: path_a.to_string_lossy().to_string(),
                    ..Default::default()
                }],
            )
            .unwrap();
            let uid = h.find_by_path(&path_a.to_string_lossy()).unwrap().unwrap();
            h.add_cues(
                combine_library::Role::Prep,
                uid,
                vec![ImportCue {
                    kind: "cue".into(),
                    slot: Some(1),
                    name: "Intro".into(),
                    pos_ms: 4_000.0,
                    len_ms: None,
                }],
                CueMode::Replace,
                true,
            )
            .unwrap();
            h.finish_import(combine_library::Role::Prep, run, "{}").unwrap();
            let _ = h.close();
            svc.join();
            crate::hash::hex_lower(&uid)
        };

        let uid_b = {
            let (svc, h) = LibraryService::start(&db_b, &sess_b).unwrap();
            let run = h.begin_import(combine_library::Role::Prep, "Seed B", "Crate").unwrap();
            h.import_records(
                combine_library::Role::Prep,
                run,
                vec![combine_library::api::ImportRecord {
                    title: "Anthem".into(),
                    artist: "Original Artist".into(),
                    path: path_b.to_string_lossy().to_string(),
                    ..Default::default()
                }],
            )
            .unwrap();
            let uid = h.find_by_path(&path_b.to_string_lossy()).unwrap().unwrap();
            h.add_cues(
                combine_library::Role::Prep,
                uid,
                vec![ImportCue {
                    kind: "cue".into(),
                    slot: Some(2),
                    name: "Drop".into(),
                    pos_ms: 32_000.0,
                    len_ms: None,
                }],
                CueMode::Replace,
                true,
            )
            .unwrap();
            h.finish_import(combine_library::Role::Prep, run, "{}").unwrap();
            let _ = h.close();
            svc.join();
            crate::hash::hex_lower(&uid)
        };
        assert_ne!(uid_a, uid_b, "independent imports have distinct UIDs");

        // Make non-conflicting edits + one same-field clash (`Comment`):
        // Machine A edits: Bpm = 128.0, Comment = "A warmup note" @ t=1000
        // Machine B edits: Rating = 5, Genre = "Techno", Comment = "B peak note" @ t=2000
        apply_local_field_edits(
            &db_a,
            &sess_a,
            &uid_a,
            SyncEditOrigin {
                user: "dj".into(),
                machine_id: "dev-a".into(),
                machine_name: "Mini-PC".into(),
                updated_at_ms: 1_000,
            },
            vec![
                (SyncFieldId::Bpm, SyncFieldValue::OptFloat(Some(128.0))),
                (SyncFieldId::Comment, SyncFieldValue::Text("A warmup note".into())),
            ],
        )
        .unwrap();

        apply_local_field_edits(
            &db_b,
            &sess_b,
            &uid_b,
            SyncEditOrigin {
                user: "dj".into(),
                machine_id: "dev-b".into(),
                machine_name: "YOGA".into(),
                updated_at_ms: 2_000,
            },
            vec![
                (SyncFieldId::Rating, SyncFieldValue::OptInt(Some(5))),
                (SyncFieldId::Genre, SyncFieldValue::Text("Techno".into())),
                (SyncFieldId::Comment, SyncFieldValue::Text("B peak note".into())),
            ],
        )
        .unwrap();

        // Start SyncServerHandle on Machine B and exchange SyncDelta bidirectionally over TCP loopback.
        let (prompt_tx, _prompt_rx) = channel();
        let mut server_b = SyncServerHandle::start(
            SyncServerConfig {
                bind_addr: "127.0.0.1:0".parse().unwrap(),
                default_dest_dir: dir_b.clone(),
                library_db_path: Some(db_b.clone()),
                session_db_path: Some(sess_b.clone()),
                accept_timeout: Duration::from_secs(5),
            },
            prompt_tx,
            None,
        )
        .unwrap();

        let delta_a = build_sync_delta_from_library(
            &db_a,
            "dev-a",
            "Mini-PC",
            "dj",
            true,
            SyncDeltaPolicy::LastWriteWins,
            0,
        )
        .unwrap();
        assert_eq!(delta_a.tracks.len(), 1);
        assert_eq!(delta_a.tracks[0].sha256, shared_sha);
        assert_eq!(shared_size, audio_bytes.len() as u64);

        let (resp_from_b, local_merge_a) = exchange_sync_delta(
            server_b.local_addr(),
            None,
            &delta_a,
            Some(&db_a),
            Some(&sess_a),
        )
        .unwrap();
        server_b.stop();

        assert!(resp_from_b.accepted);
        // Server B matched by content SHA-256, merged Bpm + Cue 1, and detected the Comment clash!
        assert_eq!(resp_from_b.report.tracks_matched_by_sha256, 1);
        assert!(resp_from_b.report.cues_merged >= 1);
        assert_eq!(resp_from_b.report.conflicts.len(), 1);
        assert_eq!(resp_from_b.report.conflicts[0].field, SyncFieldId::Comment);

        // Client A merged Server B's counter-delta (Rating, Genre, Cue 2, and B's newer Comment via LastWriteWins)
        let report_a = local_merge_a.expect("local merge report on A");
        assert_eq!(report_a.tracks_matched_by_sha256, 1);
        assert!(report_a.cues_merged >= 1);
        assert_eq!(report_a.conflicts.len(), 1);
        assert_eq!(report_a.conflicts[0].field, SyncFieldId::Comment);
        assert_eq!(
            report_a.conflicts[0].resolved_to,
            Some(SyncFieldValue::Text("B peak note".into()))
        );

        // Verify both DBs now have identical merged metadata AND both cues (1: Intro + 2: Drop)!
        for (db_path, sess_path) in [(&db_a, &sess_a), (&db_b, &sess_b)] {
            let (svc, h) = LibraryService::start(db_path, sess_path).unwrap();
            let page = h
                .list_page(ListQuery {
                    sort: SortKey::Title,
                    dir: Dir::Asc,
                    after: None,
                    limit: Some(10),
                    filter: Filter::default(),
                    columns: ColumnSet(vec![
                        Column::Title,
                        Column::Bpm,
                        Column::Rating,
                        Column::Genre,
                        Column::Comment,
                        Column::Cues,
                    ]),
                })
                .unwrap();
            assert_eq!(page.rows.len(), 1);
            let r = &page.rows[0];
            assert_eq!(r.bpm, Some(128.0));
            assert_eq!(r.rating, Some(5));
            assert_eq!(r.genre.as_deref(), Some("Techno"));
            assert_eq!(r.comment.as_deref(), Some("B peak note"));
            assert_eq!(r.cues, Some(2));
            let _ = h.close();
            svc.join();
        }

        // Verify SyncConflict records were persisted on disk on both sides.
        let conflicts_a = read_sync_conflicts(&dir_a);
        assert_eq!(conflicts_a.len(), 1);
        assert_eq!(read_sync_conflicts(&dir_b).len(), 1);

        // Manually resolve conflict on Machine A back to A's local value and verify DB + IPC signal + cleanup!
        let resolved = resolve_sync_conflict(
            &db_a,
            &sess_a,
            &conflicts_a[0].conflict_id,
            SyncConflictResolution::KeepRemote,
            SyncEditOrigin {
                user: "dj".into(),
                machine_id: "dev-a".into(),
                machine_name: "Mini-PC".into(),
                updated_at_ms: 3_000,
            },
        )
        .unwrap();
        assert_eq!(resolved.field, SyncFieldId::Comment);
        assert!(read_sync_conflicts(&dir_a).is_empty());
        assert!(read_ipc_refresh_signal(&dir_a).is_some());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn preview_endpoint_and_security_hardening_reject_bad_tokens_and_origins() {
        use std::io::{Read, Write};
        use std::net::TcpStream;

        let root = scratch_dir("preview-sec");
        let audio_dir = root.join("audio");
        let db_dir = root.join("db");
        std::fs::create_dir_all(&audio_dir).unwrap();
        std::fs::create_dir_all(&db_dir).unwrap();

        let payload = b"RIFF-TEST-WAV-LOOK-AND-COPY-PREVIEW-PAYLOAD-0123456789";
        let (_p1, mut t1) = write_sample_audio(&audio_dir, "preview.wav", payload);
        t1.title = "Preview Tune".into();
        let mut manifest = SyncManifest::new("dev-remote", "Mini-PC", "Crate", SyncScope::Tracks);
        manifest.tracks = vec![t1.clone()];
        manifest.recompute_totals();

        let db_path = db_dir.join("library.db");
        let sess_path = db_dir.join("session.db");
        import_manifest_to_library(&db_path, &sess_path, &audio_dir, &manifest).unwrap();

        let (prompt_tx, prompt_rx) = channel();
        let mut server = SyncServerHandle::start(
            SyncServerConfig {
                bind_addr: "127.0.0.1:0".parse().unwrap(),
                default_dest_dir: root.join("incoming"),
                library_db_path: Some(db_path),
                session_db_path: Some(sess_path),
                accept_timeout: Duration::from_secs(5),
            },
            prompt_tx,
            None,
        )
        .unwrap();
        server.set_pairing_policy(PairingPolicy {
            require_pairing_code_for_untrusted: true,
            expected_pairing_code: Some("654321".to_string()),
            local_device_id: Some("dev-remote".to_string()),
        });
        let addr = server.local_addr();

        // 1. Pre-listen preview rejects unauthenticated request
        let unauth = fetch_remote_track_preview(addr, "dev-local", None, &t1.uid_hex, 2048);
        assert!(matches!(unauth, Err(SyncError::Declined(_))));

        // 2. Pre-listen preview streams bounded Range chunk with audio/wav MIME
        let preview =
            fetch_remote_track_preview(addr, "dev-local", Some("654321"), &t1.uid_hex, 2048)
                .unwrap();
        assert_eq!(preview.content_type, "audio/wav");
        assert_eq!(preview.total_bytes, payload.len() as u64);
        assert_eq!(preview.bytes, payload);

        // 3. Evil Origin header rejected with 403
        let mut s_origin = TcpStream::connect(addr).unwrap();
        s_origin
            .write_all(b"GET /v1/health HTTP/1.1\r\nHost: localhost\r\nOrigin: https://evil.example\r\nConnection: close\r\n\r\n")
            .unwrap();
        let mut resp_origin = String::new();
        s_origin.read_to_string(&mut resp_origin).unwrap();
        assert!(resp_origin.contains("403 Forbidden"));

        // 4. PUT /v1/transfer/<tid>/file without valid X-Transfer-Token is rejected
        let tid = "tx-unauth-probe".to_string();
        let mut s_put = TcpStream::connect(addr).unwrap();
        let req = format!(
            "PUT /v1/transfer/{tid}/file HTTP/1.1\r\nHost: localhost\r\nX-Rel-Path: foo.wav\r\nContent-Length: 4\r\nConnection: close\r\n\r\nDATA"
        );
        s_put.write_all(req.as_bytes()).unwrap();
        let mut resp_put = String::new();
        s_put.read_to_string(&mut resp_put).unwrap();
        assert!(resp_put.contains("404 Not Found") || resp_put.contains("403 Forbidden"));

        // Also test active transfer with wrong X-Transfer-Token
        let mut m2 = SyncManifest::new("dev-local", "Laptop", "Crate", SyncScope::Tracks);
        m2.transfer_id = "tx-token-check".into();
        m2.tracks = vec![t1.clone()];
        m2.recompute_totals();
        let hs_body = serde_json::to_vec(&HandshakeRequest {
            manifest: m2,
            pairing_code: Some("654321".into()),
        })
        .unwrap();
        let hs_thread = std::thread::spawn(move || {
            let mut s_hs = TcpStream::connect(addr).unwrap();
            let req = format!(
                "POST /v1/handshake HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                hs_body.len()
            );
            s_hs.write_all(req.as_bytes()).unwrap();
            s_hs.write_all(&hs_body).unwrap();
            let mut r = String::new();
            s_hs.read_to_string(&mut r).unwrap();
            r
        });
        let inc = prompt_rx.recv_timeout(Duration::from_secs(3)).unwrap();
        inc.accept(root.join("incoming"), false);
        let hs_raw = hs_thread.join().unwrap();
        assert!(hs_raw.contains("200 OK"));
        assert!(hs_raw.contains("transfer_token"));

        let mut s_bad_tok = TcpStream::connect(addr).unwrap();
        let bad_put = "PUT /v1/transfer/tx-token-check/file HTTP/1.1\r\nHost: localhost\r\nX-Rel-Path: preview.wav\r\nX-Transfer-Token: wrong\r\nContent-Length: 4\r\nConnection: close\r\n\r\nDATA";
        s_bad_tok.write_all(bad_put.as_bytes()).unwrap();
        let mut resp_bad = String::new();
        s_bad_tok.read_to_string(&mut resp_bad).unwrap();
        assert!(resp_bad.contains("403 Forbidden"));

        server.stop();
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn stage_link_preflight_and_master_conflict_negotiation() {
        let rep = run_stage_link_preflight(
            DEFAULT_STAGE_CLOCK_PORT,
            DEFAULT_STAGE_AUDIO_PORT,
            false,
            Duration::from_millis(120),
        );
        assert!(rep.udp_clock_reachable);
        assert!(rep.udp_audio_reachable);
        assert_eq!(rep.overall_status, "PASS");

        let mut m1 = StageClockHandle::start(StageClockConfig {
            enabled: true,
            bind_addr: "127.0.0.1:0".parse().unwrap(),
            targets: Vec::new(),
            multicast_enabled: false,
            device_id: "master-1".into(),
            role: AudioLinkRole::Master,
            session_id: 99,
            bpm: 126.0,
            quantum: 4.0,
            playing: true,
            beacon_interval: Duration::from_millis(15),
        })
        .unwrap();
        let mut m2 = StageClockHandle::start(StageClockConfig {
            enabled: true,
            bind_addr: "127.0.0.1:0".parse().unwrap(),
            targets: Vec::new(),
            multicast_enabled: false,
            device_id: "master-2".into(),
            role: AudioLinkRole::Master,
            session_id: 99,
            bpm: 126.0,
            quantum: 4.0,
            playing: true,
            beacon_interval: Duration::from_millis(15),
        })
        .unwrap();
        m1.add_target(m2.local_addr().unwrap());
        m2.add_target(m1.local_addr().unwrap());

        let mut conflict_seen = false;
        for _ in 0..40 {
            if m1.status().master_conflict && m2.status().master_conflict {
                conflict_seen = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(conflict_seen, "two simultaneous Masters should flag master_conflict");

        m2.set_role(AudioLinkRole::Dj);
        let mut resolved = false;
        for _ in 0..40 {
            let s1 = m1.status();
            if !s1.master_conflict && s1.active_dj_count == 1 {
                resolved = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(resolved, "demoting second Master to Dj should resolve conflict");

        m1.stop();
        m2.stop();
    }

    #[test]
    fn ws_guest_enforces_curate_token_payload_sanitization_and_rate_limit() {
        let mut server = WsGuestServerHandle::start(WsGuestServerConfig {
            bind_addr: "127.0.0.1:0".parse().unwrap(),
            device_name: "Booth-Sec".to_string(),
            companion_host_override: None,
            default_qr_scope: combine_api::ws_door::GuestScope::Guest,
            request_token: Some("req-tok".to_string()),
            curate_token: None, // missing curate token must fail closed!
        })
        .unwrap();
        let addr = server.local_addr();

        // Missing curate_token on server must reject Curate connections
        assert!(WsLoopbackClient::connect(addr, "/ws?scope=curate").is_err());
        // Missing or wrong request_token must reject Request connections
        assert!(WsLoopbackClient::connect(addr, "/ws?scope=request").is_err());
        assert!(WsLoopbackClient::connect(addr, "/ws?scope=request&token=bad").is_err());

        let mut req_client =
            WsLoopbackClient::connect(addr, "/ws?scope=request&token=req-tok").unwrap();
        let _snap = req_client.recv_text().unwrap();

        // Oversized command rejected cleanly
        let huge = format!(r#"{{"type":"enqueue","title":"{}"}}"#, "A".repeat(9000));
        req_client.send_text(&huge).unwrap();
        let err_msg: serde_json::Value = serde_json::from_str(&req_client.recv_text().unwrap()).unwrap();
        assert_eq!(err_msg["code"], "payload_too_large");

        // Control chars sanitized & length clamped
        req_client
            .send_text("{\"type\":\"enqueue\",\"title\":\"Hello\\u0007World\",\"artist\":\"DJ\"}")
            .unwrap();
        let mut got_sanitized = false;
        for _ in 0..4 {
            let v: serde_json::Value = serde_json::from_str(&req_client.recv_text().unwrap()).unwrap();
            if v["type"] == "ack" {
                assert_eq!(v["entry"]["title"], "Hello World");
                got_sanitized = true;
                break;
            }
        }
        assert!(got_sanitized);

        // Bursting past WS_ENQUEUE_LIMIT (10) triggers rate_limited
        let mut rate_limited = false;
        for i in 0..14 {
            req_client
                .send_text(&format!(r#"{{"type":"enqueue","title":"Track {i}","artist":"Guest"}}"#))
                .unwrap();
            for _ in 0..3 {
                let v: serde_json::Value =
                    serde_json::from_str(&req_client.recv_text().unwrap()).unwrap();
                if v["type"] == "error" && v["code"] == "rate_limited" {
                    rate_limited = true;
                    break;
                }
                if v["type"] == "ack" {
                    break;
                }
            }
            if rate_limited {
                break;
            }
        }
        assert!(rate_limited, "bursting guest requests must trigger rate_limited");

        req_client.close();
        server.stop();
    }

    #[test]
    fn readonly_poll_does_not_touch_quiescent_wal_or_shm_mtime() {
        let root = std::env::temp_dir().join(format!(
            "combine-sync-ro-mtime-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&root).unwrap();
        let db_path = root.join("library.db");
        let session_path = root.join("session.db");

        {
            let (svc, handle) = LibraryService::start(&db_path, &session_path).unwrap();
            let run = handle
                .begin_import(combine_library::Role::Prep, "test", "sync-test")
                .unwrap();
            handle
                .import_records(
                    combine_library::Role::Prep,
                    run,
                    vec![combine_library::api::ImportRecord {
                        uid: Some([7u8; 16]),
                        path: root.join("track.flac").to_string_lossy().to_string(),
                        title: "Track One".into(),
                        artist: "Artist".into(),
                        bpm: Some(124.0),
                        key: "8A".into(),
                        length_s: Some(180.0),
                        rating: Some(5),
                        year: Some(2026),
                        ..Default::default()
                    }],
                )
                .unwrap();
            let _ = handle.finish_import(combine_library::Role::Prep, run, "{}");
            let _ = handle.close();
            svc.join();
        }

        // Leave a checkpointed (0-byte or absent) WAL + pre-existing -shm sidecar on disk to verify neither is touched.
        let wal_path = root.join("library.db-wal");
        let shm_path = root.join("library.db-shm");
        {
            let c = rusqlite::Connection::open(&db_path).unwrap();
            let _ = c.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()));
        }
        assert_eq!(
            std::fs::metadata(&wal_path).map(|m| m.len()).unwrap_or(0),
            0,
            "expected checkpointed WAL to be absent or empty"
        );
        std::fs::write(&shm_path, b"shm-stub").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(60));

        let db_mtime_before = std::fs::metadata(&db_path).unwrap().modified().unwrap();
        let shm_mtime_before = std::fs::metadata(&shm_path).unwrap().modified().unwrap();

        assert_eq!(count_library_tracks(&db_path), Some(1));
        let browse = browse_library_readonly(&db_path, "test", None, None, 0, 10);
        assert!(browse.available);
        assert_eq!(browse.total_tracks, 1);

        let db_mtime_after = std::fs::metadata(&db_path).unwrap().modified().unwrap();
        let shm_mtime_after = std::fs::metadata(&shm_path).unwrap().modified().unwrap();
        assert_eq!(db_mtime_before, db_mtime_after, "library.db mtime changed");
        assert_eq!(shm_mtime_before, shm_mtime_after, "library.db-shm mtime changed");

        let _ = std::fs::remove_dir_all(&root);
    }
}
