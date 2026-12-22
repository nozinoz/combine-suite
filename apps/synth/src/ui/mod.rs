//! Top-level Combine:Forage shell (`ForageApp`), layout splitters (`SHL-001..SHL-009`),
//! keyboard shortcuts, and headless screenshot capture.

pub mod arranger;
pub mod browser;
pub mod dialogs;
pub mod header;
pub mod mixer;
pub mod pattern;
pub mod widgets;

use combine_synth::dsp::SynthPatch;
use combine_synth::forage_audio::{enumerate_output_devices_safe, ForageAudioHost};
use combine_synth::model::{
    discover_library_roots, scan_library_roots, BrowserItem, BrowserState, BrowserTab,
    ForageProject, GroupLeftMode, NoteEvent, PatternEditMode, PatternEditorMode, SamplingTab,
    SlotScope, SongViewMode, SOUNDS_PER_GROUP,
};
use combine_synth::sample_bank::{SampleBuffer, ZoneEntry};
use combine_synth::sequencer::{bounce_stem_wav, write_wav_pcm16_stereo, Sequencer};
use combine_synth::sync::{
    export_forage_audiolink_bundle, EhDeckTarget, MasterClockReceiver, SampleClockLock,
    StemChopKind, DEFAULT_STAGE_CLOCK_PORT,
};
use combine_synth::theme::*;
use arranger::{render_slot_strip, render_song_panel, ArrangerAction};
use browser::{render_browser_panel, BrowserAction};
use dialogs::{render_all_dialogs, DialogAction, DialogsState};
use header::{
    render_header_bar, render_menu_bar, take_header_menu_flags, HeaderAction, MainView,
};
use mixer::{render_mixer_and_fx_view, MixerUiState};
use pattern::{render_group_pattern_panel, PatternAction};
use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke, Vec2};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};

pub const BUILD_INFO: &str = concat!(
    "app=combine-synth version=",
    env!("CARGO_PKG_VERSION"),
    " scope=standalone name=Combine:Forage transport=cpal+wav+cscript"
);

#[derive(Default, Debug, PartialEq, Clone)]
pub struct Cli {
    pub build_info: bool,
    pub demo: bool,
    pub tab: Option<String>,
    pub view: Option<String>,
    pub shot_view: Option<String>,
    pub shot_state: Option<String>,
    pub sampling_tab: Option<String>,
    pub pad_matrix: bool,
    pub arranger: bool,
    pub preset: Option<String>,
    pub width: Option<f32>,
    pub height: Option<f32>,
    pub browser: Option<String>,
    pub files_tab: bool,
    pub crate_tab: bool,
    pub screenshot: Option<PathBuf>,
    pub bounce: Option<PathBuf>,
}

pub fn parse_args<I: IntoIterator<Item = String>>(args: I) -> Cli {
    let mut cli = Cli::default();
    let mut it = args.into_iter().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--build-info" => cli.build_info = true,
            "--demo" => cli.demo = true,
            "--tab" => cli.tab = it.next(),
            "--view" => cli.view = it.next(),
            "--shot-view" => cli.shot_view = it.next(),
            "--shot-state" => cli.shot_state = it.next(),
            "--sampling-tab" => cli.sampling_tab = it.next(),
            "--pad-matrix" => cli.pad_matrix = true,
            "--arranger" => cli.arranger = true,
            "--preset" => cli.preset = it.next(),
            "--width" => cli.width = it.next().and_then(|s| s.parse().ok()),
            "--height" => cli.height = it.next().and_then(|s| s.parse().ok()),
            "--browser" => cli.browser = it.next(),
            "--files" => cli.files_tab = true,
            "--crate" => cli.crate_tab = true,
            "--screenshot" => cli.screenshot = it.next().map(PathBuf::from),
            "--bounce" => cli.bounce = it.next().map(PathBuf::from),
            _ => {}
        }
    }
    cli
}

impl Cli {
    pub fn initial_main_view(&self) -> MainView {
        let raw = self
            .shot_view
            .as_deref()
            .or(self.view.as_deref())
            .or(self.tab.as_deref());
        match raw.map(str::to_ascii_lowercase).as_deref() {
            Some("mixer") | Some("mix") | Some("fx") | Some("fxrack") | Some("fx_rack") => {
                MainView::Mixer
            }
            _ => MainView::Workspace,
        }
    }

    pub fn initial_preset(&self) -> WindowPreset {
        match self.preset.as_deref().map(str::to_ascii_lowercase).as_deref() {
            Some("small") => WindowPreset::Small,
            Some("medium") => WindowPreset::Medium,
            _ => WindowPreset::Large,
        }
    }
}

struct ShotState {
    path: PathBuf,
    frames: u32,
    requested: bool,
    done: Arc<AtomicBool>,
}

#[derive(Default, Debug, Clone)]
pub struct AudioSettingsModal {
    pub open: bool,
    pub host_name: String,
    pub devices: Vec<String>,
    pub selected_device: Option<String>,
}

impl AudioSettingsModal {
    pub fn refresh_devices(&mut self, current_device: Option<&str>) {
        let (host_name, devices) = enumerate_output_devices_safe();
        self.host_name = host_name;
        self.devices = devices;
        if self.selected_device.is_none() {
            self.selected_device = current_device
                .map(|s| s.to_string())
                .or_else(|| self.devices.first().cloned());
        }
    }
}

/// Maps QWERTY keyboard keys to Pad indices `0..15` (`Sound 1..16`).
/// When `midi_kb` is `true`, `B`/`N`/`M` also act as pad triggers (`Z..M` bottom row).
pub fn qwerty_pad_for_key(key: egui::Key, midi_kb: bool) -> Option<usize> {
    match key {
        egui::Key::Z => Some(0),
        egui::Key::X => Some(1),
        egui::Key::C => Some(2),
        egui::Key::V => Some(3),
        egui::Key::A => Some(4),
        egui::Key::S => Some(5),
        egui::Key::D => Some(6),
        egui::Key::F => Some(7),
        egui::Key::Q => Some(8),
        egui::Key::W => Some(9),
        egui::Key::E => Some(10),
        egui::Key::R => Some(11),
        egui::Key::Num1 => Some(12),
        egui::Key::Num2 => Some(13),
        egui::Key::Num3 => Some(14),
        egui::Key::Num4 => Some(15),
        egui::Key::B if midi_kb => Some(4),
        egui::Key::N if midi_kb => Some(5),
        egui::Key::M if midi_kb => Some(6),
        _ => None,
    }
}

pub fn workspace_param_area_height(expanded: bool) -> f32 {
    if expanded {
        PARAM_AREA_H_MAX
    } else {
        PARAM_AREA_H_NORMAL
    }
}

/// Computes `(song_h, param_h, pat_h)` for Workspace vertical layout, clamping
/// `song_h` so the bottom Pattern Editor keeps `>= 174 px` even at `631 px` min window height.
pub fn compute_workspace_heights(
    work_h: f32,
    requested_song_h: f32,
    param_expanded: bool,
) -> (f32, f32, f32) {
    const MIN_PATTERN_PANEL_H: f32 = 174.0;
    const SPLITTERS_H: f32 = 6.0;
    let param_h = workspace_param_area_height(param_expanded);
    let max_song_h = (work_h - param_h - SPLITTERS_H - MIN_PATTERN_PANEL_H)
        .max(SONG_PANEL_MIN_H)
        .min(SONG_PANEL_MAX_H);
    let song_h = requested_song_h.clamp(SONG_PANEL_MIN_H, max_song_h);
    let pat_h = (work_h - song_h - param_h - SPLITTERS_H).max(0.0);
    (song_h, param_h, pat_h)
}

fn generate_demo_drumloop_buffer() -> (SampleBuffer, PathBuf) {
    let sr = 44_100u32;
    let total_secs = 2.0f32;
    let frames = (sr as f32 * total_secs) as usize;
    let mut stereo = vec![0.0f32; frames * 2];
    let step_frames = frames / 8;

    // 8 crisp rhythmic hits (kick, hat, snare, hat, kick, perc, snare, hat)
    for hit in 0..8usize {
        let start = hit * step_frames;
        let kind = hit % 4;
        let hit_len = match kind {
            0 => (sr as f32 * 0.22) as usize,
            2 => (sr as f32 * 0.18) as usize,
            _ => (sr as f32 * 0.09) as usize,
        };
        let mut rng: u32 = 0xA511_E9B3u32.wrapping_add(hit as u32 * 7919);
        for i in 0..hit_len.min(frames.saturating_sub(start)) {
            let t = i as f32 / sr as f32;
            let env = (-t * match kind {
                0 => 14.0,
                2 => 18.0,
                _ => 34.0,
            })
            .exp();
            rng ^= rng << 13;
            rng ^= rng >> 17;
            rng ^= rng << 5;
            let noise = (rng as f32 / u32::MAX as f32) * 2.0 - 1.0;
            let sample = match kind {
                0 => {
                    let freq = 52.0 + 110.0 * (-t * 28.0).exp();
                    (t * freq * std::f32::consts::TAU).sin() * env * 0.85
                }
                2 => {
                    let body = (t * 185.0 * std::f32::consts::TAU).sin() * 0.45;
                    (body + noise * 0.55) * env * 0.75
                }
                _ => {
                    let metallic = (t * 5400.0 * std::f32::consts::TAU).sin() * 0.25;
                    (noise * 0.6 + metallic) * env * 0.55
                }
            };
            let idx = (start + i) * 2;
            stereo[idx] = (stereo[idx] + sample * 0.96).clamp(-1.0, 1.0);
            stereo[idx + 1] = (stereo[idx + 1] + sample * 1.0).clamp(-1.0, 1.0);
        }
    }

    let wav_path = std::env::temp_dir().join("forage_demo_drumloop.wav");
    let _ = write_wav_pcm16_stereo(&wav_path, &stereo, sr);
    let buf = SampleBuffer::from_stereo(sr, stereo, &wav_path);
    (buf, wav_path)
}

pub struct ForageApp {
    pub project: ForageProject,
    pub project_path: Option<PathBuf>,
    pub browser: BrowserState,
    pub main_view: MainView,
    pub mixer_ui: MixerUiState,
    pub song_panel_h: f32,
    pub playing: bool,
    pub recording: bool,
    pub audio_host: ForageAudioHost,
    pub clock_receiver: MasterClockReceiver,
    pub audio_modal: AudioSettingsModal,
    pub dialogs: DialogsState,
    pub pad_flash: [f32; SOUNDS_PER_GROUP],
    held_pads: [bool; SOUNDS_PER_GROUP],
    last_bank_drawer_proj: bool,
    last_bank_drawer_browser: bool,
    pub status_note: Option<String>,
    library_rx: Option<mpsc::Receiver<Vec<BrowserItem>>>,
    shot: Option<ShotState>,
    demo_playhead: f32,
}

impl ForageApp {
    pub fn new(ctx: &egui::Context, cli: &Cli) -> Self {
        ctx.set_theme(egui::Theme::Dark);
        let mut style = (*ctx.style_of(egui::Theme::Dark)).clone();
        style.visuals = egui::Visuals::dark();
        style.visuals.panel_fill = BLACK;
        style.visuals.window_fill = SURFACE_01;
        style.spacing.item_spacing = Vec2::ZERO;
        ctx.set_style_of(egui::Theme::Dark, style);

        let mut project = ForageProject::default();
        let mut browser = BrowserState::default();
        if cli.files_tab {
            browser.tab = BrowserTab::Files;
        }
        if cli.crate_tab {
            browser.tab = BrowserTab::Crate;
            browser.refresh_crate_readonly();
        }
        if let Some(b) = cli.browser.as_deref() {
            browser.open = !matches!(b.to_ascii_lowercase().as_str(), "off" | "false" | "0");
        }
        let main_view = cli.initial_main_view();
        if main_view == MainView::Mixer && cli.files_tab {
            browser.tab = BrowserTab::Files;
        }
        let preset = cli.initial_preset();
        let mut song_panel_h = preset.song_panel_height();
        if preset == WindowPreset::Large {
            song_panel_h = 252.0; // Balanced workspace proportion matching Screenshot 1
        }

        let mut audio_host = ForageAudioHost::new(&project);
        let mut dialogs = DialogsState::default();

        if cli.arranger {
            project.data.song_view_mode = SongViewMode::Arranger;
        }
        if cli.pad_matrix {
            project.data.group_left_mode = GroupLeftMode::PadMatrix;
            project.data.pattern_edit_mode = PatternEditMode::PadMatrix;
        }
        if let Some(tab) = cli.sampling_tab.as_deref() {
            project.data.pattern_editor_mode = PatternEditorMode::Sampling;
            project.data.sampling_tab = match tab.to_ascii_lowercase().as_str() {
                "record" => SamplingTab::Record,
                "slice" => SamplingTab::Slice,
                "zone" => SamplingTab::Zone,
                _ => SamplingTab::Edit,
            };
        }
        if let Some(state) = cli.shot_state.as_deref() {
            match state.to_ascii_lowercase().as_str() {
                "arranger" => {
                    project.data.song_view_mode = SongViewMode::Arranger;
                }
                "pad-matrix" | "pad_matrix" | "padmatrix" => {
                    project.data.group_left_mode = GroupLeftMode::PadMatrix;
                    project.data.pattern_edit_mode = PatternEditMode::PadMatrix;
                }
                "param-expanded" | "param_expanded" | "expanded" => {
                    project.data.param_area_expanded = true;
                }
                "sampling" | "sampling-edit" | "sampling_edit" => {
                    project.data.pattern_editor_mode = PatternEditorMode::Sampling;
                    project.data.sampling_tab = SamplingTab::Edit;
                }
                "sampling-record" | "sampling_record" => {
                    project.data.pattern_editor_mode = PatternEditorMode::Sampling;
                    project.data.sampling_tab = SamplingTab::Record;
                }
                "sampling-slice" | "sampling_slice" => {
                    project.data.pattern_editor_mode = PatternEditorMode::Sampling;
                    project.data.sampling_tab = SamplingTab::Slice;
                }
                "sampling-zone" | "sampling_zone" => {
                    project.data.pattern_editor_mode = PatternEditorMode::Sampling;
                    project.data.sampling_tab = SamplingTab::Zone;
                }
                "bank-drawer" | "bank_drawer" | "bankdrawer" => {
                    project.data.bank_drawer_open = true;
                    browser.product_drawer_open = true;
                }
                "preferences" | "prefs" => {
                    dialogs.open_preferences(audio_host.device_name.as_deref());
                }
                "export-audio" | "export_audio" | "export" => {
                    dialogs.open_export_audio(&project);
                }
                "about" => {
                    dialogs.open_about();
                }
                "floating-plugin" | "floating_plugin" | "floating" => {
                    let s_idx = project.data.active_sound_idx;
                    if project.active_group().sounds[s_idx].slots.is_empty() {
                        if let Some(first_with_slot) = project
                            .active_group()
                            .sounds
                            .iter()
                            .position(|s| !s.slots.is_empty())
                        {
                            project.data.active_sound_idx = first_with_slot;
                        }
                    }
                    project.data.slot_scope = SlotScope::Sound;
                    project.data.active_slot_idx = 0;
                    project.data.floating_plugin_slot = Some((SlotScope::Sound, 0));
                }
                _ => {}
            }
        }

        if cli.demo && project.data.pattern_editor_mode == PatternEditorMode::Sampling {
            let (buf, wav_path) = generate_demo_drumloop_buffer();
            let s_idx = project.data.active_sound_idx;
            project.assign_sample_to_sound(s_idx, wav_path.clone(), Some("Demo Drum Loop".into()));
            project.detect_slices_on_active(&buf, 0.65, None);
            project.add_zone_to_active(ZoneEntry {
                sample_path: wav_path.clone(),
                root_note: 48,
                low_note: 36,
                high_note: 59,
                low_vel: 1,
                high_vel: 127,
                ..Default::default()
            });
            project.add_zone_to_active(ZoneEntry {
                sample_path: wav_path,
                root_note: 60,
                low_note: 60,
                high_note: 84,
                low_vel: 1,
                high_vel: 127,
                ..Default::default()
            });
        }

        let mut library_rx = None;
        if !cfg!(test) && cli.screenshot.is_none() {
            let _ = audio_host.start();
            let roots = browser.effective_scan_roots();
            if !roots.is_empty() {
                browser.library_scanning = true;
                let (tx, rx) = mpsc::channel();
                library_rx = Some(rx);
                std::thread::spawn(move || {
                    let items = scan_library_roots(&roots, 5_000, 6);
                    let _ = tx.send(items);
                });
            }
        }
        audio_host.sync_project(&project);

        let last_bank_drawer_proj = project.data.bank_drawer_open;
        let last_bank_drawer_browser = browser.product_drawer_open;

        Self {
            project,
            project_path: None,
            browser,
            main_view,
            mixer_ui: MixerUiState::default(),
            song_panel_h,
            playing: false,
            recording: false,
            audio_host,
            clock_receiver: MasterClockReceiver::new(120.0),
            audio_modal: AudioSettingsModal::default(),
            dialogs,
            pad_flash: [0.0; SOUNDS_PER_GROUP],
            held_pads: [false; SOUNDS_PER_GROUP],
            last_bank_drawer_proj,
            last_bank_drawer_browser,
            status_note: None,
            library_rx,
            shot: cli.screenshot.clone().map(|path| ShotState {
                path,
                frames: 0,
                requested: false,
                done: Arc::new(AtomicBool::new(false)),
            }),
            demo_playhead: 16.0, // Bar 2 beat 1 matching Screenshot 1 playhead
        }
    }

    fn start_background_library_scan(&mut self) {
        self.start_background_library_scan_with_maschine(self.dialogs.include_maschine_library);
    }

    fn start_background_library_scan_with_maschine(&mut self, include_maschine: bool) {
        let env_ov = std::env::var("FORAGE_LIBRARY_PATHS").ok();
        let roots = discover_library_roots(
            Some(&self.browser.library_paths_json),
            env_ov.as_deref(),
            &self.browser.user_folders,
            include_maschine && !cfg!(test),
        );
        self.browser.library_roots = roots.iter().map(|(p, _)| p.clone()).collect();
        self.browser.library_scanning = true;
        let (tx, rx) = mpsc::channel();
        self.library_rx = Some(rx);
        std::thread::spawn(move || {
            let items = scan_library_roots(&roots, 5_000, 6);
            let _ = tx.send(items);
        });
    }

    fn record_pad_notes(&mut self, sound_idx: usize, pitch: u8, velocity: f32) {
        if !(self.playing && self.recording) {
            return;
        }
        let step_q = self.project.data.quantize.step_len();
        let raw_step = self.audio_host.telemetry.playhead_step();
        let total = self.project.active_pattern().total_steps(self.project.data.sig_num) as f32;
        let quantized = ((raw_step / step_q).round() * step_q) % total.max(16.0);
        let vel_u8 = (velocity * 127.0).round().clamp(1.0, 127.0) as u8;
        let expanded = self.project.active_group().sounds[sound_idx]
            .scale_chord
            .expand_midi_notes(pitch);
        self.project.apply_tx("Record Pad Hit", |d| {
            let gi = d.active_group_idx;
            let pi = d.groups[gi].active_pattern_idx;
            let pat = &mut d.groups[gi].patterns[pi];
            for note_pitch in expanded {
                if !pat.notes.iter().any(|n| {
                    n.sound_idx == sound_idx
                        && (n.step - quantized).abs() < 0.1
                        && n.pitch == note_pitch
                }) {
                    pat.notes.push(NoteEvent {
                        sound_idx,
                        step: quantized,
                        len_steps: step_q,
                        pitch: note_pitch,
                        velocity: vel_u8,
                    });
                }
            }
        });
    }

    fn trigger_pad(&mut self, sound_idx: usize, pitch: u8, velocity: f32) {
        let idx = sound_idx.min(SOUNDS_PER_GROUP - 1);
        self.project.data.active_sound_idx = idx;
        self.pad_flash[idx] = 1.0;
        self.audio_host.trigger_sound(idx, pitch, velocity);
        self.record_pad_notes(idx, pitch, velocity);
    }

    fn hold_pad(&mut self, sound_idx: usize, pressed: bool, pitch: u8, velocity: f32) {
        let idx = sound_idx.min(SOUNDS_PER_GROUP - 1);
        self.held_pads[idx] = pressed;
        self.audio_host.set_pad_hold(idx, pressed, pitch, velocity);
        if pressed {
            self.project.data.active_sound_idx = idx;
            self.pad_flash[idx] = 1.0;
            self.record_pad_notes(idx, pitch, velocity);
        }
    }

    fn save_project_dialog(&mut self, save_as: bool) {
        let target = if !save_as {
            self.project_path.clone()
        } else {
            None
        }
        .or_else(|| {
            rfd::FileDialog::new()
                .add_filter("Forage Project", &["forage"])
                .set_file_name("project.forage")
                .save_file()
        });
        if let Some(path) = target {
            match self.project.save_to_file(&path) {
                Ok(()) => {
                    self.project_path = Some(path.clone());
                    self.status_note = Some(format!("Saved {}", path.display()));
                }
                Err(e) => {
                    self.status_note = Some(format!("Save failed: {e}"));
                }
            }
        }
    }

    fn open_project_dialog(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("Forage Project", &["forage", "json"])
            .pick_file()
        {
            match ForageProject::load_from_file(&path) {
                Ok(loaded) => {
                    self.project = loaded;
                    self.project_path = Some(path.clone());
                    self.audio_host.sync_project(&self.project);
                    self.status_note = Some(format!("Opened {}", path.display()));
                }
                Err(e) => {
                    self.status_note = Some(format!("Open failed: {e}"));
                }
            }
        }
    }

    fn export_wav_mixdown_dialog(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("WAV Audio", &["wav"])
            .set_file_name("forage_mixdown.wav")
            .save_file()
        {
            match self.audio_host.bounce_wav(&path, &self.project, 0) {
                Ok(res) => {
                    self.status_note = Some(format!(
                        "Mixed down {} frames @ {} Hz (peak {:.2}) -> {}",
                        res.frames,
                        res.sample_rate,
                        res.peak_abs,
                        res.path.display()
                    ));
                }
                Err(e) => {
                    self.status_note = Some(format!("Mixdown failed: {e}"));
                }
            }
        }
    }

    fn step_screenshot(&mut self, ctx: &egui::Context) {
        let Some(shot) = self.shot.as_mut() else {
            return;
        };
        ctx.request_repaint();
        shot.frames += 1;
        if shot.frames >= 16 && !shot.requested {
            shot.requested = true;
            let path = shot.path.clone();
            let done = shot.done.clone();
            if let Some(parent) = path.parent() {
                if !parent.as_os_str().is_empty() {
                    let _ = std::fs::create_dir_all(parent);
                }
            }
            ctx.request_screenshot(move |img| {
                let [w, h] = img.size;
                let mut bytes = Vec::with_capacity(w * h * 4);
                for c in &img.pixels {
                    bytes.extend_from_slice(&c.to_srgba_unmultiplied());
                }
                if let Some(im) = image::RgbaImage::from_raw(w as u32, h as u32, bytes) {
                    let _ = im.save(&path);
                }
                done.store(true, Ordering::SeqCst);
            });
        }
        if shot.done.load(Ordering::SeqCst) || shot.frames > 300 {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    fn handle_header_action(&mut self, ctx: &egui::Context, action: HeaderAction) {
        match action {
            HeaderAction::None => {}
            HeaderAction::NewProject => {
                self.project = ForageProject::default();
                self.project_path = None;
                self.status_note = Some("New project initialized".into());
            }
            HeaderAction::OpenProject => {
                self.open_project_dialog();
            }
            HeaderAction::SaveProject => {
                self.save_project_dialog(false);
            }
            HeaderAction::SaveProjectAs => {
                self.save_project_dialog(true);
            }
            HeaderAction::ExportWavMixdown => {
                self.export_wav_mixdown_dialog();
            }
            HeaderAction::OpenAudioSettings => {
                self.audio_modal
                    .refresh_devices(self.audio_host.device_name.as_deref());
                self.audio_modal.open = true;
            }
            HeaderAction::LoadDemoKit => {
                self.project.apply_tx("Load Warehouse Kit", |d| {
                    let gi = d.active_group_idx;
                    d.groups[gi].name = "Warehouse Dub Kit".into();
                    d.groups[gi].color_idx = 15;
                    d.bpm = 126.0;
                });
                self.status_note = Some("Loaded Warehouse Dub Kit (126 BPM)".into());
            }
            HeaderAction::ExportAudioLink => {
                let out_dir = std::env::temp_dir().join("combine-forage-audiolink");
                match export_forage_audiolink_bundle(
                    &out_dir,
                    self.project.data.bpm,
                    EhDeckTarget::E,
                    StemChopKind::Drums,
                    self.audio_host.sample_rate,
                ) {
                    Ok((json_p, _cscript_p)) => {
                        self.status_note = Some(format!("Exported AudioLink -> {}", json_p.display()));
                    }
                    Err(e) => {
                        self.status_note = Some(format!("Export failed: {e}"));
                    }
                }
            }
            HeaderAction::Undo => {
                self.project.undo();
            }
            HeaderAction::Redo => {
                self.project.redo();
            }
            HeaderAction::ToggleBrowser => {
                self.browser.open = !self.browser.open;
            }
            HeaderAction::ToggleMixer => {
                self.main_view = match self.main_view {
                    MainView::Workspace => MainView::Mixer,
                    MainView::Mixer => MainView::Workspace,
                };
            }
            HeaderAction::SetPreset(p) => {
                let [w, h] = p.size(self.browser.open);
                self.song_panel_h = p.song_panel_height();
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(Vec2::new(w, h)));
            }
            HeaderAction::ToggleAudio => {
                if self.audio_host.running {
                    self.audio_host.stop();
                } else {
                    let _ = self.audio_host.start();
                }
            }
            HeaderAction::TogglePlay => {
                self.playing = !self.playing;
                self.audio_host.playing = self.playing;
            }
            HeaderAction::Rewind => {
                self.demo_playhead = 0.0;
            }
            HeaderAction::ToggleRecord => {
                self.recording = !self.recording;
            }
            HeaderAction::ToggleLoop => {
                self.project.data.loop_enabled = !self.project.data.loop_enabled;
            }
            HeaderAction::ToggleLink => {
                self.project.data.link_enabled = !self.project.data.link_enabled;
                let _ = self.clock_receiver.set_udp_enabled(
                    self.project.data.link_enabled,
                    &format!("0.0.0.0:{DEFAULT_STAGE_CLOCK_PORT}"),
                );
            }
            HeaderAction::ToggleMetronome => {
                self.project.data.metronome_enabled = !self.project.data.metronome_enabled;
            }
            HeaderAction::ToggleFollow => {
                self.project.data.follow_playhead = !self.project.data.follow_playhead;
            }
            HeaderAction::ToggleMidiKeyboard => {
                self.project.data.midi_keyboard_enabled = !self.project.data.midi_keyboard_enabled;
            }
            HeaderAction::CycleQuantize => {
                let all = combine_synth::model::QuantizeGrid::ALL;
                let idx = all.iter().position(|q| *q == self.project.data.quantize).unwrap_or(4);
                self.project.data.quantize = all[(idx + 1) % all.len()];
            }
        }
    }

    pub fn render_ui(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        if let Some(rx) = &self.library_rx {
            if let Ok(items) = rx.try_recv() {
                self.browser.apply_scanned_items(items);
                self.library_rx = None;
            }
        }

        let dt = ui.input(|i| i.unstable_dt).clamp(0.001, 0.05);
        let mut any_flash = false;
        for f in &mut self.pad_flash {
            if *f > 0.0 {
                *f = (*f - dt * 5.5).max(0.0);
                if *f > 0.005 {
                    any_flash = true;
                }
            }
        }
        if any_flash {
            ctx.request_repaint();
        }

        // Keyboard shortcuts (Space, Ctrl+Z/Y/S/O, B, M, and QWERTY Pad keys with Note Repeat hold)
        if !ctx.egui_wants_keyboard_input() {
            if ui.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::S)) {
                self.save_project_dialog(false);
            } else if ui.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::O)) {
                self.open_project_dialog();
            } else if ui.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::Z)) {
                self.project.undo();
            } else if ui.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::Y)) {
                self.project.redo();
            } else if ui.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::B)) {
                self.browser.open = !self.browser.open;
            } else if ui.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::M)) {
                self.main_view = match self.main_view {
                    MainView::Workspace => MainView::Mixer,
                    MainView::Mixer => MainView::Workspace,
                };
            } else {
                if ui.input(|i| i.key_pressed(egui::Key::Space)) {
                    self.playing = !self.playing;
                    self.audio_host.playing = self.playing;
                }
                let midi_kb = self.project.data.midi_keyboard_enabled;
                if !midi_kb && ui.input(|i| i.key_pressed(egui::Key::B)) {
                    self.browser.open = !self.browser.open;
                }
                if !midi_kb && ui.input(|i| i.key_pressed(egui::Key::M)) {
                    self.main_view = match self.main_view {
                        MainView::Workspace => MainView::Mixer,
                        MainView::Mixer => MainView::Workspace,
                    };
                }
                let pad_events: Vec<(usize, bool)> = ui.input(|i| {
                    let mut out = Vec::new();
                    let mod_blocked = i.modifiers.ctrl || i.modifiers.alt || i.modifiers.command;
                    for ev in &i.events {
                        if let egui::Event::Key {
                            key,
                            pressed,
                            repeat: false,
                            ..
                        } = ev
                        {
                            if *pressed && mod_blocked {
                                continue;
                            }
                            if let Some(pad) = qwerty_pad_for_key(*key, midi_kb) {
                                out.push((pad, *pressed));
                            }
                        }
                    }
                    out
                });
                for (pad_idx, pressed) in pad_events {
                    let pitch = self
                        .project
                        .active_group()
                        .sounds
                        .get(pad_idx)
                        .map(|s| s.base_note)
                        .unwrap_or(36 + pad_idx as u8);
                    if pressed {
                        self.hold_pad(pad_idx, true, pitch, 0.92);
                    } else if self.held_pads[pad_idx] {
                        self.hold_pad(pad_idx, false, pitch, 0.0);
                    }
                }
            }
        } else {
            for pad_idx in 0..SOUNDS_PER_GROUP {
                if self.held_pads[pad_idx] {
                    let pitch = self
                        .project
                        .active_group()
                        .sounds
                        .get(pad_idx)
                        .map(|s| s.base_note)
                        .unwrap_or(36 + pad_idx as u8);
                    self.hold_pad(pad_idx, false, pitch, 0.0);
                }
            }
        }

        // Poll Link / master clock sync if enabled
        let mut active_lock: Option<SampleClockLock> = None;
        if self.project.data.link_enabled {
            if let Some(snap) = self.clock_receiver.poll_sync() {
                self.project.data.bpm = snap.bpm as f32;
                self.playing = snap.playing;
                self.audio_host.playing = snap.playing;
            }
            if self.clock_receiver.packets_received > 0 {
                active_lock = Some(
                    self.clock_receiver
                        .sample_lock(self.audio_host.sample_rate as f64, 16),
                );
            }
        }
        let _ = self.audio_host.poll_error();

        let root_rect = ui.max_rect();
        ui.painter().rect_filled(root_rect, 0.0, BLACK);

        // 1. Top Menu Bar (SHL-009)
        let menu_act = render_menu_bar(
            ui,
            &self.project,
            self.browser.open,
            self.main_view,
            self.status_note.as_deref(),
        );
        self.handle_header_action(ctx, menu_act);

        // 2. Top Header Bar (SHL-006..SHL-008)
        let master_peaks = self.audio_host.telemetry.read_master_peaks();
        let cpu_pct = self.audio_host.telemetry.cpu_percent();
        let link_tip = self.clock_receiver.status_tooltip();
        let hdr_act = render_header_bar(
            ui,
            &mut self.project,
            self.browser.open,
            self.main_view,
            self.playing,
            self.recording,
            self.audio_host.running,
            &link_tip,
            master_peaks,
            cpu_pct,
        );
        self.handle_header_action(ctx, hdr_act);

        let hdr_flags = take_header_menu_flags(ctx);
        if hdr_flags.preferences_requested {
            self.dialogs
                .open_preferences(self.audio_host.device_name.as_deref());
        }
        if hdr_flags.export_dialog_requested {
            self.dialogs.open_export_audio(&self.project);
        }

        // Keep View -> Show Bank Drawer and Browser product drawer state synchronized
        if self.project.data.bank_drawer_open != self.last_bank_drawer_proj {
            self.browser.product_drawer_open = self.project.data.bank_drawer_open;
        } else if self.browser.product_drawer_open != self.last_bank_drawer_browser {
            self.project.data.bank_drawer_open = self.browser.product_drawer_open;
        }
        self.last_bank_drawer_proj = self.project.data.bank_drawer_open;
        self.last_bank_drawer_browser = self.browser.product_drawer_open;

        // 3. Outer 3 px Black Margin Body (SHL-002)
        let body_top = ui.cursor().min.y + OUTER_MARGIN;
        let body_rect = Rect::from_min_max(
            Pos2::new(root_rect.left() + OUTER_MARGIN, body_top),
            Pos2::new(root_rect.right() - OUTER_MARGIN, root_rect.bottom() - OUTER_MARGIN),
        );

        let work_rect = if self.browser.open {
            let brw_rect = Rect::from_min_size(
                body_rect.min,
                Vec2::new(BROWSER_WIDTH, body_rect.height()),
            );
            let brw_act = render_browser_panel(ui, &mut self.browser, brw_rect);
            match brw_act {
                BrowserAction::None => {}
                BrowserAction::PrehearItem => {
                    let s_idx = self.project.data.active_sound_idx;
                    let pitch = self.project.active_sound().base_note;
                    self.audio_host
                        .trigger_sound(s_idx, pitch, 0.85 * self.browser.prehear_volume);
                }
                BrowserAction::PrehearFile(path) => {
                    if let Err(e) = self
                        .audio_host
                        .trigger_prehear(&path, self.browser.prehear_volume)
                    {
                        self.status_note = Some(format!("Prehear failed: {e}"));
                    }
                }
                BrowserAction::StopPrehear => {
                    self.audio_host.stop_prehear();
                }
                BrowserAction::AddLibraryFolder => {
                    if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                        self.browser.add_user_folder(dir.clone());
                        self.status_note = Some(format!("Added folder: {}", dir.display()));
                    }
                }
                BrowserAction::RescanLibrary => {
                    self.start_background_library_scan();
                    self.status_note = Some("Rescanning sample libraries...".into());
                }
                BrowserAction::AssignSampleToSound { path, name } => {
                    let s_idx = self.project.data.active_sound_idx;
                    self.project
                        .assign_sample_to_sound(s_idx, path.clone(), Some(name.clone()));
                    self.audio_host.sync_project(&self.project);
                    let pitch = self.project.active_sound().base_note;
                    self.trigger_pad(s_idx, pitch, 0.9);
                    self.status_note = Some(format!("Assigned {name} -> Sound {}", s_idx + 1));
                }
                BrowserAction::LoadFolderToKit(folder) => {
                    match self.project.load_folder_to_kit(&folder) {
                        Ok(count) => {
                            self.audio_host.sync_project(&self.project);
                            self.status_note = Some(format!(
                                "Loaded {count} samples from {} into Kit (1..16)",
                                folder.display()
                            ));
                        }
                        Err(e) => {
                            self.status_note = Some(e);
                        }
                    }
                }
                BrowserAction::LoadItem(item) => {
                    self.project.apply_tx(format!("Load {}", item.name), |d| {
                        let gi = d.active_group_idx;
                        if let Some(plugin) = item.fx_preset.clone() {
                            let si = d.active_sound_idx;
                            d.groups[gi].sounds[si]
                                .slots
                                .push(combine_synth::model::InsertSlot::new(plugin));
                        } else {
                            d.groups[gi].name = item.name.clone();
                            d.groups[gi].color_idx = item.color_idx;
                            d.bpm = item.kit_bpm;
                        }
                    });
                }
                BrowserAction::AssignCrateTrack(tr) => {
                    let lbl = if tr.title.is_empty() {
                        tr.file_name.clone()
                    } else {
                        tr.title.clone()
                    };
                    self.project.apply_tx(format!("Assign Crate Track {lbl}"), |d| {
                        let gi = d.active_group_idx;
                        let si = d.active_sound_idx;
                        d.groups[gi].sounds[si].name = lbl.clone();
                        if let Some(bpm) = tr.bpm {
                            d.bpm = (bpm as f32).clamp(40.0, 240.0);
                        }
                    });
                    self.status_note = Some(format!("Assigned Crate track: {lbl}"));
                }
            }
            let split_x = brw_rect.right();
            ui.painter()
                .vline(split_x, body_rect.y_range(), Stroke::new(SPLITTER_SIZE, BLACK));
            Rect::from_min_max(Pos2::new(split_x + SPLITTER_SIZE, body_rect.top()), body_rect.max)
        } else {
            body_rect
        };

        let playhead_step = if self.playing && self.audio_host.running {
            self.audio_host.telemetry.playhead_step()
        } else {
            self.demo_playhead
        };

        match self.main_view {
            MainView::Workspace => {
                // Resizable Song/Ideas Panel (ARR-001) + Dynamic Parameter Area (140/192 px) + Group/Pattern Panel (PAT-002..007)
                let (song_h, param_h, _pat_h) = compute_workspace_heights(
                    work_rect.height(),
                    self.song_panel_h,
                    self.project.data.param_area_expanded,
                );
                let max_song_h = (work_rect.height() - param_h - 6.0 - 174.0)
                    .max(SONG_PANEL_MIN_H)
                    .min(SONG_PANEL_MAX_H);
                let song_rect = Rect::from_min_size(work_rect.min, Vec2::new(work_rect.width(), song_h));
                render_song_panel(ui, &mut self.project, song_rect, playhead_step);

                // Resizable 3px splitter below SongPanel
                let sp1_r = Rect::from_min_size(
                    Pos2::new(work_rect.left(), song_rect.bottom()),
                    Vec2::new(work_rect.width(), 3.0),
                );
                let sp1_resp = ui.interact(sp1_r, ui.make_persistent_id("ws_song_split"), Sense::drag());
                if sp1_resp.dragged() {
                    self.song_panel_h = (self.song_panel_h + sp1_resp.drag_delta().y)
                        .clamp(SONG_PANEL_MIN_H, max_song_h);
                }
                ui.painter().rect_filled(sp1_r, 0.0, BLACK);

                let slot_rect = Rect::from_min_size(
                    Pos2::new(work_rect.left(), sp1_r.bottom()),
                    Vec2::new(work_rect.width(), param_h),
                );
                match render_slot_strip(ui, &mut self.project, slot_rect) {
                    ArrangerAction::None => {}
                    ArrangerAction::OpenSlotInMixer(slot_i) => {
                        self.project.data.active_slot_idx = slot_i;
                        self.main_view = MainView::Mixer;
                    }
                }

                let sp2_y = slot_rect.bottom();
                ui.painter().hline(work_rect.x_range(), sp2_y, Stroke::new(3.0, BLACK));

                let pat_rect = Rect::from_min_max(
                    Pos2::new(work_rect.left(), sp2_y + 3.0),
                    work_rect.max,
                );
                match render_group_pattern_panel(
                    ui,
                    &mut self.project,
                    pat_rect,
                    playhead_step,
                    &self.pad_flash,
                ) {
                    PatternAction::None => {}
                    PatternAction::TriggerSound(s_idx, pitch) => {
                        self.trigger_pad(s_idx, pitch, 0.9);
                    }
                }
            }
            MainView::Mixer => {
                render_mixer_and_fx_view(
                    ui,
                    &mut self.project,
                    &mut self.mixer_ui,
                    &self.audio_host.telemetry,
                    work_rect,
                );
            }
        }

        // Sync Browser drawer back if toggled interactively inside render_browser_panel
        if self.browser.product_drawer_open != self.last_bank_drawer_browser {
            self.project.data.bank_drawer_open = self.browser.product_drawer_open;
            self.last_bank_drawer_proj = self.project.data.bank_drawer_open;
            self.last_bank_drawer_browser = self.browser.product_drawer_open;
        }

        match render_all_dialogs(
            ctx,
            &mut self.dialogs,
            &mut self.project,
            &mut self.browser,
            &self.audio_host,
            self.main_view == MainView::Workspace,
        ) {
            DialogAction::None => {}
            DialogAction::RestartAudio(sel) => {
                match self.audio_host.start_with_device(sel.as_deref()) {
                    Ok(()) => {
                        self.status_note = Some(format!(
                            "Audio started: {}",
                            self.audio_host
                                .device_name
                                .as_deref()
                                .unwrap_or("Default")
                        ));
                    }
                    Err(e) => {
                        self.status_note = Some(format!("Audio start failed: {e}"));
                    }
                }
            }
            DialogAction::StopAudio => {
                self.audio_host.stop();
            }
            DialogAction::RescanLibrary { include_maschine } => {
                self.start_background_library_scan_with_maschine(include_maschine);
                self.status_note = Some("Rescanning sample libraries...".into());
            }
            DialogAction::StatusNote(note) => {
                self.status_note = Some(note);
            }
        }

        self.render_audio_settings_modal(ctx);

        self.audio_host.sync_project_with_clock(&self.project, active_lock);
        if self.playing {
            ctx.request_repaint();
        }
    }

    fn render_audio_settings_modal(&mut self, ctx: &egui::Context) {
        if !self.audio_modal.open {
            return;
        }
        let mut open = self.audio_modal.open;
        egui::Window::new("Audio & MIDI Settings")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .fixed_size([430.0, 330.0])
            .show(ctx, |ui| {
                ui.label(
                    egui::RichText::new(format!(
                        "Audio Host: {}   |   Rate: {} Hz   |   Status: {}",
                        self.audio_modal.host_name,
                        self.audio_host.sample_rate,
                        if self.audio_host.running { "Running" } else { "Stopped" }
                    ))
                    .size(12.0)
                    .color(CONTENT_HIGH),
                );
                if let Some(cur) = &self.audio_host.device_name {
                    ui.label(
                        egui::RichText::new(format!("Active Output: {cur}"))
                            .size(11.0)
                            .color(SEMANTIC_GREEN),
                    );
                }
                if let Some(err) = &self.audio_host.last_error {
                    ui.label(egui::RichText::new(err).size(11.0).color(SEMANTIC_RED));
                }
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new("Output Devices (WASAPI / Default Host)")
                        .size(11.5)
                        .color(CONTENT_MED),
                );
                egui::Frame::new()
                    .fill(SURFACE_00)
                    .stroke(Stroke::new(1.0, BORDER_LOW))
                    .inner_margin(6.0)
                    .show(ui, |ui| {
                        egui::ScrollArea::vertical()
                            .max_height(130.0)
                            .show(ui, |ui| {
                                if self.audio_modal.devices.is_empty() {
                                    ui.label(
                                        egui::RichText::new("No output devices reported.")
                                            .color(CONTENT_SUB),
                                    );
                                }
                                for dev in &self.audio_modal.devices {
                                    let sel = self.audio_modal.selected_device.as_deref()
                                        == Some(dev.as_str());
                                    if ui.selectable_label(sel, dev).clicked() {
                                        self.audio_modal.selected_device = Some(dev.clone());
                                    }
                                }
                            });
                    });
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("Refresh Devices").clicked() {
                        self.audio_modal
                            .refresh_devices(self.audio_host.device_name.as_deref());
                    }
                    if ui.button("Apply & Restart Audio").clicked() {
                        let sel = self.audio_modal.selected_device.clone();
                        match self.audio_host.start_with_device(sel.as_deref()) {
                            Ok(()) => {
                                self.status_note = Some(format!(
                                    "Audio started: {}",
                                    self.audio_host
                                        .device_name
                                        .as_deref()
                                        .unwrap_or("Default")
                                ));
                            }
                            Err(e) => {
                                self.status_note = Some(format!("Audio start failed: {e}"));
                            }
                        }
                    }
                    if ui.button("Stop Audio").clicked() {
                        self.audio_host.stop();
                    }
                });
                ui.separator();
                ui.label(
                    egui::RichText::new("QWERTY Pad Triggers (Sound 1..16)")
                        .size(11.5)
                        .color(CONTENT_HIGH),
                );
                ui.label(
                    egui::RichText::new(
                        "Pads 1-4: Z X C V  |  5-8: A S D F  |  9-12: Q W E R  |  13-16: 1 2 3 4\nEnable MIDI Keyboard icon in header to also map B/N/M (Z..M row).",
                    )
                    .size(10.5)
                    .color(Color32::from_rgb(0xA8, 0xA8, 0xA8)),
                );
            });
        self.audio_modal.open = open;
    }
}

impl eframe::App for ForageApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.step_screenshot(&ctx);
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(BLACK).inner_margin(0))
            .show(ui, |ui| {
                let ctx = ui.ctx().clone();
                self.render_ui(&ctx, ui);
            });
    }
}

pub fn run_cli_app() -> eframe::Result<()> {
    let cli = parse_args(std::env::args());
    if cli.build_info {
        println!("{BUILD_INFO}");
        return Ok(());
    }
    if let Some(wav_path) = cli.bounce.as_ref() {
        let patch = SynthPatch::demo_bass();
        let seq = Sequencer::demo_acid_bass();
        match bounce_stem_wav(wav_path, &patch, &seq, 48_000, 2) {
            Ok(res) => {
                println!(
                    "Bounced {} frames @ {} Hz (peak {:.3}) to {}",
                    res.frames,
                    res.sample_rate,
                    res.peak_abs,
                    res.path.display()
                );
                return Ok(());
            }
            Err(e) => {
                eprintln!("Bounce failed: {e}");
                std::process::exit(1);
            }
        }
    }

    let browser_open = cli
        .browser
        .as_deref()
        .map(|b| !matches!(b.to_ascii_lowercase().as_str(), "off" | "false" | "0"))
        .unwrap_or(true);
    let [preset_w, preset_h] = cli.initial_preset().size(browser_open);
    let init_w = cli.width.unwrap_or(preset_w).max(MIN_WINDOW_WIDTH);
    let init_h = cli.height.unwrap_or(preset_h).max(MIN_WINDOW_HEIGHT);

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Combine : Forage")
            .with_inner_size([init_w, init_h])
            .with_min_inner_size([MIN_WINDOW_WIDTH, MIN_WINDOW_HEIGHT]),
        ..Default::default()
    };
    eframe::run_native(
        "Combine : Forage",
        options,
        Box::new(move |cc| Ok(Box::new(ForageApp::new(&cc.egui_ctx, &cli)))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_parses_build_info_demo_view_preset_bounce_and_screenshot() {
        let c = parse_args([
            "synth.exe".into(),
            "--demo".into(),
            "--view".into(),
            "mixer".into(),
            "--preset".into(),
            "medium".into(),
            "--files".into(),
            "--screenshot".into(),
            "forage.png".into(),
            "--bounce".into(),
            "stem.wav".into(),
        ]);
        assert!(!c.build_info);
        assert!(c.demo);
        assert_eq!(c.initial_main_view(), MainView::Mixer);
        assert_eq!(c.initial_preset(), WindowPreset::Medium);
        assert!(c.files_tab);
        assert_eq!(c.screenshot, Some(PathBuf::from("forage.png")));
        assert_eq!(c.bounce, Some(PathBuf::from("stem.wav")));
        assert!(parse_args(["synth.exe".into(), "--build-info".into()]).build_info);

        let c_shot = parse_args([
            "synth.exe".into(),
            "--shot-view".into(),
            "workspace".into(),
        ]);
        assert_eq!(c_shot.initial_main_view(), MainView::Workspace);
    }

    #[test]
    fn forage_crate_tab_renders_headless_without_touching_c_crate_library() {
        let ctx = egui::Context::default();
        let cli = Cli {
            demo: true,
            crate_tab: true,
            ..Default::default()
        };
        let mut app = ForageApp::new(&ctx, &cli);
        app.browser.crate_db_path = std::env::temp_dir().join("nonexistent-scratch-crate.db");
        app.browser.refresh_crate_readonly();
        let mut raw = egui::RawInput::default();
        raw.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1500.0, 930.0)));
        let mut out = ctx.run_ui(raw, |ui| {
            app.render_ui(&ctx, ui);
        });
        out.textures_delta.clear();
        assert_eq!(app.browser.tab, BrowserTab::Crate);
    }

    #[test]
    fn build_info_reports_version_and_app() {
        assert!(BUILD_INFO.starts_with("app=combine-synth version="));
    }

    #[test]
    fn forage_ui_renders_workspace_and_mixer_headless_without_panics() {
        for (view_arg, expected_view) in [
            ("workspace", MainView::Workspace),
            ("mixer", MainView::Mixer),
        ] {
            let ctx = egui::Context::default();
            let cli = Cli {
                demo: true,
                view: Some(view_arg.into()),
                files_tab: expected_view == MainView::Mixer,
                ..Default::default()
            };
            let mut app = ForageApp::new(&ctx, &cli);
            assert_eq!(app.main_view, expected_view);
            let mut raw = egui::RawInput::default();
            raw.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1500.0, 930.0)));
            let mut out = ctx.run_ui(raw, |ui| {
                app.render_ui(&ctx, ui);
            });
            out.textures_delta.clear();
            let _ = combine_synth::model::SlotScope::Sound;
            let _ = combine_synth::model::SlotPlugin::Eq(Default::default());
        }
    }

    #[test]
    fn qwerty_pad_mapping_and_audio_settings_modal_render_cleanly() {
        assert_eq!(qwerty_pad_for_key(egui::Key::Z, false), Some(0));
        assert_eq!(qwerty_pad_for_key(egui::Key::V, false), Some(3));
        assert_eq!(qwerty_pad_for_key(egui::Key::A, false), Some(4));
        assert_eq!(qwerty_pad_for_key(egui::Key::Num4, false), Some(15));
        assert_eq!(qwerty_pad_for_key(egui::Key::M, false), None);
        assert_eq!(qwerty_pad_for_key(egui::Key::M, true), Some(6));
        assert_eq!(qwerty_pad_for_key(egui::Key::B, true), Some(4));

        let ctx = egui::Context::default();
        let cli = Cli {
            demo: true,
            screenshot: Some(PathBuf::from("headless_dummy.png")),
            ..Default::default()
        };
        let mut app = ForageApp::new(&ctx, &cli);
        app.audio_modal.open = true;
        app.audio_modal.host_name = "WASAPI".into();
        app.audio_modal.devices = vec!["Speakers (Realtek Audio)".into()];
        let mut raw = egui::RawInput::default();
        raw.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1500.0, 930.0)));
        let mut out = ctx.run_ui(raw, |ui| {
            app.render_ui(&ctx, ui);
        });
        out.textures_delta.clear();
        assert!(app.audio_modal.open);
    }

    #[test]
    fn cli_shot_states_and_dynamic_parameter_area_heights_work() {
        let c_arr = parse_args(["synth.exe".into(), "--shot-state".into(), "arranger".into()]);
        assert_eq!(c_arr.shot_state.as_deref(), Some("arranger"));
        let c_mtx = parse_args(["synth.exe".into(), "--pad-matrix".into()]);
        assert!(c_mtx.pad_matrix);
        let c_samp = parse_args([
            "synth.exe".into(),
            "--demo".into(),
            "--shot-state".into(),
            "sampling-slice".into(),
        ]);
        assert_eq!(c_samp.shot_state.as_deref(), Some("sampling-slice"));

        // Verify 140px normal / 192px expanded Parameter Area and >=174px Pattern Editor at 631px min height
        let work_h_631 = 631.0 - MENU_BAR_HEIGHT - 35.0 - OUTER_MARGIN * 2.0;
        let (_s1, p1, pat1) = compute_workspace_heights(work_h_631, 252.0, false);
        assert_eq!(p1, PARAM_AREA_H_NORMAL);
        assert!(pat1 >= 174.0, "pat1={pat1}");
        let (_s2, p2, pat2) = compute_workspace_heights(work_h_631, 252.0, true);
        assert_eq!(p2, PARAM_AREA_H_MAX);
        assert!(pat2 >= 174.0, "pat2={pat2}");

        // Headless verification of all --shot-state variants
        for state in [
            "arranger",
            "pad-matrix",
            "sampling-slice",
            "sampling-zone",
            "bank-drawer",
            "preferences",
            "export-audio",
            "floating-plugin",
        ] {
            let ctx = egui::Context::default();
            let cli = Cli {
                demo: true,
                shot_state: Some(state.into()),
                screenshot: Some(PathBuf::from("headless_shot.png")),
                ..Default::default()
            };
            let mut app = ForageApp::new(&ctx, &cli);
            let mut raw = egui::RawInput::default();
            raw.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1500.0, 930.0)));
            let mut out = ctx.run_ui(raw, |ui| {
                app.render_ui(&ctx, ui);
            });
            out.textures_delta.clear();

            match state {
                "arranger" => assert_eq!(app.project.data.song_view_mode, SongViewMode::Arranger),
                "pad-matrix" => assert_eq!(app.project.data.group_left_mode, GroupLeftMode::PadMatrix),
                "sampling-slice" => {
                    assert_eq!(app.project.data.pattern_editor_mode, PatternEditorMode::Sampling);
                    assert_eq!(app.project.data.sampling_tab, SamplingTab::Slice);
                    assert!(app.project.active_sound().sample_path.is_some());
                    assert!(!app.project.active_sound().active_slices.is_empty());
                }
                "sampling-zone" => {
                    assert_eq!(app.project.data.pattern_editor_mode, PatternEditorMode::Sampling);
                    assert_eq!(app.project.data.sampling_tab, SamplingTab::Zone);
                    assert!(!app.project.active_sound().zones.zones.is_empty());
                }
                "bank-drawer" => {
                    assert!(app.project.data.bank_drawer_open);
                    assert!(app.browser.product_drawer_open);
                }
                "preferences" => assert!(app.dialogs.preferences_open),
                "export-audio" => assert!(app.dialogs.export_audio_open),
                "floating-plugin" => assert!(app.project.data.floating_plugin_slot.is_some()),
                _ => {}
            }
        }
    }
}
