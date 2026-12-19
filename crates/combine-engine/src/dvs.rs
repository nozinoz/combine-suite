//! Clean-room Digital Vinyl System (DVS) quadrature timecode decoder & generator DSP.
//!
//! Decodes standard stereo quadrature control tones (`1000 Hz`, `1200 Hz`, `2000 Hz`) from
//! timecode vinyl or CD inputs into signed playback velocity, RPM, transport direction,
//! cycle-accurate relative position, signal quality, and needle-drop reset events.
//!
//! Real-time rule: zero heap allocations inside `process()` / `process_interleaved()`.
//! Boundary rule: zero `egui`, `eframe`, `cpal`, `windows-sys`, `ort`, or `cfg(windows)`.

use std::f64::consts::TAU;

/// Standard DVS control vinyl / CD quadrature carrier frequencies.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DvsCarrier {
    /// 1000 Hz quadrature control vinyl carrier.
    Tone1000Hz,
    /// 1200 Hz quadrature control vinyl carrier.
    Tone1200Hz,
    /// 2000 Hz quadrature control vinyl / CD carrier.
    Tone2000Hz,
    /// Custom carrier frequency in Hz.
    Custom(f32),
}

impl Default for DvsCarrier {
    fn default() -> Self {
        Self::Tone1000Hz
    }
}

impl DvsCarrier {
    pub const ALL_STANDARD: [Self; 3] = [Self::Tone1000Hz, Self::Tone1200Hz, Self::Tone2000Hz];

    #[inline]
    pub fn freq_hz(self) -> f32 {
        match self {
            Self::Tone1000Hz => 1_000.0,
            Self::Tone1200Hz => 1_200.0,
            Self::Tone2000Hz => 2_000.0,
            Self::Custom(hz) => hz.clamp(100.0, 12_000.0),
        }
    }
}

/// Turntable nominal platter speed for RPM readout.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum DvsRpmMode {
    #[default]
    Rpm33,
    Rpm45,
}

impl DvsRpmMode {
    #[inline]
    pub const fn nominal_rpm(self) -> f32 {
        match self {
            Self::Rpm33 => 100.0 / 3.0,
            Self::Rpm45 => 45.0,
        }
    }
}

/// Decoded platter / CD transport direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum DvsDirection {
    Forward,
    Reverse,
    #[default]
    Stopped,
}

/// Configuration for [`DvsDecoder`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DvsConfig {
    pub sample_rate: f32,
    pub carrier: DvsCarrier,
    pub rpm_mode: DvsRpmMode,
    /// Swap L/R inputs or invert quadrature direction sign if cartridge wiring is reversed.
    pub invert_direction: bool,
    /// Enable 15 Hz DC-blocking filter on phono/line inputs.
    pub dc_block: bool,
    /// Carrier amplitude gate threshold (linear peak, e.g. `0.01`).
    pub signal_gate: f32,
    /// Velocity deadband below which direction reports `Stopped`.
    pub stop_velocity_threshold: f32,
    /// Velocity smoothing time constant in milliseconds.
    pub velocity_smooth_ms: f32,
    /// Dropout duration in ms required to arm automatic needle-drop reset.
    pub needle_lift_hold_ms: f32,
    /// Reset `relative_position_sec` to `0.0` automatically when needle drops after a lift.
    pub reset_position_on_needle_drop: bool,
}

impl Default for DvsConfig {
    fn default() -> Self {
        Self {
            sample_rate: 48_000.0,
            carrier: DvsCarrier::Tone1000Hz,
            rpm_mode: DvsRpmMode::Rpm33,
            invert_direction: false,
            dc_block: true,
            signal_gate: 0.012,
            stop_velocity_threshold: 0.008,
            velocity_smooth_ms: 4.0,
            needle_lift_hold_ms: 25.0,
            reset_position_on_needle_drop: true,
        }
    }
}

/// Snapshot of decoded DVS playback state returned by [`DvsDecoder::process`].
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct DvsOutput {
    /// Signed playback pitch/speed ratio (`1.0` = 1x forward, `-1.0` = 1x reverse, `0.0` = stopped).
    pub velocity: f32,
    /// Signed platter speed in RPM (`+/-33.333` or `+/-45.0` at 1x).
    pub rpm: f32,
    /// Decoded direction (`Forward`, `Reverse`, or `Stopped`).
    pub direction: DvsDirection,
    /// Cycle-accurate relative position in seconds since last reset / needle drop.
    pub relative_position_sec: f64,
    /// Carrier signal health & quadrature orthogonality (`0.0..=1.0`).
    pub signal_quality: f32,
    /// Instantaneous RMS carrier magnitude (`0.0..=1.0+`).
    pub carrier_rms: f32,
    /// True if a needle-drop reset occurred during the processed block.
    pub needle_drop_detected: bool,
    /// Cumulative number of needle-drop resets observed.
    pub needle_drop_count: u64,
    /// True while valid carrier signal is present above `signal_gate`.
    pub signal_present: bool,
}

/// Clean-room zero-allocation DVS quadrature timecode decoder (`1kHz` / `1.2kHz` / `2kHz`).
#[derive(Debug, Clone)]
pub struct DvsDecoder {
    config: DvsConfig,
    sr: f64,
    carrier_hz: f64,
    dc_r: f64,
    dc_prev_in: [f64; 2],
    dc_prev_out: [f64; 2],
    prev_l: f64,
    prev_r: f64,
    has_prev_valid: bool,

    vel_alpha: f64,
    env_alpha: f64,
    smooth_vel: f64,
    relative_position_sec: f64,

    // Quadrature health estimators (zero allocation).
    power_l: f64,
    power_r: f64,
    cross_lr: f64,
    vel_jitter_ema: f64,

    // Needle-lift / needle-drop state.
    signal_present: bool,
    ever_locked: bool,
    low_signal_samples: u64,
    needle_lift_samples: u64,
    needle_drop_count: u64,
}

impl DvsDecoder {
    pub fn new(config: DvsConfig) -> Self {
        let mut dec = Self {
            config,
            sr: 48_000.0,
            carrier_hz: 1_000.0,
            dc_r: 0.998,
            dc_prev_in: [0.0; 2],
            dc_prev_out: [0.0; 2],
            prev_l: 0.0,
            prev_r: 0.0,
            has_prev_valid: false,
            vel_alpha: 0.99,
            env_alpha: 0.995,
            smooth_vel: 0.0,
            relative_position_sec: 0.0,
            power_l: 0.0,
            power_r: 0.0,
            cross_lr: 0.0,
            vel_jitter_ema: 0.0,
            signal_present: false,
            ever_locked: false,
            low_signal_samples: 0,
            needle_lift_samples: 1200,
            needle_drop_count: 0,
        };
        dec.recompute_coeffs();
        dec
    }

    pub fn config(&self) -> &DvsConfig {
        &self.config
    }

    pub fn set_config(&mut self, config: DvsConfig) {
        self.config = config;
        self.recompute_coeffs();
    }

    pub fn set_carrier(&mut self, carrier: DvsCarrier) {
        self.config.carrier = carrier;
        self.recompute_coeffs();
    }

    pub fn set_rpm_mode(&mut self, rpm_mode: DvsRpmMode) {
        self.config.rpm_mode = rpm_mode;
    }

    fn recompute_coeffs(&mut self) {
        self.sr = (self.config.sample_rate as f64).max(8_000.0);
        self.carrier_hz = self.config.carrier.freq_hz() as f64;
        self.dc_r = (1.0 - (TAU * 15.0 / self.sr)).clamp(0.9, 0.9999);
        let vel_tau = (self.config.velocity_smooth_ms.max(0.2) as f64) * 1e-3;
        self.vel_alpha = (-1.0 / (vel_tau * self.sr)).exp();
        self.env_alpha = (-1.0 / (0.012 * self.sr)).exp();
        self.needle_lift_samples =
            ((self.config.needle_lift_hold_ms.max(1.0) as f64) * 1e-3 * self.sr).round() as u64;
    }

    /// Explicit needle-drop reset: clears phase/velocity state, zeros relative position,
    /// and increments `needle_drop_count`.
    pub fn needle_drop_reset(&mut self) {
        self.needle_drop_reset_to(0.0);
    }

    /// Needle-drop reset anchoring `relative_position_sec` to `position_sec`.
    pub fn needle_drop_reset_to(&mut self, position_sec: f64) {
        self.prev_l = 0.0;
        self.prev_r = 0.0;
        self.has_prev_valid = false;
        self.smooth_vel = 0.0;
        self.vel_jitter_ema = 0.0;
        self.relative_position_sec = position_sec;
        self.low_signal_samples = 0;
        self.needle_drop_count = self.needle_drop_count.saturating_add(1);
    }

    /// Reset all decoder state including DC blockers and drop counters.
    pub fn reset(&mut self) {
        self.dc_prev_in = [0.0; 2];
        self.dc_prev_out = [0.0; 2];
        self.prev_l = 0.0;
        self.prev_r = 0.0;
        self.has_prev_valid = false;
        self.smooth_vel = 0.0;
        self.relative_position_sec = 0.0;
        self.power_l = 0.0;
        self.power_r = 0.0;
        self.cross_lr = 0.0;
        self.vel_jitter_ema = 0.0;
        self.signal_present = false;
        self.ever_locked = false;
        self.low_signal_samples = 0;
        self.needle_drop_count = 0;
    }

    /// Process planar stereo timecode inputs with ZERO heap allocations.
    pub fn process(&mut self, left: &[f32], right: &[f32]) -> DvsOutput {
        let len = left.len().min(right.len());
        let mut needle_drop_detected = false;
        for i in 0..len {
            if self.process_sample(left[i], right[i]) {
                needle_drop_detected = true;
            }
        }
        self.snapshot(needle_drop_detected)
    }

    /// Process interleaved stereo `[L0, R0, L1, R1, ...]` timecode input with ZERO heap allocations.
    pub fn process_interleaved(&mut self, stereo: &[f32]) -> DvsOutput {
        let mut needle_drop_detected = false;
        for frame in stereo.chunks_exact(2) {
            if self.process_sample(frame[0], frame[1]) {
                needle_drop_detected = true;
            }
        }
        self.snapshot(needle_drop_detected)
    }

    /// Read current decoded state without consuming samples.
    pub fn output(&self) -> DvsOutput {
        self.snapshot(false)
    }

    #[inline]
    fn process_sample(&mut self, in_l: f32, in_r: f32) -> bool {
        let raw_l = if in_l.is_finite() { in_l as f64 } else { 0.0 };
        let raw_r = if in_r.is_finite() { in_r as f64 } else { 0.0 };

        let (mut l, mut r) = if self.config.dc_block {
            let yl = raw_l - self.dc_prev_in[0] + self.dc_r * self.dc_prev_out[0];
            self.dc_prev_in[0] = raw_l;
            self.dc_prev_out[0] = yl;

            let yr = raw_r - self.dc_prev_in[1] + self.dc_r * self.dc_prev_out[1];
            self.dc_prev_in[1] = raw_r;
            self.dc_prev_out[1] = yr;
            (yl, yr)
        } else {
            (raw_l, raw_r)
        };

        if self.config.invert_direction {
            core::mem::swap(&mut l, &mut r);
        }

        let ea = self.env_alpha;
        self.power_l = ea * self.power_l + (1.0 - ea) * (l * l);
        self.power_r = ea * self.power_r + (1.0 - ea) * (r * r);
        self.cross_lr = ea * self.cross_lr + (1.0 - ea) * (l * r);

        let mag = (l * l + r * r).sqrt();
        let gate = (self.config.signal_gate as f64).max(1e-4);
        let acquire = gate * 1.8;
        let mut needle_dropped = false;

        if mag < gate {
            self.low_signal_samples = self.low_signal_samples.saturating_add(1);
            self.has_prev_valid = false;
            self.smooth_vel *= self.vel_alpha;
            if self.low_signal_samples >= self.needle_lift_samples {
                self.signal_present = false;
                self.smooth_vel = 0.0;
            }
            return false;
        }

        // Signal is above gate.
        if !self.signal_present && mag >= acquire {
            if self.ever_locked && self.low_signal_samples >= self.needle_lift_samples {
                // Needle was lifted and has now dropped back onto the record.
                let pos = if self.config.reset_position_on_needle_drop {
                    0.0
                } else {
                    self.relative_position_sec
                };
                self.needle_drop_reset_to(pos);
                needle_dropped = true;
            }
            self.signal_present = true;
            self.ever_locked = true;
        }
        self.low_signal_samples = 0;

        if !self.has_prev_valid {
            self.prev_l = l;
            self.prev_r = r;
            self.has_prev_valid = true;
            return needle_dropped;
        }

        let dot = l * self.prev_l + r * self.prev_r;
        let cross = r * self.prev_l - l * self.prev_r;
        let dtheta = cross.atan2(dot);

        // Instantaneous speed ratio relative to nominal carrier.
        let inst_vel = (dtheta * self.sr) / (TAU * self.carrier_hz);
        self.smooth_vel = self.vel_alpha * self.smooth_vel + (1.0 - self.vel_alpha) * inst_vel;

        let jitter = (inst_vel - self.smooth_vel).abs();
        self.vel_jitter_ema = self.env_alpha * self.vel_jitter_ema + (1.0 - self.env_alpha) * jitter;

        self.relative_position_sec += dtheta / (TAU * self.carrier_hz);
        self.prev_l = l;
        self.prev_r = r;
        needle_dropped
    }

    fn snapshot(&self, needle_drop_detected: bool) -> DvsOutput {
        let rms_l = self.power_l.sqrt();
        let rms_r = self.power_r.sqrt();
        let carrier_rms = ((self.power_l + self.power_r) * 0.5).sqrt() as f32;

        let gate = (self.config.signal_gate as f64).max(1e-4);
        let quality = if !self.signal_present {
            0.0
        } else {
            let level_score = ((carrier_rms as f64 - gate * 0.5) / (gate * 4.0)).clamp(0.0, 1.0);
            let max_lr = rms_l.max(rms_r);
            let balance_score = if max_lr > 1e-9 {
                (rms_l.min(rms_r) / max_lr).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let denom_corr = (rms_l * rms_r).max(1e-12);
            let corr = (self.cross_lr.abs() / denom_corr).clamp(0.0, 1.0);
            let ortho_score = (1.0 - corr).clamp(0.0, 1.0);
            let coherence_score = (-self.vel_jitter_ema * 2.5).exp().clamp(0.0, 1.0);
            (level_score * balance_score * ortho_score * coherence_score).clamp(0.0, 1.0) as f32
        };

        let deadband = self.config.stop_velocity_threshold.max(0.0) as f64;
        let (vel, dir) = if !self.signal_present || self.smooth_vel.abs() < deadband {
            (0.0f32, DvsDirection::Stopped)
        } else if self.smooth_vel > 0.0 {
            (self.smooth_vel as f32, DvsDirection::Forward)
        } else {
            (self.smooth_vel as f32, DvsDirection::Reverse)
        };

        DvsOutput {
            velocity: vel,
            rpm: vel * self.config.rpm_mode.nominal_rpm(),
            direction: dir,
            relative_position_sec: self.relative_position_sec,
            signal_quality: quality,
            carrier_rms,
            needle_drop_detected,
            needle_drop_count: self.needle_drop_count,
            signal_present: self.signal_present,
        }
    }
}

/// Clean-room quadrature timecode carrier generator for calibration & deterministic tests.
#[derive(Debug, Clone)]
pub struct DvsTimecodeGenerator {
    sr: f64,
    carrier_hz: f64,
    phase: f64,
    amplitude: f32,
}

impl DvsTimecodeGenerator {
    pub fn new(sample_rate: f32, carrier: DvsCarrier) -> Self {
        Self {
            sr: (sample_rate as f64).max(8_000.0),
            carrier_hz: carrier.freq_hz() as f64,
            phase: 0.0,
            amplitude: 0.5,
        }
    }

    pub fn set_amplitude(&mut self, amplitude: f32) {
        self.amplitude = amplitude.clamp(0.0, 1.0);
    }

    /// Generate `len` stereo samples at signed `velocity` (`1.0` = 1x forward, `-1.0` = 1x reverse).
    pub fn generate(&mut self, velocity: f32, left: &mut [f32], right: &mut [f32]) {
        let len = left.len().min(right.len());
        let step = TAU * self.carrier_hz * (velocity as f64) / self.sr;
        let amp = self.amplitude;
        for i in 0..len {
            left[i] = amp * (self.phase.cos() as f32);
            right[i] = amp * (self.phase.sin() as f32);
            self.phase = (self.phase + step).rem_euclid(TAU);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_1khz_1k2hz_2khz_forward_reverse_and_position() {
        let sr = 48_000.0f32;
        for carrier in DvsCarrier::ALL_STANDARD {
            let mut tc_gen = DvsTimecodeGenerator::new(sr, carrier);
            let mut dec = DvsDecoder::new(DvsConfig {
                sample_rate: sr,
                carrier,
                ..Default::default()
            });

            // 0.25 s forward at +1.5x speed.
            let n = 12_000;
            let mut l = vec![0.0f32; n];
            let mut r = vec![0.0f32; n];
            tc_gen.generate(1.5, &mut l, &mut r);
            let out_fwd = dec.process(&l, &r);
            assert_eq!(out_fwd.direction, DvsDirection::Forward);
            assert!(
                (out_fwd.velocity - 1.5).abs() < 0.02,
                "carrier {:?}: vel {}",
                carrier,
                out_fwd.velocity
            );
            assert!((out_fwd.rpm - 50.0).abs() < 0.7);
            assert!(out_fwd.signal_quality > 0.90, "quality {}", out_fwd.signal_quality);
            assert!((out_fwd.relative_position_sec - 0.375).abs() < 0.01);

            // 0.25 s reverse at -0.75x speed.
            tc_gen.generate(-0.75, &mut l, &mut r);
            let out_rev = dec.process(&l, &r);
            assert_eq!(out_rev.direction, DvsDirection::Reverse);
            assert!((out_rev.velocity + 0.75).abs() < 0.02);
            // Net position: 0.375 - 0.1875 = 0.1875 s.
            assert!(
                (out_rev.relative_position_sec - 0.1875).abs() < 0.01,
                "pos {}",
                out_rev.relative_position_sec
            );
        }
    }

    #[test]
    fn needle_drop_resets_after_lift_and_explicit_reset_works() {
        let sr = 48_000.0f32;
        let mut tc_gen = DvsTimecodeGenerator::new(sr, DvsCarrier::Tone2000Hz);
        let mut dec = DvsDecoder::new(DvsConfig {
            sample_rate: sr,
            carrier: DvsCarrier::Tone2000Hz,
            rpm_mode: DvsRpmMode::Rpm45,
            ..Default::default()
        });

        let mut l = vec![0.0f32; 4800];
        let mut r = vec![0.0f32; 4800];
        tc_gen.generate(1.0, &mut l, &mut r);
        let out1 = dec.process(&l, &r);
        assert!(out1.signal_present);
        assert!((out1.rpm - 45.0).abs() < 0.5);
        assert!(out1.relative_position_sec > 0.08);

        // Lift needle: 60 ms silence.
        let sil = vec![0.0f32; 2880];
        let out_lift = dec.process(&sil, &sil);
        assert!(!out_lift.signal_present);
        assert_eq!(out_lift.direction, DvsDirection::Stopped);
        assert_eq!(out_lift.signal_quality, 0.0);

        // Drop needle back onto record -> triggers needle_drop_detected & resets position.
        tc_gen.generate(1.0, &mut l, &mut r);
        let out_drop = dec.process(&l, &r);
        assert!(out_drop.needle_drop_detected);
        assert_eq!(out_drop.needle_drop_count, 1);
        assert!((out_drop.relative_position_sec - 0.1).abs() < 0.015);

        dec.needle_drop_reset();
        let after = dec.output();
        assert_eq!(after.relative_position_sec, 0.0);
        assert_eq!(after.needle_drop_count, 2);
    }

    #[test]
    fn mono_and_noise_signals_report_low_signal_quality() {
        let sr = 48_000.0f32;
        let mut dec = DvsDecoder::new(DvsConfig {
            sample_rate: sr,
            ..Default::default()
        });
        let n = 4800;
        let mono: Vec<f32> = (0..n)
            .map(|i| 0.5 * (TAU as f32 * 1000.0 * i as f32 / sr).sin())
            .collect();
        let out_mono = dec.process(&mono, &mono);
        assert!(
            out_mono.signal_quality < 0.1,
            "mono signal should have near-zero quadrature quality, got {}",
            out_mono.signal_quality
        );

        dec.reset();
        let mut state = 0x1234_5678u32;
        let mut next_noise = || {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            ((state as f32 / u32::MAX as f32) * 2.0 - 1.0) * 0.4
        };
        let nl: Vec<f32> = (0..n).map(|_| next_noise()).collect();
        let nr: Vec<f32> = (0..n).map(|_| next_noise()).collect();
        let out_noise = dec.process(&nl, &nr);
        assert!(
            out_noise.signal_quality < 0.35,
            "white noise should have low quality, got {}",
            out_noise.signal_quality
        );
    }
}
