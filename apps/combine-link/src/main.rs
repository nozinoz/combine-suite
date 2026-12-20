#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use combine_link::daemon::{default_config_path, CombineLinkConfig, CombineLinkDaemon, TransferActivity, TransferStatus};
use combine_link::tray::TrayController;
use combine_link::ui::{CombineLinkApp, LinkTab, POPOVER_HEIGHT, POPOVER_WIDTH};
use eframe::egui;
use std::path::PathBuf;

fn parse_arg_value(args: &[String], flag: &str) -> Option<PathBuf> {
    args.windows(2)
        .find(|w| w[0] == flag)
        .map(|w| PathBuf::from(&w[1]))
}

fn parse_tab_arg(args: &[String]) -> LinkTab {
    let raw = args
        .windows(2)
        .find(|w| w[0] == "--tab")
        .map(|w| w[1].trim().to_ascii_lowercase());
    match raw.as_deref() {
        Some("bridges") | Some("stage") | Some("stage-bridges") => LinkTab::StageBridges,
        Some("diagnostics") | Some("diag") => LinkTab::Diagnostics,
        _ => LinkTab::DevicesAndTransfers,
    }
}

fn seed_demo_state(daemon: &mut CombineLinkDaemon, temp_root: &std::path::Path) {
    use combine_sync::{PeerDevice, SyncConflict, SyncEditOrigin, SyncFieldId, SyncFieldValue};

    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(1_700_000_000_000);

    daemon.registry.upsert_manual(PeerDevice {
        device_id: "dev-gig-laptop".to_string(),
        name: "Gig-Laptop".to_string(),
        apps: vec!["Crate".to_string(), "DECKS".to_string()],
        addr: "192.168.10.22".to_string(),
        sync_port: 47422,
        protocol_version: combine_sync::PROTOCOL_VERSION,
        track_count: 1420,
        last_seen_ms: now_ms,
        online: true,
        trusted: true,
        pairing_code: Some("482913".to_string()),
    });
    daemon.registry.upsert_manual(PeerDevice {
        device_id: "dev-foh-prep".to_string(),
        name: "FOH-Prep-PC".to_string(),
        apps: vec!["Crate".to_string()],
        addr: "192.168.10.14".to_string(),
        sync_port: 47422,
        protocol_version: combine_sync::PROTOCOL_VERSION,
        track_count: 865,
        last_seen_ms: now_ms,
        online: true,
        trusted: false,
        pairing_code: Some("915204".to_string()),
    });

    daemon.config.default_dest_dir = temp_root.join("Incoming");
    daemon.config.library_db_path = temp_root.join("library.db");
    daemon.config.session_db_path = temp_root.join("session.db");

    daemon.run_stage_link_preflight_sync(false);
    daemon.set_stage_clock_transport(126.0, true, Some(2.0));

    {
        use combine_sync::{ProlinkBeatPacket, ProlinkStatusPacket};
        let from_p1: std::net::SocketAddr = "192.168.10.51:50001".parse().unwrap();
        let from_p2: std::net::SocketAddr = "192.168.10.52:50001".parse().unwrap();
        let p1_status = ProlinkStatusPacket {
            device_name: "CDJ-3000-A".to_string(),
            player_number: 1,
            is_playing: true,
            is_master: true,
            is_synced: false,
            on_air: true,
            pitch: 2.0,
            bpm: 128.0,
            beat_count: 16,
            beat_within_bar: 4,
            packet_counter: 1,
        };
        let p1_beat = ProlinkBeatPacket {
            device_name: "CDJ-3000-A".to_string(),
            player_number: 1,
            next_beat_ms: 460,
            second_beat_ms: 919,
            next_bar_ms: 460,
            fourth_beat_ms: 1838,
            second_bar_ms: 2298,
            eighth_bar_ms: 13327,
            pitch: 2.0,
            bpm: 128.0,
            beat_within_bar: 4,
        };
        let p2_status = ProlinkStatusPacket {
            device_name: "CDJ-3000-B".to_string(),
            player_number: 2,
            is_playing: true,
            is_master: false,
            is_synced: true,
            on_air: false,
            pitch: 2.0,
            bpm: 128.0,
            beat_count: 16,
            beat_within_bar: 4,
            packet_counter: 1,
        };
        daemon.prolink_handle().ingest_packet(&p1_status.encode_bytes(), from_p1);
        daemon.prolink_handle().ingest_packet(&p1_beat.encode_bytes(), from_p1);
        daemon.prolink_handle().ingest_packet(&p2_status.encode_bytes(), from_p2);
    }

    daemon.sync_policy = combine_sync::SyncDeltaPolicy::FlagManual;
    daemon.last_sync_status = Some("Synced delta rev 42 · 1 conflict awaiting review".to_string());
    daemon.activities.push(TransferActivity {
        transfer_id: "demo-tx-1".to_string(),
        sender_name: "Gig-Laptop".to_string(),
        status: TransferStatus::Completed {
            summary: combine_sync::TransferCompleteResponse {
                transfer_id: "demo-tx-1".to_string(),
                files_written: 12,
                imported_created: 12,
                imported_existing: 12,
                playlists_created: 2,
                gigs_recorded: 1,
                db_rev: 42,
            },
            dest_dir: temp_root.join("Incoming"),
        },
        updated_ms: now_ms,
    });
    daemon.pending_conflicts.push(SyncConflict {
        conflict_id: "demo-conflict-1".to_string(),
        uid_hex: "00112233445566778899aabbccddeeff".to_string(),
        sha256: "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".to_string(),
        track_label: "Club Anthem (Extended Mix)".to_string(),
        field: SyncFieldId::Comment,
        local_value: SyncFieldValue::Text("Peak Hour Intro Cut".to_string()),
        local_origin: SyncEditOrigin {
            user: "PrepDJ".to_string(),
            machine_id: daemon.config.device_id.clone(),
            machine_name: daemon.config.device_name.clone(),
            updated_at_ms: now_ms,
        },
        remote_value: SyncFieldValue::Text("Skip Breakdown → Drop 2".to_string()),
        remote_origin: SyncEditOrigin {
            user: "StageDJ".to_string(),
            machine_id: "dev-gig-laptop".to_string(),
            machine_name: "Gig-Laptop".to_string(),
            updated_at_ms: now_ms - 5_000,
        },
        resolved_to: None,
        resolution_note: String::new(),
        detected_at_ms: now_ms,
    });
}

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--build-info") {
        println!(
            "combine-link version={} service={}",
            env!("CARGO_PKG_VERSION"),
            combine_sync::SERVICE_TYPE
        );
        return Ok(());
    }
    if args.iter().any(|a| a == "--headless-check") {
        let cfg_path = parse_arg_value(&args, "--config").unwrap_or_else(default_config_path);
        let cfg = CombineLinkConfig::load_or_default(&cfg_path);
        println!(
            "combine-link headless check ok: device={} incoming={} config={} discovery_port={} transfer_port={} dlive={} pipe={} companion_enabled={}",
            cfg.device_name,
            cfg.default_dest_dir.display(),
            cfg_path.display(),
            cfg.discovery_port,
            cfg.transfer_port,
            cfg.bridge_bus.dlive_endpoint(),
            cfg.bridge_bus.effective_pipe_name(),
            cfg.bridge_bus.companion_enabled
        );
        return Ok(());
    }

    let demo = args.iter().any(|a| a == "--demo");
    let screenshot = parse_arg_value(&args, "--screenshot");
    let initial_tab = parse_tab_arg(&args);
    let minimized = args.iter().any(|a| a == "--minimized") && screenshot.is_none();
    let loopback_only =
        demo || screenshot.is_some() || std::env::var_os("COMBINE_LINK_LOOPBACK").is_some();

    let scratch_root = (demo || screenshot.is_some()).then(|| {
        let dir = std::env::temp_dir().join(format!("combine-link-demo-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(dir.join("Incoming"));
        dir
    });

    let cfg_path = parse_arg_value(&args, "--config").unwrap_or_else(|| {
        if let Some(ref root) = scratch_root {
            root.join("combine-link.json")
        } else {
            default_config_path()
        }
    });
    let mut cfg = CombineLinkConfig::load_or_default(&cfg_path);
    if demo {
        if let Some(ref root) = scratch_root {
            cfg.device_name = "Prep-Booth-PC".to_string();
            cfg.default_dest_dir = root.join("Incoming");
            cfg.library_db_path = root.join("library.db");
            cfg.session_db_path = root.join("session.db");
            cfg.local_pairing_code = "649201".to_string();
            cfg.stage_link.clock_enabled = true;
            cfg.stage_link.clock_role = "Master".to_string();
            cfg.stage_link.clock_bpm = 126.0;
            cfg.stage_link.stage_audio_enabled = true;
            cfg.stage_link.guest_ws_enabled = true;
            cfg.stage_link.prolink_enabled = true;
            cfg.bridge_bus.companion_enabled = true;
            cfg.bridge_bus.companion_port = 0;
        }
    }
    if !cfg_path.exists() {
        let _ = cfg.save(&cfg_path);
    }
    let initial_auto_accept = cfg.auto_accept_trusted;
    if cfg.device_name.trim().is_empty() {
        cfg.device_name = combine_sync::default_device_name();
    }

    let mut daemon = CombineLinkDaemon::start(cfg, cfg_path, loopback_only)
        .unwrap_or_else(|e| panic!("failed to start Combine Link daemon: {e}"));
    if demo {
        if let Some(ref root) = scratch_root {
            seed_demo_state(&mut daemon, root);
        }
    }

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Combine Link")
        .with_inner_size([POPOVER_WIDTH, POPOVER_HEIGHT])
        .with_min_inner_size([400.0, 460.0])
        .with_visible(!minimized);
    if screenshot.is_some() {
        // Render offscreen deterministically without flashing over the active desktop.
        viewport = viewport
            .with_position(egui::pos2(-32000.0, -32000.0))
            .with_taskbar(false);
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "Combine Link",
        options,
        Box::new(move |_cc| {
            let tray = if screenshot.is_some() {
                None
            } else {
                match TrayController::create(initial_auto_accept) {
                    Ok(t) => Some(t),
                    Err(e) => {
                        daemon.last_error = Some(format!("System tray unavailable: {e}"));
                        None
                    }
                }
            };
            Ok(Box::new(CombineLinkApp::new(
                daemon,
                tray,
                minimized,
                screenshot,
                initial_tab,
            )))
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_parses_screenshot_and_tab_flags() {
        let args = vec![
            "combine-link.exe".to_string(),
            "--demo".to_string(),
            "--tab".to_string(),
            "bridges".to_string(),
            "--screenshot".to_string(),
            "out.png".to_string(),
        ];
        assert_eq!(parse_arg_value(&args, "--screenshot"), Some(PathBuf::from("out.png")));
        assert_eq!(parse_tab_arg(&args), LinkTab::StageBridges);
        assert_eq!(
            parse_tab_arg(&["combine-link.exe".to_string()]),
            LinkTab::DevicesAndTransfers
        );
    }
}
