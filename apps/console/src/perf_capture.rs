//! Performance Capture (`PerfCapture`) & Trellis session script exporter for Combine Console.

use crate::show_control::ShowControlEngine;
use crate::telemetry::TelemetrySnapshot;
use combine_api::trellis::BeatTick;
use combine_engine::show_automation::CueKind;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum PerfCaptureCommand {
    PlayToggle,
    Cue { active: bool },
    Fader { value: f32 },
    Filter { value: f32 },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PerfCaptureEvent {
    pub id: u64,
    pub tick: i64,
    pub deck: u8,
    pub command: PerfCaptureCommand,
    pub punch_in: bool,
    pub note: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PerfCaptureScript {
    pub schema: String,
    pub session_name: String,
    pub bpm: f64,
    pub bars: u32,
    pub events: Vec<PerfCaptureEvent>,
}

/// Builds a `combine.perfcapture.v1` session script from current telemetry deck states and show cues.
pub fn build_perfcapture_from_console(
    snap: &TelemetrySnapshot,
    show_ctrl: &ShowControlEngine,
) -> PerfCaptureScript {
    let bpm = if snap.master_bpm > 1.0 {
        snap.master_bpm as f64
    } else {
        126.0
    };
    let mut events = Vec::new();
    let mut next_id = 1u64;

    for (idx, deck) in snap.decks.iter().take(8).enumerate() {
        let d = idx as u8;
        if deck.playing {
            events.push(PerfCaptureEvent {
                id: next_id,
                tick: 0,
                deck: d,
                command: PerfCaptureCommand::PlayToggle,
                punch_in: false,
                note: if deck.title.trim().is_empty() {
                    format!("Deck {} active", deck.id)
                } else {
                    deck.title.clone()
                },
            });
            next_id += 1;
        }
        if deck.cue_active {
            events.push(PerfCaptureEvent {
                id: next_id,
                tick: BeatTick::TICKS_PER_BEAT,
                deck: d,
                command: PerfCaptureCommand::Cue { active: true },
                punch_in: false,
                note: format!("Deck {} cue active", deck.id),
            });
            next_id += 1;
        }
        events.push(PerfCaptureEvent {
            id: next_id,
            tick: BeatTick::TICKS_PER_BEAT * 2,
            deck: d,
            command: PerfCaptureCommand::Fader {
                value: deck.fader.clamp(0.0, 1.0),
            },
            punch_in: false,
            note: format!("Deck {} fader {:.0}%", deck.id, deck.fader * 100.0),
        });
        next_id += 1;
        events.push(PerfCaptureEvent {
            id: next_id,
            tick: BeatTick::TICKS_PER_BEAT * 4,
            deck: d,
            command: PerfCaptureCommand::Filter {
                value: deck.filter.clamp(0.0, 1.0),
            },
            punch_in: false,
            note: format!("Deck {} filter {:.2}", deck.id, deck.filter),
        });
        next_id += 1;
    }

    let fps = show_ctrl.project.rate.exact_fps().max(1.0);
    let beats_per_sec = bpm / 60.0;
    for cue in &show_ctrl.project.cues {
        let secs = cue.frame as f64 / fps;
        let tick = (secs * beats_per_sec * BeatTick::TICKS_PER_BEAT as f64).round() as i64;
        let cmd = match cue.kind {
            CueKind::Scene { .. } | CueKind::Action { .. } => PerfCaptureCommand::PlayToggle,
            CueKind::Mute { muted, .. } => PerfCaptureCommand::Fader {
                value: if muted { 0.0 } else { 1.0 },
            },
            CueKind::HpfEnable { enabled, .. } => PerfCaptureCommand::Filter {
                value: if enabled { 0.75 } else { 0.50 },
            },
        };
        events.push(PerfCaptureEvent {
            id: next_id,
            tick,
            deck: 0,
            command: cmd,
            punch_in: false,
            note: format!("Show Cue: {}", cue.name),
        });
        next_id += 1;
    }

    events.sort_by_key(|e| (e.tick, e.id));
    PerfCaptureScript {
        schema: "combine.perfcapture.v1".into(),
        session_name: format!("Console Capture ({})", snap.clock_source),
        bpm,
        bars: 8,
        events,
    }
}

pub fn export_perfcapture_json(
    path: &Path,
    snap: &TelemetrySnapshot,
    show_ctrl: &ShowControlEngine,
) -> Result<usize, String> {
    let script = build_perfcapture_from_console(snap, show_ctrl);
    let count = script.events.len();
    let json = serde_json::to_string_pretty(&script)
        .map_err(|e| format!("Failed serializing PerfCapture script: {e}"))?;
    std::fs::write(path, json).map_err(|e| format!("Failed writing PerfCapture {}: {e}", path.display()))?;
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::telemetry::demo_snapshot;

    #[test]
    fn builds_and_exports_perfcapture_json_for_8_decks() {
        let snap = demo_snapshot(1_765_000_000_000);
        let mut ctrl = ShowControlEngine::new();
        ctrl.populate_demo_show();

        let script = build_perfcapture_from_console(&snap, &ctrl);
        assert_eq!(script.schema, "combine.perfcapture.v1");
        assert!(script.events.len() >= 16);

        let dir = std::env::temp_dir().join(format!("console-perfcapture-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let out = dir.join("perfcapture.json");
        let n = export_perfcapture_json(&out, &snap, &ctrl).unwrap();
        assert_eq!(n, script.events.len());
        let raw = std::fs::read_to_string(&out).unwrap();
        let parsed: PerfCaptureScript = serde_json::from_str(&raw).unwrap();
        assert_eq!(parsed, script);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
