//! HV-044: the DJ power plan while Harvesta plays, and the user's own plan back afterwards.
//!
//! Only the *active* plan changes (no plan's settings are edited, no admin rights): while a stream
//! is open the plan named "DJ USB audio" (USB selective suspend off, USB3 link power management
//! off, PCIe ASPM off, no sleep) is made active; when the stream closes, the program exits, or at
//! the next start after a crash or a power cut, the plan that was active before is made active
//! again. The plan to go back to is written to `power-restore.txt` in the data folder *before* the
//! switch, and the note is deleted after the restore.
//!
//! The apply/restore logic (`PowerPlan`) runs on a `Backend`; the tests use a fake one. The real
//! backend (`Real`, powrprof.dll) is only exercised by an `#[ignore]` test.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// The plan the DJ settings live in (found by name, never by GUID: the GUID differs per computer).
pub const DJ_PLAN_NAME: &str = "DJ USB audio";
/// The note in the data folder.
pub const NOTE_FILE: &str = "power-restore.txt";
/// A stream that is gone for less than this (a lost card being brought back) keeps the DJ plan.
pub const GRACE: Duration = Duration::from_secs(5);

/// The power plans of the computer. Plans are named by GUID text, lower case, no braces.
pub trait Backend {
    fn active(&mut self) -> Result<String, String>;
    /// The GUID of the plan with this friendly name, if there is one.
    fn find(&mut self, name: &str) -> Result<Option<String>, String>;
    fn set_active(&mut self, guid: &str) -> Result<(), String>;
}

/// The note: the plan to go back to, and the DJ plan that was made active.
#[derive(Debug, PartialEq, Eq)]
struct Note {
    previous: String,
    dj: String,
    /// HV-198: the computer that wrote the note (None: an older note, which has no name).
    computer: Option<String>,
}

impl Note {
    fn text(&self) -> String {
        let c = self.computer.as_ref().map_or(String::new(), |c| format!("computer={c}\n"));
        format!("previous={}\ndj={}\n{c}", self.previous, self.dj)
    }
    fn parse(s: &str) -> Option<Note> {
        let get = |k: &str| s.lines().find_map(|l| l.strip_prefix(k).map(|v| v.trim().to_ascii_lowercase())).filter(|v| valid_guid(v));
        let computer = s.lines().find_map(|l| l.strip_prefix("computer=").map(|v| v.trim().to_string())).filter(|v| !v.is_empty());
        Some(Note { previous: get("previous=")?, dj: get("dj=")?, computer })
    }
}

/// `xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx` (hex digits). Anything else is never passed to Windows.
pub(crate) fn valid_guid(s: &str) -> bool {
    s.len() == 36 && s.char_indices().all(|(i, c)| if matches!(i, 8 | 13 | 18 | 23) { c == '-' } else { c.is_ascii_hexdigit() })
}

pub struct PowerPlan<B: Backend> {
    backend: B,
    note_path: PathBuf,
    /// The DJ plan is active because of us.
    applied: Option<Note>,
    /// Since when the stream is not wanted while applied (the grace period).
    idle_since: Option<Instant>,
    /// A once-per-run line was given (no DJ plan / already on it).
    hinted: bool,
}

impl<B: Backend> PowerPlan<B> {
    pub fn new(backend: B, note_path: PathBuf) -> Self {
        PowerPlan { backend, note_path, applied: None, idle_since: None, hinted: false }
    }

    /// At the start: if a note is left (Harvesta was killed, or the power went) and no stream is
    /// open yet, the noted plan is made active again. The note stays when that fails.
    pub fn restore_left_over(&mut self) {
        // HV-198: a note an older version left in the data folder goes back first
        if self.note_path == note_path() {
            let legacy = legacy_note_path();
            if legacy != self.note_path && legacy.exists() {
                let machine = std::mem::replace(&mut self.note_path, legacy);
                self.restore_here();
                self.note_path = machine;
            }
        }
        self.restore_here();
    }

    fn restore_here(&mut self) {
        let Ok(text) = std::fs::read_to_string(&self.note_path) else { return };
        match Note::parse(&text) {
            Some(n) => {
                // HV-198: a note is trusted only on the computer that wrote it
                if let Some(c) = n.computer.as_ref().filter(|c| !c.eq_ignore_ascii_case(&computer_name())) {
                    let moved = set_aside(&self.note_path).map_or(String::new(), |p| format!("; moved aside as {}", p.display()));
                    crate::health::event("power_plan_failed", &format!("the note {} was written on computer {c}, this is {}: not applied{moved}", self.note_path.display(), computer_name()));
                    return;
                }
                if n.computer.is_none() {
                    crate::health::event("power_plan", "the note has no computer name (an older version wrote it): applied because its plan numbers are valid; the plan must exist on this computer for the switch to work");
                }
                crate::health::event("power_plan", &format!("a note from an earlier run was found ({}): putting the previous plan back", self.note_path.display()));
                self.put_back(&n, "restored");
            }
            None => {
                crate::health::event("power_plan_failed", "the note power-restore.txt is not readable: deleted, the power plan was left as it is");
                let _ = std::fs::remove_file(&self.note_path);
            }
        }
    }

    /// Called often (every frame). `want`: a stream is open and the setting is on.
    pub fn tick(&mut self, want: bool, now: Instant) {
        if want {
            self.idle_since = None;
            if self.applied.is_none() {
                self.apply();
            }
        } else if self.applied.is_some() {
            let since = *self.idle_since.get_or_insert(now);
            if now.duration_since(since) >= GRACE {
                self.release("off");
            }
        }
    }

    /// The program exits: the plan goes back now, without the grace.
    pub fn shutdown(&mut self) {
        if self.applied.is_some() {
            self.release("off");
        }
    }

    pub fn is_applied(&self) -> bool {
        self.applied.is_some()
    }

    fn apply(&mut self) {
        let active = match self.backend.active() {
            Ok(a) => a,
            Err(e) => return crate::health::event("power_plan_failed", &format!("the active plan could not be read: {e}; nothing changed")),
        };
        let dj = match self.backend.find(DJ_PLAN_NAME) {
            Ok(Some(d)) => d,
            Ok(None) => {
                if !std::mem::replace(&mut self.hinted, true) {
                    crate::health::event(
                        "power_plan_missing",
                        &format!("this optional power plan is not set up (none named \"{DJ_PLAN_NAME}\"), so nothing was changed and the current plan stays: to use it, copy the High performance plan in Control Panel > Power Options, name the copy \"{DJ_PLAN_NAME}\", and set USB selective suspend, USB 3 link power management and PCI Express link state to Off"),
                    );
                }
                return;
            }
            Err(e) => return crate::health::event("power_plan_failed", &format!("the power plans could not be listed: {e}; nothing changed")),
        };
        if active == dj {
            // already on it (the user's own choice): nothing to switch and nothing to put back
            if !std::mem::replace(&mut self.hinted, true) {
                crate::health::event("power_plan", &format!("on: \"{DJ_PLAN_NAME}\" is already the active plan; nothing to change or restore"));
            }
            return;
        }
        let note = Note { previous: active, dj, computer: Some(computer_name()) };
        // the note first: if Harvesta dies right after the switch, the next start can undo it
        if let Err(e) = write_note(&self.note_path, &note) {
            return crate::health::event("power_plan_failed", &format!("the note {} could not be written ({e}): the plan was not switched", self.note_path.display()));
        }
        match self.backend.set_active(&note.dj) {
            Ok(()) => {
                crate::health::event("power_plan", &format!("on: \"{DJ_PLAN_NAME}\" ({}) is active while Harvesta plays; the previous plan ({}) is put back afterwards", note.dj, note.previous));
                self.applied = Some(note);
            }
            Err(e) => {
                let _ = std::fs::remove_file(&self.note_path);
                crate::health::event("power_plan_failed", &format!("switching to \"{DJ_PLAN_NAME}\" failed: {e}; the plan is unchanged"));
            }
        }
    }

    fn release(&mut self, what: &str) {
        self.idle_since = None;
        if let Some(n) = self.applied.take() {
            self.put_back(&n, what);
        }
    }

    /// Make the noted plan active again, unless the user has moved to a plan of their own since
    /// (then that choice stays), and delete the note. The note stays if Windows refused.
    fn put_back(&mut self, n: &Note, what: &str) {
        let kind = if what == "restored" { "power_plan_restored" } else { "power_plan" };
        let active = match self.backend.active() {
            Ok(a) => a,
            Err(e) => return crate::health::event("power_plan_failed", &format!("the active plan could not be read: {e}; the note stays for the next start")),
        };
        if active != n.dj {
            crate::health::event(kind, &format!("{what}: the active plan ({active}) is not the DJ plan any more, so it was left as it is"));
        } else {
            match self.backend.set_active(&n.previous) {
                Ok(()) => crate::health::event(kind, &format!("{what}: the previous plan ({}) is active again", n.previous)),
                Err(e) => return crate::health::event("power_plan_failed", &format!("putting the previous plan ({}) back failed: {e}; the note stays for the next start", n.previous)),
            }
        }
        let _ = std::fs::remove_file(&self.note_path);
    }
}

impl<B: Backend> Drop for PowerPlan<B> {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// Written to a side file and renamed, so a cut leaves the old note or the whole new one.
fn write_note(path: &Path, n: &Note) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, n.text())?;
    std::fs::rename(&tmp, path)
}

/// HV-198: the folder for DJ power mode's restore notes. The Windows power settings belong to the
/// computer, not to one data folder, so the notes live in one fixed place that no data-folder
/// choice (a test run's `HARVESTA_DATA_DIR`, a Root Dir moved, the old name) can hide: a run killed
/// with one data folder is found by the next start with another.
///
/// `HARVESTA_NOTE_DIR` (a folder, set before the program starts) moves the notes somewhere else: every
/// isolated run (a test run on its own data folder, two runs side by side) sets it to a folder of its
/// own, so runs never share a note and never touch the real one.
pub fn machine_dir() -> PathBuf {
    #[cfg(test)]
    {
        let d = test_dirs::get().map_or_else(|| crate::datafolder::base().join("machine"), |d| d.0);
        // a test must never resolve the real folder: stop it here, whatever it was going to do there
        let real = machine_dir_from(None, std::env::var_os("LOCALAPPDATA"), std::env::var_os("APPDATA"), std::env::var_os("HOME"));
        assert!(!d.starts_with(&real) || real.as_os_str().is_empty(), "a test resolved the real computer-wide note folder {}", real.display());
        d
    }
    #[cfg(not(test))]
    {
        machine_dir_from(std::env::var_os(NOTE_DIR_ENV), std::env::var_os("LOCALAPPDATA"), std::env::var_os("APPDATA"), std::env::var_os("HOME"))
    }
}

/// The environment variable that moves the restore notes' folder.
pub const NOTE_DIR_ENV: &str = "HARVESTA_NOTE_DIR";

/// The override if there is one, else `%LOCALAPPDATA%\Harvesta`, else the first of the others that is there.
pub fn machine_dir_from(over: Option<std::ffi::OsString>, local: Option<std::ffi::OsString>, roaming: Option<std::ffi::OsString>, home: Option<std::ffi::OsString>) -> PathBuf {
    if let Some(o) = over.filter(|o| !o.is_empty()) {
        return PathBuf::from(o);
    }
    let base = [local, roaming, home].into_iter().flatten().find(|d| !d.is_empty()).map(PathBuf::from).unwrap_or_default();
    base.join("Harvesta")
}

/// This computer's name: a note is trusted only on the computer that wrote it.
pub fn computer_name() -> String {
    #[cfg(test)]
    if let Some(n) = test_dirs::computer() {
        return n;
    }
    std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).unwrap_or_else(|_| "unknown".into())
}

/// Seconds since 1970 (a note's age).
pub fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// A note that cannot be trusted is moved aside, never applied and never deleted; returns its new name.
pub fn set_aside(path: &Path) -> Option<PathBuf> {
    let stem = path.file_stem()?.to_string_lossy().into_owned();
    let ext = path.extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default();
    let mut to = path.with_file_name(format!("{stem}.untrusted-{}.{ext}", now_secs()));
    let mut n = 1;
    while to.exists() {
        to = path.with_file_name(format!("{stem}.untrusted-{}-{n}.{ext}", now_secs()));
        n += 1;
    }
    std::fs::rename(path, &to).ok().map(|_| to)
}

pub fn note_path() -> PathBuf {
    machine_dir().join(NOTE_FILE)
}

/// Where the note was kept before HV-198 (the data folder): still read at the start.
pub fn legacy_note_path() -> PathBuf {
    legacy_dir().join(NOTE_FILE)
}

/// The data folder the older notes were kept in.
pub fn legacy_dir() -> PathBuf {
    #[cfg(test)]
    {
        test_dirs::get().map_or_else(crate::library::data_dir, |d| d.1)
    }
    #[cfg(not(test))]
    {
        crate::library::data_dir()
    }
}

/// Tests that touch a restore note get a folder pair of their own (the computer-wide folder and the
/// old data folder), for the test's thread only, and give it back when they end: no test shares a
/// note path with another test or process, and none can reach the real `%LOCALAPPDATA%\Harvesta`.
#[cfg(test)]
pub mod test_dirs {
    use std::cell::RefCell;
    use std::path::PathBuf;

    thread_local! {
        static DIRS: RefCell<Option<(PathBuf, PathBuf)>> = const { RefCell::new(None) };
        static NAME: RefCell<Option<String>> = const { RefCell::new(None) };
    }

    pub fn get() -> Option<(PathBuf, PathBuf)> {
        DIRS.with(|d| d.borrow().clone())
    }

    /// The computer name this test thread sees (None: the real one).
    pub fn computer() -> Option<String> {
        NAME.with(|n| n.borrow().clone())
    }

    pub fn set_computer(name: &str) {
        NAME.with(|n| *n.borrow_mut() = Some(name.to_string()));
    }

    pub struct Guard(PathBuf);

    /// `tag` names the test; the folders are in the temp folder, made fresh.
    pub fn own(tag: &str) -> Guard {
        let root = std::env::temp_dir().join(format!("harvesta-notes-test-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (machine, data) = (root.join("machine"), root.join("data"));
        std::fs::create_dir_all(&machine).unwrap();
        std::fs::create_dir_all(&data).unwrap();
        DIRS.with(|d| *d.borrow_mut() = Some((machine, data)));
        set_computer("TESTPC");
        Guard(root)
    }

    impl Drop for Guard {
        fn drop(&mut self) {
            DIRS.with(|d| *d.borrow_mut() = None);
            NAME.with(|n| *n.borrow_mut() = None);
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}

// ---- the real backend: powrprof.dll ----

/// The computer's own power plans.
pub struct Real;

#[cfg(windows)]
pub(crate) mod win {
    #[repr(C)]
    #[derive(Clone, Copy, PartialEq)]
    pub struct Guid {
        pub d1: u32,
        pub d2: u16,
        pub d3: u16,
        pub d4: [u8; 8],
    }
    impl Guid {
        pub fn text(&self) -> String {
            let d = &self.d4;
            format!("{:08x}-{:04x}-{:04x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}", self.d1, self.d2, self.d3, d[0], d[1], d[2], d[3], d[4], d[5], d[6], d[7])
        }
        pub fn parse(s: &str) -> Option<Guid> {
            if !super::valid_guid(s) {
                return None;
            }
            let h = |a: usize, b: usize| u64::from_str_radix(&s[a..b], 16).ok();
            let mut d4 = [0u8; 8];
            d4[0] = h(19, 21)? as u8;
            d4[1] = h(21, 23)? as u8;
            for i in 0..6 {
                d4[2 + i] = h(24 + 2 * i, 26 + 2 * i)? as u8;
            }
            Some(Guid { d1: h(0, 8)? as u32, d2: h(9, 13)? as u16, d3: h(14, 18)? as u16, d4 })
        }
    }
    #[link(name = "powrprof")]
    unsafe extern "system" {
        pub fn PowerGetActiveScheme(root: *mut core::ffi::c_void, active: *mut *mut Guid) -> u32;
        pub fn PowerSetActiveScheme(root: *mut core::ffi::c_void, scheme: *const Guid) -> u32;
        pub fn PowerEnumerate(root: *mut core::ffi::c_void, scheme: *const Guid, sub: *const Guid, flags: u32, index: u32, buf: *mut u8, size: *mut u32) -> u32;
        pub fn PowerReadFriendlyName(root: *mut core::ffi::c_void, scheme: *const Guid, sub: *const Guid, setting: *const Guid, buf: *mut u8, size: *mut u32) -> u32;
        // HV-088 (djmode.rs): one setting of a plan, on the charger (AC) and on battery (DC)
        pub fn PowerReadACValueIndex(root: *mut core::ffi::c_void, scheme: *const Guid, sub: *const Guid, setting: *const Guid, value: *mut u32) -> u32;
        pub fn PowerReadDCValueIndex(root: *mut core::ffi::c_void, scheme: *const Guid, sub: *const Guid, setting: *const Guid, value: *mut u32) -> u32;
        pub fn PowerWriteACValueIndex(root: *mut core::ffi::c_void, scheme: *const Guid, sub: *const Guid, setting: *const Guid, value: u32) -> u32;
        pub fn PowerWriteDCValueIndex(root: *mut core::ffi::c_void, scheme: *const Guid, sub: *const Guid, setting: *const Guid, value: u32) -> u32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        pub fn LocalFree(mem: *mut u8) -> isize;
    }
    pub const ACCESS_SCHEME: u32 = 16;
    pub const NO_MORE_ITEMS: u32 = 259;
}

#[cfg(windows)]
impl Backend for Real {
    fn active(&mut self) -> Result<String, String> {
        let mut p: *mut win::Guid = std::ptr::null_mut();
        // SAFETY: p is a valid out pointer; on success Windows hands back a LocalAlloc block that
        // is read once and freed once.
        unsafe {
            let r = win::PowerGetActiveScheme(std::ptr::null_mut(), &mut p);
            if r != 0 || p.is_null() {
                return Err(format!("PowerGetActiveScheme error {r}"));
            }
            let s = (*p).text();
            win::LocalFree(p.cast::<u8>());
            Ok(s)
        }
    }

    fn find(&mut self, name: &str) -> Result<Option<String>, String> {
        for index in 0..256u32 {
            let mut g = win::Guid { d1: 0, d2: 0, d3: 0, d4: [0; 8] };
            let mut size = std::mem::size_of::<win::Guid>() as u32;
            // SAFETY: the buffer is a GUID and `size` says so.
            let r = unsafe { win::PowerEnumerate(std::ptr::null_mut(), std::ptr::null(), std::ptr::null(), win::ACCESS_SCHEME, index, (&mut g as *mut win::Guid).cast(), &mut size) };
            if r == win::NO_MORE_ITEMS {
                return Ok(None);
            }
            if r != 0 {
                return Err(format!("PowerEnumerate error {r}"));
            }
            // SAFETY: the first call asks for the size, the second fills a buffer of that size.
            let mut bytes = 0u32;
            let friendly = unsafe {
                win::PowerReadFriendlyName(std::ptr::null_mut(), &g, std::ptr::null(), std::ptr::null(), std::ptr::null_mut(), &mut bytes);
                if !(2..=4096).contains(&bytes) {
                    continue;
                }
                let mut buf = vec![0u8; bytes as usize];
                if win::PowerReadFriendlyName(std::ptr::null_mut(), &g, std::ptr::null(), std::ptr::null(), buf.as_mut_ptr(), &mut bytes) != 0 {
                    continue;
                }
                let w: Vec<u16> = buf.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|&c| c != 0).collect();
                String::from_utf16_lossy(&w)
            };
            if friendly.trim().eq_ignore_ascii_case(name) {
                return Ok(Some(g.text()));
            }
        }
        Ok(None)
    }

    fn set_active(&mut self, guid: &str) -> Result<(), String> {
        let g = win::Guid::parse(guid).ok_or_else(|| format!("not a plan GUID: {guid}"))?;
        // SAFETY: g is a valid GUID that lives through the call.
        let r = unsafe { win::PowerSetActiveScheme(std::ptr::null_mut(), &g) };
        if r == 0 { Ok(()) } else { Err(format!("PowerSetActiveScheme error {r}")) }
    }
}

#[cfg(not(windows))]
impl Backend for Real {
    fn active(&mut self) -> Result<String, String> {
        Err("no power plans on this system".into())
    }
    fn find(&mut self, _: &str) -> Result<Option<String>, String> {
        Ok(None)
    }
    fn set_active(&mut self, _: &str) -> Result<(), String> {
        Err("no power plans on this system".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    const BAL: &str = "381b4222-f694-41f0-9685-ff5bb260df2e";
    const DJ: &str = "d9bcda6e-0000-4000-8000-000000000001";
    const USER: &str = "11111111-2222-3333-4444-555555555555";

    #[derive(Default)]
    struct World {
        active: String,
        has_dj: bool,
        fail_set: bool,
        sets: Vec<String>,
    }
    struct Fake(Rc<RefCell<World>>);
    impl Backend for Fake {
        fn active(&mut self) -> Result<String, String> {
            Ok(self.0.borrow().active.clone())
        }
        fn find(&mut self, name: &str) -> Result<Option<String>, String> {
            Ok((name == DJ_PLAN_NAME && self.0.borrow().has_dj).then(|| DJ.to_string()))
        }
        fn set_active(&mut self, g: &str) -> Result<(), String> {
            let mut w = self.0.borrow_mut();
            if w.fail_set {
                return Err("denied".into());
            }
            w.active = g.to_string();
            w.sets.push(g.to_string());
            Ok(())
        }
    }

    fn setup(active: &str, has_dj: bool, tag: &str) -> (PowerPlan<Fake>, Rc<RefCell<World>>, PathBuf) {
        let dir = std::env::temp_dir().join(format!("harvesta-power-test-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let w = Rc::new(RefCell::new(World { active: active.into(), has_dj, ..Default::default() }));
        let note = dir.join(NOTE_FILE);
        (PowerPlan::new(Fake(w.clone()), note.clone()), w, note)
    }

    fn kinds() -> Vec<String> {
        crate::health::take_events().into_iter().map(|(k, d)| format!("{k}: {d}")).collect()
    }

    #[test]
    fn apply_then_restore_after_grace() {
        let (mut p, w, note) = setup(BAL, true, "a");
        let t = Instant::now();
        p.tick(true, t);
        assert_eq!(w.borrow().active, DJ);
        assert!(note.exists(), "the note is written before the switch");
        assert!(std::fs::read_to_string(&note).unwrap().contains(BAL));
        p.tick(true, t + Duration::from_secs(60));
        assert_eq!(w.borrow().sets.len(), 1, "no second switch");
        // a short gap keeps the DJ plan
        p.tick(false, t + Duration::from_secs(61));
        p.tick(false, t + Duration::from_secs(63));
        assert_eq!(w.borrow().active, DJ);
        p.tick(true, t + Duration::from_secs(64));
        p.tick(false, t + Duration::from_secs(65));
        p.tick(false, t + Duration::from_secs(65) + GRACE);
        assert_eq!(w.borrow().active, BAL);
        assert!(!note.exists());
        let k = kinds();
        assert!(k.iter().any(|l| l.starts_with("power_plan: on")), "{k:?}");
        assert!(k.iter().any(|l| l.starts_with("power_plan: off")), "{k:?}");
    }

    #[test]
    fn shutdown_restores_at_once_and_drop_too() {
        let (mut p, w, note) = setup(BAL, true, "b");
        p.tick(true, Instant::now());
        p.shutdown();
        assert_eq!(w.borrow().active, BAL);
        assert!(!note.exists());
        p.tick(true, Instant::now());
        assert_eq!(w.borrow().active, DJ);
        drop(p);
        assert_eq!(w.borrow().active, BAL, "dropping puts the plan back");
    }

    /// HV-198: the plan note is kept computer-wide too, and one an older version left in the data
    /// folder is still put back.
    #[test]
    fn the_plan_note_is_computer_wide_and_an_older_one_is_still_read() {
        let _own = test_dirs::own("plan-note");
        assert_eq!(note_path(), machine_dir().join(NOTE_FILE));
        assert!(!note_path().starts_with(legacy_dir()));
        let _ = std::fs::remove_file(note_path());
        let w = Rc::new(RefCell::new(World { active: USER.into(), has_dj: true, ..Default::default() }));
        let mut p = PowerPlan::new(Fake(w.clone()), legacy_note_path());
        p.tick(true, Instant::now());
        assert_eq!(w.borrow().active, DJ);
        std::mem::forget(p);
        assert!(legacy_note_path().exists());
        let mut next = PowerPlan::new(Fake(w.clone()), note_path());
        next.restore_left_over();
        assert_eq!(w.borrow().active, USER);
        assert!(!legacy_note_path().exists() && !note_path().exists());
    }

    #[test]
    fn crash_is_restored_at_next_start() {
        let (mut p, w, note) = setup(USER, true, "c");
        p.tick(true, Instant::now());
        assert_eq!(w.borrow().active, DJ);
        std::mem::forget(p); // a kill: no Drop, no restore
        let mut next = PowerPlan::new(Fake(w.clone()), note.clone());
        next.restore_left_over();
        assert_eq!(w.borrow().active, USER);
        assert!(!note.exists());
        assert!(kinds().iter().any(|l| l.starts_with("power_plan_restored")));
    }

    #[test]
    fn user_choice_made_meanwhile_is_kept() {
        let (mut p, w, note) = setup(BAL, true, "d");
        p.tick(true, Instant::now());
        w.borrow_mut().active = USER.into();
        p.shutdown();
        assert_eq!(w.borrow().active, USER);
        assert!(!note.exists());
    }

    #[test]
    fn missing_dj_plan_changes_nothing_and_hints_once() {
        let (mut p, w, note) = setup(BAL, false, "e");
        crate::health::take_events();
        let t = Instant::now();
        p.tick(true, t);
        p.tick(true, t + Duration::from_secs(1));
        assert!(w.borrow().sets.is_empty());
        assert!(!note.exists());
        let k = kinds();
        assert_eq!(k.iter().filter(|l| l.starts_with("power_plan_missing")).count(), 1, "{k:?}");
        assert!(!k.iter().any(|l| l.starts_with("power_plan_failed")), "a plan that is not set up is not a failure: {k:?}");
        assert!(k[0].contains("DJ USB audio") && k[0].contains("Control Panel"));
    }

    #[test]
    fn already_on_dj_plan_is_left_alone() {
        let (mut p, w, note) = setup(DJ, true, "f");
        p.tick(true, Instant::now());
        p.shutdown();
        assert!(w.borrow().sets.is_empty());
        assert!(!note.exists());
    }

    #[test]
    fn refused_switch_leaves_no_note_and_refused_restore_keeps_it() {
        let (mut p, w, note) = setup(BAL, true, "g");
        w.borrow_mut().fail_set = true;
        crate::health::take_events();
        p.tick(true, Instant::now());
        assert!(!p.is_applied() && !note.exists());
        assert!(kinds().iter().any(|l| l.starts_with("power_plan_failed")));
        w.borrow_mut().fail_set = false;
        p.tick(true, Instant::now());
        assert!(p.is_applied());
        w.borrow_mut().fail_set = true;
        p.shutdown();
        assert!(note.exists(), "kept for the next start");
        w.borrow_mut().fail_set = false;
        let mut next = PowerPlan::new(Fake(w.clone()), note.clone());
        next.restore_left_over();
        assert_eq!(w.borrow().active, BAL);
        assert!(!note.exists());
    }

    #[test]
    fn bad_note_is_deleted_and_nothing_is_set() {
        let (mut p, w, note) = setup(BAL, true, "h");
        std::fs::create_dir_all(note.parent().unwrap()).unwrap();
        std::fs::write(&note, "previous=; rm -rf\ndj=x").unwrap();
        p.restore_left_over();
        assert!(w.borrow().sets.is_empty());
        assert!(!note.exists());
    }

    #[test]
    fn guid_text_round_trips() {
        assert!(valid_guid(BAL) && !valid_guid("381b4222") && !valid_guid(&BAL.replace('f', "g")));
        #[cfg(windows)]
        assert_eq!(win::Guid::parse(BAL).unwrap().text(), BAL);
    }

    /// The real power plans, read only: run by hand with `cargo test power::tests::real -- --ignored`.
    /// It never switches a plan.
    #[test]
    #[ignore = "hardware: reads live Windows powercfg plans"]
    fn real_backend_reads_plans() {
        let mut r = Real;
        let a = r.active().expect("active plan");
        assert!(valid_guid(&a), "{a}");
        println!("active {a}; DJ plan {:?}", r.find(DJ_PLAN_NAME));
    }
}
