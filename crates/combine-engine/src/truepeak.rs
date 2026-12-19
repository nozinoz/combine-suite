//! HV-105: true-peak detection for the limiters (ITU-R BS.1770 style).
//!
//! The samples of a signal can all lie under the ceiling while the waveform between them goes
//! over it (a converter's reconstruction filter draws that waveform). The detector oversamples
//! 4x with a 12-tap windowed-sinc interpolator per phase (48 taps in all, as BS.1770 Annex 2
//! uses) and reports the highest of the sample and the three points between samples.
//!
//! No allocation and no look-ahead of its own: the interpolated points between two samples are
//! known when the sixth sample after them has come, so they are reported that many samples late
//! (`DELAY`). The limiters' look-ahead (30 to 64 samples) absorbs those few samples; the sample
//! peak itself is never delayed. Gain reduction comes only where the true peak is over the
//! ceiling, so a signal whose true peak is under it passes untouched.

/// Taps per phase.
const TAPS: usize = 12;
/// Interpolated points per sample interval, besides the sample itself.
const PHASES: usize = 3;
/// Samples by which an in-between point is reported late: the look-ahead the detector takes
/// from the limiter.
pub const DELAY: usize = 6;

pub struct TruePeak {
    /// Interpolator, phase 1 to 3: the weights of x[n-11 .. n] for the point at n-6 + p/4.
    h: [[f32; TAPS]; PHASES],
    /// The last 12 samples of each channel, newest last.
    hist: [[f32; TAPS]; 2],
}

impl Default for TruePeak {
    fn default() -> Self {
        let mut h = [[0.0f32; TAPS]; PHASES];
        for p in 1..=PHASES {
            let mut sum = 0.0f64;
            let mut w = [0.0f64; TAPS];
            for (j, wj) in w.iter_mut().enumerate() {
                // distance of tap j from the point, in samples
                let d = j as f64 - 5.0 - p as f64 / 4.0;
                let pi_d = std::f64::consts::PI * d;
                let sinc = if d == 0.0 { 1.0 } else { pi_d.sin() / pi_d };
                // Blackman window over |d| < 6
                let a = std::f64::consts::PI * d / 6.0;
                let win = 0.42 + 0.5 * a.cos() + 0.08 * (2.0 * a).cos();
                *wj = sinc * win;
                sum += *wj;
            }
            for j in 0..TAPS {
                h[p - 1][j] = (w[j] / sum) as f32; // unity gain at DC
            }
        }
        TruePeak { h, hist: [[0.0; TAPS]; 2] }
    }
}

impl TruePeak {
    /// One stereo sample in; the true peak (linear, over both channels) out: the sample's own
    /// peak against the in-between points up to `DELAY` samples back.
    #[inline]
    pub fn tick(&mut self, x: [f32; 2]) -> f32 {
        let mut peak = x[0].abs().max(x[1].abs());
        for (c, v) in x.iter().enumerate() {
            let hist = &mut self.hist[c];
            hist.copy_within(1.., 0);
            hist[TAPS - 1] = *v;
            for ph in self.h.iter() {
                let mut acc = 0.0f32;
                for j in 0..TAPS {
                    acc += hist[j] * ph[j];
                }
                peak = peak.max(acc.abs());
            }
        }
        peak
    }

    pub fn reset(&mut self) {
        self.hist = [[0.0; TAPS]; 2];
    }
}

/// Convert linear true-peak amplitude to dBTP (`-120.0` floor when silent).
#[inline]
pub fn linear_to_dbtp(linear: f32) -> f32 {
    if linear <= 1e-6 {
        -120.0
    } else {
        20.0 * linear.log10()
    }
}

/// Snapshot emitted by [`TruePeakMeter`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TruePeakReading {
    pub block_peak_lin: f32,
    pub block_peak_dbtp: f32,
    pub hold_peak_lin: f32,
    pub hold_peak_dbtp: f32,
    pub ceiling_exceeded_samples: u64,
}

impl Default for TruePeakReading {
    fn default() -> Self {
        Self {
            block_peak_lin: 0.0,
            block_peak_dbtp: -120.0,
            hold_peak_lin: 0.0,
            hold_peak_dbtp: -120.0,
            ceiling_exceeded_samples: 0,
        }
    }
}

/// Zero-allocation 4x oversampled True Peak meter with hold & ceiling exceedance counter.
pub struct TruePeakMeter {
    detector: TruePeak,
    ceiling_lin: f32,
    last_block_peak_lin: f32,
    hold_peak_lin: f32,
    ceiling_exceeded_samples: u64,
}

impl TruePeakMeter {
    pub fn new(ceiling_dbtp: f32) -> Self {
        Self {
            detector: TruePeak::default(),
            ceiling_lin: 10.0f32.powf(ceiling_dbtp.clamp(-36.0, 0.0) / 20.0),
            last_block_peak_lin: 0.0,
            hold_peak_lin: 0.0,
            ceiling_exceeded_samples: 0,
        }
    }

    pub fn set_ceiling_dbtp(&mut self, ceiling_dbtp: f32) {
        self.ceiling_lin = 10.0f32.powf(ceiling_dbtp.clamp(-36.0, 0.0) / 20.0);
    }

    pub fn reset(&mut self) {
        self.detector.reset();
        self.last_block_peak_lin = 0.0;
        self.hold_peak_lin = 0.0;
        self.ceiling_exceeded_samples = 0;
    }

    pub fn reset_hold(&mut self) {
        self.hold_peak_lin = 0.0;
        self.ceiling_exceeded_samples = 0;
    }

    #[inline]
    pub fn process_sample(&mut self, left: f32, right: f32) -> f32 {
        let tp = self.detector.tick([left, right]);
        if tp > self.hold_peak_lin {
            self.hold_peak_lin = tp;
        }
        if tp > self.ceiling_lin {
            self.ceiling_exceeded_samples = self.ceiling_exceeded_samples.saturating_add(1);
        }
        tp
    }

    pub fn process_block(&mut self, left: &[f32], right: &[f32]) -> TruePeakReading {
        let len = left.len().min(right.len());
        let mut block_peak = 0.0f32;
        for i in 0..len {
            block_peak = block_peak.max(self.process_sample(left[i], right[i]));
        }
        self.last_block_peak_lin = block_peak;
        self.reading()
    }

    pub fn reading(&self) -> TruePeakReading {
        TruePeakReading {
            block_peak_lin: self.last_block_peak_lin,
            block_peak_dbtp: linear_to_dbtp(self.last_block_peak_lin),
            hold_peak_lin: self.hold_peak_lin,
            hold_peak_dbtp: linear_to_dbtp(self.hold_peak_lin),
            ceiling_exceeded_samples: self.ceiling_exceeded_samples,
        }
    }
}

const HELPER_LIMITER_MAX_DELAY: usize = 512;

/// Standalone zero-allocation 4x oversampled True Peak look-ahead ceiling limiter helper
/// for FOH master/broadcast buses.
pub struct TruePeakLimiterHelper {
    sample_rate: f32,
    ceiling_dbtp: f32,
    lookahead_ms: f32,
    release_ms: f32,
    ceiling_lin: f32,
    detector: TruePeak,
    out_meter: TruePeakMeter,
    delay: Box<[[f32; 2]; HELPER_LIMITER_MAX_DELAY]>,
    need: Box<[f32; HELPER_LIMITER_MAX_DELAY]>,
    smooth: Box<[f32; HELPER_LIMITER_MAX_DELAY]>,
    delay_len: usize,
    smooth_len: usize,
    idx: usize,
    smooth_idx: usize,
    rel: f32,
    r: f32,
    g: f32,
    gr_db: f32,
}

impl TruePeakLimiterHelper {
    pub fn new(sample_rate: f32, ceiling_dbtp: f32, lookahead_ms: f32, release_ms: f32) -> Self {
        let mut h = Self {
            sample_rate: sample_rate.max(8_000.0),
            ceiling_dbtp,
            lookahead_ms,
            release_ms,
            ceiling_lin: 1.0,
            detector: TruePeak::default(),
            out_meter: TruePeakMeter::new(ceiling_dbtp),
            delay: Box::new([[0.0; 2]; HELPER_LIMITER_MAX_DELAY]),
            need: Box::new([1.0; HELPER_LIMITER_MAX_DELAY]),
            smooth: Box::new([1.0; HELPER_LIMITER_MAX_DELAY]),
            delay_len: DELAY + 8,
            smooth_len: 8,
            idx: 0,
            smooth_idx: 0,
            rel: 0.99,
            r: 1.0,
            g: 1.0,
            gr_db: 0.0,
        };
        h.recompute();
        h
    }

    pub fn update(&mut self, ceiling_dbtp: f32, lookahead_ms: f32, release_ms: f32) {
        self.ceiling_dbtp = ceiling_dbtp;
        self.lookahead_ms = lookahead_ms;
        self.release_ms = release_ms;
        self.recompute();
    }

    fn recompute(&mut self) {
        let min_delay = DELAY + 6;
        let requested = (self.lookahead_ms.max(0.2) * 1e-3 * self.sample_rate).round() as usize;
        self.delay_len = requested.clamp(min_delay, HELPER_LIMITER_MAX_DELAY);
        self.smooth_len = (self.delay_len - DELAY).max(1);
        self.rel = (-1.0 / (self.release_ms.max(1.0) * 1e-3 * self.sample_rate)).exp();
        self.ceiling_lin = 10.0f32.powf(self.ceiling_dbtp.clamp(-24.0, 0.0) / 20.0);
        self.out_meter.set_ceiling_dbtp(self.ceiling_dbtp);
    }

    pub fn latency_samples(&self) -> usize {
        self.delay_len.saturating_sub(1)
    }

    pub fn gr_db(&self) -> f32 {
        self.gr_db
    }

    pub fn output_reading(&self) -> TruePeakReading {
        self.out_meter.reading()
    }

    pub fn reset(&mut self) {
        self.detector.reset();
        self.out_meter.reset();
        self.delay.fill([0.0; 2]);
        self.need.fill(1.0);
        self.smooth.fill(1.0);
        self.idx = 0;
        self.smooth_idx = 0;
        self.r = 1.0;
        self.g = 1.0;
        self.gr_db = 0.0;
    }

    #[inline]
    pub fn process_sample(&mut self, l: f32, r: f32) -> (f32, f32) {
        let n = self.delay_len;
        let i = self.idx;
        let tp = self.detector.tick([l, r]);
        let need = if tp > self.ceiling_lin {
            self.ceiling_lin / tp
        } else {
            1.0
        };
        self.need[i] = need;

        let mut held = need;
        for j in 0..n {
            held = held.min(self.need[j]);
        }

        self.r = if held < self.r {
            held
        } else if self.r >= 1.0 {
            1.0
        } else {
            let rd = self.r.max(1e-12).ln();
            (self.rel * rd + (1.0 - self.rel) * held.max(1e-12).ln())
                .exp()
                .min(held)
        };

        let sn = self.smooth_len;
        let si = self.smooth_idx;
        self.smooth[si] = self.r;
        let mut sum = 0.0f32;
        for j in 0..sn {
            sum += self.smooth[j];
        }
        self.g = sum / sn as f32;
        self.smooth_idx = (si + 1) % sn;

        let out_i = (i + 1) % n;
        let delayed = self.delay[out_i];
        self.delay[i] = [l, r];
        self.idx = out_i;

        let ol = (delayed[0] * self.g).clamp(-self.ceiling_lin, self.ceiling_lin);
        let or = (delayed[1] * self.g).clamp(-self.ceiling_lin, self.ceiling_lin);
        self.gr_db = 20.0 * self.g.max(1e-12).log10();
        let _ = self.out_meter.process_sample(ol, or);
        (ol, or)
    }

    /// Process planar stereo buffers in-place with ZERO heap allocations.
    pub fn process_stereo_block(&mut self, left: &mut [f32], right: &mut [f32]) {
        let len = left.len().min(right.len());
        for i in 0..len {
            let (ol, or) = self.process_sample(left[i], right[i]);
            left[i] = ol;
            right[i] = or;
        }
    }

    /// Process interleaved stereo buffer `[L0, R0, ...]` in-place with ZERO heap allocations.
    pub fn process_interleaved_stereo(&mut self, interleaved: &mut [f32]) {
        for frame in interleaved.chunks_exact_mut(2) {
            let (ol, or) = self.process_sample(frame[0], frame[1]);
            frame[0] = ol;
            frame[1] = or;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    /// The waveform between samples, by a long windowed sinc (the reference, not real time).
    fn ref_peak(x: &[f32]) -> f32 {
        let mut top = 0.0f64;
        for n in 64..x.len() - 64 {
            for k in 0..8 {
                let t = n as f64 + k as f64 / 8.0;
                let mut s = 0.0;
                for m in -48i64..=48 {
                    let i = (n as i64 + m) as usize;
                    let d = i as f64 - t;
                    let sinc = if d == 0.0 { 1.0 } else { (PI * d).sin() / (PI * d) };
                    let win = 0.5 + 0.5 * (PI * d / 49.0).cos();
                    s += x[i] as f64 * sinc * win;
                }
                top = top.max(s.abs());
            }
        }
        top as f32
    }

    #[test]
    fn it_finds_the_peak_between_the_samples() {
        // a tone at a quarter of the sample rate with its crests between samples: every sample
        // is at 0.707 of the true peak
        let x: Vec<f32> = (0..2000).map(|i| (PI * 0.5 * i as f64 + PI / 4.0).sin() as f32).collect();
        let mut tp = TruePeak::default();
        let mut sample_top = 0.0f32;
        let mut top = 0.0f32;
        for (i, v) in x.iter().enumerate() {
            let p = tp.tick([*v, 0.0]);
            if i > 100 {
                sample_top = sample_top.max(v.abs());
                top = top.max(p);
            }
        }
        assert!((sample_top - 0.7071).abs() < 1e-3);
        assert!((top - 1.0).abs() < 0.02, "true peak {top} (sample peak {sample_top})");
        // a tone near a third of the sample rate, against the long reference
        let x: Vec<f32> = (0..4000).map(|i| (1.3 * (2.0 * PI * 0.31 * i as f64 + 0.7).sin()) as f32).collect();
        let want = ref_peak(&x);
        let mut tp = TruePeak::default();
        let mut top = 0.0f32;
        for (i, v) in x.iter().enumerate() {
            let p = tp.tick([*v, 0.0]);
            if i > 100 {
                top = top.max(p);
            }
        }
        assert!((20.0 * (top / want).log10()).abs() < 0.1, "{top} against {want}");
    }

    #[test]
    fn it_never_reports_less_than_the_sample_and_adds_nothing_to_slow_signals() {
        let mut tp = TruePeak::default();
        for i in 0..5000 {
            let v = [0.5 * (i as f32 * 0.01).sin(), -0.4 * (i as f32 * 0.013).sin()];
            let p = tp.tick(v);
            assert!(p >= v[0].abs().max(v[1].abs()));
            if i > 100 {
                assert!(p < 0.5 * 1.01, "slow tones gain nothing: {p}");
            }
        }
    }

    #[test]
    fn it_costs_little() {
        let mut tp = TruePeak::default();
        let t = std::time::Instant::now();
        let mut s = 0.0f32;
        for i in 0..2_000_000 {
            s += tp.tick([(i as f32 * 0.3).sin(), (i as f32 * 0.7).cos()]);
        }
        let ns = t.elapsed().as_nanos() as f64 / 2e6;
        eprintln!("true peak: {ns:.1} ns per stereo sample ({s})");
        assert!(ns < 2000.0, "{ns} ns per sample");
    }

    #[test]
    fn true_peak_meter_and_limiter_helper_hold_ceiling() {
        let mut meter = TruePeakMeter::new(-1.0);
        let x: Vec<f32> = (0..1024)
            .map(|i| 1.2 * (PI * 0.5 * i as f64 + PI / 4.0).sin() as f32)
            .collect();
        let reading = meter.process_block(&x, &x);
        assert!(reading.hold_peak_dbtp > 0.0);
        assert!(reading.ceiling_exceeded_samples > 0);

        let mut helper = TruePeakLimiterHelper::new(48_000.0, -1.0, 1.5, 120.0);
        let mut l = x.clone();
        let mut r = x.clone();
        helper.process_stereo_block(&mut l, &mut r);
        assert!(helper.gr_db() < -1.5);
        assert!(helper.output_reading().hold_peak_dbtp <= -0.85);
    }
}
