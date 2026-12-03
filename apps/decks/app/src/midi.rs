//! Generic MIDI controllers (HV-010): the MIDI in / out layer on the Windows multimedia API
//! (winmm), and the message forms the Controller Manager maps (keyboard.rs holds the mapping
//! rows, ui_controller.rs carries them out).
//!
//! The thread starts only once a Generic MIDI device is set up in the Controller Manager, so
//! without one Harvesta opens no MIDI port (Traktor can keep them).
//!
//! One thread ("midi") owns every port: it opens all MIDI inputs (rescanned every
//! `RESCAN`, so a controller plugged in later is found), receives their messages from winmm's
//! callback, and hands them to the UI thread over a channel with a repaint. It also opens the
//! outputs and sends what the UI thread asks (LEDs). Nothing here touches the audio thread.

use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// How often the MIDI device lists are read again.
pub const RESCAN: Duration = Duration::from_secs(2);

// ---- messages ---------------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum SrcKind {
    Note,
    Cc,
    PitchBend,
}

/// What a control sends: a note, a CC or the pitch bend, on a channel (0-15).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub struct MidiSrc {
    pub kind: SrcKind,
    pub ch: u8,
    pub num: u8,
}

const NOTE_NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];

impl MidiSrc {
    pub fn note(ch: u8, num: u8) -> MidiSrc {
        MidiSrc { kind: SrcKind::Note, ch: ch & 15, num: num & 127 }
    }
    pub fn cc(ch: u8, num: u8) -> MidiSrc {
        MidiSrc { kind: SrcKind::Cc, ch: ch & 15, num: num & 127 }
    }
    /// "Ch01.CC.007", "Ch01.Note.C4" (note 60 is C4, Traktor's naming: its list runs C-1 to G9),
    /// "Ch01.PitchBend", as Traktor's Controller Manager and its .tsi files name them.
    pub fn text(&self) -> String {
        self.text_oct(1)
    }
    /// Traktor's name (note 60 = C4), as in a .tsi file.
    pub fn parse(s: &str) -> Option<MidiSrc> {
        Self::parse_oct(s, 1)
    }
    /// The name in Harvesta's own mapping files, which since HV-010 call note 60 "C3"; kept so
    /// saved mappings load unchanged.
    pub fn saved_text(&self) -> String {
        self.text_oct(2)
    }
    pub fn parse_saved(s: &str) -> Option<MidiSrc> {
        Self::parse_oct(s, 2)
    }
    fn text_oct(&self, shift: i32) -> String {
        let ch = format!("Ch{:02}", self.ch + 1);
        match self.kind {
            SrcKind::Cc => format!("{ch}.CC.{:03}", self.num),
            SrcKind::Note => format!("{ch}.Note.{}{}", NOTE_NAMES[(self.num % 12) as usize], self.num as i32 / 12 - shift),
            SrcKind::PitchBend => format!("{ch}.PitchBend"),
        }
    }
    fn parse_oct(s: &str, shift: i32) -> Option<MidiSrc> {
        let rest = s.strip_prefix("Ch")?;
        let (ch, rest) = rest.split_once('.')?;
        let ch = ch.parse::<u8>().ok()?.checked_sub(1)?;
        if ch > 15 {
            return None;
        }
        if rest == "PitchBend" {
            return Some(MidiSrc { kind: SrcKind::PitchBend, ch, num: 0 });
        }
        let (kind, v) = rest.split_once('.')?;
        match kind {
            "CC" => Some(MidiSrc::cc(ch, v.parse::<u8>().ok().filter(|&n| n < 128)?)),
            "Note" => {
                let split = v.find(|c: char| c == '-' || c.is_ascii_digit())?;
                let (name, oct) = v.split_at(split);
                let k = NOTE_NAMES.iter().position(|&n| n == name)? as i32;
                let n = (oct.parse::<i32>().ok()? + shift) * 12 + k;
                (0..128).contains(&n).then(|| MidiSrc::note(ch, n as u8))
            }
            _ => None,
        }
    }
}

/// A short message read: where it came from and its value (0-127; a Note Off is 0).
pub fn decode(status: u8, d1: u8, d2: u8) -> Option<(MidiSrc, u8)> {
    let ch = status & 15;
    match status & 0xF0 {
        0x90 => Some((MidiSrc::note(ch, d1), d2 & 127)),
        0x80 => Some((MidiSrc::note(ch, d1), 0)),
        0xB0 => Some((MidiSrc::cc(ch, d1), d2 & 127)),
        0xE0 => Some((MidiSrc { kind: SrcKind::PitchBend, ch, num: 0 }, d2 & 127)),
        _ => None,
    }
}

/// HV-107: the value of a short message at full resolution: the pitch bend's 14 bits (0-16383,
/// centre 8192, the LSB first as MIDI sends it), the 7-bit value of anything else.
pub fn decode14(status: u8, d1: u8, d2: u8) -> u16 {
    if status & 0xF0 == 0xE0 {
        ((d2 as u16 & 127) << 7) | (d1 as u16 & 127)
    } else {
        decode(status, d1, d2).map_or(0, |x| x.1 as u16)
    }
}

/// The short message (winmm's packed form) that sends `value` to `src`: a note as Note On with
/// the value as velocity (0 = off, which controllers take as LED off), a CC, or the pitch bend.
pub fn encode(src: MidiSrc, value: u8) -> u32 {
    let v = (value & 127) as u32;
    let ch = (src.ch & 15) as u32;
    match src.kind {
        SrcKind::Note => (0x90 | ch) | (src.num as u32 & 127) << 8 | v << 16,
        SrcKind::Cc => (0xB0 | ch) | (src.num as u32 & 127) << 8 | v << 16,
        SrcKind::PitchBend => (0xE0 | ch) | v << 16,
    }
}

/// How an encoder sends its turns.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EncMode {
    /// 1..63 forward, 127..65 back (two's complement).
    E7F01,
    /// 65..127 forward, 63..0 back (64 = no move).
    E3F41,
}
pub const ENC_MODES: [EncMode; 2] = [EncMode::E7F01, EncMode::E3F41];
impl EncMode {
    pub fn name(self) -> &'static str {
        match self {
            EncMode::E7F01 => "7Fh/01h",
            EncMode::E3F41 => "3Fh/41h",
        }
    }
    pub fn from_name(s: &str) -> EncMode {
        if s == "3Fh/41h" { EncMode::E3F41 } else { EncMode::E7F01 }
    }
    /// The ticks a value means.
    pub fn delta(self, v: u8) -> i32 {
        let v = (v & 127) as i32;
        match self {
            EncMode::E7F01 => {
                if v < 64 {
                    v
                } else {
                    v - 128
                }
            }
            EncMode::E3F41 => v - 64,
        }
    }
}

/// A port choice of a Generic MIDI device: All ports, None, or one by name.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Port {
    All,
    None,
    Name(String),
}
impl Port {
    pub fn text(&self) -> String {
        match self {
            Port::All => "All Ports".into(),
            Port::None => "None".into(),
            Port::Name(n) => n.clone(),
        }
    }
    pub fn parse(s: &str) -> Port {
        match s {
            "All Ports" | "All" => Port::All,
            "None" | "" => Port::None,
            n => Port::Name(n.to_string()),
        }
    }
    pub fn matches(&self, name: &str) -> bool {
        match self {
            Port::All => true,
            Port::None => false,
            Port::Name(n) => n == name,
        }
    }
}

/// Port names made unique (a second unit of the same controller gets " #2").
pub fn unique_names(names: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for n in names {
        let mut k = 1;
        let mut name = n.clone();
        while out.contains(&name) {
            k += 1;
            name = format!("{n} #{k}");
        }
        out.push(name);
    }
    out
}

/// HV-197: the MIDI input and output names there are now (read only; asking for names opens nothing).
pub fn detected_ports() -> (Vec<String>, Vec<String>) {
    (unique_names(win::in_names()), unique_names(win::out_names()))
}

/// Windows' built-in General MIDI synth (an output, not a controller).
pub fn is_synth(name: &str) -> bool {
    name.starts_with("Microsoft GS Wavetable")
}

// ---- the MIDI thread ---------------------------------------------------------------------------------

/// What the MIDI thread tells the UI thread.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// A message from the input port `port`.
    /// `value` is 7 bits (the pitch bend's most significant byte); `value14` is the pitch bend's
    /// full 14 bits (0-16383, centre 8192), and the same as `value` for notes and CCs.
    Msg { port: String, src: MidiSrc, value: u8, value14: u16 },
    /// The ports there are now.
    Ports { ins: Vec<String>, outs: Vec<String> },
}

enum Job {
    /// From winmm's callback: input port number, packed short message.
    Data(usize, u32),
    /// From the UI thread: send to the outputs the port choice picks.
    Send(Port, u32),
    /// A System Exclusive message (F0 .. F7) to the outputs the port choice picks (HV-083).
    SendLong(Port, Vec<u8>),
}

/// The UI thread's handle on the MIDI thread.
pub struct Midi {
    tx: Mutex<Sender<Job>>,
}

impl Midi {
    /// Starts the MIDI thread; events go to `out`, `repaint` wakes the UI.
    pub fn start(out: Sender<Event>, repaint: Arc<dyn Fn() + Send + Sync>) -> Option<Midi> {
        let (tx, rx) = channel::<Job>();
        let own = tx.clone();
        std::thread::Builder::new().name("midi".into()).spawn(move || run(rx, own, out, repaint)).ok()?;
        Some(Midi { tx: Mutex::new(tx) })
    }
    /// Sends a short message to the outputs `port` picks (none for `Port::None`).
    pub fn send(&self, port: &Port, msg: u32) {
        if *port != Port::None {
            let _ = self.tx.lock().unwrap().send(Job::Send(port.clone(), msg));
        }
    }
    /// Sends a System Exclusive message (HV-083: a controller's start-up message) to the outputs
    /// `port` picks. Only a well-formed message (F0 .. F7, data bytes below 0x80) is sent.
    pub fn send_sysex(&self, port: &Port, msg: &[u8]) {
        if *port != Port::None && is_sysex(msg) {
            let _ = self.tx.lock().unwrap().send(Job::SendLong(port.clone(), msg.to_vec()));
        }
    }
}

/// A well-formed System Exclusive message: F0, data bytes (0x00-0x7F), F7.
pub fn is_sysex(m: &[u8]) -> bool {
    m.len() >= 2 && m[0] == 0xF0 && m[m.len() - 1] == 0xF7 && m[1..m.len() - 1].iter().all(|&b| b < 0x80)
}

/// "F0 7E 00 06 01 F7" as bytes (`None` unless it is one well-formed SysEx message).
pub fn parse_sysex(s: &str) -> Option<Vec<u8>> {
    let b: Option<Vec<u8>> = s.split_whitespace().map(|h| u8::from_str_radix(h.trim_start_matches("0x"), 16).ok()).collect();
    b.filter(|m| is_sysex(m))
}

/// Bytes as "F0 7E 00 06 01 F7".
pub fn sysex_text(m: &[u8]) -> String {
    m.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" ")
}

/// The ports (by position in the list) not open yet and not to be skipped.
fn missing(n: usize, open: impl Fn(usize) -> bool, skip: impl Fn(usize) -> bool) -> Vec<usize> {
    (0..n).filter(|&i| !skip(i) && !open(i)).collect()
}

fn run(rx: Receiver<Job>, own: Sender<Job>, out: Sender<Event>, repaint: Arc<dyn Fn() + Send + Sync>) {
    let mut ins: Vec<(String, win::InPort)> = Vec::new();
    let mut outs: Vec<(String, win::OutPort)> = Vec::new();
    let mut names: (Vec<String>, Vec<String>) = (Vec::new(), Vec::new());
    let mut first = true;
    let mut said: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    loop {
        // the device lists: when they change, every port is opened again (winmm numbers move)
        let now = (unique_names(win::in_names()), unique_names(win::out_names()));
        let changed = first || now != names;
        if changed {
            first = false;
            ins.clear();
            outs.clear();
            said.clear();
        }
        // every pass, not only when the lists changed: a port another program held (or that failed
        // once) is opened as soon as it is free; one failure is logged once per reason
        for i in missing(now.0.len(), |i| ins.iter().any(|p| p.1.index == i), |_| false) {
            let n = &now.0[i];
            match win::InPort::open(i, own.clone()) {
                Ok(p) => {
                    crate::health::event("midi", &format!("input open: {n}"));
                    said.remove(&format!("in:{n}"));
                    ins.push((n.clone(), p));
                }
                Err(e) => {
                    if said.insert(format!("in:{n}"), e.clone()).as_deref() != Some(e.as_str()) {
                        crate::health::event("midi", &format!("input {n} could not be opened ({e})"));
                    }
                }
            }
        }
        // Windows software synth is no controller: never opened (it would take a sound device and
        // play LED messages as notes)
        for i in missing(now.1.len(), |i| outs.iter().any(|(n, _)| *n == now.1[i]), |i| is_synth(&now.1[i])) {
            let n = &now.1[i];
            match win::OutPort::open(i) {
                Ok(p) => outs.push((n.clone(), p)),
                Err(e) => {
                    if said.insert(format!("out:{n}"), e.clone()).as_deref() != Some(e.as_str()) {
                        crate::health::event("midi", &format!("output {n} could not be opened ({e})"));
                    }
                }
            }
        }
        if changed {
            names = now.clone();
            let shown_outs = now.1.into_iter().filter(|n| !is_synth(n)).collect();
            if out.send(Event::Ports { ins: now.0, outs: shown_outs }).is_err() {
                return;
            }
            repaint();
        }
        let deadline = std::time::Instant::now() + RESCAN;
        loop {
            let left = deadline.saturating_duration_since(std::time::Instant::now());
            match rx.recv_timeout(left) {
                Ok(Job::Data(i, m)) => {
                    let (status, d1, d2) = ((m & 0xFF) as u8, ((m >> 8) & 0x7F) as u8, ((m >> 16) & 0x7F) as u8);
                    let (Some((name, _)), Some((src, value))) = (ins.iter().find(|p| p.1.index == i), decode(status, d1, d2)) else { continue };
                    let value14 = decode14(status, d1, d2);
                    crate::ui_controller::Hub::global().midi_ping();
                    if out.send(Event::Msg { port: name.clone(), src, value, value14 }).is_err() {
                        return;
                    }
                    repaint();
                }
                Ok(Job::Send(port, m)) => {
                    for (_, p) in outs.iter().filter(|(n, _)| port.matches(n)) {
                        p.send(m);
                    }
                }
                Ok(Job::SendLong(port, m)) => {
                    for (n, p) in outs.iter().filter(|(n, _)| port.matches(n)) {
                        if let Err(e) = p.send_long(&m) {
                            crate::health::event("midi", &format!("SysEx to {n} failed ({e})"));
                        }
                    }
                }
                Err(RecvTimeoutError::Timeout) => break,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }
}

#[cfg(windows)]
mod win {
    use super::Job;
    use std::sync::mpsc::Sender;

    #[repr(C)]
    struct InCaps {
        mid: u16,
        pid: u16,
        driver_version: u32,
        name: [u16; 32],
        support: u32,
    }
    #[repr(C)]
    struct OutCaps {
        mid: u16,
        pid: u16,
        driver_version: u32,
        name: [u16; 32],
        technology: u16,
        voices: u16,
        notes: u16,
        channel_mask: u16,
        support: u32,
    }
    const CALLBACK_FUNCTION: u32 = 0x0003_0000;
    const CALLBACK_NULL: u32 = 0;
    const MIM_DATA: u32 = 0x3C3;
    const MHDR_DONE: u32 = 1;
    const MIDIERR_STILLPLAYING: u32 = 65;

    /// winmm's MIDIHDR (a long message buffer).
    #[repr(C)]
    struct MidiHdr {
        data: *mut u8,
        len: u32,
        recorded: u32,
        user: usize,
        flags: u32,
        next: *mut MidiHdr,
        reserved: usize,
        offset: u32,
        reserved2: [usize; 8],
    }

    #[link(name = "winmm")]
    unsafe extern "system" {
        fn midiInGetNumDevs() -> u32;
        fn midiInGetDevCapsW(id: usize, caps: *mut InCaps, size: u32) -> u32;
        fn midiInOpen(h: *mut isize, id: u32, callback: usize, instance: usize, flags: u32) -> u32;
        fn midiInStart(h: isize) -> u32;
        fn midiInStop(h: isize) -> u32;
        fn midiInReset(h: isize) -> u32;
        fn midiInClose(h: isize) -> u32;
        fn midiOutGetNumDevs() -> u32;
        fn midiOutGetDevCapsW(id: usize, caps: *mut OutCaps, size: u32) -> u32;
        fn midiOutOpen(h: *mut isize, id: u32, callback: usize, instance: usize, flags: u32) -> u32;
        fn midiOutShortMsg(h: isize, msg: u32) -> u32;
        fn midiOutPrepareHeader(h: isize, hdr: *mut MidiHdr, size: u32) -> u32;
        fn midiOutLongMsg(h: isize, hdr: *mut MidiHdr, size: u32) -> u32;
        fn midiOutUnprepareHeader(h: isize, hdr: *mut MidiHdr, size: u32) -> u32;
        fn midiOutReset(h: isize) -> u32;
        fn midiOutClose(h: isize) -> u32;
    }

    fn name(n: &[u16; 32]) -> String {
        let l = n.iter().position(|&x| x == 0).unwrap_or(n.len());
        String::from_utf16_lossy(&n[..l])
    }

    pub fn in_names() -> Vec<String> {
        // SAFETY: the calls only read device tables and fill the struct they are given.
        unsafe {
            (0..midiInGetNumDevs() as usize)
                .map(|i| {
                    let mut c = InCaps { mid: 0, pid: 0, driver_version: 0, name: [0; 32], support: 0 };
                    if midiInGetDevCapsW(i, &mut c, std::mem::size_of::<InCaps>() as u32) != 0 {
                        return format!("MIDI In {}", i + 1);
                    }
                    name(&c.name)
                })
                .collect()
        }
    }

    pub fn out_names() -> Vec<String> {
        // SAFETY: as in_names.
        unsafe {
            (0..midiOutGetNumDevs() as usize)
                .map(|i| {
                    let mut c = OutCaps { mid: 0, pid: 0, driver_version: 0, name: [0; 32], technology: 0, voices: 0, notes: 0, channel_mask: 0, support: 0 };
                    if midiOutGetDevCapsW(i, &mut c, std::mem::size_of::<OutCaps>() as u32) != 0 {
                        return format!("MIDI Out {}", i + 1);
                    }
                    name(&c.name)
                })
                .collect()
        }
    }

    /// What winmm's callback is given: the port number and where its messages go.
    struct Ctx {
        index: usize,
        tx: Sender<Job>,
    }

    /// winmm calls this on its own thread for every input message; it only forwards short
    /// messages to the MIDI thread (the callback may not call into winmm itself).
    unsafe extern "system" fn input_proc(_h: isize, msg: u32, instance: usize, p1: usize, _p2: usize) {
        if msg == MIM_DATA && instance != 0 {
            // SAFETY: `instance` is the Ctx box of an open port; it is freed only after
            // midiInClose has returned, after which winmm calls no more.
            let ctx = unsafe { &*(instance as *const Ctx) };
            let _ = ctx.tx.send(Job::Data(ctx.index, p1 as u32));
        }
    }

    pub struct InPort {
        pub index: usize,
        h: isize,
        ctx: *mut Ctx,
    }
    // SAFETY: the handle and the box are used only by the MIDI thread that owns the port.
    unsafe impl Send for InPort {}

    impl InPort {
        pub fn open(index: usize, tx: Sender<Job>) -> Result<InPort, String> {
            let ctx = Box::into_raw(Box::new(Ctx { index, tx }));
            let mut h: isize = 0;
            // SAFETY: winmm writes the handle; the callback and its instance stay valid until
            // close (Drop).
            let r = unsafe { midiInOpen(&mut h, index as u32, input_proc as *const () as usize, ctx as usize, CALLBACK_FUNCTION) };
            if r != 0 {
                // SAFETY: the box was not handed to an open port.
                drop(unsafe { Box::from_raw(ctx) });
                return Err(format!("midiInOpen error {r}"));
            }
            // SAFETY: an open handle.
            let r = unsafe { midiInStart(h) };
            let port = InPort { index, h, ctx };
            if r != 0 {
                return Err(format!("midiInStart error {r}"));
            }
            Ok(port)
        }
    }

    impl Drop for InPort {
        fn drop(&mut self) {
            // SAFETY: an open handle, closed once; after midiInClose returns no callback runs,
            // so the box can go.
            unsafe {
                midiInStop(self.h);
                midiInReset(self.h);
                midiInClose(self.h);
                drop(Box::from_raw(self.ctx));
            }
        }
    }

    pub struct OutPort {
        h: isize,
    }
    // SAFETY: used only by the MIDI thread that owns the port.
    unsafe impl Send for OutPort {}

    impl OutPort {
        pub fn open(index: usize) -> Result<OutPort, String> {
            let mut h: isize = 0;
            // SAFETY: winmm writes the handle; no callback.
            let r = unsafe { midiOutOpen(&mut h, index as u32, 0, 0, CALLBACK_NULL) };
            if r != 0 {
                return Err(format!("midiOutOpen error {r}"));
            }
            Ok(OutPort { h })
        }
        pub fn send(&self, msg: u32) {
            // SAFETY: an open handle.
            unsafe {
                midiOutShortMsg(self.h, msg);
            }
        }
        /// A System Exclusive message; waits (at most about a second) until winmm is done with it.
        pub fn send_long(&self, msg: &[u8]) -> Result<(), String> {
            let mut buf = msg.to_vec();
            let mut hdr = MidiHdr { data: buf.as_mut_ptr(), len: buf.len() as u32, recorded: buf.len() as u32, user: 0, flags: 0, next: std::ptr::null_mut(), reserved: 0, offset: 0, reserved2: [0; 8] };
            let size = std::mem::size_of::<MidiHdr>() as u32;
            // SAFETY: an open handle; `hdr` and `buf` outlive the message (we wait for MHDR_DONE
            // and unprepare before they drop).
            unsafe {
                let r = midiOutPrepareHeader(self.h, &mut hdr, size);
                if r != 0 {
                    return Err(format!("midiOutPrepareHeader error {r}"));
                }
                let r = midiOutLongMsg(self.h, &mut hdr, size);
                let mut tries = 0;
                while r == 0 && std::ptr::read_volatile(&hdr.flags) & MHDR_DONE == 0 && tries < 200 {
                    std::thread::sleep(std::time::Duration::from_millis(5));
                    tries += 1;
                }
                while midiOutUnprepareHeader(self.h, &mut hdr, size) == MIDIERR_STILLPLAYING && tries < 400 {
                    std::thread::sleep(std::time::Duration::from_millis(5));
                    tries += 1;
                }
                if r != 0 {
                    return Err(format!("midiOutLongMsg error {r}"));
                }
            }
            drop(buf);
            Ok(())
        }
    }

    impl Drop for OutPort {
        fn drop(&mut self) {
            // SAFETY: an open handle, closed once.
            unsafe {
                midiOutReset(self.h);
                midiOutClose(self.h);
            }
        }
    }
}

#[cfg(not(windows))]
mod win {
    use super::Job;
    use std::sync::mpsc::Sender;
    pub fn in_names() -> Vec<String> {
        Vec::new()
    }
    pub fn out_names() -> Vec<String> {
        Vec::new()
    }
    pub struct InPort {
        pub index: usize,
    }
    impl InPort {
        pub fn open(_i: usize, _tx: Sender<Job>) -> Result<InPort, String> {
            Err("no MIDI on this system".into())
        }
    }
    pub struct OutPort;
    impl OutPort {
        pub fn open(_i: usize) -> Result<OutPort, String> {
            Err("no MIDI on this system".into())
        }
        pub fn send(&self, _m: u32) {}
        pub fn send_long(&self, _m: &[u8]) -> Result<(), String> {
            Err("no MIDI on this system".into())
        }
    }
}

// ---- Traktor .tsi import of Generic MIDI mappings (HV-062) -------------------------------------------

use crate::keyboard::{Assign, Ctl, CtlType, Device, Kind, Mapping, Mode, Target};
use crate::traktor_commands as tc;
use crate::x1::{base64_decode, be32, tsi_chunks, tsi_string, tsi_value};
use std::collections::HashMap;

/// The Traktor commands that set a modifier (Modifier #1-#8).
const TSI_MODIFIERS: std::ops::RangeInclusive<u32> = 2548..=2555;

/// One assignment Traktor's file holds that Harvesta has no equivalent for.
#[derive(Clone, Debug, PartialEq)]
pub struct TsiUnmapped {
    pub section: String,
    pub text: String,
}

/// One Generic MIDI device of a .tsi: its ports and its assignments (with Traktor's section of
/// each command, for the category dialog).
#[derive(Clone, Debug)]
pub struct TsiMidiDevice {
    pub input: Port,
    pub output: Port,
    pub rows: Vec<(String, Assign)>,
    pub unmapped: Vec<TsiUnmapped>,
}

#[derive(Default, Debug)]
pub struct TsiMidi {
    pub devices: Vec<TsiMidiDevice>,
    pub notes: Vec<String>,
}

/// The settings of an assignment (CMAD) as numbers with the comment taken out: the comment's text
/// sits after the 12th number, so what follows it is read from after the text.
fn tsi_cmad(b: &[u8]) -> Option<(Vec<u32>, String)> {
    let mut f: Vec<u32> = (0..12).map(|i| be32(b, i * 4)).collect::<Option<_>>()?;
    let (comment, used) = tsi_string(b.get(48..)?)?;
    f.push(0);
    f.extend(b.get(48 + used..)?.chunks(4).filter(|c| c.len() == 4).map(|c| u32::from_be_bytes([c[0], c[1], c[2], c[3]])));
    Some((f, comment))
}

/// SetValueTo: a whole number for the lists, a float for the faders.
fn tsi_value_to(raw: u32) -> f32 {
    match raw {
        0xFFFF_FFFF => -1.0,
        0..0x0080_0000 => raw as f32,
        _ => f32::from_bits(raw),
    }
}

/// Traktor's Deck Common > Submix slot commands (Slot FX Amount, FX On, Filter Adjust, Filter On,
/// Volume Adjust, Mute On), which also drive a stem deck's stems.
const SLOT_CMDS: [u32; 6] = [232, 239, 249, 250, 251, 259];

/// The Harvesta control for a command number, the value and mode telling the ones that stand
/// for several controls (hotcue 1-8, next / previous, up / down).
fn tsi_ctl(id: u32, mode: u32, value: f32) -> Option<Ctl> {
    if let Some(c) = tc::simple_ctl(id) {
        return Some(c);
    }
    let n = value as i32;
    let dir = match (mode, n) {
        (5, _) | (3, 1) => Some(true),
        (6, _) | (3, -1) => Some(false),
        _ => None,
    };
    Some(match id {
        // the hotcue's number is the value, counted from 0 (Traktor's "HotCue 3" is 2), in Hold
        // (NI's own mappings) or Direct mode; checked in Traktor 4.4.1 on 11 Nov 2026
        2328 if (mode == 3 || mode == 2) && (0..=7).contains(&n) => Ctl::Hotcue(n as u8),
        2331 if (mode == 3 || mode == 2) && (0..=7).contains(&n) => Ctl::DeleteHotcue(n as u8),
        2306 => if dir? { Ctl::NextCue } else { Ctl::PrevCue },
        403 => if dir? { Ctl::SemitoneUp } else { Ctl::SemitoneDown },
        // HV-081 step 5: Deck Flavor Selector (0 Track, 1 Remix, 2 Stem Deck, 3 Live Input)
        2302 => Ctl::StemDeck,
        406 => if dir? { Ctl::TempoBendUp } else { Ctl::TempoBendDown },
        _ => return None,
    })
}

/// Reads the Generic MIDI devices of a Traktor Settings.tsi (the Kontrol X1 is `x1::import_tsi`'s).
pub fn import_tsi_midi(text: &str) -> TsiMidi {
    let mut out = TsiMidi::default();
    let Some(blob) = tsi_value(text, "DeviceIO.Config.Controller").and_then(base64_decode) else {
        out.notes.push("No controller mappings in the file (DeviceIO.Config.Controller).".into());
        return out;
    };
    let top = tsi_chunks(&blob);
    let Some((_, diom)) = top.iter().find(|(t, _)| *t == "DIOM") else { return out };
    for (tag, devs) in tsi_chunks(diom) {
        if tag != "DEVS" || devs.len() < 4 {
            continue;
        }
        for (tag, devi) in tsi_chunks(&devs[4..]) {
            let Some((name, used)) = (tag == "DEVI").then(|| tsi_string(devi)).flatten() else { continue };
            if name.eq_ignore_ascii_case("Generic MIDI") {
                if let Some(d) = tsi_midi_device(&devi[used..], &mut out.notes) {
                    out.devices.push(d);
                }
            } else if name != "Traktor.Kontrol X1" {
                out.notes.push(format!("Traktor device \"{name}\" is not a Generic MIDI device; it was not imported."));
            }
        }
    }
    if out.devices.is_empty() {
        out.notes.push("No Generic MIDI mapping in the file.".into());
    }
    out
}

fn tsi_midi_device(b: &[u8], notes: &mut Vec<String>) -> Option<TsiMidiDevice> {
    let (_, ddat) = tsi_chunks(b).into_iter().find(|(t, _)| *t == "DDAT")?;
    let (mut input, mut output) = (Port::All, Port::None);
    let mut enc: HashMap<String, EncMode> = HashMap::new();
    let mut names: HashMap<u32, String> = HashMap::new();
    let mut raw: Vec<(u32, u32, u32, Vec<u32>, String)> = Vec::new();
    for (tag, body) in tsi_chunks(ddat) {
        match tag {
            // the In port, then the Out port
            "DDPT" => {
                let (i, used) = tsi_string(body)?;
                let o = body.get(used..).and_then(tsi_string).map(|x| x.0).unwrap_or_default();
                input = Port::parse(i.trim());
                output = Port::parse(o.trim());
            }
            // the MIDI definitions (name, encoder mode); the In list has a count before its frames
            "DDDC" => {
                for (t, defs) in tsi_chunks(body) {
                    if t != "DDCI" || defs.len() < 4 {
                        continue;
                    }
                    for (t, d) in tsi_chunks(&defs[4..]) {
                        if let (true, Some((n, used))) = (t == "DCDT", tsi_string(d)) {
                            let m = if be32(d, used + 12) == Some(0) { EncMode::E3F41 } else { EncMode::E7F01 };
                            enc.insert(n, m);
                        }
                    }
                }
            }
            "DDCB" => {
                for (tag, part) in tsi_chunks(body) {
                    if part.len() < 4 {
                        continue;
                    }
                    match tag {
                        "CMAS" => {
                            for (t, cmai) in tsi_chunks(&part[4..]) {
                                if t != "CMAI" {
                                    continue;
                                }
                                let (Some(idx), Some(typ), Some(cmd)) = (be32(cmai, 0), be32(cmai, 4), be32(cmai, 8)) else { continue };
                                let Some((_, cmad)) = tsi_chunks(cmai.get(12..).unwrap_or(&[])).into_iter().find(|(t, _)| *t == "CMAD") else { continue };
                                let Some((f, comment)) = tsi_cmad(cmad) else { continue };
                                raw.push((idx, typ, cmd, f, comment));
                            }
                        }
                        "DCBM" => {
                            for (t, e) in tsi_chunks(&part[4..]) {
                                if let (true, Some(idx), Some((n, _))) = (t == "DCBM", be32(e, 0), e.get(4..).and_then(tsi_string)) {
                                    names.insert(idx, n);
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    let mut dev = TsiMidiDevice { input, output, rows: Vec::new(), unmapped: Vec::new() };
    for (idx, typ, cmd, f, comment) in raw {
        let info = tc::lookup(cmd);
        let section = info.map(|c| c.section).unwrap_or("Unknown commands").to_string();
        let cname = info.map(|c| c.name).unwrap_or("unknown command");
        let mname = names.get(&idx).cloned().unwrap_or_default();
        let enc_mode = enc.get(&mname).copied().unwrap_or(EncMode::E7F01);
        match tsi_assign(cmd, typ, &f, comment, &mname, enc_mode, info.is_some()) {
            Ok(a) => dev.rows.push((section, a)),
            Err(why) => {
                let io = if typ == 1 { "Out" } else { "In" };
                dev.unmapped.push(TsiUnmapped { section, text: format!("{io} {cname} (command {cmd}) on {mname}: {why}") });
            }
        }
    }
    if dev.rows.is_empty() && dev.unmapped.is_empty() {
        notes.push("A Generic MIDI device in the file holds no assignments.".into());
    }
    Some(dev)
}

/// One assignment of the file as a Controller Manager row, or the reason it cannot be one.
fn tsi_assign(cmd: u32, typ: u32, f: &[u32], comment: String, midi_name: &str, enc: EncMode, known: bool) -> Result<Assign, String> {
    let field = |i: usize| f.get(i).copied().unwrap_or(0);
    let src = MidiSrc::parse(midi_name).ok_or_else(|| format!("the MIDI message \"{midi_name}\" is not a note, CC or pitch bend Harvesta reads"))?;
    let (mode, value) = (field(2), tsi_value_to(field(11)));
    // HV-081 step 5: the slot commands drive a stem deck's stems too, but how a .tsi numbers
    // "Deck A > Slot 1" is not known yet (no Traktor file with one has been read)
    if SLOT_CMDS.contains(&cmd) {
        return Err(format!("a stem/slot command (assignment {}): Traktor's slot numbering in a .tsi is not verified yet; map it to Harvesta's Stem Deck > Submix > Stem 1-4 commands by hand", field(3)));
    }
    let Some(ctl) = tsi_ctl(cmd, mode, value) else {
        return Err(if known { "Harvesta has no such command".into() } else { "not in Traktor's command table".into() });
    };
    if typ != 1 && ctl.out_only() {
        return Err("Traktor only has it as an Out command (a readout)".into());
    }
    // the two modifier conditions (command, value): only Modifier #1-#8 can be asked
    let mut cond = [None; 2];
    for (k, (c, v)) in [(13, 15), (16, 18)].into_iter().enumerate() {
        let id = field(c);
        if id == 0 {
            continue;
        }
        if !TSI_MODIFIERS.contains(&id) {
            return Err(format!("it only applies while command {id} is {}; Harvesta's conditions are the modifiers", field(v)));
        }
        cond[k] = Some(((id - 2548) as u8, field(v).min(7) as u8));
    }
    let mut a = if typ == 1 { Assign::out(ctl) } else { Assign::new(ctl) };
    a.midi = Some(src);
    a.comment = comment;
    a.cond = cond;
    a.invert = field(5) == 1;
    a.enc = enc;
    // Assignment: -1 the Device Target, 0-3 the deck A-D or FX unit 1-4
    let deck = field(3);
    a.target = if ctl.is_fx() {
        Target::FxUnit(if deck < 4 { deck as u8 } else { 0 })
    } else if ctl.is_deck() {
        match deck {
            0xFFFF_FFFF => Target::DeviceTarget,
            0..=3 => Target::Deck(deck as usize),
            _ => return Err(format!("it drives a Remix Deck slot (assignment {deck})")),
        }
    } else {
        Target::Global
    };
    if typ == 1 {
        return Ok(a);
    }
    a.ctype = match field(1) {
        1 => CtlType::FaderKnob,
        2 => CtlType::Encoder,
        _ => CtlType::Button,
    };
    if mode == 4 {
        a.ctype = CtlType::Encoder;
    }
    // Soft Takeover (field 6): Direct faders and knobs only
    a.soft = a.ctype == CtlType::FaderKnob && mode == 3 && field(6) == 1;
    if ctl.kind() == Kind::Modifier {
        a.ctype = CtlType::Button;
        // Hold: the modifier is set while the button is held (a SHIFT button); else Direct
        a.mode = if mode == 2 { Mode::Hold } else { Mode::Direct };
        a.value = value.clamp(0.0, 7.0);
        return Ok(a);
    }
    let m = match mode {
        1 => Mode::Toggle,
        2 => Mode::Hold,
        3 => Mode::Direct,
        5 => Mode::Inc,
        6 => Mode::Dec,
        7 => Mode::Reset,
        _ => a.mode,
    };
    if Mode::for_ctl(ctl).contains(&m) {
        a.mode = m;
    }
    if a.mode == Mode::Direct {
        a.value = value;
    }
    // a hotcue's number is in the control itself: the value was only its number
    if matches!(ctl, Ctl::Hotcue(_) | Ctl::DeleteHotcue(_)) {
        a.value = 1.0;
    }
    // Deck Flavor Selector set to a flavour: Stem Deck (2) is on, the others off
    if ctl == Ctl::StemDeck && a.mode == Mode::Direct {
        a.value = if value as i32 == 2 { 1.0 } else { 0.0 };
    }
    // an Effect Selector set to effect N (a list position) is kept as its place along the FX Pre-Selection
    if matches!(ctl, Ctl::FxEffect(_)) && a.mode == Mode::Direct {
        a.value = (value / (crate::fx::ALL_FX.len() - 1) as f32).clamp(0.0, 1.0);
    }
    Ok(a)
}

impl TsiMidi {
    /// Traktor's sections holding assignments, with how many each holds (the dialog's list).
    pub fn sections(&self) -> Vec<(String, usize)> {
        let mut v: Vec<(String, usize)> = Vec::new();
        for d in &self.devices {
            let all = d.rows.iter().map(|r| &r.0).chain(d.unmapped.iter().map(|u| &u.section));
            for s in all {
                match v.iter_mut().find(|x| x.0 == *s) {
                    Some(x) => x.1 += 1,
                    None => v.push((s.clone(), 1)),
                }
            }
        }
        v.sort();
        v
    }

    /// The Controller Manager devices of the chosen sections and the report of what did not come in.
    pub fn build(&self, keep: &dyn Fn(&str) -> bool) -> (Vec<Mapping>, Vec<String>) {
        let (mut maps, mut report) = (Vec::new(), self.notes.clone());
        for (i, d) in self.devices.iter().enumerate() {
            let mut m = Mapping::generic_midi();
            m.name = if self.devices.len() > 1 { format!("Generic MIDI from Traktor {}", i + 1) } else { "Generic MIDI from Traktor".into() };
            m.device = Device::Midi { input: d.input.clone(), output: d.output.clone() };
            m.rows = d.rows.iter().filter(|r| keep(&r.0)).map(|r| r.1.clone()).collect();
            let skipped = d.rows.len() - m.rows.len();
            let lost: Vec<&TsiUnmapped> = d.unmapped.iter().filter(|u| keep(&u.section)).collect();
            report.push(format!("{}: {} assignment(s) imported, {} not imported{}.", m.name, m.rows.len(), lost.len(), if skipped > 0 { format!(", {skipped} left out by the category choice") } else { String::new() }));
            report.extend(lost.iter().map(|u| format!("  {}: {}", u.section, u.text)));
            if d.input != Port::All || d.output != Port::None {
                report.push(format!("  Ports kept from the file: In {}, Out {}; pick the ports of this PC if they differ.", d.input.text(), d.output.text()));
            }
            maps.push(m);
        }
        (maps, report)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keyboard::Io;

    #[test]
    fn sources_read_write_and_name() {
        assert_eq!(decode(0x91, 60, 100), Some((MidiSrc::note(1, 60), 100)));
        assert_eq!(decode(0x81, 60, 64), Some((MidiSrc::note(1, 60), 0)));
        assert_eq!(decode(0xB0, 7, 127), Some((MidiSrc::cc(0, 7), 127)));
        assert_eq!(decode(0xEF, 0, 64).map(|x| x.0.kind), Some(SrcKind::PitchBend));
        assert_eq!(decode(0xF8, 0, 0), None);
        assert_eq!(decode(0xC0, 3, 0), None);
        // Traktor's naming (its list runs C-1 to G9); Harvesta's own files keep note 60 = C3
        assert_eq!(MidiSrc::note(0, 60).text(), "Ch01.Note.C4");
        assert_eq!(MidiSrc::note(15, 1).text(), "Ch16.Note.C#-1");
        assert_eq!(MidiSrc::note(0, 0).text(), "Ch01.Note.C-1");
        assert_eq!(MidiSrc::note(0, 127).text(), "Ch01.Note.G9");
        assert_eq!(MidiSrc::note(0, 60).saved_text(), "Ch01.Note.C3");
        assert_eq!(MidiSrc::parse_saved("Ch01.Note.C3"), Some(MidiSrc::note(0, 60)));
        assert_eq!(MidiSrc::parse("Ch01.Note.C4"), Some(MidiSrc::note(0, 60)));
        assert_eq!(MidiSrc::cc(0, 7).text(), "Ch01.CC.007");
        for s in [MidiSrc::note(0, 60), MidiSrc::note(15, 1), MidiSrc::note(3, 127), MidiSrc::cc(9, 0), MidiSrc { kind: SrcKind::PitchBend, ch: 2, num: 0 }] {
            assert_eq!(MidiSrc::parse(&s.text()), Some(s), "{}", s.text());
        }
        assert_eq!(MidiSrc::parse("Ch17.CC.001"), None);
        assert_eq!(MidiSrc::parse("Ch01.CC.200"), None);
        // LEDs out: note on with the value as velocity, CC, both on the row's channel
        assert_eq!(encode(MidiSrc::note(1, 60), 127), 0x91 | 60 << 8 | 127 << 16);
        assert_eq!(encode(MidiSrc::cc(0, 7), 0), 0xB0 | 7 << 8);
        let m = encode(MidiSrc::cc(2, 9), 99);
        assert_eq!(decode((m & 0xFF) as u8, (m >> 8) as u8, (m >> 16) as u8), Some((MidiSrc::cc(2, 9), 99)));
    }

    // ---- HV-062: the .tsi import ----

    fn frame(tag: &str, body: &[u8]) -> Vec<u8> {
        let mut v = tag.as_bytes().to_vec();
        v.extend((body.len() as u32).to_be_bytes());
        v.extend(body);
        v
    }
    fn ustr(s: &str) -> Vec<u8> {
        let mut v = (s.encode_utf16().count() as u32).to_be_bytes().to_vec();
        for u in s.encode_utf16() {
            v.extend(u.to_be_bytes());
        }
        v
    }
    fn b64(b: &[u8]) -> String {
        const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut s = String::new();
        for c in b.chunks(3) {
            let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
            for k in 0..4 {
                if k <= c.len() {
                    s.push(A[(n >> (18 - 6 * k) & 63) as usize] as char);
                } else {
                    s.push('=');
                }
            }
        }
        s
    }
    /// A CMAI: binding, In / Out, command, and the settings (CMAD) from the named fields.
    fn cmai(idx: u32, typ: u32, cmd: u32, ctype: u32, mode: u32, deck: u32, value: u32, comment: &str, conds: [u32; 2]) -> Vec<u8> {
        let mut f = vec![4, ctype, mode, deck, 0, 0, 0, 0x40A0_0000, 0, 0, 1, value];
        let mut d: Vec<u8> = f.drain(..).flat_map(|x: u32| x.to_be_bytes()).collect();
        d.extend(ustr(comment));
        let mut rest = vec![0u32; 17];
        rest[0] = conds[0]; // field 13
        rest[2] = if conds[0] != 0 { 1 } else { 0 }; // field 15
        rest[3] = conds[1]; // field 16
        rest[5] = if conds[1] != 0 { 2 } else { 0 }; // field 18
        d.extend(rest.iter().flat_map(|x| x.to_be_bytes()));
        let mut v = [idx, typ, cmd].iter().flat_map(|x| x.to_be_bytes()).collect::<Vec<u8>>();
        v.extend(frame("CMAD", &d));
        frame("CMAI", &v)
    }
    fn counted(items: Vec<Vec<u8>>) -> Vec<u8> {
        let mut v = (items.len() as u32).to_be_bytes().to_vec();
        v.extend(items.concat());
        v
    }
    /// A .tsi holding one Generic MIDI device (the rows: binding name, then the CMAI).
    fn generic_tsi(binds: &[(u32, &str, u32)], maps: Vec<Vec<u8>>) -> String {
        let defs: Vec<Vec<u8>> = binds
            .iter()
            .map(|(_, n, enc)| {
                let mut d = ustr(n);
                d.extend([5u32, 0, 0x3F80_0000, *enc, 0xFFFF_FFFF].iter().flat_map(|x| x.to_be_bytes()));
                frame("DCDT", &d)
            })
            .collect();
        let dddc = frame("DDCI", &counted(defs));
        let bm: Vec<Vec<u8>> = binds.iter().map(|(i, n, _)| frame("DCBM", &[i.to_be_bytes().to_vec(), ustr(n)].concat())).collect();
        let ddcb = [frame("CMAS", &counted(maps)), frame("DCBM", &counted(bm))].concat();
        let ddat = [frame("DDPT", &[ustr("Launch Control"), ustr("None")].concat()), frame("DDDC", &dddc), frame("DDCB", &ddcb)].concat();
        let devi = frame("DEVI", &[ustr("Generic MIDI"), frame("DDAT", &ddat)].concat());
        let diom = frame("DIOM", &[frame("DIOI", &1u32.to_be_bytes()), frame("DEVS", &counted(vec![devi]))].concat());
        format!("<Entry Name=\"DeviceIO.Config.Controller\" Type=\"3\" Value=\"{}\"></Entry>", b64(&diom))
    }

    #[test]
    fn tsi_generic_midi_import() {
        let binds = [(1, "Ch01.Note.C4", 0), (2, "Ch02.CC.007", 0), (3, "Ch01.CC.016", 0), (4, "Ch01.Note.D4", 0), (5, "Ch03.Note.E4", 0), (6, "Ch01.Note.F4", 0), (7, "Ch01.Note.G4", 0)];
        let maps = vec![
            cmai(1, 0, 100, 0, 1, 0xFFFF_FFFF, 0, "", [0, 0]),       // Play/Pause toggle, Device Target
            cmai(2, 0, 102, 1, 3, 1, 0, "volume B", [0, 0]),          // Volume fader, Deck B, with a comment
            cmai(3, 0, 2196, 2, 4, 0, 0, "", [2549, 0]),              // Loop size encoder, with M2
            cmai(4, 0, 2328, 0, 3, 0, 2, "", [0, 0]),                 // HotCue 3 (Direct, value 2: counted from 0)
            cmai(5, 0, 321, 0, 1, 0, 0, "", [0, 0]),                  // FX Unit 1 On
            cmai(6, 0, 2798, 0, 0, 0, 0, "", [0, 0]),                 // Analyze Loaded Track: no Harvesta command
            cmai(7, 1, 100, 65535, 8, 0, 0, "", [0, 0]),              // Out: Play LED
            cmai(1, 0, 206, 0, 2, 0, 0, "", [2288, 0]),               // condition on a non-modifier command
            cmai(1, 0, 999_999, 0, 2, 0, 0, "", [0, 0]),              // not in the table
        ];
        let imp = import_tsi_midi(&generic_tsi(&binds, maps));
        assert_eq!(imp.devices.len(), 1, "{:?}", imp.notes);
        let d = &imp.devices[0];
        assert_eq!((d.input.clone(), d.output.clone()), (Port::Name("Launch Control".into()), Port::None));
        assert_eq!(d.rows.len(), 6);
        let (play, vol, size, hot, fx, led) = (&d.rows[0].1, &d.rows[1].1, &d.rows[2].1, &d.rows[3].1, &d.rows[4].1, &d.rows[5].1);
        assert_eq!((play.ctl, play.mode, play.target, play.midi, play.io), (Ctl::PlayPause, Mode::Toggle, Target::DeviceTarget, Some(MidiSrc::note(0, 60)), Io::In));
        assert_eq!((vol.ctl, vol.ctype, vol.target, vol.midi, vol.comment.as_str()), (Ctl::Volume, CtlType::FaderKnob, Target::Deck(1), Some(MidiSrc::cc(1, 7)), "volume B"));
        assert_eq!((size.ctl, size.ctype, size.cond[0], size.enc), (Ctl::LoopSize, CtlType::Encoder, Some((1, 1)), EncMode::E3F41));
        assert_eq!((hot.ctl, hot.mode, hot.value), (Ctl::Hotcue(2), Mode::Direct, 1.0));
        assert_eq!((fx.ctl, fx.target), (Ctl::FxUnitOn(0), Target::Deck(0)));
        assert_eq!((led.io, led.ctl, led.midi), (Io::Out, Ctl::PlayPause, Some(MidiSrc::note(0, 67))));
        // the rest is listed, none silently dropped
        assert_eq!(d.unmapped.len(), 3);
        let all: String = d.unmapped.iter().map(|u| u.text.clone()).collect::<Vec<_>>().join("\n");
        assert!(all.contains("command 2798") && all.contains("no such command"), "{all}");
        assert!(all.contains("command 2288"), "{all}");
        assert!(all.contains("command 999999") && all.contains("not in Traktor's command table"), "{all}");
        // the category dialog's sections
        let secs = imp.sections();
        assert!(secs.iter().any(|s| s.0 == "Mixer") && secs.iter().any(|s| s.0 == "Deck Common"));
        let (maps, report) = imp.build(&|s| s != "Mixer");
        assert_eq!(maps.len(), 1);
        assert!(maps[0].is_midi() && maps[0].rows.iter().all(|r| r.ctl != Ctl::Volume));
        assert!(report.join("\n").contains("left out by the category choice"));
        let (all_maps, _) = imp.build(&|_| true);
        assert_eq!(all_maps[0].rows.len(), 6);
    }

    #[test]
    fn tsi_deck_flavor_imports_and_slot_commands_say_why_not() {
        // HV-081 step 5: Deck Flavor Selector set to Stem Deck (2) / Track Deck (0), toggled; a
        // Slot Volume Adjust (Traktor's slot numbering in a .tsi is not verified yet)
        let binds = [(1, "Ch01.Note.C3", 0), (2, "Ch01.Note.D3", 0), (3, "Ch01.Note.E3", 0), (4, "Ch01.CC.020", 0)];
        let maps = vec![
            cmai(1, 0, 2302, 0, 3, 1, 2, "", [0, 0]),
            cmai(2, 0, 2302, 0, 3, 0, 0, "", [0, 0]),
            cmai(3, 0, 2302, 0, 1, 2, 0, "", [0, 0]),
            cmai(4, 0, 251, 1, 3, 4, 0, "", [0, 0]),
        ];
        let imp = import_tsi_midi(&generic_tsi(&binds, maps));
        let d = &imp.devices[0];
        let got: Vec<(Ctl, Target, Mode, f32)> = d.rows.iter().map(|r| (r.1.ctl, r.1.target, r.1.mode, r.1.value)).collect();
        assert_eq!(got[0], (Ctl::StemDeck, Target::Deck(1), Mode::Direct, 1.0));
        assert_eq!(got[1], (Ctl::StemDeck, Target::Deck(0), Mode::Direct, 0.0));
        assert_eq!((got[2].0, got[2].1, got[2].2), (Ctl::StemDeck, Target::Deck(2), Mode::Toggle));
        assert_eq!(d.rows.len(), 3);
        assert_eq!(d.unmapped.len(), 1);
        assert!(d.unmapped[0].text.contains("slot numbering"), "{:?}", d.unmapped);
    }

    #[test]
    fn tsi_fx_selectors_and_alternate_fx_buttons_map() {
        let binds = [(1, "Ch01.Note.C3", 0), (2, "Ch01.CC.016", 0), (3, "Ch01.Note.D3", 0)];
        let maps = vec![
            cmai(1, 0, 329, 0, 3, 0, 4, "", [0, 0]),   // Effect 1 Selector, Direct 4, FX unit 1
            cmai(2, 0, 331, 2, 5, 1, 0, "", [0, 0]),   // Effect 2 Selector encoder, FX unit 2
            cmai(3, 0, 332, 0, 6, 2, 0, "", [0, 0]),   // Effect 3 Selector, Dec, FX unit 3
            cmai(1, 0, 330, 0, 5, 0, 0, "", [0, 0]),
            cmai(2, 0, 362, 2, 5, 0, 0, "", [0, 0]),
            cmai(3, 0, 363, 2, 6, 0, 0, "", [0, 0]),
            cmai(1, 0, 364, 0, 5, 3, 0, "", [0, 0]),
            cmai(1, 0, 346, 0, 1, 0, 0, "", [0, 0]),   // Button 1 (alternate number)
            cmai(2, 0, 353, 0, 1, 1, 0, "", [0, 0]),
            cmai(3, 0, 355, 0, 1, 1, 0, "", [0, 0]),
            cmai(1, 0, 370, 0, 1, 1, 0, "", [0, 0]),
        ];
        let imp = import_tsi_midi(&generic_tsi(&binds, maps));
        let d = &imp.devices[0];
        assert!(d.unmapped.is_empty(), "{:?}", d.unmapped);
        let got: Vec<(Ctl, Target)> = d.rows.iter().map(|r| (r.1.ctl, r.1.target)).collect();
        assert_eq!(
            got,
            vec![
                (Ctl::FxEffect(0), Target::FxUnit(0)),
                (Ctl::FxEffect(1), Target::FxUnit(1)),
                (Ctl::FxEffect(2), Target::FxUnit(2)),
                (Ctl::FxEffect(0), Target::FxUnit(0)),
                (Ctl::FxEffect(0), Target::FxUnit(0)),
                (Ctl::FxEffect(1), Target::FxUnit(0)),
                (Ctl::FxEffect(2), Target::FxUnit(3)),
                (Ctl::FxButton(0), Target::FxUnit(0)),
                (Ctl::FxButton(0), Target::FxUnit(1)),
                (Ctl::FxButton(2), Target::FxUnit(1)),
                (Ctl::FxButton(0), Target::FxUnit(1)),
            ]
        );
        // Direct 4 on a selector is list place 4 of the pre-selection; an encoder steps; a Dec button steps back
        let (direct, enc, dec) = (&d.rows[0].1, &d.rows[1].1, &d.rows[2].1);
        assert_eq!((direct.mode, direct.ctype), (Mode::Direct, CtlType::Button));
        assert!((direct.value - 4.0 / (crate::fx::ALL_FX.len() - 1) as f32).abs() < 1e-6);
        assert_eq!((enc.ctype, enc.mode), (CtlType::Encoder, Mode::Inc));
        assert_eq!(dec.mode, Mode::Dec);
        // they keep their name in the mapping file
        assert_eq!(Ctl::from_key(&Ctl::FxEffect(1).key()), Some(Ctl::FxEffect(1)));
        assert_eq!(Ctl::FxEffect(2).name(), "Effect 3 Selector");
    }

    #[test]
    fn tsi_out_only_readouts_import_as_out_rows_only() {
        let binds = [(1, "Ch01.Note.C3", 0), (2, "Ch01.Note.D3", 0), (3, "Ch01.Note.E3", 0)];
        let maps = vec![
            cmai(1, 1, 203, 65535, 8, 0, 0, "", [0, 0]),  // Out: Is In Active Loop, deck A
            cmai(2, 1, 2591, 65535, 8, 1, 0, "", [0, 0]), // Out: Deck Is Loaded, deck B
            cmai(3, 1, 2349, 65535, 8, 0, 0, "", [0, 0]), // Out: Flux State
            cmai(1, 0, 203, 0, 1, 0, 0, "", [0, 0]),      // an In row for a readout: not possible
            cmai(2, 1, 2712, 65535, 8, 0, 0, "", [0, 0]),
            cmai(3, 1, 2703, 65535, 8, 0, 0, "", [0, 0]),
        ];
        let imp = import_tsi_midi(&generic_tsi(&binds, maps));
        let d = &imp.devices[0];
        let got: Vec<(Io, Ctl, Target)> = d.rows.iter().map(|r| (r.1.io, r.1.ctl, r.1.target)).collect();
        assert_eq!(
            got,
            vec![
                (Io::Out, Ctl::LoopInside, Target::Deck(0)),
                (Io::Out, Ctl::DeckLoaded, Target::Deck(1)),
                (Io::Out, Ctl::Flux, Target::Deck(0)),
                (Io::Out, Ctl::DeckLevel, Target::Deck(0)),
                (Io::Out, Ctl::MasterLevel, Target::Global),
            ]
        );
        assert_eq!(d.unmapped.len(), 1);
        assert!(d.unmapped[0].text.contains("only has it as an Out command"), "{}", d.unmapped[0].text);
    }

    #[test]
    fn tsi_x1_files_have_no_generic_midi_and_their_60_commands_resolve() {
        for text in [
            include_str!("../../reference/baseline/laptop/traktor-3.11.1/Traktor Settings.tsi"),
            include_str!("../../reference/baseline/laptop/traktor-4.0.0/Traktor Settings.tsi"),
        ] {
            let imp = import_tsi_midi(text);
            assert!(imp.devices.is_empty());
            assert!(!imp.notes.iter().any(|n| n.contains("is not a Generic MIDI")), "{:?}", imp.notes);
            // every command number of the X1 mappings is in the table
            let blob = base64_decode(tsi_value(text, "DeviceIO.Config.Controller").unwrap()).unwrap();
            let mut ids = std::collections::BTreeSet::new();
            let diom = tsi_chunks(&blob).into_iter().find(|c| c.0 == "DIOM").unwrap().1;
            for (_, devs) in tsi_chunks(diom).into_iter().filter(|c| c.0 == "DEVS") {
                for (_, devi) in tsi_chunks(&devs[4..]).into_iter().filter(|c| c.0 == "DEVI") {
                    let (_, used) = tsi_string(devi).unwrap();
                    let ddat = tsi_chunks(&devi[used..]).into_iter().find(|c| c.0 == "DDAT").unwrap().1;
                    for (_, ddcb) in tsi_chunks(ddat).into_iter().filter(|c| c.0 == "DDCB") {
                        for (_, cmas) in tsi_chunks(ddcb).into_iter().filter(|c| c.0 == "CMAS") {
                            for (_, cmai) in tsi_chunks(&cmas[4..]) {
                                ids.insert(be32(cmai, 8).unwrap());
                            }
                        }
                    }
                }
            }
            assert_eq!(ids.len(), 60);
            for id in ids {
                assert!(tc::lookup(id).is_some(), "command {id} is not in the table");
            }
        }
    }

    #[test]
    fn encoder_modes_are_the_two_the_manual_lists() {
        // Controller Manager > Encoder > Enc.-Mode offers 7Fh/01h (standard) and 3Fh/41h, no others
        assert_eq!(ENC_MODES.len(), 2);
        assert_eq!(ENC_MODES.map(|m| m.name()), ["7Fh/01h", "3Fh/41h"]);
        assert_eq!(EncMode::from_name("anything else"), EncMode::E7F01, "7Fh/01h is the default");
        for k in 1..=63i32 {
            // 7Fh/01h: k ticks forward is k, k ticks back is 128 - k
            assert_eq!(EncMode::E7F01.delta(k as u8), k);
            assert_eq!(EncMode::E7F01.delta((128 - k) as u8), -k);
            // 3Fh/41h: 40h is still, forward 41h.., back 3Fh..
            assert_eq!(EncMode::E3F41.delta((64 + k) as u8), k);
            assert_eq!(EncMode::E3F41.delta((64 - k) as u8), -k);
        }
        assert_eq!(EncMode::E7F01.delta(0), 0);
        // an encoder row keeps its mode in the mapping file
        let mut m = Mapping::generic_midi();
        for mode in ENC_MODES {
            let mut a = Assign::new(Ctl::LoopSize);
            a.ctype = CtlType::Encoder;
            a.enc = mode;
            a.midi = Some(MidiSrc::cc(0, 20));
            m.rows.push(a);
        }
        let back = Mapping::parse_all(&m.to_text());
        assert_eq!(back[0].rows.iter().map(|r| r.enc).collect::<Vec<_>>(), ENC_MODES.to_vec());
    }

    #[test]
    fn encoders_ports_and_names() {
        assert_eq!(EncMode::E7F01.delta(1), 1);
        assert_eq!(EncMode::E7F01.delta(3), 3);
        assert_eq!(EncMode::E7F01.delta(127), -1);
        assert_eq!(EncMode::E7F01.delta(125), -3);
        assert_eq!(EncMode::E3F41.delta(65), 1);
        assert_eq!(EncMode::E3F41.delta(63), -1);
        assert_eq!(EncMode::E3F41.delta(64), 0);
        for m in ENC_MODES {
            assert_eq!(EncMode::from_name(m.name()), m);
        }
        assert!(Port::All.matches("X") && !Port::None.matches("X") && Port::Name("X".into()).matches("X") && !Port::Name("Y".into()).matches("X"));
        for p in [Port::All, Port::None, Port::Name("Launch Control".into())] {
            assert_eq!(Port::parse(&p.text()), p);
        }
        assert_eq!(unique_names(vec!["A".into(), "B".into(), "A".into(), "A".into()]), vec!["A", "B", "A #2", "A #3"]);
        assert!(is_synth("Microsoft GS Wavetable Synth") && !is_synth("Xone:DB2"));
    }

    #[test]
    fn ports_not_open_yet_are_tried_again_on_every_pass_and_the_synth_never() {
        // ports 0 and 2 are open, 1 failed earlier (another program had it), 3 is the synth
        let open = [0usize, 2];
        assert_eq!(missing(4, |i| open.contains(&i), |i| i == 3), vec![1]);
        // once it is open nothing is left to try
        let open = [0usize, 1, 2];
        assert!(missing(4, |i| open.contains(&i), |i| i == 3).is_empty());
        // a list that grew: the new port is tried
        assert_eq!(missing(5, |i| open.contains(&i), |i| i == 3), vec![4]);
    }

    #[test]
    fn the_thread_starts_and_lists_ports() {
        // whatever this PC has (often no MIDI device): the thread reports its port lists
        let (tx, rx) = channel();
        let _m = Midi::start(tx, Arc::new(|| {})).expect("thread");
        match rx.recv_timeout(Duration::from_secs(5)) {
            Ok(Event::Ports { ins, outs }) => {
                assert_eq!(ins.len(), unique_names(ins.clone()).len());
                let _ = outs;
            }
            other => panic!("{other:?}"),
        }
    }
}

/// Lock-free bridge that forwards decoded MIDI controller actions straight into `combine_engine::cmd_ring`.
pub fn push_midi_command(
    tx: &mut combine_engine::cmd_ring::CommandTx,
    seq: u64,
    ts_ns: u64,
    cmd: combine_api::ControllerCommand,
) -> Result<(), combine_api::EngineError> {
    tx.try_send(combine_api::CommandEnvelope::new(
        seq,
        combine_api::TimestampNs(ts_ns),
        combine_api::CommandSource::Controller,
        cmd,
    ))
}

#[cfg(test)]
mod midi_cmd_ring_tests {
    use super::*;
    use combine_api::{ControllerCommand, DeckId};

    #[test]
    fn midi_cmd_ring_bridge() {
        let (mut tx, mut rx) = combine_engine::cmd_ring::channel(16);
        push_midi_command(&mut tx, 1, 500, ControllerCommand::ChannelFader(DeckId::A, 0.5)).unwrap();
        let mut eng = crate::engine::Engine::new(44100.0);
        eng.drain_cmd_ring(&mut rx);
        assert!((eng.decks[0].volume - 0.5).abs() < 1e-6);
    }
}
