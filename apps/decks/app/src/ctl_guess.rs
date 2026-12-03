//! HV-284 (1.2, controller roadmap phase 3): guess what KIND of control a controller's control is from the few messages it
//! sent while the user touched it once (a button, a switch, a knob or fader, a 14-bit knob, an endless encoder), so a
//! learned first mapping comes out with the right type and encoder mode without asking the user.
//!
//! Pure: messages in, a guess out. Nothing here talks to a device or changes a mapping by itself; `apply` writes the
//! guess into one mapping row. The rules are Harvesta's own, written from the facts in the planning repo
//! (`reference/research/hv284-first-mapping-facts-2026-11-30.md`); a guess that is not sure says `Unknown` and the row
//! keeps what the guided set-up gave it.

use crate::keyboard::{Assign, CtlType, Mode};
use crate::midi::{EncMode, MidiSrc, SrcKind};

/// What a touched control looks like.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Guess {
    /// Sends a value while pressed and 0 when released.
    Button,
    /// Sends only one value (maximum or minimum): a hard toggle, so Harvesta toggles on it.
    Switch,
    /// A plain absolute knob or fader (7 bits).
    Knob,
    /// A 14-bit knob or fader: the most significant byte's source (the least significant is the CC 32 above it).
    Knob14(MidiSrc),
    /// An endless encoder, and how it sends its turns.
    Encoder(EncMode),
    Unknown,
}

/// A pair of CCs this many messages each or more is taken for one 14-bit control (a sweep sends many; two stray CCs do not).
const MIN_PAIR_MESSAGES: usize = 8;

/// The kind of control that sent `msgs` (source and value of each message, in order, a note's release as value 0).
pub fn guess(msgs: &[(MidiSrc, u8)]) -> Guess {
    let mut srcs: Vec<MidiSrc> = Vec::new();
    for (s, _) in msgs {
        if !srcs.contains(s) {
            srcs.push(*s);
        }
    }
    match srcs.len() {
        0 => Guess::Unknown,
        1 => one_control(srcs[0], &msgs.iter().map(|m| m.1).collect::<Vec<_>>()),
        2 => {
            let count = |s: MidiSrc| msgs.iter().filter(|m| m.0 == s).count();
            let (a, b) = (srcs[0].min_num(srcs[1]), srcs[0].max_num(srcs[1]));
            let pair = a.kind == SrcKind::Cc && b.kind == SrcKind::Cc && a.ch == b.ch && a.num + 32 == b.num && a.num < 32;
            if pair && count(a) == count(b) && count(a) >= MIN_PAIR_MESSAGES { Guess::Knob14(a) } else { Guess::Unknown }
        }
        _ => Guess::Unknown,
    }
}

impl MidiSrc {
    fn min_num(self, o: MidiSrc) -> MidiSrc {
        if o.num < self.num { o } else { self }
    }
    fn max_num(self, o: MidiSrc) -> MidiSrc {
        if o.num < self.num { self } else { o }
    }
}

fn one_control(src: MidiSrc, vals: &[u8]) -> Guess {
    let mut distinct: Vec<u8> = vals.to_vec();
    distinct.sort_unstable();
    distinct.dedup();
    let count = |v: u8| vals.iter().filter(|x| **x == v).count();
    let (min_max_only, single) = (distinct.iter().all(|v| *v == 0 || *v == 127), distinct.len() == 1);
    if src.kind == SrcKind::PitchBend {
        return Guess::Knob;
    }
    if src.kind == SrcKind::Note {
        // a note: a press and a release is a button; a press alone (no release ever came) is a hard toggle
        return if single && min_max_only { Guess::Switch } else { Guess::Button };
    }
    if min_max_only {
        return if single { Guess::Switch } else { Guess::Button };
    }
    let biggest_jump = vals.windows(2).map(|w| (w[0] as i32 - w[1] as i32).unsigned_abs()).max().unwrap_or(0);
    let few = distinct.len() < 8;
    // two's complement ticks: +1 as 1, -1 as 127; never 0; big swings between messages
    if !distinct.contains(&0) && (biggest_jump >= 0x60 || (few && (count(1) > 1 || count(127) > 1))) {
        return Guess::Encoder(EncMode::E7F01);
    }
    // ticks around 64: forward above it, back below it, 64 itself never sent
    if few && !distinct.contains(&64) && count(65) > 1 && count(63) > 1 {
        return Guess::Encoder(EncMode::E3F41);
    }
    Guess::Knob
}

/// Writes the guess into a mapping row (the row's source `midi` is already the learned one). `Unknown` changes nothing.
pub fn apply(g: Guess, a: &mut Assign) {
    match g {
        Guess::Button => a.ctype = CtlType::Button,
        Guess::Switch => {
            a.ctype = CtlType::Button;
            a.mode = Mode::Toggle;
        }
        Guess::Knob => {
            a.ctype = CtlType::FaderKnob;
            a.bits14 = false;
        }
        Guess::Knob14(msb) => {
            a.ctype = CtlType::FaderKnob;
            a.midi = Some(msb);
            a.bits14 = true;
        }
        Guess::Encoder(m) => {
            a.ctype = CtlType::Encoder;
            a.enc = m;
        }
        Guess::Unknown => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keyboard::Ctl;

    fn cc(n: u8) -> MidiSrc {
        MidiSrc::cc(0, n)
    }
    fn feed(src: MidiSrc, vals: &[u8]) -> Vec<(MidiSrc, u8)> {
        vals.iter().map(|v| (src, *v)).collect()
    }

    #[test]
    fn a_note_with_a_release_is_a_button_and_a_note_with_no_release_is_a_switch() {
        assert_eq!(guess(&feed(MidiSrc::note(0, 5), &[127, 0])), Guess::Button);
        assert_eq!(guess(&feed(MidiSrc::note(0, 5), &[100, 0])), Guess::Button, "a velocity is still a button");
        assert_eq!(guess(&feed(MidiSrc::note(0, 5), &[127])), Guess::Switch);
        assert_eq!(guess(&feed(cc(9), &[127, 0, 127, 0])), Guess::Button, "a CC button");
        assert_eq!(guess(&feed(cc(9), &[0])), Guess::Switch);
    }

    #[test]
    fn a_sweep_of_one_cc_is_a_knob() {
        assert_eq!(guess(&feed(cc(7), &[0, 3, 9, 20, 41, 66, 90, 127])), Guess::Knob);
        // a knob that happens to start near the top is still a knob
        assert_eq!(guess(&feed(cc(7), &[120, 110, 90, 60, 30, 5])), Guess::Knob);
        assert_eq!(guess(&feed(MidiSrc { kind: SrcKind::PitchBend, ch: 0, num: 0 }, &[10, 50, 90])), Guess::Knob);
    }

    #[test]
    fn ticks_of_plus_one_and_minus_one_are_the_two_complement_encoder() {
        assert_eq!(guess(&feed(cc(6), &[1, 1, 1, 127, 127, 1])), Guess::Encoder(EncMode::E7F01));
        // a fast turn: several ticks in one message, big swings between messages
        assert_eq!(guess(&feed(cc(6), &[3, 2, 125, 126, 4])), Guess::Encoder(EncMode::E7F01));
    }

    #[test]
    fn ticks_around_64_are_the_other_encoder_mode_and_64_itself_rules_it_out() {
        assert_eq!(guess(&feed(cc(6), &[65, 65, 63, 63, 65, 63])), Guess::Encoder(EncMode::E3F41));
        assert_eq!(guess(&feed(cc(6), &[65, 64, 63, 64, 65, 63])), Guess::Knob, "a knob passing the middle");
    }

    #[test]
    fn two_ccs_32_apart_with_as_many_messages_each_are_one_14_bit_knob_msb_first() {
        let mut m = Vec::new();
        for i in 0..12u8 {
            m.push((cc(41), (i * 10) % 128)); // the LSB comes first in this capture, and moves fast
            m.push((cc(9), i * 10 / 2));
        }
        assert_eq!(guess(&m), Guess::Knob14(cc(9)));
        // not 32 apart, other channel, or too few messages: not guessed
        let other = |a: u8, b: u8, n: usize| -> Vec<(MidiSrc, u8)> { (0..n).flat_map(|i| [(cc(a), i as u8), (cc(b), i as u8)]).collect() };
        assert_eq!(guess(&other(9, 40, 12)), Guess::Unknown);
        assert_eq!(guess(&other(9, 41, 3)), Guess::Unknown);
        let mut ch2: Vec<_> = other(9, 41, 12);
        ch2.iter_mut().filter(|m| m.0.num == 41).for_each(|m| m.0.ch = 1);
        assert_eq!(guess(&ch2), Guess::Unknown);
    }

    #[test]
    fn nothing_or_many_controls_is_unknown() {
        assert_eq!(guess(&[]), Guess::Unknown);
        let three: Vec<_> = [1u8, 2, 3].iter().map(|n| (cc(*n), 5)).collect();
        assert_eq!(guess(&three), Guess::Unknown);
    }

    #[test]
    fn applying_a_guess_sets_the_rows_type_mode_and_14_bit_and_unknown_changes_nothing() {
        let mut a = Assign::new(Ctl::Volume);
        apply(Guess::Knob14(cc(9)), &mut a);
        assert_eq!((a.ctype, a.midi, a.bits14), (CtlType::FaderKnob, Some(cc(9)), true));
        apply(Guess::Knob, &mut a);
        assert!(!a.bits14, "a plain knob drops a 14-bit pairing");
        apply(Guess::Encoder(EncMode::E3F41), &mut a);
        assert_eq!((a.ctype, a.enc), (CtlType::Encoder, EncMode::E3F41));
        apply(Guess::Switch, &mut a);
        assert_eq!((a.ctype, a.mode), (CtlType::Button, Mode::Toggle));
        let before = (a.ctype, a.mode, a.enc, a.bits14);
        apply(Guess::Unknown, &mut a);
        assert_eq!(before, (a.ctype, a.mode, a.enc, a.bits14));
    }
}
