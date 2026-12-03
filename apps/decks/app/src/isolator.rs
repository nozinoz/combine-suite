//! HV-288 phase 2: the 3-band master isolator of the Vinyl mixer. Linkwitz-Riley (4th order) crossovers at 300 Hz and 4 kHz split the main
//! mix into low, mid and high; each band has a gain (centre = unity, up = +6 dB, down = a full kill) and the bands are added again. The
//! low band also passes the 4 kHz all-pass so that with every band at unity the sum is flat. It runs on the main mix, after the MAIN knob.

pub const LOW_XOVER: f32 = 300.0;
pub const HIGH_XOVER: f32 = 4000.0;

/// The gain of one band for a knob at `v` (0..1, centre 0.5): 0 at the bottom (a kill), 1.0 at the centre, 2.0 (+6 dB) at the top.
pub fn band_gain(v: f32) -> f32 {
    let v = v.clamp(0.0, 1.0);
    if v <= 0.5 {
        let x = v * 2.0;
        x * x
    } else {
        1.0 + (v - 0.5) * 2.0
    }
}

/// One second-order Butterworth section (direct form II transposed), one channel.
#[derive(Clone, Copy, Default)]
struct Bq {
    b: [f32; 3],
    a: [f32; 2],
    z: [f32; 2],
}
impl Bq {
    fn design(hp: bool, fc: f32, sr: f32) -> Bq {
        let w = 2.0 * std::f32::consts::PI * fc.min(sr * 0.45) / sr;
        let (s, c) = w.sin_cos();
        let alpha = s / (2.0 * std::f32::consts::FRAC_1_SQRT_2);
        let a0 = 1.0 + alpha;
        let (b0, b1, b2) = if hp { ((1.0 + c) / 2.0, -(1.0 + c), (1.0 + c) / 2.0) } else { ((1.0 - c) / 2.0, 1.0 - c, (1.0 - c) / 2.0) };
        Bq { b: [b0 / a0, b1 / a0, b2 / a0], a: [-2.0 * c / a0, (1.0 - alpha) / a0], z: [0.0; 2] }
    }
    fn tick(&mut self, x: f32) -> f32 {
        let y = self.b[0] * x + self.z[0];
        self.z[0] = self.b[1] * x - self.a[0] * y + self.z[1];
        self.z[1] = self.b[2] * x - self.a[1] * y;
        y
    }
}

/// A Linkwitz-Riley 4th-order low or high pass: two Butterworth sections in a row.
#[derive(Clone, Copy, Default)]
struct Lr4([Bq; 2]);
impl Lr4 {
    fn new(hp: bool, fc: f32, sr: f32) -> Lr4 {
        Lr4([Bq::design(hp, fc, sr); 2])
    }
    fn tick(&mut self, x: f32) -> f32 {
        let y = self.0[0].tick(x);
        self.0[1].tick(y)
    }
}

/// The filters of one channel.
#[derive(Clone, Copy, Default)]
struct Chan {
    lo_lp: Lr4,
    lo_hp: Lr4,
    mid_lp: Lr4,
    mid_hp: Lr4,
    ap_lp: Lr4,
    ap_hp: Lr4,
}

#[derive(Clone, Default)]
pub struct Isolator {
    sr: f32,
    ch: [Chan; 2],
}

impl Isolator {
    pub fn new() -> Isolator {
        Isolator::default()
    }

    fn design(&mut self, sr: f32) {
        let c = Chan {
            lo_lp: Lr4::new(false, LOW_XOVER, sr),
            lo_hp: Lr4::new(true, LOW_XOVER, sr),
            mid_lp: Lr4::new(false, HIGH_XOVER, sr),
            mid_hp: Lr4::new(true, HIGH_XOVER, sr),
            ap_lp: Lr4::new(false, HIGH_XOVER, sr),
            ap_hp: Lr4::new(true, HIGH_XOVER, sr),
        };
        self.ch = [c, c];
        self.sr = sr;
    }

    /// One stereo frame through the isolator. `knobs` are the LOW, MID and HIGH knobs (0..1, centre 0.5).
    pub fn tick(&mut self, x: [f32; 2], knobs: [f32; 3], sr: f32) -> [f32; 2] {
        if (self.sr - sr).abs() > 0.5 {
            self.design(sr);
        }
        let g = [band_gain(knobs[0]), band_gain(knobs[1]), band_gain(knobs[2])];
        let mut out = [0.0f32; 2];
        for c in 0..2 {
            let f = &mut self.ch[c];
            let low = f.lo_lp.tick(x[c]);
            let rest = f.lo_hp.tick(x[c]);
            let mid = f.mid_lp.tick(rest);
            let high = f.mid_hp.tick(rest);
            // the low band takes the 4 kHz all-pass too, so the three add up flat
            let low_ap = f.ap_lp.tick(low) + f.ap_hp.tick(low);
            out[c] = low_ap * g[0] + mid * g[1] + high * g[2];
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The level (RMS, dB) of a sine of `hz` after the isolator at the given knobs, once it has settled.
    fn level_db(hz: f32, knobs: [f32; 3]) -> f32 {
        let sr = 48000.0;
        let mut iso = Isolator::new();
        let (mut sum, mut n) = (0.0f64, 0usize);
        for i in 0..(sr as usize) {
            let x = (2.0 * std::f32::consts::PI * hz * i as f32 / sr).sin() * 0.5;
            let y = iso.tick([x, x], knobs, sr)[0];
            if i > 24000 {
                sum += (y * y) as f64;
                n += 1;
            }
        }
        let rms = (sum / n as f64).sqrt() as f32;
        20.0 * (rms / (0.5 * std::f32::consts::FRAC_1_SQRT_2)).log10()
    }

    #[test]
    fn the_band_knobs_give_a_kill_unity_and_plus_six_db() {
        assert_eq!(band_gain(0.0), 0.0);
        assert!((band_gain(0.5) - 1.0).abs() < 1e-6);
        assert!((band_gain(1.0) - 2.0).abs() < 1e-6);
        assert!(band_gain(0.25) < band_gain(0.4) && band_gain(0.4) < 1.0);
        assert_eq!(band_gain(-3.0), 0.0);
        assert!((band_gain(9.0) - 2.0).abs() < 1e-6);
    }

    #[test]
    fn at_unity_the_three_bands_add_up_flat() {
        for hz in [60.0, 150.0, 300.0, 1000.0, 4000.0, 9000.0] {
            let l = level_db(hz, [0.5; 3]);
            assert!(l.abs() < 0.6, "{hz} Hz is {l:.2} dB at unity");
        }
    }

    #[test]
    fn killing_a_band_takes_that_range_out_and_leaves_the_others() {
        // LOW, MID, HIGH knobs
        assert!(level_db(100.0, [0.0, 0.5, 0.5]) < -30.0, "low kill");
        assert!(level_db(1000.0, [0.5, 0.0, 0.5]) < -30.0, "mid kill");
        assert!(level_db(10000.0, [0.5, 0.5, 0.0]) < -30.0, "high kill");
        assert!(level_db(1000.0, [0.0, 0.5, 0.0]).abs() < 0.6, "mid stays with low and high killed");
        assert!(level_db(100.0, [0.5, 0.0, 0.0]).abs() < 0.8, "low stays with mid and high killed");
        assert!(level_db(10000.0, [0.0, 0.0, 0.5]).abs() < 0.8, "high stays with low and mid killed");
    }

    #[test]
    fn the_top_of_a_knob_is_plus_six_db_in_its_own_band() {
        assert!((level_db(1000.0, [0.5, 1.0, 0.5]) - 6.0).abs() < 0.6);
        assert!((level_db(100.0, [1.0, 0.5, 0.5]) - 6.0).abs() < 0.8);
        assert!((level_db(10000.0, [0.5, 0.5, 1.0]) - 6.0).abs() < 0.8);
    }

    #[test]
    fn the_crossovers_are_where_they_should_be() {
        // at 300 Hz and 4 kHz an LR4 split is down 6 dB in each of the two bands, so killing one band takes about 6 dB off
        let at_low = level_db(300.0, [0.0, 0.5, 0.5]);
        assert!((-8.0..-4.5).contains(&at_low), "{at_low}");
        let at_high = level_db(4000.0, [0.5, 0.5, 0.0]);
        assert!((-8.0..-4.5).contains(&at_high), "{at_high}");
    }
}
