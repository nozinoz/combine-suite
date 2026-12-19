//! Embeddable preset bank & host synthesizer engine (`combine.synth.presets.v1`).
//!
//! Designed so external hosts and `DECKS` (`DeckKind::Synth`) can embed `SynthHostEngine`
//! or link portable JSON preset banks without depending on GUI code.

use crate::dsp::{PolySynth, SynthPatch};
use crate::groovebox::GrooveboxPattern;
use crate::sequencer::{Sequencer, NUM_STEPS};
use crate::sync::{AudioLinkPresetBank, EhDeckTarget, MasterClockReceiver, SampleClockLock, StemChopKind};
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const SYNTH_PRESET_BANK_SCHEMA: &str = "combine.synth.presets.v1";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SynthPresetEntry {
    pub id: String,
    pub category: String,
    pub patch: SynthPatch,
    #[serde(default)]
    pub sequencer: Option<Sequencer>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SynthPresetBank {
    pub schema: String,
    pub bank_name: String,
    pub presets: Vec<SynthPresetEntry>,
}

impl Default for SynthPresetBank {
    fn default() -> Self {
        Self::default_bank()
    }
}

impl SynthPresetBank {
    pub fn default_bank() -> Self {
        Self {
            schema: SYNTH_PRESET_BANK_SCHEMA.to_string(),
            bank_name: "Combine Factory Bank".to_string(),
            presets: vec![
                SynthPresetEntry {
                    id: "acid-fm-bass".into(),
                    category: "Bass".into(),
                    patch: SynthPatch::demo_bass(),
                    sequencer: Some(Sequencer::demo_acid_bass()),
                },
                SynthPresetEntry {
                    id: "crystal-bell".into(),
                    category: "Keys / FM".into(),
                    patch: SynthPatch::fm_bell(),
                    sequencer: Some(Sequencer::fm_arp()),
                },
                SynthPresetEntry {
                    id: "warm-poly-pad".into(),
                    category: "Pad".into(),
                    patch: SynthPatch::warm_pad(),
                    sequencer: None,
                },
                SynthPresetEntry {
                    id: "square-lead".into(),
                    category: "Lead".into(),
                    patch: SynthPatch::acid_lead(),
                    sequencer: None,
                },
            ],
        }
    }

    pub fn find(&self, id_or_name: &str) -> Option<&SynthPresetEntry> {
        let q = id_or_name.trim();
        self.presets
            .iter()
            .find(|p| p.id.eq_ignore_ascii_case(q) || p.patch.name.eq_ignore_ascii_case(q))
    }

    pub fn upsert(&mut self, entry: SynthPresetEntry) {
        if let Some(existing) = self
            .presets
            .iter_mut()
            .find(|p| p.id.eq_ignore_ascii_case(&entry.id))
        {
            *existing = entry;
        } else {
            self.presets.push(entry);
        }
    }

    pub fn to_json_pretty(&self) -> Result<String, String> {
        serde_json::to_string_pretty(self).map_err(|e| format!("Serialize preset bank failed: {e}"))
    }

    pub fn from_json(raw: &str) -> Result<Self, String> {
        let bank: Self =
            serde_json::from_str(raw).map_err(|e| format!("Parse preset bank failed: {e}"))?;
        if bank.schema != SYNTH_PRESET_BANK_SCHEMA {
            return Err(format!("Unsupported preset bank schema: {}", bank.schema));
        }
        Ok(bank)
    }

    pub fn save_json(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("Create preset bank parent failed: {e}"))?;
            }
        }
        let s = self.to_json_pretty()?;
        std::fs::write(path, s).map_err(|e| format!("Write preset bank failed: {e}"))
    }

    pub fn load_json(path: &Path) -> Result<Self, String> {
        let raw = std::fs::read_to_string(path)
            .map_err(|e| format!("Read preset bank failed: {e}"))?;
        Self::from_json(&raw)
    }
}

/// Host-embeddable polyphonic synth + sequencer + preset engine for external hosts / `DECKS`.
#[derive(Clone, Debug)]
pub struct SynthHostEngine {
    pub synth: PolySynth,
    pub sequencer: Sequencer,
    pub bank: SynthPresetBank,
    pub active_preset_id: String,
}

impl SynthHostEngine {
    pub fn new(sample_rate: f64) -> Self {
        let bank = SynthPresetBank::default_bank();
        let first = bank
            .presets
            .first()
            .cloned()
            .unwrap_or_else(|| SynthPresetEntry {
                id: "acid-fm-bass".into(),
                category: "Bass".into(),
                patch: SynthPatch::demo_bass(),
                sequencer: Some(Sequencer::demo_acid_bass()),
            });
        let synth = PolySynth::new(sample_rate, first.patch.clone());
        let mut seq = first.sequencer.unwrap_or_default();
        seq.running = false;
        Self {
            synth,
            sequencer: seq,
            bank,
            active_preset_id: first.id,
        }
    }

    pub fn set_sample_rate(&mut self, sample_rate: f64) {
        self.synth.set_sample_rate(sample_rate);
    }

    pub fn load_preset(&mut self, id_or_name: &str) -> Result<(), String> {
        let entry = self
            .bank
            .find(id_or_name)
            .cloned()
            .ok_or_else(|| format!("Synth preset not found: {id_or_name}"))?;
        self.synth.patch = entry.patch;
        if let Some(seq) = entry.sequencer {
            let was_running = self.sequencer.running;
            self.sequencer = seq;
            self.sequencer.running = was_running;
        }
        self.active_preset_id = entry.id;
        Ok(())
    }

    pub fn set_patch(&mut self, patch: SynthPatch) {
        self.synth.patch = patch;
    }

    pub fn set_bpm(&mut self, bpm: f32) {
        self.sequencer.bpm = bpm.clamp(40.0, 240.0);
    }

    pub fn set_sequencer_running(&mut self, running: bool) {
        self.sequencer.set_running(running, &mut self.synth);
    }

    /// Locks the host synth sequencer sample-accurately to a `MasterClockReceiver`.
    pub fn sync_to_master_clock(&mut self, receiver: &MasterClockReceiver) -> SampleClockLock {
        let lock = receiver.sample_lock(self.synth.sample_rate(), NUM_STEPS);
        self.sequencer.sync_to_sample_lock(&lock, &mut self.synth);
        lock
    }

    /// Builds an `AudioLink` / `combine-link` JSON preset bank bound to a `DECKS` E-H deck.
    pub fn export_audiolink_bank(
        &self,
        groove_pattern: &GrooveboxPattern,
        target_deck: EhDeckTarget,
        stem: StemChopKind,
    ) -> AudioLinkPresetBank {
        AudioLinkPresetBank::build(
            format!("{} (Deck {})", self.bank.bank_name, target_deck.letter()),
            target_deck,
            stem,
            self.synth.sample_rate().round() as u32,
            self.bank.clone(),
            groove_pattern.clone(),
        )
    }

    pub fn note_on(&mut self, note: u8, velocity: f32) {
        self.synth.note_on(note, velocity);
    }

    pub fn note_off(&mut self, note: u8) {
        self.synth.note_off(note);
    }

    pub fn all_notes_off(&mut self) {
        self.synth.all_notes_off();
    }

    /// Renders a stereo block (`left` / `right` slices) into the host buffer.
    pub fn render_block(&mut self, left: &mut [f32], right: &mut [f32]) {
        let n = left.len().min(right.len());
        for i in 0..n {
            self.sequencer.tick_sample(&mut self.synth);
            let (l, r) = self.synth.render_stereo_frame();
            left[i] = l;
            right[i] = r;
        }
    }

    /// Renders interleaved stereo samples (`[L0, R0, L1, R1, ...]`).
    pub fn render_interleaved(&mut self, out: &mut [f32]) {
        for frame in out.chunks_exact_mut(2) {
            self.sequencer.tick_sample(&mut self.synth);
            let (l, r) = self.synth.render_stereo_frame();
            frame[0] = l;
            frame[1] = r;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preset_bank_json_roundtrip_and_host_engine_render_non_silent_audio() {
        let mut bank = SynthPresetBank::default_bank();
        assert_eq!(bank.presets.len(), 4);
        let mut custom = SynthPatch::warm_pad();
        custom.name = "Custom Host Pad".into();
        bank.upsert(SynthPresetEntry {
            id: "custom-host-pad".into(),
            category: "Custom".into(),
            patch: custom,
            sequencer: None,
        });

        let json = bank.to_json_pretty().unwrap();
        let parsed = SynthPresetBank::from_json(&json).unwrap();
        assert_eq!(parsed, bank);

        let dir = std::env::temp_dir().join(format!("synth-bank-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("factory.presets.json");
        bank.save_json(&path).unwrap();
        let loaded = SynthPresetBank::load_json(&path).unwrap();
        assert_eq!(loaded, bank);
        let _ = std::fs::remove_dir_all(&dir);

        let mut host = SynthHostEngine::new(48_000.0);
        host.bank = loaded;
        host.load_preset("custom-host-pad").unwrap();
        assert_eq!(host.synth.patch.name, "Custom Host Pad");
        host.note_on(60, 0.9);
        let mut l = vec![0.0f32; 512];
        let mut r = vec![0.0f32; 512];
        host.render_block(&mut l, &mut r);
        let peak = l
            .iter()
            .chain(r.iter())
            .fold(0.0f32, |m, &s| m.max(s.abs()));
        assert!(peak > 0.01, "expected audible host synth output, got peak={peak}");
        assert!(l.iter().chain(r.iter()).all(|s| s.is_finite()));

        host.set_sequencer_running(true);
        host.set_bpm(130.0);
        let mut interleaved = vec![0.0f32; 1024];
        host.render_interleaved(&mut interleaved);
        assert!(interleaved.iter().all(|s| s.is_finite()));

        let mut rx = MasterClockReceiver::new(124.0);
        rx.ingest_combine_link_json(
            r#"{"bpm": 126.0, "beat": 4.75, "phase": 0.75, "quantum": 4.0, "playing": true}"#,
        )
        .unwrap();
        let lock = host.sync_to_master_clock(&rx);
        assert_eq!(lock.step_idx, 3);
        assert_eq!(host.sequencer.bpm, 126.0);
        assert_eq!(host.sequencer.current_step, 3);

        let al_bank = host.export_audiolink_bank(
            &GrooveboxPattern::warehouse_techno(),
            EhDeckTarget::E,
            StemChopKind::Vocals,
        );
        assert_eq!(al_bank.target_deck, EhDeckTarget::E);
        assert!(al_bank.cscript_macro.contains("eh_slot 0 on"));
    }
}
