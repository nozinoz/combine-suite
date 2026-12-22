//! Lower Group/Pattern Panel (`PAT-002..PAT-007`) & Sampling Editor:
//! - Left `32px` Rail (`DrumGrid`, `KeyboardRoll`, separator, `Sampling`, Mod toggle + Expand chevron)
//! - Left `163px` Group Sound Column (`SURFACE_05`, `Group A1` header + context menu + 16-color swatch picker,
//!   Prehear + `PadList`/`PadMatrix` toggle, `24px` Sound rows `1..16` with `4px` `m_pBite` bar,
//!   `2x16px` live mini stereo meter, `4px` bank separators, integrated `5..1` piano strip,
//!   and interactive `4x4` Maschine Pad Matrix)
//! - Pattern Editor (`39px` header with Pattern `+`/menu, `Start`/`Length`, `DragAudio`/`DragMidi`,
//!   `PE_HNDL_PatternEnd` + `PE_SHADE_END`, `DrumGrid`/`KeyboardRoll` with note resize + tools,
//!   `7px` `PE_Splitter_1px`, footer tools + multi-lane Modulation editor)
//! - Sampling Editor (`Record | Edit | Slice | Zone` with waveform zoom/scroll, trim markers,
//!   non-destructive DSP tools, transient/grid slicing + `Apply to Group`, and `ZoneEditor` key x vel map).

use combine_synth::dsp::midi_note_name;
use combine_synth::forage_audio::bounce_project_wav;
use combine_synth::model::{
    apply_sample_edit, write_pattern_midi_file, ColorTarget, ForageProject, GroupLeftMode,
    NoteEvent, Pattern, PatternEditMode, PatternEditorMode, PatternTool, QuantizeGrid,
    SampleEditOp, SamplingTab, SOUNDS_PER_GROUP,
};
use combine_synth::sample_bank::{
    SampleBank, SampleBuffer, SampleEditStack, ZoneEntry, AUDIO_EXTENSIONS,
};
use combine_synth::sequencer::write_wav_pcm16_stereo;
use combine_synth::theme::*;
use crate::ui::widgets::{paint_icon, IconKind};
use eframe::egui::{self, Color32, CursorIcon, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

pub enum PatternAction {
    None,
    TriggerSound(usize, u8),
}

// ---------------------------------------------------------------------------
// Transient UI State (persisted in egui Context temp memory)
// ---------------------------------------------------------------------------

struct SamplingCaches {
    bank: SampleBank,
    stacks: HashMap<(usize, usize), SampleEditStack>,
}

impl Default for SamplingCaches {
    fn default() -> Self {
        Self {
            bank: SampleBank::new(),
            stacks: HashMap::new(),
        }
    }
}

#[derive(Clone)]
struct PatternUiState {
    show_mod_lane: bool,
    mod_expanded: bool,
    mod_lane_h: f32,
    show_grid_lines: bool,
    renaming_group: bool,
    group_rename_buf: String,
    renaming_sound: Option<usize>,
    sound_rename_buf: String,
    resizing_note_idx: Option<usize>,
    status_msg: Option<(String, f64)>,
    last_midi_export_path: Option<PathBuf>,
    last_wav_export_path: Option<PathBuf>,
    caches: Arc<Mutex<SamplingCaches>>,
    sample_zoom: f32,
    sample_scroll: f32,
    trim_start_norm: f32,
    trim_end_norm: f32,
    slice_grid_mode: bool,
    slice_sensitivity: f32,
    slice_grid_count: usize,
    selected_slice: Option<usize>,
    selected_zone_idx: usize,
    rec_armed: bool,
    rec_monitoring: bool,
    rec_source_idx: usize,
    rec_mode_sync: bool,
    rec_threshold_db: f32,
    rec_length_bars: f32,
    sound_meter_decay: [f32; SOUNDS_PER_GROUP],
    last_playhead_step: f32,
}

impl Default for PatternUiState {
    fn default() -> Self {
        Self {
            show_mod_lane: true,
            mod_expanded: false,
            mod_lane_h: 84.0,
            show_grid_lines: true,
            renaming_group: false,
            group_rename_buf: String::new(),
            renaming_sound: None,
            sound_rename_buf: String::new(),
            resizing_note_idx: None,
            status_msg: None,
            last_midi_export_path: None,
            last_wav_export_path: None,
            caches: Arc::new(Mutex::new(SamplingCaches::default())),
            sample_zoom: 1.0,
            sample_scroll: 0.0,
            trim_start_norm: 0.0,
            trim_end_norm: 1.0,
            slice_grid_mode: false,
            slice_sensitivity: 0.65,
            slice_grid_count: 8,
            selected_slice: None,
            selected_zone_idx: 0,
            rec_armed: false,
            rec_monitoring: false,
            rec_source_idx: 0,
            rec_mode_sync: true,
            rec_threshold_db: -24.0,
            rec_length_bars: 2.0,
            sound_meter_decay: [0.0; SOUNDS_PER_GROUP],
            last_playhead_step: -1.0,
        }
    }
}

impl PatternUiState {
    fn set_status(&mut self, ctx: &egui::Context, msg: impl Into<String>) {
        let now = ctx.input(|i| i.time);
        self.status_msg = Some((msg.into(), now + 4.5));
    }

    fn active_status(&mut self, ctx: &egui::Context) -> Option<&str> {
        let now = ctx.input(|i| i.time);
        if let Some((_, exp)) = self.status_msg {
            if now > exp {
                self.status_msg = None;
            }
        }
        self.status_msg.as_ref().map(|(m, _)| m.as_str())
    }
}

// ---------------------------------------------------------------------------
// Public Entry Point (Signature Preserved for mod.rs)
// ---------------------------------------------------------------------------

pub fn render_group_pattern_panel(
    ui: &mut egui::Ui,
    project: &mut ForageProject,
    rect: Rect,
    playhead_step: f32,
    pad_flash: &[f32; SOUNDS_PER_GROUP],
) -> PatternAction {
    let mut action = PatternAction::None;
    let state_id = ui.make_persistent_id("forage_pattern_ui_state_v2");
    let mut st: PatternUiState = ui
        .ctx()
        .data_mut(|d| d.get_temp_mut_or_insert_with(state_id, PatternUiState::default).clone());

    sync_legacy_mode_flags(project);
    update_sound_meter_telemetry(ui, project, &mut st, playhead_step, pad_flash);

    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, SURFACE_00);

    // Geometry: Left 32px Rail + 1px BLACK + 163px Group Sound Column + 1px BLACK + Right Pattern/Sampling Canvas
    let rail_w = MIXER_RAIL_W; // 32.0
    let snd_col_w = SOUND_COL_WIDTH; // 163.0
    let left_total_w = (rail_w + 1.0 + snd_col_w).min(rect.width() * 0.45);

    let rail_full = Rect::from_min_size(rect.min, Vec2::new(rail_w, rect.height()));
    let snd_full = Rect::from_min_size(
        Pos2::new(rail_full.right() + 1.0, rect.top()),
        Vec2::new((left_total_w - rail_w - 1.0).max(80.0), rect.height()),
    );
    let right_full = Rect::from_min_max(Pos2::new(snd_full.right() + 1.0, rect.top()), rect.max);

    painter.vline(rail_full.right(), rect.y_range(), Stroke::new(1.0, BLACK));
    painter.vline(snd_full.right(), rect.y_range(), Stroke::new(1.0, BLACK));

    let is_sampling = project.data.pattern_editor_mode == PatternEditorMode::Sampling;

    // Split upper Pattern Grid vs lower Modulation/Velocity Lane (`min-height: 61`, `7px` splitter)
    let mod_h = if !st.show_mod_lane || is_sampling {
        0.0
    } else {
        let base = if st.mod_expanded {
            st.mod_lane_h.max(128.0)
        } else {
            st.mod_lane_h
        };
        base.clamp(MOD_LANE_MIN_H, (rect.height() * 0.42).max(MOD_LANE_MIN_H))
    };
    let split_h = if st.show_mod_lane && !is_sampling {
        MOD_SPLITTER_H
    } else {
        0.0
    };
    let upper_h = (rect.height() - mod_h - split_h).max(140.0);

    let rail_upper = Rect::from_min_size(rail_full.min, Vec2::new(rail_w, upper_h));
    let snd_upper = Rect::from_min_size(snd_full.min, Vec2::new(snd_full.width(), upper_h));
    let right_upper = Rect::from_min_size(right_full.min, Vec2::new(right_full.width(), upper_h));

    // Left 32px Rail (Upper)
    render_left_rail_upper(ui, project, &mut st, rail_upper);

    // Left 163px Group Sound Column (Upper — or full height in Sampling mode so Sound 1..16 span cleanly)
    let snd_panel_rect = if is_sampling { snd_full } else { snd_upper };
    render_group_sound_column(ui, project, &mut st, snd_panel_rect, pad_flash, &mut action);

    if is_sampling {
        render_sampling_editor(ui, project, &mut st, right_full, &mut action);
    } else {
        // Upper Pattern Editor + Grid
        render_pattern_editor_upper(ui, project, &mut st, right_upper, playhead_step, &mut action);

        // 7px PE_Splitter_1px + Lower Modulation Lane
        if st.show_mod_lane {
            let split_y = upper_h + rect.top();
            let full_split_r = Rect::from_min_size(
                Pos2::new(rect.left(), split_y),
                Vec2::new(rect.width(), MOD_SPLITTER_H),
            );
            painter.rect_filled(full_split_r, 0.0, SURFACE_00);
            painter.hline(rect.x_range(), full_split_r.center().y, Stroke::new(1.0, BLACK));

            let split_resp = ui.interact(
                full_split_r,
                ui.make_persistent_id("pe_mod_splitter"),
                Sense::drag(),
            );
            if split_resp.hovered() || split_resp.dragged() {
                ui.ctx().set_cursor_icon(CursorIcon::ResizeVertical);
            }
            if split_resp.dragged() {
                st.mod_lane_h = (st.mod_lane_h - split_resp.drag_delta().y)
                    .clamp(MOD_LANE_MIN_H, rect.height() * 0.45);
                st.mod_expanded = st.mod_lane_h > 118.0;
            }

            let lower_top = full_split_r.bottom();
            let rail_lower = Rect::from_min_max(
                Pos2::new(rail_full.left(), lower_top),
                Pos2::new(rail_full.right(), rect.bottom()),
            );
            let snd_lower = Rect::from_min_max(
                Pos2::new(snd_full.left(), lower_top),
                Pos2::new(snd_full.right(), rect.bottom()),
            );
            let right_lower = Rect::from_min_max(
                Pos2::new(right_full.left(), lower_top),
                rect.max,
            );

            render_modulation_section(
                ui,
                project,
                &mut st,
                rail_lower,
                snd_lower,
                right_lower,
                playhead_step,
            );
        }
    }

    ui.ctx().data_mut(|d| d.insert_temp(state_id, st));
    action
}

fn sync_legacy_mode_flags(project: &mut ForageProject) {
    // Keep legacy `pattern_edit_mode` and `step_pencil_mode` coherent with Wave B/C fields
    if project.data.pattern_edit_mode == PatternEditMode::PadMatrix
        && project.data.group_left_mode == GroupLeftMode::PadList
    {
        project.data.group_left_mode = GroupLeftMode::PadMatrix;
    }
    project.data.step_pencil_mode = project.data.pattern_tool == PatternTool::Pencil;
}

fn update_sound_meter_telemetry(
    ui: &egui::Ui,
    project: &ForageProject,
    st: &mut PatternUiState,
    playhead_step: f32,
    pad_flash: &[f32; SOUNDS_PER_GROUP],
) {
    let dt = ui.input(|i| i.unstable_dt).clamp(0.005, 0.05);
    let pat = project.active_pattern();
    let total_steps = pat.total_steps(project.data.sig_num) as f32;
    let cur = playhead_step.rem_euclid(total_steps.max(16.0));
    let stepped = (cur - st.last_playhead_step).abs() > 0.01;
    st.last_playhead_step = cur;

    for s_idx in 0..SOUNDS_PER_GROUP {
        let mut target = pad_flash[s_idx].clamp(0.0, 1.0);
        if stepped {
            for n in &pat.notes {
                if n.sound_idx == s_idx && cur >= n.step && cur < n.step + n.len_steps.max(0.6) {
                    let vel = (n.velocity as f32 / 127.0).clamp(0.2, 1.0);
                    target = target.max(vel * 0.85);
                }
            }
        }
        let decayed = (st.sound_meter_decay[s_idx] - dt * 3.2).max(0.0);
        st.sound_meter_decay[s_idx] = decayed.max(target);
    }
}

// ---------------------------------------------------------------------------
// 1. Left 32px Rail (`SURFACE_00`, `LeftPanel.txt`)
// ---------------------------------------------------------------------------

fn render_left_rail_upper(
    ui: &mut egui::Ui,
    project: &mut ForageProject,
    st: &mut PatternUiState,
    rail_r: Rect,
) {
    let painter = ui.painter_at(rail_r);
    painter.rect_filled(rail_r, 0.0, SURFACE_00);

    let mode = project.data.pattern_editor_mode;
    let g_col = palette_color(project.active_group().color_idx);

    let drum_r = Rect::from_center_size(Pos2::new(rail_r.center().x, rail_r.top() + 19.0), Vec2::splat(24.0));
    let keys_r = Rect::from_center_size(Pos2::new(rail_r.center().x, rail_r.top() + 45.0), Vec2::splat(24.0));
    let sep_y = rail_r.top() + 62.0;
    let samp_r = Rect::from_center_size(Pos2::new(rail_r.center().x, rail_r.top() + 79.0), Vec2::splat(24.0));

    let drum_resp = ui
        .interact(drum_r, ui.make_persistent_id("rail_drum_grid"), Sense::click())
        .on_hover_text("Group / Drum Pattern Grid");
    if drum_resp.clicked() {
        project.data.pattern_editor_mode = PatternEditorMode::DrumGrid;
        if project.data.pattern_edit_mode == PatternEditMode::KeyboardRoll {
            project.data.pattern_edit_mode = PatternEditMode::GroupGrid;
        }
    }
    if mode == PatternEditorMode::DrumGrid {
        painter.rect_filled(drum_r, 2.0, STATE_ACTIVE);
    } else if drum_resp.hovered() {
        painter.rect_filled(drum_r, 2.0, STATE_HOVERED);
    }
    paint_icon(
        &painter,
        drum_r.center(),
        14.0,
        IconKind::PadMatrix4x4,
        if mode == PatternEditorMode::DrumGrid {
            CONTENT_HIGH
        } else {
            CONTENT_SUB
        },
    );

    let keys_resp = ui
        .interact(keys_r, ui.make_persistent_id("rail_kb_roll"), Sense::click())
        .on_hover_text("Keyboard Piano Roll (C1..C5)");
    if keys_resp.clicked() {
        project.data.pattern_editor_mode = PatternEditorMode::KeyboardRoll;
        project.data.pattern_edit_mode = PatternEditMode::KeyboardRoll;
    }
    if mode == PatternEditorMode::KeyboardRoll {
        painter.rect_filled(keys_r, 2.0, STATE_ACTIVE);
    } else if keys_resp.hovered() {
        painter.rect_filled(keys_r, 2.0, STATE_HOVERED);
    }
    paint_icon(
        &painter,
        keys_r.center(),
        14.5,
        IconKind::PianoKeys,
        if mode == PatternEditorMode::KeyboardRoll {
            CONTENT_HIGH
        } else {
            CONTENT_SUB
        },
    );

    // Etched separator between Pattern Editors and Sampling Editor
    painter.hline(
        (rail_r.left() + 6.0)..=(rail_r.right() - 6.0),
        sep_y,
        Stroke::new(1.0, BORDER_SUB),
    );

    let samp_resp = ui
        .interact(samp_r, ui.make_persistent_id("rail_sampling"), Sense::click())
        .on_hover_text("Sampling Editor (Record | Edit | Slice | Zone)");
    if samp_resp.clicked() {
        project.data.pattern_editor_mode = PatternEditorMode::Sampling;
    }
    if mode == PatternEditorMode::Sampling {
        painter.rect_filled(samp_r, 2.0, STATE_ACTIVE);
    } else if samp_resp.hovered() {
        painter.rect_filled(samp_r, 2.0, STATE_HOVERED);
    }
    paint_icon(
        &painter,
        samp_r.center(),
        14.5,
        IconKind::SamplingWave,
        if mode == PatternEditorMode::Sampling {
            g_col
        } else {
            CONTENT_SUB
        },
    );

    // Bottom of upper rail: Modulation lane toggle + Expand chevron
    if rail_r.height() > 130.0 {
        let mod_btn_r = Rect::from_center_size(
            Pos2::new(rail_r.center().x, rail_r.bottom() - 34.0),
            Vec2::splat(22.0),
        );
        let mod_resp = ui
            .interact(mod_btn_r, ui.make_persistent_id("rail_mod_toggle"), Sense::click())
            .on_hover_text("Show / Hide Velocity & Modulation Lane");
        if mod_resp.clicked() {
            st.show_mod_lane = !st.show_mod_lane;
        }
        if st.show_mod_lane && mode != PatternEditorMode::Sampling {
            painter.rect_filled(mod_btn_r, 2.0, STATE_HOVERED);
        }
        paint_icon(
            &painter,
            mod_btn_r.center(),
            12.0,
            IconKind::ClockMacro,
            if st.show_mod_lane {
                CONTENT_HIGH
            } else {
                CONTENT_SUB
            },
        );

        let exp_r = Rect::from_center_size(
            Pos2::new(rail_r.center().x, rail_r.bottom() - 14.0),
            Vec2::splat(20.0),
        );
        let exp_resp = ui
            .interact(exp_r, ui.make_persistent_id("rail_expand_chevron"), Sense::click())
            .on_hover_text("Expand / Collapse Modulation Area");
        if exp_resp.clicked() {
            if !st.show_mod_lane {
                st.show_mod_lane = true;
                st.mod_expanded = true;
                st.mod_lane_h = 136.0;
            } else {
                st.mod_expanded = !st.mod_expanded;
                st.mod_lane_h = if st.mod_expanded { 136.0 } else { 84.0 };
            }
        }
        paint_icon(
            &painter,
            exp_r.center(),
            10.0,
            if st.mod_expanded {
                IconKind::ChevronDown
            } else {
                IconKind::ChevronUp
            },
            if exp_resp.hovered() {
                CONTENT_HIGH
            } else {
                CONTENT_MED
            },
        );
    }
}

// ---------------------------------------------------------------------------
// 2. Left 163px Group Sound Column (`SURFACE_05` `#212121`)
// ---------------------------------------------------------------------------

fn render_group_sound_column(
    ui: &mut egui::Ui,
    project: &mut ForageProject,
    st: &mut PatternUiState,
    snd_area: Rect,
    pad_flash: &[f32; SOUNDS_PER_GROUP],
    action: &mut PatternAction,
) {
    let painter = ui.painter_at(snd_area);
    painter.rect_filled(snd_area, 0.0, SURFACE_05);

    let gi = project.data.active_group_idx;
    let g_col = palette_color(project.active_group().color_idx);
    let g_name = project.active_group().name.clone();

    // Header (`39px` matching PatternEditor header)
    let hdr_r = Rect::from_min_size(snd_area.min, Vec2::new(snd_area.width(), PATTERN_HEADER_H));
    painter.rect_filled(hdr_r, 0.0, SURFACE_05);
    painter.hline(snd_area.x_range(), hdr_r.bottom(), Stroke::new(1.0, BLACK));

    let grp_drop_r = Rect::from_min_size(hdr_r.min, Vec2::new(hdr_r.width(), 20.0));
    if st.renaming_group {
        let edit_r = grp_drop_r.shrink2(Vec2::new(4.0, 2.0));
        let resp = ui.put(
            edit_r,
            egui::TextEdit::singleline(&mut st.group_rename_buf)
                .font(FontId::proportional(11.0))
                .desired_width(edit_r.width()),
        );
        if resp.lost_focus() || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            let new_name = st.group_rename_buf.trim().to_string();
            if !new_name.is_empty() {
                project.apply_tx("Rename Group", |d| {
                    if let Some(g) = d.groups.get_mut(gi) {
                        g.name = new_name;
                    }
                });
            }
            st.renaming_group = false;
        }
    } else {
        let grp_drop_resp = ui.interact(
            grp_drop_r,
            ui.make_persistent_id("pat_grp_drop"),
            Sense::click(),
        );
        if grp_drop_resp.hovered() {
            painter.rect_filled(grp_drop_r, 0.0, STATE_HOVERED);
        }
        painter.text(
            Pos2::new(hdr_r.left() + 8.0, hdr_r.top() + 11.0),
            egui::Align2::LEFT_CENTER,
            &g_name,
            FontId::proportional(11.5),
            g_col,
        );
        paint_icon(
            &painter,
            Pos2::new(hdr_r.right() - 11.0, hdr_r.top() + 11.0),
            7.0,
            IconKind::ChevronDown,
            CONTENT_MED,
        );

        let mut select_group_idx: Option<usize> = None;
        let mut add_new_group = false;
        let mut dup_group = false;
        let mut clear_group = false;
        let mut randomize_pat = false;
        let mut start_rename = false;
        let mut pick_color: Option<usize> = None;

        let grp_labels: Vec<(usize, String)> = project
            .data
            .groups
            .iter()
            .enumerate()
            .map(|(i, g)| (i, g.name.clone()))
            .collect();

        grp_drop_resp.context_menu(|ui| {
            ui.label(egui::RichText::new("Select Group").size(10.5).color(CONTENT_LOW));
            for (idx, gname) in &grp_labels {
                if ui
                    .selectable_label(project.data.active_group_idx == *idx, gname)
                    .clicked()
                {
                    select_group_idx = Some(*idx);
                    ui.close();
                }
            }
            if ui.button("+ New Group").clicked() {
                add_new_group = true;
                ui.close();
            }
            ui.separator();
            if ui.button("Duplicate Group").clicked() {
                dup_group = true;
                ui.close();
            }
            if ui.button("Clear Group Pattern").clicked() {
                clear_group = true;
                ui.close();
            }
            if ui.button("Randomize Active Pattern").clicked() {
                randomize_pat = true;
                ui.close();
            }
            if ui.button("Rename Group...").clicked() {
                start_rename = true;
                ui.close();
            }
            ui.separator();
            ui.label(egui::RichText::new("Group Color").size(10.5).color(CONTENT_LOW));
            if let Some(c) = render_color_swatch_picker(ui, project.active_group().color_idx) {
                pick_color = Some(c);
                ui.close();
            }
        });

        if grp_drop_resp.clicked() {
            egui::Popup::open_id(ui.ctx(), grp_drop_resp.id);
        }
        if let Some(idx) = select_group_idx {
            project.apply_tx("Select Group", |d| d.active_group_idx = idx);
        }
        if add_new_group {
            project.add_group();
        }
        if dup_group {
            duplicate_active_group(project);
        }
        if clear_group {
            project.clear_pattern();
        }
        if randomize_pat {
            randomize_active_pattern(project);
        }
        if start_rename {
            st.renaming_group = true;
            st.group_rename_buf = g_name;
        }
        if let Some(c) = pick_color {
            project.set_color(ColorTarget::Group(gi), c);
        }
    }

    // Sub-header row: [Speaker Prehear] + [4x4 Pad Matrix Toggle]
    let spk_r = Rect::from_center_size(
        Pos2::new(hdr_r.left() + 14.0, hdr_r.bottom() - 9.5),
        Vec2::splat(16.0),
    );
    let spk_resp = ui
        .interact(spk_r, ui.make_persistent_id("pat_prehear"), Sense::click())
        .on_hover_text("Prehear Active Sound");
    paint_icon(
        &painter,
        spk_r.center(),
        10.5,
        IconKind::Speaker(false),
        if spk_resp.hovered() {
            CONTENT_HIGH
        } else {
            CONTENT_MED
        },
    );
    if spk_resp.clicked() {
        let s_idx = project.data.active_sound_idx;
        let base_note = project.active_sound().base_note;
        *action = PatternAction::TriggerSound(s_idx, base_note);
    }

    let pad_btn_r = Rect::from_center_size(
        Pos2::new(hdr_r.left() + 34.0, hdr_r.bottom() - 9.5),
        Vec2::splat(16.0),
    );
    let is_pad_mtx = project.data.group_left_mode == GroupLeftMode::PadMatrix;
    let pad_resp = ui
        .interact(pad_btn_r, ui.make_persistent_id("pat_mode_pad"), Sense::click())
        .on_hover_text("Toggle Sound List / 4x4 Pad Matrix");
    if pad_resp.clicked() {
        let next_left = if is_pad_mtx {
            GroupLeftMode::PadList
        } else {
            GroupLeftMode::PadMatrix
        };
        project.data.group_left_mode = next_left;
        project.data.pattern_edit_mode = match (next_left, project.data.pattern_editor_mode) {
            (GroupLeftMode::PadMatrix, _) => PatternEditMode::PadMatrix,
            (GroupLeftMode::PadList, PatternEditorMode::KeyboardRoll) => {
                PatternEditMode::KeyboardRoll
            }
            _ => PatternEditMode::GroupGrid,
        };
    }
    if is_pad_mtx {
        painter.rect_filled(pad_btn_r, 1.5, STATE_ACTIVE);
    }
    paint_icon(
        &painter,
        pad_btn_r.center(),
        11.0,
        IconKind::PadMatrix4x4,
        if is_pad_mtx {
            CONTENT_HIGH
        } else if pad_resp.hovered() {
            CONTENT_MED
        } else {
            CONTENT_SUB
        },
    );

    let list_area = Rect::from_min_max(Pos2::new(snd_area.left(), hdr_r.bottom() + 1.0), snd_area.max);
    let show_kb_strip = project.data.pattern_editor_mode == PatternEditorMode::KeyboardRoll
        && project.data.group_left_mode == GroupLeftMode::PadList;

    if project.data.group_left_mode == GroupLeftMode::PadMatrix {
        render_pad_matrix(ui, project, list_area, pad_flash, action);
        return;
    }

    // Align Sound 1..16 + bank separators cleanly so the integrated `5..1` piano strip
    // shares the exact top and bottom of Sounds 1..16 (never extending below Sound 16!).
    let geom = SoundListGeometry::compute(list_area);
    let aligned_h = geom.total_height();
    let kb_strip_w = if show_kb_strip { 20.0 } else { 0.0 };
    let rows_area = Rect::from_min_size(
        list_area.min,
        Vec2::new((list_area.width() - kb_strip_w).max(60.0), aligned_h),
    );

    let active_s = project.data.active_sound_idx;
    for s_idx in 0..SOUNDS_PER_GROUP {
        let y0 = geom.row_top(s_idx);
        let row_r = Rect::from_min_size(
            Pos2::new(rows_area.left(), y0),
            Vec2::new(rows_area.width(), geom.row_h),
        );

        let snd = &project.active_group().sounds[s_idx];
        let snd_name = snd.name.clone();
        let s_col = palette_color(snd.color_idx);
        let s_muted_col = palette_muted(snd.color_idx);
        let has_content = snd.sample_path.is_some() || !snd.slots.is_empty();
        let is_muted = snd.mute;
        let is_solo = snd.solo;
        let choke_grp = snd.choke_group;
        let base_note = snd.base_note;
        let is_sel = active_s == s_idx;
        let flash = pad_flash[s_idx].clamp(0.0, 1.0);

        if st.renaming_sound == Some(s_idx) {
            let edit_r = Rect::from_min_max(
                Pos2::new(row_r.left() + 27.0, row_r.top() + 1.0),
                Pos2::new(row_r.right() - 8.0, row_r.bottom() - 1.0),
            );
            let er = ui.put(
                edit_r,
                egui::TextEdit::singleline(&mut st.sound_rename_buf)
                    .font(FontId::proportional(geom.font_size))
                    .desired_width(edit_r.width()),
            );
            if er.lost_focus() || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                let new_name = st.sound_rename_buf.trim().to_string();
                if !new_name.is_empty() {
                    project.apply_tx("Rename Sound", |d| {
                        if let Some(s) = d.groups.get_mut(gi).and_then(|g| g.sounds.get_mut(s_idx)) {
                            s.name = new_name;
                        }
                    });
                }
                st.renaming_sound = None;
            }
        } else {
            let resp = ui.interact(row_r, ui.make_persistent_id(("snd_row", s_idx)), Sense::click());

            // Row background
            if is_sel {
                painter.rect_filled(row_r, 0.0, SURFACE_ROW_SEL); // #282828
            } else if resp.hovered() {
                painter.rect_filled(row_r, 0.0, Color32::from_rgb(0x25, 0x25, 0x25));
            } else {
                painter.rect_filled(row_r, 0.0, SURFACE_05); // #212121
            }

            // [1..16 number box] (`22px`)
            let num_r = Rect::from_min_size(row_r.min, Vec2::new(22.0, geom.row_h));
            if flash > 0.05 {
                painter.rect_filled(num_r, 0.0, s_col);
                painter.rect_filled(row_r, 0.0, with_alpha(s_col, (flash * 45.0) as u8));
            } else if is_sel {
                painter.rect_filled(num_r, 0.0, s_col);
            }
            painter.text(
                num_r.center(),
                egui::Align2::CENTER_CENTER,
                format!("{}", s_idx + 1),
                FontId::proportional(geom.font_size.min(10.0)),
                if is_sel || flash > 0.3 {
                    CONTENT_DARK
                } else {
                    Color32::from_rgb(0x8A, 0x8A, 0x8A)
                },
            );

            // `4px` colored `m_pBite` bar right of number box
            let bite_r = Rect::from_min_size(
                Pos2::new(num_r.right(), row_r.top()),
                Vec2::new(4.0, geom.row_h),
            );
            let bite_col = if is_muted {
                CONTENT_SUB
            } else if is_sel || has_content {
                s_col
            } else {
                s_muted_col
            };
            painter.rect_filled(bite_r, 0.0, bite_col);

            // `2x16px` live mini stereo meter on right edge of Sound row
            let meter_h = (geom.row_h - 4.0).clamp(6.0, 16.0);
            let meter_r = Rect::from_min_size(
                Pos2::new(row_r.right() - 8.0, row_r.center().y - meter_h * 0.5),
                Vec2::new(5.0, meter_h),
            );
            draw_mini_stereo_meter(&painter, meter_r, st.sound_meter_decay[s_idx], is_muted);

            // Sound name (active white, loaded med, empty/unloaded subtly dimmed `#8A8A8A`)
            let name_col = if is_muted {
                CONTENT_SUB
            } else if is_sel {
                CONTENT_HIGH
            } else if has_content {
                CONTENT_MED
            } else {
                Color32::from_rgb(0x8A, 0x8A, 0x8A)
            };
            let name_clip = Rect::from_min_max(
                Pos2::new(bite_r.right() + 3.0, row_r.top()),
                Pos2::new(meter_r.left() - 2.0, row_r.bottom()),
            );
            ui.painter_at(name_clip).text(
                Pos2::new(bite_r.right() + 5.0, row_r.center().y),
                egui::Align2::LEFT_CENTER,
                &snd_name,
                FontId::proportional(geom.font_size),
                name_col,
            );
            if is_muted || is_solo {
                let badge = if is_solo { "S" } else { "M" };
                let badge_col = if is_solo { SEMANTIC_ORANGE } else { CONTENT_SUB };
                painter.text(
                    Pos2::new(meter_r.left() - 3.0, row_r.center().y),
                    egui::Align2::RIGHT_CENTER,
                    badge,
                    FontId::proportional(8.5),
                    badge_col,
                );
            }

            if resp.clicked() {
                project.data.active_sound_idx = s_idx;
                *action = PatternAction::TriggerSound(s_idx, base_note);
            }

            // Sound row context menu
            let mut do_prehear = false;
            let mut do_rename = false;
            let mut do_dup_next = false;
            let mut toggle_mute = false;
            let mut toggle_solo = false;
            let mut set_choke: Option<u8> = None;
            let mut clear_snd_notes = false;
            let mut set_snd_col: Option<usize> = None;

            resp.context_menu(|ui| {
                if ui.button("Prehear Sound").clicked() {
                    do_prehear = true;
                    ui.close();
                }
                if ui.button("Rename Sound...").clicked() {
                    do_rename = true;
                    ui.close();
                }
                if ui.button("Duplicate to Next Pad").clicked() {
                    do_dup_next = true;
                    ui.close();
                }
                ui.separator();
                if ui.checkbox(&mut is_muted.clone(), "Mute").clicked() {
                    toggle_mute = true;
                    ui.close();
                }
                if ui.checkbox(&mut is_solo.clone(), "Solo").clicked() {
                    toggle_solo = true;
                    ui.close();
                }
                ui.menu_button(
                    if choke_grp == 0 {
                        "Choke Group: Off".to_string()
                    } else {
                        format!("Choke Group: {choke_grp}")
                    },
                    |ui| {
                        for ch in 0..=8u8 {
                            let lbl = if ch == 0 {
                                "Off".to_string()
                            } else {
                                format!("Group {ch}")
                            };
                            if ui.selectable_label(choke_grp == ch, lbl).clicked() {
                                set_choke = Some(ch);
                                ui.close();
                            }
                        }
                    },
                );
                if ui.button("Clear Sound Notes").clicked() {
                    clear_snd_notes = true;
                    ui.close();
                }
                ui.separator();
                ui.label(egui::RichText::new("Sound Color").size(10.5).color(CONTENT_LOW));
                if let Some(c) = render_color_swatch_picker(ui, project.active_group().sounds[s_idx].color_idx) {
                    set_snd_col = Some(c);
                    ui.close();
                }
            });

            if do_prehear {
                project.data.active_sound_idx = s_idx;
                *action = PatternAction::TriggerSound(s_idx, base_note);
            }
            if do_rename {
                st.renaming_sound = Some(s_idx);
                st.sound_rename_buf = snd_name;
            }
            if do_dup_next {
                project.duplicate_sound(s_idx, (s_idx + 1) % SOUNDS_PER_GROUP);
            }
            if toggle_mute {
                project.apply_tx("Toggle Sound Mute", |d| {
                    if let Some(s) = d.groups.get_mut(gi).and_then(|g| g.sounds.get_mut(s_idx)) {
                        s.mute = !s.mute;
                    }
                });
            }
            if toggle_solo {
                project.apply_tx("Toggle Sound Solo", |d| {
                    if let Some(s) = d.groups.get_mut(gi).and_then(|g| g.sounds.get_mut(s_idx)) {
                        s.solo = !s.solo;
                    }
                });
            }
            if let Some(ch) = set_choke {
                project.set_sound_choke_group(s_idx, ch);
            }
            if clear_snd_notes {
                project.apply_tx("Clear Sound Notes", |d| {
                    let g = &mut d.groups[gi];
                    if let Some(pat) = g.patterns.get_mut(g.active_pattern_idx) {
                        pat.notes.retain(|n| n.sound_idx != s_idx);
                    }
                });
            }
            if let Some(c) = set_snd_col {
                project.set_color(
                    ColorTarget::Sound {
                        group_idx: gi,
                        sound_idx: s_idx,
                    },
                    c,
                );
            }
        }

        // Row bottom hairline or 4px bank separator after Sounds 4, 8, 12
        painter.hline(rows_area.x_range(), row_r.bottom(), Stroke::new(1.0, BLACK));
        if (s_idx + 1) % 4 == 0 && s_idx < SOUNDS_PER_GROUP - 1 {
            let sep_r = Rect::from_min_size(
                Pos2::new(rows_area.left(), row_r.bottom()),
                Vec2::new(rows_area.width(), geom.sep_h),
            );
            painter.rect_filled(sep_r, 0.0, SURFACE_DEEP);
            painter.hline(rows_area.x_range(), sep_r.bottom(), Stroke::new(1.0, BLACK));
        }
    }

    // Integrated `5, 4, 3, 2, 1` pad-bank / piano-ladder strip aligned inside the exact Sound 1..16 height
    if show_kb_strip {
        let kb_r = Rect::from_min_size(
            Pos2::new(rows_area.right(), rows_area.top()),
            Vec2::new(kb_strip_w, aligned_h),
        );
        painter.vline(kb_r.left(), kb_r.y_range(), Stroke::new(1.0, BLACK));
        let num_keys = 49usize; // C5 (84) down to C1 (36)
        let kh = kb_r.height() / num_keys as f32;
        let root_note = project.active_sound().base_note;

        for k in 0..num_keys {
            let midi = 84u8.saturating_sub(k as u8);
            let pc = midi % 12;
            let is_black = matches!(pc, 1 | 3 | 6 | 8 | 10);
            let is_root = midi == root_note;
            let kr = Rect::from_min_size(
                Pos2::new(kb_r.left() + 1.0, kb_r.top() + k as f32 * kh),
                Vec2::new(kb_r.width() - 1.0, kh),
            );
            let col = if is_root {
                g_col
            } else if is_black {
                Color32::from_rgb(0x1C, 0x1C, 0x1C)
            } else {
                Color32::from_rgb(0x86, 0x86, 0x86)
            };
            painter.rect_filled(kr, 0.0, col);
            painter.hline(kr.x_range(), kr.bottom(), Stroke::new(0.8, Color32::from_rgb(0x18, 0x18, 0x18)));
            if pc == 0 {
                let oct = (midi as i32 / 12) - 2; // C1..C5 -> 1..5
                painter.text(
                    Pos2::new(kr.left() + 3.0, kr.center().y),
                    egui::Align2::LEFT_CENTER,
                    format!("{oct}"),
                    FontId::proportional(7.5),
                    if is_root { CONTENT_DARK } else { Color32::from_rgb(0x28, 0x18, 0x0E) },
                );
                // Subtle amber/palette tick on octave C
                painter.rect_filled(
                    Rect::from_min_size(Pos2::new(kr.right() - 3.0, kr.top()), Vec2::new(3.0, kh)),
                    0.0,
                    g_col,
                );
            }
            let key_resp = ui.interact(kr, ui.make_persistent_id(("kb_strip", k)), Sense::click());
            if key_resp.clicked() {
                *action = PatternAction::TriggerSound(project.data.active_sound_idx, midi);
            }
        }
    }
}

#[derive(Clone, Copy)]
struct SoundListGeometry {
    top: f32,
    row_h: f32,
    sep_h: f32,
    font_size: f32,
}

impl SoundListGeometry {
    fn compute(area: Rect) -> Self {
        let sep_h = if area.height() > 300.0 {
            4.0
        } else if area.height() > 210.0 {
            2.0
        } else {
            1.0
        };
        let row_h = ((area.height() - sep_h * 3.0) / SOUNDS_PER_GROUP as f32)
            .clamp(10.0, SOUND_ROW_HEIGHT);
        let font_size = if row_h < 15.0 { 9.0 } else { 10.5 };
        Self {
            top: area.top(),
            row_h,
            sep_h,
            font_size,
        }
    }

    fn row_top(&self, s_idx: usize) -> f32 {
        let bank_seps = (s_idx / 4).min(3) as f32;
        self.top + s_idx as f32 * self.row_h + bank_seps * self.sep_h
    }

    fn total_height(&self) -> f32 {
        SOUNDS_PER_GROUP as f32 * self.row_h + 3.0 * self.sep_h
    }

    fn sound_at_y(&self, y: f32) -> usize {
        for i in 0..SOUNDS_PER_GROUP {
            let t = self.row_top(i);
            if y <= t + self.row_h + self.sep_h * 0.5 {
                return i;
            }
        }
        SOUNDS_PER_GROUP - 1
    }
}

fn draw_mini_stereo_meter(painter: &egui::Painter, rect: Rect, level: f32, muted: bool) {
    painter.rect_filled(rect, 0.5, SURFACE_DEEP);
    if muted || level <= 0.02 {
        return;
    }
    let norm = level.clamp(0.0, 1.0).powf(0.6);
    let bar_h = (rect.height() * norm).max(1.5);
    let col = if norm > 0.9 {
        SEMANTIC_RED
    } else if norm > 0.72 {
        SEMANTIC_ORANGE
    } else {
        Color32::from_rgb(0x4E, 0xD2, 0x62)
    };
    let l_r = Rect::from_min_max(
        Pos2::new(rect.left(), rect.bottom() - bar_h),
        Pos2::new(rect.left() + 2.0, rect.bottom()),
    );
    let r_r = Rect::from_min_max(
        Pos2::new(rect.right() - 2.0, rect.bottom() - bar_h),
        Pos2::new(rect.right(), rect.bottom()),
    );
    painter.rect_filled(l_r, 0.0, col);
    painter.rect_filled(r_r, 0.0, col);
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
    let gap = 3.5;
    let pw = ((pad_area.width() - gap * 3.0) / 4.0).max(16.0);
    let ph = ((pad_area.height() - gap * 3.0).min(pw * 4.2) / 4.0).max(16.0);
    let gi = project.data.active_group_idx;

    for row in 0..4 {
        for col in 0..4 {
            let pad_idx = (3 - row) * 4 + col; // Pad 13..16 top row down to Pad 1..4 bottom row
            let pr = Rect::from_min_size(
                Pos2::new(
                    pad_area.left() + col as f32 * (pw + gap),
                    pad_area.top() + row as f32 * (ph + gap),
                ),
                Vec2::new(pw, ph),
            );
            let resp = ui.interact(pr, ui.make_persistent_id(("pad_mtx", pad_idx)), Sense::click());
            let focused = project.data.active_sound_idx == pad_idx;
            let flash = pad_flash[pad_idx].clamp(0.0, 1.0);
            let snd = &project.active_group().sounds[pad_idx];
            let s_col = palette_color(snd.color_idx);
            let is_muted = snd.mute;
            let is_solo = snd.solo;
            let choke_grp = snd.choke_group;
            let base_note = snd.base_note;
            let has_content = snd.sample_path.is_some() || !snd.slots.is_empty();
            let full_title = snd.display_strip_title();
            let label_font = FontId::proportional(if pw >= 56.0 {
                9.0
            } else if pw >= 44.0 {
                8.0
            } else {
                7.5
            });
            let (snd_label, was_truncated) = fit_pad_label_to_width(
                &painter,
                &full_title,
                &label_font,
                (pr.width() - 6.0).max(8.0),
            );
            let mut resp = resp;
            if was_truncated {
                resp = resp.on_hover_text(&full_title);
            }

            let fill = if flash > 0.15 {
                Color32::WHITE.lerp_to_gamma(s_col, 1.0 - flash * 0.65)
            } else if is_muted {
                SURFACE_01
            } else if focused {
                s_col
            } else if has_content {
                with_alpha(s_col, 95)
            } else {
                with_alpha(s_col, 48)
            };
            let border_col = if focused || flash > 0.2 {
                Color32::WHITE
            } else if resp.hovered() {
                s_col
            } else {
                with_alpha(s_col, 150)
            };

            painter.rect_filled(pr, 2.0, fill);
            painter.rect_stroke(pr, 2.0, Stroke::new(1.0, border_col), StrokeKind::Inside);

            painter.text(
                Pos2::new(pr.left() + 3.0, pr.top() + 2.0),
                egui::Align2::LEFT_TOP,
                format!("{}", pad_idx + 1),
                FontId::proportional(8.5),
                if focused || flash > 0.4 {
                    CONTENT_DARK
                } else {
                    CONTENT_HIGH
                },
            );
            let top_right = if is_solo {
                "S".to_string()
            } else if is_muted {
                "M".to_string()
            } else if choke_grp > 0 {
                format!("C{choke_grp}")
            } else {
                PAD_KEYS[pad_idx].to_string()
            };
            painter.text(
                Pos2::new(pr.right() - 3.0, pr.top() + 2.0),
                egui::Align2::RIGHT_TOP,
                top_right,
                FontId::proportional(7.5),
                if focused || flash > 0.4 {
                    CONTENT_DARK
                } else if is_solo {
                    SEMANTIC_ORANGE
                } else {
                    CONTENT_LOW
                },
            );
            painter.text(
                Pos2::new(pr.left() + 3.0, pr.bottom() - 2.0),
                egui::Align2::LEFT_BOTTOM,
                snd_label,
                label_font,
                if focused || flash > 0.4 {
                    CONTENT_DARK
                } else if is_muted {
                    CONTENT_SUB
                } else {
                    CONTENT_MED
                },
            );

            if resp.clicked() {
                project.data.active_sound_idx = pad_idx;
                *action = PatternAction::TriggerSound(pad_idx, base_note);
            }

            let mut toggle_mute = false;
            let mut toggle_solo = false;
            let mut set_choke: Option<u8> = None;
            let mut clear_pad = false;
            let mut set_pad_col: Option<usize> = None;

            resp.context_menu(|ui| {
                if ui.checkbox(&mut is_muted.clone(), "Mute").clicked() {
                    toggle_mute = true;
                    ui.close();
                }
                if ui.checkbox(&mut is_solo.clone(), "Solo").clicked() {
                    toggle_solo = true;
                    ui.close();
                }
                ui.menu_button(
                    if choke_grp == 0 {
                        "Choke Group: Off".to_string()
                    } else {
                        format!("Choke Group: {choke_grp}")
                    },
                    |ui| {
                        for ch in 0..=8u8 {
                            let lbl = if ch == 0 {
                                "Off".to_string()
                            } else {
                                format!("Group {ch}")
                            };
                            if ui.selectable_label(choke_grp == ch, lbl).clicked() {
                                set_choke = Some(ch);
                                ui.close();
                            }
                        }
                    },
                );
                if ui.button("Clear Pad").clicked() {
                    clear_pad = true;
                    ui.close();
                }
                ui.separator();
                ui.label(egui::RichText::new("Pad Color").size(10.5).color(CONTENT_LOW));
                if let Some(c) = render_color_swatch_picker(ui, project.active_group().sounds[pad_idx].color_idx) {
                    set_pad_col = Some(c);
                    ui.close();
                }
            });

            if toggle_mute {
                project.apply_tx("Toggle Pad Mute", |d| {
                    if let Some(s) = d.groups.get_mut(gi).and_then(|g| g.sounds.get_mut(pad_idx)) {
                        s.mute = !s.mute;
                    }
                });
            }
            if toggle_solo {
                project.apply_tx("Toggle Pad Solo", |d| {
                    if let Some(s) = d.groups.get_mut(gi).and_then(|g| g.sounds.get_mut(pad_idx)) {
                        s.solo = !s.solo;
                    }
                });
            }
            if let Some(ch) = set_choke {
                project.set_sound_choke_group(pad_idx, ch);
            }
            if clear_pad {
                project.apply_tx("Clear Pad", |d| {
                    let g = &mut d.groups[gi];
                    let g_col_idx = g.color_idx;
                    if let Some(s) = g.sounds.get_mut(pad_idx) {
                        s.name = format!("Sound {}", pad_idx + 1);
                        s.sample_path = None;
                        s.slots.clear();
                        s.zones.zones.clear();
                        s.active_slices.clear();
                        s.color_idx = g_col_idx;
                    }
                    if let Some(pat) = g.patterns.get_mut(g.active_pattern_idx) {
                        pat.notes.retain(|n| n.sound_idx != pad_idx);
                    }
                });
            }
            if let Some(c) = set_pad_col {
                project.set_color(
                    ColorTarget::Sound {
                        group_idx: gi,
                        sound_idx: pad_idx,
                    },
                    c,
                );
            }
        }
    }
}

// ---------------------------------------------------------------------------
// 3. Pattern Editor Header (39px), Timeline, Note Grid & Tools
// ---------------------------------------------------------------------------

fn render_pattern_editor_upper(
    ui: &mut egui::Ui,
    project: &mut ForageProject,
    st: &mut PatternUiState,
    right_upper: Rect,
    playhead_step: f32,
    action: &mut PatternAction,
) {
    let painter = ui.painter_at(right_upper);
    let g_col = palette_color(project.active_group().color_idx);

    let pat_hdr = Rect::from_min_size(right_upper.min, Vec2::new(right_upper.width(), 21.0));
    let pat_tl = Rect::from_min_size(
        Pos2::new(right_upper.left(), pat_hdr.bottom()),
        Vec2::new(right_upper.width(), PATTERN_TIMELINE_H),
    );
    painter.rect_filled(pat_hdr, 0.0, SURFACE_00);
    painter.rect_filled(pat_tl, 0.0, SURFACE_00);
    painter.hline(right_upper.x_range(), pat_tl.bottom(), Stroke::new(1.0, BLACK));

    let pat_name = project.active_pattern().name.clone();
    let pat_bars = project.active_pattern().length_bars;
    let start_bar = project.active_pattern().start_bar;
    let auto_len = project.active_pattern().auto_length;
    let gi = project.data.active_group_idx;

    // Left: `Pattern 1` colored pill + `+` create pattern button
    let pill_w = (pat_name.len() as f32 * 6.5 + 22.0).clamp(72.0, 140.0);
    let pat_pill_r = Rect::from_min_size(
        Pos2::new(pat_hdr.left() + 6.0, pat_hdr.top() + 2.0),
        Vec2::new(pill_w, 17.0),
    );
    let pat_pill_resp = ui
        .interact(pat_pill_r, ui.make_persistent_id("pat_pill_menu"), Sense::click())
        .on_hover_text("Pattern Menu (Select, Quantize, Humanize, Double, Clear)");
    painter.rect_filled(pat_pill_r, 2.0, with_alpha(g_col, if pat_pill_resp.hovered() { 55 } else { 32 }));
    painter.rect_stroke(pat_pill_r, 2.0, Stroke::new(1.0, with_alpha(g_col, 140)), StrokeKind::Inside);
    painter.text(
        Pos2::new(pat_pill_r.left() + 6.0, pat_pill_r.center().y),
        egui::Align2::LEFT_CENTER,
        &pat_name,
        FontId::proportional(11.0),
        g_col,
    );
    paint_icon(
        &painter,
        Pos2::new(pat_pill_r.right() - 8.0, pat_pill_r.center().y),
        6.5,
        IconKind::ChevronDown,
        g_col,
    );

    let mut select_pat: Option<usize> = None;
    let mut create_pat = false;
    let mut dup_pat = false;
    let mut q50 = false;
    let mut q100 = false;
    let mut humanize = false;
    let mut double_p = false;
    let mut clear_p = false;
    let pat_names: Vec<(usize, String)> = project
        .active_group()
        .patterns
        .iter()
        .enumerate()
        .map(|(i, p)| (i, p.name.clone()))
        .collect();
    let active_pi = project.active_group().active_pattern_idx;

    pat_pill_resp.context_menu(|ui| {
        for (pi, pname) in &pat_names {
            if ui.selectable_label(active_pi == *pi, pname).clicked() {
                select_pat = Some(*pi);
                ui.close();
            }
        }
        if ui.button("+ Create Pattern").clicked() {
            create_pat = true;
            ui.close();
        }
        if ui.button("Duplicate Pattern").clicked() {
            dup_pat = true;
            ui.close();
        }
        ui.separator();
        if ui.button("Quantize 50%").clicked() {
            q50 = true;
            ui.close();
        }
        if ui.button("Quantize 100%").clicked() {
            q100 = true;
            ui.close();
        }
        if ui.button("Humanize").clicked() {
            humanize = true;
            ui.close();
        }
        if ui.button("Double").clicked() {
            double_p = true;
            ui.close();
        }
        if ui.button("Clear").clicked() {
            clear_p = true;
            ui.close();
        }
    });
    if pat_pill_resp.clicked() {
        egui::Popup::open_id(ui.ctx(), pat_pill_resp.id);
    }

    // `+` quick create pattern button next to Pattern pill
    let add_pat_r = Rect::from_min_size(
        Pos2::new(pat_pill_r.right() + 4.0, pat_hdr.top() + 2.0),
        Vec2::new(18.0, 17.0),
    );
    let add_pat_resp = ui
        .interact(add_pat_r, ui.make_persistent_id("pat_create_plus"), Sense::click())
        .on_hover_text("Create New Pattern");
    if add_pat_resp.hovered() {
        painter.rect_filled(add_pat_r, 2.0, STATE_HOVERED);
    }
    paint_icon(
        &painter,
        add_pat_r.center(),
        9.0,
        IconKind::Plus,
        if add_pat_resp.hovered() { CONTENT_HIGH } else { CONTENT_MED },
    );
    if add_pat_resp.clicked() {
        create_pat = true;
    }

    if let Some(pi) = select_pat {
        project.apply_tx("Select Pattern", |d| {
            if let Some(g) = d.groups.get_mut(gi) {
                g.active_pattern_idx = pi;
            }
        });
    }
    if create_pat {
        project.apply_tx("Create Pattern", |d| {
            if let Some(g) = d.groups.get_mut(gi) {
                let n = g.patterns.len() + 1;
                g.patterns.push(Pattern::empty(format!("Pattern {n}")));
                g.active_pattern_idx = g.patterns.len() - 1;
            }
        });
    }
    if dup_pat {
        project.apply_tx("Duplicate Pattern", |d| {
            if let Some(g) = d.groups.get_mut(gi) {
                if let Some(src) = g.patterns.get(g.active_pattern_idx).cloned() {
                    let mut cloned = src;
                    cloned.name = format!("{} Copy", cloned.name);
                    g.patterns.push(cloned);
                    g.active_pattern_idx = g.patterns.len() - 1;
                }
            }
        });
    }
    if q50 {
        project.quantize_pattern(50.0);
    }
    if q100 {
        project.quantize_pattern(100.0);
    }
    if humanize {
        project.humanize_pattern();
    }
    if double_p {
        project.double_pattern();
    }
    if clear_p {
        project.clear_pattern();
    }

    // Right side of Pattern Header: DragAudio + DragMidi buttons, plus Length & Start readouts
    let drag_midi_r = Rect::from_min_size(
        Pos2::new(pat_hdr.right() - 26.0, pat_hdr.top() + 1.5),
        Vec2::new(20.0, 18.0),
    );
    let drag_audio_r = Rect::from_min_size(
        Pos2::new(drag_midi_r.left() - 24.0, pat_hdr.top() + 1.5),
        Vec2::new(20.0, 18.0),
    );

    let audio_resp = ui
        .interact(drag_audio_r, ui.make_persistent_id("pat_drag_audio"), Sense::click_and_drag())
        .on_hover_text("Bounce Pattern WAV to temp folder (Audio Drag/Export)");
    if audio_resp.hovered() {
        painter.rect_filled(drag_audio_r, 2.0, STATE_HOVERED);
    }
    paint_icon(
        &painter,
        drag_audio_r.center(),
        12.5,
        IconKind::DragAudio,
        if audio_resp.hovered() || audio_resp.dragged() {
            g_col
        } else {
            CONTENT_MED
        },
    );
    if audio_resp.clicked() || audio_resp.drag_stopped() {
        let safe_name = sanitize_filename(&pat_name);
        let out_path = std::env::temp_dir().join(format!("forage_{safe_name}.wav"));
        let bars = pat_bars.round().max(1.0) as u32;
        let bounce_res = {
            if let Ok(mut guard) = st.caches.lock() {
                bounce_project_wav(&out_path, project, &mut guard.bank, 44_100, bars)
            } else {
                Err("SampleBank lock unavailable".into())
            }
        };
        match bounce_res {
            Ok(res) => {
                st.last_wav_export_path = Some(res.path.clone());
                st.set_status(
                    ui.ctx(),
                    format!("WAV bounced ({} frames) -> {}", res.frames, res.path.display()),
                );
            }
            Err(e) => st.set_status(ui.ctx(), format!("WAV bounce failed: {e}")),
        }
    }

    let midi_resp = ui
        .interact(drag_midi_r, ui.make_persistent_id("pat_drag_midi"), Sense::click_and_drag())
        .on_hover_text("Export Pattern MIDI (.mid) to temp folder (MIDI Drag/Export)");
    if midi_resp.hovered() {
        painter.rect_filled(drag_midi_r, 2.0, STATE_HOVERED);
    }
    paint_icon(
        &painter,
        drag_midi_r.center(),
        12.5,
        IconKind::DragMidi,
        if midi_resp.hovered() || midi_resp.dragged() {
            g_col
        } else {
            CONTENT_MED
        },
    );
    if midi_resp.clicked() || midi_resp.drag_stopped() {
        let safe_name = sanitize_filename(&pat_name);
        let out_path = std::env::temp_dir().join(format!("forage_{safe_name}.mid"));
        let bytes = project.export_active_pattern_midi_bytes();
        match write_pattern_midi_file(
            &out_path,
            project.active_pattern(),
            project.data.bpm,
            project.data.sig_num,
            project.data.sig_den,
        ) {
            Ok(()) => {
                st.last_midi_export_path = Some(out_path.clone());
                st.set_status(
                    ui.ctx(),
                    format!("MIDI exported ({} bytes) -> {}", bytes.len(), out_path.display()),
                );
            }
            Err(e) => st.set_status(ui.ctx(), format!("MIDI export failed: {e}")),
        }
    }

    // `Length: Auto` / bars drag & `Start: 1:1:1`
    let len_r = Rect::from_min_size(
        Pos2::new(drag_audio_r.left() - 96.0, pat_hdr.top() + 1.0),
        Vec2::new(88.0, 19.0),
    );
    let start_r = Rect::from_min_size(
        Pos2::new(len_r.left() - 92.0, pat_hdr.top() + 1.0),
        Vec2::new(86.0, 19.0),
    );

    let len_resp = ui
        .interact(len_r, ui.make_persistent_id("pat_len_ctl"), Sense::click_and_drag())
        .on_hover_text("Click to toggle Auto Length, or drag to adjust Pattern bars (1..8)");
    if len_resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
    }
    if len_resp.clicked() {
        project.apply_tx("Toggle Pattern Auto Length", |d| {
            let g = &mut d.groups[gi];
            if let Some(p) = g.patterns.get_mut(g.active_pattern_idx) {
                p.auto_length = !p.auto_length;
            }
        });
    } else if len_resp.dragged() {
        let dx = len_resp.drag_delta().x;
        if dx.abs() > 0.1 {
            project.apply_tx("Resize Pattern Length", |d| {
                let g = &mut d.groups[gi];
                if let Some(p) = g.patterns.get_mut(g.active_pattern_idx) {
                    p.auto_length = false;
                    p.length_bars = (p.length_bars + dx * 0.04).clamp(1.0, 8.0);
                }
            });
        }
    }
    painter.text(
        len_r.right_center(),
        egui::Align2::RIGHT_CENTER,
        if auto_len {
            "Length:  Auto".into()
        } else {
            format!("Length:  {pat_bars:.1}:0:0")
        },
        FontId::proportional(10.5),
        if len_resp.hovered() { CONTENT_HIGH } else { CONTENT_MED },
    );

    let start_resp = ui
        .interact(start_r, ui.make_persistent_id("pat_start_ctl"), Sense::click_and_drag())
        .on_hover_text("Drag vertically to adjust Pattern Start Bar");
    if start_resp.dragged() {
        let dy = start_resp.drag_delta().y;
        if dy.abs() > 1.5 {
            let delta = if dy < 0.0 { 1i32 } else { -1i32 };
            project.apply_tx("Adjust Start Bar", |d| {
                let g = &mut d.groups[gi];
                if let Some(p) = g.patterns.get_mut(g.active_pattern_idx) {
                    p.start_bar = (p.start_bar as i32 + delta).clamp(1, 16) as u32;
                }
            });
        }
    }
    painter.text(
        start_r.right_center(),
        egui::Align2::RIGHT_CENTER,
        format!("Start:  {start_bar}:1:1"),
        FontId::proportional(10.5),
        if start_resp.hovered() { CONTENT_HIGH } else { CONTENT_MED },
    );

    // Optional toast status note in header center if space permits
    if let Some(status) = st.active_status(ui.ctx()).map(str::to_string) {
        let toast_left = add_pat_r.right() + 8.0;
        let toast_right = start_r.left() - 8.0;
        if toast_right - toast_left > 80.0 {
            let toast_r = Rect::from_min_max(
                Pos2::new(toast_left, pat_hdr.top() + 2.0),
                Pos2::new(toast_right, pat_hdr.bottom() - 2.0),
            );
            painter.rect_filled(toast_r, 2.0, SURFACE_01);
            ui.painter_at(toast_r).text(
                Pos2::new(toast_r.left() + 6.0, toast_r.center().y),
                egui::Align2::LEFT_CENTER,
                status,
                FontId::proportional(9.5),
                SEMANTIC_GREEN,
            );
        }
    }

    // Timeline grid geometry (always show at least 1 bar beyond active pattern end so PE_HNDL_PatternEnd + PE_SHADE_END are visible)
    let total_steps_in_view = (((project.active_pattern().length_bars.ceil() as usize).max(2) * 16) + 16).min(64);
    let active_steps = project
        .active_pattern()
        .total_steps(project.data.sig_num)
        .min(total_steps_in_view);
    let step_w = (right_upper.width() / total_steps_in_view as f32).max(10.0);
    let active_end_x = right_upper.left() + active_steps as f32 * step_w;

    let grid_r = Rect::from_min_max(
        Pos2::new(right_upper.left(), pat_tl.bottom() + 1.0),
        right_upper.max,
    );
    painter.rect_filled(grid_r, 0.0, SURFACE_00);

    // Timeline bar/beat numbers & active/inactive vertical gridlines
    for st_idx in 0..=total_steps_in_view {
        let x = right_upper.left() + st_idx as f32 * step_w;
        if x > right_upper.right() {
            break;
        }
        let is_active = st_idx <= active_steps;
        let is_bar = st_idx % 16 == 0;
        let is_beat = st_idx % 4 == 0;
        if is_bar {
            let bar_num = st_idx / 16 + 1;
            painter.text(
                Pos2::new(x + 4.0, pat_tl.center().y),
                egui::Align2::LEFT_CENTER,
                format!("{bar_num}"),
                FontId::proportional(10.5),
                if is_active { CONTENT_MED } else { CONTENT_SUB },
            );
            let col = if is_active {
                TIME_GRID_BAR_LINE
            } else {
                TIME_GRID_INACTIVE_BAR_LINE
            };
            painter.vline(x, pat_tl.top()..=grid_r.bottom(), Stroke::new(1.0, col));
        } else if is_beat {
            let bar_num = st_idx / 16 + 1;
            let beat_num = (st_idx % 16) / 4 + 1;
            painter.text(
                Pos2::new(x + 4.0, pat_tl.center().y),
                egui::Align2::LEFT_CENTER,
                format!("{bar_num}.{beat_num}"),
                FontId::proportional(10.0),
                if is_active { CONTENT_LOW } else { CONTENT_SUB },
            );
            let col = if is_active {
                TIME_GRID_BEAT_LINE
            } else {
                TIME_GRID_INACTIVE_BEAT_LINE
            };
            painter.vline(x, pat_tl.top()..=grid_r.bottom(), Stroke::new(1.0, col));
        } else if st.show_grid_lines {
            let col = if is_active {
                TIME_GRID_STEP_LINE
            } else {
                TIME_GRID_INACTIVE_STEP_LINE
            };
            painter.vline(x, grid_r.top()..=grid_r.bottom(), Stroke::new(1.0, col));
        }
    }

    // PE_SHADE_END (`rgba(0,0,0,80)`) half-tone darkening beyond Pattern loop-end marker
    if active_end_x < grid_r.right() {
        painter.rect_filled(
            Rect::from_min_max(Pos2::new(active_end_x, grid_r.top()), grid_r.max),
            0.0,
            PE_SHADE_END,
        );
    }

    // `PE_HNDL_PatternEnd` white left-pointing triangle at bar end (draggable!)
    let end_hndl_r = Rect::from_center_size(
        Pos2::new(active_end_x - 2.5, pat_tl.center().y),
        Vec2::new(12.0, pat_tl.height()),
    );
    let end_resp = ui
        .interact(end_hndl_r, ui.make_persistent_id("pe_pattern_end_hndl"), Sense::drag())
        .on_hover_text("Drag Pattern End Marker");
    if end_resp.hovered() || end_resp.dragged() {
        ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
    }
    if end_resp.dragged() {
        if let Some(ptr) = ui.ctx().pointer_latest_pos() {
            let steps = ((ptr.x - right_upper.left()) / step_w).round().clamp(4.0, 64.0);
            let new_bars = (steps / (project.data.sig_num.max(1) as f32 * 4.0)).clamp(0.25, 8.0);
            project.apply_tx("Drag Pattern End", |d| {
                let g = &mut d.groups[gi];
                if let Some(p) = g.patterns.get_mut(g.active_pattern_idx) {
                    p.auto_length = false;
                    p.length_bars = (new_bars * 4.0).round() / 4.0;
                }
            });
        }
    }
    let end_tri = vec![
        Pos2::new(active_end_x - 6.0, pat_tl.center().y),
        Pos2::new(active_end_x, pat_tl.center().y - 5.0),
        Pos2::new(active_end_x, pat_tl.center().y + 5.0),
    ];
    painter.add(egui::Shape::convex_polygon(end_tri, Color32::WHITE, Stroke::NONE));

    // Render DrumGrid or KeyboardRoll notes + interactions
    let show_kb_roll = project.data.pattern_editor_mode == PatternEditorMode::KeyboardRoll;
    if show_kb_roll {
        render_keyboard_roll_grid(ui, project, st, grid_r, step_w, action);
    } else {
        render_drum_grid(ui, project, st, grid_r, step_w, action);
    }

    // Playhead dashed line across Timeline + Grid
    let ph_x = right_upper.left() + (playhead_step % total_steps_in_view as f32) * step_w;
    if ph_x >= right_upper.left() && ph_x <= right_upper.right() {
        draw_dashed_playhead(&painter, ph_x, pat_tl.top(), grid_r.bottom());
    }
}

fn render_keyboard_roll_grid(
    ui: &mut egui::Ui,
    project: &mut ForageProject,
    st: &mut PatternUiState,
    grid_r: Rect,
    step_w: f32,
    action: &mut PatternAction,
) {
    let painter = ui.painter_at(grid_r);
    let active_sound = project.data.active_sound_idx;
    let g_col = palette_color(project.active_group().sounds[active_sound].color_idx);
    let num_keys = 49usize; // C5 (84) .. C1 (36)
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
        if st.show_grid_lines || midi % 12 == 0 {
            let line_col = if midi % 12 == 0 {
                BORDER_LOW
            } else {
                TIME_GRID_STEP_LINE
            };
            painter.hline(grid_r.x_range(), y0 + kh, Stroke::new(1.0, line_col));
        }
    }

    let gi = project.data.active_group_idx;
    let notes = project.active_pattern().notes.clone();
    let q_step = project.data.quantize.step_len().max(0.25);

    // Draw notes + handle right-edge resize handles
    for (idx, n) in notes.iter().enumerate() {
        if n.sound_idx != active_sound || n.pitch > 84 || n.pitch < 36 {
            continue;
        }
        let k = (84 - n.pitch) as usize;
        let y0 = grid_r.top() + k as f32 * kh;
        let nr = Rect::from_min_size(
            Pos2::new(grid_r.left() + n.step * step_w + 1.0, y0 + 1.0),
            Vec2::new((n.len_steps * step_w - 2.0).max(6.0), (kh - 2.0).max(4.0)),
        );
        let alpha = (85.0 + (n.velocity as f32 / 127.0) * 170.0) as u8;
        painter.rect_filled(nr, 1.5, with_alpha(g_col, alpha));
        painter.rect_stroke(nr, 1.5, Stroke::new(0.8, Color32::from_rgba_unmultiplied(255, 255, 255, 90)), StrokeKind::Inside);

        let resize_r = Rect::from_min_max(
            Pos2::new((nr.right() - 5.0).max(nr.left()), nr.top()),
            nr.max,
        );
        let r_resp = ui.interact(resize_r, ui.make_persistent_id(("kb_note_res", idx)), Sense::drag());
        if r_resp.hovered() || r_resp.dragged() {
            ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
        }
        if r_resp.drag_started() {
            st.resizing_note_idx = Some(idx);
        }
        if r_resp.dragged() && st.resizing_note_idx == Some(idx) {
            if let Some(ptr) = ui.ctx().pointer_latest_pos() {
                let raw_len = ((ptr.x - (grid_r.left() + n.step * step_w)) / step_w).max(0.25);
                let snapped = if ui.input(|i| i.modifiers.shift) {
                    raw_len
                } else {
                    ((raw_len / q_step).round() * q_step).max(q_step)
                };
                project.apply_tx("Resize Note Length", |d| {
                    let g = &mut d.groups[gi];
                    if let Some(p) = g.patterns.get_mut(g.active_pattern_idx) {
                        if let Some(note_mut) = p.notes.get_mut(idx) {
                            note_mut.len_steps = snapped;
                        }
                    }
                });
            }
        }
        if r_resp.drag_stopped() && st.resizing_note_idx == Some(idx) {
            st.resizing_note_idx = None;
        }
    }

    if st.resizing_note_idx.is_some() {
        return;
    }

    let tool = project.data.pattern_tool;
    let g_resp = ui.interact(
        grid_r,
        ui.make_persistent_id("pat_kb_grid"),
        Sense::click_and_drag(),
    );
    let pointer_hit = if g_resp.clicked() {
        g_resp.interact_pointer_pos()
    } else if g_resp.dragged() && matches!(tool, PatternTool::Pencil | PatternTool::Eraser) {
        g_resp.interact_pointer_pos()
    } else {
        None
    };

    if let Some(pos) = pointer_hit {
        let raw_step = ((pos.x - grid_r.left()) / step_w).max(0.0);
        let q_snapped = (raw_step / q_step).floor() * q_step;
        let row = ((pos.y - grid_r.top()) / kh).floor().max(0.0) as u8;
        let midi = 84u8.saturating_sub(row.min(48));
        apply_grid_tool_interaction(
            project,
            tool,
            active_sound,
            raw_step,
            q_snapped,
            q_step,
            midi,
            g_resp.clicked(),
            action,
        );
        let _ = midi_note_name(midi);
    }

    if g_resp.secondary_clicked() {
        if let Some(pos) = g_resp.interact_pointer_pos() {
            let raw_step = ((pos.x - grid_r.left()) / step_w).max(0.0);
            let row = ((pos.y - grid_r.top()) / kh).floor().max(0.0) as u8;
            let midi = 84u8.saturating_sub(row.min(48));
            erase_note_at(project, active_sound, raw_step, Some(midi));
        }
    }
}

fn render_drum_grid(
    ui: &mut egui::Ui,
    project: &mut ForageProject,
    st: &mut PatternUiState,
    grid_r: Rect,
    step_w: f32,
    action: &mut PatternAction,
) {
    let painter = ui.painter_at(grid_r);
    let active_sound = project.data.active_sound_idx;
    let geom = SoundListGeometry::compute(grid_r);

    for s_idx in 0..SOUNDS_PER_GROUP {
        let y0 = geom.row_top(s_idx);
        if s_idx == active_sound {
            painter.rect_filled(
                Rect::from_min_size(Pos2::new(grid_r.left(), y0), Vec2::new(grid_r.width(), geom.row_h)),
                0.0,
                Color32::from_rgba_unmultiplied(255, 255, 255, 12),
            );
        }
        painter.hline(grid_r.x_range(), y0 + geom.row_h, Stroke::new(1.0, TIME_GRID_STEP_LINE));
        if (s_idx + 1) % 4 == 0 && s_idx < SOUNDS_PER_GROUP - 1 {
            let sep_r = Rect::from_min_size(
                Pos2::new(grid_r.left(), y0 + geom.row_h),
                Vec2::new(grid_r.width(), geom.sep_h),
            );
            painter.rect_filled(sep_r, 0.0, SURFACE_DEEP);
            painter.hline(grid_r.x_range(), sep_r.bottom(), Stroke::new(1.0, BORDER_LOW));
        }
    }

    let gi = project.data.active_group_idx;
    let notes = project.active_pattern().notes.clone();
    let q_step = project.data.quantize.step_len().max(0.25);

    for (idx, n) in notes.iter().enumerate() {
        if n.sound_idx >= SOUNDS_PER_GROUP {
            continue;
        }
        let s_col = palette_color(project.active_group().sounds[n.sound_idx].color_idx);
        let y0 = geom.row_top(n.sound_idx);
        let nr = Rect::from_min_size(
            Pos2::new(grid_r.left() + n.step * step_w + 1.0, y0 + 2.0),
            Vec2::new((n.len_steps * step_w - 2.0).max(6.0), (geom.row_h - 4.0).max(5.0)),
        );
        let alpha = (85.0 + (n.velocity as f32 / 127.0) * 170.0) as u8;
        painter.rect_filled(nr, 1.5, with_alpha(s_col, alpha));
        painter.rect_stroke(nr, 1.5, Stroke::new(0.8, Color32::from_rgba_unmultiplied(255, 255, 255, 85)), StrokeKind::Inside);

        let resize_r = Rect::from_min_max(
            Pos2::new((nr.right() - 5.0).max(nr.left()), nr.top()),
            nr.max,
        );
        let r_resp = ui.interact(resize_r, ui.make_persistent_id(("drm_note_res", idx)), Sense::drag());
        if r_resp.hovered() || r_resp.dragged() {
            ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
        }
        if r_resp.drag_started() {
            st.resizing_note_idx = Some(idx);
        }
        if r_resp.dragged() && st.resizing_note_idx == Some(idx) {
            if let Some(ptr) = ui.ctx().pointer_latest_pos() {
                let raw_len = ((ptr.x - (grid_r.left() + n.step * step_w)) / step_w).max(0.25);
                let snapped = if ui.input(|i| i.modifiers.shift) {
                    raw_len
                } else {
                    ((raw_len / q_step).round() * q_step).max(q_step)
                };
                project.apply_tx("Resize Drum Note", |d| {
                    let g = &mut d.groups[gi];
                    if let Some(p) = g.patterns.get_mut(g.active_pattern_idx) {
                        if let Some(note_mut) = p.notes.get_mut(idx) {
                            note_mut.len_steps = snapped;
                        }
                    }
                });
            }
        }
        if r_resp.drag_stopped() && st.resizing_note_idx == Some(idx) {
            st.resizing_note_idx = None;
        }
    }

    if st.resizing_note_idx.is_some() {
        return;
    }

    let tool = project.data.pattern_tool;
    let g_resp = ui.interact(
        grid_r,
        ui.make_persistent_id("pat_drum_grid"),
        Sense::click_and_drag(),
    );
    let pointer_hit = if g_resp.clicked() {
        g_resp.interact_pointer_pos()
    } else if g_resp.dragged() && matches!(tool, PatternTool::Pencil | PatternTool::Eraser) {
        g_resp.interact_pointer_pos()
    } else {
        None
    };

    if let Some(pos) = pointer_hit {
        let raw_step = ((pos.x - grid_r.left()) / step_w).max(0.0);
        let q_snapped = (raw_step / q_step).floor() * q_step;
        let s_idx = geom.sound_at_y(pos.y);
        let pitch = project.active_group().sounds[s_idx].base_note;
        apply_grid_tool_interaction(
            project,
            tool,
            s_idx,
            raw_step,
            q_snapped,
            q_step,
            pitch,
            g_resp.clicked(),
            action,
        );
    }

    if g_resp.secondary_clicked() {
        if let Some(pos) = g_resp.interact_pointer_pos() {
            let raw_step = ((pos.x - grid_r.left()) / step_w).max(0.0);
            let s_idx = geom.sound_at_y(pos.y);
            erase_note_at(project, s_idx, raw_step, None);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn apply_grid_tool_interaction(
    project: &mut ForageProject,
    tool: PatternTool,
    sound_idx: usize,
    raw_step: f32,
    q_snapped: f32,
    q_step: f32,
    pitch: u8,
    is_click: bool,
    action: &mut PatternAction,
) {
    let gi = project.data.active_group_idx;
    match tool {
        PatternTool::Select => {
            if is_click {
                project.toggle_step_note(sound_idx, q_snapped, pitch, 108);
                project.data.active_sound_idx = sound_idx;
                *action = PatternAction::TriggerSound(sound_idx, pitch);
            }
        }
        PatternTool::Pencil => {
            let exists = project.active_pattern().notes.iter().any(|n| {
                n.sound_idx == sound_idx
                    && (n.step - q_snapped).abs() < 0.1
                    && (project.data.pattern_editor_mode != PatternEditorMode::KeyboardRoll || n.pitch == pitch)
            });
            if is_click && exists {
                project.toggle_step_note(sound_idx, q_snapped, pitch, 108);
            } else if !exists {
                project.apply_tx("Paint Note", |d| {
                    let g = &mut d.groups[gi];
                    if let Some(p) = g.patterns.get_mut(g.active_pattern_idx) {
                        p.notes.push(NoteEvent {
                            sound_idx,
                            step: q_snapped,
                            len_steps: q_step,
                            pitch,
                            velocity: 108,
                        });
                    }
                });
                project.data.active_sound_idx = sound_idx;
                *action = PatternAction::TriggerSound(sound_idx, pitch);
            }
        }
        PatternTool::Eraser => {
            erase_note_at(
                project,
                sound_idx,
                raw_step,
                if project.data.pattern_editor_mode == PatternEditorMode::KeyboardRoll {
                    Some(pitch)
                } else {
                    None
                },
            );
        }
        PatternTool::Split => {
            if is_click {
                let split_at = q_snapped.max(0.0);
                project.apply_tx("Split Note", |d| {
                    let g = &mut d.groups[gi];
                    if let Some(p) = g.patterns.get_mut(g.active_pattern_idx) {
                        let target_idx = p.notes.iter().position(|n| {
                            n.sound_idx == sound_idx
                                && (d.pattern_editor_mode != PatternEditorMode::KeyboardRoll || n.pitch == pitch)
                                && raw_step >= n.step
                                && raw_step <= n.step + n.len_steps
                        });
                        if let Some(i) = target_idx {
                            let orig = p.notes[i].clone();
                            let cut = if split_at > orig.step + 0.05 && split_at < orig.step + orig.len_steps - 0.05 {
                                split_at
                            } else {
                                orig.step + orig.len_steps * 0.5
                            };
                            let left_len = (cut - orig.step).max(0.25);
                            let right_len = (orig.step + orig.len_steps - cut).max(0.25);
                            p.notes[i].len_steps = left_len;
                            p.notes.push(NoteEvent {
                                sound_idx: orig.sound_idx,
                                step: cut,
                                len_steps: right_len,
                                pitch: orig.pitch,
                                velocity: orig.velocity,
                            });
                        }
                    }
                });
            }
        }
    }
}

fn erase_note_at(
    project: &mut ForageProject,
    sound_idx: usize,
    raw_step: f32,
    pitch_filter: Option<u8>,
) {
    let gi = project.data.active_group_idx;
    let has_hit = project.active_pattern().notes.iter().any(|n| {
        n.sound_idx == sound_idx
            && pitch_filter.map(|p| n.pitch == p).unwrap_or(true)
            && raw_step >= n.step - 0.15
            && raw_step <= n.step + n.len_steps.max(0.5) + 0.15
    });
    if !has_hit {
        return;
    }
    project.apply_tx("Erase Note", |d| {
        let g = &mut d.groups[gi];
        if let Some(p) = g.patterns.get_mut(g.active_pattern_idx) {
            p.notes.retain(|n| {
                !(n.sound_idx == sound_idx
                    && pitch_filter.map(|pf| n.pitch == pf).unwrap_or(true)
                    && raw_step >= n.step - 0.15
                    && raw_step <= n.step + n.len_steps.max(0.5) + 0.15)
            });
        }
    });
}

// ---------------------------------------------------------------------------
// 3b. Bottom Footer & Multi-Lane Modulation Editor
// ---------------------------------------------------------------------------

fn render_modulation_section(
    ui: &mut egui::Ui,
    project: &mut ForageProject,
    st: &mut PatternUiState,
    rail_lower: Rect,
    mod_side: Rect,
    right_lower: Rect,
    playhead_step: f32,
) {
    let painter = ui.painter_at(rail_lower.union(right_lower));
    painter.rect_filled(rail_lower, 0.0, SURFACE_00);
    painter.rect_filled(mod_side, 0.0, SURFACE_05);
    painter.rect_filled(right_lower, 0.0, SURFACE_00);

    let g_col = palette_color(project.active_group().color_idx);

    // Lower 32px rail icons
    paint_icon(
        &painter,
        Pos2::new(rail_lower.center().x, rail_lower.top() + 14.0),
        11.5,
        IconKind::ClockMacro,
        CONTENT_HIGH,
    );
    paint_icon(
        &painter,
        Pos2::new(rail_lower.center().x, rail_lower.top() + 34.0),
        11.5,
        IconKind::ArrangerTimeline,
        CONTENT_LOW,
    );

    // Footer bar inside left 163px Modulation Sidebar (`22px` tall)
    let footer_h = 22.0;
    let footer_r = Rect::from_min_max(
        Pos2::new(mod_side.left(), mod_side.bottom() - footer_h),
        mod_side.max,
    );
    painter.rect_filled(footer_r, 0.0, SURFACE_00);
    painter.hline(mod_side.x_range(), footer_r.top(), Stroke::new(1.0, BORDER_SUB));

    // Footer left: Grid toggle + `# 1/16` quantize selector
    let grid_btn = Rect::from_center_size(
        Pos2::new(footer_r.left() + 11.0, footer_r.center().y),
        Vec2::splat(16.0),
    );
    let grid_resp = ui
        .interact(grid_btn, ui.make_persistent_id("mod_grid_toggle"), Sense::click())
        .on_hover_text("Toggle Sub-Step Grid Lines");
    if grid_resp.clicked() {
        st.show_grid_lines = !st.show_grid_lines;
    }
    paint_icon(
        &painter,
        grid_btn.center(),
        10.0,
        IconKind::IdeasGrid,
        if st.show_grid_lines { CONTENT_HIGH } else { CONTENT_SUB },
    );

    let q_btn = Rect::from_min_size(
        Pos2::new(grid_btn.right() + 2.0, footer_r.top()),
        Vec2::new(50.0, footer_h),
    );
    let q_resp = ui
        .interact(q_btn, ui.make_persistent_id("mod_quant"), Sense::click())
        .on_hover_text("Cycle Step Quantize Grid (Right-click to choose)");
    if q_resp.clicked() {
        let idx = QuantizeGrid::ALL
            .iter()
            .position(|q| *q == project.data.quantize)
            .unwrap_or(4);
        project.data.quantize = QuantizeGrid::ALL[(idx + 1) % QuantizeGrid::ALL.len()];
    }
    let mut pick_q: Option<QuantizeGrid> = None;
    q_resp.context_menu(|ui| {
        for q in QuantizeGrid::ALL {
            if ui.selectable_label(project.data.quantize == q, q.label()).clicked() {
                pick_q = Some(q);
                ui.close();
            }
        }
    });
    if let Some(q) = pick_q {
        project.data.quantize = q;
    }
    painter.text(
        Pos2::new(q_btn.left() + 2.0, q_btn.center().y),
        egui::Align2::LEFT_CENTER,
        format!("# {}", project.data.quantize.label()),
        FontId::proportional(10.0),
        if q_resp.hovered() { CONTENT_HIGH } else { CONTENT_MED },
    );

    // Footer right: Select, PencilTool, EraserTool, SliceScissors/Split
    let tools = [
        (PatternTool::Pencil, IconKind::PencilTool, "Pencil Tool"),
        (PatternTool::Eraser, IconKind::EraserTool, "Eraser Tool"),
        (PatternTool::Split, IconKind::SliceScissors, "Split Tool"),
    ];
    let mut tx = footer_r.right() - 12.0;
    for (tool, icon, tip) in tools.iter().rev() {
        let tr = Rect::from_center_size(Pos2::new(tx, footer_r.center().y), Vec2::splat(17.0));
        let active = project.data.pattern_tool == *tool;
        let resp = ui
            .interact(tr, ui.make_persistent_id(("pat_tool", tip)), Sense::click())
            .on_hover_text(*tip);
        if active {
            painter.rect_filled(tr, 2.0, STATE_ACTIVE);
        } else if resp.hovered() {
            painter.rect_filled(tr, 2.0, STATE_HOVERED);
        }
        paint_icon(
            &painter,
            tr.center(),
            10.5,
            *icon,
            if active { g_col } else if resp.hovered() { CONTENT_HIGH } else { CONTENT_LOW },
        );
        if resp.clicked() {
            project.data.pattern_tool = if active {
                PatternTool::Select
            } else {
                *tool
            };
            project.data.step_pencil_mode = project.data.pattern_tool == PatternTool::Pencil;
        }
        tx -= 18.0;
    }

    // Upper portion of Modulation Sidebar: Lanes (`Velocity +` and multi-lane controls)
    let lanes_area = Rect::from_min_max(mod_side.min, Pos2::new(mod_side.right(), footer_r.top()));
    let pat_lanes = project.active_pattern().mod_lanes.clone();
    let active_lane_idx = project
        .active_pattern()
        .active_mod_lane
        .min(pat_lanes.len().saturating_sub(1));

    let active_lane = pat_lanes.get(active_lane_idx).cloned();
    let (min_lbl, max_lbl) = if let Some(l) = &active_lane {
        if active_lane_idx == 0 {
            ("0".to_string(), "127".to_string())
        } else {
            (format!("{:.0}", l.min_val), format!("{:.0}", l.max_val))
        }
    } else {
        ("0".into(), "127".into())
    };
    painter.text(
        Pos2::new(lanes_area.right() - 5.0, lanes_area.top() + 5.0),
        egui::Align2::RIGHT_TOP,
        max_lbl,
        FontId::proportional(8.5),
        CONTENT_SUB,
    );
    painter.text(
        Pos2::new(lanes_area.right() - 5.0, lanes_area.bottom() - 4.0),
        egui::Align2::RIGHT_BOTTOM,
        min_lbl,
        FontId::proportional(8.5),
        CONTENT_SUB,
    );

    let mut row_y = lanes_area.top() + 4.0;
    let mut remove_lane: Option<usize> = None;
    let mut select_lane: Option<usize> = None;
    for (li, lane) in pat_lanes.iter().enumerate() {
        if row_y + 15.0 > lanes_area.bottom() - 16.0 {
            break;
        }
        let chip_w = if li == 0 { 80.0 } else { 92.0 };
        let chip_r = Rect::from_min_size(Pos2::new(lanes_area.left() + 5.0, row_y), Vec2::new(chip_w, 16.0));
        let is_active = li == active_lane_idx;
        let c_resp = ui.interact(chip_r, ui.make_persistent_id(("mod_lane_chip", li)), Sense::click());
        painter.rect_filled(
            chip_r,
            2.0,
            if is_active { SURFACE_03 } else if c_resp.hovered() { SURFACE_02 } else { SURFACE_01 },
        );
        if is_active {
            painter.rect_stroke(chip_r, 2.0, Stroke::new(1.0, with_alpha(g_col, 140)), StrokeKind::Inside);
        }
        painter.text(
            Pos2::new(chip_r.left() + 5.0, chip_r.center().y),
            egui::Align2::LEFT_CENTER,
            &lane.name,
            FontId::proportional(10.0),
            if is_active { CONTENT_HIGH } else { CONTENT_MED },
        );
        if c_resp.clicked() {
            select_lane = Some(li);
        }
        if li > 0 {
            let del_r = Rect::from_center_size(Pos2::new(chip_r.right() - 8.0, chip_r.center().y), Vec2::splat(12.0));
            let del_resp = ui.interact(del_r, ui.make_persistent_id(("mod_lane_del", li)), Sense::click());
            painter.text(
                del_r.center(),
                egui::Align2::CENTER_CENTER,
                "x",
                FontId::proportional(9.0),
                if del_resp.hovered() { SEMANTIC_RED } else { CONTENT_LOW },
            );
            if del_resp.clicked() {
                remove_lane = Some(li);
            }
        }
        row_y += 18.0;
    }

    if let Some(li) = select_lane {
        project.set_active_modulation_lane(li);
    }
    if let Some(li) = remove_lane {
        project.remove_modulation_lane(li);
    }

    // `+` Add Modulation Lane button
    let add_lane_r = Rect::from_min_size(
        Pos2::new(lanes_area.left() + 5.0, row_y.min(lanes_area.bottom() - 16.0)),
        Vec2::new(20.0, 14.0),
    );
    let add_lane_resp = ui
        .interact(add_lane_r, ui.make_persistent_id("mod_add_lane_btn"), Sense::click())
        .on_hover_text("Add Modulation Lane");
    paint_icon(
        &painter,
        add_lane_r.center(),
        9.0,
        IconKind::Plus,
        if add_lane_resp.hovered() { g_col } else { CONTENT_MED },
    );
    let mut add_lane_spec: Option<(&'static str, f32, f32)> = None;
    add_lane_resp.context_menu(|ui| {
        for (name, mn, mx) in [
            ("Cutoff", 80.0f32, 18_000.0f32),
            ("Resonance", 0.0, 100.0),
            ("Volume", 0.0, 100.0),
            ("Pan", -100.0, 100.0),
            ("Tune", -24.0, 24.0),
            ("Aux 1", 0.0, 100.0),
            ("Aux 2", 0.0, 100.0),
        ] {
            if ui.button(format!("+ {name}")).clicked() {
                add_lane_spec = Some((name, mn, mx));
                ui.close();
            }
        }
    });
    if add_lane_resp.clicked() {
        egui::Popup::open_id(ui.ctx(), add_lane_resp.id);
    }
    if let Some((name, mn, mx)) = add_lane_spec {
        project.add_modulation_lane(name, mn, mx);
    }

    // Right Modulation Canvas
    let total_steps_in_view = (((project.active_pattern().length_bars.ceil() as usize).max(2) * 16) + 16).min(64);
    let active_steps = project
        .active_pattern()
        .total_steps(project.data.sig_num)
        .min(total_steps_in_view);
    let step_w = (right_lower.width() / total_steps_in_view as f32).max(10.0);
    let active_end_x = right_lower.left() + active_steps as f32 * step_w;

    for st_idx in 0..=total_steps_in_view {
        let x = right_lower.left() + st_idx as f32 * step_w;
        if x > right_lower.right() {
            break;
        }
        let is_active = st_idx <= active_steps;
        let col = if st_idx % 16 == 0 {
            if is_active { TIME_GRID_BAR_LINE } else { TIME_GRID_INACTIVE_BAR_LINE }
        } else if st_idx % 4 == 0 {
            if is_active { TIME_GRID_BEAT_LINE } else { TIME_GRID_INACTIVE_BEAT_LINE }
        } else if st.show_grid_lines {
            if is_active { TIME_GRID_STEP_LINE } else { TIME_GRID_INACTIVE_STEP_LINE }
        } else {
            continue;
        };
        painter.vline(x, right_lower.y_range(), Stroke::new(1.0, col));
    }

    if active_end_x < right_lower.right() {
        painter.rect_filled(
            Rect::from_min_max(Pos2::new(active_end_x, right_lower.top()), right_lower.max),
            0.0,
            PE_SHADE_END,
        );
    }

    let vel_resp = ui.interact(
        right_lower,
        ui.make_persistent_id("pat_vel_lane"),
        Sense::click_and_drag(),
    );
    let gi = project.data.active_group_idx;
    let active_sound = project.data.active_sound_idx;
    let is_kb = project.data.pattern_editor_mode == PatternEditorMode::KeyboardRoll;
    let tool = project.data.pattern_tool;

    if active_lane_idx == 0 {
        if vel_resp.clicked() || vel_resp.dragged() {
            if let Some(pos) = vel_resp.interact_pointer_pos() {
                let target_step = ((pos.x - right_lower.left()) / step_w).floor();
                let new_vel = if tool == PatternTool::Eraser {
                    100
                } else {
                    let norm_v = ((right_lower.bottom() - 4.0 - pos.y)
                        / (right_lower.height() - 10.0).max(1.0))
                    .clamp(0.02, 1.0);
                    (norm_v * 127.0).round().clamp(1.0, 127.0) as u8
                };
                let pi = project.data.groups[gi].active_pattern_idx;
                for n in &mut project.data.groups[gi].patterns[pi].notes {
                    if (n.sound_idx == active_sound || !is_kb) && (n.step - target_step).abs() < 0.65 {
                        n.velocity = new_vel;
                    }
                }
            }
        }
        let notes_draw = project.active_pattern().notes.clone();
        for n in &notes_draw {
            if n.sound_idx == active_sound || !is_kb {
                let x = right_lower.left() + n.step * step_w + 4.0;
                let norm = (n.velocity as f32 / 127.0).clamp(0.05, 1.0);
                let top_y = right_lower.bottom() - 4.0 - norm * (right_lower.height() - 10.0);
                let n_col = palette_color(project.active_group().sounds[n.sound_idx].color_idx);
                painter.vline(x, top_y..=(right_lower.bottom() - 2.0), Stroke::new(2.0, n_col));
                painter.circle_filled(Pos2::new(x, top_y), 3.0, n_col);
            }
        }
    } else if let Some(lane) = &active_lane {
        let q_step = project.data.quantize.step_len().max(0.25);
        if vel_resp.clicked() || vel_resp.dragged() {
            if let Some(pos) = vel_resp.interact_pointer_pos() {
                let raw_step = ((pos.x - right_lower.left()) / step_w).max(0.0);
                let q_snapped = (raw_step / q_step).floor() * q_step;
                if tool == PatternTool::Eraser {
                    project.erase_modulation_points_in_range(
                        active_lane_idx,
                        raw_step - 0.5,
                        raw_step + 0.5,
                    );
                } else {
                    let norm_v = ((right_lower.bottom() - 4.0 - pos.y)
                        / (right_lower.height() - 10.0).max(1.0))
                    .clamp(0.0, 1.0);
                    let val = lane.min_val + norm_v * (lane.max_val - lane.min_val);
                    project.set_modulation_point(active_lane_idx, q_snapped, val);
                }
            }
        }
        let mut clear_lane = false;
        vel_resp.context_menu(|ui| {
            if ui.button("Clear Modulation Lane").clicked() {
                clear_lane = true;
                ui.close();
            }
        });
        if clear_lane {
            project.clear_modulation_lane(active_lane_idx);
        }

        // Draw modulation bars & curve
        let span = (lane.max_val - lane.min_val).max(1e-4);
        let mut pts_screen = Vec::with_capacity(lane.points.len());
        for pt in &lane.points {
            let norm = ((pt.value - lane.min_val) / span).clamp(0.0, 1.0);
            let x = right_lower.left() + pt.step * step_w + 2.0;
            let y = right_lower.bottom() - 4.0 - norm * (right_lower.height() - 10.0);
            let bar_r = Rect::from_min_max(
                Pos2::new(x, y),
                Pos2::new((x + (q_step * step_w - 2.0).max(4.0)).min(right_lower.right()), right_lower.bottom() - 1.0),
            );
            painter.rect_filled(bar_r, 0.0, with_alpha(g_col, 70));
            painter.hline(bar_r.x_range(), y, Stroke::new(1.5, g_col));
            pts_screen.push(Pos2::new(x, y));
        }
        if pts_screen.len() >= 2 {
            painter.add(egui::Shape::line(pts_screen, Stroke::new(1.2, with_alpha(g_col, 190))));
        }
    }

    // Playhead dashed line continuation in Modulation lane
    let ph_x = right_lower.left() + (playhead_step % total_steps_in_view as f32) * step_w;
    if ph_x >= right_lower.left() && ph_x <= right_lower.right() {
        draw_dashed_playhead(&painter, ph_x, right_lower.top(), right_lower.bottom());
    }
}

fn draw_dashed_playhead(painter: &egui::Painter, x: f32, y_top: f32, y_bot: f32) {
    let mut y = y_top;
    while y < y_bot {
        let y2 = (y + 5.0).min(y_bot);
        painter.vline(x, y..=y2, Stroke::new(1.0, Color32::WHITE));
        y += 9.0;
    }
}

// ---------------------------------------------------------------------------
// 4. Sampling Editor (`Record | Edit | Slice | Zone`)
// ---------------------------------------------------------------------------

fn render_sampling_editor(
    ui: &mut egui::Ui,
    project: &mut ForageProject,
    st: &mut PatternUiState,
    rect: Rect,
    action: &mut PatternAction,
) {
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, SURFACE_00);

    let gi = project.data.active_group_idx;
    let si = project.data.active_sound_idx;
    let g_col = palette_color(project.active_group().sounds[si].color_idx);

    // Top 39px Sampling Sub-Tab Header (`Record | Edit | Slice | Zone`, info, Zoom, Undo/Save)
    let hdr_r = Rect::from_min_size(rect.min, Vec2::new(rect.width(), PATTERN_HEADER_H));
    painter.rect_filled(hdr_r, 0.0, SURFACE_05);
    painter.hline(rect.x_range(), hdr_r.bottom(), Stroke::new(1.0, BLACK));

    let mut tx = hdr_r.left() + 8.0;
    for (tab, lbl) in [
        (SamplingTab::Record, "Record"),
        (SamplingTab::Edit, "Edit"),
        (SamplingTab::Slice, "Slice"),
        (SamplingTab::Zone, "Zone"),
    ] {
        let tr = Rect::from_min_size(Pos2::new(tx, hdr_r.top() + 2.0), Vec2::new(54.0, 22.0));
        let active = project.data.sampling_tab == tab;
        let resp = ui.interact(tr, ui.make_persistent_id(("samp_tab", lbl)), Sense::click());
        if resp.clicked() {
            project.data.sampling_tab = tab;
        }
        if active {
            painter.hline(tr.x_range(), tr.bottom(), Stroke::new(2.0, g_col));
        } else if resp.hovered() {
            painter.rect_filled(tr, 2.0, STATE_HOVERED);
        }
        painter.text(
            tr.center(),
            egui::Align2::CENTER_CENTER,
            lbl,
            FontId::proportional(11.5),
            if active { CONTENT_HIGH } else { CONTENT_MED },
        );
        tx += 58.0;
    }

    // Ensure or retrieve active Sound's SampleEditStack
    let active_path = project.active_sound().sample_path.clone();
    let active_buf = ensure_active_sample_buffer(st, gi, si, active_path.as_ref());
    let (can_undo, can_redo) = st
        .caches
        .lock()
        .ok()
        .and_then(|c| c.stacks.get(&(gi, si)).map(|s| (s.can_undo(), s.can_redo())))
        .unwrap_or((false, false));

    // Right side of sub-tab bar: Load..., Undo Edit, Save Edited...
    let save_r = Rect::from_min_size(Pos2::new(hdr_r.right() - 94.0, hdr_r.top() + 4.0), Vec2::new(86.0, 18.0));
    let undo_r = Rect::from_min_size(Pos2::new(save_r.left() - 74.0, hdr_r.top() + 4.0), Vec2::new(68.0, 18.0));
    let load_r = Rect::from_min_size(Pos2::new(undo_r.left() - 78.0, hdr_r.top() + 4.0), Vec2::new(72.0, 18.0));

    if draw_compact_button(ui, &painter, load_r, "samp_load", "Load...", true, CONTENT_HIGH) {
        if let Some(p) = rfd::FileDialog::new()
            .add_filter("Audio", AUDIO_EXTENSIONS)
            .pick_file()
        {
            project.assign_sample_to_sound(si, p, None);
            if let Ok(mut guard) = st.caches.lock() {
                guard.stacks.remove(&(gi, si));
            }
            st.trim_start_norm = 0.0;
            st.trim_end_norm = 1.0;
        }
    }
    if draw_compact_button(ui, &painter, undo_r, "samp_undo", "Undo Edit", can_undo, g_col) {
        if let Ok(mut guard) = st.caches.lock() {
            if let Some(stack) = guard.stacks.get_mut(&(gi, si)) {
                stack.undo();
            }
        }
    }
    if draw_compact_button(
        ui,
        &painter,
        save_r,
        "samp_save",
        "Save Edited...",
        active_buf.is_some(),
        g_col,
    ) {
        if let Some(buf) = &active_buf {
            let default_name = buf
                .path
                .file_stem()
                .and_then(|s| s.to_str())
                .map(|s| format!("{s}_edited.wav"))
                .unwrap_or_else(|| "edited_sample.wav".into());
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("WAV Audio", &["wav"])
                .set_file_name(default_name)
                .save_file()
            {
                match write_wav_pcm16_stereo(&path, &buf.data, buf.sample_rate) {
                    Ok(_) => {
                        project.assign_sample_to_sound(si, path.clone(), None);
                        st.set_status(ui.ctx(), format!("Saved edited sample -> {}", path.display()));
                    }
                    Err(e) => st.set_status(ui.ctx(), format!("Save failed: {e}")),
                }
            }
        }
    }

    // Sub-row inside 39px header: Sample file info + Waveform Zoom/Scroll
    let info_y = hdr_r.bottom() - 8.5;
    let info_txt = if let Some(buf) = &active_buf {
        let fname = buf
            .path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("Buffer");
        format!(
            "{fname}   •   {} Hz   •   {:.2} s ({} frames){}",
            buf.sample_rate,
            buf.duration_secs(),
            buf.frames,
            if can_redo { "  [Redo avail]" } else { "" }
        )
    } else {
        "No audio file loaded on this Sound (use Load... or Record Resample)".into()
    };
    painter.text(
        Pos2::new(hdr_r.left() + 10.0, info_y),
        egui::Align2::LEFT_CENTER,
        info_txt,
        FontId::proportional(9.5),
        CONTENT_LOW,
    );

    // Zoom `-` / `+` + Scroll slider on bottom-right of Sampling header
    if project.data.sampling_tab != SamplingTab::Zone && project.data.sampling_tab != SamplingTab::Record {
        let zoom_out_r = Rect::from_center_size(Pos2::new(hdr_r.right() - 120.0, info_y), Vec2::new(16.0, 13.0));
        let zoom_in_r = Rect::from_center_size(Pos2::new(hdr_r.right() - 18.0, info_y), Vec2::new(16.0, 13.0));
        if draw_compact_button(ui, &painter, zoom_out_r, "samp_zm_out", "-", st.sample_zoom > 1.0, CONTENT_MED) {
            st.sample_zoom = (st.sample_zoom * 0.65).max(1.0);
        }
        painter.text(
            Pos2::new(hdr_r.right() - 69.0, info_y),
            egui::Align2::CENTER_CENTER,
            format!("Zoom {:.1}x", st.sample_zoom),
            FontId::proportional(9.0),
            CONTENT_MED,
        );
        if draw_compact_button(ui, &painter, zoom_in_r, "samp_zm_in", "+", st.sample_zoom < 16.0, CONTENT_MED) {
            st.sample_zoom = (st.sample_zoom * 1.5).min(16.0);
        }
    }

    let body_r = Rect::from_min_max(Pos2::new(rect.left(), hdr_r.bottom() + 1.0), rect.max);

    match project.data.sampling_tab {
        SamplingTab::Record => render_sampling_record_tab(ui, project, st, body_r, g_col),
        SamplingTab::Edit => {
            render_sampling_edit_tab(ui, project, st, body_r, g_col, active_buf, action)
        }
        SamplingTab::Slice => {
            render_sampling_slice_tab(ui, project, st, body_r, g_col, active_buf, action)
        }
        SamplingTab::Zone => render_sampling_zone_tab(ui, project, st, body_r, g_col, action),
    }
}

fn ensure_active_sample_buffer(
    st: &mut PatternUiState,
    gi: usize,
    si: usize,
    sample_path: Option<&PathBuf>,
) -> Option<Arc<SampleBuffer>> {
    let path = sample_path?;
    let mut guard = st.caches.lock().ok()?;
    if let Some(stack) = guard.stacks.get(&(gi, si)) {
        if stack.current().path == *path || stack.current().path.to_string_lossy().contains("edited") {
            return Some(Arc::clone(stack.current()));
        }
    }
    if let Ok(loaded) = guard.bank.load_or_get(path) {
        let stack = SampleEditStack::new(Arc::clone(&loaded));
        guard.stacks.insert((gi, si), stack);
        return Some(loaded);
    }
    None
}

fn render_sampling_record_tab(
    ui: &mut egui::Ui,
    project: &mut ForageProject,
    st: &mut PatternUiState,
    body_r: Rect,
    g_col: Color32,
) {
    let painter = ui.painter_at(body_r);
    let top_bar = Rect::from_min_size(body_r.min, Vec2::new(body_r.width(), 32.0));
    painter.rect_filled(top_bar, 0.0, SURFACE_05);
    painter.hline(body_r.x_range(), top_bar.bottom(), Stroke::new(1.0, BLACK));

    let src_lbl = match st.rec_source_idx {
        0 => "Source: Internal Master",
        1 => "Source: Internal Group",
        _ => "Source: Ext In 1-2",
    };
    let src_r = Rect::from_min_size(Pos2::new(top_bar.left() + 8.0, top_bar.top() + 6.0), Vec2::new(142.0, 20.0));
    if draw_compact_button(ui, &painter, src_r, "rec_src", src_lbl, true, CONTENT_HIGH) {
        st.rec_source_idx = (st.rec_source_idx + 1) % 3;
    }

    let mode_r = Rect::from_min_size(Pos2::new(src_r.right() + 8.0, top_bar.top() + 6.0), Vec2::new(98.0, 20.0));
    if draw_compact_button(
        ui,
        &painter,
        mode_r,
        "rec_mode",
        if st.rec_mode_sync { "Mode: Sync" } else { "Mode: Detect" },
        true,
        g_col,
    ) {
        st.rec_mode_sync = !st.rec_mode_sync;
    }

    let param_r = Rect::from_min_size(Pos2::new(mode_r.right() + 8.0, top_bar.top() + 6.0), Vec2::new(112.0, 20.0));
    let param_lbl = if st.rec_mode_sync {
        format!("Length: {:.0} Bars", st.rec_length_bars)
    } else {
        format!("Thresh: {:.0} dB", st.rec_threshold_db)
    };
    let p_resp = ui.interact(param_r, ui.make_persistent_id("rec_param_drag"), Sense::click_and_drag());
    painter.rect_filled(param_r, 2.0, SURFACE_01);
    painter.rect_stroke(param_r, 2.0, Stroke::new(1.0, BORDER_LOW), StrokeKind::Inside);
    painter.text(param_r.center(), egui::Align2::CENTER_CENTER, param_lbl, FontId::proportional(10.0), CONTENT_MED);
    if st.rec_mode_sync && p_resp.clicked() {
        st.rec_length_bars = match st.rec_length_bars as u32 {
            1 => 2.0,
            2 => 4.0,
            4 => 8.0,
            _ => 1.0,
        };
    } else if !st.rec_mode_sync && p_resp.dragged() {
        st.rec_threshold_db = (st.rec_threshold_db - p_resp.drag_delta().y * 0.25).clamp(-60.0, -3.0);
    }

    let mon_r = Rect::from_min_size(Pos2::new(param_r.right() + 8.0, top_bar.top() + 6.0), Vec2::new(72.0, 20.0));
    if draw_compact_button(
        ui,
        &painter,
        mon_r,
        "rec_mon",
        if st.rec_monitoring { "Mon: ON" } else { "Mon: Off" },
        true,
        if st.rec_monitoring { g_col } else { CONTENT_LOW },
    ) {
        st.rec_monitoring = !st.rec_monitoring;
    }

    let rec_r = Rect::from_min_size(Pos2::new(top_bar.right() - 148.0, top_bar.top() + 5.0), Vec2::new(138.0, 22.0));
    let rec_resp = ui.interact(rec_r, ui.make_persistent_id("rec_capture_btn"), Sense::click());
    painter.rect_filled(
        rec_r,
        2.0,
        if st.rec_armed {
            SEMANTIC_RED
        } else if rec_resp.hovered() {
            Color32::from_rgb(0x9A, 0x2B, 0x29)
        } else {
            Color32::from_rgb(0x6E, 0x22, 0x20)
        },
    );
    painter.text(
        rec_r.center(),
        egui::Align2::CENTER_CENTER,
        if st.rec_armed { "Capture Resample..." } else { "● Resample to Pad" },
        FontId::proportional(10.5),
        Color32::WHITE,
    );
    if rec_resp.clicked() {
        let gi = project.data.active_group_idx;
        let si = project.data.active_sound_idx;
        let out_wav = std::env::temp_dir().join(format!("forage_resample_g{}_s{}.wav", gi + 1, si + 1));
        let bars = st.rec_length_bars.round().max(1.0) as u32;
        let res = if let Ok(mut guard) = st.caches.lock() {
            bounce_project_wav(&out_wav, project, &mut guard.bank, 44_100, bars)
        } else {
            Err("SampleBank lock unavailable".into())
        };
        match res {
            Ok(b) => {
                project.assign_sample_to_sound(si, b.path.clone(), Some(format!("Resample {}", si + 1)));
                if let Ok(mut guard) = st.caches.lock() {
                    guard.stacks.remove(&(gi, si));
                }
                project.data.sampling_tab = SamplingTab::Edit;
                st.set_status(ui.ctx(), format!("Resampled {} frames -> Sound {}", b.frames, si + 1));
            }
            Err(e) => st.set_status(ui.ctx(), format!("Resample failed: {e}")),
        }
    }

    // Monitor preview pane
    let scope_r = Rect::from_min_max(Pos2::new(body_r.left() + 8.0, top_bar.bottom() + 8.0), Pos2::new(body_r.right() - 8.0, body_r.bottom() - 8.0));
    painter.rect_filled(scope_r, 2.0, SURFACE_DEEP);
    painter.rect_stroke(scope_r, 2.0, Stroke::new(1.0, BORDER_SUB), StrokeKind::Inside);
    painter.hline(scope_r.x_range(), scope_r.center().y, Stroke::new(1.0, BORDER_SUB));

    if !st.rec_mode_sync {
        let thr_norm = ((st.rec_threshold_db + 60.0) / 57.0).clamp(0.0, 1.0);
        let ty = scope_r.bottom() - thr_norm * scope_r.height();
        painter.hline(scope_r.x_range(), ty, Stroke::new(1.0, with_alpha(SEMANTIC_RED, 160)));
        painter.text(
            Pos2::new(scope_r.left() + 6.0, ty - 3.0),
            egui::Align2::LEFT_BOTTOM,
            format!("Threshold {:.0} dB", st.rec_threshold_db),
            FontId::proportional(9.5),
            SEMANTIC_RED,
        );
    }
    painter.text(
        scope_r.center(),
        egui::Align2::CENTER_CENTER,
        if st.rec_source_idx < 2 {
            "Ready to resample active Pattern / Group audio into the selected Sound pad."
        } else {
            "External Input Monitor (select Internal Master for instant bounce resample)."
        },
        FontId::proportional(11.0),
        CONTENT_LOW,
    );
}

fn render_sampling_edit_tab(
    ui: &mut egui::Ui,
    project: &mut ForageProject,
    st: &mut PatternUiState,
    body_r: Rect,
    g_col: Color32,
    active_buf: Option<Arc<SampleBuffer>>,
    action: &mut PatternAction,
) {
    let painter = ui.painter_at(body_r);
    let gi = project.data.active_group_idx;
    let si = project.data.active_sound_idx;
    let base_note = project.active_sound().base_note;

    let toolbar_h = 32.0;
    let scroll_h = if st.sample_zoom > 1.01 { 14.0 } else { 0.0 };
    let wave_r = Rect::from_min_max(
        Pos2::new(body_r.left() + 8.0, body_r.top() + 8.0),
        Pos2::new(body_r.right() - 8.0, body_r.bottom() - toolbar_h - scroll_h - 8.0),
    );
    let toolbar_r = Rect::from_min_size(
        Pos2::new(body_r.left(), body_r.bottom() - toolbar_h),
        Vec2::new(body_r.width(), toolbar_h),
    );

    painter.rect_filled(wave_r, 2.0, SURFACE_DEEP);
    painter.rect_stroke(wave_r, 2.0, Stroke::new(1.0, BORDER_SUB), StrokeKind::Inside);

    if let Some(buf) = &active_buf {
        let (vis_start, vis_end) = visible_frame_range(buf.frames, st.sample_zoom, st.sample_scroll);
        draw_stereo_waveform(&painter, wave_r, buf, vis_start, vis_end, g_col);

        // Trim / Selection Start & End markers
        let sx = frame_to_x(
            (st.trim_start_norm * buf.frames as f32).round() as usize,
            vis_start,
            vis_end,
            wave_r,
        );
        let ex = frame_to_x(
            (st.trim_end_norm * buf.frames as f32).round() as usize,
            vis_start,
            vis_end,
            wave_r,
        );
        if let Some(x_s) = sx {
            if x_s > wave_r.left() {
                painter.rect_filled(
                    Rect::from_min_max(wave_r.min, Pos2::new(x_s, wave_r.bottom())),
                    0.0,
                    PE_SHADE_END,
                );
            }
            painter.vline(x_s, wave_r.y_range(), Stroke::new(1.5, SEMANTIC_ORANGE));
            let s_hndl = Rect::from_min_size(Pos2::new(x_s, wave_r.top()), Vec2::new(14.0, 14.0));
            painter.rect_filled(s_hndl, 1.0, SEMANTIC_ORANGE);
            painter.text(s_hndl.center(), egui::Align2::CENTER_CENTER, "S", FontId::proportional(9.0), CONTENT_DARK);
            let s_resp = ui.interact(s_hndl.expand(4.0), ui.make_persistent_id("edit_trim_s"), Sense::drag());
            if s_resp.dragged() {
                if let Some(ptr) = ui.ctx().pointer_latest_pos() {
                    let f = x_to_frame(ptr.x, vis_start, vis_end, wave_r) as f32 / buf.frames.max(1) as f32;
                    st.trim_start_norm = f.clamp(0.0, (st.trim_end_norm - 0.01).max(0.0));
                }
            }
        }
        if let Some(x_e) = ex {
            if x_e < wave_r.right() {
                painter.rect_filled(
                    Rect::from_min_max(Pos2::new(x_e, wave_r.top()), wave_r.max),
                    0.0,
                    PE_SHADE_END,
                );
            }
            painter.vline(x_e, wave_r.y_range(), Stroke::new(1.5, Color32::WHITE));
            let e_hndl = Rect::from_min_size(Pos2::new(x_e - 14.0, wave_r.top()), Vec2::new(14.0, 14.0));
            painter.rect_filled(e_hndl, 1.0, Color32::WHITE);
            painter.text(e_hndl.center(), egui::Align2::CENTER_CENTER, "E", FontId::proportional(9.0), CONTENT_DARK);
            let e_resp = ui.interact(e_hndl.expand(4.0), ui.make_persistent_id("edit_trim_e"), Sense::drag());
            if e_resp.dragged() {
                if let Some(ptr) = ui.ctx().pointer_latest_pos() {
                    let f = x_to_frame(ptr.x, vis_start, vis_end, wave_r) as f32 / buf.frames.max(1) as f32;
                    st.trim_end_norm = f.clamp((st.trim_start_norm + 0.01).min(1.0), 1.0);
                }
            }
        }

        if scroll_h > 0.0 {
            let sr_r = Rect::from_min_size(Pos2::new(wave_r.left(), wave_r.bottom() + 2.0), Vec2::new(wave_r.width(), 10.0));
            render_waveform_scrollbar(ui, &painter, sr_r, &mut st.sample_scroll, st.sample_zoom);
        }
    } else {
        painter.text(
            wave_r.center(),
            egui::Align2::CENTER_CENTER,
            "No sample loaded. Click 'Load...' or 'Bounce Synth Pad' below to edit waveform.",
            FontId::proportional(11.0),
            CONTENT_LOW,
        );
    }

    // Bottom DSP Toolbar
    painter.rect_filled(toolbar_r, 0.0, SURFACE_05);
    painter.hline(body_r.x_range(), toolbar_r.top(), Stroke::new(1.0, BLACK));

    let mut bx = toolbar_r.left() + 8.0;
    let by = toolbar_r.top() + 6.0;
    let prehear_r = Rect::from_min_size(Pos2::new(bx, by), Vec2::new(66.0, 20.0));
    if draw_compact_button(ui, &painter, prehear_r, "edit_prehear", "Prehear", true, g_col) {
        *action = PatternAction::TriggerSound(si, base_note);
    }
    bx += 72.0;

    let has_buf = active_buf.is_some();
    let total_frames = active_buf.as_ref().map(|b| b.frames).unwrap_or(0);
    let sel_start = (st.trim_start_norm * total_frames as f32).round() as usize;
    let sel_end = ((st.trim_end_norm * total_frames as f32).round() as usize).max(sel_start + 1);

    let mut pending_op: Option<SampleEditOp> = None;
    for (key, label, op) in [
        ("norm", "Normalize", SampleEditOp::Normalize { target_peak: 0.98 }),
        ("trunc", "Truncate", SampleEditOp::Trim { start_frame: sel_start, end_frame: sel_end }),
        ("rev", "Reverse", SampleEditOp::Reverse),
        ("fin", "Fade In", SampleEditOp::FadeIn { frames: (total_frames / 8).max(64) }),
        ("fout", "Fade Out", SampleEditOp::FadeOut { frames: (total_frames / 6).max(64) }),
        ("sil", "Silence", SampleEditOp::Silence { start_frame: sel_start, end_frame: sel_end }),
    ] {
        let w = (label.len() as f32 * 6.5 + 16.0).max(58.0);
        let br = Rect::from_min_size(Pos2::new(bx, by), Vec2::new(w, 20.0));
        if draw_compact_button(ui, &painter, br, ("edit_dsp", key), label, has_buf, CONTENT_HIGH) {
            pending_op = Some(op);
        }
        bx += w + 6.0;
    }

    if let Some(op) = pending_op {
        let mut applied_trim = false;
        let mut applied_edit = false;
        if let Ok(mut guard) = st.caches.lock() {
            if let Some(stack) = guard.stacks.get_mut(&(gi, si)) {
                let next_buf = apply_sample_edit(stack, op);
                guard.bank.insert((*next_buf).clone());
                applied_trim = matches!(op, SampleEditOp::Trim { .. });
                applied_edit = true;
            }
        }
        if applied_trim {
            st.trim_start_norm = 0.0;
            st.trim_end_norm = 1.0;
        }
        if applied_edit {
            st.set_status(ui.ctx(), "Applied non-destructive edit (Undo available)");
        }
    } else if !has_buf {
        let render_r = Rect::from_min_size(Pos2::new(toolbar_r.right() - 148.0, by), Vec2::new(140.0, 20.0));
        if draw_compact_button(ui, &painter, render_r, "edit_bounce_pad", "Bounce Pad to Sample", true, g_col) {
            let out_wav = std::env::temp_dir().join(format!("forage_pad_{}.wav", si + 1));
            let res = if let Ok(mut guard) = st.caches.lock() {
                bounce_project_wav(&out_wav, project, &mut guard.bank, 44_100, 1)
            } else {
                Err("Lock failed".into())
            };
            if let Ok(b) = res {
                project.assign_sample_to_sound(si, b.path, Some(format!("Sound {} Samp", si + 1)));
                if let Ok(mut guard) = st.caches.lock() {
                    guard.stacks.remove(&(gi, si));
                }
            }
        }
    }
}

fn render_sampling_slice_tab(
    ui: &mut egui::Ui,
    project: &mut ForageProject,
    st: &mut PatternUiState,
    body_r: Rect,
    g_col: Color32,
    active_buf: Option<Arc<SampleBuffer>>,
    action: &mut PatternAction,
) {
    let painter = ui.painter_at(body_r);
    let si = project.data.active_sound_idx;

    let ctrl_r = Rect::from_min_size(body_r.min, Vec2::new(body_r.width(), 32.0));
    painter.rect_filled(ctrl_r, 0.0, SURFACE_05);
    painter.hline(body_r.x_range(), ctrl_r.bottom(), Stroke::new(1.0, BLACK));

    let mut trigger_detect = false;
    let trans_r = Rect::from_min_size(Pos2::new(ctrl_r.left() + 8.0, ctrl_r.top() + 6.0), Vec2::new(72.0, 20.0));
    let grid_r_btn = Rect::from_min_size(Pos2::new(trans_r.right() + 4.0, ctrl_r.top() + 6.0), Vec2::new(56.0, 20.0));

    if draw_compact_button(ui, &painter, trans_r, "slc_mode_trans", "Transient", !st.slice_grid_mode, g_col) {
        st.slice_grid_mode = false;
        trigger_detect = true;
    }
    if draw_compact_button(ui, &painter, grid_r_btn, "slc_mode_grid", "Grid", st.slice_grid_mode, g_col) {
        st.slice_grid_mode = true;
        trigger_detect = true;
    }

    let mut cx = grid_r_btn.right() + 10.0;
    if !st.slice_grid_mode {
        let sens_r = Rect::from_min_size(Pos2::new(cx, ctrl_r.top() + 6.0), Vec2::new(146.0, 20.0));
        let sens_resp = ui.interact(sens_r, ui.make_persistent_id("slc_sens_slider"), Sense::click_and_drag());
        painter.rect_filled(sens_r, 2.0, SURFACE_01);
        let fill_w = sens_r.width() * st.slice_sensitivity.clamp(0.0, 1.0);
        painter.rect_filled(Rect::from_min_size(sens_r.min, Vec2::new(fill_w, sens_r.height())), 2.0, with_alpha(g_col, 95));
        painter.rect_stroke(sens_r, 2.0, Stroke::new(1.0, BORDER_LOW), StrokeKind::Inside);
        painter.text(
            sens_r.center(),
            egui::Align2::CENTER_CENTER,
            format!("Sensitivity: {:.0}%", st.slice_sensitivity * 100.0),
            FontId::proportional(10.0),
            CONTENT_HIGH,
        );
        if sens_resp.clicked() || sens_resp.dragged() {
            if let Some(ptr) = sens_resp.interact_pointer_pos() {
                st.slice_sensitivity = ((ptr.x - sens_r.left()) / sens_r.width()).clamp(0.0, 1.0);
                trigger_detect = true;
            }
        }
        cx += 156.0;
    } else {
        for count in [4usize, 8, 16, 32] {
            let cr = Rect::from_min_size(Pos2::new(cx, ctrl_r.top() + 6.0), Vec2::new(30.0, 20.0));
            let active = st.slice_grid_count == count;
            if draw_compact_button(ui, &painter, cr, ("slc_grid_cnt", count), &format!("{count}"), active || true, if active { g_col } else { CONTENT_MED }) {
                st.slice_grid_count = count;
                trigger_detect = true;
            }
            if active {
                painter.rect_stroke(cr, 2.0, Stroke::new(1.0, g_col), StrokeKind::Inside);
            }
            cx += 34.0;
        }
    }

    let det_r = Rect::from_min_size(Pos2::new(cx + 4.0, ctrl_r.top() + 6.0), Vec2::new(62.0, 20.0));
    if draw_compact_button(ui, &painter, det_r, "slc_detect_btn", "Detect", active_buf.is_some(), CONTENT_HIGH) {
        trigger_detect = true;
    }

    let slices_vec = project.active_sound().active_slices.clone();
    if trigger_detect || (active_buf.is_some() && slices_vec.is_empty()) {
        if let Some(buf) = &active_buf {
            let grid_opt = if st.slice_grid_mode { Some(st.slice_grid_count) } else { None };
            project.detect_slices_on_active(buf, st.slice_sensitivity, grid_opt);
        }
    }

    let apply_r = Rect::from_min_size(Pos2::new(ctrl_r.right() - 126.0, ctrl_r.top() + 6.0), Vec2::new(118.0, 20.0));
    if draw_compact_button(ui, &painter, apply_r, "slc_apply_grp", "Apply to Group", active_buf.is_some(), g_col) {
        if let Some(buf) = &active_buf {
            let applied = if let Ok(mut guard) = st.caches.lock() {
                project.apply_slices_to_group(buf, Some(&mut guard.bank))
            } else {
                project.apply_slices_to_group(buf, None)
            };
            st.set_status(ui.ctx(), format!("Applied {applied} slices to Group Pads 1..{applied}"));
        }
    }

    let slices_now = project.active_sound().active_slices.clone();
    painter.text(
        Pos2::new(apply_r.left() - 10.0, ctrl_r.center().y),
        egui::Align2::RIGHT_CENTER,
        format!("{} slices", slices_now.len()),
        FontId::proportional(10.0),
        CONTENT_MED,
    );

    // Waveform with slice markers
    let scroll_h = if st.sample_zoom > 1.01 { 14.0 } else { 0.0 };
    let wave_r = Rect::from_min_max(
        Pos2::new(body_r.left() + 8.0, ctrl_r.bottom() + 8.0),
        Pos2::new(body_r.right() - 8.0, body_r.bottom() - scroll_h - 8.0),
    );
    painter.rect_filled(wave_r, 2.0, SURFACE_DEEP);
    painter.rect_stroke(wave_r, 2.0, Stroke::new(1.0, BORDER_SUB), StrokeKind::Inside);

    if let Some(buf) = &active_buf {
        let (vis_start, vis_end) = visible_frame_range(buf.frames, st.sample_zoom, st.sample_scroll);
        draw_stereo_waveform(&painter, wave_r, buf, vis_start, vis_end, g_col);

        for (i, &sf) in slices_now.iter().enumerate() {
            if let Some(sx) = frame_to_x(sf, vis_start, vis_end, wave_r) {
                let is_sel = st.selected_slice == Some(i);
                let marker_col = if is_sel { Color32::WHITE } else { g_col };
                painter.vline(sx, wave_r.y_range(), Stroke::new(if is_sel { 2.0 } else { 1.2 }, marker_col));
                let tag_r = Rect::from_min_size(Pos2::new(sx, wave_r.top() + 2.0), Vec2::new(16.0, 13.0));
                painter.rect_filled(tag_r, 1.0, marker_col);
                painter.text(
                    tag_r.center(),
                    egui::Align2::CENTER_CENTER,
                    format!("{}", i + 1),
                    FontId::proportional(8.5),
                    CONTENT_DARK,
                );
            }
        }

        let w_resp = ui.interact(wave_r, ui.make_persistent_id("slc_wave_click"), Sense::click());
        if w_resp.clicked() && !slices_now.is_empty() {
            if let Some(ptr) = w_resp.interact_pointer_pos() {
                let clicked_frame = x_to_frame(ptr.x, vis_start, vis_end, wave_r);
                let s_idx = slices_now
                    .iter()
                    .rposition(|&sf| sf <= clicked_frame)
                    .unwrap_or(0);
                st.selected_slice = Some(s_idx);
                let target_pad = s_idx.min(SOUNDS_PER_GROUP - 1);
                let pitch = project.active_group().sounds[target_pad].base_note;
                *action = PatternAction::TriggerSound(si, pitch);
            }
        }

        if scroll_h > 0.0 {
            let sr_r = Rect::from_min_size(Pos2::new(wave_r.left(), wave_r.bottom() + 2.0), Vec2::new(wave_r.width(), 10.0));
            render_waveform_scrollbar(ui, &painter, sr_r, &mut st.sample_scroll, st.sample_zoom);
        }
    } else {
        painter.text(
            wave_r.center(),
            egui::Align2::CENTER_CENTER,
            "Load a sample to detect transient or grid slices and map them to Pads 1..16.",
            FontId::proportional(11.0),
            CONTENT_LOW,
        );
    }
}

fn render_sampling_zone_tab(
    ui: &mut egui::Ui,
    project: &mut ForageProject,
    st: &mut PatternUiState,
    body_r: Rect,
    g_col: Color32,
    action: &mut PatternAction,
) {
    let painter = ui.painter_at(body_r);
    let gi = project.data.active_group_idx;
    let si = project.data.active_sound_idx;

    let top_bar = Rect::from_min_size(body_r.min, Vec2::new(body_r.width(), 28.0));
    let inspector_h = 38.0;
    let kb_h = 26.0;
    let inspector_r = Rect::from_min_size(
        Pos2::new(body_r.left(), body_r.bottom() - inspector_h),
        Vec2::new(body_r.width(), inspector_h),
    );
    let kb_row_r = Rect::from_min_size(
        Pos2::new(body_r.left() + 28.0, inspector_r.top() - kb_h),
        Vec2::new((body_r.width() - 28.0).max(100.0), kb_h),
    );
    let vel_axis_r = Rect::from_min_max(
        Pos2::new(body_r.left(), top_bar.bottom() + 1.0),
        Pos2::new(body_r.left() + 28.0, kb_row_r.top()),
    );
    let map_r = Rect::from_min_max(
        Pos2::new(vel_axis_r.right(), top_bar.bottom() + 1.0),
        Pos2::new(body_r.right(), kb_row_r.top()),
    );

    // Top bar: `+ Add Zone`, `- Remove Zone`, Zone selector pills
    painter.rect_filled(top_bar, 0.0, SURFACE_05);
    painter.hline(body_r.x_range(), top_bar.bottom(), Stroke::new(1.0, BLACK));

    let add_z_r = Rect::from_min_size(Pos2::new(top_bar.left() + 8.0, top_bar.top() + 4.0), Vec2::new(78.0, 20.0));
    let rem_z_r = Rect::from_min_size(Pos2::new(add_z_r.right() + 6.0, top_bar.top() + 4.0), Vec2::new(92.0, 20.0));
    if draw_compact_button(ui, &painter, add_z_r, "zone_add", "+ Add Zone", true, g_col) {
        let sp = project.active_sound().sample_path.clone().unwrap_or_default();
        let root = project.active_sound().base_note.clamp(36, 84);
        project.add_zone_to_active(ZoneEntry {
            sample_path: sp,
            root_note: root,
            low_note: 36,
            high_note: 84,
            low_vel: 1,
            high_vel: 127,
            ..Default::default()
        });
        st.selected_zone_idx = project.active_sound().zones.zones.len().saturating_sub(1);
    }

    let zones_len = project.active_sound().zones.zones.len();
    if draw_compact_button(ui, &painter, rem_z_r, "zone_rem", "- Remove Zone", zones_len > 0, CONTENT_HIGH) {
        let idx = st.selected_zone_idx.min(zones_len.saturating_sub(1));
        project.remove_zone_from_active(idx);
        st.selected_zone_idx = st.selected_zone_idx.saturating_sub(1);
    }

    let mut px = rem_z_r.right() + 10.0;
    for zi in 0..zones_len {
        if px + 56.0 > top_bar.right() {
            break;
        }
        let zr = Rect::from_min_size(Pos2::new(px, top_bar.top() + 4.0), Vec2::new(54.0, 20.0));
        let sel = st.selected_zone_idx == zi;
        if draw_compact_button(ui, &painter, zr, ("zone_pill", zi), &format!("Zone {}", zi + 1), true, if sel { g_col } else { CONTENT_MED }) {
            st.selected_zone_idx = zi;
        }
        if sel {
            painter.rect_stroke(zr, 2.0, Stroke::new(1.0, g_col), StrokeKind::Inside);
        }
        px += 58.0;
    }

    // Velocity Axis (0..127)
    painter.rect_filled(vel_axis_r, 0.0, SURFACE_05);
    for (v, lbl) in [(127, "127"), (96, "96"), (64, "64"), (32, "32"), (0, "0")] {
        let y = vel_axis_r.bottom() - (v as f32 / 127.0) * vel_axis_r.height();
        painter.text(Pos2::new(vel_axis_r.right() - 4.0, y), egui::Align2::RIGHT_CENTER, lbl, FontId::proportional(8.5), CONTENT_SUB);
        painter.hline(map_r.x_range(), y, Stroke::new(1.0, TIME_GRID_STEP_LINE));
    }

    // Zone Map Grid (`C2..C6`, MIDI 36..84)
    painter.rect_filled(map_r, 0.0, SURFACE_DEEP);
    let num_keys = 49usize;
    let kw = map_r.width() / num_keys as f32;
    for k in 0..num_keys {
        let midi = 36 + k as u8;
        let x = map_r.left() + k as f32 * kw;
        let is_black = matches!(midi % 12, 1 | 3 | 6 | 8 | 10);
        if is_black {
            painter.rect_filled(
                Rect::from_min_size(Pos2::new(x, map_r.top()), Vec2::new(kw, map_r.height())),
                0.0,
                Color32::from_rgba_unmultiplied(0, 0, 0, 45),
            );
        }
        if midi % 12 == 0 {
            painter.vline(x, map_r.y_range(), Stroke::new(1.0, BORDER_LOW));
        }
    }

    let zones = project.active_sound().zones.zones.clone();
    let sel_zi = st.selected_zone_idx.min(zones.len().saturating_sub(1));
    for (zi, z) in zones.iter().enumerate() {
        let lo_k = z.low_note.clamp(36, 84);
        let hi_k = z.high_note.clamp(lo_k, 84);
        let x0 = map_r.left() + (lo_k - 36) as f32 * kw;
        let x1 = map_r.left() + (hi_k - 36 + 1) as f32 * kw;
        let y_bot = map_r.bottom() - (z.low_vel.min(127) as f32 / 127.0) * map_r.height();
        let y_top = map_r.bottom() - (z.high_vel.max(z.low_vel).min(127) as f32 / 127.0) * map_r.height();
        let zr = Rect::from_min_max(Pos2::new(x0, y_top), Pos2::new(x1.max(x0 + 6.0), y_bot.max(y_top + 6.0)));
        let is_sel = zi == sel_zi;
        painter.rect_filled(
            zr,
            1.0,
            if is_sel {
                Color32::from_rgba_unmultiplied(112, 112, 112, 64)
            } else {
                with_alpha(g_col, 42)
            },
        );
        if is_sel {
            painter.rect_filled(zr, 1.0, with_alpha(g_col, 65));
        }
        painter.rect_stroke(
            zr,
            1.0,
            Stroke::new(if is_sel { 1.5 } else { 1.0 }, if is_sel { g_col } else { with_alpha(g_col, 150) }),
            StrokeKind::Inside,
        );
        if z.root_note >= 36 && z.root_note <= 84 {
            let rx = map_r.left() + (z.root_note - 36) as f32 * kw + kw * 0.5;
            painter.vline(rx, zr.y_range(), Stroke::new(1.5, Color32::WHITE));
        }
        painter.text(
            Pos2::new(zr.left() + 4.0, zr.top() + 3.0),
            egui::Align2::LEFT_TOP,
            format!("Z{} ({}-{})", zi + 1, midi_note_name(z.low_note), midi_note_name(z.high_note)),
            FontId::proportional(9.0),
            CONTENT_HIGH,
        );
        if ui.interact(zr, ui.make_persistent_id(("zone_rect", zi)), Sense::click()).clicked() {
            st.selected_zone_idx = zi;
        }
    }

    // Horizontal C2..C6 Piano Keyboard (`rgb(53,53,53)` / `rgb(47,47,47)` keys)
    let active_root = zones.get(sel_zi).map(|z| z.root_note).unwrap_or(project.active_sound().base_note);
    for k in 0..num_keys {
        let midi = 36 + k as u8;
        let x = kb_row_r.left() + k as f32 * kw;
        let kr = Rect::from_min_size(Pos2::new(x, kb_row_r.top()), Vec2::new(kw, kb_row_r.height()));
        let is_black = matches!(midi % 12, 1 | 3 | 6 | 8 | 10);
        let col = if midi == active_root {
            g_col
        } else if is_black {
            Color32::from_rgb(47, 47, 47)
        } else {
            Color32::from_rgb(53, 53, 53)
        };
        painter.rect_filled(kr, 0.0, col);
        painter.rect_stroke(kr, 0.0, Stroke::new(0.8, BLACK), StrokeKind::Inside);
        if let Some(c_lbl) = zone_keyboard_c_label(midi) {
            painter.text(
                Pos2::new(kr.center().x, kr.bottom() - 2.0),
                egui::Align2::CENTER_BOTTOM,
                c_lbl,
                FontId::proportional(7.5),
                if midi == active_root { CONTENT_DARK } else { CONTENT_MED },
            );
        }
        if ui.interact(kr, ui.make_persistent_id(("zone_kb_key", k)), Sense::click()).clicked() {
            *action = PatternAction::TriggerSound(si, midi);
        }
    }

    // Bottom Zone Inspector Strip (Low/High Key, Root, Low/High Vel, Tune, Gain, Pan)
    painter.rect_filled(inspector_r, 0.0, SURFACE_05);
    painter.hline(body_r.x_range(), inspector_r.top(), Stroke::new(1.0, BLACK));

    if let Some(mut z) = zones.get(sel_zi).cloned() {
        let mut changed = false;
        let mut ix = inspector_r.left() + 8.0;
        let iy = inspector_r.top() + 8.0;

        let mut u8_drag = |label: &str, val: &mut u8, min: u8, max: u8, fmt_note: bool| {
            let r = Rect::from_min_size(Pos2::new(ix, iy), Vec2::new(82.0, 22.0));
            let resp = ui.interact(r, ui.make_persistent_id(("z_u8", label)), Sense::drag());
            painter.rect_filled(r, 2.0, SURFACE_01);
            painter.rect_stroke(r, 2.0, Stroke::new(1.0, BORDER_LOW), StrokeKind::Inside);
            let vtxt = if fmt_note { midi_note_name(*val) } else { format!("{val}") };
            painter.text(r.center(), egui::Align2::CENTER_CENTER, format!("{label}: {vtxt}"), FontId::proportional(9.5), CONTENT_HIGH);
            if resp.dragged() {
                let d = (-resp.drag_delta().y * 0.35).round() as i32;
                if d != 0 {
                    *val = (*val as i32 + d).clamp(min as i32, max as i32) as u8;
                    changed = true;
                }
            }
            ix += 86.0;
        };

        u8_drag("LoKey", &mut z.low_note, 0, z.high_note, true);
        u8_drag("HiKey", &mut z.high_note, z.low_note, 127, true);
        u8_drag("Root", &mut z.root_note, 0, 127, true);
        u8_drag("LoVel", &mut z.low_vel, 1, z.high_vel, false);
        u8_drag("HiVel", &mut z.high_vel, z.low_vel, 127, false);

        let mut f32_drag = |label: &str, val: &mut f32, min: f32, max: f32, sens: f32, unit: &str| {
            if ix + 78.0 > inspector_r.right() {
                return;
            }
            let r = Rect::from_min_size(Pos2::new(ix, iy), Vec2::new(76.0, 22.0));
            let resp = ui.interact(r, ui.make_persistent_id(("z_f32", label)), Sense::drag());
            painter.rect_filled(r, 2.0, SURFACE_01);
            painter.rect_stroke(r, 2.0, Stroke::new(1.0, BORDER_LOW), StrokeKind::Inside);
            painter.text(r.center(), egui::Align2::CENTER_CENTER, format!("{label}: {val:+.1}{unit}"), FontId::proportional(9.5), CONTENT_HIGH);
            if resp.dragged() {
                let d = -resp.drag_delta().y * sens;
                if d.abs() > 1e-4 {
                    *val = (*val + d).clamp(min, max);
                    changed = true;
                }
            }
            ix += 80.0;
        };

        f32_drag("Tune", &mut z.tune_semi, -24.0, 24.0, 0.15, "st");
        f32_drag("Gain", &mut z.gain_db, -24.0, 12.0, 0.15, "dB");
        f32_drag("Pan", &mut z.pan, -1.0, 1.0, 0.01, "");

        if changed {
            project.apply_tx("Edit Zone Entry", |d| {
                if let Some(target) = d.groups[gi].sounds[si].zones.zones.get_mut(sel_zi) {
                    *target = z;
                }
            });
        }
    } else {
        painter.text(
            inspector_r.center(),
            egui::Align2::CENTER_CENTER,
            "No Zones on this Sound — click '+ Add Zone' above to map Key & Velocity ranges.",
            FontId::proportional(10.0),
            CONTENT_LOW,
        );
    }
}

// ---------------------------------------------------------------------------
// Shared Helpers (Swatches, Waveforms, Actions)
// ---------------------------------------------------------------------------

fn render_color_swatch_picker(ui: &mut egui::Ui, current: usize) -> Option<usize> {
    let mut picked = None;
    for row in 0..2 {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(3.0);
            for col in 0..8 {
                let idx = row * 8 + col;
                let c = PALETTE_1[idx];
                let (r, resp) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::click());
                let p = ui.painter();
                p.rect_filled(r, 2.0, c);
                if idx == current % 16 {
                    p.rect_stroke(r, 2.0, Stroke::new(1.5, Color32::WHITE), StrokeKind::Inside);
                } else if resp.hovered() {
                    p.rect_stroke(r, 2.0, Stroke::new(1.0, Color32::WHITE), StrokeKind::Inside);
                }
                if resp.clicked() {
                    picked = Some(idx);
                }
            }
        });
    }
    picked
}

fn draw_compact_button(
    ui: &mut egui::Ui,
    painter: &egui::Painter,
    rect: Rect,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    label: &str,
    enabled: bool,
    accent: Color32,
) -> bool {
    let resp = ui.interact(
        rect,
        ui.make_persistent_id(id_salt),
        if enabled { Sense::click() } else { Sense::hover() },
    );
    painter.rect_filled(
        rect,
        2.0,
        if !enabled {
            SURFACE_00
        } else if resp.hovered() {
            SURFACE_02
        } else {
            SURFACE_01
        },
    );
    painter.rect_stroke(rect, 2.0, Stroke::new(1.0, BORDER_LOW), StrokeKind::Inside);
    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        FontId::proportional(10.0),
        if enabled { accent } else { CONTENT_SUB },
    );
    enabled && resp.clicked()
}

fn visible_frame_range(total_frames: usize, zoom: f32, scroll: f32) -> (usize, usize) {
    if total_frames == 0 {
        return (0, 0);
    }
    let vis_len = ((total_frames as f32) / zoom.max(1.0)).round().max(16.0) as usize;
    let vis_len = vis_len.min(total_frames);
    let max_start = total_frames.saturating_sub(vis_len);
    let start = ((max_start as f32) * scroll.clamp(0.0, 1.0)).round() as usize;
    (start, (start + vis_len).min(total_frames))
}

fn frame_to_x(frame: usize, vis_start: usize, vis_end: usize, rect: Rect) -> Option<f32> {
    if vis_end <= vis_start || frame < vis_start || frame > vis_end {
        return None;
    }
    let norm = (frame - vis_start) as f32 / (vis_end - vis_start) as f32;
    Some(rect.left() + norm * rect.width())
}

fn x_to_frame(x: f32, vis_start: usize, vis_end: usize, rect: Rect) -> usize {
    if vis_end <= vis_start {
        return 0;
    }
    let norm = ((x - rect.left()) / rect.width().max(1.0)).clamp(0.0, 1.0);
    vis_start + (norm * (vis_end - vis_start) as f32).round() as usize
}

fn draw_stereo_waveform(
    painter: &egui::Painter,
    rect: Rect,
    buf: &SampleBuffer,
    vis_start: usize,
    vis_end: usize,
    color: Color32,
) {
    let mid_l = rect.top() + rect.height() * 0.25;
    let mid_r = rect.top() + rect.height() * 0.75;
    let half_h = (rect.height() * 0.22).max(4.0);
    painter.hline(rect.x_range(), mid_l, Stroke::new(0.8, BORDER_SUB));
    painter.hline(rect.x_range(), mid_r, Stroke::new(0.8, BORDER_SUB));
    painter.hline(rect.x_range(), rect.center().y, Stroke::new(1.0, BLACK));

    if vis_end <= vis_start || buf.frames == 0 {
        return;
    }
    let cols = rect.width().floor().max(1.0) as usize;
    let vis_frames = vis_end - vis_start;
    let body_col = with_alpha(color, 195);

    for px in 0..cols {
        let f0 = vis_start + (px * vis_frames) / cols;
        let f1 = (vis_start + ((px + 1) * vis_frames) / cols).max(f0 + 1).min(buf.frames);
        let step = ((f1 - f0) / 16).max(1);
        let (mut min_l, mut max_l, mut min_r, mut max_r) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
        let mut f = f0;
        while f < f1 {
            let l = buf.data[f * 2];
            let r = buf.data[f * 2 + 1];
            min_l = min_l.min(l);
            max_l = max_l.max(l);
            min_r = min_r.min(r);
            max_r = max_r.max(r);
            f += step;
        }
        let x = rect.left() + px as f32 + 0.5;
        painter.vline(
            x,
            (mid_l - max_l * half_h)..=(mid_l - min_l * half_h),
            Stroke::new(1.0, body_col),
        );
        painter.vline(
            x,
            (mid_r - max_r * half_h)..=(mid_r - min_r * half_h),
            Stroke::new(1.0, body_col),
        );
    }
}

fn render_waveform_scrollbar(
    ui: &mut egui::Ui,
    painter: &egui::Painter,
    rect: Rect,
    scroll: &mut f32,
    zoom: f32,
) {
    painter.rect_filled(rect, 2.0, SURFACE_00);
    let thumb_w = (rect.width() / zoom.max(1.0)).clamp(18.0, rect.width());
    let track = (rect.width() - thumb_w).max(1.0);
    let thumb_x = rect.left() + scroll.clamp(0.0, 1.0) * track;
    let thumb_r = Rect::from_min_size(Pos2::new(thumb_x, rect.top() + 1.0), Vec2::new(thumb_w, rect.height() - 2.0));
    painter.rect_filled(thumb_r, 2.0, SURFACE_03);
    let resp = ui.interact(rect, ui.make_persistent_id("wave_scroll_bar"), Sense::click_and_drag());
    if resp.dragged() {
        *scroll = (*scroll + resp.drag_delta().x / track).clamp(0.0, 1.0);
    }
}

fn duplicate_active_group(project: &mut ForageProject) {
    if project.data.groups.len() >= combine_synth::model::MAX_GROUPS {
        return;
    }
    project.apply_tx("Duplicate Group", |d| {
        let idx = d.groups.len();
        let src_idx = d.active_group_idx.min(d.groups.len().saturating_sub(1));
        let mut cloned = d.groups[src_idx].clone();
        let letter = (b'A' + (idx as u8 % 8)) as char;
        cloned.id_label = format!("{letter}1");
        cloned.name = format!("{} Copy", cloned.name);
        d.groups.push(cloned);
        for sc in &mut d.scenes {
            sc.group_patterns.push(None);
        }
        d.active_group_idx = idx;
    });
}

fn randomize_active_pattern(project: &mut ForageProject) {
    project.apply_tx("Randomize Pattern", |d| {
        let gi = d.active_group_idx.min(d.groups.len().saturating_sub(1));
        let g = &mut d.groups[gi];
        if g.patterns.is_empty() {
            g.patterns.push(Pattern::empty("Pattern 1"));
        }
        let pi = g.active_pattern_idx.min(g.patterns.len() - 1);
        let pat = &mut g.patterns[pi];
        pat.notes.clear();
        let total = pat.total_steps(d.sig_num).min(32);
        let mut seed = (gi as u32 + 1).wrapping_mul(0x9E37_79B9);
        for step in 0..total {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            if step % 4 == 0 || (seed & 0x0F) < 3 {
                let s_idx = ((seed >> 8) as usize) % 6;
                let pitch = g.sounds[s_idx].base_note;
                let vel = (80 + ((seed >> 16) % 45)) as u8;
                pat.notes.push(NoteEvent {
                    sound_idx: s_idx,
                    step: step as f32,
                    len_steps: 1.0,
                    pitch,
                    velocity: vel,
                });
            }
        }
    });
}

fn sanitize_filename(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    if s.is_empty() {
        "pattern".into()
    } else {
        s
    }
}

fn zone_keyboard_c_label(midi: u8) -> Option<String> {
    if midi % 12 == 0 {
        Some(midi_note_name(midi))
    } else {
        None
    }
}

fn fit_pad_label_to_width(
    painter: &egui::Painter,
    title: &str,
    font: &FontId,
    max_width: f32,
) -> (String, bool) {
    let fits = |text: &str| -> bool {
        painter
            .layout_no_wrap(text.to_string(), font.clone(), Color32::WHITE)
            .size()
            .x
            <= max_width
    };
    if fits(title) {
        return (title.to_string(), false);
    }

    let chars: Vec<char> = title.chars().collect();
    let digit_count = chars.iter().rev().take_while(|c| c.is_ascii_digit()).count();
    if digit_count > 0 && digit_count <= 3 && digit_count < chars.len() {
        let suffix: String = chars[chars.len() - digit_count..].iter().collect();
        let prefix_chars = &chars[..chars.len() - digit_count];
        for take in (1..=prefix_chars.len()).rev() {
            let trimmed: String = prefix_chars[..take].iter().collect();
            let trimmed = trimmed.trim_end();
            if trimmed.is_empty() {
                continue;
            }
            let cand = format!("{trimmed}..{suffix}");
            if fits(&cand) {
                return (cand, true);
            }
        }
    }

    for take in (1..chars.len()).rev() {
        let prefix: String = chars[..take].iter().collect();
        let cand = format!("{}..", prefix.trim_end());
        if fits(&cand) {
            return (cand, true);
        }
    }

    let fallback = chars.first().map(|c| c.to_string()).unwrap_or_default();
    (fallback, true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pattern_panel_renders_all_editor_and_sampling_modes_headless() {
        let ctx = egui::Context::default();
        let mut project = ForageProject::default();
        let flash = [0.0f32; SOUNDS_PER_GROUP];

        // Attach a synthetic stereo WAV buffer to Sound 1 so Sampling Edit/Slice/Zone render real waveform/slices
        let sr = 44_100u32;
        let frames = 4096usize;
        let mut stereo = Vec::with_capacity(frames * 2);
        for i in 0..frames {
            let v = ((i as f32 / sr as f32) * 220.0 * std::f32::consts::TAU).sin() * 0.5;
            stereo.push(v);
            stereo.push(v);
        }
        let wav_path = std::env::temp_dir().join(format!("pat_ui_test_{}.wav", std::process::id()));
        write_wav_pcm16_stereo(&wav_path, &stereo, sr).unwrap();
        project.assign_sample_to_sound(0, wav_path.clone(), Some("Test Kick".into()));
        let buf = SampleBuffer::from_stereo(sr, stereo, &wav_path);
        project.detect_slices_on_active(&buf, 0.7, Some(4));
        project.add_zone_to_active(ZoneEntry {
            sample_path: wav_path.clone(),
            root_note: 36,
            low_note: 36,
            high_note: 60,
            low_vel: 1,
            high_vel: 127,
            ..Default::default()
        });
        project.add_modulation_lane("Cutoff", 120.0, 18_000.0);
        project.set_modulation_point(1, 0.0, 1200.0);

        let modes = [
            (PatternEditorMode::KeyboardRoll, GroupLeftMode::PadList, SamplingTab::Edit),
            (PatternEditorMode::DrumGrid, GroupLeftMode::PadList, SamplingTab::Edit),
            (PatternEditorMode::DrumGrid, GroupLeftMode::PadMatrix, SamplingTab::Edit),
            (PatternEditorMode::Sampling, GroupLeftMode::PadList, SamplingTab::Record),
            (PatternEditorMode::Sampling, GroupLeftMode::PadList, SamplingTab::Edit),
            (PatternEditorMode::Sampling, GroupLeftMode::PadList, SamplingTab::Slice),
            (PatternEditorMode::Sampling, GroupLeftMode::PadList, SamplingTab::Zone),
        ];

        for (ed_mode, left_mode, samp_tab) in modes {
            project.data.pattern_editor_mode = ed_mode;
            project.data.group_left_mode = left_mode;
            project.data.sampling_tab = samp_tab;
            let mut raw = egui::RawInput::default();
            raw.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1400.0, 520.0)));
            let mut out = ctx.run_ui(raw, |ui| {
                let r = Rect::from_min_size(Pos2::ZERO, Vec2::new(1400.0, 520.0));
                let _ = render_group_pattern_panel(ui, &mut project, r, 4.0, &flash);
            });
            out.textures_delta.clear();
        }

        let _ = std::fs::remove_file(&wav_path);
    }

    #[test]
    fn zone_keyboard_labels_match_midi_note_name_octave_convention() {
        assert_eq!(zone_keyboard_c_label(36).as_deref(), Some("C2"));
        assert_eq!(zone_keyboard_c_label(48).as_deref(), Some("C3"));
        assert_eq!(zone_keyboard_c_label(60).as_deref(), Some("C4"));
        assert_eq!(zone_keyboard_c_label(72).as_deref(), Some("C5"));
        assert_eq!(zone_keyboard_c_label(84).as_deref(), Some("C6"));
        assert_eq!(zone_keyboard_c_label(49), None);
        assert_eq!(
            zone_keyboard_c_label(48).as_deref(),
            Some(midi_note_name(48).as_str())
        );
    }

    #[test]
    fn pad_matrix_label_fitting_preserves_sound_numbers_and_truncates_long_names() {
        let ctx = egui::Context::default();
        let mut raw = egui::RawInput::default();
        raw.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 200.0)));
        let mut out = ctx.run_ui(raw, |ui| {
            let painter = ui.painter();

            // Standard 60..90px pad width at 9.0px font keeps Sound 1..16 unbroken
            let wide_font = FontId::proportional(9.0);
            let (s1, t1) = fit_pad_label_to_width(painter, "Sound 1", &wide_font, 60.0);
            let (s16, t16) = fit_pad_label_to_width(painter, "Sound 16", &wide_font, 60.0);
            assert_eq!(s1, "Sound 1");
            assert!(!t1);
            assert_eq!(s16, "Sound 16");
            assert!(!t16);

            // Narrower width truncates "Freq Shifter" with ".." and marks truncated
            let (fx, tx) = fit_pad_label_to_width(painter, "Freq Shifter", &wide_font, 46.0);
            assert!(tx);
            assert!(fx.ends_with(".."), "expected '..' suffix, got {fx:?}");
            assert!(fx.starts_with("Freq"), "expected readable prefix, got {fx:?}");

            // Compact 163px column pad width (pw=35.125, max_w=29.125) keeps Sound 1..16 distinguishable
            let compact_font = FontId::proportional(7.5);
            let (c1, _) = fit_pad_label_to_width(painter, "Sound 1", &compact_font, 29.125);
            let (c16, _) = fit_pad_label_to_width(painter, "Sound 16", &compact_font, 29.125);
            assert_ne!(c1, c16);
            assert!(c1.ends_with('1'));
            assert!(c16.ends_with("16"));
        });
        out.textures_delta.clear();
    }
}
