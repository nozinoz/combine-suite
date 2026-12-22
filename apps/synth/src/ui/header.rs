//! Top Menu Bar (`SHL-009`) and Maschine 3 (`3.4.1`) Transport/Header Bar (`SHL-006..SHL-008`).

use crate::ui::widgets::{
    draw_etched_vsep, draw_stereo_meter_h, paint_combine_badge, paint_forage_logo, paint_icon,
    IconKind,
};
use combine_synth::model::{ForageProject, GroupLeftMode, PatternEditorMode, QuantizeGrid, SongViewMode};
use combine_synth::theme::*;
use eframe::egui::{self, Color32, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};

const HEADER_BAR_H: f32 = 35.0;
const MENU_ITEM_COLOR: Color32 = Color32::from_rgb(0xC8, 0xC8, 0xC8);
const RECESSED_BG: Color32 = Color32::from_rgb(0x14, 0x14, 0x14);
const MUTED_GREY: Color32 = Color32::from_rgb(0x60, 0x60, 0x60);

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

/// Optional UI request flags raised by expanded Maschine 3 menu commands
/// when `mod.rs` has not yet added dedicated `HeaderAction` variants.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HeaderMenuFlags {
    pub preferences_requested: bool,
    pub export_dialog_requested: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DeferredProjectOp {
    Quantize(u8),
    Humanize,
    DoublePattern,
    ClearPattern,
    DuplicateNextSound,
    ToggleSongView,
    ToggleParamExpand,
    ToggleSamplingEditor,
    ToggleBankDrawer,
    TogglePadMatrix,
    SetQuantize(QuantizeGrid),
}

#[derive(Clone, Debug, Default)]
struct HeaderMenuRuntimeState {
    pending_ops: Vec<DeferredProjectOp>,
    flags: HeaderMenuFlags,
    preferences_open: bool,
    export_dialog_open: bool,
    about_open: bool,
    scale_lock: bool,
    chord_mode: bool,
    note_repeat_enabled: bool,
    scale_root: usize,
}

const SCALE_ROOTS: [&str; 12] = [
    "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
];

fn runtime_state_id() -> egui::Id {
    egui::Id::NULL.with("forage_header_menu_runtime_state")
}

fn with_runtime_state<R>(ctx: &egui::Context, f: impl FnOnce(&mut HeaderMenuRuntimeState) -> R) -> R {
    ctx.data_mut(|d| {
        let state = d.get_temp_mut_or_default::<HeaderMenuRuntimeState>(runtime_state_id());
        f(state)
    })
}

/// Reads and clears any pending `preferences_requested` / `export_dialog_requested` flags.
pub fn take_header_menu_flags(ctx: &egui::Context) -> HeaderMenuFlags {
    with_runtime_state(ctx, |st| std::mem::take(&mut st.flags))
}

fn queue_project_op(ctx: &egui::Context, op: DeferredProjectOp) {
    with_runtime_state(ctx, |st| st.pending_ops.push(op));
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

    let ctx = ui.ctx().clone();
    let (scale_lock, chord_mode, note_repeat_enabled, scale_root) = with_runtime_state(&ctx, |st| {
        (
            st.scale_lock,
            st.chord_mode,
            st.note_repeat_enabled,
            st.scale_root,
        )
    });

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
            egui::RichText::new("File").size(11.5).color(MENU_ITEM_COLOR),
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
                if ui.button("Export Audio Settings...").clicked() {
                    with_runtime_state(&ctx, |st| {
                        st.flags.export_dialog_requested = true;
                        st.export_dialog_open = true;
                    });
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
                if ui.button("Preferences...").clicked() {
                    with_runtime_state(&ctx, |st| {
                        st.flags.preferences_requested = true;
                        st.preferences_open = true;
                    });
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
            egui::RichText::new("Edit").size(11.5).color(MENU_ITEM_COLOR),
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
                ui.separator();
                if ui.button("Quantize 100%").clicked() {
                    queue_project_op(&ctx, DeferredProjectOp::Quantize(100));
                    ui.close();
                }
                if ui.button("Quantize 50%").clicked() {
                    queue_project_op(&ctx, DeferredProjectOp::Quantize(50));
                    ui.close();
                }
                if ui.button("Humanize").clicked() {
                    queue_project_op(&ctx, DeferredProjectOp::Humanize);
                    ui.close();
                }
                ui.separator();
                if ui.button("Double Pattern").clicked() {
                    queue_project_op(&ctx, DeferredProjectOp::DoublePattern);
                    ui.close();
                }
                if ui.button("Clear Pattern").clicked() {
                    queue_project_op(&ctx, DeferredProjectOp::ClearPattern);
                    ui.close();
                }
                if ui.button("Duplicate Sound").clicked() {
                    queue_project_op(&ctx, DeferredProjectOp::DuplicateNextSound);
                    ui.close();
                }
            },
        );

        ui.menu_button(
            egui::RichText::new("View").size(11.5).color(MENU_ITEM_COLOR),
            |ui| {
                if ui
                    .selectable_label(main_view == MainView::Workspace, "Workspace (M)")
                    .clicked()
                {
                    if main_view != MainView::Workspace {
                        action = HeaderAction::ToggleMixer;
                    }
                    ui.close();
                }
                if ui
                    .selectable_label(main_view == MainView::Mixer, "Mixer (M)")
                    .clicked()
                {
                    if main_view != MainView::Mixer {
                        action = HeaderAction::ToggleMixer;
                    }
                    ui.close();
                }
                ui.separator();
                if ui.selectable_label(browser_open, "Show Browser (B)").clicked() {
                    action = HeaderAction::ToggleBrowser;
                    ui.close();
                }
                let ideas_label = if project.data.song_view_mode == SongViewMode::Ideas {
                    "Show Ideas View (Active)"
                } else {
                    "Show Ideas / Arranger"
                };
                if ui
                    .selectable_label(
                        project.data.song_view_mode == SongViewMode::Arranger,
                        ideas_label,
                    )
                    .clicked()
                {
                    queue_project_op(&ctx, DeferredProjectOp::ToggleSongView);
                    ui.close();
                }
                if ui
                    .selectable_label(project.data.param_area_expanded, "Expand Parameter Area")
                    .clicked()
                {
                    queue_project_op(&ctx, DeferredProjectOp::ToggleParamExpand);
                    ui.close();
                }
                if ui
                    .selectable_label(
                        project.data.pattern_editor_mode == PatternEditorMode::Sampling,
                        "Sampling Editor",
                    )
                    .clicked()
                {
                    queue_project_op(&ctx, DeferredProjectOp::ToggleSamplingEditor);
                    ui.close();
                }
                if ui
                    .selectable_label(project.data.bank_drawer_open, "Show Bank Drawer")
                    .clicked()
                {
                    queue_project_op(&ctx, DeferredProjectOp::ToggleBankDrawer);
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
            egui::RichText::new("Controller").size(11.5).color(MENU_ITEM_COLOR),
            |ui| {
                if ui
                    .selectable_label(
                        project.data.group_left_mode == GroupLeftMode::PadMatrix,
                        "Toggle Pad Matrix",
                    )
                    .clicked()
                {
                    queue_project_op(&ctx, DeferredProjectOp::TogglePadMatrix);
                    ui.close();
                }
                ui.menu_button("Scale / Chord / Note Repeat", |ui| {
                    if ui.selectable_label(scale_lock, "Scale Lock").clicked() {
                        with_runtime_state(&ctx, |st| st.scale_lock = !st.scale_lock);
                    }
                    if ui.selectable_label(chord_mode, "Chord Mode").clicked() {
                        with_runtime_state(&ctx, |st| st.chord_mode = !st.chord_mode);
                    }
                    if ui
                        .selectable_label(note_repeat_enabled, "Note Repeat")
                        .clicked()
                    {
                        with_runtime_state(&ctx, |st| {
                            st.note_repeat_enabled = !st.note_repeat_enabled;
                        });
                    }
                    ui.separator();
                    ui.label(
                        egui::RichText::new(format!("Root: {}", SCALE_ROOTS[scale_root % 12]))
                            .size(11.0)
                            .color(CONTENT_MED),
                    );
                    if ui.button("Cycle Root Note").clicked() {
                        with_runtime_state(&ctx, |st| st.scale_root = (st.scale_root + 1) % 12);
                    }
                    ui.separator();
                    for grid in QuantizeGrid::ALL {
                        if ui
                            .selectable_label(
                                project.data.quantize == grid,
                                format!("Sync / Repeat: {}", grid.label()),
                            )
                            .clicked()
                        {
                            queue_project_op(&ctx, DeferredProjectOp::SetQuantize(grid));
                            ui.close();
                        }
                    }
                });
                ui.separator();
                if ui
                    .selectable_label(project.data.link_enabled, "Toggle Link Sync")
                    .clicked()
                {
                    action = HeaderAction::ToggleLink;
                    ui.close();
                }
                if ui
                    .selectable_label(project.data.midi_keyboard_enabled, "Computer MIDI Keyboard")
                    .clicked()
                {
                    action = HeaderAction::ToggleMidiKeyboard;
                    ui.close();
                }
                ui.separator();
                if ui.button("Audio & MIDI Settings...").clicked() {
                    action = HeaderAction::OpenAudioSettings;
                    ui.close();
                }
                if ui.button("Preferences...").clicked() {
                    with_runtime_state(&ctx, |st| {
                        st.flags.preferences_requested = true;
                        st.preferences_open = true;
                    });
                    ui.close();
                }
            },
        );

        ui.menu_button(
            egui::RichText::new("Help").size(11.5).color(MENU_ITEM_COLOR),
            |ui| {
                if ui.button("About Combine:Forage...").clicked() {
                    with_runtime_state(&ctx, |st| st.about_open = true);
                    ui.close();
                }
                ui.separator();
                ui.label(
                    egui::RichText::new(format!("Combine:Forage v{}", env!("CARGO_PKG_VERSION")))
                        .size(11.0)
                        .color(CONTENT_MED),
                );
                ui.label(
                    egui::RichText::new("Clean-room Rust Workstation")
                        .size(10.5)
                        .color(CONTENT_LOW),
                );
            },
        );

        if let Some(note) = status_note {
            ui.add_space(12.0);
            ui.label(egui::RichText::new(note).size(10.5).color(SEMANTIC_GREEN));
        }
    });

    action
}

fn apply_deferred_menu_ops(ctx: &egui::Context, project: &mut ForageProject) {
    let ops = with_runtime_state(ctx, |st| std::mem::take(&mut st.pending_ops));
    for op in ops {
        match op {
            DeferredProjectOp::Quantize(pct) => project.quantize_pattern(pct as f32),
            DeferredProjectOp::Humanize => project.humanize_pattern(),
            DeferredProjectOp::DoublePattern => project.double_pattern(),
            DeferredProjectOp::ClearPattern => project.clear_pattern(),
            DeferredProjectOp::DuplicateNextSound => {
                let src = project.data.active_sound_idx.min(15);
                let dst = (src + 1) % 16;
                project.duplicate_sound(src, dst);
            }
            DeferredProjectOp::ToggleSongView => {
                project.data.song_view_mode = match project.data.song_view_mode {
                    SongViewMode::Ideas => SongViewMode::Arranger,
                    SongViewMode::Arranger => SongViewMode::Ideas,
                };
            }
            DeferredProjectOp::ToggleParamExpand => {
                project.data.param_area_expanded = !project.data.param_area_expanded;
            }
            DeferredProjectOp::ToggleSamplingEditor => {
                project.data.pattern_editor_mode = match project.data.pattern_editor_mode {
                    PatternEditorMode::Sampling => PatternEditorMode::KeyboardRoll,
                    _ => PatternEditorMode::Sampling,
                };
            }
            DeferredProjectOp::ToggleBankDrawer => {
                project.data.bank_drawer_open = !project.data.bank_drawer_open;
            }
            DeferredProjectOp::TogglePadMatrix => {
                project.data.group_left_mode = match project.data.group_left_mode {
                    GroupLeftMode::PadList => GroupLeftMode::PadMatrix,
                    GroupLeftMode::PadMatrix => GroupLeftMode::PadList,
                };
            }
            DeferredProjectOp::SetQuantize(grid) => {
                project.data.quantize = grid;
            }
        }
    }
}

fn render_header_modals(ctx: &egui::Context, project: &mut ForageProject, out_action: &mut HeaderAction) {
    let (mut prefs_open, mut export_open, mut about_open) = with_runtime_state(ctx, |st| {
        (st.preferences_open, st.export_dialog_open, st.about_open)
    });

    if prefs_open {
        egui::Window::new("Preferences")
            .open(&mut prefs_open)
            .collapsible(false)
            .resizable(false)
            .fixed_size([360.0, 250.0])
            .show(ctx, |ui| {
                ui.label(egui::RichText::new("Audio & Metronome").strong());
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label("Driver:");
                    ui.label(egui::RichText::new(&project.data.preferences.audio_driver).color(CONTENT_HIGH));
                });
                ui.horizontal(|ui| {
                    ui.label("Count-in Bars:");
                    for bars in [0u8, 1, 2, 4] {
                        if ui
                            .selectable_label(
                                project.data.preferences.metronome_count_in_bars == bars,
                                format!("{bars}"),
                            )
                            .clicked()
                        {
                            project.data.preferences.metronome_count_in_bars = bars;
                        }
                    }
                });
                ui.add(
                    egui::Slider::new(&mut project.data.preferences.metronome_volume, 0.0..=1.0)
                        .text("Metronome Level"),
                );
                ui.add(
                    egui::Slider::new(&mut project.data.preferences.default_pattern_bars, 1.0..=8.0)
                        .step_by(1.0)
                        .text("Default Pattern Bars"),
                );
                ui.checkbox(
                    &mut project.data.preferences.link_auto_sync,
                    "Auto-Sync Link on Startup",
                );
                ui.checkbox(
                    &mut project.data.preferences.library_auto_scan,
                    "Auto-Scan Sample Library",
                );
                ui.add_space(8.0);
                if ui.button("Open Audio & MIDI Devices...").clicked() {
                    *out_action = HeaderAction::OpenAudioSettings;
                }
            });
    }

    if export_open {
        egui::Window::new("Export Audio Settings")
            .open(&mut export_open)
            .collapsible(false)
            .resizable(false)
            .fixed_size([320.0, 210.0])
            .show(ctx, |ui| {
                ui.checkbox(&mut project.data.export_config.normalize, "Normalize");
                ui.checkbox(
                    &mut project.data.export_config.loop_optimize,
                    "Loop Optimize",
                );
                ui.add(
                    egui::Slider::new(&mut project.data.export_config.tail_bars, 0..=4)
                        .text("Tail Bars"),
                );
                ui.horizontal(|ui| {
                    ui.label("Bit Depth:");
                    for bd in [16u16, 24, 32] {
                        if ui
                            .selectable_label(
                                project.data.export_config.bit_depth == bd,
                                format!("{bd}-bit"),
                            )
                            .clicked()
                        {
                            project.data.export_config.bit_depth = bd;
                        }
                    }
                });
                ui.add_space(8.0);
                if ui.button("Export WAV Mixdown...").clicked() {
                    *out_action = HeaderAction::ExportWavMixdown;
                }
            });
    }

    if about_open {
        egui::Window::new("About Combine:Forage")
            .open(&mut about_open)
            .collapsible(false)
            .resizable(false)
            .fixed_size([310.0, 150.0])
            .show(ctx, |ui| {
                ui.heading("Combine:Forage");
                ui.label(format!("Version {}", env!("CARGO_PKG_VERSION")));
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new("Clean-room Rust groovebox & FX workstation")
                        .color(CONTENT_MED),
                );
                ui.label(
                    egui::RichText::new("AudioLink + Crate Read-Only Integration")
                        .color(CONTENT_LOW),
                );
            });
    }

    with_runtime_state(ctx, |st| {
        st.preferences_open = prefs_open;
        st.export_dialog_open = export_open;
        st.about_open = about_open;
    });
}

fn draw_header_gradient(painter: &egui::Painter, rect: Rect) {
    const BANDS: usize = 6;
    let band_h = rect.height() / BANDS as f32;
    for i in 0..BANDS {
        let t = i as f32 / (BANDS - 1) as f32;
        let r = lerp_u8(HEADER_GRAD_TOP.r(), HEADER_GRAD_BOT.r(), t);
        let g = lerp_u8(HEADER_GRAD_TOP.g(), HEADER_GRAD_BOT.g(), t);
        let b = lerp_u8(HEADER_GRAD_TOP.b(), HEADER_GRAD_BOT.b(), t);
        let y0 = rect.top() + i as f32 * band_h;
        let y1 = if i + 1 == BANDS { rect.bottom() } else { y0 + band_h + 0.5 };
        painter.rect_filled(
            Rect::from_min_max(Pos2::new(rect.left(), y0), Pos2::new(rect.right(), y1)),
            0.0,
            Color32::from_rgb(r, g, b),
        );
    }
}

#[inline]
fn lerp_u8(a: u8, b: u8, t: f32) -> u8 {
    ((a as f32) + (b as f32 - a as f32) * t).round().clamp(0.0, 255.0) as u8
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
    let ctx = ui.ctx().clone();
    apply_deferred_menu_ops(&ctx, project);

    let mut action = HeaderAction::None;
    let avail_w = ui.available_width();
    let bar_rect = Rect::from_min_size(ui.cursor().min, Vec2::new(avail_w, HEADER_BAR_H));
    ui.allocate_rect(bar_rect, Sense::hover());

    let painter = ui.painter_at(bar_rect);
    draw_header_gradient(&painter, bar_rect);
    painter.hline(bar_rect.x_range(), bar_rect.bottom(), Stroke::new(1.0, BLACK));

    // ---------------- Left Cluster (SHL-006) ----------------
    let collapsed = avail_w < LOGO_COLLAPSE_THRESHOLD;
    let logo_w = if collapsed { 36.0 } else { 98.0 };
    let logo_rect = Rect::from_min_size(
        Pos2::new(bar_rect.left() + 8.0, bar_rect.top() + 3.0),
        Vec2::new(logo_w, HEADER_BAR_H - 6.0),
    );
    paint_forage_logo(&painter, logo_rect, collapsed);

    let mut lx = logo_rect.right() + 6.0;
    draw_etched_vsep(&painter, lx, (bar_rect.top() + 6.0)..=(bar_rect.bottom() - 6.0));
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
        } else if resp.hovered() {
            ui.painter().rect_filled(r.shrink(2.0), 2.0, STATE_HOVERED);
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
        if ui.button("Save Project As...").clicked() {
            action = HeaderAction::SaveProjectAs;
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
        if ui.button("Preferences...").clicked() {
            with_runtime_state(&ctx, |st| {
                st.flags.preferences_requested = true;
                st.preferences_open = true;
            });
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
    lx += 27.0;
    if icon_btn(ui, "hdr_browser", lx, IconKind::BrowserBooks, browser_open).clicked() {
        action = HeaderAction::ToggleBrowser;
    }
    lx += 27.0;
    if icon_btn(ui, "hdr_mixer", lx, IconKind::MixerSliders, main_view == MainView::Mixer).clicked() {
        action = HeaderAction::ToggleMixer;
    }
    lx += 28.0;
    draw_etched_vsep(&painter, lx, (bar_rect.top() + 6.0)..=(bar_rect.bottom() - 6.0));
    lx += 6.0;

    // ---------------- Right Cluster (SHL-008) ----------------
    let badge_w = 34.0;
    let badge_rect = Rect::from_min_size(
        Pos2::new(bar_rect.right() - badge_w - 6.0, bar_rect.top() + 3.0),
        Vec2::new(badge_w, HEADER_BAR_H - 6.0),
    );
    paint_combine_badge(&painter, badge_rect);

    let pwr_rect = Rect::from_center_size(
        Pos2::new(badge_rect.left() - 18.0, bar_rect.center().y),
        Vec2::splat(24.0),
    );
    let pwr_resp = ui
        .interact(pwr_rect, ui.make_persistent_id("hdr_audio_pwr"), Sense::click())
        .on_hover_text(if audio_running { "Audio Engine Active (Click to Bypass)" } else { "Audio Engine Bypassed" });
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

    // 96px Master Level & CPU recessed capsule
    let meter_box_w = 96.0;
    let meter_box = Rect::from_center_size(
        Pos2::new(pwr_rect.left() - 10.0 - meter_box_w * 0.5, bar_rect.center().y),
        Vec2::new(meter_box_w, 24.0),
    );
    painter.rect_filled(meter_box, 2.0, RECESSED_BG);
    painter.rect_stroke(meter_box, 2.0, Stroke::new(1.0, BORDER_LOW), StrokeKind::Inside);

    // Master stereo horizontal meter (74px thin L/R bars) + crisp 1px white grip needle
    let mtr_rect = Rect::from_min_size(
        Pos2::new(meter_box.left() + 4.0, meter_box.center().y - 4.5),
        Vec2::new(74.0, 9.0),
    );
    draw_stereo_meter_h(&painter, mtr_rect, master_peaks.0, master_peaks.1);

    let vol_resp = ui
        .interact(mtr_rect.expand(3.0), ui.make_persistent_id("hdr_master_vol"), Sense::click_and_drag())
        .on_hover_text(format!("Master Volume: {:.1} dB (Double-click to reset)", project.data.master_volume_db));
    if vol_resp.dragged() {
        let norm = ((ui.input(|i| i.pointer.hover_pos()).map(|p| p.x).unwrap_or(mtr_rect.right())
            - mtr_rect.left())
            / mtr_rect.width())
        .clamp(0.0, 1.0);
        project.data.master_volume_db = norm * 66.0 - 60.0;
    }
    if vol_resp.double_clicked() {
        project.data.master_volume_db = 0.0;
    }
    let vol_norm = ((project.data.master_volume_db + 60.0) / 66.0).clamp(0.0, 1.0);
    let thumb_x = (mtr_rect.left() + vol_norm * mtr_rect.width()).round();
    let needle_top = mtr_rect.top() - 2.5;
    let needle_bot = mtr_rect.bottom() + 2.5;
    painter.vline(thumb_x - 1.0, needle_top..=needle_bot, Stroke::new(1.0, Color32::from_rgba_unmultiplied(0, 0, 0, 180)));
    painter.vline(thumb_x + 1.0, needle_top..=needle_bot, Stroke::new(1.0, Color32::from_rgba_unmultiplied(0, 0, 0, 180)));
    painter.vline(thumb_x, needle_top..=needle_bot, Stroke::new(1.5, Color32::WHITE));

    // Stacked 11x11px CPU meter bars + "CPU" label
    let cpu_rect = Rect::from_min_size(
        Pos2::new(mtr_rect.right() + 3.0, meter_box.top() + 3.0),
        Vec2::new(11.0, 11.0),
    );
    painter.rect_filled(cpu_rect, 1.0, SURFACE_DEEP);
    let cpu_norm = (cpu_pct / 100.0).clamp(0.0, 1.0);
    let segs = 4usize;
    let lit = ((cpu_norm * segs as f32).ceil() as usize).max(usize::from(cpu_pct > 0.5));
    let seg_h = 1.6;
    let seg_gap = 1.0;
    for s in 0..segs {
        let sy = cpu_rect.bottom() - 1.0 - (s as f32 + 1.0) * seg_h - s as f32 * seg_gap;
        let seg_r = Rect::from_min_size(
            Pos2::new(cpu_rect.left() + 1.5, sy),
            Vec2::new(cpu_rect.width() - 3.0, seg_h),
        );
        let seg_col = if s < lit {
            if s == 3 && cpu_pct > 75.0 {
                SEMANTIC_RED
            } else if s >= 2 && cpu_pct > 55.0 {
                SEMANTIC_ORANGE
            } else {
                CONTENT_MED
            }
        } else {
            SURFACE_01
        };
        painter.rect_filled(seg_r, 0.0, seg_col);
    }
    painter.text(
        Pos2::new(cpu_rect.center().x, meter_box.bottom() - 1.5),
        egui::Align2::CENTER_BOTTOM,
        "CPU",
        FontId::proportional(7.5),
        CONTENT_SUB,
    );

    // ---------------- Center Transport & Display (SHL-007) ----------------
    let disp_w = 505.0f32.min((meter_box.left() - lx - 122.0).max(330.0));
    let trans_w = 104.0;
    let group_total_w = trans_w + 10.0 + disp_w;
    let center_x = bar_rect.center().x.max(lx + group_total_w * 0.5);
    let trans_left = (center_x - group_total_w * 0.5).min(meter_box.left() - 10.0 - group_total_w);

    // Exactly 4 Maschine 3 Transport icons: Rewind/Restart, Play, Record, Loop
    let t_btns = [
        ("hdr_rw", IconKind::Rewind, false, HeaderAction::Rewind),
        ("hdr_play", IconKind::Play, playing, HeaderAction::TogglePlay),
        ("hdr_rec", IconKind::Record, recording, HeaderAction::ToggleRecord),
        ("hdr_loop", IconKind::Loop, project.data.loop_enabled, HeaderAction::ToggleLoop),
    ];
    for (i, (id, kind, active, act)) in t_btns.into_iter().enumerate() {
        let r = Rect::from_center_size(
            Pos2::new(trans_left + 13.0 + i as f32 * 26.0, bar_rect.center().y),
            Vec2::splat(22.0),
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

    // Recessed #141414 center display pill with BORDER_LOW
    let disp_rect = Rect::from_center_size(
        Pos2::new(trans_left + trans_w + 10.0 + disp_w * 0.5, bar_rect.center().y),
        Vec2::new(disp_w, 24.0),
    );
    painter.rect_filled(disp_rect, 2.0, RECESSED_BG);
    painter.rect_stroke(disp_rect, 2.0, Stroke::new(1.0, BORDER_LOW), StrokeKind::Inside);

    let mut dx = disp_rect.left() + 4.0;
    let cy = disp_rect.center().y;

    // LINK button (SURFACE_02 + CONTENT_HIGH when active, SURFACE_00 when off)
    let link_r = Rect::from_center_size(Pos2::new(dx + 18.0, cy), Vec2::new(34.0, 18.0));
    let link_resp = ui
        .interact(link_r, ui.make_persistent_id("hdr_link"), Sense::click())
        .on_hover_text(link_tooltip);
    painter.rect_filled(
        link_r,
        2.0,
        if project.data.link_enabled { SURFACE_02 } else { SURFACE_00 },
    );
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
    dx += 40.0;
    painter.vline(dx, (disp_rect.top() + 3.0)..=(disp_rect.bottom() - 3.0), Stroke::new(1.0, BORDER_LOW));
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
    let bpm_r = Rect::from_min_size(Pos2::new(dx, disp_rect.top() + 1.0), Vec2::new(72.0, 22.0));
    let bpm_resp = ui.interact(bpm_r, ui.make_persistent_id("hdr_bpm"), Sense::click_and_drag());
    if bpm_resp.dragged() {
        let dy = bpm_resp.drag_delta().y;
        if dy.abs() > 0.0 {
            project.data.bpm = (project.data.bpm - dy * 0.25).clamp(40.0, 260.0);
        }
    }
    if bpm_resp.double_clicked() {
        project.data.bpm = 120.0;
    }
    painter.text(
        Pos2::new(bpm_r.left() + 2.0, cy),
        egui::Align2::LEFT_CENTER,
        format!("{:.2}", project.data.bpm),
        FontId::proportional(11.5),
        CONTENT_HIGH,
    );
    painter.text(
        Pos2::new(bpm_r.left() + 44.0, cy + 0.5),
        egui::Align2::LEFT_CENTER,
        "BPM",
        FontId::proportional(9.5),
        CONTENT_LOW,
    );
    dx += 76.0;

    // SWING dragger
    let sw_r = Rect::from_min_size(Pos2::new(dx, disp_rect.top() + 1.0), Vec2::new(76.0, 22.0));
    let sw_resp = ui.interact(sw_r, ui.make_persistent_id("hdr_swing"), Sense::click_and_drag());
    if sw_resp.dragged() {
        let dy = sw_resp.drag_delta().y;
        if dy.abs() > 0.0 {
            project.data.swing_pct = (project.data.swing_pct - dy * 0.3).clamp(0.0, 100.0);
        }
    }
    if sw_resp.double_clicked() {
        project.data.swing_pct = 0.0;
    }
    painter.text(
        Pos2::new(sw_r.left(), cy),
        egui::Align2::LEFT_CENTER,
        format!("{:.1} %", project.data.swing_pct),
        FontId::proportional(11.5),
        CONTENT_HIGH,
    );
    painter.text(
        Pos2::new(sw_r.left() + 38.0, cy + 0.5),
        egui::Align2::LEFT_CENTER,
        "SWING",
        FontId::proportional(9.5),
        CONTENT_LOW,
    );
    dx += 80.0;

    // SIG readout + quick signature popup
    let sig_r = Rect::from_min_size(Pos2::new(dx, disp_rect.top() + 1.0), Vec2::new(54.0, 22.0));
    let sig_resp = ui.interact(sig_r, ui.make_persistent_id("hdr_sig"), Sense::click());
    painter.text(
        Pos2::new(sig_r.left(), cy),
        egui::Align2::LEFT_CENTER,
        format!("{} / {}", project.data.sig_num, project.data.sig_den),
        FontId::proportional(11.5),
        CONTENT_HIGH,
    );
    painter.text(
        Pos2::new(sig_r.left() + 30.0, cy + 0.5),
        egui::Align2::LEFT_CENTER,
        "SIG",
        FontId::proportional(9.5),
        CONTENT_LOW,
    );
    sig_resp.context_menu(|ui| {
        for (n, d) in [(4u8, 4u8), (3, 4), (6, 8), (5, 4), (7, 8)] {
            if ui
                .selectable_label(project.data.sig_num == n && project.data.sig_den == d, format!("{n} / {d}"))
                .clicked()
            {
                project.data.sig_num = n;
                project.data.sig_den = d;
                ui.close();
            }
        }
    });
    if sig_resp.clicked() {
        egui::Popup::open_id(ui.ctx(), sig_resp.id);
    }
    dx += 58.0;

    // Active Scene indicator (palette color text + subtle top color bar + clickable scene picker)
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
    let sc_r = Rect::from_min_size(Pos2::new(dx, disp_rect.top() + 1.0), Vec2::new(62.0, 22.0));
    painter.rect_filled(
        Rect::from_min_size(Pos2::new(sc_r.left(), disp_rect.top() + 1.0), Vec2::new(56.0, 2.0)),
        0.0,
        with_alpha(sc_col, 210),
    );
    let sc_resp = ui.interact(sc_r, ui.make_persistent_id("hdr_scene"), Sense::click());
    painter.text(
        Pos2::new(sc_r.left(), cy + 1.0),
        egui::Align2::LEFT_CENTER,
        sc_name,
        FontId::proportional(11.5),
        sc_col,
    );
    sc_resp.context_menu(|ui| {
        for i in 0..project.data.scenes.len() {
            let name = project.data.scenes[i].name.clone();
            if ui
                .selectable_label(project.data.active_scene_idx == i, name)
                .clicked()
            {
                project.data.active_scene_idx = i;
                ui.close();
            }
        }
    });
    if sc_resp.clicked() {
        egui::Popup::open_id(ui.ctx(), sc_resp.id);
    }

    dx += 66.0;
    painter.vline(dx, (disp_rect.top() + 3.0)..=(disp_rect.bottom() - 3.0), Stroke::new(1.0, BORDER_LOW));
    dx += 6.0;

    // Follow Playhead (IconKind::FollowArrowDots: #606060 off, bright white/orange active)
    let fol_r = Rect::from_center_size(Pos2::new(dx + 10.0, cy), Vec2::splat(20.0));
    let fol_resp = ui.interact(fol_r, ui.make_persistent_id("hdr_follow"), Sense::click());
    paint_icon(
        &painter,
        fol_r.center(),
        14.0,
        IconKind::FollowArrowDots,
        if project.data.follow_playhead { KNOB_ORANGE } else { MUTED_GREY },
    );
    if fol_resp.clicked() {
        action = HeaderAction::ToggleFollow;
    }
    dx += 26.0;

    // 1/16 SYNC clickable quantize popup
    let q_r = Rect::from_min_size(Pos2::new(dx, disp_rect.top() + 1.0), Vec2::new(66.0, 22.0));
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
    q_resp.context_menu(|ui| {
        for grid in QuantizeGrid::ALL {
            if ui
                .selectable_label(project.data.quantize == grid, grid.label())
                .clicked()
            {
                project.data.quantize = grid;
                ui.close();
            }
        }
    });
    if q_resp.clicked() {
        egui::Popup::open_id(ui.ctx(), q_resp.id);
    }
    if q_resp.middle_clicked() {
        action = HeaderAction::CycleQuantize;
    }

    // Divider before MIDI Keyboard icon
    let kb_sep_x = (disp_rect.right() - 32.0).max(q_r.right() + 4.0);
    painter.vline(kb_sep_x, (disp_rect.top() + 3.0)..=(disp_rect.bottom() - 3.0), Stroke::new(1.0, BORDER_LOW));

    // IconKind::PianoKeys MIDI Keyboard toggle on right end of display
    let kb_r = Rect::from_center_size(Pos2::new(disp_rect.right() - 16.0, cy), Vec2::splat(20.0));
    let kb_resp = ui.interact(kb_r, ui.make_persistent_id("hdr_midikb"), Sense::click());
    paint_icon(
        &painter,
        kb_r.center(),
        14.0,
        IconKind::PianoKeys,
        if project.data.midi_keyboard_enabled { CONTENT_HIGH } else { CONTENT_LOW },
    );
    if kb_resp.clicked() {
        action = HeaderAction::ToggleMidiKeyboard;
    }

    render_header_modals(&ctx, project, &mut action);
    action
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_and_menu_bar_render_at_small_and_large_widths() {
        for w in [1129.0, 1298.0, 1500.0, 1909.0] {
            let ctx = egui::Context::default();
            let mut project = ForageProject::default();
            let mut raw = egui::RawInput::default();
            raw.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(w, 80.0)));
            let mut out = ctx.run_ui(raw, |ui| {
                let m = render_menu_bar(ui, &project, true, MainView::Workspace, Some("OK"));
                assert!(matches!(m, HeaderAction::None));
                let h = render_header_bar(
                    ui,
                    &mut project,
                    true,
                    MainView::Workspace,
                    false,
                    false,
                    true,
                    "Link Off",
                    (0.25, 0.35),
                    12.0,
                );
                assert!(matches!(h, HeaderAction::None));
            });
            out.textures_delta.clear();
        }
    }

    #[test]
    fn deferred_menu_ops_mutate_project_and_flags_cleanly() {
        let ctx = egui::Context::default();
        let mut project = ForageProject::default();
        queue_project_op(&ctx, DeferredProjectOp::ToggleParamExpand);
        queue_project_op(&ctx, DeferredProjectOp::ToggleBankDrawer);
        queue_project_op(&ctx, DeferredProjectOp::SetQuantize(QuantizeGrid::Eighth));
        with_runtime_state(&ctx, |st| {
            st.flags.preferences_requested = true;
            st.flags.export_dialog_requested = true;
        });

        let mut raw = egui::RawInput::default();
        raw.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1500.0, 80.0)));
        let mut out = ctx.run_ui(raw, |ui| {
            let _ = render_header_bar(
                ui,
                &mut project,
                true,
                MainView::Workspace,
                false,
                false,
                true,
                "Link Off",
                (0.0, 0.0),
                0.0,
            );
        });
        out.textures_delta.clear();

        assert!(project.data.param_area_expanded);
        assert!(project.data.bank_drawer_open);
        assert_eq!(project.data.quantize, QuantizeGrid::Eighth);
        let flags = take_header_menu_flags(&ctx);
        assert!(flags.preferences_requested);
        assert!(flags.export_dialog_requested);
        assert_eq!(take_header_menu_flags(&ctx), HeaderMenuFlags::default());
    }
}
