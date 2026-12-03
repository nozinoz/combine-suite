//! One Crate per library: a second start on the same library brings the running window forward and exits (no new copy, no dialog). A named Windows
//! mutex, named after the library folder, is held for the life of the process. Other libraries (test runs with CRATE_LIBRARY_DIR) do not collide.

/// The mutex name for a library folder: case-insensitive, slashes alike, FNV-1a so the name is short and has no odd characters.
pub fn mutex_name(dir: &std::path::Path) -> String {
    let d = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
    let s = d.to_string_lossy().to_lowercase().replace('/', "\\");
    let s = s.trim_start_matches(r"\\?\").trim_end_matches('\\').to_string();
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.bytes() {
        h = (h ^ b as u64).wrapping_mul(0x100000001b3);
    }
    format!("Local\\CrateLibrary-{h:016x}")
}

/// What `claim` found.
pub enum Claim {
    /// this process is the one for the library (keep the value alive)
    First(#[allow(dead_code)] Guard),
    /// another Crate already has it
    Running,
}

/// Holds the mutex until dropped (the end of the process).
pub struct Guard(#[allow(dead_code)] isize);

#[cfg(windows)]
mod win {
    pub type Handle = isize;
    extern "system" {
        pub fn CreateMutexW(attrs: *const u8, initial_owner: i32, name: *const u16) -> Handle;
        pub fn GetLastError() -> u32;
        pub fn EnumWindows(f: extern "system" fn(Handle, isize) -> i32, lparam: isize) -> i32;
        pub fn GetWindowTextW(h: Handle, buf: *mut u16, max: i32) -> i32;
        pub fn IsWindowVisible(h: Handle) -> i32;
        pub fn GetWindowThreadProcessId(h: Handle, pid: *mut u32) -> u32;
        pub fn OpenProcess(access: u32, inherit: i32, pid: u32) -> Handle;
        pub fn QueryFullProcessImageNameW(p: Handle, flags: u32, buf: *mut u16, size: *mut u32) -> i32;
        pub fn CloseHandle(h: Handle) -> i32;
        pub fn IsIconic(h: Handle) -> i32;
        pub fn ShowWindow(h: Handle, cmd: i32) -> i32;
        pub fn SetForegroundWindow(h: Handle) -> i32;
        pub fn GetCurrentProcessId() -> u32;
    }
    pub const ERROR_ALREADY_EXISTS: u32 = 183;
}

/// Take the library's mutex. Ok to run when it cannot be made (the guard then protects nothing, as before).
#[cfg(windows)]
pub fn claim(dir: &std::path::Path) -> Claim {
    let name: Vec<u16> = mutex_name(dir).encode_utf16().chain(Some(0)).collect();
    // SAFETY: a NUL-terminated wide name; the handle is kept for the process
    unsafe {
        let h = win::CreateMutexW(std::ptr::null(), 0, name.as_ptr());
        if h != 0 && win::GetLastError() == win::ERROR_ALREADY_EXISTS {
            win::CloseHandle(h);
            return Claim::Running;
        }
        Claim::First(Guard(h))
    }
}

#[cfg(not(windows))]
pub fn claim(_dir: &std::path::Path) -> Claim {
    Claim::First(Guard(0))
}

/// Bring the running Crate's window forward (restored if minimised). The window is the visible one titled "Crate" that belongs to a process whose exe
/// is named crate*.exe, so a folder called "Crate" in Explorer is not taken for it.
#[cfg(windows)]
pub fn bring_forward() {
    extern "system" fn each(h: win::Handle, found: isize) -> i32 {
        // SAFETY: plain Win32 calls with local buffers of the sizes passed
        unsafe {
            if win::IsWindowVisible(h) == 0 {
                return 1;
            }
            let mut t = [0u16; 16];
            let n = win::GetWindowTextW(h, t.as_mut_ptr(), 16);
            if String::from_utf16_lossy(&t[..n.max(0) as usize]) != "Crate" {
                return 1;
            }
            let mut pid = 0u32;
            win::GetWindowThreadProcessId(h, &mut pid);
            if pid == win::GetCurrentProcessId() {
                return 1;
            }
            let p = win::OpenProcess(0x1000, 0, pid); // PROCESS_QUERY_LIMITED_INFORMATION
            if p == 0 {
                return 1;
            }
            let mut buf = [0u16; 520];
            let mut size = buf.len() as u32;
            let ok = win::QueryFullProcessImageNameW(p, 0, buf.as_mut_ptr(), &mut size) != 0;
            win::CloseHandle(p);
            if ok {
                let path = String::from_utf16_lossy(&buf[..size as usize]);
                let stem = path.rsplit('\\').next().unwrap_or("").to_lowercase();
                if stem.starts_with("crate") && stem.ends_with(".exe") {
                    *(found as *mut win::Handle) = h;
                    return 0;
                }
            }
            1
        }
    }
    let mut found: win::Handle = 0;
    // SAFETY: `found` outlives the call
    unsafe {
        win::EnumWindows(each, &mut found as *mut win::Handle as isize);
        if found != 0 {
            if win::IsIconic(found) != 0 {
                win::ShowWindow(found, 9); // SW_RESTORE
            }
            win::SetForegroundWindow(found);
        }
    }
}

#[cfg(not(windows))]
pub fn bring_forward() {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_name_follows_the_library_not_its_spelling() {
        let a = mutex_name(std::path::Path::new(r"C:\CrateLibrary-x\"));
        assert_eq!(a, mutex_name(std::path::Path::new("c:/cratelibrary-x")));
        assert_ne!(a, mutex_name(std::path::Path::new(r"C:\Other")));
    }

    #[cfg(windows)]
    #[test]
    fn a_second_claim_on_the_same_library_finds_it_running_and_another_library_does_not() {
        let d = std::env::temp_dir().join(format!("crate-single-test-{}", std::process::id()));
        let first = claim(&d);
        assert!(matches!(first, Claim::First(_)));
        assert!(matches!(claim(&d), Claim::Running));
        assert!(matches!(claim(&d.join("other")), Claim::First(_)));
    }
}
