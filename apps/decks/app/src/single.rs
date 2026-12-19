//! Only one copy of Harvesta runs at a time (HV-026). Two copies would fight over the
//! Xone:DB2's ASIO driver and over the collection file.
//!
//! The first copy holds a named mutex for as long as it runs (Windows drops it when the process
//! ends, however it ends). A copy that finds the mutex taken brings the running copy's window to
//! the front (restored if minimised) and ends. Windows only: on other platforms `acquire` always
//! lets the copy run.
//!
//! Install and restart (update.rs) starts the new version with `--updated-from` while the old
//! one is still closing its sound card: that copy does not give up, it waits for the old one to
//! let go of the mutex (`UPDATE_WAIT`). Setup's "Start Harvesta now" and a second double
//! click while the first copy is still closing wait a few seconds too (`START_WAIT`), so a copy
//! that is on its way out never makes the new start vanish.

use std::time::{Duration, Instant};

/// The mutex name ("Local\" = one per Windows session).
pub const MUTEX_NAME: &str = "Local\\Harvesta.single";

/// How long a copy started by an update waits for the old version to exit.
pub const UPDATE_WAIT: Duration = Duration::from_secs(15);

/// How long an ordinary start waits for a running copy's window (it may still be starting up or
/// closing) before it gives up.
pub const START_WAIT: Duration = Duration::from_secs(4);

/// HV-263: is a window (its title and the program image of its process) the main window of a Harvesta program? The main window's title is
/// plain "Harvesta" now (older versions: "Harvesta v1.1", "Harvesta v0.3.1", still found while one of them runs during an upgrade).
/// "Harvesta" is also what Explorer shows for a folder of that name, so the title alone never decides: the process must run a program whose
/// file name starts with "harvesta" (harvesta.exe and its renamed test copies). No image (cannot be asked) = not ours.
pub(crate) fn is_our_window(title: &str, image_path: Option<&str>) -> bool {
    let title_ok = title == "DECKS"
        || title.starts_with("DECKS v")
        || title == "Harvesta"
        || title.starts_with("Harvesta v")
        || title.starts_with(crate::old_names::WINDOW_TITLE_START);
    let image_ok = image_path
        .and_then(|p| p.rsplit(['\\', '/']).next())
        .is_some_and(|f| {
            let lower = f.to_ascii_lowercase();
            lower.starts_with("decks") || lower.starts_with("harvesta")
        });
    title_ok && image_ok
}

/// Holds the single-instance mutex until dropped (the end of `main`).
pub struct Guard {
    #[cfg(windows)]
    handle: isize,
}

#[cfg(windows)]
impl Drop for Guard {
    fn drop(&mut self) {
        win::close(self.handle);
    }
}

/// Takes the right to run. `None`: another copy is running (its window has been brought to the
/// front) and this one should exit. `updated`: started by "Install and restart".
pub fn acquire(updated: bool) -> Option<Guard> {
    acquire_named(MUTEX_NAME, if updated { UPDATE_WAIT } else { START_WAIT }, updated, raise_running)
}

/// `acquire` with its parts open to tests. `raise` brings the running copy forward and says
/// whether it found a window; an update start never calls it while it may still wait.
pub fn acquire_named(name: &str, wait: Duration, updated: bool, mut raise: impl FnMut() -> bool) -> Option<Guard> {
    let t0 = Instant::now();
    loop {
        match try_create(name) {
            Some(g) => return Some(g),
            None => {
                // a plain start shows the running copy as soon as it can; an update start is
                // replacing that copy, so it only waits
                if !updated && raise() {
                    return None;
                }
            }
        }
        if t0.elapsed() >= wait {
            // gave up: show whatever is running so the person sees why nothing new opened
            if updated {
                raise();
            }
            return None;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[cfg(windows)]
fn try_create(name: &str) -> Option<Guard> {
    win::create(name).map(|handle| Guard { handle })
}

#[cfg(not(windows))]
fn try_create(_name: &str) -> Option<Guard> {
    Some(Guard {})
}

/// Brings the running copy's main window to the front (restoring it if minimised).
#[cfg(windows)]
fn raise_running() -> bool {
    win::raise_main_window()
}

#[cfg(not(windows))]
fn raise_running() -> bool {
    false
}

/// Asks the running copy's main window to close (a normal quit: it saves first). Used by
/// Uninstall (HV-027). False if no such window was found.
pub fn request_close_running() -> bool {
    #[cfg(windows)]
    {
        win::close_main_window()
    }
    #[cfg(not(windows))]
    {
        false
    }
}

#[cfg(windows)]
mod win {
    use std::sync::atomic::{AtomicIsize, Ordering};

    const ERROR_ALREADY_EXISTS: u32 = 183;
    const SW_RESTORE: i32 = 9;
    const SW_SHOW: i32 = 5;
    const KEYEVENTF_KEYUP: u32 = 2;
    const VK_MENU: u8 = 0x12;
    const WM_CLOSE: u32 = 0x0010;
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    /// The splash screen (splash.rs) carries the same title; it is not the window to raise.
    const SPLASH_CLASS: &str = "HarvestaSplash";

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateMutexW(attrs: *const core::ffi::c_void, initial_owner: i32, name: *const u16) -> isize;
        fn GetLastError() -> u32;
        fn GetCurrentProcessId() -> u32;
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> isize;
        fn QueryFullProcessImageNameW(h: isize, flags: u32, buf: *mut u16, size: *mut u32) -> i32;
    }
    use crate::win_ffi::{close_handle as CloseHandle, is_window_visible as IsWindowVisible, post_message_w as PostMessageW};

    /// The full path of the program a process runs (None when it cannot be asked: a window of an elevated or protected program is then
    /// never taken as ours).
    fn process_image(pid: u32) -> Option<String> {
        // SAFETY: a query-only handle to a process id, closed before returning; the buffer and its size are ours.
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if h == 0 {
                return None;
            }
            let mut buf = [0u16; 520];
            let mut size = buf.len() as u32;
            let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut size);
            CloseHandle(h);
            (ok != 0 && size > 0).then(|| String::from_utf16_lossy(&buf[..size as usize]))
        }
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn EnumWindows(cb: unsafe extern "system" fn(isize, isize) -> i32, lparam: isize) -> i32;
        fn GetWindowTextW(h: isize, buf: *mut u16, max: i32) -> i32;
        fn GetClassNameW(h: isize, buf: *mut u16, max: i32) -> i32;
        fn GetWindowThreadProcessId(h: isize, pid: *mut u32) -> u32;
        fn IsIconic(h: isize) -> i32;
        fn ShowWindow(h: isize, cmd: i32) -> i32;
        fn SetForegroundWindow(h: isize) -> i32;
        fn BringWindowToTop(h: isize) -> i32;
        fn keybd_event(vk: u8, scan: u8, flags: u32, extra: usize);
    }

    /// Creates the named mutex. `None` if it exists already (another copy holds it).
    pub fn create(name: &str) -> Option<isize> {
        let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
        // SAFETY: `wide` is a NUL-terminated string that outlives the call; no security attributes.
        let h = unsafe { CreateMutexW(std::ptr::null(), 0, wide.as_ptr()) };
        if h == 0 {
            // could not even ask (no mutex support): do not lock the person out of the app
            return Some(0);
        }
        // SAFETY: reads the thread's last error straight after CreateMutexW.
        if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
            // SAFETY: `h` is the handle just returned; closing ours leaves the other copy's alive.
            unsafe { CloseHandle(h) };
            return None;
        }
        Some(h)
    }

    pub fn close(h: isize) {
        if h != 0 {
            // SAFETY: a handle from `create`, closed once.
            unsafe { CloseHandle(h) };
        }
    }

    static FOUND: AtomicIsize = AtomicIsize::new(0);

    unsafe extern "system" fn each_window(h: isize, own_pid: isize) -> i32 {
        // SAFETY: plain window queries on a handle EnumWindows just gave us, with buffers we own.
        unsafe {
            if IsWindowVisible(h) == 0 {
                return 1;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(h, &mut pid);
            if pid as isize == own_pid {
                return 1;
            }
            let mut buf = [0u16; 128];
            let n = GetWindowTextW(h, buf.as_mut_ptr(), buf.len() as i32);
            if n <= 0 {
                return 1;
            }
            // HV-263: the title is now plain "Harvesta", which Explorer also shows for a folder of that name: the title alone is not
            // enough, the window's process must be a Harvesta program (decided by `super::is_our_window`)
            let title = String::from_utf16_lossy(&buf[..n as usize]);
            if !super::is_our_window(&title, process_image(pid).as_deref()) {
                return 1;
            }
            let n = GetClassNameW(h, buf.as_mut_ptr(), buf.len() as i32);
            if n > 0 && String::from_utf16_lossy(&buf[..n as usize]) == SPLASH_CLASS {
                return 1;
            }
        }
        FOUND.store(h, Ordering::SeqCst);
        0
    }

    /// Posts WM_CLOSE to the main window of another Harvesta process.
    pub fn close_main_window() -> bool {
        FOUND.store(0, Ordering::SeqCst);
        // SAFETY: as in raise_main_window.
        unsafe { EnumWindows(each_window, GetCurrentProcessId() as isize) };
        let h = FOUND.load(Ordering::SeqCst);
        // SAFETY: a window that closed meanwhile makes the call fail harmlessly.
        h != 0 && unsafe { PostMessageW(h, WM_CLOSE, 0, 0) } != 0
    }

    /// Finds the main window of another Harvesta process and brings it to the front.
    pub fn raise_main_window() -> bool {
        FOUND.store(0, Ordering::SeqCst);
        // SAFETY: the callback only reads window properties and stores the handle it matched.
        unsafe { EnumWindows(each_window, GetCurrentProcessId() as isize) };
        let h = FOUND.load(Ordering::SeqCst);
        if h == 0 {
            return false;
        }
        // SAFETY: window calls on a handle found just now; a window that closed meanwhile makes them fail harmlessly.
        unsafe {
            // restore only a minimised window (a maximised one stays maximised)
            ShowWindow(h, if IsIconic(h) != 0 { SW_RESTORE } else { SW_SHOW });
            // Windows lets a process take the front only right after input; a tap on Alt counts as that
            keybd_event(VK_MENU, 0, 0, 0);
            keybd_event(VK_MENU, 0, KEYEVENTF_KEYUP, 0);
            BringWindowToTop(h);
            SetForegroundWindow(h);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unique(tag: &str) -> String {
        format!("Local\\HarvestaPRO.test.{tag}.{}", std::process::id())
    }

    /// HV-263: the main window is titled "Harvesta" now; an Explorer window of a folder named Harvesta (same title) is never taken as ours,
    /// and the older titles are still found (an old copy running during an upgrade).
    #[test]
    fn a_window_is_ours_only_by_title_and_program_together() {
        let decks_exe = Some("C:\\Program Files\\DECKS\\decks.exe");
        assert!(is_our_window("DECKS", decks_exe), "the DECKS plain title");
        assert!(!is_our_window("DECKS", Some("C:\\Windows\\explorer.exe")), "a fake Explorer window titled DECKS");
        let ours = Some("C:\\Program Files\\Harvesta\\harvesta.exe");
        assert!(is_our_window("Harvesta", ours), "the legacy plain title");
        assert!(is_our_window("Harvesta v1.1.1", ours), "the title of 1.1.x");
        assert!(is_our_window("Harvesta PRO v0.3.1", ours), "the oldest title");
        assert!(is_our_window("Harvesta", Some("D:\\Tests\\HARVESTA-int.64.exe")), "a renamed copy, any case");
        // Explorer showing the folder C:\Program Files\Harvesta, or the data folder: same title, other program
        assert!(!is_our_window("Harvesta", Some("C:\\Windows\\explorer.exe")), "a fake Explorer window titled Harvesta");
        assert!(!is_our_window("Harvesta v1.1", Some("C:\\Windows\\explorer.exe")));
        assert!(!is_our_window("Harvesta", Some("C:\\Windows\\System32\\notepad.exe")));
        assert!(!is_our_window("Harvesta", None), "no program image = not ours");
        assert!(!is_our_window("Harvesta - Notes", ours), "another title");
        assert!(!is_our_window("My Harvesta", ours));
        assert!(!is_our_window("", ours));
    }

    #[cfg(windows)]
    #[test]
    fn second_copy_is_refused_while_the_first_runs() {
        let name = unique("refuse");
        let first = acquire_named(&name, Duration::ZERO, false, || false);
        assert!(first.is_some());
        let mut raised = 0;
        let second = acquire_named(&name, Duration::ZERO, false, || {
            raised += 1;
            true
        });
        assert!(second.is_none());
        assert_eq!(raised, 1, "the running copy is brought forward");
    }

    #[cfg(windows)]
    #[test]
    fn a_new_copy_runs_once_the_old_one_is_gone() {
        let name = unique("gone");
        let first = acquire_named(&name, Duration::ZERO, false, || false).unwrap();
        assert!(acquire_named(&name, Duration::ZERO, true, || false).is_none());
        drop(first);
        assert!(acquire_named(&name, Duration::ZERO, false, || false).is_some());
    }

    #[cfg(windows)]
    #[test]
    fn an_update_start_waits_for_the_old_copy_to_exit() {
        let name = unique("wait");
        let first = acquire_named(&name, Duration::ZERO, false, || false).unwrap();
        let closer = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(400));
            drop(first);
        });
        let t0 = Instant::now();
        let mut raised = 0;
        // HV-227: a generous wait (30 s) so a busy machine cannot make the wait give up; only the LOWER bound is asserted
        let second = acquire_named(&name, Duration::from_secs(30), true, || {
            raised += 1;
            true
        });
        closer.join().unwrap();
        assert!(second.is_some(), "the new version starts once the old one has gone");
        assert_eq!(raised, 0, "an update start does not raise the window it is replacing");
        assert!(t0.elapsed() >= Duration::from_millis(300));
    }

    #[cfg(windows)]
    #[test]
    fn an_update_start_gives_up_after_the_wait() {
        let name = unique("giveup");
        let _first = acquire_named(&name, Duration::ZERO, false, || false).unwrap();
        let mut raised = 0;
        let second = acquire_named(&name, Duration::from_millis(250), true, || {
            raised += 1;
            true
        });
        assert!(second.is_none());
        assert_eq!(raised, 1);
    }

    #[cfg(windows)]
    #[test]
    fn a_plain_start_waits_for_a_window_that_is_not_there_yet() {
        let name = unique("nowin");
        let _first = acquire_named(&name, Duration::ZERO, false, || false).unwrap();
        let mut tries = 0;
        // the running copy has no window for the first calls (still starting), then has one
        let second = acquire_named(&name, Duration::from_secs(3), false, || {
            tries += 1;
            tries >= 3
        });
        assert!(second.is_none());
        assert_eq!(tries, 3);
    }
}
