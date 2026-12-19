//! Pure contract types for live lookahead stem streaming, 5-part DrumSep channel mapping,
//! and VoiceEnhance talkback/dialogue conditioning across `combine-api` and `combine-engine`.
//!
//! Boundary rule: zero dependencies on `egui`, `eframe`, `cpal`, `windows-sys`, `ort`, or `serde`.

use crate::DeckId;

/// Maximum number of stem channels supported by fixed-size API mix/status arrays.
pub const MAX_STEM_CHANNELS: usize = 6;

/// Canonical 4-stem DJ separation channels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FourStemChannel {
    Vocals = 0,
    Drums = 1,
    Bass = 2,
    Other = 3,
}

impl FourStemChannel {
    pub const ALL: [Self; 4] = [Self::Vocals, Self::Drums, Self::Bass, Self::Other];

    #[inline]
    pub const fn index(self) -> usize {
        self as usize
    }

    #[inline]
    pub const fn from_index(idx: usize) -> Option<Self> {
        match idx {
            0 => Some(Self::Vocals),
            1 => Some(Self::Drums),
            2 => Some(Self::Bass),
            3 => Some(Self::Other),
            _ => None,
        }
    }

    #[inline]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Vocals => "Vocals",
            Self::Drums => "Drums",
            Self::Bass => "Bass",
            Self::Other => "Other",
        }
    }
}

/// Canonical 5-part DrumSep channel indices (`kick`, `snare`, `cymbals`, `toms`, `other`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DrumSepChannel {
    Kick = 0,
    Snare = 1,
    Cymbals = 2,
    Toms = 3,
    Other = 4,
}

impl DrumSepChannel {
    pub const ALL: [Self; 5] = [
        Self::Kick,
        Self::Snare,
        Self::Cymbals,
        Self::Toms,
        Self::Other,
    ];

    #[inline]
    pub const fn index(self) -> usize {
        self as usize
    }

    #[inline]
    pub const fn from_index(idx: usize) -> Option<Self> {
        match idx {
            0 => Some(Self::Kick),
            1 => Some(Self::Snare),
            2 => Some(Self::Cymbals),
            3 => Some(Self::Toms),
            4 => Some(Self::Other),
            _ => None,
        }
    }

    #[inline]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Kick => "Kick",
            Self::Snare => "Snare",
            Self::Cymbals => "Cymbals",
            Self::Toms => "Toms",
            Self::Other => "Other",
        }
    }

    /// Map each of the 5 DrumSep parts onto a 4-lane DJ performance layout:
    /// `[0: Kick, 1: Snare, 2: Cymbals, 3: Toms+Other]`.
    #[inline]
    pub const fn four_lane_slot(self) -> usize {
        match self {
            Self::Kick => 0,
            Self::Snare => 1,
            Self::Cymbals => 2,
            Self::Toms | Self::Other => 3,
        }
    }
}

/// Canonical 2-channel VoiceEnhance output layout (`voice`, `noise_or_reverb`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VoiceEnhanceChannel {
    Voice = 0,
    NoiseOrReverb = 1,
}

impl VoiceEnhanceChannel {
    pub const ALL: [Self; 2] = [Self::Voice, Self::NoiseOrReverb];

    #[inline]
    pub const fn index(self) -> usize {
        self as usize
    }
}

/// High-level stem separation mode shared across API boundaries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum StemMode {
    #[default]
    FourStemMusic,
    TwoStemVoice,
    FivePartDrumSep,
    VoiceEnhance,
    SixStemMusic,
}

impl StemMode {
    #[inline]
    pub const fn stem_count(self) -> usize {
        match self {
            Self::FourStemMusic => 4,
            Self::TwoStemVoice | Self::VoiceEnhance => 2,
            Self::FivePartDrumSep => 5,
            Self::SixStemMusic => 6,
        }
    }
}

/// Preset profiles for Photon / Console live VoiceEnhance talkback & dialogue conditioning.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum VoiceEnhancePreset {
    #[default]
    Off,
    TalkbackClear,
    IndoorNoisy,
    OutdoorWind,
    DereverbTight,
}

impl VoiceEnhancePreset {
    pub const ALL: [Self; 5] = [
        Self::Off,
        Self::TalkbackClear,
        Self::IndoorNoisy,
        Self::OutdoorWind,
        Self::DereverbTight,
    ];

    pub const fn default_config(self) -> VoiceEnhanceConfig {
        match self {
            Self::Off => VoiceEnhanceConfig {
                preset: self,
                enabled: false,
                voice_gain_db: 0.0,
                noise_suppression: 0.0,
                dereverb_gain: 0.0,
                dry_wet: 0.0,
                hpf_hz: 20.0,
            },
            Self::TalkbackClear => VoiceEnhanceConfig {
                preset: self,
                enabled: true,
                voice_gain_db: 2.0,
                noise_suppression: -0.65,
                dereverb_gain: -0.40,
                dry_wet: 1.0,
                hpf_hz: 110.0,
            },
            Self::IndoorNoisy => VoiceEnhanceConfig {
                preset: self,
                enabled: true,
                voice_gain_db: 1.5,
                noise_suppression: -0.80,
                dereverb_gain: -0.55,
                dry_wet: 1.0,
                hpf_hz: 100.0,
            },
            Self::OutdoorWind => VoiceEnhanceConfig {
                preset: self,
                enabled: true,
                voice_gain_db: 2.5,
                noise_suppression: -0.85,
                dereverb_gain: -0.25,
                dry_wet: 1.0,
                hpf_hz: 160.0,
            },
            Self::DereverbTight => VoiceEnhanceConfig {
                preset: self,
                enabled: true,
                voice_gain_db: 0.5,
                noise_suppression: -0.35,
                dereverb_gain: -0.85,
                dry_wet: 1.0,
                hpf_hz: 85.0,
            },
        }
    }
}

/// Parameters controlling live VoiceEnhance stem blending & talkback filtering.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VoiceEnhanceConfig {
    pub preset: VoiceEnhancePreset,
    pub enabled: bool,
    /// Post-enhancement voice gain trim in dB (`-12.0..=+12.0`).
    pub voice_gain_db: f32,
    /// Signed noise/bleed delta gain (`-1.0..=1.0`, negative suppresses background noise).
    pub noise_suppression: f32,
    /// Signed dereverb delta gain (`-1.0..=1.0`, negative removes room tail).
    pub dereverb_gain: f32,
    /// Wet mix (`0.0` = dry bypass, `1.0` = full enhanced).
    pub dry_wet: f32,
    /// High-pass filter cutoff in Hz (`20.0..=300.0`).
    pub hpf_hz: f32,
}

impl Default for VoiceEnhanceConfig {
    fn default() -> Self {
        VoiceEnhancePreset::Off.default_config()
    }
}

/// Per-channel gains and mutes for 5-part DrumSep (`[Kick, Snare, Cymbals, Toms, Other]`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DrumSepMix {
    pub gains: [f32; 5],
    pub mutes: [bool; 5],
    pub solo_mask: u8,
}

impl Default for DrumSepMix {
    fn default() -> Self {
        Self {
            gains: [1.0; 5],
            mutes: [false; 5],
            solo_mask: 0,
        }
    }
}

impl DrumSepMix {
    /// Effective linear gain for `channel`, honoring both `mutes` and `solo_mask`.
    #[inline]
    pub fn effective_gain(&self, channel: DrumSepChannel) -> f32 {
        let idx = channel.index();
        if self.mutes[idx] {
            return 0.0;
        }
        if self.solo_mask != 0 && ((self.solo_mask >> idx) & 1) == 0 {
            return 0.0;
        }
        self.gains[idx].clamp(0.0, 4.0)
    }

    /// Return all 5 effective gains in canonical `[Kick, Snare, Cymbals, Toms, Other]` order.
    #[inline]
    pub fn effective_gains(&self) -> [f32; 5] {
        [
            self.effective_gain(DrumSepChannel::Kick),
            self.effective_gain(DrumSepChannel::Snare),
            self.effective_gain(DrumSepChannel::Cymbals),
            self.effective_gain(DrumSepChannel::Toms),
            self.effective_gain(DrumSepChannel::Other),
        ]
    }
}

/// Lookahead separation request pushed lock-free from the audio thread to the stem worker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LookaheadStemRequest {
    pub deck: DeckId,
    pub generation: u64,
    pub mode: StemMode,
    pub start_frame: u64,
    pub frame_count: u32,
}

/// Metadata header attached to a separated lookahead stem chunk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StemChunkDescriptor {
    pub deck: DeckId,
    pub generation: u64,
    pub mode: StemMode,
    pub start_frame: u64,
    pub frame_count: u32,
    pub overlap_frames: u32,
    pub stem_count: u8,
    pub channels: u8,
    pub sample_rate: u32,
}

/// Lock-free telemetry snapshot for a live lookahead stem deck stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LookaheadStemStatus {
    pub deck: Option<DeckId>,
    pub mode: StemMode,
    pub generation: u64,
    pub playhead_frame: u64,
    pub buffered_frames: u32,
    pub target_lookahead_frames: u32,
    pub pending_requests: u32,
    pub completed_chunks: u64,
    pub underrun_frames: u64,
    pub dropped_chunks: u64,
    pub ready: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drum_sep_channels_and_mix_honor_mute_and_solo() {
        assert_eq!(StemMode::FivePartDrumSep.stem_count(), 5);
        assert_eq!(DrumSepChannel::Kick.four_lane_slot(), 0);
        assert_eq!(DrumSepChannel::Toms.four_lane_slot(), 3);
        assert_eq!(DrumSepChannel::Other.four_lane_slot(), 3);

        let mut mix = DrumSepMix::default();
        mix.mutes[DrumSepChannel::Snare.index()] = true;
        assert_eq!(mix.effective_gain(DrumSepChannel::Snare), 0.0);
        assert_eq!(mix.effective_gain(DrumSepChannel::Kick), 1.0);

        // Solo kick + cymbals.
        mix.solo_mask = (1 << DrumSepChannel::Kick.index()) | (1 << DrumSepChannel::Cymbals.index());
        assert_eq!(mix.effective_gains(), [1.0, 0.0, 1.0, 0.0, 0.0]);
    }

    #[test]
    fn voice_enhance_presets_have_expected_bounds() {
        for preset in VoiceEnhancePreset::ALL {
            let cfg = preset.default_config();
            assert_eq!(cfg.preset, preset);
            assert!(cfg.noise_suppression >= -1.0 && cfg.noise_suppression <= 1.0);
            assert!(cfg.dereverb_gain >= -1.0 && cfg.dereverb_gain <= 1.0);
            assert!(cfg.dry_wet >= 0.0 && cfg.dry_wet <= 1.0);
        }
        assert!(!VoiceEnhancePreset::Off.default_config().enabled);
        assert!(VoiceEnhancePreset::TalkbackClear.default_config().enabled);
    }
}
