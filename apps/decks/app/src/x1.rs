//! Kontrol X1 MK1 (HV-008): both units through Native Instruments' own installed driver, the
//! way the original reaches them (no WinUSB, no driver change). Protocol facts and the control
//! map: reference/parity/x1mk1-usb.md ("Proven on the laptop") and x1mk1-map.json.
//!
//! Parts:
//! - **Protocol** (pure): the driver's messages to control events (`Parser`), the batch the
//!   first read returns (`batch_messages`), the serial in the interface path, the LED command.
//! - **Preferences** (`X1Settings`, Preferences > Traktor X1): Default Setups, LED brightness,
//!   SHIFT / HOTCUE hold or toggle, knob calibration; saved as x1.txt in the app's data folder.
//! - **Mapping** (pure, UI thread, HV-048): a `Mapping` gives every `Control` a `Job` per `Layer`
//!   (normal, SHIFT, HOTCUE, HOTCUE+SHIFT), Traktor's default by default, saved per unit serial
//!   (x1-mapping-<serial>.txt); `clashes` flags a job twice in a layer or a layer key mapped
//!   away. `Mapper` runs a unit's mapping (soft takeover for the knobs, Learn); `led_frame`
//!   lights each button by its job. `import_tsi` reads Traktor 3's Traktor Settings.tsi.
//! - **Device** (threads): a scan thread finds the units every second; one thread per unit opens
//!   it, starts its reports, reads (one read always pending), writes the LED frame when it
//!   changed (at most 60 a second) and reconnects after an unplug. Nothing here touches the
//!   audio thread: the UI thread applies the `Act`s through the keyboard's paths.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::engine::{Engine, HOTCUES, NDECKS};
use crate::fx::FxMode;
use crate::keyboard::{Ctl, Effect};
use crate::transport::{MoveMode, MoveSize};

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
    fn index(self) -> usize {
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
    buttons: Option<u64>,
    enc: Option<[u8; 4]>,
    knobs: [Option<u16>; 8],
}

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

fn known_message(m: &[u8]) -> bool {
    matches!(m.first(), Some(&MSG_BUTTONS) if m.len() >= 8) || matches!(m.first(), Some(&MSG_KNOBS) if m.len() >= 17)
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
const PAIRS: [[usize; 2]; 2] = [[0, 2], [1, 3]];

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

// ---- settings (Preferences > Traktor X1) ---------------------------------------------------------

/// Preferences > Traktor X1 > Page/Layer Switches.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LayerMode {
    Hold,
    Toggle,
}
impl LayerMode {
    pub fn id(self) -> &'static str {
        match self {
            LayerMode::Hold => "hold",
            LayerMode::Toggle => "toggle",
        }
    }
    fn from_id(s: &str) -> Option<LayerMode> {
        match s {
            "hold" => Some(LayerMode::Hold),
            "toggle" => Some(LayerMode::Toggle),
            _ => None,
        }
    }
}

pub fn led_level(pct: u32) -> u8 {
    ((127 * pct.min(100) + 50) / 100) as u8
}

/// The deck pairs Default Setups offers (Traktor's DefaultMapping value 0-3).
pub const PAIR_CHOICES: [[usize; 2]; 4] = [[0, 1], [2, 3], [0, 2], [1, 3]];

/// Knob calibration of one unit: per knob (in `Knob::index` order) the low and high end it reaches.
pub type Calib = [(f32, f32); 8];
pub const CALIB_NONE: Calib = [(0.0, 1.0); 8];

/// The Traktor X1 Preferences page: what Traktor keeps in DeviceIO.KontrolX1.* (the user's
/// Traktor 3.11.1: ModMode.Shift 0 = Hold, ModMode.Hotcue 1 = Toggle, LED.Brightness 100,
/// LED.Brightness.Off 10, DefaultMapping.1st 2 = A+C, .2nd 3 = B+D).
#[derive(Clone, PartialEq, Debug)]
pub struct X1Settings {
    pub shift_mode: LayerMode,
    pub hotcue_mode: LayerMode,
    /// On-State and Off-State Brightness, percent.
    pub led_on: u32,
    pub led_off: u32,
    /// Default Setups: the decks of the 1st and the 2nd X1 (left half, right half).
    pub first: [usize; 2],
    pub second: [usize; 2],
    /// Which unit (serial) is the 1st and which the 2nd.
    pub units: [Option<String>; 2],
    /// Effect Knobs > Calibration, per serial.
    pub calib: Vec<(String, Calib)>,
}

impl Default for X1Settings {
    fn default() -> Self {
        X1Settings {
            shift_mode: LayerMode::Hold,
            hotcue_mode: LayerMode::Toggle,
            led_on: 100,
            led_off: 10,
            first: UNIT_PAIRS[0].1,
            second: UNIT_PAIRS[1].1,
            units: [Some(UNIT_PAIRS[0].0.to_string()), Some(UNIT_PAIRS[1].0.to_string())],
            calib: Vec::new(),
        }
    }
}

impl X1Settings {
    /// Decks for a unit: the 1st or 2nd unit's setup; another unit gets the setup no other unit
    /// has taken.
    pub fn decks_for(&self, serial: &str, taken: &[[usize; 2]]) -> [usize; 2] {
        let pairs = [self.first, self.second];
        for (i, u) in self.units.iter().enumerate() {
            if u.as_deref().is_some_and(|u| u.eq_ignore_ascii_case(serial)) {
                return pairs[i];
            }
        }
        pairs.iter().copied().find(|p| !taken.contains(p)).unwrap_or(pairs[0])
    }
    pub fn calib_of(&self, serial: &str) -> Calib {
        self.calib.iter().find(|(s, _)| s.eq_ignore_ascii_case(serial)).map(|(_, c)| *c).unwrap_or(CALIB_NONE)
    }
    pub fn set_calib(&mut self, serial: &str, c: Calib) {
        self.calib.retain(|(s, _)| !s.eq_ignore_ascii_case(serial));
        if c != CALIB_NONE {
            self.calib.push((serial.to_ascii_uppercase(), c));
        }
    }
    /// Default Setups > Restore: 1st X1 A+C, 2nd X1 B+D.
    pub fn restore_setups(&mut self) {
        self.first = UNIT_PAIRS[0].1;
        self.second = UNIT_PAIRS[1].1;
    }
    /// Default Setups > Swap: the two units change places (each drives the other's decks).
    pub fn swap_units(&mut self) {
        self.units.swap(0, 1);
    }
    pub fn to_text(&self) -> String {
        let mut t = String::from("# Harvesta Kontrol X1 MK1 preferences v1\n");
        t += &format!("shift={}\nhotcue={}\nled_on={}\nled_off={}\n", self.shift_mode.id(), self.hotcue_mode.id(), self.led_on, self.led_off);
        t += &format!("first={},{}\nsecond={},{}\n", self.first[0], self.first[1], self.second[0], self.second[1]);
        for (i, u) in self.units.iter().enumerate() {
            t += &format!("unit{}={}\n", i + 1, u.as_deref().unwrap_or(""));
        }
        for (s, c) in &self.calib {
            let v: Vec<String> = c.iter().map(|(lo, hi)| format!("{lo:.4}:{hi:.4}")).collect();
            t += &format!("calib.{s}={}\n", v.join(","));
        }
        t
    }
    /// Unknown or broken lines keep their default.
    pub fn parse(text: &str) -> X1Settings {
        let mut s = X1Settings::default();
        let pair = |v: &str| -> Option<[usize; 2]> {
            let mut it = v.split(',').map(|x| x.trim().parse::<usize>().ok().filter(|&d| d < NDECKS));
            Some([it.next()??, it.next()??])
        };
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            let (k, v) = (k.trim(), v.trim());
            match k {
                "shift" => s.shift_mode = LayerMode::from_id(v).unwrap_or(s.shift_mode),
                "hotcue" => s.hotcue_mode = LayerMode::from_id(v).unwrap_or(s.hotcue_mode),
                "led_on" => s.led_on = v.parse::<u32>().map(|x| x.min(100)).unwrap_or(s.led_on),
                "led_off" => s.led_off = v.parse::<u32>().map(|x| x.min(100)).unwrap_or(s.led_off),
                "first" => s.first = pair(v).unwrap_or(s.first),
                "second" => s.second = pair(v).unwrap_or(s.second),
                "unit1" | "unit2" => {
                    let i = if k == "unit1" { 0 } else { 1 };
                    s.units[i] = (!v.is_empty()).then(|| v.to_ascii_uppercase());
                }
                _ => {
                    if let Some(serial) = k.strip_prefix("calib.") {
                        let mut c = CALIB_NONE;
                        let mut ok = true;
                        for (i, p) in v.split(',').enumerate().take(8) {
                            match p.split_once(':').and_then(|(a, b)| Some((a.parse::<f32>().ok()?, b.parse::<f32>().ok()?))) {
                                Some(x) => c[i] = x,
                                None => ok = false,
                            }
                        }
                        if ok {
                            s.set_calib(serial, c);
                        }
                    }
                }
            }
        }
        s
    }
}

// ---- controls, layers and jobs ---------------------------------------------------------------------

/// What a control sends: a button, an encoder turn or a knob position.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Button,
    Encoder,
    Knob,
}

/// One control of the unit (an encoder is two: its turn and its push button).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Control {
    Button(Button),
    Encoder(Encoder),
    Knob(Knob),
}

/// Every control, left half then right half, then SHIFT and HOTCUE.
pub fn all_controls() -> Vec<Control> {
    let mut v = Vec::new();
    for s in [LEFT, RIGHT] {
        v.push(Control::Knob(Knob::DryWet(s)));
        v.extend((0..3).map(|i| Control::Knob(Knob::Fx(s, i))));
        v.push(Control::Button(Button::FxOn(s)));
        v.extend((0..3).map(|i| Control::Button(Button::Fx(s, i))));
        v.extend((0..2).map(|i| Control::Button(Button::Assign(s, i))));
        v.push(Control::Encoder(Encoder::Browse(s)));
        v.push(Control::Button(Button::BrowsePush(s)));
        v.push(Control::Encoder(Encoder::Loop(s)));
        v.push(Control::Button(Button::LoopPush(s)));
        v.extend(TRANSPORT.iter().map(|&t| Control::Button(Button::Transport(s, t))));
    }
    v.push(Control::Button(Button::Shift));
    v.push(Control::Button(Button::Hotcue));
    v
}

impl Control {
    pub fn kind(self) -> Kind {
        match self {
            Control::Button(_) => Kind::Button,
            Control::Encoder(_) => Kind::Encoder,
            Control::Knob(_) => Kind::Knob,
        }
    }
    /// The half whose deck and FX unit the control drives (SHIFT counts as left, HOTCUE as right).
    pub fn side(self) -> Side {
        let s = match self {
            Control::Button(b) => match b {
                Button::FxOn(s) | Button::Fx(s, _) | Button::Assign(s, _) | Button::Transport(s, _) | Button::BrowsePush(s) | Button::LoopPush(s) => s,
                Button::Shift => LEFT,
                Button::Hotcue => RIGHT,
            },
            Control::Encoder(Encoder::Browse(s) | Encoder::Loop(s)) => s,
            Control::Knob(Knob::DryWet(s) | Knob::Fx(s, _)) => s,
        };
        s.min(1)
    }
    /// The name printed on the unit.
    pub fn label(self) -> String {
        match self {
            Control::Knob(Knob::DryWet(_)) => "DRY/WET".into(),
            Control::Knob(Knob::Fx(_, i)) => format!("KNOB {}", i + 1),
            Control::Button(b) => match b {
                Button::FxOn(_) => "ON".into(),
                Button::Fx(_, i) => format!("BUTTON {}", i + 1),
                Button::Assign(_, i) => format!("FX {}", i + 1),
                Button::BrowsePush(_) => "BROWSE push".into(),
                Button::LoopPush(_) => "LOOP push".into(),
                Button::Shift => "SHIFT".into(),
                Button::Hotcue => "HOTCUE".into(),
                Button::Transport(_, t) => ["IN", "OUT", "< BEAT", "BEAT >", "CUE", "CUP", "PLAY", "SYNC"][t.hotcue()].into(),
            },
            Control::Encoder(Encoder::Browse(_)) => "BROWSE turn".into(),
            Control::Encoder(Encoder::Loop(_)) => "LOOP turn".into(),
        }
    }
    /// "Left PLAY", for lists and messages.
    pub fn name(self) -> String {
        match self {
            Control::Button(Button::Shift | Button::Hotcue) => self.label(),
            _ => format!("{} {}", if self.side() == LEFT { "Left" } else { "Right" }, self.label()),
        }
    }
    /// The id in the mapping file: "L.PLAY", "R.FX2", "SHIFT".
    pub fn id(self) -> String {
        let core = match self {
            Control::Knob(Knob::DryWet(_)) => "DW".to_string(),
            Control::Knob(Knob::Fx(_, i)) => format!("K{}", i + 1),
            Control::Button(b) => match b {
                Button::FxOn(_) => "ON".into(),
                Button::Fx(_, i) => format!("B{}", i + 1),
                Button::Assign(_, i) => format!("FX{}", i + 1),
                Button::BrowsePush(_) => "LOAD".into(),
                Button::LoopPush(_) => "LOOPPUSH".into(),
                Button::Shift => return "SHIFT".into(),
                Button::Hotcue => return "HOTCUE".into(),
                Button::Transport(_, t) => ["IN", "OUT", "BEATBACK", "BEATFWD", "CUE", "CUP", "PLAY", "SYNC"][t.hotcue()].into(),
            },
            Control::Encoder(Encoder::Browse(_)) => "BROWSE".into(),
            Control::Encoder(Encoder::Loop(_)) => "LOOP".into(),
        };
        format!("{}.{core}", if self.side() == LEFT { "L" } else { "R" })
    }
    pub fn from_id(s: &str) -> Option<Control> {
        all_controls().into_iter().find(|c| c.id() == s)
    }
}

/// The unit's layers: SHIFT and HOTCUE are software layers kept per unit.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, Default)]
pub enum Layer {
    #[default]
    Normal,
    Shift,
    Hotcue,
    HotcueShift,
}
pub const LAYERS: [Layer; 4] = [Layer::Normal, Layer::Shift, Layer::Hotcue, Layer::HotcueShift];
impl Layer {
    pub fn of(shift: bool, hotcue: bool) -> Layer {
        match (hotcue, shift) {
            (false, false) => Layer::Normal,
            (false, true) => Layer::Shift,
            (true, false) => Layer::Hotcue,
            (true, true) => Layer::HotcueShift,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Layer::Normal => "Normal",
            Layer::Shift => "SHIFT",
            Layer::Hotcue => "HOTCUE",
            Layer::HotcueShift => "HOTCUE + SHIFT",
        }
    }
    pub fn id(self) -> &'static str {
        match self {
            Layer::Normal => "normal",
            Layer::Shift => "shift",
            Layer::Hotcue => "hotcue",
            Layer::HotcueShift => "hotcue+shift",
        }
    }
    fn from_id(s: &str) -> Option<Layer> {
        LAYERS.into_iter().find(|l| l.id() == s)
    }
    /// A control with no job of its own in this layer does its job of this layer: HOTCUE changes
    /// only what it is given (the bottom buttons), the rest does its Normal / SHIFT job.
    pub fn fallback(self) -> Option<Layer> {
        match self {
            Layer::Hotcue => Some(Layer::Normal),
            Layer::HotcueShift => Some(Layer::Shift),
            _ => None,
        }
    }
}

/// What a control does. Deck and FX jobs act on the control's half: its deck and its FX unit.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Job {
    Nothing,
    /// The layer keys (Normal layer only; they work the same in every layer).
    ShiftKey,
    HotcueKey,
    Play,
    Cue,
    Cup,
    Sync,
    /// The deck's TAP (the GRID page's TAP: the BPM after the fourth tap).
    Tap,
    KeyLock,
    /// IN: loop in, IN again before OUT cancels.
    LoopIn,
    /// OUT: loop out after IN, otherwise an automatic loop of the selected size.
    LoopOut,
    /// Exactly 1 beat back / forward (the X1 MK1's BEAT buttons, as Traktor's default mapping).
    BeatJumpBack,
    BeatJumpFwd,
    /// HV-167: "Beatjump by move size": the deck's MOVE page size, for any button.
    MoveJumpBack,
    MoveJumpFwd,
    JumpStart,
    PrevCue,
    NextCue,
    TempoDown,
    TempoUp,
    BendDown,
    BendUp,
    /// HV-129: shift the deck's key to fit the playing deck (no default place on the X1).
    KeyMatch,
    /// Hotcue 1-8 (0-7).
    Hotcue(u8),
    DeleteHotcue(u8),
    Load,
    /// LOOP push: a loop of the selected size, or off when one runs (HV-018).
    LoopPush,
    LoopActive,
    SetMaster,
    Snap,
    Quant,
    /// HV-136: the dark-booth display mode on / off.
    DarkBooth,
    /// HV-136: while held, the cheat sheet is shown.
    CheatSheet,
    /// HV-168: toggles the Cue stab mode (on = Glide).
    CueStabGlide,
    OnlyBrowser,
    /// The half's deck on FX unit 1-2 of its block (0-1).
    FxAssign(u8),
    FxOn,
    /// Group mode: slot 1-3 on/off; Single mode: the effect's button 1-3.
    FxButton(u8),
    /// The next effect of the FX Pre-Selection: Group mode in slot 1-3, Single mode the effect.
    NextEffect(u8),
    // encoders
    Browse,
    Seek,
    LoopSize,
    LoopMove,
    /// Grid > BPM Adjust of the half's deck (HV-020): the GRID page's BPM - / + per detent.
    BpmAdjust,
    // knobs
    DryWet,
    /// Group mode: slot 1-3's amount; Single mode: the effect's knob 1-3.
    FxKnob(u8),
    /// A browser command (HV-054), as on the keyboard (its "Browser" controls).
    Command(Ctl),
    /// A cue or grid command of the half's deck (HV-020), as on the keyboard: Move Cue and the
    /// Grid > controls (TAP is `Tap`).
    DeckCommand(Ctl),
    /// HV-081 step 5: a knob on a stem of the half's deck (Volume, Filter, FX Amount of stem 1-4).
    DeckKnob(Ctl),
}

pub fn all_jobs() -> Vec<Job> {
    use Job::*;
    let mut v = vec![Nothing, ShiftKey, HotcueKey, Play, Cue, Cup, Sync, Tap, KeyLock, LoopIn, LoopOut, BeatJumpBack, BeatJumpFwd, MoveJumpBack, MoveJumpFwd, JumpStart, PrevCue, NextCue, TempoDown, TempoUp, BendDown, BendUp, KeyMatch];
    v.extend((0..8).map(Hotcue));
    v.extend((0..8).map(DeleteHotcue));
    v.extend([Load, LoopPush, LoopActive, SetMaster, Snap, Quant, CueStabGlide, DarkBooth, CheatSheet, OnlyBrowser]);
    v.extend((0..2).map(FxAssign));
    v.push(FxOn);
    v.extend((0..3).map(FxButton));
    v.extend((0..3).map(NextEffect));
    v.extend([Browse, Seek, LoopSize, LoopMove, BpmAdjust, DryWet]);
    v.extend((0..3).map(FxKnob));
    v.extend(crate::keyboard::all().into_iter().filter(|c| c.info().1 == "Browser" && c.kind() != crate::keyboard::Kind::Continuous).map(Command));
    v.extend(deck_commands().into_iter().map(DeckCommand));
    v.extend(stem_knobs().into_iter().map(DeckKnob));
    v
}

/// HV-081 step 5: the stem knobs an X1 knob can be given.
pub fn stem_knobs() -> Vec<Ctl> {
    [Ctl::StemVolume, Ctl::StemFilter, Ctl::StemFxAmount].into_iter().flat_map(|f| (0..4).map(f)).collect()
}

/// A stem knob's value now on deck `d`.
pub fn stem_value(eng: &Engine, d: usize, c: Ctl) -> Option<f32> {
    let st = &eng.decks[d.min(eng.decks.len() - 1)].stem;
    Some(match c {
        Ctl::StemVolume(n) => st[(n as usize).min(3)].volume,
        Ctl::StemFilter(n) => st[(n as usize).min(3)].filter,
        Ctl::StemFxAmount(n) => st[(n as usize).min(3)].fx_send,
        _ => return None,
    })
}

/// The deck commands an X1 button can be given (HV-020): Move Cue BWD / FWD and the Grid >
/// controls but Beat Tap, which is the `Tap` job.
pub fn deck_commands() -> Vec<Ctl> {
    use crate::keyboard::{GR_ALL, Gr};
    let mut v = vec![Ctl::MoveCueBwd, Ctl::MoveCueFwd];
    v.extend(GR_ALL.iter().filter(|&&g| g != Gr::Tap).map(|&g| Ctl::Grid(g)));
    // HV-081 step 5: the deck's flavour and its stems' switches
    v.push(Ctl::StemDeck);
    for f in [Ctl::StemMute, Ctl::StemFilterOn, Ctl::StemFxOn] {
        v.extend((0..4).map(f));
    }
    v
}

impl Job {
    /// The kind of control the job needs (`None`: any).
    pub fn kind(self) -> Option<Kind> {
        match self {
            Job::Nothing => None,
            Job::Browse | Job::Seek | Job::LoopSize | Job::LoopMove | Job::BpmAdjust => Some(Kind::Encoder),
            Job::DryWet | Job::FxKnob(_) | Job::DeckKnob(_) => Some(Kind::Knob),
            _ => Some(Kind::Button),
        }
    }
    pub fn is_key(self) -> bool {
        matches!(self, Job::ShiftKey | Job::HotcueKey)
    }
    /// Acts on the whole app, not on the half's deck or FX unit.
    pub fn global(self) -> bool {
        matches!(self, Job::Snap | Job::Quant | Job::CueStabGlide | Job::DarkBooth | Job::CheatSheet | Job::OnlyBrowser | Job::Browse | Job::Command(_))
    }
    /// Traktor's default puts this job on both halves (two controls with it are no clash).
    fn shared_ok(self) -> bool {
        matches!(self, Job::OnlyBrowser | Job::Browse)
    }
    /// Jobs a control can be given in a layer (the layer keys only in Normal).
    pub fn choices(kind: Kind, layer: Layer) -> Vec<Job> {
        all_jobs().into_iter().filter(|j| j.kind().is_none_or(|k| k == kind) && (!j.is_key() || layer == Layer::Normal)).collect()
    }
    pub fn name(self) -> String {
        use Job::*;
        match self {
            Nothing => "Nothing".into(),
            ShiftKey => "SHIFT layer key".into(),
            HotcueKey => "HOTCUE layer key".into(),
            Play => "Play / Pause".into(),
            Cue => "Cue".into(),
            Cup => "Cue Play (CUP)".into(),
            Sync => "Sync".into(),
            Tap => "Tap tempo".into(),
            KeyLock => "Key Lock".into(),
            LoopIn => "Loop In".into(),
            LoopOut => "Loop Out / auto loop".into(),
            BeatJumpBack => "Beat Jump back".into(),
            BeatJumpFwd => "Beat Jump forward".into(),
            MoveJumpBack => "Beatjump by move size, back".into(),
            MoveJumpFwd => "Beatjump by move size, forward".into(),
            JumpStart => "Jump to track start".into(),
            PrevCue => "Previous Cue".into(),
            NextCue => "Next Cue".into(),
            TempoDown => "Tempo down".into(),
            TempoUp => "Tempo up".into(),
            BendDown => "Tempo Bend down".into(),
            BendUp => "Tempo Bend up".into(),
            KeyMatch => "Key Match (fit the playing deck)".into(),
            Hotcue(n) => format!("Hotcue {}", n + 1),
            DeleteHotcue(n) => format!("Delete Hotcue {}", n + 1),
            Load => "Load selected track".into(),
            LoopPush => "Loop (selected size / off)".into(),
            LoopActive => "Loop Active".into(),
            SetMaster => "Set as Tempo Master".into(),
            Snap => "Snap".into(),
            DarkBooth => "Dark booth on / off".into(),
            CheatSheet => "Cheat sheet (hold)".into(),
            CueStabGlide => "Cue stab: Glide on / off".into(),
            Quant => "Quantize".into(),
            OnlyBrowser => "Only Browser".into(),
            FxAssign(i) => format!("FX unit {} assign", i + 1),
            FxOn => "FX unit ON".into(),
            FxButton(i) => format!("FX button {}", i + 1),
            NextEffect(i) => format!("Next effect (slot {})", i + 1),
            Browse => "Browse list".into(),
            Seek => "Seek".into(),
            LoopSize => "Loop size".into(),
            LoopMove => "Loop move".into(),
            BpmAdjust => "Grid BPM adjust".into(),
            DryWet => "FX Dry/Wet".into(),
            FxKnob(i) => format!("FX knob {}", i + 1),
            Command(c) => format!("Browser: {}", c.name()),
            DeckCommand(c) => format!("Deck: {}", c.name()),
            DeckKnob(c) => format!("Deck: {}", c.name()),
        }
    }
    pub fn from_name(s: &str) -> Option<Job> {
        all_jobs().into_iter().find(|j| j.name() == s)
    }
}

// ---- the mapping table ---------------------------------------------------------------------------

/// One unit's mapping: a job per control and layer. A Hotcue layer without an entry for a control
/// falls back to Normal / SHIFT (`Layer::fallback`).
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Mapping {
    table: HashMap<(Control, Layer), Job>,
}

/// A problem in a mapping.
#[derive(Clone, PartialEq, Debug)]
pub enum Clash {
    /// Two or more controls do the same job (on the same half) in one layer.
    Twice { layer: Layer, job: Job, controls: Vec<Control> },
    /// No control is left with this layer key: the layer can not be reached.
    NoKey(Job),
}
impl Clash {
    pub fn text(&self) -> String {
        match self {
            Clash::Twice { layer, job, controls } => {
                let names: Vec<String> = controls.iter().map(|c| c.name()).collect();
                format!("{}: {} on {}", layer.name(), job.name(), names.join(" and "))
            }
            Clash::NoKey(j) => format!("No control is the {}: that layer can not be reached", j.name()),
        }
    }
    pub fn involves(&self, c: Control, layer: Layer) -> bool {
        match self {
            Clash::Twice { layer: l, controls, .. } => *l == layer && controls.contains(&c),
            Clash::NoKey(_) => false,
        }
    }
}

pub const MAPPING_HEADER: &str = "# Harvesta Kontrol X1 MK1 mapping v1";

impl Mapping {
    /// Traktor's default X1 MK1 mapping (the user's Traktor 3.11.1, read control by control from
    /// its settings; see `import_tsi`).
    pub fn traktor_default() -> Mapping {
        use Job::*;
        let mut m = Mapping::default();
        for s in [LEFT, RIGHT] {
            let b = |x: Button| Control::Button(x);
            let n = Layer::Normal;
            let sh = Layer::Shift;
            // FX section
            // the knobs do nothing while SHIFT is held (Traktor has no SHIFT knob assignments)
            m.set(Control::Knob(Knob::DryWet(s)), n, DryWet);
            m.set(Control::Knob(Knob::DryWet(s)), sh, Nothing);
            for i in 0..3 {
                m.set(Control::Knob(Knob::Fx(s, i)), n, FxKnob(i as u8));
                m.set(Control::Knob(Knob::Fx(s, i)), sh, Nothing);
            }
            m.set(b(Button::FxOn(s)), n, FxOn);
            m.set(b(Button::FxOn(s)), sh, Nothing);
            for i in 0..3u8 {
                m.set(b(Button::Fx(s, i as usize)), n, FxButton(i));
                m.set(b(Button::Fx(s, i as usize)), sh, NextEffect(i));
            }
            m.set(b(Button::Assign(s, 0)), n, FxAssign(0));
            m.set(b(Button::Assign(s, 1)), n, FxAssign(1));
            m.set(b(Button::Assign(s, 0)), sh, SetMaster);
            m.set(b(Button::Assign(s, 1)), sh, if s == LEFT { Snap } else { Quant });
            // browse and loop
            m.set(Control::Encoder(Encoder::Browse(s)), n, Browse);
            m.set(Control::Encoder(Encoder::Browse(s)), sh, Seek);
            m.set(b(Button::BrowsePush(s)), n, Load);
            m.set(b(Button::BrowsePush(s)), sh, OnlyBrowser);
            m.set(Control::Encoder(Encoder::Loop(s)), n, LoopSize);
            m.set(Control::Encoder(Encoder::Loop(s)), sh, LoopMove);
            m.set(b(Button::LoopPush(s)), n, LoopPush);
            m.set(b(Button::LoopPush(s)), sh, LoopActive);
            // transport
            let normal = [LoopIn, LoopOut, BeatJumpBack, BeatJumpFwd, Cue, Cup, Play, Sync];
            let shifted = [TempoDown, TempoUp, BendDown, BendUp, JumpStart, NextCue, KeyLock, Tap];
            for (i, &t) in TRANSPORT.iter().enumerate() {
                let c = b(Button::Transport(s, t));
                m.set(c, n, normal[i]);
                m.set(c, sh, shifted[i]);
                m.set(c, Layer::Hotcue, Hotcue(i as u8));
                m.set(c, Layer::HotcueShift, DeleteHotcue(i as u8));
            }
        }
        m.set(Control::Button(Button::Shift), Layer::Normal, ShiftKey);
        m.set(Control::Button(Button::Hotcue), Layer::Normal, HotcueKey);
        m
    }
    /// The control's own entry in the layer.
    pub fn explicit(&self, c: Control, layer: Layer) -> Option<Job> {
        self.table.get(&(c, layer)).copied()
    }
    /// What the control does in the layer.
    pub fn get(&self, c: Control, layer: Layer) -> Job {
        self.explicit(c, layer).or_else(|| layer.fallback().and_then(|l| self.explicit(c, l))).unwrap_or(Job::Nothing)
    }
    /// A job that does not fit the control (a knob job on a button) is not set.
    pub fn set(&mut self, c: Control, layer: Layer, job: Job) {
        if job.kind().is_none_or(|k| k == c.kind()) && (!job.is_key() || layer == Layer::Normal) {
            self.table.insert((c, layer), job);
        }
    }
    /// The control does its Normal / SHIFT job again in a Hotcue layer.
    pub fn inherit(&mut self, c: Control, layer: Layer) {
        if layer.fallback().is_some() {
            self.table.remove(&(c, layer));
        }
    }
    pub fn len(&self) -> usize {
        self.table.len()
    }
    pub fn to_text(&self) -> String {
        let mut t = format!("{MAPPING_HEADER}\n# control<TAB>layer<TAB>job\n");
        for c in all_controls() {
            for l in LAYERS {
                if let Some(j) = self.explicit(c, l) {
                    t += &format!("{}\t{}\t{}\n", c.id(), l.id(), j.name());
                }
            }
        }
        t
    }
    /// None when the text is not a mapping file; lines it does not understand are skipped.
    pub fn parse(text: &str) -> Option<Mapping> {
        if !text.lines().next().is_some_and(|l| l.trim() == MAPPING_HEADER) {
            return None;
        }
        let mut m = Mapping::default();
        for line in text.lines().skip(1) {
            let mut f = line.split('\t');
            let (Some(c), Some(l), Some(j)) = (f.next(), f.next(), f.next()) else { continue };
            if let (Some(c), Some(l), Some(j)) = (Control::from_id(c.trim()), Layer::from_id(l.trim()), Job::from_name(j.trim())) {
                m.set(c, l, j);
            }
        }
        Some(m)
    }
    /// Controls doing the same job in one layer, and layer keys mapped away.
    pub fn clashes(&self) -> Vec<Clash> {
        let mut out = Vec::new();
        let controls = all_controls();
        for key in [Job::ShiftKey, Job::HotcueKey] {
            if !controls.iter().any(|&c| self.get(c, Layer::Normal) == key) {
                out.push(Clash::NoKey(key));
            }
        }
        for layer in LAYERS {
            let mut seen: Vec<((Job, Option<Side>), Vec<Control>)> = Vec::new();
            for &c in &controls {
                let j = self.get(c, layer);
                if j == Job::Nothing || (j.is_key() && layer != Layer::Normal) {
                    continue;
                }
                let target = (j, (!j.global()).then(|| c.side()));
                match seen.iter_mut().find(|(t, _)| *t == target) {
                    Some((_, v)) => v.push(c),
                    None => seen.push((target, vec![c])),
                }
            }
            for ((job, _), cs) in seen {
                if cs.len() > 1 && !(job.shared_ok() && cs.len() == 2 && cs[0].side() != cs[1].side()) {
                    out.push(Clash::Twice { layer, job, controls: cs });
                }
            }
        }
        out
    }
}

// ---- running a mapping -----------------------------------------------------------------------------

/// A knob's soft takeover: it sets its parameter only once it is at (or has passed) the value,
/// so a knob that does not match the screen does not make the parameter jump.
#[derive(Clone, Copy, Default, Debug)]
pub struct Takeover {
    prev: Option<f32>,
    sent: Option<f32>,
}
/// Within this distance a knob takes over at once (**estimated**).
pub const TAKEOVER_NEAR: f32 = 0.03;
impl Takeover {
    /// The knob is at `v`, the parameter at `p`: may the knob set it?
    pub fn take(&mut self, v: f32, p: f32) -> bool {
        let still_ours = self.sent.is_some_and(|s| (s - p).abs() < 1e-5);
        // HV-106: as Mixxx's soft takeover (its test matrix, checked in the test below): a value is
        // ignored only when it and the one before are both far from the parameter and on the
        // same side of it; near, or having crossed it, takes over
        let reached = (v - p).abs() <= TAKEOVER_NEAR || self.prev.is_some_and(|q| (q - p).abs() <= TAKEOVER_NEAR || (q - p) * (v - p) <= 0.0);
        let ok = still_ours || reached;
        self.prev = Some(v);
        self.sent = ok.then_some(v);
        ok
    }
}

/// An FX unit parameter.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FxParam {
    DryWet,
    /// Knob 1-3 (0-2): Group mode the slot's amount, Single mode the effect's knob.
    Knob(usize),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum FxAct {
    Value { unit: usize, param: FxParam, v: f32 },
    /// Button 1-3: Group mode the slot on/off, Single mode the effect's button.
    Button { unit: usize, slot: usize },
    On { unit: usize },
    /// The next effect of the FX Pre-Selection (Group mode in the slot, Single mode the effect).
    NextEffect { unit: usize, slot: usize },
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum DeckAct {
    /// LOOP push: a loop of the selected size, or off when one runs (HV-018).
    LoopPush,
    /// BEAT < / BEAT >: exactly this many beats (HV-167: 1, as Traktor's X1 MK1 default).
    BeatJump(f64),
    /// "Beatjump by move size": this many of the deck's Move size (its MOVE page's size); the app passes the
    /// size in (`apply_move_jump`).
    MoveJump(f64),
    JumpStart,
    /// SHIFT + BROWSE: seek, steps.
    Seek(i32),
    /// SHIFT + LOOP: move the loop, beats.
    LoopMove(i32),
    DeleteHotcue(usize),
    /// TAP: needs the tap times the app keeps (`tap`).
    Tap,
    /// HV-156: a bottom button of a half whose deck is a Loop Deck: loop `row` (0-7) is started or stopped (`instant`: at once, SHIFT; else
    /// queued to the Master Clock's next beat). The app sends it (`LaneOp::Trigger`), x1::apply does nothing with it.
    LoopRow { row: u8, instant: bool },
    /// HV-156: LOAD pushed on a Loop Deck half: the app opens the Recorded loops list in pick mode for the selected row, and a second push
    /// loads the highlighted loop into it.
    LoopLoad,
    /// HV-156: the BROWSE turn on a Loop Deck half: the list's highlight moves when the list is open for a pick; otherwise the browser's list.
    LoopBrowse(i32),
}

/// What the app is asked to do.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Act {
    /// Through the keyboard's paths (ui_controller.rs `apply_key`).
    Key(Effect),
    Fx(FxAct),
    Deck(usize, DeckAct),
}

/// Seek step of SHIFT + BROWSE, as a fraction of the track (**estimated**).
pub const SEEK_STEP: f64 = 0.01;
/// BEAT < / BEAT >: one beat back or forward (HV-167).
pub const BEAT_JUMP: f64 = 1.0;

/// One unit's layers and mapping.
pub struct Mapper {
    /// Left and right half's deck.
    pub decks: [usize; 2],
    pub shift_mode: LayerMode,
    pub hotcue_mode: LayerMode,
    pub shift: bool,
    pub hotcue: bool,
    pub map: Mapping,
    /// Effect Knobs > Calibration.
    pub calib: Calib,
    /// Recalibrating: the lowest and highest position seen per knob.
    recal: Option<Calib>,
    /// IN pressed, waiting for OUT (the IN LED lights).
    in_pending: [bool; 2],
    /// What to do when a held button goes up (whatever layer is on by then).
    held: HashMap<Button, Vec<Act>>,
    takeover: [Takeover; 8],
}

impl Mapper {
    /// Traktor's default mapping and the default preferences.
    pub fn new(decks: [usize; 2]) -> Mapper {
        Mapper::with(decks, &X1Settings::default(), Mapping::traktor_default())
    }
    pub fn with(decks: [usize; 2], s: &X1Settings, map: Mapping) -> Mapper {
        Mapper {
            decks: decks.map(|d| d.min(NDECKS - 1)),
            shift_mode: s.shift_mode,
            hotcue_mode: s.hotcue_mode,
            shift: false,
            hotcue: false,
            map,
            calib: CALIB_NONE,
            recal: None,
            in_pending: [false; 2],
            held: HashMap::new(),
            takeover: [Takeover::default(); 8],
        }
    }

    pub fn layer(&self) -> Layer {
        Layer::of(self.shift, self.hotcue)
    }

    /// The FX units of the left and right FX block: units 1 and 2; with 4 FX Units the B+D unit
    /// drives 3 and 4.
    pub fn fx_units(&self, four: bool) -> [usize; 2] {
        if four && self.decks[0] % 2 == 1 { [2, 3] } else { [0, 1] }
    }

    pub fn input(&mut self, ev: Input, eng: &Engine) -> Vec<Act> {
        match ev {
            Input::Button(b, true) => self.press(b, eng),
            Input::Button(b, false) => self.release(b),
            Input::Encoder(e, steps) => self.turn(e, steps, eng),
            Input::Knob(k, v) => self.knob(k, v, eng),
        }
    }

    /// Deck Focus: Hardware: the deck an input moves the focus to, the deck of the half last used.
    /// A press or an encoder turn counts; SHIFT and HOTCUE (layer keys of the whole unit),
    /// releases and the FX knobs (they drive an FX unit, not a deck) leave the focus alone.
    pub fn focus_deck(&self, ev: Input) -> Option<usize> {
        let side = match ev {
            Input::Button(Button::Shift | Button::Hotcue, _) | Input::Button(_, false) | Input::Knob(..) => return None,
            Input::Button(b, true) => Control::Button(b).side(),
            Input::Encoder(e, _) => Control::Encoder(e).side(),
        };
        Some(self.decks[side.min(1)])
    }

    /// Learn: the control an input comes from, in the layer the unit is in. The layer keys still
    /// switch layers (so SHIFT + PLAY learns PLAY's SHIFT job); nothing else is carried out.
    pub fn learn_input(&mut self, ev: Input, eng: &Engine) -> Option<(Control, Layer)> {
        let c = match ev {
            Input::Button(b, down) => {
                if self.map.get(Control::Button(b), Layer::Normal).is_key() {
                    self.input(ev, eng);
                    return None;
                }
                if !down {
                    return None;
                }
                Control::Button(b)
            }
            Input::Encoder(e, _) => Control::Encoder(e),
            Input::Knob(k, _) => Control::Knob(k),
        };
        Some((c, self.layer()))
    }

    /// The unit went away: let go of everything held (a held CUE or bend must not stick).
    pub fn release_all(&mut self) -> Vec<Act> {
        if self.shift_mode == LayerMode::Hold {
            self.shift = false;
        }
        if self.hotcue_mode == LayerMode::Hold {
            self.hotcue = false;
        }
        self.in_pending = [false; 2];
        self.held.drain().flat_map(|(_, a)| a).collect()
    }

    fn press(&mut self, b: Button, eng: &Engine) -> Vec<Act> {
        let c = Control::Button(b);
        match self.map.get(c, Layer::Normal) {
            Job::ShiftKey => {
                self.shift = match self.shift_mode {
                    LayerMode::Hold => true,
                    LayerMode::Toggle => !self.shift,
                };
                return Vec::new();
            }
            Job::HotcueKey => {
                // SHIFT + HOTCUE is the original's MIDI mode, which Harvesta does not have
                if !self.shift {
                    self.hotcue = match self.hotcue_mode {
                        LayerMode::Hold => true,
                        LayerMode::Toggle => !self.hotcue,
                    };
                }
                return Vec::new();
            }
            _ => {}
        }
        // HV-156: on a half whose deck is a Loop Deck the eight bottom buttons are loops 1-8 in EVERY layer (the user, 23 Nov: "make them
        // live"; no HOTCUE key needed): a press starts or stops the loop on the Master Clock's beat, SHIFT + press plays it at once. There is
        // no hardware delete (screen only). The other half, and the other buttons, keep the layer's jobs.
        if let Button::Transport(s, t) = b {
            let d = self.decks[s];
            if eng.decks[d.min(NDECKS - 1)].loopdeck {
                return vec![Act::Deck(d, DeckAct::LoopRow { row: t.hotcue() as u8, instant: self.shift })];
            }
        }
        // HV-156 (step 2): LOAD on a Loop Deck half picks a loop for the selected row (SHIFT + LOAD stays Only Browser)
        if let Button::BrowsePush(s) = b {
            let d = self.decks[s];
            if eng.decks[d.min(NDECKS - 1)].loopdeck && self.map.get(c, self.layer()) == Job::Load {
                return vec![Act::Deck(d, DeckAct::LoopLoad)];
            }
        }
        let job = self.map.get(c, self.layer());
        let (down, up) = self.button_job(job, c.side(), eng);
        if !up.is_empty() {
            self.held.insert(b, up);
        }
        down
    }

    fn release(&mut self, b: Button) -> Vec<Act> {
        match self.map.get(Control::Button(b), Layer::Normal) {
            Job::ShiftKey if self.shift_mode == LayerMode::Hold => self.shift = false,
            Job::HotcueKey if self.hotcue_mode == LayerMode::Hold => self.hotcue = false,
            _ => {}
        }
        self.held.remove(&b).unwrap_or_default()
    }

    /// Acts for a button's job going down, and for it going up.
    fn button_job(&mut self, job: Job, s: Side, eng: &Engine) -> (Vec<Act>, Vec<Act>) {
        let d = self.decks[s];
        let units = self.fx_units(eng.fx.four);
        let unit = units[s];
        let key = |e: Effect| (vec![Act::Key(e)], Vec::new());
        let hold = |c: Ctl| (vec![Act::Key(Effect::Press(c, Some(d)))], vec![Act::Key(Effect::Release(c, Some(d)))]);
        let deck = |a: DeckAct| (vec![Act::Deck(d, a)], Vec::new());
        let fx = |a: FxAct| (vec![Act::Fx(a)], Vec::new());
        use Job::*;
        match job {
            Nothing | ShiftKey | HotcueKey | Browse | Seek | LoopSize | LoopMove | BpmAdjust | DryWet | FxKnob(_) | DeckKnob(_) => (Vec::new(), Vec::new()),
            Play => key(Effect::Toggle(Ctl::PlayPause, Some(d))),
            Cue => hold(Ctl::Cue),
            Cup => hold(Ctl::Cup),
            Sync => key(Effect::Toggle(Ctl::Sync, Some(d))),
            Tap => deck(DeckAct::Tap),
            KeyLock => key(Effect::Toggle(Ctl::KeyLock, Some(d))),
            LoopIn => {
                // IN again before OUT cancels the manual loop
                if self.in_pending[s] {
                    self.in_pending[s] = false;
                    (Vec::new(), Vec::new())
                } else {
                    self.in_pending[s] = true;
                    key(Effect::Trigger(Ctl::LoopIn, Some(d)))
                }
            }
            LoopOut => {
                let after_in = std::mem::take(&mut self.in_pending[s]);
                // OUT alone (no IN, no loop): an automatic loop of the selected size
                if after_in || eng.decks[d].loop_on { key(Effect::Trigger(Ctl::LoopOut, Some(d))) } else { key(Effect::Trigger(Ctl::LoopSet, Some(d))) }
            }
            BeatJumpBack => deck(DeckAct::BeatJump(-BEAT_JUMP)),
            BeatJumpFwd => deck(DeckAct::BeatJump(BEAT_JUMP)),
            MoveJumpBack => deck(DeckAct::MoveJump(-1.0)),
            MoveJumpFwd => deck(DeckAct::MoveJump(1.0)),
            JumpStart => deck(DeckAct::JumpStart),
            PrevCue => key(Effect::Trigger(Ctl::PrevCue, Some(d))),
            NextCue => key(Effect::Trigger(Ctl::NextCue, Some(d))),
            TempoDown => key(Effect::Trigger(Ctl::TempoDown, Some(d))),
            TempoUp => key(Effect::Trigger(Ctl::TempoUp, Some(d))),
            BendDown => hold(Ctl::TempoBendDown),
            BendUp => hold(Ctl::TempoBendUp),
            KeyMatch => key(Effect::Trigger(Ctl::KeyMatch, Some(d))),
            Hotcue(n) => hold(Ctl::Hotcue(n.min(7))),
            DeleteHotcue(n) => deck(DeckAct::DeleteHotcue(n.min(7) as usize)),
            Load => key(Effect::Trigger(Ctl::LoadSelected, Some(d))),
            LoopPush => deck(DeckAct::LoopPush),
            LoopActive => key(Effect::Toggle(Ctl::LoopActive, Some(d))),
            SetMaster => key(Effect::Trigger(Ctl::SetMaster, Some(d))),
            Snap => key(Effect::Toggle(Ctl::Snap, None)),
            DarkBooth => key(Effect::Toggle(Ctl::DarkBooth, None)),
            CheatSheet => (vec![Act::Key(Effect::Press(Ctl::CheatSheet, None))], vec![Act::Key(Effect::Release(Ctl::CheatSheet, None))]),
            CueStabGlide => key(Effect::Toggle(Ctl::CueStabGlide, None)),
            Quant => key(Effect::Toggle(Ctl::Quant, None)),
            OnlyBrowser => key(Effect::Toggle(Ctl::OnlyBrowser, None)),
            FxAssign(i) => key(Effect::Toggle(Ctl::FxUnitOn(units[(i as usize).min(1)] as u8), Some(d))),
            FxOn => fx(FxAct::On { unit }),
            FxButton(i) => fx(FxAct::Button { unit, slot: (i as usize).min(2) }),
            NextEffect(i) => fx(FxAct::NextEffect { unit, slot: (i as usize).min(2) }),
            Command(c) => match c.kind() {
                crate::keyboard::Kind::State => key(Effect::Toggle(c, None)),
                crate::keyboard::Kind::Momentary => (vec![Act::Key(Effect::Press(c, None))], vec![Act::Key(Effect::Release(c, None))]),
                crate::keyboard::Kind::Trigger => key(Effect::Trigger(c, None)),
                crate::keyboard::Kind::Modifier | crate::keyboard::Kind::Continuous => (Vec::new(), Vec::new()),
            },
            DeckCommand(c) => match c.kind() {
                crate::keyboard::Kind::State => key(Effect::Toggle(c, Some(d))),
                _ => key(Effect::Trigger(c, Some(d))),
            },
        }
    }

    fn turn(&mut self, e: Encoder, steps: i32, eng: &Engine) -> Vec<Act> {
        let c = Control::Encoder(e);
        let d = self.decks[c.side()];
        let n = steps.unsigned_abs().min(16) as usize;
        match self.map.get(c, self.layer()) {
            // HV-156: on a Loop Deck half the browse turn moves the loop list's highlight (the app falls back to the browser's list
            // when no pick is open)
            Job::Browse if eng.decks[d.min(NDECKS - 1)].loopdeck => vec![Act::Deck(d, DeckAct::LoopBrowse(steps))],
            Job::Browse => {
                let k = if steps > 0 { Ctl::ListDown } else { Ctl::ListUp };
                vec![Act::Key(Effect::Trigger(k, None)); n]
            }
            Job::Seek => vec![Act::Deck(d, DeckAct::Seek(steps))],
            // no loop: the loop size; a loop running: resized (set_loop_idx)
            Job::LoopSize => {
                let k = if steps > 0 { Ctl::LoopDouble } else { Ctl::LoopHalve };
                vec![Act::Key(Effect::Trigger(k, Some(d))); n]
            }
            Job::LoopMove => vec![Act::Deck(d, DeckAct::LoopMove(steps))],
            // Grid > BPM Adjust, as on the keyboard and MIDI: a step per detent
            Job::BpmAdjust => vec![Act::Key(Effect::Step(Ctl::BpmAdjust, Some(d), steps as f32))],
            _ => Vec::new(),
        }
    }

    /// The knob's position through its calibration.
    pub fn calibrated(&self, k: Knob, v: f32) -> f32 {
        let (lo, hi) = self.calib[k.index()];
        if hi - lo > 0.2 { ((v - lo) / (hi - lo)).clamp(0.0, 1.0) } else { v }
    }

    /// Effect Knobs > Recalibrate: from now on the ends each knob reaches are recorded.
    pub fn start_recal(&mut self) {
        self.recal = Some([(1.0, 0.0); 8]);
    }
    pub fn recalibrating(&self) -> Option<Calib> {
        self.recal
    }
    /// Done: knobs turned end to end (at least half their range) get their new ends.
    pub fn finish_recal(&mut self) -> Calib {
        if let Some(r) = self.recal.take() {
            for (i, (lo, hi)) in r.into_iter().enumerate() {
                if hi - lo >= 0.5 {
                    self.calib[i] = (lo, hi);
                }
            }
        }
        self.calib
    }

    fn knob(&mut self, k: Knob, raw: f32, eng: &Engine) -> Vec<Act> {
        if let Some(r) = &mut self.recal {
            let e = &mut r[k.index()];
            *e = (e.0.min(raw), e.1.max(raw));
        }
        let v = self.calibrated(k, raw);
        let c = Control::Knob(k);
        let param = match self.map.get(c, self.layer()) {
            // HV-081 step 5: a stem knob of the half's deck, picked up where the stem is (takeover)
            Job::DeckKnob(sc) => {
                let d = self.decks[c.side()];
                let Some(p) = stem_value(eng, d, sc) else { return Vec::new() };
                return if self.takeover[k.index()].take(v, p) { vec![Act::Key(Effect::Value(sc, Some(d), v))] } else { Vec::new() };
            }
            Job::DryWet => FxParam::DryWet,
            Job::FxKnob(i) => FxParam::Knob((i as usize).min(2)),
            _ => return Vec::new(),
        };
        let unit = self.fx_units(eng.fx.four)[c.side()];
        if unit >= eng.fx.count() {
            return Vec::new();
        }
        let p = fx_value(eng, unit, param);
        if self.takeover[k.index()].take(v, p) { vec![Act::Fx(FxAct::Value { unit, param, v })] } else { Vec::new() }
    }

    /// IN is waiting for OUT on this half.
    pub fn in_pending(&self, s: Side) -> bool {
        self.in_pending[s.min(1)]
    }
}

/// The parameter's value now. A Pattern Player unit (rc.41) has its own controls on the same
/// knobs: D/W = Volume, knobs 1-3 = Pattern, Pitch, Decay.
pub fn fx_value(eng: &Engine, unit: usize, param: FxParam) -> f32 {
    let u = &eng.fx.units[unit.min(eng.fx.units.len() - 1)];
    match param {
        FxParam::DryWet if u.mode == FxMode::PatternPlayer => u.pp.volume,
        FxParam::DryWet => u.dw,
        FxParam::Knob(i) => match u.mode {
            FxMode::Group => u.amount[i.min(2)],
            FxMode::Single => u.k[i.min(2)],
            FxMode::PatternPlayer => match i {
                0 => u.pp.pattern_knob(),
                1 => u.pp.pitch,
                _ => u.pp.decay,
            },
        },
    }
}

/// The effect after the slot's one in the FX Pre-Selection (the first after the end or when it is
/// not there).
pub fn next_effect(presel: &[crate::fx::FxKind], cur: crate::fx::FxKind) -> Option<crate::fx::FxKind> {
    let n = presel.len();
    if n == 0 {
        return None;
    }
    Some(match presel.iter().position(|&k| k == cur) {
        Some(i) => presel[(i + 1) % n],
        None => presel[0],
    })
}

/// The deck's TAP (as the GRID page's): the BPM after the fourth tap within `TAP_RESET_SECS`.
pub fn tap(taps: &mut Vec<f64>, now: f64, deck: &mut crate::engine::Deck) -> Option<f64> {
    if taps.last().is_some_and(|&t| now - t > crate::grid::TAP_RESET_SECS) {
        taps.clear();
    }
    taps.push(now);
    if taps.len() > crate::grid::TAP_KEEP {
        taps.remove(0);
    }
    let b = crate::grid::tap_bpm(taps)?;
    let b = (b * 100.0).round() / 100.0;
    deck.grid_set_bpm(b);
    Some(b)
}

/// The FX and deck acts (the keyboard acts and TAP go through the app).
pub fn apply(act: &Act, eng: &mut Engine) {
    match *act {
        Act::Key(_) => {}
        Act::Fx(f) => {
            let count = eng.fx.count();
            match f {
                FxAct::Value { unit, param, v } if unit < count => {
                    let u = &mut eng.fx.units[unit];
                    let v = v.clamp(0.0, 1.0);
                    match param {
                        FxParam::DryWet if u.mode == FxMode::PatternPlayer => u.pp.volume = v,
                        FxParam::DryWet => u.dw = v,
                        FxParam::Knob(i) => match u.mode {
                            FxMode::Group => u.amount[i.min(2)] = v,
                            FxMode::Single => u.k[i.min(2)] = v,
                            FxMode::PatternPlayer => match i {
                                0 => u.pp.set_pattern_knob(v),
                                1 => u.pp.pitch = v,
                                _ => u.pp.decay = v,
                            },
                        },
                    }
                }
                FxAct::Button { unit, slot } if unit < count => {
                    let u = &mut eng.fx.units[unit];
                    let s = slot.min(2);
                    match u.mode {
                        FxMode::Group => u.slot_on[s] = !u.slot_on[s],
                        // Pattern Player: button 1 Ducking, 2 / 3 Sample previous / next
                        FxMode::PatternPlayer => match s {
                            0 => u.pp.ducking = !u.pp.ducking,
                            1 => u.pp.step_sample(-1),
                            _ => u.pp.step_sample(1),
                        },
                        FxMode::Single => {
                            if u.kinds[0].momentary(s) {
                                u.lfo_reset();
                            } else {
                                u.b[s] = !u.b[s];
                            }
                        }
                    }
                }
                // a Pattern Player unit's FX On is its Play / Stop
                FxAct::On { unit } if unit < count && eng.fx.units[unit].mode == FxMode::PatternPlayer => {
                    let beat = eng.fx_clock;
                    eng.fx.pp_play(unit, beat);
                }
                FxAct::On { unit } if unit < count => eng.fx.units[unit].on = !eng.fx.units[unit].on,
                FxAct::NextEffect { unit, slot } if unit < count => {
                    let u = &eng.fx.units[unit];
                    let s = match u.mode {
                        FxMode::Group => slot.min(2),
                        FxMode::Single => 0,
                        // no effect selector on a Pattern Player
                        FxMode::PatternPlayer => return,
                    };
                    if let Some(k) = next_effect(&eng.fx.presel, u.kinds[s]) {
                        eng.fx.select(unit, s, k);
                    }
                }
                _ => {}
            }
        }
        Act::Deck(d, a) => {
            let deck = &mut eng.decks[d.min(NDECKS - 1)];
            match a {
                DeckAct::LoopPush => {
                    let i = deck.loop_idx;
                    deck.loop_size_click(i);
                }
                // without the deck's MOVE page at hand: the MOVE page's default size
                DeckAct::BeatJump(n) => deck.beat_jump(n),
                // without the deck's MOVE page at hand: the MOVE page's default size
                DeckAct::MoveJump(n) => apply_move_jump(deck, n, MoveSize::Beats(7)),
                DeckAct::JumpStart => deck.jump_to_start(),
                DeckAct::Seek(n) => {
                    if let Some(frames) = deck.track.as_ref().map(|t| t.frames as f64) {
                        let target = deck.pos + n as f64 * SEEK_STEP * frames;
                        deck.seek_to(target.max(0.0));
                    }
                }
                DeckAct::LoopMove(n) => deck.move_by(MoveMode::Loop, MoveSize::Beats(5), n as f64),
                DeckAct::DeleteHotcue(n) => {
                    if let Some(i) = deck.hotcue_index(n.min(HOTCUES - 1)) {
                        deck.delete_cue(i);
                    }
                }
                DeckAct::Tap => {}
                // the app sends it to the Loop Deck (ui_controller.rs)
                DeckAct::LoopRow { .. } | DeckAct::LoopLoad | DeckAct::LoopBrowse(_) => {}
            }
        }
    }
}

/// "Beatjump by move size": `n` steps of the deck's Move size (HV-008; HV-167: no longer what the BEAT buttons do).
pub fn apply_move_jump(deck: &mut crate::engine::Deck, n: f64, size: MoveSize) {
    let beats = deck.move_beats(size);
    deck.beat_jump(n * beats);
}

// ---- LEDs ---------------------------------------------------------------------------------------

/// LED index of a bottom button.
pub fn transport_led(s: Side, t: Tb) -> usize {
    let left = [17, 16, 19, 18, 21, 20, 23, 22]; // IN OUT <BEAT BEAT> CUE CUP PLAY SYNC
    let right = [15, 14, 13, 12, 11, 10, 9, 8];
    (if s == LEFT { left } else { right })[t.hotcue()]
}
/// LED index of FX ON and FX buttons 1-3 of a half.
pub fn fx_led(s: Side, button: Option<usize>) -> usize {
    let base = if s == LEFT { 4 } else { 0 };
    match button {
        None => base + 3,
        Some(i) => base + 2 - i.min(2),
    }
}
pub fn assign_led(s: Side, i: usize) -> usize {
    24 + s.min(1) * 2 + i.min(1)
}
pub const SHIFT_LED: usize = 28;
pub const HOTCUE_LED: usize = 29;
/// The green HOTCUE light (the original's MIDI mode): always off here.
pub const MIDI_LED: usize = 30;

/// The LED of a button (the encoders' push buttons have none).
pub fn button_led(b: Button) -> Option<usize> {
    Some(match b {
        Button::FxOn(s) => fx_led(s, None),
        Button::Fx(s, i) => fx_led(s, Some(i)),
        Button::Assign(s, i) => assign_led(s, i),
        Button::Transport(s, t) => transport_led(s, t),
        Button::Shift => SHIFT_LED,
        Button::Hotcue => HOTCUE_LED,
        Button::BrowsePush(_) | Button::LoopPush(_) => return None,
    })
}

/// HV-167: how far deck `d` is from the tempo master's beat, as the deck's Phase Meter shows it (-0.5..0.5 beat,
/// negative: the bar goes left). None without a master deck other than `d`, or without a song.
pub fn phase_meter_offset(eng: &Engine, d: usize) -> Option<f64> {
    let deck = &eng.decks[d];
    deck.track.as_ref()?;
    let m = eng.master_deck.filter(|&m| m != d && eng.decks[m].track.is_some())?;
    let mut df = deck.phase() - eng.decks[m].phase();
    if df > 0.5 {
        df -= 1.0;
    }
    if df < -0.5 {
        df += 1.0;
    }
    Some(df)
}

/// The Phase Meter's "in phase" band (the meter's bar turns green inside it).
pub const PHASE_METER_BAND: f64 = 0.03;

/// Whether a button with this job on this half is lit.
fn job_lit(m: &Mapper, job: Job, s: Side, eng: &Engine) -> bool {
    let d = m.decks[s];
    let deck = &eng.decks[d];
    let units = m.fx_units(eng.fx.four);
    let unit = (units[s] < eng.fx.count()).then(|| &eng.fx.units[units[s]]);
    use Job::*;
    match job {
        ShiftKey => m.shift,
        HotcueKey => m.hotcue,
        FxOn => unit.is_some_and(|u| if u.mode == FxMode::PatternPlayer { u.pp.playing } else { u.on }),
        FxButton(i) => unit.is_some_and(|u| {
            let i = (i as usize).min(2);
            match u.mode {
                FxMode::Group => u.slot_on[i],
                FxMode::PatternPlayer => i == 0 && u.pp.ducking,
                FxMode::Single => u.b[i] && !u.kinds[0].momentary(i),
            }
        }),
        FxAssign(i) => {
            let u = units[(i as usize).min(1)];
            u < eng.fx.count() && deck.fx[u.min(deck.fx.len() - 1)]
        }
        SetMaster => eng.master_deck == Some(d),
        Snap => eng.snap,
        CueStabGlide => eng.cue_stab_glide,
        Quant => eng.quant,
        LoopIn => m.in_pending(s) || deck.loop_on,
        LoopOut | LoopActive => deck.loop_on,
        Play => deck.playing,
        Sync => deck.sync,
        KeyLock => deck.keylock,
        Cue => deck.track.is_some() && !deck.playing,
        // flashes with the beat while playing
        Cup => deck.playing && deck.phase() < 0.5,
        Hotcue(n) | DeleteHotcue(n) => deck.hotcue_index((n as usize).min(HOTCUES - 1)).is_some(),
        // the BEAT buttons mimic the Phase Meter (X1 MK1 manual, "The BEAT JUMP buttons will light up mimicking
        // TRAKTOR's Phase Meter"): the side the meter's bar goes to, once the deck is out of phase
        BeatJumpBack => phase_meter_offset(eng, d).is_some_and(|o| o < -PHASE_METER_BAND),
        BeatJumpFwd => phase_meter_offset(eng, d).is_some_and(|o| o > PHASE_METER_BAND),
        _ => false,
    }
}

/// The 31 brightness values for a unit: each button lit by its job in the layer that is on.
pub fn led_frame(m: &Mapper, eng: &Engine, on: u8, off: u8) -> [u8; NLEDS] {
    let mut f = [off; NLEDS];
    let layer = m.layer();
    for c in all_controls() {
        let Control::Button(b) = c else { continue };
        let Some(i) = button_led(b) else { continue };
        let job = match m.map.get(c, Layer::Normal) {
            k if k.is_key() => k,
            _ => m.map.get(c, layer),
        };
        f[i] = if job_lit(m, job, c.side(), eng) { on } else { off };
    }
    // HV-156: a half whose deck is a Loop Deck shows its eight loops on the bottom buttons
    for s in [LEFT, RIGHT] {
        let d = m.decks[s].min(NDECKS - 1);
        if !eng.decks[d].loopdeck {
            continue;
        }
        for (row, &t) in TRANSPORT.iter().enumerate() {
            f[transport_led(s, t)] = loop_led(eng, d, row, on, off);
        }
    }
    f[MIDI_LED] = 0;
    f
}

/// HV-156: the row a loop picked on the X1 goes into: the row last touched (a button press or a click on screen), else the first empty
/// row, else row 1 (index 0).
pub fn selected_row(touched: Option<u8>, eng: &Engine, d: usize) -> usize {
    use crate::looprec::State;
    if let Some(k) = touched {
        return (k as usize).min(crate::loopdeck::LANES - 1);
    }
    eng.loopdecks[d.min(NDECKS - 1)].as_ref().and_then(|ld| ld.lanes.iter().position(|l| l.rec.state == State::Empty)).unwrap_or(0)
}

/// The DIM level of the loop buttons: a third of the way from off to on.
pub fn dim_level(on: u8, off: u8) -> u8 {
    (off as u16 + (on as u16).saturating_sub(off as u16) / 3) as u8
}

/// HV-156: the LED of loop `row` of Loop Deck `d`: off = empty, DIM = holds audio and is stopped, bright = playing, blinking with the
/// Master Clock's beat (bright in the first half of the beat) = armed or recording. (Queued starts and stops are DEV3's `queued` flag,
/// private to looprec.rs, so they show as the state the loop is in until the beat.)
pub fn loop_led(eng: &Engine, d: usize, row: usize, on: u8, off: u8) -> u8 {
    use crate::looprec::State;
    let Some(l) = eng.loopdecks[d].as_ref().and_then(|ld| ld.lanes.get(row)) else { return off };
    match l.rec.state {
        State::Empty => off,
        State::Armed | State::Recording => if l.rec.beat_now().rem_euclid(1.0) < 0.5 { on } else { off },
        State::Ready if l.rec.playing => on,
        State::Ready => dim_level(on, off),
    }
}

// ---- Traktor's settings file (.tsi) ------------------------------------------------------------

/// What a Traktor Settings.tsi says about the X1 MK1s.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TsiImport {
    pub shift_mode: Option<LayerMode>,
    pub hotcue_mode: Option<LayerMode>,
    pub led_on: Option<u32>,
    pub led_off: Option<u32>,
    pub first: Option<[usize; 2]>,
    pub second: Option<[usize; 2]>,
    /// Per unit in Traktor's order (1st, 2nd): its serial and its mapping.
    pub maps: Vec<(String, Mapping)>,
    /// What Harvesta can not do the same way, control by control.
    pub notes: Vec<String>,
}

impl TsiImport {
    /// The settings with what the file holds (units in Traktor's order become 1st and 2nd).
    pub fn apply_to(&self, s: &mut X1Settings) {
        if let Some(m) = self.shift_mode {
            s.shift_mode = m;
        }
        if let Some(m) = self.hotcue_mode {
            s.hotcue_mode = m;
        }
        if let Some(v) = self.led_on {
            s.led_on = v;
        }
        if let Some(v) = self.led_off {
            s.led_off = v;
        }
        if let Some(p) = self.first {
            s.first = p;
        }
        if let Some(p) = self.second {
            s.second = p;
        }
        for (i, (serial, _)) in self.maps.iter().enumerate().take(2) {
            s.units[i] = Some(serial.clone());
        }
    }
}

/// `Value` of a settings entry.
pub(crate) fn tsi_value<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let key = format!("Name=\"{name}\"");
    let i = text.find(&key)? + key.len();
    let rest = &text[i..];
    let end = rest.find('>')?;
    let v = rest[..end].find("Value=\"")? + 7;
    let tail = &rest[v..];
    Some(&tail[..tail.find('"')?])
}

pub(crate) fn base64_decode(s: &str) -> Option<Vec<u8>> {
    let val = |c: u8| -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        } as u32)
    };
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0u32);
    for &c in s.as_bytes() {
        if c == b'=' {
            break;
        }
        if c.is_ascii_whitespace() {
            continue;
        }
        acc = acc << 6 | val(c)?;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Some(out)
}

/// The chunks of a Traktor controller blob: 4-byte tag, big-endian u32 length, body.
pub(crate) fn tsi_chunks(b: &[u8]) -> Vec<(&str, &[u8])> {
    let mut out = Vec::new();
    let mut i = 0;
    while i + 8 <= b.len() {
        let tag = std::str::from_utf8(&b[i..i + 4]).unwrap_or("????");
        let len = u32::from_be_bytes([b[i + 4], b[i + 5], b[i + 6], b[i + 7]]) as usize;
        let Some(body) = b.get(i + 8..i + 8 + len) else { break };
        out.push((tag, body));
        i += 8 + len;
    }
    out
}
pub(crate) fn be32(b: &[u8], i: usize) -> Option<u32> {
    b.get(i..i + 4).map(|x| u32::from_be_bytes([x[0], x[1], x[2], x[3]]))
}
/// A u32 character count and UTF-16 big-endian text; the text and the bytes used.
pub(crate) fn tsi_string(b: &[u8]) -> Option<(String, usize)> {
    let n = be32(b, 0)? as usize;
    let raw = b.get(4..4 + 2 * n)?;
    let units: Vec<u16> = raw.chunks(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
    Some((String::from_utf16_lossy(&units), 4 + 2 * n))
}

/// One "In" assignment of Traktor's mapping.
#[derive(Clone, Debug)]
struct TsiRow {
    cmd: u32,
    /// The assignment's settings (CMAD): [2] interaction mode, [3] deck assignment, [11] value,
    /// [13]/[15] and [16]/[18] the two modifier conditions (modifier, value).
    f: Vec<u32>,
}
impl TsiRow {
    fn field(&self, i: usize) -> u32 {
        self.f.get(i).copied().unwrap_or(0)
    }
    /// Interaction mode: 3 direct, 4 relative, 5 increment, 6 decrement.
    fn mode(&self) -> u32 {
        self.field(2)
    }
    fn value(&self) -> i32 {
        self.field(11) as i32
    }
    /// Applies with every modifier at 0, which is where Traktor starts (the FX units in Group
    /// mode, no IN waiting, no loop): the conditions Harvesta's jobs stand for.
    fn in_base_state(&self) -> bool {
        (self.field(13) == 0 || self.field(15) == 0) && (self.field(16) == 0 || self.field(18) == 0)
    }
}

/// Traktor commands that only set its modifiers or the move settings for another assignment.
const TSI_HELPERS: [u32; 6] = [2548, 2549, 2550, 2551, 2391, 2372];

/// Traktor's control name ("Shift.Left.PLAY", "Norm.Right.HOTCUE 3") as a control and layer.
fn tsi_control(name: &str) -> Option<(Control, Layer)> {
    let mut p = name.splitn(3, '.');
    let (layer, side, ctl) = (p.next()?, p.next()?, p.next()?);
    let shift = match layer {
        "Norm" => false,
        "Shift" => true,
        _ => return None,
    };
    let s = match side {
        "Left" => LEFT,
        "Right" => RIGHT,
        _ => return None,
    };
    if let Some(n) = ctl.strip_prefix("HOTCUE ") {
        let n: usize = n.trim().parse().ok()?;
        let t = *TRANSPORT.get(n.checked_sub(1)?)?;
        return Some((Control::Button(Button::Transport(s, t)), if shift { Layer::HotcueShift } else { Layer::Hotcue }));
    }
    let b = |x: Button| Some(Control::Button(x));
    let c = match ctl {
        "BROWSE" => Some(Control::Encoder(Encoder::Browse(s))),
        "SIZE" => Some(Control::Encoder(Encoder::Loop(s))),
        "LOAD" => b(Button::BrowsePush(s)),
        "LOOP" => b(Button::LoopPush(s)),
        "FX 1" => b(Button::Assign(s, 0)),
        "FX 2" => b(Button::Assign(s, 1)),
        "ON" => b(Button::FxOn(s)),
        "1" | "2" | "3" => b(Button::Fx(s, ctl.parse::<usize>().ok()? - 1)),
        "D/W" => Some(Control::Knob(Knob::DryWet(s))),
        "P1" | "P2" | "P3" => Some(Control::Knob(Knob::Fx(s, ctl[1..].parse::<usize>().ok()? - 1))),
        _ => {
            let t = match ctl {
                "IN" => Tb::In,
                "OUT" => Tb::Out,
                "< BEAT" => Tb::BeatBack,
                "> BEAT" => Tb::BeatFwd,
                "CUE" => Tb::Cue,
                "CUP" => Tb::Cup,
                "PLAY" => Tb::Play,
                "SYNC" => Tb::Sync,
                _ => return None,
            };
            b(Button::Transport(s, t))
        }
    }?;
    Some((c, if shift { Layer::Shift } else { Layer::Normal }))
}

/// The Harvesta job of one of Traktor's assignments (`group`: all of the control's assignments in
/// the layer, for the move commands that take their mode from another one).
fn tsi_job(row: &TsiRow, c: Control, group: &[&TsiRow]) -> Option<Job> {
    use Job::*;
    let v = row.value();
    let slot = |base: u32| (row.cmd - base) as u8;
    Some(match row.cmd {
        100 => Play,
        400 => KeyLock,
        125 => Sync,
        2240 => Tap,
        206 => Cue,
        204 => Cup,
        103 => JumpStart,
        2306 if row.mode() == 6 || (row.mode() != 5 && v < 0) => PrevCue,
        2306 => NextCue,
        123 if row.mode() == 6 => TempoDown,
        123 if row.mode() == 5 => TempoUp,
        406 if v < 0 => BendDown,
        406 => BendUp,
        2328 => Hotcue(v.clamp(0, 7) as u8),
        2331 => DeleteHotcue(v.clamp(0, 7) as u8),
        3076 => Load,
        4209 => OnlyBrowser,
        2192 => LoopPush,
        202 => LoopActive,
        2293 => SetMaster,
        2311 => Snap,
        2313 => Quant,
        369 => FxOn,
        370..=372 => FxButton(slot(370)),
        // the slot's effect, one step on (a direct pick of an effect has no Harvesta job)
        362..=364 if row.mode() == 5 => NextEffect(slot(362)),
        365 => DryWet,
        366..=368 => FxKnob(slot(366)),
        321 => FxAssign(0),
        338 => FxAssign(1),
        3200 => Browse,
        2196 => LoopSize,
        2392 => LoopIn,
        // 2317: OUT with no IN waiting (the automatic loop); 2393 after IN
        2393 | 2317 => LoopOut,
        // Move: the encoders move the loop (move mode 6) or seek; the buttons jump
        2351 if c.kind() == Kind::Encoder => {
            let mode = group.iter().find(|r| r.cmd == 2372).map(|r| r.value());
            if mode == Some(6) { LoopMove } else { Seek }
        }
        // Traktor's own X1 default: the BEAT buttons are 1 beat (HV-167)
        2351 if row.mode() == 6 => BeatJumpBack,
        2351 if row.mode() == 5 => BeatJumpFwd,
        _ => return None,
    })
}

/// Reads a Traktor 3.11.1 Traktor Settings.tsi: the Traktor X1 Preferences (DeviceIO.KontrolX1.*)
/// and, from DeviceIO.Config.Controller, each X1 MK1's serial and mapping, control by control.
/// Behaviour facts only: Traktor's command numbers stand for the jobs they do on the user's units.
pub fn import_tsi(text: &str) -> TsiImport {
    let mut out = TsiImport::default();
    let num = |k: &str| tsi_value(text, k).and_then(|v| v.trim().parse::<u32>().ok());
    let mode = |k: &str| num(k).map(|v| if v == 0 { LayerMode::Hold } else { LayerMode::Toggle });
    out.shift_mode = mode("DeviceIO.KontrolX1.ModMode.Shift");
    out.hotcue_mode = mode("DeviceIO.KontrolX1.ModMode.Hotcue");
    out.led_on = num("DeviceIO.KontrolX1.LED.Brightness").map(|v| v.min(100));
    out.led_off = num("DeviceIO.KontrolX1.LED.Brightness.Off").map(|v| v.min(100));
    out.first = num("DeviceIO.KontrolX1.DefaultMapping.1st").and_then(|v| PAIR_CHOICES.get(v as usize).copied());
    out.second = num("DeviceIO.KontrolX1.DefaultMapping.2nd").and_then(|v| PAIR_CHOICES.get(v as usize).copied());
    if num("DeviceIO.KontrolX1.Midi.Disable") == Some(0) {
        out.notes.push("MIDI mode (SHIFT + HOTCUE) is on in Traktor: Harvesta has no MIDI mode for this controller, SHIFT + HOTCUE does nothing.".into());
    }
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
            if tag != "DEVI" {
                continue;
            }
            let Some((name, used)) = tsi_string(devi) else { continue };
            if name != "Traktor.Kontrol X1" {
                continue;
            }
            if let Some(unit) = tsi_device(&devi[used..], &mut out.notes) {
                out.maps.push(unit);
            }
        }
    }
    if out.maps.is_empty() {
        out.notes.push("No mapping for this controller in the file.".into());
    }
    out
}

/// One X1's DDAT: its serial and its mapping (Traktor's default where the file says nothing).
fn tsi_device(b: &[u8], notes: &mut Vec<String>) -> Option<(String, Mapping)> {
    let (_, ddat) = tsi_chunks(b).into_iter().find(|(t, _)| *t == "DDAT")?;
    let mut serial = None;
    let mut rows: Vec<(u32, u32, u32, Vec<u32>)> = Vec::new();
    let mut names: HashMap<u32, String> = HashMap::new();
    for (tag, body) in tsi_chunks(ddat) {
        match tag {
            "DDPT" => {
                let (s, _) = tsi_string(body)?;
                let s = s.trim().trim_start_matches("SN-").trim_start_matches("sn-").trim().to_ascii_uppercase();
                serial = (!s.is_empty()).then_some(s);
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
                                let f = tsi_chunks(cmai.get(12..).unwrap_or(&[]))
                                    .into_iter()
                                    .find(|(t, _)| *t == "CMAD")
                                    .map(|(_, d)| d.chunks(4).filter(|c| c.len() == 4).map(|c| u32::from_be_bytes([c[0], c[1], c[2], c[3]])).collect())
                                    .unwrap_or_default();
                                rows.push((idx, typ, cmd, f));
                            }
                        }
                        "DCBM" => {
                            for (t, e) in tsi_chunks(&part[4..]) {
                                if t != "DCBM" {
                                    continue;
                                }
                                if let (Some(idx), Some((n, _))) = (be32(e, 0), e.get(4..).and_then(tsi_string)) {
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
    let serial = serial?;
    // the In assignments, per control and layer
    let mut groups: Vec<((Control, Layer), Vec<TsiRow>)> = Vec::new();
    for (idx, typ, cmd, f) in rows {
        if typ != 0 {
            continue;
        }
        let Some(name) = names.get(&idx) else { continue };
        let Some(key) = tsi_control(name) else {
            notes.push(format!("{serial}: Traktor control {name} is not known to Harvesta (command {cmd})."));
            continue;
        };
        let row = TsiRow { cmd, f };
        match groups.iter_mut().find(|(k, _)| *k == key) {
            Some((_, v)) => v.push(row),
            None => groups.push((key, vec![row])),
        }
    }
    let mut m = Mapping::traktor_default();
    // a control Traktor gives nothing in Normal or SHIFT does nothing there
    if !groups.is_empty() {
        for c in all_controls() {
            if matches!(c, Control::Button(Button::Shift | Button::Hotcue)) {
                continue;
            }
            for layer in [Layer::Normal, Layer::Shift] {
                if !groups.iter().any(|(k, _)| *k == (c, layer)) {
                    m.set(c, layer, Job::Nothing);
                }
            }
        }
    }
    for ((c, layer), rows) in &groups {
        let base: Vec<&TsiRow> = rows.iter().filter(|r| r.in_base_state()).collect();
        if base.is_empty() {
            continue;
        }
        let found = base.iter().find_map(|r| tsi_job(r, *c, &base).map(|j| (j, *r)));
        match found {
            Some((job, row)) => {
                m.set(*c, *layer, job);
                // Traktor's deck assignment: 0 the left deck, 2 the right deck of the unit
                let want = if c.side() == LEFT { 0 } else { 2 };
                let a = row.field(3);
                if !job.global() && a != want && a != 0 {
                    notes.push(format!("{serial}: {} ({}) drives another deck in Traktor (assignment {a}); Harvesta uses the half's deck.", c.name(), layer.name()));
                }
            }
            None => {
                let cmds: Vec<String> = base
                    .iter()
                    .filter(|r| !TSI_HELPERS.contains(&r.cmd))
                    .map(|r| match r.cmd {
                        362..=364 => format!("{} (pick effect {} directly)", r.cmd, r.value()),
                        n => n.to_string(),
                    })
                    .collect();
                if !cmds.is_empty() {
                    notes.push(format!(
                        "{serial}: {} ({}): Traktor command {} has no Harvesta job; Harvesta keeps {}.",
                        c.name(),
                        layer.name(),
                        cmds.join(", "),
                        m.get(*c, *layer).name()
                    ));
                }
            }
        }
    }
    Some((serial, m))
}

// ---- files ------------------------------------------------------------------------------------------

/// The app's data folder (where settings.txt lives).
pub fn data_dir() -> Option<std::path::PathBuf> {
    crate::app::Settings::file().and_then(|f| f.parent().map(|p| p.to_path_buf()))
}
pub fn mapping_path(dir: &std::path::Path, serial: &str) -> std::path::PathBuf {
    let safe: String = serial.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_ascii_uppercase();
    dir.join(format!("x1-mapping-{safe}.txt"))
}
/// The unit's saved mapping, or Traktor's default.
pub fn load_mapping_from(dir: &std::path::Path, serial: &str) -> Mapping {
    std::fs::read_to_string(mapping_path(dir, serial)).ok().and_then(|t| Mapping::parse(&t)).unwrap_or_else(Mapping::traktor_default)
}
pub fn save_mapping_to(dir: &std::path::Path, serial: &str, m: &Mapping) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    std::fs::write(mapping_path(dir, serial), m.to_text())
}
pub fn load_settings_from(dir: &std::path::Path) -> X1Settings {
    std::fs::read_to_string(dir.join("x1.txt")).map(|t| X1Settings::parse(&t)).unwrap_or_default()
}
pub fn save_settings_to(dir: &std::path::Path, s: &X1Settings) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    std::fs::write(dir.join("x1.txt"), s.to_text())
}

// ---- device threads -------------------------------------------------------------------------------

/// Connection state of a unit, for the Controller Manager and the header.
#[derive(Clone, Debug, PartialEq)]
pub enum UnitState {
    /// Seen before, not there now.
    Searching,
    /// Opened and started, no report yet.
    Connected,
    /// Reports arrive: the unit drives its decks.
    Reading,
    Error(String),
}
impl UnitState {
    pub fn text(&self) -> String {
        match self {
            UnitState::Searching => "not connected (looking for it every second)".into(),
            UnitState::Connected => "connected, waiting for its first report".into(),
            UnitState::Reading => "connected, driving its decks".into(),
            UnitState::Error(e) => format!("error: {e}"),
        }
    }
    pub fn driving(&self) -> bool {
        matches!(self, UnitState::Connected | UnitState::Reading)
    }
}

pub struct UnitInfo {
    pub serial: String,
    pub decks: [usize; 2],
    pub state: UnitState,
    /// The frame the UI wants shown.
    pub leds: [u8; NLEDS],
    pub recovery: Recovery,
}

/// How long a unit may stay without a report after connecting (or after a recovery step) before
/// the next recovery step. On the laptop both units report within a second of the start sequence;
/// on 7 Nov (rc.14) one start in about a dozen left one unit with no report at all.
pub const FIRST_REPORT_WAIT: Duration = Duration::from_millis(1500);
/// Reopens of the handle (like `request_reconnect`) after the start sequence was sent again.
pub const MAX_REOPENS: u32 = 2;
/// In the text of a unit whose recovery ran out (the pre-gig check looks for it).
pub const RECOVERY_GAVE_UP: &str = "recovery gave up";
/// In the text of a unit still recovering.
pub const RECOVERING: &str = "recovering";
/// Between the first opens of units found in the same scan, so their start sequences do not
/// reach NI's driver at the same moment.
pub const STAGGER: Duration = Duration::from_millis(150);

/// A recovery step for a unit with no first report.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    /// The start sequence again on the open handle.
    Resend,
    /// Close the handle and open it again (the n-th time).
    Reopen(u32),
    /// Nothing more to try: keep reading (a button press still gets through).
    GiveUp,
}
/// The step after `done` steps on the current wait for a first report.
pub fn next_step(done: u32) -> Step {
    match done {
        0 => Step::Resend,
        n if n <= MAX_REOPENS => Step::Reopen(n),
        _ => Step::GiveUp,
    }
}

/// A unit's self-recovery: what it needed this session, and where the current wait stands.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Recovery {
    /// Times the start sequence was sent again (since the app started).
    pub resent: u32,
    /// Times the handle was reopened for want of a report (since the app started).
    pub reopened: u32,
    /// Steps taken on the current wait for a first report (0: none, or the unit reports).
    pub steps: u32,
    /// The current wait ran out of steps.
    pub gave_up: bool,
}
impl Recovery {
    /// "start resent 1×, reopened 0×"
    pub fn counts(&self) -> String {
        format!("start resent {}×, reopened {}×", self.resent, self.reopened)
    }
    /// The health-log line for `step`, taken `waited` after the connect or the last step (self:
    /// the recovery before the step).
    pub fn log_line(&self, serial: &str, step: Step, waited: Duration) -> String {
        let since = if self.steps == 0 { "connecting" } else { "the last recovery step" };
        let (what, after) = match step {
            Step::Resend => ("start sequence sent again".to_string(), Recovery { resent: self.resent + 1, ..*self }),
            Step::Reopen(n) => (format!("reopening the connection ({n} of {MAX_REOPENS})"), Recovery { reopened: self.reopened + 1, ..*self }),
            Step::GiveUp => (format!("{RECOVERY_GAVE_UP}, still reading (a button press gets through)"), *self),
        };
        format!("{serial}: no report {:.1} s after {since}: {what} (this session: {})", waited.as_secs_f64(), after.counts())
    }
}

/// The unit's status text with its recovery: "connected, driving its decks (recovered: start
/// resent 1×, reopened 0×)", "connected, waiting for its first report (recovering: …)".
pub fn unit_text(st: &UnitState, r: &Recovery) -> String {
    let base = st.text();
    match st {
        UnitState::Connected if r.gave_up => format!("{base} ({RECOVERY_GAVE_UP}: {})", r.counts()),
        UnitState::Connected if r.steps > 0 => format!("{base} ({RECOVERING}: {})", r.counts()),
        _ if r.resent + r.reopened > 0 => format!("{base} (recovered: {})", r.counts()),
        _ => base,
    }
}

/// What the device threads and the UI thread share.
#[derive(Default)]
pub struct Shared {
    pub units: Mutex<Vec<UnitInfo>>,
    pub stop: AtomicBool,
    /// Units asked to drop and reopen their connection (`request_reconnect`).
    reconnect: Mutex<Vec<String>>,
    /// Units showing every LED until then (`led_test`).
    led_test: Mutex<Vec<(String, Instant)>>,
    /// `FIRST_REPORT_WAIT` in ms where not 0 (the tests wait less).
    pub first_wait_ms: AtomicU64,
}

/// The running X1 modules, for `request_reconnect` and `led_test`.
static REGISTRY: Mutex<Vec<std::sync::Weak<Shared>>> = Mutex::new(Vec::new());

/// How long `led_test` lights every LED.
pub const LED_TEST: Duration = Duration::from_millis(1000);

/// Makes a module reachable by `request_reconnect` and `led_test`.
pub fn register(shared: &Arc<Shared>) {
    if let Ok(mut g) = REGISTRY.lock() {
        g.retain(|w| w.strong_count() > 0);
        g.push(Arc::downgrade(shared));
    }
}
fn registered() -> Vec<Arc<Shared>> {
    REGISTRY.lock().map(|g| g.iter().filter_map(|w| w.upgrade()).collect()).unwrap_or_default()
}

/// Drops the unit's connection and opens it again (as after an unplug: its held controls are let
/// go, then it reconnects within about a second). Unknown serials are ignored.
pub fn request_reconnect(serial: &str) {
    let serial = serial.to_ascii_uppercase();
    for sh in registered() {
        if let Ok(mut g) = sh.reconnect.lock() {
            if !g.contains(&serial) {
                g.push(serial.clone());
            }
        }
    }
}

/// Lights every LED of the unit at full brightness for `LED_TEST` (about 1 s), then its normal
/// frame again.
pub fn led_test(serial: &str) {
    let serial = serial.to_ascii_uppercase();
    let until = Instant::now() + LED_TEST;
    for sh in registered() {
        if let Ok(mut g) = sh.led_test.lock() {
            g.retain(|(s, _)| *s != serial);
            g.push((serial.clone(), until));
        }
    }
}

impl Shared {
    fn take_reconnect(&self, serial: &str) -> bool {
        let Ok(mut g) = self.reconnect.lock() else { return false };
        let n = g.len();
        g.retain(|s| s != serial);
        g.len() != n
    }
    /// The LED test is on for the unit.
    fn testing_leds(&self, serial: &str) -> bool {
        let Ok(mut g) = self.led_test.lock() else { return false };
        let now = Instant::now();
        g.retain(|(_, t)| *t > now);
        g.iter().any(|(s, _)| s == serial)
    }
    /// The decks the UI drives a unit's halves with (Default Setups).
    pub fn set_decks(&self, serial: &str, decks: [usize; 2]) {
        if let Ok(mut g) = self.units.lock() {
            if let Some(u) = g.iter_mut().find(|u| u.serial == serial) {
                u.decks = decks;
            }
        }
    }
    /// The frame the unit shows now.
    pub fn leds_of(&self, serial: &str) -> Option<[u8; NLEDS]> {
        self.leds(serial)
    }
    fn set_state(&self, serial: &str, st: UnitState) {
        if let Ok(mut g) = self.units.lock() {
            if let Some(u) = g.iter_mut().find(|u| u.serial == serial) {
                u.state = st;
            }
        }
    }
    fn leds(&self, serial: &str) -> Option<[u8; NLEDS]> {
        self.units.lock().ok()?.iter().find(|u| u.serial == serial).map(|u| u.leds)
    }
    /// The UI's frame for a unit.
    pub fn set_leds(&self, serial: &str, f: [u8; NLEDS]) {
        if let Ok(mut g) = self.units.lock() {
            if let Some(u) = g.iter_mut().find(|u| u.serial == serial) {
                u.leds = f;
            }
        }
    }
    fn first_wait(&self) -> Duration {
        match self.first_wait_ms.load(Ordering::Relaxed) {
            0 => FIRST_REPORT_WAIT,
            ms => Duration::from_millis(ms),
        }
    }
    /// Changes a unit's recovery.
    fn recovery(&self, serial: &str, f: impl FnOnce(&mut Recovery)) {
        if let Ok(mut g) = self.units.lock() {
            if let Some(u) = g.iter_mut().find(|u| u.serial == serial) {
                f(&mut u.recovery);
            }
        }
    }
    fn recovery_of(&self, serial: &str) -> Recovery {
        self.units.lock().ok().and_then(|g| g.iter().find(|u| u.serial == serial).map(|u| u.recovery)).unwrap_or_default()
    }
    /// (serial, decks, state, recovery) of every unit seen.
    pub fn report(&self) -> Vec<(String, [usize; 2], UnitState, Recovery)> {
        self.units.lock().map(|g| g.iter().map(|u| (u.serial.clone(), u.decks, u.state.clone(), u.recovery)).collect()).unwrap_or_default()
    }
    /// (serial, decks, state) of every unit seen.
    pub fn snapshot(&self) -> Vec<(String, [usize; 2], UnitState)> {
        self.units.lock().map(|g| g.iter().map(|u| (u.serial.clone(), u.decks, u.state.clone())).collect()).unwrap_or_default()
    }
}

/// From the device threads to the UI thread.
#[derive(Clone, Debug, PartialEq)]
pub enum Msg {
    Connected { serial: String, decks: [usize; 2] },
    Input { serial: String, input: Input },
    Lost { serial: String },
}

/// An opened, started unit.
pub trait Link: Send {
    /// Waits up to `ms` for the next read; the messages it returned (none yet: empty).
    fn read(&mut self, ms: u32) -> Result<Vec<Vec<u8>>, String>;
    fn write_leds(&mut self, frame: &[u8; NLEDS]) -> Result<(), String>;
    /// Sends the start sequence again on the open handle; the next read is a first read again.
    fn restart(&mut self) -> Result<(), String>;
}
/// Finds and opens units (NI's driver; a fake in the tests).
pub trait Bus: Send + Sync {
    fn paths(&self) -> Vec<String>;
    fn open(&self, path: &str) -> Result<Box<dyn Link>, String>;
}

pub type Wake = Arc<dyn Fn() + Send + Sync>;

/// LED frames go out at most this often.
pub const LED_EVERY: Duration = Duration::from_millis(16);
/// How long a read is waited for before the LEDs get a turn.
const READ_SLICE_MS: u32 = 8;

/// One unit's thread: find it, open it, read it, light it; after a failure try again every
/// `retry`. Returns when `shared.stop` is set.
pub fn run_unit(serial: String, decks: [usize; 2], bus: Arc<dyn Bus>, shared: Arc<Shared>, tx: Sender<Msg>, wake: Wake, retry: Duration) {
    let mut last_err = String::new();
    let mut reopening = false;
    while !shared.stop.load(Ordering::Relaxed) {
        let Some(path) = bus.paths().into_iter().find(|p| serial_of_path(p).as_deref() == Some(serial.as_str())) else {
            shared.set_state(&serial, UnitState::Searching);
            std::thread::sleep(retry);
            continue;
        };
        let mut link = match bus.open(&path) {
            Ok(l) => l,
            Err(e) => {
                if e != last_err {
                    crate::health::event("x1", &format!("{serial}: could not open: {e}"));
                    last_err = e.clone();
                }
                shared.set_state(&serial, UnitState::Error(e));
                std::thread::sleep(retry);
                continue;
            }
        };
        last_err.clear();
        if !std::mem::take(&mut reopening) {
            // a new wait for a first report (a reopen of the recovery goes on with its steps)
            shared.recovery(&serial, |r| {
                r.steps = 0;
                r.gave_up = false;
            });
        }
        shared.set_state(&serial, UnitState::Connected);
        crate::health::event("x1", &format!("{serial} connected: decks {}", pair_name(decks)));
        let _ = tx.send(Msg::Connected { serial: serial.clone(), decks });
        wake();
        let err = session(&serial, &mut *link, &shared, &tx, &wake);
        drop(link);
        let _ = tx.send(Msg::Lost { serial: serial.clone() });
        wake();
        if shared.stop.load(Ordering::Relaxed) {
            break;
        }
        if err == REOPEN_FOR_REPORT {
            // the recovery's reopen (logged by the session): open again at once, still "connected"
            reopening = true;
            std::thread::sleep(retry.min(REOPEN_PAUSE));
            continue;
        }
        crate::health::event("x1", &format!("{serial} lost: {err}"));
        shared.set_state(&serial, UnitState::Error(format!("{err} (reconnecting)")));
        std::thread::sleep(retry);
    }
}

/// What `session` returns when the recovery wants the handle reopened.
const REOPEN_FOR_REPORT: &str = "no report: reopening";
/// Between closing a unit's handle and opening it again for the recovery.
const REOPEN_PAUSE: Duration = Duration::from_millis(100);

/// Reads and lights an open unit until it fails (the error) or `stop`. While the unit has given
/// no report, every `Shared::first_wait` the next recovery step (`next_step`): the start sequence
/// again, then (returning `REOPEN_FOR_REPORT`) a reopen, at most `MAX_REOPENS` times; after that it
/// only keeps reading. Reports are taken whenever they come.
fn session(serial: &str, link: &mut dyn Link, shared: &Shared, tx: &Sender<Msg>, wake: &Wake) -> String {
    let mut parser = Parser::default();
    let mut reading = false;
    let wait = shared.first_wait();
    let mut since = Instant::now();
    let mut sent: Option<[u8; NLEDS]> = None;
    let mut sent_at: Option<Instant> = None;
    let mut inputs = Vec::new();
    // a reconnect asked for while the unit was away is done by this new session
    shared.take_reconnect(serial);
    while !shared.stop.load(Ordering::Relaxed) {
        if shared.take_reconnect(serial) {
            return "reconnect requested".into();
        }
        let msgs = match link.read(READ_SLICE_MS) {
            Ok(m) => m,
            Err(e) => return e,
        };
        if !msgs.is_empty() {
            if !reading {
                reading = true;
                let r = shared.recovery_of(serial);
                if r.steps > 0 {
                    crate::health::event("x1", &format!("{serial}: first report after {} recovery step(s), driving its decks (this session: {})", r.steps, r.counts()));
                }
                shared.recovery(serial, |r| {
                    r.steps = 0;
                    r.gave_up = false;
                });
                shared.set_state(serial, UnitState::Reading);
            }
            for m in &msgs {
                parser.message(m, &mut inputs);
            }
            if !inputs.is_empty() {
                for input in inputs.drain(..) {
                    if tx.send(Msg::Input { serial: serial.to_string(), input }).is_err() {
                        return "the app stopped listening".into();
                    }
                }
                wake();
            }
        } else if !reading && since.elapsed() >= wait {
            let r = shared.recovery_of(serial);
            if !r.gave_up {
                let step = next_step(r.steps);
                crate::health::event("x1", &r.log_line(serial, step, since.elapsed()));
                since = Instant::now();
                match step {
                    Step::Resend => {
                        shared.recovery(serial, |r| {
                            r.resent += 1;
                            r.steps += 1;
                        });
                        if let Err(e) = link.restart() {
                            return format!("start sequence: {e}");
                        }
                    }
                    Step::Reopen(_) => {
                        shared.recovery(serial, |r| {
                            r.reopened += 1;
                            r.steps += 1;
                        });
                        return REOPEN_FOR_REPORT.into();
                    }
                    Step::GiveUp => shared.recovery(serial, |r| r.gave_up = true),
                }
            }
        }
        let frame = if shared.testing_leds(serial) { Some([127; NLEDS]) } else { shared.leds(serial) };
        if let Some(f) = frame {
            let due = sent_at.is_none_or(|t| t.elapsed() >= LED_EVERY);
            if due && sent != Some(f) {
                if let Err(e) = link.write_leds(&f) {
                    return format!("LEDs: {e}");
                }
                sent = Some(f);
                sent_at = Some(Instant::now());
            }
        }
    }
    "stopped".into()
}

/// The scan thread: every `every`, a thread for each unit not seen before.
pub fn run_scan(bus: Arc<dyn Bus>, shared: Arc<Shared>, tx: Sender<Msg>, wake: Wake, every: Duration) {
    while !shared.stop.load(Ordering::Relaxed) {
        let mut spawned = false;
        for path in bus.paths() {
            let Some(serial) = serial_of_path(&path) else { continue };
            let decks = {
                let Ok(mut g) = shared.units.lock() else { return };
                if g.iter().any(|u| u.serial == serial) {
                    continue;
                }
                let taken: Vec<[usize; 2]> = g.iter().map(|u| u.decks).collect();
                let decks = pair_for(&serial, &taken);
                g.push(UnitInfo { serial: serial.clone(), decks, state: UnitState::Searching, leds: [0; NLEDS], recovery: Recovery::default() });
                decks
            };
            if std::mem::replace(&mut spawned, true) {
                // the units found together (at the app's start) open one after the other
                std::thread::sleep(STAGGER.min(every));
            }
            let (b, s, t, w) = (bus.clone(), shared.clone(), tx.clone(), wake.clone());
            let name = format!("x1-{serial}");
            let _ = std::thread::Builder::new().name(name).spawn(move || run_unit(serial, decks, b, s, t, w, every));
        }
        std::thread::sleep(every);
    }
}

/// HV-281: the installed version of NI's driver for the X1, read once from Windows' driver store for the first unit
/// (one SetupAPI property read; nothing is opened or sent). `None` where there is no such driver or unit now.
pub fn driver_version() -> Option<String> {
    #[cfg(windows)]
    {
        win::driver_version()
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// Starts the X1 module: the scan thread over NI's driver. `None` where there is no such driver.
pub fn start(tx: Sender<Msg>, wake: Wake) -> Option<Arc<Shared>> {
    #[cfg(windows)]
    {
        let shared = Arc::new(Shared::default());
        register(&shared);
        let s = shared.clone();
        let bus: Arc<dyn Bus> = Arc::new(win::NiBus);
        std::thread::Builder::new().name("x1-scan".into()).spawn(move || run_scan(bus, s, tx, wake, Duration::from_secs(1))).ok()?;
        Some(shared)
    }
    #[cfg(not(windows))]
    {
        let _ = (tx, wake);
        None
    }
}

// ---- NI's driver (Win32) ----------------------------------------------------------------------

// other modules (db2.rs, sys.rs) declare some of the same functions with other (ABI-equal)
// pointer types; each module keeps the types it needs
#[cfg(windows)]
#[allow(clashing_extern_declarations)]
mod win {
    use super::*;

    #[repr(C)]
    struct Guid {
        d1: u32,
        d2: u16,
        d3: u16,
        d4: [u8; 8],
    }
    #[repr(C)]
    struct IfaceData {
        cb_size: u32,
        guid: Guid,
        flags: u32,
        reserved: usize,
    }
    #[repr(C)]
    #[derive(Default)]
    struct Overlapped {
        internal: usize,
        internal_high: usize,
        offset: u32,
        offset_high: u32,
        event: isize,
    }

    /// SP_DEVINFO_DATA
    #[repr(C)]
    struct DevInfo {
        cb_size: u32,
        class: Guid,
        dev_inst: u32,
        reserved: usize,
    }
    /// DEVPROPKEY
    #[repr(C)]
    struct PropKey {
        fmtid: Guid,
        pid: u32,
    }

    #[link(name = "setupapi")]
    unsafe extern "system" {
        fn SetupDiGetDevicePropertyW(set: isize, info: *const DevInfo, key: *const PropKey, ty: *mut u32, buf: *mut u8, size: u32, required: *mut u32, flags: u32) -> i32;
        fn SetupDiGetClassDevsW(class: *const u8, enumerator: *const u16, hwnd: isize, flags: u32) -> isize;
        fn SetupDiEnumDeviceInterfaces(set: isize, info: *const u8, guid: *const Guid, index: u32, data: *mut IfaceData) -> i32;
        fn SetupDiGetDeviceInterfaceDetailW(set: isize, data: *const IfaceData, detail: *mut u8, size: u32, required: *mut u32, info: *mut u8) -> i32;
        fn SetupDiDestroyDeviceInfoList(set: isize) -> i32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateFileW(name: *const u16, access: u32, share: u32, sa: *const u8, disposition: u32, flags: u32, template: isize) -> isize;
        fn DeviceIoControl(h: isize, code: u32, inbuf: *const u8, inlen: u32, outbuf: *mut u8, outlen: u32, ret: *mut u32, ov: *mut Overlapped) -> i32;
        fn GetOverlappedResult(h: isize, ov: *mut Overlapped, n: *mut u32, wait: i32) -> i32;
        fn CreateEventW(sa: *const u8, manual: i32, initial: i32, name: *const u16) -> isize;
        fn ResetEvent(h: isize) -> i32;
        fn WaitForSingleObject(h: isize, ms: u32) -> u32;
        fn CancelIoEx(h: isize, ov: *mut Overlapped) -> i32;
        fn GetLastError() -> u32;
    }
    use crate::win_ffi::close_handle as CloseHandle;
    const DIGCF_PRESENT: u32 = 0x2;
    const DIGCF_DEVICEINTERFACE: u32 = 0x10;
    const GENERIC_RW: u32 = 0xC000_0000;
    const SHARE_RW: u32 = 3;
    const OPEN_EXISTING: u32 = 3;
    const FILE_FLAG_OVERLAPPED: u32 = 0x4000_0000;
    const ERROR_IO_PENDING: u32 = 997;
    const WAIT_OBJECT_0: u32 = 0;
    const WAIT_TIMEOUT: u32 = 258;
    /// How long a cancelled call may take to complete before it is given up (`Io::cancel_within`).
    const CANCEL_WAIT_MS: u32 = 1000;

    fn guid() -> Guid {
        let (d1, d2, d3, d4) = IFACE_GUID;
        Guid { d1, d2, d3, d4 }
    }

    /// The interface paths NI's driver offers (one per unit).
    fn interface_paths() -> Vec<String> {
        let g = guid();
        let mut out = Vec::new();
        // SAFETY: SetupAPI enumeration with buffers sized as the API asks; the list is destroyed
        // before returning.
        unsafe {
            let set = SetupDiGetClassDevsW(&g as *const Guid as *const u8, std::ptr::null(), 0, DIGCF_PRESENT | DIGCF_DEVICEINTERFACE);
            if set == -1 {
                return out;
            }
            for i in 0..16 {
                let mut d = IfaceData { cb_size: std::mem::size_of::<IfaceData>() as u32, guid: guid(), flags: 0, reserved: 0 };
                if SetupDiEnumDeviceInterfaces(set, std::ptr::null(), &g, i, &mut d) == 0 {
                    break;
                }
                let mut need = 0u32;
                SetupDiGetDeviceInterfaceDetailW(set, &d, std::ptr::null_mut(), 0, &mut need, std::ptr::null_mut());
                if need < 8 || need > 4096 {
                    continue;
                }
                // u32 elements: the detail struct wants 4-byte alignment
                let mut buf = vec![0u32; (need as usize).div_ceil(4) + 1];
                let p = buf.as_mut_ptr() as *mut u8;
                // cbSize of SP_DEVICE_INTERFACE_DETAIL_DATA_W: 8 on 64-bit, 6 on 32-bit
                *(p as *mut u32) = if std::mem::size_of::<usize>() == 8 { 8 } else { 6 };
                if SetupDiGetDeviceInterfaceDetailW(set, &d, p, need, &mut need, std::ptr::null_mut()) != 0 {
                    let units = std::slice::from_raw_parts(p.add(4) as *const u16, (need as usize - 4) / 2);
                    let n = units.iter().position(|&c| c == 0).unwrap_or(units.len());
                    out.push(String::from_utf16_lossy(&units[..n]));
                }
            }
            SetupDiDestroyDeviceInfoList(set);
        }
        out
    }

    /// DEVPKEY_Device_DriverVersion of the first unit's device, e.g. "3.2.1.0".
    pub(super) fn driver_version() -> Option<String> {
        let g = guid();
        // {A8B865DD-2E3D-4094-AD97-E593A70C75D6}, 3
        let key = PropKey { fmtid: Guid { d1: 0xA8B8_65DD, d2: 0x2E3D, d3: 0x4094, d4: [0xAD, 0x97, 0xE5, 0x93, 0xA7, 0x0C, 0x75, 0xD6] }, pid: 3 };
        let mut out = None;
        // SAFETY: SetupAPI calls with correctly sized structs and a buffer of the size the property call is given; the list is destroyed before returning.
        unsafe {
            let set = SetupDiGetClassDevsW(&g as *const Guid as *const u8, std::ptr::null(), 0, DIGCF_PRESENT | DIGCF_DEVICEINTERFACE);
            if set == -1 {
                return None;
            }
            let mut d = IfaceData { cb_size: std::mem::size_of::<IfaceData>() as u32, guid: guid(), flags: 0, reserved: 0 };
            if SetupDiEnumDeviceInterfaces(set, std::ptr::null(), &g, 0, &mut d) != 0 {
                let mut need = 0u32;
                let mut di = DevInfo { cb_size: std::mem::size_of::<DevInfo>() as u32, class: guid(), dev_inst: 0, reserved: 0 };
                // the size query fails with "insufficient buffer" but still fills the device info
                SetupDiGetDeviceInterfaceDetailW(set, &d, std::ptr::null_mut(), 0, &mut need, &mut di as *mut DevInfo as *mut u8);
                let mut buf = [0u16; 64];
                let (mut ty, mut req) = (0u32, 0u32);
                if SetupDiGetDevicePropertyW(set, &di, &key, &mut ty, buf.as_mut_ptr() as *mut u8, std::mem::size_of_val(&buf) as u32, &mut req, 0) != 0 && ty == 0x12 {
                    let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
                    let v = String::from_utf16_lossy(&buf[..n]);
                    if !v.is_empty() {
                        out = Some(v);
                    }
                }
            }
            SetupDiDestroyDeviceInfoList(set);
        }
        out
    }

    /// One overlapped DeviceIoControl at a time, with its own event and buffers (heap, so they
    /// stay put while the call is in flight).
    struct Io {
        ov: Box<Overlapped>,
        ev: isize,
        inp: Vec<u8>,
        out: Vec<u8>,
        pending: bool,
    }
    impl Io {
        fn new(out_len: usize) -> Result<Io, String> {
            // SAFETY: a plain unnamed manual-reset event.
            let ev = unsafe { CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()) };
            if ev == 0 {
                return Err("CreateEvent failed".into());
            }
            Ok(Io { ov: Box::default(), ev, inp: Vec::new(), out: vec![0; out_len], pending: false })
        }
        fn start(&mut self, h: isize, code: u32, input: &[u8], out_len: usize) -> Result<(), String> {
            if self.pending {
                return Err("call already in flight".into());
            }
            self.inp.clear();
            self.inp.extend_from_slice(input);
            *self.ov = Overlapped { event: self.ev, ..Default::default() };
            let olen = out_len.min(self.out.len());
            // SAFETY: the buffers and the OVERLAPPED live in `self` (heap) until the call has
            // completed or been cancelled (`cancel`, called before they are dropped).
            let ok = unsafe {
                ResetEvent(self.ev);
                let ip = if self.inp.is_empty() { std::ptr::null() } else { self.inp.as_ptr() };
                DeviceIoControl(h, code, ip, self.inp.len() as u32, self.out.as_mut_ptr(), olen as u32, std::ptr::null_mut(), &mut *self.ov)
            };
            if ok == 0 {
                // SAFETY: reads the calling thread's last error.
                let e = unsafe { GetLastError() };
                if e != ERROR_IO_PENDING {
                    return Err(format!("IOCTL 0x{code:08X} failed (error {e})"));
                }
            }
            self.pending = true;
            Ok(())
        }
        /// Bytes returned, or None while still in flight after `ms`.
        fn wait(&mut self, h: isize, ms: u32) -> Result<Option<usize>, String> {
            if !self.pending {
                return Ok(None);
            }
            // SAFETY: the event and OVERLAPPED belong to the call in flight.
            unsafe {
                match WaitForSingleObject(self.ev, ms) {
                    WAIT_OBJECT_0 => {}
                    WAIT_TIMEOUT => return Ok(None),
                    w => return Err(format!("wait failed ({w})")),
                }
                let mut n = 0u32;
                let ok = GetOverlappedResult(h, &mut *self.ov, &mut n, 0);
                self.pending = false;
                if ok == 0 {
                    return Err(format!("the unit answered with error {}", GetLastError()));
                }
                Ok(Some(n as usize))
            }
        }
        fn cancel(&mut self, h: isize) {
            self.cancel_within(h, CANCEL_WAIT_MS);
        }
        /// Cancels the call in flight and waits up to `ms` for the driver to let go of the buffers.
        /// A driver that never completes it would hang the unit's thread (and `Drop`): after `ms`
        /// the call is given up. The kernel may still write into its buffers and OVERLAPPED and
        /// signal its event, so those are leaked on purpose (never freed while a request may be
        /// pending) and this `Io` carries fresh ones. Gives false when it was given up.
        fn cancel_within(&mut self, h: isize, ms: u32) -> bool {
            if !self.pending {
                return true;
            }
            let mut n = 0u32;
            // SAFETY: cancels this call; the event is signalled when the driver has let go of it.
            let done = unsafe {
                CancelIoEx(h, &mut *self.ov);
                WaitForSingleObject(self.ev, ms) == WAIT_OBJECT_0
            };
            if done {
                // SAFETY: the call has completed (the event is signalled): this only reads its result.
                unsafe { GetOverlappedResult(h, &mut *self.ov, &mut n, 0) };
                self.pending = false;
                return true;
            }
            crate::health::event("x1", &format!("a cancelled call was not completed by the driver within {ms} ms: given up, its handle and buffers are leaked"));
            // leak the old OVERLAPPED, buffers and event: the kernel may still use them
            let out_len = self.out.len();
            std::mem::forget(std::mem::take(&mut self.ov));
            std::mem::forget(std::mem::take(&mut self.inp));
            std::mem::forget(std::mem::replace(&mut self.out, vec![0; out_len]));
            // SAFETY: a plain unnamed manual-reset event (0 if none could be made: `start` then fails).
            self.ev = unsafe { CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()) };
            self.pending = false;
            false
        }
        /// A whole call; a timeout is cancelled and gives Ok(None).
        fn call(&mut self, h: isize, code: u32, input: &[u8], out_len: usize, ms: u32) -> Result<Option<usize>, String> {
            self.start(h, code, input, out_len)?;
            match self.wait(h, ms) {
                Ok(None) => {
                    self.cancel(h);
                    Ok(None)
                }
                Err(e) => {
                    self.cancel(h);
                    Err(e)
                }
                r => r,
            }
        }
    }
    impl Drop for Io {
        fn drop(&mut self) {
            // SAFETY: the event is ours; no call is in flight any more (WinLink cancels first).
            unsafe { CloseHandle(self.ev) };
        }
    }

    struct WinLink {
        h: isize,
        read: Io,
        cmd: Io,
        first: bool,
        /// The unit's serial, for the health log.
        serial: String,
    }
    impl WinLink {
        /// The start sequence: IOCTL_START with 10, then the auto message.
        fn start_reports(&mut self) -> Result<(), String> {
            self.cmd.call(self.h, IOCTL_START, &START_VALUE.to_le_bytes(), 0, 500)?;
            self.cmd.call(self.h, IOCTL_COMMAND, &AUTO_MESSAGE, 64, 500)?;
            Ok(())
        }
    }
    // the handle and buffers are only used by the unit's thread
    unsafe impl Send for WinLink {}

    impl Link for WinLink {
        fn read(&mut self, ms: u32) -> Result<Vec<Vec<u8>>, String> {
            if !self.read.pending {
                let code = if self.first { IOCTL_READ_FIRST } else { IOCTL_READ };
                self.read.start(self.h, code, &[], 0x400)?;
            }
            match self.read.wait(self.h, ms)? {
                None => Ok(Vec::new()),
                Some(0) => {
                    // an empty answer: do not spin
                    std::thread::sleep(Duration::from_millis(2));
                    if std::mem::replace(&mut self.first, false) {
                        crate::health::event("x1", &format!("{}: the first read returned no data", self.serial));
                    }
                    Ok(Vec::new())
                }
                Some(n) => {
                    let first = std::mem::replace(&mut self.first, false);
                    let buf = &self.read.out[..n.min(self.read.out.len())];
                    let msgs = read_messages(buf, first);
                    if first && msgs.is_empty() {
                        let hex: Vec<String> = buf.iter().take(32).map(|b| format!("{b:02X}")).collect();
                        crate::health::event("x1", &format!("{}: the first read's {n} bytes held no report: {}", self.serial, hex.join(" ")));
                    }
                    Ok(msgs)
                }
            }
        }
        fn write_leds(&mut self, frame: &[u8; NLEDS]) -> Result<(), String> {
            self.cmd.call(self.h, IOCTL_COMMAND, &led_command(frame), 64, 500).map(|_| ())
        }
        fn restart(&mut self) -> Result<(), String> {
            // the read in flight was posted before; the next one is a first (batch) read again
            self.read.cancel(self.h);
            self.start_reports()?;
            self.first = true;
            Ok(())
        }
    }
    impl Drop for WinLink {
        fn drop(&mut self) {
            self.read.cancel(self.h);
            self.cmd.cancel(self.h);
            // SAFETY: our handle, nothing in flight on it any more.
            unsafe { CloseHandle(self.h) };
        }
    }

    pub struct NiBus;
    impl Bus for NiBus {
        fn paths(&self) -> Vec<String> {
            interface_paths()
        }
        fn open(&self, path: &str) -> Result<Box<dyn Link>, String> {
            let w: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
            // SAFETY: a NUL-terminated path; the handle is closed by WinLink's Drop.
            let h = unsafe { CreateFileW(w.as_ptr(), GENERIC_RW, SHARE_RW, std::ptr::null(), OPEN_EXISTING, FILE_FLAG_OVERLAPPED, 0) };
            if h == -1 {
                // SAFETY: reads the calling thread's last error.
                let e = unsafe { GetLastError() };
                return Err(match e {
                    5 => "access denied (error 5): is Traktor running?".into(),
                    e => format!("CreateFile failed (error {e})"),
                });
            }
            let serial = serial_of_path(path).unwrap_or_default();
            let mut link = WinLink { h, read: Io::new(0x400)?, cmd: Io::new(64)?, first: true, serial };
            // start the reports on the handle that reads
            link.start_reports()?;
            Ok(Box::new(link))
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn SetEvent(h: isize) -> i32;
        }

        #[test]
        fn a_cancel_the_driver_never_completes_is_given_up_after_the_wait_and_its_buffers_are_leaked() {
            let mut io = Io::new(16).unwrap();
            let old_out = io.out.as_ptr();
            let old_ev = io.ev;
            io.pending = true;
            // handle 0 is no file: CancelIoEx fails, and the event is never signalled
            let began = Instant::now();
            assert!(!io.cancel_within(0, 50), "given up");
            let took = began.elapsed();
            // HV-227: only the LOWER bound (it did wait for the cancel); an upper wall bound fails on a busy machine and proves nothing here
            assert!(took >= Duration::from_millis(40), "{took:?}");
            assert!(!io.pending);
            assert_ne!(io.out.as_ptr(), old_out, "the buffer the kernel may still write to is not reused or freed");
            assert_eq!(io.out.len(), 16);
            assert_ne!(io.ev, old_ev);
            assert_ne!(io.ev, 0);
            // the Io is usable again: a completed call is judged as before
            assert!(io.cancel_within(0, 50), "nothing in flight");
        }

        #[test]
        fn a_cancel_the_driver_completes_returns_at_once() {
            let mut io = Io::new(16).unwrap();
            let old_ev = io.ev;
            io.pending = true;
            // SAFETY: our own event.
            unsafe { SetEvent(io.ev) };
            // HV-227: the proof is the answer (completed, nothing leaked); the "at once" timing is the ignored gate below
            assert!(io.cancel_within(0, 5000));
            assert!(!io.pending);
            assert_eq!(io.ev, old_ev, "nothing was leaked");
        }

        /// HV-227 candidate gate (alone, quiet machine): `cargo test --release --features asio,stems -- --ignored a_cancel_the_driver_completes_returns_at_once_speed --test-threads=1`.
        /// A completed cancel returns well inside its 5 s wait: the median of 3 runs is under 500 ms.
        #[test]
        #[ignore]
        fn a_cancel_the_driver_completes_returns_at_once_speed_median_of_three_under_500_ms() {
            let mut secs: Vec<f64> = (0..3)
                .map(|_| {
                    let mut io = Io::new(16).unwrap();
                    io.pending = true;
                    // SAFETY: our own event.
                    unsafe { SetEvent(io.ev) };
                    let began = Instant::now();
                    assert!(io.cancel_within(0, 5000));
                    began.elapsed().as_secs_f64()
                })
                .collect();
            secs.sort_by(|a, b| a.partial_cmp(b).unwrap());
            eprintln!("GATE cancel_returns_at_once_s sorted: {:?} median {:?}", secs, secs[1]);
            assert!(secs[1] < 0.5, "median {:.3} s of {secs:.3?}", secs[1]);
        }
    }
}

// ---- tests ---------------------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fx::FxMode;
    use crate::track::{Track, WAVE_HOP};
    use std::sync::mpsc;

    const SR: f64 = 44100.0;

    fn synth(secs: f64, bpm: f64) -> Arc<Track> {
        let frames = (secs * SR) as usize;
        Arc::new(Track {
            title: "t".into(),
            artist: "a".into(),
            sr: SR as u32,
            data: vec![0.1; frames * 2],
            frames,
            bpm,
            grid_offset: 0.0,
            auto_bpm: bpm,
            auto_grid: 0.0,
            stream: None, wave: vec![[0.0; 6]; frames / WAVE_HOP + 1],
            key: Some(12),
        })
    }
    fn engine() -> Engine {
        let mut e = Engine::new(SR as f32);
        for d in 0..NDECKS {
            e.decks[d].load(synth(120.0, 120.0), Some(d));
        }
        e.push_switches();
        e
    }
    /// A button message with these bits held and these encoder counters.
    fn buttons(bits: &[u8], enc: [u8; 4]) -> Vec<u8> {
        let mut b: u64 = 0;
        for &x in bits {
            b |= 1 << x;
        }
        let mut m = vec![MSG_BUTTONS];
        m.extend((0..5).map(|i| (b >> (8 * i)) as u8));
        m.push(enc[0] | enc[1] << 4);
        m.push(enc[2] | enc[3] << 4);
        m
    }
    fn knobs(w: [u16; 8]) -> Vec<u8> {
        let mut m = vec![MSG_KNOBS];
        for v in w {
            m.extend(v.to_be_bytes());
        }
        m
    }
    fn feed(p: &mut Parser, msg: &[u8]) -> Vec<Input> {
        let mut out = Vec::new();
        p.message(msg, &mut out);
        out
    }

    /// The bit table against the captured fixture (reference/parity/x1mk1-capture-20261105.json).
    #[test]
    fn button_bits_match_the_capture() {
        let cap: String = include_str!("../../reference/parity/x1mk1-capture-20261105.json").chars().filter(|c| !c.is_whitespace()).collect();
        let name = |b: Button| -> String {
            let side = |s: Side| if s == LEFT { "LEFT" } else { "RIGHT" };
            match b {
                Button::FxOn(s) => format!("{}FXON", side(s)),
                Button::Fx(s, i) => format!("{}FX{}", side(s), i + 1),
                Button::Assign(s, i) => format!("{}FXASSIGN{}", side(s), i + 1),
                Button::BrowsePush(s) => format!("{}BROWSEpush", side(s)),
                Button::LoopPush(s) => format!("{}LOOPpush", side(s)),
                Button::Shift => "SHIFT".into(),
                Button::Hotcue => "HOTCUE(on)".into(),
                Button::Transport(s, t) => format!(
                    "{}{}",
                    side(s),
                    ["IN", "OUT", "BEAT<", "BEAT>", "CUE/REL", "CUP/ABS", "PLAY", "SYNC"][t.hotcue()]
                ),
            }
        };
        for (bit, b) in BUTTON_BITS {
            let key = format!("\"{}\":{{\"bits\":[{bit}]", name(b));
            assert!(cap.contains(&key), "{key} not in the capture");
        }
        for (w, k) in KNOBS.iter().enumerate() {
            let n = match *k {
                Knob::DryWet(s) => format!("{}knobDRY/WET", if s == LEFT { "LEFT" } else { "RIGHT" }),
                Knob::Fx(s, i) => format!("{}knob{}", if s == LEFT { "LEFT" } else { "RIGHT" }, i + 1),
            };
            assert!(cap.contains(&format!("\"{n}\":{{\"knobs\":{{\"{w}\":[")), "{n} word {w}");
        }
        for (j, e) in ENCODERS.iter().enumerate() {
            let n = match *e {
                Encoder::Browse(s) => format!("{}BROWSEturn", if s == LEFT { "LEFT" } else { "RIGHT" }),
                Encoder::Loop(s) => format!("{}LOOPturn", if s == LEFT { "LEFT" } else { "RIGHT" }),
            };
            // and the capture's first step (turned clockwise first) was a count down
            assert!(cap.contains(&format!("\"{n}\":{{\"encoders\":{{\"{j}\":{{")), "{n} nibble {j}");
        }
        // every bit at most once
        let mut seen = std::collections::HashSet::new();
        assert!(BUTTON_BITS.iter().all(|(b, _)| seen.insert(*b)));
    }

    #[test]
    fn buttons_encoders_and_knobs_from_messages() {
        let mut p = Parser::default();
        // the first message is the baseline: nothing
        assert!(feed(&mut p, &buttons(&[], [3, 0, 15, 8])).is_empty());
        // LEFT PLAY down (bit 0), up
        assert_eq!(feed(&mut p, &buttons(&[0], [3, 0, 15, 8])), vec![Input::Button(Button::Transport(LEFT, Tb::Play), true)]);
        assert_eq!(feed(&mut p, &buttons(&[], [3, 0, 15, 8])), vec![Input::Button(Button::Transport(LEFT, Tb::Play), false)]);
        // SHIFT (36) and HOTCUE (39) live in byte 5
        assert_eq!(feed(&mut p, &buttons(&[36, 39], [3, 0, 15, 8])), vec![Input::Button(Button::Shift, true), Input::Button(Button::Hotcue, true)]);
        // encoders: counter up = clockwise (HV-065); 15 -> 0 is one count up, 0 -> 15 down
        let ev = feed(&mut p, &buttons(&[36, 39], [2, 15, 0, 8]));
        assert_eq!(ev, vec![Input::Encoder(Encoder::Browse(LEFT), -1), Input::Encoder(Encoder::Browse(RIGHT), -1), Input::Encoder(Encoder::Loop(LEFT), 1)]);
        // a fast turn of 3 counts
        assert_eq!(feed(&mut p, &buttons(&[36, 39], [2, 15, 0, 11])), vec![Input::Encoder(Encoder::Loop(RIGHT), 3)]);
        // unused bits (4-7, 10, 11) give nothing
        assert!(feed(&mut p, &buttons(&[36, 39, 4, 5, 10, 11], [2, 15, 0, 11])).is_empty());
        // knobs: big-endian words, the first message gives all eight
        let k = feed(&mut p, &knobs([0, 4095, 2045, 12, 4053, 0, 0, 0]));
        assert_eq!(k.len(), 8);
        assert_eq!(k[1], Input::Knob(Knob::Fx(RIGHT, 0), 1.0));
        assert_eq!(k[4], Input::Knob(Knob::DryWet(LEFT), knob_value(4053)));
        assert!((knob_value(2045) - 0.5).abs() < 0.001);
        // jitter below the hysteresis gives nothing; a real move does
        assert!(feed(&mut p, &knobs([1, 4094, 2047, 12, 4053, 0, 0, 0])).is_empty());
        assert_eq!(feed(&mut p, &knobs([1, 4094, 2100, 12, 4053, 0, 0, 0])), vec![Input::Knob(Knob::DryWet(RIGHT), knob_value(2100))]);
        // a small move onto an end still reaches 0 / 100 %
        assert_eq!(feed(&mut p, &knobs([1, 4094, 2100, 12, 4053, 0, 0, 33])), vec![Input::Knob(Knob::Fx(LEFT, 1), knob_value(33))]);
        assert!(feed(&mut p, &knobs([1, 4094, 2100, 12, 4053, 0, 0, 35])).is_empty());
        assert_eq!(feed(&mut p, &knobs([1, 4094, 2100, 12, 4053, 0, 0, 30])), vec![Input::Knob(Knob::Fx(LEFT, 1), 0.0)]);
        // short or unknown messages are ignored
        assert!(feed(&mut p, &[MSG_BUTTONS, 1, 2]).is_empty());
        assert!(feed(&mut p, &[0x7F; 20]).is_empty());
        assert!(feed(&mut p, &[]).is_empty());
    }

    #[test]
    fn encoder_wraparound() {
        assert_eq!(counter_delta(15, 0), 1);
        assert_eq!(counter_delta(0, 15), -1);
        assert_eq!(counter_delta(14, 1), 3);
        assert_eq!(counter_delta(1, 14), -3);
        assert_eq!(counter_delta(7, 7), 0);
        // a full lap of single counts down sums to -16, i.e. 16 anticlockwise steps
        let mut p = Parser::default();
        feed(&mut p, &buttons(&[], [0, 0, 0, 0]));
        let mut total = 0;
        for i in 1..=16u8 {
            for ev in feed(&mut p, &buttons(&[], [(16 - i) % 16, 0, 0, 0])) {
                if let Input::Encoder(Encoder::Browse(LEFT), s) = ev {
                    total += s;
                }
            }
        }
        assert_eq!(total, -16);
    }

    #[test]
    fn batch_and_single_reads() {
        let b = buttons(&[0], [0; 4]);
        let k = knobs([5; 8]);
        // length = the message only
        let mut buf = 2u32.to_le_bytes().to_vec();
        for m in [&b, &k] {
            buf.extend((m.len() as u32).to_le_bytes());
            buf.extend(123u64.to_le_bytes());
            buf.extend(m.iter());
        }
        assert_eq!(batch_messages(&buf), vec![b.clone(), k.clone()]);
        assert_eq!(read_messages(&buf, true), vec![b.clone(), k.clone()]);
        // length counting the 12-byte head
        let mut buf2 = 1u32.to_le_bytes().to_vec();
        buf2.extend((k.len() as u32 + 12).to_le_bytes());
        buf2.extend(0u64.to_le_bytes());
        buf2.extend(k.iter());
        assert_eq!(batch_messages(&buf2), vec![k.clone()]);
        // garbage gives nothing; a single message stays one
        assert!(batch_messages(&[1, 0, 0, 0, 200, 0, 0, 0]).is_empty());
        assert!(batch_messages(&[]).is_empty());
        assert_eq!(read_messages(&b, false), vec![b.clone()]);
        assert_eq!(read_messages(&b, true), vec![b.clone()]);
        // the LED command
        let mut f = [13u8; NLEDS];
        f[0] = 200;
        let c = led_command(&f);
        assert_eq!((c.len(), c[0], c[1], c[2]), (32, 0x0C, 127, 13));
    }

    #[test]
    fn serials_and_deck_pairs() {
        let p1 = r"\\?\usb#vid_17cc&pid_2305#sn-koqmmts7_____#{612601db-4776-4127-bab5-d84b8644e530}";
        let p2 = r"\\?\USB#VID_17CC&PID_2305#SN-MX0P8RO2_____#{612601db-4776-4127-bab5-d84b8644e530}";
        assert_eq!(serial_of_path(p1).as_deref(), Some("KOQMMTS7"));
        assert_eq!(serial_of_path(p2).as_deref(), Some("MX0P8RO2"));
        assert_eq!(serial_of_path(r"\\?\usb#vid_17cc&pid_2305#abc123#{x}").as_deref(), Some("ABC123"));
        assert_eq!(serial_of_path(r"\\?\usb#vid_17cc&pid_1220#sn-x#{x}"), None);
        // the user's units: 1st A+C, 2nd B+D, whatever order they are found in
        assert_eq!(pair_for("KOQMMTS7", &[]), [0, 2]);
        assert_eq!(pair_for("MX0P8RO2", &[]), [1, 3]);
        assert_eq!(pair_for("MX0P8RO2", &[[1, 3]]), [1, 3]);
        assert_eq!(pair_name(pair_for("koqmmts7", &[[0, 2]])), "A+C");
        // another unit: the free pair
        assert_eq!(pair_for("OTHER", &[]), [0, 2]);
        assert_eq!(pair_for("OTHER", &[[0, 2]]), [1, 3]);
        // the A+C unit's left PLAY plays A, right PLAY plays C; the B+D unit's B and D
        let e = engine();
        let mut a = Mapper::new(pair_for("KOQMMTS7", &[]));
        let mut b = Mapper::new(pair_for("MX0P8RO2", &[[0, 2]]));
        let play = |s| Input::Button(Button::Transport(s, Tb::Play), true);
        assert_eq!(a.input(play(LEFT), &e), vec![Act::Key(Effect::Toggle(Ctl::PlayPause, Some(0)))]);
        assert_eq!(a.input(play(RIGHT), &e), vec![Act::Key(Effect::Toggle(Ctl::PlayPause, Some(2)))]);
        assert_eq!(b.input(play(LEFT), &e), vec![Act::Key(Effect::Toggle(Ctl::PlayPause, Some(1)))]);
        assert_eq!(b.input(play(RIGHT), &e), vec![Act::Key(Effect::Toggle(Ctl::PlayPause, Some(3)))]);
        // load: browse push loads the half's deck
        assert_eq!(b.input(Input::Button(Button::BrowsePush(RIGHT), true), &e), vec![Act::Key(Effect::Trigger(Ctl::LoadSelected, Some(3)))]);
    }

    fn down(b: Button) -> Input {
        Input::Button(b, true)
    }
    fn up(b: Button) -> Input {
        Input::Button(b, false)
    }

    #[test]
    fn shift_holds_and_hotcue_toggles() {
        let e = engine();
        let mut m = Mapper::new([0, 2]);
        let cue = Button::Transport(LEFT, Tb::Cue);
        // normal: CUE held
        assert_eq!(m.input(down(cue), &e), vec![Act::Key(Effect::Press(Ctl::Cue, Some(0)))]);
        assert_eq!(m.input(up(cue), &e), vec![Act::Key(Effect::Release(Ctl::Cue, Some(0)))]);
        // SHIFT held: PLAY is key lock, IN tempo down; let go: normal again
        m.input(down(Button::Shift), &e);
        assert!(m.shift);
        assert_eq!(m.input(down(Button::Transport(LEFT, Tb::Play)), &e), vec![Act::Key(Effect::Toggle(Ctl::KeyLock, Some(0)))]);
        assert_eq!(m.input(down(Button::Transport(RIGHT, Tb::In)), &e), vec![Act::Key(Effect::Trigger(Ctl::TempoDown, Some(2)))]);
        // a bend pressed under SHIFT is let go even after SHIFT went up first
        assert_eq!(m.input(down(Button::Transport(LEFT, Tb::BeatFwd)), &e), vec![Act::Key(Effect::Press(Ctl::TempoBendUp, Some(0)))]);
        m.input(up(Button::Shift), &e);
        assert!(!m.shift);
        assert_eq!(m.input(up(Button::Transport(LEFT, Tb::BeatFwd)), &e), vec![Act::Key(Effect::Release(Ctl::TempoBendUp, Some(0)))]);
        assert_eq!(m.input(down(Button::Transport(LEFT, Tb::Play)), &e), vec![Act::Key(Effect::Toggle(Ctl::PlayPause, Some(0)))]);
        // HOTCUE toggles: press and let go, the bottom buttons are hotcues 1-8
        m.input(down(Button::Hotcue), &e);
        m.input(up(Button::Hotcue), &e);
        assert!(m.hotcue);
        assert_eq!(m.input(down(Button::Transport(LEFT, Tb::In)), &e), vec![Act::Key(Effect::Press(Ctl::Hotcue(0), Some(0)))]);
        assert_eq!(m.input(up(Button::Transport(LEFT, Tb::In)), &e), vec![Act::Key(Effect::Release(Ctl::Hotcue(0), Some(0)))]);
        assert_eq!(m.input(down(Button::Transport(RIGHT, Tb::Sync)), &e), vec![Act::Key(Effect::Press(Ctl::Hotcue(7), Some(2)))]);
        m.input(up(Button::Transport(RIGHT, Tb::Sync)), &e);
        // HOTCUE + SHIFT: delete
        m.input(down(Button::Shift), &e);
        assert_eq!(m.input(down(Button::Transport(LEFT, Tb::Cup)), &e), vec![Act::Deck(0, DeckAct::DeleteHotcue(5))]);
        // SHIFT + HOTCUE (the original's MIDI mode) leaves the layer as it is
        m.input(down(Button::Hotcue), &e);
        assert!(m.hotcue);
        m.input(up(Button::Shift), &e);
        // the FX section and the encoders do not change with HOTCUE
        assert_eq!(m.input(down(Button::FxOn(LEFT)), &e), vec![Act::Fx(FxAct::On { unit: 0 })]);
        assert_eq!(m.input(Input::Encoder(Encoder::Browse(LEFT), 2), &e), vec![Act::Key(Effect::Trigger(Ctl::ListDown, None)); 2]);
        // HOTCUE again: off
        m.input(down(Button::Hotcue), &e);
        assert!(!m.hotcue);
        // the unit went away while CUE was held: CUE is let go
        m.input(down(cue), &e);
        assert_eq!(m.release_all(), vec![Act::Key(Effect::Release(Ctl::Cue, Some(0)))]);
    }

    #[test]
    fn loop_encoder_reaches_64_and_comes_back() {
        use crate::engine::LOOP_SIZES;
        let mut e = engine();
        let mut m = Mapper::new([0, 2]);
        let top = LOOP_SIZES.len() - 1;
        assert_eq!(LOOP_SIZES[top], 64.0);
        // turn up well past the top: the size stops at 64
        for _ in 0..(top + 4) {
            assert_eq!(m.input(Input::Encoder(Encoder::Loop(LEFT), 1), &e), vec![Act::Key(Effect::Trigger(Ctl::LoopDouble, Some(0)))]);
            e.decks[0].loop_size_step(1);
        }
        assert_eq!(e.decks[0].loop_idx, top);
        // and one detent down comes back from it
        assert_eq!(m.input(Input::Encoder(Encoder::Loop(LEFT), -1), &e), vec![Act::Key(Effect::Trigger(Ctl::LoopHalve, Some(0)))]);
        e.decks[0].loop_size_step(-1);
        assert_eq!(e.decks[0].loop_idx, top - 1);
        assert_eq!(LOOP_SIZES[top - 1], 32.0);
    }

    #[test]
    fn loop_push_twice_ends_the_loop() {
        let mut e = engine();
        let mut m = Mapper::new([0, 2]);
        let push = Button::LoopPush(LEFT);
        let acts = m.input(down(push), &e);
        assert_eq!(acts, vec![Act::Deck(0, DeckAct::LoopPush)]);
        for a in &acts {
            apply(a, &mut e);
        }
        assert!(e.decks[0].loop_on);
        let len = e.decks[0].loop_out - e.decks[0].loop_in;
        // turning the LOOP encoder clockwise doubles (also the running loop)
        assert_eq!(m.input(Input::Encoder(Encoder::Loop(LEFT), 1), &e), vec![Act::Key(Effect::Trigger(Ctl::LoopDouble, Some(0)))]);
        let i = e.decks[0].loop_idx;
        e.decks[0].set_loop_idx(i + 1);
        assert!((e.decks[0].loop_out - e.decks[0].loop_in - 2.0 * len).abs() < 1.0);
        // push again on the size that loops: the loop ends (HV-018)
        m.input(up(push), &e);
        for a in m.input(down(push), &e) {
            apply(&a, &mut e);
        }
        assert!(!e.decks[0].loop_on);
        // SHIFT + LOOP push: the loop active toggle; SHIFT + turn moves the loop
        m.input(down(Button::Shift), &e);
        assert_eq!(m.input(down(push), &e), vec![Act::Key(Effect::Toggle(Ctl::LoopActive, Some(0)))]);
        assert_eq!(m.input(Input::Encoder(Encoder::Loop(LEFT), 2), &e), vec![Act::Deck(0, DeckAct::LoopMove(2))]);
        let (a, b) = (e.decks[0].loop_in, e.decks[0].loop_out);
        apply(&Act::Deck(0, DeckAct::LoopMove(2)), &mut e);
        assert!((e.decks[0].loop_in - a - 2.0 * 22050.0).abs() < 1.0, "moved by {}", e.decks[0].loop_in - a);
        assert!((e.decks[0].loop_out - e.decks[0].loop_in - (b - a)).abs() < 1.0);
    }

    #[test]
    fn in_out_and_beat_jumps() {
        let mut e = engine();
        let mut m = Mapper::new([0, 2]);
        let (inb, outb) = (Button::Transport(LEFT, Tb::In), Button::Transport(LEFT, Tb::Out));
        // OUT alone: an automatic loop
        assert_eq!(m.input(down(outb), &e), vec![Act::Key(Effect::Trigger(Ctl::LoopSet, Some(0)))]);
        // IN then OUT: the manual loop
        assert_eq!(m.input(down(inb), &e), vec![Act::Key(Effect::Trigger(Ctl::LoopIn, Some(0)))]);
        assert!(m.in_pending(LEFT));
        assert_eq!(m.input(down(outb), &e), vec![Act::Key(Effect::Trigger(Ctl::LoopOut, Some(0)))]);
        assert!(!m.in_pending(LEFT));
        // IN twice cancels
        m.input(down(inb), &e);
        assert!(m.input(down(inb), &e).is_empty());
        assert!(!m.in_pending(LEFT));
        // HV-167: BEAT > jumps exactly 1 beat (22050 frames here), whatever the MOVE page's size is
        let p = e.decks[0].pos;
        let acts = m.input(down(Button::Transport(LEFT, Tb::BeatFwd)), &e);
        assert_eq!(acts, vec![Act::Deck(0, DeckAct::BeatJump(1.0))]);
        for a in &acts {
            apply(a, &mut e);
        }
        assert!((e.decks[0].pos - p - 22050.0).abs() < 1.0, "{}", e.decks[0].pos - p);
        // "Beatjump by move size" (mappable): the MOVE page's default 4 beats, or the size the app passes in
        let p = e.decks[0].pos;
        apply(&Act::Deck(0, DeckAct::MoveJump(1.0)), &mut e);
        assert!((e.decks[0].pos - p - 4.0 * 22050.0).abs() < 1.0, "{}", e.decks[0].pos - p);
        let p = e.decks[0].pos;
        apply_move_jump(&mut e.decks[0], 1.0, MoveSize::Beats(5));
        assert!((e.decks[0].pos - p - 22050.0).abs() < 1.0, "{}", e.decks[0].pos - p);
        let back = m.input(down(Button::Transport(LEFT, Tb::BeatBack)), &e);
        assert_eq!(back, vec![Act::Deck(0, DeckAct::BeatJump(-1.0))]);
        // a button given the move-size job sends MoveJump
        assert_eq!(m.button_job(Job::MoveJumpFwd, LEFT, &e).0, vec![Act::Deck(0, DeckAct::MoveJump(1.0))]);
        let p = e.decks[0].pos;
        apply_move_jump(&mut e.decks[0], -1.0, MoveSize::Beats(4));
        assert!((p - e.decks[0].pos - 11025.0).abs() < 1.0, "{}", p - e.decks[0].pos);
        let p = e.decks[0].pos;
        // SHIFT + CUE: track start; SHIFT + BROWSE: seek
        m.input(down(Button::Shift), &e);
        for a in m.input(Input::Encoder(Encoder::Browse(LEFT), 3), &e) {
            apply(&a, &mut e);
        }
        assert!(e.decks[0].pos > p + 0.02 * 120.0 * SR);
        for a in m.input(down(Button::Transport(LEFT, Tb::Cue)), &e) {
            apply(&a, &mut e);
        }
        assert_eq!(e.decks[0].pos, 0.0);
    }

    #[test]
    fn fx_section_drives_units_one_and_two() {
        let mut e = engine();
        let mut m = Mapper::new([1, 3]);
        e.fx.units[0].mode = FxMode::Group;
        e.fx.units[1].mode = FxMode::Single;
        // knobs take over only at the parameter's value (dry/wet starts at 0.5)
        assert!(m.input(Input::Knob(Knob::DryWet(LEFT), 0.9), &e).is_empty());
        let a = m.input(Input::Knob(Knob::DryWet(LEFT), 0.4), &e);
        assert_eq!(a, vec![Act::Fx(FxAct::Value { unit: 0, param: FxParam::DryWet, v: 0.4 })]);
        apply(&a[0], &mut e);
        assert_eq!(e.fx.units[0].dw, 0.4);
        for a in m.input(Input::Knob(Knob::DryWet(LEFT), 0.8), &e) {
            apply(&a, &mut e);
        }
        assert_eq!(e.fx.units[0].dw, 0.8);
        // the mouse moved it: the knob waits until it reaches the value again
        e.fx.units[0].dw = 0.2;
        assert!(m.input(Input::Knob(Knob::DryWet(LEFT), 0.7), &e).is_empty());
        assert_eq!(m.input(Input::Knob(Knob::DryWet(LEFT), 0.1), &e).len(), 1);
        // Group mode: knob 2 is slot 2's amount, button 2 slot 2 on/off
        let cur = e.fx.units[0].amount[1];
        for a in m.input(Input::Knob(Knob::Fx(LEFT, 1), cur + 0.01), &e) {
            apply(&a, &mut e);
        }
        assert!((e.fx.units[0].amount[1] - cur - 0.01).abs() < 1e-6);
        let was = e.fx.units[0].slot_on[1];
        for a in m.input(down(Button::Fx(LEFT, 1)), &e) {
            apply(&a, &mut e);
        }
        assert_eq!(e.fx.units[0].slot_on[1], !was);
        // Single mode (right block, unit 2): knob 1 is the effect's knob 1
        let k0 = e.fx.units[1].k[0];
        for a in m.input(Input::Knob(Knob::Fx(RIGHT, 0), k0), &e) {
            apply(&a, &mut e);
        }
        for a in m.input(Input::Knob(Knob::Fx(RIGHT, 0), 0.95), &e) {
            apply(&a, &mut e);
        }
        assert_eq!(e.fx.units[1].k[0], 0.95);
        // ON
        for a in m.input(down(Button::FxOn(RIGHT)), &e) {
            apply(&a, &mut e);
        }
        assert!(e.fx.units[1].on);
        // assign: the half's deck (B) to unit 1 / 2; SHIFT: MASTER, SNAP (left), QUANT (right)
        assert_eq!(m.input(down(Button::Assign(LEFT, 1)), &e), vec![Act::Key(Effect::Toggle(Ctl::FxUnitOn(1), Some(1)))]);
        assert_eq!(m.input(down(Button::Assign(RIGHT, 0)), &e), vec![Act::Key(Effect::Toggle(Ctl::FxUnitOn(0), Some(3)))]);
        m.input(down(Button::Shift), &e);
        assert_eq!(m.input(down(Button::Assign(RIGHT, 0)), &e), vec![Act::Key(Effect::Trigger(Ctl::SetMaster, Some(3)))]);
        assert_eq!(m.input(down(Button::Assign(LEFT, 1)), &e), vec![Act::Key(Effect::Toggle(Ctl::Snap, None))]);
        assert_eq!(m.input(down(Button::Assign(RIGHT, 1)), &e), vec![Act::Key(Effect::Toggle(Ctl::Quant, None))]);
        // with 4 FX units the B+D unit drives 3 and 4
        e.fx.four = true;
        assert_eq!(m.fx_units(true), [2, 3]);
        assert_eq!(Mapper::new([0, 2]).fx_units(true), [0, 1]);
    }

    #[test]
    fn hv106_takeover_agrees_with_mixxx_s_soft_takeover_matrix() {
        // Mixxx (controllers/softtakeover.cpp, test/SoftTakeoverTestCaseMatrix.csv): with the
        // parameter at `p`, a value is ignored only when it and the one before are both far from
        // p and on the same side of it (its 50 ms rule only lets values through, and our knob
        // has no clock: a value we accepted keeps the parameter on the knob, `still_ours`)
        let p = 0.5f32;
        let near = [p - 0.01, p + 0.01];
        let far = [p - 0.3, p + 0.3];
        let all: Vec<f32> = near.iter().chain(far.iter()).copied().collect();
        let mut cases = 0;
        for &prev in &all {
            for &new in &all {
                let far_of = |x: f32| (x - p).abs() > TAKEOVER_NEAR;
                let mixxx_ignores = far_of(prev) && far_of(new) && (prev < p) == (new < p);
                let mut t = Takeover::default();
                t.take(prev, p); // the earlier value (its own result is not under test)
                let ours = t.take(new, p);
                assert_eq!(!ours, mixxx_ignores, "previous {prev}, new {new}, parameter {p}");
                cases += 1;
            }
        }
        assert_eq!(cases, 16);
        // the same, the knob having been followed by the parameter: a flick away from the value
        let mut t = Takeover::default();
        assert!(t.take(0.51, 0.5));
        assert!(t.take(0.9, 0.51));
    }

    /// HV-167: the BEAT buttons light like the Phase Meter: the side the bar goes to once the deck is out of phase.
    #[test]
    fn the_beat_buttons_mimic_the_phase_meter() {
        let mut e = engine();
        e.auto_master = false;
        e.master_deck = Some(2);
        let m = Mapper::new([0, 2]);
        let (on, off) = (127, 13);
        let (back, fwd) = (transport_led(LEFT, Tb::BeatBack), transport_led(LEFT, Tb::BeatFwd));
        let beat = |e: &mut Engine, o: f64| {
            let g = e.decks[2].grid.clone();
            e.decks[2].pos = g.pos_of_beat(10.0);
            let g0 = e.decks[0].grid.clone();
            e.decks[0].pos = g0.pos_of_beat(10.0 + o);
        };
        beat(&mut e, 0.0);
        let f = led_frame(&m, &e, on, off);
        assert_eq!((f[back], f[fwd]), (off, off), "in phase");
        beat(&mut e, 0.02);
        let f = led_frame(&m, &e, on, off);
        assert_eq!((f[back], f[fwd]), (off, off), "inside the meter's green band");
        beat(&mut e, -0.2);
        let f = led_frame(&m, &e, on, off);
        assert_eq!((f[back], f[fwd]), (on, off), "the bar goes left");
        beat(&mut e, 0.2);
        let f = led_frame(&m, &e, on, off);
        assert_eq!((f[back], f[fwd]), (off, on), "the bar goes right");
        // the tempo master itself, and a half with no master deck: dark
        let f = led_frame(&m, &e, on, off);
        assert_eq!((f[transport_led(RIGHT, Tb::BeatBack)], f[transport_led(RIGHT, Tb::BeatFwd)]), (off, off));
        e.master_deck = None;
        let f = led_frame(&m, &e, on, off);
        assert_eq!((f[back], f[fwd]), (off, off));
    }

    /// HV-168: the Cue stab mode is a toggle a button can be given (and a keyboard / MIDI control), its light follows it.
    #[test]
    fn the_cue_stab_mode_is_a_mappable_toggle() {
        let mut e = engine();
        let mut m = Mapper::new([0, 2]);
        assert_eq!(m.button_job(Job::CueStabGlide, LEFT, &e).0, vec![Act::Key(Effect::Toggle(Ctl::CueStabGlide, None))]);
        assert!(Job::choices(Kind::Button, Layer::Normal).contains(&Job::CueStabGlide));
        assert!(Job::CueStabGlide.global());
        assert_eq!(Job::from_name(&Job::CueStabGlide.name()), Some(Job::CueStabGlide));
        assert!(!job_lit(&m, Job::CueStabGlide, LEFT, &e));
        e.cue_stab_glide = true;
        assert!(job_lit(&m, Job::CueStabGlide, LEFT, &e));
        assert!(crate::keyboard::all().contains(&Ctl::CueStabGlide));
        let d = Mapping::traktor_default();
        for c in all_controls() {
            for l in LAYERS {
                assert_ne!(d.get(c, l), Job::CueStabGlide, "{} {}", c.name(), l.name());
            }
        }
    }

    /// HV-129: Key Match is a job a button can be given, and no default mapping uses it.
    #[test]
    fn key_match_is_a_mappable_job_with_no_default_place() {
        let e = engine();
        let mut m = Mapper::new([0, 2]);
        assert_eq!(m.button_job(Job::KeyMatch, LEFT, &e).0, vec![Act::Key(Effect::Trigger(Ctl::KeyMatch, Some(0)))]);
        assert_eq!(m.button_job(Job::KeyMatch, RIGHT, &e).0, vec![Act::Key(Effect::Trigger(Ctl::KeyMatch, Some(2)))]);
        assert!(Job::choices(Kind::Button, Layer::Normal).contains(&Job::KeyMatch));
        let d = Mapping::traktor_default();
        for c in all_controls() {
            for l in LAYERS {
                assert_ne!(d.get(c, l), Job::KeyMatch, "{} {}", c.name(), l.name());
            }
        }
    }

    #[test]
    fn takeover_rules() {
        let mut t = Takeover::default();
        assert!(!t.take(0.9, 0.5));
        assert!(!t.take(0.7, 0.5));
        // passed the value between two reports
        assert!(t.take(0.45, 0.5));
        assert!(t.take(0.3, 0.45));
        // close enough at once
        let mut t = Takeover::default();
        assert!(t.take(0.52, 0.5));
    }

    #[test]
    fn led_frame_follows_the_decks() {
        let mut e = engine();
        let mut m = Mapper::new([0, 2]);
        let st = X1Settings::default();
        let (on, off) = (led_level(st.led_on), led_level(st.led_off));
        assert_eq!((on, off), (127, 13));
        let f = led_frame(&m, &e, on, off);
        // stopped, loaded: CUE lit, PLAY dim
        assert_eq!((f[23], f[21], f[9], f[11]), (off, on, off, on));
        assert_eq!((f[SHIFT_LED], f[HOTCUE_LED], f[MIDI_LED]), (off, off, 0));
        // A playing (left PLAY 23), C synced (right SYNC 8), a loop on A (IN 17, OUT 16)
        e.decks[0].toggle_play();
        e.decks[2].sync = true;
        e.decks[0].loop_size_click(7);
        e.fx.units[0].on = true;
        e.decks[2].fx[1] = true;
        let f = led_frame(&m, &e, on, off);
        assert_eq!((f[23], f[22], f[8], f[9]), (on, off, on, off));
        assert_eq!((f[17], f[16], f[15], f[14]), (on, on, off, off));
        // FX ON of the left block (unit 1) at 7; the C deck's assign 2 at 27
        assert_eq!((f[7], f[3], f[27], f[26]), (on, off, on, off));
        // Group mode slot 1 is on by default: FX 1 of both blocks at 6 and 2
        assert_eq!((f[6], f[2], f[5]), (on, on, off));
        // SHIFT: its LED, and the assign buttons show MASTER / SNAP / QUANT
        e.snap = true;
        e.quant = false;
        e.master_deck = Some(2);
        m.shift = true;
        let f = led_frame(&m, &e, on, off);
        assert_eq!((f[SHIFT_LED], f[24], f[25], f[26], f[27]), (on, off, on, on, off));
        // HOTCUE layer: stored hotcues light
        m.shift = false;
        m.hotcue = true;
        e.decks[0].loop_off();
        e.decks[0].hotcue_down(2);
        e.decks[0].hotcue_up(2);
        let f = led_frame(&m, &e, on, off);
        assert_eq!(f[HOTCUE_LED], on);
        assert_eq!(f[transport_led(LEFT, Tb::BeatBack)], on);
        assert_eq!(f[transport_led(LEFT, Tb::In)], off);
        assert_eq!(f[transport_led(RIGHT, Tb::BeatBack)], off);
        // IN waiting for OUT lights IN
        m.hotcue = false;
        e.decks[1].loop_off();
        let mut m2 = Mapper::new([1, 3]);
        m2.input(down(Button::Transport(RIGHT, Tb::In)), &e);
        let f = led_frame(&m2, &e, on, off);
        assert_eq!((f[15], f[14]), (on, off));
        // every LED index used once
        let mut idx: Vec<usize> = Vec::new();
        for s in [LEFT, RIGHT] {
            idx.extend(TRANSPORT.iter().map(|&t| transport_led(s, t)));
            idx.push(fx_led(s, None));
            idx.extend((0..3).map(|i| fx_led(s, Some(i))));
            idx.extend((0..2).map(|i| assign_led(s, i)));
        }
        idx.extend([SHIFT_LED, HOTCUE_LED, MIDI_LED]);
        idx.sort();
        assert_eq!(idx, (0..NLEDS).collect::<Vec<_>>());
    }

    // ---- device threads with a fake bus

    #[derive(Default)]
    struct FakeState {
        present: bool,
        /// Reads to give before the unit "is unplugged".
        reads: Vec<Vec<Vec<u8>>>,
        opens: usize,
        leds: Vec<[u8; NLEDS]>,
        /// Another unit's path (empty: KOQMMTS7).
        path: String,
        /// When the reads run out the unit stays (nothing to read) instead of going away.
        endless: bool,
        /// The unit gives no report (its reads stay waiting) ...
        silent: bool,
        /// ... until the start sequence is sent again ...
        wakes_on_restart: bool,
        /// ... or until its n-th open (0: never).
        wakes_at_open: usize,
        restarts: usize,
    }
    struct FakeBus(Arc<Mutex<FakeState>>);
    struct FakeLink(Arc<Mutex<FakeState>>);
    const PATH: &str = r"\\?\usb#vid_17cc&pid_2305#sn-koqmmts7_____#{612601db-4776-4127-bab5-d84b8644e530}";
    impl Bus for FakeBus {
        fn paths(&self) -> Vec<String> {
            let g = self.0.lock().unwrap();
            if !g.present {
                Vec::new()
            } else if g.path.is_empty() {
                vec![PATH.into()]
            } else {
                vec![g.path.clone()]
            }
        }
        fn open(&self, _: &str) -> Result<Box<dyn Link>, String> {
            let mut g = self.0.lock().unwrap();
            g.opens += 1;
            if !g.present {
                return Err("gone".into());
            }
            if g.wakes_at_open != 0 && g.opens >= g.wakes_at_open {
                g.silent = false;
            }
            Ok(Box::new(FakeLink(self.0.clone())))
        }
    }
    impl Link for FakeLink {
        fn read(&mut self, _: u32) -> Result<Vec<Vec<u8>>, String> {
            std::thread::sleep(Duration::from_millis(1));
            let mut g = self.0.lock().unwrap();
            if !g.present {
                return Err("device removed".into());
            }
            if g.silent || (g.reads.is_empty() && g.endless) {
                return Ok(Vec::new());
            }
            if g.reads.is_empty() {
                // the reads ran out: the unit is unplugged
                g.present = false;
                return Err("device removed".into());
            }
            Ok(g.reads.remove(0))
        }
        fn write_leds(&mut self, f: &[u8; NLEDS]) -> Result<(), String> {
            self.0.lock().unwrap().leds.push(*f);
            Ok(())
        }
        fn restart(&mut self) -> Result<(), String> {
            let mut g = self.0.lock().unwrap();
            g.restarts += 1;
            if g.wakes_on_restart {
                g.silent = false;
            }
            Ok(())
        }
    }

    #[test]
    fn unplug_and_replug_reconnects() {
        let st = Arc::new(Mutex::new(FakeState { present: true, ..Default::default() }));
        let play = |on: bool| buttons(if on { &[0] } else { &[] }, [0; 4]);
        st.lock().unwrap().reads = vec![vec![play(false)], vec![play(true)], vec![], vec![play(false)]];
        let shared = Arc::new(Shared::default());
        let (tx, rx) = mpsc::channel();
        let bus: Arc<dyn Bus> = Arc::new(FakeBus(st.clone()));
        let wake: Wake = Arc::new(|| {});
        let (b, s, t, w) = (bus.clone(), shared.clone(), tx.clone(), wake.clone());
        let scan = std::thread::spawn(move || run_scan(b, s, t, w, Duration::from_millis(5)));
        let wait_for = |what: &dyn Fn() -> bool| {
            let t0 = Instant::now();
            while !what() {
                assert!(t0.elapsed() < Duration::from_secs(30), "timed out");
                std::thread::sleep(Duration::from_millis(2));
            }
        };
        // connected, PLAY down and up, then lost
        let mut msgs = Vec::new();
        wait_for(&|| shared.snapshot().first().is_some_and(|u| matches!(u.2, UnitState::Error(_) | UnitState::Searching)) && st.lock().unwrap().opens >= 1);
        while let Ok(m) = rx.recv_timeout(Duration::from_millis(200)) {
            let lost = matches!(m, Msg::Lost { .. });
            msgs.push(m);
            if lost {
                break;
            }
        }
        let serial = "KOQMMTS7".to_string();
        assert_eq!(msgs[0], Msg::Connected { serial: serial.clone(), decks: [0, 2] });
        assert_eq!(msgs[1], Msg::Input { serial: serial.clone(), input: Input::Button(Button::Transport(LEFT, Tb::Play), true) });
        assert_eq!(msgs[2], Msg::Input { serial: serial.clone(), input: Input::Button(Button::Transport(LEFT, Tb::Play), false) });
        assert_eq!(msgs[3], Msg::Lost { serial: serial.clone() });
        // plugged in again: a new session, a new baseline
        {
            let mut g = st.lock().unwrap();
            g.reads = vec![vec![play(true)], vec![play(false)], vec![play(true)]];
            g.present = true;
        }
        shared.set_leds(&serial, [127; NLEDS]);
        let m = rx.recv_timeout(Duration::from_secs(30)).unwrap();
        assert_eq!(m, Msg::Connected { serial: serial.clone(), decks: [0, 2] });
        let m = rx.recv_timeout(Duration::from_secs(30)).unwrap();
        assert_eq!(m, Msg::Input { serial: serial.clone(), input: Input::Button(Button::Transport(LEFT, Tb::Play), false) });
        // only one unit thread for the serial, and the LED frame went out
        assert_eq!(shared.snapshot().len(), 1);
        wait_for(&|| st.lock().unwrap().leds.contains(&[127; NLEDS]));
        shared.stop.store(true, Ordering::Relaxed);
        scan.join().unwrap();
    }

    // ---- the mapping editor (HV-048)

    fn ctl(id: &str) -> Control {
        Control::from_id(id).unwrap_or_else(|| panic!("no control {id}"))
    }
    fn temp_dir(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("harvesta-x1-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn controls_and_jobs_have_unique_ids() {
        let cs = all_controls();
        assert_eq!(cs.len(), 2 * 22 + 2);
        let mut ids = std::collections::HashSet::new();
        for c in &cs {
            assert!(ids.insert(c.id()), "{}", c.id());
            assert_eq!(Control::from_id(&c.id()), Some(*c));
        }
        let mut names = std::collections::HashSet::new();
        for j in all_jobs() {
            assert!(names.insert(j.name()), "{}", j.name());
            assert_eq!(Job::from_name(&j.name()), Some(j));
        }
        // the lists offer only what fits: no knob job for a button, keys only in Normal
        assert!(!Job::choices(Kind::Button, Layer::Normal).contains(&Job::DryWet));
        assert!(Job::choices(Kind::Button, Layer::Normal).contains(&Job::ShiftKey));
        assert!(!Job::choices(Kind::Button, Layer::Shift).contains(&Job::ShiftKey));
        let mut knobs = vec![Job::Nothing, Job::DryWet, Job::FxKnob(0), Job::FxKnob(1), Job::FxKnob(2)];
        knobs.extend(stem_knobs().into_iter().map(Job::DeckKnob));
        assert_eq!(Job::choices(Kind::Knob, Layer::Shift), knobs);
        // HV-081 step 5: the stem switches are deck commands for a button
        assert!(Job::choices(Kind::Button, Layer::Normal).contains(&Job::DeckCommand(Ctl::StemMute(3))));
        assert!(Job::choices(Kind::Button, Layer::Normal).contains(&Job::DeckCommand(Ctl::StemDeck)));
        let mut m = Mapping::default();
        m.set(ctl("L.PLAY"), Layer::Normal, Job::DryWet);
        m.set(ctl("L.PLAY"), Layer::Shift, Job::ShiftKey);
        assert_eq!(m.len(), 0);
        // HV-054: the browser commands are X1 button jobs too, saved by name and carried out as
        // the keyboard's
        use crate::keyboard::Br;
        let del = Job::Command(Ctl::Browser(Br::Delete));
        assert!(Job::choices(Kind::Button, Layer::Shift).contains(&del));
        assert!(!Job::choices(Kind::Encoder, Layer::Normal).contains(&del));
        assert!(Job::choices(Kind::Button, Layer::Normal).contains(&Job::Command(Ctl::Favorite(11))));
        let mut m = Mapping::traktor_default();
        m.set(ctl("L.SYNC"), Layer::Shift, del);
        m.set(ctl("R.SYNC"), Layer::Shift, Job::Command(Ctl::Browser(Br::TreeDown)));
        let back = Mapping::parse(&m.to_text()).unwrap();
        assert_eq!(back.get(ctl("L.SYNC"), Layer::Shift), del);
        let e = engine();
        let mut mp = Mapper::with([0, 2], &X1Settings::default(), back);
        mp.input(Input::Button(Button::Shift, true), &e);
        assert_eq!(mp.input(Input::Button(Button::Transport(LEFT, Tb::Sync), true), &e), vec![Act::Key(Effect::Trigger(Ctl::Browser(Br::Delete), None))]);
        assert_eq!(mp.input(Input::Button(Button::Transport(RIGHT, Tb::Sync), true), &e), vec![Act::Key(Effect::Trigger(Ctl::Browser(Br::TreeDown), None))]);
        // one command on two controls of a layer is a clash, whichever half they are on
        let mut two = Mapping::traktor_default();
        two.set(ctl("L.SYNC"), Layer::Shift, del);
        two.set(ctl("R.SYNC"), Layer::Shift, del);
        assert!(two.clashes().iter().any(|c| matches!(c, Clash::Twice { job, .. } if *job == del)));
        // HV-020: the cue and grid commands act on the half's deck; TAP stays the Tap job
        use crate::keyboard::Gr;
        let lock = Job::DeckCommand(Ctl::Grid(Gr::Lock));
        let set = Job::DeckCommand(Ctl::Grid(Gr::SetMarker));
        let nudge = Job::DeckCommand(Ctl::MoveCueBwd);
        let shift_btn = Job::choices(Kind::Button, Layer::Shift);
        assert!(shift_btn.contains(&lock) && shift_btn.contains(&set) && shift_btn.contains(&nudge));
        assert!(!shift_btn.contains(&Job::DeckCommand(Ctl::Grid(Gr::Tap))));
        assert!(!lock.global());
        let mut m = Mapping::traktor_default();
        m.set(ctl("L.SYNC"), Layer::Shift, lock);
        m.set(ctl("R.SYNC"), Layer::Shift, set);
        m.set(ctl("R.CUE"), Layer::Shift, nudge);
        let back = Mapping::parse(&m.to_text()).unwrap();
        assert_eq!(back.get(ctl("L.SYNC"), Layer::Shift), lock);
        let mut mp = Mapper::with([0, 2], &X1Settings::default(), back);
        mp.input(Input::Button(Button::Shift, true), &e);
        assert_eq!(mp.input(Input::Button(Button::Transport(LEFT, Tb::Sync), true), &e), vec![Act::Key(Effect::Toggle(Ctl::Grid(Gr::Lock), Some(0)))]);
        assert_eq!(mp.input(Input::Button(Button::Transport(RIGHT, Tb::Sync), true), &e), vec![Act::Key(Effect::Trigger(Ctl::Grid(Gr::SetMarker), Some(2)))]);
        assert_eq!(mp.input(Input::Button(Button::Transport(RIGHT, Tb::Cue), true), &e), vec![Act::Key(Effect::Trigger(Ctl::MoveCueBwd, Some(2)))]);
    }

    #[test]
    fn mapping_saved_and_loaded_per_serial() {
        let dir = temp_dir("maps");
        let mut a = Mapping::traktor_default();
        a.set(ctl("L.SYNC"), Layer::Normal, Job::KeyLock);
        a.set(ctl("R.K2"), Layer::Shift, Job::DryWet);
        a.inherit(ctl("L.IN"), Layer::Hotcue);
        save_mapping_to(&dir, "KOQMMTS7", &a).unwrap();
        save_mapping_to(&dir, "MX0P8RO2", &Mapping::traktor_default()).unwrap();
        assert_eq!(load_mapping_from(&dir, "KOQMMTS7"), a);
        assert_eq!(load_mapping_from(&dir, "koqmmts7"), a);
        assert_eq!(load_mapping_from(&dir, "MX0P8RO2"), Mapping::traktor_default());
        // a unit never saved: Traktor's default
        assert_eq!(load_mapping_from(&dir, "OTHER123"), Mapping::traktor_default());
        // the inherited Hotcue entry falls back to Normal
        assert_eq!(a.get(ctl("L.IN"), Layer::Hotcue), Job::LoopIn);
        // a file that is not a mapping is not one; broken lines are skipped
        assert!(Mapping::parse("hello").is_none());
        let t = format!("{MAPPING_HEADER}\nL.PLAY\tnormal\tSync\nX.NOPE\tnormal\tPlay\nL.CUE\tweird\tPlay\nR.PLAY\tshift\tNo such job\n");
        let m = Mapping::parse(&t).unwrap();
        assert_eq!((m.len(), m.get(ctl("L.PLAY"), Layer::Normal)), (1, Job::Sync));
        // the preferences
        let mut s = X1Settings::default();
        s.shift_mode = LayerMode::Toggle;
        s.led_on = 80;
        s.led_off = 0;
        s.first = [0, 1];
        s.swap_units();
        s.set_calib("KOQMMTS7", [(0.05, 0.9); 8]);
        save_settings_to(&dir, &s).unwrap();
        let back = load_settings_from(&dir);
        assert_eq!(back.to_text(), s.to_text());
        assert_eq!(back.units, s.units);
        assert!((back.calib_of("KOQMMTS7")[3].1 - 0.9).abs() < 1e-4);
        assert_eq!(back.calib_of("MX0P8RO2"), CALIB_NONE);
        assert_eq!(load_settings_from(&temp_dir("none")), X1Settings::default());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn default_setups_choose_the_decks() {
        let mut s = X1Settings::default();
        assert_eq!(s.decks_for("KOQMMTS7", &[]), [0, 2]);
        assert_eq!(s.decks_for("mx0p8ro2", &[]), [1, 3]);
        assert_eq!(s.decks_for("OTHER", &[[0, 2]]), [1, 3]);
        // 1st X1 on A+B, 2nd on C+D
        s.first = PAIR_CHOICES[0];
        s.second = PAIR_CHOICES[1];
        assert_eq!((s.decks_for("KOQMMTS7", &[]), s.decks_for("MX0P8RO2", &[])), ([0, 1], [2, 3]));
        // Swap: the units change places; Restore: A+C, B+D
        s.swap_units();
        assert_eq!((s.decks_for("KOQMMTS7", &[]), s.decks_for("MX0P8RO2", &[])), ([2, 3], [0, 1]));
        s.restore_setups();
        assert_eq!((s.first, s.second), ([0, 2], [1, 3]));
    }

    #[test]
    fn learn_picks_the_control_and_layer() {
        let e = engine();
        let mut m = Mapper::new([0, 2]);
        // SHIFT still switches the layer while learning; SHIFT + SYNC picks SYNC's SHIFT job
        assert_eq!(m.learn_input(down(Button::Shift), &e), None);
        assert!(m.shift);
        let picked = m.learn_input(down(Button::Transport(LEFT, Tb::Sync)), &e);
        assert_eq!(picked, Some((ctl("L.SYNC"), Layer::Shift)));
        // nothing was carried out: SYNC is not held, and its release picks nothing
        assert_eq!(m.learn_input(up(Button::Transport(LEFT, Tb::Sync)), &e), None);
        assert_eq!(m.learn_input(up(Button::Shift), &e), None);
        assert!(!m.shift);
        // the user picks Key Lock for it: SHIFT + SYNC is now Key Lock
        let (c, l) = picked.unwrap();
        m.map.set(c, l, Job::KeyLock);
        m.input(down(Button::Shift), &e);
        assert_eq!(m.input(down(Button::Transport(LEFT, Tb::Sync)), &e), vec![Act::Key(Effect::Toggle(Ctl::KeyLock, Some(0)))]);
        m.input(up(Button::Shift), &e);
        // a knob and an encoder are picked by moving them; HOTCUE (toggle) learns the Hotcue layer
        assert_eq!(m.learn_input(Input::Knob(Knob::Fx(RIGHT, 2), 0.3), &e), Some((ctl("R.K3"), Layer::Normal)));
        assert_eq!(m.learn_input(Input::Encoder(Encoder::Loop(RIGHT), -1), &e), Some((ctl("R.LOOP"), Layer::Normal)));
        m.learn_input(down(Button::Hotcue), &e);
        m.learn_input(up(Button::Hotcue), &e);
        assert_eq!(m.learn_input(down(Button::Transport(RIGHT, Tb::Cue)), &e), Some((ctl("R.CUE"), Layer::Hotcue)));
        // a knob given a button job does nothing
        m.map.set(ctl("R.K1"), Layer::Normal, Job::Nothing);
        assert!(m.input(Input::Knob(Knob::Fx(RIGHT, 0), 0.5), &e).is_empty());
    }

    #[test]
    fn clashes_are_flagged() {
        let d = Mapping::traktor_default();
        assert!(d.clashes().is_empty(), "{:?}", d.clashes());
        // PLAY made a second CUE in Normal
        let mut m = d.clone();
        m.set(ctl("L.PLAY"), Layer::Normal, Job::Cue);
        let c = m.clashes();
        assert_eq!(c, vec![Clash::Twice { layer: Layer::Normal, job: Job::Cue, controls: vec![ctl("L.CUE"), ctl("L.PLAY")] }]);
        assert!(c[0].involves(ctl("L.PLAY"), Layer::Normal) && !c[0].involves(ctl("L.PLAY"), Layer::Shift));
        // the same job on the two halves is no clash (two decks); a global job is
        let mut m = d.clone();
        m.set(ctl("R.SYNC"), Layer::Shift, Job::Snap);
        assert_eq!(m.clashes().len(), 1);
        assert!(m.clashes()[0].text().contains("Snap on Left FX 2 and Right SYNC"), "{}", m.clashes()[0].text());
        // the Hotcue layer: SYNC given hotcue 1, which IN has; and a Normal job inherited counts
        let mut m = d.clone();
        m.set(ctl("L.SYNC"), Layer::Hotcue, Job::Hotcue(0));
        m.set(ctl("L.ON"), Layer::Normal, Job::FxButton(0));
        let c = m.clashes();
        assert!(c.contains(&Clash::Twice { layer: Layer::Hotcue, job: Job::Hotcue(0), controls: vec![ctl("L.IN"), ctl("L.SYNC")] }), "{c:?}");
        assert!(c.contains(&Clash::Twice { layer: Layer::Hotcue, job: Job::FxButton(0), controls: vec![ctl("L.ON"), ctl("L.B1")] }), "{c:?}");
        // a layer key mapped away
        let mut m = d.clone();
        m.set(ctl("SHIFT"), Layer::Normal, Job::Nothing);
        assert_eq!(m.clashes(), vec![Clash::NoKey(Job::ShiftKey)]);
        let mut m = d.clone();
        m.set(ctl("HOTCUE"), Layer::Normal, Job::Play);
        assert!(m.clashes().contains(&Clash::NoKey(Job::HotcueKey)));
        // ... and moved to another control: no clash, and that control is the layer key now
        m.set(ctl("L.LOOPPUSH"), Layer::Normal, Job::HotcueKey);
        m.set(ctl("HOTCUE"), Layer::Normal, Job::Nothing);
        assert!(m.clashes().is_empty(), "{:?}", m.clashes());
        let e = engine();
        let mut mp = Mapper::with([0, 2], &X1Settings::default(), m);
        mp.input(down(Button::LoopPush(LEFT)), &e);
        assert!(mp.hotcue);
        assert_eq!(led_frame(&mp, &e, 127, 13)[HOTCUE_LED], 13);
    }

    #[test]
    fn reset_to_traktor_default() {
        let e = engine();
        let mut m = Mapper::new([0, 2]);
        m.map.set(ctl("L.PLAY"), Layer::Normal, Job::Nothing);
        m.map.set(ctl("SHIFT"), Layer::Normal, Job::Nothing);
        assert!(m.input(down(Button::Transport(LEFT, Tb::Play)), &e).is_empty());
        m.map = Mapping::traktor_default();
        assert_eq!(m.input(down(Button::Transport(LEFT, Tb::Play)), &e), vec![Act::Key(Effect::Toggle(Ctl::PlayPause, Some(0)))]);
        m.input(down(Button::Shift), &e);
        assert!(m.shift);
    }

    #[test]
    fn traktor_settings_import() {
        let text = include_str!("../../reference/parity/x1mk1-traktor-3.11.1-fixture.tsi");
        let imp = import_tsi(text);
        assert_eq!((imp.shift_mode, imp.hotcue_mode), (Some(LayerMode::Hold), Some(LayerMode::Toggle)));
        assert_eq!((imp.led_on, imp.led_off), (Some(100), Some(10)));
        assert_eq!((imp.first, imp.second), (Some([0, 2]), Some([1, 3])));
        let serials: Vec<&str> = imp.maps.iter().map(|(s, _)| s.as_str()).collect();
        assert_eq!(serials, vec!["KOQMMTS7", "MX0P8RO2"]);
        // control by control, both units' Traktor mappings are what Harvesta's default does
        let d = Mapping::traktor_default();
        for (serial, m) in &imp.maps {
            for c in all_controls() {
                for l in LAYERS {
                    assert_eq!(m.get(c, l), d.get(c, l), "{serial} {} {}", c.name(), l.name());
                }
            }
            assert_eq!(*m, d, "{serial}");
        }
        // what Harvesta can not do is listed: SHIFT + ON picks effects directly, the MIDI mode
        let notes = imp.notes.join("\n");
        assert!(notes.contains("KOQMMTS7: Left ON (SHIFT): Traktor command 362 (pick effect 1 directly)"), "{notes}");
        assert!(notes.contains("MX0P8RO2: Right ON (SHIFT)"), "{notes}");
        assert!(notes.contains("MIDI mode"), "{notes}");
        // and the preferences come in (the user's are the defaults)
        let mut s = X1Settings::default();
        s.shift_mode = LayerMode::Toggle;
        s.led_off = 50;
        s.units = [None, None];
        imp.apply_to(&mut s);
        assert_eq!(s, X1Settings::default());
        // a file without X1 entries changes nothing
        let empty = import_tsi("<NIXML></NIXML>");
        assert!(empty.maps.is_empty() && empty.shift_mode.is_none() && !empty.notes.is_empty());
        assert_eq!(base64_decode("TWFu").unwrap(), b"Man");
        assert_eq!(base64_decode("TWE=").unwrap(), b"Ma");
    }

    #[test]
    fn shift_sync_taps_and_shift_fx_picks_the_next_effect() {
        let mut e = engine();
        let mut m = Mapper::new([0, 2]);
        m.input(down(Button::Shift), &e);
        assert_eq!(m.input(down(Button::Transport(RIGHT, Tb::Sync)), &e), vec![Act::Deck(2, DeckAct::Tap)]);
        // TAP: the BPM after the fourth tap, a new count after a pause
        let mut taps = Vec::new();
        for i in 0..3 {
            assert_eq!(tap(&mut taps, 10.0 + i as f64 * 0.4, &mut e.decks[2]), None);
        }
        assert_eq!(tap(&mut taps, 11.2, &mut e.decks[2]), Some(150.0));
        let z = e.decks[2].grid_zone();
        assert!((e.decks[2].grid.zone_bpm(z) - 150.0).abs() < 0.01, "{}", e.decks[2].grid.zone_bpm(z));
        assert_eq!(tap(&mut taps, 20.0, &mut e.decks[2]), None);
        assert_eq!(taps, vec![20.0]);
        // SHIFT + FX button 2: the next effect in slot 2 (Group mode)
        e.fx.units[0].mode = FxMode::Group;
        let acts = m.input(down(Button::Fx(LEFT, 1)), &e);
        assert_eq!(acts, vec![Act::Fx(FxAct::NextEffect { unit: 0, slot: 1 })]);
        let before = e.fx.units[0].kinds[1];
        apply(&acts[0], &mut e);
        assert_eq!(Some(e.fx.units[0].kinds[1]), next_effect(&e.fx.presel, before));
        assert_ne!(e.fx.units[0].kinds[1], before);
        // Single mode: the effect itself
        e.fx.units[1].mode = FxMode::Single;
        let before = e.fx.units[1].kinds[0];
        for a in m.input(down(Button::Fx(RIGHT, 2)), &e) {
            apply(&a, &mut e);
        }
        assert_eq!(Some(e.fx.units[1].kinds[0]), next_effect(&e.fx.presel, before));
        // the list wraps; an effect not in it goes to the first
        use crate::fx::FxKind;
        let list = [FxKind::Delay, FxKind::Reverb];
        assert_eq!(next_effect(&list, FxKind::Reverb), Some(FxKind::Delay));
        assert_eq!(next_effect(&list, FxKind::Gater), Some(FxKind::Delay));
        assert_eq!(next_effect(&[], FxKind::Gater), None);
    }

    #[test]
    fn leds_follow_the_jobs_and_shift() {
        let mut e = engine();
        let mut m = Mapper::new([0, 2]);
        e.decks[0].toggle_keylock();
        // SHIFT layer: PLAY shows Key Lock (as Traktor's SHIFT + PLAY)
        m.shift = true;
        let f = led_frame(&m, &e, 127, 13);
        assert_eq!(f[transport_led(LEFT, Tb::Play)], 127);
        assert_eq!(f[transport_led(RIGHT, Tb::Play)], 13);
        // a remapped SYNC shows its new job
        m.shift = false;
        m.map.set(ctl("L.SYNC"), Layer::Normal, Job::KeyLock);
        assert_eq!(led_frame(&m, &e, 127, 13)[transport_led(LEFT, Tb::Sync)], 127);
    }

    #[test]
    fn knob_recalibration() {
        let mut e = engine();
        let mut m = Mapper::new([0, 2]);
        // a worn knob that only reaches 10-85 %
        m.start_recal();
        for v in [0.5, 0.1, 0.3, 0.85, 0.6] {
            m.input(Input::Knob(Knob::DryWet(LEFT), v), &e);
        }
        // a knob turned only a little keeps its calibration
        m.input(Input::Knob(Knob::Fx(LEFT, 0), 0.4), &e);
        m.input(Input::Knob(Knob::Fx(LEFT, 0), 0.6), &e);
        assert!(m.recalibrating().is_some());
        let c = m.finish_recal();
        assert_eq!(c[Knob::DryWet(LEFT).index()], (0.1, 0.85));
        assert_eq!(c[Knob::Fx(LEFT, 0).index()], (0.0, 1.0));
        assert!(m.recalibrating().is_none());
        // its ends now reach 0 and 100 %
        assert_eq!(m.calibrated(Knob::DryWet(LEFT), 0.85), 1.0);
        assert_eq!(m.calibrated(Knob::DryWet(LEFT), 0.1), 0.0);
        e.fx.units[0].dw = 1.0;
        let a = m.input(Input::Knob(Knob::DryWet(LEFT), 0.85), &e);
        assert_eq!(a, vec![Act::Fx(FxAct::Value { unit: 0, param: FxParam::DryWet, v: 1.0 })]);
        apply(&a[0], &mut e);
    }

    /// A unit thread on the fake bus with another serial (so the global requests of these tests
    /// never reach the other tests' unit).
    fn fake_unit(serial: &str) -> (Arc<Mutex<FakeState>>, Arc<Shared>, mpsc::Receiver<Msg>, std::thread::JoinHandle<()>) {
        let path = format!(r"\\?\usb#vid_17cc&pid_2305#sn-{}_____#{{612601db-4776-4127-bab5-d84b8644e530}}", serial.to_ascii_lowercase());
        let st = Arc::new(Mutex::new(FakeState { present: true, endless: true, path, ..Default::default() }));
        st.lock().unwrap().reads = vec![vec![buttons(&[], [0; 4])]];
        let shared = Arc::new(Shared::default());
        register(&shared);
        let (tx, rx) = mpsc::channel();
        let bus: Arc<dyn Bus> = Arc::new(FakeBus(st.clone()));
        let s = shared.clone();
        let scan = std::thread::spawn(move || run_scan(bus, s, tx, Arc::new(|| {}), Duration::from_millis(5)));
        (st, shared, rx, scan)
    }

    #[test]
    fn request_reconnect_reopens_the_unit() {
        let (st, shared, rx, scan) = fake_unit("RECONN01");
        let m = rx.recv_timeout(Duration::from_secs(30)).unwrap();
        assert!(matches!(m, Msg::Connected { ref serial, .. } if serial == "RECONN01"), "{m:?}");
        assert_eq!(st.lock().unwrap().opens, 1);
        // an unknown unit: nothing happens
        request_reconnect("NOSUCH99");
        assert!(rx.recv_timeout(Duration::from_millis(100)).is_err());
        request_reconnect("reconn01");
        assert_eq!(rx.recv_timeout(Duration::from_secs(30)).unwrap(), Msg::Lost { serial: "RECONN01".into() });
        assert_eq!(rx.recv_timeout(Duration::from_secs(30)).unwrap(), Msg::Connected { serial: "RECONN01".into(), decks: [0, 2] });
        assert_eq!(st.lock().unwrap().opens, 2);
        shared.stop.store(true, Ordering::Relaxed);
        scan.join().unwrap();
    }

    #[test]
    fn led_test_lights_everything_for_a_second() {
        let (st, shared, rx, scan) = fake_unit("LEDTEST1");
        rx.recv_timeout(Duration::from_secs(30)).unwrap();
        let normal = [5u8; NLEDS];
        shared.set_leds("LEDTEST1", normal);
        let wait_for = |what: &dyn Fn(&[[u8; NLEDS]]) -> bool, secs: u64| {
            let t0 = Instant::now();
            while !what(&st.lock().unwrap().leds) {
                assert!(t0.elapsed() < Duration::from_secs(secs), "timed out");
                std::thread::sleep(Duration::from_millis(2));
            }
            t0.elapsed()
        };
        wait_for(&|l| l.last() == Some(&normal), 30);
        let t0 = Instant::now();
        led_test("LEDTEST1");
        wait_for(&|l| l.last() == Some(&[127; NLEDS]), 30);
        // back to the normal frame after about a second
        wait_for(&|l| l.last() == Some(&normal), 30);
        // HV-227: the LOWER bound only (the lights stayed on for about a second); the upper window is the ignored gate below
        let took = t0.elapsed();
        assert!(took >= Duration::from_millis(900), "{took:?}");
        shared.stop.store(true, Ordering::Relaxed);
        scan.join().unwrap();
    }

    /// HV-227 candidate gate (alone, quiet machine): `cargo test --release --features asio,stems -- --ignored led_test_window --test-threads=1`.
    /// The LED test lasts about a second: the median of 3 runs is under 2.5 s.
    #[test]
    #[ignore]
    fn led_test_window_median_of_three_under_2_5_s() {
        let mut secs: Vec<f64> = (0..3)
            .map(|_| {
                let (st, shared, rx, scan) = fake_unit("LEDTEST1");
                rx.recv_timeout(Duration::from_secs(30)).unwrap();
                let normal = [5u8; NLEDS];
                shared.set_leds("LEDTEST1", normal);
                let wait_for = |what: &dyn Fn(&[[u8; NLEDS]]) -> bool| {
                    let t0 = Instant::now();
                    while !what(&st.lock().unwrap().leds) {
                        assert!(t0.elapsed() < Duration::from_secs(30), "timed out");
                        std::thread::sleep(Duration::from_millis(2));
                    }
                };
                wait_for(&|l| l.last() == Some(&normal));
                let t0 = Instant::now();
                led_test("LEDTEST1");
                wait_for(&|l| l.last() == Some(&[127; NLEDS]));
                wait_for(&|l| l.last() == Some(&normal));
                let took = t0.elapsed().as_secs_f64();
                shared.stop.store(true, Ordering::Relaxed);
                scan.join().unwrap();
                took
            })
            .collect();
        secs.sort_by(|a, b| a.partial_cmp(b).unwrap());
        eprintln!("GATE led_test_window_s sorted: {:?} median {:?}", secs, secs[1]);
        assert!(secs[1] < 2.5, "median {:.2} s of {secs:.2?}", secs[1]);
    }

    // ---- self-recovery of a unit with no first report (7 Nov, rc.14)

    #[test]
    fn recovery_steps_and_texts() {
        assert_eq!((0..5).map(next_step).collect::<Vec<_>>(), vec![Step::Resend, Step::Reopen(1), Step::Reopen(2), Step::GiveUp, Step::GiveUp]);
        let r = Recovery::default();
        assert_eq!(r.log_line("MX0P8RO2", Step::Resend, Duration::from_millis(1500)), "MX0P8RO2: no report 1.5 s after connecting: start sequence sent again (this session: start resent 1×, reopened 0×)");
        let r = Recovery { resent: 1, steps: 1, ..r };
        assert_eq!(r.log_line("MX0P8RO2", Step::Reopen(1), Duration::from_millis(1500)), "MX0P8RO2: no report 1.5 s after the last recovery step: reopening the connection (1 of 2) (this session: start resent 1×, reopened 1×)");
        let r = Recovery { reopened: 2, steps: 3, ..r };
        assert!(r.log_line("MX0P8RO2", Step::GiveUp, Duration::from_millis(1500)).contains("recovery gave up, still reading"));
        // the status texts the pre-gig check reads
        let none = Recovery::default();
        assert_eq!(unit_text(&UnitState::Connected, &none), "connected, waiting for its first report");
        assert_eq!(unit_text(&UnitState::Reading, &none), "connected, driving its decks");
        let busy = Recovery { resent: 1, steps: 1, ..none };
        assert_eq!(unit_text(&UnitState::Connected, &busy), "connected, waiting for its first report (recovering: start resent 1×, reopened 0×)");
        let out = Recovery { resent: 1, reopened: 2, steps: 3, gave_up: true };
        assert_eq!(unit_text(&UnitState::Connected, &out), "connected, waiting for its first report (recovery gave up: start resent 1×, reopened 2×)");
        let done = Recovery { resent: 1, ..none };
        assert_eq!(unit_text(&UnitState::Reading, &done), "connected, driving its decks (recovered: start resent 1×, reopened 0×)");
    }

    /// A unit that gives no report after connecting, with a short first-report wait.
    fn silent_unit(serial: &str, wakes_on_restart: bool, wakes_at_open: usize) -> (Arc<Mutex<FakeState>>, Arc<Shared>, mpsc::Receiver<Msg>, std::thread::JoinHandle<()>) {
        let path = format!(r"\\?\usb#vid_17cc&pid_2305#sn-{}_____#{{612601db-4776-4127-bab5-d84b8644e530}}", serial.to_ascii_lowercase());
        let st = Arc::new(Mutex::new(FakeState { present: true, endless: true, path, silent: true, wakes_on_restart, wakes_at_open, ..Default::default() }));
        st.lock().unwrap().reads = vec![vec![buttons(&[], [0; 4])], vec![buttons(&[0], [0; 4])]];
        let shared = Arc::new(Shared::default());
        shared.first_wait_ms.store(40, Ordering::Relaxed);
        let (tx, rx) = mpsc::channel();
        let bus: Arc<dyn Bus> = Arc::new(FakeBus(st.clone()));
        let s = shared.clone();
        let scan = std::thread::spawn(move || run_scan(bus, s, tx, Arc::new(|| {}), Duration::from_millis(5)));
        (st, shared, rx, scan)
    }
    fn wait_until(what: &dyn Fn() -> bool) {
        let t0 = Instant::now();
        while !what() {
            assert!(t0.elapsed() < Duration::from_secs(30), "timed out");
            std::thread::sleep(Duration::from_millis(2));
        }
    }
    /// (start sequences sent again, opens)
    fn tries(st: &Mutex<FakeState>) -> (usize, usize) {
        let g = st.lock().unwrap();
        (g.restarts, g.opens)
    }
    fn reading(shared: &Shared) -> bool {
        shared.snapshot().first().is_some_and(|u| u.2 == UnitState::Reading)
    }
    fn play_down(serial: &str) -> Msg {
        Msg::Input { serial: serial.into(), input: Input::Button(Button::Transport(LEFT, Tb::Play), true) }
    }
    /// The messages until (and with) the first input.
    fn until_input(rx: &mpsc::Receiver<Msg>) -> Vec<Msg> {
        let mut out = Vec::new();
        while let Ok(m) = rx.recv_timeout(Duration::from_secs(5)) {
            let input = matches!(m, Msg::Input { .. });
            out.push(m);
            if input {
                break;
            }
        }
        out
    }

    #[test]
    fn no_first_report_sends_the_start_sequence_again() {
        let (st, shared, rx, scan) = silent_unit("SILENT01", true, 0);
        wait_until(&|| reading(&shared));
        let msgs = until_input(&rx);
        assert_eq!(msgs, vec![Msg::Connected { serial: "SILENT01".into(), decks: [0, 2] }, play_down("SILENT01")]);
        assert_eq!(tries(&st),(1, 1));
        let (_, _, state, r) = shared.report().remove(0);
        assert_eq!(r, Recovery { resent: 1, reopened: 0, steps: 0, gave_up: false });
        assert_eq!(unit_text(&state, &r), "connected, driving its decks (recovered: start resent 1×, reopened 0×)");
        shared.stop.store(true, Ordering::Relaxed);
        scan.join().unwrap();
    }

    #[test]
    fn no_report_after_the_start_sequence_reopens_the_unit() {
        let (st, shared, rx, scan) = silent_unit("SILENT02", false, 2);
        wait_until(&|| reading(&shared));
        let c = Msg::Connected { serial: "SILENT02".into(), decks: [0, 2] };
        let msgs = until_input(&rx);
        assert_eq!(msgs, vec![c.clone(), Msg::Lost { serial: "SILENT02".into() }, c, play_down("SILENT02")]);
        assert_eq!(tries(&st),(1, 2));
        assert_eq!(shared.report()[0].3, Recovery { resent: 1, reopened: 1, steps: 0, gave_up: false });
        shared.stop.store(true, Ordering::Relaxed);
        scan.join().unwrap();
    }

    #[test]
    fn recovery_gives_up_after_two_reopens_and_still_reads() {
        let (st, shared, rx, scan) = silent_unit("SILENT03", false, 0);
        wait_until(&|| shared.report().first().is_some_and(|u| u.3.gave_up));
        // no endless loop: nothing more is tried
        std::thread::sleep(Duration::from_millis(400));
        assert_eq!(tries(&st),(1, 3));
        let (_, _, state, r) = shared.report().remove(0);
        assert_eq!(state, UnitState::Connected);
        assert_eq!(r, Recovery { resent: 1, reopened: 2, steps: 3, gave_up: true });
        assert!(unit_text(&state, &r).contains(RECOVERY_GAVE_UP));
        // the unit reports at last (a button pressed): it drives its decks at once
        st.lock().unwrap().silent = false;
        wait_until(&|| reading(&shared));
        let msgs = until_input(&rx);
        assert_eq!(msgs.last(), Some(&play_down("SILENT03")));
        let (_, _, state, r) = shared.report().remove(0);
        assert_eq!(unit_text(&state, &r), "connected, driving its decks (recovered: start resent 1×, reopened 2×)");
        assert_eq!(st.lock().unwrap().opens, 3);
        shared.stop.store(true, Ordering::Relaxed);
        scan.join().unwrap();
    }

    #[test]
    fn units_found_together_open_one_after_the_other() {
        struct Two(Mutex<Vec<Instant>>);
        impl Bus for Two {
            fn paths(&self) -> Vec<String> {
                ["aaaaaaa1", "bbbbbbb2"].iter().map(|s| format!(r"\\?\usb#vid_17cc&pid_2305#sn-{s}_____#{{612601db-4776-4127-bab5-d84b8644e530}}")).collect()
            }
            fn open(&self, _: &str) -> Result<Box<dyn Link>, String> {
                self.0.lock().unwrap().push(Instant::now());
                Err("test".into())
            }
        }
        let bus = Arc::new(Two(Mutex::new(Vec::new())));
        let shared = Arc::new(Shared::default());
        let (tx, _rx) = mpsc::channel();
        let b: Arc<dyn Bus> = bus.clone();
        let s = shared.clone();
        // a scan every second, as in the app
        let scan = std::thread::spawn(move || run_scan(b, s, tx, Arc::new(|| {}), Duration::from_secs(1)));
        wait_until(&|| bus.0.lock().unwrap().len() >= 2);
        let t = bus.0.lock().unwrap().clone();
        // (together they would open within a millisecond or two; some slack for a busy machine)
        assert!(t[1] - t[0] >= STAGGER - Duration::from_millis(50), "{:?}", t[1] - t[0]);
        shared.stop.store(true, Ordering::Relaxed);
        scan.join().unwrap();
    }

    /// HV-156: on a Loop Deck half the eight bottom buttons are loops 1-8 in all four layers; SHIFT only changes quantised to instant.
    #[test]
    fn a_loop_deck_half_has_loops_one_to_eight_live_in_every_layer() {
        let mut e = engine();
        e.decks[2].loopdeck = true;
        let mut m = Mapper::new([0, 2]);
        for hotcue in [false, true] {
            if hotcue {
                m.input(down(Button::Hotcue), &e);
                m.input(up(Button::Hotcue), &e);
            }
            for shift in [false, true] {
                if shift {
                    m.input(down(Button::Shift), &e);
                }
                for (row, &t) in TRANSPORT.iter().enumerate() {
                    let b = Button::Transport(RIGHT, t);
                    let acts = m.input(down(b), &e);
                    assert_eq!(acts, vec![Act::Deck(2, DeckAct::LoopRow { row: row as u8, instant: shift })], "hotcue {hotcue} shift {shift} button {row}");
                    assert!(m.input(up(b), &e).is_empty(), "nothing on release");
                }
                if shift {
                    m.input(up(Button::Shift), &e);
                }
            }
        }
        // no hardware delete: SHIFT + a button in the HOTCUE layer is an instant play, never DeleteHotcue
        assert_eq!(m.layer(), Layer::Hotcue);
    }

    /// HV-156: the other half (a normal deck) keeps every job in every layer, with or without a Loop Deck beside it.
    #[test]
    fn the_half_beside_a_loop_deck_is_unchanged() {
        let plain = engine();
        let mut e = engine();
        e.decks[2].loopdeck = true;
        let (mut a, mut b) = (Mapper::new([0, 2]), Mapper::new([0, 2]));
        for hotcue in [false, true] {
            if hotcue {
                for m in [&mut a, &mut b] {
                    m.input(down(Button::Hotcue), &plain);
                    m.input(up(Button::Hotcue), &plain);
                }
            }
            for shift in [false, true] {
                if shift {
                    a.input(down(Button::Shift), &plain);
                    b.input(down(Button::Shift), &e);
                }
                for &t in TRANSPORT.iter() {
                    let x = Button::Transport(LEFT, t);
                    assert_eq!(a.input(down(x), &plain), b.input(down(x), &e), "hotcue {hotcue} shift {shift} {t:?}");
                    assert_eq!(a.input(up(x), &plain), b.input(up(x), &e));
                }
                // the half's other buttons too (FX, browse push)
                for x in [Button::FxOn(LEFT), Button::BrowsePush(LEFT), Button::LoopPush(LEFT), Button::Assign(LEFT, 0)] {
                    assert_eq!(a.input(down(x), &plain), b.input(down(x), &e));
                    assert_eq!(a.input(up(x), &plain), b.input(up(x), &e));
                }
                if shift {
                    a.input(up(Button::Shift), &plain);
                    b.input(up(Button::Shift), &e);
                }
            }
        }
    }

    /// HV-156: loop LEDs: off = empty, DIM = holds audio and is stopped, bright = playing, blinking with the beat = armed or recording.
    #[test]
    fn the_loop_leds_show_empty_stopped_playing_and_recording() {
        use crate::looprec::State;
        let mut e = engine();
        e.decks[2].loopdeck = true;
        let mut ld = crate::loopdeck::LoopDeck::new(44100.0);
        ld.lanes[1].rec.state = State::Ready;
        ld.lanes[1].rec.playing = false;
        ld.lanes[2].rec.state = State::Ready;
        ld.lanes[2].rec.playing = true;
        ld.lanes[3].rec.state = State::Recording;
        ld.lanes[4].rec.state = State::Armed;
        e.loopdecks[2] = Some(Box::new(ld));
        let m = Mapper::new([0, 2]);
        let (on, off) = (127u8, 13u8);
        let led = |row: usize| transport_led(RIGHT, TRANSPORT[row]);
        let dim = dim_level(on, off);
        assert!(off < dim && dim < on, "a third level between off and on: {dim}");
        for phase in [0.2, 0.7] {
            for l in [3, 4] {
                e.loopdecks[2].as_mut().unwrap().lanes[l].rec.rebase_to(phase);
            }
            let f = led_frame(&m, &e, on, off);
            assert_eq!(f[led(0)], off, "empty");
            assert_eq!(f[led(1)], dim, "holds audio, stopped");
            assert_eq!(f[led(2)], on, "playing");
            let blink = if phase < 0.5 { on } else { off };
            assert_eq!((f[led(3)], f[led(4)]), (blink, blink), "recording and armed blink with the beat (phase {phase})");
            assert_eq!(f[led(7)], off, "the other empty loops are dark");
        }
        // the half beside it (a normal deck) lights as before: CUE is lit on a stopped deck with a song
        let f = led_frame(&m, &e, on, off);
        assert_eq!(f[transport_led(LEFT, Tb::Cue)], on);
    }

    /// HV-156 (step 2): LOAD and the browse turn on a Loop Deck half go to the loop list; the other half and SHIFT + LOAD are as before.
    #[test]
    fn load_and_the_browse_turn_on_a_loop_deck_half_go_to_the_loop_list() {
        let mut e = engine();
        e.decks[2].loopdeck = true;
        let mut m = Mapper::new([0, 2]);
        assert_eq!(m.input(down(Button::BrowsePush(RIGHT)), &e), vec![Act::Deck(2, DeckAct::LoopLoad)]);
        m.input(up(Button::BrowsePush(RIGHT)), &e);
        assert_eq!(m.input(Input::Encoder(Encoder::Browse(RIGHT), 3), &e), vec![Act::Deck(2, DeckAct::LoopBrowse(3))]);
        assert_eq!(m.input(Input::Encoder(Encoder::Browse(RIGHT), -2), &e), vec![Act::Deck(2, DeckAct::LoopBrowse(-2))]);
        // the normal half: Load selected track, and the browser's list
        assert_eq!(m.input(down(Button::BrowsePush(LEFT)), &e), vec![Act::Key(Effect::Trigger(Ctl::LoadSelected, Some(0)))]);
        let acts = m.input(Input::Encoder(Encoder::Browse(LEFT), 2), &e);
        assert_eq!(acts, vec![Act::Key(Effect::Trigger(Ctl::ListDown, None)); 2]);
        // SHIFT + LOAD on the Loop Deck half stays Only Browser
        m.input(down(Button::Shift), &e);
        let acts = m.input(down(Button::BrowsePush(RIGHT)), &e);
        assert!(!acts.contains(&Act::Deck(2, DeckAct::LoopLoad)), "SHIFT + LOAD is not the loop pick: {acts:?}");
        assert!(!acts.is_empty(), "SHIFT + LOAD still does its job (Only Browser)");
    }

    /// HV-156 (step 2): the row a pick goes into: the touched row, else the first empty one, else row 1.
    #[test]
    fn the_pick_goes_to_the_touched_row_else_the_first_empty_row_else_row_one() {
        use crate::looprec::State;
        let mut e = engine();
        e.decks[2].loopdeck = true;
        assert_eq!(selected_row(None, &e, 2), 0, "no loops made yet: row 1");
        assert_eq!(selected_row(Some(5), &e, 2), 5, "a touched row wins");
        let mut ld = crate::loopdeck::LoopDeck::new(44100.0);
        ld.lanes[0].rec.state = State::Ready;
        ld.lanes[1].rec.state = State::Ready;
        e.loopdecks[2] = Some(Box::new(ld));
        assert_eq!(selected_row(None, &e, 2), 2, "the first empty row");
        for l in e.loopdecks[2].as_mut().unwrap().lanes.iter_mut() {
            l.rec.state = State::Ready;
        }
        assert_eq!(selected_row(None, &e, 2), 0, "every row holds a loop: row 1");
    }
}

/// Lock-free bridge that forwards X1 MK1 controller actions straight into `combine_engine::cmd_ring`.
pub fn push_x1_command(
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
mod x1_cmd_ring_tests {
    use super::*;
    use combine_api::{ControllerCommand, DeckId};

    #[test]
    fn x1_cmd_ring_bridge() {
        let (mut tx, mut rx) = combine_engine::cmd_ring::channel(16);
        push_x1_command(&mut tx, 1, 250, ControllerCommand::PlayToggle(DeckId::A)).unwrap();
        let mut eng = crate::engine::Engine::new(44100.0);
        eng.drain_cmd_ring(&mut rx);
        assert!(eng.decks[0].playing);
    }
}
