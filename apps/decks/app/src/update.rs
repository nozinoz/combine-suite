//! Updates: the newest version is published on GitHub (the public repo nozinoz/harvesta-releases,
//! made by tools/release.ps1). A one-shot thread (started from the frame loop, gone when the check ends) checks it 15 s after start and every 4 hours,
//! downloads a newer exe into the app's data folder and checks it against the release's SHA-256.
//! The user then installs it from the reminder (Install and restart), or, with "Install
//! automatically" on, it is swapped in at the next start, before the splash.
//!
//! The release's `harvesta-latest.txt` is a few `key=value` lines (as settings.txt):
//! `version=0.3.0`, `tag=v0.3`, `url=` (the exe), `sha256=`, `size=`, `date=` and one `notes=`
//! line per change.

use eframe::egui;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The newest release's manifest. `HARVESTA_UPDATE_URL` replaces it in a test build only (tests with a local server); a final build ignores it.
pub const LATEST_URL: &str = "https://github.com/nozinoz/harvesta-releases/releases/latest/download/harvesta-latest.txt";
/// The releases page, for the "What's new" link.
pub const RELEASES_PAGE: &str = "https://github.com/nozinoz/harvesta-releases/releases";
const FIRST_CHECK: Duration = Duration::from_secs(15);
const CHECK_EVERY: Duration = Duration::from_secs(4 * 3600);
/// The staged update's manifest, beside its exe.
const STAGED: &str = "staged.txt";

/// A release, as its manifest states it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Manifest {
    pub version: String,
    pub tag: String,
    pub url: String,
    pub sha256: String,
    pub size: u64,
    pub date: String,
    pub notes: Vec<String>,
}

impl Manifest {
    pub fn parse(text: &str) -> Result<Manifest, String> {
        let mut m = Manifest::default();
        for line in text.lines() {
            let Some((k, v)) = line.trim_end_matches('\r').split_once('=') else { continue };
            match k {
                "version" => m.version = v.trim().to_string(),
                "tag" => m.tag = v.trim().to_string(),
                "url" => m.url = v.trim().to_string(),
                "sha256" => m.sha256 = v.trim().to_ascii_lowercase(),
                "size" => m.size = v.trim().parse().unwrap_or(0),
                "date" => m.date = v.trim().to_string(),
                "notes" => m.notes.push(v.to_string()),
                _ => {}
            }
        }
        if parse_version(&m.version).is_none() {
            return Err("the release has no version".into());
        }
        if m.url.is_empty() || m.sha256.len() != 64 {
            return Err("the release has no download or checksum".into());
        }
        Ok(m)
    }
}

/// "0.3.0", "v0.3" or "0.3" as (major, minor, patch).
pub fn parse_version(s: &str) -> Option<(u32, u32, u32)> {
    let mut it = s.trim().trim_start_matches('v').split('.');
    let major = it.next()?.parse().ok()?;
    let minor = it.next().map(|p| p.parse().ok()).unwrap_or(Some(0))?;
    let patch = it.next().map(|p| p.parse().ok()).unwrap_or(Some(0))?;
    Some((major, minor, patch))
}

/// A version with its pre-release part: "1.0.1-rc.1" is ((1, 0, 1), Some("rc.1")).
fn parse_full(s: &str) -> Option<((u32, u32, u32), Option<String>)> {
    let s = s.trim().trim_start_matches('v');
    match s.split_once('-') {
        Some((core, pre)) if !pre.is_empty() => Some((parse_version(core)?, Some(pre.to_string()))),
        Some(_) => None,
        None => Some((parse_version(s)?, None)),
    }
}

/// Semver order of two pre-release parts: dot-separated identifiers, numbers by value and below words.
fn pre_order(a: &str, b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering::*;
    let (mut x, mut y) = (a.split('.'), b.split('.'));
    loop {
        match (x.next(), y.next()) {
            (None, None) => return Equal,
            (None, Some(_)) => return Less,
            (Some(_), None) => return Greater,
            (Some(p), Some(q)) => {
                let o = match (p.parse::<u64>(), q.parse::<u64>()) {
                    (Ok(m), Ok(n)) => m.cmp(&n),
                    (Ok(_), Err(_)) => Less,
                    (Err(_), Ok(_)) => Greater,
                    (Err(_), Err(_)) => p.cmp(q),
                };
                if o != Equal {
                    return o;
                }
            }
        }
    }
}

/// `a` is a later version than `b` (semver order: 1.0.1-rc.1 < 1.0.1 < 1.0.2; a version that does not parse is never later).
pub fn newer(a: &str, b: &str) -> bool {
    let (Some((ca, pa)), Some((cb, pb))) = (parse_full(a), parse_full(b)) else { return false };
    if ca != cb {
        return ca > cb;
    }
    match (pa, pb) {
        (None, Some(_)) => true,
        (Some(p), Some(q)) => pre_order(&p, &q) == std::cmp::Ordering::Greater,
        _ => false,
    }
}

/// A version as the app shows it: "0.3" (a patch release shows "0.3.1"), as `crate::version`.
pub fn short(v: &str) -> &str {
    v.strip_suffix(".0").unwrap_or(v)
}

/// What the updater is doing, for Preferences, About and the reminder.
#[derive(Clone, Debug, PartialEq)]
pub enum State {
    Idle,
    Checking,
    /// This is the newest version; checked at "14:02".
    Latest { checked: String },
    Downloading { version: String, pct: u32 },
    /// A newer version was found, and its download waits (a deck plays or DJ power mode is on).
    Waiting { version: String, why: String },
    /// Downloaded and checked: installs on request (or at the next start).
    Ready { version: String, notes: Vec<String> },
    Failed(String),
}

impl State {
    /// One line for Preferences and About.
    pub fn text(&self) -> String {
        match self {
            State::Idle => "Not checked yet.".into(),
            State::Checking => "Checking for updates...".into(),
            State::Latest { checked } => format!("Version {} is the newest (checked {checked}).", crate::version()),
            State::Downloading { version, pct } => format!("Downloading version {}... {pct} %", short(version)),
            State::Waiting { version, why } => format!("Version {} is available; its download waits ({why}).", short(version)),
            State::Ready { version, .. } => format!("Version {} is ready to install.", short(version)),
            State::Failed(e) => format!("Could not check for updates: {e}"),
        }
    }
}

/// The update checker: its schedule and the state the user interface shows. No thread lives between checks (1.1.0 gate: the
/// always-on thread and its TLS client cost threads and handles): `tick`, once a frame, starts a one-shot thread when a check is due,
/// and that thread exits when the check ends, so the HTTPS client is dropped and its threads and handles are released.
pub struct Updater {
    state: Arc<Mutex<State>>,
    /// None: no checker (test build, screenshot run, tests).
    url: Option<String>,
    ctx: Option<egui::Context>,
    auto: Arc<AtomicBool>,
    force: Arc<AtomicBool>,
    running: Arc<AtomicBool>,
    due: Arc<Mutex<Instant>>,
    /// The last check's thread (joined by the test that none is left; a finished one is simply replaced).
    handle: Arc<Mutex<Option<std::thread::JoinHandle<()>>>>,
}

/// HV-118: a deck plays or DJ power mode is on (set by the app every frame): nothing is downloaded and
/// no start-up swap happens until both are clear.
static BUSY: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// bit 0: a deck plays; bit 1: DJ power mode is on.
pub fn set_busy_why(deck_playing: bool, dj_mode: bool) {
    BUSY.store(deck_playing as u8 | (dj_mode as u8) << 1, std::sync::atomic::Ordering::Relaxed);
}

#[cfg(test)]
pub fn set_busy(b: bool) {
    set_busy_why(b, false);
}

pub fn busy() -> bool {
    BUSY.load(std::sync::atomic::Ordering::Relaxed) != 0
}

/// HV-159: the user clicked "Download now": the held download goes ahead (cleared when the check ends).
static DOWNLOAD_NOW: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Why the download must wait now (None: it may go): the hold, unless the user overrode it.
fn hold(busy_now: &dyn Fn() -> Option<String>) -> Option<String> {
    if DOWNLOAD_NOW.load(std::sync::atomic::Ordering::Relaxed) {
        return None;
    }
    busy_now()
}

/// HV-152: why the updater waits, in words for the log: "deck playing", "DJ mode" or both.
pub fn busy_reason() -> String {
    busy_words(BUSY.load(std::sync::atomic::Ordering::Relaxed))
}

fn busy_words(bits: u8) -> String {
    match bits & 3 {
        0 => "not busy".into(),
        1 => "deck playing".into(),
        2 => "DJ mode".into(),
        _ => "deck playing and DJ mode".into(),
    }
}

/// HV-152: the log line for one finished check: this version against the latest named by the manifest.
pub fn check_words(this: &str, latest: &str) -> String {
    if newer(latest, this) {
        format!("checked: newer v{} found (this is v{})", short(latest), short(this))
    } else {
        format!("checked, up to date (latest v{}, this is v{})", short(latest), short(this))
    }
}

/// HV-116: no checker at all (no check, no download, no start-up swap) in a test build (a release
/// candidate or any 0.x), unless `HARVESTA_UPDATE_URL` points the updater at a local test server.
fn off_for_test_build(url_set: bool) -> bool {
    crate::build_info::test_build() && !url_set
}

impl Updater {
    /// Starts the checker thread. `auto`: check by itself (the first check 15 s from now);
    /// without it, only Check Now checks. Debug builds check only when `HARVESTA_UPDATE_URL`
    /// is set, so a build in development never downloads a release over itself.
    pub fn start(auto: bool, ctx: egui::Context) -> Updater {
        let state = Arc::new(Mutex::new(State::Idle));
        let url = crate::build_info::env_override("HARVESTA_UPDATE_URL");
        if off_for_test_build(url.is_some()) {
            crate::health::event("update", "off (test build: no check, no download, no start-up swap)");
            return Updater::none();
        }
        let auto = auto && (url.is_some() || !cfg!(debug_assertions));
        let url = url.unwrap_or_else(|| LATEST_URL.to_string());
        // a version downloaded before (and not installed) is offered at once, with no network
        if let Some(m) = staged() {
            set(&state, State::Ready { version: m.version, notes: m.notes }, &ctx);
        }
        Updater {
            state,
            url: Some(url),
            ctx: Some(ctx),
            auto: Arc::new(AtomicBool::new(auto)),
            force: Arc::new(AtomicBool::new(false)),
            running: Arc::new(AtomicBool::new(false)),
            due: Arc::new(Mutex::new(Instant::now() + FIRST_CHECK)),
            handle: Arc::new(Mutex::new(None)),
        }
    }
    /// No checker (screenshot runs, tests).
    pub fn none() -> Updater {
        Updater {
            state: Arc::new(Mutex::new(State::Idle)),
            url: None,
            ctx: None,
            auto: Arc::new(AtomicBool::new(false)),
            force: Arc::new(AtomicBool::new(false)),
            running: Arc::new(AtomicBool::new(false)),
            due: Arc::new(Mutex::new(Instant::now())),
            handle: Arc::new(Mutex::new(None)),
        }
    }
    /// Once a frame: starts the one-shot check thread when a check is due (the first 15 s after start, then every 4 hours, or
    /// Check Now) and none is running. With no check due it asks the interface to wake up when one will be.
    pub fn tick(&self) {
        let (Some(url), Some(ctx)) = (&self.url, &self.ctx) else { return };
        if self.running.load(Ordering::Relaxed) {
            return;
        }
        let force = self.force.load(Ordering::Relaxed);
        let auto = self.auto.load(Ordering::Relaxed);
        let Ok(mut due) = self.due.lock() else { return };
        let now = Instant::now();
        if !force && !(auto && now >= *due) {
            if auto {
                ctx.request_repaint_after(due.saturating_duration_since(now));
            }
            return;
        }
        self.force.store(false, Ordering::Relaxed);
        *due = now + CHECK_EVERY;
        self.running.store(true, Ordering::Relaxed);
        let (url, ctx, st, running) = (url.clone(), ctx.clone(), self.state.clone(), self.running.clone());
        let spawned = std::thread::Builder::new().name("updates".into()).spawn(move || {
            check_and_download(&url, &st, &ctx, &|| busy().then(busy_reason));
            running.store(false, Ordering::Relaxed);
        });
        match spawned {
            Ok(h) => {
                if let Ok(mut slot) = self.handle.lock() {
                    *slot = Some(h);
                }
            }
            Err(_) => self.running.store(false, Ordering::Relaxed),
        }
    }
    pub fn state(&self) -> State {
        self.state.lock().map(|s| s.clone()).unwrap_or(State::Idle)
    }
    /// The version ready to install and its notes.
    pub fn ready(&self) -> Option<(String, Vec<String>)> {
        match self.state() {
            State::Ready { version, notes } => Some((version, notes)),
            _ => None,
        }
    }
    /// HV-159: the version found whose download is held (a deck plays or DJ power mode is on).
    pub fn waiting(&self) -> Option<String> {
        match self.state() {
            State::Waiting { version, .. } => Some(version),
            _ => None,
        }
    }
    /// HV-159: the user's click on "Download now" overrides the hold, as Check Now does.
    pub fn download_now(&self) {
        DOWNLOAD_NOW.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    pub fn check_now(&self) {
        if self.url.is_some() {
            self.force.store(true, Ordering::Relaxed);
            if let Some(ctx) = &self.ctx {
                ctx.request_repaint();
            }
        }
    }
    /// Check for updates turned on or off in Preferences.
    pub fn set_auto(&self, on: bool) {
        self.auto.store(on, Ordering::Relaxed);
    }
    /// True while a check's thread is alive (the test that no thread outlives a check).
    #[cfg(test)]
    fn running(&self) -> bool {
        self.running.load(Ordering::Relaxed)
    }
}

fn set(st: &Mutex<State>, s: State, ctx: &egui::Context) {
    if let Ok(mut g) = st.lock() {
        *g = s;
    }
    ctx.request_repaint();
}

/// HV-152b: a timed CHECK runs at any time (DJ power mode can be on all session); only the download and the
/// start-up swap are held while busy (`busy_now`: why a download must wait, None: it need not).
fn agent() -> ureq::Agent {
    AGENTS_BUILT.with(|c| c.set(c.get() + 1));
    use ureq::tls::{TlsConfig, TlsProvider};
    ureq::Agent::config_builder()
        .tls_config(TlsConfig::builder().provider(TlsProvider::NativeTls).build())
        .timeout_connect(Some(Duration::from_secs(15)))
        .user_agent(format!("Harvesta/{}", crate::version()))
        .build()
        .into()
}

/// How many ureq clients THIS THREAD has built (per thread, so parallel tests do not disturb it; the test that the manifest check builds none in the parent).
thread_local! { static AGENTS_BUILT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) }; }
/// 1.1.0 gate: the child that fetches the manifest gets this long; then it is killed.
const CHILD_TIMEOUT: Duration = Duration::from_secs(30);
/// Tests run the check in-process against a local server (the test exe cannot act as the child).
#[cfg(test)]
static TEST_IN_PROCESS: AtomicBool = AtomicBool::new(true);

/// The manifest GET itself (the child's job; tests call it directly): the ureq/Schannel client lives and dies here.
fn get_manifest_text(url: &str) -> Result<String, String> {
    agent()
        .get(url)
        .call()
        .map_err(net_error)?
        .body_mut()
        .with_config()
        .limit(64 * 1024)
        .read_to_string()
        .map_err(net_error)
}

/// 1.1.0 gate: the check's HTTPS runs in a short-lived child of this exe (`--update-check <url>`), so the Schannel/crypt32 handles
/// of the first HTTPS call never stay in the running app. The download (only when a newer version is found) stays in-process.
fn fetch_manifest_text(url: &str) -> Result<String, String> {
    #[cfg(test)]
    if TEST_IN_PROCESS.load(Ordering::Relaxed) {
        return get_manifest_text(url);
    }
    let exe = std::env::current_exe().map_err(|e| format!("cannot start the check ({e})"))?;
    let mut cmd = std::process::Command::new(exe);
    cmd.arg("--update-check").arg(url);
    run_child_with(cmd, CHILD_TIMEOUT)
}

/// The child's entry (main.rs, before anything else starts): the manifest GET only. Prints `ok` and the manifest text, or one
/// `err <words>` line, and exits 0.
pub fn child_entry(args: &[String]) -> i32 {
    use std::io::Write as _;
    let Some(url) = args.first() else {
        println!("err no address");
        return 2;
    };
    match get_manifest_text(url) {
        Ok(t) => print!("ok\n{t}"),
        Err(e) => println!("err {}", e.replace(['\r', '\n'], " ")),
    }
    let _ = std::io::stdout().flush();
    0
}

/// What the child printed: `ok` and the manifest text, or `err <words>`; anything else is no answer.
fn parse_child_output(s: &str) -> Result<String, String> {
    if let Some(t) = s.strip_prefix("ok\n").or_else(|| s.strip_prefix("ok\r\n")) {
        Ok(t.to_string())
    } else if let Some(e) = s.strip_prefix("err ") {
        Err(e.trim().to_string())
    } else {
        Err("no answer".into())
    }
}

/// Runs the check child: no console window, 30 s at most (then this child, by its own handle and PID, is killed), its output parsed.
fn run_child_with(mut cmd: std::process::Command, timeout: Duration) -> Result<String, String> {
    use std::process::Stdio;
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    cmd.stdout(Stdio::piped()).stderr(Stdio::null()).stdin(Stdio::null());
    let mut child = cmd.spawn().map_err(|e| format!("cannot start the check ({e})"))?;
    let Some(mut out) = child.stdout.take() else {
        let _ = child.kill();
        let _ = child.wait();
        return Err("no answer".into());
    };
    let reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = (&mut out).take(70 * 1024).read_to_end(&mut buf);
        String::from_utf8_lossy(&buf).into_owned()
    });
    let t0 = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if t0.elapsed() < timeout => std::thread::sleep(Duration::from_millis(50)),
            _ => {
                let pid = child.id();
                let _ = child.kill();
                let _ = child.wait();
                crate::health::event("update", &format!("check child {pid} gave no answer in {} s: stopped", timeout.as_secs()));
                return Err("no answer".into());
            }
        }
    }
    parse_child_output(&reader.join().unwrap_or_default())
}

fn check_and_download(url: &str, st: &Mutex<State>, ctx: &egui::Context, busy_now: &dyn Fn() -> Option<String>) {
    let was_ready = matches!(st.lock().map(|s| s.clone()), Ok(State::Ready { .. }));
    if !was_ready {
        set(st, State::Checking, ctx);
    }
    let r = check_and_download_inner(url, st, ctx, busy_now);
    DOWNLOAD_NOW.store(false, std::sync::atomic::Ordering::Relaxed);
    match r {
        Ok(s) => {
            if let State::Ready { version, .. } = &s {
                if !was_ready {
                    crate::health::event("update", &format!("version {} downloaded and checked", short(version)));
                }
            }
            set(st, s, ctx);
        }
        Err(e) => {
            crate::health::event("update", &format!("check failed: {e}"));
            // a version already downloaded stays ready to install
            if let Some(m) = staged() {
                set(st, State::Ready { version: m.version, notes: m.notes }, ctx);
            } else {
                set(st, State::Failed(e), ctx);
            }
        }
    }
}

/// This version, for the checks (a test can name another one: the rc versions do not parse).
fn this_version() -> String {
    #[cfg(test)]
    if let Some(v) = TEST_VERSION.lock().ok().and_then(|v| v.clone()) {
        return v;
    }
    env!("CARGO_PKG_VERSION").to_string()
}

#[cfg(test)]
static TEST_VERSION: Mutex<Option<String>> = Mutex::new(None);

fn check_and_download_inner(url: &str, st: &Mutex<State>, ctx: &egui::Context, busy_now: &dyn Fn() -> Option<String>) -> Result<State, String> {
    let text = fetch_manifest_text(url)?;
    let m = Manifest::parse(&text)?;
    crate::health::event("update", &check_words(&this_version(), &m.version));
    // HV-119: a version the user skipped (or went back from) is treated as no update
    if !offered(&m.version, &this_version(), crate::rollback::is_skipped(&m.version)) {
        let (_, _, _, h, mi, _) = crate::library::local_now();
        clear_staged();
        return Ok(State::Latest { checked: format!("{h:02}:{mi:02}") });
    }
    if let Some(s) = staged().filter(|s| s.version == m.version) {
        return Ok(State::Ready { version: s.version, notes: s.notes });
    }
    // HV-152b: the check is done; the download starts only when no deck plays and DJ mode is off
    if let Some(why) = hold(busy_now) {
        crate::health::event("update", &format!("{}; download waiting ({why}) until the deck stops and DJ mode is off", check_words(&this_version(), &m.version)));
        set(st, State::Waiting { version: m.version.clone(), why }, ctx);
        while hold(busy_now).is_some() {
            std::thread::sleep(Duration::from_millis(500));
        }
        if DOWNLOAD_NOW.load(std::sync::atomic::Ordering::Relaxed) {
            crate::health::event("update", "download now: the user's click overrides the hold");
        }
        set(st, State::Checking, ctx);
    }
    clear_staged();
    let dir = staging_dir().ok_or("no folder for downloads")?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let part = dir.join("harvesta.exe.part");
    let resp = agent().get(&m.url).call().map_err(net_error)?;
    let mut body = resp.into_body().into_with_config().limit(m.size.max(1) + 1).reader();
    let mut f = std::fs::File::create(&part).map_err(|e| e.to_string())?;
    let mut hash = Sha256::new();
    let (mut got, mut buf, mut shown) = (0u64, vec![0u8; 256 * 1024], u32::MAX);
    loop {
        // HV-118: a download under way waits while a deck plays or DJ power mode is on
        while hold(busy_now).is_some() {
            std::thread::sleep(Duration::from_secs(2));
        }
        let n = body.read(&mut buf).map_err(|e| format!("download stopped: {e}"))?;
        if n == 0 {
            break;
        }
        f.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        hash.update(&buf[..n]);
        got += n as u64;
        let pct = (got * 100 / m.size.max(1)).min(100) as u32;
        if pct != shown {
            shown = pct;
            set(st, State::Downloading { version: m.version.clone(), pct }, ctx);
        }
    }
    drop(f);
    let sum = hex(&hash.finalize());
    if got != m.size || sum != m.sha256 {
        let _ = std::fs::remove_file(&part);
        return Err("the download did not match the release's checksum".into());
    }
    std::fs::rename(&part, dir.join(exe_name(&m.version))).map_err(|e| e.to_string())?;
    std::fs::write(dir.join(STAGED), &text).map_err(|e| e.to_string())?;
    Ok(State::Ready { version: m.version, notes: m.notes })
}

fn net_error(e: ureq::Error) -> String {
    match e {
        ureq::Error::StatusCode(404) => "no release found".into(),
        ureq::Error::StatusCode(c) => format!("the server answered {c}"),
        ureq::Error::Io(e) => format!("no connection ({e})"),
        e => e.to_string(),
    }
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn exe_name(version: &str) -> String {
    format!("harvesta-{version}.exe")
}

/// Downloaded updates wait in `%LOCALAPPDATA%\Harvesta\updates`.
fn staging_dir() -> Option<PathBuf> {
    if let Some(d) = std::env::var_os("HARVESTA_UPDATE_DIR") {
        return Some(PathBuf::from(d));
    }
    let base = std::env::var_os("LOCALAPPDATA").or_else(|| std::env::var_os("HOME"))?;
    Some(PathBuf::from(base).join("Harvesta").join("updates"))
}

/// A release is offered (downloaded, installed) when it is newer than this version and the user
/// has not skipped it (HV-119).
fn offered(version: &str, current: &str, skipped: bool) -> bool {
    newer(version, current) && !skipped
}

/// The downloaded update, if it is newer than this version and its exe still matches its checksum.
fn staged() -> Option<Manifest> {
    let dir = staging_dir()?;
    let m = Manifest::parse(&std::fs::read_to_string(dir.join(STAGED)).ok()?).ok()?;
    if !offered(&m.version, env!("CARGO_PKG_VERSION"), crate::rollback::is_skipped(&m.version)) {
        return None;
    }
    (file_sha256(&dir.join(exe_name(&m.version)))? == m.sha256).then_some(m)
}

fn clear_staged() {
    let Some(dir) = staging_dir() else { return };
    if let Ok(rd) = std::fs::read_dir(&dir) {
        for e in rd.flatten() {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

fn file_sha256(p: &Path) -> Option<String> {
    let mut f = std::fs::File::open(p).ok()?;
    let (mut hash, mut buf) = (Sha256::new(), vec![0u8; 256 * 1024]);
    loop {
        let n = f.read(&mut buf).ok()?;
        if n == 0 {
            return Some(hex(&hash.finalize()));
        }
        hash.update(&buf[..n]);
    }
}

/// The previous exe, kept beside the new one until it has exited.
fn old_exe(cur: &Path) -> PathBuf {
    let stem = cur.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "harvesta".into());
    cur.with_file_name(format!("{stem}.old.exe"))
}

/// Removes every downloaded update (Setup does it after installing, Uninstall too).
pub fn clear_downloads() {
    clear_staged();
}

/// Says in plain words why a file operation on the installed exe failed (HV-028).
fn plain_io(e: &std::io::Error) -> String {
    match e.raw_os_error() {
        Some(5) => "Windows refused access: the folder is protected or the file is in use".into(),
        Some(32) => "the file is in use by another program".into(),
        Some(183) => "a file with that name already exists".into(),
        _ => e.to_string(),
    }
}

/// Puts `new` in place of the exe `cur` (which may be running: Windows lets a running exe be
/// renamed, not overwritten). On any error the old exe is put back; the message says why.
pub fn swap(cur: &Path, new: &Path) -> Result<(), String> {
    crate::install::log_elevation("swap of the exe (update, setup or going back)");
    let old = old_exe(cur);
    if let Err(e) = std::fs::remove_file(&old) {
        if old.exists() {
            // the exe an earlier update moved aside is itself still running: another copy is open
            return Err(format!("another copy of Harvesta is open (it runs from {}): close it and try again ({})", old.display(), plain_io(&e)));
        }
    }
    std::fs::rename(cur, &old).map_err(|e| format!("could not move the running version aside ({}). Close any other copy of Harvesta and try again", plain_io(&e)))?;
    if let Err(e) = std::fs::copy(new, cur) {
        let _ = std::fs::remove_file(cur);
        let _ = std::fs::rename(&old, cur);
        return Err(format!("could not put the new version in place ({})", plain_io(&e)));
    }
    Ok(())
}

/// Process ids of other running copies of Harvesta (the exe or the one an update moved
/// aside), from `tasklist /fo csv /nh` output. A Setup is not a copy that blocks an update.
fn other_copies(tasklist_csv: &str, own_pid: u32) -> Vec<u32> {
    tasklist_csv
        .lines()
        .filter_map(|l| {
            let mut f = l.trim().trim_start_matches('"').split("\",\"");
            let (name, pid) = (f.next()?.to_ascii_lowercase(), f.next()?.trim_matches('"').parse::<u32>().ok()?);
            (name.starts_with("harvesta") && name.ends_with(".exe") && !name.contains("setup") && pid != own_pid).then_some(pid)
        })
        .collect()
}

/// The running copies of Harvesta other than this one (Windows only).
fn running_elsewhere() -> Vec<u32> {
    use std::os::windows::process::CommandExt;
    let out = std::process::Command::new("tasklist").args(["/fo", "csv", "/nh"]).creation_flags(0x0800_0000).output();
    match out {
        Ok(o) => other_copies(&String::from_utf8_lossy(&o.stdout), std::process::id()),
        Err(_) => Vec::new(),
    }
}

/// Installs the downloaded update over this exe; the app then closes (`request_restart`) and
/// `restart_if_requested` starts the new version once this one has saved and let go of the
/// sound card.
pub fn install() -> Result<String, String> {
    let r = install_inner();
    if let Err(e) = &r {
        crate::health::event("update", &format!("install failed: {e}"));
    }
    r
}

fn install_inner() -> Result<String, String> {
    let m = staged().ok_or("the downloaded update is no longer there (it is fetched again at the next check)")?;
    let dir = staging_dir().ok_or("there is no folder for downloads")?;
    let cur = std::env::current_exe().map_err(|e| e.to_string())?;
    // a second copy of Harvesta would keep the swap file in use (HV-028): say so up front
    let others = running_elsewhere();
    if !others.is_empty() {
        return Err(format!("another copy of Harvesta is open ({} other window{}): close {} and try again", others.len(), if others.len() == 1 { "" } else { "s" }, if others.len() == 1 { "it" } else { "them" }));
    }
    // HV-119: keep this version for Preferences > Updates > Go back (never stops the update)
    crate::rollback::keep_current();
    swap(&cur, &dir.join(exe_name(&m.version)))?;
    clear_staged();
    crate::health::event("update", &format!("version {} installed over {}", short(&m.version), crate::version()));
    request_restart();
    Ok(m.version)
}

static RESTART: Mutex<bool> = Mutex::new(false);

/// Closes and starts the app again once it has closed (after an install, or HV-119's go back).
pub fn request_restart() {
    if let Ok(mut r) = RESTART.lock() {
        *r = true;
    }
}

/// Starts the exe again (now the new version) after `install`; call it when the app has closed.
pub fn restart_if_requested() {
    if RESTART.lock().map(|r| *r).unwrap_or(false) {
        relaunch();
    }
}

/// Starts this exe again with the same arguments, telling it which version it replaced.
fn relaunch() {
    let Ok(cur) = std::env::current_exe() else { return };
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(i) = args.iter().position(|a| a == "--updated-from") {
        args.drain(i..(i + 2).min(args.len()));
    }
    let _ = std::process::Command::new(cur).args(args).arg("--updated-from").arg(crate::version()).spawn();
}

/// First thing at start: remove the exe an update replaced, and with "Install automatically"
/// on, swap in a downloaded update and start it instead (this process then ends).
pub fn at_startup() {
    if let Ok(cur) = std::env::current_exe() {
        // the old version may still be closing: try for a minute
        let old = old_exe(&cur);
        if old.exists() {
            std::thread::spawn(move || {
                for _ in 0..30 {
                    if std::fs::remove_file(&old).is_ok() || !old.exists() {
                        return;
                    }
                    std::thread::sleep(Duration::from_secs(2));
                }
            });
        }
    }
    // HV-116: a test build never swaps in an update at start-up; HV-118: nor with DJ power mode on
    if off_for_test_build(crate::build_info::env_override("HARVESTA_UPDATE_URL").is_some()) || dj_mode_saved_on() || !auto_install_on() {
        return;
    }
    let (Some(m), Some(dir), Ok(cur)) = (staged(), staging_dir(), std::env::current_exe()) else { return };
    crate::rollback::keep_current();
    if swap(&cur, &dir.join(exe_name(&m.version))).is_ok() {
        clear_staged();
        // HV-080: this run ends on purpose: no crash report for it
        crate::crash::clean_exit();
        relaunch();
        std::process::exit(0);
    }
}

/// DJ power mode ticked in the settings file (any feature), read before anything else is loaded.
fn dj_mode_saved_on() -> bool {
    let Some(text) = crate::app::Settings::file().and_then(|f| std::fs::read_to_string(f).ok()) else { return false };
    dj_mode_in(&text)
}

fn dj_mode_in(text: &str) -> bool {
    text.lines().any(|l| crate::djmode::ALL.iter().any(|f| l.trim_end() == format!("g_dj_{}=1", f.key())))
}

/// Preferences > Global Settings > Install automatically, read from the settings file before
/// anything else is loaded.
fn auto_install_on() -> bool {
    let Some(text) = crate::app::Settings::file().and_then(|f| std::fs::read_to_string(f).ok()) else { return false };
    text.lines().any(|l| l.trim_end() == "g_update_install=1")
}

/// `--updated-from 0.2`: the version this one replaced.
pub fn updated_from(args: &[String]) -> Option<String> {
    let i = args.iter().position(|a| a == "--updated-from")?;
    args.get(i + 1).cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// HV-116 and HV-118: a test build has no checker; DJ power mode in the settings file stops the
    /// start-up swap; the app's busy flag is what holds a download.
    #[test]
    fn test_builds_have_no_updater_and_dj_mode_or_a_playing_deck_hold_downloads() {
        // a 0.x or rc build has no updater; the real 1.0.0 has one (the test follows the build's version)
        let test_build = crate::build_info::test_build();
        assert_eq!(test_build, crate::build_info::is_test_version(env!("CARGO_PKG_VERSION")));
        assert_eq!(off_for_test_build(false), test_build);
        assert!(!off_for_test_build(true), "a local test server still works");
        let some = crate::djmode::ALL[0].key();
        assert!(dj_mode_in(&format!("g_update_install=1\r\ng_dj_{some}=1\r\n")));
        assert!(!dj_mode_in(&format!("g_dj_{some}=0\r\ng_dj_idle=1\r\n")));
        set_busy(true);
        assert!(busy());
        set_busy(false);
        assert!(!busy());
    }

    #[test]
    fn a_skipped_version_is_not_offered() {
        // HV-119: newer and not skipped is offered; skipped or not newer is not
        assert!(offered("1.0.2", "1.0.1", false));
        assert!(!offered("1.0.2", "1.0.1", true), "skipped");
        assert!(!offered("1.0.1", "1.0.1", false) && !offered("1.0.0", "1.0.1", false));
    }

    /// An integration build "1.0.3-int.N" sits above the released 1.0.2 and below 1.1.0: it is offered 1.1.0 and never 1.0.2 (or any older release).
    #[test]
    fn an_int_build_is_offered_1_1_0_and_never_1_0_2() {
        for cur in ["1.0.3-int.54", "1.0.3-int.9", "1.0.3-rc.1"] {
            assert!(offered("1.1.0", cur, false), "{cur} is offered 1.1.0");
            assert!(!offered("1.0.2", cur, false), "{cur} is never offered 1.0.2");
            assert!(!offered("1.0.1", cur, false) && !offered("1.0.0", cur, false));
        }
        assert!(newer("1.0.3-int.54", "1.0.2") && !newer("1.1.0", "1.1.0") && newer("1.1.0", "1.0.3-int.54"));
        assert!(newer("1.0.3-int.55", "1.0.3-int.54") && !newer("1.0.3-int.9", "1.0.3-int.54"));
    }

    #[test]
    fn versions_compare_by_number() {
        assert_eq!(parse_version("0.3.0"), Some((0, 3, 0)));
        assert_eq!(parse_version("v0.3"), Some((0, 3, 0)));
        assert_eq!(parse_version("x"), None);
        assert!(newer("0.10.0", "0.9.0"));
        assert!(newer("0.3.1", "0.3"));
        assert!(!newer("0.3", "0.3.0"));
        assert!(!newer("0.2.0", "0.3.0"));
        assert!(!newer("junk", "0.1.0"));
        // pre-releases: 1.0.1-rc.1 < 1.0.1 < 1.0.2, in both directions
        assert!(newer("1.0.1", "1.0.1-rc.1") && !newer("1.0.1-rc.1", "1.0.1"));
        assert!(newer("1.0.2", "1.0.1-rc.1") && !newer("1.0.1-rc.1", "1.0.2"));
        assert!(newer("1.0.1-rc.1", "1.0.0") && !newer("1.0.0", "1.0.1-rc.1"));
        assert!(newer("1.0.1-rc.2", "1.0.1-rc.1") && newer("1.0.1-rc.10", "1.0.1-rc.9") && !newer("1.0.1-rc.1", "1.0.1-rc.1"));
        assert!(newer("1.0.1-rc.1", "1.0.1-beta.9") && newer("1.0.1-rc.1.1", "1.0.1-rc.1"));
        assert!(!newer("1.0.1-", "1.0.0"));
        assert_eq!(short("0.3.0"), "0.3");
        assert_eq!(short("0.3.1"), "0.3.1");
    }

    #[test]
    fn manifest_reads_every_field() {
        let sum = "a".repeat(64);
        let t = format!("version=0.3.0\r\ntag=v0.3\nurl=https://x/harvesta.exe\nsha256={}\nsize=42\ndate=2026-11-05\nnotes=First = one\nnotes=Second\n", sum.to_uppercase());
        let m = Manifest::parse(&t).unwrap();
        assert_eq!(m.version, "0.3.0");
        assert_eq!(m.tag, "v0.3");
        assert_eq!(m.url, "https://x/harvesta.exe");
        assert_eq!(m.sha256, sum);
        assert_eq!(m.size, 42);
        assert_eq!(m.notes, vec!["First = one".to_string(), "Second".to_string()]);
        assert!(Manifest::parse("tag=v0.3").is_err());
        assert!(Manifest::parse("version=0.3.0\nurl=u\nsha256=short").is_err());
    }

    #[test]
    fn swap_replaces_the_exe_and_keeps_the_old_one() {
        let dir = std::env::temp_dir().join(format!("hv_update_swap_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let cur = dir.join("harvesta.exe");
        let new = dir.join("harvesta-9.9.9.exe");
        std::fs::write(&cur, "old").unwrap();
        std::fs::write(&new, "new").unwrap();
        swap(&cur, &new).unwrap();
        assert_eq!(std::fs::read_to_string(&cur).unwrap(), "new");
        assert_eq!(std::fs::read_to_string(dir.join("harvesta.old.exe")).unwrap(), "old");
        // a missing new exe: the running one is put back
        swap(&cur, &dir.join("missing.exe")).unwrap_err();
        assert_eq!(std::fs::read_to_string(&cur).unwrap(), "new");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn swap_says_why_when_an_earlier_version_is_still_running() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = std::env::temp_dir().join(format!("hv_update_busy_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (cur, new) = (dir.join("harvesta.exe"), dir.join("harvesta-9.9.9.exe"));
        std::fs::write(&cur, "cur").unwrap();
        std::fs::write(&new, "new").unwrap();
        // the exe an earlier update moved aside is still running (held open, no delete sharing)
        std::fs::write(dir.join("harvesta.old.exe"), "running").unwrap();
        let held = std::fs::OpenOptions::new().read(true).share_mode(1).open(dir.join("harvesta.old.exe")).unwrap();
        let err = swap(&cur, &new).unwrap_err();
        assert!(err.contains("another copy of Harvesta is open") && err.contains("close it and try again"), "{err}");
        assert_eq!(std::fs::read_to_string(&cur).unwrap(), "cur", "nothing was changed");
        drop(held);
        swap(&cur, &new).unwrap();
        assert_eq!(std::fs::read_to_string(&cur).unwrap(), "new");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_failed_swap_names_the_cause_in_plain_words() {
        let denied = std::io::Error::from_raw_os_error(5);
        assert!(plain_io(&denied).contains("refused access"));
        assert!(plain_io(&std::io::Error::from_raw_os_error(32)).contains("in use"));
    }

    #[test]
    fn other_running_copies_are_found_in_the_process_list() {
        let list = "\"System\",\"4\",\"Services\",\"0\",\"100 K\"\r\n\"harvesta.exe\",\"1234\",\"Console\",\"1\",\"250,000 K\"\r\n\"harvesta.old.exe\",\"2222\",\"Console\",\"1\",\"250,000 K\"\r\n\"Harvesta-PRO-Setup-v0.4.exe\",\"3333\",\"Console\",\"1\",\"90,000 K\"\r\n\"traktor.exe\",\"4444\",\"Console\",\"1\",\"1 K\"\r\n";
        assert_eq!(other_copies(list, 9999), vec![1234, 2222], "a Setup does not block an update");
        assert_eq!(other_copies(list, 1234), vec![2222], "this process is not 'another copy'");
        assert!(other_copies("", 1).is_empty());
    }

    #[test]
    fn updated_from_reads_its_argument() {
        let a: Vec<String> = ["x", "--main", "--updated-from", "0.2"].iter().map(|s| s.to_string()).collect();
        assert_eq!(updated_from(&a).as_deref(), Some("0.2"));
        assert_eq!(updated_from(&a[..2]), None);
    }

    #[test]
    fn sha256_of_a_known_text() {
        assert_eq!(hex(&Sha256::digest(b"abc")), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }
}

#[cfg(test)]
mod check_log_tests {
    use super::*;

    /// HV-152: every check says what it found, and why the updater waits.
    #[test]
    fn the_log_words_say_up_to_date_newer_and_why_it_waits() {
        // this one flips the process-wide BUSY flag: it must not overlap a test that runs a check
        let _serial = super::timed_check_tests::SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        assert_eq!(check_words("1.0.0", "1.0.0"), "checked, up to date (latest v1.0, this is v1.0)");
        assert_eq!(check_words("1.0.0", "1.0.1"), "checked: newer v1.0.1 found (this is v1.0)");
        assert_eq!(check_words("1.0.1", "1.0.0"), "checked, up to date (latest v1.0, this is v1.0.1)");
        assert_eq!(busy_words(0), "not busy");
        assert_eq!(busy_words(1), "deck playing");
        assert_eq!(busy_words(2), "DJ mode");
        assert_eq!(busy_words(3), "deck playing and DJ mode");
        set_busy_why(true, true);
        assert!(busy() && busy_reason() == "deck playing and DJ mode");
        set_busy_why(false, false);
        assert!(!busy());
    }
}

#[cfg(test)]
mod timed_check_tests {
    use super::*;
    use std::io::{Read, Write};

    /// The updater keeps process-wide state (DOWNLOAD_NOW, TEST_VERSION); every check clears DOWNLOAD_NOW when it ends, so tests that run a
    /// check must not overlap or one can swallow another's "Download now" click (it failed 2 of 3 full-suite runs at 1.1.1). Test-only.
    pub(super) static SERIAL: Mutex<()> = Mutex::new(());

    /// HV-152b: with DJ power mode on and no deck playing, the timed check runs within about 20 s (the first wait
    /// is 15 s) and no download starts: the manifest is asked for once, the exe never.
    #[test]
    fn a_timed_check_runs_in_dj_mode_and_only_the_download_waits() {
        let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        assert!(FIRST_CHECK <= Duration::from_secs(20), "the first check comes within about 20 s");
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let paths = Arc::new(Mutex::new(Vec::<String>::new()));
        let p2 = paths.clone();
        std::thread::spawn(move || {
            for conn in listener.incoming() {
                let Ok(mut c) = conn else { break };
                let mut buf = [0u8; 2048];
                let n = c.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                let path = req.split_whitespace().nth(1).unwrap_or("").to_string();
                p2.lock().unwrap().push(path.clone());
                let body = if path == "/latest.txt" { format!("version=99.0.0\nurl=http://127.0.0.1:{}/exe\nsha256={}\nsize=10\n", port, "a".repeat(64)) } else { "x".into() };
                let _ = write!(c, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
            }
        });
        *TEST_VERSION.lock().unwrap() = Some("1.0.0".into());
        let st = Arc::new(Mutex::new(State::Idle));
        let st2 = st.clone();
        let url = format!("http://127.0.0.1:{port}/latest.txt");
        let t0 = std::time::Instant::now();
        std::thread::spawn(move || check_and_download(&url, &st2, &egui::Context::default(), &|| Some("DJ mode".to_string())));
        // the check ran, found the newer version and says its download waits
        let mut seen = None;
        while t0.elapsed() < Duration::from_secs(10) {
            if let State::Waiting { version, why } = st.lock().unwrap().clone() {
                seen = Some((version, why));
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        assert_eq!(seen, Some(("99.0.0".to_string(), "DJ mode".to_string())), "the check ran in DJ mode: {:?}", st.lock().unwrap());
        std::thread::sleep(Duration::from_millis(1500));
        assert_eq!(paths.lock().unwrap().clone(), vec!["/latest.txt".to_string()], "only the manifest was fetched; no download started");
        assert!(matches!(st.lock().unwrap().clone(), State::Waiting { .. }));
        assert!(State::Waiting { version: "99.0.0".into(), why: "DJ mode".into() }.text().contains("waits (DJ mode)"));
        // HV-159: the user's click on Download now overrides the hold: the exe is asked for
        let dir = std::env::temp_dir().join(format!("hv-dlnow-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        unsafe { std::env::set_var("HARVESTA_UPDATE_DIR", &dir) };
        Updater { state: st.clone(), ..Updater::none() }.download_now();
        let t1 = std::time::Instant::now();
        while t1.elapsed() < Duration::from_secs(10) && !paths.lock().unwrap().iter().any(|p| p == "/exe") {
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(paths.lock().unwrap().iter().any(|p| p == "/exe"), "the download started after the click: {:?}", paths.lock().unwrap());
        assert!(Updater { state: Arc::new(Mutex::new(State::Waiting { version: "99.0.0".into(), why: "DJ mode".into() })), ..Updater::none() }.waiting().as_deref() == Some("99.0.0"));
        unsafe { std::env::remove_var("HARVESTA_UPDATE_DIR") };
        let _ = std::fs::remove_dir_all(&dir);
        *TEST_VERSION.lock().unwrap() = None;
    }

    /// 1.1.0 gate: the updater leaves no live thread after a check. Nothing runs before the check is due (no thread at all), the
    /// check runs on a one-shot thread, and when it ends the thread has exited (its handle joins) and `running` is clear.
    #[test]
    fn the_updater_leaves_no_live_thread_after_a_check() {
        let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for conn in listener.incoming() {
                let Ok(mut c) = conn else { break };
                let mut buf = [0u8; 2048];
                let _ = c.read(&mut buf);
                let body = format!("version=1.0.0\nurl=http://127.0.0.1:{port}/exe\nsha256={}\nsize=10\n", "a".repeat(64));
                let _ = write!(c, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
            }
        });
        *TEST_VERSION.lock().unwrap() = Some("1.0.0".into());
        let up = Updater {
            url: Some(format!("http://127.0.0.1:{port}/latest.txt")),
            ctx: Some(egui::Context::default()),
            auto: Arc::new(AtomicBool::new(true)),
            ..Updater::none()
        };
        // the first check is due 15 s after start: before that, a tick starts nothing
        *up.due.lock().unwrap() = Instant::now() + Duration::from_secs(3600);
        up.tick();
        assert!(!up.running(), "no check is due yet: no thread");
        // Check Now: the one-shot thread runs the check and ends
        up.check_now();
        up.tick();
        let t0 = Instant::now();
        while t0.elapsed() < Duration::from_secs(10) && !matches!(up.state(), State::Latest { .. }) {
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(matches!(up.state(), State::Latest { .. }), "the check ran: {:?}", up.state());
        // the thread itself exits: joining its handle returns (a thread that never ended would hang here, and the test with it)
        let h = up.handle.lock().unwrap().take().expect("the check ran on a thread of its own");
        h.join().expect("the check's thread ended cleanly");
        assert!(!up.running(), "the check's thread has ended");
        // the next check is 4 hours away: another tick starts nothing
        up.tick();
        assert!(!up.running());
        *TEST_VERSION.lock().unwrap() = None;
    }
    /// 1.1.0 gate: the check's child. Its output is parsed (ok + manifest, err line, anything else is no answer), a child that
    /// answers nothing is killed at the timeout and the check ends "no answer", and the parent builds no HTTPS client for it.
    fn ps(script: &str) -> std::process::Command {
        let mut c = std::process::Command::new("powershell");
        c.args(["-NoProfile", "-NonInteractive", "-Command", script]);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            c.creation_flags(0x0800_0000);
        }
        c
    }

    #[test]
    fn the_check_childs_output_is_parsed() {
        assert_eq!(parse_child_output("ok\nversion=1.2.0\nsize=1\n"), Ok("version=1.2.0\nsize=1\n".to_string()));
        assert_eq!(parse_child_output("ok\r\nversion=1.2.0\r\n"), Ok("version=1.2.0\r\n".to_string()));
        assert_eq!(parse_child_output("err no connection (x)\n"), Err("no connection (x)".to_string()));
        assert_eq!(parse_child_output(""), Err("no answer".to_string()));
        assert_eq!(parse_child_output("garbage"), Err("no answer".to_string()));
        // a manifest that came back through a child parses like one read in-process
        let m = Manifest::parse(&parse_child_output(&format!("ok\nversion=1.2.0\nurl=http://h/e\nsha256={}\nsize=5\n", "b".repeat(64))).unwrap()).unwrap();
        assert_eq!(m.version, "1.2.0");
    }

    #[test]
    fn a_child_that_answers_ok_or_err_gives_the_manifest_or_the_error_and_builds_no_client_here() {
        let before = AGENTS_BUILT.with(|c| c.get());
        let ok = run_child_with(ps("Write-Output 'ok'; Write-Output 'version=1.2.0'"), Duration::from_secs(20));
        assert_eq!(ok.map(|t| t.trim().to_string()), Ok("version=1.2.0".to_string()));
        let err = run_child_with(ps("Write-Output 'err no release found'"), Duration::from_secs(20));
        assert_eq!(err, Err("no release found".to_string()));
        assert_eq!(AGENTS_BUILT.with(|c| c.get()), before, "the parent built no HTTPS client for the check");
    }

    #[test]
    fn a_child_that_never_answers_is_killed_and_a_failed_check_leaves_failed() {
        let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let t0 = Instant::now();
        let r = run_child_with(ps("Start-Sleep -Seconds 60"), Duration::from_secs(2));
        assert_eq!(r, Err("no answer".to_string()));
        assert!(t0.elapsed() < Duration::from_secs(15), "killed at the timeout, not left running: {:?}", t0.elapsed());
        // a failed check (here: nothing listens) leaves the state Failed through the same path as a killed child
        let st = Mutex::new(State::Idle);
        check_and_download("http://127.0.0.1:1/none", &st, &egui::Context::default(), &|| None);
        assert!(matches!(st.lock().unwrap().clone(), State::Failed(_) | State::Ready { .. }), "{:?}", st.lock().unwrap());
    }
}
