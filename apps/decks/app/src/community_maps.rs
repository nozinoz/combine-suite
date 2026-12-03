//! HV-284 (1.2): first mappings for three controllers from the COMMUNITY mapping for Mixxx, facts only (HV-284, Strategy's
//! option b). Harvesta's own rows, written from the numbers in Mixxx's published `*.midi.xml` for each model (version and
//! rows in `reference/research/hv284-community-maps-2026-12-01.md` in the planning repo); no code or file is copied, and
//! rows whose behaviour lives in Mixxx's scripts are left out unless the script states the plain number (noted per row).
//!
//! Each mapping says what it is in its comment ("Community mapping (Mixxx), not checked on hardware"), which
//! `first_mapping::source_of` reads: it is never shown as official or verified. "Set up by learning" stays available to
//! correct it. Covers only the core controls (transport, mixer, loops, crossfader, headphone): the rest is learned.

use crate::controllers::Builder;
use crate::keyboard::{Ctl, Mapping, Target};
use crate::midi::{MidiSrc, SrcKind};

/// The start of every community mapping's comment (`first_mapping::source_of` reads it).
pub const COMMUNITY: &str = "Community mapping (Mixxx), not checked on hardware";

fn start(name: &str, what: &str, input: Option<&str>, output: Option<&str>) -> Builder {
    Builder::new(name, &format!("{COMMUNITY}. {what}. Check each control with the MIDI monitor, or set it up by learning"), input, output)
}

/// Denon DJ MC7000 (Mixxx `Denon-MC7000.midi.xml`): two decks of the four, plain rows only.
pub fn denon_mc7000(input: Option<&str>, output: Option<&str>) -> Mapping {
    let mut b = start("Denon DJ MC7000", "Core controls for decks 1 and 2 from the Mixxx mapping's plain rows", input, output);
    for d in 0..2u8 {
        let (t, ch, pad) = (Target::Deck(d as usize), d, 4 + d);
        b.button(Ctl::PlayPause, t, MidiSrc::note(ch, 0x00), "Play (a Mixxx script row: the number is stated in its script)");
        b.button(Ctl::Cue, t, MidiSrc::note(ch, 0x01), "Cue");
        b.button(Ctl::Sync, t, MidiSrc::note(ch, 0x02), "Sync");
        b.button(Ctl::MonitorCue, t, MidiSrc::note(ch, 0x1B), "PFL / headphone cue");
        b.button(Ctl::KeyLock, t, MidiSrc::note(ch, 0x0D), "Key lock");
        b.button(Ctl::LoopHalve, t, MidiSrc::note(pad, 0x34), "Loop 1/2 (pad channel)");
        b.button(Ctl::LoopDouble, t, MidiSrc::note(pad, 0x35), "Loop x2 (pad channel)");
        b.fader(Ctl::Gain, t, MidiSrc::cc(ch, 0x16), "Gain");
        b.fader(Ctl::EqHigh, t, MidiSrc::cc(ch, 0x17), "EQ high");
        b.fader(Ctl::EqMid, t, MidiSrc::cc(ch, 0x18), "EQ mid");
        b.fader(Ctl::EqLow, t, MidiSrc::cc(ch, 0x19), "EQ low");
        b.fader(Ctl::Filter, t, MidiSrc::cc(ch, 0x1A), "Filter");
        b.fader(Ctl::Volume, t, MidiSrc::cc(ch, 0x1C), "Channel fader");
    }
    b.fader(Ctl::Crossfader, Target::Global, MidiSrc::cc(15, 0x08), "Crossfader (channel 16)");
    b.done()
}

/// Reloop Beatmix 2/4 MK2 (Mixxx `Reloop-Beatmix-2-4-MK2.midi.xml`): decks 1 and 2 (channels 2 and 3 on the wire).
pub fn reloop_beatmix_4_mk2(input: Option<&str>, output: Option<&str>) -> Mapping {
    let mut b = start("Reloop Beatmix 4 MK2", "Core controls for decks 1 and 2 from the Mixxx mapping", input, output);
    for d in 0..2u8 {
        let (t, ch) = (Target::Deck(d as usize), 1 + d);
        b.button(Ctl::Sync, t, MidiSrc::note(ch, 0x21), "Sync");
        b.button(Ctl::Cup, t, MidiSrc::note(ch, 0x22), "Cue and play");
        b.button(Ctl::Cue, t, MidiSrc::note(ch, 0x23), "Cue");
        b.button(Ctl::PlayPause, t, MidiSrc::note(ch, 0x24), "Play");
        b.button(Ctl::Hotcue(0), t, MidiSrc::note(ch, 0x00), "Hot cue 1");
        b.button(Ctl::LoopHalve, t, MidiSrc::note(ch, 0x0D), "Loop 1/2");
        b.button(Ctl::LoopDouble, t, MidiSrc::note(ch, 0x0E), "Loop x2");
        b.button(Ctl::MonitorCue, t, MidiSrc::note(ch, 0x52), "PFL / headphone cue");
        b.fader(Ctl::Gain, t, MidiSrc::cc(ch, 0x10), "Gain");
        b.fader(Ctl::EqHigh, t, MidiSrc::cc(ch, 0x11), "EQ high");
        b.fader(Ctl::EqMid, t, MidiSrc::cc(ch, 0x12), "EQ mid");
        b.fader(Ctl::EqLow, t, MidiSrc::cc(ch, 0x13), "EQ low");
        b.fader(Ctl::Volume, t, MidiSrc::cc(ch, 0x14), "Channel fader");
    }
    b.fader(Ctl::Crossfader, Target::Global, MidiSrc::cc(5, 0x2F), "Crossfader (channel 6)");
    b.fader(Ctl::MasterVolume, Target::Global, MidiSrc::cc(5, 0x00), "Master volume (channel 6)");
    b.fader(Ctl::MonitorMix, Target::Global, MidiSrc::cc(5, 0x02), "Headphone mix (channel 6)");
    b.done()
}

/// Behringer CMD Studio 4a (Mixxx `Behringer CMDStudio4a.midi.xml`): decks A and B (its other two are channels 3 and 4).
pub fn behringer_cmd_studio_4a(input: Option<&str>, output: Option<&str>) -> Mapping {
    let mut b = start("Behringer CMD Studio 4a", "Core controls for decks A and B from the Mixxx mapping; its play button is a script row", input, output);
    for d in 0..2usize {
        let (t, ch) = (Target::Deck(d), d as u8);
        let n = |a: u8, b2: u8| MidiSrc::note(ch, [a, b2][d]);
        let c = |a: u8, b2: u8| MidiSrc::cc(ch, [a, b2][d]);
        b.button(Ctl::PlayPause, t, n(0x2C, 0x4C), "Play (a Mixxx script row: the number is in its XML)");
        b.button(Ctl::Sync, t, n(0x2D, 0x4D), "Sync");
        b.button(Ctl::KeyLock, t, n(0x1B, 0x3B), "Key lock");
        b.button(Ctl::LoadSelected, t, MidiSrc::note(ch, 0x50 + d as u8), "Load");
        b.button(Ctl::MonitorCue, t, n(0x6A, 0x6B), "PFL / headphone cue");
        b.fader(Ctl::Gain, t, c(0x10, 0x30), "Gain");
        b.fader(Ctl::Filter, t, c(0x13, 0x33), "Filter");
        b.fader(Ctl::EqHigh, t, c(0x60, 0x63), "EQ high");
        b.fader(Ctl::EqMid, t, c(0x61, 0x64), "EQ mid");
        b.fader(Ctl::EqLow, t, c(0x62, 0x65), "EQ low");
        b.fader(Ctl::Volume, t, c(0x70, 0x71), "Channel fader");
        b.fader(Ctl::Tempo, t, MidiSrc { kind: SrcKind::PitchBend, ch, num: 0 }, "Pitch fader (pitch bend message). Direction unconfirmed: tick Invert if it runs backwards");
    }
    b.fader(Ctl::Crossfader, Target::Global, MidiSrc::cc(0, 0x72), "Crossfader");
    b.fader(Ctl::MonitorMix, Target::Global, MidiSrc::cc(0, 0x7A), "Headphone mix");
    b.fader(Ctl::MonitorVolume, Target::Global, MidiSrc::cc(0, 0x7B), "Headphone volume");
    b.done()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::first_mapping::{source_of, Source};

    #[test]
    fn each_community_mapping_says_so_and_has_its_core_rows_on_its_own_ports() {
        let mc = denon_mc7000(Some("MC7000"), Some("MC7000"));
        let bm = reloop_beatmix_4_mk2(None, None);
        let cmd = behringer_cmd_studio_4a(None, None);
        for (m, rows) in [(&mc, 26 + 1), (&bm, 26 + 3), (&cmd, 24 + 3)] {
            assert_eq!(source_of(m), Some(Source::Community), "{}", m.name);
            assert!(m.comment.starts_with(COMMUNITY), "never official or verified");
            assert_eq!(m.rows.len(), rows, "{}", m.name);
        }
        // a few numbers straight from the three Mixxx files
        let find = |m: &Mapping, ctl: Ctl, d: usize| m.rows.iter().find(|r| r.ctl == ctl && r.target == Target::Deck(d)).and_then(|r| r.midi).unwrap();
        assert_eq!(find(&mc, Ctl::Volume, 1), MidiSrc::cc(1, 0x1C));
        assert_eq!(find(&bm, Ctl::PlayPause, 0), MidiSrc::note(1, 0x24));
        assert_eq!(find(&bm, Ctl::EqLow, 1), MidiSrc::cc(2, 0x13));
        assert_eq!(find(&cmd, Ctl::PlayPause, 1), MidiSrc::note(1, 0x4C));
        assert_eq!(find(&cmd, Ctl::EqHigh, 1), MidiSrc::cc(1, 0x63));
    }

    #[test]
    fn the_three_models_are_found_by_their_port_names_and_the_uncovered_ones_are_not() {
        for (port, name) in [("MC7000", "MC7000"), ("Reloop Beatmix 4 MK2", "Beatmix 4 MK2"), ("CMD STUDIO 4a", "CMD Studio 4a")] {
            let m = crate::first_mapping::from_library(port, Some(port)).unwrap_or_else(|| panic!("{port}"));
            assert_eq!(source_of(&m), Some(Source::Community));
            assert!(m.name.contains(name), "{}", m.name);
        }
        for port in ["Reloop Mixon 4", "Denon DJ Prime GO", "Akai AMX", "Rane Performer"] {
            assert!(crate::first_mapping::from_library(port, Some(port)).is_none(), "{port}: learning only");
        }
    }
}
