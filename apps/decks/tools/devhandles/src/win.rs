//! Raw Win32/NT calls for devhandles (std only; ntdll and kernel32 are always loaded).

use crate::{parse_handle_table, HandleEntry};
use std::ffi::c_void;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::time::Duration;

type Handle = *mut c_void;

const STATUS_INFO_LENGTH_MISMATCH: i32 = 0xC000_0004u32 as i32;
const STATUS_BUFFER_OVERFLOW: i32 = 0x8000_0005u32 as i32;
const STATUS_BUFFER_TOO_SMALL: i32 = 0xC000_0023u32 as i32;
const SYSTEM_EXTENDED_HANDLE_INFORMATION: u32 = 64;
const OBJECT_NAME_INFORMATION: u32 = 1;
const PROCESS_DUP_HANDLE: u32 = 0x0040;
const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
const DUPLICATE_SAME_ACCESS: u32 = 2;
const TOKEN_QUERY: u32 = 8;
const TOKEN_ELEVATION: u32 = 20;
pub const ERROR_ACCESS_DENIED: u32 = 5;

#[link(name = "ntdll")]
extern "system" {
    fn NtQuerySystemInformation(class: u32, buf: *mut c_void, len: u32, ret: *mut u32) -> i32;
    fn NtQueryObject(h: Handle, class: u32, buf: *mut c_void, len: u32, ret: *mut u32) -> i32;
}

#[link(name = "kernel32")]
extern "system" {
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> Handle;
    fn CloseHandle(h: Handle) -> i32;
    fn DuplicateHandle(
        src_proc: Handle,
        src: Handle,
        dst_proc: Handle,
        dst: *mut Handle,
        access: u32,
        inherit: i32,
        options: u32,
    ) -> i32;
    fn GetCurrentProcess() -> Handle;
    fn GetCurrentProcessId() -> u32;
    fn GetLastError() -> u32;
    fn QueryFullProcessImageNameW(p: Handle, flags: u32, name: *mut u16, size: *mut u32) -> i32;
    fn CreateFileW(
        name: *const u16,
        access: u32,
        share: u32,
        sec: *mut c_void,
        disp: u32,
        flags: u32,
        template: Handle,
    ) -> Handle;
}

#[link(name = "advapi32")]
extern "system" {
    fn OpenProcessToken(p: Handle, access: u32, tok: *mut Handle) -> i32;
    fn GetTokenInformation(tok: Handle, class: u32, buf: *mut c_void, len: u32, ret: *mut u32) -> i32;
}

/// Reads the whole system handle table.
pub fn fetch_table() -> Result<Vec<HandleEntry>, String> {
    let mut len: usize = 4 << 20;
    loop {
        // u64 elements keep the buffer 8-byte aligned.
        let mut buf = vec![0u64; len / 8];
        let mut ret = 0u32;
        let st = unsafe {
            NtQuerySystemInformation(SYSTEM_EXTENDED_HANDLE_INFORMATION, buf.as_mut_ptr() as *mut c_void, len as u32, &mut ret)
        };
        if st == STATUS_INFO_LENGTH_MISMATCH {
            // The table grows while we ask: take what it wanted plus slack.
            len = (ret as usize).max(len) + (4 << 20);
            continue;
        }
        if st < 0 {
            return Err(format!("NtQuerySystemInformation(64) failed: NTSTATUS 0x{:08X}", st as u32));
        }
        let bytes = unsafe { std::slice::from_raw_parts(buf.as_ptr() as *const u8, len) };
        return parse_handle_table(bytes);
    }
}

/// Opens a handle to the NUL device (a File-type object) in this process; returns its value.
/// The caller finds it in the table to learn the File type index, then calls `close`.
pub fn open_probe_handle() -> Result<usize, String> {
    let name: Vec<u16> = "NUL\0".encode_utf16().collect();
    let h = unsafe { CreateFileW(name.as_ptr(), 0x8000_0000, 3, std::ptr::null_mut(), 3, 0, std::ptr::null_mut()) };
    if h.is_null() || h as isize == -1 {
        return Err(format!("CreateFileW(NUL) failed: error {}", unsafe { GetLastError() }));
    }
    Ok(h as usize)
}

pub fn close(h: usize) {
    unsafe { CloseHandle(h as Handle) };
}

pub fn own_pid() -> u64 {
    unsafe { GetCurrentProcessId() as u64 }
}

pub fn is_elevated() -> bool {
    unsafe {
        let mut tok: Handle = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut tok) == 0 {
            return false;
        }
        let mut v = 0u32;
        let mut ret = 0u32;
        let ok = GetTokenInformation(tok, TOKEN_ELEVATION, &mut v as *mut u32 as *mut c_void, 4, &mut ret);
        CloseHandle(tok);
        ok != 0 && v != 0
    }
}

/// Executable file name of a process ("Idle"/"System" for pids 0/4, "?" if unreadable).
pub fn process_name(pid: u64) -> String {
    match pid {
        0 => return "Idle".into(),
        4 => return "System".into(),
        _ => {}
    }
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid as u32);
        if h.is_null() {
            return "?".into();
        }
        let mut buf = [0u16; 1024];
        let mut n = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut n);
        CloseHandle(h);
        if ok == 0 {
            return "?".into();
        }
        let full = String::from_utf16_lossy(&buf[..n as usize]);
        full.rsplit('\\').next().unwrap_or("?").to_string()
    }
}

/// A process opened for handle duplication.
pub struct Proc(Handle);

impl Drop for Proc {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

/// Opens the process with PROCESS_DUP_HANDLE. Err carries the Win32 error (5 = access denied).
pub fn open_for_dup(pid: u64) -> Result<Proc, u32> {
    let h = unsafe { OpenProcess(PROCESS_DUP_HANDLE, 0, pid as u32) };
    if h.is_null() {
        Err(unsafe { GetLastError() })
    } else {
        Ok(Proc(h))
    }
}

/// Reads kernel object names on a worker thread so a handle whose name query blocks (some
/// pipe handles) costs one timeout, not a hang. A stuck worker is abandoned (it keeps its
/// duplicated handle until it unblocks or the tool exits) and a fresh one takes over.
pub struct NameReader {
    tx: Sender<usize>,
    rx: Receiver<Option<String>>,
    timeout: Duration,
    pub timeouts: usize,
}

fn spawn_worker() -> (Sender<usize>, Receiver<Option<String>>) {
    let (tx, work) = channel::<usize>();
    let (done, rx) = channel::<Option<String>>();
    std::thread::spawn(move || {
        while let Ok(h) = work.recv() {
            let name = query_name(h as Handle);
            unsafe { CloseHandle(h as Handle) };
            if done.send(name).is_err() {
                return; // abandoned while we were blocked
            }
        }
    });
    (tx, rx)
}

fn query_name(h: Handle) -> Option<String> {
    let mut len = 1024usize;
    for _ in 0..3 {
        let mut buf = vec![0u64; len / 8];
        let mut ret = 0u32;
        let st = unsafe { NtQueryObject(h, OBJECT_NAME_INFORMATION, buf.as_mut_ptr() as *mut c_void, len as u32, &mut ret) };
        if st == STATUS_INFO_LENGTH_MISMATCH || st == STATUS_BUFFER_OVERFLOW || st == STATUS_BUFFER_TOO_SMALL {
            len = (ret as usize).max(len) + 64;
            continue;
        }
        if st < 0 {
            return None;
        }
        // OBJECT_NAME_INFORMATION = UNICODE_STRING { u16 Length; u16 MaximumLength; PWSTR Buffer }
        let base = buf.as_ptr() as *const u8;
        let bytes = unsafe { *(base as *const u16) } as usize;
        let p = unsafe { *(base.add(8) as *const *const u16) };
        if bytes == 0 || p.is_null() {
            return Some(String::new());
        }
        // Buffer points into our own allocation; bound it before reading.
        let off = (p as usize).wrapping_sub(base as usize);
        if off < 16 || off + bytes > len {
            return None;
        }
        let s = unsafe { std::slice::from_raw_parts(p, bytes / 2) };
        return Some(String::from_utf16_lossy(s));
    }
    None
}

impl NameReader {
    pub fn new(timeout_ms: u64) -> Self {
        let (tx, rx) = spawn_worker();
        NameReader { tx, rx, timeout: Duration::from_millis(timeout_ms), timeouts: 0 }
    }

    /// Duplicates `handle` out of `proc` and reads its name. None on any failure or timeout.
    pub fn name_of(&mut self, proc: &Proc, handle: u64) -> Option<String> {
        let mut dup: Handle = std::ptr::null_mut();
        let ok = unsafe {
            DuplicateHandle(proc.0, handle as Handle, GetCurrentProcess(), &mut dup, 0, 0, DUPLICATE_SAME_ACCESS)
        };
        if ok == 0 {
            return None;
        }
        if self.tx.send(dup as usize).is_err() {
            unsafe { CloseHandle(dup) };
            return None;
        }
        match self.rx.recv_timeout(self.timeout) {
            Ok(n) => n,
            Err(RecvTimeoutError::Timeout) => {
                self.timeouts += 1;
                let (tx, rx) = spawn_worker();
                self.tx = tx;
                self.rx = rx;
                None
            }
            Err(RecvTimeoutError::Disconnected) => {
                let (tx, rx) = spawn_worker();
                self.tx = tx;
                self.rx = rx;
                None
            }
        }
    }
}
