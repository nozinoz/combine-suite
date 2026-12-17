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

/// True spectral forensics report for one audio file (`V2-129`), read-only decode + FFT.
#[derive(Clone, Debug, PartialEq)]
pub struct ForensicsReport {
    pub lossless_container: bool,
    pub container_kbps: u32,
    pub sample_rate: u32,
    /// Estimated effective high-frequency cutoff in kHz (e.g. ~16.0 for 128 kbps MP3, >= 20.5 for lossless).
    pub cutoff_khz: f32,
    /// True effective audio quality bitrate inferred from spectral cutoff / container.
    pub true_bitrate_kbps: u32,
    /// True when lossless container exhibits a lossy encoder brickwall rolloff (fake-lossless transcode).
    pub fake_lossless: bool,
    /// Peak sample level in dBFS.
    pub peak_db: f32,
    /// Number of clipped samples (`|x| >= 0.9998`).
    pub clipping_samples: usize,
    /// Stereo L/R phase correlation in `[-1.0, 1.0]` (`< 0.0` cancels when summed to mono).
    pub phase_correlation: f32,
    /// True when `phase_correlation >= 0.0`.
    pub mono_compatible: bool,
    /// Concise badge text suitable for Editor File column or Track Check.
    pub summary: String,
}

/// Analyze PCM spectrum, peak clipping, and stereo phase correlation of `path` (read-only).
pub fn analyze_forensics(path: &Path) -> Result<ForensicsReport, String> {
    let size = std::fs::metadata(path).ok().filter(|m| m.is_file()).map(|m| m.len()).unwrap_or(0);
    let dec = combine_wave::decode_file(path, combine_wave::Timeline::Traktor)?;
    let sr = dec.sr.max(1);
    let frames = dec.data.len() / 2;
    let length_s = frames as f64 / sr as f64;
    let container_kbps = if length_s > 0.0 && size > 0 {
        (size as f64 * 8.0 / length_s / 1000.0).round() as u32
    } else {
        0
    };
    let lossless_container = lossless_extension(path) || (mixed_extension(path) && probe(path).is_some_and(|(c, _)| codec_is_lossless(c)));
    Ok(analyze_pcm_forensics(&dec.data, sr, lossless_container, container_kbps))
}

/// Compute spectral cutoff, clipping, and stereo phase forensics directly over interleaved stereo `pcm` at `sr`.
pub fn analyze_pcm_forensics(pcm: &[f32], sr: u32, lossless_container: bool, container_kbps: u32) -> ForensicsReport {
    let frames = pcm.len() / 2;
    let mut peak = 0.0_f32;
    let mut clipping_samples = 0usize;
    let mut sum_ll = 0.0_f64;
    let mut sum_rr = 0.0_f64;
    let mut sum_lr = 0.0_f64;

    for ch in pcm.chunks_exact(2) {
        let (l, r) = (ch[0], ch[1]);
        let al = l.abs();
        let ar = r.abs();
        if al > peak { peak = al; }
        if ar > peak { peak = ar; }
        if al >= 0.9998 { clipping_samples += 1; }
        if ar >= 0.9998 { clipping_samples += 1; }
        sum_ll += (l as f64) * (l as f64);
        sum_rr += (r as f64) * (r as f64);
        sum_lr += (l as f64) * (r as f64);
    }

    let peak_db = if peak > 1e-6 { 20.0 * peak.log10() } else { -120.0 };
    let denom = (sum_ll * sum_rr).sqrt();
    let phase_correlation = if denom > 1e-9 {
        (sum_lr / denom).clamp(-1.0, 1.0) as f32
    } else {
        1.0
    };
    let mono_compatible = phase_correlation >= 0.0;

    // Spectral cutoff via up to 24 active 2048-pt Hann FFT windows evenly spaced across the file
    const WIN: usize = 2048;
    let mut avg_pow = vec![0.0_f64; WIN / 2 + 1];
    let mut used_wins = 0usize;
    if frames >= WIN {
        let hann: Vec<f32> = (0..WIN)
            .map(|i| 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / WIN as f32).cos())
            .collect();
        let max_slots = 48usize;
        let step = ((frames - WIN) / max_slots.max(1)).max(WIN / 2);
        let mut pos = 0usize;
        let (mut re, mut im) = (vec![0.0f32; WIN], vec![0.0f32; WIN]);
        while pos + WIN <= frames && used_wins < 24 {
            let mut e = 0.0f32;
            for i in 0..WIN {
                let m = 0.5 * (pcm[(pos + i) * 2] + pcm[(pos + i) * 2 + 1]);
                e += m * m;
                re[i] = m * hann[i];
                im[i] = 0.0;
            }
            if (e / WIN as f32).sqrt() > 0.005 {
                crate::audio_edit::fft(&mut re, &mut im, false);
                for k in 0..=WIN / 2 {
                    avg_pow[k] += (re[k] * re[k] + im[k] * im[k]) as f64;
                }
                used_wins += 1;
            }
            pos += step;
        }
    }

    let nyquist_khz = (sr as f32 / 2000.0).max(1.0);
    let (cutoff_khz, has_broadband_mid) = if used_wins > 0 {
        for p in &mut avg_pow {
            *p /= used_wins as f64;
        }
        let hz_per_bin = sr as f32 / WIN as f32;
        let band_db = |lo_hz: f32, hi_hz: f32| -> (f32, usize) {
            let a = ((lo_hz / hz_per_bin).ceil() as usize).clamp(1, WIN / 2);
            let b = ((hi_hz / hz_per_bin).floor() as usize).clamp(a, WIN / 2);
            let mut sum = 0.0_f64;
            let mut active = 0usize;
            for k in a..=b {
                sum += avg_pow[k];
            }
            let mean = sum / ((b - a + 1) as f64);
            let thresh = mean * 0.05;
            for k in a..=b {
                if avg_pow[k] >= thresh && avg_pow[k] > 1e-8 {
                    active += 1;
                }
            }
            let db = if mean > 1e-12 { 10.0 * mean.log10() as f32 } else { -120.0 };
            (db, active)
        };
        let (mid_db, mid_active) = band_db(1000.0, 8000.0);
        // Broadband signal spans many bins in 1..8 kHz (pure sine tones stay narrow)
        let broadband = mid_db > -70.0 && mid_active >= 24;
        let thresh_db = mid_db - 36.0;
        let mut cut = nyquist_khz.min(22.0);
        if broadband {
            let mut found = 12.0_f32;
            let mut f = (nyquist_khz.min(22.0) * 2.0).floor() / 2.0;
            while f >= 12.0 {
                let (b_db, _) = band_db((f - 0.6) * 1000.0, f * 1000.0);
                if b_db >= thresh_db {
                    found = f;
                    break;
                }
                f -= 0.5;
            }
            cut = found.min(nyquist_khz);
        }
        (cut, broadband)
    } else {
        (nyquist_khz.min(22.0), false)
    };

    let inferred_kbps = if !has_broadband_mid {
        if lossless_container { container_kbps.max(700) } else { container_kbps.max(192) }
    } else if cutoff_khz < 14.5 {
        96
    } else if cutoff_khz < 16.6 {
        128
    } else if cutoff_khz < 18.4 {
        192
    } else if cutoff_khz < 19.8 {
        256
    } else if lossless_container {
        container_kbps.max(750)
    } else {
        container_kbps.max(320)
    };

    let fake_lossless = lossless_container && sr >= 44_100 && has_broadband_mid && cutoff_khz < 18.4;
    let true_bitrate_kbps = if fake_lossless { inferred_kbps } else if lossless_container { container_kbps } else { container_kbps.min(inferred_kbps.max(128)) };

    let mut parts = Vec::new();
    if fake_lossless {
        parts.push(format!("Suspected ~{inferred_kbps} kbps transcode ({cutoff_khz:.1} kHz cutoff)"));
    } else if lossless_container {
        parts.push(format!("True lossless ({cutoff_khz:.1} kHz)"));
    } else {
        parts.push(format!("~{true_bitrate_kbps} kbps ({cutoff_khz:.1} kHz)"));
    }
    if clipping_samples > 0 {
        parts.push(format!("{clipping_samples} clipped"));
    } else {
        parts.push(format!("Peak {peak_db:+.1} dBFS"));
    }
    if !mono_compatible {
        parts.push(format!("Phase warning ({phase_correlation:+.2})"));
    } else {
        parts.push("Mono OK".to_string());
    }

    ForensicsReport {
        lossless_container,
        container_kbps,
        sample_rate: sr,
        cutoff_khz,
        true_bitrate_kbps,
        fake_lossless,
        peak_db,
        clipping_samples,
        phase_correlation,
        mono_compatible,
        summary: parts.join(" \u{00B7} "),
    }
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

    fn write_stereo_wav(path: &Path, sr: u32, pcm: &[f32]) {
        let mut bytes = Vec::new();
        let data_bytes = (pcm.len() * 2) as u32;
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&(36 + data_bytes).to_le_bytes());
        bytes.extend_from_slice(b"WAVEfmt ");
        bytes.extend_from_slice(&16u32.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&2u16.to_le_bytes());
        bytes.extend_from_slice(&sr.to_le_bytes());
        bytes.extend_from_slice(&(sr * 4).to_le_bytes());
        bytes.extend_from_slice(&4u16.to_le_bytes());
        bytes.extend_from_slice(&16u16.to_le_bytes());
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&data_bytes.to_le_bytes());
        for &s in pcm {
            let q = (s.clamp(-1.0, 1.0) * 32767.0).round() as i16;
            bytes.extend_from_slice(&q.to_le_bytes());
        }
        std::fs::write(path, bytes).unwrap();
    }

    fn broadband_pcm(sr: u32, secs: f32, max_hz: f32, amp: f32, invert_right: bool) -> Vec<f32> {
        let n = (sr as f32 * secs) as usize;
        let mut pcm = Vec::with_capacity(n * 2);
        // Deterministic Schroeder multisine spaced every 180 Hz up to max_hz so crest factor stays low without accidental clipping.
        let freqs: Vec<f32> = (1..=120).map(|k| k as f32 * 180.0).filter(|&f| f <= max_hz).collect();
        let m = freqs.len().max(1) as f32;
        let scale = amp / m.sqrt() * 0.35;
        for i in 0..n {
            let t = i as f32 / sr as f32;
            let mut s = 0.0_f32;
            for (k, &f) in freqs.iter().enumerate() {
                let phi = std::f32::consts::PI * (k as f32 * k as f32) / m;
                s += (2.0 * std::f32::consts::PI * f * t + phi).sin();
            }
            let v = s * scale;
            pcm.push(v);
            pcm.push(if invert_right { -v } else { v });
        }
        pcm
    }

    #[test]
    fn forensics_distinguishes_true_lossless_from_fake_transcode_clipping_and_phase() {
        let d = std::env::temp_dir().join(format!("crate-forensics-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();

        let full_path = d.join("true_lossless.wav");
        let full_pcm = broadband_pcm(44100, 1.0, 21000.0, 0.7, false);
        write_stereo_wav(&full_path, 44100, &full_pcm);
        let rep_full = analyze_forensics(&full_path).unwrap();
        assert!(!rep_full.fake_lossless, "full band must not flag fake: {rep_full:?}");
        assert!(rep_full.cutoff_khz >= 19.5, "cutoff {}", rep_full.cutoff_khz);
        assert!(rep_full.mono_compatible);
        assert_eq!(rep_full.clipping_samples, 0);

        let fake_path = d.join("fake_128_transcode.wav");
        let fake_pcm = broadband_pcm(44100, 1.0, 15500.0, 0.7, false);
        write_stereo_wav(&fake_path, 44100, &fake_pcm);
        let rep_fake = analyze_forensics(&fake_path).unwrap();
        assert!(rep_fake.fake_lossless, "15.5 kHz WAV must flag fake lossless: {rep_fake:?}");
        assert!(rep_fake.cutoff_khz <= 16.5, "cutoff {}", rep_fake.cutoff_khz);
        assert!(rep_fake.true_bitrate_kbps <= 192);

        let bad_pcm = broadband_pcm(44100, 0.5, 20000.0, 2.5, true);
        let rep_bad = analyze_pcm_forensics(&bad_pcm, 44100, true, 1411);
        assert!(rep_bad.clipping_samples > 0);
        assert!(!rep_bad.mono_compatible);
        assert!(rep_bad.phase_correlation < -0.9);

        let _ = std::fs::remove_dir_all(&d);
    }
}
