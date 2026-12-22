//! Transactional data model for Combine:Forage:
//! Hierarchy: `Project` -> `Song` (Scenes & Arranger Sections) -> `Group` (`A1..H1`)
//! -> `16 Sounds` -> `InsertSlot` chain (`Generator` / `FreqShifter` / `Reflex` / `EQ`),
//! plus `NoteEvent`, modulation automation lanes, `Undo/Redo` transaction log,
//! and `BrowserState` (`Library | Files`).

use crate::fx_dsp::{EqParams, FreqShifterParams, ReflexParams};
use crate::groovebox::PadVoiceKind;
use crate::sample_bank::is_supported_audio_path;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

pub const MAX_GROUPS: usize = 8;
pub const SOUNDS_PER_GROUP: usize = 16;

// ---------------------------------------------------------------------------
// Insert Slots & Parameters
// ---------------------------------------------------------------------------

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
    FreqShifter(FreqShifterParams),
    Reflex(ReflexParams),
    Eq(EqParams),
}

impl SlotPlugin {
    pub fn short_name(&self) -> &'static str {
        match self {
            Self::Sampler { .. } => "Sampler",
            Self::PolySynth { .. } => "PolySynth",
            Self::FreqShifter(_) => "Freq Shifter",
            Self::Reflex(_) => "Reflex",
            Self::Eq(_) => "EQ",
        }
    }

    pub fn title_upper(&self) -> &'static str {
        match self {
            Self::Sampler { .. } => "SAMPLER",
            Self::PolySynth { .. } => "POLYSYNTH",
            Self::FreqShifter(_) => "FREQ SHIFTER",
            Self::Reflex(_) => "REFLEX",
            Self::Eq(_) => "EQ",
        }
    }

    pub fn is_fx(&self) -> bool {
        matches!(self, Self::FreqShifter(_) | Self::Reflex(_) | Self::Eq(_))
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
// Group & Scene / Song Arranger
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SongViewMode {
    Ideas,
    Arranger,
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
    pub groups: Vec<Group>,
    pub scenes: Vec<Scene>,
    pub active_scene_idx: usize,
    pub active_group_idx: usize,
    pub active_sound_idx: usize,
    pub active_slot_idx: usize,
    pub slot_scope: SlotScope,
    pub song_view_mode: SongViewMode,
    pub pattern_edit_mode: PatternEditMode,
    pub step_pencil_mode: bool,
}

impl Default for ProjectData {
    fn default() -> Self {
        let groups = vec![
            Group::new(0, 1, true),  // A1: Orange
            Group::new(1, 2, false), // B1: Light Orange
            Group::new(2, 5, false), // C1: Lime
            Group::new(3, 7, false), // D1: Mint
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
            groups,
            scenes,
            active_scene_idx: 2, // Scene 3 highlighted in header/matrix matching Screenshot 1
            active_group_idx: 0, // Group A1
            active_sound_idx: 4, // Sound 5 focused matching Screenshot 1 & 2
            active_slot_idx: 0,
            slot_scope: SlotScope::Sound,
            song_view_mode: SongViewMode::Ideas,
            pattern_edit_mode: PatternEditMode::KeyboardRoll,
            step_pencil_mode: false,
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
}
