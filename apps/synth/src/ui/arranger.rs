//! Top Song/Ideas Arranger Panel (`ARR-001..ARR-005`) and Middle Slot Strip (`PAT-001`).

use combine_synth::model::{ForageProject, SlotPlugin, SlotScope, SongViewMode};
use combine_synth::theme::*;
use crate::ui::widgets::{paint_icon, IconKind};
use eframe::egui::{self, Color32, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};

pub enum ArrangerAction {
    None,
    OpenSlotInMixer(usize),
}

pub fn render_song_panel(
    ui: &mut egui::Ui,
    project: &mut ForageProject,
    rect: Rect,
    playhead_step: f32,
) {
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, SURFACE_00);

    // Left vertical toggle rail (`Arranger` vs `Ideas` view switch) - ARR-002
    let rail_w = 26.0;
    let rail_rect = Rect::from_min_size(rect.min, Vec2::new(rail_w, rect.height()));
    painter.rect_filled(rail_rect, 0.0, SURFACE_00);
    painter.vline(rail_rect.right(), rect.y_range(), Stroke::new(1.0, BLACK));

    let ideas_r = Rect::from_center_size(Pos2::new(rail_rect.center().x, rail_rect.top() + 18.0), Vec2::splat(22.0));
    let arr_r = Rect::from_center_size(Pos2::new(rail_rect.center().x, rail_rect.top() + 44.0), Vec2::splat(22.0));

    if ui.interact(ideas_r, ui.make_persistent_id("song_mode_ideas"), Sense::click()).clicked() {
        project.data.song_view_mode = SongViewMode::Ideas;
    }
    if ui.interact(arr_r, ui.make_persistent_id("song_mode_arr"), Sense::click()).clicked() {
        project.data.song_view_mode = SongViewMode::Arranger;
    }

    let is_ideas = project.data.song_view_mode == SongViewMode::Ideas;
    paint_icon(
        &painter,
        ideas_r.center(),
        14.0,
        IconKind::IdeasGrid,
        if is_ideas { CONTENT_HIGH } else { CONTENT_SUB },
    );
    paint_icon(
        &painter,
        arr_r.center(),
        14.0,
        IconKind::ArrangerTimeline,
        if !is_ideas { CONTENT_HIGH } else { CONTENT_SUB },
    );

    let main_rect = Rect::from_min_max(Pos2::new(rail_rect.right() + 1.0, rect.top()), rect.max);
    if is_ideas {
        render_ideas_matrix(ui, project, main_rect);
    } else {
        render_arranger_timeline(ui, project, main_rect, playhead_step);
    }
}

fn render_ideas_matrix(ui: &mut egui::Ui, project: &mut ForageProject, rect: Rect) {
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, SURFACE_00);

    // 1. Scene Headers (32 px tall) - ARR-003
    let hdr_rect = Rect::from_min_size(rect.min, Vec2::new(rect.width(), ARRANGER_HEADER_H));
    painter.rect_filled(hdr_rect, 0.0, Color32::from_rgb(0x1C, 0x1C, 0x1C));
    painter.hline(rect.x_range(), hdr_rect.bottom(), Stroke::new(1.0, BLACK));

    let col_w = 104.0;
    let scene_count = project.data.scenes.len();
    for s_idx in 0..scene_count {
        let sc = &project.data.scenes[s_idx];
        let x0 = hdr_rect.left() + s_idx as f32 * col_w;
        let cell_r = Rect::from_min_size(Pos2::new(x0, hdr_rect.top()), Vec2::new(col_w, ARRANGER_HEADER_H));
        let resp = ui.interact(cell_r, ui.make_persistent_id(("ideas_sc_hdr", s_idx)), Sense::click());
        let focused = project.data.active_scene_idx == s_idx;
        let col = palette_color(sc.color_idx);
        if focused {
            painter.rect_filled(cell_r, 0.0, SURFACE_02);
            painter.hline(
                cell_r.x_range(),
                cell_r.top() + 1.5,
                Stroke::new(3.0, col),
            );
        }
        painter.vline(cell_r.right(), cell_r.y_range(), Stroke::new(1.0, BLACK));
        painter.text(
            cell_r.center(),
            egui::Align2::CENTER_CENTER,
            &sc.name,
            FontId::proportional(12.0),
            col,
        );
        if resp.clicked() {
            project.apply_tx("Select Scene", |d| d.active_scene_idx = s_idx);
        }
    }
    // '+' add scene button
    let add_sc_r = Rect::from_min_size(
        Pos2::new(hdr_rect.left() + scene_count as f32 * col_w, hdr_rect.top()),
        Vec2::new(32.0, ARRANGER_HEADER_H),
    );
    let add_sc_resp = ui.interact(add_sc_r, ui.make_persistent_id("ideas_add_sc"), Sense::click());
    paint_icon(
        &painter,
        add_sc_r.center(),
        12.0,
        IconKind::Plus,
        if add_sc_resp.hovered() { CONTENT_HIGH } else { CONTENT_LOW },
    );
    if add_sc_resp.clicked() {
        project.add_scene();
    }

    // 2. Group Footers along bottom of Ideas Matrix (42 px tall) - ARR-004
    let footer_h = 42.0;
    let footer_rect = Rect::from_min_max(
        Pos2::new(rect.left(), rect.bottom() - footer_h),
        rect.max,
    );
    painter.rect_filled(footer_rect, 0.0, SURFACE_00);
    painter.hline(rect.x_range(), footer_rect.top(), Stroke::new(1.0, BLACK));

    // 3. Matrix rows area
    let matrix_rect = Rect::from_min_max(
        Pos2::new(rect.left(), hdr_rect.bottom() + 1.0),
        Pos2::new(rect.right(), footer_rect.top()),
    );
    let row_h = 22.0;
    let num_rows = ((matrix_rect.height() / row_h).floor() as usize).max(4);
    for r_i in 0..num_rows {
        let y0 = matrix_rect.top() + r_i as f32 * row_h;
        painter.hline(rect.x_range(), y0 + row_h, Stroke::new(1.0, BORDER_SUB));
    }

    let group_count = project.data.groups.len();
    for g_idx in 0..group_count {
        let x0 = matrix_rect.left() + g_idx as f32 * col_w;
        let (g_col, g_id, g_name, active_pat_idx, pat_names) = {
            let g = &project.data.groups[g_idx];
            (
                palette_color(g.color_idx),
                g.id_label.clone(),
                g.name.clone(),
                g.active_pattern_idx,
                g.patterns.iter().map(|p| p.name.clone()).collect::<Vec<_>>(),
            )
        };
        let is_g_focus = project.data.active_group_idx == g_idx;

        // Vertical column grid
        painter.vline(x0 + col_w, matrix_rect.y_range(), Stroke::new(1.0, BLACK));

        // Pattern cells in this group column
        let pat_count = pat_names.len();
        for p_idx in 0..num_rows.min(pat_count + 2) {
            let cell_r = Rect::from_min_size(
                Pos2::new(x0 + 1.0, matrix_rect.top() + p_idx as f32 * row_h + 1.0),
                Vec2::new(col_w - 2.0, row_h - 2.0),
            );
            let resp = ui.interact(
                cell_r,
                ui.make_persistent_id(("ideas_cell", g_idx, p_idx)),
                Sense::click(),
            );
            if p_idx < pat_count {
                let is_active_pat = active_pat_idx == p_idx;
                let pill_col = if is_active_pat { g_col } else { palette_muted(project.data.groups[g_idx].color_idx) };
                painter.rect_filled(cell_r.shrink(1.0), 2.0, pill_col);
                painter.text(
                    Pos2::new(cell_r.left() + 7.0, cell_r.center().y),
                    egui::Align2::LEFT_CENTER,
                    &pat_names[p_idx],
                    FontId::proportional(11.0),
                    if is_active_pat { CONTENT_DARK } else { CONTENT_HIGH },
                );
                if resp.clicked() {
                    project.apply_tx("Select Pattern", |d| {
                        d.active_group_idx = g_idx;
                        d.groups[g_idx].active_pattern_idx = p_idx;
                    });
                }
            } else {
                if resp.hovered() {
                    painter.rect_filled(cell_r.shrink(1.0), 1.0, SURFACE_01);
                }
                if resp.double_clicked() {
                    project.apply_tx("Create Pattern", |d| {
                        let new_i = d.groups[g_idx].patterns.len();
                        d.groups[g_idx]
                            .patterns
                            .push(combine_synth::model::Pattern::empty(format!("Pattern {}", new_i + 1)));
                        d.groups[g_idx].active_pattern_idx = new_i;
                        d.active_group_idx = g_idx;
                    });
                }
            }
        }

        // Group footer card
        let f_cell = Rect::from_min_size(
            Pos2::new(x0, footer_rect.top() + 1.0),
            Vec2::new(col_w, footer_h - 1.0),
        );
        let f_resp = ui.interact(f_cell, ui.make_persistent_id(("ideas_grp_ftr", g_idx)), Sense::click());
        if is_g_focus {
            painter.rect_filled(f_cell, 0.0, g_col);
        } else {
            painter.rect_filled(f_cell, 0.0, SURFACE_01);
        }
        painter.vline(f_cell.right(), f_cell.y_range(), Stroke::new(1.0, BLACK));
        painter.text(
            Pos2::new(f_cell.left() + 8.0, f_cell.top() + 8.0),
            egui::Align2::LEFT_TOP,
            &g_id,
            FontId::proportional(13.0),
            if is_g_focus { CONTENT_DARK } else { g_col },
        );
        painter.text(
            Pos2::new(f_cell.left() + 8.0, f_cell.bottom() - 8.0),
            egui::Align2::LEFT_BOTTOM,
            &g_name,
            FontId::proportional(11.0),
            if is_g_focus { CONTENT_DARK } else { CONTENT_MED },
        );
        if f_resp.clicked() {
            project.apply_tx("Select Group", |d| d.active_group_idx = g_idx);
        }
    }

    // '+' add group in footer
    let add_g_r = Rect::from_min_size(
        Pos2::new(footer_rect.left() + group_count as f32 * col_w, footer_rect.top() + 1.0),
        Vec2::new(34.0, footer_h - 1.0),
    );
    let add_g_resp = ui.interact(add_g_r, ui.make_persistent_id("ideas_add_grp"), Sense::click());
    paint_icon(
        &painter,
        add_g_r.center(),
        12.0,
        IconKind::Plus,
        if add_g_resp.hovered() { CONTENT_HIGH } else { CONTENT_LOW },
    );
    if add_g_resp.clicked() {
        project.add_group();
    }
}

fn render_arranger_timeline(
    ui: &mut egui::Ui,
    project: &mut ForageProject,
    rect: Rect,
    playhead_step: f32,
) {
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, SURFACE_00);

    // Group labels column (100 px) on left of arranger timeline
    let label_w = 110.0;
    let sc_hdr = Rect::from_min_size(
        Pos2::new(rect.left() + label_w, rect.top()),
        Vec2::new(rect.width() - label_w, ARRANGER_HEADER_H),
    );
    let ruler_r = Rect::from_min_size(
        Pos2::new(rect.left() + label_w, sc_hdr.bottom()),
        Vec2::new(rect.width() - label_w, ARRANGER_TIMELINE_H),
    );
    painter.rect_filled(sc_hdr, 0.0, SURFACE_01);
    painter.rect_filled(ruler_r, 0.0, SURFACE_00);
    painter.hline(rect.x_range(), sc_hdr.bottom(), Stroke::new(1.0, BLACK));
    painter.hline(rect.x_range(), ruler_r.bottom(), Stroke::new(1.0, BLACK));
    painter.vline(rect.left() + label_w, rect.y_range(), Stroke::new(1.0, BLACK));

    let px_per_bar = 68.0;
    // Loop highlight on ruler
    if project.data.loop_enabled {
        let lp_w = (project.data.scenes.iter().map(|s| s.length_bars).sum::<f32>()).max(2.0) * px_per_bar;
        let lp_r = Rect::from_min_size(ruler_r.min, Vec2::new(lp_w.min(ruler_r.width()), ruler_r.height()));
        painter.rect_filled(lp_r, 0.0, Color32::from_rgba_unmultiplied(255, 255, 255, 26));
    }

    // Scene blocks in Arranger header
    let mut sx = sc_hdr.left();
    for (i, sc) in project.data.scenes.iter().enumerate() {
        let w = sc.length_bars * px_per_bar;
        let sr = Rect::from_min_size(Pos2::new(sx, sc_hdr.top()), Vec2::new(w, ARRANGER_HEADER_H));
        let col = palette_color(sc.color_idx);
        let focused = project.data.active_scene_idx == i;
        painter.rect_filled(sr, 0.0, if focused { SURFACE_02 } else { SURFACE_01 });
        painter.hline(sr.x_range(), sr.top() + 1.5, Stroke::new(3.0, col));
        painter.vline(sr.right(), sr.y_range(), Stroke::new(1.0, BLACK));
        painter.text(
            Pos2::new(sr.left() + 7.0, sr.center().y),
            egui::Align2::LEFT_CENTER,
            &sc.name,
            FontId::proportional(11.5),
            col,
        );
        if ui.interact(sr, ui.make_persistent_id(("arr_sc", i)), Sense::click()).clicked() {
            project.data.active_scene_idx = i;
        }
        sx += w;
    }

    // Bar ruler ticks (ARR-005)
    let total_bars = ((ruler_r.width() / px_per_bar).ceil() as usize).max(4);
    for b in 0..total_bars {
        let bx = ruler_r.left() + b as f32 * px_per_bar;
        painter.vline(bx, ruler_r.y_range(), Stroke::new(1.0, GRID_BAR_LINE));
        painter.text(
            Pos2::new(bx + 5.0, ruler_r.center().y),
            egui::Align2::LEFT_CENTER,
            format!("{}", b + 1),
            FontId::proportional(10.5),
            CONTENT_LOW,
        );
        for beat in 1..4 {
            let btx = bx + beat as f32 * (px_per_bar / 4.0);
            painter.vline(btx, (ruler_r.bottom() - 5.0)..=ruler_r.bottom(), Stroke::new(1.0, GRID_BEAT_LINE));
        }
    }

    // Group rows & clips
    let body_top = ruler_r.bottom() + 1.0;
    for (g_idx, g) in project.data.groups.iter().enumerate() {
        let y0 = body_top + g_idx as f32 * ARRANGER_TRACK_H;
        if y0 > rect.bottom() {
            break;
        }
        let col = palette_color(g.color_idx);
        let lbl_r = Rect::from_min_size(Pos2::new(rect.left(), y0), Vec2::new(label_w, ARRANGER_TRACK_H));
        painter.rect_filled(lbl_r, 0.0, if project.data.active_group_idx == g_idx { SURFACE_02 } else { SURFACE_01 });
        painter.text(
            Pos2::new(lbl_r.left() + 10.0, lbl_r.center().y),
            egui::Align2::LEFT_CENTER,
            format!("{}  {}", g.id_label, g.name),
            FontId::proportional(11.0),
            col,
        );
        painter.hline(rect.x_range(), y0 + ARRANGER_TRACK_H, Stroke::new(1.0, BLACK));

        // Clips across scenes
        let mut cx = ruler_r.left();
        for sc in &project.data.scenes {
            let w = sc.length_bars * px_per_bar;
            if let Some(Some(p_idx)) = sc.group_patterns.get(g_idx) {
                if let Some(pat) = g.patterns.get(*p_idx) {
                    let clip_r = Rect::from_min_size(
                        Pos2::new(cx + 1.0, y0 + 2.0),
                        Vec2::new((w - 2.0).max(12.0), ARRANGER_TRACK_H - 4.0),
                    );
                    painter.rect_filled(clip_r, 2.0, col);
                    painter.text(
                        Pos2::new(clip_r.left() + 6.0, clip_r.center().y),
                        egui::Align2::LEFT_CENTER,
                        &pat.name,
                        FontId::proportional(11.0),
                        CONTENT_DARK,
                    );
                }
            }
            cx += w;
        }
    }

    // 1px white playhead (ARR-005)
    let bar_pos = playhead_step / (project.data.sig_num.max(1) as f32 * 4.0);
    let ph_x = ruler_r.left() + bar_pos * px_per_bar;
    if ph_x >= ruler_r.left() && ph_x <= rect.right() {
        painter.vline(ph_x, ruler_r.top()..=rect.bottom(), Stroke::new(1.0, Color32::WHITE));
    }
}

// ---------------------------------------------------------------------------
// Middle Slot Chain Strip (PAT-001)
// ---------------------------------------------------------------------------

pub fn render_slot_strip(
    ui: &mut egui::Ui,
    project: &mut ForageProject,
    rect: Rect,
) -> ArrangerAction {
    let mut action = ArrangerAction::None;
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, SURFACE_00);

    // Left vertical icon rail (26 px)
    let rail_w = 26.0;
    let rail_r = Rect::from_min_size(rect.min, Vec2::new(rail_w, rect.height()));
    painter.vline(rail_r.right(), rect.y_range(), Stroke::new(1.0, BLACK));
    paint_icon(&painter, Pos2::new(rail_r.center().x, rail_r.top() + 18.0), 13.0, IconKind::ClockMacro, CONTENT_LOW);
    paint_icon(&painter, Pos2::new(rail_r.center().x, rail_r.top() + 42.0), 13.0, IconKind::PlugSlot, CONTENT_HIGH);
    paint_icon(&painter, Pos2::new(rail_r.center().x, rail_r.bottom() - 12.0), 9.0, IconKind::ChevronDown, CONTENT_LOW);

    // Left slot column (142 px wide)
    let slot_col_w = 142.0;
    let slot_col = Rect::from_min_size(Pos2::new(rail_r.right() + 1.0, rect.top()), Vec2::new(slot_col_w, rect.height()));
    painter.vline(slot_col.right(), rect.y_range(), Stroke::new(1.0, BLACK));

    // MASTER | GROUP | SOUND tabs
    let mut tx = slot_col.left() + 8.0;
    let ty = slot_col.top() + 13.0;
    for (scope, lbl) in [
        (SlotScope::Master, "MASTER"),
        (SlotScope::Group, "GROUP"),
        (SlotScope::Sound, "SOUND"),
    ] {
        let w = lbl.len() as f32 * 6.0 + 4.0;
        let tr = Rect::from_center_size(Pos2::new(tx + w * 0.5, ty), Vec2::new(w, 16.0));
        let active = project.data.slot_scope == scope;
        if ui.interact(tr, ui.make_persistent_id(("slot_scope", lbl)), Sense::click()).clicked() {
            project.data.slot_scope = scope;
        }
        painter.text(
            tr.center(),
            egui::Align2::CENTER_CENTER,
            lbl,
            FontId::proportional(9.5),
            if active { CONTENT_HIGH } else { CONTENT_SUB },
        );
        tx += w + 8.0;
    }

    // Active entity title + orange magnifying glass
    let g_col = palette_color(project.active_group().color_idx);
    let entity_name = match project.data.slot_scope {
        SlotScope::Master => "Master".to_string(),
        SlotScope::Group => project.active_group().name.clone(),
        SlotScope::Sound => project.active_sound().name.clone(),
    };
    let name_y = slot_col.top() + 34.0;
    painter.text(
        Pos2::new(slot_col.left() + 8.0, name_y),
        egui::Align2::LEFT_CENTER,
        entity_name,
        FontId::proportional(13.0),
        if project.data.slot_scope == SlotScope::Master { CONTENT_HIGH } else { g_col },
    );
    paint_icon(
        &painter,
        Pos2::new(slot_col.right() - 14.0, name_y),
        12.0,
        IconKind::Search,
        g_col,
    );

    // Slot chips + '+' insert slot button
    let chip_r = Rect::from_min_size(
        Pos2::new(slot_col.left() + 8.0, slot_col.top() + 48.0),
        Vec2::new(slot_col.width() - 16.0, 22.0),
    );
    let slots = project.active_slots().to_vec();
    if let Some(first) = slots.first() {
        painter.rect_filled(chip_r, 1.0, SURFACE_02);
        painter.text(
            Pos2::new(chip_r.left() + 8.0, chip_r.center().y),
            egui::Align2::LEFT_CENTER,
            first.plugin.short_name(),
            FontId::proportional(11.0),
            CONTENT_HIGH,
        );
        if ui.interact(chip_r, ui.make_persistent_id("slot_chip_0"), Sense::click()).clicked() {
            action = ArrangerAction::OpenSlotInMixer(0);
        }
    } else {
        painter.rect_filled(chip_r, 1.0, SURFACE_02);
        paint_icon(
            &painter,
            Pos2::new(chip_r.left() + 12.0, chip_r.center().y),
            10.0,
            IconKind::Plus,
            CONTENT_MED,
        );
        if ui.interact(chip_r, ui.make_persistent_id("slot_chip_add"), Sense::click()).clicked() {
            project.insert_fx_slot(SlotPlugin::Eq(Default::default()));
        }
    }

    // Right area: horizontal chain chips + '+' button
    let param_area = Rect::from_min_max(Pos2::new(slot_col.right() + 1.0, rect.top()), rect.max);
    painter.rect_filled(param_area, 0.0, SURFACE_00);
    let mut cx = param_area.left() + 12.0;
    for (idx, sl) in slots.iter().enumerate() {
        let cr = Rect::from_min_size(Pos2::new(cx, param_area.top() + 12.0), Vec2::new(112.0, 24.0));
        let sel = project.data.active_slot_idx == idx;
        painter.rect_filled(cr, 2.0, if sel { SURFACE_03 } else { SURFACE_01 });
        painter.rect_stroke(cr, 2.0, Stroke::new(1.0, BORDER_LOW), StrokeKind::Inside);
        painter.circle_filled(
            Pos2::new(cr.left() + 10.0, cr.center().y),
            3.0,
            if sl.enabled { g_col } else { CONTENT_SUB },
        );
        painter.text(
            Pos2::new(cr.left() + 20.0, cr.center().y),
            egui::Align2::LEFT_CENTER,
            sl.plugin.short_name(),
            FontId::proportional(11.0),
            if sel { CONTENT_HIGH } else { CONTENT_MED },
        );
        if ui.interact(cr, ui.make_persistent_id(("chain_slot", idx)), Sense::click()).clicked() {
            project.data.active_slot_idx = idx;
            action = ArrangerAction::OpenSlotInMixer(idx);
        }
        cx += 118.0;
    }

    let add_r = Rect::from_min_size(Pos2::new(cx, param_area.top() + 12.0), Vec2::new(26.0, 24.0));
    painter.rect_filled(add_r, 2.0, SURFACE_01);
    let add_resp = ui.interact(add_r, ui.make_persistent_id("chain_add_btn"), Sense::click());
    paint_icon(&painter, add_r.center(), 11.0, IconKind::Plus, CONTENT_MED);
    add_resp.context_menu(|ui| {
        if ui.button("Add Sampler").clicked() {
            let voice = project.active_sound().voice_kind;
            let sp = project.active_sound().sample_path.clone();
            project.insert_fx_slot(SlotPlugin::default_sampler(voice, sp));
            ui.close();
        }
        if ui.button("Add Freq Shifter").clicked() {
            project.insert_fx_slot(SlotPlugin::FreqShifter(Default::default()));
            ui.close();
        }
        if ui.button("Add Reflex").clicked() {
            project.insert_fx_slot(SlotPlugin::Reflex(Default::default()));
            ui.close();
        }
        if ui.button("Add EQ").clicked() {
            project.insert_fx_slot(SlotPlugin::Eq(Default::default()));
            ui.close();
        }
    });
    if add_resp.clicked() {
        let next = match slots.len() % 3 {
            0 => SlotPlugin::FreqShifter(Default::default()),
            1 => SlotPlugin::Reflex(Default::default()),
            _ => SlotPlugin::Eq(Default::default()),
        };
        project.insert_fx_slot(next);
    }

    action
}
