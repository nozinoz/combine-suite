//! Live `PerfCapture` ("record mix in code") + JSON script + deterministic offline WAV export bridge.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use combine_api::trellis::BeatTick;
use combine_engine::perf_capture::{
    MemoryTrackSource, OfflineRenderDriver, PerfEvent, PerfEventKind, PerfSessionScript,
};

#[derive(Debug, Clone, PartialEq)]
struct LastMixerSnapshot {
    playing: [bool; 8],
    faders: [f32; 8],
    master_vol: f32,
}

impl Default for LastMixerSnapshot {
    fn default() -> Self {
        Self {
            playing: [false; 8],
            faders: [1.0; 8],
            master_vol: 0.5,
        }
    }
}

/// Captures live DJ control changes to `PerfSessionScript`, exports JSON & offline WAV stems/mixes.
pub struct PerfCaptureSession {
    pub script: PerfSessionScript,
    pub recording: bool,
    frame_cursor: u64,
    next_seq: u64,
    last: LastMixerSnapshot,
    pub last_export_path: Option<PathBuf>,
}

impl PerfCaptureSession {
    pub fn new(sample_rate: u32, build_id: impl Into<String>) -> Self {
        Self {
            script: PerfSessionScript::new("decks-live", build_id, sample_rate, 512),
            recording: false,
            frame_cursor: 0,
            next_seq: 1,
            last: LastMixerSnapshot::default(),
            last_export_path: None,
        }
    }

    pub fn start_recording(&mut self, sample_rate: u32, active_decks: u8, playing: [bool; 8], faders: [f32; 8], master_vol: f32) {
        self.script = PerfSessionScript::new(
            format!("decks-{}", std::process::id()),
            env!("CARGO_PKG_VERSION"),
            sample_rate,
            512,
        );
        self.script.active_decks = active_decks.clamp(4, 8);
        self.frame_cursor = 0;
        self.next_seq = 1;
        self.last = LastMixerSnapshot {
            playing,
            faders,
            master_vol,
        };
        self.recording = true;
    }

    pub fn stop_recording(&mut self) {
        self.recording = false;
        self.script.sort_events();
    }

    /// Observe UI state at ~60 Hz while recording and stamp changed controls onto `BeatTick`.
    pub fn capture_frame_diff(
        &mut self,
        elapsed_secs: f64,
        beat: f64,
        playing: [bool; 8],
        faders: [f32; 8],
        master_vol: f32,
    ) {
        if !self.recording {
            return;
        }
        self.frame_cursor = (elapsed_secs.max(0.0) * self.script.sample_rate as f64).round() as u64;
        let tick = BeatTick((beat.max(0.0) * BeatTick::TICKS_PER_BEAT as f64).round() as i64);

        for d in 0..8 {
            if playing[d] != self.last.playing[d] {
                self.push_event(tick, d as u8, PerfEventKind::PlayState { playing: playing[d] });
                self.last.playing[d] = playing[d];
            }
            if (faders[d] - self.last.faders[d]).abs() > 0.004 {
                self.push_event(tick, d as u8, PerfEventKind::Fader { value: faders[d] });
                self.last.faders[d] = faders[d];
            }
        }
        if (master_vol - self.last.master_vol).abs() > 0.004 {
            self.push_event(tick, 255, PerfEventKind::MasterGain { value: master_vol * 2.0 });
            self.last.master_vol = master_vol;
        }
    }

    pub fn push_event(&mut self, tick: BeatTick, deck: u8, kind: PerfEventKind) {
        let ev = PerfEvent::new(self.next_seq, self.frame_cursor, tick, deck, kind);
        self.next_seq += 1;
        self.script.record_event(ev);
    }

    pub fn save_json(&self, path: &Path) -> Result<(), String> {
        if let Some(p) = path.parent() {
            let _ = std::fs::create_dir_all(p);
        }
        std::fs::write(path, self.script.to_json()).map_err(|e| format!("perf json save failed: {e}"))
    }

    /// Deterministically render the recorded `PerfSessionScript` offline and write a PCM16 stereo WAV.
    pub fn export_offline_wav(
        &mut self,
        path: &Path,
        total_frames: u64,
        deck_tracks: BTreeMap<u8, (Vec<f32>, Vec<f32>)>,
    ) -> Result<usize, String> {
        let mut src = MemoryTrackSource { decks: deck_tracks };
        let res = OfflineRenderDriver::render(&self.script, &mut src, total_frames);
        write_pcm16_stereo_wav(path, self.script.sample_rate, &res.left, &res.right)?;
        self.last_export_path = Some(path.to_path_buf());
        Ok(res.events_applied)
    }
}

/// Write a standard RIFF PCM 16-bit stereo WAV file atomically via `.tmp` rename.
pub fn write_pcm16_stereo_wav(path: &Path, sample_rate: u32, left: &[f32], right: &[f32]) -> Result<(), String> {
    let frames = left.len().min(right.len());
    let data_bytes = (frames * 4) as u32;
    let riff_size = 36u32.saturating_add(data_bytes);

    let mut buf = Vec::with_capacity(44 + frames * 4);
    buf.extend_from_slice(b"RIFF");
    buf.extend_from_slice(&riff_size.to_le_bytes());
    buf.extend_from_slice(b"WAVE");
    buf.extend_from_slice(b"fmt ");
    buf.extend_from_slice(&16u32.to_le_bytes());
    buf.extend_from_slice(&1u16.to_le_bytes()); // PCM
    buf.extend_from_slice(&2u16.to_le_bytes()); // stereo
    buf.extend_from_slice(&sample_rate.to_le_bytes());
    buf.extend_from_slice(&(sample_rate * 4).to_le_bytes());
    buf.extend_from_slice(&4u16.to_le_bytes());
    buf.extend_from_slice(&16u16.to_le_bytes());
    buf.extend_from_slice(b"data");
    buf.extend_from_slice(&data_bytes.to_le_bytes());
    for i in 0..frames {
        let l = (left[i].clamp(-1.0, 1.0) * 32767.0).round() as i16;
        let r = (right[i].clamp(-1.0, 1.0) * 32767.0).round() as i16;
        buf.extend_from_slice(&l.to_le_bytes());
        buf.extend_from_slice(&r.to_le_bytes());
    }

    if let Some(p) = path.parent() {
        let _ = std::fs::create_dir_all(p);
    }
    let tmp = path.with_extension("wav.tmp");
    std::fs::write(&tmp, &buf).map_err(|e| format!("wav write failed: {e}"))?;
    if path.exists() {
        let _ = std::fs::remove_file(path);
    }
    std::fs::rename(&tmp, path).map_err(|e| format!("wav rename failed: {e}"))?;
    Ok(())
}
