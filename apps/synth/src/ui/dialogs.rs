//! Maschine 3 styled dark modal dialogs (`Preferences`, `Export Audio`,
//! `FloatingPluginEditor`, and `About Combine:Forage`).

use combine_synth::forage_audio::{enumerate_output_devices_safe, ForageAudioHost};
use combine_synth::model::{
    BrowserState, ChordMode, ColorTarget, ExportSource, ForageProject, InsertSlot,
    NoteRepeatRate, PatternEditorMode, PreferencesState, QuantizeGrid, ScaleType, SlotPlugin,
    SlotScope,
};
use combine_synth::theme::*;
use crate::ui::widgets::{maschine_knob_at, paint_icon, IconKind, KnobSize};
use eframe::egui::{self, Color32, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};
use std::path::{Path, PathBuf};

const SCALE_ROOT_NAMES: [&str; 12] = [
    "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum PreferencesTab {
    #[default]
    General,
    Audio,
    Midi,
    Default,
    Library,
    Colors,
}

impl PreferencesTab {
    pub const ALL: [Self; 6] = [
        Self::General,
        Self::Audio,
        Self::Midi,
        Self::Default,
        Self::Library,
        Self::Colors,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::General => "General",
            Self::Audio => "Audio",
            Self::Midi => "MIDI",
            Self::Default => "Default",
            Self::Library => "Library",
            Self::Colors => "Colors",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ExportTarget {
    #[default]
    Master,
    SelectedGroup,
    AllGroups,
    SelectedSound,
}

impl ExportTarget {
    pub const ALL: [Self; 4] = [
        Self::Master,
        Self::SelectedGroup,
        Self::AllGroups,
        Self::SelectedSound,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Master => "Master",
            Self::SelectedGroup => "Selected Group",
            Self::AllGroups => "All Groups",
            Self::SelectedSound => "Selected Sound",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ExportRange {
    #[default]
    Loop,
    All,
}

impl ExportRange {
    pub const ALL: [Self; 2] = [Self::Loop, Self::All];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Loop => "Loop",
            Self::All => "All",
        }
    }
}

#[derive(Clone, Debug)]
pub struct DialogsState {
    pub preferences_open: bool,
    pub preferences_tab: PreferencesTab,
    pub include_maschine_library: bool,
    pub audio_host_name: String,
    pub audio_devices: Vec<String>,
    pub selected_audio_device: Option<String>,
    pub export_audio_open: bool,
    pub export_target: ExportTarget,
    pub export_range: ExportRange,
    pub export_path_text: String,
    pub export_status: Option<String>,
    pub about_open: bool,
    pub floating_plugin_page: usize,
}

impl Default for DialogsState {
    fn default() -> Self {
        let default_export = std::env::temp_dir().join("forage_mixdown.wav");
        Self {
            preferences_open: false,
            preferences_tab: PreferencesTab::General,
            include_maschine_library: true,
            audio_host_name: "WASAPI".into(),
            audio_devices: Vec::new(),
            selected_audio_device: None,
            export_audio_open: false,
            export_target: ExportTarget::Master,
            export_range: ExportRange::Loop,
            export_path_text: default_export.to_string_lossy().into_owned(),
            export_status: None,
            about_open: false,
            floating_plugin_page: 0,
        }
    }
}

impl DialogsState {
    pub fn refresh_audio_devices(&mut self, current_device: Option<&str>) {
        let (host_name, devices) = enumerate_output_devices_safe();
        self.audio_host_name = host_name;
        self.audio_devices = devices;
        if self.selected_audio_device.is_none() {
            self.selected_audio_device = current_device
                .map(str::to_string)
                .or_else(|| self.audio_devices.first().cloned());
        }
    }

    pub fn open_preferences(&mut self, current_device: Option<&str>) {
        self.preferences_open = true;
        if !cfg!(test) {
            self.refresh_audio_devices(current_device);
        }
    }

    pub fn open_export_audio(&mut self, project: &ForageProject) {
        self.export_audio_open = true;
        self.export_target = match project.data.export_config.source {
            ExportSource::Master => ExportTarget::Master,
            ExportSource::Groups => ExportTarget::AllGroups,
            ExportSource::Sounds => ExportTarget::SelectedSound,
        };
    }

    pub fn open_about(&mut self) {
        self.about_open = true;
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DialogAction {
    None,
    RestartAudio(Option<String>),
    StopAudio,
    RescanLibrary { include_maschine: bool },
    StatusNote(String),
}

pub fn render_all_dialogs(
    ctx: &egui::Context,
    dialogs: &mut DialogsState,
    project: &mut ForageProject,
    browser: &mut BrowserState,
    audio_host: &ForageAudioHost,
    render_floating_plugin: bool,
) -> DialogAction {
    let mut action = DialogAction::None;

    if dialogs.preferences_open {
        let a = render_preferences_dialog(ctx, dialogs, project, browser, audio_host);
        if !matches!(a, DialogAction::None) {
            action = a;
        }
    }

    if dialogs.export_audio_open {
        let a = render_export_audio_dialog(ctx, dialogs, project, audio_host);
        if !matches!(a, DialogAction::None) {
            action = a;
        }
    }

    if dialogs.about_open {
        render_about_dialog(ctx, dialogs);
    }

    if render_floating_plugin && project.data.floating_plugin_slot.is_some() {
        render_floating_plugin_editor(ctx, dialogs, project);
    }

    action
}

/// Computes the Maschine 3 Preferences window size clamped to `560x560..660x680`
/// while fitting cleanly inside the available viewport.
pub fn preferences_window_size(viewport_size: Vec2) -> Vec2 {
    let max_w = (viewport_size.x - 24.0).clamp(560.0, 660.0);
    let max_h = (viewport_size.y - 24.0).clamp(560.0, 680.0);
    Vec2::new(620.0_f32.min(max_w), 592.0_f32.min(max_h))
}

fn maschine_dialog_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(BLACK)
        .stroke(Stroke::new(1.0, BLACK))
        .inner_margin(2)
}

fn render_dialog_header(ui: &mut egui::Ui, title: &str) -> bool {
    let w = ui.available_width();
    let (hdr_r, _) = ui.allocate_exact_size(Vec2::new(w, 40.0), Sense::hover());
    let painter = ui.painter_at(hdr_r);
    painter.rect_filled(hdr_r, 0.0, SURFACE_02);
    painter.hline(hdr_r.x_range(), hdr_r.bottom(), Stroke::new(1.0, BLACK));

    painter.text(
        Pos2::new(hdr_r.left() + 16.0, hdr_r.center().y),
        egui::Align2::LEFT_CENTER,
        title,
        FontId::proportional(14.5),
        CONTENT_HIGH,
    );

    let close_r = Rect::from_center_size(
        Pos2::new(hdr_r.right() - 20.0, hdr_r.center().y),
        Vec2::splat(22.0),
    );
    let close_resp = ui
        .interact(close_r, ui.make_persistent_id((title, "close_x")), Sense::click())
        .on_hover_text("Close");
    if close_resp.hovered() {
        painter.rect_filled(close_r, 2.0, SURFACE_03);
    }
    painter.text(
        close_r.center(),
        egui::Align2::CENTER_CENTER,
        "×",
        FontId::proportional(15.0),
        if close_resp.hovered() { CONTENT_HIGH } else { CONTENT_MED },
    );
    close_resp.clicked()
}

fn dark_button(
    ui: &mut egui::Ui,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    label: &str,
    size: Vec2,
    primary: bool,
    enabled: bool,
) -> bool {
    let (r, resp) = ui.allocate_exact_size(
        size,
        if enabled { Sense::click() } else { Sense::hover() },
    );
    let _ = ui.make_persistent_id(id_salt);
    let p = ui.painter_at(r);
    let fill = if !enabled {
        SURFACE_00
    } else if primary {
        if resp.hovered() {
            KNOB_ORANGE
        } else {
            with_alpha(KNOB_ORANGE, 225)
        }
    } else if resp.hovered() {
        SURFACE_03
    } else {
        SURFACE_02
    };
    p.rect_filled(r, 2.0, fill);
    p.rect_stroke(
        r,
        2.0,
        Stroke::new(1.0, if primary && enabled { KNOB_ORANGE } else { BORDER_LOW }),
        StrokeKind::Inside,
    );
    p.text(
        r.center(),
        egui::Align2::CENTER_CENTER,
        label,
        FontId::proportional(11.5),
        if !enabled {
            CONTENT_SUB
        } else if primary {
            CONTENT_DARK
        } else {
            CONTENT_HIGH
        },
    );
    enabled && resp.clicked()
}

fn pill_selector<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    id_prefix: &str,
    items: &[(T, &str)],
    current: &mut T,
    accent: Color32,
) -> bool {
    let mut changed = false;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
        for (idx, (val, lbl)) in items.iter().enumerate() {
            let active = *current == *val;
            let w = (lbl.len() as f32 * 7.0 + 18.0).max(46.0);
            let (r, resp) = ui.allocate_exact_size(Vec2::new(w, 22.0), Sense::click());
            let _ = ui.make_persistent_id((id_prefix, idx));
            let p = ui.painter_at(r);
            p.rect_filled(
                r,
                2.0,
                if active {
                    SURFACE_02
                } else if resp.hovered() {
                    SURFACE_01
                } else {
                    SURFACE_DEEP
                },
            );
            p.rect_stroke(
                r,
                2.0,
                Stroke::new(1.0, if active { accent } else { BORDER_SUB }),
                StrokeKind::Inside,
            );
            p.text(
                r.center(),
                egui::Align2::CENTER_CENTER,
                *lbl,
                FontId::proportional(11.0),
                if active { CONTENT_HIGH } else { CONTENT_MED },
            );
            if resp.clicked() {
                *current = *val;
                changed = true;
            }
        }
    });
    changed
}

// ---------------------------------------------------------------------------
// 1. Preferences Dialog (`Preferences.txt`)
// ---------------------------------------------------------------------------

pub fn render_preferences_dialog(
    ctx: &egui::Context,
    dialogs: &mut DialogsState,
    project: &mut ForageProject,
    browser: &mut BrowserState,
    audio_host: &ForageAudioHost,
) -> DialogAction {
    let mut action = DialogAction::None;
    let vp_size = ctx.input(|i| i.viewport_rect().size());
    let win_size = preferences_window_size(vp_size);
    let mut open = dialogs.preferences_open;

    egui::Window::new("Preferences")
        .id(egui::Id::NULL.with("forage_preferences_dialog"))
        .title_bar(false)
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .fixed_size(win_size)
        .frame(maschine_dialog_frame())
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            if render_dialog_header(ui, "Preferences") {
                dialogs.preferences_open = false;
            }

            let footer_h = 48.0;
            let body_h = (win_size.y - 40.0 - footer_h - 6.0).max(320.0);

            // Body: Left 120px Sidebar (`SURFACE_02`) + 2px BLACK + Right Content (`SURFACE_05`)
            ui.allocate_ui_with_layout(
                Vec2::new(ui.available_width(), body_h),
                egui::Layout::left_to_right(egui::Align::Min),
                |ui| {
                    // Left Tab Rail (`120px`, `SURFACE_02`)
                    let (side_r, _) =
                        ui.allocate_exact_size(Vec2::new(120.0, body_h), Sense::hover());
                    let side_p = ui.painter_at(side_r);
                    side_p.rect_filled(side_r, 0.0, SURFACE_02);
                    side_p.vline(side_r.right(), side_r.y_range(), Stroke::new(2.0, BLACK));

                    for (idx, tab) in PreferencesTab::ALL.iter().enumerate() {
                        let tab_r = Rect::from_min_size(
                            Pos2::new(side_r.left(), side_r.top() + 8.0 + idx as f32 * 40.0),
                            Vec2::new(119.0, 40.0),
                        );
                        let resp = ui.interact(
                            tab_r,
                            ui.make_persistent_id(("pref_tab", idx)),
                            Sense::click(),
                        );
                        let selected = dialogs.preferences_tab == *tab;
                        if selected {
                            side_p.rect_filled(tab_r, 0.0, SURFACE_05);
                            side_p.rect_filled(
                                Rect::from_min_size(tab_r.min, Vec2::new(3.0, tab_r.height())),
                                0.0,
                                KNOB_ORANGE,
                            );
                        } else if resp.hovered() {
                            side_p.rect_filled(tab_r, 0.0, with_alpha(SURFACE_03, 120));
                        }
                        side_p.text(
                            Pos2::new(tab_r.right() - 18.0, tab_r.center().y),
                            egui::Align2::RIGHT_CENTER,
                            tab.label(),
                            FontId::proportional(14.5),
                            if selected {
                                CONTENT_HIGH
                            } else if resp.hovered() {
                                CONTENT_MED
                            } else {
                                CONTENT_LOW
                            },
                        );
                        if resp.clicked() {
                            dialogs.preferences_tab = *tab;
                        }
                    }

                    // Right Content Stack (`SURFACE_05`)
                    let content_w = ui.available_width();
                    let (content_r, _) =
                        ui.allocate_exact_size(Vec2::new(content_w, body_h), Sense::hover());
                    ui.painter_at(content_r).rect_filled(content_r, 0.0, SURFACE_05);

                    let inner = content_r.shrink2(Vec2::new(20.0, 14.0));
                    let mut cui = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(inner)
                            .layout(egui::Layout::top_down(egui::Align::Min)),
                    );
                    cui.spacing_mut().item_spacing = Vec2::new(8.0, 9.0);
                    egui::ScrollArea::vertical()
                        .id_salt("pref_content_scroll")
                        .auto_shrink([false, false])
                        .show(&mut cui, |ui| {
                            match dialogs.preferences_tab {
                                PreferencesTab::General => {
                                    render_pref_general(ui, project, browser);
                                }
                                PreferencesTab::Audio => {
                                    action = render_pref_audio(ui, dialogs, project, audio_host);
                                }
                                PreferencesTab::Midi => {
                                    render_pref_midi(ui, project);
                                }
                                PreferencesTab::Default => {
                                    render_pref_default(ui, project);
                                }
                                PreferencesTab::Library => {
                                    let a = render_pref_library(ui, dialogs, browser);
                                    if !matches!(a, DialogAction::None) {
                                        action = a;
                                    }
                                }
                                PreferencesTab::Colors => {
                                    render_pref_colors(ui, project);
                                }
                            }
                        });
                },
            );

            // Footer (`SURFACE_02`, `Defaults` + `Close`)
            let (foot_r, _) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), footer_h), Sense::hover());
            let fp = ui.painter_at(foot_r);
            fp.rect_filled(foot_r, 0.0, SURFACE_02);
            fp.hline(foot_r.x_range(), foot_r.top(), Stroke::new(2.0, BLACK));

            let mut fui = ui.new_child(
                egui::UiBuilder::new().max_rect(foot_r.shrink2(Vec2::new(16.0, 10.0))),
            );
            fui.horizontal(|ui| {
                if dark_button(
                    ui,
                    "pref_defaults_btn",
                    "Defaults",
                    Vec2::new(88.0, 26.0),
                    false,
                    true,
                ) {
                    project.data.preferences = PreferencesState::default();
                    dialogs.include_maschine_library = true;
                    action = DialogAction::StatusNote("Preferences reset to defaults".into());
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if dark_button(
                        ui,
                        "pref_close_btn",
                        "Close",
                        Vec2::new(88.0, 26.0),
                        true,
                        true,
                    ) {
                        dialogs.preferences_open = false;
                    }
                });
            });
        });

    if !open {
        dialogs.preferences_open = false;
    }
    action
}

fn section_heading(ui: &mut egui::Ui, title: &str) {
    ui.label(
        egui::RichText::new(title)
            .size(12.5)
            .strong()
            .color(CONTENT_HIGH),
    );
}

fn render_pref_general(
    ui: &mut egui::Ui,
    project: &mut ForageProject,
    browser: &mut BrowserState,
) {
    section_heading(ui, "Startup & Library Behavior");
    ui.checkbox(
        &mut project.data.preferences.library_auto_scan,
        "Scan user & factory sample libraries on startup",
    );
    ui.checkbox(
        &mut project.data.preferences.link_auto_sync,
        "Auto-enable AudioLink UDP stage clock sync on startup",
    );
    ui.checkbox(
        &mut project.data.follow_playhead,
        "Follow playhead during playback",
    );
    ui.checkbox(
        &mut browser.load_patterns,
        "Load patterns when loading Groups from Browser",
    );
    ui.checkbox(
        &mut browser.routing_on_load,
        "Preserve channel routing when loading kits",
    );

    ui.add_space(6.0);
    section_heading(ui, "Metronome & Count-In");
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("Count-In Length:").color(CONTENT_MED));
        let opts = [(0u8, "Off"), (1, "1 Bar"), (2, "2 Bars"), (4, "4 Bars")];
        pill_selector(
            ui,
            "pref_count_in",
            &opts,
            &mut project.data.preferences.metronome_count_in_bars,
            KNOB_ORANGE,
        );
    });
    ui.add(
        egui::Slider::new(&mut project.data.preferences.metronome_volume, 0.0..=1.0)
            .text("Metronome Volume"),
    );
    ui.checkbox(
        &mut project.data.metronome_enabled,
        "Metronome Enabled",
    );
}

fn render_pref_audio(
    ui: &mut egui::Ui,
    dialogs: &mut DialogsState,
    project: &mut ForageProject,
    audio_host: &ForageAudioHost,
) -> DialogAction {
    let mut action = DialogAction::None;
    section_heading(ui, "Audio Interface");

    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("Driver / Host:").color(CONTENT_MED));
        ui.label(
            egui::RichText::new(format!(
                "{} ({})",
                dialogs.audio_host_name,
                if audio_host.running { "Running" } else { "Stopped" }
            ))
            .color(if audio_host.running {
                SEMANTIC_GREEN
            } else {
                CONTENT_HIGH
            }),
        );
    });

    if let Some(cur) = &audio_host.device_name {
        ui.label(
            egui::RichText::new(format!("Active Device: {cur}"))
                .size(11.5)
                .color(CONTENT_MED),
        );
    }

    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("Output Device:").color(CONTENT_MED));
        if dark_button(
            ui,
            "pref_audio_refresh",
            "Refresh",
            Vec2::new(72.0, 22.0),
            false,
            true,
        ) {
            dialogs.refresh_audio_devices(audio_host.device_name.as_deref());
        }
    });

    egui::Frame::new()
        .fill(SURFACE_DEEP)
        .stroke(Stroke::new(1.0, BORDER_SUB))
        .inner_margin(6)
        .show(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("pref_audio_devices_scroll")
                .max_height(110.0)
                .show(ui, |ui| {
                    if dialogs.audio_devices.is_empty() {
                        ui.label(
                            egui::RichText::new("No output devices reported (click Refresh).")
                                .color(CONTENT_LOW),
                        );
                    }
                    for dev in &dialogs.audio_devices {
                        let sel = dialogs.selected_audio_device.as_deref() == Some(dev.as_str());
                        if ui.selectable_label(sel, dev).clicked() {
                            dialogs.selected_audio_device = Some(dev.clone());
                        }
                    }
                });
        });

    ui.add_space(4.0);
    section_heading(ui, "Sample Rate & Buffer");

    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("Sample Rate:").color(CONTENT_MED));
        let rates = [
            (44_100u32, "44100 Hz"),
            (48_000, "48000 Hz"),
            (88_200, "88200 Hz"),
            (96_000, "96000 Hz"),
        ];
        pill_selector(
            ui,
            "pref_sr",
            &rates,
            &mut project.data.preferences.sample_rate,
            KNOB_ORANGE,
        );
    });

    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("Buffer Size:").color(CONTENT_MED));
        let bufs = [
            (128usize, "128"),
            (256, "256"),
            (512, "512"),
            (1024, "1024"),
            (2048, "2048"),
        ];
        pill_selector(
            ui,
            "pref_buf",
            &bufs,
            &mut project.data.preferences.buffer_size,
            KNOB_ORANGE,
        );
    });

    let latency_ms = (project.data.preferences.buffer_size as f64
        / project.data.preferences.sample_rate.max(8_000) as f64)
        * 1000.0;
    ui.label(
        egui::RichText::new(format!(
            "Estimated Buffer Latency: {latency_ms:.1} ms ({} samples @ {} Hz)",
            project.data.preferences.buffer_size, project.data.preferences.sample_rate
        ))
        .size(11.0)
        .color(CONTENT_LOW),
    );

    if let Some(err) = &audio_host.last_error {
        ui.label(egui::RichText::new(err).size(11.0).color(SEMANTIC_RED));
    }

    ui.horizontal(|ui| {
        if dark_button(
            ui,
            "pref_audio_apply",
            "Apply & Restart Audio",
            Vec2::new(150.0, 24.0),
            true,
            true,
        ) {
            action = DialogAction::RestartAudio(dialogs.selected_audio_device.clone());
        }
        if dark_button(
            ui,
            "pref_audio_stop",
            "Stop Audio",
            Vec2::new(92.0, 24.0),
            false,
            audio_host.running,
        ) {
            action = DialogAction::StopAudio;
        }
    });

    action
}

fn render_pref_midi(ui: &mut egui::Ui, project: &mut ForageProject) {
    section_heading(ui, "Keyboard & Pad Input");
    ui.checkbox(
        &mut project.data.midi_keyboard_enabled,
        "Computer MIDI Keyboard mode (maps Z..M row to pads)",
    );
    ui.label(
        egui::RichText::new(
            "QWERTY Pad Triggers: 1-4 [Z X C V] | 5-8 [A S D F] | 9-12 [Q W E R] | 13-16 [1 2 3 4]",
        )
        .size(11.0)
        .color(CONTENT_LOW),
    );

    ui.add_space(6.0);
    section_heading(ui, "Active Sound Scale, Chord & Note Repeat");
    let s_idx = project.data.active_sound_idx;
    let sc = &mut project.active_sound_mut().scale_chord;

    ui.horizontal(|ui| {
        ui.checkbox(&mut sc.scale_enabled, "Scale Lock");
        ui.checkbox(&mut sc.arp_enabled, "Arpeggiator");
    });

    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("Root:").color(CONTENT_MED));
        let root_opts: Vec<(u8, &str)> = SCALE_ROOT_NAMES
            .iter()
            .enumerate()
            .map(|(i, n)| (i as u8, *n))
            .collect();
        pill_selector(ui, "pref_midi_root", &root_opts, &mut sc.root_pc, KNOB_ORANGE);
    });

    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("Scale:").color(CONTENT_MED));
        let scale_opts: Vec<(ScaleType, &str)> =
            ScaleType::ALL.iter().map(|&s| (s, s.label())).collect();
        pill_selector(ui, "pref_midi_scale", &scale_opts, &mut sc.scale, KNOB_ORANGE);
    });

    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("Chord:").color(CONTENT_MED));
        let chord_opts: Vec<(ChordMode, &str)> =
            ChordMode::ALL.iter().map(|&c| (c, c.label())).collect();
        pill_selector(ui, "pref_midi_chord", &chord_opts, &mut sc.chord, KNOB_ORANGE);
    });

    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("Note Repeat:").color(CONTENT_MED));
        let rep_opts: Vec<(NoteRepeatRate, &str)> = NoteRepeatRate::ALL
            .iter()
            .map(|&r| (r, r.label()))
            .collect();
        pill_selector(
            ui,
            "pref_midi_repeat",
            &rep_opts,
            &mut sc.note_repeat,
            KNOB_ORANGE,
        );
    });

    ui.label(
        egui::RichText::new(format!("Editing Sound {} MIDI/Scale profile", s_idx + 1))
            .size(10.5)
            .color(CONTENT_LOW),
    );
}

fn render_pref_default(ui: &mut egui::Ui, project: &mut ForageProject) {
    section_heading(ui, "Pattern & Grid Defaults");
    ui.add(
        egui::Slider::new(&mut project.data.preferences.default_pattern_bars, 1.0..=8.0)
            .step_by(1.0)
            .text("Default Pattern Length (Bars)"),
    );

    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("Quantize Grid:").color(CONTENT_MED));
        let q_opts: Vec<(QuantizeGrid, &str)> =
            QuantizeGrid::ALL.iter().map(|&q| (q, q.label())).collect();
        pill_selector(ui, "pref_def_quant", &q_opts, &mut project.data.quantize, KNOB_ORANGE);
    });

    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("Time Signature:").color(CONTENT_MED));
        let sigs = [
            ((4u8, 4u8), "4/4"),
            ((3, 4), "3/4"),
            ((6, 8), "6/8"),
            ((5, 4), "5/4"),
            ((7, 8), "7/8"),
        ];
        let mut cur_sig = (project.data.sig_num, project.data.sig_den);
        if pill_selector(ui, "pref_def_sig", &sigs, &mut cur_sig, KNOB_ORANGE) {
            project.data.sig_num = cur_sig.0;
            project.data.sig_den = cur_sig.1;
        }
    });

    ui.add_space(6.0);
    section_heading(ui, "Groove & Swing Defaults");
    ui.add(egui::Slider::new(&mut project.data.swing_pct, -50.0..=75.0).text("Master Swing %"));
    let g_swing = &mut project.active_group_mut().swing_pct;
    ui.add(egui::Slider::new(g_swing, -50.0..=75.0).text("Active Group Swing %"));
}

fn render_pref_library(
    ui: &mut egui::Ui,
    dialogs: &mut DialogsState,
    browser: &mut BrowserState,
) -> DialogAction {
    let mut action = DialogAction::None;
    section_heading(ui, "Factory & Pack Libraries");

    ui.checkbox(
        &mut dialogs.include_maschine_library,
        "Include Maschine 2 Library (C:\\Users\\Public\\Documents\\Maschine 2 Library\\Samples)",
    );

    egui::Frame::new()
        .fill(SURFACE_DEEP)
        .stroke(Stroke::new(1.0, BORDER_SUB))
        .inner_margin(6)
        .show(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("pref_lib_roots")
                .max_height(96.0)
                .show(ui, |ui| {
                    if browser.library_roots.is_empty() {
                        ui.label(
                            egui::RichText::new("No active library roots discovered.")
                                .color(CONTENT_LOW),
                        );
                    }
                    for root in &browser.library_roots {
                        ui.label(
                            egui::RichText::new(root.to_string_lossy())
                                .size(11.0)
                                .color(CONTENT_MED),
                        );
                    }
                });
        });

    ui.add_space(4.0);
    section_heading(ui, "User Sample Folders");

    let mut remove_idx: Option<usize> = None;
    egui::Frame::new()
        .fill(SURFACE_DEEP)
        .stroke(Stroke::new(1.0, BORDER_SUB))
        .inner_margin(6)
        .show(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("pref_user_folders")
                .max_height(104.0)
                .show(ui, |ui| {
                    if browser.user_folders.is_empty() {
                        ui.label(
                            egui::RichText::new("No user folders added.").color(CONTENT_LOW),
                        );
                    }
                    for (idx, uf) in browser.user_folders.iter().enumerate() {
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(uf.to_string_lossy())
                                    .size(11.0)
                                    .color(CONTENT_HIGH),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if dark_button(
                                        ui,
                                        ("pref_rm_folder", idx),
                                        "Remove",
                                        Vec2::new(62.0, 18.0),
                                        false,
                                        true,
                                    ) {
                                        remove_idx = Some(idx);
                                    }
                                },
                            );
                        });
                    }
                });
        });

    if let Some(idx) = remove_idx {
        if idx < browser.user_folders.len() {
            browser.user_folders.remove(idx);
            let _ = browser.save_prefs();
            browser.refresh_library_roots();
        }
    }

    ui.horizontal(|ui| {
        if dark_button(
            ui,
            "pref_add_folder",
            "Add Folder...",
            Vec2::new(104.0, 24.0),
            false,
            true,
        ) {
            if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                browser.add_user_folder(dir);
            }
        }
        if dark_button(
            ui,
            "pref_rescan_lib",
            if browser.library_scanning {
                "Scanning..."
            } else {
                "Rescan"
            },
            Vec2::new(88.0, 24.0),
            true,
            !browser.library_scanning,
        ) {
            action = DialogAction::RescanLibrary {
                include_maschine: dialogs.include_maschine_library,
            };
        }
        ui.label(
            egui::RichText::new(format!("{} indexed samples", browser.indexed_sample_count))
                .size(11.0)
                .color(CONTENT_LOW),
        );
    });

    action
}

fn render_pref_colors(ui: &mut egui::Ui, project: &mut ForageProject) {
    section_heading(ui, "Maschine 16-Color Palette Preview");
    ui.label(
        egui::RichText::new("Click any swatch to apply to the active Sound, Group, or Scene.")
            .size(11.0)
            .color(CONTENT_LOW),
    );

    let g_idx = project.data.active_group_idx;
    let s_idx = project.data.active_sound_idx;
    let sc_idx = project.data.active_scene_idx;

    let mut render_swatch_row = |label: &str, current: usize, id_salt: &str| -> Option<usize> {
        let mut chosen = None;
        ui.label(egui::RichText::new(label).size(11.5).color(CONTENT_MED));
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(4.0);
            for (idx, &col) in PALETTE_1.iter().enumerate() {
                let (r, resp) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::click());
                let _ = ui.make_persistent_id((id_salt, idx));
                let p = ui.painter_at(r);
                p.rect_filled(r, 2.0, col);
                if idx == current % PALETTE_1.len() {
                    p.rect_stroke(r, 2.0, Stroke::new(2.0, Color32::WHITE), StrokeKind::Inside);
                } else if resp.hovered() {
                    p.rect_stroke(r, 2.0, Stroke::new(1.0, Color32::WHITE), StrokeKind::Inside);
                }
                if resp.clicked() {
                    chosen = Some(idx);
                }
            }
        });
        chosen
    };

    let cur_sound_col = project.active_sound().color_idx;
    if let Some(c) = render_swatch_row(
        &format!("Active Sound ({})", project.active_sound().name),
        cur_sound_col,
        "pref_col_sound",
    ) {
        project.set_color(
            ColorTarget::Sound {
                group_idx: g_idx,
                sound_idx: s_idx,
            },
            c,
        );
    }

    let cur_group_col = project.active_group().color_idx;
    if let Some(c) = render_swatch_row(
        &format!("Active Group ({})", project.active_group().name),
        cur_group_col,
        "pref_col_group",
    ) {
        project.set_color(ColorTarget::Group(g_idx), c);
    }

    if let Some(sc) = project.data.scenes.get(sc_idx) {
        let cur_sc_col = sc.color_idx;
        let sc_name = sc.name.clone();
        if let Some(c) = render_swatch_row(
            &format!("Active Scene ({sc_name})"),
            cur_sc_col,
            "pref_col_scene",
        ) {
            project.set_color(ColorTarget::Scene(sc_idx), c);
        }
    }
}

// ---------------------------------------------------------------------------
// 2. Export Audio Dialog (`ExportAudio.txt`)
// ---------------------------------------------------------------------------

pub fn render_export_audio_dialog(
    ctx: &egui::Context,
    dialogs: &mut DialogsState,
    project: &mut ForageProject,
    audio_host: &ForageAudioHost,
) -> DialogAction {
    let mut action = DialogAction::None;
    let vp_size = ctx.input(|i| i.viewport_rect().size());
    let win_w = 590.0_f32.min((vp_size.x - 24.0).max(520.0));
    let win_h = 440.0_f32.min((vp_size.y - 24.0).max(380.0));
    let mut open = dialogs.export_audio_open;

    egui::Window::new("Export Audio")
        .id(egui::Id::NULL.with("forage_export_audio_dialog"))
        .title_bar(false)
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .fixed_size([win_w, win_h])
        .frame(maschine_dialog_frame())
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            if render_dialog_header(ui, "Export Audio") {
                dialogs.export_audio_open = false;
            }

            let footer_h = 48.0;
            let body_h = (win_h - 40.0 - footer_h - 6.0).max(260.0);
            let (body_r, _) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), body_h), Sense::hover());
            ui.painter_at(body_r).rect_filled(body_r, 0.0, SURFACE_05);

            let mut bui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(body_r.shrink2(Vec2::new(16.0, 12.0)))
                    .layout(egui::Layout::top_down(egui::Align::Min)),
            );
            bui.spacing_mut().item_spacing = Vec2::new(12.0, 10.0);

            // Upper 2 columns (`left` & `right`, matching ExportAudio.txt)
            bui.columns(2, |cols| {
                cols[0].spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                section_heading(&mut cols[0], "Source & Range");
                cols[0].label(egui::RichText::new("Target:").size(11.0).color(CONTENT_MED));
                let target_opts: Vec<(ExportTarget, &str)> = ExportTarget::ALL
                    .iter()
                    .map(|&t| (t, t.label()))
                    .collect();
                if pill_selector(
                    &mut cols[0],
                    "exp_target",
                    &target_opts,
                    &mut dialogs.export_target,
                    KNOB_ORANGE,
                ) {
                    project.data.export_config.source = match dialogs.export_target {
                        ExportTarget::Master => ExportSource::Master,
                        ExportTarget::SelectedGroup | ExportTarget::AllGroups => ExportSource::Groups,
                        ExportTarget::SelectedSound => ExportSource::Sounds,
                    };
                }

                cols[0].label(egui::RichText::new("Range:").size(11.0).color(CONTENT_MED));
                let range_opts: Vec<(ExportRange, &str)> = ExportRange::ALL
                    .iter()
                    .map(|&r| (r, r.label()))
                    .collect();
                pill_selector(
                    &mut cols[0],
                    "exp_range",
                    &range_opts,
                    &mut dialogs.export_range,
                    KNOB_ORANGE,
                );

                cols[0].checkbox(
                    &mut project.data.export_config.loop_optimize,
                    "Loop Optimize",
                );
                cols[0].add(
                    egui::Slider::new(&mut project.data.export_config.tail_bars, 0..=4)
                        .text("Tail Bars"),
                );

                cols[1].spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                section_heading(&mut cols[1], "Audio Options");
                cols[1].label(
                    egui::RichText::new("File Type: WAV (PCM Stereo)")
                        .size(11.5)
                        .color(CONTENT_MED),
                );
                cols[1].label(egui::RichText::new("Sample Rate:").size(11.0).color(CONTENT_MED));
                let sr_opts = [
                    (44_100u32, "44100"),
                    (48_000, "48000"),
                    (88_200, "88200"),
                    (96_000, "96000"),
                ];
                pill_selector(
                    &mut cols[1],
                    "exp_sr",
                    &sr_opts,
                    &mut project.data.export_config.sample_rate,
                    KNOB_ORANGE,
                );

                cols[1].label(egui::RichText::new("Bit Depth:").size(11.0).color(CONTENT_MED));
                let bd_opts = [(16u16, "16-bit"), (24, "24-bit"), (32, "32-bit")];
                pill_selector(
                    &mut cols[1],
                    "exp_bd",
                    &bd_opts,
                    &mut project.data.export_config.bit_depth,
                    KNOB_ORANGE,
                );

                cols[1].checkbox(&mut project.data.export_config.normalize, "Normalize");
            });

            bui.add_space(4.0);
            bui.separator();
            section_heading(&mut bui, "Destination");

            bui.horizontal(|ui| {
                let edit_w = (ui.available_width() - 96.0).max(200.0);
                egui::Frame::new()
                    .fill(SURFACE_TEXT_EDIT)
                    .stroke(Stroke::new(1.0, BORDER_LOW))
                    .inner_margin(Vec2::new(7.0, 5.0))
                    .show(ui, |ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut dialogs.export_path_text)
                                .frame(egui::Frame::NONE)
                                .text_color(CONTENT_HIGH)
                                .desired_width(edit_w - 14.0),
                        );
                    });
                if dark_button(
                    ui,
                    "exp_browse_btn",
                    "Browse...",
                    Vec2::new(84.0, 26.0),
                    false,
                    true,
                ) {
                    if let Some(p) = rfd::FileDialog::new()
                        .add_filter("WAV Audio", &["wav"])
                        .set_file_name("forage_mixdown.wav")
                        .save_file()
                    {
                        dialogs.export_path_text = p.to_string_lossy().into_owned();
                    }
                }
            });

            let target_summary = match dialogs.export_target {
                ExportTarget::Master => "Master stereo mix".to_string(),
                ExportTarget::SelectedGroup => {
                    format!("Selected Group ({})", project.active_group().name)
                }
                ExportTarget::AllGroups => {
                    format!("All {} Groups (one WAV stem per group)", project.data.groups.len())
                }
                ExportTarget::SelectedSound => {
                    format!("Selected Sound ({})", project.active_sound().name)
                }
            };
            bui.label(
                egui::RichText::new(format!(
                    "Target: {target_summary}  |  Range: {}  |  {} Hz",
                    dialogs.export_range.label(),
                    project.data.export_config.sample_rate
                ))
                .size(11.0)
                .color(CONTENT_LOW),
            );
            if let Some(msg) = &dialogs.export_status {
                bui.label(egui::RichText::new(msg).size(11.0).color(SEMANTIC_GREEN));
            }

            // Footer (`Cancel` + `Export...`)
            let (foot_r, _) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), footer_h), Sense::hover());
            let fp = ui.painter_at(foot_r);
            fp.rect_filled(foot_r, 0.0, SURFACE_02);
            fp.hline(foot_r.x_range(), foot_r.top(), Stroke::new(2.0, BLACK));

            let mut fui = ui.new_child(
                egui::UiBuilder::new().max_rect(foot_r.shrink2(Vec2::new(16.0, 10.0))),
            );
            fui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if dark_button(
                    ui,
                    "exp_run_btn",
                    "Export...",
                    Vec2::new(96.0, 26.0),
                    true,
                    true,
                ) {
                    let chosen_path = if dialogs.export_path_text.trim().is_empty() {
                        rfd::FileDialog::new()
                            .add_filter("WAV Audio", &["wav"])
                            .set_file_name("forage_mixdown.wav")
                            .save_file()
                    } else {
                        Some(PathBuf::from(dialogs.export_path_text.trim()))
                    };

                    if let Some(path) = chosen_path {
                        dialogs.export_path_text = path.to_string_lossy().into_owned();
                        match execute_export_audio(
                            &path,
                            project,
                            audio_host,
                            dialogs.export_target,
                            dialogs.export_range,
                        ) {
                            Ok(summary) => {
                                dialogs.export_status = Some(summary.clone());
                                action = DialogAction::StatusNote(summary);
                            }
                            Err(err) => {
                                dialogs.export_status = Some(format!("Export failed: {err}"));
                                action = DialogAction::StatusNote(format!("Export failed: {err}"));
                            }
                        }
                    }
                }
                if dark_button(
                    ui,
                    "exp_cancel_btn",
                    "Cancel",
                    Vec2::new(84.0, 26.0),
                    false,
                    true,
                ) {
                    dialogs.export_audio_open = false;
                }
            });
        });

    if !open {
        dialogs.export_audio_open = false;
    }
    action
}

pub fn execute_export_audio(
    path: &Path,
    project: &ForageProject,
    audio_host: &ForageAudioHost,
    target: ExportTarget,
    range: ExportRange,
) -> Result<String, String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| format!("Failed creating dir: {e}"))?;
        }
    }
    let tail = project.data.export_config.tail_bars;
    let base_bars = match range {
        ExportRange::Loop => project.active_pattern().length_bars.ceil().max(1.0) as u32,
        ExportRange::All => project.total_arranger_bars().ceil().max(1.0) as u32,
    };
    let bars = base_bars.saturating_add(tail);

    match target {
        ExportTarget::Master => {
            let res = audio_host.bounce_wav(path, project, bars)?;
            Ok(format!(
                "Exported Master ({} frames @ {} Hz, peak {:.2}) -> {}",
                res.frames,
                res.sample_rate,
                res.peak_abs,
                res.path.display()
            ))
        }
        ExportTarget::SelectedGroup => {
            let mut solo_proj = project.clone();
            let gi = solo_proj.data.active_group_idx;
            if let Some(g) = solo_proj.data.groups.get_mut(gi) {
                g.mute = false;
            }
            let res = audio_host.bounce_wav(path, &solo_proj, bars)?;
            Ok(format!(
                "Exported Group {} ({} frames) -> {}",
                project.active_group().name,
                res.frames,
                res.path.display()
            ))
        }
        ExportTarget::SelectedSound => {
            let mut solo_proj = project.clone();
            let si = solo_proj.data.active_sound_idx;
            for (idx, snd) in solo_proj.active_group_mut().sounds.iter_mut().enumerate() {
                snd.solo = idx == si;
                snd.mute = idx != si;
            }
            let res = audio_host.bounce_wav(path, &solo_proj, bars)?;
            Ok(format!(
                "Exported Sound {} ({} frames) -> {}",
                project.active_sound().name,
                res.frames,
                res.path.display()
            ))
        }
        ExportTarget::AllGroups => {
            let stem = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("forage_group");
            let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("wav");
            let parent = path.parent().unwrap_or_else(|| Path::new("."));
            let mut count = 0usize;
            for gi in 0..project.data.groups.len() {
                let mut g_proj = project.clone();
                g_proj.data.active_group_idx = gi;
                if let Some(g) = g_proj.data.groups.get_mut(gi) {
                    g.mute = false;
                }
                let lbl: String = project.data.groups[gi]
                    .id_label
                    .chars()
                    .filter(|c| c.is_ascii_alphanumeric())
                    .collect();
                let out_file = parent.join(format!("{stem}_{lbl}.{ext}"));
                let _ = audio_host.bounce_wav(&out_file, &g_proj, bars)?;
                count += 1;
            }
            Ok(format!(
                "Exported {count} Group stem WAV files to {}",
                parent.display()
            ))
        }
    }
}

// ---------------------------------------------------------------------------
// 3. Floating Plugin Editor (`FloatingPluginEditor`)
// ---------------------------------------------------------------------------

fn read_slot_clone(project: &ForageProject, scope: SlotScope, slot_idx: usize) -> Option<InsertSlot> {
    match scope {
        SlotScope::Master => project.data.master_slots.get(slot_idx).cloned(),
        SlotScope::Group => project.active_group().slots.get(slot_idx).cloned(),
        SlotScope::Sound => project.active_sound().slots.get(slot_idx).cloned(),
    }
}

fn write_slot_back(project: &mut ForageProject, scope: SlotScope, slot_idx: usize, slot: InsertSlot) {
    match scope {
        SlotScope::Master => {
            if let Some(s) = project.data.master_slots.get_mut(slot_idx) {
                *s = slot;
            }
        }
        SlotScope::Group => {
            if let Some(s) = project.active_group_mut().slots.get_mut(slot_idx) {
                *s = slot;
            }
        }
        SlotScope::Sound => {
            if let Some(s) = project.active_sound_mut().slots.get_mut(slot_idx) {
                *s = slot;
            }
        }
    }
}

fn apply_floating_preset(plugin: &mut SlotPlugin, preset_name: &str) {
    match preset_name {
        "Init Default" => plugin.reset_to_default(),
        "Studio Color" => {
            let n = plugin.param_count();
            for i in 0..n {
                if let Some(d) = plugin.param_at(i) {
                    if !d.is_toggle {
                        let target = (d.default_norm * 0.8 + 0.15).clamp(0.0, 1.0);
                        plugin.set_param_norm(i, target);
                    }
                }
            }
        }
        "Subtle Mix" => {
            let n = plugin.param_count();
            if n > 0 {
                let last = n - 1;
                if let Some(d) = plugin.param_at(last) {
                    if !d.is_toggle {
                        plugin.set_param_norm(last, 0.32);
                    }
                }
            }
        }
        _ => {}
    }
}

pub fn render_floating_plugin_editor(
    ctx: &egui::Context,
    dialogs: &mut DialogsState,
    project: &mut ForageProject,
) {
    let Some((scope, slot_idx)) = project.data.floating_plugin_slot else {
        return;
    };
    let Some(mut slot_copy) = read_slot_clone(project, scope, slot_idx) else {
        project.data.floating_plugin_slot = None;
        return;
    };

    let accent = match scope {
        SlotScope::Master => KNOB_ORANGE,
        SlotScope::Group | SlotScope::Sound => palette_color(project.active_group().color_idx),
    };
    let scope_lbl = match scope {
        SlotScope::Master => "Master".to_string(),
        SlotScope::Group => project.active_group().name.clone(),
        SlotScope::Sound => project.active_sound().name.clone(),
    };

    let win_w = 428.0;
    let win_h = 286.0;
    let mut open = true;
    let mut changed = false;
    let mut close_clicked = false;
    let mut jump_to_sampling = false;

    egui::Window::new(format!("{} — {}", scope_lbl, slot_copy.plugin.title_upper()))
        .id(egui::Id::NULL.with("forage_floating_plugin_editor"))
        .title_bar(false)
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .movable(true)
        .default_pos(Pos2::new(420.0, 180.0))
        .fixed_size([win_w, win_h])
        .frame(maschine_dialog_frame())
        .show(ctx, |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;

            // Header bar (`SURFACE_02`: scope/title + bypass toggle + preset selector + close)
            let (hdr_r, _) = ui.allocate_exact_size(Vec2::new(win_w, 36.0), Sense::hover());
            let hp = ui.painter_at(hdr_r);
            hp.rect_filled(hdr_r, 0.0, SURFACE_02);
            hp.hline(hdr_r.x_range(), hdr_r.bottom(), Stroke::new(1.0, BLACK));

            // Bypass / Power indicator
            let pwr_r = Rect::from_center_size(
                Pos2::new(hdr_r.left() + 18.0, hdr_r.center().y),
                Vec2::splat(18.0),
            );
            let pwr_resp = ui
                .interact(pwr_r, ui.make_persistent_id("flt_pwr"), Sense::click())
                .on_hover_text("Toggle Plug-in Bypass");
            hp.circle_filled(
                pwr_r.center(),
                5.0,
                if slot_copy.enabled { accent } else { CONTENT_SUB },
            );
            if pwr_resp.clicked() {
                slot_copy.enabled = !slot_copy.enabled;
                changed = true;
            }

            hp.text(
                Pos2::new(hdr_r.left() + 34.0, hdr_r.center().y),
                egui::Align2::LEFT_CENTER,
                format!("{scope_lbl}  |  {}", slot_copy.plugin.title_upper()),
                FontId::proportional(12.5),
                if slot_copy.enabled { CONTENT_HIGH } else { CONTENT_LOW },
            );

            // Preset dropdown
            let preset_r = Rect::from_center_size(
                Pos2::new(hdr_r.right() - 88.0, hdr_r.center().y),
                Vec2::new(108.0, 22.0),
            );
            let pr_resp = ui.interact(preset_r, ui.make_persistent_id("flt_preset"), Sense::click());
            hp.rect_filled(
                preset_r,
                2.0,
                if pr_resp.hovered() { SURFACE_03 } else { SURFACE_01 },
            );
            hp.rect_stroke(preset_r, 2.0, Stroke::new(1.0, BORDER_LOW), StrokeKind::Inside);
            hp.text(
                Pos2::new(preset_r.left() + 8.0, preset_r.center().y),
                egui::Align2::LEFT_CENTER,
                &slot_copy.preset_name,
                FontId::proportional(10.5),
                CONTENT_MED,
            );
            if pr_resp.clicked() {
                egui::Popup::open_id(ui.ctx(), pr_resp.id);
            }
            pr_resp.context_menu(|ui| {
                for preset in ["Init Default", "Studio Color", "Subtle Mix"] {
                    if ui.button(preset).clicked() {
                        slot_copy.preset_name = if preset == "Init Default" {
                            "<noname>".into()
                        } else {
                            preset.into()
                        };
                        apply_floating_preset(&mut slot_copy.plugin, preset);
                        changed = true;
                        ui.close();
                    }
                }
            });

            // Close / Dock button
            let cls_r = Rect::from_center_size(
                Pos2::new(hdr_r.right() - 18.0, hdr_r.center().y),
                Vec2::splat(22.0),
            );
            let cls_resp = ui
                .interact(cls_r, ui.make_persistent_id("flt_close"), Sense::click())
                .on_hover_text("Dock / Close Floating Plug-in");
            if cls_resp.hovered() {
                hp.rect_filled(cls_r, 2.0, SURFACE_03);
            }
            hp.text(
                cls_r.center(),
                egui::Align2::CENTER_CENTER,
                "×",
                FontId::proportional(14.5),
                if cls_resp.hovered() { CONTENT_HIGH } else { CONTENT_MED },
            );
            if cls_resp.clicked() {
                close_clicked = true;
            }

            // Body (`SURFACE_05` with 8-knob Maschine macro grid + page switch if >8 params)
            let body_h = win_h - 36.0 - 4.0;
            let (body_r, _) =
                ui.allocate_exact_size(Vec2::new(win_w, body_h), Sense::hover());
            let bp = ui.painter_at(body_r);
            bp.rect_filled(body_r, 0.0, SURFACE_05);

            let total_params = slot_copy.plugin.param_count();
            let page_count = (total_params.max(1) + 7) / 8;
            let page = dialogs.floating_plugin_page.min(page_count.saturating_sub(1));

            // Sub-bar: page indicator + Sampler shortcut
            let sub_r = Rect::from_min_size(body_r.min, Vec2::new(body_r.width(), 28.0));
            bp.hline(sub_r.x_range(), sub_r.bottom(), Stroke::new(1.0, BORDER_SUB));
            let mut sx = sub_r.left() + 12.0;
            for p_idx in 0..page_count {
                let pr = Rect::from_center_size(Pos2::new(sx + 10.0, sub_r.center().y), Vec2::new(20.0, 18.0));
                let resp = ui.interact(pr, ui.make_persistent_id(("flt_pg", p_idx)), Sense::click());
                let active = p_idx == page;
                if active {
                    bp.rect_filled(pr, 2.0, SURFACE_02);
                    bp.hline(pr.x_range(), pr.bottom(), Stroke::new(2.0, accent));
                }
                bp.text(
                    pr.center(),
                    egui::Align2::CENTER_CENTER,
                    format!("{}", p_idx + 1),
                    FontId::proportional(10.5),
                    if active { CONTENT_HIGH } else { CONTENT_LOW },
                );
                if resp.clicked() {
                    dialogs.floating_plugin_page = p_idx;
                }
                sx += 24.0;
            }

            if matches!(slot_copy.plugin, SlotPlugin::Sampler { .. }) {
                let samp_r = Rect::from_center_size(
                    Pos2::new(sub_r.right() - 68.0, sub_r.center().y),
                    Vec2::new(112.0, 18.0),
                );
                let s_resp = ui.interact(samp_r, ui.make_persistent_id("flt_open_samp"), Sense::click());
                bp.rect_filled(
                    samp_r,
                    2.0,
                    if s_resp.hovered() { SURFACE_02 } else { SURFACE_01 },
                );
                bp.text(
                    samp_r.center(),
                    egui::Align2::CENTER_CENTER,
                    "Open Sampling",
                    FontId::proportional(10.0),
                    CONTENT_HIGH,
                );
                if s_resp.clicked() {
                    jump_to_sampling = true;
                }
            }

            // 8-knob macro grid (2 rows x 4 columns)
            let grid_origin = Pos2::new(body_r.left() + 18.0, sub_r.bottom() + 14.0);
            let col_step = 98.0;
            let row_step = 96.0;
            let knob_accent = if slot_copy.enabled { accent } else { CONTENT_SUB };

            for local_i in 0..8usize {
                let param_idx = page * 8 + local_i;
                let Some(desc) = slot_copy.plugin.param_at(param_idx) else {
                    break;
                };
                let col = local_i % 4;
                let row = local_i / 4;
                let pos = Pos2::new(
                    grid_origin.x + col as f32 * col_step,
                    grid_origin.y + row as f32 * row_step,
                );
                if desc.is_toggle {
                    let tr = Rect::from_min_size(pos, Vec2::new(86.0, 68.0));
                    let resp = ui
                        .interact(tr, ui.make_persistent_id(("flt_tgl", param_idx)), Sense::click())
                        .on_hover_text(format!("{}: {}", desc.name, desc.value_text));
                    let active = desc.value_norm >= 0.5;
                    if resp.clicked() {
                        slot_copy
                            .plugin
                            .set_param_norm(param_idx, if active { 0.0 } else { 1.0 });
                        changed = true;
                    }
                    paint_icon(
                        &bp,
                        Pos2::new(tr.center().x, tr.top() + 22.0),
                        16.0,
                        IconKind::InvertCircle,
                        if active { knob_accent } else { CONTENT_SUB },
                    );
                    bp.text(
                        Pos2::new(tr.center().x, tr.top() + 48.0),
                        egui::Align2::CENTER_TOP,
                        desc.name,
                        FontId::proportional(10.5),
                        if resp.hovered() { CONTENT_HIGH } else { CONTENT_MED },
                    );
                } else {
                    let mut val = desc.value_norm;
                    let size = if row == 0 { KnobSize::Big } else { KnobSize::Small };
                    if maschine_knob_at(
                        ui,
                        ("flt_knob", scope as u8, slot_idx, param_idx),
                        pos,
                        86.0,
                        size,
                        &mut val,
                        desc.default_norm,
                        desc.name,
                        &desc.value_text,
                        desc.bipolar,
                        knob_accent,
                    )
                    .1
                    {
                        slot_copy.plugin.set_param_norm(param_idx, val);
                        changed = true;
                    }
                    bp.text(
                        Pos2::new(pos.x + 43.0, pos.y + size.outer_diameter() + 21.0),
                        egui::Align2::CENTER_TOP,
                        &desc.value_text,
                        FontId::proportional(9.5),
                        CONTENT_LOW,
                    );
                }
            }
        });

    if changed {
        write_slot_back(project, scope, slot_idx, slot_copy);
        project.data.dirty = true;
    }
    if jump_to_sampling {
        project.data.slot_scope = SlotScope::Sound;
        project.data.pattern_editor_mode = PatternEditorMode::Sampling;
    }
    if close_clicked || !open {
        project.data.floating_plugin_slot = None;
    }
}

// ---------------------------------------------------------------------------
// 4. About Combine:Forage Dialog
// ---------------------------------------------------------------------------

pub fn render_about_dialog(ctx: &egui::Context, dialogs: &mut DialogsState) {
    let mut open = dialogs.about_open;
    egui::Window::new("About Combine:Forage")
        .id(egui::Id::NULL.with("forage_about_dialog"))
        .title_bar(false)
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .fixed_size([380.0, 210.0])
        .frame(maschine_dialog_frame())
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            if render_dialog_header(ui, "About Combine:Forage") {
                dialogs.about_open = false;
            }
            let (body_r, _) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), 118.0), Sense::hover());
            ui.painter_at(body_r).rect_filled(body_r, 0.0, SURFACE_05);
            let mut bui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(body_r.shrink2(Vec2::new(16.0, 12.0)))
                    .layout(egui::Layout::top_down(egui::Align::Min)),
            );
            bui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
            bui.label(
                egui::RichText::new(format!("Combine:Forage v{}", env!("CARGO_PKG_VERSION")))
                    .size(15.0)
                    .strong()
                    .color(CONTENT_HIGH),
            );
            bui.label(
                egui::RichText::new("Clean-room Rust groovebox, sampler & FX workstation.")
                    .size(11.5)
                    .color(CONTENT_MED),
            );
            bui.label(
                egui::RichText::new(
                    "Suite Sync: AudioLink UDP Stage Clock + Read-Only Combine Crate + WAV Stem Bounce.",
                )
                .size(11.0)
                .color(CONTENT_LOW),
            );

            let (foot_r, _) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), 44.0), Sense::hover());
            let fp = ui.painter_at(foot_r);
            fp.rect_filled(foot_r, 0.0, SURFACE_02);
            fp.hline(foot_r.x_range(), foot_r.top(), Stroke::new(2.0, BLACK));
            let mut fui = ui.new_child(
                egui::UiBuilder::new().max_rect(foot_r.shrink2(Vec2::new(16.0, 9.0))),
            );
            fui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if dark_button(ui, "about_close_btn", "Close", Vec2::new(84.0, 24.0), true, true) {
                    dialogs.about_open = false;
                }
            });
        });

    if !open {
        dialogs.about_open = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preferences_all_tabs_render_headless_within_bounds() {
        let vp = Vec2::new(1129.0, 631.0);
        let sz = preferences_window_size(vp);
        assert!((560.0..=660.0).contains(&sz.x));
        assert!((560.0..=680.0).contains(&sz.y));
        assert!(sz.y < vp.y);

        let ctx = egui::Context::default();
        let mut project = ForageProject::default();
        let mut browser = BrowserState::default();
        let audio_host = ForageAudioHost::new(&project);
        let mut dialogs = DialogsState::default();
        dialogs.preferences_open = true;
        dialogs.audio_devices = vec!["Speakers (Test Audio)".into()];

        for tab in PreferencesTab::ALL {
            dialogs.preferences_tab = tab;
            let mut raw = egui::RawInput::default();
            raw.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1500.0, 930.0)));
            let mut out = ctx.run_ui(raw, |_| {
                let _ = render_all_dialogs(&ctx, &mut dialogs, &mut project, &mut browser, &audio_host, true);
            });
            out.textures_delta.clear();
        }
        assert!(dialogs.preferences_open);
    }

    #[test]
    fn export_audio_dialog_renders_and_writes_master_group_sound_wavs() {
        let ctx = egui::Context::default();
        let mut project = ForageProject::default();
        let mut browser = BrowserState::default();
        let audio_host = ForageAudioHost::new(&project);
        let mut dialogs = DialogsState::default();
        dialogs.open_export_audio(&project);

        for target in ExportTarget::ALL {
            dialogs.export_target = target;
            let mut raw = egui::RawInput::default();
            raw.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1500.0, 930.0)));
            let mut out = ctx.run_ui(raw, |_| {
                let _ = render_all_dialogs(&ctx, &mut dialogs, &mut project, &mut browser, &audio_host, true);
            });
            out.textures_delta.clear();
        }

        let dir = std::env::temp_dir().join(format!("forage-export-dlg-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let master_wav = dir.join("master.wav");
        let res = execute_export_audio(
            &master_wav,
            &project,
            &audio_host,
            ExportTarget::Master,
            ExportRange::Loop,
        );
        assert!(res.is_ok(), "Master export failed: {res:?}");
        assert!(master_wav.is_file());

        let sound_wav = dir.join("sound.wav");
        let res_snd = execute_export_audio(
            &sound_wav,
            &project,
            &audio_host,
            ExportTarget::SelectedSound,
            ExportRange::Loop,
        );
        assert!(res_snd.is_ok(), "Sound export failed: {res_snd:?}");
        assert!(sound_wav.is_file());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn floating_plugin_editor_and_about_render_headless() {
        let ctx = egui::Context::default();
        let mut project = ForageProject::default();
        let mut browser = BrowserState::default();
        let audio_host = ForageAudioHost::new(&project);
        let mut dialogs = DialogsState::default();
        dialogs.about_open = true;

        // Sound 5 (idx 4) has FreqShifter (0), Reflex (1), Eq (2, 10 params across 2 pages)
        for slot_i in [0usize, 2] {
            project.data.floating_plugin_slot = Some((SlotScope::Sound, slot_i));
            dialogs.floating_plugin_page = if slot_i == 2 { 1 } else { 0 };
            let mut raw = egui::RawInput::default();
            raw.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1500.0, 930.0)));
            let mut out = ctx.run_ui(raw, |_| {
                let _ = render_all_dialogs(&ctx, &mut dialogs, &mut project, &mut browser, &audio_host, true);
            });
            out.textures_delta.clear();
        }
        assert!(project.data.floating_plugin_slot.is_some());
        assert!(dialogs.about_open);
    }

    fn collect_text_shapes(shape: &egui::Shape, out: &mut Vec<(String, Pos2)>) {
        match shape {
            egui::Shape::Text(ts) => {
                out.push((ts.galley.text().to_string(), ts.pos));
            }
            egui::Shape::Vec(items) => {
                for item in items {
                    collect_text_shapes(item, out);
                }
            }
            _ => {}
        }
    }

    fn text_y(texts: &[(String, Pos2)], needle: &str) -> Pos2 {
        texts
            .iter()
            .find(|(s, _)| s.contains(needle))
            .map(|(_, pos)| *pos)
            .unwrap_or_else(|| panic!("expected rendered text containing '{needle}'"))
    }

    #[test]
    fn preferences_right_pane_and_dialogs_stack_vertically() {
        let ctx = egui::Context::default();
        let mut project = ForageProject::default();
        let mut browser = BrowserState::default();
        let audio_host = ForageAudioHost::new(&project);
        let mut dialogs = DialogsState::default();
        dialogs.preferences_open = true;
        dialogs.preferences_tab = PreferencesTab::General;

        let mut texts = Vec::new();
        for _ in 0..2 {
            let mut raw = egui::RawInput::default();
            raw.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1500.0, 930.0)));
            let mut out = ctx.run_ui(raw, |_| {
                let _ = render_all_dialogs(
                    &ctx,
                    &mut dialogs,
                    &mut project,
                    &mut browser,
                    &audio_host,
                    true,
                );
            });
            texts.clear();
            for cs in &out.shapes {
                collect_text_shapes(&cs.shape, &mut texts);
            }
            out.textures_delta.clear();
        }

        let p_head = text_y(&texts, "Startup & Library Behavior");
        let p_chk = text_y(&texts, "Scan user & factory sample libraries on startup");
        let p_link = text_y(&texts, "Auto-enable AudioLink UDP stage clock sync on startup");
        let p_metro = text_y(&texts, "Metronome & Count-In");

        assert!(
            p_chk.y > p_head.y + 8.0,
            "checkbox must stack below heading: head={p_head:?}, chk={p_chk:?}"
        );
        assert!(
            p_link.y > p_chk.y + 8.0,
            "second checkbox must stack below first: chk={p_chk:?}, link={p_link:?}"
        );
        assert!(
            p_metro.y > p_link.y + 8.0,
            "second section must stack below checkboxes: link={p_link:?}, metro={p_metro:?}"
        );

        // Verify Export Audio & About body sections also stack vertically
        dialogs.preferences_open = false;
        dialogs.open_export_audio(&project);
        dialogs.about_open = true;
        let mut texts2 = Vec::new();
        for _ in 0..2 {
            let mut raw2 = egui::RawInput::default();
            raw2.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1500.0, 930.0)));
            let mut out2 = ctx.run_ui(raw2, |_| {
                let _ = render_all_dialogs(
                    &ctx,
                    &mut dialogs,
                    &mut project,
                    &mut browser,
                    &audio_host,
                    true,
                );
            });
            texts2.clear();
            for cs in &out2.shapes {
                collect_text_shapes(&cs.shape, &mut texts2);
            }
            out2.textures_delta.clear();
        }

        let exp_src = text_y(&texts2, "Source & Range");
        let exp_dst = text_y(&texts2, "Destination");
        assert!(
            exp_dst.y > exp_src.y + 40.0,
            "Export Audio Destination must stack below Source & Range: src={exp_src:?}, dst={exp_dst:?}"
        );

        let abt_title = text_y(&texts2, "Combine:Forage v");
        let abt_sub = text_y(&texts2, "Clean-room Rust groovebox");
        assert!(
            abt_sub.y > abt_title.y + 8.0,
            "About subtitle must stack below title: title={abt_title:?}, sub={abt_sub:?}"
        );
    }
}
