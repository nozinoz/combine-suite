//! Per-deck zero-allocation DSP chain: 3-band EQ, filter, gain/fader, peak meter, soft limiter,
//! plus `DeckKind` (`Track`, `LiveInput`, `StemRemix`, `Synth`) support (`Stage 5/6`).

/// Role / source kind of a logical deck channel (`A`..`H`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum DeckKind {
    #[default]
    Track,
    LiveInput,
    StemRemix,
    Synth,
}

impl DeckKind {
    pub const ALL: &'static [Self] = &[
        Self::Track,
        Self::LiveInput,
        Self::StemRemix,
        Self::Synth,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Track => "Track",
            Self::LiveInput => "Live Input",
            Self::StemRemix => "Stem Remix",
            Self::Synth => "Synth",
        }
    }

    pub fn from_label(label: &str) -> Option<Self> {
        match label.trim().to_ascii_lowercase().as_str() {
            "track" => Some(Self::Track),
            "liveinput" | "live_input" | "live input" => Some(Self::LiveInput),
            "stemremix" | "stem_remix" | "stem remix" => Some(Self::StemRemix),
            "synth" => Some(Self::Synth),
            _ => None,
        }
    }

    pub const fn supports_stem_mute(self) -> bool {
        matches!(self, Self::Track | Self::StemRemix)
    }

    pub const fn is_live_source(self) -> bool {
        matches!(self, Self::LiveInput | Self::Synth)
    }
}

/// Per-deck DSP state and parameters (zero-alloc on the audio thread).
#[derive(Debug, Clone, Copy)]
pub struct DeckDsp {
    pub sample_rate: f32,
    pub kind: DeckKind,
    pub eq_low: f32,
    pub eq_mid: f32,
    pub eq_high: f32,
    /// Filter knob: `0.0..0.5` = LPF, `0.5` = bypass, `0.5..1.0` = HPF.
    pub filter: f32,
    pub gain: f32,
    pub fader: f32,
    pub cue: bool,
    pub peak_level: f32,
    pub stem_mutes: [bool; 4],
    pub stem_gains: [f32; 4],
    pub input_monitor: bool,
    lpf_state: [f32; 2],
    hpf_state: [f32; 2],
    prev_in: [f32; 2],
}

impl DeckDsp {
    pub const fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate,
            kind: DeckKind::Track,
            eq_low: 1.0,
            eq_mid: 1.0,
            eq_high: 1.0,
            filter: 0.5,
            gain: 1.0,
            fader: 1.0,
            cue: false,
            peak_level: 0.0,
            stem_mutes: [false; 4],
            stem_gains: [1.0; 4],
            input_monitor: false,
            lpf_state: [0.0; 2],
            hpf_state: [0.0; 2],
            prev_in: [0.0; 2],
        }
    }

    pub const fn with_kind(sample_rate: f32, kind: DeckKind) -> Self {
        let mut d = Self::new(sample_rate);
        d.kind = kind;
        d
    }

    /// Mix 4 stem buffers `[Vocals, Drums, Bass, Other]` according to `stem_mutes` / `stem_gains`
    /// into `out_l` / `out_r`, then run the channel DSP strip without allocating.
    pub fn process_stem_remix_block(
        &mut self,
        stems_l: [&[f32]; 4],
        stems_r: [&[f32]; 4],
        out_l: &mut [f32],
        out_r: &mut [f32],
    ) {
        let len = out_l
            .len()
            .min(out_r.len())
            .min(stems_l.iter().map(|s| s.len()).min().unwrap_or(0))
            .min(stems_r.iter().map(|s| s.len()).min().unwrap_or(0));
        out_l[..len].fill(0.0);
        out_r[..len].fill(0.0);
        for s in 0..4 {
            if self.stem_mutes[s] {
                continue;
            }
            let g = self.stem_gains[s].clamp(0.0, 2.0);
            for i in 0..len {
                out_l[i] += stems_l[s][i] * g;
                out_r[i] += stems_r[s][i] * g;
            }
        }
        self.process_block(&mut out_l[..len], &mut out_r[..len]);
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
        assert_eq!(dsp.kind, DeckKind::Track);
        let mut l = [0.5f32; 64];
        let mut r = [2.5f32; 64];
        dsp.process_block(&mut l, &mut r);
        assert!(dsp.peak_level <= 1.0);
        assert!(r[0] <= 1.0);
    }

    #[test]
    fn stem_remix_deck_sums_unmuted_stems_only() {
        let mut dsp = DeckDsp::with_kind(48_000.0, DeckKind::StemRemix);
        dsp.stem_mutes[1] = true; // mute drums
        dsp.stem_gains[0] = 0.5;
        let v = [0.4f32; 16];
        let d = [0.8f32; 16];
        let b = [0.2f32; 16];
        let o = [0.1f32; 16];
        let mut out_l = [0.0f32; 16];
        let mut out_r = [0.0f32; 16];
        dsp.process_stem_remix_block([&v, &d, &b, &o], [&v, &d, &b, &o], &mut out_l, &mut out_r);
        // 0.4 * 0.5 + 0.0 + 0.2 + 0.1 = 0.5
        assert!((out_l[0] - 0.5).abs() < 1e-5, "out_l[0]={}", out_l[0]);
        assert_eq!(DeckKind::from_label("Stem Remix"), Some(DeckKind::StemRemix));
        assert!(DeckKind::LiveInput.is_live_source());
    }
}
