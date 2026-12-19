//! FOH Acoustic Calibration Engine, Auto-EQ (`combine_engine::room_eq`),
//! Feedback-Notch Filter Bank, Integrated ITU-R BS.1770-4 LUFS + 4x True Peak Limiter
//! (`combine_engine::truepeak`), Photon `VoiceEnhance` Talkback (`combine_io::stems_runtime`),
//! and Virtual Soundcheck A/B Snapshot Sync with dLive Scenes (Part 1 #2 & #7).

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
use combine_engine::room_eq::{
    compute_dual_spectrum_delta, suggest_room_eq, DualSpectrumRta, DualSpectrumSnapshot,
    FeedbackNotchBank as EngineFeedbackNotchBank, FeedbackNotchCandidate, FeedbackNotchConfig,
    FeedbackNotchDetector, RoomEqBandKind, RoomEqBank, RoomEqConfig, RoomEqSuggestion,
    TargetCurve, ISO_THIRD_OCTAVE_HZ,
};
pub use combine_engine::room_eq::{MAX_FEEDBACK_NOTCHES, RTA_BAND_COUNT};
use combine_engine::stems::StemAlgorithm;
use combine_engine::truepeak::{TruePeakLimiterHelper, TruePeakMeter, TruePeakReading};
use combine_io::photon_ipc::{
    PhotonDspOptions, PhotonInstall, PhotonStreamConfig, PhotonStreamSession,
};
use combine_io::stems_runtime::{
    VoiceEnhanceParams, VoiceEnhanceStreamConfig, VoiceEnhanceStreamer,
};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::path::Path;
use std::time::Duration;

pub const RTA_FFT_SIZE: usize = 2048;

/// Standard ISO 31-band 1/3-octave center frequencies (20 Hz .. 20 kHz).
pub const RTA_BAND_FREQS_HZ: [f32; RTA_BAND_COUNT] = ISO_THIRD_OCTAVE_HZ;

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

    /// Converts this UI target preset into `combine_engine::room_eq::TargetCurve`.
    pub fn to_target_curve(self) -> TargetCurve {
        match self {
            Self::Flat => TargetCurve::Flat,
            _ => TargetCurve::Custom(self.target_curve_db()),
        }
    }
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

/// 31-band ISO 1/3-octave RTA analyzer backed by `combine_engine::room_eq::DualSpectrumRta`.
pub struct RtaAnalyzer {
    sample_rate: f32,
    dual_rta: DualSpectrumRta,
    flat_ref: Vec<f32>,
    accum: Vec<f32>,
    pub bands_db: [f32; RTA_BAND_COUNT],
    pub peak_hold_db: [f32; RTA_BAND_COUNT],
    pub last_snapshot: DualSpectrumSnapshot,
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
        let sr = sample_rate.max(8_000.0);
        let smoothing = 0.55f32;
        // Mid-window unit impulse gives a flat magnitude spectrum in DualSpectrumRta for single-channel RTA mode.
        let mut flat_ref = vec![0.0f32; RTA_FFT_SIZE];
        flat_ref[RTA_FFT_SIZE / 2] = 1.0;
        Self {
            sample_rate: sr,
            dual_rta: DualSpectrumRta::new(sr, RTA_FFT_SIZE, smoothing),
            flat_ref,
            accum: Vec::with_capacity(RTA_FFT_SIZE * 2),
            bands_db: [-60.0; RTA_BAND_COUNT],
            peak_hold_db: [-60.0; RTA_BAND_COUNT],
            last_snapshot: DualSpectrumSnapshot::default(),
            smoothing,
            frames_analyzed: 0,
        }
    }

    pub fn set_sample_rate(&mut self, sr: f32) {
        let next = sr.max(8_000.0);
        if (next - self.sample_rate).abs() > 1.0 {
            self.sample_rate = next;
            self.dual_rta = DualSpectrumRta::new(next, RTA_FFT_SIZE, self.smoothing);
        }
    }

    pub fn reset_peaks(&mut self) {
        self.peak_hold_db = self.bands_db;
    }

    /// Feeds mono samples into the rolling RTA buffer using `DualSpectrumRta`; returns `true` when a new FFT frame ran.
    pub fn push_mono(&mut self, samples: &[f32]) -> bool {
        if samples.is_empty() {
            return false;
        }
        self.accum.extend_from_slice(samples);
        let mut updated = false;
        while self.accum.len() >= RTA_FFT_SIZE {
            let snap = self
                .dual_rta
                .analyze_frames(&self.flat_ref, &self.accum[..RTA_FFT_SIZE]);
            self.apply_snapshot(snap);
            self.accum.drain(..RTA_FFT_SIZE / 2);
            updated = true;
        }
        updated
    }

    /// Analyzes a paired reference + measurement block directly via `DualSpectrumRta`.
    #[allow(dead_code)]
    pub fn analyze_dual_frames(
        &mut self,
        reference: &[f32],
        measurement: &[f32],
        target: RtaReferenceTarget,
    ) -> DualSpectrumSnapshot {
        self.dual_rta.set_target_curve(target.to_target_curve());
        let snap = self.dual_rta.analyze_frames(reference, measurement);
        self.apply_snapshot(snap);
        snap
    }

    fn apply_snapshot(&mut self, snap: DualSpectrumSnapshot) {
        let alpha = self.smoothing.clamp(0.0, 0.95);
        for i in 0..RTA_BAND_COUNT {
            let band_db = snap.meas_db[i].clamp(-90.0, 6.0);
            if self.frames_analyzed == 0 {
                self.bands_db[i] = band_db;
                self.peak_hold_db[i] = band_db;
            } else {
                self.bands_db[i] = alpha * self.bands_db[i] + (1.0 - alpha) * band_db;
                self.peak_hold_db[i] = (self.peak_hold_db[i] - 0.15).max(self.bands_db[i]);
            }
        }
        self.last_snapshot = snap;
        self.frames_analyzed += 1;
    }

    /// Builds a `DualSpectrumSnapshot` comparing `self.bands_db` against `target` via `compute_dual_spectrum_delta`.
    pub fn target_delta_snapshot(&self, target: RtaReferenceTarget) -> DualSpectrumSnapshot {
        let ref_db = [0.0f32; RTA_BAND_COUNT];
        let mut meas_db = [-84.0f32; RTA_BAND_COUNT];
        for (dst, &src) in meas_db.iter_mut().zip(self.bands_db.iter()) {
            // Keep quiet bands just above compute_dual_spectrum_delta's -85 dB noise floor so
            // midband alignment remains well-defined on pure-tone test signals.
            *dst = src.clamp(-84.0, 6.0);
        }
        compute_dual_spectrum_delta(&ref_db, &meas_db, target.to_target_curve())
    }

    /// Computes reference curve shifted to the mid-band (250 Hz .. 4 kHz) average SPL of the live RTA.
    pub fn aligned_target_curve(&self, target: RtaReferenceTarget) -> [f32; RTA_BAND_COUNT] {
        let snap = self.target_delta_snapshot(target);
        let tc = target.to_target_curve();
        let mut aligned = [0.0f32; RTA_BAND_COUNT];
        for (i, slot) in aligned.iter_mut().enumerate() {
            *slot = (snap.alignment_offset_db + tc.band_offset_db(i)).clamp(-90.0, 6.0);
        }
        aligned
    }

    /// Computes corrective room EQ suggestions via `combine_engine::room_eq::suggest_room_eq`.
    pub fn suggest_room_eq_bands(&self, target: RtaReferenceTarget) -> Vec<RoomEqSuggestion> {
        let snap = self.target_delta_snapshot(target);
        suggest_room_eq(
            &snap,
            RoomEqConfig {
                sample_rate: self.sample_rate,
                max_bands: 6,
                min_deviation_db: 1.2,
                max_cut_db: -9.0,
                max_boost_db: 6.0,
                min_freq_hz: 40.0,
                max_freq_hz: 16_000.0,
                target_curve: target.to_target_curve(),
            },
        )
    }

    /// Computes up to 4 mastering-slot Auto-EQ suggestions backed by `combine_engine::room_eq::suggest_room_eq`.
    pub fn suggest_auto_eq(&self, target: RtaReferenceTarget) -> Vec<AutoEqSuggestion> {
        let suggestions = self.suggest_room_eq_bands(target);
        let mut best_per_slot: [Option<RoomEqSuggestion>; 4] = [None, None, None, None];
        for s in suggestions {
            let slot = if s.freq_hz < 140.0 {
                0
            } else if s.freq_hz < 700.0 {
                1
            } else if s.freq_hz <= 4_500.0 {
                2
            } else {
                3
            };
            let replace = best_per_slot[slot]
                .as_ref()
                .is_none_or(|prev| s.gain_db.abs() > prev.gain_db.abs());
            if replace {
                best_per_slot[slot] = Some(s);
            }
        }

        let slot_labels = [
            "Sub/Low contour",
            "Low-mid room mode",
            "Vocal/presence balance",
            "Air/HF tilt",
        ];
        let mut out = Vec::new();
        for (slot, maybe_s) in best_per_slot.into_iter().enumerate() {
            let Some(s) = maybe_s else {
                continue;
            };
            let kind = match s.kind {
                RoomEqBandKind::LowShelf => MasteringBandKind::LowShelf,
                RoomEqBandKind::Peaking => MasteringBandKind::Peaking,
                RoomEqBandKind::HighShelf => MasteringBandKind::HighShelf,
            };
            let rec_gain = (s.gain_db * 10.0).round() / 10.0;
            let action = if rec_gain < 0.0 { "cut" } else { "fill" };
            out.push(AutoEqSuggestion {
                band_idx: slot,
                freq_hz: s.freq_hz,
                q: (s.q * 100.0).round() / 100.0,
                gain_db: rec_gain,
                kind,
                reason: format!("{} {action} ({:+.1} dB delta)", slot_labels[slot], s.error_db),
            });
        }
        out
    }

    /// Populates realistic pink-noise-ish demo room response (with a 125 Hz room bump & 3.15 kHz dip) for `--demo`.
    pub fn populate_demo_curve(&mut self) {
        let base = RtaReferenceTarget::HarmanHouse.target_curve_db();
        for i in 0..RTA_BAND_COUNT {
            let mut db = -24.0 + base[i];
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

/// Automatic feedback-notch filter bank unified onto `combine_engine::room_eq::{FeedbackNotchDetector, FeedbackNotchBank}`.
pub struct FeedbackNotchBank {
    pub enabled: bool,
    pub auto_hunt: bool,
    pub frozen: bool,
    pub sensitivity_db: f32,
    pub default_q: f32,
    pub default_depth_db: f32,
    pub slots: [FeedbackNotchSlot; MAX_FEEDBACK_NOTCHES],
    sample_rate: f32,
    inner: EngineFeedbackNotchBank,
    detector: FeedbackNotchDetector,
    detector_sensitivity: f32,
    detector_q: f32,
    detector_cut_db: f32,
    hunt_accum: Vec<f32>,
}

impl Default for FeedbackNotchBank {
    fn default() -> Self {
        Self::new(48_000.0)
    }
}

impl FeedbackNotchBank {
    pub fn new(sample_rate: f32) -> Self {
        let sr = sample_rate.max(8_000.0);
        let sensitivity_db = 10.0;
        let default_q = 14.0;
        let default_depth_db = -12.0;
        Self {
            enabled: true,
            auto_hunt: true,
            frozen: false,
            sensitivity_db,
            default_q,
            default_depth_db,
            slots: std::array::from_fn(|_| FeedbackNotchSlot::default()),
            sample_rate: sr,
            inner: EngineFeedbackNotchBank::new(sr),
            detector: FeedbackNotchDetector::new(Self::detector_config(
                sr,
                sensitivity_db,
                default_q,
                default_depth_db,
            )),
            detector_sensitivity: sensitivity_db,
            detector_q: default_q,
            detector_cut_db: default_depth_db,
            hunt_accum: Vec::with_capacity(RTA_FFT_SIZE * 2),
        }
    }

    fn detector_config(
        sr: f32,
        sensitivity_db: f32,
        default_q: f32,
        default_cut_db: f32,
    ) -> FeedbackNotchConfig {
        FeedbackNotchConfig {
            sample_rate: sr,
            fft_size: RTA_FFT_SIZE,
            prominence_db: sensitivity_db.clamp(4.0, 24.0),
            min_level_dbfs: -48.0,
            persistence_frames: 2,
            default_q: default_q.clamp(2.0, 40.0),
            default_cut_db: default_cut_db.clamp(-30.0, -1.0),
            min_freq_hz: 80.0,
            max_freq_hz: 14_000.0,
        }
    }

    pub fn set_sample_rate(&mut self, sr: f32) {
        let next = sr.max(8_000.0);
        if (next - self.sample_rate).abs() > 1.0 {
            self.sample_rate = next;
            self.inner = EngineFeedbackNotchBank::new(next);
            self.detector = FeedbackNotchDetector::new(Self::detector_config(
                next,
                self.sensitivity_db,
                self.default_q,
                self.default_depth_db,
            ));
            self.hunt_accum.clear();
            self.rebuild_filters();
        }
    }

    pub fn rebuild_filters(&mut self) {
        self.inner.clear();
        self.inner.set_bypass(!self.enabled);
        if !self.enabled {
            return;
        }
        for s in &self.slots {
            if s.active {
                let _ = self.inner.apply_candidate(FeedbackNotchCandidate {
                    freq_hz: s.freq_hz.clamp(40.0, self.sample_rate * 0.45),
                    level_dbfs: -10.0,
                    prominence_db: s.detected_prominence_db.max(10.0),
                    q: s.q.clamp(2.0, 40.0),
                    suggested_cut_db: s.depth_db.clamp(-30.0, -1.0),
                    persistence_frames: 2,
                });
            }
        }
    }

    pub fn active_count(&self) -> usize {
        self.slots.iter().filter(|s| s.active).count()
    }

    pub fn add_notch(
        &mut self,
        freq_hz: f32,
        q: f32,
        depth_db: f32,
        prominence_db: f32,
    ) -> Option<usize> {
        let f = freq_hz.clamp(40.0, 18_000.0);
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
        self.detector.reset();
        self.hunt_accum.clear();
        self.rebuild_filters();
    }

    /// Scans incoming mono audio through `combine_engine::room_eq::FeedbackNotchDetector` and
    /// deploys or deepens notch filters when `auto_hunt && !frozen`.
    pub fn hunt_audio_block(&mut self, mono: &[f32]) -> Option<f32> {
        if !self.enabled || !self.auto_hunt || self.frozen || mono.is_empty() {
            return None;
        }
        if (self.sensitivity_db - self.detector_sensitivity).abs() > 0.05
            || (self.default_q - self.detector_q).abs() > 0.05
            || (self.default_depth_db - self.detector_cut_db).abs() > 0.05
        {
            self.detector_sensitivity = self.sensitivity_db;
            self.detector_q = self.default_q;
            self.detector_cut_db = self.default_depth_db;
            self.detector = FeedbackNotchDetector::new(Self::detector_config(
                self.sample_rate,
                self.sensitivity_db,
                self.default_q,
                self.default_depth_db,
            ));
        }

        self.hunt_accum.extend_from_slice(mono);
        let mut best: Option<FeedbackNotchCandidate> = None;
        while self.hunt_accum.len() >= RTA_FFT_SIZE {
            let candidates = self.detector.analyze_block(&self.hunt_accum[..RTA_FFT_SIZE]);
            for cand in candidates {
                let replace = best
                    .as_ref()
                    .is_none_or(|b| cand.prominence_db > b.prominence_db);
                if replace {
                    best = Some(cand);
                }
            }
            self.hunt_accum.drain(..RTA_FFT_SIZE / 2);
        }

        if let Some(cand) = best {
            self.add_notch(
                cand.freq_hz,
                cand.q,
                cand.suggested_cut_db,
                cand.prominence_db,
            );
            return Some(cand.freq_hz);
        }
        None
    }

    /// Zero-allocation stereo processing delegated to `combine_engine::room_eq::FeedbackNotchBank`.
    #[inline]
    pub fn process_stereo(&mut self, left: &mut [f32], right: &mut [f32]) {
        if !self.enabled {
            return;
        }
        self.inner.process_stereo(left, right);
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

/// Discovers authorized BorisFX / iZotope Photon runtime via `combine_io::photon_ipc::PhotonInstall`.
#[allow(dead_code)]
pub fn discover_photon_inference_exe() -> Option<std::path::PathBuf> {
    PhotonInstall::discover().map(|p| p.inference_exe)
}

const TALKBACK_CHUNK_FRAMES: usize = 512;
const TALKBACK_OVERLAP_FRAMES: usize = 128;

/// Photon `VoiceEnhance` (`ve`) live mic talkback controller wired onto
/// `combine_io::stems_runtime::VoiceEnhanceStreamer` + `PhotonStreamSession`
/// (`Photon` live mic stream + clean local zero-latency DSP fallback).
pub struct VoiceEnhanceTalkback {
    pub enabled: bool,
    pub mic_channel: usize,
    pub dlive_talkback_ch: u8,
    pub preset: VoiceEnhancePreset,
    pub mic_color: f32,
    pub dereverb_room: f32,
    pub denoise: f32,
    pub duck_program_db: f32,
    pub photon_exe: Option<std::path::PathBuf>,
    pub photon_install: Option<PhotonInstall>,
    pub status_note: String,
    pub force_local_fallback: bool,
    sample_rate: f32,
    streamer: Option<VoiceEnhanceStreamer>,
    photon_session: Option<PhotonStreamSession>,
    duck_gain_smoothed: f32,
    hpf: Biquad,
    presence: Biquad,
    gate_env: f32,
}

impl fmt::Debug for VoiceEnhanceTalkback {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("VoiceEnhanceTalkback")
            .field("enabled", &self.enabled)
            .field("mic_channel", &self.mic_channel)
            .field("dlive_talkback_ch", &self.dlive_talkback_ch)
            .field("preset", &self.preset)
            .field("duck_program_db", &self.duck_program_db)
            .field("photon_exe", &self.photon_exe)
            .field("backend", &self.streamer_backend_kind())
            .finish()
    }
}

impl Default for VoiceEnhanceTalkback {
    fn default() -> Self {
        let install = PhotonInstall::discover();
        let exe = install.as_ref().map(|p| p.inference_exe.clone());
        let status_note = if let Some(ref inst) = install {
            if inst.has_models() {
                format!(
                    "Photon VoiceEnhance ready ({} models, standby)",
                    inst.model_file_count
                )
            } else {
                "Photon runtime ready (standby)".to_string()
            }
        } else {
            "Local VoiceEnhance DSP + Loopback ready (Photon absent)".to_string()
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
            photon_install: install,
            status_note,
            force_local_fallback: false,
            sample_rate: 48_000.0,
            streamer: None,
            photon_session: None,
            duck_gain_smoothed: 1.0,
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

    fn build_voice_enhance_params(&self) -> VoiceEnhanceParams {
        let dsp_options = PhotonDspOptions::default()
            .with_voice_enhance_preset(self.preset.photon_preset_id())
            .with_voice_restore(
                Some(self.mic_color.clamp(0.0, 1.0)),
                Some(1.0),
                Some(self.dereverb_room.clamp(0.0, 1.0)),
                Some(self.denoise.clamp(0.0, 1.0)),
            );
        let suppression = -self
            .denoise
            .clamp(0.0, 1.0)
            .max(self.dereverb_room.clamp(0.0, 1.0) * 0.65)
            .clamp(0.0, 0.95);
        VoiceEnhanceParams {
            voice_delta_gain: 0.15 + self.mic_color.clamp(0.0, 1.0) * 0.25,
            suppression_delta_gain: suppression,
            wet_mix: 1.0,
            bypass: false,
            dsp_options,
        }
    }

    fn ensure_streamer(&mut self) -> bool {
        if self.force_local_fallback {
            return false;
        }
        let sr = (self.sample_rate.round() as u32).max(8_000);
        if self.streamer.is_none() {
            let cfg = VoiceEnhanceStreamConfig::new(sr, 1)
                .with_algorithm(StemAlgorithm::VoiceEnhance)
                .with_window(TALKBACK_CHUNK_FRAMES, TALKBACK_OVERLAP_FRAMES);
            match VoiceEnhanceStreamer::new(cfg, self.build_voice_enhance_params()) {
                Ok(s) => self.streamer = Some(s),
                Err(_) => return false,
            }
        }
        if self.photon_session.is_none() {
            let mut stream_cfg = PhotonStreamConfig::new(StemAlgorithm::VoiceEnhance, sr, 1);
            stream_cfg.options = self.build_voice_enhance_params().dsp_options;
            match PhotonStreamSession::connect_or_loopback(
                self.photon_install.as_ref(),
                stream_cfg,
                Duration::from_millis(120),
            ) {
                Ok(sess) => self.photon_session = Some(sess),
                Err(_) => return false,
            }
        }
        true
    }

    pub fn streamer_backend_kind(&self) -> &'static str {
        if self.force_local_fallback {
            return "local-dsp-fallback";
        }
        self.photon_session
            .as_ref()
            .map_or("uninitialized", PhotonStreamSession::backend_kind)
    }

    #[allow(dead_code)]
    pub fn streamer_frames_processed(&self) -> u64 {
        self.streamer
            .as_ref()
            .map_or(0, VoiceEnhanceStreamer::frames_processed)
    }

    pub fn recompute_dsp(&mut self, sample_rate: f32) {
        let sr = (sample_rate as f64).max(8_000.0);
        let rate_changed = (sr as f32 - self.sample_rate).abs() > 1.0;
        self.sample_rate = sr as f32;
        let hpf_hz = match self.preset {
            VoiceEnhancePreset::OutdoorWind | VoiceEnhancePreset::OutdoorTraffic => 130.0,
            VoiceEnhancePreset::IndoorNoisy => 100.0,
            _ => 85.0,
        };
        let pres_db = 1.5 + self.mic_color.clamp(0.0, 1.0) as f64 * 3.0;
        self.hpf.set(Biquad::high_pass(sr, hpf_hz, 0.7071));
        self.presence.set(Biquad::peaking(sr, 3_000.0, 1.0, pres_db));

        if rate_changed {
            self.streamer = None;
            self.photon_session = None;
        } else {
            let params = self.build_voice_enhance_params();
            if let Some(ref mut streamer) = self.streamer {
                streamer.set_params(params);
            }
        }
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
        if on {
            let _ = self.ensure_streamer();
        } else if let Some(ref mut s) = self.streamer {
            s.reset();
        }
        let mode_lbl = if self
            .photon_session
            .as_ref()
            .is_some_and(PhotonStreamSession::is_live_daemon)
        {
            "Photon VoiceEnhance (Live)"
        } else if self.streamer.is_some() && !self.force_local_fallback {
            "Photon VoiceEnhanceStreamer"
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

    fn process_local_fallback(&mut self, samples: &mut [f32]) {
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

    /// Processes a talkback mic block in-place through `combine_io::stems_runtime::VoiceEnhanceStreamer`
    /// (`Photon` live mic stream or loopback), falling back cleanly to zero-latency local DSP while priming
    /// or when Photon streaming is bypassed/unavailable.
    pub fn process_mic_block(&mut self, samples: &mut [f32]) {
        if !self.enabled {
            samples.fill(0.0);
            return;
        }
        if samples.is_empty() {
            return;
        }
        if !self.ensure_streamer() {
            self.process_local_fallback(samples);
            return;
        }

        let params = self.build_voice_enhance_params();
        if let (Some(streamer), Some(session)) =
            (self.streamer.as_mut(), self.photon_session.as_mut())
        {
            streamer.set_params(params);
            streamer.push_interleaved(samples);
            if streamer.process_available(session).is_ok() {
                let avail = streamer.available_output_frames();
                let take = avail.min(samples.len());
                if take > 0 {
                    let popped = streamer.pop_interleaved(&mut samples[..take]);
                    if popped < samples.len() {
                        self.process_local_fallback(&mut samples[popped..]);
                    }
                } else {
                    self.process_local_fallback(samples);
                }
                return;
            }
        }
        self.process_local_fallback(samples);
    }

    /// Flushes any buffered tail frames remaining inside `VoiceEnhanceStreamer`.
    #[allow(dead_code)]
    pub fn flush_mic_tail(&mut self) -> Vec<f32> {
        let (Some(streamer), Some(session)) =
            (self.streamer.as_mut(), self.photon_session.as_mut())
        else {
            return Vec::new();
        };
        if streamer.flush(session).is_err() {
            return Vec::new();
        }
        let avail = streamer.available_output_frames();
        if avail == 0 {
            return Vec::new();
        }
        let mut out = vec![0.0f32; avail];
        let popped = streamer.pop_interleaved(&mut out);
        out.truncate(popped);
        out
    }

    /// Processes talkback mic audio via `VoiceEnhanceStreamer` and applies smooth program bus ducking.
    pub fn process_talkback_and_duck_program(
        &mut self,
        mic: &mut [f32],
        program_l: &mut [f32],
        program_r: &mut [f32],
    ) {
        self.process_mic_block(mic);
        let target_gain = self.program_duck_gain();
        let len = program_l.len().min(program_r.len());
        let coeff = 0.015f32;
        for i in 0..len {
            self.duck_gain_smoothed += (target_gain - self.duck_gain_smoothed) * coeff;
            program_l[i] *= self.duck_gain_smoothed;
            program_r[i] *= self.duck_gain_smoothed;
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
    pub room_eq_suggestions: Vec<RoomEqSuggestion>,
    pub room_eq_bank: RoomEqBank,
    pub notch_bank: FeedbackNotchBank,
    pub mastering_chain: TwoTrackMasteringChain,
    pub mastering_settings: MasteringSettings,
    pub mastering_telemetry: MasteringTelemetry,
    pub tp_meter: TruePeakMeter,
    pub tp_limiter: TruePeakLimiterHelper,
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
        let mut room_eq_bank = RoomEqBank::new(sr);
        room_eq_bank.set_bypass(true);
        Self {
            sample_rate: sr,
            reference_target: RtaReferenceTarget::HarmanHouse,
            rta: RtaAnalyzer::new(sr),
            auto_eq: Vec::new(),
            room_eq_suggestions: Vec::new(),
            room_eq_bank,
            notch_bank: FeedbackNotchBank::new(sr),
            mastering_chain: TwoTrackMasteringChain::new(sr, settings),
            mastering_settings: settings,
            mastering_telemetry: MasteringTelemetry::default(),
            tp_meter: TruePeakMeter::new(settings.limiter_ceiling_dbtp),
            tp_limiter: TruePeakLimiterHelper::new(
                sr,
                settings.limiter_ceiling_dbtp,
                settings.limiter_lookahead_ms,
                settings.limiter_release_ms,
            ),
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
            self.room_eq_bank = RoomEqBank::new(next);
            self.room_eq_bank.load_suggestions(&self.room_eq_suggestions);
            self.notch_bank.set_sample_rate(next);
            self.mastering_chain = TwoTrackMasteringChain::new(next, self.mastering_settings);
            self.tp_limiter = TruePeakLimiterHelper::new(
                next,
                self.mastering_settings.limiter_ceiling_dbtp,
                self.mastering_settings.limiter_lookahead_ms,
                self.mastering_settings.limiter_release_ms,
            );
            self.talkback.recompute_dsp(next);
        }
    }

    pub fn apply_mastering_settings(&mut self, settings: MasteringSettings, rec: Option<&mut ShowRecorderEngine>) {
        self.mastering_settings = settings;
        self.mastering_chain.update_settings(settings);
        self.tp_meter.set_ceiling_dbtp(settings.limiter_ceiling_dbtp);
        self.tp_limiter.update(
            settings.limiter_ceiling_dbtp,
            settings.limiter_lookahead_ms,
            settings.limiter_release_ms,
        );
        if let Some(r) = rec {
            r.update_mastering_settings(settings);
        }
    }

    pub fn recompute_auto_eq(&mut self) -> &[AutoEqSuggestion] {
        self.room_eq_suggestions = self.rta.suggest_room_eq_bands(self.reference_target);
        self.room_eq_bank.load_suggestions(&self.room_eq_suggestions);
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

    /// Returns the latest 4x oversampled `TruePeakReading` measured on the FOH output block.
    #[allow(dead_code)]
    pub fn true_peak_reading(&self) -> TruePeakReading {
        self.tp_meter.reading()
    }

    /// Processes a stereo FOH block: feedback notch bank -> BS.1770-4 LUFS + 4x TruePeak chain ->
    /// `TruePeakMeter` + `DualSpectrumRta` + `FeedbackNotchDetector`.
    pub fn process_foh_stereo_block(&mut self, left: &mut [f32], right: &mut [f32]) {
        let len = left.len().min(right.len());
        if len == 0 {
            return;
        }
        self.notch_bank.process_stereo(&mut left[..len], &mut right[..len]);
        self.mastering_chain
            .process_stereo_block(&mut left[..len], &mut right[..len]);
        self.tp_meter.process_block(&left[..len], &right[..len]);
        self.mastering_telemetry = self.mastering_chain.telemetry();

        self.mono_scratch.clear();
        for i in 0..len {
            self.mono_scratch.push((left[i] + right[i]) * 0.5);
        }
        let _ = self.rta.push_mono(&self.mono_scratch);
        if let Some(freq) = self.notch_bank.hunt_audio_block(&self.mono_scratch) {
            self.last_hunted_freq_hz = Some(freq);
        }
    }

    /// Processes FOH program audio alongside talkback mic: runs `VoiceEnhanceTalkback` + program ducking,
    /// injects talkback into stereo bus, and enforces `TruePeakLimiterHelper` ceiling safety.
    #[allow(dead_code)]
    pub fn process_foh_with_talkback(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        talkback_mic: &mut [f32],
    ) {
        let len = left.len().min(right.len()).min(talkback_mic.len());
        if len == 0 {
            return;
        }
        self.talkback.process_talkback_and_duck_program(
            &mut talkback_mic[..len],
            &mut left[..len],
            &mut right[..len],
        );
        if self.talkback.enabled {
            for i in 0..len {
                left[i] += talkback_mic[i];
                right[i] += talkback_mic[i];
            }
        }
        self.tp_limiter
            .process_stereo_block(&mut left[..len], &mut right[..len]);
        self.tp_meter.process_block(&left[..len], &right[..len]);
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
    use std::f32::consts::PI;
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

    #[test]
    fn voice_enhance_streamer_talkback_enhancement_and_program_ducking() {
        let sr = 48_000.0f32;
        let show_ctrl = ShowControlEngine::new();
        let mut cal = FohCalibrationEngine::new(sr);
        cal.talkback.duck_program_db = -9.0;
        cal.talkback.denoise = 0.85;
        cal.talkback.preset = VoiceEnhancePreset::IndoorNoisy;
        cal.talkback.recompute_dsp(sr);

        // Verify muted baseline: zeroed mic and 1.0 program gain (no ducking).
        let mut muted_mic = vec![0.3f32; 512];
        let mut prog_l = vec![0.5f32; 512];
        let mut prog_r = vec![0.5f32; 512];
        cal.talkback
            .process_talkback_and_duck_program(&mut muted_mic, &mut prog_l, &mut prog_r);
        assert!(muted_mic.iter().all(|&s| s == 0.0));
        assert!((prog_l[256] - 0.5).abs() < 1e-4);

        // Enable talkback: wires VoiceEnhanceStreamer + PhotonStreamSession (live or loopback).
        assert!(cal.talkback.toggle(&show_ctrl.bridge));
        assert_ne!(cal.talkback.streamer_backend_kind(), "uninitialized");

        // Feed 4,096 samples of 180 Hz voice + 14 kHz HF hiss alongside a steady program tone.
        let n = 4096usize;
        let mut mic = Vec::with_capacity(n);
        let mut prog_l = Vec::with_capacity(n);
        let mut prog_r = Vec::with_capacity(n);
        for i in 0..n {
            let t = i as f32 / sr;
            let voice = 0.35 * (2.0 * PI * 180.0 * t).sin();
            let hiss = 0.35 * (2.0 * PI * 14_000.0 * t).sin();
            mic.push(voice + hiss);
            let p = 0.6 * (2.0 * PI * 440.0 * t).sin();
            prog_l.push(p);
            prog_r.push(p);
        }
        let dry_mic = mic.clone();
        cal.talkback
            .process_talkback_and_duck_program(&mut mic, &mut prog_l, &mut prog_r);
        assert!(
            cal.talkback.streamer_frames_processed() >= 2048,
            "expected VoiceEnhanceStreamer to process chunks, got {}",
            cal.talkback.streamer_frames_processed()
        );

        // Verify program bus ducked toward -9 dB (~0.355x amplitude).
        let tail_rms = (prog_l[n - 512..].iter().map(|x| x * x).sum::<f32>() / 512.0).sqrt();
        let expected_rms = 0.6 * std::f32::consts::FRAC_1_SQRT_2 * cal.talkback.program_duck_gain();
        assert!(
            (tail_rms - expected_rms).abs() < 0.05,
            "expected ducked program rms near {expected_rms}, got {tail_rms}"
        );

        // Verify VoiceEnhanceStreamer attenuated HF hiss relative to dry input.
        let mut in_hf = 0.0f64;
        let mut out_hf = 0.0f64;
        for i in 1024..n {
            let di = dry_mic[i] - dry_mic[i - 1];
            let do_ = mic[i] - mic[i - 1];
            in_hf += (di * di) as f64;
            out_hf += (do_ * do_) as f64;
        }
        assert!(
            out_hf < in_hf * 0.65,
            "expected VoiceEnhanceStreamer to attenuate HF hiss: in={in_hf}, out={out_hf}"
        );

        // Verify clean local zero-latency fallback also processes finite, gated voice audio.
        cal.talkback.force_local_fallback = true;
        let mut fallback_mic = dry_mic[..512].to_vec();
        cal.talkback.process_mic_block(&mut fallback_mic);
        assert!(fallback_mic.iter().all(|s| s.is_finite()));
        assert!(fallback_mic.iter().any(|s| s.abs() > 0.02));
    }

    #[test]
    fn dual_spectrum_rta_and_room_eq_bank_unify_onto_combine_engine() {
        let sr = 48_000.0f32;
        let mut cal = FohCalibrationEngine::new(sr);
        let ref_sig: Vec<f32> = (0..2048)
            .map(|i| {
                let t = i as f32 / sr;
                0.2 * (2.0 * PI * 250.0 * t).sin()
                    + 0.2 * (2.0 * PI * 1000.0 * t).sin()
                    + 0.2 * (2.0 * PI * 4000.0 * t).sin()
            })
            .collect();
        let meas_sig: Vec<f32> = (0..2048)
            .map(|i| {
                let t = i as f32 / sr;
                0.2 * (2.0 * PI * 250.0 * t).sin()
                    + 0.65 * (2.0 * PI * 1000.0 * t).sin()
                    + 0.2 * (2.0 * PI * 4000.0 * t).sin()
            })
            .collect();
        let snap = cal
            .rta
            .analyze_dual_frames(&ref_sig, &meas_sig, RtaReferenceTarget::Flat);
        assert!(snap.delta_db[17] > 4.0, "1 kHz resonance delta={}", snap.delta_db[17]);

        cal.recompute_auto_eq();
        assert!(cal.room_eq_bank.active_bands() >= 1);
    }
}
