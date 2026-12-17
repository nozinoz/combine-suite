use super::*;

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

pub(crate) const BOOST_TRIED: u32 = 0x100;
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
    pub(crate) fn from_u32(v: u32) -> ErrorCode {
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
pub(crate) fn error_handler(stats: Arc<Stats>, flags: Arc<StreamFlags>) -> impl FnMut(cpal::Error) + Send + 'static {    move |e: cpal::Error| {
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
pub(crate) const RESET_SETTLE: Duration = Duration::from_millis(600);/// A DB2 that stalls again is restarted at most `RESTART_MAX` times in `RESTART_WINDOW`, and no two
/// restarts closer than `db2::CYCLE_EVERY` (the port cycle's own limit); beyond that the user is
/// asked to switch it off and on.
pub(crate) const RESTART_MAX: usize = 3;pub(crate) const RESTART_WINDOW: Duration = Duration::from_secs(120);/// The banner when a reset did not bring the sound back.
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
pub(crate) static ARRIVALS: AtomicU64 = AtomicU64::new(0);
/// The device watcher saw a device arrive or Windows report a change.
pub fn note_device_arrival() {
    ARRIVALS.fetch_add(1, AcqRel);
}

/// HV-038: while a device that can tell is not plugged in, how often to look for it (a cheap
/// SetupAPI query, nothing opened): its sound is back this long, plus the open, after it is on
/// USB again (the DB2 takes about 1.1 s from the cable to its first audio).
pub const ABSENT_POLL: Duration = Duration::from_millis(200);
/// How often the supervisor thread looks at the streams (and takes requests).
pub(crate) const STEP_EVERY: Duration = Duration::from_millis(20);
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
pub(crate) fn ride_out_override() -> Option<Duration> {    static V: std::sync::OnceLock<Option<Duration>> = std::sync::OnceLock::new();
    *V.get_or_init(|| std::env::var("HARVESTA_RIDE_OUT_MS").ok().and_then(|v| v.parse().ok()).map(Duration::from_millis))
}

/// HARVESTA_TEST_DB2_RESET_S: this many seconds after the start, the sound card's stream is
/// closed and its reset asked for as if it had been silent for `RESET_AFTER` (once).
pub(crate) fn test_reset_after() -> Option<Duration> {    std::env::var("HARVESTA_TEST_DB2_RESET_S").ok().and_then(|v| v.parse().ok()).map(Duration::from_secs)
}
/// ... and never less than this many periods (a large buffer: 8192 frames at 44.1 kHz are 186 ms).
pub(crate) const STALL_PERIODS: u32 = 4;/// A new stream's first callback may take longer while the driver starts. The wait for it starts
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
pub(crate) const TAKE_WAIT: Duration = Duration::from_millis(500);/// How long the supervisor waits for old streams to stop (ASIOStop, ASIODisposeBuffers, ASIOExit
/// on the teardown thread) before it leaves that thread behind and carries on.
pub const TEARDOWN_WAIT: Duration = Duration::from_secs(2);

/// HV-042: the banner while a fresh stream has not called back yet.
pub fn starting_text(device: &str) -> String {
    format!("Starting {device}… the sound is ready in a moment")
}

/// The banner while a device is being brought back.
pub(crate) fn banner_text(device: &str) -> String {    if device.is_empty() { "Audio device not responding: reconnecting…".to_string() } else { format!("Audio device not responding: reconnecting… ({device})") }
}

/// Opens the streams, notices a lost or silent device and reopens it (or the default output when
/// it is gone) with backoff. The engine keeps its state through all of it: playing decks keep
/// their position and play on when the sound is back, and while no device runs the commands of
/// the user interface are still taken in.
pub struct Supervisor<B: Backend> {
    pub(crate) backend: B,    /// The engine while no stream has it.
    pub(crate) rt: Option<Box<RtEngine>>,    pub(crate) streams: Option<B::Streams>,    /// Where the running stream's callback finds the engine.
    pub(crate) slot: Option<Arc<EngineSlot>>,    /// The slot of a closed stream whose callback had not let go of the engine in time: the engine
    /// lands back in it once that callback ends, and the next open fetches it from there.
    pub(crate) lost_slot: Option<Arc<EngineSlot>>,    /// The running stream.
    pub(crate) opened: Option<Opened>,    pub(crate) flags: Arc<StreamFlags>,    pub(crate) main: Option<String>,    pub(crate) phones: Option<String>,    pub(crate) retry_at: Option<Instant>,    pub(crate) backoff: Duration,    pub(crate) failures: u32,    /// HV-217: `Backend::arrivals` as last looked at.
    pub(crate) arrivals_seen: u64,    /// Streams in a row that never called back: the wait for the next one's first callback grows.
    pub(crate) silent_opens: u32,    /// A silent episode (streams open, no callback): since when, whether its one device reset
    /// was made and when, and whether the user was asked to switch the device off and on.
    pub(crate) silent_since: Option<Instant>,    pub(crate) reset_at: Option<Instant>,    pub(crate) reset_done: bool,    pub(crate) asked_power_cycle: bool,    /// HV-037: the episode's reset was a port cycle that brought the device back on USB, and
    /// whether Windows' restart after it has been asked for (once per episode).
    pub(crate) cycled: bool,    pub(crate) restarted: bool,    /// When Windows was asked to restart the device (port cycle or pnputil) in the last
    /// `RESTART_WINDOW`; kept across silent episodes, so a DB2 that stalls again and again is not
    /// restarted again and again (`restart_gate`).
    pub(crate) restart_log: Vec<Instant>,    /// The device the last try was for (the chosen one, else the default output), and whether
    /// it was there: one that is there is waited for, and tried more often.
    pub(crate) target: Option<String>,    pub(crate) present: bool,    /// HV-038: the device can tell whether its hardware is plugged in, and it is not.
    pub(crate) absent: bool,    /// The reason shown while waiting ("in use by another program ..."); a new one is shown and
    /// logged at once.
    pub(crate) reason: Option<String>,    /// How long the last successful open took (wall clock).
    pub(crate) open_took: Duration,    /// HV-038: when the last open began (Unix time, ms), and whether its first callback was logged.
    pub(crate) open_began_ms: u64,    pub(crate) first_noted: bool,    /// HV-072: when the absent device was seen again (Unix time, ms; 0 = not since its last
    /// first callback).
    pub(crate) back_ms: u64,    /// Engine panics of the running stream's callback that were logged (`EngineSlot::panics`).
    pub(crate) panics_seen: u32,    /// HV-042: a fresh open has not called back yet; the banner says the device is starting.
    pub(crate) starting: bool,    /// The watchdog: the stream's callback count when it last moved, and when that was seen.
    pub(crate) beats: u64,    pub(crate) beat_at: Option<Instant>,    /// The running stream has been silent past `STALL_AFTER` and that was logged; it is kept open
    /// (HV-032) and its comeback is logged too.
    pub(crate) gap_noted: bool,    /// The device that was lost, went silent or did not open, while it is brought back (the
    /// banner is up until a stream on it calls back), and since when there has been no sound.
    pub(crate) lost: Option<String>,    pub(crate) lost_at: Option<Instant>,    /// Teardowns that did not finish in time: done signal, when given up, device.
    pub(crate) stuck: Vec<(Receiver<()>, Instant, String)>,    /// HV-023: Windows is restarting the device; nothing is opened until it says how that went.
    pub(crate) reset_pending: Option<Receiver<Result<String, String>>>,    /// HARVESTA_TEST_DB2_RESET_S: when the forced reset is due.
    pub(crate) test_reset_at: Option<Instant>,    /// The supervisor thread's COM apartment, for the health log (written with the first open,
    /// once the log runs).
    pub(crate) com_note: Option<String>,    /// HV-043: the computer and its screen are asked to stay on (`Backend::keep_awake`).
    pub(crate) awake: bool,    /// HV-046: when the Devices page last asked for a DB2 reset (at most one per `db2::CYCLE_EVERY`).
    pub(crate) asked_reset_at: Option<Instant>,    /// HV-060: the driver's control panel is open for this device, since then; its stream is
    /// closed and is opened again when the panel has gone.
    pub(crate) panel: Option<(String, Instant)>,    /// How long to wait for a teardown (`TEARDOWN_WAIT`; shorter in the tests).
    pub teardown_wait: Duration,
    /// HV-034 test: stop the streams on the calling thread (the one that opened them) instead of
    /// a teardown thread, to tell a driver that minds the thread it is let go on.
    #[cfg(test)]
    pub(crate) teardown_here: bool,    pub status: Arc<Mutex<Status>>,
    pub device: Arc<Mutex<DeviceInfo>>,
    pub(crate) stats: Arc<Stats>,}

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

    pub(crate) fn try_open(&mut self) -> Result<Opened, String> {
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
    pub(crate) fn target_name(&self) -> String {
        self.target.clone().unwrap_or_else(|| "a sound output".into())
    }

    /// Why the last try failed, in words.
    pub(crate) fn reason_for(&self, e: &str) -> String {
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
    pub(crate) fn show_waiting(&mut self, name: &str, reason: String) {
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
    pub(crate) fn retry_later(&mut self, now: Instant, e: &str) {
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

    pub(crate) fn set_status(&self, connected: bool, description: String, phones_status: String, device: String, message: Option<String>) {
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

    pub(crate) fn set_banner(&self, banner: Option<String>) {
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

    pub(crate) fn device_name(&self) -> String {
        self.opened.as_ref().map(|o| o.device.clone()).unwrap_or_default()
    }

    /// How long a stream that has been calling back may be silent before it is given up.
    pub(crate) fn gap_limit(&self) -> Duration {
        ride_out_override().unwrap_or_else(|| if self.backend.reset_device_possible(&self.device_name()) { RESET_GAP } else { RIDE_OUT })
    }

    /// The watchdog: how long the running stream has been silent, once that is past its limit.
    pub(crate) fn silent_for(&mut self, now: Instant) -> Option<Duration> {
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
    pub(crate) fn lose(&mut self, now: Instant, kind: &str, why: &str, message: String) {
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
    pub(crate) fn reset_due(&mut self, now: Instant, name: &str) -> Option<Duration> {
        let since = self.silent_since?;
        let silent = self.slot.as_ref().is_some_and(|s| s.beats() == 0);
        let due = (!self.reset_done && now.saturating_duration_since(since) >= RESET_AFTER) || self.restart_due(now);
        (silent && due && self.backend.reset_device_possible(name)).then(|| now.saturating_duration_since(self.beat_at.unwrap_or(now)))
    }

    /// HV-037: the port cycle brought the device back on USB (`reset_at` is when), its stream was
    /// reopened `RESET_SETTLE` later and has been silent `RESTART_SILENT` since.
    pub(crate) fn restart_due(&self, now: Instant) -> bool {
        self.reset_done && self.cycled && !self.restarted && self.reset_pending.is_none() && self.reset_at.is_some_and(|t| now.saturating_duration_since(t) >= RESET_SETTLE + RESTART_SILENT)
    }

    /// A stream that never called back was given up: one device reset after `RESET_AFTER` of
    /// silence (counted from `opened_at`, when that stream opened), then (still silent
    /// `RESET_GRACE` later) the banner asking for a power cycle.
    pub(crate) fn silent_episode(&mut self, now: Instant, name: &str, opened_at: Option<Instant>) {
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
    pub(crate) fn reset(&mut self, now: Instant, name: &str, silent: Duration) {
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
    pub(crate) fn restart(&mut self, now: Instant, name: &str) {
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
    pub(crate) fn restart_gate(&mut self, now: Instant, name: &str, spaced: bool) -> bool {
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

    pub(crate) fn ask_power_cycle(&mut self, name: &str) {
        if !self.asked_power_cycle {
            self.asked_power_cycle = true;
            crate::health::event("db2_reset", &format!("{name} still silent after the reset: asked to switch it off and on"));
        }
        self.set_banner(Some(POWER_CYCLE_TEXT.into()));
    }

    pub(crate) fn end_silent_episode(&mut self) {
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
    pub(crate) fn end_panel(&mut self, now: Instant, why: &str) {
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
    pub(crate) fn reap(&mut self) {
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

