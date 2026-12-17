//! Mini PC Traktor capture tools (HV-059, HV-092, HV-081; test-only, nothing ships).
//!
//! `cargo test --release capture_keys -- --ignored` writes the temporary Traktor keyboard
//! mapping that sets knobs to exact values during a capture (imported in Traktor's Controller
//! Manager, and removed again by the settings restore). Every key is Alt+Ctrl+Shift+something,
//! which Traktor's own keyboard mapping does not use.

use crate::keyboard::{Assign, Combo, Ctl, Device, Mapping, Mode, Target};
use eframe::egui::Key;

/// (key, control, target, value) of the capture mapping. Direct "set to value" rows.
pub fn capture_rows() -> Vec<(Key, Ctl, Target, f32)> {
    use Key::*;
    let a = Target::Deck(0);
    let u = Target::FxUnit(0);
    let mut v = Vec::new();
    for (k, x) in [Num1, Num2, Num3, Num4, Num5].into_iter().zip([0.0, 0.25, 0.5, 0.75, 1.0]) {
        v.push((k, Ctl::EqLow, a, x));
    }
    for (k, x) in [Q, W, E, R, T].into_iter().zip([0.0, 0.25, 0.5, 0.75, 1.0]) {
        v.push((k, Ctl::EqMid, a, x));
    }
    for (k, x) in [A, S, D, F, G].into_iter().zip([0.0, 0.25, 0.5, 0.75, 1.0]) {
        v.push((k, Ctl::EqHigh, a, x));
    }
    for (k, x) in [Z, X, C, V, B].into_iter().zip([0.0, 0.25, 0.5, 0.75, 1.0]) {
        v.push((k, Ctl::FxDryWet, u, x));
    }
    for (i, k) in [Num6, Num7, Num8, Num9, Num0, Y, U, I, O, P, H].into_iter().enumerate() {
        v.push((k, Ctl::Filter, a, i as f32 / 10.0));
    }
    for (k, x) in [J, K, L].into_iter().zip([0.0, 0.5, 1.0]) {
        v.push((k, Ctl::FxKnob(0), u, x));
    }
    for (k, x) in [F1, F2, F3].into_iter().zip([0.0, 0.5, 1.0]) {
        v.push((k, Ctl::FxKnob(1), u, x));
    }
    for (k, x) in [F4, F5, F6].into_iter().zip([0.0, 0.5, 1.0]) {
        v.push((k, Ctl::FxKnob(2), u, x));
    }
    v.push((F7, Ctl::FxOn, u, 1.0));
    v.push((F8, Ctl::FxOn, u, 0.0));
    v.push((F9, Ctl::FxUnitOn(0), a, 1.0));
    v.push((F10, Ctl::FxUnitOn(0), a, 0.0));
    v.push((F11, Ctl::Volume, a, 1.0));
    v.push((F12, Ctl::Gain, a, 0.5));
    v.push((M, Ctl::LimiterOn, Target::Global, 1.0));
    v.push((N, Ctl::LimiterOn, Target::Global, 0.0));
    v.push((Comma, Ctl::Gain, a, 1.0));
    v
}

pub fn capture_mapping() -> Mapping {
    let mut m = Mapping::empty("Harvesta capture keys (temporary)");
    m.device = Device::Keyboard;
    for (k, c, t, x) in capture_rows() {
        let mut a = Assign::new(c);
        a.key = Some(Combo { key: k, shift: true, ctrl: true, alt: true });
        a.target = t;
        a.mode = Mode::Direct;
        a.value = x;
        a.comment = format!("{} = {x}", c.name());
        m.rows.push(a);
    }
    m
}

// ---- offline analysis of the capture recordings ---------------------------------------------

/// A WAV file as mono f64 (the mean of the first two channels) and its sample rate: 16-bit PCM
/// or 32-bit float, as fxcap and the signal generator write.
pub fn read_wav(path: &std::path::Path) -> Option<(Vec<f64>, u32)> {
    let b = std::fs::read(path).ok()?;
    let u16le = |i: usize| u16::from_le_bytes([b[i], b[i + 1]]);
    let u32le = |i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
    if b.get(0..4)? != b"RIFF" || b.get(8..12)? != b"WAVE" {
        return None;
    }
    let (mut i, mut fmt, mut ch, mut sr, mut bits) = (12usize, 0u16, 0u16, 0u32, 0u16);
    while i + 8 <= b.len() {
        let id = &b[i..i + 4];
        let len = u32le(i + 4) as usize;
        let body = i + 8;
        if id == b"fmt " {
            fmt = u16le(body);
            ch = u16le(body + 2);
            sr = u32le(body + 4);
            bits = u16le(body + 14);
        } else if id == b"data" {
            let end = (body + len).min(b.len());
            let bps = bits as usize / 8;
            let frame = bps * ch as usize;
            let n = (end - body) / frame;
            let mut out = Vec::with_capacity(n);
            for f in 0..n {
                let at = |c: usize| {
                    let k = body + f * frame + c * bps;
                    match (fmt, bits) {
                        (1, 16) => i16::from_le_bytes([b[k], b[k + 1]]) as f64 / 32768.0,
                        (3, 32) | (0xFFFE, 32) => f32::from_le_bytes([b[k], b[k + 1], b[k + 2], b[k + 3]]) as f64,
                        _ => 0.0,
                    }
                };
                out.push(if ch >= 2 { 0.5 * (at(0) + at(1)) } else { at(0) });
            }
            return Some((out, sr));
        }
        i = body + len + (len & 1);
    }
    None
}

/// Welch power spectrum (Hann, 50 % overlap) of `x`: power per bin, `n` / 2 + 1 bins.
pub fn welch(x: &[f64], n: usize) -> Vec<f64> {
    let fft = rustfft::FftPlanner::new().plan_fft_forward(n);
    let w: Vec<f64> = (0..n).map(|i| 0.5 - 0.5 * (2.0 * std::f64::consts::PI * i as f64 / n as f64).cos()).collect();
    let mut acc = vec![0.0; n / 2 + 1];
    let mut segs = 0;
    let mut buf = vec![rustfft::num_complex::Complex::new(0.0, 0.0); n];
    let mut s = 0;
    while s + n <= x.len() {
        for i in 0..n {
            buf[i] = rustfft::num_complex::Complex::new(x[s + i] * w[i], 0.0);
        }
        fft.process(&mut buf);
        for (a, c) in acc.iter_mut().zip(buf.iter()) {
            *a += c.norm_sqr();
        }
        segs += 1;
        s += n / 2;
    }
    acc.iter().map(|a| a / segs.max(1) as f64).collect()
}

/// Third-octave band centres from 20 Hz to 20 kHz.
pub fn third_octaves() -> Vec<f64> {
    (0..31).map(|k| 20.0 * 2f64.powf(k as f64 / 3.0)).collect()
}

/// dB of `test` over `reference` (Welch spectra of the same length) in each third-octave band.
pub fn band_gain_db(reference: &[f64], test: &[f64], sr: u32, n: usize) -> Vec<(f64, f64)> {
    let bin = sr as f64 / n as f64;
    third_octaves()
        .into_iter()
        .filter(|&f| f * 2f64.powf(1.0 / 6.0) < sr as f64 / 2.0)
        .map(|f| {
            let (lo, hi) = (((f / 2f64.powf(1.0 / 6.0)) / bin).ceil() as usize, ((f * 2f64.powf(1.0 / 6.0)) / bin).floor() as usize);
            let (lo, hi) = (lo.max(1), hi.max(lo.max(1)));
            let r: f64 = reference[lo..=hi.min(reference.len() - 1)].iter().sum();
            let t: f64 = test[lo..=hi.min(test.len() - 1)].iter().sum();
            (f, 10.0 * (t / r.max(1e-30)).log10())
        })
        .collect()
}

/// RMS in dBFS of `x[a..b]` (seconds).
pub fn rms_db(x: &[f64], sr: u32, a: f64, b: f64) -> f64 {
    let (i, j) = (((a * sr as f64) as usize).min(x.len()), ((b * sr as f64) as usize).min(x.len()));
    let s: f64 = x[i..j].iter().map(|v| v * v).sum::<f64>() / (j - i).max(1) as f64;
    10.0 * s.max(1e-30).log10()
}

/// Times (s) where the 5 ms envelope first rises above `thresh_db` after `gap` s of quiet.
pub fn onsets(x: &[f64], sr: u32, thresh_db: f64, gap: f64) -> Vec<f64> {
    let w = (0.005 * sr as f64) as usize;
    let th = 10f64.powf(thresh_db / 10.0);
    let mut out = Vec::new();
    let mut last = -1e9;
    let mut i = 0;
    while i + w <= x.len() {
        let p: f64 = x[i..i + w].iter().map(|v| v * v).sum::<f64>() / w as f64;
        let t = i as f64 / sr as f64;
        if p > th {
            if t - last > gap {
                out.push(t);
            }
            last = t;
        }
        i += w / 2;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capture_keys_are_distinct_and_all_export() {
        let rows = capture_rows();
        let mut keys: Vec<_> = rows.iter().map(|r| r.0).collect();
        keys.sort_by_key(|k| k.name());
        keys.dedup();
        assert_eq!(keys.len(), rows.len(), "one key per row");
        let e = crate::tsi_export::export(&capture_mapping()).unwrap();
        assert!(e.left_out.is_empty(), "{:?}", e.left_out);
    }

    #[test]
    fn analysis_reads_a_known_tone_and_band() {
        let sr = 44100u32;
        let x: Vec<f64> = (0..sr as usize * 2).map(|i| 0.5 * (2.0 * std::f64::consts::PI * 1000.0 * i as f64 / sr as f64).sin()).collect();
        assert!((rms_db(&x, sr, 0.5, 1.5) - (-9.03)).abs() < 0.05);
        let half: Vec<f64> = x.iter().map(|v| v * 0.5).collect();
        let g = band_gain_db(&welch(&x, 8192), &welch(&half, 8192), sr, 8192);
        let at1k = g.iter().min_by(|a, b| (a.0 - 1000.0).abs().total_cmp(&(b.0 - 1000.0).abs())).unwrap();
        assert!((at1k.1 + 6.02).abs() < 0.01, "{at1k:?}");
        let mut b = vec![0.0; sr as usize];
        for v in b.iter_mut().skip(22050).take(2205) {
            *v = 0.3;
        }
        let o = onsets(&b, sr, -30.0, 0.2);
        assert_eq!(o.len(), 1);
        assert!((o[0] - 0.5).abs() < 0.005);
    }

    /// The generated signals read back with the levels they were made with.
    #[test]
    #[ignore = "env: reads C:\\HvCapture\\cap1114\\sig WAV fixtures"]
    fn capture_signals_read_back() {
        let dir = std::path::Path::new(r"C:\HvCapture\cap1114\sig");
        let (x, sr) = read_wav(&dir.join("limiter.wav")).unwrap();
        assert_eq!(sr, 44100);
        for (k, want) in (-24..=0).step_by(2).enumerate() {
            let got = rms_db(&x, sr, k as f64 + 0.2, k as f64 + 0.8) + 3.01;
            assert!((got - want as f64).abs() < 0.05, "step {k}: {got} vs {want}");
        }
        let (p, _) = read_wav(&dir.join("pink180.wav")).unwrap();
        assert!((rms_db(&p, sr, 0.0, 180.0) + 20.0).abs() < 0.1);
        let (b, _) = read_wav(&dir.join("bursts90.wav")).unwrap();
        let o = onsets(&b, sr, -40.0, 0.5);
        assert_eq!(o.len(), 45);
    }

    #[test]
    #[ignore = "artifact-dump: writes C:\\HvCapture\\cap1114\\capture-keys.tsi"]
    fn capture_keys_write_tsi() {
        let e = crate::tsi_export::export(&capture_mapping()).unwrap();
        let dir = std::path::Path::new(r"C:\HvCapture\cap1114");
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join("capture-keys.tsi"), &e.text).unwrap();
        let list: String = capture_rows().iter().map(|(k, c, t, x)| format!("Alt+Ctrl+Shift+{}\t{}\t{}\t{x}\n", crate::tsi_export::traktor_key(*k).unwrap(), c.name(), t.name())).collect();
        std::fs::write(dir.join("capture-keys.txt"), list).unwrap();
    }
}
