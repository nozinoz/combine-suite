//! Authorized BorisFX / iZotope Photon runtime discovery, `dsp-settings-v1:` canonical
//! serializer, MessagePack wire framing, and Windows shared-memory IPC client for
//! `photon_inference.exe --serve`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use combine_engine::stems::StemAlgorithm;
use serde::Deserialize;

use crate::msgpack::Value;

/// Photon shared-memory protocol version verified against `iZotope Photon 2027.exe`.
pub const PHOTON_PROTOCOL_VERSION: u64 = 2;
/// Win32 shared-memory section name for the Photon inference server registry.
pub const PHOTON_REGISTRY_SHM_NAME: &str = "Local\\photon-inference-v2-339739968-2";
pub const PHOTON_LOCK_PREFIX: &str = "photon-inference-v2-339739968-2";

/// Registry layout constants (`0x18 + 64 * 0x118 = 0x4618`).
pub const PHOTON_REGISTRY_HEADER_BYTES: usize = 0x18;
pub const PHOTON_REGISTRY_SEQ_OFFSET: usize = 0x10;
pub const PHOTON_REGISTRY_SLOTS: usize = 64;
pub const PHOTON_REGISTRY_SLOT_STRIDE: usize = 0x118;
pub const PHOTON_REGISTRY_TOTAL_BYTES: usize =
    PHOTON_REGISTRY_HEADER_BYTES + PHOTON_REGISTRY_SLOTS * PHOTON_REGISTRY_SLOT_STRIDE;
pub const PHOTON_REGISTRY_MAX_NAME_U16: usize = 0x80;

/// Channel shared-memory layout constants (`0x1440_0540` bytes = ~340 MiB virtual).
pub const PHOTON_CLIENT_STATE_OFFSET: usize = 0x410;
pub const PHOTON_HEARTBEAT_OFFSET: usize = 0x418;
pub const PHOTON_C2S_RING_OFFSET: usize = 0x440;
pub const PHOTON_S2C_RING_OFFSET: usize = 0x20_04c0;
pub const PHOTON_SUBMIT_BULK_OFFSET: usize = 0x40_0540;
pub const PHOTON_SUBMIT_BULK_BYTES: usize = 0x0400_0000;
pub const PHOTON_RESULT_BULK_OFFSET: usize = 0x440_0540;
pub const PHOTON_RESULT_BULK_BYTES: usize = 0x1000_0000;
pub const PHOTON_CHANNEL_TOTAL_BYTES: usize =
    PHOTON_RESULT_BULK_OFFSET + PHOTON_RESULT_BULK_BYTES;

/// Lock-free 8-slot control ring constants (`8 * 0x40004` + 2 cachelined indices).
pub const RING_SLOTS: usize = 8;
pub const RING_READ_IDX_OFFSET: usize = 0x40;
pub const RING_DATA_OFFSET: usize = 0x44;
pub const RING_MAX_PAYLOAD_BYTES: usize = 0x4_0000;
pub const RING_SLOT_STRIDE: usize = 4 + RING_MAX_PAYLOAD_BYTES;
pub const RING_TOTAL_BYTES: usize = RING_DATA_OFFSET + RING_SLOTS * RING_SLOT_STRIDE;

/// Registry slot states (`u32`).
pub const REG_SLOT_FREE: u32 = 0;
pub const REG_SLOT_CLAIMING: u32 = 1;
pub const REG_SLOT_PENDING: u32 = 2;

/// Default authorized install directories on Windows.
pub const DEFAULT_PHOTON_APP_DIR: &str = r"C:\Program Files\BorisFX\iZotope\Photon";
pub const DEFAULT_PHOTON_DATA_DIR: &str = r"C:\ProgramData\iZotope\Photon";

/// Metadata parsed from `photon-models.json` when available.
#[derive(Debug, Clone, Deserialize)]
pub struct PhotonCatalogEntry {
    pub id: String,
    #[serde(default)]
    pub algorithm: String,
    #[serde(default)]
    pub backend: String,
    #[serde(default)]
    pub version: Option<String>,
}

/// Discovered local installation of BorisFX / iZotope Photon inference engine and model store.
#[derive(Debug, Clone)]
pub struct PhotonInstall {
    pub inference_exe: PathBuf,
    pub models_dir: PathBuf,
    pub database_path: PathBuf,
    pub catalog_json: Option<PathBuf>,
    pub model_file_count: usize,
    pub available_backends: Vec<String>,
}

impl PhotonInstall {
    /// Discover the authorized local Photon installation using env overrides first
    /// (`COMBINE_PHOTON_DIR` / `PHOTON_DIR`, `PHOTON_MODELS_DIR`), then default system paths.
    pub fn discover() -> Option<Self> {
        let mut app_candidates: Vec<PathBuf> = Vec::new();
        for key in ["COMBINE_PHOTON_DIR", "PHOTON_DIR"] {
            if let Ok(val) = std::env::var(key)
                && !val.trim().is_empty()
            {
                app_candidates.push(PathBuf::from(val));
            }
        }
        app_candidates.push(PathBuf::from(DEFAULT_PHOTON_APP_DIR));

        let inference_exe = app_candidates
            .iter()
            .map(|dir| dir.join("photon_inference.exe"))
            .find(|p| p.is_file())?;

        let app_dir = inference_exe.parent()?.to_path_buf();

        let mut data_candidates: Vec<PathBuf> = Vec::new();
        if let Ok(val) = std::env::var("PHOTON_MODELS_DIR")
            && !val.trim().is_empty()
        {
            data_candidates.push(PathBuf::from(val));
        }
        data_candidates.push(PathBuf::from(DEFAULT_PHOTON_DATA_DIR).join("models"));
        data_candidates.push(app_dir.join("models"));

        let models_dir = data_candidates
            .iter()
            .find(|p| p.is_dir())
            .cloned()
            .unwrap_or_else(|| PathBuf::from(DEFAULT_PHOTON_DATA_DIR).join("models"));

        let data_root = models_dir
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from(DEFAULT_PHOTON_DATA_DIR));

        let db_candidates = [
            data_root.join("model_manager.sqlite3"),
            models_dir.join("model_manager.sqlite3"),
            app_dir.join("model_manager.sqlite3"),
        ];
        let database_path = db_candidates
            .iter()
            .find(|p| p.is_file())
            .cloned()
            .unwrap_or_else(|| data_root.join("model_manager.sqlite3"));

        let catalog_candidates = [
            app_dir.join("photon-models.json"),
            data_root.join("photon-models.json"),
        ];
        let catalog_json = catalog_candidates.into_iter().find(|p| p.is_file());

        let model_file_count = count_model4_files(&models_dir);
        let available_backends = detect_photon_runtime_dlls(&app_dir);

        Some(Self {
            inference_exe,
            models_dir,
            database_path,
            catalog_json,
            model_file_count,
            available_backends,
        })
    }

    /// True if `models_dir` contains `.model4` model artifacts ready for separation.
    pub fn has_models(&self) -> bool {
        self.model_file_count > 0
    }
}

fn count_model4_files(dir: &Path) -> usize {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return 0;
    };
    let mut count = 0usize;
    for entry in rd.flatten() {
        let path = entry.path();
        if path.is_dir() {
            count += count_model4_files(&path);
        } else if path.extension().and_then(|e| e.to_str()) == Some("model4") {
            count += 1;
        }
    }
    count
}

fn detect_photon_runtime_dlls(app_dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let probes = [
        ("ggml-vulkan.dll", "GGML Vulkan"),
        ("ggml-cpu.dll", "GGML CPU"),
        ("onnxruntime.dll", "ONNX Runtime"),
        ("onnxruntime_providers_tensorrt_rtx.dll", "TensorRT-RTX"),
        ("onnxruntime_providers_cuda.dll", "CUDA"),
    ];
    for (dll, label) in probes {
        if app_dir.join(dll).is_file() {
            out.push(label.to_string());
        }
    }
    out
}

/// Optional execution mode hint serialized in Photon `Submit` frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ForcedExecution {
    Auto,
    Cpu,
    Gpu,
}

impl ForcedExecution {
    pub const fn wire_str(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Cpu => "Cpu",
            Self::Gpu => "Gpu",
        }
    }
}

/// Encode canonical Photon `dsp-settings-v1:` binary field used inside `Submit.settings`.
///
/// Format observed in `iZotope Photon 2027.exe` (`0x1407a95e0`):
/// `b"dsp-settings-v1:"` + `o2:s9:algorithm<algo_obj>s9:inference<inference_obj>`,
/// where strings encode as `s<len>:<utf8>` and ordered maps as `o<count>:<k><v>...`.
pub fn encode_dsp_settings_v1(
    algorithm: StemAlgorithm,
    drum_input: Option<&str>,
    model_version: Option<&str>,
) -> Result<Vec<u8>, String> {
    let algo_id = algorithm.photon_id().ok_or_else(|| {
        format!(
            "algorithm '{}' is a local ONNX fallback and has no Photon algorithm ID",
            algorithm.label()
        )
    })?;

    let mut algo_fields = BTreeMap::new();
    if algorithm == StemAlgorithm::DrumSep {
        algo_fields.insert("input".to_string(), drum_input.unwrap_or("full-dirty-mix"));
    }

    let mut out = Vec::with_capacity(128);
    out.extend_from_slice(b"dsp-settings-v1:");
    out.extend_from_slice(b"o2:");
    write_tagged_str(&mut out, "algorithm");
    out.extend_from_slice(b"o2:");
    write_tagged_str(&mut out, "fields");
    write_str_map(&mut out, &algo_fields);
    write_tagged_str(&mut out, "id");
    write_tagged_str(&mut out, algo_id);

    write_tagged_str(&mut out, "inference");
    if let Some(ver) = model_version {
        out.extend_from_slice(b"o1:");
        write_tagged_str(&mut out, "version");
        write_tagged_str(&mut out, ver);
    } else {
        out.extend_from_slice(b"o0:");
    }
    Ok(out)
}

fn write_tagged_str(out: &mut Vec<u8>, s: &str) {
    out.extend_from_slice(format!("s{}:{s}", s.len()).as_bytes());
}

fn write_str_map(out: &mut Vec<u8>, entries: &BTreeMap<String, &str>) {
    out.extend_from_slice(format!("o{}:", entries.len()).as_bytes());
    for (k, v) in entries {
        write_tagged_str(out, k);
        write_tagged_str(out, v);
    }
}

/// Encode Photon v2 outer envelope:
/// `[2, {"generation": generation, "operation": operation, "message": [tag, payload]}]`.
pub fn encode_wire_envelope(generation: u64, operation: u64, tag: &str, payload: Value) -> Vec<u8> {
    Value::Array(vec![
        Value::UInt(PHOTON_PROTOCOL_VERSION),
        Value::map(vec![
            ("generation", Value::UInt(generation)),
            ("operation", Value::UInt(operation)),
            ("message", Value::variant(tag, payload)),
        ]),
    ])
    .to_vec()
}

/// Decoded Photon v2 control or terminal message.
#[derive(Debug, Clone, PartialEq)]
pub struct WireEnvelope {
    pub generation: u64,
    pub operation: u64,
    pub tag: String,
    pub payload: Value,
}

impl WireEnvelope {
    /// Decode a Photon v2 MessagePack envelope.
    pub fn decode(bytes: &[u8]) -> Result<Self, String> {
        let val = Value::from_slice(bytes).map_err(|e| e.to_string())?;
        let arr = val
            .as_array()
            .ok_or_else(|| "expected outer [version, body] array".to_string())?;
        if arr.len() != 2 {
            return Err(format!("expected 2-element outer envelope, got {}", arr.len()));
        }
        let version = arr[0]
            .as_u64()
            .ok_or_else(|| "expected integer protocol version".to_string())?;
        if version != PHOTON_PROTOCOL_VERSION {
            return Err(format!(
                "protocol version mismatch: expected {PHOTON_PROTOCOL_VERSION}, got {version}"
            ));
        }
        let generation = arr[1]
            .get("generation")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let operation = arr[1]
            .get("operation")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let (tag, payload) = arr[1]
            .get("message")
            .and_then(Value::as_variant)
            .ok_or_else(|| "missing [tag, payload] message variant".to_string())?;
        Ok(Self {
            generation,
            operation,
            tag: tag.to_string(),
            payload: payload.clone(),
        })
    }
}

/// Build the `Hello` handshake payload sent over the Client -> Server control ring.
pub fn build_hello_message(
    install: &PhotonInstall,
    generation: u64,
    operation: u64,
    residency: &str,
) -> Vec<u8> {
    let budget = Value::map(vec![
        ("hostBudget", Value::Nil),
        ("applicationHeadroom", Value::Nil),
        ("deviceHeadroom", Value::Nil),
        ("unknownHostPerModel", Value::Nil),
        ("acquisitionSlackPerModel", Value::Nil),
        ("retention", Value::Nil),
        ("cpu", Value::Nil),
        ("gpu", Value::Nil),
    ]);
    let library_folder = install
        .models_dir
        .parent()
        .unwrap_or(&install.models_dir)
        .to_string_lossy()
        .to_string();
    let payload = Value::map(vec![
        ("libraryFolder", Value::Str(library_folder)),
        ("residency", Value::variant(residency, budget)),
        (
            "database",
            Value::Str(install.database_path.to_string_lossy().to_string()),
        ),
        (
            "models",
            Value::Str(install.models_dir.to_string_lossy().to_string()),
        ),
    ]);
    encode_wire_envelope(generation, operation, "Hello", payload)
}

/// Encode stereo/multi-channel interleaved `f32` audio into Photon's MessagePack `Audio` variant.
pub fn encode_audio_variant(frames: usize, channels: usize, sample_rate_hz: u32, samples: &[f32]) -> Value {
    let mut bytes = Vec::with_capacity(samples.len() * 4);
    for &s in samples {
        bytes.extend_from_slice(&s.to_le_bytes());
    }
    Value::variant(
        "Audio",
        Value::map(vec![
            ("frames", Value::UInt(frames as u64)),
            ("channels", Value::UInt(channels as u64)),
            ("sampleRateHz", Value::UInt(sample_rate_hz as u64)),
            ("samples", Value::Bin(bytes)),
        ]),
    )
}

/// Decode Photon's `["Audio", {"frames", "channels", "sampleRateHz", "samples": bin}]` variant.
pub fn decode_audio_variant(val: &Value) -> Result<(usize, usize, u32, Vec<f32>), String> {
    let (tag, inner) = val
        .as_variant()
        .ok_or_else(|| "expected Audio variant".to_string())?;
    if tag != "Audio" {
        return Err(format!("expected Audio tag, got {tag}"));
    }
    let frames = inner
        .get("frames")
        .and_then(Value::as_u64)
        .ok_or_else(|| "missing Audio.frames".to_string())? as usize;
    let channels = inner
        .get("channels")
        .and_then(Value::as_u64)
        .ok_or_else(|| "missing Audio.channels".to_string())? as usize;
    let sample_rate = inner
        .get("sampleRateHz")
        .and_then(Value::as_u64)
        .ok_or_else(|| "missing Audio.sampleRateHz".to_string())? as u32;
    let raw = inner
        .get("samples")
        .and_then(Value::as_bytes)
        .ok_or_else(|| "missing Audio.samples bin".to_string())?;
    if !raw.len().is_multiple_of(4) {
        return Err(format!("Audio.samples byte count {} is not multiple of 4", raw.len()));
    }
    let mut out = Vec::with_capacity(raw.len() / 4);
    for chunk in raw.chunks_exact(4) {
        out.push(f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]));
    }
    Ok((frames, channels, sample_rate, out))
}

/// Single-producer / single-consumer lock-free ring buffer accessor operating over a mapped byte slice.
///
/// Matches Photon's `0x14016ea90` (read) and `0x14016ec00` (write) semantics:
/// - `write_idx` at offset `0x00`
/// - `read_idx` at offset `0x40`
/// - `8` slots starting at `0x44`, stride `0x40004` (`u32 len` + `u8[0x40000]`).
pub fn ring_try_write(ring_bytes: &mut [u8], payload: &[u8]) -> Result<bool, String> {
    if ring_bytes.len() < RING_TOTAL_BYTES {
        return Err("ring slice smaller than RING_TOTAL_BYTES".to_string());
    }
    if payload.len() > RING_MAX_PAYLOAD_BYTES {
        return Err(format!(
            "control message ({} bytes) exceeds 256 KiB slot",
            payload.len()
        ));
    }

    // SAFETY: `ring_bytes` is bounds-checked >= RING_TOTAL_BYTES and 4-byte aligned SHM or aligned buffer.
    let write_idx = unsafe { &*(ring_bytes.as_ptr() as *const AtomicU32) };
    let read_idx = unsafe { &*(ring_bytes.as_ptr().add(RING_READ_IDX_OFFSET) as *const AtomicU32) };

    let w = write_idx.load(Ordering::Relaxed);
    let r = read_idx.load(Ordering::Acquire);
    if w.wrapping_sub(r) >= RING_SLOTS as u32 {
        return Ok(false);
    }

    let slot_idx = (w as usize) & (RING_SLOTS - 1);
    let slot_base = RING_DATA_OFFSET + slot_idx * RING_SLOT_STRIDE;
    let len_bytes = (payload.len() as u32).to_le_bytes();
    ring_bytes[slot_base..slot_base + 4].copy_from_slice(&len_bytes);
    ring_bytes[slot_base + 4..slot_base + 4 + payload.len()].copy_from_slice(payload);

    write_idx.store(w.wrapping_add(1), Ordering::Release);
    Ok(true)
}

/// Try to pop the next message from an 8-slot lock-free ring buffer slice.
pub fn ring_try_read(ring_bytes: &mut [u8]) -> Result<Option<Vec<u8>>, String> {
    if ring_bytes.len() < RING_TOTAL_BYTES {
        return Err("ring slice smaller than RING_TOTAL_BYTES".to_string());
    }
    let write_idx = unsafe { &*(ring_bytes.as_ptr() as *const AtomicU32) };
    let read_idx = unsafe { &*(ring_bytes.as_ptr().add(RING_READ_IDX_OFFSET) as *const AtomicU32) };

    let r = read_idx.load(Ordering::Relaxed);
    let w = write_idx.load(Ordering::Acquire);
    if w == r {
        return Ok(None);
    }
    if w.wrapping_sub(r) > RING_SLOTS as u32 {
        return Err("invalid inference channel indices".to_string());
    }

    let slot_idx = (r as usize) & (RING_SLOTS - 1);
    let slot_base = RING_DATA_OFFSET + slot_idx * RING_SLOT_STRIDE;
    let len = u32::from_le_bytes([
        ring_bytes[slot_base],
        ring_bytes[slot_base + 1],
        ring_bytes[slot_base + 2],
        ring_bytes[slot_base + 3],
    ]) as usize;
    if len > RING_MAX_PAYLOAD_BYTES {
        return Err(format!("invalid inference frame length: {len}"));
    }
    let out = ring_bytes[slot_base + 4..slot_base + 4 + len].to_vec();
    read_idx.store(r.wrapping_add(1), Ordering::Release);
    Ok(Some(out))
}

/// Progress reported by the Photon server during a stem separation request.
#[derive(Debug, Clone)]
pub struct PhotonProgress {
    pub stage: String,
    pub fraction: f64,
}

/// Separated output stems returned by a single Photon `Submit` call.
#[derive(Debug, Clone)]
pub struct PhotonSeparationResult {
    pub frames: usize,
    pub channels: usize,
    pub sample_rate: u32,
    /// Map of normalized lowercase stem name (`"vocals"`, `"drums"`, etc.) -> interleaved `f32` audio.
    pub stems: BTreeMap<String, Vec<f32>>,
}

#[cfg(windows)]
mod win_transport {
    use super::*;
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::process::{Child, Command};
    use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};

    use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, HANDLE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JobObjectExtendedLimitInformation, SetInformationJobObject,
    };
    use windows_sys::Win32::System::Memory::{
        CreateFileMappingW, FILE_MAP_ALL_ACCESS, MapViewOfFile, OpenFileMappingW, PAGE_READWRITE,
        UnmapViewOfFile,
    };
    use windows_sys::Win32::System::SystemInformation::GetTickCount64;
    use windows_sys::Win32::System::Threading::{CREATE_NO_WINDOW, GetCurrentProcessId};
    use std::os::windows::process::CommandExt;

    static CHANNEL_SEQ: AtomicU64 = AtomicU64::new(1);

    fn to_wide_null(s: &str) -> Vec<u16> {
        OsStr::new(s)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    struct MappedRegion {
        handle: HANDLE,
        ptr: *mut u8,
        len: usize,
    }

    // SAFETY: The mapped SHM view outlives `&mut` access through owned `PhotonSession`.
    unsafe impl Send for MappedRegion {}

    impl MappedRegion {
        fn open_existing(name: &str, len: usize) -> Result<Self, String> {
            let wide = to_wide_null(name);
            let handle = unsafe { OpenFileMappingW(FILE_MAP_ALL_ACCESS, 0, wide.as_ptr()) };
            if handle.is_null() {
                return Err(format!(
                    "OpenFileMappingW({name}) failed (win32 err {})",
                    unsafe { GetLastError() }
                ));
            }
            let ptr = unsafe { MapViewOfFile(handle, FILE_MAP_ALL_ACCESS, 0, 0, len) }.Value
                as *mut u8;
            if ptr.is_null() {
                let err = unsafe { GetLastError() };
                unsafe { CloseHandle(handle) };
                return Err(format!("MapViewOfFile({name}) failed (win32 err {err})"));
            }
            Ok(Self { handle, ptr, len })
        }

        fn create_new(name: &str, len: usize) -> Result<Self, String> {
            let wide = to_wide_null(name);
            let hi = ((len as u64) >> 32) as u32;
            let lo = (len as u64 & 0xffff_ffff) as u32;
            let handle = unsafe {
                CreateFileMappingW(
                    INVALID_HANDLE_VALUE,
                    std::ptr::null(),
                    PAGE_READWRITE,
                    hi,
                    lo,
                    wide.as_ptr(),
                )
            };
            if handle.is_null() {
                return Err(format!(
                    "CreateFileMappingW({name}) failed (win32 err {})",
                    unsafe { GetLastError() }
                ));
            }
            let ptr = unsafe { MapViewOfFile(handle, FILE_MAP_ALL_ACCESS, 0, 0, len) }.Value
                as *mut u8;
            if ptr.is_null() {
                let err = unsafe { GetLastError() };
                unsafe { CloseHandle(handle) };
                return Err(format!("MapViewOfFile({name}) failed (win32 err {err})"));
            }
            Ok(Self { handle, ptr, len })
        }

        unsafe fn as_mut_slice(&mut self, offset: usize, len: usize) -> &mut [u8] {
            debug_assert!(offset + len <= self.len);
            unsafe { std::slice::from_raw_parts_mut(self.ptr.add(offset), len) }
        }
    }

    impl Drop for MappedRegion {
        fn drop(&mut self) {
            unsafe {
                if !self.ptr.is_null() {
                    let view = windows_sys::Win32::System::Memory::MEMORY_MAPPED_VIEW_ADDRESS {
                        Value: self.ptr as *mut _,
                    };
                    UnmapViewOfFile(view);
                }
                if !self.handle.is_null() {
                    CloseHandle(self.handle);
                }
            }
        }
    }

    struct OwnedJob(HANDLE);
    unsafe impl Send for OwnedJob {}

    impl OwnedJob {
        fn new_kill_on_close() -> Result<Self, String> {
            let handle = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
            if handle.is_null() {
                return Err(format!("CreateJobObjectW failed ({})", unsafe { GetLastError() }));
            }
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let ok = unsafe {
                SetInformationJobObject(
                    handle,
                    JobObjectExtendedLimitInformation,
                    (&info as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                    std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                )
            };
            if ok == 0 {
                let err = unsafe { GetLastError() };
                unsafe { CloseHandle(handle) };
                return Err(format!("SetInformationJobObject failed ({err})"));
            }
            Ok(Self(handle))
        }

        fn assign(&self, child: &Child) {
            use std::os::windows::io::AsRawHandle;
            let raw = child.as_raw_handle() as HANDLE;
            unsafe {
                AssignProcessToJobObject(self.0, raw);
            }
        }
    }

    impl Drop for OwnedJob {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe { CloseHandle(self.0) };
            }
        }
    }

    /// Active Win32 SHM session connected to an authorized `photon_inference.exe --serve` daemon.
    pub struct PhotonSession {
        channel: MappedRegion,
        registry: MappedRegion,
        slot_index: usize,
        slot_seq: u64,
        generation: u64,
        next_operation: u64,
        _child: Option<Child>,
        _job: Option<OwnedJob>,
    }

    impl PhotonSession {
        /// Connect to an existing Photon shared inference server or spawn `photon_inference.exe --serve`
        /// under a Job Object with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`.
        pub fn connect_or_spawn(install: &PhotonInstall, timeout: Duration) -> Result<Self, String> {
            let deadline = Instant::now() + timeout;
            let mut spawned_child: Option<Child> = None;
            let mut owned_job: Option<OwnedJob> = None;

            let registry = match MappedRegion::open_existing(
                PHOTON_REGISTRY_SHM_NAME,
                PHOTON_REGISTRY_TOTAL_BYTES,
            ) {
                Ok(reg) => reg,
                Err(_) => {
                    let job = OwnedJob::new_kill_on_close()?;
                    let mut cmd = Command::new(&install.inference_exe);
                    cmd.arg("--serve")
                        .arg(&install.database_path)
                        .arg(&install.models_dir)
                        .creation_flags(CREATE_NO_WINDOW);
                    if let Some(dir) = install.inference_exe.parent() {
                        cmd.current_dir(dir);
                    }
                    let child = cmd.spawn().map_err(|e| {
                        format!(
                            "failed to spawn {}: {e}",
                            install.inference_exe.display()
                        )
                    })?;
                    job.assign(&child);
                    spawned_child = Some(child);
                    owned_job = Some(job);

                    loop {
                        if let Ok(reg) = MappedRegion::open_existing(
                            PHOTON_REGISTRY_SHM_NAME,
                            PHOTON_REGISTRY_TOTAL_BYTES,
                        ) {
                            break reg;
                        }
                        if Instant::now() >= deadline {
                            return Err("timed out waiting for Photon inference registry SHM".to_string());
                        }
                        std::thread::sleep(Duration::from_millis(25));
                    }
                }
            };

            let seq_num = CHANNEL_SEQ.fetch_add(1, AtomicOrdering::Relaxed);
            let tick = unsafe { GetTickCount64() };
            let pid = unsafe { GetCurrentProcessId() };
            let chan_name =
                format!("Local\\photon-inference-{tick}-{seq_num}-{pid}-channel-v2-339739968-2");

            let channel = MappedRegion::create_new(&chan_name, PHOTON_CHANNEL_TOTAL_BYTES)?;
            unsafe {
                std::ptr::write_bytes(channel.ptr, 0, PHOTON_S2C_RING_OFFSET + RING_TOTAL_BYTES);
                // Active client flag (`1`) + initial tick at +0x410 / +0x418.
                *(channel.ptr.add(PHOTON_CLIENT_STATE_OFFSET) as *mut u32) = 1;
                *(channel.ptr.add(PHOTON_HEARTBEAT_OFFSET) as *mut u64) = tick;
            }

            let name_wide = to_wide_null(&chan_name);
            if name_wide.len() > PHOTON_REGISTRY_MAX_NAME_U16 {
                return Err("inference channel name exceeds 128 wchar limit".to_string());
            }

            // Claim one of the 64 registry slots via CAS `0 -> 1`, copy channel name + seq, publish `2`.
            let (slot_index, slot_seq) = unsafe {
                let seq_gen = &*(registry.ptr.add(PHOTON_REGISTRY_SEQ_OFFSET) as *const AtomicU64);
                let mut found = None;
                for idx in 0..PHOTON_REGISTRY_SLOTS {
                    let slot_ptr = registry
                        .ptr
                        .add(PHOTON_REGISTRY_HEADER_BYTES + idx * PHOTON_REGISTRY_SLOT_STRIDE);
                    let state = &*(slot_ptr as *const AtomicU32);
                    if state
                        .compare_exchange(
                            REG_SLOT_FREE,
                            REG_SLOT_CLAIMING,
                            AtomicOrdering::AcqRel,
                            AtomicOrdering::Acquire,
                        )
                        .is_ok()
                    {
                        let slot_name = slot_ptr.add(0x18) as *mut u16;
                        std::ptr::write_bytes(slot_name, 0, PHOTON_REGISTRY_MAX_NAME_U16);
                        std::ptr::copy_nonoverlapping(name_wide.as_ptr(), slot_name, name_wide.len());
                        let seq = seq_gen.fetch_add(1, AtomicOrdering::AcqRel) + 1;
                        *(slot_ptr.add(0x08) as *mut u64) = seq;
                        state.store(REG_SLOT_PENDING, AtomicOrdering::Release);
                        found = Some((idx, seq));
                        break;
                    }
                }
                found.ok_or_else(|| "Photon inference server registry is full (64 slots)".to_string())?
            };

            // Wait for server ACK at `slot + 0x10 == slot_seq`.
            loop {
                let ack = unsafe {
                    let slot_ptr = registry
                        .ptr
                        .add(PHOTON_REGISTRY_HEADER_BYTES + slot_index * PHOTON_REGISTRY_SLOT_STRIDE);
                    *(slot_ptr.add(0x10) as *const u64)
                };
                if ack == slot_seq {
                    break;
                }
                if Instant::now() >= deadline {
                    return Err("timed out waiting for Photon inference server ACK".to_string());
                }
                std::thread::sleep(Duration::from_millis(10));
            }

            let mut session = Self {
                channel,
                registry,
                slot_index,
                slot_seq,
                generation: 1,
                next_operation: 1,
                _child: spawned_child,
                _job: owned_job,
            };

            // Exchange `Hello` / `HelloReply`.
            let op = session.alloc_op();
            let hello = build_hello_message(install, session.generation, op, "Auto");
            session.write_c2s(&hello)?;
            loop {
                if let Some(env) = session.try_read_s2c()?
                    && env.tag == "HelloReply"
                {
                    break;
                }
                if Instant::now() >= deadline {
                    return Err("timed out waiting for Photon HelloReply".to_string());
                }
                std::thread::sleep(Duration::from_millis(10));
            }

            Ok(session)
        }

        fn alloc_op(&mut self) -> u64 {
            let op = self.next_operation;
            self.next_operation += 1;
            op
        }

        fn write_c2s(&mut self, msg: &[u8]) -> Result<(), String> {
            let slice = unsafe { self.channel.as_mut_slice(PHOTON_C2S_RING_OFFSET, RING_TOTAL_BYTES) };
            let deadline = Instant::now() + Duration::from_secs(5);
            loop {
                if ring_try_write(slice, msg)? {
                    return Ok(());
                }
                if Instant::now() >= deadline {
                    return Err("Photon C2S control ring full timeout".to_string());
                }
                std::thread::sleep(Duration::from_millis(5));
            }
        }

        fn try_read_s2c(&mut self) -> Result<Option<WireEnvelope>, String> {
            let slice = unsafe { self.channel.as_mut_slice(PHOTON_S2C_RING_OFFSET, RING_TOTAL_BYTES) };
            let Some(bytes) = ring_try_read(slice)? else {
                return Ok(None);
            };
            WireEnvelope::decode(&bytes).map(Some)
        }

        /// Submit an interleaved `f32` audio chunk to Photon for stem separation and await completion.
        pub fn separate_chunk(
            &mut self,
            algorithm: StemAlgorithm,
            frames: usize,
            channels: usize,
            sample_rate: u32,
            interleaved: &[f32],
            forced: ForcedExecution,
            mut on_progress: impl FnMut(PhotonProgress),
        ) -> Result<PhotonSeparationResult, String> {
            let settings = encode_dsp_settings_v1(algorithm, None, None)?;
            let op = self.alloc_op();
            let audio_val = encode_audio_variant(frames, channels, sample_rate, interleaved);
            let submit_payload = Value::map(vec![
                ("settings", Value::Bin(settings)),
                ("input", audio_val),
                ("forcedExecution", Value::Str(forced.wire_str().to_string())),
                ("priority", Value::Int(0)),
            ]);
            let submit_frame = encode_wire_envelope(self.generation, op, "Submit", submit_payload);
            if submit_frame.len() > PHOTON_SUBMIT_BULK_BYTES {
                return Err(format!(
                    "Submit frame ({} bytes) exceeds 64 MiB SHM bulk region",
                    submit_frame.len()
                ));
            }
            unsafe {
                let bulk = self
                    .channel
                    .as_mut_slice(PHOTON_SUBMIT_BULK_OFFSET, PHOTON_SUBMIT_BULK_BYTES);
                bulk[..submit_frame.len()].copy_from_slice(&submit_frame);
            }

            let ctrl_submit = encode_wire_envelope(
                self.generation,
                op,
                "Submit",
                Value::map(vec![("size", Value::UInt(submit_frame.len() as u64))]),
            );
            self.write_c2s(&ctrl_submit)?;

            let deadline = Instant::now() + Duration::from_secs(120);
            loop {
                if let Some(env) = self.try_read_s2c()?
                    && env.operation == op
                {
                    match env.tag.as_str() {
                        "Progress" => {
                            let stage = env
                                .payload
                                .get("stage")
                                .and_then(Value::as_str)
                                .unwrap_or("Processing")
                                .to_string();
                            let fraction = env
                                .payload
                                .get("fraction")
                                .and_then(Value::as_f64)
                                .unwrap_or(0.0);
                            on_progress(PhotonProgress { stage, fraction });
                        }
                        "Terminal" => {
                            let Some((t_tag, t_payload)) = env.payload.as_variant() else {
                                return Err("malformed Terminal payload".to_string());
                            };
                            match t_tag {
                                "Failure" => {
                                    let reason = t_payload
                                        .get("reason")
                                        .and_then(Value::as_str)
                                        .unwrap_or("unknown inference error");
                                    return Err(format!("Photon inference failed: {reason}"));
                                }
                                "Result" => {
                                    return parse_terminal_result(&self.channel, t_payload, sample_rate);
                                }
                                other => {
                                    return Err(format!("unexpected Terminal variant '{other}'"));
                                }
                            }
                        }
                        _ => {}
                    }
                }
                if Instant::now() >= deadline {
                    return Err("timed out waiting for Photon inference Result".to_string());
                }
                std::thread::sleep(Duration::from_millis(5));
            }
        }
    }

    impl Drop for PhotonSession {
        fn drop(&mut self) {
            unsafe {
                *(self.channel.ptr.add(PHOTON_CLIENT_STATE_OFFSET) as *mut u32) = 0;
                let slot_ptr = self
                    .registry
                    .ptr
                    .add(PHOTON_REGISTRY_HEADER_BYTES + self.slot_index * PHOTON_REGISTRY_SLOT_STRIDE);
                let cur_seq = *(slot_ptr.add(0x08) as *const u64);
                if cur_seq == self.slot_seq {
                    let state = &*(slot_ptr as *const AtomicU32);
                    let _ = state.compare_exchange(
                        REG_SLOT_PENDING,
                        REG_SLOT_FREE,
                        AtomicOrdering::AcqRel,
                        AtomicOrdering::Acquire,
                    );
                }
            }
        }
    }

    fn parse_terminal_result(
        channel: &MappedRegion,
        payload: &Value,
        default_sr: u32,
    ) -> Result<PhotonSeparationResult, String> {
        let result_val = if let Some(bulk_len) = payload.get("size").and_then(Value::as_u64) {
            let n = usize::try_from(bulk_len).unwrap_or(0).min(PHOTON_RESULT_BULK_BYTES);
            let slice = unsafe {
                std::slice::from_raw_parts(channel.ptr.add(PHOTON_RESULT_BULK_OFFSET), n)
            };
            let env = WireEnvelope::decode(slice)?;
            env.payload
        } else {
            payload.clone()
        };

        let mut stems = BTreeMap::new();
        let mut out_frames = 0usize;
        let mut out_channels = 2usize;
        let mut out_sr = default_sr;

        let blocks = result_val
            .get("blocks")
            .and_then(Value::as_array)
            .unwrap_or(&[]);
        for blk in blocks {
            if let Some(stem_name) = blk.get("stem").and_then(Value::as_str)
                && let Some(audio) = blk.get("audio")
                && let Ok((f, ch, sr, samples)) = decode_audio_variant(audio)
            {
                out_frames = out_frames.max(f);
                out_channels = ch;
                out_sr = sr;
                stems.insert(stem_name.to_ascii_lowercase(), samples);
            }
        }
        if stems.is_empty()
            && let Some(arr) = result_val.get("payloads").and_then(Value::as_array)
        {
            for p in arr {
                if let Some(stem_name) = p.get("stem").and_then(Value::as_str)
                    && let Some(audio) = p.get("audio")
                    && let Ok((f, ch, sr, samples)) = decode_audio_variant(audio)
                {
                    out_frames = out_frames.max(f);
                    out_channels = ch;
                    out_sr = sr;
                    stems.insert(stem_name.to_ascii_lowercase(), samples);
                }
            }
        }

        if stems.is_empty() {
            return Err("Photon Result contained no decoded stem audio blocks".to_string());
        }
        Ok(PhotonSeparationResult {
            frames: out_frames,
            channels: out_channels,
            sample_rate: out_sr,
            stems,
        })
    }
}

#[cfg(windows)]
pub use win_transport::PhotonSession;

#[cfg(not(windows))]
pub struct PhotonSession;

#[cfg(not(windows))]
impl PhotonSession {
    pub fn connect_or_spawn(_install: &PhotonInstall, _timeout: Duration) -> Result<Self, String> {
        Err("Photon Windows SHM IPC is only supported on Windows targets".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encode_dsp_settings_matches_canonical_prefix() {
        let bytes = encode_dsp_settings_v1(StemAlgorithm::Music4Stems, None, None).unwrap();
        let text = std::str::from_utf8(&bytes).unwrap();
        assert!(text.starts_with("dsp-settings-v1:o2:s9:algorithmo2:"));
        assert!(text.contains("s2:ids5:stem1"));
        assert!(text.contains("s9:inferenceo0:"));

        let drum_bytes = encode_dsp_settings_v1(StemAlgorithm::DrumSep, None, Some("v2")).unwrap();
        let drum_text = std::str::from_utf8(&drum_bytes).unwrap();
        assert!(drum_text.contains("s5:inputs14:full-dirty-mix"));
        assert!(drum_text.contains("s7:versions2:v2"));

        assert!(encode_dsp_settings_v1(StemAlgorithm::HtDemucs4, None, None).is_err());
    }

    #[test]
    fn wire_envelope_and_audio_roundtrip() {
        let audio = encode_audio_variant(2, 2, 44_100, &[0.1, -0.1, 0.25, -0.25]);
        let (f, ch, sr, samples) = decode_audio_variant(&audio).unwrap();
        assert_eq!((f, ch, sr), (2, 2, 44_100));
        assert_eq!(samples, vec![0.1, -0.1, 0.25, -0.25]);

        let frame = encode_wire_envelope(7, 9, "Cancel", Value::Nil);
        let decoded = WireEnvelope::decode(&frame).unwrap();
        assert_eq!(decoded.generation, 7);
        assert_eq!(decoded.operation, 9);
        assert_eq!(decoded.tag, "Cancel");
    }

    #[test]
    fn lock_free_ring_buffer_fifo_and_wrap() {
        let mut backing = vec![0u8; RING_TOTAL_BYTES];
        for i in 0..10u32 {
            if i < 8 {
                assert!(ring_try_write(&mut backing, &format!("msg-{i}").into_bytes()).unwrap());
            } else {
                // Full at 8 messages before reading.
                assert!(!ring_try_write(&mut backing, b"overflow").unwrap());
            }
        }
        // Pop 3, push 3 to exercise modulo-8 wraparound.
        for i in 0..3 {
            let msg = ring_try_read(&mut backing).unwrap().unwrap();
            assert_eq!(msg, format!("msg-{i}").into_bytes());
        }
        for i in 8..11 {
            assert!(ring_try_write(&mut backing, &format!("msg-{i}").into_bytes()).unwrap());
        }
        for i in 3..11 {
            let msg = ring_try_read(&mut backing).unwrap().unwrap();
            assert_eq!(msg, format!("msg-{i}").into_bytes());
        }
        assert!(ring_try_read(&mut backing).unwrap().is_none());
    }
}
