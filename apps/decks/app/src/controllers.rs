//! Ready-made MIDI controller mappings (HV-083 Numark Mixtrack Pro FX, HV-091 (a) Pioneer DJ
//! DDJ-400 / DDJ-FLX4 / DDJ-FLX6) and the jog-wheel arithmetic they need.
//!
//! The mappings are ordinary Generic MIDI mappings (`keyboard::Mapping`), built here from the
//! makers' published MIDI facts (numbers only; no other program's mapping code or files). None
//! has been tried on the hardware: the user owns none of these units. Every mapping says so in
//! its comment, and rows whose numbers are less certain say UNCONFIRMED.
//!
//! Facts and sources: `reference/mappings/` (the Pioneer PDFs themselves stay outside the repo,
//! in `C:\HvCapture\pioneer-docs`).

use crate::engine::LOOP_SIZES;
use crate::keyboard::{Assign, Ctl, CtlType, Device, Mapping, Mode, Target};
use crate::midi::{EncMode, MidiSrc, Port};

// ---- jog wheels ---------------------------------------------------------------------------------

/// A record at 33 1/3 rpm turns once in 1.8 s: a full jog turn while touched moves the track
/// by that much, as a hand on vinyl.
pub const JOG_SECS_PER_REV: f64 = 1.8;
/// Ticks one full jog turn sends at 100 % sensitivity. **Estimated** (no maker publishes it for
/// these units); a row's Rotary Sensitivity scales it.
pub const JOG_TICKS_PER_REV: f64 = 1024.0;
/// Tempo nudge per tick of an untouched jog (a share of the speed). **Estimated**.
pub const JOG_NUDGE_PER_TICK: f32 = 0.01;
/// The largest nudge (±20 % speed). **Estimated**.
pub const JOG_NUDGE_MAX: f32 = 0.20;
/// A nudge lasts this long after the last turn message (seconds), then the speed is back.
pub const JOG_NUDGE_HOLD: f64 = 0.08;

/// What a jog turn does.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum JogAct {
    /// Move the playhead by this many frames (touched: scratching; or a paused deck).
    Move(f64),
    /// Bend the tempo by this share while the wheel turns (a playing deck, untouched).
    Nudge(f32),
}

/// A jog turn of `ticks` (signed, after the row's sensitivity) on a deck that is touched or not,
/// playing or not, of a track at `sr` frames a second.
pub fn jog_action(touched: bool, playing: bool, ticks: f32, sr: f64) -> JogAct {
    if touched || !playing {
        JogAct::Move(ticks as f64 * sr * JOG_SECS_PER_REV / JOG_TICKS_PER_REV)
    } else {
        JogAct::Nudge((ticks * JOG_NUDGE_PER_TICK).clamp(-JOG_NUDGE_MAX, JOG_NUDGE_MAX))
    }
}

// ---- building mappings ---------------------------------------------------------------------------

/// The value a Direct row on Loop Size gives for loop size `beats` (one of `LOOP_SIZES`).
pub fn loop_size_value(beats: f64) -> f32 {
    let i = LOOP_SIZES.iter().position(|&b| (b - beats).abs() < 1e-9).unwrap_or(5);
    i as f32 / (LOOP_SIZES.len() - 1) as f32
}

/// A mapping under construction: rows are added in order (the order a press runs them in).
pub struct Builder {
    pub m: Mapping,
}

impl Builder {
    /// `input` / `output`: the device's MIDI ports when known (else All Ports in, no Out).
    pub fn new(name: &str, comment: &str, input: Option<&str>, output: Option<&str>) -> Builder {
        let mut m = Mapping::empty(name);
        m.comment = comment.into();
        m.device = Device::Midi { input: input.map(|p| Port::Name(p.into())).unwrap_or(Port::All), output: output.map(|p| Port::Name(p.into())).unwrap_or(Port::None) };
        Builder { m }
    }
    /// An In row; returns it for the less common fields.
    pub fn input(&mut self, ctl: Ctl, t: Target, mode: Mode, src: MidiSrc, ctype: CtlType, comment: &str) -> &mut Assign {
        let mut a = Assign::new(ctl);
        a.target = t;
        a.mode = mode;
        a.midi = Some(src);
        a.ctype = ctype;
        a.comment = comment.into();
        self.m.rows.push(a);
        self.m.rows.last_mut().unwrap()
    }
    /// A button: Hold for momentary and one-shot controls, Toggle for on / off states.
    pub fn button(&mut self, ctl: Ctl, t: Target, src: MidiSrc, comment: &str) -> &mut Assign {
        let mode = if ctl.kind() == crate::keyboard::Kind::State { Mode::Toggle } else { Mode::Hold };
        self.input(ctl, t, mode, src, CtlType::Button, comment)
    }
    /// A fader or knob (absolute, 7-bit).
    pub fn fader(&mut self, ctl: Ctl, t: Target, src: MidiSrc, comment: &str) -> &mut Assign {
        self.input(ctl, t, Mode::Direct, src, CtlType::FaderKnob, comment)
    }
    /// An encoder (relative).
    pub fn encoder(&mut self, ctl: Ctl, t: Target, src: MidiSrc, enc: EncMode, comment: &str) -> &mut Assign {
        let a = self.input(ctl, t, Mode::Direct, src, CtlType::Encoder, comment);
        a.enc = enc;
        a
    }
    /// A button that sets modifier `n` (0-7) to `v` (a pad-mode button).
    pub fn modifier(&mut self, n: u8, v: u8, src: MidiSrc, comment: &str) -> &mut Assign {
        let a = self.input(Ctl::Modifier(n), Target::Global, Mode::Direct, src, CtlType::Button, comment);
        a.value = v as f32;
        a
    }
    /// An Out row (an LED).
    pub fn led(&mut self, ctl: Ctl, t: Target, src: MidiSrc, comment: &str) -> &mut Assign {
        let mut a = Assign::out(ctl);
        a.target = t;
        a.mode = Mode::Direct;
        a.midi = Some(src);
        a.ctype = CtlType::Button;
        a.comment = comment.into();
        self.m.rows.push(a);
        self.m.rows.last_mut().unwrap()
    }
    pub fn done(self) -> Mapping {
        self.m
    }
}

/// Only when modifier `n` is `v` (the row's first condition).
pub fn when(a: &mut Assign, n: u8, v: u8) -> &mut Assign {
    a.cond[0] = Some((n, v));
    a
}

// ---- Numark Mixtrack Pro FX (HV-083) ---------------------------------------------------------

/// SysEx that takes the unit out of its demo (light show) mode. One source; unconfirmed.
pub const MIXTRACK_DEMO_EXIT: [u8; 6] = [0xF0, 0x7E, 0x00, 0x06, 0x01, 0xF7];
/// The Mixtrack's pad modes, as values of the deck's pad-mode modifier (M2 deck 1, M3 deck 2).
pub const PAD_HOTCUE: u8 = 0;
pub const PAD_AUTOLOOP: u8 = 1;
pub const PAD_FADERCUTS: u8 = 2;
pub const PAD_SAMPLE: u8 = 3;
pub const PAD_BEATJUMP: u8 = 4;
/// Auto Loop pads 1-8: these loop sizes (beats).
pub const PAD_LOOPS: [f64; 8] = [0.125, 0.25, 0.5, 1.0, 2.0, 4.0, 8.0, 16.0];
/// Beatjump pads: 1-4 jump back, 5-8 forward, by these beats.
pub const PAD_JUMPS: [f64; 4] = [1.0, 2.0, 4.0, 8.0];

/// The Numark Mixtrack Pro FX, two decks (A and B), on the unit's MIDI ports when known.
///
/// Built without the hardware, from the facts in `reference/mappings/numark-mixtrack-pro-fx-facts.md`
/// (one source family; every number unconfirmed until tried on a unit).
pub fn mixtrack_pro_fx(input: Option<&str>, output: Option<&str>) -> Mapping {
    let mut b = Builder::new(
        "Numark Mixtrack Pro FX",
        "Ready-made. Built without the hardware from published MIDI numbers, unverified: check each control in Controller Manager's MIDI monitor / Learn",
        input,
        output,
    );
    for d in 0..2usize {
        let t = Target::Deck(d);
        let ch = d as u8; // deck 1 = channel 1, deck 2 = channel 2
        let pad = 4 + d as u8; // pads, pad modes and loop buttons: channel 5 / 6
        let pm = 1 + d as u8; // the pad-mode modifier: M2 deck 1, M3 deck 2
        let dk = ["deck 1", "deck 2"][d];
        // transport
        b.button(Ctl::PlayPause, t, MidiSrc::note(ch, 0x00), &format!("{dk} Play/Pause"));
        b.button(Ctl::Cue, t, MidiSrc::note(ch, 0x01), &format!("{dk} Cue"));
        b.button(Ctl::Cup, t, MidiSrc::note(ch, 0x05), &format!("{dk} Shift+Cue = Cue-Play"));
        b.button(Ctl::Sync, t, MidiSrc::note(ch, 0x02), &format!("{dk} Sync"));
        b.button(Ctl::MonitorCue, t, MidiSrc::note(ch, 0x1B), &format!("{dk} PFL / headphone cue"));
        b.button(Ctl::LoadSelected, t, MidiSrc::note(15, 0x02 + d as u8), &format!("{dk} Load (channel 16)"));
        // jog: touch holds the record (Scratch on), the turn scratches or nudges
        b.button(Ctl::JogTouch, t, MidiSrc::note(ch, 0x06), &format!("{dk} jog touch (top of the platter)"));
        b.encoder(Ctl::JogTurn, t, MidiSrc::cc(ch, 0x06), EncMode::E7F01, &format!("{dk} jog turn, relative (<64 forward). UNCONFIRMED: resolution (Rotary Sensitivity), outer-edge signal"));
        b.button(Ctl::JogScratch, t, MidiSrc::note(ch, 0x07), &format!("{dk} Scratch button: touch scratches (on) or only nudges (off)"));
        // pitch: the 14-bit pair's MSB only: 7-bit steps
        b.fader(Ctl::Tempo, t, MidiSrc::cc(ch, 0x09), &format!("{dk} pitch fader, MSB only (LSB CC 0x29 unused). UNCONFIRMED: direction (tick Invert if it runs backwards)"));
        b.button(Ctl::TempoBendDown, t, MidiSrc::note(ch, 0x0C), &format!("{dk} pitch bend -"));
        b.button(Ctl::TempoBendUp, t, MidiSrc::note(ch, 0x0B), &format!("{dk} pitch bend +"));
        b.button(Ctl::KeyLock, t, MidiSrc::note(ch, 0x2B), &format!("{dk} Shift+pitch bend + = key lock"));
        // mixer
        b.fader(Ctl::Gain, t, MidiSrc::cc(ch, 0x16), &format!("{dk} Gain/Trim"));
        b.fader(Ctl::EqHigh, t, MidiSrc::cc(ch, 0x17), &format!("{dk} EQ high"));
        b.fader(Ctl::EqMid, t, MidiSrc::cc(ch, 0x18), &format!("{dk} EQ mid"));
        b.fader(Ctl::EqLow, t, MidiSrc::cc(ch, 0x19), &format!("{dk} EQ low"));
        b.fader(Ctl::Filter, t, MidiSrc::cc(ch, 0x1A), &format!("{dk} Filter knob"));
        b.fader(Ctl::Volume, t, MidiSrc::cc(ch, 0x1C), &format!("{dk} channel fader"));
        // loops
        b.button(Ctl::LoopSet, t, MidiSrc::note(pad, 0x40), &format!("{dk} Loop (auto loop)"));
        b.button(Ctl::LoopActive, t, MidiSrc::note(pad, 0x41), &format!("{dk} Shift+Loop = reloop"));
        b.button(Ctl::LoopHalve, t, MidiSrc::note(pad, 0x34), &format!("{dk} Loop 1/2"));
        b.button(Ctl::LoopDouble, t, MidiSrc::note(pad, 0x35), &format!("{dk} Loop x2"));
        b.button(Ctl::LoopIn, t, MidiSrc::note(pad, 0x36), &format!("{dk} Shift+1/2 = loop in"));
        b.button(Ctl::LoopOut, t, MidiSrc::note(pad, 0x37), &format!("{dk} Shift+x2 = loop out"));
        // pad modes: the unit does not say which mode is on, so its mode buttons set the deck's
        // pad-mode modifier and the pads act by it
        for (v, note, name) in [(PAD_HOTCUE, 0x00, "Hot Cue"), (PAD_AUTOLOOP, 0x0D, "Auto Loop"), (PAD_FADERCUTS, 0x07, "Fader Cuts"), (PAD_SAMPLE, 0x0B, "Sample"), (PAD_BEATJUMP, 0x02, "Beatjump")] {
            b.modifier(pm, v, MidiSrc::note(pad, note), &format!("{dk} pad mode {name} (sets M{})", pm + 1));
        }
        for k in 0..8u8 {
            let p = MidiSrc::note(pad, 0x14 + k);
            let sp = MidiSrc::note(pad, 0x1C + k);
            let n = k + 1;
            let r = b.button(Ctl::Hotcue(k), t, p, &format!("{dk} pad {n}, Hot Cue mode: hot cue {n}"));
            when(r, pm, PAD_HOTCUE);
            let r = b.button(Ctl::DeleteHotcue(k), t, sp, &format!("{dk} Shift+pad {n}, Hot Cue mode: delete hot cue {n}"));
            when(r, pm, PAD_HOTCUE);
            // Auto Loop: the size, then the loop
            let r = b.button(Ctl::LoopSize, t, p, &format!("{dk} pad {n}, Auto Loop mode: loop size {}", PAD_LOOPS[k as usize]));
            r.mode = Mode::Direct;
            r.value = loop_size_value(PAD_LOOPS[k as usize]);
            when(r, pm, PAD_AUTOLOOP);
            let r = b.button(Ctl::LoopSet, t, p, &format!("{dk} pad {n}, Auto Loop mode: loop on"));
            when(r, pm, PAD_AUTOLOOP);
            // Beatjump: the size (the loop size, as Traktor's beat jump), then the jump
            let (jump, ctl) = if k < 4 { (PAD_JUMPS[k as usize], Ctl::BeatJumpBack) } else { (PAD_JUMPS[k as usize - 4], Ctl::BeatJumpFwd) };
            let r = b.button(Ctl::LoopSize, t, p, &format!("{dk} pad {n}, Beatjump mode: size {jump} (also the loop size)"));
            r.mode = Mode::Direct;
            r.value = loop_size_value(jump);
            when(r, pm, PAD_BEATJUMP);
            let r = b.button(ctl, t, p, &format!("{dk} pad {n}, Beatjump mode: jump {} {jump} beats", if k < 4 { "back" } else { "forward" }));
            when(r, pm, PAD_BEATJUMP);
        }
        // pad LEDs in Hot Cue mode: lit where a hot cue is set
        for k in 0..8u8 {
            let r = b.led(Ctl::Hotcue(k), t, MidiSrc::note(pad, 0x14 + k), &format!("{dk} pad {} LED (hot cue set). UNCONFIRMED: inferred from the input number", k + 1));
            when(r, pm, PAD_HOTCUE);
        }
    }
    // global controls
    b.fader(Ctl::Crossfader, Target::Global, MidiSrc::cc(15, 0x08), "crossfader (channel 16)");
    b.fader(Ctl::MasterVolume, Target::Global, MidiSrc::cc(14, 0x23), "master volume (channel 15)");
    b.fader(Ctl::MonitorVolume, Target::Global, MidiSrc::cc(14, 0x2F), "headphone volume (cue gain; hardware may also act on it)");
    b.fader(Ctl::MonitorMix, Target::Global, MidiSrc::cc(14, 0x27), "headphone mix (cue mix; hardware may also act on it)");
    b.encoder(Ctl::ListSelect, Target::Global, MidiSrc::cc(15, 0x00), EncMode::E7F01, "browse knob turn, relative (0x01 down, 0x7F up). UNCONFIRMED: direction (tick Invert)");
    b.encoder(Ctl::TreeSelect, Target::Global, MidiSrc::cc(15, 0x01), EncMode::E7F01, "Shift+browse turn: the browser tree");
    // FX section (channels 9 and 10)
    b.button(Ctl::FxOn, Target::FxUnit(0), MidiSrc::cc(8, 0x03), "FX unit 1 on (sent as CC 3 on channel 9). UNCONFIRMED: type and value");
    b.button(Ctl::FxOn, Target::FxUnit(1), MidiSrc::cc(9, 0x03), "FX unit 2 on (sent as CC 3 on channel 10). UNCONFIRMED: type and value");
    b.fader(Ctl::FxDryWet, Target::FxUnit(0), MidiSrc::cc(8, 0x04), "FX dry/wet knob (channel 9). UNCONFIRMED: encoding, and how unit 1 differs from unit 2");
    b.encoder(Ctl::FxKnob(0), Target::FxUnit(0), MidiSrc::cc(8, 0x05), EncMode::E7F01, "FX parameter encoder (0x01 = +, 0x7F = -). UNCONFIRMED: shifted parameter");
    b.button(Ctl::FxSelectPrev(0), Target::FxUnit(0), MidiSrc::note(8, 0x00), "FX unit 1 effect previous (channel 9)");
    b.button(Ctl::FxSelectNext(0), Target::FxUnit(0), MidiSrc::note(9, 0x03), "FX unit 1 effect next (channel 10)");
    b.button(Ctl::FxSelectPrev(0), Target::FxUnit(1), MidiSrc::note(8, 0x02), "FX unit 2 effect previous (channel 9)");
    b.button(Ctl::FxSelectNext(0), Target::FxUnit(1), MidiSrc::note(9, 0x05), "FX unit 2 effect next (channel 10)");
    b.button(Ctl::ClockTap, Target::Global, MidiSrc::note(8, 0x09), "FX BEATS tap: tempo tap");
    // LEDs
    for d in 0..2usize {
        let t = Target::Deck(d);
        let ch = d as u8;
        let dk = ["deck 1", "deck 2"][d];
        b.led(Ctl::PlayPause, t, MidiSrc::note(ch, 0x00), &format!("{dk} Play LED"));
        b.led(Ctl::Cue, t, MidiSrc::note(ch, 0x01), &format!("{dk} Cue LED"));
        b.led(Ctl::Sync, t, MidiSrc::note(ch, 0x02), &format!("{dk} Sync LED"));
        b.led(Ctl::MonitorCue, t, MidiSrc::note(ch, 0x1B), &format!("{dk} PFL LED"));
        b.led(Ctl::JogScratch, t, MidiSrc::note(ch, 0x07), &format!("{dk} Scratch LED"));
        b.led(Ctl::LoopInside, t, MidiSrc::note(4 + d as u8, 0x40), &format!("{dk} Loop LED. UNCONFIRMED: loop-active LED number"));
    }
    let mut m = b.done();
    m.sysex = vec![MIXTRACK_DEMO_EXIT.to_vec()];
    m
}

// ---- Pioneer DJ (HV-091 a) -------------------------------------------------------------------

/// What differs between the three Pioneer models (the rest is the same layout in their MIDI
/// message lists).
#[derive(Clone, Copy, Debug)]
pub struct Pioneer {
    pub name: &'static str,
    /// 2, or 4 (the FLX6: decks 3 and 4 on MIDI channels 3 and 4).
    pub decks: usize,
    /// Beat FX BEAT left / right notes (channel 5).
    pub beat: (u8, u8),
    /// SHIFT + LOOP OUT note (0x4E; the FLX6 list prints 0x77).
    pub shift_out: u8,
    /// The FLX6's three-slot Beat FX on two sides, and its MASTER button.
    pub flx6: bool,
}

pub const DDJ_400: Pioneer = Pioneer { name: "DDJ-400", decks: 2, beat: (0x4A, 0x4B), shift_out: 0x4E, flx6: false };
pub const DDJ_FLX4: Pioneer = Pioneer { name: "DDJ-FLX4", decks: 2, beat: (0x4A, 0x4B), shift_out: 0x4E, flx6: false };
pub const DDJ_FLX6: Pioneer = Pioneer { name: "DDJ-FLX6", decks: 4, beat: (0x06, 0x07), shift_out: 0x77, flx6: true };

/// Pad note bases by pad mode (pad note = base + pad - 1), the same on all three lists.
pub const PIO_PAD_HOTCUE: u8 = 0x00;
pub const PIO_PAD_BEATJUMP: u8 = 0x20;
pub const PIO_PAD_SAMPLER: u8 = 0x30;
pub const PIO_PAD_BEATLOOP: u8 = 0x60;
/// Beat Loop pads 1-8: these loop sizes (beats).
pub const PIO_PAD_LOOPS: [f64; 8] = [0.25, 0.5, 1.0, 2.0, 4.0, 8.0, 16.0, 32.0];

/// The MIDI channel (0-15) of deck `d`'s pads: channels 8, 10, 12, 14 (SHIFT: the next one).
pub fn pio_pad_ch(d: usize, shift: bool) -> u8 {
    7 + 2 * d as u8 + shift as u8
}

/// A Pioneer DJ controller in MIDI mode, built from Pioneer's MIDI message list for the model
/// (the PDFs in `C:\HvCapture\pioneer-docs`, facts in `reference/mappings/pioneer-ddj-facts.md`).
/// The numbers are as printed; what a button does in Harvesta is chosen to match its label.
/// Faders and knobs are 14-bit on the unit; Harvesta reads the MSB (7-bit steps).
pub fn pioneer(p: Pioneer, input: Option<&str>, output: Option<&str>) -> Mapping {
    let mut b = Builder::new(
        &format!("Pioneer DJ {}", p.name),
        "Ready-made. Built from Pioneer's published MIDI message list, not tried on the hardware: check each control in Controller Manager's MIDI monitor / Learn",
        input,
        output,
    );
    for d in 0..p.decks {
        let t = Target::Deck(d);
        let ch = d as u8;
        let (pc, sc) = (pio_pad_ch(d, false), pio_pad_ch(d, true));
        let dk = format!("deck {}", d + 1);
        // transport
        b.button(Ctl::PlayPause, t, MidiSrc::note(ch, 0x0B), &format!("{dk} PLAY/PAUSE"));
        b.button(Ctl::Cue, t, MidiSrc::note(ch, 0x0C), &format!("{dk} CUE"));
        b.button(Ctl::Sync, t, MidiSrc::note(ch, 0x58), &format!("{dk} BEAT SYNC"));
        let master = if p.flx6 { "MASTER" } else { "BEAT SYNC long press" };
        b.button(Ctl::SetMaster, t, MidiSrc::note(ch, 0x5C), &format!("{dk} {master}: tempo master"));
        b.button(Ctl::PrevCue, t, MidiSrc::note(ch, 0x51), &format!("{dk} CUE/LOOP CALL left: previous cue"));
        b.button(Ctl::NextCue, t, MidiSrc::note(ch, 0x53), &format!("{dk} CUE/LOOP CALL right: next cue"));
        // jog: touch (also with SHIFT), platter (vinyl on 0x22 / off 0x23), wheel side 0x21;
        // SHIFT + platter (0x29) and the FLX6's SHIFT + side (0x26) search fast
        b.button(Ctl::JogTouch, t, MidiSrc::note(ch, 0x36), &format!("{dk} jog platter touch"));
        b.button(Ctl::JogTouch, t, MidiSrc::note(ch, 0x67), &format!("{dk} SHIFT + jog platter touch"));
        for (cc, what) in [(0x22, "platter (vinyl on)"), (0x23, "platter (vinyl off)"), (0x21, "wheel side")] {
            b.encoder(Ctl::JogTurn, t, MidiSrc::cc(ch, cc), EncMode::E3F41, &format!("{dk} jog {what}, relative (0x41 = +1). Resolution estimated: Rotary Sensitivity"));
        }
        let fast: &[u8] = if p.flx6 { &[0x29, 0x26] } else { &[0x29] };
        for &cc in fast {
            let r = b.encoder(Ctl::JogTurn, t, MidiSrc::cc(ch, cc), EncMode::E3F41, &format!("{dk} SHIFT + jog: fast search (x20)"));
            r.sens = 2000.0;
        }
        // Harvesta's Jog Scratch Mode sets the unit's VINYL mode (an out-only setting there)
        b.led(Ctl::JogScratch, t, MidiSrc::note(ch, 0x17), &format!("{dk} VINYL mode on the unit follows Jog Scratch Mode"));
        // tempo (14-bit, MSB CC 0x00; the "-" end sends 0x00)
        b.fader(Ctl::Tempo, t, MidiSrc::cc(ch, 0x00), &format!("{dk} TEMPO, MSB only (LSB CC 0x20 unused)"));
        // loops
        b.button(Ctl::LoopIn, t, MidiSrc::note(ch, 0x10), &format!("{dk} LOOP IN"));
        b.button(Ctl::LoopOut, t, MidiSrc::note(ch, 0x11), &format!("{dk} LOOP OUT"));
        b.button(Ctl::LoopActive, t, MidiSrc::note(ch, 0x4D), &format!("{dk} RELOOP/EXIT"));
        let r = b.button(Ctl::LoopSize, t, MidiSrc::note(ch, 0x14), &format!("{dk} LOOP IN long press: 4-beat loop"));
        r.mode = Mode::Direct;
        r.value = loop_size_value(4.0);
        b.button(Ctl::LoopSet, t, MidiSrc::note(ch, 0x14), &format!("{dk} LOOP IN long press: loop on"));
        b.button(Ctl::LoopHalve, t, MidiSrc::note(ch, 0x4C), &format!("{dk} SHIFT + LOOP IN: loop 1/2"));
        b.button(Ctl::LoopDouble, t, MidiSrc::note(ch, p.shift_out), &format!("{dk} SHIFT + LOOP OUT: loop x2"));
        // mixer (14-bit: MSB)
        b.fader(Ctl::Gain, t, MidiSrc::cc(ch, 0x04), &format!("{dk} TRIM"));
        b.fader(Ctl::EqHigh, t, MidiSrc::cc(ch, 0x07), &format!("{dk} EQ HI"));
        b.fader(Ctl::EqMid, t, MidiSrc::cc(ch, 0x0B), &format!("{dk} EQ MID"));
        b.fader(Ctl::EqLow, t, MidiSrc::cc(ch, 0x0F), &format!("{dk} EQ LOW"));
        b.fader(Ctl::Volume, t, MidiSrc::cc(ch, 0x13), &format!("{dk} CH FADER"));
        b.fader(Ctl::Filter, t, MidiSrc::cc(6, 0x17 + ch), &format!("{dk} FILTER / CFX (channel 7)"));
        b.button(Ctl::MonitorCue, t, MidiSrc::note(ch, 0x54), &format!("{dk} CH CUE (headphones)"));
        // pads: the unit sends a different note per pad mode (its mode buttons are its own)
        for k in 0..8u8 {
            let n = k + 1;
            b.button(Ctl::Hotcue(k), t, MidiSrc::note(pc, PIO_PAD_HOTCUE + k), &format!("{dk} pad {n} (HOT CUE): hot cue {n}"));
            b.button(Ctl::DeleteHotcue(k), t, MidiSrc::note(sc, PIO_PAD_HOTCUE + k), &format!("{dk} SHIFT + pad {n} (HOT CUE): delete hot cue {n}"));
            let lp = MidiSrc::note(pc, PIO_PAD_BEATLOOP + k);
            let r = b.button(Ctl::LoopSize, t, lp, &format!("{dk} pad {n} (BEAT LOOP): loop size {}", PIO_PAD_LOOPS[k as usize]));
            r.mode = Mode::Direct;
            r.value = loop_size_value(PIO_PAD_LOOPS[k as usize]);
            b.button(Ctl::LoopSet, t, lp, &format!("{dk} pad {n} (BEAT LOOP): loop on"));
            let jp = MidiSrc::note(pc, PIO_PAD_BEATJUMP + k);
            let (jump, ctl) = if k < 4 { (PAD_JUMPS[k as usize], Ctl::BeatJumpBack) } else { (PAD_JUMPS[k as usize - 4], Ctl::BeatJumpFwd) };
            let r = b.button(Ctl::LoopSize, t, jp, &format!("{dk} pad {n} (BEAT JUMP): size {jump} (also the loop size)"));
            r.mode = Mode::Direct;
            r.value = loop_size_value(jump);
            b.button(ctl, t, jp, &format!("{dk} pad {n} (BEAT JUMP): jump {} {jump} beats", if k < 4 { "back" } else { "forward" }));
            b.led(Ctl::Hotcue(k), t, MidiSrc::note(pc, PIO_PAD_HOTCUE + k), &format!("{dk} pad {n} LED (HOT CUE): a hot cue is set"));
        }
        // LEDs (the buttons echo their own note, 0x00 off / 0x7F on)
        b.led(Ctl::PlayPause, t, MidiSrc::note(ch, 0x0B), &format!("{dk} PLAY/PAUSE LED"));
        b.led(Ctl::Cue, t, MidiSrc::note(ch, 0x0C), &format!("{dk} CUE LED"));
        b.led(Ctl::Sync, t, MidiSrc::note(ch, 0x58), &format!("{dk} BEAT SYNC LED"));
        b.led(Ctl::MonitorCue, t, MidiSrc::note(ch, 0x54), &format!("{dk} CH CUE LED"));
        b.led(Ctl::LoopInside, t, MidiSrc::note(ch, 0x10), &format!("{dk} LOOP IN LED: in an active loop"));
        b.led(Ctl::LoopInside, t, MidiSrc::note(ch, 0x11), &format!("{dk} LOOP OUT LED: in an active loop"));
        if d < 2 {
            b.led(Ctl::DeckLoaded, t, MidiSrc::note(15, d as u8), &format!("{dk} LOADED illumination (channel 16)"));
        }
    }
    // browser and loading (channel 7)
    b.encoder(Ctl::ListSelect, Target::Global, MidiSrc::cc(6, 0x40), EncMode::E7F01, "BROWSE turn (1-30 clockwise, 127-98 counterclockwise)");
    b.encoder(Ctl::TreeSelect, Target::Global, MidiSrc::cc(6, 0x64), EncMode::E7F01, "SHIFT + BROWSE turn: the browser tree");
    b.button(Ctl::Browser(crate::keyboard::Br::ExpandCollapse), Target::Global, MidiSrc::note(6, 0x42), "SHIFT + BROWSE press: open / close the tree folder");
    for d in 0..p.decks {
        b.button(Ctl::LoadSelected, Target::Deck(d), MidiSrc::note(6, 0x46 + d as u8), &format!("LOAD deck {}", d + 1));
    }
    // master section (14-bit: MSB)
    b.fader(Ctl::Crossfader, Target::Global, MidiSrc::cc(6, 0x1F), "CROSSFADER, MSB only");
    b.fader(Ctl::MasterVolume, Target::Global, MidiSrc::cc(6, 0x08), "MASTER LEVEL, MSB only");
    b.fader(Ctl::MonitorMix, Target::Global, MidiSrc::cc(6, 0x0C), "HEADPHONES MIX, MSB only");
    b.fader(Ctl::MonitorVolume, Target::Global, MidiSrc::cc(6, 0x0D), "HEADPHONES LEVEL, MSB only");
    // Beat FX (channel 5; the FLX6's right-hand unit on channel 6)
    let units: &[u8] = if p.flx6 { &[4, 5] } else { &[4] };
    for (u, &fc) in units.iter().enumerate() {
        let ft = Target::FxUnit(u as u8);
        let side = if p.flx6 { ["left ", "right "][u] } else { "" };
        b.button(Ctl::FxSelectNext(0), ft, MidiSrc::note(fc, if p.flx6 { 0x70 } else { 0x63 }), &format!("{side}BEAT FX SELECT: next effect"));
        b.button(Ctl::FxKnobDown(0), ft, MidiSrc::note(fc, p.beat.0), &format!("{side}BEAT left: the effect's first knob down"));
        b.button(Ctl::FxKnobUp(0), ft, MidiSrc::note(fc, p.beat.1), &format!("{side}BEAT right: the effect's first knob up"));
        if p.flx6 {
            // three slots: LEVEL/DEPTH and ON/OFF per slot (CC 02/04/06, notes 47/48/49)
            for s in 0..3u8 {
                b.fader(Ctl::FxKnob(s), ft, MidiSrc::cc(fc, 0x02 + 2 * s), &format!("{side}BEAT FX {} LEVEL/DEPTH: slot {} amount, MSB only", s + 1, s + 1));
                b.button(Ctl::FxButton(s), ft, MidiSrc::note(fc, 0x47 + s), &format!("{side}BEAT FX {} ON/OFF: slot {} on", s + 1, s + 1));
            }
        } else {
            b.fader(Ctl::FxDryWet, ft, MidiSrc::cc(fc, 0x02), "BEAT FX LEVEL/DEPTH: dry/wet, MSB only");
            b.button(Ctl::FxOn, ft, MidiSrc::note(fc, 0x47), "BEAT FX ON/OFF");
            b.led(Ctl::FxOn, ft, MidiSrc::note(fc, 0x47), "BEAT FX ON/OFF LED");
        }
    }
    b.done()
}

pub fn ddj_400(input: Option<&str>, output: Option<&str>) -> Mapping {
    pioneer(DDJ_400, input, output)
}
pub fn ddj_flx4(input: Option<&str>, output: Option<&str>) -> Mapping {
    pioneer(DDJ_FLX4, input, output)
}
pub fn ddj_flx6(input: Option<&str>, output: Option<&str>) -> Mapping {
    pioneer(DDJ_FLX6, input, output)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keyboard::Effect;

    #[test]
    fn a_touched_jog_scratches_and_an_untouched_one_nudges() {
        // touched: one full turn moves the record 1.8 s, either way
        assert_eq!(jog_action(true, true, JOG_TICKS_PER_REV as f32, 48000.0), JogAct::Move(1.8 * 48000.0));
        assert_eq!(jog_action(true, false, -(JOG_TICKS_PER_REV as f32) / 2.0, 44100.0), JogAct::Move(-0.9 * 44100.0));
        // a paused deck: the jog moves the playhead too
        assert!(matches!(jog_action(false, false, 4.0, 44100.0), JogAct::Move(f) if f > 0.0));
        // untouched and playing: a nudge, faster turns nudge harder, up to the limit
        assert_eq!(jog_action(false, true, 2.0, 44100.0), JogAct::Nudge(0.02));
        assert_eq!(jog_action(false, true, -3.0, 44100.0), JogAct::Nudge(-0.03));
        assert_eq!(jog_action(false, true, 500.0, 44100.0), JogAct::Nudge(JOG_NUDGE_MAX));
    }

    #[test]
    fn loop_size_values_pick_the_size() {
        for &b in &[0.125, 0.5, 1.0, 4.0, 16.0] {
            let v = loop_size_value(b);
            let i = (v * (LOOP_SIZES.len() - 1) as f32).round() as usize;
            assert_eq!(LOOP_SIZES[i], b);
        }
    }

    /// Feeds one message and returns what the mapping asks for.
    pub fn feed(m: &mut Mapping, src: MidiSrc, v: u8) -> Vec<Effect> {
        m.dispatch_midi("unit", src, v, 0)
    }

    /// HV-286: with a deck assignment the Mixtrack's two decks drive the decks chosen, buttons and LEDs alike.
    #[test]
    fn the_mixtrack_follows_its_deck_assignment() {
        // source: reference/mappings/numark-mixtrack-pro-fx-facts.md line 30: Play/Pause D1 / D2 = Note on channel 1 / 2, number 0x00 (one source, unconfirmed on a unit)
        let mut m = mixtrack_pro_fx(None, None);
        assert_eq!(feed(&mut m, MidiSrc::note(0, 0x00), 0x7F), vec![Effect::Toggle(Ctl::PlayPause, Some(0))]);
        feed(&mut m, MidiSrc::note(0, 0x00), 0);
        m.deck_map = [2, 3, 0, 1];
        assert_eq!(feed(&mut m, MidiSrc::note(0, 0x00), 0x7F), vec![Effect::Toggle(Ctl::PlayPause, Some(2))], "deck 1 of the unit drives deck C");
        feed(&mut m, MidiSrc::note(0, 0x00), 0);
        assert_eq!(feed(&mut m, MidiSrc::note(1, 0x00), 0x7F), vec![Effect::Toggle(Ctl::PlayPause, Some(3))], "deck 2 of the unit drives deck D");
        // the play LED of the unit's deck 1 shows deck C now
        let leds = m.out_rows(0);
        let play_leds: Vec<Option<usize>> = leds.iter().filter(|o| o.1 == Ctl::PlayPause).map(|o| o.2).collect();
        assert!(play_leds.contains(&Some(2)) && play_leds.contains(&Some(3)) && !play_leds.contains(&Some(0)), "{play_leds:?}");
    }


    #[test]
    fn mixtrack_synthetic_midi_drives_transport_mixer_and_jog() {
        let mut m = mixtrack_pro_fx(None, None);
        assert!(m.rows.len() > 150, "{}", m.rows.len());
        // transport, deck 2 on channel 2
        assert_eq!(feed(&mut m, MidiSrc::note(1, 0x00), 127), vec![Effect::Toggle(Ctl::PlayPause, Some(1))]);
        assert!(feed(&mut m, MidiSrc::note(1, 0x00), 0).is_empty());
        assert_eq!(feed(&mut m, MidiSrc::note(0, 0x01), 127), vec![Effect::Press(Ctl::Cue, Some(0))]);
        assert_eq!(feed(&mut m, MidiSrc::note(0, 0x01), 0), vec![Effect::Release(Ctl::Cue, Some(0))]);
        // a fader: 0-127 over the range
        assert_eq!(feed(&mut m, MidiSrc::cc(0, 0x1C), 127), vec![Effect::Value(Ctl::Volume, Some(0), 1.0)]);
        assert_eq!(feed(&mut m, MidiSrc::cc(15, 0x08), 0), vec![Effect::Value(Ctl::Crossfader, None, 0.0)]);
        // jog: touch, turn forward 3 ticks, back 2, let go
        assert_eq!(feed(&mut m, MidiSrc::note(0, 0x06), 127), vec![Effect::Press(Ctl::JogTouch, Some(0))]);
        assert_eq!(feed(&mut m, MidiSrc::cc(0, 0x06), 3), vec![Effect::Step(Ctl::JogTurn, Some(0), 3.0)]);
        assert_eq!(feed(&mut m, MidiSrc::cc(0, 0x06), 126), vec![Effect::Step(Ctl::JogTurn, Some(0), -2.0)]);
        assert_eq!(feed(&mut m, MidiSrc::note(0, 0x06), 0), vec![Effect::Release(Ctl::JogTouch, Some(0))]);
        // the Scratch button toggles scratch mode
        assert_eq!(feed(&mut m, MidiSrc::note(1, 0x07), 127), vec![Effect::Toggle(Ctl::JogScratch, Some(1))]);
        // the start-up SysEx reads back from the file
        assert_eq!(m.sysex, vec![MIXTRACK_DEMO_EXIT.to_vec()]);
    }

    #[test]
    fn mixtrack_pad_modes_change_what_the_pads_do() {
        let mut m = mixtrack_pro_fx(None, None);
        let pad1 = MidiSrc::note(4, 0x14);
        let tap = |m: &mut Mapping, s: MidiSrc| {
            let e = feed(m, s, 127);
            feed(m, s, 0);
            e
        };
        // Hot Cue mode by default
        assert_eq!(tap(&mut m, pad1), vec![Effect::Press(Ctl::Hotcue(0), Some(0))]);
        assert_eq!(tap(&mut m, MidiSrc::note(4, 0x1C)), vec![Effect::Trigger(Ctl::DeleteHotcue(0), Some(0))]);
        // Auto Loop mode (deck 1's mode button): pad 4 = a 1-beat loop
        tap(&mut m, MidiSrc::note(4, 0x0D));
        assert_eq!(m.mods[1], PAD_AUTOLOOP);
        let e = tap(&mut m, MidiSrc::note(4, 0x17));
        assert_eq!(e, vec![Effect::Value(Ctl::LoopSize, Some(0), loop_size_value(1.0)), Effect::Trigger(Ctl::LoopSet, Some(0))]);
        // deck 2 is still in Hot Cue mode
        assert_eq!(tap(&mut m, MidiSrc::note(5, 0x14)), vec![Effect::Press(Ctl::Hotcue(0), Some(1))]);
        // Beatjump: pad 2 jumps back 2 beats, pad 7 forward 4
        tap(&mut m, MidiSrc::note(4, 0x02));
        assert_eq!(tap(&mut m, MidiSrc::note(4, 0x15)), vec![Effect::Value(Ctl::LoopSize, Some(0), loop_size_value(2.0)), Effect::Trigger(Ctl::BeatJumpBack, Some(0))]);
        assert_eq!(tap(&mut m, MidiSrc::note(4, 0x1A)), vec![Effect::Value(Ctl::LoopSize, Some(0), loop_size_value(4.0)), Effect::Trigger(Ctl::BeatJumpFwd, Some(0))]);
        // Fader Cuts and Sample: the pads do nothing in Harvesta (the unit does fader cuts itself)
        tap(&mut m, MidiSrc::note(4, 0x07));
        assert!(tap(&mut m, pad1).is_empty());
        tap(&mut m, MidiSrc::note(4, 0x0B));
        assert!(tap(&mut m, pad1).is_empty());
        // back to Hot Cue
        tap(&mut m, MidiSrc::note(4, 0x00));
        assert_eq!(tap(&mut m, pad1), vec![Effect::Press(Ctl::Hotcue(0), Some(0))]);
    }

    #[test]
    fn pioneer_synthetic_midi_from_the_message_lists() {
        for (p, build) in [(DDJ_400, ddj_400 as fn(Option<&str>, Option<&str>) -> Mapping), (DDJ_FLX4, ddj_flx4), (DDJ_FLX6, ddj_flx6)] {
            let mut m = build(None, None);
            assert_eq!(m.name, format!("Pioneer DJ {}", p.name));
            for d in 0..p.decks {
                let ch = d as u8;
                // PLAY/PAUSE 9n 0B, CUE 9n 0C, BEAT SYNC 9n 58
                assert_eq!(feed(&mut m, MidiSrc::note(ch, 0x0B), 0x7F), vec![Effect::Toggle(Ctl::PlayPause, Some(d))], "{} deck {d}", p.name);
                feed(&mut m, MidiSrc::note(ch, 0x0B), 0);
                assert_eq!(feed(&mut m, MidiSrc::note(ch, 0x0C), 0x7F), vec![Effect::Press(Ctl::Cue, Some(d))]);
                assert_eq!(feed(&mut m, MidiSrc::note(ch, 0x0C), 0), vec![Effect::Release(Ctl::Cue, Some(d))]);
                // jog: touch 0x36, platter 0x22 with 0x41 = +1 and 0x3D = -3, side 0x21
                assert_eq!(feed(&mut m, MidiSrc::note(ch, 0x36), 0x7F), vec![Effect::Press(Ctl::JogTouch, Some(d))]);
                assert_eq!(feed(&mut m, MidiSrc::cc(ch, 0x22), 0x41), vec![Effect::Step(Ctl::JogTurn, Some(d), 1.0)]);
                assert_eq!(feed(&mut m, MidiSrc::cc(ch, 0x22), 0x3D), vec![Effect::Step(Ctl::JogTurn, Some(d), -3.0)]);
                assert_eq!(feed(&mut m, MidiSrc::note(ch, 0x36), 0), vec![Effect::Release(Ctl::JogTouch, Some(d))]);
                assert_eq!(feed(&mut m, MidiSrc::cc(ch, 0x21), 0x42), vec![Effect::Step(Ctl::JogTurn, Some(d), 2.0)]);
                assert_eq!(feed(&mut m, MidiSrc::cc(ch, 0x29), 0x41), vec![Effect::Step(Ctl::JogTurn, Some(d), 20.0)], "SHIFT + jog searches fast");
                // TEMPO MSB, CH FADER MSB, FILTER on channel 7
                assert_eq!(feed(&mut m, MidiSrc::cc(ch, 0x00), 0), vec![Effect::Value(Ctl::Tempo, Some(d), 0.0)]);
                assert_eq!(feed(&mut m, MidiSrc::cc(ch, 0x13), 0x7F), vec![Effect::Value(Ctl::Volume, Some(d), 1.0)]);
                assert_eq!(feed(&mut m, MidiSrc::cc(6, 0x17 + ch), 0x7F), vec![Effect::Value(Ctl::Filter, Some(d), 1.0)]);
                // pads: HOT CUE pad 3, SHIFT (next channel) deletes it; BEAT LOOP pad 5 = 4 beats;
                // BEAT JUMP pad 6 = forward 2 beats
                let (pc, sc) = (pio_pad_ch(d, false), pio_pad_ch(d, true));
                assert_eq!(feed(&mut m, MidiSrc::note(pc, 0x02), 0x7F), vec![Effect::Press(Ctl::Hotcue(2), Some(d))]);
                feed(&mut m, MidiSrc::note(pc, 0x02), 0);
                assert_eq!(feed(&mut m, MidiSrc::note(sc, 0x02), 0x7F), vec![Effect::Trigger(Ctl::DeleteHotcue(2), Some(d))]);
                feed(&mut m, MidiSrc::note(sc, 0x02), 0);
                assert_eq!(feed(&mut m, MidiSrc::note(pc, 0x64), 0x7F), vec![Effect::Value(Ctl::LoopSize, Some(d), loop_size_value(4.0)), Effect::Trigger(Ctl::LoopSet, Some(d))]);
                feed(&mut m, MidiSrc::note(pc, 0x64), 0);
                assert_eq!(feed(&mut m, MidiSrc::note(pc, 0x25), 0x7F), vec![Effect::Value(Ctl::LoopSize, Some(d), loop_size_value(2.0)), Effect::Trigger(Ctl::BeatJumpFwd, Some(d))]);
                feed(&mut m, MidiSrc::note(pc, 0x25), 0);
                // SAMPLER pads are not mapped
                assert!(feed(&mut m, MidiSrc::note(pc, PIO_PAD_SAMPLER), 0x7F).is_empty());
                feed(&mut m, MidiSrc::note(pc, PIO_PAD_SAMPLER), 0);
                // LOAD on channel 7
                assert_eq!(feed(&mut m, MidiSrc::note(6, 0x46 + ch), 0x7F), vec![Effect::Trigger(Ctl::LoadSelected, Some(d))]);
                feed(&mut m, MidiSrc::note(6, 0x46 + ch), 0);
            }
            // the browser: 0x01 one row down, 0x7F one up
            assert_eq!(feed(&mut m, MidiSrc::cc(6, 0x40), 0x01), vec![Effect::Step(Ctl::ListSelect, None, 1.0)]);
            assert_eq!(feed(&mut m, MidiSrc::cc(6, 0x40), 0x7F), vec![Effect::Step(Ctl::ListSelect, None, -1.0)]);
            assert_eq!(feed(&mut m, MidiSrc::cc(6, 0x1F), 0x40), vec![Effect::Value(Ctl::Crossfader, None, 64.0 / 127.0)]);
            // LEDs: every Out row has a note and the decks' play LEDs are there
            let outs = m.out_rows(0);
            assert!(outs.iter().filter(|o| o.1 == Ctl::PlayPause).count() == p.decks);
            // the file reads back
            let back = Mapping::parse_all(&m.to_text());
            assert_eq!(back[0].rows.len(), m.rows.len());
        }
        // four decks on the FLX6 only
        assert_eq!(feed(&mut ddj_flx4(None, None), MidiSrc::note(3, 0x0B), 0x7F), vec![]);
        assert_eq!(feed(&mut ddj_flx6(None, None), MidiSrc::note(3, 0x0B), 0x7F), vec![Effect::Toggle(Ctl::PlayPause, Some(3))]);
    }

    #[test]
    fn ready_made_mappings_are_offered_for_known_controllers() {
        for (name, port) in [("DDJ-400", "DDJ-400"), ("DDJ-FLX4", "DDJ-FLX4"), ("DDJ-FLX6", "DDJ-FLX6"), ("Mixtrack Pro FX", "Mixtrack Pro FX")] {
            let found = crate::rig::recognise(&[], &[port.to_string()], &|_, _| None);
            let f = found.iter().find(|f| f.known.name == name).unwrap_or_else(|| panic!("{name} recognised by its port"));
            let m = (f.known.mapping.expect("has a mapping"))(Some(port), Some(port));
            assert_eq!(m.device, Device::Midi { input: Port::Name(port.into()), output: Port::Name(port.into()) });
            assert!(m.rows.len() > 100);
        }
        // the FLX4's port is not taken for the DDJ-400 or the other way round
        let found = crate::rig::recognise(&[], &["DDJ-FLX4".to_string()], &|_, _| None);
        assert_eq!(found.len(), 1);
    }

    /// The jog on a real deck: synthetic Mixtrack MIDI through the mapping into the app.
    #[test]
    fn mixtrack_jog_scratches_and_nudges_a_loaded_deck() {
        use crate::app::App;
        use std::sync::Arc;
        let _g = crate::visual_tests::render_lock().lock().unwrap_or_else(|e| e.into_inner());
        crate::app::HEADLESS.store(true, std::sync::atomic::Ordering::SeqCst);
        let ctx = eframe::egui::Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = App::new(&cc, Some(std::path::PathBuf::from("headless.png")), false);
        let engine = app.engine.clone();
        let mut eng = engine.lock().unwrap();
        let sr = 44100u32;
        let frames = sr as usize * 60;
        let t = Arc::new(crate::track::Track { title: "jog".into(), artist: String::new(), sr, data: Vec::new(), frames, bpm: 120.0, grid_offset: 0.0, auto_bpm: 120.0, auto_grid: 0.0, stream: None, wave: Vec::new(), key: None });
        eng.decks[0].load(t, None);
        eng.decks[0].pos = 10.0 * sr as f64;
        eng.decks[0].playing = true;
        let mut m = mixtrack_pro_fx(None, None);
        let mut midi = |app: &mut App, eng: &mut crate::engine::Engine, src: MidiSrc, v: u8| {
            for e in m.dispatch_midi("X", src, v, 0) {
                app.apply_key(e, eng, &ctx);
            }
        };
        // a hand on the platter stops the record; turning it moves the record
        midi(&mut app, &mut eng, MidiSrc::note(0, 0x06), 127);
        assert!(!eng.decks[0].playing && eng.decks[0].scratch.is_some());
        let p0 = eng.decks[0].pos;
        for _ in 0..8 {
            midi(&mut app, &mut eng, MidiSrc::cc(0, 0x06), 0x10); // 16 ticks forward
        }
        let moved = eng.decks[0].pos - p0;
        let want = 128.0 * sr as f64 * JOG_SECS_PER_REV / JOG_TICKS_PER_REV;
        assert!((moved - want).abs() < 1e-6, "{moved} vs {want}");
        midi(&mut app, &mut eng, MidiSrc::cc(0, 0x06), 0x70); // 16 ticks back
        assert!((eng.decks[0].pos - p0 - want * 7.0 / 8.0).abs() < 1e-6);
        // letting go plays on, untouched the wheel nudges the tempo
        midi(&mut app, &mut eng, MidiSrc::note(0, 0x06), 0);
        assert!(eng.decks[0].playing && eng.decks[0].scratch.is_none());
        let p1 = eng.decks[0].pos;
        midi(&mut app, &mut eng, MidiSrc::cc(0, 0x06), 0x05);
        assert_eq!(eng.decks[0].pos, p1, "a nudge does not jump");
        assert!((eng.decks[0].bend - 0.05).abs() < 1e-6, "{}", eng.decks[0].bend);
        midi(&mut app, &mut eng, MidiSrc::cc(0, 0x06), 0x7D);
        assert!((eng.decks[0].bend + 0.03).abs() < 1e-6);
        // the nudge ends a moment after the wheel stops
        let now = ctx.input(|i| i.time);
        app.jog_frame(&mut eng, &ctx, now + JOG_NUDGE_HOLD + 0.01);
        assert_eq!(eng.decks[0].bend, 0.0);
        // Scratch off (the Scratch button): a touch no longer stops the record
        midi(&mut app, &mut eng, MidiSrc::note(0, 0x07), 127);
        midi(&mut app, &mut eng, MidiSrc::note(0, 0x07), 0);
        midi(&mut app, &mut eng, MidiSrc::note(0, 0x06), 127);
        assert!(eng.decks[0].playing && eng.decks[0].scratch.is_none());
        midi(&mut app, &mut eng, MidiSrc::cc(0, 0x06), 0x02);
        assert!((eng.decks[0].bend - 0.02).abs() < 1e-6, "touched with Scratch off: a nudge");
        midi(&mut app, &mut eng, MidiSrc::note(0, 0x06), 0);
        // the other deck is untouched
        assert_eq!(eng.decks[1].bend, 0.0);
    }

    #[test]
    fn mixtrack_mapping_reads_back_from_its_file() {
        let m = mixtrack_pro_fx(Some("Mixtrack Pro FX"), Some("Mixtrack Pro FX"));
        let back = Mapping::parse_all(&m.to_text());
        assert_eq!(back.len(), 1);
        let b = &back[0];
        assert_eq!(b.rows.len(), m.rows.len());
        for (x, y) in m.rows.iter().zip(b.rows.iter()) {
            assert_eq!((x.ctl, x.io, x.midi, x.mode, x.target, x.cond, x.ctype, x.enc), (y.ctl, y.io, y.midi, y.mode, y.target, y.cond, y.ctype, y.enc));
            assert!((x.value - y.value).abs() < 1e-6);
        }
        assert_eq!(b.sysex, m.sysex);
        assert_eq!(b.device, m.device);
    }
}
