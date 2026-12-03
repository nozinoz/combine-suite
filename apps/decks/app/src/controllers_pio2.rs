//! HV-284: more ready-made Pioneer DJ mappings, from the maker's own MIDI message lists (AlphaTheta host, files kept out of git, sources and
//! hashes in `C:\HvCapture\pioneer-docs\SOURCES-hv284.md`). Not tried on the hardware. The deck, mixer, browser and jog numbers are the DDJ-400
//! family's (`controllers::pioneer`); what differs per model (loops, pads, effects) is replaced here from the model's own list.

use crate::controllers::*;
use crate::keyboard::{Assign, Ctl, Mapping, Mode, Target};
use crate::midi::MidiSrc;

/// The rows of `pioneer()` that a model replaces: loops, pads, effects, the headphone mix and every LOAD after the first two.
fn replaced(a: &Assign) -> bool {
    matches!(
        a.ctl,
        Ctl::LoopIn | Ctl::LoopOut | Ctl::LoopActive | Ctl::LoopSize | Ctl::LoopSet | Ctl::LoopHalve | Ctl::LoopDouble | Ctl::LoopInside
            | Ctl::Hotcue(_) | Ctl::DeleteHotcue(_) | Ctl::BeatJumpBack | Ctl::BeatJumpFwd
            | Ctl::FxSelectNext(_) | Ctl::FxKnobDown(_) | Ctl::FxKnobUp(_) | Ctl::FxDryWet | Ctl::FxOn | Ctl::MonitorMix
    ) || (a.ctl == Ctl::LoadSelected && matches!(a.target, Target::Deck(d) if d >= 2))
}

/// The common part of the DDJ-SB3 and DDJ-REV1 lists: both put AUTO LOOP at 0x14, LOOP 1/2X at 0x12 and LOOP 2X at 0x13, HOT CUE pads at 0x00-0x07
/// and BEAT JUMP pads at 0x40-0x47 (the other pad modes, ROLL 0x50 and so on, are not mapped), and the platter's SHIFT search on CC 0x1F (the
/// DDJ-400 family's 0x29 is not in these lists). `pad_ch(d, shift)`: the MIDI channel of deck `d`'s pads.
fn build(name: &str, decks: usize, pad_ch: fn(usize, bool) -> u8, fx_slots: bool, input: Option<&str>, output: Option<&str>) -> Mapping {
    let base = Pioneer { name: "", decks, beat: (0x06, 0x07), shift_out: 0x77, flx6: true };
    let mut m = pioneer(base, input, output);
    m.name = format!("Pioneer DJ {name}");
    m.comment = "Ready-made. Built from Pioneer's published MIDI message list, not tried on the hardware: check each control in Controller Manager's MIDI monitor / Learn".into();
    m.rows.retain(|a| !replaced(a) && !(a.ctl == Ctl::JogTurn && a.midi.is_some_and(|s| s.num == 0x29)) && !(!fx_slots && matches!(a.ctl, Ctl::FxButton(_) | Ctl::FxKnob(_))));
    let mut b = Builder::new("", "", None, None);
    for d in 0..decks {
        let t = Target::Deck(d);
        let ch = d as u8;
        let (pc, sc) = (pad_ch(d, false), pad_ch(d, true));
        let dk = format!("deck {}", d + 1);
        let r = b.encoder(Ctl::JogTurn, t, MidiSrc::cc(ch, 0x1F), crate::midi::EncMode::E3F41, &format!("{dk} SHIFT + jog platter: fast search (x20)"));
        r.sens = 2000.0;
        b.button(Ctl::LoopHalve, t, MidiSrc::note(ch, 0x12), &format!("{dk} LOOP 1/2X"));
        b.button(Ctl::LoopDouble, t, MidiSrc::note(ch, 0x13), &format!("{dk} LOOP 2X"));
        let r = b.button(Ctl::LoopSize, t, MidiSrc::note(ch, 0x14), &format!("{dk} AUTO LOOP: 4-beat loop"));
        r.mode = Mode::Direct;
        r.value = loop_size_value(4.0);
        b.button(Ctl::LoopSet, t, MidiSrc::note(ch, 0x14), &format!("{dk} AUTO LOOP: loop on"));
        b.led(Ctl::LoopInside, t, MidiSrc::note(ch, 0x14), &format!("{dk} AUTO LOOP LED: in an active loop"));
        for k in 0..8u8 {
            let n = k + 1;
            b.button(Ctl::Hotcue(k), t, MidiSrc::note(pc, k), &format!("{dk} pad {n} (HOT CUE): hot cue {n}"));
            if sc != pc {
                b.button(Ctl::DeleteHotcue(k), t, MidiSrc::note(sc, k), &format!("{dk} SHIFT + pad {n} (HOT CUE): delete hot cue {n}"));
            }
            b.led(Ctl::Hotcue(k), t, MidiSrc::note(pc, k), &format!("{dk} pad {n} LED (HOT CUE): a hot cue is set"));
            let (jump, ctl) = if k < 4 { (PAD_JUMPS[k as usize], Ctl::BeatJumpBack) } else { (PAD_JUMPS[k as usize - 4], Ctl::BeatJumpFwd) };
            let jp = MidiSrc::note(pc, 0x40 + k);
            let r = b.button(Ctl::LoopSize, t, jp, &format!("{dk} pad {n} (BEAT JUMP): size {jump} (also the loop size)"));
            r.mode = Mode::Direct;
            r.value = loop_size_value(jump);
            b.button(ctl, t, jp, &format!("{dk} pad {n} (BEAT JUMP): jump {} {jump} beats (the list prints no distances: as on the DDJ-400 family)", if k < 4 { "back" } else { "forward" }));
        }
    }
    m.rows.extend(b.done().rows);
    m
}

/// DDJ-SB3 ("List of MIDI messages ver. 1.00"): decks 1-4 on channels 1-4 (the DECK switch picks 1/2 or 3/4), the pads of deck n on channel 7 + n,
/// SHIFT adds 8 to a pad's note (not used). Not mapped: its effect section (the list prints FX1 and FX2 notes on a channel "5/6").
pub fn ddj_sb3(input: Option<&str>, output: Option<&str>) -> Mapping {
    build("DDJ-SB3", 4, |d, _| 7 + d as u8, false, input, output)
}

/// DDJ-REV1 ("List of MIDI messages", E1): decks 1-4 on channels 1-4, the pads of deck n on channels 8 / 10 / 12 / 14 (SHIFT: the next channel, same
/// note), two effect units with three slots each on channels 5 and 6 (slot ON 0x47-0x49, LEVEL/DEPTH CC 0x02 / 0x04 / 0x06).
pub fn ddj_rev1(input: Option<&str>, output: Option<&str>) -> Mapping {
    build("DDJ-REV1", 4, pio_pad_ch, true, input, output)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keyboard::Effect;

    /// A one-shot command fires exactly once on the press edge (value 0x7F), nothing on the release (value 0), and again on the next press: not a toggle, not a
    /// hold. Traktor 4.4.1 manual (reference/manuals/Traktor-Pro-4-Manual-English.txt): 5927 Load Selected, 6006 Loop In/Set Cue, 6008 Loop Out, 6441 Delete Hotcue
    /// are listed as In commands; 5611-5631 give the button interaction modes, where the one-shot ones act when the button goes down.
    fn once_on_press(m: &mut Mapping, src: MidiSrc, ctl: Ctl, deck: Option<usize>) {
        m.dispatch_midi("unit", src, 0x00, 0); // let go of a button an earlier check left down
        assert!(fires(&m.dispatch_midi("unit", src, 0x7F, 0), ctl, deck), "{ctl:?} fires on the press");
        assert!(m.dispatch_midi("unit", src, 0x00, 0).is_empty(), "{ctl:?} does nothing on the release");
        assert!(fires(&m.dispatch_midi("unit", src, 0x7F, 0), ctl, deck), "{ctl:?} fires again on the next press (not a toggle)");
        m.dispatch_midi("unit", src, 0x00, 0);
    }

    /// Whether the effects are the command `ctl` on `deck`, as a button press that acts (Press or Trigger). The Traktor 4.4.1 manual (Assignable MIDI Controls,
    /// Deck Common and Track Deck tables) lists these commands as In/Out buttons and names no finer press kind; Harvesta's own Press / Trigger split is not a source.
    fn fires(e: &[Effect], ctl: Ctl, deck: Option<usize>) -> bool {
        e.len() == 1 && matches!(e[0], Effect::Press(c, d) | Effect::Trigger(c, d) if c == ctl && d == deck)
    }

    fn feed(m: &mut Mapping, src: MidiSrc, v: u8) -> Vec<Effect> {
        m.dispatch_midi("unit", src, v, 0)
    }

    /// The rows both lists share. Source rows: "1.DECK" PLAY/PAUSE 9n 0B; 1/2X 9n 12; 2X 9n 13; AUTO LOOP 9n 14; "MIXER" CROSSFADER B6 1F.
    fn shared(m: &mut Mapping) {
        assert_eq!(feed(m, MidiSrc::note(3, 0x0B), 0x7F), vec![Effect::Toggle(Ctl::PlayPause, Some(3))]);
        assert!(fires(&feed(m, MidiSrc::note(1, 0x12), 0x7F), Ctl::LoopHalve, Some(1)));
        assert!(fires(&feed(m, MidiSrc::note(1, 0x13), 0x7F), Ctl::LoopDouble, Some(1)));
        assert!(!feed(m, MidiSrc::note(2, 0x14), 0x7F).is_empty(), "AUTO LOOP");
        assert_eq!(feed(m, MidiSrc::cc(6, 0x1F), 0x40), vec![Effect::Value(Ctl::Crossfader, None, 64.0 / 127.0)]);
        // the DDJ-400 family's LOOP IN / OUT, its SHIFT + platter 0x29 and its beat loop pads are not on these units
        assert!(feed(m, MidiSrc::note(0, 0x10), 0x7F).is_empty());
        assert!(feed(m, MidiSrc::cc(0, 0x29), 0x41).is_empty());
        // the file reads back
        once_on_press(m, MidiSrc::note(1, 0x12), Ctl::LoopHalve, Some(1));
        once_on_press(m, MidiSrc::note(1, 0x13), Ctl::LoopDouble, Some(1));
        // BROWSER LOAD R = channel 7 note 0x47 (deck 2), as in both lists
        once_on_press(m, MidiSrc::note(6, 0x47), Ctl::LoadSelected, Some(1));
        let back = crate::keyboard::Mapping::parse_all(&m.to_text());
        assert_eq!(back[0].rows.len(), m.rows.len());
    }

    /// DDJ-SB3 list: 5.PERFORMANCE PADS, HOT CUE pad 1 = 9p 00 and BEAT JUMP pad 5 = 9p 44, p = 8 + deck - 1; SHIFT adds 8 (not mapped).
    #[test]
    fn the_sb3_follows_its_message_list() {
        let mut m = ddj_sb3(None, None);
        shared(&mut m);
        assert!(fires(&feed(&mut m, MidiSrc::note(8, 0x00), 0x7F), Ctl::Hotcue(0), Some(1)));
        assert!(!feed(&mut m, MidiSrc::note(7, 0x44), 0x7F).is_empty());
        assert!(feed(&mut m, MidiSrc::note(7, 0x08), 0x7F).is_empty(), "SHIFT + pad is not mapped");
    }

    /// DDJ-REV1 list: PAD HOT CUE pad 1 = note 00 on channel 8/10/12/14, SHIFT on 9/11/13/15; EFFECT FX 1 SLOT 1 ON = 5 NOTE 0x47, FX 2 SLOT 1 ON = 6 NOTE 0x47,
    /// FX 1 SLOT 1 LEVEL/DEPTH = 5 CC 2.
    #[test]
    fn the_rev1_follows_its_message_list() {
        let mut m = ddj_rev1(None, None);
        shared(&mut m);
        assert!(fires(&feed(&mut m, MidiSrc::note(9, 0x00), 0x7F), Ctl::Hotcue(0), Some(1)));
        once_on_press(&mut m, MidiSrc::note(10, 0x00), Ctl::DeleteHotcue(0), Some(1)); // SHIFT + pad 1 of deck 2
        assert!(!feed(&mut m, MidiSrc::note(4, 0x47), 0x7F).is_empty() && !feed(&mut m, MidiSrc::note(5, 0x47), 0x7F).is_empty());
        assert!(!feed(&mut m, MidiSrc::cc(4, 0x02), 0x40).is_empty());
    }
}
