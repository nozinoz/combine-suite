//! Mixer & Bottom Horizontal FX Module Rack (`MIX-001..MIX-004`, `FXR-001..FXR-005`).

use combine_synth::forage_audio::ForageTelemetry;
use combine_synth::fx_dsp::{hz_to_log_norm, log_norm_to_hz};
use combine_synth::model::{ForageProject, InsertSlot, SlotPlugin, SlotScope, SOUNDS_PER_GROUP};
use combine_synth::theme::*;
use crate::ui::widgets::{draw_stereo_meter_v, mini_aux_knob, paint_icon, rotary_knob_at, IconKind};
use eframe::egui::{self, Color32, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};

#[derive(Clone, Debug)]
pub struct MixerUiState {
    pub show_io: bool,
    pub show_plugins: bool,
    pub show_aux: bool,
    pub expanded: bool,
}

impl Default for MixerUiState {
    fn default() -> Self {
        Self {
            show_io: true,
            show_plugins: true,
            show_aux: true,
            expanded: true,
        }
    }
}

pub fn render_mixer_and_fx_view(
    ui: &mut egui::Ui,
    project: &mut ForageProject,
    mixer_ui: &mut MixerUiState,
    telemetry: &ForageTelemetry,
    rect: Rect,
) {
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, SURFACE_00);

    // Reserve bottom FX Rack (`26px preset bar + 200px body + 20px padding/scrollbar`) - FXR-001
    let fx_total_h = FX_PRESET_BAR_H + FX_MODULE_H + 20.0;
    let mixer_rect = Rect::from_min_max(rect.min, Pos2::new(rect.right(), (rect.bottom() - fx_total_h).max(rect.top() + 260.0)));
    let fx_rect = Rect::from_min_max(Pos2::new(rect.left(), mixer_rect.bottom() + 1.0), rect.max);

    painter.hline(rect.x_range(), mixer_rect.bottom(), Stroke::new(1.0, BLACK));

    render_mixer_section(ui, project, mixer_ui, telemetry, mixer_rect);
    render_fx_rack_section(ui, project, fx_rect);
}

fn render_mixer_section(
    ui: &mut egui::Ui,
    project: &mut ForageProject,
    mixer_ui: &mut MixerUiState,
    telemetry: &ForageTelemetry,
    rect: Rect,
) {
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, SURFACE_00);

    // Top Group Selector Bar (`A1..D1 +` + `Master`) - MIX-001
    let grp_bar = Rect::from_min_size(
        Pos2::new(rect.left() + MIXER_RAIL_W + 1.0, rect.top()),
        Vec2::new(rect.width() - MIXER_RAIL_W - MIXER_MASTER_W - 2.0, MIXER_HEAD_H),
    );
    let master_hdr = Rect::from_min_size(
        Pos2::new(rect.right() - MIXER_MASTER_W, rect.top()),
        Vec2::new(MIXER_MASTER_W, MIXER_HEAD_H),
    );
    painter.rect_filled(Rect::from_min_size(rect.min, Vec2::new(MIXER_RAIL_W, MIXER_HEAD_H)), 0.0, SURFACE_00);
    painter.hline(rect.x_range(), grp_bar.bottom(), Stroke::new(1.0, BLACK));

    let g_tab_w = 104.0;
    let group_count = project.data.groups.len();
    for g_idx in 0..group_count {
        let g = &project.data.groups[g_idx];
        let g_col = palette_color(g.color_idx);
        let is_active = project.data.active_group_idx == g_idx;
        let r = Rect::from_min_size(
            Pos2::new(grp_bar.left() + g_idx as f32 * g_tab_w, grp_bar.top()),
            Vec2::new(g_tab_w, MIXER_HEAD_H),
        );
        if is_active {
            painter.rect_filled(r, 0.0, g_col);
        } else {
            painter.rect_filled(r, 0.0, SURFACE_01);
        }
        painter.vline(r.right(), r.y_range(), Stroke::new(1.0, BLACK));
        painter.text(
            Pos2::new(r.left() + 8.0, r.top() + 8.0),
            egui::Align2::LEFT_TOP,
            &g.id_label,
            FontId::proportional(12.5),
            if is_active { CONTENT_DARK } else { g_col },
        );
        painter.text(
            Pos2::new(r.left() + 8.0, r.bottom() - 8.0),
            egui::Align2::LEFT_BOTTOM,
            &g.name,
            FontId::proportional(11.0),
            if is_active { CONTENT_DARK } else { CONTENT_MED },
        );
        if ui.interact(r, ui.make_persistent_id(("mix_grp_tab", g_idx)), Sense::click()).clicked() {
            project.apply_tx("Select Mixer Group", |d| d.active_group_idx = g_idx);
        }
    }
    let add_g_r = Rect::from_min_size(
        Pos2::new(grp_bar.left() + group_count as f32 * g_tab_w, grp_bar.top()),
        Vec2::new(34.0, MIXER_HEAD_H),
    );
    if ui.interact(add_g_r, ui.make_persistent_id("mix_add_grp"), Sense::click()).clicked() {
        project.add_group();
    }
    paint_icon(&painter, add_g_r.center(), 12.0, IconKind::Plus, CONTENT_LOW);

    // Master Header on top right + interactive Cue toggle
    painter.rect_filled(master_hdr, 0.0, SURFACE_01);
    painter.vline(master_hdr.left(), master_hdr.y_range(), Stroke::new(1.0, BLACK));
    painter.text(
        Pos2::new(master_hdr.left() + 10.0, master_hdr.center().y),
        egui::Align2::LEFT_CENTER,
        "Master",
        FontId::proportional(12.0),
        CONTENT_HIGH,
    );
    let cue_r = Rect::from_center_size(Pos2::new(master_hdr.right() - 16.0, master_hdr.center().y), Vec2::splat(20.0));
    if ui.interact(cue_r, ui.make_persistent_id("mix_master_cue"), Sense::click()).clicked() {
        project.apply_tx("Toggle Master Cue", |d| d.master_cue = !d.master_cue);
    }
    paint_icon(
        &painter,
        cue_r.center(),
        12.0,
        IconKind::Headphones,
        if project.data.master_cue { CONTENT_HIGH } else { CONTENT_LOW },
    );

    // Left 32 px Visibility Rail (MIX-002)
    let rail_r = Rect::from_min_max(
        Pos2::new(rect.left(), grp_bar.bottom() + 1.0),
        Pos2::new(rect.left() + MIXER_RAIL_W, rect.bottom()),
    );
    painter.rect_filled(rail_r, 0.0, SURFACE_00);
    painter.vline(rail_r.right(), rect.y_range(), Stroke::new(1.0, BLACK));

    let exp_r = Rect::from_min_size(Pos2::new(rail_r.left(), rail_r.top() + 8.0), Vec2::new(MIXER_RAIL_W, 24.0));
    if ui.interact(exp_r, ui.make_persistent_id("mix_rail_exp"), Sense::click()).clicked() {
        mixer_ui.expanded = !mixer_ui.expanded;
    }
    paint_icon(
        &painter,
        exp_r.center(),
        10.0,
        if mixer_ui.expanded { IconKind::ChevronDown } else { IconKind::ChevronRight },
        CONTENT_MED,
    );
    painter.hline(rail_r.x_range(), exp_r.bottom() + 4.0, Stroke::new(1.0, BLACK));

    for (idx, (lbl, flag)) in [
        ("IO", &mut mixer_ui.show_io),
        ("=", &mut mixer_ui.show_plugins),
        ("Aux", &mut mixer_ui.show_aux),
    ]
    .into_iter()
    .enumerate()
    {
        let br = Rect::from_min_size(
            Pos2::new(rail_r.left() + 2.0, exp_r.bottom() + 12.0 + idx as f32 * 24.0),
            Vec2::new(MIXER_RAIL_W - 4.0, 20.0),
        );
        if ui.interact(br, ui.make_persistent_id(("mix_vis", idx)), Sense::click()).clicked() {
            *flag = !*flag;
        }
        painter.text(
            br.center(),
            egui::Align2::CENTER_CENTER,
            lbl,
            FontId::proportional(10.0),
            if *flag { CONTENT_HIGH } else { CONTENT_SUB },
        );
    }

    // Right Master / Group Summary Strip (MIX-004)
    let master_strip = Rect::from_min_max(
        Pos2::new(rect.right() - MIXER_MASTER_W, grp_bar.bottom() + 1.0),
        rect.max,
    );
    painter.vline(master_strip.left(), master_strip.y_range(), Stroke::new(1.0, BLACK));
    render_group_summary_strip(ui, project, mixer_ui, telemetry, master_strip);

    // 16 Sound Channel Strips (`71 px` wide each, horizontal scroll) - MIX-003
    let strips_area = Rect::from_min_max(
        Pos2::new(rail_r.right() + 1.0, grp_bar.bottom() + 1.0),
        Pos2::new(master_strip.left() - 1.0, rect.bottom()),
    );
    let mut strips_ui = ui.new_child(egui::UiBuilder::new().max_rect(strips_area));
    egui::ScrollArea::horizontal()
        .id_salt("mix_strips_hscroll")
        .auto_shrink([false, false])
        .show(&mut strips_ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                for s_idx in 0..SOUNDS_PER_GROUP {
                    let (strip_rect, _) = ui.allocate_exact_size(
                        Vec2::new(MIXER_STRIP_W, strips_area.height()),
                        Sense::hover(),
                    );
                    render_sound_channel_strip(ui, project, mixer_ui, telemetry, s_idx, strip_rect);
                }
            });
        });
}

fn render_sound_channel_strip(
    ui: &mut egui::Ui,
    project: &mut ForageProject,
    mixer_ui: &MixerUiState,
    telemetry: &ForageTelemetry,
    s_idx: usize,
    rect: Rect,
) {
    let painter = ui.painter_at(rect);
    let is_focus = project.data.active_sound_idx == s_idx;
    let g_col = palette_color(project.active_group().color_idx);
    let snd = project.active_group().sounds[s_idx].clone();
    let peaks = telemetry.read_sound_peaks(s_idx);

    painter.rect_filled(
        rect,
        0.0,
        if is_focus { Color32::from_rgb(0x22, 0x22, 0x22) } else { SURFACE_00 },
    );
    painter.vline(rect.right(), rect.y_range(), Stroke::new(1.0, BLACK));

    // 1. 40 px Channel Header (`1..16` + mini meter + title)
    let head_r = Rect::from_min_size(rect.min, Vec2::new(rect.width() - 1.0, MIXER_HEAD_H));
    let head_resp = ui.interact(head_r, ui.make_persistent_id(("mix_ch_head", s_idx)), Sense::click());
    if is_focus {
        painter.rect_filled(head_r, 0.0, if snd.mute { palette_muted(project.active_group().color_idx) } else { g_col });
    } else {
        painter.rect_filled(head_r, 0.0, SURFACE_01);
    }
    painter.text(
        Pos2::new(head_r.left() + 6.0, head_r.top() + 10.0),
        egui::Align2::LEFT_CENTER,
        format!("{}", s_idx + 1),
        FontId::proportional(12.5),
        if is_focus { CONTENT_DARK } else { g_col },
    );
    // Mini header meter
    let hm_r = Rect::from_min_size(Pos2::new(head_r.right() - 8.0, head_r.top() + 5.0), Vec2::new(4.0, 14.0));
    draw_stereo_meter_v(&painter, hm_r, peaks.0, peaks.1);

    let title = snd.display_strip_title();
    painter.text(
        Pos2::new(head_r.left() + 6.0, head_r.bottom() - 9.0),
        egui::Align2::LEFT_CENTER,
        title,
        FontId::proportional(10.5),
        if is_focus { CONTENT_DARK } else { CONTENT_HIGH },
    );
    if head_resp.clicked() {
        project.data.active_sound_idx = s_idx;
        project.data.slot_scope = SlotScope::Sound;
    }

    // 3 px colored separator bar below head
    let sep_r = Rect::from_min_size(Pos2::new(rect.left(), head_r.bottom()), Vec2::new(rect.width() - 1.0, 3.0));
    painter.rect_filled(sep_r, 0.0, if snd.mute { palette_muted(project.active_group().color_idx) } else { g_col });

    let compact = rect.height() < 410.0;
    let mut cy = sep_r.bottom() + 2.0;

    // 2. IO Section
    if mixer_ui.show_io && mixer_ui.expanded {
        let io_h = if compact { 24.0 } else { 32.0 };
        let io_r = Rect::from_min_size(Pos2::new(rect.left(), cy), Vec2::new(rect.width() - 1.0, io_h));
        painter.text(Pos2::new(io_r.left() + 5.0, io_r.top() + io_h * 0.28), egui::Align2::LEFT_CENTER, "› AUDIO IN", FontId::proportional(9.0), CONTENT_LOW);
        painter.text(Pos2::new(io_r.left() + 5.0, io_r.top() + io_h * 0.72), egui::Align2::LEFT_CENTER, "All   MIDI IN", FontId::proportional(9.0), CONTENT_LOW);
        painter.hline(io_r.x_range(), io_r.bottom(), Stroke::new(1.0, BORDER_SUB));
        cy = io_r.bottom() + 1.0;
    }

    // 3. Plugin Insert Slots
    if mixer_ui.show_plugins && mixer_ui.expanded {
        let slot_box_h = if compact { 48.0 } else { 68.0 };
        let row_step = if compact { 12.0 } else { 16.0 };
        let sl_area = Rect::from_min_size(Pos2::new(rect.left(), cy), Vec2::new(rect.width() - 1.0, slot_box_h));
        let mut sy = sl_area.top() + 2.0;
        for (sl_i, sl) in snd.slots.iter().take(3).enumerate() {
            let sr = Rect::from_min_size(Pos2::new(sl_area.left() + 2.0, sy), Vec2::new(sl_area.width() - 4.0, row_step - 1.0));
            let is_sl_sel = is_focus && project.data.active_slot_idx == sl_i;
            if is_sl_sel {
                painter.rect_filled(sr, 1.0, SURFACE_03);
            }
            painter.circle_filled(Pos2::new(sr.left() + 6.0, sr.center().y), 2.2, if sl.enabled { CONTENT_HIGH } else { CONTENT_SUB });
            painter.text(
                Pos2::new(sr.left() + 12.0, sr.center().y),
                egui::Align2::LEFT_CENTER,
                sl.plugin.short_name(),
                FontId::proportional(if compact { 8.5 } else { 9.5 }),
                if is_sl_sel { CONTENT_HIGH } else { CONTENT_MED },
            );
            if ui.interact(sr, ui.make_persistent_id(("mix_sl", s_idx, sl_i)), Sense::click()).clicked() {
                project.data.active_sound_idx = s_idx;
                project.data.slot_scope = SlotScope::Sound;
                project.data.active_slot_idx = sl_i;
            }
            sy += row_step;
        }
        // '+' add slot
        let add_sr = Rect::from_min_size(Pos2::new(sl_area.left() + 2.0, sy), Vec2::new(sl_area.width() - 4.0, 12.0));
        paint_icon(&painter, Pos2::new(add_sr.left() + 8.0, add_sr.center().y), 8.0, IconKind::Plus, CONTENT_MED);
        if ui.interact(add_sr, ui.make_persistent_id(("mix_sl_add", s_idx)), Sense::click()).clicked() {
            project.data.active_sound_idx = s_idx;
            project.data.slot_scope = SlotScope::Sound;
            project.insert_fx_slot(SlotPlugin::Eq(Default::default()));
        }
        painter.hline(sl_area.x_range(), sl_area.bottom(), Stroke::new(1.0, BORDER_SUB));
        cy = sl_area.bottom() + 2.0;
    }

    // Reserve footer controls (`Mute/Solo`, `GROUP`, `AUX1`, `AUX2`, `MIDI OUT`)
    let aux_row_h = if compact { 15.0 } else { 19.0 };
    let aux_h = if mixer_ui.show_aux { aux_row_h * 2.0 + 2.0 } else { 0.0 };
    let io_out_h = if mixer_ui.show_io { if compact { 14.0 } else { 18.0 } } else { 0.0 };
    let footer_h = (if compact { 32.0 } else { 38.0 }) + aux_h + io_out_h;
    let fader_top = cy + 2.0;
    let fader_bot = (rect.bottom() - footer_h).max(fader_top + 28.0);

    // 4. Fader & Stereo Meter + exact aligned dB scale
    let fader_area = Rect::from_min_max(Pos2::new(rect.left(), fader_top), Pos2::new(rect.right() - 1.0, fader_bot));
    let track_r = Rect::from_min_max(
        Pos2::new(fader_area.left() + 29.0, fader_area.top() + 12.0),
        Pos2::new(fader_area.left() + 33.0, fader_area.bottom() - 6.0),
    );
    let db_to_y = |db: f32| -> f32 {
        let norm = ((db + 60.0) / 70.0).clamp(0.0, 1.0);
        track_r.bottom() - norm * track_r.height()
    };

    for &(db_val, lbl) in &[
        (10.0, "10"),
        (0.0, "0"),
        (-10.0, "10"),
        (-20.0, "20"),
        (-30.0, "30"),
        (-60.0, "∞"),
    ] {
        let y = db_to_y(db_val);
        painter.text(
            Pos2::new(fader_area.left() + 14.0, y),
            egui::Align2::CENTER_CENTER,
            lbl,
            FontId::proportional(8.0),
            if db_val == 0.0 { CONTENT_MED } else { CONTENT_SUB },
        );
        if db_val == 0.0 {
            painter.hline((track_r.left() - 6.0)..=(track_r.left() - 2.0), y, Stroke::new(1.0, CONTENT_LOW));
        }
    }

    painter.rect_filled(track_r, 1.0, SURFACE_DEEP);
    let fader_resp = ui.interact(track_r.expand2(Vec2::new(10.0, 4.0)), ui.make_persistent_id(("mix_fdr", s_idx)), Sense::drag());
    if fader_resp.dragged() {
        let dy = fader_resp.drag_delta().y;
        if dy.abs() > 0.0 {
            let cur_db = project.active_group().sounds[s_idx].volume_db;
            project.active_group_mut().sounds[s_idx].volume_db = (cur_db - dy * 0.35).clamp(-60.0, 10.0);
        }
    }
    if fader_resp.double_clicked() {
        project.active_group_mut().sounds[s_idx].volume_db = 0.0;
    }
    let cap_y = db_to_y(project.active_group().sounds[s_idx].volume_db);
    let cap_r = Rect::from_center_size(Pos2::new(track_r.center().x, cap_y), Vec2::new(14.0, 6.0));
    painter.rect_filled(cap_r, 1.0, SURFACE_KEY);

    let mtr_r = Rect::from_min_max(
        Pos2::new(fader_area.right() - 18.0, track_r.top()),
        Pos2::new(fader_area.right() - 8.0, track_r.bottom()),
    );
    let peak_max = peaks.0.max(peaks.1);
    let peak_txt = if peak_max < 1e-4 {
        "-inf".to_string()
    } else {
        format!("{:.1}", 20.0 * peak_max.log10())
    };
    painter.text(
        Pos2::new(mtr_r.center().x, mtr_r.top() - 7.0),
        egui::Align2::CENTER_CENTER,
        peak_txt,
        FontId::proportional(7.5),
        CONTENT_SUB,
    );
    draw_stereo_meter_v(&painter, mtr_r, peaks.0, peaks.1);

    // 5. Footer: Mute / Solo / GROUP / AUX1 / AUX2 / MIDI OUT
    let mut fy = fader_bot + 2.0;
    let mute_r = Rect::from_min_size(Pos2::new(rect.left() + 4.0, fy), Vec2::new(34.0, 14.0));
    if ui.interact(mute_r, ui.make_persistent_id(("mix_mute", s_idx)), Sense::click()).clicked() {
        project.apply_tx("Toggle Sound Mute", |d| {
            let g_i = d.active_group_idx;
            d.groups[g_i].sounds[s_idx].mute = !d.groups[g_i].sounds[s_idx].mute;
        });
    }
    painter.text(
        Pos2::new(mute_r.left() + 2.0, mute_r.center().y),
        egui::Align2::LEFT_CENTER,
        "Mute",
        FontId::proportional(9.5),
        if snd.mute { SEMANTIC_ORANGE } else { CONTENT_MED },
    );
    let solo_r = Rect::from_center_size(Pos2::new(rect.right() - 14.0, mute_r.center().y), Vec2::splat(14.0));
    if ui.interact(solo_r, ui.make_persistent_id(("mix_solo", s_idx)), Sense::click()).clicked() {
        project.apply_tx("Toggle Sound Solo", |d| {
            let g_i = d.active_group_idx;
            d.groups[g_i].sounds[s_idx].solo = !d.groups[g_i].sounds[s_idx].solo;
        });
    }
    paint_icon(&painter, solo_r.center(), 10.0, IconKind::Headphones, if snd.solo { CONTENT_HIGH } else { CONTENT_LOW });
    fy += if compact { 15.0 } else { 18.0 };

    let grp_badge = Rect::from_min_size(Pos2::new(rect.left() + 4.0, fy), Vec2::new(rect.width() - 9.0, if compact { 14.0 } else { 16.0 }));
    painter.rect_filled(grp_badge, 1.0, SURFACE_01);
    painter.text(
        Pos2::new(grp_badge.left() + 4.0, grp_badge.center().y),
        egui::Align2::LEFT_CENTER,
        &snd.output_target,
        FontId::proportional(8.5),
        CONTENT_MED,
    );
    fy += if compact { 16.0 } else { 19.0 };

    if mixer_ui.show_aux {
        for (a_idx, lbl) in [(0, "AUX 1"), (1, "AUX 2")] {
            let row_r = Rect::from_min_size(Pos2::new(rect.left() + 4.0, fy), Vec2::new(rect.width() - 8.0, aux_row_h));
            painter.text(
                Pos2::new(row_r.left() + 2.0, row_r.center().y),
                egui::Align2::LEFT_CENTER,
                lbl,
                FontId::proportional(8.5),
                CONTENT_LOW,
            );
            let k_r = Rect::from_center_size(Pos2::new(row_r.right() - 10.0, row_r.center().y), Vec2::splat(13.0));
            let val = if a_idx == 0 {
                &mut project.active_group_mut().sounds[s_idx].aux1
            } else {
                &mut project.active_group_mut().sounds[s_idx].aux2
            };
            mini_aux_knob(ui, ("mix_aux", s_idx, a_idx), k_r, val, g_col);
            fy += aux_row_h;
        }
    }

    if mixer_ui.show_io {
        painter.text(
            Pos2::new(rect.left() + 6.0, fy + 6.0),
            egui::Align2::LEFT_CENTER,
            format!("MIDI OUT  {}", snd.midi_out_ch),
            FontId::proportional(8.5),
            CONTENT_SUB,
        );
    }
}

fn render_group_summary_strip(
    ui: &mut egui::Ui,
    project: &mut ForageProject,
    mixer_ui: &MixerUiState,
    telemetry: &ForageTelemetry,
    rect: Rect,
) {
    let painter = ui.painter_at(rect);
    let g_col = palette_color(project.active_group().color_idx);
    let g_id = project.active_group().id_label.clone();
    let g_name = project.active_group().name.clone();
    let g_mute = project.active_group().mute;
    let peaks = telemetry.read_master_peaks();

    painter.rect_filled(rect, 0.0, Color32::from_rgb(0x1D, 0x1D, 0x1D));

    let head_r = Rect::from_min_size(rect.min, Vec2::new(rect.width(), MIXER_HEAD_H));
    painter.rect_filled(head_r, 0.0, SURFACE_01);
    painter.text(Pos2::new(head_r.left() + 6.0, head_r.top() + 9.0), egui::Align2::LEFT_CENTER, &g_id, FontId::proportional(12.0), g_col);
    painter.text(Pos2::new(head_r.left() + 6.0, head_r.bottom() - 9.0), egui::Align2::LEFT_CENTER, &g_name, FontId::proportional(10.5), CONTENT_HIGH);
    painter.hline(rect.x_range(), head_r.bottom(), Stroke::new(1.0, BLACK));

    let compact = rect.height() < 410.0;
    let cy = head_r.bottom() + 4.0;
    if mixer_ui.show_io {
        painter.text(Pos2::new(rect.left() + 8.0, cy + 8.0), egui::Align2::LEFT_CENTER, "Off", FontId::proportional(9.5), CONTENT_LOW);
    }
    if mixer_ui.show_plugins {
        let plus_y = cy + if mixer_ui.show_io { if compact { 24.0 } else { 30.0 } } else { 6.0 };
        paint_icon(&painter, Pos2::new(rect.left() + 12.0, plus_y), 8.0, IconKind::Plus, CONTENT_MED);
    }
    let fader_top = cy
        + if mixer_ui.show_io { if compact { 26.0 } else { 34.0 } } else { 8.0 }
        + if mixer_ui.show_plugins { if compact { 44.0 } else { 56.0 } } else { 0.0 };
    let aux_row_h = if compact { 15.0 } else { 19.0 };
    let footer_h = (if compact { 46.0 } else { 56.0 }) + if mixer_ui.show_aux { aux_row_h * 2.0 + 4.0 } else { 0.0 };
    let fader_bot = (rect.bottom() - footer_h).max(fader_top + 28.0);

    let track_r = Rect::from_min_max(
        Pos2::new(rect.left() + 34.0, fader_top + 12.0),
        Pos2::new(rect.left() + 38.0, fader_bot - 6.0),
    );
    let db_to_y = |db: f32| -> f32 {
        let norm = ((db + 60.0) / 70.0).clamp(0.0, 1.0);
        track_r.bottom() - norm * track_r.height()
    };

    for &(db_val, lbl) in &[
        (10.0, "10"),
        (0.0, "0"),
        (-10.0, "10"),
        (-20.0, "20"),
        (-30.0, "30"),
        (-60.0, "∞"),
    ] {
        let y = db_to_y(db_val);
        painter.text(
            Pos2::new(rect.left() + 16.0, y),
            egui::Align2::CENTER_CENTER,
            lbl,
            FontId::proportional(8.0),
            if db_val == 0.0 { CONTENT_MED } else { CONTENT_SUB },
        );
        if db_val == 0.0 {
            painter.hline((track_r.left() - 6.0)..=(track_r.left() - 2.0), y, Stroke::new(1.0, CONTENT_LOW));
        }
    }

    painter.rect_filled(track_r, 1.0, SURFACE_DEEP);
    let m_fader_resp = ui.interact(track_r.expand2(Vec2::new(12.0, 4.0)), ui.make_persistent_id("mix_master_fdr"), Sense::drag());
    if m_fader_resp.dragged() {
        let dy = m_fader_resp.drag_delta().y;
        if dy.abs() > 0.0 {
            project.data.master_volume_db = (project.data.master_volume_db - dy * 0.35).clamp(-60.0, 10.0);
        }
    }
    if m_fader_resp.double_clicked() {
        project.data.master_volume_db = 0.0;
    }
    let cap_y = db_to_y(project.data.master_volume_db);
    painter.rect_filled(Rect::from_center_size(Pos2::new(track_r.center().x, cap_y), Vec2::new(16.0, 6.0)), 1.0, SURFACE_KEY);

    let mtr_r = Rect::from_min_max(Pos2::new(rect.right() - 22.0, track_r.top()), Pos2::new(rect.right() - 10.0, track_r.bottom()));
    let peak_max = peaks.0.max(peaks.1);
    let peak_txt = if peak_max < 1e-4 { "-inf".to_string() } else { format!("{:.1}", 20.0 * peak_max.log10()) };
    painter.text(Pos2::new(mtr_r.center().x, mtr_r.top() - 7.0), egui::Align2::CENTER_CENTER, peak_txt, FontId::proportional(7.5), CONTENT_SUB);
    draw_stereo_meter_v(&painter, mtr_r, peaks.0, peaks.1);

    let mut fy = fader_bot + 2.0;
    let mute_r = Rect::from_min_size(Pos2::new(rect.left() + 8.0, fy), Vec2::new(40.0, 14.0));
    if ui.interact(mute_r, ui.make_persistent_id("mix_grp_mute"), Sense::click()).clicked() {
        project.apply_tx("Toggle Group Mute", |d| {
            let gi = d.active_group_idx;
            d.groups[gi].mute = !d.groups[gi].mute;
        });
    }
    painter.text(Pos2::new(mute_r.left(), mute_r.center().y), egui::Align2::LEFT_CENTER, "Mute", FontId::proportional(9.5), if g_mute { SEMANTIC_ORANGE } else { CONTENT_MED });
    fy += if compact { 15.0 } else { 18.0 };

    let badge = Rect::from_min_size(Pos2::new(rect.left() + 6.0, fy), Vec2::new(rect.width() - 12.0, if compact { 14.0 } else { 16.0 }));
    painter.rect_filled(badge, 1.0, SURFACE_02);
    painter.text(Pos2::new(badge.left() + 6.0, badge.center().y), egui::Align2::LEFT_CENTER, "MASTER", FontId::proportional(9.0), CONTENT_HIGH);
    fy += if compact { 16.0 } else { 20.0 };

    if mixer_ui.show_aux {
        for (a_idx, lbl) in [(0, "AUX 1"), (1, "AUX 2")] {
            painter.text(Pos2::new(rect.left() + 8.0, fy + aux_row_h * 0.5), egui::Align2::LEFT_CENTER, lbl, FontId::proportional(8.5), CONTENT_LOW);
            let k_r = Rect::from_center_size(Pos2::new(rect.right() - 14.0, fy + aux_row_h * 0.5), Vec2::splat(13.0));
            let val = if a_idx == 0 {
                &mut project.active_group_mut().aux1
            } else {
                &mut project.active_group_mut().aux2
            };
            mini_aux_knob(ui, ("mix_grp_aux", a_idx), k_r, val, g_col);
            fy += aux_row_h;
        }
    }
}

// ---------------------------------------------------------------------------
// Horizontal FX Module Rack (`FXR-001..FXR-005`)
// ---------------------------------------------------------------------------

fn render_fx_rack_section(ui: &mut egui::Ui, project: &mut ForageProject, rect: Rect) {
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, SURFACE_00);

    let slots = project.active_slots().to_vec();
    let mut updated_slots = slots.clone();
    let mut changed = false;

    let mut remove_idx: Option<usize> = None;
    let mut scroll_ui = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(Vec2::new(10.0, 4.0))));
    scroll_ui.style_mut().spacing.scroll.floating = false;
    scroll_ui.style_mut().spacing.scroll.bar_width = 6.0;
    egui::ScrollArea::horizontal()
        .id_salt("fx_rack_scroll")
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
        .auto_shrink([false, false])
        .show(&mut scroll_ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                for (slot_idx, slot) in updated_slots.iter_mut().enumerate() {
                    let (ch, rm) = render_fx_module_card(ui, slot_idx, slot);
                    if ch {
                        changed = true;
                    }
                    if rm {
                        remove_idx = Some(slot_idx);
                    }
                }
                // '+' add slot button on right (FXR-001)
                let add_r = ui.allocate_exact_size(Vec2::new(36.0, FX_PRESET_BAR_H + FX_MODULE_H), Sense::click());
                paint_icon(
                    ui.painter(),
                    add_r.0.center(),
                    14.0,
                    IconKind::Plus,
                    if add_r.1.hovered() { CONTENT_HIGH } else { CONTENT_LOW },
                );
                if add_r.1.clicked() {
                    let next = match slots.len() % 3 {
                        0 => SlotPlugin::FreqShifter(Default::default()),
                        1 => SlotPlugin::Reflex(Default::default()),
                        _ => SlotPlugin::Eq(Default::default()),
                    };
                    project.insert_fx_slot(next);
                }
            });
        });

    if let Some(rm_i) = remove_idx {
        updated_slots.remove(rm_i);
        *project.active_slots_mut() = updated_slots;
        project.data.active_slot_idx = project.data.active_slot_idx.min(project.active_slots().len().saturating_sub(1));
        project.data.dirty = true;
    } else if changed {
        *project.active_slots_mut() = updated_slots;
        project.data.dirty = true;
    }
}

fn render_fx_module_card(ui: &mut egui::Ui, slot_idx: usize, slot: &mut InsertSlot) -> (bool, bool) {
    let width = match &slot.plugin {
        SlotPlugin::FreqShifter(_) => FX_MODULE_W_316,
        SlotPlugin::Reflex(_) => FX_MODULE_W_316,
        SlotPlugin::Eq(_) => FX_MODULE_W_633,
        _ => FX_MODULE_W_316,
    };
    let total_h = FX_PRESET_BAR_H + FX_MODULE_H;
    let (card_rect, _) = ui.allocate_exact_size(Vec2::new(width, total_h), Sense::hover());
    let painter = ui.painter_at(card_rect);
    let mut changed = false;
    let mut remove_requested = false;

    // 1. Preset header (`<noname>` + magnifying glass, interactive preset/bypass menu) - FXR-001
    let preset_r = Rect::from_min_size(card_rect.min, Vec2::new(width, FX_PRESET_BAR_H));
    let preset_resp = ui.interact(preset_r, ui.make_persistent_id(("fx_preset_hdr", slot_idx)), Sense::click());
    painter.rect_filled(preset_r, 1.0, if preset_resp.hovered() { SURFACE_02 } else { SURFACE_01 });
    painter.rect_stroke(preset_r, 1.0, Stroke::new(1.0, BORDER_SUB), StrokeKind::Inside);
    painter.text(
        Pos2::new(preset_r.left() + 8.0, preset_r.center().y),
        egui::Align2::LEFT_CENTER,
        if slot.enabled { &slot.preset_name } else { "<bypassed>" },
        FontId::proportional(11.0),
        if slot.enabled { CONTENT_MED } else { CONTENT_SUB },
    );
    paint_icon(
        &painter,
        Pos2::new(preset_r.right() - 14.0, preset_r.center().y),
        12.0,
        IconKind::Search,
        if preset_resp.hovered() { CONTENT_HIGH } else { CONTENT_MED },
    );
    preset_resp.context_menu(|ui| {
        if ui.button("Init Default").clicked() {
            slot.preset_name = "<noname>".into();
            match &mut slot.plugin {
                SlotPlugin::Sampler {
                    tune_semi,
                    decay,
                    cutoff_hz,
                    ..
                } => {
                    *tune_semi = 0.0;
                    *decay = 1.0;
                    *cutoff_hz = 18_000.0;
                }
                SlotPlugin::FreqShifter(p) => *p = Default::default(),
                SlotPlugin::Reflex(p) => *p = Default::default(),
                SlotPlugin::Eq(p) => *p = Default::default(),
                _ => {}
            }
            changed = true;
            ui.close();
        }
        if ui.button("Preset: Studio Color").clicked() {
            slot.preset_name = "Studio Color".into();
            match &mut slot.plugin {
                SlotPlugin::FreqShifter(p) => { p.coarse = 0.54; p.feedback = 0.42; p.mix = 0.45; }
                SlotPlugin::Reflex(p) => { p.color = 0.65; p.smooth = 0.85; p.size = 0.38; p.mix = 0.35; }
                SlotPlugin::Eq(p) => { p.low_gain_db = 2.5; p.high_gain_db = 1.8; }
                _ => {}
            }
            changed = true;
            ui.close();
        }
        if ui.button(if slot.enabled { "Bypass Slot" } else { "Enable Slot" }).clicked() {
            slot.enabled = !slot.enabled;
            changed = true;
            ui.close();
        }
        ui.separator();
        if ui.button("Remove Slot").clicked() {
            remove_requested = true;
            ui.close();
        }
    });
    if preset_resp.clicked() {
        egui::Popup::open_id(ui.ctx(), preset_resp.id);
    }

    // 2. Module body (`200 px` tall)
    let body_r = Rect::from_min_size(Pos2::new(card_rect.left(), preset_r.bottom() + 2.0), Vec2::new(width, FX_MODULE_H - 2.0));
    painter.rect_filled(body_r, 2.0, Color32::from_rgb(0x1E, 0x1E, 0x1E));
    painter.rect_stroke(body_r, 2.0, Stroke::new(1.0, BORDER_LOW), StrokeKind::Inside);

    // Stylized Headline at `(20, 11)`
    painter.text(
        Pos2::new(body_r.left() + 20.0, body_r.top() + 11.0),
        egui::Align2::LEFT_TOP,
        slot.plugin.title_upper(),
        FontId::proportional(13.5),
        CONTENT_MED,
    );

    let origin = body_r.min;
    match &mut slot.plugin {
        SlotPlugin::Sampler {
            tune_semi,
            decay,
            cutoff_hz,
            sample_path,
            ..
        } => {
            let sample_lbl = sample_path
                .as_ref()
                .and_then(|p| p.file_name())
                .and_then(|s| s.to_str())
                .unwrap_or("Synth Pad Fallback");
            painter.text(
                Pos2::new(origin.x + 20.0, body_r.bottom() - 12.0),
                egui::Align2::LEFT_BOTTOM,
                sample_lbl,
                FontId::proportional(10.0),
                CONTENT_LOW,
            );
            let mut tune_n = ((*tune_semi + 24.0) / 48.0).clamp(0.0, 1.0);
            if rotary_knob_at(
                ui,
                (slot_idx, "smp_tune"),
                Pos2::new(origin.x + 31.0, origin.y + 49.0),
                66.0,
                21.0,
                &mut tune_n,
                0.5,
                "Tune",
                &format!("{:+.1} st", *tune_semi),
                true,
                KNOB_ORANGE,
            )
            .1
            {
                *tune_semi = tune_n * 48.0 - 24.0;
                changed = true;
            }
            let mut dec_n = ((*decay - 0.05) / 0.95).clamp(0.0, 1.0);
            if rotary_knob_at(
                ui,
                (slot_idx, "smp_decay"),
                Pos2::new(origin.x + 121.0, origin.y + 49.0),
                66.0,
                21.0,
                &mut dec_n,
                1.0,
                "Decay",
                &if *decay >= 0.99 {
                    "Full".into()
                } else {
                    format!("{:.0}%", *decay * 100.0)
                },
                false,
                KNOB_ORANGE,
            )
            .1
            {
                *decay = dec_n * 0.95 + 0.05;
                changed = true;
            }
            let mut cut_n = hz_to_log_norm(*cutoff_hz, 120.0, 20_000.0);
            if rotary_knob_at(
                ui,
                (slot_idx, "smp_cut"),
                Pos2::new(origin.x + 211.0, origin.y + 49.0),
                66.0,
                21.0,
                &mut cut_n,
                hz_to_log_norm(18_000.0, 120.0, 20_000.0),
                "Cutoff",
                &format!("{:.0} Hz", *cutoff_hz),
                false,
                KNOB_ORANGE,
            )
            .1
            {
                *cutoff_hz = log_norm_to_hz(cut_n, 120.0, 20_000.0);
                changed = true;
            }
        }
        SlotPlugin::FreqShifter(p) => {
            // FXR-002 exact coordinates from FreqShifter.txt
            let c_txt = format!("{:.2}", p.coarse);
            let fb_txt = format!("{:.0}%", p.feedback * 100.0);
            let mx_txt = format!("{:.0}%", p.mix * 100.0);
            let fn_txt = format!("{:.2}", p.fine);
            let st_txt = format!("{:.0}%", p.stereo * 100.0);

            changed |= rotary_knob_at(ui, (slot_idx, "fs_coarse"), Pos2::new(origin.x + 31.0, origin.y + 49.0), 66.0, 21.0, &mut p.coarse, 0.70, "Coarse", &c_txt, false, KNOB_ORANGE).1;
            changed |= rotary_knob_at(ui, (slot_idx, "fs_fb"), Pos2::new(origin.x + 121.0, origin.y + 49.0), 66.0, 21.0, &mut p.feedback, 0.78, "Feedback", &fb_txt, false, KNOB_ORANGE).1;
            changed |= rotary_knob_at(ui, (slot_idx, "fs_mix"), Pos2::new(origin.x + 211.0, origin.y + 49.0), 66.0, 21.0, &mut p.mix, 0.75, "Mix", &mx_txt, false, KNOB_ORANGE).1;

            changed |= rotary_knob_at(ui, (slot_idx, "fs_fine"), Pos2::new(origin.x + 31.0, origin.y + 132.0), 66.0, 14.0, &mut p.fine, 0.0, "Fine", &fn_txt, false, KNOB_ORANGE).1;
            changed |= rotary_knob_at(ui, (slot_idx, "fs_stereo"), Pos2::new(origin.x + 121.0, origin.y + 132.0), 66.0, 14.0, &mut p.stereo, 0.89, "Stereo", &st_txt, false, KNOB_ORANGE).1;

            // Invert toggle at (210, 132)
            let inv_r = Rect::from_min_size(Pos2::new(origin.x + 210.0, origin.y + 132.0), Vec2::new(66.0, 48.0));
            let inv_btn = Rect::from_center_size(Pos2::new(inv_r.center().x, inv_r.top() + 14.0), Vec2::splat(22.0));
            if ui.interact(inv_r, ui.make_persistent_id((slot_idx, "fs_invert")), Sense::click()).clicked() {
                p.invert = !p.invert;
                changed = true;
            }
            paint_icon(&painter, inv_btn.center(), 13.0, IconKind::InvertCircle, if p.invert { KNOB_ORANGE } else { CONTENT_SUB });
            painter.text(Pos2::new(inv_r.center().x, inv_r.top() + 35.0), egui::Align2::CENTER_TOP, "Invert", FontId::proportional(10.5), CONTENT_MED);
        }
        SlotPlugin::Reflex(p) => {
            // FXR-003 exact coordinates from Reflex.txt
            let cl_txt = format!("{:.0}%", p.color * 100.0);
            let sm_txt = format!("{:.0}%", p.smooth * 100.0);
            let mx_txt = format!("{:.0}%", p.mix * 100.0);
            let sz_txt = format!("{:.0}%", p.size * 100.0);

            changed |= rotary_knob_at(ui, (slot_idx, "rx_color"), Pos2::new(origin.x + 31.0, origin.y + 49.0), 66.0, 21.0, &mut p.color, 0.50, "Color", &cl_txt, false, KNOB_ORANGE).1;
            changed |= rotary_knob_at(ui, (slot_idx, "rx_smooth"), Pos2::new(origin.x + 121.0, origin.y + 49.0), 66.0, 21.0, &mut p.smooth, 0.75, "Smooth", &sm_txt, false, KNOB_ORANGE).1;
            changed |= rotary_knob_at(ui, (slot_idx, "rx_mix"), Pos2::new(origin.x + 211.0, origin.y + 49.0), 66.0, 21.0, &mut p.mix, 0.50, "Mix", &mx_txt, false, KNOB_ORANGE).1;

            changed |= rotary_knob_at(ui, (slot_idx, "rx_size"), Pos2::new(origin.x + 121.0, origin.y + 132.0), 66.0, 14.0, &mut p.size, 0.25, "Size", &sz_txt, false, KNOB_ORANGE).1;
        }
        SlotPlugin::Eq(p) => {
            // FXR-004 exact coordinates (`89, 192, 351, 480` separators)
            for sx in [89.0, 192.0, 351.0, 480.0] {
                painter.vline(origin.x + sx, (body_r.top() + 12.0)..=(body_r.bottom() - 12.0), Stroke::new(1.0, BORDER_LOW));
            }
            // Subheadlines at Y=17
            for (hx, lbl) in [(140.0, "LOW"), (270.0, "LOW-MID"), (430.0, "HIGH-MID"), (565.0, "HIGH")] {
                painter.text(Pos2::new(origin.x + hx, origin.y + 17.0), egui::Align2::CENTER_TOP, lbl, FontId::proportional(10.0), CONTENT_LOW);
            }

            // OutputGain (18, 132)
            let mut out_n = ((p.output_gain_db + 20.0) / 40.0).clamp(0.0, 1.0);
            if rotary_knob_at(ui, (slot_idx, "eq_out"), Pos2::new(origin.x + 18.0, origin.y + 132.0), 54.0, 14.0, &mut out_n, 0.5, "Gain", &format!("{:+.1} dB", p.output_gain_db), true, KNOB_ORANGE).1 {
                p.output_gain_db = out_n * 40.0 - 20.0;
                changed = true;
            }

            // Top Gain knobs (Y=49; X=114, 245, 404, 534)
            let mut lg_n = ((p.low_gain_db + 20.0) / 40.0).clamp(0.0, 1.0);
            if rotary_knob_at(ui, (slot_idx, "eq_lg"), Pos2::new(origin.x + 114.0, origin.y + 49.0), 54.0, 21.0, &mut lg_n, 0.5, "Gain", &format!("{:+.1} dB", p.low_gain_db), true, KNOB_ORANGE).1 {
                p.low_gain_db = lg_n * 40.0 - 20.0;
                changed = true;
            }
            let mut m1g_n = ((p.mid1_gain_db + 20.0) / 40.0).clamp(0.0, 1.0);
            if rotary_knob_at(ui, (slot_idx, "eq_m1g"), Pos2::new(origin.x + 245.0, origin.y + 49.0), 54.0, 21.0, &mut m1g_n, 0.5, "Gain", &format!("{:+.1} dB", p.mid1_gain_db), true, KNOB_ORANGE).1 {
                p.mid1_gain_db = m1g_n * 40.0 - 20.0;
                changed = true;
            }
            let mut m2g_n = ((p.mid2_gain_db + 20.0) / 40.0).clamp(0.0, 1.0);
            if rotary_knob_at(ui, (slot_idx, "eq_m2g"), Pos2::new(origin.x + 404.0, origin.y + 49.0), 54.0, 21.0, &mut m2g_n, 0.5, "Gain", &format!("{:+.1} dB", p.mid2_gain_db), true, KNOB_ORANGE).1 {
                p.mid2_gain_db = m2g_n * 40.0 - 20.0;
                changed = true;
            }
            let mut hg_n = ((p.high_gain_db + 20.0) / 40.0).clamp(0.0, 1.0);
            if rotary_knob_at(ui, (slot_idx, "eq_hg"), Pos2::new(origin.x + 534.0, origin.y + 49.0), 54.0, 21.0, &mut hg_n, 0.5, "Gain", &format!("{:+.1} dB", p.high_gain_db), true, KNOB_ORANGE).1 {
                p.high_gain_db = hg_n * 40.0 - 20.0;
                changed = true;
            }

            // Bottom Freq / Width knobs (Y=132)
            let mut lf_n = hz_to_log_norm(p.low_freq_hz, 20.0, 8000.0);
            if rotary_knob_at(ui, (slot_idx, "eq_lf"), Pos2::new(origin.x + 114.0, origin.y + 132.0), 54.0, 14.0, &mut lf_n, hz_to_log_norm(248.0, 20.0, 8000.0), "Freq", &format!("{:.0} Hz", p.low_freq_hz), false, KNOB_ORANGE).1 {
                p.low_freq_hz = log_norm_to_hz(lf_n, 20.0, 8000.0);
                changed = true;
            }
            let mut m1f_n = hz_to_log_norm(p.mid1_freq_hz, 40.0, 16000.0);
            if rotary_knob_at(ui, (slot_idx, "eq_m1f"), Pos2::new(origin.x + 210.0, origin.y + 132.0), 54.0, 14.0, &mut m1f_n, hz_to_log_norm(630.0, 40.0, 16000.0), "Freq", &format!("{:.0} Hz", p.mid1_freq_hz), false, KNOB_ORANGE).1 {
                p.mid1_freq_hz = log_norm_to_hz(m1f_n, 40.0, 16000.0);
                changed = true;
            }
            let mut m1w_n = ((p.mid1_width - 0.1) / 3.9).clamp(0.0, 1.0);
            if rotary_knob_at(ui, (slot_idx, "eq_m1w"), Pos2::new(origin.x + 280.0, origin.y + 132.0), 54.0, 14.0, &mut m1w_n, (0.5 - 0.1) / 3.9, "Width", &format!("{:.2}", p.mid1_width), false, KNOB_ORANGE).1 {
                p.mid1_width = m1w_n * 3.9 + 0.1;
                changed = true;
            }
            let mut m2f_n = hz_to_log_norm(p.mid2_freq_hz, 40.0, 16000.0);
            if rotary_knob_at(ui, (slot_idx, "eq_m2f"), Pos2::new(origin.x + 369.0, origin.y + 132.0), 54.0, 14.0, &mut m2f_n, hz_to_log_norm(1970.0, 40.0, 16000.0), "Freq", &format!("{:.0} Hz", p.mid2_freq_hz), false, KNOB_ORANGE).1 {
                p.mid2_freq_hz = log_norm_to_hz(m2f_n, 40.0, 16000.0);
                changed = true;
            }
            let mut m2w_n = ((p.mid2_width - 0.1) / 3.9).clamp(0.0, 1.0);
            if rotary_knob_at(ui, (slot_idx, "eq_m2w"), Pos2::new(origin.x + 439.0, origin.y + 132.0), 54.0, 14.0, &mut m2w_n, (0.5 - 0.1) / 3.9, "Width", &format!("{:.2}", p.mid2_width), false, KNOB_ORANGE).1 {
                p.mid2_width = m2w_n * 3.9 + 0.1;
                changed = true;
            }
            let mut hf_n = hz_to_log_norm(p.high_freq_hz, 50.0, 20000.0);
            if rotary_knob_at(ui, (slot_idx, "eq_hf"), Pos2::new(origin.x + 534.0, origin.y + 132.0), 54.0, 14.0, &mut hf_n, hz_to_log_norm(2610.0, 50.0, 20000.0), "Freq", &format!("{:.0} Hz", p.high_freq_hz), false, KNOB_ORANGE).1 {
                p.high_freq_hz = log_norm_to_hz(hf_n, 50.0, 20000.0);
                changed = true;
            }
        }
        _ => {}
    }

    (changed, remove_requested)
}
