//! Clean-room Maschine generator DSP cores (`DrumSynthVoice`, `BassSynthVoice`, `AudioLoopEngine`).
//!
//! All processors enforce finite non-NaN output invariants and zero heap allocations
//! inside `process_sample` / `process_block`.

use crate::dsp::{midi_to_hz, Waveform};
use crate::sample_bank::SampleBuffer;
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;
use std::sync::Arc;

#[inline]
fn flush_denormal(x: f64) -> f64 {
    if !x.is_finite() || x.abs() < 1e-18 {
        0.0
    } else {
        x
    }
}

#[inline]
fn sanitize_f32(x: f64) -> f32 {
    if x.is_finite() {
        x as f32
    } else {
        0.0
    }
}

/// Deterministic 32-bit xorshift PRNG for real-time drum/percussion noise (no heap, no locks).
#[derive(Clone, Copy, Debug)]
struct FastRng {
    state: u32,
}

impl FastRng {
    fn new(seed: u32) -> Self {
        Self {
            state: seed.max(1),
        }
    }

    #[inline]
    fn next_bipolar(&mut self) -> f64 {
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.state = x;
        // Map u32 -> [-1.0, 1.0]
        (x as f64 / u32::MAX as f64) * 2.0 - 1.0
    }
}

/// TPT State-Variable Filter (Zavalishin/Simper) for zero-delay feedback filtering.
#[derive(Clone, Copy, Debug, Default)]
struct SvfCore {
    g: f64,
    k: f64,
    a1: f64,
    a2: f64,
    a3: f64,
    ic1: f64,
    ic2: f64,
}

impl SvfCore {
    fn reset(&mut self) {
        self.ic1 = 0.0;
        self.ic2 = 0.0;
    }

    #[inline]
    fn set(&mut self, sr: f64, cutoff_hz: f64, q: f64) {
        let sr = sr.max(8_000.0);
        let hz = cutoff_hz.clamp(20.0, sr * 0.45);
        self.g = (PI * hz / sr).tan();
        self.k = 1.0 / q.clamp(0.25, 16.0);
        self.a1 = 1.0 / (1.0 + self.g * (self.g + self.k));
        self.a2 = self.g * self.a1;
        self.a3 = self.g * self.a2;
    }

    /// Returns `(lowpass, bandpass, highpass)`.
    #[inline]
    fn tick(&mut self, x: f64) -> (f64, f64, f64) {
        let v3 = x - self.ic2;
        let v1 = self.a1 * self.ic1 + self.a2 * v3;
        let v2 = self.ic2 + self.a2 * self.ic1 + self.a3 * v3;
        self.ic1 = flush_denormal(2.0 * v1 - self.ic1);
        self.ic2 = flush_denormal(2.0 * v2 - self.ic2);
        (v2, v1, x - self.k * v1 - v2)
    }
}

// ---------------------------------------------------------------------------
// 1. Maschine Drum Synth Engines
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DrumSynthKind {
    Kick,
    Snare,
    HiHat,
    Tom,
    Perc,
    Cymbal,
}

impl DrumSynthKind {
    pub const ALL: [Self; 6] = [
        Self::Kick,
        Self::Snare,
        Self::HiHat,
        Self::Tom,
        Self::Perc,
        Self::Cymbal,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Kick => "Kick",
            Self::Snare => "Snare",
            Self::HiHat => "HiHat",
            Self::Tom => "Tom",
            Self::Perc => "Perc",
            Self::Cymbal => "Cymbal",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct DrumSynthParams {
    pub kind: DrumSynthKind,
    /// Pitch offset in semitones (`-24.0..=24.0`).
    pub tune: f32,
    /// Normalized decay (`0.0..=1.0`).
    pub decay: f32,
    /// Pitch sweep / transient punch (`0.0..=1.0`).
    pub punch: f32,
    /// Spectral brightness / FM tone (`0.0..=1.0`).
    pub tone: f32,
    /// Snare wire / metallic rattle (`0.0..=1.0`).
    pub snap: f32,
    /// Analog saturation drive (`0.0..=1.0`).
    pub drive: f32,
    /// Output gain (`0.0..=2.0`).
    pub gain: f32,
}

impl DrumSynthParams {
    pub fn for_kind(kind: DrumSynthKind) -> Self {
        match kind {
            DrumSynthKind::Kick => Self::kick(),
            DrumSynthKind::Snare => Self::snare(),
            DrumSynthKind::HiHat => Self::hihat(),
            DrumSynthKind::Tom => Self::tom(),
            DrumSynthKind::Perc => Self::perc(),
            DrumSynthKind::Cymbal => Self::cymbal(),
        }
    }

    pub fn kick() -> Self {
        Self {
            kind: DrumSynthKind::Kick,
            tune: 0.0,
            decay: 0.55,
            punch: 0.70,
            tone: 0.40,
            snap: 0.25,
            drive: 0.25,
            gain: 1.0,
        }
    }

    pub fn snare() -> Self {
        Self {
            kind: DrumSynthKind::Snare,
            tune: 0.0,
            decay: 0.45,
            punch: 0.55,
            tone: 0.55,
            snap: 0.70,
            drive: 0.15,
            gain: 1.0,
        }
    }

    pub fn hihat() -> Self {
        Self {
            kind: DrumSynthKind::HiHat,
            tune: 0.0,
            decay: 0.22,
            punch: 0.40,
            tone: 0.65,
            snap: 0.50,
            drive: 0.10,
            gain: 0.85,
        }
    }

    pub fn tom() -> Self {
        Self {
            kind: DrumSynthKind::Tom,
            tune: 0.0,
            decay: 0.50,
            punch: 0.60,
            tone: 0.45,
            snap: 0.15,
            drive: 0.18,
            gain: 1.0,
        }
    }

    pub fn perc() -> Self {
        Self {
            kind: DrumSynthKind::Perc,
            tune: 0.0,
            decay: 0.35,
            punch: 0.65,
            tone: 0.60,
            snap: 0.35,
            drive: 0.15,
            gain: 0.95,
        }
    }

    pub fn cymbal() -> Self {
        Self {
            kind: DrumSynthKind::Cymbal,
            tune: 0.0,
            decay: 0.78,
            punch: 0.50,
            tone: 0.70,
            snap: 0.55,
            drive: 0.10,
            gain: 0.85,
        }
    }
}

impl Default for DrumSynthParams {
    fn default() -> Self {
        Self::kick()
    }
}

const METALLIC_RATIOS: [f64; 6] = [1.0, 1.342, 1.635, 1.987, 2.412, 2.863];

/// Clean-room synthesized drum voice covering Kick, Snare, HiHat, Tom, Perc, and Cymbal.
#[derive(Clone, Debug)]
pub struct DrumSynthVoice {
    sample_rate: f64,
    params: DrumSynthParams,
    active: bool,
    choking: bool,
    choke_gain: f64,
    velocity: f64,
    phase: [f64; 6],
    env_amp: f64,
    env_pitch: f64,
    env_noise: f64,
    click_env: f64,
    svf_l: SvfCore,
    svf_r: SvfCore,
    svf_band: SvfCore,
    rng: FastRng,
}

impl DrumSynthVoice {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            sample_rate: sample_rate.max(8_000.0),
            params: DrumSynthParams::default(),
            active: false,
            choking: false,
            choke_gain: 1.0,
            velocity: 1.0,
            phase: [0.0; 6],
            env_amp: 0.0,
            env_pitch: 0.0,
            env_noise: 0.0,
            click_env: 0.0,
            svf_l: SvfCore::default(),
            svf_r: SvfCore::default(),
            svf_band: SvfCore::default(),
            rng: FastRng::new(0x5EED_CAFE),
        }
    }

    pub fn set_sample_rate(&mut self, sample_rate: f64) {
        self.sample_rate = sample_rate.max(8_000.0);
        self.configure_filters();
    }

    pub fn set_params(&mut self, params: DrumSynthParams) {
        self.params = params;
        self.configure_filters();
    }

    pub fn params(&self) -> DrumSynthParams {
        self.params
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn reset(&mut self) {
        self.active = false;
        self.choking = false;
        self.choke_gain = 1.0;
        self.phase = [0.0; 6];
        self.env_amp = 0.0;
        self.env_pitch = 0.0;
        self.env_noise = 0.0;
        self.click_env = 0.0;
        self.svf_l.reset();
        self.svf_r.reset();
        self.svf_band.reset();
    }

    pub fn trigger(&mut self, velocity: f32) {
        self.active = true;
        self.choking = false;
        self.choke_gain = 1.0;
        self.velocity = velocity.clamp(0.05, 1.0) as f64;
        self.phase = [0.0; 6];
        self.env_amp = 1.0;
        self.env_pitch = 1.0;
        self.env_noise = 1.0;
        self.click_env = 1.0;
        self.svf_l.reset();
        self.svf_r.reset();
        self.svf_band.reset();
        self.configure_filters();
    }

    pub fn trigger_with(&mut self, params: DrumSynthParams, velocity: f32) {
        self.params = params;
        self.trigger(velocity);
    }

    /// Triggers a fast 2 ms exponential choke fadeout (used for HiHat choke groups).
    pub fn choke(&mut self) {
        if self.active {
            self.choking = true;
        }
    }

    fn configure_filters(&mut self) {
        let tone = self.params.tone.clamp(0.0, 1.0) as f64;
        let sr = self.sample_rate;
        match self.params.kind {
            DrumSynthKind::Kick | DrumSynthKind::Tom => {
                let lp_hz = 400.0 + tone * 5_600.0;
                self.svf_l.set(sr, lp_hz, 0.85);
                self.svf_r.set(sr, lp_hz, 0.85);
            }
            DrumSynthKind::Snare => {
                let hp_hz = 900.0 + tone * 2_600.0;
                let bp_hz = 1_600.0 + tone * 3_400.0;
                self.svf_l.set(sr, hp_hz, 0.9);
                self.svf_r.set(sr, hp_hz, 0.9);
                self.svf_band.set(sr, bp_hz, 1.35);
            }
            DrumSynthKind::HiHat => {
                let hp_hz = 4_200.0 + tone * 6_500.0;
                let bp_hz = 6_500.0 + tone * 5_000.0;
                self.svf_l.set(sr, hp_hz, 1.15);
                self.svf_r.set(sr, hp_hz * 1.03, 1.15);
                self.svf_band.set(sr, bp_hz, 1.8);
            }
            DrumSynthKind::Perc => {
                let bp_hz = 600.0 + tone * 4_200.0;
                self.svf_l.set(sr, bp_hz, 1.2);
                self.svf_r.set(sr, bp_hz * 1.02, 1.2);
            }
            DrumSynthKind::Cymbal => {
                let hp_hz = 2_400.0 + tone * 5_200.0;
                let bp_hz = 4_800.0 + tone * 4_800.0;
                self.svf_l.set(sr, hp_hz, 0.95);
                self.svf_r.set(sr, hp_hz * 1.04, 0.95);
                self.svf_band.set(sr, bp_hz, 1.4);
            }
        }
    }

    #[inline]
    pub fn process_sample(&mut self) -> (f32, f32) {
        if !self.active {
            return (0.0, 0.0);
        }

        let sr = self.sample_rate;
        let tune_ratio = 2.0f64.powf((self.params.tune.clamp(-24.0, 24.0) as f64) / 12.0);
        let decay_norm = self.params.decay.clamp(0.0, 1.0) as f64;
        let punch = self.params.punch.clamp(0.0, 1.0) as f64;
        let tone = self.params.tone.clamp(0.0, 1.0) as f64;
        let snap = self.params.snap.clamp(0.0, 1.0) as f64;
        let drive = self.params.drive.clamp(0.0, 1.0) as f64;

        let amp_tau_s = match self.params.kind {
            DrumSynthKind::Kick => 0.045 + decay_norm * 0.75,
            DrumSynthKind::Snare => 0.040 + decay_norm * 0.48,
            DrumSynthKind::HiHat => 0.014 + decay_norm.powf(1.6) * 0.45,
            DrumSynthKind::Tom => 0.055 + decay_norm * 0.65,
            DrumSynthKind::Perc => 0.025 + decay_norm * 0.42,
            DrumSynthKind::Cymbal => 0.140 + decay_norm * 1.95,
        };
        let amp_coef = (-1.0 / (amp_tau_s * sr)).exp();
        let pitch_coef = (-1.0 / ((0.008 + punch * 0.045) * sr)).exp();
        let noise_coef = (-1.0 / ((0.020 + decay_norm * 0.32) * sr)).exp();
        let click_coef = (-1.0 / (0.0025 * sr)).exp();

        self.env_amp *= amp_coef;
        self.env_pitch *= pitch_coef;
        self.env_noise *= noise_coef;
        self.click_env *= click_coef;

        if self.choking {
            self.choke_gain *= (-1.0 / (0.002 * sr)).exp();
            if self.choke_gain < 1e-4 {
                self.active = false;
                return (0.0, 0.0);
            }
        }

        let (mut l, mut r) = match self.params.kind {
            DrumSynthKind::Kick => {
                let base_hz = 49.0 * tune_ratio;
                let sweep_hz = (95.0 + punch * 240.0) * tune_ratio;
                let freq = base_hz + sweep_hz * self.env_pitch.powf(1.35);
                self.phase[0] = (self.phase[0] + freq / sr).rem_euclid(1.0);
                let body = (2.0 * PI * self.phase[0]).sin();
                let sub2 = (4.0 * PI * self.phase[0]).sin() * (0.08 + tone * 0.15);
                let click = self.rng.next_bipolar() * self.click_env * (0.12 + punch * 0.35);
                let raw = (body + sub2) * self.env_amp + click;
                let (lp, _, _) = self.svf_l.tick(raw);
                let shaped = (raw * (1.0 - tone * 0.2) + lp * (tone * 0.2 + 0.35))
                    * (1.0 + drive * 3.5);
                let out = (shaped.tanh() / (1.0 + drive * 0.9)).clamp(-1.5, 1.5);
                (out, out)
            }
            DrumSynthKind::Snare => {
                let body_hz = 185.0 * tune_ratio * (1.0 + punch * 0.65 * self.env_pitch);
                let mode2_hz = body_hz * (1.58 + tone * 0.18);
                self.phase[0] = (self.phase[0] + body_hz / sr).rem_euclid(1.0);
                self.phase[1] = (self.phase[1] + mode2_hz / sr).rem_euclid(1.0);
                let body = ((2.0 * PI * self.phase[0]).sin() * 0.7
                    + (2.0 * PI * self.phase[1]).sin() * 0.3)
                    * self.env_amp.powf(1.25);

                let noise = self.rng.next_bipolar();
                let (_, bp_n, _) = self.svf_band.tick(noise);
                let (_, _, hp_n) = self.svf_l.tick(noise);
                let wires = (bp_n * 0.6 + hp_n * 0.4) * self.env_noise * (0.25 + snap * 1.15);
                let strike = noise * self.click_env * punch * 0.3;

                let mix_l = (body * (1.1 - snap * 0.35) + wires + strike) * (1.0 + drive * 2.5);
                let mix_r = (body * (1.1 - snap * 0.35) + wires * 0.96 - strike * 0.5)
                    * (1.0 + drive * 2.5);
                (mix_l.tanh(), mix_r.tanh())
            }
            DrumSynthKind::HiHat => {
                let base_hz = 315.0 * tune_ratio;
                let fm_depth = 0.25 + tone * 1.8;
                let mut metal_sum = 0.0;
                for i in 0..6 {
                    let f = base_hz * METALLIC_RATIOS[i];
                    self.phase[i] = (self.phase[i] + f / sr).rem_euclid(1.0);
                    let prev_mod = if i == 0 {
                        0.0
                    } else {
                        (2.0 * PI * self.phase[i - 1]).sin() * fm_depth
                    };
                    let sq = (2.0 * PI * self.phase[i] + prev_mod).sin().signum();
                    metal_sum += sq;
                }
                metal_sum *= 1.0 / 6.0;
                let noise = self.rng.next_bipolar() * (0.25 + snap * 0.55);
                let exc = (metal_sum * 0.72 + noise) * self.env_amp;
                let (_, bp, _) = self.svf_band.tick(exc);
                let (_, _, hp_l) = self.svf_l.tick(exc + bp * 0.35);
                let (_, _, hp_r) = self.svf_r.tick(exc - bp * 0.35);
                let gain_drv = 1.0 + drive * 2.0;
                ((hp_l * gain_drv).tanh(), (hp_r * gain_drv).tanh())
            }
            DrumSynthKind::Tom => {
                let base_hz = 108.0 * tune_ratio;
                let freq = base_hz * (1.0 + punch * 1.15 * self.env_pitch);
                self.phase[0] = (self.phase[0] + freq / sr).rem_euclid(1.0);
                self.phase[1] = (self.phase[1] + (freq * 1.54) / sr).rem_euclid(1.0);
                let body = (2.0 * PI * self.phase[0]).sin() * 0.78
                    + (2.0 * PI * self.phase[1]).sin() * (0.14 + tone * 0.22);
                let transient = self.rng.next_bipolar() * self.click_env * punch * 0.22;
                let (lp, _, _) = self.svf_l.tick(body * self.env_amp + transient);
                let out = (lp * (1.0 + drive * 2.5)).tanh();
                (out, out)
            }
            DrumSynthKind::Perc => {
                let car_hz = 260.0 * tune_ratio * (1.0 + punch * 0.45 * self.env_pitch);
                let mod_ratio = 1.414 + tone * 2.35;
                self.phase[0] = (self.phase[0] + car_hz / sr).rem_euclid(1.0);
                self.phase[1] = (self.phase[1] + (car_hz * mod_ratio) / sr).rem_euclid(1.0);
                let fm_index = (0.6 + punch * 4.5) * self.env_pitch;
                let fm_sig =
                    (2.0 * PI * self.phase[0] + fm_index * (2.0 * PI * self.phase[1]).sin()).sin();
                let shaker = self.rng.next_bipolar() * snap * 0.45 * self.env_noise;
                let (_, bp, _) = self.svf_l.tick(fm_sig * self.env_amp + shaker);
                let out = ((fm_sig * self.env_amp * 0.65 + bp * 0.55) * (1.0 + drive * 2.2)).tanh();
                (out, out * 0.96)
            }
            DrumSynthKind::Cymbal => {
                let base_hz = 225.0 * tune_ratio;
                let fm_depth = 0.6 + tone * 2.4;
                let mut metal = 0.0;
                for i in 0..6 {
                    let f = base_hz * METALLIC_RATIOS[i] * (1.0 + 0.02 * i as f64);
                    self.phase[i] = (self.phase[i] + f / sr).rem_euclid(1.0);
                    let m = (2.0 * PI * self.phase[(i + 5) % 6]).sin() * fm_depth;
                    metal += (2.0 * PI * self.phase[i] + m).sin();
                }
                metal *= 1.0 / 6.0;
                let noise = self.rng.next_bipolar() * (0.3 + snap * 0.5);
                let strike = self.rng.next_bipolar() * self.click_env * punch * 0.35;
                let raw = (metal * 0.7 + noise) * self.env_amp + strike;
                let (_, bp, _) = self.svf_band.tick(raw);
                let (_, _, hp_l) = self.svf_l.tick(raw + bp * 0.4);
                let (_, _, hp_r) = self.svf_r.tick(raw - bp * 0.4);
                let drv = 1.0 + drive * 1.6;
                ((hp_l * drv).tanh(), (hp_r * drv).tanh())
            }
        };

        let out_gain = self.velocity * (self.params.gain.clamp(0.0, 2.0) as f64) * self.choke_gain;
        l = flush_denormal(l * out_gain);
        r = flush_denormal(r * out_gain);

        if self.env_amp < 1e-4 && self.env_noise < 1e-4 && self.click_env < 1e-4 {
            self.active = false;
        }

        (sanitize_f32(l), sanitize_f32(r))
    }

    pub fn process_block(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let (ol, or) = self.process_sample();
            *l = ol;
            *r = or;
        }
    }
}

// ---------------------------------------------------------------------------
// 2. Maschine Analog Monophonic BassSynth
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct BassSynthParams {
    pub sub_level: f32,
    pub saw_level: f32,
    pub square_level: f32,
    pub cutoff_hz: f32,
    pub resonance: f32,
    pub env_mod: f32,
    pub decay_s: f32,
    pub drive: f32,
    pub glide_s: f32,
    pub gain: f32,
}

impl Default for BassSynthParams {
    fn default() -> Self {
        Self {
            sub_level: 0.50,
            saw_level: 0.75,
            square_level: 0.35,
            cutoff_hz: 680.0,
            resonance: 0.35,
            env_mod: 0.65,
            decay_s: 0.30,
            drive: 0.25,
            glide_s: 0.02,
            gain: 0.90,
        }
    }
}

/// Clean-room analog monophonic bass synthesizer (Sub + Saw + Square, 24dB SVF, drive, glide).
#[derive(Clone, Debug)]
pub struct BassSynthVoice {
    sample_rate: f64,
    params: BassSynthParams,
    active_note: Option<u8>,
    gate_open: bool,
    current_hz: f64,
    target_hz: f64,
    velocity: f64,
    phase_main: f64,
    phase_sub: f64,
    amp_env: f64,
    filt_env: f64,
    svf_a: SvfCore,
    svf_b: SvfCore,
    coef_countdown: usize,
}

impl BassSynthVoice {
    pub fn new(sample_rate: f64) -> Self {
        let sr = sample_rate.max(8_000.0);
        Self {
            sample_rate: sr,
            params: BassSynthParams::default(),
            active_note: None,
            gate_open: false,
            current_hz: midi_to_hz(36),
            target_hz: midi_to_hz(36),
            velocity: 1.0,
            phase_main: 0.0,
            phase_sub: 0.0,
            amp_env: 0.0,
            filt_env: 0.0,
            svf_a: SvfCore::default(),
            svf_b: SvfCore::default(),
            coef_countdown: 0,
        }
    }

    pub fn set_sample_rate(&mut self, sample_rate: f64) {
        self.sample_rate = sample_rate.max(8_000.0);
    }

    pub fn set_params(&mut self, params: BassSynthParams) {
        self.params = params;
    }

    pub fn params(&self) -> BassSynthParams {
        self.params
    }

    pub fn is_active(&self) -> bool {
        self.gate_open || self.amp_env > 1e-4
    }

    pub fn current_hz(&self) -> f64 {
        self.current_hz
    }

    pub fn reset(&mut self) {
        self.active_note = None;
        self.gate_open = false;
        self.phase_main = 0.0;
        self.phase_sub = 0.0;
        self.amp_env = 0.0;
        self.filt_env = 0.0;
        self.svf_a.reset();
        self.svf_b.reset();
        self.coef_countdown = 0;
    }

    pub fn note_on(&mut self, midi_note: u8, velocity: f32) {
        let hz = midi_to_hz(midi_note);
        let was_active = self.is_active();
        self.active_note = Some(midi_note);
        self.target_hz = hz;
        if !was_active || self.params.glide_s <= 1e-4 {
            self.current_hz = hz;
        }
        self.velocity = velocity.clamp(0.05, 1.0) as f64;
        self.gate_open = true;
        self.filt_env = 1.0;
        self.coef_countdown = 0;
    }

    pub fn note_off(&mut self, midi_note: u8) {
        if self.active_note == Some(midi_note) {
            self.gate_open = false;
        }
    }

    pub fn all_notes_off(&mut self) {
        self.gate_open = false;
        self.active_note = None;
    }

    #[inline]
    pub fn process_sample(&mut self) -> (f32, f32) {
        if !self.is_active() {
            return (0.0, 0.0);
        }

        let sr = self.sample_rate;
        let glide_s = self.params.glide_s.clamp(0.0, 2.0) as f64;
        if glide_s > 1e-4 && (self.current_hz - self.target_hz).abs() > 1e-4 {
            let coef = (-1.0 / (glide_s * sr)).exp();
            // Log-domain pitch glide feels musical across octaves
            let log_cur = self.current_hz.max(10.0).ln();
            let log_tgt = self.target_hz.max(10.0).ln();
            self.current_hz = (coef * log_cur + (1.0 - coef) * log_tgt).exp();
        } else {
            self.current_hz = self.target_hz;
        }

        // Amp envelope (fast 1.5 ms attack, sustain while gated, decay/release)
        if self.gate_open {
            let att_coef = (-1.0 / (0.0015 * sr)).exp();
            self.amp_env = att_coef * self.amp_env + (1.0 - att_coef) * 1.0;
        } else {
            let rel_s = (self.params.decay_s.clamp(0.02, 3.0) as f64 * 0.45).max(0.015);
            let rel_coef = (-1.0 / (rel_s * sr)).exp();
            self.amp_env *= rel_coef;
        }

        let decay_s = self.params.decay_s.clamp(0.02, 3.0) as f64;
        let filt_coef = (-1.0 / (decay_s * sr)).exp();
        self.filt_env *= filt_coef;

        // Oscillators
        let dt_main = (self.current_hz / sr).clamp(0.0, 0.45);
        let dt_sub = (0.5 * self.current_hz / sr).clamp(0.0, 0.45);
        self.phase_main = (self.phase_main + dt_main).rem_euclid(1.0);
        self.phase_sub = (self.phase_sub + dt_sub).rem_euclid(1.0);

        let saw = Waveform::Saw.sample_phase(self.phase_main, dt_main);
        let sq = Waveform::Square.sample_phase(self.phase_main, dt_main);
        let sub = Waveform::Sine.sample_phase(self.phase_sub, dt_sub);

        let osc = sub * self.params.sub_level.clamp(0.0, 1.5) as f64
            + saw * self.params.saw_level.clamp(0.0, 1.5) as f64
            + sq * self.params.square_level.clamp(0.0, 1.5) as f64;

        // Update 24 dB/oct dual-SVF filter coefficients at 8-sample control rate
        if self.coef_countdown == 0 {
            self.coef_countdown = 7;
            let base_hz = self.params.cutoff_hz.clamp(30.0, 18_000.0) as f64;
            let env_oct = self.params.env_mod.clamp(0.0, 1.0) as f64 * 4.5 * self.filt_env;
            let mod_hz = (base_hz * 2.0f64.powf(env_oct)).clamp(30.0, sr * 0.44);
            let q = 0.65 + self.params.resonance.clamp(0.0, 1.0) as f64 * 6.5;
            self.svf_a.set(sr, mod_hz, q);
            self.svf_b.set(sr, mod_hz, q.min(2.2));
        } else {
            self.coef_countdown -= 1;
        }

        let (lp1, _, _) = self.svf_a.tick(osc * 0.55);
        let (lp2, _, _) = self.svf_b.tick(lp1);

        let drive = self.params.drive.clamp(0.0, 1.0) as f64;
        let pre_drive = lp2 * (1.0 + drive * 4.5);
        // Subtle asymmetric analog saturation
        let saturated = (pre_drive + 0.08 * drive * pre_drive * pre_drive).tanh()
            / (1.0 + drive * 0.55);

        let out = flush_denormal(
            saturated * self.amp_env * self.velocity * self.params.gain.clamp(0.0, 2.0) as f64,
        );
        let s = sanitize_f32(out);
        (s, s)
    }

    pub fn process_block(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let (ol, or) = self.process_sample();
            *l = ol;
            *r = or;
        }
    }
}

// ---------------------------------------------------------------------------
// 3. Maschine Tempo-Locked AudioLoop Engine
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct AudioLoopParams {
    /// Host project tempo (BPM).
    pub bpm: f32,
    /// Number of musical beats represented by the loaded `SampleBuffer` (e.g., 4.0 = 1 bar).
    pub source_beats: f32,
    /// Independent pitch shift in semitones (`-24.0..=24.0`).
    pub pitch_semi: f32,
    /// `true` = continuous Loop mode, `false` = Gate mode (stops on `release()`).
    pub loop_mode: bool,
    /// Gate / loop-edge fade time in milliseconds.
    pub fade_ms: f32,
    /// Output gain (`0.0..=2.0`).
    pub gain: f32,
    /// Play buffer in reverse.
    pub reverse: bool,
}

impl Default for AudioLoopParams {
    fn default() -> Self {
        Self {
            bpm: 120.0,
            source_beats: 4.0,
            pitch_semi: 0.0,
            loop_mode: true,
            fade_ms: 5.0,
            gain: 1.0,
            reverse: false,
        }
    }
}

/// Zero-allocation tempo-locked beat-synced Loop/Gate reader over `SampleBuffer`
/// with independent pitch-shift/time-stretch via dual Hann-windowed overlap-add grains.
#[derive(Clone, Debug)]
pub struct AudioLoopEngine {
    host_sr: f64,
    params: AudioLoopParams,
    buffer: Option<Arc<SampleBuffer>>,
    playing: bool,
    gate_open: bool,
    env_gain: f64,
    /// Current transport position in source frames `[0.0, frames)`.
    playhead_frame: f64,
    /// Dual-grain phase in `[0.0, 1.0)` (grain B is offset by +0.5).
    grain_phase: f64,
    grain_origin_a: f64,
    grain_origin_b: f64,
}

impl AudioLoopEngine {
    pub fn new(host_sample_rate: f64) -> Self {
        Self {
            host_sr: host_sample_rate.max(8_000.0),
            params: AudioLoopParams::default(),
            buffer: None,
            playing: false,
            gate_open: false,
            env_gain: 0.0,
            playhead_frame: 0.0,
            grain_phase: 0.0,
            grain_origin_a: 0.0,
            grain_origin_b: 0.0,
        }
    }

    pub fn set_sample_rate(&mut self, sample_rate: f64) {
        self.host_sr = sample_rate.max(8_000.0);
    }

    pub fn set_buffer(&mut self, buffer: Option<Arc<SampleBuffer>>) {
        self.buffer = buffer;
        self.playhead_frame = 0.0;
        self.grain_phase = 0.0;
        self.grain_origin_a = 0.0;
        self.grain_origin_b = 0.0;
    }

    pub fn set_params(&mut self, params: AudioLoopParams) {
        self.params = params;
    }

    pub fn params(&self) -> AudioLoopParams {
        self.params
    }

    pub fn is_playing(&self) -> bool {
        self.playing && self.buffer.as_ref().is_some_and(|b| b.frames > 0)
    }

    pub fn playhead_norm(&self) -> f32 {
        let Some(buf) = &self.buffer else {
            return 0.0;
        };
        if buf.frames == 0 {
            return 0.0;
        }
        (self.playhead_frame / buf.frames as f64).clamp(0.0, 1.0) as f32
    }

    /// Triggers playback from a beat offset within `[0, source_beats)`.
    pub fn trigger(&mut self, start_beat: f64) {
        self.seek_beat(start_beat);
        self.playing = self.buffer.as_ref().is_some_and(|b| b.frames > 0);
        self.gate_open = true;
    }

    pub fn seek_beat(&mut self, beat: f64) {
        let Some(buf) = &self.buffer else {
            self.playhead_frame = 0.0;
            return;
        };
        if buf.frames == 0 {
            self.playhead_frame = 0.0;
            return;
        }
        let beats = (self.params.source_beats.max(0.25)) as f64;
        let norm = (beat / beats).rem_euclid(1.0);
        let pos = if self.params.reverse {
            (1.0 - norm) * (buf.frames - 1) as f64
        } else {
            norm * buf.frames as f64
        };
        self.playhead_frame = pos;
        self.grain_phase = 0.0;
        self.grain_origin_a = pos;
        self.grain_origin_b = pos;
    }

    /// Releases gate (in Gate mode fades out over `fade_ms`; in Loop mode ignored until `stop()`).
    pub fn release(&mut self) {
        if !self.params.loop_mode {
            self.gate_open = false;
        }
    }

    pub fn stop(&mut self) {
        self.gate_open = false;
        self.playing = false;
        self.env_gain = 0.0;
    }

    #[inline]
    fn sample_interp(buf: &SampleBuffer, frame_pos: f64, loop_wrap: bool) -> (f64, f64) {
        let n = buf.frames;
        if n == 0 {
            return (0.0, 0.0);
        }
        let wrapped = if loop_wrap {
            frame_pos.rem_euclid(n as f64)
        } else {
            if frame_pos < 0.0 || frame_pos >= n as f64 {
                return (0.0, 0.0);
            }
            frame_pos
        };
        let i0 = (wrapped.floor() as usize).min(n - 1);
        let i1 = if loop_wrap {
            (i0 + 1) % n
        } else {
            (i0 + 1).min(n - 1)
        };
        let frac = wrapped - i0 as f64;
        let d = &buf.data;
        let l = d[i0 * 2] as f64 + (d[i1 * 2] as f64 - d[i0 * 2] as f64) * frac;
        let r = d[i0 * 2 + 1] as f64 + (d[i1 * 2 + 1] as f64 - d[i0 * 2 + 1] as f64) * frac;
        (l, r)
    }

    #[inline]
    pub fn process_sample(&mut self) -> (f32, f32) {
        if !self.playing {
            return (0.0, 0.0);
        }
        let Some(buf) = self.buffer.as_ref() else {
            self.playing = false;
            return (0.0, 0.0);
        };
        if buf.frames == 0 {
            self.playing = false;
            return (0.0, 0.0);
        }

        let fade_s = (self.params.fade_ms.clamp(0.5, 500.0) as f64) * 0.001;
        let fade_step = 1.0 / (fade_s * self.host_sr).max(1.0);
        if self.gate_open {
            self.env_gain = (self.env_gain + fade_step).min(1.0);
        } else {
            self.env_gain = (self.env_gain - fade_step).max(0.0);
            if self.env_gain <= 1e-5 {
                self.playing = false;
                self.env_gain = 0.0;
                return (0.0, 0.0);
            }
        }

        let bpm = self.params.bpm.clamp(20.0, 320.0) as f64;
        let source_beats = self.params.source_beats.max(0.25) as f64;
        let buf_sr = buf.sample_rate.max(8_000) as f64;
        let buf_dur_s = buf.frames as f64 / buf_sr;
        let natural_bpm = (source_beats * 60.0) / buf_dur_s.max(1e-4);
        let stretch_ratio = bpm / natural_bpm.max(1.0);

        let sr_ratio = buf_sr / self.host_sr;
        let dir = if self.params.reverse { -1.0 } else { 1.0 };
        let transport_step = stretch_ratio * sr_ratio * dir;
        let pitch_ratio = 2.0f64.powf(self.params.pitch_semi.clamp(-24.0, 24.0) as f64 / 12.0);
        let grain_read_step = pitch_ratio * sr_ratio * dir;

        // If pitch == 0 and stretch == 1.0, direct interpolation avoids any granular smearing.
        let (wet_l, wet_r) = if (pitch_ratio - 1.0).abs() < 1e-4 && (stretch_ratio - 1.0).abs() < 1e-4 {
            Self::sample_interp(buf, self.playhead_frame, self.params.loop_mode)
        } else {
            // Dual-grain 50% overlap-add Hann window (exact unity sum: w(u) + w(u+0.5) = 1.0)
            let grain_samples_host = (0.045 * self.host_sr).max(64.0);
            let phase_a = self.grain_phase;
            let phase_b = (self.grain_phase + 0.5).rem_euclid(1.0);

            let win_a = 0.5 * (1.0 - (2.0 * PI * phase_a).cos());
            let win_b = 0.5 * (1.0 - (2.0 * PI * phase_b).cos());

            let offset_a = phase_a * grain_samples_host * grain_read_step;
            let offset_b = phase_b * grain_samples_host * grain_read_step;

            let (al, ar) =
                Self::sample_interp(buf, self.grain_origin_a + offset_a, self.params.loop_mode);
            let (bl, br) =
                Self::sample_interp(buf, self.grain_origin_b + offset_b, self.params.loop_mode);

            let prev_phase = self.grain_phase;
            self.grain_phase = (self.grain_phase + 1.0 / grain_samples_host).rem_euclid(1.0);
            // Reset grain origin when its window passes zero
            if self.grain_phase < prev_phase {
                self.grain_origin_a = self.playhead_frame;
            }
            if prev_phase < 0.5 && self.grain_phase >= 0.5 {
                self.grain_origin_b = self.playhead_frame;
            }

            (al * win_a + bl * win_b, ar * win_a + br * win_b)
        };

        // Edge anti-click fade near start/end in one-shot / Gate mode
        let edge_fade = if !self.params.loop_mode {
            let fade_frames = (fade_s * buf_sr).min(buf.frames as f64 * 0.25).max(1.0);
            let dist_edge = self
                .playhead_frame
                .min((buf.frames as f64 - 1.0 - self.playhead_frame).max(0.0));
            (dist_edge / fade_frames).clamp(0.0, 1.0)
        } else {
            1.0
        };

        self.playhead_frame += transport_step;
        if self.params.loop_mode {
            self.playhead_frame = self.playhead_frame.rem_euclid(buf.frames as f64);
        } else if self.playhead_frame < 0.0 || self.playhead_frame >= buf.frames as f64 {
            self.playing = false;
        }

        let gain = self.env_gain * edge_fade * self.params.gain.clamp(0.0, 2.0) as f64;
        (
            sanitize_f32(flush_denormal(wet_l * gain)),
            sanitize_f32(flush_denormal(wet_r * gain)),
        )
    }

    pub fn process_block(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let (ol, or) = self.process_sample();
            *l = ol;
            *r = or;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn analyze_voice_output(mut render: impl FnMut() -> (f32, f32), n: usize) -> (f32, f64) {
        let mut peak = 0.0f32;
        let mut energy = 0.0f64;
        for _ in 0..n {
            let (l, r) = render();
            assert!(l.is_finite() && r.is_finite(), "non-finite sample ({l}, {r})");
            peak = peak.max(l.abs()).max(r.abs());
            energy += (l as f64).powi(2) + (r as f64).powi(2);
        }
        (peak, energy)
    }

    #[test]
    fn drum_synth_all_kinds_render_bounded_non_silent_audio() {
        let sr = 48_000.0;
        let mut voice = DrumSynthVoice::new(sr);
        for kind in DrumSynthKind::ALL {
            let params = DrumSynthParams::for_kind(kind);
            voice.trigger_with(params, 0.9);
            assert!(voice.is_active());
            let (peak, energy) = analyze_voice_output(|| voice.process_sample(), 24_000);
            assert!(peak > 0.05 && peak <= 2.5, "{kind:?} peak={peak}");
            assert!(energy > 1.0, "{kind:?} energy={energy}");
        }
    }

    #[test]
    fn drum_synth_hihat_choke_decays_to_silence_quickly() {
        let sr = 48_000.0;
        let mut hat = DrumSynthVoice::new(sr);
        let mut params = DrumSynthParams::hihat();
        params.decay = 1.0;
        hat.trigger_with(params, 1.0);
        for _ in 0..256 {
            hat.process_sample();
        }
        hat.choke();
        for _ in 0..1024 {
            let (l, r) = hat.process_sample();
            assert!(l.is_finite() && r.is_finite());
        }
        assert!(!hat.is_active(), "choked hat should stop within ~20ms");
    }

    #[test]
    fn bass_synth_renders_sub_saw_square_and_glides_between_notes() {
        let sr = 48_000.0;
        let mut bass = BassSynthVoice::new(sr);
        bass.set_params(BassSynthParams {
            glide_s: 0.08,
            decay_s: 0.4,
            ..Default::default()
        });

        bass.note_on(36, 0.9); // ~65.4 Hz
        let initial_hz = bass.current_hz();
        let (peak1, e1) = analyze_voice_output(|| bass.process_sample(), 2400);
        assert!(peak1 > 0.05 && peak1 < 2.5 && e1 > 1.0);

        bass.note_on(48, 0.9); // ~130.8 Hz
        let mid_hz = bass.current_hz();
        assert!((mid_hz - initial_hz).abs() < 1.0, "glide starts from current pitch");
        for _ in 0..2400 {
            let (l, r) = bass.process_sample();
            assert!(l.is_finite() && r.is_finite());
        }
        let glided_hz = bass.current_hz();
        assert!(glided_hz > initial_hz * 1.25 && glided_hz <= midi_to_hz(48) + 0.5);

        bass.note_off(48);
        for _ in 0..96_000 {
            bass.process_sample();
        }
        assert!(!bass.is_active());
    }

    #[test]
    fn audio_loop_engine_stretches_pitch_shifts_and_gates_cleanly() {
        let sr = 44_100usize;
        let frames = sr * 2; // 2.0 s = 4 beats at 120 BPM
        let mut stereo = Vec::with_capacity(frames * 2);
        for i in 0..frames {
            let s = (2.0 * PI * 220.0 * i as f64 / sr as f64).sin() as f32 * 0.6;
            stereo.push(s);
            stereo.push(s * 0.8);
        }
        let buf = Arc::new(SampleBuffer::from_stereo(sr as u32, stereo, "loop.wav"));

        let mut engine = AudioLoopEngine::new(48_000.0);
        engine.set_buffer(Some(buf));
        engine.set_params(AudioLoopParams {
            bpm: 140.0,
            source_beats: 4.0,
            pitch_semi: 5.0,
            loop_mode: true,
            fade_ms: 4.0,
            gain: 1.0,
            reverse: false,
        });
        engine.trigger(0.0);
        assert!(engine.is_playing());

        let (peak, energy) = analyze_voice_output(|| engine.process_sample(), 12_000);
        assert!(peak > 0.1 && peak < 1.5);
        assert!(energy > 10.0);
        assert!(engine.is_playing(), "loop mode keeps playing");

        // Gate mode stops after release()
        engine.set_params(AudioLoopParams {
            loop_mode: false,
            fade_ms: 5.0,
            ..engine.params()
        });
        engine.release();
        for _ in 0..2048 {
            let (l, r) = engine.process_sample();
            assert!(l.is_finite() && r.is_finite());
        }
        assert!(!engine.is_playing(), "gate mode should stop after release fade");
    }
}
