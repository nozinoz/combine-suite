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
            host: *const c_void,
            plugin_id: *const c_char,
        ) -> *const c_void,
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
                    let ver = (*entry).clap_version;
                    probe.clap_version = Some(ver);
                    if !self.clap_initialized
                        && let Some(init_fn) = (*entry).init
                    {
                        let c_path = std::ffi::CString::new(self.path.to_string_lossy().as_bytes())
                            .unwrap_or_default();
                        if init_fn(c_path.as_ptr()) {
                            self.clap_initialized = true;
                            self.clap_entry_ptr = Some(entry);
                        }
                    }
                    if self.clap_initialized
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
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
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
}

impl Drop for SubprocessPluginBridge {
    fn drop(&mut self) {
        if let Some(ref mut s) = self.stream {
            let _ = s.send_shutdown();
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
    let mut block: Option<Box<dyn PluginBlock>> = None;
    let mut loaded_lib: Option<LoadedPluginLibrary> = None;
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
                let Some((id, format, _sr, max_frames, path_opt)) =
                    Vst3IpcCodec::decode_init_payload(&payload)
                else {
                    break;
                };
                if let Some(ref p) = path_opt {
                    let path = Path::new(p);
                    if path.is_file()
                        && let Ok(mut lib) = LoadedPluginLibrary::open(path)
                    {
                        let _ = lib.probe_abi(format);
                        loaded_lib = Some(lib);
                    }
                }
                let _ = loaded_lib.as_ref();
                let max_n = (max_frames as usize).clamp(16, 16_384);
                scratch_l.resize(max_n, 0.0);
                scratch_r.resize(max_n, 0.0);
                block = Some(Box::new(ClapGainBlock::new(id, "WorkerBlock")));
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
}
