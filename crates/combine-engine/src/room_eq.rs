//! FOH acoustic DSP primitives:
//! - Dual-spectrum 1/3-octave ISO RTA analyzer (`DualSpectrumRta`)
//! - Parametric room EQ band suggester (`suggest_room_eq`) + zero-alloc `RoomEqBank`
//! - Narrowband ringing / acoustic feedback notch detector (`FeedbackNotchDetector`)
//!   + zero-alloc `FeedbackNotchBank`
//!
//! Real-time rule: `RoomEqBank::process_*`, `FeedbackNotchBank::process_*`,
//! `DualSpectrumRta::analyze_frames`, and `FeedbackNotchDetector::analyze_block`
//! perform ZERO heap allocations in steady state.
//! Boundary rule: zero `egui`, `eframe`, `cpal`, `windows-sys`, `ort`, or `cfg(windows)`.

use std::f32::consts::PI;
use std::sync::Arc;

use rustfft::num_complex::Complex;
use rustfft::{Fft, FftPlanner};

use crate::clean_dsp::Biquad;

/// Number of standard ISO 1/3-octave RTA center frequencies (`20 Hz .. 20 kHz`).
pub const RTA_BAND_COUNT: usize = 31;

/// Standard ISO 1/3-octave center frequencies in Hz.
pub const ISO_THIRD_OCTAVE_HZ: [f32; RTA_BAND_COUNT] = [
    20.0, 25.0, 31.5, 40.0, 50.0, 63.0, 80.0, 100.0, 125.0, 160.0, 200.0, 250.0, 315.0, 400.0,
    500.0, 630.0, 800.0, 1000.0, 1250.0, 1600.0, 2000.0, 2500.0, 3150.0, 4000.0, 5000.0, 6300.0,
    8000.0, 10000.0, 12500.0, 16000.0, 20000.0,
];

/// Maximum number of parametric bands held by [`RoomEqBank`].
pub const MAX_ROOM_EQ_BANDS: usize = 8;

/// Maximum number of dynamic feedback notches held by [`FeedbackNotchBank`].
pub const MAX_FEEDBACK_NOTCHES: usize = 12;

/// Target acoustic response curve for FOH room calibration.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum TargetCurve {
    #[default]
    Flat,
    /// Gentle live-sound house curve (+2.5 dB sub/low warmth, -1.5 dB/oct rolloff above 4 kHz).
    WarmHouse,
    /// Slight upper-mid presence lift around 2-4 kHz for vocal clarity.
    VocalPresence,
    /// Explicit per-band target offset in dB across [`ISO_THIRD_OCTAVE_HZ`].
    Custom([f32; RTA_BAND_COUNT]),
}

impl TargetCurve {
    /// Target offset in dB for ISO 1/3-octave band `band_idx`.
    pub fn band_offset_db(self, band_idx: usize) -> f32 {
        let idx = band_idx.min(RTA_BAND_COUNT - 1);
        let f = ISO_THIRD_OCTAVE_HZ[idx];
        match self {
            Self::Flat => 0.0,
            Self::WarmHouse => {
                let low = if f < 100.0 {
                    2.5 * (100.0 / f).log2().clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let high = if f > 4_000.0 {
                    -1.5 * (f / 4_000.0).log2()
                } else {
                    0.0
                };
                low + high
            }
            Self::VocalPresence => {
                let dist = (f / 2_800.0).log2();
                2.0 * (-0.5 * dist * dist).exp()
            }
            Self::Custom(arr) => arr[idx],
        }
    }
}

/// Filter topology for a suggested room EQ band.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum RoomEqBandKind {
    LowShelf,
    #[default]
    Peaking,
    HighShelf,
}

/// Suggested corrective room EQ band derived from dual-spectrum RTA comparison.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RoomEqSuggestion {
    pub freq_hz: f32,
    pub gain_db: f32,
    pub q: f32,
    pub kind: RoomEqBandKind,
    /// Measured deviation before correction (dB, positive = room excess).
    pub error_db: f32,
    /// Confidence score (`0.0..=1.0`).
    pub confidence: f32,
}

/// Configuration for [`suggest_room_eq`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RoomEqConfig {
    pub sample_rate: f32,
    pub max_bands: usize,
    pub min_deviation_db: f32,
    pub max_cut_db: f32,
    pub max_boost_db: f32,
    pub min_freq_hz: f32,
    pub max_freq_hz: f32,
    pub target_curve: TargetCurve,
}

impl Default for RoomEqConfig {
    fn default() -> Self {
        Self {
            sample_rate: 48_000.0,
            max_bands: 6,
            min_deviation_db: 1.8,
            max_cut_db: -12.0,
            max_boost_db: 6.0,
            min_freq_hz: 40.0,
            max_freq_hz: 16_000.0,
            target_curve: TargetCurve::Flat,
        }
    }
}

/// Result of comparing reference and measurement 1/3-octave RTA spectra.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DualSpectrumSnapshot {
    pub ref_db: [f32; RTA_BAND_COUNT],
    pub meas_db: [f32; RTA_BAND_COUNT],
    /// Level-aligned room error (`meas_db - ref_db - offset - target_db`).
    pub delta_db: [f32; RTA_BAND_COUNT],
    pub alignment_offset_db: f32,
}

impl Default for DualSpectrumSnapshot {
    fn default() -> Self {
        Self {
            ref_db: [-120.0; RTA_BAND_COUNT],
            meas_db: [-120.0; RTA_BAND_COUNT],
            delta_db: [0.0; RTA_BAND_COUNT],
            alignment_offset_db: 0.0,
        }
    }
}

/// Dual-spectrum 1/3-octave ISO RTA analyzer comparing a reference feed against a measurement mic.
pub struct DualSpectrumRta {
    sample_rate: f32,
    fft_size: usize,
    smoothing: f32,
    fft: Arc<dyn Fft<f32>>,
    window: Vec<f32>,
    fft_buf: Vec<Complex<f32>>,
    scratch: Vec<Complex<f32>>,
    band_bin_ranges: [(usize, usize); RTA_BAND_COUNT],
    ref_power: [f32; RTA_BAND_COUNT],
    meas_power: [f32; RTA_BAND_COUNT],
    target: TargetCurve,
    frames_analyzed: u64,
}

impl DualSpectrumRta {
    pub fn new(sample_rate: f32, fft_size: usize, smoothing: f32) -> Self {
        let sr = sample_rate.max(8_000.0);
        let n = fft_size.clamp(512, 16_384).next_power_of_two();
        let mut planner = FftPlanner::<f32>::new();
        let fft = planner.plan_fft_forward(n);
        let scratch_len = fft.get_inplace_scratch_len();
        let window = hann_window(n);
        let band_bin_ranges = compute_iso_bin_ranges(sr, n);
        Self {
            sample_rate: sr,
            fft_size: n,
            smoothing: smoothing.clamp(0.0, 0.98),
            fft,
            window,
            fft_buf: vec![Complex::new(0.0, 0.0); n],
            scratch: vec![Complex::new(0.0, 0.0); scratch_len],
            band_bin_ranges,
            ref_power: [1e-12; RTA_BAND_COUNT],
            meas_power: [1e-12; RTA_BAND_COUNT],
            target: TargetCurve::Flat,
            frames_analyzed: 0,
        }
    }

    pub fn set_target_curve(&mut self, target: TargetCurve) {
        self.target = target;
    }

    pub fn reset(&mut self) {
        self.ref_power = [1e-12; RTA_BAND_COUNT];
        self.meas_power = [1e-12; RTA_BAND_COUNT];
        self.frames_analyzed = 0;
    }

    /// Analyze a pair of time-domain mono frames (`reference`, `measurement`) with ZERO heap allocations.
    pub fn analyze_frames(&mut self, reference: &[f32], measurement: &[f32]) -> DualSpectrumSnapshot {
        let mut ref_cur = [0.0f32; RTA_BAND_COUNT];
        let mut meas_cur = [0.0f32; RTA_BAND_COUNT];

        self.compute_band_power(reference, &mut ref_cur);
        self.compute_band_power(measurement, &mut meas_cur);

        let alpha = if self.frames_analyzed == 0 {
            0.0
        } else {
            self.smoothing
        };
        for b in 0..RTA_BAND_COUNT {
            self.ref_power[b] = alpha * self.ref_power[b] + (1.0 - alpha) * ref_cur[b];
            self.meas_power[b] = alpha * self.meas_power[b] + (1.0 - alpha) * meas_cur[b];
        }
        self.frames_analyzed = self.frames_analyzed.saturating_add(1);
        self.snapshot()
    }

    fn compute_band_power(&mut self, samples: &[f32], out_power: &mut [f32; RTA_BAND_COUNT]) {
        let n = self.fft_size;
        let copy_len = samples.len().min(n);
        for i in 0..copy_len {
            self.fft_buf[i] = Complex::new(samples[i] * self.window[i], 0.0);
        }
        for i in copy_len..n {
            self.fft_buf[i] = Complex::new(0.0, 0.0);
        }
        self.fft.process_with_scratch(&mut self.fft_buf, &mut self.scratch);

        let inv_norm = 1.0 / (n as f32 * 0.5).max(1.0);
        for (b, &(lo, hi)) in self.band_bin_ranges.iter().enumerate() {
            if lo >= hi {
                out_power[b] = 1e-12;
                continue;
            }
            let mut sum = 0.0f32;
            for bin in lo..hi {
                let re = self.fft_buf[bin].re * inv_norm;
                let im = self.fft_buf[bin].im * inv_norm;
                sum += re * re + im * im;
            }
            out_power[b] = (sum / (hi - lo) as f32).max(1e-12);
        }
    }

    /// Build a [`DualSpectrumSnapshot`] from the current smoothed power accumulators.
    pub fn snapshot(&self) -> DualSpectrumSnapshot {
        let mut ref_db = [-120.0f32; RTA_BAND_COUNT];
        let mut meas_db = [-120.0f32; RTA_BAND_COUNT];
        for b in 0..RTA_BAND_COUNT {
            ref_db[b] = 10.0 * self.ref_power[b].max(1e-12).log10();
            meas_db[b] = 10.0 * self.meas_power[b].max(1e-12).log10();
        }
        compute_dual_spectrum_delta(&ref_db, &meas_db, self.target)
    }

    pub fn sample_rate(&self) -> f32 {
        self.sample_rate
    }
}

/// Compare explicit reference and measurement 1/3-octave dB spectra against `target`.
pub fn compute_dual_spectrum_delta(
    ref_db: &[f32; RTA_BAND_COUNT],
    meas_db: &[f32; RTA_BAND_COUNT],
    target: TargetCurve,
) -> DualSpectrumSnapshot {
    // Align overall level using the midband (250 Hz .. 4 kHz, indices 11..=23) mean difference
    // where reference signal is above noise floor.
    let mut sum = 0.0f32;
    let mut count = 0u32;
    for b in 11..=23 {
        if ref_db[b] > -85.0 && meas_db[b] > -85.0 {
            sum += meas_db[b] - ref_db[b] - target.band_offset_db(b);
            count += 1;
        }
    }
    let offset = if count > 0 { sum / count as f32 } else { 0.0 };

    let mut delta_db = [0.0f32; RTA_BAND_COUNT];
    for b in 0..RTA_BAND_COUNT {
        if ref_db[b] > -95.0 {
            delta_db[b] = (meas_db[b] - ref_db[b]) - offset - target.band_offset_db(b);
        } else {
            delta_db[b] = 0.0;
        }
    }

    DualSpectrumSnapshot {
        ref_db: *ref_db,
        meas_db: *meas_db,
        delta_db,
        alignment_offset_db: offset,
    }
}

/// Suggest parametric room EQ bands to flatten `snapshot.delta_db` via greedy peak fitting
/// and analytic biquad residual subtraction.
pub fn suggest_room_eq(
    snapshot: &DualSpectrumSnapshot,
    config: RoomEqConfig,
) -> Vec<RoomEqSuggestion> {
    let max_bands = config.max_bands.min(MAX_ROOM_EQ_BANDS);
    if max_bands == 0 {
        return Vec::new();
    }
    let sr = config.sample_rate.max(8_000.0) as f64;
    let mut residual = snapshot.delta_db;
    let mut out = Vec::with_capacity(max_bands);

    for _ in 0..max_bands {
        // Locate largest absolute residual deviation within configured frequency limits.
        let mut best_idx = None;
        let mut best_abs = config.min_deviation_db.max(0.2);
        for (b, &err) in residual.iter().enumerate() {
            let f = ISO_THIRD_OCTAVE_HZ[b];
            if f < config.min_freq_hz || f > config.max_freq_hz {
                continue;
            }
            if snapshot.ref_db[b] <= -95.0 {
                continue;
            }
            // Do not chase opposite-sign skirt ripple induced by an adjacent corrective filter.
            let orig = snapshot.delta_db[b];
            if orig.abs() < config.min_deviation_db * 0.5 || err * orig <= 0.0 {
                continue;
            }
            let a = err.abs();
            if a > best_abs {
                best_abs = a;
                best_idx = Some(b);
            }
        }
        let Some(idx) = best_idx else {
            break;
        };

        let err = residual[idx];
        let freq_hz = ISO_THIRD_OCTAVE_HZ[idx];
        let gain_db = (-err).clamp(config.max_cut_db, config.max_boost_db);
        if gain_db.abs() < 0.25 {
            break;
        }

        // Estimate bandwidth at half-height around `idx` to compute Q.
        let half = err * 0.5;
        let mut left_b = idx;
        while left_b > 0 && (residual[left_b - 1] * err > 0.0) && residual[left_b - 1].abs() >= half.abs() {
            left_b -= 1;
        }
        let mut right_b = idx;
        while right_b + 1 < RTA_BAND_COUNT
            && (residual[right_b + 1] * err > 0.0)
            && residual[right_b + 1].abs() >= half.abs()
        {
            right_b += 1;
        }
        let oct_bw = ((right_b - left_b + 1) as f32 / 3.0).clamp(1.0 / 3.0, 2.5);
        let q = (1.414 / oct_bw).clamp(0.5, 6.0);

        let kind = if idx <= 3 {
            RoomEqBandKind::LowShelf
        } else if idx >= RTA_BAND_COUNT - 4 {
            RoomEqBandKind::HighShelf
        } else {
            RoomEqBandKind::Peaking
        };

        let bq = match kind {
            RoomEqBandKind::LowShelf => Biquad::low_shelf(sr, freq_hz as f64, 0.707, gain_db as f64),
            RoomEqBandKind::Peaking => Biquad::peaking(sr, freq_hz as f64, q as f64, gain_db as f64),
            RoomEqBandKind::HighShelf => Biquad::high_shelf(sr, freq_hz as f64, 0.707, gain_db as f64),
        };
        for (b, res_b) in residual.iter_mut().enumerate() {
            let f = ISO_THIRD_OCTAVE_HZ[b] as f64;
            if f < sr * 0.49 {
                *res_b += bq.mag_db(sr, f) as f32;
            }
        }

        let confidence = (best_abs / 12.0).clamp(0.15, 1.0);
        out.push(RoomEqSuggestion {
            freq_hz,
            gain_db,
            q,
            kind,
            error_db: err,
            confidence,
        });
    }

    out.sort_by(|a, b| a.freq_hz.total_cmp(&b.freq_hz));
    out
}

/// Zero-allocation stereo parametric room EQ filter bank (`MAX_ROOM_EQ_BANDS` sections).
#[derive(Debug, Clone)]
pub struct RoomEqBank {
    sample_rate: f64,
    active_bands: usize,
    filters: [[Biquad; MAX_ROOM_EQ_BANDS]; 2],
    bypass: bool,
}

impl RoomEqBank {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate: (sample_rate as f64).max(8_000.0),
            active_bands: 0,
            filters: [[Biquad::IDENTITY; MAX_ROOM_EQ_BANDS]; 2],
            bypass: false,
        }
    }

    pub fn set_bypass(&mut self, bypass: bool) {
        self.bypass = bypass;
    }

    pub fn active_bands(&self) -> usize {
        self.active_bands
    }

    pub fn load_suggestions(&mut self, suggestions: &[RoomEqSuggestion]) {
        let count = suggestions.len().min(MAX_ROOM_EQ_BANDS);
        self.active_bands = count;
        let sr = self.sample_rate;
        for (i, s) in suggestions.iter().take(count).enumerate() {
            let f = (s.freq_hz as f64).clamp(15.0, sr * 0.49);
            let q = (s.q as f64).clamp(0.2, 18.0);
            let g = (s.gain_db as f64).clamp(-24.0, 18.0);
            let bq = match s.kind {
                RoomEqBandKind::LowShelf => Biquad::low_shelf(sr, f, q.min(1.0), g),
                RoomEqBandKind::Peaking => Biquad::peaking(sr, f, q, g),
                RoomEqBandKind::HighShelf => Biquad::high_shelf(sr, f, q.min(1.0), g),
            };
            self.filters[0][i].set(bq);
            self.filters[1][i].set(bq);
        }
        for i in count..MAX_ROOM_EQ_BANDS {
            self.filters[0][i] = Biquad::IDENTITY;
            self.filters[1][i] = Biquad::IDENTITY;
        }
    }

    pub fn reset(&mut self) {
        for ch in 0..2 {
            for b in 0..MAX_ROOM_EQ_BANDS {
                self.filters[ch][b].reset();
            }
        }
    }

    /// Process stereo split buffers in-place with ZERO heap allocations.
    pub fn process_stereo(&mut self, left: &mut [f32], right: &mut [f32]) {
        if self.bypass || self.active_bands == 0 {
            return;
        }
        let len = left.len().min(right.len());
        for i in 0..len {
            let mut l = left[i] as f64;
            let mut r = right[i] as f64;
            for b in 0..self.active_bands {
                l = self.filters[0][b].process(l);
                r = self.filters[1][b].process(r);
            }
            left[i] = l as f32;
            right[i] = r as f32;
        }
    }
}

// -----------------------------------------------------------------------------
// Feedback notch detector & narrowband filter bank
// -----------------------------------------------------------------------------

/// Configuration for [`FeedbackNotchDetector`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FeedbackNotchConfig {
    pub sample_rate: f32,
    pub fft_size: usize,
    /// Minimum peak-over-neighborhood prominence in dB (`10.0..=24.0`).
    pub prominence_db: f32,
    /// Minimum peak level in dBFS to ignore quiet room floor.
    pub min_level_dbfs: f32,
    /// Consecutive frames a narrow peak must persist before firing a notch.
    pub persistence_frames: u16,
    pub default_q: f32,
    pub default_cut_db: f32,
    pub min_freq_hz: f32,
    pub max_freq_hz: f32,
}

impl Default for FeedbackNotchConfig {
    fn default() -> Self {
        Self {
            sample_rate: 48_000.0,
            fft_size: 4096,
            prominence_db: 12.0,
            min_level_dbfs: -52.0,
            persistence_frames: 2,
            default_q: 18.0,
            default_cut_db: -12.0,
            min_freq_hz: 80.0,
            max_freq_hz: 12_000.0,
        }
    }
}

/// Detected narrowband acoustic feedback candidate.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FeedbackNotchCandidate {
    pub freq_hz: f32,
    pub level_dbfs: f32,
    pub prominence_db: f32,
    pub q: f32,
    pub suggested_cut_db: f32,
    pub persistence_frames: u16,
}

/// Real-time-safe narrowband ringing & acoustic feedback detector.
pub struct FeedbackNotchDetector {
    config: FeedbackNotchConfig,
    fft_size: usize,
    bin_hz: f32,
    fft: Arc<dyn Fft<f32>>,
    window: Vec<f32>,
    fft_buf: Vec<Complex<f32>>,
    scratch: Vec<Complex<f32>>,
    mag_db: Vec<f32>,
    persistence: Vec<u16>,
    min_bin: usize,
    max_bin: usize,
}

impl FeedbackNotchDetector {
    pub fn new(mut config: FeedbackNotchConfig) -> Self {
        config.sample_rate = config.sample_rate.max(8_000.0);
        let n = config.fft_size.clamp(512, 16_384).next_power_of_two();
        config.fft_size = n;
        let mut planner = FftPlanner::<f32>::new();
        let fft = planner.plan_fft_forward(n);
        let scratch_len = fft.get_inplace_scratch_len();
        let half = n / 2 + 1;
        let bin_hz = config.sample_rate / n as f32;
        let min_bin = ((config.min_freq_hz / bin_hz).ceil() as usize).clamp(4, half.saturating_sub(5));
        let max_bin = ((config.max_freq_hz / bin_hz).floor() as usize).clamp(min_bin, half.saturating_sub(5));
        Self {
            config,
            fft_size: n,
            bin_hz,
            fft,
            window: hann_window(n),
            fft_buf: vec![Complex::new(0.0, 0.0); n],
            scratch: vec![Complex::new(0.0, 0.0); scratch_len],
            mag_db: vec![-120.0; half],
            persistence: vec![0; half],
            min_bin,
            max_bin,
        }
    }

    pub fn reset(&mut self) {
        self.mag_db.fill(-120.0);
        self.persistence.fill(0);
    }

    /// Analyze a mono frame block into `out` (capped by `out.len()`) with ZERO internal heap allocations.
    /// Returns the number of candidates written to `out`.
    pub fn analyze_block_into(
        &mut self,
        samples: &[f32],
        out: &mut [FeedbackNotchCandidate],
    ) -> usize {
        if out.is_empty() || samples.is_empty() {
            return 0;
        }
        let n = self.fft_size;
        let copy_len = samples.len().min(n);
        for i in 0..copy_len {
            self.fft_buf[i] = Complex::new(samples[i] * self.window[i], 0.0);
        }
        for i in copy_len..n {
            self.fft_buf[i] = Complex::new(0.0, 0.0);
        }
        self.fft.process_with_scratch(&mut self.fft_buf, &mut self.scratch);

        // Window coherent gain correction (~0.5 for Hann) so full-scale sine reads near 0 dBFS.
        let inv_scale = 2.0 / (n as f32 * 0.5);
        for (bin, mag_out) in self.mag_db.iter_mut().enumerate() {
            let c = self.fft_buf[bin];
            let amp = ((c.re * c.re + c.im * c.im).sqrt() * inv_scale).max(1e-6);
            *mag_out = 20.0 * amp.log10();
        }

        let mut found = 0usize;
        for bin in self.min_bin..=self.max_bin {
            let center = self.mag_db[bin];
            let is_local_max = center >= self.mag_db[bin - 1] && center > self.mag_db[bin + 1];
            if !is_local_max || center < self.config.min_level_dbfs {
                self.persistence[bin] = 0;
                continue;
            }

            // Compute local spectral floor from bins +/- 3..10 away (excluding main lobe).
            let mut floor_sum = 0.0f32;
            let mut floor_cnt = 0u32;
            let lo = bin.saturating_sub(10);
            let hi = (bin + 10).min(self.mag_db.len() - 1);
            for k in lo..=hi {
                if k.abs_diff(bin) >= 3 {
                    floor_sum += self.mag_db[k];
                    floor_cnt += 1;
                }
            }
            let floor_db = if floor_cnt > 0 {
                floor_sum / floor_cnt as f32
            } else {
                -120.0
            };
            let prominence = center - floor_db;
            if prominence >= self.config.prominence_db {
                // Allow +/-1 bin drift tolerance across frames by checking neighbor persistence.
                let prev_p = self.persistence[bin - 1]
                    .max(self.persistence[bin])
                    .max(self.persistence[bin + 1]);
                let p = prev_p.saturating_add(1);
                self.persistence[bin] = p;
                if p >= self.config.persistence_frames && found < out.len() {
                    // Parabolic sub-bin interpolation.
                    let y0 = self.mag_db[bin - 1];
                    let y1 = center;
                    let y2 = self.mag_db[bin + 1];
                    let denom = y0 - 2.0 * y1 + y2;
                    let delta = if denom.abs() > 1e-6 {
                        (0.5 * (y0 - y2) / denom).clamp(-0.5, 0.5)
                    } else {
                        0.0
                    };
                    let freq_hz = (bin as f32 + delta) * self.bin_hz;
                    out[found] = FeedbackNotchCandidate {
                        freq_hz,
                        level_dbfs: center,
                        prominence_db: prominence,
                        q: self.config.default_q,
                        suggested_cut_db: self.config.default_cut_db,
                        persistence_frames: p,
                    };
                    found += 1;
                }
            } else {
                self.persistence[bin] = 0;
            }
        }
        found
    }

    /// Convenience non-RT helper returning detected feedback candidates in a `Vec`.
    pub fn analyze_block(&mut self, samples: &[f32]) -> Vec<FeedbackNotchCandidate> {
        let mut buf = [FeedbackNotchCandidate {
            freq_hz: 0.0,
            level_dbfs: -120.0,
            prominence_db: 0.0,
            q: self.config.default_q,
            suggested_cut_db: self.config.default_cut_db,
            persistence_frames: 0,
        }; MAX_FEEDBACK_NOTCHES];
        let count = self.analyze_block_into(samples, &mut buf);
        buf[..count].to_vec()
    }
}

#[derive(Debug, Clone, Copy)]
struct NotchSlot {
    active: bool,
    freq_hz: f32,
    q: f32,
    cut_db: f32,
    biquad: [Biquad; 2],
}

impl Default for NotchSlot {
    fn default() -> Self {
        Self {
            active: false,
            freq_hz: 0.0,
            q: 18.0,
            cut_db: 0.0,
            biquad: [Biquad::IDENTITY; 2],
        }
    }
}

/// Zero-allocation automatic feedback-notch filter bank (`MAX_FEEDBACK_NOTCHES` slots).
#[derive(Debug, Clone)]
pub struct FeedbackNotchBank {
    sample_rate: f64,
    slots: [NotchSlot; MAX_FEEDBACK_NOTCHES],
    bypass: bool,
}

impl FeedbackNotchBank {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate: (sample_rate as f64).max(8_000.0),
            slots: [NotchSlot::default(); MAX_FEEDBACK_NOTCHES],
            bypass: false,
        }
    }

    pub fn set_bypass(&mut self, bypass: bool) {
        self.bypass = bypass;
    }

    pub fn active_count(&self) -> usize {
        self.slots.iter().filter(|s| s.active).count()
    }

    pub fn clear(&mut self) {
        for slot in &mut self.slots {
            *slot = NotchSlot::default();
        }
    }

    /// Engage or deepen a narrow notch filter for `candidate` (merges within +/-3% frequency).
    pub fn apply_candidate(&mut self, candidate: FeedbackNotchCandidate) -> Option<usize> {
        let f = (candidate.freq_hz as f64).clamp(20.0, self.sample_rate * 0.49);
        let q = (candidate.q as f64).clamp(2.0, 40.0);
        let cut_db = (candidate.suggested_cut_db as f64).clamp(-30.0, -1.0);

        // Merge with nearby existing notch if within 3%.
        for (idx, slot) in self.slots.iter_mut().enumerate() {
            if slot.active && ((slot.freq_hz - candidate.freq_hz).abs() / slot.freq_hz.max(1.0)) < 0.03 {
                let merged_cut = (slot.cut_db as f64).min(cut_db);
                let bq = Biquad::peaking(self.sample_rate, f, q, merged_cut);
                slot.freq_hz = candidate.freq_hz;
                slot.q = q as f32;
                slot.cut_db = merged_cut as f32;
                slot.biquad[0].set(bq);
                slot.biquad[1].set(bq);
                return Some(idx);
            }
        }

        // Allocate next inactive slot.
        for (idx, slot) in self.slots.iter_mut().enumerate() {
            if !slot.active {
                let bq = Biquad::peaking(self.sample_rate, f, q, cut_db);
                slot.active = true;
                slot.freq_hz = candidate.freq_hz;
                slot.q = q as f32;
                slot.cut_db = cut_db as f32;
                slot.biquad = [bq, bq];
                return Some(idx);
            }
        }
        None
    }

    pub fn process_mono(&mut self, samples: &mut [f32]) {
        if self.bypass {
            return;
        }
        for s in samples.iter_mut() {
            let mut x = *s as f64;
            for slot in &mut self.slots {
                if slot.active {
                    x = slot.biquad[0].process(x);
                }
            }
            *s = x as f32;
        }
    }

    pub fn process_stereo(&mut self, left: &mut [f32], right: &mut [f32]) {
        if self.bypass {
            return;
        }
        let len = left.len().min(right.len());
        for i in 0..len {
            let mut l = left[i] as f64;
            let mut r = right[i] as f64;
            for slot in &mut self.slots {
                if slot.active {
                    l = slot.biquad[0].process(l);
                    r = slot.biquad[1].process(r);
                }
            }
            left[i] = l as f32;
            right[i] = r as f32;
        }
    }
}

fn hann_window(n: usize) -> Vec<f32> {
    if n <= 1 {
        return vec![1.0; n];
    }
    let denom = (n - 1) as f32;
    (0..n)
        .map(|i| 0.5 * (1.0 - (2.0 * PI * i as f32 / denom).cos()))
        .collect()
}

fn compute_iso_bin_ranges(sr: f32, fft_size: usize) -> [(usize, usize); RTA_BAND_COUNT] {
    let mut ranges = [(0usize, 0usize); RTA_BAND_COUNT];
    let half_band = 2.0f32.powf(1.0 / 6.0);
    let bin_hz = sr / fft_size as f32;
    let max_bin = fft_size / 2;

    for (i, &fc) in ISO_THIRD_OCTAVE_HZ.iter().enumerate() {
        let f_lo = fc / half_band;
        let f_hi = fc * half_band;
        let mut lo = (f_lo / bin_hz).floor() as usize;
        let mut hi = (f_hi / bin_hz).ceil() as usize;
        lo = lo.clamp(1, max_bin);
        hi = hi.clamp(lo, max_bin + 1);
        if lo == hi && lo < max_bin {
            hi = lo + 1;
        }
        ranges[i] = (lo, hi);
    }
    ranges
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dual_spectrum_rta_suggests_cut_for_room_resonance() {
        let mut ref_db = [-20.0f32; RTA_BAND_COUNT];
        let mut meas_db = [-20.0f32; RTA_BAND_COUNT];
        // Room resonance of +9 dB at 250 Hz (index 11) and -6 dB dip at 2 kHz (index 20).
        meas_db[11] += 9.0;
        meas_db[20] -= 6.0;
        // Keep sub-20 Hz quiet/unused.
        ref_db[0] = -110.0;
        meas_db[0] = -110.0;

        let snap = compute_dual_spectrum_delta(&ref_db, &meas_db, TargetCurve::Flat);
        let suggestions = suggest_room_eq(&snap, RoomEqConfig::default());
        assert!(!suggestions.is_empty());

        let bass_cut = suggestions
            .iter()
            .find(|s| (s.freq_hz - 250.0).abs() < 60.0)
            .expect("expected 250 Hz cut suggestion");
        assert!(bass_cut.gain_db < -4.0, "got {}", bass_cut.gain_db);

        let mut bank = RoomEqBank::new(48_000.0);
        bank.load_suggestions(&suggestions);
        assert_eq!(bank.active_bands(), suggestions.len());

        // Verify RoomEqBank attenuates 250 Hz tone cleanly.
        let sr = 48_000.0f32;
        let mut l: Vec<f32> = (0..4800)
            .map(|i| 0.5 * (2.0 * PI * 250.0 * i as f32 / sr).sin())
            .collect();
        let mut r = l.clone();
        bank.process_stereo(&mut l, &mut r);
        let out_rms: f32 = (l[2400..].iter().map(|x| x * x).sum::<f32>() / 2400.0).sqrt();
        let in_rms = 0.5 * std::f32::consts::FRAC_1_SQRT_2;
        assert!(out_rms < in_rms * 0.75, "out_rms {out_rms} vs in_rms {in_rms}");
    }

    #[test]
    fn dual_spectrum_rta_analyzes_raw_time_domain_audio() {
        let sr = 48_000.0f32;
        let n = 4096;
        let mut rta = DualSpectrumRta::new(sr, n, 0.5);
        // Reference: equal 250 Hz + 1 kHz + 4 kHz. Measurement: +10 dB resonance at 1 kHz.
        let ref_sig: Vec<f32> = (0..n)
            .map(|i| {
                let t = i as f32 / sr;
                0.2 * (2.0 * PI * 250.0 * t).sin()
                    + 0.2 * (2.0 * PI * 1000.0 * t).sin()
                    + 0.2 * (2.0 * PI * 4000.0 * t).sin()
            })
            .collect();
        let meas_sig: Vec<f32> = (0..n)
            .map(|i| {
                let t = i as f32 / sr;
                0.2 * (2.0 * PI * 250.0 * t).sin()
                    + 0.65 * (2.0 * PI * 1000.0 * t).sin()
                    + 0.2 * (2.0 * PI * 4000.0 * t).sin()
            })
            .collect();
        let snap = rta.analyze_frames(&ref_sig, &meas_sig);
        assert!(snap.delta_db[17] > 4.0, "1 kHz band delta {}", snap.delta_db[17]);
    }

    #[test]
    fn feedback_notch_detector_catches_howl_and_bank_attenuates_it() {
        let sr = 48_000.0f32;
        let n = 4096;
        let mut det = FeedbackNotchDetector::new(FeedbackNotchConfig {
            sample_rate: sr,
            fft_size: n,
            persistence_frames: 2,
            ..Default::default()
        });

        // Broadband low-level background + strong 2350 Hz ringing tone.
        let mut state = 0x9E37_79B9u32;
        let mut howl = Vec::with_capacity(n);
        for i in 0..n {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            let noise = ((state as f32 / u32::MAX as f32) * 2.0 - 1.0) * 0.02;
            let tone = 0.55 * (2.0 * PI * 2350.0 * i as f32 / sr).sin();
            howl.push(noise + tone);
        }

        // First frame arms persistence; second frame triggers candidate.
        assert!(det.analyze_block(&howl).is_empty());
        let cands = det.analyze_block(&howl);
        assert!(!cands.is_empty(), "expected 2350 Hz feedback candidate");
        let cand = cands[0];
        assert!((cand.freq_hz - 2350.0).abs() < 20.0, "freq {}", cand.freq_hz);
        assert!(cand.prominence_db > 12.0);

        let mut bank = FeedbackNotchBank::new(sr);
        assert_eq!(bank.apply_candidate(cand), Some(0));
        assert_eq!(bank.active_count(), 1);

        let mut filtered = howl.clone();
        bank.process_mono(&mut filtered);
        let in_rms: f32 = (howl[2048..].iter().map(|x| x * x).sum::<f32>() / 2048.0).sqrt();
        let out_rms: f32 = (filtered[2048..].iter().map(|x| x * x).sum::<f32>() / 2048.0).sqrt();
        assert!(out_rms < in_rms * 0.4, "notch failed to suppress howl: {out_rms} vs {in_rms}");
    }
}
