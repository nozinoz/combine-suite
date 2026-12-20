//! Combine : Console UI (`FOH Monitor`, `Show Control`, `Show Recorder`, `Timecode & Bridges`).

use crate::audio_io::ConsoleAudioEngine;
use crate::broadcast::BroadcastWorker;
use crate::foh_calibration::FohCalibrationEngine;
use crate::foh_io::{self, FohJobConfig, FohWorker};
use crate::lighting::LightingEngine;
use crate::perf_capture;
use crate::show_control::ShowControlEngine;
use crate::show_recorder::ShowRecorderEngine;
use crate::telemetry::{
    DeckTelemetry, FlightDumpSummary, HealthStatus, TelemetrySnapshot, TelemetryStore, CONSOLE_SCOPE,
};
use crate::ui_workspaces;
use combine_api::console::ExtendedConsoleSnapshot;
use combine_api::pipe_door::MasterControlCmd;
use combine_api::ws_door::GuestScope;
use eframe::egui::{self, Color32, FontId, Pos2, Rect, RichText, Stroke, StrokeKind, Vec2};
use std::net::SocketAddr;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum WorkspaceTab {
    #[default]
    FohMonitor,
    ShowControl,
    ShowRecorder,
    TimecodeAndBridges,
    FohCalibration,
}

impl WorkspaceTab {
    pub const ALL: &'static [Self] = &[
        Self::FohMonitor,
        Self::ShowControl,
        Self::ShowRecorder,
        Self::TimecodeAndBridges,
        Self::FohCalibration,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::FohMonitor => "FOH Monitor",
            Self::ShowControl => "Show Control",
            Self::ShowRecorder => "Show Recorder",
            Self::TimecodeAndBridges => "Timecode & Bridges",
            Self::FohCalibration => "FOH Cal",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ShowInspectorTab {
    #[default]
    CuesAndChase,
    DmxAndPilotTone,
    StageLink,
}

impl ShowInspectorTab {
    pub const ALL: &'static [Self] = &[
        Self::CuesAndChase,
        Self::DmxAndPilotTone,
        Self::StageLink,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::CuesAndChase => "Cues & Chase",
            Self::DmxAndPilotTone => "DMX & Pilot-Tone",
            Self::StageLink => "Stage Link",
        }
    }
}

pub struct ConsoleUiState {
    pub active_tab: WorkspaceTab,
    pub show_inspector_tab: ShowInspectorTab,
    pub bottom_tab: u8,
    pub show_8_decks: bool,
    pub perfcapture_status: Option<String>,
    pub ws_ack_ids: Vec<u64>,
    pub foh_broadcast_target: String,
    pub foh_use_pcm_pipe: bool,
    pub foh_note: Option<String>,
    pub foh_control_enabled: bool,
    pub master_ctrl: MasterControlCmd,
    pub ctrl_status: Option<String>,
    pub recorder_primary_dir: String,
    pub recorder_secondary_dir: String,
    pub recorder_use_src_96_48: bool,
    pub recorder_marker_input: String,
    pub recorder_note: Option<String>,
    pub recorder_selected_ch: usize,
    pub recorder_view_mixer: bool,
    pub last_take_dir: Option<PathBuf>,
    pub loop_virtual_soundcheck: bool,
    pub show_cue_name: String,
    pub show_scene_num: u16,
    pub broadcast_tcp_input: String,
    pub broadcast_vod_dir: String,
    pub broadcast_backup_vod_dir: String,
    pub broadcast_key_note: Option<String>,
    pub broadcast_status_note: Option<String>,
    pub broadcast_error: Option<String>,
    pub cal_status_note: Option<String>,
    pub cal_manual_notch_hz: f32,
}

impl Default for ConsoleUiState {
    fn default() -> Self {
        let base_rec = foh_io::default_recordings_dir();
        Self {
            active_tab: WorkspaceTab::FohMonitor,
            show_inspector_tab: ShowInspectorTab::CuesAndChase,
            bottom_tab: 4, // Show WebSocket Guest monitor cleanly in default view
            show_8_decks: true,
            perfcapture_status: None,
            ws_ack_ids: Vec::new(),
            foh_broadcast_target: "127.0.0.1:9100".to_string(),
            foh_use_pcm_pipe: true,
            foh_note: None,
            foh_control_enabled: false,
            master_ctrl: MasterControlCmd {
                eq_hi: 1.0,
                eq_mid: 1.0,
                eq_lo: 1.0,
                comp_thresh_db: -6.0,
                limiter_ceiling_db: -0.3,
            },
            ctrl_status: None,
            recorder_primary_dir: base_rec.join("takes").to_string_lossy().into_owned(),
            recorder_secondary_dir: String::new(),
            recorder_use_src_96_48: false,
            recorder_marker_input: String::new(),
            recorder_note: None,
            recorder_selected_ch: 0,
            recorder_view_mixer: false,
            last_take_dir: None,
            loop_virtual_soundcheck: true,
            show_cue_name: String::new(),
            show_scene_num: 14,
            broadcast_tcp_input: String::new(),
            broadcast_vod_dir: base_rec.join("vod-archives").to_string_lossy().into_owned(),
            broadcast_backup_vod_dir: String::new(),
            broadcast_key_note: None,
            broadcast_status_note: None,
            broadcast_error: None,
            cal_status_note: None,
            cal_manual_notch_hz: 1000.0,
        }
    }
}

pub(crate) const BG: Color32 = Color32::from_rgb(0x0F, 0x10, 0x13);
pub(crate) const PANEL: Color32 = Color32::from_rgb(0x15, 0x17, 0x1B);
pub(crate) const PANEL_RAISE: Color32 = Color32::from_rgb(0x1E, 0x21, 0x27);
pub(crate) const DIVIDER: Color32 = Color32::from_rgb(0x28, 0x2C, 0x34);
pub(crate) const TEXT: Color32 = Color32::from_rgb(0xE8, 0xE9, 0xEB);
pub(crate) const TEXT_2: Color32 = Color32::from_rgb(0xB9, 0xBD, 0xC4);
pub(crate) const MUTED: Color32 = Color32::from_rgb(0x8A, 0x8F, 0x98);

pub(crate) const ACCENT_BLUE: Color32 = Color32::from_rgb(0x4C, 0x9A, 0xFF);
pub(crate) const AUDIOLINK_CYAN: Color32 = Color32::from_rgb(0x38, 0xBD, 0xF8);
pub(crate) const STEM_PURPLE: Color32 = Color32::from_rgb(0x9B, 0x7B, 0xFF);
pub(crate) const GOLD: Color32 = Color32::from_rgb(0xF5, 0x9E, 0x0B);

pub(crate) const OK_GREEN: Color32 = Color32::from_rgb(0x5C, 0xC9, 0x8A);
pub(crate) const OK_FILL: Color32 = Color32::from_rgb(0x16, 0x25, 0x1C);
pub(crate) const OK_LINE: Color32 = Color32::from_rgb(0x2C, 0x5A, 0x3E);

pub(crate) const WARN_AMBER: Color32 = Color32::from_rgb(0xE3, 0xC0, 0x6A);
pub(crate) const WARN_FILL: Color32 = Color32::from_rgb(0x2A, 0x21, 0x13);
pub(crate) const WARN_LINE: Color32 = Color32::from_rgb(0x5A, 0x45, 0x20);

pub(crate) const DANGER_RED: Color32 = Color32::from_rgb(0xF2, 0x8B, 0x82);
pub(crate) const DANGER_FILL: Color32 = Color32::from_rgb(0x3A, 0x1E, 0x1C);
pub(crate) const DANGER_LINE: Color32 = Color32::from_rgb(0x6A, 0x2E, 0x2A);

pub(crate) const INFO_FILL: Color32 = Color32::from_rgb(0x18, 0x27, 0x3C);
pub(crate) const INFO_LINE: Color32 = Color32::from_rgb(0x2E, 0x52, 0x80);

pub fn install_theme(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = BG;
    visuals.window_fill = PANEL;
    visuals.extreme_bg_color = BG;
    visuals.override_text_color = Some(TEXT);
    visuals.widgets.noninteractive.bg_fill = PANEL;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, DIVIDER);
    ctx.set_visuals(visuals);
}

#[allow(clippy::too_many_arguments)]
pub fn render(
    ui: &mut egui::Ui,
    store: &mut TelemetryStore,
    lighting: &mut LightingEngine,
    foh: &mut FohWorker,
    recorder: &mut ShowRecorderEngine,
    show_ctrl: &mut ShowControlEngine,
    broadcast: &mut BroadcastWorker,
    audio: &mut ConsoleAudioEngine,
    calibration: &mut FohCalibrationEngine,
    ui_state: &mut ConsoleUiState,
) {
    let snap = store.snapshot.clone().unwrap_or_default();
    let api_snap = snap.to_api_snapshot();
    let ext_snap = snap.to_extended_api_snapshot();
    let strips = snap.visible_strips(ui_state.show_8_decks);
    let dim_offline = store.status == HealthStatus::Offline && store.snapshot.is_none();

    egui::Frame::new()
        .fill(BG)
        .inner_margin(egui::Margin::same(10))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);

            // 1. Top status & workspace tab bar
            draw_top_bar(ui, store, &snap, show_ctrl, recorder, ui_state);

            if let Some(ref pc_note) = ui_state.perfcapture_status {
                egui::Frame::new()
                    .fill(OK_FILL)
                    .stroke(Stroke::new(1.0, OK_LINE))
                    .corner_radius(4.0)
                    .inner_margin(egui::Margin::symmetric(10, 4))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(RichText::new(pc_note).size(11.5).color(OK_GREEN));
                    });
            }

            // 2. Corrupt JSON warning banner (if any)
            if let Some(ref warn) = store.parse_warning {
                egui::Frame::new()
                    .fill(WARN_FILL)
                    .stroke(Stroke::new(1.0, WARN_LINE))
                    .corner_radius(4.0)
                    .inner_margin(egui::Margin::symmetric(10, 6))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(RichText::new(warn).size(12.0).color(WARN_AMBER));
                    });
            }

            // 2b. Audio device / live I/O fault banner (if any)
            if let Some(ref audio_err) = audio.status().last_error {
                egui::Frame::new()
                    .fill(DANGER_FILL)
                    .stroke(Stroke::new(1.0, DANGER_LINE))
                    .corner_radius(4.0)
                    .inner_margin(egui::Margin::symmetric(10, 6))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(
                            RichText::new(format!("AUDIO I/O FAULT: {audio_err}"))
                                .size(11.5)
                                .strong()
                                .color(DANGER_RED),
                        );
                    });
            }

            match ui_state.active_tab {
                WorkspaceTab::FohMonitor => {
                    let full = ui.available_rect_before_wrap();
                    let gap = 8.0;
                    let top_h = if strips.len() > 4 {
                        ((full.height() - gap) * 0.63).clamp(420.0, 480.0)
                    } else {
                        ((full.height() - gap) * 0.56).clamp(290.0, 440.0)
                    };
                    let main_w = 240.0;
                    let decks_w = (full.width() - main_w - gap).max(400.0);

                    let decks_rect = Rect::from_min_size(full.min, Vec2::new(decks_w, top_h));
                    let main_rect = Rect::from_min_size(
                        Pos2::new(decks_rect.right() + gap, full.top()),
                        Vec2::new(main_w, top_h),
                    );

                    // 3. Dynamic Decks (4-deck A..D or 8-deck A..H & AudioLink) + Main Channel strip
                    ui.scope_builder(egui::UiBuilder::new().max_rect(decks_rect), |ui| {
                        if strips.len() <= 4 {
                            ui.columns(4, |cols| {
                                for idx in 0..4 {
                                    draw_deck_strip(&mut cols[idx], &strips[idx], top_h, false, dim_offline);
                                }
                            });
                        } else {
                            let row_h = ((top_h - 6.0) * 0.5).clamp(185.0, 224.0);
                            egui::ScrollArea::vertical()
                                .id_salt("console-strips-scroll")
                                .show(ui, |ui| {
                                    for chunk in strips.chunks(4) {
                                        ui.columns(4, |cols| {
                                            for (i, deck) in chunk.iter().enumerate() {
                                                draw_deck_strip(&mut cols[i], deck, row_h, true, dim_offline);
                                            }
                                        });
                                        ui.add_space(4.0);
                                    }
                                });
                        }
                    });

                    ui.scope_builder(egui::UiBuilder::new().max_rect(main_rect), |ui| {
                        draw_main_strip(ui, &snap, &ext_snap, top_h, dim_offline);
                    });

                    // 4. Health & Overload + Flight Dumps / Show Sync / FOH I/O panel
                    let bottom_top = decks_rect.bottom() + gap;
                    let bottom_h = (full.bottom() - bottom_top).max(180.0);
                    let health_w = ((full.width() - gap) * 0.52).max(320.0);
                    let dumps_w = (full.width() - health_w - gap).max(280.0);

                    let health_rect = Rect::from_min_size(
                        Pos2::new(full.left(), bottom_top),
                        Vec2::new(health_w, bottom_h),
                    );
                    let dumps_rect = Rect::from_min_size(
                        Pos2::new(health_rect.right() + gap, bottom_top),
                        Vec2::new(dumps_w, bottom_h),
                    );

                    ui.scope_builder(egui::UiBuilder::new().max_rect(health_rect), |ui| {
                        draw_health_panel(ui, &snap, &api_snap, bottom_h);
                    });

                    ui.scope_builder(egui::UiBuilder::new().max_rect(dumps_rect), |ui| {
                        draw_right_bottom_panel(
                            ui, store, lighting, foh, show_ctrl, ui_state, &snap, bottom_h,
                        );
                    });

                    ui.allocate_rect(full, egui::Sense::hover());
                }
                WorkspaceTab::ShowControl => {
                    ui_workspaces::render_show_control(ui, show_ctrl, lighting, ui_state);
                }
                WorkspaceTab::ShowRecorder => {
                    ui_workspaces::render_show_recorder(ui, recorder, audio, ui_state, &snap);
                }
                WorkspaceTab::TimecodeAndBridges => {
                    ui_workspaces::render_timecode_and_bridges(
                        ui, show_ctrl, recorder, broadcast, audio, ui_state,
                    );
                }
                WorkspaceTab::FohCalibration => {
                    ui_workspaces::render_foh_calibration(
                        ui,
                        calibration,
                        recorder,
                        audio,
                        show_ctrl,
                        store,
                        ui_state,
                    );
                }
            }
        });
}

fn draw_top_bar(
    ui: &mut egui::Ui,
    store: &TelemetryStore,
    snap: &TelemetrySnapshot,
    show_ctrl: &ShowControlEngine,
    recorder: &ShowRecorderEngine,
    ui_state: &mut ConsoleUiState,
) {
    egui::Frame::new()
        .fill(PANEL)
        .stroke(Stroke::new(1.0, DIVIDER))
        .corner_radius(4.0)
        .inner_margin(egui::Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new("Combine : Console").size(15.5).strong().color(TEXT));
                ui.add_space(4.0);

                for &tab in WorkspaceTab::ALL {
                    let active = ui_state.active_tab == tab;
                    let btn = egui::Button::new(
                        RichText::new(tab.label())
                            .size(11.5)
                            .strong()
                            .color(if active { TEXT } else { MUTED }),
                    )
                    .fill(if active { INFO_FILL } else { PANEL_RAISE })
                    .stroke(Stroke::new(1.0, if active { ACCENT_BLUE } else { DIVIDER }))
                    .corner_radius(3.0);
                    if ui.add(btn).clicked() {
                        ui_state.active_tab = tab;
                    }
                }

                ui.separator();

                let (st_fill, st_line, st_ink) = match store.status {
                    HealthStatus::Live => (OK_FILL, OK_LINE, OK_GREEN),
                    HealthStatus::Stale => (WARN_FILL, WARN_LINE, WARN_AMBER),
                    HealthStatus::Offline => (DANGER_FILL, DANGER_LINE, DANGER_RED),
                    HealthStatus::Demo => (INFO_FILL, INFO_LINE, ACCENT_BLUE),
                };
                let st_text = match store.status {
                    HealthStatus::Live | HealthStatus::Stale => {
                        format!("{} · {} ms", store.status.label(), store.age_ms)
                    }
                    _ => store.status.label().to_string(),
                };
                pill(ui, &st_text, st_fill, st_line, st_ink);

                kv_badge(
                    ui,
                    "MASTER",
                    &if snap.master_bpm > 0.0 {
                        format!("{:.2} BPM", snap.master_bpm)
                    } else {
                        "— BPM".to_string()
                    },
                    TEXT,
                );
                kv_badge(
                    ui,
                    "TC",
                    &show_ctrl.current_timecode().to_string(),
                    AUDIOLINK_CYAN,
                );

                let deck_lbl = if ui_state.show_8_decks {
                    "Decks A-H (8)"
                } else {
                    "Decks A-D (4)"
                };
                let deck_btn = egui::Button::new(
                    RichText::new(deck_lbl)
                        .size(10.5)
                        .strong()
                        .color(if ui_state.show_8_decks { AUDIOLINK_CYAN } else { MUTED }),
                )
                .fill(if ui_state.show_8_decks { INFO_FILL } else { PANEL_RAISE })
                .stroke(Stroke::new(
                    1.0,
                    if ui_state.show_8_decks { AUDIOLINK_CYAN } else { DIVIDER },
                ))
                .corner_radius(3.0);
                if ui.add(deck_btn).clicked() {
                    ui_state.show_8_decks = !ui_state.show_8_decks;
                }

                let ws_state = snap.ws_door.to_api_state();
                let ws_lbl = if ws_state.listening {
                    format!("Guest QR: {} live", ws_state.connected_clients)
                } else {
                    "Guest QR: Off".to_string()
                };
                let ws_btn = egui::Button::new(
                    RichText::new(ws_lbl)
                        .size(10.5)
                        .strong()
                        .color(if ws_state.listening { OK_GREEN } else { MUTED }),
                )
                .fill(if ws_state.listening { OK_FILL } else { PANEL_RAISE })
                .stroke(Stroke::new(
                    1.0,
                    if ws_state.listening { OK_LINE } else { DIVIDER },
                ))
                .corner_radius(3.0);
                if ui.add(ws_btn).clicked() {
                    ui_state.active_tab = WorkspaceTab::FohMonitor;
                    ui_state.bottom_tab = 4;
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let rec_st = recorder.status();
                    let is_recording = if store.demo {
                        rec_st.recording
                    } else {
                        rec_st.recording || snap.recording
                    };
                    let rec_secs = if store.demo && rec_st.recording {
                        snap.recording_secs
                    } else if rec_st.recording {
                        rec_st.frames_recorded / rec_st.record_sample_rate.max(1) as u64
                    } else {
                        snap.recording_secs
                    };
                    if is_recording {
                        pill(
                            ui,
                            &format!("● REC {}", format_hms(rec_secs)),
                            DANGER_FILL,
                            DANGER_LINE,
                            DANGER_RED,
                        );
                    } else {
                        pill(ui, "REC OFF", PANEL_RAISE, DIVIDER, MUTED);
                    }
                    if snap.gig_mode {
                        pill(ui, "GIG MODE", WARN_FILL, WARN_LINE, GOLD);
                    } else {
                        pill(ui, "GIG OFF", PANEL_RAISE, DIVIDER, MUTED);
                    }
                    ui.separator();
                    let export_btn = egui::Button::new(
                        RichText::new("Export PerfCapture").size(11.0).strong().color(TEXT),
                    )
                    .fill(PANEL_RAISE)
                    .stroke(Stroke::new(1.0, DIVIDER))
                    .corner_radius(3.0);
                    if ui.add(export_btn).clicked() {
                        export_perfcapture_action(ui_state, snap, show_ctrl);
                    }
                    if ui_state.foh_control_enabled && !snap.gig_mode {
                        pill(ui, "FOH CONTROL", WARN_FILL, WARN_LINE, GOLD);
                    }
                });
            });
        });
}

fn draw_deck_strip(
    ui: &mut egui::Ui,
    deck: &DeckTelemetry,
    height: f32,
    compact: bool,
    dim: bool,
) {
    let header_col = match deck.deck_type.to_ascii_lowercase().as_str() {
        "stems" => STEM_PURPLE,
        "audiolink" => AUDIOLINK_CYAN,
        "synth" => OK_GREEN,
        "remix" | "live" => GOLD,
        _ => ACCENT_BLUE,
    };
    let alpha = if dim { 0.45 } else { 1.0 };
    let margin = if compact { 5 } else { 8 };

    egui::Frame::new()
        .fill(PANEL)
        .stroke(Stroke::new(1.0, DIVIDER))
        .corner_radius(4.0)
        .inner_margin(egui::Margin::same(margin))
        .show(ui, |ui| {
            if compact {
                ui.spacing_mut().item_spacing.y = 1.0;
            }
            ui.set_min_height((height - if compact { 6.0 } else { 18.0 }).max(175.0));
            ui.set_width(ui.available_width());

            // Deck header bar
            let hdr_h = if compact { 19.0 } else { 26.0 };
            let (hdr_rect, _) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), hdr_h), egui::Sense::hover());
            ui.painter().rect_filled(
                hdr_rect,
                3.0,
                header_col.gamma_multiply(0.18 * alpha),
            );
            ui.painter().rect_stroke(
                hdr_rect,
                3.0,
                Stroke::new(1.0, header_col.gamma_multiply(0.55 * alpha)),
                StrokeKind::Inside,
            );
            ui.painter().text(
                Pos2::new(hdr_rect.left() + 8.0, hdr_rect.center().y),
                egui::Align2::LEFT_CENTER,
                format!("DECK {}", deck.id),
                FontId::proportional(12.5),
                GOLD.gamma_multiply(alpha),
            );
            ui.painter().text(
                hdr_rect.center(),
                egui::Align2::CENTER_CENTER,
                deck.deck_type.to_uppercase(),
                FontId::proportional(10.5),
                header_col.gamma_multiply(alpha),
            );
            ui.painter().text(
                Pos2::new(hdr_rect.right() - 8.0, hdr_rect.center().y),
                egui::Align2::RIGHT_CENTER,
                &deck.route,
                FontId::proportional(10.5),
                TEXT_2.gamma_multiply(alpha),
            );

            ui.add_space(if compact { 2.0 } else { 6.0 });

            // Title (single-line ellipsized)
            let (artist, track_title) = deck.parsed_artist_title();
            let title_text = if track_title.is_empty() {
                "No track loaded".to_string()
            } else if artist.is_empty() {
                track_title
            } else {
                format!("{artist} - {track_title}")
            };
            let title_col = if deck.title.trim().is_empty() {
                MUTED
            } else {
                TEXT
            }
            .gamma_multiply(alpha);
            let mut job = egui::text::LayoutJob::simple_singleline(
                title_text,
                FontId::proportional(12.0),
                title_col,
            );
            job.wrap.max_width = ui.available_width();
            job.wrap.max_rows = 1;
            job.wrap.overflow_character = Some('\u{2026}');
            ui.label(job);

            ui.add_space(if compact { 1.0 } else { 4.0 });

            // Play status + BPM
            ui.horizontal(|ui| {
                if deck.playing {
                    pill(ui, "PLAY", OK_FILL, OK_LINE, OK_GREEN);
                } else {
                    pill(ui, "STOP", PANEL_RAISE, DIVIDER, MUTED);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let bpm_str = if deck.bpm > 0.0 {
                        format!("{:.2} BPM", deck.bpm)
                    } else {
                        "— BPM".to_string()
                    };
                    ui.label(
                        RichText::new(bpm_str)
                            .monospace()
                            .size(12.5)
                            .color(TEXT.gamma_multiply(alpha)),
                    );
                });
            });

            ui.add_space(if compact { 1.0 } else { 4.0 });

            // Read-only status badges: CUE, KEY LOCK, SYNC, STEMS
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                state_chip(ui, "CUE", deck.cue_active, GOLD);
                state_chip(ui, "KEY", deck.key_lock, ACCENT_BLUE);
                state_chip(ui, "SYNC", deck.sync, OK_GREEN);
                state_chip(ui, "STEMS", deck.stems_on, STEM_PURPLE);
            });

            if !compact {
                ui.add_space(4.0);
            }

            // Read-only EQ, Filter, Fader, and Peak Meter
            draw_bipolar_bar(ui, "EQ HI", deck.eq_hi, ACCENT_BLUE);
            draw_bipolar_bar(ui, "EQ MID", deck.eq_mid, ACCENT_BLUE);
            draw_bipolar_bar(ui, "EQ LO", deck.eq_lo, ACCENT_BLUE);
            draw_bipolar_bar(ui, "FILTER", deck.filter, WARN_AMBER);
            draw_level_bar(ui, "FADER", deck.fader, TEXT_2);
            if !compact {
                ui.add_space(4.0);
            }
            draw_peak_meter_horiz(ui, "PEAK", deck.level_peak);
        });
}

fn draw_main_strip(
    ui: &mut egui::Ui,
    snap: &TelemetrySnapshot,
    ext_snap: &ExtendedConsoleSnapshot,
    height: f32,
    dim: bool,
) {
    let api_snap = &ext_snap.base;
    let alpha = if dim { 0.45 } else { 1.0 };
    egui::Frame::new()
        .fill(PANEL)
        .stroke(Stroke::new(1.0, DIVIDER))
        .corner_radius(4.0)
        .inner_margin(egui::Margin::same(10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_min_height((height - 22.0).max(220.0));

            ui.horizontal(|ui| {
                ui.label(RichText::new("MAIN").size(13.0).strong().color(TEXT));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    pill(ui, &snap.mixing_mode.to_uppercase(), PANEL_RAISE, DIVIDER, TEXT_2);
                });
            });
            ui.add_space(10.0);

            ui.horizontal(|ui| {
                let meter_h = (height - 84.0).clamp(140.0, 290.0);
                let (m_rect, _) =
                    ui.allocate_exact_size(Vec2::new(34.0, meter_h), egui::Sense::hover());
                draw_vertical_meter(ui.painter(), m_rect, snap.master_level * alpha);

                ui.add_space(10.0);
                ui.vertical(|ui| {
                    ui.label(RichText::new("MASTER PEAK").size(10.5).color(MUTED));
                    ui.label(
                        RichText::new(format_dbfs(snap.master_level))
                            .monospace()
                            .size(17.0)
                            .color(TEXT),
                    );
                    ui.add_space(12.0);
                    ui.label(RichText::new("LIMITER GR").size(10.5).color(MUTED));
                    let gr_col = if snap.limiter_gr_db < -3.0 {
                        WARN_AMBER
                    } else {
                        TEXT_2
                    };
                    ui.label(
                        RichText::new(format!("{:.1} dB", snap.limiter_gr_db))
                            .monospace()
                            .size(15.0)
                            .color(gr_col),
                    );
                    let gr_frac = ((-snap.limiter_gr_db).clamp(0.0, 12.0)) / 12.0;
                    draw_bar_with_text(
                        ui,
                        "GR",
                        gr_frac,
                        WARN_AMBER,
                        &format!("{:.1} dB", snap.limiter_gr_db),
                    );
                    ui.add_space(10.0);
                    ui.label(RichText::new("LOUDNESS").size(10.5).color(MUTED));
                    let lufs_txt = match snap.lufs {
                        Some(v) => format!("{v:.1} LUFS"),
                        None => "— LUFS".to_string(),
                    };
                    let lufs_col = if snap.lufs.is_some_and(|v| v > -6.0) {
                        WARN_AMBER
                    } else {
                        TEXT
                    };
                    ui.label(
                        RichText::new(lufs_txt)
                            .monospace()
                            .size(14.0)
                            .color(lufs_col),
                    );
                    ui.add_space(10.0);
                    ui.label(RichText::new("ACCESS").size(10.5).color(MUTED));
                    let scope_label = match CONSOLE_SCOPE {
                        combine_api::console::Scope::Observe => "Monitor (Read-Only)",
                        _ => "Control",
                    };
                    ui.label(
                        RichText::new(scope_label)
                            .size(11.5)
                            .color(ACCENT_BLUE),
                    );
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(if api_snap.gig_mode {
                            "Gig lock active"
                        } else {
                            "Standard mode"
                        })
                        .size(11.0)
                        .color(MUTED),
                    );
                    ui.add_space(4.0);
                    let playing_decks = snap
                        .decks
                        .iter()
                        .take(ext_snap.active_decks as usize)
                        .filter(|d| d.playing)
                        .count();
                    ui.label(
                        RichText::new(format!(
                            "Decks: {playing_decks}/{} playing · Link {}p",
                            ext_snap.active_decks, ext_snap.link_peers
                        ))
                        .size(10.5)
                        .color(AUDIOLINK_CYAN),
                    );
                });
            });
        });
}

fn draw_health_panel(
    ui: &mut egui::Ui,
    snap: &TelemetrySnapshot,
    api_snap: &combine_api::console::ConsoleSnapshot,
    height: f32,
) {
    egui::Frame::new()
        .fill(PANEL)
        .stroke(Stroke::new(1.0, DIVIDER))
        .corner_radius(4.0)
        .inner_margin(egui::Margin::same(10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_min_height((height - 22.0).max(160.0));

            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("HEALTH & OVERLOAD")
                        .size(12.0)
                        .strong()
                        .color(TEXT),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if api_snap.overload.overloaded {
                        pill(ui, "OVERLOADED", DANGER_FILL, DANGER_LINE, DANGER_RED);
                    } else if api_snap.overload.overload_count > 0
                        || snap.xruns > 0
                        || snap.late_callbacks > 0
                    {
                        pill(ui, "DEGRADED / OVERLOAD", WARN_FILL, WARN_LINE, WARN_AMBER);
                    } else {
                        pill(ui, "ENGINE OK", OK_FILL, OK_LINE, OK_GREEN);
                    }
                });
            });
            ui.add_space(6.0);

            // Busy ratio bar with 50% budget threshold line
            let busy = api_snap.overload.busy_ratio.clamp(0.0, 1.5);
            let busy_col = if busy >= 0.90 {
                DANGER_RED
            } else if busy >= 0.50 {
                WARN_AMBER
            } else {
                OK_GREEN
            };
            ui.horizontal(|ui| {
                ui.label(RichText::new("Audio callback busy").size(11.5).color(TEXT_2));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!("{:.1}%", busy * 100.0))
                            .monospace()
                            .size(12.5)
                            .color(busy_col),
                    );
                });
            });
            let (bar, _) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), 12.0), egui::Sense::hover());
            ui.painter().rect_filled(bar, 3.0, PANEL_RAISE);
            let fill_w = bar.width() * busy.clamp(0.0, 1.0);
            if fill_w > 0.0 {
                ui.painter().rect_filled(
                    Rect::from_min_size(bar.min, Vec2::new(fill_w, bar.height())),
                    3.0,
                    busy_col,
                );
            }
            let budget_x = bar.left() + bar.width() * 0.5;
            ui.painter().vline(
                budget_x,
                bar.y_range(),
                Stroke::new(1.5, TEXT_2.gamma_multiply(0.7)),
            );

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 14.0;
                kv_badge(
                    ui,
                    "OVERLOADS",
                    &api_snap.overload.overload_count.to_string(),
                    if api_snap.overload.overload_count > 0 {
                        WARN_AMBER
                    } else {
                        TEXT
                    },
                );
                kv_badge(
                    ui,
                    "XRUNS",
                    &snap.xruns.to_string(),
                    if snap.xruns > 0 { DANGER_RED } else { TEXT },
                );
                kv_badge(
                    ui,
                    "LATE",
                    &snap.late_callbacks.to_string(),
                    if snap.late_callbacks > 0 {
                        WARN_AMBER
                    } else {
                        TEXT
                    },
                );
                kv_badge(
                    ui,
                    "SR",
                    &format!("{:.1} kHz", snap.sample_rate as f32 / 1000.0),
                    MUTED,
                );
            });

            ui.add_space(6.0);
            ui.label(
                RichText::new("60s Busy Ratio History (50% budget line)")
                    .size(11.0)
                    .color(MUTED),
            );
            let chart_h = (ui.available_height() - 4.0).max(70.0);
            let (chart_rect, _) = ui.allocate_exact_size(
                Vec2::new(ui.available_width(), chart_h),
                egui::Sense::hover(),
            );
            draw_busy_sparkline(ui.painter(), chart_rect, &snap.busy_history);
        });
}

#[allow(clippy::too_many_arguments)]
fn draw_right_bottom_panel(
    ui: &mut egui::Ui,
    store: &mut TelemetryStore,
    lighting: &mut LightingEngine,
    foh: &mut FohWorker,
    show_ctrl: &ShowControlEngine,
    ui_state: &mut ConsoleUiState,
    snap: &TelemetrySnapshot,
    height: f32,
) {
    egui::Frame::new()
        .fill(PANEL)
        .stroke(Stroke::new(1.0, DIVIDER))
        .corner_radius(4.0)
        .inner_margin(egui::Margin::same(10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_min_height((height - 22.0).max(160.0));

            ui.horizontal(|ui| {
                let tabs = [
                    (0u8, format!("FLIGHT DUMPS · {}", store.dumps.len())),
                    (1u8, "SHOW SYNC".to_string()),
                    (2u8, "FOH I/O".to_string()),
                    (3u8, "FOH CONTROL".to_string()),
                    (4u8, format!("GUEST QR · {}", snap.guest_requests.len())),
                ];
                for (id, label) in tabs {
                    let active = ui_state.bottom_tab == id;
                    let b = egui::Button::new(
                        RichText::new(label)
                            .size(11.0)
                            .strong()
                            .color(if active { TEXT } else { MUTED }),
                    )
                    .fill(if active { PANEL_RAISE } else { Color32::TRANSPARENT })
                    .stroke(Stroke::new(1.0, if active { ACCENT_BLUE } else { DIVIDER }))
                    .corner_radius(3.0);
                    if ui.add(b).clicked() {
                        ui_state.bottom_tab = id;
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let scope_txt = if ui_state.foh_control_enabled && !snap.gig_mode {
                        "FOH Control Active"
                    } else {
                        "Monitor (Read-Only)"
                    };
                    ui.label(RichText::new(scope_txt).size(11.0).color(MUTED));
                });
            });
            ui.add_space(6.0);

            match ui_state.bottom_tab {
                0 => {
                    if store.dumps.is_empty() {
                        ui.label(
                            RichText::new("No overload flight dumps in flight-dumps/")
                                .size(12.0)
                                .color(MUTED),
                        );
                        return;
                    }

                    let list_h = (ui.available_height() * 0.40).clamp(58.0, 115.0);
                    egui::ScrollArea::vertical()
                        .id_salt("flight-dumps-list")
                        .max_height(list_h)
                        .show(ui, |ui| {
                            for (idx, d) in store.dumps.iter().enumerate() {
                                let selected = store.selected_dump == Some(idx);
                                let row_txt = format!(
                                    "{} · {} · {:.0}% busy · {} xruns · {} B",
                                    d.file_name,
                                    d.trigger,
                                    d.busy_ratio * 100.0,
                                    d.xruns,
                                    d.size_bytes
                                );
                                if ui
                                    .selectable_label(
                                        selected,
                                        RichText::new(row_txt)
                                            .monospace()
                                            .size(11.0)
                                            .color(if selected { TEXT } else { TEXT_2 }),
                                    )
                                    .clicked()
                                {
                                    store.selected_dump = Some(idx);
                                }
                            }
                        });

                    ui.add_space(6.0);
                    if let Some(d) = store.selected_dump.and_then(|i| store.dumps.get(i)) {
                        draw_dump_inspector(ui, d);
                    }
                }
                1 => {
                    ui.label(
                        RichText::new("Non-RT Show Sync fan-out (OSC, MIDI Clock, Art-Net, sACN E1.31 — zero sockets when disabled)")
                            .size(11.5)
                            .color(MUTED),
                    );
                    ui.add_space(4.0);
                    ui.checkbox(
                        &mut lighting.config.enabled,
                        RichText::new("Enable Show Sync fan-out").size(12.0).color(TEXT),
                    );
                    ui.add_enabled_ui(lighting.config.enabled, |ui| {
                        ui.horizontal(|ui| {
                            ui.checkbox(&mut lighting.config.osc_enabled, "OSC");
                            ui.add(
                                egui::TextEdit::singleline(&mut lighting.config.osc_target)
                                    .desired_width(140.0),
                            );
                            ui.checkbox(&mut lighting.config.midi_clock_enabled, "MIDI Clock (24 PPQN)");
                        });
                        ui.horizontal(|ui| {
                            ui.checkbox(&mut lighting.config.artnet_enabled, "Art-Net DMX");
                            ui.add(
                                egui::TextEdit::singleline(&mut lighting.config.artnet_target)
                                    .desired_width(140.0),
                            );
                            ui.label(RichText::new("Univ").size(11.0).color(MUTED));
                            let mut univ = lighting.config.artnet_universe as i32;
                            if ui
                                .add(egui::DragValue::new(&mut univ).range(0..=15))
                                .changed()
                            {
                                lighting.config.artnet_universe = univ.max(0) as u16;
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.checkbox(&mut lighting.config.sacn_enabled, "sACN E1.31");
                            ui.add(
                                egui::TextEdit::singleline(&mut lighting.config.sacn_target)
                                    .desired_width(140.0),
                            );
                            ui.label(RichText::new("Univ").size(11.0).color(MUTED));
                            let mut su = lighting.config.sacn_universe as i32;
                            if ui.add(egui::DragValue::new(&mut su).range(1..=63999)).changed() {
                                lighting.config.sacn_universe = su.clamp(1, 63999) as u16;
                            }
                            ui.label(RichText::new("Pri").size(11.0).color(MUTED));
                            let mut pri = lighting.config.sacn_priority as i32;
                            if ui.add(egui::DragValue::new(&mut pri).range(0..=200)).changed() {
                                lighting.config.sacn_priority = pri.clamp(0, 200) as u8;
                            }
                        });
                    });
                    ui.add_space(4.0);
                    if lighting.config.enabled && lighting.config.midi_clock_enabled {
                        if lighting.stats.midi_port_open {
                            ui.label(
                                RichText::new(format!(
                                    "MIDI Out: {} (24 PPQN active)",
                                    lighting
                                        .stats
                                        .midi_port_name
                                        .as_deref()
                                        .unwrap_or("WinMM MIDI")
                                ))
                                .size(10.5)
                                .color(OK_GREEN),
                            );
                        } else {
                            ui.label(
                                RichText::new(
                                    "No MIDI output port connected — virtual clock preview only",
                                )
                                .size(10.5)
                                .color(WARN_AMBER),
                            );
                        }
                    }
                    let midi_status_str = if !lighting.config.enabled || !lighting.config.midi_clock_enabled {
                        "MIDI: Off".to_string()
                    } else if lighting.stats.midi_port_open {
                        format!("MIDI ticks: {}", lighting.stats.midi_ticks_emitted)
                    } else {
                        "MIDI: Preview only (no port)".to_string()
                    };
                    ui.label(
                        RichText::new(format!(
                            "OSC: {} · Art-Net: {} · sACN: {} · {}",
                            lighting.stats.osc_packets_sent,
                            lighting.stats.artnet_packets_sent,
                            lighting.stats.sacn_packets_sent,
                            midi_status_str
                        ))
                        .monospace()
                        .size(10.5)
                        .color(TEXT_2),
                    );
                    let d = lighting.stats.last_dmx_preview;
                    ui.label(
                        RichText::new(format!(
                            "DMX Ch1 Mst:{} · Ch5 Beat:{} · Ch6 Stems:{} · Ch7 Sc:{} · Ch8-9 TC:{:02}:{:02}",
                            d[0], d[4], d[5], d[6], d[7], d[8]
                        ))
                        .monospace()
                        .size(10.5)
                        .color(AUDIOLINK_CYAN),
                    );
                    if let Some(ref err) = lighting.stats.last_error {
                        ui.label(RichText::new(err).size(11.0).color(DANGER_RED));
                    }
                }
                2 => {
                    let st = foh.status();
                    ui.label(
                        RichText::new("24-bit WAV + .cue recorder & broadcast offload (off DECKS audio thread)")
                            .size(11.5)
                            .color(MUTED),
                    );
                    ui.add_space(4.0);
                    ui.checkbox(
                        &mut ui_state.foh_use_pcm_pipe,
                        RichText::new(format!(
                            "Consume live PCM tap pipe ({})",
                            foh_io::pcm_tap_pipe_name()
                        ))
                        .size(11.5)
                        .color(TEXT_2),
                    );
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Broadcast TCP").size(11.5).color(TEXT_2));
                        ui.add(
                            egui::TextEdit::singleline(&mut ui_state.foh_broadcast_target)
                                .desired_width(155.0),
                        );
                        if st.active {
                            if ui.button("Stop FOH I/O").clicked() {
                                foh.stop();
                                ui_state.foh_note = Some("FOH 24-bit WAV + .cue saved".into());
                            }
                        } else if ui.button("Start 24-bit WAV + .cue").clicked() {
                            let addr: Option<SocketAddr> =
                                ui_state.foh_broadcast_target.trim().parse().ok();
                            let wav = foh_io::generate_wav_path();
                            let pipe_name = ui_state
                                .foh_use_pcm_pipe
                                .then(foh_io::pcm_tap_pipe_name);
                            match foh.start(FohJobConfig {
                                wav_path: Some(wav.clone()),
                                cue_path: None,
                                broadcast_addr: addr,
                                pipe_name,
                                sample_rate: snap.sample_rate.max(44_100),
                            }) {
                                Ok(()) => {
                                    ui_state.foh_note =
                                        Some(format!("Recording 24-bit WAV: {}", wav.display()));
                                }
                                Err(e) => {
                                    ui_state.foh_note = Some(e);
                                }
                            }
                        }
                    });
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(format!(
                            "State: {} · Pipe: {} · Frames: {} · Bytes: {} · Peak L/R: {} / {}",
                            if st.active { "ACTIVE" } else { "IDLE" },
                            if st.pipe_connected { "CONNECTED" } else { "WAITING" },
                            st.frames_captured,
                            st.bytes_written,
                            format_dbfs(st.peak_l),
                            format_dbfs(st.peak_r)
                        ))
                        .monospace()
                        .size(10.5)
                        .color(if st.active { OK_GREEN } else { TEXT_2 }),
                    );
                    if let Some(ref note) = ui_state.foh_note {
                        ui.label(RichText::new(note).size(11.0).color(MUTED));
                    }
                    if let Some(ref err) = st.last_error {
                        ui.label(RichText::new(err).size(11.0).color(DANGER_RED));
                    }
                }
                3 => {
                    // Tab 3: Interactive FOH Desk (`Scope::Control`, disabled in Gig Mode)
                    if snap.gig_mode && ui_state.foh_control_enabled {
                        ui_state.foh_control_enabled = false;
                    }
                    ui.horizontal(|ui| {
                        ui.add_enabled_ui(!snap.gig_mode, |ui| {
                            ui.checkbox(
                                &mut ui_state.foh_control_enabled,
                                RichText::new("Enable FOH Control")
                                    .size(12.0)
                                    .color(TEXT),
                            );
                        });
                        if snap.gig_mode {
                            pill(ui, "BLOCKED IN GIG MODE", DANGER_FILL, DANGER_LINE, DANGER_RED);
                        } else if store.pipe.is_connected() {
                            pill(ui, "PIPE CONNECTED", OK_FILL, OK_LINE, OK_GREEN);
                        } else {
                            pill(ui, "PIPE WAITING", PANEL_RAISE, DIVIDER, MUTED);
                        }
                    });
                    ui.add_space(4.0);
                    let active = ui_state.foh_control_enabled && !snap.gig_mode;
                    ui.add_enabled_ui(active, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("EQ Hi").size(11.0).color(TEXT_2));
                            ui.add(egui::Slider::new(&mut ui_state.master_ctrl.eq_hi, 0.0..=2.0).fixed_decimals(2));
                            ui.label(RichText::new("Mid").size(11.0).color(TEXT_2));
                            ui.add(egui::Slider::new(&mut ui_state.master_ctrl.eq_mid, 0.0..=2.0).fixed_decimals(2));
                            ui.label(RichText::new("Lo").size(11.0).color(TEXT_2));
                            ui.add(egui::Slider::new(&mut ui_state.master_ctrl.eq_lo, 0.0..=2.0).fixed_decimals(2));
                        });
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Comp").size(11.0).color(TEXT_2));
                            ui.add(
                                egui::Slider::new(&mut ui_state.master_ctrl.comp_thresh_db, -40.0..=0.0)
                                    .fixed_decimals(1)
                                    .suffix(" dB"),
                            );
                            ui.label(RichText::new("Lim").size(11.0).color(TEXT_2));
                            ui.add(
                                egui::Slider::new(&mut ui_state.master_ctrl.limiter_ceiling_db, -24.0..=0.0)
                                    .fixed_decimals(1)
                                    .suffix(" dB"),
                            );
                        });
                        ui.horizontal(|ui| {
                            if ui.button("Apply to Engine").clicked() {
                                match store.pipe.send_master_control(ui_state.master_ctrl, snap.gig_mode) {
                                    Ok(()) => {
                                        ui_state.ctrl_status = Some("Sent MasterControlCmd via pipe door".into());
                                    }
                                    Err(e) => {
                                        ui_state.ctrl_status = Some(e);
                                    }
                                }
                            }
                            if ui.button("Reset Flat").clicked() {
                                ui_state.master_ctrl = MasterControlCmd {
                                    eq_hi: 1.0,
                                    eq_mid: 1.0,
                                    eq_lo: 1.0,
                                    comp_thresh_db: -6.0,
                                    limiter_ceiling_db: -0.3,
                                };
                                let _ = store.pipe.send_master_control(ui_state.master_ctrl, snap.gig_mode);
                            }
                        });
                    });
                    if let Some(ref msg) = ui_state.ctrl_status {
                        ui.label(RichText::new(msg).size(11.0).color(TEXT_2));
                    }
                    if let Some(reply) = store.pipe.last_control_reply() {
                        ui.label(RichText::new(reply).monospace().size(10.5).color(MUTED));
                    }
                }
                _ => {
                    // Tab 4: Guest QR Request Monitor + PerfCapture Export
                    let ws = snap.ws_door.to_api_state();
                    let can_ack = ui_state.foh_control_enabled && !snap.gig_mode;
                    ui.horizontal(|ui| {
                        if ws.listening {
                            pill(
                                ui,
                                &format!("GUEST QR LIVE :{}", ws.port),
                                OK_FILL,
                                OK_LINE,
                                OK_GREEN,
                            );
                        } else {
                            pill(ui, "GUEST QR IDLE", PANEL_RAISE, DIVIDER, MUTED);
                        }
                        kv_badge(ui, "GUESTS", &ws.connected_clients.to_string(), AUDIOLINK_CYAN);
                        kv_badge(ui, "QUEUE", &snap.guest_requests.len().to_string(), TEXT);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("Export Trellis / PerfCapture JSON").clicked() {
                                export_perfcapture_action(ui_state, snap, show_ctrl);
                            }
                        });
                    });
                    ui.add_space(6.0);

                    if snap.guest_requests.is_empty() {
                        ui.label(
                            RichText::new("No active Guest QR requests")
                                .size(11.5)
                                .color(MUTED),
                        );
                    } else {
                        egui::ScrollArea::vertical()
                            .id_salt("ws-guest-requests-scroll")
                            .show(ui, |ui| {
                                for item in &snap.guest_requests {
                                    let api_req = item.to_api_request();
                                    let acked = ui_state.ws_ack_ids.contains(&api_req.request_id);
                                    let (sc_col, sc_txt) = match api_req.scope {
                                        GuestScope::Curate => (STEM_PURPLE, "CURATE"),
                                        GuestScope::Request => (ACCENT_BLUE, "REQUEST"),
                                        GuestScope::Guest => (MUTED, "GUEST"),
                                    };
                                    egui::Frame::new()
                                        .fill(BG)
                                        .stroke(Stroke::new(1.0, DIVIDER))
                                        .corner_radius(3.0)
                                        .inner_margin(egui::Margin::symmetric(8, 5))
                                        .show(ui, |ui| {
                                            ui.set_width(ui.available_width());
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    RichText::new(format!("#{}", api_req.request_id))
                                                        .monospace()
                                                        .size(11.0)
                                                        .color(MUTED),
                                                );
                                                pill(
                                                    ui,
                                                    sc_txt,
                                                    sc_col.gamma_multiply(0.18),
                                                    sc_col.gamma_multiply(0.6),
                                                    sc_col,
                                                );
                                                ui.label(
                                                    RichText::new(&item.track_label)
                                                        .size(11.5)
                                                        .strong()
                                                        .color(TEXT),
                                                );
                                                ui.with_layout(
                                                    egui::Layout::right_to_left(egui::Align::Center),
                                                    |ui| {
                                                        let st_lbl = if acked {
                                                            "Acked"
                                                        } else {
                                                            item.status.as_str()
                                                        };
                                                        let st_col = if acked || st_lbl == "Approved" {
                                                            OK_GREEN
                                                        } else {
                                                            WARN_AMBER
                                                        };
                                                        if !acked {
                                                            let ack_resp = ui.add_enabled(
                                                                can_ack,
                                                                egui::Button::new("Ack").small(),
                                                            );
                                                            let ack_resp = if !can_ack {
                                                                ack_resp.on_disabled_hover_text(
                                                                    if snap.gig_mode {
                                                                        "Read-only in Gig Mode"
                                                                    } else {
                                                                        "Enable FOH Control to acknowledge requests"
                                                                    },
                                                                )
                                                            } else {
                                                                ack_resp
                                                            };
                                                            if ack_resp.clicked() {
                                                                ui_state.ws_ack_ids.push(api_req.request_id);
                                                            }
                                                        }
                                                        ui.label(
                                                            RichText::new(format!(
                                                                "{} · {:.0} BPM · {} · {}",
                                                                item.requester,
                                                                item.bpm,
                                                                item.key_text,
                                                                st_lbl
                                                            ))
                                                            .size(10.5)
                                                            .color(st_col),
                                                        );
                                                    },
                                                );
                                            });
                                        });
                                    ui.add_space(4.0);
                                }
                            });
                    }
                }
            }
        });
}

fn draw_dump_inspector(ui: &mut egui::Ui, d: &FlightDumpSummary) {
    ui.label(
        RichText::new(format!("Inspector: {}", d.file_name))
            .size(11.0)
            .color(MUTED),
    );
    egui::Frame::new()
        .fill(BG)
        .stroke(Stroke::new(1.0, DIVIDER))
        .corner_radius(3.0)
        .inner_margin(egui::Margin::same(6))
        .show(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("flight-dump-json")
                .max_height(ui.available_height().max(60.0))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        RichText::new(&d.raw_pretty)
                            .monospace()
                            .size(10.5)
                            .color(TEXT_2),
                    );
                });
        });
}

fn draw_busy_sparkline(painter: &egui::Painter, rect: Rect, history: &[f32]) {
    painter.rect_filled(rect, 3.0, BG);
    painter.rect_stroke(rect, 3.0, Stroke::new(1.0, DIVIDER), StrokeKind::Inside);

    // 50% budget line
    let y50 = rect.bottom() - rect.height() * 0.5;
    painter.extend(egui::Shape::dashed_line(
        &[Pos2::new(rect.left(), y50), Pos2::new(rect.right(), y50)],
        Stroke::new(1.0, WARN_AMBER.gamma_multiply(0.55)),
        4.0,
        4.0,
    ));

    if history.is_empty() {
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            "Waiting for callback history",
            FontId::proportional(11.0),
            MUTED,
        );
        return;
    }

    let n = history.len().max(2);
    let mut pts = Vec::with_capacity(history.len());
    for (i, &val) in history.iter().enumerate() {
        let x = rect.left() + (i as f32 / (n - 1) as f32) * rect.width();
        let y = rect.bottom() - val.clamp(0.0, 1.0) * rect.height();
        pts.push(Pos2::new(x, y));
    }
    if pts.len() >= 2 {
        painter.add(egui::Shape::line(pts, Stroke::new(1.8, ACCENT_BLUE)));
    } else if let Some(&p) = pts.first() {
        painter.circle_filled(p, 2.5, ACCENT_BLUE);
    }
}

fn draw_vertical_meter(painter: &egui::Painter, rect: Rect, level: f32) {
    painter.rect_filled(rect, 3.0, BG);
    painter.rect_stroke(rect, 3.0, Stroke::new(1.0, DIVIDER), StrokeKind::Inside);
    let segments = 20usize;
    let gap = 2.0;
    let inner = rect.shrink(3.0);
    let seg_h = ((inner.height() - gap * (segments as f32 - 1.0)) / segments as f32).max(2.0);
    let active = (level.clamp(0.0, 1.0) * segments as f32).round() as usize;

    for i in 0..segments {
        let frac = (i + 1) as f32 / segments as f32;
        let col = if frac > 0.85 {
            DANGER_RED
        } else if frac > 0.65 {
            WARN_AMBER
        } else {
            OK_GREEN
        };
        let y_bottom = inner.bottom() - i as f32 * (seg_h + gap);
        let seg_rect = Rect::from_min_max(
            Pos2::new(inner.left(), y_bottom - seg_h),
            Pos2::new(inner.right(), y_bottom),
        );
        let fill = if i < active {
            col
        } else {
            PANEL_RAISE
        };
        painter.rect_filled(seg_rect, 1.5, fill);
    }
}

fn draw_bipolar_bar(ui: &mut egui::Ui, label: &str, value: f32, col: Color32) {
    let v = value.clamp(0.0, 1.0);
    ui.horizontal(|ui| {
        ui.allocate_ui(Vec2::new(46.0, 14.0), |ui| {
            ui.label(RichText::new(label).size(10.0).color(MUTED));
        });
        let w = (ui.available_width() - 36.0).max(40.0);
        let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 8.0), egui::Sense::hover());
        ui.painter().rect_filled(rect, 2.0, PANEL_RAISE);
        let mid = rect.center().x;
        let target = rect.left() + rect.width() * v;
        let (x0, x1) = if target >= mid {
            (mid, target)
        } else {
            (target, mid)
        };
        if (x1 - x0) >= 1.5 {
            ui.painter().rect_filled(
                Rect::from_min_max(Pos2::new(x0, rect.top()), Pos2::new(x1, rect.bottom())),
                2.0,
                col,
            );
        }
        ui.painter()
            .vline(mid, rect.y_range(), Stroke::new(1.0, DIVIDER));
        ui.label(
            RichText::new(format!("{:+.0}", (v - 0.5) * 200.0))
                .monospace()
                .size(10.0)
                .color(TEXT_2),
        );
    });
}

pub(crate) fn linear_to_dbfs(level: f32) -> f32 {
    let clamped = level.max(0.0);
    if clamped <= 1e-4 {
        -80.0
    } else {
        (20.0 * clamped.log10()).clamp(-80.0, 6.0)
    }
}

pub(crate) fn format_dbfs(level: f32) -> String {
    if !level.is_finite() || level <= 1e-4 {
        "-inf dBFS".to_string()
    } else {
        format!("{:.1} dBFS", linear_to_dbfs(level))
    }
}

fn draw_bar_with_text(
    ui: &mut egui::Ui,
    label: &str,
    value: f32,
    col: Color32,
    value_text: &str,
) {
    let v = value.clamp(0.0, 1.0);
    ui.horizontal(|ui| {
        ui.allocate_ui(Vec2::new(36.0, 14.0), |ui| {
            ui.label(RichText::new(label).size(10.0).color(MUTED));
        });
        let w = (ui.available_width() - 56.0).max(36.0);
        let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 8.0), egui::Sense::hover());
        ui.painter().rect_filled(rect, 2.0, PANEL_RAISE);
        if v > 0.0 {
            ui.painter().rect_filled(
                Rect::from_min_size(rect.min, Vec2::new(rect.width() * v, rect.height())),
                2.0,
                col,
            );
        }
        ui.label(
            RichText::new(value_text)
                .monospace()
                .size(10.0)
                .color(TEXT_2),
        );
    });
}

fn draw_level_bar(ui: &mut egui::Ui, label: &str, value: f32, col: Color32) {
    let v = value.clamp(0.0, 1.0);
    draw_bar_with_text(ui, label, v, col, &format!("{:.0}%", v * 100.0));
}

pub(crate) fn draw_peak_meter_horiz(ui: &mut egui::Ui, label: &str, level: f32) {
    let v = level.clamp(0.0, 1.0);
    let dbfs_txt = format_dbfs(v);
    draw_peak_meter_horiz_impl(ui, label, v, &dbfs_txt);
}

pub(crate) fn draw_peak_meter_horiz_dbfs(ui: &mut egui::Ui, label: &str, dbfs: f32) {
    let norm = ((dbfs + 60.0) / 60.0).clamp(0.0, 1.0);
    let txt = if !dbfs.is_finite() || dbfs <= -79.5 {
        "-inf dBFS".to_string()
    } else {
        format!("{dbfs:.1} dBFS")
    };
    draw_peak_meter_horiz_impl(ui, label, norm, &txt);
}

fn draw_peak_meter_horiz_impl(ui: &mut egui::Ui, label: &str, v: f32, readout: &str) {
    ui.horizontal(|ui| {
        ui.allocate_ui(Vec2::new(36.0, 14.0), |ui| {
            ui.label(RichText::new(label).size(10.0).color(MUTED));
        });
        let w = (ui.available_width() - 68.0).max(36.0);
        let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 10.0), egui::Sense::hover());
        ui.painter().rect_filled(rect, 2.0, BG);
        let segs = 14usize;
        let gap = 1.5;
        let sw = ((rect.width() - gap * (segs as f32 - 1.0)) / segs as f32).max(2.0);
        let active = (v * segs as f32).round() as usize;
        for i in 0..segs {
            let frac = (i + 1) as f32 / segs as f32;
            let col = if frac > 0.85 {
                DANGER_RED
            } else if frac > 0.65 {
                WARN_AMBER
            } else {
                OK_GREEN
            };
            let sr = Rect::from_min_size(
                Pos2::new(rect.left() + i as f32 * (sw + gap), rect.top() + 1.0),
                Vec2::new(sw, rect.height() - 2.0),
            );
            ui.painter()
                .rect_filled(sr, 1.0, if i < active { col } else { PANEL_RAISE });
        }
        ui.label(
            RichText::new(readout)
                .monospace()
                .size(10.0)
                .color(TEXT_2),
        );
    });
}

pub(crate) fn export_perfcapture_action(
    ui_state: &mut ConsoleUiState,
    snap: &TelemetrySnapshot,
    show_ctrl: &ShowControlEngine,
) {
    let out = std::env::temp_dir().join("console-perfcapture.json");
    ui_state.perfcapture_status =
        match perf_capture::export_perfcapture_json(&out, snap, show_ctrl) {
            Ok(n) => Some(format!(
                "Exported PerfCapture ({n} events) -> {}",
                out.display()
            )),
            Err(e) => Some(e),
        };
}

pub(crate) fn pill(ui: &mut egui::Ui, text: &str, fill: Color32, line: Color32, ink: Color32) {
    egui::Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0, line))
        .corner_radius(3.0)
        .inner_margin(egui::Margin::symmetric(7, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(10.5).strong().color(ink));
        });
}

fn state_chip(ui: &mut egui::Ui, label: &str, active: bool, active_col: Color32) {
    let (fill, line, ink) = if active {
        (
            active_col.gamma_multiply(0.18),
            active_col.gamma_multiply(0.65),
            active_col,
        )
    } else {
        (PANEL_RAISE, DIVIDER, MUTED)
    };
    egui::Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0, line))
        .corner_radius(3.0)
        .inner_margin(egui::Margin::symmetric(5, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(label).size(9.5).strong().color(ink));
        });
}

pub(crate) fn kv_badge(ui: &mut egui::Ui, key: &str, val: &str, val_col: Color32) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        ui.label(RichText::new(key).size(10.0).color(MUTED));
        ui.label(RichText::new(val).monospace().size(11.5).color(val_col));
    });
}

fn format_hms(secs: u64) -> String {
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    format!("{h:02}:{m:02}:{s:02}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::show_recorder::RecorderConfig;

    #[test]
    fn all_four_workspace_tabs_render_headless_without_panics() {
        let dir = std::env::temp_dir().join(format!("console-ui-headless-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        for demo in [true, false] {
            let mut store =
                TelemetryStore::with_paths(dir.join("missing.json"), dir.join("dumps"), demo);
            let mut lighting = LightingEngine::new();
            let mut foh = FohWorker::new();
            let mut rec_cfg = RecorderConfig::default();
            rec_cfg.primary_dir = dir.join("takes");
            let mut recorder = ShowRecorderEngine::new(rec_cfg);
            let mut show_ctrl = ShowControlEngine::new();
            if demo {
                recorder.populate_demo_state();
                show_ctrl.populate_demo_show();
            }
            let mut broadcast = BroadcastWorker::new(recorder.chapters.clone());
            let mut audio = ConsoleAudioEngine::default();
            let mut calibration = FohCalibrationEngine::default();
            let mut ui_state = ConsoleUiState::default();
            if demo {
                audio.populate_demo_state();
                calibration.populate_demo_state();
                ui_state.recorder_primary_dir = "ShowArchive/ArenaTour/Takes".to_string();
                ui_state.recorder_secondary_dir = "SHOW_SSD/CombineTakes/Take_004".to_string();
                ui_state.broadcast_vod_dir = "ShowArchive/ArenaTour/VOD".to_string();
                ui_state.broadcast_backup_vod_dir = "SHOW_SSD/VOD_Backup".to_string();
            }

            let ctx = egui::Context::default();
            install_theme(&ctx);
            for &tab in WorkspaceTab::ALL {
                ui_state.active_tab = tab;
                let inspector_tabs: &[ShowInspectorTab] = if tab == WorkspaceTab::ShowControl {
                    ShowInspectorTab::ALL
                } else {
                    &[ShowInspectorTab::CuesAndChase]
                };
                for &insp in inspector_tabs {
                    ui_state.show_inspector_tab = insp;
                    let mut raw = egui::RawInput::default();
                    raw.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1440.0, 860.0)));
                    let mut out = ctx.run_ui(raw, |ui| {
                        egui::CentralPanel::default().show(ui, |ui| {
                            render(
                                ui,
                                &mut store,
                                &mut lighting,
                                &mut foh,
                                &mut recorder,
                                &mut show_ctrl,
                                &mut broadcast,
                                &mut audio,
                                &mut calibration,
                                &mut ui_state,
                            );
                        });
                    });
                    out.textures_delta.clear();
                }
            }
        }

        let _ = std::fs::remove_dir_all(&dir);
    }
}
