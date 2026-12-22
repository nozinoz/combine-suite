//! Mixer & Bottom Horizontal FX Module Rack (`MIX-001..MIX-004`, `FXR-001..FXR-005`).

use combine_synth::forage_audio::ForageTelemetry;
use combine_synth::fx_dsp::{hz_to_log_norm, log_norm_to_hz, PerformFxMode};
use combine_synth::model::{
    ForageProject, InsertSlot, PatternEditorMode, SlotPlugin, SlotScope, SOUNDS_PER_GROUP,
};
use combine_synth::theme::*;
use crate::ui::widgets::{
    draw_card_preset_bar, draw_etched_vsep, draw_mixer_fader_thumb, draw_stereo_meter_v,
    maschine_knob_at, mini_aux_knob, paint_icon, IconKind, KnobSize,
};
use eframe::egui::{self, Color32, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};

const CHANNEL_SELECTED_TINT: Color32 = Color32::from_rgba_premultiplied(20, 20, 20, 20);
const CHANNEL_MUTED_SHADE: Color32 = Color32::from_rgba_premultiplied(0, 0, 0, 102);

#[inline]
fn scope_id(scope: SlotScope) -> u8 {
    match scope {
        SlotScope::Master => 0,
        SlotScope::Group => 1,
        SlotScope::Sound => 2,
    }
}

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MixerBank {
    Sounds,
    Groups,
}

fn load_mixer_bank(ui: &egui::Ui) -> MixerBank {
    let is_groups = ui.data(|d| d.get_temp::<bool>(ui.make_persistent_id("mixer_groups_bank"))).unwrap_or(false);
    if is_groups {
        MixerBank::Groups
    } else {
        MixerBank::Sounds
    }
}

fn store_mixer_bank(ui: &egui::Ui, bank: MixerBank) {
    ui.data_mut(|d| {
        d.insert_temp(
            ui.make_persistent_id("mixer_groups_bank"),
            bank == MixerBank::Groups,
        );
    });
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

    // Reserve bottom FX Rack (`26px preset bar + 200px body + 22px scrollbar/padding`) - FXR-001
    let fx_total_h = FX_PRESET_BAR_H + FX_MODULE_H + 22.0;
    let mixer_rect = Rect::from_min_max(
        rect.min,
        Pos2::new(rect.right(), (rect.bottom() - fx_total_h).max(rect.top() + 260.0)),
    );
    let fx_rect = Rect::from_min_max(Pos2::new(rect.left(), mixer_rect.bottom() + 1.0), rect.max);

    painter.hline(rect.x_range(), mixer_rect.bottom(), Stroke::new(1.0, BLACK));

    render_mixer_section(ui, project, mixer_ui, telemetry, mixer_rect);
    render_fx_rack_section(ui, project, fx_rect);
    render_floating_plugin_window(ui, project);
}

// ---------------------------------------------------------------------------
// Top Group Bar, Left 32px Rail, Sound/Group Strips & Master Summary Strip
// ---------------------------------------------------------------------------

fn render_mixer_section(
    ui: &mut egui::Ui,
    project: &mut ForageProject,
    mixer_ui: &mut MixerUiState,
    telemetry: &ForageTelemetry,
    rect: Rect,
) {
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, SURFACE_05);

    let mut bank = load_mixer_bank(ui);

    // Top Group Selector Bar (`40px`, `SURFACE_05 = #212121`, `104px` tabs + `+` + Bank toggle + `88px` Master cue)
    let corner_r = Rect::from_min_size(rect.min, Vec2::new(MIXER_RAIL_W, MIXER_HEAD_H));
    let grp_bar = Rect::from_min_size(
        Pos2::new(rect.left() + MIXER_RAIL_W + 1.0, rect.top()),
        Vec2::new((rect.width() - MIXER_RAIL_W - MIXER_MASTER_W - 2.0).max(120.0), MIXER_HEAD_H),
    );
    let master_hdr = Rect::from_min_size(
        Pos2::new(rect.right() - MIXER_MASTER_W, rect.top()),
        Vec2::new(MIXER_MASTER_W, MIXER_HEAD_H),
    );
    painter.rect_filled(corner_r, 0.0, SURFACE_05);
    painter.rect_filled(grp_bar, 0.0, SURFACE_05);
    painter.hline(rect.x_range(), grp_bar.bottom(), Stroke::new(1.0, BLACK));

    let bank_btn_w = 72.0;
    let bank_btn_r = Rect::from_min_size(
        Pos2::new(grp_bar.right() - bank_btn_w - 6.0, grp_bar.top() + 9.0),
        Vec2::new(bank_btn_w, 22.0),
    );
    let tabs_max_x = bank_btn_r.left() - 38.0;

    let g_tab_w = 104.0;
    let group_count = project.data.groups.len();
    let mut drawn_tabs_end_x = grp_bar.left();
    for g_idx in 0..group_count {
        let tab_x = grp_bar.left() + g_idx as f32 * g_tab_w;
        if tab_x + g_tab_w > tabs_max_x && g_idx > 0 {
            break;
        }
        let g = &project.data.groups[g_idx];
        let g_col = if g.mute {
            palette_muted(g.color_idx)
        } else {
            palette_color(g.color_idx)
        };
        let is_active = project.data.active_group_idx == g_idx;
        let r = Rect::from_min_size(Pos2::new(tab_x, grp_bar.top()), Vec2::new(g_tab_w, MIXER_HEAD_H));
        let resp = ui.interact(r, ui.make_persistent_id(("mix_grp_tab", g_idx)), Sense::click());

        if is_active {
            painter.rect_filled(r, 0.0, g_col);
        } else {
            painter.rect_filled(r, 0.0, SURFACE_05);
            if resp.hovered() {
                painter.rect_filled(r, 0.0, STATE_HOVERED);
            }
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
            truncate_text(&g.name, 13),
            FontId::proportional(11.0),
            if is_active {
                CONTENT_DARK
            } else if g.mute {
                CONTENT_SUB
            } else {
                CONTENT_MED
            },
        );
        if resp.clicked() {
            project.apply_tx("Select Mixer Group", |d| d.active_group_idx = g_idx);
        }
        drawn_tabs_end_x = r.right();
    }

    let add_g_r = Rect::from_min_size(
        Pos2::new(drawn_tabs_end_x, grp_bar.top()),
        Vec2::new(34.0, MIXER_HEAD_H),
    );
    let add_g_resp = ui.interact(add_g_r, ui.make_persistent_id("mix_add_grp"), Sense::click());
    if add_g_resp.hovered() {
        painter.rect_filled(add_g_r, 0.0, STATE_HOVERED);
    }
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

    // Group / Sound Mixer Bank Toggle Button (`Sounds` vs `Groups`)
    let bank_resp = ui
        .interact(bank_btn_r, ui.make_persistent_id("mix_bank_toggle"), Sense::click())
        .on_hover_text("Toggle Mixer Bank between Group Sounds (1..16) and Project Groups (A1..H1)");
    painter.rect_filled(
        bank_btn_r,
        2.0,
        if bank == MixerBank::Groups {
            SURFACE_02
        } else if bank_resp.hovered() {
            SURFACE_01
        } else {
            SURFACE_00
        },
    );
    painter.rect_stroke(
        bank_btn_r,
        2.0,
        Stroke::new(1.0, if bank == MixerBank::Groups { BORDER_MED } else { BORDER_LOW }),
        StrokeKind::Inside,
    );
    paint_icon(
        &painter,
        Pos2::new(bank_btn_r.left() + 12.0, bank_btn_r.center().y),
        10.0,
        if bank == MixerBank::Groups {
            IconKind::CatGroups
        } else {
            IconKind::CatSounds
        },
        if bank == MixerBank::Groups {
            CONTENT_HIGH
        } else {
            CONTENT_MED
        },
    );
    painter.text(
        Pos2::new(bank_btn_r.left() + 22.0, bank_btn_r.center().y),
        egui::Align2::LEFT_CENTER,
        if bank == MixerBank::Groups { "Groups" } else { "Sounds" },
        FontId::proportional(10.5),
        if bank == MixerBank::Groups || bank_resp.hovered() {
            CONTENT_HIGH
        } else {
            CONTENT_MED
        },
    );
    if bank_resp.clicked() {
        bank = match bank {
            MixerBank::Sounds => MixerBank::Groups,
            MixerBank::Groups => MixerBank::Sounds,
        };
        store_mixer_bank(ui, bank);
    }

    // Master Header on top right (`88px`) + interactive Master Scope & Cue toggle (`MIX_BTN_Cue`)
    let master_focused = project.data.slot_scope == SlotScope::Master;
    painter.rect_filled(master_hdr, 0.0, SURFACE_05);
    painter.vline(master_hdr.left(), master_hdr.y_range(), Stroke::new(1.0, BLACK));

    let master_lbl_r = Rect::from_min_size(
        Pos2::new(master_hdr.left() + 4.0, master_hdr.top() + 4.0),
        Vec2::new(54.0, MIXER_HEAD_H - 8.0),
    );
    let master_lbl_resp = ui
        .interact(master_lbl_r, ui.make_persistent_id("mix_master_focus"), Sense::click())
        .on_hover_text("Focus Master FX Chain & Summary Strip");
    if master_lbl_resp.hovered() {
        painter.rect_filled(master_lbl_r, 2.0, STATE_HOVERED);
    }
    painter.text(
        Pos2::new(master_hdr.left() + 10.0, master_hdr.center().y),
        egui::Align2::LEFT_CENTER,
        "Master",
        FontId::proportional(12.0),
        if master_focused || master_lbl_resp.hovered() {
            CONTENT_HIGH
        } else {
            CONTENT_MED
        },
    );
    if master_lbl_resp.clicked() {
        project.data.slot_scope = SlotScope::Master;
        project.data.active_slot_idx = 0;
    }

    let cue_r = Rect::from_center_size(
        Pos2::new(master_hdr.right() - 16.0, master_hdr.center().y),
        Vec2::splat(20.0),
    );
    let cue_resp = ui
        .interact(cue_r, ui.make_persistent_id("mix_master_cue"), Sense::click())
        .on_hover_text("Toggle Master Cue Preview");
    if cue_resp.clicked() {
        project.apply_tx("Toggle Master Cue", |d| d.master_cue = !d.master_cue);
    }
    if project.data.master_cue {
        painter.rect_filled(cue_r, 2.0, STATE_ACTIVE);
    } else if cue_resp.hovered() {
        painter.rect_filled(cue_r, 2.0, STATE_HOVERED);
    }
    paint_icon(
        &painter,
        cue_r.center(),
        12.0,
        IconKind::Headphones,
        if project.data.master_cue {
            KNOB_ORANGE
        } else if cue_resp.hovered() {
            CONTENT_HIGH
        } else {
            CONTENT_LOW
        },
    );

    // Left 32px Visibility Rail (`SURFACE_05` #212121, MIX-002)
    let rail_r = Rect::from_min_max(
        Pos2::new(rect.left(), grp_bar.bottom() + 1.0),
        Pos2::new(rect.left() + MIXER_RAIL_W, rect.bottom()),
    );
    painter.rect_filled(rail_r, 0.0, SURFACE_05);
    painter.vline(rail_r.right(), rect.y_range(), Stroke::new(1.0, BLACK));

    let exp_r = Rect::from_min_size(Pos2::new(rail_r.left(), rail_r.top() + 8.0), Vec2::new(MIXER_RAIL_W, 24.0));
    let exp_resp = ui
        .interact(exp_r, ui.make_persistent_id("mix_rail_exp"), Sense::click())
        .on_hover_text("Expand / Collapse Channel I/O & Plug-in Slots");
    if exp_resp.hovered() {
        painter.rect_filled(exp_r, 0.0, STATE_HOVERED);
    }
    if exp_resp.clicked() {
        mixer_ui.expanded = !mixer_ui.expanded;
    }
    paint_icon(
        &painter,
        exp_r.center(),
        10.0,
        if mixer_ui.expanded {
            IconKind::ChevronDown
        } else {
            IconKind::ChevronRight
        },
        if mixer_ui.expanded { CONTENT_HIGH } else { CONTENT_MED },
    );
    painter.hline(rail_r.x_range(), exp_r.bottom() + 4.0, Stroke::new(1.0, BLACK));

    for (idx, (lbl, tip, flag)) in [
        ("IO", "Show / Hide Audio & MIDI I/O", &mut mixer_ui.show_io),
        ("=", "Show / Hide Plug-in Insert Slots", &mut mixer_ui.show_plugins),
        ("Aux", "Show / Hide Aux 1 & Aux 2 Sends", &mut mixer_ui.show_aux),
    ]
    .into_iter()
    .enumerate()
    {
        let br = Rect::from_min_size(
            Pos2::new(rail_r.left() + 3.0, exp_r.bottom() + 10.0 + idx as f32 * 26.0),
            Vec2::new(MIXER_RAIL_W - 6.0, 22.0),
        );
        let resp = ui
            .interact(br, ui.make_persistent_id(("mix_vis", idx)), Sense::click())
            .on_hover_text(tip);
        if *flag {
            painter.rect_filled(br, 2.0, SURFACE_01);
        } else if resp.hovered() {
            painter.rect_filled(br, 2.0, STATE_HOVERED);
        }
        if resp.clicked() {
            *flag = !*flag;
        }
        painter.text(
            br.center(),
            egui::Align2::CENTER_CENTER,
            lbl,
            FontId::proportional(if lbl == "=" { 12.0 } else { 10.0 }),
            if *flag {
                CONTENT_HIGH
            } else if resp.hovered() {
                CONTENT_MED
            } else {
                CONTENT_SUB
            },
        );
    }

    // Right Master / Group Summary Strip (`88px` wide, MIX-004)
    let master_strip = Rect::from_min_max(
        Pos2::new(rect.right() - MIXER_MASTER_W, grp_bar.bottom() + 1.0),
        rect.max,
    );
    render_right_summary_strip(ui, project, mixer_ui, telemetry, master_strip, bank);

    // Channel Strips (`72px` wide each, horizontal scroll) - MIX-003
    let strips_area = Rect::from_min_max(
        Pos2::new(rail_r.right() + 1.0, grp_bar.bottom() + 1.0),
        Pos2::new(master_strip.left() - 1.0, rect.bottom()),
    );
    let strip_count = match bank {
        MixerBank::Sounds => SOUNDS_PER_GROUP,
        MixerBank::Groups => project.data.groups.len(),
    };
    let strip_layout = compute_mixer_strip_layout(strips_area, strip_count);
    let mut strips_ui = ui.new_child(egui::UiBuilder::new().max_rect(strips_area));
    let scroll_vis = if strip_layout.overflow {
        strips_ui.style_mut().spacing.scroll.floating = false;
        strips_ui.style_mut().spacing.scroll.bar_width = 6.0;
        strips_ui.style_mut().spacing.scroll.bar_inner_margin = 1.0;
        strips_ui.style_mut().spacing.scroll.bar_outer_margin = 1.0;
        egui::scroll_area::ScrollBarVisibility::AlwaysVisible
    } else {
        egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded
    };
    egui::ScrollArea::horizontal()
        .id_salt(("mix_strips_hscroll", bank == MixerBank::Groups))
        .scroll_bar_visibility(scroll_vis)
        .auto_shrink([false, false])
        .show(&mut strips_ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                match bank {
                    MixerBank::Sounds => {
                        for s_idx in 0..SOUNDS_PER_GROUP {
                            let (strip_rect, _) = ui.allocate_exact_size(
                                Vec2::new(MIXER_STRIP_W, strip_layout.strip_h),
                                Sense::hover(),
                            );
                            render_sound_channel_strip(ui, project, mixer_ui, telemetry, s_idx, strip_rect);
                        }
                    }
                    MixerBank::Groups => {
                        let g_count = project.data.groups.len();
                        for g_idx in 0..g_count {
                            let (strip_rect, _) = ui.allocate_exact_size(
                                Vec2::new(MIXER_STRIP_W, strip_layout.strip_h),
                                Sense::hover(),
                            );
                            render_group_channel_strip(ui, project, mixer_ui, telemetry, g_idx, strip_rect);
                        }
                    }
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
    let is_focus = project.data.active_sound_idx == s_idx && project.data.slot_scope == SlotScope::Sound;
    let is_sound_selected = project.data.active_sound_idx == s_idx;
    let g_col_raw = palette_color(project.active_group().color_idx);
    let snd = project.active_group().sounds[s_idx].clone();
    let g_col = if snd.mute {
        palette_muted(project.active_group().color_idx)
    } else {
        g_col_raw
    };
    let peaks = telemetry.read_sound_peaks(s_idx);

    // Strip container surface: #212121 (`SURFACE_05`) + `$colorMixerChannelSelected` when focused
    painter.rect_filled(rect, 0.0, SURFACE_05);
    if is_sound_selected {
        painter.rect_filled(rect, 0.0, CHANNEL_SELECTED_TINT);
    }
    painter.vline(rect.right() - 0.5, rect.y_range(), Stroke::new(1.0, BLACK));

    // 1. 40 px Channel Header (`1..16` + mini meter + title)
    let head_r = Rect::from_min_size(rect.min, Vec2::new(rect.width() - 1.0, MIXER_HEAD_H));
    let head_resp = ui.interact(head_r, ui.make_persistent_id(("mix_ch_head", s_idx)), Sense::click());
    if is_sound_selected {
        painter.rect_filled(head_r, 0.0, g_col);
    } else {
        painter.rect_filled(head_r, 0.0, SURFACE_00);
        if head_resp.hovered() {
            painter.rect_filled(head_r, 0.0, STATE_HOVERED);
        }
    }
    painter.text(
        Pos2::new(head_r.left() + 6.0, head_r.top() + 10.0),
        egui::Align2::LEFT_CENTER,
        format!("{}", s_idx + 1),
        FontId::proportional(13.0),
        if is_sound_selected { CONTENT_DARK } else { g_col },
    );
    let hm_r = Rect::from_min_size(Pos2::new(head_r.right() - 9.0, head_r.top() + 5.0), Vec2::new(4.0, 14.0));
    draw_stereo_meter_v(&painter, hm_r, peaks.0, peaks.1);

    let title = snd.display_strip_title();
    painter.text(
        Pos2::new(head_r.left() + 5.0, head_r.bottom() - 9.0),
        egui::Align2::LEFT_CENTER,
        truncate_text(&title, 12),
        FontId::proportional(10.0),
        if is_sound_selected {
            CONTENT_DARK
        } else if snd.mute {
            CONTENT_LOW
        } else {
            CONTENT_HIGH
        },
    );
    if head_resp.clicked() {
        project.data.active_sound_idx = s_idx;
        project.data.slot_scope = SlotScope::Sound;
        project.data.active_slot_idx = 0;
    }
    head_resp.context_menu(|ui| {
        if ui.button(if snd.mute { "Unmute Sound" } else { "Mute Sound" }).clicked() {
            project.apply_tx("Toggle Sound Mute", |d| {
                let gi = d.active_group_idx;
                d.groups[gi].sounds[s_idx].mute = !d.groups[gi].sounds[s_idx].mute;
            });
            ui.close();
        }
        if ui.button(if snd.solo { "Unsolo Sound" } else { "Solo Sound" }).clicked() {
            project.apply_tx("Toggle Sound Solo", |d| {
                let gi = d.active_group_idx;
                d.groups[gi].sounds[s_idx].solo = !d.groups[gi].sounds[s_idx].solo;
            });
            ui.close();
        }
        ui.menu_button("Choke Group", |ui| {
            if ui.button("None").clicked() {
                project.set_sound_choke_group(s_idx, 0);
                ui.close();
            }
            for ch in 1..=8u8 {
                if ui.selectable_label(snd.choke_group == ch, format!("Choke {ch}")).clicked() {
                    project.set_sound_choke_group(s_idx, ch);
                    ui.close();
                }
            }
        });
        if ui.button("Reset Fader & Pan").clicked() {
            project.apply_tx("Reset Channel Strip", |d| {
                let gi = d.active_group_idx;
                d.groups[gi].sounds[s_idx].volume_db = 0.0;
                d.groups[gi].sounds[s_idx].pan = 0.0;
            });
            ui.close();
        }
    });

    // 3 px colored `m_pHeadBodySplitter` bar below head
    let sep_r = Rect::from_min_size(Pos2::new(rect.left(), head_r.bottom()), Vec2::new(rect.width() - 1.0, 3.0));
    painter.rect_filled(sep_r, 0.0, g_col);

    let compact = rect.height() < 410.0;
    let mut cy = sep_r.bottom() + 2.0;

    // 2. IO Section (`AUDIO IN` / `MIDI IN` + Choke badge)
    if mixer_ui.show_io && mixer_ui.expanded {
        let io_h = if compact { 26.0 } else { 34.0 };
        let io_r = Rect::from_min_size(Pos2::new(rect.left(), cy), Vec2::new(rect.width() - 1.0, io_h));

        // Row 1: Audio In popup
        let a_in_r = Rect::from_min_size(io_r.min, Vec2::new(io_r.width(), io_h * 0.5));
        let a_in_resp = ui
            .interact(a_in_r, ui.make_persistent_id(("mix_audio_in", s_idx)), Sense::click())
            .on_hover_text(format!("Audio Input: {} (click to route)", snd.audio_in));
        let a_assigned = snd.audio_in != "AUDIO IN" && snd.audio_in != "None";
        if a_in_resp.hovered() {
            painter.rect_filled(a_in_r, 0.0, STATE_HOVERED);
        }
        painter.text(
            Pos2::new(a_in_r.left() + 5.0, a_in_r.center().y),
            egui::Align2::LEFT_CENTER,
            "›",
            FontId::proportional(10.0),
            if a_assigned { g_col_raw } else { CONTENT_LOW },
        );
        painter.text(
            Pos2::new(a_in_r.right() - 4.0, a_in_r.center().y),
            egui::Align2::RIGHT_CENTER,
            truncate_text(&snd.audio_in, 10),
            FontId::proportional(8.8),
            if a_assigned { CONTENT_HIGH } else { CONTENT_LOW },
        );
        if a_in_resp.clicked() {
            egui::Popup::open_id(ui.ctx(), a_in_resp.id);
        }
        a_in_resp.context_menu(|ui| {
            ui.label(egui::RichText::new("Audio Input").strong().size(11.0));
            for opt in ["None", "AUDIO IN", "In 1 L+R", "In 2 L+R", "Ext In"] {
                if ui.selectable_label(snd.audio_in == opt, opt).clicked() {
                    project.apply_tx("Set Audio Input", |d| {
                        let gi = d.active_group_idx;
                        d.groups[gi].sounds[s_idx].audio_in = opt.to_string();
                    });
                    ui.close();
                }
            }
        });

        // Row 2: MIDI In + Choke Group badge
        let m_in_r = Rect::from_min_size(Pos2::new(io_r.left(), a_in_r.bottom()), Vec2::new(io_r.width(), io_h * 0.5));
        let m_in_resp = ui
            .interact(m_in_r, ui.make_persistent_id(("mix_midi_in", s_idx)), Sense::click())
            .on_hover_text(format!(
                "MIDI Input: {} | Choke: {}",
                snd.midi_in,
                if snd.choke_group == 0 {
                    "Off".to_string()
                } else {
                    format!("C{}", snd.choke_group)
                }
            ));
        if m_in_resp.hovered() {
            painter.rect_filled(m_in_r, 0.0, STATE_HOVERED);
        }
        let m_assigned = snd.midi_in != "None";
        painter.text(
            Pos2::new(m_in_r.left() + 5.0, m_in_r.center().y),
            egui::Align2::LEFT_CENTER,
            truncate_text(&snd.midi_in, 5),
            FontId::proportional(8.8),
            if m_assigned { CONTENT_MED } else { CONTENT_SUB },
        );
        if snd.choke_group > 0 {
            let chk_r = Rect::from_center_size(Pos2::new(m_in_r.right() - 10.0, m_in_r.center().y), Vec2::new(14.0, 11.0));
            painter.rect_filled(chk_r, 1.5, SURFACE_02);
            painter.text(
                chk_r.center(),
                egui::Align2::CENTER_CENTER,
                format!("C{}", snd.choke_group),
                FontId::proportional(7.5),
                g_col_raw,
            );
        } else {
            painter.text(
                Pos2::new(m_in_r.right() - 4.0, m_in_r.center().y),
                egui::Align2::RIGHT_CENTER,
                "MIDI IN",
                FontId::proportional(8.5),
                CONTENT_LOW,
            );
        }
        if m_in_resp.clicked() {
            egui::Popup::open_id(ui.ctx(), m_in_resp.id);
        }
        m_in_resp.context_menu(|ui| {
            ui.label(egui::RichText::new("MIDI Input").strong().size(11.0));
            for opt in ["All", "None"] {
                if ui.selectable_label(snd.midi_in == opt, opt).clicked() {
                    project.apply_tx("Set MIDI Input", |d| {
                        let gi = d.active_group_idx;
                        d.groups[gi].sounds[s_idx].midi_in = opt.to_string();
                    });
                    ui.close();
                }
            }
            ui.menu_button("MIDI Channel", |ui| {
                for ch in 1..=16u8 {
                    let lbl = format!("Ch {ch}");
                    if ui.selectable_label(snd.midi_in == lbl, &lbl).clicked() {
                        project.apply_tx("Set MIDI Input Channel", |d| {
                            let gi = d.active_group_idx;
                            d.groups[gi].sounds[s_idx].midi_in = lbl;
                        });
                        ui.close();
                    }
                }
            });
            ui.separator();
            ui.label(egui::RichText::new("Choke Group").strong().size(11.0));
            if ui.selectable_label(snd.choke_group == 0, "None").clicked() {
                project.set_sound_choke_group(s_idx, 0);
                ui.close();
            }
            for ch in 1..=8u8 {
                if ui.selectable_label(snd.choke_group == ch, format!("Group {ch}")).clicked() {
                    project.set_sound_choke_group(s_idx, ch);
                    ui.close();
                }
            }
        });

        painter.hline(io_r.x_range(), io_r.bottom(), Stroke::new(1.0, BORDER_SUB));
        cy = io_r.bottom() + 1.0;
    }

    // 3. Plugin Insert Slots (Interactive bypass dot, focus, right-click menu, full `+` catalog)
    if mixer_ui.show_plugins && mixer_ui.expanded {
        let slot_box_h = if compact { 48.0 } else { 68.0 };
        let sl_area = Rect::from_min_size(Pos2::new(rect.left(), cy), Vec2::new(rect.width() - 1.0, slot_box_h));
        render_strip_slot_list(
            ui,
            &painter,
            project,
            SlotScope::Sound,
            s_idx,
            &snd.slots,
            sl_area,
            is_focus,
            compact,
        );
        painter.hline(sl_area.x_range(), sl_area.bottom(), Stroke::new(1.0, BORDER_SUB));
        cy = sl_area.bottom() + 2.0;
    }

    // Reserve footer controls (`Mute/Solo`, `GROUP`, `AUX1`, `AUX2`, `MIDI OUT`)
    let aux_row_h = if compact { 14.0 } else { 18.0 };
    let aux_h = if mixer_ui.show_aux { aux_row_h * 2.0 + 2.0 } else { 0.0 };
    let io_out_h = if mixer_ui.show_io { if compact { 14.0 } else { 18.0 } } else { 0.0 };
    let footer_h = (if compact { 32.0 } else { 38.0 }) + aux_h + io_out_h;

    // 4. Horizontal PAN Slider Bar directly above Fader (`MIX_BG_PanDragger`)
    let pan_h = if compact { 10.0 } else { 11.0 };
    let pan_r = Rect::from_min_size(Pos2::new(rect.left() + 5.0, cy + 2.0), Vec2::new(rect.width() - 11.0, pan_h));
    let mut pan_val = project.active_group().sounds[s_idx].pan;
    if draw_pan_slider(ui, &painter, ("mix_pan", s_idx), pan_r, &mut pan_val, g_col_raw) {
        project.active_group_mut().sounds[s_idx].pan = pan_val;
        project.data.dirty = true;
    }

    let fader_top = pan_r.bottom() + 3.0;
    let fader_bot = (rect.bottom() - footer_h).max(fader_top + 28.0);

    // 5. Fader & Stereo Meter + exact aligned dB scale + `draw_mixer_fader_thumb`
    let fader_area = Rect::from_min_max(Pos2::new(rect.left(), fader_top), Pos2::new(rect.right() - 1.0, fader_bot));
    let mut vol_db = project.active_group().sounds[s_idx].volume_db;
    if draw_fader_and_meter(
        ui,
        &painter,
        ("mix_fdr", s_idx),
        fader_area,
        &mut vol_db,
        peaks,
        false,
    ) {
        project.active_group_mut().sounds[s_idx].volume_db = vol_db;
        project.data.dirty = true;
    }

    // Muted darken overlay over upper strip body (`$colorMixerChannelSelectedMute`)
    if snd.mute {
        let mute_body = Rect::from_min_max(Pos2::new(rect.left(), sep_r.bottom()), Pos2::new(rect.right() - 1.0, fader_bot));
        painter.rect_filled(mute_body, 0.0, CHANNEL_MUTED_SHADE);
    }

    // 6. Footer: Mute / Solo / Routing Badge / AUX1 / AUX2 / MIDI OUT
    let mut fy = fader_bot + 2.0;
    let mute_r = Rect::from_min_size(Pos2::new(rect.left() + 4.0, fy), Vec2::new(34.0, 14.0));
    let mute_resp = ui.interact(mute_r, ui.make_persistent_id(("mix_mute", s_idx)), Sense::click());
    if mute_resp.clicked() {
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
        if snd.mute {
            SEMANTIC_ORANGE
        } else if mute_resp.hovered() {
            CONTENT_HIGH
        } else {
            CONTENT_MED
        },
    );
    let solo_r = Rect::from_center_size(Pos2::new(rect.right() - 14.0, mute_r.center().y), Vec2::splat(14.0));
    let solo_resp = ui.interact(solo_r, ui.make_persistent_id(("mix_solo", s_idx)), Sense::click());
    if solo_resp.clicked() {
        project.apply_tx("Toggle Sound Solo", |d| {
            let g_i = d.active_group_idx;
            d.groups[g_i].sounds[s_idx].solo = !d.groups[g_i].sounds[s_idx].solo;
        });
    }
    paint_icon(
        &painter,
        solo_r.center(),
        10.0,
        IconKind::Headphones,
        if snd.solo {
            CONTENT_HIGH
        } else if solo_resp.hovered() {
            CONTENT_MED
        } else {
            CONTENT_LOW
        },
    );
    fy += if compact { 15.0 } else { 18.0 };

    // Routing badge (`GROUP` / `MASTER` / `Ext 1/2`) popup
    let grp_badge = Rect::from_min_size(
        Pos2::new(rect.left() + 4.0, fy),
        Vec2::new(rect.width() - 9.0, if compact { 14.0 } else { 16.0 }),
    );
    let out_resp = ui
        .interact(grp_badge, ui.make_persistent_id(("mix_out_tgt", s_idx)), Sense::click())
        .on_hover_text("Audio Output Destination");
    painter.rect_filled(grp_badge, 1.0, if out_resp.hovered() { SURFACE_02 } else { SURFACE_01 });
    painter.text(
        Pos2::new(grp_badge.left() + 4.0, grp_badge.center().y),
        egui::Align2::LEFT_CENTER,
        truncate_text(&snd.output_target, 9),
        FontId::proportional(8.5),
        if out_resp.hovered() { CONTENT_HIGH } else { CONTENT_MED },
    );
    if out_resp.clicked() {
        egui::Popup::open_id(ui.ctx(), out_resp.id);
    }
    out_resp.context_menu(|ui| {
        ui.label(egui::RichText::new("Audio Output").strong().size(11.0));
        for opt in ["GROUP", "MASTER", "Ext 1/2", "None"] {
            if ui.selectable_label(snd.output_target == opt, opt).clicked() {
                project.apply_tx("Set Sound Output", |d| {
                    let gi = d.active_group_idx;
                    d.groups[gi].sounds[s_idx].output_target = opt.to_string();
                });
                ui.close();
            }
        }
    });
    fy += if compact { 16.0 } else { 19.0 };

    if mixer_ui.show_aux {
        for (a_idx, lbl, tip) in [
            (0, "AUX 1", "AUX 1 Send -> Reflex"),
            (1, "AUX 2", "AUX 2 Send -> Beat Delay"),
        ] {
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
            let k_accent = if *val > 0.01 { g_col_raw } else { CONTENT_LOW };
            if mini_aux_knob(ui, ("mix_aux", s_idx, a_idx), k_r, val, k_accent) {
                project.data.dirty = true;
            }
            let _ = ui.interact(k_r, ui.make_persistent_id(("mix_aux_tip", s_idx, a_idx)), Sense::hover()).on_hover_text(tip);
            fy += aux_row_h;
        }
    }

    if mixer_ui.show_io {
        let midi_out_r = Rect::from_min_size(Pos2::new(rect.left() + 4.0, fy), Vec2::new(rect.width() - 9.0, 14.0));
        let mo_resp = ui
            .interact(midi_out_r, ui.make_persistent_id(("mix_midi_out", s_idx)), Sense::click())
            .on_hover_text("MIDI Output Channel");
        if mo_resp.hovered() {
            painter.rect_filled(midi_out_r, 1.0, STATE_HOVERED);
        }
        let mo_txt = if snd.midi_out_ch == 0 {
            "MIDI OUT  Off".to_string()
        } else {
            format!("MIDI OUT  {}", snd.midi_out_ch)
        };
        painter.text(
            Pos2::new(midi_out_r.left() + 2.0, midi_out_r.center().y),
            egui::Align2::LEFT_CENTER,
            mo_txt,
            FontId::proportional(8.5),
            if snd.midi_out_ch > 0 { CONTENT_LOW } else { CONTENT_SUB },
        );
        if mo_resp.clicked() {
            egui::Popup::open_id(ui.ctx(), mo_resp.id);
        }
        mo_resp.context_menu(|ui| {
            ui.label(egui::RichText::new("MIDI Out Channel").strong().size(11.0));
            if ui.selectable_label(snd.midi_out_ch == 0, "Off").clicked() {
                project.apply_tx("Set MIDI Out", |d| {
                    let gi = d.active_group_idx;
                    d.groups[gi].sounds[s_idx].midi_out_ch = 0;
                });
                ui.close();
            }
            for ch in 1..=16u8 {
                if ui.selectable_label(snd.midi_out_ch == ch, format!("Ch {ch}")).clicked() {
                    project.apply_tx("Set MIDI Out", |d| {
                        let gi = d.active_group_idx;
                        d.groups[gi].sounds[s_idx].midi_out_ch = ch;
                    });
                    ui.close();
                }
            }
        });
    }
}

fn render_group_channel_strip(
    ui: &mut egui::Ui,
    project: &mut ForageProject,
    mixer_ui: &MixerUiState,
    telemetry: &ForageTelemetry,
    g_idx: usize,
    rect: Rect,
) {
    let painter = ui.painter_at(rect);
    let is_active = project.data.active_group_idx == g_idx;
    let is_slot_focus = is_active && project.data.slot_scope == SlotScope::Group;
    let g = project.data.groups[g_idx].clone();
    let g_col_raw = palette_color(g.color_idx);
    let g_col = if g.mute { palette_muted(g.color_idx) } else { g_col_raw };
    let peaks = if is_active {
        telemetry.read_master_peaks()
    } else {
        (0.0, 0.0)
    };

    painter.rect_filled(rect, 0.0, SURFACE_05);
    if is_active {
        painter.rect_filled(rect, 0.0, CHANNEL_SELECTED_TINT);
    }
    painter.vline(rect.right() - 0.5, rect.y_range(), Stroke::new(1.0, BLACK));

    let head_r = Rect::from_min_size(rect.min, Vec2::new(rect.width() - 1.0, MIXER_HEAD_H));
    let head_resp = ui.interact(head_r, ui.make_persistent_id(("mix_grp_strip_head", g_idx)), Sense::click());
    if is_active {
        painter.rect_filled(head_r, 0.0, g_col);
    } else {
        painter.rect_filled(head_r, 0.0, SURFACE_00);
        if head_resp.hovered() {
            painter.rect_filled(head_r, 0.0, STATE_HOVERED);
        }
    }
    painter.text(
        Pos2::new(head_r.left() + 6.0, head_r.top() + 10.0),
        egui::Align2::LEFT_CENTER,
        &g.id_label,
        FontId::proportional(13.0),
        if is_active { CONTENT_DARK } else { g_col },
    );
    let hm_r = Rect::from_min_size(Pos2::new(head_r.right() - 9.0, head_r.top() + 5.0), Vec2::new(4.0, 14.0));
    draw_stereo_meter_v(&painter, hm_r, peaks.0, peaks.1);
    painter.text(
        Pos2::new(head_r.left() + 6.0, head_r.bottom() - 9.0),
        egui::Align2::LEFT_CENTER,
        truncate_text(&g.name, 11),
        FontId::proportional(10.5),
        if is_active { CONTENT_DARK } else { CONTENT_HIGH },
    );
    if head_resp.clicked() {
        project.data.active_group_idx = g_idx;
        project.data.slot_scope = SlotScope::Group;
        project.data.active_slot_idx = 0;
    }

    let sep_r = Rect::from_min_size(Pos2::new(rect.left(), head_r.bottom()), Vec2::new(rect.width() - 1.0, 3.0));
    painter.rect_filled(sep_r, 0.0, g_col);

    let compact = rect.height() < 410.0;
    let mut cy = sep_r.bottom() + 2.0;

    if mixer_ui.show_io && mixer_ui.expanded {
        let io_h = if compact { 26.0 } else { 34.0 };
        let io_r = Rect::from_min_size(Pos2::new(rect.left(), cy), Vec2::new(rect.width() - 1.0, io_h));
        painter.text(Pos2::new(io_r.left() + 5.0, io_r.top() + io_h * 0.28), egui::Align2::LEFT_CENTER, "› Off", FontId::proportional(8.8), CONTENT_LOW);
        painter.text(Pos2::new(io_r.left() + 5.0, io_r.top() + io_h * 0.72), egui::Align2::LEFT_CENTER, "All  MIDI IN", FontId::proportional(8.5), CONTENT_LOW);
        painter.hline(io_r.x_range(), io_r.bottom(), Stroke::new(1.0, BORDER_SUB));
        cy = io_r.bottom() + 1.0;
    }

    if mixer_ui.show_plugins && mixer_ui.expanded {
        let slot_box_h = if compact { 48.0 } else { 68.0 };
        let sl_area = Rect::from_min_size(Pos2::new(rect.left(), cy), Vec2::new(rect.width() - 1.0, slot_box_h));
        render_strip_slot_list(
            ui,
            &painter,
            project,
            SlotScope::Group,
            g_idx,
            &g.slots,
            sl_area,
            is_slot_focus,
            compact,
        );
        painter.hline(sl_area.x_range(), sl_area.bottom(), Stroke::new(1.0, BORDER_SUB));
        cy = sl_area.bottom() + 2.0;
    }

    let aux_row_h = if compact { 14.0 } else { 18.0 };
    let aux_h = if mixer_ui.show_aux { aux_row_h * 2.0 + 2.0 } else { 0.0 };
    let io_out_h = if mixer_ui.show_io { if compact { 14.0 } else { 18.0 } } else { 0.0 };
    let footer_h = (if compact { 32.0 } else { 38.0 }) + aux_h + io_out_h;

    let pan_h = if compact { 10.0 } else { 11.0 };
    let pan_r = Rect::from_min_size(Pos2::new(rect.left() + 5.0, cy + 2.0), Vec2::new(rect.width() - 11.0, pan_h));
    let mut pan_val = project.data.groups[g_idx].pan;
    if draw_pan_slider(ui, &painter, ("mix_grp_strip_pan", g_idx), pan_r, &mut pan_val, g_col_raw) {
        project.data.groups[g_idx].pan = pan_val;
        project.data.dirty = true;
    }

    let fader_top = pan_r.bottom() + 3.0;
    let fader_bot = (rect.bottom() - footer_h).max(fader_top + 28.0);
    let fader_area = Rect::from_min_max(Pos2::new(rect.left(), fader_top), Pos2::new(rect.right() - 1.0, fader_bot));
    let mut vol_db = project.data.groups[g_idx].volume_db;
    if draw_fader_and_meter(ui, &painter, ("mix_grp_strip_fdr", g_idx), fader_area, &mut vol_db, peaks, false) {
        project.data.groups[g_idx].volume_db = vol_db;
        project.data.dirty = true;
    }

    if g.mute {
        let mute_body = Rect::from_min_max(Pos2::new(rect.left(), sep_r.bottom()), Pos2::new(rect.right() - 1.0, fader_bot));
        painter.rect_filled(mute_body, 0.0, CHANNEL_MUTED_SHADE);
    }

    let mut fy = fader_bot + 2.0;
    let mute_r = Rect::from_min_size(Pos2::new(rect.left() + 4.0, fy), Vec2::new(34.0, 14.0));
    if ui.interact(mute_r, ui.make_persistent_id(("mix_grp_strip_mute", g_idx)), Sense::click()).clicked() {
        project.apply_tx("Toggle Group Mute", |d| d.groups[g_idx].mute = !d.groups[g_idx].mute);
    }
    painter.text(
        Pos2::new(mute_r.left() + 2.0, mute_r.center().y),
        egui::Align2::LEFT_CENTER,
        "Mute",
        FontId::proportional(9.5),
        if g.mute { SEMANTIC_ORANGE } else { CONTENT_MED },
    );
    let solo_r = Rect::from_center_size(Pos2::new(rect.right() - 14.0, mute_r.center().y), Vec2::splat(14.0));
    if ui.interact(solo_r, ui.make_persistent_id(("mix_grp_strip_solo", g_idx)), Sense::click()).clicked() {
        project.apply_tx("Toggle Group Solo", |d| d.groups[g_idx].solo = !d.groups[g_idx].solo);
    }
    paint_icon(&painter, solo_r.center(), 10.0, IconKind::Headphones, if g.solo { CONTENT_HIGH } else { CONTENT_LOW });
    fy += if compact { 15.0 } else { 18.0 };

    let badge = Rect::from_min_size(Pos2::new(rect.left() + 4.0, fy), Vec2::new(rect.width() - 9.0, if compact { 14.0 } else { 16.0 }));
    painter.rect_filled(badge, 1.0, SURFACE_01);
    painter.text(Pos2::new(badge.left() + 4.0, badge.center().y), egui::Align2::LEFT_CENTER, &g.output_target, FontId::proportional(8.5), CONTENT_MED);
    fy += if compact { 16.0 } else { 19.0 };

    if mixer_ui.show_aux {
        for (a_idx, lbl) in [(0, "AUX 1"), (1, "AUX 2")] {
            let row_r = Rect::from_min_size(Pos2::new(rect.left() + 4.0, fy), Vec2::new(rect.width() - 8.0, aux_row_h));
            painter.text(Pos2::new(row_r.left() + 2.0, row_r.center().y), egui::Align2::LEFT_CENTER, lbl, FontId::proportional(8.5), CONTENT_LOW);
            let k_r = Rect::from_center_size(Pos2::new(row_r.right() - 10.0, row_r.center().y), Vec2::splat(13.0));
            let val = if a_idx == 0 {
                &mut project.data.groups[g_idx].aux1
            } else {
                &mut project.data.groups[g_idx].aux2
            };
            if mini_aux_knob(ui, ("mix_grp_strip_aux", g_idx, a_idx), k_r, val, if *val > 0.01 { g_col_raw } else { CONTENT_LOW }) {
                project.data.dirty = true;
            }
            fy += aux_row_h;
        }
    }
}

fn render_right_summary_strip(
    ui: &mut egui::Ui,
    project: &mut ForageProject,
    mixer_ui: &MixerUiState,
    telemetry: &ForageTelemetry,
    rect: Rect,
    bank: MixerBank,
) {
    let painter = ui.painter_at(rect);
    let show_master = bank == MixerBank::Groups || project.data.slot_scope == SlotScope::Master;
    let peaks = telemetry.read_master_peaks();

    // Base SURFACE_05 + MIX_SHADOW_Master inner border seam
    painter.rect_filled(rect, 0.0, SURFACE_05);
    painter.vline(rect.left() + 0.5, rect.y_range(), Stroke::new(1.0, BLACK));
    for dx in 1..=4 {
        let a = 64 - dx * 14;
        painter.vline(
            rect.left() + dx as f32,
            rect.y_range(),
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(0, 0, 0, a as u8)),
        );
    }

    let inner_rect = Rect::from_min_max(Pos2::new(rect.left() + 5.0, rect.top() + 1.0), Pos2::new(rect.right() - 3.0, rect.bottom() - 2.0));
    painter.rect_stroke(inner_rect, 0.0, Stroke::new(1.0, BORDER_SUB), StrokeKind::Inside);

    if show_master {
        let is_focus = project.data.slot_scope == SlotScope::Master;
        let head_r = Rect::from_min_size(inner_rect.min, Vec2::new(inner_rect.width(), MIXER_HEAD_H));
        let head_resp = ui.interact(head_r, ui.make_persistent_id("mix_sum_master_head"), Sense::click());
        painter.rect_filled(head_r, 0.0, if is_focus { SURFACE_02 } else { SURFACE_00 });
        painter.text(
            Pos2::new(head_r.left() + 6.0, head_r.top() + 10.0),
            egui::Align2::LEFT_CENTER,
            "MST",
            FontId::proportional(11.5),
            CONTENT_HIGH,
        );
        let hm_r = Rect::from_min_size(Pos2::new(head_r.right() - 9.0, head_r.top() + 5.0), Vec2::new(4.0, 14.0));
        draw_stereo_meter_v(&painter, hm_r, peaks.0, peaks.1);
        painter.text(
            Pos2::new(head_r.left() + 6.0, head_r.bottom() - 9.0),
            egui::Align2::LEFT_CENTER,
            "Master",
            FontId::proportional(10.5),
            CONTENT_HIGH,
        );
        if head_resp.clicked() {
            project.data.slot_scope = SlotScope::Master;
            project.data.active_slot_idx = 0;
        }
        painter.hline(inner_rect.x_range(), head_r.bottom(), Stroke::new(2.0, CONTENT_LOW));

        let compact = rect.height() < 410.0;
        let mut cy = head_r.bottom() + 4.0;
        if mixer_ui.show_io && mixer_ui.expanded {
            let io_h = if compact { 24.0 } else { 32.0 };
            painter.text(Pos2::new(inner_rect.left() + 6.0, cy + 9.0), egui::Align2::LEFT_CENTER, "Out 1+2", FontId::proportional(9.0), CONTENT_LOW);
            cy += io_h + 1.0;
        }
        if mixer_ui.show_plugins && mixer_ui.expanded {
            let slot_box_h = if compact { 48.0 } else { 68.0 };
            let sl_area = Rect::from_min_size(Pos2::new(inner_rect.left(), cy), Vec2::new(inner_rect.width(), slot_box_h));
            let slots_snap = project.data.master_slots.clone();
            render_strip_slot_list(
                ui,
                &painter,
                project,
                SlotScope::Master,
                0,
                &slots_snap,
                sl_area,
                is_focus,
                compact,
            );
            cy = sl_area.bottom() + 2.0;
        }

        let footer_h = if compact { 48.0 } else { 58.0 };
        let fader_top = cy + 14.0;
        let fader_bot = (inner_rect.bottom() - footer_h).max(fader_top + 28.0);
        let fader_area = Rect::from_min_max(Pos2::new(inner_rect.left(), fader_top), Pos2::new(inner_rect.right(), fader_bot));
        let mut vol_db = project.data.master_volume_db;
        if draw_fader_and_meter(ui, &painter, "mix_master_fdr", fader_area, &mut vol_db, peaks, true) {
            project.data.master_volume_db = vol_db;
            project.data.dirty = true;
        }

        let fy = fader_bot + 4.0;
        let mute_r = Rect::from_min_size(Pos2::new(inner_rect.left() + 6.0, fy), Vec2::new(40.0, 14.0));
        if ui.interact(mute_r, ui.make_persistent_id("mix_mst_mute"), Sense::click()).clicked() {
            project.apply_tx("Toggle Master Mute", |d| d.master_mute = !d.master_mute);
        }
        painter.text(
            Pos2::new(mute_r.left(), mute_r.center().y),
            egui::Align2::LEFT_CENTER,
            "Mute",
            FontId::proportional(9.5),
            if project.data.master_mute { SEMANTIC_ORANGE } else { CONTENT_MED },
        );
        let badge = Rect::from_min_size(
            Pos2::new(inner_rect.left() + 4.0, fy + 18.0),
            Vec2::new(inner_rect.width() - 8.0, 16.0),
        );
        painter.rect_filled(badge, 1.0, SURFACE_02);
        painter.text(Pos2::new(badge.left() + 6.0, badge.center().y), egui::Align2::LEFT_CENTER, "OUTPUT", FontId::proportional(8.5), CONTENT_HIGH);
        return;
    }

    // Active Group Summary Strip (`A1 Group A1` matching Screenshot 3)
    let gi = project.data.active_group_idx;
    let g = project.active_group().clone();
    let g_col_raw = palette_color(g.color_idx);
    let g_col = if g.mute { palette_muted(g.color_idx) } else { g_col_raw };
    let is_group_focus = project.data.slot_scope == SlotScope::Group;

    let head_r = Rect::from_min_size(inner_rect.min, Vec2::new(inner_rect.width(), MIXER_HEAD_H));
    let head_resp = ui.interact(head_r, ui.make_persistent_id("mix_sum_grp_head"), Sense::click());
    if is_group_focus {
        painter.rect_filled(head_r, 0.0, g_col);
    } else {
        painter.rect_filled(head_r, 0.0, SURFACE_00);
        if head_resp.hovered() {
            painter.rect_filled(head_r, 0.0, STATE_HOVERED);
        }
    }
    painter.text(
        Pos2::new(head_r.left() + 6.0, head_r.top() + 10.0),
        egui::Align2::LEFT_CENTER,
        &g.id_label,
        FontId::proportional(12.5),
        if is_group_focus { CONTENT_DARK } else { g_col },
    );
    let hm_r = Rect::from_min_size(Pos2::new(head_r.right() - 9.0, head_r.top() + 5.0), Vec2::new(4.0, 14.0));
    draw_stereo_meter_v(&painter, hm_r, peaks.0, peaks.1);
    painter.text(
        Pos2::new(head_r.left() + 6.0, head_r.bottom() - 9.0),
        egui::Align2::LEFT_CENTER,
        truncate_text(&g.name, 12),
        FontId::proportional(10.5),
        if is_group_focus { CONTENT_DARK } else { CONTENT_HIGH },
    );
    if head_resp.clicked() {
        project.data.slot_scope = SlotScope::Group;
        project.data.active_slot_idx = 0;
    }

    let sep_r = Rect::from_min_size(Pos2::new(inner_rect.left(), head_r.bottom()), Vec2::new(inner_rect.width(), 3.0));
    painter.rect_filled(sep_r, 0.0, g_col);

    let compact = rect.height() < 410.0;
    let mut cy = sep_r.bottom() + 2.0;

    if mixer_ui.show_io && mixer_ui.expanded {
        let io_h = if compact { 26.0 } else { 34.0 };
        let io_r = Rect::from_min_size(Pos2::new(inner_rect.left(), cy), Vec2::new(inner_rect.width(), io_h));
        painter.text(Pos2::new(io_r.left() + 6.0, io_r.top() + 6.0), egui::Align2::LEFT_CENTER, "Off", FontId::proportional(8.8), CONTENT_LOW);

        // Perform FX quick shortcut pill in Group IO row
        let pfx_r = Rect::from_min_size(Pos2::new(io_r.left() + 4.0, io_r.bottom() - 14.0), Vec2::new(io_r.width() - 8.0, 12.5));
        let pfx_resp = ui
            .interact(pfx_r, ui.make_persistent_id("mix_grp_pfx_shortcut"), Sense::click())
            .on_hover_text("Open / Focus Group Perform FX XY Pad");
        let has_pfx = g.slots.iter().any(|s| matches!(s.plugin, SlotPlugin::PerformFx(_)));
        painter.rect_filled(
            pfx_r,
            1.5,
            if g.perform_fx.engaged || has_pfx {
                SURFACE_02
            } else if pfx_resp.hovered() {
                SURFACE_01
            } else {
                SURFACE_00
            },
        );
        painter.text(
            pfx_r.center(),
            egui::Align2::CENTER_CENTER,
            "Perform FX",
            FontId::proportional(8.2),
            if g.perform_fx.engaged {
                KNOB_ORANGE
            } else if has_pfx || pfx_resp.hovered() {
                CONTENT_HIGH
            } else {
                CONTENT_LOW
            },
        );
        if pfx_resp.clicked() {
            project.data.slot_scope = SlotScope::Group;
            if let Some(pos) = project.active_group().slots.iter().position(|s| matches!(s.plugin, SlotPlugin::PerformFx(_))) {
                project.data.active_slot_idx = pos;
            } else {
                project.insert_fx_slot(SlotPlugin::PerformFx(g.perform_fx));
            }
        }
        painter.hline(io_r.x_range(), io_r.bottom(), Stroke::new(1.0, BORDER_SUB));
        cy = io_r.bottom() + 1.0;
    }

    if mixer_ui.show_plugins && mixer_ui.expanded {
        let slot_box_h = if compact { 48.0 } else { 68.0 };
        let sl_area = Rect::from_min_size(Pos2::new(inner_rect.left(), cy), Vec2::new(inner_rect.width(), slot_box_h));
        render_strip_slot_list(
            ui,
            &painter,
            project,
            SlotScope::Group,
            gi,
            &g.slots,
            sl_area,
            is_group_focus,
            compact,
        );
        painter.hline(sl_area.x_range(), sl_area.bottom(), Stroke::new(1.0, BORDER_SUB));
        cy = sl_area.bottom() + 2.0;
    }

    let aux_row_h = if compact { 14.0 } else { 18.0 };
    let aux_h = if mixer_ui.show_aux { aux_row_h * 2.0 + 2.0 } else { 0.0 };
    let io_out_h = if mixer_ui.show_io { if compact { 14.0 } else { 18.0 } } else { 0.0 };
    let footer_h = (if compact { 32.0 } else { 38.0 }) + aux_h + io_out_h;

    let pan_h = if compact { 10.0 } else { 11.0 };
    let pan_r = Rect::from_min_size(Pos2::new(inner_rect.left() + 6.0, cy + 2.0), Vec2::new(inner_rect.width() - 12.0, pan_h));
    let mut g_pan = project.active_group().pan;
    if draw_pan_slider(ui, &painter, "mix_sum_grp_pan", pan_r, &mut g_pan, g_col_raw) {
        project.active_group_mut().pan = g_pan;
        project.data.dirty = true;
    }

    let fader_top = pan_r.bottom() + 3.0;
    let fader_bot = (inner_rect.bottom() - footer_h).max(fader_top + 28.0);
    let fader_area = Rect::from_min_max(Pos2::new(inner_rect.left(), fader_top), Pos2::new(inner_rect.right(), fader_bot));
    let mut g_vol = project.active_group().volume_db;
    if draw_fader_and_meter(ui, &painter, "mix_sum_grp_fdr", fader_area, &mut g_vol, peaks, false) {
        project.active_group_mut().volume_db = g_vol;
        project.data.dirty = true;
    }

    if g.mute {
        let mute_body = Rect::from_min_max(Pos2::new(inner_rect.left(), sep_r.bottom()), Pos2::new(inner_rect.right(), fader_bot));
        painter.rect_filled(mute_body, 0.0, CHANNEL_MUTED_SHADE);
    }

    let mut fy = fader_bot + 2.0;
    let mute_r = Rect::from_min_size(Pos2::new(inner_rect.left() + 6.0, fy), Vec2::new(36.0, 14.0));
    if ui.interact(mute_r, ui.make_persistent_id("mix_grp_mute"), Sense::click()).clicked() {
        project.apply_tx("Toggle Group Mute", |d| {
            let g_i = d.active_group_idx;
            d.groups[g_i].mute = !d.groups[g_i].mute;
        });
    }
    painter.text(
        Pos2::new(mute_r.left(), mute_r.center().y),
        egui::Align2::LEFT_CENTER,
        "Mute",
        FontId::proportional(9.5),
        if g.mute { SEMANTIC_ORANGE } else { CONTENT_MED },
    );
    let solo_r = Rect::from_center_size(Pos2::new(inner_rect.right() - 14.0, mute_r.center().y), Vec2::splat(14.0));
    if ui.interact(solo_r, ui.make_persistent_id("mix_grp_solo"), Sense::click()).clicked() {
        project.apply_tx("Toggle Group Solo", |d| {
            let g_i = d.active_group_idx;
            d.groups[g_i].solo = !d.groups[g_i].solo;
        });
    }
    paint_icon(&painter, solo_r.center(), 10.0, IconKind::Headphones, if g.solo { CONTENT_HIGH } else { CONTENT_LOW });
    fy += if compact { 15.0 } else { 18.0 };

    let badge = Rect::from_min_size(
        Pos2::new(inner_rect.left() + 4.0, fy),
        Vec2::new(inner_rect.width() - 8.0, if compact { 14.0 } else { 16.0 }),
    );
    painter.rect_filled(badge, 1.0, SURFACE_02);
    painter.text(Pos2::new(badge.left() + 6.0, badge.center().y), egui::Align2::LEFT_CENTER, "MASTER", FontId::proportional(8.8), CONTENT_HIGH);
    fy += if compact { 16.0 } else { 19.0 };

    if mixer_ui.show_aux {
        for (a_idx, lbl) in [(0, "AUX 1"), (1, "AUX 2")] {
            painter.text(Pos2::new(inner_rect.left() + 6.0, fy + aux_row_h * 0.5), egui::Align2::LEFT_CENTER, lbl, FontId::proportional(8.5), CONTENT_LOW);
            let k_r = Rect::from_center_size(Pos2::new(inner_rect.right() - 12.0, fy + aux_row_h * 0.5), Vec2::splat(13.0));
            let val = if a_idx == 0 {
                &mut project.active_group_mut().aux1
            } else {
                &mut project.active_group_mut().aux2
            };
            if mini_aux_knob(ui, ("mix_grp_aux", a_idx), k_r, val, if *val > 0.01 { g_col_raw } else { CONTENT_LOW }) {
                project.data.dirty = true;
            }
            fy += aux_row_h;
        }
    }
}

// ---------------------------------------------------------------------------
// Shared Strip Helpers: Slot List + Catalog, Pan Slider, Fader + Meter
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
fn render_strip_slot_list(
    ui: &mut egui::Ui,
    painter: &egui::Painter,
    project: &mut ForageProject,
    scope: SlotScope,
    target_idx: usize,
    slots: &[InsertSlot],
    sl_area: Rect,
    is_scope_focused: bool,
    compact: bool,
) {
    let row_step = if compact { 11.5 } else { 15.5 };
    let max_visible = if compact { 3 } else { 3 };
    let mut sy = sl_area.top() + 2.0;

    for (sl_i, sl) in slots.iter().take(max_visible).enumerate() {
        let sr = Rect::from_min_size(Pos2::new(sl_area.left() + 2.0, sy), Vec2::new(sl_area.width() - 4.0, row_step - 1.0));
        let is_sl_sel = is_scope_focused && project.data.active_slot_idx == sl_i;
        if is_sl_sel {
            painter.rect_filled(sr, 1.0, SURFACE_03);
        }

        // Bypass dot toggle
        let dot_r = Rect::from_min_size(sr.min, Vec2::new(12.0, sr.height()));
        let dot_resp = ui
            .interact(dot_r, ui.make_persistent_id(("mix_sl_byp", scope_id(scope), target_idx, sl_i)), Sense::click())
            .on_hover_text(if sl.enabled { "Bypass Plugin" } else { "Enable Plugin" });
        painter.circle_filled(
            Pos2::new(sr.left() + 6.0, sr.center().y),
            2.3,
            if sl.enabled {
                if is_sl_sel { CONTENT_HIGH } else { CONTENT_MED }
            } else {
                CONTENT_SUB
            },
        );
        if dot_resp.clicked() {
            mutate_slots_for(project, scope, target_idx, "Toggle Slot Bypass", |v| {
                if let Some(s) = v.get_mut(sl_i) {
                    s.enabled = !s.enabled;
                }
            });
        }

        // Clickable slot name -> focus in bottom FX Rack + right-click menu
        let lbl_r = Rect::from_min_max(Pos2::new(dot_r.right(), sr.top()), sr.max);
        let lbl_resp = ui.interact(lbl_r, ui.make_persistent_id(("mix_sl", scope_id(scope), target_idx, sl_i)), Sense::click());
        if lbl_resp.hovered() && !is_sl_sel {
            painter.rect_filled(sr, 1.0, STATE_HOVERED);
        }
        painter.text(
            Pos2::new(sr.left() + 12.0, sr.center().y),
            egui::Align2::LEFT_CENTER,
            ellipsize_slot_name(sl.plugin.short_name()),
            FontId::proportional(if compact { 8.5 } else { 9.5 }),
            if !sl.enabled {
                CONTENT_SUB
            } else if is_sl_sel {
                CONTENT_HIGH
            } else {
                CONTENT_MED
            },
        );
        if lbl_resp.clicked() {
            focus_scope_slot(project, scope, target_idx, sl_i);
        }
        lbl_resp.context_menu(|ui| {
            if ui.button(if sl.enabled { "Bypass Slot" } else { "Enable Slot" }).clicked() {
                mutate_slots_for(project, scope, target_idx, "Toggle Slot Bypass", |v| {
                    if let Some(s) = v.get_mut(sl_i) {
                        s.enabled = !s.enabled;
                    }
                });
                ui.close();
            }
            if ui.button("Reset to Default").clicked() {
                mutate_slots_for(project, scope, target_idx, "Reset Slot", |v| {
                    if let Some(s) = v.get_mut(sl_i) {
                        s.plugin.reset_to_default();
                        s.preset_name = "<noname>".into();
                    }
                });
                ui.close();
            }
            if ui.button("Undock Floating Window").clicked() {
                focus_scope_slot(project, scope, target_idx, sl_i);
                project.data.floating_plugin_slot = Some((scope, sl_i));
                ui.close();
            }
            ui.separator();
            if ui.button("Remove Slot").clicked() {
                mutate_slots_for(project, scope, target_idx, "Remove Slot", |v| {
                    if sl_i < v.len() {
                        v.remove(sl_i);
                    }
                });
                if project.data.active_slot_idx >= sl_i && project.data.active_slot_idx > 0 {
                    project.data.active_slot_idx -= 1;
                }
                ui.close();
            }
        });

        sy += row_step;
    }

    // '+' add slot with full Generator + 14 Internal FX + Perform FX catalog popup
    let add_sr = Rect::from_min_size(Pos2::new(sl_area.left() + 2.0, sy), Vec2::new(sl_area.width() - 4.0, 13.0));
    let add_resp = ui
        .interact(add_sr, ui.make_persistent_id(("mix_sl_add", scope_id(scope), target_idx)), Sense::click())
        .on_hover_text("Add Internal Generator or FX Plug-in");
    if add_resp.hovered() {
        painter.rect_filled(add_sr, 1.0, STATE_HOVERED);
    }
    paint_icon(
        painter,
        Pos2::new(add_sr.left() + 8.0, add_sr.center().y),
        8.0,
        IconKind::Plus,
        if add_resp.hovered() { CONTENT_HIGH } else { CONTENT_MED },
    );
    if slots.len() > max_visible {
        painter.text(
            Pos2::new(add_sr.right() - 4.0, add_sr.center().y),
            egui::Align2::RIGHT_CENTER,
            format!("+{}", slots.len() - max_visible),
            FontId::proportional(8.0),
            CONTENT_LOW,
        );
    }
    if add_resp.clicked() {
        egui::Popup::open_id(ui.ctx(), add_resp.id);
    }
    add_resp.context_menu(|ui| {
        if let Some(plugin) = show_plugin_catalog_menu(ui) {
            focus_scope_slot(project, scope, target_idx, 0);
            project.insert_fx_slot(plugin);
            ui.close();
        }
    });
}

fn focus_scope_slot(project: &mut ForageProject, scope: SlotScope, target_idx: usize, slot_idx: usize) {
    project.data.slot_scope = scope;
    match scope {
        SlotScope::Sound => project.data.active_sound_idx = target_idx,
        SlotScope::Group => project.data.active_group_idx = target_idx,
        SlotScope::Master => {}
    }
    project.data.active_slot_idx = slot_idx;
}

fn mutate_slots_for(
    project: &mut ForageProject,
    scope: SlotScope,
    target_idx: usize,
    label: &str,
    f: impl FnOnce(&mut Vec<InsertSlot>),
) {
    project.apply_tx(label, |d| match scope {
        SlotScope::Master => f(&mut d.master_slots),
        SlotScope::Group => {
            if let Some(g) = d.groups.get_mut(target_idx) {
                f(&mut g.slots);
            }
        }
        SlotScope::Sound => {
            let gi = d.active_group_idx.min(d.groups.len().saturating_sub(1));
            if let Some(s) = d.groups.get_mut(gi).and_then(|g| g.sounds.get_mut(target_idx)) {
                f(&mut s.slots);
            }
        }
    });
}

fn show_plugin_catalog_menu(ui: &mut egui::Ui) -> Option<SlotPlugin> {
    let mut picked: Option<SlotPlugin> = None;
    ui.set_min_width(170.0);
    ui.menu_button("Generators", |ui| {
        for entry in SlotPlugin::catalog_generators() {
            if entry.key == "drumsynth" {
                ui.menu_button("Drum Synth", |ui| {
                    for (key, lbl) in [
                        ("drumsynthkick", "Kick"),
                        ("drumsynthsnare", "Snare"),
                        ("drumsynthhihat", "HiHat"),
                        ("drumsynthtom", "Tom"),
                        ("drumsynthperc", "Perc"),
                        ("drumsynthcymbal", "Cymbal"),
                    ] {
                        if ui.button(lbl).clicked() {
                            picked = SlotPlugin::default_for_key(key);
                        }
                    }
                });
            } else if ui.button(entry.label).clicked() {
                picked = SlotPlugin::default_for_key(entry.key);
            }
        }
    });
    ui.separator();
    ui.label(egui::RichText::new("Internal FX").strong().size(11.0));
    for entry in SlotPlugin::catalog_fx() {
        if ui.button(entry.label).clicked() {
            picked = SlotPlugin::default_for_key(entry.key);
        }
    }
    picked
}

fn draw_pan_slider(
    ui: &mut egui::Ui,
    painter: &egui::Painter,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    rect: Rect,
    pan: &mut f32,
    accent: Color32,
) -> bool {
    let resp = ui.interact(rect.expand2(Vec2::new(1.0, 2.0)), ui.make_persistent_id(id_salt), Sense::click_and_drag());
    let mut changed = false;
    if resp.dragged() {
        let dx = resp.drag_delta().x;
        if dx.abs() > 0.0 {
            let sens = if ui.input(|i| i.modifiers.shift) { 0.004 } else { 0.015 };
            *pan = (*pan + dx * sens).clamp(-1.0, 1.0);
            changed = true;
        }
    }
    if resp.double_clicked() {
        *pan = 0.0;
        changed = true;
    }

    painter.rect_filled(rect, 1.5, SURFACE_01);
    if resp.hovered() || resp.dragged() {
        painter.rect_filled(rect, 1.5, STATE_HOVERED);
    }
    painter.rect_stroke(rect, 1.5, Stroke::new(1.0, BORDER_SUB), StrokeKind::Inside);

    let cx = rect.center().x;
    let p = pan.clamp(-1.0, 1.0);
    let tx = cx + p * (rect.width() * 0.5 - 3.0);

    // Center tick
    painter.vline(cx, (rect.top() + 2.0)..=(rect.bottom() - 2.0), Stroke::new(1.0, BORDER_MED));

    // Active pan bar from center
    if p.abs() > 0.01 {
        let fill_min = cx.min(tx);
        let fill_max = cx.max(tx);
        let fill_r = Rect::from_min_max(Pos2::new(fill_min, rect.top() + 2.0), Pos2::new(fill_max, rect.bottom() - 2.0));
        painter.rect_filled(fill_r, 0.5, with_alpha(accent, 180));
    }

    // Pan handle tick
    painter.rect_filled(
        Rect::from_center_size(Pos2::new(tx, rect.center().y), Vec2::new(3.0, rect.height() - 2.0)),
        0.5,
        Color32::from_rgb(0xE8, 0xE8, 0xE8),
    );

    let pan_txt = if p.abs() < 0.015 {
        "Pan: C".to_string()
    } else if p < 0.0 {
        format!("Pan: {:.0}% L", -p * 100.0)
    } else {
        format!("Pan: {:.0}% R", p * 100.0)
    };
    resp.on_hover_text(pan_txt);
    changed
}

fn draw_fader_and_meter(
    ui: &mut egui::Ui,
    painter: &egui::Painter,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    fader_area: Rect,
    volume_db: &mut f32,
    peaks: (f32, f32),
    wide_master: bool,
) -> bool {
    let track_x = fader_area.left() + if wide_master { 34.0 } else { 29.0 };
    let track_r = Rect::from_min_max(
        Pos2::new(track_x, fader_area.top() + 12.0),
        Pos2::new(track_x + 4.0, fader_area.bottom() - 6.0),
    );
    let db_to_y = |db: f32| -> f32 {
        let norm = ((db + 60.0) / 70.0).clamp(0.0, 1.0);
        track_r.bottom() - norm * track_r.height()
    };

    let show_all_ticks = track_r.height() >= 95.0;
    for &(db_val, lbl) in &[
        (10.0, "10"),
        (0.0, "0"),
        (-10.0, "10"),
        (-20.0, "20"),
        (-30.0, "30"),
        (-60.0, "∞"),
    ] {
        if !show_all_ticks && (db_val == 10.0 || db_val == -10.0 || db_val == -30.0) {
            continue;
        }
        let y = db_to_y(db_val);
        painter.text(
            Pos2::new(fader_area.left() + if wide_master { 16.0 } else { 14.0 }, y),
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
    let fader_resp = ui.interact(track_r.expand2(Vec2::new(10.0, 4.0)), ui.make_persistent_id(id_salt), Sense::click_and_drag());
    let mut changed = false;
    if fader_resp.dragged() {
        let dy = fader_resp.drag_delta().y;
        if dy.abs() > 0.0 {
            let sens = if ui.input(|i| i.modifiers.shift) { 0.12 } else { 0.35 };
            *volume_db = (*volume_db - dy * sens).clamp(-60.0, 10.0);
            changed = true;
        }
    }
    if fader_resp.double_clicked() {
        *volume_db = 0.0;
        changed = true;
    }
    let cap_y = db_to_y(*volume_db);
    draw_mixer_fader_thumb(painter, Pos2::new(track_r.center().x, cap_y), 16.0);

    let vol_tip = if *volume_db <= -59.9 {
        "-inf dB".to_string()
    } else {
        format!("{:+.1} dB", *volume_db)
    };
    fader_resp.on_hover_text(vol_tip);

    let mtr_r = Rect::from_min_max(
        Pos2::new(fader_area.right() - if wide_master { 20.0 } else { 18.0 }, track_r.top()),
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
        if peak_max > 1.0 { CONTENT_HIGH } else { CONTENT_SUB },
    );
    draw_stereo_meter_v(painter, mtr_r, peaks.0, peaks.1);

    changed
}

// ---------------------------------------------------------------------------
// Horizontal FX & Synth Card Rack (`FXR-001..FXR-005`)
// ---------------------------------------------------------------------------

enum CardAction {
    None,
    Remove,
    Undock,
    JumpToSampling,
    MoveLeft,
    MoveRight,
}

fn render_fx_rack_section(ui: &mut egui::Ui, project: &mut ForageProject, rect: Rect) {
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, SURFACE_00);

    let scope = project.data.slot_scope;
    let slots = project.active_slots().to_vec();
    let mut updated_slots = slots.clone();
    let mut changed = false;
    let mut action_at: Option<(usize, CardAction)> = None;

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
                let total_slots = updated_slots.len();
                for (slot_idx, slot) in updated_slots.iter_mut().enumerate() {
                    let is_focused = project.data.active_slot_idx == slot_idx;
                    let (ch, act) = render_fx_module_card(
                        ui,
                        ("docked", scope_id(scope), slot_idx),
                        slot_idx,
                        total_slots,
                        slot,
                        is_focused,
                        false,
                    );
                    if ch {
                        changed = true;
                        project.data.active_slot_idx = slot_idx;
                    }
                    if !matches!(act, CardAction::None) {
                        action_at = Some((slot_idx, act));
                    }
                }
                // '+' add slot button on right (FXR-001) with full catalog popup
                let (add_rect, add_resp) = ui.allocate_exact_size(Vec2::new(36.0, FX_PRESET_BAR_H + FX_MODULE_H), Sense::click());
                if add_resp.hovered() {
                    ui.painter().rect_filled(add_rect, 2.0, STATE_HOVERED);
                }
                paint_icon(
                    ui.painter(),
                    add_rect.center(),
                    14.0,
                    IconKind::Plus,
                    if add_resp.hovered() { CONTENT_HIGH } else { CONTENT_LOW },
                );
                if add_resp.clicked() {
                    egui::Popup::open_id(ui.ctx(), add_resp.id);
                }
                add_resp.context_menu(|ui| {
                    if let Some(plugin) = show_plugin_catalog_menu(ui) {
                        project.insert_fx_slot(plugin);
                        ui.close();
                    }
                });
            });
        });

    if changed {
        *project.active_slots_mut() = updated_slots;
        project.data.dirty = true;
    }

    if let Some((idx, act)) = action_at {
        match act {
            CardAction::None => {}
            CardAction::Remove => {
                project.apply_tx("Remove Slot", |d| {
                    let s_vec = match d.slot_scope {
                        SlotScope::Master => &mut d.master_slots,
                        SlotScope::Group => {
                            let gi = d.active_group_idx.min(d.groups.len().saturating_sub(1));
                            &mut d.groups[gi].slots
                        }
                        SlotScope::Sound => {
                            let gi = d.active_group_idx.min(d.groups.len().saturating_sub(1));
                            let si = d.active_sound_idx.min(d.groups[gi].sounds.len().saturating_sub(1));
                            &mut d.groups[gi].sounds[si].slots
                        }
                    };
                    if idx < s_vec.len() {
                        s_vec.remove(idx);
                    }
                    d.active_slot_idx = d.active_slot_idx.min(s_vec.len().saturating_sub(1));
                });
            }
            CardAction::Undock => {
                project.data.active_slot_idx = idx;
                project.data.floating_plugin_slot = Some((scope, idx));
            }
            CardAction::JumpToSampling => {
                project.data.slot_scope = SlotScope::Sound;
                project.data.pattern_editor_mode = PatternEditorMode::Sampling;
            }
            CardAction::MoveLeft => {
                if idx > 0 {
                    project.apply_tx("Reorder Slot Left", |d| {
                        let s_vec = match d.slot_scope {
                            SlotScope::Master => &mut d.master_slots,
                            SlotScope::Group => {
                                let gi = d.active_group_idx.min(d.groups.len().saturating_sub(1));
                                &mut d.groups[gi].slots
                            }
                            SlotScope::Sound => {
                                let gi = d.active_group_idx.min(d.groups.len().saturating_sub(1));
                                let si = d.active_sound_idx.min(d.groups[gi].sounds.len().saturating_sub(1));
                                &mut d.groups[gi].sounds[si].slots
                            }
                        };
                        if idx < s_vec.len() {
                            s_vec.swap(idx - 1, idx);
                            d.active_slot_idx = idx - 1;
                        }
                    });
                }
            }
            CardAction::MoveRight => {
                project.apply_tx("Reorder Slot Right", |d| {
                    let s_vec = match d.slot_scope {
                        SlotScope::Master => &mut d.master_slots,
                        SlotScope::Group => {
                            let gi = d.active_group_idx.min(d.groups.len().saturating_sub(1));
                            &mut d.groups[gi].slots
                        }
                        SlotScope::Sound => {
                            let gi = d.active_group_idx.min(d.groups.len().saturating_sub(1));
                            let si = d.active_sound_idx.min(d.groups[gi].sounds.len().saturating_sub(1));
                            &mut d.groups[gi].sounds[si].slots
                        }
                    };
                    if idx + 1 < s_vec.len() {
                        s_vec.swap(idx, idx + 1);
                        d.active_slot_idx = idx + 1;
                    }
                });
            }
        }
    }
}

fn render_floating_plugin_window(ui: &mut egui::Ui, project: &mut ForageProject) {
    let Some((scope, slot_idx)) = project.data.floating_plugin_slot else {
        return;
    };
    let slot_opt = match scope {
        SlotScope::Master => project.data.master_slots.get(slot_idx).cloned(),
        SlotScope::Group => project.active_group().slots.get(slot_idx).cloned(),
        SlotScope::Sound => project.active_sound().slots.get(slot_idx).cloned(),
    };
    let Some(mut slot_copy) = slot_opt else {
        project.data.floating_plugin_slot = None;
        return;
    };

    let scope_lbl = match scope {
        SlotScope::Master => "Master",
        SlotScope::Group => &project.active_group().name,
        SlotScope::Sound => &project.active_sound().name,
    };
    let title = format!("{} — {}", scope_lbl, slot_copy.plugin.title_upper());
    let mut open = true;
    let mut changed = false;
    let mut action = CardAction::None;

    egui::Window::new(title)
        .id(ui.make_persistent_id("floating_fx_window"))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .frame(egui::Frame::window(ui.style()).fill(SURFACE_05).inner_margin(4))
        .show(ui.ctx(), |ui| {
            let (ch, act) = render_fx_module_card(
                ui,
                ("floating", scope_id(scope), slot_idx),
                slot_idx,
                1,
                &mut slot_copy,
                true,
                true,
            );
            changed = ch;
            action = act;
        });

    if changed {
        match scope {
            SlotScope::Master => {
                if let Some(s) = project.data.master_slots.get_mut(slot_idx) {
                    *s = slot_copy;
                }
            }
            SlotScope::Group => {
                if let Some(s) = project.active_group_mut().slots.get_mut(slot_idx) {
                    *s = slot_copy;
                }
            }
            SlotScope::Sound => {
                if let Some(s) = project.active_sound_mut().slots.get_mut(slot_idx) {
                    *s = slot_copy;
                }
            }
        }
        project.data.dirty = true;
    }

    match action {
        CardAction::Remove => {
            mutate_slots_for(project, scope, project.data.active_sound_idx, "Remove Slot", |v| {
                if slot_idx < v.len() {
                    v.remove(slot_idx);
                }
            });
            project.data.floating_plugin_slot = None;
        }
        CardAction::JumpToSampling => {
            project.data.slot_scope = SlotScope::Sound;
            project.data.pattern_editor_mode = PatternEditorMode::Sampling;
        }
        _ => {}
    }
    if !open {
        project.data.floating_plugin_slot = None;
    }
}

fn card_width_for_plugin(plugin: &SlotPlugin) -> f32 {
    match plugin {
        SlotPlugin::Eq(_) => FX_MODULE_W_633,
        SlotPlugin::FreqShifter(_)
        | SlotPlugin::Reflex(_)
        | SlotPlugin::Sampler { .. }
        | SlotPlugin::PerformFx(_) => FX_MODULE_W_316,
        _ => {
            let n = plugin.param_count();
            if n <= 3 {
                FX_MODULE_W_236
            } else if n <= 6 {
                FX_MODULE_W_316
            } else {
                FX_MODULE_W_396
            }
        }
    }
}

fn render_fx_module_card(
    ui: &mut egui::Ui,
    id_salt: impl std::hash::Hash + Copy + std::fmt::Debug,
    slot_idx: usize,
    total_slots: usize,
    slot: &mut InsertSlot,
    is_focused: bool,
    is_floating: bool,
) -> (bool, CardAction) {
    let width = card_width_for_plugin(&slot.plugin);
    let total_h = FX_PRESET_BAR_H + FX_MODULE_H;
    let (card_rect, _) = ui.allocate_exact_size(Vec2::new(width, total_h), Sense::hover());
    let painter = ui.painter_at(card_rect);
    let mut changed = false;
    let mut action = CardAction::None;

    // 1. 26px Preset Header Bar (`#2B2B2B` via `draw_card_preset_bar` + Undock button + menu)
    let preset_r = Rect::from_min_size(card_rect.min, Vec2::new(width, FX_PRESET_BAR_H));
    let preset_resp = draw_card_preset_bar(
        ui,
        (id_salt, "preset_bar"),
        preset_r,
        &slot.preset_name,
        slot.enabled,
    );
    if is_focused && !is_floating {
        painter.hline(preset_r.x_range(), preset_r.top() + 0.5, Stroke::new(1.0, STROKE_MED_LIGHT));
    }

    let mut undock_clicked = false;
    if !is_floating {
        let undock_r = Rect::from_center_size(
            Pos2::new(preset_r.right() - 32.0, preset_r.center().y),
            Vec2::splat(16.0),
        );
        let undock_resp = ui
            .interact(undock_r, ui.make_persistent_id((id_salt, "undock")), Sense::click())
            .on_hover_text("Undock Floating Window");
        if undock_resp.hovered() {
            painter.rect_filled(undock_r, 1.5, STATE_HOVERED);
        }
        paint_icon(
            &painter,
            undock_r.center(),
            10.0,
            IconKind::UndockWindow,
            if undock_resp.hovered() { CONTENT_HIGH } else { CONTENT_MED },
        );
        if undock_resp.clicked() {
            action = CardAction::Undock;
            undock_clicked = true;
        }
    }

    if preset_resp.clicked() && !undock_clicked {
        egui::Popup::open_id(ui.ctx(), preset_resp.id);
    }
    preset_resp.context_menu(|ui| {
        if ui.button("Init Default").clicked() {
            slot.preset_name = "<noname>".into();
            slot.plugin.reset_to_default();
            changed = true;
            ui.close();
        }
        if ui.button("Preset: Studio Color").clicked() {
            slot.preset_name = "Studio Color".into();
            apply_studio_color_preset(&mut slot.plugin);
            changed = true;
            ui.close();
        }
        if ui.button(if slot.enabled { "Bypass Slot" } else { "Enable Slot" }).clicked() {
            slot.enabled = !slot.enabled;
            changed = true;
            ui.close();
        }
        if !is_floating {
            if ui.button("Undock Floating Window").clicked() {
                action = CardAction::Undock;
                ui.close();
            }
            if slot_idx > 0 && ui.button("Move Left").clicked() {
                action = CardAction::MoveLeft;
                ui.close();
            }
            if slot_idx + 1 < total_slots && ui.button("Move Right").clicked() {
                action = CardAction::MoveRight;
                ui.close();
            }
        }
        ui.separator();
        if ui.button("Remove Slot").clicked() {
            action = CardAction::Remove;
            ui.close();
        }
    });

    // 2. Module body (`200px` height on `SURFACE_05` #212121 + 1px black border + subtle top bevel)
    let body_r = Rect::from_min_size(Pos2::new(card_rect.left(), preset_r.bottom()), Vec2::new(width, FX_MODULE_H));
    painter.rect_filled(body_r, 1.0, SURFACE_05);
    painter.rect_stroke(body_r, 1.0, Stroke::new(1.0, BLACK), StrokeKind::Inside);
    painter.hline(
        (body_r.left() + 1.0)..=(body_r.right() - 1.0),
        body_r.top() + 1.0,
        Stroke::new(1.0, STROKE_SUB_LIGHT),
    );

    let accent = if slot.enabled { KNOB_ORANGE } else { CONTENT_SUB };

    // Stylized Headline at `(20, 11)`
    painter.text(
        Pos2::new(body_r.left() + 20.0, body_r.top() + 11.0),
        egui::Align2::LEFT_TOP,
        slot.plugin.title_upper(),
        FontId::proportional(13.5),
        if slot.enabled { CONTENT_MED } else { CONTENT_SUB },
    );

    let origin = body_r.min;
    match &mut slot.plugin {
        SlotPlugin::FreqShifter(p) => {
            // Exact coordinates from FreqShifter.txt (`316px`, `x = 31, 121, 211`, `y = 49, 132`)
            let c_txt = format!("{:.2}", p.coarse);
            let fb_txt = format!("{:.0}%", p.feedback * 100.0);
            let mx_txt = format!("{:.0}%", p.mix * 100.0);
            let fn_txt = format!("{:+.1} Hz", (p.fine - 0.5) * 40.0);
            let st_txt = format!("{:.0}%", p.stereo * 100.0);

            changed |= maschine_knob_at(ui, (id_salt, "fs_coarse"), Pos2::new(origin.x + 31.0, origin.y + 49.0), 74.0, KnobSize::Big, &mut p.coarse, 0.70, "Coarse", &c_txt, false, accent).1;
            changed |= maschine_knob_at(ui, (id_salt, "fs_fb"), Pos2::new(origin.x + 121.0, origin.y + 49.0), 74.0, KnobSize::Big, &mut p.feedback, 0.78, "Feedback", &fb_txt, false, accent).1;
            changed |= maschine_knob_at(ui, (id_salt, "fs_mix"), Pos2::new(origin.x + 211.0, origin.y + 49.0), 74.0, KnobSize::Big, &mut p.mix, 0.75, "Mix", &mx_txt, false, accent).1;

            changed |= maschine_knob_at(ui, (id_salt, "fs_fine"), Pos2::new(origin.x + 31.0, origin.y + 132.0), 74.0, KnobSize::Small, &mut p.fine, 0.5, "Fine", &fn_txt, true, accent).1;
            changed |= maschine_knob_at(ui, (id_salt, "fs_stereo"), Pos2::new(origin.x + 121.0, origin.y + 132.0), 74.0, KnobSize::Small, &mut p.stereo, 0.89, "Stereo", &st_txt, false, accent).1;

            let inv_r = Rect::from_min_size(Pos2::new(origin.x + 210.0, origin.y + 132.0), Vec2::new(74.0, 52.0));
            let inv_resp = ui.interact(inv_r, ui.make_persistent_id((id_salt, "fs_invert")), Sense::click());
            if inv_resp.clicked() {
                p.invert = !p.invert;
                changed = true;
            }
            paint_icon(
                &painter,
                Pos2::new(inv_r.center().x, inv_r.top() + 17.0),
                14.0,
                IconKind::InvertCircle,
                if p.invert { accent } else { CONTENT_SUB },
            );
            painter.text(
                Pos2::new(inv_r.center().x, inv_r.top() + 38.0),
                egui::Align2::CENTER_TOP,
                "Invert",
                FontId::proportional(10.5),
                if inv_resp.hovered() { CONTENT_HIGH } else { CONTENT_MED },
            );
        }
        SlotPlugin::Reflex(p) => {
            // Exact coordinates from Reflex.txt (`316px`, `x = 31, 121, 211`)
            let cl_txt = format!("{:.0}%", p.color * 100.0);
            let sm_txt = format!("{:.0}%", p.smooth * 100.0);
            let mx_txt = format!("{:.0}%", p.mix * 100.0);
            let sz_txt = format!("{:.0}%", p.size * 100.0);

            changed |= maschine_knob_at(ui, (id_salt, "rx_color"), Pos2::new(origin.x + 31.0, origin.y + 49.0), 74.0, KnobSize::Big, &mut p.color, 0.50, "Color", &cl_txt, false, accent).1;
            changed |= maschine_knob_at(ui, (id_salt, "rx_smooth"), Pos2::new(origin.x + 121.0, origin.y + 49.0), 74.0, KnobSize::Big, &mut p.smooth, 0.75, "Smooth", &sm_txt, false, accent).1;
            changed |= maschine_knob_at(ui, (id_salt, "rx_mix"), Pos2::new(origin.x + 211.0, origin.y + 49.0), 74.0, KnobSize::Big, &mut p.mix, 0.50, "Mix", &mx_txt, false, accent).1;
            changed |= maschine_knob_at(ui, (id_salt, "rx_size"), Pos2::new(origin.x + 121.0, origin.y + 132.0), 74.0, KnobSize::Small, &mut p.size, 0.25, "Size", &sz_txt, false, accent).1;
        }
        SlotPlugin::Eq(p) => {
            // Exact separators at x = 89, 192, 351, 510 per EQ.txt:149-171
            for sx in [89.0, 192.0, 351.0, 510.0] {
                draw_etched_vsep(&painter, origin.x + sx, (body_r.top() + 8.0)..=(body_r.bottom() - 8.0));
            }
            for (hx, lbl) in [(140.5, "LOW"), (271.5, "LOW-MID"), (430.5, "HIGH-MID"), (566.0, "HIGH")] {
                painter.text(Pos2::new(origin.x + hx, origin.y + 17.0), egui::Align2::CENTER_TOP, lbl, FontId::proportional(10.0), CONTENT_LOW);
            }

            // OutputGain (18, 132) bipolar
            let mut out_n = ((p.output_gain_db + 20.0) / 40.0).clamp(0.0, 1.0);
            if maschine_knob_at(ui, (id_salt, "eq_out"), Pos2::new(origin.x + 18.0, origin.y + 132.0), 53.0, KnobSize::Small, &mut out_n, 0.5, "Gain", &format!("{:+.1} dB", p.output_gain_db), true, accent).1 {
                p.output_gain_db = out_n * 40.0 - 20.0;
                changed = true;
            }

            // Top bipolar Gain knobs (Y=49; X=114, 245, 404, 534)
            let mut lg_n = ((p.low_gain_db + 20.0) / 40.0).clamp(0.0, 1.0);
            if maschine_knob_at(ui, (id_salt, "eq_lg"), Pos2::new(origin.x + 114.0, origin.y + 49.0), 53.0, KnobSize::Big, &mut lg_n, 0.5, "Gain", &format!("{:+.1} dB", p.low_gain_db), true, accent).1 {
                p.low_gain_db = lg_n * 40.0 - 20.0;
                changed = true;
            }
            let mut m1g_n = ((p.mid1_gain_db + 20.0) / 40.0).clamp(0.0, 1.0);
            if maschine_knob_at(ui, (id_salt, "eq_m1g"), Pos2::new(origin.x + 245.0, origin.y + 49.0), 53.0, KnobSize::Big, &mut m1g_n, 0.5, "Gain", &format!("{:+.1} dB", p.mid1_gain_db), true, accent).1 {
                p.mid1_gain_db = m1g_n * 40.0 - 20.0;
                changed = true;
            }
            let mut m2g_n = ((p.mid2_gain_db + 20.0) / 40.0).clamp(0.0, 1.0);
            if maschine_knob_at(ui, (id_salt, "eq_m2g"), Pos2::new(origin.x + 404.0, origin.y + 49.0), 53.0, KnobSize::Big, &mut m2g_n, 0.5, "Gain", &format!("{:+.1} dB", p.mid2_gain_db), true, accent).1 {
                p.mid2_gain_db = m2g_n * 40.0 - 20.0;
                changed = true;
            }
            let mut hg_n = ((p.high_gain_db + 20.0) / 40.0).clamp(0.0, 1.0);
            if maschine_knob_at(ui, (id_salt, "eq_hg"), Pos2::new(origin.x + 534.0, origin.y + 49.0), 64.0, KnobSize::Big, &mut hg_n, 0.5, "Gain", &format!("{:+.1} dB", p.high_gain_db), true, accent).1 {
                p.high_gain_db = hg_n * 40.0 - 20.0;
                changed = true;
            }

            // Bottom Freq / Width knobs (Y=132)
            let mut lf_n = hz_to_log_norm(p.low_freq_hz, 20.0, 8000.0);
            if maschine_knob_at(ui, (id_salt, "eq_lf"), Pos2::new(origin.x + 114.0, origin.y + 132.0), 53.0, KnobSize::Small, &mut lf_n, hz_to_log_norm(248.0, 20.0, 8000.0), "Freq", &format!("{:.0} Hz", p.low_freq_hz), false, accent).1 {
                p.low_freq_hz = log_norm_to_hz(lf_n, 20.0, 8000.0);
                changed = true;
            }
            let mut m1f_n = hz_to_log_norm(p.mid1_freq_hz, 40.0, 16000.0);
            if maschine_knob_at(ui, (id_salt, "eq_m1f"), Pos2::new(origin.x + 210.0, origin.y + 132.0), 53.0, KnobSize::Small, &mut m1f_n, hz_to_log_norm(630.0, 40.0, 16000.0), "Freq", &format!("{:.0} Hz", p.mid1_freq_hz), false, accent).1 {
                p.mid1_freq_hz = log_norm_to_hz(m1f_n, 40.0, 16000.0);
                changed = true;
            }
            let mut m1w_n = ((p.mid1_width - 0.1) / 3.9).clamp(0.0, 1.0);
            if maschine_knob_at(ui, (id_salt, "eq_m1w"), Pos2::new(origin.x + 280.0, origin.y + 132.0), 53.0, KnobSize::Small, &mut m1w_n, (0.5 - 0.1) / 3.9, "Width", &format!("{:.2}", p.mid1_width), false, accent).1 {
                p.mid1_width = m1w_n * 3.9 + 0.1;
                changed = true;
            }
            let mut m2f_n = hz_to_log_norm(p.mid2_freq_hz, 40.0, 16000.0);
            if maschine_knob_at(ui, (id_salt, "eq_m2f"), Pos2::new(origin.x + 369.0, origin.y + 132.0), 53.0, KnobSize::Small, &mut m2f_n, hz_to_log_norm(1970.0, 40.0, 16000.0), "Freq", &format!("{:.0} Hz", p.mid2_freq_hz), false, accent).1 {
                p.mid2_freq_hz = log_norm_to_hz(m2f_n, 40.0, 16000.0);
                changed = true;
            }
            let mut m2w_n = ((p.mid2_width - 0.1) / 3.9).clamp(0.0, 1.0);
            if maschine_knob_at(ui, (id_salt, "eq_m2w"), Pos2::new(origin.x + 439.0, origin.y + 132.0), 53.0, KnobSize::Small, &mut m2w_n, (0.5 - 0.1) / 3.9, "Width", &format!("{:.2}", p.mid2_width), false, accent).1 {
                p.mid2_width = m2w_n * 3.9 + 0.1;
                changed = true;
            }
            let mut hf_n = hz_to_log_norm(p.high_freq_hz, 50.0, 20000.0);
            if maschine_knob_at(ui, (id_salt, "eq_hf"), Pos2::new(origin.x + 534.0, origin.y + 132.0), 64.0, KnobSize::Small, &mut hf_n, hz_to_log_norm(2610.0, 50.0, 20000.0), "Freq", &format!("{:.0} Hz", p.high_freq_hz), false, accent).1 {
                p.high_freq_hz = log_norm_to_hz(hf_n, 50.0, 20000.0);
                changed = true;
            }
        }
        SlotPlugin::Sampler {
            tune_semi,
            decay,
            cutoff_hz,
            sample_path,
            ..
        } => {
            let mut tune_n = ((*tune_semi + 24.0) / 48.0).clamp(0.0, 1.0);
            if maschine_knob_at(ui, (id_salt, "smp_tune"), Pos2::new(origin.x + 31.0, origin.y + 49.0), 74.0, KnobSize::Big, &mut tune_n, 0.5, "Tune", &format!("{:+.1} st", *tune_semi), true, accent).1 {
                *tune_semi = tune_n * 48.0 - 24.0;
                changed = true;
            }
            let mut dec_n = ((*decay - 0.05) / 0.95).clamp(0.0, 1.0);
            let dec_txt = if *decay >= 0.99 { "Full".into() } else { format!("{:.0}%", *decay * 100.0) };
            if maschine_knob_at(ui, (id_salt, "smp_decay"), Pos2::new(origin.x + 121.0, origin.y + 49.0), 74.0, KnobSize::Big, &mut dec_n, 1.0, "Decay", &dec_txt, false, accent).1 {
                *decay = dec_n * 0.95 + 0.05;
                changed = true;
            }
            let mut cut_n = hz_to_log_norm(*cutoff_hz, 120.0, 20_000.0);
            if maschine_knob_at(ui, (id_salt, "smp_cut"), Pos2::new(origin.x + 211.0, origin.y + 49.0), 74.0, KnobSize::Big, &mut cut_n, hz_to_log_norm(18_000.0, 120.0, 20_000.0), "Cutoff", &format!("{:.0} Hz", *cutoff_hz), false, accent).1 {
                *cutoff_hz = log_norm_to_hz(cut_n, 120.0, 20_000.0);
                changed = true;
            }

            // Sample badge + Sampling View jump button
            let sample_lbl = sample_path
                .as_ref()
                .and_then(|p| p.file_name())
                .and_then(|s| s.to_str())
                .unwrap_or("Synth Pad Fallback");
            let badge_r = Rect::from_min_size(Pos2::new(origin.x + 20.0, origin.y + 144.0), Vec2::new(184.0, 28.0));
            painter.rect_filled(badge_r, 2.0, SURFACE_00);
            painter.rect_stroke(badge_r, 2.0, Stroke::new(1.0, BORDER_LOW), StrokeKind::Inside);
            paint_icon(&painter, Pos2::new(badge_r.left() + 14.0, badge_r.center().y), 12.0, IconKind::Waveform, CONTENT_MED);
            painter.text(
                Pos2::new(badge_r.left() + 26.0, badge_r.center().y),
                egui::Align2::LEFT_CENTER,
                truncate_text(sample_lbl, 22),
                FontId::proportional(10.0),
                CONTENT_HIGH,
            );

            let jump_r = Rect::from_min_size(Pos2::new(origin.x + 212.0, origin.y + 144.0), Vec2::new(84.0, 28.0));
            let jump_resp = ui
                .interact(jump_r, ui.make_persistent_id((id_salt, "smp_jump")), Sense::click())
                .on_hover_text("Select Sampling Editor mode (press M to view Pattern/Sampling Workspace)");
            painter.rect_filled(jump_r, 2.0, if jump_resp.hovered() { SURFACE_02 } else { SURFACE_01 });
            painter.rect_stroke(jump_r, 2.0, Stroke::new(1.0, BORDER_MED), StrokeKind::Inside);
            paint_icon(
                &painter,
                Pos2::new(jump_r.left() + 14.0, jump_r.center().y),
                11.0,
                IconKind::SamplingWave,
                if jump_resp.hovered() { accent } else { CONTENT_HIGH },
            );
            painter.text(
                Pos2::new(jump_r.left() + 26.0, jump_r.center().y),
                egui::Align2::LEFT_CENTER,
                "Sampling",
                FontId::proportional(10.0),
                CONTENT_HIGH,
            );
            if jump_resp.clicked() {
                action = CardAction::JumpToSampling;
            }
        }
        SlotPlugin::PerformFx(p) => {
            // Interactive XY Performance Pad + Mode switcher + Engage toggle (`316px`)
            let pad_r = Rect::from_min_size(Pos2::new(origin.x + 20.0, origin.y + 42.0), Vec2::new(150.0, 138.0));
            let pad_resp = ui.interact(pad_r, ui.make_persistent_id((id_salt, "pfx_xy")), Sense::click_and_drag());
            painter.rect_filled(pad_r, 2.0, SURFACE_DEEP);
            painter.rect_stroke(pad_r, 2.0, Stroke::new(1.0, if p.engaged { accent } else { BORDER_LOW }), StrokeKind::Inside);
            painter.hline(pad_r.x_range(), pad_r.center().y, Stroke::new(1.0, STROKE_SUB_LIGHT));
            painter.vline(pad_r.center().x, pad_r.y_range(), Stroke::new(1.0, STROKE_SUB_LIGHT));

            if pad_resp.dragged() || pad_resp.clicked() {
                if let Some(pos) = pad_resp.interact_pointer_pos() {
                    p.x = ((pos.x - pad_r.left()) / pad_r.width()).clamp(0.0, 1.0);
                    p.y = (1.0 - (pos.y - pad_r.top()) / pad_r.height()).clamp(0.0, 1.0);
                    p.engaged = true;
                    changed = true;
                }
            }

            let dot_pos = Pos2::new(
                pad_r.left() + p.x.clamp(0.0, 1.0) * pad_r.width(),
                pad_r.bottom() - p.y.clamp(0.0, 1.0) * pad_r.height(),
            );
            painter.line_segment([Pos2::new(dot_pos.x, pad_r.top()), Pos2::new(dot_pos.x, pad_r.bottom())], Stroke::new(1.0, with_alpha(accent, 90)));
            painter.line_segment([Pos2::new(pad_r.left(), dot_pos.y), Pos2::new(pad_r.right(), dot_pos.y)], Stroke::new(1.0, with_alpha(accent, 90)));
            painter.circle_filled(dot_pos, 5.5, if p.engaged { accent } else { CONTENT_HIGH });

            // Mode selector pills + Engage button on right (`x = 186..298`)
            for (mi, (mode, lbl)) in [
                (PerformFxMode::Filter, "Filter"),
                (PerformFxMode::Flanger, "Flanger"),
                (PerformFxMode::BurstEcho, "Burst Echo"),
                (PerformFxMode::Stutter, "Stutter"),
            ]
            .into_iter()
            .enumerate()
            {
                let mr = Rect::from_min_size(Pos2::new(origin.x + 186.0, origin.y + 42.0 + mi as f32 * 24.0), Vec2::new(112.0, 20.0));
                let m_resp = ui.interact(mr, ui.make_persistent_id((id_salt, "pfx_mode", mi)), Sense::click());
                let active_m = p.mode == mode;
                painter.rect_filled(mr, 2.0, if active_m { SURFACE_02 } else if m_resp.hovered() { SURFACE_01 } else { SURFACE_00 });
                painter.rect_stroke(mr, 2.0, Stroke::new(1.0, if active_m { accent } else { BORDER_SUB }), StrokeKind::Inside);
                painter.text(mr.center(), egui::Align2::CENTER_CENTER, lbl, FontId::proportional(10.0), if active_m { CONTENT_HIGH } else { CONTENT_MED });
                if m_resp.clicked() {
                    p.mode = mode;
                    changed = true;
                }
            }

            let eng_r = Rect::from_min_size(Pos2::new(origin.x + 186.0, origin.y + 148.0), Vec2::new(112.0, 32.0));
            let eng_resp = ui.interact(eng_r, ui.make_persistent_id((id_salt, "pfx_eng")), Sense::click());
            painter.rect_filled(eng_r, 2.0, if p.engaged { accent } else if eng_resp.hovered() { SURFACE_02 } else { SURFACE_01 });
            painter.text(
                eng_r.center(),
                egui::Align2::CENTER_CENTER,
                if p.engaged { "ENGAGED" } else { "ENGAGE" },
                FontId::proportional(10.5),
                if p.engaged { CONTENT_DARK } else { CONTENT_HIGH },
            );
            if eng_resp.clicked() {
                p.engaged = !p.engaged;
                changed = true;
            }
        }
        other_plugin => {
            changed |= render_adaptive_plugin_controls(ui, &painter, id_salt, origin, width, other_plugin, accent);
        }
    }

    (changed, action)
}

fn render_adaptive_plugin_controls(
    ui: &mut egui::Ui,
    painter: &egui::Painter,
    id_salt: impl std::hash::Hash + Copy + std::fmt::Debug,
    origin: Pos2,
    card_w: f32,
    plugin: &mut SlotPlugin,
    accent: Color32,
) -> bool {
    let count = plugin.param_count();
    let mut changed = false;

    if count <= 3 {
        // 1-row centered 3x BigKnob layout (`236px` width, `Y = 73`)
        let box_w = 66.0;
        let xs = [16.0, 85.0, 154.0];
        for idx in 0..count {
            if let Some(desc) = plugin.param_at(idx) {
                let mut val = desc.value_norm;
                if maschine_knob_at(
                    ui,
                    (id_salt, "p", idx),
                    Pos2::new(origin.x + xs[idx], origin.y + 73.0),
                    box_w,
                    KnobSize::Big,
                    &mut val,
                    desc.default_norm,
                    desc.name,
                    &desc.value_text,
                    desc.bipolar,
                    accent,
                )
                .1
                {
                    plugin.set_param_norm(idx, val);
                    changed = true;
                }
            }
        }
        return changed;
    }

    // 2-row Maschine layout (`316px` for 4..6 params, `396px` for 7..10 params)
    let (top_count, top_xs, top_box_w, bot_xs, bot_box_w) = if card_w <= FX_MODULE_W_316 + 1.0 {
        let tc = 3usize;
        let bx = match count - tc {
            1 => vec![121.0],
            2 => vec![76.0, 166.0],
            _ => vec![31.0, 121.0, 211.0],
        };
        (tc, vec![31.0, 121.0, 211.0], 74.0, bx, 74.0)
    } else {
        // 396px card: up to 5 columns per row
        let tc = if count <= 8 { 4 } else { 5 };
        let tx = if tc == 4 {
            vec![24.0, 112.0, 200.0, 288.0]
        } else {
            vec![18.0, 90.0, 162.0, 234.0, 306.0]
        };
        let tbw = if tc == 4 { 84.0 } else { 72.0 };
        let rem = count - tc;
        let bx = match rem {
            1 => vec![161.0],
            2 => vec![112.0, 210.0],
            3 => vec![66.0, 161.0, 256.0],
            4 => vec![24.0, 112.0, 200.0, 288.0],
            _ => vec![18.0, 90.0, 162.0, 234.0, 306.0],
        };
        let bbw = if rem >= 5 { 72.0 } else { 74.0 };
        (tc, tx, tbw, bx, bbw)
    };

    for idx in 0..count {
        let Some(desc) = plugin.param_at(idx) else {
            continue;
        };
        let (x, y, bw, size) = if idx < top_count {
            (top_xs[idx], 49.0, top_box_w, KnobSize::Big)
        } else {
            (bot_xs[idx - top_count], 132.0, bot_box_w, KnobSize::Small)
        };

        if desc.is_toggle {
            let toggle_r = Rect::from_min_size(Pos2::new(origin.x + x, origin.y + y), Vec2::new(bw, 52.0));
            let resp = ui
                .interact(toggle_r, ui.make_persistent_id((id_salt, "tgl", idx)), Sense::click())
                .on_hover_text(format!("{}: {}", desc.name, desc.value_text));
            let active = desc.value_norm >= 0.5;
            if resp.clicked() {
                plugin.set_param_norm(idx, if active { 0.0 } else { 1.0 });
                changed = true;
            }
            paint_icon(
                painter,
                Pos2::new(toggle_r.center().x, toggle_r.top() + 17.0),
                14.0,
                IconKind::InvertCircle,
                if active { accent } else { CONTENT_SUB },
            );
            painter.text(
                Pos2::new(toggle_r.center().x, toggle_r.top() + 38.0),
                egui::Align2::CENTER_TOP,
                desc.name,
                FontId::proportional(10.5),
                if resp.hovered() { CONTENT_HIGH } else { CONTENT_MED },
            );
        } else {
            let mut val = desc.value_norm;
            if maschine_knob_at(
                ui,
                (id_salt, "p", idx),
                Pos2::new(origin.x + x, origin.y + y),
                bw,
                size,
                &mut val,
                desc.default_norm,
                desc.name,
                &desc.value_text,
                desc.bipolar,
                accent,
            )
            .1
            {
                plugin.set_param_norm(idx, val);
                changed = true;
            }
        }
    }

    changed
}

fn apply_studio_color_preset(plugin: &mut SlotPlugin) {
    match plugin {
        SlotPlugin::FreqShifter(p) => {
            p.coarse = 0.54;
            p.feedback = 0.42;
            p.mix = 0.45;
        }
        SlotPlugin::Reflex(p) => {
            p.color = 0.65;
            p.smooth = 0.85;
            p.size = 0.38;
            p.mix = 0.35;
        }
        SlotPlugin::Eq(p) => {
            p.low_gain_db = 2.5;
            p.high_gain_db = 1.8;
        }
        SlotPlugin::Compressor(p) => {
            p.threshold_db = -22.0;
            p.amount = 0.65;
            p.output_db = 2.0;
        }
        SlotPlugin::Saturator(p) => {
            p.drive = 0.55;
            p.contour = 0.25;
            p.mix = 0.85;
        }
        SlotPlugin::BeatDelay(p) => {
            p.feedback = 0.52;
            p.cutoff_hz = 3_600.0;
            p.mix = 0.35;
        }
        _ => {}
    }
}

fn ellipsize_slot_name(name: &str) -> String {
    if name.chars().count() <= 11 {
        name.to_string()
    } else {
        let prefix: String = name.chars().take(4).collect();
        let suffix: String = name.chars().rev().take(5).collect::<String>().chars().rev().collect();
        format!("{prefix}..{suffix}")
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct MixerStripLayout {
    strip_count: usize,
    total_w: f32,
    overflow: bool,
    strip_h: f32,
}

fn compute_mixer_strip_layout(strips_area: Rect, strip_count: usize) -> MixerStripLayout {
    let total_w = strip_count as f32 * MIXER_STRIP_W;
    let overflow = total_w > strips_area.width() + 0.5;
    let strip_h = if overflow {
        (strips_area.height() - 8.0).max(160.0)
    } else {
        strips_area.height()
    };
    MixerStripLayout {
        strip_count,
        total_w,
        overflow,
        strip_h,
    }
}

fn truncate_text(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        let head: String = s.chars().take(max_chars.saturating_sub(1)).collect();
        format!("{head}…")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixer_and_all_fx_synth_cards_render_headless_without_panic() {
        let ctx = egui::Context::default();
        let mut project = ForageProject::default();
        // Populate Sound 5 with all remaining generator & FX plugins so every card path is exercised
        let mut all_slots = vec![
            InsertSlot::new(SlotPlugin::default_for_key("sampler").unwrap()),
            InsertSlot::new(SlotPlugin::default_for_key("polysynth").unwrap()),
            InsertSlot::new(SlotPlugin::default_for_key("drumsynthkick").unwrap()),
            InsertSlot::new(SlotPlugin::default_for_key("basssynth").unwrap()),
            InsertSlot::new(SlotPlugin::default_for_key("audiomodule").unwrap()),
        ];
        for entry in SlotPlugin::catalog_fx() {
            all_slots.push(InsertSlot::new(SlotPlugin::default_for_key(entry.key).unwrap()));
        }
        project.active_sound_mut().slots = all_slots;
        project.data.floating_plugin_slot = Some((SlotScope::Sound, 0));

        let mut mixer_ui = MixerUiState::default();
        let telemetry = ForageTelemetry::default();

        for size in [Vec2::new(1913.0, 1019.0), Vec2::new(1500.0, 930.0), Vec2::new(1129.0, 631.0)] {
            let mut raw = egui::RawInput::default();
            raw.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, size));
            let mut out = ctx.run_ui(raw, |ui| {
                let r = ui.max_rect();
                render_mixer_and_fx_view(ui, &mut project, &mut mixer_ui, &telemetry, r);
            });
            out.textures_delta.clear();
        }
    }

    #[test]
    fn mixer_strip_layout_reserves_scrollbar_height_only_on_horizontal_overflow() {
        // 1500x930 with browser open (324px) -> strips_area width ~1050 < 16 * 72 (1152)
        let narrow_area = Rect::from_min_size(Pos2::ZERO, Vec2::new(1050.0, 400.0));
        let narrow = compute_mixer_strip_layout(narrow_area, SOUNDS_PER_GROUP);
        assert!(narrow.overflow);
        assert_eq!(narrow.total_w, 16.0 * MIXER_STRIP_W);
        assert_eq!(narrow.strip_h, 392.0);

        // 1913x1019 with browser open -> strips_area width ~1465 > 1152 (no overflow)
        let wide_area = Rect::from_min_size(Pos2::ZERO, Vec2::new(1465.0, 440.0));
        let wide = compute_mixer_strip_layout(wide_area, SOUNDS_PER_GROUP);
        assert!(!wide.overflow);
        assert_eq!(wide.strip_h, 440.0);

        // Groups bank with 2 groups fits cleanly even in narrow windows
        let groups_narrow = compute_mixer_strip_layout(narrow_area, 2);
        assert!(!groups_narrow.overflow);
        assert_eq!(groups_narrow.strip_h, 400.0);
    }
}
