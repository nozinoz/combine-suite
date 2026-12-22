//! Lower Group/Pattern Panel (`PAT-002..PAT-007`):
//! Left `163 px` Sound List (`24 px` rows) + Pad Matrix / Keyboard Piano strip,
//! Pattern Editor (`39 px` header, bar/beat grid, playhead), `7 px` splitter,
//! and bottom Velocity/Modulation lane (`0..127`, `# 1/16`, pencil toggle).

use combine_synth::dsp::midi_note_name;
use combine_synth::model::{ForageProject, PatternEditMode, QuantizeGrid, SOUNDS_PER_GROUP};
use combine_synth::theme::*;
use crate::ui::widgets::{paint_icon, IconKind};
use eframe::egui::{self, Color32, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};

pub enum PatternAction {
    None,
    TriggerSound(usize, u8),
}

pub fn render_group_pattern_panel(
    ui: &mut egui::Ui,
    project: &mut ForageProject,
    rect: Rect,
    playhead_step: f32,
    pad_flash: &[f32; SOUNDS_PER_GROUP],
) -> PatternAction {
    let mut action = PatternAction::None;
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, SURFACE_00);

    // Split left 163px Sound Column and right Pattern Canvas (PAT-002)
    let left_col_rect = Rect::from_min_size(rect.min, Vec2::new(SOUND_COL_WIDTH, rect.height()));
    let splitter_x = left_col_rect.right();
    painter.vline(splitter_x, rect.y_range(), Stroke::new(1.0, BLACK));

    let right_rect = Rect::from_min_max(Pos2::new(splitter_x + 1.0, rect.top()), rect.max);

    // Split upper Pattern Grid vs lower Modulation/Velocity Lane (`min-height: 61`, `7px` splitter) - PAT-006
    let mod_h = 84.0f32.max(MOD_LANE_MIN_H).min(rect.height() * 0.28);
    let upper_h = (rect.height() - mod_h - MOD_SPLITTER_H).max(160.0);

    let left_upper = Rect::from_min_size(left_col_rect.min, Vec2::new(SOUND_COL_WIDTH, upper_h));
    let left_split = Rect::from_min_size(Pos2::new(left_col_rect.left(), left_upper.bottom()), Vec2::new(SOUND_COL_WIDTH, MOD_SPLITTER_H));
    let left_lower = Rect::from_min_max(Pos2::new(left_col_rect.left(), left_split.bottom()), left_col_rect.max);

    let right_upper = Rect::from_min_size(right_rect.min, Vec2::new(right_rect.width(), upper_h));
    let right_split = Rect::from_min_size(Pos2::new(right_rect.left(), right_upper.bottom()), Vec2::new(right_rect.width(), MOD_SPLITTER_H));
    let right_lower = Rect::from_min_max(Pos2::new(right_rect.left(), right_split.bottom()), right_rect.max);

    // 7px splitter with 1px visible line
    painter.rect_filled(left_split, 0.0, SURFACE_00);
    painter.rect_filled(right_split, 0.0, SURFACE_00);
    painter.hline(rect.x_range(), left_split.center().y, Stroke::new(1.0, BLACK));

    // ---------------- Left Upper: Rail + Group Header + Sound List / Keyboard ----------------
    let rail_w = 24.0;
    let rail_r = Rect::from_min_size(left_upper.min, Vec2::new(rail_w, left_upper.height()));
    painter.vline(rail_r.right(), left_upper.y_range(), Stroke::new(1.0, BLACK));
    paint_icon(&painter, Pos2::new(rail_r.center().x, rail_r.top() + 18.0), 12.0, IconKind::IdeasGrid, CONTENT_HIGH);
    paint_icon(&painter, Pos2::new(rail_r.center().x, rail_r.top() + 42.0), 12.0, IconKind::MenuDots, CONTENT_LOW);
    paint_icon(&painter, Pos2::new(rail_r.center().x, rail_r.top() + 66.0), 12.0, IconKind::Waveform, CONTENT_LOW);

    let snd_area = Rect::from_min_max(Pos2::new(rail_r.right() + 1.0, left_upper.top()), left_upper.max);
    let g_col = palette_color(project.active_group().color_idx);
    let g_name = project.active_group().name.clone();

    // Header (39 px matching ClipEditorHeader) - PAT-003
    let hdr_r = Rect::from_min_size(snd_area.min, Vec2::new(snd_area.width(), PATTERN_HEADER_H));
    painter.hline(snd_area.x_range(), hdr_r.bottom(), Stroke::new(1.0, BLACK));

    let grp_drop_r = Rect::from_min_size(hdr_r.min, Vec2::new(hdr_r.width(), 20.0));
    let grp_drop_resp = ui.interact(grp_drop_r, ui.make_persistent_id("pat_grp_drop"), Sense::click());
    painter.text(
        Pos2::new(hdr_r.left() + 6.0, hdr_r.top() + 11.0),
        egui::Align2::LEFT_CENTER,
        &g_name,
        FontId::proportional(11.5),
        g_col,
    );
    paint_icon(&painter, Pos2::new(hdr_r.right() - 10.0, hdr_r.top() + 11.0), 7.0, IconKind::ChevronDown, CONTENT_MED);
    let mut select_group_idx: Option<usize> = None;
    let mut add_new_group = false;
    let grp_labels: Vec<(usize, String)> = project
        .data
        .groups
        .iter()
        .enumerate()
        .map(|(i, g)| (i, g.name.clone()))
        .collect();
    grp_drop_resp.context_menu(|ui| {
        for (gi, gname) in &grp_labels {
            if ui.selectable_label(project.data.active_group_idx == *gi, gname).clicked() {
                select_group_idx = Some(*gi);
                ui.close();
            }
        }
        ui.separator();
        if ui.button("+ New Group").clicked() {
            add_new_group = true;
            ui.close();
        }
    });
    if grp_drop_resp.clicked() {
        egui::Popup::open_id(ui.ctx(), grp_drop_resp.id);
    }
    if let Some(gi) = select_group_idx {
        project.apply_tx("Select Group", |d| d.active_group_idx = gi);
    }
    if add_new_group {
        project.add_group();
    }

    // Prehear / Pad Mode / Keyboard Roll toggles
    let spk_r = Rect::from_center_size(Pos2::new(hdr_r.left() + 12.0, hdr_r.bottom() - 10.0), Vec2::splat(16.0));
    let spk_resp = ui.interact(spk_r, ui.make_persistent_id("pat_prehear"), Sense::click());
    paint_icon(
        &painter,
        spk_r.center(),
        10.0,
        IconKind::Speaker(false),
        if spk_resp.hovered() { CONTENT_HIGH } else { CONTENT_MED },
    );
    if spk_resp.clicked() {
        let s_idx = project.data.active_sound_idx;
        let base_note = project.active_sound().base_note;
        action = PatternAction::TriggerSound(s_idx, base_note);
    }

    let pad_btn_r = Rect::from_center_size(Pos2::new(hdr_r.left() + 30.0, hdr_r.bottom() - 10.0), Vec2::splat(16.0));
    let kb_btn_r = Rect::from_center_size(Pos2::new(hdr_r.left() + 48.0, hdr_r.bottom() - 10.0), Vec2::splat(16.0));
    if ui.interact(pad_btn_r, ui.make_persistent_id("pat_mode_pad"), Sense::click()).clicked() {
        project.data.pattern_edit_mode = if project.data.pattern_edit_mode == PatternEditMode::PadMatrix {
            PatternEditMode::GroupGrid
        } else {
            PatternEditMode::PadMatrix
        };
    }
    if ui.interact(kb_btn_r, ui.make_persistent_id("pat_mode_kb"), Sense::click()).clicked() {
        project.data.pattern_edit_mode = if project.data.pattern_edit_mode == PatternEditMode::KeyboardRoll {
            PatternEditMode::GroupGrid
        } else {
            PatternEditMode::KeyboardRoll
        };
    }
    paint_icon(
        &painter,
        pad_btn_r.center(),
        10.5,
        IconKind::PadGrid,
        if project.data.pattern_edit_mode == PatternEditMode::PadMatrix { CONTENT_HIGH } else { CONTENT_SUB },
    );
    paint_icon(
        &painter,
        kb_btn_r.center(),
        11.0,
        IconKind::KeyboardRoll_Icon_Alias(),
        if project.data.pattern_edit_mode == PatternEditMode::KeyboardRoll { CONTENT_HIGH } else { CONTENT_SUB },
    );

    let list_area = Rect::from_min_max(Pos2::new(snd_area.left(), hdr_r.bottom() + 1.0), snd_area.max);
    let show_kb_strip = project.data.pattern_edit_mode == PatternEditMode::KeyboardRoll;
    let kb_strip_w = if show_kb_strip { 20.0 } else { 0.0 };
    let rows_area = Rect::from_min_max(list_area.min, Pos2::new(list_area.right() - kb_strip_w, list_area.bottom()));

    if project.data.pattern_edit_mode == PatternEditMode::PadMatrix {
        render_pad_matrix(ui, project, rows_area, pad_flash, &mut action);
    } else {
        // 1..16 Sound rows (`24 px` target, compact down cleanly at 631px height so all 16 fit) - PAT-003
        let active_s = project.data.active_sound_idx;
        let row_h = (rows_area.height() / SOUNDS_PER_GROUP as f32).clamp(11.0, SOUND_ROW_HEIGHT);
        let row_font: f32 = if row_h < 15.0 { 9.0 } else { 10.5 };
        for s_idx in 0..SOUNDS_PER_GROUP {
            let y0 = rows_area.top() + s_idx as f32 * row_h;
            let row_r = Rect::from_min_size(Pos2::new(rows_area.left(), y0), Vec2::new(rows_area.width(), row_h));
            let resp = ui.interact(row_r, ui.make_persistent_id(("snd_row", s_idx)), Sense::click());
            let is_sel = active_s == s_idx;
            let snd_name = project.active_group().sounds[s_idx].name.clone();
            let has_sample = project.active_group().sounds[s_idx].sample_path.is_some();
            let base_note = project.active_group().sounds[s_idx].base_note;
            let flash = pad_flash[s_idx].clamp(0.0, 1.0);

            if is_sel {
                painter.rect_filled(row_r, 0.0, SURFACE_02);
                painter.vline(row_r.left() + 1.0, row_r.y_range(), Stroke::new(2.0, g_col));
            } else if resp.hovered() {
                painter.rect_filled(row_r, 0.0, SURFACE_01);
            }
            if flash > 0.02 {
                let pad_cell = Rect::from_min_size(row_r.min, Vec2::new(22.0, row_h));
                painter.rect_filled(pad_cell, 0.0, with_alpha(g_col, (flash * 210.0) as u8));
                painter.rect_filled(row_r, 0.0, with_alpha(g_col, (flash * 55.0) as u8));
            }
            painter.hline(rows_area.x_range(), row_r.bottom(), Stroke::new(1.0, BLACK));
            painter.text(
                Pos2::new(row_r.left() + 11.0, row_r.center().y),
                egui::Align2::CENTER_CENTER,
                format!("{}", s_idx + 1),
                FontId::proportional(row_font.min(10.0)),
                if flash > 0.4 {
                    CONTENT_DARK
                } else if is_sel {
                    CONTENT_HIGH
                } else {
                    CONTENT_SUB
                },
            );
            painter.vline(row_r.left() + 22.0, row_r.y_range(), Stroke::new(1.0, BORDER_SUB));
            let name_clip = Rect::from_min_max(
                Pos2::new(row_r.left() + 24.0, row_r.top()),
                Pos2::new(row_r.right() - if has_sample { 12.0 } else { 2.0 }, row_r.bottom()),
            );
            ui.painter_at(name_clip).text(
                Pos2::new(row_r.left() + 28.0, row_r.center().y),
                egui::Align2::LEFT_CENTER,
                &snd_name,
                FontId::proportional(row_font),
                if is_sel { CONTENT_HIGH } else { CONTENT_MED },
            );
            if has_sample {
                painter.circle_filled(
                    Pos2::new(row_r.right() - 6.0, row_r.center().y),
                    2.5,
                    g_col,
                );
            }
            if resp.clicked() {
                project.data.active_sound_idx = s_idx;
                action = PatternAction::TriggerSound(s_idx, base_note);
            }
        }
    }

    // Vertical octave piano-key strip (`C1..C5` labeled `1..5`, MIDI 36..84) - PAT-004
    if show_kb_strip {
        let kb_r = Rect::from_min_max(Pos2::new(rows_area.right(), list_area.top()), list_area.max);
        painter.vline(kb_r.left(), kb_r.y_range(), Stroke::new(1.0, BLACK));
        let num_keys = 49usize; // C5 (84) down to C1 (36)
        let kh = kb_r.height() / num_keys as f32;
        for k in 0..num_keys {
            let midi = 84u8.saturating_sub(k as u8);
            let pc = midi % 12;
            let is_black = matches!(pc, 1 | 3 | 6 | 8 | 10);
            let kr = Rect::from_min_size(Pos2::new(kb_r.left() + 1.0, kb_r.top() + k as f32 * kh), Vec2::new(kb_r.width() - 1.0, kh));
            let col = if is_black {
                Color32::from_rgb(0x2A, 0x20, 0x1A)
            } else {
                Color32::from_rgb(0xA8, 0x7A, 0x5E)
            };
            painter.rect_filled(kr, 0.0, col);
            painter.hline(kr.x_range(), kr.bottom(), Stroke::new(1.0, Color32::from_rgb(0x18, 0x18, 0x18)));
            if pc == 0 {
                let oct = (midi as i32 / 12) - 2; // MIDI 36 -> C1 .. MIDI 84 -> C5
                painter.text(
                    Pos2::new(kr.left() + 4.0, kr.center().y),
                    egui::Align2::LEFT_CENTER,
                    format!("{oct}"),
                    FontId::proportional(7.5),
                    CONTENT_DARK,
                );
            }
            if ui.interact(kr, ui.make_persistent_id(("kb_strip", k)), Sense::click()).clicked() {
                action = PatternAction::TriggerSound(project.data.active_sound_idx, midi);
            }
        }
    }

    // ---------------- Left Lower: Modulation Sidebar (PAT-007) ----------------
    painter.rect_filled(left_lower, 0.0, SURFACE_00);
    let mod_rail = Rect::from_min_size(left_lower.min, Vec2::new(rail_w, left_lower.height()));
    painter.vline(mod_rail.right(), left_lower.y_range(), Stroke::new(1.0, BLACK));
    paint_icon(&painter, Pos2::new(mod_rail.center().x, mod_rail.top() + 16.0), 11.0, IconKind::ClockMacro, CONTENT_HIGH);

    let mod_side = Rect::from_min_max(Pos2::new(mod_rail.right() + 1.0, left_lower.top()), left_lower.max);
    let vel_chip = Rect::from_min_size(Pos2::new(mod_side.left() + 6.0, mod_side.top() + 6.0), Vec2::new(72.0, 18.0));
    painter.rect_filled(vel_chip, 1.0, SURFACE_03);
    painter.text(
        Pos2::new(vel_chip.left() + 6.0, vel_chip.center().y),
        egui::Align2::LEFT_CENTER,
        "Velocity",
        FontId::proportional(10.5),
        CONTENT_HIGH,
    );
    paint_icon(&painter, Pos2::new(vel_chip.left() + 6.0, vel_chip.bottom() + 12.0), 9.0, IconKind::Plus, CONTENT_MED);
    painter.text(Pos2::new(mod_side.right() - 6.0, mod_side.top() + 8.0), egui::Align2::RIGHT_TOP, "127", FontId::proportional(9.0), CONTENT_SUB);
    painter.text(Pos2::new(mod_side.right() - 6.0, mod_side.bottom() - 22.0), egui::Align2::RIGHT_BOTTOM, "0", FontId::proportional(9.0), CONTENT_SUB);

    // Bottom `# 1/16` + pencil toggle
    let q_bar = Rect::from_min_max(Pos2::new(mod_side.left(), mod_side.bottom() - 20.0), mod_side.max);
    painter.hline(mod_side.x_range(), q_bar.top(), Stroke::new(1.0, BORDER_SUB));
    let q_btn = Rect::from_min_size(q_bar.min, Vec2::new(66.0, 20.0));
    if ui.interact(q_btn, ui.make_persistent_id("mod_quant"), Sense::click()).clicked() {
        let idx = QuantizeGrid::ALL.iter().position(|q| *q == project.data.quantize).unwrap_or(4);
        project.data.quantize = QuantizeGrid::ALL[(idx + 1) % QuantizeGrid::ALL.len()];
    }
    painter.text(
        Pos2::new(q_btn.left() + 8.0, q_btn.center().y),
        egui::Align2::LEFT_CENTER,
        format!("#  {}", project.data.quantize.label()),
        FontId::proportional(10.5),
        CONTENT_HIGH,
    );
    let pen_r = Rect::from_center_size(Pos2::new(q_bar.right() - 12.0, q_bar.center().y), Vec2::splat(16.0));
    if ui.interact(pen_r, ui.make_persistent_id("mod_pencil"), Sense::click()).clicked() {
        project.data.step_pencil_mode = !project.data.step_pencil_mode;
    }
    paint_icon(
        &painter,
        pen_r.center(),
        10.0,
        IconKind::Pencil,
        if project.data.step_pencil_mode { g_col } else { CONTENT_LOW },
    );

    // ---------------- Right Upper: Pattern Header + Timeline + Note Grid (PAT-005) ----------------
    let pat_hdr = Rect::from_min_size(right_upper.min, Vec2::new(right_upper.width(), 21.0));
    let pat_tl = Rect::from_min_size(Pos2::new(right_upper.left(), pat_hdr.bottom()), Vec2::new(right_upper.width(), PATTERN_TIMELINE_H));
    painter.rect_filled(pat_hdr, 0.0, SURFACE_00);
    painter.rect_filled(pat_tl, 0.0, SURFACE_00);
    painter.hline(right_upper.x_range(), pat_tl.bottom(), Stroke::new(1.0, BLACK));

    let pat_name = project.active_pattern().name.clone();
    let pat_bars = project.active_pattern().length_bars;
    let start_bar = project.active_pattern().start_bar;
    let auto_len = project.active_pattern().auto_length;
    painter.text(
        Pos2::new(pat_hdr.left() + 8.0, pat_hdr.center().y),
        egui::Align2::LEFT_CENTER,
        &pat_name,
        FontId::proportional(11.5),
        g_col,
    );
    painter.text(
        Pos2::new(pat_hdr.right() - 120.0, pat_hdr.center().y),
        egui::Align2::RIGHT_CENTER,
        format!("Start:  {start_bar}:1:1"),
        FontId::proportional(10.5),
        CONTENT_MED,
    );
    painter.text(
        Pos2::new(pat_hdr.right() - 32.0, pat_hdr.center().y),
        egui::Align2::RIGHT_CENTER,
        if auto_len { "Length:  Auto".into() } else { format!("Length:  {pat_bars:.0}:0:0") },
        FontId::proportional(10.5),
        CONTENT_MED,
    );

    // Timeline grid geometry
    let total_steps_in_view = 32usize;
    let active_steps = project.active_pattern().total_steps(project.data.sig_num).min(total_steps_in_view);
    let step_w = (right_upper.width() / total_steps_in_view as f32).max(12.0);
    let active_end_x = right_upper.left() + active_steps as f32 * step_w;

    // Active range vs out-of-range shading
    let grid_r = Rect::from_min_max(Pos2::new(right_upper.left(), pat_tl.bottom() + 1.0), right_upper.max);
    painter.rect_filled(
        Rect::from_min_max(grid_r.min, Pos2::new(active_end_x.min(grid_r.right()), grid_r.bottom())),
        0.0,
        SURFACE_00,
    );
    if active_end_x < grid_r.right() {
        painter.rect_filled(
            Rect::from_min_max(Pos2::new(active_end_x, grid_r.top()), grid_r.max),
            0.0,
            Color32::from_rgb(0x13, 0x13, 0x13),
        );
    }

    // Timeline bar/beat numbers & gridlines
    for st in 0..=total_steps_in_view {
        let x = right_upper.left() + st as f32 * step_w;
        if x > right_upper.right() {
            break;
        }
        let is_bar = st % 16 == 0;
        let is_beat = st % 4 == 0;
        if is_bar {
            let bar_num = st / 16 + 1;
            painter.text(
                Pos2::new(x + 4.0, pat_tl.center().y),
                egui::Align2::LEFT_CENTER,
                format!("{bar_num}"),
                FontId::proportional(10.5),
                CONTENT_MED,
            );
            painter.vline(x, pat_tl.top()..=grid_r.bottom(), Stroke::new(1.0, GRID_BAR_LINE));
        } else if is_beat {
            let bar_num = st / 16 + 1;
            let beat_num = (st % 16) / 4 + 1;
            painter.text(
                Pos2::new(x + 4.0, pat_tl.center().y),
                egui::Align2::LEFT_CENTER,
                format!("{bar_num}.{beat_num}"),
                FontId::proportional(10.0),
                CONTENT_LOW,
            );
            painter.vline(x, pat_tl.top()..=grid_r.bottom(), Stroke::new(1.0, GRID_BEAT_LINE));
        } else {
            painter.vline(x, grid_r.top()..=grid_r.bottom(), Stroke::new(1.0, GRID_SUB_LINE));
        }
    }

    // Pattern end handle marker
    let end_tri = vec![
        Pos2::new(active_end_x - 5.0, pat_tl.center().y),
        Pos2::new(active_end_x, pat_tl.center().y - 5.0),
        Pos2::new(active_end_x, pat_tl.center().y + 5.0),
    ];
    painter.add(egui::Shape::convex_polygon(end_tri, Color32::WHITE, Stroke::NONE));

    // Horizontal grid rows & note rendering / click-to-toggle
    let active_sound = project.data.active_sound_idx;
    let notes = project.active_pattern().notes.clone();

    if show_kb_strip {
        let num_keys = 49usize;
        let kh = grid_r.height() / num_keys as f32;
        for k in 0..num_keys {
            let y0 = grid_r.top() + k as f32 * kh;
            let midi = 84u8.saturating_sub(k as u8);
            let is_black = matches!(midi % 12, 1 | 3 | 6 | 8 | 10);
            if is_black {
                painter.rect_filled(
                    Rect::from_min_size(Pos2::new(grid_r.left(), y0), Vec2::new(grid_r.width(), kh)),
                    0.0,
                    Color32::from_rgba_unmultiplied(0, 0, 0, 36),
                );
            }
            painter.hline(grid_r.x_range(), y0 + kh, Stroke::new(1.0, GRID_SUB_LINE));
        }
        // Notes for active sound
        for n in notes.iter().filter(|n| n.sound_idx == active_sound) {
            if n.pitch <= 84 && n.pitch >= 36 {
                let k = (84 - n.pitch) as usize;
                let y0 = grid_r.top() + k as f32 * kh;
                let nr = Rect::from_min_size(
                    Pos2::new(grid_r.left() + n.step * step_w + 1.0, y0 + 1.0),
                    Vec2::new((n.len_steps * step_w - 2.0).max(6.0), (kh - 2.0).max(4.0)),
                );
                let alpha = (80.0 + (n.velocity as f32 / 127.0) * 175.0) as u8;
                painter.rect_filled(nr, 1.5, with_alpha(g_col, alpha));
            }
        }
        let g_resp = ui.interact(grid_r, ui.make_persistent_id("pat_kb_grid"), Sense::click());
        if g_resp.clicked() {
            if let Some(pos) = g_resp.interact_pointer_pos() {
                let step = ((pos.x - grid_r.left()) / step_w).floor().max(0.0);
                let row = ((pos.y - grid_r.top()) / kh).floor().max(0.0) as u8;
                let midi = 84u8.saturating_sub(row.min(48));
                project.toggle_step_note(active_sound, step, midi, 108);
                let _ = midi_note_name(midi);
            }
        }
    } else {
        let row_h = (grid_r.height() / SOUNDS_PER_GROUP as f32).clamp(11.0, SOUND_ROW_HEIGHT);
        for s_idx in 0..SOUNDS_PER_GROUP {
            let y0 = grid_r.top() + s_idx as f32 * row_h;
            if s_idx == active_sound {
                painter.rect_filled(
                    Rect::from_min_size(Pos2::new(grid_r.left(), y0), Vec2::new(grid_r.width(), row_h)),
                    0.0,
                    Color32::from_rgba_unmultiplied(255, 255, 255, 12),
                );
            }
            let sep_col = if (s_idx + 1) % 4 == 0 { BORDER_LOW } else { GRID_SUB_LINE };
            painter.hline(grid_r.x_range(), y0 + row_h, Stroke::new(1.0, sep_col));
        }
        for n in &notes {
            if n.sound_idx < SOUNDS_PER_GROUP {
                let y0 = grid_r.top() + n.sound_idx as f32 * row_h;
                let nr = Rect::from_min_size(
                    Pos2::new(grid_r.left() + n.step * step_w + 1.0, y0 + 2.0),
                    Vec2::new((n.len_steps * step_w - 2.0).max(6.0), (row_h - 4.0).max(5.0)),
                );
                let alpha = (80.0 + (n.velocity as f32 / 127.0) * 175.0) as u8;
                painter.rect_filled(nr, 1.5, with_alpha(g_col, alpha));
            }
        }
        let g_resp = ui.interact(grid_r, ui.make_persistent_id("pat_drum_grid"), Sense::click());
        if g_resp.clicked() {
            if let Some(pos) = g_resp.interact_pointer_pos() {
                let step = ((pos.x - grid_r.left()) / step_w).floor().max(0.0);
                let s_idx = (((pos.y - grid_r.top()) / row_h).floor() as usize).min(SOUNDS_PER_GROUP - 1);
                let pitch = project.active_group().sounds[s_idx].base_note;
                project.toggle_step_note(s_idx, step, pitch, 108);
            }
        }
    }

    // ---------------- Right Lower: Velocity Lane (interactive drag) ----------------
    painter.rect_filled(right_lower, 0.0, SURFACE_00);
    for st in 0..=total_steps_in_view {
        let x = right_lower.left() + st as f32 * step_w;
        if x > right_lower.right() {
            break;
        }
        let col = if st % 16 == 0 {
            GRID_BAR_LINE
        } else if st % 4 == 0 {
            GRID_BEAT_LINE
        } else {
            GRID_SUB_LINE
        };
        painter.vline(x, right_lower.y_range(), Stroke::new(1.0, col));
    }
    let vel_resp = ui.interact(right_lower, ui.make_persistent_id("pat_vel_lane"), Sense::click_and_drag());
    if vel_resp.clicked() || vel_resp.dragged() {
        if let Some(pos) = vel_resp.interact_pointer_pos() {
            let target_step = ((pos.x - right_lower.left()) / step_w).floor();
            let norm_v = ((right_lower.bottom() - 4.0 - pos.y) / (right_lower.height() - 10.0).max(1.0)).clamp(0.02, 1.0);
            let new_vel = (norm_v * 127.0).round().clamp(1.0, 127.0) as u8;
            let gi = project.data.active_group_idx;
            let pi = project.data.groups[gi].active_pattern_idx;
            for n in &mut project.data.groups[gi].patterns[pi].notes {
                if (n.sound_idx == active_sound || !show_kb_strip) && (n.step - target_step).abs() < 0.6 {
                    n.velocity = new_vel;
                }
            }
        }
    }
    let notes_draw = project.active_pattern().notes.clone();
    for n in &notes_draw {
        if n.sound_idx == active_sound || !show_kb_strip {
            let x = right_lower.left() + n.step * step_w + 4.0;
            let norm = (n.velocity as f32 / 127.0).clamp(0.05, 1.0);
            let top_y = right_lower.bottom() - 4.0 - norm * (right_lower.height() - 10.0);
            painter.vline(x, top_y..=(right_lower.bottom() - 2.0), Stroke::new(2.0, g_col));
            painter.circle_filled(Pos2::new(x, top_y), 3.0, g_col);
        }
    }

    // Dashed/solid white vertical playhead across Timeline + Grid + Velocity lane
    let ph_x = right_upper.left() + (playhead_step % total_steps_in_view as f32) * step_w;
    if ph_x >= right_upper.left() && ph_x <= right_upper.right() {
        let mut y = pat_tl.top();
        while y < right_lower.bottom() {
            let y2 = (y + 5.0).min(right_lower.bottom());
            painter.vline(ph_x, y..=y2, Stroke::new(1.0, Color32::WHITE));
            y += 9.0;
        }
    }

    action
}

fn render_pad_matrix(
    ui: &mut egui::Ui,
    project: &mut ForageProject,
    rect: Rect,
    pad_flash: &[f32; SOUNDS_PER_GROUP],
    action: &mut PatternAction,
) {
    const PAD_KEYS: [&str; 16] = [
        "Z", "X", "C", "V", "A", "S", "D", "F", "Q", "W", "E", "R", "1", "2", "3", "4",
    ];
    let painter = ui.painter_at(rect);
    let pad_area = rect.shrink(6.0);
    let gap = 3.0;
    let pw = (pad_area.width() - gap * 3.0) / 4.0;
    let ph = (pad_area.height() - gap * 3.0).min(pw * 4.0) / 4.0;
    let g_col = palette_color(project.active_group().color_idx);

    for row in 0..4 {
        for col in 0..4 {
            let pad_idx = (3 - row) * 4 + col;
            let pr = Rect::from_min_size(
                Pos2::new(pad_area.left() + col as f32 * (pw + gap), pad_area.top() + row as f32 * (ph + gap)),
                Vec2::new(pw, ph),
            );
            let resp = ui.interact(pr, ui.make_persistent_id(("pad_mtx", pad_idx)), Sense::click());
            let focused = project.data.active_sound_idx == pad_idx;
            let flash = pad_flash[pad_idx].clamp(0.0, 1.0);
            let fill = if flash > 0.15 {
                Color32::WHITE.lerp_to_gamma(g_col, 1.0 - flash * 0.65)
            } else if focused {
                g_col
            } else {
                with_alpha(g_col, 90)
            };
            painter.rect_filled(pr, 2.0, fill);
            painter.rect_stroke(
                pr,
                2.0,
                Stroke::new(1.0, if focused || flash > 0.2 { Color32::WHITE } else { BLACK }),
                StrokeKind::Inside,
            );
            painter.text(
                Pos2::new(pr.left() + 3.0, pr.top() + 2.0),
                egui::Align2::LEFT_TOP,
                format!("{}", pad_idx + 1),
                FontId::proportional(9.0),
                if focused || flash > 0.4 { CONTENT_DARK } else { CONTENT_HIGH },
            );
            painter.text(
                Pos2::new(pr.right() - 3.0, pr.top() + 2.0),
                egui::Align2::RIGHT_TOP,
                PAD_KEYS[pad_idx],
                FontId::proportional(8.0),
                if focused || flash > 0.4 { CONTENT_DARK } else { CONTENT_LOW },
            );
            if let Some(snd) = project.active_group().sounds.get(pad_idx) {
                let lbl: String = snd.name.chars().take(6).collect();
                painter.text(
                    Pos2::new(pr.left() + 3.0, pr.bottom() - 2.0),
                    egui::Align2::LEFT_BOTTOM,
                    lbl,
                    FontId::proportional(7.5),
                    if focused || flash > 0.4 { CONTENT_DARK } else { CONTENT_MED },
                );
            }
            if resp.clicked() {
                project.data.active_sound_idx = pad_idx;
                let pitch = project.active_group().sounds[pad_idx].base_note;
                *action = PatternAction::TriggerSound(pad_idx, pitch);
            }
        }
    }
}

trait IconKindExt {
    #[allow(non_snake_case)]
    fn KeyboardRoll_Icon_Alias() -> IconKind;
}

impl IconKindExt for IconKind {
    fn KeyboardRoll_Icon_Alias() -> IconKind {
        IconKind::PianoKeys
    }
}
