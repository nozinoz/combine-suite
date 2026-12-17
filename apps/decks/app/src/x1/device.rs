use super::*;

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
    pub(crate) reconnect: Mutex<Vec<String>>,    /// Units showing every LED until then (`led_test`).
    pub(crate) led_test: Mutex<Vec<(String, Instant)>>,    /// `FIRST_REPORT_WAIT` in ms where not 0 (the tests wait less).
    pub first_wait_ms: AtomicU64,
}

/// The running X1 modules, for `request_reconnect` and `led_test`.
pub(crate) static REGISTRY: Mutex<Vec<std::sync::Weak<Shared>>> = Mutex::new(Vec::new());
/// How long `led_test` lights every LED.
pub const LED_TEST: Duration = Duration::from_millis(1000);

/// Makes a module reachable by `request_reconnect` and `led_test`.
pub fn register(shared: &Arc<Shared>) {
    if let Ok(mut g) = REGISTRY.lock() {
        g.retain(|w| w.strong_count() > 0);
        g.push(Arc::downgrade(shared));
    }
}
pub(crate) fn registered() -> Vec<Arc<Shared>> {    REGISTRY.lock().map(|g| g.iter().filter_map(|w| w.upgrade()).collect()).unwrap_or_default()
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
    pub(crate) fn take_reconnect(&self, serial: &str) -> bool {
        let Ok(mut g) = self.reconnect.lock() else { return false };
        let n = g.len();
        g.retain(|s| s != serial);
        g.len() != n
    }
    /// The LED test is on for the unit.
    pub(crate) fn testing_leds(&self, serial: &str) -> bool {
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
    pub(crate) fn set_state(&self, serial: &str, st: UnitState) {
        if let Ok(mut g) = self.units.lock() {
            if let Some(u) = g.iter_mut().find(|u| u.serial == serial) {
                u.state = st;
            }
        }
    }
    pub(crate) fn leds(&self, serial: &str) -> Option<[u8; NLEDS]> {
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
    pub(crate) fn first_wait(&self) -> Duration {
        match self.first_wait_ms.load(Ordering::Relaxed) {
            0 => FIRST_REPORT_WAIT,
            ms => Duration::from_millis(ms),
        }
    }
    /// Changes a unit's recovery.
    pub(crate) fn recovery(&self, serial: &str, f: impl FnOnce(&mut Recovery)) {
        if let Ok(mut g) = self.units.lock() {
            if let Some(u) = g.iter_mut().find(|u| u.serial == serial) {
                f(&mut u.recovery);
            }
        }
    }
    pub(crate) fn recovery_of(&self, serial: &str) -> Recovery {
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
pub(crate) const READ_SLICE_MS: u32 = 8;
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
pub(crate) const REOPEN_FOR_REPORT: &str = "no report: reopening";/// Between closing a unit's handle and opening it again for the recovery.
pub(crate) const REOPEN_PAUSE: Duration = Duration::from_millis(100);
/// Reads and lights an open unit until it fails (the error) or `stop`. While the unit has given
/// no report, every `Shared::first_wait` the next recovery step (`next_step`): the start sequence
/// again, then (returning `REOPEN_FOR_REPORT`) a reopen, at most `MAX_REOPENS` times; after that it
/// only keeps reading. Reports are taken whenever they come.
pub(crate) fn session(serial: &str, link: &mut dyn Link, shared: &Shared, tx: &Sender<Msg>, wake: &Wake) -> String {    let mut parser = Parser::default();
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
pub(crate) mod win {    use super::*;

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
    pub(crate) fn interface_paths() -> Vec<String> {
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
        #[ignore = "perf-gate: median-of-3 under 500ms cancel probe"]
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

