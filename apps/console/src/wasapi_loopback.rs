//! Native Windows WASAPI Loopback & Per-App Process Loopback Capture (`Milestone 2B`).
//!
//! Eliminates external virtual playback cables on the capture side by supporting:
//! 1. **Whole-System WASAPI Loopback (`ExcludeSelfTree`)** via Windows 10 20348+
//!    `ActivateAudioInterfaceAsync(VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK)` excluding
//!    `console.exe`'s own PID tree so Console can EQ & play back to speakers feedback-free.
//! 2. **Per-App Process Loopback (`IncludeTargetTree(pid)`)** isolating an individual app
//!    (Game, Spotify/Browser, Discord) cleanly onto its own Console channel.
//! 3. **Fallback Default-Output `cpal` WASAPI Loopback** on older OS builds or non-Windows.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, StreamConfig};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunningProcessInfo {
    pub pid: u32,
    pub exe_name: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProcessLoopbackMode {
    /// Captures all Windows desktop audio EXCEPT `target_pid` and its child tree (feedback-safe System EQ).
    ExcludeSelfTree(u32),
    /// Captures ONLY audio emitted by `target_pid` and its child processes (Per-App isolation).
    IncludeTargetTree(u32),
}

/// Enumerates currently running desktop processes cleanly (Win32 Toolhelp32 on Windows).
pub fn enumerate_running_processes() -> Vec<RunningProcessInfo> {
    #[cfg(windows)]
    {
        win32_impl::enumerate_processes()
    }
    #[cfg(not(windows))]
    {
        vec![RunningProcessInfo {
            pid: std::process::id(),
            exe_name: "console".to_string(),
        }]
    }
}

/// Finds the first live PID whose executable name contains any pattern (case-insensitive).
pub fn find_pid_by_patterns(patterns: &[&str]) -> Option<RunningProcessInfo> {
    let procs = enumerate_running_processes();
    for pat in patterns {
        let lp = pat.to_ascii_lowercase();
        if let Some(hit) = procs.iter().find(|p| p.exe_name.to_ascii_lowercase().contains(&lp)) {
            return Some(hit.clone());
        }
    }
    None
}

#[derive(Clone, Debug, Default)]
pub struct LoopbackTapStatus {
    pub active: bool,
    pub target_label: String,
    pub using_process_loopback: bool,
    pub sample_rate: u32,
    pub frames_captured: u64,
    pub peak_l: f32,
    pub peak_r: f32,
    pub last_error: Option<String>,
}

struct SharedTapState {
    running: AtomicBool,
    used_process_loopback: AtomicBool,
    sample_rate: AtomicU32,
    frames_captured: AtomicU64,
    peak_l_bits: AtomicU32,
    peak_r_bits: AtomicU32,
    last_error: std::sync::Mutex<Option<String>>,
}

impl SharedTapState {
    fn new(sr: u32) -> Self {
        Self {
            running: AtomicBool::new(true),
            used_process_loopback: AtomicBool::new(false),
            sample_rate: AtomicU32::new(sr),
            frames_captured: AtomicU64::new(0),
            peak_l_bits: AtomicU32::new(0.0f32.to_bits()),
            peak_r_bits: AtomicU32::new(0.0f32.to_bits()),
            last_error: std::sync::Mutex::new(None),
        }
    }
}

/// Live handle owning either a Windows Process Loopback thread or fallback `cpal` WASAPI loopback stream.
pub struct LoopbackTapHandle {
    target_label: String,
    shared: Arc<SharedTapState>,
    stop_flag: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
    _fallback_stream: Option<cpal::Stream>,
}

impl LoopbackTapHandle {
    /// Starts a live WASAPI loopback capture stream feeding stereo `[f32; 2]` frames into `producer`.
    pub fn start(
        label: impl Into<String>,
        mode: ProcessLoopbackMode,
        mut producer: rtrb::Producer<[f32; 2]>,
    ) -> Result<Self, String> {
        let target_label = label.into();
        let stop_flag = Arc::new(AtomicBool::new(false));
        let shared = Arc::new(SharedTapState::new(48_000));

        #[cfg(windows)]
        {
            let flag_bg = Arc::clone(&stop_flag);
            let shared_bg = Arc::clone(&shared);
            let (ready_tx, ready_rx) = std::sync::mpsc::channel::<Result<(), String>>();
            let worker = std::thread::Builder::new()
                .name("combine-wasapi-loopback".into())
                .spawn(move || {
                    match win32_impl::run_process_loopback(mode, &mut producer, &flag_bg, &shared_bg) {
                        Ok(()) => {
                            let _ = ready_tx.send(Ok(()));
                        }
                        Err(e) => {
                            if let Ok(mut g) = shared_bg.last_error.lock() {
                                *g = Some(e.clone());
                            }
                            shared_bg.running.store(false, Ordering::Release);
                            let _ = ready_tx.send(Err(e));
                        }
                    }
                })
                .map_err(|e| format!("Spawn loopback thread failed: {e}"))?;

            // Briefly await activation result so caller knows whether fallback is needed
            if let Ok(Err(_process_err)) = ready_rx.recv_timeout(Duration::from_millis(250)) {
                stop_flag.store(true, Ordering::Release);
                let _ = worker.join();
                // Reset stop_flag if fallback is invoked (Wait: need fresh producer on fallback if failed;
                // callers on older Win10 <20348 can recreate via start_default_output_loopback).
                return Err("Process loopback unavailable on this OS build; use start_default_output_loopback".into());
            }

            return Ok(Self {
                target_label,
                shared,
                stop_flag,
                worker: Some(worker),
                _fallback_stream: None,
            });
        }

        #[cfg(not(windows))]
        {
            let _ = mode;
            let _ = &mut producer;
            shared.running.store(false, Ordering::Release);
            Ok(Self {
                target_label,
                shared,
                stop_flag,
                worker: None,
                _fallback_stream: None,
            })
        }
    }

    /// Fallback capture: opens Windows default playback endpoint via `cpal` loopback mode.
    #[allow(dead_code)]
    pub fn start_default_output_loopback(
        label: impl Into<String>,
        mut producer: rtrb::Producer<[f32; 2]>,
    ) -> Result<Self, String> {
        let target_label = label.into();
        let stop_flag = Arc::new(AtomicBool::new(false));
        let host = cpal::default_host();
        let dev = host
            .default_output_device()
            .ok_or_else(|| "No default WASAPI output device for loopback".to_string())?;
        let def_cfg = dev
            .default_output_config()
            .map_err(|e| format!("Default loopback config failed: {e}"))?;
        let sr = def_cfg.sample_rate();
        let ch = def_cfg.channels().max(1) as usize;
        let shared = Arc::new(SharedTapState::new(sr));
        let shared_cb = Arc::clone(&shared);
        let stream_cfg: StreamConfig = def_cfg.into();

        let stream = dev
            .build_input_stream(
                stream_cfg,
                move |data: &[f32], _| {
                    let mut pk_l = 0.0f32;
                    let mut pk_r = 0.0f32;
                    let mut pushed = 0u64;
                    for frame in data.chunks_exact(ch) {
                        let l = frame[0];
                        let r = if ch >= 2 { frame[1] } else { l };
                        pk_l = pk_l.max(l.abs());
                        pk_r = pk_r.max(r.abs());
                        if producer.push([l, r]).is_err() {
                            break;
                        }
                        pushed += 1;
                    }
                    shared_cb.frames_captured.fetch_add(pushed, Ordering::Relaxed);
                    shared_cb.peak_l_bits.store(pk_l.to_bits(), Ordering::Relaxed);
                    shared_cb.peak_r_bits.store(pk_r.to_bits(), Ordering::Relaxed);
                },
                move |err| {
                    if let Ok(mut g) = shared.last_error.lock() {
                        *g = Some(format!("Loopback stream error: {err}"));
                    }
                },
                None,
            )
            .map_err(|e| format!("Build WASAPI loopback stream failed ({:?}): {e}", SampleFormat::F32))?;
        stream
            .play()
            .map_err(|e| format!("Start WASAPI loopback stream failed: {e}"))?;

        Ok(Self {
            target_label,
            shared: Arc::new(SharedTapState::new(sr)),
            stop_flag,
            worker: None,
            _fallback_stream: Some(stream),
        })
    }

    pub fn status(&self) -> LoopbackTapStatus {
        LoopbackTapStatus {
            active: self.shared.running.load(Ordering::Relaxed),
            target_label: self.target_label.clone(),
            using_process_loopback: self.shared.used_process_loopback.load(Ordering::Relaxed),
            sample_rate: self.shared.sample_rate.load(Ordering::Relaxed),
            frames_captured: self.shared.frames_captured.load(Ordering::Relaxed),
            peak_l: f32::from_bits(self.shared.peak_l_bits.load(Ordering::Relaxed)),
            peak_r: f32::from_bits(self.shared.peak_r_bits.load(Ordering::Relaxed)),
            last_error: self.shared.last_error.lock().ok().and_then(|g| g.clone()),
        }
    }

    pub fn stop(&mut self) {
        self.stop_flag.store(true, Ordering::SeqCst);
        self._fallback_stream.take();
        if let Some(w) = self.worker.take() {
            let _ = w.join();
        }
        self.shared.running.store(false, Ordering::Relaxed);
    }
}

impl Drop for LoopbackTapHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(windows)]
mod win32_impl {
    use super::{ProcessLoopbackMode, RunningProcessInfo, SharedTapState};
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::Arc;

    type Handle = *mut c_void;
    type Hresult = i32;

    const COINIT_MULTITHREADED: u32 = 0x0;
    const TH32CS_SNAPPROCESS: u32 = 0x0000_0002;
    const INVALID_HANDLE_VALUE: Handle = (-1isize) as Handle;
    const WAIT_OBJECT_0: u32 = 0;

    const AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK: u32 = 1;
    const PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE: u32 = 0;
    const PROCESS_LOOPBACK_MODE_EXCLUDE_TARGET_PROCESS_TREE: u32 = 1;
    const AUDCLNT_SHAREMODE_SHARED: u32 = 0;
    const AUDCLNT_STREAMFLAGS_LOOPBACK: u32 = 0x0002_0000;
    const AUDCLNT_STREAMFLAGS_EVENTCALLBACK: u32 = 0x0004_0000;
    const WAVE_FORMAT_EXTENSIBLE: u16 = 0xFFFE;
    const VT_BLOB: u16 = 65;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Guid {
        data1: u32,
        data2: u16,
        data3: u16,
        data4: [u8; 8],
    }

    const IID_IUNKNOWN: Guid = Guid {
        data1: 0x0000_0000,
        data2: 0x0000,
        data3: 0x0000,
        data4: [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
    };
    const IID_IAGILE_OBJECT: Guid = Guid {
        data1: 0x94EA_2B94,
        data2: 0xE9CC,
        data3: 0x49E0,
        data4: [0xC0, 0xFF, 0xEE, 0x64, 0xCA, 0x8F, 0x5B, 0x90],
    };
    const IID_COMPLETION_HANDLER: Guid = Guid {
        data1: 0x41D9_49AB,
        data2: 0x9862,
        data3: 0x444A,
        data4: [0x80, 0xF6, 0xC2, 0x61, 0x33, 0x4D, 0xA5, 0xEB],
    };
    const IID_IAUDIO_CLIENT: Guid = Guid {
        data1: 0x1CB9_AD4C,
        data2: 0xDBFA,
        data3: 0x4C32,
        data4: [0xB1, 0x78, 0xC2, 0xF5, 0x68, 0xA7, 0x03, 0xB2],
    };
    const IID_IAUDIO_CAPTURE_CLIENT: Guid = Guid {
        data1: 0xC8AD_BD64,
        data2: 0xE71E,
        data3: 0x48A0,
        data4: [0xA4, 0xDE, 0x18, 0x5C, 0x39, 0x5C, 0xD3, 0x17],
    };
    const KSDATAFORMAT_SUBTYPE_IEEE_FLOAT: Guid = Guid {
        data1: 0x0000_0003,
        data2: 0x0000,
        data3: 0x0010,
        data4: [0x80, 0x00, 0x00, 0xAA, 0x00, 0x38, 0x9B, 0x71],
    };

    #[repr(C)]
    struct ProcessEntry32W {
        dw_size: u32,
        cnt_usage: u32,
        th32_process_id: u32,
        th32_default_heap_id: usize,
        th32_module_id: u32,
        cnt_threads: u32,
        th32_parent_process_id: u32,
        pc_pri_class_base: i32,
        dw_flags: u32,
        sz_exe_file: [u16; 260],
    }

    #[repr(C)]
    struct AudioClientActivationParams {
        activation_type: u32,
        target_process_id: u32,
        process_loopback_mode: u32,
    }

    #[repr(C)]
    struct PropVariantBlob {
        vt: u16,
        w1: u16,
        w2: u16,
        w3: u16,
        cb_size: u32,
        _pad: u32,
        p_blob_data: *mut u8,
    }

    #[repr(C, packed(1))]
    struct WaveFormatExtensible {
        w_format_tag: u16,
        n_channels: u16,
        n_samples_per_sec: u32,
        n_avg_bytes_per_sec: u32,
        n_block_align: u16,
        w_bits_per_sample: u16,
        cb_size: u16,
        w_valid_bits_per_sample: u16,
        dw_channel_mask: u32,
        sub_format: Guid,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LoadLibraryW(name: *const u16) -> *mut c_void;
        fn GetProcAddress(module: *mut c_void, proc_name: *const u8) -> *const c_void;
        fn FreeLibrary(module: *mut c_void) -> i32;
        fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> Handle;
        fn Process32FirstW(snapshot: Handle, entry: *mut ProcessEntry32W) -> i32;
        fn Process32NextW(snapshot: Handle, entry: *mut ProcessEntry32W) -> i32;
        fn CreateEventW(attr: *const c_void, manual_reset: i32, initial_state: i32, name: *const u16) -> Handle;
        fn SetEvent(h: Handle) -> i32;
        fn WaitForSingleObject(h: Handle, ms: u32) -> u32;
        fn CloseHandle(h: Handle) -> i32;
    }

    #[link(name = "ole32")]
    unsafe extern "system" {
        fn CoInitializeEx(reserved: *mut c_void, coinit: u32) -> Hresult;
        fn CoUninitialize();
    }

    pub fn enumerate_processes() -> Vec<RunningProcessInfo> {
        let mut out = Vec::new();
        unsafe {
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snap.is_null() || snap == INVALID_HANDLE_VALUE {
                return out;
            }
            let mut pe: ProcessEntry32W = std::mem::zeroed();
            pe.dw_size = std::mem::size_of::<ProcessEntry32W>() as u32;
            if Process32FirstW(snap, &mut pe) != 0 {
                loop {
                    let end = pe.sz_exe_file.iter().position(|&c| c == 0).unwrap_or(pe.sz_exe_file.len());
                    let exe_name = String::from_utf16_lossy(&pe.sz_exe_file[..end]);
                    if !exe_name.is_empty() {
                        out.push(RunningProcessInfo {
                            pid: pe.th32_process_id,
                            exe_name,
                        });
                    }
                    pe.sz_exe_file = [0; 260];
                    if Process32NextW(snap, &mut pe) == 0 {
                        break;
                    }
                }
            }
            CloseHandle(snap);
        }
        out
    }

    #[inline]
    fn guid_eq(a: &Guid, b: &Guid) -> bool {
        a.data1 == b.data1 && a.data2 == b.data2 && a.data3 == b.data3 && a.data4 == b.data4
    }

    #[repr(C)]
    struct HandlerVtbl {
        query_interface: unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> Hresult,
        add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
        release: unsafe extern "system" fn(*mut c_void) -> u32,
        activate_completed: unsafe extern "system" fn(*mut c_void, *mut c_void) -> Hresult,
    }

    #[repr(C)]
    struct CompletionHandler {
        vtbl: *const HandlerVtbl,
        ref_cnt: AtomicUsize,
        event: Handle,
    }

    unsafe extern "system" fn handler_qi(
        this: *mut c_void,
        riid: *const Guid,
        ppv: *mut *mut c_void,
    ) -> Hresult {
        if ppv.is_null() || riid.is_null() {
            return -2147024809; // E_INVALIDARG
        }
        let g = unsafe { &*riid };
        if guid_eq(g, &IID_IUNKNOWN) || guid_eq(g, &IID_COMPLETION_HANDLER) || guid_eq(g, &IID_IAGILE_OBJECT) {
            unsafe {
                *ppv = this;
                handler_add_ref(this);
            }
            0
        } else {
            unsafe {
                *ppv = std::ptr::null_mut();
            }
            -2147467262 // E_NOINTERFACE
        }
    }

    unsafe extern "system" fn handler_add_ref(this: *mut c_void) -> u32 {
        let h = unsafe { &*(this as *const CompletionHandler) };
        (h.ref_cnt.fetch_add(1, Ordering::Relaxed) + 1) as u32
    }

    unsafe extern "system" fn handler_release(this: *mut c_void) -> u32 {
        let h = unsafe { &*(this as *const CompletionHandler) };
        let prev = h.ref_cnt.fetch_sub(1, Ordering::AcqRel);
        if prev <= 1 {
            unsafe {
                let _ = Box::from_raw(this as *mut CompletionHandler);
            }
            0
        } else {
            (prev - 1) as u32
        }
    }

    unsafe extern "system" fn handler_activate_completed(
        this: *mut c_void,
        _op: *mut c_void,
    ) -> Hresult {
        let h = unsafe { &*(this as *const CompletionHandler) };
        unsafe {
            SetEvent(h.event);
        }
        0
    }

    static HANDLER_VTBL: HandlerVtbl = HandlerVtbl {
        query_interface: handler_qi,
        add_ref: handler_add_ref,
        release: handler_release,
        activate_completed: handler_activate_completed,
    };

    #[inline]
    unsafe fn vtbl_fn<T>(obj: *mut c_void, idx: usize) -> T {
        let vtbl = unsafe { *(obj as *const *const *const c_void) };
        unsafe { std::mem::transmute_copy(&*vtbl.add(idx)) }
    }

    unsafe fn com_release(obj: *mut c_void) {
        if !obj.is_null() {
            let release: unsafe extern "system" fn(*mut c_void) -> u32 = unsafe { vtbl_fn(obj, 2) };
            unsafe {
                release(obj);
            }
        }
    }

    type ActivateFn = unsafe extern "system" fn(
        *const u16,
        *const Guid,
        *const PropVariantBlob,
        *mut c_void,
        *mut *mut c_void,
    ) -> Hresult;

    pub fn run_process_loopback(
        mode: ProcessLoopbackMode,
        producer: &mut rtrb::Producer<[f32; 2]>,
        stop_flag: &Arc<AtomicBool>,
        shared: &Arc<SharedTapState>,
    ) -> Result<(), String> {
        let mm_w: Vec<u16> = std::ffi::OsStr::new("mmdevapi.dll")
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let mm_mod = unsafe { LoadLibraryW(mm_w.as_ptr()) };
        if mm_mod.is_null() {
            return Err("Failed to load mmdevapi.dll".into());
        }
        let proc_ptr = unsafe { GetProcAddress(mm_mod, b"ActivateAudioInterfaceAsync\0".as_ptr()) };
        if proc_ptr.is_null() {
            unsafe {
                FreeLibrary(mm_mod);
            }
            return Err("ActivateAudioInterfaceAsync missing from mmdevapi.dll".into());
        }
        let activate_async: ActivateFn = unsafe { std::mem::transmute(proc_ptr) };

        let co_hr = unsafe { CoInitializeEx(std::ptr::null_mut(), COINIT_MULTITHREADED) };
        let should_uninit = co_hr >= 0;

        let res = (|| -> Result<(), String> {
            let done_ev = unsafe { CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()) };
            if done_ev.is_null() {
                return Err("CreateEventW failed".into());
            }
            let audio_ev = unsafe { CreateEventW(std::ptr::null(), 0, 0, std::ptr::null()) };
            if audio_ev.is_null() {
                unsafe {
                    CloseHandle(done_ev);
                }
                return Err("CreateEventW(audio) failed".into());
            }

            let (pid, lp_mode) = match mode {
                ProcessLoopbackMode::IncludeTargetTree(p) => (p, PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE),
                ProcessLoopbackMode::ExcludeSelfTree(p) => (p, PROCESS_LOOPBACK_MODE_EXCLUDE_TARGET_PROCESS_TREE),
            };
            let mut act_params = AudioClientActivationParams {
                activation_type: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
                target_process_id: pid,
                process_loopback_mode: lp_mode,
            };
            let prop = PropVariantBlob {
                vt: VT_BLOB,
                w1: 0,
                w2: 0,
                w3: 0,
                cb_size: std::mem::size_of::<AudioClientActivationParams>() as u32,
                _pad: 0,
                p_blob_data: (&mut act_params as *mut AudioClientActivationParams).cast::<u8>(),
            };
            let handler = Box::into_raw(Box::new(CompletionHandler {
                vtbl: &HANDLER_VTBL,
                ref_cnt: AtomicUsize::new(1),
                event: done_ev,
            }));

            let dev_w: Vec<u16> = std::ffi::OsStr::new("VAD\\Process_Loopback")
                .encode_wide()
                .chain(std::iter::once(0))
                .collect();
            let mut async_op: *mut c_void = std::ptr::null_mut();
            let hr = unsafe {
                activate_async(
                    dev_w.as_ptr(),
                    &IID_IAUDIO_CLIENT,
                    &prop,
                    handler.cast::<c_void>(),
                    &mut async_op,
                )
            };
            if hr < 0 {
                unsafe {
                    com_release(handler.cast());
                    CloseHandle(done_ev);
                    CloseHandle(audio_ev);
                }
                return Err(format!("ActivateAudioInterfaceAsync failed: 0x{:08X}", hr as u32));
            }

            let wait = unsafe { WaitForSingleObject(done_ev, 2000) };
            if wait != WAIT_OBJECT_0 {
                unsafe {
                    com_release(async_op);
                    com_release(handler.cast());
                    CloseHandle(done_ev);
                    CloseHandle(audio_ev);
                }
                return Err("ActivateAudioInterfaceAsync timed out".into());
            }

            let mut act_hr: Hresult = -1;
            let mut client: *mut c_void = std::ptr::null_mut();
            let get_res: unsafe extern "system" fn(*mut c_void, *mut Hresult, *mut *mut c_void) -> Hresult =
                unsafe { vtbl_fn(async_op, 3) };
            let _ = unsafe { get_res(async_op, &mut act_hr, &mut client) };
            unsafe {
                com_release(async_op);
                com_release(handler.cast());
                CloseHandle(done_ev);
            }
            if act_hr < 0 || client.is_null() {
                unsafe {
                    CloseHandle(audio_ev);
                }
                return Err(format!("GetActivateResult failed: 0x{:08X}", act_hr as u32));
            }

            let wfx = WaveFormatExtensible {
                w_format_tag: WAVE_FORMAT_EXTENSIBLE,
                n_channels: 2,
                n_samples_per_sec: 48_000,
                n_avg_bytes_per_sec: 48_000 * 8,
                n_block_align: 8,
                w_bits_per_sample: 32,
                cb_size: 22,
                w_valid_bits_per_sample: 32,
                dw_channel_mask: 0x3,
                sub_format: KSDATAFORMAT_SUBTYPE_IEEE_FLOAT,
            };

            let init_fn: unsafe extern "system" fn(
                *mut c_void,
                u32,
                u32,
                i64,
                i64,
                *const WaveFormatExtensible,
                *const Guid,
            ) -> Hresult = unsafe { vtbl_fn(client, 3) };
            let ihr = unsafe {
                init_fn(
                    client,
                    AUDCLNT_SHAREMODE_SHARED,
                    AUDCLNT_STREAMFLAGS_LOOPBACK | AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
                    200_000, // 20 ms
                    0,
                    &wfx,
                    std::ptr::null(),
                )
            };
            if ihr < 0 {
                unsafe {
                    com_release(client);
                    CloseHandle(audio_ev);
                }
                return Err(format!("IAudioClient::Initialize failed: 0x{:08X}", ihr as u32));
            }

            let set_ev: unsafe extern "system" fn(*mut c_void, Handle) -> Hresult =
                unsafe { vtbl_fn(client, 13) };
            let _ = unsafe { set_ev(client, audio_ev) };

            let get_svc: unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> Hresult =
                unsafe { vtbl_fn(client, 14) };
            let mut cap_client: *mut c_void = std::ptr::null_mut();
            let shr = unsafe { get_svc(client, &IID_IAUDIO_CAPTURE_CLIENT, &mut cap_client) };
            if shr < 0 || cap_client.is_null() {
                unsafe {
                    com_release(client);
                    CloseHandle(audio_ev);
                }
                return Err(format!("GetService(IAudioCaptureClient) failed: 0x{:08X}", shr as u32));
            }

            let start_fn: unsafe extern "system" fn(*mut c_void) -> Hresult =
                unsafe { vtbl_fn(client, 10) };
            let stop_fn: unsafe extern "system" fn(*mut c_void) -> Hresult =
                unsafe { vtbl_fn(client, 11) };
            let get_next: unsafe extern "system" fn(*mut c_void, *mut u32) -> Hresult =
                unsafe { vtbl_fn(cap_client, 5) };
            let get_buf: unsafe extern "system" fn(
                *mut c_void,
                *mut *const u8,
                *mut u32,
                *mut u32,
                *mut u64,
                *mut u64,
            ) -> Hresult = unsafe { vtbl_fn(cap_client, 3) };
            let rel_buf: unsafe extern "system" fn(*mut c_void, u32) -> Hresult =
                unsafe { vtbl_fn(cap_client, 4) };

            if unsafe { start_fn(client) } < 0 {
                unsafe {
                    com_release(cap_client);
                    com_release(client);
                    CloseHandle(audio_ev);
                }
                return Err("IAudioClient::Start failed".into());
            }
            shared.used_process_loopback.store(true, Ordering::Relaxed);
            shared.sample_rate.store(48_000, Ordering::Relaxed);

            while !stop_flag.load(Ordering::Relaxed) {
                let _ = unsafe { WaitForSingleObject(audio_ev, 50) };
                loop {
                    let mut pkt_frames = 0u32;
                    if unsafe { get_next(cap_client, &mut pkt_frames) } < 0 || pkt_frames == 0 {
                        break;
                    }
                    let mut ptr: *const u8 = std::ptr::null();
                    let mut nframes = 0u32;
                    let mut flags = 0u32;
                    if unsafe {
                        get_buf(
                            cap_client,
                            &mut ptr,
                            &mut nframes,
                            &mut flags,
                            std::ptr::null_mut(),
                            std::ptr::null_mut(),
                        )
                    } >= 0
                    {
                        let silent = (flags & 0x2) != 0 || ptr.is_null();
                        let mut pk_l = 0.0f32;
                        let mut pk_r = 0.0f32;
                        if silent {
                            for _ in 0..nframes {
                                if producer.push([0.0, 0.0]).is_err() {
                                    break;
                                }
                            }
                        } else {
                            let samples = unsafe {
                                std::slice::from_raw_parts(ptr.cast::<f32>(), (nframes as usize) * 2)
                            };
                            for lr in samples.chunks_exact(2) {
                                pk_l = pk_l.max(lr[0].abs());
                                pk_r = pk_r.max(lr[1].abs());
                                if producer.push([lr[0], lr[1]]).is_err() {
                                    break;
                                }
                            }
                        }
                        shared.frames_captured.fetch_add(nframes as u64, Ordering::Relaxed);
                        shared.peak_l_bits.store(pk_l.to_bits(), Ordering::Relaxed);
                        shared.peak_r_bits.store(pk_r.to_bits(), Ordering::Relaxed);
                        unsafe {
                            let _ = rel_buf(cap_client, nframes);
                        }
                    } else {
                        break;
                    }
                }
            }

            unsafe {
                let _ = stop_fn(client);
                com_release(cap_client);
                com_release(client);
                CloseHandle(audio_ev);
            }
            Ok(())
        })();

        if should_uninit {
            unsafe {
                CoUninitialize();
            }
        }
        unsafe {
            FreeLibrary(mm_mod);
        }
        res
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enumerate_running_processes_finds_current_pid_cleanly() {
        let procs = enumerate_running_processes();
        let my_pid = std::process::id();
        assert!(
            procs.iter().any(|p| p.pid == my_pid),
            "Expected current PID {my_pid} in Toolhelp32 process list"
        );
    }

    #[test]
    fn process_loopback_activation_does_not_panic_when_probed() {
        let (tx, _rx) = rtrb::RingBuffer::new(4096);
        match LoopbackTapHandle::start(
            "Self Exclude Probe",
            ProcessLoopbackMode::ExcludeSelfTree(std::process::id()),
            tx,
        ) {
            Ok(mut tap) => {
                std::thread::sleep(Duration::from_millis(20));
                tap.stop();
            }
            Err(msg) => {
                assert!(!msg.is_empty());
            }
        }
    }
}
