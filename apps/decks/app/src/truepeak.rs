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
}
