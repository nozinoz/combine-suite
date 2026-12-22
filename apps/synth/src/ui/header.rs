//! Top Menu Bar (`SHL-009`) and Maschine-parity Transport/Header Bar (`SHL-006..SHL-008`).

use combine_synth::theme::*;
use crate::ui::widgets::{
    draw_stereo_meter_h, paint_combine_badge, paint_forage_logo, paint_icon, IconKind,
};
use combine_synth::model::{ForageProject, QuantizeGrid};
use eframe::egui::{self, Color32, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MainView {
    Workspace,
    Mixer,
}

pub enum HeaderAction {
    None,
    NewProject,
    OpenProject,
    SaveProject,
    SaveProjectAs,
    ExportWavMixdown,
    OpenAudioSettings,
    LoadDemoKit,
    ExportAudioLink,
    Undo,
    Redo,
    ToggleBrowser,
    ToggleMixer,
    SetPreset(WindowPreset),
    ToggleAudio,
    TogglePlay,
    Rewind,
    ToggleRecord,
    ToggleLoop,
    ToggleLink,
    ToggleMetronome,
    ToggleFollow,
    ToggleMidiKeyboard,
    CycleQuantize,
}

pub fn render_menu_bar(
    ui: &mut egui::Ui,
    project: &ForageProject,
    browser_open: bool,
    main_view: MainView,
    status_note: Option<&str>,
) -> HeaderAction {
    let mut action = HeaderAction::None;
    let rect = Rect::from_min_size(
        ui.cursor().min,
        Vec2::new(ui.available_width(), MENU_BAR_HEIGHT),
    );
    ui.allocate_rect(rect, Sense::hover());

    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, Color32::from_rgb(0x1E, 0x1E, 0x1E));
    painter.hline(rect.x_range(), rect.bottom(), Stroke::new(1.0, BLACK));

    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(Vec2::new(6.0, 1.0))));
    child.horizontal_centered(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        ui.visuals_mut().widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
        ui.visuals_mut().widgets.inactive.bg_fill = Color32::TRANSPARENT;
        ui.visuals_mut().widgets.inactive.bg_stroke = Stroke::NONE;
        ui.visuals_mut().widgets.hovered.weak_bg_fill = SURFACE_02;
        ui.visuals_mut().widgets.hovered.bg_fill = SURFACE_02;
        ui.visuals_mut().widgets.hovered.bg_stroke = Stroke::NONE;
        ui.visuals_mut().widgets.open.weak_bg_fill = SURFACE_02;
        ui.visuals_mut().widgets.open.bg_fill = SURFACE_02;

        ui.menu_button(
            egui::RichText::new("File").size(11.5).color(CONTENT_HIGH),
            |ui| {
                if ui.button("New Project").clicked() {
                    action = HeaderAction::NewProject;
                    ui.close();
                }
                if ui.button("Open Project (.forage)... (Ctrl+O)").clicked() {
                    action = HeaderAction::OpenProject;
                    ui.close();
                }
                if ui.button("Save Project (Ctrl+S)").clicked() {
                    action = HeaderAction::SaveProject;
                    ui.close();
                }
                if ui.button("Save Project As...").clicked() {
                    action = HeaderAction::SaveProjectAs;
                    ui.close();
                }
                ui.separator();
                if ui.button("Export WAV Mixdown...").clicked() {
                    action = HeaderAction::ExportWavMixdown;
                    ui.close();
                }
                if ui.button("Export AudioLink Bank + .cscript").clicked() {
                    action = HeaderAction::ExportAudioLink;
                    ui.close();
                }
                if ui.button("Load Warehouse Kit (Undoable)").clicked() {
                    action = HeaderAction::LoadDemoKit;
                    ui.close();
                }
                ui.separator();
                if ui.button("Audio & MIDI Settings...").clicked() {
                    action = HeaderAction::OpenAudioSettings;
                    ui.close();
                }
                ui.separator();
                let dirty_suffix = if project.data.dirty { "*" } else { "" };
                ui.label(
                    egui::RichText::new(format!("Project: {}{}", project.data.title, dirty_suffix))
                        .size(11.0)
                        .color(CONTENT_MED),
                );
            },
        );
        ui.menu_button(
            egui::RichText::new("Edit").size(11.5).color(CONTENT_HIGH),
            |ui| {
                if ui
                    .add_enabled(project.can_undo(), egui::Button::new("Undo (Ctrl+Z)"))
                    .clicked()
                {
                    action = HeaderAction::Undo;
                    ui.close();
                }
                if ui
                    .add_enabled(project.can_redo(), egui::Button::new("Redo (Ctrl+Y)"))
                    .clicked()
                {
                    action = HeaderAction::Redo;
                    ui.close();
                }
            },
        );
        ui.menu_button(
            egui::RichText::new("View").size(11.5).color(CONTENT_HIGH),
            |ui| {
                if ui
                    .button(if browser_open { "Hide Browser (B)" } else { "Show Browser (B)" })
                    .clicked()
                {
                    action = HeaderAction::ToggleBrowser;
                    ui.close();
                }
                if ui
                    .button(if main_view == MainView::Mixer {
                        "Show Workspace (M)"
                    } else {
                        "Show Mixer (M)"
                    })
                    .clicked()
                {
                    action = HeaderAction::ToggleMixer;
                    ui.close();
                }
                ui.separator();
                if ui.button("Size: Small (1194x631)").clicked() {
                    action = HeaderAction::SetPreset(WindowPreset::Small);
                    ui.close();
                }
                if ui.button("Size: Medium (1210x758)").clicked() {
                    action = HeaderAction::SetPreset(WindowPreset::Medium);
                    ui.close();
                }
                if ui.button("Size: Large (1500x930)").clicked() {
                    action = HeaderAction::SetPreset(WindowPreset::Large);
                    ui.close();
                }
            },
        );
        ui.menu_button(
            egui::RichText::new("Controller").size(11.5).color(CONTENT_HIGH),
            |ui| {
                if ui.button("Audio & MIDI Settings...").clicked() {
                    action = HeaderAction::OpenAudioSettings;
                    ui.close();
                }
                ui.separator();
                if ui.button("Toggle Link Sync").clicked() {
                    action = HeaderAction::ToggleLink;
                    ui.close();
                }
                if ui.button("Computer MIDI Keyboard").clicked() {
                    action = HeaderAction::ToggleMidiKeyboard;
                    ui.close();
                }
            },
        );
        ui.menu_button(
            egui::RichText::new("Help").size(11.5).color(CONTENT_HIGH),
            |ui| {
                ui.label("Combine:Forage (v0.5.0)");
                ui.label("Clean-room Rust Workstation");
            },
        );
        if let Some(note) = status_note {
            ui.add_space(12.0);
            ui.label(egui::RichText::new(note).size(10.5).color(SEMANTIC_GREEN));
        }
    });

    action
}

pub fn render_header_bar(
    ui: &mut egui::Ui,
    project: &mut ForageProject,
    browser_open: bool,
    main_view: MainView,
    playing: bool,
    recording: bool,
    audio_running: bool,
    link_tooltip: &str,
    master_peaks: (f32, f32),
    cpu_pct: f32,
) -> HeaderAction {
    let mut action = HeaderAction::None;
    let avail_w = ui.available_width();
    let bar_rect = Rect::from_min_size(ui.cursor().min, Vec2::new(avail_w, HEADER_HEIGHT));
    ui.allocate_rect(bar_rect, Sense::hover());

    let painter = ui.painter_at(bar_rect);
    painter.rect_filled(bar_rect, 0.0, SURFACE_01);
    painter.hline(bar_rect.x_range(), bar_rect.top(), Stroke::new(1.0, Color32::from_rgb(0x30, 0x30, 0x30)));
    painter.hline(bar_rect.x_range(), bar_rect.bottom(), Stroke::new(1.0, BLACK));

    // ---------------- Left Cluster (SHL-006) ----------------
    let collapsed = avail_w < LOGO_COLLAPSE_THRESHOLD;
    let logo_w = if collapsed { 36.0 } else { 98.0 };
    let logo_rect = Rect::from_min_size(
        Pos2::new(bar_rect.left() + 8.0, bar_rect.top() + 4.0),
        Vec2::new(logo_w, HEADER_HEIGHT - 8.0),
    );
    paint_forage_logo(&painter, logo_rect, collapsed);

    let mut lx = logo_rect.right() + 6.0;
    let sep_x = lx;
    painter.vline(sep_x, (bar_rect.top() + 6.0)..=(bar_rect.bottom() - 6.0), Stroke::new(1.0, SURFACE_00));
    lx += 8.0;

    let icon_btn = |ui: &mut egui::Ui, id: &str, x: f32, kind: IconKind, active: bool| -> egui::Response {
        let r = Rect::from_center_size(Pos2::new(x + 12.0, bar_rect.center().y), Vec2::splat(24.0));
        let resp = ui.interact(r, ui.make_persistent_id(id), Sense::click());
        let col = if active {
            CONTENT_HIGH
        } else if resp.hovered() {
            CONTENT_MED
        } else {
            CONTENT_LOW
        };
        if active {
            ui.painter().rect_filled(r.shrink(2.0), 2.0, SURFACE_02);
        }
        paint_icon(ui.painter(), r.center(), 15.0, kind, col);
        resp
    };

    let menu_dots_resp = icon_btn(ui, "hdr_menu", lx, IconKind::MenuDots, false);
    menu_dots_resp.context_menu(|ui| {
        if ui.button("New Project").clicked() {
            action = HeaderAction::NewProject;
            ui.close();
        }
        if ui.button("Open Project (.forage)...").clicked() {
            action = HeaderAction::OpenProject;
            ui.close();
        }
        if ui.button("Save Project").clicked() {
            action = HeaderAction::SaveProject;
            ui.close();
        }
        if ui.button("Export WAV Mixdown...").clicked() {
            action = HeaderAction::ExportWavMixdown;
            ui.close();
        }
        ui.separator();
        if ui.add_enabled(project.can_undo(), egui::Button::new("Undo")).clicked() {
            action = HeaderAction::Undo;
            ui.close();
        }
        if ui.add_enabled(project.can_redo(), egui::Button::new("Redo")).clicked() {
            action = HeaderAction::Redo;
            ui.close();
        }
        ui.separator();
        if ui.button("Toggle Browser").clicked() {
            action = HeaderAction::ToggleBrowser;
            ui.close();
        }
        if ui.button("Toggle Mixer").clicked() {
            action = HeaderAction::ToggleMixer;
            ui.close();
        }
        if ui.button("Audio & MIDI Settings...").clicked() {
            action = HeaderAction::OpenAudioSettings;
            ui.close();
        }
        if ui.button("Toggle Audio Engine").clicked() {
            action = HeaderAction::ToggleAudio;
            ui.close();
        }
        if ui.button("Export AudioLink Bank + .cscript").clicked() {
            action = HeaderAction::ExportAudioLink;
            ui.close();
        }
    });
    if menu_dots_resp.clicked() {
        egui::Popup::open_id(ui.ctx(), menu_dots_resp.id);
    }
    lx += 28.0;
    if icon_btn(ui, "hdr_browser", lx, IconKind::BrowserToggle, browser_open).clicked() {
        action = HeaderAction::ToggleBrowser;
    }
    lx += 28.0;
    if icon_btn(ui, "hdr_mixer", lx, IconKind::MixerToggle, main_view == MainView::Mixer).clicked() {
        action = HeaderAction::ToggleMixer;
    }

    // ---------------- Right Cluster (SHL-008) ----------------
    let badge_w = 34.0;
    let badge_rect = Rect::from_min_size(
        Pos2::new(bar_rect.right() - badge_w - 6.0, bar_rect.top() + 4.0),
        Vec2::new(badge_w, HEADER_HEIGHT - 8.0),
    );
    paint_combine_badge(&painter, badge_rect);

    let pwr_rect = Rect::from_center_size(
        Pos2::new(badge_rect.left() - 18.0, bar_rect.center().y),
        Vec2::splat(24.0),
    );
    let pwr_resp = ui.interact(pwr_rect, ui.make_persistent_id("hdr_audio_pwr"), Sense::click());
    let pwr_col = if audio_running {
        CONTENT_HIGH
    } else if pwr_resp.hovered() {
        CONTENT_MED
    } else {
        CONTENT_LOW
    };
    paint_icon(&painter, pwr_rect.center(), 15.0, IconKind::Power, pwr_col);
    if pwr_resp.clicked() {
        action = HeaderAction::ToggleAudio;
    }

    // Master Level & CPU recessed pill
    let meter_box_w = 104.0;
    let meter_box = Rect::from_center_size(
        Pos2::new(pwr_rect.left() - 12.0 - meter_box_w * 0.5, bar_rect.center().y),
        Vec2::new(meter_box_w, 26.0),
    );
    painter.rect_filled(meter_box, 2.0, SURFACE_00);
    painter.rect_stroke(meter_box, 2.0, Stroke::new(1.0, BORDER_LOW), StrokeKind::Inside);

    // Master stereo horizontal meter + draggable volume thumb
    let mtr_rect = Rect::from_min_size(
        Pos2::new(meter_box.left() + 6.0, meter_box.top() + 6.0),
        Vec2::new(66.0, 14.0),
    );
    draw_stereo_meter_h(&painter, mtr_rect, master_peaks.0, master_peaks.1);

    let vol_resp = ui.interact(mtr_rect.expand(2.0), ui.make_persistent_id("hdr_master_vol"), Sense::drag());
    if vol_resp.dragged() {
        let norm = ((ui.input(|i| i.pointer.hover_pos()).map(|p| p.x).unwrap_or(mtr_rect.right())
            - mtr_rect.left())
            / mtr_rect.width())
        .clamp(0.0, 1.0);
        let db = norm * 66.0 - 60.0;
        project.data.master_volume_db = db;
    }
    let vol_norm = ((project.data.master_volume_db + 60.0) / 66.0).clamp(0.0, 1.0);
    let thumb_x = mtr_rect.left() + vol_norm * mtr_rect.width();
    painter.rect_filled(
        Rect::from_center_size(Pos2::new(thumb_x, mtr_rect.center().y), Vec2::new(4.0, 16.0)),
        1.0,
        CONTENT_MED,
    );

    // CPU meter bar + label
    let cpu_rect = Rect::from_min_size(
        Pos2::new(mtr_rect.right() + 6.0, meter_box.top() + 4.0),
        Vec2::new(18.0, 10.0),
    );
    painter.rect_filled(cpu_rect, 1.0, SURFACE_DEEP);
    let cpu_fill = (cpu_pct / 100.0).clamp(0.04, 1.0);
    painter.rect_filled(
        Rect::from_min_size(cpu_rect.min, Vec2::new(cpu_rect.width() * cpu_fill, cpu_rect.height())),
        1.0,
        if cpu_pct > 75.0 { SEMANTIC_RED } else { CONTENT_MED },
    );
    painter.text(
        Pos2::new(cpu_rect.center().x, meter_box.bottom() - 2.0),
        egui::Align2::CENTER_BOTTOM,
        "CPU",
        FontId::proportional(8.0),
        CONTENT_SUB,
    );

    // ---------------- Center Transport & Display (SHL-007) ----------------
    let disp_w = 505.0f32.min((meter_box.left() - lx - 170.0).max(340.0));
    let trans_w = 135.0;
    let group_total_w = trans_w + 10.0 + disp_w;
    let center_x = bar_rect.center().x.max(lx + 40.0 + group_total_w * 0.5);
    let trans_left = center_x - group_total_w * 0.5;

    // Rewind, Play, Restart, Record, Loop
    let t_btns = [
        ("hdr_rw", IconKind::Rewind, false, HeaderAction::Rewind),
        ("hdr_play", IconKind::Play, playing, HeaderAction::TogglePlay),
        ("hdr_rst", IconKind::Restart, false, HeaderAction::Rewind),
        ("hdr_rec", IconKind::Record, recording, HeaderAction::ToggleRecord),
        ("hdr_loop", IconKind::Loop, project.data.loop_enabled, HeaderAction::ToggleLoop),
    ];
    for (i, (id, kind, active, act)) in t_btns.into_iter().enumerate() {
        let r = Rect::from_center_size(
            Pos2::new(trans_left + 13.0 + i as f32 * 26.0, bar_rect.center().y),
            Vec2::splat(24.0),
        );
        let resp = ui.interact(r, ui.make_persistent_id(id), Sense::click());
        let col = if active {
            if matches!(kind, IconKind::Record) {
                SEMANTIC_RED
            } else {
                CONTENT_HIGH
            }
        } else if resp.hovered() {
            CONTENT_MED
        } else {
            CONTENT_LOW
        };
        paint_icon(&painter, r.center(), 14.0, kind, col);
        if resp.clicked() {
            action = act;
        }
    }

    // Dark recessed center display pill
    let disp_rect = Rect::from_center_size(
        Pos2::new(trans_left + trans_w + 10.0 + disp_w * 0.5, bar_rect.center().y),
        Vec2::new(disp_w, 26.0),
    );
    painter.rect_filled(disp_rect, 2.0, SURFACE_00);
    painter.rect_stroke(disp_rect, 2.0, Stroke::new(1.0, BORDER_LOW), StrokeKind::Inside);

    let mut dx = disp_rect.left() + 6.0;
    let cy = disp_rect.center().y;

    // LINK button
    let link_r = Rect::from_center_size(Pos2::new(dx + 18.0, cy), Vec2::new(36.0, 20.0));
    let link_resp = ui
        .interact(link_r, ui.make_persistent_id("hdr_link"), Sense::click())
        .on_hover_text(link_tooltip);
    if project.data.link_enabled {
        painter.rect_filled(link_r, 2.0, SURFACE_02);
    }
    painter.text(
        link_r.center(),
        egui::Align2::CENTER_CENTER,
        "LINK",
        FontId::proportional(10.0),
        if project.data.link_enabled { CONTENT_HIGH } else { CONTENT_LOW },
    );
    if link_resp.clicked() {
        action = HeaderAction::ToggleLink;
    }
    dx += 42.0;
    painter.vline(dx, (disp_rect.top() + 3.0)..=(disp_rect.bottom() - 3.0), Stroke::new(1.0, SURFACE_01));
    dx += 6.0;

    // Metronome
    let met_r = Rect::from_center_size(Pos2::new(dx + 10.0, cy), Vec2::splat(20.0));
    let met_resp = ui.interact(met_r, ui.make_persistent_id("hdr_metro"), Sense::click());
    paint_icon(
        &painter,
        met_r.center(),
        13.0,
        IconKind::Metronome,
        if project.data.metronome_enabled { CONTENT_HIGH } else { CONTENT_LOW },
    );
    if met_resp.clicked() {
        action = HeaderAction::ToggleMetronome;
    }
    dx += 24.0;

    // BPM dragger
    let bpm_r = Rect::from_min_size(Pos2::new(dx, disp_rect.top() + 2.0), Vec2::new(72.0, 22.0));
    let bpm_resp = ui.interact(bpm_r, ui.make_persistent_id("hdr_bpm"), Sense::drag());
    if bpm_resp.dragged() {
        let dy = bpm_resp.drag_delta().y;
        if dy.abs() > 0.0 {
            project.data.bpm = (project.data.bpm - dy * 0.25).clamp(40.0, 260.0);
        }
    }
    painter.text(
        Pos2::new(bpm_r.left() + 2.0, cy),
        egui::Align2::LEFT_CENTER,
        format!("{:.2}", project.data.bpm),
        FontId::proportional(11.5),
        CONTENT_HIGH,
    );
    painter.text(
        Pos2::new(bpm_r.left() + 45.0, cy + 0.5),
        egui::Align2::LEFT_CENTER,
        "BPM",
        FontId::proportional(9.5),
        CONTENT_LOW,
    );
    dx += 78.0;

    // SWING dragger
    let sw_r = Rect::from_min_size(Pos2::new(dx, disp_rect.top() + 2.0), Vec2::new(76.0, 22.0));
    let sw_resp = ui.interact(sw_r, ui.make_persistent_id("hdr_swing"), Sense::drag());
    if sw_resp.dragged() {
        let dy = sw_resp.drag_delta().y;
        if dy.abs() > 0.0 {
            project.data.swing_pct = (project.data.swing_pct - dy * 0.3).clamp(0.0, 100.0);
        }
    }
    painter.text(
        Pos2::new(sw_r.left(), cy),
        egui::Align2::LEFT_CENTER,
        format!("{:.1} %", project.data.swing_pct),
        FontId::proportional(11.5),
        CONTENT_HIGH,
    );
    painter.text(
        Pos2::new(sw_r.left() + 39.0, cy + 0.5),
        egui::Align2::LEFT_CENTER,
        "SWING",
        FontId::proportional(9.5),
        CONTENT_LOW,
    );
    dx += 82.0;

    // SIG readout
    painter.text(
        Pos2::new(dx, cy),
        egui::Align2::LEFT_CENTER,
        format!("{} / {}", project.data.sig_num, project.data.sig_den),
        FontId::proportional(11.5),
        CONTENT_HIGH,
    );
    painter.text(
        Pos2::new(dx + 31.0, cy + 0.5),
        egui::Align2::LEFT_CENTER,
        "SIG",
        FontId::proportional(9.5),
        CONTENT_LOW,
    );
    dx += 58.0;

    // Active Scene indicator
    let scene_idx = project
        .data
        .active_scene_idx
        .min(project.data.scenes.len().saturating_sub(1));
    let (sc_name, sc_col) = project
        .data
        .scenes
        .get(scene_idx)
        .map(|s| (s.name.as_str(), palette_color(s.color_idx)))
        .unwrap_or(("Scene 1", PALETTE_1[1]));
    painter.text(
        Pos2::new(dx, cy),
        egui::Align2::LEFT_CENTER,
        sc_name,
        FontId::proportional(11.5),
        sc_col,
    );
    dx += 66.0;
    painter.vline(dx, (disp_rect.top() + 3.0)..=(disp_rect.bottom() - 3.0), Stroke::new(1.0, SURFACE_01));
    dx += 6.0;

    // Follow Playhead
    let fol_r = Rect::from_center_size(Pos2::new(dx + 10.0, cy), Vec2::splat(20.0));
    let fol_resp = ui.interact(fol_r, ui.make_persistent_id("hdr_follow"), Sense::click());
    paint_icon(
        &painter,
        fol_r.center(),
        14.0,
        IconKind::FollowPlay,
        if project.data.follow_playhead { SEMANTIC_GREEN } else { CONTENT_LOW },
    );
    if fol_resp.clicked() {
        action = HeaderAction::ToggleFollow;
    }
    dx += 26.0;

    // 1/16 SYNC
    let q_r = Rect::from_min_size(Pos2::new(dx, disp_rect.top() + 2.0), Vec2::new(66.0, 22.0));
    let q_resp = ui.interact(q_r, ui.make_persistent_id("hdr_quant"), Sense::click());
    painter.text(
        Pos2::new(q_r.left(), cy),
        egui::Align2::LEFT_CENTER,
        project.data.quantize.label(),
        FontId::proportional(11.5),
        CONTENT_HIGH,
    );
    painter.text(
        Pos2::new(q_r.left() + 32.0, cy + 0.5),
        egui::Align2::LEFT_CENTER,
        "SYNC",
        FontId::proportional(9.5),
        CONTENT_LOW,
    );
    if q_resp.clicked() {
        action = HeaderAction::CycleQuantize;
    }

    // MIDI Keyboard icon on right end of display
    let kb_r = Rect::from_center_size(Pos2::new(disp_rect.right() - 16.0, cy), Vec2::splat(20.0));
    let kb_resp = ui.interact(kb_r, ui.make_persistent_id("hdr_midikb"), Sense::click());
    paint_icon(
        &painter,
        kb_r.center(),
        14.0,
        IconKind::MidiKeyboard,
        if project.data.midi_keyboard_enabled { CONTENT_HIGH } else { CONTENT_LOW },
    );
    if kb_resp.clicked() {
        action = HeaderAction::ToggleMidiKeyboard;
    }

    let _ = QuantizeGrid::ALL;
    action
}
