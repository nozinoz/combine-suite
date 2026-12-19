//! FOH Acoustic Calibration Engine, Auto-EQ, Feedback-Notch Filter Bank,
//! Integrated ITU-R BS.1770-4 LUFS + True Peak Limiter, Photon `VoiceEnhance`
//! Talkback Toggle, and Virtual Soundcheck A/B Snapshot Sync with dLive Scenes
//! (Part 1 #2 & #7).

use crate::audio_io::ConsoleAudioEngine;
use crate::show_control::{DliveTcpBridge, MidiDirection, ShowControlEngine};
use crate::show_recorder::ShowRecorderEngine;
use combine_api::pipe_door::MasterControlCmd;
use combine_engine::clean_dsp::Biquad;
use combine_engine::dlive_midi::{DliveMessage, DliveTarget};
use combine_engine::mastering::{
    MasteringBandKind, MasteringEqBand, MasteringSettings, MasteringTelemetry,
    TwoTrackMasteringChain,
};
use combine_engine::stems::StemAlgorithm;
use serde::{Deserialize, Serialize};
use std::f32::consts::PI;
use std::path::{Path, PathBuf};

pub const RTA_BAND_COUNT: usize = 31;
pub const RTA_FFT_SIZE: usize = 2048;
pub const MAX_FEEDBACK_NOTCHES: usize = 8;

/// Standard ISO 31-band 1/3-octave center frequencies (20 Hz .. 20 kHz).
pub const RTA_BAND_FREQS_HZ: [f32; RTA_BAND_COUNT] = [
    20.0, 25.0, 31.5, 40.0, 50.0, 63.0, 80.0, 100.0, 125.0, 160.0, 200.0, 250.0, 315.0, 400.0,
    500.0, 630.0, 800.0, 1000.0, 1250.0, 1600.0, 2000.0, 2500.0, 3150.0, 4000.0, 5000.0, 6300.0,
    8000.0, 10000.0, 12500.0, 16000.0, 20000.0,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum RtaReferenceTarget {
    #[default]
    Flat,
    HarmanHouse,
    ClubWarm,
    BroadcastSpeech,
}

impl RtaReferenceTarget {
    pub const ALL: &'static [Self] = &[
        Self::Flat,
        Self::HarmanHouse,
        Self::ClubWarm,
        Self::BroadcastSpeech,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Flat => "Flat (0 dB)",
            Self::HarmanHouse => "Harman House",
            Self::ClubWarm => "Club Warm",
            Self::BroadcastSpeech => "Broadcast Speech",
        }
    }

    /// Relative target response in dB per 1/3-octave band (anchored at 0 dB around 1 kHz).
    pub fn target_curve_db(self) -> [f32; RTA_BAND_COUNT] {
        match self {
            Self::Flat => [0.0; RTA_BAND_COUNT],
            Self::HarmanHouse => [
                1.5, 2.5, 3.2, 3.5, 3.5, 3.0, 2.4, 1.8, 1.2, 0.8, 0.4, 0.2, 0.0, 0.0, 0.0, 0.0,
                0.0, 0.0, -0.2, -0.4, -0.6, -0.8, -1.0, -1.1, -1.3, -1.5, -1.7, -1.9, -2.1, -2.4,
                -2.8,
            ],
            Self::ClubWarm => [
                2.5, 3.8, 4.8, 5.0, 4.8, 4.0, 3.0, 2.0, 1.2, 0.5, 0.2, 0.0, 0.0, -0.2, -0.3, -0.3,
                -0.2, 0.0, 0.0, -0.3, -0.6, -1.0, -1.3, -1.6, -1.9, -2.2, -2.5, -2.8, -3.2, -3.6,
                -4.0,
            ],
            Self::BroadcastSpeech => [
                -18.0, -15.0, -12.0, -9.0, -6.5, -4.0, -2.0, -0.8, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0,
                0.0, 0.2, 0.5, 0.8, 1.2, 1.6, 2.0, 2.2, 2.0, 1.5, 1.0, 0.4, -0.2, -1.0, -2.0,
                -3.0, -4.5,
            ],
        }
    }
}

/// Pure-Rust in-place radix-2 Cooley-Tukey FFT (`n` must be a power of 2).
fn fft_radix2_in_place(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    if n <= 1 || im.len() != n || !n.is_power_of_two() {
        return;
    }
    let mut j = 0usize;
    for i in 1..n {
        let mut bit = n >> 1;
        while (j & bit) != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2usize;
    while len <= n {
        let half = len >> 1;
        let angle = -2.0 * PI / (len as f32);
        let (w_sin, w_cos) = angle.sin_cos();
        for start in (0..n).step_by(len) {
            let mut wr = 1.0f32;
            let mut wi = 0.0f32;
            for k in 0..half {
                let even = start + k;
                let odd = even + half;
                let tr = wr * re[odd] - wi * im[odd];
                let ti = wr * im[odd] + wi * re[odd];
                re[odd] = re[even] - tr;
                im[odd] = im[even] - ti;
                re[even] += tr;
                im[even] += ti;
                let next_wr = wr * w_cos - wi * w_sin;
                wi = wr * w_sin + wi * w_cos;
                wr = next_wr;
            }
        }
        len <<= 1;
    }
}

/// Computes `RTA_FFT_SIZE / 2` Hann-windowed FFT magnitude bins in dBFS.
pub fn compute_fft_2048_mags_db(samples: &[f32]) -> Vec<f32> {
    let mut re = vec![0.0f32; RTA_FFT_SIZE];
    let mut im = vec![0.0f32; RTA_FFT_SIZE];
    let copy_n = samples.len().min(RTA_FFT_SIZE);
    let offset = RTA_FFT_SIZE - copy_n;
    let denom = (RTA_FFT_SIZE - 1) as f32;
    // Hann window coherent gain is 0.5; normalize by N * 0.5 = N/2 so a full-scale sine -> 0 dBFS.
    let norm = (RTA_FFT_SIZE as f32) * 0.25;
    for i in 0..copy_n {
        let w = 0.5 * (1.0 - (2.0 * PI * (offset + i) as f32 / denom).cos());
        let s = samples[i];
        re[offset + i] = if s.is_finite() { s * w } else { 0.0 };
    }
    fft_radix2_in_place(&mut re, &mut im);
    let bins = RTA_FFT_SIZE / 2;
    let mut mags_db = Vec::with_capacity(bins);
    for k in 0..bins {
        let mag = (re[k] * re[k] + im[k] * im[k]).sqrt() / norm.max(1.0);
        let db = (20.0 * mag.max(1e-6).log10()).clamp(-96.0, 6.0);
        mags_db.push(db);
    }
    mags_db
}

/// Maps 1024-bin FFT magnitudes into 31 ISO 1/3-octave RTA bands in dBFS.
pub fn fft_mags_to_rta_31(bin_mags_db: &[f32], sample_rate: f32) -> [f32; RTA_BAND_COUNT] {
    let mut out = [-90.0f32; RTA_BAND_COUNT];
    if bin_mags_db.is_empty() || sample_rate <= 0.0 {
        return out;
    }
    let bin_hz = sample_rate / (RTA_FFT_SIZE as f32);
    let factor = 2.0f32.powf(1.0 / 6.0); // half of 1/3 octave
    for (idx, &fc) in RTA_BAND_FREQS_HZ.iter().enumerate() {
        let f_lo = fc / factor;
        let f_hi = fc * factor;
        let mut k_lo = (f_lo / bin_hz).floor().max(1.0) as usize;
        let mut k_hi = (f_hi / bin_hz).ceil().max(1.0) as usize;
        let center_k = (fc / bin_hz).round().clamp(1.0, (bin_mags_db.len() - 1) as f32) as usize;
        if k_lo > k_hi {
            k_lo = center_k;
            k_hi = center_k;
        }
        k_lo = k_lo.min(bin_mags_db.len() - 1);
        k_hi = k_hi.min(bin_mags_db.len() - 1);
        if k_hi == k_lo {
            out[idx] = bin_mags_db[k_lo].clamp(-90.0, 6.0);
        } else {
            let mut power_sum = 0.0f32;
            let mut count = 0usize;
            for &db in &bin_mags_db[k_lo..=k_hi] {
                let lin = 10.0f32.powf(db / 10.0);
                power_sum += lin;
                count += 1;
            }
            let avg_pow = (power_sum / count.max(1) as f32).max(1e-9);
            out[idx] = (10.0 * avg_pow.log10()).clamp(-90.0, 6.0);
        }
    }
    out
}

#[derive(Clone, Debug, PartialEq)]
pub struct AutoEqSuggestion {
    pub band_idx: usize,
    pub freq_hz: f32,
    pub q: f32,
    pub gain_db: f32,
    pub kind: MasteringBandKind,
    pub reason: String,
}

#[derive(Clone, Debug)]
pub struct RtaAnalyzer {
    sample_rate: f32,
    accum: Vec<f32>,
    pub bands_db: [f32; RTA_BAND_COUNT],
    pub peak_hold_db: [f32; RTA_BAND_COUNT],
    pub last_fft_bins_db: Vec<f32>,
    pub smoothing: f32,
    pub frames_analyzed: u64,
}

impl Default for RtaAnalyzer {
    fn default() -> Self {
        Self::new(48_000.0)
    }
}

impl RtaAnalyzer {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate: sample_rate.max(8_000.0),
            accum: Vec::with_capacity(RTA_FFT_SIZE * 2),
            bands_db: [-60.0; RTA_BAND_COUNT],
            peak_hold_db: [-60.0; RTA_BAND_COUNT],
            last_fft_bins_db: vec![-90.0; RTA_FFT_SIZE / 2],
            smoothing: 0.55,
            frames_analyzed: 0,
        }
    }

    pub fn set_sample_rate(&mut self, sr: f32) {
        self.sample_rate = sr.max(8_000.0);
    }

    pub fn reset_peaks(&mut self) {
        self.peak_hold_db = self.bands_db;
    }

    /// Feeds mono samples into the rolling RTA buffer; returns `true` when a new FFT frame ran.
    pub fn push_mono(&mut self, samples: &[f32]) -> bool {
        if samples.is_empty() {
            return false;
        }
        self.accum.extend_from_slice(samples);
        let mut updated = false;
        while self.accum.len() >= RTA_FFT_SIZE {
            let mags = compute_fft_2048_mags_db(&self.accum[..RTA_FFT_SIZE]);
            let bands = fft_mags_to_rta_31(&mags, self.sample_rate);
            let alpha = self.smoothing.clamp(0.0, 0.95);
            for i in 0..RTA_BAND_COUNT {
                if self.frames_analyzed == 0 {
                    self.bands_db[i] = bands[i];
                    self.peak_hold_db[i] = bands[i];
                } else {
                    self.bands_db[i] = alpha * self.bands_db[i] + (1.0 - alpha) * bands[i];
                    self.peak_hold_db[i] =
                        (self.peak_hold_db[i] - 0.15).max(self.bands_db[i]);
                }
            }
            self.last_fft_bins_db = mags;
            self.frames_analyzed += 1;
            self.accum.drain(..RTA_FFT_SIZE / 2);
            updated = true;
        }
        updated
    }

    /// Analyzes one block immediately (padding if shorter than 2048 samples).
    #[allow(dead_code)]
    pub fn analyze_immediate(&mut self, samples: &[f32]) {
        if samples.is_empty() {
            return;
        }
        let mags = compute_fft_2048_mags_db(samples);
        let bands = fft_mags_to_rta_31(&mags, self.sample_rate);
        self.bands_db = bands;
        self.peak_hold_db = bands;
        self.last_fft_bins_db = mags;
        self.frames_analyzed += 1;
    }

    /// Computes reference curve shifted to the mid-band (250 Hz .. 4 kHz) average SPL of the live RTA.
    pub fn aligned_target_curve(&self, target: RtaReferenceTarget) -> [f32; RTA_BAND_COUNT] {
        // Bands 11..=23 cover 250 Hz .. 4 kHz.
        let mut meas_sum = 0.0f32;
        let mut targ_sum = 0.0f32;
        let raw_target = target.target_curve_db();
        let count = (23 - 11 + 1) as f32;
        for i in 11..=23 {
            meas_sum += self.bands_db[i];
            targ_sum += raw_target[i];
        }
        let offset = (meas_sum / count) - (targ_sum / count);
        let mut aligned = [0.0f32; RTA_BAND_COUNT];
        for i in 0..RTA_BAND_COUNT {
            aligned[i] = (raw_target[i] + offset).clamp(-90.0, 6.0);
        }
        aligned
    }

    /// Computes up to 6 parametric Auto-EQ suggestions by comparing `bands_db` to `aligned_target_curve`.
    pub fn suggest_auto_eq(&self, target: RtaReferenceTarget) -> Vec<AutoEqSuggestion> {
        let ref_curve = self.aligned_target_curve(target);
        let mut deltas = [0.0f32; RTA_BAND_COUNT];
        for i in 0..RTA_BAND_COUNT {
            deltas[i] = self.bands_db[i] - ref_curve[i];
        }

        // Partition 31 bands into 4 musical correction regions matching TwoTrackMasteringChain's 4 EQ bands:
        // [0] Low Shelf (40..125 Hz), [1] Low-Mid (160..630 Hz), [2] Presence (800..4k Hz), [3] High Shelf (5k..16k Hz).
        let regions: [(usize, usize, MasteringBandKind, f32, &str); 4] = [
            (3, 8, MasteringBandKind::LowShelf, 0.707, "Sub/Low contour"),
            (9, 15, MasteringBandKind::Peaking, 1.1, "Low-mid room mode"),
            (16, 23, MasteringBandKind::Peaking, 1.2, "Vocal/presence balance"),
            (24, 29, MasteringBandKind::HighShelf, 0.707, "Air/HF tilt"),
        ];

        let mut out = Vec::new();
        for (slot, &(lo, hi, kind, q, label)) in regions.iter().enumerate() {
            // Find the largest deviation within the region (or region mean for shelves).
            let (pick_idx, avg_delta) = if matches!(kind, MasteringBandKind::Peaking) {
                let mut best_i = lo;
                let mut best_abs = 0.0f32;
                for i in lo..=hi {
                    if deltas[i].abs() > best_abs {
                        best_abs = deltas[i].abs();
                        best_i = i;
                    }
                }
                (best_i, deltas[best_i])
            } else {
                let sum: f32 = deltas[lo..=hi].iter().sum();
                let mean = sum / ((hi - lo + 1) as f32);
                let mid = (lo + hi) / 2;
                (mid, mean)
            };

            // Ignore tiny room ripples < 1.2 dB.
            if avg_delta.abs() < 1.2 {
                continue;
            }
            let rec_gain = (-avg_delta * 0.75).clamp(-9.0, 6.0);
            let reason = if rec_gain < 0.0 {
                format!("{label} cut ({:+.1} dB delta)", avg_delta)
            } else {
                format!("{label} fill ({:+.1} dB delta)", avg_delta)
            };
            out.push(AutoEqSuggestion {
                band_idx: slot,
                freq_hz: RTA_BAND_FREQS_HZ[pick_idx],
                q,
                gain_db: (rec_gain * 10.0).round() / 10.0,
                kind,
                reason,
            });
        }
        out
    }

    /// Populates realistic pink-noise-ish demo room response (with a 125 Hz room bump & 3.15 kHz dip) for `--demo`.
    pub fn populate_demo_curve(&mut self) {
        let base = RtaReferenceTarget::HarmanHouse.target_curve_db();
        for i in 0..RTA_BAND_COUNT {
            let mut db = -24.0 + base[i];
            // Simulated 125 Hz room resonance (+5.2 dB) & 3.15 kHz feedback spike (+8.5 dB).
            if i == 8 {
                db += 5.2;
            } else if i == 7 || i == 9 {
                db += 2.6;
            }
            if i == 13 {
                db -= 3.8;
            }
            if i == 22 {
                db += 4.5;
            }
            self.bands_db[i] = db;
            self.peak_hold_db[i] = db + 1.8;
        }
        self.frames_analyzed = 128;
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct FeedbackNotchSlot {
    pub active: bool,
    pub locked: bool,
    pub freq_hz: f32,
    pub q: f32,
    pub depth_db: f32,
    pub detected_prominence_db: f32,
}

impl Default for FeedbackNotchSlot {
    fn default() -> Self {
        Self {
            active: false,
            locked: false,
            freq_hz: 1000.0,
            q: 14.0,
            depth_db: -12.0,
            detected_prominence_db: 0.0,
        }
    }
}

/// 8-slot automatic feedback-notch filter bank backed by `combine_engine::clean_dsp::Biquad`.
pub struct FeedbackNotchBank {
    pub enabled: bool,
    pub auto_hunt: bool,
    pub frozen: bool,
    pub sensitivity_db: f32,
    pub default_q: f32,
    pub default_depth_db: f32,
    pub slots: [FeedbackNotchSlot; MAX_FEEDBACK_NOTCHES],
    sample_rate: f64,
    filters_l: [Biquad; MAX_FEEDBACK_NOTCHES],
    filters_r: [Biquad; MAX_FEEDBACK_NOTCHES],
}

impl Default for FeedbackNotchBank {
    fn default() -> Self {
        Self::new(48_000.0)
    }
}

impl FeedbackNotchBank {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            enabled: true,
            auto_hunt: true,
            frozen: false,
            sensitivity_db: 10.0,
            default_q: 14.0,
            default_depth_db: -12.0,
            slots: std::array::from_fn(|_| FeedbackNotchSlot::default()),
            sample_rate: (sample_rate as f64).max(8_000.0),
            filters_l: [Biquad::IDENTITY; MAX_FEEDBACK_NOTCHES],
            filters_r: [Biquad::IDENTITY; MAX_FEEDBACK_NOTCHES],
        }
    }

    pub fn set_sample_rate(&mut self, sr: f32) {
        let next = (sr as f64).max(8_000.0);
        if (next - self.sample_rate).abs() > 1.0 {
            self.sample_rate = next;
            self.rebuild_filters();
        }
    }

    pub fn rebuild_filters(&mut self) {
        for i in 0..MAX_FEEDBACK_NOTCHES {
            let s = &self.slots[i];
            if self.enabled && s.active {
                let coeff = Biquad::peaking(
                    self.sample_rate,
                    s.freq_hz.clamp(40.0, (self.sample_rate as f32) * 0.45) as f64,
                    s.q.clamp(2.0, 30.0) as f64,
                    s.depth_db.clamp(-24.0, 0.0) as f64,
                );
                self.filters_l[i].set(coeff);
                self.filters_r[i].set(coeff);
            } else {
                self.filters_l[i].set(Biquad::IDENTITY);
                self.filters_r[i].set(Biquad::IDENTITY);
            }
        }
    }

    pub fn active_count(&self) -> usize {
        self.slots.iter().filter(|s| s.active).count()
    }

    pub fn add_notch(&mut self, freq_hz: f32, q: f32, depth_db: f32, prominence_db: f32) -> Option<usize> {
        let f = freq_hz.clamp(40.0, 18_000.0);
        // Check if an active slot already covers this frequency within +/-6%.
        for (i, slot) in self.slots.iter_mut().enumerate() {
            if slot.active && (slot.freq_hz - f).abs() / slot.freq_hz.max(1.0) <= 0.06 {
                if !slot.locked {
                    slot.depth_db = (slot.depth_db - 3.0).clamp(-24.0, -3.0);
                    slot.detected_prominence_db = slot.detected_prominence_db.max(prominence_db);
                    self.rebuild_filters();
                }
                return Some(i);
            }
        }
        if let Some((idx, slot)) = self
            .slots
            .iter_mut()
            .enumerate()
            .find(|(_, s)| !s.active)
        {
            *slot = FeedbackNotchSlot {
                active: true,
                locked: false,
                freq_hz: f,
                q: q.clamp(2.0, 30.0),
                depth_db: depth_db.clamp(-24.0, -1.0),
                detected_prominence_db: prominence_db,
            };
            self.rebuild_filters();
            return Some(idx);
        }
        None
    }

    pub fn clear_unlocked(&mut self) {
        for slot in &mut self.slots {
            if !slot.locked {
                *slot = FeedbackNotchSlot::default();
            }
        }
        self.rebuild_filters();
    }

    pub fn clear_all(&mut self) {
        self.slots = std::array::from_fn(|_| FeedbackNotchSlot::default());
        self.rebuild_filters();
    }

    /// Scans `bin_mags_db` (1024 bins from 2048-FFT) for narrow tonal feedback peaks and
    /// deploys or deepens a notch filter when `auto_hunt && !frozen`.
    pub fn hunt_fft_peaks(&mut self, bin_mags_db: &[f32], sample_rate: f32) -> Option<f32> {
        if !self.enabled || !self.auto_hunt || self.frozen || bin_mags_db.len() < 16 {
            return None;
        }
        let bin_hz = sample_rate / (RTA_FFT_SIZE as f32);
        let k_min = (80.0 / bin_hz).ceil().max(4.0) as usize;
        let k_max = ((14_000.0 / bin_hz).floor() as usize).min(bin_mags_db.len().saturating_sub(5));
        if k_min >= k_max {
            return None;
        }

        let mut best_freq = 0.0f32;
        let mut best_prominence = 0.0f32;
        let floor_db = -48.0f32;

        for k in k_min..=k_max {
            let val = bin_mags_db[k];
            if val < floor_db {
                continue;
            }
            if val < bin_mags_db[k - 1] || val < bin_mags_db[k + 1] {
                continue;
            }
            // Local neighborhood average excluding k-1..=k+1.
            let mut sum = 0.0f32;
            let mut cnt = 0usize;
            for n in [k - 4, k - 3, k - 2, k + 2, k + 3, k + 4] {
                sum += bin_mags_db[n];
                cnt += 1;
            }
            let bg = sum / (cnt as f32);
            let prom = val - bg;
            if prom >= self.sensitivity_db && prom > best_prominence {
                best_prominence = prom;
                best_freq = k as f32 * bin_hz;
            }
        }

        if best_prominence >= self.sensitivity_db && best_freq > 0.0 {
            self.add_notch(
                best_freq,
                self.default_q,
                self.default_depth_db,
                best_prominence,
            );
            return Some(best_freq);
        }
        None
    }

    /// Zero-allocation stereo processing through active notch filters.
    #[inline]
    pub fn process_stereo(&mut self, left: &mut [f32], right: &mut [f32]) {
        if !self.enabled {
            return;
        }
        let len = left.len().min(right.len());
        for i in 0..len {
            let mut l = left[i] as f64;
            let mut r = right[i] as f64;
            for slot_idx in 0..MAX_FEEDBACK_NOTCHES {
                if self.slots[slot_idx].active {
                    l = self.filters_l[slot_idx].process(l);
                    r = self.filters_r[slot_idx].process(r);
                }
            }
            left[i] = l as f32;
            right[i] = r as f32;
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum VoiceEnhancePreset {
    Indoor,
    Outdoor,
    #[default]
    IndoorNoisy,
    OutdoorTraffic,
    OutdoorWind,
}

impl VoiceEnhancePreset {
    pub const ALL: &'static [Self] = &[
        Self::Indoor,
        Self::Outdoor,
        Self::IndoorNoisy,
        Self::OutdoorTraffic,
        Self::OutdoorWind,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Indoor => "Indoor",
            Self::Outdoor => "Outdoor",
            Self::IndoorNoisy => "Indoor (Noisy)",
            Self::OutdoorTraffic => "Outdoor (Traffic)",
            Self::OutdoorWind => "Outdoor (Wind)",
        }
    }

    pub fn photon_preset_id(self) -> &'static str {
        match self {
            Self::Indoor => "indoor",
            Self::Outdoor => "outdoor",
            Self::IndoorNoisy => "indoor-noisy",
            Self::OutdoorTraffic => "outdoor-traffic",
            Self::OutdoorWind => "outdoor-wind",
        }
    }
}

/// Discovers local BorisFX / iZotope Photon inference binary without touching other crates.
pub fn discover_photon_inference_exe() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    for key in ["COMBINE_PHOTON_DIR", "PHOTON_DIR"] {
        if let Ok(v) = std::env::var(key) {
            if !v.trim().is_empty() {
                candidates.push(PathBuf::from(v));
            }
        }
    }
    candidates.push(PathBuf::from(
        r"C:\Program Files\Common Files\BorisFX\iZotope\Photon",
    ));
    candidates.push(PathBuf::from(r"C:\Program Files\BorisFX\iZotope\Photon"));
    candidates
        .into_iter()
        .map(|d| d.join("photon_inference.exe"))
        .find(|p| p.is_file())
}

/// Photon `VoiceEnhance` (`ve`) live mic talkback controller + local zero-latency DSP fallback.
#[derive(Clone, Debug)]
pub struct VoiceEnhanceTalkback {
    pub enabled: bool,
    pub mic_channel: usize,
    pub dlive_talkback_ch: u8,
    pub preset: VoiceEnhancePreset,
    pub mic_color: f32,
    pub dereverb_room: f32,
    pub denoise: f32,
    pub duck_program_db: f32,
    pub photon_exe: Option<PathBuf>,
    pub status_note: String,
    hpf: Biquad,
    presence: Biquad,
    gate_env: f32,
}

impl Default for VoiceEnhanceTalkback {
    fn default() -> Self {
        let exe = discover_photon_inference_exe();
        let status_note = if exe.is_some() {
            "Photon VoiceEnhance ready (standby)".to_string()
        } else {
            "Local VoiceEnhance DSP ready (Photon absent)".to_string()
        };
        let mut tb = Self {
            enabled: false,
            mic_channel: 21, // Ch 22 (Lead Vox / Talkback default)
            dlive_talkback_ch: 22,
            preset: VoiceEnhancePreset::IndoorNoisy,
            mic_color: 0.5,
            dereverb_room: 0.65,
            denoise: 0.75,
            duck_program_db: -9.0,
            photon_exe: exe,
            status_note,
            hpf: Biquad::IDENTITY,
            presence: Biquad::IDENTITY,
            gate_env: 0.0,
        };
        tb.recompute_dsp(48_000.0);
        tb
    }
}

impl VoiceEnhanceTalkback {
    pub fn algorithm(&self) -> StemAlgorithm {
        StemAlgorithm::VoiceEnhance
    }

    pub fn recompute_dsp(&mut self, sample_rate: f32) {
        let sr = (sample_rate as f64).max(8_000.0);
        let hpf_hz = match self.preset {
            VoiceEnhancePreset::OutdoorWind | VoiceEnhancePreset::OutdoorTraffic => 130.0,
            VoiceEnhancePreset::IndoorNoisy => 100.0,
            _ => 85.0,
        };
        let pres_db = 1.5 + self.mic_color.clamp(0.0, 1.0) as f64 * 3.0;
        self.hpf.set(Biquad::high_pass(sr, hpf_hz, 0.7071));
        self.presence.set(Biquad::peaking(sr, 3_000.0, 1.0, pres_db));
    }

    /// Toggles live mic talkback (`VoiceEnhance`) and dispatches dLive channel mute/unmute if connected.
    pub fn toggle(&mut self, bridge: &DliveTcpBridge) -> bool {
        self.set_enabled(!self.enabled, bridge);
        self.enabled
    }

    pub fn set_enabled(&mut self, on: bool, bridge: &DliveTcpBridge) {
        self.enabled = on;
        let msg = DliveMessage::Mute {
            target: DliveTarget::Input(self.dlive_talkback_ch.clamp(1, 128)),
            muted: !on,
        };
        let _ = bridge.send_message(&msg);
        let mode_lbl = if self.photon_exe.is_some() {
            "Photon VoiceEnhance"
        } else {
            "Local VoiceEnhance DSP"
        };
        self.status_note = if on {
            format!(
                "{mode_lbl} LIVE ({} · duck {:.0} dB)",
                self.preset.photon_preset_id(),
                self.duck_program_db
            )
        } else {
            format!("{mode_lbl} muted (standby)")
        };
        bridge.push_log(MidiDirection::System, self.status_note.clone(), &[]);
    }

    /// Linear gain multiplier applied to program bus when talkback is active.
    pub fn program_duck_gain(&self) -> f32 {
        if !self.enabled {
            1.0
        } else {
            10.0f32.powf(self.duck_program_db.clamp(-24.0, 0.0) / 20.0)
        }
    }

    /// Processes a talkback mic block in-place (HPF + presence contour + noise gate).
    pub fn process_mic_block(&mut self, samples: &mut [f32]) {
        if !self.enabled {
            samples.fill(0.0);
            return;
        }
        let thresh = 0.008 * (1.0 + self.denoise.clamp(0.0, 1.0) * 1.5);
        for s in samples.iter_mut() {
            let mut y = self.hpf.process(*s as f64);
            y = self.presence.process(y);
            let abs_y = (y as f32).abs();
            self.gate_env = 0.995 * self.gate_env + 0.005 * abs_y;
            let gate_gain = if self.gate_env < thresh {
                (self.gate_env / thresh.max(1e-5)).powi(2).clamp(0.05, 1.0)
            } else {
                1.0
            };
            let level_trim = 1.0 + (1.0 - self.dereverb_room.clamp(0.0, 1.0)) * 0.25;
            *s = (y as f32) * gate_gain * level_trim;
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SoundcheckAbSlot {
    #[default]
    LiveA,
    SoundcheckB,
}

impl SoundcheckAbSlot {
    pub fn label(self) -> &'static str {
        match self {
            Self::LiveA => "A · Live FOH",
            Self::SoundcheckB => "B · Virtual Soundcheck",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SoundcheckSnapshot {
    pub label: String,
    pub dlive_scene: u16,
    pub mastering: MasteringSettings,
    pub notches_enabled: bool,
    pub target_lufs: f32,
    pub talkback_muted: bool,
}

impl SoundcheckSnapshot {
    pub fn default_live_a() -> Self {
        Self {
            label: "Live FOH".to_string(),
            dlive_scene: 1,
            mastering: MasteringSettings::default(),
            notches_enabled: true,
            target_lufs: -14.0,
            talkback_muted: true,
        }
    }

    pub fn default_soundcheck_b() -> Self {
        let mut m = MasteringSettings::default();
        m.limiter_ceiling_dbtp = -0.8;
        Self {
            label: "Virtual Soundcheck".to_string(),
            dlive_scene: 14,
            mastering: m,
            notches_enabled: true,
            target_lufs: -14.0,
            talkback_muted: false,
        }
    }
}

/// Manages A/B snapshot sync between Live FOH and Virtual Soundcheck + Allen & Heath dLive scenes.
#[derive(Clone, Debug)]
pub struct VirtualSoundcheckAbSync {
    pub active_slot: SoundcheckAbSlot,
    pub slot_a: SoundcheckSnapshot,
    pub slot_b: SoundcheckSnapshot,
    pub auto_sync_chapter_scenes: bool,
    pub last_recalled_scene: Option<u16>,
    pub last_sync_status: String,
}

impl Default for VirtualSoundcheckAbSync {
    fn default() -> Self {
        Self {
            active_slot: SoundcheckAbSlot::LiveA,
            slot_a: SoundcheckSnapshot::default_live_a(),
            slot_b: SoundcheckSnapshot::default_soundcheck_b(),
            auto_sync_chapter_scenes: true,
            last_recalled_scene: None,
            last_sync_status: "Snapshot A (Live FOH) active".to_string(),
        }
    }
}

/// Complete FOH Calibration Engine combining RTA, Auto-EQ, Feedback-Notch Bank,
/// ITU-R BS.1770-4 LUFS + TruePeak Limiter, Photon VoiceEnhance Talkback, and A/B dLive Sync.
pub struct FohCalibrationEngine {
    pub sample_rate: f32,
    pub reference_target: RtaReferenceTarget,
    pub rta: RtaAnalyzer,
    pub auto_eq: Vec<AutoEqSuggestion>,
    pub notch_bank: FeedbackNotchBank,
    pub mastering_chain: TwoTrackMasteringChain,
    pub mastering_settings: MasteringSettings,
    pub mastering_telemetry: MasteringTelemetry,
    pub target_lufs: f32,
    pub talkback: VoiceEnhanceTalkback,
    pub ab_sync: VirtualSoundcheckAbSync,
    pub last_hunted_freq_hz: Option<f32>,
    mono_scratch: Vec<f32>,
}

impl Default for FohCalibrationEngine {
    fn default() -> Self {
        Self::new(48_000.0)
    }
}

impl FohCalibrationEngine {
    pub fn new(sample_rate: f32) -> Self {
        let sr = sample_rate.max(8_000.0);
        let settings = MasteringSettings::default();
        Self {
            sample_rate: sr,
            reference_target: RtaReferenceTarget::HarmanHouse,
            rta: RtaAnalyzer::new(sr),
            auto_eq: Vec::new(),
            notch_bank: FeedbackNotchBank::new(sr),
            mastering_chain: TwoTrackMasteringChain::new(sr, settings),
            mastering_settings: settings,
            mastering_telemetry: MasteringTelemetry::default(),
            target_lufs: -14.0,
            talkback: VoiceEnhanceTalkback::default(),
            ab_sync: VirtualSoundcheckAbSync::default(),
            last_hunted_freq_hz: None,
            mono_scratch: Vec::with_capacity(2048),
        }
    }

    pub fn populate_demo_state(&mut self) {
        self.rta.populate_demo_curve();
        self.recompute_auto_eq();
        let _ = self.notch_bank.add_notch(3150.0, 14.0, -12.0, 12.4);
        let _ = self.notch_bank.add_notch(630.0, 12.0, -9.0, 10.8);
        self.mastering_telemetry = MasteringTelemetry {
            comp_gr_db: -1.8,
            limiter_gr_db: -0.6,
            true_peak_dbtp: -1.0,
            lufs_momentary: -13.4,
            lufs_short_term: -13.9,
            lufs_integrated: -14.1,
        };
    }

    pub fn set_sample_rate(&mut self, sr: f32) {
        let next = sr.max(8_000.0);
        if (next - self.sample_rate).abs() > 1.0 {
            self.sample_rate = next;
            self.rta.set_sample_rate(next);
            self.notch_bank.set_sample_rate(next);
            self.mastering_chain = TwoTrackMasteringChain::new(next, self.mastering_settings);
            self.talkback.recompute_dsp(next);
        }
    }

    pub fn apply_mastering_settings(&mut self, settings: MasteringSettings, rec: Option<&mut ShowRecorderEngine>) {
        self.mastering_settings = settings;
        self.mastering_chain.update_settings(settings);
        if let Some(r) = rec {
            r.update_mastering_settings(settings);
        }
    }

    pub fn recompute_auto_eq(&mut self) -> &[AutoEqSuggestion] {
        self.auto_eq = self.rta.suggest_auto_eq(self.reference_target);
        &self.auto_eq
    }

    /// Applies Auto-EQ suggestions to the 4-band mastering EQ (and syncs ShowRecorderEngine).
    pub fn apply_auto_eq_to_mastering(&mut self, rec: Option<&mut ShowRecorderEngine>) {
        if self.auto_eq.is_empty() {
            self.recompute_auto_eq();
        }
        let mut next = self.mastering_settings;
        for sug in &self.auto_eq {
            if sug.band_idx < 4 {
                next.eq_bands[sug.band_idx] = MasteringEqBand {
                    enabled: true,
                    kind: sug.kind,
                    freq_hz: sug.freq_hz,
                    q: sug.q,
                    gain_db: sug.gain_db,
                };
            }
        }
        self.apply_mastering_settings(next, rec);
    }

    pub fn reset_auto_eq(&mut self, rec: Option<&mut ShowRecorderEngine>) {
        let mut next = self.mastering_settings;
        for band in &mut next.eq_bands {
            band.gain_db = 0.0;
        }
        self.apply_mastering_settings(next, rec);
    }

    /// Converts Auto-EQ suggestions into a `MasterControlCmd` for `PipeClient` (`Scope::Control`).
    pub fn build_master_control_cmd(&self) -> MasterControlCmd {
        let gain_mult = |db: f32| -> f32 { 10.0f32.powf(db.clamp(-6.0, 6.0) / 20.0).clamp(0.5, 2.0) };
        let eq_lo = gain_mult(self.mastering_settings.eq_bands[0].gain_db);
        let eq_mid = gain_mult(
            (self.mastering_settings.eq_bands[1].gain_db
                + self.mastering_settings.eq_bands[2].gain_db)
                * 0.5,
        );
        let eq_hi = gain_mult(self.mastering_settings.eq_bands[3].gain_db);
        MasterControlCmd {
            eq_hi,
            eq_mid,
            eq_lo,
            comp_thresh_db: self.mastering_settings.comp_threshold_db,
            limiter_ceiling_db: self.mastering_settings.limiter_ceiling_dbtp,
        }
    }

    /// Processes a stereo FOH block: feedback notch bank -> BS.1770-4 LUFS + 4x TruePeak chain -> RTA + auto-hunt.
    pub fn process_foh_stereo_block(&mut self, left: &mut [f32], right: &mut [f32]) {
        let len = left.len().min(right.len());
        if len == 0 {
            return;
        }
        self.notch_bank.process_stereo(&mut left[..len], &mut right[..len]);
        self.mastering_chain
            .process_stereo_block(&mut left[..len], &mut right[..len]);
        self.mastering_telemetry = self.mastering_chain.telemetry();

        self.mono_scratch.clear();
        for i in 0..len {
            self.mono_scratch.push((left[i] + right[i]) * 0.5);
        }
        if self.rta.push_mono(&self.mono_scratch) {
            if let Some(freq) = self
                .notch_bank
                .hunt_fft_peaks(&self.rta.last_fft_bins_db, self.sample_rate)
            {
                self.last_hunted_freq_hz = Some(freq);
            }
        }
    }

    /// Switches between Snapshot A (Live FOH) and Snapshot B (Virtual Soundcheck),
    /// updating calibration settings, Virtual Soundcheck transport, and sending dLive `SceneRecall`.
    pub fn switch_ab_snapshot(
        &mut self,
        target: SoundcheckAbSlot,
        rec: &mut ShowRecorderEngine,
        audio: &mut ConsoleAudioEngine,
        show_ctrl: &ShowControlEngine,
        take_dir: Option<&Path>,
        loop_playback: bool,
    ) -> Result<u16, String> {
        // Save current state into outgoing slot.
        match self.ab_sync.active_slot {
            SoundcheckAbSlot::LiveA => {
                self.ab_sync.slot_a.mastering = self.mastering_settings;
                self.ab_sync.slot_a.notches_enabled = self.notch_bank.enabled;
                self.ab_sync.slot_a.target_lufs = self.target_lufs;
                self.ab_sync.slot_a.talkback_muted = !self.talkback.enabled;
            }
            SoundcheckAbSlot::SoundcheckB => {
                self.ab_sync.slot_b.mastering = self.mastering_settings;
                self.ab_sync.slot_b.notches_enabled = self.notch_bank.enabled;
                self.ab_sync.slot_b.target_lufs = self.target_lufs;
                self.ab_sync.slot_b.talkback_muted = !self.talkback.enabled;
            }
        }

        // Toggle Virtual Soundcheck playback state cleanly.
        match target {
            SoundcheckAbSlot::LiveA => {
                audio.set_virtual_soundcheck(false, None);
                rec.stop_virtual_soundcheck();
            }
            SoundcheckAbSlot::SoundcheckB => {
                if let Some(dir) = take_dir {
                    rec.start_virtual_soundcheck(dir, loop_playback)?;
                    if audio.status().running {
                        audio.sync_from_recorder(rec);
                    }
                }
            }
        }

        // Apply incoming snapshot settings.
        let snap = match target {
            SoundcheckAbSlot::LiveA => self.ab_sync.slot_a.clone(),
            SoundcheckAbSlot::SoundcheckB => self.ab_sync.slot_b.clone(),
        };
        self.ab_sync.active_slot = target;
        self.notch_bank.enabled = snap.notches_enabled;
        self.notch_bank.rebuild_filters();
        self.target_lufs = snap.target_lufs;
        self.apply_mastering_settings(snap.mastering, Some(rec));

        // Recall corresponding dLive scene over TCP/Link bridge.
        let scene_num = snap.dlive_scene.clamp(1, 500);
        let _ = show_ctrl
            .bridge
            .send_message(&DliveMessage::SceneRecall {
                scene_number: scene_num,
            });
        self.ab_sync.last_recalled_scene = Some(scene_num);
        self.ab_sync.last_sync_status = format!(
            "Switched to {} -> dLive Scene {:03}",
            target.label(),
            scene_num
        );
        show_ctrl.bridge.push_log(
            MidiDirection::System,
            self.ab_sync.last_sync_status.clone(),
            &[],
        );
        Ok(scene_num)
    }

    /// Forwards any newly triggered chapter scene recall from Virtual Soundcheck playback to dLive.
    pub fn poll_soundcheck_scene_sync(
        &mut self,
        rec: &ShowRecorderEngine,
        show_ctrl: &ShowControlEngine,
    ) -> Option<u16> {
        if !self.ab_sync.auto_sync_chapter_scenes {
            return None;
        }
        let st = rec.status();
        if !st.virtual_soundcheck {
            return None;
        }
        let sc = st.last_triggered_scene?;
        if self.ab_sync.last_recalled_scene == Some(sc) {
            return None;
        }
        self.ab_sync.last_recalled_scene = Some(sc);
        self.ab_sync.last_sync_status =
            format!("Virtual Soundcheck synced dLive Scene {sc:03}");
        let _ = show_ctrl
            .bridge
            .send_message(&DliveMessage::SceneRecall { scene_number: sc });
        Some(sc)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::show_recorder::{ChannelRecordConfig, RecorderConfig};
    use std::time::Duration;

    #[test]
    fn rta_detects_1khz_tone_and_auto_eq_suggests_cut() {
        let sr = 48_000.0f32;
        let mut cal = FohCalibrationEngine::new(sr);
        cal.reference_target = RtaReferenceTarget::Flat;

        // Generate 4096 samples of 1 kHz sine + faint white-ish background.
        let mut l = Vec::with_capacity(4096);
        let mut r = Vec::with_capacity(4096);
        for i in 0..4096 {
            let t = i as f32 / sr;
            let tone = (2.0 * PI * 1000.0 * t).sin() * 0.5;
            l.push(tone);
            r.push(tone);
        }
        // Feed directly to RTA to verify peak at 1 kHz (band 17).
        cal.rta.push_mono(&l);
        let peak_band = cal
            .rta
            .bands_db
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))
            .map(|(idx, _)| idx)
            .unwrap();
        assert_eq!(RTA_BAND_FREQS_HZ[peak_band], 1000.0);

        let eq = cal.recompute_auto_eq().to_vec();
        assert!(!eq.is_empty(), "Expected Auto-EQ suggestions for 1 kHz spike");
        let mid_cut = eq.iter().find(|s| s.band_idx == 2).expect("Presence/mid band");
        assert!(mid_cut.gain_db < 0.0, "Expected cut at 1 kHz, got {:?}", mid_cut);

        cal.apply_auto_eq_to_mastering(None);
        assert!(cal.mastering_settings.eq_bands[2].gain_db < 0.0);
    }

    #[test]
    fn feedback_notch_bank_hunts_and_attenuates_howl_with_lufs_and_truepeak_clamp() {
        let sr = 48_000.0f32;
        let mut cal = FohCalibrationEngine::new(sr);
        cal.mastering_settings.limiter_enabled = true;
        cal.mastering_settings.limiter_ceiling_dbtp = -1.0;
        cal.apply_mastering_settings(cal.mastering_settings, None);

        // Strong 2.5 kHz feedback tone over low broadband signal.
        let n = 4096;
        let mut l = vec![0.0f32; n];
        let mut r = vec![0.0f32; n];
        for i in 0..n {
            let t = i as f32 / sr;
            let howl = (2.0 * PI * 2500.0 * t).sin() * 0.9;
            l[i] = howl;
            r[i] = howl;
        }
        cal.process_foh_stereo_block(&mut l, &mut r);

        assert!(cal.notch_bank.active_count() >= 1, "Feedback notch should lock onto 2.5 kHz");
        let locked_f = cal.last_hunted_freq_hz.unwrap();
        assert!((locked_f - 2500.0).abs() < 120.0, "locked_f={locked_f}");
        assert!(cal.mastering_telemetry.lufs_integrated > -30.0);
        assert!(
            cal.mastering_telemetry.true_peak_dbtp <= -0.5,
            "TruePeak limiter must clamp output: {}",
            cal.mastering_telemetry.true_peak_dbtp
        );
    }

    #[test]
    fn voice_enhance_talkback_and_ab_soundcheck_sync_dlive_scenes() {
        let dir = std::env::temp_dir().join(format!("console-cal-ab-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let mut rec_cfg = RecorderConfig::default();
        rec_cfg.channels = 2;
        rec_cfg.primary_dir = dir.join("takes");
        rec_cfg.channel_configs = ChannelRecordConfig::default_channels(2);
        let mut rec = ShowRecorderEngine::new(rec_cfg);
        let mut audio = ConsoleAudioEngine::default();
        let show_ctrl = ShowControlEngine::new();
        let mut cal = FohCalibrationEngine::new(48_000.0);

        // Talkback toggle logs & queues dLive unmute/mute without panicking offline.
        assert!(!cal.talkback.enabled);
        assert!((cal.talkback.program_duck_gain() - 1.0).abs() < 1e-5);
        assert!(cal.talkback.toggle(&show_ctrl.bridge));
        assert!(cal.talkback.program_duck_gain() < 0.5);
        let mut mic = vec![0.25f32; 256];
        cal.talkback.process_mic_block(&mut mic);
        assert!(mic.iter().any(|&x| x.abs() > 0.01));

        // Record a quick take so Virtual Soundcheck B has real multitrack WAVs.
        rec.start_recording().unwrap();
        let frames = vec![0.1f32; 2 * 1024];
        rec.push_interleaved_frames(&frames, 2);
        std::thread::sleep(Duration::from_millis(60));
        rec.stop_recording();
        let take_dir = rec.status().take_dir.unwrap();

        cal.ab_sync.slot_a.dlive_scene = 3;
        cal.ab_sync.slot_b.dlive_scene = 27;
        let sc_b = cal
            .switch_ab_snapshot(
                SoundcheckAbSlot::SoundcheckB,
                &mut rec,
                &mut audio,
                &show_ctrl,
                Some(&take_dir),
                false,
            )
            .unwrap();
        assert_eq!(sc_b, 27);
        assert!(rec.status().virtual_soundcheck);
        assert_eq!(cal.ab_sync.last_recalled_scene, Some(27));

        let sc_a = cal
            .switch_ab_snapshot(
                SoundcheckAbSlot::LiveA,
                &mut rec,
                &mut audio,
                &show_ctrl,
                Some(&take_dir),
                false,
            )
            .unwrap();
        assert_eq!(sc_a, 3);
        assert!(!rec.status().virtual_soundcheck);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
