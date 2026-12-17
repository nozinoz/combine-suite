//! Experiments for the beat-grid placement: which onset function puts the grid where Traktor puts it?
//! (dev tool, `#[ignore]`; results in reference/parity/grid-sync-verify.md). Also keeps the old
//! placement (`old_grid`) as the baseline the new one is measured against.
#![allow(dead_code)]

use crate::grid_verify::*;
use crate::track::Timeline;

pub const HOP: usize = 32;

fn biquad(x: &mut [f64], fc: f64, sr: f64, hp: bool) {
    let w = 2.0 * std::f64::consts::PI * fc / sr;
    let (s, c) = (w.sin(), w.cos());
    let alpha = s / (2.0 * std::f64::consts::FRAC_1_SQRT_2);
    let a0 = 1.0 + alpha;
    let (b0, b1, b2) = if hp { ((1.0 + c) / 2.0 / a0, -(1.0 + c) / a0, (1.0 + c) / 2.0 / a0) } else { ((1.0 - c) / 2.0 / a0, (1.0 - c) / a0, (1.0 - c) / 2.0 / a0) };
    let (a1, a2) = (-2.0 * c / a0, (1.0 - alpha) / a0);
    let (mut x1, mut x2, mut y1, mut y2) = (0.0, 0.0, 0.0, 0.0);
    for v in x.iter_mut() {
        let y = b0 * *v + b1 * x1 + b2 * x2 - a1 * y1 - a2 * y2;
        x2 = x1;
        x1 = *v;
        y2 = y1;
        y1 = y;
        *v = y;
    }
}

/// RMS envelope of `y` every HOP frames over +-win frames.
fn env_of(y: &[f64], win: usize) -> Vec<f32> {
    let n = y.len();
    let mut p = vec![0.0f64; n + 1];
    for i in 0..n {
        p[i + 1] = p[i] + y[i] * y[i];
    }
    (0..n / HOP)
        .map(|k| {
            let c = k * HOP + HOP / 2;
            let (a, b) = (c.saturating_sub(win), (c + win).min(n));
            ((p[b] - p[a]) / (b - a) as f64).max(0.0).sqrt() as f32
        })
        .collect()
}

/// Envelopes of the bands: 0 low (< 120 Hz), 1 low (< 250), 2 mid (250-1500), 3 high (> 1500), 4 full.
pub fn bands(mono: &[f32], sr: u32, win: usize) -> Vec<Vec<f32>> {
    let srf = sr as f64;
    let x: Vec<f64> = mono.iter().map(|&v| v as f64).collect();
    let lp = |fc: f64| {
        let mut y = x.clone();
        biquad(&mut y, fc, srf, false);
        biquad(&mut y, fc, srf, false);
        y
    };
    let (l120, l250, l1500) = (lp(120.0), lp(250.0), lp(1500.0));
    let mid: Vec<f64> = l1500.iter().zip(&l250).map(|(a, b)| a - b).collect();
    let hi: Vec<f64> = x.iter().zip(&l1500).map(|(a, b)| a - b).collect();
    vec![env_of(&l120, win), env_of(&l250, win), env_of(&mid, win), env_of(&hi, win), env_of(&x, win)]
}

#[derive(Clone, Copy, Debug)]
pub enum Mode {
    Lin,
    Log,
}

/// Onset strength per hop: the rise of the envelope over +-h hops.
pub fn odf(e: &[f32], h: usize, mode: Mode) -> Vec<f32> {
    let mut s = e.to_vec();
    s.sort_by(|a, b| a.total_cmp(b));
    let eps = 0.03 * s[(s.len() as f64 * 0.95) as usize].max(1e-6);
    (0..e.len())
        .map(|i| {
            let (a, b) = (e[i.saturating_sub(h)], e[(i + h).min(e.len() - 1)]);
            match mode {
                Mode::Lin => (b - a).max(0.0),
                Mode::Log => (((b + eps) / (a + eps)).ln()).max(0.0),
            }
        })
        .collect()
}

/// Offset (in hops, with a parabolic refinement) of the comb of period `period` hops that collects the most onset strength.
pub fn comb(odf: &[f32], period: f64) -> f64 {
    let np = period.ceil() as usize;
    let mut sums = vec![0.0f64; np];
    for (o, s) in sums.iter_mut().enumerate() {
        let mut t = o as f64;
        while (t.round() as usize) < odf.len() {
            let i = t.round() as usize;
            *s += odf[i] as f64 + 0.5 * (odf.get(i + 1).copied().unwrap_or(0.0) + if i > 0 { odf[i - 1] } else { 0.0 }) as f64;
            t += period;
        }
    }
    let (bi, _) = sums.iter().enumerate().fold((0, f64::MIN), |m, (i, &v)| if v > m.1 { (i, v) } else { m });
    let (a, b, d) = (sums[(bi + np - 1) % np], sums[bi], sums[(bi + 1) % np]);
    let den = a - 2.0 * b + d;
    let frac = if den.abs() > 1e-12 { (0.5 * (a - d) / den).clamp(-0.5, 0.5) } else { 0.0 };
    bi as f64 + frac
}

pub struct Cached {
    pub idx: usize,
    pub sr: f64,
    pub bpm_t: f64,
    pub g_t_ms: f64,
    pub secs: f64,
    pub bands: Vec<Vec<f32>>,
}

pub fn load_cached(win: usize) -> Vec<Cached> {
    let dir = audio_dir().expect("HARVESTA_AUDIO");
    let items = manifest(&dir);
    parallel(&items, 10, |it| {
        let d = crate::track::decode_file(&dir.join(&it.file), Timeline::Traktor).unwrap();
        let m = mono(&d.data);
        Cached { idx: it.idx, sr: d.sr as f64, bpm_t: it.bpm, g_t_ms: it.grid_ms, secs: m.len() as f64 / d.sr as f64, bands: bands(&m, d.sr, win) }
    })
}

fn wrap(x: f64, p: f64) -> f64 {
    (x + p / 2.0).rem_euclid(p) - p / 2.0
}

/// Phase difference (ms) between the comb estimate on `odf` and Traktor's marker, at Traktor's tempo.
pub fn phase_diff(c: &Cached, o: &[f32]) -> f64 {
    let hop_s = HOP as f64 / c.sr;
    let period = 60.0 / c.bpm_t / hop_s;
    let off = comb(o, period);
    let g_est = (off * HOP as f64 + HOP as f64 / 2.0) / c.sr * 1000.0;
    wrap(g_est - c.g_t_ms, 60000.0 / c.bpm_t)
}

pub fn summarize(name: &str, d: &[f64]) {
    let mut v = d.to_vec();
    v.sort_by(|a, b| a.total_cmp(b));
    let med = v[v.len() / 2];
    let within = |lim: f64| d.iter().filter(|x| (**x - med).abs() <= lim).count();
    let raw = |lim: f64| d.iter().filter(|x| x.abs() <= lim).count();
    eprintln!("{name:<34} median {med:7.2} ms | around median within 2: {:3} 5: {:3} 10: {:3} 20: {:3} of {} | raw within 3: {:3} 5: {:3} 10: {:3}", within(2.0), within(5.0), within(10.0), within(20.0), d.len(), raw(3.0), raw(5.0), raw(10.0));
}

/// The beat grid placement the app had before autogrid.rs (low-band energy rise in 64 frame steps,
/// comb over the offset, tempo rounded to a whole number within 0.25), kept as the baseline.
pub fn old_grid(data: &[f32], sr: u32, coarse_bpm: f64) -> (f64, f64) {
    let frames = data.len() / 2;
    let a_lo = 1.0 - (-2.0 * std::f32::consts::PI * 200.0 / sr as f32).exp();
    let mut lp1 = 0.0f32;
    const FH: usize = 64;
    let (mut envf, mut acc_f) = (Vec::new(), 0.0f32);
    for i in 0..frames {
        let x = 0.5 * (data[i * 2] + data[i * 2 + 1]);
        lp1 += a_lo * (x - lp1);
        acc_f += lp1 * lp1;
        if (i + 1) % FH == 0 {
            envf.push(acc_f.sqrt());
            acc_f = 0.0;
        }
    }
    let bpm = if (coarse_bpm - coarse_bpm.round()).abs() < 0.25 { coarse_bpm.round() } else { coarse_bpm };
    let mut odf = vec![0.0f32; envf.len()];
    for i in 1..envf.len() {
        odf[i] = (envf[i] - envf[i - 1]).max(0.0);
    }
    let period = 60.0 * sr as f64 / (bpm * FH as f64);
    let (mut best_off, mut best_s) = (0usize, f32::MIN);
    for o in 0..period.ceil() as usize {
        let (mut s, mut t) = (0.0f32, o as f64);
        while (t.round() as usize) < odf.len() {
            let i = t.round() as usize;
            s += odf[i] + 0.5 * (odf.get(i + 1).copied().unwrap_or(0.0) + if i > 0 { odf[i - 1] } else { 0.0 });
            t += period;
        }
        if s > best_s {
            best_s = s;
            best_off = o;
        }
    }
    (bpm, (best_off.saturating_sub(1) * FH) as f64)
}

/// The synthetic cases of the autogrid tests, run through the old placement: they fail there.
#[test]
fn old_placement_fails_the_synthetic_cases() {
    let sr = 44100u32;
    let make = |bpm: f64, first: f64, ramp: f64| crate::autogrid::test_kicks(bpm, first, ramp, 70.0, sr);
    for (bpm, first, ramp, coarse, what) in [(127.35, 0.2371, 0.01, 127.2, "fractional tempo"), (122.0, 0.3, 0.06, 122.0, "slow sub")] {
        let d = make(bpm, first, ramp);
        let (b, g) = old_grid(&d, sr, coarse);
        let p = 60.0 / bpm;
        let err = (((g / sr as f64) - first) + p / 2.0).rem_euclid(p) - p / 2.0;
        eprintln!("old placement, {what}: bpm {b} (true {bpm}), grid {:.1} ms after the click", err * 1000.0);
        if what == "slow sub" {
            assert!(err > 0.03, "the old placement sat {:.1} ms after the click", err * 1000.0);
        } else {
            assert!((b - bpm).abs() > 0.3, "the old placement rounded {bpm} to {b}");
        }
    }
}

fn norm(v: Vec<f32>) -> Vec<f32> {
    let m = v.iter().sum::<f32>() / v.len().max(1) as f32;
    v.into_iter().map(|x| x / m.max(1e-9)).collect()
}

#[test]
#[ignore = "env: requires local benchmark track directory"]
fn exp_combinations() {
    let win: usize = std::env::var("HARVESTA_WIN").ok().and_then(|v| v.parse().ok()).unwrap_or(64);
    let cs = load_cached(win);
    eprintln!("env window +-{win} frames");
    let sum = |a: Vec<f32>, b: Vec<f32>| -> Vec<f32> { a.iter().zip(&b).map(|(x, y)| x + y).collect() };
    for (hm, hh) in [(4usize, 1usize), (8, 1), (8, 2), (6, 1), (12, 1)] {
        let d: Vec<f64> = cs.iter().map(|c| phase_diff(c, &sum(norm(odf(&c.bands[2], hm, Mode::Log)), norm(odf(&c.bands[3], hh, Mode::Lin))))).collect();
        summarize(&format!("logmid h={hm} + linhigh h={hh}"), &d);
        let d: Vec<f64> = cs.iter().map(|c| phase_diff(c, &sum(norm(odf(&c.bands[2], hm, Mode::Log)), norm(odf(&c.bands[3], hh, Mode::Log))))).collect();
        summarize(&format!("logmid h={hm} + loghigh h={hh}"), &d);
    }
    for h in [6usize, 8, 10, 12, 16] {
        let d: Vec<f64> = cs.iter().map(|c| phase_diff(c, &odf(&c.bands[2], h, Mode::Log))).collect();
        summarize(&format!("logmid h={h}"), &d);
        let d: Vec<f64> = cs.iter().map(|c| phase_diff(c, &odf(&c.bands[3], h, Mode::Log))).collect();
        summarize(&format!("loghigh h={h}"), &d);
    }
}

#[test]
#[ignore = "env: requires local benchmark track directory"]
fn exp_onset_functions() {
    let win: usize = std::env::var("HARVESTA_WIN").ok().and_then(|v| v.parse().ok()).unwrap_or(64);
    let t0 = std::time::Instant::now();
    let cs = load_cached(win);
    eprintln!("cached {} tracks in {:?}", cs.len(), t0.elapsed());
    let names = ["low<120", "low<250", "mid", "high>1.5k", "full"];
    for mode in [Mode::Lin, Mode::Log] {
        for h in [1usize, 2, 4, 8] {
            for b in 0..5 {
                let d: Vec<f64> = cs.iter().map(|c| phase_diff(c, &odf(&c.bands[b], h, mode))).collect();
                summarize(&format!("{:?} h={h} {}", mode, names[b]), &d);
            }
        }
    }
}
