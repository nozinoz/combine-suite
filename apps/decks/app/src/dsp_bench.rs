//! HV-092 bench-off: `orig_dsp.rs` against `clean_dsp.rs`, both measured only from the outside.
//!
//! Each block is driven through its public interface with impulses, sines, noise and steps, the
//! way the engine drives it, and the output is measured. `clean_dsp`'s parameters are fitted to
//! those measurements; nothing is read from `orig_dsp`'s internals. Test-only.

use crate::clean_dsp as cd;
use crate::orig_dsp as od;

pub const SR: f64 = 44100.0;

/// Log-spaced frequencies, 20 Hz to 20 kHz.
pub fn freqs(n: usize) -> Vec<f64> {
    (0..n).map(|i| 20.0 * 1000f64.powf(i as f64 / (n - 1) as f64)).collect()
}

/// |DFT| of an impulse response at `f`, in dB.
pub fn ir_db(ir: &[f64], f: f64) -> f64 {
    let w = 2.0 * std::f64::consts::PI * f / SR;
    let (mut re, mut im) = (0.0, 0.0);
    let (c, s) = (w.cos(), w.sin());
    let (mut cr, mut ci) = (1.0f64, 0.0f64);
    for &v in ir {
        re += v * cr;
        im -= v * ci;
        let t = cr * c - ci * s;
        ci = cr * s + ci * c;
        cr = t;
    }
    10.0 * (re * re + im * im).max(1e-30).log10()
}

// ---- orig, driven as the engine drives it ----------------------------------------------------------

/// Orig Classic EQ: knobs low, mid, high (0..1). Returns `n` samples of the left output for `x`.
pub fn orig_eq_run(knobs: [f64; 3], x: &[f64], settle: usize) -> Vec<f64> {
    let mut e = od::ClassicEq::default();
    let (c1, c2) = (od::EQ_STAGE1_K / SR as f32, od::EQ_STAGE2_K / SR as f32);
    e.set([knobs[2] as f32, knobs[1] as f32, knobs[0] as f32], [false; 3]);
    for _ in 0..settle {
        e.frame();
        e.tick(0, 0.0, c1, c2);
        e.tick(1, 0.0, c1, c2);
    }
    x.iter()
        .map(|&v| {
            e.frame();
            let y = e.tick(0, v as f32, c1, c2);
            e.tick(1, v as f32, c1, c2);
            y as f64
        })
        .collect()
}

pub fn impulse(n: usize, a: f64) -> Vec<f64> {
    let mut v = vec![0.0; n];
    v[0] = a;
    v
}

pub fn orig_filter_run(knob: f64, x: &[f64]) -> Vec<f64> {
    let c = od::zfilter_coef(knob as f32, SR as f32);
    let mut f = od::ZFilter::default();
    x.iter()
        .map(|&v| match &c {
            Some(c) => {
                let y = f.tick(0, v as f32, c);
                f.tick(1, v as f32, c);
                y as f64
            }
            None => v,
        })
        .collect()
}

pub fn orig_limiter_run(x: &[f64]) -> Vec<f64> {
    let mut l = od::OrigLimiter::new(SR as f32);
    x.iter().map(|&v| l.tick([v as f32, v as f32])[0] as f64).collect()
}

pub fn clean_limiter_run(p: cd::LimiterParams, x: &[f64]) -> Vec<f64> {
    let mut l = cd::Limiter::new(SR, p);
    x.iter().map(|&v| l.process(v, v).0).collect()
}

fn sine(n: usize, f: f64, a: f64) -> Vec<f64> {
    (0..n).map(|i| a * (2.0 * std::f64::consts::PI * f * i as f64 / SR).sin()).collect()
}

fn peak(x: &[f64]) -> f64 {
    x.iter().fold(0.0f64, |m, v| m.max(v.abs()))
}

#[test]
#[ignore]
fn survey_orig() {
    let fs = [20.0, 50.0, 100.0, 200.0, 400.0, 800.0, 1600.0, 3200.0, 6400.0, 10000.0, 16000.0, 20000.0];
    let head = fs.iter().map(|f| format!("{:>7}", f)).collect::<String>();
    println!("EQ band knob | {head}");
    for b in 0..3 {
        for &k in &[0.0, 0.1, 0.25, 0.4, 0.5, 0.6, 0.75, 0.9, 1.0] {
            let mut kn = [0.5; 3];
            kn[b] = k;
            let ir = orig_eq_run(kn, &impulse(16384, 1.0), 2048);
            let row = fs.iter().map(|&f| format!("{:>7.2}", ir_db(&ir, f))).collect::<String>();
            println!("EQ {b} {k:.2} | {row}");
        }
    }
    for &k in &[0.0, 0.1, 0.25, 0.4, 0.45, 0.47, 0.49, 0.5, 0.51, 0.53, 0.55, 0.6, 0.75, 0.9, 1.0] {
        let ir = orig_filter_run(k, &impulse(16384, 0.01));
        let ir: Vec<f64> = ir.iter().map(|v| v * 100.0).collect();
        let ir2 = orig_filter_run(k, &impulse(16384, 0.5));
        let ir2: Vec<f64> = ir2.iter().map(|v| v * 2.0).collect();
        let row = fs.iter().map(|&f| format!("{:>7.2}", ir_db(&ir, f))).collect::<String>();
        let nl = fs.iter().map(|&f| (ir_db(&ir, f) - ir_db(&ir2, f)).abs()).fold(0.0, f64::max);
        println!("F {k:.2} | {row} | nonlin {nl:.3}");
    }
    let dw = (0..=20).map(|i| od::dry_wet(i as f32 / 20.0)).map(|(d, w)| format!("{:.3}/{:.3} ", d, w)).collect::<String>();
    println!("DW {dw}");
    for &a_db in &[-12.0, -6.0, -3.0, 0.0, 1.0, 3.0, 6.0, 12.0, 20.0] {
        let a = 10f64.powf(a_db / 20.0);
        let y = orig_limiter_run(&sine(44100, 997.0, a));
        println!("LIM in {a_db:+} dB -> out peak {:.3} dB", 20.0 * peak(&y[22050..]).log10());
    }
    // step: 0.25 -> 2.0 at 0.1 s -> 0.25 at 0.3 s, 997 Hz; gain = out/in envelope per ms
    let n = 44100;
    let x: Vec<f64> = (0..n)
        .map(|i| {
            let a = if (4410..13230).contains(&i) { 2.0 } else { 0.25 };
            a * (2.0 * std::f64::consts::PI * 997.0 * i as f64 / SR).sin()
        })
        .collect();
    let y = orig_limiter_run(&x);
    let env = |v: &[f64], i: usize| peak(&v[i.saturating_sub(22)..(i + 22).min(v.len())]);
    for &ms in &[99.0, 100.0, 100.3, 100.7, 101.0, 101.5, 102.0, 105.0, 120.0, 299.0, 301.0, 305.0, 320.0, 350.0, 400.0, 500.0, 700.0, 900.0] {
        let i = (ms * 44.1) as usize;
        println!("LIM step t {ms} ms: out env {:.4}  in env {:.4}", env(&y, i), env(&x, i));
    }
    let ir = orig_limiter_run(&impulse(4096, 0.1));
    let d = ir.iter().position(|v| v.abs() > 0.05).unwrap_or(9999);
    println!("LIM delay {d} samples; peak overshoot in step {:.4}", peak(&y));
}

// ---- fitting ------------------------------------------------------------------------------------

/// Nelder-Mead minimiser (textbook), with restarts.
pub fn nelder_mead(f: &dyn Fn(&[f64]) -> f64, x0: &[f64], step: &[f64], iters: usize) -> (Vec<f64>, f64) {
    let n = x0.len();
    let mut best = (x0.to_vec(), f(x0));
    for _restart in 0..4 {
        let mut s: Vec<(Vec<f64>, f64)> = vec![best.clone()];
        for i in 0..n {
            let mut x = best.0.clone();
            x[i] += step[i];
            let v = f(&x);
            s.push((x, v));
        }
        for _ in 0..iters {
            s.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
            let c: Vec<f64> = (0..n).map(|j| s[..n].iter().map(|p| p.0[j]).sum::<f64>() / n as f64).collect();
            let at = |t: f64| -> Vec<f64> { (0..n).map(|j| c[j] + t * (s[n].0[j] - c[j])).collect() };
            let xr = at(-1.0);
            let fr = f(&xr);
            if fr < s[0].1 {
                let xe = at(-2.0);
                let fe = f(&xe);
                s[n] = if fe < fr { (xe, fe) } else { (xr, fr) };
            } else if fr < s[n - 1].1 {
                s[n] = (xr, fr);
            } else {
                let xc = at(0.5);
                let fc = f(&xc);
                if fc < s[n].1 {
                    s[n] = (xc, fc);
                } else {
                    let b = s[0].0.clone();
                    for p in s.iter_mut().skip(1) {
                        p.0 = (0..n).map(|j| b[j] + 0.5 * (p.0[j] - b[j])).collect();
                        p.1 = f(&p.0);
                    }
                }
            }
        }
        s.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
        if s[0].1 < best.1 {
            best = s[0].clone();
        }
    }
    best
}

/// Error between two dB values, both floored at -60 dB (deep stop bands do not count).
pub fn err_db(a: f64, b: f64) -> f64 {
    (a.max(-60.0) - b.max(-60.0)).abs()
}

pub struct ErrStats {
    pub max: f64,
    pub rms: f64,
    pub at: String,
}

fn stats(errs: &[(f64, String)]) -> ErrStats {
    let mut s = ErrStats { max: 0.0, rms: 0.0, at: String::new() };
    for (e, w) in errs {
        s.rms += e * e;
        if *e > s.max {
            s.max = *e;
            s.at = w.clone();
        }
    }
    s.rms = (s.rms / errs.len().max(1) as f64).sqrt();
    s
}

fn grid_knobs(n: usize) -> Vec<f64> {
    (0..n).map(|i| i as f64 / (n - 1) as f64).collect()
}

/// Orig EQ response table: (knobs, freq, dB). One band at a time, plus mixed settings.
pub fn eq_table() -> Vec<([f64; 3], f64, f64)> {
    let fs = freqs(40);
    let mut sets: Vec<[f64; 3]> = Vec::new();
    for b in 0..3 {
        for k in grid_knobs(21) {
            let mut kn = [0.5; 3];
            kn[b] = k;
            sets.push(kn);
        }
    }
    sets.extend([[0.0, 1.0, 0.0], [1.0, 0.0, 1.0], [0.2, 0.7, 0.9], [0.8, 0.3, 0.1], [0.0, 0.0, 1.0]]);
    let mut t = Vec::new();
    for kn in sets {
        let ir = orig_eq_run(kn, &impulse(16384, 1.0), 2048);
        for &f in &fs {
            t.push((kn, f, ir_db(&ir, f)));
        }
    }
    t
}

fn iso_from(v: &[f64], stages: usize) -> cd::IsoParams {
    cd::IsoParams {
        f1: v[0].exp(),
        q1: v[1].abs().max(0.05),
        f2: v[2].exp(),
        q2: v[3].abs().max(0.05),
        stages,
        boost_db: [v[4], v[5], v[6]],
        cut_db: [v[7], v[8], v[9]],
        boost_curve: v[10].abs().max(0.1),
        cut_curve: v[11].abs().max(0.1),
        glide: 128,
    }
}

pub fn eq_errors(p: &cd::IsoParams, t: &[([f64; 3], f64, f64)]) -> ErrStats {
    let e: Vec<(f64, String)> = t.iter().map(|(k, f, d)| (err_db(p.mag_db(SR, *k, *f), *d), format!("knobs {k:?} {f:.0} Hz"))).collect();
    stats(&e)
}

/// Orig filter table: (knob, freq, dB).
pub fn filter_table() -> Vec<(f64, f64, f64)> {
    let fs = freqs(40);
    let mut t = Vec::new();
    for k in grid_knobs(101) {
        let ir = orig_filter_run(k, &impulse(16384, 0.01));
        let ir: Vec<f64> = ir.iter().map(|v| v * 100.0).collect();
        for &f in &fs {
            t.push((k, f, ir_db(&ir, f)));
        }
    }
    t
}

fn filter_from(v: &[f64]) -> cd::FilterParams {
    cd::FilterParams { lp_lo_hz: v[0].exp(), lp_hi_hz: v[1].exp(), hp_lo_hz: v[2].exp(), hp_hi_hz: v[3].exp(), fade: v[4].abs().max(1e-3), r: [v[5].exp(), v[6].exp()], q: [v[7].abs().max(0.05), v[8].abs().max(0.05)] }
}

pub fn filter_errors(p: &cd::FilterParams, t: &[(f64, f64, f64)]) -> ErrStats {
    let e: Vec<(f64, String)> = t.iter().map(|(k, f, d)| (err_db(p.mag_db(SR, *k, *f), *d), format!("knob {k:.2} {f:.0} Hz"))).collect();
    stats(&e)
}

/// The limiter test signal: 997 Hz, quiet, a +6 dB burst, quiet again, then a +12 dB burst.
pub fn limiter_signal() -> Vec<f64> {
    (0..(SR as usize * 2))
        .map(|i| {
            let a = match i {
                4410..=13229 => 2.0,
                44100..=48509 => 4.0,
                _ => 0.25,
            };
            a * (2.0 * std::f64::consts::PI * 997.0 * i as f64 / SR).sin()
        })
        .collect()
}

/// Gain envelope (dB) of `y` against `x` in 10 ms blocks, `y` aligned by `lag` samples.
fn gain_env(x: &[f64], y: &[f64], lag: usize) -> Vec<f64> {
    let b = 441;
    (0..(x.len() - lag) / b)
        .map(|i| {
            let r = i * b..(i + 1) * b;
            let px = peak(&x[r.clone()]);
            let py = peak(&y[r.start + lag..r.end + lag]);
            20.0 * (py.max(1e-9) / px.max(1e-9)).log10()
        })
        .collect()
}

pub fn limiter_errors(p: &cd::LimiterParams) -> ErrStats {
    let x = limiter_signal();
    let yo = orig_limiter_run(&x);
    let yc = clean_limiter_run(*p, &x);
    let lc = cd::Limiter::new(SR, *p).latency();
    let (eo, ec) = (gain_env(&x, &yo, 29), gain_env(&x, &yc, lc));
    let e: Vec<(f64, String)> = eo.iter().zip(&ec).enumerate().map(|(i, (a, b))| ((a - b).abs(), format!("{} ms", i * 10))).collect();
    stats(&e)
}

#[test]
#[ignore]
fn fit_all() {
    let t = eq_table();
    for stages in [1usize, 2] {
        let p0 = cd::ISO_FIT;
        let v0 = vec![p0.f1.ln(), p0.q1, p0.f2.ln(), p0.q2, 12.0, 12.0, 12.0, -24.0, -24.0, -24.0, 1.0, 1.0];
        let step = vec![0.5, 0.2, 0.5, 0.2, 2.0, 2.0, 2.0, 4.0, 4.0, 4.0, 0.2, 0.2];
        let cost = |v: &[f64]| {
            let s = eq_errors(&iso_from(v, stages), &t);
            s.rms + 0.25 * s.max
        };
        let (v, _) = nelder_mead(&cost, &v0, &step, 3000);
        let p = iso_from(&v, stages);
        let s = eq_errors(&p, &t);
        println!("EQ stages {stages}: max {:.3} dB rms {:.3} dB at {}\n  {:?}", s.max, s.rms, s.at, p);
    }
    let t = filter_table();
    let p0 = cd::FILTER_FIT;
    let v0 = vec![p0.lp_lo_hz.ln(), p0.lp_hi_hz.ln(), p0.hp_lo_hz.ln(), p0.hp_hi_hz.ln(), p0.fade, 0.0, 0.0, p0.q[0], p0.q[1]];
    let step = vec![0.5, 0.5, 0.5, 0.5, 0.01, 0.2, 0.2, 0.2, 0.3];
    let cost = |v: &[f64]| {
        let s = filter_errors(&filter_from(v), &t);
        s.rms + 0.25 * s.max
    };
    let (v, _) = nelder_mead(&cost, &v0, &step, 3000);
    let p = filter_from(&v);
    let s = filter_errors(&p, &t);
    println!("FILTER: max {:.3} dB rms {:.3} dB at {}\n  {:?}", s.max, s.rms, s.at, p);
    let mut best = (f64::MAX, 0.0);
    for i in 0..60 {
        let rel = 100.0 + i as f64 * 5.0;
        let s = limiter_errors(&cd::LimiterParams { release_ms: rel, ..cd::LIMITER_FIT });
        if s.rms < best.0 {
            best = (s.rms, rel);
        }
    }
    let p = cd::LimiterParams { release_ms: best.1, ..cd::LIMITER_FIT };
    let s = limiter_errors(&p);
    println!("LIMITER: max {:.3} dB rms {:.3} dB at {}\n  {:?}", s.max, s.rms, s.at, p);
}

// ---- the bench-off --------------------------------------------------------------------------------

pub fn clean_eq_run(p: cd::IsoParams, knobs: [f64; 3], x: &[f64], settle: usize) -> Vec<f64> {
    let mut e = cd::Isolator::new(SR, p);
    e.set(knobs, [false; 3]);
    for _ in 0..settle {
        e.process(0.0, 0.0);
    }
    x.iter().map(|&v| e.process(v, v).0).collect()
}

pub fn clean_filter_run(p: cd::FilterParams, knob: f64, x: &[f64]) -> Vec<f64> {
    let mut f = cd::ChannelFilter::new(SR, p);
    f.set_knob(knob);
    x.iter().map(|&v| f.process(v, v).0).collect()
}

/// Group delay (samples) of an impulse response at `f`.
fn group_delay(ir: &[f64], f: f64) -> f64 {
    let ph = |f: f64| {
        let w = 2.0 * std::f64::consts::PI * f / SR;
        let (mut re, mut im) = (0.0, 0.0);
        for (n, &v) in ir.iter().enumerate() {
            re += v * (w * n as f64).cos();
            im -= v * (w * n as f64).sin();
        }
        im.atan2(re)
    };
    let df = f * 0.01;
    let mut d = ph(f + df) - ph(f - df);
    while d > std::f64::consts::PI {
        d -= 2.0 * std::f64::consts::PI;
    }
    while d < -std::f64::consts::PI {
        d += 2.0 * std::f64::consts::PI;
    }
    -d / (2.0 * std::f64::consts::PI * 2.0 * df / SR)
}

/// Click measure: the largest second difference around a knob jump at `at`, against the largest
/// in the steady signal before and well after it (dB; above 0 means the jump made a click).
fn click_db(y: &[f64], at: usize) -> f64 {
    let d2 = |r: std::ops::Range<usize>| r.map(|i| (y[i] - 2.0 * y[i - 1] + y[i - 2]).abs()).fold(0.0, f64::max);
    let steady = d2(at - 8192..at - 64).max(d2(at + 16384..at + 24576));
    20.0 * (d2(at - 64..at + 4096) / steady.max(1e-12)).log10()
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0
    }
}

/// Mean and worst time (us) of a 512-frame stereo callback.
fn time_callbacks(mut cb: impl FnMut(usize, &[[f32; 2]]) -> f32) -> (f64, f64) {
    let mut r = Rng(0x1234_5678_9abc_def1);
    let buf: Vec<[f32; 2]> = (0..512).map(|_| [r.next() as f32 * 0.5, r.next() as f32 * 0.5]).collect();
    let mut sink = 0.0f32;
    for i in 0..300 {
        sink += cb(i, &buf);
    }
    let (mut tot, mut worst) = (0.0f64, 0.0f64);
    let n = 5000;
    for i in 0..n {
        let t = std::time::Instant::now();
        sink += cb(i, &buf);
        let us = t.elapsed().as_secs_f64() * 1e6;
        tot += us;
        worst = worst.max(us);
    }
    std::hint::black_box(sink);
    (tot / n as f64, worst)
}

#[test]
#[ignore]
fn bench_off() {
    let (pe, pf, pl) = (cd::ISO_FIT, cd::FILTER_FIT, cd::LIMITER_FIT);
    println!("HV-092 bench-off, {} Hz, release build", SR);
    // accuracy, both rendered: orig is the reference, so its own error is zero by definition
    let t = eq_table();
    let mut e = Vec::new();
    let mut last: Option<([f64; 3], Vec<f64>)> = None;
    for (k, f, d) in &t {
        if last.as_ref().map(|l| l.0) != Some(*k) {
            last = Some((*k, clean_eq_run(pe, *k, &impulse(16384, 1.0), 2048)));
        }
        let ir = &last.as_ref().unwrap().1;
        e.push((err_db(ir_db(ir, *f), *d), format!("{k:?} {f:.0} Hz")));
    }
    let s = stats(&e);
    println!("ACCURACY EQ      clean vs orig: max {:.3} dB, rms {:.3} dB (worst at {})", s.max, s.rms, s.at);
    let t = filter_table();
    let mut e = Vec::new();
    let mut last: Option<(f64, Vec<f64>)> = None;
    for (k, f, d) in &t {
        if last.as_ref().map(|l| l.0) != Some(*k) {
            last = Some((*k, clean_filter_run(pf, *k, &impulse(16384, 1.0))));
        }
        let ir = &last.as_ref().unwrap().1;
        e.push((err_db(ir_db(ir, *f), *d), format!("knob {k:.2} {f:.0} Hz")));
    }
    let s = stats(&e);
    println!("ACCURACY FILTER  clean vs orig: max {:.3} dB, rms {:.3} dB (worst at {})", s.max, s.rms, s.at);
    let dw = (0..=100)
        .map(|i| {
            let x = i as f64 / 100.0;
            let (od_, ow) = od::dry_wet(x as f32);
            let (cdr, cw) = cd::DryWetLaw::RaisedCosine.gains(x);
            (od_ as f64 - cdr).abs().max((ow as f64 - cw).abs())
        })
        .fold(0.0, f64::max);
    println!("ACCURACY DRY/WET clean vs orig: max gain difference {dw:.2e} (linear)");
    let s = limiter_errors(&pl);
    let x = limiter_signal();
    let (po, pc) = (peak(&orig_limiter_run(&x)), peak(&clean_limiter_run(pl, &x)));
    println!("ACCURACY LIMITER clean vs orig: gain envelope max {:.3} dB, rms {:.3} dB (worst at {}); output peak orig {:.4}, clean {:.4}", s.max, s.rms, s.at, po, pc);

    // delay
    let k = [0.25, 0.5, 0.5];
    let (io, ic) = (orig_eq_run(k, &impulse(16384, 1.0), 2048), clean_eq_run(pe, k, &impulse(16384, 1.0), 2048));
    for f in [50.0, 1000.0, 10000.0] {
        println!("DELAY EQ (low at 0.25) group delay at {f} Hz: orig {:.2}, clean {:.2} samples", group_delay(&io, f), group_delay(&ic, f));
    }
    let (io, ic) = (orig_filter_run(0.25, &impulse(16384, 0.01)), clean_filter_run(pf, 0.25, &impulse(16384, 0.01)));
    for f in [100.0, 400.0] {
        println!("DELAY FILTER (0.25) group delay at {f} Hz: orig {:.2}, clean {:.2} samples", group_delay(&io, f), group_delay(&ic, f));
    }
    let lat = |y: Vec<f64>| y.iter().position(|v| v.abs() > 0.05).unwrap_or(usize::MAX);
    println!("DELAY LIMITER latency: orig {} samples, clean {} samples", lat(orig_limiter_run(&impulse(4096, 0.1))), lat(clean_limiter_run(pl, &impulse(4096, 0.1))));

    // clicks: a knob jump at a callback boundary on a steady sine
    let n = 65536;
    let at = 22016; // 43 callbacks of 512
    for (band, name, f, from, to) in [(0, "EQ low 0.5->0.0", 100.0, 0.5, 0.0), (1, "EQ mid 0.5->1.0", 800.0, 0.5, 1.0), (2, "EQ high 0.0->1.0", 5000.0, 0.0, 1.0)] {
        let x = sine(n, f, 0.25);
        let kn = |v: f64| {
            let mut k = [0.5; 3];
            k[band] = v;
            k
        };
        let mut eo = od::ClassicEq::default();
        let (c1, c2) = (od::EQ_STAGE1_K / SR as f32, od::EQ_STAGE2_K / SR as f32);
        let mut ec = cd::Isolator::new(SR, pe);
        let (mut yo, mut yc) = (Vec::with_capacity(n), Vec::with_capacity(n));
        for (i, &v) in x.iter().enumerate() {
            if i % 512 == 0 {
                let k = kn(if i < at { from } else { to });
                eo.set([k[2] as f32, k[1] as f32, k[0] as f32], [false; 3]);
                ec.set(k, [false; 3]);
            }
            eo.frame();
            yo.push(eo.tick(0, v as f32, c1, c2) as f64);
            yc.push(ec.process(v, v).0);
        }
        println!("CLICKS {name} on {f} Hz: orig {:+.1} dB, clean {:+.1} dB", click_db(&yo, at), click_db(&yc, at));
    }
    for (name, f, from, to) in [("filter 0.5->0.2", 60.0, 0.5, 0.2), ("filter 0.3->0.2", 60.0, 0.3, 0.2), ("filter 0.5->0.8", 8000.0, 0.5, 0.8)] {
        let x = sine(n, f, 0.25);
        let mut fo = od::ZFilter::default();
        let mut fc = cd::ChannelFilter::new(SR, pf);
        let mut co = None;
        let (mut yo, mut yc) = (Vec::with_capacity(n), Vec::with_capacity(n));
        for (i, &v) in x.iter().enumerate() {
            if i % 512 == 0 {
                let k = if i < at { from } else { to };
                co = od::zfilter_coef(k as f32, SR as f32);
                fc.set_knob(k);
            }
            yo.push(match &co {
                Some(c) => fo.tick(0, v as f32, c) as f64,
                None => v,
            });
            yc.push(fc.process(v, v).0);
        }
        println!("CLICKS {name} on {f} Hz: orig {:+.1} dB, clean {:+.1} dB", click_db(&yo, at), click_db(&yc, at));
    }

    // cost per 512-frame stereo callback, knobs moving every callback
    let knob = |i: usize| 0.5 + 0.5 * (i as f64 * 0.01).sin();
    let mut eo = od::ClassicEq::default();
    let (c1, c2) = (od::EQ_STAGE1_K / SR as f32, od::EQ_STAGE2_K / SR as f32);
    let o = time_callbacks(|i, b| {
        let k = knob(i) as f32;
        eo.set([k, 1.0 - k, k], [false; 3]);
        let mut s = 0.0;
        for x in b {
            eo.frame();
            s += eo.tick(0, x[0], c1, c2) + eo.tick(1, x[1], c1, c2);
        }
        s
    });
    let mut ec = cd::Isolator::new(SR, pe);
    let c = time_callbacks(|i, b| {
        let k = knob(i);
        ec.set([k, 1.0 - k, k], [false; 3]);
        let mut s = 0.0;
        for x in b {
            let (l, r) = ec.process(x[0] as f64, x[1] as f64);
            s += l + r;
        }
        s as f32
    });
    println!("COST EQ      per callback: orig mean {:.2} us worst {:.2} us; clean mean {:.2} us worst {:.2} us", o.0, o.1, c.0, c.1);
    let mut fo = od::ZFilter::default();
    let o = time_callbacks(|i, b| {
        let mut s = 0.0;
        if let Some(c) = od::zfilter_coef((knob(i) * 0.45) as f32, SR as f32) {
            for x in b {
                s += fo.tick(0, x[0], &c) + fo.tick(1, x[1], &c);
            }
        }
        s
    });
    let mut fc = cd::ChannelFilter::new(SR, pf);
    let c = time_callbacks(|i, b| {
        fc.set_knob(knob(i) * 0.45);
        let mut s = 0.0;
        for x in b {
            let (l, r) = fc.process(x[0] as f64, x[1] as f64);
            s += l + r;
        }
        s as f32
    });
    println!("COST FILTER  per callback: orig mean {:.2} us worst {:.2} us; clean mean {:.2} us worst {:.2} us", o.0, o.1, c.0, c.1);
    let mut lo = od::OrigLimiter::new(SR as f32);
    let o = time_callbacks(|_, b| {
        let mut s = 0.0;
        for x in b {
            let y = lo.tick([x[0] * 4.0, x[1] * 4.0]);
            s += y[0] + y[1];
        }
        s
    });
    let mut lc = cd::Limiter::new(SR, pl);
    let c = time_callbacks(|_, b| {
        let mut s = 0.0;
        for x in b {
            let (l, r) = lc.process(x[0] as f64 * 4.0, x[1] as f64 * 4.0);
            s += l + r;
        }
        s as f32
    });
    println!("COST LIMITER per callback (limiting): orig mean {:.2} us worst {:.2} us; clean mean {:.2} us worst {:.2} us", o.0, o.1, c.0, c.1);
    println!("(budget per 512-frame callback at 44.1 kHz: 11610 us)");
}
