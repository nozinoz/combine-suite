//! Small system queries for the header: battery state (Windows GetSystemPowerStatus) and the
//! kind of sound device (built-in or external).

/// Battery state for the header's battery indicator (manual 664-665).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Battery {
    /// A power supply is connected.
    pub ac: bool,
    /// Charge in percent, if the computer has a battery.
    pub percent: Option<u8>,
}

/// The battery runs low below this charge (the indicator turns red; **estimated**).
pub const BATTERY_LOW: u8 = 20;

#[cfg(windows)]
pub fn battery() -> Option<Battery> {
    #[repr(C)]
    #[derive(Default)]
    struct SystemPowerStatus {
        ac_line_status: u8,
        battery_flag: u8,
        battery_life_percent: u8,
        system_status_flag: u8,
        battery_life_time: u32,
        battery_full_life_time: u32,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetSystemPowerStatus(s: *mut SystemPowerStatus) -> i32;
    }
    let mut s = SystemPowerStatus::default();
    // SAFETY: GetSystemPowerStatus only fills the struct it is given.
    if unsafe { GetSystemPowerStatus(&mut s) } == 0 {
        return None;
    }
    // battery flag 128 = no system battery, 255 = unknown
    let has_battery = s.battery_flag != 128 && s.battery_flag != 255 && s.battery_life_percent <= 100;
    Some(Battery { ac: s.ac_line_status == 1, percent: has_battery.then_some(s.battery_life_percent) })
}

#[cfg(not(windows))]
pub fn battery() -> Option<Battery> {
    None
}

// ---- USB and MIDI presence (header controller / MIDI indicators) -------------------------------

/// Counts the USB instance ids that belong to the device `vid:pid` itself. Composite interfaces
/// (`USB\VID_xxxx&PID_xxxx&MI_00\...`) are children of the same device and do not count.
pub fn count_usb_ids<S: AsRef<str>>(ids: &[S], vid: u16, pid: u16) -> usize {
    let prefix = format!("USB\\VID_{vid:04X}&PID_{pid:04X}\\");
    ids.iter().filter(|i| i.as_ref().to_ascii_uppercase().starts_with(&prefix)).count()
}

/// Counts the USB devices of the vendor `vid` (any product), composite interfaces not counted.
#[cfg(test)]
pub fn count_usb_vendor<S: AsRef<str>>(ids: &[S], vid: u16) -> usize {
    let prefix = format!("USB\\VID_{vid:04X}&PID_");
    ids.iter()
        .map(|i| i.as_ref().to_ascii_uppercase())
        .filter(|i| i.starts_with(&prefix) && i.split('\\').nth(1).is_some_and(|hw| !hw.contains("&MI_")))
        .count()
}

/// How many devices with this USB id are plugged in (SetupAPI, no device is opened). `None` when
/// the query fails or the platform has no such query.
pub fn usb_device_count(vid: u16, pid: u16) -> Option<usize> {
    usb_instance_ids().map(|ids| count_usb_ids(&ids, vid, pid))
}

/// The instance ids of the USB devices plugged in (`USB\VID_17CC&PID_2305\...`).
#[cfg(windows)]
pub fn usb_instance_ids() -> Option<Vec<String>> {
    #[repr(C)]
    struct DevInfoData {
        cb_size: u32,
        class_guid: [u8; 16],
        dev_inst: u32,
        reserved: usize,
    }
    #[link(name = "setupapi")]
    unsafe extern "system" {
        fn SetupDiGetClassDevsW(class: *const u8, enumerator: *const u16, hwnd: isize, flags: u32) -> isize;
        fn SetupDiEnumDeviceInfo(set: isize, index: u32, data: *mut DevInfoData) -> i32;
        fn SetupDiGetDeviceInstanceIdW(set: isize, data: *mut DevInfoData, buf: *mut u16, len: u32, required: *mut u32) -> i32;
        fn SetupDiDestroyDeviceInfoList(set: isize) -> i32;
    }
    const DIGCF_PRESENT: u32 = 2;
    const DIGCF_ALLCLASSES: u32 = 4;
    let usb: Vec<u16> = "USB\0".encode_utf16().collect();
    // SAFETY: plain SetupAPI enumeration; every pointer is valid for the call and the list is
    // destroyed before returning.
    unsafe {
        let set = SetupDiGetClassDevsW(std::ptr::null(), usb.as_ptr(), 0, DIGCF_PRESENT | DIGCF_ALLCLASSES);
        if set == -1 {
            return None;
        }
        let mut ids = Vec::new();
        let mut i = 0;
        loop {
            let mut d = DevInfoData { cb_size: std::mem::size_of::<DevInfoData>() as u32, class_guid: [0; 16], dev_inst: 0, reserved: 0 };
            if SetupDiEnumDeviceInfo(set, i, &mut d) == 0 {
                break;
            }
            i += 1;
            let mut buf = [0u16; 260];
            let mut need = 0u32;
            if SetupDiGetDeviceInstanceIdW(set, &mut d, buf.as_mut_ptr(), buf.len() as u32, &mut need) != 0 {
                let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
                ids.push(String::from_utf16_lossy(&buf[..n]));
            }
        }
        SetupDiDestroyDeviceInfoList(set);
        Some(ids)
    }
}

#[cfg(not(windows))]
pub fn usb_instance_ids() -> Option<Vec<String>> {
    None
}

/// Names of the MIDI input devices (winmm; asking for names opens nothing).
#[cfg(windows)]
pub fn midi_in_names() -> Vec<String> {
    #[repr(C)]
    struct MidiInCaps {
        mid: u16,
        pid: u16,
        driver_version: u32,
        name: [u16; 32],
        support: u32,
    }
    #[link(name = "winmm")]
    unsafe extern "system" {
        fn midiInGetNumDevs() -> u32;
        fn midiInGetDevCapsW(id: usize, caps: *mut MidiInCaps, size: u32) -> u32;
    }
    // SAFETY: both calls only read device tables and fill the struct they are given.
    unsafe {
        (0..midiInGetNumDevs() as usize)
            .filter_map(|i| {
                let mut c = MidiInCaps { mid: 0, pid: 0, driver_version: 0, name: [0; 32], support: 0 };
                if midiInGetDevCapsW(i, &mut c, std::mem::size_of::<MidiInCaps>() as u32) != 0 {
                    return None;
                }
                let n = c.name.iter().position(|&x| x == 0).unwrap_or(c.name.len());
                Some(String::from_utf16_lossy(&c.name[..n]))
            })
            .collect()
    }
}

#[cfg(not(windows))]
pub fn midi_in_names() -> Vec<String> {
    Vec::new()
}

// ---- clock format (header clock) -----------------------------------------------------------------

/// The operating system's short time format, reduced to what the header clock needs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TimeFmt {
    pub h24: bool,
    /// The hour has a leading zero ("09:45" / "09:45 PM").
    pub lead_zero: bool,
    pub am: String,
    pub pm: String,
}

impl Default for TimeFmt {
    fn default() -> Self {
        TimeFmt { h24: true, lead_zero: true, am: "AM".into(), pm: "PM".into() }
    }
}

impl TimeFmt {
    /// Reads a Windows short time pattern such as "h:mm tt" or "HH:mm".
    pub fn from_pattern(pattern: &str, am: &str, pm: &str) -> TimeFmt {
        TimeFmt {
            h24: pattern.contains('H'),
            lead_zero: pattern.contains("HH") || pattern.contains("hh"),
            am: if am.is_empty() { "AM".into() } else { am.into() },
            pm: if pm.is_empty() { "PM".into() } else { pm.into() },
        }
    }
    pub fn format(&self, h: u32, mi: u32) -> String {
        if self.h24 {
            return if self.lead_zero { format!("{h:02}:{mi:02}") } else { format!("{h}:{mi:02}") };
        }
        let h12 = match h % 12 {
            0 => 12,
            x => x,
        };
        let mark = if h % 24 < 12 { &self.am } else { &self.pm };
        if self.lead_zero { format!("{h12:02}:{mi:02} {mark}") } else { format!("{h12}:{mi:02} {mark}") }
    }
}

#[cfg(windows)]
fn locale_string(kind: u32) -> Option<String> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetLocaleInfoEx(name: *const u16, kind: u32, buf: *mut u16, len: i32) -> i32;
    }
    let mut buf = [0u16; 80];
    // SAFETY: a null name selects the user's locale; the buffer length is passed along.
    let n = unsafe { GetLocaleInfoEx(std::ptr::null(), kind, buf.as_mut_ptr(), buf.len() as i32) };
    (n > 1).then(|| String::from_utf16_lossy(&buf[..(n - 1) as usize]))
}

/// The user's time format (LOCALE_SSHORTTIME, LOCALE_S1159, LOCALE_S2359), read once.
pub fn time_fmt() -> &'static TimeFmt {
    static FMT: std::sync::OnceLock<TimeFmt> = std::sync::OnceLock::new();
    FMT.get_or_init(|| {
        #[cfg(windows)]
        {
            if let Some(p) = locale_string(0x79) {
                let am = locale_string(0x28).unwrap_or_default();
                let pm = locale_string(0x29).unwrap_or_default();
                return TimeFmt::from_pattern(&p, &am, &pm);
            }
        }
        TimeFmt::default()
    })
}

/// Audio indicator colour (manual 650-652): blue for an external audio interface, orange for the
/// computer's built-in sound card, red for none. Built-in is told from the device name
/// (**estimated** word list).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum AudioKind {
    External,
    BuiltIn,
    None,
}
pub fn audio_kind(connected: bool, device: &str) -> AudioKind {
    if !connected {
        return AudioKind::None;
    }
    let n = device.to_lowercase();
    const BUILT_IN: [&str; 9] = ["realtek", "high definition audio", "built-in", "conexant", "intel", "speakers (", "lautsprecher", "smart sound", "laptop"];
    if BUILT_IN.iter().any(|w| n.contains(w)) { AudioKind::BuiltIn } else { AudioKind::External }
}

/// The processors' clocks now (MHz): the mean current clock, the mean limit Windows allows and the
/// highest maximum, over all logical processors (`CallNtPowerInformation`, ProcessorInformation).
/// For the stems bench: is a separation held back by the clock (heat, power limit)?
#[cfg(windows)]
pub fn cpu_clocks_mhz() -> Option<(u32, u32, u32)> {
    #[link(name = "powrprof")]
    unsafe extern "system" {
        fn CallNtPowerInformation(level: i32, input: *const u8, input_len: u32, output: *mut u8, output_len: u32) -> i32;
    }
    // PROCESSOR_POWER_INFORMATION: Number, MaxMhz, CurrentMhz, MhzLimit, MaxIdleState, CurrentIdleState
    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct Info {
        number: u32,
        max: u32,
        current: u32,
        limit: u32,
        _idle: [u32; 2],
    }
    let n = std::thread::available_parallelism().map_or(1, |n| n.get());
    let mut v = vec![Info::default(); n];
    // SAFETY: the buffer is `n` structs of the documented layout and its size is passed
    let status = unsafe { CallNtPowerInformation(11, std::ptr::null(), 0, v.as_mut_ptr() as *mut u8, (n * std::mem::size_of::<Info>()) as u32) };
    if status != 0 {
        return None;
    }
    let (mut cur, mut lim, mut max) = (0u64, 0u64, 0u32);
    for i in &v {
        cur += i.current as u64;
        lim += i.limit as u64;
        max = max.max(i.max);
    }
    Some(((cur / n as u64) as u32, (lim / n as u64) as u32, max))
}

#[cfg(not(windows))]
pub fn cpu_clocks_mhz() -> Option<(u32, u32, u32)> {
    None
}

/// HV-139: is the processor really held back? Judged from the MEASURED clock (`ClockQuery`), not from `CallNtPowerInformation`'s limit: on the
/// Yoga (i7-8550U, 1.8 GHz base, 4.0 GHz turbo) that limit reads 1792 of 1992 MHz at idle and at 97 C while the measured clock runs at
/// 2.5 to 3.4 GHz. Held back = the processors are working hard (busy at least `busy_min` percent), the measured clock is under 90 % of the
/// base clock (a loaded processor at turbo is far above it), and the computer is not known to be cool (a power plan that caps the maximum
/// state is the user's setting, not heat).
pub fn clock_held_back(measured_mhz: u32, base_mhz: u32, busy_pct: Option<f32>, temp_c: Option<f32>, cool_c: f32) -> bool {
    base_mhz > 0 && measured_mhz > 0 && busy_pct.is_some_and(|b| b >= 70.0) && (measured_mhz as f64) < base_mhz as f64 * 0.9 && temp_c.is_none_or(|c| c >= cool_c)
}

/// HV-139: the hottest thermal zone in degrees C, from Windows' own performance counter `Thermal Zone Information` (ACPI thermal zones:
/// no vendor software, no administrator rights). Kept open between reads. None: the computer has no such counter or no reading.
#[cfg(windows)]
pub struct ThermalQuery {
    query: isize,
    counter: isize,
}

#[cfg(windows)]
mod pdh {
    #[link(name = "pdh")]
    unsafe extern "system" {
        pub fn PdhOpenQueryW(source: *const u16, user: usize, query: *mut isize) -> u32;
        pub fn PdhAddEnglishCounterW(query: isize, path: *const u16, user: usize, counter: *mut isize) -> u32;
        pub fn PdhCollectQueryData(query: isize) -> u32;
        pub fn PdhGetFormattedCounterValue(counter: isize, format: u32, kind: *mut u32, value: *mut u8) -> u32;
        pub fn PdhGetFormattedCounterArrayW(counter: isize, format: u32, size: *mut u32, count: *mut u32, buf: *mut u8) -> u32;
        pub fn PdhCloseQuery(query: isize) -> u32;
    }
    pub const PDH_FMT_DOUBLE: u32 = 0x200;
    pub const PDH_MORE_DATA: u32 = 0x800007D2;
}

#[cfg(windows)]
impl ThermalQuery {
    pub fn open() -> Option<ThermalQuery> {
        let path: Vec<u16> = "\\Thermal Zone Information(*)\\Temperature".encode_utf16().chain(Some(0)).collect();
        let (mut q, mut c) = (0isize, 0isize);
        // SAFETY: the out parameters are locals; the path is NUL-terminated; the query is closed in Drop.
        unsafe {
            if pdh::PdhOpenQueryW(std::ptr::null(), 0, &mut q) != 0 {
                return None;
            }
            if pdh::PdhAddEnglishCounterW(q, path.as_ptr(), 0, &mut c) != 0 {
                pdh::PdhCloseQuery(q);
                return None;
            }
            pdh::PdhCollectQueryData(q);
        }
        Some(ThermalQuery { query: q, counter: c })
    }

    /// The hottest zone now, in degrees C (the counter is in kelvin); None when no zone reports a believable value.
    pub fn read_c(&mut self) -> Option<f32> {
        // SAFETY: the buffer is the size Windows asked for and holds PDH_FMT_COUNTERVALUE_ITEM_W records (name pointer, status, double) which are read before it is dropped.
        unsafe {
            if pdh::PdhCollectQueryData(self.query) != 0 {
                return None;
            }
            let (mut size, mut count) = (0u32, 0u32);
            let r = pdh::PdhGetFormattedCounterArrayW(self.counter, pdh::PDH_FMT_DOUBLE, &mut size, &mut count, std::ptr::null_mut());
            if r != pdh::PDH_MORE_DATA || size == 0 {
                return None;
            }
            let mut buf = vec![0u64; (size as usize).div_ceil(8)];
            if pdh::PdhGetFormattedCounterArrayW(self.counter, pdh::PDH_FMT_DOUBLE, &mut size, &mut count, buf.as_mut_ptr().cast()) != 0 {
                return None;
            }
            // PDH_FMT_COUNTERVALUE_ITEM_W: name pointer (8), CStatus (4, padded to 8), the double (8): 24 bytes
            let items = buf.as_ptr() as *const u8;
            let mut hottest: Option<f32> = None;
            for i in 0..count as usize {
                let rec = items.add(i * 24);
                let status = *(rec.add(8) as *const u32);
                let kelvin = *(rec.add(16) as *const f64);
                let c = (kelvin - 273.15) as f32;
                if status == 0 && kelvin_is_believable(c) {
                    hottest = Some(hottest.map_or(c, |h| h.max(c)));
                }
            }
            hottest
        }
    }
}

#[cfg(windows)]
impl Drop for ThermalQuery {
    fn drop(&mut self) {
        // SAFETY: the query was opened by `open` and is closed once.
        unsafe {
            pdh::PdhCloseQuery(self.query);
        }
    }
}

/// HV-139: the processors' MEASURED clock in MHz: Windows' own `% Processor Performance` counter (the actual speed over the time between two
/// reads, as a share of the base clock) times the base clock (`Processor Frequency`). `CallNtPowerInformation`'s "current" clock only echoes
/// the limit on some computers (the Yoga: 1792 at idle and under load), so it is not an independent reading. Kept open between reads; the
/// first read has nothing to compare with and gives None.
#[cfg(windows)]
pub struct ClockQuery {
    query: isize,
    perf: isize,
    base: isize,
}

#[cfg(windows)]
impl ClockQuery {
    pub fn open() -> Option<ClockQuery> {
        let w = |t: &str| -> Vec<u16> { t.encode_utf16().chain(Some(0)).collect() };
        let (mut q, mut perf, mut base) = (0isize, 0isize, 0isize);
        // SAFETY: the out parameters are locals; the paths are NUL-terminated; the query is closed in Drop (or here on failure).
        unsafe {
            if pdh::PdhOpenQueryW(std::ptr::null(), 0, &mut q) != 0 {
                return None;
            }
            if pdh::PdhAddEnglishCounterW(q, w(r"\Processor Information(_Total)\% Processor Performance").as_ptr(), 0, &mut perf) != 0 {
                pdh::PdhCloseQuery(q);
                return None;
            }
            // the base clock is optional: without it the caller's maximum is used
            if pdh::PdhAddEnglishCounterW(q, w(r"\Processor Information(_Total)\Processor Frequency").as_ptr(), 0, &mut base) != 0 {
                base = 0;
            }
            pdh::PdhCollectQueryData(q);
        }
        Some(ClockQuery { query: q, perf, base })
    }

    fn value(&self, counter: isize) -> Option<f64> {
        let mut kind = 0u32;
        // PDH_FMT_COUNTERVALUE: CStatus (4, padded to 8), the double (8)
        let mut out = [0u64; 2];
        // SAFETY: `out` is 16 bytes, the size of PDH_FMT_COUNTERVALUE; the counter belongs to this open query.
        unsafe {
            if pdh::PdhGetFormattedCounterValue(counter, pdh::PDH_FMT_DOUBLE, &mut kind, out.as_mut_ptr().cast()) != 0 {
                return None;
            }
            let p = out.as_ptr() as *const u8;
            if *(p as *const u32) != 0 {
                return None;
            }
            Some(*(p.add(8) as *const f64))
        }
    }

    /// The measured clock now and the base clock it is a share of, in MHz. `fallback_base`: the base clock to use when Windows does not give one (the maximum from `cpu_clocks_mhz`).
    pub fn read_mhz(&mut self, fallback_base: u32) -> Option<(u32, u32)> {
        // SAFETY: the query is open.
        if unsafe { pdh::PdhCollectQueryData(self.query) } != 0 {
            return None;
        }
        let perf = self.value(self.perf)?;
        let base = if self.base != 0 { self.value(self.base).filter(|b| *b > 100.0) } else { None }.unwrap_or(fallback_base as f64);
        clock_from_performance(perf, base).map(|m| (m, base.round() as u32))
    }
}

#[cfg(windows)]
impl Drop for ClockQuery {
    fn drop(&mut self) {
        // SAFETY: the query was opened by `open` and is closed once.
        unsafe {
            pdh::PdhCloseQuery(self.query);
        }
    }
}

/// `% Processor Performance` (100 = the base clock, more in turbo) and the base clock in MHz -> the clock in MHz. None for no believable number.
pub fn clock_from_performance(percent: f64, base_mhz: f64) -> Option<u32> {
    (percent.is_finite() && percent > 0.0 && percent < 1000.0 && base_mhz > 100.0).then(|| (percent / 100.0 * base_mhz).round() as u32)
}

/// HV-139: how busy the processors are, in percent over the time between two reads (GetSystemTimes: idle, kernel (which includes idle) and
/// user times of all processors). The first read has nothing to compare with and gives None.
#[cfg(windows)]
#[derive(Default)]
pub struct CpuLoad {
    prev: Option<(u64, u64, u64)>,
}

#[cfg(windows)]
impl CpuLoad {
    pub fn read(&mut self) -> Option<f32> {
        #[repr(C)]
        #[derive(Default, Clone, Copy)]
        struct FileTime {
            low: u32,
            high: u32,
        }
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetSystemTimes(idle: *mut FileTime, kernel: *mut FileTime, user: *mut FileTime) -> i32;
        }
        let (mut i, mut k, mut u) = (FileTime::default(), FileTime::default(), FileTime::default());
        // SAFETY: GetSystemTimes only fills the three structs it is given.
        if unsafe { GetSystemTimes(&mut i, &mut k, &mut u) } == 0 {
            return None;
        }
        let t = |f: FileTime| ((f.high as u64) << 32) | f.low as u64;
        let now = (t(i), t(k), t(u));
        let prev = self.prev.replace(now)?;
        Some(busy_percent(now.0.saturating_sub(prev.0), now.1.saturating_sub(prev.1), now.2.saturating_sub(prev.2)))
    }
}

#[cfg(not(windows))]
#[derive(Default)]
pub struct CpuLoad;

#[cfg(not(windows))]
impl CpuLoad {
    pub fn read(&mut self) -> Option<f32> {
        None
    }
}

/// The busy percentage from the idle, kernel (idle included) and user time that passed.
pub fn busy_percent(idle: u64, kernel: u64, user: u64) -> f32 {
    let total = kernel + user;
    if total == 0 {
        return 0.0;
    }
    (100.0 * total.saturating_sub(idle) as f64 / total as f64).clamp(0.0, 100.0) as f32
}

/// A thermal zone value that can be a real CPU-area temperature (a zone stuck at 0 K or at a few hundred degrees is not).
pub fn kelvin_is_believable(c: f32) -> bool {
    c.is_finite() && (15.0..=125.0).contains(&c)
}

#[cfg(not(windows))]
pub struct ThermalQuery;

#[cfg(not(windows))]
impl ThermalQuery {
    pub fn open() -> Option<ThermalQuery> {
        None
    }
    pub fn read_c(&mut self) -> Option<f32> {
        None
    }
}

/// Seconds since the last keyboard or mouse input anywhere in the session (GetLastInputInfo).
#[cfg(windows)]
pub fn seconds_since_input() -> Option<f64> {
    #[repr(C)]
    struct LastInputInfo {
        size: u32,
        time: u32,
    }
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetLastInputInfo(p: *mut LastInputInfo) -> i32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetTickCount() -> u32;
    }
    let mut i = LastInputInfo { size: std::mem::size_of::<LastInputInfo>() as u32, time: 0 };
    // SAFETY: `i` is a LASTINPUTINFO with its size set, alive for the call
    if unsafe { GetLastInputInfo(&mut i) } == 0 {
        return None;
    }
    // SAFETY: GetTickCount has no arguments
    let now = unsafe { GetTickCount() };
    Some(now.wrapping_sub(i.time) as f64 / 1000.0)
}

#[cfg(not(windows))]
pub fn seconds_since_input() -> Option<f64> {
    None
}

/// The program of the window that is in front now (its exe's file name), for the close reason.
#[cfg(windows)]
pub fn foreground_program() -> Option<String> {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetForegroundWindow() -> isize;
        fn GetWindowThreadProcessId(h: isize, pid: *mut u32) -> u32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> isize;
        fn QueryFullProcessImageNameW(h: isize, flags: u32, buf: *mut u16, len: *mut u32) -> i32;
    }
    use crate::win_ffi::close_handle as CloseHandle;
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    // SAFETY: plain Win32 calls with valid pointers to locals; the handle is closed below
    unsafe {
        let w = GetForegroundWindow();
        if w == 0 {
            return None;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(w, &mut pid);
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h == 0 {
            return Some(format!("a program (pid {pid}) that Harvesta may not look into"));
        }
        let mut buf = [0u16; 520];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len);
        CloseHandle(h);
        if ok == 0 {
            return None;
        }
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        Some(path.rsplit('\\').next().unwrap_or(&path).to_string())
    }
}

#[cfg(not(windows))]
pub fn foreground_program() -> Option<String> {
    None
}

/// HV-144a: `HARVESTA_SIM_RAM_MB=<megabytes>` stands in for the computer's RAM in a TEST build (a release candidate or
/// any 0.x), so the memory notice can be shown with ordinary songs; a release build ignores it. `var`: the setting,
/// `test_build`: this is one.
pub fn simulated_ram_from(var: Option<&str>, test_build: bool) -> Option<u64> {
    if !test_build {
        return None;
    }
    var?.trim().parse::<u64>().ok().filter(|mb| *mb > 0).map(|mb| mb << 20)
}

/// The simulated RAM of this run, if any (see `simulated_ram_from`).
pub fn simulated_ram_bytes() -> Option<u64> {
    simulated_ram_from(std::env::var("HARVESTA_SIM_RAM_MB").ok().as_deref(), crate::build_info::test_build())
}

/// The real RAM in MB (0 when unknown), for the log line that names a simulated size.
pub fn real_ram_mb() -> u64 {
    real_ram_bytes().map_or(0, |b| b >> 20)
}

/// The RAM memguard measures against: the simulated size in a test build that asks for one, else the real one.
pub fn total_ram_bytes() -> Option<u64> {
    simulated_ram_bytes().or_else(real_ram_bytes)
}

/// The computer's RAM in bytes (GlobalMemoryStatusEx), None when Windows will not say.
#[cfg(windows)]
fn real_ram_bytes() -> Option<u64> {
    #[repr(C)]
    struct MemoryStatusEx {
        length: u32,
        load: u32,
        total_phys: u64,
        avail_phys: u64,
        total_page: u64,
        avail_page: u64,
        total_virtual: u64,
        avail_virtual: u64,
        avail_ext: u64,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GlobalMemoryStatusEx(m: *mut MemoryStatusEx) -> i32;
    }
    let mut m = MemoryStatusEx { length: std::mem::size_of::<MemoryStatusEx>() as u32, load: 0, total_phys: 0, avail_phys: 0, total_page: 0, avail_page: 0, total_virtual: 0, avail_virtual: 0, avail_ext: 0 };
    // SAFETY: `m` is a MEMORYSTATUSEX with its length set, alive for the call
    (unsafe { GlobalMemoryStatusEx(&mut m) } != 0).then_some(m.total_phys)
}

#[cfg(not(windows))]
fn real_ram_bytes() -> Option<u64> {
    None
}

/// Memory the process holds in RAM (working set), for the health log.
#[cfg(windows)]
pub fn process_rss_bytes() -> Option<u64> {
    memory_counters().map(|(ws, _)| ws)
}

/// The most private memory the process has committed so far (HV-081: what a stems job needs).
#[cfg(windows)]
#[allow(dead_code)]
pub fn process_peak_commit_bytes() -> Option<u64> {
    memory_counters().map(|(_, peak)| peak)
}

/// How many page faults this process has had so far (the probe of the stream reader's memory churn).
#[cfg(windows)]
pub fn process_page_faults() -> Option<u64> {
    memory_counters_full().map(|c| c.2)
}

#[cfg(not(windows))]
pub fn process_page_faults() -> Option<u64> {
    None
}

/// (working set, peak commit) of this process.
#[cfg(windows)]
fn memory_counters() -> Option<(u64, u64)> {
    memory_counters_full().map(|c| (c.0, c.1))
}

/// (working set, peak commit, page fault count) of this process.
#[cfg(windows)]
fn memory_counters_full() -> Option<(u64, u64, u64)> {
    #[repr(C)]
    #[derive(Default)]
    struct ProcessMemoryCounters {
        cb: u32,
        page_fault_count: u32,
        peak_working_set_size: usize,
        working_set_size: usize,
        quota_peak_paged_pool_usage: usize,
        quota_paged_pool_usage: usize,
        quota_peak_non_paged_pool_usage: usize,
        quota_non_paged_pool_usage: usize,
        pagefile_usage: usize,
        peak_pagefile_usage: usize,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> isize;
        fn K32GetProcessMemoryInfo(process: isize, c: *mut ProcessMemoryCounters, cb: u32) -> i32;
    }
    let mut c = ProcessMemoryCounters { cb: std::mem::size_of::<ProcessMemoryCounters>() as u32, ..Default::default() };
    // SAFETY: the call only fills the struct it is given, whose size it is told.
    if unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut c, c.cb) } == 0 {
        return None;
    }
    Some((c.working_set_size as u64, c.peak_pagefile_usage as u64, c.page_fault_count as u64))
}

#[cfg(not(windows))]
pub fn process_rss_bytes() -> Option<u64> {
    None
}

/// Open handles of this process (HV-034: they must not grow with each reopen of the sound card).
#[cfg(all(windows, test))]
pub fn process_handles() -> Option<u32> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> isize;
        fn GetProcessHandleCount(process: isize, count: *mut u32) -> i32;
    }
    let mut n = 0u32;
    // SAFETY: the call only writes the count it is given.
    (unsafe { GetProcessHandleCount(GetCurrentProcess(), &mut n) } != 0).then_some(n)
}

#[cfg(all(not(windows), test))]
pub fn process_handles() -> Option<u32> {
    None
}

/// HV-034 tests: this process's handles counted by object type ("Event", "Thread", "Key" ...),
/// sorted by type name. ProcessHandleInformation (Windows 8 and later) lists each handle with
/// its type index; one handle of each index is asked its type name (ObjectTypeInformation, which
/// never blocks, unlike asking a pipe's name). No elevation needed.
#[cfg(all(windows, test))]
pub fn handle_types() -> Option<Vec<(String, u32)>> {
    use std::ffi::c_void;
    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn NtQueryInformationProcess(process: isize, class: u32, buf: *mut c_void, len: u32, ret: *mut u32) -> i32;
        fn NtQueryObject(handle: isize, class: u32, buf: *mut c_void, len: u32, ret: *mut u32) -> i32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> isize;
    }
    /// PROCESS_HANDLE_TABLE_ENTRY_INFO
    #[repr(C)]
    struct Entry {
        handle: isize,
        handle_count: usize,
        pointer_count: usize,
        access: u32,
        type_index: u32,
        attributes: u32,
        reserved: u32,
    }
    const PROCESS_HANDLE_INFORMATION: u32 = 51;
    const OBJECT_TYPE_INFORMATION: u32 = 2;
    const STATUS_INFO_LENGTH_MISMATCH: i32 = 0xC000_0004_u32 as i32;
    let mut len = 64 * 1024;
    let buf = loop {
        // u64s keep it 8-byte aligned; header (NumberOfHandles, Reserved), then the entries
        let mut buf = vec![0u64; len / 8];
        let mut ret = 0u32;
        // SAFETY: the buffer and its length; the call writes no more than that
        let st = unsafe { NtQueryInformationProcess(GetCurrentProcess(), PROCESS_HANDLE_INFORMATION, buf.as_mut_ptr().cast(), len as u32, &mut ret) };
        if st == STATUS_INFO_LENGTH_MISMATCH && len < (64 << 20) {
            len = (ret as usize).max(len * 2) + 4096;
            continue;
        }
        if st < 0 {
            return None;
        }
        break buf;
    };
    let n = (buf[0] as usize).min((len - 16) / std::mem::size_of::<Entry>());
    // SAFETY: n entries of the layout above follow the 16-byte header, inside the buffer
    let entries = unsafe { std::slice::from_raw_parts(buf.as_ptr().add(2).cast::<Entry>(), n) };
    let type_name = |h: isize| -> Option<String> {
        let mut info = vec![0u64; 128];
        let mut ret = 0u32;
        // SAFETY: our own handle (closed meanwhile: an error, no harm); the buffer and its length
        if unsafe { NtQueryObject(h, OBJECT_TYPE_INFORMATION, info.as_mut_ptr().cast(), 1024, &mut ret) } < 0 {
            return None;
        }
        // OBJECT_TYPE_INFORMATION starts with the name: UNICODE_STRING (Length, MaximumLength, Buffer)
        let bytes = (info[0] & 0xFFFF) as usize;
        let ptr = info[1] as *const u16;
        if ptr.is_null() || bytes > 512 {
            return None;
        }
        // SAFETY: Windows put the name (Length bytes) in our buffer, where Buffer points
        Some(String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(ptr, bytes / 2) }))
    };
    let mut names: std::collections::HashMap<u32, String> = std::collections::HashMap::new();
    let mut counts: std::collections::BTreeMap<String, u32> = std::collections::BTreeMap::new();
    for e in entries {
        let name = match names.get(&e.type_index) {
            Some(n) => n.clone(),
            None => match type_name(e.handle) {
                Some(n) => names.entry(e.type_index).or_insert(n).clone(),
                None => format!("type {}", e.type_index),
            },
        };
        *counts.entry(name).or_default() += 1;
    }
    Some(counts.into_iter().collect())
}

/// The processor the calling thread runs on now (HV-032: which core a late or slow audio callback
/// was on). Cheap enough for the audio callback; 0 where it cannot be asked.
#[cfg(windows)]
pub fn current_processor() -> u32 {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcessorNumber() -> u32;
    }
    // SAFETY: no arguments, no memory touched.
    unsafe { GetCurrentProcessorNumber() }
}

#[cfg(not(windows))]
pub fn current_processor() -> u32 {
    0
}

/// The power request that keeps the computer and its screen on (a handle from PowerCreateRequest
/// with its display and system requests set), while `keep_awake` holds it.
#[cfg(windows)]
static AWAKE: std::sync::Mutex<Option<isize>> = std::sync::Mutex::new(None);

/// Keep the computer and its screen on (`on`), or let Windows turn them off when idle again.
/// HV-043: with the screen off after the idle timeout, Modern Standby held every timer on the
/// laptop behind long USB work on CPU 0, and the sound dropped for up to 117 ms (the soak of
/// 6 Nov). Nothing in the power settings changes: the request shows in `powercfg /requests`
/// under Harvesta, and it ends with the call that lets go, or with the program.
#[cfg(windows)]
pub fn keep_awake(on: bool) -> Result<(), String> {
    /// REASON_CONTEXT with a simple string (the union's largest member is 24 bytes).
    #[repr(C)]
    struct ReasonContext {
        version: u32,
        flags: u32,
        reason: [usize; 3],
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn PowerCreateRequest(context: *const ReasonContext) -> isize;
        fn PowerSetRequest(request: isize, kind: i32) -> i32;
        fn PowerClearRequest(request: isize, kind: i32) -> i32;
        fn GetLastError() -> u32;
    }
    use crate::win_ffi::close_handle as CloseHandle;
    const POWER_REQUEST_CONTEXT_SIMPLE_STRING: u32 = 1;
    const DISPLAY_REQUIRED: i32 = 0;
    const SYSTEM_REQUIRED: i32 = 1;
    let mut held = AWAKE.lock().unwrap_or_else(|e| e.into_inner());
    if on == held.is_some() {
        return Ok(());
    }
    // SAFETY: the reason string outlives the call (Windows copies it), the handle is ours and is
    // used only under the lock, and it is closed exactly once, when it is taken out.
    unsafe {
        if let Some(h) = held.take() {
            PowerClearRequest(h, DISPLAY_REQUIRED);
            PowerClearRequest(h, SYSTEM_REQUIRED);
            CloseHandle(h);
            return Ok(());
        }
        let text: Vec<u16> = "Harvesta is playing: the screen and the computer stay on\0".encode_utf16().collect();
        let context = ReasonContext { version: 0, flags: POWER_REQUEST_CONTEXT_SIMPLE_STRING, reason: [text.as_ptr() as usize, 0, 0] };
        let h = PowerCreateRequest(&context);
        if h == 0 || h == -1 {
            return Err(format!("PowerCreateRequest failed (error {})", GetLastError()));
        }
        for (kind, what) in [(SYSTEM_REQUIRED, "system"), (DISPLAY_REQUIRED, "display")] {
            if PowerSetRequest(h, kind) == 0 {
                let e = GetLastError();
                PowerClearRequest(h, SYSTEM_REQUIRED);
                CloseHandle(h);
                return Err(format!("PowerSetRequest ({what}) failed (error {e})"));
            }
        }
        *held = Some(h);
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn keep_awake(_on: bool) -> Result<(), String> {
    Ok(())
}

/// `boost_audio_thread` bits: the thread joined MMCSS's "Pro Audio" task, and Windows was told
/// not to slow it down to save power.
pub const BOOST_MMCSS: u32 = 1;
pub const BOOST_NO_THROTTLE: u32 = 2;
/// ... and the thread runs only on the processors `plan_audio_cpus` chose.
pub const BOOST_CPUS: u32 = 4;

/// HV-032: the processors the audio callback runs on (0: where the driver puts it), chosen once
/// at the start, so the callback only reads it.
static AUDIO_CPUS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
/// The processor's rated clock (MHz), which is the rate of its cycle counter; 0 = not known.
static CPU_MHZ: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// The processors for the audio callback, from the cores (efficiency class, processor mask) and
/// the process's mask: the fastest cores but the one CPU 0 is on (CPU 0 and its pair), else every
/// core but that one, else every processor but CPU 0, else 0 (leave it).
fn audio_cpus(cores: &[(u8, usize)], process: usize) -> usize {
    let first = cores.iter().find(|c| c.1 & 1 != 0).map_or(1, |c| c.1);
    let fast = cores.iter().map(|c| c.0).max().unwrap_or(0);
    let pick = cores.iter().filter(|c| c.0 == fast && c.1 & 1 == 0).fold(0, |m, c| m | c.1) & process;
    [pick, process & !first, process & !1].into_iter().find(|&m| m != 0).unwrap_or(0)
}

/// A processor mask as text: "2–7", "1, 3, 8–15".
pub fn cpu_list(mask: usize) -> String {
    let mut parts = Vec::new();
    let mut i = 0;
    while i < usize::BITS as usize {
        if mask >> i & 1 == 0 {
            i += 1;
            continue;
        }
        let start = i;
        while i + 1 < usize::BITS as usize && mask >> (i + 1) & 1 != 0 {
            i += 1;
        }
        parts.push(if i == start { format!("{start}") } else { format!("{start}–{i}") });
        i += 1;
    }
    parts.join(", ")
}

/// HV-094: how many physical cores the audio processors span: the ones `plan_audio_cpus` picks
/// (worked out the same way, so it can be asked before they are chosen), else every core.
pub fn audio_physical_cores() -> usize {
    let cores = processor_cores();
    let mask = audio_cpus(&cores, process_cpus());
    audio_cores_in(&cores, mask)
}

/// The cores (efficiency class, processor mask) that have a processor in `mask` (0: every core).
pub fn audio_cores_in(cores: &[(u8, usize)], mask: usize) -> usize {
    if mask == 0 {
        return cores.len();
    }
    cores.iter().filter(|c| c.1 & mask != 0).count()
}

/// HV-094: the audio processors now (0: not chosen, or "where the driver puts it").
pub fn audio_cpus_now() -> usize {
    AUDIO_CPUS.load(std::sync::atomic::Ordering::Relaxed)
}

/// HV-178: the processors of `process` the audio callback does not use (`audio`), as a mask; None when the audio
/// processors are not chosen (0), or leave nothing over, or are not inside the process's processors.
pub fn non_audio_mask(process: usize, audio: usize) -> Option<usize> {
    if audio == 0 || audio & process == 0 {
        return None;
    }
    let m = process & !audio;
    (m != 0).then_some(m)
}

/// HV-178: the processors this process is on NOW (its affinity mask) and the machine's (system mask).
#[cfg(windows)]
pub fn process_affinity() -> (usize, usize) {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> isize;
        fn GetProcessAffinityMask(process: isize, process_mask: *mut usize, system_mask: *mut usize) -> i32;
    }
    let (mut p, mut s) = (0usize, 0usize);
    // SAFETY: this process's pseudo handle and two valid out-pointers.
    unsafe { GetProcessAffinityMask(GetCurrentProcess(), &mut p, &mut s) };
    (p, s)
}

#[cfg(not(windows))]
pub fn process_affinity() -> (usize, usize) {
    (0, 0)
}

/// HV-178: what the affinity was before the first pin: the process mask and each thread's own mask (OpenVINO pins its own
/// pool threads, so threads do not all have the process mask).
#[cfg(windows)]
static BEFORE_PIN: std::sync::Mutex<Option<(usize, std::collections::HashMap<u32, usize>)>> = std::sync::Mutex::new(None);

/// What was read back from the system after a pin or a release. `ok()` is the strict "verified" (EVERY thread at the mask
/// recorded for it, none unreadable); `pin_held()` and `release_safe()` are the bars a pin and a release must meet to be
/// acted on; `words()` says exactly what was found whichever it is.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct MaskReport {
    pub process: usize,
    pub expected: usize,
    /// threads that could be read
    pub read: usize,
    /// of those, the ones at the mask they should have
    pub right: usize,
    /// threads that exist and could not be opened or read: they are NOT verified, never counted as right
    pub unreadable: usize,
    /// the first of them: (thread id, Windows error code)
    pub first_unreadable: Option<(u32, u32)>,
    /// the first thread found wrong: (id, its mask, the mask it should have)
    pub first_wrong: Option<(u32, usize, usize)>,
    /// a release: true; the mask that was pinned (the one no thread may be left at) and how many are left at it
    pub release: bool,
    pub pinned: usize,
    pub left_pinned: usize,
}

impl MaskReport {
    /// Every thread is at its recorded mask and none could not be read.
    pub fn ok(&self) -> bool {
        self.process == self.expected && self.read > 0 && self.right == self.read && self.unreadable == 0
    }

    /// A pin counts as in force: the process mask is the pin and every thread that could be read is on it.
    pub fn pin_held(&self) -> bool {
        self.process == self.expected && self.read > 0 && self.right == self.read
    }

    /// The safety bar of a release: the process mask is back and no thread is left at the pinned mask.
    pub fn release_safe(&self) -> bool {
        self.process == self.expected && self.read > 0 && self.left_pinned == 0
    }

    /// What the independent read also checks, and nothing else (the per-thread restore of threads Harvesta did not make,
    /// OpenVINO's pool, is best effort and never called verified):
    /// release: "released: process mask 0xff (as before the pin); no thread left pinned (47 threads read, 0 not readable)",
    /// or "release incomplete: process mask 0x3 where 0xff was before the pin; 2 threads left pinned at 0x3 (...)";
    /// pin: "pinned: process mask 0x3; 20 threads read at 0x3 (0 not readable)".
    pub fn words(&self) -> String {
        let counts = format!("{} threads read, {} not readable", self.read, self.unreadable);
        if self.release {
            if self.release_safe() {
                format!("released: process mask 0x{:x} (as before the pin); no thread left pinned ({counts})", self.process)
            } else {
                let pinned = if self.left_pinned == 0 { "no thread left pinned".to_string() } else { format!("{} threads left pinned at 0x{:x}", self.left_pinned, self.pinned) };
                format!("release incomplete: process mask 0x{:x} where 0x{:x} was before the pin; {pinned} ({counts})", self.process, self.expected)
            }
        } else if self.pin_held() {
            format!("pinned: process mask 0x{:x}; {} threads read at 0x{:x} ({} not readable)", self.process, self.right, self.expected, self.unreadable)
        } else {
            format!("pin not in force: process mask 0x{:x} where 0x{:x} was asked; {} of {} threads read at 0x{:x} ({} not readable)", self.process, self.expected, self.right, self.read, self.expected, self.unreadable)
        }
    }
}

/// The ids of this process's threads now.
#[cfg(windows)]
pub(crate) fn thread_ids() -> Vec<u32> {
    #[repr(C)]
    struct ThreadEntry {
        size: u32,
        usage: u32,
        thread_id: u32,
        owner: u32,
        base_pri: i32,
        delta_pri: i32,
        flags: u32,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> isize;
        fn Thread32First(snap: isize, e: *mut ThreadEntry) -> i32;
        fn Thread32Next(snap: isize, e: *mut ThreadEntry) -> i32;
        fn GetCurrentProcessId() -> u32;
    }
    use crate::win_ffi::close_handle as CloseHandle;
    let mut out = Vec::new();
    // SAFETY: a snapshot handle made and closed here; the entry struct has its size set as the API asks.
    unsafe {
        let snap = CreateToolhelp32Snapshot(0x4, 0);
        if snap == -1 || snap == 0 {
            return out;
        }
        let me = GetCurrentProcessId();
        let mut e = ThreadEntry { size: std::mem::size_of::<ThreadEntry>() as u32, usage: 0, thread_id: 0, owner: 0, base_pri: 0, delta_pri: 0, flags: 0 };
        let mut ok = Thread32First(snap, &mut e) != 0;
        while ok {
            if e.owner == me {
                out.push(e.thread_id);
            }
            e.size = std::mem::size_of::<ThreadEntry>() as u32;
            ok = Thread32Next(snap, &mut e) != 0;
        }
        CloseHandle(snap);
    }
    out
}

/// Sets thread `tid`'s affinity mask; returns the mask it had (0 when the thread could not be opened or set).
#[cfg(windows)]
pub(crate) fn set_thread_mask(tid: u32, mask: usize) -> usize {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn OpenThread(access: u32, inherit: i32, tid: u32) -> isize;
        fn SetThreadAffinityMask(thread: isize, mask: usize) -> usize;
    }
    use crate::win_ffi::close_handle as CloseHandle;
    // SAFETY: a thread handle opened and closed here (THREAD_SET_INFORMATION | THREAD_QUERY_INFORMATION).
    unsafe {
        let h = OpenThread(0x20 | 0x40, 0, tid);
        if h == 0 {
            return 0;
        }
        let prev = SetThreadAffinityMask(h, mask);
        CloseHandle(h);
        prev
    }
}

/// One thread's affinity mask as the system holds it now (a pure read: nothing is changed); the Windows error code when
/// it cannot be read.
#[cfg(windows)]
pub fn thread_mask_read_err(tid: u32) -> Result<usize, u32> {
    #[repr(C)]
    struct GroupAffinity {
        mask: usize,
        group: u16,
        reserved: [u16; 3],
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn OpenThread(access: u32, inherit: i32, tid: u32) -> isize;
        fn GetThreadGroupAffinity(thread: isize, ga: *mut GroupAffinity) -> i32;
        fn GetLastError() -> u32;
    }
    use crate::win_ffi::close_handle as CloseHandle;
    let mut err = 0;
    // THREAD_QUERY_INFORMATION, then THREAD_QUERY_LIMITED_INFORMATION for a thread that refuses the first
    for access in [0x40u32, 0x800] {
        // SAFETY: a thread handle opened and closed here and a valid out-struct.
        unsafe {
            let h = OpenThread(access, 0, tid);
            if h == 0 {
                err = GetLastError();
                continue;
            }
            let mut ga = GroupAffinity { mask: 0, group: 0, reserved: [0; 3] };
            let ok = GetThreadGroupAffinity(h, &mut ga) != 0;
            if !ok {
                err = GetLastError();
            }
            CloseHandle(h);
            if ok && ga.mask != 0 {
                return Ok(ga.mask);
            }
        }
    }
    Err(err)
}

#[cfg(windows)]
pub fn thread_mask_read(tid: u32) -> Option<usize> {
    thread_mask_read_err(tid).ok()
}

/// HV-178: a later look after a release (the process mask is expected to be `expected`, no thread at `pinned`): the same
/// report, so a change after the release is visible in the log.
#[cfg(windows)]
pub fn look_after_release(expected: usize, pinned: usize) -> MaskReport {
    read_back(expected, pinned, |_| 0)
}

#[cfg(not(windows))]
pub fn look_after_release(_: usize, _: usize) -> MaskReport {
    MaskReport::default()
}

/// Reads every thread's mask back and counts the ones at the mask `want(tid)` says they should have. A thread that
/// cannot be read counts as NOT verified, unless it has gone (a fresh look at the thread list no longer has it).
#[cfg(windows)]
fn read_back(expected_process: usize, pinned: usize, want: impl Fn(u32) -> usize) -> MaskReport {
    let mut r = MaskReport { process: process_affinity().0, expected: expected_process, release: pinned != 0, pinned, ..Default::default() };
    for t in thread_ids() {
        match thread_mask_read_err(t) {
            Err(e) => {
                if thread_ids().contains(&t) {
                    r.unreadable += 1;
                    if r.first_unreadable.is_none() {
                        r.first_unreadable = Some((t, e));
                    }
                }
            }
            Ok(m) => {
                r.read += 1;
                let w = want(t);
                if m == w {
                    r.right += 1;
                } else if r.first_wrong.is_none() {
                    r.first_wrong = Some((t, m, w));
                }
                if pinned != 0 && m == pinned && w != pinned {
                    r.left_pinned += 1;
                }
            }
        }
    }
    r
}

/// HV-178: this process, and every thread of it, onto the processors in `mask` (the store step while a deck plays).
/// Each thread's own mask is remembered the first time, so `unpin_process` can give it back. The result is READ BACK
/// from the system: a pin is claimed only when `ok()`. (Windows keeps a thread's own mask when the process mask is
/// widened again: setting the process mask alone is not a release. The first version of this did that, and logged a
/// release that never happened, 18 Nov 2026.)
#[cfg(windows)]
pub fn pin_process(mask: usize) -> MaskReport {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> isize;
        fn SetProcessAffinityMask(process: isize, mask: usize) -> i32;
    }
    let (now, _) = process_affinity();
    let mask = mask & now;
    if mask == 0 {
        return read_back(now, 0, |_| now);
    }
    let mut saved = BEFORE_PIN.lock().unwrap_or_else(|e| e.into_inner());
    let first = saved.is_none();
    let (orig, mut threads) = saved.take().unwrap_or((now, std::collections::HashMap::new()));
    // the threads first (the new mask is inside the old process mask, so it is allowed), the process mask after. Each
    // thread's own mask is READ before it is set (not taken from what the set call returns, which says 0 when it
    // fails); a thread first seen while already pinned was made during the pin and gets the whole process mask back.
    for t in thread_ids() {
        if first {
            let before = thread_mask_read(t);
            let prev = set_thread_mask(t, mask);
            if let Some(b) = before.or(Some(prev).filter(|&p| p != 0)) {
                threads.insert(t, b);
            }
        } else {
            set_thread_mask(t, mask);
        }
    }
    *saved = Some((orig, threads));
    // SAFETY: this process's pseudo handle and a plain mask inside the system's.
    unsafe { SetProcessAffinityMask(GetCurrentProcess(), mask) };
    drop(saved);
    read_back(mask, 0, |_| mask)
}

/// HV-178: gives back what `pin_process` took: the process mask first (widened), then each thread's own mask as it was
/// (a thread made since the pin gets the whole process mask). The result is READ BACK: a release is claimed only when
/// `ok()`; with nothing pinned it reports the state as it is.
#[cfg(windows)]
pub fn unpin_process() -> MaskReport {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> isize;
        fn SetProcessAffinityMask(process: isize, mask: usize) -> i32;
    }
    let taken = BEFORE_PIN.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let Some((orig, threads)) = taken else {
        let (now, _) = process_affinity();
        return read_back(now, 0, |t| thread_mask_read(t).unwrap_or(now));
    };
    let want = |t: u32| threads.get(&t).copied().filter(|m| m & orig != 0).unwrap_or(orig);
    let process_mask_before_release = process_affinity().0;
    // SAFETY: this process's pseudo handle and the mask it had before.
    unsafe { SetProcessAffinityMask(GetCurrentProcess(), orig) };
    // the process mask first (widening it leaves the threads' own masks narrow), then each thread to what it had,
    // read back and set again where it is not there yet; the record is dropped only when the read-back says it is done
    let pinned = process_mask_before_release;
    let mut report = read_back(orig, pinned, want);
    for _ in 0..4 {
        for t in thread_ids() {
            let w = want(t);
            if thread_mask_read(t) != Some(w) {
                set_thread_mask(t, w);
            }
        }
        report = read_back(orig, pinned, want);
        if report.ok() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(30));
    }
    if report.release_safe() {
        *BEFORE_PIN.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
    report
}

/// HV-178 evidence (test builds): the threads whose own mask was recorded at the pin as different from the process mask
/// (OpenVINO's pool threads on the Yoga), as (thread id, recorded mask).
#[cfg(windows)]
pub fn narrow_record() -> Vec<(u32, usize)> {
    let g = BEFORE_PIN.lock().unwrap_or_else(|e| e.into_inner());
    let mut v: Vec<(u32, usize)> = g.as_ref().map(|(orig, t)| t.iter().filter(|(_, m)| **m != *orig).map(|(t, m)| (*t, *m)).collect()).unwrap_or_default();
    v.sort();
    v
}

/// "tid 7104 recorded 0x55 now 0xff, ..." for those threads (a pure read).
#[cfg(windows)]
pub fn narrow_now(list: &[(u32, usize)]) -> String {
    if list.is_empty() {
        return "no thread had its own narrower mask".to_string();
    }
    list.iter()
        .map(|(t, m)| match thread_mask_read_err(*t) {
            Ok(n) => format!("tid {t} recorded 0x{m:x} now 0x{n:x}"),
            Err(e) => format!("tid {t} recorded 0x{m:x} now unreadable (error {e})"),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(not(windows))]
pub fn narrow_record() -> Vec<(u32, usize)> {
    Vec::new()
}
#[cfg(not(windows))]
pub fn narrow_now(_: &[(u32, usize)]) -> String {
    String::new()
}

#[cfg(not(windows))]
pub fn thread_mask_read(_: u32) -> Option<usize> {
    None
}
#[cfg(not(windows))]
pub fn pin_process(_: usize) -> MaskReport {
    MaskReport::default()
}
#[cfg(not(windows))]
pub fn unpin_process() -> MaskReport {
    MaskReport::default()
}

/// HV-145 / HV-178: this thread onto the processors in `mask`; returns the mask read back from the system (None when it
/// cannot be read, or off Windows). A log line may say only what this returns.
#[cfg(windows)]
pub fn pin_this_thread(mask: usize) -> Option<usize> {
    let me = current_thread_id();
    set_thread_mask(me, mask);
    thread_mask_read(me)
}

#[cfg(not(windows))]
pub fn pin_this_thread(_: usize) -> Option<usize> {
    None
}

/// HV-178: the mask above for this process now.
pub fn non_audio_cpus_now() -> Option<usize> {
    non_audio_mask(process_cpus(), audio_cpus_now())
}

/// HV-094: this thread onto the audio processors when they are not what it was put on last
/// (`last`): the deck workers start before the processors are chosen at start-up, and follow
/// them from then on. Returns whether it moved the thread.
#[cfg(windows)]
pub fn follow_audio_cpus(last: &mut usize) -> bool {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentThread() -> isize;
        fn SetThreadAffinityMask(thread: isize, mask: usize) -> usize;
    }
    let mask = audio_cpus_now();
    if mask == *last || mask == 0 {
        return false;
    }
    // SAFETY: the mask for this thread only.
    let ok = unsafe { SetThreadAffinityMask(GetCurrentThread(), mask) } != 0;
    if ok {
        *last = mask;
    }
    ok
}

#[cfg(not(windows))]
pub fn follow_audio_cpus(_last: &mut usize) -> bool {
    false
}

/// At the start: choose the processors for the audio callback (`allow_cpu0`: leave it where the
/// driver puts it, HARVESTA_AUDIO_CPU0=1 to compare in a soak), and read the processor's clock.
/// Returns the line for the health log.
pub fn plan_audio_cpus(allow_cpu0: bool) -> String {
    CPU_MHZ.store(cpu_mhz_from_registry(), std::sync::atomic::Ordering::Relaxed);
    let mask = if allow_cpu0 { 0 } else { audio_cpus(&processor_cores(), process_cpus()) };
    AUDIO_CPUS.store(mask, std::sync::atomic::Ordering::Relaxed);
    if mask == 0 {
        "the audio callback runs where its driver puts it, CPU 0 included".to_string()
    } else {
        format!("the audio callback runs on processors {} (the fastest cores, not CPU 0 or its pair)", cpu_list(mask))
    }
}

/// The processor clock `plan_audio_cpus` read (MHz), or 0.
pub fn cpu_mhz() -> u32 {
    CPU_MHZ.load(std::sync::atomic::Ordering::Relaxed)
}

/// The cores of processor group 0: (efficiency class, the mask of its processors).
#[cfg(windows)]
fn processor_cores() -> Vec<(u8, usize)> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetLogicalProcessorInformationEx(relation: i32, buffer: *mut u8, length: *mut u32) -> i32;
    }
    const RELATION_PROCESSOR_CORE: i32 = 0;
    let mut len = 0u32;
    // SAFETY: the first call only asks for the size; the second fills a buffer that size.
    unsafe { GetLogicalProcessorInformationEx(RELATION_PROCESSOR_CORE, std::ptr::null_mut(), &mut len) };
    let mut buf = vec![0u8; len as usize];
    if len == 0 || unsafe { GetLogicalProcessorInformationEx(RELATION_PROCESSOR_CORE, buf.as_mut_ptr(), &mut len) } == 0 {
        return Vec::new();
    }
    // SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX: relation (u32), size (u32), then
    // PROCESSOR_RELATIONSHIP: flags (u8), efficiency class (u8), 20 reserved, group count (u16),
    // and each GROUP_AFFINITY at offset 32: mask (usize), group (u16)
    let mut cores = Vec::new();
    let mut at = 0usize;
    while at + 42 <= buf.len() {
        let u32_at = |o: usize| u32::from_le_bytes(buf[o..o + 4].try_into().unwrap_or([0; 4]));
        let size = u32_at(at + 4) as usize;
        if size == 0 {
            break;
        }
        let class = buf[at + 9];
        let mask = usize::from_le_bytes(buf[at + 32..at + 40].try_into().unwrap_or([0; 8]));
        let group = u16::from_le_bytes([buf[at + 40], buf[at + 41]]);
        if group == 0 {
            cores.push((class, mask));
        }
        at += size;
    }
    cores
}

#[cfg(not(windows))]
fn processor_cores() -> Vec<(u8, usize)> {
    Vec::new()
}

#[cfg(windows)]
fn process_cpus() -> usize {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> isize;
        fn GetProcessAffinityMask(process: isize, process_mask: *mut usize, system_mask: *mut usize) -> i32;
    }
    let (mut process, mut system) = (0usize, 0usize);
    // SAFETY: two locals for the masks.
    if unsafe { GetProcessAffinityMask(GetCurrentProcess(), &mut process, &mut system) } != 0 { process } else { 0 }
}

#[cfg(not(windows))]
fn process_cpus() -> usize {
    0
}

/// The rated clock of processor 0 (`~MHz` in the registry's hardware description), or 0.
#[cfg(windows)]
fn cpu_mhz_from_registry() -> u32 {
    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn RegGetValueW(key: isize, subkey: *const u16, value: *const u16, flags: u32, kind: *mut u32, data: *mut std::ffi::c_void, size: *mut u32) -> i32;
    }
    const HKEY_LOCAL_MACHINE: isize = 0x8000_0002u32 as i32 as isize;
    const RRF_RT_REG_DWORD: u32 = 0x10;
    let wide = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
    let (key, value) = (wide(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0"), wide("~MHz"));
    let (mut mhz, mut size) = (0u32, 4u32);
    // SAFETY: NUL-terminated names, and a DWORD with its size.
    let r = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, key.as_ptr(), value.as_ptr(), RRF_RT_REG_DWORD, std::ptr::null_mut(), &mut mhz as *mut u32 as *mut _, &mut size) };
    if r == 0 { mhz } else { 0 }
}

#[cfg(not(windows))]
fn cpu_mhz_from_registry() -> u32 {
    0
}

/// The performance counter now (the kernel trace's clock: "Clock type: PerfCounter"), and its rate.
#[cfg(windows)]
pub fn qpc() -> u64 {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn QueryPerformanceCounter(count: *mut i64) -> i32;
    }
    let mut c = 0i64;
    // SAFETY: a local.
    unsafe { QueryPerformanceCounter(&mut c) };
    c as u64
}

#[cfg(windows)]
pub fn qpc_hz() -> u64 {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn QueryPerformanceFrequency(hz: *mut i64) -> i32;
    }
    let mut hz = 0i64;
    // SAFETY: a local.
    unsafe { QueryPerformanceFrequency(&mut hz) };
    hz as u64
}

/// HV-063: the system timer resolution now (ms) and this process's priority class, for the health
/// lines around glitches and driver loads ("timer 1.0 ms, priority class normal").
#[cfg(windows)]
pub fn timer_and_priority() -> String {
    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn NtQueryTimerResolution(min: *mut u32, max: *mut u32, current: *mut u32) -> i32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> isize;
        fn GetPriorityClass(process: isize) -> u32;
    }
    let (mut min, mut max, mut cur) = (0u32, 0u32, 0u32);
    // SAFETY: three locals; this process's pseudo handle.
    let (r, class) = unsafe { (NtQueryTimerResolution(&mut min, &mut max, &mut cur), GetPriorityClass(GetCurrentProcess())) };
    let class = match class {
        0x20 => "normal",
        0x40 => "idle",
        0x80 => "high",
        0x100 => "realtime",
        0x4000 => "below normal",
        0x8000 => "above normal",
        _ => "unknown",
    };
    if r == 0 { format!("timer {:.1} ms, priority class {class}", cur as f64 / 10_000.0) } else { format!("timer not known, priority class {class}") }
}

#[cfg(not(windows))]
pub fn timer_and_priority() -> String {
    String::new()
}

/// The system time now, precise (FILETIME: 100 ns since 1601, UTC).
#[cfg(windows)]
pub fn precise_filetime() -> u64 {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetSystemTimePreciseAsFileTime(ft: *mut u64);
    }
    let mut ft = 0u64;
    // SAFETY: a local the size of a FILETIME.
    unsafe { GetSystemTimePreciseAsFileTime(&mut ft) };
    ft
}

#[cfg(not(windows))]
pub fn precise_filetime() -> u64 {
    0
}

#[cfg(not(windows))]
pub fn qpc() -> u64 {
    0
}

#[cfg(not(windows))]
pub fn qpc_hz() -> u64 {
    0
}

/// HV-094: the calling thread (a track or stem load: reading, decoding, analysing) runs just below
/// normal priority, so a load that starts in the middle of a set does not take the cores from the
/// audio thread and its deck workers (the callbacks at a track load were the slowest of the soak).
#[cfg(windows)]
pub fn load_thread_priority() {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentThread() -> isize;
        fn SetThreadPriority(thread: isize, priority: i32) -> i32;
    }
    const THREAD_PRIORITY_BELOW_NORMAL: i32 = -1;
    // SAFETY: the pseudo-handle of this thread.
    unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL) };
    // once per run: what the loader and decode threads really run at (read back from Windows)
    static TOLD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !TOLD.swap(true, std::sync::atomic::Ordering::Relaxed) {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetThreadPriority(thread: isize) -> i32;
        }
        // SAFETY: the pseudo-handle of this thread.
        let p = unsafe { GetThreadPriority(GetCurrentThread()) };
        crate::health::event("load_priority", &format!("track and stem loading threads run at thread priority {p} ({}); the audio callback is reported by callback_thread", if p == THREAD_PRIORITY_BELOW_NORMAL { "below normal, as set" } else { "NOT below normal" }));
    }
}
#[cfg(not(windows))]
pub fn load_thread_priority() {}

/// The calling thread's id (the audio callback: did the driver start a new thread?).
#[cfg(windows)]
pub fn current_thread_id() -> u32 {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentThreadId() -> u32;
    }
    // SAFETY: no arguments, no memory touched.
    unsafe { GetCurrentThreadId() }
}

#[cfg(not(windows))]
pub fn current_thread_id() -> u32 {
    0
}

/// The processor cycles the calling thread has run (QueryThreadCycleTime). Against the wall time
/// of a slow callback: about equal, the thread was on a processor; much less, it was not running
/// (waiting, ready but not given a processor, or held by interrupt and DPC work, which Windows
/// does not count to the thread).
#[cfg(windows)]
pub fn thread_cycles() -> u64 {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentThread() -> isize;
        fn QueryThreadCycleTime(thread: isize, cycles: *mut u64) -> i32;
    }
    let mut c = 0u64;
    // SAFETY: this thread's pseudo handle and a local.
    unsafe { QueryThreadCycleTime(GetCurrentThread(), &mut c) };
    c
}

#[cfg(not(windows))]
pub fn thread_cycles() -> u64 {
    0
}

/// The calling thread's priority now (the kernel's 0–31, from its basic information) in the high
/// half, and its priority level (GetThreadPriority: 15 time-critical, 2 highest ...) in the low.
#[cfg(windows)]
pub fn thread_priority() -> u64 {
    #[repr(C)]
    struct BasicInformation {
        exit_status: i32,
        teb: usize,
        client: [usize; 2],
        affinity: usize,
        priority: i32,
        base_priority: i32,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentThread() -> isize;
        fn GetThreadPriority(thread: isize) -> i32;
    }
    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn NtQueryInformationThread(thread: isize, class: i32, info: *mut std::ffi::c_void, size: u32, back: *mut u32) -> i32;
    }
    const THREAD_BASIC_INFORMATION: i32 = 0;
    let mut info = BasicInformation { exit_status: 0, teb: 0, client: [0; 2], affinity: 0, priority: -1, base_priority: 0 };
    // SAFETY: this thread's pseudo handle, and the struct with its size.
    unsafe {
        NtQueryInformationThread(GetCurrentThread(), THREAD_BASIC_INFORMATION, &mut info as *mut BasicInformation as *mut _, std::mem::size_of::<BasicInformation>() as u32, std::ptr::null_mut());
        ((info.priority as u32 as u64) << 32) | GetThreadPriority(GetCurrentThread()) as u32 as u64
    }
}

#[cfg(not(windows))]
pub fn thread_priority() -> u64 {
    0
}

/// The power throttling state of a thread or process (PROCESS/THREAD_POWER_THROTTLING_STATE).
#[cfg(windows)]
#[repr(C)]
struct Throttling {
    version: u32,
    control_mask: u32,
    state_mask: u32,
}
/// EXECUTION_SPEED: run at full speed (on the fast cores of a hybrid CPU such as the laptop's
/// i7-1260P) even when Windows thinks the work is in the background. IGNORE_TIMER_RESOLUTION
/// (process only): keep the timer resolution it asks for.
#[cfg(windows)]
const THROTTLE_EXECUTION_SPEED: u32 = 0x1;
#[cfg(windows)]
const THROTTLE_IGNORE_TIMER_RESOLUTION: u32 = 0x4;

/// HV-034: the MMCSS registrations `boost_audio_thread` holds: (thread id, the handle
/// AvSetMmThreadCharacteristicsW gave, the stream that holds it). Each one is a kernel handle,
/// given back exactly once: by the thread itself when it ends normally (`MmcssGuard`), or when
/// its stream has closed (`release_audio_threads`). An ASIO driver starts its own callback thread
/// for each stream and may end it with TerminateThread, which runs no thread-exit code: a
/// registration given back only at thread exit then stays, one handle per reopen (on the mini
/// PC, 100 boosted threads ended that way left exactly 100 handles). A fixed table: the first
/// callback adds to it, and nothing on the audio thread allocates.
#[cfg(windows)]
static MMCSS_HELD: std::sync::Mutex<[(u32, isize, u64); MMCSS_SLOTS]> = std::sync::Mutex::new([(0, 0, 0); MMCSS_SLOTS]);
/// 32 in the app. A test build has room for every deck-worker pool that tests start at once (each worker holds one):
/// with 32 the table could be full when `boosted_driver_threads_leave_no_mmcss_handle_behind` ran in a busy suite, and
/// its threads then got no registration.
#[cfg(windows)]
const MMCSS_SLOTS: usize = if cfg!(test) { 1024 } else { 32 };

#[cfg(windows)]
fn mmcss_revert(h: isize) {
    #[link(name = "avrt")]
    unsafe extern "system" {
        fn AvRevertMmThreadCharacteristics(handle: isize) -> i32;
    }
    // SAFETY: a handle AvSetMmThreadCharacteristicsW gave, taken out of MMCSS_HELD under its lock,
    // so given back once (from any thread: Windows closes it even after its thread has gone).
    unsafe { AvRevertMmThreadCharacteristics(h) };
}

/// On a boosted thread: its registration is given back when the thread ends normally.
#[cfg(windows)]
struct MmcssGuard;

#[cfg(windows)]
impl Drop for MmcssGuard {
    fn drop(&mut self) {
        let tid = current_thread_id();
        let mut held = MMCSS_HELD.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(e) = held.iter_mut().find(|e| e.1 != 0 && e.0 == tid) {
            mmcss_revert(e.1);
            *e = (0, 0, 0);
        }
    }
}

#[cfg(windows)]
thread_local! {
    static MMCSS_GUARD: MmcssGuard = const { MmcssGuard };
}

/// HV-034: the stream `stream` (as given to `boost_audio_thread`) has stopped and none of its
/// callbacks runs any more: the MMCSS registrations of its threads are given back now, whether
/// the driver's threads still exist or not. Returns how many.
#[cfg(windows)]
pub fn release_audio_threads(stream: u64) -> usize {
    let mut held = MMCSS_HELD.lock().unwrap_or_else(|e| e.into_inner());
    let mut n = 0;
    for e in held.iter_mut().filter(|e| e.1 != 0 && e.2 == stream) {
        mmcss_revert(e.1);
        *e = (0, 0, 0);
        n += 1;
    }
    n
}

#[cfg(not(windows))]
pub fn release_audio_threads(_stream: u64) -> usize {
    0
}

/// The MMCSS registrations held now (HV-034 tests).
#[cfg(all(windows, test))]
pub fn audio_threads_held() -> usize {
    MMCSS_HELD.lock().unwrap_or_else(|e| e.into_inner()).iter().filter(|e| e.1 != 0).count()
}

/// Stream-scoped MMCSS registrations still held (excludes long-lived engine/workpool threads
/// tagged near `u64::MAX`, HV-034 tests).
#[cfg(all(windows, test))]
pub fn stream_audio_threads_held() -> usize {
    MMCSS_HELD.lock().unwrap_or_else(|e| e.into_inner()).iter().filter(|e| e.1 != 0 && e.2 < u64::MAX - 1024).count()
}

/// Called on the thread that calls the audio back (the ASIO driver's own thread), on each
/// stream's first callback, and again when the driver calls back on a new thread: the thread
/// joins MMCSS as "Pro Audio" (once; WASAPI's thread in cpal already has) and is never
/// power-throttled. The registration belongs to `stream` (a number the caller gives each stream)
/// until `release_audio_threads(stream)` or the thread's end. HV-032: it also leaves CPU 0 for
/// the processors `plan_audio_cpus` chose; the USB host controller's DPCs run on CPU 0 every 5 ms
/// for 1–2 ms each (USBXHCI.SYS, a quarter of that core, soak of 7 Nov), and a callback that
/// began on CPU 0 there ran 28.7 ms. Returns the `BOOST_*` bits that hold.
#[cfg(windows)]
pub fn boost_audio_thread(stream: u64) -> u32 {
    #[link(name = "avrt")]
    unsafe extern "system" {
        fn AvSetMmThreadCharacteristicsW(task: *const u16, index: *mut u32) -> isize;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentThread() -> isize;
        fn SetThreadAffinityMask(thread: isize, mask: usize) -> usize;
        fn SetThreadInformation(thread: isize, class: i32, info: *const std::ffi::c_void, size: u32) -> i32;
    }
    const THREAD_POWER_THROTTLING: i32 = 3;
    let mut got = 0;
    let tid = current_thread_id();
    let mmcss = {
        let mut held = MMCSS_HELD.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(e) = held.iter_mut().find(|e| e.1 != 0 && e.0 == tid) {
            // a thread the driver keeps from stream to stream: the registration is this stream's now
            e.2 = stream;
            true
        } else if let Some(e) = held.iter_mut().find(|e| e.1 == 0) {
            // the guard first, so a thread that cannot run thread-exit code never gets a handle
            if MMCSS_GUARD.try_with(|_| ()).is_ok() {
                let task: [u16; 10] = [b'P' as u16, b'r' as u16, b'o' as u16, b' ' as u16, b'A' as u16, b'u' as u16, b'd' as u16, b'i' as u16, b'o' as u16, 0];
                let mut index = 0u32;
                // SAFETY: a NUL-terminated name and a place for the index; the handle is kept in
                // MMCSS_HELD and given back from there.
                let h = unsafe { AvSetMmThreadCharacteristicsW(task.as_ptr(), &mut index) };
                if h != 0 {
                    *e = (tid, h, stream);
                }
                h != 0
            } else {
                false
            }
        } else {
            // the table is full (a stream left behind by a stuck driver, many times over): no
            // MMCSS rather than a handle nobody gives back
            false
        }
    };
    if mmcss {
        got |= BOOST_MMCSS;
    }
    let t = Throttling { version: 1, control_mask: THROTTLE_EXECUTION_SPEED, state_mask: 0 };
    // SAFETY: the struct and its size, for this thread.
    if unsafe { SetThreadInformation(GetCurrentThread(), THREAD_POWER_THROTTLING, &t as *const Throttling as *const _, std::mem::size_of::<Throttling>() as u32) } != 0 {
        got |= BOOST_NO_THROTTLE;
    }
    let mask = AUDIO_CPUS.load(std::sync::atomic::Ordering::Relaxed);
    // SAFETY: the mask for this thread only.
    if mask != 0 && unsafe { SetThreadAffinityMask(GetCurrentThread(), mask) } != 0 {
        got |= BOOST_CPUS;
    }
    got
}

#[cfg(not(windows))]
pub fn boost_audio_thread(_stream: u64) -> u32 {
    0
}

/// At the start: Windows is told not to power-throttle Harvesta (the whole process) when its
/// window is not in front or the screen is off. Only this process, until it ends.
#[cfg(windows)]
pub fn no_power_throttling() -> bool {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> isize;
        fn SetProcessInformation(process: isize, class: i32, info: *const std::ffi::c_void, size: u32) -> i32;
    }
    const PROCESS_POWER_THROTTLING: i32 = 4;
    let t = Throttling { version: 1, control_mask: THROTTLE_EXECUTION_SPEED | THROTTLE_IGNORE_TIMER_RESOLUTION, state_mask: 0 };
    // SAFETY: the struct and its size, for this process.
    unsafe { SetProcessInformation(GetCurrentProcess(), PROCESS_POWER_THROTTLING, &t as *const Throttling as *const _, std::mem::size_of::<Throttling>() as u32) != 0 }
}

#[cfg(not(windows))]
pub fn no_power_throttling() -> bool {
    false
}

/// HV-084 bench branch only: this process's priority ("normal" / "below"), EcoQoS ("on": Windows
/// may run it slowly and efficiently; "off": never) and processors (affinity mask).
#[cfg(windows)]
pub fn bench_process(priority: Option<&str>, ecoqos: Option<&str>, affinity: Option<u64>) {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> isize;
        fn SetPriorityClass(process: isize, class: u32) -> i32;
        fn SetProcessAffinityMask(process: isize, mask: usize) -> i32;
        fn SetProcessInformation(process: isize, class: i32, info: *const std::ffi::c_void, size: u32) -> i32;
    }
    // SAFETY: this process's pseudo handle and plain values.
    unsafe {
        let me = GetCurrentProcess();
        match priority {
            Some("normal") => {
                SetPriorityClass(me, 0x20);
            }
            Some("below") => {
                SetPriorityClass(me, 0x4000);
            }
            _ => {}
        }
        if let Some(e) = ecoqos {
            let state = if e == "on" { THROTTLE_EXECUTION_SPEED } else { 0 };
            let t = Throttling { version: 1, control_mask: THROTTLE_EXECUTION_SPEED, state_mask: state };
            SetProcessInformation(me, 4, &t as *const Throttling as *const _, std::mem::size_of::<Throttling>() as u32);
        }
        if let Some(m) = affinity.filter(|&m| m != 0) {
            SetProcessAffinityMask(me, m as usize);
        }
    }
}

/// HV-084: the physical processor cores (a core with two threads counts once; a hybrid laptop's
/// performance and efficiency cores all count). None when Windows does not say.
#[cfg(windows)]
pub fn physical_cores() -> Option<usize> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetLogicalProcessorInformation(buffer: *mut u8, len: *mut u32) -> i32;
    }
    // SYSTEM_LOGICAL_PROCESSOR_INFORMATION: ProcessorMask (pointer size), Relationship (u32),
    // then a 16-byte union, aligned to 8: 32 bytes on 64-bit Windows
    const ENTRY: usize = 16 + std::mem::size_of::<usize>() * 2;
    let mut len = 0u32;
    // SAFETY: the first call only asks for the size; the second fills a buffer of that size
    unsafe {
        GetLogicalProcessorInformation(std::ptr::null_mut(), &mut len);
        if len == 0 {
            return None;
        }
        let mut buf = vec![0u8; len as usize];
        if GetLogicalProcessorInformation(buf.as_mut_ptr(), &mut len) == 0 {
            return None;
        }
        let rel_at = std::mem::size_of::<usize>();
        let n = buf[..len as usize].chunks_exact(ENTRY).filter(|e| u32::from_le_bytes([e[rel_at], e[rel_at + 1], e[rel_at + 2], e[rel_at + 3]]) == 0).count();
        (n > 0).then_some(n)
    }
}

#[cfg(not(windows))]
pub fn physical_cores() -> Option<usize> {
    None
}

#[cfg(not(windows))]
pub fn bench_process(_: Option<&str>, _: Option<&str>, _: Option<u64>) {}

/// HV-084: Windows looks for the DLLs a DLL needs in `dir` too (OpenVINO's runtime loads its
/// own libraries from its folder). For the separation child only.
#[cfg(windows)]
pub fn dll_directory(dir: &std::path::Path) {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn SetDllDirectoryW(path: *const u16) -> i32;
    }
    let w: Vec<u16> = dir.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: a NUL-terminated wide string that lives across the call
    unsafe {
        SetDllDirectoryW(w.as_ptr());
    }
}

#[cfg(not(windows))]
pub fn dll_directory(_: &std::path::Path) {}

/// A DLL's or exe's file version (major, minor), from its version resource; None when it has none
/// or is not there.
#[cfg(windows)]
pub fn file_version(path: &std::path::Path) -> Option<(u16, u16)> {
    use std::os::windows::ffi::OsStrExt;
    use crate::win_ffi::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
    let w: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let root: Vec<u16> = "\\".encode_utf16().take(1).chain([0]).collect();
    // SAFETY: the buffer is the size Windows asks for; VS_FIXEDFILEINFO is read within it
    unsafe {
        let mut h = 0u32;
        let n = GetFileVersionInfoSizeW(w.as_ptr(), &mut h);
        if n == 0 {
            return None;
        }
        let mut buf = vec![0u8; n as usize];
        if GetFileVersionInfoW(w.as_ptr(), 0, n, buf.as_mut_ptr().cast()) == 0 {
            return None;
        }
        let (mut info, mut len) = (std::ptr::null_mut::<core::ffi::c_void>(), 0u32);
        if VerQueryValueW(buf.as_ptr().cast(), root.as_ptr(), &mut info, &mut len) == 0 || len < 52 || info.is_null() {
            return None;
        }
        // VS_FIXEDFILEINFO: dwSignature, dwStrucVersion, then dwFileVersionMS (major << 16 | minor)
        let ms = u32::from_le_bytes(std::slice::from_raw_parts((info as *const u8).add(8), 4).try_into().ok()?);
        Some(((ms >> 16) as u16, (ms & 0xFFFF) as u16))
    }
}

#[cfg(not(windows))]
pub fn file_version(_: &std::path::Path) -> Option<(u16, u16)> {
    None
}

// ---- the ASIO drivers, from the registry (HV-063) ----------------------------------------------

/// A registry as the ASIO listing reads it (Windows' own, `Registry`; the tests' a made-up tree).
/// Keys are whole paths from their root: `HKLM\SOFTWARE\ASIO`, `HKCR\CLSID\{...}`.
pub trait RegTree {
    /// The names of a key's subkeys, in the registry's order; None when the key is not there.
    fn subkeys(&self, key: &str) -> Option<Vec<String>>;
    /// A text value of a key ("" = the key's default value); None when it is not there.
    fn text(&self, key: &str, value: &str) -> Option<String>;
    /// Is there a file at `path`?
    fn file_exists(&self, path: &str) -> bool;
}

/// Where every ASIO driver registers itself (the ASIO SDK's asiolist.cpp reads the same key).
pub const ASIO_KEY: &str = r"HKLM\SOFTWARE\ASIO";

/// An installed ASIO driver as its registry key says, without loading it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AsioDriver {
    /// The name the ASIO SDK (and so cpal) gives it: its Description, else the key's name, cut
    /// as the SDK cuts it.
    pub name: String,
    /// The subkey's name under `ASIO_KEY`.
    pub key: String,
    pub clsid: String,
    pub description: Option<String>,
}

/// The ASIO SDK's names are 32 bytes with the terminator: a longer one keeps 28 and ends in "...".
fn asio_sdk_name(full: &str) -> String {
    if full.chars().count() < 32 {
        return full.to_string();
    }
    let mut s: String = full.chars().take(28).collect();
    s.push_str("...");
    s
}

/// `%NAME%` parts of a path from the environment (an InprocServer32 path may be REG_EXPAND_SZ).
fn expand_env(path: &str) -> String {
    let mut out = String::new();
    let mut rest = path;
    while let Some(a) = rest.find('%') {
        let Some(b) = rest[a + 1..].find('%') else { break };
        out.push_str(&rest[..a]);
        let name = &rest[a + 1..a + 1 + b];
        match std::env::var(name) {
            Ok(v) if !name.is_empty() => out.push_str(&v),
            _ => out.push_str(&rest[a..a + b + 2]),
        }
        rest = &rest[a + b + 2..];
    }
    out.push_str(rest);
    out
}

/// The installed ASIO drivers in the registry's order, as the ASIO SDK lists them: each subkey of
/// `ASIO_KEY` with a CLSID whose InprocServer32 file is there. Nothing is loaded.
pub fn asio_drivers_in(reg: &dyn RegTree) -> Vec<AsioDriver> {
    let Some(keys) = reg.subkeys(ASIO_KEY) else { return Vec::new() };
    keys.into_iter()
        .filter_map(|key| {
            let sub = format!(r"{ASIO_KEY}\{key}");
            let clsid = reg.text(&sub, "CLSID")?.trim().to_string();
            if clsid.is_empty() {
                return None;
            }
            let dll = expand_env(reg.text(&format!(r"HKCR\CLSID\{clsid}\InprocServer32"), "")?.trim());
            // the SDK skips a driver whose file is gone; a bare file name is looked for by Windows
            if dll.is_empty() || (std::path::Path::new(&dll).is_absolute() && !reg.file_exists(&dll)) {
                return None;
            }
            let description = reg.text(&sub, "Description").filter(|d| !d.trim().is_empty());
            let name = asio_sdk_name(description.as_deref().unwrap_or(&key));
            Some(AsioDriver { name, key, clsid, description })
        })
        .collect()
}

/// The installed ASIO drivers (Windows' registry), without loading any.
pub fn asio_drivers() -> Vec<AsioDriver> {
    asio_drivers_in(&Registry)
}

/// Windows' registry, read only.
pub struct Registry;

#[cfg(windows)]
mod registry {
    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn RegOpenKeyExW(key: isize, subkey: *const u16, options: u32, sam: u32, out: *mut isize) -> i32;
        fn RegEnumKeyExW(key: isize, index: u32, name: *mut u16, len: *mut u32, reserved: *mut u32, class: *mut u16, class_len: *mut u32, written: *mut u64) -> i32;
        fn RegQueryValueExW(key: isize, name: *const u16, reserved: *mut u32, kind: *mut u32, data: *mut u8, size: *mut u32) -> i32;
        fn RegCloseKey(key: isize) -> i32;
    }
    const HKEY_CLASSES_ROOT: isize = 0x8000_0000u32 as i32 as isize;
    const HKEY_LOCAL_MACHINE: isize = 0x8000_0002u32 as i32 as isize;
    const KEY_READ: u32 = 0x2_0019;
    const REG_SZ: u32 = 1;
    const REG_EXPAND_SZ: u32 = 2;
    const ERROR_MORE_DATA: i32 = 234;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// An open key, closed when dropped.
    pub struct Key(isize);
    impl Drop for Key {
        fn drop(&mut self) {
            // SAFETY: a handle RegOpenKeyExW gave, closed once
            unsafe { RegCloseKey(self.0) };
        }
    }

    pub fn open(path: &str) -> Option<Key> {
        let (root, sub) = match path.split_once('\\') {
            Some(("HKLM", s)) => (HKEY_LOCAL_MACHINE, s),
            Some(("HKCR", s)) => (HKEY_CLASSES_ROOT, s),
            _ => return None,
        };
        let s = wide(sub);
        let mut h = 0isize;
        // SAFETY: a NUL-terminated name and a local for the handle
        (unsafe { RegOpenKeyExW(root, s.as_ptr(), 0, KEY_READ, &mut h) } == 0).then_some(Key(h))
    }

    pub fn subkeys(k: &Key) -> Vec<String> {
        let mut out = Vec::new();
        for i in 0.. {
            // a key name is at most 255 characters
            let mut buf = [0u16; 256];
            let mut len = buf.len() as u32;
            // SAFETY: the buffer with its size in characters; the rest is not asked for
            let r = unsafe { RegEnumKeyExW(k.0, i, buf.as_mut_ptr(), &mut len, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut()) };
            if r != 0 {
                break;
            }
            out.push(String::from_utf16_lossy(&buf[..(len as usize).min(buf.len())]));
        }
        out
    }

    pub fn text(k: &Key, value: &str) -> Option<String> {
        let n = wide(value);
        let mut buf = vec![0u16; 260];
        loop {
            let (mut kind, mut size) = (0u32, (buf.len() * 2) as u32);
            // SAFETY: the buffer with its size in bytes
            let r = unsafe { RegQueryValueExW(k.0, n.as_ptr(), std::ptr::null_mut(), &mut kind, buf.as_mut_ptr().cast(), &mut size) };
            if r == ERROR_MORE_DATA && buf.len() < 32 * 1024 {
                buf = vec![0u16; (size as usize / 2) + 1];
                continue;
            }
            if r != 0 || (kind != REG_SZ && kind != REG_EXPAND_SZ) {
                return None;
            }
            let chars = &buf[..(size as usize / 2).min(buf.len())];
            let end = chars.iter().position(|&c| c == 0).unwrap_or(chars.len());
            return Some(String::from_utf16_lossy(&chars[..end]));
        }
    }
}

#[cfg(windows)]
impl RegTree for Registry {
    fn subkeys(&self, key: &str) -> Option<Vec<String>> {
        registry::open(key).map(|k| registry::subkeys(&k))
    }
    fn text(&self, key: &str, value: &str) -> Option<String> {
        registry::open(key).and_then(|k| registry::text(&k, value))
    }
    fn file_exists(&self, path: &str) -> bool {
        std::path::Path::new(path).is_file()
    }
}

#[cfg(not(windows))]
impl RegTree for Registry {
    fn subkeys(&self, _key: &str) -> Option<Vec<String>> {
        None
    }
    fn text(&self, _key: &str, _value: &str) -> Option<String> {
        None
    }
    fn file_exists(&self, path: &str) -> bool {
        std::path::Path::new(path).is_file()
    }
}

// ---------------------------------------------------------------- drag and drop (HV-087)

/// This process runs elevated ("as administrator"). Windows then blocks files dragged in from
/// Explorer (which runs unelevated). None: not known.
#[cfg(windows)]
pub fn process_elevated() -> Option<bool> {
    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn OpenProcessToken(process: isize, access: u32, token: *mut isize) -> i32;
        fn GetTokenInformation(token: isize, class: u32, info: *mut std::ffi::c_void, len: u32, ret: *mut u32) -> i32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> isize;
    }
    use crate::win_ffi::close_handle as CloseHandle;
    const TOKEN_QUERY: u32 = 0x8;
    const TOKEN_ELEVATION: u32 = 20;
    let mut token = 0isize;
    // SAFETY: this process's pseudo handle and a local for the token.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
        return None;
    }
    let (mut elevated, mut ret) = (0u32, 0u32);
    // SAFETY: TOKEN_ELEVATION is one DWORD; the token is ours and closed once.
    let ok = unsafe {
        let ok = GetTokenInformation(token, TOKEN_ELEVATION, &mut elevated as *mut u32 as *mut _, 4, &mut ret);
        CloseHandle(token);
        ok
    };
    (ok != 0).then_some(elevated != 0)
}

#[cfg(not(windows))]
pub fn process_elevated() -> Option<bool> {
    None
}

/// HV-175: this process's integrity level from its token ("low", "medium", "high", "system"): a standard-user process is
/// medium, an elevated one high. None: not known.
#[cfg(windows)]
pub fn process_integrity() -> Option<&'static str> {
    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn OpenProcessToken(process: isize, access: u32, token: *mut isize) -> i32;
        fn GetTokenInformation(token: isize, class: u32, info: *mut std::ffi::c_void, len: u32, ret: *mut u32) -> i32;
        fn GetSidSubAuthorityCount(sid: *mut std::ffi::c_void) -> *mut u8;
        fn GetSidSubAuthority(sid: *mut std::ffi::c_void, n: u32) -> *mut u32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> isize;
    }
    use crate::win_ffi::close_handle as CloseHandle;
    const TOKEN_QUERY: u32 = 0x8;
    const TOKEN_INTEGRITY_LEVEL: u32 = 25;
    let mut token = 0isize;
    // SAFETY: this process's pseudo handle and a local for the token.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
        return None;
    }
    let mut buf = [0u64; 32];
    let mut ret = 0u32;
    // SAFETY: the buffer (256 bytes, aligned) holds a TOKEN_MANDATORY_LABEL whose SID points into it; the token is closed once.
    let rid = unsafe {
        let ok = GetTokenInformation(token, TOKEN_INTEGRITY_LEVEL, buf.as_mut_ptr().cast(), 256, &mut ret);
        CloseHandle(token);
        if ok == 0 {
            return None;
        }
        let sid = *(buf.as_ptr() as *const *mut std::ffi::c_void);
        let n = *GetSidSubAuthorityCount(sid);
        if n == 0 {
            return None;
        }
        *GetSidSubAuthority(sid, n as u32 - 1)
    };
    Some(match rid {
        0..=0xFFF => "untrusted",
        0x1000..=0x1FFF => "low",
        0x2000..=0x2FFF => "medium",
        0x3000..=0x3FFF => "high",
        _ => "system",
    })
}

#[cfg(not(windows))]
pub fn process_integrity() -> Option<&'static str> {
    None
}

/// The calling thread's COM apartment, in short words ("STA", "main STA", "MTA", "not
/// initialised"). Explorer drops need the window's thread to be an STA with OLE set up.
#[cfg(windows)]
pub fn com_apartment() -> String {
    #[link(name = "ole32")]
    unsafe extern "system" {
        fn CoGetApartmentType(kind: *mut i32, qualifier: *mut i32) -> i32;
    }
    const CO_E_NOTINITIALIZED: i32 = 0x8004_01F0_u32 as i32;
    let (mut kind, mut qualifier) = (-1i32, 0i32);
    // SAFETY: reads the calling thread's COM state into two locals.
    let hr = unsafe { CoGetApartmentType(&mut kind, &mut qualifier) };
    if hr == CO_E_NOTINITIALIZED {
        return "not initialised".into();
    }
    if hr != 0 {
        return format!("not known (HRESULT {:#010x})", hr as u32);
    }
    match kind {
        0 => "STA".into(),
        1 => "MTA".into(),
        2 => "neutral".into(),
        3 => "main STA".into(),
        k => format!("type {k}"),
    }
}

#[cfg(not(windows))]
pub fn com_apartment() -> String {
    "not Windows".into()
}

/// The mouse pointer on the screen, in physical pixels. Windows sends no pointer moves while
/// something is dragged in from Explorer, so the drop place is read here.
#[cfg(windows)]
pub fn cursor_px() -> Option<(f32, f32)> {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetCursorPos(p: *mut [i32; 2]) -> i32;
    }
    let mut p = [0i32; 2];
    // SAFETY: a POINT (two LONGs) to fill.
    (unsafe { GetCursorPos(&mut p) } != 0).then_some((p[0] as f32, p[1] as f32))
}

#[cfg(not(windows))]
pub fn cursor_px() -> Option<(f32, f32)> {
    None
}

/// The user's Music folder as Windows knows it (FOLDERID_Music: it may be moved, for example to
/// OneDrive), else `%USERPROFILE%\Music`.
#[cfg(windows)]
pub fn known_music_folder() -> std::path::PathBuf {
    use std::os::windows::ffi::OsStringExt;
    #[repr(C)]
    struct Guid(u32, u16, u16, [u8; 8]);
    #[link(name = "shell32")]
    unsafe extern "system" {
        fn SHGetKnownFolderPath(id: *const Guid, flags: u32, token: isize, path: *mut *mut u16) -> i32;
    }
    #[link(name = "ole32")]
    unsafe extern "system" {
        fn CoTaskMemFree(p: *mut std::ffi::c_void);
    }
    const FOLDERID_MUSIC: Guid = Guid(0x4BD8_D571, 0x6D19, 0x48D3, [0xBE, 0x97, 0x42, 0x22, 0x20, 0x08, 0x0E, 0x43]);
    let mut p: *mut u16 = std::ptr::null_mut();
    // SAFETY: the folder id, and a pointer Windows fills with a NUL-terminated string that is
    // freed with CoTaskMemFree (also on failure, as documented).
    let hr = unsafe { SHGetKnownFolderPath(&FOLDERID_MUSIC, 0, 0, &mut p) };
    let mut out = None;
    if hr == 0 && !p.is_null() {
        // SAFETY: a NUL-terminated wide string from Windows.
        let s = unsafe {
            let mut n = 0;
            while *p.add(n) != 0 {
                n += 1;
            }
            std::slice::from_raw_parts(p, n)
        };
        out = Some(std::path::PathBuf::from(std::ffi::OsString::from_wide(s)));
    }
    // SAFETY: as above (a null pointer is allowed).
    unsafe { CoTaskMemFree(p as *mut _) };
    out.filter(|d| !d.as_os_str().is_empty()).unwrap_or_else(crate::library::user_music_folder)
}

#[cfg(not(windows))]
pub fn known_music_folder() -> std::path::PathBuf {
    crate::library::user_music_folder()
}

/// A made-up registry for tests: keys and value names match without regard to case, as Windows'.
#[cfg(test)]
#[derive(Default)]
pub struct FakeReg {
    /// (key, subkey names in order)
    pub keys: Vec<(String, Vec<String>)>,
    /// (key, value name, text)
    pub values: Vec<(String, String, String)>,
    pub files: Vec<String>,
    /// Calls made (subkeys and text), to tell a listing that read nothing.
    pub reads: std::sync::atomic::AtomicU32,
}

#[cfg(test)]
impl FakeReg {
    /// One ASIO driver: its key under `ASIO_KEY`, CLSID, Description (if any) and DLL.
    pub fn driver(&mut self, key: &str, clsid: &str, description: Option<&str>, dll: &str) {
        match self.keys.iter_mut().find(|(k, _)| k.eq_ignore_ascii_case(ASIO_KEY)) {
            Some((_, subs)) => subs.push(key.to_string()),
            None => self.keys.push((ASIO_KEY.to_string(), vec![key.to_string()])),
        }
        let sub = format!(r"{ASIO_KEY}\{key}");
        self.values.push((sub.clone(), "CLSID".into(), clsid.into()));
        if let Some(d) = description {
            self.values.push((sub, "Description".into(), d.into()));
        }
        self.values.push((format!(r"HKCR\CLSID\{clsid}\InprocServer32"), String::new(), dll.into()));
        self.files.push(dll.to_string());
    }
}

#[cfg(test)]
impl RegTree for FakeReg {
    fn subkeys(&self, key: &str) -> Option<Vec<String>> {
        self.reads.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.keys.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, s)| s.clone())
    }
    fn text(&self, key: &str, value: &str) -> Option<String> {
        self.reads.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.values.iter().find(|(k, n, _)| k.eq_ignore_ascii_case(key) && n.eq_ignore_ascii_case(value)).map(|(_, _, t)| t.clone())
    }
    fn file_exists(&self, path: &str) -> bool {
        self.files.iter().any(|f| f.eq_ignore_ascii_case(path))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drag_and_drop_facts_are_known() {
        if cfg!(windows) {
            assert!(process_elevated().is_some());
            // a test thread may or may not have COM set up; the answer is always words
            assert!(!com_apartment().is_empty());
            assert!(!known_music_folder().as_os_str().is_empty());
        }
    }

    #[test]
    fn rss_is_known() {
        if cfg!(windows) {
            assert!(process_rss_bytes().is_some_and(|b| b > 1024 * 1024));
        }
    }

    #[test]
    fn the_audio_callback_takes_the_fast_cores_but_the_one_cpu_0_is_on() {
        // the laptop's i7-1260P: 4 fast cores with 2 processors each (0–7), 8 slow ones (8–15)
        let mut laptop: Vec<(u8, usize)> = (0..4).map(|c| (1, 0b11 << (2 * c))).collect();
        laptop.extend((8..16).map(|p| (0, 1 << p)));
        assert_eq!(audio_cpus(&laptop, 0xFFFF), 0xFC);
        assert_eq!(cpu_list(0xFC), "2–7");
        // a process kept off some of them
        assert_eq!(audio_cpus(&laptop, 0xFF0F), 0x0C);
        assert_eq!(audio_cpus(&laptop, 0xFF03), 0xFF00);
        // every core alike, one processor each
        let even: Vec<(u8, usize)> = (0..4).map(|p| (0, 1 << p)).collect();
        assert_eq!(audio_cpus(&even, 0xF), 0xE);
        // nothing known of the cores; a single processor
        assert_eq!(audio_cpus(&[], 0xFF), 0xFE);
        assert_eq!(audio_cpus(&[(0, 1)], 1), 0);
        assert_eq!(cpu_list(0b1_0000_1011), "0–1, 3, 8");
        assert_eq!(cpu_list(0), "");
        if cfg!(windows) {
            // this computer's own cores cover its processors, each processor once
            let cores = processor_cores();
            let all = cores.iter().fold(0usize, |m, c| m | c.1);
            assert!(!cores.is_empty() && all & process_cpus() == process_cpus(), "{cores:?}");
            assert_eq!(cores.iter().map(|c| c.1.count_ones()).sum::<u32>(), all.count_ones());
            assert!(cpu_mhz_from_registry() > 0);
            assert!(thread_cycles() > 0);
            assert!((thread_priority() >> 32) as u32 <= 31);
        }
    }

    #[test]
    fn usb_ids_are_counted_per_device() {
        let ids = [
            "USB\\VID_17CC&PID_2305\\A1",
            "usb\\vid_17cc&pid_2305\\B2",
            "USB\\VID_17CC&PID_2305&MI_00\\7&1234&0&0000",
            "USB\\VID_17CC&PID_1500\\C3",
            "USB\\ROOT_HUB30\\4&1",
        ];
        assert_eq!(count_usb_ids(&ids, 0x17CC, 0x2305), 2);
        assert_eq!(count_usb_ids(&ids, 0x17CC, 0x1500), 1);
        assert_eq!(count_usb_ids(&ids, 0x1234, 0x0001), 0);
        let none: [&str; 0] = [];
        assert_eq!(count_usb_ids(&none, 0x17CC, 0x2305), 0);
        assert_eq!(count_usb_vendor(&ids, 0x17CC), 3);
        assert_eq!(count_usb_vendor(&ids, 0x22F0), 0);
    }

    #[test]
    fn usb_and_midi_queries_run() {
        if cfg!(windows) {
            // works on any PC; the count itself depends on what is plugged in
            assert!(usb_device_count(0x17CC, 0x2305).is_some());
        }
        let _ = midi_in_names();
    }

    #[test]
    fn asio_drivers_are_listed_from_their_registry_keys_as_the_sdk_names_them() {
        let mut reg = FakeReg::default();
        reg.driver("ASIO4ALL v2", "{232685C6-6548-49D8-846D-4141A3EF7560}", Some("ASIO4ALL v2"), r"C:\Program Files (x86)\ASIO4ALL v2\asio4all64.dll");
        reg.driver("XONE_DB2", "{11111111-2222-3333-4444-555555555555}", Some("XONE:DB2"), r"C:\Windows\System32\XONE_DB2_x64.dll");
        // no Description: the key's name
        reg.driver("Generic Low Latency ASIO Driver", "{A1}", None, r"C:\x\asio.dll");
        // a long Description is cut as the SDK cuts it (31 bytes and a terminator)
        reg.driver("Long", "{B2}", Some("Focusrite USB ASIO Driver For Many Devices"), r"C:\x\focusrite.dll");
        // the file is gone (uninstalled): left out, as the SDK leaves it out
        reg.driver("Gone", "{C3}", Some("Gone ASIO"), r"C:\x\gone.dll");
        reg.files.retain(|f| f != r"C:\x\gone.dll");
        // no CLSID, or a CLSID without a server: left out
        reg.keys[0].1.push("Broken".into());
        reg.keys[0].1.push("NoServer".into());
        reg.values.push((format!(r"{ASIO_KEY}\NoServer"), "clsid".into(), "{D4}".into()));
        let got = asio_drivers_in(&reg);
        let names: Vec<&str> = got.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names, ["ASIO4ALL v2", "XONE:DB2", "Generic Low Latency ASIO Driver", "Focusrite USB ASIO Driver Fo..."]);
        assert_eq!(names[3].len(), 31);
        assert_eq!(got[1].key, "XONE_DB2");
        assert_eq!(got[1].clsid, "{11111111-2222-3333-4444-555555555555}");
        assert_eq!(got[2].description, None);
        // no ASIO key at all: nothing, and no error
        assert!(asio_drivers_in(&FakeReg::default()).is_empty());
        // a path from the environment, and a bare file name (Windows looks for it)
        assert_eq!(expand_env("%NO_SUCH_VAR_HV063%\\a.dll"), "%NO_SUCH_VAR_HV063%\\a.dll");
        let mut reg = FakeReg::default();
        reg.driver("Bare", "{E5}", None, "bare.dll");
        reg.files.clear();
        assert_eq!(asio_drivers_in(&reg).len(), 1);
        // Windows' own registry reads without loading anything (a PC without ASIO lists none)
        let _ = asio_drivers();
    }

    #[test]
    fn clock_formats() {
        let us = TimeFmt::from_pattern("h:mm tt", "AM", "PM");
        assert_eq!(us.format(21, 45), "9:45 PM");
        assert_eq!(us.format(0, 5), "12:05 AM");
        assert_eq!(us.format(12, 0), "12:00 PM");
        assert_eq!(us.format(9, 7), "9:07 AM");
        let de = TimeFmt::from_pattern("HH:mm", "", "");
        assert_eq!(de.format(21, 45), "21:45");
        assert_eq!(de.format(7, 3), "07:03");
        let h24 = TimeFmt::from_pattern("H:mm", "", "");
        assert_eq!(h24.format(7, 3), "7:03");
        let lz = TimeFmt::from_pattern("hh:mm tt", "am", "pm");
        assert_eq!(lz.format(13, 30), "01:30 pm");
        let _ = time_fmt();
    }

    #[test]
    fn audio_kinds() {
        assert_eq!(audio_kind(false, "x"), AudioKind::None);
        assert_eq!(audio_kind(true, "Speakers (Realtek(R) Audio) (WASAPI)"), AudioKind::BuiltIn);
        assert_eq!(audio_kind(true, "Komplete Audio 6"), AudioKind::External);
        // the call works (a desktop has no battery; then only the AC state is known)
        if let Some(b) = battery() {
            assert!(b.percent.map(|p| p <= 100).unwrap_or(true));
        }
    }

    #[cfg(windows)]
    #[test]
    fn handles_are_counted_by_type() {
        let types = handle_types().expect("ProcessHandleInformation");
        let total: u32 = types.iter().map(|t| t.1).sum();
        let all = process_handles().unwrap();
        // other test threads open and close handles meanwhile
        assert!(total.abs_diff(all) < 200, "{total} by type, {all} in all: {types:?}");
        for want in ["Event", "Thread", "File"] {
            assert!(types.iter().any(|t| t.0 == want && t.1 > 0), "no {want} handle in {types:?}");
        }
    }

    /// HV-034: a driver's callback threads (made with CreateThread, not by Rust), boosted on their
    /// first callback: one that ends normally gives its MMCSS handle back itself, one the driver
    /// ends with TerminateThread (no thread-exit code runs) has it given back when its stream is
    /// released. Before, the second leaked one handle per stream.
    #[cfg(windows)]
    #[test]
    fn boosted_driver_threads_leave_no_mmcss_handle_behind() {
        use std::ffi::c_void;
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn CreateThread(sa: *const c_void, stack: usize, start: unsafe extern "system" fn(*mut c_void) -> u32, param: *mut c_void, flags: u32, id: *mut u32) -> isize;
            fn WaitForSingleObject(h: isize, ms: u32) -> u32;
            fn TerminateThread(h: isize, code: u32) -> i32;
            fn Sleep(ms: u32);
        }
        use crate::win_ffi::close_handle as CloseHandle;
        static BOOSTED: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        const STREAM: u64 = 0xB00_0034;
        // SAFETY (both): thread entry points; `param` is unused
        unsafe extern "system" fn ends(_: *mut c_void) -> u32 {
            BOOSTED.fetch_or(boost_audio_thread(STREAM), std::sync::atomic::Ordering::SeqCst);
            0
        }
        unsafe extern "system" fn killed(_: *mut c_void) -> u32 {
            BOOSTED.fetch_or(boost_audio_thread(STREAM + 1) | 0x8000, std::sync::atomic::Ordering::SeqCst);
            unsafe { Sleep(60_000) };
            0
        }
        let run = |f: unsafe extern "system" fn(*mut c_void) -> u32, kill: bool, n: usize| {
            for _ in 0..n {
                BOOSTED.store(0, std::sync::atomic::Ordering::SeqCst);
                // SAFETY: a thread on a plain function; its handle is waited for and closed here
                unsafe {
                    let t = CreateThread(std::ptr::null(), 0, f, std::ptr::null_mut(), 0, std::ptr::null_mut());
                    assert_ne!(t, 0);
                    if kill {
                        // only once it sleeps (boosted, holding no lock)
                        while BOOSTED.load(std::sync::atomic::Ordering::SeqCst) & 0x8000 == 0 {
                            Sleep(1);
                        }
                        TerminateThread(t, 0);
                    }
                    WaitForSingleObject(t, 10_000);
                    CloseHandle(t);
                }
                assert_ne!(BOOSTED.load(std::sync::atomic::Ordering::SeqCst) & BOOST_MMCSS, 0, "the thread joined MMCSS ({} registrations held in all)", audio_threads_held());
            }
        };
        run(ends, false, 60);
        assert_eq!(release_audio_threads(STREAM), 0, "a thread that ended gave its registration back itself");
        // (fewer than the table holds: a stream has one or two threads, not dozens)
        run(killed, true, 20);
        // the killed threads' registrations are still held (20 kernel handles), and go with their
        // stream; the count is taken just around the release (other tests' threads and files
        // make it move a little over a longer time)
        let held = process_handles().unwrap() as i64;
        assert_eq!(release_audio_threads(STREAM + 1), 20);
        let freed = held - process_handles().unwrap() as i64;
        assert!(freed >= 15, "releasing 20 registrations closed only {freed} handles");
        assert_eq!(release_audio_threads(STREAM + 1), 0);
    }
}

#[cfg(all(test, windows))]
mod core_tests {
    #[test]
    fn physical_cores_are_counted_once_each() {
        let logical = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1);
        let n = super::physical_cores().expect("Windows says");
        // between half the logical processors (two threads a core) and all of them
        assert!(n >= logical.div_ceil(2) && n <= logical, "{n} cores, {logical} logical");
    }
}

#[cfg(all(test, windows))]
mod close_forensics_tests {
    /// The close line's two facts: both are read without failing (the foreground program may be unknown
    /// in a headless session, the input age is a plain number).
    #[test]
    fn the_input_age_and_the_foreground_program_can_be_read() {
        if let Some(s) = super::seconds_since_input() {
            assert!(s >= 0.0 && s < 1.0e7, "{s}");
        }
        let _ = super::foreground_program();
    }
}

#[cfg(test)]
mod sim_ram_tests {
    use super::*;

    /// HV-144a: the simulated RAM counts in a test build only, and only a sensible number.
    #[test]
    fn the_simulated_ram_is_used_in_a_test_build_and_ignored_in_a_release() {
        assert_eq!(simulated_ram_from(Some("4096"), true), Some(4096 << 20));
        assert_eq!(simulated_ram_from(Some(" 2048 "), true), Some(2048 << 20));
        assert_eq!(simulated_ram_from(Some("4096"), false), None, "a release build ignores it");
        assert_eq!(simulated_ram_from(None, true), None);
        for bad in ["", "0", "-1", "four", "4 GB"] {
            assert_eq!(simulated_ram_from(Some(bad), true), None, "{bad}");
        }
        // it is what the notice measures against: 3 GB held on a simulated 4 GB machine
        let held = 3_000_000_000u64;
        assert!(crate::memguard::load_notice(held, simulated_ram_from(Some("4096"), true)).is_some());
        assert!(crate::memguard::load_notice(held, simulated_ram_from(Some("16384"), true)).is_none());
    }
}
