//! Mixer DSP rebuilt from the original's decompiled code (see MECHANICS.md for every address).
//! Written from the mechanics sheet: Classic EQ, the channel filter (ZFilter) and the effect
//! dry/wet law.

use std::f32::consts::PI;

// ---- gain table: sub_1404de380 --------------------------------------------------------------
/// The original fills a 2400-entry table with gain = 2^(i/60 - 20) (1/60 octave per step,
/// 2.0 @0x143179410, 1/60 @0x1431793d8, 20.0 @0x143212070) and reads it with linear interpolation.
pub const TABLE_STEPS_PER_OCTAVE: f32 = 60.0;
pub const TABLE_OFFSET_OCTAVES: f32 = 20.0;
pub const TABLE_LEN: f32 = 2400.0;

pub fn table_gain(idx: f32) -> f32 {
    if idx < 0.0 {
        0.0
    } else {
        2f32.powf(idx.min(TABLE_LEN) / TABLE_STEPS_PER_OCTAVE - TABLE_OFFSET_OCTAVES)
    }
}

// ---- Classic EQ: EQClassic, vftable 0x143ff2aa0 ---------------------------------------------
/// Knob -> table index (sub_140dbce10): below 0.5 (@0x143172040) idx = 239.17882 x + 1080.41064,
/// from 0.5 up idx = 119.58941 x + 1140.20532 (@0x143ff2b5c/60/58/64).
pub const EQ_IDX_LOW_SLOPE: f32 = 239.17882;
pub const EQ_IDX_LOW_OFFSET: f32 = 1080.41064;
pub const EQ_IDX_HIGH_SLOPE: f32 = 119.58941;
pub const EQ_IDX_HIGH_OFFSET: f32 = 1140.20532;
/// Filter coefficients = constant / sample rate (sub_140dbcb70, @0x143ff2b68 / 0x143ff2b6c),
/// i.e. about 2*pi*525 Hz and 2*pi*1050 Hz.
pub const EQ_STAGE1_K: f32 = 3298.575;
pub const EQ_STAGE2_K: f32 = 6597.15;
/// Gain changes glide over 128 samples (sub_140dbd1e0: 0x80 steps of 1/128 @0x14318371c).
pub const EQ_GLIDE_SAMPLES: i32 = 128;
/// Added to the low-pass state to avoid denormals (@0x143184b28).
pub const DENORMAL: f32 = 1e-12;

/// Per-stage band gain for a knob position: 0.2509 (-12 dB) .. 1.0 .. 1.9952 (+6 dB).
/// The two cascaded stages square it: -24 dB .. +12 dB in total.
pub fn classic_eq_gain(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    let idx = if x >= 0.5 {
        x * EQ_IDX_HIGH_SLOPE + EQ_IDX_HIGH_OFFSET
    } else {
        x * EQ_IDX_LOW_SLOPE + EQ_IDX_LOW_OFFSET
    };
    table_gain(idx)
}

/// Two cascaded state-variable filters (damping 2) whose low, band and high outputs are
/// weighted by the band gains (sub_140dbcbb0). The band gain is stored doubled, because with
/// damping 2 the input equals high + 2*band + low.
#[derive(Clone, Copy, Default)]
pub struct ClassicEq {
    /// per channel: band1, low1, band2, low2
    s: [[f32; 4]; 2],
    /// current gains low, mid(x2), high
    g: [f32; 3],
    step: [f32; 3],
    left: i32,
    target: [f32; 3],
    init: bool,
}

impl ClassicEq {
    /// Knob values (0..1) and kills, in high/mid/low order as the mixer keeps them.
    pub fn set(&mut self, eq: [f32; 3], kill: [bool; 3]) {
        let g = |b: usize| if kill[b] { 0.0 } else { classic_eq_gain(eq[b]) };
        let t = [g(2), 2.0 * g(1), g(0)];
        if !self.init {
            self.g = t;
            self.target = t;
            self.init = true;
            return;
        }
        if t != self.target {
            self.target = t;
            for i in 0..3 {
                self.step[i] = (t[i] - self.g[i]) / EQ_GLIDE_SAMPLES as f32;
            }
            self.left = EQ_GLIDE_SAMPLES;
        }
    }

    /// Advance the gain glide by one frame (once for both channels, as the original does).
    #[inline]
    pub fn frame(&mut self) {
        if self.left > 0 {
            self.left -= 1;
            for i in 0..3 {
                self.g[i] += self.step[i];
            }
            if self.left == 0 {
                self.g = self.target;
            }
        }
    }

    #[inline]
    pub fn tick(&mut self, ch: usize, x: f32, c1: f32, c2: f32) -> f32 {
        let [gl, gm, gh] = self.g;
        let s = &mut self.s[ch];
        // stage 1
        let (bp, lp) = (s[0], s[1]);
        let hp = x - (bp + bp + lp);
        let y = gh * hp + gm * bp + gl * lp;
        let nbp = c1 * hp + bp;
        s[0] = nbp;
        s[1] = nbp * c1 + DENORMAL + lp;
        // stage 2
        let (bp2, lp2) = (s[2], s[3]);
        let hp2 = y - (bp2 + bp2 + lp2);
        let out = gh * hp2 + gm * bp2 + gl * lp2;
        let nbp2 = c2 * hp2 + bp2;
        s[2] = nbp2;
        s[3] = nbp2 * c2 + DENORMAL + lp2;
        out
    }
}

// ---- channel filter: ZFilter, vftable 0x143ff0ec0, process sub_140d9ff80 --------------------
/// Low-pass side (knob <= 0.5): note = 131 + 88 * (2x - 1)   (@0x143ff22c4, @0x143219bd0)
pub const ZF_LP_NOTE_TOP: f32 = 131.0;
pub const ZF_LP_NOTE_SPAN: f32 = 88.0;
/// High-pass side (knob > 0.5): note = 30 + 82 * (2x - 1)    (@0x143184be8, @0x143ff22c0)
pub const ZF_HP_NOTE_BOTTOM: f32 = 30.0;
pub const ZF_HP_NOTE_SPAN: f32 = 82.0;
/// Note -> table index: idx = note * 5 + 1381.8816 (@0x143184bd0, @0x1433141b4), so the table
/// gives the cutoff in Hz (8.1758 * 2^(note/12), a MIDI note number).
pub const ZF_IDX_PER_NOTE: f32 = 5.0;
pub const ZF_IDX_OFFSET: f32 = 1381.8816;
/// Wet amount fades in over 0.04 of knob travel next to the centre: (x - 0.46) * 25 on the
/// low-pass side, (x - 0.5) * 25 on the high-pass side (@0x143ff2284, @0x14317946c).
pub const ZF_LP_FADE_START: f32 = 0.46;
pub const ZF_FADE_RATE: f32 = 25.0;
/// Fixed resonance feedback and output make-up gain (@0x143ff22e0 = 0.252, @0x143ff22b0 = 1.252).
pub const ZF_RESONANCE: f32 = 0.252;
pub const ZF_MAKEUP: f32 = 1.252;
/// tan() approximation: w + w^3/3 + 0.1333333 w^5 (@0x143184b44, @0x143ff2270).
pub const ZF_TAN3: f32 = 0.33333331;
pub const ZF_TAN5: f32 = 0.1333333;

#[derive(Clone, Copy)]
pub struct ZFilterCoef {
    pub low: bool,
    pub wet: f32,
    pub g: f32,
}

pub fn zfilter_coef(x: f32, sr: f32) -> Option<ZFilterCoef> {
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
    let fc = table_gain(note * ZF_IDX_PER_NOTE + ZF_IDX_OFFSET);
    // the original scales by a per-sample-rate factor; pi / sr gives the usual prewarp (inferred)
    let w = fc * PI / sr;
    let w3 = w * w * w;
    let t = w3 * w * w * ZF_TAN5 + w3 * ZF_TAN3 + w;
    Some(ZFilterCoef { low, wet, g: t / (1.0 + t) })
}

/// 4-pole zero-delay ladder (low-pass or high-pass) with fixed feedback.
#[derive(Clone, Copy, Default)]
pub struct ZFilter {
    s: [[f32; 4]; 2],
}

impl ZFilter {
    #[inline]
    pub fn tick(&mut self, ch: usize, x: f32, c: &ZFilterCoef) -> f32 {
        let g = c.g;
        let k = ZF_RESONANCE;
        let s = &mut self.s[ch];
        let y4 = if c.low {
            let h = 1.0 - g;
            let sum = g * g * g * h * s[0] + g * g * h * s[1] + g * h * s[2] + h * s[3];
            let u = (x - k * sum) / (1.0 + k * g * g * g * g);
            let mut v_in = u;
            for st in s.iter_mut() {
                let v = g * (v_in - *st);
                let lp = v + *st;
                *st = lp + v;
                v_in = lp;
            }
            v_in
        } else {
            let h = 1.0 - g;
            let sum = h * h * h * h * s[0] + h * h * h * s[1] + h * h * s[2] + h * s[3];
            let u = (x + k * sum) / (1.0 + k * h * h * h * h);
            let mut v_in = u;
            for st in s.iter_mut() {
                let v = g * (v_in - *st);
                let lp = v + *st;
                *st = lp + v;
                v_in -= lp;
            }
            v_in
        };
        (1.0 - c.wet) * x + c.wet * ZF_MAKEUP * y4
    }
}

// ---- effect dry/wet: sub_140e2e730 ----------------------------------------------------------
/// dry = cos^2(x * pi/2), wet = cos^2((1 - x) * pi/2) (pi/2 @0x1431e5198, 1.0 @0x143172058).
pub fn dry_wet(x: f32) -> (f32, f32) {
    let x = x.clamp(0.0, 1.0);
    let d = (x * PI * 0.5).cos();
    let w = ((1.0 - x) * PI * 0.5).cos();
    (d * d, w * w)
}

// ---- main-output limiter (NI::FXCORE::Limiter) -------------------------------------------------
//
// Defaults from its constructor sub_140dd43a0: threshold 1.0 (0 dBFS), release 0.2 s, look-ahead
// 0.0007 s. Set-up sub_140dd4660: release coefficient exp(-1 / (sr * release)), look-ahead
// length N = sr * look-ahead samples, smoothing window w[k] = (1 - cos(2 pi k / N)) / N.
// Per sample sub_140dd43f0: the sample's peak max(|L|,|R|) + 1e-18 is held over the look-ahead
// window; the envelope follows max(threshold, held peak) at once and falls back towards the
// threshold with the release coefficient; the window-smoothed envelope s gives the gain
// threshold / s, applied to the sample leaving the look-ahead delay.

pub const LIMITER_THRESHOLD: f32 = 1.0;
pub const LIMITER_RELEASE_S: f32 = 0.2;
pub const LIMITER_LOOKAHEAD_S: f32 = 0.0007;
const LIM_MAX: usize = 512;

pub struct OrigLimiter {
    n: usize,
    rel: f32,
    sr: f32,
    cur: usize,
    prev: usize,
    peak: [f32; LIM_MAX],
    env: [f32; LIM_MAX],
    dl: [[f32; 2]; LIM_MAX],
    win: [f32; LIM_MAX],
    hold: f32,
    hold_idx: usize,
    rescan: bool,
    /// Gain applied to the last sample (for the gain-reduction meter).
    pub gain: f32,
}

impl OrigLimiter {
    pub fn new(sr: f32) -> Self {
        let mut l = OrigLimiter {
            n: 1,
            rel: 0.0,
            sr: 0.0,
            cur: 1,
            prev: 0,
            peak: [0.0; LIM_MAX],
            env: [0.0; LIM_MAX],
            dl: [[0.0; 2]; LIM_MAX],
            win: [0.0; LIM_MAX],
            hold: 0.0,
            hold_idx: 0,
            rescan: true,
            gain: 1.0,
        };
        l.set_rate(sr);
        l
    }

    /// sub_140dd4660: clear and size everything for a sample rate.
    pub fn set_rate(&mut self, sr: f32) {
        if (sr - self.sr).abs() < 0.5 {
            return;
        }
        self.sr = sr;
        self.rel = (-1.0 / (sr * LIMITER_RELEASE_S)).exp();
        self.n = ((sr * LIMITER_LOOKAHEAD_S) as usize).clamp(1, LIM_MAX);
        self.peak = [0.0; LIM_MAX];
        self.env = [0.0; LIM_MAX];
        self.dl = [[0.0; 2]; LIM_MAX];
        let inv = 1.0 / self.n as f32;
        let w = inv * std::f32::consts::TAU;
        for k in 0..self.n {
            self.win[k] = (1.0 - (k as f32 * w).cos()) * inv;
        }
        self.prev = 0;
        self.cur = 1 % self.n;
        self.hold = 0.0;
        self.hold_idx = 0;
        self.rescan = true;
    }

    /// sub_140dd43f0, one stereo sample.
    #[inline]
    pub fn tick(&mut self, x: [f32; 2]) -> [f32; 2] {
        self.tick_peak(x, x[0].abs().max(x[1].abs()))
    }

    /// As `tick`, with this sample's peak given (HV-105: a true peak, never under the sample
    /// peak). The one change to the original's limiter is where its peak comes from.
    #[inline]
    pub fn tick_peak(&mut self, x: [f32; 2], peak: f32) -> [f32; 2] {
        let t = LIMITER_THRESHOLD;
        let n = self.n;
        let prev = self.prev;
        let cur = self.cur;
        self.prev = cur;
        let next = if cur + 1 < n { cur + 1 } else { 0 };
        self.cur = next;
        self.dl[cur] = x;
        let p = peak + 1e-18;
        self.peak[cur] = p;
        if self.rescan {
            self.hold = 0.0;
            for i in 0..n {
                if self.peak[i] > self.hold {
                    self.hold = self.peak[i];
                    self.hold_idx = i;
                }
            }
            self.rescan = false;
        } else if self.hold <= p {
            self.hold_idx = cur;
            self.hold = p;
        }
        if self.hold_idx == next {
            // the held peak leaves the window with the next sample: search again then
            self.rescan = true;
        }
        let mut target = if t < self.hold { self.hold } else { t };
        if target < self.env[prev] {
            target = (self.env[prev] - t) * self.rel + t;
        }
        self.env[cur] = target;
        let mut s = 1e-18;
        let mut i = cur;
        for k in 0..n {
            s += self.env[i] * self.win[k];
            i = if i == 0 { n - 1 } else { i - 1 };
        }
        let g = t / s;
        self.gain = g;
        let o = self.dl[next];
        [o[0] * g, o[1] * g]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orig_limiter_passes_quiet_and_holds_0dbfs() {
        let sr = 44100.0;
        let mut l = OrigLimiter::new(sr);
        let n = (sr * LIMITER_LOOKAHEAD_S) as usize; // 30 samples of look-ahead
        let input: Vec<f32> = (0..4000).map(|i| 0.5 * (i as f32 * 0.05).sin()).collect();
        let out: Vec<f32> = input.iter().map(|&x| l.tick([x, x])[0]).collect();
        for i in n..4000 {
            assert!((out[i] - input[i - n + 1]).abs() < 1e-5, "quiet signal changed at {i}");
        }
        let mut l = OrigLimiter::new(sr);
        let mut peak = 0.0f32;
        for i in 0..44100 {
            let x = 3.0 * (i as f32 * 0.03).sin();
            peak = peak.max(l.tick([x, -x])[0].abs());
        }
        assert!(peak <= LIMITER_THRESHOLD + 1e-5 && peak > 0.9, "peak {peak}");
    }

    #[test]
    fn classic_gain_range_matches_code() {
        assert!((classic_eq_gain(0.5) - 1.0).abs() < 1e-3);
        let lo = 20.0 * (classic_eq_gain(0.0).powi(2)).log10();
        let hi = 20.0 * (classic_eq_gain(1.0).powi(2)).log10();
        assert!((lo + 24.0).abs() < 0.2, "lo {lo}");
        assert!((hi - 12.0).abs() < 0.2, "hi {hi}");
    }

    #[test]
    fn classic_eq_is_flat_at_centre() {
        let mut eq = ClassicEq::default();
        eq.set([0.5; 3], [false; 3]);
        let sr = 44100.0;
        let (c1, c2) = (EQ_STAGE1_K / sr, EQ_STAGE2_K / sr);
        let mut maxerr = 0.0f32;
        for n in 0..20000 {
            let x = (n as f32 * 0.07).sin() * 0.5 + (n as f32 * 0.013).sin() * 0.3;
            eq.frame();
            let y = eq.tick(0, x, c1, c2);
            if n > 2000 {
                maxerr = maxerr.max((y - x).abs());
            }
        }
        assert!(maxerr < 1e-3, "classic EQ not flat: {maxerr}");
    }

    #[test]
    fn zfilter_cutoffs_match_code() {
        let note_hz = |n: f32| table_gain(n * ZF_IDX_PER_NOTE + ZF_IDX_OFFSET);
        assert!((note_hz(69.0) - 440.0).abs() < 1.0, "{}", note_hz(69.0));
        assert!((note_hz(43.0) - 98.0).abs() < 1.0);
        assert!(zfilter_coef(0.5, 44100.0).is_none());
        assert!(zfilter_coef(0.48, 44100.0).unwrap().wet > 0.4);
    }

    #[test]
    fn dry_wet_law() {
        let (d, w) = dry_wet(0.5);
        assert!((d - 0.5).abs() < 1e-6 && (w - 0.5).abs() < 1e-6);
        let (d, w) = dry_wet(1.0);
        assert!(d < 1e-6 && (w - 1.0).abs() < 1e-6);
    }
}
