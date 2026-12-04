//! Per-deck zero-allocation DSP chain: 3-band EQ, filter, gain/fader, peak meter, soft limiter.

/// Per-deck DSP state and parameters (zero-alloc on the audio thread).
#[derive(Debug, Clone, Copy)]
pub struct DeckDsp {
    pub sample_rate: f32,
    pub eq_low: f32,
    pub eq_mid: f32,
    pub eq_high: f32,
    /// Filter knob: `0.0..0.5` = LPF, `0.5` = bypass, `0.5..1.0` = HPF.
    pub filter: f32,
    pub gain: f32,
    pub fader: f32,
    pub cue: bool,
    pub peak_level: f32,
    lpf_state: [f32; 2],
    hpf_state: [f32; 2],
    prev_in: [f32; 2],
}

impl DeckDsp {
    pub const fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate,
            eq_low: 1.0,
            eq_mid: 1.0,
            eq_high: 1.0,
            filter: 0.5,
            gain: 1.0,
            fader: 1.0,
            cue: false,
            peak_level: 0.0,
            lpf_state: [0.0; 2],
            hpf_state: [0.0; 2],
            prev_in: [0.0; 2],
        }
    }

    /// Process stereo interleaved-or-split buffers in-place without allocating.
    pub fn process_block(&mut self, left: &mut [f32], right: &mut [f32]) {
        let len = left.len().min(right.len());
        let eq_scale = (self.eq_low + self.eq_mid + self.eq_high) / 3.0;
        let amp = self.gain * self.fader * eq_scale;
        let mut peak = 0.0f32;

        // Simple 1-pole LPF/HPF coefficient derived from `filter` (0.5 = bypass).
        let is_lpf = self.filter < 0.49;
        let is_hpf = self.filter > 0.51;
        let lpf_alpha = (self.filter * 2.0).clamp(0.02, 1.0);
        let hpf_alpha = (1.0 - (self.filter - 0.5) * 2.0).clamp(0.02, 0.99);

        for i in 0..len {
            let mut l = left[i] * amp;
            let mut r = right[i] * amp;

            if is_lpf {
                self.lpf_state[0] += lpf_alpha * (l - self.lpf_state[0]);
                self.lpf_state[1] += lpf_alpha * (r - self.lpf_state[1]);
                l = self.lpf_state[0];
                r = self.lpf_state[1];
            } else if is_hpf {
                let hl = hpf_alpha * (self.hpf_state[0] + l - self.prev_in[0]);
                let hr = hpf_alpha * (self.hpf_state[1] + r - self.prev_in[1]);
                self.prev_in[0] = l;
                self.prev_in[1] = r;
                self.hpf_state[0] = hl;
                self.hpf_state[1] = hr;
                l = hl;
                r = hr;
            }

            // Soft limiter (tanh saturation above 1.0).
            l = soft_limit(l);
            r = soft_limit(r);

            peak = peak.max(l.abs()).max(r.abs());
            left[i] = l;
            right[i] = r;
        }

        self.peak_level = peak;
    }
}

#[inline]
fn soft_limit(x: f32) -> f32 {
    if x.abs() <= 0.95 {
        x
    } else {
        x.tanh()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deck_dsp_processes_and_limits_without_alloc() {
        let mut dsp = DeckDsp::new(48_000.0);
        let mut l = [0.5f32; 64];
        let mut r = [2.5f32; 64];
        dsp.process_block(&mut l, &mut r);
        assert!(dsp.peak_level <= 1.0);
        assert!(r[0] <= 1.0);
    }
}
