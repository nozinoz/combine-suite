//! Q-21b: which of two music files of the same song is the better one. Format first (lossless over lossy), then bitrate, then sample rate.
//! Read only: the files are only measured (their size and the header of the audio); nothing is opened for writing, moved or renamed.
use std::path::Path;
use symphonia::core::codecs::audio::well_known::{CODEC_ID_ALAC, CODEC_ID_FLAC, CODEC_ID_MONKEYS_AUDIO, CODEC_ID_RALF, CODEC_ID_TRUEHD, CODEC_ID_TTA, CODEC_ID_WAVPACK};
use symphonia::core::codecs::audio::AudioCodecId;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;

/// The fields are in the order of the rule, so the derived ordering IS the rule: lossless beats lossy, then more kbps, then a higher sample rate.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Quality {
    pub lossless: bool,
    pub kbps: u32,
    pub rate: u32,
}

/// The lossless codecs (ALAC is lossless, AAC is not: an .m4a can hold either, so its codec decides).
pub fn codec_is_lossless(id: AudioCodecId) -> bool {
    [CODEC_ID_FLAC, CODEC_ID_WAVPACK, CODEC_ID_MONKEYS_AUDIO, CODEC_ID_ALAC, CODEC_ID_TTA, CODEC_ID_RALF, CODEC_ID_TRUEHD].contains(&id)
}

/// Containers that only ever hold uncompressed or lossless audio: the extension says it.
fn lossless_extension(path: &Path) -> bool {
    matches!(path.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).as_deref(), Some("flac" | "wav" | "wave" | "aif" | "aiff" | "ape" | "wv"))
}

/// Containers that can hold either kind: the codec has to be read (a header read).
fn mixed_extension(path: &Path) -> bool {
    matches!(path.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).as_deref(), Some("m4a" | "mp4" | "m4b" | "caf" | "mka" | "mkv"))
}

/// (codec, sample rate) from the header of the audio; None when the file cannot be read as audio.
fn probe(path: &Path) -> Option<(AudioCodecId, u32)> {
    let file = std::fs::File::open(path).ok()?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let format = symphonia::default::get_probe().probe(&hint, mss, FormatOptions::default(), MetadataOptions::default()).ok()?;
    let track = format.default_track(TrackType::Audio)?;
    let p = track.codec_params.as_ref()?.audio()?;
    Some((p.codec, p.sample_rate.unwrap_or(0)))
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn is_lossless(path: &Path) -> bool {
    lossless_extension(path) || (mixed_extension(path) && probe(path).is_some_and(|(c, _)| codec_is_lossless(c)))
}

/// The quality of the file at `path`, or None when the file is not there. `length_s` is the song's length (the bitrate is size over length).
pub fn of(path: &Path, length_s: Option<f64>) -> Option<Quality> {
    let size = std::fs::metadata(path).ok().filter(|m| m.is_file())?.len();
    let kbps = match length_s {
        Some(l) if l > 0.0 => (size as f64 * 8.0 / l / 1000.0).round() as u32,
        _ => 0,
    };
    let probed = probe(path);
    let lossless = lossless_extension(path) || (mixed_extension(path) && probed.is_some_and(|(c, _)| codec_is_lossless(c)));
    Some(Quality { lossless, kbps, rate: probed.map(|(_, r)| r).unwrap_or(0) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rule_is_format_then_bitrate_then_sample_rate() {
        let lossy_hi = Quality { lossless: false, kbps: 320, rate: 48000 };
        let lossless_lo = Quality { lossless: true, kbps: 100, rate: 44100 };
        assert!(lossless_lo > lossy_hi, "lossless over lossy, whatever the bitrate");
        assert!(Quality { lossless: false, kbps: 320, rate: 44100 } > Quality { lossless: false, kbps: 192, rate: 48000 }, "then bitrate");
        assert!(Quality { lossless: true, kbps: 900, rate: 96000 } > Quality { lossless: true, kbps: 900, rate: 44100 }, "then sample rate");
        assert!(!(lossy_hi > lossy_hi), "equal is not better");
    }

    #[test]
    fn an_m4a_is_judged_by_its_codec_alac_is_lossless_and_aac_is_not() {
        use symphonia::core::codecs::audio::well_known::{CODEC_ID_AAC, CODEC_ID_MP3};
        assert!(codec_is_lossless(CODEC_ID_ALAC), "ALAC in an .m4a is lossless");
        assert!(!codec_is_lossless(CODEC_ID_AAC), "AAC in an .m4a is lossy");
        assert!(!codec_is_lossless(CODEC_ID_MP3));
        assert!(codec_is_lossless(CODEC_ID_FLAC));
        assert!(mixed_extension(Path::new("x.M4A")) && !mixed_extension(Path::new("x.mp3")) && !mixed_extension(Path::new("x.flac")));
    }

    #[test]
    fn extensions_decide_lossless_and_a_missing_file_has_no_quality() {
        assert!(is_lossless(Path::new(r"C:\m\a.FLAC")) && is_lossless(Path::new("b.wav")) && is_lossless(Path::new("c.aiff")));
        assert!(!is_lossless(Path::new("d.mp3")) && !is_lossless(Path::new("noext")));
        assert!(!is_lossless(Path::new(r"C:\no\such\e.m4a")), "an .m4a that cannot be read as audio is not called lossless");
        assert!(of(Path::new(r"C:\no\such\file.flac"), Some(200.0)).is_none());
    }
}
