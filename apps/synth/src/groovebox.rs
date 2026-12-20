//! V2-097 / V2-122: 16-Pad Drum & Synth Groovebox + 16-Step Pattern Sequencer.
//!
//! Provides synthesized Kick, Snare, Closed Hat, Open Hat, Clap, Perc (tom/rim/bell/zap),
//! choke groups, a Poly Synth chord/bass lane with per-step velocity & accent,
//! sample-accurate BPM clock with MPC-style swing, JSON pattern persistence,
//! offline WAV stem bounce, and exportable Trellis/DECKS `.cscript` pattern dumps.

use crate::dsp::{midi_note_name, midi_to_hz, PolySynth, SynthPatch};
use crate::sequencer::{write_wav_pcm16_stereo, BounceResult, NUM_STEPS};
use crate::sync::{EhDeckTarget, SampleClockLock, StemChopKind};
use combine_engine::clean_dsp::{Limiter, LimiterParams, Svf};
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;
use std::path::Path;

pub const NUM_PADS: usize = 16;
pub const NUM_CORE_DRUM_LANES: usize = 6;
pub const GROOVEBOX_PATTERN_SCHEMA: &str = "combine.groovebox.pattern.v1";

/// Pad indices for the 6 core drum sequencer lanes.
pub const LANE_KICK_PAD: usize = 0;
pub const LANE_SNARE_PAD: usize = 2;
pub const LANE_CLAP_PAD: usize = 3;
pub const LANE_CLOSED_HAT_PAD: usize = 4;
pub const LANE_OPEN_HAT_PAD: usize = 5;
pub const LANE_PERC_PAD: usize = 6;

pub const CORE_DRUM_LANES: [(usize, &str); NUM_CORE_DRUM_LANES] = [
    (LANE_KICK_PAD, "KICK"),
    (LANE_SNARE_PAD, "SNARE"),
    (LANE_CLOSED_HAT_PAD, "CL HAT"),
    (LANE_OPEN_HAT_PAD, "OP HAT"),
    (LANE_CLAP_PAD, "CLAP"),
    (LANE_PERC_PAD, "PERC"),
];

/// Synthesized drum/synth pad voice types.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PadVoiceKind {
    Kick,
    Snare,
    ClosedHat,
    OpenHat,
    Clap,
    Perc,
    SynthNote,
    SynthChord,
}

impl PadVoiceKind {
    pub const fn badge(self) -> &'static str {
        match self {
            Self::Kick => "KICK",
            Self::Snare => "SNR",
            Self::ClosedHat => "CH",
            Self::OpenHat => "OH",
            Self::Clap => "CLAP",
            Self::Perc => "PERC",
            Self::SynthNote => "BASS",
            Self::SynthChord => "CHRD",
        }
    }

    pub const fn is_drum(self) -> bool {
        !matches!(self, Self::SynthNote | Self::SynthChord)
    }
}

/// Chord voicing options for the Poly Synth lane and synth chord pads.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChordVoicing {
    Bass,
    Octave,
    Power5,
    MinorTriad,
    Minor7,
    Major7,
}

impl ChordVoicing {
    pub const ALL: [Self; 6] = [
        Self::Bass,
        Self::Octave,
        Self::Power5,
        Self::MinorTriad,
        Self::Minor7,
        Self::Major7,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Bass => "Bass",
            Self::Octave => "Oct",
            Self::Power5 => "Pow5",
            Self::MinorTriad => "Min",
            Self::Minor7 => "Min7",
            Self::Major7 => "Maj7",
        }
    }

    pub fn intervals(self) -> &'static [u8] {
        match self {
            Self::Bass => &[0],
            Self::Octave => &[0, 12],
            Self::Power5 => &[0, 7],
            Self::MinorTriad => &[0, 3, 7],
            Self::Minor7 => &[0, 3, 7, 10],
            Self::Major7 => &[0, 4, 7, 11],
        }
    }

    pub fn expand_notes(self, root_note: u8) -> Vec<u8> {
        self.intervals()
            .iter()
            .map(|&iv| root_note.saturating_add(iv).min(127))
            .collect()
    }
}

/// Copy-only DSP parameters for one Groovebox pad (zero heap allocation on RT thread).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PadParams {
    pub index: usize,
    pub kind: PadVoiceKind,
    pub base_hz: f32,
    pub decay_s: f32,
    pub tone: f32,
    pub gain: f32,
    pub pan: f32,
    pub choke_group: Option<u8>,
    pub midi_root: u8,
    pub voicing: ChordVoicing,
}

impl From<&GroovePadSpec> for PadParams {
    fn from(s: &GroovePadSpec) -> Self {
        Self {
            index: s.index,
            kind: s.kind,
            base_hz: s.base_hz,
            decay_s: s.decay_s,
            tone: s.tone,
            gain: s.gain,
            pan: s.pan,
            choke_group: s.choke_group,
            midi_root: s.midi_root,
            voicing: s.voicing,
        }
    }
}

/// Configuration for one of the 16 Groovebox pads.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GroovePadSpec {
    pub index: usize,
    pub name: String,
    pub kind: PadVoiceKind,
    pub base_hz: f32,
    pub decay_s: f32,
    pub tone: f32,
    pub gain: f32,
    pub pan: f32,
    pub choke_group: Option<u8>,
    pub midi_root: u8,
    pub voicing: ChordVoicing,
}

impl GroovePadSpec {
    pub fn apply_params(&mut self, p: PadParams) {
        self.index = p.index;
        self.kind = p.kind;
        self.base_hz = p.base_hz;
        self.decay_s = p.decay_s;
        self.tone = p.tone;
        self.gain = p.gain;
        self.pan = p.pan;
        self.choke_group = p.choke_group;
        self.midi_root = p.midi_root;
        self.voicing = p.voicing;
    }
}

/// Default 16-pad Maschine-style kit (12 synthesized drum pads + 4 Poly Synth bass/chord pads).
pub fn default_pad_kit() -> Vec<GroovePadSpec> {
    vec![
        GroovePadSpec {
            index: 0,
            name: "Kick 808".into(),
            kind: PadVoiceKind::Kick,
            base_hz: 52.0,
            decay_s: 0.34,
            tone: 0.55,
            gain: 0.95,
            pan: 0.0,
            choke_group: None,
            midi_root: 36,
            voicing: ChordVoicing::Bass,
        },
        GroovePadSpec {
            index: 1,
            name: "Kick Punch".into(),
            kind: PadVoiceKind::Kick,
            base_hz: 64.0,
            decay_s: 0.22,
            tone: 0.80,
            gain: 0.88,
            pan: 0.0,
            choke_group: None,
            midi_root: 36,
            voicing: ChordVoicing::Bass,
        },
        GroovePadSpec {
            index: 2,
            name: "Snare Crisp".into(),
            kind: PadVoiceKind::Snare,
            base_hz: 190.0,
            decay_s: 0.19,
            tone: 0.65,
            gain: 0.86,
            pan: -0.06,
            choke_group: None,
            midi_root: 38,
            voicing: ChordVoicing::Bass,
        },
        GroovePadSpec {
            index: 3,
            name: "Clap 909".into(),
            kind: PadVoiceKind::Clap,
            base_hz: 1180.0,
            decay_s: 0.24,
            tone: 0.72,
            gain: 0.82,
            pan: 0.08,
            choke_group: None,
            midi_root: 39,
            voicing: ChordVoicing::Bass,
        },
        GroovePadSpec {
            index: 4,
            name: "Closed Hat".into(),
            kind: PadVoiceKind::ClosedHat,
            base_hz: 7200.0,
            decay_s: 0.055,
            tone: 0.75,
            gain: 0.68,
            pan: 0.16,
            choke_group: Some(1),
            midi_root: 42,
            voicing: ChordVoicing::Bass,
        },
        GroovePadSpec {
            index: 5,
            name: "Open Hat".into(),
            kind: PadVoiceKind::OpenHat,
            base_hz: 6600.0,
            decay_s: 0.34,
            tone: 0.78,
            gain: 0.66,
            pan: 0.22,
            choke_group: Some(1),
            midi_root: 46,
            voicing: ChordVoicing::Bass,
        },
        GroovePadSpec {
            index: 6,
            name: "Rimshot".into(),
            kind: PadVoiceKind::Perc,
            base_hz: 470.0,
            decay_s: 0.075,
            tone: 0.82,
            gain: 0.76,
            pan: -0.18,
            choke_group: None,
            midi_root: 37,
            voicing: ChordVoicing::Bass,
        },
        GroovePadSpec {
            index: 7,
            name: "Clave Bell".into(),
            kind: PadVoiceKind::Perc,
            base_hz: 860.0,
            decay_s: 0.12,
            tone: 0.70,
            gain: 0.70,
            pan: 0.18,
            choke_group: None,
            midi_root: 56,
            voicing: ChordVoicing::Bass,
        },
        GroovePadSpec {
            index: 8,
            name: "Low Tom".into(),
            kind: PadVoiceKind::Perc,
            base_hz: 96.0,
            decay_s: 0.26,
            tone: 0.38,
            gain: 0.84,
            pan: -0.24,
            choke_group: None,
            midi_root: 41,
            voicing: ChordVoicing::Bass,
        },
        GroovePadSpec {
            index: 9,
            name: "Mid Tom".into(),
            kind: PadVoiceKind::Perc,
            base_hz: 146.0,
            decay_s: 0.22,
            tone: 0.46,
            gain: 0.80,
            pan: 0.0,
            choke_group: None,
            midi_root: 45,
            voicing: ChordVoicing::Bass,
        },
        GroovePadSpec {
            index: 10,
            name: "Hi Tom".into(),
            kind: PadVoiceKind::Perc,
            base_hz: 215.0,
            decay_s: 0.18,
            tone: 0.54,
            gain: 0.78,
            pan: 0.24,
            choke_group: None,
            midi_root: 48,
            voicing: ChordVoicing::Bass,
        },
        GroovePadSpec {
            index: 11,
            name: "FM Perc Zap".into(),
            kind: PadVoiceKind::Perc,
            base_hz: 320.0,
            decay_s: 0.14,
            tone: 0.92,
            gain: 0.74,
            pan: -0.12,
            choke_group: None,
            midi_root: 50,
            voicing: ChordVoicing::Bass,
        },
        GroovePadSpec {
            index: 12,
            name: "Bass Root".into(),
            kind: PadVoiceKind::SynthNote,
            base_hz: midi_to_hz(36) as f32,
            decay_s: 0.25,
            tone: 0.60,
            gain: 0.85,
            pan: 0.0,
            choke_group: Some(2),
            midi_root: 36,
            voicing: ChordVoicing::Bass,
        },
        GroovePadSpec {
            index: 13,
            name: "Bass Fifth".into(),
            kind: PadVoiceKind::SynthNote,
            base_hz: midi_to_hz(43) as f32,
            decay_s: 0.25,
            tone: 0.60,
            gain: 0.85,
            pan: 0.0,
            choke_group: Some(2),
            midi_root: 43,
            voicing: ChordVoicing::Bass,
        },
        GroovePadSpec {
            index: 14,
            name: "Chord Min7".into(),
            kind: PadVoiceKind::SynthChord,
            base_hz: midi_to_hz(48) as f32,
            decay_s: 0.35,
            tone: 0.70,
            gain: 0.78,
            pan: 0.0,
            choke_group: Some(3),
            midi_root: 48,
            voicing: ChordVoicing::Minor7,
        },
        GroovePadSpec {
            index: 15,
            name: "Chord Maj7".into(),
            kind: PadVoiceKind::SynthChord,
            base_hz: midi_to_hz(53) as f32,
            decay_s: 0.35,
            tone: 0.72,
            gain: 0.78,
            pan: 0.0,
            choke_group: Some(3),
            midi_root: 53,
            voicing: ChordVoicing::Major7,
        },
    ]
}

/// A single step on a drum pad lane.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct GrooveStep {
    pub active: bool,
    pub velocity: f32,
    pub accent: bool,
}

impl Default for GrooveStep {
    fn default() -> Self {
        Self {
            active: false,
            velocity: 0.85,
            accent: false,
        }
    }
}

/// A single step on the Poly Synth chord/bass sequencer lane.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SynthLaneStep {
    pub active: bool,
    pub root_note: u8,
    pub voicing: ChordVoicing,
    pub velocity: f32,
    pub accent: bool,
    pub gate: f32,
}

impl Default for SynthLaneStep {
    fn default() -> Self {
        Self {
            active: false,
            root_note: 36,
            voicing: ChordVoicing::Bass,
            velocity: 0.85,
            accent: false,
            gate: 0.55,
        }
    }
}

/// Complete serializable 16-pad + 16-step Groovebox pattern.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GrooveboxPattern {
    pub schema: String,
    pub name: String,
    pub bpm: f32,
    /// Swing amount `0.0..=0.75` (`0.0` = straight 50%, `0.50` = 62.5% MPC swing).
    pub swing: f32,
    /// Step triggers for all 16 pads (`[GrooveStep; 16]` per pad).
    pub pad_steps: [[GrooveStep; NUM_STEPS]; NUM_PADS],
    /// Dedicated Poly Synth chord/bass lane (`[SynthLaneStep; 16]`).
    pub synth_lane: [SynthLaneStep; NUM_STEPS],
}

impl Default for GrooveboxPattern {
    fn default() -> Self {
        Self::warehouse_techno()
    }
}

impl GrooveboxPattern {
    pub fn empty(name: impl Into<String>, bpm: f32) -> Self {
        Self {
            schema: GROOVEBOX_PATTERN_SCHEMA.to_string(),
            name: name.into(),
            bpm: bpm.clamp(40.0, 240.0),
            swing: 0.0,
            pad_steps: [[GrooveStep::default(); NUM_STEPS]; NUM_PADS],
            synth_lane: [SynthLaneStep::default(); NUM_STEPS],
        }
    }

    pub fn warehouse_techno() -> Self {
        let mut p = Self::empty("Warehouse Techno 126", 126.0);
        p.swing = 0.22;

        // 4-on-the-floor kick with subtle ghost hit on step 15
        for &s in &[0usize, 4, 8, 12] {
            p.pad_steps[LANE_KICK_PAD][s] = GrooveStep {
                active: true,
                velocity: 0.96,
                accent: s == 0 || s == 8,
            };
        }
        p.pad_steps[LANE_KICK_PAD][14] = GrooveStep {
            active: true,
            velocity: 0.58,
            accent: false,
        };

        // Crisp snare on 5 and 13 (beats 2 and 4)
        for &s in &[4usize, 12] {
            p.pad_steps[LANE_SNARE_PAD][s] = GrooveStep {
                active: true,
                velocity: 0.88,
                accent: s == 12,
            };
        }

        // 909 clap layered on beat 2 & 4 plus step 15 pickup
        for &(s, vel, acc) in &[(4usize, 0.84, false), (12, 0.92, true), (15, 0.52, false)] {
            p.pad_steps[LANE_CLAP_PAD][s] = GrooveStep {
                active: true,
                velocity: vel,
                accent: acc,
            };
        }

        // Driving 16th closed hats with velocity contour
        for s in 0..NUM_STEPS {
            if s % 4 != 2 {
                p.pad_steps[LANE_CLOSED_HAT_PAD][s] = GrooveStep {
                    active: true,
                    velocity: if s % 2 == 0 { 0.78 } else { 0.48 },
                    accent: s % 8 == 0,
                };
            }
        }

        // Offbeat open hat on 2, 6, 10, 14
        for &s in &[2usize, 6, 10, 14] {
            p.pad_steps[LANE_OPEN_HAT_PAD][s] = GrooveStep {
                active: true,
                velocity: 0.76,
                accent: s == 10,
            };
        }

        // Syncopated perc rimshot & low tom
        for &(s, vel, acc) in &[(3usize, 0.72, false), (7, 0.68, false), (11, 0.86, true)] {
            p.pad_steps[LANE_PERC_PAD][s] = GrooveStep {
                active: true,
                velocity: vel,
                accent: acc,
            };
        }
        p.pad_steps[8][13] = GrooveStep {
            active: true,
            velocity: 0.74,
            accent: false,
        };

        // Poly Synth chord/bass lane: rolling C2 bass + Cm7 stab on 1 & 9
        let synth_notes: &[(usize, u8, ChordVoicing, f32, bool, f32)] = &[
            (0, 48, ChordVoicing::Minor7, 0.92, true, 0.42),
            (2, 36, ChordVoicing::Bass, 0.80, false, 0.50),
            (3, 36, ChordVoicing::Bass, 0.74, false, 0.45),
            (6, 39, ChordVoicing::Bass, 0.84, false, 0.55),
            (8, 48, ChordVoicing::Power5, 0.90, true, 0.40),
            (10, 43, ChordVoicing::Bass, 0.78, false, 0.50),
            (11, 41, ChordVoicing::Bass, 0.76, false, 0.45),
            (14, 46, ChordVoicing::Octave, 0.88, true, 0.52),
        ];
        for &(s, root, voicing, vel, acc, gate) in synth_notes {
            p.synth_lane[s] = SynthLaneStep {
                active: true,
                root_note: root,
                voicing,
                velocity: vel,
                accent: acc,
                gate,
            };
        }

        p
    }

    pub fn deep_house_swing() -> Self {
        let mut p = Self::empty("Deep House Swing 122", 122.0);
        p.swing = 0.42;

        for &s in &[0usize, 4, 8, 12] {
            p.pad_steps[LANE_KICK_PAD][s] = GrooveStep {
                active: true,
                velocity: 0.92,
                accent: s == 0,
            };
        }
        for &s in &[4usize, 12] {
            p.pad_steps[LANE_CLAP_PAD][s] = GrooveStep {
                active: true,
                velocity: 0.80,
                accent: s == 12,
            };
        }
        for &s in &[2usize, 6, 10, 14] {
            p.pad_steps[LANE_OPEN_HAT_PAD][s] = GrooveStep {
                active: true,
                velocity: 0.70,
                accent: false,
            };
        }
        for &s in &[1usize, 3, 5, 7, 9, 11, 13, 15] {
            p.pad_steps[LANE_CLOSED_HAT_PAD][s] = GrooveStep {
                active: true,
                velocity: 0.55,
                accent: s == 7 || s == 15,
            };
        }
        for &s in &[3usize, 10, 13] {
            p.pad_steps[LANE_PERC_PAD][s] = GrooveStep {
                active: true,
                velocity: 0.68,
                accent: false,
            };
        }

        for &(s, root, voicing, vel, acc, gate) in &[
            (0usize, 48, ChordVoicing::Minor7, 0.86, true, 0.70),
            (3, 51, ChordVoicing::Major7, 0.72, false, 0.45),
            (6, 48, ChordVoicing::Minor7, 0.82, false, 0.55),
            (10, 53, ChordVoicing::Minor7, 0.84, true, 0.65),
            (14, 43, ChordVoicing::Octave, 0.76, false, 0.45),
        ] {
            p.synth_lane[s] = SynthLaneStep {
                active: true,
                root_note: root,
                voicing,
                velocity: vel,
                accent: acc,
                gate,
            };
        }
        p
    }

    pub fn broken_electro() -> Self {
        let mut p = Self::empty("Broken Electro 132", 132.0);
        p.swing = 0.16;

        for &s in &[0usize, 3, 6, 10, 12] {
            p.pad_steps[LANE_KICK_PAD][s] = GrooveStep {
                active: true,
                velocity: 0.96,
                accent: s == 0 || s == 10,
            };
        }
        for &s in &[4usize, 12, 15] {
            p.pad_steps[LANE_SNARE_PAD][s] = GrooveStep {
                active: true,
                velocity: if s == 15 { 0.64 } else { 0.92 },
                accent: s == 4 || s == 12,
            };
        }
        for &s in &[4usize, 12] {
            p.pad_steps[LANE_CLAP_PAD][s] = GrooveStep {
                active: true,
                velocity: 0.84,
                accent: false,
            };
        }
        for s in (0..NUM_STEPS).step_by(2) {
            p.pad_steps[LANE_CLOSED_HAT_PAD][s] = GrooveStep {
                active: true,
                velocity: 0.72,
                accent: s % 4 == 0,
            };
        }
        p.pad_steps[LANE_OPEN_HAT_PAD][14] = GrooveStep {
            active: true,
            velocity: 0.80,
            accent: true,
        };
        for &s in &[2usize, 7, 11] {
            p.pad_steps[LANE_PERC_PAD][s] = GrooveStep {
                active: true,
                velocity: 0.78,
                accent: s == 7,
            };
        }
        p.pad_steps[11][9] = GrooveStep {
            active: true,
            velocity: 0.82,
            accent: true,
        };

        for &(s, root, voicing, vel, acc, gate) in &[
            (0usize, 36, ChordVoicing::Octave, 0.95, true, 0.45),
            (3, 36, ChordVoicing::Bass, 0.78, false, 0.40),
            (6, 48, ChordVoicing::Power5, 0.88, true, 0.50),
            (10, 41, ChordVoicing::Bass, 0.84, false, 0.50),
            (12, 43, ChordVoicing::MinorTriad, 0.90, true, 0.45),
            (14, 39, ChordVoicing::Bass, 0.80, false, 0.45),
        ] {
            p.synth_lane[s] = SynthLaneStep {
                active: true,
                root_note: root,
                voicing,
                velocity: vel,
                accent: acc,
                gate,
            };
        }
        p
    }

    pub fn sanitized(mut self) -> Self {
        if self.schema.trim().is_empty() {
            self.schema = GROOVEBOX_PATTERN_SCHEMA.to_string();
        }
        self.bpm = self.bpm.clamp(40.0, 240.0);
        self.swing = self.swing.clamp(0.0, 0.75);
        for row in &mut self.pad_steps {
            for st in row {
                st.velocity = st.velocity.clamp(0.0, 1.0);
            }
        }
        for st in &mut self.synth_lane {
            st.root_note = st.root_note.clamp(24, 96);
            st.velocity = st.velocity.clamp(0.0, 1.0);
            st.gate = st.gate.clamp(0.08, 0.95);
        }
        self
    }

    pub fn to_json_pretty(&self) -> Result<String, String> {
        serde_json::to_string_pretty(self)
            .map_err(|e| format!("Failed serializing Groovebox pattern: {e}"))
    }

    pub fn from_json(raw: &str) -> Result<Self, String> {
        let parsed: Self = serde_json::from_str(raw)
            .map_err(|e| format!("Failed parsing Groovebox pattern JSON: {e}"))?;
        if parsed.schema != GROOVEBOX_PATTERN_SCHEMA {
            return Err(format!("Unsupported Groovebox pattern schema: {}", parsed.schema));
        }
        Ok(parsed.sanitized())
    }

    pub fn save_json(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("Failed creating pattern parent dir: {e}"))?;
            }
        }
        let s = self.to_json_pretty()?;
        std::fs::write(path, s).map_err(|e| format!("Failed writing pattern JSON: {e}"))
    }

    pub fn load_json(path: &Path) -> Result<Self, String> {
        let raw = std::fs::read_to_string(path)
            .map_err(|e| format!("Failed reading pattern JSON: {e}"))?;
        Self::from_json(&raw)
    }

    /// Exports the 16-step drum + Poly Synth pattern as a `Trellis` / `DECKS` `.cscript` macro dump.
    ///
    /// Every executable line uses `DECKS` `LocalMacroScriptEngine::parse_cscript` syntax
    /// (`on <trigger> -> <action> ...`), while `# @trellis ...` metadata lines preserve exact
    /// step notes, velocities, swing, and accents for Trellis automation import.
    pub fn to_cscript(&self) -> String {
        let mut out = String::new();
        out.push_str("# Combine Synth v0.3.1 Groovebox Pattern Dump (Trellis / DECKS .cscript)\n");
        out.push_str(&format!("# @schema {GROOVEBOX_PATTERN_SCHEMA}\n"));
        out.push_str(&format!("# @pattern {}\n", self.name));
        out.push_str(&format!("# @bpm {:.1}\n", self.bpm));
        out.push_str(&format!("# @swing {:.2}\n", self.swing));
        out.push_str("# @lanes kick,snare,closed_hat,open_hat,clap,perc,poly_synth\n\n");

        out.push_str("on groove_start -> eh_bank on\n");
        out.push_str(&format!(
            "on groove_start -> status Groovebox {} @ {:.1} BPM (swing {:.0}%)\n",
            self.name,
            self.bpm,
            self.swing * 100.0
        ));

        for step in 0..NUM_STEPS {
            let mut active_tags: Vec<String> = Vec::new();
            let mut max_vel = 0.0f32;
            let mut any_drum = false;

            for &(pad_idx, lane_name) in &CORE_DRUM_LANES {
                let st = self.pad_steps[pad_idx][step];
                if st.active {
                    any_drum = true;
                    max_vel = max_vel.max(st.velocity);
                    let acc = if st.accent { "!" } else { "" };
                    active_tags.push(format!(
                        "{}({:.2}{})",
                        lane_name.to_ascii_lowercase().replace(' ', "_"),
                        st.velocity,
                        acc
                    ));
                }
            }

            let syn = self.synth_lane[step];
            if syn.active {
                max_vel = max_vel.max(syn.velocity);
                let acc = if syn.accent { "!" } else { "" };
                active_tags.push(format!(
                    "poly({}:{},{:.2}{})",
                    midi_note_name(syn.root_note),
                    syn.voicing.label(),
                    syn.velocity,
                    acc
                ));
            }

            if active_tags.is_empty() {
                continue;
            }

            let beat_pos = step as f32 * 0.25;
            out.push_str(&format!(
                "# @trellis step={:02} beat={:.2} triggers={}\n",
                step + 1,
                beat_pos,
                active_tags.join(",")
            ));
            let trig = format!("groove_step_{:02}", step + 1);
            if any_drum {
                out.push_str(&format!("on {trig} -> drum_fill on\n"));
                out.push_str(&format!("on {trig} -> fill_density {:.2}\n", max_vel.clamp(0.0, 1.0)));
            }
            if syn.active {
                out.push_str(&format!("on {trig} -> eh_slot 0 on\n"));
            }
            out.push_str(&format!(
                "on {trig} -> status step={:02} {}\n",
                step + 1,
                active_tags.join(" ")
            ));
        }

        out.push_str("on groove_stop -> drum_fill off\n");
        out.push_str("on groove_stop -> eh_bank off\n");
        out
    }

    pub fn export_cscript(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("Failed creating cscript parent dir: {e}"))?;
            }
        }
        std::fs::write(path, self.to_cscript())
            .map_err(|e| format!("Failed writing .cscript file: {e}"))
    }

    /// Generates a `DECKS` E-H deck & stem-chop macro trigger `.cscript` file compatible with
    /// `LocalMacroScriptEngine::parse_cscript` and `GrooveboxPattern::from_cscript`.
    pub fn to_eh_stem_chop_cscript(&self, deck: EhDeckTarget, stem: StemChopKind) -> String {
        let mut out = self.to_cscript();
        let slot = deck.eh_slot();
        let deck_idx = deck.deck_index();
        let stem_str = stem.as_str();
        out.push_str(&format!(
            "\n# @audiolink deck={} eh_slot={slot} deck_index={deck_idx} stem_chop={stem_str}\n",
            deck.letter()
        ));
        out.push_str(&format!("on stem_chop_start -> eh_bank on\n"));
        out.push_str(&format!("on stem_chop_start -> eh_slot {slot} on\n"));
        out.push_str(&format!(
            "on stem_chop_start -> status Stem-Chop {} on Deck {}\n",
            stem.label(),
            deck.letter()
        ));
        for step in 0..NUM_STEPS {
            let synth_active = self.synth_lane[step].active;
            let drum_active = CORE_DRUM_LANES
                .iter()
                .any(|&(p, _)| self.pad_steps[p][step].active);
            let trig = format!("stem_chop_{stem_str}_{:02}", step + 1);
            if synth_active || drum_active {
                let vel = if synth_active {
                    self.synth_lane[step].velocity
                } else {
                    0.85
                };
                out.push_str(&format!("on {trig} -> eh_slot {slot} on\n"));
                out.push_str(&format!(
                    "on {trig} -> deck_volume {deck_idx} {:.2}\n",
                    vel.clamp(0.15, 1.0)
                ));
            } else {
                out.push_str(&format!("on {trig} -> eh_slot {slot} off\n"));
            }
        }
        out.push_str(&format!("on stem_chop_stop -> eh_slot {slot} off\n"));
        out.push_str("on stem_chop_stop -> eh_bank off\n");
        out
    }

    pub fn export_eh_stem_chop_cscript(
        &self,
        path: &Path,
        deck: EhDeckTarget,
        stem: StemChopKind,
    ) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("Failed creating stem-chop cscript dir: {e}"))?;
            }
        }
        std::fs::write(path, self.to_eh_stem_chop_cscript(deck, stem))
            .map_err(|e| format!("Failed writing stem-chop .cscript file: {e}"))
    }

    /// Parses and validates a Trellis/DECKS `.cscript` pattern script into a `GrooveboxPattern`
    /// plus a summary of executable rules and active step triggers.
    pub fn from_cscript(raw: &str) -> Result<(Self, CscriptSummary), String> {
        let mut pat = Self::empty("Custom .cscript", 126.0);
        let mut summary = CscriptSummary::default();

        for (line_idx, line) in raw.lines().enumerate() {
            let line_no = line_idx + 1;
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Some(comment) = trimmed.strip_prefix('#') {
                let c = comment.trim();
                if let Some(name) = c.strip_prefix("@pattern ") {
                    let n = name.trim();
                    if !n.is_empty() {
                        pat.name = n.to_string();
                    }
                } else if let Some(bpm_s) = c.strip_prefix("@bpm ") {
                    let bpm: f32 = bpm_s
                        .trim()
                        .parse()
                        .map_err(|_| format!("Line {line_no}: invalid @bpm value '{bpm_s}'"))?;
                    pat.bpm = bpm.clamp(40.0, 240.0);
                } else if let Some(swing_s) = c.strip_prefix("@swing ") {
                    let swing: f32 = swing_s
                        .trim()
                        .parse()
                        .map_err(|_| format!("Line {line_no}: invalid @swing value '{swing_s}'"))?;
                    pat.swing = swing.clamp(0.0, 0.75);
                } else if let Some(trellis) = c.strip_prefix("@trellis ") {
                    parse_trellis_step_line(trellis, line_no, &mut pat, &mut summary)?;
                }
                continue;
            }

            let Some(rest) = trimmed.strip_prefix("on ") else {
                return Err(format!(
                    "Line {line_no}: expected comment '#' or 'on <trigger> -> <action>'"
                ));
            };
            let Some((trig, action)) = rest.split_once("->") else {
                return Err(format!(
                    "Line {line_no}: missing '->' in rule '{trimmed}'"
                ));
            };
            if trig.trim().is_empty() || action.trim().is_empty() {
                return Err(format!(
                    "Line {line_no}: empty trigger or action in rule '{trimmed}'"
                ));
            }
            summary.rules.push(trimmed.to_string());
        }

        Ok((pat.sanitized(), summary))
    }
}

/// Summary produced when validating/applying a `.cscript` buffer.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CscriptSummary {
    pub rules: Vec<String>,
    pub active_steps: usize,
    pub drum_hits: usize,
    pub synth_hits: usize,
}

fn parse_trellis_step_line(
    trellis: &str,
    line_no: usize,
    pat: &mut GrooveboxPattern,
    summary: &mut CscriptSummary,
) -> Result<(), String> {
    let mut step_idx: Option<usize> = None;
    let mut triggers_str: Option<&str> = None;

    for tok in trellis.split_whitespace() {
        if let Some(v) = tok.strip_prefix("step=") {
            let s: usize = v
                .parse()
                .map_err(|_| format!("Line {line_no}: invalid step number '{v}'"))?;
            if !(1..=NUM_STEPS).contains(&s) {
                return Err(format!("Line {line_no}: step {s} out of 1..={NUM_STEPS}"));
            }
            step_idx = Some(s - 1);
        } else if let Some(v) = tok.strip_prefix("triggers=") {
            triggers_str = Some(v);
        }
    }

    let Some(s_idx) = step_idx else {
        return Ok(());
    };
    let Some(trigs) = triggers_str else {
        return Ok(());
    };

    summary.active_steps += 1;
    for raw_tag in split_trellis_tags(trigs) {
        let Some((kind, inner)) = raw_tag.split_once('(') else {
            continue;
        };
        let inner = inner.strip_suffix(')').unwrap_or(inner).trim();
        let kind_lc = kind.trim().to_ascii_lowercase();

        if kind_lc == "poly" {
            let (note_voicing, vel_s) = inner
                .split_once(',')
                .ok_or_else(|| format!("Line {line_no}: invalid poly tag '{raw_tag}'"))?;
            let (note_s, voicing_s) = note_voicing
                .split_once(':')
                .ok_or_else(|| format!("Line {line_no}: invalid poly note/voicing '{note_voicing}'"))?;
            let root_note = parse_midi_note_name(note_s.trim())
                .ok_or_else(|| format!("Line {line_no}: invalid MIDI note '{note_s}'"))?;
            let voicing = parse_chord_voicing(voicing_s.trim())
                .ok_or_else(|| format!("Line {line_no}: unknown voicing '{voicing_s}'"))?;
            let (vel, accent) = parse_vel_accent(vel_s.trim(), line_no)?;
            pat.synth_lane[s_idx] = SynthLaneStep {
                active: true,
                root_note,
                voicing,
                velocity: vel,
                accent,
                gate: 0.50,
            };
            summary.synth_hits += 1;
        } else if let Some(pad_idx) = drum_tag_to_pad(&kind_lc) {
            let (vel, accent) = parse_vel_accent(inner, line_no)?;
            pat.pad_steps[pad_idx][s_idx] = GrooveStep {
                active: true,
                velocity: vel,
                accent,
            };
            summary.drum_hits += 1;
        }
    }

    Ok(())
}

fn split_trellis_tags(input: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    for (i, ch) in input.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                let slice = input[start..i].trim();
                if !slice.is_empty() {
                    out.push(slice);
                }
                start = i + 1;
            }
            _ => {}
        }
    }
    let tail = input[start..].trim();
    if !tail.is_empty() {
        out.push(tail);
    }
    out
}

fn parse_vel_accent(raw: &str, line_no: usize) -> Result<(f32, bool), String> {
    let accent = raw.ends_with('!');
    let num = raw.trim_end_matches('!').trim();
    let vel: f32 = num
        .parse()
        .map_err(|_| format!("Line {line_no}: invalid velocity '{raw}'"))?;
    Ok((vel.clamp(0.0, 1.0), accent))
}

fn drum_tag_to_pad(tag: &str) -> Option<usize> {
    match tag {
        "kick" => Some(LANE_KICK_PAD),
        "snare" => Some(LANE_SNARE_PAD),
        "cl_hat" | "closed_hat" => Some(LANE_CLOSED_HAT_PAD),
        "op_hat" | "open_hat" => Some(LANE_OPEN_HAT_PAD),
        "clap" => Some(LANE_CLAP_PAD),
        "perc" => Some(LANE_PERC_PAD),
        _ => None,
    }
}

fn parse_chord_voicing(label: &str) -> Option<ChordVoicing> {
    ChordVoicing::ALL
        .into_iter()
        .find(|v| v.label().eq_ignore_ascii_case(label))
}

fn parse_midi_note_name(s: &str) -> Option<u8> {
    let bytes = s.as_bytes();
    if bytes.len() < 2 {
        return None;
    }
    let base = match bytes[0].to_ascii_uppercase() {
        b'C' => 0i32,
        b'D' => 2,
        b'E' => 4,
        b'F' => 5,
        b'G' => 7,
        b'A' => 9,
        b'B' => 11,
        _ => return None,
    };
    let (accidental, oct_str) = if bytes[1] == b'#' {
        (1i32, &s[2..])
    } else if bytes[1] == b'b' {
        (-1i32, &s[2..])
    } else {
        (0i32, &s[1..])
    };
    let oct: i32 = oct_str.parse().ok()?;
    let midi = (oct + 1) * 12 + base + accidental;
    (0..=127).contains(&midi).then_some(midi as u8)
}

/// Active synthesized drum voice state.
#[derive(Clone, Debug)]
struct DrumVoice {
    spec: GroovePadSpec,
    active: bool,
    t_s: f64,
    phase: f64,
    phase2: f64,
    metal_phases: [f64; 6],
    velocity: f64,
    accent: bool,
    rng_state: u32,
    hp_filter: Svf,
    bp_filter: Svf,
}

impl DrumVoice {
    fn new(spec: GroovePadSpec, sample_rate: f64) -> Self {
        let rng_state = 0x1357_2468 ^ ((spec.index as u32).wrapping_mul(0x9E37_79B9));
        let mut hp = Svf::default();
        hp.set(sample_rate, 6000.0, 0.9);
        let mut bp = Svf::default();
        bp.set(sample_rate, 1150.0, 1.6);
        Self {
            spec,
            active: false,
            t_s: 0.0,
            phase: 0.0,
            phase2: 0.0,
            metal_phases: [0.0; 6],
            velocity: 0.0,
            accent: false,
            rng_state,
            hp_filter: hp,
            bp_filter: bp,
        }
    }

    fn set_sample_rate(&mut self, sr: f64) {
        let hp_hz = (self.spec.base_hz as f64).clamp(120.0, sr * 0.42);
        self.hp_filter.set(sr, hp_hz, 0.9);
        self.bp_filter.set(sr, 1180.0, 1.4);
    }

    fn trigger(&mut self, velocity: f32, accent: bool, sr: f64) {
        self.active = true;
        self.t_s = 0.0;
        self.phase = 0.0;
        self.phase2 = 0.0;
        self.metal_phases = [0.0; 6];
        let boost = if accent { 1.18 } else { 1.0 };
        self.velocity = (velocity.clamp(0.0, 1.0) as f64 * boost).clamp(0.0, 1.18);
        self.accent = accent;
        self.set_sample_rate(sr);
    }

    fn choke(&mut self) {
        self.active = false;
    }

    #[inline]
    fn next_noise(&mut self) -> f64 {
        // Deterministic xorshift32 white noise in [-1.0, 1.0]
        let mut x = self.rng_state;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng_state = x;
        ((x as f64) / (u32::MAX as f64)) * 2.0 - 1.0
    }

    fn render_sample(&mut self, sr: f64) -> (f64, f64) {
        if !self.active {
            return (0.0, 0.0);
        }
        let dt = 1.0 / sr.max(1.0);
        let t = self.t_s;
        self.t_s += dt;

        let decay = (self.spec.decay_s as f64).max(0.02);
        let tone = self.spec.tone.clamp(0.0, 1.0) as f64;
        let base_hz = (self.spec.base_hz as f64).clamp(25.0, sr * 0.42);

        let mono = match self.spec.kind {
            PadVoiceKind::Kick => {
                // Fast exponential pitch drop from ~4.2x base_hz to base_hz + click transient
                let sweep = (-t / 0.032).exp();
                let inst_hz = (base_hz + base_hz * (2.6 + tone * 2.2) * sweep).clamp(20.0, sr * 0.42);
                self.phase = (self.phase + inst_hz * dt).rem_euclid(1.0);
                let body = (2.0 * PI * self.phase).sin();
                let click = (-t / 0.004).exp() * self.next_noise() * (0.25 + 0.35 * tone);
                let amp = (-t / decay).exp();
                let driven = ((body * (1.2 + tone * 0.8) + click) * amp).tanh();
                if amp < 0.0008 && t > 0.03 {
                    self.active = false;
                }
                driven * 0.95
            }
            PadVoiceKind::Snare => {
                self.phase = (self.phase + base_hz * dt).rem_euclid(1.0);
                self.phase2 = (self.phase2 + (base_hz * 1.72) * dt).rem_euclid(1.0);
                let body_env = (-t / (decay * 0.55)).exp();
                let body = ((2.0 * PI * self.phase).sin() * 0.65
                    + (2.0 * PI * self.phase2).sin() * 0.35)
                    * body_env;
                let noise = self.next_noise();
                self.hp_filter.set(sr, 1200.0 + tone * 1400.0, 0.85);
                let (_, hp, _) = self.hp_filter.tick(noise);
                let noise_env = (-t / decay).exp();
                if noise_env < 0.0008 && t > 0.03 {
                    self.active = false;
                }
                (body * 0.55 + hp * noise_env * (0.65 + tone * 0.45)).tanh() * 0.85
            }
            PadVoiceKind::ClosedHat | PadVoiceKind::OpenHat => {
                const RATIOS: [f64; 6] = [205.3, 304.4, 369.6, 522.7, 540.0, 800.0];
                let pitch_scale = (base_hz / 6800.0).clamp(0.5, 1.8);
                let mut cluster = 0.0;
                for (i, &r) in RATIOS.iter().enumerate() {
                    let f = (r * pitch_scale * (1.0 + tone * 0.25)).clamp(40.0, sr * 0.44);
                    self.metal_phases[i] = (self.metal_phases[i] + f * dt).rem_euclid(1.0);
                    cluster += if self.metal_phases[i] < 0.5 { 1.0 } else { -1.0 };
                }
                cluster /= 6.0;
                let mix = cluster * 0.65 + self.next_noise() * 0.35;
                self.hp_filter.set(sr, base_hz.clamp(2200.0, sr * 0.42), 1.0);
                let (_, hp, _) = self.hp_filter.tick(mix);
                let env = (-t / decay).exp();
                if env < 0.001 && t > 0.015 {
                    self.active = false;
                }
                hp * env * 0.72
            }
            PadVoiceKind::Clap => {
                // Multi-burst analog clap envelope (3 staggered 10ms hits + tail)
                let burst_env = if t < 0.010 {
                    (-t / 0.004).exp()
                } else if t < 0.021 {
                    (-(t - 0.010) / 0.004).exp() * 0.92
                } else if t < 0.032 {
                    (-(t - 0.021) / 0.004).exp() * 0.88
                } else {
                    (-(t - 0.032) / decay).exp() * 0.85
                };
                let noise = self.next_noise();
                self.bp_filter.set(sr, base_hz.clamp(600.0, 2600.0), 1.35 + tone * 0.8);
                let (_, _, bp) = self.bp_filter.tick(noise);
                if t > 0.04 && burst_env < 0.001 {
                    self.active = false;
                }
                (bp * burst_env * 1.45).tanh() * 0.82
            }
            PadVoiceKind::Perc => {
                // FM percussive tom / rimshot / zap
                let mod_hz = base_hz * (1.4 + tone * 2.1);
                self.phase2 = (self.phase2 + mod_hz * dt).rem_euclid(1.0);
                let fm_env = (-t / (decay * 0.35)).exp();
                let pitch_drop = 1.0 + tone * 1.2 * (-t / 0.022).exp();
                let car_hz = (base_hz * pitch_drop).clamp(30.0, sr * 0.42);
                self.phase = (self.phase + car_hz * dt).rem_euclid(1.0);
                let fm = (2.0 * PI * self.phase2).sin() * (tone * 1.6) * fm_env;
                let sig = (2.0 * PI * self.phase + fm).sin();
                let amp = (-t / decay).exp();
                if amp < 0.0008 && t > 0.02 {
                    self.active = false;
                }
                sig * amp * 0.85
            }
            PadVoiceKind::SynthNote | PadVoiceKind::SynthChord => {
                self.active = false;
                0.0
            }
        };

        let level = mono * self.velocity * (self.spec.gain as f64);
        let pan = (self.spec.pan as f64).clamp(-1.0, 1.0);
        let pan_l = ((1.0 - pan) * 0.5).clamp(0.1, 1.0) * 1.414;
        let pan_r = ((1.0 + pan) * 0.5).clamp(0.1, 1.0) * 1.414;
        (level * pan_l, level * pan_r)
    }
}

/// Complete Groovebox audio + pattern sequencer engine.
///
/// Combines 16 pads (12 synthesized drum voices with choke groups + 4 Poly Synth pads)
/// and a 16-step multi-lane sequencer with BPM clock, swing, and Poly Synth chord/bass lane.
#[derive(Clone, Debug)]
pub struct GrooveboxEngine {
    pub pattern: GrooveboxPattern,
    pub running: bool,
    pub current_step: usize,
    pub pads: Vec<GroovePadSpec>,
    voices: Vec<DrumVoice>,
    sample_rate: f64,
    sample_in_step: u64,
    active_synth_notes: Vec<u8>,
    limiter: Limiter,
    pub scope: Vec<f32>,
    scope_pos: usize,
    pub pad_flash: [f32; NUM_PADS],
}

impl GrooveboxEngine {
    pub fn new(sample_rate: f64, pattern: GrooveboxPattern) -> Self {
        let sr = sample_rate.max(8_000.0);
        let pads = default_pad_kit();
        let voices = pads.iter().cloned().map(|spec| DrumVoice::new(spec, sr)).collect();
        let limiter = Limiter::new(
            sr,
            LimiterParams {
                ceiling_db: -0.3,
                knee_db: 1.5,
                lookahead_ms: 0.68,
                release_ms: 140.0,
            },
        );
        Self {
            pattern: pattern.sanitized(),
            running: false,
            current_step: 0,
            pads,
            voices,
            sample_rate: sr,
            sample_in_step: 0,
            active_synth_notes: Vec::new(),
            limiter,
            scope: vec![0.0; 256],
            scope_pos: 0,
            pad_flash: [0.0; NUM_PADS],
        }
    }

    pub fn sample_rate(&self) -> f64 {
        self.sample_rate
    }

    pub fn set_sample_rate(&mut self, sr: f64) {
        let sr = sr.max(8_000.0);
        if (sr - self.sample_rate).abs() > 0.5 {
            self.sample_rate = sr;
            self.limiter.set_rate(sr);
            for v in &mut self.voices {
                v.set_sample_rate(sr);
            }
        }
    }

    /// Computes sample length of `step_idx` taking MPC-style swing into account.
    /// Even steps expand by `+swing * 0.5`, odd steps contract by `-swing * 0.5`
    /// so every 2-step pair stays locked to the exact BPM grid.
    pub fn step_duration_samples(&self, step_idx: usize) -> u64 {
        let bpm = self.pattern.bpm.clamp(40.0, 240.0) as f64;
        let base = (self.sample_rate * 60.0 / bpm) / 4.0;
        let offset = (self.pattern.swing.clamp(0.0, 0.75) as f64) * 0.5;
        let factor = if step_idx % 2 == 0 {
            1.0 + offset
        } else {
            1.0 - offset
        };
        (base * factor).round().max(1.0) as u64
    }

    pub fn set_running(&mut self, running: bool, synth: &mut PolySynth) {
        if self.running && !running {
            self.release_synth_lane_notes(synth);
            self.sample_in_step = 0;
        }
        self.running = running;
    }

    pub fn reset_playhead(&mut self, synth: &mut PolySynth) {
        self.release_synth_lane_notes(synth);
        self.current_step = 0;
        self.sample_in_step = 0;
    }

    /// Locks Groovebox BPM, transport, step, and sub-step sample phase to `SampleClockLock`.
    /// Respects swing pair timing so bar boundaries remain locked to `DECKS` E-H decks.
    pub fn sync_to_sample_lock(&mut self, lock: &SampleClockLock, synth: &mut PolySynth) -> i64 {
        self.pattern.bpm = (lock.bpm as f32).clamp(40.0, 240.0);
        let target_step = lock.step_idx % NUM_STEPS;
        let step_len = self.step_duration_samples(target_step).max(1);
        let base_len = ((self.sample_rate * 60.0 / (self.pattern.bpm as f64)) / 4.0)
            .round()
            .max(1.0);
        let ratio = (lock.sample_in_step as f64 / base_len).clamp(0.0, 0.999_999);
        let target_sample = ((ratio * step_len as f64).round() as u64).min(step_len - 1);

        let cur_abs = (self.current_step as i64) * (step_len as i64) + (self.sample_in_step as i64);
        let tgt_abs = (target_step as i64) * (step_len as i64) + (target_sample as i64);

        if self.current_step != target_step {
            self.release_synth_lane_notes(synth);
        }
        self.current_step = target_step;
        self.sample_in_step = target_sample;
        self.set_running(lock.playing, synth);
        tgt_abs - cur_abs
    }

    fn release_synth_lane_notes(&mut self, synth: &mut PolySynth) {
        for n in self.active_synth_notes.drain(..) {
            synth.note_off(n);
        }
    }

    /// Triggers one of the 16 pads live (honoring choke groups) or from the sequencer.
    pub fn trigger_pad(
        &mut self,
        pad_idx: usize,
        velocity: f32,
        accent: bool,
        synth: &mut PolySynth,
    ) {
        if pad_idx >= NUM_PADS {
            return;
        }
        let spec = &self.pads[pad_idx];
        self.pad_flash[pad_idx] = 1.0;

        if let Some(group) = spec.choke_group {
            for (i, v) in self.voices.iter_mut().enumerate() {
                if i != pad_idx && v.spec.choke_group == Some(group) {
                    v.choke();
                }
            }
        }

        if spec.kind.is_drum() {
            if let Some(v) = self.voices.get_mut(pad_idx) {
                v.spec.apply_params(PadParams::from(spec));
                v.trigger(velocity, accent, self.sample_rate);
            }
        } else {
            let vel = if accent {
                (velocity * 1.15).clamp(0.0, 1.0)
            } else {
                velocity.clamp(0.0, 1.0)
            };
            for &iv in spec.voicing.intervals() {
                synth.note_on(spec.midi_root.saturating_add(iv).min(127), vel);
            }
        }
    }

    pub fn release_pad(&mut self, pad_idx: usize, synth: &mut PolySynth) {
        if pad_idx >= NUM_PADS {
            return;
        }
        let spec = &self.pads[pad_idx];
        if !spec.kind.is_drum() {
            for &iv in spec.voicing.intervals() {
                synth.note_off(spec.midi_root.saturating_add(iv).min(127));
            }
        }
    }

    /// Advances the groovebox sequencer clock by one sample and triggers active drum pads & Poly Synth chords.
    pub fn tick_sample(&mut self, synth: &mut PolySynth) {
        if !self.running {
            return;
        }
        let step = self.current_step % NUM_STEPS;
        let sps = self.step_duration_samples(step);
        let synth_step = self.pattern.synth_lane[step];
        let gate_samples = ((sps as f32) * synth_step.gate.clamp(0.08, 0.95))
            .round()
            .max(1.0) as u64;

        if self.sample_in_step == 0 {
            for pad_idx in 0..NUM_PADS {
                let st = self.pattern.pad_steps[pad_idx][step];
                if st.active {
                    self.trigger_pad(pad_idx, st.velocity, st.accent, synth);
                }
            }

            self.release_synth_lane_notes(synth);
            if synth_step.active {
                let vel = if synth_step.accent {
                    (synth_step.velocity * 1.15).clamp(0.0, 1.0)
                } else {
                    synth_step.velocity.clamp(0.0, 1.0)
                };
                for &iv in synth_step.voicing.intervals() {
                    let n = synth_step.root_note.saturating_add(iv).min(127);
                    synth.note_on(n, vel);
                    self.active_synth_notes.push(n);
                }
            }
        } else if self.sample_in_step == gate_samples {
            self.release_synth_lane_notes(synth);
        }

        self.sample_in_step += 1;
        if self.sample_in_step >= sps {
            self.sample_in_step = 0;
            self.current_step = (self.current_step + 1) % NUM_STEPS;
        }
    }

    /// Renders one stereo frame summing the drum engine + `PolySynth` voices through the master limiter.
    pub fn render_stereo_frame(&mut self, synth: &mut PolySynth) -> (f32, f32) {
        let mut drum_l = 0.0f64;
        let mut drum_r = 0.0f64;
        for v in &mut self.voices {
            let (l, r) = v.render_sample(self.sample_rate);
            drum_l += l;
            drum_r += r;
        }
        let (syn_l, syn_r) = synth.render_stereo_frame();
        let sum_l = drum_l + syn_l as f64;
        let sum_r = drum_r + syn_r as f64;
        let (ol, or) = self.limiter.process(sum_l, sum_r);
        let fl = ol.clamp(-1.0, 1.0) as f32;
        let fr = or.clamp(-1.0, 1.0) as f32;

        if !self.scope.is_empty() {
            let idx = self.scope_pos % self.scope.len();
            self.scope[idx] = 0.5 * (fl + fr);
            self.scope_pos = self.scope_pos.wrapping_add(1);
        }
        (fl, fr)
    }

    pub fn active_drum_count(&self) -> usize {
        self.voices.iter().filter(|v| v.active).count()
    }
}

/// Renders `bars` bars of the Groovebox pattern + Poly Synth offline into interleaved stereo `f32` samples.
pub fn render_groovebox_to_samples(
    patch: &SynthPatch,
    pattern: &GrooveboxPattern,
    sample_rate: u32,
    bars: u32,
) -> Vec<f32> {
    let sr = sample_rate.max(8_000);
    let bars = bars.max(1);
    let mut offline_synth = PolySynth::new(sr as f64, patch.clone());
    let mut engine = GrooveboxEngine::new(sr as f64, pattern.clone());
    engine.running = true;

    let mut total_frames = 0usize;
    for _ in 0..bars {
        for s in 0..NUM_STEPS {
            total_frames += engine.step_duration_samples(s) as usize;
        }
    }

    let mut out = Vec::with_capacity(total_frames * 2);
    for _ in 0..total_frames {
        engine.tick_sample(&mut offline_synth);
        let (l, r) = engine.render_stereo_frame(&mut offline_synth);
        out.push(l);
        out.push(r);
    }
    out
}

/// Bounces `bars` bars of the Groovebox pattern + Poly Synth to a 16-bit PCM stereo `.wav` file.
pub fn bounce_groovebox_wav(
    path: &Path,
    patch: &SynthPatch,
    pattern: &GrooveboxPattern,
    sample_rate: u32,
    bars: u32,
) -> Result<BounceResult, String> {
    let samples = render_groovebox_to_samples(patch, pattern, sample_rate, bars);
    write_wav_pcm16_stereo(path, &samples, sample_rate)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drum_voices_synthesize_distinct_bounded_non_silent_audio() {
        let sr = 48_000.0;
        let mut synth = PolySynth::new(sr, SynthPatch::demo_bass());
        for pad_idx in [
            LANE_KICK_PAD,
            LANE_SNARE_PAD,
            LANE_CLOSED_HAT_PAD,
            LANE_OPEN_HAT_PAD,
            LANE_CLAP_PAD,
            LANE_PERC_PAD,
        ] {
            let mut engine = GrooveboxEngine::new(sr, GrooveboxPattern::empty("test", 120.0));
            engine.trigger_pad(pad_idx, 0.9, true, &mut synth);
            let mut peak = 0.0f32;
            for _ in 0..2400 {
                let (l, r) = engine.render_stereo_frame(&mut synth);
                assert!(l.is_finite() && r.is_finite());
                peak = peak.max(l.abs()).max(r.abs());
            }
            assert!(
                peak > 0.05,
                "Pad {pad_idx} ({}) must produce audible output, peak={peak}",
                engine.pads[pad_idx].name
            );
        }
    }

    #[test]
    fn closed_hat_chokes_open_hat_in_same_group() {
        let sr = 48_000.0;
        let mut synth = PolySynth::new(sr, SynthPatch::demo_bass());
        let mut engine = GrooveboxEngine::new(sr, GrooveboxPattern::empty("choke", 120.0));
        engine.trigger_pad(LANE_OPEN_HAT_PAD, 0.9, false, &mut synth);
        assert!(engine.voices[LANE_OPEN_HAT_PAD].active);
        engine.trigger_pad(LANE_CLOSED_HAT_PAD, 0.9, false, &mut synth);
        assert!(!engine.voices[LANE_OPEN_HAT_PAD].active);
        assert!(engine.voices[LANE_CLOSED_HAT_PAD].active);
    }

    #[test]
    fn swing_delays_odd_steps_while_preserving_bar_duration() {
        let sr = 48_000.0;
        let mut straight = GrooveboxPattern::warehouse_techno();
        straight.bpm = 120.0;
        straight.swing = 0.0;
        let e_straight = GrooveboxEngine::new(sr, straight);
        assert_eq!(e_straight.step_duration_samples(0), 6000);
        assert_eq!(e_straight.step_duration_samples(1), 6000);

        let mut swung = GrooveboxPattern::warehouse_techno();
        swung.bpm = 120.0;
        swung.swing = 0.50;
        let e_swung = GrooveboxEngine::new(sr, swung);
        let d0 = e_swung.step_duration_samples(0);
        let d1 = e_swung.step_duration_samples(1);
        assert!(d0 > 6000 && d1 < 6000, "expected swung pair d0={d0} d1={d1}");
        assert_eq!(d0 + d1, 12_000);
    }

    #[test]
    fn pattern_json_roundtrip_and_cscript_export_include_all_lanes() {
        let pat = GrooveboxPattern::warehouse_techno();
        let json = pat.to_json_pretty().unwrap();
        let parsed = GrooveboxPattern::from_json(&json).unwrap();
        assert_eq!(parsed, pat);

        let dir = std::env::temp_dir().join(format!("synth-gb-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let json_path = dir.join("pattern.json");
        pat.save_json(&json_path).unwrap();
        assert_eq!(GrooveboxPattern::load_json(&json_path).unwrap(), pat);

        let cscript_path = dir.join("pattern.cscript");
        pat.export_cscript(&cscript_path).unwrap();
        let cscript = std::fs::read_to_string(&cscript_path).unwrap();
        assert!(cscript.contains("# @schema combine.groovebox.pattern.v1"));
        assert!(cscript.contains("on groove_start -> eh_bank on"));
        assert!(cscript.contains("on groove_step_01 -> drum_fill on"));
        assert!(cscript.contains("poly(C3:Min7"));
        for line in cscript.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            assert!(
                trimmed.starts_with("on ") && trimmed.contains(" -> "),
                "invalid cscript rule: {trimmed}"
            );
        }

        let wav_path = dir.join("groove.wav");
        let res = bounce_groovebox_wav(&wav_path, &SynthPatch::demo_bass(), &pat, 48_000, 1).unwrap();
        assert!(res.frames > 40_000);
        assert!(res.peak_abs > 0.1, "groovebox WAV bounce must be audible");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn cscript_roundtrip_parses_metadata_lanes_and_rejects_bad_rules() {
        let pat = GrooveboxPattern::deep_house_swing();
        let script = pat.to_cscript();
        let (parsed, summary) = GrooveboxPattern::from_cscript(&script).unwrap();
        assert_eq!(parsed.name, pat.name);
        assert!((parsed.bpm - pat.bpm).abs() < 0.1);
        assert!((parsed.swing - pat.swing).abs() < 0.01);
        for &(pad_idx, _) in &CORE_DRUM_LANES {
            assert_eq!(parsed.pad_steps[pad_idx], pat.pad_steps[pad_idx]);
        }
        for s in 0..NUM_STEPS {
            assert_eq!(parsed.synth_lane[s].active, pat.synth_lane[s].active);
            assert_eq!(parsed.synth_lane[s].root_note, pat.synth_lane[s].root_note);
            assert_eq!(parsed.synth_lane[s].voicing, pat.synth_lane[s].voicing);
        }
        assert!(summary.rules.len() >= 10);
        assert!(summary.drum_hits > 0);
        assert!(summary.synth_hits > 0);

        let err = GrooveboxPattern::from_cscript("invalid_line_without_on").unwrap_err();
        assert!(err.contains("Line 1"));
    }

    #[test]
    fn eh_stem_chop_cscript_and_groovebox_master_clock_lock_work() {
        let pat = GrooveboxPattern::warehouse_techno();
        let script = pat.to_eh_stem_chop_cscript(EhDeckTarget::G, StemChopKind::Bass);
        assert!(script.contains("# @audiolink deck=G eh_slot=2 deck_index=6 stem_chop=bass"));
        assert!(script.contains("on stem_chop_start -> eh_slot 2 on"));
        assert!(script.contains("on stem_chop_bass_01 -> deck_volume 6"));
        let (parsed, summary) = GrooveboxPattern::from_cscript(&script).unwrap();
        assert_eq!(parsed.name, pat.name);
        assert!(summary.rules.len() >= 30);

        let sr = 48_000.0;
        let mut synth = PolySynth::new(sr, SynthPatch::demo_bass());
        let mut engine = GrooveboxEngine::new(sr, pat);
        let lock = SampleClockLock {
            bpm: 130.0,
            playing: true,
            bar_phase: 2.0,
            step_idx: 8,
            sample_in_step: 42,
            samples_per_step: 5538,
            beat_tick: 1920,
            audio_frame_anchor: 44_307,
            phase_error_ms: 0.0,
        };
        engine.sync_to_sample_lock(&lock, &mut synth);
        assert_eq!(engine.pattern.bpm, 130.0);
        assert!(engine.running);
        assert_eq!(engine.current_step, 8);
    }
}
