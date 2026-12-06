#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod daemon;
mod tray;
mod ui;

use daemon::{default_config_path, CombineLinkConfig, CombineLinkDaemon};
use eframe::egui;
use tray::TrayController;
use ui::CombineLinkApp;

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
        let cfg = CombineLinkConfig::default();
        println!(
            "combine-link headless check ok: device={} incoming={} discovery_port={} transfer_port={}",
            cfg.device_name,
            cfg.default_dest_dir.display(),
            cfg.discovery_port,
            cfg.transfer_port
        );
        return Ok(());
    }

    let minimized = args.iter().any(|a| a == "--minimized");
    let cfg_path = default_config_path();
    let cfg = CombineLinkConfig::load_or_default(&cfg_path);
    let daemon = CombineLinkDaemon::start(cfg, cfg_path, false)
        .unwrap_or_else(|e| panic!("failed to start Combine Link daemon: {e}"));

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Combine Link")
            .with_inner_size([460.0, 520.0])
            .with_min_inner_size([380.0, 420.0])
            .with_visible(!minimized),
        ..Default::default()
    };

    eframe::run_native(
        "Combine Link",
        options,
        Box::new(move |_cc| {
            let tray = TrayController::create().ok();
            Ok(Box::new(CombineLinkApp::new(daemon, tray, minimized)))
        }),
    )
}
