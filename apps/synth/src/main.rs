//! Combine Synthesizer — standalone polyphonic subtractive + 2-op FM synth & 16-pad Drum/Synth Groovebox (V2-096 / V2-097 / V2-122).

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use combine_engine::clean_dsp::svf_lp_hp;
use combine_synth::audio::{AudioCommand, EngineMode, GroovePatternParams, SynthAudioEngine};
use combine_synth::dsp::{
    self, midi_note_name, PatchParams, SynthPatch, Waveform, MAX_VOICES,
};
use combine_synth::groovebox::{
    bounce_groovebox_wav, default_pad_kit, render_groovebox_to_samples, ChordVoicing,
    CscriptSummary, GroovePadSpec, GrooveboxPattern, CORE_DRUM_LANES, NUM_PADS,
};
use combine_synth::presets::{SynthPresetBank, SynthPresetEntry};
use combine_synth::sequencer::{
    bounce_stem_wav, render_pattern_to_samples, Sequencer, SynthProject, NUM_STEPS,
};
use combine_synth::sync::{
    AudioLinkPresetBank, EhDeckTarget, MasterClockReceiver, StemChopKind,
    DEFAULT_STAGE_CLOCK_PORT,
};
use eframe::egui::{self, Color32, Pos2, Rect, RichText, Stroke, StrokeKind, Vec2};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

const BUILD_INFO: &str = concat!(
    "app=combine-synth version=",
    env!("CARGO_PKG_VERSION"),
    " scope=standalone transport=cpal+wav+cscript"
);

const BG: Color32 = Color32::from_rgb(0x0C, 0x0E, 0x14);
const PANEL: Color32 = Color32::from_rgb(0x13, 0x17, 0x20);
const PANEL_RAISE: Color32 = Color32::from_rgb(0x1A, 0x20, 0x2C);
const LINE: Color32 = Color32::from_rgb(0x25, 0x2C, 0x3A);
const TEXT: Color32 = Color32::from_rgb(0xEA, 0xEE, 0xF5);
const MUTED: Color32 = Color32::from_rgb(0x8D, 0x97, 0xAA);
const ACCENT: Color32 = Color32::from_rgb(0x4E, 0x9A, 0xF1);
const OK_TEXT: Color32 = Color32::from_rgb(0x5B, 0xDF, 0x9A);
const WARN: Color32 = Color32::from_rgb(0xE3, 0xA2, 0x4A);
const CYAN: Color32 = Color32::from_rgb(0x38, 0xBD, 0xF8);
const CORAL: Color32 = Color32::from_rgb(0xF8, 0x71, 0x71);
const PURPLE: Color32 = Color32::from_rgb(0xA7, 0x8B, 0xFA);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum UiTab {
    Groovebox,
    SynthMod,
    Cscript,
}

impl UiTab {
    const ALL: [(Self, &'static str); 3] = [
        (Self::Groovebox, "Groovebox"),
        (Self::SynthMod, "Synth & Mod"),
        (Self::Cscript, "Cue Script"),
    ];

    fn from_cli(raw: Option<&str>) -> Self {
        match raw.map(str::to_ascii_lowercase).as_deref() {
            Some("poly") | Some("polysynth") | Some("synth") | Some("synthmod")
            | Some("synth-mod") | Some("synth_mod") => Self::SynthMod,
            Some("cscript") | Some(".cscript") | Some("cuescript") | Some("cue-script")
            | Some("cue_script") => Self::Cscript,
            _ => Self::Groovebox,
        }
    }
}

#[derive(Default, Debug, PartialEq)]
struct Cli {
    build_info: bool,
    demo: bool,
    tab: Option<String>,
    screenshot: Option<PathBuf>,
    bounce: Option<PathBuf>,
}

fn parse_args<I: IntoIterator<Item = String>>(args: I) -> Cli {
    let mut cli = Cli::default();
    let mut it = args.into_iter().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--build-info" => cli.build_info = true,
            "--demo" => cli.demo = true,
            "--tab" => cli.tab = it.next(),
            "--screenshot" => cli.screenshot = it.next().map(PathBuf::from),
            "--bounce" => cli.bounce = it.next().map(PathBuf::from),
            _ => {}
        }
    }
    cli
}

struct ShotState {
    path: PathBuf,
    frames: u32,
    requested: bool,
    done: Arc<AtomicBool>,
}

struct SynthApp {
    tab: UiTab,
    link_enabled: bool,
    clock_receiver: MasterClockReceiver,
    target_deck: EhDeckTarget,
    stem_chop: StemChopKind,
    patch: SynthPatch,
    seq: Sequencer,
    groove_pattern: GrooveboxPattern,
    groove_pads: Vec<GroovePadSpec>,
    groove_running: bool,
    groove_step: usize,
    selected_pad: usize,
    selected_gb_step: usize,
    pad_flash: [f32; NUM_PADS],
    cscript_text: String,
    cscript_dirty: bool,
    cscript_parse: Result<(GrooveboxPattern, CscriptSummary), String>,
    bank: SynthPresetBank,
    audio: SynthAudioEngine,
    preview_scope: Vec<f32>,
    groove_scope: Vec<f32>,
    active_voices_display: usize,
    selected_step: usize,
    held_note: Option<u8>,
    status: Option<String>,
    shot: Option<ShotState>,
}

impl SynthApp {
    fn new(ctx: &egui::Context, cli: &Cli) -> Self {
        let mut visuals = egui::Visuals::dark();
        visuals.panel_fill = BG;
        visuals.window_fill = PANEL;
        visuals.extreme_bg_color = BG;
        ctx.set_visuals(visuals);

        let tab = UiTab::from_cli(cli.tab.as_deref());

        let patch = SynthPatch::demo_bass();
        let mut seq = Sequencer::demo_acid_bass();
        let groove_pattern = GrooveboxPattern::warehouse_techno();
        let groove_pads = default_pad_kit();
        let mut groove_step = 0usize;
        let groove_running = true;
        let pad_flash = [0.0f32; NUM_PADS];

        if cli.demo {
            seq.current_step = 4;
            groove_step = 4;
        }

        let mut audio = SynthAudioEngine::new(patch.clone(), seq.clone());
        audio.staging_state.mode = match tab {
            UiTab::Groovebox | UiTab::Cscript => EngineMode::Groovebox,
            UiTab::SynthMod => EngineMode::PolySynth,
        };
        audio.staging_state.groovebox.pattern = groove_pattern.clone();
        audio.staging_state.groovebox.pads = groove_pads.clone();
        audio.staging_state.groovebox.running = groove_running;
        audio.staging_state.groovebox.current_step = groove_step;

        let preview_samples = render_pattern_to_samples(&patch, &seq, 48_000, 1);
        let preview_scope = extract_scope_slice(&preview_samples, 256);

        let groove_samples = render_groovebox_to_samples(&patch, &groove_pattern, 48_000, 1);
        let groove_scope = extract_scope_slice(&groove_samples, 256);
        let cscript_text = groove_pattern.to_cscript();
        let cscript_parse = GrooveboxPattern::from_cscript(&cscript_text);

        Self {
            tab,
            link_enabled: false,
            clock_receiver: MasterClockReceiver::new(groove_pattern.bpm as f64),
            target_deck: EhDeckTarget::E,
            stem_chop: StemChopKind::Vocals,
            patch,
            seq,
            groove_pattern,
            groove_pads,
            groove_running,
            groove_step,
            selected_pad: 0,
            selected_gb_step: 4,
            pad_flash,
            cscript_text,
            cscript_dirty: false,
            cscript_parse,
            bank: SynthPresetBank::default_bank(),
            audio,
            preview_scope,
            groove_scope,
            active_voices_display: 0,
            selected_step: 4,
            held_note: None,
            status: Some(if cli.demo {
                match tab {
                    UiTab::Groovebox => {
                        "Groovebox ready: Warehouse Techno 126 · 16 pads & 16-step poly/drum sequencer".into()
                    }
                    UiTab::SynthMod => {
                        "Synth & Mod ready: Acid FM Bass · 2-op FM, SVF filter & modulation matrix".into()
                    }
                    UiTab::Cscript => {
                        "Cue Script ready: Trellis/DECKS pattern script editor & live preview".into()
                    }
                }
            } else {
                "Ready · Groovebox, Synth & Mod, and Cue Script views".into()
            }),
            shot: cli.screenshot.clone().map(|path| ShotState {
                path,
                frames: 0,
                requested: false,
                done: Arc::new(AtomicBool::new(false)),
            }),
        }
    }

    fn refresh_cscript_from_pattern(&mut self) {
        self.cscript_text = self.groove_pattern.to_cscript();
        self.cscript_dirty = false;
        self.cscript_parse = GrooveboxPattern::from_cscript(&self.cscript_text);
    }

    fn sync_audio_state(&mut self) {
        let mode = match self.tab {
            UiTab::Groovebox | UiTab::Cscript => EngineMode::Groovebox,
            UiTab::SynthMod => EngineMode::PolySynth,
        };
        self.audio.send_command(AudioCommand::SetMode(mode));
        self.audio
            .send_command(AudioCommand::SetPatch(PatchParams::from(&self.patch)));
        self.audio.send_command(AudioCommand::SetSequencer {
            bpm: self.seq.bpm,
            gate: self.seq.gate,
            running: self.seq.running,
            steps: self.seq.steps,
        });
        self.audio.send_command(AudioCommand::SetGroovebox {
            running: self.groove_running,
            pattern: GroovePatternParams::from(&self.groove_pattern),
        });
        self.audio.set_pads(&self.groove_pads);

        if self.audio.running {
            self.active_voices_display = self
                .audio
                .bridge
                .active_voices
                .load(Ordering::Relaxed);
            let step = self.audio.bridge.current_step.load(Ordering::Relaxed);
            match self.tab {
                UiTab::Groovebox | UiTab::Cscript => {
                    self.audio.bridge.read_scope_into(&mut self.groove_scope);
                    self.groove_step = step;
                    self.audio.bridge.read_pad_flash(&mut self.pad_flash);
                }
                UiTab::SynthMod => {
                    self.audio.bridge.read_scope_into(&mut self.preview_scope);
                    self.seq.current_step = step;
                }
            }
        } else {
            self.active_voices_display = 0;
        }
    }

    fn refresh_offline_scopes(&mut self) {
        if !self.audio.running {
            match self.tab {
                UiTab::SynthMod => {
                    let s = render_pattern_to_samples(&self.patch, &self.seq, 48_000, 1);
                    self.preview_scope = extract_scope_slice(&s, 256);
                }
                UiTab::Groovebox | UiTab::Cscript => {
                    let s = render_groovebox_to_samples(
                        &self.patch,
                        &self.groove_pattern,
                        48_000,
                        1,
                    );
                    self.groove_scope = extract_scope_slice(&s, 256);
                }
            }
        }
    }

    fn trigger_note_on(&mut self, note: u8) {
        self.audio
            .send_command(AudioCommand::NoteOn { note, velocity: 0.92 });
        if self.audio.running {
            self.active_voices_display = self.audio.bridge.active_voices.load(Ordering::Relaxed);
        }
        self.held_note = Some(note);
        self.status = Some(format!(
            "Note On: {} (MIDI {note}) · {:.1} Hz",
            midi_note_name(note),
            dsp::midi_to_hz(note)
        ));
    }

    fn trigger_note_off(&mut self, note: u8) {
        self.audio.send_command(AudioCommand::NoteOff { note });
        if self.audio.running {
            self.active_voices_display = self.audio.bridge.active_voices.load(Ordering::Relaxed);
        }
        if self.held_note == Some(note) {
            self.held_note = None;
        }
    }

    fn trigger_groove_pad(&mut self, pad_idx: usize) {
        self.selected_pad = pad_idx;
        if self.audio.running {
            self.pad_flash[pad_idx] = 1.0;
        }
        self.audio.set_pads(&self.groove_pads);
        self.audio.send_command(AudioCommand::TriggerPad {
            pad_idx,
            velocity: 0.92,
            accent: false,
        });
        if self.audio.running {
            self.active_voices_display = self.audio.bridge.active_voices.load(Ordering::Relaxed);
        }
        if let Some(spec) = self.groove_pads.get(pad_idx) {
            self.status = Some(format!(
                "Pad {:02}: {} [{}] · {:.0} Hz",
                pad_idx + 1,
                spec.name,
                spec.kind.badge(),
                spec.base_hz
            ));
        }
    }

    fn pattern_json_path() -> PathBuf {
        std::env::temp_dir().join("combine-synth-groovebox-pattern.json")
    }

    fn pattern_cscript_path() -> PathBuf {
        std::env::temp_dir().join("combine-synth-groovebox.cscript")
    }

    fn step_screenshot(&mut self, ctx: &egui::Context) {
        let Some(shot) = self.shot.as_mut() else {
            return;
        };
        ctx.request_repaint();
        shot.frames += 1;
        if shot.frames >= 20 && !shot.requested {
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
}

fn extract_scope_slice(stereo: &[f32], len: usize) -> Vec<f32> {
    let total_frames = stereo.len() / 2;
    if total_frames == 0 {
        return vec![0.0; len];
    }
    let start = (total_frames / 16).min(total_frames.saturating_sub(len));
    let mut out = Vec::with_capacity(len);
    for i in 0..len {
        let f = (start + i * 2).min(total_frames - 1);
        out.push(0.5 * (stereo[f * 2] + stereo[f * 2 + 1]));
    }
    out
}

impl SynthApp {
    fn is_transport_running(&self) -> bool {
        match self.tab {
            UiTab::Groovebox | UiTab::Cscript => self.groove_running,
            UiTab::SynthMod => self.seq.running,
        }
    }

    fn active_bpm_mut(&mut self) -> &mut f32 {
        match self.tab {
            UiTab::Groovebox | UiTab::Cscript => &mut self.groove_pattern.bpm,
            UiTab::SynthMod => &mut self.seq.bpm,
        }
    }

    fn active_bpm(&self) -> f32 {
        match self.tab {
            UiTab::Groovebox | UiTab::Cscript => self.groove_pattern.bpm,
            UiTab::SynthMod => self.seq.bpm,
        }
    }

    fn render_ui(&mut self, ui: &mut egui::Ui) {
        if let Some(err) = self.audio.poll_stream_error() {
            self.active_voices_display = 0;
            self.status = Some(err);
        }
        let mut dirty_dsp = false;
        if self.clock_receiver.enabled {
            if let Some(snap) = self.clock_receiver.poll_udp() {
                let lock = self.clock_receiver.sample_lock(self.audio.sample_rate as f64, NUM_STEPS);
                self.groove_pattern.bpm = lock.bpm as f32;
                self.seq.bpm = lock.bpm as f32;
                self.groove_running = lock.playing;
                self.seq.running = lock.playing;
                self.groove_step = lock.step_idx;
                self.seq.current_step = lock.step_idx;
                self.audio.send_command(AudioCommand::SyncToLock(lock));
                self.status = Some(format!(
                    "Master Clock ({}) → Deck {} · {:.1} BPM · beat {:.2} · err {:.2} ms",
                    snap.source,
                    self.target_deck.letter(),
                    lock.bpm,
                    snap.beat,
                    lock.phase_error_ms
                ));
                dirty_dsp = true;
            }
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(BG).inner_margin(12))
            .show(ui, |ui| {
                dirty_dsp |= self.render_top_bar(ui);
                ui.add_space(6.0);

                match self.tab {
                    UiTab::Groovebox => {
                        dirty_dsp |= self.render_groovebox_tab(ui);
                    }
                    UiTab::SynthMod => {
                        dirty_dsp |= self.render_synth_mod_tab(ui);
                    }
                    UiTab::Cscript => {
                        dirty_dsp |= self.render_cscript_tab(ui);
                    }
                }

                ui.add_space(6.0);
                self.render_footer_bar(ui);
            });

        if dirty_dsp {
            self.sync_audio_state();
            self.refresh_offline_scopes();
        } else if self.audio.running {
            self.sync_audio_state();
        }
    }

    fn render_top_bar(&mut self, ui: &mut egui::Ui) -> bool {
        let mut dirty = false;
        egui::Frame::new()
            .fill(PANEL)
            .stroke(Stroke::new(1.0, LINE))
            .corner_radius(7.0)
            .inner_margin(egui::Margin::symmetric(10, 6))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    // Brand
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new("Combine : Synth")
                                .size(17.0)
                                .color(TEXT)
                                .strong(),
                        );
                        ui.label(
                            RichText::new(format!(
                                "v{} · {}",
                                env!("CARGO_PKG_VERSION"),
                                self.patch.name
                            ))
                            .size(10.5)
                            .color(MUTED),
                        );
                    });

                    ui.add_space(12.0);

                    // 3 clear Vital-style view tabs
                    egui::Frame::new()
                        .fill(BG)
                        .stroke(Stroke::new(1.0, LINE))
                        .corner_radius(6.0)
                        .inner_margin(3)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 3.0;
                                for (t, lbl) in UiTab::ALL {
                                    let active = self.tab == t;
                                    let btn = egui::Button::new(
                                        RichText::new(lbl)
                                            .size(12.0)
                                            .strong()
                                            .color(if active { BG } else { TEXT }),
                                    )
                                    .fill(if active { WARN } else { Color32::TRANSPARENT })
                                    .corner_radius(4.0)
                                    .min_size(Vec2::new(96.0, 26.0));
                                    if ui.add(btn).clicked() && self.tab != t {
                                        self.tab = t;
                                        if t == UiTab::Cscript && !self.cscript_dirty {
                                            self.refresh_cscript_from_pattern();
                                        }
                                        dirty = true;
                                        self.status = Some(format!("View: {lbl}"));
                                    }
                                }
                            });
                        });

                    // Compact Transport Strip (right-aligned, internal L->R order)
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        egui::Frame::new()
                            .fill(BG)
                            .stroke(Stroke::new(1.0, LINE))
                            .corner_radius(6.0)
                            .inner_margin(egui::Margin::symmetric(8, 4))
                            .show(ui, |ui| {
                                ui.with_layout(
                                    egui::Layout::left_to_right(egui::Align::Center),
                                    |ui| {
                                        ui.spacing_mut().item_spacing.x = 6.0;

                                        // Play & Stop (distinct state: Play green when playing, Stop neutral)
                                        let running = self.is_transport_running();
                                        let play_btn = egui::Button::new(
                                            RichText::new("▶ Play")
                                                .size(11.5)
                                                .strong()
                                                .color(if running { BG } else { TEXT }),
                                        )
                                        .fill(if running { OK_TEXT } else { PANEL_RAISE })
                                        .corner_radius(4.0)
                                        .min_size(Vec2::new(58.0, 24.0));
                                        if ui.add(play_btn).clicked() && !running {
                                            if self.link_enabled {
                                                self.groove_running = true;
                                                self.seq.running = true;
                                            } else {
                                                match self.tab {
                                                    UiTab::Groovebox | UiTab::Cscript => {
                                                        self.groove_running = true;
                                                    }
                                                    UiTab::SynthMod => {
                                                        self.seq.running = true;
                                                    }
                                                }
                                            }
                                            dirty = true;
                                        }

                                        let stop_btn = egui::Button::new(
                                            RichText::new("■ Stop")
                                                .size(11.5)
                                                .strong()
                                                .color(if !running { TEXT } else { MUTED }),
                                        )
                                        .fill(PANEL_RAISE)
                                        .stroke(Stroke::new(1.0, LINE))
                                        .corner_radius(4.0)
                                        .min_size(Vec2::new(58.0, 24.0));
                                        if ui.add(stop_btn).clicked() && running {
                                            if self.link_enabled {
                                                self.groove_running = false;
                                                self.seq.running = false;
                                            } else {
                                                match self.tab {
                                                    UiTab::Groovebox | UiTab::Cscript => {
                                                        self.groove_running = false;
                                                    }
                                                    UiTab::SynthMod => {
                                                        self.seq.running = false;
                                                    }
                                                }
                                            }
                                            dirty = true;
                                        }

                                        ui.separator();

                                        // BPM
                                        ui.label(RichText::new("BPM").size(11.0).color(MUTED));
                                        let link_on = self.link_enabled;
                                        let bpm_resp = ui.add(
                                            egui::DragValue::new(self.active_bpm_mut())
                                                .range(40.0..=240.0)
                                                .speed(0.4)
                                                .fixed_decimals(1),
                                        );
                                        if bpm_resp.changed() {
                                            if link_on {
                                                let b = self.active_bpm();
                                                self.groove_pattern.bpm = b;
                                                self.seq.bpm = b;
                                            }
                                            dirty = true;
                                        }

                                        ui.separator();

                                        // E F G H Deck Routing (L->R matching Console/Trellis)
                                        for deck in EhDeckTarget::ALL {
                                            let sel = self.target_deck == deck;
                                            if ui
                                                .selectable_label(
                                                    sel,
                                                    RichText::new(deck.letter().to_string()).size(10.5),
                                                )
                                                .clicked()
                                            {
                                                self.target_deck = deck;
                                            }
                                        }

                                        // Master Clock Sync Receiver (CLNK / combine-link -> E-H)
                                        let sync_on = self.clock_receiver.enabled;
                                        let sync_btn = egui::Button::new(
                                            RichText::new(if sync_on { "Sync RX" } else { "Sync" })
                                                .size(11.0)
                                                .strong()
                                                .color(if sync_on { BG } else { MUTED }),
                                        )
                                        .fill(if sync_on { OK_TEXT } else { PANEL_RAISE })
                                        .corner_radius(4.0)
                                        .min_size(Vec2::new(56.0, 22.0));
                                        if ui
                                            .add(sync_btn)
                                            .on_hover_text("Toggle master-clock beat/phase UDP receiver (CLNK port 20808)")
                                            .clicked()
                                        {
                                            let next = !sync_on;
                                            let addr = format!("0.0.0.0:{DEFAULT_STAGE_CLOCK_PORT}");
                                            match self.clock_receiver.set_udp_enabled(next, &addr) {
                                                Ok(()) => {
                                                    self.status = Some(if next {
                                                        format!("Master Clock RX listening on {addr} → Deck {}", self.target_deck.letter())
                                                    } else {
                                                        "Master Clock RX stopped".into()
                                                    });
                                                }
                                                Err(e) => {
                                                    if next && self.clock_receiver.set_udp_enabled(true, "127.0.0.1:0").is_ok() {
                                                        self.status = Some(
                                                            "LAN Sync offline (UDP 20808 in use) — local preview only".into(),
                                                        );
                                                    } else {
                                                        self.status = Some(format!("Clock RX error: {e}"));
                                                    }
                                                }
                                            }
                                        }

                                        // Link
                                        let link_btn = egui::Button::new(
                                            RichText::new("Link")
                                                .size(11.0)
                                                .strong()
                                                .color(if self.link_enabled { BG } else { MUTED }),
                                        )
                                        .fill(if self.link_enabled { CYAN } else { PANEL_RAISE })
                                        .corner_radius(4.0)
                                        .min_size(Vec2::new(46.0, 22.0));
                                        if ui
                                            .add(link_btn)
                                            .on_hover_text(
                                                "Link Groovebox & Poly Synth BPM + Transport",
                                            )
                                            .clicked()
                                        {
                                            self.link_enabled = !self.link_enabled;
                                            if self.link_enabled {
                                                let b = self.active_bpm();
                                                let r = self.is_transport_running();
                                                self.groove_pattern.bpm = b;
                                                self.seq.bpm = b;
                                                self.groove_running = r;
                                                self.seq.running = r;
                                                dirty = true;
                                                self.status = Some(format!(
                                                    "Link ON · Groovebox & Poly Synth locked @ {b:.1} BPM"
                                                ));
                                            } else {
                                                self.status =
                                                    Some("Link OFF · independent transport".into());
                                            }
                                        }

                                        ui.separator();

                                        ui.label(RichText::new("Swing").size(11.0).color(MUTED));
                                        let mut swing_pct = self.groove_pattern.swing * 100.0;
                                        if ui
                                            .add(
                                                egui::DragValue::new(&mut swing_pct)
                                                    .range(0.0..=75.0)
                                                    .speed(0.5)
                                                    .suffix("%")
                                                    .fixed_decimals(0),
                                            )
                                            .changed()
                                        {
                                            self.groove_pattern.swing =
                                                (swing_pct / 100.0).clamp(0.0, 0.75);
                                            if self.tab == UiTab::Cscript && !self.cscript_dirty {
                                                self.refresh_cscript_from_pattern();
                                            }
                                            dirty = true;
                                        }
                                    },
                                );
                            });
                    });
                });
            });
        dirty
    }

    fn render_footer_bar(&mut self, ui: &mut egui::Ui) {
        egui::Frame::new()
            .fill(PANEL)
            .stroke(Stroke::new(1.0, LINE))
            .corner_radius(6.0)
            .inner_margin(egui::Margin::symmetric(10, 4))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if let Some(ref st) = self.status {
                        let st_col = if self.audio.last_error.is_some() && !self.audio.running {
                            CORAL
                        } else {
                            CYAN
                        };
                        ui.label(RichText::new(st).size(11.0).color(st_col));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("Bounce WAV").size(11.0).color(TEXT),
                                )
                                .fill(ACCENT)
                                .corner_radius(4.0),
                            )
                            .clicked()
                        {
                            let out = std::env::temp_dir().join("combine-synth-stem.wav");
                            let bounce_res = match self.tab {
                                UiTab::Groovebox | UiTab::Cscript => bounce_groovebox_wav(
                                    &out,
                                    &self.patch,
                                    &self.groove_pattern,
                                    48_000,
                                    2,
                                ),
                                UiTab::SynthMod => {
                                    bounce_stem_wav(&out, &self.patch, &self.seq, 48_000, 2)
                                }
                            };
                            self.status = match bounce_res {
                                Ok(res) => Some(format!(
                                    "Bounced 2-bar stem ({} frames @ {} Hz, peak {:.2}) → {}",
                                    res.frames,
                                    res.sample_rate,
                                    res.peak_abs,
                                    res.path.display()
                                )),
                                Err(e) => Some(e),
                            };
                        }

                        if ui
                            .add(egui::Button::new(RichText::new("Panic").size(11.0)))
                            .clicked()
                        {
                            self.audio.send_command(AudioCommand::AllNotesOff);
                            self.active_voices_display = 0;
                            self.status = Some("All notes off".into());
                        }

                        let (audio_lbl, audio_fill, audio_text) = if self.audio.running {
                            ("Audio: Live", OK_TEXT, BG)
                        } else if self.audio.last_error.is_some() {
                            ("Audio: Error", CORAL, BG)
                        } else {
                            ("Audio: Off", PANEL_RAISE, TEXT)
                        };
                        let audio_btn = egui::Button::new(
                            RichText::new(audio_lbl).size(11.0).color(audio_text),
                        )
                        .fill(audio_fill);
                        let mut audio_resp = ui.add(audio_btn);
                        if let Some(ref err) = self.audio.last_error {
                            audio_resp = audio_resp.on_hover_text(err);
                        }
                        if audio_resp.clicked() {
                            if self.audio.running {
                                self.audio.stop();
                                self.active_voices_display = 0;
                                self.status = Some("Live audio stopped".into());
                            } else {
                                match self.audio.start() {
                                    Ok(()) => {
                                        self.status = Some(format!(
                                            "Audio live: {} @ {} Hz",
                                            self.audio.device_name.as_deref().unwrap_or("Output"),
                                            self.audio.sample_rate
                                        ));
                                    }
                                    Err(e) => self.status = Some(format!("Audio error: {e}")),
                                }
                            }
                        }

                        ui.separator();
                        let bpm_disp = self.active_bpm();
                        let (voice_txt, voice_col) = if self.audio.running {
                            (
                                format!(
                                    "Voices: {}/{} · {} · {:.1} BPM",
                                    self.active_voices_display,
                                    MAX_VOICES,
                                    self.patch.carrier_wave.label(),
                                    bpm_disp
                                ),
                                OK_TEXT,
                            )
                        } else if self.audio.last_error.is_some() {
                            (
                                format!(
                                    "Audio Error · {} · {:.1} BPM",
                                    self.patch.carrier_wave.label(),
                                    bpm_disp
                                ),
                                CORAL,
                            )
                        } else {
                            (
                                format!(
                                    "Idle / Ready · {} · {:.1} BPM",
                                    self.patch.carrier_wave.label(),
                                    bpm_disp
                                ),
                                MUTED,
                            )
                        };
                        ui.label(
                            RichText::new(voice_txt)
                                .monospace()
                                .size(11.0)
                                .color(voice_col),
                        );
                    });
                });
            });
    }

    fn render_groovebox_tab(&mut self, ui: &mut egui::Ui) -> bool {
        let mut dirty = false;

        // Top section: 16-Pad Matrix (left) + Clock/Inspector/Scope/.cscript (right)
        ui.columns(2, |cols| {
            // Left: 4x4 16-Pad Drum & Synth Matrix
            panel_card(&mut cols[0], "16-PAD DRUM & SYNTH MATRIX", 292.0, |ui| {
                let gap = 6.0;
                let avail_w = ui.available_width();
                let pad_w = ((avail_w - gap * 3.0) / 4.0).max(76.0);
                let pad_h = 56.0;

                // Render 4 rows x 4 cols (top row pads 13..16, bottom row pads 01..04 like hardware MPC/Maschine)
                for row_rev in 0..4 {
                    let row = 3 - row_rev;
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        for col in 0..4 {
                            let pad_idx = row * 4 + col;
                            let is_sel = self.selected_pad == pad_idx;
                            let flash = self.pad_flash[pad_idx];
                            let spec = &self.groove_pads[pad_idx];

                            let base_accent = match spec.kind {
                                combine_synth::groovebox::PadVoiceKind::Kick
                                | combine_synth::groovebox::PadVoiceKind::Snare
                                | combine_synth::groovebox::PadVoiceKind::Clap => WARN,
                                combine_synth::groovebox::PadVoiceKind::ClosedHat
                                | combine_synth::groovebox::PadVoiceKind::OpenHat
                                | combine_synth::groovebox::PadVoiceKind::Perc => CYAN,
                                combine_synth::groovebox::PadVoiceKind::SynthNote
                                | combine_synth::groovebox::PadVoiceKind::SynthChord => PURPLE,
                            };

                            let step_active_here =
                                self.groove_pattern.pad_steps[pad_idx][self.groove_step % NUM_STEPS].active;
                            let fill = if flash > 0.25 {
                                base_accent.gamma_multiply(0.38)
                            } else if is_sel {
                                PANEL_RAISE
                            } else {
                                BG
                            };
                            let border_col = if is_sel {
                                base_accent
                            } else {
                                LINE
                            };

                            let (rect, resp) = ui.allocate_exact_size(
                                Vec2::new(pad_w, pad_h),
                                egui::Sense::click(),
                            );
                            let painter = ui.painter_at(rect);
                            painter.rect_filled(rect, 5.0, fill);
                            painter.rect_stroke(
                                rect,
                                5.0,
                                Stroke::new(if is_sel { 2.0 } else { 1.0 }, border_col),
                                StrokeKind::Inside,
                            );
                            if step_active_here {
                                painter.circle_filled(
                                    Pos2::new(rect.right() - 8.0, rect.bottom() - 9.0),
                                    2.5,
                                    OK_TEXT.gamma_multiply(0.75),
                                );
                            }
                            // Left color stripe
                            painter.rect_filled(
                                Rect::from_min_size(
                                    rect.min + Vec2::new(3.0, 4.0),
                                    Vec2::new(3.0, rect.height() - 8.0),
                                ),
                                1.5,
                                base_accent,
                            );

                            let top_left = Pos2::new(rect.left() + 10.0, rect.top() + 5.0);
                            let choke_txt = match spec.choke_group {
                                Some(g) => format!("{:02} · C{g}", pad_idx + 1),
                                None => format!("{:02}", pad_idx + 1),
                            };
                            painter.text(
                                top_left,
                                egui::Align2::LEFT_TOP,
                                choke_txt,
                                egui::FontId::monospace(9.5),
                                MUTED,
                            );
                            painter.text(
                                Pos2::new(rect.right() - 6.0, rect.top() + 5.0),
                                egui::Align2::RIGHT_TOP,
                                spec.kind.badge(),
                                egui::FontId::monospace(9.5),
                                base_accent,
                            );
                            painter.text(
                                Pos2::new(rect.left() + 10.0, rect.bottom() - 7.0),
                                egui::Align2::LEFT_BOTTOM,
                                &spec.name,
                                egui::FontId::proportional(11.5),
                                TEXT,
                            );

                            if resp.clicked() {
                                self.trigger_groove_pad(pad_idx);
                                dirty = true;
                            }
                        }
                    });
                    if row_rev < 3 {
                        ui.add_space(5.0);
                    }
                }
            });

            // Right: Clean Engine Inspector + Interactive ADSR/Filter Visualizer + Scope
            panel_card(&mut cols[1], "ENGINE INSPECTOR & ENVELOPE", 292.0, |ui| {
                // Pattern Presets + Reset + JSON persistence
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Pattern:").size(11.0).color(MUTED));
                    for (lbl, pat) in [
                        ("Techno 126", GrooveboxPattern::warehouse_techno()),
                        ("House 122", GrooveboxPattern::deep_house_swing()),
                        ("Electro 132", GrooveboxPattern::broken_electro()),
                    ] {
                        let active = self.groove_pattern.name == pat.name;
                        if ui.selectable_label(active, lbl).clicked() {
                            self.groove_pattern = pat;
                            if self.link_enabled {
                                self.seq.bpm = self.groove_pattern.bpm;
                            }
                            if !self.cscript_dirty {
                                self.refresh_cscript_from_pattern();
                            }
                            dirty = true;
                            self.status = Some(format!("Loaded pattern: {}", self.groove_pattern.name));
                        }
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("Load").on_hover_text("Load Pattern JSON").clicked() {
                            let p = Self::pattern_json_path();
                            match GrooveboxPattern::load_json(&p) {
                                Ok(pat) => {
                                    self.groove_pattern = pat;
                                    if !self.cscript_dirty {
                                        self.refresh_cscript_from_pattern();
                                    }
                                    dirty = true;
                                    self.status = Some(format!(
                                        "Loaded pattern '{}' <- {}",
                                        self.groove_pattern.name,
                                        p.display()
                                    ));
                                }
                                Err(e) => {
                                    self.status = Some(format!(
                                        "No saved pattern at {} ({e})",
                                        p.display()
                                    ));
                                }
                            }
                        }
                        if ui.small_button("Save").on_hover_text("Save Pattern JSON").clicked() {
                            let p = Self::pattern_json_path();
                            self.status = match self.groove_pattern.save_json(&p) {
                                Ok(()) => Some(format!(
                                    "Saved pattern '{}' -> {}",
                                    self.groove_pattern.name,
                                    p.display()
                                )),
                                Err(e) => Some(e),
                            };
                        }
                        if ui.small_button("Reset").clicked() {
                            self.groove_step = 0;
                            self.audio.send_command(AudioCommand::ResetGroovebox);
                        }
                    });
                });

                ui.add_space(2.0);
                // Synth Patch chips + Filter Cutoff summary
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Synth:").size(11.0).color(MUTED));
                    for (lbl, p) in [
                        ("Acid", SynthPatch::demo_bass()),
                        ("Bell", SynthPatch::fm_bell()),
                        ("Pad", SynthPatch::warm_pad()),
                        ("Lead", SynthPatch::acid_lead()),
                    ] {
                        if ui.selectable_label(self.patch.name == p.name, lbl).clicked() {
                            self.patch = p;
                            dirty = true;
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!(
                                "Cutoff {:.0} Hz · Q {:.1} · Env +{:.0} Hz",
                                self.patch.filter_cutoff_hz,
                                self.patch.filter_resonance_q,
                                self.patch.filter_env_hz
                            ))
                            .monospace()
                            .size(10.0)
                            .color(MUTED),
                        );
                    });
                });

                ui.add_space(4.0);
                ui.separator();
                ui.add_space(4.0);

                // Two-part inspector: Pad DSP (left) + Selected Poly Synth Step (right)
                ui.columns(2, |ins| {
                    let pad = &mut self.groove_pads[self.selected_pad];
                    ins[0].label(
                        RichText::new(format!("PAD {:02}: {}", pad.index + 1, pad.name))
                            .size(11.0)
                            .color(WARN)
                            .strong(),
                    );
                    dirty |= slider_row_unit(&mut ins[0], "Tune", &mut pad.base_hz, 35.0..=10_000.0, 0, " Hz");
                    dirty |= slider_row_unit(&mut ins[0], "Decay", &mut pad.decay_s, 0.02..=0.80, 2, " s");
                    dirty |= slider_row(&mut ins[0], "Tone", &mut pad.tone, 0.0..=1.0, 2);
                    dirty |= slider_row(&mut ins[0], "Gain", &mut pad.gain, 0.0..=1.2, 2);

                    let st_idx = self.selected_gb_step % NUM_STEPS;
                    let syn_st = &mut self.groove_pattern.synth_lane[st_idx];
                    ins[1].label(
                        RichText::new(format!(
                            "POLY STEP {:02} ({} · {})",
                            st_idx + 1,
                            midi_note_name(syn_st.root_note),
                            syn_st.voicing.label()
                        ))
                        .size(11.0)
                        .color(PURPLE)
                        .strong(),
                    );
                    ins[1].horizontal(|ui| {
                        dirty |= ui.checkbox(&mut syn_st.active, "Active").changed();
                        dirty |= ui.checkbox(&mut syn_st.accent, "Accent").changed();
                        let mut note_i = syn_st.root_note as i32;
                        if ui
                            .add(
                                egui::DragValue::new(&mut note_i)
                                    .range(24..=84)
                                    .prefix("Root ")
                                    .custom_formatter(|n, _| {
                                        let midi = n.round().clamp(0.0, 127.0) as u8;
                                        format!("{midi} ({})", midi_note_name(midi))
                                    }),
                            )
                            .on_hover_text("Root MIDI note and pitch name (e.g. 36 = C2)")
                            .changed()
                        {
                            syn_st.root_note = note_i.clamp(24, 84) as u8;
                            dirty = true;
                        }
                    });
                    ins[1].horizontal(|ui| {
                        for v in ChordVoicing::ALL {
                            if ui
                                .selectable_label(syn_st.voicing == v, v.label())
                                .clicked()
                            {
                                syn_st.voicing = v;
                                dirty = true;
                            }
                        }
                    });
                    dirty |= slider_row(&mut ins[1], "Velocity", &mut syn_st.velocity, 0.1..=1.0, 2);
                    dirty |= slider_row(&mut ins[1], "Gate", &mut syn_st.gate, 0.1..=0.95, 2);
                });

                ui.add_space(6.0);
                // Interactive ADSR / Filter Envelope Visualizer + Live Scope (no raw .cscript text)
                ui.columns(2, |bot| {
                    dirty |= draw_interactive_adsr_filter(&mut bot[0], &mut self.patch, 78.0);
                    let (scope_r, _) = bot[1].allocate_exact_size(
                        Vec2::new(bot[1].available_width(), 78.0),
                        egui::Sense::hover(),
                    );
                    draw_scope(&bot[1].painter_at(scope_r), scope_r, &self.groove_scope);
                });
            });
        });

        ui.add_space(8.0);

        // Bottom section: 16-Step Multi-Lane Pattern Sequencer (6 Drum Lanes + Poly Synth Lane)
        panel_card(
            ui,
            "16-STEP PATTERN SEQUENCER (6 SYNTHESIZED DRUMS + POLY SYNTH CHORD/BASS LANE)",
            262.0,
            |ui| {
                let label_w = 92.0;
                let gap = 4.0;
                let step_w = ((ui.available_width() - label_w - gap * 16.0) / 16.0).max(34.0);

                // Step header numbers
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    ui.allocate_ui(Vec2::new(label_w, 18.0), |ui| {
                        ui.label(RichText::new("LANE / STEP").size(10.0).color(MUTED).strong());
                    });
                    for idx in 0..NUM_STEPS {
                        let is_play = self.groove_step % NUM_STEPS == idx;
                        let is_sel = self.selected_gb_step % NUM_STEPS == idx;
                        let col = if is_play {
                            WARN
                        } else if is_sel {
                            ACCENT
                        } else if idx % 4 == 0 {
                            TEXT
                        } else {
                            MUTED
                        };
                        let btn = egui::Button::new(
                            RichText::new(format!("{:02}", idx + 1))
                                .monospace()
                                .size(10.5)
                                .color(col),
                        )
                        .fill(if is_sel { PANEL_RAISE } else { Color32::TRANSPARENT })
                        .stroke(Stroke::new(
                            1.0,
                            if is_play { WARN } else { Color32::TRANSPARENT },
                        ))
                        .min_size(Vec2::new(step_w, 18.0));
                        if ui.add(btn).clicked() {
                            self.selected_gb_step = idx;
                        }
                    }
                });
                ui.add_space(3.0);

                // 6 Core Drum Lanes
                for &(pad_idx, lane_name) in &CORE_DRUM_LANES {
                    let lane_color = match pad_idx {
                        0 | 2 | 3 => WARN,
                        _ => CYAN,
                    };
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        ui.allocate_ui(Vec2::new(label_w, 24.0), |ui| {
                            if ui
                                .selectable_label(
                                    self.selected_pad == pad_idx,
                                    RichText::new(lane_name)
                                        .monospace()
                                        .size(10.5)
                                        .color(lane_color)
                                        .strong(),
                                )
                                .clicked()
                            {
                                self.trigger_groove_pad(pad_idx);
                                dirty = true;
                            }
                        });
                        for idx in 0..NUM_STEPS {
                            let is_play = self.groove_step % NUM_STEPS == idx;
                            let is_sel = self.selected_gb_step % NUM_STEPS == idx;
                            let st = &mut self.groove_pattern.pad_steps[pad_idx][idx];
                            let fill = if st.active && is_play {
                                lane_color.gamma_multiply(0.55)
                            } else if st.active {
                                lane_color.gamma_multiply(0.24)
                            } else if idx % 4 == 0 {
                                PANEL_RAISE
                            } else {
                                BG
                            };
                            let stroke_col = if is_play {
                                WARN
                            } else if st.accent && st.active {
                                CORAL
                            } else if is_sel {
                                ACCENT
                            } else {
                                LINE
                            };

                            let (rect, resp) = ui.allocate_exact_size(
                                Vec2::new(step_w, 24.0),
                                egui::Sense::click(),
                            );
                            let painter = ui.painter_at(rect);
                            painter.rect_filled(rect, 3.0, fill);
                            painter.rect_stroke(
                                rect,
                                3.0,
                                Stroke::new(if is_play || is_sel { 1.4 } else { 1.0 }, stroke_col),
                                StrokeKind::Inside,
                            );
                            if st.active {
                                let bar_h = (rect.height() - 6.0) * st.velocity.clamp(0.15, 1.0);
                                let bar_rect = Rect::from_min_max(
                                    Pos2::new(rect.left() + 4.0, rect.bottom() - 3.0 - bar_h),
                                    Pos2::new(rect.right() - 4.0, rect.bottom() - 3.0),
                                );
                                painter.rect_filled(
                                    bar_rect,
                                    1.5,
                                    if st.accent { CORAL } else { lane_color },
                                );
                            }

                            if resp.secondary_clicked()
                                || (resp.clicked() && ui.input(|i| i.modifiers.shift))
                            {
                                st.accent = !st.accent;
                                if st.accent {
                                    st.active = true;
                                }
                                self.selected_gb_step = idx;
                                self.selected_pad = pad_idx;
                                dirty = true;
                            } else if resp.clicked() {
                                st.active = !st.active;
                                self.selected_gb_step = idx;
                                self.selected_pad = pad_idx;
                                dirty = true;
                            }
                        }
                    });
                    ui.add_space(2.0);
                }

                // Poly Synth Chord/Bass Lane
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    ui.allocate_ui(Vec2::new(label_w, 28.0), |ui| {
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 0.0;
                            ui.label(
                                RichText::new("POLY SYNTH")
                                    .monospace()
                                    .size(10.0)
                                    .color(PURPLE)
                                    .strong(),
                            );
                            ui.label(
                                RichText::new("+ = chord")
                                    .size(9.0)
                                    .color(MUTED),
                            );
                        });
                    });
                    for idx in 0..NUM_STEPS {
                        let is_play = self.groove_step % NUM_STEPS == idx;
                        let is_sel = self.selected_gb_step % NUM_STEPS == idx;
                        let st = &mut self.groove_pattern.synth_lane[idx];
                        let fill = if st.active && is_play {
                            PURPLE.gamma_multiply(0.55)
                        } else if st.active {
                            PURPLE.gamma_multiply(0.24)
                        } else if idx % 4 == 0 {
                            PANEL_RAISE
                        } else {
                            BG
                        };
                        let stroke_col = if is_play {
                            WARN
                        } else if st.accent && st.active {
                            CORAL
                        } else if is_sel {
                            ACCENT
                        } else {
                            LINE
                        };

                        let (rect, resp) = ui.allocate_exact_size(
                            Vec2::new(step_w, 28.0),
                            egui::Sense::click(),
                        );
                        let painter = ui.painter_at(rect);
                        painter.rect_filled(rect, 3.0, fill);
                        painter.rect_stroke(
                            rect,
                            3.0,
                            Stroke::new(if is_play || is_sel { 1.5 } else { 1.0 }, stroke_col),
                            StrokeKind::Inside,
                        );
                        let label = if st.active {
                            format!(
                                "{}{}",
                                midi_note_name(st.root_note),
                                if st.voicing == ChordVoicing::Bass {
                                    ""
                                } else {
                                    "+"
                                }
                            )
                        } else {
                            "--".to_string()
                        };
                        painter.text(
                            rect.center(),
                            egui::Align2::CENTER_CENTER,
                            label,
                            egui::FontId::monospace(9.5),
                            if st.active { TEXT } else { MUTED },
                        );
                        let resp = resp.on_hover_text(if st.active {
                            format!(
                                "Step {:02}: {} · {} (+ indicates chord voicing)",
                                idx + 1,
                                midi_note_name(st.root_note),
                                st.voicing.label()
                            )
                        } else {
                            format!("Step {:02}: inactive (click to toggle)", idx + 1)
                        });

                        if resp.secondary_clicked()
                            || (resp.clicked() && ui.input(|i| i.modifiers.shift))
                        {
                            st.accent = !st.accent;
                            if st.accent {
                                st.active = true;
                            }
                            self.selected_gb_step = idx;
                            dirty = true;
                        } else if resp.clicked() {
                            st.active = !st.active;
                            self.selected_gb_step = idx;
                            dirty = true;
                        }
                    }
                });
            },
        );

        dirty
    }

    fn render_synth_mod_tab(&mut self, ui: &mut egui::Ui) -> bool {
        let mut dirty_dsp = false;

        // Preset & Patch Export strip
        ui.horizontal(|ui| {
            ui.label(RichText::new("Presets:").size(11.5).color(MUTED));
            for (label, patch, seq_opt) in [
                (
                    "Acid FM Bass",
                    SynthPatch::demo_bass(),
                    Some(Sequencer::demo_acid_bass()),
                ),
                (
                    "2-Op Crystal Bell",
                    SynthPatch::fm_bell(),
                    Some(Sequencer::fm_arp()),
                ),
                ("Warm Poly Pad", SynthPatch::warm_pad(), None),
                ("Square Lead", SynthPatch::acid_lead(), None),
            ] {
                let active = self.patch.name == patch.name;
                if ui.selectable_label(active, label).clicked() {
                    self.patch = patch;
                    if let Some(s) = seq_opt {
                        self.seq.steps = s.steps;
                        self.seq.bpm = s.bpm;
                        self.seq.gate = s.gate;
                        if self.link_enabled {
                            self.groove_pattern.bpm = s.bpm;
                        }
                    }
                    dirty_dsp = true;
                    self.status = Some(format!("Loaded preset: {label}"));
                }
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("Export Bank JSON").clicked() {
                    let mut bank = self.bank.clone();
                    let slug = self.patch.name.to_ascii_lowercase().replace(' ', "-");
                    bank.upsert(SynthPresetEntry {
                        id: slug,
                        category: "User".into(),
                        patch: self.patch.clone(),
                        sequencer: Some(self.seq.clone()),
                    });
                    let out = std::env::temp_dir().join("combine-synth-bank.json");
                    self.status = match bank.save_json(&out) {
                        Ok(()) => Some(format!(
                            "Saved preset bank ({} presets) -> {}",
                            bank.presets.len(),
                            out.display()
                        )),
                        Err(e) => Some(e),
                    };
                    self.bank = bank;
                }
                if ui.small_button("Export Patch JSON").clicked() {
                    let proj = SynthProject {
                        schema: "combine.synth.v1".into(),
                        patch: self.patch.clone(),
                        sequencer: self.seq.clone(),
                    };
                    let out = std::env::temp_dir().join("combine-synth-patch.json");
                    self.status = match serde_json::to_string_pretty(&proj)
                        .map_err(|e| e.to_string())
                        .and_then(|s| std::fs::write(&out, s).map_err(|e| e.to_string()))
                    {
                        Ok(()) => Some(format!("Saved patch JSON -> {}", out.display())),
                        Err(e) => Some(e),
                    };
                }
                if ui.small_button("Reset Seq").clicked() {
                    self.seq.current_step = 0;
                    self.audio.send_command(AudioCommand::ResetSequencer);
                }
            });
        });
        ui.add_space(6.0);

        // Row 1: 3 spacious Synthesis Cards (Oscillator + 2-Op FM | SVF Filter | ADSR Envelope)
        ui.columns(3, |cols| {
            panel_card(&mut cols[0], "OSCILLATOR & 2-OP FM", 232.0, |ui| {
                ui.label(RichText::new("Carrier Wave").size(11.0).color(MUTED));
                ui.horizontal(|ui| {
                    for w in Waveform::ALL {
                        if ui
                            .selectable_label(self.patch.carrier_wave == w, w.label())
                            .clicked()
                        {
                            self.patch.carrier_wave = w;
                            dirty_dsp = true;
                        }
                    }
                });
                ui.add_space(4.0);
                ui.label(RichText::new("FM Modulator Wave").size(11.0).color(MUTED));
                ui.horizontal(|ui| {
                    for w in Waveform::ALL {
                        if ui
                            .selectable_label(self.patch.mod_wave == w, w.label())
                            .clicked()
                        {
                            self.patch.mod_wave = w;
                            dirty_dsp = true;
                        }
                    }
                });
                ui.add_space(6.0);
                dirty_dsp |= slider_row_unit(ui, "FM Ratio", &mut self.patch.fm_ratio, 0.25..=8.0, 2, "x");
                dirty_dsp |= slider_row_unit(ui, "FM Depth", &mut self.patch.fm_index, 0.0..=6.0, 2, " rad");
                dirty_dsp |= slider_row(&mut *ui, "Sub Osc", &mut self.patch.sub_mix, 0.0..=1.0, 2);
                dirty_dsp |= slider_row_unit(
                    ui,
                    "Detune",
                    &mut self.patch.detune_cents,
                    -50.0..=50.0,
                    1,
                    " ct",
                );
                dirty_dsp |= slider_row(ui, "Out Gain", &mut self.patch.master_gain, 0.0..=1.0, 2);
            });

            panel_card(&mut cols[1], "SVF LOW-PASS FILTER (clean_dsp)", 232.0, |ui| {
                dirty_dsp |= slider_row_unit(
                    ui,
                    "Cutoff",
                    &mut self.patch.filter_cutoff_hz,
                    60.0..=16_000.0,
                    0,
                    " Hz",
                );
                dirty_dsp |= slider_row_unit(
                    ui,
                    "Resonance",
                    &mut self.patch.filter_resonance_q,
                    0.3..=8.0,
                    2,
                    " Q",
                );
                dirty_dsp |= slider_row_unit(
                    ui,
                    "Env Mod",
                    &mut self.patch.filter_env_hz,
                    0.0..=10_000.0,
                    0,
                    " Hz",
                );
                ui.add_space(6.0);
                dirty_dsp |= draw_interactive_svf_response(ui, &mut self.patch, 110.0);
            });

            panel_card(&mut cols[2], "ADSR & FILTER ENVELOPE", 232.0, |ui| {
                dirty_dsp |=
                    slider_row_unit(ui, "Attack", &mut self.patch.adsr.attack_s, 0.001..=1.0, 3, " s");
                dirty_dsp |=
                    slider_row_unit(ui, "Decay", &mut self.patch.adsr.decay_s, 0.01..=1.5, 2, " s");
                dirty_dsp |= slider_row(ui, "Sustain", &mut self.patch.adsr.sustain, 0.0..=1.0, 2);
                dirty_dsp |=
                    slider_row_unit(ui, "Release", &mut self.patch.adsr.release_s, 0.01..=2.0, 2, " s");
                ui.add_space(4.0);
                dirty_dsp |= draw_interactive_adsr_filter(ui, &mut self.patch, 86.0);
            });
        });

        ui.add_space(6.0);

        // Row 2: Modulation Indicators (left) + Live Oscilloscope & Sequencer Gate/Note (right)
        ui.columns(2, |cols| {
            panel_card(&mut cols[0], "MODULATION INDICATORS", 104.0, |ui| {
                let env_filt_norm = (self.patch.filter_env_hz / 10_000.0).clamp(0.0, 1.0);
                let env_fm_norm = (self.patch.fm_index / 6.0).clamp(0.0, 1.0);
                let ratio_norm = ((self.patch.fm_ratio - 0.25) / 7.75).clamp(0.0, 1.0);
                let sub_norm = self.patch.sub_mix.clamp(0.0, 1.0);

                render_mod_indicator(
                    ui,
                    "ENV 1",
                    "Filter Cutoff",
                    env_filt_norm,
                    &format!("+{:.0} Hz", self.patch.filter_env_hz),
                    CYAN,
                );
                render_mod_indicator(
                    ui,
                    "ENV 1",
                    "FM Index",
                    env_fm_norm,
                    &format!("{:.2} rad", self.patch.fm_index),
                    WARN,
                );
                render_mod_indicator(
                    ui,
                    "MOD OSC",
                    &format!(
                        "{} -> {}",
                        self.patch.mod_wave.label(),
                        self.patch.carrier_wave.label()
                    ),
                    ratio_norm,
                    &format!("{:.2}x", self.patch.fm_ratio),
                    PURPLE,
                );
                render_mod_indicator(
                    ui,
                    "SUB+VEL",
                    "Voice Amp",
                    sub_norm,
                    &format!(
                        "Sub {:.0}% · Gain {:.0}%",
                        self.patch.sub_mix * 100.0,
                        self.patch.master_gain * 100.0
                    ),
                    OK_TEXT,
                );
            });

            panel_card(&mut cols[1], "LIVE OSCILLOSCOPE & STEP EDIT", 104.0, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Gate").size(11.0).color(MUTED));
                    dirty_dsp |= ui
                        .add(
                            egui::Slider::new(&mut self.seq.gate, 0.15..=0.95)
                                .fixed_decimals(2),
                        )
                        .changed();
                    ui.separator();
                    let st_idx = self.selected_step % NUM_STEPS;
                    let step = &mut self.seq.steps[st_idx];
                    let mut note_i = step.note as i32;
                    if ui
                        .add(
                            egui::DragValue::new(&mut note_i)
                                .range(24..=96)
                                .prefix(format!("Step {:02} ", st_idx + 1))
                                .custom_formatter(|n, _| {
                                    let midi = n.round().clamp(0.0, 127.0) as u8;
                                    format!("{midi} ({})", midi_note_name(midi))
                                }),
                        )
                        .changed()
                    {
                        step.note = note_i.clamp(24, 96) as u8;
                        dirty_dsp = true;
                    }
                    dirty_dsp |= ui.checkbox(&mut step.accent, "Accent").changed();
                });
                ui.add_space(4.0);
                let (scope_r, _) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width(), 50.0),
                    egui::Sense::hover(),
                );
                draw_scope(&ui.painter_at(scope_r), scope_r, &self.preview_scope);
            });
        });

        ui.add_space(6.0);

        // Row 3: 16-Step Poly Sequencer
        panel_card(ui, "16-STEP POLY SEQUENCER", 118.0, |ui| {
            let gap = 5.0;
            let col_w = ((ui.available_width() - gap * 15.0) / 16.0).max(34.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for idx in 0..NUM_STEPS {
                    let is_playhead = self.seq.current_step == idx;
                    let is_sel = self.selected_step == idx;
                    let step = &mut self.seq.steps[idx];
                    let fill = if step.active && is_playhead {
                        ACCENT.gamma_multiply(0.35)
                    } else if step.active {
                        PANEL_RAISE
                    } else {
                        BG
                    };
                    let stroke_col = if is_playhead {
                        WARN
                    } else if is_sel {
                        ACCENT
                    } else {
                        LINE
                    };
                    egui::Frame::new()
                        .fill(fill)
                        .stroke(Stroke::new(
                            if is_playhead || is_sel { 1.5 } else { 1.0 },
                            stroke_col,
                        ))
                        .corner_radius(4.0)
                        .inner_margin(4)
                        .show(ui, |ui| {
                            ui.set_width(col_w - 10.0);
                            ui.vertical_centered(|ui| {
                                let hdr = format!("{:02}", idx + 1);
                                if ui
                                    .selectable_label(
                                        is_sel,
                                        RichText::new(hdr).monospace().size(10.0).color(
                                            if is_playhead { WARN } else { MUTED },
                                        ),
                                    )
                                    .clicked()
                                {
                                    self.selected_step = idx;
                                }
                                let btn_col = if step.active { OK_TEXT } else { MUTED };
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new(if step.active { "ON" } else { "--" })
                                                .size(10.0)
                                                .color(btn_col),
                                        )
                                        .min_size(Vec2::new(col_w - 14.0, 20.0)),
                                    )
                                    .clicked()
                                {
                                    step.active = !step.active;
                                    self.selected_step = idx;
                                    dirty_dsp = true;
                                }
                                ui.label(
                                    RichText::new(midi_note_name(step.note))
                                        .monospace()
                                        .size(10.0)
                                        .color(if step.active { TEXT } else { MUTED }),
                                );
                                let (vr, _) = ui.allocate_exact_size(
                                    Vec2::new(col_w - 16.0, 5.0),
                                    egui::Sense::hover(),
                                );
                                ui.painter().rect_filled(vr, 2.0, LINE);
                                let vw = vr.width() * step.velocity.clamp(0.0, 1.0);
                                ui.painter().rect_filled(
                                    Rect::from_min_size(vr.min, Vec2::new(vw, vr.height())),
                                    2.0,
                                    if step.accent { WARN } else { ACCENT },
                                );
                            });
                        });
                }
            });
        });

        ui.add_space(6.0);

        // Row 4: Playable 2-Octave Keyboard (C2..B3)
        panel_card(ui, "KEYBOARD TRIGGER (C2 - B3)", 64.0, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                let key_w = ((ui.available_width() - 23.0 * 3.0) / 24.0).max(24.0);
                for note in 36u8..60u8 {
                    let is_black = matches!(note % 12, 1 | 3 | 6 | 8 | 10);
                    let is_held = self.held_note == Some(note);
                    let fill = if is_held {
                        ACCENT
                    } else if is_black {
                        Color32::from_rgb(0x1E, 0x24, 0x33)
                    } else {
                        Color32::from_rgb(0x2B, 0x33, 0x46)
                    };
                    let resp = ui.add(
                        egui::Button::new(
                            RichText::new(midi_note_name(note))
                                .size(9.5)
                                .color(if is_black { MUTED } else { TEXT }),
                        )
                        .fill(fill)
                        .stroke(Stroke::new(1.0, LINE))
                        .min_size(Vec2::new(key_w, 30.0)),
                    );
                    if resp.clicked() {
                        if let Some(prev) = self.held_note {
                            if prev != note {
                                self.trigger_note_off(prev);
                            }
                        }
                        self.trigger_note_on(note);
                        if ui.input(|i| i.modifiers.shift) {
                            self.seq.steps[self.selected_step].note = note;
                            self.seq.steps[self.selected_step].active = true;
                            dirty_dsp = true;
                        }
                    }
                }
            });
        });

        dirty_dsp
    }

    fn render_cscript_tab(&mut self, ui: &mut egui::Ui) -> bool {
        let mut dirty = false;

        // Preset & Apply / Run Control Bar
        egui::Frame::new()
            .fill(PANEL)
            .stroke(Stroke::new(1.0, LINE))
            .corner_radius(7.0)
            .inner_margin(egui::Margin::symmetric(10, 6))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Cue Script Presets:").size(11.5).color(MUTED));
                    for (lbl, pat) in [
                        ("Techno 126", GrooveboxPattern::warehouse_techno()),
                        ("House 122", GrooveboxPattern::deep_house_swing()),
                        ("Electro 132", GrooveboxPattern::broken_electro()),
                    ] {
                        let active = !self.cscript_dirty && self.groove_pattern.name == pat.name;
                        if ui.selectable_label(active, lbl).clicked() {
                            self.groove_pattern = pat;
                            if self.link_enabled {
                                self.seq.bpm = self.groove_pattern.bpm;
                            }
                            self.refresh_cscript_from_pattern();
                            dirty = true;
                            self.status = Some(format!(
                                "Loaded Cue Script preset: {}",
                                self.groove_pattern.name
                            ));
                        }
                    }

                    ui.separator();
                    if ui.button("Sync from Pattern").clicked() {
                        self.refresh_cscript_from_pattern();
                        self.status = Some("Synced Cue Script editor from active Groovebox pattern".into());
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let apply_run_btn = egui::Button::new(
                            RichText::new("Apply & Run")
                                .size(11.5)
                                .strong()
                                .color(BG),
                        )
                        .fill(OK_TEXT)
                        .corner_radius(4.0);
                        if ui.add(apply_run_btn).clicked() {
                            match GrooveboxPattern::from_cscript(&self.cscript_text) {
                                Ok((pat, summary)) => {
                                    self.groove_pattern = pat;
                                    self.groove_running = true;
                                    self.groove_step = 0;
                                    if self.link_enabled {
                                        self.seq.bpm = self.groove_pattern.bpm;
                                        self.seq.running = true;
                                    }
                                    self.cscript_dirty = false;
                                    self.cscript_parse = Ok((self.groove_pattern.clone(), summary.clone()));
                                    dirty = true;
                                    self.status = Some(format!(
                                        "Applied & running '{}' ({} rules, {} drum / {} synth hits)",
                                        self.groove_pattern.name,
                                        summary.rules.len(),
                                        summary.drum_hits,
                                        summary.synth_hits
                                    ));
                                }
                                Err(e) => {
                                    self.cscript_parse = Err(e.clone());
                                    self.status = Some(format!("Cue Script error: {e}"));
                                }
                            }
                        }

                        if ui
                            .add(
                                egui::Button::new(RichText::new("Apply").size(11.5).color(TEXT))
                                    .fill(ACCENT)
                                    .corner_radius(4.0),
                            )
                            .clicked()
                        {
                            match GrooveboxPattern::from_cscript(&self.cscript_text) {
                                Ok((pat, summary)) => {
                                    self.groove_pattern = pat;
                                    if self.link_enabled {
                                        self.seq.bpm = self.groove_pattern.bpm;
                                    }
                                    self.cscript_dirty = false;
                                    self.cscript_parse = Ok((self.groove_pattern.clone(), summary.clone()));
                                    dirty = true;
                                    self.status = Some(format!(
                                        "Applied Cue Script '{}' ({} rules)",
                                        self.groove_pattern.name,
                                        summary.rules.len()
                                    ));
                                }
                                Err(e) => {
                                    self.cscript_parse = Err(e.clone());
                                    self.status = Some(format!("Cue Script error: {e}"));
                                }
                            }
                        }
                    });
                });

                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Stem Target:").size(11.0).color(MUTED));
                    for stem in StemChopKind::ALL {
                        if ui.selectable_label(self.stem_chop == stem, stem.label()).clicked() {
                            self.stem_chop = stem;
                        }
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Export AudioLink Bank").clicked() {
                            let bank = AudioLinkPresetBank::build(
                                format!("Combine Synth Deck {} Bank", self.target_deck.letter()),
                                self.target_deck,
                                self.stem_chop,
                                self.audio.sample_rate,
                                self.bank.clone(),
                                self.groove_pattern.clone(),
                            );
                            let out = std::env::temp_dir().join("combine-synth-audiolink-bank.json");
                            self.status = match bank.save_json(&out) {
                                Ok(()) => Some(format!(
                                    "Exported AudioLink/combine-link bank → {}",
                                    out.display()
                                )),
                                Err(e) => Some(e),
                            };
                        }

                        if ui.button("Export E-H Stem-Chop").clicked() {
                            let out = std::env::temp_dir().join(format!(
                                "combine-synth-deck-{}-{}.cscript",
                                self.target_deck.letter().to_ascii_lowercase(),
                                self.stem_chop.as_str()
                            ));
                            self.status = match self.groove_pattern.export_eh_stem_chop_cscript(
                                &out,
                                self.target_deck,
                                self.stem_chop,
                            ) {
                                Ok(()) => Some(format!(
                                    "Exported Deck {} {} stem-chop .cscript → {}",
                                    self.target_deck.letter(),
                                    self.stem_chop.label(),
                                    out.display()
                                )),
                                Err(e) => Some(e),
                            };
                        }

                        if ui.button("Export .cscript").clicked() {
                            let out = Self::pattern_cscript_path();
                            if let Some(parent) = out.parent() {
                                let _ = std::fs::create_dir_all(parent);
                            }
                            self.status = match std::fs::write(&out, &self.cscript_text) {
                                Ok(()) => Some(format!(
                                    "Exported Cue Script → {}",
                                    out.display()
                                )),
                                Err(e) => Some(format!("Failed writing .cscript: {e}")),
                            };
                        }
                    });
                });
            });

        ui.add_space(6.0);

        // Two-column split: Full Cue Script Editor (left) + Live Preview Snippet & Inspector (right)
        ui.columns(2, |cols| {
            panel_card(&mut cols[0], "FULL CUE SCRIPT EDITOR (.CSCRIPT · TRELLIS / DECKS)", 505.0, |ui| {
                ui.horizontal(|ui| {
                    let line_count = self.cscript_text.lines().count();
                    let badge_col = if self.cscript_dirty { WARN } else { OK_TEXT };
                    let badge_txt = if self.cscript_dirty {
                        "MODIFIED (click Apply)"
                    } else {
                        "SYNCED"
                    };
                    ui.label(
                        RichText::new(badge_txt)
                            .monospace()
                            .size(10.5)
                            .color(badge_col)
                            .strong(),
                    );
                    ui.separator();
                    ui.label(
                        RichText::new(format!("{line_count} lines · {}", self.groove_pattern.name))
                            .monospace()
                            .size(10.5)
                            .color(MUTED),
                    );
                });
                ui.add_space(4.0);

                egui::Frame::new()
                    .fill(BG)
                    .stroke(Stroke::new(1.0, LINE))
                    .corner_radius(5.0)
                    .inner_margin(6)
                    .show(ui, |ui| {
                        egui::ScrollArea::vertical()
                            .id_salt("cscript_editor_scroll")
                            .max_height(446.0)
                            .show(ui, |ui| {
                                let resp = ui.add(
                                    egui::TextEdit::multiline(&mut self.cscript_text)
                                        .code_editor()
                                        .desired_width(f32::INFINITY)
                                        .desired_rows(26)
                                        .font(egui::FontId::monospace(11.5)),
                                );
                                if resp.changed() {
                                    self.cscript_dirty = true;
                                    self.cscript_parse =
                                        GrooveboxPattern::from_cscript(&self.cscript_text);
                                }
                            });
                    });
            });

            panel_card(&mut cols[1], "LIVE PREVIEW SNIPPET & PARSED TRIGGERS", 505.0, |ui| {
                // Validation Status Banner
                match &self.cscript_parse {
                    Ok((parsed_pat, summary)) => {
                        egui::Frame::new()
                            .fill(BG)
                            .stroke(Stroke::new(1.0, OK_TEXT.gamma_multiply(0.5)))
                            .corner_radius(5.0)
                            .inner_margin(6)
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(format!(
                                            "VALID · {} · {:.1} BPM · Swing {:.0}% · {} rules · {} steps ({} drum / {} synth)",
                                            parsed_pat.name,
                                            parsed_pat.bpm,
                                            parsed_pat.swing * 100.0,
                                            summary.rules.len(),
                                            summary.active_steps,
                                            summary.drum_hits,
                                            summary.synth_hits
                                        ))
                                        .monospace()
                                        .size(10.5)
                                        .color(OK_TEXT),
                                    )
                                    .wrap(),
                                );
                            });
                    }
                    Err(err) => {
                        egui::Frame::new()
                            .fill(BG)
                            .stroke(Stroke::new(1.0, CORAL))
                            .corner_radius(5.0)
                            .inner_margin(6)
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(format!("PARSE ERROR · {err}"))
                                            .monospace()
                                            .size(10.5)
                                            .color(CORAL),
                                    )
                                    .wrap(),
                                );
                            });
                    }
                }

                ui.add_space(6.0);
                ui.label(
                    RichText::new("LIVE PREVIEW SNIPPET (ACTIVE PLAYHEAD HIGHLIGHTED)")
                        .size(10.5)
                        .color(MUTED)
                        .strong(),
                );
                ui.add_space(3.0);

                let active_step_tag = format!("step={:02}", (self.groove_step % NUM_STEPS) + 1);
                let active_trig_tag =
                    format!("groove_step_{:02}", (self.groove_step % NUM_STEPS) + 1);
                egui::Frame::new()
                    .fill(BG)
                    .stroke(Stroke::new(1.0, LINE))
                    .corner_radius(5.0)
                    .inner_margin(8)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        egui::ScrollArea::vertical()
                            .id_salt("cscript_preview_scroll")
                            .max_height(246.0)
                            .show(ui, |ui| {
                                for line in self.cscript_text.lines() {
                                    let t = line.trim();
                                    if t.is_empty() {
                                        continue;
                                    }
                                    if !(t.starts_with("# @pattern")
                                        || t.starts_with("# @bpm")
                                        || t.starts_with("# @swing")
                                        || t.starts_with("# @trellis")
                                        || t.starts_with("on "))
                                    {
                                        continue;
                                    }
                                    let is_playhead_line = t.contains(&active_step_tag)
                                        || t.contains(&active_trig_tag);
                                    let col = if is_playhead_line {
                                        WARN
                                    } else if t.starts_with("# @trellis") {
                                        CYAN
                                    } else if t.starts_with("on ") {
                                        OK_TEXT
                                    } else {
                                        TEXT
                                    };
                                    ui.label(
                                        RichText::new(if is_playhead_line {
                                            format!("> {t}")
                                        } else {
                                            format!("  {t}")
                                        })
                                        .monospace()
                                        .size(10.5)
                                        .color(col),
                                    );
                                }
                            });
                    });

                ui.add_space(8.0);
                ui.label(
                    RichText::new("PARSED 16-STEP TRIGGER MAP")
                        .size(10.5)
                        .color(MUTED)
                        .strong(),
                );
                ui.add_space(4.0);

                if let Ok((parsed_pat, _)) = &self.cscript_parse {
                    let gap = 4.0;
                    let step_w = ((ui.available_width() - gap * 15.0) / 16.0).floor().max(18.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        for idx in 0..NUM_STEPS {
                            let drum_cnt = CORE_DRUM_LANES
                                .iter()
                                .filter(|&&(p, _)| parsed_pat.pad_steps[p][idx].active)
                                .count();
                            let synth_on = parsed_pat.synth_lane[idx].active;
                            let is_play = self.groove_step % NUM_STEPS == idx;
                            let fill = if is_play {
                                WARN.gamma_multiply(0.35)
                            } else if synth_on {
                                PURPLE.gamma_multiply(0.28)
                            } else if drum_cnt > 0 {
                                CYAN.gamma_multiply(0.22)
                            } else {
                                BG
                            };
                            let stroke_col = if is_play { WARN } else { LINE };
                            let (rect, _) = ui.allocate_exact_size(
                                Vec2::new(step_w, 42.0),
                                egui::Sense::hover(),
                            );
                            let p = ui.painter_at(rect);
                            p.rect_filled(rect, 3.0, fill);
                            p.rect_stroke(
                                rect,
                                3.0,
                                Stroke::new(if is_play { 1.5 } else { 1.0 }, stroke_col),
                                StrokeKind::Inside,
                            );
                            p.text(
                                Pos2::new(rect.center().x, rect.top() + 6.0),
                                egui::Align2::CENTER_TOP,
                                format!("{:02}", idx + 1),
                                egui::FontId::monospace(9.5),
                                if is_play { WARN } else { MUTED },
                            );
                            p.text(
                                Pos2::new(rect.center().x, rect.bottom() - 6.0),
                                egui::Align2::CENTER_BOTTOM,
                                format!("{}{}", drum_cnt, if synth_on { "+P" } else { "" }),
                                egui::FontId::monospace(9.0),
                                if drum_cnt > 0 || synth_on { TEXT } else { MUTED },
                            );
                        }
                    });
                }

                ui.add_space(6.0);
                ui.label(
                    RichText::new("Syntax: # @pattern <name> · # @bpm <40..240> · # @swing <0..0.75> · on <trigger> -> <action>")
                        .size(10.0)
                        .color(MUTED),
                );
            });
        });

        dirty
    }
}

impl eframe::App for SynthApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if self.audio.running && self.shot.is_none() {
            ctx.request_repaint_after(std::time::Duration::from_millis(33));
        }
        self.render_ui(ui);
        self.step_screenshot(&ctx);
    }
}

fn panel_card(
    ui: &mut egui::Ui,
    title: &str,
    min_h: f32,
    add_contents: impl FnOnce(&mut egui::Ui),
) {
    egui::Frame::new()
        .fill(PANEL)
        .stroke(Stroke::new(1.0, LINE))
        .corner_radius(7.0)
        .inner_margin(10)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_min_height(min_h);
            ui.label(RichText::new(title).size(11.0).color(ACCENT).strong());
            ui.add_space(4.0);
            add_contents(ui);
        });
}

fn slider_row(
    ui: &mut egui::Ui,
    label: &str,
    val: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    decimals: usize,
) -> bool {
    slider_row_unit(ui, label, val, range, decimals, "")
}

fn slider_row_unit(
    ui: &mut egui::Ui,
    label: &str,
    val: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    decimals: usize,
    suffix: &str,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.allocate_ui(Vec2::new(68.0, 18.0), |ui| {
            ui.label(RichText::new(label).size(11.0).color(MUTED));
        });
        let mut slider = egui::Slider::new(val, range).fixed_decimals(decimals);
        if !suffix.is_empty() {
            slider = slider.suffix(suffix);
        }
        changed = ui.add(slider).changed();
    });
    changed
}

fn render_mod_indicator(
    ui: &mut egui::Ui,
    src: &str,
    dst: &str,
    norm: f32,
    value_text: &str,
    color: Color32,
) {
    ui.horizontal(|ui| {
        ui.allocate_ui(Vec2::new(56.0, 16.0), |ui| {
            ui.label(RichText::new(src).monospace().size(10.0).color(color).strong());
        });
        ui.allocate_ui(Vec2::new(124.0, 16.0), |ui| {
            ui.label(RichText::new(dst).size(10.5).color(TEXT));
        });
        let (bar_r, _) = ui.allocate_exact_size(Vec2::new(92.0, 8.0), egui::Sense::hover());
        let p = ui.painter_at(bar_r);
        p.rect_filled(bar_r, 3.0, BG);
        p.rect_stroke(bar_r, 3.0, Stroke::new(1.0, LINE), StrokeKind::Inside);
        let fill_w = (bar_r.width() * norm.clamp(0.0, 1.0)).max(2.0);
        p.rect_filled(
            Rect::from_min_size(bar_r.min, Vec2::new(fill_w, bar_r.height())),
            3.0,
            color,
        );
        ui.label(RichText::new(value_text).monospace().size(10.0).color(MUTED));
    });
}

fn draw_interactive_svf_response(ui: &mut egui::Ui, patch: &mut SynthPatch, height: f32) -> bool {
    let mut dirty = false;
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), height), egui::Sense::click_and_drag());
    if resp.dragged() {
        let delta = resp.drag_delta();
        if delta.x.abs() > 0.0 {
            let log_min = 60.0f32.ln();
            let log_max = 16_000.0f32.ln();
            let cur_log = patch.filter_cutoff_hz.clamp(60.0, 16_000.0).ln();
            let next_log = (cur_log + (delta.x / rect.width().max(1.0)) * (log_max - log_min))
                .clamp(log_min, log_max);
            patch.filter_cutoff_hz = next_log.exp();
            dirty = true;
        }
        if delta.y.abs() > 0.0 {
            patch.filter_resonance_q =
                (patch.filter_resonance_q - delta.y * 0.05).clamp(0.3, 8.0);
            dirty = true;
        }
    }
    let resp = resp.on_hover_text("Drag horizontally for Cutoff Hz, vertically for Resonance Q");

    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 4.0, BG);
    painter.rect_stroke(
        rect,
        4.0,
        Stroke::new(1.0, if resp.hovered() { ACCENT } else { LINE }),
        StrokeKind::Inside,
    );

    let sr = 48_000.0;
    let steps = 64;
    let cutoff_hz = patch.filter_cutoff_hz as f64;
    let q = patch.filter_resonance_q as f64;
    let mod_cutoff = (cutoff_hz + patch.filter_env_hz as f64).clamp(60.0, 18_000.0);

    let mut base_pts = Vec::with_capacity(steps + 1);
    let mut mod_pts = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let frac = i as f64 / steps as f64;
        let f = 30.0 * (18_000.0f64 / 30.0).powf(frac);
        let px = rect.left() + (frac as f32) * rect.width();

        let (lp, _) = svf_lp_hp(sr, cutoff_hz, q, f);
        let db = lp.db().clamp(-36.0, 12.0);
        let y_norm = ((db + 36.0) / 48.0) as f32;
        base_pts.push(Pos2::new(px, rect.bottom() - 4.0 - y_norm * (rect.height() - 8.0)));

        let (lp_mod, _) = svf_lp_hp(sr, mod_cutoff, q, f);
        let db_mod = lp_mod.db().clamp(-36.0, 12.0);
        let y_mod = ((db_mod + 36.0) / 48.0) as f32;
        mod_pts.push(Pos2::new(px, rect.bottom() - 4.0 - y_mod * (rect.height() - 8.0)));
    }
    if patch.filter_env_hz > 10.0 && mod_pts.len() >= 2 {
        painter.add(egui::Shape::line(
            mod_pts,
            Stroke::new(1.2, CYAN.gamma_multiply(0.65)),
        ));
    }
    if base_pts.len() >= 2 {
        painter.add(egui::Shape::line(base_pts, Stroke::new(2.0, OK_TEXT)));
    }
    painter.text(
        Pos2::new(rect.left() + 6.0, rect.top() + 4.0),
        egui::Align2::LEFT_TOP,
        format!("SVF {:.0}Hz Q{:.1}", patch.filter_cutoff_hz, patch.filter_resonance_q),
        egui::FontId::monospace(9.5),
        MUTED,
    );
    dirty
}

/// Interactive ADSR + Filter envelope visualizer.
/// Dragging Attack, Decay/Sustain, or Release nodes updates `patch.adsr` live.
fn draw_interactive_adsr_filter(
    ui: &mut egui::Ui,
    patch: &mut SynthPatch,
    height: f32,
) -> bool {
    let mut dirty = false;
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), height), egui::Sense::click_and_drag());

    let pad = 6.0;
    let x0 = rect.left() + pad;
    let w = (rect.width() - pad * 2.0).max(20.0);
    let yb = rect.bottom() - pad;
    let yt = rect.top() + 16.0;
    let h = (yb - yt).max(10.0);

    let a = patch.adsr.attack_s.clamp(0.001, 1.0);
    let d = patch.adsr.decay_s.clamp(0.01, 1.5);
    let s = patch.adsr.sustain.clamp(0.0, 1.0);
    let r = patch.adsr.release_s.clamp(0.01, 2.0);

    let a_frac = (a / 1.0) * 0.25;
    let d_frac = (d / 1.5) * 0.30;
    let s_hold = 0.20;
    let r_frac = (r / 2.0) * 0.25;

    let p0 = Pos2::new(x0, yb);
    let p_a = Pos2::new(x0 + a_frac.max(0.04) * w, yt);
    let p_d = Pos2::new(p_a.x + d_frac.max(0.05) * w, yb - s * h);
    let p_s = Pos2::new((p_d.x + s_hold * w).min(x0 + w * 0.85), p_d.y);
    let p_r = Pos2::new((p_s.x + r_frac.max(0.05) * w).min(x0 + w), yb);

    if resp.dragged() {
        if let Some(pos) = resp.interact_pointer_pos() {
            let da = pos.distance(p_a);
            let dd = pos.distance(p_d);
            let dr = pos.distance(p_r);
            if da <= dd && da <= dr {
                let norm_x = ((pos.x - x0) / (w * 0.25)).clamp(0.001, 1.0);
                patch.adsr.attack_s = norm_x;
                dirty = true;
            } else if dd <= dr {
                let norm_dx = ((pos.x - p_a.x) / (w * 0.30)).clamp(0.01, 1.0);
                let norm_sy = ((yb - pos.y) / h).clamp(0.0, 1.0);
                patch.adsr.decay_s = norm_dx * 1.5;
                patch.adsr.sustain = norm_sy;
                dirty = true;
            } else {
                let norm_rx = ((pos.x - p_s.x) / (w * 0.25)).clamp(0.01, 1.0);
                patch.adsr.release_s = norm_rx * 2.0;
                dirty = true;
            }
        }
    }
    let resp = resp.on_hover_text("Interactive ADSR + Filter Env: drag A / D-S / R handles");

    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 4.0, BG);
    painter.rect_stroke(
        rect,
        4.0,
        Stroke::new(1.0, if resp.hovered() { WARN } else { LINE }),
        StrokeKind::Inside,
    );

    let filt_scale = (patch.filter_env_hz / 10_000.0).clamp(0.12, 1.0);
    let f_y = |env_y: f32| -> f32 { yb - (yb - env_y) * filt_scale };
    let filt_pts = vec![
        p0,
        Pos2::new(p_a.x, f_y(p_a.y)),
        Pos2::new(p_d.x, f_y(p_d.y)),
        Pos2::new(p_s.x, f_y(p_s.y)),
        p_r,
    ];
    painter.add(egui::Shape::line(
        filt_pts,
        Stroke::new(1.4, CYAN.gamma_multiply(0.85)),
    ));

    let env_pts = vec![p0, p_a, p_d, p_s, p_r];
    painter.add(egui::Shape::convex_polygon(
        vec![p0, p_a, p_d, p_s, p_r],
        WARN.gamma_multiply(0.12),
        Stroke::NONE,
    ));
    painter.add(egui::Shape::line(env_pts, Stroke::new(2.0, WARN)));

    for (pt, col) in [(p_a, WARN), (p_d, OK_TEXT), (p_r, PURPLE)] {
        painter.circle_filled(pt, 3.8, col);
        painter.circle_stroke(pt, 3.8, Stroke::new(1.0, BG));
    }

    painter.text(
        Pos2::new(rect.left() + 6.0, rect.top() + 3.0),
        egui::Align2::LEFT_TOP,
        format!(
            "ADSR {:.0}ms/{:.0}ms/{:.0}%/{:.0}ms",
            a * 1000.0,
            d * 1000.0,
            s * 100.0,
            r * 1000.0
        ),
        egui::FontId::monospace(9.0),
        MUTED,
    );
    painter.text(
        Pos2::new(rect.right() - 6.0, rect.top() + 3.0),
        egui::Align2::RIGHT_TOP,
        format!("Filt +{:.0}Hz", patch.filter_env_hz),
        egui::FontId::monospace(9.0),
        CYAN,
    );

    dirty
}

fn draw_scope(painter: &egui::Painter, rect: Rect, samples: &[f32]) {
    painter.rect_filled(rect, 4.0, BG);
    painter.rect_stroke(rect, 4.0, Stroke::new(1.0, LINE), StrokeKind::Inside);
    painter.hline(rect.x_range(), rect.center().y, Stroke::new(1.0, LINE));

    if samples.len() >= 2 {
        let mut pts = Vec::with_capacity(samples.len());
        for (i, &s) in samples.iter().enumerate() {
            let x = rect.left() + (i as f32 / (samples.len() - 1) as f32) * rect.width();
            let y = rect.center().y - s.clamp(-1.0, 1.0) * (rect.height() * 0.42);
            pts.push(Pos2::new(x, y));
        }
        painter.add(egui::Shape::line(pts, Stroke::new(1.6, ACCENT)));
    }
    painter.text(
        Pos2::new(rect.left() + 6.0, rect.top() + 3.0),
        egui::Align2::LEFT_TOP,
        "OUTPUT SCOPE",
        egui::FontId::monospace(9.0),
        MUTED,
    );
}

fn main() -> eframe::Result<()> {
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
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Combine : Synth")
            .with_inner_size([1260.0, 800.0])
            .with_min_inner_size([1024.0, 680.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Combine : Synth",
        options,
        Box::new(move |cc| Ok(Box::new(SynthApp::new(&cc.egui_ctx, &cli)))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_parses_build_info_demo_tab_bounce_and_screenshot() {
        let c = parse_args([
            "synth.exe".into(),
            "--demo".into(),
            "--tab".into(),
            "groovebox".into(),
            "--screenshot".into(),
            "synth.png".into(),
            "--bounce".into(),
            "stem.wav".into(),
        ]);
        assert!(!c.build_info);
        assert!(c.demo);
        assert_eq!(c.tab.as_deref(), Some("groovebox"));
        assert_eq!(c.screenshot, Some(PathBuf::from("synth.png")));
        assert_eq!(c.bounce, Some(PathBuf::from("stem.wav")));
        assert!(parse_args(["synth.exe".into(), "--build-info".into()]).build_info);
    }

    #[test]
    fn build_info_reports_version_and_app() {
        assert_eq!(
            BUILD_INFO,
            concat!("app=combine-synth version=", env!("CARGO_PKG_VERSION"), " scope=standalone transport=cpal+wav+cscript")
        );
    }

    #[test]
    fn synth_ui_renders_all_three_tabs_headless_without_panics() {
        for (tab_arg, expected) in [
            ("groovebox", UiTab::Groovebox),
            ("synth", UiTab::SynthMod),
            ("cscript", UiTab::Cscript),
        ] {
            let ctx = egui::Context::default();
            let cli = Cli {
                demo: true,
                tab: Some(tab_arg.into()),
                ..Default::default()
            };
            let mut app = SynthApp::new(&ctx, &cli);
            assert_eq!(app.tab, expected);
            let mut raw = egui::RawInput::default();
            raw.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1260.0, 800.0)));
            let mut out = ctx.run_ui(raw, |ui| {
                app.render_ui(ui);
            });
            out.textures_delta.clear();
            assert_eq!(app.active_voices_display, 0);
        }
        assert_eq!(UiTab::ALL[2].1, "Cue Script");
        assert_eq!(
            EhDeckTarget::ALL.map(|d| d.letter()),
            ['E', 'F', 'G', 'H']
        );
    }
}
