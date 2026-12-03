//! HV-149: a test tone for one output pair, so a new user can hear that a sound card, a master, a headphone cue or a deck's output
//! works. Quiet (-24 dBFS), 3 seconds at most, with fades so it never clicks: the left side beeps first, then the right side, so the
//! channel order is heard too. Generated here, never music; the audio thread adds it to the pair (engine.rs `render`), and the
//! guide refuses to start one while a deck plays.

pub type Pair = [Option<u8>; 2];

/// Level of the tone (linear): -24 dBFS.
pub const LEVEL: f32 = 0.063_095_73;
/// Seconds one beep lasts, the gap between the two beeps, and the fade at each end of a beep.
const BEEP: f32 = 1.0;
const GAP: f32 = 0.4;
const FADE: f32 = 0.1;
/// The whole tone, seconds (a beep on the left, a gap, a beep on the right).
pub const SECONDS: f32 = 2.0 * BEEP + GAP;
/// Left beeps lower, right higher: two tones the ear tells apart.
const LEFT_HZ: f32 = 440.0;
const RIGHT_HZ: f32 = 660.0;

/// A tone running on one output pair.
#[derive(Clone, Copy, Debug)]
pub struct Tone {
    pub pair: Pair,
    pub pos: usize,
}

impl Tone {
    pub fn new(pair: Pair) -> Tone {
        Tone { pair, pos: 0 }
    }
    /// The frames the whole tone lasts at `sr`.
    pub fn frames(sr: f32) -> usize {
        (SECONDS * sr) as usize
    }
    pub fn done(&self, sr: f32) -> bool {
        self.pos >= Self::frames(sr)
    }
    /// The next frame (left, right), and move on.
    #[inline]
    pub fn next(&mut self, sr: f32) -> [f32; 2] {
        let v = sample(self.pos, sr);
        self.pos += 1;
        v
    }
}

/// The tone's frame number `pos` at sample rate `sr`.
pub fn sample(pos: usize, sr: f32) -> [f32; 2] {
    let t = pos as f32 / sr;
    let fade = |x: f32| -> f32 { (x / FADE).clamp(0.0, 1.0).min(((BEEP - x) / FADE).clamp(0.0, 1.0)) };
    if t < BEEP {
        let a = LEVEL * fade(t) * (2.0 * std::f32::consts::PI * LEFT_HZ * t).sin();
        [a, 0.0]
    } else if t >= BEEP + GAP && t < SECONDS {
        let x = t - BEEP - GAP;
        let a = LEVEL * fade(x) * (2.0 * std::f32::consts::PI * RIGHT_HZ * x).sin();
        [0.0, a]
    } else {
        [0.0, 0.0]
    }
}

/// The guide refuses to play a tone while a deck plays (it would be mixed into live music).
pub fn must_wait(any_deck_playing: bool) -> bool {
    any_deck_playing
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tone_is_quiet_short_and_goes_left_then_right_without_a_click() {
        let sr = 48000.0;
        let n = Tone::frames(sr);
        assert!(n as f32 / sr <= 3.0, "at most 3 seconds");
        let (mut peak_l, mut peak_r, mut last_l, mut first_r) = (0.0f32, 0.0f32, 0usize, usize::MAX);
        let mut t = Tone::new([Some(0), Some(1)]);
        let mut prev = [0.0f32; 2];
        let mut max_step = 0.0f32;
        for i in 0..n {
            let f = t.next(sr);
            peak_l = peak_l.max(f[0].abs());
            peak_r = peak_r.max(f[1].abs());
            if f[0].abs() > 1e-6 {
                last_l = i;
            }
            if f[1].abs() > 1e-6 && first_r == usize::MAX {
                first_r = i;
            }
            assert!(f[0] == 0.0 || f[1] == 0.0, "one side at a time");
            max_step = max_step.max((f[0] - prev[0]).abs()).max((f[1] - prev[1]).abs());
            prev = f;
        }
        assert!(t.done(sr));
        // -24 dBFS: 0.063 of full scale, and not a hair more
        assert!(peak_l <= LEVEL + 1e-6 && peak_l > 0.05 && peak_r <= LEVEL + 1e-6 && peak_r > 0.05, "{peak_l} {peak_r}");
        assert!(last_l < first_r, "the left beep ends before the right one starts");
        // the fades: the biggest jump between two frames is a fraction of the level (no click)
        assert!(max_step < LEVEL * 0.2, "no click: {max_step}");
        // it starts and ends in silence
        assert_eq!(sample(0, sr), [0.0, 0.0]);
        assert_eq!(sample(n, sr), [0.0, 0.0]);
    }

    #[test]
    fn it_waits_while_a_deck_plays() {
        assert!(must_wait(true));
        assert!(!must_wait(false));
    }
}
