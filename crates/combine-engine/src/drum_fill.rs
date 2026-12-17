//! Beat-Locked Drum Fill, Build-Up & Transition Engine (`V2-056`).
//!
//! Features:
//! - Fill density dial (`0.0..=1.0`): `0.0` passes track audio through bit-identically;
//!   higher values add beat-locked drum fills at phrase ends and bar ends.
//! - Dedicated build-up trigger: accelerating `1/4 -> 1/8 -> 1/16 -> 1/32` rolls
//!   synchronized to phrase boundaries (advancing to the following phrase if fewer than
//!   `min_buildup_bars` remain), paired with a dedicated internal rising HPF sweep that
//!   never touches loaded FX slots; pressing a second time cancels cleanly.
//! - Built-in 8-voice synthesized royalty-free crash cymbal bank triggered on the drop.
//!
//! Real-time rule: zero heap allocations inside audio processing.
//! Boundary rule: zero `egui`, `eframe`, `cpal`, `windows-sys`, `ort`, or `cfg(windows)`.

use std::f32::consts::PI;

use crate::clean_dsp::Biquad;

/// Number of built-in royalty-free synthesized crash presets (`V2-056`).
pub const CRASH_BANK_SIZE: usize = 8;

/// Roll subdivision rates during fills and accelerating build-ups.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RollDivision {
    Quarter,
    Eighth,
    Sixteenth,
    ThirtySecond,
}

impl RollDivision {
    /// Duration of one roll hit in beats (`1.0` = quarter note).
    #[inline]
    pub const fn beats_per_step(self) -> f64 {
        match self {
            Self::Quarter => 1.0,
            Self::Eighth => 0.5,
            Self::Sixteenth => 0.25,
            Self::ThirtySecond => 0.125,
        }
    }

    /// Map normalized build-up progress `u` (`0.0..=1.0`) to accelerating roll divisions
    /// `1/4 -> 1/8 -> 1/16 -> 1/32`.
    #[inline]
    pub fn from_buildup_progress(u: f32) -> Self {
        let u = u.clamp(0.0, 1.0);
        if u < 0.25 {
            Self::Quarter
        } else if u < 0.55 {
            Self::Eighth
        } else if u < 0.80 {
            Self::Sixteenth
        } else {
            Self::ThirtySecond
        }
    }
}

/// Built-in synthesized crash cymbal presets (clean-room noise + inharmonic partials).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CrashPreset {
    pub id: u8,
    pub name: &'static str,
    pub decay_secs: f32,
    pub hp_hz: f32,
    pub bp_hz: f32,
    pub gain: f32,
    pub shimmer_hz: f32,
}

pub const CRASH_BANK: [CrashPreset; CRASH_BANK_SIZE] = [
    CrashPreset { id: 0, name: "Bright Club", decay_secs: 1.8, hp_hz: 3200.0, bp_hz: 6800.0, gain: 0.42, shimmer_hz: 4120.0 },
    CrashPreset { id: 1, name: "Dark Wash", decay_secs: 2.4, hp_hz: 1800.0, bp_hz: 4200.0, gain: 0.40, shimmer_hz: 2650.0 },
    CrashPreset { id: 2, name: "Crisp China", decay_secs: 1.4, hp_hz: 3800.0, bp_hz: 7600.0, gain: 0.45, shimmer_hz: 5100.0 },
    CrashPreset { id: 3, name: "Tight Splash", decay_secs: 0.85, hp_hz: 4500.0, bp_hz: 8400.0, gain: 0.38, shimmer_hz: 6200.0 },
    CrashPreset { id: 4, name: "Warm Ride", decay_secs: 2.1, hp_hz: 2200.0, bp_hz: 5200.0, gain: 0.36, shimmer_hz: 3340.0 },
    CrashPreset { id: 5, name: "White Wash", decay_secs: 2.8, hp_hz: 2600.0, bp_hz: 7000.0, gain: 0.38, shimmer_hz: 4800.0 },
    CrashPreset { id: 6, name: "Metallic Bell", decay_secs: 1.6, hp_hz: 3400.0, bp_hz: 6100.0, gain: 0.40, shimmer_hz: 3920.0 },
    CrashPreset { id: 7, name: "Arena Crash", decay_secs: 3.1, hp_hz: 2400.0, bp_hz: 6400.0, gain: 0.46, shimmer_hz: 4450.0 },
];

/// Suggest a built-in crash preset index (`0..CRASH_BANK_SIZE`) based on track BPM and brightness.
pub fn suggest_crash_preset(bpm: f32, brightness: f32) -> usize {
    let b = brightness.clamp(0.0, 1.0);
    if bpm >= 136.0 {
        if b > 0.6 { 2 } else { 7 }
    } else if bpm >= 122.0 {
        if b > 0.55 { 0 } else { 1 }
    } else if bpm >= 100.0 {
        if b > 0.5 { 4 } else { 5 }
    } else if b > 0.5 {
        3
    } else {
        6
    }
}

/// Zero-allocation synthesized crash voice.
#[derive(Debug, Clone)]
pub struct CrashVoice {
    active: bool,
    preset_idx: usize,
    sample_idx: usize,
    total_samples: usize,
    sample_rate: f32,
    rng: u32,
    hp_l: Biquad,
    hp_r: Biquad,
    phase_a: f32,
    phase_b: f32,
}

impl CrashVoice {
    pub fn new(sample_rate: f32) -> Self {
        let sr = sample_rate.max(8_000.0);
        Self {
            active: false,
            preset_idx: 0,
            sample_idx: 0,
            total_samples: 0,
            sample_rate: sr,
            rng: 0x9E37_79B9,
            hp_l: Biquad::IDENTITY,
            hp_r: Biquad::IDENTITY,
            phase_a: 0.0,
            phase_b: 0.0,
        }
    }

    pub fn trigger(&mut self, preset_idx: usize) {
        let idx = preset_idx.min(CRASH_BANK_SIZE - 1);
        let preset = CRASH_BANK[idx];
        self.preset_idx = idx;
        self.sample_idx = 0;
        self.total_samples = (preset.decay_secs * self.sample_rate).round().max(64.0) as usize;
        self.active = true;
        self.phase_a = 0.0;
        self.phase_b = 0.0;
        let hp = Biquad::high_pass(self.sample_rate as f64, preset.hp_hz as f64, 0.85);
        self.hp_l = hp;
        self.hp_r = hp;
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn preset_idx(&self) -> usize {
        self.preset_idx
    }

    #[inline]
    fn next_noise(&mut self) -> f32 {
        self.rng = self.rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        ((self.rng >> 8) as f32 / (1u32 << 24) as f32) * 2.0 - 1.0
    }

    #[inline]
    pub fn next_sample(&mut self) -> [f32; 2] {
        if !self.active {
            return [0.0, 0.0];
        }
        let preset = CRASH_BANK[self.preset_idx];
        let t = self.sample_idx as f32 / self.sample_rate;
        let env = (-4.5 * t / preset.decay_secs.max(0.05)).exp();

        let n_l = self.next_noise();
        let n_r = self.next_noise();

        // Metallic FM/inharmonic shimmer partials blended with filtered noise.
        self.phase_a = (self.phase_a + preset.shimmer_hz / self.sample_rate).fract();
        self.phase_b = (self.phase_b + (preset.shimmer_hz * 1.4142) / self.sample_rate).fract();
        let metal = 0.25 * ((2.0 * PI * self.phase_a).sin() * (2.0 * PI * self.phase_b).sin());

        let fl = self.hp_l.process((n_l + metal) as f64) as f32;
        let fr = self.hp_r.process((n_r - metal) as f64) as f32;

        self.sample_idx += 1;
        if self.sample_idx >= self.total_samples {
            self.active = false;
        }
        let g = preset.gain * env;
        [fl * g, fr * g]
    }
}

/// Zero-allocation synthesized snare/percussion fill voice for when no drum stem is attached.
#[derive(Debug, Clone)]
struct FillPercVoice {
    active: bool,
    sample_idx: usize,
    total_samples: usize,
    sample_rate: f32,
    velocity: f32,
    phase: f32,
    rng: u32,
    bp: Biquad,
}

impl FillPercVoice {
    fn new(sample_rate: f32) -> Self {
        let sr = sample_rate.max(8_000.0);
        Self {
            active: false,
            sample_idx: 0,
            total_samples: (0.09 * sr) as usize,
            sample_rate: sr,
            velocity: 0.0,
            phase: 0.0,
            rng: 0x1234_5678,
            bp: Biquad::high_pass(sr as f64, 240.0, 0.9),
        }
    }

    fn trigger(&mut self, velocity: f32) {
        self.active = true;
        self.sample_idx = 0;
        self.velocity = velocity.clamp(0.05, 1.0);
        self.phase = 0.0;
        self.bp.reset();
    }

    #[inline]
    fn next_sample(&mut self) -> f32 {
        if !self.active {
            return 0.0;
        }
        let t = self.sample_idx as f32 / self.sample_rate;
        let body_env = (-t * 42.0).exp();
        let snap_env = (-t * 75.0).exp();
        let freq = 185.0 + 140.0 * (-t * 60.0).exp();
        self.phase = (self.phase + freq / self.sample_rate).fract();
        let body = (2.0 * PI * self.phase).sin() * body_env * 0.55;

        self.rng = self.rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let noise = ((self.rng >> 8) as f32 / (1u32 << 24) as f32) * 2.0 - 1.0;
        let snap = self.bp.process(noise as f64) as f32 * snap_env * 0.45;

        self.sample_idx += 1;
        if self.sample_idx >= self.total_samples {
            self.active = false;
        }
        (body + snap) * self.velocity * 0.55
    }
}

/// Musical phrase & bar grid specification.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PhraseGrid {
    pub bpm: f32,
    pub sample_rate: f32,
    pub beats_per_bar: u32,
    /// Number of bars in a standard musical phrase (typically 4 or 8; default 8).
    pub bars_per_phrase: u32,
    /// Minimum bars required to land on the immediate next phrase boundary;
    /// if fewer remain, targets the phrase after (`V2-056`: 4 bars).
    pub min_buildup_bars: u32,
}

impl Default for PhraseGrid {
    fn default() -> Self {
        Self {
            bpm: 124.0,
            sample_rate: 48_000.0,
            beats_per_bar: 4,
            bars_per_phrase: 8,
            min_buildup_bars: 4,
        }
    }
}

impl PhraseGrid {
    #[inline]
    pub fn beats_per_phrase(&self) -> f64 {
        (self.beats_per_bar.max(1) * self.bars_per_phrase.max(1)) as f64
    }

    #[inline]
    pub fn min_buildup_beats(&self) -> f64 {
        (self.beats_per_bar.max(1) * self.min_buildup_bars.max(1)) as f64
    }

    /// Compute the target phrase-boundary drop beat from `current_beat`.
    ///
    /// Lands on the next phrase start, or the one after if fewer than `min_buildup_bars` remain.
    pub fn target_drop_beat(&self, current_beat: f64) -> f64 {
        let phrase_beats = self.beats_per_phrase();
        let next_idx = (current_beat / phrase_beats).floor() + 1.0;
        let next_phrase = next_idx * phrase_beats;
        if next_phrase - current_beat < self.min_buildup_beats() {
            next_phrase + phrase_beats
        } else {
            next_phrase
        }
    }
}

/// Rising HPF sweep curve frequency in Hz for build-up progress `u` (`0.0..=1.0`).
#[inline]
pub fn buildup_sweep_hz(progress: f32) -> f32 {
    let u = progress.clamp(0.0, 1.0);
    // Exponential curve from 45 Hz -> 2600 Hz.
    45.0 * (2600.0f32 / 45.0).powf(u * u)
}

/// Active state of the build-up trigger button.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BuildupState {
    Idle,
    Active {
        start_beat: f64,
        target_drop_beat: f64,
    },
}

/// Beat-locked drum fill, accelerating build-up roll, rising internal sweep, and drop crash engine.
#[derive(Debug, Clone)]
pub struct DrumFillEngine {
    pub grid: PhraseGrid,
    /// Fill density dial (`0.0..=1.0`). `0.0` = strict bypass (no fills, zero clicks).
    pub fill_density: f32,
    pub crash_preset: usize,
    pub buildup: BuildupState,
    /// Number of crashes triggered on drops (for telemetry/testing).
    pub crashes_triggered: u64,
    /// Number of roll hits triggered (for telemetry/testing).
    pub roll_hits_triggered: u64,
    last_step_key: i64,
    sweep_l: Biquad,
    sweep_r: Biquad,
    last_sweep_hz: f32,
    perc: FillPercVoice,
    pub crash: CrashVoice,
}

impl DrumFillEngine {
    pub fn new(sample_rate: f32, bpm: f32) -> Self {
        let sr = sample_rate.max(8_000.0);
        Self {
            grid: PhraseGrid {
                bpm: bpm.max(20.0),
                sample_rate: sr,
                ..PhraseGrid::default()
            },
            fill_density: 0.0,
            crash_preset: suggest_crash_preset(bpm, 0.6),
            buildup: BuildupState::Idle,
            crashes_triggered: 0,
            roll_hits_triggered: 0,
            last_step_key: i64::MIN,
            sweep_l: Biquad::IDENTITY,
            sweep_r: Biquad::IDENTITY,
            last_sweep_hz: 0.0,
            perc: FillPercVoice::new(sr),
            crash: CrashVoice::new(sr),
        }
    }

    /// Toggle the build-up button at `current_beat`.
    ///
    /// First press arms build-up toward the phrase boundary; second press cancels cleanly.
    pub fn toggle_buildup(&mut self, current_beat: f64) -> bool {
        match self.buildup {
            BuildupState::Active { .. } => {
                self.cancel_buildup();
                false
            }
            BuildupState::Idle => {
                let target = self.grid.target_drop_beat(current_beat);
                self.buildup = BuildupState::Active {
                    start_beat: current_beat,
                    target_drop_beat: target,
                };
                self.last_step_key = i64::MIN;
                self.last_sweep_hz = 0.0;
                true
            }
        }
    }

    pub fn cancel_buildup(&mut self) {
        self.buildup = BuildupState::Idle;
        self.sweep_l = Biquad::IDENTITY;
        self.sweep_r = Biquad::IDENTITY;
        self.last_sweep_hz = 0.0;
    }

    /// Compute active build-up `(progress 0..=1, RollDivision, sweep_hz)` if active at `beat`.
    pub fn buildup_status_at(&self, beat: f64) -> Option<(f32, RollDivision, f32)> {
        match self.buildup {
            BuildupState::Idle => None,
            BuildupState::Active {
                start_beat,
                target_drop_beat,
            } => {
                let span = (target_drop_beat - start_beat).max(0.001);
                let u = ((beat - start_beat) / span).clamp(0.0, 1.0) as f32;
                let div = RollDivision::from_buildup_progress(u);
                let hz = buildup_sweep_hz(u);
                Some((u, div, hz))
            }
        }
    }

    /// Determine whether `fill_density` dial requests a fill hit at `beat` and its subdivision.
    fn fill_dial_division(&self, beat: f64) -> Option<(RollDivision, f32)> {
        let d = self.fill_density.clamp(0.0, 1.0);
        if d <= 0.001 {
            return None;
        }
        let bpb = self.grid.beats_per_bar.max(1) as f64;
        // 4-bar cycle (16 beats) for fill dial phrasing.
        let phrase_len = bpb * 4.0;
        let pos_in_4bar = beat.rem_euclid(phrase_len);
        let pos_in_bar = beat.rem_euclid(bpb);

        // Window at 4-bar phrase end grows with dial: 1 beat -> 2 beats -> 4 beats.
        let phrase_window = if d < 0.35 {
            1.0
        } else if d < 0.70 {
            2.0
        } else {
            4.0
        };
        let in_phrase_end = pos_in_4bar >= (phrase_len - phrase_window);
        // High dial settings (> 0.65) also add fills on every bar end (last beat).
        let in_bar_end = d >= 0.65 && pos_in_bar >= (bpb - 1.0);

        if !in_phrase_end && !in_bar_end {
            return None;
        }
        let div = if d < 0.30 {
            RollDivision::Eighth
        } else if d < 0.75 {
            RollDivision::Sixteenth
        } else {
            RollDivision::ThirtySecond
        };
        let gain = (0.35 + 0.65 * d).min(1.0);
        Some((div, gain))
    }

    /// Process a stereo audio block in-place locked to `start_beat`, returning the ending beat.
    ///
    /// Optional `drum_stem` (`(left, right)`) supplies slices from the track's own drum stem;
    /// when `None`, falls back to the built-in clean-room synthesized percussion kit.
    /// Never modifies external FX slots and allocates zero heap memory.
    pub fn process_block(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        drum_stem: Option<(&[f32], &[f32])>,
        start_beat: f64,
    ) -> f64 {
        let frames = left.len().min(right.len());
        if frames == 0 {
            return start_beat;
        }
        let beats_per_sample =
            (self.grid.bpm.max(20.0) as f64) / (60.0 * self.grid.sample_rate.max(8_000.0) as f64);

        // Fast bit-exact bypass when dial == 0, build-up is idle, and no voices are ringing.
        if self.fill_density <= 0.001
            && matches!(self.buildup, BuildupState::Idle)
            && !self.perc.active
            && !self.crash.is_active()
        {
            return start_beat + frames as f64 * beats_per_sample;
        }

        let mut beat = start_beat;
        for i in 0..frames {
            let mut l = left[i];
            let mut r = right[i];

            // Handle build-up acceleration, rising internal HPF sweep, and drop crash.
            if let BuildupState::Active {
                start_beat: s_beat,
                target_drop_beat,
            } = self.buildup
            {
                if beat >= target_drop_beat {
                    self.crash.trigger(self.crash_preset);
                    self.crashes_triggered += 1;
                    self.cancel_buildup();
                } else {
                    let span = (target_drop_beat - s_beat).max(0.001);
                    let u = ((beat - s_beat) / span).clamp(0.0, 1.0) as f32;
                    let hz = buildup_sweep_hz(u);
                    if (hz - self.last_sweep_hz).abs() > 2.0 {
                        let c = Biquad::high_pass(self.grid.sample_rate as f64, hz as f64, 0.9);
                        self.sweep_l.set(c);
                        self.sweep_r.set(c);
                        self.last_sweep_hz = hz;
                    }
                    l = self.sweep_l.process(l as f64) as f32;
                    r = self.sweep_r.process(r as f64) as f32;

                    let div = RollDivision::from_buildup_progress(u);
                    let step_beats = div.beats_per_step();
                    let step_key = (beat / step_beats).floor() as i64;
                    if step_key != self.last_step_key {
                        self.last_step_key = step_key;
                        let vel = 0.45 + 0.55 * u;
                        self.perc.trigger(vel);
                        self.roll_hits_triggered += 1;
                    }
                }
            } else if let Some((div, vel)) = self.fill_dial_division(beat) {
                let step_beats = div.beats_per_step();
                let step_key = (beat / step_beats).floor() as i64;
                if step_key != self.last_step_key {
                    self.last_step_key = step_key;
                    self.perc.trigger(vel);
                    self.roll_hits_triggered += 1;
                }
            }

            let perc_sig = self.perc.next_sample();
            if perc_sig != 0.0 {
                if let Some((dl, dr)) = drum_stem
                    && i < dl.len()
                    && i < dr.len()
                {
                    l += dl[i] * 0.5 + perc_sig * 0.5;
                    r += dr[i] * 0.5 + perc_sig * 0.5;
                } else {
                    l += perc_sig;
                    r += perc_sig;
                }
            }

            let [cl, cr] = self.crash.next_sample();
            left[i] = (l + cl).clamp(-1.0, 1.0);
            right[i] = (r + cr).clamp(-1.0, 1.0);
            beat += beats_per_sample;
        }

        beat
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_fill_dial_is_bit_exact_bypass() {
        let mut engine = DrumFillEngine::new(48_000.0, 128.0);
        engine.fill_density = 0.0;
        let orig_l: Vec<f32> = (0..512).map(|i| (i as f32 * 0.03).sin() * 0.5).collect();
        let orig_r: Vec<f32> = (0..512).map(|i| (i as f32 * 0.05).cos() * 0.5).collect();
        let mut l = orig_l.clone();
        let mut r = orig_r.clone();
        engine.process_block(&mut l, &mut r, None, 15.0);
        for i in 0..512 {
            assert_eq!(l[i].to_bits(), orig_l[i].to_bits());
            assert_eq!(r[i].to_bits(), orig_r[i].to_bits());
        }
        assert_eq!(engine.roll_hits_triggered, 0);
    }

    #[test]
    fn buildup_targets_phrase_boundary_accelerates_rolls_cancels_and_drops_crash() {
        let mut engine = DrumFillEngine::new(48_000.0, 120.0);
        // Default phrase = 8 bars = 32 beats, min_buildup_bars = 4 bars = 16 beats.
        // Pressing at beat 10 (22 beats before 32) targets beat 32.
        assert!(engine.toggle_buildup(10.0));
        assert_eq!(
            engine.buildup,
            BuildupState::Active {
                start_beat: 10.0,
                target_drop_beat: 32.0
            }
        );

        // Second press cancels cleanly.
        assert!(!engine.toggle_buildup(12.0));
        assert_eq!(engine.buildup, BuildupState::Idle);

        // Pressing at beat 20 (< 16 beats left before 32) skips to beat 64.
        assert!(engine.toggle_buildup(20.0));
        assert_eq!(
            engine.buildup,
            BuildupState::Active {
                start_beat: 20.0,
                target_drop_beat: 64.0
            }
        );

        // Verify accelerating division & rising sweep curve.
        let (_, d0, hz0) = engine.buildup_status_at(21.0).unwrap();
        let (_, d1, hz1) = engine.buildup_status_at(38.0).unwrap();
        let (_, d2, hz2) = engine.buildup_status_at(50.0).unwrap();
        let (_, d3, hz3) = engine.buildup_status_at(62.0).unwrap();
        assert_eq!(d0, RollDivision::Quarter);
        assert_eq!(d1, RollDivision::Eighth);
        assert_eq!(d2, RollDivision::Sixteenth);
        assert_eq!(d3, RollDivision::ThirtySecond);
        assert!(hz0 < hz1 && hz1 < hz2 && hz2 < hz3);

        // Process across drop boundary beat 63.95 -> > 64.0 triggers crash from 8-preset bank.
        let mut l = vec![0.1f32; 4096];
        let mut r = vec![0.1f32; 4096];
        engine.process_block(&mut l, &mut r, None, 63.95);
        assert_eq!(engine.crashes_triggered, 1);
        assert_eq!(engine.buildup, BuildupState::Idle);
        assert!(engine.roll_hits_triggered >= 1);
        assert!(engine.crash.is_active());
    }

    #[test]
    fn fill_density_triggers_on_phrase_ends_and_crash_bank_has_eight_presets() {
        assert_eq!(CRASH_BANK.len(), 8);
        assert!(suggest_crash_preset(140.0, 0.8) < CRASH_BANK_SIZE);
        assert!(suggest_crash_preset(124.0, 0.3) < CRASH_BANK_SIZE);

        let mut engine = DrumFillEngine::new(48_000.0, 120.0);
        engine.fill_density = 0.85;
        let mut l = vec![0.0f32; 4096];
        let mut r = vec![0.0f32; 4096];
        // Beat 15.0 is inside the last bar of the 4-bar phrase.
        engine.process_block(&mut l, &mut r, None, 15.0);
        assert!(engine.roll_hits_triggered >= 1);
        let energy: f32 = l.iter().map(|s| s * s).sum();
        assert!(energy > 0.01);
    }
}
