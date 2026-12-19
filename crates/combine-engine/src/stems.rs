//! Pure-DSP stem separation helpers, overlap-add chunk blending, residual ("Rest")
//! reconstruction, signed dereverb/enhance mixing, 6->4 DJ stem downmix, and
//! compact Q8_0 embedding packing.
//!
//! Boundary rule: zero `egui`, `eframe`, `cpal`, `windows-sys`, `ort`, or `cfg(windows)`.

use std::f32::consts::PI;

use combine_api::DeckId;
use combine_api::plugin_host::RtRingStats;
use combine_api::stems::{
    DrumSepChannel, DrumSepMix, LookaheadStemRequest, LookaheadStemStatus, MAX_STEM_CHANNELS,
    StemChunkDescriptor, StemMode, VoiceEnhanceConfig, VoiceEnhancePreset,
};
use rtrb::{Consumer, Producer, RingBuffer};

use crate::clean_dsp::Biquad;

/// Supported stem separation and voice enhancement algorithms across Combine Engine,
/// Combine Crate, Combine DECKS, and the authorized BorisFX/iZotope Photon runtime.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StemAlgorithm {
    /// 4-stem music separation (`vocals`, `drums`, `bass`, `other`) — Photon `stem1`.
    Music4Stems,
    /// High-quality 4-stem music separation (`vocals`, `drums`, `bass`, `other`) — Photon `stem5` / `music4hq`.
    Music4Ultra,
    /// 2-stem voice separation (`voice`, `instrumental`) — Photon `stem2`.
    Voice2Stems,
    /// 4-stem cinema separation (`dialogue`, `effects`, `music`, `other`) — Photon `stem3`.
    Cinema4Stems,
    /// Drum component separation (`kick`, `snare`, `cymbals`, `toms`, `other`) — Photon `stem4`.
    DrumSep,
    /// Legacy 6-stem music separation (`vocals`, `drums`, `bass`, `guitar`, `piano`, `other`).
    Music6Stems,
    /// Speaker-conditional voice isolation (`target_voice`, `background`) — Photon `stem6`.
    VoiceSeparator,
    /// Voice enhancement / denoise / dereverb (`voice`, `noise`) — Photon `ve`.
    VoiceEnhance,
    /// Dialogue/voice restoration (`voice`, `noise`) — Photon `vehq`.
    VoiceRestore,
    /// Signed-gain voice & reverb designer (`voice`, `reverb`) — Photon `vehq-design`.
    VoiceEnhanceDesign,
    /// OpenVINO / ONNX Runtime HT-Demucs 4-stem fallback (`vocals`, `drums`, `bass`, `other`).
    HtDemucs4,
}

impl StemAlgorithm {
    /// All selectable stem algorithms in canonical UI order.
    pub const ALL: &'static [Self] = &[
        Self::Music4Stems,
        Self::Music4Ultra,
        Self::Music6Stems,
        Self::Voice2Stems,
        Self::Cinema4Stems,
        Self::DrumSep,
        Self::VoiceSeparator,
        Self::VoiceEnhance,
        Self::VoiceRestore,
        Self::VoiceEnhanceDesign,
        Self::HtDemucs4,
    ];

    /// Photon IPC `algorithm` identifier (`"stem1"` .. `"stem6"`, `"ve"`, `"vehq"`, `"vehq-design"`),
    /// or `None` for non-Photon local ONNX fallbacks.
    pub const fn photon_id(self) -> Option<&'static str> {
        match self {
            Self::Music4Stems => Some("stem1"),
            Self::Music4Ultra => Some("stem5"),
            Self::Voice2Stems => Some("stem2"),
            Self::Cinema4Stems => Some("stem3"),
            Self::DrumSep => Some("stem4"),
            Self::Music6Stems => Some("music-6-stems"),
            Self::VoiceSeparator => Some("stem6"),
            Self::VoiceEnhance => Some("ve"),
            Self::VoiceRestore => Some("vehq"),
            Self::VoiceEnhanceDesign => Some("vehq-design"),
            Self::HtDemucs4 => None,
        }
    }

    /// Resolve an algorithm from a Photon `algorithm` ID string, package ID, or alias.
    pub fn from_id(id: &str) -> Option<Self> {
        match id.trim().to_ascii_lowercase().as_str() {
            "stem1" | "music-4-stems" | "music4" => Some(Self::Music4Stems),
            "stem5" | "music4hq" | "music-4-stems-ultra" | "music4ultra" => {
                Some(Self::Music4Ultra)
            }
            "stem2" | "voice-2-stems" | "voice2" => Some(Self::Voice2Stems),
            "stem3" | "cinema-4-stems" | "cinema4" => Some(Self::Cinema4Stems),
            "stem4" | "drumsep" | "drums" => Some(Self::DrumSep),
            "music-6-stems" | "music6" => Some(Self::Music6Stems),
            "stem6" | "voice-separator" | "voicesep2" => Some(Self::VoiceSeparator),
            "ve" | "voice-enhance" | "voiceenhance" | "indoor" | "outdoor" | "indoor-noisy"
            | "outdoor-traffic" | "outdoor-wind" => Some(Self::VoiceEnhance),
            "vehq" | "voice-restore" => Some(Self::VoiceRestore),
            "vehq-design" | "voice-enhance-hq-design" => Some(Self::VoiceEnhanceDesign),
            "htdemucs" | "htdemucs4" => Some(Self::HtDemucs4),
            _ => None,
        }
    }

    /// Human-readable display label.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Music4Stems => "Music 4 Stems (BS-Roformer)",
            Self::Music4Ultra => "Music - 4 Stems Ultra",
            Self::Voice2Stems => "Voice 2 Stems",
            Self::Cinema4Stems => "Cinema 4 Stems (DX / FX / MX)",
            Self::DrumSep => "Drum Separation (Kick / Snare / Cymbals / Toms)",
            Self::Music6Stems => "Music 6 Stems (Vocals / Drums / Bass / Guitar / Piano / Other)",
            Self::VoiceSeparator => "Voice Separator (Speaker Print)",
            Self::VoiceEnhance => "Voice Enhance",
            Self::VoiceRestore => "Voice Restore (Dialogue Isolate)",
            Self::VoiceEnhanceDesign => "Voice Enhance & Dereverb Designer",
            Self::HtDemucs4 => "HT-Demucs 4 Stems (ONNX / OpenVINO)",
        }
    }

    /// Canonical ordered stem names emitted by this algorithm.
    pub const fn stem_names(self) -> &'static [&'static str] {
        match self {
            Self::Music4Stems | Self::Music4Ultra | Self::HtDemucs4 => {
                &["vocals", "drums", "bass", "other"]
            }
            Self::Voice2Stems => &["voice", "instrumental"],
            Self::Cinema4Stems => &["dialogue", "effects", "music", "other"],
            Self::DrumSep => &["kick", "snare", "cymbals", "toms", "other"],
            Self::Music6Stems => &["vocals", "drums", "bass", "guitar", "piano", "other"],
            Self::VoiceSeparator => &["voice", "background"],
            Self::VoiceEnhance | Self::VoiceRestore => &["voice", "noise"],
            Self::VoiceEnhanceDesign => &["voice", "reverb"],
        }
    }

    /// Number of stems declared in the Photon/Combine model catalog for this algorithm.
    pub const fn catalog_stem_count(self) -> usize {
        self.stem_names().len()
    }

    /// True if this algorithm natively emits 4 DJ music stems (`vocals`, `drums`, `bass`, `other`)
    /// or deterministically collapses into them (e.g. `Music6Stems`).
    pub const fn is_four_stem_compatible(self) -> bool {
        matches!(
            self,
            Self::Music4Stems | Self::Music4Ultra | Self::Music6Stems | Self::HtDemucs4
        )
    }

    /// True if the final `"other"` / residual stem can be reconstructed deterministically
    /// by subtracting the active foreground stems from the original mix (`mix - sum(stems)`).
    pub const fn supports_rest_subtraction(self) -> bool {
        matches!(
            self,
            Self::Music4Stems
                | Self::Music4Ultra
                | Self::Voice2Stems
                | Self::Cinema4Stems
                | Self::Music6Stems
                | Self::HtDemucs4
        )
    }

    /// True when the algorithm outputs signed enhancement/dereverb stems designed to be blended
    /// with the dry input (`dry + sum(gain_i * stem_i)`, where gains may be negative down to -1.0).
    pub const fn supports_signed_blend(self) -> bool {
        matches!(
            self,
            Self::VoiceEnhance | Self::VoiceRestore | Self::VoiceEnhanceDesign
        )
    }

    /// Default DSP profile tuned from observed Photon catalog parameters and Combine STFT bounds.
    pub const fn default_profile(self) -> ModelDspProfile {
        ModelDspProfile::for_algorithm(self)
    }
}

/// DSP & STFT windowing profile for a stem model family.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelDspProfile {
    pub algorithm: StemAlgorithm,
    pub sample_rate: u32,
    pub n_fft: usize,
    pub hop_length: usize,
    pub chunk_frames: usize,
    pub overlap_frames: usize,
    pub pad_frames: usize,
    pub q8_prints: bool,
}

impl ModelDspProfile {
    /// Return the default DSP profile for `algorithm`.
    pub const fn for_algorithm(algorithm: StemAlgorithm) -> Self {
        match algorithm {
            // Music 4/6-stem Roformer models operate natively at 44.1 kHz for lossless DJ stem alignment.
            StemAlgorithm::Music4Stems
            | StemAlgorithm::Music4Ultra
            | StemAlgorithm::Music6Stems => Self {
                algorithm,
                sample_rate: 44_100,
                n_fft: 2048,
                hop_length: 441,
                chunk_frames: 44_100 * 6,
                overlap_frames: 44_100 / 2,
                pad_frames: 441 * 4,
                q8_prints: false,
            },
            // Voice & cinema models operate at 48 kHz with 10 ms (480-sample) hop.
            StemAlgorithm::Voice2Stems
            | StemAlgorithm::Cinema4Stems
            | StemAlgorithm::DrumSep
            | StemAlgorithm::VoiceEnhance
            | StemAlgorithm::VoiceRestore
            | StemAlgorithm::VoiceEnhanceDesign => Self {
                algorithm,
                sample_rate: 48_000,
                n_fft: 2048,
                hop_length: 480,
                chunk_frames: 48_000 * 6,
                overlap_frames: 48_000 / 2,
                pad_frames: 480 * 4,
                q8_prints: false,
            },
            StemAlgorithm::VoiceSeparator => Self {
                algorithm,
                sample_rate: 48_000,
                n_fft: 2048,
                hop_length: 480,
                chunk_frames: 48_000 * 6,
                overlap_frames: 48_000 / 2,
                pad_frames: 480 * 4,
                q8_prints: true,
            },
            // Legacy HT-Demucs 4-stem profile (matches Combine DECKS `NFFT=4096, HOP=1024, 10% overlap`).
            StemAlgorithm::HtDemucs4 => Self {
                algorithm,
                sample_rate: 44_100,
                n_fft: 4096,
                hop_length: 1024,
                chunk_frames: 44_100 * 8,
                overlap_frames: 4410,
                pad_frames: 4096,
                q8_prints: false,
            },
        }
    }

    /// Nominal stride in frames between consecutive chunk start offsets (`chunk_frames - overlap_frames`).
    pub const fn stride_frames(&self) -> usize {
        let s = self.chunk_frames.saturating_sub(self.overlap_frames);
        if s == 0 { 1 } else { s }
    }
}

/// Generate a complementary cosine (Hann^2 power-preserving / linear-amplitude cosine)
/// fade-in / fade-out pair of length `overlap_len`.
///
/// For every index `i`, `fade_in[i] + fade_out[i] == 1.0`, preserving unity gain on identical signals
/// and avoiding overlap modulation artifacts.
pub fn complementary_cosine_fade(overlap_len: usize) -> (Vec<f32>, Vec<f32>) {
    if overlap_len == 0 {
        return (Vec::new(), Vec::new());
    }
    let mut fade_in = Vec::with_capacity(overlap_len);
    let mut fade_out = Vec::with_capacity(overlap_len);
    let denom = (overlap_len + 1) as f32;
    for i in 0..overlap_len {
        let phase = (i + 1) as f32 / denom;
        let w_in = 0.5 * (1.0 - (PI * phase).cos());
        fade_in.push(w_in);
        fade_out.push(1.0 - w_in);
    }
    (fade_in, fade_out)
}

/// Blend an overlapping chunk `(chunk_start_frame, chunk_samples)` into an interleaved stereo/multi-channel
/// accumulation buffer starting at `out_start_frame`.
///
/// Both `out` and `chunk_samples` are interleaved with `channels` samples per frame.
/// Only the leading `overlap_frames` (when `chunk_start_frame > out_start_frame`) are crossfaded
/// against already-written frames in `out`; trailing frames overwrite smoothly.
pub fn blend_overlap_chunk(
    out: &mut [f32],
    out_start_frame: usize,
    chunk_start_frame: usize,
    chunk_samples: &[f32],
    channels: usize,
    overlap_frames: usize,
) {
    if channels == 0 || chunk_samples.is_empty() || out.is_empty() {
        return;
    }
    let out_frames = out.len() / channels;
    let out_end_frame = out_start_frame.saturating_add(out_frames);
    let chunk_frames = chunk_samples.len() / channels;
    let chunk_end_frame = chunk_start_frame.saturating_add(chunk_frames);

    let copy_start = out_start_frame.max(chunk_start_frame);
    let copy_end = out_end_frame.min(chunk_end_frame);
    if copy_start >= copy_end {
        return;
    }

    let fade_len = if chunk_start_frame > out_start_frame {
        overlap_frames.min(chunk_frames)
    } else {
        0
    };
    let (fade_in, fade_out) = if fade_len > 0 {
        complementary_cosine_fade(fade_len)
    } else {
        (Vec::new(), Vec::new())
    };

    for abs_f in copy_start..copy_end {
        let c_f = abs_f - chunk_start_frame;
        let o_f = abs_f - out_start_frame;
        let c_base = c_f * channels;
        let o_base = o_f * channels;
        if c_f < fade_len {
            let wi = fade_in[c_f];
            let wo = fade_out[c_f];
            for ch in 0..channels {
                out[o_base + ch] = out[o_base + ch] * wo + chunk_samples[c_base + ch] * wi;
            }
        } else {
            out[o_base..o_base + channels]
                .copy_from_slice(&chunk_samples[c_base..c_base + channels]);
        }
    }
}

/// Stitch an ordered sequence of `(chunk_start_frame, interleaved_samples)` chunks into a
/// contiguous buffer spanning `[range_start_frame .. range_start_frame + range_frames)`.
pub fn extract_blended_range(
    chunks: &[(usize, &[f32])],
    range_start_frame: usize,
    range_frames: usize,
    channels: usize,
    overlap_frames: usize,
) -> Vec<f32> {
    let mut out = vec![0.0f32; range_frames.saturating_mul(channels)];
    if channels == 0 || range_frames == 0 {
        return out;
    }
    let mut sorted: Vec<(usize, &[f32])> = chunks.to_vec();
    sorted.sort_by_key(|(start, _)| *start);
    for (start, samples) in sorted {
        blend_overlap_chunk(&mut out, range_start_frame, start, samples, channels, overlap_frames);
    }
    out
}

/// Compute Photon's residual (`"Rest"` / `"Other"`) stem by subtracting active isolated stems
/// from the original mix:
/// `out_rest[i] = mix[i] - sum(s[i] for s in isolated_stems)`.
///
/// This enforces exact null-sum conservation (`sum(isolated_stems) + out_rest == mix`).
pub fn compute_rest_stem(mix: &[f32], isolated_stems: &[&[f32]], out_rest: &mut [f32]) {
    let len = mix
        .len()
        .min(out_rest.len())
        .min(isolated_stems.iter().map(|s| s.len()).min().unwrap_or(usize::MAX));
    for i in 0..len {
        let mut sum = 0.0f32;
        for stem in isolated_stems {
            sum += stem[i];
        }
        out_rest[i] = mix[i] - sum;
    }
}

/// Mix dry signal + signed stem deltas with safety clamping to `[-1.0, 1.0]`:
/// `out[i] = clamp(dry[i] + sum(gains[k] * stems[k][i]), -1.0, 1.0)`.
///
/// Used by `VoiceEnhanceDesign` (`vehq-design`) and signed dereverb where negative gains cancel
/// diffuse tails and positive gains accentuate direct speech/transients.
pub fn mix_signed_stems_clamped(
    dry: &[f32],
    stems: &[&[f32]],
    gains: &[f32],
    out: &mut [f32],
) {
    let active = stems.len().min(gains.len());
    let len = dry
        .len()
        .min(out.len())
        .min(stems[..active].iter().map(|s| s.len()).min().unwrap_or(usize::MAX));
    for i in 0..len {
        let mut acc = dry[i];
        for k in 0..active {
            acc += stems[k][i] * gains[k];
        }
        out[i] = acc.clamp(-1.0, 1.0);
    }
}

/// Downmix 6 Photon `stem5` channels `[Vocals, Drums, Bass, Guitar, Piano, Other]`
/// into 4 standard DJ stems `[Vocals, Drums, Bass, Other]`, summing Guitar + Piano + Other
/// into `Other`.
pub fn collapse_six_stems_to_four(six: [&[f32]; 6]) -> [Vec<f32>; 4] {
    let len = six.iter().map(|s| s.len()).min().unwrap_or(0);
    let vocals = six[0][..len].to_vec();
    let drums = six[1][..len].to_vec();
    let bass = six[2][..len].to_vec();
    let mut other = Vec::with_capacity(len);
    for i in 0..len {
        other.push(six[3][i] + six[4][i] + six[5][i]);
    }
    [vocals, drums, bass, other]
}

/// GGML-compatible `Q8_0` block size (32 scalars per block: 2-byte IEEE f16 scale + 32 x i8 = 34 bytes).
pub const Q8_0_BLOCK_LEN: usize = 32;
pub const Q8_0_BLOCK_BYTES: usize = 34;

/// Pack a slice of `f32` scalars into GGML-compatible `Q8_0` blocks (34 bytes per 32 floats).
/// Trailing partial blocks are zero-padded to 32 elements.
pub fn q8_0_pack(input: &[f32]) -> Vec<u8> {
    if input.is_empty() {
        return Vec::new();
    }
    let blocks = input.len().div_ceil(Q8_0_BLOCK_LEN);
    let mut out = Vec::with_capacity(blocks * Q8_0_BLOCK_BYTES);
    for b in 0..blocks {
        let start = b * Q8_0_BLOCK_LEN;
        let end = (start + Q8_0_BLOCK_LEN).min(input.len());
        let mut amax = 0.0f32;
        for &v in &input[start..end] {
            let av = v.abs();
            if av.is_finite() && av > amax {
                amax = av;
            }
        }
        let scale = amax / 127.0;
        let inv_scale = if scale > 0.0 { 1.0 / scale } else { 0.0 };
        let scale_f16 = f32_to_f16_bits(scale);
        out.extend_from_slice(&scale_f16.to_le_bytes());
        for i in 0..Q8_0_BLOCK_LEN {
            let q = if start + i < end {
                let v = input[start + i];
                if v.is_finite() {
                    (v * inv_scale).round().clamp(-127.0, 127.0) as i8
                } else {
                    0
                }
            } else {
                0
            };
            out.push(q as u8);
        }
    }
    out
}

/// Unpack GGML `Q8_0` blocks back into `f32` scalars, truncated to `expected_len` if provided.
pub fn q8_0_unpack(bytes: &[u8], expected_len: Option<usize>) -> Result<Vec<f32>, &'static str> {
    if !bytes.len().is_multiple_of(Q8_0_BLOCK_BYTES) {
        return Err("Q8_0 byte length must be a multiple of 34 bytes");
    }
    let blocks = bytes.len() / Q8_0_BLOCK_BYTES;
    let mut out = Vec::with_capacity(blocks * Q8_0_BLOCK_LEN);
    for b in 0..blocks {
        let base = b * Q8_0_BLOCK_BYTES;
        let scale_bits = u16::from_le_bytes([bytes[base], bytes[base + 1]]);
        let scale = f16_bits_to_f32(scale_bits);
        for i in 0..Q8_0_BLOCK_LEN {
            let q = bytes[base + 2 + i] as i8;
            out.push(scale * (q as f32));
        }
    }
    if let Some(n) = expected_len {
        out.truncate(n);
    }
    Ok(out)
}

fn f32_to_f16_bits(value: f32) -> u16 {
    let bits = value.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exp = ((bits >> 23) & 0xff) as i32;
    let frac = bits & 0x007f_ffff;
    if exp == 255 {
        return if frac == 0 { sign | 0x7c00 } else { sign | 0x7e00 };
    }
    let half_exp = exp - 127 + 15;
    if half_exp >= 31 {
        return sign | 0x7c00;
    }
    if half_exp <= 0 {
        if half_exp < -10 {
            return sign;
        }
        let mant = (frac | 0x0080_0000) >> (14 - half_exp);
        return sign | (mant as u16);
    }
    sign | ((half_exp as u16) << 10) | ((frac >> 13) as u16)
}

fn f16_bits_to_f32(bits: u16) -> f32 {
    let sign = ((bits & 0x8000) as u32) << 16;
    let exp = ((bits & 0x7c00) >> 10) as u32;
    let frac = (bits & 0x03ff) as u32;
    if exp == 0 {
        if frac == 0 {
            return f32::from_bits(sign);
        }
        let mut m = frac;
        let mut e = 127i32 - 15 + 1;
        while (m & 0x0400) == 0 {
            m <<= 1;
            e -= 1;
        }
        let f32_bits = sign | ((e as u32) << 23) | ((m & 0x03ff) << 13);
        return f32::from_bits(f32_bits);
    }
    if exp == 31 {
        let f32_bits = sign | 0x7f80_0000 | (frac << 13);
        return f32::from_bits(f32_bits);
    }
    let f32_bits = sign | ((exp + 127 - 15) << 23) | (frac << 13);
    f32::from_bits(f32_bits)
}

/// Conditioning preset for post-separation 4-stem de-bleeding (`[Vocals, Drums, Bass, Other]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum DeBleedPreset {
    #[default]
    Off,
    VocalFocus,
    Balanced4Stem,
    InstrumentalClean,
}

impl DeBleedPreset {
    pub const ALL: &'static [Self] = &[
        Self::Off,
        Self::VocalFocus,
        Self::Balanced4Stem,
        Self::InstrumentalClean,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Off => "Off (Bypass)",
            Self::VocalFocus => "Vocal Focus",
            Self::Balanced4Stem => "Balanced 4-Stem",
            Self::InstrumentalClean => "Instrumental Clean",
        }
    }

    /// Return the 4-stem `[Vocals, Drums, Bass, Other]` conditioning parameters for this preset.
    pub const fn stem_params(self) -> [DeBleedParams; 4] {
        match self {
            Self::Off => [DeBleedParams::BYPASS; 4],
            Self::VocalFocus => [
                DeBleedParams {
                    hp_hz: 90.0,
                    lp_hz: 16_000.0,
                    gate_thresh: 0.015,
                    cross_bleed_suppression: 0.45,
                    dereverb_gain: -0.25,
                    gain_db: 1.0,
                },
                DeBleedParams {
                    hp_hz: 30.0,
                    lp_hz: 18_000.0,
                    gate_thresh: 0.01,
                    cross_bleed_suppression: 0.25,
                    dereverb_gain: 0.0,
                    gain_db: -0.5,
                },
                DeBleedParams {
                    hp_hz: 25.0,
                    lp_hz: 500.0,
                    gate_thresh: 0.008,
                    cross_bleed_suppression: 0.30,
                    dereverb_gain: 0.0,
                    gain_db: 0.0,
                },
                DeBleedParams {
                    hp_hz: 100.0,
                    lp_hz: 14_000.0,
                    gate_thresh: 0.012,
                    cross_bleed_suppression: 0.35,
                    dereverb_gain: -0.15,
                    gain_db: -1.0,
                },
            ],
            Self::Balanced4Stem => [
                DeBleedParams {
                    hp_hz: 80.0,
                    lp_hz: 17_000.0,
                    gate_thresh: 0.01,
                    cross_bleed_suppression: 0.30,
                    dereverb_gain: -0.15,
                    gain_db: 0.0,
                },
                DeBleedParams {
                    hp_hz: 28.0,
                    lp_hz: 19_000.0,
                    gate_thresh: 0.008,
                    cross_bleed_suppression: 0.25,
                    dereverb_gain: 0.0,
                    gain_db: 0.0,
                },
                DeBleedParams {
                    hp_hz: 25.0,
                    lp_hz: 450.0,
                    gate_thresh: 0.006,
                    cross_bleed_suppression: 0.35,
                    dereverb_gain: 0.0,
                    gain_db: 0.0,
                },
                DeBleedParams {
                    hp_hz: 85.0,
                    lp_hz: 16_000.0,
                    gate_thresh: 0.01,
                    cross_bleed_suppression: 0.25,
                    dereverb_gain: -0.10,
                    gain_db: 0.0,
                },
            ],
            Self::InstrumentalClean => [
                DeBleedParams {
                    hp_hz: 120.0,
                    lp_hz: 12_000.0,
                    gate_thresh: 0.03,
                    cross_bleed_suppression: 0.70,
                    dereverb_gain: -0.40,
                    gain_db: -6.0,
                },
                DeBleedParams {
                    hp_hz: 28.0,
                    lp_hz: 19_000.0,
                    gate_thresh: 0.01,
                    cross_bleed_suppression: 0.40,
                    dereverb_gain: 0.0,
                    gain_db: 0.5,
                },
                DeBleedParams {
                    hp_hz: 25.0,
                    lp_hz: 420.0,
                    gate_thresh: 0.008,
                    cross_bleed_suppression: 0.45,
                    dereverb_gain: 0.0,
                    gain_db: 0.5,
                },
                DeBleedParams {
                    hp_hz: 70.0,
                    lp_hz: 17_000.0,
                    gate_thresh: 0.01,
                    cross_bleed_suppression: 0.35,
                    dereverb_gain: -0.10,
                    gain_db: 0.0,
                },
            ],
        }
    }

    pub const fn for_stem(self, stem_idx: usize) -> DeBleedParams {
        if stem_idx < 4 {
            self.stem_params()[stem_idx]
        } else {
            DeBleedParams::BYPASS
        }
    }
}

/// Per-stem spectral/dynamic de-bleed and dereverb conditioning parameters.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DeBleedParams {
    /// High-pass cutoff in Hz (`<= 0.0` disables HPF).
    pub hp_hz: f32,
    /// Low-pass cutoff in Hz (`<= 0.0` or `>= 0.49 * sr` disables LPF).
    pub lp_hz: f32,
    /// Soft envelope gate threshold (linear amplitude, `0.0..=1.0`).
    pub gate_thresh: f32,
    /// Cross-stem bleed suppression strength (`0.0..=1.0`).
    pub cross_bleed_suppression: f32,
    /// Signed dereverb / room-tail delta gain (`-1.0..=1.0`).
    pub dereverb_gain: f32,
    /// Post-conditioning output trim gain in dB.
    pub gain_db: f32,
}

impl DeBleedParams {
    pub const BYPASS: Self = Self {
        hp_hz: 0.0,
        lp_hz: 0.0,
        gate_thresh: 0.0,
        cross_bleed_suppression: 0.0,
        dereverb_gain: 0.0,
        gain_db: 0.0,
    };

    #[inline]
    pub fn is_bypass(&self) -> bool {
        self.hp_hz <= 0.0
            && self.lp_hz <= 0.0
            && self.gate_thresh <= 0.0
            && self.cross_bleed_suppression <= 0.0
            && self.dereverb_gain == 0.0
            && self.gain_db == 0.0
    }
}

impl Default for DeBleedParams {
    fn default() -> Self {
        Self::BYPASS
    }
}

/// Pure zero-allocation 4-stem de-bleeder (`[Vocals, Drums, Bass, Other]`) combining
/// `clean_dsp::Biquad` HP/LP filters, soft envelope gating, cross-stem bleed attenuation,
/// and transient-vs-tail dereverb shaping.
#[derive(Debug, Clone)]
pub struct StemDebleeder {
    sample_rate: f32,
    params: [DeBleedParams; 4],
    hp: [Biquad; 4],
    lp: [Biquad; 4],
    hp_active: [bool; 4],
    lp_active: [bool; 4],
    linear_gain: [f32; 4],
    env_fast: [f32; 4],
    env_slow: [f32; 4],
    fast_atk: f32,
    fast_rel: f32,
    slow_atk: f32,
    slow_rel: f32,
}

impl StemDebleeder {
    /// Construct a bypassed `StemDebleeder` at `sample_rate`.
    pub fn new(sample_rate: f32) -> Self {
        Self::with_preset(sample_rate, DeBleedPreset::Off)
    }

    /// Construct a `StemDebleeder` initialized from a `DeBleedPreset`.
    pub fn with_preset(sample_rate: f32, preset: DeBleedPreset) -> Self {
        let sr = sample_rate.max(8_000.0);
        let mut s = Self {
            sample_rate: sr,
            params: preset.stem_params(),
            hp: [Biquad::IDENTITY; 4],
            lp: [Biquad::IDENTITY; 4],
            hp_active: [false; 4],
            lp_active: [false; 4],
            linear_gain: [1.0; 4],
            env_fast: [0.0; 4],
            env_slow: [0.0; 4],
            fast_atk: 0.0,
            fast_rel: 0.0,
            slow_atk: 0.0,
            slow_rel: 0.0,
        };
        s.recompute_coeffs();
        s
    }

    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate.max(8_000.0);
        self.recompute_coeffs();
    }

    pub fn set_preset(&mut self, preset: DeBleedPreset) {
        self.set_params(preset.stem_params());
    }

    pub fn set_params(&mut self, params: [DeBleedParams; 4]) {
        self.params = params;
        self.recompute_coeffs();
    }

    pub fn set_stem_params(&mut self, stem_idx: usize, params: DeBleedParams) {
        if stem_idx < 4 {
            self.params[stem_idx] = params;
            self.recompute_stem_coeffs(stem_idx);
        }
    }

    pub fn params(&self) -> &[DeBleedParams; 4] {
        &self.params
    }

    pub fn reset(&mut self) {
        for i in 0..4 {
            self.hp[i].reset();
            self.lp[i].reset();
            self.env_fast[i] = 0.0;
            self.env_slow[i] = 0.0;
        }
    }

    fn recompute_coeffs(&mut self) {
        let sr = self.sample_rate as f64;
        self.fast_atk = (-1.0 / (0.002 * sr)).exp() as f32;
        self.fast_rel = (-1.0 / (0.060 * sr)).exp() as f32;
        self.slow_atk = (-1.0 / (0.025 * sr)).exp() as f32;
        self.slow_rel = (-1.0 / (0.250 * sr)).exp() as f32;
        for i in 0..4 {
            self.recompute_stem_coeffs(i);
        }
    }

    fn recompute_stem_coeffs(&mut self, i: usize) {
        let sr = self.sample_rate as f64;
        let p = self.params[i];
        if p.hp_hz > 0.0 && (p.hp_hz as f64) < sr * 0.49 {
            self.hp[i].set(Biquad::high_pass(sr, p.hp_hz as f64, 0.7071));
            self.hp_active[i] = true;
        } else {
            self.hp[i].set(Biquad::IDENTITY);
            self.hp_active[i] = false;
        }
        if p.lp_hz > 0.0 && (p.lp_hz as f64) < sr * 0.49 {
            self.lp[i].set(Biquad::low_pass(sr, p.lp_hz as f64, 0.7071));
            self.lp_active[i] = true;
        } else {
            self.lp[i].set(Biquad::IDENTITY);
            self.lp_active[i] = false;
        }
        self.linear_gain[i] = 10.0f32.powf(p.gain_db.clamp(-48.0, 24.0) / 20.0);
    }

    /// Process a single 4-stem mono frame `[Vocals, Drums, Bass, Other]` with zero allocations.
    #[inline]
    pub fn process_four_stem_frame(&mut self, stems: [f32; 4]) -> [f32; 4] {
        if self.params.iter().all(DeBleedParams::is_bypass) {
            return stems;
        }

        let mut filtered = [0.0f32; 4];
        for i in 0..4 {
            let mut x = stems[i] as f64;
            if self.hp_active[i] {
                x = self.hp[i].process(x);
            }
            if self.lp_active[i] {
                x = self.lp[i].process(x);
            }
            let xf = x as f32;
            filtered[i] = xf;

            let mag = xf.abs();
            let cf = if mag > self.env_fast[i] {
                self.fast_atk
            } else {
                self.fast_rel
            };
            self.env_fast[i] = cf * self.env_fast[i] + (1.0 - cf) * mag;

            let cs = if mag > self.env_slow[i] {
                self.slow_atk
            } else {
                self.slow_rel
            };
            self.env_slow[i] = cs * self.env_slow[i] + (1.0 - cs) * mag;
        }

        let mut out = [0.0f32; 4];
        for i in 0..4 {
            let p = self.params[i];
            if p.is_bypass() {
                out[i] = stems[i];
                continue;
            }

            let e_i = self.env_fast[i];
            let mut gain = self.linear_gain[i];

            // Soft smoothstep noise gate.
            if p.gate_thresh > 0.0 {
                let ratio = (e_i / p.gate_thresh).clamp(0.0, 1.0);
                let gate_gain = ratio * ratio * (3.0 - 2.0 * ratio);
                gain *= gate_gain;
            }

            // Cross-stem bleed attenuation against the dominant competing stem.
            let supp = p.cross_bleed_suppression.clamp(0.0, 1.0);
            if supp > 0.0 {
                let mut competing = 0.0f32;
                for j in 0..4 {
                    if j != i {
                        competing = competing.max(self.env_fast[j]);
                    }
                }
                let dominance = e_i / (e_i + competing + 1e-9);
                let bleed_att = 1.0 - supp * (1.0 - dominance) * (1.0 - dominance);
                gain *= bleed_att;
            }

            // Signed dereverb / room-tail shaping.
            let dr = p.dereverb_gain.clamp(-1.0, 1.0);
            if dr != 0.0 {
                let slow = self.env_slow[i];
                let tail_ratio = if slow > e_i {
                    ((slow - e_i) / (slow + 1e-9)).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let tail_gain = if dr < 0.0 {
                    (1.0 + dr * tail_ratio).clamp(0.05, 1.0)
                } else {
                    1.0 + dr * 0.5 * tail_ratio
                };
                gain *= tail_gain;
            }

            out[i] = (filtered[i] * gain).clamp(-1.0, 1.0);
        }
        out
    }

    /// Process 4 mono stem buffers `[Vocals, Drums, Bass, Other]` in-place with zero allocations.
    pub fn process_four_stem_buffer(&mut self, stems: [&mut [f32]; 4]) {
        let len = stems.iter().map(|s| s.len()).min().unwrap_or(0);
        let [v, d, b, o] = stems;
        for i in 0..len {
            let res = self.process_four_stem_frame([v[i], d[i], b[i], o[i]]);
            v[i] = res[0];
            d[i] = res[1];
            b[i] = res[2];
            o[i] = res[3];
        }
    }
}

// -----------------------------------------------------------------------------
// 5-part DrumSep channel mapping & VoiceEnhance live processor
// -----------------------------------------------------------------------------

/// Collapse 5-part DrumSep channels `[Kick, Snare, Cymbals, Toms, Other]` into
/// 4 DJ performance stem lanes `[Kick, Snare, Cymbals, Toms+Other]` for a single frame.
#[inline]
pub fn collapse_drum_sep_frame_to_four_lanes(five: [f32; 5]) -> [f32; 4] {
    [
        five[DrumSepChannel::Kick.index()],
        five[DrumSepChannel::Snare.index()],
        five[DrumSepChannel::Cymbals.index()],
        five[DrumSepChannel::Toms.index()] + five[DrumSepChannel::Other.index()],
    ]
}

/// Collapse 5-part DrumSep buffers `[Kick, Snare, Cymbals, Toms, Other]` into
/// 4 DJ performance stem lane buffers `[Kick, Snare, Cymbals, Toms+Other]`.
pub fn collapse_drum_sep_to_four_lanes(five: [&[f32]; 5]) -> [Vec<f32>; 4] {
    let len = five.iter().map(|s| s.len()).min().unwrap_or(0);
    let kick = five[0][..len].to_vec();
    let snare = five[1][..len].to_vec();
    let cymbals = five[2][..len].to_vec();
    let mut toms_other = Vec::with_capacity(len);
    for i in 0..len {
        toms_other.push(five[3][i] + five[4][i]);
    }
    [kick, snare, cymbals, toms_other]
}

/// Mix a single 5-part DrumSep frame `[Kick, Snare, Cymbals, Toms, Other]` using `mix`.
#[inline]
pub fn mix_drum_sep_frame(stems: [f32; 5], mix: &DrumSepMix) -> f32 {
    let g = mix.effective_gains();
    stems[0] * g[0] + stems[1] * g[1] + stems[2] * g[2] + stems[3] * g[3] + stems[4] * g[4]
}

/// Mix 5-part DrumSep buffers `[Kick, Snare, Cymbals, Toms, Other]` into `out` with zero allocations.
pub fn mix_drum_sep_buffer(stems: [&[f32]; 5], mix: &DrumSepMix, out: &mut [f32]) {
    let len = out
        .len()
        .min(stems.iter().map(|s| s.len()).min().unwrap_or(0));
    let g = mix.effective_gains();
    for i in 0..len {
        out[i] = stems[0][i] * g[0]
            + stems[1][i] * g[1]
            + stems[2][i] * g[2]
            + stems[3][i] * g[3]
            + stems[4][i] * g[4];
    }
}

/// Pure-DSP zero-allocation live `VoiceEnhance` processor for talkback mics and dialogue stems.
#[derive(Debug, Clone)]
pub struct VoiceEnhanceProcessor {
    sample_rate: f32,
    config: VoiceEnhanceConfig,
    hpf: Biquad,
    voice_gain_lin: f32,
    env_voice: f32,
    env_noise: f32,
    atk: f32,
    rel: f32,
}

impl VoiceEnhanceProcessor {
    pub fn new(sample_rate: f32, config: VoiceEnhanceConfig) -> Self {
        let mut p = Self {
            sample_rate: sample_rate.max(8_000.0),
            config,
            hpf: Biquad::IDENTITY,
            voice_gain_lin: 1.0,
            env_voice: 0.0,
            env_noise: 0.0,
            atk: 0.0,
            rel: 0.0,
        };
        p.recompute();
        p
    }

    pub fn with_preset(sample_rate: f32, preset: VoiceEnhancePreset) -> Self {
        Self::new(sample_rate, preset.default_config())
    }

    pub fn set_config(&mut self, config: VoiceEnhanceConfig) {
        self.config = config;
        self.recompute();
    }

    pub fn config(&self) -> &VoiceEnhanceConfig {
        &self.config
    }

    pub fn reset(&mut self) {
        self.hpf.reset();
        self.env_voice = 0.0;
        self.env_noise = 0.0;
    }

    fn recompute(&mut self) {
        let sr = self.sample_rate as f64;
        let hp = (self.config.hpf_hz as f64).clamp(20.0, sr * 0.45);
        self.hpf.set(Biquad::high_pass(sr, hp, 0.7071));
        self.voice_gain_lin = 10.0f32.powf(self.config.voice_gain_db.clamp(-12.0, 12.0) / 20.0);
        self.atk = (-1.0 / (0.003 * sr)).exp() as f32;
        self.rel = (-1.0 / (0.080 * sr)).exp() as f32;
    }

    /// Process dry + separated `(voice_stem, noise_stem)` buffers into `out` without allocating.
    pub fn process_with_stems(
        &mut self,
        dry: &[f32],
        voice_stem: &[f32],
        noise_stem: &[f32],
        out: &mut [f32],
    ) {
        let len = dry
            .len()
            .min(voice_stem.len())
            .min(noise_stem.len())
            .min(out.len());
        if !self.config.enabled || self.config.dry_wet <= 0.0 {
            out[..len].copy_from_slice(&dry[..len]);
            return;
        }
        let wet = self.config.dry_wet.clamp(0.0, 1.0);
        let noise_delta = self.config.noise_suppression.clamp(-1.0, 1.0);
        let dereverb = self.config.dereverb_gain.clamp(-1.0, 1.0);

        for i in 0..len {
            let v_clean = self.hpf.process(voice_stem[i] as f64) as f32;
            let n_sample = noise_stem[i];
            let v_mag = v_clean.abs();
            let n_mag = n_sample.abs();
            let cv = if v_mag > self.env_voice { self.atk } else { self.rel };
            let cn = if n_mag > self.env_noise { self.atk } else { self.rel };
            self.env_voice = cv * self.env_voice + (1.0 - cv) * v_mag;
            self.env_noise = cn * self.env_noise + (1.0 - cn) * n_mag;

            // Voice presence gate + signed noise/dereverb subtraction.
            let snr_gate = self.env_voice / (self.env_voice + self.env_noise * 0.5 + 1e-6);
            let dereverb_scale = if dereverb < 0.0 {
                (1.0 + 0.35 * dereverb * (1.0 - snr_gate)).clamp(0.25, 1.0)
            } else {
                1.0
            };
            let residual_noise = n_sample * (1.0 + noise_delta).max(0.0);
            let enhanced = (v_clean * self.voice_gain_lin * dereverb_scale + residual_noise)
                .clamp(-1.0, 1.0);
            out[i] = (dry[i] * (1.0 - wet) + enhanced * wet).clamp(-1.0, 1.0);
        }
    }

    /// Standalone zero-allocation live talkback mic processor when only dry mic audio is present.
    pub fn process_mono_in_place(&mut self, samples: &mut [f32]) {
        if !self.config.enabled || self.config.dry_wet <= 0.0 {
            return;
        }
        let wet = self.config.dry_wet.clamp(0.0, 1.0);
        let thresh = (-self.config.noise_suppression.clamp(-1.0, 0.0)) * 0.015;
        for s in samples.iter_mut() {
            let dry = *s;
            let hp = self.hpf.process(dry as f64) as f32;
            let mag = hp.abs();
            let c = if mag > self.env_voice { self.atk } else { self.rel };
            self.env_voice = c * self.env_voice + (1.0 - c) * mag;
            let gate = if thresh > 0.0 {
                let r = (self.env_voice / thresh).clamp(0.0, 1.0);
                r * r * (3.0 - 2.0 * r)
            } else {
                1.0
            };
            let enhanced = (hp * gate * self.voice_gain_lin).clamp(-1.0, 1.0);
            *s = (dry * (1.0 - wet) + enhanced * wet).clamp(-1.0, 1.0);
        }
    }
}

// -----------------------------------------------------------------------------
// Rolling lookahead stem streaming & lock-free chunk queue
// -----------------------------------------------------------------------------

/// Configuration for a lock-free rolling lookahead stem deck stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LookaheadStemConfig {
    pub deck: DeckId,
    pub mode: StemMode,
    pub sample_rate: u32,
    pub channels: usize,
    pub chunk_frames: usize,
    pub overlap_frames: usize,
    pub lookahead_frames: usize,
    pub ring_capacity_frames: usize,
    pub queue_depth: usize,
}

impl LookaheadStemConfig {
    pub fn default_for_deck(deck: DeckId, mode: StemMode, sample_rate: u32) -> Self {
        let sr = sample_rate.max(8_000) as usize;
        let chunk_frames = 4096;
        let overlap_frames = 512;
        let lookahead_frames = (sr * 2).max(chunk_frames * 2);
        Self {
            deck,
            mode,
            sample_rate: sample_rate.max(8_000),
            channels: 2,
            chunk_frames,
            overlap_frames,
            lookahead_frames,
            ring_capacity_frames: lookahead_frames + chunk_frames * 2,
            queue_depth: 12,
        }
    }

    #[inline]
    pub fn stride_frames(&self) -> usize {
        self.chunk_frames
            .saturating_sub(self.overlap_frames)
            .max(1)
    }
}

/// Pre-allocated separated stem chunk packet shuttled lock-free between worker and RT thread.
#[derive(Debug, Clone)]
pub struct StemChunkPacket {
    pub descriptor: StemChunkDescriptor,
    max_frames: usize,
    max_channels: usize,
    samples: Vec<f32>,
}

impl StemChunkPacket {
    fn new(deck: DeckId, mode: StemMode, sample_rate: u32, max_frames: usize, channels: usize) -> Self {
        let ch = channels.clamp(1, 2);
        let total = MAX_STEM_CHANNELS * max_frames * ch;
        Self {
            descriptor: StemChunkDescriptor {
                deck,
                generation: 0,
                mode,
                start_frame: 0,
                frame_count: 0,
                overlap_frames: 0,
                stem_count: mode.stem_count() as u8,
                channels: ch as u8,
                sample_rate,
            },
            max_frames,
            max_channels: ch,
            samples: vec![0.0f32; total],
        }
    }

    #[inline]
    pub fn max_frames(&self) -> usize {
        self.max_frames
    }

    #[inline]
    pub fn stem_slice(&self, stem_idx: usize, frames: usize, channels: usize) -> &[f32] {
        let s = stem_idx.min(MAX_STEM_CHANNELS - 1);
        let ch = channels.clamp(1, self.max_channels);
        let f = frames.min(self.max_frames);
        let stride = self.max_frames * self.max_channels;
        let base = s * stride;
        &self.samples[base..base + f * ch]
    }

    #[inline]
    pub fn stem_slice_mut(&mut self, stem_idx: usize, frames: usize, channels: usize) -> &mut [f32] {
        let s = stem_idx.min(MAX_STEM_CHANNELS - 1);
        let ch = channels.clamp(1, self.max_channels);
        let f = frames.min(self.max_frames);
        let stride = self.max_frames * self.max_channels;
        let base = s * stride;
        &mut self.samples[base..base + f * ch]
    }
}

/// Real-time audio-thread side of the rolling lookahead stem queue (zero allocation).
pub struct LookaheadStemRtQueue {
    cfg: LookaheadStemConfig,
    stem_count: usize,
    channels: usize,
    ring_capacity: usize,
    ring_buf: Vec<f32>,
    frame_owner: Vec<u64>,
    fade_in: Vec<f32>,
    fade_out: Vec<f32>,
    req_tx: Producer<LookaheadStemRequest>,
    req_capacity: usize,
    ready_rx: Consumer<StemChunkPacket>,
    recycle_tx: Producer<StemChunkPacket>,
    generation: u64,
    playhead_frame: u64,
    requested_up_to: u64,
    completed_chunks: u64,
    underrun_frames: u64,
    dropped_chunks: u64,
    total_pushed_frames: u64,
    total_popped_frames: u64,
    peak_fill_ratio: f32,
}

/// Non-RT separation worker side of the rolling lookahead stem queue.
pub struct LookaheadStemWorkerQueue {
    cfg: LookaheadStemConfig,
    req_rx: Consumer<LookaheadStemRequest>,
    ready_tx: Producer<StemChunkPacket>,
    recycle_rx: Consumer<StemChunkPacket>,
    free_pool: Vec<StemChunkPacket>,
}

/// Create a paired lock-free RT + worker rolling lookahead stem streaming queue.
pub fn lookahead_stem_channel(
    mut cfg: LookaheadStemConfig,
) -> (LookaheadStemRtQueue, LookaheadStemWorkerQueue) {
    cfg.channels = cfg.channels.clamp(1, 2);
    cfg.chunk_frames = cfg.chunk_frames.max(64);
    cfg.overlap_frames = cfg.overlap_frames.min(cfg.chunk_frames / 2);
    cfg.lookahead_frames = cfg.lookahead_frames.max(cfg.chunk_frames);
    cfg.ring_capacity_frames = cfg
        .ring_capacity_frames
        .max(cfg.lookahead_frames + cfg.chunk_frames);
    cfg.queue_depth = cfg.queue_depth.clamp(4, 64);

    let stem_count = cfg.mode.stem_count().clamp(1, MAX_STEM_CHANNELS);
    let ring_cap = cfg.ring_capacity_frames;
    let ring_len = ring_cap * stem_count * cfg.channels;
    let (fade_in, fade_out) = complementary_cosine_fade(cfg.overlap_frames);

    let ring_q_cap = cfg.queue_depth + 4;
    let (req_tx, req_rx) = RingBuffer::new(ring_q_cap * 2);
    let (ready_tx, ready_rx) = RingBuffer::new(ring_q_cap);
    let (recycle_tx, recycle_rx) = RingBuffer::new(ring_q_cap);

    let mut free_pool = Vec::with_capacity(cfg.queue_depth);
    for _ in 0..cfg.queue_depth {
        free_pool.push(StemChunkPacket::new(
            cfg.deck,
            cfg.mode,
            cfg.sample_rate,
            cfg.chunk_frames,
            cfg.channels,
        ));
    }

    let rt = LookaheadStemRtQueue {
        cfg,
        stem_count,
        channels: cfg.channels,
        ring_capacity: ring_cap,
        ring_buf: vec![0.0f32; ring_len],
        frame_owner: vec![u64::MAX; ring_cap],
        fade_in,
        fade_out,
        req_tx,
        req_capacity: ring_q_cap * 2,
        ready_rx,
        recycle_tx,
        generation: 1,
        playhead_frame: 0,
        requested_up_to: 0,
        completed_chunks: 0,
        underrun_frames: 0,
        dropped_chunks: 0,
        total_pushed_frames: 0,
        total_popped_frames: 0,
        peak_fill_ratio: 0.0,
    };
    let worker = LookaheadStemWorkerQueue {
        cfg,
        req_rx,
        ready_tx,
        recycle_rx,
        free_pool,
    };
    (rt, worker)
}

impl LookaheadStemRtQueue {
    /// Drain completed lookahead chunks into the circular stem buffer and enqueue new
    /// separation requests up to `playhead_frame + lookahead_frames` without blocking or allocating.
    pub fn pump_lookahead(&mut self) {
        while let Ok(pkt) = self.ready_rx.pop() {
            if pkt.descriptor.generation == self.generation {
                self.ingest_packet(&pkt);
                self.completed_chunks = self.completed_chunks.saturating_add(1);
            } else {
                self.dropped_chunks = self.dropped_chunks.saturating_add(1);
            }
            // Return packet to worker pool so RT thread never deallocates Vec memory.
            let _ = self.recycle_tx.push(pkt);
        }

        let target_end = self.playhead_frame.saturating_add(self.cfg.lookahead_frames as u64);
        let stride = self.cfg.stride_frames() as u64;
        while self.requested_up_to < target_end {
            let start = self.requested_up_to;
            let req = LookaheadStemRequest {
                deck: self.cfg.deck,
                generation: self.generation,
                mode: self.cfg.mode,
                start_frame: start,
                frame_count: self.cfg.chunk_frames as u32,
            };
            if self.req_tx.push(req).is_err() {
                break;
            }
            self.requested_up_to = start.saturating_add(stride);
        }

        let fill = self.buffered_frames() as f32 / self.ring_capacity as f32;
        if fill > self.peak_fill_ratio {
            self.peak_fill_ratio = fill;
        }
    }

    fn ingest_packet(&mut self, pkt: &StemChunkPacket) {
        let frames = (pkt.descriptor.frame_count as usize).min(pkt.max_frames);
        let active_stems = (pkt.descriptor.stem_count as usize).min(self.stem_count);
        let active_ch = (pkt.descriptor.channels as usize).min(self.channels);
        let start = pkt.descriptor.start_frame;
        let overlap = (pkt.descriptor.overlap_frames as usize).min(self.fade_in.len());
        let stem_stride = self.ring_capacity * self.channels;

        for f in 0..frames {
            let abs_f = start.saturating_add(f as u64);
            if abs_f < self.playhead_frame {
                continue;
            }
            if abs_f.saturating_sub(self.playhead_frame) >= self.ring_capacity as u64 {
                break;
            }
            let slot = (abs_f as usize) % self.ring_capacity;
            let already_valid = self.frame_owner[slot] == abs_f;
            let do_fade = already_valid && f < overlap;

            for s in 0..active_stems {
                let src = pkt.stem_slice(s, frames, active_ch);
                let src_base = f * active_ch;
                let dst_base = s * stem_stride + slot * self.channels;
                if do_fade {
                    let wi = self.fade_in[f];
                    let wo = self.fade_out[f];
                    for c in 0..active_ch {
                        self.ring_buf[dst_base + c] =
                            self.ring_buf[dst_base + c] * wo + src[src_base + c] * wi;
                    }
                } else {
                    for c in 0..active_ch {
                        self.ring_buf[dst_base + c] = src[src_base + c];
                    }
                }
            }
            self.frame_owner[slot] = abs_f;
            self.total_pushed_frames = self.total_pushed_frames.saturating_add(1);
        }
    }

    /// Invalidate buffered lookahead on seek / needle-drop and re-request from `target_frame`.
    pub fn seek_to(&mut self, target_frame: u64) {
        self.generation = self.generation.saturating_add(1);
        self.playhead_frame = target_frame;
        self.requested_up_to = target_frame;
        self.frame_owner.fill(u64::MAX);
        self.pump_lookahead();
    }

    /// Count contiguous valid frames available starting at `playhead_frame`.
    pub fn buffered_frames(&self) -> usize {
        let mut count = 0usize;
        while count < self.ring_capacity {
            let abs_f = self.playhead_frame.saturating_add(count as u64);
            let slot = (abs_f as usize) % self.ring_capacity;
            if self.frame_owner[slot] == abs_f {
                count += 1;
            } else {
                break;
            }
        }
        count
    }

    /// Read the next `frames` for up to `stem_count` stems into `out_per_stem` (each slice holds
    /// `frames * channels` interleaved samples) and advance `playhead_frame`.
    /// Returns the number of frames backed by valid separated lookahead audio.
    pub fn read_next_stem_frames(
        &mut self,
        stem_count: usize,
        out_per_stem: &mut [&mut [f32]],
    ) -> usize {
        let active_stems = stem_count.min(self.stem_count).min(out_per_stem.len());
        if active_stems == 0 {
            return 0;
        }
        let frames = out_per_stem[..active_stems]
            .iter()
            .map(|s| s.len() / self.channels)
            .min()
            .unwrap_or(0);
        if frames == 0 {
            return 0;
        }

        let stem_stride = self.ring_capacity * self.channels;
        let mut valid_frames = 0usize;
        for f in 0..frames {
            let abs_f = self.playhead_frame;
            let slot = (abs_f as usize) % self.ring_capacity;
            if self.frame_owner[slot] == abs_f {
                for (s, out_s) in out_per_stem[..active_stems].iter_mut().enumerate() {
                    let src_base = s * stem_stride + slot * self.channels;
                    let dst_base = f * self.channels;
                    out_s[dst_base..dst_base + self.channels]
                        .copy_from_slice(&self.ring_buf[src_base..src_base + self.channels]);
                }
                self.frame_owner[slot] = u64::MAX;
                valid_frames += 1;
                self.total_popped_frames = self.total_popped_frames.saturating_add(1);
            } else {
                for out_s in out_per_stem[..active_stems].iter_mut() {
                    let dst_base = f * self.channels;
                    out_s[dst_base..dst_base + self.channels].fill(0.0);
                }
                self.underrun_frames = self.underrun_frames.saturating_add(1);
            }
            self.playhead_frame = self.playhead_frame.saturating_add(1);
        }
        valid_frames
    }

    pub fn status(&self) -> LookaheadStemStatus {
        let buffered = self.buffered_frames() as u32;
        LookaheadStemStatus {
            deck: Some(self.cfg.deck),
            mode: self.cfg.mode,
            generation: self.generation,
            playhead_frame: self.playhead_frame,
            buffered_frames: buffered,
            target_lookahead_frames: self.cfg.lookahead_frames as u32,
            pending_requests: self.req_capacity.saturating_sub(self.req_tx.slots()) as u32,
            completed_chunks: self.completed_chunks,
            underrun_frames: self.underrun_frames,
            dropped_chunks: self.dropped_chunks,
            ready: buffered >= self.cfg.chunk_frames.min(self.ring_capacity) as u32,
        }
    }

    pub fn rt_ring_stats(&self) -> RtRingStats {
        let buffered = self.buffered_frames() as u32;
        let cap = self.ring_capacity as u32;
        RtRingStats {
            capacity: cap,
            available_read: buffered,
            available_write: cap.saturating_sub(buffered),
            peak_fill_ratio: self.peak_fill_ratio,
            underrun_count: self.underrun_frames,
            overrun_count: self.dropped_chunks,
            total_pushed: self.total_pushed_frames,
            total_popped: self.total_popped_frames,
        }
    }
}

impl LookaheadStemWorkerQueue {
    #[inline]
    pub fn config(&self) -> LookaheadStemConfig {
        self.cfg
    }

    #[inline]
    pub fn try_pop_request(&mut self) -> Option<LookaheadStemRequest> {
        self.req_rx.pop().ok()
    }

    /// Reclaim recycled packets from RT and return an available pre-allocated chunk buffer.
    pub fn acquire_packet(&mut self) -> Option<StemChunkPacket> {
        while let Ok(pkt) = self.recycle_rx.pop() {
            self.free_pool.push(pkt);
        }
        self.free_pool.pop()
    }

    pub fn push_completed_packet(&mut self, pkt: StemChunkPacket) -> Result<(), StemChunkPacket> {
        self.ready_tx.push(pkt).map_err(|e| match e {
            rtrb::PushError::Full(v) => v,
        })
    }

    /// Acquire a recycled packet, run `separate_fn(req, pkt)`, and push the result to RT.
    pub fn process_request_with<F>(
        &mut self,
        req: LookaheadStemRequest,
        mut separate_fn: F,
    ) -> bool
    where
        F: FnMut(LookaheadStemRequest, &mut StemChunkPacket),
    {
        let Some(mut pkt) = self.acquire_packet() else {
            return false;
        };
        let frames = (req.frame_count as usize).min(pkt.max_frames);
        pkt.descriptor = StemChunkDescriptor {
            deck: req.deck,
            generation: req.generation,
            mode: req.mode,
            start_frame: req.start_frame,
            frame_count: frames as u32,
            overlap_frames: self.cfg.overlap_frames.min(frames) as u32,
            stem_count: req.mode.stem_count().min(MAX_STEM_CHANNELS) as u8,
            channels: self.cfg.channels as u8,
            sample_rate: self.cfg.sample_rate,
        };
        separate_fn(req, &mut pkt);
        match self.push_completed_packet(pkt) {
            Ok(()) => true,
            Err(returned) => {
                self.free_pool.push(returned);
                false
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn algorithm_roundtrip_and_profiles() {
        for &algo in StemAlgorithm::ALL {
            assert!(!algo.stem_names().is_empty());
            assert_eq!(algo.catalog_stem_count(), algo.stem_names().len());
            let profile = algo.default_profile();
            assert_eq!(profile.algorithm, algo);
            assert!(profile.stride_frames() > 0);
            if let Some(id) = algo.photon_id() {
                assert_eq!(StemAlgorithm::from_id(id), Some(algo));
            }
        }
        assert_eq!(StemAlgorithm::from_id("music4hq"), Some(StemAlgorithm::Music4Ultra));
        assert_eq!(StemAlgorithm::from_id("stem5"), Some(StemAlgorithm::Music4Ultra));
        assert_eq!(StemAlgorithm::Music4Ultra.label(), "Music - 4 Stems Ultra");
        assert_eq!(StemAlgorithm::Music4Ultra.catalog_stem_count(), 4);
        assert!(StemAlgorithm::Music4Ultra.is_four_stem_compatible());
        assert!(StemAlgorithm::Music6Stems.is_four_stem_compatible());
        assert!(!StemAlgorithm::VoiceEnhance.is_four_stem_compatible());
        assert_eq!(StemAlgorithm::from_id("ve"), Some(StemAlgorithm::VoiceEnhance));
        assert_eq!(StemAlgorithm::from_id("indoor"), Some(StemAlgorithm::VoiceEnhance));
        assert!(StemAlgorithm::VoiceEnhance.supports_signed_blend());
        assert!(StemAlgorithm::VoiceEnhanceDesign.supports_signed_blend());
        assert!(StemAlgorithm::Music4Stems.supports_rest_subtraction());
    }

    #[test]
    fn rest_subtraction_preserves_mix_sum() {
        let mix = [0.8f32, -0.4, 0.25, -0.9, 0.1, 0.0];
        let v = [0.2f32, -0.1, 0.05, -0.3, 0.02, 0.0];
        let d = [0.3f32, -0.2, 0.10, -0.1, 0.03, 0.0];
        let b = [0.1f32, -0.05, 0.02, -0.2, 0.01, 0.0];
        let mut rest = [0.0f32; 6];
        compute_rest_stem(&mix, &[&v, &d, &b], &mut rest);
        for i in 0..6 {
            let sum = v[i] + d[i] + b[i] + rest[i];
            assert!((sum - mix[i]).abs() < 1e-6);
        }
    }

    #[test]
    fn overlap_chunk_blending_is_unity_on_identical_constant_signal() {
        let c0 = vec![0.5f32; 200];
        let c1 = vec![0.5f32; 200];
        let stitched = extract_blended_range(&[(0, &c0), (60, &c1)], 0, 160, 2, 40);
        assert_eq!(stitched.len(), 320);
        for &s in &stitched {
            assert!((s - 0.5).abs() < 1e-6, "got {s}");
        }
    }

    #[test]
    fn signed_dereverb_cancels_and_clamps() {
        let dry = [0.6f32, -0.5, 0.9, -0.9];
        let reverb = [0.4f32, -0.3, 0.5, -0.5];
        let mut out = [0.0f32; 4];
        mix_signed_stems_clamped(&dry, &[&reverb], &[-1.0], &mut out);
        assert!((out[0] - 0.2).abs() < 1e-6);
        assert!((out[1] + 0.2).abs() < 1e-6);

        mix_signed_stems_clamped(&dry, &[&reverb], &[1.0], &mut out);
        assert_eq!(out[2], 1.0);
        assert_eq!(out[3], -1.0);
    }

    #[test]
    fn six_stems_collapse_to_four() {
        let s = [
            vec![0.1f32, 0.2],
            vec![0.3f32, 0.4],
            vec![0.5f32, 0.6],
            vec![0.05f32, 0.1],
            vec![0.05f32, 0.2],
            vec![0.1f32, 0.3],
        ];
        let four = collapse_six_stems_to_four([&s[0], &s[1], &s[2], &s[3], &s[4], &s[5]]);
        assert!((four[3][0] - 0.2).abs() < 1e-6);
        assert!((four[3][1] - 0.6).abs() < 1e-6);
    }

    #[test]
    fn q8_0_roundtrip_accuracy() {
        let mut src = Vec::with_capacity(50);
        for i in 0..50 {
            src.push(((i as f32) - 25.0) * 0.04);
        }
        let packed = q8_0_pack(&src);
        assert_eq!(packed.len(), 2 * Q8_0_BLOCK_BYTES);
        let decoded = q8_0_unpack(&packed, Some(src.len())).unwrap();
        assert_eq!(decoded.len(), src.len());
        for (a, b) in src.iter().zip(decoded.iter()) {
            assert!((a - b).abs() < 0.02, "expected {a} ~ {b}");
        }
    }

    #[test]
    fn debleeder_off_preset_is_bit_exact_bypass() {
        let mut db = StemDebleeder::new(48_000.0);
        let input = [0.25f32, -0.5, 0.125, -0.75];
        assert_eq!(db.process_four_stem_frame(input), input);
    }

    #[test]
    fn debleeder_filters_rumble_and_attenuates_cross_bleed() {
        let sr = 48_000.0f32;
        let mut db = StemDebleeder::with_preset(sr, DeBleedPreset::VocalFocus);

        // Drive 30 Hz sub-rumble into vocals (HPF=90 Hz) vs clean 1 kHz vocal tone.
        let mut low_rms = 0.0f32;
        for i in 0..4800 {
            let sub = 0.5 * (2.0 * PI * 30.0 * i as f32 / sr).sin();
            let out = db.process_four_stem_frame([sub, 0.0, 0.0, 0.0]);
            if i >= 2400 {
                low_rms += out[0] * out[0];
            }
        }
        low_rms = (low_rms / 2400.0).sqrt();
        assert!(low_rms < 0.1, "expected 90 Hz HPF to attenuate 30 Hz rumble, got {low_rms}");

        // Now feed loud drums + quiet vocal bleed -> cross-bleed suppression must attenuate vocals.
        db.reset();
        let mut quiet_bleed_rms = 0.0f32;
        for i in 0..4800 {
            let vocal_bleed = 0.01 * (2.0 * PI * 1000.0 * i as f32 / sr).sin();
            let loud_drums = 0.8 * (2.0 * PI * 200.0 * i as f32 / sr).sin();
            let out = db.process_four_stem_frame([vocal_bleed, loud_drums, 0.0, 0.0]);
            if i >= 2400 {
                quiet_bleed_rms += out[0] * out[0];
            }
        }
        quiet_bleed_rms = (quiet_bleed_rms / 2400.0).sqrt();
        assert!(
            quiet_bleed_rms < 0.004,
            "expected cross-bleed + gate to suppress quiet vocal bleed, got {quiet_bleed_rms}"
        );
    }

    #[test]
    fn debleeder_buffer_processing_and_dereverb() {
        let sr = 48_000.0f32;
        let mut db = StemDebleeder::with_preset(sr, DeBleedPreset::InstrumentalClean);
        let n = 4096;
        let mut v = vec![0.0f32; n];
        let mut d = vec![0.0f32; n];
        let mut b = vec![0.0f32; n];
        let mut o = vec![0.0f32; n];
        for i in 0..n {
            // Burst then decaying tail on vocals to exercise dereverb_gain < 0.
            let env = if i < 1024 { 0.8 } else { 0.15 };
            v[i] = env * (2.0 * PI * 800.0 * i as f32 / sr).sin();
            d[i] = 0.5 * (2.0 * PI * 120.0 * i as f32 / sr).sin();
            b[i] = 0.4 * (2.0 * PI * 60.0 * i as f32 / sr).sin();
            o[i] = 0.3 * (2.0 * PI * 440.0 * i as f32 / sr).sin();
        }
        db.process_four_stem_buffer([&mut v, &mut d, &mut b, &mut o]);
        assert!(v.iter().all(|x| x.is_finite() && x.abs() <= 1.0));
        assert!(b.iter().all(|x| x.is_finite() && x.abs() <= 1.0));
    }

    #[test]
    fn drum_sep_five_part_mapping_and_solo_mix() {
        let kick = [0.5f32, 0.25];
        let snare = [0.2f32, 0.3];
        let cymbals = [0.1f32, 0.05];
        let toms = [0.08f32, 0.04];
        let other = [0.02f32, 0.06];

        let four = collapse_drum_sep_to_four_lanes([&kick, &snare, &cymbals, &toms, &other]);
        assert!((four[0][0] - 0.5).abs() < 1e-6);
        assert!((four[1][0] - 0.2).abs() < 1e-6);
        assert!((four[2][0] - 0.1).abs() < 1e-6);
        assert!((four[3][0] - 0.1).abs() < 1e-6); // toms + other

        let mut mix = DrumSepMix::default();
        mix.mutes[DrumSepChannel::Kick.index()] = true;
        let mut out = [0.0f32; 2];
        mix_drum_sep_buffer([&kick, &snare, &cymbals, &toms, &other], &mix, &mut out);
        assert!((out[0] - 0.4).abs() < 1e-6); // snare + cymbals + toms + other
    }

    #[test]
    fn voice_enhance_processor_attenuates_noise_and_rumble() {
        let sr = 48_000.0f32;
        let mut proc = VoiceEnhanceProcessor::with_preset(sr, VoiceEnhancePreset::TalkbackClear);
        let n = 4800;
        let mut dry = vec![0.0f32; n];
        let mut voice = vec![0.0f32; n];
        let mut noise = vec![0.0f32; n];
        let mut out = vec![0.0f32; n];
        for i in 0..n {
            let v = 0.35 * (2.0 * PI * 900.0 * i as f32 / sr).sin();
            let rumble = 0.3 * (2.0 * PI * 35.0 * i as f32 / sr).sin();
            let hiss = 0.2 * (2.0 * PI * 6000.0 * i as f32 / sr).sin();
            voice[i] = v;
            noise[i] = rumble + hiss;
            dry[i] = v + noise[i];
        }
        proc.process_with_stems(&dry, &voice, &noise, &mut out);
        assert!(out.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
        let mut err_out = 0.0f32;
        let mut err_dry = 0.0f32;
        for i in 2400..n {
            err_out += (out[i] - voice[i]).powi(2);
            err_dry += (dry[i] - voice[i]).powi(2);
        }
        assert!(err_out < err_dry, "expected enhanced output closer to clean voice: {err_out} vs {err_dry}");
    }

    #[test]
    fn lookahead_stem_queue_streams_blends_and_recovers_on_seek() {
        let cfg = LookaheadStemConfig {
            deck: DeckId::A,
            mode: StemMode::FourStemMusic,
            sample_rate: 48_000,
            channels: 1,
            chunk_frames: 64,
            overlap_frames: 16,
            lookahead_frames: 128,
            ring_capacity_frames: 256,
            queue_depth: 8,
        };
        let (mut rt, mut worker) = lookahead_stem_channel(cfg);

        // Initial pump emits lookahead requests starting at frame 0.
        rt.pump_lookahead();
        let mut processed = 0usize;
        while let Some(req) = worker.try_pop_request() {
            assert!(worker.process_request_with(req, |r, pkt| {
                for s in 0..4 {
                    let val = (s + 1) as f32 * 0.1;
                    let slice = pkt.stem_slice_mut(s, r.frame_count as usize, 1);
                    slice.fill(val);
                }
            }));
            processed += 1;
        }
        assert!(processed >= 2);

        rt.pump_lookahead();
        let st = rt.status();
        assert!(st.ready);
        assert!(st.buffered_frames >= 64);

        let mut s0 = [0.0f32; 48];
        let mut s1 = [0.0f32; 48];
        let mut s2 = [0.0f32; 48];
        let mut s3 = [0.0f32; 48];
        let valid = rt.read_next_stem_frames(4, &mut [&mut s0, &mut s1, &mut s2, &mut s3]);
        assert_eq!(valid, 48);
        for i in 0..48 {
            assert!((s0[i] - 0.1).abs() < 1e-5);
            assert!((s1[i] - 0.2).abs() < 1e-5);
            assert!((s2[i] - 0.3).abs() < 1e-5);
            assert!((s3[i] - 0.4).abs() < 1e-5);
        }

        // Seek / needle-drop invalidates stale chunks and advances generation.
        rt.seek_to(10_000);
        let st_seek = rt.status();
        assert_eq!(st_seek.playhead_frame, 10_000);
        assert!(!st_seek.ready);

        let mut new_reqs = 0usize;
        while let Some(req) = worker.try_pop_request() {
            assert_eq!(req.generation, st_seek.generation);
            assert!(req.start_frame >= 10_000);
            worker.process_request_with(req, |r, pkt| {
                for s in 0..4 {
                    pkt.stem_slice_mut(s, r.frame_count as usize, 1)
                        .fill((s + 1) as f32 * 0.2);
                }
            });
            new_reqs += 1;
        }
        assert!(new_reqs >= 1);
        rt.pump_lookahead();
        assert!(rt.status().ready);
        let valid_after = rt.read_next_stem_frames(4, &mut [&mut s0, &mut s1, &mut s2, &mut s3]);
        assert_eq!(valid_after, 48);
        assert!((s0[0] - 0.2).abs() < 1e-5);
    }
}
