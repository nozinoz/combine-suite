//! HV-284: a ready-made mapping for the Roland DJ-505. Roland publishes no MIDI implementation for it (searched 1 Dec 2026), so the numbers are FACTS read
//! from the Mixxx project's published mapping (`Roland_DJ-505.midi.xml`, no code taken; file hashes in `C:\HvCapture\pioneer-docs\SOURCES-hv284.md`). Not
//! tried on the hardware. Decks 1-4 on channels 1-4 (status 0x90-0x93), their pads and loop buttons on channels 5-8, the library, loads and crossfader on
//! channel 16. Not mapped: the effect units, the TR-S drum machine and sampler, the pad modes after hot cue (the unit's pad notes are the same in every mode).

use crate::controllers::*;
use crate::keyboard::{Ctl, Mapping, Target};
use crate::midi::{EncMode, MidiSrc};

pub fn dj_505(input: Option<&str>, output: Option<&str>) -> Mapping {
    let mut b = Builder::new(
        "Roland DJ-505",
        "Ready-made, from community mapping (Mixxx), not checked on hardware (Roland publishes no MIDI list): check each control in Controller Manager's MIDI monitor / Learn",
        input,
        output,
    );
    for d in 0..4usize {
        let t = Target::Deck(d);
        let ch = d as u8;
        let pc = 4 + d as u8;
        let dk = format!("deck {}", d + 1);
        b.button(Ctl::PlayPause, t, MidiSrc::note(ch, 0x00), &format!("{dk} PLAY/PAUSE"));
        b.button(Ctl::Cue, t, MidiSrc::note(ch, 0x01), &format!("{dk} CUE"));
        b.button(Ctl::Sync, t, MidiSrc::note(ch, 0x02), &format!("{dk} SYNC"));
        b.button(Ctl::JogTouch, t, MidiSrc::note(ch, 0x06), &format!("{dk} jog wheel touch"));
        b.encoder(Ctl::JogTurn, t, MidiSrc::cc(ch, 0x06), EncMode::E3F41, &format!("{dk} jog wheel turn, relative (0x40 = still)"));
        b.button(Ctl::MonitorCue, t, MidiSrc::note(ch, 0x1B), &format!("{dk} CUE/PFL"));
        for (cc, ctl, what) in [
            (0x09, Ctl::Tempo, "TEMPO FADER, MSB only"),
            (0x16, Ctl::Gain, "TRIM"),
            (0x17, Ctl::EqHigh, "EQ HI"),
            (0x18, Ctl::EqMid, "EQ MID"),
            (0x19, Ctl::EqLow, "EQ LOW"),
            (0x1A, Ctl::Filter, "FILTER"),
            (0x1C, Ctl::Volume, "VOLUME, MSB only"),
        ] {
            b.fader(ctl, t, MidiSrc::cc(ch, cc), &format!("{dk} {what}"));
        }
        b.button(Ctl::LoopHalve, t, MidiSrc::note(pc, 0x34), &format!("{dk} LOOP 1/2X"));
        b.button(Ctl::LoopDouble, t, MidiSrc::note(pc, 0x35), &format!("{dk} LOOP 2X"));
        b.button(Ctl::LoopIn, t, MidiSrc::note(pc, 0x38), &format!("{dk} LOOP IN"));
        b.button(Ctl::LoopOut, t, MidiSrc::note(pc, 0x39), &format!("{dk} LOOP OUT"));
        b.button(Ctl::LoopActive, t, MidiSrc::note(pc, 0x33), &format!("{dk} RELOOP/EXIT"));
        for k in 0..8u8 {
            let n = k + 1;
            b.button(Ctl::Hotcue(k), t, MidiSrc::note(pc, 0x14 + k), &format!("{dk} pad {n}: hot cue {n} (whatever the pad mode)"));
            b.button(Ctl::DeleteHotcue(k), t, MidiSrc::note(pc, 0x1C + k), &format!("{dk} SHIFT + pad {n}: delete hot cue {n}"));
        }
        b.led(Ctl::PlayPause, t, MidiSrc::note(ch, 0x00), &format!("{dk} PLAY LED"));
        b.led(Ctl::Cue, t, MidiSrc::note(ch, 0x01), &format!("{dk} CUE LED"));
        b.led(Ctl::MonitorCue, t, MidiSrc::note(ch, 0x1B), &format!("{dk} PFL LED"));
    }
    // channel 16: LOAD 0x02-0x05 (decks 1-4), BROWSER KNOB CC 0x00, CROSS FADER CC 0x08 (MSB)
    for d in 0..4u8 {
        b.button(Ctl::LoadSelected, Target::Deck(d as usize), MidiSrc::note(15, 0x02 + d), &format!("LOAD deck {}", d + 1));
    }
    b.encoder(Ctl::ListSelect, Target::Global, MidiSrc::cc(15, 0x00), EncMode::E3F41, "BROWSER KNOB turn");
    b.fader(Ctl::Crossfader, Target::Global, MidiSrc::cc(15, 0x08), "CROSS FADER, MSB only");
    b.done()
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

    /// Rows of the Mixxx mapping: DECK 2 PLAY/PAUSE 0x91 0x00, DECK 2 EQ HI 0xB1 0x17, DECK 3 PAD 1 0x96 0x14 (shifted 0x1C), DECK 1 LOOP IN 0x94 0x38,
    /// DECK 4 LOAD 0x9F 0x05, CROSS FADER 0xBF 0x08.
    #[test]
    fn the_dj_505_follows_the_published_mapping() {
        let mut m = dj_505(None, None);
        let f = |m: &mut Mapping, s: MidiSrc, v: u8| m.dispatch_midi("unit", s, v, 0);
        assert_eq!(f(&mut m, MidiSrc::note(1, 0x00), 0x7F), vec![Effect::Toggle(Ctl::PlayPause, Some(1))]);
        assert_eq!(f(&mut m, MidiSrc::cc(1, 0x17), 0x40), vec![Effect::Value(Ctl::EqHigh, Some(1), 64.0 / 127.0)]);
        assert!(fires(&f(&mut m, MidiSrc::note(6, 0x14), 0x7F), Ctl::Hotcue(0), Some(2)));
        assert!(fires(&f(&mut m, MidiSrc::note(6, 0x1C), 0x7F), Ctl::DeleteHotcue(0), Some(2)));
        assert!(fires(&f(&mut m, MidiSrc::note(4, 0x38), 0x7F), Ctl::LoopIn, Some(0)));
        assert!(fires(&f(&mut m, MidiSrc::note(15, 0x05), 0x7F), Ctl::LoadSelected, Some(3)));
        assert_eq!(f(&mut m, MidiSrc::cc(15, 0x08), 0x40), vec![Effect::Value(Ctl::Crossfader, None, 64.0 / 127.0)]);
        once_on_press(&mut m, MidiSrc::note(4, 0x38), Ctl::LoopIn, Some(0));
        once_on_press(&mut m, MidiSrc::note(4, 0x39), Ctl::LoopOut, Some(0));
        once_on_press(&mut m, MidiSrc::note(15, 0x05), Ctl::LoadSelected, Some(3));
        once_on_press(&mut m, MidiSrc::note(6, 0x1C), Ctl::DeleteHotcue(0), Some(2));
        let back = crate::keyboard::Mapping::parse_all(&m.to_text());
        assert_eq!(back[0].rows.len(), m.rows.len());
    }
}
