//! HV-088: DJ power mode (Preferences > Global Settings > Power).
//!
//! Each feature is a tick box; every one is off until the user ticks it. DJ power mode starts by
//! itself with Harvesta and ends when it closes, and every Windows setting it changed is put back
//! exactly. The old value of a setting is written to `djmode-restore.txt` in the data folder
//! *before* it is changed (atomically: a cut leaves the old note or the whole new one); the note
//! loses the line once the value is back, and is deleted when nothing is left to put back. If
//! Harvesta is killed or Windows restarts, the next start puts the noted values back first.
//!
//! Only user-level changes are made: no elevation is ever asked for. What needs administrator
//! rights, or what Harvesta cannot do yet, is reported as skipped, with the reason.
//!
//! The logic (`DjMode`) runs on a `Backend`; the tests use a fake one. The real backend (`Real`:
//! powrprof, the registry, user32, kernel32) is only exercised by `#[ignore]` tests.

use std::path::PathBuf;
use std::time::{Duration, Instant};

/// The note in the data folder.
pub const JOURNAL_FILE: &str = "djmode-restore.txt";
/// The idle close's warning: the countdown before Harvesta closes.
pub const COUNTDOWN_SECS: u64 = 60;
/// The default idle time before the countdown (minutes).
pub const IDLE_DEFAULT_MIN: u32 = 60;

pub const NEEDS_ADMIN: &str = "needs administrator rights: skipped";
pub const NOT_YET: &str = "not available yet in DECKS: use Windows' own Quick Settings";

/// The power settings DJ power mode writes (GUID text, lower case).
pub const SUB_BUTTONS: &str = "4f971e89-eebd-4455-a8de-9e59040e7347";
pub const LID_ACTION: &str = "5ca83367-6e45-459f-a27b-476b1d01c936";
pub const SUB_PROCESSOR: &str = "54533251-82be-4824-96c1-47b60b740d00";
pub const CPU_MIN: &str = "893dee8e-2bef-41e0-89c6-b55d0929964c";
/// Item 2 (the user's option 2, after the Yoga test): USB power saving off and Best performance
/// write these on the active plan.
pub const SUB_USB: &str = "2a737441-1930-4402-8d77-b2bebba308a3";
pub const USB_SUSPEND: &str = "48e6b7a6-50f5-4782-a5d4-53bb8f07e226";
pub const USB3_LPM: &str = "d4e98f31-5ffe-4ce1-be31-1b38b384c009";
pub const SUB_PCIE: &str = "501a4d13-42af-4429-9fd1-a8218c268e20";
pub const PCIE_ASPM: &str = "ee12f906-d277-404b-b6da-e5fa1a576df5";
pub const CPU_MAX: &str = "bc5038f7-23e0-4960-96da-33abaf5935ec";
pub const CPU_EPP: &str = "36687f9e-e3a5-4dbf-b1dc-15eb381c6863";
pub const SUB_DISK: &str = "0012ee47-9041-4b5d-9b77-535fba8b1442";
pub const DISK_OFF: &str = "6738e2c4-e8a5-4a42-b16a-e040e769756e";
pub const SUB_WIRELESS: &str = "19cbb8fa-5279-450e-9fac-8a3d5fedd0c1";
pub const WIRELESS_PS: &str = "12bbebe6-58d6-4636-95bb-3217ef867c1a";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Feature {
    NoSleep,
    BestPlan,
    UsbPower,
    Lid,
    Notifications,
    Battery,
    Airplane,
    PauseUpdate,
    CloseApps,
    CpuMin,
    Bluetooth,
    HighPriority,
    /// HV-125: on a Lenovo laptop, Lenovo's background apps, services and tasks are paused while DJ power mode is on.
    PauseLenovo,
}

pub const ALL: [Feature; 13] = [
    Feature::NoSleep,
    Feature::BestPlan,
    Feature::UsbPower,
    Feature::Lid,
    Feature::Notifications,
    Feature::Battery,
    Feature::Airplane,
    Feature::PauseUpdate,
    Feature::CloseApps,
    Feature::CpuMin,
    Feature::Bluetooth,
    Feature::HighPriority,
    Feature::PauseLenovo,
];

/// HV-086/088: the settings a soak run's `--dj-mode mild|aggressive` applies for that run only:
/// the preset, without Close other apps (it only offers a list for someone to confirm, and a
/// soak runs unattended) and without the idle close (a soak's idle tail must not end the run).
pub fn test_preset(name: &str) -> Option<DjSettings> {
    let which = match name {
        "mild" => MILD,
        "aggressive" => AGGRESSIVE,
        _ => return None,
    };
    let mut s = DjSettings::default();
    s.preset(which);
    s.set(Feature::CloseApps, false);
    s.idle_close = false;
    Some(s)
}

/// The presets (confirmed by the user, 12 Nov 2026).
pub const MILD: &[Feature] = &[Feature::NoSleep, Feature::BestPlan, Feature::UsbPower, Feature::Lid, Feature::Notifications, Feature::Battery];
pub const AGGRESSIVE: &[Feature] = &[
    Feature::NoSleep,
    Feature::BestPlan,
    Feature::UsbPower,
    Feature::Lid,
    Feature::Notifications,
    Feature::Battery,
    Feature::Airplane,
    Feature::PauseUpdate,
    Feature::CloseApps,
    Feature::CpuMin,
    Feature::Bluetooth,
];

impl Feature {
    fn index(self) -> usize {
        ALL.iter().position(|&f| f == self).unwrap_or(0)
    }
    /// The settings file's name for it (`g_dj_<key>`).
    pub fn key(self) -> &'static str {
        match self {
            Feature::NoSleep => "nosleep",
            Feature::BestPlan => "plan",
            Feature::UsbPower => "usb",
            Feature::Lid => "lid",
            Feature::Notifications => "notify",
            Feature::Battery => "battery",
            Feature::Airplane => "airplane",
            Feature::PauseUpdate => "wupause",
            Feature::CloseApps => "closeapps",
            Feature::CpuMin => "cpumin",
            Feature::Bluetooth => "bluetooth",
            Feature::HighPriority => "priority",
            Feature::PauseLenovo => "lenovo",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Feature::NoSleep => "No sleep and no screen-off",
            Feature::BestPlan => "Best performance settings",
            Feature::UsbPower => "USB power saving off",
            Feature::Lid => "Closing the lid does nothing",
            Feature::Notifications => "Notifications off",
            Feature::Battery => "Warn when on battery",
            Feature::Airplane => "Airplane mode",
            Feature::PauseUpdate => "Pause Windows Update",
            Feature::CloseApps => "Close other apps",
            Feature::CpuMin => "Processor minimum 100%",
            Feature::Bluetooth => "Bluetooth off",
            Feature::HighPriority => "Harvesta at high priority",
            Feature::PauseLenovo => "Pause Lenovo apps and services (Lenovo laptops only)",
        }
    }
    pub fn tip(self) -> &'static str {
        match self {
            Feature::NoSleep => "While Harvesta runs, Windows neither sleeps nor turns the screen off (a request that ends with Harvesta; no setting is changed).",
            Feature::BestPlan => "Sets these in your active power plan (on the charger and on battery): PCI Express link state power management off, maximum processor state 100%, processor energy performance preference 0 (maximum performance), turn off hard disk after: never, wireless adapter power saving: maximum performance. No other plan is used. The old values are put back when Harvesta closes (or at the next start after a crash). A value your laptop does not have, or that Windows refuses, is skipped and said.",
            Feature::UsbPower => "Sets these in your active power plan (on the charger only; the battery side is never changed): USB selective suspend disabled, USB 3 link power management off. The old values are put back when Harvesta closes (or at the next start after a crash). A value your laptop does not have, or that Windows refuses, is skipped and said.",
            Feature::Lid => "The active power plan's lid-close action is set to Do nothing (on the charger only; the battery side is never changed); the old value is put back when Harvesta closes. Windows may refuse it without administrator rights: then it is skipped.",
            Feature::Notifications => "Windows' notification banners (toasts) are turned off for your account (HKCU, NOC_GLOBAL_SETTING_TOASTS_ENABLED = 0); the old value is put back when Harvesta closes. Windows may only take it up after it next reads the setting; Do not disturb in Quick Settings is the sure way.",
            Feature::Battery => "A clear warning shows over the decks while the charger is unplugged. No setting is changed.",
            Feature::Airplane => "Not available yet in Harvesta (Windows offers no simple way for an app to switch the radios): turn on Airplane mode in Windows' Quick Settings. Nothing is changed.",
            Feature::PauseUpdate => "Pausing Windows Update needs administrator rights, so Harvesta skips it: pause updates in Settings > Windows Update. Nothing is changed.",
            Feature::CloseApps => "Shows a list of the other open apps first; only after you confirm are they asked to close, politely, the way their own close button does (an app with unsaved work asks you). Nothing is ever force-closed; Windows, security software and the apps in the keep list are never touched.",
            Feature::CpuMin => "The active power plan's minimum processor state is set to 100% (on the charger and on battery); the old values are put back when Harvesta closes. Windows may refuse it without administrator rights: then it is skipped.",
            Feature::Bluetooth => "Not available yet in Harvesta (Windows offers no simple way for an app to switch the radios): turn Bluetooth off in Windows' Quick Settings. Nothing is changed.",
            Feature::HighPriority => "Harvesta's process runs at high priority while it is open (it ends with Harvesta; no setting is changed).",
            Feature::PauseLenovo => "Only on a Lenovo laptop: Lenovo's background apps are suspended, its running services stopped and its scheduled tasks switched off while DJ power mode is on, and every one of them is put back as it was when it ends, at Windows shutdown and after a crash (at the next start). Nothing is uninstalled, permanently disabled or reconfigured. Pausing a service needs administrator rights: the ones Windows refuses are skipped and listed.",
        }
    }
}

/// The user's choices, saved as `g_dj_*` lines. A settings file without them loads with Lid and USB power saving on (HV-237); a saved line always wins.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DjSettings {
    pub ticks: [bool; ALL.len()],
    /// Close Harvesta after `idle_minutes` with no deck playing, no recording and no input.
    pub idle_close: bool,
    pub idle_minutes: u32,
    /// Close other apps: exe names never closed (comma-separated).
    pub keep: String,
}

impl Default for DjSettings {
    fn default() -> Self {
        // HV-237: a fresh settings value ticks Lid and USB power saving (charger side only); the rest is off.
        // A saved `g_dj_*` line always wins (`load_kv`), so a saved all-off profile stays all off.
        let mut s = DjSettings::none();
        s.set(Feature::Lid, true);
        s.set(Feature::UsbPower, true);
        s
    }
}

impl DjSettings {
    /// Nothing ticked: what stop() applies to put everything back, and the "before" of the first step.
    pub fn none() -> Self {
        DjSettings { ticks: [false; ALL.len()], idle_close: false, idle_minutes: IDLE_DEFAULT_MIN, keep: String::new() }
    }
    pub fn on(&self, f: Feature) -> bool {
        self.ticks[f.index()]
    }
    pub fn set(&mut self, f: Feature, on: bool) {
        self.ticks[f.index()] = on;
    }
    pub fn tick_mut(&mut self, f: Feature) -> &mut bool {
        &mut self.ticks[f.index()]
    }
    /// A preset sets exactly its ticks (the others off); the idle close and keep list stay.
    pub fn preset(&mut self, which: &[Feature]) {
        for f in ALL {
            self.set(f, which.contains(&f));
        }
    }
    pub fn any_on(&self) -> bool {
        self.ticks.iter().any(|&t| t)
    }
    pub fn kv(&self) -> Vec<(String, String)> {
        let b = |v: bool| if v { "1" } else { "0" }.to_string();
        let mut o: Vec<(String, String)> = ALL.iter().map(|f| (format!("g_dj_{}", f.key()), b(self.on(*f)))).collect();
        o.push(("g_dj_idle".into(), b(self.idle_close)));
        o.push(("g_dj_idle_min".into(), self.idle_minutes.to_string()));
        o.push(("g_dj_keep".into(), self.keep.clone()));
        o
    }
    /// One `g_dj_*` line; anything not understood leaves the setting as it was.
    pub fn load_kv(&mut self, k: &str, v: &str) {
        let Some(name) = k.strip_prefix("g_dj_") else { return };
        match name {
            "idle" => self.idle_close = v == "1",
            "idle_min" => self.idle_minutes = v.trim().parse::<u32>().ok().filter(|&m| m >= 1).map(|m| m.min(24 * 60)).unwrap_or(IDLE_DEFAULT_MIN),
            "keep" => self.keep = v.to_string(),
            _ => {
                if let Some(f) = ALL.iter().find(|f| f.key() == name) {
                    self.set(*f, v == "1");
                }
            }
        }
    }
}

/// What came of a ticked feature.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Set(String),
    /// Some of a feature's values are set, some not (the text says which and why).
    Partial(String),
    Skipped(String),
}

/// DJ power mode's state, for the Power page and the pre-gig check.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Status {
    /// The ticked features in page order, with what came of each.
    pub items: Vec<(Feature, Outcome)>,
    /// rc.40: a soak or screenshot run never applies DJ power mode; this many features are ticked
    /// for normal runs (0 in a normal run).
    pub test_run_ticks: usize,
    /// rc.41: this is a soak or screenshot run (it never applies DJ power mode, ticks or not;
    /// a screenshot run has fixed settings, not the user's).
    pub test_run: bool,
}

impl Status {
    pub fn on(&self) -> bool {
        !self.items.is_empty()
    }
    pub fn get(&self, f: Feature) -> Option<&Outcome> {
        self.items.iter().find(|(g, _)| *g == f).map(|(_, o)| o)
    }
}

/// A top-level window of another app (Close other apps).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppWindow {
    pub hwnd: isize,
    pub pid: u32,
    /// The program's full path (empty when Windows would not say: such a window is never touched).
    pub exe: String,
    pub title: String,
}

impl AppWindow {
    pub fn exe_name(&self) -> String {
        exe_name(&self.exe)
    }
}

pub fn exe_name(path: &str) -> String {
    path.rsplit(['\\', '/']).next().unwrap_or("").to_ascii_lowercase()
}

/// Programs never closed, whatever the keep list says.
const NEVER: &[&str] = &[
    "explorer.exe",
    "dwm.exe",
    "csrss.exe",
    "winlogon.exe",
    "services.exe",
    "lsass.exe",
    "svchost.exe",
    "msmpeng.exe",
    "nissrv.exe",
    "audiodg.exe",
    "ctfmon.exe",
    "searchhost.exe",
    "searchapp.exe",
    "shellexperiencehost.exe",
    "startmenuexperiencehost.exe",
    "textinputhost.exe",
    "sihost.exe",
    "runtimebroker.exe",
    "ssh.exe",
    "sshd.exe",
    "ssh-agent.exe",
    "taskmgr.exe",
    "smss.exe",
    "wininit.exe",
    "fontdrvhost.exe",
    "lockapp.exe",
    "applicationframehost.exe",
    "systemsettings.exe",
    "consent.exe",
];

/// System and security programs, Harvesta itself, and anything in the Windows folder.
pub fn never_touch(exe_path: &str, windir: &str) -> bool {
    let name = exe_name(exe_path);
    if name.is_empty() {
        return true; // Windows would not say what it is: a protected process
    }
    let lower = exe_path.to_ascii_lowercase().replace('/', "\\");
    let win = windir.trim_end_matches(['\\', '/']).to_ascii_lowercase().replace('/', "\\");
    let in_windows = (!win.is_empty() && lower.starts_with(&format!("{win}\\"))) || lower.starts_with("c:\\windows\\");
    in_windows
        || NEVER.contains(&name.as_str())
        || name.starts_with("securityhealth")
        || name.starts_with("msmpeng")
        || name.starts_with("mpdefender")
        || name.contains("defender")
        || name.starts_with("decks")
        || name.starts_with("harvesta")
        || lower.contains("\\windows defender\\")
        || lower.contains("\\microsoft\\windows defender")
}

/// The keep list as lower-case exe names ("Chrome, obs64.exe" -> chrome.exe, obs64.exe).
pub fn keep_names(keep: &str) -> Vec<String> {
    keep.split([',', ';', '\n'])
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .map(|s| if s.ends_with(".exe") { s } else { format!("{s}.exe") })
        .collect()
}

/// The windows Close other apps would close: not Harvesta's own, not the never-touch list, not
/// the keep list.
pub fn closable(wins: &[AppWindow], keep: &str, own_pid: u32, windir: &str) -> Vec<AppWindow> {
    let keep = keep_names(keep);
    wins.iter().filter(|w| w.pid != own_pid && w.pid > 4 && !never_touch(&w.exe, windir) && !keep.contains(&w.exe_name())).cloned().collect()
}

/// The idle close, from moment to moment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Idle {
    /// Not ticked, or a deck plays or records.
    Off,
    /// Counting the idle time; no warning yet.
    Waiting,
    /// The warning shows: seconds left.
    Countdown(u64),
    /// Time is up: close Harvesta.
    Close,
}

/// The idle close's decision. `last_input`: the last user input, deck playing or recording (or
/// Cancel); never while a deck plays or records.
pub fn idle_decision(enabled: bool, playing: bool, recording: bool, last_input: Instant, now: Instant, minutes: u32) -> Idle {
    if !enabled || playing || recording {
        return Idle::Off;
    }
    let idle = now.saturating_duration_since(last_input);
    let warn_at = Duration::from_secs(minutes.max(1) as u64 * 60);
    let close_at = warn_at + Duration::from_secs(COUNTDOWN_SECS);
    if idle < warn_at {
        Idle::Waiting
    } else if idle < close_at {
        Idle::Countdown((close_at - idle).as_secs_f64().ceil() as u64)
    } else {
        Idle::Close
    }
}

/// The App's side of DJ power mode: what was last applied, the idle clock and the close list.
pub struct DjUi {
    /// The ticks last applied (None before the first frame).
    pub applied: Option<[bool; ALL.len()]>,
    /// The last user input, deck playing or recording (the idle clock).
    pub last_input: Instant,
    pub idle: Idle,
    /// The idle close asked for the window to close.
    pub closing: bool,
    /// Close other apps: the list shown for confirmation.
    pub close_list: Option<Vec<AppWindow>>,
}

impl Default for DjUi {
    fn default() -> Self {
        DjUi { applied: None, last_input: Instant::now(), idle: Idle::Off, closing: false, close_list: None }
    }
}

/// HV-125: what kind of Lenovo thing is paused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LenovoKind {
    /// A running service: stopped, started again after.
    Service,
    /// An enabled scheduled task: switched off, on again after.
    Task,
    /// A running app: suspended, resumed after. The id is `pid:start time:name`.
    Process,
}

impl LenovoKind {
    fn key(self) -> &'static str {
        match self {
            LenovoKind::Service => "service",
            LenovoKind::Task => "task",
            LenovoKind::Process => "process",
        }
    }
}

/// One Lenovo thing that DJ power mode paused (or may pause).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LenovoItem {
    pub kind: LenovoKind,
    pub id: String,
}

impl LenovoItem {
    /// For the log: "service LenovoVantageService".
    pub fn name(&self) -> String {
        format!("{} {}", self.kind.key(), self.id)
    }
}

/// Windows, as DJ power mode sees it. Power plans are GUID text, lower case.
pub trait Backend {
    /// HV-125: is this a Lenovo machine? (Nothing of Lenovo's is touched on any other.)
    fn is_lenovo(&mut self) -> bool {
        false
    }
    /// HV-125: the Lenovo apps, services and tasks that are running or on right now.
    fn lenovo_items(&mut self) -> Vec<LenovoItem> {
        Vec::new()
    }
    /// HV-125: pause one; Err says why not (administrator rights, ...).
    fn pause_lenovo(&mut self, _: &LenovoItem) -> Result<(), String> {
        Err(NOT_YET.into())
    }
    /// HV-125: put one back as it was. Ok also when it is gone (a process that ended, a task deleted).
    fn resume_lenovo(&mut self, _: &LenovoItem) -> Result<(), String> {
        Err(NOT_YET.into())
    }
    /// Hold off sleep and screen-off (`on`), or let go.
    fn keep_awake(&mut self, on: bool) -> Result<(), String>;
    /// High priority for this process (`Some(class)` to set, the old class back on release).
    fn priority(&mut self) -> Result<u32, String>;
    fn set_priority(&mut self, class: u32) -> Result<(), String>;
    fn active_scheme(&mut self) -> Result<String, String>;
    /// (on the charger, on battery).
    fn read_power(&mut self, scheme: &str, sub: &str, setting: &str) -> Result<(u32, u32), String>;
    fn write_power(&mut self, scheme: &str, sub: &str, setting: &str, ac: u32, dc: u32) -> Result<(), String>;
    /// The notification banners value: None when it is not there.
    fn read_toasts(&mut self) -> Result<Option<u32>, String>;
    /// None deletes the value.
    fn write_toasts(&mut self, v: Option<u32>) -> Result<(), String>;
    /// Some(true) on battery, None when unknown.
    fn on_battery(&mut self) -> Option<bool>;
    fn windows(&mut self) -> Vec<AppWindow>;
    /// Ask a window to close (WM_CLOSE), never forcing.
    fn close_window(&mut self, hwnd: isize) -> Result<(), String>;
    fn own_pid(&self) -> u32;
    fn windir(&self) -> String;
}

pub const HIGH_PRIORITY_CLASS: u32 = 0x80;

/// One power-plan value a feature writes: (subgroup, setting) on the active plan, AC and DC.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PowerValue {
    pub name: &'static str,
    pub sub: &'static str,
    pub setting: &'static str,
    pub value: u32,
    /// HV-237: only the charger (AC) value is written and put back; the battery (DC) value is never touched.
    pub ac_only: bool,
}

const fn pv(name: &'static str, sub: &'static str, setting: &'static str, value: u32) -> PowerValue {
    PowerValue { name, sub, setting, value, ac_only: false }
}

/// HV-237: a value written on the charger side only (DJing happens on mains power).
const fn pv_ac(name: &'static str, sub: &'static str, setting: &'static str, value: u32) -> PowerValue {
    PowerValue { name, sub, setting, value, ac_only: true }
}

/// The value DJ power mode writes, if this noted setting is one that is written and put back on the charger side only.
fn ac_only_target(sub: &str, setting: &str) -> Option<u32> {
    POWER_FEATURES.iter().flat_map(|f| power_values(*f)).find(|v| v.sub == sub && v.setting == setting && v.ac_only).map(|v| v.value)
}

const LID_VALUES: &[PowerValue] = &[pv_ac("lid close action: do nothing", SUB_BUTTONS, LID_ACTION, 0)];
const CPU_VALUES: &[PowerValue] = &[pv("minimum processor state 100%", SUB_PROCESSOR, CPU_MIN, 100)];
/// USB power saving off (the user's option 2: on the active plan, no plan of its own).
const USB_VALUES: &[PowerValue] = &[pv_ac("USB selective suspend disabled", SUB_USB, USB_SUSPEND, 0), pv_ac("USB 3 link power management off", SUB_USB, USB3_LPM, 0)];
/// Best performance (without the minimum processor state: that is its own feature).
const PLAN_VALUES: &[PowerValue] = &[
    pv("PCI Express link state power management off", SUB_PCIE, PCIE_ASPM, 0),
    pv("maximum processor state 100%", SUB_PROCESSOR, CPU_MAX, 100),
    pv("processor energy performance preference 0 (maximum performance)", SUB_PROCESSOR, CPU_EPP, 0),
    pv("turn off hard disk after: never", SUB_DISK, DISK_OFF, 0),
    pv("wireless adapter power saving: maximum performance", SUB_WIRELESS, WIRELESS_PS, 0),
];

/// The power-plan values a feature writes (none for the others).
pub fn power_values(f: Feature) -> &'static [PowerValue] {
    match f {
        Feature::Lid => LID_VALUES,
        Feature::CpuMin => CPU_VALUES,
        Feature::UsbPower => USB_VALUES,
        Feature::BestPlan => PLAN_VALUES,
        _ => &[],
    }
}

/// The features that write power-plan values.
const POWER_FEATURES: [Feature; 4] = [Feature::Lid, Feature::CpuMin, Feature::UsbPower, Feature::BestPlan];

/// A note older than this is applied only while the DJ values are still in force.
pub const NOTE_MAX_AGE_SECS: u64 = 14 * 24 * 3600;

/// The highest sane value of a setting DJ power mode changes (None: it is not one of them).
fn sane_max(setting: &str) -> Option<u32> {
    Some(match setting {
        LID_ACTION => 3,
        CPU_MIN | CPU_MAX | CPU_EPP => 100,
        USB_SUSPEND => 1,
        USB3_LPM => 3,
        PCIE_ASPM => 3,
        DISK_OFF => 24 * 3600,
        WIRELESS_PS => 3,
        _ => return None,
    })
}

/// The name of a noted value, for the health log.
fn value_name(sub: &str, setting: &str) -> String {
    POWER_FEATURES.iter().flat_map(|f| power_values(*f)).find(|v| v.sub == sub && v.setting == setting).map_or_else(|| format!("power setting {sub}/{setting}"), |v| v.name.to_string())
}

/// The old value of one power setting: the plan it was written in and (AC, DC).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PowerOld {
    pub sub: String,
    pub setting: String,
    pub scheme: String,
    pub ac: u32,
    pub dc: u32,
}

/// The note: what to put back. Each line stands on its own, so a bad line loses only itself.
/// Power values are `plan:<subgroup>/<setting>=<plan>,<ac>,<dc>`; the first notes' `lid=` and
/// `cpu=` lines (rc.37) still read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Journal {
    /// HV-198: the computer that wrote the note, and when (seconds since 1970); None in an older note.
    pub computer: Option<String>,
    pub written: Option<u64>,
    pub power: Vec<PowerOld>,
    /// Some(None): the value was not there (it is deleted on restore).
    pub toasts: Option<Option<u32>>,
    /// HV-125: the Lenovo things paused and not yet put back.
    pub lenovo: Vec<LenovoItem>,
}

impl Journal {
    pub fn is_empty(&self) -> bool {
        self.power.is_empty() && self.toasts.is_none() && self.lenovo.is_empty()
    }
    pub fn text(&self) -> String {
        let mut s = String::from("# Harvesta DJ power mode: the Windows settings to put back\n");
        if let Some(c) = &self.computer {
            s += &format!("computer={c}\n");
        }
        if let Some(w) = self.written {
            s += &format!("written={w}\n");
        }
        for o in &self.power {
            s += &format!("plan:{}/{}={},{},{}\n", o.sub, o.setting, o.scheme, o.ac, o.dc);
        }
        match self.toasts {
            Some(Some(v)) => s += &format!("toasts={v}\n"),
            Some(None) => s += "toasts=absent\n",
            None => {}
        }
        for it in &self.lenovo {
            s += &format!("lenovo:{}={}\n", it.kind.key(), it.id);
        }
        s
    }
    pub fn parse(s: &str) -> Journal {
        let power = |sub: &str, setting: &str, v: &str| {
            let mut it = v.split(',').map(str::trim);
            let scheme = it.next()?.to_ascii_lowercase();
            let ac = it.next()?.parse().ok()?;
            let dc = it.next()?.parse().ok()?;
            let (sub, setting) = (sub.trim().to_ascii_lowercase(), setting.trim().to_ascii_lowercase());
            let ok = it.next().is_none() && [&scheme, &sub, &setting].iter().all(|g| crate::power::valid_guid(g));
            ok.then_some(PowerOld { sub, setting, scheme, ac, dc })
        };
        let mut j = Journal::default();
        for l in s.lines() {
            let Some((k, v)) = l.split_once('=') else { continue };
            let k = k.trim();
            let p = match k {
                "lid" => power(SUB_BUTTONS, LID_ACTION, v),
                "cpu" => power(SUB_PROCESSOR, CPU_MIN, v),
                "computer" => {
                    j.computer = Some(v.trim().to_string()).filter(|c| !c.is_empty());
                    None
                }
                "written" => {
                    j.written = v.trim().parse().ok();
                    None
                }
                "toasts" => {
                    j.toasts = match v.trim() {
                        "absent" => Some(None),
                        n => n.parse().ok().map(Some),
                    };
                    None
                }
                _ if k.starts_with("lenovo:") => {
                    let kind = match &k[7..] {
                        "service" => Some(LenovoKind::Service),
                        "task" => Some(LenovoKind::Task),
                        "process" => Some(LenovoKind::Process),
                        _ => None,
                    };
                    let id = v.trim_end_matches(['\r', '\n']);
                    if let Some(kind) = kind.filter(|_| !id.is_empty()) {
                        let it = LenovoItem { kind, id: id.to_string() };
                        if !j.lenovo.contains(&it) {
                            j.lenovo.push(it);
                        }
                    }
                    None
                }
                _ => k.strip_prefix("plan:").and_then(|g| g.split_once('/')).and_then(|(sub, setting)| power(sub, setting, v)),
            };
            // the first note of a value is its true old value
            if let Some(p) = p.filter(|p| j.find(&p.sub, &p.setting).is_none()) {
                j.power.push(p);
            }
        }
        j
    }
    pub fn find(&self, sub: &str, setting: &str) -> Option<&PowerOld> {
        self.power.iter().find(|o| o.sub == sub && o.setting == setting)
    }
    fn remove(&mut self, sub: &str, setting: &str) {
        self.power.retain(|o| !(o.sub == sub && o.setting == setting));
    }
}

/// HV-198: the note is kept in the computer-wide folder (`power::machine_dir`), not in the data
/// folder: the Windows settings it puts back are the computer's, so a run killed on one data folder
/// is found by the next start on any other.
pub fn journal_path() -> PathBuf {
    crate::power::machine_dir().join(JOURNAL_FILE)
}

/// Where the note was kept before HV-198 (the data folder): still read at the start.
pub fn legacy_journal_path() -> PathBuf {
    crate::power::legacy_dir().join(JOURNAL_FILE)
}

/// rc.40 (the Yoga's restart test, item 23: a critical end with Harvesta minimized left 29 power
/// values changed until the next start): Windows is ending the session, so every value on the
/// note goes back now, synchronously, in the window's message handler. The process may be ended
/// as soon as that handler returns, so nothing waits for a frame. The note is the full record
/// (it is written before each value is changed), so this works whatever the app is doing; the
/// app's own close, if it still comes, finds everything already back. Returns whether there
/// was a note.
pub fn restore_for_session_end<B: Backend>(backend: B, journal: PathBuf) -> bool {
    if !journal.exists() {
        return false;
    }
    let mut m = DjMode::new(backend, journal);
    m.restore_note("dj_mode_session_end", "Windows is ending the session: putting DJ power mode's settings back now");
    true
}

pub struct DjMode<B: Backend> {
    backend: B,
    journal_path: PathBuf,
    /// What is on the note (and so to be put back).
    journal: Journal,
    /// The features changed by us now (the power-plan features: their lines on the note).
    applied: [bool; ALL.len()],
    outcome: [Option<Outcome>; ALL.len()],
    /// The ticks last applied.
    wanted: [bool; ALL.len()],
    /// The priority class before High priority.
    old_priority: Option<u32>,
    battery: bool,
    battery_at: Option<Instant>,
    scheme_at: Option<Instant>,
    /// Close other apps: how many were asked to close (None: not confirmed yet).
    apps_asked: Option<usize>,
    /// The note on disk is this run's (read at the start or written since): only then may it be
    /// rewritten or deleted (a screenshot run never touches an earlier run's note).
    owns_note: bool,
}

impl<B: Backend> DjMode<B> {
    pub fn new(backend: B, journal_path: PathBuf) -> Self {
        DjMode {
            backend,
            journal_path,
            journal: Journal::default(),
            applied: [false; ALL.len()],
            outcome: std::array::from_fn(|_| None),
            wanted: [false; ALL.len()],
            old_priority: None,
            battery: false,
            battery_at: None,
            scheme_at: None,
            apps_asked: None,
            owns_note: false,
        }
    }

    /// At the start, before anything else: the values noted by a run that was killed (or by a
    /// Windows restart) are put back. What could not be put back stays on the note for the next
    /// start, and that value is not changed again meanwhile (its true old value is on the note).
    pub fn restore_left_over(&mut self) {
        // HV-198: a note an older version left in the data folder goes back first; what could not
        // be put back moves to the computer-wide note, where the next start retries it
        if self.journal_path == journal_path() {
            let legacy = legacy_journal_path();
            if legacy != self.journal_path && legacy.exists() {
                let machine = std::mem::replace(&mut self.journal_path, legacy.clone());
                let why = format!("a note from an earlier version was found ({}): putting the settings back", legacy.display());
                self.restore_note("dj_mode_restored", &why);
                self.journal_path = machine;
                if !self.journal.is_empty() && self.write_journal().is_ok() {
                    let _ = std::fs::remove_file(&legacy);
                }
            }
        }
        let why = format!("a note from an earlier run was found ({}): putting the settings back", self.journal_path.display());
        self.restore_note("dj_mode_restored", &why);
    }

    /// HV-198: a note is applied only if it can be trusted: written on this computer (or an older
    /// note with no name, which must then pass every other check), every plan and setting on it
    /// exists here, every value is one this program writes and in its sane range, and it is not
    /// older than `NOTE_MAX_AGE_SECS` unless the DJ values are still in force (then the computer is
    /// probably still on them from a killed run). Err(reason): nothing is written.
    fn vet(&mut self, j: &Journal) -> Result<Option<String>, String> {
        let me = crate::power::computer_name();
        let mut remark = None;
        match &j.computer {
            Some(c) if !c.eq_ignore_ascii_case(&me) => return Err(format!("it was written on computer {c}, this is {me}")),
            Some(_) => {}
            None => remark = Some("the note has no computer name (an older version wrote it): applied because every plan, setting and value on it checks out".to_string()),
        }
        for o in &j.power {
            let Some(max) = sane_max(&o.setting) else { return Err(format!("it has a line for a setting DJ power mode never changes ({}/{})", o.sub, o.setting)) };
            if o.ac > max || o.dc > max {
                return Err(format!("{}: the noted value {}/{} is out of range (at most {max})", value_name(&o.sub, &o.setting), o.ac, o.dc));
            }
            if let Err(e) = self.backend.read_power(&o.scheme, &o.sub, &o.setting) {
                return Err(format!("{}: plan {} or the setting is not on this computer ({e})", value_name(&o.sub, &o.setting), o.scheme));
            }
        }
        if let Some(Some(v)) = j.toasts {
            if v > 1 {
                return Err(format!("the noted notifications value {v} is out of range"));
            }
        }
        let age = match j.written {
            Some(w) => crate::power::now_secs().saturating_sub(w),
            None => std::fs::metadata(&self.journal_path).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).map_or(0, |d| d.as_secs()),
        };
        if age > NOTE_MAX_AGE_SECS && !j.power.is_empty() {
            let in_force = j.power.iter().any(|o| {
                let target = POWER_FEATURES.iter().flat_map(|f| power_values(*f)).find(|v| v.sub == o.sub && v.setting == o.setting).map(|v| v.value);
                target.is_some_and(|t| self.backend.read_power(&o.scheme, &o.sub, &o.setting) == Ok((t, t)))
            });
            if !in_force {
                return Err(format!("it is {} days old and DJ power mode's values are no longer in force (the settings may have been chosen since)", age / 86400));
            }
        }
        Ok(remark)
    }

    /// Everything on the note on disk goes back, logged as `kind`.
    fn restore_note(&mut self, kind: &str, why: &str) {
        let Ok(text) = std::fs::read_to_string(&self.journal_path) else { return };
        let j = Journal::parse(&text);
        if !j.is_empty() {
            match self.vet(&j) {
                Ok(Some(remark)) => crate::health::event("dj_mode", &remark),
                Ok(None) => {}
                Err(reason) => {
                    // never applied, never deleted: moved aside so DJ power mode still works at the next gig
                    let moved = crate::power::set_aside(&self.journal_path).map_or(String::new(), |p| format!("; moved aside as {}", p.display()));
                    crate::health::event("dj_mode_rejected", &format!("the note {} was NOT applied: {reason}{moved}", self.journal_path.display()));
                    return;
                }
            }
        }
        self.owns_note = true;
        if j.is_empty() {
            crate::health::event("dj_mode_failed", &format!("the note {JOURNAL_FILE} holds nothing readable: deleted, no setting was changed"));
            let _ = std::fs::remove_file(&self.journal_path);
            return;
        }
        crate::health::event(kind, why);
        self.journal = j;
        for old in self.journal.power.clone() {
            self.put_back_value(&old, kind);
        }
        if self.journal.toasts.is_some() {
            self.put_back_toasts(kind);
        }
        for it in self.journal.lenovo.clone() {
            self.put_back_lenovo(&it, kind);
        }
        self.save_journal();
    }

    /// Start, or follow changed ticks: what is newly ticked is applied, what is newly unticked
    /// is put back.
    pub fn apply(&mut self, s: &DjSettings) {
        for f in ALL {
            let want = s.on(f);
            let was = self.wanted[f.index()];
            if want && (!was || self.outcome[f.index()].is_none()) {
                self.wanted[f.index()] = true;
                let o = self.apply_one(f);
                self.note_outcome(f, &o);
                self.outcome[f.index()] = Some(o);
            } else if !want && was {
                self.wanted[f.index()] = false;
                self.release_one(f);
                self.outcome[f.index()] = None;
            }
        }
    }

    /// Harvesta closes: everything is put back now.
    pub fn stop(&mut self) {
        if self.wanted.iter().any(|&w| w) || self.applied.iter().any(|&a| a) {
            crate::health::event("dj_mode", "off: putting every changed setting back");
        }
        // HV-237: "everything off" (the default now ticks Lid and USB, which must not be applied again at the exit)
        self.apply(&DjSettings::none());
        self.save_journal();
    }

    /// Called every frame: the battery read every 5 s; the power-plan values follow the active
    /// plan (the user, or the HV-044 tick, chose another plan).
    pub fn tick(&mut self, now: Instant) {
        if self.wanted[Feature::Battery.index()] && self.battery_at.is_none_or(|t| now.duration_since(t) >= Duration::from_secs(5)) {
            self.battery_at = Some(now);
            let b = self.backend.on_battery() == Some(true);
            if b != self.battery {
                crate::health::event("dj_mode", if b { "on battery: the warning shows" } else { "on the charger again" });
            }
            self.battery = b;
        }
        let follow = POWER_FEATURES.iter().any(|f| self.applied[f.index()]);
        if follow && self.scheme_at.is_none_or(|t| now.duration_since(t) >= Duration::from_secs(2)) {
            self.scheme_at = Some(now);
            let Ok(active) = self.backend.active_scheme() else { return };
            for f in POWER_FEATURES {
                let on_other = self.applied[f.index()] && power_values(f).iter().any(|v| self.journal.find(v.sub, v.setting).is_some_and(|o| o.scheme != active));
                if on_other {
                    crate::health::event("dj_mode", &format!("{}: the active power plan changed to {active}: the settings move with it", f.label()));
                    self.release_power(f);
                    let o = self.apply_power(f);
                    self.note_outcome(f, &o);
                    self.outcome[f.index()] = Some(o);
                }
            }
        }
    }

    pub fn on_battery(&self) -> bool {
        self.wanted[Feature::Battery.index()] && self.battery
    }

    /// The windows Close other apps would close now.
    pub fn close_candidates(&mut self, keep: &str) -> Vec<AppWindow> {
        let wins = self.backend.windows();
        closable(&wins, keep, self.backend.own_pid(), &self.backend.windir())
    }

    /// The user confirmed the list: each window on it that is still there (same process, still
    /// closable) is asked to close. Returns how many were asked.
    pub fn close_confirmed(&mut self, list: &[AppWindow], keep: &str) -> usize {
        let now = self.close_candidates(keep);
        let mut n = 0;
        for w in list.iter().filter(|w| now.iter().any(|x| x.hwnd == w.hwnd && x.pid == w.pid)) {
            match self.backend.close_window(w.hwnd) {
                Ok(()) => {
                    n += 1;
                    crate::health::event("dj_mode", &format!("close other apps: asked {} (\"{}\") to close", w.exe_name(), w.title));
                }
                Err(e) => crate::health::event("dj_mode_failed", &format!("close other apps: {} did not take the request: {e}", w.exe_name())),
            }
        }
        self.apps_asked = Some(n);
        if self.wanted[Feature::CloseApps.index()] {
            self.outcome[Feature::CloseApps.index()] = Some(Outcome::Set(format!("{n} app window(s) asked to close")));
        }
        n
    }

    /// What is set and what was skipped, and why (the ticked features in page order).
    pub fn status(&self) -> Status {
        let items = ALL.into_iter().filter(|f| self.wanted[f.index()]).map(|f| (f, self.outcome[f.index()].clone().unwrap_or_else(|| Outcome::Skipped("not applied yet".into())))).collect();
        Status { items, test_run_ticks: 0, test_run: false }
    }

    fn note_outcome(&self, f: Feature, o: &Outcome) {
        match o {
            Outcome::Set(d) => crate::health::event("dj_mode", &format!("{}: {d}", f.label())),
            Outcome::Partial(d) => crate::health::event("dj_mode_skipped", &format!("{}: partly set: {d}", f.label())),
            Outcome::Skipped(why) => crate::health::event("dj_mode_skipped", &format!("{}: {why}", f.label())),
        }
    }

    fn apply_one(&mut self, f: Feature) -> Outcome {
        match f {
            Feature::NoSleep => match self.backend.keep_awake(true) {
                Ok(()) => {
                    self.applied[f.index()] = true;
                    Outcome::Set("Windows is asked to stay awake with the screen on while Harvesta runs".into())
                }
                Err(e) => Outcome::Skipped(format!("Windows refused the request: {e}")),
            },
            Feature::HighPriority => {
                let old = match self.backend.priority() {
                    Ok(c) => c,
                    Err(e) => return Outcome::Skipped(format!("the priority could not be read: {e}")),
                };
                match self.backend.set_priority(HIGH_PRIORITY_CLASS) {
                    Ok(()) => {
                        self.old_priority = Some(old);
                        self.applied[f.index()] = true;
                        Outcome::Set("Harvesta runs at high priority".into())
                    }
                    Err(e) => Outcome::Skipped(format!("Windows refused it: {e}")),
                }
            }
            Feature::Lid | Feature::CpuMin | Feature::UsbPower | Feature::BestPlan => self.apply_power(f),
            Feature::Notifications => self.apply_toasts(),
            Feature::Battery => Outcome::Set("a warning shows while the charger is unplugged".into()),
            Feature::PauseLenovo => self.apply_lenovo(),
            Feature::Airplane | Feature::Bluetooth => Outcome::Skipped(NOT_YET.into()),
            Feature::PauseUpdate => Outcome::Skipped(NEEDS_ADMIN.into()),
            Feature::CloseApps => match self.apps_asked {
                Some(n) => Outcome::Set(format!("{n} app window(s) asked to close")),
                None => Outcome::Skipped("not run yet: it runs only after you see the list and confirm it (Preferences > Global Settings > Power)".into()),
            },
        }
    }

    fn release_one(&mut self, f: Feature) {
        if POWER_FEATURES.contains(&f) {
            return self.release_power(f);
        }
        if f == Feature::PauseLenovo {
            return self.release_lenovo();
        }
        if !self.applied[f.index()] {
            return;
        }
        match f {
            Feature::NoSleep => {
                let _ = self.backend.keep_awake(false);
                crate::health::event("dj_mode", "No sleep and no screen-off: let go");
            }
            Feature::HighPriority => {
                let old = self.old_priority.take().unwrap_or(0x20);
                let _ = self.backend.set_priority(old);
                crate::health::event("dj_mode", &format!("Harvesta at high priority: back to class 0x{old:x}"));
            }
            Feature::Notifications => {
                self.put_back_toasts("dj_mode");
                self.save_journal();
                return;
            }
            _ => {}
        }
        self.applied[f.index()] = false;
    }

    /// A power-plan feature: each of its values on the active plan, AC and DC. A value the plan
    /// does not have, or that Windows refuses, is skipped and said; one already at its target is
    /// neither written nor noted.
    fn apply_power(&mut self, f: Feature) -> Outcome {
        let scheme = match self.backend.active_scheme() {
            Ok(s) => s,
            Err(e) => return Outcome::Skipped(format!("the active power plan could not be read: {e}")),
        };
        let (mut changed, mut already, mut not) = (Vec::new(), Vec::new(), Vec::new());
        for v in power_values(f) {
            if self.journal.find(v.sub, v.setting).is_some() {
                not.push(format!("{} (a value from an earlier run could not be put back yet: it is retried at the next start, so it is not changed again)", v.name));
                continue;
            }
            let (ac, dc) = match self.backend.read_power(&scheme, v.sub, v.setting) {
                Ok(x) => x,
                Err(e) => {
                    not.push(format!("{} (this laptop's power plan does not have it: {e})", v.name));
                    continue;
                }
            };
            // HV-237: a charger-only value is "already so" when the charger side is
            if ac == v.value && (v.ac_only || dc == v.value) {
                already.push(v.name.to_string());
                continue;
            }
            // the note first: if Harvesta dies right after the change, the next start can undo it
            self.journal.power.push(PowerOld { sub: v.sub.into(), setting: v.setting.into(), scheme: scheme.clone(), ac, dc });
            if let Err(e) = self.write_journal() {
                self.journal.remove(v.sub, v.setting);
                not.push(format!("{} (the restore note could not be written ({e}), so it was not changed)", v.name));
                continue;
            }
            // HV-237: a charger-only value keeps the battery side as it is (written back unchanged)
            let new_dc = if v.ac_only { dc } else { v.value };
            match self.backend.write_power(&scheme, v.sub, v.setting, v.value, new_dc) {
                Ok(()) => {
                    self.applied[f.index()] = true;
                    changed.push(if v.ac_only { format!("{} (was {ac} on the charger; the battery side is not touched)", v.name) } else { format!("{} (was {ac} on the charger, {dc} on battery)", v.name) });
                }
                Err(e) => {
                    // only if it really is unchanged does the note lose it
                    if self.backend.read_power(&scheme, v.sub, v.setting) == Ok((ac, dc)) {
                        self.journal.remove(v.sub, v.setting);
                    } else {
                        self.applied[f.index()] = true;
                    }
                    self.save_journal();
                    not.push(format!("{} ({NEEDS_ADMIN}; Windows said: {e})", v.name));
                }
            }
        }
        let mut parts = Vec::new();
        if !changed.is_empty() {
            parts.push(format!("changed in plan {scheme}: {}", changed.join(", ")));
        }
        if !already.is_empty() {
            parts.push(format!("already so (nothing changed): {}", already.join(", ")));
        }
        if !not.is_empty() {
            parts.push(format!("not set: {}", not.join("; ")));
        }
        let text = parts.join(". ");
        match (not.is_empty(), changed.is_empty() && already.is_empty()) {
            (true, _) => Outcome::Set(text),
            (false, true) => Outcome::Skipped(text),
            (false, false) => Outcome::Partial(text),
        }
    }

    /// Every noted value of a power-plan feature goes back.
    fn release_power(&mut self, f: Feature) {
        let mine: Vec<PowerOld> = power_values(f).iter().filter_map(|v| self.journal.find(v.sub, v.setting).cloned()).collect();
        for old in &mine {
            self.put_back_value(old, "dj_mode");
        }
        self.applied[f.index()] = false;
        if !mine.is_empty() {
            self.save_journal();
        }
    }

    /// One noted value back into its plan; its line goes once it is back, and stays for the
    /// next start if Windows refused.
    fn put_back_value(&mut self, old: &PowerOld, kind: &str) {
        let name = value_name(&old.sub, &old.setting);
        // HV-237: a charger-only value puts back the charger side; the battery side is whatever it is now
        // (the note's battery number is not used, so a change the person made meanwhile is kept)
        // A note written by an earlier build changed both sides: the battery side is still the target while the note
        // holds another value, so that one goes back too.
        let want_dc = match ac_only_target(&old.sub, &old.setting) {
            Some(target) => match self.backend.read_power(&old.scheme, &old.sub, &old.setting) {
                Ok((_, now)) if now == target && old.dc != target => old.dc,
                Ok((_, now)) => now,
                Err(_) => old.dc,
            },
            None => old.dc,
        };
        let wrote = self.backend.write_power(&old.scheme, &old.sub, &old.setting, old.ac, want_dc);
        // HV-198: a put-back counts only when the value reads back as it was noted
        let wrote = wrote.and_then(|()| match self.backend.read_power(&old.scheme, &old.sub, &old.setting) {
            Ok(got) if got == (old.ac, want_dc) => Ok(()),
            Ok(got) => Err(format!("it did not stick: read back {}/{}, wanted {}/{}", got.0, got.1, old.ac, want_dc)),
            Err(e) => Err(format!("it could not be read back to check: {e}")),
        });
        match wrote {
            Ok(()) => {
                self.journal.remove(&old.sub, &old.setting);
                crate::health::event(kind, &format!("{name}: put back to {} on the charger, {} on battery (plan {})", old.ac, old.dc, old.scheme));
            }
            Err(e) => crate::health::event("dj_mode_failed", &format!("{name}: putting the old value back failed: {e}; it stays on the note for the next start")),
        }
    }

    /// HV-125: on a Lenovo laptop only, each Lenovo app, service and task that is on is paused, one at a time, its line
    /// on the note first. What Windows refuses (administrator rights) is skipped and said; DJ mode never fails for it.
    fn apply_lenovo(&mut self) -> Outcome {
        if !self.backend.is_lenovo() {
            crate::health::event("lenovo_pause", "skipped: not a Lenovo laptop, nothing touched");
            return Outcome::Skipped("this is not a Lenovo laptop: nothing was touched".into());
        }
        if !self.journal.lenovo.is_empty() {
            return Outcome::Skipped("Lenovo items from an earlier run could not be put back yet (retried at the next start), so none are paused again".into());
        }
        let items = self.backend.lenovo_items();
        if items.is_empty() {
            return Outcome::Set("no Lenovo apps, services or tasks are running: nothing to pause".into());
        }
        let (mut paused, mut refused) = (Vec::new(), Vec::new());
        for it in items {
            // the note first: if Harvesta dies right after the pause, the next start puts it back
            self.journal.lenovo.push(it.clone());
            if let Err(e) = self.write_journal() {
                self.journal.lenovo.retain(|x| *x != it);
                crate::health::event("lenovo_pause", &format!("skipped: {}: the restore note could not be written ({e})", it.name()));
                refused.push(format!("{} (the restore note could not be written ({e}), so it was not paused)", it.name()));
                continue;
            }
            match self.backend.pause_lenovo(&it) {
                Ok(()) => {
                    self.applied[Feature::PauseLenovo.index()] = true;
                    crate::health::event("dj_mode", &format!("Lenovo: paused {}", it.name()));
                    crate::health::event("lenovo_pause", &format!("paused: {}", it.name()));
                    paused.push(it.name());
                }
                Err(e) => {
                    // it was not paused: nothing to put back
                    self.journal.lenovo.retain(|x| *x != it);
                    self.save_journal();
                    let low = e.to_ascii_lowercase();
                    let why = if low.contains("denied") || low.contains("administrator") || e.contains("(5)") { NEEDS_ADMIN.to_string() } else { e };
                    crate::health::event("dj_mode_skipped", &format!("Lenovo: {} not paused: {why}", it.name()));
                    crate::health::event("lenovo_pause", &format!("skipped: {}: {why}", it.name()));
                    refused.push(format!("{} ({why})", it.name()));
                }
            }
        }
        let mut parts = Vec::new();
        if !paused.is_empty() {
            parts.push(format!("paused until DJ mode ends: {}", paused.join(", ")));
        }
        if !refused.is_empty() {
            parts.push(format!("not paused: {}", refused.join("; ")));
        }
        let text = parts.join(". ");
        match (refused.is_empty(), paused.is_empty()) {
            (true, _) => Outcome::Set(text),
            (false, true) => Outcome::Skipped(text),
            (false, false) => Outcome::Partial(text),
        }
    }

    /// Every noted Lenovo item goes back.
    fn release_lenovo(&mut self) {
        for it in self.journal.lenovo.clone() {
            self.put_back_lenovo(&it, "dj_mode");
        }
        self.applied[Feature::PauseLenovo.index()] = !self.journal.lenovo.is_empty();
        self.save_journal();
    }

    /// One paused item back as it was; its line goes once it is, and stays for the next start if Windows refused.
    fn put_back_lenovo(&mut self, it: &LenovoItem, kind: &str) {
        match self.backend.resume_lenovo(it) {
            Ok(()) => {
                self.journal.lenovo.retain(|x| x != it);
                crate::health::event(kind, &format!("Lenovo: put back {}", it.name()));
                crate::health::event("lenovo_pause", &format!("restored: {}", it.name()));
            }
            Err(e) => {
                crate::health::event("dj_mode_failed", &format!("Lenovo: putting back {} failed: {e}; it stays on the note for the next start", it.name()));
                crate::health::event("lenovo_pause", &format!("restore failed: {}: {e}; kept on the note", it.name()));
            }
        }
    }

    fn apply_toasts(&mut self) -> Outcome {
        let f = Feature::Notifications;
        if self.journal.toasts.is_some() {
            return Outcome::Skipped("a value from an earlier run could not be put back yet (it is retried at the next start), so it is not changed again".into());
        }
        let old = match self.backend.read_toasts() {
            Ok(v) => v,
            Err(e) => return Outcome::Skipped(format!("the setting could not be read: {e}")),
        };
        if old == Some(0) {
            return Outcome::Set("they already were off (nothing changed, nothing to put back)".into());
        }
        self.journal.toasts = Some(old);
        if let Err(e) = self.write_journal() {
            self.journal.toasts = None;
            return Outcome::Skipped(format!("the restore note could not be written ({e}), so nothing was changed"));
        }
        match self.backend.write_toasts(Some(0)) {
            Ok(()) => {
                self.applied[f.index()] = true;
                Outcome::Set(format!("notification banners off (was {})", old.map_or("not set".to_string(), |v| v.to_string())))
            }
            Err(e) => {
                if self.backend.read_toasts() == Ok(old) {
                    self.journal.toasts = None;
                } else {
                    self.applied[f.index()] = true;
                }
                self.save_journal();
                Outcome::Skipped(format!("Windows refused the change: {e}"))
            }
        }
    }

    fn put_back_toasts(&mut self, kind: &str) {
        let f = Feature::Notifications;
        let Some(old) = self.journal.toasts else {
            self.applied[f.index()] = false;
            return;
        };
        let wrote = self.backend.write_toasts(old).and_then(|()| match self.backend.read_toasts() {
            Ok(got) if got == old => Ok(()),
            Ok(got) => Err(format!("it did not stick: read back {got:?}, wanted {old:?}")),
            Err(e) => Err(format!("it could not be read back to check: {e}")),
        });
        match wrote {
            Ok(()) => {
                self.journal.toasts = None;
                self.applied[f.index()] = false;
                crate::health::event(kind, &format!("Notifications: put back ({})", old.map_or("the value was not there: deleted".to_string(), |v| format!("{v}"))));
            }
            Err(e) => crate::health::event("dj_mode_failed", &format!("Notifications: putting the old value back failed: {e}; it stays on the note for the next start")),
        }
    }

    fn write_journal(&mut self) -> std::io::Result<()> {
        self.owns_note = true;
        self.journal.computer = Some(crate::power::computer_name());
        self.journal.written = Some(crate::power::now_secs());
        crate::safe_write::write_atomic(&self.journal_path, self.journal.text().as_bytes(), false)
    }

    /// The note as it stands: deleted when nothing is left to put back.
    fn save_journal(&mut self) {
        if !self.owns_note {
            return;
        }
        if self.journal.is_empty() {
            if self.journal_path.exists() {
                let _ = std::fs::remove_file(&self.journal_path);
            }
        } else if let Err(e) = self.write_journal() {
            crate::health::event("dj_mode_failed", &format!("the note {} could not be written: {e}", self.journal_path.display()));
        }
    }
}

impl<B: Backend> Drop for DjMode<B> {
    fn drop(&mut self) {
        self.stop();
    }
}

// ---- the real backend ----

/// Windows itself.
pub struct Real;

#[cfg(windows)]
mod win {
    #[repr(C)]
    #[derive(Default)]
    pub struct PowerStatus {
        pub ac_line: u8,
        pub battery_flag: u8,
        pub percent: u8,
        pub saver: u8,
        pub life: u32,
        pub full_life: u32,
    }
    #[link(name = "ntdll")]
    unsafe extern "system" {
        pub fn NtSuspendProcess(process: isize) -> i32;
        pub fn NtResumeProcess(process: isize) -> i32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        pub fn SetThreadExecutionState(flags: u32) -> u32;
        pub fn GetCurrentProcess() -> isize;
        pub fn GetCurrentProcessId() -> u32;
        pub fn GetPriorityClass(process: isize) -> u32;
        pub fn SetPriorityClass(process: isize, class: u32) -> i32;
        pub fn GetSystemPowerStatus(status: *mut PowerStatus) -> i32;
        pub fn OpenProcess(access: u32, inherit: i32, pid: u32) -> isize;
        pub fn QueryFullProcessImageNameW(process: isize, flags: u32, name: *mut u16, size: *mut u32) -> i32;
        pub fn CloseHandle(h: isize) -> i32;
        pub fn GetProcessTimes(process: isize, creation: *mut u64, exit: *mut u64, kernel: *mut u64, user: *mut u64) -> i32;
        pub fn GetLastError() -> u32;
    }
    #[link(name = "user32")]
    unsafe extern "system" {
        pub fn EnumWindows(cb: unsafe extern "system" fn(isize, isize) -> i32, lparam: isize) -> i32;
        pub fn IsWindowVisible(hwnd: *mut core::ffi::c_void) -> i32;
        pub fn GetWindow(hwnd: isize, cmd: u32) -> isize;
        pub fn GetWindowLongW(hwnd: isize, index: i32) -> i32;
        pub fn GetWindowTextW(hwnd: isize, text: *mut u16, max: i32) -> i32;
        pub fn GetWindowThreadProcessId(hwnd: isize, pid: *mut u32) -> u32;
        pub fn PostMessageW(hwnd: *mut core::ffi::c_void, msg: u32, w: usize, l: isize) -> i32;
    }
    #[link(name = "advapi32")]
    unsafe extern "system" {
        pub fn RegOpenKeyExW(key: isize, sub: *const u16, options: u32, sam: u32, out: *mut isize) -> i32;
        pub fn RegQueryValueExW(key: isize, name: *const u16, reserved: *mut u32, kind: *mut u32, data: *mut u8, size: *mut u32) -> i32;
        pub fn RegSetValueExW(key: isize, name: *const u16, reserved: u32, kind: u32, data: *const u8, size: u32) -> i32;
        pub fn RegDeleteValueW(key: isize, name: *const u16) -> i32;
        pub fn RegCloseKey(key: isize) -> i32;
    }
    pub const ES_CONTINUOUS: u32 = 0x8000_0000;
    pub const ES_SYSTEM_REQUIRED: u32 = 0x1;
    pub const ES_DISPLAY_REQUIRED: u32 = 0x2;
    pub const HKEY_CURRENT_USER: isize = 0x8000_0001u32 as i32 as isize;
    pub const KEY_QUERY_VALUE: u32 = 0x1;
    pub const KEY_SET_VALUE: u32 = 0x2;
    pub const REG_DWORD: u32 = 4;
    pub const ERROR_FILE_NOT_FOUND: i32 = 2;
    pub const GW_OWNER: u32 = 4;
    pub const GWL_EXSTYLE: i32 = -20;
    pub const WS_EX_TOOLWINDOW: i32 = 0x80;
    pub const WM_CLOSE: u32 = 0x10;
    pub const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;

    pub fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }
}

#[cfg(windows)]
const TOASTS_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Notifications\Settings";
#[cfg(windows)]
const TOASTS_VALUE: &str = "NOC_GLOBAL_SETTING_TOASTS_ENABLED";

#[cfg(windows)]
impl Real {
    /// The notifications key of this user, opened with `sam`; closed by the caller's closure.
    fn with_toasts_key<T>(sam: u32, f: impl FnOnce(isize, &[u16]) -> Result<T, String>) -> Result<T, String> {
        let key = win::wide(TOASTS_KEY);
        let name = win::wide(TOASTS_VALUE);
        let mut h = 0isize;
        // SAFETY: NUL-terminated names, a local for the handle, closed once below
        let r = unsafe { win::RegOpenKeyExW(win::HKEY_CURRENT_USER, key.as_ptr(), 0, sam, &mut h) };
        if r != 0 {
            return Err(format!("HKCU\\{TOASTS_KEY} could not be opened (error {r})"));
        }
        let out = f(h, &name);
        // SAFETY: the handle RegOpenKeyExW gave
        unsafe { win::RegCloseKey(h) };
        out
    }

    fn guid(s: &str) -> Result<crate::power::win::Guid, String> {
        crate::power::win::Guid::parse(s).ok_or_else(|| format!("not a GUID: {s}"))
    }
}

/// Runs one PowerShell command line without a window; Ok(its output) or Err(what it said).
#[cfg(windows)]
fn lenovo_ps(script: &str) -> Result<String, String> {
    use std::os::windows::process::CommandExt;
    let out = std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", script])
        .creation_flags(0x0800_0000)
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        Err(if err.is_empty() { String::from_utf8_lossy(&out.stdout).trim().to_string() } else { err })
    }
}

#[cfg(windows)]
fn ps_quote(s: &str) -> String {
    s.replace('\'', "''")
}

/// A task id is its full path: `\Lenovo\Folder\Name` -> (`\Lenovo\Folder\`, `Name`).
#[cfg(windows)]
fn split_task(id: &str) -> (String, String) {
    match id.rfind('\\') {
        Some(i) => (id[..=i].to_string(), id[i + 1..].to_string()),
        None => ("\\".to_string(), id.to_string()),
    }
}

/// Suspend (`pause`) or resume the process `pid:start time:name`: only if it is still the same process (the same start
/// time); one that has ended counts as put back.
#[cfg(windows)]
fn lenovo_process(id: &str, pause: bool) -> Result<(), String> {
    let mut it = id.split(':');
    let (pid, start) = (it.next().and_then(|x| x.parse::<u32>().ok()), it.next().and_then(|x| x.parse::<u64>().ok()));
    let (Some(pid), Some(start)) = (pid, start) else { return Err(format!("not a process id: {id}")) };
    // SAFETY: a handle opened for suspend/resume and the query of the start time, closed again
    unsafe {
        let h = win::OpenProcess(0x0800 | 0x1000, 0, pid);
        if h == 0 {
            return if pause { Err(format!("OpenProcess error {}", win::GetLastError())) } else { Ok(()) };
        }
        let (mut c, mut e, mut k, mut u) = (0u64, 0u64, 0u64, 0u64);
        let same = win::GetProcessTimes(h, &mut c, &mut e, &mut k, &mut u) != 0 && c == start;
        let r = if !same {
            // another process has this id now (or it cannot be told): never touched
            if pause { Err("not the same process any more".to_string()) } else { Ok(()) }
        } else {
            let st = if pause { win::NtSuspendProcess(h) } else { win::NtResumeProcess(h) };
            if st >= 0 { Ok(()) } else { Err(format!("status {st:#x}")) }
        };
        win::CloseHandle(h);
        r
    }
}

#[cfg(windows)]
impl Backend for Real {
    fn keep_awake(&mut self, on: bool) -> Result<(), String> {
        let flags = if on { win::ES_CONTINUOUS | win::ES_SYSTEM_REQUIRED | win::ES_DISPLAY_REQUIRED } else { win::ES_CONTINUOUS };
        // SAFETY: a plain call; the request belongs to this (the user interface's) thread
        let r = unsafe { win::SetThreadExecutionState(flags) };
        if r == 0 { Err("SetThreadExecutionState failed".into()) } else { Ok(()) }
    }

    fn priority(&mut self) -> Result<u32, String> {
        // SAFETY: the pseudo handle of this process
        let c = unsafe { win::GetPriorityClass(win::GetCurrentProcess()) };
        if c == 0 { Err(format!("GetPriorityClass error {}", unsafe { win::GetLastError() })) } else { Ok(c) }
    }

    fn set_priority(&mut self, class: u32) -> Result<(), String> {
        // SAFETY: the pseudo handle of this process
        let ok = unsafe { win::SetPriorityClass(win::GetCurrentProcess(), class) };
        if ok == 0 { Err(format!("SetPriorityClass error {}", unsafe { win::GetLastError() })) } else { Ok(()) }
    }

    fn active_scheme(&mut self) -> Result<String, String> {
        crate::power::Backend::active(&mut crate::power::Real)
    }

    fn read_power(&mut self, scheme: &str, sub: &str, setting: &str) -> Result<(u32, u32), String> {
        let (g, s, k) = (Self::guid(scheme)?, Self::guid(sub)?, Self::guid(setting)?);
        let (mut ac, mut dc) = (0u32, 0u32);
        // SAFETY: valid GUIDs that live through the calls, and locals for the values
        let (ra, rd) = unsafe {
            (
                crate::power::win::PowerReadACValueIndex(std::ptr::null_mut(), &g, &s, &k, &mut ac),
                crate::power::win::PowerReadDCValueIndex(std::ptr::null_mut(), &g, &s, &k, &mut dc),
            )
        };
        if ra != 0 || rd != 0 {
            return Err(format!("PowerRead*ValueIndex error {ra}/{rd}"));
        }
        Ok((ac, dc))
    }

    fn write_power(&mut self, scheme: &str, sub: &str, setting: &str, ac: u32, dc: u32) -> Result<(), String> {
        let (g, s, k) = (Self::guid(scheme)?, Self::guid(sub)?, Self::guid(setting)?);
        let before = self.read_power(scheme, sub, setting)?;
        // SAFETY: valid GUIDs that live through the calls
        let ra = unsafe { crate::power::win::PowerWriteACValueIndex(std::ptr::null_mut(), &g, &s, &k, ac) };
        if ra != 0 {
            return Err(format!("PowerWriteACValueIndex error {ra}"));
        }
        // SAFETY: as above
        let rd = unsafe { crate::power::win::PowerWriteDCValueIndex(std::ptr::null_mut(), &g, &s, &k, dc) };
        if rd != 0 {
            // the AC value goes back, so a refused write leaves the plan as it was
            // SAFETY: as above
            unsafe { crate::power::win::PowerWriteACValueIndex(std::ptr::null_mut(), &g, &s, &k, before.0) };
            return Err(format!("PowerWriteDCValueIndex error {rd}"));
        }
        // a change to the active plan takes effect when the plan is made active again
        if self.active_scheme().as_deref() == Ok(scheme) {
            // SAFETY: a valid GUID
            let r = unsafe { crate::power::win::PowerSetActiveScheme(std::ptr::null_mut(), &g) };
            if r != 0 {
                return Err(format!("written, but PowerSetActiveScheme error {r}"));
            }
        }
        Ok(())
    }

    fn read_toasts(&mut self) -> Result<Option<u32>, String> {
        Self::with_toasts_key(win::KEY_QUERY_VALUE, |h, name| {
            let (mut kind, mut v, mut size) = (0u32, 0u32, 4u32);
            // SAFETY: a 4-byte buffer with its size
            let r = unsafe { win::RegQueryValueExW(h, name.as_ptr(), std::ptr::null_mut(), &mut kind, (&mut v as *mut u32).cast(), &mut size) };
            match r {
                0 if kind == win::REG_DWORD && size == 4 => Ok(Some(v)),
                0 => Err(format!("{TOASTS_VALUE} is not a DWORD (type {kind})")),
                win::ERROR_FILE_NOT_FOUND => Ok(None),
                r => Err(format!("RegQueryValueExW error {r}")),
            }
        })
    }

    fn write_toasts(&mut self, v: Option<u32>) -> Result<(), String> {
        Self::with_toasts_key(win::KEY_SET_VALUE, |h, name| {
            // SAFETY: the DWORD and its size; a NUL-terminated value name
            let r = unsafe {
                match v {
                    Some(v) => win::RegSetValueExW(h, name.as_ptr(), 0, win::REG_DWORD, (&v as *const u32).cast(), 4),
                    None => match win::RegDeleteValueW(h, name.as_ptr()) {
                        win::ERROR_FILE_NOT_FOUND => 0,
                        r => r,
                    },
                }
            };
            if r == 0 { Ok(()) } else { Err(format!("registry write error {r}")) }
        })
    }

    fn on_battery(&mut self) -> Option<bool> {
        let mut s = win::PowerStatus::default();
        // SAFETY: a local struct of the documented layout
        if unsafe { win::GetSystemPowerStatus(&mut s) } == 0 {
            return None;
        }
        match s.ac_line {
            0 => Some(true),
            1 => Some(false),
            _ => None,
        }
    }

    fn windows(&mut self) -> Vec<AppWindow> {
        unsafe extern "system" fn each(hwnd: isize, l: isize) -> i32 {
            // SAFETY: `l` is the Vec handed to EnumWindows below, alive for the whole call
            unsafe { (*(l as *mut Vec<isize>)).push(hwnd) };
            1
        }
        let mut all: Vec<isize> = Vec::new();
        // SAFETY: the callback only pushes into `all`
        unsafe { win::EnumWindows(each, (&mut all as *mut Vec<isize>) as isize) };
        let mut out = Vec::new();
        for h in all {
            // SAFETY: plain reads of a window handle Windows gave (a closed window just fails)
            unsafe {
                if win::IsWindowVisible(h as *mut core::ffi::c_void) == 0 || win::GetWindow(h, win::GW_OWNER) != 0 || win::GetWindowLongW(h, win::GWL_EXSTYLE) & win::WS_EX_TOOLWINDOW != 0 {
                    continue;
                }
                let mut buf = [0u16; 256];
                let n = win::GetWindowTextW(h, buf.as_mut_ptr(), buf.len() as i32);
                if n <= 0 {
                    continue;
                }
                let title = String::from_utf16_lossy(&buf[..n as usize]);
                let mut pid = 0u32;
                win::GetWindowThreadProcessId(h, &mut pid);
                let mut exe = String::new();
                let p = win::OpenProcess(win::PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
                if p != 0 {
                    let mut name = [0u16; 1024];
                    let mut size = name.len() as u32;
                    if win::QueryFullProcessImageNameW(p, 0, name.as_mut_ptr(), &mut size) != 0 {
                        exe = String::from_utf16_lossy(&name[..size as usize]);
                    }
                    win::CloseHandle(p);
                }
                out.push(AppWindow { hwnd: h, pid, exe, title });
            }
        }
        out
    }

    fn close_window(&mut self, hwnd: isize) -> Result<(), String> {
        // SAFETY: a polite close request; the app decides (and asks about unsaved work)
        let ok = unsafe { win::PostMessageW(hwnd as *mut core::ffi::c_void, win::WM_CLOSE, 0, 0) };
        if ok == 0 { Err(format!("PostMessageW error {}", unsafe { win::GetLastError() })) } else { Ok(()) }
    }

    fn own_pid(&self) -> u32 {
        // SAFETY: a plain call
        unsafe { win::GetCurrentProcessId() }
    }

    fn windir(&self) -> String {
        std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".into())
    }

    fn is_lenovo(&mut self) -> bool {
        static LENOVO: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *LENOVO.get_or_init(|| {
            lenovo_ps("(Get-CimInstance Win32_ComputerSystem).Manufacturer").is_ok_and(|m| m.to_ascii_lowercase().contains("lenovo"))
        })
    }

    fn lenovo_items(&mut self) -> Vec<LenovoItem> {
        // services that are running, tasks that are enabled, apps (processes) whose program is under a Lenovo folder; never this process
        let script = format!(
            "Get-Service | Where-Object {{ $_.Status -eq 'Running' -and ($_.Name -match 'Lenovo' -or $_.DisplayName -match 'Lenovo') }} | ForEach-Object {{ 'S|' + $_.Name }};\
             Get-ScheduledTask | Where-Object {{ $_.TaskPath -match 'Lenovo' -and $_.State -ne 'Disabled' }} | ForEach-Object {{ 'T|' + $_.TaskPath + $_.TaskName }};\
             Get-Process | Where-Object {{ $_.Path -match 'Lenovo' -and $_.Id -ne {} }} | ForEach-Object {{ 'P|' + $_.Id + ':' + $_.StartTime.ToFileTimeUtc() + ':' + $_.ProcessName }}",
            self.own_pid()
        );
        let Ok(out) = lenovo_ps(&script) else { return Vec::new() };
        out.lines()
            .filter_map(|l| {
                let (k, id) = l.trim().split_once('|')?;
                let kind = match k {
                    "S" => LenovoKind::Service,
                    "T" => LenovoKind::Task,
                    "P" => LenovoKind::Process,
                    _ => return None,
                };
                (!id.is_empty()).then(|| LenovoItem { kind, id: id.to_string() })
            })
            .collect()
    }

    fn pause_lenovo(&mut self, it: &LenovoItem) -> Result<(), String> {
        match it.kind {
            LenovoKind::Service => lenovo_ps(&format!("Stop-Service -Name '{}' -ErrorAction Stop", ps_quote(&it.id))).map(|_| ()),
            LenovoKind::Task => {
                let (path, name) = split_task(&it.id);
                lenovo_ps(&format!("Disable-ScheduledTask -TaskPath '{}' -TaskName '{}' -ErrorAction Stop | Out-Null", ps_quote(&path), ps_quote(&name))).map(|_| ())
            }
            LenovoKind::Process => lenovo_process(&it.id, true),
        }
    }

    fn resume_lenovo(&mut self, it: &LenovoItem) -> Result<(), String> {
        match it.kind {
            LenovoKind::Service => lenovo_ps(&format!("Start-Service -Name '{}' -ErrorAction Stop", ps_quote(&it.id))).map(|_| ()),
            LenovoKind::Task => {
                let (path, name) = split_task(&it.id);
                lenovo_ps(&format!("Enable-ScheduledTask -TaskPath '{}' -TaskName '{}' -ErrorAction Stop | Out-Null", ps_quote(&path), ps_quote(&name))).map(|_| ())
            }
            LenovoKind::Process => lenovo_process(&it.id, false),
        }
    }
}

#[cfg(not(windows))]
impl Backend for Real {
    fn keep_awake(&mut self, _: bool) -> Result<(), String> {
        Err("not on this system".into())
    }
    fn priority(&mut self) -> Result<u32, String> {
        Err("not on this system".into())
    }
    fn set_priority(&mut self, _: u32) -> Result<(), String> {
        Err("not on this system".into())
    }
    fn active_scheme(&mut self) -> Result<String, String> {
        Err("no power plans on this system".into())
    }
    fn read_power(&mut self, _: &str, _: &str, _: &str) -> Result<(u32, u32), String> {
        Err("no power plans on this system".into())
    }
    fn write_power(&mut self, _: &str, _: &str, _: &str, _: u32, _: u32) -> Result<(), String> {
        Err("no power plans on this system".into())
    }
    fn read_toasts(&mut self) -> Result<Option<u32>, String> {
        Err("not on this system".into())
    }
    fn write_toasts(&mut self, _: Option<u32>) -> Result<(), String> {
        Err("not on this system".into())
    }
    fn on_battery(&mut self) -> Option<bool> {
        None
    }
    fn windows(&mut self) -> Vec<AppWindow> {
        Vec::new()
    }
    fn close_window(&mut self, _: isize) -> Result<(), String> {
        Err("not on this system".into())
    }
    fn own_pid(&self) -> u32 {
        std::process::id()
    }
    fn windir(&self) -> String {
        String::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::rc::Rc;

    const USER: &str = "11111111-2222-3333-4444-555555555555";
    const DJ: &str = "d9bcda6e-0000-4000-8000-000000000001";

    struct World {
        awake: bool,
        priority: u32,
        active: String,
        /// (scheme, setting) -> (ac, dc)
        power: HashMap<(String, String), (u32, u32)>,
        toasts: Option<u32>,
        battery: Option<bool>,
        wins: Vec<AppWindow>,
        closed: Vec<isize>,
        /// writes of power settings are refused (no admin rights)
        deny_power: bool,
        /// writes of these settings are refused
        deny_settings: Vec<&'static str>,
        deny_restore: bool,
        /// HV-198: Windows says yes to a write and keeps the old value.
        lie: bool,
        writes: usize,
        /// HV-125: a stand-in Lenovo laptop: is it one, and its things with what state they are in
        lenovo: bool,
        lenovo_things: Vec<(LenovoItem, bool)>,
        /// pausing these kinds is refused (no administrator rights)
        deny_lenovo: Vec<LenovoKind>,
    }
    /// A plan as a laptop has it: every value away from its target (Balanced-like).
    fn plan_values() -> Vec<(&'static str, (u32, u32))> {
        vec![
            (LID_ACTION, (1, 1)),
            (CPU_MIN, (5, 5)),
            (USB_SUSPEND, (1, 1)),
            (USB3_LPM, (2, 3)),
            (PCIE_ASPM, (1, 2)),
            (CPU_MAX, (100, 80)),
            (CPU_EPP, (33, 50)),
            (DISK_OFF, (1200, 600)),
            (WIRELESS_PS, (0, 2)),
        ]
    }
    impl Default for World {
        fn default() -> Self {
            let mut power = HashMap::new();
            for s in [USER, DJ] {
                for (k, v) in plan_values() {
                    power.insert((s.to_string(), k.to_string()), v);
                }
            }
            World { awake: false, priority: 0x20, active: USER.into(), power, toasts: Some(1), battery: Some(false), wins: Vec::new(), closed: Vec::new(), deny_power: false, deny_settings: Vec::new(), deny_restore: false, lie: false, writes: 0, lenovo: false, lenovo_things: Vec::new(), deny_lenovo: Vec::new() }
        }
    }
    struct Fake(Rc<RefCell<World>>);
    impl Backend for Fake {
        fn keep_awake(&mut self, on: bool) -> Result<(), String> {
            self.0.borrow_mut().awake = on;
            Ok(())
        }
        fn priority(&mut self) -> Result<u32, String> {
            Ok(self.0.borrow().priority)
        }
        fn set_priority(&mut self, c: u32) -> Result<(), String> {
            self.0.borrow_mut().priority = c;
            Ok(())
        }
        fn active_scheme(&mut self) -> Result<String, String> {
            Ok(self.0.borrow().active.clone())
        }
        fn read_power(&mut self, scheme: &str, _: &str, setting: &str) -> Result<(u32, u32), String> {
            self.0.borrow().power.get(&(scheme.to_string(), setting.to_string())).copied().ok_or("error 2 (no such setting)".into())
        }
        fn write_power(&mut self, scheme: &str, _: &str, setting: &str, ac: u32, dc: u32) -> Result<(), String> {
            let mut w = self.0.borrow_mut();
            if w.deny_power || w.deny_restore || w.deny_settings.contains(&setting) {
                return Err("access denied (5)".into());
            }
            if !w.power.contains_key(&(scheme.to_string(), setting.to_string())) {
                return Err("error 2 (no such setting)".into());
            }
            if w.lie {
                return Ok(());
            }
            w.writes += 1;
            w.power.insert((scheme.to_string(), setting.to_string()), (ac, dc));
            Ok(())
        }
        fn read_toasts(&mut self) -> Result<Option<u32>, String> {
            Ok(self.0.borrow().toasts)
        }
        fn write_toasts(&mut self, v: Option<u32>) -> Result<(), String> {
            let mut w = self.0.borrow_mut();
            if w.deny_restore {
                return Err("access denied (5)".into());
            }
            if !w.lie {
                w.toasts = v;
            }
            Ok(())
        }
        fn on_battery(&mut self) -> Option<bool> {
            self.0.borrow().battery
        }
        fn windows(&mut self) -> Vec<AppWindow> {
            self.0.borrow().wins.clone()
        }
        fn close_window(&mut self, hwnd: isize) -> Result<(), String> {
            self.0.borrow_mut().closed.push(hwnd);
            Ok(())
        }
        fn own_pid(&self) -> u32 {
            999
        }
        fn windir(&self) -> String {
            r"C:\Windows".into()
        }
        fn is_lenovo(&mut self) -> bool {
            self.0.borrow().lenovo
        }
        fn lenovo_items(&mut self) -> Vec<LenovoItem> {
            self.0.borrow().lenovo_things.iter().filter(|(_, on)| *on).map(|(it, _)| it.clone()).collect()
        }
        fn pause_lenovo(&mut self, it: &LenovoItem) -> Result<(), String> {
            let mut w = self.0.borrow_mut();
            if w.deny_lenovo.contains(&it.kind) {
                return Err("Access is denied (5)".into());
            }
            for t in w.lenovo_things.iter_mut().filter(|(x, _)| x == it) {
                t.1 = false;
            }
            Ok(())
        }
        fn resume_lenovo(&mut self, it: &LenovoItem) -> Result<(), String> {
            let mut w = self.0.borrow_mut();
            if w.deny_restore {
                return Err("Access is denied (5)".into());
            }
            for t in w.lenovo_things.iter_mut().filter(|(x, _)| x == it) {
                t.1 = true;
            }
            Ok(())
        }
    }

    fn setup(tag: &str) -> (DjMode<Fake>, Rc<RefCell<World>>, PathBuf) {
        let dir = std::env::temp_dir().join(format!("harvesta-djmode-test-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let w = Rc::new(RefCell::new(World::default()));
        let j = dir.join(JOURNAL_FILE);
        (DjMode::new(Fake(w.clone()), j.clone()), w, j)
    }

    fn all_on() -> DjSettings {
        let mut s = DjSettings::default();
        s.preset(&ALL);
        s
    }

    fn only(fs: &[Feature]) -> DjSettings {
        let mut s = DjSettings::default();
        s.preset(fs);
        s
    }

    fn snapshot(w: &World) -> (bool, u32, HashMap<(String, String), (u32, u32)>, Option<u32>) {
        (w.awake, w.priority, w.power.clone(), w.toasts)
    }

    fn val(w: &Rc<RefCell<World>>, scheme: &str, setting: &str) -> (u32, u32) {
        w.borrow().power[&(scheme.to_string(), setting.to_string())]
    }

    fn line(sub: &str, setting: &str, scheme: &str, ac: u32, dc: u32) -> String {
        format!("plan:{sub}/{setting}={scheme},{ac},{dc}")
    }

    #[test]
    fn defaults_are_all_off_and_change_nothing() {
        let d = DjSettings::none();
        assert!(!d.any_on() && !d.idle_close && d.idle_minutes == 60 && d.keep.is_empty());
        let (mut m, w, j) = setup("defaults");
        let before = snapshot(&w.borrow());
        m.apply(&d);
        m.tick(Instant::now());
        assert_eq!(snapshot(&w.borrow()), before);
        assert!(!j.exists());
        assert!(!m.status().on());
        m.stop();
        assert_eq!(snapshot(&w.borrow()), before);
        assert_eq!(w.borrow().writes, 0);
    }

    #[test]
    fn a_soak_s_dj_mode_is_the_preset_without_close_apps_or_the_idle_close() {
        // HV-086/088 --dj-mode: unattended, so nothing that waits for someone or ends the run
        let a = test_preset("aggressive").unwrap();
        for f in AGGRESSIVE.iter().filter(|f| **f != Feature::CloseApps) {
            assert!(a.on(*f), "{f:?}");
        }
        assert!(!a.on(Feature::CloseApps) && !a.idle_close);
        let m = test_preset("mild").unwrap();
        assert!(MILD.iter().all(|f| m.on(*f)) && !m.on(Feature::Airplane));
        assert!(test_preset("max").is_none());
    }

    #[test]
    fn presets_set_exactly_their_ticks() {
        let mut s = DjSettings::default();
        s.set(Feature::HighPriority, true);
        s.idle_close = true;
        s.preset(MILD);
        let on: Vec<Feature> = ALL.into_iter().filter(|f| s.on(*f)).collect();
        assert_eq!(on, vec![Feature::NoSleep, Feature::BestPlan, Feature::UsbPower, Feature::Lid, Feature::Notifications, Feature::Battery]);
        assert!(s.idle_close, "a preset leaves the idle close alone");
        s.preset(AGGRESSIVE);
        let on: Vec<Feature> = ALL.into_iter().filter(|f| s.on(*f)).collect();
        assert_eq!(on.len(), 11);
        for f in [Feature::Airplane, Feature::PauseUpdate, Feature::CloseApps, Feature::CpuMin, Feature::Bluetooth] {
            assert!(s.on(f), "{f:?}");
        }
        assert!(MILD.iter().all(|f| s.on(*f)), "Aggressive is Mild and more");
        assert!(!s.on(Feature::HighPriority), "the extra is in neither preset");
    }

    #[test]
    fn start_then_stop_puts_every_value_back_exactly() {
        let (mut m, w, j) = setup("roundtrip");
        w.borrow_mut().toasts = None; // the value was not there: it must be deleted again
        let before = snapshot(&w.borrow());
        m.apply(&all_on());
        {
            let w = w.borrow();
            assert!(w.awake);
            assert_eq!(w.priority, HIGH_PRIORITY_CLASS);
            assert_eq!(w.toasts, Some(0));
        }
        // every power value of the four power features is at its target, AC and DC, on the
        // active plan only
        for f in POWER_FEATURES {
            for v in power_values(f) {
                let want_dc = if v.ac_only { before.2[&(USER.to_string(), v.setting.to_string())].1 } else { v.value };
                assert_eq!(val(&w, USER, v.setting), (v.value, want_dc), "{}", v.name);
            }
        }
        assert_eq!(val(&w, DJ, USB_SUSPEND), (1, 1), "another plan is not touched");
        let note = std::fs::read_to_string(&j).unwrap();
        assert!(note.contains(&line(SUB_BUTTONS, LID_ACTION, USER, 1, 1)) && note.contains(&line(SUB_PROCESSOR, CPU_MIN, USER, 5, 5)) && note.contains("toasts=absent"), "{note}");
        assert!(note.contains(&line(SUB_USB, USB3_LPM, USER, 2, 3)) && note.contains(&line(SUB_DISK, DISK_OFF, USER, 1200, 600)), "{note}");
        let st = m.status();
        assert_eq!(st.get(Feature::PauseUpdate), Some(&Outcome::Skipped(NEEDS_ADMIN.into())));
        assert_eq!(st.get(Feature::Airplane), Some(&Outcome::Skipped(NOT_YET.into())));
        assert_eq!(st.get(Feature::Bluetooth), Some(&Outcome::Skipped(NOT_YET.into())));
        for f in POWER_FEATURES {
            assert!(matches!(st.get(f), Some(Outcome::Set(_))), "{f:?}: {:?}", st.get(f));
        }
        assert!(matches!(st.get(Feature::CloseApps), Some(Outcome::Skipped(_))), "never without the list confirmed");
        m.stop();
        assert_eq!(snapshot(&w.borrow()), before);
        assert_eq!(w.borrow().toasts, None, "deleted, not left at 0 or 1");
        assert!(!j.exists(), "the note goes once all is back");
        // unticking one feature puts back only that one
        let mut s = only(&[Feature::Lid, Feature::UsbPower, Feature::Notifications]);
        m.apply(&s);
        s.set(Feature::UsbPower, false);
        m.apply(&s);
        assert_eq!(val(&w, USER, USB_SUSPEND), (1, 1));
        assert_eq!(val(&w, USER, USB3_LPM), (2, 3));
        assert_eq!(val(&w, USER, LID_ACTION), (0, 1));
        let note = std::fs::read_to_string(&j).unwrap();
        assert!(!note.contains(USB_SUSPEND) && note.contains(LID_ACTION), "{note}");
        m.stop();
        assert_eq!(snapshot(&w.borrow()), before);
    }

    // ---- HV-237: Lid and USB power saving are on by default, and write the charger side only

    /// The two features a fresh settings value ticks.
    #[test]
    fn hv237_a_fresh_settings_value_ticks_lid_and_usb_only() {
        let d = DjSettings::default();
        for f in ALL {
            assert_eq!(d.on(f), f == Feature::Lid || f == Feature::UsbPower, "{f:?}");
        }
        assert!(d.any_on() && !d.idle_close);
        // the "nothing on" value stop() and the screen use for "before" is its own
        assert!(!DjSettings::none().any_on());
        // the presets are unchanged
        assert!(MILD.contains(&Feature::Lid) && MILD.contains(&Feature::UsbPower) && MILD.len() == 6);
    }

    #[test]
    fn hv237_lid_and_usb_write_the_charger_value_only_and_note_it() {
        let (mut m, w, j) = setup("hv237-ac");
        {
            // a laptop whose battery side differs from its charger side
            let mut wd = w.borrow_mut();
            wd.power.insert((USER.to_string(), LID_ACTION.to_string()), (1, 2));
            wd.power.insert((USER.to_string(), USB_SUSPEND.to_string()), (1, 1));
            wd.power.insert((USER.to_string(), USB3_LPM.to_string()), (2, 3));
        }
        m.apply(&only(&[Feature::Lid, Feature::UsbPower]));
        assert_eq!(val(&w, USER, LID_ACTION), (0, 2), "the charger side is Do nothing, the battery side is as it was");
        assert_eq!(val(&w, USER, USB_SUSPEND), (0, 1));
        assert_eq!(val(&w, USER, USB3_LPM), (0, 3));
        let note = std::fs::read_to_string(&j).unwrap();
        assert!(note.contains(&line(SUB_BUTTONS, LID_ACTION, USER, 1, 2)) && note.contains(&line(SUB_USB, USB3_LPM, USER, 2, 3)), "{note}");
        m.stop();
        assert_eq!(val(&w, USER, LID_ACTION), (1, 2));
        assert_eq!(val(&w, USER, USB_SUSPEND), (1, 1));
        assert_eq!(val(&w, USER, USB3_LPM), (2, 3));
        assert!(!j.exists());
    }

    /// A battery value the person changes while Harvesta runs is never overwritten by the put-back.
    #[test]
    fn hv237_the_put_back_leaves_a_battery_value_changed_meanwhile() {
        let (mut m, w, _j) = setup("hv237-dc");
        m.apply(&only(&[Feature::Lid]));
        w.borrow_mut().power.insert((USER.to_string(), LID_ACTION.to_string()), (0, 3));
        m.stop();
        assert_eq!(val(&w, USER, LID_ACTION), (1, 3), "the charger side goes back, the battery side stays as the person set it");
    }

    #[test]
    fn hv237_a_killed_run_is_put_back_at_the_next_start_from_the_note() {
        let (mut m, w, j) = setup("hv237-kill");
        let before = snapshot(&w.borrow());
        m.apply(&only(&[Feature::Lid, Feature::UsbPower]));
        std::mem::forget(m);
        assert!(j.exists());
        let mut next = DjMode::new(Fake(w.clone()), j.clone());
        next.restore_left_over();
        assert_eq!(snapshot(&w.borrow()), before);
        assert!(!j.exists());
    }

    /// A note written by an earlier build (both sides changed to the target) restores both sides, even though Lid and USB are charger-only now.
    #[test]
    fn hv237_a_note_from_an_earlier_build_restores_both_sides() {
        let (mut m, w, j) = setup("hv237-oldnote");
        std::fs::create_dir_all(j.parent().unwrap()).unwrap();
        {
            let mut wd = w.borrow_mut();
            wd.power.insert((USER.to_string(), LID_ACTION.to_string()), (0, 0));
            wd.power.insert((USER.to_string(), USB_SUSPEND.to_string()), (0, 0));
        }
        let note = format!("# Harvesta PRO DJ power mode: the Windows settings to put back\n{}\n{}\n", line(SUB_BUTTONS, LID_ACTION, USER, 1, 2), line(SUB_USB, USB_SUSPEND, USER, 1, 1));
        std::fs::write(&j, note).unwrap();
        m.restore_left_over();
        assert_eq!(val(&w, USER, LID_ACTION), (1, 2), "both sides are back, as the earlier build noted them");
        assert_eq!(val(&w, USER, USB_SUSPEND), (1, 1));
        assert!(!j.exists());
    }

    /// stop() uses an "everything off" value: with the new defaults it must not apply Lid and USB again at the exit.
    #[test]
    fn hv237_stop_does_not_apply_the_defaults_again() {
        let (mut m, w, j) = setup("hv237-stop");
        let before = snapshot(&w.borrow());
        m.apply(&DjSettings::default());
        assert_eq!(val(&w, USER, LID_ACTION).0, 0);
        m.stop();
        assert_eq!(snapshot(&w.borrow()), before, "everything is back and stop applied nothing");
        assert!(!j.exists());
    }

    // ---- HV-125: pausing Lenovo's things on a Lenovo laptop

    fn svc(n: &str) -> LenovoItem {
        LenovoItem { kind: LenovoKind::Service, id: n.into() }
    }
    fn task(n: &str) -> LenovoItem {
        LenovoItem { kind: LenovoKind::Task, id: n.into() }
    }
    fn app(n: &str) -> LenovoItem {
        LenovoItem { kind: LenovoKind::Process, id: n.into() }
    }
    fn lenovo_laptop(w: &Rc<RefCell<World>>) {
        let mut w = w.borrow_mut();
        w.lenovo = true;
        w.lenovo_things = vec![(svc("LenovoVantageService"), true), (task(r"\Lenovo\Vantage\Update"), true), (app("4242:133:LenovoVantage"), true)];
    }
    fn states(w: &Rc<RefCell<World>>) -> Vec<bool> {
        w.borrow().lenovo_things.iter().map(|(_, on)| *on).collect()
    }
    fn lenovo_only() -> DjSettings {
        only(&[Feature::PauseLenovo])
    }

    #[test]
    fn lenovo_pause_is_off_by_default_and_in_neither_preset() {
        assert!(!DjSettings::default().on(Feature::PauseLenovo));
        assert!(!MILD.contains(&Feature::PauseLenovo) && !AGGRESSIVE.contains(&Feature::PauseLenovo));
        // a Lenovo laptop with the option off: nothing is touched, nothing is noted
        let (mut m, w, j) = setup("lenovo-off");
        lenovo_laptop(&w);
        m.apply(&only(&[Feature::NoSleep, Feature::BestPlan]));
        assert_eq!(states(&w), vec![true, true, true]);
        assert!(!std::fs::read_to_string(&j).unwrap_or_default().contains("lenovo:"));
        m.stop();
        assert_eq!(states(&w), vec![true, true, true]);
    }

    #[test]
    fn nothing_is_touched_on_a_machine_that_is_not_a_lenovo() {
        let (mut m, w, j) = setup("lenovo-not");
        {
            let mut w = w.borrow_mut();
            w.lenovo = false;
            w.lenovo_things = vec![(svc("LenovoVantageService"), true)];
        }
        m.apply(&lenovo_only());
        assert_eq!(states(&w), vec![true]);
        assert!(!j.exists());
        let st = m.status();
        assert!(matches!(st.get(Feature::PauseLenovo), Some(Outcome::Skipped(t)) if t.contains("not a Lenovo")), "{st:?}");
    }

    #[test]
    fn dj_mode_pauses_lenovo_things_and_puts_each_back_when_it_ends() {
        let (mut m, w, j) = setup("lenovo-pause");
        lenovo_laptop(&w);
        crate::health::take_events();
        m.apply(&lenovo_only());
        assert_eq!(states(&w), vec![false, false, false], "all three paused");
        let ev = crate::health::take_events();
        assert_eq!(ev.iter().filter(|(k, t)| k == "lenovo_pause" && t.starts_with("paused: ")).count(), 3, "one line per item: {ev:?}");
        let note = std::fs::read_to_string(&j).unwrap();
        assert!(note.contains("lenovo:service=LenovoVantageService") && note.contains(r"lenovo:task=\Lenovo\Vantage\Update") && note.contains("lenovo:process=4242:133:LenovoVantage"), "{note}");
        let st = m.status();
        assert!(matches!(st.get(Feature::PauseLenovo), Some(Outcome::Set(t)) if t.contains("LenovoVantageService")), "{st:?}");
        m.stop();
        assert_eq!(states(&w), vec![true, true, true], "every one put back as it was");
        assert!(!j.exists(), "the note is gone");
    }

    #[test]
    fn unticking_the_option_puts_lenovo_back_at_once() {
        let (mut m, w, j) = setup("lenovo-untick");
        lenovo_laptop(&w);
        m.apply(&lenovo_only());
        assert_eq!(states(&w), vec![false; 3]);
        m.apply(&DjSettings::none());
        assert_eq!(states(&w), vec![true; 3]);
        assert!(!j.exists());
    }

    #[test]
    fn a_killed_run_resumes_lenovo_at_the_next_start() {
        let (mut m, w, j) = setup("lenovo-crash");
        lenovo_laptop(&w);
        m.apply(&lenovo_only());
        std::mem::forget(m); // a kill or a Windows restart: no stop, no Drop
        assert_eq!(states(&w), vec![false; 3]);
        assert!(j.exists());
        let mut next = DjMode::new(Fake(w.clone()), j.clone());
        crate::health::take_events();
        next.restore_left_over();
        assert_eq!(states(&w), vec![true; 3], "everything resumed");
        assert!(!j.exists());
        let ev = crate::health::take_events();
        assert!(ev.iter().any(|(k, t)| k == "dj_mode_restored" && t.contains("Lenovo: put back")), "{ev:?}");
        assert_eq!(ev.iter().filter(|(k, t)| k == "lenovo_pause" && t.starts_with("restored: ")).count(), 3, "one line per item: {ev:?}");
    }

    #[test]
    fn a_windows_session_end_resumes_lenovo_at_once() {
        let (mut m, w, j) = setup("lenovo-end");
        lenovo_laptop(&w);
        m.apply(&lenovo_only());
        std::mem::forget(m);
        assert!(restore_for_session_end(Fake(w.clone()), j.clone()));
        assert_eq!(states(&w), vec![true; 3]);
        assert!(!j.exists());
    }

    #[test]
    fn what_windows_refuses_is_skipped_and_said_and_dj_mode_goes_on() {
        // services need administrator rights: that item is skipped and listed, the rest is paused
        let (mut m, w, j) = setup("lenovo-admin");
        lenovo_laptop(&w);
        w.borrow_mut().deny_lenovo = vec![LenovoKind::Service];
        m.apply(&only(&[Feature::PauseLenovo, Feature::NoSleep]));
        assert_eq!(states(&w), vec![true, false, false], "the service stays on, the task and the app are paused");
        assert!(w.borrow().awake, "the other features still apply");
        let st = m.status();
        match st.get(Feature::PauseLenovo) {
            Some(Outcome::Partial(t)) => assert!(t.contains("LenovoVantageService") && t.contains(NEEDS_ADMIN), "{t}"),
            o => panic!("{o:?}"),
        }
        // the refused one is not on the note: only what was paused is put back
        let note = std::fs::read_to_string(&j).unwrap();
        assert!(!note.contains("LenovoVantageService"), "{note}");
        m.stop();
        assert_eq!(states(&w), vec![true; 3]);
    }

    #[test]
    fn an_item_that_cannot_be_put_back_stays_on_the_note_for_the_next_start() {
        let (mut m, w, j) = setup("lenovo-stuck");
        lenovo_laptop(&w);
        m.apply(&lenovo_only());
        w.borrow_mut().deny_restore = true;
        m.stop();
        assert_eq!(states(&w), vec![false; 3], "Windows refused");
        assert!(std::fs::read_to_string(&j).unwrap().contains("lenovo:service="), "kept for the next start");
        w.borrow_mut().deny_restore = false;
        let mut next = DjMode::new(Fake(w.clone()), j.clone());
        next.restore_left_over();
        assert_eq!(states(&w), vec![true; 3]);
        assert!(!j.exists());
    }

    #[test]
    fn a_note_with_lenovo_lines_parses_and_unknown_ones_are_ignored() {
        let j = Journal::parse("lenovo:service=A\nlenovo:task=\\Lenovo\\T\nlenovo:process=1:2:x\nlenovo:martian=z\nlenovo:service=\nlenovo:service=A\n");
        assert_eq!(j.lenovo, vec![svc("A"), task("\\Lenovo\\T"), app("1:2:x")]);
        assert_eq!(Journal::parse(&j.text()).lenovo, j.lenovo);
        assert!(!j.is_empty());
    }

    #[test]
    fn a_killed_run_is_put_back_at_the_next_start() {
        let (mut m, w, j) = setup("crash");
        let before = snapshot(&w.borrow());
        m.apply(&all_on());
        std::mem::forget(m); // a kill or a Windows restart: no stop, no Drop
        assert!(j.exists());
        // the request and the priority end with the process by themselves
        {
            let mut w = w.borrow_mut();
            w.awake = false;
            w.priority = 0x20;
        }
        let mut next = DjMode::new(Fake(w.clone()), j.clone());
        crate::health::take_events();
        next.restore_left_over();
        assert_eq!(snapshot(&w.borrow()), before, "every plan value (all nine) and the toasts back");
        assert!(!j.exists());
        let ev = crate::health::take_events();
        assert!(ev.iter().filter(|(k, _)| k == "dj_mode_restored").count() >= 11, "{ev:?}");
        // running it again is harmless
        next.restore_left_over();
        assert_eq!(snapshot(&w.borrow()), before);
    }

    /// HV-198: the note is in the computer-wide folder, whatever the data folder: a run killed on
    /// one data folder (a test run's own `HARVESTA_DATA_DIR`) is found by a start on another.
    #[test]
    fn the_note_is_kept_where_no_data_folder_choice_can_hide_it() {
        let _own = crate::power::test_dirs::own("dj-where");
        let m = crate::power::machine_dir();
        assert_eq!(journal_path(), m.join(JOURNAL_FILE));
        assert_eq!(crate::power::note_path(), m.join(crate::power::NOTE_FILE));
        assert!(!journal_path().starts_with(crate::power::legacy_dir()), "the note must not follow the data folder");
        assert!(journal_path().starts_with(std::env::temp_dir()), "a test never reaches the real computer-wide folder");
        use std::ffi::OsString;
        let o = |s: &str| Some(OsString::from(s));
        assert_eq!(crate::power::machine_dir_from(None, o("C:/L"), o("C:/R"), None), PathBuf::from("C:/L").join("Harvesta"));
        assert_eq!(crate::power::machine_dir_from(None, None, o("C:/R"), None), PathBuf::from("C:/R").join("Harvesta"));
        assert_eq!(crate::power::machine_dir_from(None, o(""), None, o("/h")), PathBuf::from("/h").join("Harvesta"));
        // HARVESTA_NOTE_DIR wins over everything; empty counts as not set
        assert_eq!(crate::power::machine_dir_from(o("D:/iso/run1"), o("C:/L"), o("C:/R"), None), PathBuf::from("D:/iso/run1"));
        assert_eq!(crate::power::machine_dir_from(o(""), o("C:/L"), None, None), PathBuf::from("C:/L").join("Harvesta"));
    }

    /// HV-198 acceptance: DJ power mode changes the values, the process is killed (no stop, no
    /// Drop), the next start finds the note at the standard place and puts every original back;
    /// the same after a normal exit (note gone, nothing left to find); no note means nothing is
    /// done; a note that is not readable is deleted and nothing is set.
    #[test]
    fn a_kill_then_a_start_puts_the_originals_back_from_the_standard_note() {
        let _own = crate::power::test_dirs::own("dj-kill");
        let j = journal_path();
        let _ = std::fs::remove_file(&j);
        let w = Rc::new(RefCell::new(World::default()));
        let before = snapshot(&w.borrow());
        // killed
        let mut m = DjMode::new(Fake(w.clone()), journal_path());
        m.apply(&all_on());
        assert_ne!(snapshot(&w.borrow()), before);
        std::mem::forget(m);
        { let mut w = w.borrow_mut(); w.awake = false; w.priority = 0x20; } // the process's own, gone with it
        assert!(j.exists(), "the note is written before the change");
        crate::health::take_events();
        let mut next = DjMode::new(Fake(w.clone()), journal_path());
        next.restore_left_over();
        assert_eq!(snapshot(&w.borrow()), before, "the original values are back");
        assert!(!j.exists());
        let ev = crate::health::take_events();
        assert!(ev.iter().filter(|(k, _)| k == "dj_mode_restored").count() >= 11, "one line per value: {ev:?}");
        // a normal exit: restored, note removed
        let mut m = DjMode::new(Fake(w.clone()), journal_path());
        m.apply(&all_on());
        m.stop();
        assert_eq!(snapshot(&w.borrow()), before);
        assert!(!j.exists());
        // no note: a start does nothing
        let mut again = DjMode::new(Fake(w.clone()), journal_path());
        again.restore_left_over();
        assert_eq!(snapshot(&w.borrow()), before);
        // a note that cannot be read: deleted, logged, nothing set
        std::fs::create_dir_all(j.parent().unwrap()).unwrap();
        std::fs::write(&j, "garbage without any line\n\x00\x01").unwrap();
        let mut bad = DjMode::new(Fake(w.clone()), journal_path());
        bad.restore_left_over();
        assert_eq!(snapshot(&w.borrow()), before);
        assert!(!j.exists());
    }

    /// HV-198: a note an older version left in the data folder is still put back at the start.
    #[test]
    fn a_note_left_in_the_data_folder_by_an_older_version_is_still_put_back() {
        let _own = crate::power::test_dirs::own("dj-legacy");
        let (legacy, machine) = (legacy_journal_path(), journal_path());
        let _ = std::fs::remove_file(&machine);
        let w = Rc::new(RefCell::new(World::default()));
        let before = snapshot(&w.borrow());
        let mut m = DjMode::new(Fake(w.clone()), legacy.clone());
        m.apply(&all_on());
        std::mem::forget(m);
        { let mut w = w.borrow_mut(); w.awake = false; w.priority = 0x20; } // the process's own, gone with it
        assert!(legacy.exists());
        let mut next = DjMode::new(Fake(w.clone()), journal_path());
        next.restore_left_over();
        assert_eq!(snapshot(&w.borrow()), before);
        assert!(!legacy.exists() && !machine.exists());
        // refused by Windows: the leftovers move to the standard note, where the next start retries
        let mut m = DjMode::new(Fake(w.clone()), legacy.clone());
        m.apply(&all_on());
        std::mem::forget(m);
        { let mut w = w.borrow_mut(); w.awake = false; w.priority = 0x20; } // the process's own, gone with it
        w.borrow_mut().deny_restore = true;
        let mut next = DjMode::new(Fake(w.clone()), journal_path());
        next.restore_left_over();
        assert!(machine.exists() && !legacy.exists(), "kept on the standard note");
        w.borrow_mut().deny_restore = false;
        let mut third = DjMode::new(Fake(w.clone()), journal_path());
        third.restore_left_over();
        assert_eq!(snapshot(&w.borrow()), before);
        assert!(!machine.exists());
    }

    /// HV-198 hardening: a note is applied only when it can be trusted. Each of these is left
    /// unapplied (nothing written to the power API), moved aside, and logged with its reason.
    #[test]
    fn a_note_that_cannot_be_trusted_is_never_applied() {
        let _own = crate::power::test_dirs::own("dj-vet");
        let w = Rc::new(RefCell::new(World::default()));
        let mut m = DjMode::new(Fake(w.clone()), journal_path());
        m.apply(&all_on());
        std::mem::forget(m);
        let good = std::fs::read_to_string(journal_path()).unwrap();
        assert!(good.contains("computer=TESTPC") && good.contains("written="), "{good}");
        let changed = snapshot(&w.borrow());
        let writes0 = w.borrow().writes;
        let dir = journal_path().parent().unwrap().to_path_buf();
        let aside = || std::fs::read_dir(&dir).unwrap().filter_map(|e| e.ok()).filter(|e| e.file_name().to_string_lossy().contains("untrusted")).count();
        let first_plan_line = good.lines().find(|l| l.starts_with("plan:")).unwrap().to_string();
        let cases: Vec<(&str, String, &str)> = vec![
            ("another computer", good.replace("computer=TESTPC", "computer=OTHERPC"), "written on computer OTHERPC"),
            ("an unknown plan", good.replacen(&first_plan_line, &first_plan_line.replacen(USER, "99999999-0000-4000-8000-000000000009", 1), 1), "not on this computer"),
            ("a value out of range", good.replacen(&first_plan_line, &format!("{},4000000000,1", first_plan_line.rsplit_once('=').unwrap().0.to_string() + "=" + first_plan_line.rsplit_once('=').unwrap().1.split(',').next().unwrap()), 1), "out of range"),
            ("a hand-edited line for another setting", format!("{good}plan:{SUB_USB}/00000000-1111-4222-8333-444444444444={USER},1,1\n"), "never changes"),
            ("a note much older, DJ values gone", good.lines().map(|l| if l.starts_with("written=") { "written=1".to_string() } else { l.to_string() }).collect::<Vec<_>>().join("
") + "
", "days old"),
        ];
        for (name, text, why) in cases {
            std::fs::write(journal_path(), &text).unwrap();
            // for the old note the DJ values must not be in force: put the originals back by hand in the fake
            let before = aside();
            if name.starts_with("a note much older") {
                for (k, v) in w.borrow_mut().power.iter_mut() {
                    let _ = k;
                    *v = (1, 1);
                }
            }
            crate::health::take_events();
            let mut next = DjMode::new(Fake(w.clone()), journal_path());
            next.restore_left_over();
            let ev = crate::health::take_events();
            assert!(ev.iter().any(|(k, t)| k == "dj_mode_rejected" && t.contains(why)), "{name}: {ev:?}");
            assert_eq!(w.borrow().writes, writes0, "{name}: something was written");
            assert!(!journal_path().exists() && aside() == before + 1, "{name}: moved aside, not deleted");
            assert!(!ev.iter().any(|(k, _)| k == "dj_mode_restored"), "{name}: applied");
            if !name.starts_with("a note much older") {
                assert_eq!(snapshot(&w.borrow()), changed, "{name}");
            }
        }
    }

    /// HV-198 hardening: an older note (no computer name) is applied only when every check passes,
    /// and the log says so; an old note whose DJ values are still in force is applied.
    #[test]
    fn an_older_note_without_a_name_is_applied_only_when_it_checks_out() {
        let _own = crate::power::test_dirs::own("dj-old");
        let w = Rc::new(RefCell::new(World::default()));
        let before = snapshot(&w.borrow());
        let mut m = DjMode::new(Fake(w.clone()), journal_path());
        m.apply(&all_on());
        std::mem::forget(m);
        { let mut x = w.borrow_mut(); x.awake = false; x.priority = 0x20; }
        let text: String = std::fs::read_to_string(journal_path()).unwrap().lines().filter(|l| !l.starts_with("computer=") && !l.starts_with("written=")).map(|l| format!("{l}\n")).collect();
        std::fs::write(journal_path(), &text).unwrap();
        crate::health::take_events();
        DjMode::new(Fake(w.clone()), journal_path()).restore_left_over();
        let ev = crate::health::take_events();
        assert!(ev.iter().any(|(_, t)| t.contains("has no computer name")), "{ev:?}");
        assert_eq!(snapshot(&w.borrow()), before);
        // a note written long ago while the computer is still on the DJ values: applied
        let mut m = DjMode::new(Fake(w.clone()), journal_path());
        m.apply(&all_on());
        std::mem::forget(m);
        { let mut x = w.borrow_mut(); x.awake = false; x.priority = 0x20; }
        let old = std::fs::read_to_string(journal_path()).unwrap();
        let w0: u64 = old.lines().find_map(|l| l.strip_prefix("written=")).unwrap().parse().unwrap();
        std::fs::write(journal_path(), old.replace(&format!("written={w0}"), "written=1")).unwrap();
        DjMode::new(Fake(w.clone()), journal_path()).restore_left_over();
        assert_eq!(snapshot(&w.borrow()), before, "DJ values still in force: an old note is applied");
        // the sane ranges cover every value DJ power mode writes
        for f in POWER_FEATURES {
            for v in power_values(f) {
                assert!(sane_max(v.setting).is_some_and(|m| v.value <= m), "{}", v.name);
            }
        }
    }

    /// HV-198 hardening: the plan note is applied only on the computer that wrote it.
    #[test]
    fn a_plan_note_from_another_computer_is_not_applied() {
        let _own = crate::power::test_dirs::own("plan-vet");
        std::fs::write(crate::power::note_path(), "previous=11111111-2222-3333-4444-555555555555\ndj=d9bcda6e-0000-4000-8000-000000000001\ncomputer=OTHERPC\n").unwrap();
        crate::health::take_events();
        let mut calls = 0;
        struct Never<'a>(&'a mut i32);
        impl crate::power::Backend for Never<'_> {
            fn active(&mut self) -> Result<String, String> {
                Ok("11111111-2222-3333-4444-555555555555".into())
            }
            fn find(&mut self, _: &str) -> Result<Option<String>, String> {
                Ok(None)
            }
            fn set_active(&mut self, _: &str) -> Result<(), String> {
                *self.0 += 1;
                Ok(())
            }
        }
        crate::power::PowerPlan::new(Never(&mut calls), crate::power::note_path()).restore_left_over();
        assert_eq!(calls, 0, "the plan was switched by a note from another computer");
        assert!(crate::health::take_events().iter().any(|(k, t)| k == "power_plan_failed" && t.contains("OTHERPC")));
        assert!(!crate::power::note_path().exists());
    }

    /// HV-198: a put-back that Windows accepts but that does not stick is a failure, not a success:
    /// the item is named, its line stays on the note, and the next start puts it back.
    #[test]
    fn a_put_back_that_does_not_stick_is_logged_and_kept_on_the_note() {
        let _own = crate::power::test_dirs::own("dj-stick");
        let w = Rc::new(RefCell::new(World::default()));
        let before = snapshot(&w.borrow());
        let mut m = DjMode::new(Fake(w.clone()), journal_path());
        m.apply(&all_on());
        assert_ne!(snapshot(&w.borrow()), before);
        w.borrow_mut().lie = true;
        crate::health::take_events();
        m.stop();
        let ev = crate::health::take_events();
        let failed: Vec<_> = ev.iter().filter(|(k, t)| k == "dj_mode_failed" && t.contains("did not stick")).collect();
        assert!(failed.len() >= 10, "every value that did not stick is named: {ev:?}");
        assert!(failed.iter().any(|(_, t)| t.starts_with("Notifications:")), "the notifications too: {ev:?}");
        assert!(failed.iter().any(|(_, t)| t.contains("lid close")), "{ev:?}");
        assert!(!ev.iter().any(|(k, t)| k == "dj_mode" && t.contains("put back to")), "claimed a put-back that did not happen: {ev:?}");
        assert!(journal_path().exists(), "the note keeps what is not back");
        // Windows tells the truth again: the next start puts everything back
        w.borrow_mut().lie = false;
        w.borrow_mut().awake = false;
        w.borrow_mut().priority = 0x20;
        std::mem::forget(m);
        DjMode::new(Fake(w.clone()), journal_path()).restore_left_over();
        assert_eq!(snapshot(&w.borrow()), before);
        assert!(!journal_path().exists());
    }

    /// HV-198 guard: no test process resolves the real computer-wide note folder.
    #[test]
    fn no_test_resolves_the_real_note_folder() {
        let real = crate::power::machine_dir_from(None, std::env::var_os("LOCALAPPDATA"), std::env::var_os("APPDATA"), std::env::var_os("HOME"));
        for d in [crate::power::machine_dir(), journal_path().parent().unwrap().to_path_buf(), crate::power::note_path().parent().unwrap().to_path_buf()] {
            assert!(real.as_os_str().is_empty() || !d.starts_with(&real), "{} is inside the real folder {}", d.display(), real.display());
        }
    }

    #[test]
    fn a_windows_session_end_puts_everything_back_at_once() {
        // rc.40, item 23 on the Yoga: a critical end (shutdown /r /t 0) with Harvesta minimized;
        // no frame comes, so the message handler itself puts the values back
        let (mut m, w, j) = setup("session-end");
        let before = snapshot(&w.borrow());
        m.apply(&all_on());
        assert_ne!(snapshot(&w.borrow()), before);
        crate::health::take_events();
        assert!(restore_for_session_end(Fake(w.clone()), j.clone()));
        // the power plan's values and the toasts (the keep-awake request and the priority are
        // the process's own and end with it)
        let (now, was) = (snapshot(&w.borrow()), before.clone());
        assert_eq!((now.2, now.3), (was.2, was.3), "every plan value and the toasts back");
        assert!(!j.exists(), "the note is gone");
        let ev = crate::health::take_events();
        assert!(ev.iter().any(|(k, d)| k == "dj_mode_session_end" && d.contains("Windows is ending the session")), "{ev:?}");
        // the app's own close coming after it changes nothing
        m.stop();
        assert_eq!(snapshot(&w.borrow()), before, "and the close puts back the process's own");
        assert!(!j.exists());
        // no note: nothing to do
        assert!(!restore_for_session_end(Fake(w.clone()), j.clone()));
    }

    #[test]
    fn the_first_notes_lid_and_cpu_lines_still_restore() {
        let (mut m, w, j) = setup("oldnote");
        std::fs::create_dir_all(j.parent().unwrap()).unwrap();
        w.borrow_mut().power.insert((USER.to_string(), LID_ACTION.to_string()), (0, 0));
        w.borrow_mut().power.insert((USER.to_string(), CPU_MIN.to_string()), (100, 100));
        // an rc.37 note, as the Yoga's crash test left it
        std::fs::write(&j, format!("# Harvesta DJ power mode: the Windows settings to put back\nlid={USER},1,1\ncpu={USER},5,5\ntoasts=1\n")).unwrap();
        w.borrow_mut().toasts = Some(0);
        m.restore_left_over();
        assert_eq!(val(&w, USER, LID_ACTION), (1, 1));
        assert_eq!(val(&w, USER, CPU_MIN), (5, 5));
        assert_eq!(w.borrow().toasts, Some(1));
        assert!(!j.exists());
    }

    #[test]
    fn a_refused_value_is_skipped_and_the_others_still_set() {
        let (mut m, w, j) = setup("refused-one");
        w.borrow_mut().deny_settings = vec![CPU_EPP];
        let before = snapshot(&w.borrow());
        m.apply(&only(&[Feature::BestPlan]));
        assert_eq!(val(&w, USER, CPU_EPP), (33, 50), "refused: unchanged");
        assert_eq!(val(&w, USER, PCIE_ASPM), (0, 0));
        assert_eq!(val(&w, USER, DISK_OFF), (0, 0));
        assert_eq!(val(&w, USER, CPU_MAX), (100, 100));
        let note = std::fs::read_to_string(&j).unwrap();
        assert!(!note.contains(CPU_EPP), "a refused value is not noted: {note}");
        match m.status().get(Feature::BestPlan) {
            Some(Outcome::Partial(d)) => assert!(d.contains("energy performance preference") && d.contains(NEEDS_ADMIN), "{d}"),
            o => panic!("{o:?}"),
        }
        m.stop();
        assert_eq!(snapshot(&w.borrow()), before);
        assert!(!j.exists());
    }

    #[test]
    fn a_setting_the_laptop_does_not_have_is_skipped() {
        let (mut m, w, j) = setup("missing");
        w.borrow_mut().power.remove(&(USER.to_string(), WIRELESS_PS.to_string()));
        m.apply(&only(&[Feature::BestPlan]));
        match m.status().get(Feature::BestPlan) {
            Some(Outcome::Partial(d)) => assert!(d.contains("wireless adapter") && d.contains("does not have it"), "{d}"),
            o => panic!("{o:?}"),
        }
        assert!(!std::fs::read_to_string(&j).unwrap().contains(WIRELESS_PS));
        // a plan with none of the USB settings: nothing changed, so never "set"
        for k in [USB_SUSPEND, USB3_LPM] {
            w.borrow_mut().power.remove(&(USER.to_string(), k.to_string()));
        }
        m.apply(&only(&[Feature::BestPlan, Feature::UsbPower]));
        assert!(matches!(m.status().get(Feature::UsbPower), Some(Outcome::Skipped(_))), "{:?}", m.status().get(Feature::UsbPower));
        m.stop();
        assert!(!j.exists());
    }

    #[test]
    fn a_feature_that_changed_nothing_is_never_reported_set_because_of_a_refusal() {
        let (mut m, w, j) = setup("admin");
        w.borrow_mut().deny_power = true;
        let before = snapshot(&w.borrow());
        m.apply(&only(&[Feature::Lid, Feature::CpuMin, Feature::UsbPower, Feature::BestPlan]));
        let st = m.status();
        for f in POWER_FEATURES {
            match st.get(f) {
                Some(Outcome::Skipped(why)) => assert!(why.contains(NEEDS_ADMIN), "{why}"),
                o => panic!("{f:?}: {o:?}"),
            }
        }
        assert!(!j.exists(), "nothing changed, so nothing to put back");
        assert_eq!(snapshot(&w.borrow()), before);
        m.stop();
        assert_eq!(snapshot(&w.borrow()), before);
    }

    #[test]
    fn a_refused_restore_stays_on_the_note_and_is_not_overwritten() {
        let (mut m, w, j) = setup("refused-restore");
        let s = only(&[Feature::Lid]);
        m.apply(&s);
        std::mem::forget(m);
        w.borrow_mut().deny_restore = true;
        let mut next = DjMode::new(Fake(w.clone()), j.clone());
        next.restore_left_over();
        assert!(j.exists(), "kept for the next start");
        // the next start applies again: the true old value (1) must not be replaced by our 0
        next.apply(&s);
        assert!(matches!(next.status().get(Feature::Lid), Some(Outcome::Skipped(_))));
        assert!(std::fs::read_to_string(&j).unwrap().contains(&line(SUB_BUTTONS, LID_ACTION, USER, 1, 1)));
        std::mem::forget(next);
        w.borrow_mut().deny_restore = false;
        let mut third = DjMode::new(Fake(w.clone()), j.clone());
        third.restore_left_over();
        assert_eq!(val(&w, USER, LID_ACTION), (1, 1));
        assert!(!j.exists());
    }

    #[test]
    fn a_run_that_did_not_read_the_note_never_deletes_it() {
        let (m, _w, j) = setup("foreign");
        std::fs::create_dir_all(j.parent().unwrap()).unwrap();
        std::fs::write(&j, format!("lid={USER},1,1\n")).unwrap();
        drop(m); // a screenshot run: no restore_left_over, nothing applied
        assert!(j.exists(), "kept for the next real start");
    }

    #[test]
    fn a_bad_note_is_deleted_and_a_half_note_restores_what_it_can() {
        let (mut m, w, j) = setup("badnote");
        std::fs::create_dir_all(j.parent().unwrap()).unwrap();
        std::fs::write(&j, "lid=; rm -rf\ncpu=zz\nplan:x/y=1,2,3\n").unwrap();
        let before = snapshot(&w.borrow());
        m.restore_left_over();
        assert!(!j.exists());
        assert_eq!(snapshot(&w.borrow()), before);
        // a cut-off note: the whole lines are put back, the broken last one is dropped
        std::fs::write(&j, format!("{}\nlid={USER},2,3\n{}", line(SUB_USB, USB_SUSPEND, USER, 1, 0), &line(SUB_DISK, DISK_OFF, USER, 1, 2)[..60])).unwrap();
        m.restore_left_over();
        assert_eq!(val(&w, USER, USB_SUSPEND), (1, 1), "a charger-only value puts back the charger side: the note's battery number is not used while the battery side is not the DJ value");
        assert_eq!(val(&w, USER, LID_ACTION), (2, 1), "the note's battery number (3) is not used for a charger-only value");
        assert_eq!(val(&w, USER, DISK_OFF), (1200, 600));
        assert!(!j.exists());
    }

    #[test]
    fn the_power_values_follow_the_active_plan() {
        let (mut m, w, j) = setup("follow");
        m.apply(&only(&[Feature::Lid, Feature::UsbPower]));
        assert_eq!(val(&w, USER, LID_ACTION), (0, 1));
        assert_eq!(val(&w, USER, USB_SUSPEND), (0, 1));
        w.borrow_mut().active = DJ.into(); // the user (or the HV-044 tick) chose another plan
        m.tick(Instant::now());
        assert_eq!(val(&w, USER, LID_ACTION), (1, 1), "the old plan has its values back");
        assert_eq!(val(&w, USER, USB_SUSPEND), (1, 1));
        assert_eq!(val(&w, DJ, LID_ACTION), (0, 1));
        assert_eq!(val(&w, DJ, USB3_LPM), (0, 3));
        let note = std::fs::read_to_string(&j).unwrap();
        assert!(note.contains(&line(SUB_BUTTONS, LID_ACTION, DJ, 1, 1)) && !note.contains(USER), "{note}");
        m.stop();
        assert_eq!(val(&w, DJ, LID_ACTION), (1, 1));
        assert_eq!(val(&w, DJ, USB3_LPM), (2, 3));
        assert!(!j.exists());
    }

    #[test]
    fn already_set_values_are_left_alone() {
        let (mut m, w, j) = setup("already");
        w.borrow_mut().toasts = Some(0);
        w.borrow_mut().power.insert((USER.to_string(), LID_ACTION.to_string()), (0, 0));
        w.borrow_mut().power.insert((USER.to_string(), USB_SUSPEND.to_string()), (0, 0));
        m.apply(&only(&[Feature::Lid, Feature::Notifications, Feature::UsbPower]));
        let note = std::fs::read_to_string(&j).unwrap();
        assert!(!note.contains(USB_SUSPEND) && !note.contains(LID_ACTION) && note.contains(USB3_LPM), "{note}");
        assert_eq!(w.borrow().writes, 1, "only USB 3 link power management was written");
        match m.status().get(Feature::UsbPower) {
            Some(Outcome::Set(d)) => assert!(d.contains("already so") && d.contains("changed in plan"), "{d}"),
            o => panic!("{o:?}"),
        }
        m.stop();
        assert_eq!(w.borrow().toasts, Some(0));
        assert_eq!(val(&w, USER, USB_SUSPEND), (0, 0));
        assert!(!j.exists());
    }

    #[test]
    fn the_battery_warning_shows_only_when_ticked_and_unplugged() {
        let (mut m, w, _) = setup("battery");
        let t = Instant::now();
        w.borrow_mut().battery = Some(true);
        m.tick(t);
        assert!(!m.on_battery(), "not ticked");
        m.apply(&only(&[Feature::Battery]));
        m.tick(t);
        assert!(m.on_battery());
        w.borrow_mut().battery = Some(false);
        m.tick(t + Duration::from_secs(1));
        assert!(m.on_battery(), "read every 5 s");
        m.tick(t + Duration::from_secs(6));
        assert!(!m.on_battery());
    }

    #[test]
    fn the_idle_close_never_runs_while_playing_or_recording() {
        let t0 = Instant::now();
        let at = |m: u64| t0 + Duration::from_secs(m);
        assert_eq!(idle_decision(false, false, false, t0, at(10_000), 60), Idle::Off);
        assert_eq!(idle_decision(true, true, false, t0, at(10_000), 60), Idle::Off);
        assert_eq!(idle_decision(true, false, true, t0, at(10_000), 60), Idle::Off);
        assert_eq!(idle_decision(true, false, false, t0, at(59 * 60), 60), Idle::Waiting);
        assert_eq!(idle_decision(true, false, false, t0, at(60 * 60), 60), Idle::Countdown(60));
        assert_eq!(idle_decision(true, false, false, t0, at(60 * 60 + 45), 60), Idle::Countdown(15));
        assert_eq!(idle_decision(true, false, false, t0, at(61 * 60), 60), Idle::Close);
        // Cancel (or any input) moves the last input to now: back to waiting
        let cancel = at(60 * 60 + 30);
        assert_eq!(idle_decision(true, false, false, cancel, cancel, 60), Idle::Waiting);
        assert_eq!(idle_decision(true, false, false, cancel, cancel + Duration::from_secs(60 * 60 - 1), 60), Idle::Waiting);
        // other times
        assert_eq!(idle_decision(true, false, false, t0, at(5 * 60), 5), Idle::Countdown(60));
        assert_eq!(idle_decision(true, false, false, t0, at(60), 0), Idle::Countdown(60), "0 minutes reads as 1");
    }

    fn win(hwnd: isize, pid: u32, exe: &str) -> AppWindow {
        AppWindow { hwnd, pid, exe: exe.into(), title: format!("window {hwnd}") }
    }

    #[test]
    fn close_other_apps_never_touches_windows_security_harvesta_or_the_keep_list() {
        let wins = vec![
            win(1, 100, r"C:\Windows\explorer.exe"),
            win(2, 101, r"C:\Program Files\Windows Defender\MsMpEng.exe"),
            win(3, 102, r"C:\Windows\System32\SecurityHealthSystray.exe"),
            win(4, 103, r"C:\Program Files\Google\Chrome\Application\chrome.exe"),
            win(5, 104, r"C:\Users\dj\AppData\Local\Programs\Notepad++\notepad++.exe"),
            win(6, 999, r"C:\Harvesta\Harvesta PRO.exe"),
            win(7, 105, r"D:\Apps\HarvestaPRO.exe"),
            win(8, 106, ""),
            win(9, 107, r"C:\Program Files\OpenSSH\sshd.exe"),
            win(10, 108, r"C:\Program Files\OBS\obs64.exe"),
            win(11, 109, r"C:\WINDOWS\SystemApps\ShellExperienceHost.exe"),
            win(12, 110, r"C:\Program Files\Something\SecurityHealthHost.exe"),
            win(13, 111, r"C:\Program Files\Something\audiodg.exe"),
            win(14, 4, r"C:\Program Files\x\system.exe"),
        ];
        let c = closable(&wins, "Chrome, notepad++.exe", 999, r"C:\Windows");
        let ids: Vec<isize> = c.iter().map(|w| w.hwnd).collect();
        assert_eq!(ids, vec![10], "{c:?}");
        let all = closable(&wins, "", 999, r"C:\Windows");
        let ids: Vec<isize> = all.iter().map(|w| w.hwnd).collect();
        assert_eq!(ids, vec![4, 5, 10]);
        assert_eq!(keep_names(" Chrome ; OBS64.EXE,\n"), vec!["chrome.exe", "obs64.exe"]);
    }

    #[test]
    fn close_other_apps_closes_only_the_confirmed_list_still_there() {
        let (mut m, w, _) = setup("close");
        w.borrow_mut().wins = vec![win(1, 100, r"C:\Windows\explorer.exe"), win(2, 200, r"C:\Apps\a.exe"), win(3, 300, r"C:\Apps\b.exe")];
        m.apply(&only(&[Feature::CloseApps]));
        assert!(w.borrow().closed.is_empty(), "never by itself");
        let list = m.close_candidates("");
        assert_eq!(list.len(), 2);
        // b.exe closed meanwhile and its handle went to another process: not touched
        w.borrow_mut().wins[2].pid = 301;
        assert_eq!(m.close_confirmed(&list, ""), 1);
        assert_eq!(w.borrow().closed, vec![2]);
        assert!(matches!(m.status().get(Feature::CloseApps), Some(Outcome::Set(_))));
    }

    #[test]
    fn the_two_plan_features_write_exactly_their_values() {
        let usb: Vec<(&str, &str, u32)> = power_values(Feature::UsbPower).iter().map(|v| (v.sub, v.setting, v.value)).collect();
        assert_eq!(usb, vec![(SUB_USB, USB_SUSPEND, 0), (SUB_USB, USB3_LPM, 0)]);
        let plan: Vec<(&str, &str, u32)> = power_values(Feature::BestPlan).iter().map(|v| (v.sub, v.setting, v.value)).collect();
        assert_eq!(plan, vec![(SUB_PCIE, PCIE_ASPM, 0), (SUB_PROCESSOR, CPU_MAX, 100), (SUB_PROCESSOR, CPU_EPP, 0), (SUB_DISK, DISK_OFF, 0), (SUB_WIRELESS, WIRELESS_PS, 0)]);
        assert!(!plan.iter().any(|v| v.1 == CPU_MIN), "the minimum processor state is its own feature");
        for g in [SUB_USB, USB_SUSPEND, USB3_LPM, SUB_PCIE, PCIE_ASPM, CPU_MAX, CPU_EPP, SUB_DISK, DISK_OFF, SUB_WIRELESS, WIRELESS_PS] {
            assert!(crate::power::valid_guid(g), "{g}");
        }
    }

    #[test]
    fn settings_lines_round_trip() {
        let mut s = DjSettings::default();
        s.preset(MILD);
        s.set(Feature::HighPriority, true);
        s.idle_close = true;
        s.idle_minutes = 45;
        s.keep = "chrome, obs64.exe".into();
        let mut back = DjSettings::default();
        for (k, v) in s.kv() {
            assert!(k.starts_with("g_dj_"), "{k}");
            back.load_kv(&k, &v);
        }
        assert_eq!(back, s);
        let mut bad = DjSettings::default();
        bad.load_kv("g_dj_idle_min", "x");
        bad.load_kv("g_dj_unknown", "1");
        assert_eq!(bad, DjSettings::default());
    }

    #[test]
    fn journal_text_round_trips() {
        let p = |sub: &str, setting: &str, scheme: &str, ac, dc| PowerOld { sub: sub.into(), setting: setting.into(), scheme: scheme.into(), ac, dc };
        let j = Journal { power: vec![p(SUB_BUTTONS, LID_ACTION, USER, 1, 2), p(SUB_WIRELESS, WIRELESS_PS, DJ, 0, 3)], toasts: Some(None), lenovo: Vec::new(), ..Default::default() };
        assert_eq!(Journal::parse(&j.text()), j);
        let j = Journal { power: vec![p(SUB_PROCESSOR, CPU_MIN, DJ, 5, 100)], toasts: Some(Some(1)), lenovo: Vec::new(), ..Default::default() };
        assert_eq!(Journal::parse(&j.text()), j);
        assert_eq!(Journal::parse(&format!("cpu={DJ},5,100\ntoasts=1\n")), j, "the rc.37 line reads the same");
        assert!(Journal::parse("").is_empty());
    }

    /// The real backend, read only: `cargo test djmode::tests::real -- --ignored`. It changes
    /// nothing (no write, no close, no request).
    #[test]
    #[ignore]
    fn real_backend_reads() {
        let mut r = Real;
        let a = r.active_scheme().expect("active plan");
        println!("active {a}");
        for f in POWER_FEATURES {
            for v in power_values(f) {
                println!("{}: {:?}", v.name, r.read_power(&a, v.sub, v.setting));
            }
        }
        println!("toasts {:?}", r.read_toasts());
        println!("battery {:?}", r.on_battery());
        let w = r.windows();
        let c = closable(&w, "", r.own_pid(), &r.windir());
        println!("{} windows, {} would be offered: {:?}", w.len(), c.len(), c.iter().map(|w| w.exe_name()).collect::<Vec<_>>());
    }
}
