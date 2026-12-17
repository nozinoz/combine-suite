use super::*;
use FxKind::*;

// ---- small DSP blocks ---------------------------------------------------------------------------

/// Master clock seen by the effects: tempo and the running beat position (the tempo master's
/// beat grid, so synced effects follow the track).
#[derive(Clone, Copy, Debug)]
pub struct Clock {
    pub bpm: f64,
    pub beat: f64,
    pub sr: f32,
}
impl Clock {
    pub fn beat_frames(&self) -> f64 {
        60.0 / self.bpm.clamp(30.0, 300.0) * self.sr as f64
    }
    pub(crate) fn bar_frames(&self) -> f64 {
        self.beat_frames() * BAR
    }
}

/// One-pole low-pass; `a` from `onepole_a`.
#[inline]
pub(crate) fn lp1(s: &mut f32, x: f32, a: f32) -> f32 {    *s += a * (x - *s);
    *s
}
/// Zero-delay (bilinear) one-pole low-pass; unlike `lp1` it reaches nothing at Nyquist, so the
/// matching high-pass (`x - lp`) keeps its top octave at high cutoffs.
#[inline]
pub(crate) fn tpt_lp1(s: &mut f32, x: f32, fc: f32, sr: f32) -> f32 {    let g = (PI * (fc / sr).clamp(1e-6, 0.49)).tan();
    let v = (x - *s) * g / (1.0 + g);
    let lp = v + *s;
    *s = lp + v;
    lp
}
#[inline]
pub(crate) fn onepole_a(fc: f32, sr: f32) -> f32 {    1.0 - (-2.0 * PI * (fc / sr).clamp(1e-6, 0.49)).exp()
}

/// Topology-preserving state-variable filter (one channel). Returns (low, band, high).
#[derive(Clone, Copy, Default)]
pub(crate) struct Svf {    pub(crate) ic1: f32,    pub(crate) ic2: f32,}
impl Svf {
    #[inline]
    pub(crate) fn tick(&mut self, x: f32, fc: f32, q: f32, sr: f32) -> (f32, f32, f32) {
        let g = (PI * (fc / sr).clamp(1e-5, 0.49)).tan();
        let k = 1.0 / q.max(0.05);
        let a1 = 1.0 / (1.0 + g * (g + k));
        let a2 = g * a1;
        let a3 = g * a2;
        let v3 = x - self.ic2;
        let v1 = a1 * self.ic1 + a2 * v3;
        let v2 = self.ic2 + a2 * self.ic1 + a3 * v3;
        self.ic1 = 2.0 * v1 - self.ic1;
        self.ic2 = 2.0 * v2 - self.ic2;
        if !self.ic1.is_finite() || !self.ic2.is_finite() {
            *self = Svf::default();
        }
        (v2, v1, x - k * v1 - v2)
    }
}

/// 4-pole ladder (low-pass or high-pass) with resonance (0..~3.8) and soft-clipped feedback.
/// Estimated method for the manual's "ladder filter architecture".
#[derive(Clone, Copy, Default)]
pub(crate) struct Ladder {    pub(crate) s: [f32; 4],    pub(crate) y: f32,}
impl Ladder {
    #[inline]
    pub(crate) fn tick(&mut self, x: f32, fc: f32, res: f32, sr: f32, high: bool) -> f32 {
        let g = (PI * (fc / sr).clamp(1e-5, 0.45)).tan();
        let gg = g / (1.0 + g);
        // resonance compensation keeps the pass band level as resonance rises
        let u = (x - res * self.y).tanh() * (1.0 + res * 0.5);
        let mut v_in = u;
        for st in self.s.iter_mut() {
            let v = gg * (v_in - *st);
            let lp = v + *st;
            *st = lp + v;
            v_in = if high { v_in - lp } else { lp };
        }
        self.y = v_in;
        if !self.y.is_finite() {
            *self = Ladder::default();
        }
        v_in
    }
}

/// Band-pass of the Delay's loop: two one-pole high-passes and four one-pole low-passes (the
/// shape fitted to Traktor's measured repeats, HV-059).
#[derive(Clone, Copy, Default)]
pub(crate) struct DelayFilter {    pub(crate) hp: [f32; 2],    pub(crate) lp: [f32; 4],}
impl DelayFilter {
    #[inline]
    pub(crate) fn tick(&mut self, x: f32, ah: f32, al: f32) -> f32 {
        let mut v = x;
        for s in self.hp.iter_mut() {
            let lo = lp1(s, v, ah);
            v -= lo;
        }
        for s in self.lp.iter_mut() {
            v = lp1(s, v, al);
        }
        if !v.is_finite() {
            *self = DelayFilter::default();
            return 0.0;
        }
        v
    }
}

/// Stereo history buffer with fractional reads.
pub(crate) struct Ring {    pub(crate) buf: Vec<[f32; 2]>,    pub(crate) w: usize,}
impl Ring {
    pub(crate) fn new(frames: usize) -> Self {
        Ring { buf: vec![[0.0; 2]; frames.max(4)], w: 0 }
    }
    pub(crate) fn len(&self) -> usize {
        self.buf.len()
    }
    #[inline]
    pub(crate) fn push(&mut self, x: [f32; 2]) {
        self.buf[self.w] = x;
        self.w = (self.w + 1) % self.buf.len();
    }
    /// `back` frames before the newest sample (1 = newest).
    #[inline]
    pub(crate) fn read_ch(&self, ch: usize, back: f32) -> f32 {
        let n = self.buf.len();
        let back = back.clamp(1.0, (n - 2) as f32);
        let p = self.w as f32 - back + n as f32;
        let i = p.floor() as usize;
        let fr = p - p.floor();
        let a = self.buf[i % n][ch];
        let b = self.buf[(i + 1) % n][ch];
        a + (b - a) * fr
    }
    #[inline]
    pub(crate) fn read(&self, back: f32) -> [f32; 2] {
        [self.read_ch(0, back), self.read_ch(1, back)]
    }
}

/// Read a captured loop of `len` frames at a fractional, wrapping position.
#[inline]
pub(crate) fn rd_loop(buf: &[[f32; 2]], len: usize, pos: f64) -> [f32; 2] {    let len = len.clamp(1, buf.len());
    let p = pos.rem_euclid(len as f64);
    let i = p as usize % len;
    let f = (p - p.floor()) as f32;
    let a = buf[i];
    let b = buf[(i + 1) % len];
    [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f]
}

/// Delay tap that crossfades to a new time instead of jumping, so rate changes do not crackle
/// (manual: "The effect rate can be switched during operation without any crackles").
#[derive(Clone, Copy)]
pub(crate) struct XTap {    pub(crate) cur: f32,    pub(crate) next: f32,    pub(crate) x: f32,}
impl Default for XTap {
    fn default() -> Self {
        XTap { cur: 1.0, next: 1.0, x: 1.0 }
    }
}
impl XTap {
    #[inline]
    pub(crate) fn read(&mut self, ring: &Ring, ch: usize, target: f32, inc: f32) -> f32 {
        if self.next <= 1.0 && self.x >= 1.0 {
            // a fresh tap starts at its time (no fade from a one-sample delay, which would let
            // the dry signal through for the first 30 ms)
            self.cur = target;
            self.next = target;
        }
        if (target - self.next).abs() > 0.5 && self.x >= 1.0 {
            self.cur = self.next;
            self.next = target;
            self.x = 0.0;
        }
        let b = ring.read_ch(ch, self.next);
        if self.x >= 1.0 {
            return b;
        }
        let a = ring.read_ch(ch, self.cur);
        self.x = (self.x + inc).min(1.0);
        a + (b - a) * self.x
    }
}

/// Comb filter with a scalable length (fractional read) and damping, for the reverbs.
pub(crate) struct Comb {    pub(crate) buf: Vec<f32>,    pub(crate) w: usize,    pub(crate) base: f32,    pub(crate) filt: f32,}
impl Comb {
    #[inline]
    pub(crate) fn tick(&mut self, x: f32, scale: f32, fb: f32, damp: f32) -> f32 {
        let n = self.buf.len();
        let d = (self.base * scale).clamp(2.0, (n - 2) as f32);
        let p = self.w as f32 - d + n as f32;
        let i = p.floor() as usize;
        let fr = p - p.floor();
        let y = self.buf[i % n] + (self.buf[(i + 1) % n] - self.buf[i % n]) * fr;
        self.filt = y * (1.0 - damp) + self.filt * damp;
        self.buf[self.w] = (x + self.filt * fb).clamp(-4.0, 4.0);
        self.w = (self.w + 1) % n;
        y
    }
}
pub(crate) struct Allpass {    pub(crate) buf: Vec<f32>,    pub(crate) w: usize,}
impl Allpass {
    #[inline]
    pub(crate) fn tick(&mut self, x: f32) -> f32 {
        let b = self.buf[self.w];
        self.buf[self.w] = x + b * 0.5;
        self.w = (self.w + 1) % self.buf.len();
        b - x
    }
}
/// Reverb tank after Traktor 4.4.1's Metaverb (HV-059 part 5; algorithm from the static analysis
/// in reference/parity/rea/fx-algorithms.md, own implementation): per channel one feedback loop of
/// three Gerzon allpasses and a plain delay, all four lines modulated by a parabolic LFO and read
/// with 4-point Hermite, with a low shelf (HP knob) and a high shelf (LP knob) inside the loop.
/// All buffers are allocated in `new`; `tick` neither locks nor allocates.
pub(crate) struct Meta {    pub(crate) buf: [Vec<f32>; 8],    pub(crate) mask: usize,    pub(crate) w: usize,    pub(crate) osc: [f32; 4],    pub(crate) inc: f32,    /// smoothed: base L, base R (samples), depth factor, input scale, allpass k, decay a0, HP shelf m,
    /// LP shelf m, HP tone g/(1+g), LP tone g/(1+g)
    pub(crate) cur: [f32; 10],    pub(crate) tgt: [f32; 10],    pub(crate) blk: u32,    pub(crate) fb: [f32; 2],    pub(crate) w4: [f32; 2],    pub(crate) z: [f32; 2],    pub(crate) s_hp: [f32; 2],    pub(crate) s_lp: [f32; 2],    pub(crate) alpha: f32,}
pub(crate) const META_MULT: [f32; 4] = [0.506394, 0.803851, 1.0, 1.498307];pub(crate) const META_OFF: [f32; 8] = [0.0, 0.125, 0.5, 0.625, 0.25, 0.375, 0.75, 0.875];impl Meta {
    pub(crate) fn new(sr: f32) -> Self {
        let n = ((6000.0 * sr / 44100.0) as usize).next_power_of_two();
        Meta {
            buf: std::array::from_fn(|_| vec![0.0; n]),
            mask: n - 1,
            w: 0,
            osc: [0.0; 4],
            inc: 1.515_151_5 / sr,
            cur: [0.0; 10],
            tgt: [0.0; 10],
            blk: 0,
            fb: [0.0; 2],
            w4: [0.0; 2],
            z: [0.0; 2],
            s_hp: [0.0; 2],
            s_lp: [0.0; 2],
            alpha: 1.0 - (-32.0 / (0.05 * sr)).exp(),
        }
    }
    /// Targets from the knobs (SIZE, HP, LP), after Traktor's laws.
    pub(crate) fn set(&mut self, size: f32, hp: f32, lp: f32, sr: f32, jump: bool) {
        let p = size.clamp(0.0, 1.0);
        let sz = (0.69 * p + 0.31) * p;
        let u = p * (2.0 - p);
        let mut e = 0.5314 + 4.0 / 3.0 * sz;
        if sz < 0.2 {
            e -= 25.0 * (0.2 - sz) * (0.2 - sz);
        }
        let bl = 0.014_954_35 * sr * 2f32.powf(e);
        let br = bl * 2f32.powf((2.0 * u + 1.0) / 12.0);
        let k = if sz >= 0.2 {
            -0.5 - sz / 24.0
        } else {
            let d = 0.2 - sz;
            5.0 * d * d - 0.5 + sz.max(1e-4) * (0.416_666_67 * d * d - 0.041_666_67)
        };
        let a0 = 2f32.powf(3.0314 - 8.0 * sz) / sr;
        let mh = 10f32.powf(-0.9 * hp) - 1.0;
        let fh = 82.41 * 2f32.powf(3.494_87 * hp);
        let q = 1.0 - lp;
        let ml = 10f32.powf(-0.6 * q * (2.0 - q)) - 1.0;
        let fl = 2f32.powf(13.0313 - 2.8333 * q - 0.99658 * q * (2.0 - q));
        let gt = |f: f32| {
            let g = (PI * (f / sr).clamp(1e-6, 0.49)).tan();
            g / (1.0 + g)
        };
        self.tgt = [bl, br, u + 0.3, 0.9 - 0.4 * sz * sz, k, a0, mh, ml, gt(fh), gt(fl)];
        if jump {
            self.cur = self.tgt;
        }
    }
    #[inline]
    pub(crate) fn read(&self, line: usize, d: f32) -> f32 {
        let d = d.max(3.0);
        let i = d as usize;
        let t = 1.0 - (d - i as f32);
        let b = &self.buf[line];
        let m = self.mask;
        let s = |n: usize| b[(self.w + m + 1 - n) & m];
        let (ym, y0, y1, y2) = (s(i + 2), s(i + 1), s(i), s(i - 1));
        let c1 = 0.5 * (y1 - ym);
        let c2 = ym - 2.5 * y0 + 2.0 * y1 - 0.5 * y2;
        let c3 = 0.5 * (y2 - ym) + 1.5 * (y0 - y1);
        ((c3 * t + c2) * t + c1) * t + y0
    }
    #[inline]
    pub(crate) fn tick(&mut self, x: [f32; 2], sr: f32) -> [f32; 2] {
        if self.blk == 0 {
            for i in 0..10 {
                self.cur[i] += (self.tgt[i] - self.cur[i]) * self.alpha;
            }
        }
        self.blk = (self.blk + 1) & 31;
        let c = self.cur;
        let (k, depth) = (c[4], sr * c[2] * 0.0005);
        for o in self.osc.iter_mut() {
            *o += self.inc;
            if *o >= 0.5 {
                *o -= 1.0;
            }
        }
        let sinp = |a: f32| {
            let a = a - a.round();
            8.0 * a - 16.0 * a * a.abs()
        };
        let mut pos = [0.0f32; 8];
        for l in 0..8 {
            // lines: 0/1 allpass A (L/R), 2/3 allpass C, 4/5 allpass B, 6/7 delay D
            let ch = l & 1;
            let role = match l >> 1 {
                0 => 0,
                1 => 2,
                2 => 1,
                _ => 3,
            };
            let base = if ch == 0 { c[0] } else { c[1] } * META_MULT[role];
            pos[l] = base + (1.0 + sinp(self.osc[l & 3] + META_OFF[l])) * depth + 1.0;
        }
        let mut tap = [0.0f32; 8];
        for l in 0..8 {
            tap[l] = self.read(l, pos[l]);
        }
        let mut out = [0.0f32; 2];
        let mut wr = [0.0f32; 8];
        for ch in 0..2 {
            let xin = x[ch] * c[3] + self.fb[ch];
            let lo = {
                let v = (xin - self.s_hp[ch]) * c[8];
                let l = v + self.s_hp[ch];
                self.s_hp[ch] = l + v;
                l
            };
            let y = xin + c[6] * lo;
            // the low-pass shelf reads the high-pass output of the previous sample
            let yz = self.z[ch];
            self.z[ch] = y;
            let lo2 = {
                let v = (yz - self.s_lp[ch]) * c[9];
                let l = v + self.s_lp[ch];
                self.s_lp[ch] = l + v;
                l
            };
            let z = yz + c[7] * (yz - lo2);
            let v0 = tap[ch] - k * z;
            wr[ch] = k * v0 + z;
            let w4 = tap[4 + ch] - k * v0;
            wr[4 + ch] = k * w4 + v0;
            let v2 = tap[2 + ch] - k * self.w4[ch];
            wr[2 + ch] = k * v2 + self.w4[ch];
            self.w4[ch] = w4;
            wr[6 + ch] = v2;
            let db = (c[5] * -60.0 * pos[6 + ch]).max(-144.0);
            self.fb[ch] = (10f32.powf(db / 20.0) * tap[6 + ch]).clamp(-8.0, 8.0);
            out[ch] = v2;
        }
        for l in 0..8 {
            self.buf[l][self.w] = wr[l].clamp(-8.0, 8.0);
        }
        self.w = (self.w + 1) & self.mask;
        out
    }
}
/// Reverb tank: the Traktor Metaverb-style tank (above). Band error vs the 8 Nov Traktor bands at SIZE 0/50/100: 0.2 / 0.4 / 0.2 dB (comb tank 4.5 / 2.2 / 2.5). false = the comb tank of v0.5.
pub(crate) const REVERB_META: bool = true;/// Reverb wet gain over SIZE 0 / 50 / 100 % (dB) for the Metaverb-style tank, fitted to the 8 Nov bands.
pub(crate) const META_WET_DB: [f32; 3] = [-0.9, -0.8, -0.3];#[cfg(test)]
thread_local! {
    pub static META_WET_OVERRIDE: std::cell::Cell<Option<[f32; 3]>> = const { std::cell::Cell::new(None) };
}

/// Ramp Delay after Traktor 4.4.1 (HV-059 part 5; algorithm from reference/parity/rea/fx-algorithms.md
/// part B, own implementation): two delay lines whose time glides linearly between rates over
/// DURATION, a feedback loop of a one-pole high-pass, a one-pole low-pass and a soft clip, and
/// 25 ms gain ramps. Allocation-free after `new`.
pub(crate) struct RampZ {    pub(crate) buf: [Vec<f32>; 2],    pub(crate) mask: usize,    pub(crate) w: usize,    /// delay multiplier (units of 1/32 note): current, ramp start, ramp delta, ramp progress, target
    pub(crate) mult: f32,    pub(crate) m0: f32,    pub(crate) dm: f32,    pub(crate) prog: f32,    pub(crate) tgt: f32,    /// smoothed unit length (samples)
    pub(crate) u: f32,    /// gains: input, feedback; filter cutoffs (Hz) high-pass, low-pass
    pub(crate) gin: f32,    pub(crate) gfb: f32,    pub(crate) fh: f32,    pub(crate) fl: f32,    /// filter state per channel: previous input, hp out, lp out; previous soft-clipped output
    pub(crate) xp: [f32; 2],    pub(crate) hp: [f32; 2],    pub(crate) lp: [f32; 2],    pub(crate) sp: [f32; 2],    pub(crate) coef: [f32; 4],    pub(crate) n: u32,    pub(crate) frz_count: u32,    pub(crate) frozen: bool,    pub(crate) fresh: bool,}
pub(crate) const RAMP_MULT: [f32; 7] = [32.0, 12.0, 8.0, 6.0, 4.0, 2.0, 1.0];pub(crate) const RAMP_DURMULT: [f32; 7] = [8.0, 16.0, 32.0, 64.0, 128.0, 256.0, 512.0];impl RampZ {
    pub(crate) fn new() -> Self {
        let n = 262144usize;
        RampZ {
            buf: [vec![0.0; n], vec![0.0; n]],
            mask: n - 1,
            w: 0,
            mult: 0.0,
            m0: 0.0,
            dm: 0.0,
            prog: 1.0,
            tgt: 0.0,
            u: 0.0,
            gin: 0.0,
            gfb: 0.0,
            fh: 16.4,
            fl: 14000.0,
            xp: [0.0; 2],
            hp: [0.0; 2],
            lp: [0.0; 2],
            sp: [0.0; 2],
            coef: [0.0; 4],
            n: 0,
            frz_count: 0,
            frozen: false,
            fresh: true,
        }
    }
    #[inline]
    pub(crate) fn tick(&mut self, x: [f32; 2], p: &Params, c: &Clock) -> [f32; 2] {
        let sr = c.sr;
        let bps = (c.bpm / 60.0).max(0.01) as f32;
        let u_t = (0.125 / bps * sr).round();
        let rate_x = p.k[2];
        let tgt = RAMP_MULT[step(rate_x, 7)];
        let durm = RAMP_DURMULT[step(p.k[1], 7)];
        if self.fresh {
            self.fresh = false;
            self.u = u_t;
            self.mult = tgt;
            self.m0 = tgt;
            self.dm = 0.0;
            self.prog = 1.0;
            self.tgt = tgt;
            self.gin = 0.0;
            self.gfb = 0.0;
        }
        if (tgt - self.tgt).abs() > 0.5 {
            self.m0 = self.mult;
            self.dm = tgt - self.mult;
            self.prog = 0.0;
            self.tgt = tgt;
        }
        // 50 ms half-life smoothing of the unit length
        self.u += (u_t - self.u) * (std::f32::consts::LN_2 / (0.05 * sr).max(1.0));
        if self.prog < 1.0 {
            self.prog = (self.prog + 1.0 / (durm * self.u).max(1.0)).min(1.0);
            self.mult = self.m0 + self.dm * self.prog;
        } else {
            self.mult = self.tgt;
        }
        let d = (self.mult * self.u).clamp(0.0, 262142.0);
        // targets
        let fbp = p.b[1];
        let q = (rate_x - 0.4).max(0.0) * 1.666_666_6;
        let mut gin_t = if fbp { 0.7 - 0.2 * q * q } else { 0.9 };
        let mut gfb_t = if fbp { 0.9449 } else { 0.52 };
        if p.b[0] {
            if !self.frozen {
                self.frz_count += 1;
                if self.frz_count as f32 >= d.round() - 1.0 {
                    self.frozen = true;
                }
            }
        } else {
            self.frozen = false;
            self.frz_count = 0;
        }
        if self.frozen {
            gin_t = 0.0;
            gfb_t = 1.0;
        }
        let ra = 1.0 / (0.025 * sr);
        self.gin += (gin_t - self.gin).clamp(-ra, ra);
        self.gfb += (gfb_t - self.gfb).clamp(-ra, ra);
        // filter cutoffs, 25 ms ramps, coefficients every 5 samples
        if self.n % 5 == 0 {
            let f = p.k[0];
            let pos = (4.0 * f).clamp(0.0, 3.999);
            let i0 = pos.floor() as usize;
            let fr = pos - i0 as f32;
            let lpn = [12.0f32, 83.0, 130.0, 130.0, 130.0];
            let hpn = [12.0f32, 12.0, 12.0, 60.0, 130.0];
            let hz = |t: &[f32; 5]| {
                let note = t[i0] * (1.0 - fr) + t[i0 + 1] * fr;
                (8.17742 * 2f32.powf(note * 0.083_329_2)).clamp(sr * 4.069e-5, sr * 0.470_588_2)
            };
            let (lt, ht) = (hz(&lpn), hz(&hpn));
            let rb = 5.0 / (0.025 * sr);
            // exponential approach, about 25 ms
            self.fh += (ht - self.fh) * (rb * 4.0).min(1.0);
            self.fl += (lt - self.fl) * (rb * 4.0).min(1.0);
            let gh = (PI * self.fh / sr).tan();
            let gl = (PI * self.fl / sr).tan();
            let (ch, cl) = (1.0 / (1.0 + gh), 1.0 / (1.0 + gl));
            self.coef = [ch, (1.0 - gh) * ch, cl * gl, (1.0 - gl) * cl];
        }
        self.n = self.n.wrapping_add(1);
        let m = self.mask;
        let dd = d.max(2.0) + 1.0;
        let mut out = [0.0f32; 2];
        for ch in 0..2 {
            self.buf[ch][self.w] = x[ch] * self.gin + self.sp[ch] * self.gfb;
        }
        self.w = (self.w + 1) & m;
        for ch in 0..2 {
            let r = hermite_ring(&self.buf[ch], m, self.w, dd);
            let hp_prev = self.hp[ch];
            let hp = self.coef[0] * (r - self.xp[ch]) + self.coef[1] * hp_prev + 1e-18;
            self.xp[ch] = r;
            self.hp[ch] = hp;
            let lp = self.coef[2] * (hp + hp_prev) + self.coef[3] * self.lp[ch];
            self.lp[ch] = lp;
            let z = lp.clamp(-512.0, 512.0);
            let s = (1.0 - z.abs() / 1024.0) * z;
            self.sp[ch] = s;
            out[ch] = s;
        }
        out
    }
}
/// Preferences > Effects > "A/B (temporary)": the Traktor-algorithm ports of Ramp Delay / Tape Delay,
/// live, saved with the settings (fx_port_ramp / fx_port_tape). Removed once one version is chosen.
pub static PORT_RAMP: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub static PORT_TAPE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// By-ear comparison switch for the spec ports: `HARVESTA_FX_RAMP_TR=1` / `HARVESTA_FX_TAPE_TR=1`
/// turn the Traktor-algorithm Ramp Delay / Tape Delay on (0 off), read when an effect is created.
pub(crate) fn env_flag(name: &str, default: bool) -> bool {    match std::env::var_os(name) {
        Some(v) if v == "1" => true,
        Some(v) if v == "0" => false,
        _ => default,
    }
}
/// Ramp Delay tank switch and wet gain trim (dB) found against the 8 Nov bands.
pub(crate) const RAMP_TR: bool = false;pub(crate) const RAMP_WET_DB: f32 = 0.0;
/// 4-point Hermite (Catmull-Rom) read of a ring buffer `d` samples behind the next write.
#[inline]
pub(crate) fn hermite_ring(b: &[f32], mask: usize, w: usize, d: f32) -> f32 {    let d = d.max(3.0);
    let i = d as usize;
    let t = 1.0 - (d - i as f32);
    let s = |n: usize| b[(w + mask + 1 - n) & mask];
    let (ym, y0, y1, y2) = (s(i + 2), s(i + 1), s(i), s(i - 1));
    let c1 = 0.5 * (y1 - ym);
    let c2 = ym - 2.5 * y0 + 2.0 * y1 - 0.5 * y2;
    let c3 = 0.5 * (y2 - ym) + 1.5 * (y0 - y1);
    ((c3 * t + c2) * t + c1) * t + y0
}
/// Reverb T3 tank after Traktor 4.4.1's T3Reverb (HV-059 part 5; algorithm from
/// reference/parity/rea/fx-algorithms.md, own implementation): three Schroeder allpasses (0.8) per
/// channel, a low-pass shelf and a high-pass shelf, and a modulated delay whose output feeds the
/// other channel. Allocation-free after `new`.
pub(crate) struct MetaT3 {    pub(crate) ap: [Vec<f32>; 6],    pub(crate) md: [Vec<f32>; 2],    pub(crate) mask: usize,    pub(crate) w: usize,    pub(crate) phi: f32,    /// smoothed: AP delays (6, samples), mod bases a/b (samples), gains a/b, K_A, G_A, K_B, G_B
    pub(crate) cur: [f32; 14],    pub(crate) tgt: [f32; 14],    pub(crate) blk: u32,    pub(crate) alpha: f32,    pub(crate) fb: [f32; 2],    pub(crate) sa: [f32; 4],    pub(crate) sb: [f32; 4],    pub(crate) ya_prev: [f32; 2],}
impl MetaT3 {
    pub(crate) fn new(sr: f32) -> Self {
        let n = ((0.25 * sr) as usize).next_power_of_two();
        MetaT3 {
            ap: std::array::from_fn(|_| vec![0.0; n]),
            md: std::array::from_fn(|_| vec![0.0; n]),
            mask: n - 1,
            w: 0,
            phi: 0.0,
            cur: [0.0; 14],
            tgt: [0.0; 14],
            blk: 0,
            alpha: 1.0 - (-32.0 / (0.04 * sr)).exp(),
            fb: [0.0; 2],
            sa: [0.0; 4],
            sb: [0.0; 4],
            ya_prev: [0.0; 2],
        }
    }
    pub(crate) fn set(&mut self, size: f32, lp: f32, hp: f32, sr: f32, jump: bool) {
        let x = size.clamp(0.0, 1.0);
        let u = (1.0 - x) * 24.0;
        let f = |s: f32| 13.75 * 2f32.powf(s / 12.0);
        let ap = |o: f32| sr / f(u + o);
        let (ta, tb) = (1.0 / f(u - 1.5), 1.0 / f(u + 1.5));
        let rt60 = 10f32.powf(T3_RT_SLOPE * x + T3_RT_OFF);
        let gain = |t: f32| 10f32.powf((-60.0 * t / rt60).max(-144.0) / 20.0);
        let tanp = |fc: f32| (PI * (fc / sr).clamp(4.069e-5, 0.4705882)).tan();
        let fl = 8.1758 * 2f32.powf((60.0 + 70.0 * lp) / 12.0);
        let gl = 2f32.powf(-(1.0 - lp) * (1.0 - lp) * 119.5894 / 60.0);
        let fh = 8.1758 * 2f32.powf((40.0 + 32.0 * hp) / 12.0);
        let gh = 2f32.powf(-3.98631 * hp * hp);
        // AP order: stage 1 chB, chA; stage 2 chB, chA; stage 3 chB, chA
        self.tgt = [
            ap(7.5), ap(10.5), ap(4.5), ap(7.5), ap(1.5), ap(4.5),
            ta * sr, tb * sr, gain(ta), gain(tb),
            tanp(fl), gl, tanp(fh), gh,
        ];
        if jump {
            self.cur = self.tgt;
        }
    }
    #[inline]
    pub(crate) fn tick(&mut self, x: [f32; 2], sr: f32) -> [f32; 2] {
        if self.blk == 0 {
            for i in 0..14 {
                self.cur[i] += (self.tgt[i] - self.cur[i]) * self.alpha;
            }
        }
        self.blk = (self.blk + 1) & 31;
        let c = self.cur;
        let m = self.mask;
        // lane 0 = channel B (second buffer, right), lane 1 = channel A (left)
        let inb = x[1] + self.fb[1];
        let ina = x[0] + self.fb[0];
        let ins = [inb, ina];
        let mut y3 = [0.0f32; 2];
        for ch in 0..2 {
            let mut v = ins[ch];
            for st in 0..3 {
                let line = st * 2 + ch;
                let d = c[line].round().max(1.0) as usize;
                let z = self.ap[line][(self.w + m + 1 - d) & m];
                let y = 0.8 * v + z;
                self.ap[line][self.w] = v - 0.8 * y;
                v = y;
            }
            y3[ch] = v;
        }
        let (ka, ga, kb, gb) = (c[10], c[11], c[12], c[13]);
        let mut yb = [0.0f32; 2];
        for ch in 0..2 {
            let a = (1.0 - ka) / (1.0 + ka);
            let s0 = self.sa[ch];
            let s = y3[ch] + a * s0;
            self.sa[ch] = s;
            let ya = ((ga + ka) * s - (ga - ka) * s0) / (1.0 + ka);
            // the high-pass shelf reads the previous sample's low-pass shelf output
            let a2 = (1.0 - kb) / (1.0 + kb);
            let s0b = self.sb[ch];
            let sb = self.ya_prev[ch] + a2 * s0b;
            self.sb[ch] = sb;
            yb[ch] = ((1.0 + kb * gb) * sb + (kb * gb - 1.0) * s0b) / (1.0 + kb);
            self.ya_prev[ch] = ya;
        }
        // modulated delays: line a reads channel B's output, line b channel A's
        let tri = |p: f32| (0.008 - 0.016 * p.abs()) * p;
        self.phi += 0.5 / sr;
        if self.phi >= 0.5 {
            self.phi -= 1.0;
        }
        let p2 = {
            let q = self.phi + 0.333;
            q - q.round()
        };
        let da = (tri(self.phi) * sr + c[6]).clamp(3.0, (m - 4) as f32);
        let db = (tri(p2) * sr + c[7]).clamp(3.0, (m - 4) as f32);
        self.md[0][self.w] = yb[0];
        self.md[1][self.w] = yb[1];
        self.w = (self.w + 1) & m;
        // write happened first here, so the read is one sample shorter than Traktor's (read before write)
        let ra = hermite_ring(&self.md[0], m, self.w, da);
        let rb = hermite_ring(&self.md[1], m, self.w, db);
        self.fb = [(c[8] * ra).clamp(-8.0, 8.0), (c[9] * rb).clamp(-8.0, 8.0)];
        // fb[0] feeds channel A (left) from line a, fb[1] feeds channel B from line b
        [yb[1], yb[0]]
    }
}
/// RT60 law of Reverb T3: 10^(slope x + offset) s with x = SIZE (the spec's 3.6 / -1.8; fitted).
pub(crate) const T3_RT_SLOPE: f32 = 3.6;pub(crate) const T3_RT_OFF: f32 = -1.8;/// Reverb T3 tank switch and wet gain over SIZE 0 / 50 / 100 % (dB).
pub(crate) const REVERB_T3_META: bool = true;pub(crate) const META_T3_WET_DB: [f32; 3] = [-0.3, -0.1, -0.2];#[cfg(test)]
thread_local! {
    pub static META_T3_WET_OVERRIDE: std::cell::Cell<Option<[f32; 3]>> = const { std::cell::Cell::new(None) };
}

/// Iceverb after Traktor 4.4.1 (HV-059 part 5; algorithm from reference/parity/rea/fx-algorithms.md,
/// own implementation): two RBJ band-passes in series (COLOR 78 Hz .. 6.6 kHz, Q 0.56 .. 5 from ICING)
/// into six allpasses (0.5) and a delay, with feedback 0.2 .. 0.86 (ICING) around the last four
/// sections and the delay. Allocation-free after `new`.
pub(crate) struct Ice {    pub(crate) buf: [Vec<f32>; 7],    pub(crate) mask: usize,    pub(crate) w: usize,    /// smoothed: input gain, band-pass omega, alpha scale, feedback, G-line units, samples per unit, wet comp
    pub(crate) cur: [f32; 7],    pub(crate) tgt: [f32; 7],    pub(crate) blk: u32,    pub(crate) alpha: f32,    pub(crate) s: [f32; 6],    pub(crate) gtap: f32,    /// band-pass biquad state: x1, x2, y1, y2 per stage
    pub(crate) bp: [[f32; 4]; 2],}
/// Level compensation over pitch 36 .. 118 (the spec's float table G), one value per step.
pub(crate) const ICE_G: &[f32] = &[    0.4938, 0.5003, 0.5071, 0.5143, 0.5219, 0.5299, 0.5382, 0.547, 0.5561, 0.5657, 0.5756, 0.5859, 0.5967, 0.6078, 0.6193,
    0.6313, 0.6436, 0.6564, 0.6696, 0.6832, 0.6972, 0.7116, 0.7264, 0.7417, 0.7573, 0.7734, 0.7899, 0.8069, 0.8242, 0.842,
    0.8602, 0.8789, 0.8979, 0.9174, 0.9374, 0.9578, 0.9786, 0.9998, 0.9997, 0.9997, 0.9996, 0.9996, 0.9995, 0.9995, 0.9994,
    0.9994, 0.9993, 0.9992, 0.9991, 0.9999, 0.9999, 0.9999, 0.9999, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0,
    1.0, 1.0, 1.0, 1.0, 0.9868, 0.9744, 0.9629, 0.9521, 0.9422, 0.933, 0.9246, 0.91, 0.90, 0.89, 0.88, 0.87, 0.86,
];
impl Ice {
    pub(crate) fn new(sr: f32) -> Self {
        let n = ((0.4 * sr) as usize).next_power_of_two();
        Ice {
            buf: std::array::from_fn(|_| vec![0.0; n]),
            mask: n - 1,
            w: 0,
            cur: [0.0; 7],
            tgt: [0.0; 7],
            blk: 0,
            alpha: 1.0 - (-32.0 / (0.025 * sr)).exp(),
            s: [0.0; 6],
            gtap: 0.0,
            bp: [[0.0; 4]; 2],
        }
    }
    pub(crate) fn set(&mut self, size: f32, color: f32, icing: f32, frz: bool, sr: f32, jump: bool) {
        let hz = 2f32.powf((1576.8816 + 385.0 * color) / 60.0 - 20.0).clamp(sr * 4.069e-5, sr * 0.470_588);
        let pitch = 39.0 + 77.0 * color;
        let fi = (pitch - 36.0).clamp(0.0, ICE_G.len() as f32 - 1.001);
        let i = fi as usize;
        let g = ICE_G[i] + (ICE_G[i + 1] - ICE_G[i]) * (fi - i as f32);
        let t = icing * icing;
        let extra = if t > 0.8 { (t - 0.8) * (t - 0.8) * 16.5 } else { 0.0 };
        let fb = if frz { 0.99 } else { 0.2 + 0.66 * icing * (2.0 - icing) };
        self.tgt = [
            if frz { 0.0 } else { 0.509_994_9 },
            hz * 2.0 * PI / sr,
            0.9 - 0.8 * icing,
            fb,
            12.0 + 98.0 * size * (2.0 - size),
            (0.1 + 0.9 * size) * sr * 0.001,
            g * (1.333 + extra),
        ];
        if jump {
            self.cur = self.tgt;
        }
    }
    #[inline]
    pub(crate) fn tick(&mut self, x: [f32; 2]) -> [f32; 2] {
        if self.blk == 0 {
            for i in 0..7 {
                self.cur[i] += (self.tgt[i] - self.cur[i]) * self.alpha;
            }
        }
        self.blk = (self.blk + 1) & 31;
        let c = self.cur;
        let m = self.mask;
        // band-passes: RBJ constant 0 dB peak gain, same coefficients in both stages
        let (sn, cs) = c[1].sin_cos();
        let al = sn * c[2];
        let r = 1.0 / (1.0 + al);
        let (b0, a1, a2) = (al * r, 2.0 * cs * r, (al - 1.0) * r);
        let mut v = (x[0] + x[1]) * c[0];
        for st in &mut self.bp {
            let y = b0 * v - b0 * st[1] + a1 * st[2] + a2 * st[3] + 1e-24;
            st[1] = st[0];
            st[0] = v;
            st[3] = st[2];
            st[2] = y;
            v = y;
        }
        let u = c[5];
        let d = |units: f32| ((units * u).round().max(1.0) as usize).min(m - 2);
        // sections: (buffer, delay units); the feedback enters after section 1
        let units = [27.0f32, 8.0, 78.0, 27.0, 13.0, 29.0];
        let mut inp = v;
        let mut taps = [0usize; 6];
        let mut out4 = 0.0;
        for (i, un) in units.iter().enumerate() {
            if i == 2 {
                inp += c[3] * self.gtap;
            }
            let a = 0.5 * inp + self.s[i] + 1e-24;
            self.buf[i][self.w] = inp - 0.5 * a;
            taps[i] = (self.w + m + 1 - d(*un)) & m;
            inp = a;
            if i == 4 {
                out4 = a;
            }
        }
        self.buf[6][self.w] = inp;
        let gd = ((c[4] * u).round().max(1.0) as usize).min(m - 2);
        let gt = self.buf[6][(self.w + m + 1 - gd) & m];
        for i in 0..6 {
            self.s[i] = self.buf[i][taps[i]];
        }
        self.gtap = gt;
        self.w = (self.w + 1) & m;
        [c[6] * out4, c[6] * gt * 1.2]
    }
}
/// Iceverb tank switch (false = the v0.5 build) and wet gain trim (dB) found against the 8 Nov bands.
pub(crate) const ICEVERB_META: bool = true;pub(crate) const ICE_WET_DB: [f32; 3] = [-2.8, -0.8, 0.0];#[cfg(test)]
thread_local! {
    pub static ICE_WET_OVERRIDE: std::cell::Cell<Option<[f32; 3]>> = const { std::cell::Cell::new(None) };
}

/// Phaser after Traktor 4.4.1's PhaserLFO (HV-059 part 5; algorithm from
/// reference/parity/rea/fx-algorithms.md, own implementation): four identical 2nd-order allpasses per
/// channel swept in log frequency by a shaped triangle, a positive feedback loop with a low-pass and
/// a first-order allpass, and a soft clip in front of the chain. No allocation, no locks.
#[derive(Clone, Copy, Default)]
pub(crate) struct PhZ {    /// per channel, per stage: x1, x2, y1, y2
    pub(crate) bq: [[[f32; 4]; 4]; 2],    pub(crate) lp: [f32; 2],    pub(crate) ap_in: [f32; 2],    pub(crate) ap_out: [f32; 2],    pub(crate) q: [f32; 2],    /// coefficients a, b per channel, refreshed every 8 samples
    pub(crate) ab: [[f32; 2]; 2],    pub(crate) n: u32,}
/// Level compensation of the Phaser over k * 10 (the spec's table).
pub(crate) const PHASER_QQ: [f32; 11] = [16.0, 7.0, 3.3, 2.2, 1.66, 1.22, 1.0, 0.84, 0.71, 0.46, 0.42];/// Phaser tank switch: false = the v0.5 6-pole phaser.
pub(crate) const PHASER_TR: bool = true;/// Tape Delay after Traktor 4.4.1 (HV-059 part 5; algorithm and saturation table from
/// reference/parity/rea/fx-algorithms.md, own implementation): tape echo of 60-240 ms (SPEED), loss
/// low-pass, saturating record path with two high-passes and a 2-pole low-pass, tilt EQ (FILT) on the
/// output only. State of one instance; no allocation.
#[derive(Clone, Copy, Default)]
pub(crate) struct TapeZ {    pub(crate) in_lp: [f32; 2],    pub(crate) echo_lp: [f32; 2],    pub(crate) y_prev: [f32; 2],    pub(crate) h1: [f32; 2],    pub(crate) h2: [f32; 2],    pub(crate) s1: [f32; 2],    pub(crate) s2: [f32; 2],    pub(crate) o1: [f32; 2],    pub(crate) o2: [f32; 2],    pub(crate) lim: f32,    pub(crate) v: f32,}
pub(crate) const TAPE_SAT: [f32; 256] = [    -0.99727, -0.99727, -0.99725, -0.9972, -0.99713, -0.99703, -0.99691, -0.99677,
    -0.9966, -0.99641, -0.99619, -0.99595, -0.99569, -0.9954, -0.99508, -0.99475,
    -0.99439, -0.994, -0.9936, -0.99316, -0.99271, -0.99223, -0.99172, -0.99119,
    -0.99064, -0.99006, -0.98946, -0.98884, -0.98819, -0.98752, -0.9868, -0.98605,
    -0.98525, -0.98442, -0.98356, -0.98268, -0.9818, -0.98092, -0.98006, -0.97921,
    -0.97839, -0.97759, -0.97681, -0.97604, -0.97526, -0.97448, -0.97368, -0.97285,
    -0.97198, -0.97108, -0.97015, -0.96918, -0.96818, -0.96717, -0.96616, -0.96516,
    -0.96419, -0.96325, -0.96236, -0.96153, -0.96076, -0.96006, -0.95942, -0.95883,
    -0.95828, -0.95776, -0.95725, -0.95671, -0.95614, -0.9555, -0.95477, -0.95392,
    -0.95294, -0.95181, -0.9505, -0.94901, -0.94733, -0.94545, -0.94338, -0.9411,
    -0.93862, -0.93595, -0.9331, -0.93006, -0.92684, -0.92344, -0.91986, -0.91611,
    -0.91216, -0.90801, -0.90366, -0.89907, -0.89424, -0.88913, -0.88372, -0.87799,
    -0.87191, -0.86544, -0.85857, -0.85127, -0.84351, -0.83527, -0.82655, -0.81731,
    -0.80757, -0.7973, -0.78651, -0.7752, -0.76338, -0.75105, -0.73824, -0.72495,
    -0.71121, -0.69702, -0.68241, -0.6674, -0.652, -0.63623, -0.62011, -0.60365,
    -0.58686, -0.56975, -0.55234, -0.53464, -0.51664, -0.49836, -0.47979, -0.46095,
    -0.44184, -0.42246, -0.40282, -0.38293, -0.36279, -0.3424, -0.32179, -0.30095,
    -0.2799, -0.25865, -0.23723, -0.21563, -0.19387, -0.17198, -0.14997, -0.12785,
    -0.10564, -0.08335, -0.06101, -0.03863, -0.01622, 0.00619, 0.02861, 0.051,
    0.07335, 0.09566, 0.1179, 0.14005, 0.16211, 0.18405, 0.20586, 0.22753,
    0.24902, 0.27033, 0.29144, 0.31233, 0.33299, 0.35338, 0.37351, 0.39336,
    0.4129, 0.43214, 0.45105, 0.46962, 0.48785, 0.50573, 0.52324, 0.5404,
    0.55718, 0.5736, 0.58963, 0.60529, 0.62057, 0.63546, 0.64997, 0.66409,
    0.67782, 0.69116, 0.70411, 0.71666, 0.72881, 0.74058, 0.75195, 0.76293,
    0.77353, 0.78375, 0.7936, 0.80308, 0.81222, 0.82102, 0.8295, 0.83766,
    0.84552, 0.85309, 0.86039, 0.86741, 0.87418, 0.88068, 0.88693, 0.89292,
    0.89866, 0.90413, 0.90934, 0.91428, 0.91894, 0.92333, 0.92744, 0.93128,
    0.93487, 0.9382, 0.9413, 0.94419, 0.94688, 0.94942, 0.95181, 0.95409,
    0.95628, 0.95839, 0.96044, 0.96243, 0.96438, 0.96626, 0.96808, 0.96983,
    0.9715, 0.97309, 0.9746, 0.97604, 0.97741, 0.97871, 0.97994, 0.98109,
    0.98217, 0.98318, 0.98412, 0.98498, 0.98577, 0.9865, 0.98714, 0.98772,
    0.98823, 0.98866, 0.98902, 0.98931, 0.98952, 0.98967, 0.98974, 0.98974
];
pub(crate) const TAPE_TR: bool = false;/// Tape saturation (class RE201): the table's working point, then the piecewise-linear curve.
#[inline]
pub(crate) fn tape_sat(u: f32) -> f32 {    let y0 = 0.000276;
    let up = (u - 0.264).clamp(-149.0, 106.0);
    let pos = up + 149.0;
    let i = (pos as usize).min(254);
    let f = pos - i as f32;
    2.5119 * (TAPE_SAT[i] + (TAPE_SAT[i + 1] - TAPE_SAT[i]) * f - y0)
}

/// Feedback delay network tank for Reverb and Reverb T3 (HV-059 part 4): 8 delay lines with a
/// Hadamard feedback matrix and a gain per line that sets RT60 exactly. The comb tank's lowest
/// modes cluster at small sizes and leave a hole at 125-250 Hz where Traktor is smooth. All
/// buffers are allocated in `new`; `tick` neither locks nor allocates.
pub(crate) struct Fdn {    pub(crate) buf: [Vec<f32>; 8],    pub(crate) w: [usize; 8],    pub(crate) base: [f32; 8],    pub(crate) lp: [f32; 8],    /// wet shaping state: low shelf and top low-pass, per side
    pub(crate) sh: [f32; 2],    pub(crate) top: [f32; 2],}
impl Fdn {
    pub(crate) fn new(sr: f32) -> Self {
        let s = sr / 44100.0;
        let lens = [1087.0f32, 1283.0, 1429.0, 1571.0, 1733.0, 1907.0, 2089.0, 2273.0];
        let base = lens.map(|n| n * s);
        Fdn { buf: base.map(|b| vec![0.0; (b * 2.3) as usize + 4]), w: [0; 8], base, lp: [0.0; 8], sh: [0.0; 2], top: [0.0; 2] }
    }
    /// `scale` stretches the lines (SIZE), `rt60` is the decay to -60 dB in seconds (0 = held, for
    /// FRZ), `damp` the one-pole damping coefficient inside the loop.
    #[inline]
    pub(crate) fn tick(&mut self, x: [f32; 2], scale: f32, rt60: f32, damp: f32, sr: f32) -> [f32; 2] {
        let mut y = [0.0f32; 8];
        let mut z = [0.0f32; 8];
        for i in 0..8 {
            let n = self.buf[i].len();
            let d = (self.base[i] * scale).clamp(2.0, (n - 2) as f32);
            let p = self.w[i] as f32 - d + n as f32;
            let k = p.floor() as usize;
            let fr = p - p.floor();
            y[i] = self.buf[i][k % n] + (self.buf[i][(k + 1) % n] - self.buf[i][k % n]) * fr;
            self.lp[i] = y[i] * (1.0 - damp) + self.lp[i] * damp;
            let g = if rt60 > 0.0 { 10f32.powf(-3.0 * d / (sr * rt60)) } else { 1.0 };
            z[i] = self.lp[i] * g;
        }
        // 8-point Hadamard, orthonormal
        for h in [1usize, 2, 4] {
            let mut i = 0;
            while i < 8 {
                for j in i..i + h {
                    let (a, b) = (z[j], z[j + h]);
                    z[j] = a + b;
                    z[j + h] = a - b;
                }
                i += 2 * h;
            }
        }
        const IN_L: [f32; 8] = [1.0, 0.0, 1.0, 0.0, -1.0, 0.0, -1.0, 0.0];
        const IN_R: [f32; 8] = [0.0, 1.0, 0.0, 1.0, 0.0, -1.0, 0.0, -1.0];
        for i in 0..8 {
            let n = self.buf[i].len();
            let v = z[i] * 0.353_553_4 + (x[0] * IN_L[i] + x[1] * IN_R[i]) * 3.0;
            self.buf[i][self.w[i]] = v.clamp(-4.0, 4.0);
            self.w[i] = (self.w[i] + 1) % n;
        }
        [
            0.25 * (y[0] + y[1] - y[2] - y[3] + y[4] - y[5] + y[6] - y[7]),
            0.25 * (y[0] - y[1] + y[2] - y[3] - y[4] + y[5] + y[6] - y[7]),
        ]
    }
}
/// Reverb / Reverb T3 tank: false = the comb tank of v0.5 (bit-identical), true = the FDN.
/// Set to true once the fit is proven. Fitted to the 8 Nov octave bands (band RMS, SIZE 0/50/100 %):
/// Reverb 2.6 / 1.6 / 3.1 dB (comb tank 4.5 / 2.2 / 2.5), Reverb T3 2.2 / 2.3 / 1.6 dB (4.4 / 2.3 / 1.3).
pub(crate) const REVERB_FDN: bool = false;/// The FDN's fitted shaping (HV-059 part 4): RT60 at SIZE 0 / 50 / 100 % (s), damping base and
/// slope over the LP knob, wet gain (dB) and low-shelf gain (dB, 180 Hz) at SIZE 0 / 50 / 100 %,
/// and the wet low-pass's cutoff (Hz) with the LP knob closed and open.
#[derive(Clone, Copy, Debug)]
pub struct FdnTune {
    pub rt: [f32; 3],
    pub damp0: f32,
    pub damp1: f32,
    pub wet_db: [f32; 3],
    pub shelf_db: [f32; 3],
    pub lp_hz: [f32; 2],
}
pub(crate) const FDN_REVERB: FdnTune = FdnTune { rt: [0.6, 1.4, 14.19], damp0: 0.449, damp1: 0.515, wet_db: [-16.59, -14.12, -9.0], shelf_db: [10.28, 5.12, -2.65], lp_hz: [10185.0, 18439.0] };pub(crate) const FDN_REVERB_T3: FdnTune = FdnTune { rt: [0.5, 3.1, 10.71], damp0: 0.298, damp1: 0.552, wet_db: [-14.12, -6.75, 0.66], shelf_db: [7.99, 2.56, -1.28], lp_hz: [32323.0, 22401.0] };#[cfg(test)]
thread_local! {
    /// Fitting override of the FDN's shaping (tests only).
    pub static FDN_OVERRIDE: std::cell::Cell<Option<FdnTune>> = const { std::cell::Cell::new(None) };
}
pub fn fdn_tune_default(kind: FxKind) -> FdnTune {
    if kind == ReverbT3 { FDN_REVERB_T3 } else { FDN_REVERB }
}
pub(crate) fn fdn_tune(kind: FxKind) -> FdnTune {    #[cfg(test)]
    if let Some(t) = FDN_OVERRIDE.with(|c| c.get()) {
        return t;
    }
    if kind == ReverbT3 { FDN_REVERB_T3 } else { FDN_REVERB }
}

/// Stereo Schroeder/Moorer reverb (8 combs, 4 allpasses per side). Estimated method.
pub(crate) struct Verb {    pub(crate) combs: [Vec<Comb>; 2],    pub(crate) aps: [Vec<Allpass>; 2],}
impl Verb {
    pub(crate) fn new(sr: f32) -> Self {
        let s = sr / 44100.0;
        let mk = |spread: usize| -> (Vec<Comb>, Vec<Allpass>) {
            let combs = [1116usize, 1188, 1277, 1356, 1422, 1491, 1557, 1617]
                .iter()
                .map(|&n| {
                    let base = (n + spread) as f32 * s;
                    Comb { buf: vec![0.0; (base * 1.6) as usize + 4], w: 0, base, filt: 0.0 }
                })
                .collect();
            let aps = [556usize, 441, 341, 225]
                .iter()
                .map(|&n| Allpass { buf: vec![0.0; ((n + spread) as f32 * s) as usize + 1], w: 0 })
                .collect();
            (combs, aps)
        };
        let (c0, a0) = mk(0);
        let (c1, a1) = mk(23);
        Verb { combs: [c0, c1], aps: [a0, a1] }
    }
    #[inline]
    pub(crate) fn tick(&mut self, x: [f32; 2], scale: f32, fb: f32, damp: f32) -> [f32; 2] {
        let input = (x[0] + x[1]) * 0.075;
        let mut out = [0.0f32; 2];
        for ch in 0..2 {
            let mut o = 0.0;
            for c in self.combs[ch].iter_mut() {
                o += c.tick(input, scale, fb, damp);
            }
            for a in self.aps[ch].iter_mut() {
                o = a.tick(o);
            }
            out[ch] = o;
        }
        out
    }
}

#[inline]
pub(crate) fn rand(state: &mut u32) -> f32 {    let mut x = *state;
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    *state = x;
    (x as f32 / u32::MAX as f32) * 2.0 - 1.0
}

/// LFO value 0..1 for a phase (0 = highest point, as the manual's LFO RESET describes);
/// `up` inverts the direction (UP button: "starting with the lowest frequency").
#[inline]
pub(crate) fn lfo_cos(ph: f64, up: bool) -> f32 {    let v = 0.5 + 0.5 * (2.0 * std::f64::consts::PI * ph).cos() as f32;
    if up { 1.0 - v } else { v }
}
/// Filter LFO shape: triangle at SHAPE 0, morphing into a saw tooth with a sharp decay at 1.
#[inline]
pub(crate) fn lfo_shape(ph: f64, shape: f32, up: bool) -> f32 {    let ph = ph.rem_euclid(1.0) as f32;
    let d = 0.5 - 0.49 * shape.clamp(0.0, 1.0);
    let v = if ph < d { 1.0 - ph / d } else { (ph - d) / (1.0 - d) };
    if up { 1.0 - v } else { v }
}

/// Envelope used by the "Pulse" effects: rises on peaks in the music, then decays.
#[derive(Clone, Copy, Default)]
pub(crate) struct PulseEnv {    pub(crate) env: f32,    pub(crate) peak: f32,    pub(crate) armed: bool,    pub(crate) t: f32,    pub(crate) on: bool,}
impl PulseEnv {
    /// Returns the pulse 0..1. `thr` is the peak threshold (fraction of the recent peak).
    #[inline]
    pub(crate) fn tick(&mut self, x: [f32; 2], thr: f32, attack_s: f32, decay_s: f32, sr: f32) -> f32 {
        let a = x[0].abs().max(x[1].abs());
        let ca = onepole_a(1.0 / 0.001, sr);
        let cr = onepole_a(1.0 / 0.05, sr);
        self.env += (a - self.env) * if a > self.env { ca } else { cr };
        self.peak = self.env.max(self.peak * (1.0 - 1.0 / (2.0 * sr)));
        if self.armed && self.env > thr * self.peak && self.peak > 1e-4 {
            self.armed = false;
            self.on = true;
            self.t = 0.0;
        }
        if self.env < 0.5 * thr * self.peak {
            self.armed = true;
        }
        if !self.on {
            return 0.0;
        }
        self.t += 1.0 / sr;
        let att = attack_s.max(1e-4);
        if self.t < att {
            self.t / att
        } else {
            let v = (-(self.t - att) / decay_s.max(1e-3)).exp();
            if v < 1e-4 {
                self.on = false;
            }
            v
        }
    }
}

/// Hann window for grain playback (two grains half a period apart sum to one).
#[inline]
pub(crate) fn hann(ph: f32) -> f32 {    let s = (PI * ph).sin();
    s * s
}

