//! Real audio sample decoding (`.wav`, `.ogg`, `.flac`, `.mp3`) via `symphonia` 0.6.1
//! and in-memory stereo `Arc<[f32]>` cache (`SampleBank`) for lock-free RT playback.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;

/// Maximum duration decoded into RAM per sample/loop (180 seconds).
const MAX_SAMPLE_SECONDS: u64 = 180;

/// Supported audio extensions for Forage Sampler & Library indexing.
pub const AUDIO_EXTENSIONS: &[&str] = &["wav", "ogg", "flac", "mp3"];

/// Returns `true` if `path` has a supported audio extension (`.wav`, `.ogg`, `.flac`, `.mp3`).
pub fn is_supported_audio_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|ext| {
            let lo = ext.to_ascii_lowercase();
            AUDIO_EXTENSIONS.iter().any(|allowed| *allowed == lo)
        })
        .unwrap_or(false)
}

/// Decoded stereo `f32` audio buffer ready for real-time resampling.
#[derive(Clone, Debug, PartialEq)]
pub struct SampleBuffer {
    pub sample_rate: u32,
    pub frames: usize,
    /// Interleaved stereo `f32` samples (`frames * 2` elements).
    pub data: Arc<[f32]>,
    pub path: PathBuf,
}

impl SampleBuffer {
    /// Duration of the decoded sample in seconds.
    pub fn duration_secs(&self) -> f64 {
        if self.sample_rate == 0 {
            0.0
        } else {
            self.frames as f64 / self.sample_rate as f64
        }
    }

    /// Creates a `SampleBuffer` directly from interleaved stereo `f32` samples (useful in tests).
    pub fn from_stereo(sample_rate: u32, stereo: Vec<f32>, path: impl Into<PathBuf>) -> Self {
        let frames = stereo.len() / 2;
        let trimmed = if stereo.len() == frames * 2 {
            stereo
        } else {
            stereo[..frames * 2].to_vec()
        };
        Self {
            sample_rate: sample_rate.max(8_000),
            frames,
            data: Arc::from(trimmed),
            path: path.into(),
        }
    }

    /// Decodes a `.wav`, `.ogg`, `.flac`, or `.mp3` file (read-only) into interleaved stereo `f32`.
    pub fn decode_file(path: &Path) -> Result<Self, String> {
        let file = std::fs::File::open(path)
            .map_err(|e| format!("Failed opening sample {}: {e}", path.display()))?;
        let mss = MediaSourceStream::new(Box::new(file), Default::default());
        let mut hint = Hint::new();
        if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
            hint.with_extension(ext);
        }

        let mut format = symphonia::default::get_probe()
            .probe(
                &hint,
                mss,
                FormatOptions::default(),
                MetadataOptions::default(),
            )
            .map_err(|e| format!("Probe failed for {}: {e}", path.display()))?;

        let track = format
            .default_track(TrackType::Audio)
            .ok_or_else(|| format!("No audio track in {}", path.display()))?;
        let track_id = track.id;
        let params = track
            .codec_params
            .as_ref()
            .and_then(|c| c.audio())
            .ok_or_else(|| format!("Unsupported audio codec in {}", path.display()))?
            .clone();

        let mut sr = params.sample_rate.unwrap_or(44_100);
        let mut decoder = symphonia::default::get_codecs()
            .make_audio_decoder(&params, &AudioDecoderOptions::default())
            .map_err(|e| format!("Decoder init failed for {}: {e}", path.display()))?;

        let mut stereo: Vec<f32> = Vec::new();
        let mut tmp: Vec<f32> = Vec::new();

        while let Ok(Some(packet)) = format.next_packet() {
            if packet.track_id != track_id {
                continue;
            }
            match decoder.decode(&packet) {
                Ok(buf) => {
                    let ch = buf.spec().channels().count().max(1);
                    sr = buf.spec().rate().max(8_000);
                    tmp.resize(buf.samples_interleaved(), 0.0);
                    buf.copy_to_slice_interleaved(&mut tmp);
                    for frame in tmp.chunks_exact(ch) {
                        stereo.push(frame[0]);
                        stereo.push(if ch > 1 { frame[1] } else { frame[0] });
                    }
                }
                Err(symphonia::core::errors::Error::DecodeError(_)) => continue,
                Err(_) => break,
            }
            if (stereo.len() / 2) as u64 > sr as u64 * MAX_SAMPLE_SECONDS {
                break;
            }
        }

        if stereo.is_empty() {
            return Err(format!("Decoded zero audio frames from {}", path.display()));
        }
        let frames = stereo.len() / 2;
        Ok(Self {
            sample_rate: sr,
            frames,
            data: Arc::from(stereo),
            path: path.to_path_buf(),
        })
    }
}

/// In-memory sample cache mapping file paths to decoded `Arc<SampleBuffer>`.
#[derive(Default, Debug)]
pub struct SampleBank {
    cache: HashMap<PathBuf, Arc<SampleBuffer>>,
    failed: HashMap<PathBuf, String>,
}

impl SampleBank {
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns a cached sample if already decoded.
    pub fn get(&self, path: &Path) -> Option<Arc<SampleBuffer>> {
        self.cache.get(path).cloned()
    }

    /// Inserts a pre-built `SampleBuffer` (useful for tests or synthesized buffers).
    pub fn insert(&mut self, buf: SampleBuffer) -> Arc<SampleBuffer> {
        let path = buf.path.clone();
        let arc = Arc::new(buf);
        self.failed.remove(&path);
        self.cache.insert(path, Arc::clone(&arc));
        arc
    }

    /// Returns cached buffer or decodes `path` via `symphonia` on first access.
    pub fn load_or_get(&mut self, path: &Path) -> Result<Arc<SampleBuffer>, String> {
        if let Some(buf) = self.cache.get(path) {
            return Ok(Arc::clone(buf));
        }
        if let Some(err) = self.failed.get(path) {
            return Err(err.clone());
        }
        match SampleBuffer::decode_file(path) {
            Ok(buf) => {
                let arc = Arc::new(buf);
                self.cache.insert(path.to_path_buf(), Arc::clone(&arc));
                Ok(arc)
            }
            Err(e) => {
                self.failed.insert(path.to_path_buf(), e.clone());
                Err(e)
            }
        }
    }

    pub fn cached_count(&self) -> usize {
        self.cache.len()
    }

    pub fn clear_failures(&mut self) {
        self.failed.clear();
    }
}

// ---------------------------------------------------------------------------
// Non-Destructive / Undoable Sample Editing Ops
// ---------------------------------------------------------------------------

/// Returns a trimmed copy of `buf` covering `[start_frame, end_frame)`.
pub fn trim_buffer(buf: &SampleBuffer, start_frame: usize, end_frame: usize) -> SampleBuffer {
    let start = start_frame.min(buf.frames);
    let end = end_frame.clamp(start, buf.frames);
    let slice = buf.data[start * 2..end * 2].to_vec();
    SampleBuffer {
        sample_rate: buf.sample_rate,
        frames: end - start,
        data: Arc::from(slice),
        path: buf.path.clone(),
    }
}

/// Returns a peak-normalized copy of `buf` scaled so `max(|L|, |R|) == target_peak.clamp(0.0, 1.0)`.
pub fn normalize_buffer(buf: &SampleBuffer, target_peak: f32) -> SampleBuffer {
    let target = target_peak.clamp(0.0, 1.0);
    let peak = buf
        .data
        .iter()
        .copied()
        .filter(|s| s.is_finite())
        .fold(0.0f32, |acc, s| acc.max(s.abs()));
    if peak < 1e-9 || target <= 0.0 {
        return buf.clone();
    }
    let scale = target / peak;
    let scaled: Vec<f32> = buf
        .data
        .iter()
        .map(|&s| if s.is_finite() { s * scale } else { 0.0 })
        .collect();
    SampleBuffer {
        sample_rate: buf.sample_rate,
        frames: buf.frames,
        data: Arc::from(scaled),
        path: buf.path.clone(),
    }
}

/// Returns a time-reversed copy of `buf` preserving stereo frame pairs `(L, R)`.
pub fn reverse_buffer(buf: &SampleBuffer) -> SampleBuffer {
    let mut rev = Vec::with_capacity(buf.frames * 2);
    for frame_idx in (0..buf.frames).rev() {
        rev.push(buf.data[frame_idx * 2]);
        rev.push(buf.data[frame_idx * 2 + 1]);
    }
    SampleBuffer {
        sample_rate: buf.sample_rate,
        frames: buf.frames,
        data: Arc::from(rev),
        path: buf.path.clone(),
    }
}

/// Applies a smooth fade-in over the first `fade_frames` frames.
pub fn fade_in_buffer(buf: &SampleBuffer, fade_frames: usize) -> SampleBuffer {
    let n = fade_frames.min(buf.frames);
    let mut out = buf.data.to_vec();
    if n > 0 {
        let denom = n as f32;
        for i in 0..n {
            let g = i as f32 / denom;
            out[i * 2] *= g;
            out[i * 2 + 1] *= g;
        }
    }
    SampleBuffer {
        sample_rate: buf.sample_rate,
        frames: buf.frames,
        data: Arc::from(out),
        path: buf.path.clone(),
    }
}

/// Applies a smooth fade-out over the final `fade_frames` frames.
pub fn fade_out_buffer(buf: &SampleBuffer, fade_frames: usize) -> SampleBuffer {
    let n = fade_frames.min(buf.frames);
    let mut out = buf.data.to_vec();
    if n > 0 {
        let start = buf.frames - n;
        let denom = n as f32;
        for i in 0..n {
            let g = 1.0 - (i + 1) as f32 / denom;
            let idx = (start + i) * 2;
            out[idx] *= g;
            out[idx + 1] *= g;
        }
    }
    SampleBuffer {
        sample_rate: buf.sample_rate,
        frames: buf.frames,
        data: Arc::from(out),
        path: buf.path.clone(),
    }
}

/// Zeroes samples in `[start_frame, end_frame)` non-destructively.
pub fn silence_range(buf: &SampleBuffer, start_frame: usize, end_frame: usize) -> SampleBuffer {
    let start = start_frame.min(buf.frames);
    let end = end_frame.clamp(start, buf.frames);
    let mut out = buf.data.to_vec();
    out[start * 2..end * 2].fill(0.0);
    SampleBuffer {
        sample_rate: buf.sample_rate,
        frames: buf.frames,
        data: Arc::from(out),
        path: buf.path.clone(),
    }
}

/// Non-destructive undo/redo stack over `Arc<SampleBuffer>` edits.
#[derive(Clone, Debug)]
pub struct SampleEditStack {
    undo_stack: Vec<Arc<SampleBuffer>>,
    redo_stack: Vec<Arc<SampleBuffer>>,
    current: Arc<SampleBuffer>,
}

impl SampleEditStack {
    pub fn new(initial: Arc<SampleBuffer>) -> Self {
        Self {
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            current: initial,
        }
    }

    pub fn current(&self) -> &Arc<SampleBuffer> {
        &self.current
    }

    pub fn apply(&mut self, next: SampleBuffer) {
        self.undo_stack.push(Arc::clone(&self.current));
        self.current = Arc::new(next);
        self.redo_stack.clear();
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn undo(&mut self) -> bool {
        if let Some(prev) = self.undo_stack.pop() {
            self.redo_stack.push(Arc::clone(&self.current));
            self.current = prev;
            true
        } else {
            false
        }
    }

    pub fn redo(&mut self) -> bool {
        if let Some(next) = self.redo_stack.pop() {
            self.undo_stack.push(Arc::clone(&self.current));
            self.current = next;
            true
        } else {
            false
        }
    }
}

// ---------------------------------------------------------------------------
// Transient & Grid Slicing
// ---------------------------------------------------------------------------

/// Computes `count` evenly spaced grid slice frame indices starting at `0`.
pub fn compute_grid_slices(buf: &SampleBuffer, count: usize) -> Vec<usize> {
    if buf.frames == 0 || count == 0 {
        return Vec::new();
    }
    let n = count.min(buf.frames);
    (0..n).map(|i| (i * buf.frames) / n).collect()
}

/// Detects percussive transient slice frame indices using short-time onset energy flux.
/// `sensitivity` in `0.0..=1.0` controls the adaptive peak-picking threshold (higher = more slices).
pub fn detect_transient_slices(buf: &SampleBuffer, sensitivity: f32) -> Vec<usize> {
    if buf.frames == 0 {
        return Vec::new();
    }
    let sens = sensitivity.clamp(0.0, 1.0) as f64;
    let sr = buf.sample_rate.max(8_000) as usize;
    let hop = (sr / 400).clamp(32, 256); // ~2.5 ms hop
    let win = hop * 2;
    let min_gap_frames = (sr as f64 * 0.035) as usize; // 35 ms minimum slice spacing

    let num_hops = buf.frames / hop;
    if num_hops <= 2 {
        return vec![0];
    }

    let mut energies = Vec::with_capacity(num_hops);
    let mut global_peak_energy = 0.0f64;
    for h in 0..num_hops {
        let start = h * hop;
        let end = (start + win).min(buf.frames);
        let mut sum_sq = 0.0f64;
        for f in start..end {
            let l = buf.data[f * 2] as f64;
            let r = buf.data[f * 2 + 1] as f64;
            let mono = 0.5 * (l + r);
            if mono.is_finite() {
                sum_sq += mono * mono;
            }
        }
        let rms = (sum_sq / (end - start).max(1) as f64).sqrt();
        global_peak_energy = global_peak_energy.max(rms);
        energies.push(rms);
    }

    if global_peak_energy < 1e-6 {
        return vec![0];
    }

    // Positive half-wave rectified energy flux
    let mut flux = vec![0.0f64; num_hops];
    flux[0] = energies[0];
    for i in 1..num_hops {
        flux[i] = (energies[i] - energies[i - 1]).max(0.0);
    }

    // Threshold multiplier scales inversely with sensitivity
    let local_mult = 3.2 - sens * 2.2; // 3.2 (strict) -> 1.0 (sensitive)
    let noise_floor = global_peak_energy * (0.14 - sens * 0.11); // 14% -> 3% of peak

    let mut slices = vec![0usize];
    let mut last_slice_frame = 0usize;

    for i in 1..num_hops.saturating_sub(1) {
        // Local peak in flux
        if flux[i] < flux[i - 1] || flux[i] < flux[i + 1] {
            continue;
        }
        let win_lo = i.saturating_sub(6);
        let win_hi = (i + 6).min(num_hops);
        let local_mean =
            flux[win_lo..win_hi].iter().sum::<f64>() / (win_hi - win_lo).max(1) as f64;

        let threshold = (local_mean * local_mult).max(noise_floor);
        if flux[i] > threshold {
            let candidate_frame = i * hop;
            if candidate_frame.saturating_sub(last_slice_frame) >= min_gap_frames {
                slices.push(candidate_frame);
                last_slice_frame = candidate_frame;
            }
        }
    }

    slices
}

// ---------------------------------------------------------------------------
// Sampler Zone Mapping
// ---------------------------------------------------------------------------

/// Sampler key/velocity zone entry matching Maschine Zone Editor semantics.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ZoneEntry {
    pub sample_path: PathBuf,
    pub root_note: u8,
    pub low_note: u8,
    pub high_note: u8,
    pub low_vel: u8,
    pub high_vel: u8,
    pub tune_semi: f32,
    pub gain_db: f32,
    pub pan: f32,
    pub loop_enabled: bool,
    pub loop_start: usize,
    pub loop_end: usize,
    pub reverse: bool,
}

impl Default for ZoneEntry {
    fn default() -> Self {
        Self {
            sample_path: PathBuf::new(),
            root_note: 60,
            low_note: 0,
            high_note: 127,
            low_vel: 1,
            high_vel: 127,
            tune_semi: 0.0,
            gain_db: 0.0,
            pan: 0.0,
            loop_enabled: false,
            loop_start: 0,
            loop_end: 0,
            reverse: false,
        }
    }
}

impl ZoneEntry {
    pub fn matches(&self, midi_note: u8, velocity: u8) -> bool {
        let (lo_n, hi_n) = (self.low_note.min(self.high_note), self.low_note.max(self.high_note));
        let (lo_v, hi_v) = (self.low_vel.min(self.high_vel), self.low_vel.max(self.high_vel));
        midi_note >= lo_n && midi_note <= hi_n && velocity >= lo_v && velocity <= hi_v
    }

    pub fn playback_rate(&self, midi_note: u8) -> f32 {
        let semis = (midi_note as f32 - self.root_note as f32) + self.tune_semi;
        2.0f32.powf(semis / 12.0)
    }

    pub fn linear_gain(&self) -> f32 {
        10.0f32.powf(self.gain_db / 20.0)
    }
}

/// Collection of sampler zones supporting multi-key / multi-velocity lookup.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ZoneMap {
    pub zones: Vec<ZoneEntry>,
}

impl ZoneMap {
    pub fn matching_zones(&self, midi_note: u8, velocity: u8) -> impl Iterator<Item = &ZoneEntry> {
        self.zones
            .iter()
            .filter(move |z| z.matches(midi_note, velocity))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sequencer::write_wav_pcm16_stereo;

    #[test]
    fn sample_bank_decodes_and_caches_wav_file() {
        let dir = std::env::temp_dir().join(format!("forage-sample-bank-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let wav_path = dir.join("test_kick.wav");

        let sr = 44_100u32;
        let frames = 2048usize;
        let mut stereo = Vec::with_capacity(frames * 2);
        for i in 0..frames {
            let v = ((i as f32 / sr as f32) * 220.0 * std::f32::consts::TAU).sin() * 0.6;
            stereo.push(v);
            stereo.push(v * 0.8);
        }
        write_wav_pcm16_stereo(&wav_path, &stereo, sr).unwrap();

        let mut bank = SampleBank::new();
        let buf = bank.load_or_get(&wav_path).unwrap();
        assert_eq!(buf.sample_rate, sr);
        assert_eq!(buf.frames, frames);
        assert_eq!(buf.data.len(), frames * 2);
        assert!(buf.data.iter().any(|s| s.abs() > 0.1));
        assert_eq!(bank.cached_count(), 1);

        let buf2 = bank.load_or_get(&wav_path).unwrap();
        assert!(Arc::ptr_eq(&buf, &buf2));

        assert!(is_supported_audio_path(&wav_path));
        assert!(is_supported_audio_path(Path::new("loop.ogg")));
        assert!(is_supported_audio_path(Path::new("snare.FLAC")));
        assert!(is_supported_audio_path(Path::new("vox.mp3")));
        assert!(!is_supported_audio_path(Path::new("notes.txt")));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sample_editing_ops_are_non_destructive_and_undoable() {
        let stereo = vec![0.1, -0.1, 0.25, -0.25, 0.5, -0.5, 0.2, -0.2];
        let orig = Arc::new(SampleBuffer::from_stereo(44_100, stereo, "edit.wav"));
        let mut stack = SampleEditStack::new(Arc::clone(&orig));

        let norm = normalize_buffer(stack.current(), 1.0);
        let peak = norm.data.iter().fold(0.0f32, |a, &s| a.max(s.abs()));
        assert!((peak - 1.0).abs() < 1e-5, "normalized peak={peak}");
        // Original buffer remains untouched
        assert!((orig.data[4] - 0.5).abs() < 1e-6);

        stack.apply(norm);
        let rev = reverse_buffer(stack.current());
        assert!((rev.data[0] - 0.4).abs() < 1e-5 && (rev.data[2] - 1.0).abs() < 1e-5);
        stack.apply(rev);

        let trimmed = trim_buffer(stack.current(), 1, 3);
        assert_eq!(trimmed.frames, 2);
        let faded_in = fade_in_buffer(&trimmed, 2);
        assert_eq!(faded_in.data[0], 0.0);
        let faded_out = fade_out_buffer(&trimmed, 2);
        assert_eq!(faded_out.data[2], 0.0);
        let silenced = silence_range(&trimmed, 0, 1);
        assert_eq!(silenced.data[0], 0.0);
        assert!(silenced.data[2].abs() > 0.1);

        assert!(stack.undo());
        assert!(stack.undo());
        assert!((stack.current().data[4] - 0.5).abs() < 1e-6);
        assert!(stack.redo());
    }

    #[test]
    fn transient_and_grid_slicing_detect_drum_onsets() {
        let sr = 44_100usize;
        let total_frames = sr; // 1.0 s
        let mut stereo = vec![0.0f32; total_frames * 2];
        let hit_positions = [0usize, 11_025, 22_050, 33_075];
        for &pos in &hit_positions {
            for i in 0..1800 {
                if pos + i < total_frames {
                    let env = (-(i as f32) / 350.0).exp();
                    let val = env * ((i as f32 * 0.23).sin());
                    stereo[(pos + i) * 2] = val;
                    stereo[(pos + i) * 2 + 1] = val;
                }
            }
        }
        let buf = SampleBuffer::from_stereo(sr as u32, stereo, "breaks.wav");

        let grid = compute_grid_slices(&buf, 4);
        assert_eq!(grid, vec![0, 11_025, 22_050, 33_075]);

        let slices = detect_transient_slices(&buf, 0.7);
        assert_eq!(
            slices.len(),
            4,
            "expected 4 drum hits, got slices: {slices:?}"
        );
        for (detected, expected) in slices.iter().zip(hit_positions.iter()) {
            assert!(
                (*detected as isize - *expected as isize).abs() < 512,
                "slice {detected} too far from {expected}"
            );
        }
    }

    #[test]
    fn zone_entry_matches_note_velocity_and_computes_pitch_rate() {
        let z = ZoneEntry {
            sample_path: PathBuf::from("bass_c2.wav"),
            root_note: 36,
            low_note: 24,
            high_note: 48,
            low_vel: 40,
            high_vel: 127,
            tune_semi: 0.0,
            gain_db: 0.0,
            pan: 0.0,
            loop_enabled: true,
            loop_start: 128,
            loop_end: 4096,
            reverse: false,
        };
        assert!(z.matches(36, 100));
        assert!(!z.matches(60, 100));
        assert!(!z.matches(36, 20));
        assert!((z.playback_rate(48) - 2.0).abs() < 1e-5);
        assert!((z.linear_gain() - 1.0).abs() < 1e-5);
    }
}
