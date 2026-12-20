//! Out-of-process Native VST3 & CLAP Plugin Host (`V2-073`).
//!
//! Provides:
//! - Real Windows `.vst3` / `.clap` directory discovery, `moduleinfo.json` parsing, and PE32+ validation
//! - Dynamic `LoadLibraryW` / `GetProcAddress` / `FreeLibrary` ABI loader for CLAP (`clap_entry`)
//!   and VST3 (`GetPluginFactory` / `InitDll` / `ExitDll`) shared libraries
//! - Live native VST3/CLAP subprocess audio ring buffer streaming:
//!   - Win32 shared-memory (and in-memory testable) lock-free SPSC ring frame exchange (`SharedAudioRing`)
//!   - Non-blocking RT-thread `rtrb` audio ring streamer (`LockFreePluginRingStream`)
//! - Native plugin editor window lifecycle (`IPlugView` / `clap_gui`) with Win64 parent `HWND`
//!   attach/resize/show/hide/close (`Win32PluginHostWindow`, `PluginEditorSession`) and mockable tests
//! - Crash-isolated subprocess worker IPC bridge (`SubprocessPluginBridge`) implementing
//!   `combine_engine::plugin_runtime::Vst3BridgeTransport` + worker loop (`serve_plugin_worker`)
//! - Clean mapping into `combine_engine::plugin_runtime::{PluginHost, DeckInsertBank, ParamUpdateTx}`
//!   and `combine_engine::deck_dsp::{DeckDsp, DeckInsertSlotRef}`
//!
//! Boundary rule: zero `egui` or `eframe`. All OS FFI / `LoadLibrary` / subprocess spawn lives here,
//! keeping `combine-engine` completely free of OS dependencies.

use std::cell::UnsafeCell;
use std::collections::HashSet;
use std::mem::MaybeUninit;
use std::sync::{Arc, Mutex, mpsc};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::ffi::{CStr, c_char, c_void};
use std::fs::{self, File};
use std::io::{self, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread::JoinHandle;
use std::time::Duration;

use combine_api::plugin_host::{
    ParameterId, ParameterValue, PluginBoundaryError, PluginDescriptor, PluginFormat, PluginId,
};
use combine_engine::deck_dsp::{DeckDsp, DeckInsertSlotRef};
use combine_engine::plugin_runtime::{
    ClapGainBlock, DeckInsertBank, OutOfProcessPlugin, OutOfProcessVst3Plugin, ParamUpdateTx,
    ParameterSpec, PluginBlock, PluginCatalogEntry, PluginHost, PluginRegistry, Vst3BridgeTransport,
    Vst3IpcCodec, Vst3IpcOp,
};

// -----------------------------------------------------------------------------
// PE header & Windows .vst3 / .clap discovery
// -----------------------------------------------------------------------------

/// Target CPU architecture detected from a PE binary header.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PeArch {
    X64,
    X86,
    Arm64,
    Unknown,
}

/// Inspect a file's PE header without loading or executing any DLL code.
pub fn inspect_pe_arch(path: &Path) -> Option<PeArch> {
    let mut f = File::open(path).ok()?;
    let mut dos = [0u8; 64];
    f.read_exact(&mut dos).ok()?;
    if &dos[0..2] != b"MZ" {
        return None;
    }
    let pe_offset = u32::from_le_bytes([dos[60], dos[61], dos[62], dos[63]]) as u64;
    if pe_offset < 64 || pe_offset > 16 * 1024 * 1024 {
        return None;
    }
    use std::io::Seek;
    f.seek(io::SeekFrom::Start(pe_offset)).ok()?;
    let mut pe_hdr = [0u8; 6];
    f.read_exact(&mut pe_hdr).ok()?;
    if &pe_hdr[0..4] != b"PE\0\0" {
        return None;
    }
    let machine = u16::from_le_bytes([pe_hdr[4], pe_hdr[5]]);
    Some(match machine {
        0x8664 => PeArch::X64,
        0x014c => PeArch::X86,
        0xAA64 => PeArch::Arm64,
        _ => PeArch::Unknown,
    })
}

/// Deterministic 64-bit FNV-1a plugin identifier derived from format + canonicalized path.
pub fn stable_plugin_id(format: PluginFormat, path: &Path) -> PluginId {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let tag = match format {
        PluginFormat::Clap => b"clap-in:" as &[u8],
        PluginFormat::ClapAdapter => b"clap-ext:",
        PluginFormat::Vst3Adapter => b"vst3-ext:",
        PluginFormat::DevKit => b"devkit:",
    };
    for &b in tag {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    let norm = path.to_string_lossy().replace('\\', "/").to_ascii_lowercase();
    for b in norm.as_bytes() {
        hash ^= *b as u64;
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    PluginId(hash.max(1))
}

/// Return standard Windows `.vst3` discovery directories.
pub fn default_vst3_search_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(common) = std::env::var("CommonProgramFiles")
        && !common.trim().is_empty()
    {
        dirs.push(PathBuf::from(common).join("VST3"));
    }
    if let Ok(pf) = std::env::var("ProgramFiles")
        && !pf.trim().is_empty()
    {
        let p = PathBuf::from(pf).join("Common Files").join("VST3");
        if !dirs.contains(&p) {
            dirs.push(p);
        }
    }
    if let Ok(local) = std::env::var("LOCALAPPDATA")
        && !local.trim().is_empty()
    {
        dirs.push(PathBuf::from(local).join("Programs").join("Common").join("VST3"));
    }
    let fallback = PathBuf::from(r"C:\Program Files\Common Files\VST3");
    if !dirs.contains(&fallback) {
        dirs.push(fallback);
    }
    dirs
}

/// Return standard Windows `.clap` discovery directories.
pub fn default_clap_search_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(common) = std::env::var("CommonProgramFiles")
        && !common.trim().is_empty()
    {
        dirs.push(PathBuf::from(common).join("CLAP"));
    }
    if let Ok(pf) = std::env::var("ProgramFiles")
        && !pf.trim().is_empty()
    {
        let p = PathBuf::from(pf).join("Common Files").join("CLAP");
        if !dirs.contains(&p) {
            dirs.push(p);
        }
    }
    if let Ok(local) = std::env::var("LOCALAPPDATA")
        && !local.trim().is_empty()
    {
        dirs.push(PathBuf::from(local).join("Programs").join("Common").join("CLAP"));
    }
    let fallback = PathBuf::from(r"C:\Program Files\Common Files\CLAP");
    if !dirs.contains(&fallback) {
        dirs.push(fallback);
    }
    dirs
}

/// Configuration for scanning `.vst3` and `.clap` plugins.
#[derive(Debug, Clone, Default)]
pub struct PluginScanConfig {
    pub vst3_dirs: Vec<PathBuf>,
    pub clap_dirs: Vec<PathBuf>,
    pub include_default_windows_dirs: bool,
    pub blacklist_names: HashSet<String>,
    pub blacklist_ids: HashSet<u64>,
    pub require_x64_pe: bool,
}

impl PluginScanConfig {
    pub fn windows_defaults() -> Self {
        Self {
            vst3_dirs: Vec::new(),
            clap_dirs: Vec::new(),
            include_default_windows_dirs: true,
            blacklist_names: HashSet::new(),
            blacklist_ids: HashSet::new(),
            require_x64_pe: true,
        }
    }

    pub fn custom_only(vst3_dirs: Vec<PathBuf>, clap_dirs: Vec<PathBuf>) -> Self {
        Self {
            vst3_dirs,
            clap_dirs,
            include_default_windows_dirs: false,
            blacklist_names: HashSet::new(),
            blacklist_ids: HashSet::new(),
            require_x64_pe: false,
        }
    }
}

/// Metadata discovered for a single `.vst3` or `.clap` plugin on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveredPlugin {
    pub id: PluginId,
    pub name: String,
    pub vendor: String,
    pub version: String,
    pub format: PluginFormat,
    pub bundle_path: PathBuf,
    pub binary_path: PathBuf,
    pub pe_arch: Option<PeArch>,
    pub blacklisted: bool,
}

impl DiscoveredPlugin {
    pub fn to_catalog_entry(&self, latency_samples: u32) -> PluginCatalogEntry {
        PluginCatalogEntry {
            descriptor: PluginDescriptor {
                id: self.id,
                format: self.format,
                latency_samples,
                in_process: false,
            },
            name: self.name.clone(),
            vendor: self.vendor.clone(),
            version: self.version.clone(),
            parameters: Vec::new(),
        }
    }
}

/// Result of scanning VST3 and CLAP directories.
#[derive(Debug, Clone, Default)]
pub struct PluginScanReport {
    pub plugins: Vec<DiscoveredPlugin>,
    pub skipped_blacklisted: usize,
    pub skipped_non_x64: usize,
    pub scanned_roots: Vec<PathBuf>,
}

impl PluginScanReport {
    /// Register all non-blacklisted discovered plugins into a [`PluginRegistry`].
    pub fn register_into(&self, registry: &mut PluginRegistry) -> usize {
        let mut count = 0usize;
        for p in &self.plugins {
            if p.blacklisted {
                continue;
            }
            if registry.register(p.to_catalog_entry(0)).is_ok() {
                count += 1;
            }
        }
        count
    }
}

/// Scan configured `.vst3` and `.clap` folders without loading untrusted DLLs into the host process.
pub fn scan_plugin_directories(config: &PluginScanConfig) -> PluginScanReport {
    let mut report = PluginScanReport::default();

    let mut vst3_roots = config.vst3_dirs.clone();
    let mut clap_roots = config.clap_dirs.clone();
    if config.include_default_windows_dirs {
        for d in default_vst3_search_dirs() {
            if !vst3_roots.contains(&d) {
                vst3_roots.push(d);
            }
        }
        for d in default_clap_search_dirs() {
            if !clap_roots.contains(&d) {
                clap_roots.push(d);
            }
        }
    }

    for root in vst3_roots {
        report.scanned_roots.push(root.clone());
        if root.is_dir() {
            scan_dir_recursive(&root, PluginFormat::Vst3Adapter, config, &mut report, 0);
        }
    }
    for root in clap_roots {
        report.scanned_roots.push(root.clone());
        if root.is_dir() {
            scan_dir_recursive(&root, PluginFormat::ClapAdapter, config, &mut report, 0);
        }
    }

    report.plugins.sort_by(|a, b| a.binary_path.cmp(&b.binary_path));
    report
}

fn scan_dir_recursive(
    dir: &Path,
    format: PluginFormat,
    config: &PluginScanConfig,
    report: &mut PluginScanReport,
    depth: usize,
) {
    if depth > 6 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let ext = path
            .extension()
            .and_then(|s| s.to_str())
            .map(|s| s.to_ascii_lowercase());

        match format {
            PluginFormat::Vst3Adapter => {
                if ext.as_deref() == Some("vst3") {
                    if path.is_dir() {
                        if let Some(bin) = resolve_vst3_bundle_binary(&path) {
                            record_discovered(&path, &bin, format, config, report);
                        }
                    } else if path.is_file() {
                        record_discovered(&path, &path, format, config, report);
                    }
                    continue;
                }
            }
            PluginFormat::ClapAdapter => {
                if ext.as_deref() == Some("clap") {
                    if path.is_file() {
                        record_discovered(&path, &path, format, config, report);
                    } else if path.is_dir()
                        && let Some(bin) = find_first_file_with_ext(&path, "clap")
                    {
                        record_discovered(&path, &bin, format, config, report);
                    }
                    continue;
                }
            }
            _ => {}
        }

        if path.is_dir() {
            scan_dir_recursive(&path, format, config, report, depth + 1);
        }
    }
}

fn resolve_vst3_bundle_binary(bundle_dir: &Path) -> Option<PathBuf> {
    let x64_dir = bundle_dir.join("Contents").join("x86_64-win");
    if x64_dir.is_dir() {
        if let Some(bin) = find_first_file_with_ext(&x64_dir, "vst3") {
            return Some(bin);
        }
        if let Some(bin) = find_first_file_with_ext(&x64_dir, "dll") {
            return Some(bin);
        }
    }
    find_first_file_with_ext(bundle_dir, "vst3")
}

fn find_first_file_with_ext(dir: &Path, target_ext: &str) -> Option<PathBuf> {
    let entries = fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_file()
            && p.extension()
                .and_then(|s| s.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case(target_ext))
        {
            return Some(p);
        }
    }
    None
}

fn parse_vst3_moduleinfo(bundle_path: &Path) -> Option<(String, String, String)> {
    let info_path = bundle_path.join("Contents").join("Resources").join("moduleinfo.json");
    let raw = fs::read_to_string(info_path).ok()?;
    let val: serde_json::Value = serde_json::from_str(&raw).ok()?;
    let name = val
        .get("Name")
        .and_then(|v| v.as_str())
        .or_else(|| {
            val.get("Classes")
                .and_then(|c| c.as_array())
                .and_then(|a| a.first())
                .and_then(|c| c.get("Name"))
                .and_then(|v| v.as_str())
        })?
        .to_string();
    let vendor = val
        .get("Vendor")
        .and_then(|v| v.as_str())
        .unwrap_or("Unknown")
        .to_string();
    let version = val
        .get("Version")
        .and_then(|v| v.as_str())
        .unwrap_or("1.0")
        .to_string();
    Some((name, vendor, version))
}

fn record_discovered(
    bundle_path: &Path,
    binary_path: &Path,
    format: PluginFormat,
    config: &PluginScanConfig,
    report: &mut PluginScanReport,
) {
    let pe_arch = inspect_pe_arch(binary_path);
    if config.require_x64_pe && pe_arch != Some(PeArch::X64) {
        report.skipped_non_x64 += 1;
        return;
    }

    let fallback_name = bundle_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("UnknownPlugin")
        .to_string();

    let (name, vendor, version) = if format == PluginFormat::Vst3Adapter {
        parse_vst3_moduleinfo(bundle_path)
            .unwrap_or((fallback_name, "ThirdParty".to_string(), "1.0".to_string()))
    } else {
        (fallback_name, "ThirdParty".to_string(), "1.0".to_string())
    };

    let id = stable_plugin_id(format, binary_path);
    let blacklisted = config.blacklist_ids.contains(&id.0)
        || config.blacklist_names.contains(&name.to_ascii_lowercase())
        || config
            .blacklist_names
            .contains(&binary_path.to_string_lossy().to_ascii_lowercase());
    if blacklisted {
        report.skipped_blacklisted += 1;
    }

    report.plugins.push(DiscoveredPlugin {
        id,
        name,
        vendor,
        version,
        format,
        bundle_path: bundle_path.to_path_buf(),
        binary_path: binary_path.to_path_buf(),
        pe_arch,
        blacklisted,
    });
}

// -----------------------------------------------------------------------------
// Native CLAP & VST3 C ABI structures + Dynamic LoadLibrary Loader
// -----------------------------------------------------------------------------

/// Standard CLAP `clap_version_t` C ABI layout.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClapVersion {
    pub major: u32,
    pub minor: u32,
    pub revision: u32,
}

/// Current CLAP C ABI version advertised by the host.
pub const CLAP_VERSION_CURRENT: ClapVersion = ClapVersion {
    major: 1,
    minor: 2,
    revision: 2,
};

/// Standard CLAP event space / event type constants.
pub const CLAP_CORE_EVENT_SPACE_ID: u16 = 0;
pub const CLAP_EVENT_PARAM_VALUE: u16 = 5;
pub const CLAP_PROCESS_CONTINUE: i32 = 1;
pub const CLAP_NAME_SIZE: usize = 256;
pub const CLAP_PATH_SIZE: usize = 1024;

/// Standard CLAP `clap_plugin_entry_t` C ABI layout (`clap_entry` exported symbol).
#[repr(C)]
pub struct ClapPluginEntryAbi {
    pub clap_version: ClapVersion,
    pub init: Option<unsafe extern "C" fn(plugin_path: *const c_char) -> bool>,
    pub deinit: Option<unsafe extern "C" fn()>,
    pub get_factory: Option<unsafe extern "C" fn(factory_id: *const c_char) -> *const c_void>,
}

/// Standard CLAP `clap_plugin_descriptor_t` C ABI layout.
#[repr(C)]
pub struct ClapPluginDescriptorAbi {
    pub clap_version: ClapVersion,
    pub id: *const c_char,
    pub name: *const c_char,
    pub vendor: *const c_char,
    pub url: *const c_char,
    pub manual_url: *const c_char,
    pub support_url: *const c_char,
    pub version: *const c_char,
    pub description: *const c_char,
    pub features: *const *const c_char,
}

/// Standard CLAP `clap_host_t` C ABI layout.
#[repr(C)]
pub struct ClapHostAbi {
    pub clap_version: ClapVersion,
    pub host_data: *mut c_void,
    pub name: *const c_char,
    pub vendor: *const c_char,
    pub url: *const c_char,
    pub version: *const c_char,
    pub get_extension: Option<
        unsafe extern "C" fn(host: *const ClapHostAbi, extension_id: *const c_char) -> *const c_void,
    >,
    pub request_restart: Option<unsafe extern "C" fn(host: *const ClapHostAbi)>,
    pub request_process: Option<unsafe extern "C" fn(host: *const ClapHostAbi)>,
    pub request_callback: Option<unsafe extern "C" fn(host: *const ClapHostAbi)>,
}

/// Standard CLAP `clap_plugin_factory_t` C ABI layout.
#[repr(C)]
pub struct ClapPluginFactoryAbi {
    pub get_plugin_count: Option<unsafe extern "C" fn(factory: *const ClapPluginFactoryAbi) -> u32>,
    pub get_plugin_descriptor: Option<
        unsafe extern "C" fn(
            factory: *const ClapPluginFactoryAbi,
            index: u32,
        ) -> *const ClapPluginDescriptorAbi,
    >,
    pub create_plugin: Option<
        unsafe extern "C" fn(
            factory: *const ClapPluginFactoryAbi,
            host: *const ClapHostAbi,
            plugin_id: *const c_char,
        ) -> *const ClapPluginAbi,
    >,
}

/// Standard CLAP `clap_audio_buffer_t` C ABI layout.
#[repr(C)]
pub struct ClapAudioBufferAbi {
    pub data32: *mut *mut f32,
    pub data64: *mut *mut f64,
    pub channel_count: u32,
    pub latency: u32,
    pub constant_mask: u64,
}

/// Standard CLAP `clap_event_header_t` C ABI layout.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct ClapEventHeaderAbi {
    pub size: u32,
    pub time: u32,
    pub space_id: u16,
    pub type_: u16,
    pub flags: u32,
}

/// Standard CLAP `clap_event_param_value_t` C ABI layout.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct ClapEventParamValueAbi {
    pub header: ClapEventHeaderAbi,
    pub param_id: u32,
    pub cookie: *mut c_void,
    pub note_id: i32,
    pub port_index: i16,
    pub channel: i16,
    pub key: i16,
    pub value: f64,
}

/// Standard CLAP `clap_input_events_t` C ABI layout.
#[repr(C)]
pub struct ClapInputEventsAbi {
    pub ctx: *mut c_void,
    pub size: Option<unsafe extern "C" fn(list: *const ClapInputEventsAbi) -> u32>,
    pub get: Option<
        unsafe extern "C" fn(list: *const ClapInputEventsAbi, index: u32) -> *const ClapEventHeaderAbi,
    >,
}

/// Standard CLAP `clap_output_events_t` C ABI layout.
#[repr(C)]
pub struct ClapOutputEventsAbi {
    pub ctx: *mut c_void,
    pub try_push: Option<
        unsafe extern "C" fn(list: *const ClapOutputEventsAbi, event: *const ClapEventHeaderAbi) -> bool,
    >,
}

/// Standard CLAP `clap_process_t` C ABI layout.
#[repr(C)]
pub struct ClapProcessAbi {
    pub steady_time: i64,
    pub frames_count: u32,
    pub transport: *const c_void,
    pub audio_inputs: *const ClapAudioBufferAbi,
    pub audio_outputs: *mut ClapAudioBufferAbi,
    pub audio_inputs_count: u32,
    pub audio_outputs_count: u32,
    pub in_events: *const ClapInputEventsAbi,
    pub out_events: *const ClapOutputEventsAbi,
}

/// Standard CLAP `clap_plugin_t` C ABI layout.
#[repr(C)]
pub struct ClapPluginAbi {
    pub desc: *const ClapPluginDescriptorAbi,
    pub plugin_data: *mut c_void,
    pub init: Option<unsafe extern "C" fn(plugin: *const ClapPluginAbi) -> bool>,
    pub destroy: Option<unsafe extern "C" fn(plugin: *const ClapPluginAbi)>,
    pub activate: Option<
        unsafe extern "C" fn(
            plugin: *const ClapPluginAbi,
            sample_rate: f64,
            min_frames_count: u32,
            max_frames_count: u32,
        ) -> bool,
    >,
    pub deactivate: Option<unsafe extern "C" fn(plugin: *const ClapPluginAbi)>,
    pub start_processing: Option<unsafe extern "C" fn(plugin: *const ClapPluginAbi) -> bool>,
    pub stop_processing: Option<unsafe extern "C" fn(plugin: *const ClapPluginAbi)>,
    pub reset: Option<unsafe extern "C" fn(plugin: *const ClapPluginAbi)>,
    pub process: Option<
        unsafe extern "C" fn(plugin: *const ClapPluginAbi, process: *const ClapProcessAbi) -> i32,
    >,
    pub get_extension: Option<
        unsafe extern "C" fn(plugin: *const ClapPluginAbi, id: *const c_char) -> *const c_void,
    >,
    pub on_main_thread: Option<unsafe extern "C" fn(plugin: *const ClapPluginAbi)>,
}

/// Standard CLAP `clap_param_info_t` C ABI layout (`clap.params` extension).
#[repr(C)]
pub struct ClapParamInfoAbi {
    pub id: u32,
    pub flags: u32,
    pub cookie: *mut c_void,
    pub name: [c_char; CLAP_NAME_SIZE],
    pub module: [c_char; CLAP_PATH_SIZE],
    pub min_value: f64,
    pub max_value: f64,
    pub default_value: f64,
}

/// Standard CLAP `clap_plugin_params_t` C ABI layout (`clap.params` extension).
#[repr(C)]
pub struct ClapPluginParamsAbi {
    pub count: Option<unsafe extern "C" fn(plugin: *const ClapPluginAbi) -> u32>,
    pub get_info: Option<
        unsafe extern "C" fn(
            plugin: *const ClapPluginAbi,
            param_index: u32,
            param_info: *mut ClapParamInfoAbi,
        ) -> bool,
    >,
    pub get_value: Option<
        unsafe extern "C" fn(
            plugin: *const ClapPluginAbi,
            param_id: u32,
            out_value: *mut f64,
        ) -> bool,
    >,
    pub value_to_text: Option<
        unsafe extern "C" fn(
            plugin: *const ClapPluginAbi,
            param_id: u32,
            value: f64,
            out_buffer: *mut c_char,
            out_buffer_capacity: u32,
        ) -> bool,
    >,
    pub text_to_value: Option<
        unsafe extern "C" fn(
            plugin: *const ClapPluginAbi,
            param_id: u32,
            param_value_text: *const c_char,
            out_value: *mut f64,
        ) -> bool,
    >,
    pub flush: Option<
        unsafe extern "C" fn(
            plugin: *const ClapPluginAbi,
            in_events: *const ClapInputEventsAbi,
            out_events: *const ClapOutputEventsAbi,
        ),
    >,
}

/// Metadata extracted safely from a dynamically loaded `.clap` or `.vst3` binary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NativeAbiProbe {
    pub format: PluginFormat,
    pub binary_path: PathBuf,
    pub has_clap_entry: bool,
    pub clap_version: Option<ClapVersion>,
    pub clap_plugin_ids: Vec<String>,
    pub clap_plugin_names: Vec<String>,
    pub has_vst3_factory: bool,
    pub has_vst3_init_dll: bool,
    pub has_vst3_exit_dll: bool,
}

#[cfg(windows)]
mod win_loader {
    use super::*;
    use std::os::windows::ffi::OsStrExt;

    pub type Hmodule = *mut c_void;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LoadLibraryW(lp_lib_file_name: *const u16) -> Hmodule;
        fn GetProcAddress(h_module: Hmodule, lp_proc_name: *const u8) -> *const c_void;
        fn FreeLibrary(h_lib_module: Hmodule) -> i32;
    }

    pub fn load_library(path: &Path) -> Result<Hmodule, PluginBoundaryError> {
        let wide: Vec<u16> = path
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let handle = unsafe { LoadLibraryW(wide.as_ptr()) };
        if handle.is_null() {
            Err(PluginBoundaryError::LoadFailed)
        } else {
            Ok(handle)
        }
    }

    pub fn get_proc_address(module: Hmodule, symbol_nul_terminated: &[u8]) -> *const c_void {
        if module.is_null() || !symbol_nul_terminated.ends_with(&[0]) {
            return std::ptr::null();
        }
        unsafe { GetProcAddress(module, symbol_nul_terminated.as_ptr()) }
    }

    pub fn free_library(module: Hmodule) {
        if !module.is_null() {
            unsafe {
                let _ = FreeLibrary(module);
            }
        }
    }
}

/// RAII handle around a dynamically loaded Windows DLL (`.clap` / `.vst3` / system DLL).
///
/// Intended to run inside the crash-isolated worker process for untrusted third-party plugins.
pub struct LoadedPluginLibrary {
    path: PathBuf,
    #[cfg(windows)]
    module: win_loader::Hmodule,
    #[cfg(not(windows))]
    _marker: (),
    clap_initialized: bool,
    clap_entry_ptr: Option<*const ClapPluginEntryAbi>,
}

// Handle is owned exclusively by this struct and freed on Drop.
unsafe impl Send for LoadedPluginLibrary {}

impl LoadedPluginLibrary {
    /// Dynamically load a Windows DLL via `LoadLibraryW` (or fail cleanly on non-Windows).
    pub fn open(path: &Path) -> Result<Self, PluginBoundaryError> {
        #[cfg(windows)]
        {
            let module = win_loader::load_library(path)?;
            Ok(Self {
                path: path.to_path_buf(),
                module,
                clap_initialized: false,
                clap_entry_ptr: None,
            })
        }
        #[cfg(not(windows))]
        {
            let _ = path;
            Err(PluginBoundaryError::UnsupportedFormat)
        }
    }

    /// Resolve a raw exported symbol address from the loaded library.
    pub fn symbol_address(&self, symbol: &str) -> Option<usize> {
        #[cfg(windows)]
        {
            let mut buf = Vec::with_capacity(symbol.len() + 1);
            buf.extend_from_slice(symbol.as_bytes());
            buf.push(0);
            let ptr = win_loader::get_proc_address(self.module, &buf);
            if ptr.is_null() {
                None
            } else {
                Some(ptr as usize)
            }
        }
        #[cfg(not(windows))]
        {
            let _ = symbol;
            None
        }
    }

    /// Initialize the exported `clap_entry` symbol once and return its pointer.
    fn ensure_clap_entry(&mut self) -> Result<*const ClapPluginEntryAbi, PluginBoundaryError> {
        let addr = self
            .symbol_address("clap_entry")
            .ok_or(PluginBoundaryError::UnsupportedFormat)?;
        let entry = addr as *const ClapPluginEntryAbi;
        if !self.clap_initialized {
            let init_fn = unsafe { (*entry).init }.ok_or(PluginBoundaryError::LoadFailed)?;
            let c_path = std::ffi::CString::new(self.path.to_string_lossy().as_bytes())
                .unwrap_or_default();
            if !unsafe { init_fn(c_path.as_ptr()) } {
                return Err(PluginBoundaryError::LoadFailed);
            }
            self.clap_initialized = true;
            self.clap_entry_ptr = Some(entry);
        }
        Ok(entry)
    }

    /// Instantiate and activate a native CLAP plugin from this loaded library,
    /// returning a [`NativeClapPluginBlock`] ready for real C-ABI audio processing.
    pub fn instantiate_clap(
        mut self,
        id: PluginId,
        format: PluginFormat,
        sample_rate: u32,
        max_block_frames: u32,
    ) -> Result<NativeClapPluginBlock, (Self, PluginBoundaryError)> {
        let entry = match self.ensure_clap_entry() {
            Ok(e) => e,
            Err(err) => return Err((self, err)),
        };

        let Some(get_factory) = (unsafe { (*entry).get_factory }) else {
            return Err((self, PluginBoundaryError::LoadFailed));
        };
        const CLAP_PLUGIN_FACTORY_ID: &[u8] = b"clap.plugin-factory\0";
        let factory = unsafe {
            get_factory(CLAP_PLUGIN_FACTORY_ID.as_ptr() as *const c_char)
                as *const ClapPluginFactoryAbi
        };
        if factory.is_null() {
            return Err((self, PluginBoundaryError::LoadFailed));
        }
        let (Some(count_fn), Some(desc_fn), Some(create_fn)) = (unsafe {
            (
                (*factory).get_plugin_count,
                (*factory).get_plugin_descriptor,
                (*factory).create_plugin,
            )
        }) else {
            return Err((self, PluginBoundaryError::LoadFailed));
        };

        let count = unsafe { count_fn(factory) }.min(256);
        let mut chosen_desc: *const ClapPluginDescriptorAbi = std::ptr::null();
        let mut chosen_name = String::from("NativeCLAP");
        for idx in 0..count {
            let d = unsafe { desc_fn(factory, idx) };
            if !d.is_null() && unsafe { !(*d).id.is_null() } {
                chosen_desc = d;
                if unsafe { !(*d).name.is_null() } {
                    chosen_name = unsafe { CStr::from_ptr((*d).name) }
                        .to_string_lossy()
                        .into_owned();
                }
                break;
            }
        }
        if chosen_desc.is_null() {
            return Err((self, PluginBoundaryError::LoadFailed));
        }

        let host_ctx = Box::new(ClapHostContext::default());
        let host = Box::new(ClapHostAbi {
            clap_version: CLAP_VERSION_CURRENT,
            host_data: &*host_ctx as *const ClapHostContext as *mut c_void,
            name: CLAP_HOST_NAME.as_ptr() as *const c_char,
            vendor: CLAP_HOST_VENDOR.as_ptr() as *const c_char,
            url: CLAP_HOST_URL.as_ptr() as *const c_char,
            version: CLAP_HOST_VERSION.as_ptr() as *const c_char,
            get_extension: Some(clap_host_get_extension),
            request_restart: Some(clap_host_request_restart),
            request_process: Some(clap_host_request_process),
            request_callback: Some(clap_host_request_callback),
        });

        let plugin = unsafe { create_fn(factory, &*host as *const ClapHostAbi, (*chosen_desc).id) };
        if plugin.is_null() {
            return Err((self, PluginBoundaryError::LoadFailed));
        }

        let Some(init_fn) = (unsafe { (*plugin).init }) else {
            if let Some(destroy_fn) = unsafe { (*plugin).destroy } {
                unsafe { destroy_fn(plugin) };
            }
            return Err((self, PluginBoundaryError::LoadFailed));
        };
        if !unsafe { init_fn(plugin) } {
            if let Some(destroy_fn) = unsafe { (*plugin).destroy } {
                unsafe { destroy_fn(plugin) };
            }
            return Err((self, PluginBoundaryError::LoadFailed));
        }

        let mut param_metas = std::collections::BTreeMap::new();
        let mut specs = Vec::new();
        let mut cached_values = std::collections::BTreeMap::new();
        let mut params_ext: Option<*const ClapPluginParamsAbi> = None;

        if let Some(get_ext) = unsafe { (*plugin).get_extension } {
            const CLAP_EXT_PARAMS: &[u8] = b"clap.params\0";
            let ext_ptr = unsafe {
                get_ext(plugin, CLAP_EXT_PARAMS.as_ptr() as *const c_char)
                    as *const ClapPluginParamsAbi
            };
            if !ext_ptr.is_null() {
                params_ext = Some(ext_ptr);
                if let (Some(p_count), Some(p_info)) =
                    (unsafe { (*ext_ptr).count }, unsafe { (*ext_ptr).get_info })
                {
                    let n = unsafe { p_count(plugin) }.min(1024);
                    for i in 0..n {
                        let mut info = std::mem::MaybeUninit::<ClapParamInfoAbi>::zeroed();
                        if unsafe { p_info(plugin, i, info.as_mut_ptr()) } {
                            let info = unsafe { info.assume_init() };
                            let pname = unsafe {
                                CStr::from_ptr(info.name.as_ptr())
                                    .to_string_lossy()
                                    .into_owned()
                            };
                            let span = info.max_value - info.min_value;
                            let norm_def = if span.is_finite() && span > 0.0 {
                                ((info.default_value - info.min_value) / span).clamp(0.0, 1.0)
                                    as f32
                            } else {
                                0.0
                            };
                            param_metas.insert(
                                info.id,
                                ClapParamMeta {
                                    cookie: info.cookie,
                                    min_value: info.min_value,
                                    max_value: info.max_value,
                                },
                            );
                            cached_values.insert(info.id, norm_def);
                            specs.push(ParameterSpec::new(
                                info.id,
                                pname,
                                norm_def,
                                info.min_value as f32,
                                info.max_value as f32,
                            ));
                        }
                    }
                }
            }
        }

        let max_f = max_block_frames.max(16);
        let sr_f64 = sample_rate.max(1) as f64;
        let activated = if let Some(act_fn) = unsafe { (*plugin).activate } {
            unsafe { act_fn(plugin, sr_f64, 1, max_f) }
        } else {
            false
        };
        if !activated {
            if let Some(destroy_fn) = unsafe { (*plugin).destroy } {
                unsafe { destroy_fn(plugin) };
            }
            return Err((self, PluginBoundaryError::LoadFailed));
        }

        let processing = if let Some(start_fn) = unsafe { (*plugin).start_processing } {
            unsafe { start_fn(plugin) }
        } else {
            true
        };
        if !processing {
            if let Some(deact_fn) = unsafe { (*plugin).deactivate } {
                unsafe { deact_fn(plugin) };
            }
            if let Some(destroy_fn) = unsafe { (*plugin).destroy } {
                unsafe { destroy_fn(plugin) };
            }
            return Err((self, PluginBoundaryError::LoadFailed));
        }

        Ok(NativeClapPluginBlock {
            descriptor: PluginDescriptor {
                id,
                format,
                latency_samples: 0,
                in_process: false,
            },
            name: chosen_name,
            specs,
            param_metas,
            cached_values,
            pending_events: Vec::with_capacity(16),
            in_l: vec![0.0; max_f as usize],
            in_r: vec![0.0; max_f as usize],
            max_block_frames: max_f,
            steady_time: 0,
            plugin,
            params_ext,
            activated: true,
            processing: true,
            _host: host,
            _host_ctx: host_ctx,
            _lib: self,
        })
    }

    /// Probe exported CLAP (`clap_entry`) or VST3 (`GetPluginFactory`, `InitDll`, `ExitDll`)
    /// C ABI symbols and descriptors.
    pub fn probe_abi(&mut self, format: PluginFormat) -> Result<NativeAbiProbe, PluginBoundaryError> {
        let mut probe = NativeAbiProbe {
            format,
            binary_path: self.path.clone(),
            has_clap_entry: false,
            clap_version: None,
            clap_plugin_ids: Vec::new(),
            clap_plugin_names: Vec::new(),
            has_vst3_factory: false,
            has_vst3_init_dll: false,
            has_vst3_exit_dll: false,
        };

        #[cfg(windows)]
        {
            if let Some(addr) = self.symbol_address("clap_entry") {
                probe.has_clap_entry = true;
                let entry = addr as *const ClapPluginEntryAbi;
                unsafe {
                    probe.clap_version = Some((*entry).clap_version);
                    if self.ensure_clap_entry().is_ok()
                        && let Some(get_factory) = (*entry).get_factory
                    {
                        const CLAP_PLUGIN_FACTORY_ID: &[u8] = b"clap.plugin-factory\0";
                        let factory_ptr =
                            get_factory(CLAP_PLUGIN_FACTORY_ID.as_ptr() as *const c_char)
                                as *const ClapPluginFactoryAbi;
                        if !factory_ptr.is_null()
                            && let (Some(count_fn), Some(desc_fn)) = (
                                (*factory_ptr).get_plugin_count,
                                (*factory_ptr).get_plugin_descriptor,
                            )
                        {
                            let n = count_fn(factory_ptr).min(256);
                            for idx in 0..n {
                                let d = desc_fn(factory_ptr, idx);
                                if d.is_null() {
                                    continue;
                                }
                                if !(*d).id.is_null() {
                                    probe.clap_plugin_ids.push(
                                        CStr::from_ptr((*d).id).to_string_lossy().into_owned(),
                                    );
                                }
                                if !(*d).name.is_null() {
                                    probe.clap_plugin_names.push(
                                        CStr::from_ptr((*d).name).to_string_lossy().into_owned(),
                                    );
                                }
                            }
                        }
                    }
                }
            }

            probe.has_vst3_factory = self.symbol_address("GetPluginFactory").is_some();
            probe.has_vst3_init_dll = self.symbol_address("InitDll").is_some();
            probe.has_vst3_exit_dll = self.symbol_address("ExitDll").is_some();
            Ok(probe)
        }

        #[cfg(not(windows))]
        {
            Err(PluginBoundaryError::UnsupportedFormat)
        }
    }
}

static CLAP_HOST_NAME: &[u8] = b"Combine\0";
static CLAP_HOST_VENDOR: &[u8] = b"Combine Audio\0";
static CLAP_HOST_URL: &[u8] = b"https://combine.audio\0";
static CLAP_HOST_VERSION: &[u8] = b"0.1.0\0";

/// CLAP GUI extension identifier (`"clap.gui"`).
pub const CLAP_EXT_GUI: &[u8] = b"clap.gui\0";
/// CLAP Win32 window API identifier (`"win32"`).
pub const CLAP_WINDOW_API_WIN32: &[u8] = b"win32\0";
/// VST3 Win32 HWND platform string (`"HWND"`).
pub const VST3_PLATFORM_TYPE_HWND: &[u8] = b"HWND\0";

/// Standard CLAP `clap_window_handle_t` union.
#[repr(C)]
#[derive(Clone, Copy)]
pub union ClapWindowHandleAbi {
    pub cocoa: *mut c_void,
    pub x11: u64,
    pub win32: *mut c_void,
    pub ptr: *mut c_void,
}

/// Standard CLAP `clap_window_t` C ABI layout.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ClapWindowAbi {
    pub api: *const c_char,
    pub handle: ClapWindowHandleAbi,
}

/// Standard CLAP `clap_gui_resize_hints_t` C ABI layout.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ClapGuiResizeHintsAbi {
    pub can_resize_horizontally: bool,
    pub can_resize_vertically: bool,
    pub preserve_aspect_ratio: bool,
    pub aspect_ratio_width: u32,
    pub aspect_ratio_height: u32,
}

/// Standard CLAP `clap_plugin_gui_t` C ABI layout (`clap.gui` extension).
#[repr(C)]
pub struct ClapPluginGuiAbi {
    pub is_api_supported: Option<
        unsafe extern "C" fn(plugin: *const ClapPluginAbi, api: *const c_char, is_floating: bool) -> bool,
    >,
    pub get_preferred_api: Option<
        unsafe extern "C" fn(
            plugin: *const ClapPluginAbi,
            api: *mut *const c_char,
            is_floating: *mut bool,
        ) -> bool,
    >,
    pub create: Option<
        unsafe extern "C" fn(plugin: *const ClapPluginAbi, api: *const c_char, is_floating: bool) -> bool,
    >,
    pub destroy: Option<unsafe extern "C" fn(plugin: *const ClapPluginAbi)>,
    pub set_scale: Option<unsafe extern "C" fn(plugin: *const ClapPluginAbi, scale: f64) -> bool>,
    pub get_size: Option<
        unsafe extern "C" fn(plugin: *const ClapPluginAbi, width: *mut u32, height: *mut u32) -> bool,
    >,
    pub can_resize: Option<unsafe extern "C" fn(plugin: *const ClapPluginAbi) -> bool>,
    pub get_resize_hints: Option<
        unsafe extern "C" fn(plugin: *const ClapPluginAbi, hints: *mut ClapGuiResizeHintsAbi) -> bool,
    >,
    pub adjust_size: Option<
        unsafe extern "C" fn(plugin: *const ClapPluginAbi, width: *mut u32, height: *mut u32) -> bool,
    >,
    pub set_size: Option<
        unsafe extern "C" fn(plugin: *const ClapPluginAbi, width: u32, height: u32) -> bool,
    >,
    pub set_parent: Option<
        unsafe extern "C" fn(plugin: *const ClapPluginAbi, window: *const ClapWindowAbi) -> bool,
    >,
    pub set_transient: Option<
        unsafe extern "C" fn(plugin: *const ClapPluginAbi, window: *const ClapWindowAbi) -> bool,
    >,
    pub suggest_title: Option<unsafe extern "C" fn(plugin: *const ClapPluginAbi, title: *const c_char)>,
    pub show: Option<unsafe extern "C" fn(plugin: *const ClapPluginAbi) -> bool>,
    pub hide: Option<unsafe extern "C" fn(plugin: *const ClapPluginAbi) -> bool>,
}

/// Standard CLAP `clap_host_gui_t` C ABI layout (`clap.gui` host callbacks).
#[repr(C)]
pub struct ClapHostGuiAbi {
    pub resize_hints_changed: Option<unsafe extern "C" fn(host: *const ClapHostAbi)>,
    pub request_resize:
        Option<unsafe extern "C" fn(host: *const ClapHostAbi, width: u32, height: u32) -> bool>,
    pub request_show: Option<unsafe extern "C" fn(host: *const ClapHostAbi) -> bool>,
    pub request_hide: Option<unsafe extern "C" fn(host: *const ClapHostAbi) -> bool>,
    pub closed: Option<unsafe extern "C" fn(host: *const ClapHostAbi, was_destroyed: bool)>,
}

/// Events emitted by a native plugin editor (`clap_host_gui_t` or `IPlugFrame`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EditorHostEvents {
    pub requested_resize: Option<EditorSize>,
    pub requested_show: bool,
    pub requested_hide: bool,
    pub resize_hints_changed: bool,
    pub closed_by_plugin: bool,
    pub was_destroyed: bool,
}

#[derive(Default)]
struct ClapHostContext {
    gui_events: Arc<Mutex<EditorHostEvents>>,
}

unsafe extern "C" fn clap_host_gui_resize_hints_changed(host: *const ClapHostAbi) {
    if host.is_null() {
        return;
    }
    let ctx = unsafe { (*host).host_data as *const ClapHostContext };
    if !ctx.is_null()
        && let Ok(mut ev) = unsafe { (*ctx).gui_events.lock() }
    {
        ev.resize_hints_changed = true;
    }
}

unsafe extern "C" fn clap_host_gui_request_resize(
    host: *const ClapHostAbi,
    width: u32,
    height: u32,
) -> bool {
    if host.is_null() {
        return false;
    }
    let ctx = unsafe { (*host).host_data as *const ClapHostContext };
    if !ctx.is_null()
        && let Ok(mut ev) = unsafe { (*ctx).gui_events.lock() }
    {
        ev.requested_resize = Some(EditorSize { width, height });
        return true;
    }
    false
}

unsafe extern "C" fn clap_host_gui_request_show(host: *const ClapHostAbi) -> bool {
    if host.is_null() {
        return false;
    }
    let ctx = unsafe { (*host).host_data as *const ClapHostContext };
    if !ctx.is_null()
        && let Ok(mut ev) = unsafe { (*ctx).gui_events.lock() }
    {
        ev.requested_show = true;
        return true;
    }
    false
}

unsafe extern "C" fn clap_host_gui_request_hide(host: *const ClapHostAbi) -> bool {
    if host.is_null() {
        return false;
    }
    let ctx = unsafe { (*host).host_data as *const ClapHostContext };
    if !ctx.is_null()
        && let Ok(mut ev) = unsafe { (*ctx).gui_events.lock() }
    {
        ev.requested_hide = true;
        return true;
    }
    false
}

unsafe extern "C" fn clap_host_gui_closed(host: *const ClapHostAbi, was_destroyed: bool) {
    if host.is_null() {
        return;
    }
    let ctx = unsafe { (*host).host_data as *const ClapHostContext };
    if !ctx.is_null()
        && let Ok(mut ev) = unsafe { (*ctx).gui_events.lock() }
    {
        ev.closed_by_plugin = true;
        ev.was_destroyed = was_destroyed;
    }
}

static CLAP_HOST_GUI_EXT: ClapHostGuiAbi = ClapHostGuiAbi {
    resize_hints_changed: Some(clap_host_gui_resize_hints_changed),
    request_resize: Some(clap_host_gui_request_resize),
    request_show: Some(clap_host_gui_request_show),
    request_hide: Some(clap_host_gui_request_hide),
    closed: Some(clap_host_gui_closed),
};

unsafe extern "C" fn clap_host_get_extension(
    _host: *const ClapHostAbi,
    extension_id: *const c_char,
) -> *const c_void {
    if extension_id.is_null() {
        return std::ptr::null();
    }
    let bytes = unsafe { CStr::from_ptr(extension_id) }.to_bytes_with_nul();
    if bytes == CLAP_EXT_GUI {
        return &CLAP_HOST_GUI_EXT as *const ClapHostGuiAbi as *const c_void;
    }
    std::ptr::null()
}

unsafe extern "C" fn clap_host_request_restart(_host: *const ClapHostAbi) {}
unsafe extern "C" fn clap_host_request_process(_host: *const ClapHostAbi) {}
unsafe extern "C" fn clap_host_request_callback(_host: *const ClapHostAbi) {}

#[repr(C)]
struct ClapEventSliceCtx {
    ptr: *const ClapEventParamValueAbi,
    len: usize,
}

unsafe extern "C" fn clap_input_events_size(list: *const ClapInputEventsAbi) -> u32 {
    if list.is_null() {
        return 0;
    }
    let ctx = unsafe { (*list).ctx as *const ClapEventSliceCtx };
    if ctx.is_null() {
        return 0;
    }
    unsafe { (*ctx).len as u32 }
}

unsafe extern "C" fn clap_input_events_get(
    list: *const ClapInputEventsAbi,
    index: u32,
) -> *const ClapEventHeaderAbi {
    if list.is_null() {
        return std::ptr::null();
    }
    let ctx = unsafe { (*list).ctx as *const ClapEventSliceCtx };
    if ctx.is_null() {
        return std::ptr::null();
    }
    let len = unsafe { (*ctx).len };
    if (index as usize) >= len {
        return std::ptr::null();
    }
    unsafe { &(*(*ctx).ptr.add(index as usize)).header as *const ClapEventHeaderAbi }
}

unsafe extern "C" fn clap_output_events_try_push(
    _list: *const ClapOutputEventsAbi,
    _event: *const ClapEventHeaderAbi,
) -> bool {
    true
}

struct ClapParamMeta {
    cookie: *mut c_void,
    min_value: f64,
    max_value: f64,
}

/// Live C-ABI CLAP plugin instance backed by a loaded `.clap` dynamic library.
///
/// Drops in strict CLAP order: `stop_processing` -> `deactivate` -> `destroy` -> `host` -> `deinit` / `FreeLibrary`.
pub struct NativeClapPluginBlock {
    descriptor: PluginDescriptor,
    name: String,
    specs: Vec<ParameterSpec>,
    param_metas: std::collections::BTreeMap<u32, ClapParamMeta>,
    cached_values: std::collections::BTreeMap<u32, f32>,
    pending_events: Vec<ClapEventParamValueAbi>,
    in_l: Vec<f32>,
    in_r: Vec<f32>,
    max_block_frames: u32,
    steady_time: i64,
    plugin: *const ClapPluginAbi,
    params_ext: Option<*const ClapPluginParamsAbi>,
    activated: bool,
    processing: bool,
    _host: Box<ClapHostAbi>,
    _host_ctx: Box<ClapHostContext>,
    _lib: LoadedPluginLibrary,
}

// Exclusively owned by the isolated worker thread and destroyed on Drop.
unsafe impl Send for NativeClapPluginBlock {}

impl NativeClapPluginBlock {
    /// Query the native CLAP `clap.gui` extension and return a lifecycle-managed [`ClapGuiEditorView`].
    ///
    /// # Safety contract
    /// The returned [`ClapGuiEditorView`] holds raw pointers into `self.plugin` and must be dropped
    /// before `self` is dropped.
    pub fn create_gui_editor(&self) -> Result<ClapGuiEditorView, PluginBoundaryError> {
        if self.plugin.is_null() {
            return Err(PluginBoundaryError::LoadFailed);
        }
        let Some(get_ext) = (unsafe { (*self.plugin).get_extension }) else {
            return Err(PluginBoundaryError::UnsupportedFormat);
        };
        let gui_ptr = unsafe {
            get_ext(self.plugin, CLAP_EXT_GUI.as_ptr() as *const c_char) as *const ClapPluginGuiAbi
        };
        if gui_ptr.is_null() {
            return Err(PluginBoundaryError::UnsupportedFormat);
        }
        ClapGuiEditorView::new(self.plugin, gui_ptr, Some(Arc::clone(&self._host_ctx.gui_events)))
    }

    pub fn gui_events(&self) -> Arc<Mutex<EditorHostEvents>> {
        Arc::clone(&self._host_ctx.gui_events)
    }

    fn flush_pending_if_idle(&mut self) {
        if self.pending_events.is_empty() {
            return;
        }
        if let Some(ext) = self.params_ext
            && let Some(flush_fn) = unsafe { (*ext).flush }
        {
            let ctx = ClapEventSliceCtx {
                ptr: self.pending_events.as_ptr(),
                len: self.pending_events.len(),
            };
            let in_ev = ClapInputEventsAbi {
                ctx: &ctx as *const ClapEventSliceCtx as *mut c_void,
                size: Some(clap_input_events_size),
                get: Some(clap_input_events_get),
            };
            let out_ev = ClapOutputEventsAbi {
                ctx: std::ptr::null_mut(),
                try_push: Some(clap_output_events_try_push),
            };
            unsafe { flush_fn(self.plugin, &in_ev, &out_ev) };
            self.pending_events.clear();
        }
    }
}

impl PluginBlock for NativeClapPluginBlock {
    fn descriptor(&self) -> PluginDescriptor {
        self.descriptor
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn parameter_specs(&self) -> &[ParameterSpec] {
        &self.specs
    }

    fn set_parameter(
        &mut self,
        id: ParameterId,
        value: ParameterValue,
    ) -> Result<(), PluginBoundaryError> {
        if !value.0.is_finite() {
            return Err(PluginBoundaryError::InvalidParameter);
        }
        let norm = value.0.clamp(0.0, 1.0);
        self.cached_values.insert(id.0, norm);

        let (cookie, plain_val) = if let Some(meta) = self.param_metas.get(&id.0) {
            let span = meta.max_value - meta.min_value;
            let plain = if span.is_finite() && span > 0.0 {
                meta.min_value + span * (norm as f64)
            } else {
                norm as f64
            };
            (meta.cookie, plain)
        } else {
            (std::ptr::null_mut(), norm as f64)
        };

        self.pending_events.push(ClapEventParamValueAbi {
            header: ClapEventHeaderAbi {
                size: std::mem::size_of::<ClapEventParamValueAbi>() as u32,
                time: 0,
                space_id: CLAP_CORE_EVENT_SPACE_ID,
                type_: CLAP_EVENT_PARAM_VALUE,
                flags: 0,
            },
            param_id: id.0,
            cookie,
            note_id: -1,
            port_index: -1,
            channel: -1,
            key: -1,
            value: plain_val,
        });
        Ok(())
    }

    fn get_parameter(&self, id: ParameterId) -> Result<ParameterValue, PluginBoundaryError> {
        self.cached_values
            .get(&id.0)
            .copied()
            .map(ParameterValue)
            .ok_or(PluginBoundaryError::InvalidParameter)
    }

    fn process_block(&mut self, left: &mut [f32], right: &mut [f32]) {
        let total_frames = left.len().min(right.len());
        if total_frames == 0 || self.plugin.is_null() || !self.processing {
            return;
        }
        let Some(process_fn) = (unsafe { (*self.plugin).process }) else {
            return;
        };

        let max_chunk = self.max_block_frames.max(1) as usize;
        let mut offset = 0usize;
        while offset < total_frames {
            let frames = (total_frames - offset).min(max_chunk);
            if self.in_l.len() < frames {
                self.in_l.resize(frames, 0.0);
                self.in_r.resize(frames, 0.0);
            }
            self.in_l[..frames].copy_from_slice(&left[offset..offset + frames]);
            self.in_r[..frames].copy_from_slice(&right[offset..offset + frames]);

            let mut in_ptrs = [self.in_l.as_mut_ptr(), self.in_r.as_mut_ptr()];
            let mut out_ptrs = [
                left[offset..].as_mut_ptr(),
                right[offset..].as_mut_ptr(),
            ];

            let in_buf = ClapAudioBufferAbi {
                data32: in_ptrs.as_mut_ptr(),
                data64: std::ptr::null_mut(),
                channel_count: 2,
                latency: 0,
                constant_mask: 0,
            };
            let mut out_buf = ClapAudioBufferAbi {
                data32: out_ptrs.as_mut_ptr(),
                data64: std::ptr::null_mut(),
                channel_count: 2,
                latency: 0,
                constant_mask: 0,
            };

            let event_ctx = ClapEventSliceCtx {
                ptr: if self.pending_events.is_empty() {
                    std::ptr::null()
                } else {
                    self.pending_events.as_ptr()
                },
                len: self.pending_events.len(),
            };
            let in_events = ClapInputEventsAbi {
                ctx: &event_ctx as *const ClapEventSliceCtx as *mut c_void,
                size: Some(clap_input_events_size),
                get: Some(clap_input_events_get),
            };
            let out_events = ClapOutputEventsAbi {
                ctx: std::ptr::null_mut(),
                try_push: Some(clap_output_events_try_push),
            };

            let proc_ctx = ClapProcessAbi {
                steady_time: self.steady_time,
                frames_count: frames as u32,
                transport: std::ptr::null(),
                audio_inputs: &in_buf,
                audio_outputs: &mut out_buf,
                audio_inputs_count: 1,
                audio_outputs_count: 1,
                in_events: &in_events,
                out_events: &out_events,
            };

            let _ = unsafe { process_fn(self.plugin, &proc_ctx) };
            self.pending_events.clear();
            self.steady_time = self.steady_time.saturating_add(frames as i64);
            offset += frames;
        }
    }

    fn reset(&mut self) {
        self.steady_time = 0;
        self.flush_pending_if_idle();
        if !self.plugin.is_null()
            && let Some(reset_fn) = unsafe { (*self.plugin).reset }
        {
            unsafe { reset_fn(self.plugin) };
        }
    }
}

impl Drop for NativeClapPluginBlock {
    fn drop(&mut self) {
        if !self.plugin.is_null() {
            unsafe {
                if self.processing {
                    if let Some(stop_fn) = (*self.plugin).stop_processing {
                        stop_fn(self.plugin);
                    }
                    self.processing = false;
                }
                if self.activated {
                    if let Some(deact_fn) = (*self.plugin).deactivate {
                        deact_fn(self.plugin);
                    }
                    self.activated = false;
                }
                if let Some(destroy_fn) = (*self.plugin).destroy {
                    destroy_fn(self.plugin);
                }
            }
            self.plugin = std::ptr::null();
        }
        // Declaration order guarantees `_host` drops next, then `_lib` (`deinit` + `FreeLibrary`).
    }
}

impl Drop for LoadedPluginLibrary {
    fn drop(&mut self) {
        if self.clap_initialized
            && let Some(entry) = self.clap_entry_ptr
        {
            unsafe {
                if let Some(deinit_fn) = (*entry).deinit {
                    deinit_fn();
                }
            }
            self.clap_initialized = false;
        }
        #[cfg(windows)]
        {
            win_loader::free_library(self.module);
            self.module = std::ptr::null_mut();
        }
    }
}

// -----------------------------------------------------------------------------
// Native VST3 IPlugView / IPlugFrame COM ABI & CLAP/VST3 Editor Window Lifecycle
// -----------------------------------------------------------------------------

/// Steinberg VST3 `kResultOk` / `kResultTrue` COM status (`S_OK`).
pub const VST3_K_RESULT_OK: i32 = 0;
/// Steinberg VST3 `kResultFalse` COM status (`S_FALSE`).
pub const VST3_K_RESULT_FALSE: i32 = 1;
/// Steinberg VST3 `kNotImplemented` (`E_NOTIMPL`).
pub const VST3_K_NOT_IMPLEMENTED: i32 = 0x8000_4001u32 as i32;
/// Standard COM `E_NOINTERFACE`.
pub const VST3_E_NOINTERFACE: i32 = 0x8000_4002u32 as i32;

/// Steinberg VST3 16-byte `TUID` / COM `IID`.
pub type Vst3Tuid = [u8; 16];

/// Standard COM `IUnknown` / VST3 `FUnknown` IID.
pub const VST3_IID_FUNKNOWN: Vst3Tuid = [
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46,
];

/// Steinberg VST3 `IPlugFrame` IID in Windows COM byte order.
pub const VST3_IID_IPLUG_FRAME: Vst3Tuid = [
    0x01, 0xAF, 0x7F, 0x36, 0xA9, 0xAF, 0xD1, 0x46, 0x9D, 0x45, 0x8C, 0x4F, 0xCE, 0x30, 0x80, 0xF2,
];

/// Steinberg VST3 `ViewRect` C ABI layout (`left`, `top`, `right`, `bottom`).
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Vst3ViewRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Vst3ViewRect {
    pub const fn from_size(width: u32, height: u32) -> Self {
        Self {
            left: 0,
            top: 0,
            right: width as i32,
            bottom: height as i32,
        }
    }

    pub const fn width(&self) -> u32 {
        let w = self.right - self.left;
        if w > 0 { w as u32 } else { 0 }
    }

    pub const fn height(&self) -> u32 {
        let h = self.bottom - self.top;
        if h > 0 { h as u32 } else { 0 }
    }
}

/// Steinberg VST3 `FUnknown` COM vtable.
#[repr(C)]
pub struct Vst3FUnknownVtbl {
    pub query_interface: Option<
        unsafe extern "system" fn(
            this: *mut c_void,
            iid: *const Vst3Tuid,
            obj: *mut *mut c_void,
        ) -> i32,
    >,
    pub add_ref: Option<unsafe extern "system" fn(this: *mut c_void) -> u32>,
    pub release: Option<unsafe extern "system" fn(this: *mut c_void) -> u32>,
}

/// Steinberg VST3 `IPlugFrame` COM vtable.
#[repr(C)]
pub struct Vst3IPlugFrameVtbl {
    pub base: Vst3FUnknownVtbl,
    pub resize_view: Option<
        unsafe extern "system" fn(
            this: *mut Vst3IPlugFrameCom,
            view: *mut Vst3IPlugViewCom,
            new_size: *mut Vst3ViewRect,
        ) -> i32,
    >,
}

/// Host-side COM object implementing VST3 `IPlugFrame`.
#[repr(C)]
pub struct Vst3IPlugFrameCom {
    pub vtbl: *const Vst3IPlugFrameVtbl,
    ref_count: AtomicU32,
    events: Arc<Mutex<EditorHostEvents>>,
}

unsafe extern "system" fn vst3_plug_frame_query_interface(
    this: *mut c_void,
    iid: *const Vst3Tuid,
    obj: *mut *mut c_void,
) -> i32 {
    if this.is_null() || iid.is_null() || obj.is_null() {
        return VST3_E_NOINTERFACE;
    }
    let want = unsafe { *iid };
    if want == VST3_IID_FUNKNOWN || want == VST3_IID_IPLUG_FRAME {
        unsafe {
            *obj = this;
        }
        let _ = unsafe { vst3_plug_frame_add_ref(this) };
        VST3_K_RESULT_OK
    } else {
        unsafe {
            *obj = std::ptr::null_mut();
        }
        VST3_E_NOINTERFACE
    }
}

unsafe extern "system" fn vst3_plug_frame_add_ref(this: *mut c_void) -> u32 {
    if this.is_null() {
        return 0;
    }
    let frame = unsafe { &*(this as *const Vst3IPlugFrameCom) };
    frame.ref_count.fetch_add(1, Ordering::Relaxed) + 1
}

unsafe extern "system" fn vst3_plug_frame_release(this: *mut c_void) -> u32 {
    if this.is_null() {
        return 0;
    }
    let frame = unsafe { &*(this as *const Vst3IPlugFrameCom) };
    // Owned by `Vst3PlugViewEditor` via `Box`; never free inside COM release.
    let prev = frame.ref_count.fetch_sub(1, Ordering::AcqRel);
    prev.saturating_sub(1)
}

unsafe extern "system" fn vst3_plug_frame_resize_view(
    this: *mut Vst3IPlugFrameCom,
    view: *mut Vst3IPlugViewCom,
    new_size: *mut Vst3ViewRect,
) -> i32 {
    if this.is_null() || new_size.is_null() {
        return VST3_K_RESULT_FALSE;
    }
    let frame = unsafe { &*this };
    let rect = unsafe { *new_size };
    if let Ok(mut ev) = frame.events.lock() {
        ev.requested_resize = Some(EditorSize {
            width: rect.width(),
            height: rect.height(),
        });
    }
    if !view.is_null() {
        let vtbl = unsafe { (*view).vtbl };
        if !vtbl.is_null()
            && let Some(on_size) = unsafe { (*vtbl).on_size }
        {
            return unsafe { on_size(view, new_size) };
        }
    }
    VST3_K_RESULT_OK
}

static VST3_IPLUG_FRAME_VTBL: Vst3IPlugFrameVtbl = Vst3IPlugFrameVtbl {
    base: Vst3FUnknownVtbl {
        query_interface: Some(vst3_plug_frame_query_interface),
        add_ref: Some(vst3_plug_frame_add_ref),
        release: Some(vst3_plug_frame_release),
    },
    resize_view: Some(vst3_plug_frame_resize_view),
};

/// Steinberg VST3 `IPlugView` COM vtable (`pluginterfaces/gui/iplugview.h`).
#[repr(C)]
pub struct Vst3IPlugViewVtbl {
    pub base: Vst3FUnknownVtbl,
    pub is_platform_type_supported:
        Option<unsafe extern "system" fn(this: *mut Vst3IPlugViewCom, type_: *const c_char) -> i32>,
    pub attached: Option<
        unsafe extern "system" fn(
            this: *mut Vst3IPlugViewCom,
            parent: *mut c_void,
            type_: *const c_char,
        ) -> i32,
    >,
    pub removed: Option<unsafe extern "system" fn(this: *mut Vst3IPlugViewCom) -> i32>,
    pub on_wheel:
        Option<unsafe extern "system" fn(this: *mut Vst3IPlugViewCom, distance: f32) -> i32>,
    pub on_key_down: Option<
        unsafe extern "system" fn(
            this: *mut Vst3IPlugViewCom,
            key: u16,
            key_code: i16,
            modifiers: i16,
        ) -> i32,
    >,
    pub on_key_up: Option<
        unsafe extern "system" fn(
            this: *mut Vst3IPlugViewCom,
            key: u16,
            key_code: i16,
            modifiers: i16,
        ) -> i32,
    >,
    pub get_size: Option<
        unsafe extern "system" fn(this: *mut Vst3IPlugViewCom, size: *mut Vst3ViewRect) -> i32,
    >,
    pub on_size: Option<
        unsafe extern "system" fn(this: *mut Vst3IPlugViewCom, new_size: *mut Vst3ViewRect) -> i32,
    >,
    pub on_focus: Option<unsafe extern "system" fn(this: *mut Vst3IPlugViewCom, state: u8) -> i32>,
    pub set_frame: Option<
        unsafe extern "system" fn(
            this: *mut Vst3IPlugViewCom,
            frame: *mut Vst3IPlugFrameCom,
        ) -> i32,
    >,
    pub can_resize: Option<unsafe extern "system" fn(this: *mut Vst3IPlugViewCom) -> i32>,
    pub check_size_constraint: Option<
        unsafe extern "system" fn(this: *mut Vst3IPlugViewCom, rect: *mut Vst3ViewRect) -> i32,
    >,
}

/// COM object pointer target for VST3 `IPlugView`.
#[repr(C)]
pub struct Vst3IPlugViewCom {
    pub vtbl: *const Vst3IPlugViewVtbl,
}

/// Minimal VST3 `IEditController::createView` COM vtable layout (first 4 slots after `IPluginBase`).
#[repr(C)]
pub struct Vst3IEditControllerVtbl {
    pub base: Vst3FUnknownVtbl,
    pub initialize: Option<unsafe extern "system" fn(this: *mut c_void, context: *mut c_void) -> i32>,
    pub terminate: Option<unsafe extern "system" fn(this: *mut c_void) -> i32>,
    pub set_component_state:
        Option<unsafe extern "system" fn(this: *mut c_void, state: *mut c_void) -> i32>,
    pub set_state: Option<unsafe extern "system" fn(this: *mut c_void, state: *mut c_void) -> i32>,
    pub get_state: Option<unsafe extern "system" fn(this: *mut c_void, state: *mut c_void) -> i32>,
    pub get_parameter_count: Option<unsafe extern "system" fn(this: *mut c_void) -> i32>,
    pub get_parameter_info: Option<
        unsafe extern "system" fn(
            this: *mut c_void,
            param_index: i32,
            info: *mut c_void,
        ) -> i32,
    >,
    pub get_param_string_by_value: Option<
        unsafe extern "system" fn(
            this: *mut c_void,
            id: u32,
            value_normalized: f64,
            string: *mut u16,
        ) -> i32,
    >,
    pub get_param_value_by_string: Option<
        unsafe extern "system" fn(
            this: *mut c_void,
            id: u32,
            string: *const u16,
            value_normalized: *mut f64,
        ) -> i32,
    >,
    pub normalized_param_to_plain:
        Option<unsafe extern "system" fn(this: *mut c_void, id: u32, value_normalized: f64) -> f64>,
    pub plain_param_to_normalized:
        Option<unsafe extern "system" fn(this: *mut c_void, id: u32, plain_value: f64) -> f64>,
    pub get_param_normalized: Option<unsafe extern "system" fn(this: *mut c_void, id: u32) -> f64>,
    pub set_param_normalized:
        Option<unsafe extern "system" fn(this: *mut c_void, id: u32, value: f64) -> i32>,
    pub set_component_handler:
        Option<unsafe extern "system" fn(this: *mut c_void, handler: *mut c_void) -> i32>,
    pub create_view: Option<
        unsafe extern "system" fn(this: *mut c_void, name: *const c_char) -> *mut Vst3IPlugViewCom,
    >,
}

/// Platform native parent window handle (`HWND` on Windows).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct NativeWindowHandle(pub usize);

impl NativeWindowHandle {
    pub const fn null() -> Self {
        Self(0)
    }

    pub const fn is_valid(self) -> bool {
        self.0 != 0
    }

    pub const fn as_ptr(self) -> *mut c_void {
        self.0 as *mut c_void
    }
}

/// Pixel dimensions for a native plugin editor window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EditorSize {
    pub width: u32,
    pub height: u32,
}

/// Resize capability hints reported by a plugin editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EditorResizeHints {
    pub can_resize_horizontally: bool,
    pub can_resize_vertically: bool,
    pub preserve_aspect_ratio: bool,
    pub aspect_ratio_width: u32,
    pub aspect_ratio_height: u32,
}

/// Native GUI embedding backend kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorApiKind {
    ClapWin32Gui,
    Vst3PlugViewHwnd,
    Mock,
}

/// Observable lifecycle state of a plugin editor window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorLifecycleState {
    Created,
    Attached {
        parent: NativeWindowHandle,
        size: EditorSize,
        visible: bool,
    },
    Closed,
}

/// Unified, mockable native plugin editor view lifecycle (`IPlugView` / `clap_gui` / mock).
pub trait PluginEditorView: Send {
    fn api_kind(&self) -> EditorApiKind;
    fn is_supported(&self) -> bool;
    fn attach(&mut self, parent: NativeWindowHandle) -> Result<EditorSize, PluginBoundaryError>;
    fn detach(&mut self) -> Result<(), PluginBoundaryError>;
    fn get_size(&self) -> Result<EditorSize, PluginBoundaryError>;
    fn can_resize(&self) -> bool;
    fn resize_hints(&self) -> Option<EditorResizeHints>;
    fn check_size_constraint(&self, desired: EditorSize) -> EditorSize;
    fn resize(&mut self, desired: EditorSize) -> Result<EditorSize, PluginBoundaryError>;
    fn set_visible(&mut self, visible: bool) -> Result<(), PluginBoundaryError>;
    fn set_scale(&mut self, scale: f64) -> Result<(), PluginBoundaryError>;
    fn is_attached(&self) -> bool;
    fn set_focus(&mut self, _focused: bool) -> Result<(), PluginBoundaryError> {
        Ok(())
    }
    fn host_events(&self) -> Option<Arc<Mutex<EditorHostEvents>>> {
        None
    }
}

/// Native CLAP `clap.gui` editor view bound to Win32 (`"win32"` HWND).
pub struct ClapGuiEditorView {
    plugin: *const ClapPluginAbi,
    gui: *const ClapPluginGuiAbi,
    created: bool,
    attached: bool,
    visible: bool,
    last_size: EditorSize,
    host_events: Option<Arc<Mutex<EditorHostEvents>>>,
}

// Exclusively driven by the editor owner thread; raw pointers target the active CLAP plugin.
unsafe impl Send for ClapGuiEditorView {}

impl ClapGuiEditorView {
    /// Construct a Win32 `clap.gui` editor view wrapper for an active `ClapPluginAbi`.
    pub fn new(
        plugin: *const ClapPluginAbi,
        gui: *const ClapPluginGuiAbi,
        host_events: Option<Arc<Mutex<EditorHostEvents>>>,
    ) -> Result<Self, PluginBoundaryError> {
        if plugin.is_null() || gui.is_null() {
            return Err(PluginBoundaryError::LoadFailed);
        }
        let supported = unsafe { (*gui).is_api_supported }
            .is_some_and(|f| unsafe { f(plugin, CLAP_WINDOW_API_WIN32.as_ptr() as *const c_char, false) });
        if !supported {
            return Err(PluginBoundaryError::UnsupportedFormat);
        }
        let create_fn = unsafe { (*gui).create }.ok_or(PluginBoundaryError::UnsupportedFormat)?;
        if !unsafe { create_fn(plugin, CLAP_WINDOW_API_WIN32.as_ptr() as *const c_char, false) } {
            return Err(PluginBoundaryError::LoadFailed);
        }
        let mut size = EditorSize {
            width: 640,
            height: 480,
        };
        if let Some(get_sz) = unsafe { (*gui).get_size } {
            let (mut w, mut h) = (0u32, 0u32);
            if unsafe { get_sz(plugin, &mut w, &mut h) } && w > 0 && h > 0 {
                size = EditorSize {
                    width: w,
                    height: h,
                };
            }
        }
        Ok(Self {
            plugin,
            gui,
            created: true,
            attached: false,
            visible: false,
            last_size: size,
            host_events,
        })
    }
}

impl PluginEditorView for ClapGuiEditorView {
    fn api_kind(&self) -> EditorApiKind {
        EditorApiKind::ClapWin32Gui
    }

    fn is_supported(&self) -> bool {
        #[cfg(all(windows, target_arch = "x86_64"))]
        {
            unsafe { (*self.gui).is_api_supported }.is_some_and(|f| unsafe {
                f(
                    self.plugin,
                    CLAP_WINDOW_API_WIN32.as_ptr() as *const c_char,
                    false,
                )
            })
        }
        #[cfg(not(all(windows, target_arch = "x86_64")))]
        {
            false
        }
    }

    fn attach(&mut self, parent: NativeWindowHandle) -> Result<EditorSize, PluginBoundaryError> {
        if !self.created || !parent.is_valid() {
            return Err(PluginBoundaryError::InvalidParameter);
        }
        let set_parent =
            unsafe { (*self.gui).set_parent }.ok_or(PluginBoundaryError::UnsupportedFormat)?;
        let win = ClapWindowAbi {
            api: CLAP_WINDOW_API_WIN32.as_ptr() as *const c_char,
            handle: ClapWindowHandleAbi {
                win32: parent.as_ptr(),
            },
        };
        if !unsafe { set_parent(self.plugin, &win) } {
            return Err(PluginBoundaryError::LoadFailed);
        }
        self.attached = true;
        let _ = self.set_visible(true);
        self.get_size()
    }

    fn detach(&mut self) -> Result<(), PluginBoundaryError> {
        if self.created {
            if self.visible
                && let Some(hide_fn) = unsafe { (*self.gui).hide }
            {
                let _ = unsafe { hide_fn(self.plugin) };
                self.visible = false;
            }
            if let Some(destroy_fn) = unsafe { (*self.gui).destroy } {
                unsafe { destroy_fn(self.plugin) };
            }
            self.created = false;
            self.attached = false;
        }
        Ok(())
    }

    fn get_size(&self) -> Result<EditorSize, PluginBoundaryError> {
        if !self.created {
            return Err(PluginBoundaryError::NotFound);
        }
        if let Some(get_sz) = unsafe { (*self.gui).get_size } {
            let (mut w, mut h) = (0u32, 0u32);
            if unsafe { get_sz(self.plugin, &mut w, &mut h) } && w > 0 && h > 0 {
                return Ok(EditorSize {
                    width: w,
                    height: h,
                });
            }
        }
        Ok(self.last_size)
    }

    fn can_resize(&self) -> bool {
        self.created
            && unsafe { (*self.gui).can_resize }.is_some_and(|f| unsafe { f(self.plugin) })
    }

    fn resize_hints(&self) -> Option<EditorResizeHints> {
        if !self.created {
            return None;
        }
        let get_hints = unsafe { (*self.gui).get_resize_hints }?;
        let mut raw = ClapGuiResizeHintsAbi::default();
        if unsafe { get_hints(self.plugin, &mut raw) } {
            Some(EditorResizeHints {
                can_resize_horizontally: raw.can_resize_horizontally,
                can_resize_vertically: raw.can_resize_vertically,
                preserve_aspect_ratio: raw.preserve_aspect_ratio,
                aspect_ratio_width: raw.aspect_ratio_width,
                aspect_ratio_height: raw.aspect_ratio_height,
            })
        } else {
            None
        }
    }

    fn check_size_constraint(&self, desired: EditorSize) -> EditorSize {
        if !self.created {
            return desired;
        }
        let mut w = desired.width.max(1);
        let mut h = desired.height.max(1);
        if let Some(adjust) = unsafe { (*self.gui).adjust_size } {
            let _ = unsafe { adjust(self.plugin, &mut w, &mut h) };
        }
        EditorSize {
            width: w.max(1),
            height: h.max(1),
        }
    }

    fn resize(&mut self, desired: EditorSize) -> Result<EditorSize, PluginBoundaryError> {
        if !self.created {
            return Err(PluginBoundaryError::NotFound);
        }
        if !self.can_resize() {
            return self.get_size();
        }
        let adjusted = self.check_size_constraint(desired);
        let set_sz =
            unsafe { (*self.gui).set_size }.ok_or(PluginBoundaryError::UnsupportedFormat)?;
        if !unsafe { set_sz(self.plugin, adjusted.width, adjusted.height) } {
            return Err(PluginBoundaryError::InvalidParameter);
        }
        self.last_size = adjusted;
        Ok(adjusted)
    }

    fn set_visible(&mut self, visible: bool) -> Result<(), PluginBoundaryError> {
        if !self.created {
            return Err(PluginBoundaryError::NotFound);
        }
        let ok = if visible {
            unsafe { (*self.gui).show }.is_none_or(|f| unsafe { f(self.plugin) })
        } else {
            unsafe { (*self.gui).hide }.is_none_or(|f| unsafe { f(self.plugin) })
        };
        if ok {
            self.visible = visible;
            Ok(())
        } else {
            Err(PluginBoundaryError::LoadFailed)
        }
    }

    fn set_scale(&mut self, scale: f64) -> Result<(), PluginBoundaryError> {
        if !self.created || !scale.is_finite() || scale <= 0.0 {
            return Err(PluginBoundaryError::InvalidParameter);
        }
        if let Some(set_sc) = unsafe { (*self.gui).set_scale } {
            let _ = unsafe { set_sc(self.plugin, scale) };
        }
        Ok(())
    }

    fn is_attached(&self) -> bool {
        self.attached
    }

    fn host_events(&self) -> Option<Arc<Mutex<EditorHostEvents>>> {
        self.host_events.clone()
    }
}

impl Drop for ClapGuiEditorView {
    fn drop(&mut self) {
        let _ = self.detach();
    }
}

/// Native VST3 `IPlugView` COM editor view bound to Win32 `"HWND"` with an owned `IPlugFrame`.
pub struct Vst3PlugViewEditor {
    view: *mut Vst3IPlugViewCom,
    plug_frame: Box<Vst3IPlugFrameCom>,
    events: Arc<Mutex<EditorHostEvents>>,
    attached: bool,
    released: bool,
    last_size: EditorSize,
}

unsafe impl Send for Vst3PlugViewEditor {}

impl Vst3PlugViewEditor {
    /// Wrap a COM `IPlugView*` (takes ownership and calls `release()` on Drop).
    pub fn from_raw(view: *mut Vst3IPlugViewCom) -> Result<Self, PluginBoundaryError> {
        if view.is_null() {
            return Err(PluginBoundaryError::LoadFailed);
        }
        let vtbl = unsafe { (*view).vtbl };
        if vtbl.is_null() {
            return Err(PluginBoundaryError::LoadFailed);
        }
        let supported = unsafe { (*vtbl).is_platform_type_supported }
            .is_some_and(|f| unsafe { f(view, VST3_PLATFORM_TYPE_HWND.as_ptr() as *const c_char) } == VST3_K_RESULT_OK);
        if !supported {
            return Err(PluginBoundaryError::UnsupportedFormat);
        }

        let events = Arc::new(Mutex::new(EditorHostEvents::default()));
        let mut plug_frame = Box::new(Vst3IPlugFrameCom {
            vtbl: &VST3_IPLUG_FRAME_VTBL,
            ref_count: AtomicU32::new(1),
            events: Arc::clone(&events),
        });
        if let Some(set_frame) = unsafe { (*vtbl).set_frame } {
            let _ = unsafe { set_frame(view, &mut *plug_frame) };
        }
        let mut last_size = EditorSize {
            width: 640,
            height: 480,
        };
        if let Some(get_sz) = unsafe { (*vtbl).get_size } {
            let mut rect = Vst3ViewRect::default();
            if unsafe { get_sz(view, &mut rect) } == VST3_K_RESULT_OK && rect.width() > 0 && rect.height() > 0 {
                last_size = EditorSize {
                    width: rect.width(),
                    height: rect.height(),
                };
            }
        }
        Ok(Self {
            view,
            plug_frame,
            events,
            attached: false,
            released: false,
            last_size,
        })
    }

    fn vtbl(&self) -> Option<&Vst3IPlugViewVtbl> {
        if self.view.is_null() || self.released {
            return None;
        }
        let vtbl = unsafe { (*self.view).vtbl };
        if vtbl.is_null() {
            None
        } else {
            Some(unsafe { &*vtbl })
        }
    }
}

impl PluginEditorView for Vst3PlugViewEditor {
    fn api_kind(&self) -> EditorApiKind {
        EditorApiKind::Vst3PlugViewHwnd
    }

    fn is_supported(&self) -> bool {
        self.vtbl()
            .and_then(|v| v.is_platform_type_supported)
            .is_some_and(|f| {
                let res = unsafe { f(self.view, VST3_PLATFORM_TYPE_HWND.as_ptr() as *const c_char) };
                res == VST3_K_RESULT_OK
            })
    }

    fn attach(&mut self, parent: NativeWindowHandle) -> Result<EditorSize, PluginBoundaryError> {
        if !parent.is_valid() {
            return Err(PluginBoundaryError::InvalidParameter);
        }
        let vtbl = self.vtbl().ok_or(PluginBoundaryError::NotFound)?;
        let attached_fn = vtbl.attached.ok_or(PluginBoundaryError::UnsupportedFormat)?;
        let res = unsafe {
            attached_fn(
                self.view,
                parent.as_ptr(),
                VST3_PLATFORM_TYPE_HWND.as_ptr() as *const c_char,
            )
        };
        if res != VST3_K_RESULT_OK {
            return Err(PluginBoundaryError::LoadFailed);
        }
        self.attached = true;
        self.get_size()
    }

    fn detach(&mut self) -> Result<(), PluginBoundaryError> {
        if !self.view.is_null() && !self.released {
            let vtbl_ptr = unsafe { (*self.view).vtbl };
            if !vtbl_ptr.is_null() {
                if self.attached
                    && let Some(removed_fn) = unsafe { (*vtbl_ptr).removed }
                {
                    let _ = unsafe { removed_fn(self.view) };
                    self.attached = false;
                }
                if let Some(set_frame) = unsafe { (*vtbl_ptr).set_frame } {
                    let _ = unsafe { set_frame(self.view, std::ptr::null_mut()) };
                }
                if let Some(release_fn) = unsafe { (*vtbl_ptr).base.release } {
                    let _ = unsafe { release_fn(self.view as *mut c_void) };
                }
            }
            self.released = true;
            self.view = std::ptr::null_mut();
        }
        Ok(())
    }

    fn get_size(&self) -> Result<EditorSize, PluginBoundaryError> {
        let vtbl = self.vtbl().ok_or(PluginBoundaryError::NotFound)?;
        if let Some(get_sz) = vtbl.get_size {
            let mut rect = Vst3ViewRect::default();
            if unsafe { get_sz(self.view, &mut rect) } == VST3_K_RESULT_OK && rect.width() > 0 && rect.height() > 0 {
                return Ok(EditorSize {
                    width: rect.width(),
                    height: rect.height(),
                });
            }
        }
        Ok(self.last_size)
    }

    fn can_resize(&self) -> bool {
        self.vtbl()
            .and_then(|v| v.can_resize)
            .is_some_and(|f| unsafe { f(self.view) } == VST3_K_RESULT_OK)
    }

    fn resize_hints(&self) -> Option<EditorResizeHints> {
        let resizable = self.can_resize();
        Some(EditorResizeHints {
            can_resize_horizontally: resizable,
            can_resize_vertically: resizable,
            preserve_aspect_ratio: false,
            aspect_ratio_width: 0,
            aspect_ratio_height: 0,
        })
    }

    fn check_size_constraint(&self, desired: EditorSize) -> EditorSize {
        let Some(vtbl) = self.vtbl() else {
            return desired;
        };
        let mut rect = Vst3ViewRect::from_size(desired.width.max(1), desired.height.max(1));
        if let Some(check_fn) = vtbl.check_size_constraint {
            let _ = unsafe { check_fn(self.view, &mut rect) };
        }
        EditorSize {
            width: rect.width().max(1),
            height: rect.height().max(1),
        }
    }

    fn resize(&mut self, desired: EditorSize) -> Result<EditorSize, PluginBoundaryError> {
        let vtbl = self.vtbl().ok_or(PluginBoundaryError::NotFound)?;
        if !self.can_resize() {
            return self.get_size();
        }
        let constrained = self.check_size_constraint(desired);
        let mut rect = Vst3ViewRect::from_size(constrained.width, constrained.height);
        let on_size = vtbl.on_size.ok_or(PluginBoundaryError::UnsupportedFormat)?;
        if unsafe { on_size(self.view, &mut rect) } != VST3_K_RESULT_OK {
            return Err(PluginBoundaryError::InvalidParameter);
        }
        let actual = EditorSize {
            width: rect.width().max(1),
            height: rect.height().max(1),
        };
        self.last_size = actual;
        Ok(actual)
    }

    fn set_visible(&mut self, _visible: bool) -> Result<(), PluginBoundaryError> {
        if self.released {
            return Err(PluginBoundaryError::NotFound);
        }
        Ok(())
    }

    fn set_scale(&mut self, scale: f64) -> Result<(), PluginBoundaryError> {
        if !scale.is_finite() || scale <= 0.0 {
            return Err(PluginBoundaryError::InvalidParameter);
        }
        Ok(())
    }

    fn is_attached(&self) -> bool {
        self.attached
    }

    fn set_focus(&mut self, focused: bool) -> Result<(), PluginBoundaryError> {
        let vtbl = self.vtbl().ok_or(PluginBoundaryError::NotFound)?;
        if let Some(on_focus) = vtbl.on_focus {
            let _ = unsafe { on_focus(self.view, u8::from(focused)) };
        }
        Ok(())
    }

    fn host_events(&self) -> Option<Arc<Mutex<EditorHostEvents>>> {
        let _ = &self.plug_frame;
        Some(Arc::clone(&self.events))
    }
}

impl Drop for Vst3PlugViewEditor {
    fn drop(&mut self) {
        let _ = self.detach();
    }
}

/// Deterministic, thread-safe mock editor backend for testing attach/resize/visible/close
/// lifecycles without requiring a live `.vst3` or `.clap` GUI DLL.
#[derive(Debug, Clone)]
pub struct MockPluginEditorState {
    pub supported: bool,
    pub resizable: bool,
    pub min_size: EditorSize,
    pub max_size: EditorSize,
    pub current_size: EditorSize,
    pub parent: Option<NativeWindowHandle>,
    pub visible: bool,
    pub focused: bool,
    pub scale: f64,
    pub attach_count: u32,
    pub detach_count: u32,
    pub resize_history: Vec<EditorSize>,
    pub fail_attach: bool,
}

impl Default for MockPluginEditorState {
    fn default() -> Self {
        Self {
            supported: true,
            resizable: true,
            min_size: EditorSize {
                width: 240,
                height: 160,
            },
            max_size: EditorSize {
                width: 1920,
                height: 1080,
            },
            current_size: EditorSize {
                width: 640,
                height: 480,
            },
            parent: None,
            visible: false,
            focused: false,
            scale: 1.0,
            attach_count: 0,
            detach_count: 0,
            resize_history: Vec::new(),
            fail_attach: false,
        }
    }
}

/// Mockable [`PluginEditorView`] implementation recording full lifecycle transitions.
#[derive(Debug, Clone, Default)]
pub struct MockPluginEditorView {
    pub state: Arc<Mutex<MockPluginEditorState>>,
    pub events: Arc<Mutex<EditorHostEvents>>,
}

impl MockPluginEditorView {
    pub fn new(initial: EditorSize, resizable: bool) -> Self {
        let st = MockPluginEditorState {
            current_size: initial,
            resizable,
            ..Default::default()
        };
        Self {
            state: Arc::new(Mutex::new(st)),
            events: Arc::new(Mutex::new(EditorHostEvents::default())),
        }
    }

    pub fn snapshot(&self) -> MockPluginEditorState {
        self.state.lock().unwrap().clone()
    }
}

impl PluginEditorView for MockPluginEditorView {
    fn api_kind(&self) -> EditorApiKind {
        EditorApiKind::Mock
    }

    fn is_supported(&self) -> bool {
        self.state.lock().unwrap().supported
    }

    fn attach(&mut self, parent: NativeWindowHandle) -> Result<EditorSize, PluginBoundaryError> {
        if !parent.is_valid() {
            return Err(PluginBoundaryError::InvalidParameter);
        }
        let mut st = self.state.lock().unwrap();
        if !st.supported {
            return Err(PluginBoundaryError::UnsupportedFormat);
        }
        if st.fail_attach {
            return Err(PluginBoundaryError::LoadFailed);
        }
        st.parent = Some(parent);
        st.visible = true;
        st.attach_count += 1;
        Ok(st.current_size)
    }

    fn detach(&mut self) -> Result<(), PluginBoundaryError> {
        let mut st = self.state.lock().unwrap();
        if st.parent.is_some() {
            st.parent = None;
            st.visible = false;
            st.focused = false;
            st.detach_count += 1;
        }
        Ok(())
    }

    fn get_size(&self) -> Result<EditorSize, PluginBoundaryError> {
        Ok(self.state.lock().unwrap().current_size)
    }

    fn can_resize(&self) -> bool {
        self.state.lock().unwrap().resizable
    }

    fn resize_hints(&self) -> Option<EditorResizeHints> {
        let st = self.state.lock().unwrap();
        Some(EditorResizeHints {
            can_resize_horizontally: st.resizable,
            can_resize_vertically: st.resizable,
            preserve_aspect_ratio: false,
            aspect_ratio_width: 0,
            aspect_ratio_height: 0,
        })
    }

    fn check_size_constraint(&self, desired: EditorSize) -> EditorSize {
        let st = self.state.lock().unwrap();
        EditorSize {
            width: desired.width.clamp(st.min_size.width, st.max_size.width),
            height: desired.height.clamp(st.min_size.height, st.max_size.height),
        }
    }

    fn resize(&mut self, desired: EditorSize) -> Result<EditorSize, PluginBoundaryError> {
        let constrained = self.check_size_constraint(desired);
        let mut st = self.state.lock().unwrap();
        if !st.resizable {
            return Ok(st.current_size);
        }
        st.current_size = constrained;
        st.resize_history.push(constrained);
        Ok(constrained)
    }

    fn set_visible(&mut self, visible: bool) -> Result<(), PluginBoundaryError> {
        self.state.lock().unwrap().visible = visible;
        Ok(())
    }

    fn set_scale(&mut self, scale: f64) -> Result<(), PluginBoundaryError> {
        if !scale.is_finite() || scale <= 0.0 {
            return Err(PluginBoundaryError::InvalidParameter);
        }
        self.state.lock().unwrap().scale = scale;
        Ok(())
    }

    fn is_attached(&self) -> bool {
        self.state.lock().unwrap().parent.is_some()
    }

    fn set_focus(&mut self, focused: bool) -> Result<(), PluginBoundaryError> {
        self.state.lock().unwrap().focused = focused;
        Ok(())
    }

    fn host_events(&self) -> Option<Arc<Mutex<EditorHostEvents>>> {
        Some(Arc::clone(&self.events))
    }
}

#[cfg(all(windows, target_arch = "x86_64"))]
mod win64_editor {
    use super::*;
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::sync::Once;

    pub type Hwnd = *mut c_void;

    const WS_OVERLAPPEDWINDOW: u32 = 0x00CF_0000;
    const WS_CHILD: u32 = 0x4000_0000;
    const WS_CLIPCHILDREN: u32 = 0x0200_0000;
    const SW_HIDE: i32 = 0;
    const SW_SHOW: i32 = 5;
    const PM_REMOVE: u32 = 0x0001;

    #[repr(C)]
    struct WndClassW {
        style: u32,
        lpfn_wnd_proc: Option<unsafe extern "system" fn(Hwnd, u32, usize, isize) -> isize>,
        cb_cls_extra: i32,
        cb_wnd_extra: i32,
        h_instance: *mut c_void,
        h_icon: *mut c_void,
        h_cursor: *mut c_void,
        hbr_background: *mut c_void,
        lpsz_menu_name: *const u16,
        lpsz_class_name: *const u16,
    }

    #[repr(C)]
    #[derive(Default)]
    struct WinRect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[repr(C)]
    #[derive(Default)]
    struct WinMsg {
        hwnd: Hwnd,
        message: u32,
        w_param: usize,
        l_param: isize,
        time: u32,
        pt_x: i32,
        pt_y: i32,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetModuleHandleW(lp_module_name: *const u16) -> *mut c_void;
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn RegisterClassW(lp_wnd_class: *const WndClassW) -> u16;
        fn CreateWindowExW(
            dw_ex_style: u32,
            lp_class_name: *const u16,
            lp_window_name: *const u16,
            dw_style: u32,
            x: i32,
            y: i32,
            n_width: i32,
            n_height: i32,
            h_wnd_parent: Hwnd,
            h_menu: *mut c_void,
            h_instance: *mut c_void,
            lp_param: *mut c_void,
        ) -> Hwnd;
        fn DestroyWindow(h_wnd: Hwnd) -> i32;
        fn MoveWindow(
            h_wnd: Hwnd,
            x: i32,
            y: i32,
            n_width: i32,
            n_height: i32,
            b_repaint: i32,
        ) -> i32;
        fn ShowWindow(h_wnd: Hwnd, n_cmd_show: i32) -> i32;
        fn GetClientRect(h_wnd: Hwnd, lp_rect: *mut WinRect) -> i32;
        fn AdjustWindowRectEx(
            lp_rect: *mut WinRect,
            dw_style: u32,
            b_menu: i32,
            dw_ex_style: u32,
        ) -> i32;
        fn IsWindow(h_wnd: Hwnd) -> i32;
        fn DefWindowProcW(h_wnd: Hwnd, msg: u32, w_param: usize, l_param: isize) -> isize;
        fn PeekMessageW(
            lp_msg: *mut WinMsg,
            h_wnd: Hwnd,
            w_msg_filter_min: u32,
            w_msg_filter_max: u32,
            w_remove_msg: u32,
        ) -> i32;
        fn TranslateMessage(lp_msg: *const WinMsg) -> i32;
        fn DispatchMessageW(lp_msg: *const WinMsg) -> isize;
    }

    fn wide_null(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
    }

    static REGISTER_CLASS: Once = Once::new();
    const HOST_CLASS_NAME: &str = "CombinePluginEditorHostWnd";

    fn ensure_class_registered() -> Result<*mut c_void, PluginBoundaryError> {
        let hinst = unsafe { GetModuleHandleW(std::ptr::null()) };
        REGISTER_CLASS.call_once(|| {
            let class_w = wide_null(HOST_CLASS_NAME);
            let wc = WndClassW {
                style: 0,
                lpfn_wnd_proc: Some(DefWindowProcW),
                cb_cls_extra: 0,
                cb_wnd_extra: 0,
                h_instance: hinst,
                h_icon: std::ptr::null_mut(),
                h_cursor: std::ptr::null_mut(),
                hbr_background: std::ptr::null_mut(),
                lpsz_menu_name: std::ptr::null(),
                lpsz_class_name: class_w.as_ptr(),
            };
            unsafe {
                let _ = RegisterClassW(&wc);
            }
        });
        Ok(hinst)
    }

    /// Win64 container `HWND` for embedding native VST3 (`IPlugView`) or CLAP (`clap_gui`) editors.
    pub struct Win32PluginHostWindow {
        hwnd: Hwnd,
        style: u32,
    }

    unsafe impl Send for Win32PluginHostWindow {}

    impl Win32PluginHostWindow {
        /// Create a Win64 host container `HWND` (child of `parent` if provided, or top-level).
        pub fn create(
            title: &str,
            size: EditorSize,
            parent: Option<NativeWindowHandle>,
            visible: bool,
        ) -> Result<Self, PluginBoundaryError> {
            let hinst = ensure_class_registered()?;
            let class_w = wide_null(HOST_CLASS_NAME);
            let title_w = wide_null(title);
            let (style, parent_hwnd) = match parent {
                Some(p) if p.is_valid() => (WS_CHILD | WS_CLIPCHILDREN, p.as_ptr()),
                _ => (WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN, std::ptr::null_mut()),
            };
            let mut rc = WinRect {
                left: 0,
                top: 0,
                right: size.width.max(1) as i32,
                bottom: size.height.max(1) as i32,
            };
            unsafe {
                let _ = AdjustWindowRectEx(&mut rc, style, 0, 0);
            }
            let hwnd = unsafe {
                CreateWindowExW(
                    0,
                    class_w.as_ptr(),
                    title_w.as_ptr(),
                    style,
                    0,
                    0,
                    rc.right - rc.left,
                    rc.bottom - rc.top,
                    parent_hwnd,
                    std::ptr::null_mut(),
                    hinst,
                    std::ptr::null_mut(),
                )
            };
            if hwnd.is_null() {
                return Err(PluginBoundaryError::LoadFailed);
            }
            if visible {
                unsafe {
                    let _ = ShowWindow(hwnd, SW_SHOW);
                }
            }
            Ok(Self { hwnd, style })
        }

        pub fn handle(&self) -> NativeWindowHandle {
            NativeWindowHandle(self.hwnd as usize)
        }

        pub fn is_valid(&self) -> bool {
            !self.hwnd.is_null() && unsafe { IsWindow(self.hwnd) } != 0
        }

        pub fn resize(&self, size: EditorSize) -> Result<(), PluginBoundaryError> {
            if !self.is_valid() {
                return Err(PluginBoundaryError::NotFound);
            }
            let mut rc = WinRect {
                left: 0,
                top: 0,
                right: size.width.max(1) as i32,
                bottom: size.height.max(1) as i32,
            };
            unsafe {
                let _ = AdjustWindowRectEx(&mut rc, self.style, 0, 0);
            }
            let ok = unsafe {
                MoveWindow(
                    self.hwnd,
                    0,
                    0,
                    rc.right - rc.left,
                    rc.bottom - rc.top,
                    1,
                )
            };
            if ok == 0 {
                Err(PluginBoundaryError::LoadFailed)
            } else {
                Ok(())
            }
        }

        pub fn set_visible(&self, visible: bool) {
            if self.is_valid() {
                unsafe {
                    let _ = ShowWindow(self.hwnd, if visible { SW_SHOW } else { SW_HIDE });
                }
            }
        }

        pub fn client_size(&self) -> Option<EditorSize> {
            if !self.is_valid() {
                return None;
            }
            let mut rc = WinRect::default();
            if unsafe { GetClientRect(self.hwnd, &mut rc) } != 0 {
                Some(EditorSize {
                    width: (rc.right - rc.left).max(0) as u32,
                    height: (rc.bottom - rc.top).max(0) as u32,
                })
            } else {
                None
            }
        }

        pub fn pump_messages(&self) -> usize {
            if !self.is_valid() {
                return 0;
            }
            let mut count = 0usize;
            let mut msg = WinMsg::default();
            while unsafe { PeekMessageW(&mut msg, self.hwnd, 0, 0, PM_REMOVE) } != 0 {
                unsafe {
                    let _ = TranslateMessage(&msg);
                    let _ = DispatchMessageW(&msg);
                }
                count += 1;
                if count >= 256 {
                    break;
                }
            }
            count
        }
    }

    impl Drop for Win32PluginHostWindow {
        fn drop(&mut self) {
            if !self.hwnd.is_null() {
                unsafe {
                    let _ = DestroyWindow(self.hwnd);
                }
                self.hwnd = std::ptr::null_mut();
            }
        }
    }
}

#[cfg(not(all(windows, target_arch = "x86_64")))]
mod win64_editor {
    use super::*;

    /// Non-Win64 stub for [`Win32PluginHostWindow`].
    pub struct Win32PluginHostWindow;

    impl Win32PluginHostWindow {
        pub fn create(
            _title: &str,
            _size: EditorSize,
            _parent: Option<NativeWindowHandle>,
            _visible: bool,
        ) -> Result<Self, PluginBoundaryError> {
            Err(PluginBoundaryError::UnsupportedFormat)
        }

        pub fn handle(&self) -> NativeWindowHandle {
            NativeWindowHandle::null()
        }

        pub fn is_valid(&self) -> bool {
            false
        }

        pub fn resize(&self, _size: EditorSize) -> Result<(), PluginBoundaryError> {
            Err(PluginBoundaryError::UnsupportedFormat)
        }

        pub fn set_visible(&self, _visible: bool) {}

        pub fn client_size(&self) -> Option<EditorSize> {
            None
        }

        pub fn pump_messages(&self) -> usize {
            0
        }
    }
}

pub use win64_editor::Win32PluginHostWindow;

/// High-level lifecycle controller pairing a [`PluginEditorView`] (`IPlugView`, `clap_gui`,
/// or [`MockPluginEditorView`]) with an optional Win64 container [`Win32PluginHostWindow`] or
/// external parent `HWND`.
///
/// Guarantees strict teardown order on close/Drop: `view.detach()` runs before `Win32PluginHostWindow`
/// is destroyed.
pub struct PluginEditorSession {
    view: Box<dyn PluginEditorView>,
    owned_window: Option<Win32PluginHostWindow>,
    state: EditorLifecycleState,
}

impl PluginEditorSession {
    /// Attach `view` directly onto an existing external parent [`NativeWindowHandle`] (`HWND`).
    pub fn attach_to_parent(
        mut view: Box<dyn PluginEditorView>,
        parent: NativeWindowHandle,
    ) -> Result<Self, PluginBoundaryError> {
        let size = view.attach(parent)?;
        Ok(Self {
            view,
            owned_window: None,
            state: EditorLifecycleState::Attached {
                parent,
                size,
                visible: true,
            },
        })
    }

    /// Create a Win64 host container `HWND` (optionally parented under `outer_parent`) and embed
    /// `view` inside it.
    pub fn open_in_win32_host(
        mut view: Box<dyn PluginEditorView>,
        title: &str,
        outer_parent: Option<NativeWindowHandle>,
        visible: bool,
    ) -> Result<Self, PluginBoundaryError> {
        let initial = view.get_size().unwrap_or(EditorSize {
            width: 640,
            height: 480,
        });
        let host_wnd = Win32PluginHostWindow::create(title, initial, outer_parent, visible)?;
        let parent_handle = host_wnd.handle();
        let actual = view.attach(parent_handle)?;
        if actual != initial {
            let _ = host_wnd.resize(actual);
        }
        let _ = view.set_visible(visible);
        Ok(Self {
            view,
            owned_window: Some(host_wnd),
            state: EditorLifecycleState::Attached {
                parent: parent_handle,
                size: actual,
                visible,
            },
        })
    }

    pub fn state(&self) -> EditorLifecycleState {
        self.state
    }

    pub fn view(&self) -> &dyn PluginEditorView {
        &*self.view
    }

    pub fn view_mut(&mut self) -> &mut dyn PluginEditorView {
        &mut *self.view
    }

    pub fn host_window(&self) -> Option<&Win32PluginHostWindow> {
        self.owned_window.as_ref()
    }

    pub fn resize(&mut self, desired: EditorSize) -> Result<EditorSize, PluginBoundaryError> {
        let actual = self.view.resize(desired)?;
        if let Some(ref wnd) = self.owned_window {
            wnd.resize(actual)?;
        }
        if let EditorLifecycleState::Attached { parent, visible, .. } = self.state {
            self.state = EditorLifecycleState::Attached {
                parent,
                size: actual,
                visible,
            };
        }
        Ok(actual)
    }

    pub fn set_visible(&mut self, visible: bool) -> Result<(), PluginBoundaryError> {
        self.view.set_visible(visible)?;
        if let Some(ref wnd) = self.owned_window {
            wnd.set_visible(visible);
        }
        if let EditorLifecycleState::Attached { parent, size, .. } = self.state {
            self.state = EditorLifecycleState::Attached {
                parent,
                size,
                visible,
            };
        }
        Ok(())
    }

    pub fn pump_events(&mut self) -> Option<EditorSize> {
        if let Some(ref wnd) = self.owned_window {
            let _ = wnd.pump_messages();
        }
        if let Some(ev_arc) = self.view.host_events()
            && let Ok(mut ev) = ev_arc.lock()
            && let Some(req) = ev.requested_resize.take()
        {
            return self.resize(req).ok();
        }
        None
    }

    pub fn close(&mut self) -> Result<(), PluginBoundaryError> {
        if self.state != EditorLifecycleState::Closed {
            let res = self.view.detach();
            drop(self.owned_window.take());
            self.state = EditorLifecycleState::Closed;
            return res;
        }
        Ok(())
    }
}

impl Drop for PluginEditorSession {
    fn drop(&mut self) {
        let _ = self.close();
    }
}

// -----------------------------------------------------------------------------
// Shared-Memory & Lock-Free Subprocess Audio Ring Buffer Streaming
// -----------------------------------------------------------------------------

/// Environment variables configuring the shared-memory audio ring between host and worker.
pub const ENV_PLUGIN_SHM_NAME: &str = "COMBINE_PLUGIN_SHM_NAME";
pub const ENV_PLUGIN_SHM_SLOTS: &str = "COMBINE_PLUGIN_SHM_SLOTS";
pub const ENV_PLUGIN_SHM_FRAMES: &str = "COMBINE_PLUGIN_SHM_FRAMES";

const SHM_AUDIO_MAGIC: u32 = 0x434D_4241; // "CMBA"
const SHM_AUDIO_VERSION: u32 = 1;
const SHM_HEADER_BYTES: usize = 0x180;
const SHM_C2W_WRITE_OFF: usize = 0x40;
const SHM_C2W_READ_OFF: usize = 0x80;
const SHM_W2C_WRITE_OFF: usize = 0xC0;
const SHM_W2C_READ_OFF: usize = 0x100;
const SHM_PARAM_WRITE_OFF: usize = 0x140;
const SHM_PARAM_READ_OFF: usize = 0x144;
const SHM_PARAM_SLOTS: usize = 16;
const SHM_PARAM_TABLE_OFF: usize = 0x180;
const SHM_PARAM_TABLE_BYTES: usize = SHM_PARAM_SLOTS * 8;
const SHM_RINGS_BASE_OFF: usize = SHM_PARAM_TABLE_OFF + SHM_PARAM_TABLE_BYTES;
const SHM_SLOT_HDR_BYTES: usize = 16; // seq(u64) + frames(u32) + flags(u32)

/// Configuration for the cross-process lock-free shared-memory stereo audio ring.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShmAudioRingConfig {
    /// Number of SPSC ring slots per direction (rounded up to a power of two, `>= 2`).
    pub slot_count: usize,
    /// Maximum stereo frames per exchanged block.
    pub max_block_frames: usize,
    pub sample_rate: u32,
}

impl ShmAudioRingConfig {
    pub fn new(slot_count: usize, max_block_frames: usize, sample_rate: u32) -> Self {
        let slots = slot_count.max(2).next_power_of_two();
        Self {
            slot_count: slots,
            max_block_frames: max_block_frames.max(16),
            sample_rate: sample_rate.max(1),
        }
    }

    pub const fn slot_stride_bytes(&self) -> usize {
        SHM_SLOT_HDR_BYTES + self.max_block_frames * 8
    }

    pub const fn total_bytes(&self) -> usize {
        SHM_RINGS_BASE_OFF + self.slot_count * self.slot_stride_bytes() * 2
    }
}

impl Default for ShmAudioRingConfig {
    fn default() -> Self {
        Self::new(8, 1024, 48_000)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShmAudioRole {
    Host,
    Worker,
}

enum ShmBacking {
    Heap(Vec<u8>),
    #[cfg(windows)]
    Win32 {
        handle: windows_sys::Win32::Foundation::HANDLE,
        ptr: *mut u8,
        len: usize,
        _name: String,
    },
}

unsafe impl Send for ShmBacking {}

impl ShmBacking {
    fn base_ptr(&self) -> *mut u8 {
        match self {
            Self::Heap(v) => v.as_ptr() as *mut u8,
            #[cfg(windows)]
            Self::Win32 { ptr, .. } => *ptr,
        }
    }

    fn len(&self) -> usize {
        match self {
            Self::Heap(v) => v.len(),
            #[cfg(windows)]
            Self::Win32 { len, .. } => *len,
        }
    }
}

impl Drop for ShmBacking {
    fn drop(&mut self) {
        #[cfg(windows)]
        if let Self::Win32 { handle, ptr, .. } = self {
            unsafe {
                if !ptr.is_null() {
                    let view = windows_sys::Win32::System::Memory::MEMORY_MAPPED_VIEW_ADDRESS {
                        Value: (*ptr) as *mut _,
                    };
                    windows_sys::Win32::System::Memory::UnmapViewOfFile(view);
                }
                if !handle.is_null() {
                    windows_sys::Win32::Foundation::CloseHandle(*handle);
                }
            }
        }
    }
}

/// Lock-free shared-memory SPSC dual-ring (Host->Worker audio, Worker->Host audio, plus
/// 16-slot lock-free parameter event ring).
pub struct SharedAudioRing {
    backing: ShmBacking,
    config: ShmAudioRingConfig,
    role: ShmAudioRole,
}

unsafe impl Send for SharedAudioRing {}

static SHM_AUDIO_SEQ: AtomicU64 = AtomicU64::new(1);

impl SharedAudioRing {
    /// Allocate an in-memory shared audio ring pair `(Host, Worker)` backed by a single `Arc`
    /// heap slab for cross-thread unit tests on all platforms.
    pub fn new_in_memory_pair(
        config: ShmAudioRingConfig,
    ) -> (SharedAudioRingView, SharedAudioRingView) {
        let mut buf = vec![0u8; config.total_bytes()];
        Self::init_header_slice(&mut buf, config);
        let shared = Arc::new(std::cell::UnsafeCell::new(buf));
        (
            SharedAudioRingView {
                shared: Arc::clone(&shared),
                config,
                role: ShmAudioRole::Host,
            },
            SharedAudioRingView {
                shared,
                config,
                role: ShmAudioRole::Worker,
            },
        )
    }

    /// Create a named Win32 shared-memory audio ring (`Local\combine-plugin-audio-...`).
    #[cfg(windows)]
    pub fn create_win32(
        name: &str,
        config: ShmAudioRingConfig,
    ) -> Result<Self, PluginBoundaryError> {
        use std::ffi::OsStr;
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
        use windows_sys::Win32::System::Memory::{
            CreateFileMappingW, FILE_MAP_ALL_ACCESS, MapViewOfFile, PAGE_READWRITE,
        };

        let len = config.total_bytes();
        let wide: Vec<u16> = OsStr::new(name)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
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
            return Err(PluginBoundaryError::LoadFailed);
        }
        let ptr = unsafe { MapViewOfFile(handle, FILE_MAP_ALL_ACCESS, 0, 0, len) }.Value as *mut u8;
        if ptr.is_null() {
            unsafe { CloseHandle(handle) };
            return Err(PluginBoundaryError::LoadFailed);
        }
        let slice = unsafe { std::slice::from_raw_parts_mut(ptr, len) };
        slice.fill(0);
        Self::init_header_slice(slice, config);
        Ok(Self {
            backing: ShmBacking::Win32 {
                handle,
                ptr,
                len,
                _name: name.to_string(),
            },
            config,
            role: ShmAudioRole::Host,
        })
    }

    /// Open an existing named Win32 shared-memory audio ring in a worker subprocess.
    #[cfg(windows)]
    pub fn open_win32(name: &str, config: ShmAudioRingConfig) -> Result<Self, PluginBoundaryError> {
        use std::ffi::OsStr;
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::Memory::{
            FILE_MAP_ALL_ACCESS, MapViewOfFile, OpenFileMappingW,
        };

        let len = config.total_bytes();
        let wide: Vec<u16> = OsStr::new(name)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let handle = unsafe { OpenFileMappingW(FILE_MAP_ALL_ACCESS, 0, wide.as_ptr()) };
        if handle.is_null() {
            return Err(PluginBoundaryError::LoadFailed);
        }
        let ptr = unsafe { MapViewOfFile(handle, FILE_MAP_ALL_ACCESS, 0, 0, len) }.Value as *mut u8;
        if ptr.is_null() {
            unsafe { CloseHandle(handle) };
            return Err(PluginBoundaryError::LoadFailed);
        }
        let ring = Self {
            backing: ShmBacking::Win32 {
                handle,
                ptr,
                len,
                _name: name.to_string(),
            },
            config,
            role: ShmAudioRole::Worker,
        };
        ring.validate_header()?;
        ring.set_worker_alive(true);
        Ok(ring)
    }

    /// Create an isolated heap-backed [`SharedAudioRing`] (single-owner testing).
    pub fn new_heap(config: ShmAudioRingConfig, role: ShmAudioRole) -> Self {
        let mut buf = vec![0u8; config.total_bytes()];
        Self::init_header_slice(&mut buf, config);
        Self {
            backing: ShmBacking::Heap(buf),
            config,
            role,
        }
    }

    fn init_header_slice(buf: &mut [u8], cfg: ShmAudioRingConfig) {
        buf[0..4].copy_from_slice(&SHM_AUDIO_MAGIC.to_le_bytes());
        buf[4..8].copy_from_slice(&SHM_AUDIO_VERSION.to_le_bytes());
        buf[8..12].copy_from_slice(&(cfg.slot_count as u32).to_le_bytes());
        buf[12..16].copy_from_slice(&(cfg.max_block_frames as u32).to_le_bytes());
        buf[16..20].copy_from_slice(&cfg.sample_rate.to_le_bytes());
        buf[24..28].copy_from_slice(&1u32.to_le_bytes()); // host_alive
    }

    fn validate_header(&self) -> Result<(), PluginBoundaryError> {
        if self.backing.len() < SHM_HEADER_BYTES {
            return Err(PluginBoundaryError::LoadFailed);
        }
        let hdr = unsafe { std::slice::from_raw_parts(self.backing.base_ptr(), 20) };
        let magic = u32::from_le_bytes([hdr[0], hdr[1], hdr[2], hdr[3]]);
        let ver = u32::from_le_bytes([hdr[4], hdr[5], hdr[6], hdr[7]]);
        let slots = u32::from_le_bytes([hdr[8], hdr[9], hdr[10], hdr[11]]) as usize;
        let max_f = u32::from_le_bytes([hdr[12], hdr[13], hdr[14], hdr[15]]) as usize;
        if magic != SHM_AUDIO_MAGIC
            || ver != SHM_AUDIO_VERSION
            || slots != self.config.slot_count
            || max_f != self.config.max_block_frames
        {
            return Err(PluginBoundaryError::LoadFailed);
        }
        Ok(())
    }

    pub fn config(&self) -> ShmAudioRingConfig {
        self.config
    }

    pub fn role(&self) -> ShmAudioRole {
        self.role
    }

    pub fn set_worker_alive(&self, alive: bool) {
        unsafe {
            let a = &*(self.backing.base_ptr().add(20) as *const AtomicU32);
            a.store(u32::from(alive), Ordering::Release);
        }
    }

    pub fn is_worker_alive(&self) -> bool {
        unsafe {
            let a = &*(self.backing.base_ptr().add(20) as *const AtomicU32);
            a.load(Ordering::Acquire) != 0
        }
    }

    #[inline]
    pub fn try_push_c2w(&mut self, seq: u64, left: &[f32], right: &[f32], flags: u32) -> bool {
        unsafe {
            shm_ring_try_push(
                self.backing.base_ptr(),
                self.config,
                true,
                seq,
                left,
                right,
                flags,
            )
        }
    }

    #[inline]
    pub fn try_pop_c2w(
        &mut self,
        out_left: &mut [f32],
        out_right: &mut [f32],
    ) -> Option<(u64, usize, u32)> {
        unsafe {
            shm_ring_try_pop(
                self.backing.base_ptr(),
                self.config,
                true,
                out_left,
                out_right,
            )
        }
    }

    #[inline]
    pub fn try_push_w2c(&mut self, seq: u64, left: &[f32], right: &[f32], flags: u32) -> bool {
        unsafe {
            shm_ring_try_push(
                self.backing.base_ptr(),
                self.config,
                false,
                seq,
                left,
                right,
                flags,
            )
        }
    }

    #[inline]
    pub fn try_pop_w2c(
        &mut self,
        out_left: &mut [f32],
        out_right: &mut [f32],
    ) -> Option<(u64, usize, u32)> {
        unsafe {
            shm_ring_try_pop(
                self.backing.base_ptr(),
                self.config,
                false,
                out_left,
                out_right,
            )
        }
    }

    #[inline]
    pub fn try_push_param(&mut self, id: ParameterId, value: ParameterValue) -> bool {
        unsafe { shm_param_try_push(self.backing.base_ptr(), id, value) }
    }

    #[inline]
    pub fn try_pop_param(&mut self) -> Option<(ParameterId, ParameterValue)> {
        unsafe { shm_param_try_pop(self.backing.base_ptr()) }
    }
}

/// Thread-safe endpoint handle over an in-memory shared audio ring slab (used in unit tests).
pub struct SharedAudioRingView {
    shared: Arc<std::cell::UnsafeCell<Vec<u8>>>,
    config: ShmAudioRingConfig,
    role: ShmAudioRole,
}

// SAFETY: SPSC protocol guarantees Host writes only C2W/param write indices and Worker writes
// only W2C/read indices across disjoint cache-aligned slots.
unsafe impl Send for SharedAudioRingView {}

impl SharedAudioRingView {
    fn base_ptr(&self) -> *mut u8 {
        unsafe { (*self.shared.get()).as_mut_ptr() }
    }

    pub fn role(&self) -> ShmAudioRole {
        self.role
    }

    pub fn config(&self) -> ShmAudioRingConfig {
        self.config
    }

    pub fn try_push_c2w(&mut self, seq: u64, left: &[f32], right: &[f32], flags: u32) -> bool {
        unsafe { shm_ring_try_push(self.base_ptr(), self.config, true, seq, left, right, flags) }
    }

    pub fn try_pop_c2w(
        &mut self,
        out_left: &mut [f32],
        out_right: &mut [f32],
    ) -> Option<(u64, usize, u32)> {
        unsafe { shm_ring_try_pop(self.base_ptr(), self.config, true, out_left, out_right) }
    }

    pub fn try_push_w2c(&mut self, seq: u64, left: &[f32], right: &[f32], flags: u32) -> bool {
        unsafe { shm_ring_try_push(self.base_ptr(), self.config, false, seq, left, right, flags) }
    }

    pub fn try_pop_w2c(
        &mut self,
        out_left: &mut [f32],
        out_right: &mut [f32],
    ) -> Option<(u64, usize, u32)> {
        unsafe { shm_ring_try_pop(self.base_ptr(), self.config, false, out_left, out_right) }
    }

    pub fn try_push_param(&mut self, id: ParameterId, value: ParameterValue) -> bool {
        unsafe { shm_param_try_push(self.base_ptr(), id, value) }
    }

    pub fn try_pop_param(&mut self) -> Option<(ParameterId, ParameterValue)> {
        unsafe { shm_param_try_pop(self.base_ptr()) }
    }
}

unsafe fn shm_ring_try_push(
    base: *mut u8,
    cfg: ShmAudioRingConfig,
    is_c2w: bool,
    seq: u64,
    left: &[f32],
    right: &[f32],
    flags: u32,
) -> bool {
    let frames = left.len().min(right.len());
    if frames > cfg.max_block_frames {
        return false;
    }
    let (w_off, r_off, ring_idx) = if is_c2w {
        (SHM_C2W_WRITE_OFF, SHM_C2W_READ_OFF, 0usize)
    } else {
        (SHM_W2C_WRITE_OFF, SHM_W2C_READ_OFF, 1usize)
    };
    let write_idx = unsafe { &*(base.add(w_off) as *const AtomicU32) };
    let read_idx = unsafe { &*(base.add(r_off) as *const AtomicU32) };
    let w = write_idx.load(Ordering::Relaxed);
    let r = read_idx.load(Ordering::Acquire);
    if w.wrapping_sub(r) >= cfg.slot_count as u32 {
        return false;
    }
    let slot_idx = (w as usize) & (cfg.slot_count - 1);
    let stride = cfg.slot_stride_bytes();
    let dir_base = SHM_RINGS_BASE_OFF + ring_idx * cfg.slot_count * stride;
    let slot_ptr = unsafe { base.add(dir_base + slot_idx * stride) };

    unsafe {
        std::ptr::copy_nonoverlapping(seq.to_le_bytes().as_ptr(), slot_ptr, 8);
        std::ptr::copy_nonoverlapping((frames as u32).to_le_bytes().as_ptr(), slot_ptr.add(8), 4);
        std::ptr::copy_nonoverlapping(flags.to_le_bytes().as_ptr(), slot_ptr.add(12), 4);

        let l_dst = slot_ptr.add(SHM_SLOT_HDR_BYTES) as *mut f32;
        let r_dst = slot_ptr.add(SHM_SLOT_HDR_BYTES + cfg.max_block_frames * 4) as *mut f32;
        if frames > 0 {
            std::ptr::copy_nonoverlapping(left.as_ptr(), l_dst, frames);
            std::ptr::copy_nonoverlapping(right.as_ptr(), r_dst, frames);
        }
    }
    write_idx.store(w.wrapping_add(1), Ordering::Release);
    true
}

unsafe fn shm_ring_try_pop(
    base: *mut u8,
    cfg: ShmAudioRingConfig,
    is_c2w: bool,
    out_left: &mut [f32],
    out_right: &mut [f32],
) -> Option<(u64, usize, u32)> {
    let (w_off, r_off, ring_idx) = if is_c2w {
        (SHM_C2W_WRITE_OFF, SHM_C2W_READ_OFF, 0usize)
    } else {
        (SHM_W2C_WRITE_OFF, SHM_W2C_READ_OFF, 1usize)
    };
    let write_idx = unsafe { &*(base.add(w_off) as *const AtomicU32) };
    let read_idx = unsafe { &*(base.add(r_off) as *const AtomicU32) };
    let r = read_idx.load(Ordering::Relaxed);
    let w = write_idx.load(Ordering::Acquire);
    if w == r || w.wrapping_sub(r) > cfg.slot_count as u32 {
        return None;
    }
    let slot_idx = (r as usize) & (cfg.slot_count - 1);
    let stride = cfg.slot_stride_bytes();
    let dir_base = SHM_RINGS_BASE_OFF + ring_idx * cfg.slot_count * stride;
    let slot_ptr = unsafe { base.add(dir_base + slot_idx * stride) };

    let mut hdr = [0u8; 16];
    unsafe {
        std::ptr::copy_nonoverlapping(slot_ptr, hdr.as_mut_ptr(), 16);
    }
    let seq = u64::from_le_bytes(hdr[0..8].try_into().unwrap());
    let frames = (u32::from_le_bytes(hdr[8..12].try_into().unwrap()) as usize)
        .min(cfg.max_block_frames)
        .min(out_left.len())
        .min(out_right.len());
    let flags = u32::from_le_bytes(hdr[12..16].try_into().unwrap());

    if frames > 0 {
        unsafe {
            let l_src = slot_ptr.add(SHM_SLOT_HDR_BYTES) as *const f32;
            let r_src = slot_ptr.add(SHM_SLOT_HDR_BYTES + cfg.max_block_frames * 4) as *const f32;
            std::ptr::copy_nonoverlapping(l_src, out_left.as_mut_ptr(), frames);
            std::ptr::copy_nonoverlapping(r_src, out_right.as_mut_ptr(), frames);
        }
    }
    read_idx.store(r.wrapping_add(1), Ordering::Release);
    Some((seq, frames, flags))
}

unsafe fn shm_param_try_push(base: *mut u8, id: ParameterId, value: ParameterValue) -> bool {
    let write_idx = unsafe { &*(base.add(SHM_PARAM_WRITE_OFF) as *const AtomicU32) };
    let read_idx = unsafe { &*(base.add(SHM_PARAM_READ_OFF) as *const AtomicU32) };
    let w = write_idx.load(Ordering::Relaxed);
    let r = read_idx.load(Ordering::Acquire);
    if w.wrapping_sub(r) >= SHM_PARAM_SLOTS as u32 {
        return false;
    }
    let slot_idx = (w as usize) & (SHM_PARAM_SLOTS - 1);
    let slot_ptr = unsafe { base.add(SHM_PARAM_TABLE_OFF + slot_idx * 8) };
    unsafe {
        std::ptr::copy_nonoverlapping(id.0.to_le_bytes().as_ptr(), slot_ptr, 4);
        std::ptr::copy_nonoverlapping(value.0.to_bits().to_le_bytes().as_ptr(), slot_ptr.add(4), 4);
    }
    write_idx.store(w.wrapping_add(1), Ordering::Release);
    true
}

unsafe fn shm_param_try_pop(base: *mut u8) -> Option<(ParameterId, ParameterValue)> {
    let write_idx = unsafe { &*(base.add(SHM_PARAM_WRITE_OFF) as *const AtomicU32) };
    let read_idx = unsafe { &*(base.add(SHM_PARAM_READ_OFF) as *const AtomicU32) };
    let r = read_idx.load(Ordering::Relaxed);
    let w = write_idx.load(Ordering::Acquire);
    if w == r || w.wrapping_sub(r) > SHM_PARAM_SLOTS as u32 {
        return None;
    }
    let slot_idx = (r as usize) & (SHM_PARAM_SLOTS - 1);
    let slot_ptr = unsafe { base.add(SHM_PARAM_TABLE_OFF + slot_idx * 8) };
    let mut bytes = [0u8; 8];
    unsafe {
        std::ptr::copy_nonoverlapping(slot_ptr, bytes.as_mut_ptr(), 8);
    }
    let id = u32::from_le_bytes(bytes[0..4].try_into().unwrap());
    let val = f32::from_bits(u32::from_le_bytes(bytes[4..8].try_into().unwrap()));
    read_idx.store(r.wrapping_add(1), Ordering::Release);
    Some((ParameterId(id), ParameterValue(val)))
}

struct SpscInner<T> {
    buf: UnsafeCell<Vec<MaybeUninit<T>>>,
    mask: usize,
    write_idx: AtomicUsize,
    read_idx: AtomicUsize,
}

unsafe impl<T: Send> Sync for SpscInner<T> {}
unsafe impl<T: Send> Send for SpscInner<T> {}

impl<T> Drop for SpscInner<T> {
    fn drop(&mut self) {
        let r = *self.read_idx.get_mut();
        let w = *self.write_idx.get_mut();
        let buf = self.buf.get_mut();
        let mut idx = r;
        while idx != w {
            unsafe {
                buf[idx & self.mask].assume_init_drop();
            }
            idx = idx.wrapping_add(1);
        }
    }
}

struct SpscTx<T>(Arc<SpscInner<T>>);
struct SpscRx<T>(Arc<SpscInner<T>>);

unsafe impl<T: Send> Send for SpscTx<T> {}
unsafe impl<T: Send> Send for SpscRx<T> {}

fn spsc_channel<T: Send>(capacity: usize) -> (SpscTx<T>, SpscRx<T>) {
    let cap = capacity.max(2).next_power_of_two();
    let mut vec = Vec::with_capacity(cap);
    for _ in 0..cap {
        vec.push(MaybeUninit::uninit());
    }
    let inner = Arc::new(SpscInner {
        buf: UnsafeCell::new(vec),
        mask: cap - 1,
        write_idx: AtomicUsize::new(0),
        read_idx: AtomicUsize::new(0),
    });
    (SpscTx(Arc::clone(&inner)), SpscRx(inner))
}

impl<T> SpscTx<T> {
    fn push(&mut self, value: T) -> Result<(), T> {
        let w = self.0.write_idx.load(Ordering::Relaxed);
        let r = self.0.read_idx.load(Ordering::Acquire);
        if w.wrapping_sub(r) > self.0.mask {
            return Err(value);
        }
        unsafe {
            let buf = &mut *self.0.buf.get();
            buf[w & self.0.mask].write(value);
        }
        self.0.write_idx.store(w.wrapping_add(1), Ordering::Release);
        Ok(())
    }
}

impl<T> SpscRx<T> {
    fn pop(&mut self) -> Option<T> {
        let r = self.0.read_idx.load(Ordering::Relaxed);
        let w = self.0.write_idx.load(Ordering::Acquire);
        if w == r {
            return None;
        }
        let val = unsafe {
            let buf = &*self.0.buf.get();
            buf[r & self.0.mask].assume_init_read()
        };
        self.0.read_idx.store(r.wrapping_add(1), Ordering::Release);
        Some(val)
    }
}

#[derive(Debug, Clone)]
struct RingAudioBlock {
    frames: usize,
    left: Vec<f32>,
    right: Vec<f32>,
}

enum RingWorkerCmd {
    SetParam(ParameterId, ParameterValue),
    Reset,
    Shutdown,
}

/// Telemetry counters for [`LockFreePluginRingStream`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RingStreamMetrics {
    pub blocks_submitted: u64,
    pub blocks_completed: u64,
    pub underruns: u64,
    pub overruns: u64,
    pub crashed: bool,
}

/// Lock-free SPSC audio-thread ring decoupling real-time audio callbacks from a
/// background out-of-process [`Vst3BridgeTransport`] worker pump (such as [`SubprocessPluginBridge`]
/// with SHM ring exchange).
///
/// The audio thread calls [`LockFreePluginRingStream::process_rt_block`], which never allocates,
/// locks, or blocks on IPC; when the worker ring is priming or underruns/crashes, audio safely
/// bypasses.
pub struct LockFreePluginRingStream {
    in_tx: SpscTx<RingAudioBlock>,
    out_rx: SpscRx<RingAudioBlock>,
    free_pool: Vec<RingAudioBlock>,
    cmd_tx: SpscTx<RingWorkerCmd>,
    max_block_frames: usize,
    blocks_submitted: Arc<AtomicU64>,
    blocks_completed: Arc<AtomicU64>,
    underruns: Arc<AtomicU64>,
    overruns: Arc<AtomicU64>,
    crashed: Arc<AtomicBool>,
    stop_flag: Arc<AtomicBool>,
    pump_thread: Option<JoinHandle<()>>,
}

impl LockFreePluginRingStream {
    /// Spawn a background worker pump driving `transport` behind lock-free SPSC rings.
    pub fn start(
        mut transport: Box<dyn Vst3BridgeTransport>,
        ring_slots: usize,
        max_block_frames: usize,
    ) -> Self {
        let slots = ring_slots.max(4).next_power_of_two();
        let max_f = max_block_frames.max(16);
        let (in_tx, mut in_rx) = spsc_channel::<RingAudioBlock>(slots);
        let (mut out_tx, out_rx) = spsc_channel::<RingAudioBlock>(slots);
        let (cmd_tx, mut cmd_rx) = spsc_channel::<RingWorkerCmd>(64);

        let mut free_pool = Vec::with_capacity(slots);
        for _ in 0..slots {
            free_pool.push(RingAudioBlock {
                frames: 0,
                left: vec![0.0; max_f],
                right: vec![0.0; max_f],
            });
        }

        let blocks_submitted = Arc::new(AtomicU64::new(0));
        let blocks_completed = Arc::new(AtomicU64::new(0));
        let underruns = Arc::new(AtomicU64::new(0));
        let overruns = Arc::new(AtomicU64::new(0));
        let crashed = Arc::new(AtomicBool::new(false));
        let stop_flag = Arc::new(AtomicBool::new(false));

        let completed_bg = Arc::clone(&blocks_completed);
        let crashed_bg = Arc::clone(&crashed);
        let stop_bg = Arc::clone(&stop_flag);

        let pump_thread = std::thread::Builder::new()
            .name("combine-plugin-ring-pump".to_string())
            .spawn(move || {
                while !stop_bg.load(Ordering::Acquire) {
                    let mut did_work = false;
                    while let Some(cmd) = cmd_rx.pop() {
                        did_work = true;
                        match cmd {
                            RingWorkerCmd::SetParam(id, val) => {
                                if transport.send_param(id, val).is_err() {
                                    crashed_bg.store(true, Ordering::Release);
                                }
                            }
                            RingWorkerCmd::Reset => {
                                if transport.send_reset().is_err() {
                                    crashed_bg.store(true, Ordering::Release);
                                }
                            }
                            RingWorkerCmd::Shutdown => {
                                stop_bg.store(true, Ordering::Release);
                                return;
                            }
                        }
                    }
                    while let Some(mut blk) = in_rx.pop() {
                        did_work = true;
                        let n = blk.frames.min(blk.left.len()).min(blk.right.len());
                        if !crashed_bg.load(Ordering::Acquire)
                            && transport
                                .process_audio(&mut blk.left[..n], &mut blk.right[..n])
                                .is_err()
                        {
                            crashed_bg.store(true, Ordering::Release);
                        }
                        if out_tx.push(blk).is_ok() {
                            completed_bg.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                    if !did_work {
                        std::thread::sleep(Duration::from_micros(150));
                    }
                }
            })
            .ok();

        Self {
            in_tx,
            out_rx,
            free_pool,
            cmd_tx,
            max_block_frames: max_f,
            blocks_submitted,
            blocks_completed,
            underruns,
            overruns,
            crashed,
            stop_flag,
            pump_thread,
        }
    }

    /// Queue a parameter update to the worker pump without blocking.
    pub fn queue_parameter(&mut self, id: ParameterId, value: ParameterValue) -> bool {
        self.cmd_tx.push(RingWorkerCmd::SetParam(id, value)).is_ok()
    }

    /// Queue a plugin reset without blocking.
    pub fn queue_reset(&mut self) -> bool {
        self.cmd_tx.push(RingWorkerCmd::Reset).is_ok()
    }

    /// Submit `left`/`right` into the worker ring and pull the next processed block if ready;
    /// returns `true` when processed worker audio was written, `false` on priming/underrun/crash
    /// bypass (leaving `left`/`right` unmodified).
    pub fn process_rt_block(&mut self, left: &mut [f32], right: &mut [f32]) -> bool {
        let n = left.len().min(right.len()).min(self.max_block_frames);
        if n == 0 || self.crashed.load(Ordering::Acquire) {
            return false;
        }
        if let Some(mut blk) = self.free_pool.pop() {
            blk.frames = n;
            blk.left[..n].copy_from_slice(&left[..n]);
            blk.right[..n].copy_from_slice(&right[..n]);
            match self.in_tx.push(blk) {
                Ok(()) => {
                    self.blocks_submitted.fetch_add(1, Ordering::Relaxed);
                }
                Err(returned) => {
                    self.free_pool.push(returned);
                    self.overruns.fetch_add(1, Ordering::Relaxed);
                }
            }
        } else {
            self.overruns.fetch_add(1, Ordering::Relaxed);
        }

        if let Some(out_blk) = self.out_rx.pop() {
            let copy_n = n.min(out_blk.frames);
            left[..copy_n].copy_from_slice(&out_blk.left[..copy_n]);
            right[..copy_n].copy_from_slice(&out_blk.right[..copy_n]);
            self.free_pool.push(out_blk);
            true
        } else {
            self.underruns.fetch_add(1, Ordering::Relaxed);
            false
        }
    }

    /// Pop an already-completed block without submitting a new input block.
    pub fn try_pop_processed(&mut self, left: &mut [f32], right: &mut [f32]) -> Option<usize> {
        let out_blk = self.out_rx.pop()?;
        let n = left.len().min(right.len()).min(out_blk.frames);
        left[..n].copy_from_slice(&out_blk.left[..n]);
        right[..n].copy_from_slice(&out_blk.right[..n]);
        self.free_pool.push(out_blk);
        Some(n)
    }

    pub fn metrics(&self) -> RingStreamMetrics {
        RingStreamMetrics {
            blocks_submitted: self.blocks_submitted.load(Ordering::Relaxed),
            blocks_completed: self.blocks_completed.load(Ordering::Relaxed),
            underruns: self.underruns.load(Ordering::Relaxed),
            overruns: self.overruns.load(Ordering::Relaxed),
            crashed: self.crashed.load(Ordering::Acquire),
        }
    }
}

impl Drop for LockFreePluginRingStream {
    fn drop(&mut self) {
        self.stop_flag.store(true, Ordering::Release);
        let _ = self.cmd_tx.push(RingWorkerCmd::Shutdown);
        if let Some(handle) = self.pump_thread.take() {
            let _ = handle.join();
        }
    }
}

// -----------------------------------------------------------------------------
// Crash-Isolated Worker Process IPC Bridge & Worker Server
// -----------------------------------------------------------------------------

/// Environment variables configuring the optional Win32 shared-memory audio ring.
pub const ENV_PLUGIN_SHM_RATE: &str = "COMBINE_PLUGIN_SHM_RATE";

/// Environment variable opting an isolated worker (without a `plugin_path`) into a synthetic
/// test gain block (`ClapGainBlock`) for IPC/SHM transport tests.
pub const ENV_PLUGIN_ALLOW_SYNTHETIC_BLOCK: &str = "COMBINE_PLUGIN_ALLOW_SYNTHETIC_BLOCK";

const VST3_UNSUPPORTED_DSP_MSG: &str =
    "Real VST3 DSP hosting requires native IAudioProcessor adapter — use CLAP or native DECKS FX";
const WORKER_INIT_ERR_PREFIX: &[u8] = b"ERR:";

fn encode_worker_init_error(err: PluginBoundaryError, message: &str) -> Vec<u8> {
    let tag = match err {
        PluginBoundaryError::NotFound => "NotFound",
        PluginBoundaryError::UnsupportedFormat => "UnsupportedFormat",
        PluginBoundaryError::OutOfProcessCrashed => "OutOfProcessCrashed",
        PluginBoundaryError::InvalidParameter => "InvalidParameter",
        PluginBoundaryError::LoadFailed => "LoadFailed",
        PluginBoundaryError::GuiUnavailable => "GuiUnavailable",
        PluginBoundaryError::InvalidBounds => "InvalidBounds",
    };
    let mut out = Vec::with_capacity(WORKER_INIT_ERR_PREFIX.len() + tag.len() + 1 + message.len());
    out.extend_from_slice(WORKER_INIT_ERR_PREFIX);
    out.extend_from_slice(tag.as_bytes());
    out.push(b':');
    out.extend_from_slice(message.as_bytes());
    out
}

fn decode_worker_init_error(payload: &[u8]) -> Option<(PluginBoundaryError, String)> {
    let rest = payload.strip_prefix(WORKER_INIT_ERR_PREFIX)?;
    let text = std::str::from_utf8(rest).ok()?;
    let (tag, msg) = match text.split_once(':') {
        Some((t, m)) => (t, m.to_string()),
        None => (text, String::new()),
    };
    let err = match tag {
        "NotFound" => PluginBoundaryError::NotFound,
        "UnsupportedFormat" => PluginBoundaryError::UnsupportedFormat,
        "OutOfProcessCrashed" => PluginBoundaryError::OutOfProcessCrashed,
        "InvalidParameter" => PluginBoundaryError::InvalidParameter,
        "LoadFailed" => PluginBoundaryError::LoadFailed,
        "GuiUnavailable" => PluginBoundaryError::GuiUnavailable,
        "InvalidBounds" => PluginBoundaryError::InvalidBounds,
        _ => return None,
    };
    Some((err, msg))
}

struct WorkerIpcStream {
    reader: BufReader<TcpStream>,
    writer: TcpStream,
    alive: bool,
}

impl WorkerIpcStream {
    fn new(reader: BufReader<TcpStream>, writer: TcpStream) -> Self {
        Self {
            reader,
            writer,
            alive: true,
        }
    }

    fn send_init_with_path(
        &mut self,
        descriptor: PluginDescriptor,
        sample_rate: u32,
        max_block_frames: u32,
        plugin_path: Option<&str>,
    ) -> Result<(), (PluginBoundaryError, Option<String>)> {
        if Vst3IpcCodec::write_frame(
            &mut self.writer,
            Vst3IpcOp::Init,
            &Vst3IpcCodec::encode_init_payload(
                descriptor,
                sample_rate,
                max_block_frames,
                plugin_path,
            ),
        )
        .is_err()
        {
            self.alive = false;
            return Err((PluginBoundaryError::OutOfProcessCrashed, None));
        }
        match Vst3IpcCodec::read_frame(&mut self.reader) {
            Ok((Vst3IpcOp::Ack, _)) => Ok(()),
            Ok((Vst3IpcOp::ProbeReply, payload)) => {
                if let Some((err, msg)) = decode_worker_init_error(&payload) {
                    Err((err, Some(msg)))
                } else {
                    self.alive = false;
                    Err((PluginBoundaryError::OutOfProcessCrashed, None))
                }
            }
            _ => {
                self.alive = false;
                Err((PluginBoundaryError::OutOfProcessCrashed, None))
            }
        }
    }

    fn send_param(
        &mut self,
        id: ParameterId,
        value: ParameterValue,
    ) -> Result<(), PluginBoundaryError> {
        let mut payload = [0u8; 8];
        payload[0..4].copy_from_slice(&id.0.to_le_bytes());
        payload[4..8].copy_from_slice(&value.0.to_le_bytes());
        if Vst3IpcCodec::write_frame(&mut self.writer, Vst3IpcOp::SetParam, &payload).is_err() {
            self.alive = false;
            return Err(PluginBoundaryError::OutOfProcessCrashed);
        }
        match Vst3IpcCodec::read_frame(&mut self.reader) {
            Ok((Vst3IpcOp::Ack, _)) => Ok(()),
            _ => {
                self.alive = false;
                Err(PluginBoundaryError::OutOfProcessCrashed)
            }
        }
    }

    fn process_audio(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
    ) -> Result<(), PluginBoundaryError> {
        let payload = Vst3IpcCodec::encode_audio_block(left, right);
        if Vst3IpcCodec::write_frame(&mut self.writer, Vst3IpcOp::ProcessBlock, &payload).is_err() {
            self.alive = false;
            return Err(PluginBoundaryError::OutOfProcessCrashed);
        }
        match Vst3IpcCodec::read_frame(&mut self.reader) {
            Ok((Vst3IpcOp::AudioReply, reply)) => {
                Vst3IpcCodec::decode_audio_block(&reply, left, right)?;
                Ok(())
            }
            _ => {
                self.alive = false;
                Err(PluginBoundaryError::OutOfProcessCrashed)
            }
        }
    }

    fn send_reset(&mut self) -> Result<(), PluginBoundaryError> {
        if Vst3IpcCodec::write_frame(&mut self.writer, Vst3IpcOp::Reset, &[]).is_err() {
            self.alive = false;
            return Err(PluginBoundaryError::OutOfProcessCrashed);
        }
        match Vst3IpcCodec::read_frame(&mut self.reader) {
            Ok((Vst3IpcOp::Ack, _)) => Ok(()),
            _ => {
                self.alive = false;
                Err(PluginBoundaryError::OutOfProcessCrashed)
            }
        }
    }

    fn send_shutdown(&mut self) -> Result<(), PluginBoundaryError> {
        if !self.alive {
            return Ok(());
        }
        let _ = Vst3IpcCodec::write_frame(&mut self.writer, Vst3IpcOp::Shutdown, &[]);
        self.alive = false;
        Ok(())
    }

    fn is_alive(&self) -> bool {
        self.alive
    }
}

/// Launch specification for spawning an out-of-process VST3/CLAP plugin worker.
#[derive(Debug, Clone)]
pub struct WorkerLaunchSpec {
    pub executable: PathBuf,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    pub plugin_path: Option<PathBuf>,
    pub shm_audio_config: Option<ShmAudioRingConfig>,
}

impl WorkerLaunchSpec {
    pub fn new(executable: impl Into<PathBuf>) -> Self {
        Self {
            executable: executable.into(),
            args: Vec::new(),
            env: Vec::new(),
            plugin_path: None,
            shm_audio_config: None,
        }
    }

    pub fn with_args<I, S>(mut self, args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.args = args.into_iter().map(Into::into).collect();
        self
    }

    pub fn with_env(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.env.push((key.into(), value.into()));
        self
    }

    pub fn with_plugin_path(mut self, path: impl Into<PathBuf>) -> Self {
        self.plugin_path = Some(path.into());
        self
    }

    /// Enable lock-free shared-memory ring buffer audio exchange between host and worker.
    pub fn with_shm_audio_ring(
        mut self,
        slot_count: usize,
        max_block_frames: usize,
        sample_rate: u32,
    ) -> Self {
        self.shm_audio_config = Some(ShmAudioRingConfig::new(
            slot_count,
            max_block_frames,
            sample_rate,
        ));
        self
    }

    /// Explicitly opt an in-worker synthetic gain block (`ClapGainBlock`) into IPC/SHM transport
    /// tests when no `plugin_path` is provided.
    ///
    /// Never enables fallback for real `.vst3`/`.clap` paths (`with_plugin_path`).
    pub fn with_synthetic_test_block(mut self, allow: bool) -> Self {
        self.env
            .retain(|(k, _)| k != ENV_PLUGIN_ALLOW_SYNTHETIC_BLOCK);
        if allow {
            self.env
                .push((ENV_PLUGIN_ALLOW_SYNTHETIC_BLOCK.to_string(), "1".to_string()));
        }
        self
    }
}

/// Environment variable carrying the loopback IPC socket address for an isolated plugin worker.
pub const ENV_PLUGIN_WORKER_ADDR: &str = "COMBINE_PLUGIN_WORKER_ADDR";

/// Crash-isolated OS subprocess bridge speaking [`Vst3IpcCodec`] over a dedicated loopback
/// socket (`COMBINE_PLUGIN_WORKER_ADDR`), with optional Win32 shared-memory lock-free audio
/// ring buffer streaming (`ENV_PLUGIN_SHM_NAME`), isolating untrusted plugin DLLs from the engine process.
///
/// Implements [`Vst3BridgeTransport`] so it mounts directly into [`OutOfProcessVst3Plugin`] /
/// [`OutOfProcessPlugin`], [`PluginHost`], and [`DeckInsertBank`].
pub struct SubprocessPluginBridge {
    spec: WorkerLaunchSpec,
    child: Option<Child>,
    stream: Option<WorkerIpcStream>,
    shm_ring: Option<SharedAudioRing>,
    shm_seq: u64,
    pub shm_blocks_exchanged: u64,
    pub shm_frames_exchanged: u64,
    pub spawn_count: u32,
    crash_flag: Arc<AtomicBool>,
    last_init_error: Option<String>,
}

impl SubprocessPluginBridge {
    pub fn spawn(spec: WorkerLaunchSpec) -> Result<Self, PluginBoundaryError> {
        let mut bridge = Self {
            spec,
            child: None,
            stream: None,
            shm_ring: None,
            shm_seq: 0,
            shm_blocks_exchanged: 0,
            shm_frames_exchanged: 0,
            spawn_count: 0,
            crash_flag: Arc::new(AtomicBool::new(false)),
            last_init_error: None,
        };
        bridge.spawn_child()?;
        Ok(bridge)
    }

    pub fn last_init_error(&self) -> Option<&str> {
        self.last_init_error.as_deref()
    }

    pub fn crash_handle(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.crash_flag)
    }

    pub fn has_shm_ring(&self) -> bool {
        self.shm_ring.is_some()
    }

    /// Push a parameter update directly into the lock-free SHM parameter ring when SHM is active.
    pub fn try_push_param_shm(&mut self, id: ParameterId, value: ParameterValue) -> bool {
        if let Some(ref mut ring) = self.shm_ring {
            ring.try_push_param(id, value)
        } else {
            false
        }
    }

    fn spawn_child(&mut self) -> Result<(), PluginBoundaryError> {
        self.kill_child();
        let listener =
            TcpListener::bind("127.0.0.1:0").map_err(|_| PluginBoundaryError::LoadFailed)?;
        let addr = listener
            .local_addr()
            .map_err(|_| PluginBoundaryError::LoadFailed)?;
        let _ = listener.set_nonblocking(true);

        let mut shm_ring: Option<SharedAudioRing> = None;
        let mut shm_env_name: Option<String> = None;
        #[cfg(windows)]
        if let Some(cfg) = self.spec.shm_audio_config {
            let seq = SHM_AUDIO_SEQ.fetch_add(1, Ordering::Relaxed);
            let name = format!("Local\\combine-plugin-audio-{}-{}", std::process::id(), seq);
            shm_ring = Some(SharedAudioRing::create_win32(&name, cfg)?);
            shm_env_name = Some(name);
        }

        let mut cmd = Command::new(&self.spec.executable);
        cmd.args(&self.spec.args)
            .env(ENV_PLUGIN_WORKER_ADDR, addr.to_string())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        if let (Some(cfg), Some(name)) = (self.spec.shm_audio_config, shm_env_name) {
            cmd.env(ENV_PLUGIN_SHM_NAME, name)
                .env(ENV_PLUGIN_SHM_SLOTS, cfg.slot_count.to_string())
                .env(ENV_PLUGIN_SHM_FRAMES, cfg.max_block_frames.to_string())
                .env(ENV_PLUGIN_SHM_RATE, cfg.sample_rate.to_string());
        }
        for (k, v) in &self.spec.env {
            cmd.env(k, v);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }

        let mut child = cmd.spawn().map_err(|_| PluginBoundaryError::LoadFailed)?;
        let deadline = std::time::Instant::now() + Duration::from_secs(15);
        let socket = loop {
            match listener.accept() {
                Ok((sock, _)) => break sock,
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    if let Ok(Some(_)) = child.try_wait() {
                        return Err(PluginBoundaryError::LoadFailed);
                    }
                    if std::time::Instant::now() >= deadline {
                        let _ = child.kill();
                        let _ = child.wait();
                        return Err(PluginBoundaryError::LoadFailed);
                    }
                    std::thread::sleep(Duration::from_millis(5));
                }
                Err(_) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(PluginBoundaryError::LoadFailed);
                }
            }
        };
        let _ = socket.set_nonblocking(false);
        let _ = socket.set_read_timeout(Some(Duration::from_secs(5)));
        let _ = socket.set_nodelay(true);
        let writer = socket
            .try_clone()
            .map_err(|_| PluginBoundaryError::LoadFailed)?;

        self.child = Some(child);
        self.stream = Some(WorkerIpcStream::new(BufReader::new(socket), writer));
        self.shm_ring = shm_ring;
        self.crash_flag.store(false, Ordering::Relaxed);
        self.last_init_error = None;
        self.spawn_count = self.spawn_count.saturating_add(1);
        Ok(())
    }

    fn kill_child(&mut self) {
        self.stream = None;
        self.shm_ring = None;
        if let Some(mut c) = self.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }

    pub fn child_pid(&self) -> Option<u32> {
        self.child.as_ref().map(Child::id)
    }

    /// Force-terminate the child worker process (useful for testing crash isolation & recovery).
    pub fn terminate_worker(&mut self) {
        self.kill_child();
    }

    /// Forward a normalized parameter update to the worker over `Vst3IpcOp::SetParam`.
    pub fn set_parameter(
        &mut self,
        id: ParameterId,
        value: ParameterValue,
    ) -> Result<(), PluginBoundaryError> {
        self.send_param(id, value)
    }
}

impl Drop for SubprocessPluginBridge {
    fn drop(&mut self) {
        let graceful = !self.crash_flag.load(Ordering::Relaxed)
            && self
                .stream
                .as_mut()
                .is_some_and(|s| s.is_alive() && s.send_shutdown().is_ok());
        self.stream = None;
        if graceful && let Some(mut c) = self.child.take() {
            let deadline = std::time::Instant::now() + Duration::from_millis(500);
            loop {
                match c.try_wait() {
                    Ok(Some(_)) => return,
                    Ok(None) if std::time::Instant::now() < deadline => {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    _ => {
                        let _ = c.kill();
                        let _ = c.wait();
                        return;
                    }
                }
            }
        }
        self.kill_child();
    }
}

impl Vst3BridgeTransport for SubprocessPluginBridge {
    fn send_init(
        &mut self,
        descriptor: PluginDescriptor,
        sample_rate: u32,
        max_block_frames: u32,
    ) -> Result<(), PluginBoundaryError> {
        if self.crash_flag.load(Ordering::Relaxed) {
            self.kill_child();
            return Err(PluginBoundaryError::OutOfProcessCrashed);
        }
        let Some(ref mut stream) = self.stream else {
            return Err(PluginBoundaryError::OutOfProcessCrashed);
        };
        match stream.send_init_with_path(
            descriptor,
            sample_rate,
            max_block_frames,
            self.spec.plugin_path.as_deref().and_then(|p| p.to_str()),
        ) {
            Ok(()) => {
                self.last_init_error = None;
                Ok(())
            }
            Err((err, msg)) => {
                self.last_init_error = msg;
                Err(err)
            }
        }
    }

    fn send_param(
        &mut self,
        id: ParameterId,
        value: ParameterValue,
    ) -> Result<(), PluginBoundaryError> {
        if self.crash_flag.load(Ordering::Relaxed) {
            self.kill_child();
            return Err(PluginBoundaryError::OutOfProcessCrashed);
        }
        let Some(ref mut stream) = self.stream else {
            return Err(PluginBoundaryError::OutOfProcessCrashed);
        };
        stream.send_param(id, value)
    }

    fn process_audio(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
    ) -> Result<(), PluginBoundaryError> {
        if self.crash_flag.load(Ordering::Relaxed) {
            self.kill_child();
            return Err(PluginBoundaryError::OutOfProcessCrashed);
        }
        if self.shm_ring.is_some() {
            let total = left.len().min(right.len());
            if total == 0 {
                return Ok(());
            }
            let max_chunk = self
                .shm_ring
                .as_ref()
                .map(|r| r.config().max_block_frames)
                .unwrap_or(1024);
            let mut offset = 0usize;
            while offset < total {
                let n = (total - offset).min(max_chunk);
                self.shm_seq = self.shm_seq.wrapping_add(1);
                let target_seq = self.shm_seq;
                let deadline = std::time::Instant::now() + Duration::from_secs(5);
                // Push C2W frame into shared-memory lock-free ring.
                loop {
                    let pushed = self
                        .shm_ring
                        .as_mut()
                        .is_some_and(|r| {
                            r.try_push_c2w(
                                target_seq,
                                &left[offset..offset + n],
                                &right[offset..offset + n],
                                0,
                            )
                        });
                    if pushed {
                        break;
                    }
                    if let Some(ref mut c) = self.child
                        && let Ok(Some(_)) = c.try_wait()
                    {
                        self.crash_flag.store(true, Ordering::Relaxed);
                        self.kill_child();
                        return Err(PluginBoundaryError::OutOfProcessCrashed);
                    }
                    if std::time::Instant::now() >= deadline {
                        self.crash_flag.store(true, Ordering::Relaxed);
                        self.kill_child();
                        return Err(PluginBoundaryError::OutOfProcessCrashed);
                    }
                    std::thread::yield_now();
                }
                // Wait for matching W2C response on shared-memory lock-free ring.
                let mut spins = 0u32;
                loop {
                    let popped = self.shm_ring.as_mut().and_then(|r| {
                        r.try_pop_w2c(
                            &mut left[offset..offset + n],
                            &mut right[offset..offset + n],
                        )
                    });
                    if let Some((seq, _got_frames, _flags)) = popped {
                        if seq == target_seq {
                            break;
                        }
                        continue;
                    }
                    if let Some(ref mut c) = self.child
                        && let Ok(Some(_)) = c.try_wait()
                    {
                        self.crash_flag.store(true, Ordering::Relaxed);
                        self.kill_child();
                        return Err(PluginBoundaryError::OutOfProcessCrashed);
                    }
                    if std::time::Instant::now() >= deadline {
                        self.crash_flag.store(true, Ordering::Relaxed);
                        self.kill_child();
                        return Err(PluginBoundaryError::OutOfProcessCrashed);
                    }
                    spins += 1;
                    if spins < 128 {
                        std::hint::spin_loop();
                    } else if spins < 512 {
                        std::thread::yield_now();
                    } else {
                        std::thread::sleep(Duration::from_micros(50));
                    }
                }
                self.shm_blocks_exchanged = self.shm_blocks_exchanged.saturating_add(1);
                self.shm_frames_exchanged = self.shm_frames_exchanged.saturating_add(n as u64);
                offset += n;
            }
            return Ok(());
        }
        let Some(ref mut stream) = self.stream else {
            return Err(PluginBoundaryError::OutOfProcessCrashed);
        };
        stream.process_audio(left, right)
    }

    fn send_reset(&mut self) -> Result<(), PluginBoundaryError> {
        if self.crash_flag.load(Ordering::Relaxed) {
            self.kill_child();
            return Err(PluginBoundaryError::OutOfProcessCrashed);
        }
        let Some(ref mut stream) = self.stream else {
            return Err(PluginBoundaryError::OutOfProcessCrashed);
        };
        stream.send_reset()
    }

    fn is_alive(&self) -> bool {
        !self.crash_flag.load(Ordering::Relaxed)
            && self.stream.as_ref().is_some_and(WorkerIpcStream::is_alive)
            && self.child.is_some()
    }

    fn restart(&mut self) -> Result<(), PluginBoundaryError> {
        self.spawn_child()
    }
}

enum ShmWorkerCmd {
    SetBlock(Box<dyn PluginBlock>, mpsc::SyncSender<()>),
    DropBlock(mpsc::SyncSender<()>),
    SetParam(ParameterId, ParameterValue, mpsc::SyncSender<()>),
    Reset(mpsc::SyncSender<()>),
    Shutdown(mpsc::SyncSender<()>),
}

struct ShmWorkerThread {
    cmd_tx: mpsc::Sender<ShmWorkerCmd>,
    processed_blocks: Arc<AtomicU64>,
    join_handle: Option<JoinHandle<()>>,
}

impl ShmWorkerThread {
    fn spawn(mut ring: SharedAudioRing) -> Self {
        let (cmd_tx, cmd_rx) = mpsc::channel::<ShmWorkerCmd>();
        let processed_blocks = Arc::new(AtomicU64::new(0));
        let processed_bg = Arc::clone(&processed_blocks);
        let max_f = ring.config().max_block_frames.max(16);

        let join_handle = std::thread::Builder::new()
            .name("combine-plugin-shm-worker".to_string())
            .spawn(move || {
                let mut block: Option<Box<dyn PluginBlock>> = None;
                let mut scratch_l = vec![0.0f32; max_f];
                let mut scratch_r = vec![0.0f32; max_f];
                let mut idle_spins = 0u32;

                loop {
                    let mut did_work = false;
                    while let Ok(cmd) = cmd_rx.try_recv() {
                        did_work = true;
                        match cmd {
                            ShmWorkerCmd::SetBlock(new_blk, ack) => {
                                block = Some(new_blk);
                                let _ = ack.send(());
                            }
                            ShmWorkerCmd::DropBlock(ack) => {
                                drop(block.take());
                                let _ = ack.send(());
                            }
                            ShmWorkerCmd::SetParam(id, val, ack) => {
                                if let Some(ref mut blk) = block {
                                    let _ = blk.set_parameter(id, val);
                                }
                                let _ = ack.send(());
                            }
                            ShmWorkerCmd::Reset(ack) => {
                                if let Some(ref mut blk) = block {
                                    blk.reset();
                                }
                                let _ = ack.send(());
                            }
                            ShmWorkerCmd::Shutdown(ack) => {
                                drop(block.take());
                                ring.set_worker_alive(false);
                                let _ = ack.send(());
                                return;
                            }
                        }
                    }

                    while let Some((pid, val)) = ring.try_pop_param() {
                        did_work = true;
                        if let Some(ref mut blk) = block {
                            let _ = blk.set_parameter(pid, val);
                        }
                    }

                    while let Some((seq, frames, flags)) =
                        ring.try_pop_c2w(&mut scratch_l, &mut scratch_r)
                    {
                        did_work = true;
                        if let Some(ref mut blk) = block {
                            blk.process_block(&mut scratch_l[..frames], &mut scratch_r[..frames]);
                        }
                        while !ring.try_push_w2c(
                            seq,
                            &scratch_l[..frames],
                            &scratch_r[..frames],
                            flags,
                        ) {
                            std::thread::yield_now();
                        }
                        processed_bg.fetch_add(1, Ordering::Relaxed);
                    }

                    if did_work {
                        idle_spins = 0;
                    } else {
                        idle_spins = idle_spins.saturating_add(1);
                        if idle_spins < 64 {
                            std::hint::spin_loop();
                        } else if idle_spins < 256 {
                            std::thread::yield_now();
                        } else {
                            std::thread::sleep(Duration::from_micros(100));
                        }
                    }
                }
            })
            .ok();

        Self {
            cmd_tx,
            processed_blocks,
            join_handle,
        }
    }

    fn shutdown(&mut self) {
        let (ack_tx, ack_rx) = mpsc::sync_channel(1);
        if self.cmd_tx.send(ShmWorkerCmd::Shutdown(ack_tx)).is_ok() {
            let _ = ack_rx.recv_timeout(Duration::from_secs(2));
        }
        if let Some(h) = self.join_handle.take() {
            let _ = h.join();
        }
    }
}

impl Drop for ShmWorkerThread {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// Worker-side server loop speaking [`Vst3IpcCodec`] frames inside an isolated process.
///
/// If an `Init` payload supplies a native `.vst3` / `.clap` path on disk, the worker loads it
/// via [`LoadedPluginLibrary`] inside the worker boundary so third-party DLL faults never crash
/// the audio engine.
pub fn serve_plugin_worker<R: Read, W: Write>(reader: R, writer: W) -> io::Result<u64> {
    serve_plugin_worker_with_shm(reader, writer, None)
}

fn resolve_worker_init_block(
    id: PluginId,
    format: PluginFormat,
    sample_rate: u32,
    max_frames: u32,
    path_opt: Option<&str>,
    allow_synthetic: bool,
) -> Result<Box<dyn PluginBlock>, (PluginBoundaryError, String)> {
    if let Some(p) = path_opt {
        let path = Path::new(p);
        if !path.is_file() {
            if format == PluginFormat::Vst3Adapter && path.is_dir() {
                return Err((
                    PluginBoundaryError::UnsupportedFormat,
                    VST3_UNSUPPORTED_DSP_MSG.to_string(),
                ));
            }
            return Err((
                PluginBoundaryError::NotFound,
                format!("Plugin binary not found: {}", path.display()),
            ));
        }

        let lib = LoadedPluginLibrary::open(path).map_err(|err| {
            (
                err,
                format!("Failed to load plugin library {}: {err:?}", path.display()),
            )
        })?;
        match lib.instantiate_clap(id, format, sample_rate, max_frames) {
            Ok(native_clap) => Ok(Box::new(native_clap)),
            Err((mut lib_back, err)) => {
                let probe = lib_back.probe_abi(format).ok();
                drop(lib_back);
                let is_vst3_target = format == PluginFormat::Vst3Adapter
                    || probe
                        .as_ref()
                        .is_some_and(|pr| pr.has_vst3_factory && !pr.has_clap_entry)
                    || path
                        .extension()
                        .and_then(|e| e.to_str())
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("vst3"));
                if is_vst3_target {
                    Err((
                        PluginBoundaryError::UnsupportedFormat,
                        VST3_UNSUPPORTED_DSP_MSG.to_string(),
                    ))
                } else {
                    Err((
                        err,
                        format!(
                            "Failed to instantiate CLAP plugin {}: {err:?}",
                            path.display()
                        ),
                    ))
                }
            }
        }
    } else if format == PluginFormat::DevKit {
        Ok(Box::new(ClapGainBlock::new(id, "DevKitWorkerBlock")))
    } else if allow_synthetic {
        Ok(Box::new(ClapGainBlock::new(id, "SyntheticWorkerBlock")))
    } else if format == PluginFormat::Vst3Adapter {
        Err((
            PluginBoundaryError::UnsupportedFormat,
            VST3_UNSUPPORTED_DSP_MSG.to_string(),
        ))
    } else {
        Err((
            PluginBoundaryError::NotFound,
            "No plugin binary path supplied for CLAP worker".to_string(),
        ))
    }
}

/// Worker-side server loop with optional Win32 shared-memory audio ring [`SharedAudioRing`].
pub fn serve_plugin_worker_with_shm<R: Read, W: Write>(
    mut reader: R,
    mut writer: W,
    shm_ring: Option<SharedAudioRing>,
) -> io::Result<u64> {
    let allow_synthetic =
        std::env::var(ENV_PLUGIN_ALLOW_SYNTHETIC_BLOCK).as_deref() == Ok("1");
    let mut block: Option<Box<dyn PluginBlock>> = None;
    let mut initialized = false;
    let mut shm_worker = shm_ring.map(ShmWorkerThread::spawn);
    let mut scratch_l = Vec::<f32>::new();
    let mut scratch_r = Vec::<f32>::new();
    let mut processed_frames = 0u64;

    loop {
        let (op, payload) = match Vst3IpcCodec::read_frame(&mut reader) {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => break,
            Err(e) => return Err(e),
        };

        match op {
            Vst3IpcOp::Init => {
                let Some((id, format, sr, max_frames, path_opt)) =
                    Vst3IpcCodec::decode_init_payload(&payload)
                else {
                    break;
                };
                // Drop any previous plugin instance before opening a new one so CLAP teardown
                // (`stop_processing` -> `deactivate` -> `destroy` -> `deinit`) finishes first.
                if let Some(ref sw) = shm_worker {
                    let (tx, rx) = mpsc::sync_channel(1);
                    let _ = sw.cmd_tx.send(ShmWorkerCmd::DropBlock(tx));
                    let _ = rx.recv_timeout(Duration::from_secs(2));
                } else {
                    drop(block.take());
                }
                initialized = false;

                let max_n = (max_frames as usize).clamp(16, 16_384);
                scratch_l.resize(max_n, 0.0);
                scratch_r.resize(max_n, 0.0);

                match resolve_worker_init_block(
                    id,
                    format,
                    sr,
                    max_n as u32,
                    path_opt.as_deref(),
                    allow_synthetic,
                ) {
                    Ok(loaded_block) => {
                        if let Some(ref sw) = shm_worker {
                            let (tx, rx) = mpsc::sync_channel(1);
                            let _ = sw.cmd_tx.send(ShmWorkerCmd::SetBlock(loaded_block, tx));
                            let _ = rx.recv_timeout(Duration::from_secs(2));
                        } else {
                            block = Some(loaded_block);
                        }
                        initialized = true;
                        Vst3IpcCodec::write_frame(&mut writer, Vst3IpcOp::Ack, &[])?;
                    }
                    Err((err, msg)) => {
                        let err_payload = encode_worker_init_error(err, &msg);
                        Vst3IpcCodec::write_frame(
                            &mut writer,
                            Vst3IpcOp::ProbeReply,
                            &err_payload,
                        )?;
                    }
                }
            }
            Vst3IpcOp::SetParam => {
                if payload.len() < 8 {
                    break;
                }
                let pid = ParameterId(u32::from_le_bytes(payload[0..4].try_into().unwrap()));
                let val = ParameterValue(f32::from_le_bytes(payload[4..8].try_into().unwrap()));
                if let Some(ref sw) = shm_worker {
                    let (tx, rx) = mpsc::sync_channel(1);
                    let _ = sw.cmd_tx.send(ShmWorkerCmd::SetParam(pid, val, tx));
                    let _ = rx.recv_timeout(Duration::from_secs(2));
                } else if let Some(ref mut blk) = block {
                    let _ = blk.set_parameter(pid, val);
                }
                Vst3IpcCodec::write_frame(&mut writer, Vst3IpcOp::Ack, &[])?;
            }
            Vst3IpcOp::ProcessBlock => {
                if payload.len() < 4 {
                    break;
                }
                let frames = u32::from_le_bytes(payload[0..4].try_into().unwrap()) as usize;
                if scratch_l.len() < frames {
                    scratch_l.resize(frames, 0.0);
                    scratch_r.resize(frames, 0.0);
                }
                if Vst3IpcCodec::decode_audio_block(
                    &payload,
                    &mut scratch_l[..frames],
                    &mut scratch_r[..frames],
                )
                .is_err()
                {
                    break;
                }
                if !initialized {
                    let err_payload = encode_worker_init_error(
                        PluginBoundaryError::LoadFailed,
                        "Plugin worker has no active initialized plugin block",
                    );
                    Vst3IpcCodec::write_frame(&mut writer, Vst3IpcOp::ProbeReply, &err_payload)?;
                    continue;
                }
                if let Some(ref mut blk) = block {
                    blk.process_block(&mut scratch_l[..frames], &mut scratch_r[..frames]);
                }
                let reply =
                    Vst3IpcCodec::encode_audio_block(&scratch_l[..frames], &scratch_r[..frames]);
                Vst3IpcCodec::write_frame(&mut writer, Vst3IpcOp::AudioReply, &reply)?;
                processed_frames = processed_frames.saturating_add(1);
            }
            Vst3IpcOp::Reset => {
                if let Some(ref sw) = shm_worker {
                    let (tx, rx) = mpsc::sync_channel(1);
                    let _ = sw.cmd_tx.send(ShmWorkerCmd::Reset(tx));
                    let _ = rx.recv_timeout(Duration::from_secs(2));
                } else if let Some(ref mut blk) = block {
                    blk.reset();
                }
                Vst3IpcCodec::write_frame(&mut writer, Vst3IpcOp::Ack, &[])?;
            }
            Vst3IpcOp::Probe => {
                Vst3IpcCodec::write_frame(&mut writer, Vst3IpcOp::ProbeReply, b"ok")?;
            }
            Vst3IpcOp::Shutdown => {
                if let Some(ref mut sw) = shm_worker {
                    sw.shutdown();
                    processed_frames = processed_frames.saturating_add(sw.processed_blocks.load(Ordering::Relaxed));
                }
                Vst3IpcCodec::write_frame(&mut writer, Vst3IpcOp::Ack, &[])?;
                break;
            }
            Vst3IpcOp::AudioReply | Vst3IpcOp::Ack | Vst3IpcOp::ProbeReply => {}
        }
    }

    if let Some(ref mut sw) = shm_worker {
        sw.shutdown();
        processed_frames = processed_frames.max(sw.processed_blocks.load(Ordering::Relaxed));
    }
    Ok(processed_frames)
}

fn open_worker_shm_from_env() -> Option<SharedAudioRing> {
    #[cfg(windows)]
    {
        let name = std::env::var(ENV_PLUGIN_SHM_NAME).ok()?;
        if name.trim().is_empty() {
            return None;
        }
        let slots = std::env::var(ENV_PLUGIN_SHM_SLOTS)
            .ok()
            .and_then(|s| s.parse::<usize>().ok())
            .unwrap_or(8);
        let frames = std::env::var(ENV_PLUGIN_SHM_FRAMES)
            .ok()
            .and_then(|s| s.parse::<usize>().ok())
            .unwrap_or(1024);
        let sr = std::env::var(ENV_PLUGIN_SHM_RATE)
            .ok()
            .and_then(|s| s.parse::<u32>().ok())
            .unwrap_or(48_000);
        SharedAudioRing::open_win32(name.trim(), ShmAudioRingConfig::new(slots, frames, sr)).ok()
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// Serve [`serve_plugin_worker`] inside a worker process: connects to
/// `COMBINE_PLUGIN_WORKER_ADDR` (and opens `COMBINE_PLUGIN_SHM_NAME` if configured)
/// when set, otherwise falls back to `stdin` / `stdout`.
pub fn run_plugin_worker_stdio() -> io::Result<u64> {
    let shm = open_worker_shm_from_env();
    if let Ok(addr) = std::env::var(ENV_PLUGIN_WORKER_ADDR)
        && !addr.trim().is_empty()
    {
        let sock = TcpStream::connect(addr.trim())?;
        let _ = sock.set_nodelay(true);
        let writer = sock.try_clone()?;
        return serve_plugin_worker_with_shm(BufReader::new(sock), writer, shm);
    }
    let stdin = io::stdin();
    let stdout = io::stdout();
    serve_plugin_worker_with_shm(BufReader::new(stdin.lock()), stdout.lock(), shm)
}

/// Mount an out-of-process plugin worker into a [`PluginHost`] / [`DeckInsertBank`] slot
/// and mirror its descriptor onto [`DeckDsp`] insert metadata + return a lock-free [`ParamUpdateTx`]
/// when using a detached channel.
pub fn mount_worker_into_deck_insert(
    inserts: &mut DeckInsertBank,
    deck: usize,
    slot: usize,
    deck_dsp: &mut DeckDsp,
    plugin_id: PluginId,
    format: PluginFormat,
    name: impl Into<String>,
    latency_samples: u32,
    specs: Vec<ParameterSpec>,
    bridge: Box<dyn Vst3BridgeTransport>,
) -> Result<usize, PluginBoundaryError> {
    let plugin = OutOfProcessPlugin::with_format(
        plugin_id,
        format,
        name,
        latency_samples,
        specs,
        bridge,
        inserts.sample_rate,
        inserts.max_block_frames,
    )?;
    let host_slot = inserts.insert_deck_block(deck, Box::new(plugin))?;
    deck_dsp.set_insert_slot(
        slot,
        DeckInsertSlotRef {
            plugin_id: Some(plugin_id),
            format,
            bypassed: false,
            wet: 1.0,
            latency_samples,
        },
    );
    Ok(host_slot)
}

/// Helper to create a standalone [`PluginHost`] with an external [`ParamUpdateTx`] producer
/// pre-loaded with an out-of-process plugin.
pub fn create_isolated_host_with_param_tx(
    sample_rate: u32,
    max_block_frames: u32,
    plugin: OutOfProcessVst3Plugin,
) -> (PluginHost, ParamUpdateTx, usize) {
    let (mut host, tx) = PluginHost::with_param_tx(sample_rate, max_block_frames);
    let slot = host.insert_block(Box::new(plugin));
    (host, tx, slot)
}

#[cfg(test)]
mod tests {
    use super::*;
    use combine_engine::plugin_runtime::ParamUpdate;

    fn make_dummy_pe_x64(path: &Path) {
        // Minimal valid DOS + PE32+ (AMD64 = 0x8664) header for deterministic scanner tests.
        let mut buf = vec![0u8; 256];
        buf[0] = b'M';
        buf[1] = b'Z';
        buf[60..64].copy_from_slice(&0x80u32.to_le_bytes());
        buf[0x80..0x84].copy_from_slice(b"PE\0\0");
        buf[0x84..0x86].copy_from_slice(&0x8664u16.to_le_bytes());
        fs::write(path, buf).unwrap();
    }

    #[test]
    fn scanner_discovers_vst3_bundles_and_clap_binaries_with_pe_and_blacklist() {
        let root = std::env::temp_dir().join(format!("combine_scan_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let vst3_dir = root.join("VST3");
        let clap_dir = root.join("CLAP");
        let bundle_x64 = vst3_dir.join("AcmeEQ.vst3").join("Contents").join("x86_64-win");
        let bundle_res = vst3_dir.join("AcmeEQ.vst3").join("Contents").join("Resources");
        fs::create_dir_all(&bundle_x64).unwrap();
        fs::create_dir_all(&bundle_res).unwrap();
        fs::create_dir_all(&clap_dir).unwrap();

        make_dummy_pe_x64(&bundle_x64.join("AcmeEQ.vst3"));
        fs::write(
            bundle_res.join("moduleinfo.json"),
            r#"{"Name":"Acme EQ","Vendor":"Acme Audio","Version":"2.1.0"}"#,
        )
        .unwrap();

        make_dummy_pe_x64(&clap_dir.join("GoodSynth.clap"));
        make_dummy_pe_x64(&clap_dir.join("BadCrash.clap"));
        fs::write(clap_dir.join("NotAPe.clap"), b"not-a-pe").unwrap();

        let mut cfg = PluginScanConfig::custom_only(vec![vst3_dir], vec![clap_dir]);
        cfg.require_x64_pe = true;
        cfg.blacklist_names.insert("badcrash".into());

        let report = scan_plugin_directories(&cfg);
        assert_eq!(report.skipped_non_x64, 1);
        assert_eq!(report.skipped_blacklisted, 1);
        assert_eq!(report.plugins.len(), 3);

        let eq = report.plugins.iter().find(|p| p.name == "Acme EQ").unwrap();
        assert_eq!(eq.format, PluginFormat::Vst3Adapter);
        assert_eq!(eq.vendor, "Acme Audio");
        assert_eq!(eq.version, "2.1.0");
        assert_eq!(eq.pe_arch, Some(PeArch::X64));
        assert!(!eq.blacklisted);

        let good_clap = report.plugins.iter().find(|p| p.name == "GoodSynth").unwrap();
        assert_eq!(good_clap.format, PluginFormat::ClapAdapter);
        assert!(!good_clap.blacklisted);

        let mut reg = PluginRegistry::new();
        let registered = report.register_into(&mut reg);
        assert_eq!(registered, 2);
        assert_eq!(reg.list_by_format(PluginFormat::Vst3Adapter).len(), 1);
        assert_eq!(reg.list_by_format(PluginFormat::ClapAdapter).len(), 1);

        let _ = fs::remove_dir_all(&root);
    }

    #[cfg(windows)]
    #[test]
    fn dynamic_load_library_loads_windows_dll_and_probes_abi_safely() {
        // Verify real Win32 LoadLibraryW + GetProcAddress + FreeLibrary lifecycle on kernel32.dll.
        let sys_dir = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".to_string());
        let k32 = PathBuf::from(sys_dir).join("System32").join("kernel32.dll");
        let mut lib = LoadedPluginLibrary::open(&k32).expect("LoadLibraryW kernel32.dll");
        assert!(lib.symbol_address("GetCurrentProcessId").is_some());
        let probe = lib.probe_abi(PluginFormat::ClapAdapter).unwrap();
        assert!(!probe.has_clap_entry);
        assert!(!probe.has_vst3_factory);
        drop(lib);

        // Non-existent plugin DLL returns LoadFailed cleanly without panicking.
        let missing = PathBuf::from(r"C:\NonExistent\MissingPlugin.clap");
        assert!(matches!(
            LoadedPluginLibrary::open(&missing),
            Err(PluginBoundaryError::LoadFailed)
        ));
    }

    #[test]
    fn worker_child_entry() {
        // When invoked by subprocess_worker_isolates_crashes_and_recovers, act as isolated worker.
        if std::env::var("COMBINE_PLUGIN_WORKER_TEST").as_deref() == Ok("1") {
            let _ = run_plugin_worker_stdio();
        }
    }

    #[test]
    fn subprocess_worker_isolates_crashes_and_recovers_with_param_smoothing() {
        let exe = std::env::current_exe().expect("current_exe");
        let spec = WorkerLaunchSpec::new(exe)
            .with_args(["plugin_host::tests::worker_child_entry", "--nocapture"])
            .with_env("COMBINE_PLUGIN_WORKER_TEST", "1")
            .with_synthetic_test_block(true);

        let bridge = SubprocessPluginBridge::spawn(spec).expect("spawn isolated worker");
        assert!(bridge.is_alive());
        assert!(bridge.child_pid().is_some());
        let crash_handle = bridge.crash_handle();

        let plugin_id = PluginId(501);
        let plugin = OutOfProcessPlugin::with_format(
            plugin_id,
            PluginFormat::ClapAdapter,
            "IsolatedCLAP",
            32,
            vec![ParameterSpec::new(0, "Gain", 0.5, 0.0, 2.0)],
            Box::new(bridge),
            48_000,
            256,
        )
        .expect("init out-of-process worker");

        // Set gain to 0.75 -> 1.5x gain via ParamUpdateTx + ParamSmoothingBank.
        let mut inserts = DeckInsertBank::new(48_000, 256);
        let mut deck_dsp = DeckDsp::new(48_000.0);

        let (mut host, mut tx, slot) = create_isolated_host_with_param_tx(48_000, 256, plugin);
        tx.try_push(ParamUpdate {
            plugin_id,
            param_id: ParameterId(0),
            value: ParameterValue(0.75),
            ramp_samples: 0,
        })
        .unwrap();

        let mut l = [0.4f32; 16];
        let mut r = [0.4f32; 16];
        let drained = host.process_chain(&mut l, &mut r);
        assert_eq!(drained, 1);
        assert!((l[0] - 0.6).abs() < 1e-4, "l[0]={}", l[0]);

        // Simulate worker crash -> audio bypasses cleanly without crashing host.
        crash_handle.store(true, Ordering::Relaxed);
        let mut l_bypass = [0.3f32; 16];
        let mut r_bypass = [0.3f32; 16];
        host.process_chain(&mut l_bypass, &mut r_bypass);
        assert!((l_bypass[0] - 0.3).abs() < 1e-6);
        assert!(host.get_slot(slot).is_some());

        // Test direct OutOfProcessPlugin crash -> recover() respawns worker and replays cached params.
        let exe_r = std::env::current_exe().expect("current_exe");
        let spec_r = WorkerLaunchSpec::new(exe_r)
            .with_args(["plugin_host::tests::worker_child_entry", "--nocapture"])
            .with_env("COMBINE_PLUGIN_WORKER_TEST", "1")
            .with_synthetic_test_block(true);
        let bridge_r = SubprocessPluginBridge::spawn(spec_r).expect("spawn recovery worker");
        let crash_r = bridge_r.crash_handle();
        let mut oop = OutOfProcessPlugin::with_format(
            PluginId(503),
            PluginFormat::Vst3Adapter,
            "RecoverVST3",
            0,
            vec![ParameterSpec::new(0, "Gain", 0.5, 0.0, 2.0)],
            Box::new(bridge_r),
            48_000,
            256,
        )
        .unwrap();
        oop.set_parameter(ParameterId(0), ParameterValue(0.75)).unwrap();
        crash_r.store(true, Ordering::Relaxed);
        let mut buf_l = [0.4f32; 8];
        let mut buf_r = [0.4f32; 8];
        oop.process_block(&mut buf_l, &mut buf_r);
        assert_eq!(oop.last_error, Some(PluginBoundaryError::OutOfProcessCrashed));
        assert!((buf_l[0] - 0.4).abs() < 1e-6);

        oop.recover(48_000, 256).expect("recover worker");
        assert!(oop.is_healthy());
        oop.process_block(&mut buf_l, &mut buf_r);
        assert!((buf_l[0] - 0.6).abs() < 1e-4, "recovered gain={}", buf_l[0]);

        // Also test DeckInsertBank + DeckDsp mount with a fresh worker.
        let exe2 = std::env::current_exe().expect("current_exe");
        let spec2 = WorkerLaunchSpec::new(exe2)
            .with_args(["plugin_host::tests::worker_child_entry", "--nocapture"])
            .with_env("COMBINE_PLUGIN_WORKER_TEST", "1")
            .with_synthetic_test_block(true);
        let bridge2 = SubprocessPluginBridge::spawn(spec2).expect("spawn worker 2");
        let slot_idx = mount_worker_into_deck_insert(
            &mut inserts,
            0,
            0,
            &mut deck_dsp,
            PluginId(502),
            PluginFormat::Vst3Adapter,
            "IsolatedVST3",
            64,
            vec![ParameterSpec::new(0, "Gain", 0.5, 0.0, 2.0)],
            Box::new(bridge2),
        )
        .unwrap();
        assert_eq!(slot_idx, 0);
        assert_eq!(deck_dsp.insert_latency_samples(), 64);
        assert_eq!(inserts.deck_latency_samples(0), 64);

        // Simulate worker crash via shutdown/EOF or direct recover on host slot:
        // Replace slot 0 bridge crash check by sending Shutdown via a fresh plugin instance.
        inserts
            .queue_deck_parameter(0, PluginId(502), ParameterId(0), ParameterValue(1.0), 0)
            .unwrap();
        let mut dl = [0.25f32; 16];
        let mut dr = [0.25f32; 16];
        deck_dsp.process_block_with_inserts(&mut dl, &mut dr, inserts.deck_mut(0));
        // Gain=1.0 -> 2.0x -> 0.25 * 2.0 = 0.5
        assert!((dl[0] - 0.5).abs() < 1e-4, "dl[0]={}", dl[0]);

        drop(host);
        drop(inserts);
    }

    #[cfg(windows)]
    #[test]
    fn compiled_clap_cdylib_executes_real_c_abi_and_recovers_from_crash() {
        let scratch = std::env::temp_dir().join(format!(
            "combine_clap_cdylib_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&scratch);
        fs::create_dir_all(&scratch).unwrap();

        let src_path = scratch.join("test_clap_gain.rs");
        let clap_path = scratch.join("test_clap_gain.clap");
        let trace_path = scratch.join("lifecycle.trace");

        let fixture_src = r##"#![allow(non_camel_case_types, dead_code)]
use std::ffi::{CStr, c_char, c_void};
use std::io::Write;
use std::ptr;

#[repr(transparent)]
struct SyncWrap<T>(T);
unsafe impl<T> Sync for SyncWrap<T> {}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ClapVersion {
    pub major: u32,
    pub minor: u32,
    pub revision: u32,
}

#[repr(C)]
pub struct ClapPluginEntry {
    pub clap_version: ClapVersion,
    pub init: Option<unsafe extern "C" fn(plugin_path: *const c_char) -> bool>,
    pub deinit: Option<unsafe extern "C" fn()>,
    pub get_factory: Option<unsafe extern "C" fn(factory_id: *const c_char) -> *const c_void>,
}

#[repr(C)]
pub struct ClapPluginDescriptor {
    pub clap_version: ClapVersion,
    pub id: *const c_char,
    pub name: *const c_char,
    pub vendor: *const c_char,
    pub url: *const c_char,
    pub manual_url: *const c_char,
    pub support_url: *const c_char,
    pub version: *const c_char,
    pub description: *const c_char,
    pub features: *const *const c_char,
}

#[repr(C)]
pub struct ClapPluginFactory {
    pub get_plugin_count: Option<unsafe extern "C" fn(factory: *const ClapPluginFactory) -> u32>,
    pub get_plugin_descriptor: Option<unsafe extern "C" fn(factory: *const ClapPluginFactory, index: u32) -> *const ClapPluginDescriptor>,
    pub create_plugin: Option<unsafe extern "C" fn(factory: *const ClapPluginFactory, host: *const c_void, plugin_id: *const c_char) -> *const ClapPlugin>,
}

#[repr(C)]
pub struct ClapAudioBuffer {
    pub data32: *mut *mut f32,
    pub data64: *mut *mut f64,
    pub channel_count: u32,
    pub latency: u32,
    pub constant_mask: u64,
}

#[repr(C)]
pub struct ClapEventHeader {
    pub size: u32,
    pub time: u32,
    pub space_id: u16,
    pub type_: u16,
    pub flags: u32,
}

#[repr(C)]
pub struct ClapEventParamValue {
    pub header: ClapEventHeader,
    pub param_id: u32,
    pub cookie: *mut c_void,
    pub note_id: i32,
    pub port_index: i16,
    pub channel: i16,
    pub key: i16,
    pub value: f64,
}

#[repr(C)]
pub struct ClapInputEvents {
    pub ctx: *mut c_void,
    pub size: Option<unsafe extern "C" fn(list: *const ClapInputEvents) -> u32>,
    pub get: Option<unsafe extern "C" fn(list: *const ClapInputEvents, index: u32) -> *const ClapEventHeader>,
}

#[repr(C)]
pub struct ClapOutputEvents {
    pub ctx: *mut c_void,
    pub try_push: Option<unsafe extern "C" fn(list: *const ClapOutputEvents, event: *const ClapEventHeader) -> bool>,
}

#[repr(C)]
pub struct ClapProcess {
    pub steady_time: i64,
    pub frames_count: u32,
    pub transport: *const c_void,
    pub audio_inputs: *const ClapAudioBuffer,
    pub audio_outputs: *mut ClapAudioBuffer,
    pub audio_inputs_count: u32,
    pub audio_outputs_count: u32,
    pub in_events: *const ClapInputEvents,
    pub out_events: *const ClapOutputEvents,
}

#[repr(C)]
pub struct ClapPlugin {
    pub desc: *const ClapPluginDescriptor,
    pub plugin_data: *mut c_void,
    pub init: Option<unsafe extern "C" fn(plugin: *const ClapPlugin) -> bool>,
    pub destroy: Option<unsafe extern "C" fn(plugin: *const ClapPlugin)>,
    pub activate: Option<unsafe extern "C" fn(plugin: *const ClapPlugin, sample_rate: f64, min_frames: u32, max_frames: u32) -> bool>,
    pub deactivate: Option<unsafe extern "C" fn(plugin: *const ClapPlugin)>,
    pub start_processing: Option<unsafe extern "C" fn(plugin: *const ClapPlugin) -> bool>,
    pub stop_processing: Option<unsafe extern "C" fn(plugin: *const ClapPlugin)>,
    pub reset: Option<unsafe extern "C" fn(plugin: *const ClapPlugin)>,
    pub process: Option<unsafe extern "C" fn(plugin: *const ClapPlugin, process: *const ClapProcess) -> i32>,
    pub get_extension: Option<unsafe extern "C" fn(plugin: *const ClapPlugin, id: *const c_char) -> *const c_void>,
    pub on_main_thread: Option<unsafe extern "C" fn(plugin: *const ClapPlugin)>,
}

#[repr(C)]
pub struct ClapParamInfo {
    pub id: u32,
    pub flags: u32,
    pub cookie: *mut c_void,
    pub name: [c_char; 256],
    pub module: [c_char; 1024],
    pub min_value: f64,
    pub max_value: f64,
    pub default_value: f64,
}

#[repr(C)]
pub struct ClapPluginParams {
    pub count: Option<unsafe extern "C" fn(plugin: *const ClapPlugin) -> u32>,
    pub get_info: Option<unsafe extern "C" fn(plugin: *const ClapPlugin, idx: u32, info: *mut ClapParamInfo) -> bool>,
    pub get_value: Option<unsafe extern "C" fn(plugin: *const ClapPlugin, id: u32, out_val: *mut f64) -> bool>,
    pub value_to_text: Option<unsafe extern "C" fn(plugin: *const ClapPlugin, id: u32, val: f64, buf: *mut c_char, cap: u32) -> bool>,
    pub text_to_value: Option<unsafe extern "C" fn(plugin: *const ClapPlugin, id: u32, txt: *const c_char, out_val: *mut f64) -> bool>,
    pub flush: Option<unsafe extern "C" fn(plugin: *const ClapPlugin, in_ev: *const ClapInputEvents, out_ev: *const ClapOutputEvents)>,
}

struct PluginState {
    gain: f32,
    activated: bool,
    processing: bool,
}

fn trace(event: &str) {
    if let Ok(path) = std::env::var("COMBINE_CLAP_TRACE_FILE") {
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
            let _ = writeln!(f, "{event}");
        }
    }
}

static ID_STR: &[u8] = b"com.combine.test.clap-gain\0";
static NAME_STR: &[u8] = b"Test CLAP Gain\0";
static VENDOR_STR: &[u8] = b"Combine\0";
static VER_STR: &[u8] = b"1.0.0\0";
static FEATURES: SyncWrap<[*const c_char; 2]> = SyncWrap([b"audio-effect\0".as_ptr() as *const c_char, ptr::null()]);

static PLUGIN_DESC: SyncWrap<ClapPluginDescriptor> = SyncWrap(ClapPluginDescriptor {
    clap_version: ClapVersion { major: 1, minor: 2, revision: 2 },
    id: ID_STR.as_ptr() as *const c_char,
    name: NAME_STR.as_ptr() as *const c_char,
    vendor: VENDOR_STR.as_ptr() as *const c_char,
    url: ptr::null(),
    manual_url: ptr::null(),
    support_url: ptr::null(),
    version: VER_STR.as_ptr() as *const c_char,
    description: ptr::null(),
    features: FEATURES.0.as_ptr(),
});

unsafe extern "C" fn params_count(_plugin: *const ClapPlugin) -> u32 { 1 }

unsafe extern "C" fn params_get_info(_plugin: *const ClapPlugin, idx: u32, info: *mut ClapParamInfo) -> bool {
    if idx != 0 || info.is_null() {
        return false;
    }
    trace("params_get_info");
    let out = &mut *info;
    out.id = 0;
    out.flags = 1;
    out.cookie = 0x1234usize as *mut c_void;
    out.name = [0; 256];
    for (dst, &b) in out.name.iter_mut().zip(b"Gain\0") {
        *dst = b as c_char;
    }
    out.module = [0; 1024];
    out.min_value = 0.0;
    out.max_value = 4.0;
    out.default_value = 1.0;
    true
}

unsafe extern "C" fn params_get_value(plugin: *const ClapPlugin, id: u32, out_val: *mut f64) -> bool {
    if id != 0 || out_val.is_null() || plugin.is_null() {
        return false;
    }
    let st = &*((*plugin).plugin_data as *const PluginState);
    *out_val = st.gain as f64;
    true
}

unsafe extern "C" fn params_value_to_text(_plugin: *const ClapPlugin, _id: u32, _val: f64, _buf: *mut c_char, _cap: u32) -> bool { false }
unsafe extern "C" fn params_text_to_value(_plugin: *const ClapPlugin, _id: u32, _txt: *const c_char, _out_val: *mut f64) -> bool { false }

unsafe fn apply_events(st: &mut PluginState, in_ev: *const ClapInputEvents) {
    if in_ev.is_null() {
        return;
    }
    if let (Some(sz_fn), Some(get_fn)) = ((*in_ev).size, (*in_ev).get) {
        let count = sz_fn(in_ev);
        for i in 0..count {
            let hdr = get_fn(in_ev, i);
            if hdr.is_null() {
                continue;
            }
            if (*hdr).space_id == 0 && (*hdr).type_ == 5 {
                let ev = &*(hdr as *const ClapEventParamValue);
                if ev.param_id == 0 && ev.cookie == (0x1234usize as *mut c_void) {
                    st.gain = ev.value as f32;
                }
            }
        }
    }
}

unsafe extern "C" fn params_flush(plugin: *const ClapPlugin, in_ev: *const ClapInputEvents, _out_ev: *const ClapOutputEvents) {
    if plugin.is_null() || (*plugin).plugin_data.is_null() {
        return;
    }
    let st = &mut *((*plugin).plugin_data as *mut PluginState);
    apply_events(st, in_ev);
}

static PARAMS_EXT: ClapPluginParams = ClapPluginParams {
    count: Some(params_count),
    get_info: Some(params_get_info),
    get_value: Some(params_get_value),
    value_to_text: Some(params_value_to_text),
    text_to_value: Some(params_text_to_value),
    flush: Some(params_flush),
};

unsafe extern "C" fn plugin_init(_plugin: *const ClapPlugin) -> bool {
    trace("plugin_init");
    true
}

unsafe extern "C" fn plugin_destroy(plugin: *const ClapPlugin) {
    trace("destroy");
    if !plugin.is_null() {
        let data = (*plugin).plugin_data as *mut PluginState;
        if !data.is_null() {
            drop(Box::from_raw(data));
        }
        drop(Box::from_raw(plugin as *mut ClapPlugin));
    }
}

unsafe extern "C" fn plugin_activate(plugin: *const ClapPlugin, sr: f64, min_f: u32, max_f: u32) -> bool {
    trace("activate");
    if plugin.is_null() || sr <= 0.0 || max_f < min_f {
        return false;
    }
    let st = &mut *((*plugin).plugin_data as *mut PluginState);
    st.activated = true;
    true
}

unsafe extern "C" fn plugin_deactivate(plugin: *const ClapPlugin) {
    trace("deactivate");
    if !plugin.is_null() {
        let st = &mut *((*plugin).plugin_data as *mut PluginState);
        st.activated = false;
    }
}

unsafe extern "C" fn plugin_start_processing(plugin: *const ClapPlugin) -> bool {
    trace("start_processing");
    if plugin.is_null() {
        return false;
    }
    let st = &mut *((*plugin).plugin_data as *mut PluginState);
    st.processing = st.activated;
    st.processing
}

unsafe extern "C" fn plugin_stop_processing(plugin: *const ClapPlugin) {
    trace("stop_processing");
    if !plugin.is_null() {
        let st = &mut *((*plugin).plugin_data as *mut PluginState);
        st.processing = false;
    }
}

unsafe extern "C" fn plugin_reset(_plugin: *const ClapPlugin) {}

unsafe extern "C" fn plugin_process(plugin: *const ClapPlugin, proc_ctx: *const ClapProcess) -> i32 {
    trace("process");
    if plugin.is_null() || proc_ctx.is_null() {
        return 0;
    }
    let st = &mut *((*plugin).plugin_data as *mut PluginState);
    let ctx = &*proc_ctx;
    apply_events(st, ctx.in_events);
    if ctx.audio_inputs_count == 0 || ctx.audio_outputs_count == 0 || ctx.audio_inputs.is_null() || ctx.audio_outputs.is_null() {
        return 1;
    }
    let in_buf = &*ctx.audio_inputs;
    let out_buf = &*ctx.audio_outputs;
    if in_buf.channel_count < 2 || out_buf.channel_count < 2 || in_buf.data32.is_null() || out_buf.data32.is_null() {
        return 1;
    }
    let in_l = std::slice::from_raw_parts(*in_buf.data32.add(0), ctx.frames_count as usize);
    let in_r = std::slice::from_raw_parts(*in_buf.data32.add(1), ctx.frames_count as usize);
    let out_l = std::slice::from_raw_parts_mut(*out_buf.data32.add(0), ctx.frames_count as usize);
    let out_r = std::slice::from_raw_parts_mut(*out_buf.data32.add(1), ctx.frames_count as usize);
    for i in 0..ctx.frames_count as usize {
        out_l[i] = in_l[i] * st.gain;
        out_r[i] = in_r[i] * (st.gain * 0.5);
    }
    1
}

unsafe extern "C" fn plugin_get_extension(_plugin: *const ClapPlugin, id: *const c_char) -> *const c_void {
    if id.is_null() {
        return ptr::null();
    }
    if CStr::from_ptr(id).to_bytes() == b"clap.params" {
        return &PARAMS_EXT as *const ClapPluginParams as *const c_void;
    }
    ptr::null()
}

unsafe extern "C" fn plugin_on_main_thread(_plugin: *const ClapPlugin) {}

unsafe extern "C" fn factory_count(_factory: *const ClapPluginFactory) -> u32 { 1 }

unsafe extern "C" fn factory_descriptor(_factory: *const ClapPluginFactory, idx: u32) -> *const ClapPluginDescriptor {
    if idx == 0 { &PLUGIN_DESC.0 } else { ptr::null() }
}

unsafe extern "C" fn factory_create(_factory: *const ClapPluginFactory, host: *const c_void, plugin_id: *const c_char) -> *const ClapPlugin {
    if host.is_null() || plugin_id.is_null() {
        return ptr::null();
    }
    if CStr::from_ptr(plugin_id).to_bytes() != b"com.combine.test.clap-gain" {
        return ptr::null();
    }
    trace("create_plugin");
    let state = Box::into_raw(Box::new(PluginState { gain: 1.0, activated: false, processing: false }));
    Box::into_raw(Box::new(ClapPlugin {
        desc: &PLUGIN_DESC.0,
        plugin_data: state as *mut c_void,
        init: Some(plugin_init),
        destroy: Some(plugin_destroy),
        activate: Some(plugin_activate),
        deactivate: Some(plugin_deactivate),
        start_processing: Some(plugin_start_processing),
        stop_processing: Some(plugin_stop_processing),
        reset: Some(plugin_reset),
        process: Some(plugin_process),
        get_extension: Some(plugin_get_extension),
        on_main_thread: Some(plugin_on_main_thread),
    }))
}

static CLAP_FACTORY: ClapPluginFactory = ClapPluginFactory {
    get_plugin_count: Some(factory_count),
    get_plugin_descriptor: Some(factory_descriptor),
    create_plugin: Some(factory_create),
};

unsafe extern "C" fn entry_init(_path: *const c_char) -> bool {
    trace("entry_init");
    true
}

unsafe extern "C" fn entry_deinit() {
    trace("entry_deinit");
}

unsafe extern "C" fn entry_get_factory(factory_id: *const c_char) -> *const c_void {
    if factory_id.is_null() {
        return ptr::null();
    }
    if CStr::from_ptr(factory_id).to_bytes() == b"clap.plugin-factory" {
        return &CLAP_FACTORY as *const ClapPluginFactory as *const c_void;
    }
    ptr::null()
}

#[no_mangle]
pub static clap_entry: ClapPluginEntry = ClapPluginEntry {
    clap_version: ClapVersion { major: 1, minor: 2, revision: 2 },
    init: Some(entry_init),
    deinit: Some(entry_deinit),
    get_factory: Some(entry_get_factory),
};
"##;

        fs::write(&src_path, fixture_src).unwrap();
        let compile = Command::new("rustc")
            .args([
                "--edition",
                "2021",
                "--crate-type",
                "cdylib",
                src_path.to_str().unwrap(),
                "-o",
                clap_path.to_str().unwrap(),
            ])
            .output()
            .expect("invoke rustc --crate-type cdylib");
        assert!(
            compile.status.success(),
            "rustc failed: {}",
            String::from_utf8_lossy(&compile.stderr)
        );
        assert!(clap_path.is_file());

        // Probe the compiled .clap DLL directly first.
        {
            let mut lib = LoadedPluginLibrary::open(&clap_path).expect("LoadLibraryW .clap");
            let probe = lib.probe_abi(PluginFormat::ClapAdapter).unwrap();
            assert!(probe.has_clap_entry);
            assert_eq!(probe.clap_plugin_ids, vec!["com.combine.test.clap-gain"]);
            assert_eq!(probe.clap_plugin_names, vec!["Test CLAP Gain"]);
        }
        let _ = fs::remove_file(&trace_path);

        // Spawn SubprocessPluginBridge pointing to the compiled .clap DLL.
        let exe = std::env::current_exe().expect("current_exe");
        let spec = WorkerLaunchSpec::new(exe)
            .with_args(["plugin_host::tests::worker_child_entry", "--nocapture"])
            .with_env("COMBINE_PLUGIN_WORKER_TEST", "1")
            .with_env("COMBINE_CLAP_TRACE_FILE", trace_path.to_string_lossy())
            .with_plugin_path(&clap_path);

        let bridge = SubprocessPluginBridge::spawn(spec).expect("spawn CLAP worker");
        let crash_handle = bridge.crash_handle();

        let mut oop = OutOfProcessPlugin::with_format(
            PluginId(901),
            PluginFormat::ClapAdapter,
            "CompiledTestCLAP",
            0,
            vec![ParameterSpec::new(0, "Gain", 0.25, 0.0, 4.0)],
            Box::new(bridge),
            48_000,
            256,
        )
        .expect("init OutOfProcessPlugin with compiled .clap");

        // Initial default gain=1.0 -> L=0.4*1.0=0.4, R=0.4*0.5=0.2 (differs from bypass 0.4,0.4).
        let mut l0 = [0.4f32; 16];
        let mut r0 = [0.4f32; 16];
        oop.process_block(&mut l0, &mut r0);
        assert!((l0[0] - 0.4).abs() < 1e-5, "l0[0]={}", l0[0]);
        assert!((r0[0] - 0.2).abs() < 1e-5, "r0[0]={}", r0[0]);

        // Set normalized gain=0.75 -> denormalizes via clap_plugin_params_t (0..4) to 3.0x!
        // L=0.4*3.0=1.2, R=0.4*1.5=0.6 (ClapGainBlock fallback would give 0.6/0.6).
        oop.set_parameter(ParameterId(0), ParameterValue(0.75))
            .unwrap();
        let mut l1 = [0.4f32; 16];
        let mut r1 = [0.4f32; 16];
        oop.process_block(&mut l1, &mut r1);
        assert!((l1[0] - 1.2).abs() < 1e-4, "l1[0]={}", l1[0]);
        assert!((r1[0] - 0.6).abs() < 1e-4, "r1[0]={}", r1[0]);

        // Simulate worker crash -> audio bypasses cleanly (0.4, 0.4) and marks crashed.
        crash_handle.store(true, Ordering::Relaxed);
        let mut l_bypass = [0.4f32; 16];
        let mut r_bypass = [0.4f32; 16];
        oop.process_block(&mut l_bypass, &mut r_bypass);
        assert_eq!(oop.last_error, Some(PluginBoundaryError::OutOfProcessCrashed));
        assert!((l_bypass[0] - 0.4).abs() < 1e-6);
        assert!((r_bypass[0] - 0.4).abs() < 1e-6);

        // Recover -> respawns worker, reloads .clap DLL, replays cached param 0.75 -> 3.0x.
        oop.recover(48_000, 256).expect("recover CLAP worker");
        assert!(oop.is_healthy());
        let mut l_rec = [0.4f32; 16];
        let mut r_rec = [0.4f32; 16];
        oop.process_block(&mut l_rec, &mut r_rec);
        assert!((l_rec[0] - 1.2).abs() < 1e-4, "l_rec[0]={}", l_rec[0]);
        assert!((r_rec[0] - 0.6).abs() < 1e-4, "r_rec[0]={}", r_rec[0]);

        // Drop gracefully -> triggers stop_processing / deactivate / destroy / entry_deinit.
        drop(oop);

        // Also test SubprocessPluginBridge::set_parameter directly.
        let spec2 = WorkerLaunchSpec::new(std::env::current_exe().unwrap())
            .with_args(["plugin_host::tests::worker_child_entry", "--nocapture"])
            .with_env("COMBINE_PLUGIN_WORKER_TEST", "1")
            .with_plugin_path(&clap_path);
        let mut direct_bridge = SubprocessPluginBridge::spawn(spec2).unwrap();
        direct_bridge
            .send_init(
                PluginDescriptor {
                    id: PluginId(902),
                    format: PluginFormat::ClapAdapter,
                    latency_samples: 0,
                    in_process: false,
                },
                48_000,
                256,
            )
            .unwrap();
        direct_bridge
            .set_parameter(ParameterId(0), ParameterValue(0.5))
            .unwrap();
        let mut dl = [0.5f32; 8];
        let mut dr = [0.5f32; 8];
        direct_bridge.process_audio(&mut dl, &mut dr).unwrap();
        // 0.5 normalized over 0..4 = 2.0x -> L=1.0, R=0.5.
        assert!((dl[0] - 1.0).abs() < 1e-4, "dl[0]={}", dl[0]);
        assert!((dr[0] - 0.5).abs() < 1e-4, "dr[0]={}", dr[0]);
        drop(direct_bridge);

        let trace_log = fs::read_to_string(&trace_path).unwrap_or_default();
        for expected in [
            "entry_init",
            "create_plugin",
            "plugin_init",
            "params_get_info",
            "activate",
            "start_processing",
            "process",
            "stop_processing",
            "deactivate",
            "destroy",
            "entry_deinit",
        ] {
            assert!(
                trace_log.lines().any(|l| l.trim() == expected),
                "missing lifecycle step `{expected}` in trace:\n{trace_log}"
            );
        }

        let _ = fs::remove_dir_all(&scratch);
    }

    #[test]
    fn shm_audio_ring_in_memory_exchange_and_param_ring() {
        let cfg = ShmAudioRingConfig::new(4, 64, 48_000);
        let (mut host, mut worker) = SharedAudioRing::new_in_memory_pair(cfg);

        // Parameter ring push/pop
        assert!(host.try_push_param(ParameterId(0), ParameterValue(0.75)));
        assert_eq!(
            worker.try_pop_param(),
            Some((ParameterId(0), ParameterValue(0.75)))
        );
        assert_eq!(worker.try_pop_param(), None);

        // Cross-thread stereo audio ring exchange with wraparound (>4 blocks in 4-slot ring)
        let worker_thread = std::thread::spawn(move || {
            let mut wl = [0.0f32; 64];
            let mut wr = [0.0f32; 64];
            let mut done = 0usize;
            while done < 10 {
                if let Some((seq, frames, flags)) = worker.try_pop_c2w(&mut wl, &mut wr) {
                    for i in 0..frames {
                        wl[i] *= 2.0;
                        wr[i] *= -0.5;
                    }
                    while !worker.try_push_w2c(seq, &wl[..frames], &wr[..frames], flags) {
                        std::thread::yield_now();
                    }
                    done += 1;
                } else {
                    std::thread::yield_now();
                }
            }
        });

        for seq in 1..=10u64 {
            let in_l = [seq as f32 * 0.1; 32];
            let in_r = [seq as f32 * 0.2; 32];
            while !host.try_push_c2w(seq, &in_l, &in_r, 0) {
                std::thread::yield_now();
            }
            let mut out_l = [0.0f32; 32];
            let mut out_r = [0.0f32; 32];
            loop {
                if let Some((got_seq, frames, _)) = host.try_pop_w2c(&mut out_l, &mut out_r) {
                    assert_eq!(got_seq, seq);
                    assert_eq!(frames, 32);
                    assert!((out_l[0] - (seq as f32 * 0.2)).abs() < 1e-5);
                    assert!((out_r[0] - (seq as f32 * -0.1)).abs() < 1e-5);
                    break;
                }
                std::thread::yield_now();
            }
        }
        worker_thread.join().unwrap();
    }

    #[test]
    fn lock_free_plugin_ring_stream_processes_and_bypasses_on_crash() {
        use combine_engine::plugin_runtime::MockVst3IpcAdapter;

        let mut adapter = MockVst3IpcAdapter::new();
        let crash = adapter.crash_handle();
        adapter
            .send_init(
                PluginDescriptor {
                    id: PluginId(77),
                    format: PluginFormat::Vst3Adapter,
                    latency_samples: 0,
                    in_process: false,
                },
                48_000,
                128,
            )
            .unwrap();

        let mut stream = LockFreePluginRingStream::start(Box::new(adapter), 8, 128);
        assert!(stream.queue_parameter(ParameterId(0), ParameterValue(0.75))); // 1.5x gain

        // Pump blocks until processed output arrives without ever blocking RT caller.
        let mut got_processed = false;
        for _ in 0..40 {
            let mut l = [0.4f32; 16];
            let mut r = [0.2f32; 16];
            if stream.process_rt_block(&mut l, &mut r) {
                assert!((l[0] - 0.6).abs() < 1e-4, "l[0]={}", l[0]);
                assert!((r[0] - 0.3).abs() < 1e-4, "r[0]={}", r[0]);
                got_processed = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(got_processed);
        assert!(stream.metrics().blocks_completed >= 1);

        // Simulate worker crash -> RT caller safely bypasses and sees crashed=true.
        crash.store(true, Ordering::Relaxed);
        let mut l_c = [0.25f32; 16];
        let mut r_c = [0.25f32; 16];
        let _ = stream.process_rt_block(&mut l_c, &mut r_c);
        std::thread::sleep(Duration::from_millis(15));
        let mut l_b = [0.25f32; 16];
        let mut r_b = [0.25f32; 16];
        assert!(!stream.process_rt_block(&mut l_b, &mut r_b));
        assert!((l_b[0] - 0.25).abs() < 1e-6);
        assert!(stream.metrics().crashed);
    }

    #[cfg(windows)]
    #[test]
    fn subprocess_shm_ring_streams_live_audio_and_recovers() {
        let exe = std::env::current_exe().expect("current_exe");
        let spec = WorkerLaunchSpec::new(exe)
            .with_args(["plugin_host::tests::worker_child_entry", "--nocapture"])
            .with_env("COMBINE_PLUGIN_WORKER_TEST", "1")
            .with_synthetic_test_block(true)
            .with_shm_audio_ring(8, 256, 48_000);

        let mut bridge = SubprocessPluginBridge::spawn(spec).expect("spawn SHM worker");
        assert!(bridge.has_shm_ring());
        bridge
            .send_init(
                PluginDescriptor {
                    id: PluginId(888),
                    format: PluginFormat::Vst3Adapter,
                    latency_samples: 0,
                    in_process: false,
                },
                48_000,
                256,
            )
            .unwrap();

        // Push gain=0.75 (1.5x) via lock-free SHM param ring, then stream 2 blocks > max_block_frames.
        assert!(bridge.try_push_param_shm(ParameterId(0), ParameterValue(0.75)));
        std::thread::sleep(Duration::from_millis(5));
        let mut l = [0.4f32; 300];
        let mut r = [0.2f32; 300];
        bridge.process_audio(&mut l, &mut r).unwrap();
        assert!(bridge.shm_blocks_exchanged >= 2);
        assert_eq!(bridge.shm_frames_exchanged, 300);
        assert!((l[0] - 0.6).abs() < 1e-4, "l[0]={}", l[0]);
        assert!((r[299] - 0.3).abs() < 1e-4, "r[299]={}", r[299]);

        // Also verify crash + restart re-creates SHM cleanly.
        bridge.terminate_worker();
        assert!(!bridge.is_alive());
        bridge.restart().unwrap();
        bridge
            .send_init(
                PluginDescriptor {
                    id: PluginId(888),
                    format: PluginFormat::Vst3Adapter,
                    latency_samples: 0,
                    in_process: false,
                },
                48_000,
                256,
            )
            .unwrap();
        let mut l2 = [0.5f32; 32];
        let mut r2 = [0.5f32; 32];
        bridge.process_audio(&mut l2, &mut r2).unwrap();
        assert!((l2[0] - 0.5).abs() < 1e-4);
    }

    #[test]
    fn mock_plugin_editor_lifecycle_attach_resize_visible_close() {
        let mock = MockPluginEditorView::new(
            EditorSize {
                width: 800,
                height: 600,
            },
            true,
        );
        let state_handle = Arc::clone(&mock.state);

        let mut session =
            PluginEditorSession::attach_to_parent(Box::new(mock), NativeWindowHandle(0xCAFE_BABE))
                .expect("attach mock editor");
        assert!(session.view().is_attached());
        assert_eq!(
            session.state(),
            EditorLifecycleState::Attached {
                parent: NativeWindowHandle(0xCAFE_BABE),
                size: EditorSize {
                    width: 800,
                    height: 600
                },
                visible: true,
            }
        );

        // Resize clamps to min_size (240x160) .. max_size (1920x1080).
        let resized = session
            .resize(EditorSize {
                width: 100,
                height: 900,
            })
            .unwrap();
        assert_eq!(
            resized,
            EditorSize {
                width: 240,
                height: 900
            }
        );

        session.set_visible(false).unwrap();
        assert!(!state_handle.lock().unwrap().visible);

        // Simulate plugin-requested resize via EditorHostEvents + pump_events().
        if let Some(ev) = session.view().host_events() {
            ev.lock().unwrap().requested_resize = Some(EditorSize {
                width: 1024,
                height: 768,
            });
        }
        let pumped = session.pump_events();
        assert_eq!(
            pumped,
            Some(EditorSize {
                width: 1024,
                height: 768
            })
        );

        session.close().unwrap();
        assert_eq!(session.state(), EditorLifecycleState::Closed);
        let snap = state_handle.lock().unwrap();
        assert_eq!(snap.attach_count, 1);
        assert_eq!(snap.detach_count, 1);
        assert_eq!(snap.parent, None);
    }

    #[test]
    fn vst3_iplugview_com_abi_attach_resize_frame_and_detach() {
        #[repr(C)]
        struct FakeVst3PlugView {
            vtbl: *const Vst3IPlugViewVtbl,
            ref_count: u32,
            attached_parent: usize,
            removed_called: bool,
            focused: bool,
            frame: *mut Vst3IPlugFrameCom,
            size: Vst3ViewRect,
        }

        unsafe extern "system" fn qi(
            _this: *mut c_void,
            _iid: *const Vst3Tuid,
            obj: *mut *mut c_void,
        ) -> i32 {
            if !obj.is_null() {
                unsafe { *obj = std::ptr::null_mut() };
            }
            VST3_E_NOINTERFACE
        }
        unsafe extern "system" fn add_ref(this: *mut c_void) -> u32 {
            let v = unsafe { &mut *(this as *mut FakeVst3PlugView) };
            v.ref_count += 1;
            v.ref_count
        }
        unsafe extern "system" fn release(this: *mut c_void) -> u32 {
            let v = unsafe { &mut *(this as *mut FakeVst3PlugView) };
            v.ref_count = v.ref_count.saturating_sub(1);
            v.ref_count
        }
        unsafe extern "system" fn is_platform_supported(
            _this: *mut Vst3IPlugViewCom,
            type_: *const c_char,
        ) -> i32 {
            if !type_.is_null() && unsafe { CStr::from_ptr(type_) }.to_bytes() == b"HWND" {
                VST3_K_RESULT_OK
            } else {
                VST3_K_RESULT_FALSE
            }
        }
        unsafe extern "system" fn attached(
            this: *mut Vst3IPlugViewCom,
            parent: *mut c_void,
            type_: *const c_char,
        ) -> i32 {
            if parent.is_null() || type_.is_null() {
                return VST3_K_RESULT_FALSE;
            }
            if unsafe { CStr::from_ptr(type_) }.to_bytes() != b"HWND" {
                return VST3_K_RESULT_FALSE;
            }
            let v = unsafe { &mut *(this as *mut FakeVst3PlugView) };
            v.attached_parent = parent as usize;
            VST3_K_RESULT_OK
        }
        unsafe extern "system" fn removed(this: *mut Vst3IPlugViewCom) -> i32 {
            let v = unsafe { &mut *(this as *mut FakeVst3PlugView) };
            v.removed_called = true;
            v.attached_parent = 0;
            VST3_K_RESULT_OK
        }
        unsafe extern "system" fn on_wheel(_this: *mut Vst3IPlugViewCom, _d: f32) -> i32 {
            VST3_K_RESULT_OK
        }
        unsafe extern "system" fn on_key(
            _this: *mut Vst3IPlugViewCom,
            _k: u16,
            _kc: i16,
            _m: i16,
        ) -> i32 {
            VST3_K_RESULT_OK
        }
        unsafe extern "system" fn get_size(
            this: *mut Vst3IPlugViewCom,
            size: *mut Vst3ViewRect,
        ) -> i32 {
            let v = unsafe { &*(this as *const FakeVst3PlugView) };
            unsafe { *size = v.size };
            VST3_K_RESULT_OK
        }
        unsafe extern "system" fn on_size(
            this: *mut Vst3IPlugViewCom,
            new_size: *mut Vst3ViewRect,
        ) -> i32 {
            let v = unsafe { &mut *(this as *mut FakeVst3PlugView) };
            v.size = unsafe { *new_size };
            VST3_K_RESULT_OK
        }
        unsafe extern "system" fn on_focus(this: *mut Vst3IPlugViewCom, state: u8) -> i32 {
            let v = unsafe { &mut *(this as *mut FakeVst3PlugView) };
            v.focused = state != 0;
            VST3_K_RESULT_OK
        }
        unsafe extern "system" fn set_frame(
            this: *mut Vst3IPlugViewCom,
            frame: *mut Vst3IPlugFrameCom,
        ) -> i32 {
            let v = unsafe { &mut *(this as *mut FakeVst3PlugView) };
            v.frame = frame;
            VST3_K_RESULT_OK
        }
        unsafe extern "system" fn can_resize(_this: *mut Vst3IPlugViewCom) -> i32 {
            VST3_K_RESULT_OK
        }
        unsafe extern "system" fn check_constraint(
            _this: *mut Vst3IPlugViewCom,
            rect: *mut Vst3ViewRect,
        ) -> i32 {
            unsafe {
                (*rect).right = (*rect).left + (*rect).width().max(320) as i32;
                (*rect).bottom = (*rect).top + (*rect).height().max(240) as i32;
            }
            VST3_K_RESULT_OK
        }

        static VTBL: Vst3IPlugViewVtbl = Vst3IPlugViewVtbl {
            base: Vst3FUnknownVtbl {
                query_interface: Some(qi),
                add_ref: Some(add_ref),
                release: Some(release),
            },
            is_platform_type_supported: Some(is_platform_supported),
            attached: Some(attached),
            removed: Some(removed),
            on_wheel: Some(on_wheel),
            on_key_down: Some(on_key),
            on_key_up: Some(on_key),
            get_size: Some(get_size),
            on_size: Some(on_size),
            on_focus: Some(on_focus),
            set_frame: Some(set_frame),
            can_resize: Some(can_resize),
            check_size_constraint: Some(check_constraint),
        };

        let mut fake = Box::new(FakeVst3PlugView {
            vtbl: &VTBL,
            ref_count: 1,
            attached_parent: 0,
            removed_called: false,
            focused: false,
            frame: std::ptr::null_mut(),
            size: Vst3ViewRect::from_size(640, 480),
        });

        let mut editor =
            Vst3PlugViewEditor::from_raw((&mut *fake) as *mut FakeVst3PlugView as *mut Vst3IPlugViewCom)
                .expect("create Vst3PlugViewEditor");
        assert_eq!(editor.api_kind(), EditorApiKind::Vst3PlugViewHwnd);
        assert!(editor.is_supported());
        assert!(!fake.frame.is_null());

        let sz = editor.attach(NativeWindowHandle(0xDEAD_BEEF)).unwrap();
        assert_eq!(sz, EditorSize { width: 640, height: 480 });
        assert_eq!(fake.attached_parent, 0xDEAD_BEEF);
        editor.set_focus(true).unwrap();
        assert!(fake.focused);

        // Plugin calls IPlugFrame::resizeView -> updates FakeVst3PlugView + EditorHostEvents!
        let mut req_rect = Vst3ViewRect::from_size(900, 620);
        unsafe {
            let f_vtbl = (*fake.frame).vtbl;
            let res = ((*f_vtbl).resize_view.unwrap())(
                fake.frame,
                (&mut *fake) as *mut FakeVst3PlugView as *mut Vst3IPlugViewCom,
                &mut req_rect,
            );
            assert_eq!(res, VST3_K_RESULT_OK);
        }
        let events = editor.host_events().unwrap();
        assert_eq!(
            events.lock().unwrap().requested_resize,
            Some(EditorSize {
                width: 900,
                height: 620
            })
        );

        let constrained = editor
            .resize(EditorSize {
                width: 100,
                height: 100,
            })
            .unwrap();
        assert_eq!(
            constrained,
            EditorSize {
                width: 320,
                height: 240
            }
        );

        editor.detach().unwrap();
        assert!(fake.removed_called);
        assert!(fake.frame.is_null());
        assert_eq!(fake.ref_count, 0);
    }

    #[cfg(all(windows, target_arch = "x86_64"))]
    #[test]
    fn win64_native_clap_gui_hwnd_attach_resize_and_close() {
        let scratch = std::env::temp_dir().join(format!(
            "combine_clap_gui_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&scratch);
        fs::create_dir_all(&scratch).unwrap();

        let src_path = scratch.join("test_clap_gui.rs");
        let clap_path = scratch.join("test_clap_gui.clap");
        let fixture_src = r##"#![allow(non_camel_case_types, dead_code)]
use std::ffi::{CStr, c_char, c_void};
use std::ptr;

#[repr(transparent)]
struct SyncWrap<T>(T);
unsafe impl<T> Sync for SyncWrap<T> {}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ClapVersion { pub major: u32, pub minor: u32, pub revision: u32 }

#[repr(C)]
pub struct ClapPluginEntry {
    pub clap_version: ClapVersion,
    pub init: Option<unsafe extern "C" fn(*const c_char) -> bool>,
    pub deinit: Option<unsafe extern "C" fn()>,
    pub get_factory: Option<unsafe extern "C" fn(*const c_char) -> *const c_void>,
}

#[repr(C)]
pub struct ClapPluginDescriptor {
    pub clap_version: ClapVersion,
    pub id: *const c_char, pub name: *const c_char, pub vendor: *const c_char,
    pub url: *const c_char, pub manual_url: *const c_char, pub support_url: *const c_char,
    pub version: *const c_char, pub description: *const c_char, pub features: *const *const c_char,
}

#[repr(C)]
pub struct ClapHost {
    pub clap_version: ClapVersion,
    pub host_data: *mut c_void,
    pub name: *const c_char, pub vendor: *const c_char, pub url: *const c_char, pub version: *const c_char,
    pub get_extension: Option<unsafe extern "C" fn(*const ClapHost, *const c_char) -> *const c_void>,
    pub request_restart: Option<unsafe extern "C" fn(*const ClapHost)>,
    pub request_process: Option<unsafe extern "C" fn(*const ClapHost)>,
    pub request_callback: Option<unsafe extern "C" fn(*const ClapHost)>,
}

#[repr(C)]
pub struct ClapPluginFactory {
    pub get_plugin_count: Option<unsafe extern "C" fn(*const ClapPluginFactory) -> u32>,
    pub get_plugin_descriptor: Option<unsafe extern "C" fn(*const ClapPluginFactory, u32) -> *const ClapPluginDescriptor>,
    pub create_plugin: Option<unsafe extern "C" fn(*const ClapPluginFactory, *const ClapHost, *const c_char) -> *const ClapPlugin>,
}

#[repr(C)]
pub struct ClapPlugin {
    pub desc: *const ClapPluginDescriptor,
    pub plugin_data: *mut c_void,
    pub init: Option<unsafe extern "C" fn(*const ClapPlugin) -> bool>,
    pub destroy: Option<unsafe extern "C" fn(*const ClapPlugin)>,
    pub activate: Option<unsafe extern "C" fn(*const ClapPlugin, f64, u32, u32) -> bool>,
    pub deactivate: Option<unsafe extern "C" fn(*const ClapPlugin)>,
    pub start_processing: Option<unsafe extern "C" fn(*const ClapPlugin) -> bool>,
    pub stop_processing: Option<unsafe extern "C" fn(*const ClapPlugin)>,
    pub reset: Option<unsafe extern "C" fn(*const ClapPlugin)>,
    pub process: Option<unsafe extern "C" fn(*const ClapPlugin, *const c_void) -> i32>,
    pub get_extension: Option<unsafe extern "C" fn(*const ClapPlugin, *const c_char) -> *const c_void>,
    pub on_main_thread: Option<unsafe extern "C" fn(*const ClapPlugin)>,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub union ClapWindowHandle { pub cocoa: *mut c_void, pub x11: u64, pub win32: *mut c_void, pub ptr: *mut c_void }
#[repr(C)]
pub struct ClapWindow { pub api: *const c_char, pub handle: ClapWindowHandle }
#[repr(C)]
pub struct ClapGuiResizeHints { pub can_h: bool, pub can_v: bool, pub aspect: bool, pub aw: u32, pub ah: u32 }

#[repr(C)]
pub struct ClapPluginGui {
    pub is_api_supported: Option<unsafe extern "C" fn(*const ClapPlugin, *const c_char, bool) -> bool>,
    pub get_preferred_api: Option<unsafe extern "C" fn(*const ClapPlugin, *mut *const c_char, *mut bool) -> bool>,
    pub create: Option<unsafe extern "C" fn(*const ClapPlugin, *const c_char, bool) -> bool>,
    pub destroy: Option<unsafe extern "C" fn(*const ClapPlugin)>,
    pub set_scale: Option<unsafe extern "C" fn(*const ClapPlugin, f64) -> bool>,
    pub get_size: Option<unsafe extern "C" fn(*const ClapPlugin, *mut u32, *mut u32) -> bool>,
    pub can_resize: Option<unsafe extern "C" fn(*const ClapPlugin) -> bool>,
    pub get_resize_hints: Option<unsafe extern "C" fn(*const ClapPlugin, *mut ClapGuiResizeHints) -> bool>,
    pub adjust_size: Option<unsafe extern "C" fn(*const ClapPlugin, *mut u32, *mut u32) -> bool>,
    pub set_size: Option<unsafe extern "C" fn(*const ClapPlugin, u32, u32) -> bool>,
    pub set_parent: Option<unsafe extern "C" fn(*const ClapPlugin, *const ClapWindow) -> bool>,
    pub set_transient: Option<unsafe extern "C" fn(*const ClapPlugin, *const ClapWindow) -> bool>,
    pub suggest_title: Option<unsafe extern "C" fn(*const ClapPlugin, *const c_char)>,
    pub show: Option<unsafe extern "C" fn(*const ClapPlugin) -> bool>,
    pub hide: Option<unsafe extern "C" fn(*const ClapPlugin) -> bool>,
}

struct State { width: u32, height: u32, parent: *mut c_void, child_hwnd: *mut c_void }

#[link(name = "user32")]
unsafe extern "system" {
    fn CreateWindowExW(ex: u32, cls: *const u16, wnd: *const u16, st: u32, x: i32, y: i32, w: i32, h: i32, par: *mut c_void, m: *mut c_void, inst: *mut c_void, p: *mut c_void) -> *mut c_void;
    fn DestroyWindow(hwnd: *mut c_void) -> i32;
    fn MoveWindow(hwnd: *mut c_void, x: i32, y: i32, w: i32, h: i32, rep: i32) -> i32;
}

unsafe extern "C" fn gui_supported(_p: *const ClapPlugin, api: *const c_char, floating: bool) -> bool {
    !floating && !api.is_null() && CStr::from_ptr(api).to_bytes() == b"win32"
}
unsafe extern "C" fn gui_preferred(_p: *const ClapPlugin, _api: *mut *const c_char, _f: *mut bool) -> bool { false }
unsafe extern "C" fn gui_create(p: *const ClapPlugin, api: *const c_char, floating: bool) -> bool {
    gui_supported(p, api, floating)
}
unsafe extern "C" fn gui_destroy(p: *const ClapPlugin) {
    let st = &mut *((*p).plugin_data as *mut State);
    if !st.child_hwnd.is_null() {
        DestroyWindow(st.child_hwnd);
        st.child_hwnd = ptr::null_mut();
    }
    st.parent = ptr::null_mut();
}
unsafe extern "C" fn gui_set_scale(_p: *const ClapPlugin, _s: f64) -> bool { true }
unsafe extern "C" fn gui_get_size(p: *const ClapPlugin, w: *mut u32, h: *mut u32) -> bool {
    let st = &*((*p).plugin_data as *const State);
    *w = st.width; *h = st.height; true
}
unsafe extern "C" fn gui_can_resize(_p: *const ClapPlugin) -> bool { true }
unsafe extern "C" fn gui_hints(_p: *const ClapPlugin, hints: *mut ClapGuiResizeHints) -> bool {
    (*hints) = ClapGuiResizeHints { can_h: true, can_v: true, aspect: false, aw: 0, ah: 0 }; true
}
unsafe extern "C" fn gui_adjust(_p: *const ClapPlugin, w: *mut u32, h: *mut u32) -> bool {
    *w = (*w).max(300); *h = (*h).max(200); true
}
unsafe extern "C" fn gui_set_size(p: *const ClapPlugin, w: u32, h: u32) -> bool {
    let st = &mut *((*p).plugin_data as *mut State);
    st.width = w; st.height = h;
    if !st.child_hwnd.is_null() { MoveWindow(st.child_hwnd, 0, 0, w as i32, h as i32, 1); }
    true
}
unsafe extern "C" fn gui_set_parent(p: *const ClapPlugin, win: *const ClapWindow) -> bool {
    if win.is_null() || CStr::from_ptr((*win).api).to_bytes() != b"win32" { return false; }
    let parent = (*win).handle.win32;
    if parent.is_null() { return false; }
    let st = &mut *((*p).plugin_data as *mut State);
    st.parent = parent;
    let cls: Vec<u16> = "STATIC\0".encode_utf16().collect();
    let txt: Vec<u16> = "PluginGui\0".encode_utf16().collect();
    st.child_hwnd = CreateWindowExW(0, cls.as_ptr(), txt.as_ptr(), 0x4000_0000, 0, 0, st.width as i32, st.height as i32, parent, ptr::null_mut(), ptr::null_mut(), ptr::null_mut());
    !st.child_hwnd.is_null()
}
unsafe extern "C" fn gui_set_transient(_p: *const ClapPlugin, _w: *const ClapWindow) -> bool { false }
unsafe extern "C" fn gui_suggest_title(_p: *const ClapPlugin, _t: *const c_char) {}
unsafe extern "C" fn gui_show(_p: *const ClapPlugin) -> bool { true }
unsafe extern "C" fn gui_hide(_p: *const ClapPlugin) -> bool { true }

static GUI_EXT: ClapPluginGui = ClapPluginGui {
    is_api_supported: Some(gui_supported), get_preferred_api: Some(gui_preferred),
    create: Some(gui_create), destroy: Some(gui_destroy), set_scale: Some(gui_set_scale),
    get_size: Some(gui_get_size), can_resize: Some(gui_can_resize), get_resize_hints: Some(gui_hints),
    adjust_size: Some(gui_adjust), set_size: Some(gui_set_size), set_parent: Some(gui_set_parent),
    set_transient: Some(gui_set_transient), suggest_title: Some(gui_suggest_title),
    show: Some(gui_show), hide: Some(gui_hide),
};

static ID_STR: &[u8] = b"com.combine.test.clap-gui\0";
static NAME_STR: &[u8] = b"Test CLAP GUI\0";
static FEATURES: SyncWrap<[*const c_char; 2]> = SyncWrap([b"audio-effect\0".as_ptr() as *const c_char, ptr::null()]);
static DESC: SyncWrap<ClapPluginDescriptor> = SyncWrap(ClapPluginDescriptor {
    clap_version: ClapVersion { major: 1, minor: 2, revision: 2 },
    id: ID_STR.as_ptr() as *const c_char, name: NAME_STR.as_ptr() as *const c_char,
    vendor: NAME_STR.as_ptr() as *const c_char, url: ptr::null(), manual_url: ptr::null(),
    support_url: ptr::null(), version: NAME_STR.as_ptr() as *const c_char, description: ptr::null(),
    features: FEATURES.0.as_ptr(),
});

unsafe extern "C" fn p_init(_p: *const ClapPlugin) -> bool { true }
unsafe extern "C" fn p_destroy(p: *const ClapPlugin) {
    if !p.is_null() {
        drop(Box::from_raw((*p).plugin_data as *mut State));
        drop(Box::from_raw(p as *mut ClapPlugin));
    }
}
unsafe extern "C" fn p_activate(_p: *const ClapPlugin, _sr: f64, _min: u32, _max: u32) -> bool { true }
unsafe extern "C" fn p_deactivate(_p: *const ClapPlugin) {}
unsafe extern "C" fn p_start(_p: *const ClapPlugin) -> bool { true }
unsafe extern "C" fn p_stop(_p: *const ClapPlugin) {}
unsafe extern "C" fn p_reset(_p: *const ClapPlugin) {}
unsafe extern "C" fn p_process(_p: *const ClapPlugin, _ctx: *const c_void) -> i32 { 1 }
unsafe extern "C" fn p_get_ext(_p: *const ClapPlugin, id: *const c_char) -> *const c_void {
    if !id.is_null() && CStr::from_ptr(id).to_bytes() == b"clap.gui" {
        return &GUI_EXT as *const ClapPluginGui as *const c_void;
    }
    ptr::null()
}
unsafe extern "C" fn p_main(_p: *const ClapPlugin) {}
unsafe extern "C" fn f_count(_f: *const ClapPluginFactory) -> u32 { 1 }
unsafe extern "C" fn f_desc(_f: *const ClapPluginFactory, idx: u32) -> *const ClapPluginDescriptor {
    if idx == 0 { &DESC.0 } else { ptr::null() }
}
unsafe extern "C" fn f_create(_f: *const ClapPluginFactory, _h: *const ClapHost, _id: *const c_char) -> *const ClapPlugin {
    let st = Box::into_raw(Box::new(State { width: 500, height: 340, parent: ptr::null_mut(), child_hwnd: ptr::null_mut() }));
    Box::into_raw(Box::new(ClapPlugin {
        desc: &DESC.0, plugin_data: st as *mut c_void,
        init: Some(p_init), destroy: Some(p_destroy), activate: Some(p_activate),
        deactivate: Some(p_deactivate), start_processing: Some(p_start), stop_processing: Some(p_stop),
        reset: Some(p_reset), process: Some(p_process), get_extension: Some(p_get_ext), on_main_thread: Some(p_main),
    }))
}
static FACTORY: ClapPluginFactory = ClapPluginFactory { get_plugin_count: Some(f_count), get_plugin_descriptor: Some(f_desc), create_plugin: Some(f_create) };
unsafe extern "C" fn e_init(_p: *const c_char) -> bool { true }
unsafe extern "C" fn e_deinit() {}
unsafe extern "C" fn e_factory(id: *const c_char) -> *const c_void {
    if !id.is_null() && CStr::from_ptr(id).to_bytes() == b"clap.plugin-factory" { &FACTORY as *const ClapPluginFactory as *const c_void } else { ptr::null() }
}
#[no_mangle]
pub static clap_entry: ClapPluginEntry = ClapPluginEntry {
    clap_version: ClapVersion { major: 1, minor: 2, revision: 2 },
    init: Some(e_init), deinit: Some(e_deinit), get_factory: Some(e_factory),
};
"##;
        fs::write(&src_path, fixture_src).unwrap();
        let compile = Command::new("rustc")
            .args([
                "--edition",
                "2021",
                "--crate-type",
                "cdylib",
                src_path.to_str().unwrap(),
                "-o",
                clap_path.to_str().unwrap(),
            ])
            .output()
            .expect("compile test_clap_gui.clap");
        assert!(
            compile.status.success(),
            "rustc failed: {}",
            String::from_utf8_lossy(&compile.stderr)
        );

        let lib = LoadedPluginLibrary::open(&clap_path).unwrap();
        let blk = lib
            .instantiate_clap(PluginId(950), PluginFormat::ClapAdapter, 48_000, 256)
            .unwrap_or_else(|(_, e)| panic!("instantiate_clap failed: {e:?}"));

        let view = blk.create_gui_editor().expect("create clap.gui editor");
        assert_eq!(view.api_kind(), EditorApiKind::ClapWin32Gui);
        assert!(view.is_supported());
        assert!(view.can_resize());

        // Create real hidden Win64 HWND host window and attach native CLAP GUI inside it.
        let mut session = PluginEditorSession::open_in_win32_host(
            Box::new(view),
            "Combine Test CLAP Editor",
            None,
            false,
        )
        .expect("open_in_win32_host");
        let wnd = session.host_window().unwrap();
        assert!(wnd.is_valid());
        assert_eq!(
            wnd.client_size(),
            Some(EditorSize {
                width: 500,
                height: 340
            })
        );

        // Resize enforces plugin adjust_size (min 300x200) and updates Win32 host HWND size.
        let new_sz = session
            .resize(EditorSize {
                width: 720,
                height: 460,
            })
            .unwrap();
        assert_eq!(
            new_sz,
            EditorSize {
                width: 720,
                height: 460
            }
        );
        assert_eq!(
            session.host_window().unwrap().client_size(),
            Some(EditorSize {
                width: 720,
                height: 460
            })
        );
        let _ = session.pump_events();
        session.close().unwrap();
        assert_eq!(session.state(), EditorLifecycleState::Closed);
        drop(session);
        drop(blk);
        let _ = fs::remove_dir_all(&scratch);
    }

    #[cfg(windows)]
    #[test]
    fn vst3_worker_rejects_real_vst3_dll_without_silent_gain_substitution() {
        let scratch = std::env::temp_dir().join(format!(
            "combine_vst3_reject_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&scratch);
        fs::create_dir_all(&scratch).unwrap();

        let src_path = scratch.join("test_vst3_only.rs");
        let vst3_path = scratch.join("test_vst3_only.vst3");
        let fixture_src = r##"
use std::ffi::c_void;
use std::ptr;

#[no_mangle]
pub unsafe extern "system" fn InitDll() -> bool { true }

#[no_mangle]
pub unsafe extern "system" fn ExitDll() -> bool { true }

#[no_mangle]
pub unsafe extern "system" fn GetPluginFactory() -> *mut c_void {
    ptr::null_mut()
}
"##;
        fs::write(&src_path, fixture_src).unwrap();
        let compile = Command::new("rustc")
            .args([
                "--edition",
                "2021",
                "--crate-type",
                "cdylib",
                src_path.to_str().unwrap(),
                "-o",
                vst3_path.to_str().unwrap(),
            ])
            .output()
            .expect("compile test_vst3_only.vst3");
        assert!(
            compile.status.success(),
            "rustc failed: {}",
            String::from_utf8_lossy(&compile.stderr)
        );
        assert!(vst3_path.is_file());

        {
            let mut lib = LoadedPluginLibrary::open(&vst3_path).expect("LoadLibraryW .vst3");
            let probe = lib.probe_abi(PluginFormat::Vst3Adapter).unwrap();
            assert!(probe.has_vst3_factory);
            assert!(probe.has_vst3_init_dll);
            assert!(probe.has_vst3_exit_dll);
            assert!(!probe.has_clap_entry);
        }

        // Default worker attach for a real .vst3 bundle MUST fail with UnsupportedFormat,
        // never silently substituting ClapGainBlock + Ack.
        let exe = std::env::current_exe().expect("current_exe");
        let spec = WorkerLaunchSpec::new(&exe)
            .with_args(["plugin_host::tests::worker_child_entry", "--nocapture"])
            .with_env("COMBINE_PLUGIN_WORKER_TEST", "1")
            .with_plugin_path(&vst3_path);
        let mut bridge = SubprocessPluginBridge::spawn(spec).expect("spawn VST3 worker");
        let init_res = bridge.send_init(
            PluginDescriptor {
                id: PluginId(990),
                format: PluginFormat::Vst3Adapter,
                latency_samples: 0,
                in_process: false,
            },
            48_000,
            256,
        );
        assert_eq!(init_res, Err(PluginBoundaryError::UnsupportedFormat));
        assert!(
            bridge
                .last_init_error()
                .is_some_and(|m| m.contains("IAudioProcessor")),
            "unexpected init error: {:?}",
            bridge.last_init_error()
        );
        drop(bridge);

        // Even if synthetic test block opt-in is set, a real .vst3 plugin_path must NEVER fall back.
        let spec2 = WorkerLaunchSpec::new(&exe)
            .with_args(["plugin_host::tests::worker_child_entry", "--nocapture"])
            .with_env("COMBINE_PLUGIN_WORKER_TEST", "1")
            .with_synthetic_test_block(true)
            .with_plugin_path(&vst3_path);
        let bridge2 = SubprocessPluginBridge::spawn(spec2).expect("spawn VST3 worker 2");
        let oop_res = OutOfProcessPlugin::with_format(
            PluginId(991),
            PluginFormat::Vst3Adapter,
            "RealVst3Bundle",
            0,
            vec![ParameterSpec::new(0, "Gain", 0.5, 0.0, 2.0)],
            Box::new(bridge2),
            48_000,
            256,
        );
        assert!(matches!(oop_res, Err(PluginBoundaryError::UnsupportedFormat)));

        let _ = fs::remove_dir_all(&scratch);
    }

    #[test]
    fn worker_rejects_unconfigured_formats_and_allows_explicit_devkit() {
        let mut req_wire = Vec::new();
        // 1. Vst3Adapter with no path and no synthetic opt-in -> UnsupportedFormat
        let vst3_init = Vst3IpcCodec::encode_init_payload(
            PluginDescriptor {
                id: PluginId(1001),
                format: PluginFormat::Vst3Adapter,
                latency_samples: 0,
                in_process: false,
            },
            48_000,
            128,
            None,
        );
        Vst3IpcCodec::write_frame(&mut req_wire, Vst3IpcOp::Init, &vst3_init).unwrap();

        // 2. ProcessBlock after rejected Init -> rejected (never silently runs dummy gain/dry)
        let audio_in = Vst3IpcCodec::encode_audio_block(&[0.5, -0.5], &[0.5, -0.5]);
        Vst3IpcCodec::write_frame(&mut req_wire, Vst3IpcOp::ProcessBlock, &audio_in).unwrap();

        // 3. ClapAdapter with no path -> NotFound
        let clap_none_init = Vst3IpcCodec::encode_init_payload(
            PluginDescriptor {
                id: PluginId(1002),
                format: PluginFormat::ClapAdapter,
                latency_samples: 0,
                in_process: false,
            },
            48_000,
            128,
            None,
        );
        Vst3IpcCodec::write_frame(&mut req_wire, Vst3IpcOp::Init, &clap_none_init).unwrap();

        // 4. ClapAdapter with non-existent file path -> NotFound
        let clap_missing_init = Vst3IpcCodec::encode_init_payload(
            PluginDescriptor {
                id: PluginId(1003),
                format: PluginFormat::ClapAdapter,
                latency_samples: 0,
                in_process: false,
            },
            48_000,
            128,
            Some(r"C:\NonExistent\MissingPlugin.clap"),
        );
        Vst3IpcCodec::write_frame(&mut req_wire, Vst3IpcOp::Init, &clap_missing_init).unwrap();

        // 5. Explicit DevKit without path -> Ack + ClapGainBlock DSP
        let devkit_init = Vst3IpcCodec::encode_init_payload(
            PluginDescriptor {
                id: PluginId(1004),
                format: PluginFormat::DevKit,
                latency_samples: 0,
                in_process: true,
            },
            48_000,
            128,
            None,
        );
        Vst3IpcCodec::write_frame(&mut req_wire, Vst3IpcOp::Init, &devkit_init).unwrap();
        let mut param_payload = [0u8; 8];
        param_payload[0..4].copy_from_slice(&0u32.to_le_bytes());
        param_payload[4..8].copy_from_slice(&0.75f32.to_le_bytes()); // 1.5x gain
        Vst3IpcCodec::write_frame(&mut req_wire, Vst3IpcOp::SetParam, &param_payload).unwrap();
        let devkit_audio = Vst3IpcCodec::encode_audio_block(&[0.4, -0.4], &[0.2, -0.2]);
        Vst3IpcCodec::write_frame(&mut req_wire, Vst3IpcOp::ProcessBlock, &devkit_audio).unwrap();
        Vst3IpcCodec::write_frame(&mut req_wire, Vst3IpcOp::Shutdown, &[]).unwrap();

        let mut resp_wire = Vec::new();
        let processed =
            serve_plugin_worker(io::Cursor::new(req_wire), &mut resp_wire).expect("serve worker");
        assert_eq!(processed, 1);

        let mut resp = io::Cursor::new(resp_wire);
        let (op1, p1) = Vst3IpcCodec::read_frame(&mut resp).unwrap();
        assert_eq!(op1, Vst3IpcOp::ProbeReply);
        assert_eq!(
            decode_worker_init_error(&p1).map(|(e, _)| e),
            Some(PluginBoundaryError::UnsupportedFormat)
        );

        let (op2, p2) = Vst3IpcCodec::read_frame(&mut resp).unwrap();
        assert_eq!(op2, Vst3IpcOp::ProbeReply);
        assert_eq!(
            decode_worker_init_error(&p2).map(|(e, _)| e),
            Some(PluginBoundaryError::LoadFailed)
        );

        let (op3, p3) = Vst3IpcCodec::read_frame(&mut resp).unwrap();
        assert_eq!(op3, Vst3IpcOp::ProbeReply);
        assert_eq!(
            decode_worker_init_error(&p3).map(|(e, _)| e),
            Some(PluginBoundaryError::NotFound)
        );

        let (op4, p4) = Vst3IpcCodec::read_frame(&mut resp).unwrap();
        assert_eq!(op4, Vst3IpcOp::ProbeReply);
        assert_eq!(
            decode_worker_init_error(&p4).map(|(e, _)| e),
            Some(PluginBoundaryError::NotFound)
        );

        let (op5, _) = Vst3IpcCodec::read_frame(&mut resp).unwrap();
        assert_eq!(op5, Vst3IpcOp::Ack);

        let (op6, _) = Vst3IpcCodec::read_frame(&mut resp).unwrap();
        assert_eq!(op6, Vst3IpcOp::Ack);

        let (op7, audio_out) = Vst3IpcCodec::read_frame(&mut resp).unwrap();
        assert_eq!(op7, Vst3IpcOp::AudioReply);
        let mut out_l = [0.0f32; 2];
        let mut out_r = [0.0f32; 2];
        Vst3IpcCodec::decode_audio_block(&audio_out, &mut out_l, &mut out_r).unwrap();
        assert!((out_l[0] - 0.6).abs() < 1e-4, "out_l[0]={}", out_l[0]);
        assert!((out_r[0] - 0.3).abs() < 1e-4, "out_r[0]={}", out_r[0]);

        let (op8, _) = Vst3IpcCodec::read_frame(&mut resp).unwrap();
        assert_eq!(op8, Vst3IpcOp::Ack);
    }
}
