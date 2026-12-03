//! HV-080 (rc.33, the user's OK "Yes, add it"): Windows restarting, shutting down or logging off
//! closes Harvesta the normal way: settings and collection saved, a recording finished, the sound
//! card closed, no "closed unexpectedly" report at the next start. Before, a restart from the
//! Start menu ended Harvesta mid-run (the Carbon, 12 Nov 2026: a crash report for a restart).
//!
//! How: the main window's messages are watched (a window subclass). When Windows asks whether
//! the session may end (WM_QUERYENDSESSION), Harvesta says "not yet", gives Windows the reason to
//! show ("Harvesta is saving and closing"), and closes itself at its next frame; Windows goes on
//! with the restart once Harvesta has gone. A critical end (the battery running out) cannot be
//! held: then nothing more can be done than what the autosaves already did.

use std::sync::atomic::{AtomicBool, Ordering};

static ENDING: AtomicBool = AtomicBool::new(false);
static INSTALLED: AtomicBool = AtomicBool::new(false);
/// rc.37: the app's context, to wake it when Windows asks: a minimized window draws no frames,
/// so its `logic` runs only when a repaint is asked for.
static CTX: std::sync::OnceLock<eframe::egui::Context> = std::sync::OnceLock::new();

fn wake() {
    if let Some(c) = CTX.get() {
        c.request_repaint();
    }
}

/// Windows is ending the session: the app closes as if its window were closed.
pub fn ending() -> bool {
    ENDING.load(Ordering::SeqCst)
}

/// What the window does with Windows' end-of-session question: hold the session (and close) for
/// an ordinary end, let a critical one through. Returns the answer for WM_QUERYENDSESSION (true:
/// the session may end now).
pub fn on_query_end(critical: bool) -> bool {
    ENDING.store(true, Ordering::SeqCst);
    // rc.37: a minimized app is woken so its `logic` closes it
    wake();
    critical
}

static ENDED: AtomicBool = AtomicBool::new(false);

/// rc.40 (the Yoga's restart test, item 23): Windows will end the process now (a critical end, or
/// WM_ENDSESSION, after which Windows ends it as the handler returns). Done here, synchronously,
/// once: DJ power mode's settings go back first (a few fast calls), then the DJ power plan, then
/// the `running` marker
/// goes (a Windows-ordered end is no crash, so no "unclean exit" report at the next start).
/// What the app saves on change and its autosaves already hold stays as it is.
pub fn end_now() {
    if ENDED.swap(true, Ordering::SeqCst) {
        return;
    }
    let had = crate::djmode::restore_for_session_end(crate::djmode::Real, crate::djmode::journal_path());
    // then the DJ power plan (HV-044), after DJ power mode's values, as the normal close does
    let plan = crate::power::note_path();
    let had_plan = plan.exists();
    if had_plan {
        crate::power::PowerPlan::new(crate::power::Real, plan).restore_left_over();
    }
    crate::health::event(
        "session_end",
        &format!("Harvesta ends with the session{}{}", if had { "; DJ power mode's settings were put back" } else { "" }, if had_plan { "; the power plan was put back" } else { "" }),
    );
    crate::crash::clean_exit();
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::ffi::c_void;

    type Hwnd = *mut c_void;
    const WM_QUERYENDSESSION: u32 = 0x0011;
    const WM_ENDSESSION: u32 = 0x0016;
    const WM_NULL: u32 = 0x0000;
    const ENDSESSION_CRITICAL: isize = 0x4000_0000;
    const ID: usize = 0x4876_0080;

    type SubclassProc = unsafe extern "system" fn(Hwnd, u32, usize, isize, usize, usize) -> isize;
    type EnumProc = unsafe extern "system" fn(Hwnd, isize) -> i32;

    #[repr(C)]
    #[derive(Default)]
    struct RectI {
        l: i32,
        t: i32,
        r: i32,
        b: i32,
    }

    #[link(name = "comctl32")]
    unsafe extern "system" {
        fn SetWindowSubclass(hwnd: Hwnd, proc_: SubclassProc, id: usize, data: usize) -> i32;
        fn DefSubclassProc(hwnd: Hwnd, msg: u32, w: usize, l: isize) -> isize;
    }
    #[link(name = "user32")]
    unsafe extern "system" {
        fn EnumThreadWindows(thread: u32, f: EnumProc, l: isize) -> i32;
        fn IsWindowVisible(hwnd: Hwnd) -> i32;
        fn GetWindowRect(hwnd: Hwnd, r: *mut RectI) -> i32;
        fn PostMessageW(hwnd: Hwnd, msg: u32, w: usize, l: isize) -> i32;
        fn ShutdownBlockReasonCreate(hwnd: Hwnd, reason: *const u16) -> i32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentThreadId() -> u32;
    }

    unsafe extern "system" fn proc_(hwnd: Hwnd, msg: u32, w: usize, l: isize, _id: usize, _data: usize) -> isize {
        match msg {
            WM_QUERYENDSESSION => {
                let critical = l & ENDSESSION_CRITICAL != 0;
                let ok = on_query_end(critical);
                crate::health::event("session_end", if critical { "Windows is ending the session (critical): it cannot be held" } else { "Windows is ending the session: Harvesta saves and closes first" });
                if critical {
                    // no frame may come before Windows ends the process
                    end_now();
                }
                if !ok {
                    let reason: Vec<u16> = "Harvesta is saving and closing".encode_utf16().chain([0]).collect();
                    // SAFETY: a NUL-terminated string for this thread's window
                    unsafe {
                        ShutdownBlockReasonCreate(hwnd, reason.as_ptr());
                        // wake the event loop so the next frame comes at once
                        PostMessageW(hwnd, WM_NULL, 0, 0);
                    }
                }
                ok as isize
            }
            WM_ENDSESSION if w != 0 => {
                ENDING.store(true, Ordering::SeqCst);
                // the process ends when this returns: the DJ settings and the marker now
                end_now();
                wake();
                0
            }
            // SAFETY: the other messages go to winit's own window procedure
            _ => unsafe { DefSubclassProc(hwnd, msg, w, l) },
        }
    }

    unsafe extern "system" fn biggest(hwnd: Hwnd, l: isize) -> i32 {
        // SAFETY: `l` is the address of the (best, area) pair in `install`
        unsafe {
            let best = &mut *(l as *mut (Hwnd, i64));
            if IsWindowVisible(hwnd) != 0 {
                let mut r = RectI::default();
                GetWindowRect(hwnd, &mut r);
                let area = (r.r - r.l) as i64 * (r.b - r.t) as i64;
                if area > best.1 {
                    *best = (hwnd, area);
                }
            }
        }
        1
    }

    /// Watch the main window (the biggest visible window of the calling thread, the user
    /// interface's). Once; called from a frame.
    pub fn install(ctx: &eframe::egui::Context) -> bool {
        let _ = CTX.set(ctx.clone());
        if INSTALLED.load(Ordering::SeqCst) {
            return true;
        }
        let mut best: (Hwnd, i64) = (std::ptr::null_mut(), 0);
        // SAFETY: the callback only reads window rectangles into `best`, which outlives the call
        unsafe {
            EnumThreadWindows(GetCurrentThreadId(), biggest, &mut best as *mut _ as isize);
            if best.0.is_null() || SetWindowSubclass(best.0, proc_, ID, 0) == 0 {
                return false;
            }
        }
        INSTALLED.store(true, Ordering::SeqCst);
        true
    }
}

#[cfg(windows)]
pub use imp::install;

#[cfg(not(windows))]
pub fn install(_ctx: &eframe::egui::Context) -> bool {
    false
}

#[cfg(test)]
pub fn reset_for_test() {
    ENDING.store(false, Ordering::SeqCst);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_ordinary_end_is_held_while_harvesta_closes_and_a_critical_one_is_not() {
        reset_for_test();
        assert!(!ending());
        assert!(!on_query_end(false), "a restart waits for Harvesta to save and close");
        assert!(ending(), "the next frame closes the app");
        reset_for_test();
        assert!(on_query_end(true), "a critical end cannot be held");
        assert!(ending());
        reset_for_test();
    }
}
