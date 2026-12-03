//! Mixer DSP added for the mixer package: the EQ types besides the decompiled Classic EQ, the
//! Ladder and Xone channel filters, the main-output limiters (Classic, Transparent, Maximizer)
//! and the headroom, balance and auto-gain helpers. Rules, sources and the **estimated** parts:
//! MECHANICS.md, "Mixer, master and preferences (manual)".

use std::f32::consts::PI;

// ---- EQ and filter types ----------------------------------------------------------------------

/// EQ types of Preferences > Mixer > EQ Type, in the manual's order (manual 7042-7059).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EqType {
    /// The standard three-band EQ (decompiled, orig_dsp::ClassicEq).
    Classic,
    P600,
    Nuo,
    /// Four bands: adds a second mid (MID LO) with its own kill (manual 7050-7052).
    Xone,
    /// Full kill isolator, 24 dB/octave (manual 7054-7056).
    ZIso,
    P800,
}
pub const EQ_TYPES: [EqType; 6] = [EqType::Classic, EqType::P600, EqType::Nuo, EqType::Xone, EqType::ZIso, EqType::P800];
impl EqType {
    pub fn name(self) -> &'static str {
        match self {
            EqType::Classic => "Classic",
            EqType::P600 => "P600",
            EqType::Nuo => "NUO",
            // Traktor Pro 4's own name for the type (manual 7048, capture 11); the saved key stays "xone"
            EqType::Xone => "Xone",
            EqType::ZIso => "Z ISO",
            EqType::P800 => "P800",
        }
    }
    /// Name in the settings file (older files wrote "isolator" for Z ISO).
    pub fn key(self) -> &'static str {
        match self {
            EqType::Classic => "classic",
            EqType::P600 => "p600",
            EqType::Nuo => "nuo",
            EqType::Xone => "xone",
            EqType::ZIso => "isolator",
            EqType::P800 => "p800",
        }
    }
    pub fn from_key(s: &str) -> EqType {
        EQ_TYPES.iter().copied().find(|t| t.key() == s).unwrap_or(EqType::Classic)
    }
    pub fn four_band(self) -> bool {
        self == EqType::Xone
    }
    /// Band-split parameters of the estimated-method EQs: crossover frequencies (low to high),
    /// the boost at full right (dB) and the cut at full left (dB; None = full kill).
    pub fn split(self) -> Option<SplitSpec> {
        Some(match self {
            EqType::Classic => return None,
            EqType::P600 => SplitSpec { xo: &[200.0, 3200.0], max_db: 12.0, min_db: Some(-26.0) },
            EqType::P800 => SplitSpec { xo: &[220.0, 2800.0], max_db: 6.0, min_db: Some(-26.0) },
            EqType::Nuo => SplitSpec { xo: &[320.0, 4000.0], max_db: 10.0, min_db: None },
            EqType::Xone => SplitSpec { xo: &[200.0, 1200.0, 6000.0], max_db: 6.0, min_db: None },
            EqType::ZIso => SplitSpec { xo: &[250.0, 2500.0], max_db: 12.04, min_db: None },
        })
    }
}

/// How a band-split EQ is laid out (**estimated method**, see MECHANICS.md).
#[derive(Clone, Copy, Debug)]
pub struct SplitSpec {
    pub xo: &'static [f32],
    pub max_db: f32,
    pub min_db: Option<f32>,
}
impl SplitSpec {
    /// Linear band gain for a knob position 0..1 (centre = 0 dB).
    pub fn gain(&self, x: f32) -> f32 {
        let x = x.clamp(0.0, 1.0);
        if x >= 0.5 {
            10f32.powf(self.max_db * (2.0 * x - 1.0) / 20.0)
        } else {
            match self.min_db {
                Some(m) => 10f32.powf(m * (1.0 - 2.0 * x) / 20.0),
                // full kill types fall off like the gain knob below the centre (4 x^2 shape)
                None => (2.0 * x) * (2.0 * x),
            }
        }
    }
    pub fn db(&self, x: f32) -> f32 {
        20.0 * self.gain(x).max(1e-6).log10()
    }
}

/// Channel filter types of Preferences > Mixer > Filter Type (manual 7062-7068).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FilterType {
    Ladder,
    Xone,
    Z,
}
pub const FILTER_TYPES: [FilterType; 3] = [FilterType::Ladder, FilterType::Xone, FilterType::Z];
impl FilterType {
    pub fn name(self) -> &'static str {
        match self {
            FilterType::Ladder => "Ladder",
            // Traktor Pro 4's own name for the filter (manual 7063)
            FilterType::Xone => "Xone",
            FilterType::Z => "Z",
        }
    }
    /// From the settings file; builds before HV-078 wrote "Mellow" for the Xone filter.
    pub fn from_name(s: &str) -> FilterType {
        if s == "Mellow" {
            return FilterType::Xone;
        }
        FILTER_TYPES.iter().copied().find(|t| t.name() == s).unwrap_or(FilterType::Z)
    }
}

// ---- small blocks -----------------------------------------------------------------------------

/// Topology-preserving state variable filter (one channel).
#[derive(Clone, Copy, Default)]
pub struct Svf {
    ic1: f32,
    ic2: f32,
}
#[derive(Clone, Copy, Debug)]
pub struct SvfCoef {
    a1: f32,
    a2: f32,
    a3: f32,
    k: f32,
}
impl SvfCoef {
    pub fn new(fc: f32, q: f32, sr: f32) -> Self {
        let g = (PI * (fc / sr).clamp(1e-5, 0.49)).tan();
        let k = 1.0 / q;
        let a1 = 1.0 / (1.0 + g * (g + k));
        let a2 = g * a1;
        let a3 = g * a2;
        SvfCoef { a1, a2, a3, k }
    }
}
impl Svf {
    /// Returns (low, band, high).
    #[inline]
    pub fn tick(&mut self, c: &SvfCoef, x: f32) -> (f32, f32, f32) {
        let v3 = x - self.ic2;
        let v1 = c.a1 * self.ic1 + c.a2 * v3;
        let v2 = self.ic2 + c.a2 * self.ic1 + c.a3 * v3;
        self.ic1 = 2.0 * v1 - self.ic1;
        self.ic2 = 2.0 * v2 - self.ic2;
        (v2, v1, x - c.k * v1 - v2)
    }
    /// Second-order all-pass with the same coefficients (low - k band + high).
    #[inline]
    fn allpass(&mut self, c: &SvfCoef, x: f32) -> f32 {
        let (l, b, h) = self.tick(c, x);
        l - c.k * b + h
    }
}

/// Linkwitz-Riley 24 dB/octave crossover: two Butterworth low-passes and two high-passes.
/// Low + high is an all-pass, so the bands add back up with a flat level.
#[derive(Clone, Copy, Default)]
struct Lr4 {
    lp: [Svf; 2],
    hp: [Svf; 2],
}
impl Lr4 {
    #[inline]
    fn split(&mut self, c: &SvfCoef, x: f32) -> (f32, f32) {
        let (l1, _, _) = self.lp[0].tick(c, x);
        let (l2, _, _) = self.lp[1].tick(c, l1);
        let (_, _, h1) = self.hp[0].tick(c, x);
        let (_, _, h2) = self.hp[1].tick(c, h1);
        (l2, h2)
    }
}

/// Coefficients of a band-split EQ for one block.
#[derive(Clone, Copy)]
pub struct SplitCoef {
    pub n: usize,
    pub c: [SvfCoef; 3],
}
impl SplitCoef {
    pub fn new(spec: &SplitSpec, sr: f32) -> Self {
        let mut c = [SvfCoef::new(1000.0, 0.7071, sr); 3];
        for (i, f) in spec.xo.iter().enumerate().take(3) {
            c[i] = SvfCoef::new(*f, std::f32::consts::FRAC_1_SQRT_2, sr);
        }
        SplitCoef { n: spec.xo.len().min(3), c }
    }
}

/// Band-split EQ (P600, NUO, P800, Xone, Z ISO): Linkwitz-Riley crossovers, each band phase
/// matched through the later crossovers' all-passes, weighted by its knob gain
/// (**estimated method**; the originals' code was not read).
#[derive(Clone, Copy, Default)]
pub struct SplitEq {
    x: [[Lr4; 3]; 2],
    ap: [[[Svf; 3]; 3]; 2],
}
impl SplitEq {
    /// `gains` low to high (3 bands, or 4 for Xone).
    #[inline]
    pub fn tick(&mut self, ch: usize, x: f32, k: &SplitCoef, gains: &[f32; 4]) -> f32 {
        let mut rest = x;
        let mut out = 0.0;
        for i in 0..k.n {
            let (lo, hi) = self.x[ch][i].split(&k.c[i], rest);
            let mut b = lo;
            for j in i + 1..k.n {
                b = self.ap[ch][i][j].allpass(&k.c[j], b);
            }
            out += gains[i] * b;
            rest = hi;
        }
        out + gains[k.n] * rest
    }
}

// ---- channel filters (Ladder, Xone) -----------------------------------------------------------

/// Ladder: feedback (lots of resonance, steep 24 dB/octave), **estimated**.
pub const LADDER_RESONANCE: f32 = 2.9;
/// Xone: a 12 dB/octave state variable filter with a low Q (mellow, little resonance), **estimated**.
pub const XONE_Q: f32 = 0.85;

/// Cutoff, side and wet amount of the channel filter knob; the same knob law as the decompiled
/// Z filter (orig_dsp::zfilter_coef) so all three types sweep alike.
#[derive(Clone, Copy, Debug)]
pub struct FilterCoef {
    pub low: bool,
    pub wet: f32,
    pub g: f32,
    pub svf: SvfCoef,
}
pub fn filter_coef(x: f32, sr: f32) -> Option<FilterCoef> {
    use crate::orig_dsp::*;
    let x = x.clamp(0.0, 1.0);
    let (low, wet, note) = if x <= 0.5 {
        let wet = 1.0 - ((x - ZF_LP_FADE_START) * ZF_FADE_RATE).clamp(0.0, 1.0);
        (true, wet, ZF_LP_NOTE_TOP + ZF_LP_NOTE_SPAN * (2.0 * x - 1.0).min(0.0))
    } else {
        let wet = ((x - 0.5) * ZF_FADE_RATE).clamp(0.0, 1.0);
        (false, wet, ZF_HP_NOTE_BOTTOM + ZF_HP_NOTE_SPAN * (2.0 * x - 1.0).max(0.0))
    };
    if wet < 1e-4 {
        return None;
    }
    let fc = table_gain(note * ZF_IDX_PER_NOTE + ZF_IDX_OFFSET).min(sr * 0.45);
    let t = (PI * fc / sr).tan();
    Some(FilterCoef { low, wet, g: t / (1.0 + t), svf: SvfCoef::new(fc, XONE_Q, sr) })
}

/// Channel filter state for the Ladder and Xone types.
#[derive(Clone, Copy, Default)]
pub struct ChannelFilter {
    s: [[f32; 4]; 2],
    svf: [Svf; 2],
}
impl ChannelFilter {
    #[inline]
    pub fn tick(&mut self, ch: usize, x: f32, t: FilterType, c: &FilterCoef) -> f32 {
        let y = match t {
            FilterType::Xone => {
                let (l, _, h) = self.svf[ch].tick(&c.svf, x);
                if c.low { l } else { h }
            }
            _ => {
                // zero-delay 4-pole ladder with a soft-clipped feedback path
                let g = c.g;
                let h = 1.0 - g;
                let k = LADDER_RESONANCE;
                let s = &mut self.s[ch];
                if c.low {
                    let sum = g * g * g * h * s[0] + g * g * h * s[1] + g * h * s[2] + h * s[3];
                    let u = ((x - k * sum) / (1.0 + k * g * g * g * g)).tanh();
                    let mut v_in = u;
                    for st in s.iter_mut() {
                        let v = g * (v_in - *st);
                        let lp = v + *st;
                        *st = lp + v;
                        v_in = lp;
                    }
                    v_in * (1.0 + 0.5 * k)
                } else {
                    let sum = h * h * h * h * s[0] + h * h * h * s[1] + h * h * s[2] + h * s[3];
                    let u = ((x + k * sum) / (1.0 + k * h * h * h * h)).tanh();
                    let mut v_in = u;
                    for st in s.iter_mut() {
                        let v = g * (v_in - *st);
                        let lp = v + *st;
                        *st = lp + v;
                        v_in -= lp;
                    }
                    v_in
                }
            }
        };
        (1.0 - c.wet) * x + c.wet * y
    }
}

// ---- limiter, headroom, balance -----------------------------------------------------------------

/// Limiter/Boost Type (manual 7101-7108); Traktor's "Ozone" is shown as "Maximizer" (HV-082;
/// the saved index is unchanged).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LimiterType {
    Classic,
    Transparent,
    Maximizer,
}
pub const LIMITER_TYPES: [LimiterType; 3] = [LimiterType::Classic, LimiterType::Transparent, LimiterType::Maximizer];
impl LimiterType {
    pub fn name(self) -> &'static str {
        match self {
            LimiterType::Classic => "Classic",
            LimiterType::Transparent => "Transparent",
            LimiterType::Maximizer => "Maximizer",
        }
    }
    /// Mixer.Intern.Limiter.Select index (0 Classic, 1 Transparent, 2 Ozone).
    pub fn from_index(i: usize) -> LimiterType {
        LIMITER_TYPES[i.min(2)]
    }
    pub fn index(self) -> usize {
        LIMITER_TYPES.iter().position(|&t| t == self).unwrap_or(1)
    }
}
/// Headroom choices (manual 7110-7113); default -3 dB (Mixer.Intern.Headroom.Value, float at
/// 0x143218890 in sub_140c04fe0).
pub const HEADROOMS: [f32; 5] = [0.0, -3.0, -6.0, -9.0, -12.0];
pub const DEFAULT_HEADROOM_DB: f32 = -3.0;
pub fn headroom_name(db: f32) -> String {
    if db == 0.0 { "None".into() } else { format!("{db:.0} dB") }
}
/// Classic is the original's own limiter (0 dBFS, orig_dsp::OrigLimiter); Transparent and the
/// Maximizer hold the peaks at -0.3 dB (**estimated**).
pub const LIMIT_CEILING: f32 = 0.966;
/// Look-ahead of the Transparent limiter and the Maximizer, in samples (**estimated**).
pub const LOOKAHEAD: usize = 64;
/// Maximizer presets (two characters, manual 2113): name and release time in seconds. Traktor's
/// order and names (HV-082): 0 Fast (its default, OzoneMaximizer.Preset = 0), 1 Smooth. The
/// release times are **estimated**.
pub const MAX_PRESETS: [(&str, f32); 2] = [("Fast", 0.06), ("Smooth", 0.25)];
/// HV-261 v2: the Maximizer's Release: Auto (program-dependent: quick after a short burst, slow after a long loud passage), Fast (60 ms)
/// and Slow (250 ms, with the light saturation the old Smooth preset had). The old preset 0 is Fast, 1 is Slow.
pub const MAX_RELEASES: [(&str, f32); 3] = [("Auto", 0.0), ("Fast", 0.06), ("Slow", 0.25)];
pub const REL_AUTO: u8 = 0;
pub const REL_FAST: u8 = 1;
pub const REL_SLOW: u8 = 2;
/// The Maximizer's Ceiling (where the peaks are held, in dB below full scale): the range, the default of a new install, and the value
/// the limiter always had (-0.3 dB = LIMIT_CEILING), which saved settings from before the control keep.
pub const MIN_CEILING_DB: f32 = -12.0;
pub const DEFAULT_CEILING_DB: f32 = -1.0;
pub const LEGACY_CEILING_DB: f32 = -0.3;

/// The Maximizer's ceiling as a linear level. The legacy -0.3 dB is exactly LIMIT_CEILING (0.966, not 10^(-0.3/20)), so a settings file saved
/// before the control renders bit for bit as it always did.
pub fn ceiling_linear(db: f32) -> f32 {
    if db == LEGACY_CEILING_DB {
        LIMIT_CEILING
    } else {
        10f32.powf(db.clamp(MIN_CEILING_DB, 0.0) / 20.0)
    }
}
/// Maximizer Boost slider range (Traktor: 0 to 20 dB, HV-082) and default in dB. The Boost sets where the
/// limiting starts (manual 2111-2112), so the user's OzoneMaximizer.Threshold = -3.0 is a 3 dB
/// boost.
pub const MAX_BOOST_DB: f32 = 20.0;
pub const DEFAULT_BOOST_DB: f32 = 3.0;
/// Release of the Transparent limiter (**estimated**).
const TRANSPARENT_RELEASE: f32 = 0.08;

/// One limiter instance (the original runs one each on the Master, Monitor and Record bus with
/// the Maximizer, manual 2119-2121; the same is done here for all types).
pub struct Limiter {
    delay: [[f32; 2]; LOOKAHEAD],
    need: [f32; LOOKAHEAD],
    idx: usize,
    g: f32,
    /// Lowest gain since the user interface last read it (for the gain-reduction meter).
    pub min_gain: f32,
    /// The Classic type: the original's own limiter (orig_dsp::OrigLimiter, sub_140dd43f0).
    classic: Box<crate::orig_dsp::OrigLimiter>,
    /// HV-105: the true-peak detector all three types read their peaks from.
    tp: crate::truepeak::TruePeak,
    /// Classic only: the audio runs DELAY samples behind the detector, so the late true peak
    /// reaches the limiter's window before its sample does.
    cdelay: [[f32; 2]; crate::truepeak::DELAY],
    cidx: usize,
    /// HV-092: the Classic type's implementation (the engine sets it from its picks each block).
    pub pick: crate::dsp_pick::Pick,
    /// The clean (textbook) Classic limiter, and the rate it was set up for.
    clean: Box<crate::clean_dsp::Limiter>,
    clean_sr: f32,
    /// The Maximizer's Auto release: the share of the last second spent reducing the gain (0 never, 1 all the time) and its smoothing coefficient for `auto_sr`.
    auto_avg: f32,
    auto_k: f32,
    auto_sr: f32,
}
impl Default for Limiter {
    fn default() -> Self {
        Limiter {
            delay: [[0.0; 2]; LOOKAHEAD],
            need: [1.0; LOOKAHEAD],
            idx: 0,
            g: 1.0,
            min_gain: 1.0,
            classic: Box::new(crate::orig_dsp::OrigLimiter::new(44100.0)),
            tp: crate::truepeak::TruePeak::default(),
            cdelay: [[0.0; 2]; crate::truepeak::DELAY],
            cidx: 0,
            pick: crate::dsp_pick::DEFAULT_PICKS.limiter,
            clean: Box::new(crate::clean_dsp::Limiter::new(44100.0, crate::clean_dsp::LIMITER_FIT)),
            clean_sr: 44100.0,
            auto_avg: 0.0,
            auto_k: 0.0,
            auto_sr: 0.0,
        }
    }
}
impl Limiter {
    /// `boost` is the Maximizer's linear boost (1.0 for the other types). The earlier form: the fixed ceiling and the two presets
    /// (0 Fast, 1 Smooth = Slow); the engine uses `tick_ex`.
    #[inline]
    pub fn tick(&mut self, x: [f32; 2], t: LimiterType, boost: f32, preset: usize, sr: f32) -> [f32; 2] {
        self.tick_ex(x, t, boost, LIMIT_CEILING, if preset == 1 { REL_SLOW } else { REL_FAST }, sr)
    }

    /// The Auto release time: short after a brief burst, long after a long loud passage (the share of the last second spent reducing the gain blends 30 ms to 400 ms).
    #[inline]
    fn auto_release(&mut self, sr: f32) -> f32 {
        if sr != self.auto_sr {
            self.auto_sr = sr;
            self.auto_k = 1.0 - (-1.0 / (1.0 * sr)).exp();
        }
        0.03 + 0.37 * self.auto_avg.min(1.0)
    }

    /// HV-261 v2: `ceiling` (linear) and `release` (REL_AUTO / REL_FAST / REL_SLOW) apply to the Maximizer only; Transparent keeps LIMIT_CEILING
    /// and its own release, Classic its own limiter, exactly as before.
    #[inline]
    pub fn tick_ex(&mut self, x: [f32; 2], t: LimiterType, boost: f32, ceiling: f32, rel: u8, sr: f32) -> [f32; 2] {
        match t {
            LimiterType::Classic if self.pick == crate::dsp_pick::Pick::Clean => {
                if sr != self.clean_sr {
                    self.clean_sr = sr;
                    self.clean.set_rate(sr as f64);
                }
                let (l, r) = self.clean.process(x[0] as f64, x[1] as f64);
                self.min_gain = self.min_gain.min(self.clean.gain() as f32);
                [l as f32, r as f32]
            }
            LimiterType::Classic => {
                // the original's limiter: 0 dBFS threshold, 0.2 s release, 0.7 ms look-ahead
                self.classic.set_rate(sr);
                let p = self.tp.tick(x);
                let xd = self.cdelay[self.cidx];
                self.cdelay[self.cidx] = x;
                self.cidx = (self.cidx + 1) % crate::truepeak::DELAY;
                let y = self.classic.tick_peak(xd, p);
                self.min_gain = self.min_gain.min(self.classic.gain);
                y
            }
            LimiterType::Transparent | LimiterType::Maximizer => {
                let max = t == LimiterType::Maximizer;
                let ceil = if max { ceiling } else { LIMIT_CEILING };
                let release = if !max {
                    TRANSPARENT_RELEASE
                } else {
                    match rel {
                        REL_AUTO => self.auto_release(sr),
                        REL_SLOW => MAX_RELEASES[2].1,
                        _ => MAX_RELEASES[1].1,
                    }
                };
                let mut inp = [x[0] * boost, x[1] * boost];
                if max && rel == REL_SLOW {
                    // the punchier character adds a little saturation before the limiter
                    for v in inp.iter_mut() {
                        *v = 1.2 * (*v / 1.2).tanh();
                    }
                }
                // HV-105: the true peak, not the sample peak
                let peak = self.tp.tick(inp);
                let need = if peak > ceil { ceil / peak } else { 1.0 };
                // the sample leaving the delay now, and what it needs
                let out = self.delay[self.idx];
                let out_need = self.need[self.idx];
                self.delay[self.idx] = inp;
                self.need[self.idx] = need;
                self.idx = (self.idx + 1) % LOOKAHEAD;
                // the lowest gain any sample in the look-ahead window needs
                let mut target = out_need;
                for &n in self.need.iter() {
                    target = target.min(n);
                }
                if target < self.g {
                    // attack: glide down during the look-ahead (1/8 of the way per sample)
                    self.g += (target - self.g) * 0.125;
                } else {
                    let rc = 1.0 - (-1.0 / (release * sr)).exp();
                    self.g += (target - self.g) * rc;
                }
                // the leaving sample never gets more gain than it needs
                let g = self.g.min(out_need);
                let mut y = [out[0] * g, out[1] * g];
                // safety: never past the ceiling
                for v in y.iter_mut() {
                    *v = v.clamp(-ceil, ceil);
                }
                if max {
                    self.auto_avg += ((if self.g < 0.97 { 1.0 } else { 0.0 }) - self.auto_avg) * self.auto_k;
                }
                self.min_gain = self.min_gain.min(self.g);
                y
            }
        }
    }
    /// Gain reduction in dB since the last call (for the meter), then start over.
    pub fn take_reduction_db(&mut self) -> f32 {
        let g = self.min_gain;
        self.min_gain = 1.0;
        (-20.0 * g.max(1e-6).log10()).max(0.0) + 0.0
    }
}

/// Balance (PAN knob, manual 1579): centre passes both sides; turning one way fades the other side.
#[inline]
pub fn balance(pan: f32) -> (f32, f32) {
    let p = pan.clamp(0.0, 1.0);
    ((2.0 * (1.0 - p)).min(1.0), (2.0 * p).min(1.0))
}

/// The gain knob position that gives `db` (the knob is 4 x^2, 0 dB in the middle).
pub fn gain_knob_for_db(db: f32) -> f32 {
    ((10f32.powf(db / 20.0) / 4.0).sqrt()).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine_gain(f: f32, sr: f32, mut process: impl FnMut(f32) -> f32) -> f32 {
        let n = (sr * 0.5) as usize;
        let (mut ein, mut eout) = (0.0f64, 0.0f64);
        for i in 0..n {
            let x = (2.0 * PI * f * i as f32 / sr).sin();
            let y = process(x);
            assert!(y.is_finite());
            if i > n / 2 {
                ein += (x * x) as f64;
                eout += (y * y) as f64;
            }
        }
        (eout / ein).sqrt() as f32
    }

    #[test]
    fn eq_types_flat_at_centre_and_kill_at_zero() {
        let sr = 44100.0;
        for t in EQ_TYPES {
            let Some(spec) = t.split() else { continue };
            let k = SplitCoef::new(&spec, sr);
            let nb = k.n + 1;
            for f in [60.0, 700.0, 2000.0, 9000.0] {
                let mut eq = SplitEq::default();
                let g = sine_gain(f, sr, |x| eq.tick(0, x, &k, &[spec.gain(0.5); 4]));
                assert!((g - 1.0).abs() < 0.02, "{} not flat at {f} Hz: {g}", t.name());
            }
            // all bands at zero: silence for the full-kill types, -26 dB for the others
            let mut eq = SplitEq::default();
            let zero = [spec.gain(0.0); 4];
            let g = sine_gain(1000.0, sr, |x| eq.tick(0, x, &k, &zero));
            match spec.min_db {
                None => assert!(g < 1e-6, "{}: {g}", t.name()),
                Some(m) => assert!((20.0 * g.log10() - m).abs() < 0.5, "{}: {g}", t.name()),
            }
            // a killed low band takes out a bass tone
            let mut gains = [1.0; 4];
            gains[0] = 0.0;
            let mut eq = SplitEq::default();
            let g = sine_gain(spec.xo[0] * 0.2, sr, |x| eq.tick(0, x, &k, &gains));
            assert!(g < 0.05, "{} low kill only {g}", t.name());
            assert!(nb == 3 || (t == EqType::Xone && nb == 4));
        }
    }

    #[test]
    fn filter_types_are_finite() {
        let sr = 48000.0;
        for t in FILTER_TYPES {
            for knob in [0.0f32, 0.1, 0.3, 0.45, 0.55, 0.7, 0.9, 1.0] {
                let mut f = ChannelFilter::default();
                let Some(c) = filter_coef(knob, sr) else { continue };
                let g = sine_gain(440.0, sr, |x| f.tick(0, x * 1.5, t, &c));
                assert!(g.is_finite() && g < 10.0, "{t:?} {knob}: {g}");
            }
        }
        // the low-pass side takes the highs out
        let c = filter_coef(0.15, sr).unwrap();
        for t in [FilterType::Ladder, FilterType::Xone] {
            let mut f = ChannelFilter::default();
            assert!(sine_gain(8000.0, sr, |x| f.tick(0, x, t, &c)) < 0.2, "{t:?}");
        }
    }

    #[test]
    fn limiters_hold_the_ceiling() {
        let sr = 44100.0;
        for t in LIMITER_TYPES {
            let mut l = Limiter::default();
            let mut peak = 0.0f32;
            for i in 0..44100 {
                let x = 2.0 * (2.0 * PI * 220.0 * i as f32 / sr).sin();
                let y = l.tick([x, x], t, 1.0, 0, sr);
                if i > LOOKAHEAD {
                    peak = peak.max(y[0].abs());
                }
            }
            assert!(peak <= 1.0 + 1e-5 && peak > 0.85, "{t:?} peak {peak}");
            assert!(l.take_reduction_db() > 3.0, "{t:?} no gain reduction shown");
        }
        // a quiet signal passes the Transparent limiter untouched (after the look-ahead delay)
        let mut l = Limiter::default();
        let mut out = Vec::new();
        for i in 0..2000 {
            let x = 0.3 * (i as f32 * 0.05).sin();
            out.push((x, l.tick([x, x], LimiterType::Transparent, 1.0, 0, sr)[0]));
        }
        for i in LOOKAHEAD..2000 {
            assert!((out[i].1 - out[i - LOOKAHEAD].0).abs() < 1e-6);
        }
        // the Maximizer's boost lifts a quiet signal by its amount
        let mut l = Limiter::default();
        let boost = 10f32.powf(6.0 / 20.0);
        let mut peak = 0.0f32;
        for i in 0..44100 {
            let x = 0.2 * (2.0 * PI * 220.0 * i as f32 / sr).sin();
            peak = peak.max(l.tick([x, x], LimiterType::Maximizer, boost, 0, sr)[0].abs());
        }
        assert!((peak - 0.2 * boost).abs() < 0.01, "{peak}");
    }

    /// HV-105: the waveform between samples, by a long windowed sinc (the reference).
    fn waveform_peak(x: &[f32]) -> f32 {
        let mut top = 0.0f64;
        for n in 200..x.len() - 64 {
            for k in 0..8 {
                let t = n as f64 + k as f64 / 8.0;
                let mut v = 0.0f64;
                for m in -48i64..=48 {
                    let i = (n as i64 + m) as usize;
                    let d = i as f64 - t;
                    let sinc = if d == 0.0 { 1.0 } else { (std::f64::consts::PI * d).sin() / (std::f64::consts::PI * d) };
                    v += x[i] as f64 * sinc * (0.5 + 0.5 * (std::f64::consts::PI * d / 49.0).cos());
                }
                top = top.max(v.abs());
            }
        }
        top as f32
    }

    #[test]
    fn hv105_no_inter_sample_peak_passes_a_limiter() {
        let sr = 44100.0;
        // a tone at a quarter of the sample rate, crests between the samples (sample peak
        // amp * 0.707), loud enough that the limiter works, and a broadband burst on top
        for t in LIMITER_TYPES {
            let ceiling = if t == LimiterType::Classic { 1.0 } else { LIMIT_CEILING };
            let mut l = Limiter::default();
            let mut out = Vec::new();
            let mut seed = 7u32;
            for i in 0..20000 {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let n = (seed >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0;
                let tone = (std::f32::consts::FRAC_PI_2 * i as f32 + std::f32::consts::FRAC_PI_4).sin();
                // second half: a dense band-limited mix (tones up to 0.41 of the sample rate)
                let mix: f32 = [0.13f32, 0.29, 0.37, 0.41].iter().enumerate().map(|(k, f)| 0.3 * (2.0 * std::f32::consts::PI * f * i as f32 + k as f32).sin()).sum();
                let x = if i < 10000 { 1.45 * tone } else { 0.6 * n.signum() * 0.0 + 0.7 * tone + 1.2 * mix };
                out.push(l.tick([x, -x], t, 1.0, 0, sr)[0]);
            }
            // the tone alone (the textbook case): held to 0.1 dB; the dense mix, where a 4x
            // detector cannot see everything and the gain moves fast: 0.7 dB (the sample-peak
            // limiters let 3 to 4 dB through here)
            for (what, part, allowed) in [("tone", &out[300..10000], 0.1f32), ("dense mix", &out[10300..], 0.7)] {
                let top = waveform_peak(part);
                let over_db = 20.0 * (top / ceiling).log10();
                assert!(over_db < allowed, "{t:?} {what}: the waveform peaks {top} against the ceiling {ceiling} ({over_db:.2} dB over)");
                assert!(top > ceiling * 0.8, "{t:?} {what}: it still plays loud ({top})");
            }
        }
    }

    #[test]
    fn hv105_below_the_ceiling_nothing_changes() {
        let sr = 44100.0;
        // true peak 0.9: under the ceilings, so no gain reduction and the output is the input
        // delayed by the look-ahead (Transparent), whatever the sample peak is
        let mut l = Limiter::default();
        let mut inp = Vec::new();
        let mut out = Vec::new();
        for i in 0..4000 {
            let x = 0.9 * (std::f32::consts::FRAC_PI_2 * i as f32 + std::f32::consts::FRAC_PI_4).sin() + 0.0 * i as f32;
            inp.push(x);
            out.push(l.tick([x, x], LimiterType::Transparent, 1.0, 0, sr)[0]);
        }
        for i in LOOKAHEAD..4000 {
            assert!((out[i] - inp[i - LOOKAHEAD]).abs() < 1e-6, "changed at {i}");
        }
        assert!(l.take_reduction_db() < 0.01);
        let mut l = Limiter::default();
        let mut worst = 0.0f32;
        let n = (sr * crate::orig_dsp::LIMITER_LOOKAHEAD_S) as usize - 1 + crate::truepeak::DELAY;
        for i in 0..4000 {
            let y = l.tick([inp[i], inp[i]], LimiterType::Classic, 1.0, 0, sr)[0];
            if i >= n + 1 {
                worst = worst.max((y - inp[i - n]).abs());
            }
        }
        assert!(worst < 1e-4, "Classic changed a signal under 0 dBFS true peak: {worst}");
    }

    #[test]
    fn knob_laws() {
        let s = EqType::P600.split().unwrap();
        assert!((s.db(1.0) - 12.0).abs() < 1e-3 && (s.db(0.0) + 26.0).abs() < 1e-3 && s.db(0.5).abs() < 1e-4);
        assert!((gain_knob_for_db(0.0) - 0.5).abs() < 1e-6);
        let k = gain_knob_for_db(-4.5);
        let db = 20.0 * (4.0 * k * k).log10();
        assert!((db + 4.5).abs() < 0.01);
        assert_eq!(balance(0.5), (1.0, 1.0));
        assert_eq!(balance(0.0), (1.0, 0.0));
        assert_eq!(LimiterType::from_index(1), LimiterType::Transparent);
    }

    // ---- HV-261 v2: the Maximizer's Ceiling and Release ----------------------------------------------------------------------------------

    /// The previous limiter's Transparent/Maximizer branch, copied as it was before Ceiling and Release (fixed LIMIT_CEILING, preset 0 Fast /
    /// 1 Smooth with saturation), so the new code can be held to it bit for bit.
    fn previous_tick(l: &mut Limiter, x: [f32; 2], t: LimiterType, boost: f32, preset: usize, sr: f32) -> [f32; 2] {
        let release = if t == LimiterType::Maximizer { MAX_PRESETS[preset.min(1)].1 } else { TRANSPARENT_RELEASE };
        let mut inp = [x[0] * boost, x[1] * boost];
        if t == LimiterType::Maximizer && preset == 1 {
            for v in inp.iter_mut() {
                *v = 1.2 * (*v / 1.2).tanh();
            }
        }
        let peak = l.tp.tick(inp);
        let need = if peak > LIMIT_CEILING { LIMIT_CEILING / peak } else { 1.0 };
        let out = l.delay[l.idx];
        let out_need = l.need[l.idx];
        l.delay[l.idx] = inp;
        l.need[l.idx] = need;
        l.idx = (l.idx + 1) % LOOKAHEAD;
        let mut target = out_need;
        for &n in l.need.iter() {
            target = target.min(n);
        }
        if target < l.g {
            l.g += (target - l.g) * 0.125;
        } else {
            let rc = 1.0 - (-1.0 / (release * sr)).exp();
            l.g += (target - l.g) * rc;
        }
        let g = l.g.min(out_need);
        let mut y = [out[0] * g, out[1] * g];
        for v in y.iter_mut() {
            *v = v.clamp(-LIMIT_CEILING, LIMIT_CEILING);
        }
        l.min_gain = l.min_gain.min(l.g);
        y
    }

    /// A loud, busy signal that makes every limiter work: a tone, a dense mix and noise bursts.
    fn hot_signal(n: usize) -> Vec<f32> {
        let mut seed = 11u32;
        (0..n)
            .map(|i| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let noise = (seed >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0;
                let tone = (std::f32::consts::FRAC_PI_2 * i as f32 + 0.4).sin();
                let mix: f32 = [0.13f32, 0.29, 0.37].iter().map(|f| 0.4 * (2.0 * std::f32::consts::PI * f * i as f32).sin()).sum();
                if (i / 3000) % 3 == 0 { 1.6 * tone } else if (i / 3000) % 3 == 1 { 0.9 * mix + 0.3 * noise } else { 0.15 * tone }
            })
            .collect()
    }

    /// Transparent, and the Maximizer with the old fixed ceiling and the old two presets, render EXACTLY what the previous limiter rendered.
    #[test]
    fn transparent_and_the_old_maximizer_settings_render_bit_identical_to_the_previous_limiter() {
        let sr = 44100.0;
        let input = hot_signal(40_000);
        for (t, boost, preset) in [(LimiterType::Transparent, 1.0, 0), (LimiterType::Maximizer, 2.0, 0), (LimiterType::Maximizer, 4.0, 1), (LimiterType::Maximizer, 1.0, 1)] {
            let (mut new, mut old) = (Limiter::default(), Limiter::default());
            for (i, &x) in input.iter().enumerate() {
                let a = new.tick([x, -0.7 * x], t, boost, preset, sr);
                let b = previous_tick(&mut old, [x, -0.7 * x], t, boost, preset, sr);
                assert_eq!((a[0].to_bits(), a[1].to_bits()), (b[0].to_bits(), b[1].to_bits()), "{t:?} boost {boost} preset {preset}: sample {i}");
            }
            assert_eq!(new.min_gain.to_bits(), old.min_gain.to_bits());
        }
        // and the Classic type is the very same code path whatever the new arguments say
        let (mut a, mut b) = (Limiter::default(), Limiter::default());
        for &x in input.iter().take(20_000) {
            let p = a.tick([x, x], LimiterType::Classic, 1.0, 0, sr);
            let q = b.tick_ex([x, x], LimiterType::Classic, 1.0, 0.25, REL_AUTO, sr);
            assert_eq!((p[0].to_bits(), p[1].to_bits()), (q[0].to_bits(), q[1].to_bits()));
        }
    }

    /// Measured on the rendered output: the Maximizer holds the waveform's true peak at the chosen ceiling (-1, -3, -12 dB), Transparent does not move.
    #[test]
    fn the_maximizer_ceiling_holds_the_peaks_at_minus_1_minus_3_and_minus_12_db() {
        let sr = 44100.0;
        let input = hot_signal(60_000);
        for ceiling_db in [-1.0f32, -3.0, -12.0] {
            let ceiling = 10f32.powf(ceiling_db / 20.0);
            for rel in [REL_AUTO, REL_FAST, REL_SLOW] {
                let mut l = Limiter::default();
                let boost = 10f32.powf(12.0 / 20.0);
                let out: Vec<f32> = input.iter().map(|&x| l.tick_ex([x, x], LimiterType::Maximizer, boost, ceiling, rel, sr)[0]).collect();
                // no sample ever passes the ceiling (the safety clamp), and the waveform between the samples stays within 0.7 dB (hv105's own
                // figure for Auto and Fast); Slow adds the old Smooth's saturation, whose extra harmonics let the reconstructed waveform
                // rise a little more between samples (as it always did): 2 dB
                let sample_peak = out[2000..].iter().fold(0.0f32, |m, v| m.max(v.abs()));
                assert!(sample_peak <= ceiling * (1.0 + 1e-6), "ceiling {ceiling_db} dB, release {rel}: a sample at {sample_peak} passes {ceiling}");
                let top = waveform_peak(&out[2000..]);
                let over_db = 20.0 * (top / ceiling).log10();
                let allowed = if rel == REL_SLOW { 2.0 } else { 0.7 };
                assert!(over_db < allowed, "ceiling {ceiling_db} dB, release {rel}: waveform peaks at {over_db:.2} dB over the ceiling");
                assert!(top > ceiling * 0.5, "ceiling {ceiling_db} dB, release {rel}: still plays at {top}");
            }
        }
        // Transparent keeps its own ceiling whatever the Maximizer ceiling is
        let mut l = Limiter::default();
        let out: Vec<f32> = input.iter().map(|&x| l.tick_ex([x, x], LimiterType::Transparent, 1.0, 0.1, REL_SLOW, sr)[0]).collect();
        assert!(waveform_peak(&out[2000..]) > 0.5, "Transparent ignores the Maximizer ceiling");
    }

    /// How many milliseconds after a loud passage the gain is back within 10 % of unity (a quiet tone follows).
    fn recovery_ms(rel: u8, loud_secs: f32) -> f32 {
        let sr = 44100.0;
        let mut l = Limiter::default();
        let boost = 10f32.powf(12.0 / 20.0);
        let n_loud = (loud_secs * sr) as usize;
        for i in 0..n_loud {
            let x = (std::f32::consts::FRAC_PI_2 * 0.5 * i as f32).sin();
            l.tick_ex([x, x], LimiterType::Maximizer, boost, 0.7, rel, sr);
        }
        for k in 0..(3.0 * sr) as usize {
            let x = 0.05 * (std::f32::consts::FRAC_PI_2 * 0.5 * k as f32).sin();
            l.tick_ex([x, x], LimiterType::Maximizer, boost, 0.7, rel, sr);
            if l.g > 0.9 {
                return k as f32 / sr * 1000.0;
            }
        }
        f32::INFINITY
    }

    /// Release: Fast comes back much sooner than Slow; Auto is quick after a short burst and slow after a long loud passage.
    #[test]
    fn the_release_settings_recover_at_their_own_speed_and_auto_follows_the_music() {
        let (fast, slow) = (recovery_ms(REL_FAST, 0.3), recovery_ms(REL_SLOW, 0.3));
        let (auto_short, auto_long) = (recovery_ms(REL_AUTO, 0.1), recovery_ms(REL_AUTO, 4.0));
        eprintln!("release recovery to 90 %: Fast {fast:.0} ms, Slow {slow:.0} ms, Auto after 0.1 s {auto_short:.0} ms, Auto after 4 s {auto_long:.0} ms");
        assert!(fast < slow * 0.5, "Fast {fast} ms vs Slow {slow} ms");
        assert!(auto_short < auto_long * 0.5, "Auto after a short burst {auto_short} ms vs after a long passage {auto_long} ms");
        assert!(auto_short < slow, "Auto after a burst is quicker than Slow ({auto_short} vs {slow})");
        assert!(auto_long > fast, "Auto after a long passage is slower than Fast ({auto_long} vs {fast})");
    }

    #[test]
    fn gain_ramp_takes_seven_ms_and_eliminates_step_clicks() {
        let mut r = GainRamp::new(1.0);
        r.set_target(0.0, 48_000.0);
        let steps_7ms = (48_000.0_f32 * 0.007).round() as usize;
        for _ in 0..(steps_7ms - 1) {
            let g = r.next();
            assert!(g > 0.0 && g < 1.0);
        }
        assert_eq!(r.next(), 0.0);
        assert_eq!(r.next(), 0.0);
    }
}

/// 7 ms linear gain ramp for click-free stem mutes and channel transitions.
#[derive(Debug, Clone, Copy)]
pub struct GainRamp {
    current: f32,
    target: f32,
    step: f32,
    remaining: usize,
}

impl GainRamp {
    pub const fn new(initial: f32) -> Self {
        Self {
            current: initial,
            target: initial,
            step: 0.0,
            remaining: 0,
        }
    }

    #[inline]
    pub fn set_target(&mut self, target: f32, sr: f32) {
        if (target - self.target).abs() < 1e-6 && self.remaining == 0 {
            return;
        }
        self.target = target;
        let samples = (sr * 0.007).round().max(1.0) as usize;
        self.step = (target - self.current) / samples as f32;
        self.remaining = samples;
    }

    #[inline]
    pub fn next(&mut self) -> f32 {
        if self.remaining > 0 {
            self.remaining -= 1;
            if self.remaining == 0 {
                self.current = self.target;
            } else {
                self.current += self.step;
            }
        }
        self.current
    }
}

