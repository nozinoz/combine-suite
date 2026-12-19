//! 16-step BPM sequencer, project presets, and offline PCM16 `.wav` stem bounce.

use crate::dsp::{PolySynth, SynthPatch};
use crate::sync::SampleClockLock;
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

pub const NUM_STEPS: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SeqStep {
    pub active: bool,
    pub note: u8,
    pub velocity: f32,
    pub accent: bool,
}

impl Default for SeqStep {
    fn default() -> Self {
        Self {
            active: false,
            note: 48,
            velocity: 0.85,
            accent: false,
        }
    }
}

/// 16-step BPM sequencer with sample-accurate gate timing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sequencer {
    pub bpm: f32,
    pub gate: f32,
    pub running: bool,
    pub current_step: usize,
    pub steps: [SeqStep; NUM_STEPS],
    #[serde(skip)]
    sample_in_step: u64,
    #[serde(skip)]
    active_note: Option<u8>,
}

impl Default for Sequencer {
    fn default() -> Self {
        Self::demo_acid_bass()
    }
}

impl Sequencer {
    pub fn demo_acid_bass() -> Self {
        let pattern = [
            (true, 36, 0.95, true),
            (false, 36, 0.70, false),
            (true, 36, 0.82, false),
            (true, 48, 0.88, false),
            (true, 39, 0.92, true),
            (false, 39, 0.70, false),
            (true, 43, 0.84, false),
            (true, 46, 0.80, false),
            (true, 36, 0.95, true),
            (true, 48, 0.75, false),
            (false, 48, 0.70, false),
            (true, 43, 0.85, false),
            (true, 41, 0.90, true),
            (true, 39, 0.78, false),
            (true, 43, 0.86, false),
            (false, 46, 0.70, false),
        ];
        let mut steps = [SeqStep::default(); NUM_STEPS];
        for (i, &(active, note, velocity, accent)) in pattern.iter().enumerate() {
            steps[i] = SeqStep {
                active,
                note,
                velocity,
                accent,
            };
        }
        Self {
            bpm: 124.0,
            gate: 0.58,
            running: true,
            current_step: 0,
            steps,
            sample_in_step: 0,
            active_note: None,
        }
    }

    pub fn fm_arp() -> Self {
        let notes = [60, 63, 67, 70, 72, 67, 63, 70, 62, 65, 69, 72, 74, 69, 65, 72];
        let mut steps = [SeqStep::default(); NUM_STEPS];
        for (i, &note) in notes.iter().enumerate() {
            steps[i] = SeqStep {
                active: i % 4 != 3,
                note,
                velocity: if i % 4 == 0 { 0.95 } else { 0.74 },
                accent: i % 4 == 0,
            };
        }
        Self {
            bpm: 128.0,
            gate: 0.45,
            running: true,
            current_step: 0,
            steps,
            sample_in_step: 0,
            active_note: None,
        }
    }

    pub fn samples_per_step(&self, sample_rate: f64) -> u64 {
        let bpm = (self.bpm.clamp(40.0, 240.0)) as f64;
        ((sample_rate.max(1.0) * 60.0 / bpm) / 4.0).round().max(1.0) as u64
    }

    pub fn reset_playhead(&mut self, synth: &mut PolySynth) {
        if let Some(n) = self.active_note.take() {
            synth.note_off(n);
        }
        self.current_step = 0;
        self.sample_in_step = 0;
    }

    pub fn set_running(&mut self, running: bool, synth: &mut PolySynth) {
        if self.running && !running {
            if let Some(n) = self.active_note.take() {
                synth.note_off(n);
            }
            self.sample_in_step = 0;
        }
        self.running = running;
    }

    /// Locks BPM, transport, step, and sub-step sample phase to `SampleClockLock`.
    /// Returns the sample offset correction applied.
    pub fn sync_to_sample_lock(&mut self, lock: &SampleClockLock, synth: &mut PolySynth) -> i64 {
        self.bpm = (lock.bpm as f32).clamp(40.0, 240.0);
        let target_step = lock.step_idx % NUM_STEPS;
        let sps = self.samples_per_step(synth.sample_rate()).max(1);
        let target_sample = lock.sample_in_step.min(sps - 1);
        let current_abs = (self.current_step as i64) * (sps as i64) + (self.sample_in_step as i64);
        let target_abs = (target_step as i64) * (sps as i64) + (target_sample as i64);

        if self.current_step != target_step {
            if let Some(n) = self.active_note.take() {
                synth.note_off(n);
            }
        }
        self.current_step = target_step;
        self.sample_in_step = target_sample;
        self.set_running(lock.playing, synth);
        target_abs - current_abs
    }

    /// Advances the sequencer by one audio sample and triggers `note_on` / `note_off` on `synth`.
    pub fn tick_sample(&mut self, synth: &mut PolySynth) {
        if !self.running {
            return;
        }
        let sps = self.samples_per_step(synth.sample_rate());
        let gate_samples = ((sps as f32) * self.gate.clamp(0.08, 0.96)).round().max(1.0) as u64;

        if self.sample_in_step == 0 {
            if let Some(prev) = self.active_note.take() {
                synth.note_off(prev);
            }
            let st = self.steps[self.current_step % NUM_STEPS];
            if st.active {
                let vel = if st.accent {
                    (st.velocity * 1.15).clamp(0.0, 1.0)
                } else {
                    st.velocity.clamp(0.0, 1.0)
                };
                synth.note_on(st.note, vel);
                self.active_note = Some(st.note);
            }
        } else if self.sample_in_step == gate_samples {
            if let Some(n) = self.active_note.take() {
                synth.note_off(n);
            }
        }

        self.sample_in_step += 1;
        if self.sample_in_step >= sps {
            self.sample_in_step = 0;
            self.current_step = (self.current_step + 1) % NUM_STEPS;
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SynthProject {
    pub schema: String,
    pub patch: SynthPatch,
    pub sequencer: Sequencer,
}

impl Default for SynthProject {
    fn default() -> Self {
        Self {
            schema: "combine.synth.v1".into(),
            patch: SynthPatch::default(),
            sequencer: Sequencer::default(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct BounceResult {
    pub path: PathBuf,
    pub frames: usize,
    pub sample_rate: u32,
    pub peak_abs: f32,
}

/// Renders `bars` bars (16 steps per bar) of the sequence offline into interleaved stereo `f32` samples.
pub fn render_pattern_to_samples(
    patch: &SynthPatch,
    seq: &Sequencer,
    sample_rate: u32,
    bars: u32,
) -> Vec<f32> {
    let sr = sample_rate.max(8_000);
    let bars = bars.max(1);
    let mut offline_synth = PolySynth::new(sr as f64, patch.clone());
    let mut offline_seq = seq.clone();
    offline_seq.running = true;
    offline_seq.current_step = 0;
    offline_seq.sample_in_step = 0;
    offline_seq.active_note = None;

    let sps = offline_seq.samples_per_step(sr as f64) as usize;
    let total_frames = sps * NUM_STEPS * (bars as usize);
    let mut out = Vec::with_capacity(total_frames * 2);

    for _ in 0..total_frames {
        offline_seq.tick_sample(&mut offline_synth);
        let (l, r) = offline_synth.render_stereo_frame();
        out.push(l);
        out.push(r);
    }
    out
}

/// Writes interleaved stereo `f32` samples (`-1.0..=1.0`) to a standard 16-bit PCM RIFF/WAVE `.wav` file.
pub fn write_wav_pcm16_stereo(
    path: &Path,
    stereo: &[f32],
    sample_rate: u32,
) -> Result<BounceResult, String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Failed creating WAV parent directory: {e}"))?;
        }
    }
    let frames = stereo.len() / 2;
    let data_bytes = (frames * 2 * 2) as u32;
    let riff_size = 36u32.saturating_add(data_bytes);
    let byte_rate = sample_rate * 2 * 2;
    let block_align: u16 = 4;

    let file = File::create(path).map_err(|e| format!("Failed creating WAV {}: {e}", path.display()))?;
    let mut w = BufWriter::new(file);
    w.write_all(b"RIFF").map_err(|e| e.to_string())?;
    w.write_all(&riff_size.to_le_bytes()).map_err(|e| e.to_string())?;
    w.write_all(b"WAVE").map_err(|e| e.to_string())?;
    w.write_all(b"fmt ").map_err(|e| e.to_string())?;
    w.write_all(&16u32.to_le_bytes()).map_err(|e| e.to_string())?;
    w.write_all(&1u16.to_le_bytes()).map_err(|e| e.to_string())?; // PCM
    w.write_all(&2u16.to_le_bytes()).map_err(|e| e.to_string())?; // Stereo
    w.write_all(&sample_rate.to_le_bytes()).map_err(|e| e.to_string())?;
    w.write_all(&byte_rate.to_le_bytes()).map_err(|e| e.to_string())?;
    w.write_all(&block_align.to_le_bytes()).map_err(|e| e.to_string())?;
    w.write_all(&16u16.to_le_bytes()).map_err(|e| e.to_string())?;
    w.write_all(b"data").map_err(|e| e.to_string())?;
    w.write_all(&data_bytes.to_le_bytes()).map_err(|e| e.to_string())?;

    let mut peak_abs = 0.0f32;
    for &s in stereo.iter().take(frames * 2) {
        let clamped = s.clamp(-1.0, 1.0);
        peak_abs = peak_abs.max(clamped.abs());
        let pcm = (clamped * 32767.0).round() as i16;
        w.write_all(&pcm.to_le_bytes()).map_err(|e| e.to_string())?;
    }
    w.flush().map_err(|e| e.to_string())?;

    Ok(BounceResult {
        path: path.to_path_buf(),
        frames,
        sample_rate,
        peak_abs,
    })
}

pub fn bounce_stem_wav(
    path: &Path,
    patch: &SynthPatch,
    seq: &Sequencer,
    sample_rate: u32,
    bars: u32,
) -> Result<BounceResult, String> {
    let samples = render_pattern_to_samples(patch, seq, sample_rate, bars);
    write_wav_pcm16_stereo(path, &samples, sample_rate)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sequencer_advances_all_16_steps_and_triggers_gate_off() {
        let sr = 48_000.0;
        let mut synth = PolySynth::new(sr, SynthPatch::demo_bass());
        let mut seq = Sequencer::demo_acid_bass();
        seq.bpm = 120.0;
        let sps = seq.samples_per_step(sr);
        assert_eq!(sps, 6000);

        for _ in 0..sps {
            seq.tick_sample(&mut synth);
        }
        assert_eq!(seq.current_step, 1);
        assert!(seq.active_note.is_none());

        for _ in 0..(sps * 15) {
            seq.tick_sample(&mut synth);
        }
        assert_eq!(seq.current_step, 0);
    }

    #[test]
    fn offline_wav_stem_bounce_writes_valid_riff_wave_file() {
        let dir = std::env::temp_dir().join(format!("synth-wav-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let wav = dir.join("stem.wav");

        let patch = SynthPatch::demo_bass();
        let seq = Sequencer::demo_acid_bass();
        let res = bounce_stem_wav(&wav, &patch, &seq, 48_000, 1).unwrap();
        assert!(res.frames > 40_000);
        assert!(res.peak_abs > 0.05, "bounced stem must be non-silent");

        let bytes = std::fs::read(&wav).unwrap();
        assert_eq!(&bytes[0..4], b"RIFF");
        assert_eq!(&bytes[8..12], b"WAVE");
        assert_eq!(&bytes[12..16], b"fmt ");
        assert_eq!(&bytes[36..40], b"data");
        assert_eq!(bytes.len(), 44 + res.frames * 4);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn project_json_roundtrips_cleanly() {
        let proj = SynthProject::default();
        let json = serde_json::to_string_pretty(&proj).unwrap();
        let parsed: SynthProject = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.schema, "combine.synth.v1");
        assert_eq!(parsed.patch, proj.patch);
        assert_eq!(parsed.sequencer.steps, proj.sequencer.steps);
    }

    #[test]
    fn sequencer_locks_sample_accurately_to_master_clock() {
        let sr = 48_000.0;
        let mut synth = PolySynth::new(sr, SynthPatch::demo_bass());
        let mut seq = Sequencer::demo_acid_bass();
        seq.bpm = 120.0;
        let lock = SampleClockLock {
            bpm: 128.0,
            playing: true,
            bar_phase: 1.5,
            step_idx: 6,
            sample_in_step: 120,
            samples_per_step: 5625,
            beat_tick: 1440,
            audio_frame_anchor: 33_750,
            phase_error_ms: 0.0,
        };
        let _delta = seq.sync_to_sample_lock(&lock, &mut synth);
        assert_eq!(seq.bpm, 128.0);
        assert!(seq.running);
        assert_eq!(seq.current_step, 6);
        assert_eq!(seq.sample_in_step, 120);
    }
}
