//! Two-track mastering chain: HPF, 4-band parametric/shelving EQ (`clean_dsp::Biquad`),
//! soft-knee stereo-linked compressor with GR readout, 4x oversampled `truepeak::TruePeak`
//! look-ahead ceiling limiter, and K-weighted LUFS metering.
//!
//! Boundary rule: zero `egui`, `eframe`, `cpal`, `windows-sys`, `ort`, or `cfg(windows)`.
//! Real-time rule: zero heap allocations inside `process_stereo_block` / `process_interleaved_stereo`.

use crate::clean_dsp::Biquad;
use crate::truepeak::{DELAY as TRUEPEAK_DELAY, TruePeak};

const LIMITER_MAX_LOOKAHEAD: usize = 512;

/// Filter topology for a single mastering EQ band.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum MasteringBandKind {
    LowShelf,
    #[default]
    Peaking,
    HighShelf,
}

/// Configuration for one band of the 4-band mastering EQ.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MasteringEqBand {
    pub enabled: bool,
    pub kind: MasteringBandKind,
    pub freq_hz: f32,
    pub q: f32,
    pub gain_db: f32,
}

impl Default for MasteringEqBand {
    fn default() -> Self {
        Self {
            enabled: true,
            kind: MasteringBandKind::Peaking,
            freq_hz: 1_000.0,
            q: 0.707,
            gain_db: 0.0,
        }
    }
}

/// Full parameter set for [`TwoTrackMasteringChain`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MasteringSettings {
    pub bypass: bool,
    pub hpf_enabled: bool,
    pub hpf_hz: f32,
    pub eq_bands: [MasteringEqBand; 4],
    pub comp_enabled: bool,
    pub comp_threshold_db: f32,
    pub comp_ratio: f32,
    pub comp_knee_db: f32,
    pub comp_attack_ms: f32,
    pub comp_release_ms: f32,
    pub comp_makeup_db: f32,
    pub limiter_enabled: bool,
    pub limiter_ceiling_dbtp: f32,
    pub limiter_lookahead_ms: f32,
    pub limiter_release_ms: f32,
}

impl Default for MasteringSettings {
    fn default() -> Self {
        Self {
            bypass: false,
            hpf_enabled: false,
            hpf_hz: 30.0,
            eq_bands: [
                MasteringEqBand {
                    enabled: true,
                    kind: MasteringBandKind::LowShelf,
                    freq_hz: 80.0,
                    q: 0.707,
                    gain_db: 0.0,
                },
                MasteringEqBand {
                    enabled: true,
                    kind: MasteringBandKind::Peaking,
                    freq_hz: 350.0,
                    q: 0.9,
                    gain_db: 0.0,
                },
                MasteringEqBand {
                    enabled: true,
                    kind: MasteringBandKind::Peaking,
                    freq_hz: 2_500.0,
                    q: 0.9,
                    gain_db: 0.0,
                },
                MasteringEqBand {
                    enabled: true,
                    kind: MasteringBandKind::HighShelf,
                    freq_hz: 10_000.0,
                    q: 0.707,
                    gain_db: 0.0,
                },
            ],
            comp_enabled: true,
            comp_threshold_db: -14.0,
            comp_ratio: 2.0,
            comp_knee_db: 4.0,
            comp_attack_ms: 10.0,
            comp_release_ms: 120.0,
            comp_makeup_db: 0.0,
            limiter_enabled: true,
            limiter_ceiling_dbtp: -1.0,
            limiter_lookahead_ms: 1.5,
            limiter_release_ms: 150.0,
        }
    }
}

/// Real-time telemetry emitted by [`TwoTrackMasteringChain`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MasteringTelemetry {
    /// Instantaneous compressor gain reduction in dB (`<= 0.0`).
    pub comp_gr_db: f32,
    /// Instantaneous limiter gain reduction in dB (`<= 0.0`).
    pub limiter_gr_db: f32,
    /// Maximum observed output true peak in dBTP (`-120.0` when silent).
    pub true_peak_dbtp: f32,
    /// K-weighted momentary loudness (400 ms window) in LUFS.
    pub lufs_momentary: f32,
    /// K-weighted short-term loudness (3 s window) in LUFS.
    pub lufs_short_term: f32,
    /// K-weighted integrated loudness in LUFS.
    pub lufs_integrated: f32,
}

impl Default for MasteringTelemetry {
    fn default() -> Self {
        Self {
            comp_gr_db: 0.0,
            limiter_gr_db: 0.0,
            true_peak_dbtp: -120.0,
            lufs_momentary: -70.0,
            lufs_short_term: -70.0,
            lufs_integrated: -70.0,
        }
    }
}

/// Pure-Rust, zero-allocation two-track mastering processor combining HPF, 4-band EQ,
/// soft-knee stereo compressor, 4x TruePeak look-ahead ceiling limiter, and BS.1770 LUFS meter.
pub struct TwoTrackMasteringChain {
    sample_rate: f32,
    settings: MasteringSettings,

    // HPF + 4-band EQ (left/right).
    hpf: [Biquad; 2],
    eq: [[Biquad; 4]; 2],

    // Soft-knee compressor state.
    comp_env_db: f32,
    comp_atk: f32,
    comp_rel: f32,
    comp_makeup_lin: f32,
    comp_gr_db: f32,

    // 4x TruePeak look-ahead ceiling limiter state.
    tp_detector: TruePeak,
    tp_out_meter: TruePeak,
    lim_delay: Box<[[f32; 2]; LIMITER_MAX_LOOKAHEAD]>,
    lim_need: Box<[f32; LIMITER_MAX_LOOKAHEAD]>,
    lim_smooth: Box<[f32; LIMITER_MAX_LOOKAHEAD]>,
    lim_delay_len: usize,
    lim_smooth_len: usize,
    lim_idx: usize,
    lim_smooth_idx: usize,
    lim_rel: f32,
    lim_r: f32,
    lim_g: f32,
    lim_ceiling_lin: f32,
    lim_gr_db: f32,
    max_true_peak_lin: f32,

    // K-weighted ITU-R BS.1770-4 gated LUFS metering state.
    lufs_meter: Bs1770GatedLufsMeter,
}

impl TwoTrackMasteringChain {
    pub fn new(sample_rate: f32, settings: MasteringSettings) -> Self {
        let mut chain = Self {
            sample_rate: sample_rate.max(8_000.0),
            settings,
            hpf: [Biquad::IDENTITY; 2],
            eq: [[Biquad::IDENTITY; 4]; 2],
            comp_env_db: -96.0,
            comp_atk: 0.0,
            comp_rel: 0.0,
            comp_makeup_lin: 1.0,
            comp_gr_db: 0.0,
            tp_detector: TruePeak::default(),
            tp_out_meter: TruePeak::default(),
            lim_delay: Box::new([[0.0; 2]; LIMITER_MAX_LOOKAHEAD]),
            lim_need: Box::new([1.0; LIMITER_MAX_LOOKAHEAD]),
            lim_smooth: Box::new([1.0; LIMITER_MAX_LOOKAHEAD]),
            lim_delay_len: TRUEPEAK_DELAY + 8,
            lim_smooth_len: 8,
            lim_idx: 0,
            lim_smooth_idx: 0,
            lim_rel: 0.0,
            lim_r: 1.0,
            lim_g: 1.0,
            lim_ceiling_lin: 1.0,
            lim_gr_db: 0.0,
            max_true_peak_lin: 0.0,
            lufs_meter: Bs1770GatedLufsMeter::new(sample_rate),
        };
        chain.recompute_all();
        chain
    }

    pub fn sample_rate(&self) -> f32 {
        self.sample_rate
    }

    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate.max(8_000.0);
        self.recompute_all();
    }

    pub fn update_settings(&mut self, settings: MasteringSettings) {
        self.settings = settings;
        self.recompute_filters_and_dynamics();
    }

    pub fn settings(&self) -> &MasteringSettings {
        &self.settings
    }

    pub fn latency_samples(&self) -> usize {
        if self.settings.bypass || !self.settings.limiter_enabled {
            0
        } else {
            self.lim_delay_len.saturating_sub(1)
        }
    }

    pub fn reset(&mut self) {
        for ch in 0..2 {
            self.hpf[ch].reset();
            for band in &mut self.eq[ch] {
                band.reset();
            }
        }
        self.comp_env_db = -96.0;
        self.comp_gr_db = 0.0;
        self.tp_detector = TruePeak::default();
        self.tp_out_meter = TruePeak::default();
        self.lim_delay.fill([0.0; 2]);
        self.lim_need.fill(1.0);
        self.lim_smooth.fill(1.0);
        self.lim_idx = 0;
        self.lim_smooth_idx = 0;
        self.lim_r = 1.0;
        self.lim_g = 1.0;
        self.lim_gr_db = 0.0;
        self.max_true_peak_lin = 0.0;
        self.lufs_meter.reset();
    }

    pub fn reset_true_peak_hold(&mut self) {
        self.max_true_peak_lin = 0.0;
    }

    pub fn telemetry(&self) -> MasteringTelemetry {
        let tp_db = if self.max_true_peak_lin <= 1e-6 {
            -120.0
        } else {
            20.0 * self.max_true_peak_lin.log10()
        };
        let lufs = self.lufs_meter.reading();
        MasteringTelemetry {
            comp_gr_db: self.comp_gr_db,
            limiter_gr_db: self.lim_gr_db,
            true_peak_dbtp: tp_db,
            lufs_momentary: lufs.momentary,
            lufs_short_term: lufs.short_term,
            lufs_integrated: lufs.integrated,
        }
    }

    fn recompute_all(&mut self) {
        self.lufs_meter.set_sample_rate(self.sample_rate);
        self.recompute_filters_and_dynamics();
    }

    fn recompute_filters_and_dynamics(&mut self) {
        let sr = self.sample_rate as f64;
        let hpf_c = if self.settings.hpf_enabled && self.settings.hpf_hz > 0.0 {
            Biquad::high_pass(sr, self.settings.hpf_hz as f64, 0.7071)
        } else {
            Biquad::IDENTITY
        };
        for ch in 0..2 {
            self.hpf[ch].set(hpf_c);
        }

        for (b_idx, band) in self.settings.eq_bands.iter().enumerate() {
            let c = if !band.enabled || band.gain_db.abs() < 1e-4 {
                Biquad::IDENTITY
            } else {
                let f = (band.freq_hz as f64).clamp(10.0, sr * 0.49);
                let q = (band.q as f64).clamp(0.1, 18.0);
                let g = (band.gain_db as f64).clamp(-24.0, 24.0);
                match band.kind {
                    MasteringBandKind::LowShelf => Biquad::low_shelf(sr, f, q.min(1.0), g),
                    MasteringBandKind::Peaking => Biquad::peaking(sr, f, q, g),
                    MasteringBandKind::HighShelf => Biquad::high_shelf(sr, f, q.min(1.0), g),
                }
            };
            for ch in 0..2 {
                self.eq[ch][b_idx].set(c);
            }
        }

        self.comp_atk = (-1.0 / (self.settings.comp_attack_ms.max(0.05) * 1e-3 * self.sample_rate)).exp();
        self.comp_rel = (-1.0 / (self.settings.comp_release_ms.max(1.0) * 1e-3 * self.sample_rate)).exp();
        self.comp_makeup_lin = 10.0f32.powf(self.settings.comp_makeup_db.clamp(-24.0, 24.0) / 20.0);

        let min_delay = TRUEPEAK_DELAY + 6;
        let requested = (self.settings.limiter_lookahead_ms.max(0.2) * 1e-3 * self.sample_rate).round() as usize;
        self.lim_delay_len = requested.clamp(min_delay, LIMITER_MAX_LOOKAHEAD);
        // Smooth window finishes before TruePeak-delayed sample leaves the delay line.
        self.lim_smooth_len = (self.lim_delay_len - TRUEPEAK_DELAY).max(1);
        self.lim_rel = (-1.0 / (self.settings.limiter_release_ms.max(1.0) * 1e-3 * self.sample_rate)).exp();
        self.lim_ceiling_lin = 10.0f32.powf(self.settings.limiter_ceiling_dbtp.clamp(-24.0, 0.0) / 20.0);
    }

    #[inline]
    fn comp_gain_reduction_db(&self, in_db: f32) -> f32 {
        let ratio = self.settings.comp_ratio.max(1.0);
        if ratio <= 1.0001 {
            return 0.0;
        }
        let thresh = self.settings.comp_threshold_db;
        let knee = self.settings.comp_knee_db.max(0.0);
        let half_knee = knee * 0.5;
        let slope = 1.0 - 1.0 / ratio;
        if knee > 0.0 && in_db > thresh - half_knee && in_db < thresh + half_knee {
            let x = in_db - thresh + half_knee;
            -(slope * x * x) / (2.0 * knee)
        } else if in_db >= thresh + half_knee {
            -slope * (in_db - thresh)
        } else {
            0.0
        }
    }

    /// Process planar stereo buffers in-place with ZERO heap allocations.
    pub fn process_stereo_block(&mut self, left: &mut [f32], right: &mut [f32]) {
        let len = left.len().min(right.len());
        if len == 0 {
            return;
        }
        for i in 0..len {
            let (l, r) = self.process_sample(left[i], right[i]);
            left[i] = l;
            right[i] = r;
        }
    }

    /// Process an interleaved stereo buffer `[L0, R0, L1, R1, ...]` in-place with ZERO allocations.
    pub fn process_interleaved_stereo(&mut self, interleaved: &mut [f32]) {
        for frame in interleaved.chunks_exact_mut(2) {
            let (l, r) = self.process_sample(frame[0], frame[1]);
            frame[0] = l;
            frame[1] = r;
        }
    }

    #[inline]
    fn process_sample(&mut self, in_l: f32, in_r: f32) -> (f32, f32) {
        if self.settings.bypass {
            self.comp_gr_db = 0.0;
            self.lim_gr_db = 0.0;
            self.update_meters(in_l, in_r);
            return (in_l, in_r);
        }

        // 1. HPF + 4-band EQ.
        let mut l = in_l as f64;
        let mut r = in_r as f64;
        if self.settings.hpf_enabled {
            l = self.hpf[0].process(l);
            r = self.hpf[1].process(r);
        }
        for b in 0..4 {
            if self.settings.eq_bands[b].enabled && self.settings.eq_bands[b].gain_db.abs() >= 1e-4
            {
                l = self.eq[0][b].process(l);
                r = self.eq[1][b].process(r);
            }
        }
        let mut lf = l as f32;
        let mut rf = r as f32;

        // 2. Soft-knee stereo-linked compressor.
        if self.settings.comp_enabled {
            let det = lf.abs().max(rf.abs()).max(1e-12);
            let det_db = 20.0 * det.log10();
            let c = if det_db > self.comp_env_db {
                self.comp_atk
            } else {
                self.comp_rel
            };
            self.comp_env_db = c * self.comp_env_db + (1.0 - c) * det_db;
            let gr_db = self.comp_gain_reduction_db(self.comp_env_db);
            self.comp_gr_db = gr_db;
            let g = 10.0f32.powf(gr_db / 20.0) * self.comp_makeup_lin;
            lf *= g;
            rf *= g;
        } else {
            self.comp_gr_db = 0.0;
        }

        // 3. 4x oversampled TruePeak look-ahead ceiling limiter.
        let (out_l, out_r) = if self.settings.limiter_enabled {
            self.process_limiter_sample(lf, rf)
        } else {
            self.lim_gr_db = 0.0;
            (lf, rf)
        };

        self.update_meters(out_l, out_r);
        (out_l, out_r)
    }

    #[inline]
    fn process_limiter_sample(&mut self, l: f32, r: f32) -> (f32, f32) {
        let n = self.lim_delay_len;
        let i = self.lim_idx;
        let tp = self.tp_detector.tick([l, r]);
        let need = if tp > self.lim_ceiling_lin {
            self.lim_ceiling_lin / tp
        } else {
            1.0
        };
        self.lim_need[i] = need;

        let mut held = need;
        for j in 0..n {
            held = held.min(self.lim_need[j]);
        }

        // Instant downward attack, exponential dB release.
        self.lim_r = if held < self.lim_r {
            held
        } else if self.lim_r >= 1.0 {
            1.0
        } else {
            let rd = self.lim_r.max(1e-12).ln();
            (self.lim_rel * rd + (1.0 - self.lim_rel) * held.max(1e-12).ln())
                .exp()
                .min(held)
        };

        let sn = self.lim_smooth_len;
        let si = self.lim_smooth_idx;
        self.lim_smooth[si] = self.lim_r;
        let mut sum = 0.0f32;
        for j in 0..sn {
            sum += self.lim_smooth[j];
        }
        self.lim_g = sum / sn as f32;
        self.lim_smooth_idx = (si + 1) % sn;

        let out_i = (i + 1) % n;
        let delayed = self.lim_delay[out_i];
        self.lim_delay[i] = [l, r];
        self.lim_idx = out_i;

        let ol = (delayed[0] * self.lim_g).clamp(-self.lim_ceiling_lin, self.lim_ceiling_lin);
        let or = (delayed[1] * self.lim_g).clamp(-self.lim_ceiling_lin, self.lim_ceiling_lin);
        self.lim_gr_db = 20.0 * self.lim_g.max(1e-12).log10();
        (ol, or)
    }

    #[inline]
    fn update_meters(&mut self, l: f32, r: f32) {
        let out_tp = self.tp_out_meter.tick([l, r]);
        if out_tp > self.max_true_peak_lin {
            self.max_true_peak_lin = out_tp;
        }
        self.lufs_meter.process_sample(l, r);
    }
}

const BS1770_HIST_MIN_LUFS: f64 = -70.0;
const BS1770_HIST_MAX_LUFS: f64 = 5.0;
const BS1770_HIST_BINS: usize = 750; // 0.1 LU resolution across [-70.0 .. +5.0)

/// ITU-R BS.1770-4 loudness reading emitted by [`Bs1770GatedLufsMeter`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bs1770LufsReading {
    pub momentary: f32,
    pub short_term: f32,
    /// Integrated loudness (uses BS.1770-4 dual-stage gating once >= 400 ms has elapsed,
    /// with provisional short-window mean before the first 400 ms block completes).
    pub integrated: f32,
    /// Strict BS.1770-4 gated integrated loudness (`-70.0` until >= 1 full 400 ms block).
    pub integrated_strict: f32,
    /// Number of 400 ms gating blocks above the -70.0 LUFS absolute gate.
    pub gated_blocks: u64,
}

impl Default for Bs1770LufsReading {
    fn default() -> Self {
        Self {
            momentary: -70.0,
            short_term: -70.0,
            integrated: -70.0,
            integrated_strict: -70.0,
            gated_blocks: 0,
        }
    }
}

struct GatedHistogram {
    counts: [u64; BS1770_HIST_BINS],
    energy_sum: [f64; BS1770_HIST_BINS],
    overflow_count: u64,
    overflow_energy: f64,
}

impl GatedHistogram {
    fn new() -> Self {
        Self {
            counts: [0; BS1770_HIST_BINS],
            energy_sum: [0.0; BS1770_HIST_BINS],
            overflow_count: 0,
            overflow_energy: 0.0,
        }
    }

    fn clear(&mut self) {
        self.counts.fill(0);
        self.energy_sum.fill(0.0);
        self.overflow_count = 0;
        self.overflow_energy = 0.0;
    }
}

/// Zero-RT-allocation ITU-R BS.1770-4 K-weighted & dual-stage gated LUFS meter
/// (400 ms overlapping blocks / 100 ms hop, -70 LUFS absolute gate, -10 LU relative gate).
pub struct Bs1770GatedLufsMeter {
    sample_rate: f32,
    k_shelf: [Biquad; 2],
    k_hpf: [Biquad; 2],
    mom_alpha: f64,
    short_alpha: f64,
    mom_energy: f64,
    short_energy: f64,
    hop_samples: usize,
    sub_accum: f64,
    sub_count: usize,
    sub_blocks: [f64; 4],
    sub_idx: usize,
    sub_filled: usize,
    abs_gated_blocks: u64,
    abs_energy_sum: f64,
    provisional_accum: f64,
    provisional_samples: u64,
    hist: Box<GatedHistogram>,
}

impl Bs1770GatedLufsMeter {
    pub fn new(sample_rate: f32) -> Self {
        let mut m = Self {
            sample_rate: sample_rate.max(8_000.0),
            k_shelf: [Biquad::IDENTITY; 2],
            k_hpf: [Biquad::IDENTITY; 2],
            mom_alpha: 0.99,
            short_alpha: 0.999,
            mom_energy: 0.0,
            short_energy: 0.0,
            hop_samples: 4_800,
            sub_accum: 0.0,
            sub_count: 0,
            sub_blocks: [0.0; 4],
            sub_idx: 0,
            sub_filled: 0,
            abs_gated_blocks: 0,
            abs_energy_sum: 0.0,
            provisional_accum: 0.0,
            provisional_samples: 0,
            hist: Box::new(GatedHistogram::new()),
        };
        m.recompute();
        m
    }

    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate.max(8_000.0);
        self.recompute();
    }

    fn recompute(&mut self) {
        let sr = self.sample_rate as f64;
        let shelf = Biquad::high_shelf(sr, 1681.974, 0.7071, 3.9998);
        let rlb = Biquad::high_pass(sr, 38.135, 0.5003);
        for ch in 0..2 {
            self.k_shelf[ch].set(shelf);
            self.k_hpf[ch].set(rlb);
        }
        self.mom_alpha = (-1.0 / (0.400 * sr)).exp();
        self.short_alpha = (-1.0 / (3.000 * sr)).exp();
        self.hop_samples = (0.100 * sr).round().max(1.0) as usize;
    }

    pub fn reset(&mut self) {
        for ch in 0..2 {
            self.k_shelf[ch].reset();
            self.k_hpf[ch].reset();
        }
        self.mom_energy = 0.0;
        self.short_energy = 0.0;
        self.sub_accum = 0.0;
        self.sub_count = 0;
        self.sub_blocks = [0.0; 4];
        self.sub_idx = 0;
        self.sub_filled = 0;
        self.abs_gated_blocks = 0;
        self.abs_energy_sum = 0.0;
        self.provisional_accum = 0.0;
        self.provisional_samples = 0;
        self.hist.clear();
    }

    #[inline]
    pub fn process_sample(&mut self, l: f32, r: f32) {
        let kl = self.k_hpf[0].process(self.k_shelf[0].process(l as f64));
        let kr = self.k_hpf[1].process(self.k_shelf[1].process(r as f64));
        let energy = kl * kl + kr * kr;

        self.mom_energy = self.mom_alpha * self.mom_energy + (1.0 - self.mom_alpha) * energy;
        self.short_energy =
            self.short_alpha * self.short_energy + (1.0 - self.short_alpha) * energy;
        self.provisional_accum += energy;
        self.provisional_samples = self.provisional_samples.saturating_add(1);

        self.sub_accum += energy;
        self.sub_count += 1;
        if self.sub_count >= self.hop_samples {
            let sub_mean = self.sub_accum / self.sub_count as f64;
            self.sub_accum = 0.0;
            self.sub_count = 0;
            self.push_sub_block(sub_mean);
        }
    }

    pub fn process_stereo_block(&mut self, left: &[f32], right: &[f32]) {
        let len = left.len().min(right.len());
        for i in 0..len {
            self.process_sample(left[i], right[i]);
        }
    }

    fn push_sub_block(&mut self, sub_mean: f64) {
        self.sub_blocks[self.sub_idx] = sub_mean;
        self.sub_idx = (self.sub_idx + 1) % 4;
        if self.sub_filled < 4 {
            self.sub_filled += 1;
        }
        if self.sub_filled < 4 {
            return;
        }

        let block_energy =
            0.25 * (self.sub_blocks[0] + self.sub_blocks[1] + self.sub_blocks[2] + self.sub_blocks[3]);
        let block_lufs = energy_to_lufs_f64(block_energy);
        if block_lufs < BS1770_HIST_MIN_LUFS {
            return;
        }

        self.abs_gated_blocks = self.abs_gated_blocks.saturating_add(1);
        self.abs_energy_sum += block_energy;
        if block_lufs < BS1770_HIST_MAX_LUFS {
            let bin = (((block_lufs - BS1770_HIST_MIN_LUFS) * 10.0).floor() as usize)
                .min(BS1770_HIST_BINS - 1);
            self.hist.counts[bin] = self.hist.counts[bin].saturating_add(1);
            self.hist.energy_sum[bin] += block_energy;
        } else {
            self.hist.overflow_count = self.hist.overflow_count.saturating_add(1);
            self.hist.overflow_energy += block_energy;
        }
    }

    pub fn lufs_integrated_strict(&self) -> f32 {
        if self.abs_gated_blocks == 0 {
            return -70.0;
        }
        let abs_mean = self.abs_energy_sum / self.abs_gated_blocks as f64;
        let rel_gate = energy_to_lufs_f64(abs_mean) - 10.0;

        let mut rel_count = self.hist.overflow_count;
        let mut rel_energy = self.hist.overflow_energy;
        let start_bin = if rel_gate <= BS1770_HIST_MIN_LUFS {
            0
        } else if rel_gate >= BS1770_HIST_MAX_LUFS {
            BS1770_HIST_BINS
        } else {
            ((rel_gate - BS1770_HIST_MIN_LUFS) * 10.0).floor() as usize
        };
        for b in start_bin..BS1770_HIST_BINS {
            let cnt = self.hist.counts[b];
            if cnt > 0 {
                let center = BS1770_HIST_MIN_LUFS + (b as f64 + 0.5) * 0.1;
                if center >= rel_gate {
                    rel_count = rel_count.saturating_add(cnt);
                    rel_energy += self.hist.energy_sum[b];
                }
            }
        }
        if rel_count == 0 {
            -70.0
        } else {
            energy_to_lufs_f64(rel_energy / rel_count as f64) as f32
        }
    }

    pub fn reading(&self) -> Bs1770LufsReading {
        let strict = self.lufs_integrated_strict();
        let integrated = if self.abs_gated_blocks > 0 {
            strict
        } else if self.provisional_samples == 0 {
            -70.0
        } else {
            energy_to_lufs(self.provisional_accum / self.provisional_samples as f64)
        };
        Bs1770LufsReading {
            momentary: energy_to_lufs(self.mom_energy),
            short_term: energy_to_lufs(self.short_energy),
            integrated,
            integrated_strict: strict,
            gated_blocks: self.abs_gated_blocks,
        }
    }
}

#[inline]
fn energy_to_lufs_f64(energy: f64) -> f64 {
    if energy <= 1e-10 {
        -70.0
    } else {
        -0.691 + 10.0 * energy.log10()
    }
}

#[inline]
fn energy_to_lufs(energy: f64) -> f32 {
    energy_to_lufs_f64(energy) as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::PI;

    #[test]
    fn limiter_enforces_true_peak_ceiling_on_intersample_overs() {
        let sr = 48_000.0f32;
        let mut settings = MasteringSettings::default();
        settings.comp_enabled = false;
        settings.limiter_ceiling_dbtp = -1.0; // ~0.89125 linear
        let ceiling = 10.0f32.powf(-1.0 / 20.0);

        let mut chain = TwoTrackMasteringChain::new(sr, settings);

        // Quarter-Fs sine shifted by pi/4 produces sample peaks at ~0.707*gain while true peak is 1.0*gain.
        // With gain=1.25, sample peaks are ~0.884 (under ceiling!), while true peak is 1.25 (over ceiling!).
        let n = 4096;
        let mut l: Vec<f32> = (0..n)
            .map(|i| 1.25 * (PI * 0.5 * i as f32 + PI / 4.0).sin())
            .collect();
        let mut r = l.clone();

        chain.process_stereo_block(&mut l, &mut r);
        let telem = chain.telemetry();
        assert!(
            telem.limiter_gr_db < -2.0,
            "expected true-peak GR on inter-sample overs, got {} dB",
            telem.limiter_gr_db
        );
        assert!(
            telem.true_peak_dbtp <= -0.85,
            "expected output true peak <= ~ -1.0 dBTP, got {} dBTP",
            telem.true_peak_dbtp
        );

        // Also check steady-state tail sample peaks strictly respect ceiling.
        for &s in &l[512..] {
            assert!(s.abs() <= ceiling + 1e-5, "sample {s} exceeded ceiling {ceiling}");
        }
    }

    #[test]
    fn compressor_and_eq_shape_signal_with_gr_readout_and_lufs() {
        let sr = 48_000.0f32;
        let mut settings = MasteringSettings::default();
        settings.hpf_enabled = true;
        settings.hpf_hz = 120.0;
        settings.eq_bands[2].gain_db = 3.0;
        settings.comp_threshold_db = -18.0;
        settings.comp_ratio = 4.0;
        settings.limiter_enabled = false;

        let mut chain = TwoTrackMasteringChain::new(sr, settings);
        let n = 4800;
        let mut l: Vec<f32> = (0..n)
            .map(|i| 0.6 * (2.0 * PI * 1_000.0 * i as f32 / sr).sin())
            .collect();
        let mut r = l.clone();

        chain.process_stereo_block(&mut l, &mut r);
        let telem = chain.telemetry();
        assert!(telem.comp_gr_db < -3.0, "expected comp GR < -3 dB, got {}", telem.comp_gr_db);
        assert!(telem.lufs_momentary > -25.0 && telem.lufs_momentary < 0.0);
        assert!(telem.lufs_integrated > -25.0 && telem.lufs_integrated < 0.0);
    }

    #[test]
    fn bypass_passes_signal_unchanged_with_zero_latency() {
        let mut settings = MasteringSettings::default();
        settings.bypass = true;
        let mut chain = TwoTrackMasteringChain::new(48_000.0, settings);
        assert_eq!(chain.latency_samples(), 0);

        let orig_l = vec![0.1f32, -0.2, 0.3, -0.4];
        let orig_r = vec![-0.1f32, 0.2, -0.3, 0.4];
        let mut l = orig_l.clone();
        let mut r = orig_r.clone();
        chain.process_stereo_block(&mut l, &mut r);
        assert_eq!(l, orig_l);
        assert_eq!(r, orig_r);
    }

    #[test]
    fn bs1770_4_gated_lufs_ignores_silence_and_quiet_tails() {
        let sr = 48_000.0f32;
        let mut meter = Bs1770GatedLufsMeter::new(sr);

        // 1.0 s of steady 1 kHz stereo tone (~ -10 dBFS -> ~ -7 dB K-weighted LUFS).
        let n_loud = 48_000;
        let loud: Vec<f32> = (0..n_loud)
            .map(|i| 0.316 * (2.0 * PI * 1_000.0 * i as f32 / sr).sin())
            .collect();
        meter.process_stereo_block(&loud, &loud);
        let r1 = meter.reading();
        assert!(r1.gated_blocks >= 6);
        let loud_int = r1.integrated_strict;
        assert!(loud_int > -12.0 && loud_int < -2.0, "loud_int {loud_int}");

        // Append 4.0 s of digital silence and 1.0 s of -25 LU below program (-32 LUFS -> gated out by -10 LU relative gate!).
        let silence = vec![0.0f32; 48_000 * 4];
        meter.process_stereo_block(&silence, &silence);
        let quiet: Vec<f32> = (0..48_000)
            .map(|i| 0.015 * (2.0 * PI * 1_000.0 * i as f32 / sr).sin())
            .collect();
        meter.process_stereo_block(&quiet, &quiet);

        let r2 = meter.reading();
        assert!(
            (r2.integrated_strict - loud_int).abs() < 0.8,
            "BS.1770-4 dual-stage gate should ignore silence and -25 LU quiet tail: {loud_int} -> {}",
            r2.integrated_strict
        );
    }
}
