use super::*;

/// The real sound system.
#[derive(Default)]
pub struct CpalBackend {
    /// HV-060: the driver loaded for its control panel (`open_control_panel`).
    pub(crate) panel: Option<PanelHold>,    /// HV-034: the ASIO driver of the last good open, kept loaded for the next.
    pub(crate) keep: DriverKeep<AsioHold>,    /// HV-034: a kept driver let go while the ASIO turn was not to be had (a stream still being
    /// stopped): it goes at the next turn, before anything is loaded.
    pub(crate) let_go: Option<AsioHold>,}

impl CpalBackend {
    /// HV-034: the kept ASIO driver goes (its ASIOStop, ASIODisposeBuffers and ASIOExit; no
    /// stream of it is open then), under the ASIO turn; never waits on a stuck driver.
    pub(crate) fn release_kept(&mut self) {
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
pub(crate) struct PanelHold {    pub(crate) _listing: cpal::OutputDevices<cpal::Devices>,    pub(crate) before: Vec<isize>,}

// SAFETY: made, read and dropped only on the audio supervisor thread (the backend lives there;
// it is moved there before any panel is opened), the COM apartment the driver was loaded in.
unsafe impl Send for PanelHold {}

/// HV-060: the ASIO SDK calls in native/hv_asio.cpp (built with the `asio` feature).
#[cfg(feature = "asio")]
pub(crate) mod asio_sdk {    use std::os::raw::c_long;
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
pub(crate) fn asio_latencies() -> Option<(u32, u32)> {    let (mut i, mut o) = (0, 0);
    // SAFETY: the SDK writes the two numbers it is given; with no driver loaded it says so.
    let e = unsafe { asio_sdk::hv_asio_latencies(&mut i, &mut o) };
    (asio_sdk::ok(e) && (i > 0 || o > 0)).then(|| (i.max(0) as u32, o.max(0) as u32))
}

#[cfg(not(feature = "asio"))]
pub(crate) fn asio_latencies() -> Option<(u32, u32)> {    None
}

/// HV-060: the visible top-level windows of this program (the driver's control panel is one when
/// the driver puts it up in this process, on any thread).
#[cfg(windows)]
pub(crate) fn visible_windows() -> Vec<isize> {    #[link(name = "user32")]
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
pub(crate) fn visible_windows() -> Vec<isize> {    Vec::new()
}

pub struct CpalStreams {
    pub(crate) main: Option<cpal::Stream>,    pub(crate) phones: Option<cpal::Stream>,    /// HV-031: the Mix Recorder's External Input on the main stream's ASIO driver (recorder.rs).
    pub(crate) capture: Option<cpal::Stream>,    /// The main stream runs on an ASIO driver.
    pub(crate) asio: bool,    /// Counted open until the streams have stopped (dropped after them): the device watcher asks
    /// no device for its formats meanwhile.
    pub(crate) _mark: StreamMark,    /// HV-034: the number the main stream's callback threads were boosted under
    /// (`sys::boost_audio_thread`); their MMCSS registrations go once it has stopped.
    pub(crate) boost_id: u64,    /// HV-034: the main stream's engine slot, whose callbacks it counts (`beats`).
    pub(crate) slot: Arc<EngineSlot>,}

/// HV-034: how long an ASIO stream being stopped waits for its last silent buffers.
pub(crate) const SILENCE_WAIT: Duration = Duration::from_millis(200);
/// HV-034: each opened main stream's number for `sys::boost_audio_thread`.
pub(crate) static BOOST_IDS: AtomicU64 = AtomicU64::new(0);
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
pub(crate) fn db2_absent_by_rate(device: &str, host: &str, rate: u32, want: u32) -> Option<String> {    let expect = if want > 0 { want } else { 48000 };
    (crate::db2::is_db2(device) && host.eq_ignore_ascii_case("asio") && rate != expect).then(|| format!("not connected: its driver offers only {rate} Hz, so the mixer is not on USB"))
}

/// What the supervisor thread is asked to do.
pub(crate) enum Req {    Open { main: Option<String>, phones: Option<String>, reply: Sender<Result<Opened, String>> },
    /// HV-046: the Devices page asks for a DB2 reset (`Supervisor::ask_reset`).
    ResetDb2 { reply: Sender<Result<String, String>> },
    /// HV-060: Audio Setup's Settings button (`Supervisor::ask_control_panel`).
    ControlPanel { reply: Sender<Result<String, String>> },
    Stop,
}

/// The user interface's handle on the sound system (the supervisor thread and its streams).
pub struct AudioSystem {
    pub(crate) tx: Sender<Req>,    pub status: Arc<Mutex<Status>>,
    pub device: Arc<Mutex<DeviceInfo>>,
    pub stats: Arc<Stats>,
    pub(crate) thread: Option<std::thread::JoinHandle<()>>,}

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

