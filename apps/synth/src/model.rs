//! Transactional data model for Combine:Forage:
//! Hierarchy: `Project` -> `Song` (Scenes & Arranger Sections) -> `Group` (`A1..H1`)
//! -> `16 Sounds` -> `InsertSlot` chain (`Generator` / `FX`),
//! plus `NoteEvent`, modulation automation lanes, `Undo/Redo` transaction log,
//! non-destructive sample editing/slicing/zones, MIDI export, and `BrowserState`.

use crate::dsp::Waveform;
use crate::engines_dsp::{AudioLoopParams, BassSynthParams, DrumSynthKind, DrumSynthParams};
use crate::fx_dsp::{
    hz_to_log_norm, log_norm_to_hz, BeatDelayParams, BeatDivision, ChorusParams, CompressorParams,
    DistortionParams, EqParams, FilterMode, FilterParams, FlangerParams, FreqShifterParams,
    LimiterParams, LoFiParams, PerformFxMode, PerformFxParams, PhaserParams, ReflexParams,
    SaturatorParams, TransientDesignerParams,
};
use crate::groovebox::PadVoiceKind;
use crate::sample_bank::{
    compute_grid_slices, detect_transient_slices, fade_in_buffer, fade_out_buffer,
    is_supported_audio_path, normalize_buffer, reverse_buffer, silence_range, trim_buffer,
    SampleBank, SampleBuffer, SampleEditStack, ZoneEntry, ZoneMap,
};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub const MAX_GROUPS: usize = 8;
pub const SOUNDS_PER_GROUP: usize = 16;

fn default_one_f32() -> f32 {
    1.0
}

#[inline]
fn norm_to_lin(norm: f32, min: f32, max: f32) -> f32 {
    let n = norm.clamp(0.0, 1.0);
    min + n * (max - min)
}

#[inline]
fn lin_to_norm(val: f32, min: f32, max: f32) -> f32 {
    if (max - min).abs() < 1e-9 {
        0.0
    } else {
        ((val - min) / (max - min)).clamp(0.0, 1.0)
    }
}

#[inline]
fn step_index_to_norm(idx: usize, count: usize) -> f32 {
    if count <= 1 {
        0.0
    } else {
        (idx.min(count - 1) as f32 / (count - 1) as f32).clamp(0.0, 1.0)
    }
}

#[inline]
fn norm_to_step_index(norm: f32, count: usize) -> usize {
    if count <= 1 {
        0
    } else {
        (norm.clamp(0.0, 1.0) * (count - 1) as f32).round() as usize
    }
}

// ---------------------------------------------------------------------------
// Insert Slots, Catalog & Uniform Parameter Introspection
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SlotCatalogEntry {
    pub key: &'static str,
    pub label: &'static str,
    pub is_fx: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SlotParamDesc {
    pub index: usize,
    pub name: &'static str,
    pub section: &'static str,
    pub value_norm: f32,
    pub default_norm: f32,
    pub value_text: String,
    pub bipolar: bool,
    pub is_toggle: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum SlotPlugin {
    Sampler {
        voice: PadVoiceKind,
        tune_semi: f32,
        decay: f32,
        cutoff_hz: f32,
        #[serde(default)]
        sample_path: Option<PathBuf>,
    },
    PolySynth {
        waveform_idx: usize,
        cutoff_hz: f32,
        resonance: f32,
        fm_amount: f32,
    },
    DrumSynth(DrumSynthParams),
    BassSynth(BassSynthParams),
    AudioModule(AudioLoopParams),
    FreqShifter(FreqShifterParams),
    Reflex(ReflexParams),
    Eq(EqParams),
    Compressor(CompressorParams),
    Limiter(LimiterParams),
    TransientDesigner(TransientDesignerParams),
    Filter(FilterParams),
    Chorus(ChorusParams),
    Flanger(FlangerParams),
    Phaser(PhaserParams),
    BeatDelay(BeatDelayParams),
    Saturator(SaturatorParams),
    LoFi(LoFiParams),
    Distortion(DistortionParams),
    PerformFx(PerformFxParams),
}

const GENERATOR_CATALOG: [SlotCatalogEntry; 5] = [
    SlotCatalogEntry {
        key: "sampler",
        label: "Sampler",
        is_fx: false,
    },
    SlotCatalogEntry {
        key: "polysynth",
        label: "PolySynth",
        is_fx: false,
    },
    SlotCatalogEntry {
        key: "drumsynth",
        label: "Drum Synth",
        is_fx: false,
    },
    SlotCatalogEntry {
        key: "basssynth",
        label: "Bass Synth",
        is_fx: false,
    },
    SlotCatalogEntry {
        key: "audiomodule",
        label: "Audio",
        is_fx: false,
    },
];

const FX_CATALOG: [SlotCatalogEntry; 15] = [
    SlotCatalogEntry {
        key: "freq_shifter",
        label: "Freq Shifter",
        is_fx: true,
    },
    SlotCatalogEntry {
        key: "reflex",
        label: "Reflex",
        is_fx: true,
    },
    SlotCatalogEntry {
        key: "eq",
        label: "EQ",
        is_fx: true,
    },
    SlotCatalogEntry {
        key: "compressor",
        label: "Compressor",
        is_fx: true,
    },
    SlotCatalogEntry {
        key: "limiter",
        label: "Limiter",
        is_fx: true,
    },
    SlotCatalogEntry {
        key: "transient_designer",
        label: "Transient",
        is_fx: true,
    },
    SlotCatalogEntry {
        key: "filter",
        label: "Filter",
        is_fx: true,
    },
    SlotCatalogEntry {
        key: "chorus",
        label: "Chorus",
        is_fx: true,
    },
    SlotCatalogEntry {
        key: "flanger",
        label: "Flanger",
        is_fx: true,
    },
    SlotCatalogEntry {
        key: "phaser",
        label: "Phaser",
        is_fx: true,
    },
    SlotCatalogEntry {
        key: "beat_delay",
        label: "Beat Delay",
        is_fx: true,
    },
    SlotCatalogEntry {
        key: "saturator",
        label: "Saturator",
        is_fx: true,
    },
    SlotCatalogEntry {
        key: "lofi",
        label: "Lo-Fi",
        is_fx: true,
    },
    SlotCatalogEntry {
        key: "distortion",
        label: "Distortion",
        is_fx: true,
    },
    SlotCatalogEntry {
        key: "perform_fx",
        label: "Perform FX",
        is_fx: true,
    },
];

fn beat_division_label(div: BeatDivision) -> &'static str {
    match div {
        BeatDivision::Sixteenth => "1/16",
        BeatDivision::DottedSixteenth => "1/16D",
        BeatDivision::TripletEighth => "1/8T",
        BeatDivision::Eighth => "1/8",
        BeatDivision::DottedEighth => "1/8D",
        BeatDivision::TripletQuarter => "1/4T",
        BeatDivision::Quarter => "1/4",
        BeatDivision::DottedQuarter => "1/4D",
        BeatDivision::Half => "1/2",
    }
}

const ALL_BEAT_DIVISIONS: [BeatDivision; 9] = [
    BeatDivision::Sixteenth,
    BeatDivision::DottedSixteenth,
    BeatDivision::TripletEighth,
    BeatDivision::Eighth,
    BeatDivision::DottedEighth,
    BeatDivision::TripletQuarter,
    BeatDivision::Quarter,
    BeatDivision::DottedQuarter,
    BeatDivision::Half,
];

impl SlotPlugin {
    pub fn catalog_generators() -> &'static [SlotCatalogEntry] {
        &GENERATOR_CATALOG
    }

    pub fn catalog_fx() -> &'static [SlotCatalogEntry] {
        &FX_CATALOG
    }

    pub fn default_for_key(key: &str) -> Option<Self> {
        let norm: String = key
            .trim()
            .to_ascii_lowercase()
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .collect();
        match norm.as_str() {
            "sampler" => Some(Self::default_sampler(PadVoiceKind::Kick, None)),
            "polysynth" => Some(Self::PolySynth {
                waveform_idx: 1,
                cutoff_hz: 2_400.0,
                resonance: 0.25,
                fm_amount: 0.15,
            }),
            "drumsynth" | "drumsynthkick" => Some(Self::DrumSynth(DrumSynthParams::kick())),
            "drumsynthsnare" => Some(Self::DrumSynth(DrumSynthParams::snare())),
            "drumsynthhihat" => Some(Self::DrumSynth(DrumSynthParams::hihat())),
            "drumsynthtom" => Some(Self::DrumSynth(DrumSynthParams::tom())),
            "drumsynthperc" => Some(Self::DrumSynth(DrumSynthParams::perc())),
            "drumsynthcymbal" => Some(Self::DrumSynth(DrumSynthParams::cymbal())),
            "basssynth" => Some(Self::BassSynth(BassSynthParams::default())),
            "audiomodule" | "audio" | "audioloop" => {
                Some(Self::AudioModule(AudioLoopParams::default()))
            }
            "freqshifter" => Some(Self::FreqShifter(FreqShifterParams::default())),
            "reflex" => Some(Self::Reflex(ReflexParams::default())),
            "eq" => Some(Self::Eq(EqParams::default())),
            "compressor" | "comp" => Some(Self::Compressor(CompressorParams::default())),
            "limiter" | "lim" => Some(Self::Limiter(LimiterParams::default())),
            "transientdesigner" | "transient" => {
                Some(Self::TransientDesigner(TransientDesignerParams::default()))
            }
            "filter" => Some(Self::Filter(FilterParams::default())),
            "chorus" => Some(Self::Chorus(ChorusParams::default())),
            "flanger" => Some(Self::Flanger(FlangerParams::default())),
            "phaser" => Some(Self::Phaser(PhaserParams::default())),
            "beatdelay" | "delay" => Some(Self::BeatDelay(BeatDelayParams::default())),
            "saturator" | "sat" => Some(Self::Saturator(SaturatorParams::default())),
            "lofi" => Some(Self::LoFi(LoFiParams::default())),
            "distortion" | "dist" => Some(Self::Distortion(DistortionParams::default())),
            "performfx" => Some(Self::PerformFx(PerformFxParams::default())),
            _ => None,
        }
    }

    pub fn short_name(&self) -> &'static str {
        match self {
            Self::Sampler { .. } => "Sampler",
            Self::PolySynth { .. } => "PolySynth",
            Self::DrumSynth(_) => "Drum Synth",
            Self::BassSynth(_) => "Bass Synth",
            Self::AudioModule(_) => "Audio",
            Self::FreqShifter(_) => "Freq Shifter",
            Self::Reflex(_) => "Reflex",
            Self::Eq(_) => "EQ",
            Self::Compressor(_) => "Compressor",
            Self::Limiter(_) => "Limiter",
            Self::TransientDesigner(_) => "Transient",
            Self::Filter(_) => "Filter",
            Self::Chorus(_) => "Chorus",
            Self::Flanger(_) => "Flanger",
            Self::Phaser(_) => "Phaser",
            Self::BeatDelay(_) => "Beat Delay",
            Self::Saturator(_) => "Saturator",
            Self::LoFi(_) => "Lo-Fi",
            Self::Distortion(_) => "Distortion",
            Self::PerformFx(_) => "Perform FX",
        }
    }

    pub fn title_upper(&self) -> &'static str {
        match self {
            Self::Sampler { .. } => "SAMPLER",
            Self::PolySynth { .. } => "POLYSYNTH",
            Self::DrumSynth(_) => "DRUM SYNTH",
            Self::BassSynth(_) => "BASS SYNTH",
            Self::AudioModule(_) => "AUDIO",
            Self::FreqShifter(_) => "FREQ SHIFTER",
            Self::Reflex(_) => "REFLEX",
            Self::Eq(_) => "EQ",
            Self::Compressor(_) => "COMPRESSOR",
            Self::Limiter(_) => "LIMITER",
            Self::TransientDesigner(_) => "TRANSIENT DESIGNER",
            Self::Filter(_) => "FILTER",
            Self::Chorus(_) => "CHORUS",
            Self::Flanger(_) => "FLANGER",
            Self::Phaser(_) => "PHASER",
            Self::BeatDelay(_) => "BEAT DELAY",
            Self::Saturator(_) => "SATURATOR",
            Self::LoFi(_) => "LO-FI",
            Self::Distortion(_) => "DISTORTION",
            Self::PerformFx(_) => "PERFORM FX",
        }
    }

    pub fn is_fx(&self) -> bool {
        !self.is_generator()
    }

    pub fn is_generator(&self) -> bool {
        matches!(
            self,
            Self::Sampler { .. }
                | Self::PolySynth { .. }
                | Self::DrumSynth(_)
                | Self::BassSynth(_)
                | Self::AudioModule(_)
        )
    }

    pub fn default_sampler(voice: PadVoiceKind, sample_path: Option<PathBuf>) -> Self {
        Self::Sampler {
            voice,
            tune_semi: 0.0,
            decay: 1.0,
            cutoff_hz: 18_000.0,
            sample_path,
        }
    }

    pub fn reset_to_default(&mut self) {
        match self {
            Self::Sampler {
                tune_semi,
                decay,
                cutoff_hz,
                ..
            } => {
                *tune_semi = 0.0;
                *decay = 1.0;
                *cutoff_hz = 18_000.0;
            }
            Self::PolySynth {
                waveform_idx,
                cutoff_hz,
                resonance,
                fm_amount,
            } => {
                *waveform_idx = 1;
                *cutoff_hz = 2_400.0;
                *resonance = 0.25;
                *fm_amount = 0.15;
            }
            Self::DrumSynth(p) => *p = DrumSynthParams::for_kind(p.kind),
            Self::BassSynth(p) => *p = BassSynthParams::default(),
            Self::AudioModule(p) => *p = AudioLoopParams::default(),
            Self::FreqShifter(p) => *p = FreqShifterParams::default(),
            Self::Reflex(p) => *p = ReflexParams::default(),
            Self::Eq(p) => *p = EqParams::default(),
            Self::Compressor(p) => *p = CompressorParams::default(),
            Self::Limiter(p) => *p = LimiterParams::default(),
            Self::TransientDesigner(p) => *p = TransientDesignerParams::default(),
            Self::Filter(p) => *p = FilterParams::default(),
            Self::Chorus(p) => *p = ChorusParams::default(),
            Self::Flanger(p) => *p = FlangerParams::default(),
            Self::Phaser(p) => *p = PhaserParams::default(),
            Self::BeatDelay(p) => *p = BeatDelayParams::default(),
            Self::Saturator(p) => *p = SaturatorParams::default(),
            Self::LoFi(p) => *p = LoFiParams::default(),
            Self::Distortion(p) => *p = DistortionParams::default(),
            Self::PerformFx(p) => *p = PerformFxParams::default(),
        }
    }

    pub fn param_count(&self) -> usize {
        match self {
            Self::Sampler { .. } => 3,
            Self::PolySynth { .. } => 4,
            Self::DrumSynth(_) => 8,
            Self::BassSynth(_) => 10,
            Self::AudioModule(_) => 6,
            Self::FreqShifter(_) => 6,
            Self::Reflex(_) => 4,
            Self::Eq(_) => 11,
            Self::Compressor(_) => 6,
            Self::Limiter(_) => 3,
            Self::TransientDesigner(_) => 3,
            Self::Filter(_) => 4,
            Self::Chorus(_) => 3,
            Self::Flanger(_) => 5,
            Self::Phaser(_) => 7,
            Self::BeatDelay(_) => 5,
            Self::Saturator(_) => 3,
            Self::LoFi(_) => 3,
            Self::Distortion(_) => 4,
            Self::PerformFx(_) => 4,
        }
    }

    pub fn param_page_count(&self, per_page: usize) -> usize {
        let step = per_page.max(1);
        self.param_count().div_ceil(step).max(1)
    }

    pub fn params_page(&self, page: usize, per_page: usize) -> Vec<SlotParamDesc> {
        let step = per_page.max(1);
        let total = self.param_count();
        let page_count = self.param_page_count(step);
        let clamped_page = page.min(page_count - 1);
        let start = clamped_page * step;
        let end = (start + step).min(total);
        (start..end).filter_map(|i| self.param_at(i)).collect()
    }

    pub fn param_at(&self, idx: usize) -> Option<SlotParamDesc> {
        if idx >= self.param_count() {
            return None;
        }
        let desc = match self {
            Self::Sampler {
                tune_semi,
                decay,
                cutoff_hz,
                ..
            } => match idx {
                0 => SlotParamDesc {
                    index: 0,
                    name: "Tune",
                    section: "PITCH",
                    value_norm: lin_to_norm(*tune_semi, -24.0, 24.0),
                    default_norm: 0.5,
                    value_text: format!("{tune_semi:+.1} st"),
                    bipolar: true,
                    is_toggle: false,
                },
                1 => SlotParamDesc {
                    index: 1,
                    name: "Decay",
                    section: "AMP",
                    value_norm: lin_to_norm(*decay, 0.05, 1.0),
                    default_norm: 1.0,
                    value_text: if *decay >= 0.99 {
                        "Full".into()
                    } else {
                        format!("{:.0}%", *decay * 100.0)
                    },
                    bipolar: false,
                    is_toggle: false,
                },
                _ => SlotParamDesc {
                    index: 2,
                    name: "Cutoff",
                    section: "FILTER",
                    value_norm: hz_to_log_norm(*cutoff_hz, 120.0, 20_000.0),
                    default_norm: hz_to_log_norm(18_000.0, 120.0, 20_000.0),
                    value_text: format!("{cutoff_hz:.0} Hz"),
                    bipolar: false,
                    is_toggle: false,
                },
            },
            Self::PolySynth {
                waveform_idx,
                cutoff_hz,
                resonance,
                fm_amount,
            } => match idx {
                0 => {
                    let w = Waveform::ALL[*waveform_idx % Waveform::ALL.len()];
                    SlotParamDesc {
                        index: 0,
                        name: "Wave",
                        section: "OSC",
                        value_norm: step_index_to_norm(
                            *waveform_idx % Waveform::ALL.len(),
                            Waveform::ALL.len(),
                        ),
                        default_norm: step_index_to_norm(1, Waveform::ALL.len()),
                        value_text: w.label().into(),
                        bipolar: false,
                        is_toggle: false,
                    }
                }
                1 => SlotParamDesc {
                    index: 1,
                    name: "Cutoff",
                    section: "FILTER",
                    value_norm: hz_to_log_norm(*cutoff_hz, 80.0, 18_000.0),
                    default_norm: hz_to_log_norm(2_400.0, 80.0, 18_000.0),
                    value_text: format!("{cutoff_hz:.0} Hz"),
                    bipolar: false,
                    is_toggle: false,
                },
                2 => SlotParamDesc {
                    index: 2,
                    name: "Resonance",
                    section: "FILTER",
                    value_norm: resonance.clamp(0.0, 1.0),
                    default_norm: 0.25,
                    value_text: format!("{:.0}%", resonance * 100.0),
                    bipolar: false,
                    is_toggle: false,
                },
                _ => SlotParamDesc {
                    index: 3,
                    name: "FM Amt",
                    section: "OSC",
                    value_norm: fm_amount.clamp(0.0, 1.0),
                    default_norm: 0.15,
                    value_text: format!("{:.0}%", fm_amount * 100.0),
                    bipolar: false,
                    is_toggle: false,
                },
            },
            Self::DrumSynth(p) => {
                let def = DrumSynthParams::for_kind(p.kind);
                match idx {
                    0 => {
                        let k_idx = DrumSynthKind::ALL
                            .iter()
                            .position(|k| *k == p.kind)
                            .unwrap_or(0);
                        SlotParamDesc {
                            index: 0,
                            name: "Engine",
                            section: "ENGINE",
                            value_norm: step_index_to_norm(k_idx, DrumSynthKind::ALL.len()),
                            default_norm: 0.0,
                            value_text: p.kind.label().into(),
                            bipolar: false,
                            is_toggle: false,
                        }
                    }
                    1 => SlotParamDesc {
                        index: 1,
                        name: "Tune",
                        section: "MAIN",
                        value_norm: lin_to_norm(p.tune, -24.0, 24.0),
                        default_norm: 0.5,
                        value_text: format!("{:+.1} st", p.tune),
                        bipolar: true,
                        is_toggle: false,
                    },
                    2 => SlotParamDesc {
                        index: 2,
                        name: "Decay",
                        section: "MAIN",
                        value_norm: p.decay.clamp(0.0, 1.0),
                        default_norm: def.decay,
                        value_text: format!("{:.0}%", p.decay * 100.0),
                        bipolar: false,
                        is_toggle: false,
                    },
                    3 => SlotParamDesc {
                        index: 3,
                        name: "Punch",
                        section: "MAIN",
                        value_norm: p.punch.clamp(0.0, 1.0),
                        default_norm: def.punch,
                        value_text: format!("{:.0}%", p.punch * 100.0),
                        bipolar: false,
                        is_toggle: false,
                    },
                    4 => SlotParamDesc {
                        index: 4,
                        name: "Tone",
                        section: "TONE",
                        value_norm: p.tone.clamp(0.0, 1.0),
                        default_norm: def.tone,
                        value_text: format!("{:.0}%", p.tone * 100.0),
                        bipolar: false,
                        is_toggle: false,
                    },
                    5 => SlotParamDesc {
                        index: 5,
                        name: "Snap",
                        section: "TONE",
                        value_norm: p.snap.clamp(0.0, 1.0),
                        default_norm: def.snap,
                        value_text: format!("{:.0}%", p.snap * 100.0),
                        bipolar: false,
                        is_toggle: false,
                    },
                    6 => SlotParamDesc {
                        index: 6,
                        name: "Drive",
                        section: "OUT",
                        value_norm: p.drive.clamp(0.0, 1.0),
                        default_norm: def.drive,
                        value_text: format!("{:.0}%", p.drive * 100.0),
                        bipolar: false,
                        is_toggle: false,
                    },
                    _ => SlotParamDesc {
                        index: 7,
                        name: "Gain",
                        section: "OUT",
                        value_norm: lin_to_norm(p.gain, 0.0, 2.0),
                        default_norm: lin_to_norm(def.gain, 0.0, 2.0),
                        value_text: format!("{:.0}%", p.gain * 100.0),
                        bipolar: false,
                        is_toggle: false,
                    },
                }
            }
            Self::BassSynth(p) => {
                let def = BassSynthParams::default();
                match idx {
                    0 => SlotParamDesc {
                        index: 0,
                        name: "Sub",
                        section: "OSC",
                        value_norm: lin_to_norm(p.sub_level, 0.0, 1.5),
                        default_norm: lin_to_norm(def.sub_level, 0.0, 1.5),
                        value_text: format!("{:.0}%", p.sub_level * 100.0),
                        bipolar: false,
                        is_toggle: false,
                    },
                    1 => SlotParamDesc {
                        index: 1,
                        name: "Saw",
                        section: "OSC",
                        value_norm: lin_to_norm(p.saw_level, 0.0, 1.5),
                        default_norm: lin_to_norm(def.saw_level, 0.0, 1.5),
                        value_text: format!("{:.0}%", p.saw_level * 100.0),
                        bipolar: false,
                        is_toggle: false,
                    },
                    2 => SlotParamDesc {
                        index: 2,
                        name: "Square",
                        section: "OSC",
                        value_norm: lin_to_norm(p.square_level, 0.0, 1.5),
                        default_norm: lin_to_norm(def.square_level, 0.0, 1.5),
                        value_text: format!("{:.0}%", p.square_level * 100.0),
                        bipolar: false,
                        is_toggle: false,
                    },
                    3 => SlotParamDesc {
                        index: 3,
                        name: "Cutoff",
                        section: "FILTER",
                        value_norm: hz_to_log_norm(p.cutoff_hz, 30.0, 18_000.0),
                        default_norm: hz_to_log_norm(def.cutoff_hz, 30.0, 18_000.0),
                        value_text: format!("{:.0} Hz", p.cutoff_hz),
                        bipolar: false,
                        is_toggle: false,
                    },
                    4 => SlotParamDesc {
                        index: 4,
                        name: "Resonance",
                        section: "FILTER",
                        value_norm: p.resonance.clamp(0.0, 1.0),
                        default_norm: def.resonance,
                        value_text: format!("{:.0}%", p.resonance * 100.0),
                        bipolar: false,
                        is_toggle: false,
                    },
                    5 => SlotParamDesc {
                        index: 5,
                        name: "Env Mod",
                        section: "FILTER",
                        value_norm: p.env_mod.clamp(0.0, 1.0),
                        default_norm: def.env_mod,
                        value_text: format!("{:.0}%", p.env_mod * 100.0),
                        bipolar: false,
                        is_toggle: false,
                    },
                    6 => SlotParamDesc {
                        index: 6,
                        name: "Decay",
                        section: "ENV",
                        value_norm: lin_to_norm(p.decay_s, 0.02, 3.0),
                        default_norm: lin_to_norm(def.decay_s, 0.02, 3.0),
                        value_text: format!("{:.0} ms", p.decay_s * 1000.0),
                        bipolar: false,
                        is_toggle: false,
                    },
                    7 => SlotParamDesc {
                        index: 7,
                        name: "Drive",
                        section: "OUT",
                        value_norm: p.drive.clamp(0.0, 1.0),
                        default_norm: def.drive,
                        value_text: format!("{:.0}%", p.drive * 100.0),
                        bipolar: false,
                        is_toggle: false,
                    },
                    8 => SlotParamDesc {
                        index: 8,
                        name: "Glide",
                        section: "PITCH",
                        value_norm: lin_to_norm(p.glide_s, 0.0, 2.0),
                        default_norm: lin_to_norm(def.glide_s, 0.0, 2.0),
                        value_text: format!("{:.0} ms", p.glide_s * 1000.0),
                        bipolar: false,
                        is_toggle: false,
                    },
                    _ => SlotParamDesc {
                        index: 9,
                        name: "Gain",
                        section: "OUT",
                        value_norm: lin_to_norm(p.gain, 0.0, 2.0),
                        default_norm: lin_to_norm(def.gain, 0.0, 2.0),
                        value_text: format!("{:.0}%", p.gain * 100.0),
                        bipolar: false,
                        is_toggle: false,
                    },
                }
            }
            Self::AudioModule(p) => {
                let def = AudioLoopParams::default();
                match idx {
                    0 => SlotParamDesc {
                        index: 0,
                        name: "Length",
                        section: "SYNC",
                        value_norm: lin_to_norm(p.source_beats, 0.25, 32.0),
                        default_norm: lin_to_norm(def.source_beats, 0.25, 32.0),
                        value_text: format!("{:.2} b", p.source_beats),
                        bipolar: false,
                        is_toggle: false,
                    },
                    1 => SlotParamDesc {
                        index: 1,
                        name: "Pitch",
                        section: "PITCH",
                        value_norm: lin_to_norm(p.pitch_semi, -24.0, 24.0),
                        default_norm: 0.5,
                        value_text: format!("{:+.1} st", p.pitch_semi),
                        bipolar: true,
                        is_toggle: false,
                    },
                    2 => SlotParamDesc {
                        index: 2,
                        name: "Mode",
                        section: "PLAY",
                        value_norm: if p.loop_mode { 1.0 } else { 0.0 },
                        default_norm: 1.0,
                        value_text: if p.loop_mode { "Loop" } else { "Gate" }.into(),
                        bipolar: false,
                        is_toggle: true,
                    },
                    3 => SlotParamDesc {
                        index: 3,
                        name: "Fade",
                        section: "PLAY",
                        value_norm: lin_to_norm(p.fade_ms, 0.5, 500.0),
                        default_norm: lin_to_norm(def.fade_ms, 0.5, 500.0),
                        value_text: format!("{:.1} ms", p.fade_ms),
                        bipolar: false,
                        is_toggle: false,
                    },
                    4 => SlotParamDesc {
                        index: 4,
                        name: "Gain",
                        section: "OUT",
                        value_norm: lin_to_norm(p.gain, 0.0, 2.0),
                        default_norm: lin_to_norm(def.gain, 0.0, 2.0),
                        value_text: format!("{:.0}%", p.gain * 100.0),
                        bipolar: false,
                        is_toggle: false,
                    },
                    _ => SlotParamDesc {
                        index: 5,
                        name: "Reverse",
                        section: "PLAY",
                        value_norm: if p.reverse { 1.0 } else { 0.0 },
                        default_norm: 0.0,
                        value_text: if p.reverse { "On" } else { "Off" }.into(),
                        bipolar: false,
                        is_toggle: true,
                    },
                }
            }
            Self::FreqShifter(p) => {
                let def = FreqShifterParams::default();
                match idx {
                    0 => SlotParamDesc {
                        index: 0,
                        name: "Coarse",
                        section: "SHIFT",
                        value_norm: p.coarse.clamp(0.0, 1.0),
                        default_norm: def.coarse,
                        value_text: format!("{:.2}", p.coarse),
                        bipolar: false,
                        is_toggle: false,
                    },
                    1 => SlotParamDesc {
                        index: 1,
                        name: "Fine",
                        section: "SHIFT",
                        value_norm: p.fine.clamp(0.0, 1.0),
                        default_norm: def.fine,
                        value_text: format!("{:.2}", p.fine),
                        bipolar: false,
                        is_toggle: false,
                    },
                    2 => SlotParamDesc {
                        index: 2,
                        name: "Feedback",
                        section: "FX",
                        value_norm: p.feedback.clamp(0.0, 1.0),
                        default_norm: def.feedback,
                        value_text: format!("{:.0}%", p.feedback * 100.0),
                        bipolar: false,
                        is_toggle: false,
                    },
                    3 => SlotParamDesc {
                        index: 3,
                        name: "Stereo",
                        section: "FX",
                        value_norm: p.stereo.clamp(0.0, 1.0),
                        default_norm: def.stereo,
                        value_text: format!("{:.0}%", p.stereo * 100.0),
                        bipolar: false,
                        is_toggle: false,
                    },
                    4 => SlotParamDesc {
                        index: 4,
                        name: "Mix",
                        section: "OUT",
                        value_norm: p.mix.clamp(0.0, 1.0),
                        default_norm: def.mix,
                        value_text: format!("{:.0}%", p.mix * 100.0),
                        bipolar: false,
                        is_toggle: false,
                    },
                    _ => SlotParamDesc {
                        index: 5,
                        name: "Invert",
                        section: "SHIFT",
                        value_norm: if p.invert { 1.0 } else { 0.0 },
                        default_norm: 1.0,
                        value_text: if p.invert { "On" } else { "Off" }.into(),
                        bipolar: false,
                        is_toggle: true,
                    },
                }
            }
            Self::Reflex(p) => {
                let def = ReflexParams::default();
                match idx {
                    0 => SlotParamDesc {
                        index: 0,
                        name: "Color",
                        section: "REVERB",
                        value_norm: p.color.clamp(0.0, 1.0),
                        default_norm: def.color,
                        value_text: format!("{:.0}%", p.color * 100.0),
                        bipolar: false,
                        is_toggle: false,
                    },
                    1 => SlotParamDesc {
                        index: 1,
                        name: "Smooth",
                        section: "REVERB",
                        value_norm: p.smooth.clamp(0.0, 1.0),
                        default_norm: def.smooth,
                        value_text: format!("{:.0}%", p.smooth * 100.0),
                        bipolar: false,
                        is_toggle: false,
                    },
                    2 => SlotParamDesc {
                        index: 2,
                        name: "Size",
                        section: "REVERB",
                        value_norm: p.size.clamp(0.0, 1.0),
                        default_norm: def.size,
                        value_text: format!("{:.0}%", p.size * 100.0),
                        bipolar: false,
                        is_toggle: false,
                    },
                    _ => SlotParamDesc {
                        index: 3,
                        name: "Mix",
                        section: "OUT",
                        value_norm: p.mix.clamp(0.0, 1.0),
                        default_norm: def.mix,
                        value_text: format!("{:.0}%", p.mix * 100.0),
                        bipolar: false,
                        is_toggle: false,
                    },
                }
            }
            Self::Eq(p) => {
                let def = EqParams::default();
                match idx {
                    0 => SlotParamDesc {
                        index: 0,
                        name: "Gain",
                        section: "MAIN",
                        value_norm: lin_to_norm(p.output_gain_db, -20.0, 20.0),
                        default_norm: 0.5,
                        value_text: format!("{:+.1} dB", p.output_gain_db),
                        bipolar: true,
                        is_toggle: false,
                    },
                    1 => SlotParamDesc {
                        index: 1,
                        name: "Low Gain",
                        section: "LOW",
                        value_norm: lin_to_norm(p.low_gain_db, -20.0, 20.0),
                        default_norm: 0.5,
                        value_text: format!("{:+.1} dB", p.low_gain_db),
                        bipolar: true,
                        is_toggle: false,
                    },
                    2 => SlotParamDesc {
                        index: 2,
                        name: "Low Freq",
                        section: "LOW",
                        value_norm: hz_to_log_norm(p.low_freq_hz, 20.0, 8_000.0),
                        default_norm: hz_to_log_norm(def.low_freq_hz, 20.0, 8_000.0),
                        value_text: format!("{:.0} Hz", p.low_freq_hz),
                        bipolar: false,
                        is_toggle: false,
                    },
                    3 => SlotParamDesc {
                        index: 3,
                        name: "Mid1 Gain",
                        section: "LOW-MID",
                        value_norm: lin_to_norm(p.mid1_gain_db, -20.0, 20.0),
                        default_norm: 0.5,
                        value_text: format!("{:+.1} dB", p.mid1_gain_db),
                        bipolar: true,
                        is_toggle: false,
                    },
                    4 => SlotParamDesc {
                        index: 4,
                        name: "Mid1 Freq",
                        section: "LOW-MID",
                        value_norm: hz_to_log_norm(p.mid1_freq_hz, 40.0, 16_000.0),
                        default_norm: hz_to_log_norm(def.mid1_freq_hz, 40.0, 16_000.0),
                        value_text: format!("{:.0} Hz", p.mid1_freq_hz),
                        bipolar: false,
                        is_toggle: false,
                    },
                    5 => SlotParamDesc {
                        index: 5,
                        name: "Mid1 Width",
                        section: "LOW-MID",
                        value_norm: lin_to_norm(p.mid1_width, 0.1, 4.0),
                        default_norm: lin_to_norm(def.mid1_width, 0.1, 4.0),
                        value_text: format!("{:.2}", p.mid1_width),
                        bipolar: false,
                        is_toggle: false,
                    },
                    6 => SlotParamDesc {
                        index: 6,
                        name: "Mid2 Gain",
                        section: "HIGH-MID",
                        value_norm: lin_to_norm(p.mid2_gain_db, -20.0, 20.0),
                        default_norm: 0.5,
                        value_text: format!("{:+.1} dB", p.mid2_gain_db),
                        bipolar: true,
                        is_toggle: false,
                    },
                    7 => SlotParamDesc {
                        index: 7,
                        name: "Mid2 Freq",
                        section: "HIGH-MID",
                        value_norm: hz_to_log_norm(p.mid2_freq_hz, 40.0, 16_000.0),
                        default_norm: hz_to_log_norm(def.mid2_freq_hz, 40.0, 16_000.0),
                        value_text: format!("{:.0} Hz", p.mid2_freq_hz),
                        bipolar: false,
                        is_toggle: false,
                    },
                    8 => SlotParamDesc {
                        index: 8,
                        name: "Mid2 Width",
                        section: "HIGH-MID",
                        value_norm: lin_to_norm(p.mid2_width, 0.1, 4.0),
                        default_norm: lin_to_norm(def.mid2_width, 0.1, 4.0),
                        value_text: format!("{:.2}", p.mid2_width),
                        bipolar: false,
                        is_toggle: false,
                    },
                    9 => SlotParamDesc {
                        index: 9,
                        name: "High Gain",
                        section: "HIGH",
                        value_norm: lin_to_norm(p.high_gain_db, -20.0, 20.0),
                        default_norm: 0.5,
                        value_text: format!("{:+.1} dB", p.high_gain_db),
                        bipolar: true,
                        is_toggle: false,
                    },
                    _ => SlotParamDesc {
                        index: 10,
                        name: "High Freq",
                        section: "HIGH",
                        value_norm: hz_to_log_norm(p.high_freq_hz, 50.0, 20_000.0),
                        default_norm: hz_to_log_norm(def.high_freq_hz, 50.0, 20_000.0),
                        value_text: format!("{:.0} Hz", p.high_freq_hz),
                        bipolar: false,
                        is_toggle: false,
                    },
                }
            }
            Self::Compressor(p) => {
                let def = CompressorParams::default();
                match idx {
                    0 => SlotParamDesc {
                        index: 0,
                        name: "Threshold",
                        section: "DYN",
                        value_norm: lin_to_norm(p.threshold_db, -60.0, 0.0),
                        default_norm: lin_to_norm(def.threshold_db, -60.0, 0.0),
                        value_text: format!("{:.1} dB", p.threshold_db),
                        bipolar: false,
                        is_toggle: false,
                    },
                    1 => SlotParamDesc {
                        index: 1,
                        name: "Amount",
                        section: "DYN",
                        value_norm: p.amount.clamp(0.0, 1.0),
                        default_norm: def.amount,
                        value_text: format!("{:.0}%", p.amount * 100.0),
                        bipolar: false,
                        is_toggle: false,
                    },
                    2 => SlotParamDesc {
                        index: 2,
                        name: "Attack",
                        section: "ENV",
                        value_norm: lin_to_norm(p.attack_ms, 0.1, 250.0),
                        default_norm: lin_to_norm(def.attack_ms, 0.1, 250.0),
                        value_text: format!("{:.1} ms", p.attack_ms),
                        bipolar: false,
                        is_toggle: false,
                    },
                    3 => SlotParamDesc {
                        index: 3,
                        name: "Release",
                        section: "ENV",
                        value_norm: hz_to_log_norm(p.release_ms, 5.0, 2_000.0),
                        default_norm: hz_to_log_norm(def.release_ms, 5.0, 2_000.0),
                        value_text: format!("{:.0} ms", p.release_ms),
                        bipolar: false,
                        is_toggle: false,
                    },
                    4 => SlotParamDesc {
                        index: 4,
                        name: "Output",
                        section: "OUT",
                        value_norm: lin_to_norm(p.output_db, -24.0, 24.0),
                        default_norm: 0.5,
                        value_text: format!("{:+.1} dB", p.output_db),
                        bipolar: true,
                        is_toggle: false,
                    },
                    _ => SlotParamDesc {
                        index: 5,
                        name: "Mix",
                        section: "OUT",
                        value_norm: p.mix.clamp(0.0, 1.0),
                        default_norm: def.mix,
                        value_text: format!("{:.0}%", p.mix * 100.0),
                        bipolar: false,
                        is_toggle: false,
                    },
                }
            }
            Self::Limiter(p) => {
                let def = LimiterParams::default();
                match idx {
                    0 => SlotParamDesc {
                        index: 0,
                        name: "Ceiling",
                        section: "DYN",
                        value_norm: lin_to_norm(p.ceiling_db, -24.0, 0.0),
                        default_norm: lin_to_norm(def.ceiling_db, -24.0, 0.0),
                        value_text: format!("{:.1} dB", p.ceiling_db),
                        bipolar: false,
                        is_toggle: false,
                    },
                    1 => SlotParamDesc {
                        index: 1,
                        name: "Release",
                        section: "ENV",
                        value_norm: hz_to_log_norm(p.release_ms, 5.0, 2_000.0),
                        default_norm: hz_to_log_norm(def.release_ms, 5.0, 2_000.0),
                        value_text: format!("{:.0} ms", p.release_ms),
                        bipolar: false,
                        is_toggle: false,
                    },
                    _ => SlotParamDesc {
                        index: 2,
                        name: "Gain",
                        section: "IN",
                        value_norm: lin_to_norm(p.gain_db, -24.0, 24.0),
                        default_norm: 0.5,
                        value_text: format!("{:+.1} dB", p.gain_db),
                        bipolar: true,
                        is_toggle: false,
                    },
                }
            }
            Self::TransientDesigner(p) => match idx {
                0 => SlotParamDesc {
                    index: 0,
                    name: "Attack",
                    section: "SHAPE",
                    value_norm: lin_to_norm(p.attack, -1.0, 1.0),
                    default_norm: 0.5,
                    value_text: format!("{:+.0}%", p.attack * 100.0),
                    bipolar: true,
                    is_toggle: false,
                },
                1 => SlotParamDesc {
                    index: 1,
                    name: "Sustain",
                    section: "SHAPE",
                    value_norm: lin_to_norm(p.sustain, -1.0, 1.0),
                    default_norm: 0.5,
                    value_text: format!("{:+.0}%", p.sustain * 100.0),
                    bipolar: true,
                    is_toggle: false,
                },
                _ => SlotParamDesc {
                    index: 2,
                    name: "Output",
                    section: "OUT",
                    value_norm: lin_to_norm(p.output_db, -24.0, 24.0),
                    default_norm: 0.5,
                    value_text: format!("{:+.1} dB", p.output_db),
                    bipolar: true,
                    is_toggle: false,
                },
            },
            Self::Filter(p) => {
                let def = FilterParams::default();
                match idx {
                    0 => {
                        let m_idx = match p.mode {
                            FilterMode::Lp2 => 0,
                            FilterMode::Bp2 => 1,
                            FilterMode::Hp2 => 2,
                        };
                        let lbl = match p.mode {
                            FilterMode::Lp2 => "LP2",
                            FilterMode::Bp2 => "BP2",
                            FilterMode::Hp2 => "HP2",
                        };
                        SlotParamDesc {
                            index: 0,
                            name: "Mode",
                            section: "FILTER",
                            value_norm: step_index_to_norm(m_idx, 3),
                            default_norm: 0.0,
                            value_text: lbl.into(),
                            bipolar: false,
                            is_toggle: false,
                        }
                    }
                    1 => SlotParamDesc {
                        index: 1,
                        name: "Cutoff",
                        section: "FILTER",
                        value_norm: hz_to_log_norm(p.cutoff_hz, 20.0, 20_000.0),
                        default_norm: hz_to_log_norm(def.cutoff_hz, 20.0, 20_000.0),
                        value_text: format!("{:.0} Hz", p.cutoff_hz),
                        bipolar: false,
                        is_toggle: false,
                    },
                    2 => SlotParamDesc {
                        index: 2,
                        name: "Resonance",
                        section: "FILTER",
                        value_norm: p.resonance.clamp(0.0, 1.0),
                        default_norm: def.resonance,
                        value_text: format!("{:.0}%", p.resonance * 100.0),
                        bipolar: false,
                        is_toggle: false,
                    },
                    _ => SlotParamDesc {
                        index: 3,
                        name: "Mix",
                        section: "OUT",
                        value_norm: p.mix.clamp(0.0, 1.0),
                        default_norm: def.mix,
                        value_text: format!("{:.0}%", p.mix * 100.0),
                        bipolar: false,
                        is_toggle: false,
                    },
                }
            }
            Self::Chorus(p) => {
                let def = ChorusParams::default();
                match idx {
                    0 => SlotParamDesc {
                        index: 0,
                        name: "Rate",
                        section: "MOD",
                        value_norm: lin_to_norm(p.rate_hz, 0.05, 10.0),
                        default_norm: lin_to_norm(def.rate_hz, 0.05, 10.0),
                        value_text: format!("{:.2} Hz", p.rate_hz),
                        bipolar: false,
                        is_toggle: false,
                    },
                    1 => SlotParamDesc {
                        index: 1,
                        name: "Amount",
                        section: "MOD",
                        value_norm: p.amount.clamp(0.0, 1.0),
                        default_norm: def.amount,
                        value_text: format!("{:.0}%", p.amount * 100.0),
                        bipolar: false,
                        is_toggle: false,
                    },
                    _ => SlotParamDesc {
                        index: 2,
                        name: "Mix",
                        section: "OUT",
                        value_norm: p.mix.clamp(0.0, 1.0),
                        default_norm: def.mix,
                        value_text: format!("{:.0}%", p.mix * 100.0),
                        bipolar: false,
                        is_toggle: false,
                    },
                }
            }
            Self::Flanger(p) => {
                let def = FlangerParams::default();
                match idx {
                    0 => SlotParamDesc {
                        index: 0,
                        name: "Rate",
                        section: "MOD",
                        value_norm: lin_to_norm(p.rate_hz, 0.02, 10.0),
                        default_norm: lin_to_norm(def.rate_hz, 0.02, 10.0),
                        value_text: format!("{:.2} Hz", p.rate_hz),
                        bipolar: false,
                        is_toggle: false,
                    },
                    1 => SlotParamDesc {
                        index: 1,
                        name: "Depth",
                        section: "MOD",
                        value_norm: p.depth.clamp(0.0, 1.0),
                        default_norm: def.depth,
                        value_text: format!("{:.0}%", p.depth * 100.0),
                        bipolar: false,
                        is_toggle: false,
                    },
                    2 => SlotParamDesc {
                        index: 2,
                        name: "Feedback",
                        section: "FX",
                        value_norm: lin_to_norm(p.feedback, -0.92, 0.92),
                        default_norm: lin_to_norm(def.feedback, -0.92, 0.92),
                        value_text: format!("{:+.0}%", p.feedback * 100.0),
                        bipolar: true,
                        is_toggle: false,
                    },
                    3 => SlotParamDesc {
                        index: 3,
                        name: "Stereo",
                        section: "FX",
                        value_norm: p.stereo.clamp(0.0, 1.0),
                        default_norm: def.stereo,
                        value_text: format!("{:.0}%", p.stereo * 100.0),
                        bipolar: false,
                        is_toggle: false,
                    },
                    _ => SlotParamDesc {
                        index: 4,
                        name: "Mix",
                        section: "OUT",
                        value_norm: p.mix.clamp(0.0, 1.0),
                        default_norm: def.mix,
                        value_text: format!("{:.0}%", p.mix * 100.0),
                        bipolar: false,
                        is_toggle: false,
                    },
                }
            }
            Self::Phaser(p) => {
                let def = PhaserParams::default();
                match idx {
                    0 => SlotParamDesc {
                        index: 0,
                        name: "Rate",
                        section: "MOD",
                        value_norm: lin_to_norm(p.rate_hz, 0.02, 10.0),
                        default_norm: lin_to_norm(def.rate_hz, 0.02, 10.0),
                        value_text: format!("{:.2} Hz", p.rate_hz),
                        bipolar: false,
                        is_toggle: false,
                    },
                    1 => SlotParamDesc {
                        index: 1,
                        name: "Center",
                        section: "FILTER",
                        value_norm: hz_to_log_norm(p.center_hz, 80.0, 8_000.0),
                        default_norm: hz_to_log_norm(def.center_hz, 80.0, 8_000.0),
                        value_text: format!("{:.0} Hz", p.center_hz),
                        bipolar: false,
                        is_toggle: false,
                    },
                    2 => SlotParamDesc {
                        index: 2,
                        name: "Depth",
                        section: "MOD",
                        value_norm: p.depth.clamp(0.0, 1.0),
                        default_norm: def.depth,
                        value_text: format!("{:.0}%", p.depth * 100.0),
                        bipolar: false,
                        is_toggle: false,
                    },
                    3 => SlotParamDesc {
                        index: 3,
                        name: "Feedback",
                        section: "FX",
                        value_norm: lin_to_norm(p.feedback, -0.90, 0.90),
                        default_norm: lin_to_norm(def.feedback, -0.90, 0.90),
                        value_text: format!("{:+.0}%", p.feedback * 100.0),
                        bipolar: true,
                        is_toggle: false,
                    },
                    4 => SlotParamDesc {
                        index: 4,
                        name: "Stereo",
                        section: "FX",
                        value_norm: p.stereo.clamp(0.0, 1.0),
                        default_norm: def.stereo,
                        value_text: format!("{:.0}%", p.stereo * 100.0),
                        bipolar: false,
                        is_toggle: false,
                    },
                    5 => SlotParamDesc {
                        index: 5,
                        name: "Poles",
                        section: "FILTER",
                        value_norm: if p.eight_pole { 1.0 } else { 0.0 },
                        default_norm: 0.0,
                        value_text: if p.eight_pole { "8-Pole" } else { "4-Pole" }.into(),
                        bipolar: false,
                        is_toggle: true,
                    },
                    _ => SlotParamDesc {
                        index: 6,
                        name: "Mix",
                        section: "OUT",
                        value_norm: p.mix.clamp(0.0, 1.0),
                        default_norm: def.mix,
                        value_text: format!("{:.0}%", p.mix * 100.0),
                        bipolar: false,
                        is_toggle: false,
                    },
                }
            }
            Self::BeatDelay(p) => {
                let def = BeatDelayParams::default();
                match idx {
                    0 => {
                        let d_idx = ALL_BEAT_DIVISIONS
                            .iter()
                            .position(|d| *d == p.division)
                            .unwrap_or(4);
                        SlotParamDesc {
                            index: 0,
                            name: "Time",
                            section: "SYNC",
                            value_norm: step_index_to_norm(d_idx, ALL_BEAT_DIVISIONS.len()),
                            default_norm: step_index_to_norm(4, ALL_BEAT_DIVISIONS.len()),
                            value_text: beat_division_label(p.division).into(),
                            bipolar: false,
                            is_toggle: false,
                        }
                    }
                    1 => SlotParamDesc {
                        index: 1,
                        name: "Feedback",
                        section: "DELAY",
                        value_norm: lin_to_norm(p.feedback, 0.0, 0.94),
                        default_norm: lin_to_norm(def.feedback, 0.0, 0.94),
                        value_text: format!("{:.0}%", p.feedback * 100.0),
                        bipolar: false,
                        is_toggle: false,
                    },
                    2 => SlotParamDesc {
                        index: 2,
                        name: "Cutoff",
                        section: "FILTER",
                        value_norm: hz_to_log_norm(p.cutoff_hz, 120.0, 18_000.0),
                        default_norm: hz_to_log_norm(def.cutoff_hz, 120.0, 18_000.0),
                        value_text: format!("{:.0} Hz", p.cutoff_hz),
                        bipolar: false,
                        is_toggle: false,
                    },
                    3 => SlotParamDesc {
                        index: 3,
                        name: "Stereo",
                        section: "DELAY",
                        value_norm: p.stereo.clamp(0.0, 1.0),
                        default_norm: def.stereo,
                        value_text: format!("{:.0}%", p.stereo * 100.0),
                        bipolar: false,
                        is_toggle: false,
                    },
                    _ => SlotParamDesc {
                        index: 4,
                        name: "Mix",
                        section: "OUT",
                        value_norm: p.mix.clamp(0.0, 1.0),
                        default_norm: def.mix,
                        value_text: format!("{:.0}%", p.mix * 100.0),
                        bipolar: false,
                        is_toggle: false,
                    },
                }
            }
            Self::Saturator(p) => {
                let def = SaturatorParams::default();
                match idx {
                    0 => SlotParamDesc {
                        index: 0,
                        name: "Drive",
                        section: "DRIVE",
                        value_norm: p.drive.clamp(0.0, 1.0),
                        default_norm: def.drive,
                        value_text: format!("{:.0}%", p.drive * 100.0),
                        bipolar: false,
                        is_toggle: false,
                    },
                    1 => SlotParamDesc {
                        index: 1,
                        name: "Contour",
                        section: "TONE",
                        value_norm: lin_to_norm(p.contour, -1.0, 1.0),
                        default_norm: 0.5,
                        value_text: format!("{:+.0}%", p.contour * 100.0),
                        bipolar: true,
                        is_toggle: false,
                    },
                    _ => SlotParamDesc {
                        index: 2,
                        name: "Mix",
                        section: "OUT",
                        value_norm: p.mix.clamp(0.0, 1.0),
                        default_norm: def.mix,
                        value_text: format!("{:.0}%", p.mix * 100.0),
                        bipolar: false,
                        is_toggle: false,
                    },
                }
            }
            Self::LoFi(p) => {
                let def = LoFiParams::default();
                match idx {
                    0 => SlotParamDesc {
                        index: 0,
                        name: "Rate",
                        section: "CRUSH",
                        value_norm: hz_to_log_norm(p.sample_rate_hz, 300.0, 48_000.0),
                        default_norm: hz_to_log_norm(def.sample_rate_hz, 300.0, 48_000.0),
                        value_text: format!("{:.0} Hz", p.sample_rate_hz),
                        bipolar: false,
                        is_toggle: false,
                    },
                    1 => SlotParamDesc {
                        index: 1,
                        name: "Bits",
                        section: "CRUSH",
                        value_norm: lin_to_norm(p.bits, 2.0, 24.0),
                        default_norm: lin_to_norm(def.bits, 2.0, 24.0),
                        value_text: format!("{:.1} bit", p.bits),
                        bipolar: false,
                        is_toggle: false,
                    },
                    _ => SlotParamDesc {
                        index: 2,
                        name: "Mix",
                        section: "OUT",
                        value_norm: p.mix.clamp(0.0, 1.0),
                        default_norm: def.mix,
                        value_text: format!("{:.0}%", p.mix * 100.0),
                        bipolar: false,
                        is_toggle: false,
                    },
                }
            }
            Self::Distortion(p) => {
                let def = DistortionParams::default();
                match idx {
                    0 => SlotParamDesc {
                        index: 0,
                        name: "Drive",
                        section: "DRIVE",
                        value_norm: p.drive.clamp(0.0, 1.0),
                        default_norm: def.drive,
                        value_text: format!("{:.0}%", p.drive * 100.0),
                        bipolar: false,
                        is_toggle: false,
                    },
                    1 => SlotParamDesc {
                        index: 1,
                        name: "Tone",
                        section: "TONE",
                        value_norm: p.tone.clamp(0.0, 1.0),
                        default_norm: def.tone,
                        value_text: format!("{:.0}%", p.tone * 100.0),
                        bipolar: false,
                        is_toggle: false,
                    },
                    2 => SlotParamDesc {
                        index: 2,
                        name: "Output",
                        section: "OUT",
                        value_norm: lin_to_norm(p.output_db, -24.0, 12.0),
                        default_norm: lin_to_norm(def.output_db, -24.0, 12.0),
                        value_text: format!("{:+.1} dB", p.output_db),
                        bipolar: false,
                        is_toggle: false,
                    },
                    _ => SlotParamDesc {
                        index: 3,
                        name: "Mix",
                        section: "OUT",
                        value_norm: p.mix.clamp(0.0, 1.0),
                        default_norm: def.mix,
                        value_text: format!("{:.0}%", p.mix * 100.0),
                        bipolar: false,
                        is_toggle: false,
                    },
                }
            }
            Self::PerformFx(p) => match idx {
                0 => {
                    let m_idx = match p.mode {
                        PerformFxMode::Filter => 0,
                        PerformFxMode::Flanger => 1,
                        PerformFxMode::BurstEcho => 2,
                        PerformFxMode::Stutter => 3,
                    };
                    let lbl = match p.mode {
                        PerformFxMode::Filter => "Filter",
                        PerformFxMode::Flanger => "Flanger",
                        PerformFxMode::BurstEcho => "Burst Echo",
                        PerformFxMode::Stutter => "Stutter",
                    };
                    SlotParamDesc {
                        index: 0,
                        name: "Mode",
                        section: "PERFORM",
                        value_norm: step_index_to_norm(m_idx, 4),
                        default_norm: 0.0,
                        value_text: lbl.into(),
                        bipolar: false,
                        is_toggle: false,
                    }
                }
                1 => SlotParamDesc {
                    index: 1,
                    name: "Strip X",
                    section: "PERFORM",
                    value_norm: p.x.clamp(0.0, 1.0),
                    default_norm: 0.5,
                    value_text: format!("{:.0}%", p.x * 100.0),
                    bipolar: false,
                    is_toggle: false,
                },
                2 => SlotParamDesc {
                    index: 2,
                    name: "Strip Y",
                    section: "PERFORM",
                    value_norm: p.y.clamp(0.0, 1.0),
                    default_norm: 0.5,
                    value_text: format!("{:.0}%", p.y * 100.0),
                    bipolar: false,
                    is_toggle: false,
                },
                _ => SlotParamDesc {
                    index: 3,
                    name: "Engaged",
                    section: "PERFORM",
                    value_norm: if p.engaged { 1.0 } else { 0.0 },
                    default_norm: 0.0,
                    value_text: if p.engaged { "On" } else { "Off" }.into(),
                    bipolar: false,
                    is_toggle: true,
                },
            },
        };
        Some(desc)
    }

    pub fn set_param_norm(&mut self, idx: usize, norm: f32) -> bool {
        if idx >= self.param_count() {
            return false;
        }
        let n = norm.clamp(0.0, 1.0);
        match self {
            Self::Sampler {
                tune_semi,
                decay,
                cutoff_hz,
                ..
            } => match idx {
                0 => *tune_semi = norm_to_lin(n, -24.0, 24.0),
                1 => *decay = norm_to_lin(n, 0.05, 1.0),
                _ => *cutoff_hz = log_norm_to_hz(n, 120.0, 20_000.0),
            },
            Self::PolySynth {
                waveform_idx,
                cutoff_hz,
                resonance,
                fm_amount,
            } => match idx {
                0 => *waveform_idx = norm_to_step_index(n, Waveform::ALL.len()),
                1 => *cutoff_hz = log_norm_to_hz(n, 80.0, 18_000.0),
                2 => *resonance = n,
                _ => *fm_amount = n,
            },
            Self::DrumSynth(p) => match idx {
                0 => p.kind = DrumSynthKind::ALL[norm_to_step_index(n, DrumSynthKind::ALL.len())],
                1 => p.tune = norm_to_lin(n, -24.0, 24.0),
                2 => p.decay = n,
                3 => p.punch = n,
                4 => p.tone = n,
                5 => p.snap = n,
                6 => p.drive = n,
                _ => p.gain = norm_to_lin(n, 0.0, 2.0),
            },
            Self::BassSynth(p) => match idx {
                0 => p.sub_level = norm_to_lin(n, 0.0, 1.5),
                1 => p.saw_level = norm_to_lin(n, 0.0, 1.5),
                2 => p.square_level = norm_to_lin(n, 0.0, 1.5),
                3 => p.cutoff_hz = log_norm_to_hz(n, 30.0, 18_000.0),
                4 => p.resonance = n,
                5 => p.env_mod = n,
                6 => p.decay_s = norm_to_lin(n, 0.02, 3.0),
                7 => p.drive = n,
                8 => p.glide_s = norm_to_lin(n, 0.0, 2.0),
                _ => p.gain = norm_to_lin(n, 0.0, 2.0),
            },
            Self::AudioModule(p) => match idx {
                0 => p.source_beats = norm_to_lin(n, 0.25, 32.0),
                1 => p.pitch_semi = norm_to_lin(n, -24.0, 24.0),
                2 => p.loop_mode = n >= 0.5,
                3 => p.fade_ms = norm_to_lin(n, 0.5, 500.0),
                4 => p.gain = norm_to_lin(n, 0.0, 2.0),
                _ => p.reverse = n >= 0.5,
            },
            Self::FreqShifter(p) => match idx {
                0 => p.coarse = n,
                1 => p.fine = n,
                2 => p.feedback = n,
                3 => p.stereo = n,
                4 => p.mix = n,
                _ => p.invert = n >= 0.5,
            },
            Self::Reflex(p) => match idx {
                0 => p.color = n,
                1 => p.smooth = n,
                2 => p.size = n,
                _ => p.mix = n,
            },
            Self::Eq(p) => match idx {
                0 => p.output_gain_db = norm_to_lin(n, -20.0, 20.0),
                1 => p.low_gain_db = norm_to_lin(n, -20.0, 20.0),
                2 => p.low_freq_hz = log_norm_to_hz(n, 20.0, 8_000.0),
                3 => p.mid1_gain_db = norm_to_lin(n, -20.0, 20.0),
                4 => p.mid1_freq_hz = log_norm_to_hz(n, 40.0, 16_000.0),
                5 => p.mid1_width = norm_to_lin(n, 0.1, 4.0),
                6 => p.mid2_gain_db = norm_to_lin(n, -20.0, 20.0),
                7 => p.mid2_freq_hz = log_norm_to_hz(n, 40.0, 16_000.0),
                8 => p.mid2_width = norm_to_lin(n, 0.1, 4.0),
                9 => p.high_gain_db = norm_to_lin(n, -20.0, 20.0),
                _ => p.high_freq_hz = log_norm_to_hz(n, 50.0, 20_000.0),
            },
            Self::Compressor(p) => match idx {
                0 => p.threshold_db = norm_to_lin(n, -60.0, 0.0),
                1 => p.amount = n,
                2 => p.attack_ms = norm_to_lin(n, 0.1, 250.0),
                3 => p.release_ms = log_norm_to_hz(n, 5.0, 2_000.0),
                4 => p.output_db = norm_to_lin(n, -24.0, 24.0),
                _ => p.mix = n,
            },
            Self::Limiter(p) => match idx {
                0 => p.ceiling_db = norm_to_lin(n, -24.0, 0.0),
                1 => p.release_ms = log_norm_to_hz(n, 5.0, 2_000.0),
                _ => p.gain_db = norm_to_lin(n, -24.0, 24.0),
            },
            Self::TransientDesigner(p) => match idx {
                0 => p.attack = norm_to_lin(n, -1.0, 1.0),
                1 => p.sustain = norm_to_lin(n, -1.0, 1.0),
                _ => p.output_db = norm_to_lin(n, -24.0, 24.0),
            },
            Self::Filter(p) => match idx {
                0 => {
                    p.mode = match norm_to_step_index(n, 3) {
                        0 => FilterMode::Lp2,
                        1 => FilterMode::Bp2,
                        _ => FilterMode::Hp2,
                    }
                }
                1 => p.cutoff_hz = log_norm_to_hz(n, 20.0, 20_000.0),
                2 => p.resonance = n,
                _ => p.mix = n,
            },
            Self::Chorus(p) => match idx {
                0 => p.rate_hz = norm_to_lin(n, 0.05, 10.0),
                1 => p.amount = n,
                _ => p.mix = n,
            },
            Self::Flanger(p) => match idx {
                0 => p.rate_hz = norm_to_lin(n, 0.02, 10.0),
                1 => p.depth = n,
                2 => p.feedback = norm_to_lin(n, -0.92, 0.92),
                3 => p.stereo = n,
                _ => p.mix = n,
            },
            Self::Phaser(p) => match idx {
                0 => p.rate_hz = norm_to_lin(n, 0.02, 10.0),
                1 => p.center_hz = log_norm_to_hz(n, 80.0, 8_000.0),
                2 => p.depth = n,
                3 => p.feedback = norm_to_lin(n, -0.90, 0.90),
                4 => p.stereo = n,
                5 => p.eight_pole = n >= 0.5,
                _ => p.mix = n,
            },
            Self::BeatDelay(p) => match idx {
                0 => p.division = ALL_BEAT_DIVISIONS[norm_to_step_index(n, ALL_BEAT_DIVISIONS.len())],
                1 => p.feedback = norm_to_lin(n, 0.0, 0.94),
                2 => p.cutoff_hz = log_norm_to_hz(n, 120.0, 18_000.0),
                3 => p.stereo = n,
                _ => p.mix = n,
            },
            Self::Saturator(p) => match idx {
                0 => p.drive = n,
                1 => p.contour = norm_to_lin(n, -1.0, 1.0),
                _ => p.mix = n,
            },
            Self::LoFi(p) => match idx {
                0 => p.sample_rate_hz = log_norm_to_hz(n, 300.0, 48_000.0),
                1 => p.bits = norm_to_lin(n, 2.0, 24.0),
                _ => p.mix = n,
            },
            Self::Distortion(p) => match idx {
                0 => p.drive = n,
                1 => p.tone = n,
                2 => p.output_db = norm_to_lin(n, -24.0, 12.0),
                _ => p.mix = n,
            },
            Self::PerformFx(p) => match idx {
                0 => {
                    p.mode = match norm_to_step_index(n, 4) {
                        0 => PerformFxMode::Filter,
                        1 => PerformFxMode::Flanger,
                        2 => PerformFxMode::BurstEcho,
                        _ => PerformFxMode::Stutter,
                    }
                }
                1 => p.x = n,
                2 => p.y = n,
                _ => p.engaged = n >= 0.5,
            },
        }
        true
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InsertSlot {
    pub plugin: SlotPlugin,
    pub enabled: bool,
    pub preset_name: String,
}

impl InsertSlot {
    pub fn new(plugin: SlotPlugin) -> Self {
        Self {
            plugin,
            enabled: true,
            preset_name: "<noname>".into(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SlotScope {
    Master,
    Group,
    Sound,
}

// ---------------------------------------------------------------------------
// Scale / Chord / Note Repeat & Macro Bindings
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ScaleType {
    #[default]
    Chromatic,
    Major,
    Minor,
    Dorian,
    Phrygian,
    Lydian,
    Mixolydian,
    PentatonicMajor,
    PentatonicMinor,
    Blues,
    HarmonicMinor,
}

impl ScaleType {
    pub const ALL: [Self; 11] = [
        Self::Chromatic,
        Self::Major,
        Self::Minor,
        Self::Dorian,
        Self::Phrygian,
        Self::Lydian,
        Self::Mixolydian,
        Self::PentatonicMajor,
        Self::PentatonicMinor,
        Self::Blues,
        Self::HarmonicMinor,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Chromatic => "Chromatic",
            Self::Major => "Major",
            Self::Minor => "Minor",
            Self::Dorian => "Dorian",
            Self::Phrygian => "Phrygian",
            Self::Lydian => "Lydian",
            Self::Mixolydian => "Mixolydian",
            Self::PentatonicMajor => "Pent Maj",
            Self::PentatonicMinor => "Pent Min",
            Self::Blues => "Blues",
            Self::HarmonicMinor => "Harm Min",
        }
    }

    pub const fn intervals(self) -> &'static [u8] {
        match self {
            Self::Chromatic => &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11],
            Self::Major => &[0, 2, 4, 5, 7, 9, 11],
            Self::Minor => &[0, 2, 3, 5, 7, 8, 10],
            Self::Dorian => &[0, 2, 3, 5, 7, 9, 10],
            Self::Phrygian => &[0, 1, 3, 5, 7, 8, 10],
            Self::Lydian => &[0, 2, 4, 6, 7, 9, 11],
            Self::Mixolydian => &[0, 2, 4, 5, 7, 9, 10],
            Self::PentatonicMajor => &[0, 2, 4, 7, 9],
            Self::PentatonicMinor => &[0, 3, 5, 7, 10],
            Self::Blues => &[0, 3, 5, 6, 7, 10],
            Self::HarmonicMinor => &[0, 2, 3, 5, 7, 8, 11],
        }
    }

    /// Snaps `midi_note` to the nearest pitch inside this scale with root `root_pc` (`0..=11`).
    pub fn snap_note(self, midi_note: u8, root_pc: u8) -> u8 {
        if self == Self::Chromatic {
            return midi_note.min(127);
        }
        let root = root_pc % 12;
        let ivs = self.intervals();
        let mut best = midi_note.min(127);
        let mut best_dist = i16::MAX;
        for cand in (midi_note.saturating_sub(6))..=(midi_note.saturating_add(6).min(127)) {
            let rel = ((cand % 12) + 12 - root) % 12;
            if ivs.contains(&rel) {
                let d = (cand as i16 - midi_note as i16).abs();
                if d < best_dist {
                    best_dist = d;
                    best = cand;
                }
            }
        }
        best
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ChordMode {
    #[default]
    Off,
    Octave,
    Power5,
    Triad,
    Seventh,
    Sus2,
    Sus4,
}

impl ChordMode {
    pub const ALL: [Self; 7] = [
        Self::Off,
        Self::Octave,
        Self::Power5,
        Self::Triad,
        Self::Seventh,
        Self::Sus2,
        Self::Sus4,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Octave => "Octave",
            Self::Power5 => "Power 5",
            Self::Triad => "Triad",
            Self::Seventh => "7th",
            Self::Sus2 => "Sus2",
            Self::Sus4 => "Sus4",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum NoteRepeatRate {
    #[default]
    Off,
    Quarter,
    Eighth,
    EighthTriplet,
    Sixteenth,
    SixteenthTriplet,
    ThirtySecond,
}

impl NoteRepeatRate {
    pub const ALL: [Self; 7] = [
        Self::Off,
        Self::Quarter,
        Self::Eighth,
        Self::EighthTriplet,
        Self::Sixteenth,
        Self::SixteenthTriplet,
        Self::ThirtySecond,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Quarter => "1/4",
            Self::Eighth => "1/8",
            Self::EighthTriplet => "1/8T",
            Self::Sixteenth => "1/16",
            Self::SixteenthTriplet => "1/16T",
            Self::ThirtySecond => "1/32",
        }
    }

    /// Interval in 16th-note steps (`1.0` = one 16th note).
    pub const fn step_interval(self) -> Option<f32> {
        match self {
            Self::Off => None,
            Self::Quarter => Some(4.0),
            Self::Eighth => Some(2.0),
            Self::EighthTriplet => Some(4.0 / 3.0),
            Self::Sixteenth => Some(1.0),
            Self::SixteenthTriplet => Some(2.0 / 3.0),
            Self::ThirtySecond => Some(0.5),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ScaleChordConfig {
    pub scale_enabled: bool,
    pub root_pc: u8,
    pub scale: ScaleType,
    pub chord: ChordMode,
    pub note_repeat: NoteRepeatRate,
    pub arp_enabled: bool,
}

impl ScaleChordConfig {
    /// Zero-allocation MIDI note expansion into `out`, returning the number of valid notes.
    pub fn expand_midi_notes_into(&self, input_note: u8, out: &mut [u8; 8]) -> usize {
        let base = if self.scale_enabled {
            self.scale.snap_note(input_note, self.root_pc)
        } else {
            input_note.min(127)
        };
        let mut count = 0usize;
        let mut push_unique = |note: u8| {
            let n = note.min(127);
            if count < out.len() && !out[..count].contains(&n) {
                out[count] = n;
                count += 1;
            }
        };

        let ivs = self.scale.intervals();
        let degree_step = |base_note: u8, steps_up: usize| -> u8 {
            if !self.scale_enabled || self.scale == ScaleType::Chromatic {
                return base_note.saturating_add(match steps_up {
                    0 => 0,
                    2 => 4,
                    4 => 7,
                    6 => 11,
                    _ => steps_up as u8 * 2,
                });
            }
            let root = self.root_pc % 12;
            let rel = ((base_note % 12) + 12 - root) % 12;
            let deg_idx = ivs.iter().position(|&iv| iv == rel).unwrap_or(0);
            let total = deg_idx + steps_up;
            let oct = (total / ivs.len()) as u8;
            let target_iv = ivs[total % ivs.len()];
            let delta = (oct * 12 + target_iv) as i16 - rel as i16;
            (base_note as i16 + delta).clamp(0, 127) as u8
        };

        match self.chord {
            ChordMode::Off => push_unique(base),
            ChordMode::Octave => {
                push_unique(base);
                push_unique(base.saturating_add(12));
            }
            ChordMode::Power5 => {
                push_unique(base);
                push_unique(base.saturating_add(7));
            }
            ChordMode::Triad => {
                push_unique(base);
                push_unique(degree_step(base, 2));
                push_unique(degree_step(base, 4));
            }
            ChordMode::Seventh => {
                push_unique(base);
                push_unique(degree_step(base, 2));
                push_unique(degree_step(base, 4));
                push_unique(degree_step(base, 6));
            }
            ChordMode::Sus2 => {
                push_unique(base);
                push_unique(base.saturating_add(2));
                push_unique(base.saturating_add(7));
            }
            ChordMode::Sus4 => {
                push_unique(base);
                push_unique(base.saturating_add(5));
                push_unique(base.saturating_add(7));
            }
        }
        count.max(1)
    }

    pub fn expand_midi_notes(&self, input_note: u8) -> Vec<u8> {
        let mut buf = [0u8; 8];
        let n = self.expand_midi_notes_into(input_note, &mut buf);
        buf[..n].to_vec()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MacroBinding {
    pub name: String,
    pub target_scope: SlotScope,
    pub target_sound_idx: usize,
    pub target_slot_idx: usize,
    pub target_param_idx: usize,
    pub value_norm: f32,
    #[serde(default)]
    pub min_norm: f32,
    #[serde(default = "default_one_f32")]
    pub max_norm: f32,
}

impl MacroBinding {
    pub fn new(
        name: impl Into<String>,
        target_scope: SlotScope,
        target_sound_idx: usize,
        target_slot_idx: usize,
        target_param_idx: usize,
    ) -> Self {
        Self {
            name: name.into(),
            target_scope,
            target_sound_idx,
            target_slot_idx,
            target_param_idx,
            value_norm: 0.5,
            min_norm: 0.0,
            max_norm: 1.0,
        }
    }

    pub fn mapped_norm(&self) -> f32 {
        let lo = self.min_norm.clamp(0.0, 1.0);
        let hi = self.max_norm.clamp(0.0, 1.0);
        lo + self.value_norm.clamp(0.0, 1.0) * (hi - lo)
    }
}

// ---------------------------------------------------------------------------
// Sound Channel (1..16 per Group)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SoundChannel {
    pub index: usize,
    pub name: String,
    pub color_idx: usize,
    pub audio_in: String,
    pub midi_in: String,
    pub midi_out_ch: u8,
    pub volume_db: f32,
    pub pan: f32,
    pub mute: bool,
    pub solo: bool,
    pub aux1: f32,
    pub aux2: f32,
    pub output_target: String,
    pub voice_kind: PadVoiceKind,
    pub base_note: u8,
    #[serde(default)]
    pub sample_path: Option<PathBuf>,
    pub slots: Vec<InsertSlot>,
    #[serde(default)]
    pub choke_group: u8,
    #[serde(default)]
    pub link_group: u8,
    #[serde(default)]
    pub swing_pct: f32,
    #[serde(default)]
    pub zones: ZoneMap,
    #[serde(default)]
    pub active_slices: Vec<usize>,
    #[serde(default)]
    pub macros: Vec<MacroBinding>,
    #[serde(default)]
    pub scale_chord: ScaleChordConfig,
}

impl SoundChannel {
    pub fn default_for_index(idx: usize, group_color: usize) -> Self {
        let (voice_kind, base_note) = match idx {
            0 => (PadVoiceKind::Kick, 36),
            1 => (PadVoiceKind::Snare, 38),
            2 => (PadVoiceKind::Clap, 39),
            3 => (PadVoiceKind::ClosedHat, 42),
            4 => (PadVoiceKind::SynthNote, 48),
            5 => (PadVoiceKind::OpenHat, 46),
            6 | 7 => (PadVoiceKind::Perc, 45 + (idx as u8 - 6) * 2),
            _ => (PadVoiceKind::SynthChord, 60 + (idx as u8 - 8)),
        };

        let slots = if idx == 4 {
            // Sound 5 mirrors Screenshot 2 FX chain: Freq Shifter -> Reflex -> EQ
            vec![
                InsertSlot::new(SlotPlugin::FreqShifter(FreqShifterParams::default())),
                InsertSlot::new(SlotPlugin::Reflex(ReflexParams::default())),
                InsertSlot::new(SlotPlugin::Eq(EqParams::default())),
            ]
        } else {
            Vec::new()
        };

        Self {
            index: idx,
            name: format!("Sound {}", idx + 1),
            color_idx: group_color,
            audio_in: "AUDIO IN".into(),
            midi_in: "All".into(),
            midi_out_ch: (idx + 1) as u8,
            volume_db: 0.0,
            pan: 0.0,
            mute: false,
            solo: false,
            aux1: 0.0,
            aux2: 0.0,
            output_target: "GROUP".into(),
            voice_kind,
            base_note,
            sample_path: None,
            slots,
            choke_group: 0,
            link_group: 0,
            swing_pct: 0.0,
            zones: ZoneMap::default(),
            active_slices: Vec::new(),
            macros: Vec::new(),
            scale_chord: ScaleChordConfig::default(),
        }
    }

    pub fn display_strip_title(&self) -> String {
        if let Some(p) = &self.sample_path {
            if self.name == format!("Sound {}", self.index + 1) {
                if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
                    return stem.to_string();
                }
            }
        }
        if let Some(first) = self.slots.first() {
            if self.name == format!("Sound {}", self.index + 1) {
                return first.plugin.short_name().to_string();
            }
        }
        self.name.clone()
    }
}

// ---------------------------------------------------------------------------
// Pattern, Notes & Modulation Lanes
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NoteEvent {
    pub sound_idx: usize,
    pub step: f32,
    pub len_steps: f32,
    pub pitch: u8,
    pub velocity: u8,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ModPoint {
    pub step: f32,
    pub value: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ModulationLane {
    pub name: String,
    pub min_val: f32,
    pub max_val: f32,
    pub points: Vec<ModPoint>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pattern {
    pub name: String,
    pub start_bar: u32,
    pub length_bars: f32,
    pub auto_length: bool,
    pub notes: Vec<NoteEvent>,
    pub mod_lanes: Vec<ModulationLane>,
    pub active_mod_lane: usize,
}

impl Pattern {
    pub fn demo_pattern(name: impl Into<String>) -> Self {
        let mut notes = Vec::new();
        // 4-on-the-floor kick on Sound 1 (idx 0)
        for bar in 0..2 {
            for beat in 0..4 {
                notes.push(NoteEvent {
                    sound_idx: 0,
                    step: (bar * 16 + beat * 4) as f32,
                    len_steps: 1.0,
                    pitch: 36,
                    velocity: 118,
                });
            }
            // Snare on 2 & 4 (Sound 2, idx 1)
            for beat in [4, 12] {
                notes.push(NoteEvent {
                    sound_idx: 1,
                    step: (bar * 16 + beat) as f32,
                    len_steps: 1.0,
                    pitch: 38,
                    velocity: 108,
                });
            }
            // Offbeat closed hats (Sound 4, idx 3)
            for step in (2..16).step_by(4) {
                notes.push(NoteEvent {
                    sound_idx: 3,
                    step: (bar * 16 + step) as f32,
                    len_steps: 1.0,
                    pitch: 42,
                    velocity: 92,
                });
            }
            // Bass/Synth hits on Sound 5 (idx 4)
            for &(s, pitch, vel) in &[(0, 48, 112), (6, 51, 96), (10, 55, 104), (14, 53, 88)] {
                notes.push(NoteEvent {
                    sound_idx: 4,
                    step: (bar * 16 + s) as f32,
                    len_steps: 1.5,
                    pitch,
                    velocity: vel,
                });
            }
        }
        Self {
            name: name.into(),
            start_bar: 1,
            length_bars: 2.0,
            auto_length: true,
            notes,
            mod_lanes: vec![ModulationLane {
                name: "Velocity".into(),
                min_val: 0.0,
                max_val: 127.0,
                points: Vec::new(),
            }],
            active_mod_lane: 0,
        }
    }

    pub fn empty(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            start_bar: 1,
            length_bars: 2.0,
            auto_length: true,
            notes: Vec::new(),
            mod_lanes: vec![ModulationLane {
                name: "Velocity".into(),
                min_val: 0.0,
                max_val: 127.0,
                points: Vec::new(),
            }],
            active_mod_lane: 0,
        }
    }

    pub fn total_steps(&self, sig_num: u8) -> usize {
        ((self.length_bars.max(1.0) * sig_num.max(1) as f32 * 4.0).round() as usize).max(16)
    }
}

// ---------------------------------------------------------------------------
// Group, Scene, Song Arranger & View/Tool Mode Enums
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Group {
    pub id_label: String,
    pub name: String,
    pub color_idx: usize,
    pub volume_db: f32,
    pub pan: f32,
    pub mute: bool,
    pub solo: bool,
    pub aux1: f32,
    pub aux2: f32,
    pub output_target: String,
    pub slots: Vec<InsertSlot>,
    pub sounds: Vec<SoundChannel>,
    pub patterns: Vec<Pattern>,
    pub active_pattern_idx: usize,
    #[serde(default)]
    pub swing_pct: f32,
    #[serde(default)]
    pub macros: Vec<MacroBinding>,
    #[serde(default)]
    pub perform_fx: PerformFxParams,
}

impl Group {
    pub fn new(idx: usize, color_idx: usize, with_demo_pattern: bool) -> Self {
        let letter = (b'A' + (idx as u8 % 8)) as char;
        let id_label = format!("{letter}1");
        let name = format!("Group {id_label}");
        let sounds = (0..SOUNDS_PER_GROUP)
            .map(|s| SoundChannel::default_for_index(s, color_idx))
            .collect();
        let patterns = if with_demo_pattern {
            vec![Pattern::demo_pattern("Pattern 1")]
        } else {
            Vec::new()
        };
        Self {
            id_label,
            name,
            color_idx,
            volume_db: 0.0,
            pan: 0.0,
            mute: false,
            solo: false,
            aux1: 0.0,
            aux2: 0.0,
            output_target: "MASTER".into(),
            slots: Vec::new(),
            sounds,
            patterns,
            active_pattern_idx: 0,
            swing_pct: 0.0,
            macros: Vec::new(),
            perform_fx: PerformFxParams::default(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Scene {
    pub name: String,
    pub color_idx: usize,
    pub length_bars: f32,
    /// Pattern index per Group (`None` = empty slot in Ideas matrix).
    pub group_patterns: Vec<Option<usize>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SongSection {
    pub name: String,
    pub scene_idx: usize,
    pub length_bars: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum SongViewMode {
    #[default]
    Ideas,
    Arranger,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ChainAreaMode {
    Channel,
    #[default]
    Plugin,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ChannelSubPage {
    Input,
    #[default]
    Output,
    Groove,
    Macro,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum GroupLeftMode {
    #[default]
    PadList,
    PadMatrix,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum PatternEditorMode {
    DrumGrid,
    #[default]
    KeyboardRoll,
    Sampling,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum SamplingTab {
    Record,
    #[default]
    Edit,
    Slice,
    Zone,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum PatternTool {
    #[default]
    Select,
    Pencil,
    Eraser,
    Split,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PatternEditMode {
    GroupGrid,
    KeyboardRoll,
    PadMatrix,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum QuantizeGrid {
    Bar,
    Half,
    Quarter,
    Eighth,
    Sixteenth,
    ThirtySecond,
}

impl QuantizeGrid {
    pub const ALL: [Self; 6] = [
        Self::Bar,
        Self::Half,
        Self::Quarter,
        Self::Eighth,
        Self::Sixteenth,
        Self::ThirtySecond,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Bar => "1/1",
            Self::Half => "1/2",
            Self::Quarter => "1/4",
            Self::Eighth => "1/8",
            Self::Sixteenth => "1/16",
            Self::ThirtySecond => "1/32",
        }
    }

    pub const fn step_len(self) -> f32 {
        match self {
            Self::Bar => 16.0,
            Self::Half => 8.0,
            Self::Quarter => 4.0,
            Self::Eighth => 2.0,
            Self::Sixteenth => 1.0,
            Self::ThirtySecond => 0.5,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ExportSource {
    #[default]
    Master,
    Groups,
    Sounds,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ExportAudioConfig {
    pub source: ExportSource,
    pub sample_rate: u32,
    pub bit_depth: u16,
    pub normalize: bool,
    pub loop_optimize: bool,
    pub tail_bars: u32,
}

impl Default for ExportAudioConfig {
    fn default() -> Self {
        Self {
            source: ExportSource::Master,
            sample_rate: 48_000,
            bit_depth: 16,
            normalize: false,
            loop_optimize: true,
            tail_bars: 0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PreferencesState {
    pub audio_driver: String,
    pub sample_rate: u32,
    pub buffer_size: usize,
    pub metronome_count_in_bars: u8,
    pub metronome_volume: f32,
    pub default_pattern_bars: f32,
    pub link_auto_sync: bool,
    pub library_auto_scan: bool,
}

impl Default for PreferencesState {
    fn default() -> Self {
        Self {
            audio_driver: "WASAPI".into(),
            sample_rate: 48_000,
            buffer_size: 512,
            metronome_count_in_bars: 0,
            metronome_volume: 0.5,
            default_pattern_bars: 2.0,
            link_auto_sync: false,
            library_auto_scan: true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorTarget {
    Group(usize),
    Sound { group_idx: usize, sound_idx: usize },
    Scene(usize),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SampleEditOp {
    Trim { start_frame: usize, end_frame: usize },
    Normalize { target_peak: f32 },
    Reverse,
    FadeIn { frames: usize },
    FadeOut { frames: usize },
    Silence { start_frame: usize, end_frame: usize },
}

// ---------------------------------------------------------------------------
// Project Snapshot & Transactional Undo/Redo
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProjectData {
    pub title: String,
    pub dirty: bool,
    pub bpm: f32,
    pub swing_pct: f32,
    pub sig_num: u8,
    pub sig_den: u8,
    pub quantize: QuantizeGrid,
    pub link_enabled: bool,
    pub metronome_enabled: bool,
    pub loop_enabled: bool,
    pub follow_playhead: bool,
    pub midi_keyboard_enabled: bool,
    pub master_volume_db: f32,
    pub master_mute: bool,
    pub master_cue: bool,
    pub master_slots: Vec<InsertSlot>,
    #[serde(default)]
    pub master_macros: Vec<MacroBinding>,
    pub groups: Vec<Group>,
    pub scenes: Vec<Scene>,
    #[serde(default)]
    pub sections: Vec<SongSection>,
    #[serde(default)]
    pub active_section_idx: usize,
    #[serde(default)]
    pub loop_range_sections: Option<(usize, usize)>,
    pub active_scene_idx: usize,
    pub active_group_idx: usize,
    pub active_sound_idx: usize,
    pub active_slot_idx: usize,
    pub slot_scope: SlotScope,
    pub song_view_mode: SongViewMode,
    #[serde(default)]
    pub chain_area_mode: ChainAreaMode,
    #[serde(default)]
    pub channel_sub_page: ChannelSubPage,
    #[serde(default)]
    pub param_area_expanded: bool,
    #[serde(default)]
    pub active_param_page: usize,
    #[serde(default)]
    pub floating_plugin_slot: Option<(SlotScope, usize)>,
    #[serde(default)]
    pub group_left_mode: GroupLeftMode,
    pub pattern_edit_mode: PatternEditMode,
    #[serde(default)]
    pub pattern_editor_mode: PatternEditorMode,
    #[serde(default)]
    pub sampling_tab: SamplingTab,
    #[serde(default)]
    pub pattern_tool: PatternTool,
    #[serde(default)]
    pub bank_drawer_open: bool,
    pub step_pencil_mode: bool,
    #[serde(default)]
    pub export_config: ExportAudioConfig,
    #[serde(default)]
    pub preferences: PreferencesState,
}

impl Default for ProjectData {
    fn default() -> Self {
        let groups = vec![
            Group::new(0, 1, true),  // A1: Orange (idx 1)
            Group::new(1, 2, false), // B1: Light Orange (idx 2)
            Group::new(2, 6, false), // C1: Green (idx 6)
            Group::new(3, 16, false), // D1: White (idx 16)
        ];
        let scenes = vec![
            Scene {
                name: "Scene 1".into(),
                color_idx: 1,
                length_bars: 2.0,
                group_patterns: vec![Some(0), None, None, None],
            },
            Scene {
                name: "Scene 2".into(),
                color_idx: 5,
                length_bars: 2.0,
                group_patterns: vec![None, None, None, None],
            },
            Scene {
                name: "Scene 3".into(),
                color_idx: 6,
                length_bars: 2.0,
                group_patterns: vec![None, None, None, None],
            },
        ];
        let sections = vec![SongSection {
            name: "Section 1".into(),
            scene_idx: 0,
            length_bars: 2.0,
        }];
        Self {
            title: "New Project *".into(),
            dirty: true,
            bpm: 120.0,
            swing_pct: 0.0,
            sig_num: 4,
            sig_den: 4,
            quantize: QuantizeGrid::Sixteenth,
            link_enabled: false,
            metronome_enabled: false,
            loop_enabled: true,
            follow_playhead: false,
            midi_keyboard_enabled: false,
            master_volume_db: 0.0,
            master_mute: false,
            master_cue: false,
            master_slots: Vec::new(),
            master_macros: Vec::new(),
            groups,
            scenes,
            sections,
            active_section_idx: 0,
            loop_range_sections: None,
            active_scene_idx: 2, // Scene 3 highlighted in header/matrix matching Screenshot 1
            active_group_idx: 0, // Group A1
            active_sound_idx: 4, // Sound 5 focused matching Screenshot 1 & 2
            active_slot_idx: 0,
            slot_scope: SlotScope::Sound,
            song_view_mode: SongViewMode::Ideas,
            chain_area_mode: ChainAreaMode::Plugin,
            channel_sub_page: ChannelSubPage::Output,
            param_area_expanded: false,
            active_param_page: 0,
            floating_plugin_slot: None,
            group_left_mode: GroupLeftMode::PadList,
            pattern_edit_mode: PatternEditMode::KeyboardRoll,
            pattern_editor_mode: PatternEditorMode::KeyboardRoll,
            sampling_tab: SamplingTab::Edit,
            pattern_tool: PatternTool::Select,
            bank_drawer_open: false,
            step_pencil_mode: false,
            export_config: ExportAudioConfig::default(),
            preferences: PreferencesState::default(),
        }
    }
}

#[derive(Clone, Debug)]
struct UndoEntry {
    label: String,
    before: ProjectData,
}

#[derive(Clone, Debug)]
pub struct ForageProject {
    pub data: ProjectData,
    undo_stack: Vec<UndoEntry>,
    redo_stack: Vec<(String, ProjectData)>,
}

impl Default for ForageProject {
    fn default() -> Self {
        Self {
            data: ProjectData::default(),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        }
    }
}

impl ForageProject {
    pub fn apply_tx<F: FnOnce(&mut ProjectData)>(&mut self, label: impl Into<String>, f: F) {
        let before = self.data.clone();
        f(&mut self.data);
        if self.data != before {
            self.data.dirty = true;
            self.undo_stack.push(UndoEntry {
                label: label.into(),
                before,
            });
            if self.undo_stack.len() > 64 {
                self.undo_stack.remove(0);
            }
            self.redo_stack.clear();
        }
    }

    pub fn undo(&mut self) -> Option<String> {
        let entry = self.undo_stack.pop()?;
        let current = std::mem::replace(&mut self.data, entry.before);
        self.redo_stack.push((entry.label.clone(), current));
        Some(entry.label)
    }

    pub fn redo(&mut self) -> Option<String> {
        let (label, next) = self.redo_stack.pop()?;
        let prev = std::mem::replace(&mut self.data, next);
        self.undo_stack.push(UndoEntry {
            label: label.clone(),
            before: prev,
        });
        Some(label)
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn active_group(&self) -> &Group {
        let idx = self.data.active_group_idx.min(self.data.groups.len().saturating_sub(1));
        &self.data.groups[idx]
    }

    pub fn active_group_mut(&mut self) -> &mut Group {
        let idx = self.data.active_group_idx.min(self.data.groups.len().saturating_sub(1));
        &mut self.data.groups[idx]
    }

    pub fn active_sound(&self) -> &SoundChannel {
        let g = self.active_group();
        let s_idx = self.data.active_sound_idx.min(g.sounds.len().saturating_sub(1));
        &g.sounds[s_idx]
    }

    pub fn active_sound_mut(&mut self) -> &mut SoundChannel {
        let s_idx = self.data.active_sound_idx;
        let g = self.active_group_mut();
        let idx = s_idx.min(g.sounds.len().saturating_sub(1));
        &mut g.sounds[idx]
    }

    pub fn active_pattern(&self) -> &Pattern {
        let g = self.active_group();
        let p_idx = g.active_pattern_idx.min(g.patterns.len().saturating_sub(1));
        &g.patterns[p_idx]
    }

    pub fn active_slots(&self) -> &[InsertSlot] {
        match self.data.slot_scope {
            SlotScope::Master => &self.data.master_slots,
            SlotScope::Group => &self.active_group().slots,
            SlotScope::Sound => &self.active_sound().slots,
        }
    }

    pub fn active_slots_mut(&mut self) -> &mut Vec<InsertSlot> {
        match self.data.slot_scope {
            SlotScope::Master => &mut self.data.master_slots,
            SlotScope::Group => &mut self.active_group_mut().slots,
            SlotScope::Sound => &mut self.active_sound_mut().slots,
        }
    }

    pub fn add_group(&mut self) {
        if self.data.groups.len() >= MAX_GROUPS {
            return;
        }
        self.apply_tx("Add Group", |d| {
            let idx = d.groups.len();
            let palette_cycle = [1, 2, 5, 7, 10, 12, 14, 0];
            let color_idx = palette_cycle[idx % palette_cycle.len()];
            d.groups.push(Group::new(idx, color_idx, false));
            for sc in &mut d.scenes {
                sc.group_patterns.push(None);
            }
            d.active_group_idx = idx;
        });
    }

    pub fn add_scene(&mut self) {
        self.apply_tx("Add Scene", |d| {
            let idx = d.scenes.len();
            let palette_cycle = [1, 5, 6, 9, 11, 13, 15, 3];
            let color_idx = palette_cycle[idx % palette_cycle.len()];
            let group_count = d.groups.len();
            d.scenes.push(Scene {
                name: format!("Scene {}", idx + 1),
                color_idx,
                length_bars: 2.0,
                group_patterns: vec![None; group_count],
            });
            d.active_scene_idx = idx;
        });
    }

    pub fn toggle_step_note(&mut self, sound_idx: usize, step: f32, pitch: u8, velocity: u8) {
        self.apply_tx("Toggle Note", |d| {
            let g_idx = d.active_group_idx.min(d.groups.len().saturating_sub(1));
            let g = &mut d.groups[g_idx];
            let p_idx = g.active_pattern_idx.min(g.patterns.len().saturating_sub(1));
            let pat = &mut g.patterns[p_idx];
            if let Some(pos) = pat.notes.iter().position(|n| {
                n.sound_idx == sound_idx && (n.step - step).abs() < 0.1 && n.pitch == pitch
            }) {
                pat.notes.remove(pos);
            } else {
                pat.notes.push(NoteEvent {
                    sound_idx,
                    step,
                    len_steps: d.quantize.step_len(),
                    pitch,
                    velocity: velocity.clamp(1, 127),
                });
            }
        });
    }

    pub fn insert_fx_slot(&mut self, plugin: SlotPlugin) {
        self.apply_tx("Insert Slot", |d| {
            let g_idx = d.active_group_idx.min(d.groups.len().saturating_sub(1));
            let s_idx = d.active_sound_idx.min(d.groups[g_idx].sounds.len().saturating_sub(1));
            let slots = match d.slot_scope {
                SlotScope::Master => &mut d.master_slots,
                SlotScope::Group => &mut d.groups[g_idx].slots,
                SlotScope::Sound => &mut d.groups[g_idx].sounds[s_idx].slots,
            };
            slots.push(InsertSlot::new(plugin));
            d.active_slot_idx = slots.len().saturating_sub(1);
        });
    }

    /// Assigns an audio sample file to `sound_idx` (0..16) as an undoable transaction
    /// and ensures a `SlotPlugin::Sampler` slot is configured on that Sound.
    pub fn assign_sample_to_sound(
        &mut self,
        sound_idx: usize,
        path: PathBuf,
        display_name: Option<String>,
    ) {
        let label = display_name.unwrap_or_else(|| file_stem_label(&path));
        self.apply_tx(format!("Assign Sample {label}"), |d| {
            let g_idx = d.active_group_idx.min(d.groups.len().saturating_sub(1));
            let s_idx = sound_idx.min(d.groups[g_idx].sounds.len().saturating_sub(1));
            let snd = &mut d.groups[g_idx].sounds[s_idx];
            snd.sample_path = Some(path.clone());
            snd.name = truncate_label(&label, 24);
            if let Some(SlotPlugin::Sampler { sample_path, .. }) = snd
                .slots
                .iter_mut()
                .map(|sl| &mut sl.plugin)
                .find(|p| matches!(p, SlotPlugin::Sampler { .. }))
            {
                *sample_path = Some(path.clone());
            } else {
                let mut sl = InsertSlot::new(SlotPlugin::default_sampler(
                    snd.voice_kind,
                    Some(path.clone()),
                ));
                sl.preset_name = truncate_label(&label, 20);
                snd.slots.insert(0, sl);
            }
            d.active_sound_idx = s_idx;
        });
    }

    /// Loads up to 16 audio files (`.wav`, `.ogg`, `.flac`, `.mp3`) from `folder` into Sounds 1..16
    /// of the active Group as an undoable transaction.
    pub fn load_folder_to_kit(&mut self, folder: &Path) -> Result<usize, String> {
        if !folder.is_dir() {
            return Err(format!("Folder does not exist: {}", folder.display()));
        }
        let mut audio_files = collect_folder_audio_files(folder, SOUNDS_PER_GROUP);
        if audio_files.is_empty() {
            return Err(format!(
                "No .wav/.ogg/.flac/.mp3 files found in {}",
                folder.display()
            ));
        }
        audio_files.truncate(SOUNDS_PER_GROUP);
        let loaded_count = audio_files.len();
        let kit_name = folder
            .file_name()
            .and_then(|n| n.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("Folder Kit")
            .to_string();

        self.apply_tx(format!("Load Folder Kit ({loaded_count})"), |d| {
            let g_idx = d.active_group_idx.min(d.groups.len().saturating_sub(1));
            d.groups[g_idx].name = truncate_label(&kit_name, 24);
            for (s_idx, path) in audio_files.iter().enumerate() {
                if s_idx >= d.groups[g_idx].sounds.len() {
                    break;
                }
                let lbl = truncate_label(&file_stem_label(path), 24);
                let snd = &mut d.groups[g_idx].sounds[s_idx];
                snd.sample_path = Some(path.clone());
                snd.name = lbl.clone();
                if let Some(SlotPlugin::Sampler { sample_path, .. }) = snd
                    .slots
                    .iter_mut()
                    .map(|sl| &mut sl.plugin)
                    .find(|p| matches!(p, SlotPlugin::Sampler { .. }))
                {
                    *sample_path = Some(path.clone());
                } else {
                    let mut sl = InsertSlot::new(SlotPlugin::default_sampler(
                        snd.voice_kind,
                        Some(path.clone()),
                    ));
                    sl.preset_name = truncate_label(&lbl, 20);
                    snd.slots.insert(0, sl);
                }
            }
        });
        Ok(loaded_count)
    }

    /// Saves the project cleanly to `.forage` JSON (atomic temp-file write + rename).
    pub fn save_to_file(&mut self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("Failed creating project folder: {e}"))?;
            }
        }
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("Project")
            .trim_end_matches(" *")
            .to_string();
        self.data.title = stem;
        self.data.dirty = false;

        let payload = ForageProjectFile {
            schema: FORAGE_PROJECT_SCHEMA.to_string(),
            project: self.data.clone(),
        };
        let json = serde_json::to_string_pretty(&payload)
            .map_err(|e| format!("Project serialize error: {e}"))?;

        let tmp_path = path.with_extension("forage.tmp");
        std::fs::write(&tmp_path, json.as_bytes())
            .map_err(|e| format!("Failed writing temp project {}: {e}", tmp_path.display()))?;
        if path.exists() {
            let _ = std::fs::remove_file(path);
        }
        std::fs::rename(&tmp_path, path)
            .map_err(|e| format!("Failed saving project {}: {e}", path.display()))?;
        Ok(())
    }

    /// Opens a `.forage` (or raw `ProjectData`) JSON project file.
    pub fn load_from_file(path: &Path) -> Result<Self, String> {
        let raw = std::fs::read_to_string(path)
            .map_err(|e| format!("Failed reading project {}: {e}", path.display()))?;
        let mut data = if let Ok(wrapped) = serde_json::from_str::<ForageProjectFile>(&raw) {
            wrapped.project
        } else {
            serde_json::from_str::<ProjectData>(&raw)
                .map_err(|e| format!("Invalid .forage project JSON: {e}"))?
        };
        data.dirty = false;
        Ok(Self {
            data,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        })
    }

    // -----------------------------------------------------------------------
    // Song Arranger Section Edits (Undoable)
    // -----------------------------------------------------------------------

    pub fn add_section(&mut self, scene_idx: usize) {
        self.apply_tx("Add Section", |d| {
            let safe_scene = scene_idx.min(d.scenes.len().saturating_sub(1));
            let bars = d
                .scenes
                .get(safe_scene)
                .map(|s| s.length_bars)
                .unwrap_or(2.0);
            let num = d.sections.len() + 1;
            d.sections.push(SongSection {
                name: format!("Section {num}"),
                scene_idx: safe_scene,
                length_bars: bars.max(1.0),
            });
            d.active_section_idx = d.sections.len().saturating_sub(1);
        });
    }

    pub fn duplicate_section(&mut self, section_idx: usize) {
        if section_idx >= self.data.sections.len() {
            return;
        }
        self.apply_tx("Duplicate Section", |d| {
            if let Some(src) = d.sections.get(section_idx).cloned() {
                let mut dup = src;
                dup.name = format!("{} Copy", dup.name);
                let insert_at = (section_idx + 1).min(d.sections.len());
                d.sections.insert(insert_at, dup);
                d.active_section_idx = insert_at;
            }
        });
    }

    pub fn resize_section(&mut self, section_idx: usize, length_bars: f32) {
        if section_idx >= self.data.sections.len() {
            return;
        }
        let clamped = length_bars.clamp(0.5, 64.0);
        self.apply_tx("Resize Section", |d| {
            if let Some(sec) = d.sections.get_mut(section_idx) {
                sec.length_bars = clamped;
            }
        });
    }

    pub fn remove_section(&mut self, section_idx: usize) {
        if section_idx >= self.data.sections.len() || self.data.sections.len() <= 1 {
            return;
        }
        self.apply_tx("Remove Section", |d| {
            d.sections.remove(section_idx);
            d.active_section_idx = d.active_section_idx.min(d.sections.len().saturating_sub(1));
            if let Some((s, e)) = d.loop_range_sections {
                let max_i = d.sections.len().saturating_sub(1);
                d.loop_range_sections = Some((s.min(max_i), e.min(max_i)));
            }
        });
    }

    /// Converts a Section's shared Scene reference into unique cloned Patterns per Group
    /// and assigns a dedicated Scene so Arranger clip edits remain independent.
    pub fn convert_section_to_clips(&mut self, section_idx: usize) {
        if section_idx >= self.data.sections.len() {
            return;
        }
        self.apply_tx("Convert Section to Clips", |d| {
            let Some(sec) = d.sections.get(section_idx).cloned() else {
                return;
            };
            let Some(src_scene) = d.scenes.get(sec.scene_idx).cloned() else {
                return;
            };
            let mut new_group_pats = Vec::with_capacity(d.groups.len());
            for (g_idx, grp) in d.groups.iter_mut().enumerate() {
                if let Some(Some(p_idx)) = src_scene.group_patterns.get(g_idx) {
                    if let Some(src_pat) = grp.patterns.get(*p_idx).cloned() {
                        let mut cloned = src_pat;
                        cloned.name = format!("{} [Clip]", cloned.name);
                        cloned.length_bars = sec.length_bars;
                        let new_idx = grp.patterns.len();
                        grp.patterns.push(cloned);
                        new_group_pats.push(Some(new_idx));
                    } else {
                        new_group_pats.push(None);
                    }
                } else {
                    new_group_pats.push(None);
                }
            }
            let new_scene_idx = d.scenes.len();
            d.scenes.push(Scene {
                name: format!("{} Clips", sec.name),
                color_idx: src_scene.color_idx,
                length_bars: sec.length_bars,
                group_patterns: new_group_pats,
            });
            if let Some(sec_mut) = d.sections.get_mut(section_idx) {
                sec_mut.scene_idx = new_scene_idx;
            }
        });
    }

    pub fn loop_sections(&mut self, start_idx: usize, end_idx: usize) {
        if self.data.sections.is_empty() {
            return;
        }
        let max_i = self.data.sections.len().saturating_sub(1);
        let lo = start_idx.min(end_idx).min(max_i);
        let hi = start_idx.max(end_idx).min(max_i);
        self.apply_tx("Loop Sections", |d| {
            d.loop_range_sections = Some((lo, hi));
            d.loop_enabled = true;
        });
    }

    pub fn total_arranger_bars(&self) -> f32 {
        self.data
            .sections
            .iter()
            .map(|s| s.length_bars.max(0.5))
            .sum::<f32>()
            .max(1.0)
    }

    // -----------------------------------------------------------------------
    // Undoable Pattern Tools, Sound Duplication & Palette Coloring
    // -----------------------------------------------------------------------

    pub fn quantize_pattern(&mut self, pct: f32) {
        let strength = (pct / 100.0).clamp(0.0, 1.0);
        self.apply_tx(format!("Quantize {:.0}%", strength * 100.0), |d| {
            let grid = d.quantize.step_len().max(0.25);
            let gi = d.active_group_idx.min(d.groups.len().saturating_sub(1));
            let g = &mut d.groups[gi];
            if g.patterns.is_empty() {
                return;
            }
            let pi = g.active_pattern_idx.min(g.patterns.len() - 1);
            let total = g.patterns[pi].total_steps(d.sig_num) as f32;
            for n in &mut g.patterns[pi].notes {
                let target = ((n.step / grid).round() * grid).clamp(0.0, (total - 0.25).max(0.0));
                n.step += (target - n.step) * strength;
            }
        });
    }

    pub fn humanize_pattern(&mut self) {
        self.apply_tx("Humanize Pattern", |d| {
            let gi = d.active_group_idx.min(d.groups.len().saturating_sub(1));
            let g = &mut d.groups[gi];
            if g.patterns.is_empty() {
                return;
            }
            let pi = g.active_pattern_idx.min(g.patterns.len() - 1);
            let total = g.patterns[pi].total_steps(d.sig_num) as f32;
            for (idx, n) in g.patterns[pi].notes.iter_mut().enumerate() {
                // Deterministic pseudo-random offset in [-0.08, +0.08] steps and [-8, +8] velocity
                let hash = ((idx as u32).wrapping_mul(2654435761)) ^ (n.pitch as u32 * 97);
                let time_norm = ((hash & 0xff) as f32 / 255.0) * 2.0 - 1.0;
                let vel_norm = (((hash >> 8) & 0xff) as f32 / 255.0) * 2.0 - 1.0;
                n.step = (n.step + time_norm * 0.08).clamp(0.0, (total - 0.1).max(0.0));
                let v = n.velocity as i32 + (vel_norm * 8.0).round() as i32;
                n.velocity = v.clamp(1, 127) as u8;
            }
        });
    }

    pub fn double_pattern(&mut self) {
        self.apply_tx("Double Pattern", |d| {
            let gi = d.active_group_idx.min(d.groups.len().saturating_sub(1));
            let sig_num = d.sig_num;
            let g = &mut d.groups[gi];
            if g.patterns.is_empty() {
                return;
            }
            let pi = g.active_pattern_idx.min(g.patterns.len() - 1);
            let pat = &mut g.patterns[pi];
            if pat.length_bars >= 16.0 {
                return;
            }
            let old_steps = pat.total_steps(sig_num) as f32;
            pat.length_bars = (pat.length_bars * 2.0).min(16.0);
            let mut extra = Vec::with_capacity(pat.notes.len());
            for n in &pat.notes {
                let mut cloned = n.clone();
                cloned.step += old_steps;
                extra.push(cloned);
            }
            pat.notes.extend(extra);
            for lane in &mut pat.mod_lanes {
                let mut extra_pts = Vec::with_capacity(lane.points.len());
                for pt in &lane.points {
                    extra_pts.push(ModPoint {
                        step: pt.step + old_steps,
                        value: pt.value,
                    });
                }
                lane.points.extend(extra_pts);
            }
        });
    }

    pub fn clear_pattern(&mut self) {
        self.apply_tx("Clear Pattern", |d| {
            let gi = d.active_group_idx.min(d.groups.len().saturating_sub(1));
            let g = &mut d.groups[gi];
            if g.patterns.is_empty() {
                return;
            }
            let pi = g.active_pattern_idx.min(g.patterns.len() - 1);
            g.patterns[pi].notes.clear();
            for lane in &mut g.patterns[pi].mod_lanes {
                lane.points.clear();
            }
        });
    }

    pub fn duplicate_sound(&mut self, src_idx: usize, dst_idx: usize) {
        if src_idx == dst_idx || src_idx >= SOUNDS_PER_GROUP || dst_idx >= SOUNDS_PER_GROUP {
            return;
        }
        self.apply_tx(
            format!("Duplicate Sound {} -> {}", src_idx + 1, dst_idx + 1),
            |d| {
                let gi = d.active_group_idx.min(d.groups.len().saturating_sub(1));
                let g = &mut d.groups[gi];
                if src_idx < g.sounds.len() && dst_idx < g.sounds.len() {
                    let mut cloned = g.sounds[src_idx].clone();
                    cloned.index = dst_idx;
                    if cloned.name == format!("Sound {}", src_idx + 1) {
                        cloned.name = format!("Sound {}", dst_idx + 1);
                    } else {
                        cloned.name = format!("{} Copy", cloned.name);
                    }
                    g.sounds[dst_idx] = cloned;
                    d.active_sound_idx = dst_idx;
                }
            },
        );
    }

    pub fn set_color(&mut self, target: ColorTarget, color_idx: usize) {
        let pal_idx = color_idx % 17;
        self.apply_tx("Set Color", |d| match target {
            ColorTarget::Group(gi) => {
                if let Some(g) = d.groups.get_mut(gi) {
                    g.color_idx = pal_idx;
                    for s in &mut g.sounds {
                        s.color_idx = pal_idx;
                    }
                }
            }
            ColorTarget::Sound {
                group_idx,
                sound_idx,
            } => {
                if let Some(s) = d
                    .groups
                    .get_mut(group_idx)
                    .and_then(|g| g.sounds.get_mut(sound_idx))
                {
                    s.color_idx = pal_idx;
                }
            }
            ColorTarget::Scene(si) => {
                if let Some(sc) = d.scenes.get_mut(si) {
                    sc.color_idx = pal_idx;
                }
            }
        });
    }

    // -----------------------------------------------------------------------
    // Multi-Lane Modulation Editing (Undoable)
    // -----------------------------------------------------------------------

    pub fn add_modulation_lane(&mut self, name: impl Into<String>, min_val: f32, max_val: f32) {
        let lane_name = name.into();
        self.apply_tx(format!("Add Mod Lane {lane_name}"), |d| {
            let gi = d.active_group_idx.min(d.groups.len().saturating_sub(1));
            let g = &mut d.groups[gi];
            if g.patterns.is_empty() {
                g.patterns.push(Pattern::empty("Pattern 1"));
            }
            let pi = g.active_pattern_idx.min(g.patterns.len() - 1);
            let pat = &mut g.patterns[pi];
            pat.mod_lanes.push(ModulationLane {
                name: lane_name,
                min_val,
                max_val: max_val.max(min_val + 1e-4),
                points: Vec::new(),
            });
            pat.active_mod_lane = pat.mod_lanes.len().saturating_sub(1);
        });
    }

    pub fn remove_modulation_lane(&mut self, lane_idx: usize) {
        if lane_idx == 0 {
            return; // Keep default Velocity lane
        }
        self.apply_tx("Remove Mod Lane", |d| {
            let gi = d.active_group_idx.min(d.groups.len().saturating_sub(1));
            let g = &mut d.groups[gi];
            if let Some(pat) = g.patterns.get_mut(g.active_pattern_idx) {
                if lane_idx < pat.mod_lanes.len() {
                    pat.mod_lanes.remove(lane_idx);
                    pat.active_mod_lane = pat
                        .active_mod_lane
                        .min(pat.mod_lanes.len().saturating_sub(1));
                }
            }
        });
    }

    pub fn set_active_modulation_lane(&mut self, lane_idx: usize) {
        let gi = self.data.active_group_idx.min(self.data.groups.len().saturating_sub(1));
        let g = &mut self.data.groups[gi];
        if let Some(pat) = g.patterns.get_mut(g.active_pattern_idx) {
            if lane_idx < pat.mod_lanes.len() {
                pat.active_mod_lane = lane_idx;
            }
        }
    }

    pub fn set_modulation_point(&mut self, lane_idx: usize, step: f32, value: f32) {
        self.apply_tx("Edit Modulation", |d| {
            let gi = d.active_group_idx.min(d.groups.len().saturating_sub(1));
            let g = &mut d.groups[gi];
            if let Some(pat) = g.patterns.get_mut(g.active_pattern_idx) {
                if let Some(lane) = pat.mod_lanes.get_mut(lane_idx) {
                    let clamped_step = step.max(0.0);
                    let clamped_val = value.clamp(lane.min_val, lane.max_val);
                    if let Some(pt) = lane
                        .points
                        .iter_mut()
                        .find(|p| (p.step - clamped_step).abs() < 0.25)
                    {
                        pt.step = clamped_step;
                        pt.value = clamped_val;
                    } else {
                        lane.points.push(ModPoint {
                            step: clamped_step,
                            value: clamped_val,
                        });
                        lane.points.sort_by(|a, b| a.step.total_cmp(&b.step));
                    }
                }
            }
        });
    }

    pub fn erase_modulation_points_in_range(
        &mut self,
        lane_idx: usize,
        start_step: f32,
        end_step: f32,
    ) {
        let lo = start_step.min(end_step);
        let hi = start_step.max(end_step);
        self.apply_tx("Erase Modulation", |d| {
            let gi = d.active_group_idx.min(d.groups.len().saturating_sub(1));
            let g = &mut d.groups[gi];
            if let Some(pat) = g.patterns.get_mut(g.active_pattern_idx) {
                if let Some(lane) = pat.mod_lanes.get_mut(lane_idx) {
                    lane.points.retain(|p| p.step < lo || p.step > hi);
                }
            }
        });
    }

    pub fn clear_modulation_lane(&mut self, lane_idx: usize) {
        self.apply_tx("Clear Modulation Lane", |d| {
            let gi = d.active_group_idx.min(d.groups.len().saturating_sub(1));
            let g = &mut d.groups[gi];
            if let Some(pat) = g.patterns.get_mut(g.active_pattern_idx) {
                if let Some(lane) = pat.mod_lanes.get_mut(lane_idx) {
                    lane.points.clear();
                }
            }
        });
    }

    // -----------------------------------------------------------------------
    // Sampling: Slice Detection, Apply to Group, Zones, Macros & Routing
    // -----------------------------------------------------------------------

    pub fn detect_slices_on_active(
        &mut self,
        buf: &SampleBuffer,
        sensitivity: f32,
        grid_count: Option<usize>,
    ) -> Vec<usize> {
        let slices = match grid_count {
            Some(n) => compute_grid_slices(buf, n.max(1)),
            None => detect_transient_slices(buf, sensitivity),
        };
        self.apply_tx("Detect Slices", |d| {
            let gi = d.active_group_idx.min(d.groups.len().saturating_sub(1));
            let si = d.active_sound_idx.min(d.groups[gi].sounds.len().saturating_sub(1));
            d.groups[gi].sounds[si].active_slices = slices.clone();
        });
        slices
    }

    /// Maps `active_sound().active_slices` onto Sounds `0..N` of the active Group
    /// (with choke group 1 so slices cut each other cleanly) and optionally stores
    /// trimmed slice buffers into `bank`. Returns the number of pads populated.
    pub fn apply_slices_to_group(
        &mut self,
        source_buf: &SampleBuffer,
        mut bank: Option<&mut SampleBank>,
    ) -> usize {
        let mut slices = self.active_sound().active_slices.clone();
        if slices.is_empty() && source_buf.frames > 0 {
            slices = vec![0];
        }
        slices.sort_unstable();
        slices.dedup();
        slices.retain(|&f| f < source_buf.frames);
        if slices.is_empty() {
            return 0;
        }
        let slice_count = slices.len().min(SOUNDS_PER_GROUP);
        let base_stem = file_stem_label(&source_buf.path);

        self.apply_tx(format!("Apply {slice_count} Slices to Group"), |d| {
            let gi = d.active_group_idx.min(d.groups.len().saturating_sub(1));
            let g = &mut d.groups[gi];
            for idx in 0..slice_count {
                let start_frame = slices[idx];
                let end_frame = slices
                    .get(idx + 1)
                    .copied()
                    .unwrap_or(source_buf.frames)
                    .clamp(start_frame + 1, source_buf.frames);
                let slice_path = source_buf
                    .path
                    .with_file_name(format!("{base_stem}_slice_{:02}.wav", idx + 1));

                if let Some(b) = bank.as_deref_mut() {
                    let mut sliced_buf = trim_buffer(source_buf, start_frame, end_frame);
                    sliced_buf.path = slice_path.clone();
                    b.insert(sliced_buf);
                }

                if let Some(snd) = g.sounds.get_mut(idx) {
                    let used_path = if bank.is_some() {
                        slice_path.clone()
                    } else {
                        source_buf.path.clone()
                    };
                    snd.name = truncate_label(&format!("{base_stem} {}", idx + 1), 24);
                    snd.sample_path = Some(used_path.clone());
                    snd.choke_group = 1;
                    snd.zones = ZoneMap {
                        zones: vec![ZoneEntry {
                            sample_path: used_path.clone(),
                            root_note: snd.base_note,
                            low_note: 0,
                            high_note: 127,
                            low_vel: 1,
                            high_vel: 127,
                            loop_enabled: false,
                            loop_start: if bank.is_some() { 0 } else { start_frame },
                            loop_end: if bank.is_some() {
                                end_frame - start_frame
                            } else {
                                end_frame
                            },
                            ..Default::default()
                        }],
                    };
                    if let Some(SlotPlugin::Sampler { sample_path, .. }) = snd
                        .slots
                        .iter_mut()
                        .map(|sl| &mut sl.plugin)
                        .find(|p| matches!(p, SlotPlugin::Sampler { .. }))
                    {
                        *sample_path = Some(used_path);
                    } else {
                        snd.slots.insert(
                            0,
                            InsertSlot::new(SlotPlugin::default_sampler(
                                snd.voice_kind,
                                Some(used_path),
                            )),
                        );
                    }
                }
            }
        });
        slice_count
    }

    pub fn add_zone_to_active(&mut self, zone: ZoneEntry) {
        self.apply_tx("Add Sampler Zone", |d| {
            let gi = d.active_group_idx.min(d.groups.len().saturating_sub(1));
            let si = d.active_sound_idx.min(d.groups[gi].sounds.len().saturating_sub(1));
            d.groups[gi].sounds[si].zones.zones.push(zone);
        });
    }

    pub fn remove_zone_from_active(&mut self, zone_idx: usize) {
        self.apply_tx("Remove Sampler Zone", |d| {
            let gi = d.active_group_idx.min(d.groups.len().saturating_sub(1));
            let si = d.active_sound_idx.min(d.groups[gi].sounds.len().saturating_sub(1));
            let zones = &mut d.groups[gi].sounds[si].zones.zones;
            if zone_idx < zones.len() {
                zones.remove(zone_idx);
            }
        });
    }

    pub fn set_sound_choke_group(&mut self, sound_idx: usize, choke_group: u8) {
        self.apply_tx("Set Choke Group", |d| {
            let gi = d.active_group_idx.min(d.groups.len().saturating_sub(1));
            if let Some(snd) = d.groups[gi].sounds.get_mut(sound_idx) {
                snd.choke_group = choke_group.min(8);
            }
        });
    }

    pub fn set_sound_link_group(&mut self, sound_idx: usize, link_group: u8) {
        self.apply_tx("Set Link Group", |d| {
            let gi = d.active_group_idx.min(d.groups.len().saturating_sub(1));
            if let Some(snd) = d.groups[gi].sounds.get_mut(sound_idx) {
                snd.link_group = link_group.min(8);
            }
        });
    }

    pub fn bind_macro(&mut self, scope: SlotScope, binding: MacroBinding) {
        self.apply_tx(format!("Bind Macro {}", binding.name), |d| match scope {
            SlotScope::Master => d.master_macros.push(binding),
            SlotScope::Group => {
                let gi = d.active_group_idx.min(d.groups.len().saturating_sub(1));
                d.groups[gi].macros.push(binding);
            }
            SlotScope::Sound => {
                let gi = d.active_group_idx.min(d.groups.len().saturating_sub(1));
                let si = d.active_sound_idx.min(d.groups[gi].sounds.len().saturating_sub(1));
                d.groups[gi].sounds[si].macros.push(binding);
            }
        });
    }

    pub fn set_macro_value(&mut self, scope: SlotScope, macro_idx: usize, value_norm: f32) {
        let val = value_norm.clamp(0.0, 1.0);
        self.apply_tx("Adjust Macro", |d| {
            let binding_opt = match scope {
                SlotScope::Master => d.master_macros.get_mut(macro_idx).map(|m| {
                    m.value_norm = val;
                    m.clone()
                }),
                SlotScope::Group => {
                    let gi = d.active_group_idx.min(d.groups.len().saturating_sub(1));
                    d.groups[gi].macros.get_mut(macro_idx).map(|m| {
                        m.value_norm = val;
                        m.clone()
                    })
                }
                SlotScope::Sound => {
                    let gi = d.active_group_idx.min(d.groups.len().saturating_sub(1));
                    let si = d.active_sound_idx.min(d.groups[gi].sounds.len().saturating_sub(1));
                    d.groups[gi].sounds[si].macros.get_mut(macro_idx).map(|m| {
                        m.value_norm = val;
                        m.clone()
                    })
                }
            };
            if let Some(m) = binding_opt {
                let mapped = m.mapped_norm();
                let gi = d.active_group_idx.min(d.groups.len().saturating_sub(1));
                let slot_opt = match m.target_scope {
                    SlotScope::Master => d.master_slots.get_mut(m.target_slot_idx),
                    SlotScope::Group => d.groups[gi].slots.get_mut(m.target_slot_idx),
                    SlotScope::Sound => d.groups[gi]
                        .sounds
                        .get_mut(m.target_sound_idx)
                        .and_then(|s| s.slots.get_mut(m.target_slot_idx)),
                };
                if let Some(slot) = slot_opt {
                    slot.plugin.set_param_norm(m.target_param_idx, mapped);
                }
            }
        });
    }

    pub fn export_active_pattern_midi_bytes(&self) -> Vec<u8> {
        export_pattern_midi_bytes(
            self.active_pattern(),
            self.data.bpm,
            self.data.sig_num,
            self.data.sig_den,
        )
    }
}

/// Applies a non-destructive `SampleEditOp` onto a `SampleEditStack` (undoable/redoable).
pub fn apply_sample_edit(stack: &mut SampleEditStack, op: SampleEditOp) -> Arc<SampleBuffer> {
    let cur = stack.current();
    let next = match op {
        SampleEditOp::Trim {
            start_frame,
            end_frame,
        } => trim_buffer(cur, start_frame, end_frame),
        SampleEditOp::Normalize { target_peak } => normalize_buffer(cur, target_peak),
        SampleEditOp::Reverse => reverse_buffer(cur),
        SampleEditOp::FadeIn { frames } => fade_in_buffer(cur, frames),
        SampleEditOp::FadeOut { frames } => fade_out_buffer(cur, frames),
        SampleEditOp::Silence {
            start_frame,
            end_frame,
        } => silence_range(cur, start_frame, end_frame),
    };
    stack.apply(next);
    Arc::clone(stack.current())
}

fn push_midi_vlq(out: &mut Vec<u8>, mut val: u32) {
    let mut buf = [0u8; 5];
    let mut idx = 0usize;
    buf[idx] = (val & 0x7F) as u8;
    val >>= 7;
    while val > 0 {
        idx += 1;
        buf[idx] = ((val & 0x7F) as u8) | 0x80;
        val >>= 7;
    }
    for i in (0..=idx).rev() {
        out.push(buf[i]);
    }
}

/// Exports a `Pattern` as a Standard MIDI File (SMF Format 0, 480 PPQ) byte vector (`MThd` + `MTrk`).
pub fn export_pattern_midi_bytes(
    pattern: &Pattern,
    bpm: f32,
    sig_num: u8,
    sig_den: u8,
) -> Vec<u8> {
    const PPQ: u16 = 480;
    const TICKS_PER_STEP: f32 = PPQ as f32 / 4.0; // 120 ticks per 16th-note step

    let mut events: Vec<(u32, u8, u8, u8)> = Vec::with_capacity(pattern.notes.len() * 2);
    for n in &pattern.notes {
        let ch = (n.sound_idx as u8) & 0x0F;
        let on_tick = (n.step.max(0.0) * TICKS_PER_STEP).round() as u32;
        let len_ticks = (n.len_steps.max(0.1) * TICKS_PER_STEP).round().max(1.0) as u32;
        let off_tick = on_tick.saturating_add(len_ticks);
        let pitch = n.pitch.min(127);
        let vel = n.velocity.clamp(1, 127);
        events.push((on_tick, 0x90 | ch, pitch, vel));
        events.push((off_tick, 0x80 | ch, pitch, 0));
    }
    // Sort by tick, placing NoteOff before NoteOn on identical ticks
    events.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| (a.1 & 0xF0).cmp(&(b.1 & 0xF0)))
            .then_with(|| a.2.cmp(&b.2))
    });

    let mut track = Vec::new();
    // Tempo meta event at tick 0
    let us_per_quarter = (60_000_000.0 / bpm.clamp(20.0, 320.0) as f64).round() as u32;
    track.extend_from_slice(&[
        0x00,
        0xFF,
        0x51,
        0x03,
        ((us_per_quarter >> 16) & 0xFF) as u8,
        ((us_per_quarter >> 8) & 0xFF) as u8,
        (us_per_quarter & 0xFF) as u8,
    ]);
    // Time signature meta event at tick 0
    let den_pow = sig_den.max(1).trailing_zeros() as u8;
    track.extend_from_slice(&[0x00, 0xFF, 0x58, 0x04, sig_num.max(1), den_pow, 24, 8]);
    // Track name meta event
    let name_bytes = pattern.name.as_bytes();
    let name_len = name_bytes.len().min(127);
    track.extend_from_slice(&[0x00, 0xFF, 0x03]);
    push_midi_vlq(&mut track, name_len as u32);
    track.extend_from_slice(&name_bytes[..name_len]);

    let mut last_tick = 0u32;
    for (tick, status, d1, d2) in events {
        let delta = tick.saturating_sub(last_tick);
        last_tick = tick;
        push_midi_vlq(&mut track, delta);
        track.push(status);
        track.push(d1);
        track.push(d2);
    }
    // End of Track
    track.extend_from_slice(&[0x00, 0xFF, 0x2F, 0x00]);

    let mut smf = Vec::with_capacity(14 + 8 + track.len());
    smf.extend_from_slice(b"MThd");
    smf.extend_from_slice(&6u32.to_be_bytes());
    smf.extend_from_slice(&0u16.to_be_bytes()); // Format 0
    smf.extend_from_slice(&1u16.to_be_bytes()); // 1 track
    smf.extend_from_slice(&PPQ.to_be_bytes());
    smf.extend_from_slice(b"MTrk");
    smf.extend_from_slice(&(track.len() as u32).to_be_bytes());
    smf.extend_from_slice(&track);
    smf
}

/// Writes a `Pattern` as a Standard MIDI File (`.mid`) atomically.
pub fn write_pattern_midi_file(
    path: &Path,
    pattern: &Pattern,
    bpm: f32,
    sig_num: u8,
    sig_den: u8,
) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Failed creating MIDI directory: {e}"))?;
        }
    }
    let bytes = export_pattern_midi_bytes(pattern, bpm, sig_num, sig_den);
    let tmp = path.with_extension("mid.tmp");
    std::fs::write(&tmp, &bytes)
        .map_err(|e| format!("Failed writing temp MIDI {}: {e}", tmp.display()))?;
    if path.exists() {
        let _ = std::fs::remove_file(path);
    }
    std::fs::rename(&tmp, path)
        .map_err(|e| format!("Failed saving MIDI {}: {e}", path.display()))?;
    Ok(())
}

pub const FORAGE_PROJECT_SCHEMA: &str = "combine.forage.project.v1";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ForageProjectFile {
    pub schema: String,
    pub project: ProjectData,
}

fn file_stem_label(path: &Path) -> String {
    path.file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .or_else(|| path.file_name().and_then(|s| s.to_str()))
        .unwrap_or("Sample")
        .to_string()
}

fn truncate_label(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

fn collect_folder_audio_files(folder: &Path, limit: usize) -> Vec<PathBuf> {
    let mut direct = Vec::new();
    let mut subdirs = Vec::new();
    if let Ok(rd) = std::fs::read_dir(folder) {
        for entry in rd.flatten() {
            let p = entry.path();
            if p.is_file() && is_supported_audio_path(&p) {
                direct.push(p);
            } else if p.is_dir() {
                subdirs.push(p);
            }
        }
    }
    direct.sort();
    if !direct.is_empty() {
        direct.truncate(limit);
        return direct;
    }
    subdirs.sort();
    let mut nested = Vec::new();
    for sd in subdirs {
        if let Ok(rd) = std::fs::read_dir(sd) {
            let mut files: Vec<PathBuf> = rd
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_file() && is_supported_audio_path(p))
                .collect();
            files.sort();
            nested.extend(files);
            if nested.len() >= limit {
                break;
            }
        }
    }
    nested.truncate(limit);
    nested
}

// ---------------------------------------------------------------------------
// Browser State (Library + Files)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BrowserTab {
    Library,
    Files,
    Crate,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BrowserCategory {
    Projects,
    Groups,
    Sounds,
    Instruments,
    Fx,
    Loops,
    Samples,
}

impl BrowserCategory {
    pub const ALL: [Self; 7] = [
        Self::Projects,
        Self::Groups,
        Self::Sounds,
        Self::Instruments,
        Self::Fx,
        Self::Loops,
        Self::Samples,
    ];

    pub const fn all_label(self) -> &'static str {
        match self {
            Self::Projects => "All Projects",
            Self::Groups => "All Groups",
            Self::Sounds => "All Sounds",
            Self::Instruments => "All Instruments",
            Self::Fx => "All FX",
            Self::Loops => "All Loops",
            Self::Samples => "All Samples",
        }
    }
}

pub const SAMPLE_TYPE_TAGS: [&str; 9] = [
    "Kick", "Snare", "Hihat", "Perc", "Clap", "Bass", "Synth", "Loops", "FX",
];

#[derive(Clone, Debug)]
pub struct BrowserItem {
    pub name: String,
    pub category: BrowserCategory,
    pub type_tag: &'static str,
    pub tags: Vec<&'static str>,
    pub is_user: bool,
    pub favorite: bool,
    pub kit_bpm: f32,
    pub color_idx: usize,
    pub fx_preset: Option<SlotPlugin>,
    pub sample_path: Option<PathBuf>,
}

impl BrowserItem {
    pub fn has_tag(&self, tag: &str) -> bool {
        self.type_tag.eq_ignore_ascii_case(tag)
            || self.tags.iter().any(|t| t.eq_ignore_ascii_case(tag))
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ForageBrowserPrefs {
    #[serde(default)]
    pub favorite_paths: Vec<String>,
    #[serde(default)]
    pub favorite_names: Vec<String>,
    #[serde(default)]
    pub user_folders: Vec<PathBuf>,
}

#[derive(Clone, Debug)]
pub struct FileEntry {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CrateTrackEntry {
    pub uid_hex: String,
    pub title: String,
    pub artist: String,
    pub bpm: Option<f64>,
    pub key: String,
    pub file_name: String,
}

#[derive(Clone, Debug)]
pub struct BrowserState {
    pub open: bool,
    pub tab: BrowserTab,
    pub category: BrowserCategory,
    pub user_mode: bool,
    pub product_drawer_open: bool,
    pub types_expanded: bool,
    pub active_type_tag: Option<&'static str>,
    pub search_query: String,
    pub favorites_only: bool,
    pub items: Vec<BrowserItem>,
    pub selected_item_idx: Option<usize>,
    pub files_dir: PathBuf,
    pub files_entries: Vec<FileEntry>,
    pub selected_file_idx: Option<usize>,
    pub crate_db_path: PathBuf,
    pub crate_query: String,
    pub crate_tracks: Vec<CrateTrackEntry>,
    pub crate_total_tracks: u64,
    pub crate_status: Option<String>,
    pub selected_crate_idx: Option<usize>,
    pub crate_loaded_once: bool,
    pub prehear_enabled: bool,
    pub prehear_volume: f32,
    pub routing_on_load: bool,
    pub load_patterns: bool,
    pub show_info: bool,
    pub library_roots: Vec<PathBuf>,
    pub user_folders: Vec<PathBuf>,
    pub prefs_path: PathBuf,
    pub library_paths_json: PathBuf,
    pub indexed_sample_count: usize,
    pub library_scanning: bool,
    pub favorite_paths: HashSet<String>,
    pub favorite_names: HashSet<String>,
}

impl Default for BrowserState {
    fn default() -> Self {
        let mut items = Vec::new();
        let kits = [
            ("3l3ktr0 Kit", "Kits", true, 128.0, 1),
            ("8-Ball Kit", "Kits", false, 94.0, 2),
            ("808 Kit", "Kits", true, 120.0, 0),
            ("808 Southern Kit", "Kits", false, 136.0, 3),
            ("909 Kit", "Kits", true, 126.0, 1),
            ("Acid Techno Autumn Kit", "Kits", false, 134.0, 5),
            ("Afterhours Early Direct Kit", "Kits", false, 122.0, 10),
            ("Afterhours Early Vintage Kit", "Kits", false, 118.0, 11),
            ("Analog Late Direct Kit", "Kits", false, 124.0, 7),
            ("Analog Late Vintage Kit", "Kits", false, 120.0, 8),
            ("Basement Open Direct Kit", "Kits", false, 96.0, 4),
            ("Basement Open Vintage Kit", "Kits", false, 92.0, 6),
            ("Boom Bap Tight Direct Kit", "Kits", false, 90.0, 2),
            ("Boom Bap Tight Vintage Kit", "Kits", false, 88.0, 1),
            ("Breakbeat Ebony Kit", "Kits", false, 138.0, 12),
            ("Crate Diggers A Kit", "Kits", true, 93.0, 3),
            ("Crate Diggers B Kit", "Kits", false, 95.0, 9),
            ("Detroit Accent Kit", "Kits", false, 130.0, 10),
            ("Deep Sub Pulse Kit", "Kits", false, 124.0, 11),
            ("Dusty Vinyl Kit", "Kits", false, 86.0, 2),
            ("Electric Reverb Kit", "Multi FX", false, 120.0, 13),
            ("FM Alkaloid Kit", "Kits", false, 128.0, 8),
            ("Future Garage Kit", "Kits", false, 132.0, 7),
            ("Hardwave Fighter Kit", "Kits", false, 140.0, 14),
            ("House Classic Kit", "Kits", true, 124.0, 5),
            ("Lo-Fi Tape Kit", "Loops", false, 82.0, 4),
            ("Minimal Clicks Kit", "MIDI Ext.", false, 125.0, 9),
            ("Warehouse Dub Kit", "Multi FX", false, 126.0, 15),
        ];
        for (name, tag, fav, bpm, col) in kits {
            items.push(BrowserItem {
                name: name.into(),
                category: BrowserCategory::Groups,
                type_tag: tag,
                tags: vec![tag],
                is_user: false,
                favorite: fav,
                kit_bpm: bpm,
                color_idx: col,
                fx_preset: None,
                sample_path: None,
            });
        }
        // FX Presets
        for (name, tag, plugin) in [
            (
                "Freq Shifter — Stereo Spiral",
                "Multi FX",
                SlotPlugin::FreqShifter(FreqShifterParams::default()),
            ),
            (
                "Reflex — Early Diffusion Room",
                "Multi FX",
                SlotPlugin::Reflex(ReflexParams::default()),
            ),
            (
                "4-Band Console EQ",
                "Multi FX",
                SlotPlugin::Eq(EqParams::default()),
            ),
        ] {
            items.push(BrowserItem {
                name: name.into(),
                category: BrowserCategory::Fx,
                type_tag: tag,
                tags: vec![tag, "FX"],
                is_user: false,
                favorite: true,
                kit_bpm: 120.0,
                color_idx: 1,
                fx_preset: Some(plugin),
                sample_path: None,
            });
        }
        // Instruments / Loops / Samples / Sounds / Projects
        for (cat, name, tag) in [
            (BrowserCategory::Projects, "Combine Demo Beat (120 BPM)", "Kits"),
            (BrowserCategory::Projects, "Warehouse Session 128", "Multi FX"),
            (BrowserCategory::Sounds, "Sub Bass 808 Long", "Kits"),
            (BrowserCategory::Sounds, "Snappy Rimshot", "Kits"),
            (BrowserCategory::Instruments, "PolySynth Warm Pad", "Multi FX"),
            (BrowserCategory::Instruments, "Acid 303 Saw", "MIDI Ext."),
            (BrowserCategory::Loops, "120_Dusty_Top_Loop.wav", "Loops"),
            (BrowserCategory::Samples, "Kick_Analog_Punch.wav", "Kits"),
        ] {
            items.push(BrowserItem {
                name: name.into(),
                category: cat,
                type_tag: tag,
                tags: vec![tag],
                is_user: false,
                favorite: false,
                kit_bpm: 120.0,
                color_idx: 2,
                fx_preset: None,
                sample_path: None,
            });
        }

        let files_dir = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("C:\\"));
        let crate_db_path = default_crate_db_path();
        let prefs_path = default_favorites_json_path();
        let library_paths_json = default_library_paths_json_path();
        let mut st = Self {
            open: true,
            tab: BrowserTab::Library,
            category: BrowserCategory::Groups,
            user_mode: false,
            product_drawer_open: false,
            types_expanded: true,
            active_type_tag: None,
            search_query: String::new(),
            favorites_only: false,
            items,
            selected_item_idx: Some(0),
            files_dir,
            files_entries: Vec::new(),
            selected_file_idx: None,
            crate_db_path,
            crate_query: String::new(),
            crate_tracks: Vec::new(),
            crate_total_tracks: 0,
            crate_status: None,
            selected_crate_idx: None,
            crate_loaded_once: false,
            prehear_enabled: true,
            prehear_volume: 0.78,
            routing_on_load: false,
            load_patterns: true,
            show_info: false,
            library_roots: Vec::new(),
            user_folders: Vec::new(),
            prefs_path,
            library_paths_json,
            indexed_sample_count: 0,
            library_scanning: false,
            favorite_paths: HashSet::new(),
            favorite_names: HashSet::new(),
        };
        if !cfg!(test) || std::env::var_os("FORAGE_FAVORITES_PATH").is_some() {
            st.load_prefs();
        }
        st.refresh_library_roots();
        st.refresh_files_list();
        st
    }
}

pub fn default_library_paths_json_path() -> PathBuf {
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        let pb = PathBuf::from(local)
            .join("Combine")
            .join("packs")
            .join("library-paths.json");
        if !pb.as_os_str().is_empty() {
            return pb;
        }
    }
    std::env::temp_dir()
        .join("Combine")
        .join("packs")
        .join("library-paths.json")
}

pub fn default_favorites_json_path() -> PathBuf {
    if let Some(override_p) = std::env::var_os("FORAGE_FAVORITES_PATH") {
        let pb = PathBuf::from(override_p);
        if !pb.as_os_str().is_empty() {
            return pb;
        }
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        let pb = PathBuf::from(local)
            .join("Combine")
            .join("forage-favorites.json");
        if !pb.as_os_str().is_empty() {
            return pb;
        }
    }
    std::env::temp_dir()
        .join("Combine")
        .join("forage-favorites.json")
}

pub fn parse_library_paths_json(raw: &str) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(val) = serde_json::from_str::<serde_json::Value>(raw) else {
        return out;
    };
    let push_str = |s: &str, acc: &mut Vec<PathBuf>| {
        let t = s.trim();
        if !t.is_empty() {
            acc.push(PathBuf::from(t));
        }
    };
    match val {
        serde_json::Value::Array(arr) => {
            for item in arr {
                if let Some(s) = item.as_str() {
                    push_str(s, &mut out);
                } else if let Some(obj) = item.as_object() {
                    for key in ["path", "samples_dir", "dir", "folder"] {
                        if let Some(s) = obj.get(key).and_then(|v| v.as_str()) {
                            push_str(s, &mut out);
                        }
                    }
                }
            }
        }
        serde_json::Value::Object(obj) => {
            for key in [
                "active_sample_paths",
                "linked_library_dirs",
                "paths",
                "library_paths",
                "folders",
                "samples",
            ] {
                if let Some(arr) = obj.get(key).and_then(|v| v.as_array()) {
                    for item in arr {
                        if let Some(s) = item.as_str() {
                            push_str(s, &mut out);
                        }
                    }
                }
            }
            if let Some(s) = obj.get("managed_pack_dir").and_then(|v| v.as_str()) {
                push_str(s, &mut out);
            }
            if let Some(arr) = obj.get("packs").and_then(|v| v.as_array()) {
                for item in arr {
                    if let Some(s) = item.as_str() {
                        push_str(s, &mut out);
                    } else if let Some(pobj) = item.as_object() {
                        for key in ["path", "samples_dir", "dir", "folder"] {
                            if let Some(s) = pobj.get(key).and_then(|v| v.as_str()) {
                                push_str(s, &mut out);
                            }
                        }
                    }
                }
            }
        }
        _ => {}
    }
    out
}

/// Discovers read-only runtime sample library roots from:
/// 1) `FORAGE_LIBRARY_PATHS` override (semicolon-separated) when set, OR
/// 2) `%LOCALAPPDATA%\Combine\packs\library-paths.json` + auto-detected
///    `C:\Users\Public\Documents\Maschine 2 Library\Samples` when present on disk,
/// plus any user-added folders.
pub fn discover_library_roots(
    paths_json: Option<&Path>,
    env_override: Option<&str>,
    user_folders: &[PathBuf],
    include_maschine_default: bool,
) -> Vec<(PathBuf, bool)> {
    let mut seen: HashSet<PathBuf> = HashSet::new();
    let mut out: Vec<(PathBuf, bool)> = Vec::new();

    let mut push_dir = |p: PathBuf, is_user: bool| {
        if p.is_dir() && seen.insert(p.clone()) {
            out.push((p, is_user));
        }
    };

    if let Some(env_val) = env_override.filter(|s| !s.trim().is_empty()) {
        for part in env_val.split(';') {
            let trimmed = part.trim();
            if !trimmed.is_empty() {
                push_dir(PathBuf::from(trimmed), false);
            }
        }
    } else {
        if let Some(json_path) = paths_json {
            if let Ok(raw) = std::fs::read_to_string(json_path) {
                for p in parse_library_paths_json(&raw) {
                    push_dir(p, false);
                }
            }
        }
        if include_maschine_default {
            let ni_samples = PathBuf::from(r"C:\Users\Public\Documents\Maschine 2 Library\Samples");
            push_dir(ni_samples, false);
        }
    }

    for uf in user_folders {
        push_dir(uf.clone(), true);
    }

    out
}

/// Infers Forage library tags (`Kick`, `Snare`, `Hihat`, `Perc`, `Clap`, `Bass`, `Synth`, `Loops`, `FX`)
/// from the sample's filename and parent directory names.
pub fn infer_sample_tags(path: &Path) -> Vec<&'static str> {
    let mut hay = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if let Some(parent) = path.parent().and_then(|p| p.file_name()).and_then(|s| s.to_str()) {
        hay.push(' ');
        hay.push_str(&parent.to_ascii_lowercase());
    }
    if let Some(grand) = path
        .parent()
        .and_then(|p| p.parent())
        .and_then(|p| p.file_name())
        .and_then(|s| s.to_str())
    {
        hay.push(' ');
        hay.push_str(&grand.to_ascii_lowercase());
    }

    let has_any = |needles: &[&str]| needles.iter().any(|n| hay.contains(n));

    let mut tags = Vec::new();
    if has_any(&["kick", "bassdrum", "subkick", "_bd", "-bd", " bd "]) {
        tags.push("Kick");
    }
    if has_any(&["snare", "rimshot", "rim_", "_sd", "-sd", " sd "]) {
        tags.push("Snare");
    }
    if has_any(&["hihat", "hi-hat", "hi_hat", "hat", "cymbal", "ride", "crash", "_hh", "_ch", "_oh"]) {
        tags.push("Hihat");
    }
    if has_any(&["perc", "tom", "conga", "bongo", "shaker", "tamb", "cowbell", "clave", "wood"]) {
        tags.push("Perc");
    }
    if has_any(&["clap", "_cp", "-cp"]) {
        tags.push("Clap");
    }
    if has_any(&["bass", "sub", "reese", "808"]) {
        tags.push("Bass");
    }
    if has_any(&["synth", "lead", "pad", "chord", "keys", "piano", "organ", "pluck", "arp"]) {
        tags.push("Synth");
    }
    if has_any(&["loop", "bpm", "break", "toploop", "drumloop", "groove"]) {
        tags.push("Loops");
    }
    if has_any(&["fx", "sfx", "riser", "sweep", "impact", "downer", "noise", "vox", "vocal", "atmos"]) {
        tags.push("FX");
    }
    tags
}

/// Walks `roots` strictly read-only and indexes `.wav`/`.ogg`/`.flac`/`.mp3` files into `BrowserItem`s.
pub fn scan_library_roots(
    roots: &[(PathBuf, bool)],
    max_items: usize,
    max_depth: usize,
) -> Vec<BrowserItem> {
    let mut items = Vec::new();
    let mut seen_paths: HashSet<PathBuf> = HashSet::new();

    for (root, is_user) in roots {
        if !root.is_dir() {
            continue;
        }
        let mut stack: Vec<(PathBuf, usize)> = vec![(root.clone(), 0)];
        while let Some((dir, depth)) = stack.pop() {
            if items.len() >= max_items {
                break;
            }
            let Ok(rd) = std::fs::read_dir(&dir) else {
                continue;
            };
            let mut subdirs = Vec::new();
            let mut files = Vec::new();
            for entry in rd.flatten() {
                let p = entry.path();
                if p.is_dir() {
                    if depth < max_depth {
                        subdirs.push(p);
                    }
                } else if p.is_file() && is_supported_audio_path(&p) {
                    files.push(p);
                }
            }
            subdirs.sort();
            files.sort();
            for sub in subdirs.into_iter().rev() {
                stack.push((sub, depth + 1));
            }
            for path in files {
                if items.len() >= max_items {
                    break;
                }
                if !seen_paths.insert(path.clone()) {
                    continue;
                }
                let name = path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("Sample")
                    .to_string();
                let tags = infer_sample_tags(&path);
                let is_loop = tags.contains(&"Loops");
                let category = if is_loop {
                    BrowserCategory::Loops
                } else {
                    BrowserCategory::Samples
                };
                let type_tag = tags.first().copied().unwrap_or(if is_loop { "Loops" } else { "Samples" });
                items.push(BrowserItem {
                    name,
                    category,
                    type_tag,
                    tags,
                    is_user: *is_user,
                    favorite: false,
                    kit_bpm: 120.0,
                    color_idx: if is_loop { 5 } else { 1 },
                    fx_preset: None,
                    sample_path: Some(path),
                });
            }
        }
    }

    items.sort_by(|a, b| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()));
    items
}

pub fn default_crate_db_path() -> PathBuf {
    if let Some(p) = std::env::var_os("COMBINE_CRATE_DB_PATH") {
        let pb = PathBuf::from(p);
        if !pb.as_os_str().is_empty() {
            return pb;
        }
    }
    if let Some(dir) = std::env::var_os("CRATE_LIBRARY_DIR") {
        let pb = PathBuf::from(dir).join("library.db");
        if !pb.as_os_str().is_empty() {
            return pb;
        }
    }
    PathBuf::from(r"C:\CrateLibrary\library.db")
}

impl BrowserState {
    pub fn filtered_indices(&self) -> Vec<usize> {
        let q = self.search_query.trim().to_ascii_lowercase();
        self.items
            .iter()
            .enumerate()
            .filter(|(_, it)| match self.category {
                BrowserCategory::Samples => {
                    it.category == BrowserCategory::Samples || it.sample_path.is_some()
                }
                BrowserCategory::Loops => {
                    it.category == BrowserCategory::Loops || it.has_tag("Loops")
                }
                BrowserCategory::Sounds => {
                    it.category == BrowserCategory::Sounds
                        || (it.sample_path.is_some() && !it.has_tag("Loops"))
                }
                other => it.category == other,
            })
            .filter(|(_, it)| !self.user_mode || it.is_user)
            .filter(|(_, it)| !self.favorites_only || it.favorite)
            .filter(|(_, it)| self.active_type_tag.is_none_or(|t| it.has_tag(t)))
            .filter(|(_, it)| q.is_empty() || it.name.to_ascii_lowercase().contains(&q))
            .map(|(i, _)| i)
            .collect()
    }

    pub fn load_prefs(&mut self) {
        if let Ok(raw) = std::fs::read_to_string(&self.prefs_path) {
            if let Ok(prefs) = serde_json::from_str::<ForageBrowserPrefs>(&raw) {
                self.favorite_paths = prefs.favorite_paths.into_iter().collect();
                self.favorite_names = prefs.favorite_names.into_iter().collect();
                for uf in prefs.user_folders {
                    if !self.user_folders.contains(&uf) {
                        self.user_folders.push(uf);
                    }
                }
            }
        }
        self.apply_favorites_to_items();
    }

    pub fn save_prefs(&self) -> Result<(), String> {
        if let Some(parent) = self.prefs_path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("Failed creating prefs dir: {e}"))?;
            }
        }
        let mut favorite_paths: Vec<String> = self.favorite_paths.iter().cloned().collect();
        favorite_paths.sort();
        let mut favorite_names: Vec<String> = self.favorite_names.iter().cloned().collect();
        favorite_names.sort();
        let prefs = ForageBrowserPrefs {
            favorite_paths,
            favorite_names,
            user_folders: self.user_folders.clone(),
        };
        let json = serde_json::to_string_pretty(&prefs).map_err(|e| e.to_string())?;
        std::fs::write(&self.prefs_path, json.as_bytes()).map_err(|e| e.to_string())
    }

    pub fn apply_favorites_to_items(&mut self) {
        for it in &mut self.items {
            if let Some(p) = &it.sample_path {
                let key = p.to_string_lossy().to_string();
                it.favorite = self.favorite_paths.contains(&key);
            } else if self.favorite_names.contains(&it.name) {
                it.favorite = true;
            }
        }
    }

    pub fn toggle_item_favorite(&mut self, item_idx: usize) {
        let Some(it) = self.items.get_mut(item_idx) else {
            return;
        };
        it.favorite = !it.favorite;
        if let Some(p) = &it.sample_path {
            let key = p.to_string_lossy().to_string();
            if it.favorite {
                self.favorite_paths.insert(key);
            } else {
                self.favorite_paths.remove(&key);
            }
        } else if it.favorite {
            self.favorite_names.insert(it.name.clone());
        } else {
            self.favorite_names.remove(&it.name);
        }
        let _ = self.save_prefs();
    }

    pub fn refresh_library_roots(&mut self) {
        let env_ov = std::env::var("FORAGE_LIBRARY_PATHS").ok();
        let roots = discover_library_roots(
            Some(&self.library_paths_json),
            env_ov.as_deref(),
            &self.user_folders,
            !cfg!(test),
        );
        self.library_roots = roots.into_iter().map(|(p, _)| p).collect();
    }

    pub fn effective_scan_roots(&self) -> Vec<(PathBuf, bool)> {
        let env_ov = std::env::var("FORAGE_LIBRARY_PATHS").ok();
        discover_library_roots(
            Some(&self.library_paths_json),
            env_ov.as_deref(),
            &self.user_folders,
            !cfg!(test),
        )
    }

    pub fn apply_scanned_items(&mut self, scanned: Vec<BrowserItem>) {
        self.items.retain(|it| it.sample_path.is_none());
        self.indexed_sample_count = scanned.len();
        self.items.extend(scanned);
        self.apply_favorites_to_items();
        self.library_scanning = false;
    }

    pub fn rescan_library_sync(&mut self) {
        let roots = self.effective_scan_roots();
        self.library_roots = roots.iter().map(|(p, _)| p.clone()).collect();
        let scanned = scan_library_roots(&roots, 5_000, 6);
        self.apply_scanned_items(scanned);
    }

    pub fn add_user_folder(&mut self, folder: PathBuf) {
        if !folder.is_dir() {
            return;
        }
        if !self.user_folders.contains(&folder) {
            self.user_folders.push(folder);
            let _ = self.save_prefs();
        }
        self.rescan_library_sync();
    }

    pub fn refresh_files_list(&mut self) {
        self.files_entries.clear();
        if let Ok(rd) = std::fs::read_dir(&self.files_dir) {
            let mut dirs = Vec::new();
            let mut files = Vec::new();
            for entry in rd.flatten() {
                let path = entry.path();
                let name = entry.file_name().to_string_lossy().to_string();
                let is_dir = path.is_dir();
                let item = FileEntry { name, path, is_dir };
                if is_dir {
                    dirs.push(item);
                } else {
                    files.push(item);
                }
            }
            dirs.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
            files.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
            self.files_entries.extend(dirs);
            self.files_entries.extend(files);
        }
    }

    pub fn navigate_to(&mut self, dir: PathBuf) {
        if dir.is_dir() {
            self.files_dir = dir;
            self.selected_file_idx = None;
            self.refresh_files_list();
        }
    }

    /// Reads tracks strictly read-only from Crate's `library.db` via `combine-sync`.
    pub fn refresh_crate_readonly(&mut self) {
        let q = {
            let trimmed = self.crate_query.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed)
            }
        };
        let resp = combine_sync::sqlite_import::browse_library_readonly(
            &self.crate_db_path,
            "Combine:Forage",
            q,
            None,
            0,
            100,
        );
        self.crate_loaded_once = true;
        self.crate_total_tracks = resp.total_tracks;
        self.selected_crate_idx = None;
        if resp.available {
            self.crate_tracks = resp
                .tracks
                .into_iter()
                .map(|t| CrateTrackEntry {
                    uid_hex: t.uid_hex,
                    title: t.title,
                    artist: t.artist,
                    bpm: t.bpm,
                    key: t.key,
                    file_name: t.file_name,
                })
                .collect();
            self.crate_status = Some(format!(
                "Read-only: {} / {} tracks",
                self.crate_tracks.len(),
                self.crate_total_tracks
            ));
        } else {
            self.crate_tracks.clear();
            self.crate_status = resp
                .error
                .or_else(|| Some("Crate database unavailable".into()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transactional_undo_redo_restores_project_state() {
        let mut proj = ForageProject::default();
        assert_eq!(proj.data.bpm, 120.0);
        assert!(!proj.can_undo());

        proj.apply_tx("Change BPM", |d| d.bpm = 132.0);
        assert_eq!(proj.data.bpm, 132.0);
        assert!(proj.can_undo());
        assert!(!proj.can_redo());

        proj.toggle_step_note(0, 1.0, 36, 110);
        let note_count_after = proj.active_pattern().notes.len();

        assert_eq!(proj.undo().as_deref(), Some("Toggle Note"));
        assert!(proj.active_pattern().notes.len() < note_count_after);
        assert_eq!(proj.undo().as_deref(), Some("Change BPM"));
        assert_eq!(proj.data.bpm, 120.0);
        assert!(!proj.can_undo());

        assert_eq!(proj.redo().as_deref(), Some("Change BPM"));
        assert_eq!(proj.data.bpm, 132.0);
    }

    #[test]
    fn group_and_scene_creation_stay_synchronized() {
        let mut proj = ForageProject::default();
        let initial_groups = proj.data.groups.len();
        proj.add_group();
        assert_eq!(proj.data.groups.len(), initial_groups + 1);
        for sc in &proj.data.scenes {
            assert_eq!(sc.group_patterns.len(), initial_groups + 1);
        }
        proj.add_scene();
        assert_eq!(proj.data.scenes.len(), 4);
    }

    #[test]
    fn crate_browser_reads_scratch_library_db_strictly_readonly() {
        let tmp = std::env::temp_dir().join("combine-forage-crate-scratch-test");
        let _ = std::fs::remove_dir_all(&tmp);
        let dest_dir = tmp.join("Music");
        std::fs::create_dir_all(&dest_dir).unwrap();
        let db_path = tmp.join("library.db");
        let session_path = tmp.join("session.db");

        let manifest = combine_sync::SyncManifest {
            protocol_version: combine_sync::PROTOCOL_VERSION,
            transfer_id: "tx-1".into(),
            sender_device_id: "dev-1".into(),
            sender_name: "Scratch".into(),
            sender_app: "Crate".into(),
            scope: combine_sync::SyncScope::WholeLibrary,
            scope_label: "Test".into(),
            tracks: vec![combine_sync::SyncTrackEntry {
                uid_hex: "00112233445566778899aabbccddeeff".into(),
                relative_path: "SubKick_128.wav".into(),
                file_name: "SubKick_128.wav".into(),
                title: "Sub Kick 128".into(),
                artist: "Forage Lab".into(),
                bpm: Some(128.0),
                key: "8A".into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        combine_sync::sqlite_import::import_manifest_to_library(
            &db_path,
            &session_path,
            &dest_dir,
            &manifest,
        )
        .unwrap();
        let mtime_before = std::fs::metadata(&db_path).unwrap().modified().unwrap();

        let mut browser = BrowserState::default();
        browser.crate_db_path = db_path.clone();
        browser.refresh_crate_readonly();
        assert_eq!(browser.crate_total_tracks, 1);
        assert_eq!(browser.crate_tracks.len(), 1);
        assert_eq!(browser.crate_tracks[0].title, "Sub Kick 128");
        assert_eq!(browser.crate_tracks[0].bpm, Some(128.0));

        let mtime_after = std::fs::metadata(&db_path).unwrap().modified().unwrap();
        assert_eq!(mtime_before, mtime_after, "read-only browse must not mutate DB");
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn forage_project_save_and_open_roundtrips_samples_and_slots() {
        let dir = std::env::temp_dir().join(format!("forage-proj-save-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let proj_path = dir.join("warehouse_session.forage");
        let sample_p = dir.join("kick_909.wav");

        let mut proj = ForageProject::default();
        proj.apply_tx("Set BPM", |d| d.bpm = 128.5);
        proj.assign_sample_to_sound(0, sample_p.clone(), Some("Kick 909".into()));
        proj.save_to_file(&proj_path).unwrap();
        assert!(!proj.data.dirty);
        assert_eq!(proj.data.title, "warehouse_session");

        let loaded = ForageProject::load_from_file(&proj_path).unwrap();
        assert!(!loaded.data.dirty);
        assert_eq!(loaded.data.bpm, 128.5);
        assert_eq!(
            loaded.active_group().sounds[0].sample_path.as_ref(),
            Some(&sample_p)
        );
        assert_eq!(loaded.active_group().sounds[0].name, "Kick 909");
        assert!(matches!(
            loaded.active_group().sounds[0].slots.first().map(|s| &s.plugin),
            Some(SlotPlugin::Sampler { sample_path: Some(p), .. }) if p == &sample_p
        ));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn library_indexer_discovers_temp_packs_infers_tags_and_persists_favorites() {
        let dir = std::env::temp_dir().join(format!("forage-lib-index-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let pack_dir = dir.join("PackA");
        let drums_dir = pack_dir.join("Drums");
        let loops_dir = pack_dir.join("Loops");
        std::fs::create_dir_all(&drums_dir).unwrap();
        std::fs::create_dir_all(&loops_dir).unwrap();

        let kick_p = drums_dir.join("Hard_Kick_01.wav");
        let snare_p = drums_dir.join("Crisp_Snare.flac");
        let hat_p = drums_dir.join("Closed_Hihat.ogg");
        let loop_p = loops_dir.join("124_Top_Loop.mp3");
        let bass_p = pack_dir.join("Sub_Bass_C1.wav");
        let ignored_p = pack_dir.join("readme.txt");
        for p in [&kick_p, &snare_p, &hat_p, &loop_p, &bass_p, &ignored_p] {
            std::fs::write(p, b"stub").unwrap();
        }

        let paths_json = dir.join("library-paths.json");
        let json_body = serde_json::json!({
            "paths": [pack_dir.to_string_lossy().to_string()]
        });
        std::fs::write(&paths_json, json_body.to_string()).unwrap();

        let roots = discover_library_roots(Some(&paths_json), None, &[], false);
        assert_eq!(roots.len(), 1);
        assert_eq!(roots[0].0, pack_dir);

        let scanned = scan_library_roots(&roots, 500, 4);
        assert_eq!(scanned.len(), 5);
        assert!(scanned
            .iter()
            .find(|i| i.name == "Hard_Kick_01.wav")
            .unwrap()
            .has_tag("Kick"));
        assert!(scanned
            .iter()
            .find(|i| i.name == "Crisp_Snare.flac")
            .unwrap()
            .has_tag("Snare"));
        assert!(scanned
            .iter()
            .find(|i| i.name == "Closed_Hihat.ogg")
            .unwrap()
            .has_tag("Hihat"));
        let lp = scanned.iter().find(|i| i.name == "124_Top_Loop.mp3").unwrap();
        assert_eq!(lp.category, BrowserCategory::Loops);
        assert!(lp.has_tag("Loops"));

        // Favorites persistence + filtering
        let fav_path = dir.join("forage-favorites.json");
        let mut browser = BrowserState::default();
        browser.prefs_path = fav_path.clone();
        browser.apply_scanned_items(scanned);
        let kick_idx = browser
            .items
            .iter()
            .position(|i| i.name == "Hard_Kick_01.wav")
            .unwrap();
        browser.toggle_item_favorite(kick_idx);
        assert!(browser.items[kick_idx].favorite);

        // Reload favorites in a fresh BrowserState
        let mut browser2 = BrowserState::default();
        browser2.prefs_path = fav_path;
        browser2.load_prefs();
        let scanned2 = scan_library_roots(&roots, 500, 4);
        browser2.apply_scanned_items(scanned2);
        let kick_it = browser2
            .items
            .iter()
            .find(|i| i.name == "Hard_Kick_01.wav")
            .unwrap();
        assert!(kick_it.favorite);

        browser2.category = BrowserCategory::Samples;
        browser2.favorites_only = true;
        let fav_filtered = browser2.filtered_indices();
        assert_eq!(fav_filtered.len(), 1);
        assert_eq!(browser2.items[fav_filtered[0]].name, "Hard_Kick_01.wav");

        // Load folder to kit (undoable)
        let mut proj = ForageProject::default();
        let loaded_n = proj.load_folder_to_kit(&drums_dir).unwrap();
        assert_eq!(loaded_n, 3);
        assert!(proj.active_group().sounds[0].sample_path.is_some());
        assert!(proj.can_undo());
        proj.undo();
        assert!(proj.active_group().sounds[0].sample_path.is_none());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn slot_plugin_catalog_and_uniform_introspection_cover_all_modules() {
        let gens = SlotPlugin::catalog_generators();
        let fxs = SlotPlugin::catalog_fx();
        assert_eq!(gens.len(), 5);
        assert_eq!(fxs.len(), 15);

        for entry in gens.iter().chain(fxs.iter()) {
            let mut plugin = SlotPlugin::default_for_key(entry.key)
                .unwrap_or_else(|| panic!("missing default_for_key({})", entry.key));
            assert_eq!(plugin.is_fx(), entry.is_fx);
            let count = plugin.param_count();
            assert!(count >= 3, "{} has too few params", entry.key);
            assert_eq!(plugin.params_page(0, 8).len(), count.min(8));
            for p_idx in 0..count {
                let before = plugin.param_at(p_idx).unwrap();
                assert!(before.value_norm >= 0.0 && before.value_norm <= 1.0);
                let target = if before.is_toggle { 1.0 } else { 0.72 };
                assert!(plugin.set_param_norm(p_idx, target));
                let after = plugin.param_at(p_idx).unwrap();
                assert!(!after.value_text.is_empty());
            }
            assert!(!plugin.set_param_norm(count, 0.5));
            plugin.reset_to_default();
        }
        assert!(SlotPlugin::default_for_key("Beat Delay").is_some());
        assert!(SlotPlugin::default_for_key("Lo-Fi").is_some());
        assert!(SlotPlugin::default_for_key("unknown_xyz").is_none());
    }

    #[test]
    fn default_colors_match_reference_and_arranger_section_edits_undo() {
        let mut proj = ForageProject::default();
        assert_eq!(proj.data.groups[0].color_idx, 1);
        assert_eq!(proj.data.groups[1].color_idx, 2);
        assert_eq!(proj.data.groups[2].color_idx, 6);
        assert_eq!(proj.data.groups[3].color_idx, 16);
        assert_eq!(
            proj.data.scenes.iter().map(|s| s.color_idx).collect::<Vec<_>>(),
            vec![1, 5, 6]
        );

        assert_eq!(proj.data.sections.len(), 1);
        proj.add_section(1);
        assert_eq!(proj.data.sections.len(), 2);
        proj.duplicate_section(0);
        assert_eq!(proj.data.sections.len(), 3);
        proj.resize_section(1, 4.0);
        assert!((proj.data.sections[1].length_bars - 4.0).abs() < 1e-5);
        let scenes_before = proj.data.scenes.len();
        proj.convert_section_to_clips(0);
        assert_eq!(proj.data.scenes.len(), scenes_before + 1);
        proj.loop_sections(0, 2);
        assert_eq!(proj.data.loop_range_sections, Some((0, 2)));
        assert!(proj.data.loop_enabled);

        proj.undo();
        assert_eq!(proj.data.loop_range_sections, None);
    }

    #[test]
    fn sample_edit_slice_apply_to_group_and_pattern_tools_work() {
        let sr = 44_100usize;
        let total_frames = sr;
        let mut stereo = vec![0.0f32; total_frames * 2];
        for &pos in &[0usize, 11_025, 22_050, 33_075] {
            for i in 0..1600 {
                if pos + i < total_frames {
                    let env = (-(i as f32) / 300.0).exp();
                    let val = env * (i as f32 * 0.25).sin() * 0.5;
                    stereo[(pos + i) * 2] = val;
                    stereo[(pos + i) * 2 + 1] = val;
                }
            }
        }
        let orig = Arc::new(SampleBuffer::from_stereo(sr as u32, stereo, "loop_kit.wav"));
        let mut stack = SampleEditStack::new(Arc::clone(&orig));
        let norm_buf = apply_sample_edit(&mut stack, SampleEditOp::Normalize { target_peak: 0.9 });
        let peak = norm_buf.data.iter().fold(0.0f32, |a, &s| a.max(s.abs()));
        assert!((peak - 0.9).abs() < 1e-4);

        let mut proj = ForageProject::default();
        let slices = proj.detect_slices_on_active(&norm_buf, 0.7, None);
        assert_eq!(slices.len(), 4);

        let mut bank = SampleBank::new();
        let count = proj.apply_slices_to_group(&norm_buf, Some(&mut bank));
        assert_eq!(count, 4);
        assert_eq!(proj.active_group().sounds[0].choke_group, 1);
        assert_eq!(proj.active_group().sounds[3].choke_group, 1);
        assert!(bank.cached_count() >= 4);

        // Pattern tools & MIDI export
        let init_bars = proj.active_pattern().length_bars;
        let init_notes = proj.active_pattern().notes.len();
        proj.double_pattern();
        assert!((proj.active_pattern().length_bars - init_bars * 2.0).abs() < 1e-4);
        assert_eq!(proj.active_pattern().notes.len(), init_notes * 2);

        proj.humanize_pattern();
        proj.quantize_pattern(100.0);
        proj.duplicate_sound(0, 10);
        assert_eq!(proj.active_group().sounds[10].choke_group, 1);
        proj.set_color(ColorTarget::Group(0), 12);
        assert_eq!(proj.active_group().color_idx, 12);

        let midi = proj.export_active_pattern_midi_bytes();
        assert_eq!(&midi[0..4], b"MThd");
        assert!(midi.windows(4).any(|w| w == b"MTrk"));

        proj.add_modulation_lane("Cutoff", 20.0, 20_000.0);
        proj.set_modulation_point(1, 2.0, 1_500.0);
        assert_eq!(proj.active_pattern().mod_lanes[1].points.len(), 1);

        proj.clear_pattern();
        assert!(proj.active_pattern().notes.is_empty());
        proj.undo();
        assert!(!proj.active_pattern().notes.is_empty());
    }

    #[test]
    fn scale_chord_and_macro_binding_work_deterministically() {
        let cfg = ScaleChordConfig {
            scale_enabled: true,
            root_pc: 0, // C
            scale: ScaleType::Minor,
            chord: ChordMode::Triad,
            note_repeat: NoteRepeatRate::Sixteenth,
            arp_enabled: false,
        };
        // E4 (64) snaps to D#4/Eb4 (63) in C minor, then builds C-minor scale triad: Eb4 (63), G4 (67), Bb4 (70)
        let notes = cfg.expand_midi_notes(64);
        assert_eq!(notes, vec![63, 67, 70]);

        let mut proj = ForageProject::default();
        proj.bind_macro(
            SlotScope::Sound,
            MacroBinding::new("EQ High", SlotScope::Sound, 4, 2, 9),
        );
        proj.set_macro_value(SlotScope::Sound, 0, 0.75);
        let eq_hi = proj.active_group().sounds[4].slots[2]
            .plugin
            .param_at(9)
            .unwrap();
        assert!((eq_hi.value_norm - 0.75).abs() < 1e-4);
    }
}
