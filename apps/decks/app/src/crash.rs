//! HV-080: an offline crash reporter. Nothing here sends anything anywhere: a report is a text
//! file in the data folder's `crashes` (the gig laptop is offline). On the research laptop the
//! mini PC fetches new ones over the LAN (tools/crash-pull.ps1); on the gig laptop the user can
//! copy one to a USB stick from the notice the next start shows.
//!
//! Three ways in:
//! - a panic on one of the app's own threads: the panic hook writes the message, where it
//!   happened and that thread's backtrace. A panic on a thread the app did not name (an audio
//!   driver's callback thread) writes nothing there: the engine catches those itself and the
//!   supervisor logs them, and the audio thread must never do file work;
//! - a Windows exception that nothing handles (access violation and the like): the exception
//!   code and address;
//! - anything else that ends the app without its clean close (killed, a hang ended by Windows,
//!   power lost): the `running` marker of that run is still there at the next start.
//!
//! Each report ends with the last 200 lines of that run's health log.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// The reports' folder: `crashes` in the app's data folder.
pub fn dir() -> PathBuf {
    crate::library::data_dir().join("crashes")
}

const MARKER: &str = "running.txt";
/// The newest report the user was told about (its file name).
const SEEN: &str = "seen.txt";
const TAIL_LINES: usize = 200;

/// The health log of this run, once it runs (the hooks read its tail).
static LOG: OnceLock<PathBuf> = OnceLock::new();

pub fn set_health_log(p: &Path) {
    let _ = LOG.set(p.to_path_buf());
}

fn stamp() -> String {
    let (y, m, d, h, mi, s) = crate::library::local_now();
    format!("{y:04}-{m:02}-{d:02} {h:02}-{mi:02}-{s:02}")
}

fn header(kind: &str) -> String {
    format!(
        "Harvesta crash report\nkind: {kind}\nversion: {}\ncommit: {}\ntime: {}\nprocess: {}\nwindows: {}\n",
        crate::version(),
        option_env!("HARVESTA_COMMIT").unwrap_or("unknown"),
        stamp(),
        std::process::id(),
        std::env::consts::OS,
    )
}

/// The last `n` lines of a text file ("" when it cannot be read).
pub fn tail(path: &Path, n: usize) -> String {
    let Ok(text) = std::fs::read_to_string(path) else { return String::new() };
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(n)..].join("\n")
}

/// Write one report; its path, None when it could not be written.
fn write_report(kind: &str, body: &str, log: Option<&Path>) -> Option<PathBuf> {
    write_report_in(&dir(), kind, body, log)
}

fn write_report_in(dir: &Path, kind: &str, body: &str, log: Option<&Path>) -> Option<PathBuf> {
    std::fs::create_dir_all(dir).ok()?;
    let mut text = header(kind);
    text.push('\n');
    text.push_str(body.trim_end());
    text.push_str("\n\n--- the last health log lines");
    match log {
        Some(p) => {
            text.push_str(&format!(" ({}) ---\n", p.display()));
            text.push_str(&tail(p, TAIL_LINES));
        }
        None => text.push_str(" (no health log) ---"),
    }
    text.push('\n');
    let mut path = dir.join(format!("crash {} {kind}.txt", stamp()));
    for k in 2.. {
        if !path.exists() {
            break;
        }
        path = dir.join(format!("crash {} {kind} {k}.txt", stamp()));
    }
    std::fs::write(&path, text).ok()?;
    Some(path)
}

/// Start of a run (not for the screenshot runs): a run that ended without its clean close gets
/// its report now, then this run's marker is written and the hooks are set.
pub fn install() {
    let d = dir();
    let _ = std::fs::create_dir_all(&d);
    if let Some(prev) = unclean_previous(&d) {
        let log = newest_health_log(&crate::health::log_dir());
        let body = format!("The run started {prev} ended without closing (killed, ended by Windows, a hang, or the power went). No panic or exception was caught.");
        write_report("unclean exit", &body, log.as_deref());
    }
    let _ = std::fs::write(d.join(MARKER), format!("{} v{} pid {}\n", stamp(), crate::version(), std::process::id()));
    set_panic_hook();
    #[cfg(windows)]
    set_exception_filter();
}

/// HV-081: the stems separation child (`--separate`): its panics and unhandled exceptions are
/// reported like the app's, but it keeps no `running` marker (that is the player's).
pub fn install_child() {
    let _ = std::fs::create_dir_all(dir());
    set_panic_hook();
    #[cfg(windows)]
    set_exception_filter();
}

/// The clean close: the marker goes.
pub fn clean_exit() {
    let _ = std::fs::remove_file(dir().join(MARKER));
}

/// The previous run's marker, when that run did not remove it and wrote no report of its own
/// since it started (a panic or an exception already did).
fn unclean_previous(d: &Path) -> Option<String> {
    let marker = d.join(MARKER);
    let text = std::fs::read_to_string(&marker).ok()?;
    let started = std::fs::metadata(&marker).and_then(|m| m.modified()).ok()?;
    let reported = std::fs::read_dir(d).ok()?.flatten().any(|e| {
        let name = e.file_name().to_string_lossy().to_string();
        name.starts_with("crash ") && e.metadata().and_then(|m| m.modified()).is_ok_and(|t| t >= started)
    });
    (!reported).then(|| text.trim().to_string())
}

fn newest_health_log(dir: &Path) -> Option<PathBuf> {
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("health-"))
        .max_by_key(|e| e.metadata().and_then(|m| m.modified()).ok())
        .map(|e| e.path())
}

fn set_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let thread = std::thread::current();
        // only the app's own (named) threads write: an unnamed one is a driver's callback thread
        if let Some(name) = thread.name() {
            let message = info.payload().downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| info.payload().downcast_ref::<String>().cloned()).unwrap_or_else(|| "(no message)".into());
            let place = info.location().map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column())).unwrap_or_else(|| "(unknown)".into());
            let bt = std::backtrace::Backtrace::force_capture();
            let body = format!("thread: {name}\npanic: {message}\nat: {place}\n\nbacktrace:\n{bt}");
            let log = LOG.get().cloned().or_else(|| newest_health_log(&crate::health::log_dir()));
            write_report("panic", &body, log.as_deref());
        }
        previous(info);
    }));
}

#[cfg(windows)]
fn set_exception_filter() {
    use windows_sys::Win32::System::Diagnostics::Debug::{EXCEPTION_POINTERS, SetUnhandledExceptionFilter};
    unsafe extern "system" fn filter(info: *const EXCEPTION_POINTERS) -> i32 {
        // SAFETY: Windows passes a valid record for the exception it is about to end the
        // process for; it is only read
        let (code, addr) = unsafe {
            let r = (*info).ExceptionRecord;
            if r.is_null() { (0, 0) } else { ((*r).ExceptionCode as u32, (*r).ExceptionAddress as usize) }
        };
        // SAFETY: the handle of this exe, which is its load address
        let base = unsafe { windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(std::ptr::null()) } as usize;
        let body = format!(
            "exception: 0x{code:08X} at 0x{addr:X} (harvesta.exe + 0x{:X})\nthread: {}",
            addr.wrapping_sub(base),
            std::thread::current().name().unwrap_or("(not named)")
        );
        write_report("exception", &body, LOG.get().map(|p| p.as_path()));
        // EXCEPTION_CONTINUE_SEARCH: Windows ends the process as it would have
        0
    }
    // SAFETY: installs a process-wide filter; `filter` stays valid for the process's life
    unsafe {
        SetUnhandledExceptionFilter(Some(filter));
    }
}

/// The newest report the user has not been told about yet, marked as told.
pub fn take_new_report() -> Option<PathBuf> {
    take_new_report_in(&dir())
}

fn take_new_report_in(d: &Path) -> Option<PathBuf> {
    let seen = std::fs::read_to_string(d.join(SEEN)).unwrap_or_default();
    let newest = std::fs::read_dir(d)
        .ok()?
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_string())
        .filter(|n| n.starts_with("crash ") && n.ends_with(".txt"))
        .max()?;
    if newest.as_str() <= seen.trim() {
        return None;
    }
    let _ = std::fs::write(d.join(SEEN), &newest);
    Some(d.join(newest))
}

/// "Copy report to...": the report into a folder the user picks (a USB stick); its new path.
pub fn copy_to(report: &Path, folder: &Path) -> Result<PathBuf, String> {
    let name = report.file_name().ok_or("the report has no name")?;
    let to = folder.join(name);
    std::fs::copy(report, &to).map_err(|e| e.to_string())?;
    Ok(to)
}

/// Open the reports' folder in Explorer.
pub fn open_folder() {
    let _ = std::process::Command::new("explorer").arg(dir()).spawn();
}

/// HV-080's end-to-end check (--crash-test): a panic on a named thread of this program, as a
/// real one would be; the report is written and the process ends with it.
pub fn crash_test() -> ! {
    let t = std::thread::Builder::new().name("crash test".into()).spawn(|| panic!("HV-080 crash test (--crash-test): a deliberate panic"));
    let _ = t.map(|t| t.join());
    std::process::exit(3);
}

/// rc.37: `--crash-after N`: the same deliberate panic, N seconds into the run, on its own thread
/// (the app runs on meanwhile, as before a real crash), then the process ends abruptly.
pub fn crash_after(secs: u64) {
    let _ = std::thread::Builder::new().name("crash test".into()).spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(secs));
        crate::health::event("crash_test", &format!("--crash-after {secs}: a deliberate panic now"));
        // the report is written as for a real panic, then the process ends at once: nothing is
        // saved or put back on the way out (no destructors run), as after a real crash
        let t = std::thread::Builder::new().name("crash test".into()).spawn(move || panic!("crash test (--crash-after {secs}): a deliberate panic"));
        let _ = t.map(|t| t.join());
        std::process::exit(3);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("hv080-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_report_holds_the_version_the_body_and_the_health_log_tail() {
        let d = tmp("report");
        let log = d.join("health.jsonl");
        std::fs::write(&log, (0..300).map(|i| format!("line {i}")).collect::<Vec<_>>().join("\n")).unwrap();
        let p = write_report_in(&d, "panic", "panic: boom", Some(&log)).unwrap();
        let text = std::fs::read_to_string(&p).unwrap();
        assert!(text.contains(&format!("version: {}", crate::version())) && text.contains("panic: boom"), "{text}");
        assert!(text.contains("line 299") && text.contains("line 100") && !text.contains("line 99\n"), "200 lines of the log");
    }

    #[test]
    fn a_run_without_its_clean_close_is_found_once_and_a_report_is_shown_once() {
        let d = tmp("unclean");
        assert!(unclean_previous(&d).is_none(), "no marker: nothing to report");
        std::fs::write(d.join(MARKER), "2026-11-09 08-00-00 v0.5.0 pid 1").unwrap();
        assert!(unclean_previous(&d).is_some(), "the marker of a run that did not close");
        std::thread::sleep(std::time::Duration::from_millis(20));
        let p = write_report_in(&d, "panic", "panic: x", None).unwrap();
        assert!(unclean_previous(&d).is_none(), "that run reported itself");
        assert_eq!(take_new_report_in(&d), Some(p.clone()));
        assert_eq!(take_new_report_in(&d), None, "told once");
        let usb = tmp("usb");
        let copied = copy_to(&p, &usb).unwrap();
        assert_eq!(std::fs::read(copied).unwrap(), std::fs::read(&p).unwrap());
    }
}
