//! HV-086: which graphics backend draws the window. On Windows wgpu tries Vulkan first, and the
//! Intel UHD 620's Vulkan driver (igvk64.dll 31.0.101.2140, the X1 Yoga) crashed Harvesta before
//! its first frame. So DirectX 12 comes first; a backend that never reached the first frame is not
//! used again: the next start takes the next one in the list and says so on screen (the user's
//! OK, 2026-11-12: "Yes, retry by itself"). `WGPU_BACKEND` set by hand overrides all of this.
//!
//! HV-093 (rc.42; the Yoga, 13 Nov 2026: overlapping test runs left the "trying" record, and every
//! start after that fell back to Vulkan and crashed in Intel's driver, installed build included):
//! - A start that dies before its first frame once (killed, or a hang that was ended) is no proof
//!   that DirectX 12 does not work: it is tried once more. Only DirectX 12 failing twice in a row
//!   moves on; a fallback that failed once is not tried again.
//! - A record whose process is still alive and started a moment ago is another copy starting: it
//!   is left alone and does not count as a failure.
//! - A backend given up on is written to `gpu_bad.txt` and is never chosen again by itself
//!   (the health log says so, and so does Preferences > Audio Setup, with how to undo it).

use std::path::{Path, PathBuf};

/// The backends in the order they are tried.
pub const ORDER: [&str; 3] = ["dx12", "vulkan", "gl"];

/// The backend being tried: "name count pid" (removed once the first frame is drawn).
const TRYING: &str = "gpu_trying.txt";
/// The last backend that drew a first frame.
const GOOD: &str = "gpu_backend.txt";
/// Backends given up on, one a line.
const BAD: &str = "gpu_bad.txt";
/// A record this young whose process is alive is another copy starting.
const FRESH_SECS: u64 = 120;

/// What this start uses: the backend's name, and a note for the screen when the last start's
/// backend never drew its first frame.
#[derive(Debug, PartialEq)]
pub struct Choice {
    pub name: &'static str,
    pub note: Option<String>,
    /// Which try of this backend this start is (1 = the first).
    pub count: u32,
    /// The backend given up on by this choice (to be written to `gpu_bad.txt` and logged).
    pub gave_up: Option<&'static str>,
    /// Another copy is starting with this backend: write nothing.
    pub other_copy: bool,
}

impl Choice {
    fn plain(name: &'static str) -> Choice {
        Choice { name, note: None, count: 1, gave_up: None, other_copy: false }
    }
}

fn known(s: &str) -> Option<&'static str> {
    ORDER.iter().copied().find(|b| *b == s.trim())
}

/// A "trying" record: backend, tries so far, and the process that wrote it (0: an old record).
struct Trying {
    name: &'static str,
    count: u32,
    pid: u32,
}

fn parse_trying(s: &str) -> Option<Trying> {
    let mut w = s.split_whitespace();
    let name = known(w.next()?)?;
    let count = w.next().and_then(|x| x.parse().ok()).unwrap_or(1).max(1);
    let pid = w.next().and_then(|x| x.parse().ok()).unwrap_or(0);
    Some(Trying { name, count, pid })
}

fn bad_list(s: Option<&str>) -> Vec<&'static str> {
    s.map(|t| t.lines().filter_map(known).collect()).unwrap_or_default()
}

/// The first backend after `after` in `ORDER` (going round) that is not in `bad`; DirectX 12 when
/// all are.
fn next_not_bad(after: usize, bad: &[&str]) -> &'static str {
    (1..=ORDER.len()).map(|k| ORDER[(after + k) % ORDER.len()]).find(|b| !bad.contains(b)).unwrap_or(ORDER[0])
}

/// The choice from the files' contents. `alive(pid)` says whether a process of that id is running
/// and the record was written a moment ago; `me` is this process.
pub fn choose(trying: Option<&str>, good: Option<&str>, bad: Option<&str>, alive: &dyn Fn(u32) -> bool, me: u32) -> Choice {
    let bad = bad_list(bad);
    if let Some(t) = trying.and_then(parse_trying) {
        if t.pid != 0 && t.pid != me && alive(t.pid) {
            // another copy is on its way to its first frame: not a failure, nothing to change
            return Choice { name: t.name, note: None, count: t.count, gave_up: None, other_copy: true };
        }
        let limit = if t.name == ORDER[0] { 2 } else { 1 };
        if t.count < limit && !bad.contains(&t.name) {
            // died once before its first frame: tried once more
            return Choice { count: t.count + 1, ..Choice::plain(t.name) };
        }
        let i = ORDER.iter().position(|b| *b == t.name).unwrap_or(0);
        let mut bad2 = bad.clone();
        bad2.push(t.name);
        let next = next_not_bad(i, &bad2);
        return Choice {
            name: next,
            note: Some(format!(
                "Harvesta did not start with the graphics card's {} drawing; {} is turned off (Preferences > Audio Setup says how to undo that) and it now uses {}.",
                label(t.name),
                label(t.name),
                label(next)
            )),
            count: 1,
            gave_up: Some(t.name),
            other_copy: false,
        };
    }
    let good = good.and_then(known).filter(|g| !bad.contains(g));
    Choice::plain(good.unwrap_or_else(|| ORDER.iter().copied().find(|b| !bad.contains(b)).unwrap_or(ORDER[0])))
}

/// Is a process with this id running, and the record young enough for it to be another copy
/// still starting?
fn other_copy_alive(dir: &Path, pid: u32) -> bool {
    let young = std::fs::metadata(dir.join(TRYING)).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|e| e.as_secs() < FRESH_SECS);
    young && pid_running(pid)
}

#[cfg(windows)]
fn pid_running(pid: u32) -> bool {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    // SAFETY: plain calls on a handle opened here and closed here
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return false;
        }
        let mut code = 0u32;
        let ok = GetExitCodeProcess(h, &mut code) != 0 && code == 259; // STILL_ACTIVE
        CloseHandle(h);
        ok
    }
}

#[cfg(not(windows))]
fn pid_running(_pid: u32) -> bool {
    false
}

/// Backends given up on, for Preferences and the health log.
pub fn given_up(dir: &Path) -> Vec<&'static str> {
    bad_list(read(dir, BAD).as_deref())
}

/// The name people know.
pub fn label(b: &str) -> &'static str {
    match b {
        "dx12" => "DirectX 12",
        "vulkan" => "Vulkan",
        _ => "OpenGL",
    }
}

fn wgpu_backends(b: &str) -> eframe::wgpu::Backends {
    match b {
        "dx12" => eframe::wgpu::Backends::DX12,
        "vulkan" => eframe::wgpu::Backends::VULKAN,
        _ => eframe::wgpu::Backends::GL,
    }
}

fn read(dir: &Path, f: &str) -> Option<String> {
    std::fs::read_to_string(dir.join(f)).ok()
}

/// The choice for this start, written down as "trying" (the data folder `dir`), and set on the
/// options. None when `WGPU_BACKEND` decides (nothing is written then).
pub fn apply(dir: &Path, options: &mut eframe::NativeOptions) -> Option<Choice> {
    if !cfg!(windows) || std::env::var_os("WGPU_BACKEND").is_some() {
        return None;
    }
    let alive = |pid: u32| other_copy_alive(dir, pid);
    let c = choose(read(dir, TRYING).as_deref(), read(dir, GOOD).as_deref(), read(dir, BAD).as_deref(), &alive, std::process::id());
    let _ = std::fs::create_dir_all(dir);
    if let Some(b) = c.gave_up {
        let mut bad = read(dir, BAD).unwrap_or_default();
        if !bad.lines().any(|l| l.trim() == b) {
            bad.push_str(b);
            bad.push('\n');
            let _ = std::fs::write(dir.join(BAD), bad);
        }
    }
    if !c.other_copy {
        let _ = std::fs::write(dir.join(TRYING), format!("{} {} {}", c.name, c.count, std::process::id()));
    }
    if let eframe::egui_wgpu::WgpuSetup::CreateNew(n) = &mut options.wgpu_options.wgpu_setup {
        n.instance_descriptor.backends = wgpu_backends(c.name);
    }
    Some(c)
}

/// rc.35: the setup wizard and the uninstaller draw with the same one backend as the app (never
/// all of them: wgpu's own default loads the Vulkan driver too, and the Yoga's Intel igvk64.dll
/// crashed the setup before its window opened, 12 Nov 2026). Read only: the app's first start
/// keeps the retry record.
pub fn for_setup(dir: &Path, options: &mut eframe::NativeOptions) -> Option<&'static str> {
    if !cfg!(windows) || std::env::var_os("WGPU_BACKEND").is_some() {
        return None;
    }
    // a backend the app left "trying" is not used here either: the next one is
    let alive = |pid: u32| other_copy_alive(dir, pid);
    let c = choose(read(dir, TRYING).as_deref(), read(dir, GOOD).as_deref(), read(dir, BAD).as_deref(), &alive, std::process::id());
    if let eframe::egui_wgpu::WgpuSetup::CreateNew(n) = &mut options.wgpu_options.wgpu_setup {
        n.instance_descriptor.backends = wgpu_backends(c.name);
    }
    Some(c.name)
}

/// The backends a window's options let wgpu load.
pub fn backends_of(options: &eframe::NativeOptions) -> Option<eframe::wgpu::Backends> {
    match &options.wgpu_options.wgpu_setup {
        eframe::egui_wgpu::WgpuSetup::CreateNew(n) => Some(n.instance_descriptor.backends),
        _ => None,
    }
}

/// The first frame is drawn: this backend works here.
pub fn started(dir: &Path, name: &str) {
    let _ = std::fs::write(dir.join(GOOD), name);
    let _ = std::fs::remove_file(dir.join(TRYING));
}

pub fn data_dir() -> PathBuf {
    crate::library::data_dir()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dead(_: u32) -> bool {
        false
    }

    #[test]
    fn directx_12_first_is_retried_once_and_a_backend_that_failed_is_never_chosen_again() {
        assert_eq!(choose(None, None, None, &dead, 1), Choice::plain("dx12"));
        assert_eq!(choose(None, Some("vulkan\n"), None, &dead, 1).name, "vulkan");
        assert_eq!(choose(None, Some("nonsense"), None, &dead, 1).name, "dx12");
        // HV-093 item 1: killed once before its first frame: DirectX 12 again, a second try
        let c = choose(Some("dx12 1 4242"), Some("dx12"), None, &dead, 1);
        assert_eq!((c.name, c.count, c.gave_up), ("dx12", 2, None));
        assert!(c.note.is_none());
        // an old-format record (no count, no process) counts as one failure
        assert_eq!(choose(Some("dx12"), Some("dx12"), None, &dead, 1).count, 2);
        // failed twice: Vulkan, and DirectX 12 is given up on
        let c = choose(Some("dx12 2 4242"), Some("dx12"), None, &dead, 1);
        assert_eq!((c.name, c.gave_up), ("vulkan", Some("dx12")));
        assert!(c.note.unwrap().contains("DirectX 12 is turned off"));
        // item 3: a fallback that failed once is not tried again, and Vulkan is never chosen
        let c = choose(Some("vulkan 1 4242"), None, Some("dx12\n"), &dead, 1);
        assert_eq!((c.name, c.gave_up), ("gl", Some("vulkan")));
        let c = choose(None, Some("vulkan"), Some("dx12\nvulkan\n"), &dead, 1);
        assert_eq!(c.name, "gl", "a good backend that is on the bad list is not used");
        assert_eq!(choose(None, None, Some("dx12\n"), &dead, 1).name, "vulkan");
        assert_eq!(choose(Some("gl 1 4242"), None, Some("dx12\nvulkan\n"), &dead, 1).name, "dx12", "all given up on: DirectX 12 again");
        // item 2: the record of a copy that is still starting is left alone
        let alive = |p: u32| p == 4242;
        let c = choose(Some("dx12 1 4242"), None, None, &alive, 7);
        assert!(c.other_copy && c.name == "dx12" && c.gave_up.is_none());
        // ... but not when it is this process's own old record
        assert!(!choose(Some("dx12 1 7"), None, None, &alive, 7).other_copy);
    }

    #[test]
    fn the_files_follow_a_kill_two_copies_and_a_real_failure() {
        if !cfg!(windows) || std::env::var_os("WGPU_BACKEND").is_some() {
            return;
        }
        let d = std::env::temp_dir().join(format!("hv093-gpu-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let start = |d: &Path| {
            let mut o = eframe::NativeOptions::default();
            apply(d, &mut o).unwrap()
        };
        // 1. killed before the first frame, then a normal start: DirectX 12 again, no note
        let c = start(&d);
        assert_eq!((c.name, c.count), ("dx12", 1));
        assert!(read(&d, TRYING).unwrap().starts_with("dx12 1 "));
        let c = start(&d);
        assert_eq!((c.name, c.count, c.note), ("dx12", 2, None));
        started(&d, "dx12");
        assert!(read(&d, TRYING).is_none());
        // 2. two copies at once: this very process wrote the record and is alive; a second start
        // from another process id would leave it alone (other_copy), a restart by the same id retries
        std::fs::write(d.join(TRYING), format!("dx12 1 {}", std::process::id() ^ 1)).unwrap();
        // 3. a real failure: two deaths before the first frame
        std::fs::write(d.join(TRYING), "dx12 2 1").unwrap();
        let c = start(&d);
        assert_eq!((c.name, c.gave_up), ("vulkan", Some("dx12")));
        assert_eq!(given_up(&d), vec!["dx12"]);
        // the fallback dies once: given up on too, never chosen again
        let c = start(&d);
        assert_eq!((c.name, c.gave_up), ("gl", Some("vulkan")));
        started(&d, "gl");
        assert_eq!(start(&d).name, "gl");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn only_the_chosen_backend_is_loaded_never_wgpus_default_set() {
        // rc.35: wgpu's default lets it load every backend's driver, Vulkan's included; the
        // Yoga's Intel Vulkan driver crashes on load, so a window gets exactly one backend
        if !cfg!(windows) || std::env::var_os("WGPU_BACKEND").is_some() {
            return;
        }
        let d = std::env::temp_dir().join(format!("rc35-gpu-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let mut o = eframe::NativeOptions::default();
        assert_ne!(backends_of(&o), Some(eframe::wgpu::Backends::DX12), "the default is more than DirectX 12");
        assert_eq!(for_setup(&d, &mut o), Some("dx12"));
        assert_eq!(backends_of(&o), Some(eframe::wgpu::Backends::DX12));
        assert!(!d.join(TRYING).exists(), "setup leaves the app's retry record alone");
        let mut o = eframe::NativeOptions::default();
        apply(&d, &mut o);
        assert_eq!(backends_of(&o), Some(eframe::wgpu::Backends::DX12));
        // the setup's own options go through it
        let s = crate::setup::options_for_test();
        assert_eq!(backends_of(&s), Some(eframe::wgpu::Backends::DX12));
        let _ = std::fs::remove_dir_all(&d);
    }
}
