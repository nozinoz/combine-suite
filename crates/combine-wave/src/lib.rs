//! combine-wave: what Harvesta and Crate share to show a song's waveform: decoding a file to interleaved stereo with Harvesta's own timeline rules
//! (`Timeline`, the MP3 tag frame), and the waveform overview itself (`overview`: per 256 frames the RMS of the low, mid and high band, the highest and
//! lowest sample and the RMS, exactly as Harvesta's `track::analyse_with` builds it), plus `peaks` to fit it to a number of screen columns.
//! The decode and tag-frame code is Harvesta's (app/src/track.rs), moved here unchanged except for the one-pass decode (`decode_file`, Harvesta's
//! `decode_file_seq`); the threaded decode of Harvesta stays there. Harvesta can switch to this crate and drop its copy: a row in Harvesta's own repo.
use std::fs::File;
use std::path::Path;

use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;

/// Frames per waveform column.
pub const WAVE_HOP: usize = 256;

/// One step of the DECKS waveform zoom buttons (`+` / `-`), matching `ui_deck::ZOOM_STEP`.
pub const ZOOM_STEP: f32 = 1.0 / 6.0;

/// Default DECKS scrolling zoom (`-0.75`).
pub const DEFAULT_ZOOM: f32 = -0.75;

/// Pixels per second of the scrolling waveform for a zoom value `-1.0..=+1.0` (DECKS parity).
pub fn zoom_px_per_sec(zoom: f32) -> f64 {
    52.7 * 2f64.powf(3.0 * (zoom.clamp(-1.0, 1.0) as f64 + 0.75))
}

/// Seconds shown across a waveform `width` pixels wide at `zoom`.
pub fn zoom_span_secs(zoom: f32, width: f32) -> f64 {
    width.max(1.0) as f64 / zoom_px_per_sec(zoom)
}

/// Shared Spectrum RGB colouriser (DECKS Spectrum mode: bass red, mids green, highs azure blue).
pub fn spectrum_rgb(lo: f32, mid: f32, hi: f32) -> [u8; 3] {
    const SPEC_LOW: [f32; 3] = [255.0, 34.0, 34.0];
    const SPEC_MID: [f32; 3] = [50.0, 230.0, 70.0];
    const SPEC_HIGH: [f32; 3] = [30.0, 110.0, 255.0];
    let (a, b, c) = (lo, mid, hi * 3.4);
    let m = a.max(b).max(c);
    if !(m > 1e-4) {
        return [26, 30, 44];
    }
    let (a, b, c) = (a / m, b / m, c / m);
    let w = a.max(b);
    let (a, b) = if w > 0.0 { (w * (a / w).powi(3), w * (b / w).powi(3)) } else { (0.0, 0.0) };
    let (a, b, c) = (a.powf(1.45), b.powf(1.45), c.powf(1.45));
    let mix = |i: usize| a * SPEC_LOW[i] + b * SPEC_MID[i] + c * SPEC_HIGH[i];
    let (r, g, bl) = (mix(0), mix(1), mix(2));
    let k = 245.0 / r.max(g).max(bl).max(1.0);
    [(r * k) as u8, (g * k) as u8, (bl * k) as u8]
}

/// Playhead position smoother (`wave::glide` in DECKS): interpolates between audio-callback
/// position updates at frame rate while snapping immediately on seeks, loops, or stops.
#[derive(Clone, Copy, Default, Debug)]
pub struct Glide {
    pub shown: f64,
    pub time: f64,
    pub raw: f64,
    pub raw_time: f64,
    pub valid: bool,
}

impl Glide {
    const GAIN: f64 = 0.12;
    const SNAP_UNITS: f64 = 0.08;
    const STALL_SECS: f64 = 0.1;

    /// Advance smoothed position (in arbitrary linear timeline units, e.g. seconds or ms)
    /// given `raw` position, playback `rate` (units/sec), UI timestamp `now` (secs), and optional loop `(in, out)`.
    pub fn step(&mut self, raw: f64, rate: f64, now: f64, lp: Option<(f64, f64)>) -> f64 {
        if !self.valid || raw != self.raw {
            self.raw_time = now;
        }
        let dt = now - self.time;
        let still = raw == self.raw && now - self.raw_time > Self::STALL_SECS;
        self.raw = raw;
        self.time = now;
        let snap = Self::SNAP_UNITS * rate.abs();
        if !self.valid || rate == 0.0 || still || !(dt > 0.0) || dt > 0.25 {
            self.valid = true;
            self.shown = raw;
            return raw;
        }
        let mut pred = self.shown + rate * dt;
        if let Some((a, b)) = lp {
            if b > a && raw < b && pred >= b {
                pred -= b - a;
            }
        }
        let err = raw - pred;
        self.shown = if err.abs() > snap { raw } else { pred + err * Self::GAIN };
        self.shown
    }
}

pub fn open(path: &Path) -> Result<Box<dyn symphonia::core::formats::FormatReader>, String> {
    let file = File::open(path).map_err(|e| e.to_string())?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    symphonia::default::get_probe()
        .probe(&hint, mss, FormatOptions::default(), MetadataOptions::default())
        .map_err(|e| e.to_string())
}

/// Where sample 0 of a decoded MP3 lies. Positions saved by Traktor (grid markers, cues, loops)
/// count from Traktor's own start of the file, which is not where a gapless decoder starts.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[allow(dead_code)] // Gapless and Raw are what the measurements compare Traktor with (grid_verify.rs)
pub enum Timeline {
    /// Cut the encoder delay and padding the file's tag reports (what the decoder does by default).
    Gapless,
    /// The decoder's output as it comes: the encoder and decoder delay (1105 samples for LAME) stay in.
    Raw,
    /// Traktor's: `Raw`, with the file's Xing/Info tag frame in front as one frame of silence, as a
    /// decoder that does not know the tag frame plays it (1152 samples at 44.1 kHz). Only MP3s
    /// that carry such a tag differ from `Raw`; every other format is decoded gapless as before.
    /// Measured against the user's Traktor collection in reference/parity/grid-sync-verify.md.
    Traktor,
}

/// A decoded file: interleaved stereo samples and what the container said about its start.
#[allow(dead_code)] // delay and padding are read by the measurements
pub struct Decoded {
    pub sr: u32,
    pub data: Vec<f32>,
    /// Encoder delay and padding the container reports (MP3: LAME tag, plus the decoder's 529).
    pub delay: Option<u32>,
    pub padding: Option<u32>,
    /// Frames of silence put in front of the decode (`Timeline::Traktor`, MP3 with a tag frame).
    pub lead: usize,
}


/// Samples in the MPEG frame of an MP3 whose first frame is a Xing / Info / VBRI tag instead of
/// music (the frame decoders skip, and Traktor does not); None when the file has no such frame.
pub fn mp3_tag_frame(path: &Path) -> Option<usize> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = File::open(path).ok()?;
    let mut h = [0u8; 10];
    f.read_exact(&mut h).ok()?;
    let mut start = 0u64;
    if &h[..3] == b"ID3" {
        let size = ((h[6] & 0x7f) as u64) << 21 | ((h[7] & 0x7f) as u64) << 14 | ((h[8] & 0x7f) as u64) << 7 | (h[9] & 0x7f) as u64;
        start = 10 + size + if h[5] & 0x10 != 0 { 10 } else { 0 };
    }
    f.seek(SeekFrom::Start(start)).ok()?;
    let mut buf = vec![0u8; 4096];
    let n = f.read(&mut buf).ok()?;
    mp3_tag_frame_in(&buf[..n])
}

/// `mp3_tag_frame` on the bytes that follow the ID3v2 tag.
pub fn mp3_tag_frame_in(buf: &[u8]) -> Option<usize> {
    for i in 0..buf.len().saturating_sub(4) {
        let b = &buf[i..];
        if b[0] != 0xFF || b[1] & 0xE0 != 0xE0 {
            continue;
        }
        let (ver, layer) = ((b[1] >> 3) & 3, (b[1] >> 1) & 3);
        // MPEG 1 / 2 / 2.5, Layer III, a real bitrate and sample rate
        if ver == 1 || layer != 1 || b[2] >> 4 == 15 || b[2] >> 4 == 0 || (b[2] >> 2) & 3 == 3 {
            continue;
        }
        let mono = b[3] >> 6 == 3;
        let side = match (ver == 3, mono) {
            (true, false) => 32,
            (true, true) => 17,
            (false, false) => 17,
            (false, true) => 9,
        };
        let samples = if ver == 3 { 1152 } else { 576 };
        let at = |o: usize, id: &[u8; 4]| b.get(o..o + 4) == Some(&id[..]);
        let tag = at(4 + side, b"Xing") || at(4 + side, b"Info") || at(4 + 32, b"VBRI");
        return tag.then_some(samples);
    }
    None
}


pub fn decode_file(path: &Path, timeline: Timeline) -> Result<Decoded, String> {
    let mut format = open(path)?;
    let track = format
        .default_track(TrackType::Audio)
        .ok_or("no audio in this file")?;
    let track_id = track.id;
    let (delay, padding) = (track.delay, track.padding);
    let params = track
        .codec_params
        .as_ref()
        .and_then(|c| c.audio())
        .ok_or("unsupported audio")?
        .clone();
    let is_mp3 = params.codec == symphonia::core::codecs::audio::well_known::CODEC_ID_MP3;
    let gapless = match timeline {
        Timeline::Gapless => true,
        Timeline::Raw => false,
        Timeline::Traktor => !is_mp3,
    };
    let lead = if timeline == Timeline::Traktor && is_mp3 { mp3_tag_frame(path).unwrap_or(0) } else { 0 };
    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(&params, &AudioDecoderOptions::default().gapless(gapless))
        .map_err(|e| e.to_string())?;

    let mut sr = params.sample_rate.unwrap_or(44100);
    // room for the whole track at once when the container says how long it is: a vector grown
    // by doubling holds up to twice the track (a 6-minute track is 127 MB) and copies it each time
    let expected = track.num_frames.map_or(0, |n| n + delay.unwrap_or(0) as u64 + padding.unwrap_or(0) as u64 + 4096);
    let mut data: Vec<f32> = Vec::with_capacity(if expected <= sr as u64 * 3 * 3600 { (lead + expected as usize) * 2 } else { lead * 2 });
    data.resize(lead * 2, 0.0);
    let mut tmp: Vec<f32> = Vec::new();
    loop {
        let packet = match format.next_packet() {
            Ok(Some(p)) => p,
            Ok(None) => break,
            Err(SymError::ResetRequired) => break,
            Err(_) => break,
        };
        if packet.track_id != track_id {
            continue;
        }
        match decoder.decode(&packet) {
            Ok(buf) => {
                let ch = buf.spec().channels().count().max(1);
                sr = buf.spec().rate();
                tmp.resize(buf.samples_interleaved(), 0.0);
                buf.copy_to_slice_interleaved(&mut tmp);
                for f in tmp.chunks_exact(ch) {
                    let l = f[0];
                    let r = if ch > 1 { f[1] } else { f[0] };
                    data.push(l);
                    data.push(r);
                }
            }
            Err(SymError::DecodeError(_)) => continue,
            Err(_) => break,
        }
    }
    if data.len() <= lead * 2 {
        return Err("could not decode any audio".into());
    }
    // the deck keeps this for as long as the track is loaded
    data.shrink_to_fit();
    Ok(Decoded { sr, data, delay, padding, lead })
}


/// The waveform overview of interleaved stereo `data` at `sr`: per `WAVE_HOP` frames `[low, mid, high band RMS, highest sample, lowest sample, RMS]`.
/// The same arithmetic as Harvesta's `track::analyse_with` (one-pole filters at 200 Hz and 2 kHz on the mono mix).
pub fn overview(sr: u32, data: &[f32]) -> Vec<[f32; 6]> {
    let frames = data.len() / 2;
    let srf = sr as f32;
    let a_lo = 1.0 - (-2.0 * std::f32::consts::PI * 200.0 / srf).exp();
    let a_hi = 1.0 - (-2.0 * std::f32::consts::PI * 2000.0 / srf).exp();
    let (mut lp1, mut lp2) = (0.0f32, 0.0f32);
    let mut wave = Vec::with_capacity(frames / WAVE_HOP + 1);
    let mut acc_w = [0.0f32; 4];
    let (mut hi_s, mut lo_s) = (f32::MIN, f32::MAX);
    let mut n_w = 0usize;
    let flush = |acc_w: &mut [f32; 4], hi_s: &mut f32, lo_s: &mut f32, n_w: &mut usize, wave: &mut Vec<[f32; 6]>| {
        let n = (*n_w).max(1) as f32;
        wave.push([
            (acc_w[0] / n).sqrt(),
            (acc_w[1] / n).sqrt(),
            (acc_w[2] / n).sqrt(),
            if *n_w > 0 { *hi_s } else { 0.0 },
            if *n_w > 0 { *lo_s } else { 0.0 },
            (acc_w[3] / n).sqrt(),
        ]);
        *acc_w = [0.0; 4];
        *hi_s = f32::MIN;
        *lo_s = f32::MAX;
        *n_w = 0;
    };
    for i in 0..frames {
        let x = 0.5 * (data[i * 2] + data[i * 2 + 1]);
        lp1 += a_lo * (x - lp1);
        lp2 += a_hi * (x - lp2);
        let (lo, mid, hi) = (lp1, lp2 - lp1, x - lp2);
        acc_w[0] += lo * lo;
        acc_w[1] += mid * mid;
        acc_w[2] += hi * hi;
        acc_w[3] += x * x;
        hi_s = hi_s.max(x);
        lo_s = lo_s.min(x);
        n_w += 1;
        if (i + 1) % WAVE_HOP == 0 {
            flush(&mut acc_w, &mut hi_s, &mut lo_s, &mut n_w, &mut wave);
        }
    }
    flush(&mut acc_w, &mut hi_s, &mut lo_s, &mut n_w, &mut wave);
    wave
}

/// `overview` fitted to `columns` screen columns: per column the highest and lowest sample over the overview columns it covers, `(low, high)`.
pub fn peaks(wave: &[[f32; 6]], columns: usize) -> Vec<(f32, f32)> {
    if wave.is_empty() || columns == 0 {
        return Vec::new();
    }
    (0..columns)
        .map(|c| {
            let a = c * wave.len() / columns;
            let b = ((c + 1) * wave.len() / columns).clamp(a + 1, wave.len());
            let s = &wave[a.min(wave.len() - 1)..b];
            (s.iter().map(|w| w[4]).fold(f32::MAX, f32::min), s.iter().map(|w| w[3]).fold(f32::MIN, f32::max))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(sr: u32, secs: f32) -> Vec<f32> {
        (0..(sr as f32 * secs) as usize).flat_map(|i| {
            let v = 0.5 * (2.0 * std::f32::consts::PI * 440.0 * i as f32 / sr as f32).sin();
            [v, v]
        }).collect()
    }

    #[test]
    fn the_overview_has_one_column_per_hop_and_follows_the_level() {
        let d = tone(44_100, 1.0);
        let w = overview(44_100, &d);
        assert_eq!(w.len(), 44_100 / WAVE_HOP + 1, "a last partial column is kept");
        // a 440 Hz sine at 0.5 peaks near 0.5 and its RMS is near 0.354
        assert!((w[10][3] - 0.5).abs() < 0.02 && (w[10][4] + 0.5).abs() < 0.02, "{:?}", w[10]);
        assert!((w[10][5] - 0.354).abs() < 0.02, "{:?}", w[10]);
        // a 440 Hz tone sits in the mid band, not the low or high
        assert!(w[10][1] > w[10][0] && w[10][1] > w[10][2]);
        // silence is silent
        assert!(overview(44_100, &vec![0.0; 44_100 * 2]).iter().all(|c| c.iter().all(|v| *v == 0.0)));
    }

    #[test]
    fn peaks_fit_the_overview_to_the_columns_asked_for() {
        let w = overview(44_100, &tone(44_100, 1.0));
        let p = peaks(&w, 100);
        assert_eq!(p.len(), 100);
        assert!(p.iter().all(|(lo, hi)| lo < hi));
        assert!(peaks(&[], 10).is_empty() && peaks(&w, 0).is_empty());
    }

    #[test]
    fn a_wav_file_decodes_to_stereo_frames() {
        let d = std::env::temp_dir().join(format!("combine-wave-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("t.wav");
        // a 16-bit mono WAV of 4410 samples (0.1 s at 44.1 kHz)
        let n = 4410u32;
        let mut b = Vec::new();
        b.extend_from_slice(b"RIFF");
        b.extend_from_slice(&(36 + n * 2).to_le_bytes());
        b.extend_from_slice(b"WAVEfmt ");
        b.extend_from_slice(&16u32.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&44_100u32.to_le_bytes());
        b.extend_from_slice(&88_200u32.to_le_bytes());
        b.extend_from_slice(&2u16.to_le_bytes());
        b.extend_from_slice(&16u16.to_le_bytes());
        b.extend_from_slice(b"data");
        b.extend_from_slice(&(n * 2).to_le_bytes());
        for i in 0..n {
            b.extend_from_slice(&(((i as f32 * 0.1).sin() * 8000.0) as i16).to_le_bytes());
        }
        std::fs::write(&p, b).unwrap();
        let dec = decode_file(&p, Timeline::Traktor).expect("decodes");
        assert_eq!((dec.sr, dec.data.len()), (44_100, 4410 * 2));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn spectrum_and_glide_match_decks_expectations() {
        let bass = spectrum_rgb(0.8, 0.05, 0.02);
        let hat = spectrum_rgb(0.02, 0.05, 0.5);
        assert!(bass[0] > bass[2] && hat[2] > hat[0], "bass={bass:?} hat={hat:?}");
        assert!((zoom_px_per_sec(DEFAULT_ZOOM) - 52.7).abs() < 0.05);

        let mut g = Glide::default();
        assert_eq!(g.step(1000.0, 1000.0, 1.0, None), 1000.0);
        let p2 = g.step(1000.0, 1000.0, 1.016, None);
        assert!(p2 > 1010.0 && p2 < 1020.0, "interpolates smoothly between callbacks: {p2}");
        // Jump (seek) snaps immediately
        assert_eq!(g.step(5000.0, 1000.0, 1.032, None), 5000.0);
    }
}
