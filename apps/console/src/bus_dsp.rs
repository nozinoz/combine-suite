//! Real-time per-bus DSP primitives for Combine : Console:
//! - Sample-accurate Per-Bus Delay Line (`0.0..=1000.0 ms`) for Bluetooth + wired
//!   speaker synchronization and venue delay towers.
//! - Configurable 4th-order Linkwitz-Riley (24 dB/oct) PA Crossover (`FullRange`,
//!   `LowSubOnly`, `MidHighTops`, `HighOnly`), sharing `combine_engine::isolator`'s
//!   dual-Butterworth topology.
//!
//! Zero heap allocations on any audio callback method (`process_sample`, `process_block`).

use serde::{Deserialize, Serialize};
use std::f32::consts::FRAC_1_SQRT_2;

pub const MAX_BUS_DELAY_MS: f32 = 1000.0;

/// Real-time stereo delay line (`0..1000 ms`) pre-allocated for a fixed sample rate.
#[derive(Clone, Debug)]
pub struct BusDelayLine {
    sample_rate: f32,
    delay_ms: f32,
    delay_samples: f32,
    buf: Vec<[f32; 2]>,
    write_idx: usize,
}

impl BusDelayLine {
    pub fn new(sample_rate: u32) -> Self {
        let sr = sample_rate.clamp(8_000, 192_000) as usize;
        // Guard +2 frames for fractional interpolation at 1000.0 ms
        let cap = ((sr * (MAX_BUS_DELAY_MS as usize + 50)) / 1000).max(64);
        Self {
            sample_rate: sr as f32,
            delay_ms: 0.0,
            delay_samples: 0.0,
            buf: vec![[0.0, 0.0]; cap],
            write_idx: 0,
        }
    }

    pub fn sample_rate(&self) -> f32 {
        self.sample_rate
    }

    pub fn delay_ms(&self) -> f32 {
        self.delay_ms
    }

    /// Updates target delay (`0.0..=1000.0 ms`) with zero allocation.
    pub fn set_delay_ms(&mut self, delay_ms: f32) {
        let clamped = delay_ms.clamp(0.0, MAX_BUS_DELAY_MS);
        self.delay_ms = clamped;
        let max_safe = (self.buf.len().saturating_sub(3)) as f32;
        self.delay_samples = (clamped * 0.001 * self.sample_rate).clamp(0.0, max_safe);
    }

    pub fn reset(&mut self) {
        self.buf.fill([0.0, 0.0]);
        self.write_idx = 0;
    }

    #[inline]
    pub fn process_sample(&mut self, input: [f32; 2]) -> [f32; 2] {
        let cap = self.buf.len();
        self.buf[self.write_idx] = input;
        let out = if self.delay_samples <= 0.001 {
            input
        } else {
            let whole = self.delay_samples.floor() as usize;
            let frac = self.delay_samples - whole as f32;
            let idx0 = (self.write_idx + cap - (whole % cap)) % cap;
            let idx1 = (self.write_idx + cap - ((whole + 1) % cap)) % cap;
            let s0 = self.buf[idx0];
            let s1 = self.buf[idx1];
            [
                s0[0] + (s1[0] - s0[0]) * frac,
                s0[1] + (s1[1] - s0[1]) * frac,
            ]
        };
        self.write_idx = (self.write_idx + 1) % cap;
        out
    }

    pub fn process_block(&mut self, frames: &mut [[f32; 2]]) {
        for frame in frames.iter_mut() {
            *frame = self.process_sample(*frame);
        }
    }
}

/// Speaker / zone output band routing mode for the software PA Crossover.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CrossoverBandMode {
    /// Phase-coherent flat sum across all bands (bypass split attenuation).
    FullRange,
    /// Subwoofer low-pass only (`< low_xover_hz`, LR4 24 dB/oct).
    LowSubOnly,
    /// Main tops / satellites high-pass (`> low_xover_hz`, LR4 24 dB/oct).
    MidHighTops,
    /// HF horn / tweeter high-pass (`> high_xover_hz`, LR4 24 dB/oct).
    HighOnly,
}

impl CrossoverBandMode {
    pub const ALL: &'static [Self] = &[
        Self::FullRange,
        Self::LowSubOnly,
        Self::MidHighTops,
        Self::HighOnly,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::FullRange => "Full Range",
            Self::LowSubOnly => "Sub LP",
            Self::MidHighTops => "Tops HP",
            Self::HighOnly => "HF Only",
        }
    }
}

#[derive(Clone, Copy, Default, Debug)]
struct Bq {
    b: [f32; 3],
    a: [f32; 2],
    z: [f32; 2],
}

impl Bq {
    fn design(hp: bool, fc: f32, sr: f32) -> Self {
        let w = 2.0 * std::f32::consts::PI * fc.clamp(15.0, sr * 0.45) / sr;
        let (s, c) = w.sin_cos();
        let alpha = s / (2.0 * FRAC_1_SQRT_2);
        let a0 = 1.0 + alpha;
        let (b0, b1, b2) = if hp {
            ((1.0 + c) * 0.5, -(1.0 + c), (1.0 + c) * 0.5)
        } else {
            ((1.0 - c) * 0.5, 1.0 - c, (1.0 - c) * 0.5)
        };
        Self {
            b: [b0 / a0, b1 / a0, b2 / a0],
            a: [-2.0 * c / a0, (1.0 - alpha) / a0],
            z: [0.0; 2],
        }
    }

    #[inline]
    fn tick(&mut self, x: f32) -> f32 {
        let y = self.b[0] * x + self.z[0];
        self.z[0] = self.b[1] * x - self.a[0] * y + self.z[1];
        self.z[1] = self.b[2] * x - self.a[1] * y;
        y
    }
}

#[derive(Clone, Copy, Default, Debug)]
struct Lr4([Bq; 2]);

impl Lr4 {
    fn new(hp: bool, fc: f32, sr: f32) -> Self {
        Self([Bq::design(hp, fc, sr); 2])
    }

    #[inline]
    fn tick(&mut self, x: f32) -> f32 {
        let y = self.0[0].tick(x);
        self.0[1].tick(y)
    }
}

#[derive(Clone, Copy, Default, Debug)]
struct XoverChan {
    lo_lp: Lr4,
    lo_hp: Lr4,
    hi_lp: Lr4,
    hi_hp: Lr4,
    ap_lo: Lr4,
    ap_hi: Lr4,
}

/// Software PA 24 dB/oct Linkwitz-Riley Crossover (low/sub split + HF split).
#[derive(Clone, Debug)]
pub struct PaCrossoverFilter {
    sample_rate: f32,
    low_xover_hz: f32,
    high_xover_hz: f32,
    mode: CrossoverBandMode,
    ch: [XoverChan; 2],
}

impl PaCrossoverFilter {
    pub fn new(sample_rate: u32, low_xover_hz: f32, high_xover_hz: f32) -> Self {
        let mut s = Self {
            sample_rate: sample_rate.clamp(8_000, 192_000) as f32,
            low_xover_hz: low_xover_hz.clamp(40.0, 500.0),
            high_xover_hz: high_xover_hz.clamp(800.0, 12_000.0),
            mode: CrossoverBandMode::FullRange,
            ch: [XoverChan::default(); 2],
        };
        s.redesign();
        s
    }

    pub fn set_params(&mut self, low_xover_hz: f32, high_xover_hz: f32, mode: CrossoverBandMode) {
        let lo = low_xover_hz.clamp(40.0, 500.0);
        let hi = high_xover_hz.clamp(800.0, 12_000.0);
        self.mode = mode;
        if (self.low_xover_hz - lo).abs() > 0.25 || (self.high_xover_hz - hi).abs() > 0.25 {
            self.low_xover_hz = lo;
            self.high_xover_hz = hi;
            self.redesign();
        }
    }

    fn redesign(&mut self) {
        let sr = self.sample_rate;
        let c = XoverChan {
            lo_lp: Lr4::new(false, self.low_xover_hz, sr),
            lo_hp: Lr4::new(true, self.low_xover_hz, sr),
            hi_lp: Lr4::new(false, self.high_xover_hz, sr),
            hi_hp: Lr4::new(true, self.high_xover_hz, sr),
            ap_lo: Lr4::new(false, self.high_xover_hz, sr),
            ap_hi: Lr4::new(true, self.high_xover_hz, sr),
        };
        self.ch = [c, c];
    }

    #[inline]
    pub fn process_sample(&mut self, input: [f32; 2]) -> [f32; 2] {
        let mut out = [0.0f32; 2];
        for c in 0..2 {
            let f = &mut self.ch[c];
            let lo = f.lo_lp.tick(input[c]);
            let rest = f.lo_hp.tick(input[c]);
            let mid = f.hi_lp.tick(rest);
            let hi = f.hi_hp.tick(rest);
            let lo_comp = f.ap_lo.tick(lo) + f.ap_hi.tick(lo);
            out[c] = match self.mode {
                CrossoverBandMode::FullRange => lo_comp + mid + hi,
                CrossoverBandMode::LowSubOnly => lo_comp,
                CrossoverBandMode::MidHighTops => mid + hi,
                CrossoverBandMode::HighOnly => hi,
            };
        }
        out
    }

    pub fn process_block(&mut self, frames: &mut [[f32; 2]]) {
        for frame in frames.iter_mut() {
            *frame = self.process_sample(*frame);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delay_line_aligns_bluetooth_100ms_and_1000ms_accurately() {
        let sr = 48_000u32;
        let mut d = BusDelayLine::new(sr);
        d.set_delay_ms(100.0);
        // 100 ms at 48 kHz = 4800 frames.
        for i in 0..5000 {
            let inp = if i == 10 { [1.0, -0.5] } else { [0.0, 0.0] };
            let out = d.process_sample(inp);
            if i == 4810 {
                assert!((out[0] - 1.0).abs() < 1e-4, "expected delayed L impulse at 4810, got {}", out[0]);
                assert!((out[1] + 0.5).abs() < 1e-4, "expected delayed R impulse at 4810, got {}", out[1]);
            } else if i < 4809 {
                assert!(out[0].abs() < 1e-6);
            }
        }

        // Verify upper bound clamp (1000 ms) is accepted without allocation/panic
        d.reset();
        d.set_delay_ms(1500.0);
        assert_eq!(d.delay_ms(), 1000.0);
        let first = d.process_sample([0.8, 0.8]);
        assert_eq!(first, [0.0, 0.0]);
    }

    fn rms_db(hz: f32, mode: CrossoverBandMode) -> f32 {
        let sr = 48_000u32;
        let mut xov = PaCrossoverFilter::new(sr, 120.0, 3200.0);
        xov.set_params(120.0, 3200.0, mode);
        let mut sum = 0.0f64;
        let mut n = 0usize;
        for i in 0..48_000 {
            let s = (2.0 * std::f32::consts::PI * hz * i as f32 / sr as f32).sin();
            let y = xov.process_sample([s, s]);
            if i >= 24_000 {
                sum += (y[0] as f64) * (y[0] as f64);
                n += 1;
            }
        }
        let rms = (sum / n as f64).sqrt() as f32;
        20.0 * (rms / FRAC_1_SQRT_2).max(1e-7).log10()
    }

    #[test]
    fn lr4_crossover_attenuates_stopbands_and_sums_flat() {
        let sub_pass = rms_db(50.0, CrossoverBandMode::LowSubOnly);
        let sub_stop = rms_db(50.0, CrossoverBandMode::MidHighTops);
        let full_mid = rms_db(400.0, CrossoverBandMode::FullRange);
        let hf_stop = rms_db(400.0, CrossoverBandMode::HighOnly);

        assert!(sub_pass.abs() < 0.6, "50 Hz should pass LowSubOnly: {sub_pass} dB");
        assert!(sub_stop < -24.0, "50 Hz should be rejected >24 dB on Tops HP: {sub_stop} dB");
        assert!(full_mid.abs() < 0.25, "FullRange LR4 sum should be flat: {full_mid} dB");
        assert!(hf_stop < -30.0, "400 Hz should be rejected on HF Only: {hf_stop} dB");
    }
}
