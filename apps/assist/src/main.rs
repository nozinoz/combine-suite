//! Combine Assist — read-only SQLite Crate curator & local MCP assistant.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod drafts;
mod librarian;
mod mcp;

use drafts::{AssistDraftBundle, DraftOpDecision, DraftPipelineKind};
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
const REJECT_TEXT: Color32 = Color32::from_rgb(0xF8, 0x71, 0x71);

#[derive(Debug, PartialEq)]
struct Cli {
    build_info: bool,
    mcp: bool,
    demo: bool,
    set_json: bool,
    drafts_json: bool,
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
            drafts_json: false,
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
            "--drafts-json" => cli.drafts_json = true,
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

fn export_drafts_bundle_json(cli: &Cli) -> Result<String, String> {
    let bundle = if cli.demo {
        drafts::demo_draft_bundle()
    } else if let Some(ref db_path) = cli.db {
        drafts::generate_all_drafts(
            db_path,
            cli.min_bpm,
            cli.max_bpm,
            &cli.start_key,
            cli.limit.max(1),
        )?
    } else {
        let default_db = PathBuf::from(r"C:\CrateLibrary\library.db");
        if default_db.is_file() {
            drafts::generate_all_drafts(
                &default_db,
                cli.min_bpm,
                cli.max_bpm,
                &cli.start_key,
                cli.limit.max(1),
            )?
        } else {
            drafts::demo_draft_bundle()
        }
    };
    bundle.to_json_pretty()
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
    draft_bundle: AssistDraftBundle,
    active_pipeline: DraftPipelineKind,
    show_raw_json: bool,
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
        let (audit, proposal, draft_bundle, source_note) = if cli.demo || !db_path.is_file() {
            let (a, p) = librarian::demo_audit();
            (
                a,
                p,
                drafts::demo_draft_bundle(),
                "V2-094/V2-095 Autonomous Studio Co-Pilot · SQLITE_OPEN_READ_ONLY enforced".into(),
            )
        } else {
            let a = librarian::audit_library(&db_path).unwrap_or_else(|_| librarian::demo_audit().0);
            let p = librarian::build_camelot_set(&db_path, 120.0, 126.0, "8A", 12)
                .unwrap_or_else(|_| librarian::demo_audit().1);
            let b = drafts::generate_all_drafts(&db_path, 120.0, 126.0, "8A", 12)
                .unwrap_or_else(|_| drafts::demo_draft_bundle());
            (
                a,
                p,
                b,
                format!("Read-only SQLite connected: {}", db_path.display()),
            )
        };

        Self {
            db_path,
            audit,
            proposal,
            draft_bundle,
            active_pipeline: DraftPipelineKind::SetArcBuilder,
            show_raw_json: false,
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

impl AssistApp {
    fn render_workspace(&mut self, ui: &mut egui::Ui) {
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
                ui.add_space(12.0);

                // Pipeline switcher + SQLITE_OPEN_READ_ONLY status bar
                ui.horizontal(|ui| {
                    for kind in DraftPipelineKind::ALL {
                        let active = self.active_pipeline == kind;
                        if ui
                            .selectable_label(active, RichText::new(kind.label()).strong().size(12.5))
                            .clicked()
                        {
                            self.active_pipeline = kind;
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let ro_label = if self.draft_bundle.read_only_enforced {
                            "SQLITE_OPEN_READ_ONLY VERIFIED"
                        } else {
                            "READ-ONLY CHECK PENDING"
                        };
                        ui.label(RichText::new(ro_label).size(11.5).color(OK_TEXT).strong());
                    });
                });
                ui.add_space(8.0);

                ui.columns(2, |cols| {
                    // Left: Selected Autonomous Draft Pipeline Diff Operations
                    egui::Frame::new()
                        .fill(PANEL)
                        .stroke(egui::Stroke::new(1.0, LINE))
                        .corner_radius(8.0)
                        .inner_margin(14)
                        .show(&mut cols[0], |ui| {
                            ui.set_width(ui.available_width());
                            ui.set_min_height(430.0);
                            let active_draft = self
                                .draft_bundle
                                .drafts
                                .iter()
                                .find(|d| d.pipeline == self.active_pipeline)
                                .cloned();

                            ui.label(
                                RichText::new(
                                    active_draft
                                        .as_ref()
                                        .map(|d| d.title.as_str())
                                        .unwrap_or("Draft Pipeline"),
                                )
                                .size(14.5)
                                .color(TEXT)
                                .strong(),
                            );
                            if let Some(ref d) = active_draft {
                                ui.label(RichText::new(&d.summary).size(11.5).color(ACCENT));
                            }
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                if ui.button("Export Drafts JSON").clicked() {
                                    let out = std::env::temp_dir()
                                        .join("combine-assist-drafts.json");
                                    self.status_note = match self
                                        .draft_bundle
                                        .to_json_pretty()
                                        .and_then(|s| {
                                            std::fs::write(&out, s)
                                                .map_err(|e| e.to_string())
                                        }) {
                                        Ok(()) => Some(format!(
                                            "Exported 5-pipeline draft bundle -> {}",
                                            out.display()
                                        )),
                                        Err(e) => Some(e),
                                    };
                                }
                                if ui.button("Export Accepted JSON").clicked() {
                                    let out = std::env::temp_dir()
                                        .join("combine-assist-accepted.json");
                                    self.status_note = match self
                                        .draft_bundle
                                        .accepted_summary_json()
                                        .and_then(|s| {
                                            std::fs::write(&out, s)
                                                .map_err(|e| e.to_string())
                                        }) {
                                        Ok(()) => Some(format!(
                                            "Exported Accepted Gig/Mashup JSON -> {}",
                                            out.display()
                                        )),
                                        Err(e) => Some(e),
                                    };
                                }
                                if ui.button("Rebuild Drafts").clicked() && self.db_path.is_file() {
                                    if let Ok(b) = drafts::generate_all_drafts(
                                        &self.db_path,
                                        self.min_bpm,
                                        self.max_bpm,
                                        &self.start_key,
                                        12,
                                    ) {
                                        self.draft_bundle = b;
                                    }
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
                            if let Some(ref msg) = self.status_note {
                                ui.label(RichText::new(msg).size(11.5).color(OK_TEXT));
                            }
                            ui.add_space(6.0);
                            egui::ScrollArea::vertical()
                                .id_salt("assist-ops-scroll")
                                .max_height(325.0)
                                .show(ui, |ui| {
                                    if let Some(ref d) = active_draft {
                                        for op in &d.operations {
                                            egui::Frame::new()
                                                .fill(BG)
                                                .stroke(egui::Stroke::new(1.0, LINE))
                                                .corner_radius(5.0)
                                                .inner_margin(8)
                                                .show(ui, |ui| {
                                                    ui.set_width(ui.available_width());
                                                    ui.horizontal(|ui| {
                                                        ui.label(
                                                            RichText::new(&op.action)
                                                                .monospace()
                                                                .size(11.0)
                                                                .color(ACCENT),
                                                        );
                                                        ui.label(
                                                            RichText::new(&op.track_label)
                                                                .size(12.0)
                                                                .color(TEXT)
                                                                .strong(),
                                                        );
                                                        ui.with_layout(
                                                            egui::Layout::right_to_left(
                                                                egui::Align::Center,
                                                            ),
                                                            |ui| {
                                                                match op.decision {
                                                                    DraftOpDecision::Accepted => {
                                                                        ui.label(
                                                                            RichText::new("ACCEPTED")
                                                                                .size(10.0)
                                                                                .strong()
                                                                                .color(OK_TEXT),
                                                                        );
                                                                    }
                                                                    DraftOpDecision::Rejected => {
                                                                        ui.label(
                                                                            RichText::new("REJECTED")
                                                                                .size(10.0)
                                                                                .strong()
                                                                                .color(REJECT_TEXT),
                                                                        );
                                                                    }
                                                                    DraftOpDecision::Pending => {}
                                                                }
                                                                ui.label(
                                                                    RichText::new(format!(
                                                                        "{:.0}% conf",
                                                                        op.confidence * 100.0
                                                                    ))
                                                                    .size(11.0)
                                                                    .color(OK_TEXT),
                                                                );
                                                            },
                                                        );
                                                    });
                                                    ui.label(
                                                        RichText::new(&op.rationale)
                                                            .size(11.0)
                                                            .color(MUTED),
                                                    );
                                                });
                                            ui.add_space(4.0);
                                        }
                                    }
                                });
                        });

                    // Right: Structured Field Diff Table + Raw JSON toggle pill
                    egui::Frame::new()
                        .fill(PANEL)
                        .stroke(egui::Stroke::new(1.0, LINE))
                        .corner_radius(8.0)
                        .inner_margin(14)
                        .show(&mut cols[1], |ui| {
                            ui.set_width(ui.available_width());
                            ui.set_min_height(430.0);
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(if self.show_raw_json {
                                        "Reviewable Diff JSON Draft"
                                    } else {
                                        "Reviewable Field Diff Draft"
                                    })
                                    .size(14.5)
                                    .color(TEXT)
                                    .strong(),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui.button("Export Set JSON").clicked() {
                                            let out = std::env::temp_dir()
                                                .join("combine-assist-set.json");
                                            self.status_note =
                                                match serde_json::to_string_pretty(&self.proposal)
                                                    .map_err(|e| e.to_string())
                                                    .and_then(|s| {
                                                        std::fs::write(&out, s)
                                                            .map_err(|e| e.to_string())
                                                    }) {
                                                    Ok(()) => Some(format!(
                                                        "Exported Camelot set JSON to {}",
                                                        out.display()
                                                    )),
                                                    Err(e) => Some(e),
                                                };
                                        }
                                        let raw_fill = if self.show_raw_json {
                                            Color32::from_rgb(0x1E, 0x35, 0x54)
                                        } else {
                                            BG
                                        };
                                        let raw_stroke = if self.show_raw_json {
                                            egui::Stroke::new(1.0, ACCENT)
                                        } else {
                                            egui::Stroke::new(1.0, LINE)
                                        };
                                        let raw_btn = egui::Button::new(
                                            RichText::new("Raw JSON")
                                                .size(11.5)
                                                .strong()
                                                .color(if self.show_raw_json {
                                                    ACCENT
                                                } else {
                                                    MUTED
                                                }),
                                        )
                                        .fill(raw_fill)
                                        .stroke(raw_stroke)
                                        .corner_radius(12.0);
                                        if ui.add(raw_btn).clicked() {
                                            self.show_raw_json = !self.show_raw_json;
                                        }
                                    },
                                );
                            });
                            ui.add_space(4.0);

                            let mut toggle_req: Option<(String, String, DraftOpDecision)> = None;
                            let mut batch_req: Option<DraftOpDecision> = None;

                            if let Some(draft) = self
                                .draft_bundle
                                .drafts
                                .iter()
                                .find(|d| d.pipeline == self.active_pipeline)
                            {
                                let (accepted, rejected, pending) = draft.decision_counts();
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(format!(
                                            "{accepted} accepted · {rejected} rejected · {pending} pending"
                                        ))
                                        .size(11.0)
                                        .color(MUTED),
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui.small_button("Reset").clicked() {
                                                batch_req = Some(DraftOpDecision::Pending);
                                            }
                                            if ui.small_button("Accept All").clicked() {
                                                batch_req = Some(DraftOpDecision::Accepted);
                                            }
                                        },
                                    );
                                });
                            }
                            ui.add_space(4.0);

                            if self.show_raw_json {
                                let json_preview = self
                                    .draft_bundle
                                    .drafts
                                    .iter()
                                    .find(|d| d.pipeline == self.active_pipeline)
                                    .and_then(|d| serde_json::to_string_pretty(d).ok())
                                    .unwrap_or_else(|| "{}".into());
                                egui::Frame::new()
                                    .fill(BG)
                                    .stroke(egui::Stroke::new(1.0, LINE))
                                    .corner_radius(5.0)
                                    .inner_margin(8)
                                    .show(ui, |ui| {
                                        egui::ScrollArea::vertical()
                                            .id_salt("assist-json-preview")
                                            .max_height(335.0)
                                            .show(ui, |ui| {
                                                ui.set_width(ui.available_width());
                                                ui.label(
                                                    RichText::new(json_preview)
                                                        .monospace()
                                                        .size(10.5)
                                                        .color(Color32::from_rgb(0xC8, 0xD2, 0xE3)),
                                                );
                                            });
                                    });
                            } else {
                                let avail = ui.available_width().max(360.0);
                                let col_track = (avail * 0.27).clamp(112.0, 152.0);
                                let col_field = (avail * 0.19).clamp(84.0, 108.0);
                                let col_act = 112.0;
                                let col_diff = (avail - col_track - col_field - col_act - 40.0).max(110.0);

                                // Table column header
                                egui::Frame::new()
                                    .fill(Color32::from_rgb(0x18, 0x1D, 0x28))
                                    .stroke(egui::Stroke::new(1.0, LINE))
                                    .corner_radius(4.0)
                                    .inner_margin(egui::Margin::symmetric(8, 5))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 6.0;
                                            table_cell(ui, col_track, |ui| {
                                                ui.label(RichText::new("Track / ID").size(10.5).strong().color(MUTED));
                                            });
                                            table_cell(ui, col_field, |ui| {
                                                ui.label(RichText::new("Field").size(10.5).strong().color(MUTED));
                                            });
                                            table_cell(ui, col_diff, |ui| {
                                                ui.label(RichText::new("Current -> Proposed").size(10.5).strong().color(MUTED));
                                            });
                                            table_cell(ui, col_act, |ui| {
                                                ui.label(RichText::new("Review").size(10.5).strong().color(MUTED));
                                            });
                                        });
                                    });
                                ui.add_space(4.0);

                                egui::ScrollArea::vertical()
                                    .id_salt(("assist-diff-table", self.active_pipeline as u8))
                                    .max_height(340.0)
                                    .show(ui, |ui| {
                                        let ops = self
                                            .draft_bundle
                                            .drafts
                                            .iter()
                                            .find(|d| d.pipeline == self.active_pipeline)
                                            .map(|d| d.operations.clone())
                                            .unwrap_or_default();

                                        if ops.is_empty() {
                                            ui.label(
                                                RichText::new("No draft diff operations for this pipeline.")
                                                    .size(11.5)
                                                    .color(MUTED),
                                            );
                                        }

                                        for op in &ops {
                                            let diffs = op.field_diffs();
                                            let row_stroke = match op.decision {
                                                DraftOpDecision::Accepted => egui::Stroke::new(1.0, OK_TEXT),
                                                DraftOpDecision::Rejected => egui::Stroke::new(1.0, REJECT_TEXT),
                                                DraftOpDecision::Pending => egui::Stroke::new(1.0, LINE),
                                            };
                                            egui::Frame::new()
                                                .fill(BG)
                                                .stroke(row_stroke)
                                                .corner_radius(5.0)
                                                .inner_margin(egui::Margin::symmetric(8, 5))
                                                .show(ui, |ui| {
                                                    ui.set_width(ui.available_width());
                                                    ui.horizontal(|ui| {
                                                        ui.spacing_mut().item_spacing.x = 6.0;
                                                        table_cell(ui, col_track, |ui| {
                                                            ui.spacing_mut().item_spacing.y = 1.0;
                                                            ui.label(
                                                                RichText::new(&op.track_label)
                                                                    .size(11.0)
                                                                    .strong()
                                                                    .color(TEXT),
                                                            );
                                                            ui.label(
                                                                RichText::new(format!(
                                                                    "#{} · {}",
                                                                    op.target_id, op.target_table
                                                                ))
                                                                .monospace()
                                                                .size(10.0)
                                                                .color(MUTED),
                                                            );
                                                        });

                                                        table_cell(ui, col_field + col_diff + 6.0, |ui| {
                                                            ui.spacing_mut().item_spacing.y = 2.0;
                                                            for entry in &diffs {
                                                                ui.horizontal(|ui| {
                                                                    ui.spacing_mut().item_spacing.x = 6.0;
                                                                    table_cell(ui, col_field, |ui| {
                                                                        ui.label(
                                                                            RichText::new(&entry.field)
                                                                                .monospace()
                                                                                .size(10.5)
                                                                                .color(ACCENT),
                                                                        );
                                                                    });
                                                                    table_cell(ui, col_diff, |ui| {
                                                                        ui.horizontal_wrapped(|ui| {
                                                                            ui.spacing_mut().item_spacing.x = 4.0;
                                                                            ui.label(
                                                                                RichText::new(&entry.current)
                                                                                    .size(10.5)
                                                                                    .color(MUTED),
                                                                            );
                                                                            ui.label(
                                                                                RichText::new("->")
                                                                                    .size(10.5)
                                                                                    .color(ACCENT),
                                                                            );
                                                                            ui.label(
                                                                                RichText::new(&entry.proposed)
                                                                                    .size(10.5)
                                                                                    .strong()
                                                                                    .color(TEXT),
                                                                            );
                                                                        });
                                                                    });
                                                                });
                                                            }
                                                        });

                                                        table_cell(ui, col_act, |ui| {
                                                            ui.horizontal(|ui| {
                                                                ui.spacing_mut().item_spacing.x = 4.0;
                                                                let acc_sel = op.decision == DraftOpDecision::Accepted;
                                                                let rej_sel = op.decision == DraftOpDecision::Rejected;

                                                                let acc_btn = egui::Button::new(
                                                                    RichText::new("Accept")
                                                                        .size(10.5)
                                                                        .strong()
                                                                        .color(if acc_sel {
                                                                            Color32::BLACK
                                                                        } else {
                                                                            OK_TEXT
                                                                        }),
                                                                )
                                                                .fill(if acc_sel {
                                                                    OK_TEXT
                                                                } else {
                                                                    Color32::from_rgb(0x16, 0x2A, 0x22)
                                                                })
                                                                .stroke(egui::Stroke::new(1.0, OK_TEXT))
                                                                .corner_radius(10.0);
                                                                if ui.add(acc_btn).clicked() {
                                                                    toggle_req = Some((
                                                                        op.op_id.clone(),
                                                                        op.track_label.clone(),
                                                                        DraftOpDecision::Accepted,
                                                                    ));
                                                                }

                                                                let rej_btn = egui::Button::new(
                                                                    RichText::new("Reject")
                                                                        .size(10.5)
                                                                        .strong()
                                                                        .color(if rej_sel {
                                                                            Color32::BLACK
                                                                        } else {
                                                                            REJECT_TEXT
                                                                        }),
                                                                )
                                                                .fill(if rej_sel {
                                                                    REJECT_TEXT
                                                                } else {
                                                                    Color32::from_rgb(0x2D, 0x18, 0x1C)
                                                                })
                                                                .stroke(egui::Stroke::new(1.0, REJECT_TEXT))
                                                                .corner_radius(10.0);
                                                                if ui.add(rej_btn).clicked() {
                                                                    toggle_req = Some((
                                                                        op.op_id.clone(),
                                                                        op.track_label.clone(),
                                                                        DraftOpDecision::Rejected,
                                                                    ));
                                                                }
                                                            });
                                                        });
                                                    });
                                                });
                                            ui.add_space(4.0);
                                        }
                                    });
                            }

                            if let Some(decision) = batch_req {
                                if let Some(draft) = self
                                    .draft_bundle
                                    .drafts
                                    .iter_mut()
                                    .find(|d| d.pipeline == self.active_pipeline)
                                {
                                    draft.set_all_decisions(decision);
                                    self.status_note = Some(format!(
                                        "Set all {} operations -> {} (read-only preview)",
                                        draft.operations.len(),
                                        decision.label()
                                    ));
                                }
                            } else if let Some((op_id, track_label, target)) = toggle_req {
                                if let Some(draft) = self
                                    .draft_bundle
                                    .drafts
                                    .iter_mut()
                                    .find(|d| d.pipeline == self.active_pipeline)
                                {
                                    if let Some(new_state) = draft.toggle_op_decision(&op_id, target) {
                                        self.status_note = Some(format!(
                                            "{}: {} -> {}",
                                            op_id,
                                            track_label,
                                            new_state.label()
                                        ));
                                    }
                                }
                            }
                        });
                });
            });
    }
}

impl eframe::App for AssistApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.render_workspace(ui);
        self.step_screenshot(&ctx);
    }
}

fn table_cell(ui: &mut egui::Ui, width: f32, add_contents: impl FnOnce(&mut egui::Ui)) {
    ui.allocate_ui_with_layout(
        egui::vec2(width, 0.0),
        egui::Layout::top_down(egui::Align::Min),
        |ui| {
            ui.set_min_width(width);
            ui.set_max_width(width);
            add_contents(ui);
        },
    );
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
    if cli.drafts_json {
        match export_drafts_bundle_json(&cli) {
            Ok(json) => {
                if let Some(ref out_path) = cli.out {
                    if let Err(e) = std::fs::write(out_path, &json) {
                        eprintln!("Failed writing drafts JSON: {e}");
                        std::process::exit(1);
                    }
                    println!("Wrote Assist drafts JSON to {}", out_path.display());
                } else {
                    println!("{json}");
                }
                return Ok(());
            }
            Err(e) => {
                eprintln!("Draft generation error: {e}");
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
            concat!("app=combine-assist version=", env!("CARGO_PKG_VERSION"), " scope=read-only transport=mcp+sqlite")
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

        let drafts_cli = Cli {
            drafts_json: true,
            demo: true,
            ..Default::default()
        };
        let drafts_raw = export_drafts_bundle_json(&drafts_cli).unwrap();
        let bundle: AssistDraftBundle = serde_json::from_str(&drafts_raw).unwrap();
        assert_eq!(bundle.drafts.len(), 5);
        assert!(bundle.read_only_enforced);
    }

    #[test]
    fn assist_ui_renders_smart_set_mashup_field_diff_table_headless() {
        let ctx = egui::Context::default();
        let cli = Cli {
            demo: true,
            ..Default::default()
        };
        let mut app = AssistApp::new(&ctx, &cli);
        app.active_pipeline = DraftPipelineKind::SmartSetMashupPlanner;
        let mut raw = egui::RawInput::default();
        raw.screen_rect = Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::Vec2::new(1120.0, 720.0),
        ));
        let mut out = ctx.run_ui(raw, |ui| {
            app.render_workspace(ui);
        });
        out.textures_delta.clear();
    }
}
