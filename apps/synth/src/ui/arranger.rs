//! Top Song/Ideas Arranger Panel (`ARR-001..ARR-005`) and Middle Parameter Area (`ParameterArea.txt`).

use combine_synth::model::{
    ChainAreaMode, ChannelSubPage, ChordMode, ColorTarget, ForageProject, InsertSlot,
    MacroBinding, NoteRepeatRate, Pattern, ScaleType, SlotParamDesc, SlotPlugin, SlotScope,
    SongViewMode, MAX_GROUPS,
};
use combine_synth::theme::*;
use crate::ui::widgets::{maschine_knob_at, paint_icon, IconKind, KnobSize};
use eframe::egui::{self, Color32, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};

pub enum ArrangerAction {
    None,
    OpenSlotInMixer(usize),
}

// ---------------------------------------------------------------------------
// Transient Inline Rename State (stored in egui temp data)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RenameTarget {
    Scene(usize),
    Group(usize),
    Pattern(usize, usize),
    Section(usize),
}

#[derive(Clone, Debug, Default)]
struct InlineRenameState {
    target: Option<RenameTarget>,
    text: String,
    focus_requested: bool,
}

fn load_rename_state(ui: &egui::Ui) -> InlineRenameState {
    let id = ui.make_persistent_id("arranger_inline_rename");
    ui.data(|d| d.get_temp::<InlineRenameState>(id).unwrap_or_default())
}

fn store_rename_state(ui: &egui::Ui, state: InlineRenameState) {
    let id = ui.make_persistent_id("arranger_inline_rename");
    ui.data_mut(|d| d.insert_temp(id, state));
}

fn render_inline_rename_box(
    ui: &mut egui::Ui,
    rect: Rect,
    state: &mut InlineRenameState,
    id_salt: &str,
) -> Option<String> {
    let mut committed: Option<String> = None;
    let mut cancel = false;
    let edit_rect = rect.shrink2(Vec2::new(3.0, 3.0));
    ui.painter().rect_filled(edit_rect, 2.0, SURFACE_TEXT_EDIT);
    ui.painter()
        .rect_stroke(edit_rect, 2.0, Stroke::new(1.0, BORDER_MED), StrokeKind::Inside);

    ui.scope_builder(egui::UiBuilder::new().max_rect(edit_rect), |ui| {
        let te = egui::TextEdit::singleline(&mut state.text)
            .id_source(id_salt)
            .font(FontId::proportional(11.5))
            .text_color(CONTENT_HIGH)
            .frame(egui::Frame::NONE)
            .desired_width(edit_rect.width() - 4.0);
        let resp = ui.add(te);
        if state.focus_requested {
            resp.request_focus();
            state.focus_requested = false;
        }
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            cancel = true;
        } else if ui.input(|i| i.key_pressed(egui::Key::Enter)) || resp.lost_focus() {
            let trimmed = state.text.trim().to_string();
            if !trimmed.is_empty() {
                committed = Some(trimmed);
            } else {
                cancel = true;
            }
        }
    });

    if cancel || committed.is_some() {
        state.target = None;
    }
    committed
}

fn render_color_palette_menu(ui: &mut egui::Ui, current_idx: usize) -> Option<usize> {
    let mut chosen = None;
    ui.label(egui::RichText::new("Color").size(11.0).color(CONTENT_MED));
    for row in 0..2 {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(3.0);
            for col in 0..9 {
                let idx = row * 9 + col;
                if idx >= PALETTE_1.len() {
                    break;
                }
                let swatch_col = palette_color(idx);
                let (sr, sresp) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::click());
                ui.painter().rect_filled(sr, 2.0, swatch_col);
                if idx == current_idx % PALETTE_1.len() {
                    ui.painter().rect_stroke(
                        sr,
                        2.0,
                        Stroke::new(1.5, Color32::WHITE),
                        StrokeKind::Inside,
                    );
                }
                if sresp.clicked() {
                    chosen = Some(idx);
                }
            }
        });
    }
    chosen
}

fn paint_plus_button(
    ui: &mut egui::Ui,
    painter: &egui::Painter,
    rect: Rect,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    bg: Color32,
) -> egui::Response {
    let resp = ui.interact(rect, ui.make_persistent_id(id_salt), Sense::click());
    painter.rect_filled(rect, 0.0, bg);
    if resp.hovered() {
        painter.rect_filled(rect, 0.0, STATE_HOVERED);
    }
    paint_icon(
        painter,
        rect.center(),
        11.0,
        IconKind::Plus,
        if resp.hovered() { CONTENT_HIGH } else { CONTENT_LOW },
    );
    resp
}

// ---------------------------------------------------------------------------
// Top SongPanel (Left 32px Rail + Ideas Space / Song Arranger)
// ---------------------------------------------------------------------------

pub fn render_song_panel(
    ui: &mut egui::Ui,
    project: &mut ForageProject,
    rect: Rect,
    playhead_step: f32,
) {
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, BLACK);

    // Left 32px rail (`SURFACE_05 = #212121`, LeftPanel.txt:20) + 1px BLACK right hairline
    let rail_w = 32.0;
    let rail_rect = Rect::from_min_size(rect.min, Vec2::new(rail_w, rect.height()));
    painter.rect_filled(rail_rect, 0.0, SURFACE_05);
    painter.vline(rail_rect.right(), rect.y_range(), Stroke::new(1.0, BLACK));

    let ideas_r = Rect::from_center_size(
        Pos2::new(rail_rect.center().x, rail_rect.top() + 18.0),
        Vec2::splat(24.0),
    );
    let arr_r = Rect::from_center_size(
        Pos2::new(rail_rect.center().x, rail_rect.top() + 44.0),
        Vec2::splat(24.0),
    );

    let ideas_resp = ui
        .interact(ideas_r, ui.make_persistent_id("song_mode_ideas"), Sense::click())
        .on_hover_text("Ideas View");
    let arr_resp = ui
        .interact(arr_r, ui.make_persistent_id("song_mode_arr"), Sense::click())
        .on_hover_text("Song Arranger View");

    if ideas_resp.clicked() {
        project.data.song_view_mode = SongViewMode::Ideas;
    }
    if arr_resp.clicked() {
        project.data.song_view_mode = SongViewMode::Arranger;
    }

    let is_ideas = project.data.song_view_mode == SongViewMode::Ideas;
    if ideas_resp.hovered() || is_ideas {
        painter.rect_filled(
            ideas_r,
            2.0,
            if is_ideas { STATE_ACTIVE } else { STATE_HOVERED },
        );
    }
    if arr_resp.hovered() || !is_ideas {
        painter.rect_filled(
            arr_r,
            2.0,
            if !is_ideas { STATE_ACTIVE } else { STATE_HOVERED },
        );
    }

    paint_icon(
        &painter,
        ideas_r.center(),
        14.0,
        IconKind::IdeasMatrix,
        if is_ideas { CONTENT_HIGH } else { CONTENT_SUB },
    );
    paint_icon(
        &painter,
        arr_r.center(),
        14.0,
        IconKind::SongClipArranger,
        if !is_ideas { CONTENT_HIGH } else { CONTENT_SUB },
    );

    let main_rect = Rect::from_min_max(Pos2::new(rail_rect.right() + 1.0, rect.top()), rect.max);
    if is_ideas {
        render_ideas_matrix(ui, project, main_rect);
    } else {
        render_arranger_timeline(ui, project, main_rect, playhead_step);
    }
}

// ---------------------------------------------------------------------------
// Ideas Space (`IdeaSpace.txt` + Maschine 3 `3.4.1`)
// ---------------------------------------------------------------------------

fn render_ideas_matrix(ui: &mut egui::Ui, project: &mut ForageProject, rect: Rect) {
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, SURFACE_00);

    let mut rename = load_rename_state(ui);
    let col_w = IDEA_COL_W; // 99.0 px

    // 1. Top 32px Scene Header (`IdeaSpace.txt:25-140`)
    let hdr_rect = Rect::from_min_size(rect.min, Vec2::new(rect.width(), ARRANGER_HEADER_H));
    painter.rect_filled(hdr_rect, 0.0, SURFACE_00);
    painter.hline(rect.x_range(), hdr_rect.bottom(), Stroke::new(1.0, BLACK));

    let scene_count = project.data.scenes.len();
    let mut dup_scene_idx: Option<usize> = None;
    let mut del_scene_idx: Option<usize> = None;
    let mut set_scene_len: Option<(usize, f32)> = None;
    let mut set_scene_color: Option<(usize, usize)> = None;

    for s_idx in 0..scene_count {
        let x0 = hdr_rect.left() + s_idx as f32 * col_w;
        if x0 >= hdr_rect.right() {
            break;
        }
        let cell_r = Rect::from_min_size(Pos2::new(x0, hdr_rect.top()), Vec2::new(col_w, ARRANGER_HEADER_H));
        let (sc_name, sc_col_idx) = {
            let sc = &project.data.scenes[s_idx];
            (sc.name.clone(), sc.color_idx)
        };
        let focused = project.data.active_scene_idx == s_idx;
        let col = palette_color(sc_col_idx);

        // Background: SURFACE_05 (#212121) for tabs, lifted slightly when focused
        painter.rect_filled(cell_r, 0.0, if focused { SURFACE_01 } else { SURFACE_05 });

        // Top 3px colored bar across Scene tab; active Scene also gets bottom 3px accent bar
        painter.rect_filled(
            Rect::from_min_size(cell_r.min, Vec2::new(cell_r.width(), 3.0)),
            0.0,
            col,
        );
        let bottom_bar_col = if focused { col } else { Color32::from_rgb(0x2B, 0x2B, 0x2B) };
        painter.rect_filled(
            Rect::from_min_size(
                Pos2::new(cell_r.left(), cell_r.bottom() - 3.0),
                Vec2::new(cell_r.width(), 3.0),
            ),
            0.0,
            bottom_bar_col,
        );
        painter.vline(cell_r.right(), cell_r.y_range(), Stroke::new(1.0, BLACK));

        if rename.target == Some(RenameTarget::Scene(s_idx)) {
            if let Some(new_name) = render_inline_rename_box(ui, cell_r, &mut rename, "rename_scene")
            {
                project.apply_tx("Rename Scene", |d| {
                    if let Some(sc) = d.scenes.get_mut(s_idx) {
                        sc.name = new_name;
                    }
                });
            }
        } else {
            let resp = ui.interact(
                cell_r,
                ui.make_persistent_id(("ideas_sc_hdr", s_idx)),
                Sense::click(),
            );
            if resp.hovered() && !focused {
                painter.rect_filled(cell_r, 0.0, STATE_HOVERED);
            }
            painter.text(
                cell_r.center(),
                egui::Align2::CENTER_CENTER,
                &sc_name,
                FontId::proportional(12.0),
                col,
            );
            if resp.clicked() {
                project.apply_tx("Select Scene", |d| d.active_scene_idx = s_idx);
            }
            if resp.double_clicked() {
                rename.target = Some(RenameTarget::Scene(s_idx));
                rename.text = sc_name.clone();
                rename.focus_requested = true;
            }
            resp.context_menu(|ui| {
                if ui.button("Rename Scene").clicked() {
                    rename.target = Some(RenameTarget::Scene(s_idx));
                    rename.text = sc_name.clone();
                    rename.focus_requested = true;
                    ui.close();
                }
                if ui.button("Duplicate Scene").clicked() {
                    dup_scene_idx = Some(s_idx);
                    ui.close();
                }
                ui.menu_button("Scene Length", |ui| {
                    for bars in [1.0f32, 2.0, 4.0, 8.0] {
                        if ui.button(format!("{bars:.0} Bar(s)")).clicked() {
                            set_scene_len = Some((s_idx, bars));
                            ui.close();
                        }
                    }
                });
                ui.separator();
                if let Some(c_idx) = render_color_palette_menu(ui, sc_col_idx) {
                    set_scene_color = Some((s_idx, c_idx));
                    ui.close();
                }
                if scene_count > 1 {
                    ui.separator();
                    if ui.button("Delete Scene").clicked() {
                        del_scene_idx = Some(s_idx);
                        ui.close();
                    }
                }
            });
        }
    }

    if let Some(s_idx) = dup_scene_idx {
        project.apply_tx("Duplicate Scene", |d| {
            if let Some(src) = d.scenes.get(s_idx).cloned() {
                let mut dup = src;
                dup.name = format!("{} Copy", dup.name);
                let insert_at = (s_idx + 1).min(d.scenes.len());
                d.scenes.insert(insert_at, dup);
                d.active_scene_idx = insert_at;
            }
        });
    }
    if let Some((s_idx, bars)) = set_scene_len {
        project.apply_tx("Set Scene Length", |d| {
            if let Some(sc) = d.scenes.get_mut(s_idx) {
                sc.length_bars = bars;
            }
        });
    }
    if let Some((s_idx, c_idx)) = set_scene_color {
        project.set_color(ColorTarget::Scene(s_idx), c_idx);
    }
    if let Some(s_idx) = del_scene_idx {
        if project.data.scenes.len() > 1 {
            project.apply_tx("Delete Scene", |d| {
                d.scenes.remove(s_idx);
                d.active_scene_idx = d.active_scene_idx.min(d.scenes.len().saturating_sub(1));
                for sec in &mut d.sections {
                    sec.scene_idx = sec.scene_idx.min(d.scenes.len().saturating_sub(1));
                }
            });
        }
    }

    // 27px '+' add Scene button on right (`IdeaSpace.txt:34`)
    let add_sc_x = hdr_rect.left() + scene_count as f32 * col_w;
    if add_sc_x < hdr_rect.right() {
        let add_sc_r = Rect::from_min_size(
            Pos2::new(add_sc_x, hdr_rect.top()),
            Vec2::new(27.0, ARRANGER_HEADER_H),
        );
        let add_sc_resp =
            paint_plus_button(ui, &painter, add_sc_r, "ideas_add_sc", SURFACE_05);
        painter.vline(add_sc_r.right(), add_sc_r.y_range(), Stroke::new(1.0, BLACK));
        if add_sc_resp.clicked() {
            project.add_scene();
        }
    }

    // 2. Group Footer (`56px` height, `IdeaSpace.txt:407`)
    let footer_h = 56.0_f32.min((rect.height() - ARRANGER_HEADER_H - 32.0).max(40.0));
    let footer_rect = Rect::from_min_max(
        Pos2::new(rect.left(), rect.bottom() - footer_h),
        rect.max,
    );
    painter.rect_filled(footer_rect, 0.0, SURFACE_00);
    painter.hline(rect.x_range(), footer_rect.top(), Stroke::new(1.0, BLACK));

    // 3. Pattern Matrix Area (`IdeaSpace.txt:166-275`)
    let matrix_rect = Rect::from_min_max(
        Pos2::new(rect.left(), hdr_rect.bottom() + 1.0),
        Pos2::new(rect.right(), footer_rect.top()),
    );
    let matrix_painter = ui.painter_at(matrix_rect);
    matrix_painter.rect_filled(matrix_rect, 0.0, SURFACE_00);

    let row_h = 24.0;
    let num_rows = ((matrix_rect.height() / row_h).ceil() as usize).max(4);
    let group_count = project.data.groups.len();
    let active_scene_idx = project
        .data
        .active_scene_idx
        .min(project.data.scenes.len().saturating_sub(1));

    let mut dup_pat: Option<(usize, usize)> = None;
    let mut del_pat: Option<(usize, usize)> = None;
    let mut unassign_pat: Option<usize> = None;
    let mut set_group_color: Option<(usize, usize)> = None;
    let mut del_group_idx: Option<usize> = None;

    for g_idx in 0..group_count {
        let x0 = matrix_rect.left() + g_idx as f32 * col_w;
        if x0 >= rect.right() {
            break;
        }
        let (g_col_idx, g_id, g_name, g_muted, g_solo, active_pat_idx, pat_names) = {
            let g = &project.data.groups[g_idx];
            (
                g.color_idx,
                g.id_label.clone(),
                g.name.clone(),
                g.mute,
                g.solo,
                g.active_pattern_idx,
                g.patterns.iter().map(|p| p.name.clone()).collect::<Vec<_>>(),
            )
        };
        let g_col = palette_color(g_col_idx);
        let g_dim = palette_dim_fill(g_col_idx);
        let g_mute_col = palette_muted(g_col_idx);
        let is_g_focus = project.data.active_group_idx == g_idx;
        let scene_assigned_pat = project
            .data
            .scenes
            .get(active_scene_idx)
            .and_then(|sc| sc.group_patterns.get(g_idx))
            .copied()
            .flatten();

        // Column background & subtle column highlight when focused (`IdeaSpace.txt:205`)
        let col_bg_r = Rect::from_min_size(
            matrix_rect.min + Vec2::new(g_idx as f32 * col_w, 0.0),
            Vec2::new(col_w, matrix_rect.height()),
        );
        matrix_painter.rect_filled(col_bg_r, 0.0, SURFACE_05);
        if is_g_focus {
            matrix_painter.rect_filled(
                col_bg_r,
                0.0,
                Color32::from_rgba_unmultiplied(255, 255, 255, 16),
            );
        }

        // Stacked 24px pattern cells filling the full column height
        let pat_count = pat_names.len();
        for p_idx in 0..num_rows {
            let y0 = matrix_rect.top() + p_idx as f32 * row_h;
            let raw_cell_r = Rect::from_min_size(Pos2::new(x0, y0), Vec2::new(col_w - 1.0, row_h));
            let hit_r = raw_cell_r.intersect(matrix_rect);
            if hit_r.height() < 4.0 {
                continue;
            }

            if p_idx < pat_count {
                if rename.target == Some(RenameTarget::Pattern(g_idx, p_idx)) {
                    if let Some(new_name) =
                        render_inline_rename_box(ui, raw_cell_r, &mut rename, "rename_pat")
                    {
                        project.apply_tx("Rename Pattern", |d| {
                            if let Some(pat) =
                                d.groups.get_mut(g_idx).and_then(|g| g.patterns.get_mut(p_idx))
                            {
                                pat.name = new_name;
                            }
                        });
                    }
                    continue;
                }

                let resp = ui.interact(
                    hit_r,
                    ui.make_persistent_id(("ideas_cell", g_idx, p_idx)),
                    Sense::click(),
                );
                let is_assigned = scene_assigned_pat == Some(p_idx);
                let is_active = active_pat_idx == p_idx;
                let is_lit = (is_g_focus && is_active) || is_assigned;

                let (fill_col, txt_col, top_hi) = if g_muted {
                    if is_lit {
                        (g_mute_col, CONTENT_DARK, 45u8)
                    } else {
                        (SURFACE_04, CONTENT_MED, 24u8)
                    }
                } else if is_lit {
                    (g_col, CONTENT_DARK, 95u8)
                } else {
                    (g_dim, CONTENT_HIGH, 32u8)
                };

                let pill_r = raw_cell_r.shrink2(Vec2::new(1.0, 1.0));
                matrix_painter.rect_filled(pill_r, 1.5, fill_col);
                if resp.hovered() {
                    matrix_painter.rect_filled(pill_r, 1.5, STATE_HOVERED);
                }
                // Crisp 1px top inner highlight + dark outer seam
                matrix_painter.hline(
                    (pill_r.left() + 1.0)..=(pill_r.right() - 1.0),
                    pill_r.top() + 0.5,
                    Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, top_hi)),
                );
                matrix_painter.rect_stroke(
                    pill_r,
                    1.5,
                    Stroke::new(1.0, Color32::from_rgba_unmultiplied(0, 0, 0, 120)),
                    StrokeKind::Inside,
                );
                matrix_painter.text(
                    Pos2::new(pill_r.left() + 7.0, pill_r.center().y),
                    egui::Align2::LEFT_CENTER,
                    &pat_names[p_idx],
                    FontId::proportional(11.5),
                    txt_col,
                );

                if resp.clicked() {
                    project.apply_tx("Select & Assign Pattern", |d| {
                        d.active_group_idx = g_idx;
                        d.groups[g_idx].active_pattern_idx = p_idx;
                        if let Some(sc) = d.scenes.get_mut(active_scene_idx) {
                            if sc.group_patterns.len() <= g_idx {
                                sc.group_patterns.resize(d.groups.len(), None);
                            }
                            sc.group_patterns[g_idx] = Some(p_idx);
                        }
                    });
                }
                if resp.double_clicked() {
                    rename.target = Some(RenameTarget::Pattern(g_idx, p_idx));
                    rename.text = pat_names[p_idx].clone();
                    rename.focus_requested = true;
                }
                resp.context_menu(|ui| {
                    if ui.button("Rename Pattern").clicked() {
                        rename.target = Some(RenameTarget::Pattern(g_idx, p_idx));
                        rename.text = pat_names[p_idx].clone();
                        rename.focus_requested = true;
                        ui.close();
                    }
                    if ui.button("Duplicate Pattern").clicked() {
                        dup_pat = Some((g_idx, p_idx));
                        ui.close();
                    }
                    if is_assigned && ui.button("Remove from Active Scene").clicked() {
                        unassign_pat = Some(g_idx);
                        ui.close();
                    }
                    if pat_count > 1 {
                        ui.separator();
                        if ui.button("Delete Pattern").clicked() {
                            del_pat = Some((g_idx, p_idx));
                            ui.close();
                        }
                    }
                });
            } else {
                // Empty cell (`IS_BTN_PatternCellEmpty`: `#212121` border / `#191919` inset fill)
                let resp = ui.interact(
                    hit_r,
                    ui.make_persistent_id(("ideas_empty_cell", g_idx, p_idx)),
                    Sense::click(),
                );
                let frame_r = raw_cell_r;
                let inset_r = frame_r.shrink2(Vec2::new(1.5, 1.0));
                let inset_fill = if resp.hovered() {
                    Color32::from_rgb(0x23, 0x23, 0x23)
                } else if is_g_focus {
                    Color32::from_rgb(0x1D, 0x1D, 0x1D)
                } else {
                    Color32::from_rgb(0x19, 0x19, 0x19)
                };
                matrix_painter.rect_filled(inset_r, 1.0, inset_fill);
                matrix_painter.rect_stroke(
                    inset_r,
                    1.0,
                    Stroke::new(1.0, SURFACE_05),
                    StrokeKind::Outside,
                );
                if resp.hovered() {
                    paint_icon(
                        &matrix_painter,
                        inset_r.center(),
                        8.0,
                        IconKind::Plus,
                        CONTENT_LOW,
                    );
                }
                if resp.clicked() {
                    project.apply_tx("Create Pattern", |d| {
                        let new_i = d.groups[g_idx].patterns.len();
                        d.groups[g_idx]
                            .patterns
                            .push(Pattern::empty(format!("Pattern {}", new_i + 1)));
                        d.groups[g_idx].active_pattern_idx = new_i;
                        d.active_group_idx = g_idx;
                        if let Some(sc) = d.scenes.get_mut(active_scene_idx) {
                            if sc.group_patterns.len() <= g_idx {
                                sc.group_patterns.resize(d.groups.len(), None);
                            }
                            sc.group_patterns[g_idx] = Some(new_i);
                        }
                    });
                }
            }
        }

        // Vertical 1px BLACK column divider
        matrix_painter.vline(x0 + col_w - 0.5, matrix_rect.y_range(), Stroke::new(1.0, BLACK));

        // 4. Group Footer Card (`56px`, `IdeaSpace.txt:415-706`)
        let f_cell = Rect::from_min_size(
            Pos2::new(x0, footer_rect.top() + 1.0),
            Vec2::new(col_w - 1.0, footer_h - 1.0),
        );
        let badge_r = Rect::from_min_size(
            Pos2::new(f_cell.left() + 6.0, f_cell.top() + 5.0),
            Vec2::new(26.0, 18.0),
        );
        let badge_resp = ui
            .interact(
                badge_r,
                ui.make_persistent_id(("ideas_grp_mute", g_idx)),
                Sense::click(),
            )
            .on_hover_text(if g_muted { "Unmute Group" } else { "Mute Group" });
        let f_resp = ui.interact(
            f_cell,
            ui.make_persistent_id(("ideas_grp_ftr", g_idx)),
            Sense::click(),
        );

        let card_fill = if is_g_focus {
            if g_muted {
                g_mute_col
            } else {
                g_col
            }
        } else {
            SURFACE_05
        };
        painter.rect_filled(f_cell, 0.0, card_fill);
        if !is_g_focus {
            // Subtle dim tinted top accent strip on unselected group cards
            painter.rect_filled(
                Rect::from_min_size(f_cell.min, Vec2::new(f_cell.width(), 2.0)),
                0.0,
                if g_muted { SURFACE_03 } else { g_dim },
            );
            if f_resp.hovered() {
                painter.rect_filled(f_cell, 0.0, STATE_HOVERED);
            }
        }
        painter.vline(x0 + col_w - 0.5, footer_rect.y_range(), Stroke::new(1.0, BLACK));

        // Group ID badge (`A1..H1` mute toggle)
        if badge_resp.hovered() {
            painter.rect_filled(
                badge_r,
                2.0,
                if is_g_focus {
                    Color32::from_rgba_unmultiplied(0, 0, 0, 45)
                } else {
                    g_col
                },
            );
        }
        let id_col = if badge_resp.hovered() && !is_g_focus {
            SURFACE_00
        } else if is_g_focus {
            if g_muted {
                SURFACE_00
            } else {
                CONTENT_DARK
            }
        } else if g_muted {
            g_mute_col
        } else {
            g_col
        };
        painter.text(
            Pos2::new(badge_r.left() + 2.0, badge_r.center().y),
            egui::Align2::LEFT_CENTER,
            &g_id,
            FontId::proportional(14.5),
            id_col,
        );

        // Group Name (or inline rename)
        let name_r = Rect::from_min_size(
            Pos2::new(f_cell.left() + 5.0, f_cell.top() + 23.0),
            Vec2::new(f_cell.width() - 10.0, 20.0),
        );
        if rename.target == Some(RenameTarget::Group(g_idx)) {
            if let Some(new_name) =
                render_inline_rename_box(ui, name_r, &mut rename, "rename_group")
            {
                project.apply_tx("Rename Group", |d| {
                    if let Some(g) = d.groups.get_mut(g_idx) {
                        g.name = new_name;
                    }
                });
            }
        } else {
            let name_col = if is_g_focus {
                if g_muted {
                    SURFACE_00
                } else {
                    CONTENT_DARK
                }
            } else if g_muted {
                CONTENT_LOW
            } else {
                CONTENT_HIGH
            };
            painter.text(
                Pos2::new(f_cell.left() + 7.0, f_cell.bottom() - 14.0),
                egui::Align2::LEFT_BOTTOM,
                &g_name,
                FontId::proportional(11.5),
                name_col,
            );
        }

        // 4px Group progress/pattern 8-segment indicator (`m_progress`, `IdeaSpace.txt:631`)
        let seg_count = 8usize;
        let seg_gap = 2.0;
        let bar_w = (f_cell.width() - 12.0).max(40.0);
        let seg_w = (bar_w - (seg_count as f32 - 1.0) * seg_gap) / seg_count as f32;
        let bar_y = f_cell.bottom() - 7.0;
        for seg_i in 0..seg_count {
            let sx = f_cell.left() + 6.0 + seg_i as f32 * (seg_w + seg_gap);
            let sr = Rect::from_min_size(Pos2::new(sx, bar_y), Vec2::new(seg_w, 3.0));
            let seg_filled = pat_count > 0 && seg_i == (active_pat_idx % seg_count);
            let seg_available = seg_i < pat_count;
            let seg_col = if is_g_focus {
                if seg_filled {
                    if g_muted {
                        SURFACE_00
                    } else {
                        CONTENT_DARK
                    }
                } else if seg_available {
                    Color32::from_rgba_unmultiplied(20, 20, 20, 145)
                } else {
                    Color32::from_rgba_unmultiplied(20, 20, 20, 72)
                }
            } else if seg_filled {
                if g_muted {
                    g_mute_col
                } else {
                    g_col
                }
            } else if seg_available {
                SURFACE_03
            } else {
                SURFACE_01
            };
            painter.rect_filled(sr, 0.5, seg_col);
        }

        if badge_resp.clicked() {
            project.apply_tx("Toggle Group Mute", |d| {
                if let Some(g) = d.groups.get_mut(g_idx) {
                    g.mute = !g.mute;
                }
            });
        } else if f_resp.clicked() {
            project.apply_tx("Select Group", |d| d.active_group_idx = g_idx);
        }
        if f_resp.double_clicked() {
            rename.target = Some(RenameTarget::Group(g_idx));
            rename.text = g_name.clone();
            rename.focus_requested = true;
        }
        f_resp.context_menu(|ui| {
            if ui.button("Rename Group").clicked() {
                rename.target = Some(RenameTarget::Group(g_idx));
                rename.text = g_name.clone();
                rename.focus_requested = true;
                ui.close();
            }
            if ui
                .button(if g_muted { "Unmute Group" } else { "Mute Group" })
                .clicked()
            {
                project.apply_tx("Toggle Group Mute", |d| d.groups[g_idx].mute = !g_muted);
                ui.close();
            }
            if ui
                .button(if g_solo { "Unsolo Group" } else { "Solo Group" })
                .clicked()
            {
                project.apply_tx("Toggle Group Solo", |d| d.groups[g_idx].solo = !g_solo);
                ui.close();
            }
            ui.separator();
            if let Some(c_idx) = render_color_palette_menu(ui, g_col_idx) {
                set_group_color = Some((g_idx, c_idx));
                ui.close();
            }
            if group_count > 1 {
                ui.separator();
                if ui.button("Delete Group").clicked() {
                    del_group_idx = Some(g_idx);
                    ui.close();
                }
            }
        });
    }

    if let Some((gi, pi)) = dup_pat {
        project.apply_tx("Duplicate Pattern", |d| {
            if let Some(g) = d.groups.get_mut(gi) {
                if let Some(src) = g.patterns.get(pi).cloned() {
                    let mut dup = src;
                    dup.name = format!("{} Copy", dup.name);
                    let new_i = g.patterns.len();
                    g.patterns.push(dup);
                    g.active_pattern_idx = new_i;
                }
            }
        });
    }
    if let Some(gi) = unassign_pat {
        project.apply_tx("Unassign Scene Pattern", |d| {
            if let Some(sc) = d.scenes.get_mut(active_scene_idx) {
                if let Some(slot) = sc.group_patterns.get_mut(gi) {
                    *slot = None;
                }
            }
        });
    }
    if let Some((gi, pi)) = del_pat {
        project.apply_tx("Delete Pattern", |d| {
            if let Some(g) = d.groups.get_mut(gi) {
                if g.patterns.len() > 1 && pi < g.patterns.len() {
                    g.patterns.remove(pi);
                    g.active_pattern_idx = g.active_pattern_idx.min(g.patterns.len() - 1);
                    for sc in &mut d.scenes {
                        if let Some(slot) = sc.group_patterns.get_mut(gi) {
                            match *slot {
                                Some(idx) if idx == pi => *slot = None,
                                Some(idx) if idx > pi => *slot = Some(idx - 1),
                                _ => {}
                            }
                        }
                    }
                }
            }
        });
    }
    if let Some((gi, ci)) = set_group_color {
        project.set_color(ColorTarget::Group(gi), ci);
    }
    if let Some(gi) = del_group_idx {
        if project.data.groups.len() > 1 {
            project.apply_tx("Delete Group", |d| {
                d.groups.remove(gi);
                for sc in &mut d.scenes {
                    if gi < sc.group_patterns.len() {
                        sc.group_patterns.remove(gi);
                    }
                }
                d.active_group_idx = d.active_group_idx.min(d.groups.len().saturating_sub(1));
            });
        }
    }

    // 27px '+' add Group button in footer (`IdeaSpace.txt:716`)
    let add_g_x = footer_rect.left() + group_count as f32 * col_w;
    if group_count < MAX_GROUPS && add_g_x < footer_rect.right() - 18.0 {
        let add_g_r = Rect::from_min_size(
            Pos2::new(add_g_x, footer_rect.top() + 1.0),
            Vec2::new(27.0, footer_h - 1.0),
        );
        let add_g_resp =
            paint_plus_button(ui, &painter, add_g_r, "ideas_add_grp", SURFACE_05);
        painter.vline(add_g_r.right(), footer_rect.y_range(), Stroke::new(1.0, BLACK));
        if add_g_resp.clicked() {
            project.add_group();
        }
    }

    // Subtle 17x19px bottom-right resize grip handle (`IS_BTN_Resizer.png`)
    let resizer_r = Rect::from_min_size(
        Pos2::new(rect.right() - 17.0, rect.bottom() - 19.0),
        Vec2::new(17.0, 19.0),
    );
    for i in 0..3 {
        let off = i as f32 * 3.5;
        let p0 = Pos2::new(resizer_r.right() - 4.0 - off, resizer_r.bottom() - 3.0);
        let p1 = Pos2::new(resizer_r.right() - 3.0, resizer_r.bottom() - 4.0 - off);
        painter.line_segment([p0, p1], Stroke::new(1.0, CONTENT_SUB));
    }

    store_rename_state(ui, rename);
}

// ---------------------------------------------------------------------------
// Song Arranger (`Arranger.txt` + `SongGroupPanelShared.txt`)
// ---------------------------------------------------------------------------

fn render_arranger_timeline(
    ui: &mut egui::Ui,
    project: &mut ForageProject,
    rect: Rect,
    playhead_step: f32,
) {
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, SURFACE_05);

    let mut rename = load_rename_state(ui);

    // Left 163px m_pColumnsManager (`SOUND_COL_WIDTH = 163.0`)
    let col_mgr_w = SOUND_COL_WIDTH.min((rect.width() * 0.35).max(110.0));
    let top_hdr_h = ARRANGER_HEADER_H + ARRANGER_TIMELINE_H; // 32 + 18 = 50px

    let mgr_hdr_r = Rect::from_min_size(rect.min, Vec2::new(col_mgr_w, top_hdr_h));
    painter.rect_filled(mgr_hdr_r, 0.0, SURFACE_05);
    painter.text(
        Pos2::new(mgr_hdr_r.left() + 10.0, mgr_hdr_r.top() + 16.0),
        egui::Align2::LEFT_CENTER,
        "Groups",
        FontId::proportional(14.0),
        CONTENT_HIGH,
    );
    painter.text(
        Pos2::new(mgr_hdr_r.left() + 10.0, mgr_hdr_r.bottom() - 9.0),
        egui::Align2::LEFT_CENTER,
        format!("{} Sections  •  {:.0} Bars", project.data.sections.len(), project.total_arranger_bars()),
        FontId::proportional(10.0),
        CONTENT_LOW,
    );

    let timeline_left = rect.left() + col_mgr_w + 1.0;
    let sc_hdr = Rect::from_min_size(
        Pos2::new(timeline_left, rect.top()),
        Vec2::new((rect.right() - timeline_left).max(1.0), ARRANGER_HEADER_H),
    );
    let ruler_r = Rect::from_min_size(
        Pos2::new(timeline_left, sc_hdr.bottom()),
        Vec2::new(sc_hdr.width(), ARRANGER_TIMELINE_H),
    );

    painter.rect_filled(sc_hdr, 0.0, SURFACE_05);
    painter.rect_filled(ruler_r, 0.0, SURFACE_05);
    painter.hline(sc_hdr.x_range(), sc_hdr.bottom(), Stroke::new(1.0, BLACK));
    painter.hline(rect.x_range(), ruler_r.bottom(), Stroke::new(1.0, BLACK));
    painter.vline(rect.left() + col_mgr_w, rect.y_range(), Stroke::new(1.0, BLACK));

    let px_per_bar = 68.0;
    let section_count = project.data.sections.len();

    // Compute section horizontal spans
    let mut section_spans: Vec<(usize, f32, f32)> = Vec::with_capacity(section_count);
    let mut accum_bars = 0.0_f32;
    for (idx, sec) in project.data.sections.iter().enumerate() {
        let len = sec.length_bars.max(0.5);
        section_spans.push((idx, accum_bars, accum_bars + len));
        accum_bars += len;
    }

    // 1. ArrangerHeader: SongSection blocks + '+' append Section button
    let mut dup_sec: Option<usize> = None;
    let mut resize_sec: Option<(usize, f32)> = None;
    let mut convert_sec: Option<usize> = None;
    let mut remove_sec: Option<usize> = None;
    let mut loop_sec: Option<usize> = None;
    let mut assign_scene_to_sec: Option<(usize, usize)> = None;

    let scene_names: Vec<(usize, String)> = project
        .data
        .scenes
        .iter()
        .enumerate()
        .map(|(i, s)| (i, s.name.clone()))
        .collect();

    for &(s_idx, start_b, end_b) in &section_spans {
        let sx = sc_hdr.left() + start_b * px_per_bar;
        let sw = ((end_b - start_b) * px_per_bar).max(24.0);
        if sx >= sc_hdr.right() {
            break;
        }
        let sr = Rect::from_min_size(Pos2::new(sx, sc_hdr.top()), Vec2::new(sw, ARRANGER_HEADER_H));
        let (sec_name, sec_scene_idx, sec_len) = {
            let sec = &project.data.sections[s_idx];
            (sec.name.clone(), sec.scene_idx, sec.length_bars)
        };
        let sc_color_idx = project
            .data
            .scenes
            .get(sec_scene_idx)
            .map(|s| s.color_idx)
            .unwrap_or(1);
        let col = palette_color(sc_color_idx);
        let focused = project.data.active_section_idx == s_idx;

        // Arranger.txt:157-167 clip-background-color rgb(50,50,50) vs focused rgb(70,70,70)
        painter.rect_filled(
            sr,
            0.0,
            if focused {
                Color32::from_rgb(70, 70, 70)
            } else {
                Color32::from_rgb(50, 50, 50)
            },
        );
        painter.rect_filled(
            Rect::from_min_size(sr.min, Vec2::new(sr.width(), 3.0)),
            0.0,
            col,
        );
        if focused {
            painter.rect_filled(
                Rect::from_min_size(Pos2::new(sr.left(), sr.bottom() - 3.0), Vec2::new(sr.width(), 3.0)),
                0.0,
                col,
            );
        }
        painter.vline(sr.right(), sr.y_range(), Stroke::new(1.0, BLACK));

        if rename.target == Some(RenameTarget::Section(s_idx)) {
            if let Some(new_name) =
                render_inline_rename_box(ui, sr, &mut rename, "rename_section")
            {
                project.apply_tx("Rename Section", |d| {
                    if let Some(sec) = d.sections.get_mut(s_idx) {
                        sec.name = new_name;
                    }
                });
            }
        } else {
            let s_resp = ui.interact(
                sr,
                ui.make_persistent_id(("arr_sec_hdr", s_idx)),
                Sense::click(),
            );
            if s_resp.hovered() && !focused {
                painter.rect_filled(sr, 0.0, STATE_HOVERED);
            }
            painter.text(
                Pos2::new(sr.left() + 7.0, sr.center().y),
                egui::Align2::LEFT_CENTER,
                &sec_name,
                FontId::proportional(11.5),
                col,
            );
            if s_resp.clicked() {
                project.apply_tx("Select Section", |d| {
                    d.active_section_idx = s_idx;
                    if let Some(sec) = d.sections.get(s_idx) {
                        if sec.scene_idx < d.scenes.len() {
                            d.active_scene_idx = sec.scene_idx;
                        }
                    }
                });
            }
            if s_resp.double_clicked() {
                rename.target = Some(RenameTarget::Section(s_idx));
                rename.text = sec_name.clone();
                rename.focus_requested = true;
            }
            s_resp.context_menu(|ui| {
                if ui.button("Rename Section").clicked() {
                    rename.target = Some(RenameTarget::Section(s_idx));
                    rename.text = sec_name.clone();
                    rename.focus_requested = true;
                    ui.close();
                }
                if ui.button("Duplicate Section").clicked() {
                    dup_sec = Some(s_idx);
                    ui.close();
                }
                ui.menu_button("Resize Section", |ui| {
                    for bars in [1.0f32, 2.0, 4.0, 8.0, 16.0] {
                        if ui
                            .selectable_label((sec_len - bars).abs() < 0.01, format!("{bars:.0} Bar(s)"))
                            .clicked()
                        {
                            resize_sec = Some((s_idx, bars));
                            ui.close();
                        }
                    }
                });
                ui.menu_button("Linked Scene", |ui| {
                    for (si, sname) in &scene_names {
                        if ui.selectable_label(*si == sec_scene_idx, sname).clicked() {
                            assign_scene_to_sec = Some((s_idx, *si));
                            ui.close();
                        }
                    }
                });
                if ui.button("Convert to Clips").clicked() {
                    convert_sec = Some(s_idx);
                    ui.close();
                }
                if ui.button("Loop This Section").clicked() {
                    loop_sec = Some(s_idx);
                    ui.close();
                }
                if section_count > 1 {
                    ui.separator();
                    if ui.button("Remove Section").clicked() {
                        remove_sec = Some(s_idx);
                        ui.close();
                    }
                }
            });
        }
    }

    if let Some(s_idx) = dup_sec {
        project.duplicate_section(s_idx);
    }
    if let Some((s_idx, bars)) = resize_sec {
        project.resize_section(s_idx, bars);
    }
    if let Some((s_idx, sc_i)) = assign_scene_to_sec {
        project.apply_tx("Assign Section Scene", |d| {
            if let Some(sec) = d.sections.get_mut(s_idx) {
                sec.scene_idx = sc_i;
            }
        });
    }
    if let Some(s_idx) = convert_sec {
        project.convert_section_to_clips(s_idx);
    }
    if let Some(s_idx) = loop_sec {
        project.loop_sections(s_idx, s_idx);
    }
    if let Some(s_idx) = remove_sec {
        project.remove_section(s_idx);
    }

    // '+' append Section button
    let add_sec_x = sc_hdr.left() + accum_bars * px_per_bar;
    if add_sec_x < sc_hdr.right() {
        let add_sec_r = Rect::from_min_size(
            Pos2::new(add_sec_x, sc_hdr.top()),
            Vec2::new(27.0, ARRANGER_HEADER_H),
        );
        let add_sec_resp =
            paint_plus_button(ui, &painter, add_sec_r, "arr_add_sec", SURFACE_05);
        painter.vline(add_sec_r.right(), sc_hdr.y_range(), Stroke::new(1.0, BLACK));
        if add_sec_resp.clicked() {
            project.add_section(project.data.active_scene_idx);
        }
        let mut append_scene_idx: Option<usize> = None;
        add_sec_resp.context_menu(|ui| {
            for (si, sname) in &scene_names {
                if ui.button(format!("Append {sname}")).clicked() {
                    append_scene_idx = Some(*si);
                    ui.close();
                }
            }
        });
        if let Some(si) = append_scene_idx {
            project.add_section(si);
        }
    }

    // 2. 18px SongTimeline bar/beat ruler with loop bracket & end drag handle (`ARR_HNDL_SceneEnd`)
    let (loop_start_b, loop_end_b) = if let Some((lo, hi)) = project.data.loop_range_sections {
        let sb = section_spans.get(lo).map(|s| s.1).unwrap_or(0.0);
        let eb = section_spans
            .get(hi)
            .map(|s| s.2)
            .unwrap_or_else(|| accum_bars.max(1.0));
        (sb, eb.max(sb + 1.0))
    } else {
        (0.0, accum_bars.max(2.0))
    };

    let lp_x0 = ruler_r.left() + loop_start_b * px_per_bar;
    let lp_x1 = (ruler_r.left() + loop_end_b * px_per_bar).min(ruler_r.right());
    if lp_x1 > lp_x0 {
        let lp_r = Rect::from_min_max(Pos2::new(lp_x0, ruler_r.top()), Pos2::new(lp_x1, ruler_r.bottom()));
        painter.rect_filled(
            lp_r,
            0.0,
            if project.data.loop_enabled {
                STATE_ACTIVE
            } else {
                STATE_HOVERED
            },
        );
        // Loop bracket end markers
        let bracket_col = if project.data.loop_enabled {
            CONTENT_HIGH
        } else {
            CONTENT_LOW
        };
        painter.vline(lp_x0, ruler_r.y_range(), Stroke::new(1.5, bracket_col));
        painter.vline(lp_x1, ruler_r.y_range(), Stroke::new(1.5, bracket_col));
    }

    // Bar & beat ticks
    let total_bars = ((ruler_r.width() / px_per_bar).ceil() as usize).max(4);
    for b in 0..total_bars {
        let bx = ruler_r.left() + b as f32 * px_per_bar;
        let in_loop = (b as f32) >= loop_start_b && (b as f32) < loop_end_b;
        let line_col = if in_loop && project.data.loop_enabled {
            STROKE_MED_LIGHT
        } else {
            STROKE_LOW_LIGHT
        };
        let num_col = if in_loop && project.data.loop_enabled {
            CONTENT_MED
        } else {
            CONTENT_SUB
        };
        painter.vline(bx, ruler_r.y_range(), Stroke::new(1.0, line_col));
        painter.text(
            Pos2::new(bx + 5.0, ruler_r.center().y),
            egui::Align2::LEFT_CENTER,
            format!("{}", b + 1),
            FontId::proportional(10.5),
            num_col,
        );
        for beat in 1..4 {
            let btx = bx + beat as f32 * (px_per_bar / 4.0);
            painter.vline(
                btx,
                (ruler_r.bottom() - 5.0)..=ruler_r.bottom(),
                Stroke::new(1.0, STROKE_LOW_LIGHT),
            );
        }
    }

    // End drag handle (`ARR_HNDL_SceneEnd`) on active section / loop end
    let active_sec_idx = project
        .data
        .active_section_idx
        .min(project.data.sections.len().saturating_sub(1));
    if let Some(&(_, _, end_b)) = section_spans.get(active_sec_idx) {
        let h_x = ruler_r.left() + end_b * px_per_bar;
        if h_x >= ruler_r.left() && h_x <= ruler_r.right() {
            let handle_r = Rect::from_center_size(
                Pos2::new(h_x, ruler_r.center().y),
                Vec2::new(12.0, ARRANGER_TIMELINE_H),
            );
            let h_resp = ui
                .interact(handle_r, ui.make_persistent_id("arr_sec_end_drag"), Sense::drag())
                .on_hover_text("Drag to resize active Section length");
            let tri = vec![
                Pos2::new(h_x - 4.0, ruler_r.top() + 3.0),
                Pos2::new(h_x + 4.0, ruler_r.center().y),
                Pos2::new(h_x - 4.0, ruler_r.bottom() - 3.0),
            ];
            painter.add(egui::Shape::convex_polygon(
                tri,
                if h_resp.hovered() || h_resp.dragged() {
                    Color32::WHITE
                } else {
                    CONTENT_MED
                },
                Stroke::NONE,
            ));
            if h_resp.dragged() {
                let delta_bars = h_resp.drag_delta().x / px_per_bar;
                if delta_bars.abs() > 0.01 {
                    let cur_len = project.data.sections[active_sec_idx].length_bars;
                    let next_len = (cur_len + delta_bars).clamp(1.0, 32.0);
                    project.data.sections[active_sec_idx].length_bars = next_len;
                    project.data.dirty = true;
                }
            }
            if h_resp.drag_stopped() {
                let rounded = project.data.sections[active_sec_idx]
                    .length_bars
                    .round()
                    .clamp(1.0, 32.0);
                project.resize_section(active_sec_idx, rounded);
            }
        }
    }

    // 3. Group Strips (`163px`) + Horizontal Clip/Pattern Lanes
    let body_top = ruler_r.bottom() + 1.0;
    let lane_clip_rect = Rect::from_min_max(
        Pos2::new(timeline_left, body_top),
        rect.max,
    );
    let lane_painter = ui.painter_at(lane_clip_rect);

    // Subtle vertical bar grid across lanes
    for b in 0..total_bars {
        let bx = ruler_r.left() + b as f32 * px_per_bar;
        lane_painter.vline(bx, lane_clip_rect.y_range(), Stroke::new(1.0, STROKE_SUB_LIGHT));
    }

    let mut toggle_mute_grp: Option<usize> = None;
    let mut toggle_solo_grp: Option<usize> = None;
    let mut group_row_bottom = body_top;

    let group_count = project.data.groups.len();
    for g_idx in 0..group_count {
        let y0 = body_top + g_idx as f32 * ARRANGER_TRACK_H;
        if y0 >= rect.bottom() {
            break;
        }
        group_row_bottom = y0 + ARRANGER_TRACK_H;
        let (g_id, g_name, g_col_idx, g_mute, g_solo) = {
            let g = &project.data.groups[g_idx];
            (g.id_label.clone(), g.name.clone(), g.color_idx, g.mute, g.solo)
        };
        let col = palette_color(g_col_idx);
        let mute_col = palette_muted(g_col_idx);
        let is_focus = project.data.active_group_idx == g_idx;

        // Left 163px Group strip (`SongGroupPanelShared.txt:144-270`)
        let row_r = Rect::from_min_size(Pos2::new(rect.left(), y0), Vec2::new(col_mgr_w, ARRANGER_TRACK_H));
        painter.rect_filled(
            row_r,
            0.0,
            if is_focus { SURFACE_ROW_SEL } else { SURFACE_05 },
        );

        // Mute badge (`28px`)
        let id_r = Rect::from_min_size(
            Pos2::new(row_r.left() + 4.0, row_r.top() + 2.0),
            Vec2::new(28.0, ARRANGER_TRACK_H - 4.0),
        );
        let id_resp = ui
            .interact(id_r, ui.make_persistent_id(("arr_grp_mute", g_idx)), Sense::click())
            .on_hover_text("Click to Mute/Unmute Group");
        if is_focus {
            painter.rect_filled(id_r, 1.5, if g_mute { mute_col } else { col });
        } else if id_resp.hovered() {
            painter.rect_filled(id_r, 1.5, STATE_HOVERED);
        }
        painter.text(
            id_r.center(),
            egui::Align2::CENTER_CENTER,
            &g_id,
            FontId::proportional(11.0),
            if is_focus {
                SURFACE_00
            } else if g_mute {
                CONTENT_SUB
            } else {
                CONTENT_MED
            },
        );

        // 4px colored `m_pBite` bar
        let bite_r = Rect::from_min_size(
            Pos2::new(id_r.right() + 3.0, row_r.top() + 2.0),
            Vec2::new(4.0, ARRANGER_TRACK_H - 4.0),
        );
        painter.rect_filled(bite_r, 0.5, if g_mute { mute_col } else { col });

        // Group name
        let row_resp = ui.interact(
            Rect::from_min_max(Pos2::new(bite_r.right() + 2.0, row_r.top()), row_r.max),
            ui.make_persistent_id(("arr_grp_sel", g_idx)),
            Sense::click(),
        );
        painter.text(
            Pos2::new(bite_r.right() + 8.0, row_r.center().y),
            egui::Align2::LEFT_CENTER,
            &g_name,
            FontId::proportional(11.5),
            if g_mute {
                CONTENT_SUB
            } else if is_focus {
                Color32::WHITE
            } else {
                CONTENT_MED
            },
        );
        painter.hline(row_r.x_range(), y0 + ARRANGER_TRACK_H, Stroke::new(1.0, BLACK));

        if id_resp.clicked() {
            toggle_mute_grp = Some(g_idx);
        } else if row_resp.clicked() {
            project.apply_tx("Select Group", |d| d.active_group_idx = g_idx);
        }
        row_resp.context_menu(|ui| {
            if ui
                .button(if g_mute { "Unmute Group" } else { "Mute Group" })
                .clicked()
            {
                toggle_mute_grp = Some(g_idx);
                ui.close();
            }
            if ui
                .button(if g_solo { "Unsolo Group" } else { "Solo Group" })
                .clicked()
            {
                toggle_solo_grp = Some(g_idx);
                ui.close();
            }
        });

        // Focused lane subtle highlight (`Arranger.txt:222`)
        let lane_row_r = Rect::from_min_size(
            Pos2::new(timeline_left, y0),
            Vec2::new(lane_clip_rect.width(), ARRANGER_TRACK_H),
        );
        if is_focus {
            lane_painter.rect_filled(
                lane_row_r,
                0.0,
                Color32::from_rgba_unmultiplied(255, 255, 255, 12),
            );
        }
        lane_painter.hline(lane_row_r.x_range(), y0 + ARRANGER_TRACK_H, Stroke::new(1.0, BORDER_SUB));

        // Clips across SongSections
        for &(s_idx, start_b, end_b) in &section_spans {
            let cx = ruler_r.left() + start_b * px_per_bar;
            let cw = ((end_b - start_b) * px_per_bar).max(16.0);
            if cx >= rect.right() {
                break;
            }
            let sec_scene_idx = project.data.sections[s_idx].scene_idx;
            let pat_opt = project
                .data
                .scenes
                .get(sec_scene_idx)
                .and_then(|sc| sc.group_patterns.get(g_idx))
                .copied()
                .flatten();

            let clip_r = Rect::from_min_size(
                Pos2::new(cx + 1.0, y0 + 2.0),
                Vec2::new((cw - 2.0).max(12.0), ARRANGER_TRACK_H - 4.0),
            );
            if let Some(p_idx) = pat_opt {
                if let Some(pat_name) = project
                    .data
                    .groups
                    .get(g_idx)
                    .and_then(|g| g.patterns.get(p_idx))
                    .map(|p| p.name.clone())
                {
                    let clip_col = if g_mute { mute_col } else { col };
                    lane_painter.rect_filled(clip_r, 2.0, clip_col);
                    lane_painter.hline(
                        (clip_r.left() + 1.0)..=(clip_r.right() - 1.0),
                        clip_r.top() + 0.5,
                        Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 80)),
                    );
                    lane_painter.text(
                        Pos2::new(clip_r.left() + 6.0, clip_r.center().y),
                        egui::Align2::LEFT_CENTER,
                        &pat_name,
                        FontId::proportional(11.0),
                        CONTENT_DARK,
                    );
                    let clip_resp = ui.interact(
                        clip_r.intersect(lane_clip_rect),
                        ui.make_persistent_id(("arr_clip", g_idx, s_idx)),
                        Sense::click(),
                    );
                    if clip_resp.clicked() {
                        project.apply_tx("Focus Clip", |d| {
                            d.active_group_idx = g_idx;
                            d.active_section_idx = s_idx;
                            if sec_scene_idx < d.scenes.len() {
                                d.active_scene_idx = sec_scene_idx;
                            }
                            d.groups[g_idx].active_pattern_idx = p_idx;
                        });
                    }
                }
            } else {
                let empty_resp = ui.interact(
                    clip_r.intersect(lane_clip_rect),
                    ui.make_persistent_id(("arr_empty_lane", g_idx, s_idx)),
                    Sense::click(),
                );
                if empty_resp.hovered() {
                    lane_painter.rect_filled(clip_r, 2.0, STATE_HOVERED);
                }
                if empty_resp.double_clicked() {
                    project.apply_tx("Create Clip in Section", |d| {
                        let new_i = d.groups[g_idx].patterns.len();
                        d.groups[g_idx]
                            .patterns
                            .push(Pattern::empty(format!("Pattern {}", new_i + 1)));
                        d.groups[g_idx].active_pattern_idx = new_i;
                        d.active_group_idx = g_idx;
                        if let Some(sc) = d.scenes.get_mut(sec_scene_idx) {
                            if sc.group_patterns.len() <= g_idx {
                                sc.group_patterns.resize(d.groups.len(), None);
                            }
                            sc.group_patterns[g_idx] = Some(new_i);
                        }
                    });
                }
            }
        }
    }

    if let Some(gi) = toggle_mute_grp {
        project.apply_tx("Toggle Group Mute", |d| d.groups[gi].mute = !d.groups[gi].mute);
    }
    if let Some(gi) = toggle_solo_grp {
        project.apply_tx("Toggle Group Solo", |d| d.groups[gi].solo = !d.groups[gi].solo);
    }

    // '+' add Group row in left 163px manager
    if group_count < MAX_GROUPS && group_row_bottom + ARRANGER_TRACK_H <= rect.bottom() {
        let add_grp_r = Rect::from_min_size(
            Pos2::new(rect.left(), group_row_bottom),
            Vec2::new(col_mgr_w, ARRANGER_TRACK_H),
        );
        let add_grp_resp =
            paint_plus_button(ui, &painter, add_grp_r, "arr_add_grp", SURFACE_05);
        painter.hline(add_grp_r.x_range(), add_grp_r.bottom(), Stroke::new(1.0, BLACK));
        if add_grp_resp.clicked() {
            project.add_group();
        }
    }

    // 4. 1px white Playhead (`Arranger.txt:36`)
    let bar_pos = playhead_step / (project.data.sig_num.max(1) as f32 * 4.0);
    let ph_x = ruler_r.left() + bar_pos * px_per_bar;
    if ph_x >= ruler_r.left() && ph_x <= rect.right() {
        painter.vline(ph_x, ruler_r.top()..=rect.bottom(), Stroke::new(1.0, Color32::WHITE));
    }

    store_rename_state(ui, rename);
}

// ---------------------------------------------------------------------------
// Middle Parameter Area (`ParameterArea.txt`, `140px` normal / `192px` max,
// degrades gracefully if caller passes `82px`)
// ---------------------------------------------------------------------------

pub fn render_slot_strip(
    ui: &mut egui::Ui,
    project: &mut ForageProject,
    rect: Rect,
) -> ArrangerAction {
    let mut action = ArrangerAction::None;
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, BLACK);

    let compact = rect.height() < 115.0;
    let expanded = rect.height() >= 175.0;

    // 1. Left 32px rail (`SURFACE_05 = #212121`, LeftPanel.txt:74-119)
    let rail_w = 32.0;
    let rail_r = Rect::from_min_size(rect.min, Vec2::new(rail_w, rect.height()));
    painter.rect_filled(rail_r, 0.0, SURFACE_05);
    painter.vline(rail_r.right(), rect.y_range(), Stroke::new(1.0, BLACK));

    let ch_r = Rect::from_center_size(
        Pos2::new(rail_r.center().x, rail_r.top() + if compact { 14.0 } else { 18.0 }),
        Vec2::splat(22.0),
    );
    let pl_r = Rect::from_center_size(
        Pos2::new(rail_r.center().x, rail_r.top() + if compact { 38.0 } else { 44.0 }),
        Vec2::splat(22.0),
    );
    let exp_r = Rect::from_center_size(
        Pos2::new(rail_r.center().x, rail_r.bottom() - 12.0),
        Vec2::splat(20.0),
    );

    let ch_resp = ui
        .interact(ch_r, ui.make_persistent_id("pa_mode_channel"), Sense::click())
        .on_hover_text("Channel Mode (Input / Output / Groove / Macro)");
    let pl_resp = ui
        .interact(pl_r, ui.make_persistent_id("pa_mode_plugin"), Sense::click())
        .on_hover_text("Plug-in Mode (Device Parameters)");
    let exp_resp = ui
        .interact(exp_r, ui.make_persistent_id("pa_expand_toggle"), Sense::click())
        .on_hover_text("Expand / Collapse Parameter Area");

    if ch_resp.clicked() {
        project.data.chain_area_mode = ChainAreaMode::Channel;
    }
    if pl_resp.clicked() {
        project.data.chain_area_mode = ChainAreaMode::Plugin;
    }
    if exp_resp.clicked() {
        project.data.param_area_expanded = !project.data.param_area_expanded;
    }

    let is_channel = project.data.chain_area_mode == ChainAreaMode::Channel;
    if is_channel || ch_resp.hovered() {
        painter.rect_filled(ch_r, 2.0, if is_channel { STATE_ACTIVE } else { STATE_HOVERED });
    }
    if !is_channel || pl_resp.hovered() {
        painter.rect_filled(pl_r, 2.0, if !is_channel { STATE_ACTIVE } else { STATE_HOVERED });
    }
    if exp_resp.hovered() {
        painter.rect_filled(exp_r, 2.0, STATE_HOVERED);
    }

    paint_icon(
        &painter,
        ch_r.center(),
        14.0,
        IconKind::ChannelTile,
        if is_channel { CONTENT_HIGH } else { CONTENT_SUB },
    );
    paint_icon(
        &painter,
        pl_r.center(),
        14.0,
        IconKind::PlugInPlug,
        if !is_channel { CONTENT_HIGH } else { CONTENT_SUB },
    );
    paint_icon(
        &painter,
        exp_r.center(),
        10.0,
        if project.data.param_area_expanded {
            IconKind::ChevronUp
        } else {
            IconKind::ChevronDown
        },
        if exp_resp.hovered() { CONTENT_HIGH } else { CONTENT_LOW },
    );

    // 2. Left 163px `ColumnsManager` (`SURFACE_05 = #212121`, ParameterArea.txt:47)
    let col_mgr_w = SOUND_COL_WIDTH.min((rect.width() * 0.35).max(120.0));
    let slot_col = Rect::from_min_size(
        Pos2::new(rail_r.right() + 1.0, rect.top()),
        Vec2::new(col_mgr_w, rect.height()),
    );
    painter.rect_filled(slot_col, 0.0, SURFACE_05);
    painter.vline(slot_col.right(), rect.y_range(), Stroke::new(1.0, BLACK));

    // 19px Tab bar (`MASTER | GROUP | SOUND`)
    let tab_h = if compact { 16.0 } else { 19.0 };
    let tab_r = Rect::from_min_size(slot_col.min, Vec2::new(slot_col.width(), tab_h));
    painter.hline(tab_r.x_range(), tab_r.bottom(), Stroke::new(1.0, BORDER_SUB));

    let mut tx = tab_r.left() + 8.0;
    for (scope, lbl) in [
        (SlotScope::Master, "MASTER"),
        (SlotScope::Group, "GROUP"),
        (SlotScope::Sound, "SOUND"),
    ] {
        let w = lbl.len() as f32 * 6.4 + 6.0;
        let tr = Rect::from_min_size(Pos2::new(tx, tab_r.top()), Vec2::new(w, tab_h));
        let active = project.data.slot_scope == scope;
        let tresp = ui.interact(tr, ui.make_persistent_id(("slot_scope", lbl)), Sense::click());
        if tresp.clicked() {
            project.data.slot_scope = scope;
            project.data.active_param_page = 0;
            let len = project.active_slots().len();
            project.data.active_slot_idx = project.data.active_slot_idx.min(len.saturating_sub(1));
        }
        painter.text(
            tr.center(),
            egui::Align2::CENTER_CENTER,
            lbl,
            FontId::proportional(10.5),
            if active {
                CONTENT_HIGH
            } else if tresp.hovered() {
                CONTENT_MED
            } else {
                CONTENT_LOW
            },
        );
        tx += w + 6.0;
    }

    // 24px Title bar (`Sound 5` / `Group A1` / `Master` + `QuickBrowse`)
    let title_h = if compact { 20.0 } else { 24.0 };
    let title_r = Rect::from_min_size(
        Pos2::new(slot_col.left(), tab_r.bottom() + 1.0),
        Vec2::new(slot_col.width(), title_h),
    );
    let g_col = palette_color(project.active_group().color_idx);
    let scope_accent = if project.data.slot_scope == SlotScope::Master {
        KNOB_ORANGE
    } else {
        g_col
    };
    let entity_name = match project.data.slot_scope {
        SlotScope::Master => "Master".to_string(),
        SlotScope::Group => project.active_group().name.clone(),
        SlotScope::Sound => project.active_sound().name.clone(),
    };
    painter.text(
        Pos2::new(title_r.left() + 8.0, title_r.center().y),
        egui::Align2::LEFT_CENTER,
        entity_name,
        FontId::proportional(if compact { 12.5 } else { 14.0 }),
        CONTENT_HIGH,
    );

    let qb_col_r = Rect::from_center_size(
        Pos2::new(title_r.right() - 14.0, title_r.center().y),
        Vec2::splat(18.0),
    );
    let qb_col_resp = ui
        .interact(qb_col_r, ui.make_persistent_id("pa_col_quickbrowse"), Sense::click())
        .on_hover_text("Add / Browse Plug-in");
    paint_icon(
        &painter,
        qb_col_r.center(),
        12.0,
        IconKind::QuickBrowse,
        if qb_col_resp.hovered() {
            CONTENT_HIGH
        } else {
            scope_accent
        },
    );
    let mut quick_insert: Option<SlotPlugin> = None;
    let active_sound_voice = project.active_sound().voice_kind;
    let active_sound_sample = project.active_sound().sample_path.clone();
    qb_col_resp.context_menu(|ui| {
        render_plugin_catalog_menu(ui, active_sound_voice, active_sound_sample.clone(), &mut quick_insert);
    });
    if qb_col_resp.clicked() {
        egui::Popup::open_id(ui.ctx(), qb_col_resp.id);
    }
    if let Some(plugin) = quick_insert {
        project.insert_fx_slot(plugin);
        project.data.active_param_page = 0;
    }

    // Slot Stack / Channel Page Tiles below title_r
    let stack_r = Rect::from_min_max(
        Pos2::new(slot_col.left(), title_r.bottom()),
        slot_col.max,
    );

    if is_channel {
        render_channel_tile_grid(ui, project, stack_r, compact);
    } else {
        action = render_slot_stack(ui, project, stack_r, scope_accent, compact);
    }

    // 3. Right ParameterEditor (`SURFACE_05 = #212121`, separated by `1px` `BLACK`)
    let editor_rect = Rect::from_min_max(Pos2::new(slot_col.right() + 1.0, rect.top()), rect.max);
    painter.rect_filled(editor_rect, 0.0, SURFACE_05);

    if editor_rect.width() > 40.0 {
        if is_channel {
            render_channel_parameter_editor(ui, project, editor_rect, scope_accent, compact, expanded);
        } else {
            render_plugin_parameter_editor(ui, project, editor_rect, scope_accent, compact, expanded);
        }
    }

    action
}

fn render_plugin_catalog_menu(
    ui: &mut egui::Ui,
    voice: combine_synth::groovebox::PadVoiceKind,
    sample_path: Option<std::path::PathBuf>,
    out: &mut Option<SlotPlugin>,
) {
    ui.menu_button("Generators", |ui| {
        for entry in SlotPlugin::catalog_generators() {
            if ui.button(entry.label).clicked() {
                let plugin = if entry.key == "sampler" {
                    SlotPlugin::default_sampler(voice, sample_path.clone())
                } else {
                    SlotPlugin::default_for_key(entry.key)
                        .unwrap_or_else(|| SlotPlugin::default_sampler(voice, sample_path.clone()))
                };
                *out = Some(plugin);
                ui.close();
            }
        }
    });
    ui.menu_button("FX", |ui| {
        for entry in SlotPlugin::catalog_fx() {
            if ui.button(entry.label).clicked() {
                if let Some(plugin) = SlotPlugin::default_for_key(entry.key) {
                    *out = Some(plugin);
                }
                ui.close();
            }
        }
    });
}

fn render_channel_tile_grid(
    ui: &mut egui::Ui,
    project: &mut ForageProject,
    rect: Rect,
    compact: bool,
) {
    let painter = ui.painter_at(rect);
    let pad_x = 8.0;
    let pad_y = if compact { 2.0 } else { 6.0 };
    let gap = 6.0;
    let tile_w = ((rect.width() - pad_x * 2.0 - gap) * 0.5).max(32.0);
    let tile_h = ((rect.height() - pad_y * 2.0 - gap) * 0.5).clamp(16.0, 34.0);

    let tiles = [
        (ChannelSubPage::Input, "Input", 0usize, 0usize),
        (ChannelSubPage::Output, "Output", 1usize, 0usize),
        (ChannelSubPage::Groove, "Groove", 0usize, 1usize),
        (ChannelSubPage::Macro, "Macro", 1usize, 1usize),
    ];

    for (page, label, col_i, row_i) in tiles {
        let tr = Rect::from_min_size(
            Pos2::new(
                rect.left() + pad_x + col_i as f32 * (tile_w + gap),
                rect.top() + pad_y + row_i as f32 * (tile_h + gap),
            ),
            Vec2::new(tile_w, tile_h),
        );
        if tr.bottom() > rect.bottom() {
            continue;
        }
        let selected = project.data.channel_sub_page == page;
        let resp = ui.interact(tr, ui.make_persistent_id(("pa_ch_tile", label)), Sense::click());
        painter.rect_filled(
            tr,
            2.0,
            if selected {
                SURFACE_03
            } else if resp.hovered() {
                SURFACE_02
            } else {
                SURFACE_01
            },
        );
        painter.rect_stroke(
            tr,
            2.0,
            Stroke::new(1.0, if selected { BORDER_MED } else { BORDER_LOW }),
            StrokeKind::Inside,
        );
        painter.text(
            tr.center(),
            egui::Align2::CENTER_CENTER,
            label,
            FontId::proportional(if compact { 10.0 } else { 11.5 }),
            if selected { CONTENT_HIGH } else { CONTENT_MED },
        );
        if resp.clicked() {
            project.data.channel_sub_page = page;
        }
    }
}

fn render_slot_stack(
    ui: &mut egui::Ui,
    project: &mut ForageProject,
    rect: Rect,
    accent: Color32,
    compact: bool,
) -> ArrangerAction {
    let mut action = ArrangerAction::None;
    let voice = project.active_sound().voice_kind;
    let sample_path = project.active_sound().sample_path.clone();

    let mut slots = project.active_slots().to_vec();
    let slot_count = slots.len();
    let mut active_idx = project.data.active_slot_idx.min(slot_count.saturating_sub(1));

    let mut dirty = false;
    let mut remove_idx: Option<usize> = None;
    let mut replace_slot: Option<(usize, SlotPlugin)> = None;
    let mut move_slot: Option<(usize, isize)> = None;
    let mut add_plugin: Option<SlotPlugin> = None;

    let scroll_rect = rect.shrink2(Vec2::new(6.0, if compact { 1.0 } else { 2.0 }));
    let mut child_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(scroll_rect)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    child_ui.style_mut().spacing.scroll.bar_width = 5.0;

    egui::ScrollArea::vertical()
        .id_salt("pa_slot_stack_scroll")
        .auto_shrink([false, false])
        .show(&mut child_ui, |ui| {
            ui.spacing_mut().item_spacing.y = 1.5;
            let row_w = ui.available_width().max(60.0);
            let row_h = if compact { 18.0 } else { 20.0 };

            for idx in 0..slot_count {
                let (row_r, _) = ui.allocate_exact_size(Vec2::new(row_w, row_h), Sense::hover());
                let p = ui.painter_at(row_r);
                let focused = idx == active_idx;
                let sl = &mut slots[idx];

                let row_resp = ui.interact(
                    Rect::from_min_max(row_r.min, Pos2::new(row_r.right() - 18.0, row_r.bottom())),
                    ui.make_persistent_id(("pa_slot_row", idx)),
                    Sense::click(),
                );
                let dot_r = Rect::from_center_size(
                    Pos2::new(row_r.left() + 10.0, row_r.center().y),
                    Vec2::splat(14.0),
                );
                let dot_resp = ui
                    .interact(dot_r, ui.make_persistent_id(("pa_slot_pwr", idx)), Sense::click())
                    .on_hover_text(if sl.enabled { "Bypass Slot" } else { "Enable Slot" });
                let ctx_r = Rect::from_min_size(
                    Pos2::new(row_r.right() - 18.0, row_r.top()),
                    Vec2::new(18.0, row_h),
                );
                let ctx_resp = ui
                    .interact(ctx_r, ui.make_persistent_id(("pa_slot_ctx", idx)), Sense::click())
                    .on_hover_text("Slot Menu");

                // Focused row background (`PA_BG_PluginListFocus`)
                if focused {
                    p.rect_filled(row_r, 2.0, SURFACE_02);
                    p.rect_stroke(row_r, 2.0, Stroke::new(1.0, BORDER_LOW), StrokeKind::Inside);
                } else if row_resp.hovered() {
                    p.rect_filled(row_r, 2.0, STATE_HOVERED);
                }

                // Active power indicator dot
                let dot_col = if !sl.enabled {
                    CONTENT_SUB
                } else if sl.plugin.is_generator() {
                    if focused { accent } else { CONTENT_HIGH }
                } else if focused {
                    ACTIVE_ORANGE
                } else {
                    accent
                };
                p.circle_filled(dot_r.center(), 3.2, dot_col);

                // Slot name
                let text_col = if !sl.enabled {
                    CONTENT_SUB
                } else if focused {
                    CONTENT_HIGH
                } else {
                    CONTENT_MED
                };
                p.text(
                    Pos2::new(row_r.left() + 20.0, row_r.center().y),
                    egui::Align2::LEFT_CENTER,
                    sl.plugin.short_name(),
                    FontId::proportional(11.5),
                    text_col,
                );

                // Context menu chevron 'v'
                paint_icon(
                    &p,
                    ctx_r.center(),
                    8.0,
                    IconKind::ChevronDown,
                    if ctx_resp.hovered() || focused {
                        CONTENT_HIGH
                    } else {
                        CONTENT_LOW
                    },
                );

                if dot_resp.clicked() {
                    sl.enabled = !sl.enabled;
                    dirty = true;
                } else if row_resp.clicked() {
                    active_idx = idx;
                    project.data.active_slot_idx = idx;
                    project.data.active_param_page = 0;
                }
                if row_resp.double_clicked() {
                    active_idx = idx;
                    project.data.active_slot_idx = idx;
                    action = ArrangerAction::OpenSlotInMixer(idx);
                }

                let mut menu_fn = |ui: &mut egui::Ui| {
                    if ui
                        .button(if sl.enabled { "Bypass" } else { "Enable" })
                        .clicked()
                    {
                        sl.enabled = !sl.enabled;
                        dirty = true;
                        ui.close();
                    }
                    if ui.button("Reset to Default").clicked() {
                        sl.plugin.reset_to_default();
                        sl.preset_name = "<noname>".into();
                        dirty = true;
                        ui.close();
                    }
                    if ui.button("Open in Mixer").clicked() {
                        action = ArrangerAction::OpenSlotInMixer(idx);
                        ui.close();
                    }
                    ui.separator();
                    let mut rep: Option<SlotPlugin> = None;
                    ui.menu_button("Replace with", |ui| {
                        render_plugin_catalog_menu(ui, voice, sample_path.clone(), &mut rep);
                    });
                    if let Some(new_p) = rep {
                        replace_slot = Some((idx, new_p));
                    }
                    if idx > 0 && ui.button("Move Up").clicked() {
                        move_slot = Some((idx, -1));
                        ui.close();
                    }
                    if idx + 1 < slot_count && ui.button("Move Down").clicked() {
                        move_slot = Some((idx, 1));
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Remove").clicked() {
                        remove_idx = Some(idx);
                        ui.close();
                    }
                };
                row_resp.context_menu(&mut menu_fn);
                ctx_resp.context_menu(&mut menu_fn);
                if ctx_resp.clicked() {
                    egui::Popup::open_id(ui.ctx(), ctx_resp.id);
                }
            }

            // '+' Add slot button at bottom (`ParameterArea.txt:413`)
            let add_h = if compact { 16.0 } else { 18.0 };
            let (add_r, add_resp) = ui.allocate_exact_size(Vec2::new(row_w, add_h), Sense::click());
            let ap = ui.painter_at(add_r);
            ap.rect_filled(add_r, 2.0, if add_resp.hovered() { SURFACE_02 } else { SURFACE_01 });
            ap.rect_stroke(add_r, 2.0, Stroke::new(1.0, BORDER_LOW), StrokeKind::Inside);
            paint_icon(
                &ap,
                add_r.center(),
                10.0,
                IconKind::Plus,
                if add_resp.hovered() { CONTENT_HIGH } else { CONTENT_MED },
            );
            add_resp.context_menu(|ui| {
                render_plugin_catalog_menu(ui, voice, sample_path.clone(), &mut add_plugin);
            });
            if add_resp.clicked() {
                egui::Popup::open_id(ui.ctx(), add_resp.id);
            }
        });

    if let Some((idx, new_p)) = replace_slot {
        slots[idx] = InsertSlot::new(new_p);
        *project.active_slots_mut() = slots;
        project.data.active_slot_idx = idx;
        project.data.active_param_page = 0;
        project.data.dirty = true;
    } else if let Some((idx, delta)) = move_slot {
        let target = (idx as isize + delta) as usize;
        if target < slots.len() {
            slots.swap(idx, target);
            *project.active_slots_mut() = slots;
            project.data.active_slot_idx = target;
            project.data.dirty = true;
        }
    } else if let Some(rm_i) = remove_idx {
        slots.remove(rm_i);
        *project.active_slots_mut() = slots;
        project.data.active_slot_idx = active_idx.min(project.active_slots().len().saturating_sub(1));
        project.data.active_param_page = 0;
        project.data.dirty = true;
    } else if dirty {
        *project.active_slots_mut() = slots;
        project.data.dirty = true;
    }

    if let Some(plugin) = add_plugin {
        project.insert_fx_slot(plugin);
        project.data.active_param_page = 0;
    }

    action
}

// ---------------------------------------------------------------------------
// Parameter Editor Top Bar + 8-Column Knob Grid (`Plugin` & `Channel` modes)
// ---------------------------------------------------------------------------

fn render_editor_top_bar(
    ui: &mut egui::Ui,
    project: &mut ForageProject,
    hdr_r: Rect,
    page_count: usize,
    preset_label: &str,
    accent: Color32,
    on_add_page: &mut bool,
    on_quick_browse: &mut Option<SlotPlugin>,
) {
    let painter = ui.painter_at(hdr_r);
    painter.hline(hdr_r.x_range(), hdr_r.bottom(), Stroke::new(1.0, BORDER_SUB));

    let mut x = hdr_r.left() + 12.0;
    let cy = hdr_r.center().y;

    // 1. UndockWindow button (`floating_plugin_slot`)
    let undock_r = Rect::from_center_size(Pos2::new(x + 9.0, cy), Vec2::splat(20.0));
    let undock_resp = ui
        .interact(undock_r, ui.make_persistent_id("pa_undock"), Sense::click())
        .on_hover_text("Undock / Float Plug-in Window");
    let is_floating = project.data.floating_plugin_slot.is_some();
    if is_floating || undock_resp.hovered() {
        painter.rect_filled(
            undock_r,
            2.0,
            if is_floating { STATE_ACTIVE } else { STATE_HOVERED },
        );
    }
    paint_icon(
        &painter,
        undock_r.center(),
        12.0,
        IconKind::UndockWindow,
        if is_floating { accent } else if undock_resp.hovered() { CONTENT_HIGH } else { CONTENT_MED },
    );
    if undock_resp.clicked() {
        if project.data.floating_plugin_slot.is_some() {
            project.data.floating_plugin_slot = None;
        } else {
            project.data.floating_plugin_slot =
                Some((project.data.slot_scope, project.data.active_slot_idx));
        }
    }
    x += 26.0;

    // 2. '<' and '>' page scroll arrows (`PA_BTN_PageScrollLeft/Right`)
    let prev_r = Rect::from_center_size(Pos2::new(x + 8.0, cy), Vec2::new(16.0, 20.0));
    let prev_resp = ui.interact(prev_r, ui.make_persistent_id("pa_page_prev"), Sense::click());
    painter.text(
        prev_r.center(),
        egui::Align2::CENTER_CENTER,
        "<",
        FontId::proportional(11.5),
        if prev_resp.hovered() { CONTENT_HIGH } else { CONTENT_LOW },
    );
    if prev_resp.clicked() && project.data.active_param_page > 0 {
        project.data.active_param_page -= 1;
    }
    x += 18.0;

    let next_r = Rect::from_center_size(Pos2::new(x + 8.0, cy), Vec2::new(16.0, 20.0));
    let next_resp = ui.interact(next_r, ui.make_persistent_id("pa_page_next"), Sense::click());
    painter.text(
        next_r.center(),
        egui::Align2::CENTER_CENTER,
        ">",
        FontId::proportional(11.5),
        if next_resp.hovered() { CONTENT_HIGH } else { CONTENT_LOW },
    );
    if next_resp.clicked() && project.data.active_param_page + 1 < page_count.max(1) {
        project.data.active_param_page += 1;
    }
    x += 22.0;

    // 3. Numbered Page Tabs (`1`, `2`, ..., `+`)
    let cur_page = project.data.active_param_page.min(page_count.saturating_sub(1));
    for p_idx in 0..page_count.max(1) {
        let tab_r = Rect::from_center_size(Pos2::new(x + 10.0, cy), Vec2::new(20.0, 20.0));
        let resp = ui.interact(tab_r, ui.make_persistent_id(("pa_page_tab", p_idx)), Sense::click());
        let active = p_idx == cur_page;
        if active {
            painter.rect_filled(tab_r, 2.0, SURFACE_01);
            painter.hline(
                (tab_r.left() + 2.0)..=(tab_r.right() - 2.0),
                tab_r.bottom() - 1.0,
                Stroke::new(2.0, accent),
            );
        } else if resp.hovered() {
            painter.rect_filled(tab_r, 2.0, STATE_HOVERED);
        }
        painter.text(
            tab_r.center(),
            egui::Align2::CENTER_CENTER,
            format!("{}", p_idx + 1),
            FontId::proportional(11.0),
            if active { CONTENT_HIGH } else { CONTENT_LOW },
        );
        if resp.clicked() {
            project.data.active_param_page = p_idx;
        }
        x += 24.0;
    }

    // '+' add page / slot button
    let add_tab_r = Rect::from_center_size(Pos2::new(x + 9.0, cy), Vec2::new(18.0, 18.0));
    let add_tab_resp = ui
        .interact(add_tab_r, ui.make_persistent_id("pa_page_add"), Sense::click())
        .on_hover_text("Add Page / Slot");
    paint_icon(
        &painter,
        add_tab_r.center(),
        9.0,
        IconKind::Plus,
        if add_tab_resp.hovered() { CONTENT_HIGH } else { CONTENT_LOW },
    );
    if add_tab_resp.clicked() {
        *on_add_page = true;
    }
    x += 26.0;

    // 4. Preset `<noname>` label
    painter.text(
        Pos2::new(x + 8.0, cy),
        egui::Align2::LEFT_CENTER,
        preset_label,
        FontId::proportional(12.0),
        CONTENT_HIGH,
    );

    // 5. Right-aligned QuickBrowse search icon
    let qb_r = Rect::from_center_size(Pos2::new(hdr_r.right() - 14.0, cy), Vec2::splat(20.0));
    let qb_resp = ui
        .interact(qb_r, ui.make_persistent_id("pa_editor_qb"), Sense::click())
        .on_hover_text("Quick Browse Plug-in");
    paint_icon(
        &painter,
        qb_r.center(),
        12.0,
        IconKind::QuickBrowse,
        if qb_resp.hovered() { CONTENT_HIGH } else { accent },
    );
    let voice = project.active_sound().voice_kind;
    let sp = project.active_sound().sample_path.clone();
    qb_resp.context_menu(|ui| {
        render_plugin_catalog_menu(ui, voice, sp.clone(), on_quick_browse);
    });
    if qb_resp.clicked() {
        egui::Popup::open_id(ui.ctx(), qb_resp.id);
    }
}

fn render_plugin_parameter_editor(
    ui: &mut egui::Ui,
    project: &mut ForageProject,
    rect: Rect,
    accent: Color32,
    compact: bool,
    expanded: bool,
) {
    let hdr_h = if compact { 24.0 } else { 30.0 };
    let hdr_r = Rect::from_min_size(rect.min, Vec2::new(rect.width(), hdr_h));
    let assign_h = if expanded { 44.0 } else { 0.0 };
    let body_r = Rect::from_min_max(
        Pos2::new(rect.left(), hdr_r.bottom() + 1.0),
        Pos2::new(rect.right(), rect.bottom() - assign_h),
    );

    let mut slots = project.active_slots().to_vec();
    if slots.is_empty() {
        let mut add_clicked = false;
        let mut quick_plugin = None;
        render_editor_top_bar(
            ui,
            project,
            hdr_r,
            1,
            "<empty>",
            accent,
            &mut add_clicked,
            &mut quick_plugin,
        );
        if let Some(p) = quick_plugin {
            project.insert_fx_slot(p);
            return;
        }

        // Empty `#212121` prompt: `+ Click to add Generator or FX`
        let p = ui.painter_at(body_r);
        p.rect_filled(body_r, 0.0, SURFACE_05);
        let prompt_r = Rect::from_center_size(body_r.center(), Vec2::new(240.0, 32.0));
        let prompt_resp = ui.interact(
            prompt_r,
            ui.make_persistent_id("pa_empty_add_prompt"),
            Sense::click(),
        );
        p.rect_filled(
            prompt_r,
            3.0,
            if prompt_resp.hovered() { SURFACE_02 } else { SURFACE_01 },
        );
        p.rect_stroke(prompt_r, 3.0, Stroke::new(1.0, BORDER_LOW), StrokeKind::Inside);
        p.text(
            prompt_r.center(),
            egui::Align2::CENTER_CENTER,
            "+ Click to add Generator or FX",
            FontId::proportional(11.5),
            if prompt_resp.hovered() { CONTENT_HIGH } else { CONTENT_MED },
        );
        let voice = project.active_sound().voice_kind;
        let sp = project.active_sound().sample_path.clone();
        let mut chosen: Option<SlotPlugin> = None;
        prompt_resp.context_menu(|ui| {
            render_plugin_catalog_menu(ui, voice, sp.clone(), &mut chosen);
        });
        if prompt_resp.clicked() || add_clicked {
            egui::Popup::open_id(ui.ctx(), prompt_resp.id);
        }
        if let Some(plugin) = chosen {
            project.insert_fx_slot(plugin);
            project.data.active_param_page = 0;
        }
        return;
    }

    let slot_idx = project.data.active_slot_idx.min(slots.len() - 1);
    let page_count = slots[slot_idx].plugin.param_page_count(8);
    let page = project.data.active_param_page.min(page_count.saturating_sub(1));
    project.data.active_param_page = page;
    let preset_name = slots[slot_idx].preset_name.clone();

    let mut add_page_clicked = false;
    let mut quick_plugin = None;
    render_editor_top_bar(
        ui,
        project,
        hdr_r,
        page_count,
        &preset_name,
        accent,
        &mut add_page_clicked,
        &mut quick_plugin,
    );
    if let Some(p) = quick_plugin {
        project.insert_fx_slot(p);
        return;
    }
    if add_page_clicked && page + 1 < page_count {
        project.data.active_param_page = page + 1;
    }

    let params = slots[slot_idx].plugin.params_page(page, 8);
    let mut changed = false;

    render_param_columns_grid(
        ui,
        body_r,
        ("pa_plugin_knob", slot_idx, page),
        &params,
        accent,
        compact,
        |param_idx, new_norm| {
            if slots[slot_idx].plugin.set_param_norm(param_idx, new_norm) {
                changed = true;
            }
        },
    );

    if changed {
        *project.active_slots_mut() = slots;
        project.data.dirty = true;
    }

    if expanded {
        let assign_r = Rect::from_min_max(Pos2::new(rect.left(), body_r.bottom()), rect.max);
        render_expanded_assignment_strip(ui, project, assign_r, accent);
    }
}

fn render_channel_parameter_editor(
    ui: &mut egui::Ui,
    project: &mut ForageProject,
    rect: Rect,
    accent: Color32,
    compact: bool,
    expanded: bool,
) {
    let hdr_h = if compact { 24.0 } else { 30.0 };
    let hdr_r = Rect::from_min_size(rect.min, Vec2::new(rect.width(), hdr_h));
    let assign_h = if expanded { 44.0 } else { 0.0 };
    let body_r = Rect::from_min_max(
        Pos2::new(rect.left(), hdr_r.bottom() + 1.0),
        Pos2::new(rect.right(), rect.bottom() - assign_h),
    );

    let sub = project.data.channel_sub_page;
    let sub_lbl = match sub {
        ChannelSubPage::Input => "Channel: Input",
        ChannelSubPage::Output => "Channel: Output",
        ChannelSubPage::Groove => "Channel: Groove",
        ChannelSubPage::Macro => "Channel: Macro",
    };
    let mut add_page_clicked = false;
    let mut quick_plugin = None;
    render_editor_top_bar(
        ui,
        project,
        hdr_r,
        1,
        sub_lbl,
        accent,
        &mut add_page_clicked,
        &mut quick_plugin,
    );
    if let Some(p) = quick_plugin {
        project.insert_fx_slot(p);
        project.data.chain_area_mode = ChainAreaMode::Plugin;
        return;
    }
    if add_page_clicked && sub == ChannelSubPage::Macro {
        let scope = project.data.slot_scope;
        let sound_idx = project.data.active_sound_idx;
        let slot_idx = project.data.active_slot_idx;
        let n = match scope {
            SlotScope::Master => project.data.master_macros.len(),
            SlotScope::Group => project.active_group().macros.len(),
            SlotScope::Sound => project.active_sound().macros.len(),
        };
        if n < 8 {
            project.bind_macro(
                scope,
                MacroBinding::new(format!("Macro {}", n + 1), scope, sound_idx, slot_idx, 0),
            );
        }
    }

    let scope = project.data.slot_scope;
    match sub {
        ChannelSubPage::Input => render_channel_input_cols(ui, project, body_r, scope, accent, compact),
        ChannelSubPage::Output => render_channel_output_cols(ui, project, body_r, scope, accent, compact),
        ChannelSubPage::Groove => render_channel_groove_cols(ui, project, body_r, scope, accent, compact),
        ChannelSubPage::Macro => render_channel_macro_cols(ui, project, body_r, scope, accent, compact),
    }

    if expanded {
        let assign_r = Rect::from_min_max(Pos2::new(rect.left(), body_r.bottom()), rect.max);
        render_expanded_assignment_strip(ui, project, assign_r, accent);
    }
}

fn render_channel_input_cols(
    ui: &mut egui::Ui,
    project: &mut ForageProject,
    body_r: Rect,
    scope: SlotScope,
    accent: Color32,
    compact: bool,
) {
    const AUDIO_INS: [&str; 4] = ["AUDIO IN", "Ext. In 1", "Ext. In 2", "None"];
    const MIDI_INS: [&str; 4] = ["All", "Host", "Ch 1", "None"];
    const NOTE_NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];

    match scope {
        SlotScope::Sound => {
            let snd = project.active_sound().clone();
            let a_idx = AUDIO_INS.iter().position(|&s| s == snd.audio_in).unwrap_or(0);
            let m_idx = MIDI_INS.iter().position(|&s| s == snd.midi_in).unwrap_or(0);
            let oct = (snd.base_note as i32 / 12) - 2;
            let note_lbl = format!("{}{oct}", NOTE_NAMES[(snd.base_note % 12) as usize]);

            let params = vec![
                SlotParamDesc {
                    index: 0,
                    name: "Audio In",
                    section: "AUDIO",
                    value_norm: a_idx as f32 / (AUDIO_INS.len() - 1) as f32,
                    default_norm: 0.0,
                    value_text: snd.audio_in.clone(),
                    bipolar: false,
                    is_toggle: false,
                },
                SlotParamDesc {
                    index: 1,
                    name: "MIDI In",
                    section: "MIDI",
                    value_norm: m_idx as f32 / (MIDI_INS.len() - 1) as f32,
                    default_norm: 0.0,
                    value_text: snd.midi_in.clone(),
                    bipolar: false,
                    is_toggle: false,
                },
                SlotParamDesc {
                    index: 2,
                    name: "MIDI Out",
                    section: "MIDI",
                    value_norm: (snd.midi_out_ch.clamp(1, 16) - 1) as f32 / 15.0,
                    default_norm: 0.0,
                    value_text: format!("Ch {}", snd.midi_out_ch.clamp(1, 16)),
                    bipolar: false,
                    is_toggle: false,
                },
                SlotParamDesc {
                    index: 3,
                    name: "Choke Grp",
                    section: "GROUPING",
                    value_norm: snd.choke_group.min(8) as f32 / 8.0,
                    default_norm: 0.0,
                    value_text: if snd.choke_group == 0 {
                        "Off".into()
                    } else {
                        format!("{}", snd.choke_group)
                    },
                    bipolar: false,
                    is_toggle: false,
                },
                SlotParamDesc {
                    index: 4,
                    name: "Link Grp",
                    section: "GROUPING",
                    value_norm: snd.link_group.min(8) as f32 / 8.0,
                    default_norm: 0.0,
                    value_text: if snd.link_group == 0 {
                        "Off".into()
                    } else {
                        format!("{}", snd.link_group)
                    },
                    bipolar: false,
                    is_toggle: false,
                },
                SlotParamDesc {
                    index: 5,
                    name: "Root Note",
                    section: "PITCH",
                    value_norm: snd.base_note as f32 / 127.0,
                    default_norm: 36.0 / 127.0,
                    value_text: note_lbl,
                    bipolar: false,
                    is_toggle: false,
                },
            ];

            render_param_columns_grid(ui, body_r, "ch_in_sound", &params, accent, compact, |idx, n| {
                let s = project.active_sound_mut();
                match idx {
                    0 => {
                        let i = (n * (AUDIO_INS.len() - 1) as f32).round() as usize;
                        s.audio_in = AUDIO_INS[i.min(AUDIO_INS.len() - 1)].into();
                    }
                    1 => {
                        let i = (n * (MIDI_INS.len() - 1) as f32).round() as usize;
                        s.midi_in = MIDI_INS[i.min(MIDI_INS.len() - 1)].into();
                    }
                    2 => s.midi_out_ch = ((n * 15.0).round() as u8 + 1).clamp(1, 16),
                    3 => s.choke_group = (n * 8.0).round().clamp(0.0, 8.0) as u8,
                    4 => s.link_group = (n * 8.0).round().clamp(0.0, 8.0) as u8,
                    _ => s.base_note = (n * 127.0).round().clamp(0.0, 127.0) as u8,
                }
                project.data.dirty = true;
            });
        }
        SlotScope::Group => {
            let g = project.active_group().clone();
            let params = vec![
                SlotParamDesc {
                    index: 0,
                    name: "Route",
                    section: "AUDIO",
                    value_norm: 0.0,
                    default_norm: 0.0,
                    value_text: g.output_target.clone(),
                    bipolar: false,
                    is_toggle: false,
                },
                SlotParamDesc {
                    index: 1,
                    name: "Mute",
                    section: "STATE",
                    value_norm: if g.mute { 1.0 } else { 0.0 },
                    default_norm: 0.0,
                    value_text: if g.mute { "On" } else { "Off" }.into(),
                    bipolar: false,
                    is_toggle: true,
                },
                SlotParamDesc {
                    index: 2,
                    name: "Solo",
                    section: "STATE",
                    value_norm: if g.solo { 1.0 } else { 0.0 },
                    default_norm: 0.0,
                    value_text: if g.solo { "On" } else { "Off" }.into(),
                    bipolar: false,
                    is_toggle: true,
                },
            ];
            render_param_columns_grid(ui, body_r, "ch_in_group", &params, accent, compact, |idx, n| {
                let gm = project.active_group_mut();
                match idx {
                    0 => gm.output_target = if n < 0.5 { "MASTER" } else { "Ext 1-2" }.into(),
                    1 => gm.mute = n >= 0.5,
                    _ => gm.solo = n >= 0.5,
                }
                project.data.dirty = true;
            });
        }
        SlotScope::Master => {
            let params = vec![SlotParamDesc {
                index: 0,
                name: "Cue",
                section: "MASTER IN",
                value_norm: if project.data.master_cue { 1.0 } else { 0.0 },
                default_norm: 0.0,
                value_text: if project.data.master_cue { "On" } else { "Off" }.into(),
                bipolar: false,
                is_toggle: true,
            }];
            render_param_columns_grid(ui, body_r, "ch_in_master", &params, accent, compact, |_, n| {
                project.data.master_cue = n >= 0.5;
                project.data.dirty = true;
            });
        }
    }
}

fn format_pan_label(pan: f32) -> String {
    if pan.abs() < 0.02 {
        "C".into()
    } else if pan < 0.0 {
        format!("L{:.0}", -pan * 100.0)
    } else {
        format!("R{:.0}", pan * 100.0)
    }
}

fn render_channel_output_cols(
    ui: &mut egui::Ui,
    project: &mut ForageProject,
    body_r: Rect,
    scope: SlotScope,
    accent: Color32,
    compact: bool,
) {
    const DESTS: [&str; 4] = ["GROUP", "MASTER", "Ext 1-2", "Ext 3-4"];

    match scope {
        SlotScope::Sound => {
            let snd = project.active_sound().clone();
            let d_idx = DESTS.iter().position(|&d| d == snd.output_target).unwrap_or(0);
            let params = vec![
                SlotParamDesc {
                    index: 0,
                    name: "Level",
                    section: "AUDIO",
                    value_norm: ((snd.volume_db + 60.0) / 72.0).clamp(0.0, 1.0),
                    default_norm: 60.0 / 72.0,
                    value_text: format!("{:+.1} dB", snd.volume_db),
                    bipolar: false,
                    is_toggle: false,
                },
                SlotParamDesc {
                    index: 1,
                    name: "Pan",
                    section: "AUDIO",
                    value_norm: ((snd.pan + 1.0) * 0.5).clamp(0.0, 1.0),
                    default_norm: 0.5,
                    value_text: format_pan_label(snd.pan),
                    bipolar: true,
                    is_toggle: false,
                },
                SlotParamDesc {
                    index: 2,
                    name: "AUX 1",
                    section: "AUX SENDS",
                    value_norm: snd.aux1.clamp(0.0, 1.0),
                    default_norm: 0.0,
                    value_text: format!("{:.0}%", snd.aux1 * 100.0),
                    bipolar: false,
                    is_toggle: false,
                },
                SlotParamDesc {
                    index: 3,
                    name: "AUX 2",
                    section: "AUX SENDS",
                    value_norm: snd.aux2.clamp(0.0, 1.0),
                    default_norm: 0.0,
                    value_text: format!("{:.0}%", snd.aux2 * 100.0),
                    bipolar: false,
                    is_toggle: false,
                },
                SlotParamDesc {
                    index: 4,
                    name: "Output",
                    section: "ROUTING",
                    value_norm: d_idx as f32 / (DESTS.len() - 1) as f32,
                    default_norm: 0.0,
                    value_text: snd.output_target.clone(),
                    bipolar: false,
                    is_toggle: false,
                },
                SlotParamDesc {
                    index: 5,
                    name: "Mute",
                    section: "ROUTING",
                    value_norm: if snd.mute { 1.0 } else { 0.0 },
                    default_norm: 0.0,
                    value_text: if snd.mute { "On" } else { "Off" }.into(),
                    bipolar: false,
                    is_toggle: true,
                },
                SlotParamDesc {
                    index: 6,
                    name: "Solo",
                    section: "ROUTING",
                    value_norm: if snd.solo { 1.0 } else { 0.0 },
                    default_norm: 0.0,
                    value_text: if snd.solo { "On" } else { "Off" }.into(),
                    bipolar: false,
                    is_toggle: true,
                },
            ];
            render_param_columns_grid(ui, body_r, "ch_out_sound", &params, accent, compact, |idx, n| {
                let s = project.active_sound_mut();
                match idx {
                    0 => s.volume_db = (n * 72.0 - 60.0).clamp(-60.0, 12.0),
                    1 => s.pan = (n * 2.0 - 1.0).clamp(-1.0, 1.0),
                    2 => s.aux1 = n.clamp(0.0, 1.0),
                    3 => s.aux2 = n.clamp(0.0, 1.0),
                    4 => {
                        let i = (n * (DESTS.len() - 1) as f32).round() as usize;
                        s.output_target = DESTS[i.min(DESTS.len() - 1)].into();
                    }
                    5 => s.mute = n >= 0.5,
                    _ => s.solo = n >= 0.5,
                }
                project.data.dirty = true;
            });
        }
        SlotScope::Group => {
            let g = project.active_group().clone();
            let d_idx = DESTS.iter().position(|&d| d == g.output_target).unwrap_or(1);
            let params = vec![
                SlotParamDesc {
                    index: 0,
                    name: "Level",
                    section: "AUDIO",
                    value_norm: ((g.volume_db + 60.0) / 72.0).clamp(0.0, 1.0),
                    default_norm: 60.0 / 72.0,
                    value_text: format!("{:+.1} dB", g.volume_db),
                    bipolar: false,
                    is_toggle: false,
                },
                SlotParamDesc {
                    index: 1,
                    name: "Pan",
                    section: "AUDIO",
                    value_norm: ((g.pan + 1.0) * 0.5).clamp(0.0, 1.0),
                    default_norm: 0.5,
                    value_text: format_pan_label(g.pan),
                    bipolar: true,
                    is_toggle: false,
                },
                SlotParamDesc {
                    index: 2,
                    name: "AUX 1",
                    section: "AUX SENDS",
                    value_norm: g.aux1.clamp(0.0, 1.0),
                    default_norm: 0.0,
                    value_text: format!("{:.0}%", g.aux1 * 100.0),
                    bipolar: false,
                    is_toggle: false,
                },
                SlotParamDesc {
                    index: 3,
                    name: "AUX 2",
                    section: "AUX SENDS",
                    value_norm: g.aux2.clamp(0.0, 1.0),
                    default_norm: 0.0,
                    value_text: format!("{:.0}%", g.aux2 * 100.0),
                    bipolar: false,
                    is_toggle: false,
                },
                SlotParamDesc {
                    index: 4,
                    name: "Output",
                    section: "ROUTING",
                    value_norm: d_idx as f32 / (DESTS.len() - 1) as f32,
                    default_norm: 1.0 / (DESTS.len() - 1) as f32,
                    value_text: g.output_target.clone(),
                    bipolar: false,
                    is_toggle: false,
                },
            ];
            render_param_columns_grid(ui, body_r, "ch_out_group", &params, accent, compact, |idx, n| {
                let gm = project.active_group_mut();
                match idx {
                    0 => gm.volume_db = (n * 72.0 - 60.0).clamp(-60.0, 12.0),
                    1 => gm.pan = (n * 2.0 - 1.0).clamp(-1.0, 1.0),
                    2 => gm.aux1 = n.clamp(0.0, 1.0),
                    3 => gm.aux2 = n.clamp(0.0, 1.0),
                    _ => {
                        let i = (n * (DESTS.len() - 1) as f32).round() as usize;
                        gm.output_target = DESTS[i.min(DESTS.len() - 1)].into();
                    }
                }
                project.data.dirty = true;
            });
        }
        SlotScope::Master => {
            let params = vec![
                SlotParamDesc {
                    index: 0,
                    name: "Level",
                    section: "MASTER",
                    value_norm: ((project.data.master_volume_db + 60.0) / 72.0).clamp(0.0, 1.0),
                    default_norm: 60.0 / 72.0,
                    value_text: format!("{:+.1} dB", project.data.master_volume_db),
                    bipolar: false,
                    is_toggle: false,
                },
                SlotParamDesc {
                    index: 1,
                    name: "Mute",
                    section: "MASTER",
                    value_norm: if project.data.master_mute { 1.0 } else { 0.0 },
                    default_norm: 0.0,
                    value_text: if project.data.master_mute { "On" } else { "Off" }.into(),
                    bipolar: false,
                    is_toggle: true,
                },
                SlotParamDesc {
                    index: 2,
                    name: "Cue",
                    section: "MASTER",
                    value_norm: if project.data.master_cue { 1.0 } else { 0.0 },
                    default_norm: 0.0,
                    value_text: if project.data.master_cue { "On" } else { "Off" }.into(),
                    bipolar: false,
                    is_toggle: true,
                },
            ];
            render_param_columns_grid(ui, body_r, "ch_out_master", &params, accent, compact, |idx, n| {
                match idx {
                    0 => project.data.master_volume_db = (n * 72.0 - 60.0).clamp(-60.0, 12.0),
                    1 => project.data.master_mute = n >= 0.5,
                    _ => project.data.master_cue = n >= 0.5,
                }
                project.data.dirty = true;
            });
        }
    }
}

fn render_channel_groove_cols(
    ui: &mut egui::Ui,
    project: &mut ForageProject,
    body_r: Rect,
    scope: SlotScope,
    accent: Color32,
    compact: bool,
) {
    const ROOT_NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
    let swing_pct = match scope {
        SlotScope::Master => project.data.swing_pct,
        SlotScope::Group => project.active_group().swing_pct,
        SlotScope::Sound => project.active_sound().swing_pct,
    };
    let sc = project.active_sound().scale_chord;
    let sc_idx = ScaleType::ALL
        .iter()
        .position(|&s| s == sc.scale)
        .unwrap_or(0);
    let ch_idx = ChordMode::ALL
        .iter()
        .position(|&c| c == sc.chord)
        .unwrap_or(0);
    let nr_idx = NoteRepeatRate::ALL
        .iter()
        .position(|&r| r == sc.note_repeat)
        .unwrap_or(0);

    let params = vec![
        SlotParamDesc {
            index: 0,
            name: "Swing",
            section: "GROOVE",
            value_norm: (swing_pct / 100.0).clamp(0.0, 1.0),
            default_norm: 0.0,
            value_text: format!("{swing_pct:.0}%"),
            bipolar: false,
            is_toggle: false,
        },
        SlotParamDesc {
            index: 1,
            name: "Scale En",
            section: "SCALE",
            value_norm: if sc.scale_enabled { 1.0 } else { 0.0 },
            default_norm: 0.0,
            value_text: if sc.scale_enabled { "On" } else { "Off" }.into(),
            bipolar: false,
            is_toggle: true,
        },
        SlotParamDesc {
            index: 2,
            name: "Root",
            section: "SCALE",
            value_norm: (sc.root_pc % 12) as f32 / 11.0,
            default_norm: 0.0,
            value_text: ROOT_NAMES[(sc.root_pc % 12) as usize].into(),
            bipolar: false,
            is_toggle: false,
        },
        SlotParamDesc {
            index: 3,
            name: "Scale",
            section: "SCALE",
            value_norm: sc_idx as f32 / (ScaleType::ALL.len() - 1) as f32,
            default_norm: 0.0,
            value_text: sc.scale.label().into(),
            bipolar: false,
            is_toggle: false,
        },
        SlotParamDesc {
            index: 4,
            name: "Chord",
            section: "CHORD",
            value_norm: ch_idx as f32 / (ChordMode::ALL.len() - 1) as f32,
            default_norm: 0.0,
            value_text: sc.chord.label().into(),
            bipolar: false,
            is_toggle: false,
        },
        SlotParamDesc {
            index: 5,
            name: "Repeat",
            section: "NOTE RPT",
            value_norm: nr_idx as f32 / (NoteRepeatRate::ALL.len() - 1) as f32,
            default_norm: 0.0,
            value_text: sc.note_repeat.label().into(),
            bipolar: false,
            is_toggle: false,
        },
        SlotParamDesc {
            index: 6,
            name: "Arp",
            section: "NOTE RPT",
            value_norm: if sc.arp_enabled { 1.0 } else { 0.0 },
            default_norm: 0.0,
            value_text: if sc.arp_enabled { "On" } else { "Off" }.into(),
            bipolar: false,
            is_toggle: true,
        },
    ];

    render_param_columns_grid(ui, body_r, "ch_groove", &params, accent, compact, |idx, n| {
        match idx {
            0 => match scope {
                SlotScope::Master => project.data.swing_pct = (n * 100.0).clamp(0.0, 100.0),
                SlotScope::Group => {
                    project.active_group_mut().swing_pct = (n * 100.0).clamp(0.0, 100.0)
                }
                SlotScope::Sound => {
                    project.active_sound_mut().swing_pct = (n * 100.0).clamp(0.0, 100.0)
                }
            },
            1 => project.active_sound_mut().scale_chord.scale_enabled = n >= 0.5,
            2 => {
                project.active_sound_mut().scale_chord.root_pc =
                    (n * 11.0).round().clamp(0.0, 11.0) as u8
            }
            3 => {
                let i = (n * (ScaleType::ALL.len() - 1) as f32).round() as usize;
                project.active_sound_mut().scale_chord.scale =
                    ScaleType::ALL[i.min(ScaleType::ALL.len() - 1)];
            }
            4 => {
                let i = (n * (ChordMode::ALL.len() - 1) as f32).round() as usize;
                project.active_sound_mut().scale_chord.chord =
                    ChordMode::ALL[i.min(ChordMode::ALL.len() - 1)];
            }
            5 => {
                let i = (n * (NoteRepeatRate::ALL.len() - 1) as f32).round() as usize;
                project.active_sound_mut().scale_chord.note_repeat =
                    NoteRepeatRate::ALL[i.min(NoteRepeatRate::ALL.len() - 1)];
            }
            _ => project.active_sound_mut().scale_chord.arp_enabled = n >= 0.5,
        }
        project.data.dirty = true;
    });
}

fn render_channel_macro_cols(
    ui: &mut egui::Ui,
    project: &mut ForageProject,
    body_r: Rect,
    scope: SlotScope,
    accent: Color32,
    compact: bool,
) {
    let macros: Vec<MacroBinding> = match scope {
        SlotScope::Master => project.data.master_macros.clone(),
        SlotScope::Group => project.active_group().macros.clone(),
        SlotScope::Sound => project.active_sound().macros.clone(),
    };
    let mut params = Vec::with_capacity(8);
    for m_idx in 0..8 {
        if let Some(m) = macros.get(m_idx) {
            let static_name: &'static str = match m_idx {
                0 => "Macro 1",
                1 => "Macro 2",
                2 => "Macro 3",
                3 => "Macro 4",
                4 => "Macro 5",
                5 => "Macro 6",
                6 => "Macro 7",
                _ => "Macro 8",
            };
            params.push(SlotParamDesc {
                index: m_idx,
                name: static_name,
                section: if m_idx < 4 { "MACROS 1-4" } else { "MACROS 5-8" },
                value_norm: m.value_norm.clamp(0.0, 1.0),
                default_norm: 0.5,
                value_text: format!("{} ({:.0}%)", m.name, m.value_norm * 100.0),
                bipolar: false,
                is_toggle: false,
            });
        } else {
            let static_name: &'static str = match m_idx {
                0 => "Macro 1",
                1 => "Macro 2",
                2 => "Macro 3",
                3 => "Macro 4",
                4 => "Macro 5",
                5 => "Macro 6",
                6 => "Macro 7",
                _ => "Macro 8",
            };
            params.push(SlotParamDesc {
                index: m_idx,
                name: static_name,
                section: if m_idx < 4 { "MACROS 1-4" } else { "MACROS 5-8" },
                value_norm: 0.0,
                default_norm: 0.0,
                value_text: "<unassigned>".into(),
                bipolar: false,
                is_toggle: false,
            });
        }
    }

    let mut update_macro: Option<(usize, f32)> = None;
    let mut bind_macro_param: Option<(usize, usize)> = None;
    let slot_idx = project.data.active_slot_idx;
    let cur_slot_params: Vec<(usize, String)> = project
        .active_slots()
        .get(slot_idx)
        .map(|sl| {
            (0..sl.plugin.param_count())
                .filter_map(|i| sl.plugin.param_at(i).map(|d| (i, d.name.to_string())))
                .collect()
        })
        .unwrap_or_default();

    render_param_columns_grid_with_menu(
        ui,
        body_r,
        ("ch_macro", scope as usize),
        &params,
        accent,
        compact,
        |idx, n| {
            if idx < macros.len() {
                update_macro = Some((idx, n));
            }
        },
        |idx, resp| {
            if !cur_slot_params.is_empty() {
                resp.context_menu(|ui| {
                    ui.label(egui::RichText::new("Assign Macro Target").size(11.0).color(CONTENT_MED));
                    for (p_idx, p_name) in &cur_slot_params {
                        if ui.button(p_name).clicked() {
                            bind_macro_param = Some((idx, *p_idx));
                            ui.close();
                        }
                    }
                });
            }
        },
    );

    if let Some((m_idx, new_norm)) = update_macro {
        project.set_macro_value(scope, m_idx, new_norm);
    }
    if let Some((_m_idx, p_idx)) = bind_macro_param {
        let sound_idx = project.data.active_sound_idx;
        let p_label = cur_slot_params
            .iter()
            .find(|(i, _)| *i == p_idx)
            .map(|(_, s)| s.clone())
            .unwrap_or_else(|| format!("Param {}", p_idx + 1));
        project.bind_macro(
            scope,
            MacroBinding::new(p_label, scope, sound_idx, slot_idx, p_idx),
        );
    }
}

fn render_param_columns_grid(
    ui: &mut egui::Ui,
    body_r: Rect,
    id_salt: impl std::hash::Hash + std::fmt::Debug + Copy,
    params: &[SlotParamDesc],
    accent: Color32,
    compact: bool,
    on_change: impl FnMut(usize, f32),
) {
    render_param_columns_grid_with_menu(ui, body_r, id_salt, params, accent, compact, on_change, |_, _| {});
}

fn render_param_columns_grid_with_menu(
    ui: &mut egui::Ui,
    body_r: Rect,
    id_salt: impl std::hash::Hash + std::fmt::Debug + Copy,
    params: &[SlotParamDesc],
    accent: Color32,
    compact: bool,
    mut on_change: impl FnMut(usize, f32),
    mut on_resp: impl FnMut(usize, &egui::Response),
) {
    let painter = ui.painter_at(body_r);
    painter.rect_filled(body_r, 0.0, SURFACE_05);

    if params.is_empty() {
        return;
    }

    let left_margin = 20.0;
    let col_w = PARAM_COL_W; // 70.0
    let col_gap = PARAM_COL_GAP; // 13.0
    let stride = col_w + col_gap;

    let sec_h = if compact { 0.0 } else { 18.0 };
    let sec_top = body_r.top() + 2.0;
    let knob_top = body_r.top() + if compact { 2.0 } else { sec_h + 2.0 };
    let knob_size = if compact { KnobSize::Small } else { KnobSize::Big };

    // Section underline headers (`ParameterArea.txt:751-778`)
    if !compact {
        let mut i = 0usize;
        while i < params.len().min(8) {
            let sec_name = params[i].section;
            let mut j = i + 1;
            while j < params.len().min(8) && params[j].section == sec_name {
                j += 1;
            }
            let x0 = body_r.left() + left_margin + i as f32 * stride;
            let span_w = (j - i) as f32 * col_w + (j - i - 1) as f32 * col_gap;
            if x0 < body_r.right() {
                painter.text(
                    Pos2::new(x0, sec_top + 7.0),
                    egui::Align2::LEFT_CENTER,
                    sec_name,
                    FontId::proportional(10.0),
                    CONTENT_MED,
                );
                painter.hline(
                    x0..=(x0 + span_w).min(body_r.right() - 4.0),
                    sec_top + sec_h - 2.0,
                    Stroke::new(1.0, BORDER_LOW),
                );
            }
            i = j;
        }
    }

    // Up to 8 parameter columns (`70px` wide, `13px` gap)
    for (col_i, p) in params.iter().take(8).enumerate() {
        let x0 = body_r.left() + left_margin + col_i as f32 * stride;
        if x0 + col_w * 0.5 > body_r.right() {
            break;
        }

        if p.is_toggle {
            let total_h = knob_size.outer_diameter() + 20.0;
            let cell_r = Rect::from_min_size(Pos2::new(x0, knob_top), Vec2::new(col_w, total_h));
            let resp = ui
                .interact(
                    cell_r,
                    ui.make_persistent_id((id_salt, col_i, p.index)),
                    Sense::click(),
                )
                .on_hover_text(format!("{}: {}", p.name, p.value_text));
            let active = p.value_norm >= 0.5;
            if resp.clicked() {
                on_change(p.index, if active { 0.0 } else { 1.0 });
            }

            let btn_size = if compact {
                Vec2::new(34.0, 22.0)
            } else {
                Vec2::new(42.0, 26.0)
            };
            let btn_center = Pos2::new(
                x0 + col_w * 0.5,
                knob_top + knob_size.outer_diameter() * 0.5 + 2.0,
            );
            let btn_r = Rect::from_center_size(btn_center, btn_size);
            painter.rect_filled(
                btn_r,
                4.0,
                if active || resp.hovered() {
                    SURFACE_02
                } else {
                    SURFACE_01
                },
            );
            painter.rect_stroke(
                btn_r,
                4.0,
                Stroke::new(
                    1.0,
                    if active {
                        accent
                    } else if resp.hovered() {
                        BORDER_MED
                    } else {
                        BORDER_LOW
                    },
                ),
                StrokeKind::Inside,
            );

            let name_lower = p.name.to_ascii_lowercase();
            let icon_col = if active { accent } else { CONTENT_SUB };
            if name_lower.contains("invert") || name_lower.contains("phase") {
                paint_icon(
                    &painter,
                    btn_r.center(),
                    if compact { 12.0 } else { 14.0 },
                    IconKind::InvertCircle,
                    icon_col,
                );
            } else {
                let dot_r = if compact { 4.0 } else { 4.5 };
                painter.circle_filled(btn_r.center(), dot_r, icon_col);
                painter.circle_stroke(
                    btn_r.center(),
                    dot_r + 2.5,
                    Stroke::new(1.0, if active { accent } else { BORDER_MED }),
                );
            }

            painter.text(
                Pos2::new(x0 + col_w * 0.5, knob_top + knob_size.outer_diameter() + 6.0),
                egui::Align2::CENTER_TOP,
                p.name,
                FontId::proportional(10.5),
                if resp.hovered() { CONTENT_HIGH } else { CONTENT_MED },
            );

            if !compact {
                let readout_y = knob_top + knob_size.outer_diameter() + 20.0;
                if readout_y + 10.0 <= body_r.bottom() {
                    let state_txt = if p.value_text.is_empty() {
                        if active { "On" } else { "Off" }
                    } else {
                        &p.value_text
                    };
                    painter.text(
                        Pos2::new(x0 + col_w * 0.5, readout_y),
                        egui::Align2::CENTER_TOP,
                        state_txt,
                        FontId::proportional(9.5),
                        if resp.hovered() {
                            accent
                        } else if active {
                            CONTENT_MED
                        } else {
                            CONTENT_LOW
                        },
                    );
                }
            }

            on_resp(col_i, &resp);
            continue;
        }

        let mut val_norm = p.value_norm;
        let (resp, changed) = maschine_knob_at(
            ui,
            (id_salt, col_i, p.index),
            Pos2::new(x0, knob_top),
            col_w,
            knob_size,
            &mut val_norm,
            p.default_norm,
            p.name,
            &p.value_text,
            p.bipolar,
            accent,
        );

        if changed {
            on_change(p.index, val_norm);
        }

        // Formatted value readout below knob label (when height permits)
        if !compact {
            let readout_y = knob_top + knob_size.outer_diameter() + 20.0;
            if readout_y + 10.0 <= body_r.bottom() {
                painter.text(
                    Pos2::new(x0 + col_w * 0.5, readout_y),
                    egui::Align2::CENTER_TOP,
                    &p.value_text,
                    FontId::proportional(9.5),
                    if resp.hovered() || resp.dragged() {
                        accent
                    } else {
                        CONTENT_LOW
                    },
                );
            }
        }

        on_resp(col_i, &resp);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PaAssignSubTab {
    Macro,
    MidiCc,
    HostAuto,
}

impl PaAssignSubTab {
    const ALL: [(Self, &'static str); 3] = [
        (Self::Macro, "Macro"),
        (Self::MidiCc, "MIDI CC"),
        (Self::HostAuto, "Host Auto"),
    ];
}

fn render_expanded_assignment_strip(
    ui: &mut egui::Ui,
    project: &mut ForageProject,
    rect: Rect,
    accent: Color32,
) {
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, SURFACE_00);
    painter.hline(rect.x_range(), rect.top(), Stroke::new(1.0, BLACK));

    let tab_mem_id = egui::Id::NULL.with("pa_assign_subtab");
    let mut selected_tab = ui
        .ctx()
        .data(|d| d.get_temp::<PaAssignSubTab>(tab_mem_id))
        .unwrap_or(PaAssignSubTab::Macro);

    let cy = rect.center().y;
    let mut x = rect.left() + 20.0;
    for (tab, lbl) in PaAssignSubTab::ALL {
        let br = Rect::from_center_size(Pos2::new(x + 34.0, cy), Vec2::new(68.0, 22.0));
        let resp = ui.interact(br, ui.make_persistent_id(("pa_assign_tab", lbl)), Sense::click());
        if resp.clicked() {
            selected_tab = tab;
        }
        let active = selected_tab == tab;
        painter.rect_filled(br, 2.0, if active { SURFACE_02 } else { SURFACE_01 });
        painter.rect_stroke(
            br,
            2.0,
            Stroke::new(1.0, if active { accent } else { BORDER_LOW }),
            StrokeKind::Inside,
        );
        if resp.hovered() && !active {
            painter.rect_filled(br, 2.0, STATE_HOVERED);
        }
        painter.text(
            br.center(),
            egui::Align2::CENTER_CENTER,
            lbl,
            FontId::proportional(10.5),
            if active { accent } else { CONTENT_MED },
        );
        x += 76.0;
    }
    ui.ctx()
        .data_mut(|d| d.insert_temp(tab_mem_id, selected_tab));

    let target_name = match project.data.slot_scope {
        SlotScope::Master => "Master".to_string(),
        SlotScope::Group => project.active_group().name.clone(),
        SlotScope::Sound => project.active_sound().name.clone(),
    };
    let slot_summary = if project.data.chain_area_mode == ChainAreaMode::Channel {
        let sub_name = match project.data.channel_sub_page {
            ChannelSubPage::Input => "Input",
            ChannelSubPage::Output => "Output",
            ChannelSubPage::Groove => "Groove",
            ChannelSubPage::Macro => "Macro",
        };
        format!("Channel: {sub_name}  |  Page 1/1")
    } else {
        let slots = project.active_slots();
        if slots.is_empty() {
            "No Plug-in  |  Page 0/0".to_string()
        } else {
            let slot_idx = project.data.active_slot_idx.min(slots.len() - 1);
            let slot_name = slots[slot_idx].plugin.short_name();
            let pages = slots[slot_idx].plugin.param_page_count(8).max(1);
            let page = (project.data.active_param_page.min(pages - 1)) + 1;
            format!("{slot_name}  |  Page {page}/{pages}")
        }
    };

    let learn_id = egui::Id::NULL.with("pa_assign_midi_learn");
    let auto_id = egui::Id::NULL.with("pa_assign_host_auto");
    let cc_learn = ui.ctx().data(|d| d.get_temp::<bool>(learn_id)).unwrap_or(false);
    let auto_armed = ui.ctx().data(|d| d.get_temp::<bool>(auto_id)).unwrap_or(false);

    let (detail_text, action_label, action_active) = match selected_tab {
        PaAssignSubTab::Macro => {
            let macro_count = match project.data.slot_scope {
                SlotScope::Master => project.data.master_macros.len(),
                SlotScope::Group => project.active_group().macros.len(),
                SlotScope::Sound => project.active_sound().macros.len(),
            };
            (
                format!("{target_name}  >  {slot_summary}  ({macro_count}/8 Macros)"),
                "Macro Pages",
                project.data.chain_area_mode == ChainAreaMode::Channel
                    && project.data.channel_sub_page == ChannelSubPage::Macro,
            )
        }
        PaAssignSubTab::MidiCc => {
            let cc_base =
                (project.data.active_slot_idx * 8 + project.data.active_param_page * 8 + 16).min(119);
            (
                format!(
                    "{target_name}  >  {slot_summary}  |  Assign: CC #{cc_base}-#{}",
                    (cc_base + 7).min(127)
                ),
                if cc_learn { "Learning CC" } else { "MIDI Learn" },
                cc_learn,
            )
        }
        PaAssignSubTab::HostAuto => (
            format!(
                "{target_name}  >  {slot_summary}  |  Auto ID: S{}:P{}",
                project.data.active_sound_idx + 1,
                project.data.active_slot_idx + 1
            ),
            if auto_armed { "Auto Armed" } else { "Host Auto" },
            auto_armed,
        ),
    };

    let btn_w = 88.0;
    let btn_r = Rect::from_center_size(
        Pos2::new(rect.right() - 16.0 - btn_w * 0.5, cy),
        Vec2::new(btn_w, 22.0),
    );
    if btn_r.left() > x + 8.0 {
        let act_resp = ui.interact(
            btn_r,
            ui.make_persistent_id(("pa_assign_action", selected_tab as u8)),
            Sense::click(),
        );
        painter.rect_filled(
            btn_r,
            2.0,
            if action_active || act_resp.hovered() {
                SURFACE_02
            } else {
                SURFACE_01
            },
        );
        painter.rect_stroke(
            btn_r,
            2.0,
            Stroke::new(1.0, if action_active { accent } else { BORDER_LOW }),
            StrokeKind::Inside,
        );
        painter.text(
            btn_r.center(),
            egui::Align2::CENTER_CENTER,
            action_label,
            FontId::proportional(10.0),
            if action_active {
                accent
            } else if act_resp.hovered() {
                CONTENT_HIGH
            } else {
                CONTENT_MED
            },
        );
        if act_resp.clicked() {
            match selected_tab {
                PaAssignSubTab::Macro => {
                    project.data.chain_area_mode = ChainAreaMode::Channel;
                    project.data.channel_sub_page = ChannelSubPage::Macro;
                }
                PaAssignSubTab::MidiCc => {
                    ui.ctx().data_mut(|d| d.insert_temp(learn_id, !cc_learn));
                }
                PaAssignSubTab::HostAuto => {
                    ui.ctx().data_mut(|d| d.insert_temp(auto_id, !auto_armed));
                }
            }
        }

        let info_right = btn_r.left() - 12.0;
        if info_right > x + 40.0 {
            painter.text(
                Pos2::new(info_right, cy),
                egui::Align2::RIGHT_CENTER,
                detail_text,
                FontId::proportional(10.0),
                CONTENT_MED,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run_headless(size: Vec2, f: impl FnMut(&mut egui::Ui)) {
        let ctx = egui::Context::default();
        let mut raw = egui::RawInput::default();
        raw.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, size));
        let mut out = ctx.run_ui(raw, f);
        out.textures_delta.clear();
    }

    #[test]
    fn ideas_and_arranger_song_panel_render_headless() {
        let mut project = ForageProject::default();
        project.add_section(1);
        project.add_section(2);
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(1100.0, 260.0));

        project.data.song_view_mode = SongViewMode::Ideas;
        run_headless(rect.size(), |ui| {
            render_song_panel(ui, &mut project, rect, 16.0);
        });

        project.data.song_view_mode = SongViewMode::Arranger;
        run_headless(rect.size(), |ui| {
            render_song_panel(ui, &mut project, rect, 16.0);
        });
    }

    #[test]
    fn parameter_area_renders_at_140_192_and_82_without_panic() {
        let mut project = ForageProject::default();
        for height in [PARAM_AREA_H_NORMAL, PARAM_AREA_H_MAX, SLOT_STRIP_H] {
            let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(1100.0, height));

            // Plugin mode on populated Sound 5 (FreqShifter -> Reflex -> EQ) and empty Sound 1
            project.data.chain_area_mode = ChainAreaMode::Plugin;
            project.data.slot_scope = SlotScope::Sound;
            project.data.active_sound_idx = 4;
            run_headless(rect.size(), |ui| {
                let _ = render_slot_strip(ui, &mut project, rect);
            });
            project.data.active_sound_idx = 0;
            run_headless(rect.size(), |ui| {
                let _ = render_slot_strip(ui, &mut project, rect);
            });

            // Channel mode across Input / Output / Groove / Macro and Master/Group/Sound
            project.data.chain_area_mode = ChainAreaMode::Channel;
            for scope in [SlotScope::Master, SlotScope::Group, SlotScope::Sound] {
                project.data.slot_scope = scope;
                for page in [
                    ChannelSubPage::Input,
                    ChannelSubPage::Output,
                    ChannelSubPage::Groove,
                    ChannelSubPage::Macro,
                ] {
                    project.data.channel_sub_page = page;
                    run_headless(rect.size(), |ui| {
                        let _ = render_slot_strip(ui, &mut project, rect);
                    });
                }
            }
        }
    }

    fn collect_text_shapes_with_clip(
        shape: &egui::Shape,
        clip_rect: Rect,
        out: &mut Vec<(String, Pos2, Color32, Rect)>,
    ) {
        match shape {
            egui::Shape::Text(ts) => {
                out.push((
                    ts.galley.text().to_string(),
                    ts.pos,
                    ts.fallback_color,
                    clip_rect,
                ));
            }
            egui::Shape::Vec(items) => {
                for item in items {
                    collect_text_shapes_with_clip(item, clip_rect, out);
                }
            }
            _ => {}
        }
    }

    fn has_circle_shape(shape: &egui::Shape) -> bool {
        match shape {
            egui::Shape::Circle(_) => true,
            egui::Shape::Vec(items) => items.iter().any(has_circle_shape),
            _ => false,
        }
    }

    #[test]
    fn parameter_area_slot_stack_shows_plus_button_and_white_title_at_140() {
        let mut project = ForageProject::default();
        project.data.chain_area_mode = ChainAreaMode::Plugin;
        project.data.slot_scope = SlotScope::Sound;
        project.data.active_sound_idx = 4; // Sound 5: Freq Shifter, Reflex, EQ

        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(1100.0, PARAM_AREA_H_NORMAL));
        let ctx = egui::Context::default();
        let mut raw = egui::RawInput::default();
        raw.screen_rect = Some(rect);
        let mut out = ctx.run_ui(raw, |ui| {
            let _ = render_slot_strip(ui, &mut project, rect);
        });

        let mut texts = Vec::new();
        for cs in &out.shapes {
            collect_text_shapes_with_clip(&cs.shape, cs.clip_rect, &mut texts);
        }
        out.textures_delta.clear();

        // Entity title ('Sound 5') must use CONTENT_HIGH (white)
        let title_col = texts
            .iter()
            .find(|(s, _, _, _)| s == "Sound 5")
            .map(|(_, _, c, _)| *c)
            .expect("Sound 5 header must be painted");
        assert_eq!(title_col, CONTENT_HIGH);

        // Also check Group title uses CONTENT_HIGH
        project.data.slot_scope = SlotScope::Group;
        let mut raw_g = egui::RawInput::default();
        raw_g.screen_rect = Some(rect);
        let mut out_g = ctx.run_ui(raw_g, |ui| {
            let _ = render_slot_strip(ui, &mut project, rect);
        });
        let mut texts_g = Vec::new();
        for cs in &out_g.shapes {
            collect_text_shapes_with_clip(&cs.shape, cs.clip_rect, &mut texts_g);
        }
        out_g.textures_delta.clear();
        let g_title_col = texts_g
            .iter()
            .find(|(s, _, _, _)| s == &project.active_group().name)
            .map(|(_, _, c, _)| *c)
            .expect("Group header must be painted");
        assert_eq!(g_title_col, CONTENT_HIGH);

        // Verify all 3 slot rows AND the '+' button rect fit inside 140px slot stack without clipping
        let eq_row_clip = out
            .shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Text(ts) if ts.galley.text() == "EQ" => Some(cs.clip_rect),
                _ => None,
            })
            .expect("EQ slot must be rendered");

        // Locate the '+' button rect painted directly below EQ row (`row_h=20`, `add_h=18`)
        let add_btn_clip = out
            .shapes
            .iter()
            .find_map(|cs| {
                let r = cs.clip_rect;
                if r.top() >= eq_row_clip.bottom()
                    && (r.height() - 18.0).abs() < 0.5
                    && r.width() > 80.0
                    && r.right() <= SOUND_COL_WIDTH + 34.0
                {
                    Some(r)
                } else {
                    None
                }
            })
            .expect("'+' add slot button must be painted below EQ row");
        assert!(
            add_btn_clip.bottom() <= rect.bottom() - 2.0,
            "'+' button bottom ({}) must fit within 140px parameter area ({})",
            add_btn_clip.bottom(),
            rect.bottom() - 2.0
        );
    }

    #[test]
    fn parameter_area_toggle_param_renders_toggle_not_knob_and_toggles() {
        let params = vec![SlotParamDesc {
            index: 0,
            name: "Invert",
            section: "SHIFT",
            value_norm: 0.0,
            default_norm: 1.0,
            value_text: "Off".into(),
            bipolar: false,
            is_toggle: true,
        }];
        let body_r = Rect::from_min_size(Pos2::ZERO, Vec2::new(200.0, 109.0));
        let ctx = egui::Context::default();
        let mut raw = egui::RawInput::default();
        raw.screen_rect = Some(body_r);

        let mut toggled_to: Option<f32> = None;
        let mut out = ctx.run_ui(raw, |ui| {
            render_param_columns_grid(ui, body_r, "test_tgl", &params, KNOB_ORANGE, false, |_, v| {
                toggled_to = Some(v);
            });
        });

        // Verify no rotary knob circle shapes are emitted for Invert toggle
        let any_circle = out
            .shapes
            .iter()
            .any(|cs| cs.clip_rect.intersects(body_r) && has_circle_shape(&cs.shape));
        assert!(!any_circle, "is_toggle must not draw a rotary knob circle");

        let mut texts = Vec::new();
        for cs in &out.shapes {
            collect_text_shapes_with_clip(&cs.shape, cs.clip_rect, &mut texts);
        }
        out.textures_delta.clear();
        assert!(texts.iter().any(|(s, _, _, _)| s == "Invert"));
        assert!(texts.iter().any(|(s, _, _, _)| s == "Off"));
        assert!(toggled_to.is_none());

        // Simulate click inside the toggle cell to verify 0.0 -> 1.0 toggle callback
        let click_pos = Pos2::new(55.0, 45.0);
        let mut click_raw = egui::RawInput::default();
        click_raw.screen_rect = Some(body_r);
        click_raw.events = vec![
            egui::Event::PointerMoved(click_pos),
            egui::Event::PointerButton {
                pos: click_pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
            egui::Event::PointerButton {
                pos: click_pos,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            },
        ];
        let mut out2 = ctx.run_ui(click_raw, |ui| {
            render_param_columns_grid(ui, body_r, "test_tgl", &params, KNOB_ORANGE, false, |_, v| {
                toggled_to = Some(v);
            });
        });
        out2.textures_delta.clear();
        assert_eq!(toggled_to, Some(1.0));
    }

    #[test]
    fn expanded_assignment_strip_has_no_placeholder_and_persists_subtab() {
        let mut project = ForageProject::default();
        project.data.chain_area_mode = ChainAreaMode::Plugin;
        project.data.slot_scope = SlotScope::Sound;
        project.data.active_sound_idx = 4; // Sound 5 -> Freq Shifter

        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(1100.0, PARAM_AREA_H_MAX));
        let ctx = egui::Context::default();
        let mut raw = egui::RawInput::default();
        raw.screen_rect = Some(rect);
        let mut out = ctx.run_ui(raw, |ui| {
            let _ = render_slot_strip(ui, &mut project, rect);
        });

        let mut texts = Vec::new();
        for cs in &out.shapes {
            collect_text_shapes_with_clip(&cs.shape, cs.clip_rect, &mut texts);
        }
        out.textures_delta.clear();

        assert!(
            !texts
                .iter()
                .any(|(s, _, _, _)| s.contains("192px Expanded Assignment View")),
            "placeholder text must be removed"
        );
        assert!(texts.iter().any(|(s, _, _, _)| s == "Macro"));
        assert!(texts.iter().any(|(s, _, _, _)| s == "MIDI CC"));
        assert!(texts.iter().any(|(s, _, _, _)| s == "Host Auto"));
        assert!(texts
            .iter()
            .any(|(s, _, _, _)| s.contains("Sound 5") && s.contains("Page 1/1")));

        // Click 'MIDI CC' tab and verify pa_assign_subtab persists in ctx memory
        let midi_pos = texts
            .iter()
            .find(|(s, _, _, _)| s == "MIDI CC")
            .map(|(_, p, _, _)| *p)
            .unwrap();
        let mut click_raw = egui::RawInput::default();
        click_raw.screen_rect = Some(rect);
        click_raw.events = vec![
            egui::Event::PointerMoved(midi_pos),
            egui::Event::PointerButton {
                pos: midi_pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
            egui::Event::PointerButton {
                pos: midi_pos,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            },
        ];
        let mut out2 = ctx.run_ui(click_raw, |ui| {
            let _ = render_slot_strip(ui, &mut project, rect);
        });
        let mut texts2 = Vec::new();
        for cs in &out2.shapes {
            collect_text_shapes_with_clip(&cs.shape, cs.clip_rect, &mut texts2);
        }
        out2.textures_delta.clear();

        let persisted = ctx.data(|d| d.get_temp::<PaAssignSubTab>(egui::Id::NULL.with("pa_assign_subtab")));
        assert_eq!(persisted, Some(PaAssignSubTab::MidiCc));
        assert!(texts2.iter().any(|(s, _, _, _)| s.contains("Assign: CC #")));
    }
}
