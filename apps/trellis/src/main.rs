//! Trellis — standalone controller cue & beat-tick automation sequence designer.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod sequence;

use combine_api::trellis::BeatTick;
use combine_engine::trellis::TrellisPreset;
use eframe::egui::{self, Color32, Pos2, Rect, RichText, Stroke};
use sequence::{ElementKind, SequencePoint, ShapeKind, TrellisProject};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

const BUILD_INFO: &str = concat!(
    "app=trellis version=",
    env!("CARGO_PKG_VERSION"),
    " scope=authoring transport=json"
);

const BG: Color32 = Color32::from_rgb(0x0C, 0x0E, 0x14);
const PANEL: Color32 = Color32::from_rgb(0x13, 0x17, 0x20);
const LINE: Color32 = Color32::from_rgb(0x25, 0x2C, 0x3A);
const TEXT: Color32 = Color32::from_rgb(0xEA, 0xEE, 0xF5);
const MUTED: Color32 = Color32::from_rgb(0x8D, 0x97, 0xAA);
const ACCENT: Color32 = Color32::from_rgb(0x4E, 0x9A, 0xF1);
const OK_TEXT: Color32 = Color32::from_rgb(0x5B, 0xDF, 0x9A);

#[derive(Default)]
struct Cli {
    build_info: bool,
    screenshot: Option<PathBuf>,
    file: Option<PathBuf>,
}

fn parse_args<I: IntoIterator<Item = String>>(args: I) -> Cli {
    let mut cli = Cli::default();
    let mut it = args.into_iter().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--build-info" => cli.build_info = true,
            "--screenshot" => cli.screenshot = it.next().map(PathBuf::from),
            "--file" => cli.file = it.next().map(PathBuf::from),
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

struct TrellisApp {
    project: TrellisProject,
    selected_lane: usize,
    cursor_beats: f32,
    hand_override_test: bool,
    status: Option<String>,
    shot: Option<ShotState>,
}

impl TrellisApp {
    fn new(ctx: &egui::Context, cli: &Cli) -> Self {
        let mut visuals = egui::Visuals::dark();
        visuals.panel_fill = BG;
        visuals.window_fill = PANEL;
        ctx.set_visuals(visuals);

        let project = cli
            .file
            .as_deref()
            .and_then(|p| TrellisProject::load_json(p).ok())
            .unwrap_or_else(TrellisProject::demo);

        Self {
            project,
            selected_lane: 0,
            cursor_beats: 4.0,
            hand_override_test: false,
            status: None,
            shot: cli.screenshot.clone().map(|path| ShotState {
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

impl eframe::App for TrellisApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(BG).inner_margin(24))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Combine : Trellis").size(22.0).color(TEXT).strong());
                        ui.label(
                            RichText::new(format!(
                                "Controller Cue & BeatTick Automation Studio · {} · {:.1} BPM · {} bars",
                                self.project.name, self.project.bpm, self.project.bars
                            ))
                            .size(12.5)
                            .color(MUTED),
                        );
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Export JSON").clicked() {
                            let out = std::env::temp_dir().join("trellis-sequence.json");
                            self.status = match self.project.save_json(&out) {
                                Ok(()) => Some(format!("Saved sequence to {}", out.display())),
                                Err(e) => Some(e),
                            };
                        }
                        if ui.button("Echo Build Preset").clicked() {
                            let tick = BeatTick((self.cursor_beats as i64) * BeatTick::TICKS_PER_BEAT);
                            self.project.apply_preset(0, TrellisPreset::EchoBuild, tick);
                            self.status = Some("Added EchoBuild preset breakpoint".into());
                        }
                        if ui.button("Filter Sweep Preset").clicked() {
                            let tick = BeatTick((self.cursor_beats as i64) * BeatTick::TICKS_PER_BEAT);
                            self.project.apply_preset(0, TrellisPreset::FilterSweep, tick);
                            self.status = Some("Added FilterSweep preset breakpoint".into());
                        }
                    });
                });
                if let Some(st) = &self.status {
                    ui.add_space(6.0);
                    ui.label(RichText::new(st).size(12.0).color(OK_TEXT));
                }
                ui.add_space(16.0);

                ui.horizontal(|ui| {
                    ui.label(RichText::new("Inspect Beat:").size(12.5).color(MUTED));
                    ui.add(egui::Slider::new(&mut self.cursor_beats, 0.0..=16.0));
                    ui.checkbox(&mut self.hand_override_test, "Simulate 1-bar Hand Takeover");
                });
                ui.add_space(12.0);

                egui::ScrollArea::vertical().show(ui, |ui| {
                    let lane_count = self.project.lanes.len();
                    for idx in 0..lane_count {
                        let lane = &self.project.lanes[idx];
                        let selected = idx == self.selected_lane;
                        let probe_tick = BeatTick((self.cursor_beats * BeatTick::TICKS_PER_BEAT as f32) as i64);
                        let val_now = if self.hand_override_test {
                            sequence::simulate_hand_takeover(lane, BeatTick(960 * 2), 0.85, probe_tick)
                        } else {
                            lane.evaluate_at(probe_tick)
                        };
                        let _api_el = lane.element.to_api();

                        let resp = egui::Frame::new()
                            .fill(PANEL)
                            .stroke(egui::Stroke::new(if selected { 1.5 } else { 1.0 }, if selected { ACCENT } else { LINE }))
                            .corner_radius(8.0)
                            .inner_margin(12)
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(format!(
                                            "Deck {} · {}",
                                            (b'A' + lane.deck) as char,
                                            lane.element.label()
                                        ))
                                        .size(13.5)
                                        .color(TEXT)
                                        .strong(),
                                    );
                                    ui.label(
                                        RichText::new(format!(
                                            "Mode: {} · {} breakpoints",
                                            lane.mode,
                                            lane.events.len()
                                        ))
                                        .size(12.0)
                                        .color(MUTED),
                                    );
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        let txt = val_now
                                            .map(|v| format!("Val @ {:.1}b = {:.2}", self.cursor_beats, v))
                                            .unwrap_or_else(|| "Clean (bypassed)".into());
                                        ui.label(RichText::new(txt).size(12.0).color(OK_TEXT));
                                    });
                                });
                                ui.add_space(6.0);
                                let (plot, _) = ui.allocate_exact_size(
                                    egui::vec2(ui.available_width(), 72.0),
                                    egui::Sense::hover(),
                                );
                                let p = ui.painter_at(plot);
                                p.rect_filled(plot, 4.0, Color32::from_rgb(0x0A, 0x0D, 0x12));
                                let max_ticks = (16 * BeatTick::TICKS_PER_BEAT) as f32;
                                for beat in 0..=16 {
                                    let bx = plot.left() + (beat as f32 / 16.0) * plot.width();
                                    p.line_segment(
                                        [Pos2::new(bx, plot.top()), Pos2::new(bx, plot.bottom())],
                                        Stroke::new(1.0, Color32::from_rgb(0x1B, 0x20, 0x2A)),
                                    );
                                }
                                let mut pts = Vec::new();
                                for step in 0..=64 {
                                    let t = ((step as f32 / 64.0) * max_ticks) as i64;
                                    let y_val = lane.evaluate_at(BeatTick(t)).unwrap_or(0.5).clamp(0.0, 1.0);
                                    let px = plot.left() + (t as f32 / max_ticks) * plot.width();
                                    let py = plot.bottom() - 6.0 - y_val * (plot.height() - 12.0);
                                    pts.push(Pos2::new(px, py));
                                }
                                if pts.len() >= 2 {
                                    p.add(egui::Shape::line(pts, Stroke::new(2.0, ACCENT)));
                                }
                                for ev in &lane.events {
                                    let px = plot.left()
                                        + ((ev.tick as f32 / max_ticks).clamp(0.0, 1.0)) * plot.width();
                                    let py = plot.bottom() - 6.0 - ev.value * (plot.height() - 12.0);
                                    p.circle_filled(Pos2::new(px, py), 4.0, OK_TEXT);
                                }
                                let cx = plot.left()
                                    + ((self.cursor_beats / 16.0).clamp(0.0, 1.0)) * plot.width();
                                p.line_segment(
                                    [Pos2::new(cx, plot.top()), Pos2::new(cx, plot.bottom())],
                                    Stroke::new(1.5, Color32::from_rgb(0xE3, 0xA2, 0x4A)),
                                );
                            })
                            .response;
                        if resp.clicked() {
                            self.selected_lane = idx;
                        }
                        ui.add_space(10.0);
                    }
                    if ui.button("+ Add Filter Ramp Breakpoint at Cursor").clicked() {
                        if let Some(l) = self.project.lanes.get_mut(self.selected_lane) {
                            l.events.push(SequencePoint {
                                tick: (self.cursor_beats * BeatTick::TICKS_PER_BEAT as f32) as i64,
                                audio_frame_anchor: 0,
                                value: if l.element == ElementKind::Filter { 0.35 } else { 0.5 },
                                shape: ShapeKind::Linear,
                            });
                            l.sort_points();
                        }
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
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Combine : Trellis")
            .with_inner_size([1180.0, 740.0])
            .with_min_inner_size([920.0, 600.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Combine : Trellis",
        options,
        Box::new(move |cc| Ok(Box::new(TrellisApp::new(&cc.egui_ctx, &cli)))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_parses_build_info_file_and_screenshot() {
        let a = parse_args([
            "trellis.exe".into(),
            "--file".into(),
            "show.json".into(),
            "--screenshot".into(),
            "t.png".into(),
        ]);
        assert!(!a.build_info);
        assert_eq!(a.file, Some(PathBuf::from("show.json")));
        assert_eq!(a.screenshot, Some(PathBuf::from("t.png")));
        assert!(parse_args(["trellis.exe".into(), "--build-info".into()]).build_info);
        let _ = Rect::NOTHING;
    }
}
