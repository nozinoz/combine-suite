//! Mixing Mode and Output Routing (Preferences > Output Routing, manual 6593-6636, and the
//! External Mixing Mode options of the Mixer page, 7119-7161), remembered per sound card, and
//! the offer to switch to External mixing when a multichannel card appears (manual 318-330).
//!
//! What External mode sends (decided from the manual's description, see MECHANICS.md):
//! - each deck's own signal goes to its own output pair; the outside mixer does EQ, faders and
//!   crossfader, so the internal EQ, filter / Mixer FX, balance, channel fader, crossfader and
//!   the master section (MAIN knob, master limiter, AUX, loop recorder playback) are bypassed;
//! - kept: the deck FX units (Insert and Post Fader), the Beat Tick (heard on the deck's own
//!   channel), the gain (the track's autogain value when Enable Autogain is on; the GAIN knob
//!   only with Enable EQ + GAIN), the headroom, and one limiter per deck;
//! - optional, off by default as in the user's setup: Enable EQ + GAIN, Enable Mixer FX and
//!   Enable Master Volume Control bring those internal controls back into each deck's signal.
//! - Output Preview carries the preview player (any pair, also one a deck uses; unassigned until
//!   the user picks one); Output FX Return (the manual's tutorial calls it Output Send) is
//!   reserved for send effects, which need an Input FX Send that is not there yet, so it stays
//!   silent. In Internal mode the preview player plays on Output Monitor.

use crate::engine::NDECKS;
use crate::mixer::LimiterType;

/// A left/right pair of output channels (0-based), each side optional ("- not connected -").
pub type Pair = [Option<u8>; 2];
pub const NONE: Pair = [None, None];
/// Channels `first` and `first + 1` (0-based).
pub const fn pair(first: u8) -> Pair {
    [Some(first), Some(first + 1)]
}

/// A device with at least this many outputs counts as multichannel: offered External mixing.
pub const MULTI_MIN: u16 = 4;

/// The user's live Traktor layout (Traktor 3.11.1, 22 Oct 2026): DB2 channels 1-4 carry decks
/// A, C, B, D, i.e. Deck A on USB 1/2, B on 5/6, C on 3/4, D on 7/8 (0-based first channels).
pub const LIVE_LAYOUT: [u8; NDECKS] = [0, 4, 2, 6];

/// Preferences > Output Routing > Mixing Mode.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum MixingMode {
    #[default]
    Internal,
    External,
}
impl MixingMode {
    pub fn key(self) -> &'static str {
        match self {
            MixingMode::Internal => "internal",
            MixingMode::External => "external",
        }
    }
    pub fn from_key(s: &str) -> MixingMode {
        if s == "external" { MixingMode::External } else { MixingMode::Internal }
    }
}

/// Which output channels carry which signal. Internal mode uses master, monitor and record;
/// External mode uses the four decks, preview and send.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct OutputMap {
    pub master: Pair,
    pub monitor: Pair,
    pub record: Pair,
    pub decks: [Pair; NDECKS],
    pub preview: Pair,
    pub send: Pair,
}

impl Default for OutputMap {
    /// A stereo card: master on 1/2, the decks summed onto 1/2 in External mode.
    fn default() -> Self {
        OutputMap::for_device("", 2)
    }
}

/// Is this the Allen & Heath Xone:DB2 (its ASIO driver or its Windows endpoints)?
pub fn is_xone_db2(name: &str) -> bool {
    let n: String = name.chars().filter(|c| c.is_ascii_alphanumeric()).map(|c| c.to_ascii_lowercase()).collect();
    n.contains("xonedb2")
}

impl OutputMap {
    /// The routing a device starts with the first time it is chosen.
    /// - The Xone:DB2, or any card with 8 or more outputs: the user's live layout, A 1/2,
    ///   C 3/4, B 5/6, D 7/8.
    /// - 4 to 7 outputs: A and C on 1/2, B and D on 3/4 (one side each, as the X1s control them).
    /// - Fewer: every deck summed onto 1/2, so the decks stay audible.
    /// Internal mode: master on 1/2, monitor on 3/4 when the card has them, record off.
    pub fn for_device(name: &str, outputs: u16) -> OutputMap {
        let decks = if is_xone_db2(name) || outputs >= 8 {
            LIVE_LAYOUT.map(pair)
        } else if outputs >= 4 {
            [pair(0), pair(2), pair(0), pair(2)]
        } else {
            [pair(0); NDECKS]
        };
        OutputMap {
            master: pair(0),
            monitor: if outputs >= 4 { pair(2) } else { NONE },
            record: NONE,
            decks,
            preview: NONE,
            send: NONE,
        }
    }

    /// The pairs in a fixed order, for the settings file.
    fn all(&self) -> [Pair; 9] {
        let d = self.decks;
        [self.master, self.monitor, self.record, d[0], d[1], d[2], d[3], self.preview, self.send]
    }

    /// "1/2;3/4;-/-;..." with 1-based channels (as Traktor's settings count them), "-" = none.
    pub fn encode(&self) -> String {
        let side = |c: Option<u8>| c.map(|c| (c as u32 + 1).to_string()).unwrap_or_else(|| "-".into());
        self.all().iter().map(|p| format!("{}/{}", side(p[0]), side(p[1]))).collect::<Vec<_>>().join(";")
    }

    /// Read `encode`'s text; None when it does not have all nine pairs.
    pub fn decode(s: &str) -> Option<OutputMap> {
        let side = |t: &str| -> Option<Option<u8>> {
            let t = t.trim();
            if t == "-" || t.is_empty() {
                return Some(None);
            }
            let n: u32 = t.parse().ok()?;
            (1..=255).contains(&n).then(|| Some((n - 1) as u8))
        };
        let mut pairs = [NONE; 9];
        let parts: Vec<&str> = s.split(';').collect();
        if parts.len() != 9 {
            return None;
        }
        for (p, t) in pairs.iter_mut().zip(parts) {
            let (l, r) = t.split_once('/')?;
            *p = [side(l)?, side(r)?];
        }
        Some(OutputMap {
            master: pairs[0],
            monitor: pairs[1],
            record: pairs[2],
            decks: [pairs[3], pairs[4], pairs[5], pairs[6]],
            preview: pairs[7],
            send: pairs[8],
        })
    }

    /// "A 1/2, B 5/6, C 3/4, D 7/8" (1-based, as the mixer's channels are labelled).
    pub fn deck_summary(&self) -> String {
        ["A", "B", "C", "D"].iter().zip(self.decks.iter()).map(|(n, p)| format!("{n} {}", pair_name(*p))).collect::<Vec<_>>().join(", ")
    }

    /// The External mode outputs with their Preferences names.
    pub fn external_mut(&mut self) -> [(&'static str, &mut Pair); 6] {
        let [a, b, c, d] = &mut self.decks;
        [
            ("Output Deck A", a),
            ("Output Deck B", b),
            ("Output Deck C", c),
            ("Output Deck D", d),
            ("Output Preview", &mut self.preview),
            ("Output FX Return", &mut self.send),
        ]
    }
}

/// HV-155: where the Loop Recorder plays in External mixing (Preferences > Output Routing).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum LoopOutput {
    /// As before: Output Send when one is set, else the main output pair (which can be a deck's pair too).
    AsNow,
    /// Its own mixer channel: this output pair.
    Own(Pair),
    /// Shares deck 0..3's mixer channel.
    Deck(u8),
    /// The mixer channel of the deck the loop is locked to (HV-147), else as now.
    Source,
}

impl LoopOutput {
    pub fn key(self) -> String {
        match self {
            LoopOutput::AsNow => "now".into(),
            LoopOutput::Own(p) => format!("own:{},{}", p[0].map_or(-1, |c| c as i32), p[1].map_or(-1, |c| c as i32)),
            LoopOutput::Deck(d) => format!("deck:{d}"),
            LoopOutput::Source => "source".into(),
        }
    }
    pub fn from_key(k: &str) -> LoopOutput {
        let ch = |s: &str| s.trim().parse::<i32>().ok().filter(|c| (0..250).contains(c)).map(|c| c as u8);
        if let Some(v) = k.strip_prefix("own:") {
            if let Some((a, b)) = v.split_once(',') {
                return LoopOutput::Own([ch(a), ch(b)]);
            }
        }
        if let Some(d) = k.strip_prefix("deck:").and_then(|d| d.trim().parse::<u8>().ok()).filter(|d| *d < 4) {
            return LoopOutput::Deck(d);
        }
        if k == "source" { LoopOutput::Source } else { LoopOutput::AsNow }
    }
}

/// The output pair the Loop Recorder plays on in External mixing. `lock_deck` is the deck it is locked to (-1: the Master Clock).
pub fn loop_pair(sel: LoopOutput, map: &OutputMap, lock_deck: i8) -> Pair {
    let as_now = if map.send != NONE { map.send } else { map.master };
    match sel {
        LoopOutput::AsNow => as_now,
        LoopOutput::Own(p) => p,
        LoopOutput::Deck(d) => map.decks[(d as usize).min(3)],
        LoopOutput::Source => {
            if (0..4).contains(&lock_deck) { map.decks[lock_deck as usize] } else { as_now }
        }
    }
}

/// The deck whose mixer channel the loop shares (its pair is the deck's), if any: the loop's fader is then that deck's.
pub fn loop_shared_deck(sel: LoopOutput, map: &OutputMap, lock_deck: i8) -> Option<usize> {
    let p = loop_pair(sel, map, lock_deck);
    if p == NONE {
        return None;
    }
    (0..4).find(|&d| map.decks[d] == p)
}

/// An output pair of a card with `outputs` channels that no deck, no preview and no send uses (None when the mixer has a pair for each deck).
pub fn free_pair(map: &OutputMap, outputs: u16) -> Option<Pair> {
    (0..(outputs / 2)).map(|k| [Some((2 * k) as u8), Some((2 * k + 1) as u8)]).find(|p| !map.decks.contains(p) && map.preview != *p && map.send != *p)
}

/// HV-053 (manual 1906-1908, 6610-6613, 6634): the Preview Player plays on Output Preview in
/// External mode (any pair, also one a deck uses; or a headphone device) and on Output Monitor
/// in Internal mode. Why it can't play now, or None when it can.
pub fn preview_unassigned(mode: MixingMode, monitor: crate::engine::Routing, map: &OutputMap) -> Option<&'static str> {
    use crate::engine::Routing;
    match mode {
        MixingMode::External if map.preview == NONE && monitor != Routing::Device => {
            Some("The Preview Player needs an output: assign one to Output Preview in Preferences > Output Routing.")
        }
        MixingMode::Internal if monitor == Routing::Off => Some("The Preview Player needs an output: assign one to Output Monitor in Preferences > Output Routing."),
        _ => None,
    }
}

/// "1/2", "7/-" or "off" (1-based channels).
pub fn pair_name(p: Pair) -> String {
    let side = |c: Option<u8>| c.map(|c| (c as u32 + 1).to_string()).unwrap_or_else(|| "-".into());
    if p == NONE { "off".into() } else { format!("{}/{}", side(p[0]), side(p[1])) }
}

/// Add `v` to the pair's channels of one interleaved frame (decks routed to the same pair are
/// summed, as the manual allows). Channels the card does not have are skipped.
#[inline]
pub fn put(frame: &mut [f32], p: Pair, v: [f32; 2]) {
    for c in 0..2 {
        if let Some(ch) = p[c] {
            if let Some(o) = frame.get_mut(ch as usize) {
                *o += v[c];
            }
        }
    }
}

/// Does the pair use channel `ch`?
#[inline]
pub fn uses(p: Pair, ch: usize) -> bool {
    p.iter().any(|c| c.map(|c| c as usize) == Some(ch))
}

/// The External Mixing Mode options of the Mixer page. The defaults are the user's Traktor
/// settings: autogain on, limiter on (Transparent, Traktor's type 1), headroom none, and no
/// internal EQ + GAIN, Mixer FX or master volume.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ExtOptions {
    /// Enable Master Volume Control: the MAIN knob scales every deck output.
    pub master_vol: bool,
    /// Enable EQ + GAIN: the channel EQ and GAIN knob act on the deck outputs.
    pub eq_gain: bool,
    /// Enable Mixer FX: the channel's Filter / Mixer FX knob acts on the deck output.
    pub mixer_fx: bool,
    /// Enable Autogain: each track plays at its analysed gain.
    pub autogain: bool,
    /// Limiter Enabled, its type and the headroom, per deck output.
    pub limiter: bool,
    pub limiter_type: LimiterType,
    pub headroom_db: f32,
    /// Apply Headroom to Channel Meters: the channel meters show the level after the headroom.
    pub headroom_meters: bool,
    /// HV-155: where the Loop Recorder plays in External mixing.
    pub loop_output: LoopOutput,
}
impl Default for ExtOptions {
    fn default() -> Self {
        ExtOptions {
            master_vol: false,
            eq_gain: false,
            mixer_fx: false,
            autogain: true,
            limiter: true,
            limiter_type: LimiterType::Transparent,
            headroom_db: 0.0,
            headroom_meters: false,
            loop_output: LoopOutput::AsNow,
        }
    }
}

// ---- per-device memory ---------------------------------------------------------------------

/// What is remembered about one sound card: its routing and the answer to the External offer.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DeviceEntry {
    pub name: String,
    pub map: Option<OutputMap>,
    /// Switch to External mixing when it appears: Some(true) = yes, Some(false) = no.
    pub external: Option<bool>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct DeviceMemory {
    pub list: Vec<DeviceEntry>,
}

impl DeviceMemory {
    pub fn get(&self, name: &str) -> Option<&DeviceEntry> {
        self.list.iter().find(|e| e.name == name)
    }
    fn entry(&mut self, name: &str) -> &mut DeviceEntry {
        if let Some(i) = self.list.iter().position(|e| e.name == name) {
            return &mut self.list[i];
        }
        self.list.push(DeviceEntry { name: name.to_string(), ..Default::default() });
        self.list.last_mut().unwrap()
    }
    /// The routing for a device: remembered, or its default.
    pub fn map_for(&self, name: &str, outputs: u16) -> OutputMap {
        self.get(name).and_then(|e| e.map).unwrap_or_else(|| OutputMap::for_device(name, outputs))
    }
    pub fn remember_map(&mut self, name: &str, map: OutputMap) {
        self.entry(name).map = Some(map);
    }
    pub fn answer(&self, name: &str) -> Option<bool> {
        self.get(name).and_then(|e| e.external)
    }
    pub fn remember_answer(&mut self, name: &str, external: bool) {
        self.entry(name).external = Some(external);
    }

    /// One settings line per device: `name<TAB>map<TAB>answer` (map "-" = none; answer
    /// "yes", "no" or "-").
    pub fn lines(&self) -> Vec<String> {
        self.list
            .iter()
            .map(|e| {
                let map = e.map.map(|m| m.encode()).unwrap_or_else(|| "-".into());
                let ans = match e.external {
                    Some(true) => "yes",
                    Some(false) => "no",
                    None => "-",
                };
                format!("{}\t{map}\t{ans}", e.name.replace(['\t', '\n'], " "))
            })
            .collect()
    }
    pub fn load_line(&mut self, line: &str) {
        let mut it = line.split('\t');
        let Some(name) = it.next().filter(|n| !n.is_empty()) else { return };
        let map = it.next().and_then(OutputMap::decode);
        let external = match it.next() {
            Some("yes") => Some(true),
            Some("no") => Some(false),
            _ => None,
        };
        let e = self.entry(name);
        e.map = map;
        e.external = external;
    }
}

// ---- device pick-up ------------------------------------------------------------------------

/// An output device as the device watcher sees it.
#[derive(Clone, Debug, PartialEq)]
pub struct SeenDevice {
    pub host: String,
    pub name: String,
    pub outputs: u16,
}

/// Decides when to offer External mixing: a multichannel device appears (or is there at the
/// first look), Mixing Mode is Internal, and the device has no remembered answer. Each device is
/// offered once per session.
#[derive(Default)]
pub struct Pickup {
    present: Vec<String>,
    offered: Vec<String>,
}

impl Pickup {
    /// A new device list from the watcher: the device to offer External mixing for, if any.
    pub fn step(&mut self, list: &[SeenDevice], mode: MixingMode, mem: &DeviceMemory) -> Option<SeenDevice> {
        let mut offer = None;
        for d in list {
            let appeared = !self.present.contains(&d.name);
            if appeared
                && offer.is_none()
                && mode == MixingMode::Internal
                && d.outputs >= MULTI_MIN
                && mem.answer(&d.name).is_none()
                && !self.offered.contains(&d.name)
            {
                self.offered.push(d.name.clone());
                offer = Some(d.clone());
            }
        }
        self.present = list.iter().map(|d| d.name.clone()).collect();
        offer
    }
}

// ---- HV-047: the Xone:DB2 set up by itself ---------------------------------------------------

/// The user's DB2 set-up (Traktor settings, reference/baseline/laptop/traktor-setup.md): its ASIO
/// driver, External mixing, 48 kHz, 512 frames and `LIVE_LAYOUT` (`OutputMap::for_device`).
pub const DB2_HOST: &str = "ASIO";
pub const DB2_RATE: u32 = 48000;
pub const DB2_BUFFER: u32 = 512;

/// The Xone:DB2's ASIO driver in a device list (its Windows endpoints are stereo only).
pub fn db2_asio(list: &[SeenDevice]) -> Option<&SeenDevice> {
    list.iter().find(|d| d.host.eq_ignore_ascii_case(DB2_HOST) && is_xone_db2(&d.name))
}

/// The audio set-up as it is now, for `AutoSetup`.
#[derive(Clone, Copy, Debug)]
pub struct CurrentSetup<'a> {
    /// The driver in use ("ASIO", "WASAPI").
    pub driver: &'a str,
    /// The chosen Audio Device (None = the system default).
    pub device: Option<&'a str>,
    pub mixing: MixingMode,
}
impl CurrentSetup<'_> {
    /// Is this already the DB2 set-up on `db2`?
    pub fn is_db2_setup(&self, db2: &SeenDevice) -> bool {
        self.driver.eq_ignore_ascii_case(&db2.host) && self.device == Some(db2.name.as_str()) && self.mixing == MixingMode::External
    }
}

/// What `AutoSetup::step` decided.
#[derive(Clone, Debug, PartialEq)]
pub enum AutoStep {
    Nothing,
    /// Set up this DB2 now (its driver, External mixing, 48 kHz, 512 frames, the live routing).
    Apply(SeenDevice),
    /// The DB2 appeared, but the user chose the audio set-up themselves: it stays (said once per
    /// appearance, for the health log).
    KeepUsers(SeenDevice),
}

/// HV-047: the Xone:DB2 is set up by itself while the user has not chosen the audio set-up
/// themselves (a fresh install, or the output device never chosen): when it is there at the
/// start or appears later. Once the user picks something (another device or driver, another
/// routing, Internal mixing) it is never overridden; "Use the Xone:DB2 set-up" hands the choice
/// back. A DB2 already chosen (by the user or by this) comes back after a replug through the audio
/// supervisor, which reopens the chosen device by itself; its routing is the one remembered for it.
#[derive(Default)]
pub struct AutoSetup {
    /// The DB2 was in the last list with its mixer on USB.
    seen: bool,
}

impl AutoSetup {
    /// A device list. `on_usb` says whether the DB2's mixer is plugged in (None: cannot tell,
    /// then a listed driver counts as there; the DB2's ASIO driver is listed without its mixer).
    pub fn step(&mut self, list: &[SeenDevice], on_usb: Option<bool>, by_user: bool, now: CurrentSetup) -> AutoStep {
        let db2 = db2_asio(list).filter(|_| on_usb != Some(false)).cloned();
        let appeared = db2.is_some() && !self.seen;
        self.seen = db2.is_some();
        let Some(db2) = db2 else { return AutoStep::Nothing };
        if by_user {
            return if appeared && !now.is_db2_setup(&db2) { AutoStep::KeepUsers(db2) } else { AutoStep::Nothing };
        }
        if now.is_db2_setup(&db2) { AutoStep::Nothing } else { AutoStep::Apply(db2) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn db2_and_eight_output_cards_get_the_live_layout() {
        for (name, outs) in [("Xone:DB2 USB ASIO driver", 8), ("Speakers (Xone:DB2 WDM Audio 2.9.91.0)", 2), ("Some 8ch card", 8), ("Big 10", 10)] {
            let m = OutputMap::for_device(name, outs);
            // A 1/2, B 5/6, C 3/4, D 7/8 (0-based)
            assert_eq!(m.decks, [pair(0), pair(4), pair(2), pair(6)], "{name}");
            assert_eq!((m.preview, m.send, m.record), (NONE, NONE, NONE));
            assert_eq!(m.master, pair(0));
        }
        assert!(is_xone_db2("XONE DB2") && !is_xone_db2("Xone:DB4") && !is_xone_db2("Speakers (Realtek)"));
        let m4 = OutputMap::for_device("Audio 4", 4);
        assert_eq!(m4.decks, [pair(0), pair(2), pair(0), pair(2)]);
        assert_eq!(m4.monitor, pair(2));
        let m2 = OutputMap::for_device("Speakers", 2);
        assert_eq!(m2.decks, [pair(0); 4]);
        assert_eq!(m2.monitor, NONE);
    }

    #[test]
    fn maps_and_device_memory_round_trip() {
        let mut m = OutputMap::for_device("Xone:DB2 USB ASIO driver", 8);
        m.preview = [Some(6), None];
        m.record = pair(4);
        let t = m.encode();
        // master, monitor, record, decks A-D, preview, send
        assert_eq!(t, "1/2;3/4;5/6;1/2;5/6;3/4;7/8;7/-;-/-");
        assert_eq!(OutputMap::decode(&t), Some(m));
        assert_eq!(OutputMap::decode("1/2;3/4"), None);
        assert_eq!(OutputMap::decode("x/2;3/4;-/-;1/2;5/6;3/4;7/8;-/-;-/-"), None);

        let mut mem = DeviceMemory::default();
        mem.remember_map("Xone:DB2 USB ASIO driver", m);
        mem.remember_answer("Xone:DB2 USB ASIO driver", true);
        mem.remember_answer("Audio 6", false);
        let mut back = DeviceMemory::default();
        for l in mem.lines() {
            back.load_line(&l);
        }
        assert_eq!(back, mem);
        assert_eq!(back.map_for("Xone:DB2 USB ASIO driver", 8), m);
        // not remembered: the default
        assert_eq!(back.map_for("Audio 6", 6), OutputMap::for_device("Audio 6", 6));
        assert_eq!(back.answer("Audio 6"), Some(false));
        assert_eq!(back.answer("Speakers"), None);
    }

    #[test]
    fn put_sums_into_the_pair_and_skips_missing_channels() {
        let mut f = [0.0f32; 4];
        put(&mut f, pair(2), [0.5, -0.5]);
        put(&mut f, pair(2), [0.25, 0.25]);
        put(&mut f, pair(4), [1.0, 1.0]); // the card has only 4 channels
        put(&mut f, [Some(0), None], [0.3, 0.9]);
        assert_eq!(f, [0.3, 0.0, 0.75, -0.25]);
        assert!(uses(pair(2), 3) && !uses(pair(2), 1) && !uses(NONE, 0));
    }

    fn dev(name: &str, outputs: u16) -> SeenDevice {
        SeenDevice { host: "ASIO".into(), name: name.into(), outputs }
    }

    #[test]
    fn a_multichannel_device_appearing_is_offered_once() {
        let mut p = Pickup::default();
        let mut mem = DeviceMemory::default();
        let speakers = dev("Speakers", 2);
        let db2 = dev("Xone:DB2 USB ASIO driver", 8);
        // only stereo cards: nothing to offer
        assert_eq!(p.step(&[speakers.clone()], MixingMode::Internal, &mem), None);
        // the DB2 is plugged in
        assert_eq!(p.step(&[speakers.clone(), db2.clone()], MixingMode::Internal, &mem), Some(db2.clone()));
        // still there: not offered again
        assert_eq!(p.step(&[speakers.clone(), db2.clone()], MixingMode::Internal, &mem), None);
        // unplugged and plugged in again in the same session without an answer: not again
        p.step(&[speakers.clone()], MixingMode::Internal, &mem);
        assert_eq!(p.step(&[speakers.clone(), db2.clone()], MixingMode::Internal, &mem), None);

        // a new session: the remembered "no" holds
        mem.remember_answer(&db2.name, false);
        let mut p = Pickup::default();
        assert_eq!(p.step(&[db2.clone()], MixingMode::Internal, &mem), None);
        // already External: nothing to offer
        let mut p = Pickup::default();
        let fresh = DeviceMemory::default();
        assert_eq!(p.step(&[db2.clone()], MixingMode::External, &fresh), None);
        // present at the first look counts as appearing
        let mut p = Pickup::default();
        assert_eq!(p.step(&[speakers, db2.clone()], MixingMode::Internal, &fresh), Some(db2));
        // a 4-output card counts, a 3-output one does not
        let mut p = Pickup::default();
        assert_eq!(p.step(&[dev("Three", 3)], MixingMode::Internal, &fresh), None);
        assert_eq!(p.step(&[dev("Three", 3), dev("Audio 4", 4)], MixingMode::Internal, &fresh), Some(dev("Audio 4", 4)));
    }

    const DB2: &str = "Xone:DB2 USB ASIO driver";
    fn wasapi(name: &str) -> SeenDevice {
        SeenDevice { host: "WASAPI".into(), name: name.into(), outputs: 2 }
    }
    fn cur(driver: &'static str, device: Option<&'static str>, mixing: MixingMode) -> CurrentSetup<'static> {
        CurrentSetup { driver, device, mixing }
    }

    #[test]
    fn a_fresh_install_sets_up_the_db2_when_it_is_there_or_appears() {
        let speakers = wasapi("Speakers (Realtek)");
        let db2 = dev(DB2, 8);
        let fresh = cur("WASAPI", None, MixingMode::Internal);
        // at the start with the mixer on USB: the DB2's ASIO driver, External, its routing
        let mut a = AutoSetup::default();
        assert_eq!(a.step(&[speakers.clone(), wasapi("Speakers (Xone:DB2 WDM Audio)"), db2.clone()], Some(true), false, fresh), AutoStep::Apply(db2.clone()));
        let m = OutputMap::for_device(DB2, 8);
        assert_eq!(m.decks, [pair(0), pair(4), pair(2), pair(6)], "A 1/2, B 5/6, C 3/4, D 7/8");
        // once set up, nothing more (and nothing on later lists)
        let done = cur("ASIO", Some(DB2), MixingMode::External);
        assert_eq!(a.step(&[speakers.clone(), db2.clone()], Some(true), false, done), AutoStep::Nothing);

        // started without it: its ASIO driver is listed, but the mixer is not on USB
        let mut a = AutoSetup::default();
        assert_eq!(a.step(&[speakers.clone(), db2.clone()], Some(false), false, fresh), AutoStep::Nothing);
        assert_eq!(a.step(&[speakers.clone()], None, false, fresh), AutoStep::Nothing);
        // plugged in later: set up by itself
        assert_eq!(a.step(&[speakers.clone(), db2.clone()], Some(true), false, fresh), AutoStep::Apply(db2.clone()));
        // only its Windows endpoint (stereo), or no ASIO in this build: nothing to set up
        let mut a = AutoSetup::default();
        assert_eq!(a.step(&[speakers.clone(), wasapi("Speakers (Xone:DB2 WDM Audio)")], Some(true), false, fresh), AutoStep::Nothing);
    }

    #[test]
    fn the_users_own_choice_is_never_overridden() {
        let speakers = wasapi("Speakers (Realtek)");
        let db2 = dev(DB2, 8);
        for users in [
            cur("WASAPI", Some("Speakers (Realtek)"), MixingMode::Internal),
            cur("ASIO", Some(DB2), MixingMode::Internal),
            cur("ASIO", Some("Some 8ch card"), MixingMode::External),
        ] {
            let mut a = AutoSetup::default();
            // said once when the DB2 appears, never applied
            assert_eq!(a.step(&[speakers.clone(), db2.clone()], Some(true), true, users), AutoStep::KeepUsers(db2.clone()), "{users:?}");
            assert_eq!(a.step(&[speakers.clone(), db2.clone()], Some(true), true, users), AutoStep::Nothing);
            // unplugged and plugged in again: said again, still not applied
            assert_eq!(a.step(&[speakers.clone(), db2.clone()], Some(false), true, users), AutoStep::Nothing);
            assert_eq!(a.step(&[speakers.clone(), db2.clone()], Some(true), true, users), AutoStep::KeepUsers(db2.clone()));
        }
        // the user chose the DB2 set-up themselves: nothing to say
        let mut a = AutoSetup::default();
        assert_eq!(a.step(&[db2.clone()], Some(true), true, cur("ASIO", Some(DB2), MixingMode::External)), AutoStep::Nothing);
        // "Use the Xone:DB2 set-up" gives the choice back: applied at the next look
        assert_eq!(a.step(&[db2.clone()], Some(true), false, cur("ASIO", Some(DB2), MixingMode::Internal)), AutoStep::Apply(db2));
    }

    #[test]
    fn a_replugged_db2_keeps_its_saved_set_up() {
        // the DB2 set up (by itself or by the user) with a routing the user changed: unplugged and
        // plugged in again, nothing is re-applied, and its remembered routing is the one used
        let db2 = dev(DB2, 8);
        let mut mem = DeviceMemory::default();
        let mut mine = OutputMap::for_device(DB2, 8);
        mine.decks[0] = pair(2);
        mine.decks[2] = pair(0);
        mem.remember_map(DB2, mine);
        let set = cur("ASIO", Some(DB2), MixingMode::External);
        for by_user in [false, true] {
            let mut a = AutoSetup::default();
            for on_usb in [Some(true), Some(false), Some(false), Some(true), Some(false), Some(true)] {
                assert_eq!(a.step(&[db2.clone()], on_usb, by_user, set), AutoStep::Nothing);
            }
        }
        assert_eq!(mem.map_for(DB2, 8), mine);
    }
}

/// The engine in External mode and the routing matrix (engine.rs render_block).
#[cfg(test)]
mod engine_tests {
    use super::*;
    use crate::engine::{Engine, Routing, XfSide};
    use crate::track::Track;
    use std::sync::Arc;

    const SR: f32 = 48000.0;
    const CH: usize = 8;

    /// A track of `secs` seconds whose frames come from `f`.
    fn track(f: impl Fn(usize) -> (f32, f32)) -> Arc<Track> {
        let frames = 48000 * 10;
        let mut data = Vec::with_capacity(frames * 2);
        for i in 0..frames {
            let (l, r) = f(i);
            data.push(l);
            data.push(r);
        }
        Arc::new(Track {
            title: "test".into(),
            artist: String::new(),
            sr: 48000,
            data,
            frames,
            bpm: 120.0,
            grid_offset: 0.0,
            auto_bpm: 120.0,
            auto_grid: 0.0,
            stream: None, wave: vec![[0.0; 6]; frames / crate::track::WAVE_HOP + 1],
            key: None,
        })
    }
    /// One level: `l` on the left, `r` on the right.
    fn dc(l: f32, r: f32) -> Arc<Track> {
        track(|_| (l, r))
    }
    fn tone(amp: f32) -> Arc<Track> {
        track(|i| {
            let v = amp * (2.0 * std::f32::consts::PI * 220.0 * i as f32 / SR).sin();
            (v, v)
        })
    }

    /// Decks A-D with their own levels (left +, right -), External mode, the DB2's routing.
    fn ext_engine() -> Engine {
        let mut e = Engine::new(SR);
        e.mixing = MixingMode::External;
        e.outputs = OutputMap::for_device("Xone:DB2 USB ASIO driver", 8);
        for (d, lv) in [0.1f32, 0.2, 0.3, 0.4].into_iter().enumerate() {
            e.decks[d].load(dc(lv, -lv), Some(d));
            e.decks[d].playing = true;
        }
        e
    }
    /// The last frame after `blocks` blocks of 512 frames.
    fn last_frame(e: &mut Engine, ch: usize, blocks: usize) -> Vec<f32> {
        let mut buf = vec![0.0f32; 512 * ch];
        for _ in 0..blocks {
            e.render(&mut buf, ch);
        }
        buf[buf.len() - ch..].to_vec()
    }
    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-3
    }

    #[test]
    fn the_preview_player_needs_output_preview_or_output_monitor() {
        let db2 = OutputMap::for_device("Xone:DB2 USB ASIO driver", 8);
        // External: unassigned until the user picks a pair, then any pair, also a deck's
        let why = preview_unassigned(MixingMode::External, Routing::Off, &db2);
        assert!(why.is_some_and(|w| w.contains("Output Preview")), "{why:?}");
        assert_eq!(db2.preview, NONE, "not assigned by default");
        let mut m = db2;
        m.preview = m.decks[1];
        assert_eq!(preview_unassigned(MixingMode::External, Routing::Off, &m), None);
        assert_eq!(preview_unassigned(MixingMode::External, Routing::Device, &db2), None, "a headphone device takes it too");
        // Internal: Output Monitor
        let why = preview_unassigned(MixingMode::Internal, Routing::Off, &db2);
        assert!(why.is_some_and(|w| w.contains("Output Monitor")), "{why:?}");
        for r in [Routing::Outputs34, Routing::Split, Routing::Device] {
            assert_eq!(preview_unassigned(MixingMode::Internal, r, &db2), None);
        }
        assert_eq!(m.external_mut().map(|(n, _)| n), ["Output Deck A", "Output Deck B", "Output Deck C", "Output Deck D", "Output Preview", "Output FX Return"]);
    }

    #[test]
    fn the_loop_recorder_records_the_external_input_and_plays_to_output_send() {
        use crate::looprec::{Source, State};
        let mut e = ext_engine();
        for d in 0..4 {
            e.decks[d].playing = false;
        }
        e.outputs.send = [Some(2), Some(3)];
        let (mut tx, rx) = crate::recorder::lr_ring(48000);
        e.ext_ring = Some(rx);
        e.looprec.source = Source::Ext;
        e.looprec.size = 1;
        e.looprec.rec_latency = 0.0;
        e.looprec.record_button(120.0, SR);
        assert!(matches!(e.looprec.state, State::Armed | State::Recording), "it starts on the clock's bar line");
        // one beat at 120 bpm = 24000 frames; the input callback's pair: left +0.5, right -0.5
        let mut buf = vec![0.0f32; 512 * CH];
        let mut played = vec![0.0f32; CH];
        for block in 0..60 {
            for _ in 0..512 {
                let _ = tx.push(0.5);
                let _ = tx.push(-0.5);
            }
            e.render(&mut buf, CH);
            if block >= 50 {
                played = buf[buf.len() - CH..].to_vec();
            }
        }
        assert_eq!(e.looprec.state, State::Ready, "the beat is recorded");
        // dry/wet 50 %: the loop at full level on Output Send, nothing on the others
        assert!(near(played[2], 0.5) && near(played[3], -0.5), "{played:?}");
        assert!(near(played[0], 0.0) && near(played[4], 0.0) && near(played[6], 0.0), "{played:?}");
    }

    #[test]
    fn the_loop_follows_the_main_knob_like_the_decks_in_external_mixing() {
        // rc.64 sitting: the decks' outputs carry the MAIN knob's gain (unity at the centre) and the loop did not, so a MAIN knob
        // above the centre made the loop quieter than the decks. Now loop and deck keep one ratio at any MAIN position.
        use crate::looprec::{Source, State};
        let mut ratios = Vec::new();
        for master in [0.5f32, 0.75, 0.35] {
            let mut e = ext_engine();
            for d in 1..4 {
                e.decks[d].playing = false;
            }
            e.ext.master_vol = true;
            e.ext.limiter = false; // the ratio is measured before any limiting
            e.master_vol = master;
            e.outputs.send = [Some(2), Some(3)];
            let (mut tx, rx) = crate::recorder::lr_ring(48000);
            e.ext_ring = Some(rx);
            e.looprec.source = Source::Ext;
            e.looprec.size = 1;
            e.looprec.rec_latency = 0.0;
            e.looprec.record_button(120.0, SR);
            let mut buf = vec![0.0f32; 512 * CH];
            let mut played = vec![0.0f32; CH];
            for block in 0..60 {
                for _ in 0..512 {
                    let _ = tx.push(0.5);
                    let _ = tx.push(-0.5);
                }
                e.render(&mut buf, CH);
                if block >= 50 {
                    played = buf[buf.len() - CH..].to_vec();
                }
            }
            assert_eq!(e.looprec.state, State::Ready);
            // deck A (0.1 on 1/2) and the loop (0.5 on the send pair 3/4), both after the MAIN knob
            let g = crate::engine::knob_gain(master);
            assert!(near(played[0], 0.1 * g), "the deck carries the MAIN gain: {} for {}", played[0], 0.1 * g);
            ratios.push(played[2] / played[0]);
        }
        assert!(ratios.iter().all(|r| (r - ratios[0]).abs() < 0.02 * ratios[0]), "loop against deck at MAIN 0.5, 0.75 and 0.35: {ratios:?}");
    }

    #[test]
    fn the_loop_cannot_clip_or_get_louder_than_the_decks_with_main_up_and_the_limiter_on() {
        // rc.64 sitting: MAIN fully up (+12 dB on the decks), the user's loop GAIN +6 dB, autogain and the Ext limiter on: the
        // loop goes through the same MAIN stage and a limiter of the decks' kind, so it stays inside full scale
        use crate::looprec::{Source, State};
        for master in [0.5f32, 1.0] {
            let mut e = ext_engine();
            for d in 1..4 {
                e.decks[d].playing = false;
            }
            e.ext.master_vol = true;
            e.ext.limiter = true;
            e.master_vol = master;
            e.outputs.send = [Some(2), Some(3)];
            let (mut tx, rx) = crate::recorder::lr_ring(48000);
            e.ext_ring = Some(rx);
            e.looprec.source = Source::Ext;
            e.looprec.size = 1;
            e.looprec.rec_latency = 0.0;
            e.looprec.gain_db = 6.0;
            e.looprec.record_button(120.0, SR);
            let mut buf = vec![0.0f32; 512 * CH];
            let mut peak = 0.0f32;
            for block in 0..60 {
                for _ in 0..512 {
                    let _ = tx.push(0.5);
                    let _ = tx.push(-0.5);
                }
                e.render(&mut buf, CH);
                if block >= 30 {
                    for f in buf.chunks(CH) {
                        peak = peak.max(f[2].abs()).max(f[3].abs());
                    }
                }
            }
            assert_eq!(e.looprec.state, State::Ready);
            eprintln!("MAIN {master}: loop peak {peak}");
            assert!(peak <= 1.0 + 1e-3, "MAIN {master}: the loop stays inside full scale: {peak}");
            if master == 0.5 {
                // at the centre nothing is limited: 0.5 x GAIN +6 dB
                assert!(peak > 0.9 && peak <= 1.0 + 1e-3, "{peak}");
            } else {
                assert!(peak > 0.9, "and it is as loud as the limiter allows: {peak}");
            }
        }
    }

    /// A click track (120 BPM grid, a 20 ms burst on every beat) of `secs` seconds.
    fn click_track(secs: usize) -> Arc<Track> {
        let frames = 48000 * secs;
        let mut data = Vec::with_capacity(frames * 2);
        let beat = 24000usize;
        for i in 0..frames {
            let p = i % beat;
            let v = if p < 960 { 0.4 * (2.0 * std::f32::consts::PI * 880.0 * p as f32 / SR).sin() } else { 0.0 };
            data.push(v);
            data.push(v);
        }
        Arc::new(Track { title: "clicks".into(), artist: String::new(), sr: 48000, data, frames, bpm: 120.0, grid_offset: 0.0, auto_bpm: 120.0, auto_grid: 0.0, stream: None, wave: vec![[0.0; 6]; frames / crate::track::WAVE_HOP + 1], key: None })
    }

    /// Onsets (frame of the first sample over the threshold after at least 0.1 s of quiet) of one channel.
    fn onsets(x: &[f32]) -> Vec<usize> {
        let mut out = Vec::new();
        let mut quiet = 10_000usize;
        for (i, v) in x.iter().enumerate() {
            if v.abs() > 0.05 {
                if quiet >= 4800 {
                    out.push(i);
                }
                quiet = 0;
            } else {
                quiet += 1;
            }
        }
        out
    }

    /// The user's setup (HV-147): source Ext through the mixer's return, deck A not synced and pitched by `pitch`, no tempo master.
    /// Records the loop from deck A at block 40, runs `secs` seconds calling `hook(block, engine)` before every block, and
    /// returns the deck's and the loop's outputs and the engine.
    fn lock_scene(secs: usize, pitch: f64, mut hook: impl FnMut(usize, &mut Engine)) -> (Vec<f32>, Vec<f32>, Engine) {
        use crate::looprec::Source;
        let mut e = ext_engine();
        for d in 1..4 {
            e.decks[d].playing = false;
        }
        e.decks[0].load(click_track(secs + 20), Some(0));
        e.decks[0].tempo = (pitch * 100.0 / e.decks[0].range as f64) as f32;
        e.decks[0].sync = false;
        e.decks[0].playing = true;
        e.auto_master = false;
        e.master_deck = None;
        e.ext.master_vol = false;
        e.ext.limiter = false;
        e.outputs.send = [Some(2), Some(3)];
        let (mut tx, rx) = crate::recorder::lr_ring(96000);
        e.ext_ring = Some(rx);
        e.looprec.source = Source::Ext;
        e.looprec.size = 4;
        e.looprec.rec_latency = 512.0 / 48.0; // the return comes back one block (512 frames) late: the test's loop-back through the ring
        e.looprec.dry_wet = 1.0;
        e.looprec.gain_user = true;
        e.looprec.gain_db = 0.0;
        let mut buf = vec![0.0f32; 512 * CH];
        let (mut deck_out, mut loop_out) = (Vec::new(), Vec::new());
        for block in 0..(secs * 48000 / 512) {
            if block == 40 {
                e.loop_record(e.master_bpm(), SR);
            }
            hook(block, &mut e);
            e.render(&mut buf, CH);
            for f in buf.chunks(CH) {
                // the mixer's return: the deck's output into the Ext input
                let _ = tx.push(f[0]);
                let _ = tx.push(f[1]);
                deck_out.push(f[0]);
                loop_out.push(f[2]);
            }
        }
        (deck_out, loop_out, e)
    }

    /// How far (frames) each click of `loop_out` after `from` is from the nearest click of `deck_out`: (the worst, how many).
    fn click_gap(deck_out: &[f32], loop_out: &[f32], from: usize, to: usize) -> (i64, usize) {
        let d = onsets(deck_out);
        let (mut worst, mut n) = (0i64, 0usize);
        for &t in onsets(loop_out).iter().filter(|&&t| t > from && t < to) {
            let nearest = d.iter().map(|&x| x as i64 - t as i64).min_by_key(|v| v.abs()).unwrap();
            worst = worst.max(nearest.abs());
            n += 1;
        }
        (worst, n)
    }

    #[test]
    fn the_loop_stays_on_its_source_decks_beat_grid_unsynced_and_pitched() {
        // HV-147 (3): within 1 ms of the source deck's beat grid over 5 minutes, deck A unsynced and pitched +3 % (the Master Clock
        // would drift away from it), and again at -3 %
        for pitch in [0.03, -0.03] {
            let secs = 300usize;
            let (deck_out, loop_out, e) = lock_scene(secs, pitch, |_, _| {});
            assert_eq!(e.looprec.lock_deck, 0, "the loop locked to deck A");
            assert!(!e.looprec.lock_lost);
            let (worst, n) = click_gap(&deck_out, &loop_out, 10 * 48000, usize::MAX);
            eprintln!("pitch {pitch:+}: {n} loop clicks over {secs} s, the worst {worst} frames ({:.2} ms)", worst as f64 / 48.0);
            assert!(n > 300 && worst <= 48, "pitch {pitch}: within 1 ms of deck A's beat grid for {secs} s: worst {worst} frames");
        }
    }

    #[test]
    fn a_bend_on_the_source_deck_moves_the_loop_with_it() {
        // HV-147 (3): a nudge or pitch bend on deck A (here +4 % for 3 s, twice) is followed by the loop
        let (deck_out, loop_out, _e) = lock_scene(90, 0.03, |block, e| {
            let s = block * 512 / 48000;
            e.decks[0].bend = if (30..33).contains(&s) || (60..63).contains(&s) { 0.04 } else { 0.0 };
        });
        let (worst, n) = click_gap(&deck_out, &loop_out, 10 * 48000, usize::MAX);
        eprintln!("bend: {n} loop clicks, the worst {worst} frames ({:.2} ms)", worst as f64 / 48.0);
        // the loop is read through the key lock while the deck bends: a couple of ms of its latency are allowed, never a beat of drift
        assert!(n > 80 && worst <= 4 * 48, "the loop follows the bend: worst {worst} frames");
    }

    #[test]
    fn the_loop_goes_to_the_master_clock_without_a_jump_when_its_source_deck_stops() {
        // HV-147 (4): deck A stops: the loop goes on at the tempo it had, no jump (its clicks keep the same spacing), and says so
        let (_deck_out, loop_out, e) = lock_scene(60, 0.03, |block, e| {
            if block * 512 / 48000 == 30 {
                e.decks[0].playing = false;
            }
        });
        assert_eq!(e.looprec.lock_deck, -1);
        assert!(e.looprec.lock_lost, "the panel says the loop fell back to the clock");
        let l = onsets(&loop_out);
        let beat = 24000.0 / 1.03; // frames per beat at +3 %
        let gaps: Vec<f64> = l.windows(2).filter(|w| w[0] > 20 * 48000 && w[1] < 58 * 48000).map(|w| (w[1] - w[0]) as f64).collect();
        assert!(gaps.len() > 30);
        assert!(gaps.iter().all(|g| (g - beat).abs() < 48.0), "no jump and no change of tempo when the source stopped: {:?}", gaps.iter().fold((f64::MAX, 0.0f64), |a, g| (a.0.min(*g), a.1.max(*g))));
    }

    #[test]
    fn the_source_deck_is_the_one_playing_the_tempo_master_or_the_loudest() {
        // HV-147 (5)
        let mut e = ext_engine();
        for d in 0..4 {
            e.decks[d].playing = false;
        }
        assert_eq!(e.loop_source_deck(), None, "no deck playing: the Master Clock");
        e.decks[1].playing = true;
        assert_eq!(e.loop_source_deck(), Some(1), "the one playing");
        e.decks[3].playing = true;
        e.decks[1].meter = 0.2;
        e.decks[3].meter = 0.7;
        assert_eq!(e.loop_source_deck(), Some(3), "several playing, no master: the loudest by its own output");
        e.master_deck = Some(1);
        assert_eq!(e.loop_source_deck(), Some(1), "several playing: the tempo master");
    }

    #[test]
    fn a_test_tone_plays_on_its_pair_only_and_ends_by_itself() {
        // HV-149: the guide's tone on one output pair: nothing on the other channels, then it is gone
        let mut e = ext_engine();
        for d in 0..4 {
            e.decks[d].playing = false;
        }
        e.tone = Some(crate::testtone::Tone::new([Some(4), Some(5)]));
        let mut buf = vec![0.0f32; 512 * CH];
        let mut peak = [0.0f32; CH];
        for _ in 0..(3 * 48000 / 512) {
            e.render(&mut buf, CH);
            for f in buf.chunks(CH) {
                for c in 0..CH {
                    peak[c] = peak[c].max(f[c].abs());
                }
            }
        }
        assert!(peak[4] > 0.05 && peak[4] <= crate::testtone::LEVEL + 1e-4, "left of the pair: {:?}", peak);
        assert!(peak[5] > 0.05 && peak[5] <= crate::testtone::LEVEL + 1e-4, "right of the pair: {:?}", peak);
        for c in [0, 1, 2, 3, 6, 7] {
            assert!(peak[c] < 1e-6, "channel {c} stays silent: {:?}", peak);
        }
        assert!(e.tone.is_none(), "the tone ended by itself");
    }

    #[test]
    fn the_loop_output_choices_each_pick_their_pair_and_warn_when_a_deck_channel_is_shared() {
        // HV-155 on the user's rig: A 1/2, B 5/6, C 3/4, D 7/8, main 1/2, no Output Send
        let map = OutputMap::for_device("Xone:DB2 USB ASIO driver", 8);
        let pair = |a: u8, b: u8| [Some(a), Some(b)];
        // as now: the main pair, which is deck A's channel: shared (the 1b finding)
        assert_eq!(loop_pair(LoopOutput::AsNow, &map, -1), pair(0, 1));
        assert_eq!(loop_shared_deck(LoopOutput::AsNow, &map, -1), Some(0));
        // with an Output Send set, as now means the send
        let mut with_send = map;
        with_send.send = pair(6, 7);
        assert_eq!(loop_pair(LoopOutput::AsNow, &with_send, -1), pair(6, 7));
        assert_eq!(loop_shared_deck(LoopOutput::AsNow, &with_send, -1), Some(3));
        // share with deck B / D
        assert_eq!(loop_pair(LoopOutput::Deck(1), &map, -1), pair(4, 5));
        assert_eq!(loop_shared_deck(LoopOutput::Deck(3), &map, -1), Some(3));
        // follow the source deck (HV-147): its channel; the Master Clock: as now
        assert_eq!(loop_pair(LoopOutput::Source, &map, 2), pair(2, 3));
        assert_eq!(loop_shared_deck(LoopOutput::Source, &map, 2), Some(2));
        assert_eq!(loop_pair(LoopOutput::Source, &map, -1), pair(0, 1));
        // its own channel: a pair no deck uses: no warning
        let mut own = map;
        own.decks[3] = NONE;
        assert_eq!(loop_shared_deck(LoopOutput::Own(pair(6, 7)), &own, -1), None);
        assert_eq!(loop_shared_deck(LoopOutput::Own(pair(2, 3)), &map, -1), Some(2), "an own pair that a deck uses is shared too");
        // a free pair: none on the user's mixer (four decks, four pairs); one on a ten-output card
        assert_eq!(free_pair(&map, 8), None);
        assert_eq!(free_pair(&map, 10), Some(pair(8, 9)));
        // the saved key reads back
        for sel in [LoopOutput::AsNow, LoopOutput::Own(pair(8, 9)), LoopOutput::Deck(2), LoopOutput::Source] {
            assert_eq!(LoopOutput::from_key(&sel.key()), sel);
        }
        assert_eq!(LoopOutput::from_key("deck:9"), LoopOutput::AsNow, "garbage falls back to as now");
    }

    #[test]
    fn the_preview_plays_on_output_preview_even_on_a_decks_pair() {
        let mut e = ext_engine();
        e.cue_vol = 1.0;
        e.preview = Some(dc(0.25, 0.25));
        e.preview_playing = true;
        // unassigned: heard nowhere
        let f = last_frame(&mut e, CH, 2);
        assert!(near(f[4], 0.2) && near(f[5], -0.2), "{f:?}");
        // on deck B's pair 5/6: summed with deck B there, nothing elsewhere
        e.outputs.preview = e.outputs.decks[1];
        let with = last_frame(&mut e, CH, 2);
        assert!(with[4] > 0.2 + 1e-3 && with[5] > -0.2 + 1e-3, "{with:?}");
        assert!(near(with[0], 0.1) && near(with[2], 0.3) && near(with[6], 0.4), "{with:?}");
    }

    #[test]
    fn each_deck_reaches_its_own_pair_on_an_eight_channel_card() {
        let mut e = ext_engine();
        let f = last_frame(&mut e, CH, 4);
        // the user's live layout: A 1/2, C 3/4, B 5/6, D 7/8
        let want = [0.1, -0.1, 0.3, -0.3, 0.2, -0.2, 0.4, -0.4];
        for c in 0..CH {
            assert!(near(f[c], want[c]), "channel {}: {} want {}\n{f:?}", c + 1, f[c], want[c]);
        }
        // every frame, not only the last: right sample on the right channel
        let mut buf = vec![0.0f32; 512 * CH];
        e.render(&mut buf, CH);
        for fr in buf.chunks(CH) {
            assert!(fr.iter().zip(want.iter()).all(|(a, b)| near(*a, *b)), "{fr:?}");
        }
        // a deck that is not routed is not heard anywhere; unused channels stay silent
        e.outputs.decks[3] = NONE;
        e.outputs.decks[1] = [Some(4), None];
        let f = last_frame(&mut e, CH, 2);
        assert!(near(f[4], 0.2) && f[5] == 0.0 && f[6] == 0.0 && f[7] == 0.0, "{f:?}");
        // two decks on one pair are summed
        e.outputs.decks[2] = pair(0);
        let f = last_frame(&mut e, CH, 2);
        assert!(near(f[0], 0.4) && near(f[1], -0.4) && f[2] == 0.0 && f[3] == 0.0, "{f:?}");
        // a stereo card: pairs past its channels are skipped
        let mut e = ext_engine();
        let f = last_frame(&mut e, 2, 3);
        assert!(near(f[0], 0.1) && near(f[1], -0.1), "{f:?}");
    }

    #[test]
    fn external_bypasses_the_internal_mixer_but_keeps_gain_and_deck_fx() {
        let mut e = ext_engine();
        e.ext.limiter = false;
        // the internal mixer all the way down: faders, crossfader, EQ kills, filter, MAIN
        for d in e.decks.iter_mut() {
            d.volume = 0.0;
            d.kill = [true; 3];
            d.eq = [0.0; 3];
            d.mfx_on = true;
            d.filter = 0.05;
            d.pan = 0.0;
            d.xf_side = XfSide::Right;
            d.cue_phones = true;
        }
        e.xfader = -1.0;
        e.master_vol = 0.0;
        e.routing = Routing::Outputs34;
        let f = last_frame(&mut e, CH, 4);
        assert!(near(f[0], 0.1) && near(f[1], -0.1) && near(f[4], 0.2) && near(f[6], 0.4), "{f:?}");
        // the same settings mixing internally: silence
        e.mixing = MixingMode::Internal;
        let f = last_frame(&mut e, CH, 4);
        assert!(f.iter().all(|x| x.abs() < 1e-4), "{f:?}");
        e.mixing = MixingMode::External;

        // autogain: the track's analysed gain (the GAIN knob is not used)
        e.decks[0].auto_gain_db = Some(-6.0);
        e.decks[0].gain = 1.0;
        let f = last_frame(&mut e, CH, 4);
        assert!(near(f[0], 0.1 * 0.5012), "{f:?}");
        e.ext.autogain = false;
        let f = last_frame(&mut e, CH, 4);
        assert!(near(f[0], 0.1), "{f:?}");
        // Enable EQ + GAIN brings the channel EQ back (all bands killed: silent) ...
        e.ext.eq_gain = true;
        let f = last_frame(&mut e, CH, 8);
        assert!(f[0].abs() < 1e-3, "{f:?}");
        // ... and Enable Master Volume Control the MAIN knob
        e.ext.eq_gain = false;
        e.ext.master_vol = true;
        let f = last_frame(&mut e, CH, 4);
        assert!(f.iter().all(|x| x.abs() < 1e-6), "{f:?}");
        e.ext.master_vol = false;
        // headroom lowers each deck output
        e.ext.headroom_db = -6.0;
        let f = last_frame(&mut e, CH, 4);
        assert!(near(f[4], 0.2 * 0.5012), "{f:?}");

        // deck FX stay: a delay on deck A's insert changes its output, deck B's stays clean
        let mut e = Engine::new(SR);
        e.mixing = MixingMode::External;
        e.outputs = OutputMap::for_device("Xone:DB2", 8);
        e.ext.limiter = false;
        e.decks[0].load(tone(0.3), Some(0));
        e.decks[1].load(tone(0.3), Some(1));
        for d in 0..2 {
            e.decks[d].playing = true;
            e.decks[d].volume = 0.0;
        }
        e.decks[0].fx[0] = true;
        e.fx.units[0].on = true;
        e.fx.select(0, 0, crate::fx::FxKind::Delay);
        e.fx.units[0].dw = 1.0;
        e.fx_prepare();
        let mut buf = vec![0.0f32; 512 * CH];
        let mut diff = 0.0f32;
        for _ in 0..40 {
            e.render(&mut buf, CH);
            for fr in buf.chunks(CH) {
                diff = diff.max((fr[0] - fr[4]).abs());
            }
        }
        assert!(diff > 0.05, "deck A's effect is not heard ({diff})");
        assert!(buf.chunks(CH).any(|fr| fr[4].abs() > 0.2), "deck B is silent");
    }

    #[test]
    fn each_deck_output_has_its_own_limiter() {
        for t in crate::mixer::LIMITER_TYPES {
            let mut e = Engine::new(SR);
            e.mixing = MixingMode::External;
            e.outputs = OutputMap::for_device("Xone:DB2", 8);
            e.ext.limiter_type = t;
            e.ext.eq_gain = true; // the GAIN knob acts
            e.decks[0].load(tone(0.9), Some(0));
            e.decks[1].load(tone(0.1), Some(1));
            for d in 0..2 {
                e.decks[d].playing = true;
            }
            e.decks[0].gain = 1.0; // +12 dB: far past full scale
            let mut buf = vec![0.0f32; 512 * CH];
            let (mut pa, mut pb) = (0.0f32, 0.0f32);
            for b in 0..40 {
                e.render(&mut buf, CH);
                if b >= 4 {
                    for fr in buf.chunks(CH) {
                        pa = pa.max(fr[0].abs());
                        pb = pb.max(fr[4].abs());
                    }
                }
            }
            assert!(pa <= 1.0 + 1e-5 && pa > 0.8, "{t:?}: deck A {pa}");
            // deck B's limiter has nothing to do: it keeps its level (the Maximizer adds its boost)
            let boost = if t == LimiterType::Maximizer { 10f32.powf(e.max_boost_db / 20.0) } else { 1.0 };
            assert!((pb - 0.1 * boost).abs() < 0.01, "{t:?}: deck B {pb}");
            // limiter off: deck A goes past full scale
            e.ext.limiter = false;
            let mut p = 0.0f32;
            for _ in 0..10 {
                e.render(&mut buf, CH);
                p = p.max(buf.chunks(CH).fold(0.0f32, |m, fr| m.max(fr[0].abs())));
            }
            assert!(p > 1.5, "{t:?}: limiter off must not limit ({p})");
        }
    }

    /// Every frame of `blocks` blocks of 512 frames.
    fn frames(e: &mut Engine, ch: usize, blocks: usize) -> Vec<f32> {
        let mut all = Vec::with_capacity(512 * ch * blocks);
        let mut buf = vec![0.0f32; 512 * ch];
        for _ in 0..blocks {
            e.render(&mut buf, ch);
            all.extend_from_slice(&buf);
        }
        all
    }

    #[test]
    fn external_options_off_pass_each_deck_bit_exact() {
        // a loud, changing signal (past full scale, different on each side)
        let src = track(|i| {
            let t = i as f32 / SR;
            (1.5 * (2.0 * std::f32::consts::PI * 97.0 * t).sin(), -0.7 * (2.0 * std::f32::consts::PI * 1013.0 * t).cos())
        });
        let mut e = Engine::new(SR);
        e.mixing = MixingMode::External;
        e.outputs = OutputMap::for_device("Xone:DB2 USB ASIO driver", 8);
        e.ext = ExtOptions { autogain: false, limiter: false, ..ExtOptions::default() };
        e.decks[1].load(src.clone(), Some(0));
        e.decks[1].playing = true;
        // the internal mixer's controls are nowhere in the signal
        e.decks[1].gain = 0.9;
        e.decks[1].eq = [0.1, 0.9, 0.3];
        e.decks[1].mfx_on = true;
        e.decks[1].filter = 0.9;
        e.decks[1].volume = 0.2;
        e.master_vol = 0.1;
        // the limiter switched off leaves no trace of its type or the Maximizer's boost
        e.ext.limiter_type = crate::mixer::LimiterType::Maximizer;
        e.max_boost_db = crate::mixer::MAX_BOOST_DB;
        let out = frames(&mut e, CH, 8);
        // deck B on 5/6: the track's own samples, bit for bit, nothing on the other channels
        for (n, fr) in out.chunks(CH).enumerate() {
            assert_eq!(fr[4].to_bits(), src.data[2 * n].to_bits(), "frame {n}: {} vs {}", fr[4], src.data[2 * n]);
            assert_eq!(fr[5].to_bits(), src.data[2 * n + 1].to_bits(), "frame {n}");
            assert!(fr.iter().enumerate().all(|(c, x)| c == 4 || c == 5 || *x == 0.0), "frame {n}: {fr:?}");
        }
        // Master Volume Control at 0 dB (the knob's middle) and headroom None are bit exact too
        let mut e2 = Engine::new(SR);
        e2.mixing = MixingMode::External;
        e2.outputs = e.outputs;
        e2.ext = ExtOptions { autogain: false, limiter: false, master_vol: true, ..ExtOptions::default() };
        e2.master_vol = 0.5;
        e2.decks[1].load(src.clone(), Some(0));
        e2.decks[1].playing = true;
        let out2 = frames(&mut e2, CH, 8);
        assert!(out.iter().zip(out2.iter()).all(|(a, b)| a.to_bits() == b.to_bits()));
    }

    #[test]
    fn external_master_volume_eq_gain_and_mixer_fx_act_only_when_enabled() {
        let mut e = ext_engine();
        e.ext.limiter = false;
        e.ext.autogain = false;
        // MAIN at a quarter: -12 dB on every deck output once Master Volume Control is on
        e.master_vol = 0.25;
        let f = last_frame(&mut e, CH, 2);
        assert!(near(f[0], 0.1) && near(f[6], 0.4), "off: {f:?}");
        e.ext.master_vol = true;
        let f = last_frame(&mut e, CH, 2);
        let want = [0.1, -0.1, 0.3, -0.3, 0.2, -0.2, 0.4, -0.4];
        for c in 0..CH {
            assert!(near(f[c], want[c] * 0.25), "channel {}: {f:?}", c + 1);
        }
        e.ext.master_vol = false;
        // GAIN at a quarter (-12 dB): only with EQ + GAIN, and only on its own deck
        e.decks[2].gain = 0.25;
        let f = last_frame(&mut e, CH, 2);
        assert!(near(f[2], 0.3), "off: {f:?}");
        e.ext.eq_gain = true;
        let f = last_frame(&mut e, CH, 8);
        assert!((f[2] - 0.3 * 0.25).abs() < 0.01 && near(f[0], 0.1), "on: {f:?}");
        e.ext.eq_gain = false;
        // the Filter Mixer FX (high-pass: takes out the steady level) only with Enable Mixer FX
        e.decks[3].mfx_on = true;
        e.decks[3].mfx_sel = 0;
        e.decks[3].filter = 1.0;
        let f = last_frame(&mut e, CH, 4);
        assert!(near(f[6], 0.4), "off: {f:?}");
        e.ext.mixer_fx = true;
        let f = last_frame(&mut e, CH, 40);
        assert!(f[6].abs() < 0.02 && near(f[4], 0.2), "on: {f:?}");
    }

    #[test]
    fn external_maximizer_lifts_each_deck_never_clips_and_feeds_the_meter() {
        use crate::mixer::{DEFAULT_CEILING_DB, LimiterType, MAX_BOOST_DB};
        let mut e = Engine::new(SR);
        e.mixing = MixingMode::External;
        e.outputs = OutputMap::for_device("Xone:DB2", 8);
        e.ext.autogain = false;
        e.ext.limiter_type = LimiterType::Maximizer;
        e.max_boost_db = MAX_BOOST_DB;
        e.decks[0].load(tone(0.95), Some(0));
        e.decks[1].load(tone(0.05), Some(1));
        for d in 0..2 {
            e.decks[d].playing = true;
        }
        // deck A: the whole boost on a near full-scale tone, held at the ceiling, never past it
        let out = frames(&mut e, CH, 40);
        let pa = out.chunks(CH).fold(0.0f32, |m, fr| m.max(fr[0].abs()));
        // held at the Maximizer's default ceiling (-1.0 dB, HV-261)
        let ceiling = 10f32.powf(DEFAULT_CEILING_DB / 20.0);
        assert!(pa <= ceiling + 1e-6 && pa > 0.85, "deck A {pa}");
        // deck B: its own instance lifts it by the whole boost
        let pb = out[512 * CH * 4..].chunks(CH).fold(0.0f32, |m, fr| m.max(fr[4].abs()));
        assert!((pb - 0.05 * 10f32.powf(MAX_BOOST_DB / 20.0)).abs() < 0.005, "deck B {pb}");
        // the gain-reduction meter shows deck A's reduction (the boost less the tone's 0.4 dB of room)
        let gr = e.limiters[0].take_reduction_db();
        assert!(gr > MAX_BOOST_DB - 2.0 && gr < MAX_BOOST_DB + 1.0, "gain reduction {gr}");
        // nothing to reduce: the meter falls back to 0
        e.decks[0].playing = false;
        e.decks[0].gain = 0.0;
        frames(&mut e, CH, 20);
        e.limiters[0].take_reduction_db();
        frames(&mut e, CH, 2);
        assert!(e.limiters[0].take_reduction_db() < 0.01);
        // the label and the Maximizer page follow the External section, not the Internal one
        e.limiter_on = false;
        e.limiter_type = LimiterType::Classic;
        assert!(e.maximizer_active());
        e.ext.limiter = false;
        assert!(!e.maximizer_active());
        e.ext.limiter_type = LimiterType::Transparent;
        e.use_maximizer();
        assert!(e.ext.limiter && e.ext.limiter_type == LimiterType::Maximizer);
        assert!(!e.limiter_on && e.limiter_type == LimiterType::Classic, "the Internal section is left alone");
        let (on, t) = e.active_limiter();
        *on = false;
        assert!(t == LimiterType::Maximizer && !e.ext.limiter);
    }

    #[test]
    fn internal_mode_uses_the_master_monitor_and_record_pairs() {
        let mut e = Engine::new(SR);
        e.decks[0].load(dc(0.25, 0.25), Some(0));
        e.decks[0].playing = true;
        e.decks[0].xf_side = XfSide::Thru;
        e.decks[0].cue_phones = true;
        e.limiter_on = false;
        e.headroom_db = 0.0;
        e.master_vol = 0.5; // 0 dB
        e.cue_mix = 0.0;
        e.cue_vol = 1.0;
        e.rec_gain = 0.5;
        e.routing = Routing::Outputs34;
        e.outputs.master = pair(2);
        e.outputs.monitor = pair(6);
        e.outputs.record = pair(4);
        let f = last_frame(&mut e, CH, 8);
        assert!(f[0] == 0.0 && f[1] == 0.0, "{f:?}");
        for c in [2, 3, 4, 5, 6, 7] {
            assert!(f[c] > 0.2, "channel {}: {f:?}", c + 1);
        }
        // the record pair does not overwrite the master
        e.outputs.record = [Some(2), Some(5)];
        let f = last_frame(&mut e, CH, 2);
        assert!(f[4] == 0.0 && f[5] > 0.2, "{f:?}");
    }

    #[test]
    fn mixing_settings_round_trip() {
        let mut e = Engine::new(SR);
        e.mixing = MixingMode::External;
        e.outputs = OutputMap::for_device("Xone:DB2", 8);
        e.outputs.preview = [Some(6), Some(7)];
        e.ext = ExtOptions { master_vol: true, eq_gain: true, mixer_fx: true, autogain: false, limiter: false, limiter_type: LimiterType::Maximizer, headroom_db: -9.0, headroom_meters: true, loop_output: LoopOutput::AsNow };
        e.xf_curve = 0.75;
        let kv = crate::ui_master::mixer_kv(&e);
        let mut back = Engine::new(SR);
        for (k, v) in &kv {
            crate::ui_master::load_mixer_kv(&mut back, k, v);
        }
        assert_eq!((back.mixing, back.outputs, back.ext), (e.mixing, e.outputs, e.ext));
        assert_eq!(back.xf_curve, 0.75, "the crossfader curve is kept (HV-016 M3)");
        // the defaults are the user's Traktor External settings
        let d = Engine::new(SR);
        assert_eq!(d.mixing, MixingMode::Internal);
        assert!(d.ext.autogain && d.ext.limiter && d.ext.limiter_type == LimiterType::Transparent && d.ext.headroom_db == 0.0);
        assert!(!d.ext.eq_gain && !d.ext.mixer_fx && !d.ext.master_vol);
        // older settings: Output Record's first channel
        let mut old = Engine::new(SR);
        crate::ui_master::load_mixer_kv(&mut old, "mx_rec_out", "4");
        assert_eq!(old.outputs.record, pair(4));
    }
}
