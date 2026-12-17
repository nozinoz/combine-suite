//! Opens the sound card(s) and feeds them from the engine. While a stream plays, its callback
//! borrows the engine from an `EngineSlot` (rt.rs); a supervisor thread opens the streams, takes
//! the engine back when a device fails, stops calling back (the watchdog) or another one is
//! chosen, stops the old streams on a thread of their own (a wedged driver may never return), and
//! reopens the device (or the default output when it is gone) with backoff.

use std::sync::atomic::Ordering::{AcqRel, Acquire, Relaxed, Release};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::sync::{Arc, Mutex, MutexGuard, TryLockError};
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SizedSample};

use crate::engine::{MAX_BLOCK, RingIn, Routing};
use crate::health::{DeviceInfo, Stats};
use crate::rt::{EngineSlot, RtEngine};

/// The open main output, as the header shows it.
pub struct AudioOut {
    pub description: String,
    pub phones_status: String,
}

/// Default sample rate used when there is no sound card.
pub const FALLBACK_SR: f32 = 44100.0;

/// Frames the sound card asks for per callback (the buffer size), 0 until it has run.
static BUFFER_FRAMES: AtomicU32 = AtomicU32::new(0);
pub fn buffer_frames() -> u32 {
    BUFFER_FRAMES.load(Relaxed)
}

/// LOAD indicator (manual 655-658): the part of each buffer's time the audio processing needs,
/// 0..1 (peak, falling back slowly), stored as f32 bits.
static CPU_LOAD: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
pub fn cpu_load() -> f32 {
    f32::from_bits(CPU_LOAD.load(std::sync::atomic::Ordering::Relaxed))
}
fn note_load(used: std::time::Duration, frames: usize, rate: u32) {
    let budget = frames as f64 / rate.max(1) as f64;
    let l = (used.as_secs_f64() / budget.max(1e-6)) as f32;
    let old = cpu_load();
    let v = if l > old { l } else { old * 0.97 + l * 0.03 };
    CPU_LOAD.store(v.min(2.0).to_bits(), std::sync::atomic::Ordering::Relaxed);
}

/// Names of all sound inputs (Preferences > Input Routing > Input Aux).
pub fn list_inputs() -> Vec<String> {
    let host = cpal::default_host();
    match host.input_devices() {
        Ok(devs) => devs.filter_map(|d| d.description().ok().map(|x| x.name().to_string())).collect(),
        Err(_) => Vec::new(),
    }
}

/// Open an input device for Input Aux at the main output's rate: its samples (stereo,
/// interleaved) go into `ring`, which the engine reads (it skips what is too far behind).
pub fn start_input(name: &str, rate: u32, mut ring: RingIn) -> Result<cpal::Stream, String> {
    let host = cpal::default_host();
    let dev = host
        .input_devices()
        .map_err(|e| e.to_string())?
        .find(|d| d.description().map(|x| x.name() == name).unwrap_or(false))
        .ok_or("input device not found")?;
    let ranges: Vec<_> = dev.supported_input_configs().map_err(|e| e.to_string())?.collect();
    let pick = ranges
        .iter()
        .filter(|r| r.min_sample_rate() <= rate && rate <= r.max_sample_rate())
        .find(|r| r.sample_format() == cpal::SampleFormat::F32)
        .cloned()
        .ok_or_else(|| format!("the input can't record at {:.1} kHz like the main output", rate as f32 / 1000.0))?;
    let cfg = pick.with_sample_rate(rate).config();
    let ch = (cfg.channels as usize).max(1);
    let stream = dev
        .build_input_stream(
            cfg,
            move |data: &[f32], _| {
                for f in data.chunks(ch) {
                    if ring.slots() < 2 {
                        // the engine is not reading (no output running): drop the rest
                        break;
                    }
                    let l = f[0];
                    let r = if f.len() > 1 { f[1] } else { l };
                    let _ = ring.push(l);
                    let _ = ring.push(r);
                }
            },
            |_| {},
            None,
        )
        .map_err(|e| e.to_string())?;
    stream.play().map_err(|e| e.to_string())?;
    Ok(stream)
}

// ---- Audio Setup: driver, device, sample rate, latency -----------------------------------------

/// Preferences > Audio Setup > Driver: the sound system by name ("ASIO", "WASAPI"); empty = the
/// system default. ASIO is there only in builds with the `asio` feature.
static DRIVER: Mutex<String> = Mutex::new(String::new());
/// Preferences > Audio Setup > Latency: buffer frames asked of the driver (0 = its own). ASIO
/// drivers like the Xone:DB2's fix the buffer in their own control panel.
static PREF_BUFFER: AtomicU32 = AtomicU32::new(0);

/// ASIO loads one driver per process: the stream's open, the control panel and a stream's
/// teardown take turns with it (HV-063: listing loads no driver at all, `asio_names`).
static ASIO_LOCK: Mutex<()> = Mutex::new(());
static ASIO_OPEN: AtomicBool = AtomicBool::new(false);
/// An ASIO stream is being stopped on the teardown thread. Its driver is not loaded again (no
/// listing, no open) until that is done: ASIO has one driver per process, and loading one would
/// unload the driver a stuck ASIOStop or ASIOExit is still inside. Stays set while the driver
/// does not let go.
static ASIO_CLOSING: AtomicBool = AtomicBool::new(false);
/// HV-060: the ASIO driver's control panel is open (`Backend::open_control_panel`): its driver is
/// loaded on the supervisor thread for it, and nothing else lists or opens ASIO until it closes.
static ASIO_PANEL: AtomicBool = AtomicBool::new(false);
pub const ASIO: &str = "ASIO";

/// HV-063: the ASIO drivers as listed last (`asio_names`), in the registry's order: what every
/// lookup gets while an ASIO stream (or the driver's control panel) is open.
static ASIO_LAST: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// HV-063, tests: a made-up registry in place of Windows' own.
#[cfg(test)]
static TEST_REG: Mutex<Option<Arc<crate::sys::FakeReg>>> = Mutex::new(None);

/// HV-034, the ignored test on the real sound card only: with no made-up registry, Windows' own
/// is read (otherwise a test lists no ASIO driver at all).
#[cfg(test)]
static REAL_REG: AtomicBool = AtomicBool::new(false);

/// HV-063: how often an ASIO driver was loaded to look at it (`asio_device`: the stream's open
/// and the control panel, nothing else; HV-034: not a reopen that uses the kept driver).
static ASIO_LOADS: AtomicU32 = AtomicU32::new(0);

/// The installed ASIO drivers' names, from the registry only (HKLM\SOFTWARE\ASIO: no driver is
/// loaded, so nothing reaches a driver another program, or Harvesta itself, is playing through).
/// HV-032/063: while an ASIO stream is open not even the registry is read; the last listing is
/// served.
fn asio_names() -> Vec<String> {
    if ASIO_OPEN.load(Acquire) {
        return ASIO_LAST.lock().unwrap_or_else(|e| e.into_inner()).clone();
    }
    #[cfg(test)]
    let listed: Vec<String> = match TEST_REG.lock().unwrap_or_else(|e| e.into_inner()).clone() {
        Some(reg) => crate::sys::asio_drivers_in(&*reg).into_iter().map(|d| d.name).collect(),
        None if REAL_REG.load(Acquire) => crate::sys::asio_drivers().into_iter().map(|d| d.name).collect(),
        None => Vec::new(),
    };
    #[cfg(not(test))]
    let listed: Vec<String> = crate::sys::asio_drivers().into_iter().map(|d| d.name).collect();
    *ASIO_LAST.lock().unwrap_or_else(|e| e.into_inner()) = listed.clone();
    listed
}

/// What an ASIO driver said at its last good open (HV-063): a listing loads no driver, so these
/// are known only from there, and unknown until the first open.
#[derive(Clone, Debug, PartialEq)]
pub struct AsioCaps {
    pub outputs: u16,
    pub inputs: u16,
    /// The rate it ran at.
    pub rate: u32,
    /// The standard rates it offers (`rates_of`).
    pub rates: Vec<u32>,
    pub format: String,
    pub buffer: Option<(u32, u32)>,
}

/// The data folder's file of `AsioCaps`, one driver per line.
const ASIO_CAPS_FILE: &str = "asio-devices.txt";

/// `AsioCaps` by driver name, read from `ASIO_CAPS_FILE` when first asked for.
static ASIO_CAPS: Mutex<Option<Vec<(String, AsioCaps)>>> = Mutex::new(None);

/// One line per driver: `name<TAB>outputs<TAB>inputs<TAB>rate<TAB>rates,...<TAB>format<TAB>min-max`
/// (buffer "-" = not said).
fn caps_text(all: &[(String, AsioCaps)]) -> String {
    let mut out = String::new();
    for (name, c) in all {
        let rates: Vec<String> = c.rates.iter().map(|r| r.to_string()).collect();
        let buffer = c.buffer.map(|(a, b)| format!("{a}-{b}")).unwrap_or_else(|| "-".into());
        out.push_str(&format!("{name}\t{}\t{}\t{}\t{}\t{}\t{buffer}\n", c.outputs, c.inputs, c.rate, rates.join(","), c.format));
    }
    out
}

/// `caps_text` read back; a line that does not read is left out.
fn caps_parse(text: &str) -> Vec<(String, AsioCaps)> {
    text.lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            let [name, outputs, inputs, rate, rates, format, buffer] = f[..] else { return None };
            let rates = if rates.is_empty() { Vec::new() } else { rates.split(',').map(|r| r.parse().ok()).collect::<Option<Vec<u32>>>()? };
            let buffer = match buffer.split_once('-') {
                _ if buffer == "-" => None,
                Some((a, b)) => Some((a.parse().ok()?, b.parse().ok()?)),
                None => return None,
            };
            let caps = AsioCaps { outputs: outputs.parse().ok()?, inputs: inputs.parse().ok()?, rate: rate.parse().ok()?, rates, format: format.to_string(), buffer };
            (!name.is_empty()).then(|| (name.to_string(), caps))
        })
        .collect()
}

fn with_caps<R>(f: impl FnOnce(&mut Vec<(String, AsioCaps)>) -> R) -> R {
    let mut g = ASIO_CAPS.lock().unwrap_or_else(|e| e.into_inner());
    // the tests never read or write this PC's data folder
    #[cfg(not(test))]
    let all = g.get_or_insert_with(|| std::fs::read_to_string(crate::library::data_file(ASIO_CAPS_FILE)).map(|t| caps_parse(&t)).unwrap_or_default());
    #[cfg(test)]
    let all = g.get_or_insert_with(Vec::new);
    f(all)
}

/// What the driver said at its last good open, None before the first.
pub fn asio_caps(name: &str) -> Option<AsioCaps> {
    with_caps(|all| all.iter().find(|(n, _)| n == name).map(|(_, c)| c.clone()))
}

/// Keep what the driver said at a good open (written to the data folder when it changed).
fn remember_asio_caps(name: &str, caps: AsioCaps) {
    let text = with_caps(|all| {
        match all.iter_mut().find(|(n, _)| n == name) {
            Some((_, c)) if *c == caps => return None,
            Some((_, c)) => *c = caps,
            None => all.push((name.to_string(), caps)),
        }
        Some(caps_text(all))
    });
    // off the supervisor thread, which has a stream starting
    #[cfg(not(test))]
    if let Some(t) = text {
        let _ = std::thread::Builder::new().name("asio caps".into()).spawn(move || crate::library::write_data(ASIO_CAPS_FILE, &t));
    }
    #[cfg(test)]
    let _ = text;
}

/// An ASIO device as Audio Setup and the device watcher show it: the registry's name with what
/// its last good open said (0 outputs and no rates before the first).
fn asio_info(name: &str) -> DevInfo {
    let c = asio_caps(name);
    DevInfo {
        host: ASIO.into(),
        name: name.to_string(),
        outputs: c.as_ref().map_or(0, |c| c.outputs),
        rates: c.as_ref().map(|c| c.rates.clone()).unwrap_or_default(),
        format: c.as_ref().map(|c| c.format.clone()).unwrap_or_default(),
        buffer: c.and_then(|c| c.buffer),
    }
}

/// The ASIO device to open for `name`: it when installed, else the Built-in Soundcard choice,
/// else the first driver (ASIO has no default; cpal also takes the first).
fn asio_target(names: &[String], name: Option<&str>) -> Option<String> {
    if let Some(n) = name {
        if names.iter().any(|x| x == n) {
            return Some(n.to_string());
        }
        if let Some(f) = fallback().filter(|f| names.contains(f)) {
            return Some(f);
        }
    }
    names.first().cloned()
}

/// HV-063: the one place an ASIO driver is loaded (by the stream's open and the control panel,
/// under the ASIO turn; HV-034: an open of the device, rate and buffer of the last good one uses
/// the instance kept from it, `DriverKeep`): cpal makes a device only by loading drivers in the registry's order, so
/// it is asked for them only up to `name` (a driver listed after it may load when `name` itself
/// fails). The listing comes back with the device: it keeps that driver loaded, so the stream
/// built on it uses this same instance (asio-sys hands a loaded driver out again by name) and no
/// second one is made.
fn asio_device(host: &cpal::Host, name: &str, order: &[String]) -> Result<(cpal::OutputDevices<cpal::Devices>, cpal::Device), String> {
    ASIO_LOADS.fetch_add(1, Relaxed);
    let mut listing = host.output_devices().map_err(err_text)?;
    let at = order.iter().position(|n| n == name);
    while let Some(d) = listing.next() {
        let n = d.description().map(|x| x.name().to_string()).unwrap_or_default();
        if n == name {
            return Ok((listing, d));
        }
        if at.is_some_and(|at| order.iter().position(|x| *x == n).is_some_and(|p| p > at)) {
            break;
        }
    }
    Err(format!("the ASIO driver \"{name}\" did not load"))
}

/// HV-034: what a kept ASIO driver was opened for. An open asking for anything else (another
/// driver, rate or buffer) loads the driver afresh.
#[derive(Clone, Debug, PartialEq)]
struct KeepKey {
    name: String,
    rate: u32,
    buffer: u32,
}

/// HV-034: the ASIO driver kept loaded between reopens of the same device. Loading and unloading
/// it at every reopen (HV-063 did, once per stream) left one Event handle of the Xone:DB2's
/// driver behind each time: +195 over 200 reopens. The hold goes (the driver's ASIOExit) when an
/// open asks for something else, after a failed open, when the device is gone from USB, before
/// its USB port or device is restarted, for the control panel and when the app closes.
struct DriverKeep<T> {
    held: Option<(KeepKey, T)>,
}

impl<T> Default for DriverKeep<T> {
    fn default() -> Self {
        DriverKeep { held: None }
    }
}

impl<T> DriverKeep<T> {
    /// The hold kept for `key`, taken out; one kept for anything else is let go here (before the
    /// open loads another driver: ASIO has one per process).
    fn take_for(&mut self, key: &KeepKey) -> Option<T> {
        match self.held.take() {
            Some((k, t)) if k == *key => Some(t),
            _ => None,
        }
    }

    fn keep(&mut self, key: KeepKey, t: T) {
        self.held = Some((key, t));
    }

    /// The kept driver, taken out to be let go.
    fn release(&mut self) -> Option<T> {
        self.held.take().map(|(_, t)| t)
    }
}

/// HV-034: a loaded ASIO driver: the listing stopped at its device (it keeps the driver loaded,
/// `asio_device`) and the device.
struct AsioHold {
    _listing: cpal::OutputDevices<cpal::Devices>,
    dev: cpal::Device,
}

// SAFETY: made, used and dropped on the audio supervisor thread, where the driver was loaded (the
// backend lives there), like `PanelHold`.
unsafe impl Send for AsioHold {}

/// A turn with the drivers of `host`: `Some(None)` for other sound systems, `Some(guard)` for
/// ASIO, None while an ASIO stream is still being stopped or the driver's control panel is open.
/// Never waits on a stuck driver.
fn asio_turn(host: &str) -> Option<Option<MutexGuard<'static, ()>>> {
    if host != ASIO {
        return Some(None);
    }
    loop {
        if ASIO_CLOSING.load(Acquire) || ASIO_PANEL.load(Acquire) {
            return None;
        }
        match ASIO_LOCK.try_lock() {
            Ok(g) => return Some(Some(g)),
            Err(TryLockError::Poisoned(e)) => return Some(Some(e.into_inner())),
            Err(TryLockError::WouldBlock) => std::thread::sleep(Duration::from_millis(2)),
        }
    }
}

pub fn set_driver(name: &str) {
    *DRIVER.lock().unwrap_or_else(|e| e.into_inner()) = name.to_string();
}
/// The driver as chosen (may be empty or not compiled in).
pub fn driver_pref() -> String {
    DRIVER.lock().unwrap_or_else(|e| e.into_inner()).clone()
}
/// The sound systems this build offers, ASIO first.
pub fn drivers() -> Vec<String> {
    let mut v: Vec<String> = cpal::available_hosts().into_iter().map(|h| h.name().to_string()).collect();
    v.sort_by_key(|n| n != ASIO);
    v
}
/// The driver in use: the chosen one when this build has it, else the system default.
pub fn driver() -> String {
    let want = driver_pref();
    if !want.is_empty() && drivers().iter().any(|d| *d == want) {
        return want;
    }
    cpal::default_host().id().name().to_string()
}
fn host_named(name: &str) -> cpal::Host {
    cpal::available_hosts()
        .into_iter()
        .find(|h| h.name() == name)
        .and_then(|h| cpal::host_from_id(h).ok())
        .unwrap_or_else(cpal::default_host)
}
pub fn set_preferred_buffer(frames: u32) {
    PREF_BUFFER.store(frames, Relaxed);
}
pub fn preferred_buffer() -> u32 {
    PREF_BUFFER.load(Relaxed)
}

/// An output device as Audio Setup and the device watcher show it (read without opening it).
#[derive(Clone, Debug, PartialEq)]
pub struct DevInfo {
    pub host: String,
    pub name: String,
    /// Output channels Harvesta opens (the device's default configuration).
    pub outputs: u16,
    pub rates: Vec<u32>,
    pub format: String,
    /// Buffer sizes the driver allows (frames), None when it does not say.
    pub buffer: Option<(u32, u32)>,
}

/// Standard rates inside the ranges.
fn rates_of(ranges: &[cpal::SupportedStreamConfigRange]) -> Vec<u32> {
    [44100u32, 48000, 88200, 96000, 176400, 192000]
        .into_iter()
        .filter(|&s| ranges.iter().any(|r| r.channels() >= 2 && r.min_sample_rate() <= s && s <= r.max_sample_rate()))
        .collect()
}

fn info_of(host: &str, d: &cpal::Device) -> Option<DevInfo> {
    let name = d.description().ok()?.name().to_string();
    let def = d.default_output_config().ok()?;
    let ranges: Vec<_> = d.supported_output_configs().map(|r| r.collect()).unwrap_or_default();
    let buffer = match def.buffer_size() {
        cpal::SupportedBufferSize::Range { min, max } => Some((*min, *max)),
        _ => None,
    };
    Some(DevInfo { host: host.to_string(), name, outputs: def.channels(), rates: rates_of(&ranges), format: def.sample_format().to_string(), buffer })
}

//// Every output of one sound system, with channel counts. HV-063: ASIO's from the registry, so
/// no driver is loaded (`asio_names`); their channels and rates are from their last good open.
pub fn list_devices(host_name: &str) -> Vec<DevInfo> {
    if host_name == ASIO {
        return if asio_offered() { asio_names().iter().map(|n| asio_info(n)).collect() } else { Vec::new() };
    }
    let host = host_named(host_name);
    if host.id().name() != host_name {
        return Vec::new();
    }
    match host.output_devices() {
        Ok(devs) => devs.filter_map(|d| info_of(host_name, &d)).collect(),
        Err(_) => Vec::new(),
    }
}

/// This build has ASIO (the tests list it from their made-up registry).
fn asio_offered() -> bool {
    cfg!(test) || drivers().iter().any(|d| d == ASIO)
}

/// Names of all sound outputs of the chosen driver.
pub fn list_outputs() -> Vec<String> {
    list_devices(&driver()).into_iter().map(|d| d.name).collect()
}

/// Names of the system's own outputs (the headphone device runs there).
pub fn list_default_outputs() -> Vec<String> {
    let host = cpal::default_host();
    match host.output_devices() {
        Ok(devs) => devs.filter_map(|d| d.description().ok().map(|x| x.name().to_string())).collect(),
        Err(_) => Vec::new(),
    }
}

/// The default output's name with the driver type, as the original lists devices
/// (e.g. "Speakers (WASAPI)"). Does not open the device (nor load an ASIO driver).
pub fn default_output_label() -> Option<String> {
    default_output_label_on(&driver())
}

fn default_output_label_on(h: &str) -> Option<String> {
    if h == ASIO {
        return asio_names().into_iter().next().map(|n| format!("{n} ({ASIO})"));
    }
    let host = host_named(h);
    let dev = default_output(&host)?;
    let name = dev.description().ok()?.name().to_string();
    Some(format!("{name} ({})", host.id().name()))
}

/// Preferences > Audio Setup > Sample Rate: 0 = the device's own rate.
static PREF_RATE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
/// Preferences > Audio Setup > Built-in Soundcard: the output used when the chosen Audio Device
/// is not there (manual: "fallback sound card used if the main device is removed").
static FALLBACK: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

pub fn set_preferred_rate(r: u32) {
    PREF_RATE.store(r, std::sync::atomic::Ordering::Relaxed);
}
pub fn preferred_rate() -> u32 {
    PREF_RATE.load(std::sync::atomic::Ordering::Relaxed)
}
pub fn set_fallback(name: Option<String>) {
    *FALLBACK.lock().unwrap() = name;
}
pub fn fallback() -> Option<String> {
    FALLBACK.lock().unwrap().clone()
}

/// The standard sample rates the device can run at (stereo or more). HV-063: an ASIO device's
/// from its last good open (none before the first: Audio Setup says so).
pub fn supported_rates(name: Option<&str>) -> Vec<u32> {
    supported_rates_on(&driver(), name)
}

fn supported_rates_on(h: &str, name: Option<&str>) -> Vec<u32> {
    if h == ASIO {
        return asio_target(&asio_names(), name).and_then(|n| asio_caps(&n)).map(|c| c.rates).unwrap_or_default();
    }
    let Some(dev) = find_device(&host_named(h), name) else { return Vec::new() };
    let Ok(ranges) = dev.supported_output_configs() else { return Vec::new() };
    rates_of(&ranges.collect::<Vec<_>>())
}

/// A system (not ASIO) output by name.
fn named_device(host: &cpal::Host, n: &str) -> Option<cpal::Device> {
    let is = |d: &cpal::Device| d.description().map(|x| x.name() == n).unwrap_or(false);
    host.output_devices().ok()?.find(is)
}

/// The system's default output as the device it is now, never as cpal's "default output" handle.
/// On WASAPI that handle is opened through ActivateAudioInterfaceAsync, which does its work on a
/// Windows thread-pool thread, and its stream registers a device-notification callback whose
/// cpal code turns the notification thread into a single-threaded COM apartment. A pool thread
/// left like that makes every later ActivateAudioInterfaceAsync fail with RPC_E_CHANGED_MODE
/// ("Cannot change thread mode after it is set") until Windows retires it: the reopen failures of
/// P2.G3. The device itself is activated with IMMDevice::Activate on the calling thread (the
/// audio supervisor's) and registers no callback. A stream on it does not follow a change of the
/// default device; it ends when its device goes, and the reopen then takes the new default.
/// Never for ASIO (cpal would load every driver for it): `asio_target`.
fn default_output(host: &cpal::Host) -> Option<cpal::Device> {
    if host.id().name() == ASIO {
        return None;
    }
    let def = host.default_output_device()?;
    if host.id().name() == "WASAPI" {
        if let Ok(id) = def.id() {
            if let Some(d) = host.output_devices().ok().and_then(|mut ds| ds.find(|d| d.id().ok().as_ref() == Some(&id))) {
                return Some(d);
            }
        }
    }
    Some(def)
}

/// A system (not ASIO) output: `name`, else the Built-in Soundcard choice, else the default.
fn find_device(host: &cpal::Host, name: Option<&str>) -> Option<cpal::Device> {
    if let Some(n) = name {
        if let Some(d) = named_device(host, n) {
            return Some(d);
        }
        // the chosen device is gone: use the Built-in Soundcard choice, then the system default
        if let Some(f) = fallback() {
            if let Some(d) = named_device(host, &f) {
                return Some(d);
            }
        }
    }
    default_output(host)
}

/// The rate the card will run at (the chosen Sample Rate when the device offers it), read without
/// opening a stream. HV-063: for ASIO without loading the driver: the chosen rate (the open
/// confirms it and sets the engine to the rate it really opened at), else the rate of the last
/// good open; None before the first (the caller then starts at `FALLBACK_SR`).
pub fn probe_rate(name: Option<&str>) -> Option<f32> {
    probe_rate_on(&driver(), name)
}

fn probe_rate_on(h: &str, name: Option<&str>) -> Option<f32> {
    let want = preferred_rate();
    if h == ASIO {
        let caps = asio_caps(&asio_target(&asio_names(), name)?);
        if want > 0 && caps.as_ref().is_none_or(|c| c.rates.is_empty() || c.rates.contains(&want)) {
            return Some(want as f32);
        }
        return caps.filter(|c| c.rate > 0).map(|c| c.rate as f32);
    }
    let dev = find_device(&host_named(h), name)?;
    let cfg = dev.default_output_config().ok()?;
    let rates = dev.supported_output_configs().map(|r| rates_of(&r.collect::<Vec<_>>())).unwrap_or_default();
    if want > 0 && rates.contains(&want) {
        return Some(want as f32);
    }
    Some(cfg.sample_rate() as f32)
}

/// Is the output `name` there (for ASIO: is its driver installed; the registry, nothing loaded)?
fn has_device_on(h: &str, name: &str) -> bool {
    if h == ASIO {
        return asio_names().iter().any(|n| n == name);
    }
    named_device(&host_named(h), name).is_some()
}

/// The output used when none is chosen (for ASIO: the first installed driver).
fn default_name_on(h: &str) -> Option<String> {
    if h == ASIO {
        return asio_names().into_iter().next();
    }
    let dev = default_output(&host_named(h))?;
    dev.description().ok().map(|d| d.name().to_string())
}

/// cpal's error as text, with its kind when that says more than Windows' number (`reason_text`
/// reads it).
fn err_text(e: cpal::Error) -> String {
    match e.kind() {
        cpal::ErrorKind::DeviceBusy => format!("{e} [device busy]"),
        cpal::ErrorKind::DeviceNotAvailable => format!("{e} [device not available]"),
        _ => e.to_string(),
    }
}

/// Build an output stream that calls `fill` with f32 samples. The conversion buffer is made
/// here, at its largest size, so the callback never allocates.
fn build<T>(
    dev: &cpal::Device,
    config: cpal::StreamConfig,
    mut fill: impl FnMut(&mut [f32]) + Send + 'static,
    on_error: impl FnMut(cpal::Error) + Send + 'static,
) -> Result<cpal::Stream, String>
where
    T: SizedSample + FromSample<f32> + Send + 'static,
{
    let ch = (config.channels as usize).max(1);
    let mut tmp: Vec<f32> = vec![0.0; MAX_BLOCK * ch];
    dev.build_output_stream(
        config,
        move |data: &mut [T], _| {
            BUFFER_FRAMES.store((data.len() / ch) as u32, Relaxed);
            for part in data.chunks_mut(tmp.len()) {
                let t = &mut tmp[..part.len()];
                fill(t);
                for (o, s) in part.iter_mut().zip(t.iter()) {
                    *o = T::from_sample(s.clamp(-1.0, 1.0));
                }
            }
        },
        on_error,
        None,
    )
    .map_err(err_text)
}

fn build_any(
    dev: &cpal::Device,
    fmt: cpal::SampleFormat,
    config: cpal::StreamConfig,
    fill: impl FnMut(&mut [f32]) + Send + 'static,
    on_error: impl FnMut(cpal::Error) + Send + 'static,
) -> Result<cpal::Stream, String> {
    match fmt {
        cpal::SampleFormat::F32 => build::<f32>(dev, config, fill, on_error),
        cpal::SampleFormat::F64 => build::<f64>(dev, config, fill, on_error),
        cpal::SampleFormat::I16 => build::<i16>(dev, config, fill, on_error),
        cpal::SampleFormat::I32 => build::<i32>(dev, config, fill, on_error),
        cpal::SampleFormat::U16 => build::<u16>(dev, config, fill, on_error),
        other => Err(format!("sound format {other} is not supported")),
    }
}

/// HV-031: the Mix Recorder's External Input, inputs `first` and `first + 1` (0-based) of the main
/// ASIO device, at the output's rate and buffer size. cpal opens inputs 1..first+2 of the driver;
/// the callback copies the pair into the recorder's ring (`recorder::capture_block`: no lock, no
/// allocation, no file) and tells nothing to the supervisor (the main stream gets the driver's
/// messages).
fn open_capture(dev: &cpal::Device, first: usize, rate: u32, buffer: cpal::BufferSize) -> Result<(cpal::Stream, rtrb::Consumer<f32>), String> {
    let def = dev.default_input_config().map_err(err_text)?;
    let have = def.channels() as usize;
    if first + 2 > have {
        return Err(format!("the device has {have} inputs"));
    }
    let mut cfg: cpal::StreamConfig = def.config();
    cfg.channels = (first + 2) as u16;
    cfg.sample_rate = rate;
    cfg.buffer_size = buffer;
    fn take<T>(dev: &cpal::Device, cfg: cpal::StreamConfig, first: usize, rate: u32) -> Result<(cpal::Stream, rtrb::Consumer<f32>), String>
    where
        T: SizedSample + Send + 'static,
        f32: FromSample<T>,
    {
        let ch = cfg.channels as usize;
        let mut ring = crate::recorder::capture_ring(rate);
        let (mut lr, lr_rx) = crate::recorder::lr_ring(rate);
        dev.build_input_stream(
            cfg,
            move |data: &[T], _| {
                crate::recorder::capture_block(&mut ring, data, ch, first, <f32 as FromSample<T>>::from_sample_);
                crate::recorder::lr_block(&mut lr, data, ch, first, <f32 as FromSample<T>>::from_sample_);
            },
            |_| {},
            None,
        )
        .map(|s| (s, lr_rx))
        .map_err(err_text)
    }
    match def.sample_format() {
        cpal::SampleFormat::F32 => take::<f32>(dev, cfg, first, rate),
        cpal::SampleFormat::F64 => take::<f64>(dev, cfg, first, rate),
        cpal::SampleFormat::I16 => take::<i16>(dev, cfg, first, rate),
        cpal::SampleFormat::I32 => take::<i32>(dev, cfg, first, rate),
        other => Err(format!("input sound format {other} is not supported")),
    }
}

/// Find a headphone device config at the same sample rate as the main output. The headphone
/// device is always one of the system's own outputs (an ASIO driver can only open one device).
fn open_phones(name: Option<&str>, rate: u32) -> Result<(cpal::Device, cpal::SampleFormat, cpal::StreamConfig), String> {
    let dev = find_device(&cpal::default_host(), name).ok_or("headphone device not found")?;
    let ranges: Vec<_> = dev.supported_output_configs().map_err(|e| e.to_string())?.collect();
    let fits: Vec<_> = ranges
        .into_iter()
        .filter(|r| r.min_sample_rate() <= rate && rate <= r.max_sample_rate() && r.channels() >= 2)
        .collect();
    let pick = fits
        .iter()
        .find(|r| r.sample_format() == cpal::SampleFormat::F32)
        .or_else(|| fits.first())
        .cloned()
        .ok_or_else(|| format!("the headphone device can't play at {:.1} kHz like the main output", rate as f32 / 1000.0))?;
    let fmt = pick.sample_format();
    let cfg = pick.with_sample_rate(rate).config();
    Ok((dev, fmt, cfg))
}

// ---- COM on the threads that talk to the drivers ----------------------------------------------

/// The COM apartment of the threads that open, list and stop sound devices: single-threaded
/// (STA), set up first thing on each, before any driver code runs there.
///
/// - **ASIO needs it.** The ASIO SDK loads a driver with CoCreateInstance after CoInitialize(0)
///   (an STA), and ASIO drivers are apartment-threaded COM objects without a proxy: in a
///   multithreaded apartment COM would put the driver in another thread's apartment and hand back
///   a proxy that cannot be made.
/// - **cpal 0.18.2 expects it.** It calls CoInitializeEx(COINIT_APARTMENTTHREADED) on every
///   thread it is used from (host/com.rs, for ASIO and for winit's drag and drop); on a thread
///   that is already an STA that is a no-op, so it never changes the apartment.
/// - **WASAPI works in it.** IMMDevice::Activate and IAudioClient are called on the thread itself
///   (in-process objects, no marshalling); the stream's own render thread is cpal's.
///
/// An STA thread should pump window messages (COM's calls into the apartment and some ASIO
/// drivers' hidden windows arrive as messages): the supervisor pumps them on every step.
pub mod com {
    /// Entered COM on this thread; left again when dropped.
    pub struct Apartment {
        pub hr: i32,
    }

    pub const S_OK: i32 = 0;
    pub const S_FALSE: i32 = 1;
    pub const RPC_E_CHANGED_MODE: i32 = 0x8001_0106_u32 as i32;

    impl Apartment {
        /// Short words for the health log.
        pub fn describe(&self) -> String {
            match self.hr {
                S_OK => "COM: single-threaded apartment (STA), set up first on this thread".into(),
                S_FALSE => "COM: this thread was already a single-threaded apartment (STA)".into(),
                RPC_E_CHANGED_MODE => "COM: this thread was already a multithreaded apartment (MTA); ASIO drivers may not load".into(),
                hr => format!("COM: initialisation failed (HRESULT {:#010x})", hr as u32),
            }
        }
    }

    #[cfg(windows)]
    mod imp {
        use std::ffi::c_void;
        const COINIT_APARTMENTTHREADED: u32 = 0x2;
        const COINIT_DISABLE_OLE1DDE: u32 = 0x4;
        const PM_REMOVE: u32 = 1;
        /// MSG (filled and read by Windows only)
        #[repr(C)]
        #[allow(dead_code)]
        pub struct Msg {
            hwnd: *mut c_void,
            message: u32,
            wparam: usize,
            lparam: isize,
            time: u32,
            pt: [i32; 2],
            private: u32,
        }
        #[link(name = "ole32")]
        unsafe extern "system" {
            fn CoInitializeEx(reserved: *mut c_void, coinit: u32) -> i32;
            fn CoUninitialize();
        }
        #[link(name = "user32")]
        unsafe extern "system" {
            fn PeekMessageW(msg: *mut Msg, hwnd: *mut c_void, min: u32, max: u32, remove: u32) -> i32;
            fn TranslateMessage(msg: *const Msg) -> i32;
            fn DispatchMessageW(msg: *const Msg) -> isize;
        }
        pub fn enter() -> i32 {
            // SAFETY: plain COM initialisation of the calling thread.
            unsafe { CoInitializeEx(std::ptr::null_mut(), COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) }
        }
        pub fn leave() {
            // SAFETY: pairs with a successful `enter` on this thread.
            unsafe { CoUninitialize() }
        }
        pub fn pump() {
            let mut m = std::mem::MaybeUninit::<Msg>::zeroed();
            // a bounded number, so a flood of messages cannot hold the supervisor up
            for _ in 0..64 {
                // SAFETY: PeekMessageW fills the MSG it is given; the other two only read it.
                unsafe {
                    if PeekMessageW(m.as_mut_ptr(), std::ptr::null_mut(), 0, 0, PM_REMOVE) == 0 {
                        break;
                    }
                    TranslateMessage(m.as_ptr());
                    DispatchMessageW(m.as_ptr());
                }
            }
        }
    }
    #[cfg(not(windows))]
    mod imp {
        pub fn enter() -> i32 {
            super::S_OK
        }
        pub fn leave() {}
        pub fn pump() {}
    }

    /// Make this thread an STA (call it before anything else on the thread touches COM).
    pub fn enter_sta() -> Apartment {
        Apartment { hr: imp::enter() }
    }

    /// Hand out the window messages waiting for this thread.
    pub fn pump() {
        imp::pump();
    }

    impl Drop for Apartment {
        fn drop(&mut self) {
            if self.hr >= 0 {
                imp::leave();
            }
        }
    }
}

// ---- the device watcher ----------------------------------------------------------------------

/// How often the device watcher looks at the ASIO drivers in the registry while nothing plays.
/// HV-063: that loads no driver, so nothing reaches a card another program (Traktor) or Harvesta
/// itself plays through. The system's devices are listed only at the start and when Windows says
/// they changed (`devnotify`), never on a timer.
pub const WATCH_EVERY: Duration = Duration::from_secs(2);

/// A card plugged in sends Windows' notifications in a burst: the watcher lists once, this long
/// after the first.
pub const WATCH_SETTLE: Duration = Duration::from_millis(300);

/// HV-063's spirit, for the system's devices too: the streams of this program now open
/// (`StreamMark`). While one is, the device watcher asks no device for its formats.
static STREAMS_OPEN: AtomicU32 = AtomicU32::new(0);

/// Held by a stream of this program from its open until it has stopped (`CpalStreams`).
struct StreamMark;

impl StreamMark {
    fn new() -> StreamMark {
        STREAMS_OPEN.fetch_add(1, AcqRel);
        StreamMark
    }
}

impl Drop for StreamMark {
    fn drop(&mut self) {
        STREAMS_OPEN.fetch_sub(1, AcqRel);
    }
}

/// Why the device watcher lists the devices (its "device_watch" line in the health log).
#[derive(Clone, Copy, Debug, PartialEq)]
enum WatchWhy {
    Start,
    /// Windows said a device was added, removed, enabled or disabled, the default changed, or a
    /// device's shared-mode format was changed.
    Changed,
    /// A listing while a stream was open read names only; the stream has closed.
    StreamClosed,
    /// Windows' notifications could not be set up: looked at every `WATCH_EVERY` while nothing
    /// plays.
    Poll,
}

impl WatchWhy {
    fn text(self) -> &'static str {
        match self {
            WatchWhy::Start => "start",
            WatchWhy::Changed => "Windows reported a device change",
            WatchWhy::StreamClosed => "the stream closed (formats not read while it was open)",
            WatchWhy::Poll => "looked again (no device notifications from Windows)",
        }
    }
}

/// What the device watcher reads the devices through: cpal, the registry and Windows'
/// notifications on the computer, a fake in the tests.
trait WatchSource {
    /// The outputs of one sound system by name only: no device is opened or asked for its
    /// formats (WASAPI: the endpoints' names from their property stores; ASIO: the registry).
    fn names(&mut self, host: &str) -> Vec<String>;
    /// ... with what each can do (`list_devices`: WASAPI's default and supported formats, ASIO's
    /// last good open). Never asked while a stream is open.
    fn probe(&mut self, host: &str) -> Vec<DevInfo>;
    /// A stream of this program is open.
    fn stream_open(&self) -> bool;
    /// Windows said the devices changed since the last call.
    fn changed(&mut self) -> bool;
}

/// The device watcher's decisions, apart from its thread (the tests step it).
struct WatchCore {
    lists: Vec<(String, Vec<DevInfo>)>,
    /// No notifications from Windows: every sound system is looked at on `WATCH_EVERY`.
    poll_all: bool,
    started: bool,
    /// The first notification of a burst not listed yet.
    change_at: Option<Instant>,
    /// A listing ran while a stream was open: formats are read when it closes.
    owed: bool,
    polled_at: Option<Instant>,
    /// HV-217: a listing was made after Windows reported a change (or the list gained a
    /// device): the audio supervisor is told once (`take_arrival`).
    arrived: bool,
}

impl WatchCore {
    fn new(hosts: Vec<String>, poll_all: bool) -> WatchCore {
        WatchCore { lists: hosts.into_iter().map(|h| (h, Vec::new())).collect(), poll_all, started: false, change_at: None, owed: false, polled_at: None, arrived: false }
    }

    /// HV-217: whether a device arrived or Windows reported a change since the last call.
    fn take_arrival(&mut self) -> bool {
        std::mem::take(&mut self.arrived)
    }

    /// HV-221: how long the thread may sleep before the next look is due: until the burst of
    /// notifications has settled, until the ASIO registry is next read, and while a stream is
    /// open or a listing is owed until it may have closed. Windows' notification cuts any wait
    /// short.
    fn wait(&self, now: Instant) -> Duration {
        const STREAM_LOOK: Duration = Duration::from_millis(250);
        if !self.started {
            return Duration::ZERO;
        }
        let due = |t: Instant| t.saturating_duration_since(now);
        if let Some(t) = self.change_at {
            return due(t + WATCH_SETTLE);
        }
        if self.owed {
            return STREAM_LOOK;
        }
        match self.polled_at {
            Some(t) if now < t + WATCH_EVERY => due(t + WATCH_EVERY),
            Some(_) => STREAM_LOOK,
            None => WATCH_EVERY,
        }
    }

    /// One look (every 100 ms). True when the list may have changed.
    fn step(&mut self, src: &mut impl WatchSource, now: Instant) -> bool {
        if src.changed() {
            self.change_at.get_or_insert(now);
            self.arrived = true;
        }
        let why = if !self.started {
            Some(WatchWhy::Start)
        } else if self.change_at.is_some_and(|t| now >= t + WATCH_SETTLE) {
            Some(WatchWhy::Changed)
        } else if self.owed && !src.stream_open() {
            Some(WatchWhy::StreamClosed)
        } else {
            None
        };
        if let Some(why) = why {
            self.list(src, why, now);
            return true;
        }
        // HV-063: ASIO's registry (no driver is loaded) while nothing plays, as before; every
        // sound system when Windows sends no notifications
        if src.stream_open() || self.polled_at.is_some_and(|t| now < t + WATCH_EVERY) {
            return false;
        }
        self.polled_at = Some(now);
        let mut changed = Vec::new();
        for (h, list) in self.lists.iter_mut().filter(|(h, _)| self.poll_all || h == ASIO) {
            let new = src.probe(h);
            if new != *list {
                *list = new;
                changed.push(h.clone());
            }
        }
        if changed.is_empty() {
            return false;
        }
        self.arrived = true;
        let why = if self.poll_all { WatchWhy::Poll.text() } else { "the ASIO drivers in the registry changed" };
        crate::health::event("device_watch", &format!("{why}: {}; formats read", self.summary()));
        true
    }

    /// List every sound system: names only while a stream is open (a device seen before keeps
    /// what was read of it; a new one shows no formats until the stream closes), else read afresh.
    fn list(&mut self, src: &mut impl WatchSource, why: WatchWhy, now: Instant) {
        self.started = true;
        self.change_at = None;
        let open = src.stream_open();
        // HV-041/063: a change while a stream plays reads nothing at all, not even names: the
        // devices are listed when the stream closes (the DB2's own absence is still seen through
        // its device interface, HV-038)
        if open && why == WatchWhy::Changed {
            self.owed = true;
            crate::health::event("device_watch", &format!("{}: noted; the devices are listed when the stream closes", why.text()));
            return;
        }
        for (h, list) in self.lists.iter_mut() {
            if open {
                let names = src.names(h);
                *list = names
                    .into_iter()
                    .map(|n| list.iter().find(|d| d.name == n).cloned().unwrap_or_else(|| DevInfo { host: h.clone(), name: n, outputs: 0, rates: Vec::new(), format: String::new(), buffer: None }))
                    .collect();
            } else {
                *list = src.probe(h);
            }
        }
        self.owed = open;
        if !open {
            self.polled_at = Some(now);
        }
        let how = if open { "names only (a stream is open: formats are read when it closes)" } else { "formats read" };
        crate::health::event("device_watch", &format!("{}: {}; {how}", why.text(), self.summary()));
    }

    /// "WASAPI 3, ASIO 2" for the health log.
    fn summary(&self) -> String {
        self.lists.iter().map(|(h, l)| format!("{h} {}", l.len())).collect::<Vec<_>>().join(", ")
    }

    fn all(&self) -> Vec<DevInfo> {
        self.lists.iter().flat_map(|(_, l)| l.iter().cloned()).collect()
    }
}

/// HV-221: Windows' "devices changed" word and the watcher's wait on it. `set` (from Windows'
/// thread) wakes the watcher at once; `wait` sleeps until then or the timeout, so the thread
/// wakes only when something is due instead of ten times a second.
#[derive(Default)]
pub struct Wake {
    changed: Mutex<bool>,
    cv: std::sync::Condvar,
}

impl Wake {
    pub fn set(&self) {
        if let Ok(mut c) = self.changed.lock() {
            *c = true;
        }
        self.cv.notify_all();
    }

    /// The word, once.
    fn take(&self) -> bool {
        self.changed.lock().map(|mut c| std::mem::take(&mut *c)).unwrap_or(false)
    }

    /// Sleeps up to `d`, less when `set` is called meanwhile.
    fn wait(&self, d: Duration) {
        if let Ok(c) = self.changed.lock() {
            let _ = self.cv.wait_timeout_while(c, d, |c| !*c);
        }
    }
}

/// The watcher's source on the computer.
struct CpalWatch {
    changed: Arc<Wake>,
}

impl WatchSource for CpalWatch {
    fn names(&mut self, host: &str) -> Vec<String> {
        if host == ASIO {
            return if asio_offered() { asio_names() } else { Vec::new() };
        }
        let h = host_named(host);
        if h.id().name() != host {
            return Vec::new();
        }
        match h.output_devices() {
            Ok(devs) => devs.filter_map(|d| d.description().ok().map(|x| x.name().to_string())).collect(),
            Err(_) => Vec::new(),
        }
    }
    fn probe(&mut self, host: &str) -> Vec<DevInfo> {
        list_devices(host)
    }
    fn stream_open(&self) -> bool {
        STREAMS_OPEN.load(Acquire) > 0
    }
    fn changed(&mut self) -> bool {
        self.changed.take()
    }
}

/// Windows' word that the sound devices changed: an IMMNotificationClient registered with the
/// MMDevice enumerator (raw COM, like `com`). Its methods run on a thread of Windows' and only
/// set a flag the watcher takes.
#[cfg(windows)]
mod devnotify {
    use std::ffi::c_void;
    use std::sync::Arc;
    use std::sync::atomic::Ordering::AcqRel;
    use std::sync::atomic::AtomicU32;

    #[repr(C)]
    #[derive(Clone, Copy, PartialEq)]
    struct Guid(u32, u16, u16, [u8; 8]);

    /// PROPERTYKEY
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct PropertyKey {
        fmtid: Guid,
        pid: u32,
    }

    const CLSID_MM_DEVICE_ENUMERATOR: Guid = Guid(0xBCDE0395, 0xE52F, 0x467C, [0x8E, 0x3D, 0xC4, 0x57, 0x92, 0x91, 0x69, 0x2E]);
    const IID_IMM_DEVICE_ENUMERATOR: Guid = Guid(0xA95664D2, 0x9614, 0x4F35, [0xA7, 0x46, 0xDE, 0x8D, 0xB6, 0x36, 0x17, 0xE6]);
    const IID_IUNKNOWN: Guid = Guid(0, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);
    const IID_IMM_NOTIFICATION_CLIENT: Guid = Guid(0x7991EEC9, 0x7E89, 0x4D85, [0x83, 0x90, 0x6C, 0x70, 0x3C, 0xEC, 0x60, 0xC0]);
    /// PKEY_AudioEngine_DeviceFormat (pid 0): the shared-mode format set in Windows' Sound settings.
    const DEVICE_FORMAT: Guid = Guid(0xF19F064D, 0x082C, 0x4E27, [0xBC, 0x73, 0x68, 0x82, 0xA1, 0xBB, 0x8E, 0x4C]);
    const CLSCTX_ALL: u32 = 0x17;
    const E_NOINTERFACE: i32 = 0x8000_4002_u32 as i32;
    const E_POINTER: i32 = 0x8000_4003_u32 as i32;
    /// EDataFlow eRender
    const RENDER: i32 = 0;

    #[link(name = "ole32")]
    unsafe extern "system" {
        fn CoCreateInstance(clsid: *const Guid, outer: *mut c_void, ctx: u32, iid: *const Guid, out: *mut *mut c_void) -> i32;
    }

    /// IMMDeviceEnumerator's methods in vtable order (only the ones called are typed).
    #[repr(C)]
    struct EnumeratorVtbl {
        _query_interface: usize,
        _add_ref: usize,
        release: unsafe extern "system" fn(*mut c_void) -> u32,
        _enum_audio_endpoints: usize,
        _get_default_audio_endpoint: usize,
        _get_device: usize,
        register: unsafe extern "system" fn(*mut c_void, *mut Client) -> i32,
        unregister: unsafe extern "system" fn(*mut c_void, *mut Client) -> i32,
    }

    /// IMMNotificationClient's methods in vtable order.
    #[repr(C)]
    struct ClientVtbl {
        query_interface: unsafe extern "system" fn(*mut Client, *const Guid, *mut *mut c_void) -> i32,
        add_ref: unsafe extern "system" fn(*mut Client) -> u32,
        release: unsafe extern "system" fn(*mut Client) -> u32,
        state_changed: unsafe extern "system" fn(*mut Client, *const u16, u32) -> i32,
        added: unsafe extern "system" fn(*mut Client, *const u16) -> i32,
        removed: unsafe extern "system" fn(*mut Client, *const u16) -> i32,
        default_changed: unsafe extern "system" fn(*mut Client, i32, i32, *const u16) -> i32,
        property_changed: unsafe extern "system" fn(*mut Client, *const u16, PropertyKey) -> i32,
    }

    #[repr(C)]
    struct Client {
        vtbl: *const ClientVtbl,
        refs: AtomicU32,
        changed: Arc<super::Wake>,
    }

    static VTBL: ClientVtbl = ClientVtbl { query_interface, add_ref, release, state_changed, added, removed, default_changed, property_changed };

    // SAFETY (all of them): Windows calls them with the pointer `register` gave it, which stays
    // valid while a reference is held; they touch nothing but the object's atomics.
    unsafe extern "system" fn query_interface(this: *mut Client, iid: *const Guid, out: *mut *mut c_void) -> i32 {
        if out.is_null() || iid.is_null() {
            return E_POINTER;
        }
        unsafe {
            if *iid == IID_IUNKNOWN || *iid == IID_IMM_NOTIFICATION_CLIENT {
                add_ref(this);
                *out = this.cast();
                0
            } else {
                *out = std::ptr::null_mut();
                E_NOINTERFACE
            }
        }
    }
    unsafe extern "system" fn add_ref(this: *mut Client) -> u32 {
        unsafe { (*this).refs.fetch_add(1, AcqRel) + 1 }
    }
    unsafe extern "system" fn release(this: *mut Client) -> u32 {
        unsafe {
            let n = (*this).refs.fetch_sub(1, AcqRel) - 1;
            if n == 0 {
                drop(Box::from_raw(this));
            }
            n
        }
    }
    fn mark(this: *mut Client) -> i32 {
        // SAFETY: as above
        unsafe { (*this).changed.set() };
        0
    }
    unsafe extern "system" fn state_changed(this: *mut Client, _id: *const u16, _state: u32) -> i32 {
        mark(this)
    }
    unsafe extern "system" fn added(this: *mut Client, _id: *const u16) -> i32 {
        mark(this)
    }
    unsafe extern "system" fn removed(this: *mut Client, _id: *const u16) -> i32 {
        mark(this)
    }
    unsafe extern "system" fn default_changed(this: *mut Client, flow: i32, _role: i32, _id: *const u16) -> i32 {
        if flow == RENDER { mark(this) } else { 0 }
    }
    unsafe extern "system" fn property_changed(this: *mut Client, _id: *const u16, key: PropertyKey) -> i32 {
        // other properties (names, icons, jack info) change often and say nothing of the outputs
        if key.fmtid == DEVICE_FORMAT && key.pid == 0 { mark(this) } else { 0 }
    }

    /// The registration; undone when dropped (on the thread that made it).
    pub struct Notify {
        enumerator: *mut c_void,
        client: *mut Client,
    }

    impl Notify {
        /// Set `changed` whenever Windows reports a change of the sound devices. Err: the HRESULT.
        pub fn register(changed: Arc<super::Wake>) -> Result<Notify, i32> {
            let mut e: *mut c_void = std::ptr::null_mut();
            // SAFETY: plain COM creation on this thread (an STA, `com::enter_sta`); the vtables
            // are IMMDeviceEnumerator's and our own IMMNotificationClient's.
            unsafe {
                let hr = CoCreateInstance(&CLSID_MM_DEVICE_ENUMERATOR, std::ptr::null_mut(), CLSCTX_ALL, &IID_IMM_DEVICE_ENUMERATOR, &mut e);
                if hr < 0 || e.is_null() {
                    return Err(hr);
                }
                let client = Box::into_raw(Box::new(Client { vtbl: &VTBL, refs: AtomicU32::new(1), changed }));
                let vt = *(e as *const *const EnumeratorVtbl);
                let hr = ((*vt).register)(e, client);
                if hr < 0 {
                    release(client);
                    ((*vt).release)(e);
                    return Err(hr);
                }
                Ok(Notify { enumerator: e, client })
            }
        }
    }

    impl Drop for Notify {
        fn drop(&mut self) {
            // SAFETY: undoes `register` with the pointers it made
            unsafe {
                let vt = *(self.enumerator as *const *const EnumeratorVtbl);
                ((*vt).unregister)(self.enumerator, self.client);
                release(self.client);
                ((*vt).release)(self.enumerator);
            }
        }
    }
}

#[cfg(not(windows))]
mod devnotify {
    pub struct Notify;
    impl Notify {
        pub fn register(_changed: std::sync::Arc<super::Wake>) -> Result<Notify, i32> {
            Err(-1)
        }
    }
}

/// Lists the output devices of every sound system on its own thread, so plugging a card in is
/// noticed without the user interface (or the audio thread) waiting for the drivers. It lists at
/// the start and when Windows reports a change; while a stream of this program is open it reads
/// names only and asks no device for its formats (that waits for the stream to close).
pub struct DeviceWatcher {
    rx: Receiver<Vec<DevInfo>>,
    stop: Arc<AtomicBool>,
    wake: Arc<Wake>,
}

impl DeviceWatcher {
    pub fn start() -> Option<DeviceWatcher> {
        let (tx, rx) = std::sync::mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let st = stop.clone();
        let changed = Arc::new(Wake::default());
        let wake = changed.clone();
        std::thread::Builder::new()
            .name("device watcher".into())
            .spawn(move || {
                let _com = com::enter_sta();
                let notify = devnotify::Notify::register(changed.clone());
                if let Err(hr) = &notify {
                    crate::health::event("device_watch", &format!("no device notifications from Windows (HRESULT {:#010x}): looking every {} s while nothing plays", *hr as u32, WATCH_EVERY.as_secs()));
                }
                let mut src = CpalWatch { changed: changed.clone() };
                let mut core = WatchCore::new(drivers(), notify.is_err());
                let mut last: Option<Vec<DevInfo>> = None;
                while !st.load(Relaxed) {
                    if core.step(&mut src, Instant::now()) {
                        let all = core.all();
                        if last.as_ref() != Some(&all) {
                            if tx.send(all.clone()).is_err() {
                                break;
                            }
                            last = Some(all);
                        }
                    }
                    // HV-217: the supervisor waiting to reopen a device tries at once
                    if core.take_arrival() {
                        note_device_arrival();
                    }
                    // HV-221: asleep until something is due or Windows says the devices changed
                    changed.wait(core.wait(Instant::now()).max(Duration::from_millis(20)));
                }
                drop(notify);
            })
            .ok()?;
        Some(DeviceWatcher { rx, stop, wake })
    }

    /// The newest device list, when it changed.
    pub fn poll(&self) -> Option<Vec<DevInfo>> {
        let mut out = None;
        while let Ok(v) = self.rx.try_recv() {
            out = Some(v);
        }
        out
    }
}

impl Drop for DeviceWatcher {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
        self.wake.set();
    }
}

// ---- streams, device loss and reopening ----------------------------------------------------------

/// What a stream's error callback reports (atomics only: it runs on the audio thread).
#[derive(Default)]
pub struct StreamFlags {
    /// The stream has stopped for good (device removed or invalidated, ...): reopen.
    pub fatal: AtomicBool,
    /// Why, as `ErrorCode`.
    pub code: AtomicU32,
    /// What the first callback got of `sys::boost_audio_thread`, with `BOOST_TRIED` (0 until then;
    /// the supervisor logs it and sets it back to 0).
    pub boost: AtomicU32,
    /// ... and the id of the thread it ran on (the kernel trace names threads by id).
    pub boost_thread: AtomicU32,
}

const BOOST_TRIED: u32 = 0x100;

/// Error kinds the supervisor tells apart (cpal::ErrorKind cannot be stored in an atomic).
#[derive(Clone, Copy, PartialEq, Debug)]
#[repr(u32)]
pub enum ErrorCode {
    None = 0,
    DeviceNotAvailable = 1,
    StreamInvalidated = 2,
    DeviceBusy = 3,
    Other = 4,
    /// ASIO driver messages, which cpal passes on as an invalidated stream: kAsioResetRequest,
    /// kAsioResyncRequest, and a sample rate change.
    AsioReset = 5,
    AsioResync = 6,
    RateChanged = 7,
}
impl ErrorCode {
    fn from_u32(v: u32) -> ErrorCode {
        match v {
            1 => ErrorCode::DeviceNotAvailable,
            2 => ErrorCode::StreamInvalidated,
            3 => ErrorCode::DeviceBusy,
            5 => ErrorCode::AsioReset,
            6 => ErrorCode::AsioResync,
            7 => ErrorCode::RateChanged,
            0 => ErrorCode::None,
            _ => ErrorCode::Other,
        }
    }
    pub fn text(self) -> &'static str {
        match self {
            ErrorCode::None => "unknown",
            ErrorCode::DeviceNotAvailable => "device not available (disconnected or invalidated)",
            ErrorCode::StreamInvalidated => "stream invalidated",
            ErrorCode::DeviceBusy => "device busy",
            ErrorCode::Other => "stream error",
            ErrorCode::AsioReset => "the ASIO driver asked for a reset",
            ErrorCode::AsioResync => "the ASIO driver lost sync and asked for a restart",
            ErrorCode::RateChanged => "the sample rate was changed outside Harvesta",
        }
    }
}

/// The error callback of every stream: counts, and raises `fatal` for the errors after which
/// cpal's stream has ended (all but over/underruns and notices). cpal's ASIO host turns the
/// driver's kAsioResetRequest and kAsioResyncRequest messages (and a rate change) into
/// `StreamInvalidated` errors, half a second after the last of a burst; they are told apart by
/// cpal's message (no allocation: this can run on the audio thread).
fn error_handler(stats: Arc<Stats>, flags: Arc<StreamFlags>) -> impl FnMut(cpal::Error) + Send + 'static {
    move |e: cpal::Error| {
        stats.stream_errors.fetch_add(1, Relaxed);
        let code = match e.kind() {
            cpal::ErrorKind::Xrun => {
                stats.xruns.fetch_add(1, Relaxed);
                return;
            }
            cpal::ErrorKind::DeviceChanged | cpal::ErrorKind::RealtimeDenied => return,
            cpal::ErrorKind::DeviceNotAvailable => ErrorCode::DeviceNotAvailable,
            cpal::ErrorKind::StreamInvalidated => match e.message() {
                Some(m) if m.contains("reset was requested") => ErrorCode::AsioReset,
                Some(m) if m.contains("resynchronization was requested") => ErrorCode::AsioResync,
                Some(m) if m.contains("Sample rate changed") => ErrorCode::RateChanged,
                _ => ErrorCode::StreamInvalidated,
            },
            cpal::ErrorKind::DeviceBusy => ErrorCode::DeviceBusy,
            _ => ErrorCode::Other,
        };
        flags.code.store(code as u32, Relaxed);
        flags.fatal.store(true, Release);
    }
}

/// A stream that was opened.
#[derive(Clone, Debug)]
pub struct Opened {
    /// For the header ("48.0 kHz").
    pub description: String,
    pub phones_status: String,
    /// The device's name.
    pub device: String,
    pub rate: u32,
    /// The sound system ("ASIO", "WASAPI") and the output channels opened.
    pub host: String,
    pub channels: u16,
    /// HV-060: the input and output latency the driver reports, in frames (ASIOGetLatencies);
    /// None when the driver does not say (WASAPI).
    pub latency: Option<(u32, u32)>,
}

/// What the supervisor needs from a sound system: cpal on the computer, a fake in the tests.
/// The output-stream code lives in one place (`CpalBackend::open`), so channel counts and other
/// devices can be added there.
pub trait Backend {
    /// The open streams. They are stopped on a thread of their own.
    type Streams: Send + 'static;
    /// Is an output with this name there now?
    fn has_device(&self, name: &str) -> bool;
    /// The system default output's name, None when there is none (asked only while nothing
    /// opens, for the "Waiting for ..." status).
    fn default_name(&self) -> Option<String> {
        None
    }
    /// Open the output `main` (None = the system default) and, when the engine's routing asks
    /// for it, the headphone device. The engine is set up for the stream here (rate, headphone
    /// ring); the main stream's callback renders it from `slot`, where the supervisor puts it
    /// once this returns (callbacks before that play silence).
    fn open(&mut self, rt: &mut RtEngine, slot: Arc<EngineSlot>, main: Option<&str>, phones: Option<&str>, flags: Arc<StreamFlags>) -> Result<(Self::Streams, Opened), String>;
    /// An `open` failed (the next try looks at the devices afresh).
    fn open_failed(&mut self) {}
    /// HV-034: let go of a driver kept loaded between reopens (the device is gone from USB): the
    /// next open loads it afresh.
    fn release_driver(&mut self) {}
    /// The supervisor is about to stop `s` (on its own thread, before `stop` runs).
    fn stopping(&mut self, _s: &Self::Streams) {}
    /// Stop the streams. Runs on a teardown thread: a wedged driver may block in here for good.
    fn stop(s: Self::Streams);
    /// Restart this output device's USB connection (HV-023: the Xone:DB2 through the task Setup
    /// installs). None when this backend cannot for this device: then nothing is tried. The
    /// restart runs on a thread of its own and says on the channel how it went; it is asked for
    /// only while no stream of this program is open, since Windows does not restart a device that
    /// is in use (it puts that off until a reboot).
    fn reset_device(&mut self, _name: &str) -> Option<Receiver<Result<String, String>>> {
        None
    }
    /// Whether `reset_device` would try for this device (asked before acting early).
    fn reset_device_possible(&self, _name: &str) -> bool {
        false
    }
    /// HV-037: Windows' restart of the device alone (pnputil), for a port cycle (`reset_device`)
    /// that brought the device back on USB but not its sound. None when this backend cannot.
    fn restart_device(&mut self, _name: &str) -> Option<Receiver<Result<String, String>>> {
        None
    }
    /// HV-038: is this device's hardware plugged in? None when the backend cannot tell (then it
    /// counts as there). An ASIO driver is listed, and even opens, without its hardware: the
    /// Xone:DB2's opens at 44100 Hz and never calls back.
    fn present(&self, _name: &str) -> Option<bool> {
        None
    }
    /// HV-217: how many device arrivals (or changes Windows reported) the device watcher has
    /// seen; a number that moves while a reopen waits sends the reopen at once.
    fn arrivals(&self) -> u64 {
        0
    }
    /// HV-043: keep the computer and its screen on (`on`), or let Windows idle them again. Asked
    /// for while a stream is open and while a lost device is brought back (see `sys::keep_awake`).
    fn keep_awake(&mut self, _on: bool) -> Result<(), String> {
        Ok(())
    }
    /// HV-060: why this device has no driver control panel to open, None when it has (asked
    /// before its stream is closed for it).
    fn control_panel_missing(&self, _name: &str) -> Option<String> {
        Some("this sound system has no driver control panel".into())
    }
    /// HV-060: open the driver's own control panel for this device (ASIO's ASIOControlPanel), with
    /// no stream of this program open. The driver stays loaded for the panel until
    /// `close_control_panel`.
    fn open_control_panel(&mut self, _name: &str) -> Result<(), String> {
        Err("this sound system has no driver control panel".into())
    }
    /// Whether the panel `open_control_panel` opened is still on the screen.
    fn control_panel_up(&self) -> bool {
        false
    }
    /// Let go of the driver loaded for the panel.
    fn close_control_panel(&mut self) {}
}

/// HV-060: the status while the driver's control panel is open (Audio Setup says so under its
/// Settings button).
pub const PANEL_STATUS: &str = "Driver control panel open";

/// HV-060: after the driver's control panel was asked for, its driver stays loaded at least this
/// long before the supervisor looks whether the panel is still up (a driver may put its window up
/// a moment after the call returns).
pub const PANEL_GRACE: Duration = Duration::from_secs(1);

/// HV-023: a stream open with no sound this long since it opened gets one device reset (when the
/// backend can reset it), and if the sound is still missing `RESET_GRACE` after the reset the user
/// is asked to switch the device off and on. HV-042: 0.6 s (with `STALL_FIRST` and `RESET_SETTLE`
/// at 0.6 s too), so a stuck start costs under 2 s of silence, not 5.5: on the laptop every first
/// callback logged so far came 210–330 ms after the open (5–7 Nov), and the stuck opens never
/// called back at all.
pub const RESET_AFTER: Duration = Duration::from_millis(600);
/// ... and a device that can be reset and stops calling back in mid-set is given up after this
/// long and reset at once, with no reopen first: in the tests of 5 and 6 Nov the DB2 never came
/// back by itself from such a stop (11 of 11, waits up to 5 s), and only a restart of its USB
/// device brought it back.
pub const RESET_GAP: Duration = Duration::from_secs(1);
pub const RESET_GRACE: Duration = Duration::from_secs(8);
/// HV-037 (approved 6 Nov): a port cycle brought the DB2 back on USB, but its reopened stream has
/// been silent this long: Windows restarts it once (pnputil), and only if that fails too is the
/// user asked to switch it off and on.
pub const RESTART_SILENT: Duration = Duration::from_secs(3);
/// After Windows has restarted the device, the first open waits this long (its driver starts; the
/// DB2 is back on USB 0.5 s after a port cycle).
const RESET_SETTLE: Duration = Duration::from_millis(600);
/// A DB2 that stalls again is restarted at most `RESTART_MAX` times in `RESTART_WINDOW`, and no two
/// restarts closer than `db2::CYCLE_EVERY` (the port cycle's own limit); beyond that the user is
/// asked to switch it off and on.
const RESTART_MAX: usize = 3;
const RESTART_WINDOW: Duration = Duration::from_secs(120);
/// The banner when a reset did not bring the sound back.
pub const POWER_CYCLE_TEXT: &str = "Your mixer isn't sending audio. Switch it off and on again.";

/// What the user interface shows of the sound card.
#[derive(Clone, Debug, Default)]
pub struct Status {
    pub connected: bool,
    pub description: String,
    pub phones_status: String,
    pub device: String,
    /// Output channels of the open device (0 while none is open).
    pub channels: u16,
    /// HV-060: the open stream's input and output latency in frames, as its driver reports them
    /// (`Opened::latency`).
    pub latency: Option<(u32, u32)>,
    /// A message for the status line when the device was lost or came back.
    pub message: Option<String>,
    /// While a lost or silent device is being brought back: the banner over the decks.
    pub banner: Option<String>,
    /// Counts changes, so the user interface knows when to look.
    pub version: u64,
}

/// First wait before trying a device again (one that was lost, or did not open), and the
/// longest while it is not there.
pub const RETRY_FIRST: Duration = Duration::from_millis(200);
pub const RETRY_MAX: Duration = Duration::from_secs(3);
/// The longest wait while the device is there but does not open: another program has it (Traktor
/// in WASAPI exclusive mode), or its driver is starting. The sound is back at most this long
/// (plus the open itself, tens of milliseconds) after it lets go. A try that fails costs a
/// driver call of a few milliseconds.
pub const RETRY_PRESENT_MAX: Duration = Duration::from_millis(1500);
/// HV-217: a device that is there but will not open for a reason other than another program
/// holding it (a driver that does not load because the unit is switched off) is tried every
/// `RETRY_PRESENT_MAX` for `SLOW_AFTER` tries, then every 5 s for as many, then every 15 s, then
/// every 30 s. A plug or power-on that Windows reports (`note_device_arrival`) tries at once.
pub const SLOW_AFTER: u32 = 20;

/// The longest wait before the next try of a present device that does not open, after `failures`
/// failed tries (HV-217).
pub fn present_cap(failures: u32) -> Duration {
    match failures / SLOW_AFTER {
        0 => RETRY_PRESENT_MAX,
        1 => Duration::from_secs(5),
        2 => Duration::from_secs(15),
        _ => Duration::from_secs(30),
    }
}

/// Counts the devices the watcher saw arrive (or change); the supervisor tries a waiting reopen
/// at once when it moves (HV-217).
static ARRIVALS: AtomicU64 = AtomicU64::new(0);

/// The device watcher saw a device arrive or Windows report a change.
pub fn note_device_arrival() {
    ARRIVALS.fetch_add(1, AcqRel);
}

/// HV-038: while a device that can tell is not plugged in, how often to look for it (a cheap
/// SetupAPI query, nothing opened): its sound is back this long, plus the open, after it is on
/// USB again (the DB2 takes about 1.1 s from the cable to its first audio).
pub const ABSENT_POLL: Duration = Duration::from_millis(200);
/// How often the supervisor thread looks at the streams (and takes requests).
const STEP_EVERY: Duration = Duration::from_millis(20);

/// An open error in words for the status line and the banner (the health log keeps the
/// driver's own text beside it). Windows' audio errors come as HRESULT numbers.
pub fn reason_text(e: &str) -> String {
    let has = |words: &[&str]| words.iter().any(|w| e.contains(w));
    // AUDCLNT_E_DEVICE_IN_USE (0x8889000A)
    if has(&["-2004287478", "0x8889000A", "0x8889000a", "[device busy]"]) {
        return "in use by another program (one that takes it for itself, like Traktor in WASAPI exclusive mode)".into();
    }
    // RPC_E_CHANGED_MODE (0x80010106)
    if has(&["-2147417850", "0x80010106", "Cannot change thread mode"]) {
        return "Windows refused to open it (COM thread mode)".into();
    }
    // AUDCLNT_E_DEVICE_INVALIDATED, AUDCLNT_E_ENDPOINT_CREATE_FAILED
    if has(&["-2004287484", "-2004287473", "[device not available]"]) {
        return "not available (unplugged, switched off or reconfigured)".into();
    }
    // AUDCLNT_E_SERVICE_NOT_RUNNING
    if has(&["-2004287472"]) {
        return "the Windows Audio service is not running".into();
    }
    // AUDCLNT_E_UNSUPPORTED_FORMAT
    if has(&["-2004287480"]) {
        return "it does not take the sample format".into();
    }
    if has(&["has not let go"]) {
        return "the ASIO driver has not let go of the last stream yet".into();
    }
    if has(&["not found", "no sound output", "sound output found"]) {
        return "not connected".into();
    }
    // the driver's text without cpal's "(os error ...)" tail
    let t = match e.rfind(" (os error ") {
        Some(i) if e.ends_with(')') => &e[..i],
        _ => e,
    };
    t.trim().to_string()
}

/// The watchdog: a stream meant to be running whose callback has not come for this long is logged
/// as a gap ("stream_gap"). The Xone:DB2's period is 512 frames at 48 kHz, 10.7 ms, and the
/// longest gap between two callbacks in normal play over USB was 15.6 ms: 400 ms is 37 periods,
/// 25 times that worst gap, so jitter and a busy computer never trip it.
pub const STALL_AFTER: Duration = Duration::from_millis(400);
/// ... and the stream is kept open through the gap for this long before it is treated as a lost
/// device (HV-032). The DB2's driver stops calling back without any error when the mixer is
/// switched off, but also for a moment in mid-set, and a stream closed and opened again at once
/// can come back silent until the mixer is power-cycled: closing it after 400 ms turned a short
/// hiccup into a 21-minute outage in the soak of 5 Nov. A gap ridden out still counts as a dropout
/// in the health log (`gaps`, over 2 periods). A device that can be reset waits `RESET_GAP` instead.
pub const RIDE_OUT: Duration = Duration::from_secs(5);

/// Test switches for the laptop runs (HV-023/032), read once; unset in normal use.
/// HARVESTA_RIDE_OUT_MS: how long a silent stream stays open, in ms, instead of `RESET_GAP` or
/// `RIDE_OUT`.
fn ride_out_override() -> Option<Duration> {
    static V: std::sync::OnceLock<Option<Duration>> = std::sync::OnceLock::new();
    *V.get_or_init(|| std::env::var("HARVESTA_RIDE_OUT_MS").ok().and_then(|v| v.parse().ok()).map(Duration::from_millis))
}

/// HARVESTA_TEST_DB2_RESET_S: this many seconds after the start, the sound card's stream is
/// closed and its reset asked for as if it had been silent for `RESET_AFTER` (once).
fn test_reset_after() -> Option<Duration> {
    std::env::var("HARVESTA_TEST_DB2_RESET_S").ok().and_then(|v| v.parse().ok()).map(Duration::from_secs)
}
/// ... and never less than this many periods (a large buffer: 8192 frames at 44.1 kHz are 186 ms).
const STALL_PERIODS: u32 = 4;
/// A new stream's first callback may take longer while the driver starts. The wait for it starts
/// at this and doubles with each stream in a row that never called back (0.6 s, 1.2 s, 2.4 s), up to
/// `STALL_FIRST_MAX`: the Xone:DB2's ASIO driver sometimes needs more than a second, and giving
/// up on every try after one second would reopen it for ever. A loss that is a real one (the
/// device went away, or called back and then stopped) starts again at this. The wait after the
/// callbacks have started is `RIDE_OUT` and does not change.
pub const STALL_FIRST: Duration = Duration::from_millis(600);
/// The longest wait for the first callback of a new stream.
pub const STALL_FIRST_MAX: Duration = Duration::from_millis(8000);
/// How long the supervisor waits for a callback that is inside the engine to hand it back (a
/// callback takes a few milliseconds; much longer means it is stuck).
const TAKE_WAIT: Duration = Duration::from_millis(500);
/// How long the supervisor waits for old streams to stop (ASIOStop, ASIODisposeBuffers, ASIOExit
/// on the teardown thread) before it leaves that thread behind and carries on.
pub const TEARDOWN_WAIT: Duration = Duration::from_secs(2);

/// HV-042: the banner while a fresh stream has not called back yet.
pub fn starting_text(device: &str) -> String {
    format!("Starting {device}… the sound is ready in a moment")
}

/// The banner while a device is being brought back.
fn banner_text(device: &str) -> String {
    if device.is_empty() { "Audio device not responding: reconnecting…".to_string() } else { format!("Audio device not responding: reconnecting… ({device})") }
}

/// Opens the streams, notices a lost or silent device and reopens it (or the default output when
/// it is gone) with backoff. The engine keeps its state through all of it: playing decks keep
/// their position and play on when the sound is back, and while no device runs the commands of
/// the user interface are still taken in.
pub struct Supervisor<B: Backend> {
    backend: B,
    /// The engine while no stream has it.
    rt: Option<Box<RtEngine>>,
    streams: Option<B::Streams>,
    /// Where the running stream's callback finds the engine.
    slot: Option<Arc<EngineSlot>>,
    /// The slot of a closed stream whose callback had not let go of the engine in time: the engine
    /// lands back in it once that callback ends, and the next open fetches it from there.
    lost_slot: Option<Arc<EngineSlot>>,
    /// The running stream.
    opened: Option<Opened>,
    flags: Arc<StreamFlags>,
    main: Option<String>,
    phones: Option<String>,
    retry_at: Option<Instant>,
    backoff: Duration,
    failures: u32,
    /// HV-217: `Backend::arrivals` as last looked at.
    arrivals_seen: u64,
    /// Streams in a row that never called back: the wait for the next one's first callback grows.
    silent_opens: u32,
    /// A silent episode (streams open, no callback): since when, whether its one device reset
    /// was made and when, and whether the user was asked to switch the device off and on.
    silent_since: Option<Instant>,
    reset_at: Option<Instant>,
    reset_done: bool,
    asked_power_cycle: bool,
    /// HV-037: the episode's reset was a port cycle that brought the device back on USB, and
    /// whether Windows' restart after it has been asked for (once per episode).
    cycled: bool,
    restarted: bool,
    /// When Windows was asked to restart the device (port cycle or pnputil) in the last
    /// `RESTART_WINDOW`; kept across silent episodes, so a DB2 that stalls again and again is not
    /// restarted again and again (`restart_gate`).
    restart_log: Vec<Instant>,
    /// The device the last try was for (the chosen one, else the default output), and whether
    /// it was there: one that is there is waited for, and tried more often.
    target: Option<String>,
    present: bool,
    /// HV-038: the device can tell whether its hardware is plugged in, and it is not.
    absent: bool,
    /// The reason shown while waiting ("in use by another program ..."); a new one is shown and
    /// logged at once.
    reason: Option<String>,
    /// How long the last successful open took (wall clock).
    open_took: Duration,
    /// HV-038: when the last open began (Unix time, ms), and whether its first callback was logged.
    open_began_ms: u64,
    first_noted: bool,
    /// HV-072: when the absent device was seen again (Unix time, ms; 0 = not since its last
    /// first callback).
    back_ms: u64,
    /// Engine panics of the running stream's callback that were logged (`EngineSlot::panics`).
    panics_seen: u32,
    /// HV-042: a fresh open has not called back yet; the banner says the device is starting.
    starting: bool,
    /// The watchdog: the stream's callback count when it last moved, and when that was seen.
    beats: u64,
    beat_at: Option<Instant>,
    /// The running stream has been silent past `STALL_AFTER` and that was logged; it is kept open
    /// (HV-032) and its comeback is logged too.
    gap_noted: bool,
    /// The device that was lost, went silent or did not open, while it is brought back (the
    /// banner is up until a stream on it calls back), and since when there has been no sound.
    lost: Option<String>,
    lost_at: Option<Instant>,
    /// Teardowns that did not finish in time: done signal, when given up, device.
    stuck: Vec<(Receiver<()>, Instant, String)>,
    /// HV-023: Windows is restarting the device; nothing is opened until it says how that went.
    reset_pending: Option<Receiver<Result<String, String>>>,
    /// HARVESTA_TEST_DB2_RESET_S: when the forced reset is due.
    test_reset_at: Option<Instant>,
    /// The supervisor thread's COM apartment, for the health log (written with the first open,
    /// once the log runs).
    com_note: Option<String>,
    /// HV-043: the computer and its screen are asked to stay on (`Backend::keep_awake`).
    awake: bool,
    /// HV-046: when the Devices page last asked for a DB2 reset (at most one per `db2::CYCLE_EVERY`).
    asked_reset_at: Option<Instant>,
    /// HV-060: the driver's control panel is open for this device, since then; its stream is
    /// closed and is opened again when the panel has gone.
    panel: Option<(String, Instant)>,
    /// How long to wait for a teardown (`TEARDOWN_WAIT`; shorter in the tests).
    pub teardown_wait: Duration,
    /// HV-034 test: stop the streams on the calling thread (the one that opened them) instead of
    /// a teardown thread, to tell a driver that minds the thread it is let go on.
    #[cfg(test)]
    teardown_here: bool,
    pub status: Arc<Mutex<Status>>,
    pub device: Arc<Mutex<DeviceInfo>>,
    stats: Arc<Stats>,
}

impl<B: Backend + 'static> Supervisor<B> {
    pub fn new(backend: B, rt: RtEngine) -> Self {
        let stats = rt.stats.clone();
        let arrivals_seen = backend.arrivals();
        Supervisor {
            backend,
            rt: Some(Box::new(rt)),
            streams: None,
            slot: None,
            lost_slot: None,
            opened: None,
            flags: Arc::new(StreamFlags::default()),
            main: None,
            phones: None,
            retry_at: None,
            backoff: RETRY_FIRST,
            failures: 0,
            arrivals_seen,
            silent_opens: 0,
            starting: false,
            silent_since: None,
            reset_at: None,
            reset_done: false,
            asked_power_cycle: false,
            cycled: false,
            restarted: false,
            restart_log: Vec::new(),
            target: None,
            present: false,
            absent: false,
            reason: None,
            open_took: Duration::ZERO,
            open_began_ms: 0,
            first_noted: true,
            back_ms: 0,
            panics_seen: 0,
            beats: 0,
            beat_at: None,
            gap_noted: false,
            lost: None,
            lost_at: None,
            stuck: Vec::new(),
            reset_pending: None,
            test_reset_at: test_reset_after().map(|d| Instant::now() + d),
            com_note: None,
            awake: false,
            asked_reset_at: None,
            panel: None,
            teardown_wait: TEARDOWN_WAIT,
            #[cfg(test)]
            teardown_here: false,
            status: Arc::new(Mutex::new(Status::default())),
            device: Arc::new(Mutex::new(DeviceInfo::default())),
            stats,
        }
    }

    /// The user chose (or confirmed) the devices: close what runs, open these. When they do not
    /// open (another program has the card, it is not plugged in), they are never given up: tried
    /// again with the backoff of a lost device until they open or others are chosen.
    pub fn open(&mut self, main: Option<String>, phones: Option<String>) -> Result<Opened, String> {
        if let Some(note) = self.com_note.take() {
            crate::health::event("audio_thread", &note);
        }
        self.end_panel(Instant::now(), "other devices were chosen");
        self.close();
        self.main = main;
        self.phones = phones;
        self.retry_at = None;
        self.backoff = RETRY_FIRST;
        self.failures = 0;
        self.silent_opens = 0;
        self.reason = None;
        let now = Instant::now();
        let r = self.try_open();
        if let Err(e) = &r {
            self.failures = 1;
            let name = self.target_name();
            let reason = self.reason_for(e);
            crate::health::event("open_failed", &format!("{name}: {reason} ({e})"));
            self.lost = Some(name.clone());
            self.lost_at.get_or_insert(now);
            self.retry_at = Some(now + self.backoff);
            self.show_waiting(&name, reason);
        }
        r
    }

    /// Take the engine back and stop the streams. The engine comes first: once the supervisor has
    /// it no callback is inside it, and any later one plays silence. The streams are then stopped
    /// on a thread of their own, waited for up to `teardown_wait`, and left behind when the driver
    /// does not return.
    pub fn close(&mut self) {
        let Some(s) = self.streams.take() else { return };
        if let Ok(mut st) = self.status.lock() {
            st.latency = None;
        }
        if let Some(slot) = self.slot.take() {
            match slot.take(TAKE_WAIT) {
                Some(rt) => self.rt = Some(rt),
                None => {
                    crate::health::event("engine_lost", "the audio callback did not hand the engine back");
                    self.lost_slot = Some(slot);
                }
            }
        }
        self.beat_at = None;
        self.gap_noted = false;
        let name = self.opened.take().map(|o| o.device).unwrap_or_default();
        self.backend.stopping(&s);
        #[cfg(test)]
        if self.teardown_here {
            B::stop(s);
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let spawned = std::thread::Builder::new().name("audio teardown".into()).spawn(move || {
            let _com = com::enter_sta();
            B::stop(s);
            let _ = tx.send(());
        });
        if let Err(e) = spawned {
            // the streams went down with the closure that could not run
            crate::health::event("teardown_failed", &format!("{name}: no thread to stop the stream on ({e})"));
            return;
        }
        match rx.recv_timeout(self.teardown_wait) {
            Ok(()) | Err(RecvTimeoutError::Disconnected) => {}
            Err(RecvTimeoutError::Timeout) => {
                crate::health::event("teardown_stuck", &format!("{name}: the driver did not stop the stream within {} ms; left behind", self.teardown_wait.as_millis()));
                self.stuck.push((rx, Instant::now(), name));
            }
        }
    }

    fn try_open(&mut self) -> Result<Opened, String> {
        // the chosen device when it is there, and only it: one that is there but does not open
        // (busy) is waited for, not swapped for another. When it is not there (unplugged), the
        // default output plays meanwhile.
        let chosen = self.main.clone();
        // HV-034: a chosen device whose hardware is not plugged in is not looked for among the
        // drivers at all: listing ASIO loads the DB2's driver (which keeps a few handles each
        // time), and that was every `ABSENT_POLL` while the mixer was off
        if let Some(n) = chosen.as_deref().filter(|n| self.backend.present(n) == Some(false)) {
            self.target = Some(n.to_string());
            self.absent = true;
            self.present = false;
            self.backend.release_driver();
            return Err("not connected (its USB device is not there)".into());
        }
        let default = if chosen.is_none() { self.backend.default_name() } else { None };
        self.present = match &chosen {
            Some(n) => self.backend.has_device(n),
            None => default.is_some(),
        };
        self.target = chosen.clone().or(default);
        // HV-038: a driver listed without its hardware is not opened at all (an open would
        // leave the DB2's driver set up for the wrong rate, and it then asks for a reset when
        // the mixer comes back)
        let was_absent = self.absent;
        self.absent = self.target.as_deref().is_some_and(|n| self.backend.present(n) == Some(false));
        // HV-072: the moment its hardware is seen again, so the log gives return to sound
        if let Some(n) = self.target.as_deref().filter(|n| was_absent && self.backend.present(n) == Some(true)) {
            self.back_ms = crate::health::unix_ms();
            crate::health::event("db2_present", &format!("{n}: its USB device is back, at Unix time {} ms", self.back_ms));
        }
        if self.absent {
            self.present = false;
            self.backend.release_driver();
            return Err("not connected (its USB device is not there)".into());
        }
        let main = chosen.filter(|_| self.present);
        let phones = self.phones.clone();
        if self.rt.is_none() {
            if let Some(old) = self.lost_slot.take() {
                match old.take(TAKE_WAIT) {
                    Some(rt) => {
                        crate::health::event("engine_recovered", "the engine came back from the callback that held it");
                        self.rt = Some(rt);
                    }
                    None => self.lost_slot = Some(old),
                }
            }
        }
        let Some(rt) = self.rt.as_deref_mut() else { return Err("the engine is not here".into()) };
        // the user interface's latest changes first (the headphone routing decides the streams)
        rt.idle();
        self.flags = Arc::new(StreamFlags::default());
        self.stats.new_stream();
        let slot = EngineSlot::new();
        let t0 = Instant::now();
        let began_ms = crate::health::unix_ms();
        let (s, o) = match self.backend.open(rt, slot.clone(), main.as_deref(), phones.as_deref(), self.flags.clone()) {
            Ok(r) => r,
            Err(e) => {
                self.backend.open_failed();
                return Err(e);
            }
        };
        self.open_took = t0.elapsed();
        self.open_began_ms = began_ms;
        self.first_noted = false;
        self.panics_seen = 0;
        if let Some(rt) = self.rt.take() {
            slot.put(rt);
        }
        self.streams = Some(s);
        self.slot = Some(slot);
        self.opened = Some(o.clone());
        self.beats = 0;
        self.beat_at = None;
        self.gap_noted = false;
        self.reason = None;
        // HV-060: and the latency the driver reports for these buffers (frames and ms, in and out)
        let latency = o.latency.map(|(i, out)| format!("; driver latency in {i} frames ({:.1} ms), out {out} frames ({:.1} ms)", i as f64 * 1000.0 / o.rate as f64, out as f64 * 1000.0 / o.rate as f64)).unwrap_or_else(|| "; driver latency not reported".into());
        crate::health::event("device_opened", &format!("{}: {}, {} output channels, {} Hz (opened in {} ms){latency}; {}", o.host, o.device, o.channels, o.rate, self.open_took.as_millis(), crate::sys::timer_and_priority()));
        if let Ok(mut d) = self.device.lock() {
            d.host = o.host.clone();
            d.channels = o.channels;
        }
        if let Ok(mut st) = self.status.lock() {
            st.channels = o.channels;
            st.latency = o.latency;
        }
        self.set_status(true, o.description.clone(), o.phones_status.clone(), o.device.clone(), None);
        if self.lost.is_none() {
            // HV-042: until the first callback, nobody starts a track into silence
            self.starting = true;
            self.set_banner(Some(starting_text(&o.device)));
        }
        Ok(o)
    }

    /// The device the supervisor is trying to open, by name.
    fn target_name(&self) -> String {
        self.target.clone().unwrap_or_else(|| "a sound output".into())
    }

    /// Why the last try failed, in words.
    fn reason_for(&self, e: &str) -> String {
        if self.absent {
            "disconnected. The sound comes back by itself when it is plugged in and switched on".into()
        } else if self.present {
            reason_text(e)
        } else {
            "not connected".into()
        }
    }

    /// While nothing opens: the status line and the banner say which device is waited for and
    /// why. The status (and its message) changes only with the reason, the banner stays up.
    fn show_waiting(&mut self, name: &str, reason: String) {
        let text = format!("Waiting for {name}: {reason}");
        if self.reason.as_deref() != Some(reason.as_str()) {
            self.set_status(false, text.clone(), String::new(), name.to_string(), Some(format!("{text}.")));
            self.reason = Some(reason);
        }
        let banner = if self.stuck.is_empty() { text } else { format!("{text}. The driver has not let go of the old stream yet; if this lasts, restart Harvesta.") };
        self.set_banner(Some(banner));
    }

    /// A try failed: the next one after the backoff, which grows to `RETRY_PRESENT_MAX` while the
    /// device is there and `RETRY_MAX` while it is not. The health log gets the first three
    /// tries, every new reason and every 20th try, so a long wait does not flood it.
    fn retry_later(&mut self, now: Instant, e: &str) {
        self.failures += 1;
        let name = self.target_name();
        let reason = self.reason_for(e);
        let new = self.reason.as_deref() != Some(reason.as_str());
        if self.failures <= 3 || new || self.failures % 20 == 0 {
            crate::health::event("reopen_failed", &format!("try {}: {name}: {reason} ({e})", self.failures));
        }
        // HV-217: another program holding the device keeps the short wait (its sound is back at most
        // 1.5 s after it lets go); a device that is there but does not open waits longer and longer
        let held = reason.starts_with("in use by another program");
        let cap = if self.absent { ABSENT_POLL } else if self.present && held { RETRY_PRESENT_MAX } else if self.present { present_cap(self.failures) } else { RETRY_MAX };
        self.backoff = (self.backoff * 2).min(cap);
        self.retry_at = Some(now + self.backoff);
        self.show_waiting(&name, reason);
    }

    fn set_status(&self, connected: bool, description: String, phones_status: String, device: String, message: Option<String>) {
        if let Ok(mut s) = self.status.lock() {
            s.connected = connected;
            s.description = description;
            s.phones_status = phones_status;
            if !device.is_empty() || !connected {
                s.device = device.clone();
            }
            s.message = message;
            s.version += 1;
        }
        if let Ok(mut d) = self.device.lock() {
            d.connected = connected;
            if connected {
                d.name = device;
            }
        }
    }

    fn set_banner(&self, banner: Option<String>) {
        if let Ok(mut s) = self.status.lock() {
            if s.banner != banner {
                s.banner = banner;
                s.version += 1;
            }
        }
    }

    /// Is a stream running?
    #[cfg(test)]
    pub fn running(&self) -> bool {
        self.streams.is_some()
    }

    fn device_name(&self) -> String {
        self.opened.as_ref().map(|o| o.device.clone()).unwrap_or_default()
    }

    /// How long a stream that has been calling back may be silent before it is given up.
    fn gap_limit(&self) -> Duration {
        ride_out_override().unwrap_or_else(|| if self.backend.reset_device_possible(&self.device_name()) { RESET_GAP } else { RIDE_OUT })
    }

    /// The watchdog: how long the running stream has been silent, once that is past its limit.
    fn silent_for(&mut self, now: Instant) -> Option<Duration> {
        let (beats, frames) = self.slot.as_ref().map(|s| (s.beats(), s.frames()))?;
        match self.beat_at {
            Some(at) if beats == self.beats => {
                let quiet = now.saturating_duration_since(at);
                let limit = if beats == 0 {
                    (STALL_FIRST * 2u32.saturating_pow(self.silent_opens)).min(STALL_FIRST_MAX)
                } else {
                    let rate = self.opened.as_ref().map_or(48000, |o| o.rate.max(1));
                    let periods = Duration::from_secs_f64(frames as f64 * STALL_PERIODS as f64 / rate as f64);
                    let limit = self.gap_limit().max(periods);
                    if quiet >= STALL_AFTER.max(periods) && !self.gap_noted {
                        let msg = format!("{}: no callback for {} ms after {} callbacks, and no error from the driver; the stream stays open for up to {} s", self.device_name(), quiet.as_millis(), beats, limit.as_secs_f64());
                        crate::health::event("stream_gap", &msg);
                        self.gap_noted = true;
                    }
                    limit
                };
                (quiet >= limit).then_some(quiet)
            }
            _ => {
                if let (true, Some(at)) = (self.gap_noted, self.beat_at) {
                    let msg = format!("{}: callbacks back after {} ms, without a reopen", self.device_name(), now.saturating_duration_since(at).as_millis());
                    crate::health::event("stream_gap", &msg);
                    self.gap_noted = false;
                }
                self.beats = beats;
                self.beat_at = Some(now);
                None
            }
        }
    }

    /// The device is gone or silent: take the engine back, stop the streams, reopen with backoff.
    fn lose(&mut self, now: Instant, kind: &str, why: &str, message: String) {
        let name = self.opened.as_ref().map(|o| o.device.clone()).unwrap_or_default();
        crate::health::event(kind, &format!("{name}: {why}"));
        // a reopened stream that never called back counts as a failed try: the wait grows
        let never = self.slot.as_ref().is_none_or(|s| s.beats() == 0);
        // the sound stopped at the last callback, not when that was noticed (HV-038); a stream
        // that never called back has been silent since it opened (HV-042)
        let last_beat = self.beat_at.filter(|_| !never);
        let opened_at = self.beat_at.filter(|_| never);
        self.starting = false;
        self.close();
        if never {
            // the next open waits twice as long for its first callback (see STALL_FIRST)
            self.silent_opens = self.silent_opens.saturating_add(1);
        } else {
            self.silent_opens = 0;
        }
        if self.lost.is_some() && never {
            self.failures += 1;
            if self.failures <= 3 || self.failures % 20 == 0 {
                crate::health::event("reopen_failed", &format!("try {}: the stream opened but never called back", self.failures));
            }
            self.backoff = (self.backoff * 2).min(RETRY_MAX);
        } else {
            self.backoff = RETRY_FIRST;
            self.failures = 0;
        }
        self.retry_at = Some(now + self.backoff);
        self.lost = Some(name.clone());
        self.lost_at.get_or_insert(last_beat.unwrap_or(now));
        self.reason = None;
        self.set_status(false, "RECONNECTING".into(), String::new(), name.clone(), Some(message));
        self.set_banner(Some(banner_text(&name)));
        if kind == "device_stalled" && never {
            self.silent_episode(now, &name, opened_at);
        }
    }

    /// The stream being looked at has been silent since its episode began this long, past
    /// `RESET_AFTER`, and its device can still be reset: treat it as stalled now.
    fn reset_due(&mut self, now: Instant, name: &str) -> Option<Duration> {
        let since = self.silent_since?;
        let silent = self.slot.as_ref().is_some_and(|s| s.beats() == 0);
        let due = (!self.reset_done && now.saturating_duration_since(since) >= RESET_AFTER) || self.restart_due(now);
        (silent && due && self.backend.reset_device_possible(name)).then(|| now.saturating_duration_since(self.beat_at.unwrap_or(now)))
    }

    /// HV-037: the port cycle brought the device back on USB (`reset_at` is when), its stream was
    /// reopened `RESET_SETTLE` later and has been silent `RESTART_SILENT` since.
    fn restart_due(&self, now: Instant) -> bool {
        self.reset_done && self.cycled && !self.restarted && self.reset_pending.is_none() && self.reset_at.is_some_and(|t| now.saturating_duration_since(t) >= RESET_SETTLE + RESTART_SILENT)
    }

    /// A stream that never called back was given up: one device reset after `RESET_AFTER` of
    /// silence (counted from `opened_at`, when that stream opened), then (still silent
    /// `RESET_GRACE` later) the banner asking for a power cycle.
    fn silent_episode(&mut self, now: Instant, name: &str, opened_at: Option<Instant>) {
        let since = *self.silent_since.get_or_insert(opened_at.unwrap_or(now));
        if !self.reset_done && now.saturating_duration_since(since) >= RESET_AFTER {
            self.reset(now, name, now.saturating_duration_since(since));
        } else if self.restart_due(now) {
            self.restart(now, name);
        } else if self.reset_done && !(self.cycled && !self.restarted) && self.reset_at.is_some_and(|t| now.saturating_duration_since(t) >= RESET_GRACE) {
            self.ask_power_cycle(name);
        }
        if self.asked_power_cycle {
            self.set_banner(Some(POWER_CYCLE_TEXT.into()));
        }
    }

    /// The one device reset of a silent episode, `silent` after the sound stopped (its stream is
    /// closed).
    fn reset(&mut self, now: Instant, name: &str, silent: Duration) {
        if self.backend.present(name) == Some(false) {
            // HV-038: nothing to restart while it is not on USB (pnputil said 1167 in the drill)
            crate::health::event("db2_reset", &format!("{name} is not on USB: no reset, waiting for it"));
            self.absent = true;
            return;
        }
        if !self.stuck.is_empty() {
            // an old stream is still inside the driver: Windows would not restart the device
            if self.backend.reset_device_possible(name) {
                crate::health::event("db2_reset", &format!("cannot reset {name}: an old stream is still stuck in its driver"));
                self.reset_done = true;
                self.reset_at = Some(now);
                self.ask_power_cycle(name);
            }
        } else if !self.restart_gate(now, name, true) {
            // too soon after the last restart (tried again at the next stall), or the cap is hit
        } else if let Some(rx) = self.backend.reset_device(name) {
            self.restart_log.push(now);
            crate::health::event("db2_reset", &format!("asking Windows to restart {name} after {:.1} s without sound (its stream is closed)", silent.as_secs_f64()));
            self.reset_done = true;
            self.reset_at = Some(now);
            self.reset_pending = Some(rx);
            self.retry_at = None;
        }
    }

    /// HV-037: Windows' restart, once, after a port cycle that brought the device back silent
    /// (its stream is closed). Rule 8 holds: the cycle has returned (`reset_pending` is empty).
    fn restart(&mut self, now: Instant, name: &str) {
        self.restarted = true;
        if self.backend.present(name) == Some(false) {
            crate::health::event("db2_reset", &format!("{name} is not on USB: no restart, waiting for it"));
            self.absent = true;
            return;
        }
        if !self.stuck.is_empty() {
            crate::health::event("db2_reset", &format!("cannot restart {name}: an old stream is still stuck in its driver"));
            self.ask_power_cycle(name);
        } else if !self.restart_gate(now, name, false) {
            // the cap is hit: the user is asked
        } else if let Some(rx) = self.backend.restart_device(name) {
            self.restart_log.push(now);
            let back = self.reset_at.map_or(Duration::ZERO, |t| now.saturating_duration_since(t));
            crate::health::event("db2_reset", &format!("the port cycle brought {name} back on USB {:.1} s ago, but it is still silent: asking Windows to restart it (its stream is closed)", back.as_secs_f64()));
            self.reset_at = Some(now);
            self.reset_pending = Some(rx);
            self.retry_at = None;
        }
    }

    /// May the device be restarted now? The first restart of an episode (`spaced`) not within
    /// `db2::CYCLE_EVERY` of the last one (false; the next stall tries again), and none at all
    /// when `RESTART_MAX` were made in `RESTART_WINDOW` (false, and the user is asked to switch it
    /// off and on). The restart that follows a port cycle in the same episode is not spaced.
    fn restart_gate(&mut self, now: Instant, name: &str, spaced: bool) -> bool {
        self.restart_log.retain(|t| now.saturating_duration_since(*t) < RESTART_WINDOW);
        if self.restart_log.len() >= RESTART_MAX {
            crate::health::event("db2_reset", &format!("{name} stalled again: {} restarts in the last {} s already, no more", self.restart_log.len(), RESTART_WINDOW.as_secs()));
            self.reset_done = true;
            self.reset_at.get_or_insert(now);
            self.ask_power_cycle(name);
            return false;
        }
        !(spaced && self.restart_log.last().is_some_and(|t| now.saturating_duration_since(*t) < crate::db2::CYCLE_EVERY))
    }

    fn ask_power_cycle(&mut self, name: &str) {
        if !self.asked_power_cycle {
            self.asked_power_cycle = true;
            crate::health::event("db2_reset", &format!("{name} still silent after the reset: asked to switch it off and on"));
        }
        self.set_banner(Some(POWER_CYCLE_TEXT.into()));
    }

    fn end_silent_episode(&mut self) {
        self.silent_since = None;
        self.reset_at = None;
        self.reset_done = false;
        self.asked_power_cycle = false;
        self.cycled = false;
        self.restarted = false;
    }

    /// HV-046: the Devices page's "Reset the DB2": the reset the watchdog makes, under its rules:
    /// the stream is closed first (no request to the driver while audio plays), never while another
    /// reset or restart is under way or an old stream is stuck in the driver, and at most once per
    /// `db2::CYCLE_EVERY` (the watchdog's own resets count). Says what was done or why not; `step`
    /// reopens after the reset, as after the watchdog's.
    pub fn ask_reset(&mut self, now: Instant) -> Result<String, String> {
        let name = self.opened.as_ref().map(|o| o.device.clone()).or_else(|| self.lost.clone()).or_else(|| self.main.clone()).unwrap_or_default();
        if !crate::db2::is_db2(&name) {
            return Err("the sound card in use is not the mixer".into());
        }
        if !self.backend.reset_device_possible(&name) {
            return Err("the mixer reset is not set up on this computer (run Harvesta's Setup again)".into());
        }
        if self.reset_pending.is_some() {
            return Err("a reset of the mixer is already under way".into());
        }
        if self.panel.is_some() {
            return Err("the driver's control panel is open: close it first".into());
        }
        if !self.stuck.is_empty() {
            return Err("an old stream is still stuck in the mixer's driver: switch the mixer off and on".into());
        }
        let last = [self.asked_reset_at, self.reset_at].into_iter().flatten().max();
        if let Some(t) = last.filter(|t| now.saturating_duration_since(*t) < crate::db2::CYCLE_EVERY) {
            let left = crate::db2::CYCLE_EVERY - now.saturating_duration_since(t);
            return Err(format!("the mixer was reset less than {} s ago: try again in {} s", crate::db2::CYCLE_EVERY.as_secs(), left.as_secs() + 1));
        }
        if self.backend.present(&name) == Some(false) {
            return Err("the mixer is not on USB: switch it on and plug it straight into the laptop, not through a monitor hub or dock (they may not pass it through)".into());
        }
        self.asked_reset_at = Some(now);
        if self.streams.is_some() {
            // the stream is closed before anything is sent to the driver
            self.lose(now, "reset_asked", "a reset was asked for on the Devices page", format!("The sound card \"{name}\" is being reset. Reconnecting…"));
        } else {
            crate::health::event("reset_asked", &format!("{name}: a reset was asked for on the Devices page"));
            self.lost.get_or_insert_with(|| name.clone());
            self.lost_at.get_or_insert(now);
        }
        if !self.stuck.is_empty() {
            return Err("the stream did not stop in time, so the mixer was not reset: switch it off and on".into());
        }
        self.end_silent_episode();
        self.silent_since = Some(now);
        self.reset(now, &name, Duration::ZERO);
        if self.reset_pending.is_some() { Ok(format!("{name} is being reset: the sound is back in a few seconds")) } else { Err("the reset could not be started".into()) }
    }

    /// HV-060: Audio Setup's "Settings": the driver's own control panel (the Xone:DB2's Ploytec
    /// panel), under the DB2 rules: its stream is closed first (nothing is asked of the driver
    /// while audio plays), never while a reset is under way or an old stream is stuck in the
    /// driver. The panel opens on this thread, and `step` opens the stream again once it has gone.
    /// Says what was done or why not.
    pub fn ask_control_panel(&mut self, now: Instant) -> Result<String, String> {
        let name = self.opened.as_ref().map(|o| o.device.clone()).or_else(|| self.lost.clone()).or_else(|| self.target.clone()).or_else(|| self.main.clone()).unwrap_or_default();
        if self.panel.is_some() {
            return Err("the driver's control panel is open already".into());
        }
        if let Some(why) = self.backend.control_panel_missing(&name) {
            return Err(why);
        }
        if self.reset_pending.is_some() {
            return Err("the sound card is being reset: try again in a few seconds".into());
        }
        if !self.stuck.is_empty() {
            return Err("an old stream is still stuck in the driver: switch the sound card off and on".into());
        }
        let was_open = self.streams.is_some();
        if was_open {
            self.close();
            if !self.stuck.is_empty() {
                self.retry_at = Some(now);
                return Err("the stream did not stop in time, so the control panel was not opened".into());
            }
        }
        match self.backend.open_control_panel(&name) {
            Ok(()) => {
                crate::health::event("control_panel", &format!("{name}: the driver's control panel opened{}", if was_open { " (its stream was closed first)" } else { "" }));
                self.panel = Some((name.clone(), now));
                self.retry_at = None;
                self.lost.get_or_insert_with(|| name.clone());
                self.lost_at.get_or_insert(now);
                let text = format!("The sound is off while the control panel of \"{name}\" is open. Close it to play again.");
                self.set_status(false, PANEL_STATUS.into(), String::new(), name.clone(), Some(text.clone()));
                self.reason = None;
                self.set_banner(Some(text));
                Ok(format!("The control panel of {name} is open. The sound comes back when you close it."))
            }
            Err(e) => {
                crate::health::event("control_panel_failed", &format!("{name}: {e}"));
                if was_open {
                    self.lost.get_or_insert_with(|| name.clone());
                    self.lost_at.get_or_insert(now);
                    self.retry_at = Some(now);
                }
                Err(format!("the control panel did not open: {e}"))
            }
        }
    }

    /// The control panel has gone, or other devices were chosen: its driver is let go and the
    /// stream is opened again (by `step`, or by `open` itself).
    fn end_panel(&mut self, now: Instant, why: &str) {
        let Some((name, at)) = self.panel.take() else { return };
        self.backend.close_control_panel();
        crate::health::event("control_panel", &format!("{name}: {why} after {:.1} s; its stream opens again", now.saturating_duration_since(at).as_secs_f64()));
        self.retry_at = Some(now);
        self.backoff = RETRY_FIRST;
        self.failures = 0;
        self.set_banner(Some(starting_text(&name)));
    }

    /// Is the driver's control panel open (HV-060)?
    #[cfg(test)]
    pub fn panel_open(&self) -> bool {
        self.panel.is_some()
    }

    /// Called every few milliseconds by the supervisor thread (by the tests with their own clock).
    pub fn step(&mut self, now: Instant) {
        self.reap();
        // HV-043: no Modern Standby while the sound plays, or while a lost device is brought
        // back (the screen-off timeout may have passed by then)
        let want = self.streams.is_some() || self.lost.is_some() || self.panel.is_some();
        if want != self.awake {
            self.awake = want;
            match self.backend.keep_awake(want) {
                Ok(()) if want => crate::health::event("keep_awake", "on: the screen and the computer stay on while Harvesta plays"),
                Ok(()) => crate::health::event("keep_awake", "off: Windows may turn the screen off again"),
                Err(e) => crate::health::event("keep_awake_failed", &format!("{}: {e}", if want { "on" } else { "off" })),
            }
        }
        let boost = self.flags.boost.swap(0, Relaxed);
        if boost != 0 {
            let got = |bit: u32, yes: &str, no: &str| if boost & bit != 0 { yes.to_string() } else { no.to_string() };
            crate::health::event(
                "callback_thread",
                &format!(
                    "{}: thread {}; {}; {}; {}",
                    self.device_name(),
                    self.flags.boost_thread.load(Relaxed),
                    got(crate::sys::BOOST_MMCSS, "MMCSS Pro Audio", "no MMCSS"),
                    got(crate::sys::BOOST_NO_THROTTLE, "power throttling off", "power throttling unchanged"),
                    got(crate::sys::BOOST_CPUS, "on its chosen processors", "processors unchanged")
                ),
            );
        }
        if self.streams.is_some() {
            let name = self.opened.as_ref().map(|o| o.device.clone()).unwrap_or_default();
            if self.flags.fatal.load(Acquire) {
                let why = ErrorCode::from_u32(self.flags.code.load(Relaxed)).text();
                self.lose(now, "device_lost", why, format!("The sound card \"{name}\" stopped ({why}). Reconnecting…"));
            } else if self.test_reset_at.is_some_and(|t| now >= t) {
                self.test_reset_at = None;
                self.lose(now, "device_stalled", "test: its reset is forced (HARVESTA_TEST_DB2_RESET_S)", format!("The sound card \"{name}\" is being reset (test). Reconnecting…"));
                self.silent_since = now.checked_sub(RESET_AFTER);
                self.silent_episode(now, &name, None);
            } else if self.gap_noted && self.backend.present(&name) == Some(false) {
                // HV-038: silent because it was unplugged or switched off: no reset, no ride-out;
                // wait for it to be back on USB
                let quiet = self.beat_at.map_or(Duration::ZERO, |t| now.saturating_duration_since(t));
                self.lose(now, "device_disconnected", &format!("its USB device is gone ({} ms after the last callback)", quiet.as_millis()), format!("The sound card \"{name}\" was disconnected. Waiting for it…"));
                self.absent = true;
                self.show_waiting(&name, self.reason_for(""));
            } else if let Some(quiet) = self.silent_for(now).or_else(|| self.reset_due(now, &name)) {
                self.stats.stalls.fetch_add(1, Relaxed);
                let mid_set = self.beats > 0;
                let why = if !mid_set {
                    format!("no callback at all in the {} ms since it opened, and no error from the driver", quiet.as_millis())
                } else {
                    format!("no callback for {} ms after {} callbacks, and no error from the driver", quiet.as_millis(), self.beats)
                };
                self.lose(now, "device_stalled", &why, format!("The sound card \"{name}\" is not responding. Reconnecting…"));
                // a device that stopped in mid-set and can be reset is reset at once (RESET_GAP)
                if mid_set && self.backend.reset_device_possible(&name) && !self.reset_done {
                    self.silent_since = now.checked_sub(quiet).or(Some(now));
                    self.reset(now, &name, quiet);
                }
            }
        }
        if let Some(n) = self.slot.as_ref().map(|s| s.panics()).filter(|&n| n != self.panics_seen && self.streams.is_some()) {
            // the callback caught a panic in the engine (it played silence); said on the first and
            // then on each doubling, so a panic in every callback does not flood the log
            if self.panics_seen == 0 || n >= self.panics_seen.saturating_mul(2) {
                crate::health::event("callback_panic", &format!("{}: the engine panicked in {n} callback(s); each played silence", self.device_name()));
                self.panics_seen = n;
            }
        }
        if self.streams.is_some() && !self.first_noted {
            // HV-038: the first callback of this stream, to the millisecond (replug to sound)
            let first = self.stats.first_callback_ms.load(Relaxed);
            if first != 0 {
                self.first_noted = true;
                let name = self.device_name();
                let back = match std::mem::take(&mut self.back_ms) {
                    0 => String::new(),
                    b => format!(", {} ms after its USB device came back", first.saturating_sub(b)),
                };
                crate::health::event("first_callback", &format!("{name}: {} ms after the open began{back}, at Unix time {first} ms", first.saturating_sub(self.open_began_ms)));
            }
        }
        if self.streams.is_some() {
            // sound flows again after a loss (or a first open that had to wait): the banner goes
            if self.lost.is_some() && self.slot.as_ref().is_some_and(|s| s.beats() > 0) {
                self.lost = None;
                let away = self.lost_at.take().map_or(Duration::ZERO, |t| now.saturating_duration_since(t));
                if let Some(o) = self.opened.clone() {
                    crate::health::event(
                        "device_reopened",
                        &format!("{} at {} Hz after {} failed tries, {:.1} s without sound (the open took {} ms)", o.device, o.rate, self.failures, away.as_secs_f64(), self.open_took.as_millis()),
                    );
                    self.set_status(true, o.description.clone(), o.phones_status.clone(), o.device.clone(), Some(format!("Sound is back on \"{}\".", o.device)));
                }
                if let (true, Some(at)) = (self.reset_done, self.reset_at) {
                    crate::health::event("db2_reset", &format!("sound back {:.1} s after the reset", now.saturating_duration_since(at).as_secs_f64()));
                }
                self.failures = 0;
                self.silent_opens = 0;
                self.end_silent_episode();
                self.backoff = RETRY_FIRST;
                self.set_banner(None);
            }
            if self.starting && self.slot.as_ref().is_some_and(|s| s.beats() > 0) {
                // HV-042: the sound has started
                self.starting = false;
                if self.lost.is_none() {
                    self.set_banner(None);
                }
            }
            return;
        }
        // no device: keep taking the user interface's commands
        if let Some(rt) = self.rt.as_mut() {
            rt.idle();
        }
        // HV-060: the driver's control panel is open: its driver stays loaded for it and nothing
        // opens until the panel has gone
        if let Some((_, at)) = &self.panel {
            if now.saturating_duration_since(*at) < PANEL_GRACE || self.backend.control_panel_up() {
                return;
            }
            self.end_panel(now, "the control panel was closed");
        }
        if let Some(rx) = &self.reset_pending {
            let how = match rx.try_recv() {
                // nothing is opened while Windows restarts the device
                Err(TryRecvError::Empty) => return,
                Ok(how) => how,
                Err(TryRecvError::Disconnected) => Err("the reset ended without a word".into()),
            };
            let name = self.lost.clone().unwrap_or_default();
            self.reset_pending = None;
            // the grace for the sound to come back starts now
            self.reset_at = Some(now);
            match how {
                Ok(how) => {
                    crate::health::event("db2_reset", &format!("{name}: {how}"));
                    self.cycled = how.starts_with(crate::db2::CYCLED);
                    self.retry_at = Some(now + RESET_SETTLE);
                }
                Err(e) => {
                    crate::health::event("db2_reset", &format!("{name}: the restart did not happen: {e}"));
                    self.cycled = false;
                    // unplugged meanwhile: it is waited for, not power-cycled (HV-038)
                    if self.backend.present(&name) != Some(false) {
                        self.ask_power_cycle(&name);
                    }
                    self.retry_at = Some(now + RETRY_FIRST);
                }
            }
        }
        // HV-217: a device arrived (or Windows reported a change): a waiting reopen goes at once,
        // starting its backoff afresh
        let arrivals = self.backend.arrivals();
        if arrivals != self.arrivals_seen {
            self.arrivals_seen = arrivals;
            if self.retry_at.is_some_and(|t| t > now) && self.reset_pending.is_none() {
                self.retry_at = Some(now);
                self.backoff = RETRY_FIRST;
                self.failures = 0;
            }
        }
        if self.retry_at.is_some_and(|t| now >= t) {
            match self.try_open() {
                // the banner stays until the new stream calls back (failures and backoff too: a
                // stream that never starts counts as another failed try)
                Ok(_) => self.retry_at = None,
                Err(e) => self.retry_later(now, &e),
            }
        }
    }

    /// Teardowns left behind that have finished after all.
    fn reap(&mut self) {
        self.stuck.retain(|(rx, at, name)| match rx.try_recv() {
            Err(TryRecvError::Empty) => true,
            Ok(()) | Err(TryRecvError::Disconnected) => {
                crate::health::event("teardown_finished", &format!("{name}: the old stream stopped {:.1} s after it was left behind", at.elapsed().as_secs_f32()));
                false
            }
        });
    }

    /// A reopen is waiting for its time.
    #[cfg(test)]
    pub fn retrying(&self) -> bool {
        self.retry_at.is_some()
    }
}

/// The real sound system.
#[derive(Default)]
pub struct CpalBackend {
    /// HV-060: the driver loaded for its control panel (`open_control_panel`).
    panel: Option<PanelHold>,
    /// HV-034: the ASIO driver of the last good open, kept loaded for the next.
    keep: DriverKeep<AsioHold>,
    /// HV-034: a kept driver let go while the ASIO turn was not to be had (a stream still being
    /// stopped): it goes at the next turn, before anything is loaded.
    let_go: Option<AsioHold>,
}

impl CpalBackend {
    /// HV-034: the kept ASIO driver goes (its ASIOStop, ASIODisposeBuffers and ASIOExit; no
    /// stream of it is open then), under the ASIO turn; never waits on a stuck driver.
    fn release_kept(&mut self) {
        let Some(hold) = self.keep.release() else { return };
        crate::health::event("asio_driver", "the driver kept loaded since the last open is let go; the next open loads it afresh");
        match asio_turn(ASIO) {
            Some(_g) => drop(hold),
            None => self.let_go = Some(hold),
        }
    }
}

/// HV-060: an ASIO listing stopped at the device whose control panel is open: cpal keeps the
/// driver of the device it handed out last loaded until the listing goes, so the driver (and
/// its panel) stays while this lives, and dropping it is the driver's ASIOExit. Also the
/// windows this program had before the panel was asked for (`control_panel_up`).
struct PanelHold {
    _listing: cpal::OutputDevices<cpal::Devices>,
    before: Vec<isize>,
}

// SAFETY: made, read and dropped only on the audio supervisor thread (the backend lives there;
// it is moved there before any panel is opened), the COM apartment the driver was loaded in.
unsafe impl Send for PanelHold {}

/// HV-060: the ASIO SDK calls in native/hv_asio.cpp (built with the `asio` feature).
#[cfg(feature = "asio")]
mod asio_sdk {
    use std::os::raw::c_long;
    unsafe extern "C" {
        pub fn hv_asio_latencies(input: *mut c_long, output: *mut c_long) -> c_long;
        pub fn hv_asio_control_panel() -> c_long;
    }
    /// ASE_OK, and ASE_SUCCESS (the SDK's "yes" to its future calls).
    pub fn ok(e: c_long) -> bool {
        e == 0 || e == 0x3f48_47a0
    }
}

/// HV-060: the input and output latency (frames) the loaded ASIO driver reports for the buffers
/// just made: ASIOGetLatencies, the call cpal itself makes while it builds the stream, asked on
/// the same thread under the ASIO turn.
#[cfg(feature = "asio")]
fn asio_latencies() -> Option<(u32, u32)> {
    let (mut i, mut o) = (0, 0);
    // SAFETY: the SDK writes the two numbers it is given; with no driver loaded it says so.
    let e = unsafe { asio_sdk::hv_asio_latencies(&mut i, &mut o) };
    (asio_sdk::ok(e) && (i > 0 || o > 0)).then(|| (i.max(0) as u32, o.max(0) as u32))
}

#[cfg(not(feature = "asio"))]
fn asio_latencies() -> Option<(u32, u32)> {
    None
}

/// HV-060: the visible top-level windows of this program (the driver's control panel is one when
/// the driver puts it up in this process, on any thread).
#[cfg(windows)]
fn visible_windows() -> Vec<isize> {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn EnumWindows(each: unsafe extern "system" fn(isize, isize) -> i32, param: isize) -> i32;
        fn GetWindowThreadProcessId(window: isize, process: *mut u32) -> u32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcessId() -> u32;
    }
    unsafe extern "system" fn each(window: isize, param: isize) -> i32 {
        // SAFETY: `param` is the (process, list) below, alive for the whole EnumWindows call
        let found = unsafe { &mut *(param as *mut (u32, Vec<isize>)) };
        let mut pid = 0u32;
        // SAFETY: both calls only read the window handle Windows passed in
        if unsafe { GetWindowThreadProcessId(window, &mut pid) } != 0 && pid == found.0 && unsafe { crate::win_ffi::is_window_visible(window) } != 0 {
            found.1.push(window);
        }
        1
    }
    // SAFETY: GetCurrentProcessId has no arguments; EnumWindows calls `each` with our pointer
    let mut found = (unsafe { GetCurrentProcessId() }, Vec::new());
    unsafe { EnumWindows(each, &mut found as *mut (u32, Vec<isize>) as isize) };
    found.1
}

#[cfg(not(windows))]
fn visible_windows() -> Vec<isize> {
    Vec::new()
}

pub struct CpalStreams {
    main: Option<cpal::Stream>,
    phones: Option<cpal::Stream>,
    /// HV-031: the Mix Recorder's External Input on the main stream's ASIO driver (recorder.rs).
    capture: Option<cpal::Stream>,
    /// The main stream runs on an ASIO driver.
    asio: bool,
    /// Counted open until the streams have stopped (dropped after them): the device watcher asks
    /// no device for its formats meanwhile.
    _mark: StreamMark,
    /// HV-034: the number the main stream's callback threads were boosted under
    /// (`sys::boost_audio_thread`); their MMCSS registrations go once it has stopped.
    boost_id: u64,
    /// HV-034: the main stream's engine slot, whose callbacks it counts (`beats`).
    slot: Arc<EngineSlot>,
}

/// HV-034: how long an ASIO stream being stopped waits for its last silent buffers.
const SILENCE_WAIT: Duration = Duration::from_millis(200);

/// HV-034: each opened main stream's number for `sys::boost_audio_thread`.
static BOOST_IDS: AtomicU64 = AtomicU64::new(0);

impl Drop for CpalStreams {
    fn drop(&mut self) {
        // the headphone device first (the system's own driver), then the main stream: dropping
        // a cpal stream stops it. HV-034: an ASIO driver kept loaded for the next open
        // (`DriverKeep`) runs on without a callback until then, playing its two buffers over and
        // over: the supervisor has taken the engine back, so the callbacks fill them with silence
        // now, and the stream lets go once two more have come (or the driver has stopped calling)
        drop(self.phones.take());
        if self.asio {
            let from = self.slot.beats();
            let t0 = Instant::now();
            while self.slot.beats() < from + 2 && t0.elapsed() < SILENCE_WAIT {
                std::thread::sleep(Duration::from_millis(1));
            }
        }
        // after a device listing that began before (new ones wait for ASIO_CLOSING to clear)
        let _g = self.asio.then(|| ASIO_LOCK.lock().unwrap_or_else(|e| e.into_inner()));
        // the input only takes its callback away; the driver stops with the main stream
        drop(self.capture.take());
        drop(self.main.take());
        // HV-034: no callback of this stream runs now; an ASIO driver may have ended its thread
        // without the thread's own exit code (TerminateThread), so its MMCSS handle goes here
        crate::sys::release_audio_threads(self.boost_id);
        if self.asio {
            ASIO_OPEN.store(false, Relaxed);
            ASIO_CLOSING.store(false, Release);
        }
    }
}

impl Backend for CpalBackend {
    type Streams = CpalStreams;

    fn keep_awake(&mut self, on: bool) -> Result<(), String> {
        crate::sys::keep_awake(on)
    }

    fn control_panel_missing(&self, _name: &str) -> Option<String> {
        (driver() != ASIO).then(|| "only an ASIO driver has a control panel of its own (a WASAPI device is set up in Windows' Sound settings)".into())
    }

    #[cfg(feature = "asio")]
    fn open_control_panel(&mut self, name: &str) -> Result<(), String> {
        self.close_control_panel();
        // HV-034: the panel's driver is loaded afresh, as before
        self.release_kept();
        let Some(_g) = asio_turn(ASIO) else { return Err("the ASIO driver has not let go of the last stream yet".into()) };
        drop(self.let_go.take());
        let host = host_named(ASIO);
        // the one instance, with no stream (HV-063): the listing stops at the device, whose
        // driver it keeps loaded
        let (listing, _dev) = asio_device(&host, name, &asio_names())?;
        let before = visible_windows();
        // SAFETY: the SDK calls the driver it has loaded (the listing's, on this thread)
        let e = unsafe { asio_sdk::hv_asio_control_panel() };
        if !asio_sdk::ok(e) {
            return Err(format!("the driver has no control panel (ASIO error {e})"));
        }
        // nobody lists or opens ASIO until the panel has gone (asio_turn), and the device
        // watcher keeps its last list
        ASIO_OPEN.store(true, Relaxed);
        ASIO_PANEL.store(true, Release);
        self.panel = Some(PanelHold { _listing: listing, before });
        Ok(())
    }

    #[cfg(not(feature = "asio"))]
    fn open_control_panel(&mut self, _name: &str) -> Result<(), String> {
        Err("this build has no ASIO".into())
    }

    fn control_panel_up(&self) -> bool {
        self.panel.as_ref().is_some_and(|p| visible_windows().iter().any(|w| !p.before.contains(w)))
    }

    fn close_control_panel(&mut self) {
        if let Some(p) = self.panel.take() {
            let _g = ASIO_LOCK.lock().unwrap_or_else(|e| e.into_inner());
            // the driver's ASIOExit, on the thread that loaded it
            drop(p);
            ASIO_OPEN.store(false, Relaxed);
            ASIO_PANEL.store(false, Release);
        }
    }

    fn has_device(&self, name: &str) -> bool {
        has_device_on(&driver(), name)
    }

    fn default_name(&self) -> Option<String> {
        default_name_on(&driver())
    }

    fn open(&mut self, rt: &mut RtEngine, slot: Arc<EngineSlot>, main: Option<&str>, phones: Option<&str>, flags: Arc<StreamFlags>) -> Result<(CpalStreams, Opened), String> {
        // the device watcher asks no device for its formats from here until the streams stop
        // (or the open fails)
        let mark = StreamMark::new();
        // the chosen driver (ASIO, WASAPI ...); an ASIO open waits for a device listing to end
        let host_name = driver();
        let Some(_g) = asio_turn(&host_name) else { return Err("the ASIO driver has not let go of the last stream yet".into()) };
        let host = host_named(&host_name);
        // HV-034: a driver let go while a stream was still stopping goes now, before any load
        drop(self.let_go.take());
        // HV-063: an ASIO driver is loaded here and nowhere else (`asio_device`); HV-034: and kept
        // loaded after a good open, so the next open of the same device, rate and buffer uses the
        // same instance (asio-sys hands a loaded driver out again by name) instead of loading it
        // again. The listing up to the device keeps it loaded.
        let mut asio_hold = None;
        let dev = if host_name == ASIO {
            let names = asio_names();
            let Some(target) = asio_target(&names, main) else {
                drop(self.keep.release());
                return Err(format!("no {host_name} sound output found"));
            };
            let key = KeepKey { name: target.clone(), rate: preferred_rate(), buffer: preferred_buffer() };
            let hold = match self.keep.take_for(&key) {
                Some(h) => {
                    crate::health::event("asio_driver", &format!("{target}: the driver loaded at the last open is used again"));
                    h
                }
                None => {
                    let (listing, dev) = asio_device(&host, &target, &names)?;
                    AsioHold { _listing: listing, dev }
                }
            };
            let dev = hold.dev.clone();
            asio_hold = Some((key, hold));
            dev
        } else {
            // another sound system was chosen: the kept ASIO driver goes
            drop(self.keep.release());
            let Some(dev) = find_device(&host, main) else { return Err(format!("no {host_name} sound output found")) };
            dev
        };
        let device = dev.description().map(|d| d.name().to_string()).unwrap_or_else(|_| "sound output".into());
        let mut supported = dev.default_output_config().map_err(err_text)?;
        // the Sample Rate chosen in Audio Setup, when the device offers it in the same format
        let want = preferred_rate();
        if want > 0 && want != supported.sample_rate() {
            if let Ok(ranges) = dev.supported_output_configs() {
                let ch = supported.channels();
                let fm = supported.sample_format();
                if let Some(r) = ranges
                    .filter(|r| r.channels() == ch && r.sample_format() == fm)
                    .find(|r| r.min_sample_rate() <= want && want <= r.max_sample_rate())
                {
                    supported = r.with_sample_rate(want);
                }
            }
        }
        if let Some(e) = db2_absent_by_rate(&device, &host_name, supported.sample_rate(), want) {
            return Err(e);
        }
        let fmt = supported.sample_format();
        let mut config: cpal::StreamConfig = supported.config();
        // Latency: the chosen buffer size when the driver lets it be set (an ASIO driver with a
        // fixed buffer, like the Xone:DB2's 512 frames, keeps its own)
        let want_buf = preferred_buffer();
        if let cpal::SupportedBufferSize::Range { min, max } = supported.buffer_size() {
            if want_buf > 0 && min < max && (*min..=*max).contains(&want_buf) {
                config.buffer_size = cpal::BufferSize::Fixed(want_buf);
            }
        }
        let channels = config.channels as usize;
        let rate = config.sample_rate;
        // HV-063: what the driver said at this open (cpal read it at the load; nothing more is
        // asked of it), kept once the stream plays: the listing loads no driver to learn it
        let caps = (host_name == ASIO).then(|| AsioCaps {
            outputs: supported.channels(),
            inputs: dev.default_input_config().map(|c| c.channels()).unwrap_or(0),
            rate,
            rates: dev.supported_output_configs().map(|r| rates_of(&r.collect::<Vec<_>>())).unwrap_or_default(),
            format: supported.sample_format().to_string(),
            buffer: match supported.buffer_size() {
                cpal::SupportedBufferSize::Range { min, max } => Some((*min, *max)),
                _ => None,
            },
        });
        // no stream runs: the engine is ours here, allocating is fine
        rt.set_rate(rate as f32);
        rt.engine.cue_ring = None;
        rt.engine.ext_ring = None;
        let routing = rt.engine.routing;
        let stats = rt.stats.clone();

        // headphones on another device
        let mut phones_stream = None;
        let mut phones_status = match routing {
            Routing::Off => "off".to_string(),
            Routing::Outputs34 if channels >= 4 => "outputs 3-4".to_string(),
            Routing::Outputs34 => "this sound card has only 2 outputs".to_string(),
            Routing::Split => "split (left main, right headphones)".to_string(),
            Routing::Device => String::new(),
        };
        if routing == Routing::Device {
            match open_phones(phones, rate) {
                Ok((pdev, pfmt, pcfg)) => {
                    // half a second of room; the callback keeps the latency at a quarter second
                    let (tx, mut q) = rtrb::RingBuffer::<f32>::new(rate as usize);
                    let pch = (pcfg.channels as usize).max(1);
                    let max = rate as usize / 4 * 2;
                    let fill = move |buf: &mut [f32]| {
                        let n = q.slots();
                        if n > max {
                            if let Ok(c) = q.read_chunk(n - max) {
                                c.commit_all();
                            }
                        }
                        for f in buf.chunks_mut(pch) {
                            let l = q.pop().unwrap_or(0.0);
                            let r = q.pop().unwrap_or(0.0);
                            f[0] = l;
                            if f.len() > 1 {
                                f[1] = r;
                            }
                            for x in f.iter_mut().skip(2) {
                                *x = 0.0;
                            }
                        }
                    };
                    let s = build_any(&pdev, pfmt, pcfg, fill, error_handler(stats.clone(), flags.clone()))
                        .and_then(|s| s.play().map(|_| s).map_err(err_text));
                    match s {
                        Ok(s) => {
                            rt.engine.cue_ring = Some(tx);
                            phones_stream = Some(s);
                            phones_status = format!("on {}", phones.unwrap_or("default device"));
                        }
                        Err(e) => phones_status = format!("headphones failed: {e}"),
                    }
                }
                Err(e) => phones_status = e,
            }
        }

        // HV-031: Mix Recorder > Source External takes an input pair of this ASIO driver. Opened
        // before the output: cpal then makes the driver's buffers again for input and output
        // together while nothing plays yet (opened after, it would stop a running output). A
        // failure leaves the output as it would be without it.
        let capture = match crate::recorder::capture_input() {
            Some(first) if host_name == ASIO => Some(open_capture(&dev, first, rate, config.buffer_size).map(|(s, lr_rx)| {
                // HV-079: the Loop Recorder's External source reads this ring (the engine is
                // still ours here, no stream runs)
                rt.engine.ext_ring = Some(lr_rx);
                s
            })),
            Some(_) => Some(Err(format!("External Input needs the ASIO driver (the driver is {host_name})"))),
            None => None,
        };

        // the callback borrows the engine from the slot each time (silence while it is not there)
        let epoch = Instant::now();
        let st = stats.clone();
        let fl = flags.clone();
        let mut boosted = None;
        let counted = slot.clone();
        let boost_id = BOOST_IDS.fetch_add(1, Relaxed) + 1;
        let fill = move |buf: &mut [f32]| {
            let thread = crate::sys::current_thread_id();
            if boosted != Some(thread) {
                // the driver's thread, once, and again if it calls back on a new one (the ASIO
                // driver starts one for each start and each reopen of its own): kept on the fast
                // cores (sys::boost_audio_thread)
                boosted = Some(thread);
                fl.boost_thread.store(thread, Relaxed);
                fl.boost.store(crate::sys::boost_audio_thread(boost_id) | BOOST_TRIED, Relaxed);
            }
            let t0 = Instant::now();
            let cpu0 = crate::sys::current_processor();
            let cycles0 = crate::sys::thread_cycles();
            let rendered = slot.render(buf, channels);
            let busy = t0.elapsed();
            let cycles1 = crate::sys::thread_cycles();
            let cpu1 = crate::sys::current_processor();
            let frames = buf.len() / channels.max(1);
            if rendered {
                note_load(busy, frames, rate);
            }
            st.callback(frames, rate, t0.duration_since(epoch).as_nanos() as u64, busy.as_nanos() as u64, [cpu0, cpu1], [cycles0, cycles1]);
        };
        // HV-060: the latency the driver reports for these buffers, read once they exist and
        // before the stream plays (the SDK's order; nothing then calls the running driver)
        let mut latency = None;
        let started = build_any(&dev, fmt, config, fill, error_handler(stats, flags)).and_then(|s| {
            if host_name == ASIO {
                latency = asio_latencies();
            }
            s.play().map(|_| s).map_err(err_text)
        });
        match started {
            Ok(main) => {
                let asio = host_name == ASIO;
                if asio {
                    ASIO_OPEN.store(true, Release);
                }
                let capture = capture.map(|c| c.and_then(|s| s.play().map(|_| s).map_err(err_text)));
                if let Some(c) = &capture {
                    let s = match c {
                        Ok(_) => format!("inputs {} of {device}", crate::outputs::pair_name(crate::outputs::pair(crate::recorder::capture_input().unwrap_or(0) as u8))),
                        Err(e) => format!("External Input could not be opened: {e}"),
                    };
                    crate::health::event("rec_input", &s);
                    crate::recorder::set_capture_status(s);
                }
                if capture.is_none() {
                    crate::recorder::set_capture_status(String::new());
                }
                let capture = capture.and_then(|c| c.ok());
                // HV-034: the driver stays loaded for the next open
                if let Some((key, hold)) = asio_hold.take() {
                    self.keep.keep(key, hold);
                }
                if let Some(c) = caps {
                    remember_asio_caps(&device, c);
                }
                Ok((
                    CpalStreams { main: Some(main), phones: phones_stream, capture, asio, _mark: mark, boost_id, slot: counted },
                    Opened {
                        description: format!("{:.1} kHz", rate as f32 / 1000.0),
                        phones_status,
                        device,
                        rate,
                        host: host_name.clone(),
                        channels: channels as u16,
                        latency,
                    },
                ))
            }
            Err(e) => {
                drop(phones_stream);
                // the stream that did not start may have called back already
                crate::sys::release_audio_threads(boost_id);
                Err(e)
            }
        }
    }

    /// HV-034: after a failed open the driver is loaded afresh (it already went with the open's
    /// own hold; this lets go of one kept from before, if any is left).
    fn open_failed(&mut self) {
        self.release_kept();
    }

    fn release_driver(&mut self) {
        self.release_kept();
    }

    fn stopping(&mut self, s: &CpalStreams) {
        if s.asio {
            ASIO_CLOSING.store(true, Release);
        }
    }

    fn stop(s: CpalStreams) {
        drop(s);
    }

    /// Only the Xone:DB2, and only when Setup installed its reset task (asked once per run).
    fn reset_device_possible(&self, name: &str) -> bool {
        static INSTALLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        let db2 = crate::db2::is_db2(name);
        #[cfg(windows)]
        let installed = || *INSTALLED.get_or_init(crate::install::db2_reset_installed);
        #[cfg(not(windows))]
        let installed = || *INSTALLED.get_or_init(|| false);
        db2 && installed()
    }

    fn reset_device(&mut self, name: &str) -> Option<Receiver<Result<String, String>>> {
        if !self.reset_device_possible(name) {
            return None;
        }
        // HV-034/037: no driver of this program has the device open while its port is cycled
        self.release_kept();
        #[cfg(windows)]
        {
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::Builder::new()
                .name("db2 reset".into())
                .spawn(move || {
                    // HV-037 (the default; HARVESTA_DB2_PORT_CYCLE=0 is off): a cycle of the USB port first,
                    // Windows' restart when the DB2 is not back within about 4 s
                    let cycle = crate::db2::port_cycle_enabled().then_some(crate::db2::cycle_port);
                    let said = crate::db2::reset_ladder(cycle, crate::install::reset_db2);
                    let _ = tx.send(said);
                })
                .ok()?;
            Some(rx)
        }
        #[cfg(not(windows))]
        None
    }

    fn restart_device(&mut self, name: &str) -> Option<Receiver<Result<String, String>>> {
        if !self.reset_device_possible(name) {
            return None;
        }
        // HV-034/037: nor while Windows restarts it
        self.release_kept();
        #[cfg(windows)]
        {
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::Builder::new()
                .name("db2 restart".into())
                .spawn(move || {
                    let _ = tx.send(crate::install::reset_db2());
                })
                .ok()?;
            Some(rx)
        }
        #[cfg(not(windows))]
        None
    }

    fn present(&self, name: &str) -> Option<bool> {
        if crate::db2::is_db2(name) { crate::db2::present() } else { None }
    }
    fn arrivals(&self) -> u64 {
        ARRIVALS.load(Acquire)
    }
}

/// HV-038: the Xone:DB2's ASIO driver without its mixer offers only 44100 Hz (no clock) and would
/// open there and never call back; a DB2 that is there runs at the rate chosen in Audio Setup
/// (`want`, 0 = none), else 48000. The error that makes the open count as "not connected", or None.
fn db2_absent_by_rate(device: &str, host: &str, rate: u32, want: u32) -> Option<String> {
    let expect = if want > 0 { want } else { 48000 };
    (crate::db2::is_db2(device) && host.eq_ignore_ascii_case("asio") && rate != expect).then(|| format!("not connected: its driver offers only {rate} Hz, so the mixer is not on USB"))
}

/// What the supervisor thread is asked to do.
enum Req {
    Open { main: Option<String>, phones: Option<String>, reply: Sender<Result<Opened, String>> },
    /// HV-046: the Devices page asks for a DB2 reset (`Supervisor::ask_reset`).
    ResetDb2 { reply: Sender<Result<String, String>> },
    /// HV-060: Audio Setup's Settings button (`Supervisor::ask_control_panel`).
    ControlPanel { reply: Sender<Result<String, String>> },
    Stop,
}

/// The user interface's handle on the sound system (the supervisor thread and its streams).
pub struct AudioSystem {
    tx: Sender<Req>,
    pub status: Arc<Mutex<Status>>,
    pub device: Arc<Mutex<DeviceInfo>>,
    pub stats: Arc<Stats>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl AudioSystem {
    /// Start the supervisor thread with the engine; no device is opened yet.
    pub fn start(rt: RtEngine) -> AudioSystem {
        Self::start_with(CpalBackend::default(), rt)
    }

    /// The same on any sound system (the tests run it on a fake one).
    ///
    /// Every stream is opened, reopened and given up on this one thread, "audio supervisor",
    /// which enters COM as a single-threaded apartment before anything else (see `com`): the
    /// apartment is known, and no other code on the thread can set it differently. Teardowns run
    /// on threads of their own (a stuck driver must not hold the supervisor), entered the same way.
    pub fn start_with<B: Backend + Send + 'static>(backend: B, rt: RtEngine) -> AudioSystem {
        let stats = rt.stats.clone();
        let mut sup = Supervisor::new(backend, rt);
        let (status, device) = (sup.status.clone(), sup.device.clone());
        let (tx, rx) = std::sync::mpsc::channel::<Req>();
        let thread = std::thread::Builder::new()
            .name("audio supervisor".into())
            .spawn(move || {
                let com = com::enter_sta();
                sup.com_note = Some(format!("{}; every stream opens on this thread", com.describe()));
                loop {
                    com::pump();
                    match rx.recv_timeout(STEP_EVERY) {
                        Ok(Req::Open { main, phones, reply }) => {
                            let _ = reply.send(sup.open(main, phones));
                        }
                        Ok(Req::ResetDb2 { reply }) => {
                            let _ = reply.send(sup.ask_reset(Instant::now()));
                        }
                        Ok(Req::ControlPanel { reply }) => {
                            let _ = reply.send(sup.ask_control_panel(Instant::now()));
                        }
                        Ok(Req::Stop) | Err(RecvTimeoutError::Disconnected) => break,
                        Err(RecvTimeoutError::Timeout) => {}
                    }
                    sup.step(Instant::now());
                }
                // the app is closing: stop the sound card before the process ends, so the driver
                // (ASIOStop, ASIODisposeBuffers, ASIOExit) is left ready for the next start
                let name = sup.opened.as_ref().map(|o| o.device.clone());
                let t = Instant::now();
                sup.end_panel(t, "the app is closing");
                sup.close();
                // HV-034: and the driver kept loaded between reopens (its ASIOExit)
                sup.backend.release_driver();
                if let Some(name) = name {
                    crate::health::event("audio_stopped", &format!("{name}: closed in {} ms as the app closes; {}", t.elapsed().as_millis(), crate::sys::timer_and_priority()));
                }
                drop(com);
            })
            .expect("could not start the audio supervisor");
        AudioSystem { tx, status, device, stats, thread: Some(thread) }
    }

    /// Open (or reopen) the main output and the headphone device. Waits for the result.
    pub fn open(&self, main: Option<&str>, phones: Option<&str>) -> Result<AudioOut, String> {
        let (reply, rx) = std::sync::mpsc::channel();
        self.tx
            .send(Req::Open { main: main.map(String::from), phones: phones.map(String::from), reply })
            .map_err(|_| "the audio supervisor stopped".to_string())?;
        let o = rx.recv_timeout(Duration::from_secs(15)).map_err(|_| "the sound card did not answer".to_string())??;
        Ok(AudioOut { description: o.description, phones_status: o.phones_status })
    }
}

impl AudioSystem {
    /// HV-046: ask the supervisor thread for a DB2 reset under its rules (`Supervisor::ask_reset`).
    /// Returns at once; the answer comes on the channel (within about 2 s: the stream is closed
    /// first).
    pub fn request_db2_reset(&self) -> Receiver<Result<String, String>> {
        let (reply, rx) = std::sync::mpsc::channel();
        if let Err(std::sync::mpsc::SendError(Req::ResetDb2 { reply })) = self.tx.send(Req::ResetDb2 { reply }) {
            let _ = reply.send(Err("the audio supervisor stopped".into()));
        }
        rx
    }

    /// HV-060: ask the supervisor thread to open the driver's control panel
    /// (`Supervisor::ask_control_panel`). Returns at once; the answer comes on the channel.
    pub fn request_control_panel(&self) -> Receiver<Result<String, String>> {
        let (reply, rx) = std::sync::mpsc::channel();
        if let Err(std::sync::mpsc::SendError(Req::ControlPanel { reply })) = self.tx.send(Req::ControlPanel { reply }) {
            let _ = reply.send(Err("the audio supervisor stopped".into()));
        }
        rx
    }
}

impl AudioSystem {
    /// Stop and close the sound card and end the supervisor; waits for it. Called when the app
    /// is asked to close, so the driver is closed before the process ends (HV-023); later calls
    /// do nothing.
    pub fn shutdown(&mut self) {
        if let Some(t) = self.thread.take() {
            let _ = self.tx.send(Req::Stop);
            let _ = t.join();
        }
    }
}

impl Drop for AudioSystem {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Engine;
    /// The health log's events since the last call, without HV-043's keep_awake lines (their own
    /// test reads them with `health::take_events`).
    fn take_events() -> Vec<(String, String)> {
        crate::health::take_events().into_iter().filter(|(k, _)| k != "keep_awake").collect()
    }
    use crate::rt::{self, tests::clicks};

    /// A sound system of named devices that can be pulled out; its "stream" is the engine in its
    /// slot, called back by the test.
    #[derive(Default)]
    struct World {
        devices: Vec<String>,
        /// Opens that fail before one works.
        fail: u32,
        /// Opens that fail as if no device were there (and `has_device` says so): the mixer is off.
        off_for: u32,
        /// Opens that work but whose stream never calls back (the DB2 after a power cycle).
        dead: u32,
        /// The streams opened now block in their teardown until the test lets go (a wedged driver).
        hang: bool,
        hung: Vec<Sender<()>>,
        opened: Vec<String>,
        /// Another program holds this device for itself (Traktor in WASAPI exclusive mode): it is
        /// listed, and opening it fails as WASAPI does.
        busy: Option<String>,
        /// The streams call back by themselves, every 5 ms on a thread of their own (for the
        /// tests on the real supervisor thread).
        autoplay: bool,
        /// Every call of `open`.
        tries: u32,
        /// The device can be reset (HV-023), how often it was, and whether a reset brings it back.
        resettable: bool,
        resets: u32,
        reset_fixes: bool,
        /// Windows refuses the restart (3010), or takes until the test answers `reset_reply`.
        reset_refused: bool,
        reset_slow: bool,
        reset_reply: Option<Sender<Result<String, String>>>,
        /// HV-037: the reset is a port cycle (the device is back on USB, `reset_fixes` says whether
        /// its sound is), and Windows' restart after it: how often, and whether that fixes it.
        cycle: bool,
        restarts: u32,
        restart_fixes: bool,
        /// HV-038: whether its hardware is on USB, for a device that can tell (None: it cannot).
        plugged: Option<bool>,
        /// HV-043: whether the computer is asked to stay on, and every change of that.
        awake: bool,
        awake_changes: Vec<bool>,
        /// HV-060: the latency the driver reports (frames in, out).
        latency: Option<(u32, u32)>,
        /// HV-034: how often the devices were looked for (`has_device`: a listing of the drivers).
        listed: u32,
        /// HV-060: the device has a driver control panel; it is on the screen; how often it was
        /// opened and let go.
        panel_ok: bool,
        panel_up: bool,
        panels: u32,
        panel_closes: u32,
        /// HV-034: how often the backend was told an open failed, and to let go of its driver.
        open_fails: u32,
        releases: u32,
        /// HV-217: the device watcher's arrival count.
        arrivals: u64,
    }
    struct Fake(Arc<Mutex<World>>);
    struct FakeStreams {
        slot: Arc<EngineSlot>,
        flags: Arc<StreamFlags>,
        /// The device calls back (`render` below).
        alive: bool,
        hang: Option<Receiver<()>>,
        player: Option<(Arc<AtomicBool>, std::thread::JoinHandle<()>)>,
    }
    /// What WASAPI says to an open of a device another program has in exclusive mode (from the
    /// health log of P2.G2).
    const IN_USE: &str = "Failed to initialize audio client: OS Error -2004287478 (FormatMessageW() returned error 317) (os error -2004287478)";
    impl Backend for Fake {
        type Streams = FakeStreams;
        fn reset_device_possible(&self, _name: &str) -> bool {
            self.0.lock().unwrap().resettable
        }
        fn reset_device(&mut self, name: &str) -> Option<Receiver<Result<String, String>>> {
            if !self.reset_device_possible(name) {
                return None;
            }
            let mut w = self.0.lock().unwrap();
            w.resets += 1;
            let (tx, rx) = std::sync::mpsc::channel();
            if w.reset_refused {
                let _ = tx.send(Err("Windows put the restart off until a reboot".into()));
            } else if w.reset_slow {
                w.reset_reply = Some(tx);
            } else {
                if w.reset_fixes {
                    w.dead = 0;
                }
                let how = if w.cycle { format!("{}: the call took 0.1 s, gone after 0.2 s, on USB after 1.5 s", crate::db2::CYCLED) } else { "Windows restarted it".into() };
                let _ = tx.send(Ok(how));
            }
            Some(rx)
        }
        fn restart_device(&mut self, name: &str) -> Option<Receiver<Result<String, String>>> {
            if !self.reset_device_possible(name) {
                return None;
            }
            let mut w = self.0.lock().unwrap();
            w.restarts += 1;
            if w.restart_fixes {
                w.dead = 0;
            }
            let (tx, rx) = std::sync::mpsc::channel();
            let _ = tx.send(Ok("Windows restarted it".into()));
            Some(rx)
        }
        fn has_device(&self, name: &str) -> bool {
            let mut w = self.0.lock().unwrap();
            w.listed += 1;
            w.off_for == 0 && w.devices.iter().any(|d| d == name)
        }
        fn control_panel_missing(&self, _name: &str) -> Option<String> {
            (!self.0.lock().unwrap().panel_ok).then(|| "no panel here".into())
        }
        fn open_control_panel(&mut self, _name: &str) -> Result<(), String> {
            let mut w = self.0.lock().unwrap();
            w.panels += 1;
            w.panel_up = true;
            Ok(())
        }
        fn control_panel_up(&self) -> bool {
            self.0.lock().unwrap().panel_up
        }
        fn close_control_panel(&mut self) {
            self.0.lock().unwrap().panel_closes += 1;
        }
        fn present(&self, _name: &str) -> Option<bool> {
            self.0.lock().unwrap().plugged
        }
        fn arrivals(&self) -> u64 {
            self.0.lock().unwrap().arrivals
        }
        fn open_failed(&mut self) {
            self.0.lock().unwrap().open_fails += 1;
        }
        fn release_driver(&mut self) {
            self.0.lock().unwrap().releases += 1;
        }
        fn keep_awake(&mut self, on: bool) -> Result<(), String> {
            let mut w = self.0.lock().unwrap();
            w.awake = on;
            w.awake_changes.push(on);
            Ok(())
        }
        fn default_name(&self) -> Option<String> {
            let w = self.0.lock().unwrap();
            if w.off_for == 0 { w.devices.first().cloned() } else { None }
        }
        fn open(&mut self, rt: &mut RtEngine, slot: Arc<EngineSlot>, main: Option<&str>, _phones: Option<&str>, flags: Arc<StreamFlags>) -> Result<(FakeStreams, Opened), String> {
            let mut w = self.0.lock().unwrap();
            w.tries += 1;
            if w.fail > 0 {
                w.fail -= 1;
                return Err("busy".into());
            }
            if w.off_for > 0 {
                w.off_for -= 1;
                return Err("no sound output found".into());
            }
            // the default output is the first device
            let name = match main {
                Some(n) if w.devices.iter().any(|d| d == n) => n.to_string(),
                Some(_) => return Err("not found".into()),
                None => match w.devices.first() {
                    Some(d) => d.clone(),
                    None => return Err("no sound output found".into()),
                },
            };
            if w.busy.as_deref() == Some(name.as_str()) {
                return Err(IN_USE.into());
            }
            w.opened.push(name.clone());
            let alive = w.dead == 0;
            w.dead = w.dead.saturating_sub(1);
            let hang = w.hang.then(|| {
                let (tx, rx) = std::sync::mpsc::channel();
                w.hung.push(tx);
                rx
            });
            let player = (w.autoplay && alive).then(|| {
                let stop = Arc::new(AtomicBool::new(false));
                let (st, sl) = (stop.clone(), slot.clone());
                let t = std::thread::spawn(move || {
                    let mut buf = vec![0.0f32; 2 * 240];
                    while !st.load(Acquire) {
                        sl.render(&mut buf, 2);
                        std::thread::sleep(Duration::from_millis(5));
                    }
                });
                (stop, t)
            });
            rt.set_rate(48000.0);
            let channels = if name.contains("DB2") { 8 } else { 2 };
            let latency = w.latency;
            Ok((FakeStreams { slot, flags, alive, hang, player }, Opened { description: "48.0 kHz".into(), phones_status: "off".into(), device: name, rate: 48000, host: "Fake".into(), channels, latency }))
        }
        fn stop(s: FakeStreams) {
            if let Some((stop, t)) = s.player {
                stop.store(true, Release);
                let _ = t.join();
            }
            if let Some(rx) = &s.hang {
                let _ = rx.recv();
            }
        }
    }

    /// The device calls back `blocks` times (a dead stream does not).
    fn render(sup: &Supervisor<Fake>, blocks: usize) {
        let mut buf = vec![0.0f32; 2 * 480];
        let s = sup.streams.as_ref().expect("no stream");
        if s.alive {
            for _ in 0..blocks {
                s.slot.render(&mut buf, 2);
            }
        }
    }

    /// A look at the engine, in the stream's slot or with the supervisor.
    fn eng<R>(sup: &Supervisor<Fake>, f: impl FnOnce(&Engine) -> R) -> R {
        match &sup.slot {
            Some(s) => s.peek(|rt| f(&rt.engine)).expect("the engine is not in the slot"),
            None => f(&sup.rt.as_ref().expect("the engine is lost").engine),
        }
    }

    fn kinds(ev: &[(String, String)]) -> Vec<&str> {
        ev.iter().map(|(k, _)| k.as_str()).collect()
    }

    const TICK: Duration = Duration::from_millis(20);

    #[test]
    fn a_lost_device_is_reopened_with_backoff_and_the_decks_play_on() {
        let world = Arc::new(Mutex::new(World { devices: vec!["Speakers".into(), "Xone:DB2".into()], ..Default::default() }));
        let mut ui = Engine::new(48000.0);
        let (mut link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world.clone()), rt);
        let o = sup.open(Some("Xone:DB2".into()), None).unwrap();
        assert_eq!(o.device, "Xone:DB2");
        // the channel count and driver reach the user interface and the health log
        assert_eq!((o.channels, sup.status.lock().unwrap().channels), (8, 8));
        let di = sup.device.lock().unwrap().clone();
        assert_eq!((di.host.as_str(), di.channels), ("Fake", 8));
        ui.decks[0].load(clicks(60.0, 124.0), Some(0));
        ui.decks[0].playing = true;
        link.push(&mut ui);
        render(&sup, 100);
        let pos = eng(&sup, |e| e.decks[0].pos);
        assert!(pos > 40000.0);

        // the mixer is unplugged: the error callback flags the stream
        let t0 = Instant::now();
        world.lock().unwrap().devices.retain(|d| d != "Xone:DB2");
        world.lock().unwrap().fail = 1;
        let fl = sup.streams.as_ref().unwrap().flags.clone();
        fl.code.store(ErrorCode::DeviceNotAvailable as u32, Relaxed);
        fl.fatal.store(true, Release);
        sup.step(t0);
        assert!(!sup.running() && sup.retrying());
        let st = sup.status.lock().unwrap().clone();
        assert!(!st.connected && st.message.as_deref().unwrap_or("").contains("Xone:DB2"), "{st:?}");
        assert!(st.banner.as_deref().unwrap_or("").contains("Xone:DB2"), "{st:?}");
        // while it is away the user interface's changes are still taken
        ui.decks[0].volume = 0.4;
        link.push(&mut ui);
        sup.step(t0 + Duration::from_millis(100));
        assert_eq!(sup.rt.as_ref().unwrap().engine.decks[0].volume, 0.4);
        // backoff: the first try (at 200 ms) fails, the next comes 400 ms later
        sup.step(t0 + Duration::from_millis(200));
        assert!(!sup.running());
        sup.step(t0 + Duration::from_millis(500));
        assert!(!sup.running(), "tried again too soon");
        sup.step(t0 + Duration::from_millis(600));
        assert!(sup.running(), "not reopened");
        // the mixer is gone, so the default output took over
        assert_eq!(world.lock().unwrap().opened, ["Xone:DB2", "Speakers"]);
        assert_eq!(sup.status.lock().unwrap().device, "Speakers");
        // same state: the deck plays on from where it was
        assert!(eng(&sup, |e| e.decks[0].playing && e.decks[0].pos == pos && e.decks[0].volume == 0.4));
        render(&sup, 10);
        let now_pos = eng(&sup, |e| e.decks[0].pos);
        assert!(now_pos > pos);
        link.pull(&mut ui);
        assert_eq!(ui.decks[0].pos, now_pos);

        // plugged back in and chosen again
        world.lock().unwrap().devices.push("Xone:DB2".into());
        let o = sup.open(Some("Xone:DB2".into()), None).unwrap();
        assert_eq!(o.device, "Xone:DB2");
        assert!(eng(&sup, |e| e.decks[0].playing));
    }

    #[test]
    fn the_computer_stays_awake_while_a_stream_plays_and_while_a_lost_device_comes_back() {
        // HV-043: Modern Standby (the screen off after the idle timeout) dropped the sound
        crate::health::take_events();
        let world = Arc::new(Mutex::new(World { devices: vec!["Xone:DB2".into()], ..Default::default() }));
        let (_link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world.clone()), rt);
        let t0 = Instant::now();
        sup.step(t0);
        assert!(!world.lock().unwrap().awake, "nothing open yet");
        sup.open(Some("Xone:DB2".into()), None).unwrap();
        sup.step(t0);
        assert!(world.lock().unwrap().awake);
        // the mixer is unplugged: while it is away and tried again, the computer stays on
        world.lock().unwrap().devices.clear();
        let fl = sup.streams.as_ref().unwrap().flags.clone();
        fl.code.store(ErrorCode::DeviceNotAvailable as u32, Relaxed);
        fl.fatal.store(true, Release);
        let mut t = t0;
        run_for(&mut sup, &mut t, 5);
        assert!(!sup.running());
        assert!(world.lock().unwrap().awake, "let go while the device was being brought back");
        // back, and playing
        world.lock().unwrap().devices.push("Xone:DB2".into());
        run_for(&mut sup, &mut t, 5);
        assert!(sup.running());
        // closed on purpose: Windows may idle the screen again; asked once each way, no repeats
        sup.close();
        sup.step(t);
        assert_eq!(world.lock().unwrap().awake_changes, [true, false]);
        let ev = crate::health::take_events();
        assert_eq!(ev.iter().filter(|(k, _)| k == "keep_awake").count(), 2, "{ev:?}");
    }

    /// HV-217: a device that is there but will not open (its unit is off) is tried less and less
    /// often: 1.5 s for 20 tries, then 5 s, 15 s and 30 s, on a fake clock.
    #[test]
    fn a_present_device_that_will_not_open_is_tried_less_and_less_often() {
        take_events();
        let world = Arc::new(Mutex::new(World { devices: vec!["Move".into()], fail: u32::MAX, ..Default::default() }));
        let (_link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world.clone()), rt);
        let t0 = Instant::now();
        assert!(sup.open(Some("Move".into()), None).is_err());
        let mut t = t0;
        let mut last = (t0, 1);
        let mut gaps = Vec::new();
        while t < t0 + Duration::from_secs(3600) {
            t += TICK;
            sup.step(t);
            let n = world.lock().unwrap().tries;
            if n != last.1 {
                gaps.push(t - last.0);
                last = (t, n);
            }
        }
        assert!(gaps[..19].iter().all(|&g| g <= RETRY_PRESENT_MAX + TICK), "{gaps:?}");
        assert!(gaps[19..].iter().any(|&g| g >= Duration::from_secs(5)), "{gaps:?}");
        assert!(gaps[100..].iter().all(|&g| g >= Duration::from_secs(29) && g <= Duration::from_secs(31)), "{:?}", &gaps[100..]);
        let tries = world.lock().unwrap().tries;
        assert!(tries < 200, "{tries} tries in an hour (2400 at one every 1.5 s)");
        assert_eq!(present_cap(0), RETRY_PRESENT_MAX);
        assert_eq!(present_cap(SLOW_AFTER), Duration::from_secs(5));
        assert_eq!(present_cap(SLOW_AFTER * 2), Duration::from_secs(15));
        assert_eq!(present_cap(SLOW_AFTER * 9), Duration::from_secs(30));
    }

    /// HV-217: a device arrival from the watcher sends the waiting reopen at once, however long
    /// the wait had grown; without one it keeps waiting.
    #[test]
    fn a_device_arrival_reopens_at_once_however_long_the_wait() {
        take_events();
        let world = Arc::new(Mutex::new(World { devices: vec!["Move".into()], fail: u32::MAX, ..Default::default() }));
        let (_link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world.clone()), rt);
        let t0 = Instant::now();
        assert!(sup.open(Some("Move".into()), None).is_err());
        let mut t = t0;
        while t < t0 + Duration::from_secs(900) {
            t += TICK;
            sup.step(t);
        }
        assert_eq!(sup.backoff, Duration::from_secs(30));
        // a step with no arrival: no early try
        let before = world.lock().unwrap().tries;
        t += TICK;
        sup.step(t);
        assert_eq!(world.lock().unwrap().tries, before, "tried without an arrival");
        // the unit is switched on; the watcher says so; the very next step tries and it opens
        {
            let mut w = world.lock().unwrap();
            w.fail = 0;
            w.arrivals += 1;
        }
        t += TICK;
        sup.step(t);
        assert_eq!(world.lock().unwrap().tries, before + 1, "not tried at the arrival");
        assert!(sup.running());
    }

    #[test]
    fn backoff_grows_to_its_limit_while_nothing_can_open() {
        let world = Arc::new(Mutex::new(World { devices: vec!["Card".into()], ..Default::default() }));
        let (_link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world.clone()), rt);
        sup.open(Some("Card".into()), None).unwrap();
        world.lock().unwrap().devices.clear();
        sup.streams.as_ref().unwrap().flags.fatal.store(true, Release);
        let t0 = Instant::now();
        sup.step(t0);
        let mut t = t0;
        let mut tries = Vec::new();
        for _ in 0..400 {
            t += Duration::from_millis(50);
            let before = world.lock().unwrap().opened.len();
            sup.step(t);
            if sup.retry_at.is_some_and(|r| r > t) && sup.backoff > RETRY_FIRST && tries.last() != Some(&sup.backoff) {
                tries.push(sup.backoff);
            }
            assert_eq!(world.lock().unwrap().opened.len(), before);
        }
        assert_eq!(tries.first(), Some(&Duration::from_millis(400)));
        assert_eq!(tries.last(), Some(&RETRY_MAX));
        // a device appears: picked up at the next try, and it calls back
        world.lock().unwrap().devices.push("USB Audio".into());
        for _ in 0..80 {
            t += Duration::from_millis(50);
            if sup.running() {
                render(&sup, 1);
            }
            sup.step(t);
        }
        assert!(sup.running());
        let st = sup.status.lock().unwrap().clone();
        assert_eq!(st.device, "USB Audio");
        assert!(st.connected && st.banner.is_none(), "{st:?}");
    }

    #[test]
    fn a_device_that_stops_calling_back_is_found_within_the_threshold_and_reopened_with_its_state() {
        take_events();
        let world = Arc::new(Mutex::new(World { devices: vec!["Xone:DB2".into()], ..Default::default() }));
        let mut ui = Engine::new(48000.0);
        let (mut link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world.clone()), rt);
        sup.open(Some("Xone:DB2".into()), None).unwrap();
        ui.decks[0].load(clicks(60.0, 124.0), Some(0));
        ui.decks[0].playing = true;
        ui.decks[1].load(clicks(60.0, 128.0), Some(1));
        link.push(&mut ui);
        // a callback every 10 ms; the supervisor looks every 20 ms
        let mut t = Instant::now();
        for _ in 0..100 {
            render(&sup, 2);
            sup.step(t);
            t += TICK;
        }
        assert!(sup.running() && sup.status.lock().unwrap().banner.is_none());
        let last_seen = t - TICK;
        let (pos, pos_b) = eng(&sup, |e| (e.decks[0].pos, e.decks[1].pos));
        assert!(pos > 80000.0);

        // the mixer is switched off: no more callbacks, and no error either
        let stalled_at = loop {
            sup.step(t);
            if !sup.running() {
                break t;
            }
            assert!(t - last_seen < RIDE_OUT + TICK * 2, "the silent device was not noticed");
            t += TICK;
        };
        let after = stalled_at - last_seen;
        assert!(after >= RIDE_OUT && after < RIDE_OUT + TICK, "given up after {after:?}");
        assert!(sup.retrying());
        assert_eq!(sup.stats.stalls.load(Relaxed), 1);
        let st = sup.status.lock().unwrap().clone();
        assert_eq!(st.banner.as_deref(), Some("Audio device not responding: reconnecting… (Xone:DB2)"));
        assert!(!st.connected && st.description == "RECONNECTING", "{st:?}");
        // the engine is back with the supervisor, as it was
        assert!(eng(&sup, |e| e.decks[0].playing && e.decks[0].pos == pos && e.decks[1].track.is_some() && !e.decks[1].playing));

        // play is pressed on deck B during the outage: the mirror and the engine take it at once,
        // the playheads stand still
        link.pull(&mut ui);
        ui.decks[1].playing = true;
        link.push(&mut ui);
        sup.step(stalled_at + TICK);
        link.pull(&mut ui);
        assert!(ui.decks[1].playing && link.backlog() == 0, "the press was lost");
        assert!(eng(&sup, |e| e.decks[1].playing && e.decks[1].pos == pos_b && e.decks[0].pos == pos));

        // the mixer is back: reopened at the first retry, 200 ms later; the banner stays until it
        // calls back
        sup.step(stalled_at + RETRY_FIRST);
        assert!(sup.running());
        assert!(sup.status.lock().unwrap().banner.is_some());
        render(&sup, 1);
        sup.step(stalled_at + RETRY_FIRST + TICK);
        let st = sup.status.lock().unwrap().clone();
        assert!(st.connected && st.banner.is_none() && st.message.as_deref().unwrap_or("").contains("Sound is back"), "{st:?}");
        // both decks play from where they were: A on, B from where it was started
        render(&sup, 5);
        assert!(eng(&sup, |e| e.decks[0].pos > pos && e.decks[1].pos > pos_b && e.decks[0].playing && e.decks[1].playing));
        assert_eq!(world.lock().unwrap().opened, ["Xone:DB2", "Xone:DB2"]);

        // HV-192: the deck-play diagnostic's lines (and HV-230's fx_state line) are not what this test is about
        let ev: Vec<_> = take_events().into_iter().filter(|(k, _)| k != "deck_play" && k != "fx_state").collect();
        assert_eq!(kinds(&ev), ["device_opened", "stream_gap", "device_stalled", "device_opened", "device_reopened"], "{ev:?}");
        assert!(ev[1].1.starts_with("Xone:DB2: no callback for 400 ms after 200 callbacks"), "{ev:?}");
        assert!(ev[1].1.ends_with("the stream stays open for up to 5 s"), "{ev:?}");
        assert!(ev[2].1.starts_with("Xone:DB2: no callback for 5000 ms after 200 callbacks"), "{ev:?}");
        assert!(ev[4].1.contains("after 0 failed tries"), "{ev:?}");
    }

    #[test]
    fn a_short_silence_in_mid_set_is_ridden_out_without_a_reopen() {
        // HV-032: a device without a reset stops calling back for 2 s, no error, then goes on by itself
        take_events();
        let world = Arc::new(Mutex::new(World { devices: vec!["Xone:DB2".into()], ..Default::default() }));
        let mut ui = Engine::new(48000.0);
        let (mut link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world.clone()), rt);
        sup.open(Some("Xone:DB2".into()), None).unwrap();
        ui.decks[0].load(clicks(60.0, 124.0), Some(0));
        ui.decks[0].playing = true;
        link.push(&mut ui);
        let mut t = Instant::now();
        for _ in 0..50 {
            render(&sup, 2);
            sup.step(t);
            t += TICK;
        }
        let pos = eng(&sup, |e| e.decks[0].pos);
        for _ in 0..100 {
            sup.step(t);
            assert!(sup.running(), "closed during a 2 s silence");
            t += TICK;
        }
        // the deck waits where it was, and plays on when the callbacks come back
        render(&sup, 2);
        sup.step(t);
        render(&sup, 2);
        sup.step(t + TICK);
        assert!(eng(&sup, |e| e.decks[0].pos > pos && e.decks[0].playing));
        let w = world.lock().unwrap();
        assert_eq!((w.opened.len(), w.resets), (1, 0), "no reopen, no reset");
        drop(w);
        assert_eq!(sup.stats.stalls.load(Relaxed), 0);
        assert!(sup.status.lock().unwrap().banner.is_none());
        let ev = take_events();
        assert_eq!(kinds(&ev), ["device_opened", "stream_gap", "stream_gap"], "{ev:?}");
        assert!(ev[1].1.starts_with("Xone:DB2: no callback for 400 ms after 100 callbacks"), "{ev:?}");
        assert!(ev[2].1.starts_with("Xone:DB2: callbacks back after 20") && ev[2].1.ends_with("ms, without a reopen"), "{ev:?}");
    }

    // Real sleeps (a callback held 700 ms against the close's wait): it fails on a busy machine, so it is
    // not in the main suite. Run it on a quiet one: cargo test an_engine_a_slow_callback -- --ignored
    #[test]
    #[ignore]
    fn an_engine_a_slow_callback_held_at_close_is_fetched_back_at_the_next_open() {
        take_events();
        let world = Arc::new(Mutex::new(World { devices: vec!["Xone:DB2".into()], ..Default::default() }));
        let (_link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world.clone()), rt);
        sup.open(Some("Xone:DB2".into()), None).unwrap();
        let slot = sup.slot.clone().unwrap();
        let holder = std::thread::spawn(move || {
            slot.peek(|_| std::thread::sleep(Duration::from_millis(700)));
        });
        std::thread::sleep(Duration::from_millis(50));
        sup.close();
        assert!(sup.rt.is_none(), "the callback still had the engine");
        // before the fix this stayed "the engine is not here" for good
        sup.open(Some("Xone:DB2".into()), None).expect("the engine must be fetched back");
        assert!(sup.running());
        holder.join().unwrap();
        let ev = take_events();
        assert!(ev.iter().any(|(k, _)| k == "engine_recovered"), "{ev:?}");
    }

    #[test]
    fn a_teardown_that_never_returns_is_left_behind_and_the_reopen_still_works() {
        take_events();
        let world = Arc::new(Mutex::new(World { devices: vec!["Xone:DB2".into()], hang: true, ..Default::default() }));
        let mut ui = Engine::new(48000.0);
        let (mut link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world.clone()), rt);
        sup.teardown_wait = Duration::from_millis(100);
        sup.open(Some("Xone:DB2".into()), None).unwrap();
        ui.decks[0].load(clicks(60.0, 124.0), Some(0));
        ui.decks[0].playing = true;
        link.push(&mut ui);
        render(&sup, 50);
        let t0 = Instant::now();
        sup.step(t0);
        let pos = eng(&sup, |e| e.decks[0].pos);
        // the device goes silent, and its driver never comes back from stopping the stream
        world.lock().unwrap().hang = false;
        let wall = Instant::now();
        sup.step(t0 + RIDE_OUT);
        let waited = wall.elapsed();
        assert!(!sup.running() && sup.retrying());
        assert!(waited >= Duration::from_millis(100) && waited < Duration::from_secs(1), "waited {waited:?} for the stuck teardown");
        assert_eq!(world.lock().unwrap().hung.len(), 1, "the old stream's teardown is still blocked");
        // the user interface goes on: its changes are taken while the device is away
        ui.decks[0].volume = 0.5;
        link.push(&mut ui);
        sup.step(t0 + RIDE_OUT + TICK);
        assert!(eng(&sup, |e| e.decks[0].volume == 0.5 && e.decks[0].pos == pos && e.decks[0].playing));
        // the reopen works, the deck plays on
        sup.step(t0 + RIDE_OUT + RETRY_FIRST);
        assert!(sup.running());
        render(&sup, 3);
        sup.step(t0 + RIDE_OUT + RETRY_FIRST + TICK);
        assert!(sup.status.lock().unwrap().banner.is_none());
        assert!(eng(&sup, |e| e.decks[0].pos > pos));
        let ev = take_events();
        assert_eq!(kinds(&ev), ["device_opened", "stream_gap", "device_stalled", "teardown_stuck", "device_opened", "device_reopened"], "{ev:?}");
        // the stuck driver lets go at last: noted in the log
        world.lock().unwrap().hung.clear();
        let until = Instant::now() + Duration::from_secs(5);
        let mut t = t0 + RIDE_OUT + RETRY_FIRST + TICK;
        while !take_events().iter().any(|(k, d)| k == "teardown_finished" && d.starts_with("Xone:DB2")) {
            assert!(Instant::now() < until, "the finished teardown was not noticed");
            std::thread::sleep(Duration::from_millis(5));
            render(&sup, 1);
            t += TICK;
            sup.step(t);
        }
        assert!(sup.running());
    }

    #[test]
    fn a_device_that_comes_back_after_several_tries_is_picked_up() {
        take_events();
        let world = Arc::new(Mutex::new(World { devices: vec!["Xone:DB2".into()], ..Default::default() }));
        let mut ui = Engine::new(48000.0);
        let (mut link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world.clone()), rt);
        sup.open(Some("Xone:DB2".into()), None).unwrap();
        ui.decks[0].load(clicks(60.0, 124.0), Some(0));
        ui.decks[0].playing = true;
        link.push(&mut ui);
        let t0 = Instant::now();
        render(&sup, 50);
        sup.step(t0);
        let pos = eng(&sup, |e| e.decks[0].pos);
        // switched off: three tries find no device, then two opens never call back (as the
        // DB2's driver did), then it plays
        {
            let mut w = world.lock().unwrap();
            w.off_for = 3;
            w.dead = 2;
        }
        sup.streams.as_mut().unwrap().alive = false;
        let mut t = t0;
        let back = loop {
            t += TICK;
            if sup.running() {
                render(&sup, 2);
            }
            sup.step(t);
            if sup.running() && sup.status.lock().unwrap().banner.is_none() && t > t0 + RIDE_OUT {
                break t - t0;
            }
            assert!(t - t0 < Duration::from_secs(30), "never came back");
            if !sup.running() {
                assert!(eng(&sup, |e| e.decks[0].pos == pos && e.decks[0].playing), "the state changed during the outage");
            }
        };
        // silent from the start: given up at 5 s (RIDE_OUT); the tries 0.2, 0.4 and 0.8 s later
        // find no device; 1.6 s later a stream opens and never calls back (given up after
        // STALL_FIRST, 0.6 s), 3 s later (RETRY_MAX) another (given up after twice that), and 3 s
        // after that the good one: 15.8 s in all
        let expect = RIDE_OUT + Duration::from_millis(200 + 400 + 800 + 1600) + STALL_FIRST + RETRY_MAX + STALL_FIRST * 2 + RETRY_MAX;
        assert!(back + Duration::from_millis(1000) > expect && back < expect + Duration::from_millis(500), "back after {back:?}, expected about {expect:?}");
        assert_eq!(world.lock().unwrap().opened.len(), 4, "1 + 2 dead + 1");
        let ev = take_events();
        let count = |k: &str| ev.iter().filter(|(x, _)| x == k).count();
        // (failed tries are logged up to the third, then every 20th)
        assert_eq!((count("device_stalled"), count("reopen_failed"), count("device_reopened")), (3, 3, 1), "{ev:?}");
        // the first dead stream is given up after STALL_FIRST, the second after twice that
        for wait in [STALL_FIRST, STALL_FIRST * 2] {
            let text = format!("no callback at all in the {} ms", wait.as_millis());
            assert_eq!(ev.iter().filter(|(k, d)| k == "device_stalled" && d.contains(&text)).count(), 1, "{text}: {ev:?}");
        }
        assert!(ev.iter().any(|(k, d)| k == "device_reopened" && d.contains("after 5 failed tries")), "{ev:?}");
        assert!(eng(&sup, |e| e.decks[0].playing && e.decks[0].pos > pos));
    }

    /// The DB2's driver needs more than a second before its first callback, after every open.
    #[test]
    fn a_slow_first_callback_gets_a_longer_wait_with_each_try_and_ends_in_sound() {
        // (delay of the first callback after each open, the waits given up after before sound:
        // STALL_FIRST doubled per silent open in a row, 0.6, 1.2, 2.4, 4.8 s, up to STALL_FIRST_MAX)
        let w = |n: u32| (STALL_FIRST * 2u32.pow(n)).min(STALL_FIRST_MAX).as_millis() as u64;
        for (delay_ms, waits) in [(1500u64, vec![w(0), w(1)]), (3000, vec![w(0), w(1), w(2)]), (7000, vec![w(0), w(1), w(2), w(3)])] {
            take_events();
            let world = Arc::new(Mutex::new(World { devices: vec!["Xone:DB2".into()], ..Default::default() }));
            let (_link, rt) = rt::pair(Engine::new(48000.0));
            let mut sup = Supervisor::new(Fake(world.clone()), rt);
            sup.open(Some("Xone:DB2".into()), None).unwrap();
            let delay = Duration::from_millis(delay_ms);
            let mut t = Instant::now();
            let mut opened_at = t;
            let mut seen = 1;
            let mut sound = false;
            for _ in 0..3000 {
                t += TICK;
                // the device calls back `delay` after each open, and then goes on calling
                if sup.running() && t >= opened_at + delay {
                    render(&sup, 1);
                }
                sup.step(t);
                let n = world.lock().unwrap().opened.len();
                if n != seen {
                    seen = n;
                    opened_at = t;
                }
                if sup.running() && sup.status.lock().unwrap().banner.is_none() && sup.slot.as_ref().is_some_and(|s| s.beats() > 0) {
                    sound = true;
                    break;
                }
            }
            assert!(sound, "a device that calls back {delay_ms} ms after each open never got sound");
            let ev = take_events();
            let got: Vec<u64> = ev
                .iter()
                .filter(|(k, _)| k == "device_stalled")
                .map(|(_, d)| d.split("in the ").nth(1).unwrap().split(" ms").next().unwrap().parse().unwrap())
                .collect();
            assert_eq!(got, waits, "{delay_ms} ms: {ev:?}");
            assert_eq!(ev.iter().filter(|(k, _)| k == "device_reopened").count(), 1, "{ev:?}");
            assert_eq!(sup.silent_opens, 0, "the wait starts at STALL_FIRST again after sound");
        }
    }

    /// Run the supervisor on its own clock `t` for `secs`, rendering whenever a live stream runs.
    fn run_for(sup: &mut Supervisor<Fake>, t: &mut Instant, secs: u64) {
        for _ in 0..(secs * 1000 / TICK.as_millis() as u64) {
            *t += TICK;
            if sup.running() {
                render(sup, 1);
            }
            sup.step(*t);
        }
    }

    #[test]
    fn a_reset_asked_for_on_the_devices_page_closes_the_stream_first_and_keeps_the_10_s_rule() {
        // HV-046: the one-click DB2 reset goes through the watchdog's own reset path
        take_events();
        let world = Arc::new(Mutex::new(World { devices: vec!["Speakers".into(), "Xone:DB2".into()], resettable: true, reset_fixes: true, plugged: Some(true), ..Default::default() }));
        let (_link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world.clone()), rt);
        let mut t = Instant::now();
        // not on another sound card
        sup.open(Some("Speakers".into()), None).unwrap();
        run_for(&mut sup, &mut t, 1);
        assert!(sup.ask_reset(t).is_err());
        assert_eq!(world.lock().unwrap().resets, 0);
        sup.open(Some("Xone:DB2".into()), None).unwrap();
        run_for(&mut sup, &mut t, 1);
        take_events();
        let said = sup.ask_reset(t);
        assert!(said.is_ok(), "{said:?}");
        // the stream was closed before the reset went to the driver
        assert!(!sup.running());
        assert_eq!(world.lock().unwrap().resets, 1);
        // a second ask while the reset runs, or within 10 s, is refused and does not reach the driver
        let again = sup.ask_reset(t);
        assert!(again.as_ref().is_err_and(|e| e.contains("already under way")), "{again:?}");
        t += TICK;
        sup.step(t);
        let again = sup.ask_reset(t + Duration::from_secs(3));
        assert!(again.as_ref().is_err_and(|e| e.contains("less than 10 s ago")), "{again:?}");
        run_for(&mut sup, &mut t, 3);
        assert!(sup.slot.as_ref().is_some_and(|s| s.beats() > 0), "sound back");
        assert!(sup.status.lock().unwrap().banner.is_none());
        let ev = take_events();
        assert_eq!(kinds(&ev)[..2], ["reset_asked", "db2_reset"], "{ev:?}");
        assert!(kinds(&ev).contains(&"device_reopened"), "{ev:?}");
        assert_eq!(world.lock().unwrap().resets, 1);
        // after 10 s it may be asked again
        t += crate::db2::CYCLE_EVERY;
        assert!(sup.ask_reset(t).is_ok());
        assert_eq!(world.lock().unwrap().resets, 2);
        // unplugged: nothing is sent
        run_for(&mut sup, &mut t, 3);
        t += crate::db2::CYCLE_EVERY;
        world.lock().unwrap().plugged = Some(false);
        assert!(sup.ask_reset(t).is_err());
        assert_eq!(world.lock().unwrap().resets, 2);
    }

    #[test]
    fn a_db2_that_stops_in_mid_set_is_reset_after_1_s_and_plays_on() {
        // HV-023/032: the DB2 stops calling back with no error and opens silent until its USB
        // device is restarted; it is reset at once, with no reopen first
        take_events();
        let world = Arc::new(Mutex::new(World { devices: vec!["Xone:DB2".into()], resettable: true, reset_fixes: true, ..Default::default() }));
        let mut ui = Engine::new(48000.0);
        let (mut link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world.clone()), rt);
        sup.open(Some("Xone:DB2".into()), None).unwrap();
        ui.decks[0].load(clicks(60.0, 124.0), Some(0));
        ui.decks[0].playing = true;
        link.push(&mut ui);
        let mut t = Instant::now();
        for _ in 0..50 {
            render(&sup, 2);
            sup.step(t);
            t += TICK;
        }
        let last_seen = t - TICK;
        let pos = eng(&sup, |e| e.decks[0].pos);
        world.lock().unwrap().dead = 1000;
        sup.streams.as_mut().unwrap().alive = false;
        let stalled_at = loop {
            sup.step(t);
            if !sup.running() {
                break t;
            }
            t += TICK;
        };
        let after = stalled_at - last_seen;
        assert!(after >= RESET_GAP && after < RESET_GAP + TICK, "given up after {after:?}");
        {
            let w = world.lock().unwrap();
            assert_eq!((w.opened.len(), w.resets), (1, 1), "reset at once, no reopen before it");
        }
        run_for(&mut sup, &mut t, 3);
        assert!(sup.slot.as_ref().is_some_and(|s| s.beats() > 0), "sound");
        assert!(sup.status.lock().unwrap().banner.is_none());
        assert!(eng(&sup, |e| e.decks[0].playing && e.decks[0].pos > pos));
        let ev = take_events();
        assert_eq!(
            kinds(&ev),
            ["device_opened", "stream_gap", "device_stalled", "db2_reset", "db2_reset", "device_opened", "device_reopened", "db2_reset"],
            "{ev:?}"
        );
        assert!(ev[1].1.ends_with("the stream stays open for up to 1 s"), "{ev:?}");
        assert!(ev[3].1.starts_with("asking Windows to restart Xone:DB2 after 1.0 s"), "{ev:?}");
        assert_eq!(world.lock().unwrap().resets, 1);
    }

    #[test]
    fn an_unplugged_db2_is_waited_for_without_a_reset_and_plays_again_once_back() {
        // HV-038 (the cable-pull drill of 6 Nov): no pnputil, no power-cycle banner, no opens
        // while it is off USB; the sound is back within a poll of its return
        take_events();
        let world = Arc::new(Mutex::new(World { devices: vec!["Xone:DB2".into()], resettable: true, reset_fixes: true, plugged: Some(true), ..Default::default() }));
        let mut ui = Engine::new(48000.0);
        let (mut link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world.clone()), rt);
        sup.open(Some("Xone:DB2".into()), None).unwrap();
        ui.decks[0].load(clicks(60.0, 124.0), Some(0));
        ui.decks[0].playing = true;
        link.push(&mut ui);
        let mut t = Instant::now();
        for _ in 0..50 {
            render(&sup, 2);
            sup.step(t);
            t += TICK;
        }
        let last_seen = t - TICK;
        // the cable comes out: no more callbacks, and its USB device is gone
        world.lock().unwrap().plugged = Some(false);
        sup.streams.as_mut().unwrap().alive = false;
        let gone_at = loop {
            sup.step(t);
            if !sup.running() {
                break t;
            }
            t += TICK;
        };
        assert!(gone_at - last_seen < STALL_AFTER + 2 * TICK, "given up {:?} after the last callback, not after a ride-out", gone_at - last_seen);
        let tries = world.lock().unwrap().tries;
        for _ in 0..(30_000 / TICK.as_millis() as u64) {
            t += TICK;
            sup.step(t);
        }
        {
            let w = world.lock().unwrap();
            assert_eq!((w.tries, w.resets), (tries, 0), "nothing opened or reset while it is off USB");
        }
        let banner = sup.status.lock().unwrap().banner.clone().unwrap_or_default();
        assert!(banner.contains("disconnected") && banner != POWER_CYCLE_TEXT, "{banner}");
        // back on USB
        world.lock().unwrap().plugged = Some(true);
        let back_at = t;
        let sound_at = loop {
            t += TICK;
            if sup.running() {
                render(&sup, 1);
            }
            sup.step(t);
            if sup.slot.as_ref().is_some_and(|s| s.beats() > 0) && sup.status.lock().unwrap().banner.is_none() {
                break t;
            }
            assert!(t - back_at < Duration::from_secs(2), "no sound within 2 s of its return");
        };
        assert!(sound_at - back_at <= ABSENT_POLL + 2 * TICK, "{:?}", sound_at - back_at);
        // the fake stream's callbacks are not timed: its first one, as the real callback marks it
        sup.stats.first_callback_ms.store(crate::health::unix_ms(), Relaxed);
        sup.step(t + TICK);
        let ev = take_events();
        assert!(!ev.iter().any(|(k, d)| k == "db2_reset" || (k == "device_opened" && d.contains("44100"))), "{ev:?}");
        assert!(ev.iter().any(|(k, _)| k == "device_disconnected"), "{ev:?}");
        // HV-072: its return is logged once, and the first callback after it says how long after
        assert_eq!(ev.iter().filter(|(k, d)| k == "db2_present" && d.starts_with("Xone:DB2: its USB device is back")).count(), 1, "{ev:?}");
        let present = ev.iter().position(|(k, _)| k == "db2_present").unwrap();
        let first = ev.iter().rposition(|(k, _)| k == "first_callback").unwrap();
        assert!(first > present && ev[first].1.contains(" ms after its USB device came back"), "{ev:?}");
        // the silence counts from the last callback
        let away: f64 = ev.iter().find(|(k, _)| k == "device_reopened").unwrap().1.split(" s without").next().unwrap().rsplit(' ').next().unwrap().parse().unwrap();
        let heard = (sound_at - last_seen).as_secs_f64();
        assert!((away - heard).abs() < 0.2, "logged {away} s, silent {heard} s");
    }

    #[test]
    fn a_db2_not_on_usb_at_the_start_is_not_opened_until_it_is() {
        // HV-038: its ASIO driver is listed and "opens" without it (at 44100 Hz, silent)
        take_events();
        let world = Arc::new(Mutex::new(World { devices: vec!["Xone:DB2".into()], resettable: true, plugged: Some(false), ..Default::default() }));
        let (_link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world.clone()), rt);
        assert!(sup.open(Some("Xone:DB2".into()), None).is_err());
        let mut t = Instant::now();
        run_for(&mut sup, &mut t, 10);
        assert_eq!(world.lock().unwrap().tries, 0);
        assert!(sup.status.lock().unwrap().banner.clone().unwrap_or_default().contains("disconnected"));
        world.lock().unwrap().plugged = Some(true);
        run_for(&mut sup, &mut t, 1);
        assert_eq!(world.lock().unwrap().tries, 1);
        assert!(sup.slot.as_ref().is_some_and(|s| s.beats() > 0) && sup.status.lock().unwrap().banner.is_none());
        let ev = take_events();
        assert!(!ev.iter().any(|(k, _)| k == "db2_reset"), "{ev:?}");
    }

    #[test]
    fn a_stuck_db2_is_reset_once_0_6_s_after_it_opened_and_comes_back() {
        // HV-023: the DB2 opens but never calls back until its USB device is restarted; HV-042:
        // the reset comes RESET_AFTER (0.6 s) after the open, and the banner says it is starting
        // until then
        take_events();
        let world = Arc::new(Mutex::new(World { devices: vec!["Xone:DB2".into()], dead: 1000, resettable: true, reset_fixes: true, ..Default::default() }));
        let (_link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world.clone()), rt);
        sup.open(Some("Xone:DB2".into()), None).unwrap();
        assert_eq!(sup.status.lock().unwrap().banner.as_deref(), Some(starting_text("Xone:DB2").as_str()));
        let mut t = Instant::now();
        run_for(&mut sup, &mut t, 30);
        assert_eq!(world.lock().unwrap().resets, 1, "one reset");
        let ev = take_events();
        let resets: Vec<&String> = ev.iter().filter(|(k, _)| k == "db2_reset").map(|(_, d)| d).collect();
        assert_eq!(resets.len(), 3, "{ev:?}");
        let after = format!("asking Windows to restart Xone:DB2 after {:.1} s", RESET_AFTER.as_secs_f64());
        assert!(resets[0].starts_with(&after) && resets[0].ends_with("(its stream is closed)"), "about RESET_AFTER after the open: {resets:?}");
        assert_eq!(resets[1], "Xone:DB2: Windows restarted it", "{resets:?}");
        assert!(resets[2].starts_with("sound back"), "{resets:?}");
        assert!(sup.slot.as_ref().is_some_and(|s| s.beats() > 0), "sound");
        assert!(sup.status.lock().unwrap().banner.is_none());
    }

    #[test]
    fn a_stuck_db2_start_is_heard_within_2_s() {
        // HV-042: open, silent for RESET_AFTER, one reset, RESET_SETTLE, reopen, first callback:
        // the whole stuck start is under 2 s of the fake clock
        take_events();
        let world = Arc::new(Mutex::new(World { devices: vec!["Xone:DB2".into()], dead: 1000, resettable: true, reset_fixes: true, ..Default::default() }));
        let (_link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world.clone()), rt);
        let t0 = Instant::now();
        sup.open(Some("Xone:DB2".into()), None).unwrap();
        let mut t = t0;
        let heard = loop {
            t += TICK;
            if sup.running() {
                render(&sup, 1);
            }
            sup.step(t);
            if sup.slot.as_ref().is_some_and(|s| s.beats() > 0) && sup.status.lock().unwrap().banner.is_none() {
                break t - t0;
            }
            assert!(t - t0 < Duration::from_secs(10), "no sound");
        };
        assert_eq!(world.lock().unwrap().resets, 1, "one reset");
        assert_eq!(world.lock().unwrap().opened.len(), 2, "the stuck open and the one after the reset");
        assert!(heard >= RESET_AFTER + RESET_SETTLE, "heard after {heard:?}");
        assert!(heard < Duration::from_secs(2), "a stuck start took {heard:?}");
    }

    #[test]
    fn a_db2_still_silent_after_its_reset_asks_for_a_power_cycle() {
        take_events();
        let world = Arc::new(Mutex::new(World { devices: vec!["Xone:DB2".into()], dead: 1000, resettable: true, reset_fixes: false, ..Default::default() }));
        let (_link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world.clone()), rt);
        sup.open(Some("Xone:DB2".into()), None).unwrap();
        let mut t = Instant::now();
        run_for(&mut sup, &mut t, 60);
        assert_eq!(world.lock().unwrap().resets, 1, "one reset only, never a loop");
        assert_eq!(world.lock().unwrap().restarts, 0, "Windows' restart was the reset: not again");
        let ev = take_events();
        assert_eq!(ev.iter().filter(|(k, d)| k == "db2_reset" && d.contains("switch it off and on")).count(), 1, "{ev:?}");
        assert_eq!(sup.status.lock().unwrap().banner.as_deref(), Some(POWER_CYCLE_TEXT));
        // the power cycle: the device works again and the usual retries find it
        world.lock().unwrap().dead = 0;
        run_for(&mut sup, &mut t, 30);
        assert!(sup.slot.as_ref().is_some_and(|s| s.beats() > 0), "sound after the power cycle");
        assert!(sup.status.lock().unwrap().banner.is_none());
    }

    #[test]
    fn a_port_cycle_that_brings_the_db2_back_silent_is_followed_by_one_windows_restart() {
        // HV-037 (approved 6 Nov): the cycle works on USB but not for the sound; pnputil does
        take_events();
        let world = Arc::new(Mutex::new(World { devices: vec!["Xone:DB2".into()], dead: 1000, resettable: true, cycle: true, restart_fixes: true, ..Default::default() }));
        let (_link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world.clone()), rt);
        sup.open(Some("Xone:DB2".into()), None).unwrap();
        let mut t = Instant::now();
        run_for(&mut sup, &mut t, 40);
        let counts = { let w = world.lock().unwrap(); (w.resets, w.restarts) };
        assert_eq!(counts, (1, 1), "one cycle, one restart");
        assert!(sup.slot.as_ref().is_some_and(|s| s.beats() > 0), "sound");
        assert!(sup.status.lock().unwrap().banner.is_none());
        let ev = take_events();
        let resets: Vec<&String> = ev.iter().filter(|(k, _)| k == "db2_reset").map(|(_, d)| d).collect();
        assert!(resets[1].starts_with("Xone:DB2: its USB port was cycled"), "{resets:?}");
        let asked = resets.iter().find(|d| d.starts_with("the port cycle brought Xone:DB2 back on USB")).unwrap_or_else(|| panic!("{resets:?}"));
        // the reopen comes RESET_SETTLE after the cycle, and is silent for RESTART_SILENT
        let back: f64 = asked.split(" USB ").nth(1).and_then(|r| r.split(' ').next()).and_then(|v| v.parse().ok()).unwrap();
        let due = (RESET_SETTLE + RESTART_SILENT).as_secs_f64();
        assert!((due..due + 2.5).contains(&back), "asked {back} s after the cycle, due {due} s: {resets:?}");
        assert!(resets.iter().any(|d| *d == "Xone:DB2: Windows restarted it"), "{resets:?}");
        assert!(!resets.iter().any(|d| d.contains("switch it off and on")), "{resets:?}");
    }

    #[test]
    fn a_db2_still_silent_after_the_port_cycle_and_the_restart_asks_for_a_power_cycle() {
        take_events();
        let world = Arc::new(Mutex::new(World { devices: vec!["Xone:DB2".into()], dead: 1000, resettable: true, cycle: true, ..Default::default() }));
        let (_link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world.clone()), rt);
        sup.open(Some("Xone:DB2".into()), None).unwrap();
        let mut t = Instant::now();
        run_for(&mut sup, &mut t, 90);
        let counts = { let w = world.lock().unwrap(); (w.resets, w.restarts) };
        assert_eq!(counts, (1, 1), "at most one restart per stall");
        assert_eq!(sup.status.lock().unwrap().banner.as_deref(), Some(POWER_CYCLE_TEXT));
        let ev = take_events();
        assert_eq!(ev.iter().filter(|(k, d)| k == "db2_reset" && d.contains("switch it off and on")).count(), 1, "{ev:?}");
        // the power cycle at last brings it back
        world.lock().unwrap().dead = 0;
        run_for(&mut sup, &mut t, 30);
        assert!(sup.slot.as_ref().is_some_and(|s| s.beats() > 0), "sound after the power cycle");
    }

    #[test]
    fn a_db2_on_asio_at_another_rate_than_chosen_counts_as_not_there() {
        // HV-038: the DB2's driver without its mixer opens at 44100 Hz and never calls back
        let absent = db2_absent_by_rate("Xone:DB2 USB ASIO driver", "ASIO", 44100, 0);
        assert_eq!(absent.as_deref(), Some("not connected: its driver offers only 44100 Hz, so the mixer is not on USB"));
        assert_eq!(db2_absent_by_rate("Xone:DB2 USB ASIO driver", "ASIO", 48000, 0), None);
        // the rate chosen in Audio Setup is the one expected
        assert_eq!(db2_absent_by_rate("Xone:DB2 USB ASIO driver", "ASIO", 44100, 44100), None);
        assert!(db2_absent_by_rate("Xone:DB2 USB ASIO driver", "asio", 48000, 44100).is_some());
        // other devices and the DB2's Windows outputs are not judged by their rate
        assert_eq!(db2_absent_by_rate("Speakers (Realtek)", "ASIO", 44100, 0), None);
        assert_eq!(db2_absent_by_rate("Xone:DB2 (Windows)", "WASAPI", 44100, 0), None);
    }

    #[test]
    fn nothing_is_opened_while_windows_restarts_the_db2() {
        take_events();
        let world = Arc::new(Mutex::new(World { devices: vec!["Xone:DB2".into()], dead: 1000, resettable: true, reset_slow: true, ..Default::default() }));
        let (_link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world.clone()), rt);
        sup.open(Some("Xone:DB2".into()), None).unwrap();
        let mut t = Instant::now();
        run_for(&mut sup, &mut t, 15);
        let opens = world.lock().unwrap().opened.len();
        assert!(world.lock().unwrap().reset_reply.is_some(), "the reset was asked for");
        assert!(!sup.running(), "no stream is open while the device restarts");
        // Windows takes its time: no open meanwhile
        for _ in 0..(20_000 / TICK.as_millis() as u64) {
            t += TICK;
            sup.step(t);
        }
        assert_eq!(world.lock().unwrap().opened.len(), opens, "opened during the restart");
        // done: the device works again, and the next open finds it
        {
            let mut w = world.lock().unwrap();
            w.dead = 0;
            let _ = w.reset_reply.take().unwrap().send(Ok("Windows restarted it (5.0 s)".into()));
        }
        for _ in 0..(3_000 / TICK.as_millis() as u64) {
            t += TICK;
            if sup.running() {
                render(&sup, 1);
            }
            sup.step(t);
        }
        assert!(sup.slot.as_ref().is_some_and(|s| s.beats() > 0), "sound");
        assert!(sup.status.lock().unwrap().banner.is_none());
        let ev = take_events();
        assert!(ev.iter().any(|(k, d)| k == "db2_reset" && d == "Xone:DB2: Windows restarted it (5.0 s)"), "{ev:?}");
    }

    #[test]
    fn a_restart_windows_puts_off_asks_for_a_power_cycle_at_once() {
        take_events();
        let world = Arc::new(Mutex::new(World { devices: vec!["Xone:DB2".into()], dead: 1000, resettable: true, reset_refused: true, ..Default::default() }));
        let (_link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world.clone()), rt);
        sup.open(Some("Xone:DB2".into()), None).unwrap();
        let mut t = Instant::now();
        run_for(&mut sup, &mut t, 15);
        assert_eq!(world.lock().unwrap().resets, 1);
        assert_eq!(sup.status.lock().unwrap().banner.as_deref(), Some(POWER_CYCLE_TEXT));
        let ev = take_events();
        assert!(ev.iter().any(|(k, d)| k == "db2_reset" && d.contains("the restart did not happen: Windows put the restart off")), "{ev:?}");
    }

    #[test]
    fn a_db2_that_keeps_stalling_is_restarted_at_most_3_times_in_2_minutes() {
        take_events();
        let world = Arc::new(Mutex::new(World { devices: vec!["Xone:DB2".into()], dead: 1000, resettable: true, reset_fixes: true, ..Default::default() }));
        let (_link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world.clone()), rt);
        sup.open(Some("Xone:DB2".into()), None).unwrap();
        let mut t = Instant::now();
        let mut starts = Vec::new();
        for _ in 0..8 {
            run_for(&mut sup, &mut t, 6);
            let back = {
                let mut w = world.lock().unwrap();
                let back = w.dead == 0;
                if back {
                    w.dead = 1000;
                    starts.push(w.resets);
                }
                back
            };
            if back {
                // the restart brought the sound back; the DB2 stalls again at once (no more callbacks)
                for _ in 0..(2_000 / TICK.as_millis() as u64) {
                    t += TICK;
                    sup.step(t);
                }
            }
        }
        run_for(&mut sup, &mut t, 20);
        assert_eq!(world.lock().unwrap().resets, 3, "never a fourth restart in 2 minutes ({starts:?})");
        assert_eq!(sup.status.lock().unwrap().banner.as_deref(), Some(POWER_CYCLE_TEXT));
        let ev = take_events();
        assert!(ev.iter().any(|(k, d)| k == "db2_reset" && d.contains("stalled again") && d.contains("no more")), "{ev:?}");
        // the user's power cycle works again
        world.lock().unwrap().dead = 0;
        run_for(&mut sup, &mut t, 30);
        assert!(sup.slot.as_ref().is_some_and(|s| s.beats() > 0));
    }

    #[test]
    fn a_restart_gate_spaces_restarts_10_s_apart() {
        let world = Arc::new(Mutex::new(World { devices: vec!["Xone:DB2".into()], ..Default::default() }));
        let (_link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world), rt);
        let t = Instant::now();
        assert!(sup.restart_gate(t, "Xone:DB2", true));
        sup.restart_log.push(t);
        assert!(!sup.restart_gate(t + Duration::from_secs(9), "Xone:DB2", true), "too soon");
        assert!(!sup.asked_power_cycle, "too soon is not the cap");
        assert!(sup.restart_gate(t + Duration::from_secs(11), "Xone:DB2", true));
        sup.restart_log.push(t + Duration::from_secs(11));
        sup.restart_log.push(t + Duration::from_secs(22));
        assert!(!sup.restart_gate(t + Duration::from_secs(33), "Xone:DB2", true));
        assert!(sup.asked_power_cycle, "the cap asks for a power cycle");
        // 2 minutes after the first, the oldest has aged out
        sup.asked_power_cycle = false;
        assert!(sup.restart_gate(t + Duration::from_secs(125), "Xone:DB2", true));
    }

    #[test]
    fn a_device_without_a_reset_keeps_the_usual_retries() {
        take_events();
        let world = Arc::new(Mutex::new(World { devices: vec!["Speakers".into()], dead: 1000, ..Default::default() }));
        let (_link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world.clone()), rt);
        sup.open(Some("Speakers".into()), None).unwrap();
        let mut t = Instant::now();
        run_for(&mut sup, &mut t, 40);
        assert!(!take_events().iter().any(|(k, _)| k == "db2_reset"));
        assert_ne!(sup.status.lock().unwrap().banner.as_deref(), Some(POWER_CYCLE_TEXT));
    }

    #[test]
    fn a_late_callback_of_the_given_up_stream_plays_silence() {
        let _w = rt::tests::alloc::watch_lock();
        let world = Arc::new(Mutex::new(World { devices: vec!["Xone:DB2".into()], ..Default::default() }));
        let mut ui = Engine::new(48000.0);
        let (mut link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world.clone()), rt);
        sup.open(Some("Xone:DB2".into()), None).unwrap();
        ui.decks[0].load(clicks(60.0, 124.0), Some(0));
        ui.decks[0].playing = true;
        link.push(&mut ui);
        render(&sup, 20);
        let t0 = Instant::now();
        sup.step(t0);
        // the stalled stream's callback, as its driver thread still holds it
        let old = sup.slot.clone().unwrap();
        sup.step(t0 + RIDE_OUT);
        assert!(!sup.running());
        sup.step(t0 + RIDE_OUT + RETRY_FIRST);
        assert!(sup.running());
        render(&sup, 5);
        let pos = eng(&sup, |e| e.decks[0].pos);
        // the old driver wakes up after all and calls back: silence, the engine is not touched
        let mut buf = vec![0.7f32; 8 * 512];
        let allocs = rt::tests::alloc::count_on_this_thread(|| {
            for _ in 0..10 {
                assert!(!old.render(&mut buf, 8));
            }
        });
        assert!(buf.iter().all(|&x| x == 0.0), "the old stream must play silence");
        assert_eq!(eng(&sup, |e| e.decks[0].pos), pos);
        if let Some(n) = allocs {
            assert_eq!(n, 0, "the late callback allocated");
        }
        // the new stream plays on
        render(&sup, 5);
        assert!(eng(&sup, |e| e.decks[0].pos) > pos);
        drop(old);
    }

    /// The process's private memory (commit charge), bytes.
    #[cfg(windows)]
    fn private_bytes() -> u64 {
        #[repr(C)]
        #[derive(Default)]
        struct Counters {
            cb: u32,
            page_fault_count: u32,
            sizes: [usize; 8],
        }
        // psapi's name for sys::process_rss_bytes' call (kernel32's under that name would clash
        // with its declaration there)
        #[link(name = "psapi")]
        unsafe extern "system" {
            fn GetProcessMemoryInfo(process: isize, c: *mut Counters, cb: u32) -> i32;
        }
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetCurrentProcess() -> isize;
        }
        let mut c = Counters { cb: std::mem::size_of::<Counters>() as u32, ..Default::default() };
        // SAFETY: the call only fills the struct it is given, whose size it is told
        if unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &mut c, c.cb) } == 0 {
            return 0;
        }
        // PROCESS_MEMORY_COUNTERS: ... QuotaNonPagedPoolUsage, PagefileUsage (= private bytes)
        c.sizes[6] as u64
    }
    #[cfg(not(windows))]
    fn private_bytes() -> u64 {
        0
    }

    /// HV-034: something whose going is counted (a kept driver's ASIOExit).
    struct Held(Arc<AtomicU32>);
    impl Drop for Held {
        fn drop(&mut self) {
            self.0.fetch_add(1, Relaxed);
        }
    }

    fn key(name: &str, rate: u32, buffer: u32) -> KeepKey {
        KeepKey { name: name.into(), rate, buffer }
    }

    #[test]
    fn a_kept_driver_is_used_again_only_for_the_same_device_rate_and_buffer() {
        // HV-034: reopens of the DB2 use the instance loaded at the last open; a device change
        // (another driver, rate or buffer) lets it go before the new one loads
        let gone = Arc::new(AtomicU32::new(0));
        let mut keep = DriverKeep::default();
        keep.keep(key("Xone:DB2 USB ASIO driver", 48000, 0), Held(gone.clone()));
        let again = keep.take_for(&key("Xone:DB2 USB ASIO driver", 48000, 0));
        assert!(again.is_some(), "the same device is used again");
        assert_eq!(gone.load(Relaxed), 0, "and stays loaded");
        keep.keep(key("Xone:DB2 USB ASIO driver", 48000, 0), again.unwrap());
        for other in [key("ASIO4ALL v2", 48000, 0), key("Xone:DB2 USB ASIO driver", 44100, 0), key("Xone:DB2 USB ASIO driver", 48000, 256)] {
            let before = gone.load(Relaxed);
            assert!(keep.take_for(&other).is_none(), "{other:?} loads afresh");
            assert_eq!(gone.load(Relaxed), before + 1, "the kept one goes first ({other:?})");
            keep.keep(other, Held(gone.clone()));
        }
        assert!(keep.release().is_some());
        assert!(keep.release().is_none(), "let go once");
    }

    #[test]
    fn a_failed_open_loads_the_driver_afresh() {
        // HV-034: the open takes the kept driver out and keeps it again only when the stream
        // plays; when it fails, the driver goes with it, and the backend is told (open_failed)
        let gone = Arc::new(AtomicU32::new(0));
        let mut keep = DriverKeep::default();
        let k = key("Xone:DB2 USB ASIO driver", 48000, 0);
        keep.keep(k.clone(), Held(gone.clone()));
        drop(keep.take_for(&k));
        assert_eq!(gone.load(Relaxed), 1);
        assert!(keep.take_for(&k).is_none(), "the next open loads it afresh");

        let world = Arc::new(Mutex::new(World { devices: vec!["Xone:DB2".into()], fail: 1, ..Default::default() }));
        let (_link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world.clone()), rt);
        assert!(sup.open(Some("Xone:DB2".into()), None).is_err());
        assert_eq!(world.lock().unwrap().open_fails, 1);
    }

    #[test]
    fn losing_the_device_from_usb_lets_go_of_the_kept_driver() {
        // HV-034: a DB2 gone from USB is loaded afresh when it is back
        let world = Arc::new(Mutex::new(World { devices: vec!["Xone:DB2".into()], plugged: Some(true), ..Default::default() }));
        let (_link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world.clone()), rt);
        sup.open(Some("Xone:DB2".into()), None).unwrap();
        assert_eq!(world.lock().unwrap().releases, 0, "kept while it plays");
        sup.open(Some("Xone:DB2".into()), None).unwrap();
        assert_eq!(world.lock().unwrap().releases, 0, "and over a reopen while it is there");
        world.lock().unwrap().plugged = Some(false);
        assert!(sup.open(Some("Xone:DB2".into()), None).is_err());
        assert!(world.lock().unwrap().releases >= 1, "let go once it is off USB");
    }

    #[test]
    fn the_open_logs_the_latency_the_driver_reports() {
        // HV-060: the panel check compares the driver's own latency with Traktor's
        take_events();
        let world = Arc::new(Mutex::new(World { devices: vec!["Xone:DB2".into()], latency: Some((512, 1024)), ..Default::default() }));
        let (_link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world.clone()), rt);
        sup.open(Some("Xone:DB2".into()), None).unwrap();
        let ev = take_events();
        let opened = ev.iter().find(|(k, _)| k == "device_opened").map(|(_, d)| d.clone()).unwrap_or_default();
        assert!(opened.contains("driver latency in 512 frames (10.7 ms), out 1024 frames (21.3 ms)"), "{opened}");
        world.lock().unwrap().latency = None;
        sup.open(Some("Xone:DB2".into()), None).unwrap();
        assert!(take_events().iter().any(|(k, d)| k == "device_opened" && d.contains("driver latency not reported")));
    }

    /// HV-034: open and close the real sound card many times (HARVESTA_REOPENS, 30 by default; the
    /// acceptance asks for 200) and count the process's handles (in all and by type) and private
    /// memory. The counts after the first 5 reopens are the start: the end must be within a few
    /// percent. WASAPI on the mini PC. On the laptop, the ASIO build (`--features asio`) with
    /// HARVESTA_DEVICE set to the DB2's ASIO driver name: a name with "ASIO" in it (or
    /// HARVESTA_HOST=ASIO) selects the ASIO host and reads Windows' ASIO registry. Each stream is
    /// given up to HARVESTA_FIRST_CALLBACK_MS (3000) for its first callback, with this thread's
    /// window messages pumped meanwhile as the supervisor pumps them (some drivers start through
    /// their hidden window). HARVESTA_TEARDOWN=here stops each stream on this thread, the one that
    /// opened it, instead of on a teardown thread.
    #[test]
    #[ignore]
    fn reopening_the_real_sound_card_leaves_no_handles() {
        let _com = com::enter_sta();
        let device = std::env::var("HARVESTA_DEVICE").ok();
        let host = std::env::var("HARVESTA_HOST").ok().or_else(|| device.as_ref().filter(|d| d.to_ascii_uppercase().contains(ASIO)).map(|_| ASIO.to_string()));
        if let Some(h) = &host {
            let Some(h) = drivers().into_iter().find(|d| d.eq_ignore_ascii_case(h)) else { panic!("this build has no {h} (ASIO needs --features asio): {:?}", drivers()) };
            if h == ASIO {
                REAL_REG.store(true, Release);
            }
            set_driver(&h);
        }
        let n: usize = std::env::var("HARVESTA_REOPENS").ok().and_then(|v| v.parse().ok()).unwrap_or(30).max(10);
        let wait = Duration::from_millis(std::env::var("HARVESTA_FIRST_CALLBACK_MS").ok().and_then(|v| v.parse().ok()).unwrap_or(3000));
        let (_link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(CpalBackend::default(), rt);
        sup.teardown_here = std::env::var("HARVESTA_TEARDOWN").is_ok_and(|v| v == "here");
        eprintln!("host {}, device {device:?}, {n} reopens, teardown on {}", driver(), if sup.teardown_here { "this thread" } else { "a teardown thread" });
        let pump_for = |ms: u64| {
            let t = Instant::now();
            while t.elapsed() < Duration::from_millis(ms) {
                com::pump();
                std::thread::sleep(Duration::from_millis(2));
            }
        };
        let mut counts = Vec::new();
        let mut private = Vec::new();
        let mut types = Vec::new();
        let mut first_ms = Vec::new();
        let t0 = Instant::now();
        for i in 0..n {
            sup.open(device.clone(), None).expect("open");
            let opened = Instant::now();
            // the first callback (the step below logs it as `callback_thread`)
            while sup.flags.boost.load(Relaxed) == 0 && opened.elapsed() < wait {
                com::pump();
                std::thread::sleep(Duration::from_millis(2));
            }
            if sup.flags.boost.load(Relaxed) != 0 {
                first_ms.push(opened.elapsed().as_millis() as u64);
            }
            // a few callbacks more, a short play
            pump_for(50);
            sup.step(Instant::now());
            sup.close();
            pump_for(100);
            counts.push(crate::sys::process_handles().unwrap_or(0));
            private.push(private_bytes());
            if i == 4 || i == n - 1 {
                types.push(crate::sys::handle_types().unwrap_or_default());
            }
        }
        let mb = |b: u64| b as f64 / 1048576.0;
        eprintln!("{n} reopens in {:.0} s; handles after each: {counts:?}", t0.elapsed().as_secs_f64());
        eprintln!("private memory: {:.1} MB after 5, {:.1} MB at the end", mb(private[4]), mb(private[n - 1]));
        // the handle types whose count changed from reopen 5 to the end
        let (a, b) = (&types[0], &types[1]);
        let mut names: Vec<&String> = a.iter().chain(b.iter()).map(|t| &t.0).collect();
        names.sort();
        names.dedup();
        let of = |v: &Vec<(String, u32)>, k: &str| v.iter().find(|t| t.0 == k).map(|t| t.1 as i64).unwrap_or(0);
        let changed: Vec<String> = names.iter().filter(|k| of(a, k) != of(b, k)).map(|k| format!("{k} {} -> {} ({:+})", of(a, k), of(b, k), of(b, k) - of(a, k))).collect();
        eprintln!("handles by type after 5: {a:?}");
        eprintln!("changed by the end: {}", if changed.is_empty() { "none".to_string() } else { changed.join(", ") });
        let ev = take_events();
        let opens: Vec<&String> = ev.iter().filter(|(k, _)| k == "device_opened").map(|(_, d)| d).collect();
        eprintln!("the first open: {:?}", opens.first());
        let boosts: Vec<&String> = ev.iter().filter(|(k, _)| k == "callback_thread").map(|(_, d)| d).collect();
        first_ms.sort();
        eprintln!(
            "{} of {n} streams called back within {} ms (after the open returned: median {:?} ms, slowest {:?} ms); the first one's thread: {:?}",
            first_ms.len(),
            wait.as_millis(),
            first_ms.get(first_ms.len() / 2),
            first_ms.last(),
            boosts.first()
        );
        let stream_held = crate::sys::stream_audio_threads_held();
        drop(sup);
        drop(_link);
        let held = crate::sys::audio_threads_held();
        eprintln!("MMCSS registrations still held: stream={stream_held}, total={held}");
        REAL_REG.store(false, Release);
        let (h0, h1) = (counts[4] as f64, counts[n - 1] as f64);
        assert!(h1 <= h0 * 1.02 + 5.0, "handles grow with each reopen: {h0} after 5, {h1} after {n}: {counts:?}");
        let (p0, p1) = (private[4] as f64, private[n - 1] as f64);
        assert!(p1 <= p0 * 1.03 + 2.0 * 1048576.0, "private memory grows with each reopen: {:.1} MB after 5, {:.1} MB after {n}", mb(private[4]), mb(private[n - 1]));
        assert_eq!(first_ms.len(), n, "every stream called back within {} ms", wait.as_millis());
        assert_eq!(boosts.len(), n, "every stream's callback thread is boosted once");
        assert_eq!(stream_held, 0, "an MMCSS stream registration outlived its stream");
        assert_eq!(held, 0, "an MMCSS registration outlived its stream");
    }

    /// HV-063 tests share the ASIO globals (the made-up registry, ASIO_OPEN, the caps).
    static ASIO_TESTS: Mutex<()> = Mutex::new(());

    fn fake_asio() -> Arc<crate::sys::FakeReg> {
        let mut reg = crate::sys::FakeReg::default();
        reg.driver("ASIO4ALL v2", "{232685C6-6548-49D8-846D-4141A3EF7560}", Some("ASIO4ALL v2"), r"C:\x\asio4all64.dll");
        reg.driver("XONE_DB2", "{11111111-2222-3333-4444-555555555555}", Some("XONE:DB2"), r"C:\x\XONE_DB2_x64.dll");
        let reg = Arc::new(reg);
        *TEST_REG.lock().unwrap() = Some(reg.clone());
        reg
    }

    #[test]
    fn asio_devices_are_listed_from_the_registry_without_loading_a_driver() {
        let _t = ASIO_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        let _reg = fake_asio();
        with_caps(|all| all.clear());
        let loads = ASIO_LOADS.load(Relaxed);
        let (rate, fb) = (preferred_rate(), fallback());
        set_fallback(None);
        // every listing and lookup the app, Audio Setup, the auto set-up, the watcher and the
        // supervisor make, before any open
        let list = list_devices(ASIO);
        assert_eq!(list.iter().map(|d| d.name.as_str()).collect::<Vec<_>>(), ["ASIO4ALL v2", "XONE:DB2"]);
        // nothing is known of a driver until its first open
        assert!(list.iter().all(|d| d.outputs == 0 && d.rates.is_empty() && d.buffer.is_none()), "{list:?}");
        assert!(has_device_on(ASIO, "XONE:DB2") && !has_device_on(ASIO, "Xone:DB4"));
        assert_eq!(default_name_on(ASIO).as_deref(), Some("ASIO4ALL v2"));
        assert_eq!(default_output_label_on(ASIO).as_deref(), Some("ASIO4ALL v2 (ASIO)"));
        assert!(supported_rates_on(ASIO, Some("XONE:DB2")).is_empty());
        // the start-up probe: the chosen 48 kHz, confirmed at the open
        set_preferred_rate(48000);
        assert_eq!(probe_rate_on(ASIO, Some("XONE:DB2")), Some(48000.0));
        // no rate chosen and never opened: not known (the app starts at FALLBACK_SR)
        set_preferred_rate(0);
        assert_eq!(probe_rate_on(ASIO, Some("XONE:DB2")), None);
        // the last good open said 8 outputs at 48 kHz: shown, and the probe uses it
        remember_asio_caps("XONE:DB2", AsioCaps { outputs: 8, inputs: 8, rate: 48000, rates: vec![44100, 48000], format: "f32".into(), buffer: Some((512, 512)) });
        let db2 = list_devices(ASIO).into_iter().find(|d| d.name == "XONE:DB2").unwrap();
        assert_eq!((db2.outputs, db2.rates.clone(), db2.format.as_str(), db2.buffer), (8, vec![44100, 48000], "f32", Some((512, 512))));
        assert_eq!(probe_rate_on(ASIO, Some("XONE:DB2")), Some(48000.0));
        assert_eq!(supported_rates_on(ASIO, Some("XONE:DB2")), vec![44100, 48000]);
        // a chosen rate the driver did not offer: the rate it ran at
        set_preferred_rate(96000);
        assert_eq!(probe_rate_on(ASIO, Some("XONE:DB2")), Some(48000.0));
        // a chosen device that is not installed: the Built-in Soundcard choice, else the first
        set_fallback(Some("XONE:DB2".into()));
        assert_eq!(supported_rates_on(ASIO, Some("Gone")), vec![44100, 48000]);
        set_fallback(None);
        assert!(supported_rates_on(ASIO, Some("Gone")).is_empty());
        assert_eq!(ASIO_LOADS.load(Relaxed), loads, "a listing loaded an ASIO driver");
        set_preferred_rate(rate);
        set_fallback(fb);
        *TEST_REG.lock().unwrap() = None;
        with_caps(|all| all.clear());
    }

    #[test]
    fn nothing_lists_asio_while_an_asio_stream_is_open() {
        let _t = ASIO_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        let reg = fake_asio();
        with_caps(|all| all.clear());
        let before = list_devices(ASIO);
        ASIO_OPEN.store(true, Release);
        let reads = reg.reads.load(Relaxed);
        let loads = ASIO_LOADS.load(Relaxed);
        // the watcher, Audio Setup, the auto set-up and the supervisor's checks while it plays
        assert_eq!(list_devices(ASIO), before);
        assert!(has_device_on(ASIO, "XONE:DB2"));
        assert_eq!(default_name_on(ASIO).as_deref(), Some("ASIO4ALL v2"));
        let _ = probe_rate_on(ASIO, Some("XONE:DB2"));
        let _ = supported_rates_on(ASIO, Some("XONE:DB2"));
        // what the open said shows at once (it is not read from the driver or the registry)
        remember_asio_caps("XONE:DB2", AsioCaps { outputs: 8, inputs: 8, rate: 48000, rates: vec![48000], format: "f32".into(), buffer: None });
        assert_eq!(list_devices(ASIO).iter().find(|d| d.name == "XONE:DB2").map(|d| d.outputs), Some(8));
        assert_eq!(reg.reads.load(Relaxed), reads, "the registry was read while a stream was open");
        assert_eq!(ASIO_LOADS.load(Relaxed), loads, "a driver was loaded while a stream was open");
        ASIO_OPEN.store(false, Release);
        // closed: listed afresh
        let _ = list_devices(ASIO);
        assert!(reg.reads.load(Relaxed) > reads);
        *TEST_REG.lock().unwrap() = None;
        with_caps(|all| all.clear());
    }

    #[test]
    fn what_an_asio_driver_said_at_its_last_good_open_is_kept_and_read_back() {
        let a = AsioCaps { outputs: 8, inputs: 8, rate: 48000, rates: vec![44100, 48000], format: "f32".into(), buffer: Some((512, 512)) };
        let b = AsioCaps { outputs: 2, inputs: 0, rate: 44100, rates: vec![], format: "i32".into(), buffer: None };
        let all = vec![("XONE:DB2".to_string(), a.clone()), ("ASIO4ALL v2".to_string(), b.clone())];
        let text = caps_text(&all);
        assert_eq!(text, "XONE:DB2\t8\t8\t48000\t44100,48000\tf32\t512-512\nASIO4ALL v2\t2\t0\t44100\t\ti32\t-\n");
        assert_eq!(caps_parse(&text), all);
        // a damaged line is left out, the rest reads
        assert_eq!(caps_parse(&format!("junk\nX\t1\t2\n{text}nope\tx\t0\t0\t\tf32\t-\n")), all);
        // through a file, as the data folder keeps it (a temp folder here)
        let dir = std::env::temp_dir().join(format!("hv063-caps-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join(ASIO_CAPS_FILE);
        std::fs::write(&f, &text).unwrap();
        assert_eq!(caps_parse(&std::fs::read_to_string(&f).unwrap()), all);
        let _ = std::fs::remove_dir_all(&dir);
        // in memory: a changed open is kept, the same one again changes nothing
        let _t = ASIO_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        with_caps(|all| all.clear());
        assert_eq!(asio_caps("XONE:DB2"), None);
        remember_asio_caps("XONE:DB2", a.clone());
        assert_eq!(asio_caps("XONE:DB2"), Some(a.clone()));
        let c = AsioCaps { rate: 44100, ..a.clone() };
        remember_asio_caps("XONE:DB2", c.clone());
        assert_eq!(asio_caps("XONE:DB2"), Some(c));
        assert_eq!(with_caps(|all| all.len()), 1);
        with_caps(|all| all.clear());
    }

    #[test]
    fn an_unplugged_chosen_device_is_not_looked_for_among_the_drivers() {
        // HV-034: while the DB2 is off, no ASIO listing (each loaded its driver, which keeps
        // handles), only the cheap USB check
        take_events();
        let world = Arc::new(Mutex::new(World { devices: vec!["Xone:DB2".into()], plugged: Some(false), ..Default::default() }));
        let (_link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world.clone()), rt);
        assert!(sup.open(Some("Xone:DB2".into()), None).is_err());
        let t0 = Instant::now();
        for i in 1..=20 {
            sup.step(t0 + ABSENT_POLL * i);
        }
        assert!(!sup.running());
        assert_eq!(world.lock().unwrap().listed, 0, "listed while unplugged");
        assert_eq!(world.lock().unwrap().tries, 0, "opened while unplugged");
        let st = sup.status.lock().unwrap().clone();
        assert!(st.description.starts_with("Waiting for Xone:DB2: disconnected"), "{st:?}");
        // plugged in: looked for and opened at the next poll
        world.lock().unwrap().plugged = Some(true);
        sup.step(t0 + ABSENT_POLL * 21 + RETRY_MAX);
        assert!(sup.running());
        assert!(world.lock().unwrap().listed >= 1);
    }

    #[test]
    fn the_latency_the_driver_reports_reaches_audio_setup() {
        // HV-060: Status carries the open stream's reported latency, and loses it with the stream
        let world = Arc::new(Mutex::new(World { devices: vec!["Xone:DB2".into()], latency: Some((512, 1056)), ..Default::default() }));
        let (_link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world.clone()), rt);
        let o = sup.open(Some("Xone:DB2".into()), None).unwrap();
        assert_eq!(o.latency, Some((512, 1056)));
        assert_eq!(sup.status.lock().unwrap().latency, Some((512, 1056)));
        sup.close();
        assert_eq!(sup.status.lock().unwrap().latency, None);
        // Audio Setup's row: Processing the buffer, Output the driver's, Overall both
        let cols = crate::ui_settings::latency_columns(512, 48000.0, Some((512, 1056)));
        assert!((cols[0].1 - 10.67).abs() < 0.01 && (cols[1].1 - 22.0).abs() < 0.01 && (cols[2].1 - 32.67).abs() < 0.01, "{cols:?}");
        // without a report (WASAPI) as before: output = processing (picture 3: 10.7 + 10.7 = 21.4)
        let cols = crate::ui_settings::latency_columns(512, 48000.0, None);
        assert_eq!(format!("{:.1} {:.1} {:.1}", cols[0].1, cols[1].1, cols[2].1), "10.7 10.7 21.3");
        assert_eq!(crate::ui_settings::reported_text(512, 1056, 48000.0), "Reported by the driver: input 512 samples (10.7 ms), output 1056 samples (22.0 ms).");
    }

    #[test]
    fn the_driver_control_panel_closes_the_stream_and_it_opens_again_after() {
        // HV-060: Settings closes the stream through the supervisor first (the DB2 rule: nothing
        // asked of the driver while audio plays), and the stream opens again when the panel is gone
        take_events();
        let world = Arc::new(Mutex::new(World { devices: vec!["Xone:DB2".into()], panel_ok: true, ..Default::default() }));
        let (_link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world.clone()), rt);
        sup.open(Some("Xone:DB2".into()), None).unwrap();
        render(&sup, 3);
        let t0 = Instant::now();
        sup.step(t0);
        let said = sup.ask_control_panel(t0).expect("the panel opens");
        assert!(said.contains("Xone:DB2"), "{said}");
        assert!(!sup.running() && sup.panel_open());
        assert_eq!(world.lock().unwrap().panels, 1);
        let st = sup.status.lock().unwrap().clone();
        assert!(!st.connected && st.description == PANEL_STATUS && st.banner.as_deref().is_some_and(|b| b.contains("control panel")), "{st:?}");
        // a second ask, a DB2 reset and the device watcher's turn wait for it
        assert!(sup.ask_control_panel(t0).is_err());
        assert!(sup.ask_reset(t0).is_err());
        // nothing opens while the panel is up, however long
        for ms in [100u64, 500, 2000, 10_000] {
            sup.step(t0 + Duration::from_millis(ms));
            assert!(!sup.running(), "{ms} ms");
        }
        assert_eq!(world.lock().unwrap().tries, 1);
        // closed: the driver is let go and the stream opens again at once
        world.lock().unwrap().panel_up = false;
        let t1 = t0 + Duration::from_millis(10_100);
        sup.step(t1);
        assert!(sup.running() && !sup.panel_open());
        assert_eq!(world.lock().unwrap().panel_closes, 1);
        render(&sup, 3);
        sup.step(t1 + Duration::from_millis(20));
        let st = sup.status.lock().unwrap().clone();
        assert!(st.connected && st.banner.is_none(), "{st:?}");
        let ev = take_events();
        assert!(ev.iter().any(|(k, d)| k == "control_panel" && d.contains("opened") && d.contains("closed first")), "{ev:?}");
        assert!(ev.iter().any(|(k, d)| k == "control_panel" && d.contains("was closed after")), "{ev:?}");
        assert!(ev.iter().any(|(k, _)| k == "device_reopened"), "{ev:?}");
    }

    #[test]
    fn the_control_panel_waits_a_moment_for_its_window_and_ends_when_devices_are_chosen() {
        let world = Arc::new(Mutex::new(World { devices: vec!["Xone:DB2".into(), "Speakers".into()], panel_ok: true, ..Default::default() }));
        let (_link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world.clone()), rt);
        sup.open(Some("Xone:DB2".into()), None).unwrap();
        let t0 = Instant::now();
        sup.ask_control_panel(t0).unwrap();
        // a driver that puts its window up late (or a modal panel that has returned): the
        // driver stays loaded for PANEL_GRACE before the window is looked for
        world.lock().unwrap().panel_up = false;
        sup.step(t0 + PANEL_GRACE / 2);
        assert!(sup.panel_open() && !sup.running());
        sup.step(t0 + PANEL_GRACE);
        assert!(!sup.panel_open() && sup.running());
        // other devices chosen while it is open: the panel's driver goes first
        sup.ask_control_panel(t0 + PANEL_GRACE * 2).unwrap();
        sup.open(Some("Speakers".into()), None).unwrap();
        assert!(!sup.panel_open() && sup.running());
        assert_eq!(world.lock().unwrap().panel_closes, 2);
    }

    #[test]
    fn the_control_panel_is_refused_without_closing_the_stream_when_there_is_none() {
        // WASAPI (or a build without ASIO): said why, the sound plays on
        let world = Arc::new(Mutex::new(World { devices: vec!["Speakers".into()], ..Default::default() }));
        let (_link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world.clone()), rt);
        sup.open(Some("Speakers".into()), None).unwrap();
        assert_eq!(sup.ask_control_panel(Instant::now()), Err("no panel here".into()));
        assert!(sup.running());
        assert_eq!(world.lock().unwrap().panels, 0);
    }

    #[test]
    fn asio_reset_and_resync_requests_end_the_stream() {
        // cpal's ASIO host turns these driver messages into StreamInvalidated errors
        for (msg, code) in [
            ("Stream reset was requested by the ASIO driver", ErrorCode::AsioReset),
            ("Stream resynchronization was requested by the ASIO driver", ErrorCode::AsioResync),
            ("Sample rate changed to 44100 Hz by the ASIO driver", ErrorCode::RateChanged),
            ("Stream lock poisoned", ErrorCode::StreamInvalidated),
        ] {
            let flags = Arc::new(StreamFlags::default());
            let mut h = error_handler(Arc::new(Stats::default()), flags.clone());
            h(cpal::Error::with_message(cpal::ErrorKind::StreamInvalidated, msg));
            assert!(flags.fatal.load(Acquire), "{msg}");
            assert_eq!(ErrorCode::from_u32(flags.code.load(Relaxed)), code, "{msg}");
        }
        // an overload (kAsioOverload) is counted, not fatal
        let flags = Arc::new(StreamFlags::default());
        let stats = Arc::new(Stats::default());
        let mut h = error_handler(stats.clone(), flags.clone());
        h(cpal::Error::new(cpal::ErrorKind::Xrun));
        assert!(!flags.fatal.load(Acquire) && stats.xruns.load(Relaxed) == 1);

        // and the supervisor reopens on them, saying why
        take_events();
        let world = Arc::new(Mutex::new(World { devices: vec!["Xone:DB2".into()], ..Default::default() }));
        let (_link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world.clone()), rt);
        sup.open(Some("Xone:DB2".into()), None).unwrap();
        render(&sup, 3);
        let t0 = Instant::now();
        let fl = sup.streams.as_ref().unwrap().flags.clone();
        let mut h = error_handler(Arc::new(Stats::default()), fl);
        h(cpal::Error::with_message(cpal::ErrorKind::StreamInvalidated, "Stream reset was requested by the ASIO driver"));
        sup.step(t0);
        assert!(!sup.running());
        sup.step(t0 + RETRY_FIRST);
        assert!(sup.running());
        let ev = take_events();
        assert!(ev.iter().any(|(k, d)| k == "device_lost" && d == "Xone:DB2: the ASIO driver asked for a reset"), "{ev:?}");
    }

    /// Steps the supervisor every `TICK` from `t` (the device calls back while a stream runs)
    /// until the sound is back: a stream runs, has called back, and the banner is gone. Returns
    /// when that was, None when it did not happen before `until`.
    fn until_back(sup: &mut Supervisor<Fake>, mut t: Instant, until: Instant) -> Option<Instant> {
        while t < until {
            t += TICK;
            if sup.running() {
                render(sup, 2);
            }
            sup.step(t);
            if sup.running() && sup.status.lock().unwrap().banner.is_none() && sup.lost.is_none() {
                return Some(t);
            }
        }
        None
    }

    #[test]
    fn reasons_are_said_in_words() {
        // as WASAPI said them in the health logs of P2.G2 and P2.G3
        assert!(reason_text(IN_USE).starts_with("in use by another program"), "{}", reason_text(IN_USE));
        let mode = "Failed to get audio client: Cannot change thread mode after it is set. (os error -2147417850)";
        assert_eq!(reason_text(mode), "Windows refused to open it (COM thread mode)");
        assert!(reason_text("The requested device is temporarily busy. [device busy]").starts_with("in use by another program"));
        assert_eq!(reason_text("no WASAPI sound output found"), "not connected");
        assert_eq!(reason_text("Failed to build stream: something odd (os error 5)"), "Failed to build stream: something odd");
        assert_eq!(reason_text("busy"), "busy");
    }

    #[test]
    fn a_first_open_that_fails_is_tried_again_until_it_works() {
        take_events();
        // the chosen card does not open four times (its driver is starting); the default output
        // is there but is not swapped in for a chosen card that is there
        let world = Arc::new(Mutex::new(World { devices: vec!["Speakers".into(), "Xone:DB2".into()], fail: 4, ..Default::default() }));
        let mut ui = Engine::new(48000.0);
        let (mut link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world.clone()), rt);
        let t0 = Instant::now();
        assert!(sup.open(Some("Xone:DB2".into()), None).is_err());
        assert!(!sup.running() && sup.retrying(), "a failed first open must be tried again");
        let st = sup.status.lock().unwrap().clone();
        assert!(!st.connected && st.description == "Waiting for Xone:DB2: busy", "{st:?}");
        assert_eq!(st.banner.as_deref(), Some("Waiting for Xone:DB2: busy"));
        assert_eq!(st.device, "Xone:DB2");
        // the decks are loaded and started while it waits: taken in, played once it is there
        ui.decks[0].load(clicks(60.0, 124.0), Some(0));
        ui.decks[0].playing = true;
        link.push(&mut ui);
        let back = until_back(&mut sup, t0, t0 + Duration::from_secs(30)).expect("never opened") - t0;
        // tries at 0, 0.2, 0.6 and 1.4 s fail; the wait is then held at 1.5 s while the card is
        // there: open at 2.9 s
        assert!(back >= Duration::from_millis(2900) && back <= Duration::from_millis(2900) + TICK * 2, "back after {back:?}");
        assert_eq!(world.lock().unwrap().opened, ["Xone:DB2"], "only the chosen card was opened");
        assert_eq!(world.lock().unwrap().tries, 5);
        let st = sup.status.lock().unwrap().clone();
        assert!(st.connected && st.device == "Xone:DB2" && st.message.as_deref() == Some("Sound is back on \"Xone:DB2\"."), "{st:?}");
        assert!(eng(&sup, |e| e.decks[0].playing && e.decks[0].pos > 0.0));
        let ev = take_events();
        // (the first open is try 1; tries 2 and 3 are logged, then every 20th or a new reason)
        assert_eq!(kinds(&ev), ["open_failed", "reopen_failed", "reopen_failed", "device_opened", "device_reopened"], "{ev:?}");
        assert_eq!(ev[0].1, "Xone:DB2: busy (busy)");
        assert_eq!(ev[1].1, "try 2: Xone:DB2: busy (busy)");
        assert!(ev[4].1.contains("after 4 failed tries"), "{ev:?}");
    }

    #[test]
    fn a_device_another_program_holds_is_waited_for_and_back_within_the_cap_once_it_lets_go() {
        take_events();
        // Harvesta starts while Traktor holds the default output in WASAPI exclusive mode (P2.G2)
        let hdmi = "Digital Audio (HDMI) (2- High Definition Audio Device)";
        let world = Arc::new(Mutex::new(World { devices: vec![hdmi.into(), "Speakers".into()], busy: Some(hdmi.into()), ..Default::default() }));
        let (_link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world.clone()), rt);
        let t0 = Instant::now();
        assert!(sup.open(None, None).is_err());
        let want = format!("Waiting for {hdmi}: in use by another program (one that takes it for itself, like Traktor in WASAPI exclusive mode)");
        let st = sup.status.lock().unwrap().clone();
        assert!(!st.connected && st.description == want && st.banner.as_deref() == Some(want.as_str()), "{st:?}");
        // Traktor holds it for 90 minutes: tried every 1.5 s at most, the status stays as it is,
        // the log gets the first tries and every 20th
        let version = st.version;
        let held = Duration::from_secs(90 * 60);
        let mut t = t0;
        let mut last_try = (t0, 1);
        let mut gaps = Vec::new();
        while t < t0 + held {
            t += TICK;
            sup.step(t);
            let n = world.lock().unwrap().tries;
            if n != last_try.1 {
                gaps.push(t - last_try.0);
                last_try = (t, n);
            }
        }
        assert!(!sup.running() && sup.retrying(), "given up");
        assert!(gaps.iter().all(|&g| g >= RETRY_FIRST && g <= RETRY_PRESENT_MAX + TICK), "{gaps:?}");
        assert!(gaps[3..].iter().all(|&g| g >= RETRY_PRESENT_MAX), "{gaps:?}");
        let tries = world.lock().unwrap().tries;
        assert!(tries >= 3590 && tries <= 3605, "{tries} tries in 90 min");
        assert_eq!(sup.status.lock().unwrap().version, version, "the status was rewritten while nothing changed");
        let ev = take_events();
        assert_eq!(ev.iter().filter(|(k, _)| k == "open_failed").count(), 1);
        let logged = ev.iter().filter(|(k, _)| k == "reopen_failed").count();
        assert!(logged == 2 + tries as usize / 20, "{logged} of {tries} tries logged");
        assert!(ev.iter().all(|(_, d)| !d.contains("thread mode")), "{ev:?}");
        // Traktor quits just after a try: the sound is back within the cap
        let let_go = last_try.0 + TICK;
        world.lock().unwrap().busy = None;
        let back = until_back(&mut sup, last_try.0, let_go + Duration::from_secs(10)).expect("never came back");
        let reopen = back - let_go;
        assert!(reopen <= RETRY_PRESENT_MAX + TICK, "back {reopen:?} after the device was free");
        eprintln!("reopen after release (simulated clock): {reopen:?}");
        assert_eq!(world.lock().unwrap().opened, [hdmi], "nothing else was opened meanwhile");
        let ev = take_events();
        let done = ev.iter().find(|(k, _)| k == "device_reopened").expect("no device_reopened");
        assert!(done.1.contains("s without sound") && done.1.contains("the open took"), "{ev:?}");
    }

    #[test]
    fn nothing_busy_loops_while_no_device_opens() {
        // no device at all for ten minutes, stepped every millisecond: tries at most every 3 s
        take_events();
        let world = Arc::new(Mutex::new(World::default()));
        let (_link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world.clone()), rt);
        assert!(sup.open(Some("Xone:DB2".into()), None).is_err());
        let st = sup.status.lock().unwrap().clone();
        assert_eq!(st.description, "Waiting for Xone:DB2: not connected");
        let t0 = Instant::now();
        let mut t = t0;
        while t < t0 + Duration::from_secs(600) {
            t += Duration::from_millis(1);
            sup.step(t);
        }
        let tries = world.lock().unwrap().tries;
        // 1 + 4 while the wait grows (0.2 .. 1.6 s), then one each 3 s
        assert!(tries <= 6 + 600 / 3, "{tries} tries");
        assert_eq!(sup.status.lock().unwrap().version, st.version);
        let ev = take_events();
        assert!(ev.len() <= 1 + 2 + tries as usize / 20, "{} events: {ev:?}", ev.len());
        // it is plugged in: at the next try, within RETRY_MAX
        world.lock().unwrap().devices.push("Xone:DB2".into());
        let back = until_back(&mut sup, t, t + Duration::from_secs(10)).expect("not picked up") - t;
        assert!(back <= RETRY_MAX + TICK * 2, "{back:?}");
    }

    #[test]
    fn the_supervisor_thread_gets_the_sound_back_soon_after_the_device_is_free() {
        // the real loop on its own thread and the wall clock: the device is held at launch and
        // let go just after a try, the worst moment
        let hdmi = "Digital Audio (HDMI)";
        let world = Arc::new(Mutex::new(World { devices: vec![hdmi.into()], busy: Some(hdmi.into()), autoplay: true, ..Default::default() }));
        let (_link, rt) = rt::pair(Engine::new(48000.0));
        let sys = AudioSystem::start_with(Fake(world.clone()), rt);
        let e = sys.open(None, None).err().expect("opened a busy device");
        assert!(e.contains("-2004287478"), "{e}");
        assert!(sys.status.lock().unwrap().description.starts_with("Waiting for Digital Audio (HDMI): in use"));
        // the fifth try comes 2.9 s after the first (0.2, 0.6, 1.4, 2.9 s)
        let until = Instant::now() + Duration::from_secs(10);
        while world.lock().unwrap().tries < 5 {
            assert!(Instant::now() < until, "not tried again");
            std::thread::sleep(Duration::from_millis(1));
        }
        let freed = Instant::now();
        world.lock().unwrap().busy = None;
        let until = freed + Duration::from_secs(10);
        loop {
            let st = sys.status.lock().unwrap().clone();
            if st.connected && st.banner.is_none() {
                break;
            }
            assert!(Instant::now() < until, "never came back: {st:?}");
            std::thread::sleep(Duration::from_millis(1));
        }
        let took = freed.elapsed();
        eprintln!("reopen after release (supervisor thread, wall clock): {took:?}");
        assert!(took <= RETRY_PRESENT_MAX + Duration::from_millis(300), "back {took:?} after the device was free");
        assert_eq!(world.lock().unwrap().tries, 6);
        drop(sys);
    }

    #[cfg(windows)]
    mod windows_com {
        use super::super::*;
        use std::ffi::c_void;

        #[link(name = "ole32")]
        unsafe extern "system" {
            fn CoInitializeEx(reserved: *mut c_void, coinit: u32) -> i32;
            fn CoGetApartmentType(kind: *mut i32, qualifier: *mut i32) -> i32;
        }
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn TrySubmitThreadpoolCallback(cb: unsafe extern "system" fn(*mut c_void, *mut c_void), ctx: *mut c_void, env: *mut c_void) -> i32;
        }
        const APTTYPE_STA: i32 = 0;
        /// The process's first STA.
        const APTTYPE_MAINSTA: i32 = 3;
        const COINIT_MULTITHREADED: u32 = 0;

        fn apartment() -> i32 {
            let (mut k, mut q) = (-1, 0);
            // SAFETY: reads the calling thread's COM state into the two integers.
            unsafe { CoGetApartmentType(&mut k, &mut q) };
            k
        }

        #[test]
        fn the_driver_threads_are_single_threaded_apartments_that_cpal_leaves_alone() {
            std::thread::spawn(|| {
                let com = com::enter_sta();
                assert_eq!(com.hr, com::S_OK, "{}", com.describe());
                // cpal lists and reads the devices here (its own CoInitializeEx is then a no-op)
                let _ = list_devices("WASAPI");
                let _ = default_output(&host_named("WASAPI")).map(|d| d.default_output_config().is_ok());
                assert!([APTTYPE_STA, APTTYPE_MAINSTA].contains(&apartment()), "apartment type {}", apartment());
                assert_eq!(com::enter_sta().hr, com::S_FALSE);
            })
            .join()
            .unwrap();
            // a thread something else made an MTA first is told apart
            std::thread::spawn(|| {
                // SAFETY: COM initialisation of this thread.
                unsafe { CoInitializeEx(std::ptr::null_mut(), COINIT_MULTITHREADED) };
                let com = com::enter_sta();
                assert_eq!(com.hr, com::RPC_E_CHANGED_MODE);
                assert!(com.describe().contains("MTA"));
            })
            .join()
            .unwrap();
        }

        unsafe extern "system" fn make_sta(_instance: *mut c_void, ctx: *mut c_void) {
            // what cpal's device-notification callback does to the thread it is called on
            // SAFETY: COM initialisation of this pool thread; ctx is the test's Barrier.
            unsafe {
                CoInitializeEx(std::ptr::null_mut(), 0x2);
                (*(ctx as *const std::sync::Barrier)).wait();
            }
        }

        /// P2.G3: thread-pool threads left as STAs (by cpal's notification callback) make
        /// cpal's default-output handle fail with RPC_E_CHANGED_MODE; the device itself opens.
        /// No stream is started: only an IAudioClient is activated and its format read.
        #[test]
        fn the_default_output_opens_although_pool_threads_were_made_stas() {
            let host = host_named("WASAPI");
            if host.id().name() != "WASAPI" || host.default_output_device().is_none() {
                return;
            }
            let _com = com::enter_sta();
            // the default handle is used first, as it was before the device went: the pool
            // threads that serve its activations exist and are idle
            for _ in 0..5 {
                let _ = host.default_output_device().unwrap().default_output_config();
            }
            const N: usize = 64;
            let bar: &'static std::sync::Barrier = Box::leak(Box::new(std::sync::Barrier::new(N + 1)));
            for _ in 0..N {
                // SAFETY: the callback only initialises COM and waits on the leaked barrier.
                assert_ne!(unsafe { TrySubmitThreadpoolCallback(make_sta, bar as *const _ as *mut c_void, std::ptr::null_mut()) }, 0);
            }
            bar.wait();
            // (until the pool threads are idle again, ready for the next work item)
            std::thread::sleep(Duration::from_millis(100));
            // cpal's own handle goes through ActivateAudioInterfaceAsync on those threads
            // ... and fails as in the health log of P2.G3: "Failed to get audio client: Cannot
            // change thread mode after it is set. (os error -2147417850)"
            let handle = (0..5).map(|_| host.default_output_device().unwrap().default_output_config().map_err(|e| e.to_string())).find(|r| r.is_err());
            if let Some(Err(e)) = &handle {
                assert!(e.contains("-2147417850"), "{e}");
            }
            // the device it stands for is activated on this thread and opens every time
            for _ in 0..5 {
                let d = default_output(&host).expect("no default output");
                assert!(d.default_output_config().is_ok(), "the default output did not open");
            }
            assert!(handle.is_some(), "the STA pool threads no longer break cpal's default-output handle: the test does not show P2.G3 any more");
        }
    }

    /// The device watcher's source in the tests: named devices, counted reads, a stream that can
    /// be open, Windows' notification by hand.
    #[derive(Default)]
    struct FakeWatch {
        devices: Vec<(String, Vec<DevInfo>)>,
        open: bool,
        change: bool,
        names_read: u32,
        probes: u32,
        asio_reads: u32,
    }

    impl FakeWatch {
        fn new() -> FakeWatch {
            let mut w = FakeWatch::default();
            w.devices.push(("WASAPI".into(), vec![dev("WASAPI", "Speakers", 2), dev("WASAPI", "Headphones", 2)]));
            w.devices.push((ASIO.into(), vec![dev(ASIO, "XONE:DB2", 8)]));
            w
        }
        fn plug(&mut self, host: &str, d: DevInfo) {
            self.devices.iter_mut().find(|(h, _)| h == host).unwrap().1.push(d);
        }
    }

    fn dev(host: &str, name: &str, outputs: u16) -> DevInfo {
        DevInfo { host: host.into(), name: name.into(), outputs, rates: vec![44100, 48000], format: "f32".into(), buffer: None }
    }

    impl WatchSource for FakeWatch {
        fn names(&mut self, host: &str) -> Vec<String> {
            self.names_read += 1;
            self.devices.iter().find(|(h, _)| h == host).map(|(_, l)| l.iter().map(|d| d.name.clone()).collect()).unwrap_or_default()
        }
        fn probe(&mut self, host: &str) -> Vec<DevInfo> {
            if host == ASIO {
                self.asio_reads += 1;
            } else {
                self.probes += 1;
            }
            self.devices.iter().find(|(h, _)| h == host).map(|(_, l)| l.clone()).unwrap_or_default()
        }
        fn stream_open(&self) -> bool {
            self.open
        }
        fn changed(&mut self) -> bool {
            std::mem::take(&mut self.change)
        }
    }

    fn watch_events() -> Vec<String> {
        crate::health::take_events().into_iter().filter(|(k, _)| k == "device_watch").map(|(_, d)| d).collect()
    }

    /// Steps the watcher every 100 ms for `secs`; returns how many steps said the list changed.
    fn run_watch(core: &mut WatchCore, src: &mut FakeWatch, t: &mut Instant, secs: f64) -> usize {
        let mut n = 0;
        for _ in 0..(secs * 10.0).round() as usize {
            *t += Duration::from_millis(100);
            n += core.step(src, *t) as usize;
        }
        n
    }

    /// HV-221: the watcher sleeps until something is due (the registry look every 2 s, the settle
    /// after a notification, the stream check) instead of waking every 100 ms; HV-217: a
    /// notification or a new ASIO driver is an arrival, once.
    #[test]
    fn the_watcher_sleeps_until_something_is_due_and_reports_arrivals_once() {
        let _ = watch_events();
        let mut src = FakeWatch::new();
        let mut core = WatchCore::new(vec!["WASAPI".into(), ASIO.into()], false);
        let mut t = Instant::now();
        assert_eq!(core.wait(t), Duration::ZERO, "the first listing is due at once");
        assert!(core.step(&mut src, t));
        assert!(!core.take_arrival(), "the start is not an arrival");
        // quiet: the next look is the registry's, 2 s on, not 100 ms
        assert_eq!(core.wait(t), WATCH_EVERY);
        t += Duration::from_millis(500);
        assert_eq!(core.wait(t), WATCH_EVERY - Duration::from_millis(500));
        // a minute of waits as the thread does them: about 31 wakeups, not 600
        let mut wakes = 0;
        let end = t + Duration::from_secs(60);
        while t < end {
            t += core.wait(t).max(Duration::from_millis(20));
            core.step(&mut src, t);
            wakes += 1;
        }
        assert!(wakes <= 35, "{wakes} wakeups in a minute");
        assert!(!core.take_arrival());
        // Windows reports a change: the settle is waited for, the arrival told once
        src.change = true;
        core.step(&mut src, t);
        assert_eq!(core.wait(t), WATCH_SETTLE);
        assert!(core.take_arrival());
        assert!(!core.take_arrival(), "told twice");
        t += WATCH_SETTLE;
        assert!(core.step(&mut src, t));
        assert!(!core.take_arrival());
        // an ASIO driver that appears in the registry is an arrival too
        src.plug(ASIO, dev(ASIO, "Move", 2));
        t += WATCH_EVERY;
        assert!(core.step(&mut src, t));
        assert!(core.take_arrival());
        // a stream open with a listing owed: looked at often enough to hear it close
        src.open = true;
        src.change = true;
        core.step(&mut src, t);
        t += WATCH_SETTLE;
        core.step(&mut src, t);
        assert!(core.owed);
        assert_eq!(core.wait(t), Duration::from_millis(250));
        let _ = watch_events();
    }

    #[test]
    fn the_watcher_lists_at_the_start_and_then_only_when_windows_reports_a_change() {
        let _ = watch_events();
        let mut src = FakeWatch::new();
        let mut core = WatchCore::new(vec!["WASAPI".into(), ASIO.into()], false);
        let mut t = Instant::now();
        assert!(core.step(&mut src, t));
        assert_eq!(core.all().iter().map(|d| d.name.as_str()).collect::<Vec<_>>(), ["Speakers", "Headphones", "XONE:DB2"]);
        assert_eq!(src.probes, 1);
        let ev = watch_events();
        assert_eq!(ev.len(), 1, "{ev:?}");
        assert!(ev[0].starts_with("start: WASAPI 2, ASIO 1; formats read"), "{ev:?}");
        // a minute with nothing changing: no WASAPI listing at all (ASIO's registry as before,
        // nothing logged while it says the same)
        run_watch(&mut core, &mut src, &mut t, 60.0);
        assert_eq!((src.probes, src.names_read), (1, 0));
        assert!((25..=31).contains(&src.asio_reads), "{}", src.asio_reads);
        assert!(watch_events().is_empty());
        // a card plugged in: Windows' burst of notifications gives one listing
        src.plug("WASAPI", dev("WASAPI", "USB Audio", 4));
        src.change = true;
        t += Duration::from_millis(100);
        assert!(!core.step(&mut src, t), "listed before the burst settled");
        src.change = true;
        assert_eq!(run_watch(&mut core, &mut src, &mut t, 1.0), 1);
        assert_eq!(src.probes, 2);
        assert_eq!(core.all().iter().find(|d| d.name == "USB Audio").map(|d| d.outputs), Some(4));
        let ev = watch_events();
        assert_eq!(ev.len(), 1, "{ev:?}");
        assert!(ev[0].starts_with("Windows reported a device change: WASAPI 3, ASIO 1; formats read"), "{ev:?}");
        run_watch(&mut core, &mut src, &mut t, 10.0);
        assert_eq!(src.probes, 2);
    }

    #[test]
    fn the_watcher_probes_no_device_while_a_stream_is_open() {
        let _ = watch_events();
        let mut src = FakeWatch::new();
        let mut core = WatchCore::new(vec!["WASAPI".into(), ASIO.into()], false);
        let mut t = Instant::now();
        core.step(&mut src, t);
        let (probes, asio) = (src.probes, src.asio_reads);
        let _ = watch_events();
        // a 60 s play: nothing at all is read
        src.open = true;
        assert_eq!(run_watch(&mut core, &mut src, &mut t, 60.0), 0);
        assert_eq!((src.probes, src.asio_reads, src.names_read), (probes, asio, 0));
        assert!(watch_events().is_empty());
        // a device change during the play is only noted: nothing is read, not even names
        let before = core.all();
        src.plug("WASAPI", dev("WASAPI", "USB Audio", 4));
        src.devices[0].1.retain(|d| d.name != "Headphones");
        src.change = true;
        assert_eq!(run_watch(&mut core, &mut src, &mut t, 1.0), 1);
        assert_eq!((src.probes, src.asio_reads, src.names_read), (probes, asio, 0), "a device was read while a stream was open");
        assert_eq!(core.all(), before);
        let ev = watch_events();
        assert_eq!(ev.len(), 1, "{ev:?}");
        assert!(ev[0].contains("noted; the devices are listed when the stream closes"), "{ev:?}");
        // still playing: nothing more
        run_watch(&mut core, &mut src, &mut t, 10.0);
        assert_eq!((src.probes, src.names_read), (probes, 0));
        // the stream closes: the formats are read then, once
        src.open = false;
        assert_eq!(run_watch(&mut core, &mut src, &mut t, 0.1), 1);
        assert_eq!(src.probes, probes + 1);
        assert_eq!(core.all()[1], dev("WASAPI", "USB Audio", 4));
        let ev = watch_events();
        assert_eq!(ev.len(), 1, "{ev:?}");
        assert!(ev[0].starts_with("the stream closed"), "{ev:?}");
        run_watch(&mut core, &mut src, &mut t, 10.0);
        assert_eq!(src.probes, probes + 1);
    }

    #[test]
    fn without_windows_notifications_the_watcher_looks_on_a_timer_only_while_nothing_plays() {
        let _ = watch_events();
        let mut src = FakeWatch::new();
        let mut core = WatchCore::new(vec!["WASAPI".into(), ASIO.into()], true);
        let mut t = Instant::now();
        core.step(&mut src, t);
        run_watch(&mut core, &mut src, &mut t, 10.0);
        assert!((5..=6).contains(&src.probes), "{}", src.probes);
        // the same list: nothing logged or sent
        assert_eq!(watch_events().len(), 1);
        let probes = src.probes;
        src.open = true;
        src.plug("WASAPI", dev("WASAPI", "USB Audio", 4));
        assert_eq!(run_watch(&mut core, &mut src, &mut t, 60.0), 0);
        assert_eq!((src.probes, src.names_read), (probes, 0));
        src.open = false;
        assert_eq!(run_watch(&mut core, &mut src, &mut t, 2.1), 1);
        assert!(core.all().iter().any(|d| d.name == "USB Audio"));
        assert!(watch_events()[0].starts_with("looked again"));
    }
}
