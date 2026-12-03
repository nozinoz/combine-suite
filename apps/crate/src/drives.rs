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
pub fn sticks() -> Vec<Stick> {
    use std::os::windows::ffi::OsStrExt;
    extern "system" {
        fn GetLogicalDrives() -> u32;
        fn GetDriveTypeW(root: *const u16) -> u32;
        fn GetVolumeInformationW(root: *const u16, name: *mut u16, name_len: u32, serial: *mut u32, max_comp: *mut u32, flags: *mut u32, fs: *mut u16, fs_len: u32) -> i32;
        fn GetDiskFreeSpaceExW(dir: *const u16, free_to_caller: *mut u64, total: *mut u64, total_free: *mut u64) -> i32;
    }
    const DRIVE_REMOVABLE: u32 = 2;
    let text = |b: &[u16]| String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(b.len())]);
    let mut out = Vec::new();
    // SAFETY: the calls only read the drive information into the buffers given, which have the sizes passed along.
    let mask = unsafe { GetLogicalDrives() };
    for i in 0..26u32 {
        if mask & (1 << i) == 0 {
            continue;
        }
        let root = format!("{}:\\", (b'A' + i as u8) as char);
        let w: Vec<u16> = std::ffi::OsStr::new(&root).encode_wide().chain(Some(0)).collect();
        if unsafe { GetDriveTypeW(w.as_ptr()) } != DRIVE_REMOVABLE {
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
        assert_eq!(Stick { label: String::new(), ..s.clone() }.line(), "E:\\ (exFAT, 18 GB free)");
        assert_eq!(free_text(640 << 20), "640 MB");
    }

    #[test]
    fn listing_the_sticks_does_not_fail() {
        // whatever is plugged in: each has a root and a file system
        for s in sticks() {
            assert!(s.root.ends_with(":\\") && !s.fs.is_empty());
        }
    }
}
