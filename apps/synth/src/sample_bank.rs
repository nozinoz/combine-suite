//! Real audio sample decoding (`.wav`, `.ogg`, `.flac`, `.mp3`) via `symphonia` 0.6.1
//! and in-memory stereo `Arc<[f32]>` cache (`SampleBank`) for lock-free RT playback.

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
}
