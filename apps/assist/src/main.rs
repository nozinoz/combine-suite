//! Combine Assist — read-only SQLite Crate curator & local MCP assistant.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod librarian;
mod mcp;

use eframe::egui::{self, Color32, RichText};
use librarian::{GigProposal, LibraryAudit};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

const BUILD_INFO: &str = concat!(
    "app=combine-assist version=",
    env!("CARGO_PKG_VERSION"),
    " scope=read-only transport=mcp+sqlite"
);

const BG: Color32 = Color32::from_rgb(0x0C, 0x0E, 0x14);
const PANEL: Color32 = Color32::from_rgb(0x13, 0x17, 0x20);
const LINE: Color32 = Color32::from_rgb(0x25, 0x2C, 0x3A);
const TEXT: Color32 = Color32::from_rgb(0xEA, 0xEE, 0xF5);
const MUTED: Color32 = Color32::from_rgb(0x8D, 0x97, 0xAA);
const ACCENT: Color32 = Color32::from_rgb(0x4E, 0x9A, 0xF1);
const OK_TEXT: Color32 = Color32::from_rgb(0x5B, 0xDF, 0x9A);

#[derive(Debug, PartialEq)]
struct Cli {
    build_info: bool,
    mcp: bool,
    demo: bool,
    set_json: bool,
    start_key: String,
    min_bpm: f64,
    max_bpm: f64,
    limit: usize,
    db: Option<PathBuf>,
    out: Option<PathBuf>,
    screenshot: Option<PathBuf>,
}

impl Default for Cli {
    fn default() -> Self {
        Self {
            build_info: false,
            mcp: false,
            demo: false,
            set_json: false,
            start_key: "8A".into(),
            min_bpm: 120.0,
            max_bpm: 126.0,
            limit: 12,
            db: None,
            out: None,
            screenshot: None,
        }
    }
}

fn parse_args<I: IntoIterator<Item = String>>(args: I) -> Cli {
    let mut cli = Cli::default();
    let mut it = args.into_iter().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--build-info" => cli.build_info = true,
            "--mcp" => cli.mcp = true,
            "--demo" => cli.demo = true,
            "--set-json" => cli.set_json = true,
            "--start-key" => {
                if let Some(v) = it.next() {
                    cli.start_key = v;
                }
            }
            "--min-bpm" => {
                if let Some(v) = it.next().and_then(|s| s.parse().ok()) {
                    cli.min_bpm = v;
                }
            }
            "--max-bpm" => {
                if let Some(v) = it.next().and_then(|s| s.parse().ok()) {
                    cli.max_bpm = v;
                }
            }
            "--limit" => {
                if let Some(v) = it.next().and_then(|s| s.parse().ok()) {
                    cli.limit = v;
                }
            }
            "--db" => cli.db = it.next().map(PathBuf::from),
            "--out" => cli.out = it.next().map(PathBuf::from),
            "--screenshot" => cli.screenshot = it.next().map(PathBuf::from),
            _ => {}
        }
    }
    cli
}

fn export_camelot_set_json(cli: &Cli) -> Result<String, String> {
    let proposal = if cli.demo {
        librarian::demo_audit().1
    } else if let Some(ref db_path) = cli.db {
        librarian::build_camelot_set(
            db_path,
            cli.min_bpm,
            cli.max_bpm,
            &cli.start_key,
            cli.limit.max(1),
        )?
    } else {
        let default_db = PathBuf::from(r"C:\CrateLibrary\library.db");
        if default_db.is_file() {
            librarian::build_camelot_set(
                &default_db,
                cli.min_bpm,
                cli.max_bpm,
                &cli.start_key,
                cli.limit.max(1),
            )?
        } else {
            librarian::demo_audit().1
        }
    };
    serde_json::to_string_pretty(&proposal)
        .map_err(|e| format!("Failed serializing Camelot set JSON: {e}"))
}

struct ShotState {
    path: PathBuf,
    frames: u32,
    requested: bool,
    done: Arc<AtomicBool>,
}

struct AssistApp {
    db_path: PathBuf,
    audit: LibraryAudit,
    proposal: GigProposal,
    source_note: String,
    start_key: String,
    min_bpm: f64,
    max_bpm: f64,
    status_note: Option<String>,
    shot: Option<ShotState>,
}

impl AssistApp {
    fn new(ctx: &egui::Context, cli: &Cli) -> Self {
        let mut visuals = egui::Visuals::dark();
        visuals.panel_fill = BG;
        visuals.window_fill = PANEL;
        ctx.set_visuals(visuals);

        let db_path = cli
            .db
            .clone()
            .unwrap_or_else(|| PathBuf::from(r"C:\CrateLibrary\library.db"));
        let (audit, proposal, source_note) = if cli.demo || !db_path.is_file() {
            let (a, p) = librarian::demo_audit();
            (
                a,
                p,
                "Preview sample catalog (pass --db <library.db> for live read-only inspection)".into(),
            )
        } else {
            let a = librarian::audit_library(&db_path).unwrap_or_else(|_| librarian::demo_audit().0);
            let p = librarian::build_camelot_set(&db_path, 120.0, 126.0, "8A", 12)
                .unwrap_or_else(|_| librarian::demo_audit().1);
            (
                a,
                p,
                format!("Read-only SQLite connected: {}", db_path.display()),
            )
        };

        Self {
            db_path,
            audit,
            proposal,
            source_note,
            start_key: "8A".into(),
            min_bpm: 120.0,
            max_bpm: 126.0,
            status_note: None,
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

impl eframe::App for AssistApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(BG).inner_margin(24))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Combine : Assist").size(22.0).color(TEXT).strong());
                        ui.label(RichText::new(&self.source_note).size(12.5).color(MUTED));
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new("MCP stdio ready (--mcp --db <path>)")
                                .size(12.0)
                                .color(OK_TEXT),
                        );
                    });
                });
                ui.add_space(16.0);

                ui.horizontal(|ui| {
                    let cards = [
                        ("Active Tracks", self.audit.total_active.to_string()),
                        ("Missing BPM", self.audit.missing_bpm.to_string()),
                        ("Missing Key", self.audit.missing_key.to_string()),
                        ("Zero Cues", self.audit.missing_cues.to_string()),
                        ("Duplicate Groups", self.audit.duplicate_title_artist_groups.to_string()),
                    ];
                    let card_w = ((ui.available_width() - 32.0) / 5.0).max(120.0);
                    for (title, val) in cards {
                        egui::Frame::new()
                            .fill(PANEL)
                            .stroke(egui::Stroke::new(1.0, LINE))
                            .corner_radius(8.0)
                            .inner_margin(12)
                            .show(ui, |ui| {
                                ui.set_width(card_w - 26.0);
                                ui.label(RichText::new(title).size(11.5).color(MUTED));
                                ui.add_space(4.0);
                                ui.label(RichText::new(val).size(20.0).color(TEXT).strong());
                            });
                    }
                });
                ui.add_space(16.0);

                egui::Frame::new()
                    .fill(PANEL)
                    .stroke(egui::Stroke::new(1.0, LINE))
                    .corner_radius(8.0)
                    .inner_margin(14)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("Camelot Set Builder Proposal")
                                    .size(15.0)
                                    .color(TEXT)
                                    .strong(),
                            );
                            ui.label(
                                RichText::new(format!(
                                    "Start {} · {:.0}-{:.0} BPM",
                                    self.start_key, self.min_bpm, self.max_bpm
                                ))
                                .size(12.0)
                                .color(ACCENT),
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.button("Export Set JSON").clicked() {
                                    let out = std::env::temp_dir().join("combine-assist-set.json");
                                    self.status_note = match serde_json::to_string_pretty(&self.proposal)
                                        .map_err(|e| e.to_string())
                                        .and_then(|s| std::fs::write(&out, s).map_err(|e| e.to_string()))
                                    {
                                        Ok(()) => Some(format!("Exported Camelot set JSON to {}", out.display())),
                                        Err(e) => Some(e),
                                    };
                                }
                                if ui.button("Rebuild Proposal").clicked() && self.db_path.is_file() {
                                    if let Ok(p) = librarian::build_camelot_set(
                                        &self.db_path,
                                        self.min_bpm,
                                        self.max_bpm,
                                        &self.start_key,
                                        12,
                                    ) {
                                        self.proposal = p;
                                    }
                                }
                            });
                        });
                        if let Some(ref msg) = self.status_note {
                            ui.label(RichText::new(msg).size(11.5).color(OK_TEXT));
                        }
                        ui.add_space(8.0);
                        egui::ScrollArea::vertical().show(ui, |ui| {
                            for (i, t) in self.proposal.tracks.iter().enumerate() {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(format!("{:02}", i + 1))
                                            .size(12.0)
                                            .color(MUTED),
                                    );
                                    ui.label(
                                        RichText::new(format!("{} - {}", t.artist, t.title))
                                            .size(13.0)
                                            .color(TEXT),
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            ui.label(
                                                RichText::new(format!(
                                                    "{} · {:.1} BPM · {} cues",
                                                    t.key_text,
                                                    t.bpm.unwrap_or(0.0),
                                                    t.cue_count
                                                ))
                                                .size(12.0)
                                                .color(OK_TEXT),
                                            );
                                        },
                                    );
                                });
                                ui.add_space(4.0);
                            }
                        });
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
    if cli.set_json {
        match export_camelot_set_json(&cli) {
            Ok(json) => {
                if let Some(ref out_path) = cli.out {
                    if let Err(e) = std::fs::write(out_path, &json) {
                        eprintln!("Failed writing set JSON: {e}");
                        std::process::exit(1);
                    }
                    println!("Wrote Camelot set JSON to {}", out_path.display());
                } else {
                    println!("{json}");
                }
                return Ok(());
            }
            Err(e) => {
                eprintln!("Set export error: {e}");
                std::process::exit(1);
            }
        }
    }
    if cli.mcp {
        let db = cli
            .db
            .unwrap_or_else(|| PathBuf::from(r"C:\CrateLibrary\library.db"));
        if let Err(e) = mcp::run_stdio_server(&db) {
            eprintln!("MCP server error: {e}");
            std::process::exit(1);
        }
        return Ok(());
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Combine : Assist")
            .with_inner_size([1120.0, 720.0])
            .with_min_inner_size([920.0, 600.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Combine : Assist",
        options,
        Box::new(move |cc| Ok(Box::new(AssistApp::new(&cc.egui_ctx, &cli)))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_parses_mcp_db_and_screenshot() {
        let c = parse_args([
            "combine-assist.exe".into(),
            "--mcp".into(),
            "--db".into(),
            "lib.db".into(),
            "--screenshot".into(),
            "a.png".into(),
        ]);
        assert!(c.mcp);
        assert_eq!(c.db, Some(PathBuf::from("lib.db")));
        assert_eq!(c.screenshot, Some(PathBuf::from("a.png")));
        assert!(parse_args(["combine-assist.exe".into(), "--build-info".into()]).build_info);

        let s = parse_args([
            "combine-assist.exe".into(),
            "--set-json".into(),
            "--demo".into(),
            "--start-key".into(),
            "9A".into(),
            "--min-bpm".into(),
            "122".into(),
            "--max-bpm".into(),
            "128".into(),
            "--limit".into(),
            "8".into(),
        ]);
        assert!(s.set_json);
        assert!(s.demo);
        assert_eq!(s.start_key, "9A");
        assert_eq!(s.min_bpm, 122.0);
        assert_eq!(s.max_bpm, 128.0);
        assert_eq!(s.limit, 8);
    }

    #[test]
    fn set_json_export_and_build_info_work() {
        assert_eq!(
            BUILD_INFO,
            "app=combine-assist version=0.2.0 scope=read-only transport=mcp+sqlite"
        );
        let cli = Cli {
            set_json: true,
            demo: true,
            ..Default::default()
        };
        let raw = export_camelot_set_json(&cli).unwrap();
        let parsed: GigProposal = serde_json::from_str(&raw).unwrap();
        assert_eq!(parsed.start_key, "8A");
        assert!(!parsed.tracks.is_empty());
    }
}
