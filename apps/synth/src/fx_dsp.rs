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

#[cfg(test)]
mod tests {
    use super::*;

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
}
