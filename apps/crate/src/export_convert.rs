//! Q-40: "Convert files the target cannot play", COPIES ONLY. A file whose type is not in the playable list is decoded (read only) and written as a NEW file in the export
//! folder's Music copy, either "to AIFF 16-bit" (TPDF dither, big-endian PCM) or "to MP3 320" (LAME, constant 320 kbit/s); the original is never opened for writing.
//! Playable list (an assumption, no per-target list is on the board): mp3, wav, aif, aiff, flac, m4a, aac. Everything else (ogg, opus, wma, ape, wv, mpc, ...) is converted.
//! Limits: a song longer than the decode cap (20 minutes) or one that cannot be decoded is copied as it is and counted; more than two channels are mixed down to the
//! first two; tags are not carried into the converted file.

use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum To {
    Aiff16,
    Mp3_320,
}

impl To {
    pub fn ext(self) -> &'static str {
        match self {
            To::Aiff16 => "aiff",
            To::Mp3_320 => "mp3",
        }
    }
}

// shortcut: one playable list for every target (no per-target list is verified), upgrade when a target needs its own
const PLAYABLE: [&str; 7] = ["mp3", "wav", "aif", "aiff", "flac", "m4a", "aac"];

/// Whether a file of this extension is converted.
pub fn needs(ext: &str) -> bool {
    let e = ext.to_lowercase();
    !e.is_empty() && !PLAYABLE.contains(&e.as_str())
}

/// The 80-bit IEEE extended form of a whole sample rate, as AIFF stores it.
fn extended(rate: u32) -> [u8; 10] {
    if rate == 0 {
        return [0; 10];
    }
    let exp = 31 - rate.leading_zeros();
    let mant = (rate as u64) << (63 - exp);
    let mut b = [0u8; 10];
    b[0..2].copy_from_slice(&((16383 + exp) as u16).to_be_bytes());
    b[2..10].copy_from_slice(&mant.to_be_bytes());
    b
}

/// A tiny xorshift for the dither (a fixed seed: the same song converts to the same bytes).
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1u64 << 24) as f32 - 0.5
    }
}

fn to_i16(x: f32, rng: &mut Rng) -> i16 {
    // TPDF dither: two uniform values of one least significant bit each
    let d = rng.next() + rng.next();
    (x * 32767.0 + d).round().clamp(-32768.0, 32767.0) as i16
}

/// The AIFF bytes of interleaved stereo `data` at `sr`.
pub fn aiff_bytes(sr: u32, data: &[f32]) -> Vec<u8> {
    let frames = (data.len() / 2) as u32;
    let ssnd = 8 + frames * 4;
    let mut v = b"FORM".to_vec();
    v.extend((4 + 8 + 18 + 8 + ssnd).to_be_bytes());
    v.extend(b"AIFF");
    v.extend(b"COMM");
    v.extend(18u32.to_be_bytes());
    v.extend(2u16.to_be_bytes());
    v.extend(frames.to_be_bytes());
    v.extend(16u16.to_be_bytes());
    v.extend(extended(sr));
    v.extend(b"SSND");
    v.extend(ssnd.to_be_bytes());
    v.extend(0u32.to_be_bytes());
    v.extend(0u32.to_be_bytes());
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    for x in data {
        v.extend(to_i16(*x, &mut rng).to_be_bytes());
    }
    v
}

fn mp3_bytes(sr: u32, data: &[f32]) -> Result<Vec<u8>, String> {
    use mp3lame_encoder::{Bitrate, Builder, DualPcm, FlushNoGap, Quality};
    let mut b = Builder::new().ok_or("the MP3 encoder could not start")?;
    b.set_num_channels(2).map_err(|e| format!("{e:?}"))?;
    b.set_sample_rate(sr).map_err(|e| format!("{e:?}"))?;
    b.set_brate(Bitrate::Kbps320).map_err(|e| format!("{e:?}"))?;
    b.set_quality(Quality::Best).map_err(|e| format!("{e:?}"))?;
    let mut enc = b.build().map_err(|e| format!("{e:?}"))?;
    let mut rng = Rng(0x2545_F491_4F6C_DD1D);
    let (mut l, mut r) = (Vec::with_capacity(data.len() / 2), Vec::with_capacity(data.len() / 2));
    for f in data.chunks_exact(2) {
        l.push(to_i16(f[0], &mut rng));
        r.push(to_i16(f[1], &mut rng));
    }
    // LAME writes into the spare capacity, so it must be reserved first: the encoder's worst case for this many samples, then the 7200 bytes a flush needs
    let mut out: Vec<u8> = Vec::with_capacity(mp3lame_encoder::max_required_buffer_size(l.len()));
    enc.encode_to_vec(DualPcm { left: &l, right: &r }, &mut out).map_err(|e| format!("{e:?}"))?;
    out.reserve(7200);
    enc.flush_to_vec::<FlushNoGap>(&mut out).map_err(|e| format!("{e:?}"))?;
    Ok(out)
}

/// Decodes `src` (read only) and returns the converted bytes for the caller to write to a NEW file. None: the song could not be converted (too long to decode, or
/// not decodable); nothing was made and the caller copies the file as it is.
pub fn convert(src: &Path, to: To) -> Result<Option<Vec<u8>>, String> {
    let Ok(d) = crate::prelisten::decode(src) else { return Ok(None) };
    if d.truncated {
        return Ok(None);
    }
    Ok(Some(match to {
        To::Aiff16 => aiff_bytes(d.sr, &d.data),
        To::Mp3_320 => mp3_bytes(d.sr, &d.data)?,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_unplayable_types_are_converted() {
        for e in ["mp3", "WAV", "flac", "aiff", "m4a", ""] {
            assert!(!needs(e), "{e}");
        }
        for e in ["ogg", "opus", "WMA", "ape"] {
            assert!(needs(e), "{e}");
        }
    }

    #[test]
    fn the_extended_rate_matches_the_aiff_spec() {
        // 44100 Hz = 0x400E AC44 0000 0000 0000 in the spec's examples
        assert_eq!(extended(44100), [0x40, 0x0E, 0xAC, 0x44, 0, 0, 0, 0, 0, 0]);
        assert_eq!(extended(48000), [0x40, 0x0E, 0xBB, 0x80, 0, 0, 0, 0, 0, 0]);
    }

    #[test]
    fn the_aiff_is_well_formed_and_reads_back_as_the_same_samples() {
        let tone: Vec<f32> = (0..2000).flat_map(|i| { let x = (i as f32 * 0.05).sin() * 0.5; [x, -x] }).collect();
        let b = aiff_bytes(44100, &tone);
        assert_eq!((&b[0..4], &b[8..12]), (&b"FORM"[..], &b"AIFF"[..]));
        assert_eq!(u32::from_be_bytes(b[4..8].try_into().unwrap()) as usize, b.len() - 8);
        assert_eq!(u32::from_be_bytes(b[22..26].try_into().unwrap()), 2000, "frames");
        assert_eq!(u16::from_be_bytes(b[26..28].try_into().unwrap()), 16);
        // our own decoder reads it back within the dither
        let d = std::env::temp_dir().join(format!("crate-aiff-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("t.aiff");
        std::fs::write(&f, &b).unwrap();
        let got = crate::prelisten::decode(&f).unwrap();
        assert_eq!((got.sr, got.data.len()), (44100, tone.len()));
        let worst = tone.iter().zip(&got.data).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
        assert!(worst < 0.0002, "worst error {worst}");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_mp3_is_320_and_decodes() {
        let tone: Vec<f32> = (0..44100).flat_map(|i| { let x = (i as f32 * 0.05).sin() * 0.5; [x, x] }).collect();
        let b = mp3_bytes(44100, &tone).unwrap();
        // 1 s at 320 kbit/s is about 40 kB
        assert!(b.len() > 35_000 && b.len() < 46_000, "{} bytes", b.len());
        let d = std::env::temp_dir().join(format!("crate-mp3c-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("t.mp3");
        std::fs::write(&f, &b).unwrap();
        let got = crate::prelisten::decode(&f).unwrap();
        assert!(got.sr == 44100 && got.data.len() > 80_000);
        let _ = std::fs::remove_dir_all(&d);
    }
}
