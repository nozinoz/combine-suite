//! Automatic beat grid: the exact tempo and the place of the first beat.
//!
//! `track::analyse` finds a rough tempo (autocorrelation of a coarse energy envelope, in the range the
//! user chose); this module then
//!  1. builds a fine onset function (0.7 ms steps) that rises at the *start* of a kick or hit: the
//!     log rise of the 250-1500 Hz band plus the rise of the band above 1.5 kHz. A low-band-only function
//!     (what the first version used) peaks where a deep kick's sub tone has built up, 20-70 ms after the
//!     click that a DJ, and Traktor, take for the beat;
//!  2. sweeps the tempo around the rough value for the beat comb that collects the most onset strength;
//!  3. fits a straight line to the position of every beat, which gives the tempo to a thousandth of a
//!     BPM and the phase to about a millisecond (a tempo that is 0.1 BPM off puts the end of a six
//!     minute track 0.3 s away from the grid).
//!
//! The constants were chosen on the 216 tracks of the user's Traktor 3.11.1 collection, against the
//! grid markers Traktor wrote: see reference/parity/grid-sync-verify.md.

/// Frames per onset step.
pub const HOP: usize = 32;
/// Frames per energy block; the envelope window is +-4 blocks (+-64 frames).
const BLK: usize = 16;
const WIN_BLK: usize = 4;
/// Steps the rise is measured over (+-): mid band, high band.
const H_MID: usize = 8;
const H_HIGH: usize = 2;
/// Seconds added to the beat found by the comb so it falls where Traktor's marker does (the median
/// offset of the onset function from Traktor's markers over the collection).
pub const GRID_BIAS_S: f64 = 0.0016;
/// How much stronger the kick must be at the half-beat shift than at the comb's first choice.
const KICK_MARGIN: f64 = 1.3;

struct Biquad {
    b: [f64; 3],
    a: [f64; 2],
    x: [f64; 2],
    y: [f64; 2],
}

impl Biquad {
    /// RBJ low-pass, Q = 1/sqrt(2).
    fn lowpass(fc: f64, sr: f64) -> Biquad {
        let w = 2.0 * std::f64::consts::PI * fc / sr;
        let (s, c) = (w.sin(), w.cos());
        let alpha = s / (2.0 * std::f64::consts::FRAC_1_SQRT_2);
        let a0 = 1.0 + alpha;
        Biquad { b: [(1.0 - c) / 2.0 / a0, (1.0 - c) / a0, (1.0 - c) / 2.0 / a0], a: [-2.0 * c / a0, (1.0 - alpha) / a0], x: [0.0; 2], y: [0.0; 2] }
    }
    #[inline]
    fn tick(&mut self, v: f64) -> f64 {
        let y = self.b[0] * v + self.b[1] * self.x[0] + self.b[2] * self.x[1] - self.a[0] * self.y[0] - self.a[1] * self.y[1];
        self.x[1] = self.x[0];
        self.x[0] = v;
        self.y[1] = self.y[0];
        self.y[0] = y;
        y
    }
}

/// What `onset_function` finds, per `HOP` frames.
pub struct Onsets {
    /// Where hits start (the sum the beat comb is run on).
    pub grid: Vec<f32>,
    /// Rise of the band below 150 Hz: tells a kick from a hat when the comb has two candidates.
    pub kick: Vec<f32>,
}

/// Onset strength per `HOP` frames (stereo interleaved `data`), see the module text.
pub fn onset_function(data: &[f32], sr: u32) -> Onsets {
    let frames = data.len() / 2;
    let srf = sr as f64;
    let (mut a1, mut a2) = (Biquad::lowpass(250.0, srf), Biquad::lowpass(250.0, srf));
    let (mut b1, mut b2) = (Biquad::lowpass(1500.0, srf), Biquad::lowpass(1500.0, srf));
    let (mut c1, mut c2) = (Biquad::lowpass(150.0, srf), Biquad::lowpass(150.0, srf));
    let nblk = frames / BLK + 1;
    let (mut mid, mut high, mut low) = (vec![0.0f64; nblk], vec![0.0f64; nblk], vec![0.0f64; nblk]);
    for i in 0..frames {
        let x = 0.5 * (data[i * 2] as f64 + data[i * 2 + 1] as f64);
        let l250 = a2.tick(a1.tick(x));
        let l1500 = b2.tick(b1.tick(x));
        let (m, h) = (l1500 - l250, x - l1500);
        let l = c2.tick(c1.tick(x));
        mid[i / BLK] += m * m;
        high[i / BLK] += h * h;
        low[i / BLK] += l * l;
    }
    let steps = frames / HOP;
    let env = |blocks: &[f64]| -> Vec<f32> {
        (0..steps)
            .map(|k| {
                let c = 2 * k; // block index of the step's first block; the window runs from c - 3 to c + 5
                let (j0, j1) = (c.saturating_sub(WIN_BLK - 1), (c + WIN_BLK + 1).min(nblk));
                let s: f64 = blocks[j0..j1].iter().sum();
                (s / ((j1 - j0) * BLK) as f64).sqrt() as f32
            })
            .collect()
    };
    let (em, eh, el) = (env(&mid), env(&high), env(&low));
    let rise_log = |e: &[f32], h: usize| -> Vec<f32> {
        let mut s = e.to_vec();
        if s.is_empty() {
            return s;
        }
        let k = ((s.len() as f64 * 0.95) as usize).min(s.len() - 1);
        s.select_nth_unstable_by(k, |a, b| a.total_cmp(b));
        let eps = 0.03 * s[k].max(1e-6);
        (0..e.len()).map(|i| (((e[(i + h).min(e.len() - 1)] + eps) / (e[i.saturating_sub(h)] + eps)).ln()).max(0.0)).collect()
    };
    let rise_lin = |e: &[f32], h: usize| -> Vec<f32> { (0..e.len()).map(|i| (e[(i + h).min(e.len() - 1)] - e[i.saturating_sub(h)]).max(0.0)).collect() };
    let norm = |v: Vec<f32>| -> Vec<f32> {
        let m = v.iter().sum::<f32>() / v.len().max(1) as f32;
        v.into_iter().map(|x| x / m.max(1e-9)).collect()
    };
    let (om, oh) = (norm(rise_log(&em, H_MID)), norm(rise_lin(&eh, H_HIGH)));
    Onsets { grid: om.iter().zip(&oh).map(|(a, b)| a + b).collect(), kick: norm(rise_log(&el, H_MID)) }
}

/// Low-band rise collected in the 58 ms after each beat line of the comb (`period`, `off` in steps):
/// a kick on the beat scores high, a hat or an off-beat bass note does not.
fn kick_score(kick: &[f32], period: f64, off: f64) -> f64 {
    let (mut sum, mut n) = (0.0f64, 0usize);
    let mut t = off.rem_euclid(period);
    while t + 82.0 < kick.len() as f64 {
        let i = t.round() as usize;
        sum += kick[i.saturating_sub(2)..i + 80].iter().map(|&v| v as f64).sum::<f64>();
        n += 1;
        t += period;
    }
    sum / n.max(1) as f64
}

/// Onset strength collected by a comb of beat lines every `period` steps, for every offset (steps,
/// with the two neighbours weighing half). Returns the best offset and the strength there.
fn comb(odf: &[f32], period: f64) -> (f64, f64) {
    let np = period.ceil() as usize;
    if np < 4 || odf.len() < np * 4 {
        return (0.0, 0.0);
    }
    let mut fold = vec![0.0f64; np + 1];
    // fold every step into its place within the beat, shared between the two nearest bins
    let step = np as f64 / period;
    let mut ph = 0.0f64;
    for &v in odf {
        let b = ph as usize;
        let f = ph - b as f64;
        fold[b] += v as f64 * (1.0 - f);
        fold[b + 1] += v as f64 * f;
        ph += step;
        if ph >= np as f64 {
            ph -= np as f64;
        }
    }
    fold[0] += fold[np];
    let at = |i: isize| fold[i.rem_euclid(np as isize) as usize];
    let score = |i: usize| at(i as isize - 1) * 0.5 + at(i as isize) + at(i as isize + 1) * 0.5;
    let (mut bi, mut bs) = (0usize, f64::MIN);
    for i in 0..np {
        let s = score(i);
        if s > bs {
            bs = s;
            bi = i;
        }
    }
    let (a, b, d) = (score((bi + np - 1) % np), bs, score((bi + 1) % np));
    let den = a - 2.0 * b + d;
    let frac = if den.abs() > 1e-12 { (0.5 * (a - d) / den).clamp(-0.5, 0.5) } else { 0.0 };
    // `fold` bins are 1/step of a step wide; the result is in onset steps
    ((bi as f64 + frac) / step, bs)
}

/// Fit `pos = off + k * period` (steps) to the strongest onset near each predicted beat.
fn refine(odf: &[f32], mut period: f64, mut off: f64) -> Option<(f64, f64)> {
    let mut tol = 12.0;
    for _ in 0..5 {
        let win = (0.15 * period).min(30.0).max(3.0);
        let (mut ks, mut ps, mut ss) = (Vec::new(), Vec::new(), Vec::new());
        let mut k = ((win + 2.0 - off) / period).ceil().max(0.0) as i64;
        loop {
            let t = off + k as f64 * period;
            if t + win + 2.0 >= odf.len() as f64 {
                break;
            }
            let (lo, hi) = ((t - win).round() as usize, (t + win).round() as usize);
            let (mut bi, mut bv) = (lo, -1.0f32);
            for i in lo..=hi {
                if odf[i] > bv {
                    bv = odf[i];
                    bi = i;
                }
            }
            let (a, b, d) = (odf[bi - 1] as f64, odf[bi] as f64, odf[bi + 1] as f64);
            let den = a - 2.0 * b + d;
            let frac = if den.abs() > 1e-12 { (0.5 * (a - d) / den).clamp(-0.5, 0.5) } else { 0.0 };
            ks.push(k as f64);
            ps.push(bi as f64 + frac);
            ss.push(bv as f64);
            k += 1;
        }
        if ks.len() < 8 {
            return None;
        }
        let mut sorted = ss.clone();
        sorted.sort_by(|a, b| a.total_cmp(b));
        let thr = 0.4 * sorted[sorted.len() / 2];
        let use_: Vec<usize> = (0..ks.len()).filter(|&i| ss[i] >= thr && (ps[i] - (off + ks[i] * period)).abs() < tol).collect();
        if use_.len() < 8 {
            return None;
        }
        let n = use_.len() as f64;
        let (mk, mp) = (use_.iter().map(|&i| ks[i]).sum::<f64>() / n, use_.iter().map(|&i| ps[i]).sum::<f64>() / n);
        let sxx: f64 = use_.iter().map(|&i| (ks[i] - mk).powi(2)).sum();
        let sxy: f64 = use_.iter().map(|&i| (ks[i] - mk) * (ps[i] - mp)).sum();
        if sxx < 1e-9 {
            return None;
        }
        period = sxy / sxx;
        off = mp - period * mk;
        tol = (tol * 0.6).max(5.0);
    }
    Some((period, off))
}

/// HV-012: the rough tempo can be a harmonic of the real one: 4/3 of it (Drifteando: 166.667 found, 125 played;
/// the beats of the wrong tempo meet the music's only every fourth beat). The comb of the 3/4 tempo is checked
/// against the rough one's, per beat; when it collects at least `ALT_MARGIN` times more onset strength and no less
/// kick rise, it is the tempo. Over the 194 tracks of the Carbon collection that Traktor has, the strongest
/// alternative of a right tempo was 0.97 times the rough one's, the one wrong track 2.6 times.
const ALT_MARGIN: f64 = 1.5;
/// Not below this: slower tempos are not offered as alternatives.
const ALT_MIN_BPM: f64 = 70.0;

fn tempo_pick(on: &Onsets, sr: u32, coarse_bpm: f64) -> f64 {
    let hop_per_s = sr as f64 / HOP as f64;
    let alt = coarse_bpm * 0.75;
    if alt < ALT_MIN_BPM || (on.grid.len() as f64) < 16.0 * 60.0 * hop_per_s / alt {
        return coarse_bpm;
    }
    let strength = |bpm: f64| {
        let period = 60.0 * hop_per_s / bpm;
        let (off, s) = comb(&on.grid, period);
        (s / (on.grid.len() as f64 / period).max(1.0), kick_score(&on.kick, period, off))
    };
    let (s0, k0) = strength(coarse_bpm);
    let (s1, k1) = strength(alt);
    if s1 >= ALT_MARGIN * s0 && k1 >= k0 { alt } else { coarse_bpm }
}

/// Tempo (BPM) and the first beat (frames, within the first beat) from the track's onset function,
/// starting from a rough tempo.
pub fn fit_grid(on: &Onsets, sr: u32, coarse_bpm: f64) -> (f64, f64) {
    let coarse_bpm = tempo_pick(on, sr, coarse_bpm);
    let odf = &on.grid[..];
    let hop_per_s = sr as f64 / HOP as f64;
    let period_of = |bpm: f64| 60.0 * hop_per_s / bpm;
    // less than eight beats: nothing to fit a line through
    if (odf.len() as f64) < 8.0 * period_of(coarse_bpm) {
        return (coarse_bpm.round(), 0.0);
    }
    // sweep the tempo around the rough value for the strongest comb
    let (mut best_bpm, mut best_s) = (coarse_bpm, f64::MIN);
    let mut bpm = coarse_bpm - 0.4;
    while bpm <= coarse_bpm + 0.4 {
        let (_, s) = comb(odf, period_of(bpm));
        if s > best_s {
            best_s = s;
            best_bpm = bpm;
        }
        bpm += 0.003;
    }
    let period0 = period_of(best_bpm);
    let (off0, _) = comb(odf, period0);
    let (mut period, mut off) = refine(odf, period0, off0).unwrap_or((period0, off0));
    // The comb can lock on the off beat (an open hat or an off-beat bass note stronger than the
    // kick): the half-beat shift with the clearly stronger kick wins.
    let half = off + period / 2.0;
    if kick_score(&on.kick, period, half) > KICK_MARGIN * kick_score(&on.kick, period, off) {
        let (p, o) = refine(odf, period, half).unwrap_or((period, half));
        period = p;
        off = o;
    }
    let mut bpm = 60.0 * hop_per_s / period;
    // a tempo within a few thousandths of a whole number is that number (Traktor writes 126.000130)
    if (bpm - bpm.round()).abs() < 0.005 {
        bpm = bpm.round();
    }
    let period_frames = 60.0 * sr as f64 / bpm;
    let first = (off * HOP as f64 + HOP as f64 / 2.0) + GRID_BIAS_S * sr as f64;
    (bpm, first.rem_euclid(period_frames))
}

#[cfg(any(test, feature = "testkit"))]
pub fn test_kicks(bpm: f64, first: f64, ramp: f64, secs: f64, sr: u32) -> Vec<f32> {
    tests::kicks(bpm, first, ramp, secs, sr)
}

#[cfg(any(test, feature = "testkit"))]
mod tests {
    #[cfg_attr(not(test), allow(unused_imports))]
    use super::*;

    #[test]
    fn a_rough_tempo_that_is_four_thirds_of_the_real_one_is_corrected() {
        let sr = 44100;
        // kicks at 125 BPM, the rough tempo found 166.667 (Drifteando): the fit says 125, on the same beat line
        let on = onset_function(&kicks(125.0, 0.3, 0.01, 70.0, sr), sr);
        let (bpm, first) = fit_grid(&on, sr, 166.667);
        let (bpm0, first0) = fit_grid(&on, sr, 125.0);
        assert!((bpm - 125.0).abs() < 0.01 && (bpm0 - 125.0).abs() < 0.01, "{bpm} {bpm0}");
        let beat = 60.0 * sr as f64 / 125.0;
        let d = (first - first0).rem_euclid(beat);
        assert!(d.min(beat - d) / sr as f64 * 1000.0 < 2.0, "same phase: {first} {first0}");
        // a track that really is at 166.667 BPM stays there
        let on = onset_function(&kicks(166.667, 0.3, 0.01, 70.0, sr), sr);
        assert!((fit_grid(&on, sr, 166.667).0 - 166.667).abs() < 0.05);
    }

    /// A track of kicks at `bpm`, the first one's click at `first` seconds: a click (broadband, 3 ms)
    /// and a sub tone (55 Hz) that builds up over `ramp` seconds, with a hat on the off beat.
    pub(super) fn kicks(bpm: f64, first: f64, ramp: f64, secs: f64, sr: u32) -> Vec<f32> {
        let n = (secs * sr as f64) as usize;
        let mut d = vec![0.0f32; n * 2];
        let period = 60.0 / bpm;
        let mut rng = 12345u32;
        let mut noise = || {
            rng = rng.wrapping_mul(1664525).wrapping_add(1013904223);
            (rng >> 8) as f32 / (1 << 24) as f32 * 2.0 - 1.0
        };
        let mut t = first;
        let mut hats = Vec::new();
        while t < secs - 0.5 {
            let s0 = (t * sr as f64).round() as usize;
            for i in 0..(0.45 * sr as f64) as usize {
                let tt = i as f32 / sr as f32;
                let env = (tt / ramp as f32).min(1.0) * (-tt * 7.0).exp();
                let sub = (2.0 * std::f32::consts::PI * 55.0 * tt).sin() * env * 0.8;
                let click = if tt < 0.003 { noise() * 0.7 * (1.0 - tt / 0.003) } else { 0.0 };
                if s0 + i < n {
                    d[(s0 + i) * 2] += sub + click;
                    d[(s0 + i) * 2 + 1] += sub + click;
                }
            }
            hats.push(t + period / 2.0);
            t += period;
        }
        for h in hats {
            let s0 = (h * sr as f64).round() as usize;
            for i in 0..(0.03 * sr as f64) as usize {
                let tt = i as f32 / sr as f32;
                if s0 + i < n {
                    let v = noise() * 0.15 * (-tt * 150.0).exp();
                    d[(s0 + i) * 2] += v;
                    d[(s0 + i) * 2 + 1] += v;
                }
            }
        }
        d
    }

    #[cfg(test)]
    fn analyse(bpm: f64, first: f64, ramp: f64, coarse: f64) -> (f64, f64) {
        let sr = 44100;
        let d = kicks(bpm, first, ramp, 70.0, sr);
        let (b, g) = fit_grid(&onset_function(&d, sr), sr, coarse);
        (b, g / sr as f64)
    }

    /// Distance of grid `g` (seconds, within a beat) from the first click, within one beat.
    #[cfg(test)]
    fn phase_err(g: f64, first: f64, bpm: f64) -> f64 {
        let p = 60.0 / bpm;
        ((g - first) + p / 2.0).rem_euclid(p) - p / 2.0
    }

    #[test]
    fn finds_a_fractional_tempo_and_the_click() {
        // 127.35 BPM: the rounding to a whole tempo the first analyser did would put the end of this
        // minute 0.1 s off. The rough tempo is a little off, as the coarse analysis leaves it.
        let (b, g) = analyse(127.35, 0.2371, 0.01, 127.2);
        assert!((b - 127.35).abs() < 0.01, "bpm {b}");
        assert!(phase_err(g, 0.2371, 127.35).abs() < 0.003, "phase error {} s", phase_err(g, 0.2371, 127.35));
    }

    #[test]
    fn a_whole_tempo_stays_whole() {
        let (b, g) = analyse(124.0, 0.1, 0.01, 124.1);
        assert_eq!(b, 124.0);
        assert!(phase_err(g, 0.1, 124.0).abs() < 0.003);
    }

    #[test]
    fn a_slow_sub_does_not_pull_the_grid_off_the_click() {
        // the sub tone needs 60 ms to build up; the energy of the low band peaks about 50 ms after the
        // click. The grid belongs on the click (the old low-band analysis put it 30-60 ms late).
        let (b, g) = analyse(122.0, 0.3, 0.06, 122.0);
        assert!((b - 122.0).abs() < 0.01);
        assert!(phase_err(g, 0.3, 122.0).abs() < 0.003, "phase error {} s", phase_err(g, 0.3, 122.0));
    }

    #[test]
    fn a_grid_follows_a_tempo_a_tenth_off_the_whole_number() {
        let (b, g) = analyse(120.11, 0.05, 0.02, 120.0);
        assert!((b - 120.11).abs() < 0.01, "bpm {b}");
        assert!(phase_err(g, 0.05, 120.11).abs() < 0.003);
    }
}

/// Test builds only (HV-012 probe): for each candidate tempo, the mean onset strength and the mean kick rise
/// per beat of the comb at its best offset.
#[cfg(any(test, feature = "testkit"))]
pub fn beat_strengths(on: &Onsets, sr: u32, bpms: &[f64]) -> Vec<(f64, f64)> {
    let hop_per_s = sr as f64 / HOP as f64;
    bpms.iter()
        .map(|&bpm| {
            let period = 60.0 * hop_per_s / bpm;
            let (off, s) = comb(&on.grid, period);
            let beats = on.grid.len() as f64 / period;
            (s / beats.max(1.0), kick_score(&on.kick, period, off))
        })
        .collect()
}

// ---------------------------------------------------------------- HV-012: Traktor's transients and beat phase
//
// Traktor's library analysis finds the phase inside the beat as the peak of a fold histogram of the weighted transients
// of an 80-bin log-magnitude flux at 22050 Hz (reference/parity/rea/analysis-key-beat-gain.md, sections 5.2, 5.4, 6.5).
// This port keeps what decides WHICH half of the beat the grid sits on; the millisecond placement stays the comb's.

/// Traktor's log10(1 + 2|X|) approximation (polynomial on the float's mantissa, 6.5).
#[inline]
fn tk_log(mag: f32) -> f32 {
    let t = mag * 2.0 + 1.0;
    let bits = t.to_bits();
    let e = ((bits >> 23) & 0xff) as i32;
    let f = f32::from_bits((bits & 0x007f_ffff) | 0x3f80_0000) - 1.0;
    (0.40526167 - 0.10423073 * f) * f + (e - 127) as f32 * 0.30103
}

/// The mono signal at 22050 Hz by area averaging (what matters is the band under 3.4 kHz).
fn mono_22050(data: &[f32], sr: u32) -> Vec<f32> {
    let frames = data.len() / 2;
    let ratio = sr as f64 / 22050.0;
    let n = (frames as f64 / ratio) as usize;
    let mut out = Vec::with_capacity(n);
    let mut pos = 0.0f64;
    for _ in 0..n {
        let (a, b) = (pos, pos + ratio);
        let (i0, i1) = (a.floor() as usize, (b.ceil() as usize).min(frames));
        let mut s = 0.0f64;
        let mut wsum = 0.0f64;
        for i in i0..i1 {
            let w = ((i + 1) as f64).min(b) - (i as f64).max(a);
            s += w * 0.5 * (data[i * 2] as f64 + data[i * 2 + 1] as f64);
            wsum += w;
        }
        out.push((s / wsum.max(1e-9)) as f32);
        pos = b;
    }
    out
}

/// Traktor's transients: (time in seconds, weight 0..1).
pub fn tk_transients(data: &[f32], sr: u32) -> Vec<(f64, f32)> {
    use rustfft::{num_complex::Complex, FftPlanner};
    let x = mono_22050(data, sr);
    if x.len() < 512 + 64 {
        return Vec::new();
    }
    let fft = FftPlanner::<f32>::new().plan_fft_forward(512);
    let win: Vec<f32> = (0..512).map(|i| 0.5 * (0.5 - 0.5 * (i as f32 * 2.0 * std::f32::consts::PI / 511.0).cos())).collect();
    let nfine = (x.len() - 512) / 32 + 1;
    // log magnitudes of the 80 lowest bins, every 8th fine frame is a coarse frame: only those and their predecessors matter
    let mut buf = vec![Complex::new(0.0f32, 0.0); 512];
    let mut lm_at = |f: usize| -> [f32; 80] {
        for i in 0..512 {
            buf[i] = Complex::new(x[f * 32 + i] * win[i], 0.0);
        }
        fft.process(&mut buf);
        std::array::from_fn(|k| tk_log(buf[k].norm() / 512.0))
    };
    let ncoarse = nfine / 8;
    let mut craw = vec![0.0f32; ncoarse];
    let mut prev = lm_at(0);
    for (n, cr) in craw.iter_mut().enumerate().skip(1) {
        let cur = lm_at(8 * n);
        *cr = (0..80).map(|k| (cur[k] - prev[k]).max(0.0)).sum();
        prev = cur;
    }
    // the average with the previous value, then 1.25 x the block mean subtracted (blocks of 43 coarse frames)
    let mut coarse: Vec<f32> = (0..ncoarse).map(|n| if n == 0 { craw[0] } else { 0.5 * (craw[n] + craw[n - 1]) }).collect();
    for blk in coarse.chunks_mut(43) {
        let mean = blk.iter().sum::<f32>() / 43.0;
        for c in blk.iter_mut() {
            *c = (*c - 1.25 * mean).max(0.0);
        }
    }
    // strict maximum over +-3 coarse frames
    let mut out = Vec::new();
    for n in 3..coarse.len().saturating_sub(3) {
        let c = coarse[n];
        if c > 0.0 && (1..=3).all(|d| c > coarse[n - d] && c > coarse[n + d]) {
            out.push((n as f64 * 0.01160998, c));
        }
    }
    let mx = out.iter().map(|t| t.1).fold(0.0f32, f32::max).max(1e-9);
    out.iter_mut().for_each(|t| t.1 /= mx);
    out
}

/// The phase (seconds, 0..period) of the peak of the weighted fold histogram of `transients` at `bpm`.
pub fn tk_fold_phase(transients: &[(f64, f32)], bpm: f64) -> Option<f64> {
    if transients.len() < 16 || bpm <= 0.0 {
        return None;
    }
    let period = 60.0 / bpm;
    let bins = 256usize;
    let mut h = vec![0.0f64; bins];
    let kernel = [0.2, 0.4, 0.6, 0.8, 1.0, 0.8, 0.6, 0.4, 0.2];
    for &(t, w) in transients {
        let b = ((t.rem_euclid(period) / period) * bins as f64).floor() as i64;
        for (j, k) in kernel.iter().enumerate() {
            let i = (b + j as i64 - 4).rem_euclid(bins as i64) as usize;
            h[i] += w as f64 * k;
        }
    }
    let (mut bi, mut bv) = (0usize, f64::MIN);
    for (i, &v) in h.iter().enumerate() {
        if v > bv {
            bv = v;
            bi = i;
        }
    }
    Some((bi as f64 + 0.5) / bins as f64 * period)
}

/// Traktor puts the grid on the strongest fold peak of its transients. Of our grid phase `phase_s` (seconds) and the one
/// half a beat later, the later one only when its fold is clearly (`TK_MARGIN` x) stronger; otherwise ours stays.
pub const TK_MARGIN: f64 = 1.3;

pub fn tk_side(transients: &[(f64, f32)], bpm: f64, phase_s: f64) -> f64 {
    if transients.len() < 16 || bpm <= 0.0 {
        return phase_s;
    }
    let (ha, hb, _) = tk_ratio(transients, bpm, phase_s);
    if hb > ha * TK_MARGIN { phase_s + 30.0 / bpm } else { phase_s }
}

/// Fold histogram of the transients at `bpm` (256 bins over one beat), triangle-smoothed.
pub fn tk_fold(transients: &[(f64, f32)], bpm: f64) -> Vec<f64> {
    let period = 60.0 / bpm;
    let bins = 256usize;
    let mut h = vec![0.0f64; bins];
    let kernel = [0.2, 0.4, 0.6, 0.8, 1.0, 0.8, 0.6, 0.4, 0.2];
    for &(t, w) in transients {
        let b = ((t.rem_euclid(period) / period) * bins as f64).floor() as i64;
        for (j, k) in kernel.iter().enumerate() {
            h[(b + j as i64 - 4).rem_euclid(bins as i64) as usize] += w as f64 * k;
        }
    }
    h
}

/// Histogram strength at the grid phase and half a beat on (both as the best of +-3 bins), plus the global peak.
pub fn tk_ratio(transients: &[(f64, f32)], bpm: f64, phase_s: f64) -> (f64, f64, f64) {
    let h = tk_fold(transients, bpm);
    let n = h.len() as i64;
    let period = 60.0 / bpm;
    let at = |p: f64| {
        let c = ((p.rem_euclid(period) / period) * n as f64) as i64;
        (-3..=3).map(|d| h[(c + d).rem_euclid(n) as usize]).fold(0.0f64, f64::max)
    };
    let peak = h.iter().cloned().fold(0.0f64, f64::max);
    (at(phase_s), at(phase_s + period / 2.0), peak)
}

#[cfg(test)]
mod tk_side_tests {
    use super::*;

    fn hits(bpm: f64, phase: f64, w: f32, n: usize) -> Vec<(f64, f32)> {
        (0..n).map(|i| (phase + i as f64 * 60.0 / bpm, w)).collect()
    }

    #[test]
    fn the_grid_moves_half_a_beat_only_when_the_other_side_is_clearly_stronger() {
        let bpm = 120.0;
        // transients on the offbeat (0.25 s) three times stronger than on ours (0.0)
        let mut t = hits(bpm, 0.25, 1.0, 64);
        t.extend(hits(bpm, 0.0, 0.3, 64));
        t.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        assert!((tk_side(&t, bpm, 0.0) - 0.25).abs() < 1e-9);
        // about equal: ours stays
        let mut t = hits(bpm, 0.25, 1.0, 64);
        t.extend(hits(bpm, 0.0, 0.9, 64));
        t.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        assert_eq!(tk_side(&t, bpm, 0.0), 0.0);
        // ours stronger: stays
        let t = hits(bpm, 0.0, 1.0, 64);
        assert_eq!(tk_side(&t, bpm, 0.0), 0.0);
    }
}
