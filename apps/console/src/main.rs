//! Combine Console — watch-only second-process monitor for Combine Engine (`Scope::Observe`).

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod foh_io;
mod lighting;
mod pipe_client;
mod telemetry;
mod ui;

use eframe::egui;
use foh_io::FohWorker;
use lighting::LightingEngine;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use telemetry::{now_epoch_ms, TelemetryStore};
use ui::ConsoleUiState;

const BUILD_INFO: &str = "app=combine-console version=0.3.0 scope=observe+control transport=pipe+file";

struct ShotState {
    path: PathBuf,
    frames: u32,
    requested: bool,
    done: Arc<AtomicBool>,
}

struct ConsoleApp {
    store: TelemetryStore,
    lighting: LightingEngine,
    foh: FohWorker,
    ui_state: ConsoleUiState,
    last_poll: Instant,
    shot: Option<ShotState>,
}

impl ConsoleApp {
    fn new(ctx: &egui::Context, demo: bool, shot_path: Option<PathBuf>) -> Self {
        ui::install_theme(ctx);
        let store = TelemetryStore::new(demo);
        let shot = shot_path.map(|path| ShotState {
            path,
            frames: 0,
            requested: false,
            done: Arc::new(AtomicBool::new(false)),
        });
        Self {
            store,
            lighting: LightingEngine::new(),
            foh: FohWorker::new(),
            ui_state: ConsoleUiState::default(),
            last_poll: Instant::now(),
            shot,
        }
    }

    fn step_screenshot(&mut self, ctx: &egui::Context) {
        let Some(shot) = self.shot.as_mut() else {
            return;
        };
        ctx.request_repaint();
        shot.frames += 1;
        if shot.frames >= 30 && !shot.requested {
            shot.requested = true;
            let path = shot.path.clone();
            let done = shot.done.clone();
            if let Some(parent) = path.parent() {
                if !parent.as_os_str().is_empty() {
                    let _ = std::fs::create_dir_all(parent);
                }
            }
            ctx.request_screenshot(move |img| {
                let [w, h] = img.size;
                let mut bytes = Vec::with_capacity(w * h * 4);
                for c in &img.pixels {
                    bytes.extend_from_slice(&c.to_srgba_unmultiplied());
                }
                if let Some(im) = image::RgbaImage::from_raw(w as u32, h as u32, bytes) {
                    let _ = im.save(&path);
                }
                done.store(true, Ordering::SeqCst);
            });
        }
        if shot.done.load(Ordering::SeqCst) || shot.frames > 360 {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

impl eframe::App for ConsoleApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();

        if self.last_poll.elapsed() >= Duration::from_millis(200) {
            self.store.poll();
            if let Some(ref snap) = self.store.snapshot {
                self.lighting.process_snapshot(snap, now_epoch_ms());
                if self.foh.status().recording {
                    if let Some(deck) = snap.decks.iter().find(|d| d.playing && !d.title.trim().is_empty()) {
                        self.foh.record_cue_marker(&format!("Deck {}", deck.id), &deck.title);
                    }
                }
            }
            self.last_poll = Instant::now();
        }
        if self.shot.is_none() {
            ctx.request_repaint_after(Duration::from_millis(200));
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ui, |ui| {
                ui::render(
                    ui,
                    &mut self.store,
                    &mut self.lighting,
                    &mut self.foh,
                    &mut self.ui_state,
                );
            });

        self.step_screenshot(&ctx);
    }
}

#[derive(Debug, PartialEq, Eq)]
struct CliArgs {
    build_info: bool,
    demo: bool,
    screenshot: Option<PathBuf>,
}

fn parse_args<I, S>(args: I) -> CliArgs
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut build_info = false;
    let mut demo = false;
    let mut screenshot = None;
    let mut it = args.into_iter().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_ref() {
            "--build-info" => build_info = true,
            "--demo" => demo = true,
            "--screenshot" => {
                if let Some(p) = it.next() {
                    screenshot = Some(PathBuf::from(p.as_ref()));
                }
            }
            _ => {}
        }
    }
    CliArgs {
        build_info,
        demo,
        screenshot,
    }
}

fn main() -> eframe::Result<()> {
    let cli = parse_args(std::env::args());
    if cli.build_info {
        use std::io::Write;
        let _ = writeln!(std::io::stdout(), "{BUILD_INFO}");
        return Ok(());
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Combine Console")
            .with_inner_size([1440.0, 860.0])
            .with_min_inner_size([1280.0, 800.0]),
        ..Default::default()
    };

    let demo = cli.demo;
    let shot_path = cli.screenshot;
    eframe::run_native(
        "Combine Console",
        options,
        Box::new(move |cc| Ok(Box::new(ConsoleApp::new(&cc.egui_ctx, demo, shot_path)))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_parses_build_info_demo_and_screenshot() {
        let a = parse_args(["console.exe", "--build-info"]);
        assert!(a.build_info);
        assert!(!a.demo);
        assert!(a.screenshot.is_none());

        let b = parse_args(["console.exe", "--screenshot", "out.png", "--demo"]);
        assert!(!b.build_info);
        assert!(b.demo);
        assert_eq!(b.screenshot, Some(PathBuf::from("out.png")));
    }

    #[test]
    fn build_info_reports_observe_scope_and_version() {
        assert_eq!(
            BUILD_INFO,
            "app=combine-console version=0.3.0 scope=observe+control transport=pipe+file"
        );
    }
}
