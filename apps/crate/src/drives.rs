//! The USB sticks (removable drives) this computer has, with their volume label, file system and free space: the "USB stick" choice of the Export
//! page. Only read; nothing is written to a drive here.

#[derive(Clone, Debug, PartialEq)]
pub struct Stick {
    /// "E:\"
    pub root: String,
    pub label: String,
    pub fs: String,
    pub free: u64,
}

impl Stick {
    /// "E:\ Gig stick (exFAT, 18 GB free)": the drive, its label, then its file system and free space.
    pub fn line(&self) -> String {
        let name = if self.label.is_empty() { self.root.clone() } else { format!("{} {}", self.root, self.label) };
        format!("{name} ({}, {} free)", self.fs, free_text(self.free))
    }

    pub fn is_ntfs(&self) -> bool {
        self.fs.eq_ignore_ascii_case("NTFS")
    }
}

/// "18 GB", "640 MB": whole numbers, as the board writes the free space.
pub fn free_text(b: u64) -> String {
    let (gb, mb) = (1u64 << 30, 1u64 << 20);
    if b >= gb {
        format!("{} GB", (b + gb / 2) / gb)
    } else {
        format!("{} MB", (b + mb / 2) / mb)
    }
}

#[cfg(windows)]
fn parse_storage_bus_type(buf: &[u8]) -> Option<u32> {
    if buf.len() < 32 {
        return None;
    }
    Some(u32::from_le_bytes([buf[28], buf[29], buf[30], buf[31]]))
}

#[cfg(windows)]
fn is_usb_bus_drive(letter: char) -> bool {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;
    #[repr(C)]
    struct StoragePropertyQuery {
        property_id: u32,
        query_type: u32,
        additional_parameters: [u8; 1],
    }
    extern "system" {
        fn CreateFileW(
            name: *const u16,
            desired_access: u32,
            share_mode: u32,
            security: *mut c_void,
            creation: u32,
            flags: u32,
            template: *mut c_void,
        ) -> *mut c_void;
        fn DeviceIoControl(
            device: *mut c_void,
            io_control_code: u32,
            in_buf: *const c_void,
            in_size: u32,
            out_buf: *mut c_void,
            out_size: u32,
            bytes_returned: *mut u32,
            overlapped: *mut c_void,
        ) -> i32;
        fn CloseHandle(handle: isize) -> i32;
    }
    const FILE_SHARE_READ: u32 = 1;
    const FILE_SHARE_WRITE: u32 = 2;
    const OPEN_EXISTING: u32 = 3;
    const IOCTL_STORAGE_QUERY_PROPERTY: u32 = 0x002D_1400;
    const BUS_TYPE_USB: u32 = 7;

    let dev_path = format!(r"\\.\{letter}:");
    let w: Vec<u16> = std::ffi::OsStr::new(&dev_path).encode_wide().chain(Some(0)).collect();
    let h = unsafe {
        CreateFileW(
            w.as_ptr(),
            0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            std::ptr::null_mut(),
            OPEN_EXISTING,
            0,
            std::ptr::null_mut(),
        )
    };
    if h.is_null() || h as isize == -1 {
        return false;
    }
    let query = StoragePropertyQuery {
        property_id: 0,
        query_type: 0,
        additional_parameters: [0],
    };
    let mut buf = [0u8; 512];
    let mut returned = 0u32;
    let ok = unsafe {
        DeviceIoControl(
            h,
            IOCTL_STORAGE_QUERY_PROPERTY,
            (&query as *const StoragePropertyQuery).cast(),
            std::mem::size_of::<StoragePropertyQuery>() as u32,
            buf.as_mut_ptr().cast(),
            buf.len() as u32,
            &mut returned,
            std::ptr::null_mut(),
        )
    };
    unsafe {
        CloseHandle(h as isize);
    }
    ok != 0 && parse_storage_bus_type(&buf[..returned as usize]) == Some(BUS_TYPE_USB)
}

#[cfg(windows)]
pub fn sticks() -> Vec<Stick> {
    use std::os::windows::ffi::OsStrExt;
    extern "system" {
        fn GetLogicalDrives() -> u32;
        fn GetDriveTypeW(root: *const u16) -> u32;
        fn GetVolumeInformationW(root: *const u16, name: *mut u16, name_len: u32, serial: *mut u32, max_comp: *mut u32, flags: *mut u32, fs: *mut u16, fs_len: u32) -> i32;
        fn GetDiskFreeSpaceExW(dir: *const u16, free_to_caller: *mut u64, total: *mut u64, total_free: *mut u64) -> i32;
    }
    const DRIVE_REMOVABLE: u32 = 2;
    const DRIVE_FIXED: u32 = 3;
    let sys_drive = std::env::var("SystemDrive")
        .unwrap_or_else(|_| "C:".to_string())
        .chars()
        .next()
        .map(|c| c.to_ascii_uppercase());
    let text = |b: &[u16]| String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(b.len())]);
    let mut out = Vec::new();
    // SAFETY: the calls only read the drive information into the buffers given, which have the sizes passed along.
    let mask = unsafe { GetLogicalDrives() };
    for i in 0..26u32 {
        if mask & (1 << i) == 0 {
            continue;
        }
        let letter = (b'A' + i as u8) as char;
        let root = format!("{letter}:\\");
        let w: Vec<u16> = std::ffi::OsStr::new(&root).encode_wide().chain(Some(0)).collect();
        let dtype = unsafe { GetDriveTypeW(w.as_ptr()) };
        let include = match dtype {
            DRIVE_REMOVABLE => true,
            DRIVE_FIXED => sys_drive != Some(letter) && is_usb_bus_drive(letter),
            _ => false,
        };
        if !include {
            continue;
        }
        let (mut name, mut fs) = ([0u16; 262], [0u16; 64]);
        let ok = unsafe { GetVolumeInformationW(w.as_ptr(), name.as_mut_ptr(), 262, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), fs.as_mut_ptr(), 64) };
        // a card reader with nothing in it has no volume: it is not a stick
        if ok == 0 {
            continue;
        }
        let mut free = 0u64;
        let (mut a, mut b) = (0u64, 0u64);
        if unsafe { GetDiskFreeSpaceExW(w.as_ptr(), &mut a, &mut b, &mut free) } == 0 {
            free = 0;
        }
        out.push(Stick { root, label: text(&name), fs: text(&fs), free: a.max(free) });
    }
    out
}

#[cfg(not(windows))]
pub fn sticks() -> Vec<Stick> {
    // shortcut: no drive listing on other systems, upgrade when Crate runs there
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stick_reads_as_the_board_writes_it() {
        let s = Stick { root: "E:\\".into(), label: "Gig stick".into(), fs: "exFAT".into(), free: 18 << 30 };
        assert_eq!(s.line(), "E:\\ Gig stick (exFAT, 18 GB free)");
        assert!(!s.is_ntfs());
        assert!(Stick { fs: "NTFS".into(), ..s.clone() }.is_ntfs());
        assert_eq!(Stick { label: String::new(), ..s.clone() }.line(), "E:\\ (exFAT, 18 GB free)");
        assert_eq!(free_text(640 << 20), "640 MB");
    }

    #[cfg(windows)]
    #[test]
    fn storage_bus_type_parser_detects_usb() {
        let mut buf = [0u8; 40];
        buf[28..32].copy_from_slice(&7u32.to_le_bytes());
        assert_eq!(parse_storage_bus_type(&buf), Some(7));
        assert_eq!(parse_storage_bus_type(&buf[..16]), None);
    }

    #[test]
    fn listing_the_sticks_does_not_fail() {
        // whatever is plugged in: each has a root and a file system
        for s in sticks() {
            assert!(s.root.ends_with(":\\") && !s.fs.is_empty());
        }
    }
}
