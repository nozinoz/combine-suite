//! Interactive UI renderers for Show Control, Show Recorder, and Timecode & Bridges workspaces.

use crate::audio_io::ConsoleAudioEngine;
use crate::broadcast::{
    default_broadcast_config_path, BroadcastWorker, StreamPlatform, VideoPixelFormat,
};
use crate::foh_calibration::{
    FohCalibrationEngine, RtaReferenceTarget, SoundcheckAbSlot, VoiceEnhancePreset,
    MAX_FEEDBACK_NOTCHES, RTA_BAND_COUNT, RTA_BAND_FREQS_HZ,
};
use crate::lighting::LightingEngine;
use crate::show_control::{
    BridgeTransportMode, FailoverSource, MidiDirection, ShowControlEngine, TimecodeInputSource,
    TimecodeToolMode,
};
use crate::show_recorder::{ChapterKind, RecorderConfig, ShowRecorderEngine};
use crate::telemetry::{TelemetrySnapshot, TelemetryStore};
use crate::ui::{
    draw_peak_meter_horiz, draw_peak_meter_horiz_dbfs, kv_badge, pill, ConsoleUiState,
    ShowInspectorTab, ACCENT_BLUE, AUDIOLINK_CYAN, BG, DANGER_FILL, DANGER_LINE, DANGER_RED,
    DIVIDER, GOLD, INFO_FILL, INFO_LINE, MUTED, OK_FILL, OK_GREEN, OK_LINE, PANEL, PANEL_RAISE,
    STEM_PURPLE, TEXT, TEXT_2, WARN_AMBER, WARN_FILL, WARN_LINE,
};
use combine_engine::console_protocols::ConsoleProtocol;
use combine_engine::dlive_midi::{DliveMessage, DliveTarget};
use combine_engine::show_automation::{AutomationTarget, CueEvent, CueKind, ShowMode, SnapMode};
use combine_engine::timecode::{LtcLockState, Timecode, TimecodeRate};
use eframe::egui::{self, Color32, FontId, Pos2, Rect, RichText, Stroke, StrokeKind, Vec2};
use std::net::SocketAddr;
use std::path::PathBuf;

pub fn render_show_control(
    ui: &mut egui::Ui,
    ctrl: &mut ShowControlEngine,
    lighting: &mut LightingEngine,
    ui_state: &mut ConsoleUiState,
) {
    let tc = ctrl.current_timecode();
    let conformed = ctrl.is_console_conformed();
    let desired = ctrl.desired_state_at_playhead();

    // Header bar: Edit | Show Mode, Timecode lock, Chase, Conform, Panic
    egui::Frame::new()
        .fill(PANEL)
        .stroke(Stroke::new(1.0, DIVIDER))
        .corner_radius(4.0)
        .inner_margin(egui::Margin::symmetric(10, 7))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let is_edit = ctrl.project.mode == ShowMode::Edit;
                if ui
                    .selectable_label(is_edit, RichText::new("Edit").strong().size(12.0))
                    .clicked()
                {
                    ctrl.project.set_mode(ShowMode::Edit);
                }
                if ui
                    .selectable_label(!is_edit, RichText::new("Show Mode").strong().size(12.0))
                    .clicked()
                {
                    ctrl.project.set_mode(ShowMode::Show);
                }
                ui.separator();
                pill(
                    ui,
                    &format!("LTC · {tc} · {}", ctrl.project.rate.label()),
                    INFO_FILL,
                    INFO_LINE,
                    AUDIOLINK_CYAN,
                );
                if ctrl.chase_enabled && conformed {
                    pill(ui, "Chase on — console matches", OK_FILL, OK_LINE, OK_GREEN);
                } else if ctrl.chase_enabled {
                    pill(ui, "Chase on — diff pending", WARN_FILL, WARN_LINE, WARN_AMBER);
                } else {
                    pill(ui, "Chase paused", PANEL_RAISE, DIVIDER, MUTED);
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let panic_btn = egui::Button::new(
                        RichText::new("PANIC")
                            .strong()
                            .size(12.0)
                            .color(Color32::WHITE),
                    )
                    .min_size(Vec2::new(78.0, 26.0))
                    .fill(Color32::from_rgb(0xB9, 0x1C, 0x1C))
                    .stroke(Stroke::new(1.5, Color32::from_rgb(0xF8, 0x71, 0x71)))
                    .corner_radius(4.0);
                    if ui.add(panic_btn).clicked() {
                        ctrl.trigger_panic();
                    }
                    if ui.button("Conform Console").clicked() {
                        ctrl.conform_console();
                    }
                    if ui
                        .selectable_label(ctrl.chase_enabled, RichText::new("CHASE").strong())
                        .clicked()
                    {
                        ctrl.chase_enabled = !ctrl.chase_enabled;
                    }
                });
            });
        });

    // Toolbar: SNAP, playhead scrub, quick insert
    egui::Frame::new()
        .fill(PANEL)
        .stroke(Stroke::new(1.0, DIVIDER))
        .corner_radius(4.0)
        .inner_margin(egui::Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new("SNAP").size(10.5).color(MUTED));
                let snaps = [
                    ("Off", SnapMode::Off),
                    ("Frame", SnapMode::Frame),
                    ("0.5s", SnapMode::HalfSecond),
                    ("1s", SnapMode::Second),
                    ("120 BPM", SnapMode::Beat { bpm_milli: 120_000 }),
                ];
                for (lbl, mode) in snaps {
                    let active = ctrl.project.snap == mode;
                    if ui.selectable_label(active, RichText::new(lbl).size(11.0)).clicked() {
                        ctrl.project.snap = mode;
                    }
                }
                ui.separator();
                ui.label(RichText::new("Playhead").size(10.5).color(MUTED));
                let mut frame_f = ctrl.playhead_frame as f64;
                let max_frames = (ctrl.ref_duration_secs * ctrl.project.rate.exact_fps()).max(6_000.0);
                if ui
                    .add(egui::Slider::new(&mut frame_f, 0.0..=max_frames).show_value(false))
                    .changed()
                {
                    ctrl.step_to_frame(frame_f.round() as u64);
                }
                ui.separator();
                ui.add_enabled_ui(ctrl.project.can_edit(), |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut ui_state.show_cue_name)
                            .desired_width(110.0)
                            .hint_text("Cue label"),
                    );
                    let mut sc = ui_state.show_scene_num as i32;
                    ui.add(egui::DragValue::new(&mut sc).range(1..=500).prefix("Sc "));
                    ui_state.show_scene_num = sc.clamp(1, 500) as u16;
                    if ui.button("+ Scene Cue").clicked() {
                        let next_id = ctrl.project.cues.iter().map(|c| c.id).max().unwrap_or(0) + 1;
                        let name = if ui_state.show_cue_name.trim().is_empty() {
                            format!("Scene {:03}", ui_state.show_scene_num)
                        } else {
                            ui_state.show_cue_name.trim().to_string()
                        };
                        let _ = ctrl.project.try_add_cue(CueEvent {
                            id: next_id,
                            frame: ctrl.playhead_frame,
                            name,
                            kind: CueKind::Scene {
                                scene_number: ui_state.show_scene_num,
                            },
                            enabled: true,
                        });
                    }
                });
            });
        });

    // Main split: Left Timeline Lanes + Right GO & 3-Tab Inspector, plus pinned footer status strip
    let avail = ui.available_rect_before_wrap();
    let gap = 8.0;
    let footer_h = 34.0;
    let split_h = (avail.height() - footer_h - gap).max(260.0);
    let right_w = 370.0;
    let left_w = (avail.width() - right_w - gap).max(400.0);
    let left_rect = Rect::from_min_size(avail.min, Vec2::new(left_w, split_h));
    let right_rect = Rect::from_min_size(
        Pos2::new(left_rect.right() + gap, avail.top()),
        Vec2::new(right_w, split_h),
    );
    let footer_rect = Rect::from_min_size(
        Pos2::new(avail.left(), left_rect.bottom() + gap),
        Vec2::new(avail.width(), footer_h),
    );

    ui.scope_builder(egui::UiBuilder::new().max_rect(left_rect), |ui| {
        egui::Frame::new()
            .fill(PANEL)
            .stroke(Stroke::new(1.0, DIVIDER))
            .corner_radius(4.0)
            .inner_margin(egui::Margin::same(10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.set_min_height((split_h - 22.0).max(200.0));

                let max_frames =
                    (ctrl.ref_duration_secs * ctrl.project.rate.exact_fps()).max(6_000.0) as f32;
                let playhead_frac = (ctrl.playhead_frame as f32 / max_frames).clamp(0.0, 1.0);

                // 1. REFERENCE AUDIO lane
                ui.horizontal(|ui| {
                    ui.label(RichText::new("REFERENCE AUDIO").size(11.0).strong().color(TEXT));
                    ui.label(
                        RichText::new(
                            ctrl.ref_audio_name
                                .as_deref()
                                .unwrap_or("No reference file"),
                        )
                        .size(11.0)
                        .color(MUTED),
                    );
                });
                let (wave_rect, _) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width(), 64.0),
                    egui::Sense::hover(),
                );
                draw_waveform_lane(
                    ui.painter(),
                    wave_rect,
                    &ctrl.ref_wave_peaks,
                    &ctrl.ref_wave_colors,
                    playhead_frac,
                );

                // 2. CHAPTERS & SCENES lane
                ui.add_space(6.0);
                ui.label(RichText::new("SCENES & CHAPTERS").size(11.0).strong().color(TEXT));
                let (cue_rect, _) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width(), 58.0),
                    egui::Sense::hover(),
                );
                ui.painter().rect_filled(cue_rect, 3.0, BG);
                ui.painter().rect_stroke(
                    cue_rect,
                    3.0,
                    Stroke::new(1.0, DIVIDER),
                    StrokeKind::Inside,
                );
                let px = cue_rect.left() + playhead_frac * cue_rect.width();
                let chapter_band_top = cue_rect.top() + 16.0;
                for ch in &ctrl.project.chapters {
                    let frac = (ch.start_frame as f32 / max_frames).clamp(0.0, 1.0);
                    let x = cue_rect.left() + frac * cue_rect.width();
                    let col = Color32::from_rgb(ch.color_rgb[0], ch.color_rgb[1], ch.color_rgb[2]);
                    ui.painter()
                        .vline(x, chapter_band_top..=cue_rect.bottom(), Stroke::new(1.5, col));
                    ui.painter().text(
                        Pos2::new(x + 4.0, cue_rect.top() + 8.0),
                        egui::Align2::LEFT_CENTER,
                        &ch.name,
                        FontId::proportional(9.5),
                        col,
                    );
                }
                // Draw playhead line below the chapter label band so chapter names are never cut through
                ui.painter()
                    .vline(px, chapter_band_top..=cue_rect.bottom(), Stroke::new(1.5, GOLD));
                for (idx, cue) in ctrl.project.cues.iter().enumerate() {
                    let frac = (cue.frame as f32 / max_frames).clamp(0.0, 1.0);
                    let x = cue_rect.left() + frac * cue_rect.width();
                    let col = match cue.kind {
                        CueKind::Scene { .. } => GOLD,
                        CueKind::Mute { .. } => DANGER_RED,
                        CueKind::HpfEnable { .. } => AUDIOLINK_CYAN,
                        CueKind::Action { .. } => STEM_PURPLE,
                    };
                    let y_off = if idx % 2 == 0 {
                        cue_rect.bottom() - 18.0
                    } else {
                        cue_rect.top() + 18.0
                    };
                    let short_name: String = if cue.name.chars().count() > 24 {
                        format!("{}\u{2026}", cue.name.chars().take(23).collect::<String>())
                    } else {
                        cue.name.clone()
                    };
                    let text_w = ui.fonts_mut(|f| {
                        f.layout_no_wrap(short_name.clone(), FontId::proportional(8.5), col)
                            .rect
                            .width()
                    });
                    let pill_w = (text_w + 12.0).clamp(54.0, 148.0);
                    let pill_r = Rect::from_min_size(
                        Pos2::new(
                            (x + 6.0).clamp(cue_rect.left() + 4.0, (cue_rect.right() - pill_w - 4.0).max(cue_rect.left() + 4.0)),
                            y_off,
                        ),
                        Vec2::new(pill_w, 14.5),
                    );
                    let solid_bg = Color32::from_rgb(
                        (18u16 + (col.r() as u16) / 6).min(255) as u8,
                        (22u16 + (col.g() as u16) / 6).min(255) as u8,
                        (30u16 + (col.b() as u16) / 6).min(255) as u8,
                    );
                    ui.painter().rect_filled(pill_r, 2.5, solid_bg);
                    ui.painter().rect_stroke(
                        pill_r,
                        2.5,
                        Stroke::new(1.0, col.gamma_multiply(0.8)),
                        StrokeKind::Inside,
                    );
                    ui.painter().text(
                        pill_r.center(),
                        egui::Align2::CENTER_CENTER,
                        &short_name,
                        FontId::proportional(8.5),
                        col,
                    );
                }
                // Draw subtle playhead notch above cues so playhead time stays visible without cutting through labels
                ui.painter().rect_filled(
                    Rect::from_center_size(Pos2::new(px, cue_rect.top() + 3.0), Vec2::new(5.0, 6.0)),
                    1.0,
                    GOLD,
                );

                // 3. CONSOLE AUTOMATION LANES
                ui.add_space(6.0);
                ui.label(RichText::new("CONSOLE AUTOMATION LANES").size(11.0).strong().color(TEXT));
                egui::ScrollArea::vertical()
                    .id_salt("show-ctrl-lanes")
                    .show(ui, |ui| {
                        for (idx, lane) in ctrl.project.lanes.iter().enumerate() {
                            let val = lane.evaluate_at(ctrl.playhead_frame);
                            ui.horizontal(|ui| {
                                let sel = ctrl.selected_lane_idx == idx;
                                if ui
                                    .selectable_label(
                                        sel,
                                        RichText::new(&lane.name).size(11.0).color(TEXT),
                                    )
                                    .clicked()
                                {
                                    ctrl.selected_lane_idx = idx;
                                }
                                if lane.armed {
                                    pill(ui, "ARM", OK_FILL, OK_LINE, OK_GREEN);
                                } else {
                                    pill(ui, "DISARM", PANEL_RAISE, DIVIDER, MUTED);
                                }
                                if let Some(v) = val {
                                    let unit = match lane.target {
                                        AutomationTarget::Fader(_)
                                        | AutomationTarget::SendLevel { .. } => " dB",
                                        AutomationTarget::HpfFreq(_) => " Hz",
                                    };
                                    ui.label(
                                        RichText::new(format!("{v:.1}{unit}"))
                                            .monospace()
                                            .size(11.0)
                                            .color(ACCENT_BLUE),
                                    );
                                }
                            });
                            let (lr, _) = ui.allocate_exact_size(
                                Vec2::new(ui.available_width(), 38.0),
                                egui::Sense::hover(),
                            );
                            draw_automation_lane(ui.painter(), lr, lane, max_frames, playhead_frac);
                            ui.add_space(4.0);
                        }
                    });
            });
    });

    ui.scope_builder(egui::UiBuilder::new().max_rect(right_rect), |ui| {
        egui::Frame::new()
            .fill(PANEL)
            .stroke(Stroke::new(1.0, DIVIDER))
            .corner_radius(4.0)
            .inner_margin(egui::Margin::same(10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.set_min_height((split_h - 22.0).max(200.0));

                // Top Priority Block: Next / Then Cue Preview + High-Contrast GO / Next Cue Trigger
                let next_cue_info = ctrl
                    .next_cue()
                    .map(|(idx, c)| (idx, c.name.clone(), c.frame));
                let then_cue_info = next_cue_info.as_ref().and_then(|(_, _, nf)| {
                    ctrl.project
                        .cues
                        .iter()
                        .filter(|c| c.enabled && c.frame > *nf)
                        .min_by_key(|c| c.frame)
                        .map(|c| (c.name.clone(), c.frame))
                });

                egui::Frame::new()
                    .fill(PANEL_RAISE)
                    .stroke(Stroke::new(
                        1.0,
                        if next_cue_info.is_some() {
                            OK_LINE
                        } else {
                            DIVIDER
                        },
                    ))
                    .corner_radius(4.0)
                    .inner_margin(egui::Margin::same(9))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("CUE LIST · NEXT / GO")
                                    .size(11.0)
                                    .strong()
                                    .color(GOLD),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let total = ctrl.project.cues.len();
                                    let label = match &next_cue_info {
                                        Some((idx, _, _)) => format!("Cue {} / {total}", idx + 1),
                                        None => format!("{total} cues · End"),
                                    };
                                    ui.label(
                                        RichText::new(label)
                                            .monospace()
                                            .size(10.0)
                                            .color(MUTED),
                                    );
                                },
                            );
                        });
                        ui.add_space(3.0);
                        match &next_cue_info {
                            Some((_, name, frame)) => {
                                let tc_str = Timecode::from_total_frames(*frame, ctrl.project.rate);
                                ui.horizontal(|ui| {
                                    pill(ui, "NEXT", INFO_FILL, INFO_LINE, ACCENT_BLUE);
                                    ui.label(
                                        RichText::new(format!("{name}  ({tc_str})"))
                                            .size(12.0)
                                            .strong()
                                            .color(TEXT),
                                    );
                                });
                            }
                            None => {
                                ui.label(
                                    RichText::new("NEXT: End of cue list")
                                        .size(11.5)
                                        .color(MUTED),
                                );
                            }
                        }
                        let then_txt = then_cue_info
                            .as_ref()
                            .map(|(name, frame)| {
                                format!(
                                    "THEN: {} ({})",
                                    name,
                                    Timecode::from_total_frames(*frame, ctrl.project.rate)
                                )
                            })
                            .unwrap_or_else(|| "THEN: —".to_string());
                        ui.label(RichText::new(then_txt).monospace().size(10.0).color(TEXT_2));
                        ui.add_space(6.0);

                        let has_next = next_cue_info.is_some();
                        let go_btn = egui::Button::new(
                            RichText::new(if has_next {
                                "GO  ·  NEXT CUE"
                            } else {
                                "GO  ·  END OF SHOW"
                            })
                            .size(13.5)
                            .strong()
                            .color(if has_next { Color32::WHITE } else { MUTED }),
                        )
                        .min_size(Vec2::new(ui.available_width(), 34.0))
                        .fill(if has_next {
                            Color32::from_rgb(0x1B, 0x5E, 0x3A)
                        } else {
                            BG
                        })
                        .stroke(Stroke::new(
                            1.5,
                            if has_next { OK_GREEN } else { DIVIDER },
                        ))
                        .corner_radius(4.0);
                        if ui.add_enabled(has_next, go_btn).clicked() {
                            ctrl.trigger_next_cue();
                        }
                    });

                ui.add_space(6.0);

                // 3-Tab Inspector Bar: Cues & Chase | DMX & Pilot-Tone | Stage Link
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    for &tab in ShowInspectorTab::ALL {
                        let active = ui_state.show_inspector_tab == tab;
                        let btn = egui::Button::new(
                            RichText::new(tab.label())
                                .size(11.0)
                                .strong()
                                .color(if active { TEXT } else { MUTED }),
                        )
                        .fill(if active { INFO_FILL } else { PANEL_RAISE })
                        .stroke(Stroke::new(
                            1.0,
                            if active { ACCENT_BLUE } else { DIVIDER },
                        ))
                        .corner_radius(3.0);
                        if ui.add(btn).clicked() {
                            ui_state.show_inspector_tab = tab;
                        }
                    }
                });
                ui.separator();

                match ui_state.show_inspector_tab {
                    ShowInspectorTab::CuesAndChase => {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("CUE LIST").size(11.0).strong().color(TEXT));
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(
                                        RichText::new("Click cue to jump")
                                            .size(10.0)
                                            .color(MUTED),
                                    );
                                },
                            );
                        });
                        ui.add_space(3.0);

                        let list_h = (ui.available_height() - 126.0).clamp(120.0, 320.0);
                        let mut jump_to = None;
                        egui::Frame::new()
                            .fill(BG)
                            .stroke(Stroke::new(1.0, DIVIDER))
                            .corner_radius(3.0)
                            .inner_margin(egui::Margin::same(6))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                egui::ScrollArea::vertical()
                                    .id_salt("show-cue-list-scroll")
                                    .max_height(list_h)
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        for (idx, cue) in ctrl.project.cues.iter().enumerate() {
                                            let selected = ctrl.selected_cue_idx == Some(idx);
                                            let is_next = next_cue_info
                                                .as_ref()
                                                .is_some_and(|(ni, _, _)| *ni == idx);
                                            let tc_str = Timecode::from_total_frames(
                                                cue.frame,
                                                ctrl.project.rate,
                                            );
                                            let (tag, tag_col) = match cue.kind {
                                                CueKind::Scene { .. } => ("SCN", GOLD),
                                                CueKind::Mute { .. } => ("MUTE", DANGER_RED),
                                                CueKind::HpfEnable { .. } => ("HPF", AUDIOLINK_CYAN),
                                                CueKind::Action { .. } => ("ACT", STEM_PURPLE),
                                            };
                                            let prefix = if is_next { "> " } else { "  " };
                                            let row = format!(
                                                "{prefix}{tc_str}  [{tag}]  {}",
                                                cue.name
                                            );
                                            let text_col = if selected {
                                                TEXT
                                            } else if is_next {
                                                OK_GREEN
                                            } else {
                                                TEXT_2
                                            };
                                            if ui
                                                .selectable_label(
                                                    selected,
                                                    RichText::new(row)
                                                        .monospace()
                                                        .size(11.0)
                                                        .color(text_col),
                                                )
                                                .clicked()
                                            {
                                                ctrl.selected_cue_idx = Some(idx);
                                                jump_to = Some(cue.frame);
                                            }
                                            let _ = tag_col;
                                        }
                                    });
                            });
                        if let Some(f) = jump_to {
                            ctrl.step_to_frame(f);
                        }

                        ui.add_space(6.0);
                        ui.separator();
                        ui.label(
                            RichText::new("CHASE TARGET STATE")
                                .size(11.0)
                                .strong()
                                .color(TEXT),
                        );
                        ui.add_space(2.0);
                        kv_badge(
                            ui,
                            "ACTIVE SCENE",
                            &desired
                                .active_scene
                                .map_or_else(|| "—".into(), |s| format!("{s:03}")),
                            GOLD,
                        );
                        kv_badge(
                            ui,
                            "ACTIVE CHAPTER",
                            &desired
                                .active_chapter
                                .and_then(|id| ctrl.project.chapters.iter().find(|c| c.id == id))
                                .map_or_else(|| "—".into(), |c| c.name.clone()),
                            TEXT_2,
                        );
                        kv_badge(
                            ui,
                            "FADERS / MUTES",
                            &format!("{} / {}", desired.faders.len(), desired.mutes.len()),
                            ACCENT_BLUE,
                        );
                        kv_badge(
                            ui,
                            "CONSOLE SYNC",
                            if !ctrl.chase_enabled {
                                "CHASE PAUSED"
                            } else if conformed {
                                "MATCHED"
                            } else {
                                "DIFF PENDING"
                            },
                            if !ctrl.chase_enabled {
                                MUTED
                            } else if conformed {
                                OK_GREEN
                            } else {
                                WARN_AMBER
                            },
                        );
                    }
                    ShowInspectorTab::DmxAndPilotTone => {
                        egui::ScrollArea::vertical()
                            .id_salt("show-dmx-pilot-scroll")
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new("DMX LIGHTING")
                                            .size(11.0)
                                            .strong()
                                            .color(TEXT),
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            ui.checkbox(&mut lighting.config.sacn_enabled, "sACN");
                                            ui.checkbox(
                                                &mut lighting.config.artnet_enabled,
                                                "Art-Net",
                                            );
                                            ui.checkbox(&mut lighting.config.enabled, "On");
                                        },
                                    );
                                });
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new(format!(
                                        "Art-Net U{} → {}  ·  sACN U{} → {}",
                                        lighting.config.artnet_universe,
                                        lighting.config.artnet_target,
                                        lighting.config.sacn_universe,
                                        lighting.config.sacn_target
                                    ))
                                    .monospace()
                                    .size(10.0)
                                    .color(MUTED),
                                );
                                let dmx = lighting.stats.last_dmx_preview;
                                ui.add_space(4.0);
                                egui::Frame::new()
                                    .fill(BG)
                                    .stroke(Stroke::new(1.0, DIVIDER))
                                    .corner_radius(3.0)
                                    .inner_margin(egui::Margin::same(8))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        ui.label(
                                            RichText::new(format!(
                                                "Mst:{}  Beat:{}  Stems:{}  Sc:{}  TC:{:02}:{:02}",
                                                dmx[0], dmx[4], dmx[5], dmx[6], dmx[7], dmx[8]
                                            ))
                                            .monospace()
                                            .size(11.0)
                                            .color(AUDIOLINK_CYAN),
                                        );
                                        ui.label(
                                            RichText::new(format!(
                                                "TX Packets: Art-Net {}  ·  sACN {}",
                                                lighting.stats.artnet_packets_sent,
                                                lighting.stats.sacn_packets_sent
                                            ))
                                            .monospace()
                                            .size(10.0)
                                            .color(TEXT_2),
                                        );
                                    });
                                if let Some(ref err) = lighting.stats.last_error {
                                    ui.add_space(3.0);
                                    ui.label(
                                        RichText::new(format!("DMX Fault: {err}"))
                                            .size(10.5)
                                            .color(DANGER_RED),
                                    );
                                }

                                ui.add_space(8.0);
                                ui.separator();
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new("PILOT-TONE FAILOVER")
                                            .size(11.0)
                                            .strong()
                                            .color(TEXT),
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| match ctrl.pilot_failover.state.active_source {
                                            FailoverSource::Main => {
                                                pill(ui, "MAIN", OK_FILL, OK_LINE, OK_GREEN)
                                            }
                                            FailoverSource::Backup => pill(
                                                ui,
                                                "BACKUP",
                                                DANGER_FILL,
                                                DANGER_LINE,
                                                DANGER_RED,
                                            ),
                                        },
                                    );
                                });
                                ui.add_space(4.0);
                                ui.horizontal(|ui| {
                                    ui.checkbox(&mut ctrl.pilot_failover.config.enabled, "Armed");
                                    if ui.button("Test Dropout").clicked() {
                                        let _ = ctrl.simulate_pilot_dropout();
                                    }
                                    if ui.button("Reset Main").clicked() {
                                        let _ = ctrl.reset_pilot_to_main();
                                    }
                                });
                                ui.add_space(3.0);
                                ui.label(
                                    RichText::new(&ctrl.pilot_failover.state.last_event)
                                        .size(10.5)
                                        .color(TEXT_2),
                                );
                            });
                    }
                    ShowInspectorTab::StageLink => {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("STAGE LINK PERFORMERS")
                                    .size(11.0)
                                    .strong()
                                    .color(TEXT),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(
                                        RichText::new(format!(
                                            "{} online · RX {}",
                                            ctrl.stage_link.performers.len(),
                                            ctrl.stage_link.packets_rx
                                        ))
                                        .monospace()
                                        .size(10.0)
                                        .color(AUDIOLINK_CYAN),
                                    );
                                },
                            );
                        });
                        ui.horizontal(|ui| {
                            let mut enabled = ctrl.stage_link.enabled;
                            if ui.checkbox(&mut enabled, "Listen CLNK UDP").changed() {
                                ctrl.stage_link.set_enabled(enabled);
                            }
                            ui.label(
                                RichText::new(&ctrl.stage_link.listen_addr)
                                    .monospace()
                                    .size(10.0)
                                    .color(MUTED),
                            );
                        });
                        if let Some(ref err) = ctrl.stage_link.last_error {
                            ui.label(
                                RichText::new(format!("Stage Link Fault: {err}"))
                                    .size(10.5)
                                    .color(DANGER_RED),
                            );
                        }
                        ui.add_space(4.0);
                        egui::ScrollArea::vertical()
                            .id_salt("show-stage-link-scroll")
                            .show(ui, |ui| {
                                if ctrl.stage_link.performers.is_empty() {
                                    ui.label(
                                        RichText::new("No Stage Link performers online")
                                            .size(11.0)
                                            .color(MUTED),
                                    );
                                }
                                for p in &ctrl.stage_link.performers {
                                    egui::Frame::new()
                                        .fill(BG)
                                        .stroke(Stroke::new(1.0, DIVIDER))
                                        .corner_radius(3.0)
                                        .inner_margin(egui::Margin::symmetric(8, 5))
                                        .show(ui, |ui| {
                                            ui.set_width(ui.available_width());
                                            ui.horizontal(|ui| {
                                                let role_col = match p.role.as_str() {
                                                    "Master" => GOLD,
                                                    "DJ" => OK_GREEN,
                                                    _ => ACCENT_BLUE,
                                                };
                                                ui.label(
                                                    RichText::new(&p.role)
                                                        .size(10.0)
                                                        .strong()
                                                        .color(role_col),
                                                );
                                                ui.label(
                                                    RichText::new(&p.name)
                                                        .size(11.0)
                                                        .color(TEXT),
                                                );
                                                ui.with_layout(
                                                    egui::Layout::right_to_left(
                                                        egui::Align::Center,
                                                    ),
                                                    |ui| {
                                                        ui.label(
                                                            RichText::new(format!(
                                                                "{:.0}bpm φ{:.1}",
                                                                p.bpm, p.phase
                                                            ))
                                                            .monospace()
                                                            .size(10.0)
                                                            .color(MUTED),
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
            });
    });

    // Pinned Compact Footer / Status Strip: critical connection & fault pills always visible
    ui.scope_builder(egui::UiBuilder::new().max_rect(footer_rect), |ui| {
        egui::Frame::new()
            .fill(PANEL)
            .stroke(Stroke::new(1.0, DIVIDER))
            .corner_radius(4.0)
            .inner_margin(egui::Margin::symmetric(10, 5))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let b_st = ctrl.bridge.status();
                let ltc_t = ctrl.ltc_telemetry();
                ui.horizontal(|ui| {
                    ui.label(RichText::new("LINKS").size(10.0).strong().color(MUTED));

                    if b_st.connected {
                        let lbl = match b_st.transport {
                            BridgeTransportMode::CombineLinkPipe => "BRIDGE: LINK",
                            BridgeTransportMode::DirectTcp => "BRIDGE: TCP",
                            BridgeTransportMode::Stopped => "BRIDGE: ON",
                        };
                        pill(ui, lbl, OK_FILL, OK_LINE, OK_GREEN);
                    } else if b_st.running {
                        pill(ui, "BRIDGE: RECONN", WARN_FILL, WARN_LINE, WARN_AMBER);
                    } else {
                        pill(ui, "BRIDGE: STANDBY", PANEL_RAISE, DIVIDER, MUTED);
                    }

                    if b_st.ptt_failover {
                        pill(ui, "PTT FAULT", DANGER_FILL, DANGER_LINE, DANGER_RED);
                    }

                    match ctrl.pilot_failover.state.active_source {
                        FailoverSource::Main => {
                            let lbl = if ctrl.pilot_failover.config.enabled {
                                "PILOT: MAIN"
                            } else {
                                "PILOT: DISARMED"
                            };
                            pill(ui, lbl, OK_FILL, OK_LINE, OK_GREEN);
                        }
                        FailoverSource::Backup => {
                            pill(ui, "PILOT: BACKUP FAULT", DANGER_FILL, DANGER_LINE, DANGER_RED);
                        }
                    }

                    if lighting.stats.last_error.is_some() {
                        pill(ui, "DMX: FAULT", DANGER_FILL, DANGER_LINE, DANGER_RED);
                    } else if lighting.config.enabled
                        && (lighting.config.artnet_enabled || lighting.config.sacn_enabled)
                    {
                        pill(ui, "DMX: LIVE", INFO_FILL, INFO_LINE, AUDIOLINK_CYAN);
                    } else {
                        pill(ui, "DMX: OFF", PANEL_RAISE, DIVIDER, MUTED);
                    }

                    if ctrl.stage_link.last_error.is_some() {
                        pill(ui, "STAGE LINK: ERR", DANGER_FILL, DANGER_LINE, DANGER_RED);
                    } else if !ctrl.stage_link.performers.is_empty() {
                        pill(
                            ui,
                            &format!("STAGE LINK: {}", ctrl.stage_link.performers.len()),
                            INFO_FILL,
                            INFO_LINE,
                            AUDIOLINK_CYAN,
                        );
                    } else {
                        pill(ui, "STAGE LINK: 0", PANEL_RAISE, DIVIDER, MUTED);
                    }

                    match ltc_t.lock_state {
                        LtcLockState::Locked => pill(ui, "LTC: LOCK", OK_FILL, OK_LINE, OK_GREEN),
                        LtcLockState::Acquiring => {
                            pill(ui, "LTC: ACQ", WARN_FILL, WARN_LINE, WARN_AMBER)
                        }
                        LtcLockState::Unlocked => {
                            pill(ui, "LTC: FREE", PANEL_RAISE, DIVIDER, MUTED)
                        }
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let fault = lighting
                            .stats
                            .last_error
                            .as_deref()
                            .or(ctrl.stage_link.last_error.as_deref());
                        if let Some(err) = fault {
                            ui.label(
                                RichText::new(format!("ALERT: {err}"))
                                    .size(10.5)
                                    .strong()
                                    .color(DANGER_RED),
                            );
                        } else if ctrl.pilot_failover.state.active_source == FailoverSource::Backup
                            || b_st.ptt_failover
                        {
                            ui.label(
                                RichText::new("ALERT: FAILOVER ACTIVE")
                                    .size(10.5)
                                    .strong()
                                    .color(DANGER_RED),
                            );
                        } else if ctrl.chase_enabled && !conformed {
                            ui.label(
                                RichText::new("CONSOLE DIFF PENDING")
                                    .size(10.5)
                                    .color(WARN_AMBER),
                            );
                        } else {
                            ui.label(
                                RichText::new("ALL SHOW SYSTEMS NOMINAL")
                                    .size(10.0)
                                    .color(MUTED),
                            );
                        }
                    });
                });
            });
    });

    ui.allocate_rect(avail, egui::Sense::hover());
}

pub fn render_show_recorder(
    ui: &mut egui::Ui,
    rec: &mut ShowRecorderEngine,
    audio: &mut ConsoleAudioEngine,
    ui_state: &mut ConsoleUiState,
    snap: &TelemetrySnapshot,
) {
    let st = rec.status();
    let audio_st = audio.status();

    // Header & Transport
    egui::Frame::new()
        .fill(PANEL)
        .stroke(Stroke::new(1.0, DIVIDER))
        .corner_radius(4.0)
        .inner_margin(egui::Margin::symmetric(10, 7))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("TAKE {:03}", st.take_number))
                        .monospace()
                        .size(13.0)
                        .strong()
                        .color(TEXT),
                );
                if st.recording {
                    pill(ui, "● REC LIVE", DANGER_FILL, DANGER_LINE, DANGER_RED);
                } else if st.pre_rolling {
                    pill(ui, "PRE-ROLL 10s", WARN_FILL, WARN_LINE, WARN_AMBER);
                } else if st.virtual_soundcheck {
                    pill(ui, "VIRTUAL SOUNDCHECK", INFO_FILL, INFO_LINE, AUDIOLINK_CYAN);
                } else {
                    pill(ui, "STANDBY", PANEL_RAISE, DIVIDER, MUTED);
                }

                ui.separator();
                kv_badge(
                    ui,
                    "RATE",
                    &format!(
                        "{:.1} → {:.1} kHz",
                        st.input_sample_rate as f32 / 1000.0,
                        st.record_sample_rate as f32 / 1000.0
                    ),
                    TEXT_2,
                );
                kv_badge(ui, "ARMED", &st.armed_channels.to_string(), GOLD);
                kv_badge(ui, "FRAMES", &st.frames_recorded.to_string(), TEXT);
                kv_badge(
                    ui,
                    "DROPS",
                    &st.dropped_samples_total.to_string(),
                    if st.dropped_samples_total > 0 {
                        DANGER_RED
                    } else {
                        OK_GREEN
                    },
                );

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if st.recording || st.pre_rolling {
                        if ui.button("Stop Take").clicked() {
                            if let Some(d) = st.take_dir.clone() {
                                ui_state.last_take_dir = Some(d);
                            }
                            rec.stop_recording();
                            ui_state.recorder_note = Some("Take finalized + chapters saved".into());
                        }
                    } else {
                        if ui.button("● Start REC").clicked() {
                            apply_recorder_ui_config(rec, audio, ui_state, snap);
                            match rec.start_recording() {
                                Ok(()) => {
                                    audio.sync_from_recorder(rec);
                                    ui_state.recorder_note = Some("Multitrack recording started".into());
                                }
                                Err(e) => ui_state.recorder_note = Some(e),
                            }
                        }
                        if ui.button("Arm Pre-Roll").clicked() {
                            apply_recorder_ui_config(rec, audio, ui_state, snap);
                            match rec.start_preroll() {
                                Ok(()) => audio.sync_from_recorder(rec),
                                Err(e) => ui_state.recorder_note = Some(e),
                            }
                        }
                    }

                    if st.virtual_soundcheck {
                        if ui.button("Stop Soundcheck").clicked() {
                            audio.set_virtual_soundcheck(false, None);
                            rec.stop_virtual_soundcheck();
                        }
                    } else if let Some(ref take_dir) = ui_state.last_take_dir {
                        if ui.button("Virtual Soundcheck").clicked() {
                            match rec.start_virtual_soundcheck(take_dir, ui_state.loop_virtual_soundcheck) {
                                Ok(()) => {
                                    if audio_st.running {
                                        audio.sync_from_recorder(rec);
                                    }
                                }
                                Err(e) => ui_state.recorder_note = Some(e),
                            }
                        }
                    }
                });
            });
        });

    // Live Hardware Audio I/O Bar (ASIO / WASAPI device + channels + LTC input channel)
    egui::Frame::new()
        .fill(PANEL)
        .stroke(Stroke::new(1.0, DIVIDER))
        .corner_radius(4.0)
        .inner_margin(egui::Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                if audio_st.running {
                    pill(ui, "LIVE CAPTURE", OK_FILL, OK_LINE, OK_GREEN);
                } else {
                    pill(ui, "HARDWARE OFF", PANEL_RAISE, DIVIDER, MUTED);
                }
                if audio_st.input_clip {
                    if ui
                        .add(
                            egui::Button::new(RichText::new("CLIP").strong().size(10.5).color(DANGER_RED))
                                .fill(DANGER_FILL)
                                .stroke(Stroke::new(1.0, DANGER_LINE)),
                        )
                        .clicked()
                    {
                        audio.clear_clip_indicator();
                    }
                }

                ui.label(RichText::new("Device").size(10.5).color(MUTED));
                draw_audio_device_combo(ui, "rec-audio-dev", audio);
                if ui.button("Rescan devices").clicked() {
                    audio.rescan_devices();
                }

                ui.label(RichText::new("Ch").size(10.5).color(MUTED));
                let cur_ch = audio.config.input_channels;
                egui::ComboBox::from_id_salt("rec-ch-count")
                    .selected_text(format!("{cur_ch} ch"))
                    .width(64.0)
                    .show_ui(ui, |ui| {
                        for count in [8usize, 16, 24, 32, 64] {
                            if ui.selectable_label(cur_ch == count, format!("{count} ch")).clicked() {
                                audio.config.input_channels = count;
                                audio.config.output_channels = count;
                                rec.set_channel_count(count);
                            }
                        }
                    });

                ui.label(RichText::new("SR").size(10.5).color(MUTED));
                let cur_sr = audio.config.sample_rate;
                egui::ComboBox::from_id_salt("rec-sr-select")
                    .selected_text(format!("{:.1} kHz", cur_sr as f32 / 1000.0))
                    .width(76.0)
                    .show_ui(ui, |ui| {
                        for rate in [44_100u32, 48_000, 96_000] {
                            if ui
                                .selectable_label(cur_sr == rate, format!("{:.1} kHz", rate as f32 / 1000.0))
                                .clicked()
                            {
                                audio.config.sample_rate = rate;
                            }
                        }
                    });

                ui.label(RichText::new("LTC In").size(10.5).color(MUTED));
                draw_ltc_channel_combo(ui, "rec-ltc-ch", audio);

                if audio_st.running {
                    if ui.button("Stop Live Capture").clicked() {
                        audio.stop_live_io();
                    }
                } else if ui.button("Start Live Capture").clicked() {
                    match audio.start_live_io(st.virtual_soundcheck) {
                        Ok(()) => audio.sync_from_recorder(rec),
                        Err(e) => ui_state.recorder_note = Some(e),
                    }
                }

                if audio_st.running {
                    ui.label(
                        RichText::new(format!(
                            "{} · {} Hz · {} ch · cb {}",
                            audio_st.active_host.as_deref().unwrap_or("IO"),
                            audio_st.sample_rate,
                            audio_st.channels,
                            audio_st.callbacks
                        ))
                        .monospace()
                        .size(10.0)
                        .color(TEXT_2),
                    );
                } else if let Some(ref err) = audio_st.last_error {
                    ui.label(RichText::new(err).size(10.0).color(DANGER_RED));
                }
            });
        });

    // Main split: Left Channels & 2-Track Waveform (60%) + Right Inspector (40%)
    let avail = ui.available_rect_before_wrap();
    let gap = 8.0;
    let right_w = 400.0;
    let left_w = (avail.width() - right_w - gap).max(380.0);
    let left_rect = Rect::from_min_size(avail.min, Vec2::new(left_w, avail.height()));
    let right_rect = Rect::from_min_size(
        Pos2::new(left_rect.right() + gap, avail.top()),
        Vec2::new(right_w, avail.height()),
    );

    ui.scope_builder(egui::UiBuilder::new().max_rect(left_rect), |ui| {
        egui::Frame::new()
            .fill(PANEL)
            .stroke(Stroke::new(1.0, DIVIDER))
            .corner_radius(4.0)
            .inner_margin(egui::Margin::same(10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.set_min_height((left_rect.height() - 22.0).max(200.0));

                ui.label(RichText::new("2-TRACK MASTER BUS OVERVIEW").size(11.0).strong().color(TEXT));
                let (wf_rect, _) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width(), 52.0),
                    egui::Sense::hover(),
                );
                draw_waveform_lane(ui.painter(), wf_rect, &rec.master_wave_peaks, &[], 0.0);

                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("MULTITRACK INPUTS & SUB-MIXER").size(11.0).strong().color(TEXT));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.selectable_value(&mut ui_state.recorder_view_mixer, true, "Strip & Mixer");
                        ui.selectable_value(&mut ui_state.recorder_view_mixer, false, "Channel List");
                    });
                });
                ui.add_space(4.0);

                // Selected Channel Processing Strip (HPF, 3-Band EQ, Comp, Gain, Fader, Pan, Mute/Solo)
                let ch_len = rec.config.channel_configs.len();
                if ch_len > 0 {
                    let sel = ui_state.recorder_selected_ch.min(ch_len - 1);
                    ui_state.recorder_selected_ch = sel;
                    let cfg_sel = rec.config.channel_configs[sel].clone();
                    let mut strip = cfg_sel.strip;
                    let mut mute = cfg_sel.mute;
                    let mut solo = cfg_sel.solo;
                    let mut dirty = false;
                    egui::Frame::new()
                        .fill(BG)
                        .stroke(Stroke::new(1.0, DIVIDER))
                        .corner_radius(3.0)
                        .inner_margin(egui::Margin::symmetric(8, 5))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal_wrapped(|ui| {
                                ui.label(
                                    RichText::new(format!("STRIP {:02} {}", sel + 1, cfg_sel.name))
                                        .size(10.5)
                                        .strong()
                                        .color(GOLD),
                                );
                                dirty |= ui.toggle_value(&mut mute, "M").changed();
                                dirty |= ui.toggle_value(&mut solo, "S").changed();
                                dirty |= ui.checkbox(&mut strip.hpf_enabled, "HPF").changed();
                                if strip.hpf_enabled {
                                    dirty |= ui
                                        .add(
                                            egui::DragValue::new(&mut strip.hpf_hz)
                                                .range(20.0..=320.0)
                                                .speed(2.0)
                                                .suffix(" Hz"),
                                        )
                                        .changed();
                                }
                                dirty |= ui.checkbox(&mut strip.comp_enabled, "Comp").changed();
                                if strip.comp_enabled {
                                    dirty |= ui
                                        .add(
                                            egui::DragValue::new(&mut strip.comp_threshold_db)
                                                .range(-48.0..=0.0)
                                                .speed(0.5)
                                                .suffix(" dB"),
                                        )
                                        .changed();
                                }
                                ui.label(RichText::new("Gain").size(10.0).color(MUTED));
                                dirty |= ui
                                    .add(
                                        egui::DragValue::new(&mut strip.gain_db)
                                            .range(-24.0..=24.0)
                                            .speed(0.2)
                                            .suffix(" dB"),
                                    )
                                    .changed();
                                ui.label(RichText::new("Fader").size(10.0).color(MUTED));
                                dirty |= ui
                                    .add(
                                        egui::DragValue::new(&mut strip.fader_db)
                                            .range(-60.0..=10.0)
                                            .speed(0.3)
                                            .suffix(" dB"),
                                    )
                                    .changed();
                            });
                            if ui_state.recorder_view_mixer {
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(RichText::new("EQ Low").size(10.0).color(MUTED));
                                    dirty |= ui
                                        .add(egui::DragValue::new(&mut strip.eq_low_db).range(-15.0..=15.0).speed(0.2).suffix(" dB"))
                                        .changed();
                                    ui.label(RichText::new("Mid").size(10.0).color(MUTED));
                                    dirty |= ui
                                        .add(egui::DragValue::new(&mut strip.eq_mid_db).range(-15.0..=15.0).speed(0.2).suffix(" dB"))
                                        .changed();
                                    ui.label(RichText::new("High").size(10.0).color(MUTED));
                                    dirty |= ui
                                        .add(egui::DragValue::new(&mut strip.eq_high_db).range(-15.0..=15.0).speed(0.2).suffix(" dB"))
                                        .changed();
                                    ui.label(RichText::new("Pan").size(10.0).color(MUTED));
                                    dirty |= ui
                                        .add(egui::DragValue::new(&mut strip.pan).range(-1.0..=1.0).speed(0.02))
                                        .changed();
                                });
                            }
                        });
                    if dirty {
                        rec.update_channel_strip(sel, mute, solo, strip);
                    }
                    ui.add_space(4.0);
                }

                let ch_scroll_h = ui.available_height().max(140.0);
                ui.scope(|ui| {
                    ui.style_mut().spacing.scroll = egui::style::ScrollStyle::solid();
                    ui.style_mut().visuals.widgets.inactive.bg_fill = DIVIDER;
                    egui::ScrollArea::vertical()
                        .id_salt("show-rec-channels")
                        .max_height(ch_scroll_h)
                        .auto_shrink([false, false])
                        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
                        .show(ui, |ui| {
                            let ch_len = rec.config.channel_configs.len();
                            let mut toggled: Option<(usize, bool)> = None;
                            let mut strip_update: Option<(usize, bool, bool, combine_engine::channel_strip::ChannelStripSettings)> = None;
                            let mut last_group = String::new();
                            for idx in 0..ch_len {
                                let cfg = rec.config.channel_configs[idx].clone();
                                if cfg.group != last_group {
                                    last_group = cfg.group.clone();
                                    ui.add_space(4.0);
                                    ui.label(RichText::new(&last_group).size(10.0).strong().color(GOLD));
                                }
                                let rec_pk = st.channel_peaks.get(idx).copied().unwrap_or(0.0);
                                let pk = if audio_st.running {
                                    rec_pk.max(audio.input_peak(idx))
                                } else {
                                    rec_pk
                                };
                                ui.horizontal(|ui| {
                                    let mut armed = cfg.armed;
                                    if ui.checkbox(&mut armed, "").changed() {
                                        toggled = Some((idx, armed));
                                    }
                                    let is_sel = ui_state.recorder_selected_ch == idx;
                                    if ui
                                        .selectable_label(
                                            is_sel,
                                            RichText::new(format!("{:02} {}", idx + 1, cfg.name))
                                                .size(11.0)
                                                .color(if armed { TEXT } else { MUTED }),
                                        )
                                        .clicked()
                                    {
                                        ui_state.recorder_selected_ch = idx;
                                    }
                                    let mut m = cfg.mute;
                                    if ui.toggle_value(&mut m, "M").changed() {
                                        strip_update = Some((idx, m, cfg.solo, cfg.strip));
                                    }
                                    let mut s = cfg.solo;
                                    if ui.toggle_value(&mut s, "S").changed() {
                                        strip_update = Some((idx, cfg.mute, s, cfg.strip));
                                    }
                                    ui.allocate_ui(Vec2::new(66.0, 16.0), |ui| {
                                        ui.label(RichText::new(&cfg.input_patch).size(10.0).color(MUTED));
                                    });
                                    draw_peak_meter_horiz(ui, "LVL", pk);
                                });
                            }
                            if let Some((idx, armed)) = toggled {
                                rec.set_channel_armed(idx, armed);
                            }
                            if let Some((idx, m, s, stp)) = strip_update {
                                rec.update_channel_strip(idx, m, s, stp);
                            }
                        });
                });
            });
    });

    ui.scope_builder(egui::UiBuilder::new().max_rect(right_rect), |ui| {
        egui::Frame::new()
            .fill(PANEL)
            .stroke(Stroke::new(1.0, DIVIDER))
            .corner_radius(4.0)
            .inner_margin(egui::Margin::same(10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.set_min_height((right_rect.height() - 22.0).max(200.0));

                egui::ScrollArea::vertical()
                    .id_salt("show-rec-inspector")
                    .show(ui, |ui| {
                        ui.label(RichText::new("RECORDING & DUAL-DISK SSD").size(11.5).strong().color(TEXT));
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Primary").size(10.5).color(MUTED));
                            ui.add(
                                egui::TextEdit::singleline(&mut ui_state.recorder_primary_dir)
                                    .desired_width(250.0),
                            );
                        });
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("SHOW SSD").size(10.5).color(MUTED));
                            ui.add(
                                egui::TextEdit::singleline(&mut ui_state.recorder_secondary_dir)
                                    .desired_width(250.0)
                                    .hint_text("Optional redundant SSD path"),
                            );
                        });
                        ui.horizontal(|ui| {
                            ui.checkbox(
                                &mut ui_state.recorder_use_src_96_48,
                                "SRC 96 kHz → 48 kHz",
                            );
                            ui.checkbox(
                                &mut ui_state.loop_virtual_soundcheck,
                                "Loop Soundcheck",
                            );
                        });
                        ui.horizontal(|ui| {
                            if st.dual_disk.enabled {
                                if st.dual_disk.synced {
                                    pill(ui, "SSD SYNCED", OK_FILL, OK_LINE, OK_GREEN);
                                } else if st.dual_disk.lagging {
                                    pill(ui, "SSD LAG", WARN_FILL, WARN_LINE, WARN_AMBER);
                                } else if st.dual_disk.last_error.is_some() {
                                    pill(ui, "SSD ERR", DANGER_FILL, DANGER_LINE, DANGER_RED);
                                } else {
                                    pill(ui, "SSD ARMED", INFO_FILL, INFO_LINE, ACCENT_BLUE);
                                }
                            } else {
                                pill(ui, "SINGLE DISK", PANEL_RAISE, DIVIDER, MUTED);
                            }
                            ui.label(
                                RichText::new(format!(
                                    "Copied: {} KB · Pre-rec: {:.1}s",
                                    st.dual_disk.bytes_copied / 1024,
                                    rec.config.pre_record_secs
                                ))
                                .monospace()
                                .size(10.5)
                                .color(TEXT_2),
                            );
                        });

                        ui.separator();
                        ui.label(RichText::new("2-TRACK MASTERING CHAIN").size(11.5).strong().color(TEXT));
                        let mut m_cfg = rec.config.mastering;
                        let mut changed = false;
                        ui.horizontal(|ui| {
                            changed |= ui.checkbox(&mut m_cfg.bypass, "Bypass").changed();
                            changed |= ui.checkbox(&mut m_cfg.comp_enabled, "Comp").changed();
                            changed |= ui.checkbox(&mut m_cfg.limiter_enabled, "TruePeak Lim").changed();
                        });
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Thresh").size(10.5).color(MUTED));
                            changed |= ui
                                .add(
                                    egui::Slider::new(&mut m_cfg.comp_threshold_db, -36.0..=0.0)
                                        .fixed_decimals(1)
                                        .suffix(" dB"),
                                )
                                .changed();
                        });
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Ceiling").size(10.5).color(MUTED));
                            changed |= ui
                                .add(
                                    egui::Slider::new(&mut m_cfg.limiter_ceiling_dbtp, -12.0..=0.0)
                                        .fixed_decimals(1)
                                        .suffix(" dBTP"),
                                )
                                .changed();
                        });
                        if changed {
                            rec.update_mastering_settings(m_cfg);
                        }
                        ui.label(
                            RichText::new(format!(
                                "Comp GR: {:.1} dB · Lim GR: {:.1} dB · TP: {:.1} dBTP",
                                st.mastering.comp_gr_db,
                                st.mastering.limiter_gr_db,
                                st.mastering.true_peak_dbtp
                            ))
                            .monospace()
                            .size(10.5)
                            .color(WARN_AMBER),
                        );
                        ui.label(
                            RichText::new(format!(
                                "LUFS M: {:.1} · S: {:.1} · I: {:.1} LUFS",
                                st.mastering.lufs_momentary,
                                st.mastering.lufs_short_term,
                                st.mastering.lufs_integrated
                            ))
                            .monospace()
                            .size(10.5)
                            .color(ACCENT_BLUE),
                        );

                        ui.separator();
                        ui.label(RichText::new("MARKERS & CONSOLE SCENES").size(11.5).strong().color(TEXT));
                        ui.checkbox(
                            &mut rec.config.link_scene_recalls,
                            "Linked: scene recalls during take become markers",
                        );
                        ui.checkbox(
                            &mut rec.config.recall_scenes_in_playback,
                            "Recall scenes in playback (Virtual Soundcheck)",
                        );
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut ui_state.recorder_marker_input)
                                    .desired_width(180.0)
                                    .hint_text("Marker title (Ctrl+Alt+M)"),
                            );
                            if ui.button("+ Marker").clicked() {
                                let title = ui_state.recorder_marker_input.trim().to_string();
                                if !title.is_empty() {
                                    rec.record_manual_marker(&title);
                                    ui_state.recorder_marker_input.clear();
                                }
                            }
                        });
                        if let Ok(chaps) = rec.chapters.lock() {
                            for e in chaps.entries.iter().rev().take(6) {
                                let tag = match e.kind {
                                    ChapterKind::ManualMarker => "MARK",
                                    ChapterKind::SceneRecall => "SCENE",
                                    ChapterKind::DeckTrack => "DECK",
                                };
                                ui.label(
                                    RichText::new(format!("{} [{}] {}", e.hhmmss, tag, e.title))
                                        .monospace()
                                        .size(10.0)
                                        .color(TEXT_2),
                                );
                            }
                        }
                        if let Some(ref note) = ui_state.recorder_note {
                            ui.label(RichText::new(note).size(10.5).color(MUTED));
                        }
                        if let Some(ref err) = st.last_error {
                            ui.label(RichText::new(err).size(10.5).color(DANGER_RED));
                        }
                    });
            });
    });

    ui.allocate_rect(avail, egui::Sense::hover());
}

pub fn render_timecode_and_bridges(
    ui: &mut egui::Ui,
    ctrl: &mut ShowControlEngine,
    rec: &ShowRecorderEngine,
    broadcast: &mut BroadcastWorker,
    audio: &mut ConsoleAudioEngine,
    ui_state: &mut ConsoleUiState,
) {
    let avail = ui.available_rect_before_wrap();
    let gap = 8.0;
    let top_h = ((avail.height() - gap) * 0.50).clamp(240.0, 410.0);
    let half_w = ((avail.width() - gap) * 0.5).max(320.0);

    let tc_rect = Rect::from_min_size(avail.min, Vec2::new(half_w, top_h));
    let midi_rect = Rect::from_min_size(Pos2::new(tc_rect.right() + gap, avail.top()), Vec2::new(half_w, top_h));
    let bot_rect = Rect::from_min_size(
        Pos2::new(avail.left(), tc_rect.bottom() + gap),
        Vec2::new(avail.width(), (avail.height() - top_h - gap).max(160.0)),
    );

    // 1. Time Code Tool
    ui.scope_builder(egui::UiBuilder::new().max_rect(tc_rect), |ui| {
        egui::Frame::new()
            .fill(PANEL)
            .stroke(Stroke::new(1.0, DIVIDER))
            .corner_radius(4.0)
            .inner_margin(egui::Margin::same(10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.set_min_height((top_h - 22.0).max(200.0));

                let ltc_t = ctrl.ltc_telemetry();
                let tc = ctrl.current_timecode();
                let audio_st = audio.status();

                ui.horizontal(|ui| {
                    ui.label(RichText::new("TIME CODE TOOL").size(12.0).strong().color(TEXT));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        match ltc_t.lock_state {
                            LtcLockState::Locked => pill(ui, "LOCKED", OK_FILL, OK_LINE, OK_GREEN),
                            LtcLockState::Acquiring => {
                                pill(ui, "ACQUIRING", WARN_FILL, WARN_LINE, WARN_AMBER)
                            }
                            LtcLockState::Unlocked => {
                                pill(ui, "UNLOCKED", PANEL_RAISE, DIVIDER, MUTED)
                            }
                        }
                        pill(ui, ctrl.project.rate.label(), INFO_FILL, INFO_LINE, ACCENT_BLUE);
                    });
                });
                ui.add_space(4.0);
                ui.label(
                    RichText::new(tc.to_string())
                        .monospace()
                        .size(32.0)
                        .strong()
                        .color(AUDIOLINK_CYAN),
                );
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if ui
                        .selectable_label(ctrl.tc_mode == TimecodeToolMode::Read, "Read Timecode")
                        .clicked()
                    {
                        ctrl.tc_mode = TimecodeToolMode::Read;
                    }
                    if ui
                        .selectable_label(
                            ctrl.tc_mode == TimecodeToolMode::Generate,
                            "Generate Timecode",
                        )
                        .clicked()
                    {
                        ctrl.tc_mode = TimecodeToolMode::Generate;
                    }
                    ui.separator();
                    if ui
                        .selectable_label(ctrl.tc_source == TimecodeInputSource::LtcAudio, "LTC (audio)")
                        .clicked()
                    {
                        ctrl.tc_source = TimecodeInputSource::LtcAudio;
                    }
                    if ui
                        .selectable_label(ctrl.tc_source == TimecodeInputSource::MtcMidi, "MTC (MIDI)")
                        .clicked()
                    {
                        ctrl.tc_source = TimecodeInputSource::MtcMidi;
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Audio").size(10.5).color(MUTED));
                    draw_audio_device_combo(ui, "tc-audio-dev", audio);
                    if ui.button("Rescan devices").clicked() {
                        audio.rescan_devices();
                    }
                    ui.label(RichText::new("LTC Ch").size(10.5).color(MUTED));
                    draw_ltc_channel_combo(ui, "tc-ltc-ch", audio);
                    if ctrl.tc_mode == TimecodeToolMode::Generate {
                        ui.label(RichText::new("Out").size(10.5).color(MUTED));
                        draw_ltc_out_channel_combo(ui, "tc-ltc-out-ch", audio);
                    }
                    if audio_st.running {
                        if ui.button("Stop Live Capture").clicked() {
                            audio.stop_live_io();
                        }
                    } else if ui.button("Start Live Capture").clicked() {
                        if let Err(e) = audio.start_live_io(false) {
                            ctrl.ltc_render_note = Some(e);
                        } else {
                            audio.sync_from_recorder(rec);
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Rate").size(10.5).color(MUTED));
                    for &r in TimecodeRate::ALL {
                        if ui
                            .selectable_label(ctrl.project.rate == r, RichText::new(r.label()).size(10.5))
                            .clicked()
                        {
                            ctrl.set_timecode_rate(r);
                        }
                    }
                });
                ui.add_space(3.0);
                draw_peak_meter_horiz_dbfs(ui, "LTC dB", ltc_t.input_rms_dbfs);
                ui.horizontal(|ui| {
                    kv_badge(ui, "SIGNAL", &format!("{:.1} dBFS", ltc_t.input_rms_dbfs), TEXT_2);
                    kv_badge(
                        ui,
                        "DISCONT",
                        &ltc_t.discontinuity_count.to_string(),
                        if ltc_t.discontinuity_count > 0 {
                            WARN_AMBER
                        } else {
                            OK_GREEN
                        },
                    );
                    kv_badge(ui, "FRAMES", &ltc_t.decoded_frames.to_string(), TEXT);
                    if audio_st.running {
                        kv_badge(ui, "IO CB", &audio_st.callbacks.to_string(), OK_GREEN);
                    }
                });
                ui.add_space(3.0);
                ui.horizontal(|ui| {
                    if ui.button("Render 10s LTC WAV").clicked() {
                        let out = crate::foh_io::default_recordings_dir().join("ltc-master-10s.wav");
                        let frames = (ctrl.project.rate.nominal_fps() as usize) * 10;
                        match ShowControlEngine::render_ltc_to_wav(&out, 48_000, tc, frames) {
                            Ok(n) => {
                                ctrl.ltc_render_note =
                                    Some(format!("Saved {n} samples to {}", out.display()));
                            }
                            Err(e) => ctrl.ltc_render_note = Some(e),
                        }
                    }
                    if ui.button("Reset Counters").clicked() {
                        ctrl.ltc_decoder.reset();
                    }
                });
                if let Some(ref err) = audio_st.last_error {
                    ui.label(RichText::new(format!("Audio I/O Error: {err}")).size(10.0).color(DANGER_RED));
                }
                if let Some(ref note) = ctrl.ltc_render_note {
                    ui.label(RichText::new(note).size(10.0).color(MUTED));
                }
            });
    });

    // 2. dLive MIDI Bridge & Console-Language Monitor
    ui.scope_builder(egui::UiBuilder::new().max_rect(midi_rect), |ui| {
        egui::Frame::new()
            .fill(PANEL)
            .stroke(Stroke::new(1.0, DIVIDER))
            .corner_radius(4.0)
            .inner_margin(egui::Margin::same(10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.set_min_height((top_h - 22.0).max(200.0));

                let b_st = ctrl.bridge.status();
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(format!("CONSOLE BRIDGE — {}", ctrl.bridge.config.protocol.short_label().to_uppercase()))
                            .size(12.0)
                            .strong()
                            .color(TEXT),
                    );
                    for &proto in ConsoleProtocol::ALL {
                        let active_proto = ctrl.bridge.config.protocol == proto;
                        if ui
                            .selectable_label(active_proto, RichText::new(proto.short_label()).size(10.5))
                            .clicked()
                        {
                            ctrl.bridge.config.set_protocol(proto);
                        }
                    }
                    if b_st.connected {
                        match b_st.transport {
                            BridgeTransportMode::CombineLinkPipe => {
                                pill(ui, "COMBINE LINK", INFO_FILL, INFO_LINE, AUDIOLINK_CYAN);
                            }
                            BridgeTransportMode::DirectTcp => {
                                pill(ui, "DIRECT TCP", OK_FILL, OK_LINE, OK_GREEN);
                            }
                            BridgeTransportMode::Stopped => {
                                pill(ui, "CONNECTED", OK_FILL, OK_LINE, OK_GREEN);
                            }
                        }
                    } else if b_st.running {
                        pill(ui, "RECONNECTING", WARN_FILL, WARN_LINE, WARN_AMBER);
                    } else {
                        pill(ui, "STANDBY", PANEL_RAISE, DIVIDER, MUTED);
                    }
                    if b_st.tlt_active {
                        pill(ui, "TLT ON", WARN_FILL, WARN_LINE, GOLD);
                    } else {
                        pill(ui, "TLT OFF", PANEL_RAISE, DIVIDER, MUTED);
                    }
                    if b_st.ptt_failover {
                        pill(ui, "PTT FAILOVER", DANGER_FILL, DANGER_LINE, DANGER_RED);
                    } else if b_st.ptt_active {
                        pill(ui, "PTT OK", OK_FILL, OK_LINE, OK_GREEN);
                    } else {
                        pill(ui, "PTT IDLE", PANEL_RAISE, DIVIDER, MUTED);
                    }
                    if b_st.companion_connected {
                        pill(ui, "COMPANION", INFO_FILL, INFO_LINE, ACCENT_BLUE);
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(RichText::new("IP").size(10.5).color(MUTED));
                    ui.add(egui::TextEdit::singleline(&mut ctrl.bridge.config.ip).desired_width(110.0));
                    ui.label(RichText::new("Port").size(10.5).color(MUTED));
                    let mut port_i = ctrl.bridge.config.port as i32;
                    if ui.add(egui::DragValue::new(&mut port_i).range(1..=65535)).changed() {
                        ctrl.bridge.config.port = port_i.clamp(1, 65535) as u16;
                    }
                    ui.checkbox(&mut ctrl.bridge.config.auto_reconnect, "Auto");
                    if b_st.running {
                        if ui.button("Stop Bridge").clicked() {
                            ctrl.bridge.stop();
                        }
                    } else if ui.button("Connect").clicked() {
                        let _ = ctrl.bridge.start();
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&b_st.status_words).size(10.5).color(TEXT_2));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("TX {} · RX {}", b_st.tx_count, b_st.rx_count))
                                .monospace()
                                .size(10.5)
                                .color(ACCENT_BLUE),
                        );
                    });
                });
                ui.horizontal(|ui| {
                    if ui.button("Test CH 12 -4.5 dB").clicked() {
                        let _ = ctrl.bridge.send_message(&DliveMessage::Fader {
                            target: DliveTarget::Input(12),
                            level_db: -4.5,
                        });
                    }
                    if ui.button("Test Scene 014").clicked() {
                        let _ = ctrl
                            .bridge
                            .send_message(&DliveMessage::SceneRecall { scene_number: 14 });
                    }
                    if ui.button("Companion Press").clicked() {
                        let _ = ctrl.bridge.send_companion_press(1, 0, 0, "Scene 014");
                    }
                    if ui.button("Clear Log").clicked() {
                        ctrl.bridge.clear_log();
                    }
                });

                ui.add_space(4.0);
                ui.label(RichText::new("MIDI MONITOR (CONSOLE LANGUAGE)").size(10.5).strong().color(MUTED));
                egui::Frame::new()
                    .fill(BG)
                    .stroke(Stroke::new(1.0, DIVIDER))
                    .corner_radius(3.0)
                    .inner_margin(egui::Margin::same(6))
                    .show(ui, |ui| {
                        let entries = ctrl.bridge.log_entries();
                        egui::ScrollArea::vertical()
                            .id_salt("dlive-midi-monitor-scroll")
                            .max_height((ui.available_height() - 4.0).max(80.0))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                if entries.is_empty() {
                                    ui.label(RichText::new("No MIDI events yet").size(10.5).color(MUTED));
                                }
                                for entry in entries.iter().rev() {
                                    let col = match entry.direction {
                                        MidiDirection::Tx => ACCENT_BLUE,
                                        MidiDirection::Rx => OK_GREEN,
                                        MidiDirection::System => WARN_AMBER,
                                    };
                                    ui.label(
                                        RichText::new(format!(
                                            "[{}] {}  ({})",
                                            entry.direction.label(),
                                            entry.text,
                                            if entry.raw_hex.is_empty() {
                                                "—"
                                            } else {
                                                &entry.raw_hex
                                            }
                                        ))
                                        .monospace()
                                        .size(10.5)
                                        .color(col),
                                    );
                                }
                            });
                    });
            });
    });

    // 3. Live Stream & VOD Archive Offload
    ui.scope_builder(egui::UiBuilder::new().max_rect(bot_rect), |ui| {
        egui::Frame::new()
            .fill(PANEL)
            .stroke(Stroke::new(1.0, DIVIDER))
            .corner_radius(4.0)
            .inner_margin(egui::Margin::same(10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.set_min_height((bot_rect.height() - 22.0).max(140.0));

                let bst = broadcast.status();
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("LIVE STREAM & OBS-FREE VIDEO COMPOSITOR + DUAL VOD")
                            .size(12.0)
                            .strong()
                            .color(TEXT),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if bst.active {
                            pill(ui, "STREAMING / ARCHIVING", OK_FILL, OK_LINE, OK_GREEN);
                        } else {
                            pill(ui, "IDLE", PANEL_RAISE, DIVIDER, MUTED);
                        }
                        if bst.vod_failover_active {
                            pill(ui, "FAILOVER VOD", WARN_FILL, WARN_LINE, WARN_AMBER);
                        }
                        if bst.compositor_active {
                            pill(
                                ui,
                                &format!("AV FRAME {}", bst.video_frames_rendered),
                                INFO_FILL,
                                INFO_LINE,
                                AUDIOLINK_CYAN,
                            );
                        }
                        if bst.ffmpeg_available {
                            pill(ui, "ffmpeg READY", INFO_FILL, INFO_LINE, ACCENT_BLUE);
                        } else {
                            pill(ui, "ffmpeg ABSENT (VOD/TCP OK)", WARN_FILL, WARN_LINE, WARN_AMBER);
                        }
                    });
                });

                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Platform").size(10.5).color(MUTED));
                    for &p in StreamPlatform::ALL {
                        if ui
                            .selectable_label(
                                broadcast.config.platform == p,
                                RichText::new(p.label()).size(10.5),
                            )
                            .clicked()
                        {
                            broadcast.config.platform = p;
                            let def = p.default_ingest_url();
                            if !def.is_empty() {
                                broadcast.config.ingest_url = def.to_string();
                            }
                        }
                    }
                    ui.separator();
                    ui.checkbox(&mut broadcast.config.enable_ffmpeg, "Enable ffmpeg");
                    ui.checkbox(
                        &mut broadcast.config.video.enabled,
                        "OBS-Free Video Compositor",
                    );
                    if broadcast.config.video.enabled {
                        for &fmt in VideoPixelFormat::ALL {
                            if ui
                                .selectable_label(
                                    broadcast.config.video.pixel_format == fmt,
                                    RichText::new(fmt.label()).size(10.0),
                                )
                                .clicked()
                            {
                                broadcast.config.video.pixel_format = fmt;
                            }
                        }
                        ui.label(
                            RichText::new(format!(
                                "{}x{}@{}fps",
                                broadcast.config.video.width,
                                broadcast.config.video.height,
                                broadcast.config.video.fps
                            ))
                            .monospace()
                            .size(10.0)
                            .color(AUDIOLINK_CYAN),
                        );
                    }
                });

                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Ingest URL").size(10.5).color(MUTED));
                    ui.add(
                        egui::TextEdit::singleline(&mut broadcast.config.ingest_url)
                            .desired_width(230.0),
                    );
                    ui.label(RichText::new("Key").size(10.5).color(MUTED));
                    ui.add(
                        egui::TextEdit::singleline(&mut broadcast.config.stream_key)
                            .password(true)
                            .desired_width(115.0)
                            .hint_text("Protected via WinCred"),
                    );
                    if ui.button("Save Key").clicked() {
                        let cfg_path = default_broadcast_config_path();
                        match broadcast.config.save_to_path(&cfg_path) {
                            Ok(()) => {
                                let masked = broadcast.config.masked_stream_key();
                                ui_state.broadcast_key_note = Some(if masked.is_empty() {
                                    "Cleared protected stream key".into()
                                } else {
                                    format!("Protected in WinCred/DPAPI ({masked})")
                                });
                            }
                            Err(e) => ui_state.broadcast_key_note = Some(e),
                        }
                    }
                    if ui.button("Clear").clicked() {
                        let cfg_path = default_broadcast_config_path();
                        let _ = broadcast.config.clear_protected_key(Some(&cfg_path));
                        ui_state.broadcast_key_note = Some("Stream key removed from vault".into());
                    }
                    let masked = broadcast.config.masked_stream_key();
                    if !masked.is_empty() {
                        pill(
                            ui,
                            &format!("VAULT {masked}"),
                            OK_FILL,
                            OK_LINE,
                            OK_GREEN,
                        );
                    }
                    ui.label(RichText::new("TCP Fallback").size(10.5).color(MUTED));
                    ui.add(
                        egui::TextEdit::singleline(&mut ui_state.broadcast_tcp_input)
                            .desired_width(115.0)
                            .hint_text("127.0.0.1:9100"),
                    );
                });

                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Primary VOD").size(10.5).color(MUTED));
                    ui.add(
                        egui::TextEdit::singleline(&mut ui_state.broadcast_vod_dir)
                            .desired_width(210.0),
                    );
                    ui.label(RichText::new("Failover VOD").size(10.5).color(MUTED));
                    ui.add(
                        egui::TextEdit::singleline(&mut ui_state.broadcast_backup_vod_dir)
                            .desired_width(210.0)
                            .hint_text("Optional dual-disk backup path"),
                    );
                    if bst.active {
                        if ui.button("Stop Offload").clicked() {
                            broadcast.stop();
                            ui_state.broadcast_error = None;
                            ui_state.broadcast_status_note = Some("Broadcast & VOD offload stopped".into());
                        }
                    } else if ui.button("Start Stream + VOD Archive").clicked() {
                        broadcast.config.tcp_fallback_addr =
                            ui_state.broadcast_tcp_input.trim().parse::<SocketAddr>().ok();
                        let vd = ui_state.broadcast_vod_dir.trim();
                        broadcast.config.vod_dir = (!vd.is_empty()).then(|| PathBuf::from(vd));
                        let bd = ui_state.broadcast_backup_vod_dir.trim();
                        broadcast.config.vod_backup_dir =
                            (!bd.is_empty()).then(|| PathBuf::from(bd));
                        match broadcast.start(rec.master_tap_ring.clone()) {
                            Ok(()) => {
                                ui_state.broadcast_error = None;
                                ui_state.broadcast_status_note = Some("Broadcast & VOD offload active".into());
                            }
                            Err(e) => {
                                ui_state.broadcast_error = Some(e);
                            }
                        }
                    }
                    if ui.button("Export YouTube Chapters (.txt + .cue)").clicked() {
                        let vd = ui_state.broadcast_vod_dir.trim();
                        let dir = if vd.is_empty() {
                            crate::foh_io::default_recordings_dir().join("vod-archives")
                        } else {
                            PathBuf::from(vd)
                        };
                        match broadcast.export_chapters_manifest(&dir) {
                            Ok((chap_path, _meta_path)) => {
                                ui_state.broadcast_error = None;
                                ui_state.broadcast_status_note =
                                    Some(format!("Chapters exported → {}", chap_path.display()));
                            }
                            Err(e) => {
                                ui_state.broadcast_error = Some(e);
                            }
                        }
                    }
                });

                ui.add_space(3.0);
                ui.label(
                    RichText::new(format!(
                        "{} · Audio: {} fr · Video: {} fr · Streamed: {} KB · VOD: {} KB (Backup: {} KB)",
                        bst.status_note,
                        bst.frames_processed,
                        bst.video_frames_rendered,
                        bst.bytes_streamed / 1024,
                        bst.bytes_archived / 1024,
                        bst.vod_backup_bytes_archived / 1024
                    ))
                    .monospace()
                    .size(10.5)
                    .color(TEXT_2),
                );
                if let Some(ref berr) = ui_state.broadcast_error {
                    ui.label(RichText::new(format!("Broadcast error: {berr}")).size(10.5).color(DANGER_RED));
                }
                if let Some(ref bnote) = ui_state.broadcast_status_note {
                    ui.label(RichText::new(bnote).size(10.0).color(OK_GREEN));
                }
                if let Some(ref knote) = ui_state.broadcast_key_note {
                    ui.label(RichText::new(knote).size(10.0).color(OK_GREEN));
                }
                if let Some(ref err) = bst.last_error {
                    ui.label(RichText::new(err).size(10.5).color(WARN_AMBER));
                }
                if let Some(ref berr) = bst.vod_backup_error {
                    ui.label(RichText::new(berr).size(10.5).color(WARN_AMBER));
                }
            });
    });

    ui.allocate_rect(avail, egui::Sense::hover());
}

fn draw_audio_device_combo(ui: &mut egui::Ui, id_salt: &str, audio: &mut ConsoleAudioEngine) {
    let selected_label = audio
        .config
        .input_device
        .as_deref()
        .and_then(|sel| {
            audio
                .devices()
                .iter()
                .find(|d| d.id == sel || d.name == sel)
                .map(|d| format!("[{}] {}", d.host_name, d.name))
        })
        .unwrap_or_else(|| {
            audio
                .devices()
                .first()
                .map(|d| format!("Auto: [{}] {}", d.host_name, d.name))
                .unwrap_or_else(|| "Default / None".to_string())
        });

    let mut chosen: Option<(String, u32)> = None;
    egui::ComboBox::from_id_salt(id_salt)
        .selected_text(selected_label)
        .width(190.0)
        .show_ui(ui, |ui| {
            for dev in audio.devices() {
                let is_sel = audio
                    .config
                    .input_device
                    .as_deref()
                    .is_some_and(|s| s == dev.id || s == dev.name);
                let label = if dev.is_asio && dev.max_input_channels == 0 && dev.max_output_channels == 0 {
                    format!("[{}] {} (ASIO — channels on open)", dev.host_name, dev.name)
                } else {
                    format!(
                        "[{}] {} ({} in / {} out)",
                        dev.host_name, dev.name, dev.max_input_channels, dev.max_output_channels
                    )
                };
                if ui.selectable_label(is_sel, label).clicked() {
                    chosen = Some((dev.id.clone(), dev.default_sample_rate));
                }
            }
        });
    if let Some((id, def_sr)) = chosen {
        audio.config.input_device = Some(id.clone());
        audio.config.output_device = Some(id);
        if def_sr > 0 {
            audio.config.sample_rate = def_sr;
        }
    }
}

fn draw_ltc_channel_combo(ui: &mut egui::Ui, id_salt: &str, audio: &mut ConsoleAudioEngine) {
    let ch_count = audio.config.input_channels.clamp(1, 64);
    let label = audio
        .config
        .ltc_input_channel
        .map_or_else(|| "Off".to_string(), |c| format!("Ch {}", c + 1));
    let mut next = audio.config.ltc_input_channel;
    egui::ComboBox::from_id_salt(id_salt)
        .selected_text(label)
        .width(64.0)
        .show_ui(ui, |ui| {
            if ui.selectable_label(next.is_none(), "Off").clicked() {
                next = None;
            }
            for ch in 0..ch_count {
                if ui
                    .selectable_label(next == Some(ch), format!("Ch {}", ch + 1))
                    .clicked()
                {
                    next = Some(ch);
                }
            }
        });
    if next != audio.config.ltc_input_channel {
        audio.set_ltc_input_channel(next);
    }
}

fn draw_ltc_out_channel_combo(ui: &mut egui::Ui, id_salt: &str, audio: &mut ConsoleAudioEngine) {
    let ch_count = audio.config.output_channels.clamp(1, 64);
    let cur = audio.ltc_output_channel();
    let label = cur.map_or_else(|| "Off".to_string(), |c| format!("Out {}", c + 1));
    let mut next = cur;
    egui::ComboBox::from_id_salt(id_salt)
        .selected_text(label)
        .width(64.0)
        .show_ui(ui, |ui| {
            if ui.selectable_label(next.is_none(), "Off").clicked() {
                next = None;
            }
            for ch in 0..ch_count {
                if ui
                    .selectable_label(next == Some(ch), format!("Out {}", ch + 1))
                    .clicked()
                {
                    next = Some(ch);
                }
            }
        });
    if next != cur {
        audio.set_ltc_output_channel(next);
    }
}

fn apply_recorder_ui_config(
    rec: &mut ShowRecorderEngine,
    audio: &ConsoleAudioEngine,
    ui_state: &ConsoleUiState,
    snap: &TelemetrySnapshot,
) {
    let primary = ui_state.recorder_primary_dir.trim();
    if !primary.is_empty() {
        rec.config.primary_dir = PathBuf::from(primary);
    }
    let sec = ui_state.recorder_secondary_dir.trim();
    rec.config.secondary_dir = (!sec.is_empty()).then(|| PathBuf::from(sec));
    let audio_st = audio.status();
    let hw_sr = if audio_st.running {
        audio_st.sample_rate
    } else {
        audio.config.sample_rate.max(snap.sample_rate).max(44_100)
    };
    if ui_state.recorder_use_src_96_48 {
        rec.config.input_sample_rate = if audio_st.running { hw_sr } else { 96_000 };
        rec.config.record_sample_rate = 48_000;
    } else {
        rec.config.input_sample_rate = hw_sr;
        rec.config.record_sample_rate = hw_sr;
    }
    if rec.config.channel_configs.is_empty() {
        rec.config = RecorderConfig::default();
    }
}

fn draw_waveform_lane(
    painter: &egui::Painter,
    rect: Rect,
    peaks: &[(f32, f32)],
    colors: &[[u8; 3]],
    playhead_frac: f32,
) {
    painter.rect_filled(rect, 3.0, BG);
    painter.rect_stroke(rect, 3.0, Stroke::new(1.0, DIVIDER), StrokeKind::Inside);
    let mid_y = rect.center().y;
    painter.hline(rect.x_range(), mid_y, Stroke::new(1.0, DIVIDER));

    if peaks.is_empty() {
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            "No waveform loaded",
            FontId::proportional(10.5),
            MUTED,
        );
    } else {
        let n = peaks.len();
        let col_w = (rect.width() / n as f32).max(1.0);
        let half_h = rect.height() * 0.44;
        for (i, &(lo, hi)) in peaks.iter().enumerate() {
            let x = rect.left() + i as f32 * col_w;
            let y0 = mid_y - hi.clamp(0.0, 1.0) * half_h;
            let y1 = mid_y - lo.clamp(-1.0, 0.0) * half_h;
            let col = colors
                .get(i)
                .map(|c| Color32::from_rgb(c[0], c[1], c[2]))
                .unwrap_or(ACCENT_BLUE);
            painter.line_segment(
                [Pos2::new(x, y0), Pos2::new(x, y1.max(y0 + 1.0))],
                Stroke::new(col_w.min(2.5), col),
            );
        }
    }
    let px = rect.left() + playhead_frac.clamp(0.0, 1.0) * rect.width();
    painter.vline(px, rect.y_range(), Stroke::new(1.5, GOLD));
}

fn draw_automation_lane(
    painter: &egui::Painter,
    rect: Rect,
    lane: &combine_engine::show_automation::AutomationLane,
    max_frames: f32,
    playhead_frac: f32,
) {
    painter.rect_filled(rect, 3.0, BG);
    painter.rect_stroke(rect, 3.0, Stroke::new(1.0, DIVIDER), StrokeKind::Inside);

    if lane.breakpoints.is_empty() {
        return;
    }

    let (min_v, max_v) = lane
        .breakpoints
        .iter()
        .fold((f32::MAX, f32::MIN), |(lo, hi), bp| {
            (lo.min(bp.value), hi.max(bp.value))
        });
    let span = (max_v - min_v).abs().max(1.0);
    let pad_y = 5.0;
    let usable_h = (rect.height() - pad_y * 2.0).max(4.0);
    let to_y = |v: f32| -> f32 {
        let norm = ((v - min_v) / span).clamp(0.0, 1.0);
        rect.bottom() - pad_y - norm * usable_h
    };

    let mut pts = Vec::with_capacity(lane.breakpoints.len() + 2);
    for bp in &lane.breakpoints {
        let x = rect.left() + (bp.frame as f32 / max_frames).clamp(0.0, 1.0) * rect.width();
        pts.push(Pos2::new(x, to_y(bp.value)));
    }
    if pts.len() >= 2 {
        painter.add(egui::Shape::line(pts.clone(), Stroke::new(1.6, ACCENT_BLUE)));
    }
    for p in pts {
        painter.circle_filled(p, 3.0, GOLD);
    }
    let px = rect.left() + playhead_frac.clamp(0.0, 1.0) * rect.width();
    painter.vline(px, rect.y_range(), Stroke::new(1.2, GOLD));
}

pub fn render_foh_calibration(
    ui: &mut egui::Ui,
    cal: &mut FohCalibrationEngine,
    rec: &mut ShowRecorderEngine,
    audio: &mut ConsoleAudioEngine,
    ctrl: &mut ShowControlEngine,
    store: &mut TelemetryStore,
    ui_state: &mut ConsoleUiState,
) {
    let rec_st = rec.status();
    let active_tele = if rec_st.recording {
        rec_st.mastering
    } else {
        cal.mastering_telemetry
    };

    // Header bar
    egui::Frame::new()
        .fill(PANEL)
        .stroke(Stroke::new(1.0, DIVIDER))
        .corner_radius(4.0)
        .inner_margin(egui::Margin::symmetric(10, 7))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new("FOH ACOUSTIC CALIBRATION & VOICEENHANCE")
                        .size(12.5)
                        .strong()
                        .color(TEXT),
                );
                if cal.rta.frames_analyzed > 0 {
                    pill(ui, "RTA ACTIVE", OK_FILL, OK_LINE, OK_GREEN);
                } else {
                    pill(ui, "RTA STANDBY", PANEL_RAISE, DIVIDER, MUTED);
                }
                pill(
                    ui,
                    &format!("NOTCHES {}/{}", cal.notch_bank.active_count(), MAX_FEEDBACK_NOTCHES),
                    if cal.notch_bank.active_count() > 0 { WARN_FILL } else { PANEL_RAISE },
                    if cal.notch_bank.active_count() > 0 { WARN_LINE } else { DIVIDER },
                    if cal.notch_bank.active_count() > 0 { WARN_AMBER } else { MUTED },
                );
                pill(
                    ui,
                    &format!(
                        "{:.1} LUFS · {:.1} dBTP",
                        active_tele.lufs_integrated, active_tele.true_peak_dbtp
                    ),
                    INFO_FILL,
                    INFO_LINE,
                    AUDIOLINK_CYAN,
                );
                if cal.talkback.enabled {
                    pill(ui, "VOICEENHANCE LIVE", OK_FILL, OK_LINE, OK_GREEN);
                } else if cal.talkback.photon_exe.is_some() {
                    pill(ui, "PHOTON READY", INFO_FILL, INFO_LINE, ACCENT_BLUE);
                } else {
                    pill(ui, "LOCAL VE DSP", PANEL_RAISE, DIVIDER, MUTED);
                }
                pill(
                    ui,
                    cal.ab_sync.active_slot.label(),
                    if cal.ab_sync.active_slot == SoundcheckAbSlot::SoundcheckB {
                        INFO_FILL
                    } else {
                        PANEL_RAISE
                    },
                    if cal.ab_sync.active_slot == SoundcheckAbSlot::SoundcheckB {
                        AUDIOLINK_CYAN
                    } else {
                        DIVIDER
                    },
                    if cal.ab_sync.active_slot == SoundcheckAbSlot::SoundcheckB {
                        AUDIOLINK_CYAN
                    } else {
                        TEXT_2
                    },
                );
            });
        });

    let avail = ui.available_rect_before_wrap();
    let gap = 8.0;
    let right_w = 430.0;
    let left_w = (avail.width() - right_w - gap).max(420.0);
    let left_rect = Rect::from_min_size(avail.min, Vec2::new(left_w, avail.height()));
    let right_rect = Rect::from_min_size(
        Pos2::new(left_rect.right() + gap, avail.top()),
        Vec2::new(right_w, avail.height()),
    );

    // Left Column: RTA vs Target Plot + Auto-EQ Suggestions + Feedback-Notch Filter Bank
    ui.scope_builder(egui::UiBuilder::new().max_rect(left_rect), |ui| {
        egui::Frame::new()
            .fill(PANEL)
            .stroke(Stroke::new(1.0, DIVIDER))
            .corner_radius(4.0)
            .inner_margin(egui::Margin::same(10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.set_min_height((left_rect.height() - 22.0).max(200.0));

                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new("31-BAND RTA vs REFERENCE TARGET")
                            .size(11.5)
                            .strong()
                            .color(TEXT),
                    );
                    ui.separator();
                    for &t in RtaReferenceTarget::ALL {
                        if ui
                            .selectable_label(
                                cal.reference_target == t,
                                RichText::new(t.label()).size(10.5),
                            )
                            .clicked()
                        {
                            cal.reference_target = t;
                            cal.recompute_auto_eq();
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("Reset Peaks").clicked() {
                            cal.rta.reset_peaks();
                        }
                    });
                });

                let (rta_rect, _) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width(), 205.0),
                    egui::Sense::hover(),
                );
                let target_curve = cal.rta.aligned_target_curve(cal.reference_target);
                draw_rta_plot(ui.painter(), rta_rect, cal, &target_curve);

                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new("AUTO-EQ SUGGESTIONS")
                            .size(11.0)
                            .strong()
                            .color(TEXT),
                    );
                    if ui.button("Compute Auto-EQ").clicked() {
                        cal.recompute_auto_eq();
                    }
                    if ui.button("Apply to Mastering EQ").clicked() {
                        cal.apply_auto_eq_to_mastering(Some(rec));
                        ui_state.cal_status_note = Some("Applied Auto-EQ to 2-Track Mastering Chain".into());
                    }
                    let gig = store.snapshot.as_ref().is_some_and(|s| s.gig_mode);
                    if ui
                        .add_enabled(ui_state.foh_control_enabled && !gig, egui::Button::new("Send to Engine"))
                        .clicked()
                    {
                        let cmd = cal.build_master_control_cmd();
                        match store.pipe.send_master_control(cmd, gig) {
                            Ok(()) => ui_state.cal_status_note = Some("Sent Auto-EQ MasterControlCmd via pipe".into()),
                            Err(e) => ui_state.cal_status_note = Some(e),
                        }
                    }
                    if ui.button("Reset EQ").clicked() {
                        cal.reset_auto_eq(Some(rec));
                        ui_state.cal_status_note = Some("Reset Mastering EQ flat".into());
                    }
                });

                egui::Frame::new()
                    .fill(BG)
                    .stroke(Stroke::new(1.0, DIVIDER))
                    .corner_radius(3.0)
                    .inner_margin(egui::Margin::same(6))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        if cal.auto_eq.is_empty() {
                            ui.label(
                                RichText::new("Measured RTA within ±1.2 dB of reference target (no cuts/boosts needed)")
                                    .size(10.5)
                                    .color(OK_GREEN),
                            );
                        } else {
                            for s in &cal.auto_eq {
                                let col = if s.gain_db < 0.0 { WARN_AMBER } else { AUDIOLINK_CYAN };
                                ui.label(
                                    RichText::new(format!(
                                        "Band {} · {:>6.0} Hz · Q {:.2} · {:+.1} dB  ({})",
                                        s.band_idx + 1,
                                        s.freq_hz,
                                        s.q,
                                        s.gain_db,
                                        s.reason
                                    ))
                                    .monospace()
                                    .size(10.5)
                                    .color(col),
                                );
                            }
                        }
                    });

                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new("FEEDBACK-NOTCH FILTER BANK")
                            .size(11.0)
                            .strong()
                            .color(TEXT),
                    );
                    if ui.checkbox(&mut cal.notch_bank.enabled, "Enabled").changed() {
                        cal.notch_bank.rebuild_filters();
                    }
                    ui.checkbox(&mut cal.notch_bank.auto_hunt, "Auto-Hunt");
                    ui.checkbox(&mut cal.notch_bank.frozen, "Freeze");
                    ui.label(RichText::new("Sens").size(10.0).color(MUTED));
                    ui.add(
                        egui::DragValue::new(&mut cal.notch_bank.sensitivity_db)
                            .range(4.0..=24.0)
                            .speed(0.5)
                            .suffix(" dB"),
                    );
                    if ui.button("Clear Unlocked").clicked() {
                        cal.notch_bank.clear_unlocked();
                    }
                    if ui.button("Clear All").clicked() {
                        cal.notch_bank.clear_all();
                    }
                });

                ui.horizontal(|ui| {
                    ui.label(RichText::new("Manual Notch").size(10.0).color(MUTED));
                    ui.add(
                        egui::DragValue::new(&mut ui_state.cal_manual_notch_hz)
                            .range(60.0..=16_000.0)
                            .speed(25.0)
                            .suffix(" Hz"),
                    );
                    if ui.small_button("+ Add Notch").clicked() {
                        let _ = cal.notch_bank.add_notch(
                            ui_state.cal_manual_notch_hz,
                            cal.notch_bank.default_q,
                            cal.notch_bank.default_depth_db,
                            0.0,
                        );
                    }
                });

                egui::ScrollArea::vertical()
                    .id_salt("cal-notches-scroll")
                    .show(ui, |ui| {
                        let mut changed = false;
                        for idx in 0..MAX_FEEDBACK_NOTCHES {
                            let mut slot = cal.notch_bank.slots[idx].clone();
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(format!("N{}", idx + 1))
                                        .monospace()
                                        .size(10.5)
                                        .color(if slot.active { DANGER_RED } else { MUTED }),
                                );
                                changed |= ui.checkbox(&mut slot.active, "").changed();
                                changed |= ui.toggle_value(&mut slot.locked, "Lock").changed();
                                changed |= ui
                                    .add(
                                        egui::DragValue::new(&mut slot.freq_hz)
                                            .range(40.0..=18_000.0)
                                            .speed(10.0)
                                            .suffix(" Hz"),
                                    )
                                    .changed();
                                changed |= ui
                                    .add(
                                        egui::DragValue::new(&mut slot.q)
                                            .range(2.0..=30.0)
                                            .speed(0.2)
                                            .prefix("Q "),
                                    )
                                    .changed();
                                changed |= ui
                                    .add(
                                        egui::DragValue::new(&mut slot.depth_db)
                                            .range(-24.0..=-1.0)
                                            .speed(0.5)
                                            .suffix(" dB"),
                                    )
                                    .changed();
                                if slot.detected_prominence_db > 0.0 {
                                    ui.label(
                                        RichText::new(format!("+{:.1} dB peak", slot.detected_prominence_db))
                                            .monospace()
                                            .size(10.0)
                                            .color(WARN_AMBER),
                                    );
                                }
                            });
                            if changed {
                                cal.notch_bank.slots[idx] = slot;
                            }
                        }
                        if changed {
                            cal.notch_bank.rebuild_filters();
                        }
                    });
            });
    });

    // Right Column: ITU-R BS.1770-4 LUFS + TruePeak Limiter, Photon VoiceEnhance Talkback, Virtual Soundcheck A/B Sync
    ui.scope_builder(egui::UiBuilder::new().max_rect(right_rect), |ui| {
        egui::Frame::new()
            .fill(PANEL)
            .stroke(Stroke::new(1.0, DIVIDER))
            .corner_radius(4.0)
            .inner_margin(egui::Margin::same(10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.set_min_height((right_rect.height() - 22.0).max(200.0));

                egui::ScrollArea::vertical()
                    .id_salt("cal-right-scroll")
                    .show(ui, |ui| {
                        // 1. ITU-R BS.1770-4 LUFS + 4x True Peak Limiter
                        ui.label(
                            RichText::new("ITU-R BS.1770-4 LUFS & 4x TRUE PEAK LIMITER")
                                .size(11.5)
                                .strong()
                                .color(TEXT),
                        );
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            kv_badge(
                                ui,
                                "LUFS-I",
                                &format!("{:.1}", active_tele.lufs_integrated),
                                AUDIOLINK_CYAN,
                            );
                            kv_badge(
                                ui,
                                "M",
                                &format!("{:.1}", active_tele.lufs_momentary),
                                TEXT_2,
                            );
                            kv_badge(
                                ui,
                                "S",
                                &format!("{:.1}", active_tele.lufs_short_term),
                                TEXT_2,
                            );
                            kv_badge(
                                ui,
                                "dBTP",
                                &format!("{:.1}", active_tele.true_peak_dbtp),
                                if active_tele.true_peak_dbtp > -0.3 {
                                    DANGER_RED
                                } else {
                                    OK_GREEN
                                },
                            );
                        });
                        ui.horizontal(|ui| {
                            let delta = active_tele.lufs_integrated - cal.target_lufs;
                            kv_badge(
                                ui,
                                "DELTA",
                                &format!("{:+.1} LU", delta),
                                if delta.abs() <= 1.5 { OK_GREEN } else { WARN_AMBER },
                            );
                            kv_badge(
                                ui,
                                "LIM GR",
                                &format!("{:.1} dB", active_tele.limiter_gr_db),
                                WARN_AMBER,
                            );
                            kv_badge(
                                ui,
                                "COMP GR",
                                &format!("{:.1} dB", active_tele.comp_gr_db),
                                ACCENT_BLUE,
                            );
                        });

                        let mut m = cal.mastering_settings;
                        let mut m_dirty = false;
                        ui.horizontal(|ui| {
                            m_dirty |= ui.checkbox(&mut m.bypass, "Bypass").changed();
                            m_dirty |= ui.checkbox(&mut m.comp_enabled, "Comp").changed();
                            m_dirty |= ui.checkbox(&mut m.limiter_enabled, "TruePeak Lim").changed();
                        });
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Target LUFS").size(10.5).color(MUTED));
                            ui.add(
                                egui::Slider::new(&mut cal.target_lufs, -24.0..=-6.0)
                                    .fixed_decimals(1)
                                    .suffix(" LUFS"),
                            );
                        });
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Ceiling dBTP").size(10.5).color(MUTED));
                            m_dirty |= ui
                                .add(
                                    egui::Slider::new(&mut m.limiter_ceiling_dbtp, -12.0..=0.0)
                                        .fixed_decimals(1)
                                        .suffix(" dBTP"),
                                )
                                .changed();
                        });
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Comp Thresh").size(10.5).color(MUTED));
                            m_dirty |= ui
                                .add(
                                    egui::Slider::new(&mut m.comp_threshold_db, -36.0..=0.0)
                                        .fixed_decimals(1)
                                        .suffix(" dB"),
                                )
                                .changed();
                        });
                        if m_dirty {
                            cal.apply_mastering_settings(m, Some(rec));
                        }

                        ui.separator();

                        // 2. Photon VoiceEnhance Live Mic Talkback Toggle
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("PHOTON VOICEENHANCE TALKBACK")
                                    .size(11.5)
                                    .strong()
                                    .color(TEXT),
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if cal.talkback.enabled {
                                    pill(ui, "MIC LIVE", OK_FILL, OK_LINE, OK_GREEN);
                                } else {
                                    pill(ui, "MUTED", PANEL_RAISE, DIVIDER, MUTED);
                                }
                            });
                        });
                        ui.add_space(3.0);

                        let tb_btn = egui::Button::new(
                            RichText::new(if cal.talkback.enabled {
                                "TALKBACK ACTIVE  (Click to Mute)"
                            } else {
                                "TALKBACK MUTED  (Click for VoiceEnhance Live)"
                            })
                            .size(12.0)
                            .strong()
                            .color(if cal.talkback.enabled { Color32::WHITE } else { TEXT }),
                        )
                        .min_size(Vec2::new(ui.available_width(), 30.0))
                        .fill(if cal.talkback.enabled {
                            Color32::from_rgb(0x1B, 0x5E, 0x3A)
                        } else {
                            PANEL_RAISE
                        })
                        .stroke(Stroke::new(
                            1.2,
                            if cal.talkback.enabled { OK_GREEN } else { DIVIDER },
                        ))
                        .corner_radius(4.0);
                        if ui.add(tb_btn).clicked() {
                            cal.talkback.toggle(&ctrl.bridge);
                        }

                        ui.add_space(4.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new("Preset").size(10.0).color(MUTED));
                            for &preset in VoiceEnhancePreset::ALL {
                                if ui
                                    .selectable_label(
                                        cal.talkback.preset == preset,
                                        RichText::new(preset.label()).size(10.0),
                                    )
                                    .clicked()
                                {
                                    cal.talkback.preset = preset;
                                    cal.talkback.recompute_dsp(cal.sample_rate);
                                }
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Mic Ch").size(10.0).color(MUTED));
                            let mut mic_i = (cal.talkback.mic_channel + 1) as i32;
                            if ui.add(egui::DragValue::new(&mut mic_i).range(1..=64)).changed() {
                                cal.talkback.mic_channel = mic_i.clamp(1, 64) as usize - 1;
                            }
                            ui.label(RichText::new("dLive TB Ch").size(10.0).color(MUTED));
                            let mut ch_i = cal.talkback.dlive_talkback_ch as i32;
                            if ui.add(egui::DragValue::new(&mut ch_i).range(1..=128)).changed() {
                                cal.talkback.dlive_talkback_ch = ch_i.clamp(1, 128) as u8;
                            }
                            ui.label(RichText::new("Duck").size(10.0).color(MUTED));
                            ui.add(
                                egui::DragValue::new(&mut cal.talkback.duck_program_db)
                                    .range(-24.0..=0.0)
                                    .speed(0.5)
                                    .suffix(" dB"),
                            );
                        });
                        ui.label(
                            RichText::new(format!(
                                "{} · {}",
                                cal.talkback.algorithm().label(),
                                cal.talkback.status_note
                            ))
                            .size(10.0)
                            .color(MUTED),
                        );
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Denoise").size(10.0).color(MUTED));
                            ui.add(egui::Slider::new(&mut cal.talkback.denoise, 0.0..=1.0).fixed_decimals(2));
                        });
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Dereverb").size(10.0).color(MUTED));
                            ui.add(egui::Slider::new(&mut cal.talkback.dereverb_room, 0.0..=1.0).fixed_decimals(2));
                        });

                        ui.separator();

                        // 3. Virtual Soundcheck A/B Snapshot Sync with dLive Scenes
                        ui.label(
                            RichText::new("VIRTUAL SOUNDCHECK A/B & dLIVE SCENE SYNC")
                                .size(11.5)
                                .strong()
                                .color(TEXT),
                        );
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("A (Live) Sc").size(10.5).color(MUTED));
                            let mut sa = cal.ab_sync.slot_a.dlive_scene as i32;
                            if ui.add(egui::DragValue::new(&mut sa).range(1..=500)).changed() {
                                cal.ab_sync.slot_a.dlive_scene = sa.clamp(1, 500) as u16;
                            }
                            ui.label(RichText::new("B (Soundcheck) Sc").size(10.5).color(MUTED));
                            let mut sb = cal.ab_sync.slot_b.dlive_scene as i32;
                            if ui.add(egui::DragValue::new(&mut sb).range(1..=500)).changed() {
                                cal.ab_sync.slot_b.dlive_scene = sb.clamp(1, 500) as u16;
                            }
                        });
                        ui.checkbox(
                            &mut cal.ab_sync.auto_sync_chapter_scenes,
                            "Auto-sync playback chapter scene recalls → dLive",
                        );

                        let is_a = cal.ab_sync.active_slot == SoundcheckAbSlot::LiveA;
                        ui.horizontal(|ui| {
                            let btn_a = egui::Button::new(
                                RichText::new(format!(
                                    "A · LIVE FOH (Sc {:03})",
                                    cal.ab_sync.slot_a.dlive_scene
                                ))
                                .size(11.0)
                                .strong()
                                .color(if is_a { TEXT } else { MUTED }),
                            )
                            .fill(if is_a { OK_FILL } else { PANEL_RAISE })
                            .stroke(Stroke::new(1.0, if is_a { OK_GREEN } else { DIVIDER }));
                            if ui.add(btn_a).clicked() {
                                let take = ui_state.last_take_dir.clone();
                                match cal.switch_ab_snapshot(
                                    SoundcheckAbSlot::LiveA,
                                    rec,
                                    audio,
                                    ctrl,
                                    take.as_deref(),
                                    ui_state.loop_virtual_soundcheck,
                                ) {
                                    Ok(sc) => ui_state.cal_status_note = Some(format!("Switched A (Live) → dLive Sc {sc:03}")),
                                    Err(e) => ui_state.cal_status_note = Some(e),
                                }
                            }

                            let btn_b = egui::Button::new(
                                RichText::new(format!(
                                    "B · SOUNDCHECK (Sc {:03})",
                                    cal.ab_sync.slot_b.dlive_scene
                                ))
                                .size(11.0)
                                .strong()
                                .color(if !is_a { AUDIOLINK_CYAN } else { MUTED }),
                            )
                            .fill(if !is_a { INFO_FILL } else { PANEL_RAISE })
                            .stroke(Stroke::new(1.0, if !is_a { AUDIOLINK_CYAN } else { DIVIDER }));
                            if ui.add(btn_b).clicked() {
                                let take = ui_state.last_take_dir.clone();
                                match cal.switch_ab_snapshot(
                                    SoundcheckAbSlot::SoundcheckB,
                                    rec,
                                    audio,
                                    ctrl,
                                    take.as_deref(),
                                    ui_state.loop_virtual_soundcheck,
                                ) {
                                    Ok(sc) => ui_state.cal_status_note = Some(format!("Switched B (Soundcheck) → dLive Sc {sc:03}")),
                                    Err(e) => ui_state.cal_status_note = Some(e),
                                }
                            }
                        });
                        ui.label(
                            RichText::new(&cal.ab_sync.last_sync_status)
                                .monospace()
                                .size(10.0)
                                .color(AUDIOLINK_CYAN),
                        );
                        if let Some(ref note) = ui_state.cal_status_note {
                            ui.label(RichText::new(note).size(10.0).color(TEXT_2));
                        }
                    });
            });
    });

    ui.allocate_rect(avail, egui::Sense::hover());
}

fn draw_rta_plot(
    painter: &egui::Painter,
    rect: Rect,
    cal: &FohCalibrationEngine,
    target_curve: &[f32; RTA_BAND_COUNT],
) {
    painter.rect_filled(rect, 3.0, BG);
    painter.rect_stroke(rect, 3.0, Stroke::new(1.0, DIVIDER), StrokeKind::Inside);

    let pad_l = 32.0;
    let pad_r = 10.0;
    let pad_t = 10.0;
    let pad_b = 20.0;
    let plot = Rect::from_min_max(
        Pos2::new(rect.left() + pad_l, rect.top() + pad_t),
        Pos2::new(rect.right() - pad_r, rect.bottom() - pad_b),
    );
    if plot.width() <= 10.0 || plot.height() <= 10.0 {
        return;
    }

    let min_db = -72.0f32;
    let max_db = 6.0f32;
    let db_to_y = |db: f32| -> f32 {
        let norm = ((db - min_db) / (max_db - min_db)).clamp(0.0, 1.0);
        plot.bottom() - norm * plot.height()
    };
    let freq_to_x = |hz: f32| -> f32 {
        let lo = 20.0f32.ln();
        let hi = 20_000.0f32.ln();
        let t = ((hz.clamp(20.0, 20_000.0).ln() - lo) / (hi - lo)).clamp(0.0, 1.0);
        plot.left() + t * plot.width()
    };

    // dB grid lines
    for &db in &[0.0f32, -12.0, -24.0, -36.0, -48.0, -60.0] {
        let y = db_to_y(db);
        painter.hline(plot.x_range(), y, Stroke::new(1.0, DIVIDER.gamma_multiply(0.55)));
        painter.text(
            Pos2::new(rect.left() + 4.0, y),
            egui::Align2::LEFT_CENTER,
            format!("{db:.0}"),
            FontId::monospace(8.5),
            MUTED,
        );
    }

    // Frequency grid lines
    for &(hz, lbl) in &[
        (31.5, "31"),
        (63.0, "63"),
        (125.0, "125"),
        (250.0, "250"),
        (500.0, "500"),
        (1000.0, "1k"),
        (2000.0, "2k"),
        (4000.0, "4k"),
        (8000.0, "8k"),
        (16000.0, "16k"),
    ] {
        let x = freq_to_x(hz);
        painter.vline(x, plot.y_range(), Stroke::new(1.0, DIVIDER.gamma_multiply(0.45)));
        painter.text(
            Pos2::new(x, rect.bottom() - 8.0),
            egui::Align2::CENTER_CENTER,
            lbl,
            FontId::monospace(8.5),
            MUTED,
        );
    }

    // 31-band RTA bars + measured polyline + peak hold dots
    let bar_w = (plot.width() / (RTA_BAND_COUNT as f32) - 2.0).max(2.0);
    let mut meas_pts = Vec::with_capacity(RTA_BAND_COUNT);
    let mut targ_pts = Vec::with_capacity(RTA_BAND_COUNT);
    for i in 0..RTA_BAND_COUNT {
        let x = freq_to_x(RTA_BAND_FREQS_HZ[i]);
        let y_meas = db_to_y(cal.rta.bands_db[i]);
        let y_peak = db_to_y(cal.rta.peak_hold_db[i]);
        let y_targ = db_to_y(target_curve[i]);

        painter.rect_filled(
            Rect::from_min_max(
                Pos2::new(x - bar_w * 0.5, y_meas),
                Pos2::new(x + bar_w * 0.5, plot.bottom()),
            ),
            1.0,
            AUDIOLINK_CYAN.gamma_multiply(0.20),
        );
        painter.line_segment(
            [Pos2::new(x - bar_w * 0.45, y_peak), Pos2::new(x + bar_w * 0.45, y_peak)],
            Stroke::new(1.2, ACCENT_BLUE.gamma_multiply(0.75)),
        );
        meas_pts.push(Pos2::new(x, y_meas));
        targ_pts.push(Pos2::new(x, y_targ));
    }

    if targ_pts.len() >= 2 {
        painter.extend(egui::Shape::dashed_line(
            &targ_pts,
            Stroke::new(1.5, GOLD),
            5.0,
            4.0,
        ));
    }
    if meas_pts.len() >= 2 {
        painter.add(egui::Shape::line(meas_pts, Stroke::new(2.0, AUDIOLINK_CYAN)));
    }

    // Active feedback notch markers
    for slot in &cal.notch_bank.slots {
        if slot.active {
            let nx = freq_to_x(slot.freq_hz);
            painter.vline(nx, plot.y_range(), Stroke::new(1.4, DANGER_RED));
        }
    }
}
