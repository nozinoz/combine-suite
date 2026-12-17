use super::*;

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
pub(crate) static STREAMS_OPEN: AtomicU32 = AtomicU32::new(0);
/// Held by a stream of this program from its open until it has stopped (`CpalStreams`).
pub(crate) struct StreamMark;
impl StreamMark {
    pub(crate) fn new() -> StreamMark {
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
pub(crate) enum WatchWhy {    Start,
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
    pub(crate) fn text(self) -> &'static str {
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
pub(crate) trait WatchSource {    /// The outputs of one sound system by name only: no device is opened or asked for its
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
pub(crate) struct WatchCore {    pub(crate) lists: Vec<(String, Vec<DevInfo>)>,    /// No notifications from Windows: every sound system is looked at on `WATCH_EVERY`.
    pub(crate) poll_all: bool,    pub(crate) started: bool,    /// The first notification of a burst not listed yet.
    pub(crate) change_at: Option<Instant>,    /// A listing ran while a stream was open: formats are read when it closes.
    pub(crate) owed: bool,    pub(crate) polled_at: Option<Instant>,    /// HV-217: a listing was made after Windows reported a change (or the list gained a
    /// device): the audio supervisor is told once (`take_arrival`).
    pub(crate) arrived: bool,}

impl WatchCore {
    pub(crate) fn new(hosts: Vec<String>, poll_all: bool) -> WatchCore {
        WatchCore { lists: hosts.into_iter().map(|h| (h, Vec::new())).collect(), poll_all, started: false, change_at: None, owed: false, polled_at: None, arrived: false }
    }

    /// HV-217: whether a device arrived or Windows reported a change since the last call.
    pub(crate) fn take_arrival(&mut self) -> bool {
        std::mem::take(&mut self.arrived)
    }

    /// HV-221: how long the thread may sleep before the next look is due: until the burst of
    /// notifications has settled, until the ASIO registry is next read, and while a stream is
    /// open or a listing is owed until it may have closed. Windows' notification cuts any wait
    /// short.
    pub(crate) fn wait(&self, now: Instant) -> Duration {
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
    pub(crate) fn step(&mut self, src: &mut impl WatchSource, now: Instant) -> bool {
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
    pub(crate) fn list(&mut self, src: &mut impl WatchSource, why: WatchWhy, now: Instant) {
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
    pub(crate) fn summary(&self) -> String {
        self.lists.iter().map(|(h, l)| format!("{h} {}", l.len())).collect::<Vec<_>>().join(", ")
    }

    pub(crate) fn all(&self) -> Vec<DevInfo> {
        self.lists.iter().flat_map(|(_, l)| l.iter().cloned()).collect()
    }
}

/// HV-221: Windows' "devices changed" word and the watcher's wait on it. `set` (from Windows'
/// thread) wakes the watcher at once; `wait` sleeps until then or the timeout, so the thread
/// wakes only when something is due instead of ten times a second.
#[derive(Default)]
pub struct Wake {
    pub(crate) changed: Mutex<bool>,    pub(crate) cv: std::sync::Condvar,}

impl Wake {
    pub fn set(&self) {
        if let Ok(mut c) = self.changed.lock() {
            *c = true;
        }
        self.cv.notify_all();
    }

    /// The word, once.
    pub(crate) fn take(&self) -> bool {
        self.changed.lock().map(|mut c| std::mem::take(&mut *c)).unwrap_or(false)
    }

    /// Sleeps up to `d`, less when `set` is called meanwhile.
    pub(crate) fn wait(&self, d: Duration) {
        if let Ok(c) = self.changed.lock() {
            let _ = self.cv.wait_timeout_while(c, d, |c| !*c);
        }
    }
}

/// The watcher's source on the computer.
pub(crate) struct CpalWatch {    pub(crate) changed: Arc<Wake>,}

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
pub(crate) mod devnotify {    use std::ffi::c_void;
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
pub(crate) mod devnotify {    pub struct Notify;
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
    pub(crate) rx: Receiver<Vec<DevInfo>>,    pub(crate) stop: Arc<AtomicBool>,    pub(crate) wake: Arc<Wake>,}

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

