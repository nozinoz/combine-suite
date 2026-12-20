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
const OK_FILL: Color32 = Color32::from_rgb(0x13, 0x2B, 0x20);
const OK_BORDER: Color32 = Color32::from_rgb(0x28, 0x6B, 0x4A);
const FAIL_TEXT: Color32 = Color32::from_rgb(0xF2, 0x7A, 0x7A);
const FAIL_FILL: Color32 = Color32::from_rgb(0x2E, 0x16, 0x19);
const FAIL_BORDER: Color32 = Color32::from_rgb(0x7A, 0x32, 0x38);
const PILL_BG: Color32 = Color32::from_rgb(0x18, 0x1D, 0x28);

#[derive(Clone, Debug, PartialEq, Eq)]
enum ProbeFilter {
    All,
    Failed,
    Category(String),
}

fn collect_categories(probes: &[bench::ProbeResult]) -> Vec<String> {
    let mut categories = Vec::new();
    for probe in probes {
        if !categories.iter().any(|c| c == &probe.category) {
            categories.push(probe.category.clone());
        }
    }
    categories
}

fn probe_matches(probe: &bench::ProbeResult, filter: &ProbeFilter, query: &str) -> bool {
    let filter_ok = match filter {
        ProbeFilter::All => true,
        ProbeFilter::Failed => !probe.passed,
        ProbeFilter::Category(cat) => &probe.category == cat,
    };
    if !filter_ok {
        return false;
    }
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return true;
    }
    probe.id.to_ascii_lowercase().contains(&q)
        || probe.category.to_ascii_lowercase().contains(&q)
        || probe.title.to_ascii_lowercase().contains(&q)
        || probe.summary.to_ascii_lowercase().contains(&q)
}

fn format_duration_us(duration_us: u64) -> String {
    if duration_us < 100 {
        "< 0.1 ms".to_string()
    } else {
        format!("{:.1} ms", duration_us as f64 / 1000.0)
    }
}

fn filter_pill_button(
    ui: &mut egui::Ui,
    label: &str,
    active: bool,
    active_accent: Color32,
) -> egui::Response {
    let (fill, stroke, text_col) = if active {
        (
            active_accent,
            egui::Stroke::new(1.0, active_accent),
            Color32::from_rgb(0x0B, 0x0D, 0x12),
        )
    } else {
        (PILL_BG, egui::Stroke::new(1.0, LINE), MUTED)
    };
    let text = RichText::new(label).size(11.5).color(text_col);
    let text = if active { text.strong() } else { text };
    ui.add(
        egui::Button::new(text)
            .fill(fill)
            .stroke(stroke)
            .corner_radius(12.0),
    )
}

fn status_badge(ui: &mut egui::Ui, passed: bool) {
    let (label, fg, bg, border) = if passed {
        ("PASS", OK_TEXT, OK_FILL, OK_BORDER)
    } else {
        ("FAIL", FAIL_TEXT, FAIL_FILL, FAIL_BORDER)
    };
    egui::Frame::new()
        .fill(bg)
        .stroke(egui::Stroke::new(1.0, border))
        .corner_radius(10.0)
        .inner_margin(egui::Margin::symmetric(9, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(label).monospace().size(11.0).color(fg).strong());
        });
}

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
    categories: Vec<String>,
    filter: ProbeFilter,
    search_query: String,
    shot: Option<ShotState>,
}

impl KitApp {
    fn new(ctx: &egui::Context, shot_path: Option<PathBuf>) -> Self {
        let mut visuals = egui::Visuals::dark();
        visuals.panel_fill = BG;
        visuals.window_fill = PANEL;
        ctx.set_visuals(visuals);
        let report = bench::run_all_probes();
        let categories = collect_categories(&report.probes);
        Self {
            report,
            categories,
            filter: ProbeFilter::All,
            search_query: String::new(),
            shot: shot_path.map(|path| ShotState {
                path,
                frames: 0,
                requested: false,
                done: Arc::new(AtomicBool::new(false)),
            }),
        }
    }

    fn refresh_probes(&mut self) {
        self.report = bench::run_all_probes();
        self.categories = collect_categories(&self.report.probes);
        if let ProbeFilter::Category(ref cat) = self.filter {
            if !self.categories.iter().any(|c| c == cat) {
                self.filter = ProbeFilter::All;
            }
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
            .frame(egui::Frame::new().fill(BG).inner_margin(16))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Combine : Kit").size(22.0).color(TEXT).strong());
                        ui.label(
                            RichText::new(format!(
                                "Diagnostics & Verification Bench · Clean-room DSP, Stems & Engine IPC · {}",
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
                            self.refresh_probes();
                        }
                    });
                });
                ui.add_space(10.0);
                let visible_indices: Vec<usize> = self
                    .report
                    .probes
                    .iter()
                    .enumerate()
                    .filter(|(_, p)| probe_matches(p, &self.filter, &self.search_query))
                    .map(|(idx, _)| idx)
                    .collect();
                let total_count = self.report.probes.len();
                let failed_count = self.report.failed_count();
                ui.horizontal(|ui| {
                    let summary_col = if failed_count == 0 {
                        OK_TEXT
                    } else {
                        FAIL_TEXT
                    };
                    ui.label(
                        RichText::new(format!(
                            "{} passed / {} total probes",
                            self.report.passed_count(),
                            total_count
                        ))
                        .size(14.0)
                        .color(summary_col)
                        .strong(),
                    );
                    if visible_indices.len() != total_count {
                        ui.label(
                            RichText::new(format!("· Showing {} of {}", visible_indices.len(), total_count))
                                .size(12.0)
                                .color(MUTED),
                        );
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if !self.search_query.is_empty()
                            && ui
                                .add(
                                    egui::Button::new(RichText::new("✕").size(11.5).color(MUTED))
                                        .fill(PILL_BG)
                                        .stroke(egui::Stroke::new(1.0, LINE))
                                        .corner_radius(6.0),
                                )
                                .on_hover_text("Clear search")
                                .clicked()
                        {
                            self.search_query.clear();
                        }
                        ui.add(
                            egui::TextEdit::singleline(&mut self.search_query)
                                .hint_text("Search probes (id, category, summary)...")
                                .desired_width(260.0),
                        );
                    });
                });
                ui.add_space(10.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                    if filter_pill_button(
                        ui,
                        &format!("All ({total_count})"),
                        self.filter == ProbeFilter::All,
                        ACCENT,
                    )
                    .clicked()
                    {
                        self.filter = ProbeFilter::All;
                    }
                    let failed_accent = if failed_count > 0 { FAIL_TEXT } else { ACCENT };
                    if filter_pill_button(
                        ui,
                        &format!("Failed ({failed_count})"),
                        self.filter == ProbeFilter::Failed,
                        failed_accent,
                    )
                    .clicked()
                    {
                        self.filter = ProbeFilter::Failed;
                    }
                    for cat in &self.categories {
                        let is_active =
                            matches!(&self.filter, ProbeFilter::Category(selected) if selected == cat);
                        let cat_count = self
                            .report
                            .probes
                            .iter()
                            .filter(|p| &p.category == cat)
                            .count();
                        if filter_pill_button(ui, &format!("{cat} ({cat_count})"), is_active, ACCENT)
                            .clicked()
                        {
                            self.filter = ProbeFilter::Category(cat.clone());
                        }
                    }
                });
                ui.add_space(8.0);
                egui::ScrollArea::vertical()
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
                    .show(ui, |ui| {
                    if visible_indices.is_empty() {
                        egui::Frame::new()
                            .fill(PANEL)
                            .stroke(egui::Stroke::new(1.0, LINE))
                            .corner_radius(7.0)
                            .inner_margin(egui::Margin::symmetric(16, 14))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new("No probes match the active filter.")
                                            .size(12.5)
                                            .color(MUTED),
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui
                                                .add(
                                                    egui::Button::new(
                                                        RichText::new("Reset Filters")
                                                            .size(11.5)
                                                            .color(TEXT),
                                                    )
                                                    .fill(PILL_BG)
                                                    .stroke(egui::Stroke::new(1.0, LINE))
                                                    .corner_radius(6.0),
                                                )
                                                .clicked()
                                            {
                                                self.filter = ProbeFilter::All;
                                                self.search_query.clear();
                                            }
                                        },
                                    );
                                });
                            });
                    }
                    for idx in visible_indices {
                        let p = &self.report.probes[idx];
                        egui::Frame::new()
                            .fill(PANEL)
                            .stroke(egui::Stroke::new(1.0, LINE))
                            .corner_radius(7.0)
                            .inner_margin(egui::Margin::symmetric(12, 6))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    ui.add_sized(
                                        [70.0, 18.0],
                                        egui::Label::new(
                                            RichText::new(&p.id)
                                                .monospace()
                                                .size(12.0)
                                                .color(ACCENT)
                                                .strong(),
                                        ),
                                    );
                                    ui.label(RichText::new(&p.category).size(12.0).color(MUTED));
                                    ui.label(RichText::new(&p.title).size(13.0).color(TEXT).strong());
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            status_badge(ui, p.passed);
                                            ui.add_space(6.0);
                                            ui.allocate_ui_with_layout(
                                                egui::vec2(84.0, 18.0),
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    ui.label(
                                                        RichText::new(format_duration_us(p.duration_us))
                                                            .monospace()
                                                            .size(11.5)
                                                            .color(MUTED),
                                                    );
                                                },
                                            );
                                        },
                                    );
                                });
                                ui.add_space(1.0);
                                ui.label(RichText::new(&p.summary).size(11.5).color(MUTED));
                            });
                        ui.add_space(3.0);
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
                    "[{}] {} {} ({}): {}",
                    if p.passed { "PASS" } else { "FAIL" },
                    p.id,
                    p.title,
                    format_duration_us(p.duration_us),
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
            .with_title("Combine : Kit — Diagnostics & Verification Bench")
            .with_inner_size([1120.0, 820.0])
            .with_min_inner_size([920.0, 620.0]),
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
            concat!("app=combine-kit version=", env!("CARGO_PKG_VERSION"), " scope=bench transport=offline")
        );
    }

    #[test]
    fn probe_categories_and_filters_work() {
        let probes = vec![
            bench::ProbeResult {
                id: "DSP-01".into(),
                category: "DSP Cutover".into(),
                title: "Default Picks".into(),
                passed: true,
                duration_us: 12,
                summary: "Clean".into(),
            },
            bench::ProbeResult {
                id: "IPC-01".into(),
                category: "Pipe Contract".into(),
                title: "Door Gate".into(),
                passed: false,
                duration_us: 45,
                summary: "Timeout on pipe".into(),
            },
            bench::ProbeResult {
                id: "DSP-02".into(),
                category: "DSP Cutover".into(),
                title: "Isolator".into(),
                passed: true,
                duration_us: 90,
                summary: "Finite".into(),
            },
        ];

        assert_eq!(
            collect_categories(&probes),
            vec!["DSP Cutover".to_string(), "Pipe Contract".to_string()]
        );
        assert!(probe_matches(&probes[0], &ProbeFilter::All, ""));
        assert!(!probe_matches(&probes[0], &ProbeFilter::Failed, ""));
        assert!(probe_matches(&probes[1], &ProbeFilter::Failed, ""));
        assert!(probe_matches(
            &probes[2],
            &ProbeFilter::Category("DSP Cutover".into()),
            "isolator"
        ));
        assert!(!probe_matches(
            &probes[0],
            &ProbeFilter::Category("DSP Cutover".into()),
            "pipe"
        ));
        assert_eq!(format_duration_us(0), "< 0.1 ms");
        assert_eq!(format_duration_us(99), "< 0.1 ms");
        assert_eq!(format_duration_us(100), "0.1 ms");
        assert_eq!(format_duration_us(5200), "5.2 ms");
    }
}
