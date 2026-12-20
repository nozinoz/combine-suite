//! Trellis — standalone controller cue & beat-tick automation sequence designer.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod sequence;
mod sync;

use combine_api::trellis::BeatTick;
use combine_engine::trellis::TrellisPreset;
use eframe::egui::{self, Color32, Pos2, RichText, Stroke};
use sequence::{
    ElementKind, PerfCaptureCommand, PerfCaptureScript, SequencePoint, ShowControlCurveExport,
    TrellisBank, TrellisProject,
};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use sync::{
    EhDeckTarget, MasterClockReceiver, StemChopKind, TrellisAudioLinkPresetBank,
    DEFAULT_STAGE_CLOCK_PORT,
};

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
const WARN_TEXT: Color32 = Color32::from_rgb(0xE3, 0xA2, 0x4A);
const ERR_TEXT: Color32 = Color32::from_rgb(0xF8, 0x71, 0x71);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StatusTone {
    Ok,
    Warn,
    Error,
}

fn resolve_trellis_path(input: &str, default_filename: &str) -> PathBuf {
    let trimmed = input.trim();
    let base = if trimmed.is_empty() {
        PathBuf::from("exports")
    } else {
        PathBuf::from(trimmed)
    };
    let path = if base
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("json") || e.eq_ignore_ascii_case("cscript"))
    {
        if default_filename == "trellis-sequence.json" {
            base
        } else {
            base.with_file_name(default_filename)
        }
    } else {
        base.join(default_filename)
    };
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            let _ = std::fs::create_dir_all(parent);
        }
    }
    path
}

fn active_deck_letter(deck: u8) -> char {
    (b'A' + (deck.min(7))) as char
}

#[derive(Default)]
struct Cli {
    build_info: bool,
    demo: bool,
    screenshot: Option<PathBuf>,
    file: Option<PathBuf>,
    perfcapture: Option<PathBuf>,
    bank: Option<PathBuf>,
}

fn parse_args<I: IntoIterator<Item = String>>(args: I) -> Cli {
    let mut cli = Cli::default();
    let mut it = args.into_iter().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--build-info" => cli.build_info = true,
            "--demo" => cli.demo = true,
            "--screenshot" => cli.screenshot = it.next().map(PathBuf::from),
            "--file" => cli.file = it.next().map(PathBuf::from),
            "--perfcapture" => cli.perfcapture = it.next().map(PathBuf::from),
            "--bank" => cli.bank = it.next().map(PathBuf::from),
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
    perf_script: PerfCaptureScript,
    clock_receiver: MasterClockReceiver,
    selected_deck: u8,
    target_deck: EhDeckTarget,
    stem_chop: StemChopKind,
    selected_lane: usize,
    cursor_beats: f32,
    hand_override_test: bool,
    punch_deck: u8,
    punch_start_beats: f32,
    punch_end_beats: f32,
    punch_cmd_kind: usize,
    punch_value: f32,
    punch_cue_active: bool,
    has_project: bool,
    is_demo: bool,
    lan_sync_local_only: bool,
    file_path_input: String,
    status: Option<String>,
    status_tone: StatusTone,
    shot: Option<ShotState>,
}

impl TrellisApp {
    fn set_status(&mut self, tone: StatusTone, msg: impl Into<String>) {
        self.status_tone = tone;
        self.status = Some(msg.into());
    }

    fn load_project_from_path(&mut self, path: &Path) {
        match TrellisProject::load_json(path) {
            Ok(proj) => {
                self.clock_receiver.last_snapshot.bpm = proj.bpm;
                self.project = proj;
                self.perf_script = self.project.to_perfcapture();
                self.has_project = true;
                self.is_demo = false;
                self.selected_lane = 0;
                self.file_path_input = path.display().to_string();
                self.set_status(
                    StatusTone::Ok,
                    format!("Loaded sequence '{}' ← {}", self.project.name, path.display()),
                );
            }
            Err(e) => {
                self.set_status(
                    StatusTone::Error,
                    format!("Failed opening {}: {e}", path.display()),
                );
            }
        }
    }

    fn load_demo_project(&mut self) {
        self.project = TrellisProject::demo();
        self.perf_script = PerfCaptureScript::demo();
        self.clock_receiver.last_snapshot.bpm = self.project.bpm;
        self.has_project = true;
        self.is_demo = true;
        self.selected_lane = 0;
        self.set_status(StatusTone::Ok, "Loaded Demo Automation Project (Club Opener)");
    }

    fn new(ctx: &egui::Context, cli: &Cli) -> Self {
        let mut visuals = egui::Visuals::dark();
        visuals.panel_fill = BG;
        visuals.window_fill = PANEL;
        ctx.set_visuals(visuals);

        let mut has_project = false;
        let mut is_demo = false;
        let mut init_status: Option<String> = None;
        let mut init_tone = StatusTone::Ok;
        let mut file_path_input = "exports/trellis-sequence.json".to_string();

        let project = if let Some(ref p) = cli.file {
            file_path_input = p.display().to_string();
            match TrellisProject::load_json(p) {
                Ok(proj) => {
                    has_project = true;
                    proj
                }
                Err(e) => {
                    init_tone = StatusTone::Error;
                    init_status = Some(format!("Failed opening {}: {e}", p.display()));
                    TrellisProject::empty()
                }
            }
        } else if let Some(ref p) = cli.bank {
            file_path_input = p.display().to_string();
            match TrellisBank::load_json(p) {
                Ok(b) => {
                    if let Some(first) = b.projects.into_iter().next() {
                        has_project = true;
                        first
                    } else {
                        init_tone = StatusTone::Warn;
                        init_status = Some(format!("Bank {} contains no projects", p.display()));
                        TrellisProject::empty()
                    }
                }
                Err(e) => {
                    init_tone = StatusTone::Error;
                    init_status = Some(format!("Failed opening bank {}: {e}", p.display()));
                    TrellisProject::empty()
                }
            }
        } else if cli.demo {
            has_project = true;
            is_demo = true;
            TrellisProject::demo()
        } else {
            TrellisProject::empty()
        };

        let perf_script = if let Some(ref p) = cli.perfcapture {
            match PerfCaptureScript::load_json(p) {
                Ok(sc) => {
                    has_project = true;
                    sc
                }
                Err(e) => {
                    init_tone = StatusTone::Error;
                    init_status = Some(format!("Failed opening PerfCapture {}: {e}", p.display()));
                    PerfCaptureScript::empty()
                }
            }
        } else if cli.demo {
            PerfCaptureScript::demo()
        } else if has_project {
            project.to_perfcapture()
        } else {
            PerfCaptureScript::empty()
        };

        let bpm = project.bpm;
        Self {
            project,
            perf_script,
            clock_receiver: MasterClockReceiver::new(bpm),
            selected_deck: 0,
            target_deck: EhDeckTarget::E,
            stem_chop: StemChopKind::Drums,
            selected_lane: 0,
            cursor_beats: 4.0,
            hand_override_test: false,
            punch_deck: 0,
            punch_start_beats: 2.0,
            punch_end_beats: 4.0,
            punch_cmd_kind: 3, // Filter
            punch_value: 0.72,
            punch_cue_active: true,
            has_project,
            is_demo,
            lan_sync_local_only: false,
            file_path_input,
            status: init_status,
            status_tone: init_tone,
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

    fn render_workspace(&mut self, ui: &mut egui::Ui) {
        if self.clock_receiver.enabled {
            if let Some(snap) = self.clock_receiver.poll_udp() {
                let lock = self.clock_receiver.sample_lock(48_000.0, self.project.bars);
                let evals = self.project.lock_to_master_clock(&lock, 48_000.0);
                self.cursor_beats = (lock.beat as f32).clamp(0.0, 16.0);
                let deck_char = active_deck_letter(self.selected_deck);
                self.set_status(
                    if self.lan_sync_local_only {
                        StatusTone::Warn
                    } else {
                        StatusTone::Ok
                    },
                    format!(
                        "Master Clock ({}) → Deck {deck_char} · {:.1} BPM · beat {:.2} · {} active lanes (err {:.2} ms)",
                        snap.source,
                        lock.bpm,
                        lock.beat,
                        evals.len(),
                        lock.phase_error_ms
                    ),
                );
            }
        }
        egui::Frame::new()
            .fill(BG)
            .inner_margin(14)
            .show(ui, |ui| {
                egui::Frame::new()
                    .fill(PANEL)
                    .stroke(Stroke::new(1.0, LINE))
                    .corner_radius(8.0)
                    .inner_margin(egui::Margin::symmetric(14, 9))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.label(
                                    RichText::new("Combine : Trellis")
                                        .size(20.0)
                                        .color(TEXT)
                                        .strong(),
                                );
                                ui.label(
                                    RichText::new(format!(
                                        "Controller Cue & BeatTick Automation Studio · {} · {:.1} BPM · {} bars",
                                        self.project.name, self.project.bpm, self.project.bars
                                    ))
                                    .size(12.0)
                                    .color(MUTED),
                                );
                            });

                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0;

                                    let sync_btn = egui::Button::new(
                                        RichText::new("Sync → PerfCapture")
                                            .size(12.0)
                                            .strong()
                                            .color(Color32::WHITE),
                                    )
                                    .fill(Color32::from_rgb(0x1E, 0x42, 0x6E))
                                    .stroke(Stroke::new(1.2, ACCENT))
                                    .corner_radius(5.0)
                                    .min_size(egui::vec2(0.0, 26.0));
                                    if ui.add(sync_btn).clicked() {
                                        self.perf_script = self.project.to_perfcapture();
                                        self.set_status(
                                            StatusTone::Ok,
                                            format!(
                                                "Synced {} events into PerfCapture script",
                                                self.perf_script.events.len()
                                            ),
                                        );
                                    }

                                    ui.menu_button(
                                        RichText::new("Export ▼").size(12.0).color(TEXT),
                                        |ui| {
                                            if ui.button("Save Sequence JSON").clicked() {
                                                let out = resolve_trellis_path(
                                                    &self.file_path_input,
                                                    "trellis-sequence.json",
                                                );
                                                match self.project.save_json(&out) {
                                                    Ok(()) => self.set_status(
                                                        StatusTone::Ok,
                                                        format!("Saved sequence → {}", out.display()),
                                                    ),
                                                    Err(e) => self.set_status(StatusTone::Error, e),
                                                }
                                                ui.close();
                                            }
                                            if ui.button("Export PerfCapture JSON").clicked() {
                                                let out = resolve_trellis_path(
                                                    &self.file_path_input,
                                                    "trellis-perfcapture.json",
                                                );
                                                match self.perf_script.save_json(&out) {
                                                    Ok(()) => self.set_status(
                                                        StatusTone::Ok,
                                                        format!(
                                                            "Saved PerfCapture script → {}",
                                                            out.display()
                                                        ),
                                                    ),
                                                    Err(e) => self.set_status(StatusTone::Error, e),
                                                }
                                                ui.close();
                                            }
                                            if ui.button("Export Bank JSON").clicked() {
                                                let bank = TrellisBank {
                                                    schema: sequence::TRELLIS_BANK_SCHEMA.into(),
                                                    bank_name: self.project.name.clone(),
                                                    projects: vec![self.project.clone()],
                                                };
                                                let out = resolve_trellis_path(
                                                    &self.file_path_input,
                                                    "trellis-bank.json",
                                                );
                                                match bank.save_json(&out) {
                                                    Ok(()) => self.set_status(
                                                        StatusTone::Ok,
                                                        format!("Saved Trellis bank → {}", out.display()),
                                                    ),
                                                    Err(e) => self.set_status(StatusTone::Error, e),
                                                }
                                                ui.close();
                                            }
                                            if ui.button("Export Console Curves").clicked() {
                                                let curves = self.project.to_console_curves(25.0);
                                                let out = resolve_trellis_path(
                                                    &self.file_path_input,
                                                    "trellis-console-curves.json",
                                                );
                                                match curves.save_json(&out) {
                                                    Ok(()) => self.set_status(
                                                        StatusTone::Ok,
                                                        format!(
                                                            "Saved Console curves ({} lanes) → {}",
                                                            curves.lanes.len(),
                                                            out.display()
                                                        ),
                                                    ),
                                                    Err(e) => self.set_status(StatusTone::Error, e),
                                                }
                                                ui.close();
                                            }
                                            if ui.button("Export E-H Stem-Chop .cscript").clicked() {
                                                let filename = format!(
                                                    "trellis-deck-{}-{}.cscript",
                                                    self.target_deck.letter().to_ascii_lowercase(),
                                                    self.stem_chop.as_str()
                                                );
                                                let out = resolve_trellis_path(
                                                    &self.file_path_input,
                                                    &filename,
                                                );
                                                match self.project.export_eh_stem_chop_cscript(
                                                    &out,
                                                    self.target_deck,
                                                    self.stem_chop,
                                                ) {
                                                    Ok(()) => self.set_status(
                                                        StatusTone::Ok,
                                                        format!(
                                                            "Saved Deck {} {} .cscript → {}",
                                                            self.target_deck.letter(),
                                                            self.stem_chop.label(),
                                                            out.display()
                                                        ),
                                                    ),
                                                    Err(e) => self.set_status(StatusTone::Error, e),
                                                }
                                                ui.close();
                                            }
                                            if ui.button("Export AudioLink Bank JSON").clicked() {
                                                let bank = TrellisAudioLinkPresetBank::from_project(
                                                    &self.project,
                                                    self.target_deck,
                                                    self.stem_chop,
                                                    48_000,
                                                );
                                                let out = resolve_trellis_path(
                                                    &self.file_path_input,
                                                    "trellis-audiolink-bank.json",
                                                );
                                                match bank.save_json(&out) {
                                                    Ok(()) => self.set_status(
                                                        StatusTone::Ok,
                                                        format!(
                                                            "Saved AudioLink bank → {}",
                                                            out.display()
                                                        ),
                                                    ),
                                                    Err(e) => self.set_status(StatusTone::Error, e),
                                                }
                                                ui.close();
                                            }
                                        },
                                    );

                                    ui.menu_button(
                                        RichText::new("Import ▼").size(12.0).color(TEXT),
                                        |ui| {
                                            if ui.button("Import Sequence JSON").clicked() {
                                                let path = resolve_trellis_path(
                                                    &self.file_path_input,
                                                    "trellis-sequence.json",
                                                );
                                                self.load_project_from_path(&path);
                                                ui.close();
                                            }
                                            if ui.button("Import Console Curves").clicked() {
                                                let path = resolve_trellis_path(
                                                    &self.file_path_input,
                                                    "trellis-console-curves.json",
                                                );
                                                match ShowControlCurveExport::load_json(&path) {
                                                    Ok(curves) => {
                                                        self.project =
                                                            TrellisProject::from_console_curves(
                                                                &curves,
                                                            );
                                                        self.has_project = true;
                                                        self.is_demo = false;
                                                        self.set_status(
                                                            StatusTone::Ok,
                                                            format!(
                                                                "Imported Console curves ({} lanes)",
                                                                self.project.lanes.len()
                                                            ),
                                                        );
                                                    }
                                                    Err(e) => self.set_status(StatusTone::Error, e),
                                                }
                                                ui.close();
                                            }
                                        },
                                    );

                                    ui.menu_button(
                                        RichText::new("Presets ▼").size(12.0).color(TEXT),
                                        |ui| {
                                            if ui.button("Filter Sweep Preset").clicked() {
                                                if self.project.lanes.is_empty() {
                                                    self.project = TrellisProject::blank_template();
                                                    self.has_project = true;
                                                }
                                                let tick = BeatTick(
                                                    (self.cursor_beats as i64)
                                                        * BeatTick::TICKS_PER_BEAT,
                                                );
                                                self.project.apply_preset(
                                                    0,
                                                    TrellisPreset::FilterSweep,
                                                    tick,
                                                );
                                                self.set_status(
                                                    StatusTone::Ok,
                                                    "Added FilterSweep preset breakpoint",
                                                );
                                                ui.close();
                                            }
                                            if ui.button("Echo Build Preset").clicked() {
                                                if self.project.lanes.is_empty() {
                                                    self.project = TrellisProject::blank_template();
                                                    self.has_project = true;
                                                }
                                                let tick = BeatTick(
                                                    (self.cursor_beats as i64)
                                                        * BeatTick::TICKS_PER_BEAT,
                                                );
                                                self.project.apply_preset(
                                                    0,
                                                    TrellisPreset::EchoBuild,
                                                    tick,
                                                );
                                                self.set_status(
                                                    StatusTone::Ok,
                                                    "Added EchoBuild preset breakpoint",
                                                );
                                                ui.close();
                                            }
                                        },
                                    );

                                    if ui.button("Save").clicked() {
                                        let out = resolve_trellis_path(
                                            &self.file_path_input,
                                            "trellis-sequence.json",
                                        );
                                        match self.project.save_json(&out) {
                                            Ok(()) => self.set_status(
                                                StatusTone::Ok,
                                                format!("Saved sequence → {}", out.display()),
                                            ),
                                            Err(e) => self.set_status(StatusTone::Error, e),
                                        }
                                    }
                                    if ui.button("Open").clicked() {
                                        let p = resolve_trellis_path(
                                            &self.file_path_input,
                                            "trellis-sequence.json",
                                        );
                                        self.load_project_from_path(&p);
                                    }
                                    ui.add(
                                        egui::TextEdit::singleline(&mut self.file_path_input)
                                            .desired_width(185.0)
                                            .hint_text("exports/trellis-sequence.json"),
                                    );
                                },
                            );
                        });
                    });

                if !self.has_project && !self.is_demo {
                    ui.add_space(8.0);
                    egui::Frame::new()
                        .fill(Color32::from_rgb(0x26, 0x1E, 0x12))
                        .stroke(Stroke::new(1.0, WARN_TEXT))
                        .corner_radius(6.0)
                        .inner_margin(egui::Margin::symmetric(12, 8))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(
                                        "No project loaded — open a Trellis JSON file or click Load Demo",
                                    )
                                    .size(12.0)
                                    .color(WARN_TEXT)
                                    .strong(),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui.button("Load Demo").clicked() {
                                            self.load_demo_project();
                                        }
                                        if ui.button("New Blank Lanes").clicked() {
                                            self.project = TrellisProject::blank_template();
                                            self.perf_script = PerfCaptureScript::empty();
                                            self.has_project = true;
                                            self.is_demo = false;
                                            self.set_status(
                                                StatusTone::Ok,
                                                "Created new blank 3-lane sequence",
                                            );
                                        }
                                        if ui.button("Open Project").clicked() {
                                            let p = resolve_trellis_path(
                                                &self.file_path_input,
                                                "trellis-sequence.json",
                                            );
                                            self.load_project_from_path(&p);
                                        }
                                    },
                                );
                            });
                        });
                }

                if let Some(st) = &self.status {
                    ui.add_space(6.0);
                    let col = match self.status_tone {
                        StatusTone::Ok => OK_TEXT,
                        StatusTone::Warn => WARN_TEXT,
                        StatusTone::Error => ERR_TEXT,
                    };
                    ui.label(RichText::new(st).size(12.0).color(col).strong());
                }
                ui.add_space(8.0);

                ui.horizontal(|ui| {
                    ui.label(RichText::new("Inspect Beat:").size(12.0).color(MUTED));
                    ui.add(egui::Slider::new(&mut self.cursor_beats, 0.0..=16.0).suffix(" b"));
                    ui.checkbox(&mut self.hand_override_test, "Simulate 1-bar Hand Takeover");
                    ui.separator();
                    let sync_on = self.clock_receiver.enabled;
                    let (sync_lbl, sync_col) = if !sync_on {
                        ("Sync RX", MUTED)
                    } else if self.lan_sync_local_only {
                        ("Sync RX (Local)", WARN_TEXT)
                    } else {
                        ("Sync RX ON", OK_TEXT)
                    };
                    if ui
                        .selectable_label(sync_on, RichText::new(sync_lbl).color(sync_col))
                        .clicked()
                    {
                        let next = !sync_on;
                        let addr = format!("0.0.0.0:{DEFAULT_STAGE_CLOCK_PORT}");
                        if !next {
                            let _ = self.clock_receiver.set_udp_enabled(false, &addr);
                            self.lan_sync_local_only = false;
                            self.set_status(StatusTone::Ok, "LAN Sync RX stopped");
                        } else {
                            match self.clock_receiver.set_udp_enabled(true, &addr) {
                                Ok(()) => {
                                    self.lan_sync_local_only = false;
                                    self.set_status(
                                        StatusTone::Ok,
                                        format!(
                                            "LAN Sync active on UDP {DEFAULT_STAGE_CLOCK_PORT} → Deck {}",
                                            active_deck_letter(self.selected_deck)
                                        ),
                                    );
                                }
                                Err(e) => {
                                    if self.clock_receiver.set_udp_enabled(true, "127.0.0.1:0").is_ok() {
                                        self.lan_sync_local_only = true;
                                        self.set_status(
                                            StatusTone::Warn,
                                            "LAN Sync offline (UDP 20808 in use) — local preview only",
                                        );
                                    } else {
                                        self.lan_sync_local_only = false;
                                        self.set_status(
                                            StatusTone::Error,
                                            format!("LAN Sync offline: {e}"),
                                        );
                                    }
                                }
                            }
                        }
                    }
                    ui.label(RichText::new("Deck").size(11.5).color(MUTED));
                    for d in 0u8..8u8 {
                        let lbl = format!("{}", (b'A' + d) as char);
                        if ui.selectable_label(self.selected_deck == d, lbl).clicked() {
                            self.selected_deck = d;
                            self.punch_deck = d;
                            if d >= 4 {
                                let eh = EhDeckTarget::ALL[(d - 4) as usize];
                                self.target_deck = eh;
                                self.clock_receiver.target_deck = eh;
                            }
                        }
                    }
                    ui.separator();
                    for stem in StemChopKind::ALL {
                        if ui.selectable_label(self.stem_chop == stem, stem.label()).clicked() {
                            self.stem_chop = stem;
                        }
                    }
                });
                ui.add_space(8.0);

                ui.columns(2, |cols| {
                    // Left column: BeatTick Automation Lanes
                    egui::ScrollArea::vertical()
                        .id_salt("trellis-lanes-scroll")
                        .show(&mut cols[0], |ui| {
                            let lane_count = self.project.lanes.len();
                            if lane_count == 0 {
                                egui::Frame::new()
                                    .fill(PANEL)
                                    .stroke(Stroke::new(1.0, LINE))
                                    .corner_radius(8.0)
                                    .inner_margin(14)
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        ui.label(
                                            RichText::new("No automation lanes yet. Click New Blank Lanes, Open Project, or Load Demo.")
                                                .size(12.0)
                                                .color(MUTED),
                                        );
                                    });
                            }
                            for idx in 0..lane_count {
                                let lane = &self.project.lanes[idx];
                                let selected = idx == self.selected_lane;
                                let probe_tick =
                                    BeatTick((self.cursor_beats * BeatTick::TICKS_PER_BEAT as f32) as i64);
                                let val_now = if self.hand_override_test {
                                    sequence::simulate_hand_takeover(
                                        lane,
                                        BeatTick(960 * 2),
                                        0.85,
                                        probe_tick,
                                    )
                                } else {
                                    lane.evaluate_at(probe_tick)
                                };
                                let _api_el = lane.element.to_api();

                                let resp = egui::Frame::new()
                                    .fill(PANEL)
                                    .stroke(egui::Stroke::new(
                                        if selected { 1.5 } else { 1.0 },
                                        if selected { ACCENT } else { LINE },
                                    ))
                                    .corner_radius(8.0)
                                    .inner_margin(9)
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new(format!(
                                                    "Deck {} · {}",
                                                    active_deck_letter(lane.deck),
                                                    lane.element.label()
                                                ))
                                                .size(13.0)
                                                .color(TEXT)
                                                .strong(),
                                            );
                                            ui.label(
                                                RichText::new(format!(
                                                    "Mode: {} · {} pts",
                                                    lane.mode,
                                                    lane.events.len()
                                                ))
                                                .size(11.5)
                                                .color(MUTED),
                                            );
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    let txt = val_now
                                                        .map(|v| {
                                                            format!(
                                                                "Val @ {:.1}b = {}",
                                                                self.cursor_beats,
                                                                lane.element.format_value(v)
                                                            )
                                                        })
                                                        .unwrap_or_else(|| "Clean (bypassed)".into());
                                                    ui.label(RichText::new(txt).size(11.5).color(OK_TEXT));
                                                },
                                            );
                                        });
                                        ui.add_space(4.0);
                                        let (outer, _) = ui.allocate_exact_size(
                                            egui::vec2(ui.available_width(), 100.0),
                                            egui::Sense::hover(),
                                        );
                                        let y_axis_w = 38.0;
                                        let x_axis_h = 15.0;
                                        let plot = egui::Rect::from_min_max(
                                            Pos2::new(outer.left() + y_axis_w, outer.top()),
                                            Pos2::new(outer.right(), outer.bottom() - x_axis_h),
                                        );
                                        let p = ui.painter_at(outer);
                                        p.rect_filled(plot, 4.0, Color32::from_rgb(0x0A, 0x0D, 0x12));

                                        let (y_top, y_mid, y_bot, y_unit) = lane.element.y_axis_labels();
                                        p.text(
                                            Pos2::new(outer.left() + y_axis_w - 4.0, plot.top() + 2.0),
                                            egui::Align2::RIGHT_TOP,
                                            y_top,
                                            egui::FontId::monospace(9.0),
                                            MUTED,
                                        );
                                        p.text(
                                            Pos2::new(outer.left() + y_axis_w - 4.0, plot.center().y),
                                            egui::Align2::RIGHT_CENTER,
                                            y_mid,
                                            egui::FontId::monospace(9.0),
                                            Color32::from_rgb(0x6C, 0x76, 0x89),
                                        );
                                        p.text(
                                            Pos2::new(outer.left() + y_axis_w - 4.0, plot.bottom() - 2.0),
                                            egui::Align2::RIGHT_BOTTOM,
                                            y_bot,
                                            egui::FontId::monospace(9.0),
                                            MUTED,
                                        );
                                        p.text(
                                            Pos2::new(outer.left() + y_axis_w - 4.0, outer.bottom() - 1.0),
                                            egui::Align2::RIGHT_BOTTOM,
                                            y_unit,
                                            egui::FontId::proportional(8.5),
                                            ACCENT,
                                        );

                                        let max_ticks = (16 * BeatTick::TICKS_PER_BEAT) as f32;
                                        for beat in 0..=16 {
                                            let bx = plot.left() + (beat as f32 / 16.0) * plot.width();
                                            let is_bar = beat % 4 == 0;
                                            let grid_col = if is_bar {
                                                Color32::from_rgb(0x2B, 0x33, 0x44)
                                            } else {
                                                Color32::from_rgb(0x17, 0x1B, 0x24)
                                            };
                                            p.line_segment(
                                                [Pos2::new(bx, plot.top()), Pos2::new(bx, plot.bottom())],
                                                Stroke::new(if is_bar { 1.2 } else { 1.0 }, grid_col),
                                            );
                                            if is_bar {
                                                let bar_num = (beat / 4) + 1;
                                                let align = if beat == 0 {
                                                    egui::Align2::LEFT_BOTTOM
                                                } else if beat == 16 {
                                                    egui::Align2::RIGHT_BOTTOM
                                                } else {
                                                    egui::Align2::CENTER_BOTTOM
                                                };
                                                p.text(
                                                    Pos2::new(bx, outer.bottom() - 1.0),
                                                    align,
                                                    format!("Bar {bar_num}"),
                                                    egui::FontId::monospace(9.0),
                                                    MUTED,
                                                );
                                            }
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
                                            Stroke::new(1.5, WARN_TEXT),
                                        );
                                    })
                                    .response;
                                if resp.clicked() {
                                    self.selected_lane = idx;
                                }
                                ui.add_space(6.0);
                            }
                            let active_lane_lbl = self
                                .project
                                .lanes
                                .get(self.selected_lane)
                                .map(|l| l.element.label())
                                .unwrap_or_else(|| "Lane".into());
                            let add_btn_lbl = format!("+ Add {active_lane_lbl} Breakpoint at Cursor");
                            if ui
                                .add_enabled(!self.project.lanes.is_empty(), egui::Button::new(add_btn_lbl))
                                .clicked()
                            {
                                if let Some(l) = self.project.lanes.get_mut(self.selected_lane) {
                                    let val = match l.element {
                                        ElementKind::Filter => 0.35,
                                        ElementKind::EffectAmount => 0.65,
                                        ElementKind::EffectOnOff | ElementKind::StemMute(_) => 1.0,
                                    };
                                    let shape = l.element.default_shape();
                                    let lane_lbl = l.element.label();
                                    l.events.push(SequencePoint {
                                        tick: (self.cursor_beats * BeatTick::TICKS_PER_BEAT as f32) as i64,
                                        audio_frame_anchor: 0,
                                        value: val,
                                        shape,
                                    });
                                    l.sort_points();
                                    self.set_status(
                                        StatusTone::Ok,
                                        format!(
                                            "Added {lane_lbl} breakpoint at beat {:.1}",
                                            self.cursor_beats
                                        ),
                                    );
                                }
                            }
                        });

                    // Right column: Performance Capture (PerfCapture) Session Script & Punch-In Editor
                    egui::Frame::new()
                        .fill(PANEL)
                        .stroke(egui::Stroke::new(1.0, LINE))
                        .corner_radius(8.0)
                        .inner_margin(12)
                        .show(&mut cols[1], |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("PerfCapture Session Script")
                                        .size(14.5)
                                        .color(TEXT)
                                        .strong(),
                                );
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    ui.label(
                                        RichText::new(format!(
                                            "{} · {} events",
                                            self.perf_script.schema,
                                            self.perf_script.events.len()
                                        ))
                                        .size(11.0)
                                        .color(ACCENT),
                                    );
                                });
                            });
                            ui.add_space(6.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new("Deck").size(11.5).color(MUTED));
                                for d in 0u8..8u8 {
                                    let lbl = format!("{}", (b'A' + d) as char);
                                if ui.selectable_label(self.punch_deck == d, lbl).clicked() {
                                        self.punch_deck = d;
                                        self.selected_deck = d;
                                        if d >= 4 {
                                            self.target_deck = EhDeckTarget::ALL[(d - 4) as usize];
                                        }
                                    }
                                }
                            });
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new("Punch Range (beats):").size(11.5).color(MUTED));
                                ui.add(
                                    egui::DragValue::new(&mut self.punch_start_beats)
                                        .range(0.0..=32.0)
                                        .speed(0.25)
                                        .prefix("Start "),
                                );
                                ui.add(
                                    egui::DragValue::new(&mut self.punch_end_beats)
                                        .range(0.0..=32.0)
                                        .speed(0.25)
                                        .prefix("End "),
                                );
                            });
                            ui.horizontal_wrapped(|ui| {
                                for (idx, lbl) in ["PlayToggle", "Cue", "Fader", "Filter"].iter().enumerate() {
                                    if ui.selectable_label(self.punch_cmd_kind == idx, *lbl).clicked() {
                                        self.punch_cmd_kind = idx;
                                    }
                                }
                                match self.punch_cmd_kind {
                                    1 => {
                                        ui.checkbox(&mut self.punch_cue_active, "Active");
                                    }
                                    2 | 3 => {
                                        ui.add(
                                            egui::Slider::new(&mut self.punch_value, 0.0..=1.0)
                                                .fixed_decimals(2),
                                        );
                                    }
                                    _ => {}
                                }
                                if ui.button("+ Punch-In Edit").clicked() {
                                    let start_t = (self.punch_start_beats * BeatTick::TICKS_PER_BEAT as f32) as i64;
                                    let end_t = (self.punch_end_beats * BeatTick::TICKS_PER_BEAT as f32) as i64;
                                    let mid_t = (start_t + end_t) / 2;
                                    let cmd = match self.punch_cmd_kind {
                                        0 => PerfCaptureCommand::PlayToggle,
                                        1 => PerfCaptureCommand::Cue { active: self.punch_cue_active },
                                        2 => PerfCaptureCommand::Fader { value: self.punch_value },
                                        _ => PerfCaptureCommand::Filter { value: self.punch_value },
                                    };
                                    let removed = self.perf_script.punch_in_replace(
                                        self.punch_deck,
                                        start_t,
                                        end_t,
                                        vec![(mid_t, cmd, "Punch-in edit".into())],
                                    );
                                    self.has_project = true;
                                    self.set_status(
                                        StatusTone::Ok,
                                        format!(
                                            "Punch-in Deck {} [{:.1}..{:.1}b] replaced {} event(s)",
                                            active_deck_letter(self.punch_deck),
                                            self.punch_start_beats,
                                            self.punch_end_beats,
                                            removed
                                        ),
                                    );
                                }
                            });
                            ui.add_space(8.0);
                            egui::ScrollArea::vertical()
                                .id_salt("perfcapture-events-scroll")
                                .show(ui, |ui| {
                                    for ev in &self.perf_script.events {
                                        let beats = ev.tick as f32 / BeatTick::TICKS_PER_BEAT as f32;
                                        egui::Frame::new()
                                            .fill(Color32::from_rgb(0x0A, 0x0D, 0x12))
                                            .stroke(Stroke::new(1.0, LINE))
                                            .corner_radius(5.0)
                                            .inner_margin(8)
                                            .show(ui, |ui| {
                                                ui.set_width(ui.available_width());
                                                ui.horizontal(|ui| {
                                                    ui.label(
                                                        RichText::new(format!("{beats:5.2}b"))
                                                            .monospace()
                                                            .size(11.5)
                                                            .color(ACCENT),
                                                    );
                                                    ui.label(
                                                        RichText::new(format!("Deck {}", (b'A' + ev.deck) as char))
                                                            .size(12.0)
                                                            .color(TEXT)
                                                            .strong(),
                                                    );
                                                    ui.label(
                                                        RichText::new(ev.command.label())
                                                            .monospace()
                                                            .size(11.5)
                                                            .color(OK_TEXT),
                                                    );
                                                    if ev.command.to_controller_command(ev.deck).is_some() {
                                                        ui.label(
                                                            RichText::new("API")
                                                                .size(10.0)
                                                                .color(ACCENT),
                                                        );
                                                    }
                                                    ui.with_layout(
                                                        egui::Layout::right_to_left(egui::Align::Center),
                                                        |ui| {
                                                            if ev.punch_in {
                                                                ui.label(
                                                                    RichText::new("PUNCH-IN")
                                                                        .size(10.5)
                                                                        .color(Color32::from_rgb(0xE3, 0xA2, 0x4A))
                                                                        .strong(),
                                                                );
                                                            }
                                                            ui.label(
                                                                RichText::new(&ev.note)
                                                                    .size(11.0)
                                                                    .color(MUTED),
                                                            );
                                                        },
                                                    );
                                                });
                                            });
                                        ui.add_space(4.0);
                                    }
                                });
                        });
                });
            });
    }
}

impl eframe::App for TrellisApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ui, |ui| {
                self.render_workspace(ui);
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
            .with_inner_size([1180.0, 640.0])
            .with_min_inner_size([920.0, 540.0]),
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
    }

    #[test]
    fn build_info_reports_v030() {
        assert_eq!(
            BUILD_INFO,
            concat!("app=trellis version=", env!("CARGO_PKG_VERSION"), " scope=authoring transport=json")
        );
    }

    #[test]
    fn trellis_renders_headless_without_panics() {
        let ctx = egui::Context::default();
        let cli = Cli::default();
        let mut app = TrellisApp::new(&ctx, &cli);
        assert!(!app.has_project);
        assert!(!app.is_demo);
        assert!(app.project.lanes.is_empty());

        let mut raw = egui::RawInput::default();
        raw.screen_rect = Some(egui::Rect::from_min_size(
            Pos2::ZERO,
            egui::Vec2::new(1180.0, 640.0),
        ));
        let mut out = ctx.run_ui(raw, |ui| {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ui, |ui| {
                    app.render_workspace(ui);
                });
        });
        out.textures_delta.clear();

        let demo_cli = Cli {
            demo: true,
            ..Default::default()
        };
        let mut demo_app = TrellisApp::new(&ctx, &demo_cli);
        assert!(demo_app.has_project);
        assert!(demo_app.is_demo);
        assert_eq!(demo_app.project.lanes.len(), 3);
        assert_eq!(demo_app.project.lanes[2].element.label(), "Drums");
        let mut raw2 = egui::RawInput::default();
        raw2.screen_rect = Some(egui::Rect::from_min_size(
            Pos2::ZERO,
            egui::Vec2::new(1180.0, 640.0),
        ));
        let mut out2 = ctx.run_ui(raw2, |ui| {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ui, |ui| {
                    demo_app.render_workspace(ui);
                });
        });
        out2.textures_delta.clear();
    }
}
