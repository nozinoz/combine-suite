//! HV-101: key detection, the in-house candidates for the bench-off (and the winner).
//!
//! A chromagram from long FFT frames spread over the whole track (the old detector looked at
//! 60 short frames of 8192 samples, with bins wider than a semitone in the bass), a tuning
//! estimate (a track tuned off 440 Hz no longer smears across two notes), and a choice of key
//! profiles. Keys are the index of `track::detect_key`: 0-11 major (C..B), 12-23 minor (Cm..Bm).

use rustfft::{FftPlanner, num_complex::Complex};

#[derive(Clone, Copy, Debug)]
pub struct KeyOpts {
    /// FFT frame length in samples (a power of two).
    pub win: usize,
    /// Frames, spread over the middle of the track.
    pub frames: usize,
    /// Estimate and correct the tuning.
    pub tuning: bool,
    /// 0 Krumhansl-Kessler, 1 Temperley, 2 the EDM-leaning profile.
    pub profile: usize,
    /// Magnitude exponent (0.5 = square root compression).
    pub power: f32,
}

impl Default for KeyOpts {
    fn default() -> Self {
        // the bench winner (HV-101): 16384 samples, plain magnitudes, the EDM profile, no tuning
        KeyOpts { win: 16384, frames: 48, tuning: false, profile: 2, power: 1.0 }
    }
}

const PROFILES: [([f64; 12], [f64; 12]); 3] = [
    (
        [6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88],
        [6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17],
    ),
    (
        [5.0, 2.0, 3.5, 2.0, 4.5, 4.0, 2.0, 4.5, 2.0, 3.5, 1.5, 4.0],
        [5.0, 2.0, 3.5, 4.5, 2.0, 4.0, 2.0, 4.5, 3.5, 2.0, 1.5, 4.0],
    ),
    (
        [7.24, 3.5, 3.58, 2.85, 5.82, 4.56, 2.45, 6.99, 3.39, 4.56, 4.07, 4.46],
        [7.00, 3.14, 4.36, 5.40, 3.67, 4.09, 3.91, 6.20, 3.63, 2.87, 5.35, 3.83],
    ),
];

/// The chroma of a track (12 values, the tuning applied) from interleaved stereo `data`.
pub fn chroma(data: &[f32], sr: u32, o: &KeyOpts) -> Option<[f64; 12]> {
    let frames = data.len() / 2;
    let n = o.win;
    if frames < n * 2 {
        return None;
    }
    let (from, to) = (frames / 20, frames - frames / 20 - n);
    let count = o.frames.min((to - from) / n).max(1);
    let step = if count > 1 { (to - from) / (count - 1) } else { 0 };
    let fft = FftPlanner::<f32>::new().plan_fft_forward(n);
    let window: Vec<f32> = (0..n).map(|i| 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / n as f32).cos()).collect();
    let (lo_bin, hi_bin) = ((55.0 * n as f32 / sr as f32) as usize, ((1760.0 * n as f32 / sr as f32) as usize).min(n / 2 - 2));
    let mut spectra: Vec<Vec<f32>> = Vec::with_capacity(count);
    let mut buf = vec![Complex::new(0.0f32, 0.0); n];
    for k in 0..count {
        let s = from + k * step;
        for i in 0..n {
            buf[i] = Complex::new(0.5 * (data[(s + i) * 2] + data[(s + i) * 2 + 1]) * window[i], 0.0);
        }
        fft.process(&mut buf);
        spectra.push((0..=hi_bin).map(|b| if b >= lo_bin { buf[b].norm().powf(o.power) } else { 0.0 }).collect());
    }
    let midi_of = |bin: f32| 69.0 + 12.0 * (bin * sr as f32 / n as f32 / 440.0).log2();
    // tuning: the offset (in semitones, -0.5..0.5) at which the spectral peaks sit on the notes
    let mut tune = 0.0f32;
    if o.tuning {
        let mut hist = [0.0f64; 20];
        for sp in &spectra {
            for b in lo_bin.max(1)..hi_bin {
                if sp[b] > sp[b - 1] && sp[b] >= sp[b + 1] && sp[b] > 0.0 {
                    // parabolic peak position
                    let (a, c, d) = (sp[b - 1], sp[b], sp[b + 1]);
                    let off = 0.5 * (a - d) / (a - 2.0 * c + d).min(-1e-9);
                    let m = midi_of(b as f32 + off.clamp(-0.5, 0.5));
                    let fr = m - m.round();
                    let slot = (((fr + 0.5) * 20.0) as usize).min(19);
                    hist[slot] += sp[b] as f64;
                }
            }
        }
        let best = (0..20).max_by(|&a, &b| hist[a].partial_cmp(&hist[b]).unwrap()).unwrap();
        tune = (best as f32 + 0.5) / 20.0 - 0.5;
    }
    let mut chroma = [0.0f64; 12];
    for sp in &spectra {
        let mut fr = [0.0f64; 12];
        for b in lo_bin.max(1)..=hi_bin {
            let m = midi_of(b as f32) - tune;
            let r = m.round();
            let dist = (m - r).abs(); // 0 on a note, 0.5 halfway
            let w = (std::f32::consts::PI * dist).cos().max(0.0); // 1 on the note, 0 between
            fr[(r as i64).rem_euclid(12) as usize] += (sp[b] * w) as f64;
        }
        let tot: f64 = fr.iter().sum();
        if tot > 1e-12 {
            for c in 0..12 {
                chroma[c] += fr[c] / tot;
            }
        }
    }
    (chroma.iter().sum::<f64>() > 1e-9).then_some(chroma)
}

/// The best-matching key for a chroma and a profile set; also the correlation.
pub fn pick(chroma: &[f64; 12], profile: usize) -> (u8, f64) {
    let (maj, min) = &PROFILES[profile.min(2)];
    let corr = |prof: &[f64; 12], root: usize| -> f64 {
        let mx = chroma.iter().sum::<f64>() / 12.0;
        let my = prof.iter().sum::<f64>() / 12.0;
        let (mut sxy, mut sxx, mut syy) = (0.0, 0.0, 0.0);
        for i in 0..12 {
            let x = chroma[(i + root) % 12] - mx;
            let y = prof[i] - my;
            sxy += x * y;
            sxx += x * x;
            syy += y * y;
        }
        sxy / (sxx * syy).sqrt().max(1e-12)
    };
    let mut best = (0u8, f64::MIN);
    for root in 0..12 {
        let a = corr(maj, root);
        if a > best.1 {
            best = (root as u8, a);
        }
        let b = corr(min, root);
        if b > best.1 {
            best = (12 + root as u8, b);
        }
    }
    best
}

pub fn detect(data: &[f32], sr: u32, o: &KeyOpts) -> Option<u8> {
    chroma(data, sr, o).map(|c| pick(&c, o.profile).0)
}

/// MIREX weighted score of `got` against `want`: same key 1, a fifth apart 0.5, relative major or
/// minor 0.3, parallel 0.2, else 0.
pub fn mirex(got: u8, want: u8) -> f64 {
    if got == want {
        return 1.0;
    }
    let (gm, wm) = (got >= 12, want >= 12);
    let (gr, wr) = ((got % 12) as i32, (want % 12) as i32);
    if gm == wm && (gr - wr).rem_euclid(12) == 7 || gm == wm && (wr - gr).rem_euclid(12) == 7 {
        0.5
    } else if !gm && wm && gr == (wr + 3) % 12 || gm && !wm && wr == (gr + 3) % 12 {
        0.3
    } else if gr == wr && gm != wm {
        0.2
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A key's chord progression as stereo audio at `sr`, tuned `cents` off.
    fn tonic_triad(root: usize, minor: bool, sr: u32, cents: f32, secs: f32) -> Vec<f32> {
        let third = if minor { 3 } else { 4 };
        let mut v = vec![0.0f32; (sr as f32 * secs) as usize * 2];
        for (k, semis) in [0, third, 7, 12].iter().enumerate() {
            let m = 48.0 + root as f32 + *semis as f32 + cents / 100.0;
            let f = 440.0 * 2f32.powf((m - 69.0) / 12.0);
            let a = [1.0, 0.6, 0.4, 0.9][k];
            for h in 1..4 {
                for i in 0..v.len() / 2 {
                    let s = a / h as f32 * (2.0 * std::f32::consts::PI * f * h as f32 * i as f32 / sr as f32).sin();
                    v[2 * i] += s * 0.1;
                    v[2 * i + 1] += s * 0.1;
                }
            }
        }
        v
    }

    #[test]
    fn it_names_the_key_of_a_chord_even_when_tuned_off() {
        for (root, minor) in [(0, false), (9, true), (6, false), (3, true)] {
            for cents in [0.0, 35.0, -40.0] {
                let d = tonic_triad(root, minor, 44100, cents, 12.0);
                let o = KeyOpts { win: 8192, frames: 12, tuning: true, profile: 1, power: 0.5 };
                let k = detect(&d, 44100, &o).unwrap();
                assert_eq!(k, root as u8 + if minor { 12 } else { 0 }, "root {root} minor {minor} at {cents} cents");
            }
        }
    }

    /// File name -> (Traktor's MUSICAL_KEY, TEMPO BPM) from a collection.nml (read only).
    pub(super) fn nml_refs(path: &str) -> std::collections::HashMap<String, (Option<u8>, Option<f64>)> {
        let text = String::from_utf8_lossy(&std::fs::read(path).unwrap()).to_string();
        let attr = |s: &str, tag: &str, name: &str| -> Option<String> {
            let i = s.find(&format!("<{tag} "))?;
            let rest = &s[i..s[i..].find('>').map_or(s.len(), |e| i + e)];
            let k = rest.find(&format!(" {name}=\""))? + name.len() + 3;
            Some(rest[k..k + rest[k..].find('"')?].to_string())
        };
        let mut m = std::collections::HashMap::new();
        for e in text.split("<ENTRY ").skip(1) {
            let e = e.split("</ENTRY>").next().unwrap_or(e);
            let Some(file) = attr(e, "LOCATION", "FILE") else { continue };
            let key = attr(e, "MUSICAL_KEY", "VALUE").and_then(|v| v.parse::<u8>().ok());
            let bpm = attr(e, "TEMPO", "BPM").and_then(|v| v.parse::<f64>().ok());
            m.insert(file, (key, bpm));
        }
        m
    }

    /// The HV-101 bench: `KEYBENCH_DIR` = a folder of songs (searched below it), `KEYBENCH_OUT` =
    /// where the per-track table goes. Reference = the key the file's own tag says (read only,
    /// nothing written). Run: cargo test --release keydetect::tests::key_bench -- --ignored --nocapture
    #[test]
    #[ignore = "env: requires KEYBENCH_DIR"]
    fn key_bench() {
        let dir = std::env::var("KEYBENCH_DIR").expect("KEYBENCH_DIR");
        let mut files = Vec::new();
        let mut stack = vec![std::path::PathBuf::from(dir)];
        while let Some(d) = stack.pop() {
            for e in std::fs::read_dir(&d).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    stack.push(p);
                } else if matches!(p.extension().and_then(|x| x.to_str()).map(|x| x.to_ascii_lowercase()).as_deref(), Some("mp3" | "flac" | "wav" | "m4a" | "aiff")) {
                    files.push(p);
                }
            }
        }
        files.sort();
        let nml = std::env::var("KEYBENCH_NML").ok().map(|p| nml_refs(&p));
        if let Some(m) = &nml {
            eprintln!("{} NML entries", m.len());
        }
        let mut names: Vec<String> = Vec::new();
        let mut cands: Vec<(&str, Option<KeyOpts>)> = vec![("current", None)];
        for win in [8192usize, 16384, 32768] {
            for power in [1.0f32, 0.75] {
                for profile in 0..3usize {
                    for tuning in [false, true] {
                        names.push(format!("w{win} p{power} prof{profile} tune{}", tuning as u8));
                        cands.push(("", Some(KeyOpts { win, frames: 48, tuning, profile, power })));
                    }
                }
            }
        }
        let cands: Vec<(&str, Option<KeyOpts>)> = cands.into_iter().enumerate().map(|(i, c)| if i == 0 { c } else { (Box::leak(names[i - 1].clone().into_boxed_str()) as &str, c.1) }).collect();
        let mut score = vec![(0usize, 0.0f64, 0usize, 0.0f64); cands.len()]; // exact, mirex, n, seconds
        let mut table = String::from("file	tag	");
        for c in &cands {
            table.push_str(c.0);
            table.push_str("	");
        }
        table.push_str("
");
        for f in &files {
            let name = f.file_name().unwrap().to_string_lossy().to_string();
            let tag = match &nml {
                Some(m) => m.get(&name).and_then(|r| r.0),
                None => crate::tags::read(f).key_text.as_deref().and_then(crate::track::parse_key),
            };
            let Some(want) = tag else { continue };
            let Ok(dec) = crate::track::decode_file(f, crate::track::Timeline::Gapless) else { continue };
            let mut row = format!("{}	{}	", f.file_name().unwrap().to_string_lossy(), want);
            for (i, (_, o)) in cands.iter().enumerate() {
                let t = std::time::Instant::now();
                let got = match o {
                    None => crate::track::detect_key_goertzel(&dec.data, dec.sr),
                    Some(o) => detect(&dec.data, dec.sr, o),
                };
                score[i].3 += t.elapsed().as_secs_f64();
                score[i].2 += 1;
                if let Some(g) = got {
                    score[i].0 += (g == want) as usize;
                    score[i].1 += mirex(g, want);
                }
                row.push_str(&format!("{}	", got.map_or(-1, |g| g as i32)));
            }
            table.push_str(&row);
            table.push_str("
");
        }
        for (i, c) in cands.iter().enumerate() {
            let n = score[i].2.max(1) as f64;
            eprintln!("{:28} exact {:5.1} %  mirex {:5.3}  {:6.0} ms/track  (n={})", c.0, 100.0 * score[i].0 as f64 / n, score[i].1 / n, 1000.0 * score[i].3 / n, score[i].2);
        }
        if let Ok(out) = std::env::var("KEYBENCH_OUT") {
            std::fs::write(out, table).unwrap();
        }
    }

    /// The HV-102 bench: our tempo against Traktor's BPM from the NML (`KEYBENCH_DIR`,
    /// `KEYBENCH_NML`), as it is and with Traktor's fold. Run: cargo test --release
    /// keydetect::tests::tempo_bench -- --ignored --nocapture
    #[test]
    #[ignore = "env: requires KEYBENCH_NML"]
    fn tempo_bench() {
        let nml = nml_refs(&std::env::var("KEYBENCH_NML").expect("KEYBENCH_NML"));
        let dir = std::env::var("KEYBENCH_DIR").expect("KEYBENCH_DIR");
        let mut files: Vec<_> = std::fs::read_dir(dir).unwrap().flatten().map(|e| e.path()).filter(|p| p.is_file()).collect();
        files.sort();
        // Traktor's fold: halve above 200, then into 110-220 by octaves
        let fold = |mut b: f64| {
            while b > 200.0 {
                b /= 2.0;
            }
            while b < 110.0 {
                b *= 2.0;
            }
            b
        };
        let (mut n, mut exact, mut within, mut fold_exact, mut fold_within, mut t) = (0, 0, 0, 0, 0, 0.0f64);
        let mut misses = Vec::new();
        for f in &files {
            let name = f.file_name().unwrap().to_string_lossy().to_string();
            let Some(want) = nml.get(&name).and_then(|r| r.1) else { continue };
            let Ok(dec) = crate::track::decode_file(f, crate::track::Timeline::Gapless) else { continue };
            let t0 = std::time::Instant::now();
            let tr = crate::track::analyse(name.clone(), String::new(), dec.sr, dec.data);
            t += t0.elapsed().as_secs_f64();
            let got = tr.bpm;
            n += 1;
            exact += ((got - want).abs() < 0.05) as usize;
            within += ((got - want).abs() < 0.5) as usize;
            let fg = fold(got);
            fold_exact += ((fg - fold(want)).abs() < 0.05) as usize;
            fold_within += ((fg - fold(want)).abs() < 0.5) as usize;
            if (got - want).abs() >= 0.5 {
                misses.push(format!("{name}: ours {got:.3} Traktor {want:.3} ratio {:.4}", got / want));
            }
        }
        eprintln!("tempo bench, {n} tracks: within 0.05 BPM {exact}, within 0.5 BPM {within}; after folding both into 110-220: {fold_exact} / {fold_within}; analysis {:.1} s per track (whole analysis)", t / n.max(1) as f64);
        for m in misses {
            eprintln!("miss  {m}");
        }
    }

    #[test]
    fn the_default_detector_names_the_key_of_a_chord() {
        for (root, minor) in [(0, false), (9, true), (6, false), (3, true), (11, false)] {
            let d = tonic_triad(root, minor, 44100, 0.0, 20.0);
            assert_eq!(crate::track::detect_key(&d, 44100), Some(root as u8 + if minor { 12 } else { 0 }), "root {root} minor {minor}");
        }
    }

    #[test]
    fn the_mirex_score_ranks_the_near_misses() {
        assert_eq!(mirex(0, 0), 1.0);
        assert_eq!(mirex(7, 0), 0.5); // G major against C major: a fifth
        assert_eq!(mirex(5, 0), 0.5);
        assert_eq!(mirex(21, 0), 0.3); // A minor against C major: relative
        assert_eq!(mirex(0, 21), 0.3);
        assert_eq!(mirex(12, 0), 0.2); // C minor against C major: parallel
        assert_eq!(mirex(1, 0), 0.0);
    }
}
