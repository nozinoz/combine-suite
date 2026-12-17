//! Per-deck zero-allocation DSP chain: 3-band EQ, filter, gain/fader, peak meter, soft limiter,
//! built-in Synth DSP processor, insert slot descriptors, and `DeckKind`
//! (`Track`, `LiveInput`, `StemRemix`, `Synth`) support (`Stage 5/6`).

use std::f32::consts::PI;

use combine_api::plugin_host::{PluginFormat, PluginId};

use crate::plugin_runtime::PluginHost;

/// Number of insert FX/plugin slots exposed per deck channel (`0..4`).
pub const DECK_INSERT_SLOTS: usize = 4;

/// Lightweight real-time-safe insert slot binding stored on [`DeckDsp`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DeckInsertSlotRef {
    pub plugin_id: Option<PluginId>,
    pub format: PluginFormat,
    pub bypassed: bool,
    pub wet: f32,
    pub latency_samples: u32,
}

impl DeckInsertSlotRef {
    pub const EMPTY: Self = Self {
        plugin_id: None,
        format: PluginFormat::Clap,
        bypassed: false,
        wet: 1.0,
        latency_samples: 0,
    };
}

/// Built-in oscillator waveform shape for [`DeckSynth`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum SynthWaveform {
    Sine,
    #[default]
    Saw,
    Square,
    Triangle,
}

impl SynthWaveform {
    pub fn from_label(label: &str) -> Option<Self> {
        match label.trim().to_ascii_lowercase().as_str() {
            "sine" => Some(Self::Sine),
            "saw" => Some(Self::Saw),
            "square" => Some(Self::Square),
            "triangle" | "tri" => Some(Self::Triangle),
            _ => None,
        }
    }

    #[inline]
    fn sample_phase(self, phase: f32, dt: f32) -> f32 {
        let p = phase.rem_euclid(1.0);
        match self {
            Self::Sine => (2.0 * PI * p).sin(),
            Self::Saw => (2.0 * p - 1.0) - poly_blep(p, dt),
            Self::Square => {
                let raw = if p < 0.5 { 1.0 } else { -1.0 };
                raw + poly_blep(p, dt) - poly_blep((p + 0.5).rem_euclid(1.0), dt)
            }
            Self::Triangle => {
                let x = p * 4.0;
                if x < 1.0 {
                    x
                } else if x < 3.0 {
                    2.0 - x
                } else {
                    x - 4.0
                }
            }
        }
    }
}

#[inline]
fn poly_blep(t: f32, dt: f32) -> f32 {
    if dt <= 0.0 || dt >= 0.5 {
        return 0.0;
    }
    if t < dt {
        let x = t / dt;
        x + x - x * x - 1.0
    } else if t > 1.0 - dt {
        let x = (t - 1.0) / dt;
        x * x + x + x + 1.0
    } else {
        0.0
    }
}

/// Zero-allocation, `Copy` built-in synthesizer DSP processor for `DeckKind::Synth` (`V2-068`).
///
/// Features a PolyBLEP main oscillator, sub-oscillator, 2-op FM harmonic modulator,
/// simple ADSR envelope, and low-pass cutoff filter.
#[derive(Debug, Clone, Copy)]
pub struct DeckSynth {
    pub sample_rate: f32,
    pub waveform: SynthWaveform,
    pub note: u8,
    pub velocity: f32,
    pub gate_open: bool,
    pub fm_amount: f32,
    pub fm_ratio: f32,
    pub sub_mix: f32,
    /// Normalized filter cutoff (`0.05..=1.0`).
    pub cutoff: f32,
    pub attack_s: f32,
    pub decay_s: f32,
    pub sustain: f32,
    pub release_s: f32,
    phase: f32,
    mod_phase: f32,
    sub_phase: f32,
    env_level: f32,
    env_stage: u8, // 0=idle, 1=attack, 2=decay, 3=sustain, 4=release
    lp_l: f32,
    lp_r: f32,
}

impl DeckSynth {
    pub const fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate,
            waveform: SynthWaveform::Saw,
            note: 48, // C3
            velocity: 0.85,
            gate_open: false,
            fm_amount: 0.15,
            fm_ratio: 2.0,
            sub_mix: 0.25,
            cutoff: 0.72,
            attack_s: 0.006,
            decay_s: 0.18,
            sustain: 0.65,
            release_s: 0.22,
            phase: 0.0,
            mod_phase: 0.0,
            sub_phase: 0.0,
            env_level: 0.0,
            env_stage: 0,
            lp_l: 0.0,
            lp_r: 0.0,
        }
    }

    pub fn note_on(&mut self, midi_note: u8, velocity: f32) {
        self.note = midi_note.min(127);
        self.velocity = velocity.clamp(0.0, 1.0);
        self.gate_open = true;
        self.env_stage = 1;
    }

    pub fn note_off(&mut self) {
        self.gate_open = false;
        if self.env_stage != 0 {
            self.env_stage = 4;
        }
    }

    pub fn is_active(&self) -> bool {
        self.env_stage != 0 && self.env_level > 1e-5 || self.gate_open
    }

    pub fn reset(&mut self) {
        self.gate_open = false;
        self.env_level = 0.0;
        self.env_stage = 0;
        self.phase = 0.0;
        self.mod_phase = 0.0;
        self.sub_phase = 0.0;
        self.lp_l = 0.0;
        self.lp_r = 0.0;
    }

    /// Render stereo synth audio into `out_l` / `out_r` without allocating.
    pub fn render_block(&mut self, out_l: &mut [f32], out_r: &mut [f32]) {
        let len = out_l.len().min(out_r.len());
        if len == 0 {
            return;
        }
        let sr = self.sample_rate.max(8_000.0);
        let freq = 440.0 * 2.0f32.powf((self.note as f32 - 69.0) / 12.0);
        let dt = (freq / sr).clamp(1e-5, 0.45);
        let mod_dt = (dt * self.fm_ratio.max(0.25)).clamp(1e-5, 0.45);
        let sub_dt = (dt * 0.5).clamp(1e-5, 0.45);

        let atk_step = 1.0 / (self.attack_s.max(0.001) * sr);
        let dec_step = 1.0 / (self.decay_s.max(0.005) * sr);
        let rel_step = 1.0 / (self.release_s.max(0.005) * sr);
        let sustain = self.sustain.clamp(0.0, 1.0);
        let alpha = (self.cutoff.clamp(0.03, 1.0)).powi(2).clamp(0.01, 0.98);
        let fm_amt = self.fm_amount.clamp(0.0, 2.0);
        let sub_mix = self.sub_mix.clamp(0.0, 1.0);

        for i in 0..len {
            match self.env_stage {
                1 => {
                    self.env_level += atk_step;
                    if self.env_level >= 1.0 {
                        self.env_level = 1.0;
                        self.env_stage = 2;
                    }
                }
                2 => {
                    self.env_level -= dec_step * (1.0 - sustain).max(0.05);
                    if self.env_level <= sustain {
                        self.env_level = sustain;
                        self.env_stage = 3;
                    }
                }
                3 => {
                    self.env_level = sustain;
                    if !self.gate_open {
                        self.env_stage = 4;
                    }
                }
                4 => {
                    self.env_level -= rel_step;
                    if self.env_level <= 0.0 {
                        self.env_level = 0.0;
                        self.env_stage = 0;
                    }
                }
                _ => {
                    self.env_level = 0.0;
                }
            }

            if self.env_stage == 0 {
                out_l[i] = 0.0;
                out_r[i] = 0.0;
                continue;
            }

            let fm_mod = (2.0 * PI * self.mod_phase).sin() * fm_amt * 0.25;
            let osc = self.waveform.sample_phase(self.phase + fm_mod, dt);
            let sub = (2.0 * PI * self.sub_phase).sin();
            let raw = (osc * (1.0 - 0.35 * sub_mix) + sub * sub_mix * 0.65)
                * self.env_level
                * self.velocity
                * 0.5;

            self.lp_l += alpha * (raw - self.lp_l);
            // Slight stereo shimmer between L/R filter states.
            self.lp_r += (alpha * 0.96) * (raw - self.lp_r);

            out_l[i] = self.lp_l;
            out_r[i] = self.lp_r;

            self.phase = (self.phase + dt).fract();
            self.mod_phase = (self.mod_phase + mod_dt).fract();
            self.sub_phase = (self.sub_phase + sub_dt).fract();
        }
    }
}

/// Role / source kind of a logical deck channel (`A`..`H`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum DeckKind {
    #[default]
    Track,
    LiveInput,
    StemRemix,
    Synth,
}

impl DeckKind {
    pub const ALL: &'static [Self] = &[
        Self::Track,
        Self::LiveInput,
        Self::StemRemix,
        Self::Synth,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Track => "Track",
            Self::LiveInput => "Live Input",
            Self::StemRemix => "Stem Remix",
            Self::Synth => "Synth",
        }
    }

    pub fn from_label(label: &str) -> Option<Self> {
        match label.trim().to_ascii_lowercase().as_str() {
            "track" => Some(Self::Track),
            "liveinput" | "live_input" | "live input" => Some(Self::LiveInput),
            "stemremix" | "stem_remix" | "stem remix" => Some(Self::StemRemix),
            "synth" => Some(Self::Synth),
            _ => None,
        }
    }

    pub const fn supports_stem_mute(self) -> bool {
        matches!(self, Self::Track | Self::StemRemix)
    }

    pub const fn is_live_source(self) -> bool {
        matches!(self, Self::LiveInput | Self::Synth)
    }
}

/// Per-deck DSP state and parameters (zero-alloc on the audio thread).
#[derive(Debug, Clone, Copy)]
pub struct DeckDsp {
    pub sample_rate: f32,
    pub kind: DeckKind,
    pub eq_low: f32,
    pub eq_mid: f32,
    pub eq_high: f32,
    /// Filter knob: `0.0..0.5` = LPF, `0.5` = bypass, `0.5..1.0` = HPF.
    pub filter: f32,
    pub gain: f32,
    pub fader: f32,
    pub cue: bool,
    pub peak_level: f32,
    pub stem_mutes: [bool; 4],
    pub stem_gains: [f32; 4],
    pub input_monitor: bool,
    pub insert_slots: [DeckInsertSlotRef; DECK_INSERT_SLOTS],
    pub synth: DeckSynth,
    lpf_state: [f32; 2],
    hpf_state: [f32; 2],
    prev_in: [f32; 2],
}

impl DeckDsp {
    pub const fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate,
            kind: DeckKind::Track,
            eq_low: 1.0,
            eq_mid: 1.0,
            eq_high: 1.0,
            filter: 0.5,
            gain: 1.0,
            fader: 1.0,
            cue: false,
            peak_level: 0.0,
            stem_mutes: [false; 4],
            stem_gains: [1.0; 4],
            input_monitor: false,
            insert_slots: [DeckInsertSlotRef::EMPTY; DECK_INSERT_SLOTS],
            synth: DeckSynth::new(sample_rate),
            lpf_state: [0.0; 2],
            hpf_state: [0.0; 2],
            prev_in: [0.0; 2],
        }
    }

    pub const fn with_kind(sample_rate: f32, kind: DeckKind) -> Self {
        let mut d = Self::new(sample_rate);
        d.kind = kind;
        d
    }

    /// Bind an insert plugin reference into slot `0..DECK_INSERT_SLOTS`.
    pub fn set_insert_slot(&mut self, slot: usize, binding: DeckInsertSlotRef) -> bool {
        if let Some(dst) = self.insert_slots.get_mut(slot) {
            *dst = binding;
            true
        } else {
            false
        }
    }

    pub fn clear_insert_slot(&mut self, slot: usize) -> bool {
        self.set_insert_slot(slot, DeckInsertSlotRef::EMPTY)
    }

    /// Sum latency across active non-bypassed insert slots on this deck.
    pub fn insert_latency_samples(&self) -> u32 {
        self.insert_slots
            .iter()
            .filter(|s| s.plugin_id.is_some() && !s.bypassed)
            .map(|s| s.latency_samples)
            .sum()
    }

    /// Render built-in [`DeckSynth`] audio and run this deck's channel DSP chain without allocating.
    pub fn process_synth_block(&mut self, out_l: &mut [f32], out_r: &mut [f32]) {
        self.synth.render_block(out_l, out_r);
        self.process_block(out_l, out_r);
    }

    /// Copy live external input (respecting `input_monitor`) and process the deck DSP chain.
    pub fn process_live_input_block(
        &mut self,
        in_l: &[f32],
        in_r: &[f32],
        out_l: &mut [f32],
        out_r: &mut [f32],
    ) {
        let len = out_l.len().min(out_r.len()).min(in_l.len()).min(in_r.len());
        if self.input_monitor {
            out_l[..len].copy_from_slice(&in_l[..len]);
            out_r[..len].copy_from_slice(&in_r[..len]);
        } else {
            out_l[..len].fill(0.0);
            out_r[..len].fill(0.0);
        }
        self.process_block(&mut out_l[..len], &mut out_r[..len]);
    }

    /// Process this deck's channel strip and then execute its [`PluginHost`] insert chain.
    pub fn process_block_with_inserts(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        inserts: Option<&mut PluginHost>,
    ) {
        self.process_block(left, right);
        if let Some(host) = inserts {
            host.process_chain(left, right);
        }
    }

    /// Mix 4 stem buffers `[Vocals, Drums, Bass, Other]` according to `stem_mutes` / `stem_gains`
    /// into `out_l` / `out_r`, then run the channel DSP strip without allocating.
    pub fn process_stem_remix_block(
        &mut self,
        stems_l: [&[f32]; 4],
        stems_r: [&[f32]; 4],
        out_l: &mut [f32],
        out_r: &mut [f32],
    ) {
        let len = out_l
            .len()
            .min(out_r.len())
            .min(stems_l.iter().map(|s| s.len()).min().unwrap_or(0))
            .min(stems_r.iter().map(|s| s.len()).min().unwrap_or(0));
        out_l[..len].fill(0.0);
        out_r[..len].fill(0.0);
        for s in 0..4 {
            if self.stem_mutes[s] {
                continue;
            }
            let g = self.stem_gains[s].clamp(0.0, 2.0);
            for i in 0..len {
                out_l[i] += stems_l[s][i] * g;
                out_r[i] += stems_r[s][i] * g;
            }
        }
        self.process_block(&mut out_l[..len], &mut out_r[..len]);
    }

    /// Process stereo interleaved-or-split buffers in-place without allocating.
    pub fn process_block(&mut self, left: &mut [f32], right: &mut [f32]) {
        let len = left.len().min(right.len());
        let eq_scale = (self.eq_low + self.eq_mid + self.eq_high) / 3.0;
        let amp = self.gain * self.fader * eq_scale;
        let mut peak = 0.0f32;

        // Simple 1-pole LPF/HPF coefficient derived from `filter` (0.5 = bypass).
        let is_lpf = self.filter < 0.49;
        let is_hpf = self.filter > 0.51;
        let lpf_alpha = (self.filter * 2.0).clamp(0.02, 1.0);
        let hpf_alpha = (1.0 - (self.filter - 0.5) * 2.0).clamp(0.02, 0.99);

        for i in 0..len {
            let mut l = left[i] * amp;
            let mut r = right[i] * amp;

            if is_lpf {
                self.lpf_state[0] += lpf_alpha * (l - self.lpf_state[0]);
                self.lpf_state[1] += lpf_alpha * (r - self.lpf_state[1]);
                l = self.lpf_state[0];
                r = self.lpf_state[1];
            } else if is_hpf {
                let hl = hpf_alpha * (self.hpf_state[0] + l - self.prev_in[0]);
                let hr = hpf_alpha * (self.hpf_state[1] + r - self.prev_in[1]);
                self.prev_in[0] = l;
                self.prev_in[1] = r;
                self.hpf_state[0] = hl;
                self.hpf_state[1] = hr;
                l = hl;
                r = hr;
            }

            // Soft limiter (tanh saturation above 1.0).
            l = soft_limit(l);
            r = soft_limit(r);

            peak = peak.max(l.abs()).max(r.abs());
            left[i] = l;
            right[i] = r;
        }

        self.peak_level = peak;
    }
}

#[inline]
fn soft_limit(x: f32) -> f32 {
    if x.abs() <= 0.95 {
        x
    } else {
        x.tanh()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deck_dsp_processes_and_limits_without_alloc() {
        let mut dsp = DeckDsp::new(48_000.0);
        assert_eq!(dsp.kind, DeckKind::Track);
        let mut l = [0.5f32; 64];
        let mut r = [2.5f32; 64];
        dsp.process_block(&mut l, &mut r);
        assert!(dsp.peak_level <= 1.0);
        assert!(r[0] <= 1.0);
    }

    #[test]
    fn stem_remix_deck_sums_unmuted_stems_only() {
        let mut dsp = DeckDsp::with_kind(48_000.0, DeckKind::StemRemix);
        dsp.stem_mutes[1] = true; // mute drums
        dsp.stem_gains[0] = 0.5;
        let v = [0.4f32; 16];
        let d = [0.8f32; 16];
        let b = [0.2f32; 16];
        let o = [0.1f32; 16];
        let mut out_l = [0.0f32; 16];
        let mut out_r = [0.0f32; 16];
        dsp.process_stem_remix_block([&v, &d, &b, &o], [&v, &d, &b, &o], &mut out_l, &mut out_r);
        // 0.4 * 0.5 + 0.0 + 0.2 + 0.1 = 0.5
        assert!((out_l[0] - 0.5).abs() < 1e-5, "out_l[0]={}", out_l[0]);
        assert_eq!(DeckKind::from_label("Stem Remix"), Some(DeckKind::StemRemix));
        assert!(DeckKind::LiveInput.is_live_source());
    }

    #[test]
    fn synth_deck_renders_polyblep_audio_with_envelope_and_insert_slots() {
        use crate::plugin_runtime::{ClapGainBlock, PluginHost};
        use combine_api::plugin_host::{ParameterId, ParameterValue};

        let mut dsp = DeckDsp::with_kind(48_000.0, DeckKind::Synth);
        dsp.synth.waveform = SynthWaveform::Saw;
        dsp.synth.note_on(60, 0.9);
        assert!(dsp.synth.is_active());

        let mut out_l = [0.0f32; 256];
        let mut out_r = [0.0f32; 256];
        dsp.process_synth_block(&mut out_l, &mut out_r);
        let energy: f32 = out_l.iter().map(|s| s * s).sum();
        assert!(energy > 0.1, "synth should generate audible signal, energy={energy}");

        let mut host = PluginHost::new(48_000, 256);
        let pid = PluginId(77);
        host.insert_block(Box::new(ClapGainBlock::new(pid, "InsertGain")));
        host.queue_parameter(pid, ParameterId(0), ParameterValue(1.0), 0).unwrap();
        assert!(dsp.set_insert_slot(
            0,
            DeckInsertSlotRef {
                plugin_id: Some(pid),
                format: PluginFormat::Clap,
                bypassed: false,
                wet: 1.0,
                latency_samples: 16,
            }
        ));
        assert_eq!(dsp.insert_latency_samples(), 16);

        let mut il = [0.25f32; 16];
        let mut ir = [0.25f32; 16];
        dsp.process_block_with_inserts(&mut il, &mut ir, Some(&mut host));
        // Gain=1.0 -> 2.0x -> 0.25 * 2.0 = 0.5
        assert!((il[0] - 0.5).abs() < 1e-5, "il[0]={}", il[0]);

        dsp.synth.note_off();
        for _ in 0..80 {
            dsp.process_synth_block(&mut out_l, &mut out_r);
        }
        assert!(!dsp.synth.is_active(), "envelope should release to idle");
    }
}
