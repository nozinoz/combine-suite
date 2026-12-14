//! Pure-DSP stem separation helpers, overlap-add chunk blending, residual ("Rest")
//! reconstruction, signed dereverb/enhance mixing, 6->4 DJ stem downmix, and
//! compact Q8_0 embedding packing.
//!
//! Boundary rule: zero `egui`, `eframe`, `cpal`, `windows-sys`, `ort`, or `cfg(windows)`.

use std::f32::consts::PI;

/// Supported stem separation and voice enhancement algorithms across Combine Engine,
/// Combine Crate, Combine DECKS, and the authorized BorisFX/iZotope Photon runtime.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StemAlgorithm {
    /// 4-stem music separation (`vocals`, `drums`, `bass`, `other`) — Photon `stem1`.
    Music4Stems,
    /// 2-stem voice separation (`voice`, `instrumental`) — Photon `stem2`.
    Voice2Stems,
    /// 4-stem cinema separation (`dialogue`, `effects`, `music`, `other`) — Photon `stem3`.
    Cinema4Stems,
    /// Drum component separation (`kick`, `snare`, `cymbals`, `toms`, `other`) — Photon `stem4`.
    DrumSep,
    /// 6-stem music separation (`vocals`, `drums`, `bass`, `guitar`, `piano`, `other`) — Photon `stem5`.
    Music6Stems,
    /// Speaker-conditional voice isolation (`target_voice`, `background`) — Photon `stem6`.
    VoiceSeparator,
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
        Self::Music6Stems,
        Self::Voice2Stems,
        Self::Cinema4Stems,
        Self::DrumSep,
        Self::VoiceSeparator,
        Self::VoiceRestore,
        Self::VoiceEnhanceDesign,
        Self::HtDemucs4,
    ];

    /// Photon IPC `algorithm` identifier (`"stem1"` .. `"stem6"`, `"vehq"`, `"vehq-design"`),
    /// or `None` for non-Photon local ONNX fallbacks.
    pub const fn photon_id(self) -> Option<&'static str> {
        match self {
            Self::Music4Stems => Some("stem1"),
            Self::Voice2Stems => Some("stem2"),
            Self::Cinema4Stems => Some("stem3"),
            Self::DrumSep => Some("stem4"),
            Self::Music6Stems => Some("stem5"),
            Self::VoiceSeparator => Some("stem6"),
            Self::VoiceRestore => Some("vehq"),
            Self::VoiceEnhanceDesign => Some("vehq-design"),
            Self::HtDemucs4 => None,
        }
    }

    /// Resolve an algorithm from a Photon `algorithm` ID string or alias.
    pub fn from_id(id: &str) -> Option<Self> {
        match id.trim().to_ascii_lowercase().as_str() {
            "stem1" | "music-4-stems" | "music4" => Some(Self::Music4Stems),
            "stem2" | "voice-2-stems" | "voice2" => Some(Self::Voice2Stems),
            "stem3" | "cinema-4-stems" | "cinema4" => Some(Self::Cinema4Stems),
            "stem4" | "drumsep" | "drums" => Some(Self::DrumSep),
            "stem5" | "music-6-stems" | "music6" => Some(Self::Music6Stems),
            "stem6" | "voice-separator" | "voicesep2" => Some(Self::VoiceSeparator),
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
            Self::Voice2Stems => "Voice 2 Stems",
            Self::Cinema4Stems => "Cinema 4 Stems (DX / FX / MX)",
            Self::DrumSep => "Drum Separation (Kick / Snare / Cymbals / Toms)",
            Self::Music6Stems => "Music 6 Stems (Vocals / Drums / Bass / Guitar / Piano / Other)",
            Self::VoiceSeparator => "Voice Separator (Speaker Print)",
            Self::VoiceRestore => "Voice Restore (Dialogue Isolate)",
            Self::VoiceEnhanceDesign => "Voice Enhance & Dereverb Designer",
            Self::HtDemucs4 => "HT-Demucs 4 Stems (ONNX / OpenVINO)",
        }
    }

    /// Canonical ordered stem names emitted by this algorithm.
    pub const fn stem_names(self) -> &'static [&'static str] {
        match self {
            Self::Music4Stems | Self::HtDemucs4 => &["vocals", "drums", "bass", "other"],
            Self::Voice2Stems => &["voice", "instrumental"],
            Self::Cinema4Stems => &["dialogue", "effects", "music", "other"],
            Self::DrumSep => &["kick", "snare", "cymbals", "toms", "other"],
            Self::Music6Stems => &["vocals", "drums", "bass", "guitar", "piano", "other"],
            Self::VoiceSeparator => &["voice", "background"],
            Self::VoiceRestore => &["voice", "noise"],
            Self::VoiceEnhanceDesign => &["voice", "reverb"],
        }
    }

    /// True if the final `"other"` / residual stem can be reconstructed deterministically
    /// by subtracting the active foreground stems from the original mix (`mix - sum(stems)`).
    pub const fn supports_rest_subtraction(self) -> bool {
        matches!(
            self,
            Self::Music4Stems
                | Self::Voice2Stems
                | Self::Cinema4Stems
                | Self::Music6Stems
                | Self::HtDemucs4
        )
    }

    /// True when the algorithm outputs signed enhancement/dereverb stems designed to be blended
    /// with the dry input (`dry + sum(gain_i * stem_i)`, where gains may be negative down to -1.0).
    pub const fn supports_signed_blend(self) -> bool {
        matches!(self, Self::VoiceRestore | Self::VoiceEnhanceDesign)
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
            StemAlgorithm::Music4Stems | StemAlgorithm::Music6Stems => Self {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn algorithm_roundtrip_and_profiles() {
        for &algo in StemAlgorithm::ALL {
            assert!(!algo.stem_names().is_empty());
            let profile = algo.default_profile();
            assert_eq!(profile.algorithm, algo);
            assert!(profile.stride_frames() > 0);
            if let Some(id) = algo.photon_id() {
                assert_eq!(StemAlgorithm::from_id(id), Some(algo));
            }
        }
        assert_eq!(StemAlgorithm::VoiceEnhanceDesign.supports_signed_blend(), true);
        assert_eq!(StemAlgorithm::Music4Stems.supports_rest_subtraction(), true);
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
}
