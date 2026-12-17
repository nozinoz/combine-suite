//! HV-049: the pre-gig check. One click reads everything a set depends on and gives a plain list of
//! pass, fix (with the fix in plain words) and note, and writes it to the health log ("pregig", one
//! line per check and a summary). HV-046's Devices page uses the same readers.
//!
//! Everything here only reads: the audio supervisor's state and the health log (no second stream,
//! no reset, no request to the DB2's driver: rule 7 and rule 8), Windows' device and power
//! settings (devprobe.rs), the analysis cache and the free disk space. Nothing changes a setting.

use std::cmp::Ordering;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use crate::devprobe::{Connection, Power, UsbDev};
use crate::health::{DeviceInfo, Stats};

/// How a check came out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Pass,
    /// Something to sort out before the set; `fix` says how.
    Fix,
    /// Worth knowing; nothing has to change.
    Note,
}

impl Level {
    pub fn word(self) -> &'static str {
        match self {
            Level::Pass => "PASS",
            Level::Fix => "FIX",
            Level::Note => "NOTE",
        }
    }
}

/// HV-165: what "Fix it for me" can do for an item, when the problem lives in Harvesta's own state (its sound-card, rate and buffer
/// settings, a controller's mapping). Never a Windows setting, DJ or Gig mode, a driver or a music file (see pregigfix.rs).
#[derive(Clone, Debug, PartialEq)]
pub enum Fixable {
    /// Play on the mixer's sound card, on its ASIO driver.
    MixerCard,
    /// Play on the card the rig in use names.
    RigCard(String),
    Rate(u32),
    Buffer(u32),
    /// A plugged-in known controller (by its name in rig.rs) has no mapping on this MIDI port.
    Mapping { controller: String, port: String },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub level: Level,
    pub title: String,
    pub detail: String,
    /// What to do, in plain words (empty for a pass).
    pub fix: String,
    /// How long reading it took (`run` sets it; the health line ends with it, so a slow check
    /// names the item that was slow).
    pub took: Duration,
    /// HV-165: "Fix it for me" can do this one (None: the instructions in `fix` are for the user).
    pub fixable: Option<Fixable>,
}

fn item(level: Level, title: &str, detail: impl Into<String>, fix: impl Into<String>) -> Item {
    Item { level, title: title.into(), detail: detail.into(), fix: fix.into(), took: Duration::ZERO, fixable: None }
}

impl Item {
    /// A problem that "Fix it for me" can fix.
    pub fn fixable(title: &str, detail: impl Into<String>, fix: impl Into<String>, k: Fixable) -> Item {
        Item { fixable: Some(k), ..item(Level::Fix, title, detail, fix) }
    }
    fn with_fix(mut self, k: Fixable) -> Item {
        self.fixable = Some(k);
        self
    }
}
fn pass(title: &str, detail: impl Into<String>) -> Item {
    item(Level::Pass, title, detail, "")
}

/// The health log line for a check, with the time it took: "PASS Lid: ... (0.00 s)".
pub fn log_text(i: &Item) -> String {
    let t = i.took.as_secs_f64();
    if i.fix.is_empty() { format!("{} {}: {} ({t:.2} s)", i.level.word(), i.title, i.detail) } else { format!("{} {}: {} Fix: {} ({t:.2} s)", i.level.word(), i.title, i.detail, i.fix) }
}

/// The summary line's time: the whole check, and the slowest item when one took over 1.5 s
/// (the DB2 stream's item always takes its 1 s callback window).
pub fn took_text(items: &[Item], took: Duration) -> String {
    // rev: the first of equally slow items (the power items share one read)
    match items.iter().rev().max_by_key(|i| i.took).filter(|i| i.took > Duration::from_millis(1500)) {
        Some(i) => format!("{:.1} s; the slowest: {}, {:.1} s", took.as_secs_f64(), i.title, i.took.as_secs_f64()),
        None => format!("{:.1} s", took.as_secs_f64()),
    }
}

/// "3 pass, 1 to fix, 2 notes".
pub fn summary(items: &[Item]) -> String {
    let n = |l: Level| items.iter().filter(|i| i.level == l).count();
    let (p, f, o) = (n(Level::Pass), n(Level::Fix), n(Level::Note));
    let verdict = if f == 0 { "ready for the set" } else { "not ready: fix the items marked FIX" };
    format!("{p} pass, {f} to fix, {o} {}: {verdict}", if o == 1 { "note" } else { "notes" })
}

// ---- the health log --------------------------------------------------------------------------------

/// An event line of the health log: its local time (seconds, `civil_secs`), kind and detail.
#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub t: i64,
    pub kind: String,
    pub detail: String,
}

/// A JSON string field of a health log line, unescaped (the log writes only these escapes).
fn json_str(line: &str, key: &str) -> Option<String> {
    let start = line.find(&format!("\"{key}\":\""))? + key.len() + 4;
    let mut out = String::new();
    let mut chars = line[start..].chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => return Some(out),
            '\\' => match chars.next()? {
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                'u' => {
                    let hex: String = chars.by_ref().take(4).collect();
                    out.push(char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?);
                }
                c => out.push(c),
            },
            c => out.push(c),
        }
    }
    None
}

/// Local time text "2026-11-07T12:32:08" as seconds since 1970-01-01 (local, no time zone).
pub fn civil_secs(t: &str) -> Option<i64> {
    let n = |r: std::ops::Range<usize>| t.get(r)?.parse::<i64>().ok();
    let (y, m, d, h, mi, s) = (n(0..4)?, n(5..7)?, n(8..10)?, n(11..13)?, n(14..16)?, n(17..19)?);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    // days from civil (Howard Hinnant's algorithm)
    let y2 = if m <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    Some(days * 86400 + h * 3600 + mi * 60 + s)
}

/// Now, as `civil_secs` counts.
pub fn now_secs() -> i64 {
    let (y, m, d, h, mi, s) = crate::library::local_now();
    civil_secs(&format!("{y:04}-{m:02}-{d:02}T{h:02}:{mi:02}:{s:02}")).unwrap_or(0)
}

/// The event in a health log line (status lines have none).
pub fn parse_event(line: &str) -> Option<Event> {
    if !line.contains("\"event\":\"") {
        return None;
    }
    Some(Event { t: civil_secs(&json_str(line, "t")?)?, kind: json_str(line, "event")?, detail: json_str(line, "detail").unwrap_or_default() })
}

/// The DB2's last 24 hours.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Db2Health {
    /// The watchdog found the stream silent ("device_stalled").
    pub stalls: u32,
    /// The driver reported an error, or the DB2 left USB.
    pub losses: u32,
    /// Resets sent (port cycle or Windows' restart), and those asked for on the Devices page.
    pub resets: u32,
    pub resets_asked: u32,
    /// The sound came back on the DB2 after a loss, stall or reset.
    pub recoveries: u32,
    /// The user was asked to switch it off and on.
    pub power_cycles_asked: u32,
    /// Opens that failed.
    pub failed_opens: u32,
    /// Dropouts on the sound card in use: callbacks more than 30 ms after the one before.
    pub gaps: u32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct X1Health {
    pub connects: u32,
    pub losses: u32,
    pub open_errors: u32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LaptopHealth {
    /// The health tick came more than 20 ms late (the whole machine stopped).
    pub machine_stops: u32,
    pub keep_awake_failed: u32,
    pub starts: u32,
}

/// The health log's last 24 hours per device.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Health {
    pub db2: Db2Health,
    pub x1: Vec<(String, X1Health)>,
    pub laptop: LaptopHealth,
    pub files: usize,
    pub events: usize,
}

impl Health {
    pub fn x1(&self, serial: &str) -> X1Health {
        self.x1.iter().find(|(s, _)| s.eq_ignore_ascii_case(serial)).map(|(_, h)| h.clone()).unwrap_or_default()
    }
}

/// "N callbacks came" / "1 callback came" at the start of a callback_gap line.
fn leading_count(detail: &str) -> u32 {
    detail.split_whitespace().next().and_then(|w| w.parse().ok()).unwrap_or(1)
}

/// Counts the events at or after `since` (`civil_secs`).
pub fn count(events: impl IntoIterator<Item = Event>, since: i64) -> Health {
    let mut h = Health::default();
    for e in events.into_iter().filter(|e| e.t >= since) {
        h.events += 1;
        let db2 = crate::db2::is_db2(&e.detail);
        match e.kind.as_str() {
            "device_stalled" if db2 => h.db2.stalls += 1,
            "device_lost" | "device_disconnected" if db2 => h.db2.losses += 1,
            "device_reopened" if db2 => h.db2.recoveries += 1,
            "open_failed" | "reopen_failed" if db2 => h.db2.failed_opens += 1,
            "reset_asked" => h.db2.resets_asked += 1,
            "db2_reset" if e.detail.contains("asking Windows to restart") => h.db2.resets += 1,
            "db2_reset" if e.detail.contains("asked to switch it off and on") => h.db2.power_cycles_asked += 1,
            "callback_gap" => h.db2.gaps += leading_count(&e.detail),
            "sampler_late" => h.laptop.machine_stops += 1,
            "keep_awake_failed" => h.laptop.keep_awake_failed += 1,
            "start" => h.laptop.starts += 1,
            "x1" => {
                let serial = e.detail.split([' ', ':']).next().unwrap_or_default().to_string();
                if serial.is_empty() {
                    continue;
                }
                let i = match h.x1.iter().position(|(s, _)| *s == serial) {
                    Some(i) => i,
                    None => {
                        h.x1.push((serial.clone(), X1Health::default()));
                        h.x1.len() - 1
                    }
                };
                let x = &mut h.x1[i].1;
                let rest = &e.detail[serial.len()..];
                if rest.starts_with(" connected") {
                    x.connects += 1;
                } else if rest.starts_with(" lost") {
                    x.losses += 1;
                } else if rest.starts_with(": could not open") {
                    x.open_errors += 1;
                }
            }
            _ => {}
        }
    }
    h
}

/// The health logs (`health-*.jsonl`) in `dir`, oldest first; with `newer_than`, only those
/// written to since then.
pub fn log_files(dir: &Path, newer_than: Option<std::time::SystemTime>) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .filter(|e| {
                    let n = e.file_name().to_string_lossy().to_string();
                    n.starts_with("health-") && n.ends_with(".jsonl")
                })
                .filter(|e| newer_than.is_none_or(|t| e.metadata().and_then(|m| m.modified()).is_ok_and(|m| m >= t)))
                .map(|e| e.path())
                .collect()
        })
        .unwrap_or_default();
    // the names carry the start time, so their order is the order of the runs
    v.sort();
    v
}

/// The events of one log file.
pub fn read_events(path: &Path) -> Vec<Event> {
    std::fs::read_to_string(path).map(|s| s.lines().filter_map(parse_event).collect()).unwrap_or_default()
}

/// The last 24 hours of every health log in the log folder.
pub fn health_24h() -> Health {
    let dir = crate::health::log_dir();
    let since = now_secs() - 24 * 3600;
    let cutoff = std::time::SystemTime::now().checked_sub(Duration::from_secs(25 * 3600));
    let files = log_files(&dir, cutoff);
    let mut h = count(files.iter().flat_map(|f| read_events(f)), since);
    h.files = files.len();
    h
}

/// This run's health log (the newest; Harvesta runs one copy at a time) and its events.
pub fn current_events() -> Vec<Event> {
    log_files(&crate::health::log_dir(), None).last().map(|p| read_events(p)).unwrap_or_default()
}

fn last<'a>(events: &'a [Event], kinds: &[&str]) -> Option<&'a Event> {
    events.iter().rev().find(|e| kinds.contains(&e.kind.as_str()))
}

// ---- versions ------------------------------------------------------------------------------------

/// The Xone:DB2 driver Harvesta is tested with (Ploytec, built for Allen & Heath, Feb 2018; the
/// last there is), and the Kontrol X1 MK1 driver on the laptop (Native Instruments).
pub const DB2_DRIVER_GOOD: &str = "2.9.91.0";
pub const X1_DRIVER_GOOD: &str = "3.0.1.648";

/// Dotted versions compared number by number ("2.9.91.0" against "2.9.9").
pub fn version_cmp(a: &str, b: &str) -> Ordering {
    let nums = |s: &str| s.split(['.', ',']).map(|p| p.trim().parse::<u64>().unwrap_or(0)).collect::<Vec<_>>();
    let (mut x, mut y) = (nums(a), nums(b));
    let n = x.len().max(y.len());
    x.resize(n, 0);
    y.resize(n, 0);
    x.cmp(&y)
}

/// The DB2's driver: below 2.9.91 is flagged; newer than what Harvesta is tested with is a note.
pub fn db2_driver(v: Option<&str>) -> (Level, String) {
    match v {
        None => (Level::Fix, "No driver version (is the mixer's driver installed?). Install its Windows driver 2.9.91 from the maker's site.".into()),
        Some(v) => match version_cmp(v, DB2_DRIVER_GOOD) {
            Ordering::Less => (Level::Fix, format!("Driver {v} is older than {DB2_DRIVER_GOOD}, the one Harvesta is tested with. Install the maker's driver 2.9.91.")),
            Ordering::Equal => (Level::Pass, format!("Driver {v}, the one Harvesta is tested with.")),
            Ordering::Greater => (Level::Note, format!("Driver {v} is newer than {DB2_DRIVER_GOOD}, the one Harvesta is tested with. Play a test mix before the set.")),
        },
    }
}

/// The X1's driver: anything but the known-good version is a note.
pub fn x1_driver(v: Option<&str>) -> (Level, String) {
    match v {
        None => (Level::Fix, "No driver version (is the controller's driver installed?). Install it with the maker's installer (Native Access).".into()),
        Some(v) if version_cmp(v, X1_DRIVER_GOOD) == Ordering::Equal => (Level::Pass, format!("Driver {v}, the one Harvesta is tested with.")),
        Some(v) => (Level::Note, format!("Driver {v}; Harvesta is tested with {X1_DRIVER_GOOD}. Check that both units drive their decks before the set.")),
    }
}

/// HV-035: the DB2's audio firmware from the kind of its PCM pipes, as its hub keeps them: 1.0.x
/// streams over bulk endpoints (0x05 out, 0x86 in), 1.2.0 over interrupt endpoints. Reading the
/// version itself would be a vendor request to the driver, which interrupts the sound (rule 7).
pub fn db2_firmware(c: &Connection) -> (Level, String) {
    let kind = |ep: u8| c.pipes.iter().find(|p| p.endpoint == ep).map(|p| p.kind);
    match (kind(0x05), kind(0x86)) {
        (Some(3), Some(3)) => (Level::Pass, format!("Audio firmware 1.2 (the newer version); USB revision {:04x}.", c.bcd_device)),
        (Some(2), _) | (_, Some(2)) => (
            Level::Fix,
            "Audio firmware 1.0: an older firmware known to cause audio drop-outs. Update it to 1.2.0 with the maker's firmware updater, on a day that isn't a gig day.".into(),
        ),
        _ => (Level::Note, "The audio device is not open right now, so its firmware version cannot be checked.".to_string()),
    }
}

// ---- the checks ----------------------------------------------------------------------------------

/// What the audio supervisor says about the stream, read without touching it.
#[derive(Clone, Debug, Default)]
pub struct StreamFacts {
    pub connected: bool,
    pub device: String,
    pub host: String,
    pub channels: u16,
    pub rate: u32,
    pub buffer: u32,
    pub want_buffer: u32,
    /// Callbacks came during the check (counted twice, a second apart).
    pub moving: bool,
    pub first_callback_ms: u64,
    pub banner: Option<String>,
    /// The health log's last first_callback detail.
    pub first_callback: Option<String>,
}

/// The gig rate.
pub const RATE: u32 = 48000;
/// The buffer the DB2's driver is set to for a set (as in Traktor).
pub const GIG_BUFFER: u32 = 512;

pub fn stream_item(f: &StreamFacts) -> Item {
    const T: &str = "Mixer stream";
    let reset = "Use Reset the mixer on the Devices page (Help > Devices), or switch the mixer off and on.";
    if !f.connected {
        let why = f.banner.clone().unwrap_or_else(|| "no sound card is playing".into());
        return item(Level::Fix, T, format!("Not running: {why}."), "Switch the mixer on, check its USB cable (straight into the laptop), and choose it in Preferences > Audio Setup.");
    }
    if !crate::db2::is_db2(&f.device) {
        return item(Level::Fix, T, format!("Harvesta plays on {}, not the mixer.", f.device), "Choose the mixer (ASIO) as the Audio Device in Preferences > Audio Setup.").with_fix(Fixable::MixerCard);
    }
    if !f.host.eq_ignore_ascii_case(crate::audio::ASIO) {
        return item(Level::Fix, T, format!("The mixer plays through {}, not its ASIO driver.", f.host), "Choose ASIO as the Audio Driver in Preferences > Audio Setup, then the mixer.").with_fix(Fixable::MixerCard);
    }
    if f.first_callback_ms == 0 || !f.moving {
        return item(Level::Fix, T, "The mixer is open but does not call back: no sound would come out.", reset);
    }
    if f.rate != RATE {
        return item(Level::Fix, T, format!("It runs at {} Hz, not 48 kHz.", f.rate), "Set 48000 Hz in Preferences > Audio Setup and in the mixer's control panel.").with_fix(Fixable::Rate(RATE));
    }
    let want = if f.want_buffer > 0 { f.want_buffer } else { GIG_BUFFER };
    if f.buffer != want {
        return item(Level::Fix, T, format!("Its buffer is {} frames, not {want}.", f.buffer), format!("Set the buffer to {want} in the mixer's ASIO control panel (Preferences > Audio Setup > Settings), then restart Harvesta.")).with_fix(Fixable::Buffer(want));
    }
    let first = f.first_callback.as_deref().and_then(|d| d.split(": ").nth(1)).map(|s| format!("; first callback {}", s.split(", at Unix").next().unwrap_or(s))).unwrap_or_default();
    pass(T, format!("Playing over ASIO at 48 kHz, {} frames ({:.1} ms), {} outputs{first}.", f.buffer, f.buffer as f64 * 1000.0 / RATE as f64, f.channels))
}

/// The "audio_cpus" line of this run.
pub fn cpus_item(line: Option<&str>) -> Item {
    const T: &str = "Audio processors";
    match line {
        None => item(Level::Note, T, "This run's health log has no audio_cpus line.", "Restart Harvesta normally (not a screenshot or test run)."),
        Some(l) if l.contains("runs on processors") => pass(T, format!("The {}", l.trim_start_matches("the "))),
        Some(l) => item(Level::Fix, T, format!("The {}", l.trim_start_matches("the ")), "Restart Harvesta without HARVESTA_AUDIO_CPU0=1 (that setting is for soak comparisons only)."),
    }
}

/// The last "callback_thread" line of this run: MMCSS Pro Audio, no power throttling, its processors.
pub fn thread_item(line: Option<&str>) -> Item {
    const T: &str = "Audio thread";
    let Some(l) = line else {
        return item(Level::Fix, T, "No callback thread line in this run's health log: the sound card has not called back yet.", "Get the sound card playing first (the check above).");
    };
    let missing: Vec<&str> = [("MMCSS Pro Audio", "the Pro Audio priority (MMCSS)"), ("power throttling off", "power throttling off"), ("on its chosen processors", "its chosen processors")]
        .into_iter()
        .filter(|(k, _)| !l.contains(k))
        .map(|(_, w)| w)
        .collect();
    if missing.is_empty() {
        pass(T, "Pro Audio priority (MMCSS), power throttling off, on its chosen processors.")
    } else {
        item(Level::Fix, T, format!("Windows did not give the audio thread {}.", missing.join(", ")), "Restart Harvesta. If it repeats, send the health log to Dev.")
    }
}

/// HV-043: the last keep_awake line of this run.
pub fn awake_item(last: Option<&Event>) -> Item {
    const T: &str = "Keep-awake";
    match last {
        Some(e) if e.kind == "keep_awake" && e.detail.starts_with("on") => pass(T, "Held: the screen and the computer stay on while Harvesta plays (powercfg /requests lists Harvesta)."),
        Some(e) if e.kind == "keep_awake_failed" => item(Level::Fix, T, format!("Windows refused the request ({}).", e.detail), "Restart Harvesta. Until then, set Screen and Sleep to Never in Settings > System > Power & battery."),
        _ => item(Level::Fix, T, "Not held: no sound card is playing.", "Get the sound card playing first; the request is held while it plays."),
    }
}

fn minutes(s: u32) -> String {
    if s % 3600 == 0 { format!("{} h", s / 3600) } else { format!("{} min", s.div_ceil(60)) }
}

/// The power plan, the power source, USB selective suspend, sleep and screen-off, and the lid.
/// `awake`: Harvesta's keep-awake request is held (it holds off idle sleep and screen-off, not the lid).
pub fn power_items(p: Option<&Power>, awake: bool) -> Vec<Item> {
    let Some(p) = p else {
        return vec![item(Level::Note, "Power settings", "Windows' power settings could not be read.", "Check them by hand: Settings > System > Power & battery.")];
    };
    let mut v = Vec::new();
    let plan = if p.plan.is_empty() { p.plan_guid.clone() } else { p.plan.clone() };
    let mode = match p.overlay_guid.as_deref() {
        Some(crate::devprobe::OVERLAY_BEST) => ", power mode Best performance",
        Some(crate::devprobe::OVERLAY_SAVER) => ", power mode Best power efficiency",
        Some(_) => ", power mode Balanced",
        None => "",
    };
    let fast = [crate::devprobe::PLAN_HIGH, crate::devprobe::PLAN_ULTIMATE].contains(&p.plan_guid.as_str()) || p.overlay_guid.as_deref() == Some(crate::devprobe::OVERLAY_BEST);
    v.push(if p.overlay_guid.as_deref() == Some(crate::devprobe::OVERLAY_SAVER) {
        item(Level::Fix, "Power plan", format!("{plan}{mode}: the processor is slowed to save power."), "Settings > System > Power & battery > Power mode: Best performance.")
    } else if fast {
        pass("Power plan", format!("{plan}{mode}."))
    } else {
        item(Level::Note, "Power plan", format!("{plan}{mode}."), "Best performance may give the audio more headroom: Settings > System > Power & battery > Power mode. Change the power plan before a gig, not during one.")
    });
    v.push(if p.on_ac { pass("Power source", "On the charger.") } else { item(Level::Fix, "Power source", "The laptop runs on its battery: Windows saves power then.", "Plug in the charger.") });
    v.push(match p.usb_suspend {
        Some(0) => pass("USB selective suspend", "Off: Windows does not put the mixer or the controllers to sleep."),
        Some(_) => item(
            Level::Fix,
            "USB selective suspend",
            "On: Windows may put an idle USB device to sleep.",
            "Control Panel > Power Options > Change plan settings > Change advanced power settings > USB settings > USB selective suspend setting: Disabled.",
        ),
        None => item(Level::Note, "USB selective suspend", "Not offered by this power plan.", ""),
    });
    let src = if p.on_ac { "plugged in" } else { "on battery" };
    let timers: Vec<String> = [("sleep", p.sleep_s), ("hibernate", p.hibernate_s), ("screen off", p.screen_s)]
        .into_iter()
        .filter_map(|(what, s)| s.filter(|&s| s > 0).map(|s| format!("{what} after {}", minutes(s))))
        .collect();
    v.push(if timers.is_empty() {
        pass("Sleep and screen", format!("Never ({src})."))
    } else if awake {
        item(Level::Note, "Sleep and screen", format!("{} ({src}); Harvesta's keep-awake request holds them off while it plays.", timers.join(", ")), "")
    } else {
        item(Level::Fix, "Sleep and screen", format!("{} ({src}), and Harvesta's keep-awake request is not held now.", timers.join(", ")), "Start the sound (the request is held while it plays), or set them to Never in Settings > System > Power & battery.")
    });
    v.push(match p.lid {
        Some(0) => pass("Lid", format!("Closing the lid does nothing ({src}).")),
        Some(a) => {
            let what = match a {
                1 => "sleep",
                2 => "hibernate",
                _ => "shut down",
            };
            item(Level::Fix, "Lid", format!("Closing the lid would {what} the laptop ({src}), keep-awake or not."), "Keep the lid open, or Control Panel > Power Options > Choose what closing the lid does: Do nothing.")
        }
        None => item(Level::Note, "Lid", "The lid setting could not be read.", "Keep the lid open during the set."),
    });
    v
}

/// The X1 module's words for a unit, from the header's report ("A+C KOQMMTS7: connected, driving
/// its decks; B+D ...").
pub fn module_state(detail: &str, serial: &str) -> Option<String> {
    detail.split("; ").find_map(|seg| seg.find(&format!("{serial}: ")).map(|i| seg[i + serial.len() + 2..].to_string()))
}

/// One X1 by serial: on USB (and its driver), and what the X1 module does with it.
pub fn x1_item(serial: &str, decks: &str, dev: Option<&UsbDev>, module: Option<&str>) -> Item {
    let title = format!("Controller {serial} (decks {decks})");
    let Some(d) = dev else {
        return item(Level::Fix, &title, "Not on USB.", format!("Plug in the controller with serial {serial} (on its underside) and check its USB cable."));
    };
    if d.problem != 0 {
        return item(Level::Fix, &title, format!("Windows reports a problem with it (code {}).", d.problem), "Unplug it and plug it in again; if it stays, reinstall the controller's driver with Native Access.");
    }
    let (_, drv) = x1_driver(d.driver_version.as_deref());
    match module {
        // with what its self-recovery needed this session, if anything: "(recovered: start resent 1×, ...)"
        Some(m) if m.contains("driving its decks") => {
            let recovered = m.split_once("driving its decks").map(|(_, r)| r).unwrap_or_default();
            pass(&title, format!("On USB and driving its decks{recovered}. {drv}"))
        }
        // still starting, or recovering by itself (start sequence again, reopens): not yet the user's job
        Some(m) if m.contains("waiting for its first report") && !m.contains(crate::x1::RECOVERY_GAVE_UP) => {
            item(Level::Note, &title, format!("On USB and starting (recovering): the controller module says: {m}. {drv}"), "Wait a few seconds and run the check again.")
        }
        Some(m) => item(Level::Fix, &title, format!("On USB, but the controller module says: {m}. {drv}"), "Press a button on it. If it stays, close Traktor and Controller Editor, unplug the unit for 2 s and plug it in again."),
        None => item(Level::Fix, &title, format!("On USB, but the controller module has not taken it. {drv}"), "Close Traktor and Controller Editor, unplug the unit for 2 s and plug it in again."),
    }
}

/// The LED test: every LED of each unit the module drives is lit for 1 s (x1::led_test); only
/// the eye can tell whether all of them came on.
pub fn led_item(serials: &[&str]) -> Item {
    for s in serials {
        crate::x1::led_test(s);
    }
    item(Level::Note, "Controller LED test", format!("Every LED on {} lit for 1 s.", if serials.is_empty() { "no unit (none is driven)".to_string() } else { serials.join(" and ") }), "Look at both units during the flash: each light should come on. One that stays dark is a broken LED.")
}

/// The DB2 on USB: its ASIO driver, the driver's version and its audio firmware. `asio`: the
/// ASIO drivers installed (rc.36: the "connected but no ASIO driver" warning and the driver's
/// page moved here from Setup's System check, HV-085).
pub fn db2_device_item(dev: Option<&UsbDev>, conn: Option<&Result<Connection, String>>, asio: &[String]) -> Item {
    const T: &str = "Mixer driver and firmware";
    let Some(d) = dev else {
        return item(Level::Fix, T, "The mixer is not on USB.", "Switch the mixer on and plug its USB cable straight into the laptop, not through a monitor hub or dock (they may not pass it through).");
    };
    if !asio.iter().any(|a| crate::syscheck::is_db2(a)) {
        return item(
            Level::Fix,
            T,
            "Connected, but its ASIO driver is not installed. External mixing (each deck on its own mixer channel) needs the mixer's Windows driver.",
            format!("Install the mixer's Windows driver from the maker: {}", crate::syscheck::DB2_DRIVER_PAGE),
        );
    }
    let (dl, dt) = db2_driver(d.driver_version.as_deref());
    let (fl, ft) = match conn {
        Some(Ok(c)) => db2_firmware(c),
        Some(Err(e)) => (Level::Note, format!("The firmware could not be read from its hub: {e}.")),
        None => (Level::Note, "The firmware was not read.".to_string()),
    };
    let level = [dl, fl].into_iter().max_by_key(|l| match l {
        Level::Fix => 2,
        Level::Note => 1,
        Level::Pass => 0,
    });
    let level = level.unwrap_or(Level::Pass);
    if level == Level::Pass { pass(T, format!("{dt} {ft}")) } else { item(level, T, format!("{dt} {ft}"), "See above.") }
}

/// The analysis version track.rs saves with (`ANALYSIS_VERSION`, private there; a test below
/// fails when it changes, so this follows it).
pub const ANALYSIS_VERSION_SEEN: u32 = 3;

/// Is a saved analysis (track.rs's `.analysis` text) the one for this file as it is now: the same
/// path, size, modified time and analysis version, written to its end? The tempo range is not
/// compared (a different Analyze range only re-analyses that one load). An analysis of an older version still
/// counts as analysed (HV-012: it is used as it is; the count of older ones is `track::older_analysis_count`).
pub fn cache_valid(text: &str, path: &str, size: u64, secs: u64, nanos: u32) -> bool {
    if !text.starts_with("#HARVESTA-ANALYSIS 1\n") || text.lines().last() != Some("#END") {
        return false;
    }
    let get = |k: &str| text.lines().find_map(|l| l.strip_prefix(k).and_then(|r| r.strip_prefix('=')));
    get("path") == Some(&path.replace(['\n', '\r'], " ")) && get("version").and_then(|v| v.parse::<u32>().ok()).is_some_and(|v| v <= ANALYSIS_VERSION_SEEN) && get("size") == Some(&size.to_string()) && get("mtime") == Some(&format!("{secs}.{nanos}"))
}

/// Has `path` a valid saved analysis in `dir`?
pub fn analysed(dir: &Path, path: &Path) -> bool {
    let Ok(m) = std::fs::metadata(path) else { return false };
    let Some(since) = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()) else { return false };
    let file = dir.join(format!("{}.analysis", crate::library::hash_str(&path.to_string_lossy())));
    std::fs::read_to_string(file).is_ok_and(|t| cache_valid(&t, &path.to_string_lossy(), m.len(), since.as_secs(), since.subsec_nanos()))
}

/// (analysed, total) for the set (the list shown in the browser) and the collection; `partial`
/// when the time ran out before every track was looked at.
pub fn analysis_item(set: (usize, usize), coll: (usize, usize), partial: bool) -> Item {
    const T: &str = "Tracks analysed";
    let more = if partial { " (the check ran out of time; the rest was not looked at)" } else { "" };
    let coll_text = format!("{} of {} collection tracks", coll.0, coll.1);
    if set.1 == 0 {
        return item(Level::Note, T, format!("No tracks in the list shown in the browser; {coll_text} are analysed{more}."), "Open the set's playlist in the browser and run the check again.");
    }
    if set.0 < set.1 {
        return item(
            Level::Fix,
            T,
            format!("{} of the {} tracks in the list shown are not analysed, so they load slowly; {coll_text} are analysed{more}.", set.1 - set.0, set.1),
            "Select the playlist's tracks and run Analyze on them (right-click in the browser), then check again.",
        );
    }
    if coll.0 < coll.1 {
        return item(Level::Note, T, format!("All {} tracks in the list shown are analysed; {coll_text} are{more}.", set.1), "Run Analyze on the whole collection when there is time, so any track loads fast.");
    }
    pass(T, format!("All {} tracks in the list shown and all {} collection tracks are analysed{more}.", set.1, coll.1))
}

/// HV-144 (a): the list's longest tracks, all on the four decks, against the computer's RAM. None when it fits.
pub fn long_tracks_item(set_secs: &[(String, f64)], ram: Option<u64>) -> Option<Item> {
    let (text, names) = crate::memguard::set_notice(set_secs, ram)?;
    let which = if names.is_empty() { String::new() } else { format!(" The long ones: {}.", names.join(", ")) };
    Some(item(Level::Note, "Long tracks and memory", format!("{text}{which}"), "Play the very long recordings from a computer with more RAM, or use shorter files; a deck keeps a whole track in memory."))
}

/// A 3-hour recording at 48 kHz, 16-bit stereo, is about 2.1 GB; with room to spare.
pub const RECORDING_SPACE: u64 = 3_000_000_000;

pub fn disk_item(free: Option<u64>, dir: &Path) -> Item {
    const T: &str = "Disk space for recording";
    let drive = dir.components().next().map(|c| c.as_os_str().to_string_lossy().to_string()).unwrap_or_default();
    match free {
        Some(f) if f >= RECORDING_SPACE => pass(T, format!("{:.0} GB free on {drive} (a 3-hour recording takes about 2 GB).", f as f64 / 1e9)),
        Some(f) => item(Level::Fix, T, format!("Only {:.1} GB free on {drive}; a 3-hour recording takes about 2 GB.", f as f64 / 1e9), "Free some space on that drive, or choose another recording folder in Preferences > Mix Recorder."),
        None => item(Level::Note, T, format!("The free space on {drive} could not be read."), "Check it in File Explorer."),
    }
}

// ---- the run ---------------------------------------------------------------------------------------

/// What the check needs from the user interface (taken on its thread, then read on the check's).
pub struct Input {
    pub stats: Arc<Stats>,
    pub status: crate::audio::Status,
    pub device: DeviceInfo,
    pub want_buffer: u32,
    /// The tracks in the list shown in the browser, and the whole collection.
    pub set: Vec<PathBuf>,
    pub collection: Vec<PathBuf>,
    pub rec_dir: PathBuf,
    /// HV-085: the rig in use, when it is not the gig rig (Xone:DB2 + two X1s): the checks then
    /// follow its sound card, buffer and controllers.
    pub rig: Option<RigExpect>,
    /// HV-088: DJ power mode's status (None: not part of this check).
    pub dj: Option<crate::djmode::Status>,
    /// HV-144 (a): the (title, seconds) of the tracks in the list shown, and the computer's RAM, for the long-tracks line.
    pub set_secs: Vec<(String, f64)>,
    pub ram_bytes: Option<u64>,
}

/// HV-085: what the rig in use expects (from its rig profile and its mappings).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RigExpect {
    pub name: String,
    /// Its sound card (empty: any).
    pub card: String,
    /// Its buffer (0: the driver's default).
    pub buffer: u32,
    /// Known devices it uses (rig.rs KNOWN names).
    pub devices: Vec<String>,
    /// The MIDI input ports its mappings listen to.
    pub midi: Vec<String>,
}

impl RigExpect {
    pub fn has(&self, known: &str) -> bool {
        self.devices.iter().any(|d| d == known)
    }
    /// The gig rig's own checks apply (its DB2 stream, firmware, both X1s).
    pub fn is_gig_rig(&self) -> bool {
        self.has("Xone:DB2") || crate::db2::is_db2(&self.card)
    }
}

/// HV-085: the sound card of a rig that is not the gig rig: it plays, on its card, with its
/// buffer.
pub fn rig_stream_item(f: &StreamFacts, rig: &RigExpect) -> Item {
    let t = format!("Sound card ({})", rig.name);
    if !f.connected {
        let why = f.banner.clone().unwrap_or_else(|| "no sound card is playing".into());
        return item(Level::Fix, &t, format!("Not running: {why}."), "Plug the sound card in, then choose it in Preferences > Audio Setup (or Help > Set Up This Rig).");
    }
    if !rig.card.is_empty() && f.device != rig.card {
        return item(Level::Fix, &t, format!("Harvesta plays on {}, not on this rig's {}.", f.device, rig.card), format!("Choose {} in Preferences > Audio Setup, or switch to the rig that uses {}.", rig.card, f.device)).with_fix(Fixable::RigCard(rig.card.clone()));
    }
    if f.first_callback_ms == 0 || !f.moving {
        return item(Level::Fix, &t, format!("{} is open but does not call back: no sound would come out.", f.device), "Unplug the sound card, plug it in again, and check its driver (Help > Set Up This Rig, step 1).");
    }
    if rig.buffer > 0 && f.buffer != rig.buffer {
        return item(Level::Fix, &t, format!("Its buffer is {} frames, not the rig's {}.", f.buffer, rig.buffer), "Set the buffer in Preferences > Audio Setup, or run the buffer test again (Help > Set Up This Rig, step 3).").with_fix(Fixable::Buffer(rig.buffer));
    }
    pass(&t, format!("Playing on {} over {}: {} Hz, {} frames ({:.1} ms), {} outputs.", f.device, f.host, f.rate, f.buffer, f.buffer as f64 * 1000.0 / f.rate.max(1) as f64, f.channels))
}

/// HV-085: a MIDI controller the rig's mappings use is there.
pub fn midi_item(port: &str, ins: &[String]) -> Item {
    let t = format!("MIDI controller {port}");
    if ins.iter().any(|i| i == port) {
        pass(&t, "Connected: its mapping takes its controls.".to_string())
    } else {
        item(Level::Fix, &t, "Not connected.".to_string(), "Plug it in straight into the laptop, not through a monitor hub or dock, and wait a few seconds; if it still does not show, check it in Help > Set Up This Rig, step 1.")
    }
}

#[derive(Clone, Debug)]
pub struct Report {
    pub items: Vec<Item>,
    pub took: Duration,
}

/// The time the analysis check may take (of the about 30 s the whole check may).
const ANALYSIS_BUDGET: Duration = Duration::from_secs(15);

/// The threads the analysis check reads the cache with: each file costs a wait on the disk (and
/// on the virus scanner when its cache is cold), not processor time, so a few at once cut the
/// time; few enough to leave the audio thread's processors alone.
const ANALYSIS_THREADS: usize = 4;

/// Run the check on a thread of its own; the report comes on the channel.
pub fn start(input: Input) -> Receiver<Report> {
    start_with(input, Vec::new(), Vec::new())
}

/// `start`, and the controller-mapping check (HV-165): the MIDI inputs there are now, and the ports that have a mapping. The device scan
/// it needs (about 20 ms) runs on the check's thread.
/// HV-175: the pre-gig NOTE for an older Harvesta left in Program Files (None: none there).
pub fn old_copy_item(old: &[std::path::PathBuf]) -> Option<Item> {
    if old.is_empty() {
        return None;
    }
    let (first, more) = (old[0].parent().map(|p| p.display().to_string()).unwrap_or_default(), old.len().saturating_sub(1));
    let place = if more == 0 { first } else { format!("{first} and {more} more") };
    Some(item(Level::Note, "Older Harvesta", format!("{} ({place}).", crate::install::consent::TWO_COPIES_CHECK), "Preferences > File Management can remove it; it asks first."))
}

pub fn start_with(input: Input, midi_ins: Vec<String>, mapped_ports: Vec<String>) -> Receiver<Report> {
    let (tx, rx) = std::sync::mpsc::channel();
    let _ = std::thread::Builder::new().name("pre-gig check".into()).spawn(move || {
        let mut r = run_with(input, &Probes::system());
        if !midi_ins.is_empty() {
            let extra = crate::pregigfix::mapping_items(&crate::rig::scan(), &midi_ins, &mapped_ports);
            r.items.extend(extra);
        }
        // HV-175: a Harvesta of an older install still in Program Files is a NOTE (never a fix: the removal is asked in Preferences)
        r.items.extend(old_copy_item(&crate::install::old_copies_here()));
        let _ = tx.send(r);
    });
    rx
}

/// What the check reads besides the audio supervisor's state: Windows (devprobe.rs: SetupAPI,
/// the hub's IOCTL 0x220448, powrprof), the health log, the X1 module, the analysis cache and the
/// free space. HV-063: none of them loads or asks an audio driver, or lists sound devices through
/// cpal. Fakes in the tests.
pub struct Probes {
    pub usb: fn(u16, u16) -> Vec<UsbDev>,
    pub pipes: fn(&UsbDev) -> Result<Connection, String>,
    pub power: fn() -> Option<Power>,
    pub events: fn() -> Vec<Event>,
    /// The X1 module's report, as the header shows it ("A+C KOQMMTS7: connected, driving its decks; ...").
    pub x1_detail: fn() -> String,
    pub free: fn(&Path) -> Option<u64>,
    /// The ASIO drivers installed (rc.36: the DB2 item says when its ASIO driver is missing).
    pub asio: fn() -> Vec<String>,
    pub analysis_dir: PathBuf,
    /// HV-086: the Visual C++ runtime the stems need: Windows' own and the copy in the models
    /// folder (major, minor), and whether stems are installed at all.
    pub vc_runtime: fn() -> VcRuntime,
    /// HV-085: the MIDI input ports there are (winmm names).
    pub midi_ins: fn() -> Vec<String>,
}

/// The Visual C++ runtime versions the stems check reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct VcRuntime {
    pub stems: bool,
    pub system: Option<(u16, u16)>,
    pub own: Option<(u16, u16)>,
}

/// Windows' MSVCP140.dll and the models folder's copy.
pub fn vc_runtime() -> VcRuntime {
    let models = crate::stems::models_dir();
    let windir = std::env::var_os("WINDIR").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    VcRuntime { stems: crate::stems::can_separate(), system: crate::sys::file_version(&windir.join("System32").join("msvcp140.dll")), own: crate::sys::file_version(&models.join("msvcp140.dll")) }
}

/// The oldest Visual C++ runtime ONNX Runtime 1.24 / 1.31 run with (14.29 crashed on the Yoga).
const VC_MIN: (u16, u16) = (14, 30);

/// HV-086: stems crash in MSVCP140 when Windows' Visual C++ runtime is older than 14.30 and the
/// models folder has no newer copy.
fn vc_item(v: VcRuntime) -> Option<Item> {
    const T: &str = "Stems: Visual C++ runtime";
    if !v.stems {
        return None;
    }
    let s = |x: Option<(u16, u16)>| x.map_or("missing".to_string(), |(a, b)| format!("{a}.{b}"));
    let ok = |x: Option<(u16, u16)>| x.is_some_and(|x| x >= VC_MIN);
    Some(if ok(v.system) {
        pass(T, format!("Windows' runtime is {}", s(v.system)))
    } else if ok(v.own) {
        item(Level::Note, T, format!("Windows' runtime is {}, older than the stems need; Harvesta uses its own copy ({}) in the models folder", s(v.system), s(v.own)), "")
    } else {
        item(
            Level::Fix,
            T,
            format!("Windows' runtime is {} and the models folder has {}: making stems would crash", s(v.system), s(v.own)),
            "Copy msvcp140.dll, msvcp140_1.dll, vcruntime140.dll and vcruntime140_1.dll (14.30 or newer) into the models folder and its openvino folder",
        )
    })
}

impl Probes {
    /// The computer's.
    pub fn system() -> Probes {
        Probes {
            usb: crate::devprobe::usb_devices,
            pipes: crate::devprobe::open_pipes,
            power: crate::devprobe::power,
            events: current_events,
            x1_detail: || crate::ui_controller::Hub::global().status().x1.detail,
            #[cfg(windows)]
            free: crate::syscheck::free_space,
            #[cfg(not(windows))]
            free: |_| None,
            asio: crate::syscheck::asio_drivers,
            analysis_dir: crate::library::data_dir().join("Analysis"),
            vc_runtime,
            midi_ins: crate::sys::midi_in_names,
        }
    }
}

/// `f`'s result and the time it took.
fn timed<T>(f: impl FnOnce() -> T) -> (T, Duration) {
    let t = Instant::now();
    let r = f();
    (r, t.elapsed())
}

/// (analysed, looked at) for `paths`, on up to `ANALYSIS_THREADS` threads, stopping at `deadline`.
pub fn tally(dir: &Path, paths: &[PathBuf], deadline: Instant) -> (usize, usize) {
    let (ok, looked, _, _) = tally_missing(dir, paths, deadline);
    (ok, looked)
}

/// A file with no audio in it (HV-049, rc.33: a Traktor recording of 44 bytes, a WAV header and
/// nothing after it), told from the first bytes only: an empty file, a WAV whose data chunk is
/// empty, or a file too small to hold a single audio frame.
pub fn no_audio(path: &Path) -> bool {
    let Ok(len) = std::fs::metadata(path).map(|m| m.len()) else { return false };
    if len == 0 {
        return true;
    }
    let wav = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("wav") || e.eq_ignore_ascii_case("wave"));
    if !wav {
        return len < 128;
    }
    use std::io::Read;
    let mut head = vec![0u8; 4096];
    let n = std::fs::File::open(path).and_then(|mut f| f.read(&mut head)).unwrap_or(0);
    head.truncate(n);
    if n < 12 || &head[0..4] != b"RIFF" || &head[8..12] != b"WAVE" {
        return len <= 44;
    }
    // the chunks after "WAVE": the data chunk's length (or the file ends before any data)
    let mut at = 12usize;
    while at + 8 <= head.len() {
        let size = u32::from_le_bytes([head[at + 4], head[at + 5], head[at + 6], head[at + 7]]) as u64;
        if &head[at..at + 4] == b"data" {
            return size == 0 || len <= at as u64 + 8;
        }
        at += 8 + size as usize + (size as usize & 1);
    }
    // no data chunk in the header: no audio when the file ends there too
    len <= head.len() as u64
}

/// (analysed, looked at, missing, no audio): rc.33 (HV-049) also counts the tracks whose file is
/// not there or holds no audio (neither can be analysed: they are reported on their own line, not
/// as "not analysed").
pub fn tally_missing(dir: &Path, paths: &[PathBuf], deadline: Instant) -> (usize, usize, usize, usize) {
    if paths.is_empty() {
        return (0, 0, 0, 0);
    }
    let one = |part: &[PathBuf]| {
        let (mut ok, mut gone, mut empty) = (0, 0, 0);
        for (n, p) in part.iter().enumerate() {
            if Instant::now() > deadline {
                return (ok, n, gone, empty);
            }
            if !p.exists() {
                gone += 1;
                continue;
            }
            if analysed(dir, p) {
                ok += 1;
            } else if no_audio(p) {
                empty += 1;
            }
        }
        (ok, part.len(), gone, empty)
    };
    std::thread::scope(|s| {
        let parts: Vec<_> = paths.chunks(paths.len().div_ceil(ANALYSIS_THREADS)).map(|part| s.spawn(move || one(part))).collect();
        parts.into_iter().map(|h| h.join().unwrap_or((0, 0, 0, 0))).fold((0, 0, 0, 0), |a, b| (a.0 + b.0, a.1 + b.1, a.2 + b.2, a.3 + b.3))
    })
}

/// rc.33 (HV-049): tracks of the collection whose file is not where the collection says (moved,
/// renamed or deleted outside Harvesta), or whose file holds no audio (a recording that never got
/// any). `set` and `coll` are the (missing, no audio) counts of the list shown and of the
/// collection. A FIX when the set has any (they will not play), else a NOTE.
pub fn missing_item(set: (usize, usize), coll: (usize, usize)) -> Option<Item> {
    const T: &str = "Missing files";
    let tracks = |n: usize| if n == 1 { "1 track".to_string() } else { format!("{n} tracks") };
    let point = |n: usize| if n == 1 { "points" } else { "point" };
    let what = |(gone, empty): (usize, usize)| {
        let mut parts = Vec::new();
        if gone > 0 {
            parts.push(format!("{} {} at files that aren't there", tracks(gone), point(gone)));
        }
        if empty > 0 {
            parts.push(format!("{} {} at a file with no audio", tracks(empty), point(empty)));
        }
        parts.join("; ")
    };
    let fix = "Find them with Relocate or Find Moved Music (right-click in the browser), or remove them from the collection (Delete from Collection: no file is touched).";
    if set.0 + set.1 > 0 {
        let coll = (coll.0.max(set.0), coll.1.max(set.1));
        let it = if set.0 + set.1 == 1 { "it" } else { "they" };
        return Some(item(Level::Fix, T, format!("In the list shown, {}, so {it} will not play. In the collection, {}.", what(set), what(coll)), fix));
    }
    (coll.0 + coll.1 > 0).then(|| item(Level::Note, T, format!("In the collection, {}.", what(coll)), fix))
}

/// HV-088: DJ power mode: on or off, what is set, and what could not be set and why.
pub fn dj_item(st: &crate::djmode::Status) -> Item {
    use crate::djmode::Outcome;
    const T: &str = "DJ power mode";
    if st.test_run || st.test_run_ticks > 0 {
        let n = st.test_run_ticks;
        // rc.41 (Harvesta-test, rc.40): a screenshot run has fixed settings with nothing ticked
        let ticks = if n == 0 { "no feature is ticked in this run's settings (a screenshot run uses fixed settings, not yours)".to_string() } else { format!("{n} feature{} ticked: they apply when Harvesta runs normally", if n == 1 { "" } else { "s" }) };
        return pass(T, format!("Not applied in a soak or test run ({ticks})."));
    }
    if !st.on() {
        return pass(T, "Off: no feature is ticked (Preferences > Global Settings > Power).");
    }
    let set: Vec<&str> = st.items.iter().filter(|(_, o)| matches!(o, Outcome::Set(_))).map(|(f, _)| f.label()).collect();
    let skipped: Vec<String> = st
        .items
        .iter()
        .filter_map(|(f, o)| match o {
            Outcome::Skipped(why) => Some(format!("{} ({why})", f.label())),
            Outcome::Partial(d) => Some(format!("{} (partly: {d})", f.label())),
            Outcome::Set(_) => None,
        })
        .collect();
    let set_text = if set.is_empty() { "nothing".to_string() } else { set.join(", ") };
    if skipped.is_empty() {
        return pass(T, format!("On. Set: {set_text}."));
    }
    item(Level::Note, T, format!("On. Set: {set_text}. Not set: {}.", skipped.join("; ")), "Set these by hand in Windows if the set needs them, or untick them in Preferences > Global Settings > Power.")
}

/// The check with `p`'s readers (`Probes::system` on the computer).
pub fn run_with(input: Input, p: &Probes) -> Report {
    let t0 = Instant::now();
    crate::health::event("pregig", "the pre-gig check starts (it only reads: nothing is sent to the devices)");
    let calls0 = input.stats.callbacks.load(Relaxed);
    // while the callbacks are counted for 1 s on this thread: the devices, the power settings and
    // the analysis cache, each timed on a thread of its own, so the check takes as long as the
    // slowest (and at least the 1 s), and the health lines name the one that was slow
    let deadline = Instant::now() + ANALYSIS_BUDGET;
    let (((db2, conn), t_db2), (x1s, t_x1), (power, t_power), (((set, coll, missing), partial), t_analysis), (moving, t_window)) = std::thread::scope(|s| {
        let db2 = s.spawn(|| {
            timed(|| {
                let d = (p.usb)(crate::devprobe::DB2_VID, crate::devprobe::DB2_PID);
                let c = d.first().map(p.pipes);
                (d, c)
            })
        });
        let x1 = s.spawn(|| timed(|| (p.usb)(crate::devprobe::X1_VID, crate::devprobe::X1_PID)));
        let power = s.spawn(|| timed(p.power));
        let analysis = s.spawn(|| {
            timed(|| {
                let set = tally_missing(&p.analysis_dir, &input.set, deadline);
                let coll = tally_missing(&p.analysis_dir, &input.collection, deadline);
                let partial = set.1 < input.set.len() || coll.1 < input.collection.len();
                // the totals leave out the missing files and the ones with no audio (HV-049); the
                // collection's total, not what was looked at
                (((set.0, set.1 - set.2 - set.3), (coll.0, input.collection.len() - coll.2 - coll.3), ((set.2, set.3), (coll.2, coll.3))), partial)
            })
        });
        let window = timed(|| {
            std::thread::sleep(Duration::from_secs(1));
            input.stats.callbacks.load(Relaxed) > calls0
        });
        (db2.join().unwrap_or_default(), x1.join().unwrap_or_default(), power.join().unwrap_or_default(), analysis.join().unwrap_or_default(), window)
    });
    let (ev, t_ev) = timed(p.events);
    let facts = StreamFacts {
        connected: input.status.connected,
        device: if input.device.name.is_empty() { input.status.device.clone() } else { input.device.name.clone() },
        host: input.device.host.clone(),
        channels: input.device.channels,
        rate: input.stats.rate.load(Relaxed),
        buffer: input.stats.buffer.load(Relaxed),
        want_buffer: input.want_buffer,
        moving,
        first_callback_ms: input.stats.first_callback_ms.load(Relaxed),
        banner: input.status.banner.clone(),
        first_callback: last(&ev, &["first_callback"]).map(|e| e.detail.clone()),
    };
    let timed_item = |mut i: Item, t: Duration| {
        i.took = t;
        i
    };
    let mut items = Vec::new();
    // HV-085: another rig's checks follow it (its card, buffer and controllers); the gig rig's
    // stay as they are
    let other = input.rig.as_ref().filter(|r| !r.is_gig_rig());
    // HV-148: without a rig profile, the gig rig's mixer and controller checks are only for a
    // computer that has that mixer (its ASIO driver installed, on USB, or the card in use); on
    // any other computer the check follows the sound card in use, and a controller only when one
    // is plugged in
    let asio = (p.asio)();
    let gig_here = asio.iter().any(|a| crate::syscheck::is_db2(a)) || !db2.is_empty() || crate::db2::is_db2(&facts.device);
    let in_use = RigExpect { name: if facts.device.is_empty() { "none playing".into() } else { facts.device.clone() }, ..Default::default() };
    // (1) the mixer: its stream (the 1 s callback window, then the health log), driver and firmware
    match other {
        Some(r) => items.push(timed_item(rig_stream_item(&facts, r), t_window + t_ev)),
        None if gig_here => {
            items.push(timed_item(stream_item(&facts), t_window + t_ev));
            items.push(timed_item(db2_device_item(db2.first(), conn.as_ref(), &asio), t_db2));
        }
        None => items.push(timed_item(rig_stream_item(&facts, &in_use), t_window + t_ev)),
    }
    // (2) the audio thread (the health log)
    items.push(timed_item(cpus_item(last(&ev, &["audio_cpus"]).map(|e| e.detail.as_str())), t_ev));
    items.push(timed_item(thread_item(last(&ev, &["callback_thread"]).map(|e| e.detail.as_str())), t_ev));
    // (3) keep-awake and power (each power item carries the one powrprof read)
    let awake = last(&ev, &["keep_awake", "keep_awake_failed"]);
    let held = awake.is_some_and(|e| e.kind == "keep_awake" && e.detail.starts_with("on"));
    items.push(timed_item(awake_item(awake), t_ev));
    items.extend(power_items(power.as_ref(), held).into_iter().map(|i| timed_item(i, t_power)));
    if let Some(st) = &input.dj {
        items.push(dj_item(st));
    }
    // (4) the X1s by serial (each carries the one USB listing and the module's report)
    let (detail, t_module) = timed(p.x1_detail);
    let x1_rig = match other {
        Some(r) => r.has("Traktor Kontrol X1 MK1"),
        None => gig_here || !x1s.is_empty(),
    };
    for (serial, decks) in crate::x1::UNIT_PAIRS.iter().copied().filter(|_| x1_rig) {
        let (i, t) = timed(|| {
            let dev = x1s.iter().find(|d| crate::devprobe::x1_serial(&d.instance).is_some_and(|s| s.eq_ignore_ascii_case(serial)));
            x1_item(serial, &crate::x1::pair_name(decks), dev, module_state(&detail, serial).as_deref())
        });
        items.push(timed_item(i, t_x1 + t_module + t));
    }
    let driven: Vec<&str> = ["KOQMMTS7", "MX0P8RO2"].into_iter().filter(|s| items.iter().any(|i| i.title.contains(s) && i.level == Level::Pass)).collect();
    if x1_rig {
        let (i, t) = timed(|| led_item(&driven));
        items.push(timed_item(i, t));
    }
    // the MIDI controllers the rig's mappings use
    if let Some(r) = other {
        let (ins, t) = timed(p.midi_ins);
        for port in &r.midi {
            items.push(timed_item(midi_item(port, &ins), t));
        }
    }
    // (5) the analysis cache
    items.push(timed_item(analysis_item(set, coll, partial), t_analysis));
    if let Some(i) = missing_item(missing.0, missing.1) {
        items.push(timed_item(i, Duration::ZERO));
    }
    // (5b) HV-144 (a): very long tracks against the computer's memory
    if let Some(i) = long_tracks_item(&input.set_secs, input.ram_bytes) {
        items.push(timed_item(i, Duration::ZERO));
    }
    // (6) disk space
    let (free, t) = timed(|| (p.free)(&input.rec_dir));
    items.push(timed_item(disk_item(free, &input.rec_dir), t));
    // (6b) HV-086: the Visual C++ runtime the stems need
    let (vc, t) = timed(|| vc_item((p.vc_runtime)()));
    if let Some(i) = vc {
        items.push(timed_item(i, t));
    }
    // (6c) HV-146: what the stems use on the disk (only when there are any)
    let (stems, t) = timed(|| {
        let info = crate::stems_store::info(&crate::stems::cache_dir());
        let free = (p.free)(&info.dir);
        (info.songs > 0).then(|| pass("Stems: disk space", crate::stems_store::pregig_detail(&info, free)))
    });
    if let Some(i) = stems {
        items.push(timed_item(i, t));
    }
    // (7) the list in the health log
    for i in &items {
        crate::health::event("pregig", &log_text(i));
    }
    let took = t0.elapsed();
    crate::health::event("pregig", &format!("summary: {} ({})", summary(&items), took_text(&items, took)));
    Report { items, took }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dj_power_mode_item_says_what_is_set_and_what_is_not() {
        use crate::djmode::{Feature, Outcome, Status};
        // rc.40: a soak or test run never applies it: said so, with the ticks for normal runs
        let test = dj_item(&Status { items: Vec::new(), test_run_ticks: 10, test_run: true });
        assert_eq!(test.level, Level::Pass);
        assert!(test.detail.starts_with("Not applied in a soak or test run (10 features ticked"), "{}", test.detail);
        assert!(dj_item(&Status { items: Vec::new(), test_run_ticks: 1, test_run: true }).detail.contains("(1 feature ticked"));
        let none = dj_item(&Status { items: Vec::new(), test_run_ticks: 0, test_run: true });
        assert!(none.detail.starts_with("Not applied in a soak or test run (no feature is ticked in this run's settings"), "{}", none.detail);
        let off = dj_item(&Status::default());
        assert!(off.level == Level::Pass && off.detail.starts_with("Off"), "{off:?}");
        let all = Status { items: vec![(Feature::NoSleep, Outcome::Set("held".into())), (Feature::Lid, Outcome::Set("0".into()))], test_run_ticks: 0, test_run: false };
        let i = dj_item(&all);
        assert_eq!(i.level, Level::Pass);
        assert!(i.detail.contains("No sleep") && i.detail.contains("lid"), "{}", i.detail);
        let some = Status { items: vec![(Feature::NoSleep, Outcome::Set("held".into())), (Feature::PauseUpdate, Outcome::Skipped(crate::djmode::NEEDS_ADMIN.into()))], test_run_ticks: 0, test_run: false };
        let i = dj_item(&some);
        assert_eq!(i.level, Level::Note);
        assert!(i.detail.contains("Not set: Pause Windows Update (needs administrator rights: skipped)"), "{}", i.detail);
        // a feature only partly set is a note too, never counted as set
        let part = Status { items: vec![(Feature::BestPlan, Outcome::Partial("not set: wireless adapter power saving (this laptop's power plan does not have it)".into()))], test_run_ticks: 0, test_run: false };
        let i = dj_item(&part);
        assert_eq!(i.level, Level::Note);
        assert!(i.detail.contains("Set: nothing") && i.detail.contains("Best performance settings (partly: "), "{}", i.detail);
    }

    #[test]
    fn an_old_visual_cpp_runtime_is_flagged_unless_the_models_folder_has_a_new_one() {
        // HV-086: the Yoga's 14.29 crashed ONNX Runtime; 14.51 next to the models runs
        let v = |stems, system, own| vc_item(VcRuntime { stems, system, own });
        assert_eq!(v(false, Some((14, 29)), None), None);
        assert_eq!(v(true, Some((14, 51)), None).unwrap().level, Level::Pass);
        let note = v(true, Some((14, 29)), Some((14, 51))).unwrap();
        assert_eq!(note.level, Level::Note);
        assert!(note.detail.contains("14.29") && note.detail.contains("14.51"), "{}", note.detail);
        let fix = v(true, Some((14, 29)), None).unwrap();
        assert_eq!(fix.level, Level::Fix);
        assert!(fix.detail.contains("crash") && fix.fix.contains("msvcp140.dll"), "{fix:?}");
        assert_eq!(v(true, None, Some((14, 16))).unwrap().level, Level::Fix);
        // this computer's own runtime reads as a version
        #[cfg(windows)]
        assert!(crate::sys::file_version(&std::path::Path::new(&std::env::var("WINDIR").unwrap()).join(r"System32\kernel32.dll")).is_some());
    }
    use crate::devprobe::Pipe;

    fn ev(t: &str, kind: &str, detail: &str) -> String {
        format!("{{\"t\":\"{t}\",\"event\":\"{kind}\",\"detail\":\"{detail}\"}}")
    }

    #[test]
    fn health_lines_are_read_back() {
        let l = ev("2026-11-07T12:32:08", "device_stalled", "Xone:DB2: no callback for 413 ms after 500 callbacks, and \\\"no\\\" error\\u0021");
        let e = parse_event(&l).unwrap();
        assert_eq!(e.kind, "device_stalled");
        assert_eq!(e.detail, "Xone:DB2: no callback for 413 ms after 500 callbacks, and \"no\" error!");
        assert_eq!(e.t, civil_secs("2026-11-07T12:32:08").unwrap());
        // a status line has no event
        assert_eq!(parse_event("{\"t\":\"2026-11-07T12:32:08\",\"uptime_s\":3,\"callbacks\":12}"), None);
        // one day is 86400 s, across a month's end and a leap day
        assert_eq!(civil_secs("2026-12-01T00:00:00").unwrap() - civil_secs("2026-11-30T00:00:00").unwrap(), 86400);
        assert_eq!(civil_secs("2028-03-01T00:00:00").unwrap() - civil_secs("2028-02-28T00:00:00").unwrap(), 2 * 86400);
        assert_eq!(civil_secs("1970-01-01T00:01:01"), Some(61));
        assert_eq!(civil_secs("bad"), None);
    }

    #[test]
    fn the_last_24_hours_are_counted_per_device() {
        let lines = [
            ev("2026-11-06T09:00:00", "device_stalled", "Xone:DB2: too old"),
            ev("2026-11-06T12:00:01", "device_stalled", "Xone:DB2: no callback for 1000 ms after 7728 callbacks"),
            ev("2026-11-06T12:00:01", "db2_reset", "asking Windows to restart Xone:DB2 after 1.0 s without sound (its stream is closed)"),
            ev("2026-11-06T12:00:02", "db2_reset", "Xone:DB2: its USB port was cycled: the call took 0.1 s"),
            ev("2026-11-06T12:00:03", "device_reopened", "Xone:DB2 at 48000 Hz after 0 failed tries, 2.0 s without sound"),
            ev("2026-11-06T12:00:03", "db2_reset", "sound back 1.0 s after the reset"),
            ev("2026-11-06T13:00:00", "device_disconnected", "Xone:DB2: its USB device is gone"),
            ev("2026-11-06T13:00:00", "device_stalled", "Speakers: not the DB2"),
            ev("2026-11-06T14:00:00", "db2_reset", "Xone:DB2 still silent after the reset: asked to switch it off and on"),
            ev("2026-11-06T14:00:00", "reset_asked", "Xone:DB2: a reset was asked for on the Devices page"),
            ev("2026-11-06T15:00:00", "callback_gap", "2 callbacks came over 30 ms after the one before; the longest gap 87.5 ms"),
            ev("2026-11-06T15:00:01", "callback_gap", "1 callback came over 30 ms after the one before"),
            ev("2026-11-06T16:00:00", "x1", "KOQMMTS7 connected: decks A+C"),
            ev("2026-11-06T16:10:00", "x1", "KOQMMTS7 lost: the device was unplugged"),
            ev("2026-11-06T16:10:02", "x1", "KOQMMTS7 connected: decks A+C"),
            ev("2026-11-06T16:00:00", "x1", "MX0P8RO2: could not open: access denied"),
            ev("2026-11-06T17:00:00", "sampler_late", "the health tick came 85.0 ms late, on processor 3"),
            ev("2026-11-06T17:00:00", "start", "Harvesta PRO v0.4.7"),
        ];
        let since = civil_secs("2026-11-06T12:00:00").unwrap();
        let h = count(lines.iter().filter_map(|l| parse_event(l)), since);
        assert_eq!(h.db2, Db2Health { stalls: 1, losses: 1, resets: 1, resets_asked: 1, recoveries: 1, power_cycles_asked: 1, failed_opens: 0, gaps: 3 });
        assert_eq!(h.x1("KOQMMTS7"), X1Health { connects: 2, losses: 1, open_errors: 0 });
        assert_eq!(h.x1("mx0p8ro2"), X1Health { connects: 0, losses: 0, open_errors: 1 });
        assert_eq!(h.laptop, LaptopHealth { machine_stops: 1, keep_awake_failed: 0, starts: 1 });
        assert_eq!(h.events, lines.len() - 1);
    }

    #[test]
    fn health_files_are_found_in_order_and_read() {
        let dir = std::env::temp_dir().join(format!("harvesta-pregig-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("health-20261107-100000.jsonl"), format!("{}\n{{\"t\":\"2026-11-07T10:00:01\",\"callbacks\":1}}\n", ev("2026-11-07T10:00:00", "audio_cpus", "old"))).unwrap();
        std::fs::write(dir.join("health-20261107-120000.jsonl"), format!("{}\n{}\n", ev("2026-11-07T12:00:00", "audio_cpus", "the audio callback runs on processors 2–7"), ev("2026-11-07T12:00:01", "keep_awake", "on: x"))).unwrap();
        std::fs::write(dir.join("other.txt"), "x").unwrap();
        let files = log_files(&dir, None);
        assert_eq!(files.len(), 2);
        let ev = read_events(files.last().unwrap());
        assert_eq!(last(&ev, &["audio_cpus"]).unwrap().detail, "the audio callback runs on processors 2–7");
        assert_eq!(last(&ev, &["keep_awake", "keep_awake_failed"]).unwrap().kind, "keep_awake");
        assert_eq!(read_events(&files[0]).len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn versions_compare_number_by_number() {
        assert_eq!(version_cmp("2.9.91.0", "2.9.91"), Ordering::Equal);
        assert_eq!(version_cmp("2.9.9.0", "2.9.91.0"), Ordering::Less);
        assert_eq!(version_cmp("2.10.0", "2.9.91"), Ordering::Greater);
        assert_eq!(db2_driver(Some("2.9.91.0")).0, Level::Pass);
        // the acceptance test: the Ploytec driver below 2.9.91 is flagged
        assert_eq!(db2_driver(Some("2.9.80.0")).0, Level::Fix);
        assert_eq!(db2_driver(Some("2.9.92.0")).0, Level::Note);
        assert_eq!(db2_driver(None).0, Level::Fix);
        assert_eq!(x1_driver(Some("3.0.1.648")).0, Level::Pass);
        assert_eq!(x1_driver(Some("3.0.0.100")).0, Level::Note);
    }

    #[test]
    fn the_db2_firmware_is_told_from_its_pipes() {
        let c = |a: u8| Connection { bcd_device: 0x0200, pipes: vec![Pipe { endpoint: 0x05, kind: a }, Pipe { endpoint: 0x86, kind: a }, Pipe { endpoint: 0x02, kind: 1 }] };
        assert_eq!(db2_firmware(&c(3)).0, Level::Pass);
        // the acceptance test: the DB2 on firmware 1.0.2 (bulk pipes) would have been flagged
        assert_eq!(db2_firmware(&c(2)).0, Level::Fix);
        assert_eq!(db2_firmware(&Connection::default()).0, Level::Note);
        let dev = UsbDev { instance: "USB\\VID_0A4A&PID_FFD2\\NO_SERIAL_NUMBER".into(), driver_version: Some("2.9.91.0".into()), ..Default::default() };
        let asio = ["Xone:DB2 USB ASIO driver".to_string()];
        assert_eq!(db2_device_item(Some(&dev), Some(&Ok(c(3))), &asio).level, Level::Pass);
        assert_eq!(db2_device_item(Some(&dev), Some(&Ok(c(2))), &asio).level, Level::Fix);
        assert_eq!(db2_device_item(Some(&dev), Some(&Err("no hub".into())), &asio).level, Level::Note);
        assert_eq!(db2_device_item(None, None, &asio).level, Level::Fix);
        // rc.36 (from Setup, HV-085): plugged in without its ASIO driver, with the driver's page
        let no = db2_device_item(Some(&dev), Some(&Ok(c(3))), &["ASIO4ALL v2".to_string()]);
        assert_eq!(no.level, Level::Fix);
        assert!(no.detail.contains("ASIO driver is not installed") && no.fix.contains(crate::syscheck::DB2_DRIVER_PAGE), "{no:?}");
    }

    fn good_stream() -> StreamFacts {
        StreamFacts {
            connected: true,
            device: "Xone:DB2".into(),
            host: "ASIO".into(),
            channels: 8,
            rate: 48000,
            buffer: 512,
            want_buffer: 0,
            moving: true,
            first_callback_ms: 1,
            banner: None,
            first_callback: Some("Xone:DB2: 240 ms after the open began, at Unix time 1 ms".into()),
        }
    }

    #[test]
    fn the_db2_stream_passes_only_open_calling_back_at_48_khz_with_its_buffer() {
        let i = stream_item(&good_stream());
        assert_eq!(i.level, Level::Pass, "{i:?}");
        assert_eq!(i.detail, "Playing over ASIO at 48 kHz, 512 frames (10.7 ms), 8 outputs; first callback 240 ms after the open began.");
        for (f, want) in [
            (StreamFacts { connected: false, ..good_stream() }, "Not running"),
            (StreamFacts { device: "Speakers".into(), ..good_stream() }, "not the mixer"),
            (StreamFacts { host: "WASAPI".into(), ..good_stream() }, "not its ASIO driver"),
            (StreamFacts { moving: false, ..good_stream() }, "does not call back"),
            (StreamFacts { first_callback_ms: 0, ..good_stream() }, "does not call back"),
            (StreamFacts { rate: 44100, ..good_stream() }, "44100 Hz"),
            (StreamFacts { buffer: 256, ..good_stream() }, "256 frames, not 512"),
            (StreamFacts { want_buffer: 1024, ..good_stream() }, "512 frames, not 1024"),
        ] {
            let i = stream_item(&f);
            assert_eq!(i.level, Level::Fix, "{f:?}");
            assert!(i.detail.contains(want) && !i.fix.is_empty(), "{i:?}");
        }
    }

    #[test]
    fn the_audio_thread_lines() {
        assert_eq!(cpus_item(Some("the audio callback runs on processors 2–7 (the fastest cores, not CPU 0 or its pair)")).level, Level::Pass);
        assert_eq!(cpus_item(Some("the audio callback runs where its driver puts it, CPU 0 included")).level, Level::Fix);
        assert_eq!(cpus_item(None).level, Level::Note);
        assert_eq!(thread_item(Some("Xone:DB2: thread 1234; MMCSS Pro Audio; power throttling off; on its chosen processors")).level, Level::Pass);
        let i = thread_item(Some("Xone:DB2: thread 1234; no MMCSS; power throttling off; processors unchanged"));
        assert_eq!(i.level, Level::Fix);
        assert_eq!(i.detail, "Windows did not give the audio thread the Pro Audio priority (MMCSS), its chosen processors.");
        assert_eq!(thread_item(None).level, Level::Fix);
        let on = Event { t: 0, kind: "keep_awake".into(), detail: "on: the screen and the computer stay on while Harvesta plays".into() };
        let off = Event { kind: "keep_awake".into(), detail: "off: Windows may turn the screen off again".into(), ..on.clone() };
        let failed = Event { kind: "keep_awake_failed".into(), detail: "on: PowerCreateRequest failed (error 5)".into(), ..on.clone() };
        assert_eq!(awake_item(Some(&on)).level, Level::Pass);
        assert_eq!(awake_item(Some(&off)).level, Level::Fix);
        assert_eq!(awake_item(Some(&failed)).level, Level::Fix);
        assert_eq!(awake_item(None).level, Level::Fix);
    }

    #[test]
    fn power_settings_that_can_end_a_set_are_flagged() {
        let gig = Power {
            plan: "Balanced".into(),
            plan_guid: crate::devprobe::PLAN_BALANCED.into(),
            overlay_guid: Some(crate::devprobe::OVERLAY_BEST.into()),
            on_ac: true,
            usb_suspend: Some(0),
            sleep_s: Some(0),
            hibernate_s: Some(0),
            screen_s: Some(0),
            lid: Some(0),
        };
        let levels = |p: &Power, awake: bool| power_items(Some(p), awake).iter().map(|i| i.level).collect::<Vec<_>>();
        assert_eq!(levels(&gig, false), [Level::Pass; 5]);
        assert_eq!(power_items(Some(&gig), true)[0].detail, "Balanced, power mode Best performance.");
        // the laptop as found on 5 Nov: Balanced mode, screen off after 5 min, sleep after 15
        let found = Power { overlay_guid: Some("00000000-0000-0000-0000-000000000000".into()), screen_s: Some(300), sleep_s: Some(900), ..gig.clone() };
        assert_eq!(levels(&found, true), [Level::Note, Level::Pass, Level::Pass, Level::Note, Level::Pass]);
        assert_eq!(levels(&found, false)[3], Level::Fix);
        assert_eq!(power_items(Some(&found), true)[3].detail, "sleep after 15 min, screen off after 5 min (plugged in); Harvesta's keep-awake request holds them off while it plays.");
        let bad = Power { overlay_guid: Some(crate::devprobe::OVERLAY_SAVER.into()), on_ac: false, usb_suspend: Some(1), lid: Some(1), ..gig.clone() };
        assert_eq!(levels(&bad, true), [Level::Fix, Level::Fix, Level::Fix, Level::Pass, Level::Fix]);
        assert!(power_items(Some(&bad), true)[4].detail.contains("would sleep the laptop (on battery)"));
        assert_eq!(levels(&Power { plan_guid: crate::devprobe::PLAN_HIGH.into(), overlay_guid: None, ..gig.clone() }, false)[0], Level::Pass);
        assert_eq!(power_items(None, true).len(), 1);
    }

    #[test]
    fn each_x1_is_found_by_serial() {
        let detail = "A+C KOQMMTS7: connected, driving its decks; B+D MX0P8RO2: error: access denied (reconnecting)";
        assert_eq!(module_state(detail, "KOQMMTS7").as_deref(), Some("connected, driving its decks"));
        assert_eq!(module_state(detail, "MX0P8RO2").as_deref(), Some("error: access denied (reconnecting)"));
        assert_eq!(module_state("none found through Native Instruments' driver", "KOQMMTS7"), None);
        let dev = UsbDev { instance: "USB\\VID_17CC&PID_2305\\SN-KOQMMTS7_____".into(), driver_version: Some("3.0.1.648".into()), ..Default::default() };
        assert_eq!(x1_item("KOQMMTS7", "A+C", Some(&dev), Some("connected, driving its decks")).level, Level::Pass);
        assert_eq!(x1_item("KOQMMTS7", "A+C", Some(&dev), Some("error: x")).level, Level::Fix);
        assert_eq!(x1_item("KOQMMTS7", "A+C", Some(&dev), None).level, Level::Fix);
        assert_eq!(x1_item("KOQMMTS7", "A+C", None, None).level, Level::Fix);
        assert_eq!(x1_item("KOQMMTS7", "A+C", Some(&UsbDev { problem: 28, ..dev.clone() }), Some("connected, driving its decks")).level, Level::Fix);
        assert_eq!(x1_item("KOQMMTS7", "A+C", Some(&dev), None).title, "Controller KOQMMTS7 (decks A+C)");
        // the self-recovery (x1.rs): driving after it passes and says what it took
        let i = x1_item("MX0P8RO2", "B+D", Some(&dev), Some("connected, driving its decks (recovered: start resent 1×, reopened 0×)"));
        assert_eq!(i.level, Level::Pass);
        assert!(i.detail.starts_with("On USB and driving its decks (recovered: start resent 1×, reopened 0×). "), "{}", i.detail);
        // still starting or recovering: a Note, not the "press a button" FIX
        for m in ["connected, waiting for its first report", "connected, waiting for its first report (recovering: start resent 1×, reopened 1×)"] {
            let i = x1_item("MX0P8RO2", "B+D", Some(&dev), Some(m));
            assert_eq!(i.level, Level::Note, "{m}");
            assert!(i.detail.contains("starting (recovering)") && !i.fix.contains("Press a button"), "{}", i.fix);
        }
        // the recovery ran out: now the user's job
        let i = x1_item("MX0P8RO2", "B+D", Some(&dev), Some("connected, waiting for its first report (recovery gave up: start resent 1×, reopened 2×)"));
        assert_eq!(i.level, Level::Fix);
        assert!(i.fix.starts_with("Press a button on it."), "{}", i.fix);
    }

    #[test]
    fn the_analysis_cache_and_disk_and_the_list() {
        let text = |path: &str, version: u32, end: &str| format!("#HARVESTA-ANALYSIS 1\npath={path}\nversion={version}\nsize=1234\nmtime=99.5\nrate=44100\nframes=10\nrange=0,0\nbpm=0\ngrid=0\nkey=\n{end}");
        assert!(cache_valid(&text("C:\\m\\a.mp3", ANALYSIS_VERSION_SEEN, "#END\n"), "C:\\m\\a.mp3", 1234, 99, 5));
        assert!(!cache_valid(&text("C:\\m\\a.mp3", ANALYSIS_VERSION_SEEN, ""), "C:\\m\\a.mp3", 1234, 99, 5), "half written");
        assert!(!cache_valid(&text("C:\\m\\a.mp3", ANALYSIS_VERSION_SEEN + 1, "#END\n"), "C:\\m\\a.mp3", 1234, 99, 5), "another version");
        assert!(!cache_valid(&text("C:\\m\\a.mp3", ANALYSIS_VERSION_SEEN, "#END\n"), "C:\\m\\a.mp3", 1235, 99, 5), "the file changed");
        assert!(!cache_valid(&text("C:\\m\\a.mp3", ANALYSIS_VERSION_SEEN, "#END\n"), "C:\\m\\a.mp3", 1234, 99, 6), "the file changed");
        assert!(!cache_valid(&text("C:\\m\\b.mp3", ANALYSIS_VERSION_SEEN, "#END\n"), "C:\\m\\a.mp3", 1234, 99, 5));
        // rc.33 HV-049: a missing file or one with no audio is its own line, not "not analysed"
        assert!(missing_item((0, 0), (0, 0)).is_none());
        let n = missing_item((0, 0), (2, 0)).unwrap();
        assert_eq!(n.level, Level::Note);
        assert_eq!(n.detail, "In the collection, 2 tracks point at files that aren't there.");
        assert!(n.fix.contains("Find Moved Music"));
        let n = missing_item((0, 0), (2, 1)).unwrap();
        assert_eq!(n.detail, "In the collection, 2 tracks point at files that aren't there; 1 track points at a file with no audio.");
        assert_eq!(missing_item((1, 0), (2, 0)).unwrap().level, Level::Fix, "missing from the set's list: they will not play");
        // rc.40: one track: "it will not play"; more: "they"
        assert!(missing_item((0, 1), (0, 1)).unwrap().detail.contains("so it will not play"));
        assert!(missing_item((2, 0), (2, 0)).unwrap().detail.contains("so they will not play"));
        assert_eq!(missing_item((0, 1), (0, 1)).unwrap().level, Level::Fix);
        let d = std::env::temp_dir().join(format!("hv049-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        // a WAV header of 44 bytes and nothing after it (the Carbon's empty Traktor recording)
        let mut hdr = Vec::new();
        hdr.extend(b"RIFF");
        hdr.extend(36u32.to_le_bytes());
        hdr.extend(b"WAVEfmt ");
        hdr.extend(16u32.to_le_bytes());
        hdr.extend([1u8, 0, 2, 0]);
        hdr.extend(44100u32.to_le_bytes());
        hdr.extend((44100u32 * 4).to_le_bytes());
        hdr.extend([4u8, 0, 16, 0]);
        hdr.extend(b"data");
        hdr.extend(0u32.to_le_bytes());
        assert_eq!(hdr.len(), 44);
        let empty = d.join("2025-06-04_18h08m14.wav");
        std::fs::write(&empty, &hdr).unwrap();
        assert!(no_audio(&empty));
        // the same header with a second of audio after it is a real file
        let mut full = hdr.clone();
        full[40..44].copy_from_slice(&(44100u32 * 4).to_le_bytes());
        full.extend(vec![0u8; 44100 * 4]);
        let real = d.join("real.wav");
        std::fs::write(&real, &full).unwrap();
        assert!(!no_audio(&real));
        let here = d.join("here.mp3");
        std::fs::write(&here, vec![1u8; 4096]).unwrap();
        assert!(!no_audio(&here));
        let far = Instant::now() + Duration::from_secs(10);
        assert_eq!(tally_missing(&d, &[here.clone(), d.join("gone.mp3"), empty.clone()], far), (0, 3, 1, 1), "one there (not analysed), one missing, one with no audio");
        let _ = std::fs::remove_dir_all(&d);
        assert_eq!(analysis_item((10, 10), (500, 500), false).level, Level::Pass);
        assert_eq!(analysis_item((10, 10), (480, 500), false).level, Level::Note);
        assert_eq!(analysis_item((7, 10), (480, 500), false).level, Level::Fix);
        assert!(analysis_item((7, 10), (480, 500), false).detail.starts_with("3 of the 10 tracks"));
        assert_eq!(analysis_item((0, 0), (480, 500), false).level, Level::Note);
        assert!(analysis_item((10, 10), (100, 500), true).detail.contains("ran out of time"));
        let rec = Path::new("C:\\Users\\me\\Music\\Harvesta Recordings");
        assert_eq!(disk_item(Some(171_000_000_000), rec).level, Level::Pass);
        assert_eq!(disk_item(Some(1_500_000_000), rec).level, Level::Fix);
        assert!(disk_item(Some(1_500_000_000), rec).detail.contains("on C:"));
        assert_eq!(disk_item(None, rec).level, Level::Note);
        let items = vec![pass("A", "a."), item(Level::Fix, "B", "b.", "do b"), item(Level::Note, "C", "c.", "")];
        assert_eq!(summary(&items), "1 pass, 1 to fix, 1 note: not ready: fix the items marked FIX");
        assert_eq!(summary(&items[..1]), "1 pass, 0 to fix, 0 notes: ready for the set");
        assert_eq!(log_text(&items[1]), "FIX B: b. Fix: do b (0.00 s)");
        assert_eq!(log_text(&Item { took: Duration::from_millis(412), ..items[0].clone() }), "PASS A: a. (0.41 s)");
        assert_eq!(took_text(&items, Duration::from_millis(1060)), "1.1 s");
        let slow = vec![pass("A", "a."), Item { took: Duration::from_millis(7420), ..pass("Tracks analysed", "x") }];
        assert_eq!(took_text(&slow, Duration::from_millis(8600)), "8.6 s; the slowest: Tracks analysed, 7.4 s");
    }

    #[test]
    fn the_cache_is_tallied_on_several_threads_within_its_time() {
        let dir = std::env::temp_dir().join(format!("harvesta-pregig-tally-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let cache = dir.join("Analysis");
        std::fs::create_dir_all(&cache).unwrap();
        // 10 tracks, every third with a valid saved analysis
        let paths: Vec<PathBuf> = (0..10).map(|k| dir.join(format!("t{k}.mp3"))).collect();
        for (k, p) in paths.iter().enumerate() {
            std::fs::write(p, vec![0u8; 100 + k]).unwrap();
            if k % 3 == 0 {
                let m = std::fs::metadata(p).unwrap();
                let t = m.modified().unwrap().duration_since(std::time::UNIX_EPOCH).unwrap();
                let s = p.to_string_lossy();
                let text = format!("#HARVESTA-ANALYSIS 1\npath={s}\nversion={ANALYSIS_VERSION_SEEN}\nsize={}\nmtime={}.{}\n#END\n", m.len(), t.as_secs(), t.subsec_nanos());
                std::fs::write(cache.join(format!("{}.analysis", crate::library::hash_str(&s))), text).unwrap();
            }
        }
        let later = Instant::now() + Duration::from_secs(60);
        assert_eq!(tally(&cache, &paths, later), (4, 10));
        assert_eq!(tally(&cache, &paths[..1], later), (1, 1));
        assert_eq!(tally(&cache, &[], later), (0, 0));
        // out of time: nothing more is looked at
        assert_eq!(tally(&cache, &paths, Instant::now() - Duration::from_millis(1)), (0, 0));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The probes of `run_with_fakes`: a DB2 and both X1s on USB, a slow power read.
    fn fake_usb(vid: u16, _pid: u16) -> Vec<UsbDev> {
        if vid == crate::devprobe::DB2_VID {
            return vec![UsbDev { instance: "USB\\VID_0A4A&PID_FFD2\\NO_SERIAL_NUMBER".into(), driver_version: Some(DB2_DRIVER_GOOD.into()), ..Default::default() }];
        }
        ["KOQMMTS7", "MX0P8RO2"].iter().map(|s| UsbDev { instance: format!("USB\\VID_17CC&PID_2305\\SN-{s}_____"), driver_version: Some(X1_DRIVER_GOOD.into()), ..Default::default() }).collect()
    }
    fn fake_pipes(_: &UsbDev) -> Result<Connection, String> {
        Ok(Connection { bcd_device: 0x0200, pipes: vec![Pipe { endpoint: 0x05, kind: 3 }, Pipe { endpoint: 0x86, kind: 3 }] })
    }
    fn slow_power() -> Option<Power> {
        std::thread::sleep(Duration::from_millis(1600));
        Some(Power { plan: "High performance".into(), plan_guid: crate::devprobe::PLAN_HIGH.into(), on_ac: true, usb_suspend: Some(0), sleep_s: Some(0), hibernate_s: Some(0), screen_s: Some(0), lid: Some(0), ..Default::default() })
    }

    #[test]
    fn another_rig_is_checked_by_its_own_card_buffer_and_controllers() {
        let rig = RigExpect { name: "Home".into(), card: "Speakers (Realtek)".into(), buffer: 256, devices: vec![], midi: vec!["Launchkey Mini".into(), "Pads".into()] };
        assert!(!rig.is_gig_rig());
        assert!(RigExpect { devices: vec!["Xone:DB2".into()], ..Default::default() }.is_gig_rig());
        let facts = |device: &str, buffer: u32, moving: bool| StreamFacts {
            connected: true,
            device: device.into(),
            host: "WASAPI".into(),
            channels: 2,
            rate: 48000,
            buffer,
            want_buffer: 0,
            moving,
            first_callback_ms: 30,
            banner: None,
            first_callback: None,
        };
        assert_eq!(rig_stream_item(&facts("Speakers (Realtek)", 256, true), &rig).level, Level::Pass);
        let other = rig_stream_item(&facts("USB Audio", 256, true), &rig);
        assert!(other.level == Level::Fix && other.detail.contains("not on this rig's Speakers (Realtek)"), "{other:?}");
        assert_eq!(rig_stream_item(&facts("Speakers (Realtek)", 512, true), &rig).level, Level::Fix);
        assert_eq!(rig_stream_item(&facts("Speakers (Realtek)", 256, false), &rig).level, Level::Fix);
        assert_eq!(midi_item("Pads", &["Pads".into()]).level, Level::Pass);
        assert_eq!(midi_item("Pads", &[]).level, Level::Fix);
        // the whole run: no DB2 and no X1 items, one item per MIDI controller
        let probes = Probes {
            usb: fake_usb,
            pipes: fake_pipes,
            power: || None,
            events: || Vec::new(),
            x1_detail: || String::new(),
            free: |_| Some(100_000_000_000),
            asio: || Vec::new(),
            analysis_dir: std::env::temp_dir().join(format!("harvesta-pregig-rig-{}", std::process::id())),
            vc_runtime: VcRuntime::default,
            midi_ins: || vec!["Pads".into()],
        };
        let input = Input {
            stats: Arc::new(Stats::default()),
            status: crate::audio::Status::default(),
            device: DeviceInfo::default(),
            want_buffer: 0,
            set: Vec::new(),
            collection: Vec::new(),
            rec_dir: PathBuf::from("C:\rec"),
            rig: Some(rig),
            dj: None,
            set_secs: Vec::new(),
            ram_bytes: None,
        };
        let r = run_with(input, &probes);
        let titles: Vec<&str> = r.items.iter().map(|i| i.title.as_str()).collect();
        assert!(titles.iter().all(|t| !t.contains("Mixer") && !t.starts_with("Controller ")), "{titles:?}");
        assert!(titles.contains(&"Sound card (Home)"), "{titles:?}");
        let pads = r.items.iter().find(|i| i.title == "MIDI controller Pads").unwrap();
        let lk = r.items.iter().find(|i| i.title == "MIDI controller Launchkey Mini").unwrap();
        assert_eq!((pads.level, lk.level), (Level::Pass, Level::Fix));
    }

    /// HV-148 (2): a computer without the gig rig's mixer, with no rig chosen, gets no mixer or
    /// controller advice: the check follows its own sound card.
    #[test]
    fn a_computer_without_the_mixer_gets_no_mixer_or_controller_items() {
        let probes = Probes {
            usb: |_, _| Vec::new(),
            pipes: fake_pipes,
            power: || None,
            events: || Vec::new(),
            x1_detail: || String::new(),
            free: |_| Some(100_000_000_000),
            asio: || vec!["Generic Low Latency ASIO Driver".into()],
            analysis_dir: std::env::temp_dir().join(format!("harvesta-pregig-plain-{}", std::process::id())),
            vc_runtime: VcRuntime::default,
            midi_ins: || Vec::new(),
        };
        let input = Input {
            stats: Arc::new(Stats::default()),
            status: crate::audio::Status::default(),
            device: DeviceInfo { name: "Speakers (Realtek)".into(), ..Default::default() },
            want_buffer: 0,
            set: Vec::new(),
            collection: Vec::new(),
            rec_dir: PathBuf::from("C:\\rec"),
            rig: None,
            dj: None,
            set_secs: Vec::new(),
            ram_bytes: None,
        };
        let r = run_with(input, &probes);
        let titles: Vec<&str> = r.items.iter().map(|i| i.title.as_str()).collect();
        assert!(titles.iter().all(|t| !t.contains("Mixer") && !t.starts_with("Controller")), "{titles:?}");
        assert!(titles.contains(&"Sound card (Speakers (Realtek))"), "{titles:?}");
        assert!(r.items.iter().all(|i| !i.fix.contains("mixer") && !i.detail.contains("mixer")), "{:?}", r.items);
    }

    /// HV-227: the fixture of the next two tests: a slow power probe beside the 1 s callback window; the report and its health lines.
    fn slow_run() -> (Report, Vec<String>) {
        let probes = Probes {
            usb: fake_usb,
            pipes: fake_pipes,
            power: slow_power,
            events: || vec![Event { t: 0, kind: "audio_cpus".into(), detail: "the audio callback runs on processors 2–7".into() }],
            x1_detail: || "A+C KOQMMTS7: connected, driving its decks; B+D MX0P8RO2: connected, driving its decks".into(),
            free: |_| Some(100_000_000_000),
            asio: || vec!["Xone:DB2 USB ASIO driver".into()],
            analysis_dir: std::env::temp_dir().join(format!("harvesta-pregig-none-{}", std::process::id())),
            vc_runtime: VcRuntime::default,
            midi_ins: || Vec::new(),
        };
        let input = Input {
            stats: Arc::new(Stats::default()),
            status: crate::audio::Status::default(),
            device: DeviceInfo::default(),
            want_buffer: 0,
            set: Vec::new(),
            collection: Vec::new(),
            rec_dir: PathBuf::from("C:\\rec"), rig: None,
            dj: Some(crate::djmode::Status::default()),
            set_secs: Vec::new(),
            ram_bytes: None,
        };
        let _ = crate::health::take_events();
        let r = run_with(input, &probes);
        let lines: Vec<String> = crate::health::take_events().into_iter().filter(|(k, _)| k == "pregig").map(|(_, d)| d).collect();
        (r, lines)
    }

    /// Each item is timed and the slow one named: the LOWER wall bounds and the content only (an upper bound fails on a busy
    /// machine: the ignored gate below, HV-227).
    #[test]
    fn each_item_is_timed_and_the_slow_one_named() {
        let (r, lines) = slow_run();
        let by = |t: &str| r.items.iter().find(|i| i.title == t).unwrap_or_else(|| panic!("{t}: {:?}", r.items));
        // the probes run beside the 1 s callback window, not after it: the slow ones took at least their sleep
        assert!(r.took >= Duration::from_millis(1600), "{:?}", r.took);
        assert!(by("Power plan").took >= Duration::from_millis(1600) && by("Lid").took >= Duration::from_millis(1600));
        assert!(by("Mixer stream").took >= Duration::from_secs(1));
        assert_eq!(by("Controller MX0P8RO2 (decks B+D)").level, Level::Pass);
        assert_eq!(by("Mixer driver and firmware").level, Level::Pass);
        // every health line ends with its time, and the summary names the slow item
        assert_eq!(lines.len(), r.items.len() + 2, "{lines:?}");
        assert!(lines[1..=r.items.len()].iter().all(|l| l.ends_with(" s)")), "{lines:?}");
        assert!(lines.iter().any(|l| l.starts_with("PASS Power plan: High performance. (")), "{lines:?}");
        let sum = lines.last().unwrap();
        assert!(sum.starts_with("summary: ") && sum.contains("; the slowest: Power plan, "), "{sum}");
    }

    /// HV-227 candidate gate (alone, quiet machine): `cargo test --release --features asio,stems -- --ignored each_item_is_timed_speed --test-threads=1`.
    /// The probes run beside the callback window (1.6-2.4 s in all), the fast items take under 0.5 s, and the slow item reads "1.x s".
    #[test]
    #[ignore = "perf-gate: pre-gig workflow latency gate"]
    fn each_item_is_timed_speed_median_of_three_within_the_window() {
        let mut all: Vec<f64> = Vec::new();
        for _ in 0..3 {
            let (r, lines) = slow_run();
            let by = |t: &str| r.items.iter().find(|i| i.title == t).unwrap();
            for t in ["Mixer driver and firmware", "Controller KOQMMTS7 (decks A+C)", "Tracks analysed", "Disk space for recording"] {
                assert!(by(t).took < Duration::from_millis(500), "{t}: {:?}", by(t).took);
            }
            assert!(lines.iter().any(|l| l.starts_with("PASS Power plan: High performance. (1.")), "{lines:?}");
            assert!(lines.last().unwrap().contains("; the slowest: Power plan, 1."), "{:?}", lines.last());
            all.push(r.took.as_secs_f64());
        }
        all.sort_by(|a, b| a.partial_cmp(b).unwrap());
        eprintln!("GATE pregig_run_s sorted: {:?} median {:?}", all, all[1]);
        assert!(all[1] >= 1.6 && all[1] < 2.4, "median {:.2} s of {all:.2?}", all[1]);
    }

    /// track.rs keeps its analysis version private; this follows a real saved analysis, so a new
    /// version there fails here until `ANALYSIS_VERSION_SEEN` follows it.
    #[test]
    fn the_cache_check_reads_what_track_rs_saves() {
        let dir = std::env::temp_dir().join(format!("harvesta-pregig-cache-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // 4 s of clicks at 120 BPM, 44.1 kHz, 16-bit stereo
        let sr = 44100u32;
        let n = sr as usize * 4;
        let mut pcm = Vec::with_capacity(n * 4);
        for i in 0..n {
            let s = if i % (sr as usize / 2) < 400 { ((i as f32 * 0.3).sin() * 20000.0) as i16 } else { 0 };
            pcm.extend_from_slice(&s.to_le_bytes());
            pcm.extend_from_slice(&s.to_le_bytes());
        }
        let mut wav = Vec::new();
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + pcm.len() as u32).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        for v in [16u32] {
            wav.extend_from_slice(&v.to_le_bytes());
        }
        for v in [1u16, 2] {
            wav.extend_from_slice(&v.to_le_bytes());
        }
        wav.extend_from_slice(&sr.to_le_bytes());
        wav.extend_from_slice(&(sr * 4).to_le_bytes());
        for v in [4u16, 16] {
            wav.extend_from_slice(&v.to_le_bytes());
        }
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&(pcm.len() as u32).to_le_bytes());
        wav.extend_from_slice(&pcm);
        let song = dir.join("clicks.wav");
        std::fs::write(&song, wav).unwrap();
        let cache = dir.join("Analysis");
        assert!(!analysed(&cache, &song));
        crate::track::load_file_in(&cache, &song, "T".into(), "A".into()).unwrap();
        assert!(analysed(&cache, &song), "the saved analysis is not recognised: did track.rs's ANALYSIS_VERSION change?");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
