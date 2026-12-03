//! HV-101: the key detector Harvesta ships (the bench winner, "hybrid"): our own front end into the
//! 72-band chromagram and octave-weighted key profiles of KeyFinder (libKeyFinder, Ibrahim Sha'ath,
//! GPL-3.0-or-later; the constants and the kernel and classifier formulas follow its source).
//!
//! Method: the track is averaged to mono and every 10th-ish sample group is averaged into one (a cheap
//! decimation to about 4410 Hz), 96 frames of 16384 samples are taken over the middle of the track,
//! Blackman-windowed and run through an FFT; each of 72 bands (six octaves from C1) sums the FFT
//! bins under a Hann-shaped kernel one stretched semitone wide; the 96 frames are averaged; the key is the
//! best cosine similarity against 24 octave-weighted profiles. Keys are Traktor's 0-23 index (0-11 major
//! C..B, 12-23 minor C..B).
//!
//! Measured with 96 frames: against Traktor's keys on 105 Carbon tracks 75.2 % exact (the Goertzel detector it replaces
//! 50.5 %, the previous FFT one 70.5 %); against the files' key tags on 107 others 75.7 %, and on 182 further tracks not used for tuning 74.2 % (the previous FFT one 66.5 %). About 38 ms a
//! track on the mini PC. `track::detect_key` uses it unless `HARVESTA_KEY_DETECTOR=inhouse` is set, and
//! falls back to the earlier detector for a track too short for it.

use rustfft::{FftPlanner, num_complex::Complex};

const SEMITONES: usize = 12;
const OCTAVES: usize = 6;
const BANDS: usize = SEMITONES * OCTAVES;
const FRAME: usize = 16384;
const FRAMES: usize = 96;
/// The band kernel's width as a share of a semitone.
const STRETCH: f64 = 0.8;
/// The frequency of the first band (C1).
const C1: f64 = 32.7031956625748;
/// The rate the decimation aims for.
const TARGET_RATE: f64 = 4410.0;

const MAJOR: [f64; 12] = [7.23900502618145, 3.50351166725159, 3.58445177536649, 2.84511816478676, 5.8189889211855, 4.55865057415321, 2.44778850545507, 6.9947319214683, 3.39106613673505, 4.55614256655143, 4.07392666663524, 4.45932757378887];
const MINOR: [f64; 12] = [7.00255045060284, 3.14360279015997, 4.3590431971496, 5.40418120718934, 3.67234420879306, 4.08971184917798, 3.90791435991554, 6.19960288562316, 3.63424625625277, 2.87241191079876, 5.35467999794543, 3.83242038595048];
const OCTAVE_WEIGHTS: [f64; 6] = [0.3999726755, 0.556344252483006, 0.524966363451435, 0.608475483842777, 0.5989811568, 0.49072435317961];

fn band_freq(b: usize) -> f64 {
    C1 * 2f64.powf(b as f64 / 12.0)
}

/// The key of interleaved stereo `data` at `sr`, or None for a track too short or silent.
pub fn detect(data: &[f32], sr: u32) -> Option<u8> {
    classify(&chroma_of(data, sr)?)
}

/// The 72-band chroma of a whole clip (None for a clip under 2 frames or a rate too low).
fn chroma_of(data: &[f32], sr: u32) -> Option<[f64; BANDS]> {
    let decim = ((sr as f64 / TARGET_RATE).round() as usize).max(1);
    let rate = sr as f64 / decim as f64;
    if band_freq(BANDS - 1) * 1.05 > rate / 2.0 {
        return None; // a rate too low for the top band
    }
    let total = data.len() / 2 / decim;
    let n = FRAME;
    if total < n * 2 {
        return None;
    }
    // the kernel: for each band the FFT bins under a Hann-shaped window, normalised and scaled by the band's frequency
    let q = STRETCH * (2f64.powf(1.0 / 12.0) - 1.0);
    let mut kernel: Vec<(usize, Vec<f64>)> = Vec::with_capacity(BANDS);
    for b in 0..BANDS {
        let centre = band_freq(b) * n as f64 / rate;
        let width = centre * q;
        let begin = centre - width / 2.0;
        let end = begin + width;
        let first = begin.ceil() as usize;
        let (mut w, mut sum, mut bin) = (Vec::new(), 0.0, first);
        while bin as f64 <= end.floor() && bin < n / 2 {
            let c = 1.0 - (2.0 * std::f64::consts::PI * (bin as f64 - begin) / width).cos();
            sum += c;
            w.push(c);
            bin += 1;
        }
        if sum > 0.0 {
            for x in w.iter_mut() {
                *x = *x / sum * band_freq(b);
            }
        }
        kernel.push((first, w));
    }
    let win: Vec<f64> = (0..n)
        .map(|i| {
            let (x, nn) = (i as f64, (n - 1) as f64);
            0.42 - 0.5 * (2.0 * std::f64::consts::PI * x / nn).cos() + 0.08 * (4.0 * std::f64::consts::PI * x / nn).cos()
        })
        .collect();
    let (from, to) = (total / 20, total - total / 20 - n);
    let count = FRAMES.min((to - from) / (n / 2)).max(1);
    let step = if count > 1 { (to - from) / (count - 1) } else { 0 };
    let fft = FftPlanner::<f64>::new().plan_fft_forward(n);
    let mut buf = vec![Complex::new(0.0, 0.0); n];
    let mut chroma = [0.0f64; BANDS];
    for k in 0..count {
        let s = from + k * step;
        for i in 0..n {
            let at = (s + i) * decim * 2;
            let mut v = 0.0;
            for d in 0..decim {
                v += 0.5 * (data[at + 2 * d] + data[at + 2 * d + 1]) as f64;
            }
            buf[i] = Complex::new(v / decim as f64 * win[i], 0.0);
        }
        fft.process(&mut buf);
        for (b, (first, w)) in kernel.iter().enumerate() {
            let mut sum = 0.0;
            for (j, wj) in w.iter().enumerate() {
                sum += buf[first + j].norm() * wj;
            }
            chroma[b] += sum / count as f64;
        }
    }
    Some(chroma)
}

/// The best of the 24 octave-weighted key profiles (cosine similarity) for a 72-band chroma.
fn classify(chroma: &[f64; BANDS]) -> Option<u8> {
    let in_norm: f64 = chroma.iter().map(|v| v * v).sum();
    if in_norm <= 0.0 || !in_norm.is_finite() {
        return None;
    }
    let mut best = (0.0f64, None);
    for i in 0..SEMITONES {
        for (minor, prof) in [(false, &MAJOR), (true, &MINOR)] {
            let (mut dot, mut pn) = (0.0, 0.0);
            for o in 0..OCTAVES {
                for k in 0..SEMITONES {
                    // band o*12 + k is pitch class C + k; the profile's tonic sits on pitch class A + i
                    let tonic = ((9 + i) % 12) as i64;
                    let p = prof[((k as i64 - tonic).rem_euclid(12)) as usize] * OCTAVE_WEIGHTS[o];
                    dot += chroma[o * SEMITONES + k] * p;
                    pn += p * p;
                }
            }
            let score = dot / (pn.sqrt() * in_norm.sqrt());
            if score > best.0 {
                let pc = ((9 + i) % 12) as u8;
                best = (score, Some(if minor { 12 + pc } else { pc }));
            }
        }
    }
    best.1
}

/// The best and second-best (other key) cosine score of the 24 octave-weighted key profiles, with the best key
/// (HV-190 key bench: the same sums as `classify`).
fn classify_scored(chroma: &[f64; BANDS]) -> Option<(u8, f64, f64)> {
    let in_norm: f64 = chroma.iter().map(|v| v * v).sum();
    if in_norm <= 0.0 || !in_norm.is_finite() {
        return None;
    }
    let mut all: Vec<(f64, u8)> = Vec::with_capacity(24);
    for i in 0..SEMITONES {
        for (minor, prof) in [(false, &MAJOR), (true, &MINOR)] {
            let (mut dot, mut pn) = (0.0, 0.0);
            for o in 0..OCTAVES {
                for k in 0..SEMITONES {
                    let tonic = ((9 + i) % 12) as i64;
                    let p = prof[((k as i64 - tonic).rem_euclid(12)) as usize] * OCTAVE_WEIGHTS[o];
                    dot += chroma[o * SEMITONES + k] * p;
                    pn += p * p;
                }
            }
            let pc = ((9 + i) % 12) as u8;
            all.push((dot / (pn.sqrt() * in_norm.sqrt()), if minor { 12 + pc } else { pc }));
        }
    }
    all.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    Some((all[0].1, all[0].0, all[1].0))
}

/// A loop's key with a confidence, or None: shown only when the best score is at least `LOOP_KEY_FLOOR`, it leads the second best by
/// `LOOP_KEY_MARGIN`, and the loop is at least `LOOP_KEY_MIN_SECONDS` long (the loop key bench of 23 Nov: at these settings a shown key
/// agrees with the song's key about 94 % of the time; shorter loops get no key, never a repeated or smaller-frame guess).
pub fn detect_loop_key(data: &[f32], sr: u32) -> Option<(u8, f64)> {
    if sr == 0 || (data.len() / 2) as f64 / (sr as f64) < LOOP_KEY_MIN_SECONDS {
        return None;
    }
    let (key, best, second) = classify_scored(&chroma_of(data, sr)?)?;
    (best >= LOOP_KEY_FLOOR && best - second >= LOOP_KEY_MARGIN).then_some((key, best))
}
pub const LOOP_KEY_FLOOR: f64 = 0.60;
pub const LOOP_KEY_MARGIN: f64 = 0.02;
pub const LOOP_KEY_MIN_SECONDS: f64 = 12.0;

#[cfg(test)]
mod tests {
    use super::*;

    /// A chord's notes with a few harmonics as stereo audio.
    fn triad(root: usize, minor: bool, sr: u32, secs: f32) -> Vec<f32> {
        let third = if minor { 3 } else { 4 };
        let mut v = vec![0.0f32; (sr as f32 * secs) as usize * 2];
        for (k, semis) in [0, third, 7, 12].iter().enumerate() {
            let f = 440.0 * 2f32.powf((48.0 + root as f32 + *semis as f32 - 69.0) / 12.0);
            let a = [1.0, 0.6, 0.4, 0.9][k];
            for h in 1..4 {
                for i in 0..v.len() / 2 {
                    let s = a / h as f32 * (2.0 * std::f32::consts::PI * f * h as f32 * i as f32 / sr as f32).sin() * 0.1;
                    v[2 * i] += s;
                    v[2 * i + 1] += s;
                }
            }
        }
        v
    }

    #[test]
    fn it_names_the_key_of_a_chord_at_the_usual_sample_rates() {
        for sr in [44100u32, 48000, 22050] {
            for (root, minor) in [(0, false), (9, true), (6, false), (3, true), (11, false)] {
                let d = triad(root, minor, sr, 30.0);
                assert_eq!(detect(&d, sr), Some(root as u8 + if minor { 12 } else { 0 }), "{sr} Hz, root {root}, minor {minor}");
            }
        }
    }

    /// A I-IV-V-I (or i-iv-V-i) progression of triads over a held tonic, three harmonics each.
    fn progression(root: usize, minor: bool, sr: u32) -> Vec<f32> {
        let third = if minor { 3 } else { 4 };
        // (chord root offset, its third) for I, IV, V, I; the V of a minor key is major
        let chords = [(0usize, third), (5, third), (7, 4), (0, third)];
        let secs_each = 8.0f32;
        let n = (sr as f32 * secs_each) as usize;
        let mut v = vec![0.0f32; n * chords.len() * 2];
        let mut add = |from: usize, len: usize, midi: f32, amp: f32| {
            let f = 440.0 * 2f32.powf((midi - 69.0) / 12.0);
            for h in 1..4 {
                for i in 0..len {
                    let s = amp / h as f32 * (2.0 * std::f32::consts::PI * f * h as f32 * i as f32 / sr as f32).sin();
                    v[2 * (from + i)] += s;
                    v[2 * (from + i) + 1] += s;
                }
            }
        };
        let total = n * chords.len();
        add(0, total, 36.0 + root as f32, 0.08); // the held tonic, two octaves down
        for (k, (r, t)) in chords.iter().enumerate() {
            for semis in [0usize, *t, 7] {
                add(k * n, n, 48.0 + (root + r + semis) as f32, 0.05);
            }
        }
        v
    }

    #[test]
    fn a_clear_progression_is_named_exactly_by_the_hybrid_and_by_the_earlier_detector() {
        // a regression in either detector fails here, where the demo test only asks for the key or its relative
        for (root, minor, name) in [(2usize, false, "D major"), (6, true, "F# minor"), (9, false, "A major"), (4, true, "E minor")] {
            let d = progression(root, minor, 44100);
            let want = root as u8 + if minor { 12 } else { 0 };
            assert_eq!(detect(&d, 44100), Some(want), "hybrid: {name}");
            assert_eq!(crate::keydetect::detect(&d, 44100, &crate::keydetect::KeyOpts::default()), Some(want), "earlier detector: {name}");
        }
    }

    #[test]
    fn a_track_too_short_or_silent_has_no_key_here() {
        assert_eq!(detect(&vec![0.0f32; 2 * 44100], 44100), None, "two seconds");
        assert_eq!(detect(&vec![0.0f32; 2 * 44100 * 40], 44100), None, "silence");
        assert_eq!(detect(&[], 44100), None);
    }

    #[test]
    fn a_track_is_scored_the_same_whatever_its_loudness() {
        let d = triad(2, false, 44100, 20.0);
        let quiet: Vec<f32> = d.iter().map(|v| v * 0.01).collect();
        assert_eq!(detect(&d, 44100), detect(&quiet, 44100));
    }

    #[test]
    fn the_default_detector_is_this_one_and_the_old_one_stays_behind_a_selector() {
        let d = triad(7, true, 44100, 30.0);
        assert_eq!(crate::track::detect_key(&d, 44100), Some(19));
        assert_eq!(crate::keydetect::detect(&d, 44100, &crate::keydetect::KeyOpts::default()), Some(19), "the earlier FFT detector gets this one too");
        // short of the hybrid's two frames (about 7.4 s), the earlier detector answers
        let short = triad(7, true, 44100, 6.0);
        assert_eq!(detect(&short, 44100), None);
        assert_eq!(crate::track::detect_key(&short, 44100), crate::keydetect::detect(&short, 44100, &crate::keydetect::KeyOpts::default()));
    }
}
