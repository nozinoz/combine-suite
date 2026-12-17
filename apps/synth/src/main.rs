//! Combine Synthesizer — standalone polyphonic subtractive + 2-op FM synth & 16-step BPM sequencer (V2-096).

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use combine_synth::audio::SynthAudioEngine;
use combine_synth::dsp::{self, midi_note_name, PolySynth, SynthPatch, Waveform, MAX_VOICES};
use combine_synth::presets::{SynthPresetBank, SynthPresetEntry};
use combine_synth::sequencer::{
    bounce_stem_wav, render_pattern_to_samples, Sequencer, SynthProject, NUM_STEPS,
};
use combine_engine::clean_dsp::svf_lp_hp;
use eframe::egui::{self, Color32, Pos2, Rect, RichText, Stroke, StrokeKind, Vec2};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

const BUILD_INFO: &str = concat!(
    "app=combine-synth version=",
    env!("CARGO_PKG_VERSION"),
    " scope=standalone transport=cpal+wav"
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

#[derive(Default, Debug, PartialEq)]
struct Cli {
    build_info: bool,
    demo: bool,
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
    patch: SynthPatch,
    seq: Sequencer,
    bank: SynthPresetBank,
    audio: SynthAudioEngine,
    preview_scope: Vec<f32>,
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

        let patch = SynthPatch::demo_bass();
        let mut seq = Sequencer::demo_acid_bass();
        if cli.demo {
            seq.current_step = 4;
        }
        let audio = SynthAudioEngine::new(patch.clone(), seq.clone());
        // Pre-populate scope waveform preview from offline render so UI scope is alive immediately.
        let preview_samples = render_pattern_to_samples(&patch, &seq, 48_000, 1);
        let preview_scope = extract_scope_slice(&preview_samples, 256);

        Self {
            patch,
            seq,
            bank: SynthPresetBank::default_bank(),
            audio,
            preview_scope,
            active_voices_display: if cli.demo { 3 } else { 0 },
            selected_step: 4,
            held_note: None,
            status: Some(if cli.demo {
                "Demo patch loaded: Acid FM Bass · 16-step pattern ready".into()
            } else {
                "Ready · Enable Live Audio or click Bounce WAV Stem".into()
            }),
            shot: cli.screenshot.clone().map(|path| ShotState {
                path,
                frames: 0,
                requested: false,
                done: Arc::new(AtomicBool::new(false)),
            }),
        }
    }

    fn sync_audio_state(&mut self) {
        if let Ok(mut g) = self.audio.shared.lock() {
            g.synth.patch = self.patch.clone();
            g.sequencer.bpm = self.seq.bpm;
            g.sequencer.gate = self.seq.gate;
            g.sequencer.steps = self.seq.steps;
            let running = self.seq.running;
            if g.sequencer.running != running {
                let mut tmp_synth = std::mem::replace(
                    &mut g.synth,
                    PolySynth::new(48_000.0, self.patch.clone()),
                );
                g.sequencer.set_running(running, &mut tmp_synth);
                g.synth = tmp_synth;
            }
            if self.audio.running {
                self.preview_scope = g.scope_snapshot.clone();
                self.active_voices_display = g.active_voices;
                self.seq.current_step = g.current_step;
            }
        }
    }

    fn refresh_offline_scope(&mut self) {
        if !self.audio.running {
            let preview_samples = render_pattern_to_samples(&self.patch, &self.seq, 48_000, 1);
            self.preview_scope = extract_scope_slice(&preview_samples, 256);
        }
    }

    fn trigger_note_on(&mut self, note: u8) {
        if let Ok(mut g) = self.audio.shared.lock() {
            g.synth.note_on(note, 0.92);
            self.active_voices_display = g.synth.active_voice_count();
        }
        self.held_note = Some(note);
        self.status = Some(format!(
            "Note On: {} (MIDI {note}) · {:.1} Hz",
            midi_note_name(note),
            dsp::midi_to_hz(note)
        ));
    }

    fn trigger_note_off(&mut self, note: u8) {
        if let Ok(mut g) = self.audio.shared.lock() {
            g.synth.note_off(note);
            self.active_voices_display = g.synth.active_voice_count();
        }
        if self.held_note == Some(note) {
            self.held_note = None;
        }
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
    fn render_ui(&mut self, ui: &mut egui::Ui) {
        let mut dirty_dsp = false;
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(BG).inner_margin(16))
            .show(ui, |ui| {
                // Header
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Combine : Synth").size(21.0).color(TEXT).strong());
                        ui.label(
                            RichText::new(format!(
                                "V2-096 · Polyphonic Subtractive + 2-Op FM & 16-Step Sequencer · Patch: {}",
                                self.patch.name
                            ))
                            .size(12.0)
                            .color(MUTED),
                        );
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new(RichText::new("Bounce WAV Stem").color(TEXT))
                                    .fill(ACCENT)
                                    .corner_radius(5.0),
                            )
                            .clicked()
                        {
                            let out = std::env::temp_dir().join("combine-synth-stem.wav");
                            match bounce_stem_wav(&out, &self.patch, &self.seq, 48_000, 2) {
                                Ok(res) => {
                                    self.status = Some(format!(
                                        "Bounced 2-bar stem ({} frames @ {} Hz, peak {:.2}) -> {}",
                                        res.frames,
                                        res.sample_rate,
                                        res.peak_abs,
                                        res.path.display()
                                    ));
                                }
                                Err(e) => self.status = Some(e),
                            }
                        }
                        if ui.button("Export Bank JSON").clicked() {
                            let mut bank = self.bank.clone();
                            let slug = self
                                .patch
                                .name
                                .to_ascii_lowercase()
                                .replace(' ', "-");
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
                        if ui.button("Export Patch JSON").clicked() {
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
                        if ui.button("Panic").clicked() {
                            if let Ok(mut g) = self.audio.shared.lock() {
                                g.synth.all_notes_off();
                                self.active_voices_display = 0;
                            }
                            self.status = Some("All notes off".into());
                        }
                        let audio_lbl = if self.audio.running {
                            "Stop Live Audio"
                        } else {
                            "Start Live Audio"
                        };
                        if ui.button(audio_lbl).clicked() {
                            if self.audio.running {
                                self.audio.stop();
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
                    });
                });

                ui.add_space(6.0);
                // Preset bar + voice meter
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Presets:").size(11.5).color(MUTED));
                    for (label, patch, seq_opt) in [
                        ("Acid FM Bass", SynthPatch::demo_bass(), Some(Sequencer::demo_acid_bass())),
                        ("2-Op Crystal Bell", SynthPatch::fm_bell(), Some(Sequencer::fm_arp())),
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
                            }
                            dirty_dsp = true;
                            self.status = Some(format!("Loaded preset: {label}"));
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!(
                                "Voices: {}/{} · {} · {:.1} BPM",
                                self.active_voices_display,
                                MAX_VOICES,
                                self.patch.carrier_wave.label(),
                                self.seq.bpm
                            ))
                            .monospace()
                            .size(11.5)
                            .color(OK_TEXT),
                        );
                    });
                });
                if let Some(ref st) = self.status {
                    ui.add_space(4.0);
                    ui.label(RichText::new(st).size(11.5).color(CYAN));
                }
                ui.add_space(8.0);

                // Row 1: 3 Synthesis Cards (Oscillator + 2-Op FM | SVF Filter clean_dsp | ADSR + Scope)
                ui.columns(3, |cols| {
                    // Card 1: Oscillator & 2-Op FM
                    panel_card(&mut cols[0], "OSCILLATOR & 2-OP FM", 230.0, |ui| {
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
                        dirty_dsp |= slider_row(ui, "FM Ratio", &mut self.patch.fm_ratio, 0.25..=8.0, 2);
                        dirty_dsp |= slider_row(ui, "FM Depth", &mut self.patch.fm_index, 0.0..=6.0, 2);
                        dirty_dsp |= slider_row(ui, "Sub Osc", &mut self.patch.sub_mix, 0.0..=1.0, 2);
                        dirty_dsp |= slider_row(ui, "Detune ct", &mut self.patch.detune_cents, -50.0..=50.0, 1);
                        dirty_dsp |= slider_row(ui, "Out Gain", &mut self.patch.master_gain, 0.0..=1.0, 2);
                    });

                    // Card 2: SVF Low-Pass Filter (clean_dsp)
                    panel_card(&mut cols[1], "SVF LOW-PASS FILTER (clean_dsp)", 230.0, |ui| {
                        dirty_dsp |= slider_row(ui, "Cutoff Hz", &mut self.patch.filter_cutoff_hz, 60.0..=16_000.0, 0);
                        dirty_dsp |= slider_row(ui, "Resonance Q", &mut self.patch.filter_resonance_q, 0.3..=8.0, 2);
                        dirty_dsp |= slider_row(ui, "Env Mod Hz", &mut self.patch.filter_env_hz, 0.0..=10_000.0, 0);
                        ui.add_space(6.0);
                        let (plot, _) = ui.allocate_exact_size(
                            Vec2::new(ui.available_width(), 92.0),
                            egui::Sense::hover(),
                        );
                        draw_svf_response(
                            ui.painter_at(plot),
                            plot,
                            self.patch.filter_cutoff_hz as f64,
                            self.patch.filter_resonance_q as f64,
                        );
                    });

                    // Card 3: ADSR Envelope + Live Scope
                    panel_card(&mut cols[2], "ADSR ENVELOPE & OSCILLOSCOPE", 230.0, |ui| {
                        dirty_dsp |= slider_row(ui, "Attack s", &mut self.patch.adsr.attack_s, 0.001..=1.0, 3);
                        dirty_dsp |= slider_row(ui, "Decay s", &mut self.patch.adsr.decay_s, 0.01..=1.5, 2);
                        dirty_dsp |= slider_row(ui, "Sustain", &mut self.patch.adsr.sustain, 0.0..=1.0, 2);
                        dirty_dsp |= slider_row(ui, "Release s", &mut self.patch.adsr.release_s, 0.01..=2.0, 2);
                        ui.add_space(4.0);
                        let (scope_r, _) = ui.allocate_exact_size(
                            Vec2::new(ui.available_width(), 72.0),
                            egui::Sense::hover(),
                        );
                        draw_scope(&ui.painter_at(scope_r), scope_r, &self.preview_scope, &self.patch);
                    });
                });

                ui.add_space(10.0);

                // Row 2: 16-Step BPM Sequencer
                panel_card(ui, "16-STEP BPM SEQUENCER", 172.0, |ui| {
                    ui.horizontal(|ui| {
                        let play_lbl = if self.seq.running { "■ Stop Seq" } else { "▶ Run Seq" };
                        if ui.button(play_lbl).clicked() {
                            let next = !self.seq.running;
                            self.seq.running = next;
                            dirty_dsp = true;
                        }
                        if ui.button("Reset").clicked() {
                            self.seq.current_step = 0;
                            if let Ok(mut g) = self.audio.shared.lock() {
                                let mut s = std::mem::replace(
                                    &mut g.synth,
                                    PolySynth::new(48_000.0, self.patch.clone()),
                                );
                                g.sequencer.reset_playhead(&mut s);
                                g.synth = s;
                            }
                        }
                        ui.separator();
                        ui.label(RichText::new("BPM").size(11.5).color(MUTED));
                        dirty_dsp |= ui
                            .add(egui::Slider::new(&mut self.seq.bpm, 60.0..=200.0).fixed_decimals(1))
                            .changed();
                        ui.label(RichText::new("Gate").size(11.5).color(MUTED));
                        dirty_dsp |= ui
                            .add(egui::Slider::new(&mut self.seq.gate, 0.15..=0.95).fixed_decimals(2))
                            .changed();

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let st_idx = self.selected_step % NUM_STEPS;
                            let step = &mut self.seq.steps[st_idx];
                            let mut note_i = step.note as i32;
                            if ui
                                .add(
                                    egui::DragValue::new(&mut note_i)
                                        .range(24..=96)
                                        .prefix(format!("Step {} Note ", st_idx + 1)),
                                )
                                .changed()
                            {
                                step.note = note_i.clamp(24, 96) as u8;
                                dirty_dsp = true;
                            }
                            dirty_dsp |= ui.checkbox(&mut step.accent, "Accent").changed();
                        });
                    });
                    ui.add_space(6.0);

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
                                .stroke(Stroke::new(if is_playhead || is_sel { 1.5 } else { 1.0 }, stroke_col))
                                .corner_radius(4.0)
                                .inner_margin(4)
                                .show(ui, |ui| {
                                    ui.set_width(col_w - 10.0);
                                    ui.vertical_centered(|ui| {
                                        let hdr = format!("{:02}", idx + 1);
                                        if ui
                                            .selectable_label(
                                                is_sel,
                                                RichText::new(hdr).monospace().size(10.5).color(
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
                                                        .size(10.5)
                                                        .color(btn_col),
                                                )
                                                .min_size(Vec2::new(col_w - 14.0, 22.0)),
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
                                                .size(10.5)
                                                .color(if step.active { TEXT } else { MUTED }),
                                        );
                                        // Velocity indicator bar
                                        let (vr, _) = ui.allocate_exact_size(
                                            Vec2::new(col_w - 16.0, 6.0),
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

                ui.add_space(10.0);

                // Row 3: Playable 2-Octave Keyboard (C2..B3)
                panel_card(ui, "KEYBOARD TRIGGER (C2 - B3)", 88.0, |ui| {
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
                                .min_size(Vec2::new(key_w, 46.0)),
                            );
                            if resp.clicked() {
                                if let Some(prev) = self.held_note {
                                    if prev != note {
                                        self.trigger_note_off(prev);
                                    }
                                }
                                self.trigger_note_on(note);
                                // Assign note to selected step if user holds Shift
                                if ui.input(|i| i.modifiers.shift) {
                                    self.seq.steps[self.selected_step].note = note;
                                    self.seq.steps[self.selected_step].active = true;
                                    dirty_dsp = true;
                                }
                            }
                        }
                    });
                });
            });

        if dirty_dsp {
            self.sync_audio_state();
            self.refresh_offline_scope();
        } else if self.audio.running {
            self.sync_audio_state();
        }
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
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.allocate_ui(Vec2::new(76.0, 18.0), |ui| {
            ui.label(RichText::new(label).size(11.0).color(MUTED));
        });
        changed = ui
            .add(egui::Slider::new(val, range).fixed_decimals(decimals))
            .changed();
    });
    changed
}

fn draw_svf_response(painter: egui::Painter, rect: Rect, cutoff_hz: f64, q: f64) {
    painter.rect_filled(rect, 4.0, BG);
    painter.rect_stroke(rect, 4.0, Stroke::new(1.0, LINE), StrokeKind::Inside);

    let sr = 48_000.0;
    let steps = 64;
    let mut pts = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let frac = i as f64 / steps as f64;
        // Log frequency sweep 30 Hz .. 18000 Hz
        let f = 30.0 * (18_000.0f64 / 30.0).powf(frac);
        let (lp, _) = svf_lp_hp(sr, cutoff_hz, q, f);
        let db = lp.db().clamp(-36.0, 12.0);
        let y_norm = ((db + 36.0) / 48.0) as f32;
        let px = rect.left() + (frac as f32) * rect.width();
        let py = rect.bottom() - 4.0 - y_norm * (rect.height() - 8.0);
        pts.push(Pos2::new(px, py));
    }
    if pts.len() >= 2 {
        painter.add(egui::Shape::line(pts, Stroke::new(2.0, OK_TEXT)));
    }
}

fn draw_scope(painter: &egui::Painter, rect: Rect, samples: &[f32], patch: &SynthPatch) {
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

    // Overlay ADSR silhouette in corner
    let a = patch.adsr.attack_s.clamp(0.001, 1.0);
    let d = patch.adsr.decay_s.clamp(0.01, 1.5);
    let s = patch.adsr.sustain.clamp(0.0, 1.0);
    let r = patch.adsr.release_s.clamp(0.01, 2.0);
    let total = (a + d + 0.4 + r).max(0.1);
    let x0 = rect.left() + 4.0;
    let w = (rect.width() - 8.0).max(10.0);
    let yb = rect.bottom() - 4.0;
    let yt = rect.top() + 4.0;
    let env_pts = vec![
        Pos2::new(x0, yb),
        Pos2::new(x0 + (a / total) * w, yt),
        Pos2::new(x0 + ((a + d) / total) * w, yb - s * (yb - yt)),
        Pos2::new(x0 + ((a + d + 0.4) / total) * w, yb - s * (yb - yt)),
        Pos2::new(x0 + w, yb),
    ];
    painter.add(egui::Shape::line(env_pts, Stroke::new(1.2, WARN)));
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
            .with_inner_size([1240.0, 780.0])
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
    fn cli_parses_build_info_demo_bounce_and_screenshot() {
        let c = parse_args([
            "synth.exe".into(),
            "--demo".into(),
            "--screenshot".into(),
            "synth.png".into(),
            "--bounce".into(),
            "stem.wav".into(),
        ]);
        assert!(!c.build_info);
        assert!(c.demo);
        assert_eq!(c.screenshot, Some(PathBuf::from("synth.png")));
        assert_eq!(c.bounce, Some(PathBuf::from("stem.wav")));
        assert!(parse_args(["synth.exe".into(), "--build-info".into()]).build_info);
    }

    #[test]
    fn build_info_reports_version_and_app() {
        assert_eq!(
            BUILD_INFO,
            "app=combine-synth version=0.2.0 scope=standalone transport=cpal+wav"
        );
    }

    #[test]
    fn synth_ui_renders_headless_without_panics() {
        let ctx = egui::Context::default();
        let cli = Cli {
            demo: true,
            ..Default::default()
        };
        let mut app = SynthApp::new(&ctx, &cli);
        let mut raw = egui::RawInput::default();
        raw.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1240.0, 780.0)));
        let _ = ctx.run_ui(raw, |ui| {
            app.render_ui(ui);
        });
    }
}
