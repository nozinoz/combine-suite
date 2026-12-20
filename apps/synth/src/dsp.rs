//! Polyphonic subtractive + 2-operator FM DSP engine backed by `combine_engine::clean_dsp::Svf`.

use combine_engine::clean_dsp::{Limiter, LimiterParams, Svf};
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

pub const MAX_VOICES: usize = 8;

/// Oscillator waveform shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Waveform {
    Sine,
    Saw,
    Square,
    Triangle,
}

impl Waveform {
    pub const ALL: [Self; 4] = [Self::Sine, Self::Saw, Self::Square, Self::Triangle];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Sine => "Sine",
            Self::Saw => "Saw",
            Self::Square => "Square",
            Self::Triangle => "Triangle",
        }
    }

    /// Evaluates the waveform at normalized phase `[0.0, 1.0)` with optional PolyBLEP step `dt = freq / sr`.
    #[inline]
    pub fn sample_phase(self, phase: f64, dt: f64) -> f64 {
        let p = phase.rem_euclid(1.0);
        match self {
            Self::Sine => (2.0 * PI * p).sin(),
            Self::Saw => {
                let raw = 2.0 * p - 1.0;
                raw - poly_blep(p, dt)
            }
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
fn poly_blep(t: f64, dt: f64) -> f64 {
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

/// Converts a MIDI note number (`0..=127`) to Hz (`A4 = 69 -> 440.0 Hz`).
#[inline]
pub fn midi_to_hz(note: u8) -> f64 {
    440.0 * 2.0f64.powf((note as f64 - 69.0) / 12.0)
}

/// Formats a MIDI note number as a standard note name (e.g. `60 -> C4`).
pub fn midi_note_name(note: u8) -> String {
    const NAMES: [&str; 12] = [
        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
    ];
    let n = note as usize;
    let octave = (n / 12) as i32 - 1;
    format!("{}{}", NAMES[n % 12], octave)
}

/// ADSR envelope parameters (seconds for A/D/R, normalized `0.0..=1.0` for Sustain).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct AdsrParams {
    pub attack_s: f32,
    pub decay_s: f32,
    pub sustain: f32,
    pub release_s: f32,
}

impl Default for AdsrParams {
    fn default() -> Self {
        Self {
            attack_s: 0.008,
            decay_s: 0.22,
            sustain: 0.58,
            release_s: 0.28,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnvStage {
    Idle,
    Attack,
    Decay,
    Sustain,
    Release,
}

/// Per-voice ADSR state machine.
#[derive(Clone, Copy, Debug)]
pub struct AdsrEnv {
    pub stage: EnvStage,
    pub level: f64,
    sr: f64,
    release_start: f64,
}

impl AdsrEnv {
    pub fn new(sr: f64) -> Self {
        Self {
            stage: EnvStage::Idle,
            level: 0.0,
            sr: sr.max(1.0),
            release_start: 0.0,
        }
    }

    pub fn set_sample_rate(&mut self, sr: f64) {
        self.sr = sr.max(1.0);
    }

    pub fn note_on(&mut self) {
        self.stage = EnvStage::Attack;
    }

    pub fn note_off(&mut self) {
        if self.stage != EnvStage::Idle {
            self.release_start = self.level;
            self.stage = EnvStage::Release;
        }
    }

    pub fn is_idle(&self) -> bool {
        self.stage == EnvStage::Idle
    }

    pub fn tick(&mut self, p: &AdsrParams) -> f64 {
        let sr = self.sr.max(1.0);
        let sustain = (p.sustain as f64).clamp(0.0, 1.0);
        match self.stage {
            EnvStage::Idle => {
                self.level = 0.0;
            }
            EnvStage::Attack => {
                let inc = 1.0 / (p.attack_s.max(0.001) as f64 * sr);
                self.level += inc;
                if self.level >= 1.0 {
                    self.level = 1.0;
                    self.stage = EnvStage::Decay;
                }
            }
            EnvStage::Decay => {
                let dec = (1.0 - sustain) / (p.decay_s.max(0.001) as f64 * sr);
                self.level -= dec.max(1e-7);
                if self.level <= sustain {
                    self.level = sustain;
                    self.stage = EnvStage::Sustain;
                }
            }
            EnvStage::Sustain => {
                self.level = sustain;
            }
            EnvStage::Release => {
                let rel = self.release_start.max(0.01) / (p.release_s.max(0.001) as f64 * sr);
                self.level -= rel;
                if self.level <= 0.0 {
                    self.level = 0.0;
                    self.stage = EnvStage::Idle;
                }
            }
        }
        self.level
    }
}

/// Copy-only DSP parameters of `SynthPatch` (zero heap allocation for RT audio queue).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PatchParams {
    pub carrier_wave: Waveform,
    pub mod_wave: Waveform,
    pub fm_ratio: f32,
    pub fm_index: f32,
    pub detune_cents: f32,
    pub sub_mix: f32,
    pub adsr: AdsrParams,
    pub filter_cutoff_hz: f32,
    pub filter_resonance_q: f32,
    pub filter_env_hz: f32,
    pub master_gain: f32,
}

impl From<&SynthPatch> for PatchParams {
    fn from(p: &SynthPatch) -> Self {
        Self {
            carrier_wave: p.carrier_wave,
            mod_wave: p.mod_wave,
            fm_ratio: p.fm_ratio,
            fm_index: p.fm_index,
            detune_cents: p.detune_cents,
            sub_mix: p.sub_mix,
            adsr: p.adsr,
            filter_cutoff_hz: p.filter_cutoff_hz,
            filter_resonance_q: p.filter_resonance_q,
            filter_env_hz: p.filter_env_hz,
            master_gain: p.master_gain,
        }
    }
}

/// Complete subtractive + 2-op FM synthesizer patch.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SynthPatch {
    pub name: String,
    pub carrier_wave: Waveform,
    pub mod_wave: Waveform,
    pub fm_ratio: f32,
    pub fm_index: f32,
    pub detune_cents: f32,
    pub sub_mix: f32,
    pub adsr: AdsrParams,
    pub filter_cutoff_hz: f32,
    pub filter_resonance_q: f32,
    pub filter_env_hz: f32,
    pub master_gain: f32,
}

impl SynthPatch {
    pub fn apply_params(&mut self, p: PatchParams) {
        self.carrier_wave = p.carrier_wave;
        self.mod_wave = p.mod_wave;
        self.fm_ratio = p.fm_ratio;
        self.fm_index = p.fm_index;
        self.detune_cents = p.detune_cents;
        self.sub_mix = p.sub_mix;
        self.adsr = p.adsr;
        self.filter_cutoff_hz = p.filter_cutoff_hz;
        self.filter_resonance_q = p.filter_resonance_q;
        self.filter_env_hz = p.filter_env_hz;
        self.master_gain = p.master_gain;
    }
}

impl Default for SynthPatch {
    fn default() -> Self {
        Self::demo_bass()
    }
}

impl SynthPatch {
    pub fn demo_bass() -> Self {
        Self {
            name: "Acid FM Bass".into(),
            carrier_wave: Waveform::Saw,
            mod_wave: Waveform::Sine,
            fm_ratio: 2.0,
            fm_index: 1.45,
            detune_cents: 0.0,
            sub_mix: 0.35,
            adsr: AdsrParams {
                attack_s: 0.005,
                decay_s: 0.24,
                sustain: 0.42,
                release_s: 0.18,
            },
            filter_cutoff_hz: 1350.0,
            filter_resonance_q: 2.4,
            filter_env_hz: 3200.0,
            master_gain: 0.72,
        }
    }

    pub fn fm_bell() -> Self {
        Self {
            name: "2-Op Crystal Bell".into(),
            carrier_wave: Waveform::Sine,
            mod_wave: Waveform::Sine,
            fm_ratio: 3.5,
            fm_index: 3.2,
            detune_cents: 3.0,
            sub_mix: 0.0,
            adsr: AdsrParams {
                attack_s: 0.003,
                decay_s: 0.65,
                sustain: 0.15,
                release_s: 0.55,
            },
            filter_cutoff_hz: 7200.0,
            filter_resonance_q: 0.85,
            filter_env_hz: 2400.0,
            master_gain: 0.68,
        }
    }

    pub fn warm_pad() -> Self {
        Self {
            name: "Warm Poly Pad".into(),
            carrier_wave: Waveform::Triangle,
            mod_wave: Waveform::Sine,
            fm_ratio: 1.0,
            fm_index: 0.45,
            detune_cents: -4.0,
            sub_mix: 0.25,
            adsr: AdsrParams {
                attack_s: 0.12,
                decay_s: 0.45,
                sustain: 0.75,
                release_s: 0.65,
            },
            filter_cutoff_hz: 1850.0,
            filter_resonance_q: 1.2,
            filter_env_hz: 1200.0,
            master_gain: 0.65,
        }
    }

    pub fn acid_lead() -> Self {
        Self {
            name: "Square Lead".into(),
            carrier_wave: Waveform::Square,
            mod_wave: Waveform::Triangle,
            fm_ratio: 2.0,
            fm_index: 0.85,
            detune_cents: 0.0,
            sub_mix: 0.20,
            adsr: AdsrParams {
                attack_s: 0.006,
                decay_s: 0.18,
                sustain: 0.60,
                release_s: 0.22,
            },
            filter_cutoff_hz: 2400.0,
            filter_resonance_q: 3.2,
            filter_env_hz: 4100.0,
            master_gain: 0.65,
        }
    }
}

#[derive(Clone, Debug)]
struct Voice {
    active: bool,
    note: u8,
    velocity: f32,
    age: u64,
    pan: f64,
    carrier_phase: f64,
    mod_phase: f64,
    sub_phase: f64,
    env: AdsrEnv,
    filter: Svf,
}

impl Voice {
    fn new(sr: f64, idx: usize) -> Self {
        // Gentle stereo spread across the 8 polyphonic voices.
        let pan = ((idx as f64 / (MAX_VOICES.saturating_sub(1).max(1) as f64)) - 0.5) * 0.45;
        let mut filter = Svf::default();
        filter.set(sr, 2000.0, 0.707);
        Self {
            active: false,
            note: 60,
            velocity: 0.0,
            age: 0,
            pan,
            carrier_phase: 0.0,
            mod_phase: 0.0,
            sub_phase: 0.0,
            env: AdsrEnv::new(sr),
            filter,
        }
    }

    fn trigger(&mut self, note: u8, velocity: f32, age: u64, sr: f64, patch: &SynthPatch) {
        self.active = true;
        self.note = note;
        self.velocity = velocity.clamp(0.0, 1.0);
        self.age = age;
        self.carrier_phase = 0.0;
        self.mod_phase = 0.0;
        self.sub_phase = 0.0;
        self.env.set_sample_rate(sr);
        self.env.level = 0.0;
        self.env.note_on();
        self.filter.set(
            sr,
            patch.filter_cutoff_hz as f64,
            patch.filter_resonance_q as f64,
        );
    }

    fn render_sample(&mut self, sr: f64, patch: &SynthPatch) -> (f64, f64) {
        if !self.active {
            return (0.0, 0.0);
        }
        let env_val = self.env.tick(&patch.adsr);
        if self.env.is_idle() {
            self.active = false;
            return (0.0, 0.0);
        }

        let base_hz = midi_to_hz(self.note);
        let detune_mul = 2.0f64.powf(patch.detune_cents as f64 / 1200.0);
        let freq = (base_hz * detune_mul).clamp(10.0, sr * 0.45);

        let mod_hz = (freq * patch.fm_ratio.max(0.125) as f64).clamp(1.0, sr * 0.45);
        let mod_dt = mod_hz / sr;
        self.mod_phase = (self.mod_phase + mod_dt).rem_euclid(1.0);
        let mod_sample = patch.mod_wave.sample_phase(self.mod_phase, mod_dt);

        let car_dt = freq / sr;
        self.carrier_phase = (self.carrier_phase + car_dt).rem_euclid(1.0);
        // 2-op FM phase modulation scaled by modulation index & envelope.
        let fm_phase_mod = (patch.fm_index.max(0.0) as f64 * env_val * mod_sample) / (2.0 * PI);
        let car_sample = patch
            .carrier_wave
            .sample_phase((self.carrier_phase + fm_phase_mod).rem_euclid(1.0), car_dt);

        let sub_dt = (freq * 0.5) / sr;
        self.sub_phase = (self.sub_phase + sub_dt).rem_euclid(1.0);
        let sub_sample = (2.0 * PI * self.sub_phase).sin() * (patch.sub_mix.clamp(0.0, 1.0) as f64);

        let osc = car_sample + sub_sample * 0.5;
        let cutoff = (patch.filter_cutoff_hz as f64 + patch.filter_env_hz as f64 * env_val)
            .clamp(30.0, sr * 0.45);
        self.filter
            .set(sr, cutoff, (patch.filter_resonance_q as f64).clamp(0.15, 12.0));
        let (lp, _, _) = self.filter.tick(osc);

        let amp = lp * env_val * (self.velocity as f64) * 0.38;
        let pan_l = ((1.0 - self.pan) * 0.5).clamp(0.15, 1.0);
        let pan_r = ((1.0 + self.pan) * 0.5).clamp(0.15, 1.0);
        (amp * pan_l * 1.4, amp * pan_r * 1.4)
    }
}

/// 8-voice polyphonic subtractive + 2-op FM synthesizer with `clean_dsp::Svf` filters and master limiter.
#[derive(Clone, Debug)]
pub struct PolySynth {
    pub patch: SynthPatch,
    sample_rate: f64,
    voices: Vec<Voice>,
    note_seq: u64,
    limiter: Limiter,
    pub scope: Vec<f32>,
    scope_pos: usize,
}

impl PolySynth {
    pub fn new(sample_rate: f64, patch: SynthPatch) -> Self {
        let sr = sample_rate.max(8_000.0);
        let voices = (0..MAX_VOICES).map(|i| Voice::new(sr, i)).collect();
        let limiter = Limiter::new(
            sr,
            LimiterParams {
                ceiling_db: -0.3,
                knee_db: 1.5,
                lookahead_ms: 0.68,
                release_ms: 160.0,
            },
        );
        Self {
            patch,
            sample_rate: sr,
            voices,
            note_seq: 0,
            limiter,
            scope: vec![0.0; 256],
            scope_pos: 0,
        }
    }

    pub fn set_sample_rate(&mut self, sr: f64) {
        let sr = sr.max(8_000.0);
        if (sr - self.sample_rate).abs() > 0.5 {
            self.sample_rate = sr;
            self.limiter.set_rate(sr);
            for v in &mut self.voices {
                v.env.set_sample_rate(sr);
            }
        }
    }

    pub fn sample_rate(&self) -> f64 {
        self.sample_rate
    }

    pub fn note_on(&mut self, note: u8, velocity: f32) {
        self.note_seq = self.note_seq.wrapping_add(1);
        let age = self.note_seq;
        // Prefer reusing an existing voice on the same note, then an idle voice, then stealing the oldest.
        let target_idx = self
            .voices
            .iter()
            .position(|v| v.active && v.note == note)
            .or_else(|| self.voices.iter().position(|v| !v.active))
            .unwrap_or_else(|| {
                self.voices
                    .iter()
                    .enumerate()
                    .min_by_key(|(_, v)| v.age)
                    .map(|(i, _)| i)
                    .unwrap_or(0)
            });
        self.voices[target_idx].trigger(note, velocity, age, self.sample_rate, &self.patch);
    }

    pub fn note_off(&mut self, note: u8) {
        for v in &mut self.voices {
            if v.active && v.note == note {
                v.env.note_off();
            }
        }
    }

    pub fn all_notes_off(&mut self) {
        for v in &mut self.voices {
            if v.active {
                v.env.note_off();
            }
        }
    }

    pub fn active_voice_count(&self) -> usize {
        self.voices.iter().filter(|v| v.active).count()
    }

    pub fn render_stereo_frame(&mut self) -> (f32, f32) {
        let mut sum_l = 0.0f64;
        let mut sum_r = 0.0f64;
        for v in &mut self.voices {
            let (l, r) = v.render_sample(self.sample_rate, &self.patch);
            sum_l += l;
            sum_r += r;
        }
        let gain = self.patch.master_gain.clamp(0.0, 1.5) as f64;
        let (ol, or) = self.limiter.process(sum_l * gain, sum_r * gain);
        let fl = ol.clamp(-1.0, 1.0) as f32;
        let fr = or.clamp(-1.0, 1.0) as f32;

        if !self.scope.is_empty() {
            let idx = self.scope_pos % self.scope.len();
            self.scope[idx] = 0.5 * (fl + fr);
            self.scope_pos = self.scope_pos.wrapping_add(1);
        }
        (fl, fr)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waveform_generators_produce_bounded_expected_shapes() {
        for w in Waveform::ALL {
            let mut min_v = f64::MAX;
            let mut max_v = f64::MIN;
            for i in 0..256 {
                let p = i as f64 / 256.0;
                let s = w.sample_phase(p, 0.0);
                assert!(s.is_finite());
                assert!((-1.05..=1.05).contains(&s), "{w:?} out of range: {s}");
                min_v = min_v.min(s);
                max_v = max_v.max(s);
            }
            assert!(max_v > 0.8 && min_v < -0.8, "{w:?} min={min_v} max={max_v}");
        }
        assert!((Waveform::Triangle.sample_phase(0.25, 0.0) - 1.0).abs() < 1e-6);
        assert!((Waveform::Triangle.sample_phase(0.75, 0.0) + 1.0).abs() < 1e-6);
    }

    #[test]
    fn adsr_transitions_through_all_stages() {
        let sr = 1000.0;
        let params = AdsrParams {
            attack_s: 0.01,
            decay_s: 0.02,
            sustain: 0.5,
            release_s: 0.02,
        };
        let mut env = AdsrEnv::new(sr);
        assert!(env.is_idle());
        env.note_on();
        for _ in 0..15 {
            env.tick(&params);
        }
        assert!(matches!(env.stage, EnvStage::Decay | EnvStage::Sustain));
        for _ in 0..30 {
            env.tick(&params);
        }
        assert_eq!(env.stage, EnvStage::Sustain);
        assert!((env.level - 0.5).abs() < 0.02);

        env.note_off();
        assert_eq!(env.stage, EnvStage::Release);
        for _ in 0..30 {
            env.tick(&params);
        }
        assert!(env.is_idle());
        assert_eq!(env.level, 0.0);
    }

    #[test]
    fn svf_lowpass_attenuates_high_frequency_signal() {
        let sr = 48_000.0;
        let mut low_patch = SynthPatch::demo_bass();
        low_patch.carrier_wave = Waveform::Sine;
        low_patch.fm_index = 0.0;
        low_patch.sub_mix = 0.0;
        low_patch.filter_cutoff_hz = 350.0;
        low_patch.filter_env_hz = 0.0;
        low_patch.filter_resonance_q = 0.707;
        low_patch.adsr.attack_s = 0.001;
        low_patch.adsr.sustain = 1.0;

        let mut s_low = PolySynth::new(sr, low_patch.clone());
        s_low.note_on(45, 1.0); // A2 = 110 Hz (below 350 Hz cutoff)
        let mut e_low = 0.0f64;
        for i in 0..4800 {
            let (l, _) = s_low.render_stereo_frame();
            if i >= 1200 {
                e_low += (l as f64) * (l as f64);
            }
        }

        let mut s_high = PolySynth::new(sr, low_patch);
        s_high.note_on(93, 1.0); // A6 = 1760 Hz (well above 350 Hz cutoff)
        let mut e_high = 0.0f64;
        for i in 0..4800 {
            let (l, _) = s_high.render_stereo_frame();
            if i >= 1200 {
                e_high += (l as f64) * (l as f64);
            }
        }

        assert!(
            e_low > e_high * 20.0,
            "Expected SVF low-pass to strongly attenuate 1760Hz vs 110Hz (low={e_low}, high={e_high})"
        );
    }

    #[test]
    fn two_op_fm_modulation_changes_output_and_polyphony_steals_cleanly() {
        let sr = 48_000.0;
        let mut p_sub = SynthPatch::fm_bell();
        p_sub.fm_index = 0.0;
        let mut p_fm = p_sub.clone();
        p_fm.fm_index = 4.0;

        let mut a = PolySynth::new(sr, p_sub);
        let mut b = PolySynth::new(sr, p_fm);
        a.note_on(60, 1.0);
        b.note_on(60, 1.0);

        let mut diff = 0.0f64;
        for _ in 0..1024 {
            let (la, _) = a.render_stereo_frame();
            let (lb, _) = b.render_stereo_frame();
            diff += (la - lb).abs() as f64;
        }
        assert!(diff > 5.0, "2-op FM should diverge from pure sine (diff={diff})");

        // Polyphony voice allocation up to MAX_VOICES and voice stealing beyond MAX_VOICES
        for n in 48..(48 + MAX_VOICES as u8 + 3) {
            b.note_on(n, 0.9);
        }
        assert_eq!(b.active_voice_count(), MAX_VOICES);
        b.all_notes_off();
        for _ in 0..48_000 {
            b.render_stereo_frame();
        }
        assert_eq!(b.active_voice_count(), 0);
    }
}
