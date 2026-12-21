//! DECKS-aligned, Ableton-proportioned `Console Mix` FOH & Mastering UI.

use crate::audio_io::ConsoleAudioEngine;
use crate::broadcast::BroadcastWorker;
use crate::bus_dsp::CrossoverBandMode;
use crate::console_mix::{
    format_db_short, format_pan_short, BrowserFilter, BusOutputTarget, ChannelRole, ChannelSource,
    ChannelTarget, ConsoleChannel, ConsoleMixState, ConsolePresetMode, CueListenMode,
    DspDeviceKind, InsertKind, InsertSlot, MasterCueMode, MasterStripState, MonitorMode,
    PluginFormatKind, StripSelection, LOW_CUT_PRESETS_HZ,
};
use crate::foh_calibration::FohCalibrationEngine;
use crate::foh_io::FohWorker;
use crate::lighting::LightingEngine;
use crate::qr_web_stream::{detect_local_lan_ipv4, WIFI_LATENCY_NOTICE};
use crate::show_control::ShowControlEngine;
use crate::show_recorder::ShowRecorderEngine;
use crate::telemetry::{HealthStatus, TelemetrySnapshot, TelemetryStore};
use crate::ui::{
    draw_health_panel_content, draw_right_bottom_content, export_perfcapture_action, ConsoleUiState,
    WorkspaceTab,
};
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Vec2};

pub mod theme {
    use eframe::egui::Color32;

    pub const BG: Color32 = Color32::from_rgb(0x0F, 0x0F, 0x0F);
    pub const PANEL: Color32 = Color32::from_rgb(0x18, 0x18, 0x18);
    pub const PANEL_DEEP: Color32 = Color32::from_rgb(0x12, 0x12, 0x12);
    pub const ROW: Color32 = Color32::from_rgb(0x1F, 0x1F, 0x1F);
    pub const ROW_ALT: Color32 = Color32::from_rgb(0x14, 0x14, 0x14);
    pub const BLOCK: Color32 = Color32::from_rgb(0x26, 0x26, 0x26);
    pub const BORDER: Color32 = Color32::from_rgb(0x36, 0x36, 0x36);
    pub const DIVIDER: Color32 = Color32::from_rgb(0x3A, 0x3A, 0x3A);
    pub const DIVIDER_SOFT: Color32 = Color32::from_rgb(0x26, 0x26, 0x26);

    pub const KNOB_BODY: Color32 = Color32::from_rgb(0x3C, 0x3C, 0x3C);
    pub const KNOB_RING: Color32 = Color32::from_rgb(0x47, 0x47, 0x47);
    pub const KNOB_ARC: Color32 = Color32::from_rgb(0xB8, 0xB8, 0xB8);
    pub const KNOB_PTR: Color32 = Color32::from_rgb(0xD9, 0xD9, 0xD9);

    pub const BRIGHT: Color32 = Color32::from_rgb(0xE2, 0xE2, 0xE2);
    pub const TEXT: Color32 = Color32::from_rgb(0xC8, 0xC8, 0xC8);
    pub const TEXT_2: Color32 = Color32::from_rgb(0xA8, 0xA8, 0xA8);
    pub const MUTED: Color32 = Color32::from_rgb(0x78, 0x78, 0x78);
    pub const DIM: Color32 = Color32::from_rgb(0x5A, 0x5A, 0x5A);

    // Muted studio accents (zero neon glow)
    pub const BLUE: Color32 = Color32::from_rgb(0x35, 0x6A, 0xC0);
    pub const BLUE_SOFT: Color32 = Color32::from_rgb(0x22, 0x35, 0x52);
    pub const BLUE_TEXT: Color32 = Color32::from_rgb(0x8C, 0xB4, 0xEC);

    pub const CYAN: Color32 = Color32::from_rgb(0x2B, 0x7E, 0x96);
    pub const CYAN_SOFT: Color32 = Color32::from_rgb(0x1B, 0x36, 0x40);
    pub const CYAN_TEXT: Color32 = Color32::from_rgb(0x7E, 0xC3, 0xD6);

    pub const ORANGE: Color32 = Color32::from_rgb(0xB8, 0x5A, 0x24);
    pub const ORANGE_SOFT: Color32 = Color32::from_rgb(0x36, 0x22, 0x16);
    pub const ORANGE_TEXT: Color32 = Color32::from_rgb(0xDF, 0x95, 0x6A);

    pub const AMBER: Color32 = Color32::from_rgb(0xB4, 0x87, 0x2A);
    pub const AMBER_SOFT: Color32 = Color32::from_rgb(0x33, 0x28, 0x14);
    pub const AMBER_TEXT: Color32 = Color32::from_rgb(0xD9, 0xB4, 0x66);

    pub const GREEN: Color32 = Color32::from_rgb(0x3C, 0x8A, 0x52);
    pub const GREEN_SOFT: Color32 = Color32::from_rgb(0x18, 0x2C, 0x1E);
    pub const GREEN_TEXT: Color32 = Color32::from_rgb(0x7B, 0xC2, 0x8E);

    pub const PURPLE: Color32 = Color32::from_rgb(0x6A, 0x54, 0xA6);
    pub const PURPLE_SOFT: Color32 = Color32::from_rgb(0x25, 0x1F, 0x38);
    pub const PURPLE_TEXT: Color32 = Color32::from_rgb(0xA8, 0x96, 0xD6);

    pub const RED: Color32 = Color32::from_rgb(0xA3, 0x30, 0x2A);
    pub const RED_SOFT: Color32 = Color32::from_rgb(0x36, 0x19, 0x18);
    pub const RED_TEXT: Color32 = Color32::from_rgb(0xD9, 0x7E, 0x79);

    pub const METER_LOW: Color32 = Color32::from_rgb(0x3A, 0x92, 0x58);
    pub const METER_MID: Color32 = Color32::from_rgb(0xBA, 0x9A, 0x3A);
    pub const METER_HIGH: Color32 = Color32::from_rgb(0xB8, 0x49, 0x42);
}

const STRIP_W: f32 = 128.0;
const MASTER_W: f32 = 142.0;
const DROP_ZONE_W: f32 = 76.0;
const STRIP_STEP_W: f32 = STRIP_W + 4.0;
const MASTER_STEP_W: f32 = MASTER_W + 4.0;

pub fn rgb(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

#[allow(clippy::too_many_arguments)]
pub fn render_top_chrome(
    ui: &mut egui::Ui,
    store: &TelemetryStore,
    snap: &TelemetrySnapshot,
    show_ctrl: &mut ShowControlEngine,
    recorder: &mut ShowRecorderEngine,
    broadcast: &BroadcastWorker,
    audio: &ConsoleAudioEngine,
    ui_state: &mut ConsoleUiState,
) {
    let locked = snap.gig_mode;

    // 1. Menu Bar
    egui::Frame::new()
        .fill(theme::PANEL)
        .stroke(Stroke::new(1.0, theme::DIVIDER_SOFT))
        .inner_margin(egui::Margin::symmetric(8, 2))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                ui.menu_button(RichText::new("File").size(11.0).color(theme::TEXT_2), |ui| {
                    if ui.button("Export PerfCapture JSON").clicked() {
                        export_perfcapture_action(ui_state, snap, show_ctrl);
                        ui.close();
                    }
                    if ui.button("Rescan Audio Devices").clicked() {
                        ui_state.mix.status_message = "Requested audio device rescan from Audio I/O.".into();
                        ui.close();
                    }
                });
                ui.menu_button(RichText::new("Channels").size(11.0).color(theme::TEXT_2), |ui| {
                    ui.add_enabled_ui(!locked, |ui| {
                        for inst in 0..2u8 {
                            if ui.button(format!("+ Add DECKS #{} Main Mix", inst + 1)).clicked() {
                                ui_state.mix.add_channel(ChannelSource::DecksMainMix { instance: inst });
                                ui.close();
                            }
                        }
                        for d in 0..4u8 {
                            let letter = (b'A' + d) as char;
                            if ui.button(format!("+ Add DECKS #1 · Deck {letter}")).clicked() {
                                ui_state.mix.add_channel(ChannelSource::DecksDeck { instance: 0, deck: d });
                                ui.close();
                            }
                        }
                        if ui.button("+ Add ASIO Stereo Pair").clicked() {
                            let next_pair = ui_state.mix.channels.len().min(7);
                            ui_state.mix.add_channel(ChannelSource::AsioStereoPair(next_pair));
                            ui.close();
                        }
                    });
                    if ui.button("Clear All Solos").clicked() {
                        ui_state.mix.clear_all_solos();
                        ui.close();
                    }
                });
                ui.menu_button(RichText::new("VST3").size(11.0).color(theme::TEXT_2), |ui| {
                    if ui.button("Scan Windows VST3 Folder").clicked() {
                        ui_state.mix.rescan_vst3_catalog();
                        ui.close();
                    }
                });
                ui.menu_button(RichText::new("View").size(11.0).color(theme::TEXT_2), |ui| {
                    ui.checkbox(&mut ui_state.mix.toggles.snap, "Show Snapshot Matrix");
                    ui.checkbox(&mut ui_state.mix.toggles.eq_trim, "Show Gain / LC / Quick EQ");
                    ui.checkbox(&mut ui_state.mix.toggles.inserts, "Show Inserts / VST3 Stack");
                    ui.checkbox(&mut ui_state.mix.toggles.io, "Show I/O Routing");
                    ui.checkbox(&mut ui_state.mix.toggles.sends, "Show Sends");
                    ui.checkbox(&mut ui_state.mix.toggles.returns, "Show Bus / Returns");
                    ui.checkbox(&mut ui_state.mix.toggles.device_rack, "Show Device Rack");
                });
            });
        });

    let mix = &mut ui_state.mix;
    let audio_st = audio.status();

    // 2. Ableton-style Transport / FOH Header Bar
    egui::Frame::new()
        .fill(theme::PANEL)
        .stroke(Stroke::new(1.0, theme::DIVIDER))
        .inner_margin(egui::Margin::symmetric(8, 4))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;

                let link_peers = snap.link_peers;
                header_box(
                    ui,
                    &format!("LINK {link_peers}p"),
                    link_peers > 0,
                    theme::BLUE_SOFT,
                    theme::BLUE,
                    theme::BRIGHT,
                );
                let bpm_txt = if snap.master_bpm > 0.0 {
                    format!("{:.2} BPM", snap.master_bpm)
                } else {
                    "124.00 BPM".to_string()
                };
                header_box(ui, &bpm_txt, true, theme::BLOCK, theme::BORDER, theme::BRIGHT);
                header_box(ui, "4 / 4", true, theme::BLOCK, theme::BORDER, theme::TEXT);

                let tc_txt = format!("LTC {}", show_ctrl.current_timecode());
                header_box(ui, &tc_txt, true, theme::BLOCK, theme::BORDER, theme::BRIGHT);

                let sr = if audio_st.sample_rate > 0 {
                    audio_st.sample_rate
                } else {
                    snap.sample_rate.max(48_000)
                };
                let buf = audio.config.buffer_frames.max(64);
                header_box(
                    ui,
                    &format!("{:.0} kHz · {buf} smp", sr as f32 / 1000.0),
                    true,
                    theme::BLOCK,
                    theme::BORDER,
                    theme::TEXT_2,
                );

                let rec_st = recorder.status();
                let is_rec = rec_st.recording || snap.recording;
                if is_rec {
                    let secs = if rec_st.recording {
                        rec_st.frames_recorded / rec_st.record_sample_rate.max(1) as u64
                    } else {
                        snap.recording_secs
                    };
                    header_box(
                        ui,
                        &format!("● REC {}", format_hms(secs)),
                        true,
                        theme::RED_SOFT,
                        theme::RED,
                        theme::RED_TEXT,
                    );
                } else {
                    header_box(ui, "REC READY", true, theme::BLOCK, theme::BORDER, theme::MUTED);
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    toggle_chip(ui, "Health", &mut mix.toggles.health);
                    toggle_chip(ui, "D", &mut mix.toggles.device_rack);
                    toggle_chip(ui, "R", &mut mix.toggles.returns);
                    toggle_chip(ui, "S", &mut mix.toggles.sends);
                    toggle_chip(ui, "I-O", &mut mix.toggles.io);
                    toggle_chip(ui, "EQ/Trim", &mut mix.toggles.eq_trim);
                    toggle_chip(ui, "Snap", &mut mix.toggles.snap);

                    ui.separator();

                    let gig_lbl = if snap.gig_mode {
                        "Gig Mode: ON"
                    } else {
                        "Gig Mode: OFF"
                    };
                    header_box(
                        ui,
                        gig_lbl,
                        true,
                        if snap.gig_mode { theme::AMBER_SOFT } else { theme::BLOCK },
                        if snap.gig_mode { theme::AMBER } else { theme::BORDER },
                        if snap.gig_mode { theme::AMBER_TEXT } else { theme::TEXT_2 },
                    );

                    ui.add_enabled_ui(!locked, |ui| {
                        let add_btn = egui::Button::new(
                            RichText::new("+ Add Ch").size(10.5).strong().color(theme::BRIGHT),
                        )
                        .fill(theme::BLOCK)
                        .stroke(Stroke::new(1.0, theme::BORDER))
                        .corner_radius(2.0);
                        if ui.add(add_btn).clicked() {
                            let next_deck = (mix.channels.len() % 4) as u8;
                            mix.add_channel(ChannelSource::DecksDeck { instance: 0, deck: next_deck });
                        }
                    });

                    ui.add_enabled_ui(!locked, |ui| {
                        let mut next_preset = mix.active_preset;
                        egui::ComboBox::from_id_salt("console-preset-mode")
                            .width(152.0)
                            .truncate()
                            .selected_text(RichText::new(mix.active_preset.label()).size(10.0).color(theme::BLUE_TEXT))
                            .show_ui(ui, |ui| {
                                for &p in ConsolePresetMode::ALL {
                                    ui.selectable_value(&mut next_preset, p, p.label());
                                }
                            });
                        if next_preset != mix.active_preset {
                            mix.apply_preset(next_preset);
                        }
                    });
                });
            });
        });

    // 3. Workspace Switcher Strip
    egui::Frame::new()
        .fill(theme::PANEL_DEEP)
        .stroke(Stroke::new(1.0, theme::DIVIDER))
        .inner_margin(egui::Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for &tab in WorkspaceTab::ALL {
                    let active = ui_state.active_tab == tab;
                    let btn = egui::Button::new(
                        RichText::new(tab.label())
                            .size(10.5)
                            .strong()
                            .color(if active { theme::BRIGHT } else { theme::MUTED }),
                    )
                    .fill(if active { theme::BLUE_SOFT } else { theme::PANEL })
                    .stroke(Stroke::new(
                        1.0,
                        if active { theme::BLUE } else { theme::DIVIDER_SOFT },
                    ))
                    .corner_radius(2.0);
                    if ui.add(btn).clicked() {
                        ui_state.active_tab = tab;
                    }
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;
                    let b_st = broadcast.status();
                    let stream_txt = if b_st.active {
                        format!(
                            "ON AIR · {} · {:.1} MB",
                            if b_st.streaming_ffmpeg { "LIVE" } else { "VOD" },
                            b_st.bytes_streamed as f64 / (1024.0 * 1024.0)
                        )
                    } else {
                        "STREAM STANDBY · YT / TWITCH / VOD".to_string()
                    };
                    header_box(
                        ui,
                        &stream_txt,
                        true,
                        if b_st.active { theme::CYAN_SOFT } else { theme::BLOCK },
                        if b_st.active { theme::CYAN } else { theme::BORDER },
                        if b_st.active { theme::CYAN_TEXT } else { theme::MUTED },
                    );

                    let (ipc_fill, ipc_line, ipc_ink, ipc_txt) = match store.status {
                        HealthStatus::Live => (
                            theme::GREEN_SOFT,
                            theme::GREEN,
                            theme::GREEN_TEXT,
                            format!("● DECKS IPC CONNECTED · {} ms", store.age_ms),
                        ),
                        HealthStatus::Stale => (
                            theme::AMBER_SOFT,
                            theme::AMBER,
                            theme::AMBER_TEXT,
                            format!("● DECKS STALE · {} ms", store.age_ms),
                        ),
                        HealthStatus::Offline => (
                            theme::RED_SOFT,
                            theme::RED,
                            theme::RED_TEXT,
                            "● DECKS IPC OFFLINE".to_string(),
                        ),
                        HealthStatus::Demo => (
                            theme::GREEN_SOFT,
                            theme::GREEN,
                            theme::GREEN_TEXT,
                            "● DECKS DEMO IPC · 2 ms".to_string(),
                        ),
                    };
                    header_box(ui, &ipc_txt, true, ipc_fill, ipc_line, ipc_ink);
                });
            });
        });
}

#[allow(clippy::too_many_arguments)]
pub fn render_console_mix(
    ui: &mut egui::Ui,
    store: &mut TelemetryStore,
    lighting: &mut LightingEngine,
    foh: &mut FohWorker,
    _recorder: &mut ShowRecorderEngine,
    show_ctrl: &mut ShowControlEngine,
    broadcast: &mut BroadcastWorker,
    audio: &mut ConsoleAudioEngine,
    calibration: &mut FohCalibrationEngine,
    ui_state: &mut ConsoleUiState,
    snap: &TelemetrySnapshot,
) {
    ui_state
        .mix
        .sync_from_telemetry(snap, audio, calibration, broadcast.status().active);

    let full = ui.available_rect_before_wrap();
    let status_h = 24.0;
    let show_bottom = ui_state.mix.toggles.device_rack || ui_state.mix.toggles.health;
    let bottom_h = if show_bottom {
        (full.height() * 0.25).clamp(184.0, 224.0)
    } else {
        0.0
    };
    let desk_h = (full.height() - status_h - bottom_h - if show_bottom { 6.0 } else { 3.0 }).max(320.0);

    let desk_rect = Rect::from_min_size(full.min, Vec2::new(full.width(), desk_h));

    // 1. Main Vertical Mixer Desk
    ui.scope_builder(egui::UiBuilder::new().max_rect(desk_rect), |ui| {
        render_desk_area(ui, &mut ui_state.mix, snap.gig_mode, desk_h);
    });

    // 2. Bottom Browser + Device Rack / Health Toggle
    if show_bottom {
        let bottom_rect = Rect::from_min_size(
            Pos2::new(full.left(), desk_rect.bottom() + 3.0),
            Vec2::new(full.width(), bottom_h),
        );
        ui.scope_builder(egui::UiBuilder::new().max_rect(bottom_rect), |ui| {
            render_bottom_area(
                ui,
                store,
                lighting,
                foh,
                show_ctrl,
                audio,
                ui_state,
                snap,
                bottom_h,
            );
        });
    }

    // 3. Bottom Status Bar
    let status_rect = Rect::from_min_size(
        Pos2::new(full.left(), full.bottom() - status_h),
        Vec2::new(full.width(), status_h),
    );
    ui.scope_builder(egui::UiBuilder::new().max_rect(status_rect), |ui| {
        render_status_bar(ui, &ui_state.mix, snap);
    });

    ui.allocate_rect(full, Sense::hover());
}

fn render_desk_area(
    ui: &mut egui::Ui,
    mix: &mut ConsoleMixState,
    gig_mode: bool,
    desk_h: f32,
) {
    let total_w = ui.available_width();
    let returns_w = if mix.toggles.returns {
        mix.buses.len() as f32 * STRIP_STEP_W
    } else {
        0.0
    };
    let masters_w = 2.0 * MASTER_STEP_W;
    let right_fixed_w = DROP_ZONE_W + 4.0 + returns_w + masters_w + 4.0;
    let max_inputs_w = (total_w - right_fixed_w).max(STRIP_STEP_W * 2.0);
    let desired_inputs_w = (mix.channels.len() as f32 * STRIP_STEP_W).max(STRIP_STEP_W);
    let inputs_avail_w = desired_inputs_w.min(max_inputs_w);

    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;

        // Expandable input channels in horizontal scroll area
        ui.allocate_ui_with_layout(
            Vec2::new(inputs_avail_w, desk_h),
            egui::Layout::left_to_right(egui::Align::Min),
            |ui| {
                ui.set_max_width(inputs_avail_w);
                egui::ScrollArea::horizontal()
                    .id_salt("console-mix-inputs-hscroll")
                    .max_width(inputs_avail_w)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x = 2.0;
                            let count = mix.channels.len();
                            for idx in 0..count {
                                let selected = mix.selected.normalized() == StripSelection::Input(idx);
                                let (clicked_select, snap_action, remove_req, add_slot_req) = {
                                    let snapshots = &mix.snapshots;
                                    let active_snap = mix.active_snapshot;
                                    let toggles = &mix.toggles;
                                    let ch = &mut mix.channels[idx];
                                    let can_remove = count > 1 && !gig_mode;
                                    let out = draw_channel_strip(
                                        ui,
                                        ch,
                                        selected,
                                        desk_h,
                                        toggles,
                                        snapshots,
                                        active_snap,
                                        gig_mode,
                                        can_remove,
                                    );
                                    (out.selected, out.snap_action, out.remove_req, out.add_dsp)
                                };
                                if clicked_select {
                                    mix.selected = StripSelection::Input(idx);
                                }
                                if let Some((s_idx, store_it)) = snap_action {
                                    if store_it {
                                        mix.store_snapshot(s_idx);
                                    } else {
                                        mix.recall_snapshot(s_idx);
                                    }
                                }
                                if let Some(kind) = add_slot_req {
                                    mix.selected = StripSelection::Input(idx);
                                    mix.insert_builtin_on_selected(kind);
                                }
                                if remove_req {
                                    mix.remove_channel(idx);
                                    break;
                                }
                            }
                        });
                    });
            },
        );

        // Expandable Drop / Add Channel Column
        let drop_w = (total_w - inputs_avail_w - returns_w - masters_w - 8.0).max(DROP_ZONE_W);
        draw_drop_zone(ui, mix, gig_mode, drop_w, desk_h);

        // Bus / Returns
        if mix.toggles.returns {
            for b_idx in 0..mix.buses.len() {
                let selected = mix.selected.normalized() == StripSelection::Bus(b_idx);
                let out = {
                    let snapshots = &mix.snapshots;
                    let active_snap = mix.active_snapshot;
                    let toggles = &mix.toggles;
                    let ch = &mut mix.buses[b_idx];
                    draw_channel_strip(
                        ui,
                        ch,
                        selected,
                        desk_h,
                        toggles,
                        snapshots,
                        active_snap,
                        gig_mode,
                        false,
                    )
                };
                if out.selected {
                    mix.selected = StripSelection::Bus(b_idx);
                }
                if let Some((s_idx, store_it)) = out.snap_action {
                    if store_it {
                        mix.store_snapshot(s_idx);
                    } else {
                        mix.recall_snapshot(s_idx);
                    }
                }
                if let Some(kind) = out.add_dsp {
                    mix.selected = StripSelection::Bus(b_idx);
                    mix.insert_builtin_on_selected(kind);
                }
            }
        }

        // Master 1: PA Main
        let pa_sel = mix.selected.normalized() == StripSelection::PaMaster;
        let (pa_snap_req, pa_solo_clr, pa_add_dsp) = {
            let snapshots = &mix.snapshots;
            let active_snap = mix.active_snapshot;
            let toggles = &mix.toggles;
            let out = draw_master_strip(
                ui,
                &mut mix.pa_master,
                true,
                pa_sel,
                desk_h,
                toggles,
                snapshots,
                active_snap,
                gig_mode,
                &mut mix.stream_monitor_mode,
            );
            if out.selected {
                mix.selected = StripSelection::PaMaster;
            }
            (out.snap_action, out.solo_clear, out.add_dsp)
        };
        if pa_solo_clr {
            mix.clear_all_solos();
        }
        if let Some((s_idx, store_it)) = pa_snap_req {
            if store_it {
                mix.store_snapshot(s_idx);
            } else {
                mix.recall_snapshot(s_idx);
            }
        }
        if let Some(kind) = pa_add_dsp {
            mix.selected = StripSelection::PaMaster;
            mix.insert_builtin_on_selected(kind);
        }

        // Master 2: Stream Out
        let st_sel = mix.selected.normalized() == StripSelection::StreamMaster;
        let st_add_dsp = {
            let snapshots = &mix.snapshots;
            let active_snap = mix.active_snapshot;
            let toggles = &mix.toggles;
            let out = draw_master_strip(
                ui,
                &mut mix.stream_master,
                false,
                st_sel,
                desk_h,
                toggles,
                snapshots,
                active_snap,
                gig_mode,
                &mut mix.stream_monitor_mode,
            );
            if out.selected {
                mix.selected = StripSelection::StreamMaster;
            }
            out.add_dsp
        };
        if let Some(kind) = st_add_dsp {
            mix.selected = StripSelection::StreamMaster;
            mix.insert_builtin_on_selected(kind);
        }
    });
}

struct StripActionOut {
    selected: bool,
    snap_action: Option<(usize, bool)>,
    remove_req: bool,
    solo_clear: bool,
    add_dsp: Option<DspDeviceKind>,
}

impl Default for StripActionOut {
    fn default() -> Self {
        Self {
            selected: false,
            snap_action: None,
            remove_req: false,
            solo_clear: false,
            add_dsp: None,
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_channel_strip(
    ui: &mut egui::Ui,
    ch: &mut ConsoleChannel,
    selected: bool,
    height: f32,
    toggles: &crate::console_mix::SectionToggles,
    snapshots: &[crate::console_mix::FohSnapshot; 3],
    active_snap: usize,
    gig_mode: bool,
    can_remove: bool,
) -> StripActionOut {
    let mut out = StripActionOut::default();
    let accent = rgb(ch.color_rgb);
    let border_col = if selected { theme::BLUE } else { theme::DIVIDER };

    egui::Frame::new()
        .fill(theme::PANEL)
        .stroke(Stroke::new(1.0, border_col))
        .corner_radius(0.0)
        .inner_margin(egui::Margin::ZERO)
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.set_width(STRIP_W);
                ui.set_max_width(STRIP_W);
                ui.set_height((height - 2.0).max(300.0));
                ui.spacing_mut().item_spacing.y = 0.0;

                // 1. Header (23px)
                if draw_strip_header(ui, &ch.name, &ch.short_type, accent, STRIP_W, can_remove, &mut out.remove_req) {
                    out.selected = true;
                }

                // 2. Collapsible Snapshot Matrix (45px)
                if toggles.snap {
                    draw_snap_rows(ui, snapshots, active_snap, &ch.snapshot_participate, false, &mut out.snap_action);
                }

                // 3. Gain / Low-Cut / Quick 3-Band EQ (102px)
                if toggles.eq_trim {
                    draw_channel_shaping(ui, ch);
                }

                // 4. Inserts / VST3 Stack (72px)
                if toggles.inserts {
                    out.add_dsp = draw_inserts_block(ui, &mut ch.inserts, ch.id, gig_mode);
                }

                // 5. I/O Routing (92px)
                if toggles.io {
                    draw_channel_io(ui, ch, gig_mode);
                }

                // 6. Sends (50px)
                if toggles.sends {
                    draw_channel_sends(ui, ch);
                }

                // 7. Standardized FOH Mixer Fader Bank (remaining height - 3px)
                let mixer_h = (ui.available_height() - 3.0).max(120.0);
                draw_standard_mixer_bank(
                    ui,
                    ch.id,
                    STRIP_W,
                    mixer_h,
                    "PAN",
                    &mut ch.pan,
                    &mut ch.muted,
                    &mut ch.soloed,
                    &mut ch.cue_active,
                    &mut ch.cue_mode,
                    "M",
                    "S",
                    false,
                    &mut ch.fader_db,
                    ch.meter_l,
                    ch.meter_r,
                    &mut ch.clipped,
                    None,
                );

                // 8. Bottom 3px stripe
                let (foot, _) = ui.allocate_exact_size(Vec2::new(STRIP_W, 3.0), Sense::hover());
                ui.painter().rect_filled(foot, 0.0, accent);
            });
        });

    out
}

#[allow(clippy::too_many_arguments)]
fn draw_master_strip(
    ui: &mut egui::Ui,
    m: &mut MasterStripState,
    is_pa: bool,
    selected: bool,
    height: f32,
    toggles: &crate::console_mix::SectionToggles,
    snapshots: &[crate::console_mix::FohSnapshot; 3],
    active_snap: usize,
    gig_mode: bool,
    stream_mon_mode: &mut usize,
) -> StripActionOut {
    let mut out = StripActionOut::default();
    let accent = rgb(m.accent_rgb);
    let border_col = if selected { theme::BLUE } else { theme::DIVIDER };

    egui::Frame::new()
        .fill(theme::PANEL)
        .stroke(Stroke::new(1.0, border_col))
        .corner_radius(0.0)
        .inner_margin(egui::Margin::ZERO)
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.set_width(MASTER_W);
                ui.set_max_width(MASTER_W);
                ui.set_height((height - 2.0).max(300.0));
                ui.spacing_mut().item_spacing.y = 0.0;

                let mut dummy_rm = false;
                if draw_strip_header(ui, &m.title, &m.subtitle, accent, MASTER_W, false, &mut dummy_rm) {
                    out.selected = true;
                }

                if toggles.snap {
                    if is_pa {
                        draw_snap_rows(ui, snapshots, active_snap, &[true, true, true], true, &mut out.snap_action);
                    } else {
                        draw_stream_targets_rows(ui);
                    }
                }

                if toggles.eq_trim {
                    draw_master_shaping(ui, m, is_pa);
                }

                if toggles.inserts {
                    let salt = if is_pa { 9001 } else { 9002 };
                    out.add_dsp = draw_inserts_block(ui, &mut m.inserts, salt, gig_mode);
                }

                if toggles.io {
                    draw_master_io(ui, m, is_pa, stream_mon_mode);
                }

                if toggles.sends {
                    draw_master_status_band(ui, m, is_pa);
                }

                let mixer_h = (ui.available_height() - 3.0).max(120.0);
                let mid_lbl = if is_pa { "CLR" } else { "LIVE" };
                let mid_pressed = m.solo_or_live;
                let mut solo_tmp = m.solo_or_live;
                let clicked_mid = draw_standard_mixer_bank(
                    ui,
                    if is_pa { 9901 } else { 9902 },
                    MASTER_W,
                    mixer_h,
                    "BAL",
                    &mut m.pan,
                    &mut m.muted,
                    &mut solo_tmp,
                    &mut m.cue_active,
                    &mut m.cue_mode,
                    "M",
                    mid_lbl,
                    mid_pressed,
                    &mut m.fader_db,
                    m.meter_l,
                    m.meter_r,
                    &mut m.clipped,
                    Some(if is_pa { theme::AMBER } else { theme::CYAN }),
                );
                if is_pa && clicked_mid {
                    out.solo_clear = true;
                } else if !is_pa {
                    m.solo_or_live = solo_tmp;
                }

                let (foot, _) = ui.allocate_exact_size(Vec2::new(MASTER_W, 3.0), Sense::hover());
                ui.painter().rect_filled(foot, 0.0, accent);
            });
        });

    out
}

fn draw_strip_header(
    ui: &mut egui::Ui,
    title: &str,
    sub: &str,
    accent: Color32,
    width: f32,
    can_remove: bool,
    remove_req: &mut bool,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 23.0), Sense::click());
    let p = ui.painter();
    p.rect_filled(rect, 0.0, theme::ROW);
    p.rect_filled(Rect::from_min_size(rect.min, Vec2::new(width, 3.0)), 0.0, accent);
    p.hline(rect.x_range(), rect.bottom(), Stroke::new(1.0, theme::DIVIDER));
    p.text(
        Pos2::new(rect.left() + 6.0, rect.center().y + 1.5),
        Align2::LEFT_CENTER,
        title,
        FontId::proportional(11.0),
        theme::BRIGHT,
    );
    p.text(
        Pos2::new(rect.right() - 6.0, rect.center().y + 1.5),
        Align2::RIGHT_CENTER,
        sub,
        FontId::proportional(8.5),
        theme::MUTED,
    );
    if can_remove {
        resp.context_menu(|ui| {
            if ui.button("Remove Channel").clicked() {
                *remove_req = true;
                ui.close();
            }
        });
    }
    resp.clicked()
}

fn draw_snap_rows(
    ui: &mut egui::Ui,
    snapshots: &[crate::console_mix::FohSnapshot; 3],
    active_snap: usize,
    participate: &[bool; 3],
    show_names: bool,
    snap_action: &mut Option<(usize, bool)>,
) {
    let w = ui.available_width();
    egui::Frame::new()
        .fill(theme::PANEL_DEEP)
        .stroke(Stroke::NONE)
        .inner_margin(egui::Margin::ZERO)
        .show(ui, |ui| {
            ui.set_width(w);
            ui.set_max_width(w);
            ui.set_height(45.0);
            for (idx, s) in snapshots.iter().enumerate() {
                let active = idx == active_snap;
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 15.0), Sense::click());
                let p = ui.painter();
                p.rect_filled(
                    rect,
                    0.0,
                    if active { theme::BLUE_SOFT } else { theme::PANEL_DEEP },
                );
                p.hline(rect.x_range(), rect.bottom(), Stroke::new(1.0, theme::DIVIDER_SOFT));
                let label = if show_names {
                    format!("▶ {} {}", idx + 1, s.name)
                } else if idx == 0 || participate[idx] {
                    format!("{} {}", idx + 1, s.name)
                } else {
                    format!("{}", idx + 1)
                };
                p.text(
                    Pos2::new(rect.left() + 6.0, rect.center().y),
                    Align2::LEFT_CENTER,
                    label,
                    FontId::proportional(9.5),
                    if active { theme::BRIGHT } else { theme::MUTED },
                );
                let dot_col = if active {
                    theme::AMBER_TEXT
                } else if participate[idx] {
                    theme::BLUE_TEXT
                } else {
                    theme::BORDER
                };
                p.rect_filled(
                    Rect::from_center_size(Pos2::new(rect.right() - 9.0, rect.center().y), Vec2::splat(5.0)),
                    1.0,
                    dot_col,
                );
                if resp.clicked() {
                    let store_it = ui.input(|i| i.modifiers.shift);
                    *snap_action = Some((idx, store_it));
                }
                resp.context_menu(|ui| {
                    if ui.button(format!("Recall Snapshot {}: {}", idx + 1, s.name)).clicked() {
                        *snap_action = Some((idx, false));
                        ui.close();
                    }
                    if ui.button(format!("Store Current to Snapshot {}", idx + 1)).clicked() {
                        *snap_action = Some((idx, true));
                        ui.close();
                    }
                });
            }
        });
}

fn draw_stream_targets_rows(ui: &mut egui::Ui) {
    let w = ui.available_width();
    egui::Frame::new()
        .fill(theme::PANEL_DEEP)
        .inner_margin(egui::Margin::ZERO)
        .show(ui, |ui| {
            ui.set_width(w);
            ui.set_max_width(w);
            ui.set_height(45.0);
            for (lbl, col) in [
                ("YouTube Live", theme::BLUE_TEXT),
                ("Twitch Stream", theme::BLUE_TEXT),
                ("24b VOD Archive", theme::AMBER_TEXT),
            ] {
                let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 15.0), Sense::hover());
                let p = ui.painter();
                p.rect_filled(rect, 0.0, theme::BLUE_SOFT);
                p.hline(rect.x_range(), rect.bottom(), Stroke::new(1.0, theme::DIVIDER_SOFT));
                p.text(
                    Pos2::new(rect.left() + 6.0, rect.center().y),
                    Align2::LEFT_CENTER,
                    lbl,
                    FontId::proportional(9.5),
                    theme::BRIGHT,
                );
                p.rect_filled(
                    Rect::from_center_size(Pos2::new(rect.right() - 9.0, rect.center().y), Vec2::splat(5.0)),
                    1.0,
                    col,
                );
            }
        });
}

fn draw_channel_shaping(ui: &mut egui::Ui, ch: &mut ConsoleChannel) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 102.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, theme::PANEL);
    ui.painter().hline(rect.x_range(), rect.bottom(), Stroke::new(1.0, theme::DIVIDER));

    let inner = rect.shrink2(Vec2::new(5.0, 4.0));
    ui.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
        ui.set_max_width(inner.width());
        ui.spacing_mut().item_spacing = Vec2::new(3.0, 3.0);
        ui.horizontal(|ui| {
            let right_w = 72.0;
            let left_w = (inner.width() - right_w - 3.0).max(34.0);
            ui.allocate_ui_with_layout(
                Vec2::new(left_w, 50.0),
                egui::Layout::top_down(egui::Align::Center),
                |ui| {
                    let gain_txt = format_db_short(ch.gain_db);
                    draw_decks_knob(
                        ui,
                        26.0,
                        &mut ch.gain_db,
                        -24.0..=24.0,
                        0.0,
                        "GAIN",
                        &gain_txt,
                    );
                },
            );
            ui.allocate_ui_with_layout(
                Vec2::new(right_w, 50.0),
                egui::Layout::top_down(egui::Align::Max),
                |ui| {
                    ui.spacing_mut().item_spacing.y = 3.0;
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        small_toggle_btn(ui, "LC", &mut ch.low_cut_enabled, theme::GREEN_SOFT, theme::GREEN, theme::GREEN_TEXT);
                        small_toggle_btn(ui, "Ø", &mut ch.phase_invert, theme::AMBER_SOFT, theme::AMBER, theme::AMBER_TEXT);
                        small_toggle_btn(ui, "SAT", &mut ch.sat_enabled, theme::ORANGE_SOFT, theme::ORANGE, theme::ORANGE_TEXT);
                    });
                    egui::ComboBox::from_id_salt((ch.id, "lc_hz"))
                        .width(right_w)
                        .truncate()
                        .selected_text(RichText::new(format!("{} Hz", ch.low_cut_hz)).monospace().size(8.5))
                        .show_ui(ui, |ui| {
                            for &hz in LOW_CUT_PRESETS_HZ {
                                ui.selectable_value(&mut ch.low_cut_hz, hz, format!("{hz} Hz"));
                            }
                        });
                },
            );
        });

        ui.separator();
        let col_w = ((inner.width() - 6.0) / 3.0).max(24.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            ui.allocate_ui(Vec2::new(col_w, 42.0), |ui| {
                let lo_txt = format_db_short(ch.eq_low_db);
                draw_decks_knob(ui, 20.0, &mut ch.eq_low_db, -15.0..=15.0, 0.0, "LOW", &lo_txt);
            });
            ui.allocate_ui(Vec2::new(col_w, 42.0), |ui| {
                let mid_txt = format_db_short(ch.eq_mid_db);
                draw_decks_knob(ui, 20.0, &mut ch.eq_mid_db, -15.0..=15.0, 0.0, "MID", &mid_txt);
            });
            ui.allocate_ui(Vec2::new(col_w, 42.0), |ui| {
                let hi_txt = format_db_short(ch.eq_high_db);
                draw_decks_knob(ui, 20.0, &mut ch.eq_high_db, -15.0..=15.0, 0.0, "HIGH", &hi_txt);
            });
        });
    });
}

fn draw_master_shaping(ui: &mut egui::Ui, m: &mut MasterStripState, is_pa: bool) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 102.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, theme::PANEL);
    ui.painter().hline(rect.x_range(), rect.bottom(), Stroke::new(1.0, theme::DIVIDER));

    let inner = rect.shrink2(Vec2::new(5.0, 4.0));
    ui.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
        ui.set_max_width(inner.width());
        ui.spacing_mut().item_spacing = Vec2::new(3.0, 3.0);
        ui.horizontal(|ui| {
            let left_w = 46.0;
            let right_w = (inner.width() - left_w - 3.0).max(52.0);
            ui.allocate_ui_with_layout(
                Vec2::new(left_w, 50.0),
                egui::Layout::top_down(egui::Align::Center),
                |ui| {
                    if is_pa {
                        let cue_txt = format!("Cue {:.0}%", m.cue_level_pct);
                        draw_decks_knob(ui, 26.0, &mut m.cue_level_pct, 0.0..=100.0, 75.0, "PHONES", &cue_txt);
                    } else {
                        let trim_txt = format_db_short(m.trim_db);
                        draw_decks_knob(ui, 26.0, &mut m.trim_db, -12.0..=12.0, 0.0, "TRIM", &trim_txt);
                    }
                },
            );
            ui.allocate_ui_with_layout(
                Vec2::new(right_w, 50.0),
                egui::Layout::top_down(egui::Align::Max),
                |ui| {
                    ui.spacing_mut().item_spacing.y = 3.0;
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        if is_pa {
                            small_toggle_btn(ui, "ROOM", &mut m.room_or_norm_on, theme::GREEN_SOFT, theme::GREEN, theme::GREEN_TEXT);
                        } else {
                            small_toggle_btn(ui, "NORM", &mut m.room_or_norm_on, theme::CYAN_SOFT, theme::CYAN, theme::CYAN_TEXT);
                        }
                        small_toggle_btn(ui, "LIM", &mut m.limiter_on, theme::ORANGE_SOFT, theme::ORANGE, theme::ORANGE_TEXT);
                    });
                    egui::Frame::new()
                        .fill(theme::PANEL_DEEP)
                        .stroke(Stroke::new(1.0, theme::BORDER))
                        .corner_radius(2.0)
                        .inner_margin(egui::Margin::symmetric(5, 2))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(format!("{:.1} LUFS", m.lufs))
                                    .monospace()
                                    .size(8.5)
                                    .color(theme::TEXT),
                            );
                        });
                },
            );
        });

        ui.separator();
        let col_w = ((inner.width() - 6.0) / 3.0).max(24.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            ui.allocate_ui(Vec2::new(col_w, 42.0), |ui| {
                let lo_txt = format_db_short(m.eq_low_db);
                draw_decks_knob(
                    ui,
                    20.0,
                    &mut m.eq_low_db,
                    -12.0..=12.0,
                    0.0,
                    if is_pa { "SUB" } else { "LOW" },
                    &lo_txt,
                );
            });
            ui.allocate_ui(Vec2::new(col_w, 42.0), |ui| {
                let mid_txt = format_db_short(m.eq_mid_db);
                draw_decks_knob(ui, 20.0, &mut m.eq_mid_db, -12.0..=12.0, 0.0, "MID", &mid_txt);
            });
            ui.allocate_ui(Vec2::new(col_w, 42.0), |ui| {
                let ceil_txt = format!("{:.1}", m.ceiling_db);
                draw_decks_knob(
                    ui,
                    20.0,
                    &mut m.ceiling_db,
                    -6.0..=0.0,
                    if is_pa { -0.3 } else { -1.0 },
                    "CEIL",
                    &ceil_txt,
                );
            });
        });
    });
}

fn draw_inserts_block(
    ui: &mut egui::Ui,
    inserts: &mut Vec<InsertSlot>,
    salt: u64,
    gig_mode: bool,
) -> Option<DspDeviceKind> {
    let mut add_req = None;
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 72.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, theme::PANEL_DEEP);
    ui.painter().hline(rect.x_range(), rect.bottom(), Stroke::new(1.0, theme::DIVIDER));

    let inner = rect.shrink2(Vec2::new(5.0, 3.0));
    ui.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        for row in 0..4usize {
            let slot_rect = ui.allocate_space(Vec2::new(ui.available_width(), 16.0)).1;
            let p = ui.painter();
            if let Some(slot) = inserts.get_mut(row) {
                let resp = ui.interact(slot_rect, ui.scope_id().with((salt, "ins", row)), Sense::click());
                p.rect_filled(slot_rect, 2.0, theme::ROW);
                p.rect_stroke(slot_rect, 2.0, Stroke::new(1.0, theme::BORDER), StrokeKind::Inside);
                let bar_col = if slot.is_vst3() {
                    theme::PURPLE
                } else if slot.is_clap() {
                    theme::GREEN
                } else {
                    theme::CYAN
                };
                p.rect_filled(
                    Rect::from_min_size(slot_rect.min, Vec2::new(2.0, slot_rect.height())),
                    0.0,
                    bar_col,
                );
                p.text(
                    Pos2::new(slot_rect.left() + 6.0, slot_rect.center().y),
                    Align2::LEFT_CENTER,
                    &slot.name,
                    FontId::proportional(9.0),
                    if slot.enabled { theme::TEXT } else { theme::MUTED },
                );
                let led_col = if slot.enabled { theme::GREEN } else { theme::DIM };
                p.circle_filled(Pos2::new(slot_rect.right() - 6.0, slot_rect.center().y), 2.5, led_col);
                if resp.clicked() {
                    slot.enabled = !slot.enabled;
                }
            } else {
                p.rect_stroke(slot_rect, 2.0, Stroke::new(1.0, Color32::from_rgb(0x2C, 0x2C, 0x2C)), StrokeKind::Inside);
                p.text(
                    Pos2::new(slot_rect.left() + 6.0, slot_rect.center().y),
                    Align2::LEFT_CENTER,
                    "+ Insert / VST3",
                    FontId::proportional(8.5),
                    theme::DIM,
                );
                if !gig_mode {
                    let resp = ui.interact(slot_rect, ui.scope_id().with((salt, "ins_add", row)), Sense::click());
                    resp.context_menu(|ui| {
                        for &kind in DspDeviceKind::ALL_BUILTIN {
                            if ui.button(kind.label()).clicked() {
                                add_req = Some(kind);
                                ui.close();
                            }
                        }
                    });
                    if resp.clicked() {
                        add_req = Some(DspDeviceKind::ConsoleEq);
                    }
                }
            }
        }
    });
    add_req
}

fn draw_channel_io(ui: &mut egui::Ui, ch: &mut ConsoleChannel, gig_mode: bool) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 92.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, theme::PANEL_DEEP);
    ui.painter().hline(rect.x_range(), rect.bottom(), Stroke::new(1.0, theme::DIVIDER));

    let inner = rect.shrink2(Vec2::new(5.0, 4.0));
    ui.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.label(RichText::new(if ch.role == ChannelRole::Input { "AUDIO FROM" } else { "BUS INPUT" }).size(8.0).color(theme::MUTED));
        ui.add_enabled_ui(!gig_mode, |ui| {
            egui::ComboBox::from_id_salt((ch.id, "src"))
                .width(inner.width())
                .truncate()
                .selected_text(RichText::new(ch.source.label()).size(9.0).color(theme::TEXT))
                .show_ui(ui, |ui| {
                    for opt in ChannelSource::common_input_options() {
                        ui.selectable_value(&mut ch.source, opt, opt.label());
                    }
                });
        });

        ui.label(RichText::new("MONITOR").size(8.0).color(theme::MUTED));
        let col_w = ((inner.width() - 4.0) / 3.0).max(20.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            for &mode in MonitorMode::ALL {
                let on = ch.monitor == mode;
                let b = egui::Button::new(
                    RichText::new(mode.label())
                        .size(8.5)
                        .strong()
                        .color(if on { theme::BRIGHT } else { theme::MUTED }),
                )
                .fill(if on { theme::BLUE_SOFT } else { theme::BLOCK })
                .stroke(Stroke::new(1.0, if on { theme::BLUE } else { theme::BORDER }))
                .corner_radius(2.0);
                if ui.add_sized([col_w, 15.0], b).clicked() {
                    ch.monitor = mode;
                }
            }
        });

        ui.label(RichText::new(if ch.role == ChannelRole::Input { "AUDIO TO" } else { "OUTPUT DEVICE" }).size(8.0).color(theme::MUTED));
        ui.add_enabled_ui(!gig_mode, |ui| {
            if ch.role == ChannelRole::BusReturn {
                egui::ComboBox::from_id_salt((ch.id, "bus_out"))
                    .width(inner.width())
                    .truncate()
                    .selected_text(RichText::new(ch.bus_output.label()).size(9.0).color(theme::TEXT))
                    .show_ui(ui, |ui| {
                        for &opt in BusOutputTarget::ALL {
                            ui.selectable_value(&mut ch.bus_output, opt, opt.label());
                        }
                    });
            } else {
                egui::ComboBox::from_id_salt((ch.id, "dst"))
                    .width(inner.width())
                    .truncate()
                    .selected_text(RichText::new(ch.target.label()).size(9.0).color(theme::TEXT))
                    .show_ui(ui, |ui| {
                        for &opt in ChannelTarget::ALL_OPTIONS {
                            ui.selectable_value(&mut ch.target, opt, opt.label());
                        }
                    });
            }
        });
    });
}

fn draw_master_io(ui: &mut egui::Ui, m: &mut MasterStripState, is_pa: bool, stream_mon_mode: &mut usize) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 92.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, theme::PANEL_DEEP);
    ui.painter().hline(rect.x_range(), rect.bottom(), Stroke::new(1.0, theme::DIVIDER));

    let inner = rect.shrink2(Vec2::new(5.0, 4.0));
    ui.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.label(RichText::new(if is_pa { "CUE PHONES OUT" } else { "FEED SOURCE" }).size(8.0).color(theme::MUTED));
        draw_static_dropdown(ui, &m.cue_out_label);

        ui.label(RichText::new(if is_pa { "CUE MODE" } else { "MONITOR" }).size(8.0).color(theme::MUTED));
        let col_w = ((inner.width() - 4.0) / 3.0).max(20.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            if is_pa {
                for &mode in MasterCueMode::ALL {
                    let on = m.master_cue_mode == mode;
                    let b = egui::Button::new(RichText::new(mode.label()).size(8.5).strong().color(if on { theme::BRIGHT } else { theme::MUTED }))
                        .fill(if on { theme::BLUE_SOFT } else { theme::BLOCK })
                        .stroke(Stroke::new(1.0, if on { theme::BLUE } else { theme::BORDER }))
                        .corner_radius(2.0);
                    if ui.add_sized([col_w, 15.0], b).clicked() {
                        m.master_cue_mode = mode;
                    }
                }
            } else {
                for (i, lbl) in ["PA", "STRM", "Off"].iter().enumerate() {
                    let on = *stream_mon_mode == i;
                    let b = egui::Button::new(RichText::new(*lbl).size(8.5).strong().color(if on { theme::BRIGHT } else { theme::MUTED }))
                        .fill(if on { theme::BLUE_SOFT } else { theme::BLOCK })
                        .stroke(Stroke::new(1.0, if on { theme::BLUE } else { theme::BORDER }))
                        .corner_radius(2.0);
                    if ui.add_sized([col_w, 15.0], b).clicked() {
                        *stream_mon_mode = i;
                    }
                }
            }
        });

        ui.label(RichText::new(if is_pa { "PA MAIN OUT" } else { "BROADCAST OUT" }).size(8.0).color(theme::MUTED));
        draw_static_dropdown(ui, &m.main_out_label);
    });
}

fn draw_static_dropdown(ui: &mut egui::Ui, label: &str) {
    let w = ui.available_width();
    let (r, _) = ui.allocate_exact_size(Vec2::new(w, 16.0), Sense::hover());
    ui.painter().rect_filled(r, 2.0, theme::BLOCK);
    ui.painter().rect_stroke(r, 2.0, Stroke::new(1.0, theme::BORDER), StrokeKind::Inside);
    ui.painter().text(Pos2::new(r.left() + 4.0, r.center().y), Align2::LEFT_CENTER, label, FontId::proportional(9.0), theme::TEXT);
    ui.painter().text(Pos2::new(r.right() - 4.0, r.center().y), Align2::RIGHT_CENTER, "▾", FontId::proportional(9.0), theme::MUTED);
}

fn draw_channel_sends(ui: &mut egui::Ui, ch: &mut ConsoleChannel) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 50.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, theme::PANEL);
    ui.painter().hline(rect.x_range(), rect.bottom(), Stroke::new(1.0, theme::DIVIDER));

    let inner = rect.shrink2(Vec2::new(5.0, 3.0));
    ui.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(if ch.role == ChannelRole::Input { "SENDS" } else { "DELAY / OUT" })
                    .size(8.0)
                    .color(theme::MUTED),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ch.role == ChannelRole::BusReturn {
                    ui.add(
                        egui::DragValue::new(&mut ch.bus_delay_ms)
                            .range(0.0..=1000.0)
                            .speed(1.0)
                            .max_decimals(0)
                            .suffix("ms"),
                    );
                } else {
                    let lbl = if ch.sends_post { "POST" } else { "PRE" };
                    small_toggle_btn(ui, lbl, &mut ch.sends_post, theme::BLUE_SOFT, theme::BLUE, theme::BLUE_TEXT);
                }
            });
        });
        let col_w = ((inner.width() - 4.0) / 2.0).max(30.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.allocate_ui(Vec2::new(col_w, 32.0), |ui| {
                let a_lbl = format!("A {}", format_db_short(ch.sends_db[0]));
                draw_decks_knob(ui, 22.0, &mut ch.sends_db[0], -80.0..=6.0, -80.0, &a_lbl, "");
            });
            ui.allocate_ui(Vec2::new(col_w, 32.0), |ui| {
                let b_lbl = format!("B {}", format_db_short(ch.sends_db[1]));
                draw_decks_knob(ui, 22.0, &mut ch.sends_db[1], -80.0..=6.0, -80.0, &b_lbl, "");
            });
        });
    });
}

fn draw_master_status_band(ui: &mut egui::Ui, m: &MasterStripState, is_pa: bool) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 50.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, theme::PANEL);
    ui.painter().hline(rect.x_range(), rect.bottom(), Stroke::new(1.0, theme::DIVIDER));

    let inner = rect.shrink2(Vec2::new(5.0, 4.0));
    ui.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new(if is_pa { "HEADPHONE / LIM" } else { "STREAM STATUS" }).size(8.0).color(theme::MUTED));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let badge = if is_pa { format!("GR {:.1}", m.gr_db) } else { "ON AIR".to_string() };
                let (fill, line, ink) = if is_pa {
                    (theme::ORANGE_SOFT, theme::ORANGE, theme::ORANGE_TEXT)
                } else {
                    (theme::GREEN_SOFT, theme::GREEN, theme::GREEN_TEXT)
                };
                egui::Frame::new()
                    .fill(fill)
                    .stroke(Stroke::new(1.0, line))
                    .corner_radius(2.0)
                    .inner_margin(egui::Margin::symmetric(4, 1))
                    .show(ui, |ui| {
                        ui.label(RichText::new(badge).size(7.5).strong().color(ink));
                    });
            });
        });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if is_pa {
                status_chip(ui, "Solo Clr", theme::BLOCK, theme::BORDER, theme::TEXT_2);
                status_chip(ui, if m.cue_active { "PFL Active" } else { "Cue Ready" }, theme::CYAN_SOFT, theme::CYAN, theme::CYAN_TEXT);
            } else {
                status_chip(ui, &format!("{:.1} Mbps", m.stream_bitrate_mbps), theme::CYAN_SOFT, theme::CYAN, theme::CYAN_TEXT);
                status_chip(ui, &format!("{:.1} dBTP", m.true_peak_dbtp), theme::BLOCK, theme::BORDER, theme::TEXT_2);
            }
        });
    });
}

fn status_chip(ui: &mut egui::Ui, text: &str, fill: Color32, line: Color32, ink: Color32) {
    egui::Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0, line))
        .corner_radius(2.0)
        .inner_margin(egui::Margin::symmetric(4, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(text).monospace().size(8.5).color(ink));
        });
}

/// Standardized FOH Mixer Fader Bank:
/// PAN slider -> Always-visible M / S / Cue + PFL / AFL buttons -> dB + CLIP -> Meters + Fader.
#[allow(clippy::too_many_arguments)]
fn draw_standard_mixer_bank(
    ui: &mut egui::Ui,
    salt: u64,
    width: f32,
    height: f32,
    pan_label: &str,
    pan: &mut f32,
    muted: &mut bool,
    mid_active: &mut bool,
    cue_active: &mut bool,
    cue_mode: &mut CueListenMode,
    mute_lbl: &str,
    mid_lbl: &str,
    mid_pressed: bool,
    fader_db: &mut f32,
    meter_l: f32,
    meter_r: f32,
    clipped: &mut bool,
    fader_cap_tint: Option<Color32>,
) -> bool {
    let mut mid_clicked = false;
    let (bank_outer, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let inner = bank_outer.shrink2(Vec2::new(6.0, 5.0));
    ui.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
        ui.set_width(inner.width());
        ui.spacing_mut().item_spacing.y = 4.0;

        // 1. Horizontal PAN / BAL slider
        ui.horizontal(|ui| {
            ui.set_height(16.0);
            ui.label(RichText::new(pan_label).size(8.5).strong().color(theme::MUTED));
            let track_w = (ui.available_width() - 24.0).max(40.0);
            let (tr, resp) = ui.allocate_exact_size(Vec2::new(track_w, 12.0), Sense::click_and_drag());
            if resp.double_clicked() {
                *pan = 0.0;
            } else if resp.dragged() || resp.clicked() {
                if let Some(pos) = resp.interact_pointer_pos() {
                    let norm = ((pos.x - tr.left()) / tr.width().max(1.0)).clamp(0.0, 1.0);
                    *pan = norm * 2.0 - 1.0;
                }
            }
            let bar = Rect::from_center_size(tr.center(), Vec2::new(tr.width(), 5.0));
            ui.painter().rect_filled(bar, 1.0, theme::PANEL_DEEP);
            ui.painter().rect_stroke(bar, 1.0, Stroke::new(1.0, theme::BORDER), StrokeKind::Inside);
            ui.painter().vline(bar.center().x, bar.y_range().expand(2.0), Stroke::new(1.0, theme::MUTED));
            let thumb_x = bar.left() + ((*pan + 1.0) * 0.5).clamp(0.0, 1.0) * bar.width();
            let thumb = Rect::from_center_size(Pos2::new(thumb_x, bar.center().y), Vec2::new(7.0, 10.0));
            ui.painter().rect_filled(thumb, 1.0, theme::TEXT_2);
            ui.painter().rect_stroke(thumb, 1.0, Stroke::new(1.0, theme::BG), StrokeKind::Inside);

            ui.label(
                RichText::new(format_pan_short(*pan))
                    .monospace()
                    .size(8.5)
                    .color(theme::TEXT_2),
            );
        });

        // 2. Always-visible Button Matrix: M / S / Cue + PFL / AFL
        let key3_w = ((inner.width() - 6.0) / 3.0).max(20.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            if foh_key_w(ui, key3_w, mute_lbl, *muted, theme::RED, Color32::from_rgb(0x59, 0x26, 0x24), theme::BRIGHT) {
                *muted = !*muted;
            }
            let mid_accent = if mid_lbl == "LIVE" { theme::GREEN } else { theme::ORANGE };
            let mid_text = if mid_pressed { theme::BG } else { theme::TEXT_2 };
            if foh_key_w(ui, key3_w, mid_lbl, mid_pressed, mid_accent, Color32::from_rgb(0x5C, 0x43, 0x1C), mid_text) {
                *mid_active = !*mid_active;
                mid_clicked = true;
            }
            if foh_key_w(ui, key3_w, "CUE", *cue_active, theme::CYAN, Color32::from_rgb(0x24, 0x4F, 0x5E), theme::BRIGHT) {
                *cue_active = !*cue_active;
            }
        });
        let key2_w = ((inner.width() - 3.0) / 2.0).max(28.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            let is_pfl = *cue_mode == CueListenMode::Pfl;
            if foh_key_w(ui, key2_w, "PFL", is_pfl, theme::BLUE, Color32::from_rgb(0x26, 0x42, 0x6E), theme::BRIGHT) {
                *cue_mode = CueListenMode::Pfl;
            }
            if foh_key_w(ui, key2_w, "AFL", !is_pfl, theme::PURPLE, Color32::from_rgb(0x41, 0x33, 0x63), theme::BRIGHT) {
                *cue_mode = CueListenMode::Afl;
            }
        });

        // 3. Numeric dB + CLIP LED
        ui.horizontal(|ui| {
            ui.set_height(18.0);
            let db_w = (ui.available_width() - 38.0).max(40.0);
            let (db_r, _) = ui.allocate_exact_size(Vec2::new(db_w, 18.0), Sense::hover());
            ui.painter().rect_filled(db_r, 2.0, theme::PANEL_DEEP);
            ui.painter().rect_stroke(db_r, 2.0, Stroke::new(1.0, theme::BORDER), StrokeKind::Inside);
            ui.painter().text(
                db_r.center(),
                Align2::CENTER_CENTER,
                format!("{} dB", format_db_short(*fader_db)),
                FontId::monospace(9.0),
                if *fader_db <= -79.5 { theme::MUTED } else { theme::TEXT },
            );

            let (cl_r, cl_resp) = ui.allocate_exact_size(Vec2::new(34.0, 18.0), Sense::click());
            ui.painter().rect_filled(
                cl_r,
                2.0,
                if *clipped { theme::RED } else { Color32::from_rgb(0x1C, 0x16, 0x16) },
            );
            ui.painter().rect_stroke(
                cl_r,
                2.0,
                Stroke::new(1.0, if *clipped { Color32::from_rgb(0xC7, 0x50, 0x4A) } else { Color32::from_rgb(0x3A, 0x2A, 0x2A) }),
                StrokeKind::Inside,
            );
            ui.painter().text(
                cl_r.center(),
                Align2::CENTER_CENTER,
                "CLIP",
                FontId::proportional(8.0),
                if *clipped { theme::BRIGHT } else { Color32::from_rgb(0x66, 0x48, 0x48) },
            );
            if cl_resp.clicked() {
                *clipped = false;
            }
        });

        // 4. Segmented Stereo Meters (left) + Long-throw Fader + Scale (right)
        let bank_h = ui.available_height().max(90.0);
        let (bank_r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), bank_h), Sense::hover());
        ui.painter().rect_filled(bank_r, 2.0, theme::PANEL_DEEP);
        ui.painter().rect_stroke(bank_r, 2.0, Stroke::new(1.0, theme::DIVIDER_SOFT), StrokeKind::Inside);

        let m_inner = bank_r.shrink2(Vec2::new(5.0, 5.0));
        let m_l = Rect::from_min_size(m_inner.min, Vec2::new(7.0, m_inner.height()));
        let m_r = Rect::from_min_size(Pos2::new(m_l.right() + 2.0, m_inner.top()), Vec2::new(7.0, m_inner.height()));
        draw_segmented_meter(ui.painter(), m_l, meter_l);
        draw_segmented_meter(ui.painter(), m_r, meter_r);

        // Scale ticks on far right
        let scale_x = m_inner.right() - 2.0;
        for (i, tick) in ["+10", "0", "-12", "-24", "-36", "-48", "-∞"].iter().enumerate() {
            let y = m_inner.top() + (i as f32 / 6.0) * (m_inner.height() - 8.0) + 4.0;
            ui.painter().text(
                Pos2::new(scale_x, y),
                Align2::RIGHT_CENTER,
                *tick,
                FontId::monospace(7.5),
                theme::MUTED,
            );
        }

        // Fader track between meters and ticks
        let fader_area = Rect::from_min_max(
            Pos2::new(m_r.right() + 8.0, m_inner.top()),
            Pos2::new(scale_x - 22.0, m_inner.bottom()),
        );
        let fader_resp = ui.interact(fader_area, ui.scope_id().with((salt, "fader")), Sense::click_and_drag());
        if fader_resp.double_clicked() {
            *fader_db = 0.0;
        } else if fader_resp.dragged() || fader_resp.clicked() {
            if let Some(pos) = fader_resp.interact_pointer_pos() {
                let norm = (1.0 - ((pos.y - fader_area.top()) / fader_area.height().max(1.0))).clamp(0.0, 1.0);
                *fader_db = norm_to_fader_db(norm);
            }
        }
        let rail = Rect::from_center_size(fader_area.center(), Vec2::new(4.0, fader_area.height()));
        ui.painter().rect_filled(rail, 2.0, Color32::from_rgb(0x09, 0x09, 0x09));
        ui.painter().rect_stroke(rail, 2.0, Stroke::new(1.0, theme::BORDER), StrokeKind::Inside);

        let unity_y = fader_area.bottom() - fader_db_to_norm(0.0) * fader_area.height();
        ui.painter().hline(
            (rail.left() - 6.0)..=(rail.right() + 6.0),
            unity_y,
            Stroke::new(1.0, Color32::from_rgb(0x4A, 0x4A, 0x4A)),
        );

        let norm = fader_db_to_norm(*fader_db);
        let cap_y = (fader_area.bottom() - norm * fader_area.height()).clamp(fader_area.top() + 9.0, fader_area.bottom() - 9.0);
        let cap = Rect::from_center_size(Pos2::new(fader_area.center().x, cap_y), Vec2::new(24.0, 17.0));
        let cap_fill = fader_cap_tint.unwrap_or(Color32::from_rgb(0x62, 0x66, 0x6E));
        ui.painter().rect_filled(cap, 2.0, cap_fill);
        ui.painter().rect_stroke(cap, 2.0, Stroke::new(1.0, theme::PANEL_DEEP), StrokeKind::Inside);
        ui.painter().hline(
            (cap.left() + 3.0)..=(cap.right() - 3.0),
            cap.center().y,
            Stroke::new(1.5, theme::KNOB_PTR),
        );
    });
    mid_clicked
}

fn foh_key_w(
    ui: &mut egui::Ui,
    w: f32,
    label: &str,
    pressed: bool,
    active_fill: Color32,
    unpressed_line: Color32,
    pressed_ink: Color32,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 19.0), Sense::click());
    let p = ui.painter();
    let fill = if pressed { active_fill } else { theme::BLOCK };
    let border = if pressed { active_fill } else { theme::BORDER };
    p.rect_filled(rect, 2.0, fill);
    p.rect_stroke(rect, 2.0, Stroke::new(1.0, border), StrokeKind::Inside);
    if !pressed {
        p.rect_filled(
            Rect::from_min_size(Pos2::new(rect.left() + 1.0, rect.bottom() - 2.0), Vec2::new(rect.width() - 2.0, 2.0)),
            0.0,
            unpressed_line,
        );
    }
    p.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(9.0),
        if pressed { pressed_ink } else { theme::TEXT_2 },
    );
    resp.clicked()
}

fn draw_segmented_meter(painter: &egui::Painter, rect: Rect, level: f32) {
    painter.rect_filled(rect, 1.0, Color32::from_rgb(0x0A, 0x0A, 0x0A));
    painter.rect_stroke(rect, 1.0, Stroke::new(1.0, theme::DIVIDER_SOFT), StrokeKind::Inside);
    let inner = rect.shrink(1.0);
    let segs = ((inner.height() / 4.0).floor() as usize).clamp(12, 48);
    let gap = 1.0;
    let seg_h = ((inner.height() - gap * (segs as f32 - 1.0)) / segs as f32).max(1.5);
    let active = (level.clamp(0.0, 1.0) * segs as f32).round() as usize;
    for i in 0..segs {
        let frac = (i + 1) as f32 / segs as f32;
        let col = if frac > 0.88 {
            theme::METER_HIGH
        } else if frac > 0.68 {
            theme::METER_MID
        } else {
            theme::METER_LOW
        };
        let y_bot = inner.bottom() - i as f32 * (seg_h + gap);
        let seg = Rect::from_min_max(Pos2::new(inner.left(), y_bot - seg_h), Pos2::new(inner.right(), y_bot));
        painter.rect_filled(seg, 0.5, if i < active { col } else { Color32::from_rgb(0x16, 0x16, 0x16) });
    }
}

fn draw_drop_zone(ui: &mut egui::Ui, mix: &mut ConsoleMixState, gig_mode: bool, w: f32, h: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, (h - 2.0).max(300.0)), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, theme::PANEL_DEEP);
    ui.painter().rect_stroke(rect, 0.0, Stroke::new(1.0, theme::BORDER), StrokeKind::Inside);

    ui.scope_builder(egui::UiBuilder::new().max_rect(rect.shrink(6.0)), |ui| {
        ui.vertical_centered(|ui| {
            ui.add_space((h * 0.35).max(40.0));
            ui.add_enabled_ui(!gig_mode, |ui| {
                let add_btn = egui::Button::new(RichText::new("+ Add Ch").size(10.5).strong().color(theme::TEXT))
                    .fill(theme::BLOCK)
                    .stroke(Stroke::new(1.0, theme::BORDER))
                    .corner_radius(2.0);
                if ui.add(add_btn).clicked() {
                    let next_deck = (mix.channels.len() % 4) as u8;
                    mix.add_channel(ChannelSource::DecksDeck { instance: 0, deck: next_deck });
                }
                ui.add_space(4.0);
                let bus_btn = egui::Button::new(RichText::new("+ Add Bus").size(9.5).color(theme::CYAN_TEXT))
                    .fill(theme::PANEL)
                    .stroke(Stroke::new(1.0, theme::BORDER))
                    .corner_radius(2.0);
                if ui.add(bus_btn).clicked() {
                    mix.add_bus("Zone / BT", BusOutputTarget::BluetoothSpeaker);
                }
            });
            ui.add_space(6.0);
            ui.label(RichText::new("Drop Input,\nDECKS Feed,\nBus or VST3").size(9.5).color(theme::MUTED));
            ui.add_space(4.0);
            ui.label(RichText::new("Up to 32 ch").size(8.5).color(theme::DIM));
        });
    });
}

#[allow(clippy::too_many_arguments)]
fn render_bottom_area(
    ui: &mut egui::Ui,
    store: &mut TelemetryStore,
    lighting: &mut LightingEngine,
    foh: &mut FohWorker,
    show_ctrl: &ShowControlEngine,
    audio: &ConsoleAudioEngine,
    ui_state: &mut ConsoleUiState,
    snap: &TelemetrySnapshot,
    bottom_h: f32,
) {
    let total_w = ui.available_width();
    let browser_w = 276.0;
    let rack_w = (total_w - browser_w - 6.0).max(320.0);

    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;

        // Bottom-Left: DSP & VST3 Browser
        egui::Frame::new()
            .fill(theme::PANEL)
            .stroke(Stroke::new(1.0, theme::DIVIDER))
            .inner_margin(egui::Margin::ZERO)
            .show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.set_width(browser_w);
                    ui.set_max_width(browser_w);
                    ui.set_height((bottom_h - 2.0).max(150.0));
                    ui.spacing_mut().item_spacing.y = 0.0;

                    draw_panel_header(ui, browser_w, |ui| {
                        ui.label(RichText::new("DSP & Plugins").size(10.0).strong().color(theme::BRIGHT));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 2.0;
                            if ui.add(egui::Button::new(RichText::new("Scan").size(8.5).color(theme::BLUE_TEXT)).fill(theme::BLOCK).corner_radius(2.0)).clicked() {
                                ui_state.mix.rescan_vst3_catalog();
                            }
                            for (flt, lbl) in [
                                (BrowserFilter::Clap, "CLAP"),
                                (BrowserFilter::Vst3, "VST3"),
                                (BrowserFilter::Dsp, "DSP"),
                                (BrowserFilter::All, "All"),
                            ] {
                                let active = ui_state.mix.browser_filter == flt;
                                if ui.selectable_label(active, RichText::new(lbl).size(8.5).color(if active { theme::BRIGHT } else { theme::MUTED })).clicked() {
                                    ui_state.mix.browser_filter = flt;
                                }
                            }
                        });
                    });

                    egui::ScrollArea::vertical()
                        .id_salt("console-browser-list")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 1.0;
                            let mut row_i = 0usize;
                            let filter = ui_state.mix.browser_filter;
                            if matches!(filter, BrowserFilter::All | BrowserFilter::Dsp) {
                                for &kind in DspDeviceKind::ALL_BUILTIN {
                                    let clicked = draw_browser_row(ui, kind.browser_label(), "DSP", 0, row_i);
                                    if clicked && !snap.gig_mode {
                                        ui_state.mix.insert_builtin_on_selected(kind);
                                    }
                                    row_i += 1;
                                }
                            }
                            if matches!(filter, BrowserFilter::All | BrowserFilter::Vst3 | BrowserFilter::Clap) {
                                let catalog = ui_state.mix.vst3_catalog.clone();
                                for entry in &catalog {
                                    let show = match (filter, entry.format) {
                                        (BrowserFilter::Vst3, PluginFormatKind::Clap) => false,
                                        (BrowserFilter::Clap, PluginFormatKind::Vst3) => false,
                                        _ => true,
                                    };
                                    if !show {
                                        continue;
                                    }
                                    let kind_tag = if entry.format == PluginFormatKind::Clap { 2 } else { 1 };
                                    let clicked = draw_browser_row(ui, &entry.name, entry.format.tag(), kind_tag, row_i);
                                    if clicked && !snap.gig_mode {
                                        ui_state.mix.insert_vst3_on_selected(entry);
                                    }
                                    row_i += 1;
                                }
                            }
                        });
                });
            });

        // Bottom-Right: Device Rack / Health & Flight Dumps / Guest QR / FOH Tabs
        egui::Frame::new()
            .fill(theme::PANEL)
            .stroke(Stroke::new(1.0, theme::DIVIDER))
            .inner_margin(egui::Margin::ZERO)
            .show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.set_width(rack_w);
                    ui.set_max_width(rack_w);
                    ui.set_height((bottom_h - 2.0).max(150.0));
                    ui.spacing_mut().item_spacing.y = 0.0;

                    if ui_state.mix.toggles.health && !ui_state.mix.toggles.device_rack {
                        ui_state.mix.bottom_tab = crate::console_mix::BottomRackTab::HealthAndDumps;
                    }

                    let sel_label = ui_state.mix.selected_label();
                    let latency_ms = selected_chain_latency(&ui_state.mix);
                    draw_panel_header(ui, rack_w, |ui| {
                        ui.label(RichText::new(&sel_label).size(10.0).strong().color(theme::BLUE_TEXT));
                        ui.label(RichText::new(format!("Chain ({latency_ms:.2} ms)")).size(9.5).color(theme::MUTED));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 3.0;
                            for &tab in crate::console_mix::BottomRackTab::ALL.iter().rev() {
                                let active = ui_state.mix.bottom_tab == tab;
                                let btn = egui::Button::new(
                                    RichText::new(tab.label())
                                        .size(9.0)
                                        .color(if active { theme::BRIGHT } else { theme::MUTED }),
                                )
                                .fill(if active { theme::BLUE_SOFT } else { theme::PANEL })
                                .stroke(Stroke::new(1.0, if active { theme::BLUE } else { theme::DIVIDER_SOFT }))
                                .corner_radius(2.0);
                                if ui.add(btn).clicked() {
                                    ui_state.mix.bottom_tab = tab;
                                    if let Some(idx) = match tab {
                                        crate::console_mix::BottomRackTab::HealthAndDumps => Some(0u8),
                                        crate::console_mix::BottomRackTab::ShowSync => Some(1u8),
                                        crate::console_mix::BottomRackTab::FohIo => Some(2u8),
                                        crate::console_mix::BottomRackTab::FohControl => Some(3u8),
                                        crate::console_mix::BottomRackTab::GuestQr => Some(4u8),
                                        crate::console_mix::BottomRackTab::DeviceRack => None,
                                    } {
                                        ui_state.bottom_tab = idx;
                                    }
                                }
                            }
                        });
                    });

                    let body_h = ui.available_height().max(110.0);
                    match ui_state.mix.bottom_tab {
                        crate::console_mix::BottomRackTab::DeviceRack => {
                            draw_device_rack_chain(ui, &mut ui_state.mix, audio, snap.gig_mode);
                        }
                        crate::console_mix::BottomRackTab::HealthAndDumps => {
                            let api_snap = snap.to_api_snapshot();
                            let half_w = ((rack_w - 8.0) * 0.5).max(160.0);
                            ui.horizontal_top(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                ui.allocate_ui(Vec2::new(half_w, body_h), |ui| {
                                    draw_health_panel_content(ui, snap, &api_snap, body_h);
                                });
                                ui.allocate_ui(Vec2::new(half_w, body_h), |ui| {
                                    ui_state.bottom_tab = 0;
                                    draw_right_bottom_content(ui, store, lighting, foh, show_ctrl, ui_state, snap);
                                });
                            });
                        }
                        crate::console_mix::BottomRackTab::GuestQr => {
                            let half_w = ((rack_w - 8.0) * 0.5).max(160.0);
                            ui.horizontal_top(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                ui.allocate_ui(Vec2::new(half_w, body_h), |ui| {
                                    draw_qr_multistem_portal(ui, &mut ui_state.mix, body_h);
                                });
                                ui.allocate_ui(Vec2::new(half_w, body_h), |ui| {
                                    ui_state.bottom_tab = 4;
                                    draw_right_bottom_content(ui, store, lighting, foh, show_ctrl, ui_state, snap);
                                });
                            });
                        }
                        _ => {
                            egui::Frame::new()
                                .fill(theme::PANEL_DEEP)
                                .inner_margin(egui::Margin::same(8))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.set_min_height((body_h - 16.0).max(90.0));
                                    draw_right_bottom_content(ui, store, lighting, foh, show_ctrl, ui_state, snap);
                                });
                        }
                    }
                });
            });
    });
}

fn draw_panel_header(ui: &mut egui::Ui, width: f32, add_contents: impl FnOnce(&mut egui::Ui)) {
    let inner_w = (width - 16.0).max(60.0);
    egui::Frame::new()
        .fill(theme::ROW)
        .stroke(Stroke::new(1.0, theme::DIVIDER))
        .inner_margin(egui::Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.set_width(inner_w);
            ui.set_max_width(inner_w);
            ui.set_height(20.0);
            ui.horizontal(add_contents);
        });
}

fn draw_browser_row(ui: &mut egui::Ui, label: &str, tag: &str, badge_kind: u8, idx: usize) -> bool {
    let bg = if idx % 2 == 0 { theme::ROW } else { theme::ROW_ALT };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 20.0), Sense::click());
    let p = ui.painter();
    p.rect_filled(rect, 0.0, if resp.hovered() { theme::BLOCK } else { bg });
    p.text(
        Pos2::new(rect.left() + 7.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(10.0),
        theme::TEXT,
    );
    let badge = Rect::from_center_size(Pos2::new(rect.right() - 20.0, rect.center().y), Vec2::new(32.0, 14.0));
    let (bf, bl, bi) = match badge_kind {
        1 => (theme::PURPLE_SOFT, theme::PURPLE, theme::PURPLE_TEXT),
        2 => (theme::GREEN_SOFT, theme::GREEN, theme::GREEN_TEXT),
        _ => (theme::CYAN_SOFT, theme::CYAN, theme::CYAN_TEXT),
    };
    p.rect_filled(badge, 2.0, bf);
    p.rect_stroke(badge, 2.0, Stroke::new(1.0, bl), StrokeKind::Inside);
    p.text(badge.center(), Align2::CENTER_CENTER, tag, FontId::proportional(8.0), bi);
    resp.clicked()
}

fn draw_device_rack_chain(ui: &mut egui::Ui, mix: &mut ConsoleMixState, audio: &ConsoleAudioEngine, gig_mode: bool) {
    let rack_h = ui.available_height().max(110.0);
    let (bg_r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), rack_h), Sense::hover());
    ui.painter().rect_filled(bg_r, 0.0, theme::PANEL_DEEP);

    let mut remove_idx: Option<usize> = None;
    let mut toggle_gui_msg: Option<String> = None;
    let sel_bus_idx = match mix.selected.normalized() {
        StripSelection::Bus(i) => Some(i),
        _ => None,
    };

    ui.scope_builder(egui::UiBuilder::new().max_rect(bg_r.shrink(6.0)), |ui| {
        egui::ScrollArea::horizontal()
            .id_salt("console-device-rack-hscroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if let Some(b_idx) = sel_bus_idx {
                        if let Some(bus) = mix.buses.get_mut(b_idx) {
                            draw_bus_sync_card(ui, bus, audio, rack_h - 14.0, gig_mode);
                            ui.label(RichText::new("›").size(14.0).strong().color(theme::MUTED));
                        }
                    }
                    let sel_norm = mix.selected.normalized();
                    let plugin_rack = &mut mix.plugin_rack;
                    let slots_opt: Option<&mut Vec<InsertSlot>> = match sel_norm {
                        StripSelection::Input(i) => mix.channels.get_mut(i).map(|c| &mut c.inserts),
                        StripSelection::Bus(i) => mix.buses.get_mut(i).map(|b| &mut b.inserts),
                        StripSelection::PaMaster => Some(&mut mix.pa_master.inserts),
                        StripSelection::StreamMaster => Some(&mut mix.stream_master.inserts),
                        StripSelection::InputZero => mix.channels.get_mut(0).map(|c| &mut c.inserts),
                    };
                    if let Some(slots) = slots_opt {
                        for (idx, slot) in slots.iter_mut().enumerate() {
                            if idx > 0 {
                                ui.label(RichText::new("›").size(14.0).strong().color(theme::MUTED));
                            }
                            let (rm, gui_msg) = draw_device_card(ui, slot, plugin_rack, rack_h - 14.0, gig_mode);
                            if rm {
                                remove_idx = Some(idx);
                            }
                            if let Some(m) = gui_msg {
                                toggle_gui_msg = Some(m);
                            }
                        }
                        if let Some(r_idx) = remove_idx {
                            let removed = slots.remove(r_idx);
                            let _ = plugin_rack.remove_slot(removed.id, gig_mode);
                        }
                    }

                    ui.label(RichText::new("›").size(14.0).strong().color(theme::MUTED));
                    let (drop_r, _) = ui.allocate_exact_size(Vec2::new(150.0, (rack_h - 14.0).max(100.0)), Sense::hover());
                    ui.painter().rect_stroke(drop_r, 2.0, Stroke::new(1.0, theme::BORDER), StrokeKind::Inside);
                    ui.painter().text(
                        drop_r.center(),
                        Align2::CENTER_CENTER,
                        "Click a DSP, VST3\nor CLAP in Browser\nto Append to Chain",
                        FontId::proportional(10.0),
                        theme::MUTED,
                    );
                });
            });
    });

    if let Some(msg) = toggle_gui_msg {
        mix.status_message = msg;
    }
}

fn draw_bus_sync_card(
    ui: &mut egui::Ui,
    bus: &mut ConsoleChannel,
    audio: &ConsoleAudioEngine,
    card_h: f32,
    gig_mode: bool,
) {
    egui::Frame::new()
        .fill(theme::PANEL)
        .stroke(Stroke::new(1.0, theme::BORDER))
        .corner_radius(2.0)
        .inner_margin(egui::Margin::ZERO)
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.set_width(236.0);
                ui.set_height(card_h.max(100.0));
                ui.spacing_mut().item_spacing.y = 4.0;
                let (hdr, _) = ui.allocate_exact_size(Vec2::new(236.0, 22.0), Sense::hover());
                ui.painter().rect_filled(hdr, 0.0, theme::ROW);
                ui.painter().rect_filled(Rect::from_min_size(hdr.min, Vec2::new(236.0, 2.0)), 0.0, theme::AMBER);
                ui.painter().text(Pos2::new(hdr.left() + 8.0, hdr.center().y), Align2::LEFT_CENTER, "Output Target & Delay Sync", FontId::proportional(10.0), theme::BRIGHT);

                ui.scope_builder(egui::UiBuilder::new().max_rect(Rect::from_min_size(Pos2::new(hdr.left() + 6.0, hdr.bottom() + 4.0), Vec2::new(224.0, card_h - 30.0))), |ui| {
                    ui.add_enabled_ui(!gig_mode, |ui| {
                        egui::ComboBox::from_id_salt((bus.id, "rack_out"))
                            .width(220.0)
                            .truncate()
                            .selected_text(RichText::new(bus.bus_output.label()).size(9.5))
                            .show_ui(ui, |ui| {
                                for &opt in BusOutputTarget::ALL {
                                    ui.selectable_value(&mut bus.bus_output, opt, opt.label());
                                }
                            });
                    });
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("BT / Room Delay:").size(9.0).color(theme::MUTED));
                        ui.add(egui::Slider::new(&mut bus.bus_delay_ms, 0.0..=1000.0).suffix(" ms"));
                    });
                    let detected_info = match bus.bus_output {
                        BusOutputTarget::VirtualMicCable => {
                            let cables = audio.detected_virtual_cables();
                            if let Some(first) = cables.first() {
                                format!("Detected: {}", first.name)
                            } else {
                                "Install SysVAD / VB-Cable (CABLE Input)".to_string()
                            }
                        }
                        BusOutputTarget::BluetoothSpeaker => {
                            let bt = audio.detected_bluetooth_outputs();
                            if let Some(first) = bt.first() {
                                format!("Detected BT: {}", first.name)
                            } else {
                                "Bluetooth render sink (+ ASRC sync)".to_string()
                            }
                        }
                        _ => if bus.bus_dest_detail.is_empty() {
                            "Routed to Masters".to_string()
                        } else {
                            bus.bus_dest_detail.clone()
                        },
                    };
                    ui.label(RichText::new(detected_info).size(9.0).color(theme::CYAN_TEXT));
                });
            });
        });
}

fn draw_qr_multistem_portal(ui: &mut egui::Ui, mix: &mut ConsoleMixState, body_h: f32) {
    let live = mix.qr_server.is_some();
    let url = mix
        .qr_server
        .as_ref()
        .map(|s| s.url())
        .unwrap_or_else(|| format!("http://{}:{}/", detect_local_lan_ipv4(), mix.qr_config.port));
    egui::Frame::new()
        .fill(theme::PANEL_DEEP)
        .stroke(Stroke::new(1.0, theme::DIVIDER))
        .inner_margin(egui::Margin::same(8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_min_height((body_h - 14.0).max(90.0));
            ui.horizontal_top(|ui| {
                // Scannable QR Code Matrix
                let matrix = combine_api::qr::encode_qr_matrix(url.as_bytes());
                let n = matrix.len().max(1);
                let qr_px = 112.0;
                let (qr_r, _) = ui.allocate_exact_size(Vec2::splat(qr_px), Sense::hover());
                ui.painter().rect_filled(qr_r, 2.0, Color32::WHITE);
                let cell = (qr_px - 8.0) / n as f32;
                for (r, row) in matrix.iter().enumerate() {
                    for (c, &dark) in row.iter().enumerate() {
                        if dark {
                            let mr = Rect::from_min_size(
                                Pos2::new(qr_r.left() + 4.0 + c as f32 * cell, qr_r.top() + 4.0 + r as f32 * cell),
                                Vec2::splat(cell.ceil()),
                            );
                            ui.painter().rect_filled(mr, 0.0, Color32::from_rgb(0x0F, 0x17, 0x2A));
                        }
                    }
                }

                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 3.0;
                    ui.horizontal(|ui| {
                        let btn = egui::Button::new(
                            RichText::new(if live { "Stop QR Web Stream" } else { "Start QR Multi-Stem Web" })
                                .size(9.5)
                                .strong()
                                .color(theme::BRIGHT),
                        )
                        .fill(if live { theme::RED_SOFT } else { theme::GREEN_SOFT })
                        .stroke(Stroke::new(1.0, if live { theme::RED } else { theme::GREEN }));
                        if ui.add(btn).clicked() {
                            mix.toggle_qr_server();
                        }
                        if let Some(ref srv) = mix.qr_server {
                            ui.label(RichText::new(format!("{} reqs", srv.requests_served())).monospace().size(9.0).color(theme::CYAN_TEXT));
                        }
                    });
                    ui.label(RichText::new(&url).monospace().size(9.0).color(theme::BLUE_TEXT));
                    egui::Frame::new()
                        .fill(theme::AMBER_SOFT)
                        .stroke(Stroke::new(1.0, theme::AMBER))
                        .inner_margin(egui::Margin::symmetric(5, 2))
                        .show(ui, |ui| {
                            ui.label(RichText::new(WIFI_LATENCY_NOTICE).size(8.5).color(theme::AMBER_TEXT));
                        });
                    ui.horizontal_wrapped(|ui| {
                        for el in &mut mix.qr_config.elements {
                            ui.checkbox(&mut el.enabled, RichText::new(&el.label).size(9.0));
                        }
                    });
                });
            });
        });
}

fn draw_device_card(
    ui: &mut egui::Ui,
    slot: &mut InsertSlot,
    plugin_rack: &mut crate::plugin_rack::ConsolePluginRack,
    card_h: f32,
    gig_mode: bool,
) -> (bool, Option<String>) {
    let mut remove = false;
    let mut gui_msg = None;
    let top_accent = if slot.is_vst3() {
        theme::PURPLE
    } else if slot.is_clap() {
        theme::GREEN
    } else {
        theme::CYAN
    };

    egui::Frame::new()
        .fill(theme::PANEL)
        .stroke(Stroke::new(1.0, theme::BORDER))
        .corner_radius(2.0)
        .inner_margin(egui::Margin::ZERO)
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.set_width(220.0);
                ui.set_height(card_h.max(100.0));
                ui.spacing_mut().item_spacing.y = 0.0;

                let (hdr, _) = ui.allocate_exact_size(Vec2::new(220.0, 22.0), Sense::hover());
                let p = ui.painter();
                p.rect_filled(hdr, 0.0, theme::ROW);
                p.rect_filled(Rect::from_min_size(hdr.min, Vec2::new(220.0, 2.0)), 0.0, top_accent);
                p.hline(hdr.x_range(), hdr.bottom(), Stroke::new(1.0, theme::DIVIDER));
                p.circle_filled(
                    Pos2::new(hdr.left() + 9.0, hdr.center().y + 1.0),
                    3.0,
                    if slot.enabled { theme::GREEN } else { theme::DIM },
                );
                p.text(
                    Pos2::new(hdr.left() + 17.0, hdr.center().y + 1.0),
                    Align2::LEFT_CENTER,
                    &slot.name,
                    FontId::proportional(10.0),
                    theme::BRIGHT,
                );

                ui.scope_builder(
                    egui::UiBuilder::new().max_rect(
                        Rect::from_min_size(Pos2::new(hdr.left() + 6.0, hdr.bottom() + 4.0), Vec2::new(208.0, card_h - 30.0)),
                    ),
                    |ui| {
                        ui.set_width(208.0);
                        ui.spacing_mut().item_spacing.y = 4.0;
                        match &mut slot.kind {
                            InsertKind::BuiltinDsp(DspDeviceKind::TrimAndColor) => {
                                let (cv, _) = ui.allocate_exact_size(Vec2::new(208.0, 48.0), Sense::hover());
                                ui.painter().rect_filled(cv, 2.0, theme::PANEL_DEEP);
                                ui.painter().rect_stroke(cv, 2.0, Stroke::new(1.0, theme::BORDER), StrokeKind::Inside);
                                let mut pts = Vec::with_capacity(16);
                                let drive = (slot.params.drive_pct / 100.0).clamp(0.0, 1.0);
                                for i in 0..16 {
                                    let t = i as f32 / 15.0;
                                    let shaped = (t * (1.0 + drive * 1.4)).tanh() / (1.0 + drive * 1.4).tanh();
                                    pts.push(Pos2::new(
                                        cv.left() + 6.0 + t * (cv.width() - 12.0),
                                        cv.bottom() - 6.0 - shaped * (cv.height() - 12.0),
                                    ));
                                }
                                ui.painter().add(egui::Shape::line(pts, Stroke::new(1.8, theme::CYAN_TEXT)));
                                ui.horizontal(|ui| {
                                    ui.add(egui::DragValue::new(&mut slot.params.trim_db).range(-24.0..=24.0).speed(0.1).suffix(" dB"));
                                    ui.add(egui::DragValue::new(&mut slot.params.drive_pct).range(0.0..=100.0).speed(0.5).suffix("%"));
                                    ui.add(egui::DragValue::new(&mut slot.params.mix_pct).range(0.0..=100.0).speed(1.0).suffix("%"));
                                });
                            }
                            InsertKind::BuiltinDsp(DspDeviceKind::ConsoleEq) => {
                                let (cv, _) = ui.allocate_exact_size(Vec2::new(208.0, 48.0), Sense::hover());
                                ui.painter().rect_filled(cv, 2.0, theme::PANEL_DEEP);
                                ui.painter().rect_stroke(cv, 2.0, Stroke::new(1.0, theme::BORDER), StrokeKind::Inside);
                                let mid_y = cv.center().y;
                                ui.painter().hline(cv.x_range(), mid_y, Stroke::new(1.0, theme::DIVIDER_SOFT));
                                let pts = [
                                    Pos2::new(cv.left() + 6.0, mid_y),
                                    Pos2::new(cv.left() + 52.0, mid_y - slot.params.eq_low_db * 1.2),
                                    Pos2::new(cv.center().x, mid_y - slot.params.eq_mid_db * 1.2),
                                    Pos2::new(cv.right() - 52.0, mid_y - slot.params.eq_high_db * 1.2),
                                    Pos2::new(cv.right() - 6.0, mid_y - slot.params.eq_high_db * 0.8),
                                ];
                                ui.painter().add(egui::Shape::line(pts.to_vec(), Stroke::new(1.8, theme::BLUE_TEXT)));
                                ui.horizontal(|ui| {
                                    ui.add(egui::DragValue::new(&mut slot.params.eq_low_db).range(-15.0..=15.0).speed(0.1).prefix("L "));
                                    ui.add(egui::DragValue::new(&mut slot.params.eq_mid_db).range(-15.0..=15.0).speed(0.1).prefix("M "));
                                    ui.add(egui::DragValue::new(&mut slot.params.eq_high_db).range(-15.0..=15.0).speed(0.1).prefix("H "));
                                });
                            }
                            InsertKind::BuiltinDsp(DspDeviceKind::Crossover) => {
                                let (cv, _) = ui.allocate_exact_size(Vec2::new(208.0, 40.0), Sense::hover());
                                ui.painter().rect_filled(cv, 2.0, theme::PANEL_DEEP);
                                ui.painter().rect_stroke(cv, 2.0, Stroke::new(1.0, theme::BORDER), StrokeKind::Inside);
                                ui.painter().line_segment(
                                    [Pos2::new(cv.left() + 6.0, cv.top() + 8.0), Pos2::new(cv.left() + 72.0, cv.bottom() - 8.0)],
                                    Stroke::new(1.5, theme::AMBER_TEXT),
                                );
                                ui.painter().line_segment(
                                    [Pos2::new(cv.left() + 56.0, cv.bottom() - 8.0), Pos2::new(cv.right() - 50.0, cv.top() + 8.0)],
                                    Stroke::new(1.5, theme::CYAN_TEXT),
                                );
                                ui.horizontal(|ui| {
                                    egui::ComboBox::from_id_salt((slot.id, "xov"))
                                        .width(86.0)
                                        .truncate()
                                        .selected_text(RichText::new(slot.params.xover_mode.label()).size(8.5))
                                        .show_ui(ui, |ui| {
                                            for &m in CrossoverBandMode::ALL {
                                                ui.selectable_value(&mut slot.params.xover_mode, m, m.label());
                                            }
                                        });
                                    ui.add(egui::DragValue::new(&mut slot.params.xover_low_hz).range(40.0..=500.0).speed(2.0).suffix("Hz"));
                                });
                            }
                            InsertKind::BuiltinDsp(_) => {
                                ui.label(RichText::new(format!("Combine DSP · {:.2} ms", slot.latency_ms())).size(9.5).color(theme::TEXT_2));
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("Ceil/Thresh").size(9.0).color(theme::MUTED));
                                    ui.add(egui::DragValue::new(&mut slot.params.comp_thresh_db).range(-40.0..=0.0).speed(0.2).suffix(" dB"));
                                });
                                ui.label(RichText::new(format!("GR: {:.1} dB", slot.params.gr_db)).monospace().size(9.5).color(theme::AMBER_TEXT));
                            }
                            InsertKind::Vst3Plugin { vendor, latency_ms, gui_open, path }
                            | InsertKind::ClapPlugin { vendor, latency_ms, gui_open, path } => {
                                let is_clap = path.to_ascii_lowercase().ends_with(".clap");
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(vendor.as_str()).size(9.5).color(theme::TEXT_2));
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        ui.label(RichText::new(format!("{latency_ms:.2} ms")).monospace().size(9.0).color(theme::MUTED));
                                    });
                                });
                                ui.label(RichText::new(format!("GR: {:.1} dB", slot.params.gr_db)).monospace().size(9.5).color(theme::AMBER_TEXT));
                                let gui_btn = egui::Button::new(
                                    RichText::new(if *gui_open {
                                        if is_clap { "Focus CLAP GUI" } else { "Focus VST GUI" }
                                    } else if is_clap {
                                        "Open CLAP GUI"
                                    } else {
                                        "Open VST GUI"
                                    })
                                    .size(9.5)
                                    .color(theme::BRIGHT),
                                )
                                .fill(if is_clap { theme::GREEN_SOFT } else { theme::PURPLE_SOFT })
                                .stroke(Stroke::new(1.0, if is_clap { theme::GREEN } else { theme::PURPLE }))
                                .corner_radius(2.0);
                                if ui.add_sized([ui.available_width(), 20.0], gui_btn).clicked() {
                                    match plugin_rack.toggle_editor(slot.id, &slot.name, path, is_clap, gig_mode) {
                                        Ok(opened) => {
                                            *gui_open = opened;
                                            gui_msg = Some(plugin_rack.last_status.clone());
                                        }
                                        Err(e) => {
                                            gui_msg = Some(e);
                                        }
                                    }
                                }
                            }
                        }

                        ui.horizontal(|ui| {
                            let byp_lbl = if slot.enabled { "Bypass" } else { "Enable" };
                            if ui.add(egui::Button::new(RichText::new(byp_lbl).size(9.0)).fill(theme::BLOCK).corner_radius(2.0)).clicked() {
                                slot.enabled = !slot.enabled;
                            }
                            ui.add_enabled_ui(!gig_mode, |ui| {
                                if ui.add(egui::Button::new(RichText::new("Remove").size(9.0).color(theme::RED_TEXT)).fill(theme::BLOCK).corner_radius(2.0)).clicked() {
                                    remove = true;
                                }
                            });
                        });
                    },
                );
            });
        });

    (remove, gui_msg)
}

fn render_status_bar(ui: &mut egui::Ui, mix: &ConsoleMixState, snap: &TelemetrySnapshot) {
    egui::Frame::new()
        .fill(theme::PANEL)
        .stroke(Stroke::new(1.0, theme::DIVIDER))
        .inner_margin(egui::Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new("(i)").size(9.5).strong().color(theme::MUTED));
                let conflicts = mix.double_sum_conflict_instances();
                if let Some(&inst) = conflicts.first() {
                    header_box(
                        ui,
                        &format!("DOUBLE-SUM GUARD: DECKS #{} Main Mix + Per-Deck both live", inst + 1),
                        true,
                        theme::AMBER_SOFT,
                        theme::AMBER,
                        theme::AMBER_TEXT,
                    );
                } else {
                    ui.label(RichText::new(&mix.status_message).size(10.0).color(theme::TEXT_2));
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let ok = !snap.overload.overloaded && snap.xruns == 0;
                    header_box(
                        ui,
                        if ok {
                            "ENGINE OK · 0 XRUNS".to_string()
                        } else {
                            format!("OVERLOADS {} · XRUNS {}", snap.overload.overload_count, snap.xruns)
                        }
                        .as_str(),
                        true,
                        if ok { theme::GREEN_SOFT } else { theme::RED_SOFT },
                        if ok { theme::GREEN } else { theme::RED },
                        if ok { theme::GREEN_TEXT } else { theme::RED_TEXT },
                    );
                    header_box(
                        ui,
                        &format!("Callback Busy: {:.1}%", snap.overload.busy_ratio * 100.0),
                        true,
                        theme::BLOCK,
                        theme::BORDER,
                        theme::TEXT,
                    );
                    header_box(
                        ui,
                        &mix.session_name,
                        true,
                        theme::BLOCK,
                        theme::BORDER,
                        theme::MUTED,
                    );
                    header_box(
                        ui,
                        &mix.selected_label(),
                        true,
                        theme::BLUE_SOFT,
                        theme::BLUE,
                        theme::BRIGHT,
                    );
                });
            });
        });
}

fn selected_chain_latency(mix: &ConsoleMixState) -> f32 {
    match mix.selected.normalized() {
        StripSelection::Input(i) => mix.channels.get(i).map(|c| c.total_latency_ms()).unwrap_or(0.0),
        StripSelection::Bus(i) => mix.buses.get(i).map(|b| b.total_latency_ms()).unwrap_or(0.0),
        StripSelection::PaMaster => mix.pa_master.total_latency_ms(),
        StripSelection::StreamMaster => mix.stream_master.total_latency_ms(),
        StripSelection::InputZero => 0.0,
    }
}

fn header_box(
    ui: &mut egui::Ui,
    text: &str,
    _border: bool,
    fill: Color32,
    stroke: Color32,
    ink: Color32,
) {
    egui::Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0, stroke))
        .corner_radius(2.0)
        .inner_margin(egui::Margin::symmetric(6, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(10.0).strong().color(ink));
        });
}

fn toggle_chip(ui: &mut egui::Ui, label: &str, state: &mut bool) {
    let btn = egui::Button::new(
        RichText::new(label)
            .size(9.5)
            .strong()
            .color(if *state { theme::BRIGHT } else { theme::MUTED }),
    )
    .fill(if *state { theme::BLUE_SOFT } else { theme::BLOCK })
    .stroke(Stroke::new(1.0, if *state { theme::BLUE } else { theme::BORDER }))
    .corner_radius(2.0);
    if ui.add(btn).clicked() {
        *state = !*state;
    }
}

fn small_toggle_btn(
    ui: &mut egui::Ui,
    label: &str,
    state: &mut bool,
    on_fill: Color32,
    on_stroke: Color32,
    on_ink: Color32,
) {
    let btn = egui::Button::new(
        RichText::new(label)
            .size(8.0)
            .strong()
            .color(if *state { on_ink } else { theme::MUTED }),
    )
    .fill(if *state { on_fill } else { theme::BLOCK })
    .stroke(Stroke::new(1.0, if *state { on_stroke } else { theme::BORDER }))
    .corner_radius(2.0);
    if ui.add_sized([22.0, 15.0], btn).clicked() {
        *state = !*state;
    }
}

/// DECKS-style matte charcoal rotary knob (`#3C3C3C` body, `#474747` ring, `#B8B8B8` arc, `#D9D9D9` pointer).
fn draw_decks_knob(
    ui: &mut egui::Ui,
    diameter: f32,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    default_val: f32,
    caption: &str,
    readout: &str,
) {
    ui.vertical_centered(|ui| {
        ui.spacing_mut().item_spacing.y = 0.5;
        let (rect, resp) = ui.allocate_exact_size(Vec2::splat(diameter), Sense::click_and_drag());
        let min = *range.start();
        let max = *range.end();
        if resp.double_clicked() {
            *value = default_val;
        } else if resp.dragged() {
            let delta = -resp.drag_delta().y / 90.0;
            *value = (*value + delta * (max - min)).clamp(min, max);
        }
        let norm = ((*value - min) / (max - min).max(1e-5)).clamp(0.0, 1.0);
        let p = ui.painter();
        let c = rect.center();
        let r = diameter * 0.44;
        p.circle_filled(c, r, theme::KNOB_BODY);
        p.circle_stroke(c, r, Stroke::new(1.2, theme::KNOB_RING));

        // Arc from 225 deg to -45 deg (clockwise)
        let start_a = std::f32::consts::PI * 0.75;
        let sweep = std::f32::consts::PI * 1.5 * norm;
        let steps = 16;
        if norm > 0.01 {
            let mut pts = Vec::with_capacity(steps + 1);
            for i in 0..=steps {
                let a = start_a + sweep * (i as f32 / steps as f32);
                pts.push(Pos2::new(c.x + a.cos() * (r - 1.5), c.y + a.sin() * (r - 1.5)));
            }
            p.add(egui::Shape::line(pts, Stroke::new(1.8, theme::KNOB_ARC)));
        }
        let ptr_a = start_a + sweep;
        p.line_segment(
            [c, Pos2::new(c.x + ptr_a.cos() * (r - 2.0), c.y + ptr_a.sin() * (r - 2.0))],
            Stroke::new(1.6, theme::KNOB_PTR),
        );

        if !readout.is_empty() {
            ui.label(RichText::new(readout).monospace().size(8.5).color(theme::TEXT));
        }
        ui.label(RichText::new(caption).size(8.0).color(theme::MUTED));
    });
}

fn fader_db_to_norm(db: f32) -> f32 {
    if !db.is_finite() || db <= -79.5 {
        0.0
    } else {
        ((db + 60.0) / 70.0).clamp(0.0, 1.0)
    }
}

fn norm_to_fader_db(norm: f32) -> f32 {
    let n = norm.clamp(0.0, 1.0);
    if n <= 0.01 {
        -80.0
    } else {
        (n * 70.0 - 60.0).clamp(-60.0, 10.0)
    }
}

fn format_hms(secs: u64) -> String {
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    format!("{h:02}:{m:02}:{s:02}")
}
