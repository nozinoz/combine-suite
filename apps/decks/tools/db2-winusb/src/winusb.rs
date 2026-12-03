//! The real transport: WinUSB through raw Win32. Only used by `db2-winusb run ... --armed`.
//!
//! winusb.dll, setupapi.dll and avrt.dll are loaded at run time (LoadLibraryW/GetProcAddress),
//! so building and testing the crate needs nothing beyond kernel32.
//!
//! Open path: find the DB2's device-level interface (default: the generic USB device interface
//! class, or the DeviceInterfaceGUID the WinUSB INF registered), refuse unless the bound service
//! is WinUSB, CreateFile (overlapped), WinUsb_Initialize (interface 0),
//! WinUsb_GetAssociatedInterface (interface 1), one I/O completion port for both. Pipe 0 gets a
//! 500 ms timeout so every control request is bounded; auto-suspend is switched off; RAW_IO is
//! set on EP 0x86 once alt 1 is selected. EP 0x02, 0x83 and 0x04 are never opened.

use crate::protocol::*;
use crate::usb::{Completion, Status, Usb, UsbError};
use std::collections::HashMap;
use std::ffi::c_void;
use std::ptr::{null, null_mut};

type Handle = *mut c_void;
type Bool = i32;
const INVALID_HANDLE_VALUE: Handle = -1isize as Handle;

const GENERIC_READ: u32 = 0x8000_0000;
const GENERIC_WRITE: u32 = 0x4000_0000;
const FILE_SHARE_READ: u32 = 1;
const FILE_SHARE_WRITE: u32 = 2;
const OPEN_EXISTING: u32 = 3;
const FILE_ATTRIBUTE_NORMAL: u32 = 0x80;
const FILE_FLAG_OVERLAPPED: u32 = 0x4000_0000;

const ERROR_GEN_FAILURE: u32 = 31;
const ERROR_BAD_COMMAND: u32 = 22;
const ERROR_INVALID_PARAMETER: u32 = 87;
const ERROR_SEM_TIMEOUT: u32 = 121;
const ERROR_OPERATION_ABORTED: u32 = 995;
const ERROR_IO_PENDING: u32 = 997;
const ERROR_DEVICE_NOT_CONNECTED: u32 = 1167;
const ERROR_NO_MORE_ITEMS: u32 = 259;

const DIGCF_PRESENT: u32 = 0x2;
const DIGCF_DEVICEINTERFACE: u32 = 0x10;
const SPDRP_SERVICE: u32 = 0x4;

// WinUSB policies
const PIPE_TRANSFER_TIMEOUT: u32 = 0x03;
const RAW_IO: u32 = 0x07;
const AUTO_SUSPEND: u32 = 0x81;

/// GUID_DEVINTERFACE_USB_DEVICE: every USB device registers it, whatever its driver.
pub const GUID_USB_DEVICE: &str = "{A5DCBF10-6530-11D2-901F-00C04FB951ED}";

#[repr(C)]
#[derive(Clone, Copy)]
struct Guid {
    d1: u32,
    d2: u16,
    d3: u16,
    d4: [u8; 8],
}

#[repr(C)]
struct Overlapped {
    internal: usize,
    internal_high: usize,
    offset: u32,
    offset_high: u32,
    h_event: Handle,
}

#[repr(C, packed)]
#[derive(Clone, Copy)]
struct SetupPacket {
    request_type: u8,
    request: u8,
    value: u16,
    index: u16,
    length: u16,
}

#[repr(C)]
struct SpDeviceInterfaceData {
    cb_size: u32,
    guid: Guid,
    flags: u32,
    reserved: usize,
}

#[repr(C)]
struct SpDevinfoData {
    cb_size: u32,
    class_guid: Guid,
    dev_inst: u32,
    reserved: usize,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateFileW(name: *const u16, access: u32, share: u32, sa: *mut c_void, disp: u32, flags: u32, template: Handle) -> Handle;
    fn CloseHandle(h: Handle) -> Bool;
    fn CreateIoCompletionPort(file: Handle, existing: Handle, key: usize, threads: u32) -> Handle;
    fn GetQueuedCompletionStatus(port: Handle, bytes: *mut u32, key: *mut usize, ov: *mut *mut Overlapped, ms: u32) -> Bool;
    fn GetLastError() -> u32;
    fn QueryPerformanceCounter(c: *mut i64) -> Bool;
    fn QueryPerformanceFrequency(f: *mut i64) -> Bool;
    fn Sleep(ms: u32);
    fn LoadLibraryW(name: *const u16) -> Handle;
    fn GetProcAddress(module: Handle, name: *const u8) -> *mut c_void;
    fn GetCurrentThread() -> Handle;
    fn SetThreadPriority(thread: Handle, priority: i32) -> Bool;
}

type FnInitialize = unsafe extern "system" fn(Handle, *mut Handle) -> Bool;
type FnFree = unsafe extern "system" fn(Handle) -> Bool;
type FnAssociated = unsafe extern "system" fn(Handle, u8, *mut Handle) -> Bool;
type FnSetAlt = unsafe extern "system" fn(Handle, u8) -> Bool;
type FnControl = unsafe extern "system" fn(Handle, SetupPacket, *mut u8, u32, *mut u32, *mut Overlapped) -> Bool;
type FnPipeIo = unsafe extern "system" fn(Handle, u8, *mut u8, u32, *mut u32, *mut Overlapped) -> Bool;
type FnPipe = unsafe extern "system" fn(Handle, u8) -> Bool;
type FnSetPipePolicy = unsafe extern "system" fn(Handle, u8, u32, u32, *const c_void) -> Bool;
type FnSetPowerPolicy = unsafe extern "system" fn(Handle, u32, u32, *const c_void) -> Bool;

type FnGetClassDevs = unsafe extern "system" fn(*const Guid, *const u16, Handle, u32) -> Handle;
type FnEnumIfaces = unsafe extern "system" fn(Handle, *mut SpDevinfoData, *const Guid, u32, *mut SpDeviceInterfaceData) -> Bool;
type FnIfaceDetail = unsafe extern "system" fn(Handle, *mut SpDeviceInterfaceData, *mut u8, u32, *mut u32, *mut SpDevinfoData) -> Bool;
type FnRegProp = unsafe extern "system" fn(Handle, *mut SpDevinfoData, u32, *mut u32, *mut u8, u32, *mut u32) -> Bool;
type FnDestroyList = unsafe extern "system" fn(Handle) -> Bool;

type FnAvSet = unsafe extern "system" fn(*const u16, *mut u32) -> Handle;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn last_error() -> u32 {
    // SAFETY: reads the calling thread's last-error value.
    unsafe { GetLastError() }
}

/// Loads `dll` and resolves `names`, all or nothing.
fn load(dll: &str, names: &[&str]) -> Result<Vec<*mut c_void>, String> {
    let w = wide(dll);
    // SAFETY: a NUL-terminated wide string; the module stays loaded for the process lifetime.
    let m = unsafe { LoadLibraryW(w.as_ptr()) };
    if m.is_null() {
        return Err(format!("{dll} could not be loaded (error {})", last_error()));
    }
    names
        .iter()
        .map(|n| {
            let c: Vec<u8> = n.bytes().chain(std::iter::once(0)).collect();
            // SAFETY: a NUL-terminated ANSI name on a loaded module.
            let p = unsafe { GetProcAddress(m, c.as_ptr()) };
            if p.is_null() { Err(format!("{dll}!{n} not found")) } else { Ok(p) }
        })
        .collect()
}

struct WinUsbApi {
    initialize: FnInitialize,
    free: FnFree,
    associated: FnAssociated,
    set_alt: FnSetAlt,
    control: FnControl,
    read: FnPipeIo,
    write: FnPipeIo,
    abort: FnPipe,
    reset: FnPipe,
    set_pipe_policy: FnSetPipePolicy,
    set_power_policy: FnSetPowerPolicy,
}

impl WinUsbApi {
    fn load() -> Result<WinUsbApi, String> {
        let p = load(
            "winusb.dll",
            &[
                "WinUsb_Initialize",
                "WinUsb_Free",
                "WinUsb_GetAssociatedInterface",
                "WinUsb_SetCurrentAlternateSetting",
                "WinUsb_ControlTransfer",
                "WinUsb_ReadPipe",
                "WinUsb_WritePipe",
                "WinUsb_AbortPipe",
                "WinUsb_ResetPipe",
                "WinUsb_SetPipePolicy",
                "WinUsb_SetPowerPolicy",
            ],
        )?;
        // SAFETY: each pointer was resolved by its documented export name and is cast to that
        // export's documented signature.
        unsafe {
            Ok(WinUsbApi {
                initialize: std::mem::transmute::<*mut c_void, FnInitialize>(p[0]),
                free: std::mem::transmute::<*mut c_void, FnFree>(p[1]),
                associated: std::mem::transmute::<*mut c_void, FnAssociated>(p[2]),
                set_alt: std::mem::transmute::<*mut c_void, FnSetAlt>(p[3]),
                control: std::mem::transmute::<*mut c_void, FnControl>(p[4]),
                read: std::mem::transmute::<*mut c_void, FnPipeIo>(p[5]),
                write: std::mem::transmute::<*mut c_void, FnPipeIo>(p[6]),
                abort: std::mem::transmute::<*mut c_void, FnPipe>(p[7]),
                reset: std::mem::transmute::<*mut c_void, FnPipe>(p[8]),
                set_pipe_policy: std::mem::transmute::<*mut c_void, FnSetPipePolicy>(p[9]),
                set_power_policy: std::mem::transmute::<*mut c_void, FnSetPowerPolicy>(p[10]),
            })
        }
    }
}

/// One device interface found by enumeration.
#[derive(Clone, Debug)]
pub struct Found {
    pub path: String,
    /// The bound driver service (e.g. "WinUSB", or the Ploytec service name).
    pub service: String,
}

impl Found {
    pub fn is_winusb(&self) -> bool {
        self.service.eq_ignore_ascii_case("winusb")
    }
}

/// Lists the present interfaces of class `guid` that belong to the DB2. Read-only: nothing is
/// opened.
pub fn enumerate(guid: &str) -> Result<Vec<Found>, String> {
    let (d1, d2, d3, d4) = parse_guid(guid).ok_or_else(|| format!("bad GUID {guid}"))?;
    let g = Guid { d1, d2, d3, d4 };
    let p = load(
        "setupapi.dll",
        &[
            "SetupDiGetClassDevsW",
            "SetupDiEnumDeviceInterfaces",
            "SetupDiGetDeviceInterfaceDetailW",
            "SetupDiGetDeviceRegistryPropertyW",
            "SetupDiDestroyDeviceInfoList",
        ],
    )?;
    // SAFETY: documented SetupAPI exports cast to their documented signatures.
    let (get_devs, enum_ifaces, detail, reg_prop, destroy) = unsafe {
        (
            std::mem::transmute::<*mut c_void, FnGetClassDevs>(p[0]),
            std::mem::transmute::<*mut c_void, FnEnumIfaces>(p[1]),
            std::mem::transmute::<*mut c_void, FnIfaceDetail>(p[2]),
            std::mem::transmute::<*mut c_void, FnRegProp>(p[3]),
            std::mem::transmute::<*mut c_void, FnDestroyList>(p[4]),
        )
    };
    let mut out = Vec::new();
    // SAFETY: standard SetupAPI enumeration; every buffer is sized from the API's own answer and
    // the device-info list is destroyed before returning.
    unsafe {
        let set = get_devs(&g, null(), null_mut(), DIGCF_PRESENT | DIGCF_DEVICEINTERFACE);
        if set == INVALID_HANDLE_VALUE {
            return Err(format!("SetupDiGetClassDevsW failed (error {})", last_error()));
        }
        let mut i = 0u32;
        loop {
            let mut ifd = SpDeviceInterfaceData { cb_size: std::mem::size_of::<SpDeviceInterfaceData>() as u32, guid: g, flags: 0, reserved: 0 };
            if enum_ifaces(set, null_mut(), &g, i, &mut ifd) == 0 {
                if last_error() != ERROR_NO_MORE_ITEMS {
                    out.clear();
                }
                break;
            }
            i += 1;
            let mut need = 0u32;
            detail(set, &mut ifd, null_mut(), 0, &mut need, null_mut());
            if need < 8 {
                continue;
            }
            // u32 storage keeps the detail struct aligned
            let mut buf = vec![0u32; (need as usize).div_ceil(4)];
            let cb = if cfg!(target_pointer_width = "64") { 8u32 } else { 6u32 };
            buf[0] = cb;
            let mut dev = SpDevinfoData { cb_size: std::mem::size_of::<SpDevinfoData>() as u32, class_guid: g, dev_inst: 0, reserved: 0 };
            if detail(set, &mut ifd, buf.as_mut_ptr() as *mut u8, need, null_mut(), &mut dev) == 0 {
                continue;
            }
            let wchars = std::slice::from_raw_parts((buf.as_ptr() as *const u16).add(2), (need as usize - 4) / 2);
            let end = wchars.iter().position(|&c| c == 0).unwrap_or(wchars.len());
            let path = String::from_utf16_lossy(&wchars[..end]);
            if !is_db2_device_path(&path) {
                continue;
            }
            let mut sbuf = [0u16; 128];
            let mut ty = 0u32;
            let service = if reg_prop(set, &mut dev, SPDRP_SERVICE, &mut ty, sbuf.as_mut_ptr() as *mut u8, 256, null_mut()) != 0 {
                let e = sbuf.iter().position(|&c| c == 0).unwrap_or(sbuf.len());
                String::from_utf16_lossy(&sbuf[..e])
            } else {
                String::new()
            };
            out.push(Found { path, service });
        }
        destroy(set);
    }
    Ok(out)
}

#[repr(C)]
struct PendingIo {
    ov: Overlapped, // first field: the OVERLAPPED pointer is the PendingIo pointer
    tag: u64,
    ep: u8,
    buf: Vec<u8>,
}

pub struct WinUsbDevice {
    api: WinUsbApi,
    guid: String,
    path: String,
    file: Handle,
    port: Handle,
    h0: Handle,
    h1: Handle,
    pending: HashMap<usize, Box<PendingIo>>,
    next_tag: u64,
    qpf: i64,
    /// Notes from opening (policies that could not be set, thread priority).
    pub notes: Vec<String>,
}

impl WinUsbDevice {
    /// Opens the DB2. Refuses unless exactly one DB2 interface is present and bound to WinUSB.
    pub fn open(guid: &str) -> Result<WinUsbDevice, String> {
        let api = WinUsbApi::load()?;
        let mut qpf = 0i64;
        // SAFETY: writes the counter frequency.
        unsafe { QueryPerformanceFrequency(&mut qpf) };
        let mut d = WinUsbDevice {
            api,
            guid: guid.to_string(),
            path: String::new(),
            file: INVALID_HANDLE_VALUE,
            port: null_mut(),
            h0: null_mut(),
            h1: null_mut(),
            pending: HashMap::new(),
            next_tag: 1,
            qpf: qpf.max(1),
            notes: Vec::new(),
        };
        d.open_handles()?;
        d.boost_thread();
        Ok(d)
    }

    fn open_handles(&mut self) -> Result<(), String> {
        let found = enumerate(&self.guid)?;
        let f = match found.as_slice() {
            [] => return Err("no Xone:DB2 interface present (is it plugged in, and is the GUID right?)".into()),
            [one] => one.clone(),
            _ => return Err(format!("{} DB2 interfaces present; expected one", found.len())),
        };
        if !f.is_winusb() {
            return Err(format!(
                "the DB2 is bound to '{}', not WinUSB. Nothing was opened. (While the Ploytec driver owns it, this harness must not run.)",
                f.service
            ));
        }
        let w = wide(&f.path);
        // SAFETY: plain CreateFileW on a device path; the handle is closed in close_handles.
        let file = unsafe {
            CreateFileW(w.as_ptr(), GENERIC_READ | GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE, null_mut(), OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL | FILE_FLAG_OVERLAPPED, null_mut())
        };
        if file == INVALID_HANDLE_VALUE {
            return Err(format!("CreateFileW failed (error {})", last_error()));
        }
        self.file = file;
        self.path = f.path;
        let mut h0 = null_mut();
        // SAFETY: WinUSB calls on the handle just opened; out-pointers are valid locals.
        unsafe {
            if (self.api.initialize)(file, &mut h0) == 0 {
                let e = last_error();
                self.close_handles();
                return Err(format!("WinUsb_Initialize failed (error {e})"));
            }
            self.h0 = h0;
            let mut h1 = null_mut();
            if (self.api.associated)(h0, 0, &mut h1) == 0 {
                let e = last_error();
                self.close_handles();
                return Err(format!("WinUsb_GetAssociatedInterface(0) failed (error {e}): interface 1 not reachable"));
            }
            self.h1 = h1;
            let port = CreateIoCompletionPort(file, null_mut(), 0, 1);
            if port.is_null() {
                let e = last_error();
                self.close_handles();
                return Err(format!("CreateIoCompletionPort failed (error {e})"));
            }
            self.port = port;
            let guard: u32 = CONTROL_GUARD_MS;
            if (self.api.set_pipe_policy)(h0, 0, PIPE_TRANSFER_TIMEOUT, 4, &guard as *const u32 as *const c_void) == 0 {
                let e = last_error();
                self.close_handles();
                return Err(format!("could not bound control requests (PIPE_TRANSFER_TIMEOUT on pipe 0, error {e}); refusing to run"));
            }
            let off: u8 = 0;
            for h in [h0, h1] {
                if (self.api.set_power_policy)(h, AUTO_SUSPEND, 1, &off as *const u8 as *const c_void) == 0 {
                    self.notes.push(format!("AUTO_SUSPEND off not accepted (error {})", last_error()));
                }
            }
        }
        Ok(())
    }

    fn boost_thread(&mut self) {
        // MMCSS "Pro Audio" plus TIME_CRITICAL, best effort.
        if let Ok(p) = load("avrt.dll", &["AvSetMmThreadCharacteristicsW"]) {
            // SAFETY: documented export and signature; task name is NUL-terminated.
            let ok = unsafe {
                let f = std::mem::transmute::<*mut c_void, FnAvSet>(p[0]);
                let mut idx = 0u32;
                let name = wide("Pro Audio");
                !f(name.as_ptr(), &mut idx).is_null()
            };
            if !ok {
                self.notes.push("MMCSS Pro Audio not granted".into());
            }
        }
        // SAFETY: changes the calling thread's priority only.
        if unsafe { SetThreadPriority(GetCurrentThread(), 15) } == 0 {
            self.notes.push("TIME_CRITICAL priority not granted".into());
        }
    }

    fn close_handles(&mut self) {
        // SAFETY: each handle is freed once and nulled; pending I/O was drained by the caller.
        unsafe {
            if !self.h1.is_null() {
                (self.api.free)(self.h1);
                self.h1 = null_mut();
            }
            if !self.h0.is_null() {
                (self.api.free)(self.h0);
                self.h0 = null_mut();
            }
            if !self.port.is_null() {
                CloseHandle(self.port);
                self.port = null_mut();
            }
            if self.file != INVALID_HANDLE_VALUE {
                CloseHandle(self.file);
                self.file = INVALID_HANDLE_VALUE;
            }
        }
    }

    /// Aborts both PCM pipes and waits (bounded) for every pending transfer to come back.
    /// Buffers of transfers that never come back are leaked on purpose (never freed under I/O).
    fn drain_all(&mut self) {
        if self.h0.is_null() {
            return;
        }
        let _ = self.abort(EP_PCM_IN);
        let _ = self.abort(EP_PCM_OUT);
        let end = self.now_us() + 1_000_000;
        while !self.pending.is_empty() && self.now_us() < end {
            let _ = self.wait(100_000);
        }
        for (_, b) in self.pending.drain() {
            std::mem::forget(b);
        }
    }

    fn handle_for_ep(&self, ep: u8) -> Handle {
        if ep == EP_PCM_IN { self.h1 } else { self.h0 }
    }

    fn map_err(e: u32) -> UsbError {
        match e {
            ERROR_GEN_FAILURE => UsbError::Stall,
            ERROR_SEM_TIMEOUT => UsbError::Timeout,
            ERROR_DEVICE_NOT_CONNECTED | ERROR_BAD_COMMAND => UsbError::Gone,
            ERROR_INVALID_PARAMETER => UsbError::Refused("invalid parameter".into()),
            other => UsbError::Os(other),
        }
    }
}

impl Drop for WinUsbDevice {
    fn drop(&mut self) {
        self.drain_all();
        self.close_handles();
    }
}

impl Usb for WinUsbDevice {
    fn now_us(&mut self) -> u64 {
        let mut c = 0i64;
        // SAFETY: writes the counter.
        unsafe { QueryPerformanceCounter(&mut c) };
        (c as i128 * 1_000_000 / self.qpf as i128) as u64
    }

    fn sleep_us(&mut self, us: u64) {
        // SAFETY: plain sleep; completions queue on the port meanwhile.
        unsafe { Sleep(us.div_ceil(1000) as u32) };
    }

    fn control(&mut self, s: Setup, data: &mut [u8]) -> Result<usize, UsbError> {
        if self.h0.is_null() {
            return Err(UsbError::Gone);
        }
        let len = (s.length as usize).min(data.len());
        let pkt = SetupPacket { request_type: s.request_type, request: s.request, value: s.value, index: s.index, length: len as u16 };
        let mut got = 0u32;
        let ptr = if len == 0 { null_mut() } else { data.as_mut_ptr() };
        // SAFETY: synchronous control transfer (no OVERLAPPED) bounded by the pipe-0 timeout;
        // `data` outlives the call.
        let ok = unsafe { (self.api.control)(self.h0, pkt, ptr, len as u32, &mut got, null_mut()) };
        if ok == 0 { Err(Self::map_err(last_error())) } else { Ok(got as usize) }
    }

    fn set_alt(&mut self, iface: u8, alt: u8) -> Result<(), UsbError> {
        let h = if iface == IFACE_IN { self.h1 } else { self.h0 };
        if h.is_null() {
            return Err(UsbError::Gone);
        }
        // SAFETY: WinUSB call on a live interface handle.
        if unsafe { (self.api.set_alt)(h, alt) } == 0 {
            return Err(Self::map_err(last_error()));
        }
        if iface == IFACE_IN && alt == ALT_STREAM {
            let on: u8 = 1;
            // SAFETY: as above; the value outlives the call.
            if unsafe { (self.api.set_pipe_policy)(h, EP_PCM_IN, RAW_IO, 1, &on as *const u8 as *const c_void) } == 0 {
                self.notes.push(format!("RAW_IO on 0x86 not accepted (error {})", last_error()));
            }
        }
        Ok(())
    }

    fn submit(&mut self, ep: u8, buf: Vec<u8>) -> Result<u64, UsbError> {
        if ep != EP_PCM_IN && ep != EP_PCM_OUT {
            return Err(UsbError::Refused(format!("endpoint {ep:#04x} is never opened")));
        }
        if buf.is_empty() || buf.len() % PACKET != 0 {
            return Err(UsbError::Refused("not whole 512-byte packets".into()));
        }
        let h = self.handle_for_ep(ep);
        if h.is_null() {
            return Err(UsbError::Gone);
        }
        let tag = self.next_tag;
        self.next_tag += 1;
        let mut io = Box::new(PendingIo {
            ov: Overlapped { internal: 0, internal_high: 0, offset: 0, offset_high: 0, h_event: null_mut() },
            tag,
            ep,
            buf,
        });
        let len = io.buf.len() as u32;
        let data = io.buf.as_mut_ptr();
        let ov: *mut Overlapped = &mut io.ov;
        // SAFETY: the box (OVERLAPPED and buffer) stays alive in `pending` until its completion
        // is dequeued, or is leaked if it never comes back.
        let ok = unsafe {
            if ep == EP_PCM_IN { (self.api.read)(h, ep, data, len, null_mut(), ov) } else { (self.api.write)(h, ep, data, len, null_mut(), ov) }
        };
        if ok == 0 {
            let e = last_error();
            if e != ERROR_IO_PENDING {
                return Err(Self::map_err(e));
            }
        }
        self.pending.insert(ov as usize, io);
        Ok(tag)
    }

    fn wait(&mut self, timeout_us: u64) -> Option<Completion> {
        if self.port.is_null() {
            return None;
        }
        let mut bytes = 0u32;
        let mut key = 0usize;
        let mut ov: *mut Overlapped = null_mut();
        let ms = timeout_us.div_ceil(1000).min(u32::MAX as u64 - 1) as u32;
        // SAFETY: dequeues one completion packet; out-pointers are valid locals.
        let ok = unsafe { GetQueuedCompletionStatus(self.port, &mut bytes, &mut key, &mut ov, ms) };
        if ov.is_null() {
            return None;
        }
        let err = if ok == 0 { last_error() } else { 0 };
        let io = self.pending.remove(&(ov as usize))?;
        let status = match err {
            0 => Status::Ok,
            ERROR_OPERATION_ABORTED => Status::Cancelled,
            e => Status::Failed(e),
        };
        let mut data = Vec::new();
        if io.ep == EP_PCM_IN && status == Status::Ok {
            let mut b = io.buf;
            b.truncate(bytes as usize);
            data = b;
        }
        let at_us = self.now_us();
        Some(Completion { tag: io.tag, ep: io.ep, status, data, at_us })
    }

    fn abort(&mut self, ep: u8) -> Result<(), UsbError> {
        let h = self.handle_for_ep(ep);
        if h.is_null() {
            return Err(UsbError::Gone);
        }
        // SAFETY: WinUSB call on a live interface handle.
        if unsafe { (self.api.abort)(h, ep) } == 0 { Err(Self::map_err(last_error())) } else { Ok(()) }
    }

    fn clear_halt(&mut self, ep: u8) -> Result<(), UsbError> {
        let h = self.handle_for_ep(ep);
        if h.is_null() {
            return Err(UsbError::Gone);
        }
        // SAFETY: WinUSB call on a live interface handle (resets the pipe, clears the halt).
        if unsafe { (self.api.reset)(h, ep) } == 0 { Err(Self::map_err(last_error())) } else { Ok(()) }
    }

    fn reopen(&mut self, within_us: u64) -> Result<(), UsbError> {
        self.drain_all();
        self.close_handles();
        let end = self.now_us() + within_us;
        self.sleep_us(500_000);
        while self.now_us() < end {
            if self.open_handles().is_ok() {
                return Ok(());
            }
            self.sleep_us(200_000);
        }
        Err(UsbError::Gone)
    }
}
