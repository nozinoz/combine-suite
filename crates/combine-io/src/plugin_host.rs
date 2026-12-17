//! Out-of-process Native VST3 & CLAP Plugin Host (`V2-073`).
//!
//! Provides:
//! - Real Windows `.vst3` / `.clap` directory discovery, `moduleinfo.json` parsing, and PE32+ validation
//! - Dynamic `LoadLibraryW` / `GetProcAddress` / `FreeLibrary` ABI loader for CLAP (`clap_entry`)
//!   and VST3 (`GetPluginFactory` / `InitDll` / `ExitDll`) shared libraries
//! - Crash-isolated subprocess worker IPC bridge (`SubprocessPluginBridge`) implementing
//!   `combine_engine::plugin_runtime::Vst3BridgeTransport` + worker loop (`serve_plugin_worker`)
//! - Clean mapping into `combine_engine::plugin_runtime::{PluginHost, DeckInsertBank, ParamUpdateTx}`
//!   and `combine_engine::deck_dsp::{DeckDsp, DeckInsertSlotRef}`
//!
//! Boundary rule: zero `egui` or `eframe`. All OS FFI / `LoadLibrary` / subprocess spawn lives here,
//! keeping `combine-engine` completely free of OS dependencies.

use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::ffi::{CStr, c_char, c_void};
use std::fs::{self, File};
use std::io::{self, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use combine_api::plugin_host::{
    ParameterId, ParameterValue, PluginBoundaryError, PluginDescriptor, PluginFormat, PluginId,
};
use combine_engine::deck_dsp::{DeckDsp, DeckInsertSlotRef};
use combine_engine::plugin_runtime::{
    ClapGainBlock, DeckInsertBank, OutOfProcessPlugin, OutOfProcessVst3Plugin, ParamUpdateTx,
    ParameterSpec, PluginBlock, PluginCatalogEntry, PluginHost, PluginRegistry, StreamVst3Bridge,
    Vst3BridgeTransport, Vst3IpcCodec, Vst3IpcOp,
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

        let host = Box::new(ClapHostAbi {
            clap_version: CLAP_VERSION_CURRENT,
            host_data: std::ptr::null_mut(),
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

unsafe extern "C" fn clap_host_get_extension(
    _host: *const ClapHostAbi,
    _extension_id: *const c_char,
) -> *const c_void {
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
    _lib: LoadedPluginLibrary,
}

// Exclusively owned by the isolated worker thread and destroyed on Drop.
unsafe impl Send for NativeClapPluginBlock {}

impl NativeClapPluginBlock {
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
// Crash-Isolated Worker Process IPC Bridge & Worker Server
// -----------------------------------------------------------------------------

/// Launch specification for spawning an out-of-process VST3/CLAP plugin worker.
#[derive(Debug, Clone)]
pub struct WorkerLaunchSpec {
    pub executable: PathBuf,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    pub plugin_path: Option<PathBuf>,
}

impl WorkerLaunchSpec {
    pub fn new(executable: impl Into<PathBuf>) -> Self {
        Self {
            executable: executable.into(),
            args: Vec::new(),
            env: Vec::new(),
            plugin_path: None,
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
}

/// Environment variable carrying the loopback IPC socket address for an isolated plugin worker.
pub const ENV_PLUGIN_WORKER_ADDR: &str = "COMBINE_PLUGIN_WORKER_ADDR";

/// Crash-isolated OS subprocess bridge speaking [`Vst3IpcCodec`] over a dedicated loopback
/// socket (`COMBINE_PLUGIN_WORKER_ADDR`), isolating untrusted plugin DLLs from the engine process.
///
/// Implements [`Vst3BridgeTransport`] so it mounts directly into [`OutOfProcessVst3Plugin`] /
/// [`OutOfProcessPlugin`], [`PluginHost`], and [`DeckInsertBank`].
pub struct SubprocessPluginBridge {
    spec: WorkerLaunchSpec,
    child: Option<Child>,
    stream: Option<StreamVst3Bridge<BufReader<TcpStream>, TcpStream>>,
    pub spawn_count: u32,
    crash_flag: Arc<AtomicBool>,
}

impl SubprocessPluginBridge {
    pub fn spawn(spec: WorkerLaunchSpec) -> Result<Self, PluginBoundaryError> {
        let mut bridge = Self {
            spec,
            child: None,
            stream: None,
            spawn_count: 0,
            crash_flag: Arc::new(AtomicBool::new(false)),
        };
        bridge.spawn_child()?;
        Ok(bridge)
    }

    pub fn crash_handle(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.crash_flag)
    }

    fn spawn_child(&mut self) -> Result<(), PluginBoundaryError> {
        self.kill_child();
        let listener =
            TcpListener::bind("127.0.0.1:0").map_err(|_| PluginBoundaryError::LoadFailed)?;
        let addr = listener
            .local_addr()
            .map_err(|_| PluginBoundaryError::LoadFailed)?;
        let _ = listener.set_nonblocking(true);

        let mut cmd = Command::new(&self.spec.executable);
        cmd.args(&self.spec.args)
            .env(ENV_PLUGIN_WORKER_ADDR, addr.to_string())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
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
        self.stream = Some(StreamVst3Bridge::new(BufReader::new(socket), writer));
        self.crash_flag.store(false, Ordering::Relaxed);
        self.spawn_count = self.spawn_count.saturating_add(1);
        Ok(())
    }

    fn kill_child(&mut self) {
        self.stream = None;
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
        stream.send_init_with_path(
            descriptor,
            sample_rate,
            max_block_frames,
            self.spec.plugin_path.as_deref().and_then(|p| p.to_str()),
        )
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
            && self.stream.as_ref().is_some_and(Vst3BridgeTransport::is_alive)
            && self.child.is_some()
    }

    fn restart(&mut self) -> Result<(), PluginBoundaryError> {
        self.spawn_child()
    }
}

/// Worker-side server loop speaking [`Vst3IpcCodec`] frames inside an isolated process.
///
/// If an `Init` payload supplies a native `.vst3` / `.clap` path on disk, the worker loads it
/// via [`LoadedPluginLibrary`] inside the worker boundary so third-party DLL faults never crash
/// the audio engine.
pub fn serve_plugin_worker<R: Read, W: Write>(mut reader: R, mut writer: W) -> io::Result<u64> {
    let mut fallback_lib: Option<LoadedPluginLibrary> = None;
    let mut block: Option<Box<dyn PluginBlock>> = None;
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
                drop(block.take());
                drop(fallback_lib.take());

                let max_n = (max_frames as usize).clamp(16, 16_384);
                scratch_l.resize(max_n, 0.0);
                scratch_r.resize(max_n, 0.0);

                if let Some(ref p) = path_opt {
                    let path = Path::new(p);
                    if path.is_file()
                        && let Ok(lib) = LoadedPluginLibrary::open(path)
                    {
                        match lib.instantiate_clap(id, format, sr, max_n as u32) {
                            Ok(native_clap) => {
                                block = Some(Box::new(native_clap));
                            }
                            Err((mut lib_back, _err)) => {
                                let _ = lib_back.probe_abi(format);
                                fallback_lib = Some(lib_back);
                            }
                        }
                    }
                }

                if block.is_none() {
                    let _ = fallback_lib.as_ref();
                    block = Some(Box::new(ClapGainBlock::new(id, "WorkerBlock")));
                }
                Vst3IpcCodec::write_frame(&mut writer, Vst3IpcOp::Ack, &[])?;
            }
            Vst3IpcOp::SetParam => {
                if payload.len() < 8 {
                    break;
                }
                let pid = ParameterId(u32::from_le_bytes(payload[0..4].try_into().unwrap()));
                let val = ParameterValue(f32::from_le_bytes(payload[4..8].try_into().unwrap()));
                if let Some(ref mut blk) = block {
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
                if let Some(ref mut blk) = block {
                    blk.process_block(&mut scratch_l[..frames], &mut scratch_r[..frames]);
                }
                let reply =
                    Vst3IpcCodec::encode_audio_block(&scratch_l[..frames], &scratch_r[..frames]);
                Vst3IpcCodec::write_frame(&mut writer, Vst3IpcOp::AudioReply, &reply)?;
                processed_frames = processed_frames.saturating_add(1);
            }
            Vst3IpcOp::Reset => {
                if let Some(ref mut blk) = block {
                    blk.reset();
                }
                Vst3IpcCodec::write_frame(&mut writer, Vst3IpcOp::Ack, &[])?;
            }
            Vst3IpcOp::Probe => {
                Vst3IpcCodec::write_frame(&mut writer, Vst3IpcOp::ProbeReply, b"ok")?;
            }
            Vst3IpcOp::Shutdown => {
                Vst3IpcCodec::write_frame(&mut writer, Vst3IpcOp::Ack, &[])?;
                break;
            }
            Vst3IpcOp::AudioReply | Vst3IpcOp::Ack | Vst3IpcOp::ProbeReply => {}
        }
    }

    Ok(processed_frames)
}

/// Serve [`serve_plugin_worker`] inside a worker process: connects to
/// `COMBINE_PLUGIN_WORKER_ADDR` when set, otherwise falls back to `stdin` / `stdout`.
pub fn run_plugin_worker_stdio() -> io::Result<u64> {
    if let Ok(addr) = std::env::var(ENV_PLUGIN_WORKER_ADDR)
        && !addr.trim().is_empty()
    {
        let sock = TcpStream::connect(addr.trim())?;
        let _ = sock.set_nodelay(true);
        let writer = sock.try_clone()?;
        return serve_plugin_worker(BufReader::new(sock), writer);
    }
    let stdin = io::stdin();
    let stdout = io::stdout();
    serve_plugin_worker(BufReader::new(stdin.lock()), stdout.lock())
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
            .with_env("COMBINE_PLUGIN_WORKER_TEST", "1");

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
            .with_env("COMBINE_PLUGIN_WORKER_TEST", "1");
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
            .with_env("COMBINE_PLUGIN_WORKER_TEST", "1");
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
}
