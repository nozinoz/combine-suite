//! Combine Kit — standalone clean-room DSP, stems, and IPC contract bench.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod bench;

use bench::KitReport;
use eframe::egui::{self, Color32, RichText};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

const BUILD_INFO: &str = concat!(
    "app=combine-kit version=",
    env!("CARGO_PKG_VERSION"),
    " scope=bench transport=offline"
);

const BG: Color32 = Color32::from_rgb(0x0C, 0x0E, 0x14);
const PANEL: Color32 = Color32::from_rgb(0x13, 0x17, 0x20);
const LINE: Color32 = Color32::from_rgb(0x25, 0x2C, 0x3A);
const TEXT: Color32 = Color32::from_rgb(0xEA, 0xEE, 0xF5);
const MUTED: Color32 = Color32::from_rgb(0x8D, 0x97, 0xAA);
const ACCENT: Color32 = Color32::from_rgb(0x4E, 0x9A, 0xF1);
const OK_TEXT: Color32 = Color32::from_rgb(0x5B, 0xDF, 0x9A);
const FAIL_TEXT: Color32 = Color32::from_rgb(0xF2, 0x7A, 0x7A);

#[derive(Default)]
struct Cli {
    build_info: bool,
    bench: bool,
    json: bool,
    screenshot: Option<PathBuf>,
}

fn parse_args<I: IntoIterator<Item = String>>(args: I) -> Cli {
    let mut cli = Cli::default();
    let mut it = args.into_iter().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--build-info" => cli.build_info = true,
            "--bench" => cli.bench = true,
            "--json" => cli.json = true,
            "--screenshot" => cli.screenshot = it.next().map(PathBuf::from),
            _ => {}
        }
    }
    cli
}

struct ShotState {
    path: PathBuf,
    frames: u32,
    requested: bool,
    done: Arc<AtomicBool>,
}

struct KitApp {
    report: KitReport,
    shot: Option<ShotState>,
}

impl KitApp {
    fn new(ctx: &egui::Context, shot_path: Option<PathBuf>) -> Self {
        let mut visuals = egui::Visuals::dark();
        visuals.panel_fill = BG;
        visuals.window_fill = PANEL;
        ctx.set_visuals(visuals);
        Self {
            report: bench::run_all_probes(),
            shot: shot_path.map(|path| ShotState {
                path,
                frames: 0,
                requested: false,
                done: Arc::new(AtomicBool::new(false)),
            }),
        }
    }

    fn step_screenshot(&mut self, ctx: &egui::Context) {
        let Some(shot) = self.shot.as_mut() else {
            return;
        };
        ctx.request_repaint();
        shot.frames += 1;
        if shot.frames >= 20 && !shot.requested {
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
        if shot.done.load(Ordering::SeqCst) || shot.frames > 300 {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

impl eframe::App for KitApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(BG).inner_margin(24))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Combine : Kit").size(22.0).color(TEXT).strong());
                        ui.label(
                            RichText::new(format!(
                                "Clean-room DSP, Stems & Engine IPC Verification Bench · {}",
                                self.report.engine_picks
                            ))
                            .size(12.5)
                            .color(MUTED),
                        );
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new(RichText::new("Re-run All Probes").color(TEXT))
                                    .fill(ACCENT)
                                    .corner_radius(6.0),
                            )
                            .clicked()
                        {
                            self.report = bench::run_all_probes();
                        }
                    });
                });
                ui.add_space(16.0);
                ui.horizontal(|ui| {
                    let summary_col = if self.report.failed_count() == 0 {
                        OK_TEXT
                    } else {
                        FAIL_TEXT
                    };
                    ui.label(
                        RichText::new(format!(
                            "{} passed / {} total probes",
                            self.report.passed_count(),
                            self.report.probes.len()
                        ))
                        .size(14.0)
                        .color(summary_col)
                        .strong(),
                    );
                });
                ui.add_space(12.0);
                egui::ScrollArea::vertical().show(ui, |ui| {
                    for p in &self.report.probes {
                        egui::Frame::new()
                            .fill(PANEL)
                            .stroke(egui::Stroke::new(1.0, LINE))
                            .corner_radius(7.0)
                            .inner_margin(egui::Margin::symmetric(12, 8))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(&p.id).size(12.0).color(ACCENT).strong());
                                    ui.label(RichText::new(&p.category).size(12.0).color(MUTED));
                                    ui.label(RichText::new(&p.title).size(13.0).color(TEXT).strong());
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            ui.label(
                                                RichText::new(if p.passed { "PASS" } else { "FAIL" })
                                                    .size(12.0)
                                                    .color(if p.passed { OK_TEXT } else { FAIL_TEXT })
                                                    .strong(),
                                            );
                                            ui.label(
                                                RichText::new(format!("{} us", p.duration_us))
                                                    .size(11.5)
                                                    .color(MUTED),
                                            );
                                        },
                                    );
                                });
                                ui.add_space(2.0);
                                ui.label(RichText::new(&p.summary).size(11.5).color(MUTED));
                            });
                        ui.add_space(5.0);
                    }
                });
            });
        self.step_screenshot(&ctx);
    }
}

fn main() -> eframe::Result<()> {
    let cli = parse_args(std::env::args());
    if cli.build_info {
        println!("{BUILD_INFO}");
        return Ok(());
    }
    if cli.bench {
        let report = bench::run_all_probes();
        if cli.json {
            println!("{}", serde_json::to_string_pretty(&report).unwrap_or_default());
        } else {
            for p in &report.probes {
                println!(
                    "[{}] {} {} ({}us): {}",
                    if p.passed { "PASS" } else { "FAIL" },
                    p.id,
                    p.title,
                    p.duration_us,
                    p.summary
                );
            }
        }
        if report.failed_count() > 0 {
            std::process::exit(1);
        }
        return Ok(());
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Combine : Kit")
            .with_inner_size([1120.0, 790.0])
            .with_min_inner_size([920.0, 600.0]),
        ..Default::default()
    };
    let shot_path = cli.screenshot;
    eframe::run_native(
        "Combine : Kit",
        options,
        Box::new(move |cc| Ok(Box::new(KitApp::new(&cc.egui_ctx, shot_path)))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_parses_build_info_bench_and_screenshot() {
        let c = parse_args([
            "combine-kit.exe".to_string(),
            "--bench".to_string(),
            "--json".to_string(),
            "--screenshot".to_string(),
            "kit.png".to_string(),
        ]);
        assert!(!c.build_info);
        assert!(c.bench);
        assert!(c.json);
        assert_eq!(c.screenshot, Some(PathBuf::from("kit.png")));
        assert!(parse_args(["combine-kit.exe".to_string(), "--build-info".to_string()]).build_info);
    }

    #[test]
    fn build_info_reports_version_and_app() {
        assert_eq!(
            BUILD_INFO,
            "app=combine-kit version=0.2.0 scope=bench transport=offline"
        );
    }
}
