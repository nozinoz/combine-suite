//! HV-092: Harvesta's own mixer DSP, built only from textbook designs, to replace `orig_dsp.rs`.
//!
//! Nothing here is derived from Traktor's code. The structures are standard:
//! - **EQ:** a complementary split-band (isolator) EQ built from TPT state-variable filters;
//!   RBJ "Audio EQ Cookbook" shelving/peaking biquads are kept as the alternative.
//! - **Channel filter:** the Simper / Zavalishin topology-preserving state-variable filter.
//! - **Dry/wet:** a parameterised law.
//! - **Limiter:** a stereo-linked look-ahead peak limiter (window minimum, then window average).
//!
//! Every number that should match Traktor's sound is a field of a `*Params` struct, so fitting to
//! the measurements only changes parameters, never structure. The `*_FIT` constants are fitted to
//! renders of Harvesta's current DSP (`orig_dsp.rs`), measured from the outside in `dsp_bench.rs`
//! (HV-092 bench-off); they can be refitted to Traktor captures (`capture.rs`) when those land.
//!
//! Real-time rules: no allocation, no locks and no logging in any `process` path.

use std::f64::consts::PI;

// ---- biquad -------------------------------------------------------------------------------------

/// A second-order section, normalised (a0 = 1), transposed direct form II.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Biquad {
    pub b0: f64,
    pub b1: f64,
    pub b2: f64,
    pub a1: f64,
    pub a2: f64,
    z1: f64,
    z2: f64,
}

impl Biquad {
    pub const IDENTITY: Biquad = Biquad { b0: 1.0, b1: 0.0, b2: 0.0, a1: 0.0, a2: 0.0, z1: 0.0, z2: 0.0 };

    fn from(b: [f64; 3], a: [f64; 3]) -> Biquad {
        Biquad { b0: b[0] / a[0], b1: b[1] / a[0], b2: b[2] / a[0], a1: a[1] / a[0], a2: a[2] / a[0], z1: 0.0, z2: 0.0 }
    }
    /// RBJ peaking EQ: `gain_db` at `f0`, bandwidth by `q`.
    pub fn peaking(sr: f64, f0: f64, q: f64, gain_db: f64) -> Biquad {
        let a = 10f64.powf(gain_db / 40.0);
        let w = 2.0 * PI * f0 / sr;
        let al = w.sin() / (2.0 * q);
        let c = w.cos();
        Biquad::from([1.0 + al * a, -2.0 * c, 1.0 - al * a], [1.0 + al / a, -2.0 * c, 1.0 - al / a])
    }
    /// RBJ low shelf: `gain_db` below `f0`, slope `s` (1 = steepest monotonic).
    pub fn low_shelf(sr: f64, f0: f64, s: f64, gain_db: f64) -> Biquad {
        let a = 10f64.powf(gain_db / 40.0);
        let w = 2.0 * PI * f0 / sr;
        let (sn, c) = (w.sin(), w.cos());
        let al = sn / 2.0 * ((a + 1.0 / a) * (1.0 / s - 1.0) + 2.0).max(0.0).sqrt();
        let k = 2.0 * a.sqrt() * al;
        Biquad::from(
            [a * ((a + 1.0) - (a - 1.0) * c + k), 2.0 * a * ((a - 1.0) - (a + 1.0) * c), a * ((a + 1.0) - (a - 1.0) * c - k)],
            [(a + 1.0) + (a - 1.0) * c + k, -2.0 * ((a - 1.0) + (a + 1.0) * c), (a + 1.0) + (a - 1.0) * c - k],
        )
    }
    /// RBJ high shelf: `gain_db` above `f0`, slope `s`.
    pub fn high_shelf(sr: f64, f0: f64, s: f64, gain_db: f64) -> Biquad {
        let a = 10f64.powf(gain_db / 40.0);
        let w = 2.0 * PI * f0 / sr;
        let (sn, c) = (w.sin(), w.cos());
        let al = sn / 2.0 * ((a + 1.0 / a) * (1.0 / s - 1.0) + 2.0).max(0.0).sqrt();
        let k = 2.0 * a.sqrt() * al;
        Biquad::from(
            [a * ((a + 1.0) + (a - 1.0) * c + k), -2.0 * a * ((a - 1.0) + (a + 1.0) * c), a * ((a + 1.0) + (a - 1.0) * c - k)],
            [(a + 1.0) - (a - 1.0) * c + k, 2.0 * ((a - 1.0) - (a + 1.0) * c), (a + 1.0) - (a - 1.0) * c - k],
        )
    }
    /// RBJ 2nd-order low-pass filter at `f0` with quality factor `q` (0.7071 = Butterworth).
    pub fn low_pass(sr: f64, f0: f64, q: f64) -> Biquad {
        let sr = sr.max(1.0);
        let f0 = f0.clamp(1.0, sr * 0.49);
        let q = q.max(0.05);
        let w = 2.0 * PI * f0 / sr;
        let (sn, c) = (w.sin(), w.cos());
        let al = sn / (2.0 * q);
        Biquad::from([(1.0 - c) * 0.5, 1.0 - c, (1.0 - c) * 0.5], [1.0 + al, -2.0 * c, 1.0 - al])
    }
    /// RBJ 2nd-order high-pass filter at `f0` with quality factor `q` (0.7071 = Butterworth).
    pub fn high_pass(sr: f64, f0: f64, q: f64) -> Biquad {
        let sr = sr.max(1.0);
        let f0 = f0.clamp(1.0, sr * 0.49);
        let q = q.max(0.05);
        let w = 2.0 * PI * f0 / sr;
        let (sn, c) = (w.sin(), w.cos());
        let al = sn / (2.0 * q);
        Biquad::from([(1.0 + c) * 0.5, -(1.0 + c), (1.0 + c) * 0.5], [1.0 + al, -2.0 * c, 1.0 - al])
    }
    /// New coefficients, keeping the state (no click on a knob move).
    pub fn set(&mut self, c: Biquad) {
        (self.b0, self.b1, self.b2, self.a1, self.a2) = (c.b0, c.b1, c.b2, c.a1, c.a2);
    }
    #[inline]
    pub fn process(&mut self, x: f64) -> f64 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        y
    }
    pub fn reset(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
    }
    /// |H| in dB at `f` (analytic; for fitting and tests).
    pub fn mag_db(&self, sr: f64, f: f64) -> f64 {
        let w = 2.0 * PI * f / sr;
        let (c1, s1, c2, s2) = (w.cos(), w.sin(), (2.0 * w).cos(), (2.0 * w).sin());
        let (nr, ni) = (self.b0 + self.b1 * c1 + self.b2 * c2, -(self.b1 * s1 + self.b2 * s2));
        let (dr, di) = (1.0 + self.a1 * c1 + self.a2 * c2, -(self.a1 * s1 + self.a2 * s2));
        10.0 * ((nr * nr + ni * ni) / (dr * dr + di * di)).log10()
    }
}

// ---- 3-band EQ ----------------------------------------------------------------------------------

/// The fit parameters of the 3-band EQ. **Placeholders until the HV-092 capture.**
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EqParams {
    pub low_hz: f64,
    pub low_slope: f64,
    pub mid_hz: f64,
    pub mid_q: f64,
    pub high_hz: f64,
    pub high_slope: f64,
    /// Gain at the knob's maximum (dB).
    pub boost_db: f64,
    /// Gain at the knob's minimum (dB; a kill is a large negative number).
    pub cut_db: f64,
    /// Knob law below the centre: dB = cut_db * (1 - 2k)^cut_curve (1 = linear in dB).
    pub cut_curve: f64,
    /// Knob law above the centre: dB = boost_db * (2k - 1)^boost_curve.
    pub boost_curve: f64,
}

impl Default for EqParams {
    /// Placeholder textbook values (a common DJ-mixer layout), to be replaced by the fit.
    fn default() -> Self {
        EqParams { low_hz: 250.0, low_slope: 1.0, mid_hz: 1000.0, mid_q: 0.7, high_hz: 2500.0, high_slope: 1.0, boost_db: 6.0, cut_db: -40.0, cut_curve: 1.0, boost_curve: 1.0 }
    }
}

impl EqParams {
    /// A knob position (0..1, 0.5 = flat) as dB.
    pub fn knob_db(&self, k: f64) -> f64 {
        let k = k.clamp(0.0, 1.0);
        if k >= 0.5 {
            self.boost_db * (2.0 * k - 1.0).powf(self.boost_curve)
        } else {
            self.cut_db * (1.0 - 2.0 * k).powf(self.cut_curve)
        }
    }
}

/// One channel's 3-band EQ (stereo).
#[derive(Clone, Debug)]
pub struct Eq3 {
    pub p: EqParams,
    sr: f64,
    knobs: [f64; 3],
    bands: [[Biquad; 3]; 2],
}

impl Eq3 {
    pub fn new(sr: f64, p: EqParams) -> Eq3 {
        let mut e = Eq3 { p, sr, knobs: [f64::NAN; 3], bands: [[Biquad::IDENTITY; 3]; 2] };
        e.set_knobs(0.5, 0.5, 0.5);
        e
    }
    /// Low, mid, high knobs (0..1). Coefficients change only when a knob moved.
    pub fn set_knobs(&mut self, low: f64, mid: f64, high: f64) {
        let k = [low, mid, high];
        for b in 0..3 {
            if k[b] == self.knobs[b] {
                continue;
            }
            self.knobs[b] = k[b];
            let g = self.p.knob_db(k[b]);
            let c = match b {
                0 => Biquad::low_shelf(self.sr, self.p.low_hz, self.p.low_slope, g),
                1 => Biquad::peaking(self.sr, self.p.mid_hz, self.p.mid_q, g),
                _ => Biquad::high_shelf(self.sr, self.p.high_hz, self.p.high_slope, g),
            };
            for ch in &mut self.bands {
                ch[b].set(c);
            }
        }
    }
    #[inline]
    pub fn process(&mut self, l: f64, r: f64) -> (f64, f64) {
        let mut o = [l, r];
        for (ch, v) in self.bands.iter_mut().zip(o.iter_mut()) {
            for bq in ch.iter_mut() {
                *v = bq.process(*v);
            }
        }
        (o[0], o[1])
    }
    /// The whole EQ's response in dB at `f` (for fitting).
    pub fn mag_db(&self, f: f64) -> f64 {
        self.bands[0].iter().map(|b| b.mag_db(self.sr, f)).sum()
    }
}

// ---- complex helpers for analytic responses (fitting only) -----------------------------------------

#[derive(Clone, Copy, Debug)]
pub struct Cx(pub f64, pub f64);
impl Cx {
    fn add(self, o: Cx) -> Cx {
        Cx(self.0 + o.0, self.1 + o.1)
    }
    fn sub(self, o: Cx) -> Cx {
        Cx(self.0 - o.0, self.1 - o.1)
    }
    fn mul(self, o: Cx) -> Cx {
        Cx(self.0 * o.0 - self.1 * o.1, self.0 * o.1 + self.1 * o.0)
    }
    fn scale(self, k: f64) -> Cx {
        Cx(self.0 * k, self.1 * k)
    }
    fn div(self, o: Cx) -> Cx {
        let d = o.0 * o.0 + o.1 * o.1;
        Cx((self.0 * o.0 + self.1 * o.1) / d, (self.1 * o.0 - self.0 * o.1) / d)
    }
    pub fn db(self) -> f64 {
        10.0 * (self.0 * self.0 + self.1 * self.1).max(1e-30).log10()
    }
}

/// The TPT SVF's low-pass and high-pass responses at `f` (bilinear transform, exact for the
/// digital filter).
pub fn svf_lp_hp(sr: f64, hz: f64, q: f64, f: f64) -> (Cx, Cx) {
    let hz = hz.clamp(1.0, sr * 0.49);
    let s = Cx(0.0, (PI * f / sr).tan() / (PI * hz / sr).tan());
    let den = s.mul(s).add(s.scale(1.0 / q.max(0.05))).add(Cx(1.0, 0.0));
    (Cx(1.0, 0.0).div(den), s.mul(s).div(den))
}

// ---- 3-band isolator EQ (complementary band split) -------------------------------------------------

/// The fit parameters of the split-band EQ: each stage splits the signal with two TPT SVFs into
/// low = LP1(x), mid = LP2(x - low), high = x - low - mid, weights the three and sums them, so
/// it is exactly flat with the knobs centred. `stages` identical stages are cascaded, each taking
/// an equal share of the knob's dB. Values fitted to Harvesta's current EQ (`dsp_bench.rs`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IsoParams {
    pub f1: f64,
    pub q1: f64,
    pub f2: f64,
    pub q2: f64,
    pub stages: usize,
    /// Knob law per band: dB at the maximum and the minimum, with a curve each side.
    pub boost_db: [f64; 3],
    pub cut_db: [f64; 3],
    pub boost_curve: f64,
    pub cut_curve: f64,
    /// Gains glide to a new knob value over this many samples (click-free changes).
    pub glide: usize,
}

impl Default for IsoParams {
    fn default() -> Self {
        ISO_FIT
    }
}

/// The fit to Harvesta's current Classic EQ (`dsp_bench::fit_eq`).
pub const ISO_FIT: IsoParams = IsoParams {
    f1: 1133.21,
    q1: 0.2998,
    f2: 11147.8,
    q2: 0.1146,
    stages: 2,
    boost_db: [12.286, 12.094, 12.868],
    cut_db: [-25.725, -19.580, -34.197],
    boost_curve: 1.0281,
    cut_curve: 1.2304,
    glide: 128,
};

impl IsoParams {
    /// Knob (0..1, 0.5 = flat) of band `b` as dB for the whole EQ (all stages).
    pub fn knob_db(&self, b: usize, k: f64) -> f64 {
        let k = k.clamp(0.0, 1.0);
        if k >= 0.5 {
            self.boost_db[b] * (2.0 * k - 1.0).powf(self.boost_curve)
        } else {
            self.cut_db[b] * (1.0 - 2.0 * k).powf(self.cut_curve)
        }
    }
    /// Linear gain per stage for a knob (or 0 for a kill).
    pub fn stage_gain(&self, b: usize, k: f64, kill: bool) -> f64 {
        if kill {
            0.0
        } else {
            10f64.powf(self.knob_db(b, k) / (20.0 * self.stages.max(1) as f64))
        }
    }
    /// The whole EQ's complex response at `f` for per-stage gains `g` (low, mid, high).
    pub fn response(&self, sr: f64, g: [f64; 3], f: f64) -> Cx {
        let (l1, _) = svf_lp_hp(sr, self.f1, self.q1, f);
        let (l2, _) = svf_lp_hp(sr, self.f2, self.q2, f);
        let one = Cx(1.0, 0.0);
        let rest = one.sub(l1);
        let st = l1.scale(g[0]).add(rest.mul(l2.scale(g[1]).add(one.sub(l2).scale(g[2]))));
        let mut h = one;
        for _ in 0..self.stages.max(1) {
            h = h.mul(st);
        }
        h
    }
    pub fn mag_db(&self, sr: f64, knobs: [f64; 3], f: f64) -> f64 {
        let g = [0, 1, 2].map(|b| self.stage_gain(b, knobs[b], false));
        self.response(sr, g, f).db()
    }
}

const MAX_STAGES: usize = 3;

/// One channel's isolator EQ (stereo).
#[derive(Clone, Debug)]
pub struct Isolator {
    pub p: IsoParams,
    svf: [[[Svf; 2]; MAX_STAGES]; 2],
    g: [f64; 3],
    step: [f64; 3],
    left: usize,
    target: [f64; 3],
}

impl Isolator {
    pub fn new(sr: f64, p: IsoParams) -> Isolator {
        let mut s = Svf::default();
        let mut t = Svf::default();
        s.set(sr, p.f1, p.q1);
        t.set(sr, p.f2, p.q2);
        Isolator { p, svf: [[[s, t]; MAX_STAGES]; 2], g: [1.0; 3], step: [0.0; 3], left: 0, target: [1.0; 3] }
    }
    /// Sets the rate (the crossovers' coefficients only; the state is kept).
    pub fn set_rate(&mut self, sr: f64) {
        for ch in &mut self.svf {
            for st in ch.iter_mut() {
                st[0].set(sr, self.p.f1, self.p.q1);
                st[1].set(sr, self.p.f2, self.p.q2);
            }
        }
    }
    /// Low, mid, high knobs (0..1) and kills; the gains glide there.
    pub fn set(&mut self, knobs: [f64; 3], kill: [bool; 3]) {
        let t = [0, 1, 2].map(|b| self.p.stage_gain(b, knobs[b], kill[b]));
        if t == self.target {
            return;
        }
        self.target = t;
        let n = self.p.glide.max(1);
        for b in 0..3 {
            self.step[b] = (t[b] - self.g[b]) / n as f64;
        }
        self.left = n;
    }
    #[inline]
    pub fn process(&mut self, l: f64, r: f64) -> (f64, f64) {
        if self.left > 0 {
            self.left -= 1;
            if self.left == 0 {
                self.g = self.target;
            } else {
                for b in 0..3 {
                    self.g[b] += self.step[b];
                }
            }
        }
        let g = self.g;
        let n = self.p.stages.clamp(1, MAX_STAGES);
        let mut o = [l, r];
        for (ch, v) in self.svf.iter_mut().zip(o.iter_mut()) {
            for st in ch.iter_mut().take(n) {
                let low = st[0].tick(*v).0;
                let rest = *v - low;
                let mid = st[1].tick(rest).0;
                *v = g[0] * low + g[1] * mid + g[2] * (rest - mid);
            }
        }
        (o[0], o[1])
    }
}

// ---- channel filter (bipolar: low-pass left of centre, high-pass right) -------------------------

/// The fit parameters of the channel filter: two cascaded TPT SVF sections (4 poles), with the
/// cutoff exponential in the knob, and a linear dry/filtered crossfade near the centre so the
/// filter comes in without a step. Values fitted to Harvesta's current filter (`dsp_bench.rs`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FilterParams {
    /// Low-pass cutoff with the knob fully left, and at the centre (Hz).
    pub lp_lo_hz: f64,
    pub lp_hi_hz: f64,
    /// High-pass cutoff at the centre, and with the knob fully right (Hz).
    pub hp_lo_hz: f64,
    pub hp_hi_hz: f64,
    /// Knob distance from the centre over which the filtered signal fades in.
    pub fade: f64,
    /// Each section's cutoff as a ratio of the nominal cutoff (inverted for the high-pass), and
    /// its Q.
    pub r: [f64; 2],
    pub q: [f64; 2],
}

impl Default for FilterParams {
    fn default() -> Self {
        FILTER_FIT
    }
}

/// The fit to Harvesta's current Z filter (`dsp_bench::fit_filter`).
pub const FILTER_FIT: FilterParams = FilterParams { lp_lo_hz: 73.143, lp_hi_hz: 11097.8, hp_lo_hz: 65.289, hp_hi_hz: 7095.55, fade: 0.03882, r: [1.69841, 1.22073], q: [0.44806, 0.72267] };

/// Which way the filter is working, its nominal cutoff and how much of it is mixed in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FilterMode {
    Off,
    LowPass { hz: f64, wet: f64 },
    HighPass { hz: f64, wet: f64 },
}

impl FilterParams {
    pub fn mode(&self, k: f64) -> FilterMode {
        let k = k.clamp(0.0, 1.0);
        let d = k - 0.5;
        let wet = (d.abs() / self.fade.max(1e-6)).clamp(0.0, 1.0);
        if wet < 1e-4 {
            return FilterMode::Off;
        }
        let t = (2.0 * d.abs()).clamp(0.0, 1.0);
        if d < 0.0 {
            FilterMode::LowPass { hz: self.lp_hi_hz * (self.lp_lo_hz / self.lp_hi_hz).powf(t), wet }
        } else {
            FilterMode::HighPass { hz: self.hp_lo_hz * (self.hp_hi_hz / self.hp_lo_hz).powf(t), wet }
        }
    }
    fn section_hz(&self, hz: f64, s: usize, high: bool) -> f64 {
        if high {
            hz / self.r[s]
        } else {
            hz * self.r[s]
        }
    }
    /// The filter's response at `f` for knob `k` (dB).
    pub fn mag_db(&self, sr: f64, k: f64, f: f64) -> f64 {
        let (hz, wet, high) = match self.mode(k) {
            FilterMode::Off => return 0.0,
            FilterMode::LowPass { hz, wet } => (hz, wet, false),
            FilterMode::HighPass { hz, wet } => (hz, wet, true),
        };
        let mut h = Cx(1.0, 0.0);
        for s in 0..2 {
            let (lp, hp) = svf_lp_hp(sr, self.section_hz(hz, s, high), self.q[s], f);
            h = h.mul(if high { hp } else { lp });
        }
        h.scale(wet).add(Cx(1.0 - wet, 0.0)).db()
    }
}

/// The TPT state-variable filter (Simper / Zavalishin), one channel: low, band and high outputs,
/// stable under fast cutoff changes.
#[derive(Clone, Copy, Debug, Default)]
pub struct Svf {
    g: f64,
    k: f64,
    a1: f64,
    a2: f64,
    a3: f64,
    ic1: f64,
    ic2: f64,
}

impl Svf {
    pub fn set(&mut self, sr: f64, hz: f64, q: f64) {
        let hz = hz.clamp(1.0, sr * 0.49);
        self.g = (PI * hz / sr).tan();
        self.k = 1.0 / q.max(0.05);
        self.a1 = 1.0 / (1.0 + self.g * (self.g + self.k));
        self.a2 = self.g * self.a1;
        self.a3 = self.g * self.a2;
    }
    /// (low, band, high).
    #[inline]
    pub fn tick(&mut self, x: f64) -> (f64, f64, f64) {
        let v3 = x - self.ic2;
        let v1 = self.a1 * self.ic1 + self.a2 * v3;
        let v2 = self.ic2 + self.a2 * self.ic1 + self.a3 * v3;
        self.ic1 = 2.0 * v1 - self.ic1;
        self.ic2 = 2.0 * v2 - self.ic2;
        (v2, v1, x - self.k * v1 - v2)
    }
}

/// The channel filter, stereo.
#[derive(Clone, Debug)]
pub struct ChannelFilter {
    pub p: FilterParams,
    sr: f64,
    knob: f64,
    mode: FilterMode,
    st: [[Svf; 2]; 2],
}

impl ChannelFilter {
    pub fn new(sr: f64, p: FilterParams) -> ChannelFilter {
        ChannelFilter { p, sr, knob: 0.5, mode: FilterMode::Off, st: [[Svf::default(); 2]; 2] }
    }
    /// Sets the rate; the knob's cutoffs are worked out again.
    pub fn set_rate(&mut self, sr: f64) {
        if sr != self.sr {
            self.sr = sr;
            let k = self.knob;
            self.knob = f64::NAN;
            self.set_knob(k);
        }
    }
    pub fn set_knob(&mut self, k: f64) {
        if k == self.knob {
            return;
        }
        self.knob = k;
        let m = self.p.mode(k);
        let (hz, high) = match m {
            FilterMode::Off => (0.0, false),
            FilterMode::LowPass { hz, .. } => (hz, false),
            FilterMode::HighPass { hz, .. } => (hz, true),
        };
        if m != FilterMode::Off {
            for ch in &mut self.st {
                for (s, f) in ch.iter_mut().enumerate() {
                    f.set(self.sr, self.p.section_hz(hz, s, high), self.p.q[s]);
                }
            }
        }
        self.mode = m;
    }
    #[inline]
    pub fn process(&mut self, l: f64, r: f64) -> (f64, f64) {
        let (high, wet) = match self.mode {
            FilterMode::Off => return (l, r),
            FilterMode::LowPass { wet, .. } => (false, wet),
            FilterMode::HighPass { wet, .. } => (true, wet),
        };
        let mut o = [l, r];
        for (ch, v) in self.st.iter_mut().zip(o.iter_mut()) {
            let dry = *v;
            for s in ch.iter_mut() {
                let (lo, _, hi) = s.tick(*v);
                *v = if high { hi } else { lo };
            }
            *v = wet * *v + (1.0 - wet) * dry;
        }
        (o[0], o[1])
    }
}

// ---- dry/wet law ----------------------------------------------------------------------------------

/// A dry/wet law: the dry and wet gains for a knob position x (0..1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DryWetLaw {
    /// Linear crossfade (`1 - x`, `x`): matches Group-mode FX dry/wet mix.
    Linear,
    /// cos/sin, equal power.
    EqualPower,
    /// cos²/sin²: dry + wet = 1 (a raised-cosine crossfade).
    RaisedCosine,
    /// Dry flat up to `knee`, then falling as ((1-x)/(1-knee))^dry_pow; wet 1-(1-x)^wet_pow.
    /// The 8 Nov FX capture measured knee 0.5, dry_pow 2, wet_pow 2 for delays and reverbs.
    Knee { knee: f64, dry_pow: f64, wet_pow: f64 },
    /// Dry (1-x)^dry_pow, wet 1-(1-x)^wet_pow (the 8 Nov capture's law for the other effects).
    Power { dry_pow: f64, wet_pow: f64 },
}

impl DryWetLaw {
    pub fn gains(self, x: f64) -> (f64, f64) {
        let x = x.clamp(0.0, 1.0);
        match self {
            DryWetLaw::Linear => (1.0 - x, x),
            DryWetLaw::EqualPower => ((x * PI / 2.0).cos(), (x * PI / 2.0).sin()),
            DryWetLaw::RaisedCosine => {
                let c = (x * PI / 2.0).cos();
                (c * c, 1.0 - c * c)
            }
            DryWetLaw::Knee { knee, dry_pow, wet_pow } => {
                let dry = if x <= knee { 1.0 } else { ((1.0 - x) / (1.0 - knee).max(1e-9)).powf(dry_pow) };
                (dry, 1.0 - (1.0 - x).powf(wet_pow))
            }
            DryWetLaw::Power { dry_pow, wet_pow } => ((1.0 - x).powf(dry_pow), 1.0 - (1.0 - x).powf(wet_pow)),
        }
    }
}

// ---- limiter --------------------------------------------------------------------------------------

/// The fit parameters of the master limiter. Values fitted to Harvesta's current Classic limiter
/// (`dsp_bench.rs`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LimiterParams {
    /// Ceiling (dBFS) the output peak is held under.
    pub ceiling_db: f64,
    /// Soft knee width below the ceiling (dB; 0 = hard).
    pub knee_db: f64,
    /// Look-ahead (ms): the output delay, and the length of the gain ramp before a peak.
    pub lookahead_ms: f64,
    /// Release time constant of the gain reduction (ms, in dB).
    pub release_ms: f64,
}

impl Default for LimiterParams {
    fn default() -> Self {
        LIMITER_FIT
    }
}

/// The fit to Harvesta's current Classic limiter (`dsp_bench::fit_limiter`).
pub const LIMITER_FIT: LimiterParams = LimiterParams { ceiling_db: 0.0, knee_db: 0.0, lookahead_ms: 0.68, release_ms: 280.0 };

/// Longest look-ahead the limiter supports (samples).
pub const LIMITER_MAX_LOOKAHEAD: usize = 512;

impl LimiterParams {
    /// Static curve: the gain (dB, <= 0) for an input peak level (dBFS).
    pub fn static_gain_db(&self, in_db: f64) -> f64 {
        let (t, w) = (self.ceiling_db, self.knee_db.max(0.0));
        if w > 0.0 && in_db > t - w && in_db < t + w {
            // quadratic knee (Reiss & McPherson / Giannoulis et al.)
            let x = in_db - t + w;
            -(x * x) / (4.0 * w)
        } else if in_db >= t + w || (w == 0.0 && in_db > t) {
            t - in_db
        } else {
            0.0
        }
    }
    /// The linear gain a peak needs.
    #[inline]
    fn need(&self, peak: f64, ceiling: f64) -> f64 {
        if self.knee_db <= 0.0 {
            if peak > ceiling {
                ceiling / peak
            } else {
                1.0
            }
        } else {
            10f64.powf(self.static_gain_db(20.0 * peak.max(1e-12).log10()) / 20.0)
        }
    }
}

/// Stereo-linked look-ahead peak limiter: the gain each sample needs, held at its minimum over
/// the look-ahead window, released smoothly (in dB), then averaged over the window, so the gain
/// ramps down before a peak and the peak never passes the ceiling.
#[derive(Clone, Debug)]
pub struct Limiter {
    pub p: LimiterParams,
    n: usize,
    rel: f64,
    ceiling: f64,
    delay: Box<[[f64; 2]; LIMITER_MAX_LOOKAHEAD]>,
    need: Box<[f64; LIMITER_MAX_LOOKAHEAD]>,
    smooth: Box<[f64; LIMITER_MAX_LOOKAHEAD]>,
    idx: usize,
    r: f64,
    g: f64,
}

impl Limiter {
    pub fn new(sr: f64, p: LimiterParams) -> Limiter {
        let mut l = Limiter {
            p,
            n: 1,
            rel: 0.0,
            ceiling: 1.0,
            delay: Box::new([[0.0; 2]; LIMITER_MAX_LOOKAHEAD]),
            need: Box::new([1.0; LIMITER_MAX_LOOKAHEAD]),
            smooth: Box::new([1.0; LIMITER_MAX_LOOKAHEAD]),
            idx: 0,
            r: 1.0,
            g: 1.0,
        };
        l.set_rate(sr);
        l
    }
    /// Sets the rate; the look-ahead length changes only when the rate does (no allocation).
    pub fn set_rate(&mut self, sr: f64) {
        self.n = ((self.p.lookahead_ms * 1e-3 * sr).round() as usize).clamp(1, LIMITER_MAX_LOOKAHEAD);
        self.rel = (-1.0 / (self.p.release_ms.max(0.001) * 1e-3 * sr)).exp();
        self.ceiling = 10f64.powf(self.p.ceiling_db / 20.0);
    }
    /// The output delay (samples).
    pub fn latency(&self) -> usize {
        self.n - 1
    }
    /// The gain now (linear, <= 1).
    pub fn gain(&self) -> f64 {
        self.g
    }
    /// The gain reduction now (dB, <= 0).
    pub fn reduction_db(&self) -> f64 {
        20.0 * self.g.max(1e-12).log10()
    }
    #[inline]
    pub fn process(&mut self, l: f64, r: f64) -> (f64, f64) {
        self.process_with_peak(l, r, l.abs().max(r.abs()))
    }
    /// Processes `(l, r)` using an externally measured (e.g., 4x oversampled true-peak) detector level.
    #[inline]
    pub fn process_with_peak(&mut self, l: f64, r: f64, measured_peak: f64) -> (f64, f64) {
        let n = self.n;
        let i = self.idx;
        let need = self.p.need(measured_peak.max(l.abs().max(r.abs())), self.ceiling);
        self.need[i] = need;
        let mut held = need;
        for j in 0..n {
            held = held.min(self.need[j]);
        }
        // release in dB, instant attack (the window average below makes the ramp)
        self.r = if held < self.r {
            held
        } else if self.r >= 1.0 {
            1.0
        } else {
            let rd = self.r.ln();
            (self.rel * rd + (1.0 - self.rel) * held.ln()).exp().min(held)
        };
        self.smooth[i] = self.r;
        let mut sum = 0.0;
        for j in 0..n {
            sum += self.smooth[j];
        }
        self.g = sum / n as f64;
        // the oldest sample in the window leaves now
        let out_i = (i + 1) % n;
        let out = if n == 1 { [l, r] } else { self.delay[out_i] };
        self.delay[i] = [l, r];
        self.idx = out_i;
        (out[0] * self.g, out[1] * self.g)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f64 = 44100.0;

    fn tone_db(f: f64, mut proc: impl FnMut(f64) -> f64) -> f64 {
        let n = (SR * 1.0) as usize;
        let (mut a, mut b) = (0.0, 0.0);
        for i in 0..n {
            let x = (2.0 * PI * f * i as f64 / SR).sin();
            let y = proc(x);
            if i > n / 2 {
                a += x * x;
                b += y * y;
            }
        }
        10.0 * (b / a).log10()
    }

    #[test]
    fn rbj_eq_is_flat_at_centre_and_follows_the_knob_law() {
        let e = Eq3::new(SR, EqParams::default());
        for f in [30.0, 200.0, 1000.0, 5000.0, 15000.0] {
            assert!(e.mag_db(f).abs() < 1e-9, "{f}: {}", e.mag_db(f));
        }
        let p = EqParams::default();
        assert_eq!(p.knob_db(0.5), 0.0);
        assert!((p.knob_db(1.0) - p.boost_db).abs() < 1e-12);
        let mut e = Eq3::new(SR, p);
        e.set_knobs(0.25, 0.5, 0.5);
        let got = tone_db(60.0, |x| e.process(x, x).0);
        assert!((got - e.mag_db(60.0)).abs() < 0.05, "{got} vs {}", e.mag_db(60.0));
    }

    #[test]
    fn isolator_is_flat_at_centre_and_matches_its_analytic_response() {
        let p = IsoParams::default();
        for f in [30.0, 200.0, 1000.0, 5000.0, 15000.0] {
            assert!(p.mag_db(SR, [0.5; 3], f).abs() < 1e-9);
        }
        for (knobs, f) in [([0.1, 0.5, 0.5], 60.0), ([0.5, 0.9, 0.5], 900.0), ([0.5, 0.5, 0.0], 8000.0), ([1.0, 0.2, 0.7], 300.0)] {
            let mut e = Isolator::new(SR, p);
            e.set(knobs, [false; 3]);
            let got = tone_db(f, |x| e.process(x, x).0);
            let want = p.mag_db(SR, knobs, f);
            assert!((got - want).abs() < 0.05, "{knobs:?} {f}: {got} vs {want}");
        }
        // a kill removes the band
        let mut e = Isolator::new(SR, p);
        e.set([0.5; 3], [true, false, false]);
        assert!(tone_db(25.0, |x| e.process(x, x).0) < -30.0);
    }

    #[test]
    fn filter_is_off_at_centre_and_cuts_each_side() {
        let p = FilterParams::default();
        assert_eq!(p.mode(0.5), FilterMode::Off);
        let FilterMode::LowPass { hz, wet } = p.mode(0.0) else { panic!() };
        assert!((hz - p.lp_lo_hz).abs() < 1e-6 && wet == 1.0);
        let FilterMode::HighPass { hz, .. } = p.mode(1.0) else { panic!() };
        assert!((hz - p.hp_hi_hz).abs() < 1e-6);
        let lp = |k: f64| match p.mode(k) {
            FilterMode::LowPass { hz, .. } => hz,
            _ => f64::NAN,
        };
        assert!(lp(0.1) < lp(0.2) && lp(0.2) < lp(0.4));
        for (k, f) in [(0.1, 2000.0), (0.3, 800.0), (0.49, 15000.0), (0.8, 400.0), (0.52, 30.0)] {
            let mut cf = ChannelFilter::new(SR, p);
            cf.set_knob(k);
            let got = tone_db(f, |x| cf.process(x, x).0);
            let want = p.mag_db(SR, k, f);
            assert!((got - want).abs() < 0.1, "{k} {f}: {got} vs {want}");
        }
    }

    #[test]
    fn svf_stays_stable_under_fast_sweeps() {
        let mut s = Svf::default();
        for i in 0..200_000 {
            let hz = 20.0 * (1000.0f64).powf(((i as f64 * 0.01).sin() + 1.0) / 2.0);
            s.set(SR, hz, 8.0);
            let x = if i % 97 < 48 { 1.0 } else { -1.0 };
            let y = s.tick(x).0;
            assert!(y.is_finite() && y.abs() < 100.0);
        }
    }

    #[test]
    fn dry_wet_laws_hit_their_ends_and_the_measured_points() {
        for law in [DryWetLaw::Linear, DryWetLaw::EqualPower, DryWetLaw::RaisedCosine, DryWetLaw::Knee { knee: 0.5, dry_pow: 2.0, wet_pow: 2.0 }, DryWetLaw::Power { dry_pow: 2.0, wet_pow: 2.0 }] {
            let (d0, w0) = law.gains(0.0);
            let (d1, w1) = law.gains(1.0);
            assert!((d0 - 1.0).abs() < 1e-12 && w0.abs() < 1e-12 && d1.abs() < 1e-12 && (w1 - 1.0).abs() < 1e-12, "{law:?}");
        }
        // 8 Nov capture: wet -7.3 / -2.7 / -0.7 dB at 25 / 50 / 75 %
        let law = DryWetLaw::Knee { knee: 0.5, dry_pow: 2.0, wet_pow: 2.0 };
        for (x, want) in [(0.25, -7.3), (0.5, -2.5), (0.75, -0.6)] {
            let w = 20.0 * law.gains(x).1.log10();
            assert!((w - want).abs() < 0.3, "{x}: {w}");
        }
        assert_eq!(law.gains(0.5).0, 1.0, "dry flat to the centre");
        let (d, w) = DryWetLaw::RaisedCosine.gains(0.37);
        assert!((d + w - 1.0).abs() < 1e-12, "raised cosine sums to one");
    }

    #[test]
    fn limiter_holds_the_ceiling_and_releases() {
        let p = LimiterParams::default();
        assert_eq!(p.static_gain_db(-20.0), 0.0);
        assert!((p.static_gain_db(6.0) - (p.ceiling_db - 6.0)).abs() < 1e-12);
        let soft = LimiterParams { knee_db: 3.0, ..p };
        let mut prev = soft.static_gain_db(-10.0);
        for i in 0..200 {
            let x = -10.0 + i as f64 * 0.1;
            let g = soft.static_gain_db(x);
            assert!(g <= 0.0 && (g - prev).abs() < 0.2, "{x}: {g}");
            prev = g;
        }
        let mut l = Limiter::new(SR, p);
        let mut peak = 0.0f64;
        for i in 0..(SR as usize) {
            // quiet, then a +12 dB burst: the look-ahead must catch its first peak too
            let a = if i < 4410 { 0.1 } else { 4.0 };
            let x = a * (2.0 * PI * 1000.0 * i as f64 / SR).sin();
            let (y, _) = l.process(x, x);
            peak = peak.max(y.abs());
        }
        assert!(20.0 * peak.log10() <= p.ceiling_db + 1e-9, "{}", 20.0 * peak.log10());
        for _ in 0..(SR as usize * 3) {
            l.process(0.01, 0.01);
        }
        assert!(l.reduction_db() > -0.1, "released: {}", l.reduction_db());
    }
}
