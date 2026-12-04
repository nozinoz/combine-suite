//! 16-step PatternDeck sequencer (sample-accurate clock advance, zero alloc).

/// A single step trigger event.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StepEvent {
    pub step: u8,
    pub velocity: f32,
}

/// 16-step pattern sequencer with sample-accurate clock advance.
#[derive(Debug, Clone, Copy)]
pub struct PatternDeck {
    pub steps: [f32; 16],
    pub current_step: u8,
    pub bpm: f32,
    pub sample_rate: f32,
    sample_accum: f64,
}

impl PatternDeck {
    pub const fn new(sample_rate: f32, bpm: f32) -> Self {
        Self {
            steps: [0.0; 16],
            current_step: 0,
            bpm,
            sample_rate,
            sample_accum: 0.0,
        }
    }

    /// Advance by `frames` samples and return `Some(StepEvent)` if a step boundary was crossed.
    pub fn advance(&mut self, frames: usize) -> Option<StepEvent> {
        if self.bpm <= 0.0 || self.sample_rate <= 0.0 {
            return None;
        }
        let samples_per_step = (self.sample_rate as f64 * 60.0) / (self.bpm as f64 * 4.0);
        self.sample_accum += frames as f64;
        if self.sample_accum >= samples_per_step {
            self.sample_accum -= samples_per_step;
            let step = self.current_step;
            self.current_step = (self.current_step + 1) % 16;
            let vel = self.steps[step as usize];
            if vel > 0.0 {
                return Some(StepEvent { step, velocity: vel });
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pattern_deck_advances_sample_accurately() {
        let mut pd = PatternDeck::new(48_000.0, 120.0);
        pd.steps[0] = 1.0;
        // At 120 BPM, 1/16th note = 6000 samples at 48 kHz.
        assert!(pd.advance(3000).is_none());
        let ev = pd.advance(3000).expect("step 0 triggers at 6000 samples");
        assert_eq!(ev.step, 0);
        assert_eq!(ev.velocity, 1.0);
        assert_eq!(pd.current_step, 1);
    }
}
