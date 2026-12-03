//! HV-284: ready-made mappings for the Hercules DJControl Inpulse 300 and 500, from Hercules' own "List of MIDI commands" (ts.hercules.com;
//! files kept out of git, sources and hashes in `C:\HvCapture\pioneer-docs\SOURCES-hv284.md`). Not tried on the hardware.
//! Both lists give the same numbers for what is mapped here: deck A on MIDI channel 2 and deck B on channel 3 (0x91 / 0x92), their pads on channels 7 and 8
//! (0x96 / 0x97), the mixer and browser on channel 1 (0xB0). Not mapped: SHIFT variants (the lists print them on channels 5 and 6 with typos, 300 vs 500),
//! the effect section, the pad modes after MODE 1, the 500's autoloop encoder.

use crate::controllers::*;
use crate::keyboard::{Ctl, Mapping, Target};
use crate::midi::{EncMode, MidiSrc};

fn hercules(name: &str, input: Option<&str>, output: Option<&str>) -> Mapping {
    let mut b = Builder::new(
        &format!("Hercules {name}"),
        "Ready-made. Built from Hercules' published MIDI command list, not tried on the hardware: check each control in Controller Manager's MIDI monitor / Learn",
        input,
        output,
    );
    for d in 0..2usize {
        let t = Target::Deck(d);
        let ch = 1 + d as u8;
        let pc = 6 + d as u8;
        let dk = format!("deck {}", ["A", "B"][d]);
        // buttons (notes): list rows PLAY 07, CUE 06, SYNC 05, JOG_TOUCH 08, LOOP_IN 09, LOOP_OUT 0A, PFL 0C, LOAD 0D
        b.button(Ctl::PlayPause, t, MidiSrc::note(ch, 0x07), &format!("{dk} PLAY"));
        b.button(Ctl::Cue, t, MidiSrc::note(ch, 0x06), &format!("{dk} CUE"));
        b.button(Ctl::Sync, t, MidiSrc::note(ch, 0x05), &format!("{dk} SYNC"));
        b.button(Ctl::JogTouch, t, MidiSrc::note(ch, 0x08), &format!("{dk} jog touch"));
        b.button(Ctl::LoopIn, t, MidiSrc::note(ch, 0x09), &format!("{dk} LOOP IN"));
        b.button(Ctl::LoopOut, t, MidiSrc::note(ch, 0x0A), &format!("{dk} LOOP OUT"));
        b.button(Ctl::MonitorCue, t, MidiSrc::note(ch, 0x0C), &format!("{dk} PFL (headphones cue)"));
        b.button(Ctl::LoadSelected, t, MidiSrc::note(ch, 0x0D), &format!("{dk} LOAD"));
        // jog: JOG 0x09 (not touched), JOG_SCRATCH 0x0A (touched or vinyl): relative, 01-3F clockwise, 7F-40 counterclockwise
        for (cc, what) in [(0x09, "JOG"), (0x0A, "JOG_SCRATCH")] {
            b.encoder(Ctl::JogTurn, t, MidiSrc::cc(ch, cc), EncMode::E7F01, &format!("{dk} {what}, relative"));
        }
        // analog (14-bit on the unit; the MSB is read): VOL 00, FILTER 01, LOW 02, MID 03, HIGH 04, GAIN 05, PITCH 08
        for (cc, ctl, what) in [
            (0x00, Ctl::Volume, "VOL"),
            (0x01, Ctl::Filter, "FILTER"),
            (0x02, Ctl::EqLow, "LOW"),
            (0x03, Ctl::EqMid, "MID"),
            (0x04, Ctl::EqHigh, "HIGH"),
            (0x05, Ctl::Gain, "GAIN"),
            (0x08, Ctl::Tempo, "PITCH (tempo), MSB only"),
        ] {
            b.fader(ctl, t, MidiSrc::cc(ch, cc), &format!("{dk} {what}"));
        }
        // pads, MODE 1 (hot cue, by the unit's own mode name): 0x00-0x07, SHIFT 0x08-0x0F on the same channel
        for k in 0..8u8 {
            let n = k + 1;
            b.button(Ctl::Hotcue(k), t, MidiSrc::note(pc, k), &format!("{dk} pad {n} (MODE 1): hot cue {n}"));
            b.button(Ctl::DeleteHotcue(k), t, MidiSrc::note(pc, 8 + k), &format!("{dk} SHIFT + pad {n} (MODE 1): delete hot cue {n}"));
        }
        // LEDs: the list's output column echoes the button's own note
        b.led(Ctl::PlayPause, t, MidiSrc::note(ch, 0x07), &format!("{dk} PLAY LED"));
        b.led(Ctl::Cue, t, MidiSrc::note(ch, 0x06), &format!("{dk} CUE LED"));
        b.led(Ctl::Sync, t, MidiSrc::note(ch, 0x05), &format!("{dk} SYNC LED"));
        b.led(Ctl::MonitorCue, t, MidiSrc::note(ch, 0x0C), &format!("{dk} PFL LED"));
    }
    // global (channel 1): XFADER B0 00, BROWSE_ENC B0 01, VOL_MASTER B0 03, VOL_HDP B0 04
    b.fader(Ctl::Crossfader, Target::Global, MidiSrc::cc(0, 0x00), "XFADER");
    b.encoder(Ctl::ListSelect, Target::Global, MidiSrc::cc(0, 0x01), EncMode::E7F01, "BROWSE encoder");
    b.fader(Ctl::MasterVolume, Target::Global, MidiSrc::cc(0, 0x03), "VOL_MASTER");
    b.fader(Ctl::MonitorVolume, Target::Global, MidiSrc::cc(0, 0x04), "VOL_HDP (headphones level)");
    b.done()
}

pub fn inpulse_300(input: Option<&str>, output: Option<&str>) -> Mapping {
    hercules("DJControl Inpulse 300", input, output)
}

pub fn inpulse_500(input: Option<&str>, output: Option<&str>) -> Mapping {
    hercules("DJControl Inpulse 500", input, output)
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

    /// Rows of Hercules' "List of MIDI commands": PLAY_A 91 07, PLAY_B 92 07, LOOP_IN 91 09, VOL_B B2 00, XFADER B0 00, P1_A (MODE1) 96 00, P1_B (MODE1) 97 00,
    /// SH + P1_B (MODE1) 97 08, JOG_SCRATCH_A B1 0A (01 clockwise).
    #[test]
    fn the_inpulses_follow_their_command_list() {
        for mut m in [inpulse_300(None, None), inpulse_500(None, None)] {
            let f = |m: &mut Mapping, s: MidiSrc, v: u8| m.dispatch_midi("unit", s, v, 0);
            assert_eq!(f(&mut m, MidiSrc::note(1, 0x07), 0x7F), vec![Effect::Toggle(Ctl::PlayPause, Some(0))]);
            assert_eq!(f(&mut m, MidiSrc::note(2, 0x07), 0x7F), vec![Effect::Toggle(Ctl::PlayPause, Some(1))]);
            assert!(fires(&f(&mut m, MidiSrc::note(1, 0x09), 0x7F), Ctl::LoopIn, Some(0)));
            assert_eq!(f(&mut m, MidiSrc::cc(2, 0x00), 0x40), vec![Effect::Value(Ctl::Volume, Some(1), 64.0 / 127.0)]);
            assert_eq!(f(&mut m, MidiSrc::cc(0, 0x00), 0x40), vec![Effect::Value(Ctl::Crossfader, None, 64.0 / 127.0)]);
            assert!(fires(&f(&mut m, MidiSrc::note(6, 0x00), 0x7F), Ctl::Hotcue(0), Some(0)));
            assert!(fires(&f(&mut m, MidiSrc::note(7, 0x00), 0x7F), Ctl::Hotcue(0), Some(1)));
            assert!(fires(&f(&mut m, MidiSrc::note(7, 0x08), 0x7F), Ctl::DeleteHotcue(0), Some(1)));
            assert!(!f(&mut m, MidiSrc::cc(1, 0x0A), 0x01).is_empty(), "scratch");
            once_on_press(&mut m, MidiSrc::note(1, 0x09), Ctl::LoopIn, Some(0));
            once_on_press(&mut m, MidiSrc::note(1, 0x0A), Ctl::LoopOut, Some(0));
            once_on_press(&mut m, MidiSrc::note(1, 0x0D), Ctl::LoadSelected, Some(0));
            once_on_press(&mut m, MidiSrc::note(7, 0x08), Ctl::DeleteHotcue(0), Some(1));
            let back = crate::keyboard::Mapping::parse_all(&m.to_text());
            assert_eq!(back[0].rows.len(), m.rows.len());
        }
    }
}
