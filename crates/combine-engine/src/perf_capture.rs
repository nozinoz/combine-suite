//! Performance Capture & Non-Destructive Set Re-Editing (`V2-110` / `V2-065`).
//!
//! Captures controller & mixer commands at engine-apply frame anchors (`PerfEvent`),
//! stores them with track content fingerprints (`PerfSessionScript`), supports
//! non-destructive punch-in range overrides and post-mix edits, deterministic JSON
//! serialization, and bit-exact offline rendering (`OfflineRenderDriver`).
//!
//! Boundary rule: zero `egui`, `eframe`, `cpal`, `windows-sys`, `ort`, or `cfg(windows)`.

use std::collections::BTreeMap;

use combine_api::trellis::BeatTick;

use crate::deck_dsp::{DeckDsp, DeckKind, SynthWaveform};
use crate::drum_fill::DrumFillEngine;
use crate::json_lite::JsonValue;
use crate::master_bus::MasterBus;

/// Target category for filtering punch-in edits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PerfTargetKind {
    TrackLoad,
    PlayState,
    Cue,
    Fader,
    Eq,
    Filter,
    Gain,
    StemMute,
    MasterGain,
    Param,
    DeckKind,
    DrumFill,
    Synth,
}

/// Captured performance action payload.
#[derive(Debug, Clone, PartialEq)]
pub enum PerfEventKind {
    TrackLoad {
        track_sha256: String,
        bpm: f32,
        first_beat_frame: u64,
    },
    PlayState {
        playing: bool,
    },
    Cue {
        active: bool,
        cue_frame: u64,
    },
    Fader {
        value: f32,
    },
    Eq {
        low: f32,
        mid: f32,
        high: f32,
    },
    Filter {
        value: f32,
    },
    Gain {
        value: f32,
    },
    StemMute {
        stem_idx: u8,
        muted: bool,
    },
    MasterGain {
        value: f32,
    },
    Param {
        param_id: u32,
        value: f32,
    },
    DeckKindChange {
        kind: DeckKind,
    },
    DrumFill {
        density: Option<f32>,
        toggle_buildup: bool,
        cancel_buildup: bool,
        trigger_crash: bool,
    },
    SynthNote {
        note: u8,
        velocity: f32,
        on: bool,
    },
    SynthPatch {
        waveform: SynthWaveform,
        cutoff: f32,
        fm_amount: f32,
    },
}

impl PerfEventKind {
    pub fn target_kind(&self) -> PerfTargetKind {
        match self {
            Self::TrackLoad { .. } => PerfTargetKind::TrackLoad,
            Self::PlayState { .. } => PerfTargetKind::PlayState,
            Self::Cue { .. } => PerfTargetKind::Cue,
            Self::Fader { .. } => PerfTargetKind::Fader,
            Self::Eq { .. } => PerfTargetKind::Eq,
            Self::Filter { .. } => PerfTargetKind::Filter,
            Self::Gain { .. } => PerfTargetKind::Gain,
            Self::StemMute { .. } => PerfTargetKind::StemMute,
            Self::MasterGain { .. } => PerfTargetKind::MasterGain,
            Self::Param { .. } => PerfTargetKind::Param,
            Self::DeckKindChange { .. } => PerfTargetKind::DeckKind,
            Self::DrumFill { .. } => PerfTargetKind::DrumFill,
            Self::SynthNote { .. } | Self::SynthPatch { .. } => PerfTargetKind::Synth,
        }
    }

    fn type_tag(&self) -> &'static str {
        match self {
            Self::TrackLoad { .. } => "track_load",
            Self::PlayState { .. } => "play_state",
            Self::Cue { .. } => "cue",
            Self::Fader { .. } => "fader",
            Self::Eq { .. } => "eq",
            Self::Filter { .. } => "filter",
            Self::Gain { .. } => "gain",
            Self::StemMute { .. } => "stem_mute",
            Self::MasterGain { .. } => "master_gain",
            Self::Param { .. } => "param",
            Self::DeckKindChange { .. } => "deck_kind",
            Self::DrumFill { .. } => "drum_fill",
            Self::SynthNote { .. } => "synth_note",
            Self::SynthPatch { .. } => "synth_patch",
        }
    }
}

/// Single deterministic performance capture event stamped at audio-thread apply time.
#[derive(Debug, Clone, PartialEq)]
pub struct PerfEvent {
    pub seq: u64,
    pub frame: u64,
    pub beat_tick: BeatTick,
    /// Deck index `0..8` (`A..H`), or `255` for master bus.
    pub deck: u8,
    pub source_user: String,
    pub source_machine: String,
    /// CLAP `IS_LIVE` hand-input flag.
    pub is_live: bool,
    /// CLAP `DONT_RECORD` flag — skipped during live recording.
    pub dont_record: bool,
    pub kind: PerfEventKind,
}

impl PerfEvent {
    pub fn new(seq: u64, frame: u64, beat_tick: BeatTick, deck: u8, kind: PerfEventKind) -> Self {
        Self {
            seq,
            frame,
            beat_tick,
            deck,
            source_user: "local".to_string(),
            source_machine: "combine".to_string(),
            is_live: true,
            dont_record: false,
            kind,
        }
    }
}

/// Content-addressed track reference used in a captured session (never mutates original files).
#[derive(Debug, Clone, PartialEq)]
pub struct PerfTrackRef {
    pub deck: u8,
    pub track_sha256: String,
    pub sample_rate: u32,
    pub bpm: f32,
    pub stem_cache_id: Option<String>,
}

/// Snapshot of replaced events saved on every non-destructive punch-in edit.
#[derive(Debug, Clone, PartialEq)]
pub struct PunchInRevision {
    pub start_frame: u64,
    pub end_frame: u64,
    pub previous_events: Vec<PerfEvent>,
}

/// Complete non-destructive performance capture script (`V2-110` / `V2-065`).
#[derive(Debug, Clone, PartialEq)]
pub struct PerfSessionScript {
    pub schema_version: u32,
    pub session_id: String,
    pub build_id: String,
    pub sample_rate: u32,
    pub block_frames: usize,
    pub active_decks: u8,
    pub tracks: Vec<PerfTrackRef>,
    pub events: Vec<PerfEvent>,
    revisions: Vec<PunchInRevision>,
}

impl PerfSessionScript {
    pub fn new(
        session_id: impl Into<String>,
        build_id: impl Into<String>,
        sample_rate: u32,
        block_frames: usize,
    ) -> Self {
        Self {
            schema_version: 1,
            session_id: session_id.into(),
            build_id: build_id.into(),
            sample_rate: sample_rate.max(8_000),
            block_frames: block_frames.max(1),
            active_decks: 4,
            tracks: Vec::new(),
            events: Vec::new(),
            revisions: Vec::new(),
        }
    }

    /// Record a live event unless marked `dont_record`, preserving canonical `(frame, seq)` order.
    pub fn record_event(&mut self, event: PerfEvent) -> bool {
        if event.dont_record {
            return false;
        }
        self.events.push(event);
        self.sort_events();
        true
    }

    pub fn sort_events(&mut self) {
        self.events
            .sort_by_key(|e| (e.frame, e.beat_tick.0, e.seq));
    }

    /// Non-destructive punch-in range override over `[start_frame, end_frame]`.
    ///
    /// Saves the prior events into `revisions` for undo/rollback, replaces matching events
    /// (filtered by optional `deck_filter` and `target_filter`), inserts `replacement`,
    /// and re-sorts deterministically.
    pub fn punch_in_replace(
        &mut self,
        start_frame: u64,
        end_frame: u64,
        deck_filter: Option<u8>,
        target_filter: Option<PerfTargetKind>,
        replacement: Vec<PerfEvent>,
    ) -> usize {
        let (lo, hi) = if start_frame <= end_frame {
            (start_frame, end_frame)
        } else {
            (end_frame, start_frame)
        };

        self.revisions.push(PunchInRevision {
            start_frame: lo,
            end_frame: hi,
            previous_events: self.events.clone(),
        });

        let mut removed = 0usize;
        self.events.retain(|ev| {
            let in_range = ev.frame >= lo && ev.frame <= hi;
            let deck_ok = deck_filter.is_none_or(|d| ev.deck == d);
            let target_ok = target_filter.is_none_or(|t| ev.kind.target_kind() == t);
            if in_range && deck_ok && target_ok {
                removed += 1;
                false
            } else {
                true
            }
        });

        for ev in replacement {
            if !ev.dont_record {
                self.events.push(ev);
            }
        }
        self.sort_events();
        removed
    }

    /// Non-destructive punch-in range override expressed in `BeatTick` coordinates.
    pub fn punch_in_beat_range(
        &mut self,
        start_tick: BeatTick,
        end_tick: BeatTick,
        deck_filter: Option<u8>,
        target_filter: Option<PerfTargetKind>,
        replacement: Vec<PerfEvent>,
    ) -> usize {
        let (lo, hi) = if start_tick <= end_tick {
            (start_tick, end_tick)
        } else {
            (end_tick, start_tick)
        };
        let min_frame = self
            .events
            .iter()
            .filter(|e| e.beat_tick >= lo && e.beat_tick <= hi)
            .map(|e| e.frame)
            .min()
            .unwrap_or(0);
        let max_frame = self
            .events
            .iter()
            .filter(|e| e.beat_tick >= lo && e.beat_tick <= hi)
            .map(|e| e.frame)
            .max()
            .unwrap_or(u64::MAX);

        self.revisions.push(PunchInRevision {
            start_frame: min_frame,
            end_frame: max_frame,
            previous_events: self.events.clone(),
        });

        let mut removed = 0usize;
        self.events.retain(|ev| {
            let in_range = ev.beat_tick >= lo && ev.beat_tick <= hi;
            let deck_ok = deck_filter.is_none_or(|d| ev.deck == d);
            let target_ok = target_filter.is_none_or(|t| ev.kind.target_kind() == t);
            if in_range && deck_ok && target_ok {
                removed += 1;
                false
            } else {
                true
            }
        });

        for ev in replacement {
            if !ev.dont_record {
                self.events.push(ev);
            }
        }
        self.sort_events();
        removed
    }

    /// Non-destructively edit a single event by `seq`, saving revision history first.
    pub fn edit_event(&mut self, seq: u64, new_kind: PerfEventKind) -> bool {
        let Some(pos) = self.events.iter().position(|e| e.seq == seq) else {
            return false;
        };
        let frame = self.events[pos].frame;
        self.revisions.push(PunchInRevision {
            start_frame: frame,
            end_frame: frame,
            previous_events: self.events.clone(),
        });
        self.events[pos].kind = new_kind;
        true
    }

    /// Revert the most recent punch-in or single-event edit.
    pub fn revert_last_edit(&mut self) -> bool {
        let Some(rev) = self.revisions.pop() else {
            return false;
        };
        self.events = rev.previous_events;
        true
    }

    pub fn revision_count(&self) -> usize {
        self.revisions.len()
    }

    /// Deterministic canonical JSON serialization (`BTreeMap` sorted keys).
    pub fn to_json(&self) -> String {
        let mut sorted_tracks = self.tracks.clone();
        sorted_tracks.sort_by_key(|t| (t.deck, t.track_sha256.clone()));

        let mut sorted_events = self.events.clone();
        sorted_events.sort_by_key(|e| (e.frame, e.beat_tick.0, e.seq));

        let tracks_json = sorted_tracks
            .into_iter()
            .map(|t| {
                let mut m = BTreeMap::new();
                m.insert("deck".into(), JsonValue::Int(t.deck as i64));
                m.insert("track_sha256".into(), JsonValue::String(t.track_sha256));
                m.insert("sample_rate".into(), JsonValue::Int(t.sample_rate as i64));
                m.insert("bpm".into(), JsonValue::Float(quantize_f32(t.bpm)));
                m.insert(
                    "stem_cache_id".into(),
                    match t.stem_cache_id {
                        Some(s) => JsonValue::String(s),
                        None => JsonValue::Null,
                    },
                );
                JsonValue::Object(m)
            })
            .collect();

        let events_json = sorted_events.iter().map(event_to_json).collect();

        let mut root = BTreeMap::new();
        root.insert("schema_version".into(), JsonValue::Int(self.schema_version as i64));
        root.insert("session_id".into(), JsonValue::String(self.session_id.clone()));
        root.insert("build_id".into(), JsonValue::String(self.build_id.clone()));
        root.insert("sample_rate".into(), JsonValue::Int(self.sample_rate as i64));
        root.insert("block_frames".into(), JsonValue::Int(self.block_frames as i64));
        root.insert("active_decks".into(), JsonValue::Int(self.active_decks as i64));
        root.insert("tracks".into(), JsonValue::Array(tracks_json));
        root.insert("events".into(), JsonValue::Array(events_json));
        JsonValue::Object(root).to_json_string()
    }

    /// Deserialize a [`PerfSessionScript`] from deterministic JSON.
    pub fn from_json(json: &str) -> Result<Self, String> {
        let root = JsonValue::parse(json)?;
        let obj = root
            .as_object()
            .ok_or_else(|| "expected root JSON object".to_string())?;

        let schema_version = obj
            .get("schema_version")
            .and_then(JsonValue::as_u64)
            .ok_or_else(|| "missing schema_version".to_string())? as u32;
        let session_id = obj
            .get("session_id")
            .and_then(JsonValue::as_str)
            .ok_or_else(|| "missing session_id".to_string())?
            .to_string();
        let build_id = obj
            .get("build_id")
            .and_then(JsonValue::as_str)
            .unwrap_or("unknown")
            .to_string();
        let sample_rate = obj
            .get("sample_rate")
            .and_then(JsonValue::as_u64)
            .ok_or_else(|| "missing sample_rate".to_string())? as u32;
        let block_frames = obj
            .get("block_frames")
            .and_then(JsonValue::as_u64)
            .ok_or_else(|| "missing block_frames".to_string())? as usize;
        let active_decks = obj
            .get("active_decks")
            .and_then(JsonValue::as_u64)
            .unwrap_or(4) as u8;

        let mut tracks = Vec::new();
        if let Some(arr) = obj.get("tracks").and_then(JsonValue::as_array) {
            for t in arr {
                let deck = t
                    .get("deck")
                    .and_then(JsonValue::as_u64)
                    .ok_or_else(|| "track missing deck".to_string())? as u8;
                let track_sha256 = t
                    .get("track_sha256")
                    .and_then(JsonValue::as_str)
                    .ok_or_else(|| "track missing track_sha256".to_string())?
                    .to_string();
                let sr = t
                    .get("sample_rate")
                    .and_then(JsonValue::as_u64)
                    .unwrap_or(sample_rate as u64) as u32;
                let bpm = t.get("bpm").and_then(JsonValue::as_f64).unwrap_or(120.0) as f32;
                let stem_cache_id = t
                    .get("stem_cache_id")
                    .and_then(JsonValue::as_str)
                    .map(str::to_string);
                tracks.push(PerfTrackRef {
                    deck,
                    track_sha256,
                    sample_rate: sr,
                    bpm,
                    stem_cache_id,
                });
            }
        }

        let mut events = Vec::new();
        if let Some(arr) = obj.get("events").and_then(JsonValue::as_array) {
            for ev in arr {
                events.push(event_from_json(ev)?);
            }
        }

        let mut script = Self {
            schema_version,
            session_id,
            build_id,
            sample_rate: sample_rate.max(8_000),
            block_frames: block_frames.max(1),
            active_decks: active_decks.clamp(4, 8),
            tracks,
            events,
            revisions: Vec::new(),
        };
        script.sort_events();
        Ok(script)
    }
}

fn quantize_f32(v: f32) -> f64 {
    if !v.is_finite() {
        0.0
    } else {
        // Use exact f32 -> f64 widening rounded to 6 decimal places for deterministic JSON.
        let scaled = (v as f64 * 1_000_000.0).round();
        scaled / 1_000_000.0
    }
}

fn event_to_json(ev: &PerfEvent) -> JsonValue {
    let mut payload = BTreeMap::new();
    match &ev.kind {
        PerfEventKind::TrackLoad {
            track_sha256,
            bpm,
            first_beat_frame,
        } => {
            payload.insert("track_sha256".into(), JsonValue::String(track_sha256.clone()));
            payload.insert("bpm".into(), JsonValue::Float(quantize_f32(*bpm)));
            payload.insert("first_beat_frame".into(), JsonValue::Int(*first_beat_frame as i64));
        }
        PerfEventKind::PlayState { playing } => {
            payload.insert("playing".into(), JsonValue::Bool(*playing));
        }
        PerfEventKind::Cue { active, cue_frame } => {
            payload.insert("active".into(), JsonValue::Bool(*active));
            payload.insert("cue_frame".into(), JsonValue::Int(*cue_frame as i64));
        }
        PerfEventKind::Fader { value }
        | PerfEventKind::Filter { value }
        | PerfEventKind::Gain { value }
        | PerfEventKind::MasterGain { value } => {
            payload.insert("value".into(), JsonValue::Float(quantize_f32(*value)));
        }
        PerfEventKind::Eq { low, mid, high } => {
            payload.insert("low".into(), JsonValue::Float(quantize_f32(*low)));
            payload.insert("mid".into(), JsonValue::Float(quantize_f32(*mid)));
            payload.insert("high".into(), JsonValue::Float(quantize_f32(*high)));
        }
        PerfEventKind::StemMute { stem_idx, muted } => {
            payload.insert("stem_idx".into(), JsonValue::Int(*stem_idx as i64));
            payload.insert("muted".into(), JsonValue::Bool(*muted));
        }
        PerfEventKind::Param { param_id, value } => {
            payload.insert("param_id".into(), JsonValue::Int(*param_id as i64));
            payload.insert("value".into(), JsonValue::Float(quantize_f32(*value)));
        }
        PerfEventKind::DeckKindChange { kind } => {
            payload.insert("kind".into(), JsonValue::String(kind.label().into()));
        }
        PerfEventKind::DrumFill {
            density,
            toggle_buildup,
            cancel_buildup,
            trigger_crash,
        } => {
            payload.insert(
                "density".into(),
                match density {
                    Some(d) => JsonValue::Float(quantize_f32(*d)),
                    None => JsonValue::Null,
                },
            );
            payload.insert("toggle_buildup".into(), JsonValue::Bool(*toggle_buildup));
            payload.insert("cancel_buildup".into(), JsonValue::Bool(*cancel_buildup));
            payload.insert("trigger_crash".into(), JsonValue::Bool(*trigger_crash));
        }
        PerfEventKind::SynthNote { note, velocity, on } => {
            payload.insert("note".into(), JsonValue::Int(*note as i64));
            payload.insert("velocity".into(), JsonValue::Float(quantize_f32(*velocity)));
            payload.insert("on".into(), JsonValue::Bool(*on));
        }
        PerfEventKind::SynthPatch {
            waveform,
            cutoff,
            fm_amount,
        } => {
            let wf = match waveform {
                SynthWaveform::Sine => "sine",
                SynthWaveform::Saw => "saw",
                SynthWaveform::Square => "square",
                SynthWaveform::Triangle => "triangle",
            };
            payload.insert("waveform".into(), JsonValue::String(wf.into()));
            payload.insert("cutoff".into(), JsonValue::Float(quantize_f32(*cutoff)));
            payload.insert("fm_amount".into(), JsonValue::Float(quantize_f32(*fm_amount)));
        }
    }

    let mut m = BTreeMap::new();
    m.insert("seq".into(), JsonValue::Int(ev.seq as i64));
    m.insert("frame".into(), JsonValue::Int(ev.frame as i64));
    m.insert("beat_tick".into(), JsonValue::Int(ev.beat_tick.0));
    m.insert("deck".into(), JsonValue::Int(ev.deck as i64));
    m.insert("source_user".into(), JsonValue::String(ev.source_user.clone()));
    m.insert("source_machine".into(), JsonValue::String(ev.source_machine.clone()));
    m.insert("is_live".into(), JsonValue::Bool(ev.is_live));
    m.insert("dont_record".into(), JsonValue::Bool(ev.dont_record));
    m.insert("kind".into(), JsonValue::String(ev.kind.type_tag().into()));
    m.insert("payload".into(), JsonValue::Object(payload));
    JsonValue::Object(m)
}

fn event_from_json(val: &JsonValue) -> Result<PerfEvent, String> {
    let seq = val
        .get("seq")
        .and_then(JsonValue::as_u64)
        .ok_or_else(|| "event missing seq".to_string())?;
    let frame = val
        .get("frame")
        .and_then(JsonValue::as_u64)
        .ok_or_else(|| "event missing frame".to_string())?;
    let beat_tick = BeatTick(
        val.get("beat_tick")
            .and_then(JsonValue::as_i64)
            .unwrap_or(0),
    );
    let deck = val
        .get("deck")
        .and_then(JsonValue::as_u64)
        .ok_or_else(|| "event missing deck".to_string())? as u8;
    let source_user = val
        .get("source_user")
        .and_then(JsonValue::as_str)
        .unwrap_or("local")
        .to_string();
    let source_machine = val
        .get("source_machine")
        .and_then(JsonValue::as_str)
        .unwrap_or("combine")
        .to_string();
    let is_live = val
        .get("is_live")
        .and_then(JsonValue::as_bool)
        .unwrap_or(true);
    let dont_record = val
        .get("dont_record")
        .and_then(JsonValue::as_bool)
        .unwrap_or(false);
    let kind_str = val
        .get("kind")
        .and_then(JsonValue::as_str)
        .ok_or_else(|| "event missing kind".to_string())?;
    let p = val
        .get("payload")
        .ok_or_else(|| "event missing payload".to_string())?;

    let kind = match kind_str {
        "track_load" => PerfEventKind::TrackLoad {
            track_sha256: p
                .get("track_sha256")
                .and_then(JsonValue::as_str)
                .unwrap_or_default()
                .to_string(),
            bpm: p.get("bpm").and_then(JsonValue::as_f64).unwrap_or(120.0) as f32,
            first_beat_frame: p
                .get("first_beat_frame")
                .and_then(JsonValue::as_u64)
                .unwrap_or(0),
        },
        "play_state" => PerfEventKind::PlayState {
            playing: p.get("playing").and_then(JsonValue::as_bool).unwrap_or(false),
        },
        "cue" => PerfEventKind::Cue {
            active: p.get("active").and_then(JsonValue::as_bool).unwrap_or(false),
            cue_frame: p.get("cue_frame").and_then(JsonValue::as_u64).unwrap_or(0),
        },
        "fader" => PerfEventKind::Fader {
            value: p.get("value").and_then(JsonValue::as_f64).unwrap_or(1.0) as f32,
        },
        "filter" => PerfEventKind::Filter {
            value: p.get("value").and_then(JsonValue::as_f64).unwrap_or(0.5) as f32,
        },
        "gain" => PerfEventKind::Gain {
            value: p.get("value").and_then(JsonValue::as_f64).unwrap_or(1.0) as f32,
        },
        "master_gain" => PerfEventKind::MasterGain {
            value: p.get("value").and_then(JsonValue::as_f64).unwrap_or(1.0) as f32,
        },
        "eq" => PerfEventKind::Eq {
            low: p.get("low").and_then(JsonValue::as_f64).unwrap_or(1.0) as f32,
            mid: p.get("mid").and_then(JsonValue::as_f64).unwrap_or(1.0) as f32,
            high: p.get("high").and_then(JsonValue::as_f64).unwrap_or(1.0) as f32,
        },
        "stem_mute" => PerfEventKind::StemMute {
            stem_idx: p.get("stem_idx").and_then(JsonValue::as_u64).unwrap_or(0) as u8,
            muted: p.get("muted").and_then(JsonValue::as_bool).unwrap_or(false),
        },
        "param" => PerfEventKind::Param {
            param_id: p.get("param_id").and_then(JsonValue::as_u64).unwrap_or(0) as u32,
            value: p.get("value").and_then(JsonValue::as_f64).unwrap_or(0.0) as f32,
        },
        "deck_kind" => PerfEventKind::DeckKindChange {
            kind: p
                .get("kind")
                .and_then(JsonValue::as_str)
                .and_then(DeckKind::from_label)
                .unwrap_or(DeckKind::Track),
        },
        "drum_fill" => PerfEventKind::DrumFill {
            density: p.get("density").and_then(JsonValue::as_f64).map(|v| v as f32),
            toggle_buildup: p
                .get("toggle_buildup")
                .and_then(JsonValue::as_bool)
                .unwrap_or(false),
            cancel_buildup: p
                .get("cancel_buildup")
                .and_then(JsonValue::as_bool)
                .unwrap_or(false),
            trigger_crash: p
                .get("trigger_crash")
                .and_then(JsonValue::as_bool)
                .unwrap_or(false),
        },
        "synth_note" => PerfEventKind::SynthNote {
            note: p.get("note").and_then(JsonValue::as_u64).unwrap_or(60) as u8,
            velocity: p.get("velocity").and_then(JsonValue::as_f64).unwrap_or(0.85) as f32,
            on: p.get("on").and_then(JsonValue::as_bool).unwrap_or(true),
        },
        "synth_patch" => PerfEventKind::SynthPatch {
            waveform: p
                .get("waveform")
                .and_then(JsonValue::as_str)
                .and_then(SynthWaveform::from_label)
                .unwrap_or(SynthWaveform::Saw),
            cutoff: p.get("cutoff").and_then(JsonValue::as_f64).unwrap_or(0.72) as f32,
            fm_amount: p.get("fm_amount").and_then(JsonValue::as_f64).unwrap_or(0.15) as f32,
        },
        other => return Err(format!("unknown perf event kind `{other}`")),
    };

    Ok(PerfEvent {
        seq,
        frame,
        beat_tick,
        deck,
        source_user,
        source_machine,
        is_live,
        dont_record,
        kind,
    })
}

// -----------------------------------------------------------------------------
// Offline Render Driver
// -----------------------------------------------------------------------------

/// Audio frame provider for deterministic offline session replay.
pub trait PerfAudioSource {
    fn render_deck_block(
        &mut self,
        deck: u8,
        session_frame: u64,
        track_frame: u64,
        out_l: &mut [f32],
        out_r: &mut [f32],
    );
}

/// In-memory PCM track source keyed by deck index for deterministic offline tests/renders.
#[derive(Debug, Default, Clone)]
pub struct MemoryTrackSource {
    pub decks: BTreeMap<u8, (Vec<f32>, Vec<f32>)>,
}

impl MemoryTrackSource {
    pub fn insert_deck(&mut self, deck: u8, left: Vec<f32>, right: Vec<f32>) {
        self.decks.insert(deck, (left, right));
    }
}

impl PerfAudioSource for MemoryTrackSource {
    fn render_deck_block(
        &mut self,
        deck: u8,
        _session_frame: u64,
        track_frame: u64,
        out_l: &mut [f32],
        out_r: &mut [f32],
    ) {
        let len = out_l.len().min(out_r.len());
        if let Some((src_l, src_r)) = self.decks.get(&deck) {
            for i in 0..len {
                let idx = track_frame as usize + i;
                if idx < src_l.len() && idx < src_r.len() {
                    out_l[i] = src_l[idx];
                    out_r[i] = src_r[idx];
                } else {
                    out_l[i] = 0.0;
                    out_r[i] = 0.0;
                }
            }
        } else {
            out_l[..len].fill(0.0);
            out_r[..len].fill(0.0);
        }
    }
}

/// Continuous live beat-stamped performance capture recorder attached to [`crate::service::EngineServiceState`].
#[derive(Debug, Clone)]
pub struct PerfCaptureRecorder {
    pub active: bool,
    pub script: PerfSessionScript,
    pub next_seq: u64,
    pub source_user: String,
    pub source_machine: String,
}

impl PerfCaptureRecorder {
    pub fn new(sample_rate: u32, block_frames: usize, active_decks: u8) -> Self {
        let mut script = PerfSessionScript::new("live-session", "combine-v2", sample_rate, block_frames);
        script.active_decks = active_decks.clamp(4, 8);
        Self {
            active: false,
            script,
            next_seq: 1,
            source_user: "local".to_string(),
            source_machine: "combine".to_string(),
        }
    }

    pub fn start(&mut self, session_id: Option<&str>, active_decks: u8) {
        if let Some(id) = session_id
            && !id.trim().is_empty()
        {
            self.script.session_id = id.trim().to_string();
        }
        self.script.active_decks = active_decks.clamp(4, 8);
        self.active = true;
    }

    pub fn stop(&mut self) {
        self.active = false;
    }

    pub fn clear(&mut self) {
        self.script.events.clear();
        self.next_seq = 1;
    }

    pub fn record_at(
        &mut self,
        frame: u64,
        beat_tick: BeatTick,
        deck: u8,
        kind: PerfEventKind,
    ) -> bool {
        if !self.active {
            return false;
        }
        let seq = self.next_seq;
        self.next_seq = self.next_seq.saturating_add(1);
        let mut ev = PerfEvent::new(seq, frame, beat_tick, deck, kind);
        ev.source_user = self.source_user.clone();
        ev.source_machine = self.source_machine.clone();
        self.script.record_event(ev)
    }
}

/// Output of an offline performance render pass.
#[derive(Debug, Clone, PartialEq)]
pub struct OfflineRenderResult {
    pub left: Vec<f32>,
    pub right: Vec<f32>,
    pub peak: f32,
    pub frames_rendered: u64,
    pub events_applied: usize,
}

impl OfflineRenderResult {
    /// Encode rendered stereo buffers as a deterministic 16-bit PCM RIFF/WAVE file.
    pub fn to_wav_pcm16(&self, sample_rate: u32) -> Vec<u8> {
        encode_wav_pcm16_stereo(&self.left, &self.right, sample_rate)
    }

    /// Encode rendered stereo buffers as a deterministic 32-bit IEEE float RIFF/WAVE file.
    pub fn to_wav_f32(&self, sample_rate: u32) -> Vec<u8> {
        encode_wav_f32_stereo(&self.left, &self.right, sample_rate)
    }

    /// Return interleaved stereo `f32` frames (`[L0, R0, L1, R1, ...]`).
    pub fn to_interleaved_stereo(&self) -> Vec<f32> {
        let n = self.left.len().min(self.right.len());
        let mut out = Vec::with_capacity(n * 2);
        for i in 0..n {
            out.push(self.left[i]);
            out.push(self.right[i]);
        }
        out
    }
}

/// Encode stereo split `f32` buffers as deterministic 16-bit PCM WAV bytes.
pub fn encode_wav_pcm16_stereo(left: &[f32], right: &[f32], sample_rate: u32) -> Vec<u8> {
    let frames = left.len().min(right.len());
    let data_bytes = (frames * 4) as u32;
    let riff_size = 36u32.saturating_add(data_bytes);
    let mut out = Vec::with_capacity(44 + frames * 4);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&riff_size.to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes()); // PCM chunk size
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM format
    out.extend_from_slice(&2u16.to_le_bytes()); // stereo
    out.extend_from_slice(&sample_rate.max(8_000).to_le_bytes());
    out.extend_from_slice(&(sample_rate.max(8_000) * 4).to_le_bytes()); // byte rate
    out.extend_from_slice(&4u16.to_le_bytes()); // block align
    out.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes.to_le_bytes());
    for i in 0..frames {
        let l = (left[i].clamp(-1.0, 1.0) * 32767.0).round() as i16;
        let r = (right[i].clamp(-1.0, 1.0) * 32767.0).round() as i16;
        out.extend_from_slice(&l.to_le_bytes());
        out.extend_from_slice(&r.to_le_bytes());
    }
    out
}

/// Encode stereo split `f32` buffers as deterministic 32-bit IEEE float WAV bytes.
pub fn encode_wav_f32_stereo(left: &[f32], right: &[f32], sample_rate: u32) -> Vec<u8> {
    let frames = left.len().min(right.len());
    let data_bytes = (frames * 8) as u32;
    let riff_size = 36u32.saturating_add(data_bytes);
    let mut out = Vec::with_capacity(44 + frames * 8);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&riff_size.to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&3u16.to_le_bytes()); // IEEE float format
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&sample_rate.max(8_000).to_le_bytes());
    out.extend_from_slice(&(sample_rate.max(8_000) * 8).to_le_bytes());
    out.extend_from_slice(&8u16.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes.to_le_bytes());
    for i in 0..frames {
        out.extend_from_slice(&left[i].to_le_bytes());
        out.extend_from_slice(&right[i].to_le_bytes());
    }
    out
}

/// Deterministic offline renderer executing a [`PerfSessionScript`] block-by-block.
pub struct OfflineRenderDriver;

impl OfflineRenderDriver {
    /// Render `total_frames` deterministically using `script.block_frames` block size.
    pub fn render(
        script: &PerfSessionScript,
        source: &mut dyn PerfAudioSource,
        total_frames: u64,
    ) -> OfflineRenderResult {
        let sr = script.sample_rate as f32;
        let num_decks = (script.active_decks as usize).clamp(1, 8);
        let block = script.block_frames.max(1);

        let mut decks: Vec<DeckDsp> = (0..num_decks).map(|_| DeckDsp::new(sr)).collect();
        let mut playing = [false; 8];
        let mut track_pos = [0u64; 8];
        let mut stem_mutes = [[false; 4]; 8];
        let mut master_gain = 1.0f32;
        let mut master_bus = MasterBus::new();
        let master_bpm = script
            .tracks
            .first()
            .map(|t| t.bpm)
            .unwrap_or(124.0)
            .clamp(20.0, 300.0);
        let mut drum_fill = DrumFillEngine::new(sr, master_bpm);
        let mut beat_pos = 0.0f64;

        let mut sorted_events = script.events.clone();
        sorted_events.sort_by_key(|e| (e.frame, e.beat_tick.0, e.seq));

        let mut out_l = vec![0.0f32; total_frames as usize];
        let mut out_r = vec![0.0f32; total_frames as usize];

        let mut scratch_l = vec![0.0f32; block];
        let mut scratch_r = vec![0.0f32; block];
        let mut mix_l = vec![0.0f32; block];
        let mut mix_r = vec![0.0f32; block];

        let mut ev_cursor = 0usize;
        let mut events_applied = 0usize;
        let mut cursor = 0u64;
        let mut peak = 0.0f32;

        while cursor < total_frames {
            let frames = (total_frames - cursor).min(block as u64) as usize;
            let block_end = cursor + frames as u64;

            while ev_cursor < sorted_events.len() && sorted_events[ev_cursor].frame < block_end {
                let ev = &sorted_events[ev_cursor];
                let d = ev.deck as usize;
                match &ev.kind {
                    PerfEventKind::TrackLoad { bpm, .. } => {
                        if d < num_decks {
                            track_pos[d] = 0;
                        }
                        if bpm.is_finite() && (20.0..=300.0).contains(bpm) {
                            drum_fill.grid.bpm = *bpm;
                        }
                    }
                    PerfEventKind::PlayState { playing: p } => {
                        if d < num_decks {
                            playing[d] = *p;
                        }
                    }
                    PerfEventKind::Cue { active, cue_frame } => {
                        if d < num_decks {
                            decks[d].cue = *active;
                            if *active {
                                track_pos[d] = *cue_frame;
                            }
                        }
                    }
                    PerfEventKind::Fader { value } => {
                        if d < num_decks {
                            decks[d].fader = value.clamp(0.0, 1.0);
                        }
                    }
                    PerfEventKind::Eq { low, mid, high } => {
                        if d < num_decks {
                            decks[d].eq_low = *low;
                            decks[d].eq_mid = *mid;
                            decks[d].eq_high = *high;
                        }
                    }
                    PerfEventKind::Filter { value } => {
                        if d < num_decks {
                            decks[d].filter = value.clamp(0.0, 1.0);
                        }
                    }
                    PerfEventKind::Gain { value } => {
                        if d < num_decks {
                            decks[d].gain = *value;
                        }
                    }
                    PerfEventKind::StemMute { stem_idx, muted } => {
                        if d < num_decks && (*stem_idx as usize) < 4 {
                            stem_mutes[d][*stem_idx as usize] = *muted;
                        }
                    }
                    PerfEventKind::MasterGain { value } => {
                        master_gain = value.clamp(0.0, 2.0);
                    }
                    PerfEventKind::Param { .. } => {}
                    PerfEventKind::DeckKindChange { kind } => {
                        if d < num_decks {
                            decks[d].kind = *kind;
                        }
                    }
                    PerfEventKind::DrumFill {
                        density,
                        toggle_buildup,
                        cancel_buildup,
                        trigger_crash,
                    } => {
                        if let Some(dens) = density {
                            drum_fill.fill_density = dens.clamp(0.0, 1.0);
                        }
                        if *cancel_buildup {
                            drum_fill.cancel_buildup();
                        } else if *toggle_buildup {
                            drum_fill.toggle_buildup(beat_pos);
                        }
                        if *trigger_crash {
                            drum_fill.crash.trigger(drum_fill.crash_preset);
                            drum_fill.crashes_triggered += 1;
                        }
                    }
                    PerfEventKind::SynthNote { note, velocity, on } => {
                        if d < num_decks {
                            decks[d].kind = DeckKind::Synth;
                            if *on {
                                decks[d].synth.note_on(*note, *velocity);
                            } else {
                                decks[d].synth.note_off();
                            }
                        }
                    }
                    PerfEventKind::SynthPatch {
                        waveform,
                        cutoff,
                        fm_amount,
                    } => {
                        if d < num_decks {
                            decks[d].synth.waveform = *waveform;
                            decks[d].synth.cutoff = *cutoff;
                            decks[d].synth.fm_amount = *fm_amount;
                        }
                    }
                }
                events_applied += 1;
                ev_cursor += 1;
            }

            mix_l[..frames].fill(0.0);
            mix_r[..frames].fill(0.0);

            for d in 0..num_decks {
                if !playing[d] && !(decks[d].kind == DeckKind::Synth && decks[d].synth.is_active()) {
                    continue;
                }
                if decks[d].kind == DeckKind::Synth {
                    decks[d].synth.render_block(&mut scratch_l[..frames], &mut scratch_r[..frames]);
                } else {
                    source.render_deck_block(
                        d as u8,
                        cursor,
                        track_pos[d],
                        &mut scratch_l[..frames],
                        &mut scratch_r[..frames],
                    );
                    track_pos[d] = track_pos[d].saturating_add(frames as u64);

                    // Deterministic stem-mute scaling when stems are muted.
                    let unmuted_stems = stem_mutes[d].iter().filter(|&&m| !m).count();
                    let stem_scale = unmuted_stems as f32 / 4.0;
                    if stem_scale < 1.0 {
                        for i in 0..frames {
                            scratch_l[i] *= stem_scale;
                            scratch_r[i] *= stem_scale;
                        }
                    }
                }

                decks[d].process_block(&mut scratch_l[..frames], &mut scratch_r[..frames]);
                for i in 0..frames {
                    mix_l[i] += scratch_l[i] * master_gain;
                    mix_r[i] += scratch_r[i] * master_gain;
                }
            }

            beat_pos = drum_fill.process_block(
                &mut mix_l[..frames],
                &mut mix_r[..frames],
                None,
                beat_pos,
            );
            master_bus.process_block(&mut mix_l[..frames], &mut mix_r[..frames]);

            let dst_start = cursor as usize;
            for i in 0..frames {
                out_l[dst_start + i] = mix_l[i];
                out_r[dst_start + i] = mix_r[i];
                peak = peak.max(mix_l[i].abs()).max(mix_r[i].abs());
            }

            cursor = block_end;
        }

        OfflineRenderResult {
            left: out_l,
            right: out_r,
            peak,
            frames_rendered: total_frames,
            events_applied,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deterministic_json_roundtrip_and_dont_record_filtering() {
        let mut script = PerfSessionScript::new("set-001", "build-abc", 48_000, 512);
        script.tracks.push(PerfTrackRef {
            deck: 0,
            track_sha256: "deadbeef".into(),
            sample_rate: 48_000,
            bpm: 124.0,
            stem_cache_id: Some("cache-1".into()),
        });

        assert!(script.record_event(PerfEvent::new(
            1,
            0,
            BeatTick(0),
            0,
            PerfEventKind::PlayState { playing: true },
        )));
        assert!(script.record_event(PerfEvent::new(
            2,
            512,
            BeatTick(480),
            0,
            PerfEventKind::Fader { value: 0.75 },
        )));
        let mut preview_ev = PerfEvent::new(
            3,
            1024,
            BeatTick(960),
            0,
            PerfEventKind::Cue {
                active: true,
                cue_frame: 0,
            },
        );
        preview_ev.dont_record = true;
        assert!(!script.record_event(preview_ev));
        assert_eq!(script.events.len(), 2);

        let j1 = script.to_json();
        let parsed = PerfSessionScript::from_json(&j1).expect("parse script");
        let j2 = parsed.to_json();
        assert_eq!(j1, j2);
    }

    #[test]
    fn punch_in_range_override_and_offline_render_are_deterministic_and_revertible() {
        let mut script = PerfSessionScript::new("club-night", "v2", 48_000, 256);
        script.record_event(PerfEvent::new(
            1,
            0,
            BeatTick(0),
            0,
            PerfEventKind::PlayState { playing: true },
        ));
        script.record_event(PerfEvent::new(
            2,
            0,
            BeatTick(0),
            0,
            PerfEventKind::Fader { value: 0.8 },
        ));
        // Mistake: accidental fader drop to 0.0 at frame 512.
        script.record_event(PerfEvent::new(
            3,
            512,
            BeatTick(960),
            0,
            PerfEventKind::Fader { value: 0.0 },
        ));

        let mut src = MemoryTrackSource::default();
        src.insert_deck(0, vec![0.5f32; 2048], vec![0.5f32; 2048]);

        let flawed = OfflineRenderDriver::render(&script, &mut src, 1024);
        // After frame 512, deck 0 fader dropped to 0.0 -> silence.
        assert!(flawed.left[600].abs() < 1e-6);

        // Non-destructive punch-in fixes frames [400, 700] on deck 0 Fader only.
        let removed = script.punch_in_replace(
            400,
            700,
            Some(0),
            Some(PerfTargetKind::Fader),
            vec![PerfEvent::new(
                4,
                512,
                BeatTick(960),
                0,
                PerfEventKind::Fader { value: 1.0 },
            )],
        );
        assert_eq!(removed, 1);

        let fixed_a = OfflineRenderDriver::render(&script, &mut src, 1024);
        assert!(fixed_a.left[600] > 0.3);

        // JSON round-trip renders bit-identically.
        let reparsed = PerfSessionScript::from_json(&script.to_json()).unwrap();
        let fixed_b = OfflineRenderDriver::render(&reparsed, &mut src, 1024);
        assert_eq!(fixed_a.left.len(), fixed_b.left.len());
        for (a, b) in fixed_a.left.iter().zip(&fixed_b.left) {
            assert_eq!(a.to_bits(), b.to_bits());
        }

        // Revert restores original mistake cleanly without mutating audio.
        assert!(script.revert_last_edit());
        let reverted = OfflineRenderDriver::render(&script, &mut src, 1024);
        assert!(reverted.left[600].abs() < 1e-6);
    }

    #[test]
    fn hybrid_eight_deck_synth_drum_fill_and_wav_mixdown_are_bit_exact() {
        let mut rec = PerfCaptureRecorder::new(48_000, 256, 8);
        rec.start(Some("hybrid-8deck"), 8);
        rec.record_at(0, BeatTick(0), 6, PerfEventKind::DeckKindChange { kind: DeckKind::Synth });
        rec.record_at(
            0,
            BeatTick(0),
            6,
            PerfEventKind::SynthPatch {
                waveform: SynthWaveform::Square,
                cutoff: 0.85,
                fm_amount: 0.2,
            },
        );
        rec.record_at(
            0,
            BeatTick(0),
            6,
            PerfEventKind::SynthNote {
                note: 60,
                velocity: 0.9,
                on: true,
            },
        );
        rec.record_at(
            0,
            BeatTick(0),
            255,
            PerfEventKind::DrumFill {
                density: Some(0.0),
                toggle_buildup: false,
                cancel_buildup: false,
                trigger_crash: true,
            },
        );
        rec.stop();

        let mut src = MemoryTrackSource::default();
        let res_a = OfflineRenderDriver::render(&rec.script, &mut src, 2048);
        assert!(res_a.peak > 0.05, "synth + crash should produce audio");

        let parsed = PerfSessionScript::from_json(&rec.script.to_json()).unwrap();
        let res_b = OfflineRenderDriver::render(&parsed, &mut src, 2048);
        for (a, b) in res_a.left.iter().zip(&res_b.left) {
            assert_eq!(a.to_bits(), b.to_bits());
        }

        let wav16 = res_a.to_wav_pcm16(48_000);
        assert!(wav16.starts_with(b"RIFF"));
        assert_eq!(&wav16[8..12], b"WAVE");
        assert_eq!(wav16.len(), 44 + 2048 * 4);

        let wav32 = res_a.to_wav_f32(48_000);
        assert_eq!(wav32.len(), 44 + 2048 * 8);
    }
}
