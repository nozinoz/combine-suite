use combine_engine::dlive_midi::{encode_dlive_message, DliveMessage, DliveMidiParser, DliveTarget};
use combine_link::bridge_bus::{
    BridgeBusConfig, CompanionStateSnapshot, PilotToneConfig, PilotToneState, TalkLightConfig,
    TalkLightState,
};
use combine_link::connectivity::read_ipc_status_file;
use combine_link::daemon::{CombineLinkConfig, CombineLinkDaemon, TransferStatus};
use combine_link::diagnostics::{probe_peer_connection, PeerReachability};
use combine_sync::{
    count_library_tracks, read_ipc_refresh_signal, send_manifest_and_files, sha256_file,
    PullOfferNotice, SyncError, SyncManifest, SyncPlaylistEntry, SyncScope, SyncTrackEntry,
};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn scratch_dir(label: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!(
        "combine-link-e2e-{label}-{}-{nanos}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn make_daemon_config(
    root: &Path,
    tag: &str,
    device_id: &str,
    device_name: &str,
    pairing_code: &str,
) -> (CombineLinkConfig, PathBuf) {
    let base = root.join(tag);
    let dest_dir = base.join("Incoming");
    let db_dir = base.join("db");
    std::fs::create_dir_all(&dest_dir).unwrap();
    std::fs::create_dir_all(&db_dir).unwrap();
    let cfg_path = base.join("combine-link.json");
    let cfg = CombineLinkConfig {
        device_id: device_id.to_string(),
        device_name: device_name.to_string(),
        default_dest_dir: dest_dir,
        library_db_path: db_dir.join("library.db"),
        session_db_path: db_dir.join("session.db"),
        discovery_port: 0,
        transfer_port: 0,
        local_pairing_code: pairing_code.to_string(),
        require_pairing_code_for_untrusted: true,
        auto_accept_trusted: false,
        ..CombineLinkConfig::default()
    };
    cfg.save(&cfg_path).unwrap();
    (cfg, cfg_path)
}

fn build_sample_manifest(
    src_dir: &Path,
    sender_id: &str,
    sender_name: &str,
    file_name: &str,
    bytes: &[u8],
    playlist: &str,
) -> (SyncManifest, HashMap<String, PathBuf>) {
    std::fs::create_dir_all(src_dir).unwrap();
    let file_path = src_dir.join(file_name);
    std::fs::write(&file_path, bytes).unwrap();
    let (sha, size) = sha256_file(&file_path).unwrap();
    let uid = sha[..32].to_string();

    let mut manifest = SyncManifest::new(sender_id, sender_name, "Crate", SyncScope::Playlists);
    manifest.playlist_names.push(playlist.to_string());
    manifest.tracks.push(SyncTrackEntry {
        uid_hex: uid.clone(),
        relative_path: file_name.to_string(),
        file_name: file_name.to_string(),
        size_bytes: size,
        sha256: sha,
        title: format!("Track {file_name}"),
        artist: "Loopback DJ".to_string(),
        bpm: Some(128.0),
        key: "8A".to_string(),
        ..Default::default()
    });
    manifest.playlists.push(SyncPlaylistEntry {
        name: playlist.to_string(),
        kind: "list".to_string(),
        track_uids: vec![uid],
    });
    manifest.recompute_totals();

    let mut files = HashMap::new();
    files.insert(file_name.to_string(), file_path);
    (manifest, files)
}

fn poll_until<F>(daemon: &mut CombineLinkDaemon, timeout: Duration, mut pred: F) -> bool
where
    F: FnMut(&mut CombineLinkDaemon) -> bool,
{
    let start = std::time::Instant::now();
    while start.elapsed() < timeout {
        daemon.poll();
        if pred(daemon) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    false
}

#[test]
fn two_daemons_loopback_discovery_pairing_trust_restart_revocation_and_use_once_folder() {
    let root = scratch_dir("full-flow");
    let (cfg_a, cfg_path_a) = make_daemon_config(&root, "sender_a", "dev-sender-a", "Mini-PC", "112233");
    let (cfg_b, cfg_path_b) = make_daemon_config(&root, "receiver_b", "dev-recv-b", "YOGA-Deck", "482913");

    let mut daemon_a = CombineLinkDaemon::start(cfg_a, cfg_path_a.clone(), true).unwrap();
    let mut daemon_b = CombineLinkDaemon::start(cfg_b, cfg_path_b.clone(), true).unwrap();

    // 1. UDP loopback peer discovery between the two live daemons.
    let disc_a = daemon_a.discovery_addr().unwrap();
    let disc_b = daemon_b.discovery_addr().unwrap();
    daemon_a.add_discovery_target(disc_b);
    daemon_b.add_discovery_target(disc_a);

    assert!(
        poll_until(&mut daemon_a, Duration::from_secs(3), |d| {
            d.online_peers().iter().any(|p| p.device_id == "dev-recv-b")
        }),
        "sender daemon should discover receiver over UDP loopback"
    );
    assert!(
        poll_until(&mut daemon_b, Duration::from_secs(3), |d| {
            d.online_peers().iter().any(|p| p.device_id == "dev-sender-a")
        }),
        "receiver daemon should discover sender over UDP loopback"
    );

    // 2. Reachability probe from receiver -> sender succeeds ("Reachable").
    let probe_ok = daemon_b.probe_peer_sync("dev-sender-a").unwrap();
    assert!(
        probe_ok.is_reachable(),
        "expected sender to be reachable over TCP loopback, got: {probe_ok:?}"
    );

    // Also run safe read-only diagnostics on receiver (skipping netsh subprocess in unit/e2e).
    let diag = daemon_b.run_diagnostics_sync(false);
    assert!(diag.tcp_loopback_ok, "receiver TCP loopback health should pass");
    assert_eq!(diag.transfer_port_bound, daemon_b.sync_addr().unwrap().port());

    let sync_b_addr = daemon_b.sync_addr().unwrap();
    let src_dir = root.join("src_audio");
    let (manifest_1, files_1) = build_sample_manifest(
        &src_dir,
        "dev-sender-a",
        "Mini-PC",
        "warmup_01.wav",
        b"WARMUP-AUDIO-BYTES-1",
        "Peak Hour",
    );

    // 3. Pairing code mismatch rejection at HTTP handshake (403 -> SyncError::Declined).
    let err = send_manifest_and_files(
        sync_b_addr,
        &manifest_1,
        &files_1,
        Some("999999"),
        &mut |_| {},
    )
    .unwrap_err();
    assert!(
        matches!(err, SyncError::Declined(_)),
        "mismatched 6-digit pairing code must reject handshake, got {err:?}"
    );

    // 4. Valid pairing code passes handshake, prompts user, rejects wrong prompt confirmation,
    //    then accepts into a "Use once" custom destination folder (default stays untouched!).
    let m1_clone = manifest_1.clone();
    let f1_clone = files_1.clone();
    let push_handle = std::thread::spawn(move || {
        send_manifest_and_files(sync_b_addr, &m1_clone, &f1_clone, Some("482913"), &mut |_| {})
    });

    assert!(
        poll_until(&mut daemon_b, Duration::from_secs(3), |d| !d.pending_prompts.is_empty()),
        "receiver should queue PendingTransferPrompt"
    );

    // Prompt-level mismatch check
    assert!(daemon_b.confirm_prompt_pairing(0, "000000").is_err());
    assert!(daemon_b.accept_prompt(0).is_err());
    assert_eq!(daemon_b.pending_prompts.len(), 1);

    // Confirm matching code + choose "Use once" destination folder + trust sender
    let once_dir = root.join("use_once_gig_folder");
    std::fs::create_dir_all(&once_dir).unwrap();
    let default_before = daemon_b.config.default_dest_dir.clone();
    daemon_b.confirm_prompt_pairing(0, "482913").unwrap();
    daemon_b.pending_prompts[0].chosen_dest_dir = once_dir.display().to_string();
    daemon_b.pending_prompts[0].set_as_default_dest = false; // Use once!
    daemon_b.pending_prompts[0].trust_sender = true;
    daemon_b.accept_prompt(0).unwrap();

    let done1 = push_handle.join().unwrap().unwrap();
    assert_eq!(done1.files_written, 1);
    assert_eq!(done1.imported_created, 1);
    assert!(once_dir.join("warmup_01.wav").is_file());
    assert_eq!(
        daemon_b.config.default_dest_dir, default_before,
        "'Use once' override must NOT overwrite default_dest_dir"
    );

    // Verify trusted peer metadata saved (even offline)
    let saved_peers = daemon_b.saved_trusted_peers();
    assert_eq!(saved_peers.len(), 1);
    assert_eq!(saved_peers[0].device_id, "dev-sender-a");
    assert_eq!(saved_peers[0].friendly_name, "Mini-PC");

    // 5. Trust persistence across daemon restart + auto-accept without pairing code.
    daemon_b.set_peer_auto_accept("dev-sender-a", true);
    daemon_b.shutdown();

    let reloaded_cfg = CombineLinkConfig::load_or_default(&cfg_path_b);
    assert!(reloaded_cfg.trusted_device_ids.contains("dev-sender-a"));
    assert!(reloaded_cfg.trusted_peers[0].auto_accept);

    let mut daemon_b2 = CombineLinkDaemon::start(reloaded_cfg, cfg_path_b.clone(), true).unwrap();
    let sync_b2_addr = daemon_b2.sync_addr().unwrap();

    let (manifest_2, files_2) = build_sample_manifest(
        &src_dir,
        "dev-sender-a",
        "Mini-PC",
        "peak_02.wav",
        b"PEAK-AUDIO-BYTES-2",
        "Peak Hour",
    );
    let push_auto = std::thread::spawn(move || {
        // Trusted sender sends NO pairing code and should auto-accept without prompting!
        send_manifest_and_files(sync_b2_addr, &manifest_2, &files_2, None, &mut |_| {})
    });

    assert!(
        poll_until(&mut daemon_b2, Duration::from_secs(3), |d| {
            assert!(d.pending_prompts.is_empty(), "trusted auto-accept must not prompt");
            d.activities
                .iter()
                .any(|a| matches!(a.status, TransferStatus::Completed { .. }))
        }),
        "auto-accepted transfer should complete after daemon restart"
    );
    let done2 = push_auto.join().unwrap().unwrap();
    assert_eq!(done2.files_written, 1);
    assert!(daemon_b2.config.default_dest_dir.join("peak_02.wav").is_file());

    // 6. Revocation: revoke trust on receiver -> sender is rejected without pairing code again!
    daemon_b2.revoke_trust("dev-sender-a");
    assert!(daemon_b2.saved_trusted_peers().is_empty());

    let (manifest_3, files_3) = build_sample_manifest(
        &src_dir,
        "dev-sender-a",
        "Mini-PC",
        "after_revoke_03.wav",
        b"AFTER-REVOKE-3",
        "Peak Hour",
    );
    let err_revoked = send_manifest_and_files(sync_b2_addr, &manifest_3, &files_3, None, &mut |_| {})
        .unwrap_err();
    assert!(matches!(err_revoked, SyncError::Declined(_)));

    daemon_a.shutdown();
    daemon_b2.shutdown();
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn two_daemons_outbound_pull_fallback_and_firewall_probe_distinction() {
    let root = scratch_dir("pull-fallback");
    let (cfg_sender, cfg_path_sender) =
        make_daemon_config(&root, "sender", "dev-sender-pull", "Studio-PC", "334455");
    let (cfg_recv, cfg_path_recv) =
        make_daemon_config(&root, "receiver", "dev-recv-pull", "Booth-Laptop", "778899");

    let mut sender = CombineLinkDaemon::start(cfg_sender, cfg_path_sender, true).unwrap();
    let mut receiver = CombineLinkDaemon::start(cfg_recv, cfg_path_recv, true).unwrap();

    let sender_addr = sender.sync_addr().unwrap();
    let receiver_addr = receiver.sync_addr().unwrap();

    // Build sample audio + manifest and register as an Outbound-Pull Offer on sender daemon
    let src_dir = root.join("sender_files");
    let (manifest, files) = build_sample_manifest(
        &src_dir,
        "dev-sender-pull",
        "Studio-PC",
        "outbound_pull_track.flac",
        b"OUTBOUND-PULL-FLAC-PAYLOAD-0123456789ABCDEF",
        "Festival Pull",
    );
    let offer_id = sender.register_pull_offer(manifest.clone(), &files).unwrap();

    // Sender notifies receiver of the PullOfferNotice using receiver's pairing code
    sender
        .send_pull_offer_to_peer(
            receiver_addr,
            &PullOfferNotice {
                offer_id: offer_id.clone(),
                sender_device_id: "dev-sender-pull".into(),
                sender_name: "Studio-PC".into(),
                sender_addr: sender_addr.ip().to_string(),
                sender_port: sender_addr.port(),
                scope: manifest.scope,
                scope_label: manifest.summary_text(),
                total_tracks: manifest.tracks.len(),
                total_bytes: manifest.total_bytes,
                pairing_code: Some("778899".into()),
            },
        )
        .unwrap();

    // Receiver daemon polls & surfaces PendingPullOffer
    assert!(
        poll_until(&mut receiver, Duration::from_secs(3), |d| {
            !d.pending_pull_offers.is_empty()
        }),
        "receiver daemon should queue PendingPullOffer"
    );

    // Confirm pairing & accept pull with "Set as default" custom folder + sender offer code
    let custom_pull_dir = root.join("custom_pull_dest");
    receiver.confirm_pull_offer_pairing(0, "778899").unwrap();
    receiver.pending_pull_offers[0].sender_pairing_code_input = "334455".into();
    receiver.pending_pull_offers[0].chosen_dest_dir = custom_pull_dir.display().to_string();
    receiver.pending_pull_offers[0].set_as_default_dest = true;
    receiver.accept_pull_offer(0).unwrap();

    assert!(
        poll_until(&mut receiver, Duration::from_secs(5), |d| {
            d.activities
                .iter()
                .any(|a| matches!(a.status, TransferStatus::Completed { .. }))
        }),
        "outbound pull should complete and import into scratch SQLite DB"
    );

    assert!(custom_pull_dir.join("outbound_pull_track.flac").is_file());
    assert_eq!(receiver.config.default_dest_dir, custom_pull_dir);
    assert_eq!(
        count_library_tracks(&receiver.config.library_db_path),
        Some(1),
        "scratch SQLite library.db should contain 1 imported track"
    );
    let sig = read_ipc_refresh_signal(receiver.config.library_db_path.parent().unwrap());
    assert!(sig.is_some(), "IPC refresh signal should be written for Crate/DECKS");

    let ipc_status = read_ipc_status_file(&receiver.ipc_status_path()).unwrap();
    assert!(ipc_status.online);
    assert_eq!(ipc_status.default_dest_dir, custom_pull_dir);

    // Firewall / blocked TCP vs offline probe check:
    // Stop sender server (port closed) while UDP beacon was seen -> InboundTcpBlockedByFirewall
    sender.shutdown();
    let blocked_probe =
        probe_peer_connection(&sender_addr.ip().to_string(), sender_addr.port(), true, Duration::from_millis(400));
    assert!(matches!(
        blocked_probe,
        PeerReachability::InboundTcpBlockedByFirewall { .. }
    ));
    assert_eq!(
        blocked_probe.label(),
        "UDP beacon seen — inbound TCP blocked by firewall"
    );

    receiver.shutdown();
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn daemon_bridge_bus_dlive_pipe_ptt_tlt_and_companion_roundtrip() {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::sync::mpsc;

    let root = scratch_dir("bridge-bus-e2e");

    // Mock dLive MIDI-over-TCP server
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let tcp_addr = listener.local_addr().unwrap();
    let (tcp_rx_tx, tcp_rx_rx) = mpsc::channel::<Vec<u8>>();
    let server_stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let server_stop_c = server_stop.clone();

    let server_handle = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let _ = stream.set_read_timeout(Some(Duration::from_millis(25)));
        let mut buf = [0u8; 512];
        let mut sent_rx_back = false;
        while !server_stop_c.load(std::sync::atomic::Ordering::Relaxed) {
            if let Ok(n) = stream.read(&mut buf) {
                if n == 0 {
                    break;
                }
                let _ = tcp_rx_tx.send(buf[..n].to_vec());
                if !sent_rx_back {
                    sent_rx_back = true;
                    // Send a dLive RX message back to the bridge (CH 12 Fader -> -4.5 dB).
                    let rx_wire = encode_dlive_message(
                        &DliveMessage::Fader {
                            target: DliveTarget::Input(12),
                            level_db: -4.5,
                        },
                        0,
                    )
                    .unwrap();
                    let _ = stream.write_all(&rx_wire);
                    let _ = stream.flush();
                }
            }
        }
    });

    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let unique_pipe = format!(r"\\.\pipe\combine-link-midi-e2e-{}-{nanos}", std::process::id());

    let (mut cfg, cfg_path) = make_daemon_config(&root, "booth", "dev-booth", "Booth-PC", "246810");
    cfg.bridge_bus = BridgeBusConfig {
        dlive_enabled: true,
        dlive_host: "127.0.0.1".to_string(),
        dlive_port: tcp_addr.port(),
        dlive_base_channel: 0,
        pipe_enabled: true,
        pipe_name: unique_pipe.clone(),
        companion_enabled: true,
        companion_port: 0,
        companion_bind_lan: false,
        companion_token: None,
        pilot_tone: PilotToneConfig {
            enabled: true,
            target_freq_hz: 1_000.0,
            threshold_dbfs: -40.0,
            dropout_holdover_ms: 100,
            failover_scene: 99,
            failover_scene_label: "Inserts Out".to_string(),
        },
        talk_light: TalkLightConfig {
            enabled: true,
            talkback_channel: 64,
            on_air_channel: None,
            threshold_dbfs: -35.0,
            release_ms: 200,
        },
    };
    cfg.save(&cfg_path).unwrap();

    let mut daemon = CombineLinkDaemon::start(cfg, cfg_path.clone(), true).unwrap();

    assert!(
        poll_until(&mut daemon, Duration::from_secs(3), |d| {
            let st = d.bridge_bus_status();
            st.dlive_connected && st.pipe_active && d.companion_addr().is_some()
        }),
        "daemon bridge_bus should connect to mock dLive TCP, pipe, and Companion HTTP"
    );

    // 1. Named Pipe client TX -> dLive TCP -> RX broadcast back to pipe client
    let pipe_file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(&unique_pipe)
        .unwrap();
    let mut pipe_reader = BufReader::new(pipe_file.try_clone().unwrap());
    let mut pipe_writer = pipe_file;

    pipe_writer
        .write_all(b"{\"op\":\"recall_scene\",\"scene\":14}\n")
        .unwrap();
    pipe_writer.flush().unwrap();

    let mut line = String::new();
    pipe_reader.read_line(&mut line).unwrap();
    let ack: serde_json::Value = serde_json::from_str(&line).unwrap();
    assert_eq!(ack["ok"], true);
    assert_eq!(ack["current_scene"], 14);

    let wire1 = tcp_rx_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    assert_eq!(
        DliveMidiParser::new(0).feed(&wire1),
        vec![DliveMessage::SceneRecall { scene_number: 14 }]
    );

    // Read dlive_rx broadcast from pipe
    line.clear();
    pipe_reader.read_line(&mut line).unwrap();
    let rx_ev: serde_json::Value = serde_json::from_str(&line).unwrap();
    assert_eq!(rx_ev["op"], "dlive_rx");
    assert_eq!(rx_ev["summary"], "CH 12 Fader -> -4.5 dB");

    // 2. Companion GET /api/state + POST /api/press (toggle_talkback)
    let comp_addr = daemon.companion_addr().unwrap();
    let mut s1 = TcpStream::connect(comp_addr).unwrap();
    s1.write_all(b"GET /api/state HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
        .unwrap();
    let mut raw1 = String::new();
    s1.read_to_string(&mut raw1).unwrap();
    let snap1: CompanionStateSnapshot =
        serde_json::from_str(raw1.split("\r\n\r\n").nth(1).unwrap()).unwrap();
    assert!(snap1.dlive_connected);
    assert_eq!(snap1.current_scene, Some(14));
    assert!(snap1.buttons.len() >= 10);
    assert!(snap1.buttons.iter().any(|b| b.id == "decks_play_a"));
    assert!(snap1.buttons.iter().any(|b| b.id == "console_chase"));
    assert!(snap1.buttons.iter().any(|b| b.id == "console_panic"));

    // Companion unauthenticated press must be rejected (403 Forbidden), then valid X-Companion-Token succeeds!
    let unauth_req = format!(
        "POST /api/press HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        r#"{"action":"decks_play_pause_a"}"#.len(),
        r#"{"action":"decks_play_pause_a"}"#
    );
    let mut s_unauth = TcpStream::connect(comp_addr).unwrap();
    s_unauth.write_all(unauth_req.as_bytes()).unwrap();
    let mut raw_unauth = String::new();
    s_unauth.read_to_string(&mut raw_unauth).unwrap();
    assert!(raw_unauth.starts_with("HTTP/1.1 403"));

    // Companion suite-wide press: decks_play_pause_a -> updates state + broadcasts pipe JSON!
    let decks_body = r#"{"action":"decks_play_pause_a"}"#;
    let decks_req = format!(
        "POST /api/press HTTP/1.1\r\nHost: localhost\r\nX-Companion-Token: 246810\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        decks_body.len(),
        decks_body
    );
    let mut s_decks = TcpStream::connect(comp_addr).unwrap();
    s_decks.write_all(decks_req.as_bytes()).unwrap();
    let mut raw_decks = String::new();
    s_decks.read_to_string(&mut raw_decks).unwrap();
    let resp_decks: serde_json::Value =
        serde_json::from_str(raw_decks.split("\r\n\r\n").nth(1).unwrap()).unwrap();
    assert_eq!(resp_decks["ok"], true);
    assert_eq!(resp_decks["state"]["deck_a_playing"], true);

    line.clear();
    pipe_reader.read_line(&mut line).unwrap();
    let decks_ev: serde_json::Value = serde_json::from_str(&line).unwrap();
    assert_eq!(decks_ev["op"], "companion_action");
    assert_eq!(decks_ev["action"], "decks_play_pause_a");
    assert_eq!(decks_ev["playing"], true);

    let press_body = r#"{"action":"toggle_talkback"}"#;
    let press_req = format!(
        "POST /api/press HTTP/1.1\r\nHost: localhost\r\nX-Companion-Token: 246810\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        press_body.len(),
        press_body
    );
    let mut s2 = TcpStream::connect(comp_addr).unwrap();
    s2.write_all(press_req.as_bytes()).unwrap();
    let mut raw2 = String::new();
    s2.read_to_string(&mut raw2).unwrap();
    let resp2: serde_json::Value =
        serde_json::from_str(raw2.split("\r\n\r\n").nth(1).unwrap()).unwrap();
    assert_eq!(resp2["ok"], true);
    assert_eq!(resp2["state"]["talk_light"], "TalkbackAmber");

    // Bidirectional Companion /api/feedback: Stage Clock telemetry pushes back into Companion snapshot
    let fb_body = r#"{"stage_clock_playing":true,"stage_clock_bpm":130.0}"#;
    let fb_req = format!(
        "POST /api/feedback HTTP/1.1\r\nHost: localhost\r\nX-Companion-Token: 246810\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        fb_body.len(),
        fb_body
    );
    let mut s_fb = TcpStream::connect(comp_addr).unwrap();
    s_fb.write_all(fb_req.as_bytes()).unwrap();
    let mut raw_fb = String::new();
    s_fb.read_to_string(&mut raw_fb).unwrap();
    let resp_fb: serde_json::Value =
        serde_json::from_str(raw_fb.split("\r\n\r\n").nth(1).unwrap()).unwrap();
    assert_eq!(resp_fb["ok"], true);
    assert_eq!(resp_fb["state"]["stage_clock_playing"], true);
    assert_eq!(resp_fb["state"]["stage_clock_bpm"], 130.0);

    // 3. Goertzel PTT healthy tone -> dropout holdover -> automatic Scene 99 failover TX
    let tone: Vec<f32> = (0..2400)
        .map(|i| 0.25 * (2.0 * std::f32::consts::PI * 1_000.0 * (i as f32 / 48_000.0)).sin())
        .collect();
    assert!(matches!(
        daemon.bridge_bus().feed_pilot_samples(48_000, &tone),
        PilotToneState::ArmedHealthy { .. }
    ));
    let silence = vec![0.0_f32; 7200]; // 150 ms > 100 ms holdover
    assert!(matches!(
        daemon.bridge_bus().feed_pilot_samples(48_000, &silence),
        PilotToneState::FailoverTriggered { .. }
    ));

    // Drain TCP messages until Scene 99 arrives
    let mut found_failover_scene = false;
    let mut parser = DliveMidiParser::new(0);
    for _ in 0..5 {
        if let Ok(bytes) = tcp_rx_rx.recv_timeout(Duration::from_secs(2)) {
            if parser
                .feed(&bytes)
                .contains(&DliveMessage::SceneRecall { scene_number: 99 })
            {
                found_failover_scene = true;
                break;
            }
        }
    }
    assert!(found_failover_scene, "PTT dropout must trigger dLive Scene 99 recall");

    // 4. Verify CombineLinkIpcStatus on disk reflects live dlive_connected, talk_light, pilot_tone, current_scene
    daemon.poll();
    daemon.write_ipc_status(true);
    let ipc = read_ipc_status_file(&daemon.ipc_status_path()).unwrap();
    assert!(ipc.dlive_connected);
    assert_eq!(ipc.current_scene, Some(99));
    assert_eq!(ipc.talk_light, TalkLightState::TalkbackAmber);
    assert_eq!(ipc.pilot_tone, "FailoverTriggered");

    drop(pipe_reader);
    drop(pipe_writer);
    server_stop.store(true, std::sync::atomic::Ordering::Relaxed);
    daemon.shutdown();
    let _ = server_handle.join();
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn daemon_stage_clock_audio_and_guest_ws_loopback() {
    use combine_sync::{NowPlayingTrack, WsLoopbackClient};

    let root = scratch_dir("stage-link-ws-e2e");
    let (mut cfg_master, cfg_path_m) =
        make_daemon_config(&root, "master", "dev-stage-master", "Booth-Master", "111222");
    cfg_master.stage_link.clock_enabled = true;
    cfg_master.stage_link.clock_role = "Master".into();
    cfg_master.stage_link.clock_bpm = 128.0;
    cfg_master.stage_link.stage_audio_enabled = true;
    cfg_master.stage_link.guest_ws_enabled = true;
    cfg_master.save(&cfg_path_m).unwrap();

    let (mut cfg_dj, cfg_path_d) =
        make_daemon_config(&root, "dj2", "dev-stage-dj2", "Booth-DJ2", "333444");
    cfg_dj.stage_link.clock_enabled = true;
    cfg_dj.stage_link.clock_role = "Dj".into();
    cfg_dj.stage_link.clock_bpm = 120.0;
    cfg_dj.stage_link.stage_audio_enabled = true;
    cfg_dj.stage_link.jitter_buffer_ms = 2.0;
    cfg_dj.save(&cfg_path_d).unwrap();

    let mut d_master = CombineLinkDaemon::start(cfg_master, cfg_path_m, true).unwrap();
    let mut d_dj = CombineLinkDaemon::start(cfg_dj, cfg_path_d, true).unwrap();

    d_master.set_stage_clock_transport(128.0, true, Some(1.0));
    d_master.add_stage_clock_target(d_dj.stage_clock_addr().unwrap());

    assert!(
        poll_until(&mut d_dj, Duration::from_secs(3), |d| {
            let st = d.stage_clock_status();
            st.peer_count >= 1 && (st.bpm - 128.0).abs() < 1e-6 && st.playing
        }),
        "DJ2 daemon should follow Master UDP beat-clock"
    );

    // Stream stereo PCM over Wired Stage Audio UDP loopback
    let dj_audio_addr = d_dj.stage_audio_addr().unwrap();
    let samples = [1200i16, -1200i16].repeat(96); // 96 stereo frames (2 ms @ 48 kHz)
    d_master
        .stage_audio_stream()
        .send_stereo_i16(dj_audio_addr, &samples)
        .unwrap();
    assert!(
        poll_until(&mut d_dj, Duration::from_secs(3), |d| {
            d.stage_audio_stats().packets_received >= 1
        }),
        "DJ2 daemon should receive stereo PCM stage audio packet"
    );
    let popped = d_dj.stage_audio_stream().pop_frames_i16(96);
    assert_eq!(popped, samples);

    let pf = d_master.run_stage_link_preflight_sync(false);
    assert!(pf.udp_clock_reachable);
    assert_eq!(pf.overall_status, "PASS");

    // Guest WebSocket Companion door on Master daemon (token-gated)
    let ws_addr = d_master.ws_guest_addr().unwrap();
    assert!(
        WsLoopbackClient::connect(ws_addr, "/ws?scope=request").is_err(),
        "unauthenticated request scope WS should be rejected"
    );
    assert!(
        WsLoopbackClient::connect(ws_addr, "/ws?scope=curate").is_err(),
        "unauthenticated curate scope WS should be rejected"
    );

    let ws = d_master.ws_guest().expect("guest WS should be enabled");
    ws.set_now_playing(NowPlayingTrack {
        deck: "A".into(),
        title: "Loopback Anthem".into(),
        artist: "Combine".into(),
        bpm: Some(128.0),
        key: "8A".into(),
        uid_hex: "00112233445566778899aabbccddeeff".into(),
        started_at_ms: 1_700_000_000_000,
    });
    let req_tok = d_master.config.stage_link.ws_request_token.clone();
    let mut client =
        WsLoopbackClient::connect(ws_addr, &format!("/ws?scope=request&token={req_tok}"))
            .unwrap();
    let snap: serde_json::Value = serde_json::from_str(&client.recv_text().unwrap()).unwrap();
    assert_eq!(snap["snapshot"]["now_playing"]["title"], "Loopback Anthem");
    client
        .send_text(r#"{"type":"enqueue","title":"Next Track","artist":"Guest"}"#)
        .unwrap();
    assert!(
        poll_until(&mut d_master, Duration::from_secs(2), |d| {
            d.ws_guest()
                .map(|w| w.pending_guest_requests().len() == 1)
                .unwrap_or(false)
        }),
        "enqueue over WS should appear in GuestRequest queue"
    );

    d_master.poll();
    d_master.write_ipc_status(true);
    let ipc = read_ipc_status_file(&d_master.ipc_status_path()).unwrap();
    assert!(ipc.stage_clock_running);
    assert!(ipc.stage_audio_running);
    assert!(ipc.guest_ws_listening);
    assert!(ipc.guest_ws_clients >= 1);

    client.close();
    d_master.shutdown();
    d_dj.shutdown();
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn daemon_remote_browse_preview_two_way_delta_sync_and_conflict_resolution() {
    use combine_sync::{
        apply_local_field_edits, import_manifest_to_library, PeerDevice, SyncConflictResolution,
        SyncDeltaPolicy, SyncEditOrigin, SyncFieldId, SyncFieldValue, PROTOCOL_VERSION,
    };

    let root = scratch_dir("mesh-delta-e2e");
    let (cfg_prep, cfg_path_p) = make_daemon_config(&root, "prep", "dev-prep", "Prep-PC", "654321");
    let (cfg_gig, cfg_path_g) = make_daemon_config(&root, "gig", "dev-gig", "Gig-Laptop", "789012");

    // Seed identical audio content into both Crate scratch DBs via import_manifest_to_library
    let mut wav = Vec::from(&b"RIFF\x24\x00\x00\x00WAVEfmt \x10\x00\x00\x00\x01\x00\x02\x00\x80\xbb\x00\x00\x00\xee\x02\x00\x04\x00\x10\x00data\x00\x01\x00\x00"[..]);
    wav.extend(std::iter::repeat_n(0x42u8, 256));

    let prep_src = root.join("prep_media");
    let (mut m_prep, _) =
        build_sample_manifest(&prep_src, "dev-prep", "Prep-PC", "peak_cut.wav", &wav, "Peak Set");
    m_prep.tracks[0].title = "Peak Cut".into();
    m_prep.tracks[0].artist = "DJ Prep".into();
    let shared_uid = m_prep.tracks[0].uid_hex.clone();

    let prep_dest = cfg_prep.default_dest_dir.clone();
    std::fs::write(prep_dest.join("peak_cut.wav"), &wav).unwrap();
    import_manifest_to_library(
        &cfg_prep.library_db_path,
        &cfg_prep.session_db_path,
        &prep_dest,
        &m_prep,
    )
    .unwrap();

    let gig_dest = cfg_gig.default_dest_dir.clone();
    std::fs::write(gig_dest.join("peak_cut.wav"), &wav).unwrap();
    import_manifest_to_library(
        &cfg_gig.library_db_path,
        &cfg_gig.session_db_path,
        &gig_dest,
        &m_prep,
    )
    .unwrap();

    // Concurrent local edits: Prep edits Genre + Comment("Prep Note"); Gig edits Comment("Gig Note")
    apply_local_field_edits(
        &cfg_prep.library_db_path,
        &cfg_prep.session_db_path,
        &shared_uid,
        SyncEditOrigin {
            user: "PrepUser".into(),
            machine_id: "dev-prep".into(),
            machine_name: "Prep-PC".into(),
            updated_at_ms: 1_700_000_010_000,
        },
        vec![
            (SyncFieldId::Genre, SyncFieldValue::Text("Techno".into())),
            (SyncFieldId::Comment, SyncFieldValue::Text("Prep Note".into())),
        ],
    )
    .unwrap();
    apply_local_field_edits(
        &cfg_gig.library_db_path,
        &cfg_gig.session_db_path,
        &shared_uid,
        SyncEditOrigin {
            user: "GigUser".into(),
            machine_id: "dev-gig".into(),
            machine_name: "Gig-Laptop".into(),
            updated_at_ms: 1_700_000_020_000,
        },
        vec![(SyncFieldId::Comment, SyncFieldValue::Text("Gig Note".into()))],
    )
    .unwrap();

    let mut d_prep = CombineLinkDaemon::start(cfg_prep, cfg_path_p, true).unwrap();
    let mut d_gig = CombineLinkDaemon::start(cfg_gig, cfg_path_g, true).unwrap();
    let prep_addr = d_prep.sync_addr().unwrap();

    let prep_peer = PeerDevice {
        device_id: "dev-prep".into(),
        name: "Prep-PC".into(),
        apps: vec!["Crate".into()],
        addr: prep_addr.ip().to_string(),
        sync_port: prep_addr.port(),
        protocol_version: PROTOCOL_VERSION,
        track_count: 1,
        last_seen_ms: 1_700_000_020_000,
        online: true,
        trusted: false,
        pairing_code: Some("654321".into()),
    };

    // 1. Wrong pairing code on remote browse fails closed, valid pairing code returns catalog
    assert!(d_gig
        .browse_remote_peer_sync(&prep_peer, Some("000999"), None, None)
        .is_err());
    let catalog = d_gig
        .browse_remote_peer_sync(&prep_peer, Some("654321"), None, None)
        .unwrap();
    assert_eq!(catalog.tracks.len(), 1);
    assert_eq!(catalog.tracks[0].title, "Peak Cut");

    // 2. Look-and-Copy Pre-Listen stream preview reads audio header cleanly
    let preview = d_gig
        .preview_remote_track_sync(&prep_peer, Some("654321"), &shared_uid, "DJ Prep - Peak Cut")
        .unwrap();
    assert!(preview.summary.contains("48000 Hz"));
    assert!(preview.buffered_bytes > 0);

    // 3. Bidirectional SyncDelta under FlagManual detects the concurrent Comment clash while merging Genre
    d_gig.sync_policy = SyncDeltaPolicy::FlagManual;
    let (_resp, rep_opt) = d_gig
        .sync_delta_with_peer_sync(&prep_peer, Some("654321"))
        .unwrap();
    let rep = rep_opt.expect("Gig daemon should produce local merge report");
    assert!(rep.fields_merged >= 1);
    assert_eq!(d_gig.pending_conflicts.len(), 1);
    assert_eq!(d_gig.pending_conflicts[0].field, SyncFieldId::Comment);

    // Verify IPC refresh signal was written
    let gig_lib_dir = d_gig.config.library_db_path.parent().unwrap().to_path_buf();
    assert!(read_ipc_refresh_signal(&gig_lib_dir).is_some());

    // 4. Resolve SyncConflict via KeepRemote -> pending_conflicts clears
    let cid = d_gig.pending_conflicts[0].conflict_id.clone();
    d_gig
        .resolve_sync_conflict(&cid, SyncConflictResolution::KeepRemote)
        .unwrap();
    assert!(d_gig.pending_conflicts.is_empty());

    d_prep.shutdown();
    d_gig.shutdown();
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn daemon_prolink_two_players_and_follower_loopback() {
    use combine_sync::ProlinkEmulatorPlayer;

    let root = scratch_dir("prolink-e2e");
    let (mut cfg, cfg_path) =
        make_daemon_config(&root, "follower", "dev-prolink-fol", "Combine-Booth", "556677");
    cfg.stage_link.prolink_enabled = true;
    cfg.save(&cfg_path).unwrap();

    let mut daemon = CombineLinkDaemon::start(cfg, cfg_path, true).unwrap();
    let (ka_addr, beat_addr, st_addr) = daemon
        .prolink_addrs()
        .expect("prolink UDP sockets must bind when enabled");

    let mut p1 = ProlinkEmulatorPlayer::new(1, "CDJ-3000-A", 128.0, ka_addr, beat_addr, st_addr)
        .unwrap();
    p1.is_master = true;
    p1.on_air = true;
    p1.pitch = 2.0; // effective 130.56 BPM

    let mut p2 = ProlinkEmulatorPlayer::new(2, "CDJ-3000-B", 128.0, ka_addr, beat_addr, st_addr)
        .unwrap();
    p2.is_master = false;
    p2.on_air = false;
    p2.pitch = 2.0;

    p1.send_keepalive().unwrap();
    p2.send_keepalive().unwrap();
    for _ in 0..3 {
        p1.step_and_send_beat().unwrap();
        p2.step_and_send_beat().unwrap();
        std::thread::sleep(Duration::from_millis(20));
    }

    assert!(
        poll_until(&mut daemon, Duration::from_secs(3), |d| {
            let st = d.prolink_status();
            st.locked && st.peers.len() == 2 && st.beat_count >= 3
        }),
        "CombineLinkDaemon should lock tempo and beat phase to two Pro DJ Link players"
    );

    let st = daemon.prolink_status();
    assert_eq!(st.master_player, Some(1));
    assert!((st.locked_bpm - 130.56).abs() < 0.05);
    assert_eq!(st.beat_within_bar, 3);

    daemon.write_ipc_status(true);
    let ipc = read_ipc_status_file(&daemon.ipc_status_path()).unwrap();
    assert!(ipc.prolink_running);
    assert!(ipc.prolink_locked);
    assert_eq!(ipc.prolink_peers, 2);
    assert!((ipc.prolink_bpm - 130.56).abs() < 0.05);

    // Toggling off closes sockets cleanly
    daemon.set_prolink_enabled(false);
    assert!(daemon.prolink_addrs().is_none());
    assert!(!daemon.prolink_status().running);

    daemon.shutdown();
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn daemon_mdns_discovery_mobile_foh_companion_and_bidirectional_prolink_leader() {
    use combine_sync::NowPlayingTrack;
    use std::io::{Read, Write};
    use std::net::TcpStream;

    let root = scratch_dir("mesh-foh-prolink");
    let (mut cfg_a, cfg_path_a) =
        make_daemon_config(&root, "booth_a", "dev-booth-a", "Booth-Main", "314159");
    cfg_a.stage_link.prolink_enabled = true;
    cfg_a.stage_link.prolink_role = "Leader".to_string();
    cfg_a.stage_link.guest_ws_enabled = true;
    cfg_a.bridge_bus.companion_enabled = true;
    cfg_a.bridge_bus.companion_port = 0;
    cfg_a.bridge_bus.companion_token = Some("314159".to_string());
    cfg_a.save(&cfg_path_a).unwrap();

    let (mut cfg_b, cfg_path_b) =
        make_daemon_config(&root, "booth_b", "dev-booth-b", "Booth-Backup", "271828");
    cfg_b.stage_link.prolink_enabled = true;
    cfg_b.stage_link.prolink_role = "Follower".to_string();
    cfg_b.save(&cfg_path_b).unwrap();

    let mut d_a = CombineLinkDaemon::start(cfg_a, cfg_path_a, true).unwrap();
    let mut d_b = CombineLinkDaemon::start(cfg_b, cfg_path_b, true).unwrap();

    // 1. mDNS `_combine-sync._tcp.local.` loopback discovery
    let mdns_b = d_b.mdns_discovery_addr().expect("mDNS socket should bind");
    d_a.add_mdns_discovery_target(mdns_b);
    assert!(
        poll_until(&mut d_b, Duration::from_secs(3), |d| {
            d.online_peers().iter().any(|p| p.device_id == "dev-booth-a")
        }),
        "Booth-Backup should discover Booth-Main via _combine-sync._tcp.local. mDNS"
    );

    // 2. Bidirectional Pro DJ Link Leader (d_a) -> Follower (d_b)
    let (ka_b, beat_b, st_b) = d_b.prolink_addrs().unwrap();
    d_a.prolink_handle().add_peer_targets(ka_b, beat_b, st_b);
    d_a.set_prolink_transport(129.0, true, 0.0, Some(1));
    assert!(
        poll_until(&mut d_b, Duration::from_secs(3), |d| {
            let st = d.prolink_status();
            st.locked && (st.locked_bpm - 129.0).abs() < 0.1 && st.beat_count >= 1
        }),
        "Follower daemon should lock to Leader daemon over Pro DJ Link UDP"
    );

    // 3. Mobile/Tablet HTML5 Web Companion exposes live track status, Talk Light toggle & FOH faders
    d_a.ws_guest().unwrap().set_now_playing(NowPlayingTrack {
        deck: "A".into(),
        title: "Festival ID".into(),
        artist: "Mainstage".into(),
        bpm: Some(129.0),
        key: "9A".into(),
        uid_hex: "00112233445566778899aabbccddeeff".into(),
        started_at_ms: 1_700_000_000_000,
    });
    d_a.poll();

    let comp_addr = d_a.companion_addr().unwrap();
    let mut s_page = TcpStream::connect(comp_addr).unwrap();
    s_page
        .write_all(b"GET /mobile HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
        .unwrap();
    let mut html = String::new();
    s_page.read_to_string(&mut html).unwrap();
    assert!(html.contains("Festival ID"));
    assert!(html.contains("Wireless FOH Faders"));
    assert!(html.contains("Toggle Talk Light"));

    let fader_body = r#"{"target":"Main LR","level_db":-2.5}"#;
    let fader_req = format!(
        "POST /api/fader HTTP/1.1\r\nHost: localhost\r\nX-Companion-Token: 314159\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        fader_body.len(),
        fader_body
    );
    let mut s_f = TcpStream::connect(comp_addr).unwrap();
    s_f.write_all(fader_req.as_bytes()).unwrap();
    let mut f_resp = String::new();
    s_f.read_to_string(&mut f_resp).unwrap();
    assert!(f_resp.starts_with("HTTP/1.1 200 OK"));
    assert!(f_resp.contains("\"prolink_locked\":true"));
    assert!(f_resp.contains("-2.5"));

    d_a.shutdown();
    d_b.shutdown();
    let _ = std::fs::remove_dir_all(&root);
}
