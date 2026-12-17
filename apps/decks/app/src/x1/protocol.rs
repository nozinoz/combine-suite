use super::*;

// ---- protocol ------------------------------------------------------------------------------------

/// NI's device interface for the X1 MK1 (SetupDi enumerates one per unit).
pub const IFACE_GUID: (u32, u16, u16, [u8; 8]) = (0x6126_01DB, 0x4776, 0x4127, [0xBA, 0xB5, 0xD8, 0x4B, 0x86, 0x44, 0xE5, 0x30]);
/// IOCTLs of NI's driver (device type 0x8089).
pub const IOCTL_START: u32 = 0x8089_2008;
pub const IOCTL_COMMAND: u32 = 0x8089_2018;
pub const IOCTL_READ_FIRST: u32 = 0x8089_2044;
pub const IOCTL_READ: u32 = 0x8089_200C;
/// The value IOCTL_START takes before the reports start.
pub const START_VALUE: u32 = 10;
/// The command that starts the unit's automatic reports.
pub const AUTO_MESSAGE: [u8; 4] = [0x0B, 0xFF, 0x02, 0x05];
/// The LED command byte, followed by one brightness value (0-127) per LED.
pub const LED_COMMAND: u8 = 0x0C;
pub const NLEDS: usize = 31;
/// Message ids: buttons and encoders (report bytes 1-7), knobs (report bytes 8-23).
pub const MSG_BUTTONS: u8 = 0x04;
pub const MSG_KNOBS: u8 = 0x03;
/// Raw knob range seen on both units (5 Nov capture: lows 0-23, highs 4069-4092); the ends are
/// trimmed so every knob reaches 0 and 100 %.
pub const KNOB_LO: f32 = 30.0;
pub const KNOB_HI: f32 = 4060.0;
/// Raw change a knob must make before it counts (against jitter; **estimated**).
pub const KNOB_HYST: u16 = 4;
/// Turning an encoder clockwise counts its 4-bit counter up. The guided capture suggested down,
/// but on the laptop (8 Nov, HV-065) clockwise moved the browser up, so the capture's first turn
/// was anticlockwise.
pub const CW_COUNTS_DOWN: bool = false;

/// Left or right half of a unit.
pub type Side = usize;
pub const LEFT: Side = 0;
pub const RIGHT: Side = 1;

/// The eight bottom buttons of a half (they double as hotcues 1-8, in this order).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Tb {
    In,
    Out,
    BeatBack,
    BeatFwd,
    Cue,
    Cup,
    Play,
    Sync,
}
pub const TRANSPORT: [Tb; 8] = [Tb::In, Tb::Out, Tb::BeatBack, Tb::BeatFwd, Tb::Cue, Tb::Cup, Tb::Play, Tb::Sync];
impl Tb {
    /// Hotcue slot (0-7) in the HOTCUE layer.
    pub fn hotcue(self) -> usize {
        TRANSPORT.iter().position(|&t| t == self).unwrap_or(0)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Button {
    FxOn(Side),
    /// FX button 1-3 (0-2).
    Fx(Side, usize),
    /// FX assign 1-2 (0-1) of the half's deck.
    Assign(Side, usize),
    Transport(Side, Tb),
    BrowsePush(Side),
    LoopPush(Side),
    Shift,
    Hotcue,
}

/// Button bit (report bytes 1-5, least significant bit first) of each control, from the 5 Nov
/// guided capture (the same on both units).
pub const BUTTON_BITS: [(u8, Button); 34] = [
    (0, Button::Transport(LEFT, Tb::Play)),
    (1, Button::Transport(LEFT, Tb::Cue)),
    (2, Button::Transport(LEFT, Tb::BeatBack)),
    (3, Button::Transport(LEFT, Tb::Out)),
    (8, Button::Assign(LEFT, 1)),
    (9, Button::Assign(LEFT, 0)),
    (12, Button::Transport(RIGHT, Tb::In)),
    (13, Button::Transport(RIGHT, Tb::BeatFwd)),
    (14, Button::Transport(RIGHT, Tb::Cup)),
    (15, Button::Transport(RIGHT, Tb::Sync)),
    (16, Button::Transport(RIGHT, Tb::Play)),
    (17, Button::Transport(RIGHT, Tb::Cue)),
    (18, Button::Transport(RIGHT, Tb::BeatBack)),
    (19, Button::Transport(RIGHT, Tb::Out)),
    (20, Button::Transport(LEFT, Tb::In)),
    (21, Button::Transport(LEFT, Tb::BeatFwd)),
    (22, Button::Transport(LEFT, Tb::Cup)),
    (23, Button::Transport(LEFT, Tb::Sync)),
    (24, Button::BrowsePush(LEFT)),
    (25, Button::BrowsePush(RIGHT)),
    (26, Button::LoopPush(LEFT)),
    (27, Button::LoopPush(RIGHT)),
    (28, Button::FxOn(LEFT)),
    (29, Button::Fx(LEFT, 0)),
    (30, Button::Fx(LEFT, 1)),
    (31, Button::Fx(LEFT, 2)),
    (32, Button::FxOn(RIGHT)),
    (33, Button::Fx(RIGHT, 0)),
    (34, Button::Fx(RIGHT, 1)),
    (35, Button::Fx(RIGHT, 2)),
    (36, Button::Shift),
    (37, Button::Assign(RIGHT, 1)),
    (38, Button::Assign(RIGHT, 0)),
    (39, Button::Hotcue),
];

pub fn button_of_bit(bit: u8) -> Option<Button> {
    BUTTON_BITS.iter().find(|(b, _)| *b == bit).map(|(_, c)| *c)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Encoder {
    Browse(Side),
    Loop(Side),
}
/// Encoder per counter nibble (report byte 6 low, 6 high, 7 low, 7 high).
pub const ENCODERS: [Encoder; 4] = [Encoder::Browse(LEFT), Encoder::Browse(RIGHT), Encoder::Loop(LEFT), Encoder::Loop(RIGHT)];

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Knob {
    DryWet(Side),
    /// FX knob 1-3 (0-2).
    Fx(Side, usize),
}
/// Knob per 16-bit word of the knob message.
pub const KNOBS: [Knob; 8] = [
    Knob::Fx(RIGHT, 1),
    Knob::Fx(RIGHT, 0),
    Knob::DryWet(RIGHT),
    Knob::Fx(RIGHT, 2),
    Knob::DryWet(LEFT),
    Knob::Fx(LEFT, 2),
    Knob::Fx(LEFT, 0),
    Knob::Fx(LEFT, 1),
];
impl Knob {
    /// 0-7: side * 4 + (dry/wet 0, knobs 1-3).
    pub(crate) fn index(self) -> usize {
        match self {
            Knob::DryWet(s) => s.min(1) * 4,
            Knob::Fx(s, i) => s.min(1) * 4 + 1 + i.min(2),
        }
    }
}

/// A control event of one unit.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Input {
    Button(Button, bool),
    /// Steps, positive clockwise.
    Encoder(Encoder, i32),
    /// Position 0..1.
    Knob(Knob, f32),
}

/// Signed change of a 4-bit counter (-8..7), so a wrap from 15 to 0 is one step up.
pub fn counter_delta(old: u8, new: u8) -> i32 {
    ((new as i32 - old as i32 + 8).rem_euclid(16)) - 8
}

pub fn knob_value(raw: u16) -> f32 {
    ((raw as f32 - KNOB_LO) / (KNOB_HI - KNOB_LO)).clamp(0.0, 1.0)
}

/// Turns the driver's messages into control events. Each message carries the full state of its
/// half of the report, so the first one is the baseline (a button already held when the unit
/// connects does nothing until it is let go and pressed again).
#[derive(Default)]
pub struct Parser {
    pub(crate) buttons: Option<u64>,    pub(crate) enc: Option<[u8; 4]>,    pub(crate) knobs: [Option<u16>; 8],}

impl Parser {
    /// One message (`04` + 7 bytes or `03` + 16 bytes); anything else is ignored.
    pub fn message(&mut self, msg: &[u8], out: &mut Vec<Input>) {
        match msg.first() {
            Some(&MSG_BUTTONS) if msg.len() >= 8 => {
                let b = msg[1] as u64 | (msg[2] as u64) << 8 | (msg[3] as u64) << 16 | (msg[4] as u64) << 24 | (msg[5] as u64) << 32;
                if let Some(old) = self.buttons {
                    let diff = old ^ b;
                    for bit in 0..40u8 {
                        if diff >> bit & 1 == 1 {
                            if let Some(c) = button_of_bit(bit) {
                                out.push(Input::Button(c, b >> bit & 1 == 1));
                            }
                        }
                    }
                }
                self.buttons = Some(b);
                let enc = [msg[6] & 15, msg[6] >> 4, msg[7] & 15, msg[7] >> 4];
                if let Some(old) = self.enc {
                    for j in 0..4 {
                        let d = counter_delta(old[j], enc[j]);
                        if d != 0 {
                            out.push(Input::Encoder(ENCODERS[j], if CW_COUNTS_DOWN { -d } else { d }));
                        }
                    }
                }
                self.enc = Some(enc);
            }
            Some(&MSG_KNOBS) if msg.len() >= 17 => {
                for w in 0..8 {
                    let v = (msg[1 + 2 * w] as u16) << 8 | msg[2 + 2 * w] as u16;
                    let moved = match self.knobs[w] {
                        None => true,
                        // and an end reached by a small move still counts, so 0 and 100 % are reachable
                        Some(old) => {
                            let (nv, ov) = (knob_value(v), knob_value(old));
                            old.abs_diff(v) >= KNOB_HYST || (nv != ov && (nv == 0.0 || nv == 1.0))
                        }
                    };
                    if moved {
                        self.knobs[w] = Some(v);
                        out.push(Input::Knob(KNOBS[w], knob_value(v)));
                    }
                }
            }
            _ => {}
        }
    }
}

pub(crate) fn known_message(m: &[u8]) -> bool {    matches!(m.first(), Some(&MSG_BUTTONS) if m.len() >= 8) || matches!(m.first(), Some(&MSG_KNOBS) if m.len() >= 17)
}

/// The first read's batch: u32 count, then per record a u32 length, a u64 timestamp and the
/// message. Whether the length counts the 12-byte record head is not proven, so both readings are
/// tried; a batch neither explains gives nothing (the next messages carry the full state anyway).
pub fn batch_messages(buf: &[u8]) -> Vec<Vec<u8>> {
    let u32_at = |i: usize| buf.get(i..i + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
    let Some(count) = u32_at(0) else { return Vec::new() };
    for head_in_len in [false, true] {
        let mut out = Vec::new();
        let mut i = 4;
        let mut ok = true;
        for _ in 0..count.min(256) {
            let Some(len) = u32_at(i) else {
                ok = false;
                break;
            };
            let len = if head_in_len { len.saturating_sub(12) } else { len };
            let (a, b) = (i + 12, i + 12 + len);
            match buf.get(a..b) {
                Some(m) if known_message(m) => out.push(m.to_vec()),
                _ => {
                    ok = false;
                    break;
                }
            }
            i = b;
        }
        if ok {
            return out;
        }
    }
    Vec::new()
}

/// What one read returned: one message, or (if it does not look like one) a batch.
pub fn read_messages(buf: &[u8], first: bool) -> Vec<Vec<u8>> {
    if !first && known_message(buf) {
        return vec![buf.to_vec()];
    }
    let b = batch_messages(buf);
    if b.is_empty() && known_message(buf) { vec![buf.to_vec()] } else { b }
}

/// The unit's serial from its interface path (`\\?\usb#vid_17cc&pid_2305#sn-koqmmts7_____#{...}`).
pub fn serial_of_path(path: &str) -> Option<String> {
    let p = path.to_ascii_lowercase();
    if !p.contains("vid_17cc&pid_2305") {
        return None;
    }
    let seg = match p.find("#sn-") {
        Some(i) => &p[i + 4..],
        None => p.split('#').nth(2)?,
    };
    let s: String = seg.chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
    (!s.is_empty()).then(|| s.to_ascii_uppercase())
}

/// The LED command for a frame.
pub fn led_command(frame: &[u8; NLEDS]) -> Vec<u8> {
    let mut v = Vec::with_capacity(NLEDS + 1);
    v.push(LED_COMMAND);
    v.extend(frame.iter().map(|&b| b.min(127)));
    v
}

// ---- units and their decks -----------------------------------------------------------------------

/// The user's units (Traktor "Default Setups": 1st X1 A+C, 2nd X1 B+D): left and right deck.
pub const UNIT_PAIRS: [(&str, [usize; 2]); 2] = [("KOQMMTS7", [0, 2]), ("MX0P8RO2", [1, 3])];
pub(crate) const PAIRS: [[usize; 2]; 2] = [[0, 2], [1, 3]];
/// Decks for a unit: a known serial keeps its pair; another unit gets the first pair that no
/// known unit owns and no other unit has taken.
pub fn pair_for(serial: &str, taken: &[[usize; 2]]) -> [usize; 2] {
    if let Some((_, p)) = UNIT_PAIRS.iter().find(|(s, _)| s.eq_ignore_ascii_case(serial)) {
        return *p;
    }
    PAIRS.iter().copied().find(|p| !taken.contains(p)).unwrap_or(PAIRS[0])
}

pub fn pair_name(p: [usize; 2]) -> String {
    let l = |d: usize| ["A", "B", "C", "D"][d.min(NDECKS - 1)];
    format!("{}+{}", l(p[0]), l(p[1]))
}

