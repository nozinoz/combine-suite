//! Native Soulseek TCP protocol client (`server.slsknet.org:2242`), credential persistence
//! via Windows Credential Manager (`Combine:Soulseek:*`) and Win32 DPAPI (with automatic one-time
//! migration from legacy `%LOCALAPPDATA%\Combine\soulseek.json`), persistent want list (`wantlist.json`),
//! inline RFC 1321 MD5 auth, inline RFC 1950/1951 zlib inflation, and peer transfer downloads
//! directly into Crate's Inbox folder (via `.part` staging so partial files never appear as arrivals).

use eframe::egui;
use std::collections::{HashMap, HashSet};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const DEFAULT_HOST: &str = "server.slsknet.org";
pub const DEFAULT_PORT: u16 = 2242;

const MAX_PACKET_BYTES: usize = 16 * 1024 * 1024;
const MAX_ZLIB_OUT: usize = 32 * 1024 * 1024;

// Server message codes
const MSG_LOGIN: u32 = 1;
const MSG_SET_WAIT_PORT: u32 = 2;
const MSG_GET_PEER_ADDRESS: u32 = 3;
const MSG_CONNECT_TO_PEER: u32 = 18;
const MSG_FILE_SEARCH: u32 = 26;
const MSG_SET_STATUS: u32 = 28;
const MSG_PING: u32 = 32;
const MSG_SHARED_FOLDERS_FILES: u32 = 35;
const MSG_HAVE_NO_PARENT: u32 = 71;
const MSG_CANT_CONNECT_TO_PEER: u32 = 1001;

// PeerInit message codes (1-byte prefix)
const PEER_INIT_PIERCE_FIREWALL: u8 = 0;
const PEER_INIT_PEER: u8 = 1;

// Peer ("P") message codes
const PEER_SEARCH_REPLY: u32 = 9;
const PEER_TRANSFER_REQUEST: u32 = 40;
const PEER_TRANSFER_RESPONSE: u32 = 41;
const PEER_QUEUE_UPLOAD: u32 = 43;
const PEER_PLACE_IN_QUEUE_REPLY: u32 = 44;
const PEER_UPLOAD_FAILED: u32 = 46;
const PEER_UPLOAD_DENIED: u32 = 50;
const PEER_PLACE_IN_QUEUE_REQUEST: u32 = 51;

// ---------------------------------------------------------------------------
// Config / Persistence Paths (%LOCALAPPDATA%\Combine)
// ---------------------------------------------------------------------------

/// Directory where Combine persists Soulseek credentials and the Want list (`%LOCALAPPDATA%\Combine`).
pub fn combine_data_dir() -> PathBuf {
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        return PathBuf::from(local).join("Combine");
    }
    if let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
        return PathBuf::from(home).join(".combine");
    }
    std::env::temp_dir().join("Combine")
}

pub fn credentials_path() -> PathBuf {
    combine_data_dir().join("soulseek.json")
}

pub fn wantlist_path() -> PathBuf {
    if let Ok(override_path) = std::env::var("CRATE_WANTLIST_PATH") {
        let trimmed = override_path.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    combine_data_dir().join("wantlist.json")
}

#[derive(Clone, PartialEq, Eq)]
pub struct Credentials {
    pub username: String,
    pub password: String,
    pub auto_connect: bool,
}

impl std::fmt::Debug for Credentials {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Credentials")
            .field("username", &self.username)
            .field("password", &"[REDACTED]")
            .field("auto_connect", &self.auto_connect)
            .finish()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WantItem {
    pub id: u64,
    pub query: String,
    pub added_ms: i64,
    pub last_searched_ms: Option<i64>,
    pub match_count: usize,
}

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

const WINCRED_PREFIX: &str = "Combine:Soulseek:";

#[cfg(windows)]
mod wincred {
    use super::Credentials;
    use std::ffi::c_void;

    const CRED_TYPE_GENERIC: u32 = 1;
    const CRED_PERSIST_LOCAL_MACHINE: u32 = 2;

    #[repr(C)]
    struct FileTime {
        dw_low_date_time: u32,
        dw_high_date_time: u32,
    }

    #[repr(C)]
    struct CredentialW {
        flags: u32,
        ty: u32,
        target_name: *mut u16,
        comment: *mut u16,
        last_written: FileTime,
        credential_blob_size: u32,
        credential_blob: *mut u8,
        persist: u32,
        attribute_count: u32,
        attributes: *mut c_void,
        target_alias: *mut u16,
        user_name: *mut u16,
    }

    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn CredWriteW(credential: *const CredentialW, flags: u32) -> i32;
        #[cfg_attr(not(test), allow(dead_code))]
        fn CredReadW(
            target_name: *const u16,
            ty: u32,
            flags: u32,
            credential: *mut *mut CredentialW,
        ) -> i32;
        fn CredEnumerateW(
            filter: *const u16,
            flags: u32,
            count: *mut u32,
            credentials: *mut *mut *mut CredentialW,
        ) -> i32;
        fn CredDeleteW(target_name: *const u16, ty: u32, flags: u32) -> i32;
        fn CredFree(buffer: *mut c_void);
    }

    const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x1;

    #[repr(C)]
    struct CryptDataBlob {
        cb_data: u32,
        pb_data: *mut u8,
    }

    #[link(name = "crypt32")]
    unsafe extern "system" {
        fn CryptProtectData(
            data_in: *const CryptDataBlob,
            data_descr: *const u16,
            optional_entropy: *const CryptDataBlob,
            reserved: *mut c_void,
            prompt_struct: *mut c_void,
            flags: u32,
            data_out: *mut CryptDataBlob,
        ) -> i32;
        fn CryptUnprotectData(
            data_in: *const CryptDataBlob,
            data_descr: *mut *mut u16,
            optional_entropy: *const CryptDataBlob,
            reserved: *mut c_void,
            prompt_struct: *mut c_void,
            flags: u32,
            data_out: *mut CryptDataBlob,
        ) -> i32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LocalFree(hmem: *mut c_void) -> *mut c_void;
    }

    pub fn dpapi_encrypt(plain: &[u8]) -> Result<String, String> {
        let mut raw = plain.to_vec();
        let in_blob = CryptDataBlob {
            cb_data: raw.len() as u32,
            pb_data: if raw.is_empty() { std::ptr::null_mut() } else { raw.as_mut_ptr() },
        };
        let mut out_blob = CryptDataBlob {
            cb_data: 0,
            pb_data: std::ptr::null_mut(),
        };
        let ok = unsafe {
            CryptProtectData(
                &in_blob,
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out_blob,
            )
        };
        if ok == 0 || out_blob.pb_data.is_null() {
            return Err(format!("DPAPI protect failed ({})", std::io::Error::last_os_error()));
        }
        let bytes = unsafe { std::slice::from_raw_parts(out_blob.pb_data, out_blob.cb_data as usize) };
        let mut hex = String::with_capacity(bytes.len() * 2);
        for b in bytes {
            use std::fmt::Write;
            let _ = write!(&mut hex, "{b:02x}");
        }
        unsafe {
            LocalFree(out_blob.pb_data.cast());
        }
        Ok(hex)
    }

    pub fn dpapi_decrypt(hex: &str) -> Result<String, String> {
        let hex = hex.trim();
        if hex.len() % 2 != 0 {
            return Err("Invalid DPAPI blob length".into());
        }
        let mut cipher = Vec::with_capacity(hex.len() / 2);
        for i in (0..hex.len()).step_by(2) {
            let b = u8::from_str_radix(&hex[i..i + 2], 16)
                .map_err(|_| "Invalid DPAPI hex encoding".to_string())?;
            cipher.push(b);
        }
        let mut in_blob = CryptDataBlob {
            cb_data: cipher.len() as u32,
            pb_data: if cipher.is_empty() { std::ptr::null_mut() } else { cipher.as_mut_ptr() },
        };
        let mut out_blob = CryptDataBlob {
            cb_data: 0,
            pb_data: std::ptr::null_mut(),
        };
        let ok = unsafe {
            CryptUnprotectData(
                &mut in_blob,
                std::ptr::null_mut(),
                std::ptr::null(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out_blob,
            )
        };
        if ok == 0 {
            return Err(format!("DPAPI unprotect failed ({})", std::io::Error::last_os_error()));
        }
        let plain = if out_blob.pb_data.is_null() || out_blob.cb_data == 0 {
            String::new()
        } else {
            let bytes = unsafe { std::slice::from_raw_parts(out_blob.pb_data, out_blob.cb_data as usize) };
            let s = String::from_utf8_lossy(bytes).into_owned();
            unsafe {
                LocalFree(out_blob.pb_data.cast());
            }
            s
        };
        Ok(plain)
    }

    fn to_wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    unsafe fn from_wide(p: *const u16) -> String {
        if p.is_null() {
            return String::new();
        }
        let mut len = 0usize;
        unsafe {
            while *p.add(len) != 0 {
                len += 1;
            }
            String::from_utf16_lossy(std::slice::from_raw_parts(p, len))
        }
    }

    unsafe fn parse_cred(c: &CredentialW) -> Option<(String, Credentials)> {
        let target = unsafe { from_wide(c.target_name) };
        let user_from_field = unsafe { from_wide(c.user_name) };
        let username = if !user_from_field.trim().is_empty() {
            user_from_field.trim().to_string()
        } else {
            target.strip_prefix(super::WINCRED_PREFIX)?.trim().to_string()
        };
        if username.is_empty() {
            return None;
        }
        let password = if c.credential_blob.is_null() || c.credential_blob_size == 0 {
            String::new()
        } else {
            let bytes = unsafe {
                std::slice::from_raw_parts(c.credential_blob, c.credential_blob_size as usize)
            };
            String::from_utf8_lossy(bytes).into_owned()
        };
        let comment = unsafe { from_wide(c.comment) };
        let auto_connect = comment != "auto_connect=0";
        Some((
            target,
            Credentials {
                username,
                password,
                auto_connect,
            },
        ))
    }

    pub fn write_target(target: &str, creds: &Credentials) -> Result<(), String> {
        let mut target_w = to_wide(target);
        let mut user_w = to_wide(creds.username.trim());
        let mut comment_w = to_wide(if creds.auto_connect {
            "auto_connect=1"
        } else {
            "auto_connect=0"
        });
        let mut blob = creds.password.as_bytes().to_vec();
        let cred = CredentialW {
            flags: 0,
            ty: CRED_TYPE_GENERIC,
            target_name: target_w.as_mut_ptr(),
            comment: comment_w.as_mut_ptr(),
            last_written: FileTime {
                dw_low_date_time: 0,
                dw_high_date_time: 0,
            },
            credential_blob_size: blob.len() as u32,
            credential_blob: if blob.is_empty() {
                std::ptr::null_mut()
            } else {
                blob.as_mut_ptr()
            },
            persist: CRED_PERSIST_LOCAL_MACHINE,
            attribute_count: 0,
            attributes: std::ptr::null_mut(),
            target_alias: std::ptr::null_mut(),
            user_name: user_w.as_mut_ptr(),
        };
        let ok = unsafe { CredWriteW(&cred, 0) };
        if ok == 0 {
            return Err(format!(
                "Windows Credential Manager write failed ({})",
                std::io::Error::last_os_error()
            ));
        }
        Ok(())
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn read_target(target: &str) -> Option<Credentials> {
        let target_w = to_wide(target);
        let mut out: *mut CredentialW = std::ptr::null_mut();
        let ok = unsafe { CredReadW(target_w.as_ptr(), CRED_TYPE_GENERIC, 0, &mut out) };
        if ok == 0 || out.is_null() {
            return None;
        }
        let parsed = unsafe { parse_cred(&*out) }.map(|(_, c)| c);
        unsafe { CredFree(out.cast()) };
        parsed
    }

    pub fn enumerate_prefixed(prefix: &str) -> Vec<(String, Credentials)> {
        let filter = to_wide(&format!("{prefix}*"));
        let mut count: u32 = 0;
        let mut ptrs: *mut *mut CredentialW = std::ptr::null_mut();
        let ok = unsafe { CredEnumerateW(filter.as_ptr(), 0, &mut count, &mut ptrs) };
        if ok == 0 || ptrs.is_null() {
            return Vec::new();
        }
        let mut res = Vec::new();
        unsafe {
            for idx in 0..count as usize {
                let cptr = *ptrs.add(idx);
                if !cptr.is_null() {
                    if let Some((t, creds)) = parse_cred(&*cptr) {
                        if t.starts_with(prefix) {
                            res.push((t, creds));
                        }
                    }
                }
            }
            CredFree(ptrs.cast());
        }
        res
    }

    pub fn delete_target(target: &str) {
        let target_w = to_wide(target);
        unsafe {
            CredDeleteW(target_w.as_ptr(), CRED_TYPE_GENERIC, 0);
        }
    }
}

#[cfg(windows)]
fn save_credentials_with_prefix(prefix: &str, creds: &Credentials, legacy_path: &Path) -> Result<(), String> {
    let user = creds.username.trim();
    if user.is_empty() {
        return Err("Username cannot be empty".into());
    }
    let target = format!("{prefix}{user}");
    for (existing_target, _) in wincred::enumerate_prefixed(prefix) {
        if existing_target != target {
            wincred::delete_target(&existing_target);
        }
    }
    wincred::write_target(&target, creds)?;
    if legacy_path.exists() {
        let _ = fs::remove_file(legacy_path);
    }
    Ok(())
}

#[cfg(windows)]
fn load_or_migrate_credentials_with(prefix: &str, legacy_path: &Path) -> Option<Credentials> {
    if let Some((_, creds)) = wincred::enumerate_prefixed(prefix).into_iter().next() {
        if legacy_path.exists() {
            let _ = fs::remove_file(legacy_path);
        }
        return Some(creds);
    }
    // Automatic one-time migration from legacy plaintext JSON to Windows Credential Manager.
    if let Some(creds) = load_credentials_from(legacy_path) {
        if save_credentials_with_prefix(prefix, &creds, legacy_path).is_ok() {
            let _ = fs::remove_file(legacy_path);
        }
        return Some(creds);
    }
    None
}

pub fn load_credentials() -> Option<Credentials> {
    #[cfg(windows)]
    {
        return load_or_migrate_credentials_with(WINCRED_PREFIX, &credentials_path());
    }
    #[cfg(not(windows))]
    load_credentials_from(&credentials_path())
}

pub fn load_credentials_from(path: &Path) -> Option<Credentials> {
    let raw = fs::read_to_string(path).ok()?;
    let val = JsonVal::parse(&raw).ok()?;
    let obj = val.as_obj()?;
    let username = obj.get("username")?.as_str()?.trim().to_string();
    #[cfg(windows)]
    let password = if let Some(dpapi) = obj.get("password_dpapi").and_then(|v| v.as_str()) {
        wincred::dpapi_decrypt(dpapi).ok()?
    } else {
        obj.get("password")?.as_str()?.to_string()
    };
    #[cfg(not(windows))]
    let password = obj.get("password")?.as_str()?.to_string();
    let auto_connect = obj
        .get("auto_connect")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    if username.is_empty() {
        return None;
    }
    Some(Credentials {
        username,
        password,
        auto_connect,
    })
}

pub fn save_credentials(creds: &Credentials) -> Result<(), String> {
    #[cfg(windows)]
    {
        return save_credentials_with_prefix(WINCRED_PREFIX, creds, &credentials_path());
    }
    #[cfg(not(windows))]
    save_credentials_to(&credentials_path(), creds)
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn save_credentials_to(path: &Path, creds: &Credentials) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Could not create config dir: {e}"))?;
    }
    #[cfg(windows)]
    let json = {
        let encrypted = wincred::dpapi_encrypt(creds.password.as_bytes())?;
        format!(
            "{{\n  \"username\": {},\n  \"password_dpapi\": {},\n  \"auto_connect\": {}\n}}\n",
            json_escape(&creds.username),
            json_escape(&encrypted),
            creds.auto_connect
        )
    };
    #[cfg(not(windows))]
    let json = format!(
        "{{\n  \"username\": {},\n  \"password\": {},\n  \"auto_connect\": {}\n}}\n",
        json_escape(&creds.username),
        json_escape(&creds.password),
        creds.auto_connect
    );
    fs::write(path, json).map_err(|e| format!("Could not write {}: {e}", path.display()))
}

pub fn clear_credentials() -> Result<(), String> {
    #[cfg(windows)]
    {
        for (target, _) in wincred::enumerate_prefixed(WINCRED_PREFIX) {
            wincred::delete_target(&target);
        }
    }
    let path = credentials_path();
    if path.exists() {
        fs::remove_file(&path).map_err(|e| format!("Could not remove credentials: {e}"))?;
    }
    Ok(())
}

pub fn load_wantlist() -> Vec<WantItem> {
    load_wantlist_from(&wantlist_path())
}

pub fn load_wantlist_from(path: &Path) -> Vec<WantItem> {
    let Ok(raw) = fs::read_to_string(path) else {
        return Vec::new();
    };
    let Ok(val) = JsonVal::parse(&raw) else {
        return Vec::new();
    };
    let Some(arr) = val.as_arr() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (idx, item) in arr.iter().enumerate() {
        let Some(obj) = item.as_obj() else { continue };
        let Some(query) = obj.get("query").and_then(|v| v.as_str()).map(|s| s.trim().to_string()) else {
            continue;
        };
        if query.is_empty() {
            continue;
        }
        let id = obj
            .get("id")
            .and_then(|v| v.as_u64())
            .unwrap_or((idx as u64) + 1);
        let added_ms = obj.get("added_ms").and_then(|v| v.as_i64()).unwrap_or(0);
        let last_searched_ms = obj.get("last_searched_ms").and_then(|v| v.as_i64());
        let match_count = obj
            .get("match_count")
            .and_then(|v| v.as_u64())
            .unwrap_or(0) as usize;
        out.push(WantItem {
            id,
            query,
            added_ms,
            last_searched_ms,
            match_count,
        });
    }
    out
}

pub fn save_wantlist(items: &[WantItem]) -> Result<(), String> {
    save_wantlist_to(&wantlist_path(), items)
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn append_wantlist_query_to(path: &Path, query: &str) -> Result<bool, String> {
    let q = query.trim();
    if q.is_empty() {
        return Ok(false);
    }
    let mut items = load_wantlist_from(path);
    if items.iter().any(|w| w.query.eq_ignore_ascii_case(q)) {
        return Ok(false);
    }
    let next_id = items.iter().map(|w| w.id).max().unwrap_or(0) + 1;
    items.insert(
        0,
        WantItem {
            id: next_id,
            query: q.to_string(),
            added_ms: now_ms(),
            last_searched_ms: None,
            match_count: 0,
        },
    );
    save_wantlist_to(path, &items)?;
    Ok(true)
}

pub fn save_wantlist_to(path: &Path, items: &[WantItem]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Could not create config dir: {e}"))?;
    }
    let mut out = String::from("[\n");
    for (i, item) in items.iter().enumerate() {
        let last = item
            .last_searched_ms
            .map_or_else(|| "null".to_string(), |v| v.to_string());
        out.push_str(&format!(
            "  {{\"id\": {}, \"query\": {}, \"added_ms\": {}, \"last_searched_ms\": {}, \"match_count\": {}}}",
            item.id,
            json_escape(&item.query),
            item.added_ms,
            last,
            item.match_count
        ));
        if i + 1 < items.len() {
            out.push(',');
        }
        out.push('\n');
    }
    out.push_str("]\n");
    fs::write(path, out).map_err(|e| format!("Could not write {}: {e}", path.display()))
}

// ---------------------------------------------------------------------------
// Public Client State Types
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConnectionState {
    Disconnected,
    Connecting,
    Connected { username: String, listen_port: u16 },
    Error(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct SearchResult {
    pub id: u64,
    pub token: u32,
    pub username: String,
    pub filename: String,
    pub display_name: String,
    pub format: String,
    pub bitrate: Option<u32>,
    pub sample_rate: Option<u32>,
    pub bit_depth: Option<u32>,
    pub duration_secs: Option<u32>,
    pub vbr: bool,
    pub size: u64,
    pub slot_free: bool,
    pub avg_speed: u32,
    pub queue_len: u32,
}

impl SearchResult {
    /// Human-readable quality column ("1411 kbps", "320 kbps", "96 kHz / 24-bit", etc.).
    pub fn quality_text(&self) -> String {
        if let Some(br) = self.bitrate.filter(|&b| b > 0) {
            return format!("{br} kbps");
        }
        match (self.sample_rate, self.bit_depth) {
            (Some(sr), Some(bd)) if sr > 0 && bd > 0 => {
                format!("{:.1} kHz / {bd}-bit", sr as f64 / 1000.0)
            }
            _ => match self.format.as_str() {
                "FLAC" | "WAV" | "AIFF" => "Lossless".to_string(),
                _ => "-".to_string(),
            },
        }
    }

    pub fn length_text(&self) -> String {
        match self.duration_secs {
            Some(s) if s > 0 => format!("{}:{:02}", s / 60, s % 60),
            _ => "-".to_string(),
        }
    }

    pub fn size_text(&self) -> String {
        format!("{:.1} MB", self.size as f64 / 1_048_576.0)
    }

    pub fn speed_text(&self) -> String {
        if self.avg_speed == 0 {
            return "-".to_string();
        }
        let mb = self.avg_speed as f64 / 1_048_576.0;
        if mb >= 0.1 {
            format!("{mb:.1} MB/s")
        } else {
            format!("{} KB/s", (self.avg_speed / 1024).max(1))
        }
    }

    pub fn is_lossless(&self) -> bool {
        matches!(self.format.as_str(), "FLAC" | "WAV" | "AIFF" | "ALAC")
    }

    /// True if format/bitrate meets DJ quality baseline (lossless or >= 320 kbps).
    pub fn is_checked(&self) -> bool {
        self.is_lossless() || self.bitrate.unwrap_or(0) >= 320
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TransferStatus {
    Requested,
    Queued(u32),
    Downloading,
    Paused,
    Done(PathBuf),
    Failed(String),
}

impl TransferStatus {
    pub fn is_active(&self) -> bool {
        matches!(
            self,
            TransferStatus::Requested | TransferStatus::Queued(_) | TransferStatus::Downloading
        )
    }

    pub fn is_finished(&self) -> bool {
        matches!(self, TransferStatus::Done(_) | TransferStatus::Failed(_))
    }
}

#[derive(Clone, Debug)]
pub struct TransferItem {
    pub id: u64,
    pub username: String,
    pub remote_path: String,
    pub display_name: String,
    pub total_bytes: u64,
    pub downloaded_bytes: u64,
    pub speed_bps: f64,
    pub status: TransferStatus,
    pub inbox_dir: PathBuf,
    pub token: Option<u32>,
    pub pause_requested: bool,
    pub cancel_requested: bool,
}

impl TransferItem {
    pub fn progress_frac(&self) -> f32 {
        match self.status {
            TransferStatus::Done(_) => 1.0,
            _ if self.total_bytes == 0 => 0.0,
            _ => (self.downloaded_bytes as f64 / self.total_bytes as f64).clamp(0.0, 1.0) as f32,
        }
    }

    pub fn speed_text(&self) -> String {
        if !matches!(self.status, TransferStatus::Downloading) || self.speed_bps < 1024.0 {
            return "-".to_string();
        }
        let mb = self.speed_bps / 1_048_576.0;
        if mb >= 0.1 {
            format!("{mb:.1} MB/s")
        } else {
            format!("{:.0} KB/s", (self.speed_bps / 1024.0).max(1.0))
        }
    }

    pub fn status_label(&self) -> String {
        match &self.status {
            TransferStatus::Requested => "Connecting…".to_string(),
            TransferStatus::Queued(0) => "Queued".to_string(),
            TransferStatus::Queued(place) => format!("Queued (place {place})"),
            TransferStatus::Downloading => "Downloading".to_string(),
            TransferStatus::Paused => "Paused".to_string(),
            TransferStatus::Done(_) => "Done, in Inbox".to_string(),
            TransferStatus::Failed(reason) => format!("Failed: {reason}"),
        }
    }
}

#[derive(Clone, Debug)]
pub struct SoulseekSnapshot {
    pub status: ConnectionState,
    pub active_query: String,
    pub search_in_flight: bool,
    pub results: Vec<SearchResult>,
    pub transfers: Vec<TransferItem>,
    pub token_counts: HashMap<u32, usize>,
}

// ---------------------------------------------------------------------------
// Soulseek Client Singleton & Background Worker
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
enum PendingPeerOp {
    QueueUpload(String),
    PlaceInQueue(String),
}

struct Inner {
    status: ConnectionState,
    username: String,
    listen_port: u16,
    generation: u64,
    next_token: u32,
    next_id: u64,
    active_query: String,
    active_token: Option<u32>,
    search_started: Option<Instant>,
    results: Vec<SearchResult>,
    seen_result_keys: HashSet<(u32, String, String)>,
    token_counts: HashMap<u32, usize>,
    transfers: Vec<TransferItem>,
    server_tx: Option<mpsc::Sender<Vec<u8>>>,
    peer_writers: HashMap<String, mpsc::Sender<Vec<u8>>>,
    pending_peer_ops: HashMap<String, Vec<PendingPeerOp>>,
    connecting_peers: HashSet<String>,
    pierce_waiters: HashMap<u32, (String, String)>,
    peer_addr_waiters: HashMap<String, Vec<mpsc::Sender<Option<(Ipv4Addr, u16)>>>>,
    repaint_ctx: Option<egui::Context>,
    auto_paused_ids: HashSet<u64>,
    last_decks_pause: bool,
}

impl Inner {
    fn new() -> Self {
        Self {
            status: ConnectionState::Disconnected,
            username: String::new(),
            listen_port: 0,
            generation: 0,
            next_token: 1000,
            next_id: 1,
            active_query: String::new(),
            active_token: None,
            search_started: None,
            results: Vec::new(),
            seen_result_keys: HashSet::new(),
            token_counts: HashMap::new(),
            transfers: Vec::new(),
            server_tx: None,
            peer_writers: HashMap::new(),
            pending_peer_ops: HashMap::new(),
            connecting_peers: HashSet::new(),
            pierce_waiters: HashMap::new(),
            peer_addr_waiters: HashMap::new(),
            repaint_ctx: None,
            auto_paused_ids: HashSet::new(),
            last_decks_pause: false,
        }
    }

    fn alloc_token(&mut self) -> u32 {
        self.next_token = self.next_token.wrapping_add(1).max(1000);
        self.next_token
    }

    fn alloc_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    fn wake_ui(&self) {
        if let Some(ctx) = &self.repaint_ctx {
            ctx.request_repaint();
        }
    }
}

pub struct SoulseekClient {
    inner: Arc<Mutex<Inner>>,
}

static CLIENT: OnceLock<SoulseekClient> = OnceLock::new();

pub fn client() -> &'static SoulseekClient {
    CLIENT.get_or_init(|| SoulseekClient {
        inner: Arc::new(Mutex::new(Inner::new())),
    })
}

impl SoulseekClient {
    pub fn set_repaint_ctx(&self, ctx: &egui::Context) {
        if let Ok(mut g) = self.inner.lock() {
            if g.repaint_ctx.is_none() {
                g.repaint_ctx = Some(ctx.clone());
            }
        }
    }

    pub fn snapshot(&self) -> SoulseekSnapshot {
        let g = self.inner.lock().unwrap();
        let search_in_flight = g
            .search_started
            .is_some_and(|t| t.elapsed() < Duration::from_secs(12));
        SoulseekSnapshot {
            status: g.status.clone(),
            active_query: g.active_query.clone(),
            search_in_flight,
            results: g.results.clone(),
            transfers: g.transfers.clone(),
            token_counts: g.token_counts.clone(),
        }
    }

    /// Connects to `server.slsknet.org:2242` asynchronously and logs in with inline MD5 auth.
    pub fn connect(&self, username: &str, password: &str) {
        self.connect_to(DEFAULT_HOST, DEFAULT_PORT, username, password);
    }

    pub fn connect_to(&self, host: &str, port: u16, username: &str, password: &str) {
        let user = username.trim().to_string();
        let pass = password.to_string();
        if user.is_empty() || pass.is_empty() {
            let mut g = self.inner.lock().unwrap();
            g.status = ConnectionState::Error("Enter both username and password".to_string());
            g.wake_ui();
            return;
        }
        let gen_id = {
            let mut g = self.inner.lock().unwrap();
            g.generation += 1;
            g.server_tx = None;
            g.peer_writers.clear();
            g.connecting_peers.clear();
            g.pierce_waiters.clear();
            g.peer_addr_waiters.clear();
            g.username = user.clone();
            g.status = ConnectionState::Connecting;
            g.wake_ui();
            g.generation
        };
        let inner = self.inner.clone();
        let host = host.to_string();
        std::thread::Builder::new()
            .name("slsk-server".into())
            .spawn(move || run_server_session(inner, gen_id, host, port, user, pass))
            .ok();
    }

    pub fn disconnect(&self) {
        let mut g = self.inner.lock().unwrap();
        g.generation += 1;
        g.server_tx = None;
        g.peer_writers.clear();
        g.pending_peer_ops.clear();
        g.connecting_peers.clear();
        g.pierce_waiters.clear();
        g.peer_addr_waiters.clear();
        g.status = ConnectionState::Disconnected;
        g.wake_ui();
    }

    /// Sends a live `FileSearch` to the Soulseek server and clears previous results.
    pub fn search(&self, query: &str) -> Result<u32, String> {
        let q = query.trim().to_string();
        if q.is_empty() {
            return Err("Enter a search query".into());
        }
        let (tx, token) = {
            let mut g = self.inner.lock().unwrap();
            if !matches!(g.status, ConnectionState::Connected { .. }) {
                return Err("Connect to Soulseek first".into());
            }
            let Some(tx) = g.server_tx.clone() else {
                return Err("Soulseek connection not ready".into());
            };
            let token = g.alloc_token();
            g.active_query = q.clone();
            g.active_token = Some(token);
            g.search_started = Some(Instant::now());
            g.results.clear();
            g.seen_result_keys.clear();
            g.token_counts.insert(token, 0);
            g.wake_ui();
            (tx, token)
        };
        let pkt = encode_file_search(token, &q);
        tx.send(pkt)
            .map_err(|_| "Soulseek server channel closed".to_string())?;
        Ok(token)
    }

    /// Sends a background `FileSearch` tagged to a token without clearing existing results
    /// (used by "Search all missing" to count want-list matches).
    pub fn search_background(&self, query: &str) -> Result<u32, String> {
        let q = query.trim().to_string();
        if q.is_empty() {
            return Err("Empty query".into());
        }
        let (tx, token) = {
            let mut g = self.inner.lock().unwrap();
            if !matches!(g.status, ConnectionState::Connected { .. }) {
                return Err("Connect to Soulseek first".into());
            }
            let Some(tx) = g.server_tx.clone() else {
                return Err("Soulseek connection not ready".into());
            };
            let token = g.alloc_token();
            g.token_counts.insert(token, 0);
            (tx, token)
        };
        let pkt = encode_file_search(token, &q);
        tx.send(pkt)
            .map_err(|_| "Soulseek server channel closed".to_string())?;
        Ok(token)
    }

    /// Queues a download from a peer into `inbox_dir`.
    pub fn download(&self, result: &SearchResult, inbox_dir: PathBuf) -> Result<u64, String> {
        let (id, need_connect) = {
            let mut g = self.inner.lock().unwrap();
            if !matches!(g.status, ConnectionState::Connected { .. }) {
                return Err("Connect to Soulseek first".into());
            }
            if let Some(existing) = g.transfers.iter().find(|t| {
                t.username == result.username
                    && t.remote_path == result.filename
                    && t.status.is_active()
            }) {
                return Ok(existing.id);
            }
            let id = g.alloc_id();
            g.transfers.insert(
                0,
                TransferItem {
                    id,
                    username: result.username.clone(),
                    remote_path: result.filename.clone(),
                    display_name: result.display_name.clone(),
                    total_bytes: result.size,
                    downloaded_bytes: 0,
                    speed_bps: 0.0,
                    status: TransferStatus::Requested,
                    inbox_dir,
                    token: None,
                    pause_requested: false,
                    cancel_requested: false,
                },
            );
            let need = queue_peer_op_locked(
                &mut g,
                &result.username,
                PendingPeerOp::QueueUpload(result.filename.clone()),
            );
            g.wake_ui();
            (id, need)
        };
        if let Some((gen_id, peer_user)) = need_connect {
            spawn_peer_connect(self.inner.clone(), gen_id, peer_user, "P".to_string());
        }
        Ok(id)
    }

    pub fn pause_transfer(&self, id: u64) {
        let mut g = self.inner.lock().unwrap();
        if let Some(t) = g.transfers.iter_mut().find(|t| t.id == id) {
            t.pause_requested = true;
            if matches!(
                t.status,
                TransferStatus::Requested | TransferStatus::Queued(_)
            ) {
                t.status = TransferStatus::Paused;
                t.speed_bps = 0.0;
            }
            g.auto_paused_ids.remove(&id);
            g.wake_ui();
        }
    }

    pub fn resume_transfer(&self, id: u64) {
        let need_connect = {
            let mut g = self.inner.lock().unwrap();
            let Some(idx) = g.transfers.iter().position(|t| t.id == id) else {
                return;
            };
            g.auto_paused_ids.remove(&id);
            let user = g.transfers[idx].username.clone();
            let path = g.transfers[idx].remote_path.clone();
            g.transfers[idx].pause_requested = false;
            g.transfers[idx].cancel_requested = false;
            g.transfers[idx].status = TransferStatus::Requested;
            g.transfers[idx].speed_bps = 0.0;
            let need = queue_peer_op_locked(&mut g, &user, PendingPeerOp::QueueUpload(path));
            g.wake_ui();
            need
        };
        if let Some((gen_id, peer_user)) = need_connect {
            spawn_peer_connect(self.inner.clone(), gen_id, peer_user, "P".to_string());
        }
    }

    pub fn cancel_transfer(&self, id: u64) {
        let mut remove_part: Option<PathBuf> = None;
        {
            let mut g = self.inner.lock().unwrap();
            if let Some(t) = g.transfers.iter_mut().find(|t| t.id == id) {
                t.cancel_requested = true;
                if !matches!(t.status, TransferStatus::Downloading) {
                    remove_part = Some(part_path_for(&t.inbox_dir, &t.display_name));
                    t.status = TransferStatus::Failed("Cancelled".to_string());
                    t.speed_bps = 0.0;
                }
            }
            g.wake_ui();
        }
        if let Some(part) = remove_part {
            let _ = fs::remove_file(part);
        }
    }

    pub fn remove_transfer(&self, id: u64) {
        let mut g = self.inner.lock().unwrap();
        g.transfers.retain(|t| t.id != id);
        g.wake_ui();
    }

    pub fn pause_all(&self) {
        let mut g = self.inner.lock().unwrap();
        let mut paused_ids = Vec::new();
        for t in &mut g.transfers {
            if t.status.is_active() {
                paused_ids.push(t.id);
                t.pause_requested = true;
                if matches!(
                    t.status,
                    TransferStatus::Requested | TransferStatus::Queued(_)
                ) {
                    t.status = TransferStatus::Paused;
                    t.speed_bps = 0.0;
                }
            }
        }
        for id in paused_ids {
            g.auto_paused_ids.remove(&id);
        }
        g.wake_ui();
    }

    /// NB-006: pauses active Soulseek transfers while DECKS is playing live and
    /// resumes only transfers paused by this guard once DECKS stops playing.
    pub fn sync_decks_playback_pause(&self, decks_playing: bool) {
        let to_resume: Vec<u64> = {
            let mut g = self.inner.lock().unwrap();
            if g.last_decks_pause == decks_playing && (!decks_playing || g.transfers.iter().all(|t| !t.status.is_active())) {
                return;
            }
            g.last_decks_pause = decks_playing;
            if decks_playing {
                let mut paused_any = false;
                let mut ids = Vec::new();
                for t in &mut g.transfers {
                    if t.status.is_active() {
                        ids.push(t.id);
                        t.pause_requested = true;
                        if matches!(
                            t.status,
                            TransferStatus::Requested | TransferStatus::Queued(_)
                        ) {
                            t.status = TransferStatus::Paused;
                            t.speed_bps = 0.0;
                        }
                        paused_any = true;
                    }
                }
                for id in ids {
                    g.auto_paused_ids.insert(id);
                }
                if paused_any {
                    g.wake_ui();
                }
                Vec::new()
            } else {
                g.auto_paused_ids.drain().collect()
            }
        };
        for id in to_resume {
            let still_paused = {
                let g = self.inner.lock().unwrap();
                g.transfers.iter().any(|t| {
                    t.id == id
                        && (t.pause_requested || matches!(t.status, TransferStatus::Paused))
                        && !t.status.is_finished()
                })
            };
            if still_paused {
                self.resume_transfer(id);
            }
        }
    }

    pub fn clear_finished(&self) {
        let mut g = self.inner.lock().unwrap();
        g.transfers.retain(|t| !t.status.is_finished());
        g.wake_ui();
    }
}

fn queue_peer_op_locked(
    g: &mut Inner,
    peer_user: &str,
    op: PendingPeerOp,
) -> Option<(u64, String)> {
    if let Some(writer) = g.peer_writers.get(peer_user) {
        let pkt = encode_peer_op(&op);
        if writer.send(pkt).is_ok() {
            return None;
        }
        g.peer_writers.remove(peer_user);
    }
    g.pending_peer_ops
        .entry(peer_user.to_string())
        .or_default()
        .push(op);
    if g.connecting_peers.insert(peer_user.to_string()) {
        Some((g.generation, peer_user.to_string()))
    } else {
        None
    }
}

fn encode_peer_op(op: &PendingPeerOp) -> Vec<u8> {
    match op {
        PendingPeerOp::QueueUpload(path) => {
            let mut w = PacketWriter::new();
            w.write_u32(PEER_QUEUE_UPLOAD);
            w.write_str(path);
            w.finish()
        }
        PendingPeerOp::PlaceInQueue(path) => {
            let mut w = PacketWriter::new();
            w.write_u32(PEER_PLACE_IN_QUEUE_REQUEST);
            w.write_str(path);
            w.finish()
        }
    }
}

// ---------------------------------------------------------------------------
// Server Session & Listener Loop
// ---------------------------------------------------------------------------

fn bind_peer_listener() -> Result<(TcpListener, u16), String> {
    let bind_ip = if crate::lan_peers::loopback_only() { "127.0.0.1" } else { "0.0.0.0" };
    for port in 2234..=2241 {
        if let Ok(l) = TcpListener::bind((bind_ip, port)) {
            return Ok((l, port));
        }
    }
    let l = TcpListener::bind((bind_ip, 0))
        .map_err(|e| format!("Could not bind peer listener: {e}"))?;
    let port = l
        .local_addr()
        .map_err(|e| format!("Could not read listener port: {e}"))?
        .port();
    Ok((l, port))
}

fn run_server_session(
    inner: Arc<Mutex<Inner>>,
    gen_id: u64,
    host: String,
    port: u16,
    username: String,
    password: String,
) {
    let listener = match bind_peer_listener() {
        Ok(l) => l,
        Err(e) => {
            set_error_if_gen(&inner, gen_id, e);
            return;
        }
    };
    let (tcp_listener, listen_port) = listener;

    let stream = match connect_host(&host, port, Duration::from_secs(10)) {
        Ok(s) => s,
        Err(e) => {
            set_error_if_gen(&inner, gen_id, e);
            return;
        }
    };
    let _ = stream.set_read_timeout(Some(Duration::from_secs(15)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));

    let mut reader_stream = match stream.try_clone() {
        Ok(s) => s,
        Err(e) => {
            set_error_if_gen(&inner, gen_id, format!("Socket clone failed: {e}"));
            return;
        }
    };
    let mut writer_stream = stream;

    // Send Login (code 1)
    let login_pkt = encode_login(&username, &password);
    if let Err(e) = writer_stream.write_all(&login_pkt) {
        set_error_if_gen(&inner, gen_id, format!("Login send failed: {e}"));
        return;
    }

    // Read Login response
    let login_reply = match read_framed_packet(&mut reader_stream) {
        Ok(Some(p)) => p,
        Ok(None) => {
            set_error_if_gen(
                &inner,
                gen_id,
                "Server closed connection during login".to_string(),
            );
            return;
        }
        Err(e) => {
            set_error_if_gen(&inner, gen_id, format!("Login read failed: {e}"));
            return;
        }
    };

    if let Err(reason) = parse_login_response(&login_reply) {
        set_error_if_gen(&inner, gen_id, reason);
        return;
    }

    // Check if superseded while connecting
    if !is_current_gen(&inner, gen_id) {
        return;
    }

    // Send post-login initialization: SetWaitPort, SetStatus(Online), SharedFoldersFiles(0,0), HaveNoParent(1)
    let init_packets = [
        encode_set_wait_port(listen_port as u32),
        encode_set_status(2),
        encode_shared_folders_files(0, 0),
        encode_have_no_parent(true),
    ];
    for pkt in init_packets {
        if let Err(e) = writer_stream.write_all(&pkt) {
            set_error_if_gen(&inner, gen_id, format!("Init send failed: {e}"));
            return;
        }
    }

    let (tx, rx) = mpsc::channel::<Vec<u8>>();
    {
        let mut g = inner.lock().unwrap();
        if g.generation != gen_id {
            return;
        }
        g.listen_port = listen_port;
        g.server_tx = Some(tx.clone());
        g.status = ConnectionState::Connected {
            username: username.clone(),
            listen_port,
        };
        g.wake_ui();
    }

    // Spawn incoming peer listener thread
    {
        let inner_l = inner.clone();
        std::thread::Builder::new()
            .name("slsk-listener".into())
            .spawn(move || run_peer_listener(inner_l, gen_id, tcp_listener))
            .ok();
    }

    // Spawn server writer + periodic ping thread
    {
        let inner_w = inner.clone();
        std::thread::Builder::new()
            .name("slsk-server-tx".into())
            .spawn(move || {
                let mut last_ping = Instant::now();
                while is_current_gen(&inner_w, gen_id) {
                    match rx.recv_timeout(Duration::from_secs(5)) {
                        Ok(pkt) => {
                            if writer_stream.write_all(&pkt).is_err() {
                                break;
                            }
                            last_ping = Instant::now();
                        }
                        Err(mpsc::RecvTimeoutError::Timeout) => {
                            if last_ping.elapsed() >= Duration::from_secs(45) {
                                let ping = encode_ping();
                                if writer_stream.write_all(&ping).is_err() {
                                    break;
                                }
                                last_ping = Instant::now();
                            }
                        }
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    }
                }
            })
            .ok();
    }

    // Server reader loop
    let _ = reader_stream.set_read_timeout(Some(Duration::from_secs(90)));
    while is_current_gen(&inner, gen_id) {
        match read_framed_packet(&mut reader_stream) {
            Ok(Some(payload)) => handle_server_packet(&inner, gen_id, &payload),
            Ok(None) => {
                set_error_if_gen(&inner, gen_id, "Disconnected by server".to_string());
                break;
            }
            Err(e) if is_timeout_err(&e) => continue,
            Err(e) => {
                set_error_if_gen(&inner, gen_id, format!("Server error: {e}"));
                break;
            }
        }
    }
}

fn connect_host(host: &str, port: u16, timeout: Duration) -> Result<TcpStream, String> {
    use std::net::ToSocketAddrs;
    let addrs: Vec<SocketAddr> = (host, port)
        .to_socket_addrs()
        .map_err(|e| format!("DNS lookup failed for {host}:{port}: {e}"))?
        .collect();
    if addrs.is_empty() {
        return Err(format!("No addresses resolved for {host}:{port}"));
    }
    let mut last_err = String::new();
    for addr in addrs {
        match TcpStream::connect_timeout(&addr, timeout) {
            Ok(s) => return Ok(s),
            Err(e) => last_err = e.to_string(),
        }
    }
    Err(format!("Could not connect to {host}:{port}: {last_err}"))
}

fn is_current_gen(inner: &Arc<Mutex<Inner>>, gen_id: u64) -> bool {
    inner.lock().is_ok_and(|g| g.generation == gen_id)
}

fn set_error_if_gen(inner: &Arc<Mutex<Inner>>, gen_id: u64, msg: String) {
    if let Ok(mut g) = inner.lock() {
        if g.generation == gen_id {
            g.server_tx = None;
            g.status = ConnectionState::Error(msg);
            g.wake_ui();
        }
    }
}

fn is_timeout_err(msg: &str) -> bool {
    msg.contains("timed out") || msg.contains("10060") || msg.contains("WouldBlock")
}

fn handle_server_packet(inner: &Arc<Mutex<Inner>>, gen_id: u64, payload: &[u8]) {
    let mut r = PacketReader::new(payload);
    let Some(code) = r.read_u32() else { return };
    match code {
        MSG_GET_PEER_ADDRESS => {
            let (Some(user), Some(ip_raw), Some(port)) =
                (r.read_str(), r.read_u32(), r.read_u32())
            else {
                return;
            };
            let ip = Ipv4Addr::from(ip_raw);
            let waiters = {
                let mut g = inner.lock().unwrap();
                g.peer_addr_waiters.remove(&user)
            };
            if let Some(list) = waiters {
                let addr = if ip_raw != 0 && port > 0 && port <= 65535 {
                    Some((ip, port as u16))
                } else {
                    None
                };
                for w in list {
                    let _ = w.send(addr);
                }
            }
        }
        MSG_CONNECT_TO_PEER => {
            let (Some(user), Some(conn_type), Some(ip_raw), Some(port), Some(token)) = (
                r.read_str(),
                r.read_str(),
                r.read_u32(),
                r.read_u32(),
                r.read_u32(),
            ) else {
                return;
            };
            if ip_raw == 0 || port == 0 || port > 65535 {
                return;
            }
            let ip = Ipv4Addr::from(ip_raw);
            let inner_c = inner.clone();
            std::thread::Builder::new()
                .name("slsk-c2p".into())
                .spawn(move || {
                    let addr = SocketAddr::from((ip, port as u16));
                    let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_secs(6))
                    else {
                        return;
                    };
                    let pkt = encode_pierce_firewall(token);
                    if stream.write_all(&pkt).is_err() {
                        return;
                    }
                    match conn_type.as_str() {
                        "P" => handle_peer_stream(inner_c, gen_id, stream, user),
                        "F" => handle_file_stream(inner_c, gen_id, stream, Some(user)),
                        _ => {}
                    }
                })
                .ok();
        }
        MSG_CANT_CONNECT_TO_PEER => {
            let (Some(token), Some(user)) = (r.read_u32(), r.read_str()) else {
                return;
            };
            let mut g = inner.lock().unwrap();
            g.pierce_waiters.remove(&token);
            g.connecting_peers.remove(&user);
            g.pending_peer_ops.remove(&user);
            for t in &mut g.transfers {
                if t.username == user && t.status.is_active() {
                    t.status = TransferStatus::Failed("Could not reach peer".to_string());
                    t.speed_bps = 0.0;
                }
            }
            g.wake_ui();
        }
        _ => {}
    }
}

fn run_peer_listener(inner: Arc<Mutex<Inner>>, gen_id: u64, listener: TcpListener) {
    let _ = listener.set_nonblocking(false);
    for conn in listener.incoming() {
        if !is_current_gen(&inner, gen_id) {
            break;
        }
        let Ok(stream) = conn else { continue };
        let inner_c = inner.clone();
        std::thread::Builder::new()
            .name("slsk-in".into())
            .spawn(move || handle_incoming_peer(inner_c, gen_id, stream))
            .ok();
    }
}

fn handle_incoming_peer(inner: Arc<Mutex<Inner>>, gen_id: u64, mut stream: TcpStream) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(12)));
    let Ok(Some(payload)) = read_framed_packet(&mut stream) else {
        return;
    };
    let mut r = PacketReader::new(&payload);
    let Some(code) = r.read_u8() else { return };
    match code {
        PEER_INIT_PEER => {
            let (Some(user), Some(conn_type)) = (r.read_str(), r.read_str()) else {
                return;
            };
            match conn_type.as_str() {
                "P" => handle_peer_stream(inner, gen_id, stream, user),
                "F" => handle_file_stream(inner, gen_id, stream, Some(user)),
                _ => {}
            }
        }
        PEER_INIT_PIERCE_FIREWALL => {
            let Some(token) = r.read_u32() else { return };
            let found = {
                let mut g = inner.lock().unwrap();
                g.pierce_waiters.remove(&token)
            };
            if let Some((user, conn_type)) = found {
                match conn_type.as_str() {
                    "P" => handle_peer_stream(inner, gen_id, stream, user),
                    "F" => handle_file_stream(inner, gen_id, stream, Some(user)),
                    _ => {}
                }
            }
        }
        _ => {}
    }
}

fn spawn_peer_connect(
    inner: Arc<Mutex<Inner>>,
    gen_id: u64,
    peer_user: String,
    conn_type: String,
) {
    std::thread::Builder::new()
        .name("slsk-peer-conn".into())
        .spawn(move || {
            let (server_tx, our_user, addr_rx) = {
                let mut g = inner.lock().unwrap();
                if g.generation != gen_id {
                    return;
                }
                let Some(tx) = g.server_tx.clone() else {
                    g.connecting_peers.remove(&peer_user);
                    return;
                };
                let (atx, arx) = mpsc::channel();
                g.peer_addr_waiters
                    .entry(peer_user.clone())
                    .or_default()
                    .push(atx);
                (tx, g.username.clone(), arx)
            };

            let _ = server_tx.send(encode_get_peer_address(&peer_user));

            let direct_stream = if let Ok(Some((ip, port))) =
                addr_rx.recv_timeout(Duration::from_secs(4))
            {
                let mut w = PacketWriter::new();
                w.write_u8(PEER_INIT_PEER);
                w.write_str(&our_user);
                w.write_str(&conn_type);
                w.write_u32(0);
                let init_pkt = w.finish();
                match TcpStream::connect_timeout(&SocketAddr::from((ip, port)), Duration::from_secs(5))
                {
                    Ok(mut s) => {
                        if s.write_all(&init_pkt).is_ok() {
                            Some(s)
                        } else {
                            None
                        }
                    }
                    Err(_) => None,
                }
            } else {
                None
            };

            if let Some(stream) = direct_stream {
                if conn_type == "P" {
                    handle_peer_stream(inner, gen_id, stream, peer_user);
                } else if conn_type == "F" {
                    handle_file_stream(inner, gen_id, stream, Some(peer_user));
                }
                return;
            }

            // Fallback: ask server to relay ConnectToPeer so peer connects to our listener with PierceFirewall
            let token = {
                let mut g = inner.lock().unwrap();
                if g.generation != gen_id {
                    return;
                }
                let t = g.alloc_token();
                g.pierce_waiters
                    .insert(t, (peer_user.clone(), conn_type.clone()));
                t
            };
            let _ = server_tx.send(encode_connect_to_peer(token, &peer_user, &conn_type));

            // Timeout cleanup if peer never connects back
            std::thread::sleep(Duration::from_secs(12));
            let mut g = inner.lock().unwrap();
            if g.generation == gen_id && g.pierce_waiters.remove(&token).is_some() {
                g.connecting_peers.remove(&peer_user);
                if g.pending_peer_ops.remove(&peer_user).is_some() {
                    for t in &mut g.transfers {
                        if t.username == peer_user && matches!(t.status, TransferStatus::Requested) {
                            t.status = TransferStatus::Failed("Peer unreachable".to_string());
                        }
                    }
                    g.wake_ui();
                }
            }
        })
        .ok();
}

fn handle_peer_stream(
    inner: Arc<Mutex<Inner>>,
    gen_id: u64,
    stream: TcpStream,
    peer_user: String,
) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));
    let Ok(mut reader_stream) = stream.try_clone() else {
        return;
    };
    let mut writer_stream = stream;

    let (tx, rx) = mpsc::channel::<Vec<u8>>();
    let pending_ops = {
        let mut g = inner.lock().unwrap();
        if g.generation != gen_id {
            return;
        }
        g.connecting_peers.remove(&peer_user);
        g.peer_writers.insert(peer_user.clone(), tx.clone());
        g.pending_peer_ops.remove(&peer_user).unwrap_or_default()
    };

    for op in pending_ops {
        let _ = tx.send(encode_peer_op(&op));
    }

    // Writer thread for this peer
    {
        let inner_w = inner.clone();
        let peer_w = peer_user.clone();
        std::thread::Builder::new()
            .name("slsk-peer-tx".into())
            .spawn(move || {
                while is_current_gen(&inner_w, gen_id) {
                    match rx.recv_timeout(Duration::from_secs(10)) {
                        Ok(pkt) => {
                            if writer_stream.write_all(&pkt).is_err() {
                                break;
                            }
                        }
                        Err(mpsc::RecvTimeoutError::Timeout) => continue,
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    }
                }
                if let Ok(mut g) = inner_w.lock() {
                    g.peer_writers.remove(&peer_w);
                }
            })
            .ok();
    }

    // Periodically poll queue position while we have queued transfers with this peer
    let mut last_queue_poll = Instant::now();
    while is_current_gen(&inner, gen_id) {
        match read_framed_packet(&mut reader_stream) {
            Ok(Some(payload)) => {
                handle_peer_message(&inner, gen_id, &peer_user, &tx, &payload);
            }
            Ok(None) => break,
            Err(e) if is_timeout_err(&e) => {
                let queued_paths: Vec<String> = {
                    let g = inner.lock().unwrap();
                    g.transfers
                        .iter()
                        .filter(|t| {
                            t.username == peer_user
                                && matches!(t.status, TransferStatus::Queued(_))
                        })
                        .map(|t| t.remote_path.clone())
                        .collect()
                };
                if queued_paths.is_empty() {
                    break;
                }
                if last_queue_poll.elapsed() >= Duration::from_secs(20) {
                    last_queue_poll = Instant::now();
                    for path in queued_paths {
                        let _ = tx.send(encode_peer_op(&PendingPeerOp::PlaceInQueue(path)));
                    }
                }
            }
            Err(_) => break,
        }
    }

    let mut g = inner.lock().unwrap();
    g.peer_writers.remove(&peer_user);
}

fn handle_peer_message(
    inner: &Arc<Mutex<Inner>>,
    gen_id: u64,
    peer_user: &str,
    peer_tx: &mpsc::Sender<Vec<u8>>,
    payload: &[u8],
) {
    let mut r = PacketReader::new(payload);
    let Some(code) = r.read_u32() else { return };
    match code {
        PEER_SEARCH_REPLY => {
            let compressed = r.rest();
            let Ok(raw) = zlib_decompress(compressed) else {
                return;
            };
            let Ok((reply_user, token, mut parsed)) = parse_search_reply(&raw) else {
                return;
            };
            let mut g = inner.lock().unwrap();
            if g.generation != gen_id {
                return;
            }
            let added_count = parsed.len();
            if let Some(cnt) = g.token_counts.get_mut(&token) {
                *cnt += added_count;
            }
            if g.active_token == Some(token) {
                for mut item in parsed.drain(..) {
                    if item.username.is_empty() {
                        item.username = if reply_user.is_empty() {
                            peer_user.to_string()
                        } else {
                            reply_user.clone()
                        };
                    }
                    let key = (token, item.username.clone(), item.filename.clone());
                    if g.seen_result_keys.insert(key) {
                        item.id = g.alloc_id();
                        g.results.push(item);
                    }
                }
                g.wake_ui();
            } else {
                g.wake_ui();
            }
        }
        PEER_TRANSFER_REQUEST => {
            let (Some(direction), Some(token), Some(filename)) =
                (r.read_u32(), r.read_u32(), r.read_str())
            else {
                return;
            };
            if direction != 1 {
                // We only accept uploads from peer to us (direction == 1)
                let _ = peer_tx.send(encode_transfer_response(token, false, Some("Sharing disabled")));
                return;
            }
            let filesize = r.read_u64().unwrap_or(0);
            let accept = {
                let mut g = inner.lock().unwrap();
                if let Some(t) = find_matching_transfer_mut(&mut g.transfers, peer_user, &filename) {
                    if t.pause_requested || t.cancel_requested {
                        false
                    } else {
                        t.token = Some(token);
                        if filesize > 0 {
                            t.total_bytes = filesize;
                        }
                        true
                    }
                } else {
                    false
                }
            };
            let pkt = if accept {
                encode_transfer_response(token, true, None)
            } else {
                encode_transfer_response(token, false, Some("Cancelled"))
            };
            let _ = peer_tx.send(pkt);
        }
        PEER_PLACE_IN_QUEUE_REPLY => {
            let (Some(filename), Some(place)) = (r.read_str(), r.read_u32()) else {
                return;
            };
            let mut g = inner.lock().unwrap();
            if let Some(t) = find_matching_transfer_mut(&mut g.transfers, peer_user, &filename) {
                if !t.pause_requested && !t.cancel_requested && !matches!(t.status, TransferStatus::Downloading | TransferStatus::Done(_)) {
                    t.status = TransferStatus::Queued(place);
                    g.wake_ui();
                }
            }
        }
        PEER_UPLOAD_FAILED => {
            let Some(filename) = r.read_str() else { return };
            let mut g = inner.lock().unwrap();
            if let Some(t) = find_matching_transfer_mut(&mut g.transfers, peer_user, &filename) {
                if !matches!(t.status, TransferStatus::Done(_)) {
                    t.status = TransferStatus::Failed("Upload failed".to_string());
                    t.speed_bps = 0.0;
                    g.wake_ui();
                }
            }
        }
        PEER_UPLOAD_DENIED => {
            let Some(filename) = r.read_str() else { return };
            let reason = r.read_str().unwrap_or_else(|| "Denied".to_string());
            let mut g = inner.lock().unwrap();
            if let Some(t) = find_matching_transfer_mut(&mut g.transfers, peer_user, &filename) {
                if !matches!(t.status, TransferStatus::Done(_)) {
                    t.status = TransferStatus::Failed(reason);
                    t.speed_bps = 0.0;
                    g.wake_ui();
                }
            }
        }
        _ => {}
    }
}

fn find_matching_transfer_mut<'a>(
    transfers: &'a mut [TransferItem],
    peer_user: &str,
    filename: &str,
) -> Option<&'a mut TransferItem> {
    if let Some(idx) = transfers.iter().position(|t| {
        t.username == peer_user && t.remote_path == filename && !t.status.is_finished()
    }) {
        return Some(&mut transfers[idx]);
    }
    let norm = filename.replace('\\', "/");
    transfers.iter_mut().find(|t| {
        t.username == peer_user
            && !t.status.is_finished()
            && t.remote_path.replace('\\', "/") == norm
    })
}

fn handle_file_stream(
    inner: Arc<Mutex<Inner>>,
    gen_id: u64,
    mut stream: TcpStream,
    peer_user: Option<String>,
) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(15)));

    // Uploader sends raw 4-byte LE transfer_token first
    let mut tok_buf = [0u8; 4];
    if stream.read_exact(&mut tok_buf).is_err() {
        return;
    }
    let transfer_token = u32::from_le_bytes(tok_buf);

    let setup = {
        let mut g = inner.lock().unwrap();
        if g.generation != gen_id {
            return;
        }
        let pos = g
            .transfers
            .iter()
            .position(|t| t.token == Some(transfer_token) && !t.status.is_finished())
            .or_else(|| {
                peer_user.as_ref().and_then(|u| {
                    g.transfers.iter().position(|t| {
                        &t.username == u
                            && !t.status.is_finished()
                            && matches!(
                                t.status,
                                TransferStatus::Requested | TransferStatus::Queued(_)
                            )
                    })
                })
            });
        let Some(idx) = pos else {
            return;
        };
        let t = &mut g.transfers[idx];
        if t.pause_requested || t.cancel_requested {
            return;
        }
        let inbox_dir = t.inbox_dir.clone();
        let display_name = t.display_name.clone();
        let total_bytes = t.total_bytes;
        let part_path = part_path_for(&inbox_dir, &display_name);
        let resume_offset = fs::metadata(&part_path).map_or(0, |m| {
            let len = m.len();
            if total_bytes > 0 && len < total_bytes {
                len
            } else {
                0
            }
        });
        t.status = TransferStatus::Downloading;
        t.downloaded_bytes = resume_offset;
        t.speed_bps = 0.0;
        let id = t.id;
        g.wake_ui();
        (id, inbox_dir, display_name, total_bytes, part_path, resume_offset)
    };

    let (id, inbox_dir, display_name, total_bytes, part_path, resume_offset) = setup;
    if let Err(e) = fs::create_dir_all(&inbox_dir) {
        fail_transfer(&inner, id, format!("Inbox error: {e}"));
        return;
    }

    let mut file = match if resume_offset > 0 {
        OpenOptions::new().create(true).append(true).open(&part_path)
    } else {
        File::create(&part_path)
    } {
        Ok(f) => f,
        Err(e) => {
            fail_transfer(&inner, id, format!("File error: {e}"));
            return;
        }
    };

    // Downloader sends 8-byte LE start offset
    if let Err(e) = stream.write_all(&resume_offset.to_le_bytes()) {
        fail_transfer(&inner, id, format!("Offset send error: {e}"));
        return;
    }

    let mut buf = vec![0u8; 64 * 1024];
    let mut downloaded = resume_offset;
    let mut window_bytes = 0u64;
    let mut window_start = Instant::now();
    let mut last_ui = Instant::now();
    let mut ema_speed = 0.0_f64;

    loop {
        if !is_current_gen(&inner, gen_id) {
            return;
        }
        let (paused, canceled) = {
            let g = inner.lock().unwrap();
            match g.transfers.iter().find(|t| t.id == id) {
                Some(t) => (t.pause_requested, t.cancel_requested),
                None => (false, true),
            }
        };
        if canceled {
            drop(file);
            let _ = fs::remove_file(&part_path);
            let mut g = inner.lock().unwrap();
            if let Some(t) = g.transfers.iter_mut().find(|t| t.id == id) {
                t.status = TransferStatus::Failed("Cancelled".to_string());
                t.speed_bps = 0.0;
            }
            g.wake_ui();
            return;
        }
        if paused {
            let _ = file.flush();
            let mut g = inner.lock().unwrap();
            if let Some(t) = g.transfers.iter_mut().find(|t| t.id == id) {
                t.status = TransferStatus::Paused;
                t.downloaded_bytes = downloaded;
                t.speed_bps = 0.0;
            }
            g.wake_ui();
            return;
        }

        let to_read = if total_bytes > 0 {
            let rem = total_bytes.saturating_sub(downloaded);
            if rem == 0 {
                break;
            }
            (rem as usize).min(buf.len())
        } else {
            buf.len()
        };

        match stream.read(&mut buf[..to_read]) {
            Ok(0) => break,
            Ok(n) => {
                if let Err(e) = file.write_all(&buf[..n]) {
                    fail_transfer(&inner, id, format!("Disk write error: {e}"));
                    return;
                }
                downloaded += n as u64;
                window_bytes += n as u64;

                let elapsed = window_start.elapsed().as_secs_f64();
                if elapsed >= 0.4 {
                    let inst = window_bytes as f64 / elapsed;
                    ema_speed = if ema_speed == 0.0 {
                        inst
                    } else {
                        ema_speed * 0.65 + inst * 0.35
                    };
                    window_bytes = 0;
                    window_start = Instant::now();
                }

                if last_ui.elapsed() >= Duration::from_millis(120) || (total_bytes > 0 && downloaded >= total_bytes) {
                    last_ui = Instant::now();
                    let mut g = inner.lock().unwrap();
                    if let Some(t) = g.transfers.iter_mut().find(|t| t.id == id) {
                        t.downloaded_bytes = downloaded;
                        t.speed_bps = ema_speed;
                    }
                    g.wake_ui();
                }

                if total_bytes > 0 && downloaded >= total_bytes {
                    break;
                }
            }
            Err(e) if is_timeout_err(&e.to_string()) => {
                fail_transfer(&inner, id, "Transfer timed out".to_string());
                return;
            }
            Err(e) => {
                fail_transfer(&inner, id, format!("Transfer interrupted: {e}"));
                return;
            }
        }
    }

    if let Err(e) = file.flush() {
        fail_transfer(&inner, id, format!("Flush failed: {e}"));
        return;
    }
    drop(file);

    if total_bytes > 0 && downloaded < total_bytes {
        fail_transfer(&inner, id, "Peer closed stream early".to_string());
        return;
    }

    let final_path = unique_inbox_path(&inbox_dir, &display_name);
    if let Err(e) = fs::rename(&part_path, &final_path) {
        fail_transfer(&inner, id, format!("Could not move into Inbox: {e}"));
        return;
    }

    let mut g = inner.lock().unwrap();
    if let Some(t) = g.transfers.iter_mut().find(|t| t.id == id) {
        t.downloaded_bytes = downloaded;
        if t.total_bytes == 0 {
            t.total_bytes = downloaded;
        }
        t.speed_bps = 0.0;
        t.status = TransferStatus::Done(final_path);
    }
    g.wake_ui();
}

fn fail_transfer(inner: &Arc<Mutex<Inner>>, id: u64, msg: String) {
    let mut g = inner.lock().unwrap();
    if let Some(t) = g.transfers.iter_mut().find(|t| t.id == id) {
        if !matches!(t.status, TransferStatus::Done(_)) {
            t.status = TransferStatus::Failed(msg);
            t.speed_bps = 0.0;
        }
    }
    g.wake_ui();
}

pub fn sanitize_filename(name: &str) -> String {
    let base = name
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(name)
        .trim();
    let cleaned: String = base
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    if cleaned.is_empty() || cleaned == "." || cleaned == ".." {
        "track.bin".to_string()
    } else {
        cleaned
    }
}

fn part_path_for(inbox_dir: &Path, display_name: &str) -> PathBuf {
    let safe = sanitize_filename(display_name);
    inbox_dir.join(format!("{safe}.part"))
}

pub fn unique_inbox_path(inbox_dir: &Path, display_name: &str) -> PathBuf {
    let safe = sanitize_filename(display_name);
    let candidate = inbox_dir.join(&safe);
    if !candidate.exists() {
        return candidate;
    }
    let stem = Path::new(&safe)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("track");
    let ext = Path::new(&safe).extension().and_then(|s| s.to_str());
    for i in 1..1000 {
        let name = match ext {
            Some(e) => format!("{stem} ({i}).{e}"),
            None => format!("{stem} ({i})"),
        };
        let p = inbox_dir.join(name);
        if !p.exists() {
            return p;
        }
    }
    inbox_dir.join(format!("{}_{}", now_ms(), safe))
}

// ---------------------------------------------------------------------------
// Wire Codec (Little-Endian Length-Prefixed Framing)
// ---------------------------------------------------------------------------

struct PacketWriter {
    buf: Vec<u8>,
}

impl PacketWriter {
    fn new() -> Self {
        Self {
            buf: vec![0, 0, 0, 0],
        }
    }

    fn write_u8(&mut self, v: u8) {
        self.buf.push(v);
    }

    fn write_u32(&mut self, v: u32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    fn write_str(&mut self, s: &str) {
        self.write_u32(s.len() as u32);
        self.buf.extend_from_slice(s.as_bytes());
    }

    fn finish(mut self) -> Vec<u8> {
        let len = (self.buf.len() - 4) as u32;
        self.buf[0..4].copy_from_slice(&len.to_le_bytes());
        self.buf
    }
}

struct PacketReader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> PacketReader<'a> {
    fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    fn remaining(&self) -> usize {
        self.buf.len().saturating_sub(self.pos)
    }

    fn rest(&self) -> &'a [u8] {
        &self.buf[self.pos..]
    }

    fn read_u8(&mut self) -> Option<u8> {
        if self.remaining() < 1 {
            return None;
        }
        let v = self.buf[self.pos];
        self.pos += 1;
        Some(v)
    }

    fn read_u32(&mut self) -> Option<u32> {
        if self.remaining() < 4 {
            return None;
        }
        let v = u32::from_le_bytes([
            self.buf[self.pos],
            self.buf[self.pos + 1],
            self.buf[self.pos + 2],
            self.buf[self.pos + 3],
        ]);
        self.pos += 4;
        Some(v)
    }

    fn read_u64(&mut self) -> Option<u64> {
        if self.remaining() < 8 {
            return None;
        }
        let mut arr = [0u8; 8];
        arr.copy_from_slice(&self.buf[self.pos..self.pos + 8]);
        self.pos += 8;
        Some(u64::from_le_bytes(arr))
    }

    fn read_str(&mut self) -> Option<String> {
        let len = self.read_u32()? as usize;
        if len > self.remaining() {
            return None;
        }
        let s = String::from_utf8_lossy(&self.buf[self.pos..self.pos + len]).into_owned();
        self.pos += len;
        Some(s)
    }
}

fn read_framed_packet(stream: &mut TcpStream) -> Result<Option<Vec<u8>>, String> {
    let mut len_buf = [0u8; 4];
    match stream.read_exact(&mut len_buf) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(e.to_string()),
    }
    let len = u32::from_le_bytes(len_buf) as usize;
    if len == 0 || len > MAX_PACKET_BYTES {
        return Err(format!("Invalid packet length: {len}"));
    }
    let mut payload = vec![0u8; len];
    stream
        .read_exact(&mut payload)
        .map_err(|e| e.to_string())?;
    Ok(Some(payload))
}

pub fn encode_login(username: &str, password: &str) -> Vec<u8> {
    let mut hash_input = Vec::with_capacity(username.len() + password.len());
    hash_input.extend_from_slice(username.as_bytes());
    hash_input.extend_from_slice(password.as_bytes());
    let hash = md5_hex(&hash_input);

    let mut w = PacketWriter::new();
    w.write_u32(MSG_LOGIN);
    w.write_str(username);
    w.write_str(password);
    w.write_u32(160);
    w.write_str(&hash);
    w.write_u32(1);
    w.finish()
}

pub fn parse_login_response(payload: &[u8]) -> Result<(), String> {
    let mut r = PacketReader::new(payload);
    let code = r.read_u32().ok_or("Empty login reply")?;
    if code != MSG_LOGIN {
        return Err(format!("Unexpected reply code {code}"));
    }
    let ok = r.read_u8().ok_or("Malformed login reply")?;
    if ok == 1 {
        Ok(())
    } else {
        let reason = r.read_str().unwrap_or_else(|| "Login rejected".to_string());
        Err(match reason.as_str() {
            "INVALIDPASS" => "Invalid password for this username".to_string(),
            _ => format!("Login failed: {reason}"),
        })
    }
}

fn encode_set_wait_port(port: u32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u32(MSG_SET_WAIT_PORT);
    w.write_u32(port);
    w.finish()
}

fn encode_set_status(status: u32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u32(MSG_SET_STATUS);
    w.write_u32(status);
    w.finish()
}

fn encode_shared_folders_files(dirs: u32, files: u32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u32(MSG_SHARED_FOLDERS_FILES);
    w.write_u32(dirs);
    w.write_u32(files);
    w.finish()
}

fn encode_have_no_parent(have_no_parent: bool) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u32(MSG_HAVE_NO_PARENT);
    w.write_u8(u8::from(have_no_parent));
    w.finish()
}

fn encode_ping() -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u32(MSG_PING);
    w.finish()
}

pub fn encode_file_search(token: u32, query: &str) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u32(MSG_FILE_SEARCH);
    w.write_u32(token);
    w.write_str(query);
    w.finish()
}

fn encode_get_peer_address(username: &str) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u32(MSG_GET_PEER_ADDRESS);
    w.write_str(username);
    w.finish()
}

fn encode_connect_to_peer(token: u32, username: &str, conn_type: &str) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u32(MSG_CONNECT_TO_PEER);
    w.write_u32(token);
    w.write_str(username);
    w.write_str(conn_type);
    w.finish()
}

fn encode_pierce_firewall(token: u32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(PEER_INIT_PIERCE_FIREWALL);
    w.write_u32(token);
    w.finish()
}

fn encode_transfer_response(token: u32, allowed: bool, reason: Option<&str>) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u32(PEER_TRANSFER_RESPONSE);
    w.write_u32(token);
    w.write_u8(u8::from(allowed));
    if !allowed {
        w.write_str(reason.unwrap_or("Denied"));
    }
    w.finish()
}

pub fn parse_search_reply(raw: &[u8]) -> Result<(String, u32, Vec<SearchResult>), String> {
    let mut r = PacketReader::new(raw);
    let username = r.read_str().ok_or("Missing username in SearchReply")?;
    let token = r.read_u32().ok_or("Missing token in SearchReply")?;
    let count = r.read_u32().ok_or("Missing count in SearchReply")? as usize;

    let mut files = Vec::with_capacity(count.min(2000));
    for _ in 0..count.min(5000) {
        let Some(_code) = r.read_u8() else { break };
        let Some(filename) = r.read_str() else { break };
        let Some(size) = r.read_u64() else { break };
        let Some(ext_raw) = r.read_str() else { break };
        let Some(attr_count) = r.read_u32() else { break };

        let mut bitrate = None;
        let mut duration_secs = None;
        let mut vbr = false;
        let mut sample_rate = None;
        let mut bit_depth = None;

        for _ in 0..attr_count.min(32) {
            let (Some(k), Some(v)) = (r.read_u32(), r.read_u32()) else {
                break;
            };
            match k {
                0 => bitrate = Some(v),
                1 => duration_secs = Some(v),
                2 => vbr = v != 0,
                4 => sample_rate = Some(v),
                5 => bit_depth = Some(v),
                _ => {}
            }
        }

        let display_name = filename
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(&filename)
            .to_string();
        let ext = if !ext_raw.trim().is_empty() {
            ext_raw.trim().trim_start_matches('.').to_ascii_uppercase()
        } else {
            Path::new(&display_name)
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_ascii_uppercase()
        };

        // Keep audio files only in search results
        if is_audio_ext(&ext) {
            files.push(SearchResult {
                id: 0,
                token,
                username: username.clone(),
                filename,
                display_name,
                format: ext,
                bitrate,
                sample_rate,
                bit_depth,
                duration_secs,
                vbr,
                size,
                slot_free: false,
                avg_speed: 0,
                queue_len: 0,
            });
        }
    }

    let slot_free = r.read_u8().unwrap_or(0) != 0;
    let avg_speed = r.read_u32().unwrap_or(0);
    let queue_len = r.read_u32().unwrap_or(0);

    for f in &mut files {
        f.slot_free = slot_free;
        f.avg_speed = avg_speed;
        f.queue_len = queue_len;
    }

    Ok((username, token, files))
}

pub fn is_audio_ext(ext_upper: &str) -> bool {
    matches!(
        ext_upper,
        "MP3" | "FLAC" | "WAV" | "AIF" | "AIFF" | "M4A" | "OGG" | "OPUS" | "WMA" | "ALAC"
    )
}

// ---------------------------------------------------------------------------
// Inline RFC 1321 MD5
// ---------------------------------------------------------------------------

pub fn md5_hex(input: &[u8]) -> String {
    let digest = md5_bytes(input);
    let mut out = String::with_capacity(32);
    for b in digest {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

pub fn md5_bytes(input: &[u8]) -> [u8; 16] {
    const S: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5,
        9, 14, 20, 5, 9, 14, 20, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6, 10,
        15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];
    const K: [u32; 64] = [
        0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee, 0xf57c0faf, 0x4787c62a, 0xa8304613,
        0xfd469501, 0x698098d8, 0x8b44f7af, 0xffff5bb1, 0x895cd7be, 0x6b901122, 0xfd987193,
        0xa679438e, 0x49b40821, 0xf61e2562, 0xc040b340, 0x265e5a51, 0xe9b6c7aa, 0xd62f105d,
        0x02441453, 0xd8a1e681, 0xe7d3fbc8, 0x21e1cde6, 0xc33707d6, 0xf4d50d87, 0x455a14ed,
        0xa9e3e905, 0xfcefa3f8, 0x676f02d9, 0x8d2a4c8a, 0xfffa3942, 0x8771f681, 0x6d9d6122,
        0xfde5380c, 0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70, 0x289b7ec6, 0xeaa127fa,
        0xd4ef3085, 0x04881d05, 0xd9d4d039, 0xe6db99e5, 0x1fa27cf8, 0xc4ac5665, 0xf4292244,
        0x432aff97, 0xab9423a7, 0xfc93a039, 0x655b59c3, 0x8f0ccc92, 0xffeff47d, 0x85845dd1,
        0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1, 0xf7537e82, 0xbd3af235, 0x2ad7d2bb,
        0xeb86d391,
    ];

    let mut msg = input.to_vec();
    let bit_len = (input.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_le_bytes());

    let (mut a0, mut b0, mut c0, mut d0) =
        (0x67452301u32, 0xefcdab89u32, 0x98badcfeu32, 0x10325476u32);

    for chunk in msg.chunks_exact(64) {
        let mut m = [0u32; 16];
        for (i, w) in m.iter_mut().enumerate() {
            *w = u32::from_le_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        let (mut a, mut b, mut c, mut d) = (a0, b0, c0, d0);
        for i in 0..64 {
            let (f, g) = match i {
                0..=15 => ((b & c) | ((!b) & d), i),
                16..=31 => ((d & b) | ((!d) & c), (5 * i + 1) % 16),
                32..=47 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | (!d)), (7 * i) % 16),
            };
            let temp = d;
            d = c;
            c = b;
            b = b.wrapping_add(
                a.wrapping_add(f)
                    .wrapping_add(K[i])
                    .wrapping_add(m[g])
                    .rotate_left(S[i]),
            );
            a = temp;
        }
        a0 = a0.wrapping_add(a);
        b0 = b0.wrapping_add(b);
        c0 = c0.wrapping_add(c);
        d0 = d0.wrapping_add(d);
    }

    let mut out = [0u8; 16];
    out[0..4].copy_from_slice(&a0.to_le_bytes());
    out[4..8].copy_from_slice(&b0.to_le_bytes());
    out[8..12].copy_from_slice(&c0.to_le_bytes());
    out[12..16].copy_from_slice(&d0.to_le_bytes());
    out
}

// ---------------------------------------------------------------------------
// Inline RFC 1950 + RFC 1951 (zlib / DEFLATE) Decompressor
// ---------------------------------------------------------------------------

struct BitReader<'a> {
    data: &'a [u8],
    byte_pos: usize,
    bit_buf: u32,
    bit_cnt: u8,
}

impl<'a> BitReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            byte_pos: 0,
            bit_buf: 0,
            bit_cnt: 0,
        }
    }

    fn ensure(&mut self, n: u8) -> Result<(), String> {
        while self.bit_cnt < n {
            if self.byte_pos >= self.data.len() {
                return Err("Unexpected end of DEFLATE stream".into());
            }
            self.bit_buf |= (self.data[self.byte_pos] as u32) << self.bit_cnt;
            self.byte_pos += 1;
            self.bit_cnt += 8;
        }
        Ok(())
    }

    fn read_bits(&mut self, n: u8) -> Result<u32, String> {
        if n == 0 {
            return Ok(0);
        }
        self.ensure(n)?;
        let val = self.bit_buf & ((1u32 << n) - 1);
        self.bit_buf >>= n;
        self.bit_cnt -= n;
        Ok(val)
    }

    fn align_byte(&mut self) {
        let drop = self.bit_cnt % 8;
        self.bit_buf >>= drop;
        self.bit_cnt -= drop;
    }

    fn read_aligned_u16(&mut self) -> Result<u16, String> {
        let lo = self.read_bits(8)?;
        let hi = self.read_bits(8)?;
        Ok((lo | (hi << 8)) as u16)
    }

    fn read_aligned_bytes(&mut self, len: usize, out: &mut Vec<u8>) -> Result<(), String> {
        self.align_byte();
        let mut remaining = len;
        while remaining > 0 && self.bit_cnt >= 8 {
            out.push((self.bit_buf & 0xFF) as u8);
            self.bit_buf >>= 8;
            self.bit_cnt -= 8;
            remaining -= 1;
        }
        if self.byte_pos + remaining > self.data.len() {
            return Err("Truncated stored DEFLATE block".into());
        }
        out.extend_from_slice(&self.data[self.byte_pos..self.byte_pos + remaining]);
        self.byte_pos += remaining;
        Ok(())
    }
}

struct HuffTable {
    counts: [u16; 16],
    symbols: Vec<u16>,
}

impl HuffTable {
    fn from_lengths(lengths: &[u8]) -> Result<Self, String> {
        let mut counts = [0u16; 16];
        for &l in lengths {
            if l as usize > 15 {
                return Err("Huffman code length > 15".into());
            }
            if l > 0 {
                counts[l as usize] += 1;
            }
        }
        let mut offsets = [0u16; 16];
        let mut total = 0u16;
        for bits in 1..16 {
            offsets[bits] = total;
            total = total.checked_add(counts[bits]).ok_or("Huffman overflow")?;
        }
        let mut symbols = vec![0u16; total as usize];
        for (sym, &l) in lengths.iter().enumerate() {
            if l > 0 {
                let idx = offsets[l as usize] as usize;
                offsets[l as usize] += 1;
                symbols[idx] = sym as u16;
            }
        }
        Ok(Self { counts, symbols })
    }

    fn decode(&self, br: &mut BitReader<'_>) -> Result<u16, String> {
        let mut code = 0i32;
        let mut first = 0i32;
        let mut index = 0i32;
        for len in 1..16 {
            code |= br.read_bits(1)? as i32;
            let count = self.counts[len] as i32;
            if code - count < first {
                let sym_idx = (index + (code - first)) as usize;
                return self
                    .symbols
                    .get(sym_idx)
                    .copied()
                    .ok_or_else(|| "Invalid Huffman symbol".to_string());
            }
            index += count;
            first = (first + count) << 1;
            code <<= 1;
        }
        Err("Invalid Huffman code".into())
    }
}

pub fn zlib_decompress(data: &[u8]) -> Result<Vec<u8>, String> {
    if data.len() < 2 {
        return Err("Zlib stream too short".into());
    }
    let cmf = data[0];
    let flg = data[1];
    if (cmf & 0x0F) != 8 {
        return Err("Unsupported zlib compression method".into());
    }
    if ((cmf as u16) * 256 + (flg as u16)) % 31 != 0 {
        return Err("Bad zlib header checksum".into());
    }
    let mut pos = 2usize;
    if (flg & 0x20) != 0 {
        pos += 4;
        if pos > data.len() {
            return Err("Missing zlib preset dict".into());
        }
    }
    inflate_raw(&data[pos..])
}

fn inflate_raw(data: &[u8]) -> Result<Vec<u8>, String> {
    const LEN_BASE: [u16; 29] = [
        3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115,
        131, 163, 195, 227, 258,
    ];
    const LEN_EXTRA: [u8; 29] = [
        0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
    ];
    const DIST_BASE: [u16; 30] = [
        1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
        2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
    ];
    const DIST_EXTRA: [u8; 30] = [
        0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12,
        13, 13,
    ];
    const CL_ORDER: [usize; 19] = [
        16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
    ];

    let mut br = BitReader::new(data);
    let mut out = Vec::new();

    loop {
        let bfinal = br.read_bits(1)?;
        let btype = br.read_bits(2)?;
        match btype {
            0 => {
                br.align_byte();
                let len = br.read_aligned_u16()?;
                let nlen = br.read_aligned_u16()?;
                if len ^ nlen != 0xFFFF {
                    return Err("Invalid stored block length".into());
                }
                if out.len() + len as usize > MAX_ZLIB_OUT {
                    return Err("Decompressed payload exceeds limit".into());
                }
                br.read_aligned_bytes(len as usize, &mut out)?;
            }
            1 | 2 => {
                let (lit_tbl, dist_tbl) = if btype == 1 {
                    let mut lit_lens = vec![0u8; 288];
                    for b in &mut lit_lens[0..144] {
                        *b = 8;
                    }
                    for b in &mut lit_lens[144..256] {
                        *b = 9;
                    }
                    for b in &mut lit_lens[256..280] {
                        *b = 7;
                    }
                    for b in &mut lit_lens[280..288] {
                        *b = 8;
                    }
                    let dist_lens = vec![5u8; 32];
                    (
                        HuffTable::from_lengths(&lit_lens)?,
                        HuffTable::from_lengths(&dist_lens)?,
                    )
                } else {
                    let hlit = br.read_bits(5)? as usize + 257;
                    let hdist = br.read_bits(5)? as usize + 1;
                    let hclen = br.read_bits(4)? as usize + 4;
                    let mut cl_lens = [0u8; 19];
                    for i in 0..hclen {
                        cl_lens[CL_ORDER[i]] = br.read_bits(3)? as u8;
                    }
                    let cl_tbl = HuffTable::from_lengths(&cl_lens)?;
                    let total = hlit + hdist;
                    let mut lengths = Vec::with_capacity(total);
                    while lengths.len() < total {
                        let sym = cl_tbl.decode(&mut br)?;
                        match sym {
                            0..=15 => lengths.push(sym as u8),
                            16 => {
                                let prev = *lengths.last().ok_or("Invalid repeat code 16")?;
                                let rep = br.read_bits(2)? as usize + 3;
                                lengths.resize((lengths.len() + rep).min(total), prev);
                            }
                            17 => {
                                let rep = br.read_bits(3)? as usize + 3;
                                lengths.resize((lengths.len() + rep).min(total), 0);
                            }
                            18 => {
                                let rep = br.read_bits(7)? as usize + 11;
                                lengths.resize((lengths.len() + rep).min(total), 0);
                            }
                            _ => return Err("Invalid code length symbol".into()),
                        }
                    }
                    (
                        HuffTable::from_lengths(&lengths[..hlit])?,
                        HuffTable::from_lengths(&lengths[hlit..])?,
                    )
                };

                loop {
                    let sym = lit_tbl.decode(&mut br)?;
                    if sym < 256 {
                        if out.len() >= MAX_ZLIB_OUT {
                            return Err("Decompressed payload exceeds limit".into());
                        }
                        out.push(sym as u8);
                    } else if sym == 256 {
                        break;
                    } else {
                        let lidx = (sym - 257) as usize;
                        if lidx >= LEN_BASE.len() {
                            return Err("Invalid length symbol".into());
                        }
                        let length =
                            LEN_BASE[lidx] as usize + br.read_bits(LEN_EXTRA[lidx])? as usize;
                        let dsym = dist_tbl.decode(&mut br)? as usize;
                        if dsym >= DIST_BASE.len() {
                            return Err("Invalid distance symbol".into());
                        }
                        let dist =
                            DIST_BASE[dsym] as usize + br.read_bits(DIST_EXTRA[dsym])? as usize;
                        if dist == 0 || dist > out.len() {
                            return Err("Invalid LZ77 back-reference".into());
                        }
                        if out.len() + length > MAX_ZLIB_OUT {
                            return Err("Decompressed payload exceeds limit".into());
                        }
                        for _ in 0..length {
                            let b = out[out.len() - dist];
                            out.push(b);
                        }
                    }
                }
            }
            _ => return Err("Reserved DEFLATE block type".into()),
        }
        if bfinal == 1 {
            break;
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// Minimal Inline JSON Parser & Escaper (no external serde dependency)
// ---------------------------------------------------------------------------

pub(crate) fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum JsonVal {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<JsonVal>),
    Obj(HashMap<String, JsonVal>),
}

impl JsonVal {
    pub(crate) fn parse(input: &str) -> Result<Self, String> {
        let mut p = JsonParser {
            bytes: input.as_bytes(),
            pos: 0,
        };
        let v = p.parse_val()?;
        p.skip_ws();
        Ok(v)
    }

    pub(crate) fn as_str(&self) -> Option<&str> {
        match self {
            JsonVal::Str(s) => Some(s.as_str()),
            _ => None,
        }
    }

    pub(crate) fn as_bool(&self) -> Option<bool> {
        match self {
            JsonVal::Bool(b) => Some(*b),
            _ => None,
        }
    }

    pub(crate) fn as_i64(&self) -> Option<i64> {
        match self {
            JsonVal::Num(n) => Some(*n as i64),
            _ => None,
        }
    }

    pub(crate) fn as_u64(&self) -> Option<u64> {
        match self {
            JsonVal::Num(n) if *n >= 0.0 => Some(*n as u64),
            _ => None,
        }
    }

    pub(crate) fn as_f64(&self) -> Option<f64> {
        match self {
            JsonVal::Num(n) => Some(*n),
            _ => None,
        }
    }

    pub(crate) fn as_arr(&self) -> Option<&[JsonVal]> {
        match self {
            JsonVal::Arr(a) => Some(a.as_slice()),
            _ => None,
        }
    }

    pub(crate) fn as_obj(&self) -> Option<&HashMap<String, JsonVal>> {
        match self {
            JsonVal::Obj(o) => Some(o),
            _ => None,
        }
    }
}

struct JsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
    }

    fn peek(&mut self) -> Option<u8> {
        self.skip_ws();
        self.bytes.get(self.pos).copied()
    }

    fn parse_val(&mut self) -> Result<JsonVal, String> {
        match self.peek() {
            Some(b'n') => self.parse_lit(b"null", JsonVal::Null),
            Some(b't') => self.parse_lit(b"true", JsonVal::Bool(true)),
            Some(b'f') => self.parse_lit(b"false", JsonVal::Bool(false)),
            Some(b'"') => self.parse_string().map(JsonVal::Str),
            Some(b'[') => self.parse_arr(),
            Some(b'{') => self.parse_obj(),
            Some(b'-' | b'0'..=b'9') => self.parse_num(),
            _ => Err("Unexpected JSON token".into()),
        }
    }

    fn parse_lit(&mut self, lit: &[u8], val: JsonVal) -> Result<JsonVal, String> {
        if self.bytes[self.pos..].starts_with(lit) {
            self.pos += lit.len();
            Ok(val)
        } else {
            Err("Invalid JSON literal".into())
        }
    }

    fn parse_string(&mut self) -> Result<String, String> {
        self.pos += 1; // skip opening quote
        let mut out = String::new();
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            self.pos += 1;
            if b == b'"' {
                return Ok(out);
            }
            if b == b'\\' {
                if self.pos >= self.bytes.len() {
                    return Err("Unterminated escape".into());
                }
                let esc = self.bytes[self.pos];
                self.pos += 1;
                match esc {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'b' => out.push('\x08'),
                    b'f' => out.push('\x0c'),
                    b'u' => {
                        if self.pos + 4 > self.bytes.len() {
                            return Err("Bad \\u escape".into());
                        }
                        let hex = std::str::from_utf8(&self.bytes[self.pos..self.pos + 4])
                            .map_err(|_| "Bad UTF-8 in \\u escape")?;
                        let code = u32::from_str_radix(hex, 16)
                            .map_err(|_| "Bad hex in \\u escape")?;
                        self.pos += 4;
                        if let Some(ch) = char::from_u32(code) {
                            out.push(ch);
                        }
                    }
                    _ => return Err("Unknown JSON escape".into()),
                }
            } else if b < 0x80 {
                out.push(b as char);
            } else {
                let start = self.pos - 1;
                while self.pos < self.bytes.len() && (self.bytes[self.pos] & 0xC0) == 0x80 {
                    self.pos += 1;
                }
                let s = std::str::from_utf8(&self.bytes[start..self.pos])
                    .map_err(|_| "Invalid UTF-8")?;
                out.push_str(s);
            }
        }
        Err("Unterminated string".into())
    }

    fn parse_num(&mut self) -> Result<JsonVal, String> {
        let start = self.pos;
        if self.bytes.get(self.pos) == Some(&b'-') {
            self.pos += 1;
        }
        while self.pos < self.bytes.len()
            && matches!(
                self.bytes[self.pos],
                b'0'..=b'9' | b'.' | b'e' | b'E' | b'+' | b'-'
            )
        {
            self.pos += 1;
        }
        let s = std::str::from_utf8(&self.bytes[start..self.pos]).map_err(|_| "Bad number")?;
        let n: f64 = s.parse().map_err(|_| "Invalid number")?;
        Ok(JsonVal::Num(n))
    }

    fn parse_arr(&mut self) -> Result<JsonVal, String> {
        self.pos += 1;
        let mut items = Vec::new();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(JsonVal::Arr(items));
        }
        loop {
            items.push(self.parse_val()?);
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    return Ok(JsonVal::Arr(items));
                }
                _ => return Err("Expected ',' or ']' in array".into()),
            }
        }
    }

    fn parse_obj(&mut self) -> Result<JsonVal, String> {
        self.pos += 1;
        let mut map = HashMap::new();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(JsonVal::Obj(map));
        }
        loop {
            if self.peek() != Some(b'"') {
                return Err("Expected string key".into());
            }
            let key = self.parse_string()?;
            if self.peek() != Some(b':') {
                return Err("Expected ':'".into());
            }
            self.pos += 1;
            let val = self.parse_val()?;
            map.insert(key, val);
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(JsonVal::Obj(map));
                }
                _ => return Err("Expected ',' or '}' in object".into()),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn md5_matches_rfc1321_vectors() {
        assert_eq!(md5_hex(b""), "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(md5_hex(b"a"), "0cc175b9c0f1b6a831c399e269772661");
        assert_eq!(md5_hex(b"abc"), "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(
            md5_hex(b"message digest"),
            "f96b697d7cb7938d525a2f31aaf161d0"
        );
        assert_eq!(
            md5_hex(b"abcdefghijklmnopqrstuvwxyz"),
            "c3fcd3d76192e4007dfb496cca67e13b"
        );
    }

    #[test]
    fn zlib_decompresses_stored_and_fixed_huffman() {
        // zlib stored block for b"Hello"
        let stored = [0x78, 0x01, 0x01, 0x05, 0x00, 0xFA, 0xFF, b'H', b'e', b'l', b'l', b'o', 0, 0, 0, 0];
        assert_eq!(zlib_decompress(&stored).unwrap(), b"Hello");

        // zlib fixed Huffman for b"Hello Soulseek!"
        // Pre-compressed with Python zlib.compress(b"Hello Soulseek!"):
        let compressed = [
            0x78, 0x9c, 0xf3, 0x48, 0xcd, 0xc9, 0xc9, 0x57, 0x08, 0xce, 0x2f, 0xcd, 0x29, 0x4e,
            0x4d, 0xcd, 0x56, 0x04, 0x00, 0x2c, 0x51, 0x05, 0xc1,
        ];
        assert_eq!(zlib_decompress(&compressed).unwrap(), b"Hello Soulseek!");
    }

    #[test]
    fn login_packet_encodes_md5_of_username_plus_password() {
        let pkt = encode_login("dj_user", "secret123");
        let len = u32::from_le_bytes([pkt[0], pkt[1], pkt[2], pkt[3]]) as usize;
        assert_eq!(len, pkt.len() - 4);
        let mut r = PacketReader::new(&pkt[4..]);
        assert_eq!(r.read_u32(), Some(MSG_LOGIN));
        assert_eq!(r.read_str().as_deref(), Some("dj_user"));
        assert_eq!(r.read_str().as_deref(), Some("secret123"));
        assert_eq!(r.read_u32(), Some(160));
        assert_eq!(r.read_str().unwrap(), md5_hex(b"dj_usersecret123"));
        assert_eq!(r.read_u32(), Some(1));
    }

    #[test]
    fn parse_search_reply_extracts_audio_results_and_attributes() {
        let mut w = Vec::new();
        let push_u8 = |b: &mut Vec<u8>, v: u8| b.push(v);
        let push_u32 = |b: &mut Vec<u8>, v: u32| b.extend_from_slice(&v.to_le_bytes());
        let push_u64 = |b: &mut Vec<u8>, v: u64| b.extend_from_slice(&v.to_le_bytes());
        let push_str = |b: &mut Vec<u8>, s: &str| {
            b.extend_from_slice(&(s.len() as u32).to_le_bytes());
            b.extend_from_slice(s.as_bytes());
        };

        push_str(&mut w, "vinyl_peer");
        push_u32(&mut w, 4242);
        push_u32(&mut w, 2); // 2 files (1 flac, 1 non-audio jpg filtered out)

        // File 1: FLAC with bitrate + duration + sample rate + bit depth
        push_u8(&mut w, 1);
        push_str(&mut w, "@@lib\\House\\Artist - Deep Track.flac");
        push_u64(&mut w, 41_200_000);
        push_str(&mut w, "flac");
        push_u32(&mut w, 4);
        push_u32(&mut w, 0);
        push_u32(&mut w, 1411);
        push_u32(&mut w, 1);
        push_u32(&mut w, 422);
        push_u32(&mut w, 4);
        push_u32(&mut w, 44100);
        push_u32(&mut w, 5);
        push_u32(&mut w, 16);

        // File 2: Cover jpg (should be filtered out)
        push_u8(&mut w, 1);
        push_str(&mut w, "@@lib\\House\\cover.jpg");
        push_u64(&mut w, 120_000);
        push_str(&mut w, "jpg");
        push_u32(&mut w, 0);

        // Peer stats
        push_u8(&mut w, 1); // slot_free
        push_u32(&mut w, 2_097_152); // 2 MB/s
        push_u32(&mut w, 0); // queue_len

        let (user, tok, res) = parse_search_reply(&w).unwrap();
        assert_eq!(user, "vinyl_peer");
        assert_eq!(tok, 4242);
        assert_eq!(res.len(), 1);
        let item = &res[0];
        assert_eq!(item.display_name, "Artist - Deep Track.flac");
        assert_eq!(item.format, "FLAC");
        assert_eq!(item.quality_text(), "1411 kbps");
        assert_eq!(item.length_text(), "7:02");
        assert!(item.slot_free);
        assert!(item.is_checked());
    }

    #[test]
    fn credentials_and_wantlist_roundtrip() {
        let dir = std::env::temp_dir().join(format!("crate-slsk-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let cpath = dir.join("soulseek.json");
        let creds = Credentials {
            username: "dj\"test".into(),
            password: "p\\w\n1".into(),
            auto_connect: true,
        };
        save_credentials_to(&cpath, &creds).unwrap();
        assert_eq!(load_credentials_from(&cpath).unwrap(), creds);

        let wpath = dir.join("wantlist.json");
        let list = vec![
            WantItem {
                id: 1,
                query: "Daft Punk - Da Funk".into(),
                added_ms: 1700000000000,
                last_searched_ms: Some(1700000005000),
                match_count: 14,
            },
            WantItem {
                id: 2,
                query: "Kerri Chandler - Atmosphere".into(),
                added_ms: 1700000001000,
                last_searched_ms: None,
                match_count: 0,
            },
        ];
        save_wantlist_to(&wpath, &list).unwrap();
        assert_eq!(load_wantlist_from(&wpath), list);
        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(windows)]
    #[test]
    fn wincred_roundtrip_writes_reads_and_deletes() {
        let target = format!("Combine:SoulseekUnitTest:{}", std::process::id());
        let creds = Credentials {
            username: "unit_tester".into(),
            password: "s3cr3t!pass#word".into(),
            auto_connect: false,
        };
        wincred::write_target(&target, &creds).unwrap();
        let read_back = wincred::read_target(&target).expect("WinCred entry must exist");
        assert_eq!(read_back, creds);
        wincred::delete_target(&target);
        assert!(wincred::read_target(&target).is_none());
    }

    #[test]
    fn sync_decks_playback_pause_only_resumes_auto_paused_transfers() {
        let client = SoulseekClient {
            inner: Arc::new(Mutex::new(Inner::new())),
        };
        {
            let mut g = client.inner.lock().unwrap();
            g.transfers.push(TransferItem {
                id: 1,
                username: "peerA".into(),
                remote_path: "a.flac".into(),
                display_name: "a.flac".into(),
                total_bytes: 1000,
                downloaded_bytes: 200,
                speed_bps: 100.0,
                status: TransferStatus::Queued(1),
                inbox_dir: PathBuf::from("inbox"),
                token: None,
                pause_requested: false,
                cancel_requested: false,
            });
            g.transfers.push(TransferItem {
                id: 2,
                username: "peerB".into(),
                remote_path: "b.flac".into(),
                display_name: "b.flac".into(),
                total_bytes: 1000,
                downloaded_bytes: 500,
                speed_bps: 0.0,
                status: TransferStatus::Paused,
                inbox_dir: PathBuf::from("inbox"),
                token: None,
                pause_requested: true,
                cancel_requested: false,
            });
        }
        client.sync_decks_playback_pause(true);
        {
            let g = client.inner.lock().unwrap();
            assert_eq!(g.transfers[0].status, TransferStatus::Paused);
            assert!(g.auto_paused_ids.contains(&1));
            assert!(!g.auto_paused_ids.contains(&2));
        }
        client.sync_decks_playback_pause(false);
        {
            let g = client.inner.lock().unwrap();
            assert_eq!(g.transfers[0].status, TransferStatus::Requested);
            assert_eq!(g.transfers[1].status, TransferStatus::Paused);
        }
    }

    #[test]
    fn credentials_debug_redacts_password() {
        let creds = Credentials {
            username: "dj_debug".into(),
            password: "UltraSecretPassword123!".into(),
            auto_connect: true,
        };
        let dbg = format!("{creds:?}");
        assert!(dbg.contains("dj_debug"));
        assert!(dbg.contains("[REDACTED]"));
        assert!(!dbg.contains("UltraSecretPassword123!"));
    }

    #[cfg(windows)]
    #[test]
    fn save_credentials_to_encrypts_with_dpapi_and_migrates_legacy_json_to_wincred() {
        let dir = std::env::temp_dir().join(format!("crate-slsk-dpapi-mig-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        // 1. Verify save_credentials_to never writes plaintext password on Windows
        let enc_path = dir.join("vault.json");
        let creds = Credentials {
            username: "dj_vault".into(),
            password: "MySuperSecretPass!99".into(),
            auto_connect: true,
        };
        save_credentials_to(&enc_path, &creds).unwrap();
        let raw_json = fs::read_to_string(&enc_path).unwrap();
        assert!(!raw_json.contains("MySuperSecretPass!99"), "plaintext password leaked in JSON: {raw_json}");
        assert!(!raw_json.contains("\"password\":"), "plaintext password key present in JSON: {raw_json}");
        assert!(raw_json.contains("\"password_dpapi\":"), "expected DPAPI field in JSON: {raw_json}");
        assert_eq!(load_credentials_from(&enc_path).unwrap(), creds);

        // 2. Verify automatic one-time migration from legacy plaintext JSON to Windows Credential Manager
        let legacy_path = dir.join("soulseek.json");
        fs::write(
            &legacy_path,
            "{\n  \"username\": \"legacy_user\",\n  \"password\": \"LegacyPlainSecret!\",\n  \"auto_connect\": false\n}\n",
        )
        .unwrap();
        let test_prefix = format!("Combine:SoulseekMigTest:{}:", std::process::id());
        let migrated = load_or_migrate_credentials_with(&test_prefix, &legacy_path).expect("migrated creds");
        assert_eq!(migrated.username, "legacy_user");
        assert_eq!(migrated.password, "LegacyPlainSecret!");
        assert!(!migrated.auto_connect);
        assert!(!legacy_path.exists(), "legacy plaintext soulseek.json must be deleted after migration");
        let target = format!("{test_prefix}legacy_user");
        assert_eq!(wincred::read_target(&target).unwrap(), migrated);

        // Cleanup test WinCred target
        wincred::delete_target(&target);
        let _ = fs::remove_dir_all(&dir);
    }
}
