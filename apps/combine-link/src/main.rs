#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use combine_link::daemon::{default_config_path, CombineLinkConfig, CombineLinkDaemon};
use combine_link::tray::TrayController;
use combine_link::ui::CombineLinkApp;
use eframe::egui;
use std::path::PathBuf;

fn parse_config_arg(args: &[String]) -> Option<PathBuf> {
    args.windows(2)
        .find(|w| w[0] == "--config")
        .map(|w| PathBuf::from(&w[1]))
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
        let cfg_path = parse_config_arg(&args).unwrap_or_else(default_config_path);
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

    let minimized = args.iter().any(|a| a == "--minimized");
    let loopback_only = std::env::var_os("COMBINE_LINK_LOOPBACK").is_some();
    let cfg_path = parse_config_arg(&args).unwrap_or_else(default_config_path);
    let mut cfg = CombineLinkConfig::load_or_default(&cfg_path);
    if !cfg_path.exists() {
        let _ = cfg.save(&cfg_path);
    }
    let initial_auto_accept = cfg.auto_accept_trusted;
    if cfg.device_name.trim().is_empty() {
        cfg.device_name = combine_sync::default_device_name();
    }

    let mut daemon = CombineLinkDaemon::start(cfg, cfg_path, loopback_only)
        .unwrap_or_else(|e| panic!("failed to start Combine Link daemon: {e}"));

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Combine Link")
            .with_inner_size([480.0, 660.0])
            .with_min_inner_size([400.0, 460.0])
            .with_visible(!minimized),
        ..Default::default()
    };

    eframe::run_native(
        "Combine Link",
        options,
        Box::new(move |_cc| {
            let tray = match TrayController::create(initial_auto_accept) {
                Ok(t) => Some(t),
                Err(e) => {
                    daemon.last_error = Some(format!("System tray unavailable: {e}"));
                    None
                }
            };
            Ok(Box::new(CombineLinkApp::new(daemon, tray, minimized)))
        }),
    )
}
