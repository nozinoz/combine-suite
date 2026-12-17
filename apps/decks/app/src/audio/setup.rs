use super::*;

// ---- Audio Setup: driver, device, sample rate, latency -----------------------------------------

/// Preferences > Audio Setup > Driver: the sound system by name ("ASIO", "WASAPI"); empty = the
/// system default. ASIO is there only in builds with the `asio` feature.
pub(crate) static DRIVER: Mutex<String> = Mutex::new(String::new());/// Preferences > Audio Setup > Latency: buffer frames asked of the driver (0 = its own). ASIO
/// drivers like the Xone:DB2's fix the buffer in their own control panel.
pub(crate) static PREF_BUFFER: AtomicU32 = AtomicU32::new(0);
/// ASIO loads one driver per process: the stream's open, the control panel and a stream's
/// teardown take turns with it (HV-063: listing loads no driver at all, `asio_names`).
pub(crate) static ASIO_LOCK: Mutex<()> = Mutex::new(());pub(crate) static ASIO_OPEN: AtomicBool = AtomicBool::new(false);/// An ASIO stream is being stopped on the teardown thread. Its driver is not loaded again (no
/// listing, no open) until that is done: ASIO has one driver per process, and loading one would
/// unload the driver a stuck ASIOStop or ASIOExit is still inside. Stays set while the driver
/// does not let go.
pub(crate) static ASIO_CLOSING: AtomicBool = AtomicBool::new(false);/// HV-060: the ASIO driver's control panel is open (`Backend::open_control_panel`): its driver is
/// loaded on the supervisor thread for it, and nothing else lists or opens ASIO until it closes.
pub(crate) static ASIO_PANEL: AtomicBool = AtomicBool::new(false);pub const ASIO: &str = "ASIO";

/// HV-063: the ASIO drivers as listed last (`asio_names`), in the registry's order: what every
/// lookup gets while an ASIO stream (or the driver's control panel) is open.
pub(crate) static ASIO_LAST: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// HV-063, tests: a made-up registry in place of Windows' own.
#[cfg(test)]
pub(crate) static TEST_REG: Mutex<Option<Arc<crate::sys::FakeReg>>> = Mutex::new(None);
/// HV-034, the ignored test on the real sound card only: with no made-up registry, Windows' own
/// is read (otherwise a test lists no ASIO driver at all).
#[cfg(test)]
pub(crate) static REAL_REG: AtomicBool = AtomicBool::new(false);
/// HV-063: how often an ASIO driver was loaded to look at it (`asio_device`: the stream's open
/// and the control panel, nothing else; HV-034: not a reopen that uses the kept driver).
pub(crate) static ASIO_LOADS: AtomicU32 = AtomicU32::new(0);
/// The installed ASIO drivers' names, from the registry only (HKLM\SOFTWARE\ASIO: no driver is
/// loaded, so nothing reaches a driver another program, or Harvesta itself, is playing through).
/// HV-032/063: while an ASIO stream is open not even the registry is read; the last listing is
/// served.
pub(crate) fn asio_names() -> Vec<String> {    if ASIO_OPEN.load(Acquire) {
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
pub(crate) const ASIO_CAPS_FILE: &str = "asio-devices.txt";
/// `AsioCaps` by driver name, read from `ASIO_CAPS_FILE` when first asked for.
pub(crate) static ASIO_CAPS: Mutex<Option<Vec<(String, AsioCaps)>>> = Mutex::new(None);
/// One line per driver: `name<TAB>outputs<TAB>inputs<TAB>rate<TAB>rates,...<TAB>format<TAB>min-max`
/// (buffer "-" = not said).
pub(crate) fn caps_text(all: &[(String, AsioCaps)]) -> String {    let mut out = String::new();
    for (name, c) in all {
        let rates: Vec<String> = c.rates.iter().map(|r| r.to_string()).collect();
        let buffer = c.buffer.map(|(a, b)| format!("{a}-{b}")).unwrap_or_else(|| "-".into());
        out.push_str(&format!("{name}\t{}\t{}\t{}\t{}\t{}\t{buffer}\n", c.outputs, c.inputs, c.rate, rates.join(","), c.format));
    }
    out
}

/// `caps_text` read back; a line that does not read is left out.
pub(crate) fn caps_parse(text: &str) -> Vec<(String, AsioCaps)> {    text.lines()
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

pub(crate) fn with_caps<R>(f: impl FnOnce(&mut Vec<(String, AsioCaps)>) -> R) -> R {    let mut g = ASIO_CAPS.lock().unwrap_or_else(|e| e.into_inner());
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
pub(crate) fn remember_asio_caps(name: &str, caps: AsioCaps) {    let text = with_caps(|all| {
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
pub(crate) fn asio_info(name: &str) -> DevInfo {    let c = asio_caps(name);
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
pub(crate) fn asio_target(names: &[String], name: Option<&str>) -> Option<String> {    if let Some(n) = name {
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
pub(crate) fn asio_device(host: &cpal::Host, name: &str, order: &[String]) -> Result<(cpal::OutputDevices<cpal::Devices>, cpal::Device), String> {    ASIO_LOADS.fetch_add(1, Relaxed);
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
pub(crate) struct KeepKey {    pub(crate) name: String,    pub(crate) rate: u32,    pub(crate) buffer: u32,}

/// HV-034: the ASIO driver kept loaded between reopens of the same device. Loading and unloading
/// it at every reopen (HV-063 did, once per stream) left one Event handle of the Xone:DB2's
/// driver behind each time: +195 over 200 reopens. The hold goes (the driver's ASIOExit) when an
/// open asks for something else, after a failed open, when the device is gone from USB, before
/// its USB port or device is restarted, for the control panel and when the app closes.
pub(crate) struct DriverKeep<T> {    pub(crate) held: Option<(KeepKey, T)>,}

impl<T> Default for DriverKeep<T> {
    fn default() -> Self {
        DriverKeep { held: None }
    }
}

impl<T> DriverKeep<T> {
    /// The hold kept for `key`, taken out; one kept for anything else is let go here (before the
    /// open loads another driver: ASIO has one per process).
    pub(crate) fn take_for(&mut self, key: &KeepKey) -> Option<T> {
        match self.held.take() {
            Some((k, t)) if k == *key => Some(t),
            _ => None,
        }
    }

    pub(crate) fn keep(&mut self, key: KeepKey, t: T) {
        self.held = Some((key, t));
    }

    /// The kept driver, taken out to be let go.
    pub(crate) fn release(&mut self) -> Option<T> {
        self.held.take().map(|(_, t)| t)
    }
}

/// HV-034: a loaded ASIO driver: the listing stopped at its device (it keeps the driver loaded,
/// `asio_device`) and the device.
pub(crate) struct AsioHold {    pub(crate) _listing: cpal::OutputDevices<cpal::Devices>,    pub(crate) dev: cpal::Device,}

// SAFETY: made, used and dropped on the audio supervisor thread, where the driver was loaded (the
// backend lives there), like `PanelHold`.
unsafe impl Send for AsioHold {}

/// A turn with the drivers of `host`: `Some(None)` for other sound systems, `Some(guard)` for
/// ASIO, None while an ASIO stream is still being stopped or the driver's control panel is open.
/// Never waits on a stuck driver.
pub(crate) fn asio_turn(host: &str) -> Option<Option<MutexGuard<'static, ()>>> {    if host != ASIO {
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
pub(crate) fn host_named(name: &str) -> cpal::Host {    cpal::available_hosts()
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
pub(crate) fn rates_of(ranges: &[cpal::SupportedStreamConfigRange]) -> Vec<u32> {    [44100u32, 48000, 88200, 96000, 176400, 192000]
        .into_iter()
        .filter(|&s| ranges.iter().any(|r| r.channels() >= 2 && r.min_sample_rate() <= s && s <= r.max_sample_rate()))
        .collect()
}

pub(crate) fn info_of(host: &str, d: &cpal::Device) -> Option<DevInfo> {    let name = d.description().ok()?.name().to_string();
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
pub(crate) fn asio_offered() -> bool {    cfg!(test) || drivers().iter().any(|d| d == ASIO)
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

pub(crate) fn default_output_label_on(h: &str) -> Option<String> {    if h == ASIO {
        return asio_names().into_iter().next().map(|n| format!("{n} ({ASIO})"));
    }
    let host = host_named(h);
    let dev = default_output(&host)?;
    let name = dev.description().ok()?.name().to_string();
    Some(format!("{name} ({})", host.id().name()))
}

/// Preferences > Audio Setup > Sample Rate: 0 = the device's own rate.
pub(crate) static PREF_RATE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);/// Preferences > Audio Setup > Built-in Soundcard: the output used when the chosen Audio Device
/// is not there (manual: "fallback sound card used if the main device is removed").
pub(crate) static FALLBACK: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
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

pub(crate) fn supported_rates_on(h: &str, name: Option<&str>) -> Vec<u32> {    if h == ASIO {
        return asio_target(&asio_names(), name).and_then(|n| asio_caps(&n)).map(|c| c.rates).unwrap_or_default();
    }
    let Some(dev) = find_device(&host_named(h), name) else { return Vec::new() };
    let Ok(ranges) = dev.supported_output_configs() else { return Vec::new() };
    rates_of(&ranges.collect::<Vec<_>>())
}

/// A system (not ASIO) output by name.
pub(crate) fn named_device(host: &cpal::Host, n: &str) -> Option<cpal::Device> {    let is = |d: &cpal::Device| d.description().map(|x| x.name() == n).unwrap_or(false);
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
pub(crate) fn default_output(host: &cpal::Host) -> Option<cpal::Device> {    if host.id().name() == ASIO {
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
pub(crate) fn find_device(host: &cpal::Host, name: Option<&str>) -> Option<cpal::Device> {    if let Some(n) = name {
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

pub(crate) fn probe_rate_on(h: &str, name: Option<&str>) -> Option<f32> {    let want = preferred_rate();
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
pub(crate) fn has_device_on(h: &str, name: &str) -> bool {    if h == ASIO {
        return asio_names().iter().any(|n| n == name);
    }
    named_device(&host_named(h), name).is_some()
}

/// The output used when none is chosen (for ASIO: the first installed driver).
pub(crate) fn default_name_on(h: &str) -> Option<String> {    if h == ASIO {
        return asio_names().into_iter().next();
    }
    let dev = default_output(&host_named(h))?;
    dev.description().ok().map(|d| d.name().to_string())
}

/// cpal's error as text, with its kind when that says more than Windows' number (`reason_text`
/// reads it).
pub(crate) fn err_text(e: cpal::Error) -> String {    match e.kind() {
        cpal::ErrorKind::DeviceBusy => format!("{e} [device busy]"),
        cpal::ErrorKind::DeviceNotAvailable => format!("{e} [device not available]"),
        _ => e.to_string(),
    }
}

/// Build an output stream that calls `fill` with f32 samples. The conversion buffer is made
/// here, at its largest size, so the callback never allocates.
pub(crate) fn build<T>(    dev: &cpal::Device,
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

pub(crate) fn build_any(    dev: &cpal::Device,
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
pub(crate) fn open_capture(dev: &cpal::Device, first: usize, rate: u32, buffer: cpal::BufferSize) -> Result<(cpal::Stream, rtrb::Consumer<f32>), String> {    let def = dev.default_input_config().map_err(err_text)?;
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
pub(crate) fn open_phones(name: Option<&str>, rate: u32) -> Result<(cpal::Device, cpal::SampleFormat, cpal::StreamConfig), String> {    let dev = find_device(&cpal::default_host(), name).ok_or("headphone device not found")?;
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

