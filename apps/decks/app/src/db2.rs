//! The Xone:DB2 as a USB device (HV-037, HV-038), apart from its ASIO driver: whether it is
//! plugged in, and a cycle of its USB port through its own driver.
//!
//! The ASIO driver is listed whether or not the mixer is there, and an open without it "works" at
//! 44100 Hz and never calls back (the cable-pull drill of 6 Nov). The driver's device interface
//! (class {02B63B79-8974-4752-9F02-9CD7D07DF581}) exists only while the DB2 is on USB, so that is
//! what says it is there. Nothing here opens the audio side of the driver.

use std::time::{Duration, Instant};

/// At most one port cycle per this long (the driver has no limit of its own).
pub const CYCLE_EVERY: Duration = Duration::from_secs(10);
/// How long the cycle call may take before it is given up (it runs on a thread that is then left
/// behind: the call is synchronous and cannot be cancelled).
pub const CYCLE_WAIT: Duration = Duration::from_secs(4);
/// How long, from the start of the cycle call, the DB2 may take to be back on USB before Windows'
/// restart is tried instead (the ladder approved on 6 Nov: about 4 s; about 1.1 s in the drill).
pub const ARRIVAL_WAIT: Duration = Duration::from_secs(4);

/// HV-037: the DB2 reset ladder once its stream is closed. The port cycle first when `cycle` is
/// given (the default since its trial of 6 Nov), Windows' restart when the cycle did not bring it back;
/// Windows' restart alone otherwise. Never two requests to the driver at once (rule 8): the
/// restart starts only once the cycle has returned or been given up.
pub fn reset_ladder(cycle: Option<impl FnOnce() -> Result<String, String>>, restart: impl FnOnce() -> Result<String, String>) -> Result<String, String> {
    let Some(cycle) = cycle else { return restart() };
    match cycle() {
        Ok(how) => Ok(how),
        Err(e) => {
            let after = |how: String| format!("{how}, after the port cycle failed: {e}");
            restart().map(after).map_err(after)
        }
    }
}

/// How a port cycle that worked starts its report: the supervisor tells it from Windows' restart by
/// this (a cycle that brings the DB2 back silent gets Windows' restart once more).
pub const CYCLED: &str = "its USB port was cycled";

/// The DB2 is reset by a cycle of its USB port, with Windows' restart (pnputil) as the fallback:
/// the default since the trial on the laptop on 6 Nov (back on USB in 0.5 s, sound back 2.0 s after
/// the last callback, against about 6 s for Windows' restart alone). HARVESTA_DB2_PORT_CYCLE=0
/// switches it off: then Windows' restart alone.
pub fn port_cycle_enabled() -> bool {
    static V: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *V.get_or_init(|| port_cycle_from(std::env::var("HARVESTA_DB2_PORT_CYCLE").ok().as_deref()))
}

/// The switch's value: on unless it is "0".
fn port_cycle_from(v: Option<&str>) -> bool {
    v != Some("0")
}

/// Is a device name the Xone:DB2's (its ASIO driver or its Windows outputs)?
pub fn is_db2(name: &str) -> bool {
    name.to_ascii_lowercase().contains("xone:db2")
}

#[cfg(windows)]
mod win {
    /// {02B63B79-8974-4752-9F02-9CD7D07DF581}, as laid out in memory.
    pub const GUID: [u8; 16] = [0x79, 0x3B, 0xB6, 0x02, 0x74, 0x89, 0x52, 0x47, 0x9F, 0x02, 0x9C, 0xD7, 0xD0, 0x7D, 0xF5, 0x81];
    pub const DIGCF_PRESENT: u32 = 2;
    pub const DIGCF_DEVICEINTERFACE: u32 = 0x10;
    /// PGIOCTL_CYCLE_PORT on the driver's \CONTROL interface: no input or output buffer.
    pub const IOCTL_CYCLE_PORT: u32 = 0x22001c;

    #[repr(C)]
    pub struct InterfaceData {
        pub cb_size: u32,
        pub class: [u8; 16],
        pub flags: u32,
        pub reserved: usize,
    }

    #[link(name = "setupapi")]
    unsafe extern "system" {
        pub fn SetupDiGetClassDevsW(class: *const u8, enumerator: *const u16, hwnd: isize, flags: u32) -> isize;
        pub fn SetupDiEnumDeviceInterfaces(set: isize, info: *mut u8, class: *const u8, index: u32, data: *mut InterfaceData) -> i32;
        pub fn SetupDiGetDeviceInterfaceDetailW(set: isize, data: *mut InterfaceData, detail: *mut u32, size: u32, required: *mut u32, info: *mut u8) -> i32;
        pub fn SetupDiDestroyDeviceInfoList(set: isize) -> i32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        pub fn CreateFileW(name: *const u16, access: u32, share: u32, security: *mut u8, disposition: u32, flags: u32, template: isize) -> isize;
        pub fn DeviceIoControl(h: isize, code: u32, inb: *mut u8, inn: u32, outb: *mut u8, outn: u32, ret: *mut u32, ov: *mut u8) -> i32;
        pub fn GetLastError() -> u32;
    }
    use crate::win_ffi::close_handle as CloseHandle;

    /// The first present DB2 interface's path (`\\?\USB#VID_0A4A&PID_FFD2#...#{02b63b79-...}`),
    /// or None when the DB2 is not on USB. `want_path` false only asks whether there is one.
    pub fn interface(want_path: bool) -> Option<String> {
        // SAFETY: plain SetupAPI enumeration; every pointer is valid for its call, the detail
        // buffer is u32-aligned and its size is passed, and the list is destroyed before return.
        unsafe {
            let set = SetupDiGetClassDevsW(GUID.as_ptr(), std::ptr::null(), 0, DIGCF_PRESENT | DIGCF_DEVICEINTERFACE);
            if set == -1 {
                return None;
            }
            let mut d = InterfaceData { cb_size: std::mem::size_of::<InterfaceData>() as u32, class: [0; 16], flags: 0, reserved: 0 };
            let mut found = (SetupDiEnumDeviceInterfaces(set, std::ptr::null_mut(), GUID.as_ptr(), 0, &mut d) != 0).then(String::new);
            if want_path && found.is_some() {
                // SP_DEVICE_INTERFACE_DETAIL_DATA_W: cbSize (8 on 64-bit) and the path after it
                let mut buf = vec![0u32; 512];
                buf[0] = if cfg!(target_pointer_width = "64") { 8 } else { 6 };
                let mut need = 0u32;
                found = (SetupDiGetDeviceInterfaceDetailW(set, &mut d, buf.as_mut_ptr(), (buf.len() * 4) as u32, &mut need, std::ptr::null_mut()) != 0).then(|| {
                    let words = std::slice::from_raw_parts(buf.as_ptr().cast::<u16>().add(2), buf.len() * 2 - 2);
                    let n = words.iter().position(|&c| c == 0).unwrap_or(words.len());
                    String::from_utf16_lossy(&words[..n])
                });
            }
            SetupDiDestroyDeviceInfoList(set);
            found
        }
    }

    /// Open `\CONTROL`, send the cycle, close the handle at once.
    pub fn cycle(path: &str) -> Result<(), String> {
        const GENERIC_RW: u32 = 0x8000_0000 | 0x4000_0000;
        const SHARE_RW: u32 = 1 | 2;
        const OPEN_EXISTING: u32 = 3;
        let name: Vec<u16> = format!("{path}\\CONTROL").encode_utf16().chain(Some(0)).collect();
        // SAFETY: the name is NUL-terminated, no buffers are passed to the IOCTL, and the handle
        // is closed on every path.
        unsafe {
            let h = CreateFileW(name.as_ptr(), GENERIC_RW, SHARE_RW, std::ptr::null_mut(), OPEN_EXISTING, 0, 0);
            if h == -1 {
                return Err(format!("could not open its control interface (error {})", GetLastError()));
            }
            let mut ret = 0u32;
            let ok = DeviceIoControl(h, IOCTL_CYCLE_PORT, std::ptr::null_mut(), 0, std::ptr::null_mut(), 0, &mut ret, std::ptr::null_mut()) != 0;
            let err = GetLastError();
            CloseHandle(h);
            if ok { Ok(()) } else { Err(format!("the driver refused the port cycle (error {err})")) }
        }
    }
}

/// Is the DB2 on USB now (its driver's device interface is there)? None where this cannot be
/// asked.
pub fn present() -> Option<bool> {
    #[cfg(windows)]
    return Some(win::interface(false).is_some());
    #[cfg(not(windows))]
    None
}

/// HV-037: cycle the DB2's USB port (the effect of a cable pull), then wait for it to be back.
/// Called only while no stream of Harvesta is open on it, and at most once per `CYCLE_EVERY`.
/// Says how long it took, or why it did not happen (then the caller falls back to pnputil).
pub fn cycle_port() -> Result<String, String> {
    use std::sync::Mutex;
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    {
        let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
        if last.is_some_and(|t| t.elapsed() < CYCLE_EVERY) {
            return Err(format!("the last port cycle was less than {} s ago", CYCLE_EVERY.as_secs()));
        }
        *last = Some(Instant::now());
    }
    #[cfg(windows)]
    {
        let Some(path) = win::interface(true) else { return Err("the mixer is not on USB".into()) };
        let t0 = Instant::now();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::Builder::new()
            .name("db2 port cycle".into())
            .spawn(move || {
                let _ = tx.send(win::cycle(&path));
            })
            .map_err(|e| format!("no thread for the port cycle ({e})"))?;
        match rx.recv_timeout(CYCLE_WAIT) {
            Ok(Ok(())) => {}
            Ok(Err(e)) => return Err(e),
            Err(_) => return Err(format!("the port cycle did not return within {} s", CYCLE_WAIT.as_secs())),
        }
        let returned = t0.elapsed();
        // first gone, then back (the drill: about 1.1 s from connect to the first audio)
        let wait = |want: bool, until: Duration| {
            while t0.elapsed() < until {
                if present() == Some(want) {
                    return true;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            false
        };
        // (the call may return only once the DB2 is back: then it is never seen gone here)
        let gone = wait(false, returned + Duration::from_secs(2)).then(|| t0.elapsed());
        if gone.is_none() && returned < Duration::from_millis(500) {
            return Err(format!("the mixer never left USB: the port cycle returned in {} ms and did nothing", returned.as_millis()));
        }
        if !wait(true, ARRIVAL_WAIT) {
            return Err(format!("the mixer was not back on USB within {} s of the port cycle", ARRIVAL_WAIT.as_secs()));
        }
        let gone = gone.map_or("not seen gone".to_string(), |g| format!("gone after {:.1} s", g.as_secs_f64()));
        Ok(format!("{CYCLED}: the call took {:.1} s, {gone}, on USB after {:.1} s", returned.as_secs_f64(), t0.elapsed().as_secs_f64()))
    }
    #[cfg(not(windows))]
    Err("not on this platform".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    type Step = fn() -> Result<String, String>;

    #[test]
    fn the_ladder_restarts_only_when_the_port_cycle_did_not_bring_the_db2_back() {
        let restarts = Cell::new(0);
        let restart = || {
            restarts.set(restarts.get() + 1);
            Ok::<_, String>("Windows restarted it (6.4 s)".to_string())
        };
        // the cycle worked: no restart
        let said = reset_ladder(Some(|| Ok("its USB port was cycled".to_string())), restart);
        assert_eq!(said.as_deref(), Ok("its USB port was cycled"));
        assert_eq!(restarts.get(), 0);
        // not back within ARRIVAL_WAIT: Windows' restart, and the log says why
        let said = reset_ladder(Some(|| Err("the DB2 was not back on USB within 4 s of the port cycle".to_string())), restart);
        assert_eq!(said.as_deref(), Ok("Windows restarted it (6.4 s), after the port cycle failed: the DB2 was not back on USB within 4 s of the port cycle"));
        assert_eq!(restarts.get(), 1);
        // the port cycle switched off: Windows' restart alone
        assert_eq!(reset_ladder(None::<Step>, restart).as_deref(), Ok("Windows restarted it (6.4 s)"));
        assert_eq!(restarts.get(), 2);
        // both failed: the error says both
        let said = reset_ladder(Some(|| Err("the driver refused the port cycle (error 31)".to_string())), || Err("Windows put the restart off".to_string()));
        assert_eq!(said, Err("Windows put the restart off, after the port cycle failed: the driver refused the port cycle (error 31)".to_string()));
    }

    #[test]
    fn the_port_cycle_is_on_unless_switched_off() {
        assert!(port_cycle_from(None));
        assert!(port_cycle_from(Some("1")));
        assert!(!port_cycle_from(Some("0")));
    }

    #[test]
    fn windows_restart_comes_about_4_s_after_the_port_cycle_at_most() {
        assert_eq!(ARRIVAL_WAIT, Duration::from_secs(4));
        assert!(CYCLE_WAIT <= ARRIVAL_WAIT);
    }
}
