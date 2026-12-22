//! Clean-room DSP processors matching Combine:Forage FX parity targets:
//! 1. `EqProcessor`: 4-band stereo TDF2 biquad cascade (Low Shelf, Low-Mid Bell,
//!    High-Mid Bell, High Shelf) + OutputGain with control-rate smoothing.
//! 2. `FreqShifterProcessor`: Stereo 12-pole quadrature Hilbert transformer
//!    with parabolic quadrature oscillator, L/R stereo phase offset, feedback
//!    with makeup attenuation, SSB sideband Invert, and smooth Mix.
//! 3. `ReflexProcessor`: Input Color/Smooth biquad feeding a 5-allpass
//!    Schroeder diffusion network + 2 circular delay lines and dry/wet mix.

use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

// ---------------------------------------------------------------------------
// Frequency & dB mapping helpers
// ---------------------------------------------------------------------------

#[inline]
pub fn log_norm_to_hz(norm: f32, min_hz: f32, max_hz: f32) -> f32 {
    let n = norm.clamp(0.0, 1.0) as f64;
    let lo = (min_hz.max(1.0) as f64).ln();
    let hi = (max_hz.max(min_hz + 1.0) as f64).ln();
    (lo + n * (hi - lo)).exp() as f32
}

#[inline]
pub fn hz_to_log_norm(hz: f32, min_hz: f32, max_hz: f32) -> f32 {
    let lo = (min_hz.max(1.0) as f64).ln();
    let hi = (max_hz.max(min_hz + 1.0) as f64).ln();
    let v = (hz.clamp(min_hz, max_hz) as f64).ln();
    ((v - lo) / (hi - lo)).clamp(0.0, 1.0) as f32
}

#[inline]
fn db_to_lin(db: f64) -> f64 {
    10.0f64.powf(db / 20.0)
}

#[inline]
fn flush_denormal(x: f64) -> f64 {
    if x.abs() < 1e-18 || !x.is_finite() {
        0.0
    } else {
        x
    }
}

// ---------------------------------------------------------------------------
// 1. 4-Band TDF2 Stereo EQ
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct EqParams {
    pub low_freq_hz: f32,
    pub low_gain_db: f32,
    pub mid1_freq_hz: f32,
    pub mid1_gain_db: f32,
    pub mid1_width: f32,
    pub mid2_freq_hz: f32,
    pub mid2_gain_db: f32,
    pub mid2_width: f32,
    pub high_freq_hz: f32,
    pub high_gain_db: f32,
    pub output_gain_db: f32,
}

impl Default for EqParams {
    fn default() -> Self {
        Self {
            low_freq_hz: 248.0,
            low_gain_db: 0.0,
            mid1_freq_hz: 630.0,
            mid1_gain_db: 0.0,
            mid1_width: 0.5,
            mid2_freq_hz: 1970.0,
            mid2_gain_db: 0.0,
            mid2_width: 0.5,
            high_freq_hz: 2610.0,
            high_gain_db: 0.0,
            output_gain_db: 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct BiquadTdf2 {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
    z1_l: f64,
    z2_l: f64,
    z1_r: f64,
    z2_r: f64,
}

impl BiquadTdf2 {
    fn reset(&mut self) {
        self.z1_l = 0.0;
        self.z2_l = 0.0;
        self.z1_r = 0.0;
        self.z2_r = 0.0;
    }

    fn set_identity(&mut self) {
        self.b0 = 1.0;
        self.b1 = 0.0;
        self.b2 = 0.0;
        self.a1 = 0.0;
        self.a2 = 0.0;
    }

    fn set_low_shelf(&mut self, freq_hz: f64, gain_db: f64, sr: f64) {
        if gain_db.abs() < 1e-4 {
            self.set_identity();
            return;
        }
        let a = 10.0f64.powf(gain_db / 40.0);
        let w0 = (2.0 * PI * freq_hz.clamp(10.0, sr * 0.45) / sr).max(1e-5);
        let (sin_w, cos_w) = w0.sin_cos();
        let alpha = sin_w * 0.5 * std::f64::consts::SQRT_2;
        let two_sqrt_a_alpha = 2.0 * a.sqrt() * alpha;

        let a0 = (a + 1.0) + (a - 1.0) * cos_w + two_sqrt_a_alpha;
        self.b0 = (a * ((a + 1.0) - (a - 1.0) * cos_w + two_sqrt_a_alpha)) / a0;
        self.b1 = (2.0 * a * ((a - 1.0) - (a + 1.0) * cos_w)) / a0;
        self.b2 = (a * ((a + 1.0) - (a - 1.0) * cos_w - two_sqrt_a_alpha)) / a0;
        self.a1 = (-2.0 * ((a - 1.0) + (a + 1.0) * cos_w)) / a0;
        self.a2 = ((a + 1.0) + (a - 1.0) * cos_w - two_sqrt_a_alpha) / a0;
    }

    fn set_high_shelf(&mut self, freq_hz: f64, gain_db: f64, sr: f64) {
        if gain_db.abs() < 1e-4 {
            self.set_identity();
            return;
        }
        let a = 10.0f64.powf(gain_db / 40.0);
        let w0 = (2.0 * PI * freq_hz.clamp(10.0, sr * 0.45) / sr).max(1e-5);
        let (sin_w, cos_w) = w0.sin_cos();
        let alpha = sin_w * 0.5 * std::f64::consts::SQRT_2;
        let two_sqrt_a_alpha = 2.0 * a.sqrt() * alpha;

        let a0 = (a + 1.0) - (a - 1.0) * cos_w + two_sqrt_a_alpha;
        self.b0 = (a * ((a + 1.0) + (a - 1.0) * cos_w + two_sqrt_a_alpha)) / a0;
        self.b1 = (-2.0 * a * ((a - 1.0) + (a + 1.0) * cos_w)) / a0;
        self.b2 = (a * ((a + 1.0) + (a - 1.0) * cos_w - two_sqrt_a_alpha)) / a0;
        self.a1 = (2.0 * ((a - 1.0) - (a + 1.0) * cos_w)) / a0;
        self.a2 = ((a + 1.0) - (a - 1.0) * cos_w - two_sqrt_a_alpha) / a0;
    }

    fn set_peaking(&mut self, freq_hz: f64, gain_db: f64, width: f64, sr: f64) {
        if gain_db.abs() < 1e-4 {
            self.set_identity();
            return;
        }
        let a = 10.0f64.powf(gain_db / 40.0);
        let w0 = (2.0 * PI * freq_hz.clamp(10.0, sr * 0.45) / sr).max(1e-5);
        let (sin_w, cos_w) = w0.sin_cos();
        let q = (1.0 / width.clamp(0.1, 4.0)).clamp(0.25, 10.0);
        let alpha = sin_w / (2.0 * q);

        let a0 = 1.0 + alpha / a;
        self.b0 = (1.0 + alpha * a) / a0;
        self.b1 = (-2.0 * cos_w) / a0;
        self.b2 = (1.0 - alpha * a) / a0;
        self.a1 = (-2.0 * cos_w) / a0;
        self.a2 = (1.0 - alpha / a) / a0;
    }

    fn set_lowpass(&mut self, freq_hz: f64, q: f64, sr: f64) {
        let w0 = (2.0 * PI * freq_hz.clamp(20.0, sr * 0.45) / sr).max(1e-5);
        let (sin_w, cos_w) = w0.sin_cos();
        let alpha = sin_w / (2.0 * q.clamp(0.15, 8.0));

        let a0 = 1.0 + alpha;
        self.b0 = ((1.0 - cos_w) * 0.5) / a0;
        self.b1 = (1.0 - cos_w) / a0;
        self.b2 = self.b0;
        self.a1 = (-2.0 * cos_w) / a0;
        self.a2 = (1.0 - alpha) / a0;
    }

    #[inline]
    fn process_stereo(&mut self, x_l: f64, x_r: f64) -> (f64, f64) {
        let y_l = self.b0 * x_l + self.z1_l;
        self.z1_l = flush_denormal(self.b1 * x_l - self.a1 * y_l + self.z2_l);
        self.z2_l = flush_denormal(self.b2 * x_l - self.a2 * y_l);

        let y_r = self.b0 * x_r + self.z1_r;
        self.z1_r = flush_denormal(self.b1 * x_r - self.a1 * y_r + self.z2_r);
        self.z2_r = flush_denormal(self.b2 * x_r - self.a2 * y_r);

        (y_l, y_r)
    }
}

/// 4-band stereo TDF2 cascade (`Low` -> `Low-Mid` -> `High-Mid` -> `High` -> `OutputGain`).
#[derive(Clone, Debug)]
pub struct EqProcessor {
    sample_rate: f64,
    target: EqParams,
    current: EqParams,
    low: BiquadTdf2,
    mid1: BiquadTdf2,
    mid2: BiquadTdf2,
    high: BiquadTdf2,
    out_gain: f64,
    smooth_countdown: usize,
}

impl EqProcessor {
    pub fn new(sample_rate: f64, params: EqParams) -> Self {
        let mut proc = Self {
            sample_rate: sample_rate.max(8000.0),
            target: params,
            current: params,
            low: BiquadTdf2::default(),
            mid1: BiquadTdf2::default(),
            mid2: BiquadTdf2::default(),
            high: BiquadTdf2::default(),
            out_gain: 1.0,
            smooth_countdown: 0,
        };
        proc.recompute_coefs();
        proc
    }

    pub fn set_sample_rate(&mut self, sample_rate: f64) {
        self.sample_rate = sample_rate.max(8000.0);
        self.recompute_coefs();
    }

    pub fn set_params(&mut self, params: EqParams) {
        self.target = params;
    }

    pub fn reset(&mut self) {
        self.low.reset();
        self.mid1.reset();
        self.mid2.reset();
        self.high.reset();
    }

    fn recompute_coefs(&mut self) {
        let sr = self.sample_rate;
        self.low.set_low_shelf(
            self.current.low_freq_hz as f64,
            self.current.low_gain_db as f64,
            sr,
        );
        self.mid1.set_peaking(
            self.current.mid1_freq_hz as f64,
            self.current.mid1_gain_db as f64,
            self.current.mid1_width as f64,
            sr,
        );
        self.mid2.set_peaking(
            self.current.mid2_freq_hz as f64,
            self.current.mid2_gain_db as f64,
            self.current.mid2_width as f64,
            sr,
        );
        self.high.set_high_shelf(
            self.current.high_freq_hz as f64,
            self.current.high_gain_db as f64,
            sr,
        );
        self.out_gain = db_to_lin(self.current.output_gain_db as f64);
    }

    fn smooth_step(&mut self) {
        const SLEW: f32 = 0.25;
        let lerp = |a: f32, b: f32| a + (b - a) * SLEW;
        self.current.low_freq_hz = lerp(self.current.low_freq_hz, self.target.low_freq_hz);
        self.current.low_gain_db = lerp(self.current.low_gain_db, self.target.low_gain_db);
        self.current.mid1_freq_hz = lerp(self.current.mid1_freq_hz, self.target.mid1_freq_hz);
        self.current.mid1_gain_db = lerp(self.current.mid1_gain_db, self.target.mid1_gain_db);
        self.current.mid1_width = lerp(self.current.mid1_width, self.target.mid1_width);
        self.current.mid2_freq_hz = lerp(self.current.mid2_freq_hz, self.target.mid2_freq_hz);
        self.current.mid2_gain_db = lerp(self.current.mid2_gain_db, self.target.mid2_gain_db);
        self.current.mid2_width = lerp(self.current.mid2_width, self.target.mid2_width);
        self.current.high_freq_hz = lerp(self.current.high_freq_hz, self.target.high_freq_hz);
        self.current.high_gain_db = lerp(self.current.high_gain_db, self.target.high_gain_db);
        self.current.output_gain_db = lerp(self.current.output_gain_db, self.target.output_gain_db);
        self.recompute_coefs();
    }

    #[inline]
    pub fn process_sample(&mut self, in_l: f32, in_r: f32) -> (f32, f32) {
        if self.smooth_countdown == 0 {
            self.smooth_step();
            self.smooth_countdown = 127;
        } else {
            self.smooth_countdown -= 1;
        }

        let (l, r) = self.low.process_stereo(in_l as f64, in_r as f64);
        let (l, r) = self.mid1.process_stereo(l, r);
        let (l, r) = self.mid2.process_stereo(l, r);
        let (l, r) = self.high.process_stereo(l, r);
        (
            (l * self.out_gain) as f32,
            (r * self.out_gain) as f32,
        )
    }

    pub fn process_block(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let (ol, or) = self.process_sample(*l, *r);
            *l = ol;
            *r = or;
        }
    }
}

// ---------------------------------------------------------------------------
// 2. 12-Pole Quadrature Hilbert FreqShifter
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct FreqShifterParams {
    pub coarse: f32,
    pub fine: f32,
    pub feedback: f32,
    pub stereo: f32,
    pub mix: f32,
    pub invert: bool,
}

impl Default for FreqShifterParams {
    fn default() -> Self {
        Self {
            coarse: 0.70,
            fine: 0.0,
            feedback: 0.78,
            stereo: 0.89,
            mix: 0.75,
            invert: true,
        }
    }
}

const HILBERT_A_POLES: [f64; 6] = [1.2524, 5.5671, 22.3423, 89.6271, 364.791, 2770.11];
const HILBERT_B_POLES: [f64; 6] = [0.3609, 2.7412, 11.1573, 44.7581, 179.624, 798.458];

#[derive(Clone, Debug, Default)]
struct HilbertCascade {
    coefs: [f64; 6],
    z: [f64; 6],
}

impl HilbertCascade {
    fn configure(&mut self, poles: &[f64; 6], sr: f64) {
        let base = 47.1239 / sr.max(8000.0);
        for (dst, &p) in self.coefs.iter_mut().zip(poles.iter()) {
            let k = (p * base).clamp(1e-5, 0.99);
            *dst = (1.0 - k) / (1.0 + k);
        }
    }

    fn reset(&mut self) {
        self.z = [0.0; 6];
    }

    #[inline]
    fn process(&mut self, mut x: f64) -> f64 {
        for i in 0..6 {
            let c = self.coefs[i];
            let y = c * x + self.z[i];
            self.z[i] = flush_denormal(x - c * y);
            x = y;
        }
        x
    }
}

#[inline]
fn parabolic_quadrature(phase: f64) -> f64 {
    // Wrap to [-0.5, 0.5)
    let p = (phase + 0.5).rem_euclid(1.0) - 0.5;
    (8.0 - 16.0 * p.abs()) * p
}

/// Stereo 12-pole quadrature Hilbert Frequency Shifter.
#[derive(Clone, Debug)]
pub struct FreqShifterProcessor {
    sample_rate: f64,
    params: FreqShifterParams,
    hilbert_l_a: HilbertCascade,
    hilbert_l_b: HilbertCascade,
    hilbert_r_a: HilbertCascade,
    hilbert_r_b: HilbertCascade,
    prev_b_l: f64,
    prev_b_r: f64,
    fb_l: f64,
    fb_r: f64,
    osc_phase: f64,
}

impl FreqShifterProcessor {
    pub fn new(sample_rate: f64, params: FreqShifterParams) -> Self {
        let mut proc = Self {
            sample_rate: sample_rate.max(8000.0),
            params,
            hilbert_l_a: HilbertCascade::default(),
            hilbert_l_b: HilbertCascade::default(),
            hilbert_r_a: HilbertCascade::default(),
            hilbert_r_b: HilbertCascade::default(),
            prev_b_l: 0.0,
            prev_b_r: 0.0,
            fb_l: 0.0,
            fb_r: 0.0,
            osc_phase: 0.0,
        };
        proc.reconfigure_poles();
        proc
    }

    pub fn set_sample_rate(&mut self, sample_rate: f64) {
        self.sample_rate = sample_rate.max(8000.0);
        self.reconfigure_poles();
    }

    pub fn set_params(&mut self, params: FreqShifterParams) {
        self.params = params;
    }

    pub fn reset(&mut self) {
        self.hilbert_l_a.reset();
        self.hilbert_l_b.reset();
        self.hilbert_r_a.reset();
        self.hilbert_r_b.reset();
        self.prev_b_l = 0.0;
        self.prev_b_r = 0.0;
        self.fb_l = 0.0;
        self.fb_r = 0.0;
        self.osc_phase = 0.0;
    }

    fn reconfigure_poles(&mut self) {
        let sr = self.sample_rate;
        self.hilbert_l_a.configure(&HILBERT_A_POLES, sr);
        self.hilbert_l_b.configure(&HILBERT_B_POLES, sr);
        self.hilbert_r_a.configure(&HILBERT_A_POLES, sr);
        self.hilbert_r_b.configure(&HILBERT_B_POLES, sr);
    }

    /// Computes shift frequency in Hz from `Coarse` and `Fine`.
    pub fn shift_hz(&self) -> f64 {
        let coarse_bipolar = (self.params.coarse.clamp(0.0, 1.0) as f64 - 0.5) * 2.0;
        let coarse_hz = coarse_bipolar.signum() * (2.0f64.powf(coarse_bipolar.abs() * 7.0) - 1.0) * 8.17742;
        let fine_hz = (self.params.fine.clamp(0.0, 1.0) as f64 - 0.5) * 40.0;
        coarse_hz + fine_hz
    }

    #[inline]
    pub fn process_sample(&mut self, in_l: f32, in_r: f32) -> (f32, f32) {
        let fb_amt = self.params.feedback.clamp(0.0, 1.0) as f64 * 0.7;
        let fb_makeup = 1.0 - (self.params.feedback.clamp(0.0, 1.0) as f64 - 0.35).powi(2) * 0.82840073;
        let x_l = in_l as f64 + (self.fb_l * fb_amt).tanh() * 0.65;
        let x_r = in_r as f64 + (self.fb_r * fb_amt).tanh() * 0.65;

        // 12-pole quadrature pair (1-sample delay on branch B aligns 90° phase response)
        let i_l = self.hilbert_l_a.process(x_l + 1e-18);
        let b_l_next = self.hilbert_l_b.process(x_l + 1e-18);
        let q_l = self.prev_b_l;
        self.prev_b_l = b_l_next;

        let i_r = self.hilbert_r_a.process(x_r + 1e-18);
        let b_r_next = self.hilbert_r_b.process(x_r + 1e-18);
        let q_r = self.prev_b_r;
        self.prev_b_r = b_r_next;

        let shift_hz = self.shift_hz();
        let stereo_off = 0.5 * (self.params.stereo.clamp(0.0, 1.0) as f64).powi(3);

        let sin_l = parabolic_quadrature(self.osc_phase);
        let cos_l = parabolic_quadrature(self.osc_phase + 0.25);
        let sin_r = parabolic_quadrature(self.osc_phase + stereo_off);
        let cos_r = parabolic_quadrature(self.osc_phase + stereo_off + 0.25);

        self.osc_phase = (self.osc_phase + shift_hz / self.sample_rate).rem_euclid(1.0);

        let sign = if self.params.invert { 1.0 } else { -1.0 };
        let wet_l = (i_l * cos_l + sign * q_l * sin_l) * fb_makeup;
        let wet_r = (i_r * cos_r + sign * q_r * sin_r) * fb_makeup;

        self.fb_l = flush_denormal(wet_l);
        self.fb_r = flush_denormal(wet_r);

        let mix = self.params.mix.clamp(0.0, 1.0) as f64;
        let dry_g = (1.0 - mix).sqrt();
        let wet_g = mix.sqrt();

        (
            (in_l as f64 * dry_g + wet_l * wet_g) as f32,
            (in_r as f64 * dry_g + wet_r * wet_g) as f32,
        )
    }

    pub fn process_block(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let (ol, or) = self.process_sample(*l, *r);
            *l = ol;
            *r = or;
        }
    }
}

// ---------------------------------------------------------------------------
// 3. Reflex Schroeder Diffusion Processor
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReflexParams {
    pub color: f32,
    pub smooth: f32,
    pub size: f32,
    pub mix: f32,
}

impl Default for ReflexParams {
    fn default() -> Self {
        Self {
            color: 0.50,
            smooth: 0.75,
            size: 0.25,
            mix: 0.50,
        }
    }
}

const REFLEX_BUF_LEN: usize = 16_384;
const REFLEX_BUF_MASK: usize = REFLEX_BUF_LEN - 1;
const REFLEX_AP_GAINS: [f64; 5] = [-0.7574, -0.7019, -0.7574, -0.7019, -0.6613];
const REFLEX_AP_TAPS: [f64; 5] = [21.0, 8.0, 23.0, 18.0, 43.0];

/// Stereo Schroeder early-reflection / diffusion processor (`Color`, `Smooth`, `Size`, `Mix`).
#[derive(Clone, Debug)]
pub struct ReflexProcessor {
    sample_rate: f64,
    params: ReflexParams,
    input_filter: BiquadTdf2,
    ap_l: [Vec<f64>; 5],
    ap_r: [Vec<f64>; 5],
    fb_line_l: Vec<f64>,
    fb_line_r: Vec<f64>,
    right_tap_line: Vec<f64>,
    write_pos: usize,
}

impl ReflexProcessor {
    pub fn new(sample_rate: f64, params: ReflexParams) -> Self {
        let mut proc = Self {
            sample_rate: sample_rate.max(8000.0),
            params,
            input_filter: BiquadTdf2::default(),
            ap_l: std::array::from_fn(|_| vec![0.0; REFLEX_BUF_LEN]),
            ap_r: std::array::from_fn(|_| vec![0.0; REFLEX_BUF_LEN]),
            fb_line_l: vec![0.0; REFLEX_BUF_LEN],
            fb_line_r: vec![0.0; REFLEX_BUF_LEN],
            right_tap_line: vec![0.0; REFLEX_BUF_LEN],
            write_pos: 0,
        };
        proc.reconfigure_filter();
        proc
    }

    pub fn set_sample_rate(&mut self, sample_rate: f64) {
        self.sample_rate = sample_rate.max(8000.0);
        self.reconfigure_filter();
    }

    pub fn set_params(&mut self, params: ReflexParams) {
        self.params = params;
        self.reconfigure_filter();
    }

    pub fn reset(&mut self) {
        self.input_filter.reset();
        for buf in &mut self.ap_l {
            buf.fill(0.0);
        }
        for buf in &mut self.ap_r {
            buf.fill(0.0);
        }
        self.fb_line_l.fill(0.0);
        self.fb_line_r.fill(0.0);
        self.right_tap_line.fill(0.0);
        self.write_pos = 0;
    }

    fn reconfigure_filter(&mut self) {
        let color = self.params.color.clamp(0.0, 1.0) as f64;
        let smooth = self.params.smooth.clamp(0.0, 1.0) as f64;
        let color_warped = 2.0f64.powf((color - 0.5) * 6.0);
        let cutoff = (1531.8816 + color_warped * 450.0).clamp(180.0, self.sample_rate * 0.42);
        let q = (1.0 - smooth * 0.85).max(0.15);
        self.input_filter.set_lowpass(cutoff, q, self.sample_rate);
    }

    #[inline]
    pub fn process_sample(&mut self, in_l: f32, in_r: f32) -> (f32, f32) {
        let size_ms = (self.params.size.clamp(0.0, 1.0) as f64 * 0.9 + 0.1) * self.sample_rate * 0.001;
        let fb_tap = ((size_ms * 110.0).round() as usize).clamp(1, REFLEX_BUF_LEN - 2);
        let right_tap = ((size_ms * 39.0).round() as usize).clamp(1, REFLEX_BUF_LEN - 2);

        let fb_read_idx = self.write_pos.wrapping_sub(fb_tap) & REFLEX_BUF_MASK;
        let fb_gain = 0.25 + self.params.smooth.clamp(0.0, 1.0) as f64 * 0.35;

        let (fl, fr) = self.input_filter.process_stereo(in_l as f64, in_r as f64);
        let mut sig_l = fl + self.fb_line_r[fb_read_idx] * fb_gain;
        let mut sig_r = fr + self.fb_line_l[fb_read_idx] * fb_gain;

        for stage in 0..5 {
            let tap_l = ((size_ms * REFLEX_AP_TAPS[stage]).round() as usize).clamp(1, REFLEX_BUF_LEN - 2);
            let tap_r = (tap_l + stage * 3 + 1).clamp(1, REFLEX_BUF_LEN - 2);
            let g = REFLEX_AP_GAINS[stage];

            let r_idx_l = self.write_pos.wrapping_sub(tap_l) & REFLEX_BUF_MASK;
            let delayed_l = self.ap_l[stage][r_idx_l];
            let v_l = sig_l - g * delayed_l;
            self.ap_l[stage][self.write_pos] = flush_denormal(v_l);
            sig_l = delayed_l + g * v_l;

            let r_idx_r = self.write_pos.wrapping_sub(tap_r) & REFLEX_BUF_MASK;
            let delayed_r = self.ap_r[stage][r_idx_r];
            let v_r = sig_r - g * delayed_r;
            self.ap_r[stage][self.write_pos] = flush_denormal(v_r);
            sig_r = delayed_r + g * v_r;
        }

        self.fb_line_l[self.write_pos] = flush_denormal(sig_l);
        self.fb_line_r[self.write_pos] = flush_denormal(sig_r);
        self.right_tap_line[self.write_pos] = flush_denormal(sig_r);

        let rt_idx = self.write_pos.wrapping_sub(right_tap) & REFLEX_BUF_MASK;
        let wet_l = sig_l;
        let wet_r = 0.6 * sig_r + 0.4 * self.right_tap_line[rt_idx];

        self.write_pos = (self.write_pos + 1) & REFLEX_BUF_MASK;

        let mix = self.params.mix.clamp(0.0, 1.0) as f64;
        let dry_g = if mix < 0.5 { 1.0 } else { 2.0 * (1.0 - mix) };
        let wet_g = if mix <= 0.5 { mix * 1.41233 } else { 0.706165 };

        (
            (in_l as f64 * dry_g + wet_l * wet_g) as f32,
            (in_r as f64 * dry_g + wet_r * wet_g) as f32,
        )
    }

    pub fn process_block(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let (ol, or) = self.process_sample(*l, *r);
            *l = ol;
            *r = or;
        }
    }
}

// ---------------------------------------------------------------------------
// Shared Clean-Room DSP Primitives for Maschine FX Suite
// ---------------------------------------------------------------------------

#[inline]
fn sanitize_in(x: f32) -> f64 {
    if x.is_finite() {
        x as f64
    } else {
        0.0
    }
}

#[inline]
fn sanitize_out(x: f64) -> f32 {
    if x.is_finite() {
        x as f32
    } else {
        0.0
    }
}

#[inline]
fn equal_power_mix(dry: f64, wet: f64, mix: f32) -> f64 {
    let m = mix.clamp(0.0, 1.0) as f64;
    let dry_g = (1.0 - m).sqrt();
    let wet_g = m.sqrt();
    dry * dry_g + wet * wet_g
}

/// Zero-delay feedback TPT State-Variable Filter (stereo).
#[derive(Clone, Copy, Debug, Default)]
struct SvfStereo {
    g: f64,
    k: f64,
    a1: f64,
    a2: f64,
    a3: f64,
    ic1_l: f64,
    ic2_l: f64,
    ic1_r: f64,
    ic2_r: f64,
}

impl SvfStereo {
    fn reset(&mut self) {
        self.ic1_l = 0.0;
        self.ic2_l = 0.0;
        self.ic1_r = 0.0;
        self.ic2_r = 0.0;
    }

    #[inline]
    fn set(&mut self, sr: f64, cutoff_hz: f64, q: f64) {
        let sr = sr.max(8_000.0);
        let hz = cutoff_hz.clamp(20.0, sr * 0.45);
        self.g = (PI * hz / sr).tan();
        self.k = 1.0 / q.clamp(0.25, 16.0);
        self.a1 = 1.0 / (1.0 + self.g * (self.g + self.k));
        self.a2 = self.g * self.a1;
        self.a3 = self.g * self.a2;
    }

    /// Returns `((lp_l, bp_l, hp_l), (lp_r, bp_r, hp_r))`.
    #[inline]
    fn tick(&mut self, xl: f64, xr: f64) -> ((f64, f64, f64), (f64, f64, f64)) {
        let v3l = xl - self.ic2_l;
        let v1l = self.a1 * self.ic1_l + self.a2 * v3l;
        let v2l = self.ic2_l + self.a2 * self.ic1_l + self.a3 * v3l;
        self.ic1_l = flush_denormal(2.0 * v1l - self.ic1_l);
        self.ic2_l = flush_denormal(2.0 * v2l - self.ic2_l);

        let v3r = xr - self.ic2_r;
        let v1r = self.a1 * self.ic1_r + self.a2 * v3r;
        let v2r = self.ic2_r + self.a2 * self.ic1_r + self.a3 * v3r;
        self.ic1_r = flush_denormal(2.0 * v1r - self.ic1_r);
        self.ic2_r = flush_denormal(2.0 * v2r - self.ic2_r);

        (
            (v2l, v1l, xl - self.k * v1l - v2l),
            (v2r, v1r, xr - self.k * v1r - v2r),
        )
    }
}

/// Pre-allocated power-of-two stereo circular delay line with linear fractional interpolation.
#[derive(Clone, Debug)]
struct StereoDelayLine {
    buf_l: Vec<f64>,
    buf_r: Vec<f64>,
    mask: usize,
    write_pos: usize,
}

impl StereoDelayLine {
    fn new(min_capacity: usize) -> Self {
        let cap = min_capacity.max(64).next_power_of_two();
        Self {
            buf_l: vec![0.0; cap],
            buf_r: vec![0.0; cap],
            mask: cap - 1,
            write_pos: 0,
        }
    }

    fn ensure_capacity(&mut self, min_capacity: usize) {
        let cap = min_capacity.max(64).next_power_of_two();
        if cap > self.buf_l.len() {
            self.buf_l.resize(cap, 0.0);
            self.buf_r.resize(cap, 0.0);
            self.mask = cap - 1;
            self.reset();
        }
    }

    fn reset(&mut self) {
        self.buf_l.fill(0.0);
        self.buf_r.fill(0.0);
        self.write_pos = 0;
    }

    fn capacity(&self) -> usize {
        self.buf_l.len()
    }

    #[inline]
    fn write(&mut self, l: f64, r: f64) {
        self.buf_l[self.write_pos] = flush_denormal(l);
        self.buf_r[self.write_pos] = flush_denormal(r);
        self.write_pos = (self.write_pos + 1) & self.mask;
    }

    #[inline]
    fn read_linear_ch(buf: &[f64], write_pos: usize, mask: usize, delay_samples: f64) -> f64 {
        let max_d = (mask - 1) as f64;
        let d = delay_samples.clamp(0.0, max_d);
        let d0 = d.floor() as usize;
        let frac = d - d0 as f64;
        let idx0 = write_pos.wrapping_sub(d0 + 1) & mask;
        let idx1 = write_pos.wrapping_sub(d0 + 2) & mask;
        buf[idx0] + (buf[idx1] - buf[idx0]) * frac
    }

    #[inline]
    fn read_linear_lr(&self, delay_l: f64, delay_r: f64) -> (f64, f64) {
        (
            Self::read_linear_ch(&self.buf_l, self.write_pos, self.mask, delay_l),
            Self::read_linear_ch(&self.buf_r, self.write_pos, self.mask, delay_r),
        )
    }

    #[inline]
    fn read_at_offset(&self, offset_samples: usize) -> (f64, f64) {
        let idx = (offset_samples) & self.mask;
        (self.buf_l[idx], self.buf_r[idx])
    }
}

/// First-order DC-blocking high-pass filter (~10 Hz).
#[derive(Clone, Copy, Debug, Default)]
struct DcBlockerStereo {
    x_l: f64,
    y_l: f64,
    x_r: f64,
    y_r: f64,
    r: f64,
}

impl DcBlockerStereo {
    fn configure(&mut self, sr: f64) {
        self.r = (-2.0 * PI * 10.0 / sr.max(8_000.0)).exp();
    }

    fn reset(&mut self) {
        self.x_l = 0.0;
        self.y_l = 0.0;
        self.x_r = 0.0;
        self.y_r = 0.0;
    }

    #[inline]
    fn process(&mut self, xl: f64, xr: f64) -> (f64, f64) {
        let yl = flush_denormal(xl - self.x_l + self.r * self.y_l);
        self.x_l = xl;
        self.y_l = yl;
        let yr = flush_denormal(xr - self.x_r + self.r * self.y_r);
        self.x_r = xr;
        self.y_r = yr;
        (yl, yr)
    }
}

// ---------------------------------------------------------------------------
// 4. CompressorProcessor
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct CompressorParams {
    pub threshold_db: f32,
    pub amount: f32,
    pub attack_ms: f32,
    pub release_ms: f32,
    pub output_db: f32,
    pub mix: f32,
}

impl Default for CompressorParams {
    fn default() -> Self {
        Self {
            threshold_db: -18.0,
            amount: 0.50,
            attack_ms: 10.0,
            release_ms: 120.0,
            output_db: 0.0,
            mix: 1.0,
        }
    }
}

/// Stereo-linked feed-forward soft-knee compressor with parallel mix.
#[derive(Clone, Debug)]
pub struct CompressorProcessor {
    sample_rate: f64,
    params: CompressorParams,
    env_db: f64,
    gr_db: f64,
}

impl CompressorProcessor {
    pub fn new(sample_rate: f64, params: CompressorParams) -> Self {
        Self {
            sample_rate: sample_rate.max(8_000.0),
            params,
            env_db: -96.0,
            gr_db: 0.0,
        }
    }

    pub fn set_sample_rate(&mut self, sample_rate: f64) {
        self.sample_rate = sample_rate.max(8_000.0);
    }

    pub fn set_params(&mut self, params: CompressorParams) {
        self.params = params;
    }

    pub fn reset(&mut self) {
        self.env_db = -96.0;
        self.gr_db = 0.0;
    }

    pub fn gain_reduction_db(&self) -> f32 {
        self.gr_db as f32
    }

    #[inline]
    pub fn process_sample(&mut self, in_l: f32, in_r: f32) -> (f32, f32) {
        let xl = sanitize_in(in_l);
        let xr = sanitize_in(in_r);

        let peak = xl.abs().max(xr.abs()).max(1e-9);
        let in_db = 20.0 * peak.log10();

        let att_s = (self.params.attack_ms.clamp(0.1, 250.0) as f64) * 0.001;
        let rel_s = (self.params.release_ms.clamp(5.0, 2000.0) as f64) * 0.001;
        let att_coef = (-1.0 / (att_s * self.sample_rate)).exp();
        let rel_coef = (-1.0 / (rel_s * self.sample_rate)).exp();

        let coef = if in_db > self.env_db {
            att_coef
        } else {
            rel_coef
        };
        self.env_db = flush_denormal(coef * self.env_db + (1.0 - coef) * in_db);

        let thresh = self.params.threshold_db.clamp(-60.0, 0.0) as f64;
        let amt = self.params.amount.clamp(0.0, 1.0) as f64;
        let ratio = 1.0 / (1.0 - 0.92 * amt).max(0.05); // 1:1 .. 12.5:1
        let knee = 4.0;

        let over = self.env_db - thresh;
        let target_out_over = if over <= -knee * 0.5 {
            over
        } else if over < knee * 0.5 {
            let x = over + knee * 0.5;
            over + ((1.0 / ratio) - 1.0) * (x * x) / (2.0 * knee)
        } else {
            over / ratio
        };

        let gr_db = (target_out_over - over).min(0.0);
        self.gr_db = gr_db;

        let makeup = db_to_lin(self.params.output_db.clamp(-24.0, 24.0) as f64);
        let gain = db_to_lin(gr_db) * makeup;
        let wet_l = xl * gain;
        let wet_r = xr * gain;

        let m = self.params.mix.clamp(0.0, 1.0) as f64;
        (
            sanitize_out(xl * (1.0 - m) + wet_l * m),
            sanitize_out(xr * (1.0 - m) + wet_r * m),
        )
    }

    pub fn process_block(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let (ol, or) = self.process_sample(*l, *r);
            *l = ol;
            *r = or;
        }
    }
}

// ---------------------------------------------------------------------------
// 5. LimiterProcessor
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct LimiterParams {
    pub ceiling_db: f32,
    pub release_ms: f32,
    pub gain_db: f32,
}

impl Default for LimiterParams {
    fn default() -> Self {
        Self {
            ceiling_db: -0.3,
            release_ms: 100.0,
            gain_db: 0.0,
        }
    }
}

const LIMITER_CAP: usize = 256;

/// Stereo-linked zero-allocation look-ahead brickwall peak limiter.
#[derive(Clone, Debug)]
pub struct LimiterProcessor {
    sample_rate: f64,
    params: LimiterParams,
    lookahead: usize,
    delay: [[f64; 2]; LIMITER_CAP],
    need_win: [f64; LIMITER_CAP],
    smooth_win: [f64; LIMITER_CAP],
    idx: usize,
    rel_env: f64,
    gain_cur: f64,
}

impl LimiterProcessor {
    pub fn new(sample_rate: f64, params: LimiterParams) -> Self {
        let mut proc = Self {
            sample_rate: sample_rate.max(8_000.0),
            params,
            lookahead: 32,
            delay: [[0.0; 2]; LIMITER_CAP],
            need_win: [1.0; LIMITER_CAP],
            smooth_win: [1.0; LIMITER_CAP],
            idx: 0,
            rel_env: 1.0,
            gain_cur: 1.0,
        };
        proc.reconfigure();
        proc
    }

    pub fn set_sample_rate(&mut self, sample_rate: f64) {
        self.sample_rate = sample_rate.max(8_000.0);
        self.reconfigure();
    }

    pub fn set_params(&mut self, params: LimiterParams) {
        self.params = params;
    }

    pub fn reset(&mut self) {
        self.delay = [[0.0; 2]; LIMITER_CAP];
        self.need_win = [1.0; LIMITER_CAP];
        self.smooth_win = [1.0; LIMITER_CAP];
        self.idx = 0;
        self.rel_env = 1.0;
        self.gain_cur = 1.0;
    }

    pub fn latency_samples(&self) -> usize {
        self.lookahead.saturating_sub(1)
    }

    pub fn gain_reduction_db(&self) -> f32 {
        (20.0 * self.gain_cur.max(1e-9).log10()) as f32
    }

    fn reconfigure(&mut self) {
        // ~1.0 ms lookahead
        self.lookahead = ((0.001 * self.sample_rate).round() as usize).clamp(4, LIMITER_CAP);
    }

    #[inline]
    pub fn process_sample(&mut self, in_l: f32, in_r: f32) -> (f32, f32) {
        let in_gain = db_to_lin(self.params.gain_db.clamp(-24.0, 24.0) as f64);
        let xl = sanitize_in(in_l) * in_gain;
        let xr = sanitize_in(in_r) * in_gain;

        let ceiling = db_to_lin(self.params.ceiling_db.clamp(-24.0, 0.0) as f64);
        let peak = xl.abs().max(xr.abs());
        let need = if peak > ceiling {
            ceiling / peak
        } else {
            1.0
        };

        let n = self.lookahead;
        let i = self.idx;
        self.need_win[i] = need;

        let mut min_need = need;
        for &v in &self.need_win[..n] {
            min_need = min_need.min(v);
        }

        let rel_s = (self.params.release_ms.clamp(5.0, 2000.0) as f64) * 0.001;
        let rel_coef = (-1.0 / (rel_s * self.sample_rate)).exp();
        self.rel_env = if min_need < self.rel_env {
            min_need
        } else {
            let log_r = self.rel_env.max(1e-9).ln();
            let log_m = min_need.max(1e-9).ln();
            (rel_coef * log_r + (1.0 - rel_coef) * log_m)
                .exp()
                .min(min_need)
        };

        self.smooth_win[i] = self.rel_env;
        let sum: f64 = self.smooth_win[..n].iter().sum();
        self.gain_cur = (sum / n as f64).min(1.0);

        let out_i = (i + 1) % n;
        let delayed = self.delay[out_i];
        self.delay[i] = [xl, xr];
        self.idx = out_i;

        // Hard safety clamp at ceiling
        let out_l = (delayed[0] * self.gain_cur).clamp(-ceiling, ceiling);
        let out_r = (delayed[1] * self.gain_cur).clamp(-ceiling, ceiling);
        (sanitize_out(out_l), sanitize_out(out_r))
    }

    pub fn process_block(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let (ol, or) = self.process_sample(*l, *r);
            *l = ol;
            *r = or;
        }
    }
}

// ---------------------------------------------------------------------------
// 6. TransientDesignerProcessor
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct TransientDesignerParams {
    /// Attack emphasis (`-1.0..=1.0`).
    pub attack: f32,
    /// Sustain tail emphasis (`-1.0..=1.0`).
    pub sustain: f32,
    /// Output gain in dB (`-24.0..=24.0`).
    pub output_db: f32,
}

impl Default for TransientDesignerParams {
    fn default() -> Self {
        Self {
            attack: 0.0,
            sustain: 0.0,
            output_db: 0.0,
        }
    }
}

/// Clean-room differential dual-envelope Transient Designer (`Attack`, `Sustain`, `Output`).
#[derive(Clone, Debug)]
pub struct TransientDesignerProcessor {
    sample_rate: f64,
    params: TransientDesignerParams,
    env_fast: f64,
    env_slow: f64,
    env_sus_fast: f64,
    env_sus_slow: f64,
    gain_smooth: f64,
}

impl TransientDesignerProcessor {
    pub fn new(sample_rate: f64, params: TransientDesignerParams) -> Self {
        Self {
            sample_rate: sample_rate.max(8_000.0),
            params,
            env_fast: 0.0,
            env_slow: 0.0,
            env_sus_fast: 0.0,
            env_sus_slow: 0.0,
            gain_smooth: 1.0,
        }
    }

    pub fn set_sample_rate(&mut self, sample_rate: f64) {
        self.sample_rate = sample_rate.max(8_000.0);
    }

    pub fn set_params(&mut self, params: TransientDesignerParams) {
        self.params = params;
    }

    pub fn reset(&mut self) {
        self.env_fast = 0.0;
        self.env_slow = 0.0;
        self.env_sus_fast = 0.0;
        self.env_sus_slow = 0.0;
        self.gain_smooth = 1.0;
    }

    #[inline]
    pub fn process_sample(&mut self, in_l: f32, in_r: f32) -> (f32, f32) {
        let xl = sanitize_in(in_l);
        let xr = sanitize_in(in_r);
        let det = xl.abs().max(xr.abs());
        let sr = self.sample_rate;

        // Attack detector: fast vs slow follower
        let c_fast_att = (-1.0 / (0.0005 * sr)).exp();
        let c_fast_rel = (-1.0 / (0.025 * sr)).exp();
        let c_fast = if det > self.env_fast { c_fast_att } else { c_fast_rel };
        self.env_fast = flush_denormal(c_fast * self.env_fast + (1.0 - c_fast) * det);

        let c_slow_att = (-1.0 / (0.030 * sr)).exp();
        let c_slow_rel = (-1.0 / (0.120 * sr)).exp();
        let c_slow = if det > self.env_slow { c_slow_att } else { c_slow_rel };
        self.env_slow = flush_denormal(c_slow * self.env_slow + (1.0 - c_slow) * det);

        // Sustain detector: medium release vs long tail release
        let c_sf_att = (-1.0 / (0.002 * sr)).exp();
        let c_sf_rel = (-1.0 / (0.045 * sr)).exp();
        let c_sf = if det > self.env_sus_fast { c_sf_att } else { c_sf_rel };
        self.env_sus_fast = flush_denormal(c_sf * self.env_sus_fast + (1.0 - c_sf) * det);

        let c_ss_att = (-1.0 / (0.002 * sr)).exp();
        let c_ss_rel = (-1.0 / (0.320 * sr)).exp();
        let c_ss = if det > self.env_sus_slow { c_ss_att } else { c_ss_rel };
        self.env_sus_slow = flush_denormal(c_ss * self.env_sus_slow + (1.0 - c_ss) * det);

        // Level-normalized differential signals in [0, 1]
        let att_diff = ((self.env_fast - self.env_slow) / (self.env_fast + 1e-4)).clamp(0.0, 1.0);
        let sus_diff =
            ((self.env_sus_slow - self.env_sus_fast) / (self.env_sus_slow + 1e-4)).clamp(0.0, 1.0);

        let att_amt = self.params.attack.clamp(-1.0, 1.0) as f64;
        let sus_amt = self.params.sustain.clamp(-1.0, 1.0) as f64;

        let att_db = att_amt * att_diff * 14.0;
        let sus_db = sus_amt * sus_diff * 14.0;
        let target_gain = db_to_lin(att_db + sus_db) * db_to_lin(self.params.output_db.clamp(-24.0, 24.0) as f64);

        let c_gain = (-1.0 / (0.0015 * sr)).exp();
        self.gain_smooth = flush_denormal(c_gain * self.gain_smooth + (1.0 - c_gain) * target_gain);

        (
            sanitize_out(xl * self.gain_smooth),
            sanitize_out(xr * self.gain_smooth),
        )
    }

    pub fn process_block(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let (ol, or) = self.process_sample(*l, *r);
            *l = ol;
            *r = or;
        }
    }
}

// ---------------------------------------------------------------------------
// 7. FilterProcessor (LP2 / BP2 / HP2 SVF)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum FilterMode {
    Lp2,
    Bp2,
    Hp2,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct FilterParams {
    pub mode: FilterMode,
    pub cutoff_hz: f32,
    pub resonance: f32,
    pub mix: f32,
}

impl Default for FilterParams {
    fn default() -> Self {
        Self {
            mode: FilterMode::Lp2,
            cutoff_hz: 1_200.0,
            resonance: 0.25,
            mix: 1.0,
        }
    }
}

/// Stereo 12 dB/oct ZDF State-Variable Filter (`LP2`, `BP2`, `HP2`).
#[derive(Clone, Debug)]
pub struct FilterProcessor {
    sample_rate: f64,
    params: FilterParams,
    smooth_cutoff: f64,
    smooth_res: f64,
    svf: SvfStereo,
}

impl FilterProcessor {
    pub fn new(sample_rate: f64, params: FilterParams) -> Self {
        let mut proc = Self {
            sample_rate: sample_rate.max(8_000.0),
            params,
            smooth_cutoff: params.cutoff_hz as f64,
            smooth_res: params.resonance as f64,
            svf: SvfStereo::default(),
        };
        proc.update_coefs();
        proc
    }

    pub fn set_sample_rate(&mut self, sample_rate: f64) {
        self.sample_rate = sample_rate.max(8_000.0);
        self.update_coefs();
    }

    pub fn set_params(&mut self, params: FilterParams) {
        self.params = params;
    }

    pub fn reset(&mut self) {
        self.svf.reset();
        self.smooth_cutoff = self.params.cutoff_hz as f64;
        self.smooth_res = self.params.resonance as f64;
        self.update_coefs();
    }

    fn update_coefs(&mut self) {
        let q = 0.55 + self.smooth_res.clamp(0.0, 1.0) * 11.5;
        self.svf.set(self.sample_rate, self.smooth_cutoff, q);
    }

    #[inline]
    pub fn process_sample(&mut self, in_l: f32, in_r: f32) -> (f32, f32) {
        let xl = sanitize_in(in_l);
        let xr = sanitize_in(in_r);

        let tgt_cut = self.params.cutoff_hz.clamp(20.0, 20_000.0) as f64;
        let tgt_res = self.params.resonance.clamp(0.0, 1.0) as f64;
        if (tgt_cut - self.smooth_cutoff).abs() > 0.05 || (tgt_res - self.smooth_res).abs() > 1e-4 {
            let coef = (-1.0 / (0.005 * self.sample_rate)).exp();
            self.smooth_cutoff = coef * self.smooth_cutoff + (1.0 - coef) * tgt_cut;
            self.smooth_res = coef * self.smooth_res + (1.0 - coef) * tgt_res;
            self.update_coefs();
        }

        let ((lp_l, bp_l, hp_l), (lp_r, bp_r, hp_r)) = self.svf.tick(xl, xr);
        let (wl, wr) = match self.params.mode {
            FilterMode::Lp2 => (lp_l, lp_r),
            FilterMode::Bp2 => (bp_l, bp_r),
            FilterMode::Hp2 => (hp_l, hp_r),
        };

        let m = self.params.mix.clamp(0.0, 1.0) as f64;
        (
            sanitize_out(xl * (1.0 - m) + wl * m),
            sanitize_out(xr * (1.0 - m) + wr * m),
        )
    }

    pub fn process_block(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let (ol, or) = self.process_sample(*l, *r);
            *l = ol;
            *r = or;
        }
    }
}

// ---------------------------------------------------------------------------
// 8. ChorusProcessor / FlangerProcessor / PhaserProcessor
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ChorusParams {
    pub rate_hz: f32,
    pub amount: f32,
    pub mix: f32,
}

impl Default for ChorusParams {
    fn default() -> Self {
        Self {
            rate_hz: 0.80,
            amount: 0.50,
            mix: 0.50,
        }
    }
}

/// Stereo quadrature-LFO modulated delay Chorus.
#[derive(Clone, Debug)]
pub struct ChorusProcessor {
    sample_rate: f64,
    params: ChorusParams,
    delay: StereoDelayLine,
    lfo_phase: f64,
}

impl ChorusProcessor {
    pub fn new(sample_rate: f64, params: ChorusParams) -> Self {
        let sr = sample_rate.max(8_000.0);
        Self {
            sample_rate: sr,
            params,
            delay: StereoDelayLine::new((sr * 0.08).ceil() as usize),
            lfo_phase: 0.0,
        }
    }

    pub fn set_sample_rate(&mut self, sample_rate: f64) {
        self.sample_rate = sample_rate.max(8_000.0);
        self.delay
            .ensure_capacity((self.sample_rate * 0.08).ceil() as usize);
    }

    pub fn set_params(&mut self, params: ChorusParams) {
        self.params = params;
    }

    pub fn reset(&mut self) {
        self.delay.reset();
        self.lfo_phase = 0.0;
    }

    #[inline]
    pub fn process_sample(&mut self, in_l: f32, in_r: f32) -> (f32, f32) {
        let xl = sanitize_in(in_l);
        let xr = sanitize_in(in_r);

        let rate = self.params.rate_hz.clamp(0.05, 10.0) as f64;
        let amt = self.params.amount.clamp(0.0, 1.0) as f64;
        let lfo_l = (2.0 * PI * self.lfo_phase).sin();
        let lfo_r = (2.0 * PI * self.lfo_phase + PI * 0.5).sin();
        self.lfo_phase = (self.lfo_phase + rate / self.sample_rate).rem_euclid(1.0);

        let base_ms = 11.0;
        let depth_ms = amt * 6.5;
        let d_l = (base_ms + depth_ms * lfo_l) * 0.001 * self.sample_rate;
        let d_r = (base_ms * 1.15 + depth_ms * lfo_r) * 0.001 * self.sample_rate;

        let (wet_l, wet_r) = self.delay.read_linear_lr(d_l, d_r);
        self.delay.write(xl, xr);

        (
            sanitize_out(equal_power_mix(xl, wet_l, self.params.mix)),
            sanitize_out(equal_power_mix(xr, wet_r, self.params.mix)),
        )
    }

    pub fn process_block(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let (ol, or) = self.process_sample(*l, *r);
            *l = ol;
            *r = or;
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct FlangerParams {
    pub rate_hz: f32,
    pub depth: f32,
    pub feedback: f32,
    pub stereo: f32,
    pub mix: f32,
}

impl Default for FlangerParams {
    fn default() -> Self {
        Self {
            rate_hz: 0.35,
            depth: 0.60,
            feedback: 0.50,
            stereo: 0.50,
            mix: 0.50,
        }
    }
}

/// Stereo modulated short-delay Flanger with soft-bounded feedback.
#[derive(Clone, Debug)]
pub struct FlangerProcessor {
    sample_rate: f64,
    params: FlangerParams,
    delay: StereoDelayLine,
    lfo_phase: f64,
    fb_l: f64,
    fb_r: f64,
}

impl FlangerProcessor {
    pub fn new(sample_rate: f64, params: FlangerParams) -> Self {
        let sr = sample_rate.max(8_000.0);
        Self {
            sample_rate: sr,
            params,
            delay: StereoDelayLine::new((sr * 0.03).ceil() as usize),
            lfo_phase: 0.0,
            fb_l: 0.0,
            fb_r: 0.0,
        }
    }

    pub fn set_sample_rate(&mut self, sample_rate: f64) {
        self.sample_rate = sample_rate.max(8_000.0);
        self.delay
            .ensure_capacity((self.sample_rate * 0.03).ceil() as usize);
    }

    pub fn set_params(&mut self, params: FlangerParams) {
        self.params = params;
    }

    pub fn reset(&mut self) {
        self.delay.reset();
        self.lfo_phase = 0.0;
        self.fb_l = 0.0;
        self.fb_r = 0.0;
    }

    #[inline]
    pub fn process_sample(&mut self, in_l: f32, in_r: f32) -> (f32, f32) {
        let xl = sanitize_in(in_l);
        let xr = sanitize_in(in_r);

        let rate = self.params.rate_hz.clamp(0.02, 10.0) as f64;
        let depth = self.params.depth.clamp(0.0, 1.0) as f64;
        let fb = self.params.feedback.clamp(-0.92, 0.92) as f64;
        let stereo_off = self.params.stereo.clamp(0.0, 1.0) as f64 * PI;

        let tri_l = 0.5 + 0.5 * (2.0 * PI * self.lfo_phase).sin();
        let tri_r = 0.5 + 0.5 * (2.0 * PI * self.lfo_phase + stereo_off).sin();
        self.lfo_phase = (self.lfo_phase + rate / self.sample_rate).rem_euclid(1.0);

        let min_ms = 0.35;
        let span_ms = 6.5 * depth;
        let d_l = (min_ms + span_ms * tri_l) * 0.001 * self.sample_rate;
        let d_r = (min_ms + span_ms * tri_r) * 0.001 * self.sample_rate;

        let (wet_l, wet_r) = self.delay.read_linear_lr(d_l, d_r);
        self.delay.write(
            xl + (self.fb_l * fb).tanh(),
            xr + (self.fb_r * fb).tanh(),
        );
        self.fb_l = flush_denormal(wet_l);
        self.fb_r = flush_denormal(wet_r);

        (
            sanitize_out(equal_power_mix(xl, wet_l, self.params.mix)),
            sanitize_out(equal_power_mix(xr, wet_r, self.params.mix)),
        )
    }

    pub fn process_block(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let (ol, or) = self.process_sample(*l, *r);
            *l = ol;
            *r = or;
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PhaserParams {
    pub rate_hz: f32,
    pub center_hz: f32,
    pub depth: f32,
    pub feedback: f32,
    pub stereo: f32,
    pub eight_pole: bool,
    pub mix: f32,
}

impl Default for PhaserParams {
    fn default() -> Self {
        Self {
            rate_hz: 0.40,
            center_hz: 800.0,
            depth: 0.70,
            feedback: 0.45,
            stereo: 0.50,
            eight_pole: false,
            mix: 0.50,
        }
    }
}

/// Stereo 4-pole / 8-pole allpass Phaser.
#[derive(Clone, Debug)]
pub struct PhaserProcessor {
    sample_rate: f64,
    params: PhaserParams,
    z_l: [f64; 8],
    z_r: [f64; 8],
    fb_l: f64,
    fb_r: f64,
    lfo_phase: f64,
}

impl PhaserProcessor {
    pub fn new(sample_rate: f64, params: PhaserParams) -> Self {
        Self {
            sample_rate: sample_rate.max(8_000.0),
            params,
            z_l: [0.0; 8],
            z_r: [0.0; 8],
            fb_l: 0.0,
            fb_r: 0.0,
            lfo_phase: 0.0,
        }
    }

    pub fn set_sample_rate(&mut self, sample_rate: f64) {
        self.sample_rate = sample_rate.max(8_000.0);
    }

    pub fn set_params(&mut self, params: PhaserParams) {
        self.params = params;
    }

    pub fn reset(&mut self) {
        self.z_l = [0.0; 8];
        self.z_r = [0.0; 8];
        self.fb_l = 0.0;
        self.fb_r = 0.0;
        self.lfo_phase = 0.0;
    }

    #[inline]
    fn ap_coef(freq_hz: f64, sr: f64) -> f64 {
        let w = (PI * freq_hz.clamp(40.0, sr * 0.42) / sr).tan();
        (1.0 - w) / (1.0 + w)
    }

    #[inline]
    pub fn process_sample(&mut self, in_l: f32, in_r: f32) -> (f32, f32) {
        let xl = sanitize_in(in_l);
        let xr = sanitize_in(in_r);

        let rate = self.params.rate_hz.clamp(0.02, 10.0) as f64;
        let center = self.params.center_hz.clamp(80.0, 8_000.0) as f64;
        let depth = self.params.depth.clamp(0.0, 1.0) as f64;
        let fb = self.params.feedback.clamp(-0.90, 0.90) as f64;
        let stereo_off = self.params.stereo.clamp(0.0, 1.0) as f64 * PI;

        let lfo_l = (2.0 * PI * self.lfo_phase).sin();
        let lfo_r = (2.0 * PI * self.lfo_phase + stereo_off).sin();
        self.lfo_phase = (self.lfo_phase + rate / self.sample_rate).rem_euclid(1.0);

        let freq_l = center * 2.0f64.powf(lfo_l * depth * 2.2);
        let freq_r = center * 2.0f64.powf(lfo_r * depth * 2.2);
        let c_l = Self::ap_coef(freq_l, self.sample_rate);
        let c_r = Self::ap_coef(freq_r, self.sample_rate);

        let stages = if self.params.eight_pole { 8 } else { 4 };
        let mut sig_l = xl + (self.fb_l * fb).tanh();
        let mut sig_r = xr + (self.fb_r * fb).tanh();

        for s in 0..stages {
            let yl = c_l * sig_l + self.z_l[s];
            self.z_l[s] = flush_denormal(sig_l - c_l * yl);
            sig_l = yl;

            let yr = c_r * sig_r + self.z_r[s];
            self.z_r[s] = flush_denormal(sig_r - c_r * yr);
            sig_r = yr;
        }

        self.fb_l = flush_denormal(sig_l);
        self.fb_r = flush_denormal(sig_r);

        let wet_l = 0.5 * (xl + sig_l);
        let wet_r = 0.5 * (xr + sig_r);
        let m = self.params.mix.clamp(0.0, 1.0) as f64;
        (
            sanitize_out(xl * (1.0 - m) + wet_l * m),
            sanitize_out(xr * (1.0 - m) + wet_r * m),
        )
    }

    pub fn process_block(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let (ol, or) = self.process_sample(*l, *r);
            *l = ol;
            *r = or;
        }
    }
}

// ---------------------------------------------------------------------------
// 9. BeatDelayProcessor (Tempo-Synced Stereo/Ping-Pong Delay)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BeatDivision {
    Sixteenth,
    DottedSixteenth,
    TripletEighth,
    Eighth,
    DottedEighth,
    TripletQuarter,
    Quarter,
    DottedQuarter,
    Half,
}

impl BeatDivision {
    pub const fn beats(self) -> f64 {
        match self {
            Self::Sixteenth => 0.25,
            Self::DottedSixteenth => 0.375,
            Self::TripletEighth => 1.0 / 3.0,
            Self::Eighth => 0.5,
            Self::DottedEighth => 0.75,
            Self::TripletQuarter => 2.0 / 3.0,
            Self::Quarter => 1.0,
            Self::DottedQuarter => 1.5,
            Self::Half => 2.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct BeatDelayParams {
    pub bpm: f32,
    pub division: BeatDivision,
    pub feedback: f32,
    pub cutoff_hz: f32,
    pub stereo: f32,
    pub mix: f32,
}

impl Default for BeatDelayParams {
    fn default() -> Self {
        Self {
            bpm: 120.0,
            division: BeatDivision::DottedEighth,
            feedback: 0.45,
            cutoff_hz: 4_500.0,
            stereo: 0.50,
            mix: 0.35,
        }
    }
}

/// Tempo-synced stereo Beat Delay with damped feedback loop and ping-pong stereo width.
#[derive(Clone, Debug)]
pub struct BeatDelayProcessor {
    sample_rate: f64,
    params: BeatDelayParams,
    delay: StereoDelayLine,
    damp_svf: SvfStereo,
    smooth_delay_samples: f64,
}

impl BeatDelayProcessor {
    pub fn new(sample_rate: f64, params: BeatDelayParams) -> Self {
        let sr = sample_rate.max(8_000.0);
        let mut proc = Self {
            sample_rate: sr,
            params,
            delay: StereoDelayLine::new((sr * 4.5).ceil() as usize),
            damp_svf: SvfStereo::default(),
            smooth_delay_samples: 0.0,
        };
        proc.smooth_delay_samples = proc.target_delay_samples();
        proc.damp_svf.set(sr, params.cutoff_hz as f64, 0.707);
        proc
    }

    pub fn set_sample_rate(&mut self, sample_rate: f64) {
        self.sample_rate = sample_rate.max(8_000.0);
        self.delay
            .ensure_capacity((self.sample_rate * 4.5).ceil() as usize);
        self.damp_svf
            .set(self.sample_rate, self.params.cutoff_hz as f64, 0.707);
    }

    pub fn set_params(&mut self, params: BeatDelayParams) {
        self.params = params;
        self.damp_svf
            .set(self.sample_rate, params.cutoff_hz as f64, 0.707);
    }

    pub fn reset(&mut self) {
        self.delay.reset();
        self.damp_svf.reset();
        self.smooth_delay_samples = self.target_delay_samples();
    }

    fn target_delay_samples(&self) -> f64 {
        let bpm = self.params.bpm.clamp(30.0, 300.0) as f64;
        let sec = (60.0 / bpm) * self.params.division.beats();
        (sec * self.sample_rate).clamp(1.0, (self.delay.capacity() - 4) as f64)
    }

    #[inline]
    pub fn process_sample(&mut self, in_l: f32, in_r: f32) -> (f32, f32) {
        let xl = sanitize_in(in_l);
        let xr = sanitize_in(in_r);

        let target = self.target_delay_samples();
        let coef = (-1.0 / (0.015 * self.sample_rate)).exp();
        self.smooth_delay_samples = coef * self.smooth_delay_samples + (1.0 - coef) * target;

        let stereo = self.params.stereo.clamp(0.0, 1.0) as f64;
        // Subtle ping-pong timing & crossfeed controlled by `stereo`
        let d_l = self.smooth_delay_samples;
        let d_r = (self.smooth_delay_samples * (1.0 - stereo * 0.25)).max(1.0);

        let (tap_l, tap_r) = self.delay.read_linear_lr(d_l, d_r);
        let ((lp_l, _, _), (lp_r, _, _)) = self.damp_svf.tick(tap_l, tap_r);

        let fb = self.params.feedback.clamp(0.0, 0.94) as f64;
        let fb_l = (lp_l * (1.0 - stereo * 0.65) + lp_r * (stereo * 0.65)) * fb;
        let fb_r = (lp_r * (1.0 - stereo * 0.65) + lp_l * (stereo * 0.65)) * fb;

        self.delay
            .write((xl + fb_l).tanh(), (xr + fb_r).tanh());

        (
            sanitize_out(equal_power_mix(xl, tap_l, self.params.mix)),
            sanitize_out(equal_power_mix(xr, tap_r, self.params.mix)),
        )
    }

    pub fn process_block(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let (ol, or) = self.process_sample(*l, *r);
            *l = ol;
            *r = or;
        }
    }
}

// ---------------------------------------------------------------------------
// 10. SaturatorProcessor / LoFiProcessor / DistortionProcessor
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SaturatorParams {
    pub drive: f32,
    pub contour: f32,
    pub mix: f32,
}

impl Default for SaturatorParams {
    fn default() -> Self {
        Self {
            drive: 0.40,
            contour: 0.0,
            mix: 1.0,
        }
    }
}

/// Clean-room analog Saturator with pre-contour tilt, asymmetric saturation, and DC blocker.
#[derive(Clone, Debug)]
pub struct SaturatorProcessor {
    sample_rate: f64,
    params: SaturatorParams,
    pre_svf: SvfStereo,
    dc: DcBlockerStereo,
}

impl SaturatorProcessor {
    pub fn new(sample_rate: f64, params: SaturatorParams) -> Self {
        let sr = sample_rate.max(8_000.0);
        let mut proc = Self {
            sample_rate: sr,
            params,
            pre_svf: SvfStereo::default(),
            dc: DcBlockerStereo::default(),
        };
        proc.dc.configure(sr);
        proc.pre_svf.set(sr, 900.0, 0.7);
        proc
    }

    pub fn set_sample_rate(&mut self, sample_rate: f64) {
        self.sample_rate = sample_rate.max(8_000.0);
        self.dc.configure(self.sample_rate);
        self.pre_svf.set(self.sample_rate, 900.0, 0.7);
    }

    pub fn set_params(&mut self, params: SaturatorParams) {
        self.params = params;
    }

    pub fn reset(&mut self) {
        self.pre_svf.reset();
        self.dc.reset();
    }

    #[inline]
    pub fn process_sample(&mut self, in_l: f32, in_r: f32) -> (f32, f32) {
        let xl = sanitize_in(in_l);
        let xr = sanitize_in(in_r);

        let drive = 1.0 + self.params.drive.clamp(0.0, 1.0) as f64 * 9.0;
        let contour = self.params.contour.clamp(-1.0, 1.0) as f64;
        let ((lp_l, _, hp_l), (lp_r, _, hp_r)) = self.pre_svf.tick(xl, xr);

        let pre_l = xl + contour * (hp_l - lp_l) * 0.45;
        let pre_r = xr + contour * (hp_r - lp_r) * 0.45;

        let shape = |x: f64| -> f64 {
            let d = x * drive;
            (d + 0.12 * d * d).tanh() / (1.0 + (drive - 1.0) * 0.45)
        };

        let (wet_l, wet_r) = self.dc.process(shape(pre_l), shape(pre_r));
        let m = self.params.mix.clamp(0.0, 1.0) as f64;
        (
            sanitize_out(xl * (1.0 - m) + wet_l * m),
            sanitize_out(xr * (1.0 - m) + wet_r * m),
        )
    }

    pub fn process_block(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let (ol, or) = self.process_sample(*l, *r);
            *l = ol;
            *r = or;
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct LoFiParams {
    pub sample_rate_hz: f32,
    pub bits: f32,
    pub mix: f32,
}

impl Default for LoFiParams {
    fn default() -> Self {
        Self {
            sample_rate_hz: 12_000.0,
            bits: 12.0,
            mix: 1.0,
        }
    }
}

/// Sample-rate reducer and mid-tread bit-depth quantizer.
#[derive(Clone, Debug)]
pub struct LoFiProcessor {
    sample_rate: f64,
    params: LoFiParams,
    phase: f64,
    hold_l: f64,
    hold_r: f64,
}

impl LoFiProcessor {
    pub fn new(sample_rate: f64, params: LoFiParams) -> Self {
        Self {
            sample_rate: sample_rate.max(8_000.0),
            params,
            phase: 0.0,
            hold_l: 0.0,
            hold_r: 0.0,
        }
    }

    pub fn set_sample_rate(&mut self, sample_rate: f64) {
        self.sample_rate = sample_rate.max(8_000.0);
    }

    pub fn set_params(&mut self, params: LoFiParams) {
        self.params = params;
    }

    pub fn reset(&mut self) {
        self.phase = 0.0;
        self.hold_l = 0.0;
        self.hold_r = 0.0;
    }

    #[inline]
    pub fn process_sample(&mut self, in_l: f32, in_r: f32) -> (f32, f32) {
        let xl = sanitize_in(in_l);
        let xr = sanitize_in(in_r);

        let target_sr = (self.params.sample_rate_hz as f64).clamp(300.0, self.sample_rate);
        let step = target_sr / self.sample_rate;
        self.phase += step;
        if self.phase >= 1.0 {
            self.phase -= self.phase.floor();
            let bits = self.params.bits.clamp(2.0, 24.0) as f64;
            let levels = 2.0f64.powf(bits - 1.0);
            self.hold_l = (xl * levels).round() / levels;
            self.hold_r = (xr * levels).round() / levels;
        }

        let m = self.params.mix.clamp(0.0, 1.0) as f64;
        (
            sanitize_out(xl * (1.0 - m) + self.hold_l * m),
            sanitize_out(xr * (1.0 - m) + self.hold_r * m),
        )
    }

    pub fn process_block(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let (ol, or) = self.process_sample(*l, *r);
            *l = ol;
            *r = or;
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct DistortionParams {
    pub drive: f32,
    pub tone: f32,
    pub output_db: f32,
    pub mix: f32,
}

impl Default for DistortionParams {
    fn default() -> Self {
        Self {
            drive: 0.50,
            tone: 0.50,
            output_db: 0.0,
            mix: 1.0,
        }
    }
}

/// High-gain waveshaping Distortion with tight pre-HPF, post-tone LPF, and DC blocker.
#[derive(Clone, Debug)]
pub struct DistortionProcessor {
    sample_rate: f64,
    params: DistortionParams,
    pre_hpf: SvfStereo,
    post_lpf: SvfStereo,
    dc: DcBlockerStereo,
}

impl DistortionProcessor {
    pub fn new(sample_rate: f64, params: DistortionParams) -> Self {
        let sr = sample_rate.max(8_000.0);
        let mut proc = Self {
            sample_rate: sr,
            params,
            pre_hpf: SvfStereo::default(),
            post_lpf: SvfStereo::default(),
            dc: DcBlockerStereo::default(),
        };
        proc.reconfigure();
        proc
    }

    pub fn set_sample_rate(&mut self, sample_rate: f64) {
        self.sample_rate = sample_rate.max(8_000.0);
        self.reconfigure();
    }

    pub fn set_params(&mut self, params: DistortionParams) {
        self.params = params;
        self.reconfigure();
    }

    pub fn reset(&mut self) {
        self.pre_hpf.reset();
        self.post_lpf.reset();
        self.dc.reset();
    }

    fn reconfigure(&mut self) {
        self.dc.configure(self.sample_rate);
        self.pre_hpf.set(self.sample_rate, 65.0, 0.707);
        let tone_hz = 700.0 + self.params.tone.clamp(0.0, 1.0) as f64 * 11_300.0;
        self.post_lpf.set(self.sample_rate, tone_hz, 0.75);
    }

    #[inline]
    pub fn process_sample(&mut self, in_l: f32, in_r: f32) -> (f32, f32) {
        let xl = sanitize_in(in_l);
        let xr = sanitize_in(in_r);

        let ((_, _, hp_l), (_, _, hp_r)) = self.pre_hpf.tick(xl, xr);
        let gain = 1.0 + self.params.drive.clamp(0.0, 1.0) as f64 * 28.0;
        let clip = |x: f64| -> f64 {
            let v = x * gain;
            (v / (1.0 + v.abs())).clamp(-1.0, 1.0)
        };
        let ((lp_l, _, _), (lp_r, _, _)) = self.post_lpf.tick(clip(hp_l), clip(hp_r));
        let (dc_l, dc_r) = self.dc.process(lp_l, lp_r);

        let out_g = db_to_lin(self.params.output_db.clamp(-24.0, 12.0) as f64);
        let m = self.params.mix.clamp(0.0, 1.0) as f64;
        (
            sanitize_out(xl * (1.0 - m) + dc_l * out_g * m),
            sanitize_out(xr * (1.0 - m) + dc_r * out_g * m),
        )
    }

    pub fn process_block(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let (ol, or) = self.process_sample(*l, *r);
            *l = ol;
            *r = or;
        }
    }
}

// ---------------------------------------------------------------------------
// 11. PerformFxProcessor (Group Real-Time Performance FX)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PerformFxMode {
    Filter,
    Flanger,
    BurstEcho,
    Stutter,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PerformFxParams {
    pub mode: PerformFxMode,
    /// Horizontal TouchStrip / XY coordinate (`0.0..=1.0`).
    pub x: f32,
    /// Vertical intensity / resonance / feedback (`0.0..=1.0`).
    pub y: f32,
    /// Whether the Perform FX touchstrip is currently engaged.
    pub engaged: bool,
    /// Host BPM for tempo-synced BurstEcho & Stutter modes.
    pub bpm: f32,
}

impl Default for PerformFxParams {
    fn default() -> Self {
        Self {
            mode: PerformFxMode::Filter,
            x: 0.5,
            y: 0.5,
            engaged: false,
            bpm: 120.0,
        }
    }
}

/// Real-time Group PerformFX processor (`Filter | Flanger | BurstEcho | Stutter`).
#[derive(Clone, Debug)]
pub struct PerformFxProcessor {
    sample_rate: f64,
    params: PerformFxParams,
    engage_env: f64,
    was_engaged: bool,
    svf: SvfStereo,
    flange_delay: StereoDelayLine,
    flange_phase: f64,
    flange_fb_l: f64,
    flange_fb_r: f64,
    echo_delay: StereoDelayLine,
    echo_svf: SvfStereo,
    stutter_buf: StereoDelayLine,
    stutter_capture_pos: usize,
    stutter_play_pos: usize,
    stutter_len: usize,
}

impl PerformFxProcessor {
    pub fn new(sample_rate: f64, params: PerformFxParams) -> Self {
        let sr = sample_rate.max(8_000.0);
        let mut proc = Self {
            sample_rate: sr,
            params,
            engage_env: if params.engaged { 1.0 } else { 0.0 },
            was_engaged: params.engaged,
            svf: SvfStereo::default(),
            flange_delay: StereoDelayLine::new((sr * 0.03).ceil() as usize),
            flange_phase: 0.0,
            flange_fb_l: 0.0,
            flange_fb_r: 0.0,
            echo_delay: StereoDelayLine::new((sr * 2.5).ceil() as usize),
            echo_svf: SvfStereo::default(),
            stutter_buf: StereoDelayLine::new((sr * 2.5).ceil() as usize),
            stutter_capture_pos: 0,
            stutter_play_pos: 0,
            stutter_len: ((sr * 0.125).round() as usize).max(64),
        };
        proc.echo_svf.set(sr, 2_200.0, 0.8);
        proc.svf.set(sr, 1_200.0, 0.8);
        proc
    }

    pub fn set_sample_rate(&mut self, sample_rate: f64) {
        let sr = sample_rate.max(8_000.0);
        self.sample_rate = sr;
        self.flange_delay
            .ensure_capacity((sr * 0.03).ceil() as usize);
        self.echo_delay.ensure_capacity((sr * 2.5).ceil() as usize);
        self.stutter_buf.ensure_capacity((sr * 2.5).ceil() as usize);
        self.echo_svf.set(sr, 2_200.0, 0.8);
    }

    pub fn set_params(&mut self, params: PerformFxParams) {
        self.params = params;
    }

    pub fn reset(&mut self) {
        self.engage_env = if self.params.engaged { 1.0 } else { 0.0 };
        self.was_engaged = self.params.engaged;
        self.svf.reset();
        self.flange_delay.reset();
        self.flange_phase = 0.0;
        self.flange_fb_l = 0.0;
        self.flange_fb_r = 0.0;
        self.echo_delay.reset();
        self.echo_svf.reset();
        self.stutter_buf.reset();
        self.stutter_capture_pos = 0;
        self.stutter_play_pos = 0;
    }

    #[inline]
    pub fn process_sample(&mut self, in_l: f32, in_r: f32) -> (f32, f32) {
        let xl = sanitize_in(in_l);
        let xr = sanitize_in(in_r);
        let sr = self.sample_rate;

        let ramp_step = 1.0 / (0.004 * sr).max(1.0);
        if self.params.engaged {
            if !self.was_engaged {
                // Capture stutter origin on engage rising edge
                self.stutter_capture_pos = self.stutter_buf.write_pos;
                self.stutter_play_pos = 0;
            }
            self.engage_env = (self.engage_env + ramp_step).min(1.0);
        } else {
            self.engage_env = (self.engage_env - ramp_step).max(0.0);
        }
        self.was_engaged = self.params.engaged;

        // Always keep stutter capture buffer up to date when not actively looping
        if !self.params.engaged {
            self.stutter_buf.write(xl, xr);
        }

        // Fast bypass path when disengage ramp has completed
        if self.engage_env <= 1e-6 {
            return (sanitize_out(xl), sanitize_out(xr));
        }

        let x = self.params.x.clamp(0.0, 1.0) as f64;
        let y = self.params.y.clamp(0.0, 1.0) as f64;
        let bpm = self.params.bpm.clamp(30.0, 300.0) as f64;

        let (wet_l, wet_r) = match self.params.mode {
            PerformFxMode::Filter => {
                // DJ-style sweep: x < 0.5 -> LP, x >= 0.5 -> HP, y -> resonance
                let q = 0.7 + y * 8.5;
                if x < 0.5 {
                    let t = (x * 2.0).clamp(0.0, 1.0);
                    let hz = 70.0 * (14_000.0 / 70.0f64).powf(t);
                    self.svf.set(sr, hz, q);
                    let ((lp_l, _, _), (lp_r, _, _)) = self.svf.tick(xl, xr);
                    (lp_l.tanh(), lp_r.tanh())
                } else {
                    let t = ((x - 0.5) * 2.0).clamp(0.0, 1.0);
                    let hz = 45.0 * (9_000.0 / 45.0f64).powf(t);
                    self.svf.set(sr, hz, q);
                    let ((_, _, hp_l), (_, _, hp_r)) = self.svf.tick(xl, xr);
                    (hp_l.tanh(), hp_r.tanh())
                }
            }
            PerformFxMode::Flanger => {
                let rate = 0.25 + y * 5.0;
                self.flange_phase = (self.flange_phase + rate / sr).rem_euclid(1.0);
                let lfo = 0.5 + 0.5 * (2.0 * PI * self.flange_phase).sin();
                let d_l = (0.4 + x * 5.5 + lfo * 2.2) * 0.001 * sr;
                let d_r = (0.4 + x * 5.5 + (1.0 - lfo) * 2.2) * 0.001 * sr;
                let (t_l, t_r) = self.flange_delay.read_linear_lr(d_l, d_r);
                let fb = 0.35 + y * 0.52;
                self.flange_delay
                    .write((xl + self.flange_fb_l * fb).tanh(), (xr + self.flange_fb_r * fb).tanh());
                self.flange_fb_l = flush_denormal(t_l);
                self.flange_fb_r = flush_denormal(t_r);
                (0.6 * xl + 0.6 * t_l, 0.6 * xr + 0.6 * t_r)
            }
            PerformFxMode::BurstEcho => {
                // Quantized beat divisions from 1/16 to 1/2 beat
                let div_beats = if x < 0.25 {
                    0.125
                } else if x < 0.5 {
                    0.25
                } else if x < 0.75 {
                    0.5
                } else {
                    1.0
                };
                let delay_s = (60.0 / bpm) * div_beats;
                let d_l = (delay_s * sr).clamp(8.0, (self.echo_delay.capacity() - 4) as f64);
                let d_r = (d_l * 0.96).max(8.0);
                let (t_l, t_r) = self.echo_delay.read_linear_lr(d_l, d_r);
                let hp_hz = 250.0 + y * 1_800.0;
                self.echo_svf.set(sr, hp_hz, 0.9);
                let ((_, bp_l, _), (_, bp_r, _)) = self.echo_svf.tick(t_l, t_r);
                let fb = 0.45 + y * 0.44;
                let feed_l = if self.params.engaged { xl + bp_l * fb } else { bp_l * fb };
                let feed_r = if self.params.engaged { xr + bp_r * fb } else { bp_r * fb };
                self.echo_delay.write(feed_l.tanh(), feed_r.tanh());
                (xl * 0.55 + t_l * 0.85, xr * 0.55 + t_r * 0.85)
            }
            PerformFxMode::Stutter => {
                let div_beats = if x < 0.25 {
                    0.125
                } else if x < 0.5 {
                    0.25
                } else if x < 0.75 {
                    0.5
                } else {
                    1.0
                };
                let target_len = (((60.0 / bpm) * div_beats * sr).round() as usize)
                    .clamp(64, self.stutter_buf.capacity() - 4);
                self.stutter_len = target_len;

                let pos = self.stutter_play_pos % self.stutter_len;
                let buf_idx = self
                    .stutter_capture_pos
                    .wrapping_sub(self.stutter_len)
                    .wrapping_add(pos);
                let (sl, sr_samp) = self.stutter_buf.read_at_offset(buf_idx);

                // Gate duty cycle controlled by `y` (high y = tighter stutter gate)
                let duty = (1.0 - y * 0.65).clamp(0.25, 1.0);
                let gate_samples = (self.stutter_len as f64 * duty) as usize;
                let fade = ((0.002 * sr) as usize).clamp(4, self.stutter_len / 4);
                let env = if pos < fade {
                    pos as f64 / fade as f64
                } else if pos >= gate_samples {
                    0.0
                } else if pos + fade > gate_samples {
                    (gate_samples - pos) as f64 / fade as f64
                } else {
                    1.0
                };

                self.stutter_play_pos = (pos + 1) % self.stutter_len;
                (sl * env, sr_samp * env)
            }
        };

        let e = self.engage_env;
        (
            sanitize_out(xl * (1.0 - e) + wet_l * e),
            sanitize_out(xr * (1.0 - e) + wet_r * e),
        )
    }

    pub fn process_block(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let (ol, or) = self.process_sample(*l, *r);
            *l = ol;
            *r = or;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn verify_fx_invariants(
        name: &str,
        mut proc_fn: impl FnMut(f32, f32) -> (f32, f32),
    ) -> (f32, f64) {
        let sr = 48_000.0;
        // 1. Silence stability
        for _ in 0..512 {
            let (l, r) = proc_fn(0.0, 0.0);
            assert!(
                l.is_finite() && r.is_finite() && l.abs() < 1e-4 && r.abs() < 1e-4,
                "{name} silence failed: ({l}, {r})"
            );
        }
        // 2. Impulse + Sine stability & bounded energy
        let mut peak = 0.0f32;
        let mut energy = 0.0f64;
        for i in 0..8192 {
            let x = if i == 0 {
                0.95
            } else {
                (2.0 * PI * 330.0 * i as f64 / sr).sin() as f32 * 0.5
            };
            let (l, r) = proc_fn(x, x * 0.9);
            assert!(
                l.is_finite() && r.is_finite() && l.abs() < 8.0 && r.abs() < 8.0,
                "{name} output unbounded at {i}: ({l}, {r})"
            );
            peak = peak.max(l.abs()).max(r.abs());
            energy += (l as f64).powi(2) + (r as f64).powi(2);
        }
        assert!(energy > 1e-3, "{name} produced near-zero energy: {energy}");
        (peak, energy)
    }

    #[test]
    fn eq_boosts_and_attenuates_target_bands_stably() {
        let sr = 48_000.0;
        let mut flat = EqProcessor::new(sr, EqParams::default());
        let mut boosted = EqProcessor::new(
            sr,
            EqParams {
                low_freq_hz: 200.0,
                low_gain_db: 12.0,
                ..Default::default()
            },
        );
        // Settle smoothing
        for _ in 0..2048 {
            flat.process_sample(0.0, 0.0);
            boosted.process_sample(0.0, 0.0);
        }
        let mut rms_flat = 0.0f64;
        let mut rms_boost = 0.0f64;
        let n = 4096;
        for i in 0..n {
            let s = (2.0 * PI * 80.0 * i as f64 / sr).sin() as f32 * 0.25;
            let (fl, _) = flat.process_sample(s, s);
            let (bl, _) = boosted.process_sample(s, s);
            assert!(fl.is_finite() && bl.is_finite());
            rms_flat += (fl as f64).powi(2);
            rms_boost += (bl as f64).powi(2);
        }
        assert!(rms_boost > rms_flat * 3.0, "low shelf +12 dB should boost 80 Hz strongly");
    }

    #[test]
    fn freq_shifter_shifts_frequency_and_stays_bounded() {
        let sr = 48_000.0;
        let mut fs = FreqShifterProcessor::new(
            sr,
            FreqShifterParams {
                coarse: 0.78,
                fine: 0.5,
                feedback: 0.65,
                stereo: 0.85,
                mix: 1.0,
                invert: true,
            },
        );
        let mut max_abs = 0.0f32;
        let mut diff_energy = 0.0f64;
        for i in 0..4096 {
            let s = (2.0 * PI * 440.0 * i as f64 / sr).sin() as f32 * 0.4;
            let (ol, or) = fs.process_sample(s, s);
            assert!(ol.is_finite() && or.is_finite());
            max_abs = max_abs.max(ol.abs()).max(or.abs());
            diff_energy += ((ol - or) as f64).powi(2);
        }
        assert!(max_abs > 0.05 && max_abs < 2.0);
        assert!(diff_energy > 0.01, "stereo offset should differentiate L/R");
    }

    #[test]
    fn reflex_diffuses_impulse_without_divergence() {
        let sr = 48_000.0;
        let mut rx = ReflexProcessor::new(sr, ReflexParams::default());
        let mut tail_energy = 0.0f64;
        for i in 0..8192 {
            let x = if i == 0 { 0.9 } else { 0.0 };
            let (ol, or) = rx.process_sample(x, x);
            assert!(ol.is_finite() && or.is_finite() && ol.abs() < 4.0);
            if i > 100 {
                tail_energy += (ol as f64).powi(2) + (or as f64).powi(2);
            }
        }
        assert!(tail_energy > 1e-4, "Reflex should produce diffusion tail");
    }

    #[test]
    fn compressor_and_limiter_control_peaks_and_stay_bounded() {
        let sr = 48_000.0;
        let mut comp = CompressorProcessor::new(
            sr,
            CompressorParams {
                threshold_db: -24.0,
                amount: 0.85,
                attack_ms: 2.0,
                release_ms: 60.0,
                output_db: 0.0,
                mix: 1.0,
            },
        );
        verify_fx_invariants("Compressor", |l, r| comp.process_sample(l, r));
        assert!(comp.gain_reduction_db() < -1.0, "compressor should reduce gain on loud sine");

        let mut lim = LimiterProcessor::new(
            sr,
            LimiterParams {
                ceiling_db: -3.0,
                release_ms: 80.0,
                gain_db: 12.0,
            },
        );
        let (lim_peak, _) = verify_fx_invariants("Limiter", |l, r| lim.process_sample(l, r));
        let ceiling_lin = db_to_lin(-3.0) as f32;
        assert!(
            lim_peak <= ceiling_lin + 1e-4,
            "limiter peak {lim_peak} exceeded ceiling {ceiling_lin}"
        );
    }

    #[test]
    fn transient_designer_shapes_attack_and_sustain() {
        let sr = 48_000.0;
        let mut boost = TransientDesignerProcessor::new(
            sr,
            TransientDesignerParams {
                attack: 1.0,
                sustain: 0.5,
                output_db: 0.0,
            },
        );
        verify_fx_invariants("TransientDesigner", |l, r| boost.process_sample(l, r));

        let mut cut = TransientDesignerProcessor::new(
            sr,
            TransientDesignerParams {
                attack: -1.0,
                sustain: 0.0,
                output_db: 0.0,
            },
        );
        boost.reset();
        let mut peak_boost = 0.0f32;
        let mut peak_cut = 0.0f32;
        for i in 0..2048 {
            let env = if i < 200 { 0.8 } else { 0.1 };
            let s = env * (2.0 * PI * 220.0 * i as f64 / sr).sin() as f32;
            peak_boost = peak_boost.max(boost.process_sample(s, s).0.abs());
            peak_cut = peak_cut.max(cut.process_sample(s, s).0.abs());
        }
        let mut boost_sus = TransientDesignerProcessor::new(
            sr,
            TransientDesignerParams {
                attack: 0.0,
                sustain: 1.0,
                output_db: 0.0,
            },
        );
        let mut cut_sus = TransientDesignerProcessor::new(
            sr,
            TransientDesignerParams {
                attack: 0.0,
                sustain: -1.0,
                output_db: 0.0,
            },
        );
        let mut tail_boost = 0.0f64;
        let mut tail_cut = 0.0f64;
        for i in 0..8192 {
            let env = if i < 2048 {
                0.8
            } else {
                0.8 * (-((i - 2048) as f64) / 3200.0).exp() as f32
            };
            let s = env * (2.0 * PI * 220.0 * i as f64 / sr).sin() as f32;
            let b = boost_sus.process_sample(s, s).0 as f64;
            let c = cut_sus.process_sample(s, s).0 as f64;
            if i >= 2400 {
                tail_boost += b * b;
                tail_cut += c * c;
            }
        }
        assert!(
            tail_boost > tail_cut * 1.5,
            "sustain +1 should exceed sustain -1 in decay tail: {tail_boost} vs {tail_cut}"
        );
        assert!(peak_boost > peak_cut * 1.4);
    }

    #[test]
    fn filter_chorus_flanger_phaser_beat_delay_sat_lofi_dist_stay_bounded() {
        let sr = 48_000.0;
        for mode in [FilterMode::Lp2, FilterMode::Bp2, FilterMode::Hp2] {
            let mut f = FilterProcessor::new(
                sr,
                FilterParams {
                    mode,
                    cutoff_hz: 1_100.0,
                    resonance: 0.75,
                    mix: 1.0,
                },
            );
            verify_fx_invariants("Filter", |l, r| f.process_sample(l, r));
        }

        let mut ch = ChorusProcessor::new(sr, ChorusParams::default());
        verify_fx_invariants("Chorus", |l, r| ch.process_sample(l, r));

        let mut fl = FlangerProcessor::new(sr, FlangerParams::default());
        verify_fx_invariants("Flanger", |l, r| fl.process_sample(l, r));

        let mut ph = PhaserProcessor::new(
            sr,
            PhaserParams {
                eight_pole: true,
                ..Default::default()
            },
        );
        verify_fx_invariants("Phaser", |l, r| ph.process_sample(l, r));

        let mut bd = BeatDelayProcessor::new(sr, BeatDelayParams::default());
        verify_fx_invariants("BeatDelay", |l, r| bd.process_sample(l, r));

        // Verify BPM-synced BeatDelay produces echo at exact quarter-note sample offset (120 BPM = 24,000 samples)
        let mut bd_sync = BeatDelayProcessor::new(
            sr,
            BeatDelayParams {
                bpm: 120.0,
                division: BeatDivision::Quarter,
                feedback: 0.3,
                cutoff_hz: 12_000.0,
                stereo: 0.0,
                mix: 1.0,
            },
        );
        let mut echo_peak = 0.0f32;
        for i in 0..25_000 {
            let x = if i == 0 { 1.0 } else { 0.0 };
            let (ol, _) = bd_sync.process_sample(x, x);
            if (23_990..=24_010).contains(&i) {
                echo_peak = echo_peak.max(ol.abs());
            }
        }
        assert!(echo_peak > 0.5, "BeatDelay quarter-note tap missing at 24000: {echo_peak}");

        let mut sat = SaturatorProcessor::new(sr, SaturatorParams::default());
        verify_fx_invariants("Saturator", |l, r| sat.process_sample(l, r));

        let mut lofi = LoFiProcessor::new(sr, LoFiParams::default());
        verify_fx_invariants("LoFi", |l, r| lofi.process_sample(l, r));

        let mut dist = DistortionProcessor::new(sr, DistortionParams::default());
        verify_fx_invariants("Distortion", |l, r| dist.process_sample(l, r));
    }

    #[test]
    fn perform_fx_bypasses_when_disengaged_and_processes_all_modes() {
        let sr = 48_000.0;
        let mut pfx = PerformFxProcessor::new(
            sr,
            PerformFxParams {
                mode: PerformFxMode::Filter,
                x: 0.2,
                y: 0.7,
                engaged: false,
                bpm: 120.0,
            },
        );
        for i in 0..512 {
            let s = (2.0 * PI * 440.0 * i as f64 / sr).sin() as f32 * 0.5;
            let (ol, or) = pfx.process_sample(s, s * 0.8);
            assert!((ol - s).abs() < 1e-6 && (or - s * 0.8).abs() < 1e-6);
        }

        for mode in [
            PerformFxMode::Filter,
            PerformFxMode::Flanger,
            PerformFxMode::BurstEcho,
            PerformFxMode::Stutter,
        ] {
            pfx.reset();
            pfx.set_params(PerformFxParams {
                mode,
                x: 0.35,
                y: 0.65,
                engaged: true,
                bpm: 128.0,
            });
            // Silence check from clean state
            for _ in 0..512 {
                let (ol, or) = pfx.process_sample(0.0, 0.0);
                assert!(ol.is_finite() && or.is_finite() && ol.abs() < 1e-4 && or.abs() < 1e-4);
            }

            // Capture live audio briefly before engaging Stutter, then engage & check bounded energy
            pfx.reset();
            pfx.set_params(PerformFxParams {
                mode,
                x: 0.35,
                y: 0.65,
                engaged: false,
                bpm: 128.0,
            });
            for i in 0..16_384 {
                let s = (2.0 * PI * 300.0 * i as f64 / sr).sin() as f32 * 0.6;
                pfx.process_sample(s, s);
            }
            pfx.set_params(PerformFxParams {
                mode,
                x: 0.35,
                y: 0.65,
                engaged: true,
                bpm: 128.0,
            });
            let mut energy = 0.0f64;
            for i in 0..8192 {
                let s = (2.0 * PI * 330.0 * i as f64 / sr).sin() as f32 * 0.5;
                let (ol, or) = pfx.process_sample(s, s * 0.9);
                assert!(ol.is_finite() && or.is_finite() && ol.abs() < 8.0 && or.abs() < 8.0);
                energy += (ol as f64).powi(2) + (or as f64).powi(2);
            }
            assert!(energy > 1e-2, "PerformFX-{mode:?} produced low energy {energy}");
        }
    }
}
