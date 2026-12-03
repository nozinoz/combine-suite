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

/// Tempo (BPM) and the first beat (frames, within the first beat) from the track's onset function,
/// starting from a rough tempo.
pub fn fit_grid(on: &Onsets, sr: u32, coarse_bpm: f64) -> (f64, f64) {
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
