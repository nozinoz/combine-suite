//! HV-085 "Any rig": Harvesta sets itself up on a laptop, sound card, mixer and controllers it
//! has not seen before.
//!
//! Pure logic here (testable without hardware); the first-run guide is ui_rig.rs.
//! - **Known devices** by USB id (or MIDI port name when no USB id is known): what they are, the
//!   maker's driver they need and where to get it. Nothing is ever installed by Harvesta: a missing
//!   driver is named, and an installer the user picks runs only on their click.
//! - **Routing** by the sound card's channel count, and the mixing mode.
//! - **Buffer test**: the lowest buffer that runs without gaps, by a short automatic test.
//! - **Rig profiles**: a rig's sound, routing and mappings saved under a name, matched to what is
//!   plugged in, exported and imported as one file (a USB stick).
//!
//! Mappings are Harvesta's own: no NI .tsi files and no Mixxx mappings are shipped.

use std::path::{Path, PathBuf};

use crate::outputs::{MixingMode, OutputMap};

// ---- known devices -------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// A DJ mixer with a multi-channel sound card (decks go to it one per channel pair).
    DjMixer,
    /// A plain sound card.
    SoundCard,
    /// A controller (MIDI or its own USB protocol).
    Controller,
}

/// A device Harvesta knows: how to recognise it and the maker's driver it needs.
#[derive(Clone, Copy, Debug)]
pub struct Known {
    pub name: &'static str,
    pub maker: &'static str,
    pub kind: Kind,
    /// USB vendor and product id, when known (only ids read off the real devices are listed).
    pub usb: Option<(u16, u16)>,
    /// A MIDI port name contains this (lower case), for controllers recognised by name.
    pub midi_name: Option<&'static str>,
    /// The maker's driver it needs (None: it works with Windows' own driver).
    pub driver: Option<&'static str>,
    /// Where to get the driver, in words (no download is made by Harvesta).
    pub get_it: &'static str,
    /// What Harvesta does with it.
    pub setup: &'static str,
    /// A ready-made MIDI mapping (HV-083, HV-091), on the device's In and Out ports.
    pub mapping: Option<fn(Option<&str>, Option<&str>) -> crate::keyboard::Mapping>,
}

/// The devices Harvesta knows. USB ids are the ones read off the user's own units (devprobe.rs).
pub const KNOWN: &[Known] = &[
    Known {
        name: "Xone:DB2",
        maker: "Allen & Heath",
        kind: Kind::DjMixer,
        usb: Some((crate::devprobe::DB2_VID, crate::devprobe::DB2_PID)),
        midi_name: Some("xone:db2"),
        driver: Some("the mixer's USB driver (with its ASIO driver)"),
        get_it: "allen-heath.com: the mixer's page > Downloads (Windows driver)",
        setup: "External mixer: one deck per channel pair over ASIO, 48 kHz, 512 frames",
        mapping: None,
    },
    Known {
        name: "Traktor Kontrol X1 MK1",
        maker: "Native Instruments",
        kind: Kind::Controller,
        usb: Some((crate::devprobe::X1_VID, crate::devprobe::X1_PID)),
        midi_name: None,
        driver: Some("the controller's driver"),
        get_it: "native-instruments.com: Support > Downloads > Drivers, or Native Access",
        setup: "Driven directly over USB with DECKS's own Traktor-style mapping; two units control decks A+C and B+D",
        mapping: None,
    },
    Known {
        name: "Mixtrack Pro FX",
        maker: "Numark",
        kind: Kind::Controller,
        usb: None,
        midi_name: Some("mixtrack pro fx"),
        driver: None,
        get_it: "no driver needed (Windows' own USB audio and MIDI)",
        setup: "Ready-made two-deck mapping (built without the hardware, unverified): jogs, pads with pad modes, mixer, loops, FX, LEDs",
        mapping: Some(crate::controllers::mixtrack_pro_fx),
    },
    Known {
        name: "DDJ-400",
        maker: "Pioneer DJ",
        kind: Kind::Controller,
        usb: None,
        midi_name: Some("ddj-400"),
        driver: Some("Pioneer DJ's DDJ-400 driver (its sound card over ASIO)"),
        get_it: "pioneerdj.com: Support > Software & firmware downloads > DDJ-400",
        setup: "Ready-made two decks mapping from Pioneer's MIDI message list (not tried on the hardware): jogs, pads (hot cue, beat loop, beat jump), mixer, loops, Beat FX, LEDs",
        mapping: Some(crate::controllers::ddj_400),
    },
    Known {
        name: "DDJ-FLX4",
        maker: "Pioneer DJ",
        kind: Kind::Controller,
        usb: None,
        midi_name: Some("ddj-flx4"),
        driver: Some("Pioneer DJ's DDJ-FLX4 driver (its sound card over ASIO)"),
        get_it: "pioneerdj.com: Support > Software & firmware downloads > DDJ-FLX4",
        setup: "Ready-made two decks mapping from Pioneer's MIDI message list (not tried on the hardware): jogs, pads (hot cue, beat loop, beat jump), mixer, loops, Beat FX, LEDs",
        mapping: Some(crate::controllers::ddj_flx4),
    },
    Known {
        name: "DDJ-FLX6",
        maker: "Pioneer DJ",
        kind: Kind::Controller,
        usb: None,
        midi_name: Some("ddj-flx6"),
        driver: Some("Pioneer DJ's DDJ-FLX6 driver (its sound card over ASIO)"),
        get_it: "pioneerdj.com: Support > Software & firmware downloads > DDJ-FLX6",
        setup: "Ready-made four decks mapping from Pioneer's MIDI message list (not tried on the hardware): jogs, pads (hot cue, beat loop, beat jump), mixer, loops, Beat FX, LEDs",
        mapping: Some(crate::controllers::ddj_flx6),
    },
    Known {
        name: "DDJ-SB3",
        maker: "Pioneer DJ",
        kind: Kind::Controller,
        usb: None,
        midi_name: Some("ddj-sb3"),
        driver: Some("Pioneer DJ's DDJ-SB3 driver (its sound card over ASIO)"),
        get_it: "pioneerdj.com: Support > Software & firmware downloads > DDJ-SB3",
        setup: "Ready-made mapping, decks 1 to 4, from Pioneer's MIDI message list (not tried on the hardware): jogs, hot cue and beat jump pads, mixer, loops",
        mapping: Some(crate::controllers_pio2::ddj_sb3),
    },
    Known {
        name: "DDJ-REV1",
        maker: "Pioneer DJ",
        kind: Kind::Controller,
        usb: None,
        midi_name: Some("ddj-rev1"),
        driver: Some("Pioneer DJ's DDJ-REV1 driver (its sound card over ASIO)"),
        get_it: "pioneerdj.com: Support > Software & firmware downloads > DDJ-REV1",
        setup: "Ready-made mapping, decks 1 to 4, from Pioneer's MIDI message list (not tried on the hardware): jogs, hot cue and beat jump pads, mixer, loops, two effect units",
        mapping: Some(crate::controllers_pio2::ddj_rev1),
    },
    Known {
        name: "DJControl Inpulse 300",
        maker: "Hercules",
        kind: Kind::Controller,
        usb: None,
        midi_name: Some("inpulse 300"),
        driver: Some("Hercules' DJUCED driver (its sound card over ASIO on Windows)"),
        get_it: "support.hercules.com: the controller's page > Drivers, firmware and software",
        setup: "Ready-made two-deck mapping from Hercules' MIDI command list (not tried on the hardware): jogs, hot cue pads, mixer, loops, crossfader",
        mapping: Some(crate::controllers_hercules::inpulse_300),
    },
    Known {
        name: "DJControl Inpulse 500",
        maker: "Hercules",
        kind: Kind::Controller,
        usb: None,
        midi_name: Some("inpulse 500"),
        driver: Some("Hercules' DJUCED driver (its sound card over ASIO on Windows)"),
        get_it: "support.hercules.com: the controller's page > Drivers, firmware and software",
        setup: "Ready-made two-deck mapping from Hercules' MIDI command list (not tried on the hardware): jogs, hot cue pads, mixer, loops, crossfader",
        mapping: Some(crate::controllers_hercules::inpulse_500),
    },
    Known {
        name: "DJ-505",
        maker: "Roland",
        kind: Kind::Controller,
        usb: None,
        midi_name: Some("dj-505"),
        driver: Some("Roland's DJ-505 driver (its sound card over ASIO)"),
        get_it: "roland.com: Support > DJ-505 > Drivers",
        setup: "Ready-made mapping, decks 1 to 4, from community mapping (Mixxx), not checked on hardware (Roland publishes no MIDI list): jogs, hot cue pads, mixer, loops, crossfader",
        mapping: Some(crate::controllers_roland::dj_505),
    },
    Known {
        name: "MC7000",
        maker: "Denon DJ",
        kind: Kind::Controller,
        usb: None,
        midi_name: Some("mc7000"),
        driver: Some("Denon DJ's MC7000 driver (its sound card over ASIO)"),
        get_it: "denondj.com: Downloads > MC7000",
        setup: "First mapping from the community mapping for Mixxx (not checked on the hardware): transport, mixer, loops, crossfader. Set up by learning corrects it",
        mapping: Some(crate::community_maps::denon_mc7000),
    },
    Known {
        name: "Beatmix 4 MK2",
        maker: "Reloop",
        kind: Kind::Controller,
        usb: None,
        midi_name: Some("beatmix 4"),
        driver: Some("Reloop's driver (Windows)"),
        get_it: "reloop.com: Downloads > Beatmix 4 MK2",
        setup: "First mapping from the community mapping for Mixxx (not checked on the hardware): transport, mixer, loops, crossfader. Set up by learning corrects it",
        mapping: Some(crate::community_maps::reloop_beatmix_4_mk2),
    },
    Known {
        name: "CMD Studio 4a",
        maker: "Behringer",
        kind: Kind::Controller,
        usb: None,
        midi_name: Some("cmd studio 4a"),
        driver: None,
        get_it: "no driver needed (Windows' own USB MIDI)",
        setup: "First mapping from the community mapping for Mixxx (not checked on the hardware): transport, mixer, crossfader. Set up by learning corrects it",
        mapping: Some(crate::community_maps::behringer_cmd_studio_4a),
    },
];

/// A USB id parsed from an instance id (`USB\VID_17CC&PID_2305\...`); composite interfaces
/// (`&MI_xx`) are left out.
pub fn usb_id(instance: &str) -> Option<(u16, u16)> {
    let up = instance.to_ascii_uppercase();
    let hw = up.strip_prefix("USB\\")?.split('\\').next()?;
    if hw.contains("&MI_") {
        return None;
    }
    let vid = u16::from_str_radix(hw.strip_prefix("VID_")?.get(..4)?, 16).ok()?;
    let pid = u16::from_str_radix(hw.split("&PID_").nth(1)?.get(..4)?, 16).ok()?;
    Some((vid, pid))
}

/// The state of a known device's driver.
#[derive(Clone, PartialEq, Debug)]
pub enum Driver {
    /// None needed.
    NotNeeded,
    /// The maker's driver is installed (its version when Windows says).
    Ok(Option<String>),
    /// Plugged in, but its maker's driver is missing (no driver, Windows' generic one, or a
    /// Device Manager problem).
    Missing,
    /// Not checked (recognised by name only).
    Unknown,
}

/// A known device found plugged in.
#[derive(Clone, Debug)]
pub struct Found {
    pub known: &'static Known,
    pub count: usize,
    pub driver: Driver,
}

/// What the driver of a plugged-in device looks like, from Windows' record of it.
#[derive(Clone, Default, Debug)]
pub struct DriverInfo {
    pub provider: Option<String>,
    pub version: Option<String>,
    /// Device Manager's problem code (0: working).
    pub problem: u32,
}

/// The driver state from what Windows reports: a device with no driver (problem 28, "drivers not
/// installed"), any other problem, or Microsoft's generic driver where a maker's driver is needed
/// counts as missing.
pub fn driver_state(k: &Known, info: Option<&DriverInfo>) -> Driver {
    if k.driver.is_none() {
        return Driver::NotNeeded;
    }
    let Some(i) = info else { return Driver::Unknown };
    let provider = i.provider.as_deref().unwrap_or("").to_ascii_lowercase();
    if i.problem != 0 || provider.is_empty() || provider.contains("microsoft") {
        Driver::Missing
    } else {
        Driver::Ok(i.version.clone())
    }
}

/// The known devices among what is plugged in: USB instance ids, MIDI port names and, for each
/// known USB device, its driver (`driver_of`).
pub fn recognise(usb_ids: &[String], midi_ports: &[String], driver_of: &dyn Fn(u16, u16) -> Option<DriverInfo>) -> Vec<Found> {
    let mut out = Vec::new();
    for k in KNOWN {
        let by_usb = k.usb.map(|(v, p)| usb_ids.iter().filter(|i| usb_id(i) == Some((v, p))).count()).unwrap_or(0);
        let by_midi = k.midi_name.map(|n| midi_ports.iter().filter(|m| m.to_ascii_lowercase().contains(n)).count()).unwrap_or(0);
        if by_usb > 0 {
            let (v, p) = k.usb.unwrap_or_default();
            out.push(Found { known: k, count: by_usb, driver: driver_state(k, driver_of(v, p).as_ref()) });
        } else if by_midi > 0 {
            // by name only: a MIDI port shows the maker's driver (or Windows' class driver) works
            out.push(Found { known: k, count: 1, driver: if k.driver.is_some() { Driver::Ok(None) } else { Driver::NotNeeded } });
        }
    }
    out
}

/// MIDI input ports that belong to no known device: candidates for the guided set-up. Windows'
/// own synth and ports of known devices are left out.
pub fn unknown_midi(midi_ports: &[String]) -> Vec<String> {
    midi_ports
        .iter()
        .filter(|m| {
            let l = m.to_ascii_lowercase();
            !l.contains("gs wavetable") && !l.contains("microsoft") && !KNOWN.iter().any(|k| k.midi_name.is_some_and(|n| l.contains(n)))
        })
        .cloned()
        .collect()
}

/// The plain notice for a device whose maker's driver is missing.
pub fn driver_notice(f: &Found) -> Option<String> {
    (f.driver == Driver::Missing).then(|| {
        format!(
            "{} {} is plugged in, but its driver is not installed. It needs \"{}\" from {}. Get it from {}. If you already have the installer, use \"Run an installer…\" and pick it. DECKS never installs anything by itself.",
            f.known.maker,
            f.known.name,
            f.known.driver.unwrap_or("its driver"),
            f.known.maker,
            f.known.get_it
        )
    })
}

/// Reads what is plugged in now (USB devices with their drivers, MIDI inputs) and recognises it.
pub fn scan() -> Vec<Found> {
    let ids = crate::sys::usb_instance_ids().unwrap_or_default();
    let midi = crate::sys::midi_in_names();
    recognise(&ids, &midi, &|v, p| {
        crate::devprobe::usb_devices(v, p).into_iter().next().map(|d| DriverInfo { provider: d.driver_provider, version: d.driver_version, problem: d.problem })
    })
}

/// Runs an installer the user picked (only on their click). The file is opened as Windows opens
/// it from Explorer, so its own permission prompt and wizard appear.
pub fn run_installer(path: &Path) -> Result<(), String> {
    let ext = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    if !["exe", "msi"].contains(&ext.as_str()) {
        return Err("pick the maker's installer (.exe or .msi)".into());
    }
    crate::health::event("rig", &format!("the user ran an installer: {}", path.display()));
    std::process::Command::new("explorer.exe").arg(path).spawn().map(|_| ()).map_err(|e| e.to_string())
}

// ---- sound card: routing and mixing mode ---------------------------------------------------------

/// A sound card as the guide sees it.
#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    pub host: String,
    pub name: String,
    pub outputs: u16,
}

/// What the guide suggests for a sound card.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub mixing: MixingMode,
    pub outputs: OutputMap,
    /// Plain words about the routing (and about cue when there is no second pair).
    pub note: String,
}

/// A DJ mixer with its own sound card: a known one, or any card with 8 or more outputs (one deck
/// per pair, as Traktor does when it finds an external interface).
pub fn is_dj_mixer(card: &Card) -> bool {
    crate::outputs::is_xone_db2(&card.name) || KNOWN.iter().any(|k| k.kind == Kind::DjMixer && card.name.to_ascii_lowercase().contains(&k.name.to_ascii_lowercase())) || card.outputs >= 8
}

/// Routing by channel count: 2 channels, master only (with a note about cue); 4 or more, master
/// on 1/2 and cue on 3/4; a DJ mixer's card, external mixing with one deck per channel pair.
pub fn plan_for(card: &Card) -> Plan {
    let outputs = OutputMap::for_device(&card.name, card.outputs);
    if is_dj_mixer(card) {
        Plan {
            mixing: MixingMode::External,
            outputs,
            note: format!("{} is a DJ mixer's sound card: DECKS sends each deck to its own channel pair (A 1/2, C 3/4, B 5/6, D 7/8) and the mixer does the EQ, faders and cue.", card.name),
        }
    } else if card.outputs >= 4 {
        Plan { mixing: MixingMode::Internal, outputs, note: format!("{}: master on outputs 1/2, headphone cue on 3/4.", card.name) }
    } else {
        Plan {
            mixing: MixingMode::Internal,
            outputs,
            note: format!(
                "{} has 2 outputs: master only. For a separate headphone cue you need a sound card with 4 outputs (a DJ controller's card usually has them), or a second device for the headphones (Preferences > Output Routing).",
                card.name
            ),
        }
    }
}

/// The card to suggest: a DJ mixer's first, then the one with the most outputs (ASIO before
/// others on a tie), then the first.
pub fn best_card(cards: &[Card]) -> Option<usize> {
    (0..cards.len()).max_by_key(|&i| {
        let c = &cards[i];
        (is_dj_mixer(c) as u8, c.outputs, (c.host == "ASIO") as u8, std::cmp::Reverse(i))
    })
}

// ---- buffer test ---------------------------------------------------------------------------------

/// The audio counters the test reads (health.rs Stats).
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Counters {
    pub callbacks: u64,
    pub gaps: u64,
    pub gaps_short: u64,
    pub stalls: u64,
    pub xruns: u64,
    pub stream_errors: u64,
}

impl Counters {
    pub fn read(s: &crate::health::Stats) -> Counters {
        use std::sync::atomic::Ordering::Relaxed;
        Counters {
            callbacks: s.callbacks.load(Relaxed),
            gaps: s.gaps.load(Relaxed),
            gaps_short: s.gaps_short.load(Relaxed),
            stalls: s.stalls.load(Relaxed),
            xruns: s.xruns.load(Relaxed),
            stream_errors: s.stream_errors.load(Relaxed),
        }
    }
    /// Any sign of trouble since `from`.
    fn trouble_since(&self, from: &Counters) -> bool {
        self.gaps > from.gaps || self.gaps_short > from.gaps_short || self.stalls > from.stalls || self.xruns > from.xruns || self.stream_errors > from.stream_errors
    }
}

/// Buffer sizes tried, smallest first (frames).
pub const BUFFERS: [u32; 6] = [128, 256, 384, 512, 768, 1024];
/// Seconds each size runs once its callbacks have started.
pub const HOLD_S: f64 = 8.0;
/// Seconds to wait for callbacks after a reopen before the size counts as failed.
pub const START_S: f64 = 6.0;

/// What the test asks of the app.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ask {
    /// Reopen the sound card with this buffer.
    Open(u32),
    /// Keep going.
    Wait,
    /// Finished: the lowest size that ran clean (None: none did).
    Done(Option<u32>),
}

/// The lowest buffer that runs without gaps: each size the driver allows, smallest first, runs
/// `HOLD_S` seconds; the first one with no gap, stall, xrun or stream error wins. A fixed-buffer
/// driver (the DB2's ASIO) has one size: it is only checked.
#[derive(Clone, Debug)]
pub struct BufferTest {
    sizes: Vec<u32>,
    idx: usize,
    opened_at: Option<f64>,
    /// The counters seen first after the reopen (they add up over every stream).
    at_open: Option<Counters>,
    base: Option<(f64, Counters)>,
    pub results: Vec<(u32, bool)>,
    done: bool,
}

impl BufferTest {
    /// The sizes in `range` (the driver's min and max; None: any).
    pub fn new(range: Option<(u32, u32)>) -> BufferTest {
        let mut sizes: Vec<u32> = BUFFERS.iter().copied().filter(|&b| range.is_none_or(|(lo, hi)| b >= lo && b <= hi)).collect();
        if sizes.is_empty() {
            if let Some((lo, _)) = range {
                sizes.push(lo);
            }
        }
        BufferTest { sizes, idx: 0, opened_at: None, at_open: None, base: None, results: Vec::new(), done: false }
    }

    pub fn sizes(&self) -> &[u32] {
        &self.sizes
    }

    /// The size being tried and its progress (0..1).
    pub fn progress(&self, now: f64) -> Option<(u32, f32)> {
        let b = *self.sizes.get(self.idx)?;
        let p = self.base.map(|(t, _)| ((now - t) / HOLD_S).clamp(0.0, 1.0) as f32).unwrap_or(0.0);
        Some((b, p))
    }

    /// One step at time `now` (seconds) with the counters now.
    pub fn step(&mut self, now: f64, c: Counters) -> Ask {
        if self.done {
            return Ask::Done(self.best());
        }
        let Some(&b) = self.sizes.get(self.idx) else {
            self.done = true;
            return Ask::Done(self.best());
        };
        let Some(opened) = self.opened_at else {
            self.opened_at = Some(now);
            self.at_open = None;
            self.base = None;
            return Ask::Open(b);
        };
        let Some(at_open) = self.at_open else {
            self.at_open = Some(c);
            return Ask::Wait;
        };
        match self.base {
            None => {
                // the reopen's own start-up is not judged: the hold starts once callbacks run
                if c.callbacks > at_open.callbacks {
                    self.base = Some((now, c));
                } else if now - opened > START_S {
                    return self.next(b, false, now);
                }
                Ask::Wait
            }
            Some((t, from)) => {
                if c.trouble_since(&from) {
                    self.next(b, false, now)
                } else if now - t >= HOLD_S {
                    self.next(b, true, now)
                } else {
                    Ask::Wait
                }
            }
        }
    }

    fn next(&mut self, b: u32, ok: bool, now: f64) -> Ask {
        self.results.push((b, ok));
        if ok {
            // the lowest clean size is found: smaller ones failed, larger ones need no test
            self.done = true;
            return Ask::Done(Some(b));
        }
        self.idx += 1;
        self.opened_at = None;
        self.step(now, Counters::default())
    }

    pub fn best(&self) -> Option<u32> {
        self.results.iter().find(|(_, ok)| *ok).map(|(b, _)| *b)
    }
}

// ---- rig profiles --------------------------------------------------------------------------------

const PROFILE_HEAD: &str = "# DECKS rig profile 1";
const LEGACY_PROFILE_HEAD: &str = "# Harvesta rig profile 1";

/// A rig: its name, what identifies it (the sound card and the known devices) and its settings
/// (a settings bundle of the Audio, Controller and Keyboard parts, ui_prefs2.rs).
#[derive(Clone, Debug, PartialEq)]
pub struct Profile {
    pub name: String,
    pub card: String,
    pub devices: Vec<String>,
    pub bundle: String,
}

impl Profile {
    pub fn to_text(&self) -> String {
        format!("{PROFILE_HEAD}\nname={}\ncard={}\ndevices={}\n{}", self.name, self.card, self.devices.join(";"), self.bundle)
    }

    pub fn parse(text: &str) -> Result<Profile, String> {
        let mut lines = text.lines();
        if !matches!(lines.next().map(str::trim), Some(h) if h == PROFILE_HEAD || h == LEGACY_PROFILE_HEAD || h == crate::old_names::RIG_PROFILE_HEAD) {
            return Err("not a DECKS rig profile".into());
        }
        let mut p = Profile { name: String::new(), card: String::new(), devices: Vec::new(), bundle: String::new() };
        let mut rest = Vec::new();
        for l in lines {
            if rest.is_empty() {
                if let Some(v) = l.strip_prefix("name=") {
                    p.name = v.to_string();
                    continue;
                }
                if let Some(v) = l.strip_prefix("card=") {
                    p.card = v.to_string();
                    continue;
                }
                if let Some(v) = l.strip_prefix("devices=") {
                    p.devices = v.split(';').filter(|s| !s.is_empty()).map(str::to_string).collect();
                    continue;
                }
            }
            rest.push(l);
        }
        if p.name.trim().is_empty() {
            return Err("the profile has no name".into());
        }
        p.bundle = rest.join("\n") + "\n";
        Ok(p)
    }

    /// How well it fits what is plugged in: its sound card present counts most, then each of its
    /// devices present; any of its devices missing rules it out (0).
    pub fn score(&self, cards: &[String], devices: &[String]) -> u32 {
        if self.devices.iter().any(|d| !devices.contains(d)) {
            return 0;
        }
        let card = !self.card.is_empty() && cards.iter().any(|c| c == &self.card);
        if !card && !self.card.is_empty() {
            return 0;
        }
        10 * card as u32 + self.devices.len() as u32 + 1
    }
}

/// The folder of rig profiles (in the data folder).
pub fn dir() -> PathBuf {
    crate::library::data_dir().join("Rigs")
}

/// A file name for a profile name (letters, digits, space, - and _ kept).
pub fn file_name(name: &str) -> String {
    let s: String = name.chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '_' || c == ' ' { c } else { '_' }).collect();
    let s = s.trim();
    // Windows' device names (CON, NUL, COM1 ...) cannot be file names
    let reserved = ["CON", "PRN", "AUX", "NUL"].contains(&s.to_ascii_uppercase().as_str())
        || (s.len() == 4 && ["COM", "LPT"].contains(&s[..3].to_ascii_uppercase().as_str()) && s.as_bytes()[3].is_ascii_digit());
    if s.is_empty() || reserved {
        format!("_{s}.rig")
    } else {
        format!("{s}.rig")
    }
}

pub fn save(dir: &Path, p: &Profile) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let path = dir.join(file_name(&p.name));
    crate::safe_write::write_atomic(&path, p.to_text().as_bytes(), false).map_err(|e| e.to_string())?;
    Ok(path)
}

pub fn list(dir: &Path) -> Vec<Profile> {
    let Ok(rd) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut v: Vec<Profile> = rd.flatten().filter(|e| e.path().extension().is_some_and(|x| x == "rig")).filter_map(|e| std::fs::read_to_string(e.path()).ok()).filter_map(|t| Profile::parse(&t).ok()).collect();
    v.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    v
}

/// Deletes the profile of that name (whatever its file is called).
pub fn delete(dir: &Path, name: &str) -> Result<(), String> {
    let rd = std::fs::read_dir(dir).map_err(|e| e.to_string())?;
    let mut gone = false;
    for e in rd.flatten().filter(|e| e.path().extension().is_some_and(|x| x == "rig")) {
        if std::fs::read_to_string(e.path()).ok().and_then(|t| Profile::parse(&t).ok()).is_some_and(|p| p.name == name) {
            std::fs::remove_file(e.path()).map_err(|e| e.to_string())?;
            gone = true;
        }
    }
    if gone { Ok(()) } else { Err(format!("no rig profile \"{name}\"")) }
}

/// The profile that fits what is plugged in best (None: none fits).
pub fn best_match<'a>(profiles: &'a [Profile], cards: &[String], devices: &[String]) -> Option<&'a Profile> {
    profiles.iter().filter(|p| p.score(cards, devices) > 0).max_by_key(|p| (p.score(cards, devices), std::cmp::Reverse(p.name.to_lowercase())))
}

/// Imports a profile file (from a USB stick): it must parse; it is saved under its own name.
pub fn import(dir: &Path, file: &Path) -> Result<Profile, String> {
    let text = std::fs::read_to_string(file).map_err(|e| e.to_string())?;
    let p = Profile::parse(&text)?;
    // another rig whose name makes the same file name is not overwritten
    let target = dir.join(file_name(&p.name));
    if let Some(other) = std::fs::read_to_string(&target).ok().and_then(|t| Profile::parse(&t).ok()) {
        if other.name != p.name {
            return Err(format!("the rig \"{}\" would replace your rig \"{}\": rename one of them first", p.name, other.name));
        }
    }
    save(dir, &p)?;
    Ok(p)
}

/// The sound settings a rig profile carries besides the Audio part of the settings: the driver,
/// rate, buffer, mixing mode and output routing (kept with the mixer settings).
pub const PROFILE_SOUND_KEYS: [&str; 5] = ["mx_driver_name", "mx_sample_rate", "mx_latency", "mx_mixing", "mx_outputs"];

/// `current` (a settings file) with the `keys` lines taken from `incoming` (added when missing);
/// every other line stays as it is.
pub fn merge_keys(current: &str, incoming: &str, keys: &[&str]) -> String {
    let take = |l: &str| l.split_once('=').is_some_and(|(k, _)| keys.contains(&k));
    let new: Vec<&str> = incoming.lines().filter(|l| take(l)).collect();
    let mut out: Vec<String> = Vec::new();
    let mut done: Vec<&str> = Vec::new();
    for l in current.lines() {
        if let Some((k, _)) = l.split_once('=').filter(|(k, _)| keys.contains(k)) {
            if let Some(n) = new.iter().find(|n| n.split_once('=').is_some_and(|(nk, _)| nk == k)) {
                if !done.contains(n) {
                    out.push(n.to_string());
                    done.push(n);
                }
                continue;
            }
        }
        out.push(l.to_string());
    }
    for n in new {
        if !done.contains(&n) {
            out.push(n.to_string());
        }
    }
    out.join("\n") + "\n"
}

// ---- guided set-up of an unknown MIDI controller --------------------------------------------------

/// The guided set-up's steps: what to press, and the control it maps (two-deck basics first).
/// `deck` 0 = left (A), 1 = right (B); None = global.
pub const GUIDE: &[(&str, crate::keyboard::Ctl, Option<usize>)] = {
    use crate::keyboard::Ctl::*;
    &[
        ("Press PLAY on the left deck", PlayPause, Some(0)),
        ("Press CUE on the left deck", Cue, Some(0)),
        ("Press SYNC on the left deck", Sync, Some(0)),
        ("Move the left deck's volume fader", Volume, Some(0)),
        ("Move the left deck's tempo (pitch) fader", Tempo, Some(0)),
        ("Turn the left deck's EQ HIGH knob", EqHigh, Some(0)),
        ("Turn the left deck's EQ MID knob", EqMid, Some(0)),
        ("Turn the left deck's EQ LOW knob", EqLow, Some(0)),
        ("Turn the left deck's FILTER knob", Filter, Some(0)),
        ("Press the left deck's headphone CUE button", MonitorCue, Some(0)),
        ("Press LOAD for the left deck", LoadSelected, Some(0)),
        ("Press PLAY on the right deck", PlayPause, Some(1)),
        ("Press CUE on the right deck", Cue, Some(1)),
        ("Press SYNC on the right deck", Sync, Some(1)),
        ("Move the right deck's volume fader", Volume, Some(1)),
        ("Move the right deck's tempo (pitch) fader", Tempo, Some(1)),
        ("Turn the right deck's EQ HIGH knob", EqHigh, Some(1)),
        ("Turn the right deck's EQ MID knob", EqMid, Some(1)),
        ("Turn the right deck's EQ LOW knob", EqLow, Some(1)),
        ("Turn the right deck's FILTER knob", Filter, Some(1)),
        ("Press the right deck's headphone CUE button", MonitorCue, Some(1)),
        ("Press LOAD for the right deck", LoadSelected, Some(1)),
        ("Move the crossfader", Crossfader, None),
        ("Turn the browse knob (or press the list down button)", ListSelect, None),
        ("Turn the master volume knob", MasterVolume, None),
        ("Turn the headphone mix (cue mix) knob", MonitorMix, None),
        // HV-197: jog wheels, pads, loops (each deck), FX units, decks C and D; all before SHIFT, so the
        // SHIFT-skip (which ends the set-up) never hides them, and every step is skippable on its own
        ("Turn the left deck's jog wheel", JogTurn, Some(0)),
        ("Touch the left deck's jog wheel top (Skip if it is not touch-sensitive)", JogTouch, Some(0)),
        ("Press pad 1 on the left deck (hotcue 1)", Hotcue(0), Some(0)),
        ("Press pad 2 on the left deck (hotcue 2)", Hotcue(1), Some(0)),
        ("Press pad 3 on the left deck (hotcue 3)", Hotcue(2), Some(0)),
        ("Press pad 4 on the left deck (hotcue 4)", Hotcue(3), Some(0)),
        ("Press LOOP IN on the left deck", LoopIn, Some(0)),
        ("Press LOOP OUT on the left deck", LoopOut, Some(0)),
        ("Press LOOP ON/OFF on the left deck", LoopActive, Some(0)),
        ("Turn the right deck's jog wheel", JogTurn, Some(1)),
        ("Touch the right deck's jog wheel top (Skip if it is not touch-sensitive)", JogTouch, Some(1)),
        ("Press pad 1 on the right deck (hotcue 1)", Hotcue(0), Some(1)),
        ("Press pad 2 on the right deck (hotcue 2)", Hotcue(1), Some(1)),
        ("Press pad 3 on the right deck (hotcue 3)", Hotcue(2), Some(1)),
        ("Press pad 4 on the right deck (hotcue 4)", Hotcue(3), Some(1)),
        ("Press LOOP IN on the right deck", LoopIn, Some(1)),
        ("Press LOOP OUT on the right deck", LoopOut, Some(1)),
        ("Press LOOP ON/OFF on the right deck", LoopActive, Some(1)),
        ("Press the FX unit 1 ON button", FxOn, Some(0)),
        ("Turn the FX unit 1 dry/wet knob", FxDryWet, Some(0)),
        ("Turn the FX unit 1 knob 1", FxKnob(0), Some(0)),
        ("Press the FX unit 2 ON button", FxOn, Some(1)),
        ("Turn the FX unit 2 dry/wet knob", FxDryWet, Some(1)),
        ("Turn the FX unit 2 knob 1", FxKnob(0), Some(1)),
        ("Press PLAY on deck C (Skip if there is no deck C)", PlayPause, Some(2)),
        ("Press CUE on deck C", Cue, Some(2)),
        ("Move deck C's volume fader", Volume, Some(2)),
        ("Press PLAY on deck D (Skip if there is no deck D)", PlayPause, Some(3)),
        ("Press CUE on deck D", Cue, Some(3)),
        ("Move deck D's volume fader", Volume, Some(3)),
        // SHIFT (Modifier #1, held), then a few shifted controls; Skip at SHIFT ends the set-up
        ("Press SHIFT (Skip if your controller has none: the set-up is then done)", Modifier(0), None),
        ("Hold SHIFT and press PLAY on the left deck (Key Lock)", KeyLock, Some(0)),
        ("Hold SHIFT and press SYNC on the left deck (tempo master)", SetMaster, Some(0)),
        ("Hold SHIFT and press CUE on the left deck (previous cue)", PrevCue, Some(0)),
        ("Hold SHIFT and press PLAY on the right deck (Key Lock)", KeyLock, Some(1)),
        ("Hold SHIFT and press SYNC on the right deck (tempo master)", SetMaster, Some(1)),
        ("Hold SHIFT and press CUE on the right deck (previous cue)", PrevCue, Some(1)),
    ]
};

/// The guide's SHIFT step; the steps after it are shifted controls.
pub fn shift_at() -> usize {
    GUIDE.iter().position(|(_, c, _)| *c == crate::keyboard::Ctl::Modifier(0)).unwrap_or(GUIDE.len())
}

/// Two steps learned with the same MIDI message: the later one would steal the control. Returns
/// the earlier step's index.
pub fn clash<T: PartialEq>(learned: &[Option<T>], msg: &T) -> Option<usize> {
    learned.iter().position(|m| m.as_ref() == Some(msg))
}

/// The output port that goes with an input port (most controllers name both alike).
pub fn out_port_for(input: &str, outs: &[String]) -> Option<String> {
    let norm = |s: &str| s.to_ascii_lowercase().replace("midiin", "").replace("midiout", "").replace(['(', ')'], "").trim().to_string();
    outs.iter().find(|o| *o == input).or_else(|| outs.iter().find(|o| norm(o) == norm(input))).cloned()
}

/// The mapping the guided set-up makes: one In row per learned step (on its deck, or global),
/// a fader or knob as such, the browse control as an encoder, the play, sync and cue buttons as
/// toggles, and an Out row (LED) for each learned button when the device has an output port.
pub fn guided_mapping(input: &str, output: Option<&str>, learned: &[Option<crate::midi::MidiSrc>]) -> crate::keyboard::Mapping {
    use crate::keyboard::{Assign, CtlType, Device, Kind, Mapping, Mode, Target};
    use crate::midi::{Port, SrcKind};
    let mut m = Mapping::empty(&format!("{input} (guided set-up)"));
    m.device = Device::Midi { input: Port::Name(input.to_string()), output: output.map_or(Port::None, |o| Port::Name(o.to_string())) };
    m.comment = "Guided set-up".into();
    let shift = shift_at();
    // messages learned again under SHIFT (software shift: the controller sends the same message)
    let shifted: Vec<crate::midi::MidiSrc> = learned.iter().skip(shift + 1).flatten().copied().collect();
    let has_shift = learned.get(shift).is_some_and(|s| s.is_some());
    for (k, ((_, ctl, deck), src)) in GUIDE.iter().zip(learned).enumerate() {
        let Some(src) = *src else { continue };
        if k > shift && !has_shift {
            continue;
        }
        let mut a = Assign::new(*ctl);
        if k == shift {
            // SHIFT: Modifier #1 = 1 while held
            crate::ui_controller::learn_into(&mut a, src);
            a.mode = Mode::Hold;
            a.value = 1.0;
            a.ctype = CtlType::Button;
            m.rows.push(a);
            continue;
        }
        a.target = match (ctl, deck) {
            // the FX steps ride on FX unit 1 / 2 (the step's 0 / 1)
            (crate::keyboard::Ctl::FxOn | crate::keyboard::Ctl::FxDryWet | crate::keyboard::Ctl::FxKnob(_), Some(u)) => Target::FxUnit(*u as u8),
            (_, d) => d.map_or(Target::Global, Target::Deck),
        };
        crate::ui_controller::learn_into(&mut a, src);
        if matches!(ctl, crate::keyboard::Ctl::ListSelect | crate::keyboard::Ctl::JogTurn) && src.kind != SrcKind::Note {
            a.ctype = CtlType::Encoder;
        }
        if ctl.kind() == Kind::State {
            a.mode = Mode::Toggle;
        }
        if k > shift {
            a.cond[0] = Some((0, 1));
        } else if has_shift && shifted.contains(&src) {
            a.cond[0] = Some((0, 0));
        }
        // no LED row for a pad: pad lights differ per device and a TSI cannot carry them back (HV-197)
        let led = k < shift && !matches!(ctl, crate::keyboard::Ctl::Hotcue(_)) && output.is_some() && src.kind == SrcKind::Note && matches!(ctl.kind(), Kind::State | Kind::Momentary);
        let tgt = a.target;
        m.rows.push(a);
        if led {
            let mut o = Assign::out(*ctl);
            o.target = tgt;
            o.midi = Some(src);
            m.rows.push(o);
        }
    }
    m
}

/// A control in the live picture of a MIDI controller: one cell per MIDI message, in the column
/// of its deck (0 left, 1 middle for global controls, 2 right), with the rows it drives.
#[derive(Clone, Debug, PartialEq)]
pub struct Cell {
    pub label: String,
    pub col: u8,
    pub rows: Vec<usize>,
}

/// A short label for a control on the picture.
pub fn short_label(c: crate::keyboard::Ctl) -> String {
    use crate::keyboard::Ctl::*;
    match c {
        PlayPause => "PLAY".into(),
        Cue => "CUE".into(),
        Cup => "CUP".into(),
        Sync => "SYNC".into(),
        SetMaster => "MASTER".into(),
        KeyLock => "KEY".into(),
        Volume => "VOL".into(),
        Tempo => "TEMPO".into(),
        EqHigh => "HI".into(),
        EqMid => "MID".into(),
        EqMidLow => "MID LO".into(),
        EqLow => "LOW".into(),
        Filter => "FILTER".into(),
        Gain => "GAIN".into(),
        MonitorCue => "PFL".into(),
        LoadSelected => "LOAD".into(),
        Crossfader => "X-FADE".into(),
        ListSelect => "BROWSE".into(),
        MasterVolume => "MAIN".into(),
        MonitorMix => "CUE MIX".into(),
        MonitorVolume => "CUE VOL".into(),
        PrevCue => "PREV CUE".into(),
        Modifier(n) => if n == 0 { "SHIFT".into() } else { format!("M{}", n + 1) },
        Hotcue(n) => format!("HOT {}", n + 1),
        _ => {
            let n = c.name();
            let n = n.rsplit('>').next().unwrap_or(&n).trim().to_uppercase();
            n.chars().take(10).collect()
        }
    }
}

/// The picture of a Generic MIDI mapping: its In rows grouped by MIDI message, each cell in its
/// deck's column (A and C left, B and D right, global and Device Target in the middle), labelled
/// with what it does ("PLAY · SH+KEY" for a control with a shifted job too).
pub fn picture(rows: &[crate::keyboard::Assign]) -> Vec<Cell> {
    use crate::keyboard::{Io, Target};
    let mut cells: Vec<(crate::midi::MidiSrc, Cell)> = Vec::new();
    for (i, a) in rows.iter().enumerate() {
        let Some(src) = a.midi.filter(|_| a.io == Io::In) else { continue };
        let shifted = a.cond.iter().any(|c| *c == Some((0, 1)));
        let label = format!("{}{}", if shifted { "SH+" } else { "" }, short_label(a.ctl));
        let col = match a.target {
            Target::Deck(0) | Target::Deck(2) => 0,
            Target::Deck(_) => 2,
            _ => 1,
        };
        match cells.iter_mut().find(|(s, _)| *s == src) {
            Some((_, c)) => {
                if !c.label.split(" · ").any(|l| l == label) {
                    c.label = if shifted { format!("{} · {label}", c.label) } else { format!("{label} · {}", c.label) };
                }
                c.rows.push(i);
            }
            None => cells.push((src, Cell { label, col, rows: vec![i] })),
        }
    }
    cells.into_iter().map(|(_, c)| c).collect()
}

/// Rows of a mapping where one MIDI message drives two In rows under the same conditions (the
/// later would fight the earlier); deliberate pairs use a modifier condition.
pub fn midi_clashes(rows: &[crate::keyboard::Assign]) -> Vec<String> {
    use crate::keyboard::Io;
    let mut out = Vec::new();
    for (i, a) in rows.iter().enumerate() {
        let Some(src) = a.midi.filter(|_| a.io == Io::In) else { continue };
        let free = |c: &[Option<(u8, u8)>; 2]| c.iter().all(|x| x.is_none());
        if let Some(b) = rows[..i].iter().find(|b| b.io == Io::In && b.midi == Some(src) && (b.cond == a.cond || free(&b.cond) || free(&a.cond))) {
            out.push(format!("{} drives both \"{}\" and \"{}\": give one a modifier condition, or Learn it again.", src.text(), b.ctl.name(), a.ctl.name()));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn usb_ids_are_read_and_interfaces_left_out() {
        assert_eq!(usb_id(r"USB\VID_17CC&PID_2305\KOQMMTS7"), Some((0x17CC, 0x2305)));
        assert_eq!(usb_id(r"usb\vid_0a4a&pid_ffd2\no_serial"), Some((0x0A4A, 0xFFD2)));
        assert_eq!(usb_id(r"USB\VID_0A4A&PID_FFD2&MI_00\7&1"), None);
        assert_eq!(usb_id(r"HID\VID_17CC&PID_2305\1"), None);
    }

    #[test]
    fn known_devices_are_recognised_with_their_driver_state() {
        let usb = ids(&[r"USB\VID_0A4A&PID_FFD2\X", r"USB\VID_17CC&PID_2305\KOQMMTS7", r"USB\VID_17CC&PID_2305\MX0P8RO2", r"USB\VID_1234&PID_0001\Z"]);
        let midi = ids(&["Microsoft GS Wavetable Synth", "MIXTRACK PRO FX", "Launchkey Mini"]);
        let good = |v: u16, _p: u16| Some(if v == 0x0A4A { DriverInfo { provider: Some("Allen & Heath".into()), version: Some("2.9.91.0".into()), problem: 0 } } else { DriverInfo { provider: Some("Microsoft".into()), version: None, problem: 0 } });
        let f = recognise(&usb, &midi, &good);
        assert_eq!(f.len(), 3);
        assert_eq!((f[0].known.name, &f[0].driver), ("Xone:DB2", &Driver::Ok(Some("2.9.91.0".into()))));
        // two X1s on Windows' generic driver: the NI driver is missing, and the notice says so
        assert_eq!((f[1].count, &f[1].driver), (2, &Driver::Missing));
        let n = driver_notice(&f[1]).unwrap();
        assert!(n.contains("the controller's driver") && n.contains("native-instruments.com") && n.contains("never installs"), "{n}");
        assert_eq!(f[2].known.name, "Mixtrack Pro FX");
        assert_eq!(f[2].driver, Driver::NotNeeded);
        assert!(driver_notice(&f[0]).is_none());
        // a problem code (28: no driver) is missing too
        assert_eq!(driver_state(&KNOWN[0], Some(&DriverInfo { provider: Some("Allen & Heath".into()), version: None, problem: 28 })), Driver::Missing);
        assert_eq!(unknown_midi(&midi), vec!["Launchkey Mini".to_string()]);
    }

    #[test]
    fn routing_follows_the_channel_count() {
        let two = plan_for(&Card { host: "WASAPI".into(), name: "Speakers (Realtek)".into(), outputs: 2 });
        assert_eq!(two.mixing, MixingMode::Internal);
        assert_eq!(two.outputs.master, [Some(0), Some(1)]);
        assert_eq!(two.outputs.monitor, [None, None]);
        assert!(two.note.contains("master only") && two.note.contains("cue"), "{}", two.note);
        let four = plan_for(&Card { host: "ASIO".into(), name: "Mixtrack Pro FX ASIO".into(), outputs: 4 });
        assert_eq!((four.mixing, four.outputs.master, four.outputs.monitor), (MixingMode::Internal, [Some(0), Some(1)], [Some(2), Some(3)]));
        let db2 = plan_for(&Card { host: "ASIO".into(), name: "Xone:DB2 USB ASIO driver".into(), outputs: 8 });
        assert_eq!(db2.mixing, MixingMode::External);
        assert_eq!(db2.outputs.decks, [[Some(0), Some(1)], [Some(4), Some(5)], [Some(2), Some(3)], [Some(6), Some(7)]]);
        // any 8-channel card counts as a DJ mixer's
        assert!(is_dj_mixer(&Card { host: "ASIO".into(), name: "Some 8ch".into(), outputs: 8 }));
        let cards = vec![
            Card { host: "WASAPI".into(), name: "Speakers".into(), outputs: 2 },
            Card { host: "WASAPI".into(), name: "4ch".into(), outputs: 4 },
            Card { host: "ASIO".into(), name: "4ch".into(), outputs: 4 },
        ];
        assert_eq!(best_card(&cards), Some(2));
        let mut with_db2 = cards.clone();
        with_db2.insert(0, Card { host: "ASIO".into(), name: "Xone:DB2 USB ASIO driver".into(), outputs: 8 });
        assert_eq!(best_card(&with_db2), Some(0));
        assert_eq!(best_card(&[]), None);
    }

    fn c(callbacks: u64, gaps: u64) -> Counters {
        Counters { callbacks, gaps, ..Counters::default() }
    }

    #[test]
    fn the_buffer_test_finds_the_lowest_clean_size() {
        // the counters add up over every stream: each size is judged from where it started
        let mut t = BufferTest::new(Some((128, 2048)));
        assert_eq!(t.sizes(), &[128, 256, 384, 512, 768, 1024]);
        assert_eq!(t.step(0.0, c(1000, 0)), Ask::Open(128));
        assert_eq!(t.step(0.1, c(1000, 0)), Ask::Wait); // reopened: counters noted
        assert_eq!(t.step(0.5, c(1010, 0)), Ask::Wait); // callbacks run: the hold starts
        // 128 gaps: the next size is opened
        assert_eq!(t.step(2.0, c(1100, 1)), Ask::Open(256));
        // 256 never starts (no new callbacks): failed after START_S
        assert_eq!(t.step(2.1, c(1100, 1)), Ask::Wait);
        assert_eq!(t.step(2.2, c(1100, 1)), Ask::Wait);
        assert_eq!(t.step(2.2 + START_S + 0.1, c(1100, 1)), Ask::Open(384));
        // 384 runs clean for HOLD_S: done, larger sizes need no test
        assert_eq!(t.step(10.0, c(1100, 1)), Ask::Wait);
        assert_eq!(t.step(10.5, c(1105, 1)), Ask::Wait);
        assert_eq!(t.step(10.5 + HOLD_S / 2.0, c(1500, 1)), Ask::Wait);
        assert_eq!(t.step(10.5 + HOLD_S, c(1900, 1)), Ask::Done(Some(384)));
        assert_eq!(t.results, vec![(128, false), (256, false), (384, true)]);
        // a fixed-buffer driver (the DB2: 512 only) is just checked
        let mut f = BufferTest::new(Some((512, 512)));
        assert_eq!(f.sizes(), &[512]);
        assert_eq!(f.step(0.0, c(0, 0)), Ask::Open(512));
        f.step(0.05, c(0, 0));
        f.step(0.1, c(3, 0));
        assert_eq!(f.step(0.1 + HOLD_S, c(900, 0)), Ask::Done(Some(512)));
        // nothing clean at all
        let mut n = BufferTest::new(Some((1024, 1024)));
        n.step(0.0, c(0, 0));
        n.step(0.05, c(0, 0));
        n.step(0.1, c(3, 0));
        assert_eq!(n.step(0.2, c(4, 2)), Ask::Done(None));
        // an odd driver range: its own minimum
        assert_eq!(BufferTest::new(Some((1500, 1600))).sizes(), &[1500]);
    }

    #[test]
    fn profiles_round_trip_match_what_is_plugged_in_and_move_on_a_stick() {
        let p = Profile { name: "Gig: DB2 + 2 X1".into(), card: "Xone:DB2 USB ASIO driver".into(), devices: vec!["Xone:DB2".into(), "Traktor Kontrol X1 MK1".into()], bundle: "# DECKS settings export 1\n@@file settings.txt\nmain_device=Xone:DB2 USB ASIO driver\n".into() };
        let back = Profile::parse(&p.to_text()).unwrap();
        assert_eq!(back, p);
        assert!(Profile::parse("hello").is_err());
        let home = Profile { name: "Home".into(), card: "Speakers (Realtek)".into(), devices: vec![], bundle: String::new() };
        let all = vec![home.clone(), p.clone()];
        let cards = vec!["Speakers (Realtek)".to_string(), "Xone:DB2 USB ASIO driver".to_string()];
        let devs = vec!["Xone:DB2".to_string(), "Traktor Kontrol X1 MK1".to_string()];
        assert_eq!(best_match(&all, &cards, &devs).map(|p| p.name.as_str()), Some("Gig: DB2 + 2 X1"));
        // the X1s unplugged: the gig rig no longer fits, home does
        assert_eq!(best_match(&all, &cards[..1], &[]).map(|p| p.name.as_str()), Some("Home"));
        assert!(best_match(&all, &["Other".to_string()], &[]).is_none());
        // saved, listed, exported (copied) and imported on "another computer"
        let root = std::env::temp_dir().join(format!("hv085-rigs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (a, b, stick) = (root.join("a"), root.join("b"), root.join("stick"));
        let path = save(&a, &p).unwrap();
        save(&a, &home).unwrap();
        assert_eq!(list(&a).iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), vec!["Gig: DB2 + 2 X1", "Home"]);
        std::fs::create_dir_all(&stick).unwrap();
        let on_stick = stick.join(path.file_name().unwrap());
        std::fs::copy(&path, &on_stick).unwrap();
        assert_eq!(import(&b, &on_stick).unwrap(), p);
        assert_eq!(list(&b), vec![p.clone()]);
        delete(&a, "Home").unwrap();
        assert_eq!(list(&a).len(), 1);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_guided_set_up_makes_a_working_mapping_with_leds() {
        use crate::keyboard::{Ctl, CtlType, Device, Io, Mode, Target};
        use crate::midi::{MidiSrc, Port};
        let mut learned: Vec<Option<MidiSrc>> = vec![None; GUIDE.len()];
        learned[0] = Some(MidiSrc::note(0, 11)); // left PLAY
        learned[3] = Some(MidiSrc::cc(0, 28)); // left volume
        let browse = GUIDE.iter().position(|(_, c, _)| *c == Ctl::ListSelect).unwrap();
        learned[browse] = Some(MidiSrc::cc(15, 26));
        let m = guided_mapping("MIXTRACK PRO FX", Some("MIXTRACK PRO FX"), &learned);
        assert_eq!(m.device, Device::Midi { input: Port::Name("MIXTRACK PRO FX".into()), output: Port::Name("MIXTRACK PRO FX".into()) });
        let ins: Vec<_> = m.rows.iter().filter(|r| r.io == Io::In).collect();
        assert_eq!(ins.len(), 3);
        assert_eq!((ins[0].ctl, ins[0].target, ins[0].mode, ins[0].ctype), (Ctl::PlayPause, Target::Deck(0), Mode::Toggle, CtlType::Button));
        assert_eq!((ins[1].ctl, ins[1].ctype), (Ctl::Volume, CtlType::FaderKnob));
        assert_eq!((ins[2].ctl, ins[2].target, ins[2].ctype), (Ctl::ListSelect, Target::Global, CtlType::Encoder));
        // PLAY's light follows the deck
        let outs: Vec<_> = m.rows.iter().filter(|r| r.io == Io::Out).collect();
        assert_eq!(outs.len(), 1);
        assert_eq!((outs[0].ctl, outs[0].midi), (Ctl::PlayPause, Some(MidiSrc::note(0, 11))));
        // no output port: no LED rows
        assert!(guided_mapping("X", None, &learned).rows.iter().all(|r| r.io == Io::In));
        // it survives the mapping file
        let text = m.to_text();
        assert!(text.contains("MIXTRACK PRO FX (guided set-up)"));
        assert_eq!(out_port_for("MIXTRACK PRO FX", &["Microsoft GS Wavetable Synth".into(), "MIXTRACK PRO FX".into()]).as_deref(), Some("MIXTRACK PRO FX"));
        assert_eq!(out_port_for("Pads (MIDIIN)", &["Pads (MIDIOUT)".into()]).as_deref(), Some("Pads (MIDIOUT)"));
        assert_eq!(out_port_for("A", &["B".into()]), None);
    }

    #[test]
    fn shift_makes_a_held_modifier_and_shifted_rows_under_its_condition() {
        use crate::keyboard::{Ctl, Mode};
        use crate::midi::MidiSrc;
        let at = shift_at();
        assert_eq!(GUIDE[at].1, Ctl::Modifier(0));
        let mut learned: Vec<Option<MidiSrc>> = vec![None; GUIDE.len()];
        learned[0] = Some(MidiSrc::note(0, 11)); // left PLAY
        learned[2] = Some(MidiSrc::note(0, 13)); // left SYNC
        learned[at] = Some(MidiSrc::note(0, 63)); // SHIFT
        learned[at + 1] = Some(MidiSrc::note(0, 11)); // SHIFT+PLAY sends PLAY's note (software shift)
        learned[at + 2] = Some(MidiSrc::note(0, 77)); // SHIFT+SYNC sends its own note (hardware shift)
        let m = guided_mapping("Pads", None, &learned);
        let row = |c: Ctl| m.rows.iter().find(|r| r.ctl == c).unwrap();
        let shift = row(Ctl::Modifier(0));
        assert_eq!((shift.mode, shift.value, shift.midi), (Mode::Hold, 1.0, Some(MidiSrc::note(0, 63))));
        // PLAY shares its note with SHIFT+PLAY: PLAY only without SHIFT, KEY LOCK only with it
        assert_eq!(row(Ctl::PlayPause).cond[0], Some((0, 0)));
        assert_eq!(row(Ctl::KeyLock).cond[0], Some((0, 1)));
        // SYNC's shifted job has a note of its own: SYNC needs no condition
        assert_eq!(row(Ctl::Sync).cond[0], None);
        assert_eq!(row(Ctl::SetMaster).cond[0], Some((0, 1)));
        assert!(midi_clashes(&m.rows).is_empty(), "{:?}", midi_clashes(&m.rows));
        // without a SHIFT learned, no shifted rows
        let mut no_shift = learned.clone();
        no_shift[at] = None;
        assert!(guided_mapping("Pads", None, &no_shift).rows.iter().all(|r| r.ctl != Ctl::KeyLock && r.ctl != Ctl::Modifier(0)));
        // the picture: PLAY's cell also says its shifted job; SHIFT in the middle
        let pic = picture(&m.rows);
        let play = pic.iter().find(|c| c.label.starts_with("PLAY")).unwrap();
        assert_eq!((play.label.as_str(), play.col, play.rows.len()), ("PLAY · SH+KEY", 0, 2));
        assert_eq!(pic.iter().find(|c| c.label == "SHIFT").map(|c| c.col), Some(1));
        assert_eq!(pic.iter().find(|c| c.label == "SH+MASTER").map(|c| c.col), Some(0));
        assert_eq!(pic.len(), 4);
    }

    #[test]
    fn a_midi_message_on_two_rows_is_flagged() {
        use crate::keyboard::{Assign, Ctl};
        use crate::midi::MidiSrc;
        let mut a = Assign::new(Ctl::PlayPause);
        a.midi = Some(MidiSrc::note(0, 11));
        let mut b = Assign::new(Ctl::Cue);
        b.midi = Some(MidiSrc::note(0, 11));
        let mut c = Assign::out(Ctl::PlayPause);
        c.midi = Some(MidiSrc::note(0, 11));
        assert_eq!(midi_clashes(&[a.clone(), c.clone()]).len(), 0, "an LED row is no clash");
        let w = midi_clashes(&[a.clone(), b.clone()]);
        assert_eq!(w.len(), 1);
        assert!(w[0].contains("Play/Pause") && w[0].contains("Cue"), "{w:?}");
        // one row with no condition fires under SHIFT too: still a clash
        b.cond = [Some((0, 1)), None];
        assert_eq!(midi_clashes(&[a.clone(), b.clone()]).len(), 1);
        a.cond = [Some((0, 0)), None];
        assert!(midi_clashes(&[a, b]).is_empty(), "opposite modifier conditions keep them apart");
    }

    #[test]
    fn hv197_new_steps_come_before_shift_and_map_to_their_decks_and_fx_units() {
        use crate::keyboard::{Ctl, Target};
        use crate::midi::MidiSrc;
        let at = shift_at();
        for c in [Ctl::JogTurn, Ctl::Hotcue(3), Ctl::LoopIn, Ctl::FxOn] {
            assert!(GUIDE.iter().position(|(_, x, _)| *x == c).unwrap() < at, "{c:?} is asked before SHIFT");
        }
        let mut learned: Vec<Option<MidiSrc>> = vec![None; GUIDE.len()];
        for (k, (_, c, d)) in GUIDE.iter().enumerate().take(at) {
            if matches!((c, d), (Ctl::JogTurn, Some(0)) | (Ctl::FxOn, Some(1)) | (Ctl::PlayPause, Some(2))) {
                learned[k] = Some(MidiSrc::note(0, 30 + k as u8));
            }
        }
        let m = guided_mapping("Pads", None, &learned);
        assert!(m.rows.iter().any(|r| r.ctl == Ctl::JogTurn && r.target == Target::Deck(0)));
        assert!(m.rows.iter().any(|r| r.ctl == Ctl::FxOn && r.target == Target::FxUnit(1)));
        assert!(m.rows.iter().any(|r| r.ctl == Ctl::PlayPause && r.target == Target::Deck(2)));
    }

    #[test]
    fn the_guide_covers_two_decks_and_spots_a_control_learned_twice() {
        let left = GUIDE.iter().filter(|(_, _, d)| *d == Some(0)).count();
        let right = GUIDE.iter().filter(|(_, _, d)| *d == Some(1)).count();
        assert_eq!(left, right);
        assert!(GUIDE.iter().any(|(_, c, _)| *c == crate::keyboard::Ctl::Crossfader));
        let learned = vec![Some(1u32), None, Some(7)];
        assert_eq!(clash(&learned, &7), Some(2));
        assert_eq!(clash(&learned, &3), None);
    }
}
