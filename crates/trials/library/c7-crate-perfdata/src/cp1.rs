//! `cp1`, our own time origin (crate-record.md 3.5), and the decode it is defined on.
//!
//! Every position our own tools write counts frames from cp1. The definition, fixed by the
//! measurement in `bin/cp1_measure.rs` (results in `results/cp1.md`):
//!
//! 1. Decode every audio frame (symphonia with gapless off: the "plain" decode). An MP3's
//!    Xing/Info/VBRI tag frame is never audio and is not in it.
//! 2. MP3 with a LAME extension whose encoder string starts `LAME`, `Lavc` or `Lavf`: cut the
//!    encoder delay it reports plus the decoder delay (529) at the start, and the padding less
//!    529 at the end. **The tag's CRC is not looked at** (ffmpeg's rule; symphonia's gapless
//!    mode instead ignores a `LAME` tag whose CRC is wrong, so it is not used for cp1).
//! 3. Anything else (MP3 class a, an Info frame with no LAME extension, other formats): nothing
//!    is cut; the decode is cp1 as it comes.
//!
//! With that rule cp1 does not change when the decoder library is upgraded, and it can be
//! worked out from the file's head bytes alone (`plain_to_cp1`, `all_frames_to_cp1`).

use std::fs::File;
use std::path::Path;

use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;

pub const CP1: &str = "cp1";
/// The decoder the plain decode was measured with. Stored as `record.decoder_id`.
pub const DECODER: &str = "symphonia-0.6.1";
/// The MP3 decoder's own delay (the synthesis filterbank, 528, plus one), in frames.
pub const DECODER_DELAY: u32 = 529;

/// A decode as interleaved stereo (a mono file is doubled).
pub struct Decoded {
    pub sr: u32,
    pub data: Vec<f32>,
}

impl Decoded {
    pub fn frames(&self) -> usize {
        self.data.len() / 2
    }
    pub fn left(&self) -> Vec<f32> {
        self.data.chunks_exact(2).map(|f| f[0]).collect()
    }
}

/// Decode a whole file with symphonia; `gapless` as `AudioDecoderOptions::gapless`.
pub fn decode(path: &Path, gapless: bool) -> Result<Decoded, String> {
    let file = File::open(path).map_err(|e| e.to_string())?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let mut format = symphonia::default::get_probe()
        .probe(&hint, mss, FormatOptions::default(), MetadataOptions::default())
        .map_err(|e| e.to_string())?;
    let track = format.default_track(TrackType::Audio).ok_or("no audio track")?;
    let id = track.id;
    let params = track.codec_params.as_ref().and_then(|c| c.audio()).ok_or("not audio")?.clone();
    let mut dec = symphonia::default::get_codecs()
        .make_audio_decoder(&params, &AudioDecoderOptions::default().gapless(gapless))
        .map_err(|e| e.to_string())?;
    let mut sr = params.sample_rate.unwrap_or(44100);
    let mut data = Vec::new();
    let mut tmp: Vec<f32> = Vec::new();
    loop {
        let p = match format.next_packet() {
            Ok(Some(p)) => p,
            _ => break,
        };
        if p.track_id != id {
            continue;
        }
        match dec.decode(&p) {
            Ok(buf) => {
                let ch = buf.spec().channels().count().max(1);
                sr = buf.spec().rate();
                tmp.resize(buf.samples_interleaved(), 0.0);
                buf.copy_to_slice_interleaved(&mut tmp);
                for f in tmp.chunks_exact(ch) {
                    data.push(f[0]);
                    data.push(if ch > 1 { f[1] } else { f[0] });
                }
            }
            Err(SymError::DecodeError(_)) => continue,
            Err(_) => break,
        }
    }
    if data.is_empty() {
        return Err("no audio decoded".into());
    }
    Ok(Decoded { sr, data })
}

/// Decode a file on the cp1 timeline.
pub fn decode_cp1(path: &Path) -> Result<Decoded, String> {
    let mut d = decode(path, false)?;
    let is_mp3 = path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("mp3"));
    if is_mp3 {
        let b = std::fs::read(path).map_err(|e| e.to_string())?;
        if let Some(h) = mp3_head(&b[id3v2_end(&b)..]) {
            let (s, e) = (plain_to_cp1(&h) as usize, end_trim(&h) as usize);
            let n = d.frames();
            let keep_end = n.saturating_sub(e).max(s.min(n));
            d.data = d.data[2 * s.min(n)..2 * keep_end].to_vec();
        }
    }
    Ok(d)
}

/// The length of an ID3v2 tag at the start of `b` (0 if none).
pub fn id3v2_end(b: &[u8]) -> usize {
    if b.len() >= 10 && &b[0..3] == b"ID3" {
        let sz = ((b[6] as usize & 0x7f) << 21) | ((b[7] as usize & 0x7f) << 14) | ((b[8] as usize & 0x7f) << 7) | (b[9] as usize & 0x7f);
        10 + sz + if b[5] & 0x10 != 0 { 10 } else { 0 }
    } else {
        0
    }
}

/// What the head of an MP3 payload says about its timeline.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mp3Head {
    pub sr: u32,
    /// Samples per frame: 1152 for MPEG 1, 576 for MPEG 2 and 2.5.
    pub frame_len: u32,
    /// The first frame is a tag frame (Xing, Info or VBRI), which carries no audio.
    pub tag_frame: bool,
    /// The LAME extension's encoder string (its first four bytes), if there is one.
    pub encoder: Option<[u8; 4]>,
    /// The class (crate-record.md 3.3) and the LAME fields, from crate_identity.
    pub class: Option<char>,
    pub lame: Option<crate_identity::Lame>,
    /// The tag CRC as stored (0 means "do not check"), and the frame's protection bit.
    pub tag_crc: Option<u16>,
    pub protected: bool,
}

impl Mp3Head {
    /// The encoder delay and padding cp1 trusts (rule 2), if any.
    pub fn trusted(&self) -> Option<(u32, u32)> {
        match (self.encoder, self.lame) {
            (Some(e), Some(l)) if &e == b"LAME" || &e == b"Lavc" || &e == b"Lavf" => Some((l.delay as u32, l.padding as u32)),
            _ => None,
        }
    }
}

/// Read the head of an MP3 payload (the bytes after any ID3v2 tag).
pub fn mp3_head(b: &[u8]) -> Option<Mp3Head> {
    let mut i = 0usize;
    while i + 4 < b.len() && !(b[i] == 0xff && b[i + 1] & 0xe0 == 0xe0 && (b[i + 1] >> 1) & 3 == 1 && (b[i + 1] >> 3) & 3 != 1 && (b[i + 2] >> 4) != 0xf && (b[i + 2] >> 2) & 3 != 3) {
        i += 1;
    }
    if i + 4 >= b.len() {
        return None;
    }
    let ver = (b[i + 1] >> 3) & 3; // 3 = MPEG 1, 2 = MPEG 2, 0 = MPEG 2.5
    let base = [44100u32, 48000, 32000][((b[i + 2] >> 2) & 3) as usize];
    let sr = match ver {
        3 => base,
        2 => base / 2,
        _ => base / 4,
    };
    let frame_len = if ver == 3 { 1152 } else { 576 };
    let mono = (b[i + 3] >> 6) == 3;
    let side = match (ver == 3, mono) {
        (true, false) => 32,
        (true, true) => 17,
        (false, false) => 17,
        (false, true) => 9,
    };
    let x = i + 4 + side;
    let xing = x + 8 <= b.len() && (&b[x..x + 4] == b"Xing" || &b[x..x + 4] == b"Info");
    let vbri = i + 40 <= b.len() && &b[i + 36..i + 40] == b"VBRI";
    let mut encoder = None;
    let mut tag_crc = None;
    let protected = b[i + 1] & 1 == 0;
    if xing {
        let flags = u32::from_be_bytes([b[x + 4], b[x + 5], b[x + 6], b[x + 7]]);
        let mut l = x + 8;
        for (bit, len) in [(1u32, 4usize), (2, 4), (4, 100), (8, 4)] {
            if flags & bit != 0 {
                l += len;
            }
        }
        if l + 24 <= b.len() {
            encoder = Some([b[l], b[l + 1], b[l + 2], b[l + 3]]);
        }
        if l + 36 <= b.len() {
            tag_crc = Some(u16::from_be_bytes([b[l + 34], b[l + 35]]));
        }
    }
    let (class, lame) = crate_identity::mp3_class(b);
    Some(Mp3Head { sr, frame_len, tag_frame: xing || vbri, encoder, class, lame, tag_crc, protected })
}

/// Whether symphonia 0.6.1's gapless mode uses the tag's delay (its demuxer: the tag CRC is
/// checked for a `LAME` encoder string or a protected frame; 0 or a match passes).
pub fn symphonia_trusts(h: &Mp3Head) -> bool {
    let Some(e) = h.encoder else { return false };
    if h.trusted().is_none() {
        return false;
    }
    let checked = &e == b"LAME" || h.protected;
    !checked || h.tag_crc.is_none_or(|c| c == 0) || h.lame.is_some_and(|l| l.crc_ok)
}

/// Frames to subtract from a position on symphonia 0.6.1's gapless timeline to reach cp1
/// (Harvesta 1 before its Traktor timeline). They differ only for a `LAME` tag with a bad CRC.
pub fn symphonia_gapless_to_cp1(h: &Mp3Head) -> i64 {
    if symphonia_trusts(h) { 0 } else { plain_to_cp1(h) }
}

/// Frames to subtract from a position on the plain timeline (every audio frame decoded, the
/// tag frame not in it, nothing cut) to reach cp1.
pub fn plain_to_cp1(h: &Mp3Head) -> i64 {
    h.trusted().map_or(0, |(d, _)| d as i64 + DECODER_DELAY as i64)
}

/// Frames cp1 cuts at the end of the plain decode.
pub fn end_trim(h: &Mp3Head) -> i64 {
    h.trusted().map_or(0, |(_, p)| p.saturating_sub(DECODER_DELAY) as i64)
}

/// Frames to subtract from a position on the "all frames" timeline (the tag frame decoded as a
/// frame of silence, as a decoder that does not know it plays it, and nothing cut) to reach cp1.
pub fn all_frames_to_cp1(h: &Mp3Head) -> i64 {
    plain_to_cp1(h) + if h.tag_frame { h.frame_len as i64 } else { 0 }
}

/// The lag of `got` against `want` (both mono), in frames, by cross-correlation over the
/// window `want[at..at + len]` and lags in `-max..=max`. Positive: `got` is later.
pub fn lag(want: &[f32], got: &[f32], at: usize, len: usize, max: i64) -> (i64, f64) {
    let w = &want[at..at + len];
    let e: f64 = w.iter().map(|v| (*v as f64).powi(2)).sum();
    let (mut best, mut bv) = (0i64, f64::MIN);
    for l in -max..=max {
        let s = at as i64 + l;
        if s < 0 || s as usize + len > got.len() {
            continue;
        }
        let g = &got[s as usize..s as usize + len];
        let v: f64 = w.iter().zip(g).map(|(a, b)| *a as f64 * *b as f64).sum();
        if v > bv {
            bv = v;
            best = l;
        }
    }
    (best, if e > 0.0 { bv / e } else { 0.0 })
}
