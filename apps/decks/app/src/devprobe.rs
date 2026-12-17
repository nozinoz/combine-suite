//! Read-only questions to Windows about the user's gear and the laptop (HV-046, HV-049): the USB
//! devices of a vendor and product with their driver and revision (SetupAPI, the same properties
//! Device Manager shows), the open pipes of a device as its hub driver keeps them (no request goes
//! to the device or its driver), and the active power plan's settings (powrprof). Nothing here
//! changes a setting, and nothing opens the audio or controller side of a driver.

/// The Xone:DB2's USB id (as syscheck.rs), and the Kontrol X1 MK1's.
pub const DB2_VID: u16 = 0x0A4A;
pub const DB2_PID: u16 = 0xFFD2;
pub const X1_VID: u16 = 0x17CC;
pub const X1_PID: u16 = 0x2305;

/// One USB device (not its interfaces): what Device Manager says about it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UsbDev {
    /// `USB\VID_0A4A&PID_FFD2\NO_SERIAL_NUMBER`
    pub instance: String,
    /// The revision in its hardware id (`REV_0200`: bcdDevice 0x0200).
    pub rev: Option<u16>,
    pub driver_version: Option<String>,
    pub driver_provider: Option<String>,
    /// Device Manager's problem code (0 = working properly).
    pub problem: u32,
    /// The port on its hub, and the hub's instance id (for `open_pipes`).
    pub port: Option<u32>,
    pub parent: Option<String>,
}

/// The revision in a hardware id: `USB\VID_0A4A&PID_FFD2&REV_0200` → 0x0200.
pub fn rev_of(hardware_id: &str) -> Option<u16> {
    let up = hardware_id.to_ascii_uppercase();
    let i = up.find("&REV_")?;
    u16::from_str_radix(up.get(i + 5..i + 9)?, 16).ok()
}

/// Is an instance id the device `vid:pid` itself (not one of its interfaces, `&MI_xx`)?
pub fn is_device(instance: &str, vid: u16, pid: u16) -> bool {
    let up = instance.to_ascii_uppercase();
    up.starts_with(&format!("USB\\VID_{vid:04X}&PID_{pid:04X}\\"))
}

/// A pipe the device has open: endpoint address and transfer type (0 control, 1 isochronous,
/// 2 bulk, 3 interrupt).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pipe {
    pub endpoint: u8,
    pub kind: u8,
}

/// What a device's hub keeps about it (IOCTL_USB_GET_NODE_CONNECTION_INFORMATION_EX).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Connection {
    pub bcd_device: u16,
    pub pipes: Vec<Pipe>,
}

/// The reply of IOCTL_USB_GET_NODE_CONNECTION_INFORMATION_EX (packed: the device descriptor at 4,
/// the number of open pipes at 27, an 11-byte USB_PIPE_INFO each from 35).
pub fn parse_connection(buf: &[u8]) -> Option<Connection> {
    let u16_at = |i: usize| Some(u16::from_le_bytes([*buf.get(i)?, *buf.get(i + 1)?]));
    let bcd_device = u16_at(4 + 12)?;
    let n = u32::from_le_bytes(buf.get(27..31)?.try_into().ok()?) as usize;
    let pipes = (0..n.min(64))
        .filter_map(|k| {
            let e = buf.get(35 + k * 11..35 + k * 11 + 7)?;
            Some(Pipe { endpoint: e[2], kind: e[3] & 3 })
        })
        .collect();
    Some(Connection { bcd_device, pipes })
}

/// The hub's device interface path for a hub instance id.
pub fn hub_path(parent: &str) -> String {
    format!("\\\\?\\{}#{{f18a0e88-c30c-11d0-8815-00a0c906bed8}}", parent.replace('\\', "#"))
}

/// The active power plan and the settings that can end a set, for the power source in use.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Power {
    pub plan: String,
    pub plan_guid: String,
    /// Windows 11's power mode over the plan ("Best performance" ...); None when not known.
    pub overlay_guid: Option<String>,
    pub on_ac: bool,
    /// For the source in use: USB selective suspend (1 = enabled), sleep, hibernate and screen-off
    /// after (seconds, 0 = never), lid close action (0 nothing, 1 sleep, 2 hibernate, 3 shut down).
    pub usb_suspend: Option<u32>,
    pub sleep_s: Option<u32>,
    pub hibernate_s: Option<u32>,
    pub screen_s: Option<u32>,
    pub lid: Option<u32>,
}

#[cfg(test)]
pub const PLAN_BALANCED: &str = "381b4222-f694-41f0-9685-ff5bb260df2e";
pub const PLAN_HIGH: &str = "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c";
pub const PLAN_ULTIMATE: &str = "e9a42b02-d5df-448d-aa00-03f14749eb61";
pub const OVERLAY_BEST: &str = "ded574b5-45a0-4f42-8737-46345c09c238";
pub const OVERLAY_SAVER: &str = "961cc777-2547-4f9d-8174-7d86181b8a7a";

#[cfg(windows)]
mod win {
    use super::*;

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    pub struct Guid {
        pub d1: u32,
        pub d2: u16,
        pub d3: u16,
        pub d4: [u8; 8],
    }
    impl Guid {
        pub const fn new(d1: u32, d2: u16, d3: u16, d4: [u8; 8]) -> Guid {
            Guid { d1, d2, d3, d4 }
        }
        pub fn text(&self) -> String {
            let d = self.d4;
            format!("{:08x}-{:04x}-{:04x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}", self.d1, self.d2, self.d3, d[0], d[1], d[2], d[3], d[4], d[5], d[6], d[7])
        }
    }
    #[repr(C)]
    struct DevPropKey {
        fmtid: Guid,
        pid: u32,
    }
    #[repr(C)]
    struct DevInfoData {
        cb_size: u32,
        class: Guid,
        dev_inst: u32,
        reserved: usize,
    }

    const DRIVER: Guid = Guid::new(0xa8b865dd, 0x2e3d, 0x4094, [0xad, 0x97, 0xe5, 0x93, 0xa7, 0x0c, 0x75, 0xd6]);
    const DEVICE: Guid = Guid::new(0x4340a6c5, 0x93fa, 0x4706, [0x97, 0x2c, 0x7b, 0x64, 0x80, 0x08, 0xa5, 0xa7]);
    const BASIC: Guid = Guid::new(0xa45c254e, 0xdf1c, 0x4efd, [0x80, 0x20, 0x67, 0xd1, 0x46, 0xa8, 0x50, 0xe0]);
    const DIGCF_PRESENT: u32 = 2;
    const DIGCF_ALLCLASSES: u32 = 4;

    // db2.rs and sys.rs declare SetupDiGetClassDevsW, SetupDiEnumDeviceInfo and
    // SetupDiGetDeviceInstanceIdW with their own pointer types: these three are looked up at run
    // time (`setupapi`) rather than declared a second time
    #[link(name = "setupapi")]
    unsafe extern "system" {
        fn SetupDiGetDevicePropertyW(set: isize, info: *mut DevInfoData, key: *const DevPropKey, ty: *mut u32, buf: *mut u8, size: u32, required: *mut u32, flags: u32) -> i32;
        fn SetupDiDestroyDeviceInfoList(set: isize) -> i32;
    }
    type ClassDevs = unsafe extern "system" fn(*const Guid, *const u16, isize, u32) -> isize;
    type EnumInfo = unsafe extern "system" fn(isize, u32, *mut DevInfoData) -> i32;
    type InstanceId = unsafe extern "system" fn(isize, *mut DevInfoData, *mut u16, u32, *mut u32) -> i32;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateFileW(name: *const u16, access: u32, share: u32, security: *mut u8, disposition: u32, flags: u32, template: isize) -> isize;
        fn DeviceIoControl(h: isize, code: u32, inb: *mut u8, inn: u32, outb: *mut u8, outn: u32, ret: *mut u32, ov: *mut u8) -> i32;
        fn GetLastError() -> u32;
        fn LoadLibraryW(name: *const u16) -> isize;
        fn GetProcAddress(module: isize, name: *const u8) -> usize;
        fn LocalFree(mem: *mut u8) -> isize;
    }
    use crate::win_ffi::close_handle as CloseHandle;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }
    fn utf16z(b: &[u8]) -> String {
        let w: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        let n = w.iter().position(|&c| c == 0).unwrap_or(w.len());
        String::from_utf16_lossy(&w[..n])
    }

    /// One property's raw bytes (None when the device has none).
    unsafe fn prop(set: isize, info: *mut DevInfoData, fmtid: Guid, pid: u32) -> Option<Vec<u8>> {
        let key = DevPropKey { fmtid, pid };
        let mut buf = vec![0u8; 2048];
        let (mut ty, mut need) = (0u32, 0u32);
        // SAFETY (caller): `set` and `info` come from SetupDiEnumDeviceInfo; the buffer is sized.
        let ok = unsafe { SetupDiGetDevicePropertyW(set, info, &key, &mut ty, buf.as_mut_ptr(), buf.len() as u32, &mut need, 0) } != 0;
        ok.then(|| {
            buf.truncate(need as usize);
            buf
        })
    }

    pub fn usb_devices(vid: u16, pid: u16) -> Vec<UsbDev> {
        let mut out = Vec::new();
        let usb = wide("USB");
        let (Some(a), Some(b), Some(c)) = (proc_of("setupapi.dll", "SetupDiGetClassDevsW"), proc_of("setupapi.dll", "SetupDiEnumDeviceInfo"), proc_of("setupapi.dll", "SetupDiGetDeviceInstanceIdW")) else {
            return out;
        };
        // SAFETY: SetupAPI enumeration with sized buffers; the list is destroyed before return. The
        // three pointers are those exports, with their documented signatures.
        unsafe {
            let (class_devs, enum_info, instance_id) = (std::mem::transmute::<usize, ClassDevs>(a), std::mem::transmute::<usize, EnumInfo>(b), std::mem::transmute::<usize, InstanceId>(c));
            let set = class_devs(std::ptr::null(), usb.as_ptr(), 0, DIGCF_PRESENT | DIGCF_ALLCLASSES);
            if set == -1 {
                return out;
            }
            for i in 0..512 {
                let mut d = DevInfoData { cb_size: std::mem::size_of::<DevInfoData>() as u32, class: Guid::default(), dev_inst: 0, reserved: 0 };
                if enum_info(set, i, &mut d) == 0 {
                    break;
                }
                let mut id = vec![0u16; 512];
                let mut need = 0u32;
                if instance_id(set, &mut d, id.as_mut_ptr(), id.len() as u32, &mut need) == 0 {
                    continue;
                }
                let n = id.iter().position(|&c| c == 0).unwrap_or(id.len());
                let instance = String::from_utf16_lossy(&id[..n]);
                if !is_device(&instance, vid, pid) {
                    continue;
                }
                let dp: *mut DevInfoData = &mut d;
                let text = |g: Guid, p: u32| prop(set, dp, g, p).map(|b| utf16z(&b)).filter(|s| !s.is_empty());
                let dword = |g: Guid, p: u32| prop(set, dp, g, p).and_then(|b| Some(u32::from_le_bytes(b.get(..4)?.try_into().ok()?)));
                // hardware ids: a list of strings, the first with the revision
                let rev = prop(set, dp, BASIC, 3).and_then(|b| {
                    let all = {
                        let w: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
                        String::from_utf16_lossy(&w)
                    };
                    all.split('\0').find_map(rev_of)
                });
                out.push(UsbDev {
                    instance,
                    rev,
                    driver_version: text(DRIVER, 3),
                    driver_provider: text(DRIVER, 9),
                    problem: dword(DEVICE, 3).unwrap_or(0),
                    port: dword(BASIC, 30),
                    parent: text(DEVICE, 8),
                });
            }
            SetupDiDestroyDeviceInfoList(set);
        }
        out
    }

    pub fn open_pipes(dev: &UsbDev) -> Result<Connection, String> {
        let (Some(parent), Some(port)) = (dev.parent.as_deref(), dev.port) else {
            return Err("its hub and port are not known".into());
        };
        const GENERIC_WRITE: u32 = 0x4000_0000;
        const FILE_SHARE_WRITE: u32 = 2;
        const OPEN_EXISTING: u32 = 3;
        const IOCTL_USB_GET_NODE_CONNECTION_INFORMATION_EX: u32 = 0x220448;
        let name = wide(&hub_path(parent));
        // SAFETY: a NUL-terminated name; the IOCTL gets one sized buffer in and out; the handle
        // is closed on every path.
        unsafe {
            let h = CreateFileW(name.as_ptr(), GENERIC_WRITE, FILE_SHARE_WRITE, std::ptr::null_mut(), OPEN_EXISTING, 0, 0);
            if h == -1 {
                return Err(format!("could not open its hub (error {})", GetLastError()));
            }
            let mut buf = vec![0u8; 4096];
            buf[..4].copy_from_slice(&port.to_le_bytes());
            let mut ret = 0u32;
            let ok = DeviceIoControl(h, IOCTL_USB_GET_NODE_CONNECTION_INFORMATION_EX, buf.as_mut_ptr(), buf.len() as u32, buf.as_mut_ptr(), buf.len() as u32, &mut ret, std::ptr::null_mut()) != 0;
            let err = GetLastError();
            CloseHandle(h);
            if !ok {
                return Err(format!("its hub did not answer (error {err})"));
            }
            buf.truncate(ret as usize);
            parse_connection(&buf).ok_or_else(|| "its hub's answer was too short".to_string())
        }
    }

    type ActiveScheme = unsafe extern "system" fn(isize, *mut *mut Guid) -> u32;
    type FriendlyName = unsafe extern "system" fn(isize, *const Guid, *const Guid, *const Guid, *mut u8, *mut u32) -> u32;
    type ReadIndex = unsafe extern "system" fn(isize, *const Guid, *const Guid, *const Guid, *mut u32) -> u32;
    type Overlay = unsafe extern "system" fn(*mut Guid) -> u32;

    const SUB_USB: Guid = Guid::new(0x2a737441, 0x1930, 0x4402, [0x8d, 0x77, 0xb2, 0xbe, 0xbb, 0xa3, 0x08, 0xa3]);
    const USB_SUSPEND: Guid = Guid::new(0x48e6b7a6, 0x50f5, 0x4782, [0xa5, 0xd4, 0x53, 0xbb, 0x8f, 0x07, 0xe2, 0x26]);
    const SUB_SLEEP: Guid = Guid::new(0x238c9fa8, 0x0aad, 0x41ed, [0x83, 0xf4, 0x97, 0xbe, 0x24, 0x2c, 0x8f, 0x20]);
    const STANDBY_IDLE: Guid = Guid::new(0x29f6c1db, 0x86da, 0x48c5, [0x9f, 0xdb, 0xf2, 0xb6, 0x7b, 0x1f, 0x44, 0xda]);
    const HIBERNATE_IDLE: Guid = Guid::new(0x9d7815a6, 0x7ee4, 0x497e, [0x88, 0x88, 0x51, 0x5a, 0x05, 0xf0, 0x23, 0x64]);
    const SUB_VIDEO: Guid = Guid::new(0x7516b95f, 0xf776, 0x4464, [0x8c, 0x53, 0x06, 0x16, 0x7f, 0x40, 0xcc, 0x99]);
    const VIDEO_IDLE: Guid = Guid::new(0x3c0bc021, 0xc8a8, 0x4e07, [0xa9, 0x73, 0x6b, 0x14, 0xcb, 0xcb, 0x2b, 0x7e]);
    const SUB_BUTTONS: Guid = Guid::new(0x4f971e89, 0xeebd, 0x4455, [0xa8, 0xde, 0x9e, 0x59, 0x04, 0x0e, 0x73, 0x47]);
    const LID_ACTION: Guid = Guid::new(0x5ca83367, 0x6e45, 0x459f, [0xa2, 0x7b, 0x47, 0x6b, 0x1d, 0x01, 0xc9, 0x36]);

    /// powrprof's functions, looked up at run time (no import library needed).
    fn powrprof(name: &str) -> Option<usize> {
        proc_of("powrprof.dll", name)
    }

    /// A system DLL's export, looked up at run time.
    fn proc_of(dll: &str, name: &str) -> Option<usize> {
        let dll = wide(dll);
        let sym: Vec<u8> = name.bytes().chain(Some(0)).collect();
        // SAFETY: a system DLL by name, and a NUL-terminated symbol name.
        unsafe {
            let m = LoadLibraryW(dll.as_ptr());
            if m == 0 {
                return None;
            }
            let f = GetProcAddress(m, sym.as_ptr());
            (f != 0).then_some(f)
        }
    }

    pub fn power() -> Option<Power> {
        // SAFETY: each pointer is the documented signature of the named powrprof export.
        unsafe {
            let active: ActiveScheme = std::mem::transmute::<usize, ActiveScheme>(powrprof("PowerGetActiveScheme")?);
            let friendly: FriendlyName = std::mem::transmute::<usize, FriendlyName>(powrprof("PowerReadFriendlyName")?);
            let ac: ReadIndex = std::mem::transmute::<usize, ReadIndex>(powrprof("PowerReadACValueIndex")?);
            let dc: ReadIndex = std::mem::transmute::<usize, ReadIndex>(powrprof("PowerReadDCValueIndex")?);
            let mut p: *mut Guid = std::ptr::null_mut();
            if active(0, &mut p) != 0 || p.is_null() {
                return None;
            }
            let scheme = *p;
            LocalFree(p.cast());
            let mut name = vec![0u8; 512];
            let mut size = name.len() as u32;
            let plan = if friendly(0, &scheme, std::ptr::null(), std::ptr::null(), name.as_mut_ptr(), &mut size) == 0 { utf16z(&name[..(size as usize).min(name.len())]) } else { String::new() };
            let on_ac = crate::sys::battery().is_none_or(|b| b.ac);
            let read = |sub: &Guid, set: &Guid| {
                let mut v = 0u32;
                let r = if on_ac { ac(0, &scheme, sub, set, &mut v) } else { dc(0, &scheme, sub, set, &mut v) };
                (r == 0).then_some(v)
            };
            let overlay_guid = powrprof("PowerGetEffectiveOverlayScheme").and_then(|f| {
                let f: Overlay = std::mem::transmute::<usize, Overlay>(f);
                let mut g = Guid::default();
                (f(&mut g) == 0).then(|| g.text())
            });
            Some(Power {
                plan,
                plan_guid: scheme.text(),
                overlay_guid,
                on_ac,
                usb_suspend: read(&SUB_USB, &USB_SUSPEND),
                sleep_s: read(&SUB_SLEEP, &STANDBY_IDLE),
                hibernate_s: read(&SUB_SLEEP, &HIBERNATE_IDLE),
                screen_s: read(&SUB_VIDEO, &VIDEO_IDLE),
                lid: read(&SUB_BUTTONS, &LID_ACTION),
            })
        }
    }
}

/// The USB devices `vid:pid` that are plugged in now.
pub fn usb_devices(vid: u16, pid: u16) -> Vec<UsbDev> {
    #[cfg(windows)]
    return win::usb_devices(vid, pid);
    #[cfg(not(windows))]
    {
        let _ = (vid, pid);
        Vec::new()
    }
}

/// The device's open pipes and revision as its hub driver keeps them. The hub answers from what it
/// stored when the device was set up: nothing is sent to the device or to its own driver.
pub fn open_pipes(dev: &UsbDev) -> Result<Connection, String> {
    #[cfg(windows)]
    return win::open_pipes(dev);
    #[cfg(not(windows))]
    {
        let _ = dev;
        Err("not on this platform".into())
    }
}

/// The active power plan and its settings (read only).
pub fn power() -> Option<Power> {
    #[cfg(windows)]
    return win::power();
    #[cfg(not(windows))]
    None
}

/// The serial of an X1 from its instance id (`USB\VID_17CC&PID_2305\SN-KOQMMTS7_____`).
pub fn x1_serial(instance: &str) -> Option<String> {
    crate::x1::serial_of_path(&instance.replace('\\', "#"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hardware_ids_and_instance_ids() {
        assert_eq!(rev_of("USB\\VID_0A4A&PID_FFD2&REV_0200"), Some(0x0200));
        assert_eq!(rev_of("usb\\vid_17cc&pid_2305&rev_0123"), Some(0x0123));
        assert_eq!(rev_of("USB\\VID_0A4A&PID_FFD2"), None);
        assert!(is_device("USB\\VID_0A4A&PID_FFD2\\NO_SERIAL_NUMBER", 0x0A4A, 0xFFD2));
        assert!(!is_device("USB\\VID_0A4A&PID_FFD2&MI_00\\7&1&0", 0x0A4A, 0xFFD2));
        assert!(!is_device("USB\\VID_17CC&PID_2305\\SN-X", 0x0A4A, 0xFFD2));
        assert_eq!(x1_serial("USB\\VID_17CC&PID_2305\\SN-KOQMMTS7_____").as_deref(), Some("KOQMMTS7"));
        assert_eq!(hub_path("USB\\ROOT_HUB30\\4&29c6d19a&0&0"), "\\\\?\\USB#ROOT_HUB30#4&29c6d19a&0&0#{f18a0e88-c30c-11d0-8815-00a0c906bed8}");
    }

    #[test]
    fn the_hubs_answer_gives_the_revision_and_the_pipe_types() {
        // the DB2 on audio firmware 1.2.0: bcdDevice 0200, EP 0x05 and 0x86 interrupt, 0x02 isoc
        let mut b = vec![0u8; 35 + 3 * 11];
        b[4 + 12..4 + 14].copy_from_slice(&0x0200u16.to_le_bytes());
        b[27..31].copy_from_slice(&3u32.to_le_bytes());
        for (k, (ep, attr)) in [(0x05u8, 3u8), (0x86, 3), (0x02, 1)].into_iter().enumerate() {
            let o = 35 + k * 11;
            b[o] = 7;
            b[o + 1] = 5;
            b[o + 2] = ep;
            b[o + 3] = attr;
        }
        let c = parse_connection(&b).unwrap();
        assert_eq!(c.bcd_device, 0x0200);
        assert_eq!(c.pipes, vec![Pipe { endpoint: 0x05, kind: 3 }, Pipe { endpoint: 0x86, kind: 3 }, Pipe { endpoint: 0x02, kind: 1 }]);
        assert_eq!(parse_connection(&b[..20]), None);
    }

    #[test]
    fn the_probes_run_on_this_pc() {
        // read only; whatever is plugged in here
        for d in usb_devices(0x0A4A, 0xFFD2).iter().chain(usb_devices(0x17CC, 0x2305).iter()) {
            assert!(!d.instance.is_empty());
            println!("{d:?}: {:?}", open_pipes(d));
        }
        // any USB device of this PC is found again with its driver
        let ids = crate::sys::usb_instance_ids().unwrap_or_default();
        let hex = |s: &str, k: &str| s.find(k).and_then(|i| u16::from_str_radix(s.get(i + k.len()..i + k.len() + 4)?, 16).ok());
        if let Some((vid, pid)) = ids.iter().map(|s| s.to_ascii_uppercase()).find(|s| s.starts_with("USB\\VID_") && !s.contains("&MI_")).and_then(|s| Some((hex(&s, "VID_")?, hex(&s, "PID_")?))) {
            let found = usb_devices(vid, pid);
            println!("{vid:04x}:{pid:04x}: {found:?}: {:?}", found.first().map(open_pipes));
            assert!(!found.is_empty());
        }
        println!("{:?}", power());
        #[cfg(windows)]
        assert!(power().is_some_and(|p| p.plan_guid.len() == 36), "{:?}", power());
    }
}
