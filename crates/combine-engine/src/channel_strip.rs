//! Mono channel strip DSP for Show Recorder sub-mixer: HPF, 3-band EQ,
//! soft-knee compressor, trim gain, fader level, pan, mute & solo.
//!
//! Boundary rule: zero `egui`, `eframe`, `cpal`, `windows-sys`, `ort`, or `cfg(windows)`.
//! Real-time rule: zero heap allocations inside [`ChannelStripProcessor::process_sample`].

use crate::clean_dsp::Biquad;

/// User parameters for one Show Recorder input / sub-mixer channel strip.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChannelStripSettings {
    pub bypass: bool,
    pub hpf_enabled: bool,
    pub hpf_hz: f32,
    pub eq_low_db: f32,
    pub eq_mid_db: f32,
    pub eq_high_db: f32,
    pub comp_enabled: bool,
    pub comp_threshold_db: f32,
    pub gain_db: f32,
    pub fader_db: f32,
    pub pan: f32,
}

impl Default for ChannelStripSettings {
    fn default() -> Self {
        Self {
            bypass: false,
            hpf_enabled: false,
            hpf_hz: 80.0,
            eq_low_db: 0.0,
            eq_mid_db: 0.0,
            eq_high_db: 0.0,
            comp_enabled: false,
            comp_threshold_db: -18.0,
            gain_db: 0.0,
            fader_db: 0.0,
            pan: 0.0,
        }
    }
}

/// Stateful per-channel DSP strip used by Show Recorder sub-mixer.
#[derive(Clone, Debug)]
pub struct ChannelStripProcessor {
    sample_rate: f64,
    settings: ChannelStripSettings,
    hpf: Biquad,
    eq_low: Biquad,
    eq_mid: Biquad,
    eq_high: Biquad,
    env: f64,
    att_coeff: f64,
    rel_coeff: f64,
    pub last_gr_db: f32,
}

impl ChannelStripProcessor {
    pub fn new(sample_rate: f32, settings: ChannelStripSettings) -> Self {
        let sr = (sample_rate as f64).max(8_000.0);
        let mut s = Self {
            sample_rate: sr,
            settings,
            hpf: Biquad::IDENTITY,
            eq_low: Biquad::IDENTITY,
            eq_mid: Biquad::IDENTITY,
            eq_high: Biquad::IDENTITY,
            env: 0.0,
            att_coeff: (-1.0 / (0.006 * sr)).exp(),
            rel_coeff: (-1.0 / (0.090 * sr)).exp(),
            last_gr_db: 0.0,
        };
        s.recompute_filters();
        s
    }

    pub fn settings(&self) -> ChannelStripSettings {
        self.settings
    }

    pub fn update_settings(&mut self, next: ChannelStripSettings) {
        if self.settings != next {
            self.settings = next;
            self.recompute_filters();
        }
    }

    fn recompute_filters(&mut self) {
        let sr = self.sample_rate;
        self.hpf.set(if self.settings.hpf_enabled {
            Biquad::high_pass(sr, self.settings.hpf_hz as f64, 0.7071)
        } else {
            Biquad::IDENTITY
        });
        self.eq_low.set(if self.settings.eq_low_db.abs() > 0.05 {
            Biquad::low_shelf(sr, 100.0, 0.9, self.settings.eq_low_db.clamp(-15.0, 15.0) as f64)
        } else {
            Biquad::IDENTITY
        });
        self.eq_mid.set(if self.settings.eq_mid_db.abs() > 0.05 {
            Biquad::peaking(sr, 1_000.0, 0.85, self.settings.eq_mid_db.clamp(-15.0, 15.0) as f64)
        } else {
            Biquad::IDENTITY
        });
        self.eq_high.set(if self.settings.eq_high_db.abs() > 0.05 {
            Biquad::high_shelf(sr, 8_000.0, 0.9, self.settings.eq_high_db.clamp(-15.0, 15.0) as f64)
        } else {
            Biquad::IDENTITY
        });
    }

    /// Processes a single mono sample, returning `(left_out, right_out)` panned for the stereo bus.
    pub fn process_sample(&mut self, sample: f32) -> (f32, f32) {
        let s_in = if sample.is_finite() { sample as f64 } else { 0.0 };
        let post_fader = if self.settings.fader_db <= -79.5 {
            0.0
        } else {
            10f64.powf((self.settings.fader_db.clamp(-80.0, 10.0) as f64) / 20.0)
        };
        let mut x = if self.settings.bypass {
            s_in
        } else {
            let trim = 10f64.powf((self.settings.gain_db.clamp(-24.0, 24.0) as f64) / 20.0);
            let mut y = s_in * trim;
            if self.settings.hpf_enabled {
                y = self.hpf.process(y);
            }
            if self.settings.eq_low_db.abs() > 0.05 {
                y = self.eq_low.process(y);
            }
            if self.settings.eq_mid_db.abs() > 0.05 {
                y = self.eq_mid.process(y);
            }
            if self.settings.eq_high_db.abs() > 0.05 {
                y = self.eq_high.process(y);
            }
            if self.settings.comp_enabled {
                let abs_y = y.abs();
                let coeff = if abs_y > self.env {
                    self.att_coeff
                } else {
                    self.rel_coeff
                };
                self.env = coeff * self.env + (1.0 - coeff) * abs_y;
                let level_db = 20.0 * self.env.max(1e-7).log10();
                let thresh = self.settings.comp_threshold_db.clamp(-48.0, 0.0) as f64;
                let over = level_db - thresh;
                let ratio = 4.0;
                let gr_db = if over > 0.0 {
                    over * (1.0 - 1.0 / ratio)
                } else {
                    0.0
                };
                self.last_gr_db = gr_db as f32;
                y *= 10f64.powf(-gr_db / 20.0);
            } else {
                self.last_gr_db = 0.0;
            }
            y
        };
        x *= post_fader;
        let pan = self.settings.pan.clamp(-1.0, 1.0) as f64;
        let theta = (pan + 1.0) * 0.25 * std::f64::consts::PI;
        ((x * theta.cos()) as f32, (x * theta.sin()) as f32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hpf_attenuates_low_frequency_and_compressor_reduces_peaks() {
        let cfg = ChannelStripSettings {
            hpf_enabled: true,
            hpf_hz: 180.0,
            comp_enabled: true,
            comp_threshold_db: -18.0,
            ..Default::default()
        };
        let mut strip = ChannelStripProcessor::new(48_000.0, cfg);

        let mut low_energy = 0.0f32;
        for i in 0..4800 {
            let s = 0.7 * (2.0 * std::f32::consts::PI * 30.0 * (i as f32) / 48_000.0).sin();
            let (l, _) = strip.process_sample(s);
            if i > 1200 {
                low_energy += l * l;
            }
        }
        assert!(
            (low_energy / 3600.0).sqrt() < 0.06,
            "HPF should attenuate 30 Hz sub-rumble significantly"
        );

        let mut high_strip = ChannelStripProcessor::new(
            48_000.0,
            ChannelStripSettings {
                comp_enabled: true,
                comp_threshold_db: -24.0,
                ..Default::default()
            },
        );
        for i in 0..4800 {
            let s = 0.9 * (2.0 * std::f32::consts::PI * 1000.0 * (i as f32) / 48_000.0).sin();
            let _ = high_strip.process_sample(s);
        }
        assert!(high_strip.last_gr_db > 6.0);
    }
}
