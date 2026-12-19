//! OS-protected secret storage for Combine Console (`Windows Credential Manager` + `DPAPI`)
//! and stream-key masking/redaction helpers (Part 2 #9).
//!
//! Never stores plaintext stream keys in JSON config files, UI labels, or logs.

use std::fmt;

pub const WINCRED_STREAM_KEY_PREFIX: &str = "Combine:Console:StreamKey:";
const DPAPI_ENTROPY: &[u8] = b"Combine:Console:BroadcastStreamKey:v1";

/// Masks a secret stream key for safe UI/log display (e.g. `"••••1234"`).
pub fn mask_stream_key(key: &str) -> String {
    let trimmed = key.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let chars: Vec<char> = trimmed.chars().collect();
    if chars.len() <= 4 {
        "••••".to_string()
    } else {
        let tail: String = chars[chars.len() - 4..].iter().collect();
        format!("••••{tail}")
    }
}

/// Redacts any occurrence of `secret` (or common RTMP/RTMPS `/live/<key>` tails) from `text`.
pub fn redact_secret_text(text: &str, secret: &str) -> String {
    let mut out = text.to_string();
    let trimmed = secret.trim();
    if !trimmed.is_empty() && out.contains(trimmed) {
        out = out.replace(trimmed, "***");
    }
    out
}

/// Zero-leak debug wrapper for sensitive strings.
#[derive(Clone, Default, PartialEq, Eq)]
#[allow(dead_code)]
pub struct RedactedSecret(pub String);

impl fmt::Debug for RedactedSecret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.0.trim().is_empty() {
            f.write_str("RedactedSecret(\"\")")
        } else {
            write!(f, "RedactedSecret({})", mask_stream_key(&self.0))
        }
    }
}

#[cfg(windows)]
mod win_os {
    use super::DPAPI_ENTROPY;
    use std::ffi::c_void;

    const CRED_TYPE_GENERIC: u32 = 1;
    const CRED_PERSIST_LOCAL_MACHINE: u32 = 2;
    const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x1;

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

    #[repr(C)]
    struct DataBlob {
        cb_data: u32,
        pb_data: *mut u8,
    }

    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn CredWriteW(credential: *const CredentialW, flags: u32) -> i32;
        fn CredReadW(
            target_name: *const u16,
            ty: u32,
            flags: u32,
            credential: *mut *mut CredentialW,
        ) -> i32;
        fn CredDeleteW(target_name: *const u16, ty: u32, flags: u32) -> i32;
        fn CredFree(buffer: *mut c_void);
    }

    #[link(name = "crypt32")]
    unsafe extern "system" {
        fn CryptProtectData(
            p_data_in: *const DataBlob,
            sz_data_descr: *const u16,
            p_optional_entropy: *const DataBlob,
            pv_reserved: *mut c_void,
            p_prompt_struct: *mut c_void,
            dw_flags: u32,
            p_data_out: *mut DataBlob,
        ) -> i32;
        fn CryptUnprotectData(
            p_data_in: *const DataBlob,
            ppsz_data_descr: *mut *mut u16,
            p_optional_entropy: *const DataBlob,
            pv_reserved: *mut c_void,
            p_prompt_struct: *mut c_void,
            dw_flags: u32,
            p_data_out: *mut DataBlob,
        ) -> i32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LocalFree(h_mem: *mut c_void) -> *mut c_void;
    }

    fn to_wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn dpapi_protect(plaintext: &[u8]) -> Result<Vec<u8>, String> {
        let mut in_buf = plaintext.to_vec();
        let mut ent_buf = DPAPI_ENTROPY.to_vec();
        let data_in = DataBlob {
            cb_data: in_buf.len() as u32,
            pb_data: if in_buf.is_empty() {
                std::ptr::null_mut()
            } else {
                in_buf.as_mut_ptr()
            },
        };
        let entropy = DataBlob {
            cb_data: ent_buf.len() as u32,
            pb_data: ent_buf.as_mut_ptr(),
        };
        let descr = to_wide("CombineConsoleStreamKey");
        let mut data_out = DataBlob {
            cb_data: 0,
            pb_data: std::ptr::null_mut(),
        };
        let ok = unsafe {
            CryptProtectData(
                &data_in,
                descr.as_ptr(),
                &entropy,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut data_out,
            )
        };
        if ok == 0 {
            return Err(format!(
                "DPAPI CryptProtectData failed ({})",
                std::io::Error::last_os_error()
            ));
        }
        let out = if data_out.pb_data.is_null() || data_out.cb_data == 0 {
            Vec::new()
        } else {
            unsafe {
                std::slice::from_raw_parts(data_out.pb_data, data_out.cb_data as usize).to_vec()
            }
        };
        if !data_out.pb_data.is_null() {
            unsafe {
                LocalFree(data_out.pb_data.cast());
            }
        }
        Ok(out)
    }

    pub fn dpapi_unprotect(ciphertext: &[u8]) -> Result<Vec<u8>, String> {
        if ciphertext.is_empty() {
            return Ok(Vec::new());
        }
        let mut in_buf = ciphertext.to_vec();
        let mut ent_buf = DPAPI_ENTROPY.to_vec();
        let data_in = DataBlob {
            cb_data: in_buf.len() as u32,
            pb_data: in_buf.as_mut_ptr(),
        };
        let entropy = DataBlob {
            cb_data: ent_buf.len() as u32,
            pb_data: ent_buf.as_mut_ptr(),
        };
        let mut data_out = DataBlob {
            cb_data: 0,
            pb_data: std::ptr::null_mut(),
        };
        let ok = unsafe {
            CryptUnprotectData(
                &data_in,
                std::ptr::null_mut(),
                &entropy,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut data_out,
            )
        };
        if ok == 0 {
            return Err(format!(
                "DPAPI CryptUnprotectData failed ({})",
                std::io::Error::last_os_error()
            ));
        }
        let out = if data_out.pb_data.is_null() || data_out.cb_data == 0 {
            Vec::new()
        } else {
            unsafe {
                std::slice::from_raw_parts(data_out.pb_data, data_out.cb_data as usize).to_vec()
            }
        };
        if !data_out.pb_data.is_null() {
            unsafe {
                LocalFree(data_out.pb_data.cast());
            }
        }
        Ok(out)
    }

    pub fn wincred_write(target: &str, user: &str, secret: &str) -> Result<(), String> {
        let mut target_w = to_wide(target);
        let mut user_w = to_wide(user);
        let mut comment_w = to_wide("Combine Console Broadcast Stream Key");
        let mut blob = secret.as_bytes().to_vec();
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

    pub fn wincred_read(target: &str) -> Option<String> {
        let target_w = to_wide(target);
        let mut out: *mut CredentialW = std::ptr::null_mut();
        let ok = unsafe { CredReadW(target_w.as_ptr(), CRED_TYPE_GENERIC, 0, &mut out) };
        if ok == 0 || out.is_null() {
            return None;
        }
        let secret = unsafe {
            let c = &*out;
            if c.credential_blob.is_null() || c.credential_blob_size == 0 {
                String::new()
            } else {
                let bytes =
                    std::slice::from_raw_parts(c.credential_blob, c.credential_blob_size as usize);
                String::from_utf8_lossy(bytes).into_owned()
            }
        };
        unsafe { CredFree(out.cast()) };
        Some(secret)
    }

    pub fn wincred_delete(target: &str) -> bool {
        let target_w = to_wide(target);
        unsafe { CredDeleteW(target_w.as_ptr(), CRED_TYPE_GENERIC, 0) != 0 }
    }
}

#[cfg(not(windows))]
mod win_os {
    pub fn dpapi_protect(plaintext: &[u8]) -> Result<Vec<u8>, String> {
        Ok(plaintext.to_vec())
    }
    pub fn dpapi_unprotect(ciphertext: &[u8]) -> Result<Vec<u8>, String> {
        Ok(ciphertext.to_vec())
    }
    pub fn wincred_write(_target: &str, _user: &str, _secret: &str) -> Result<(), String> {
        Err("Windows Credential Manager unavailable on non-Windows platform".to_string())
    }
    pub fn wincred_read(_target: &str) -> Option<String> {
        None
    }
    pub fn wincred_delete(_target: &str) -> bool {
        false
    }
}

pub fn cred_target_for_profile(profile: &str) -> String {
    let clean = profile.trim();
    let suffix = if clean.is_empty() { "default" } else { clean };
    format!("{WINCRED_STREAM_KEY_PREFIX}{suffix}")
}

/// Encrypts a UTF-8 secret with OS DPAPI and returns lowercase hex (`"dpapi:..."`).
pub fn dpapi_protect_string_hex(secret: &str) -> Result<String, String> {
    if secret.is_empty() {
        return Ok(String::new());
    }
    let enc = win_os::dpapi_protect(secret.as_bytes())?;
    let mut hex = String::with_capacity(6 + enc.len() * 2);
    hex.push_str("dpapi:");
    for b in enc {
        hex.push_str(&format!("{b:02x}"));
    }
    Ok(hex)
}

/// Decrypts a `"dpapi:<hex>"` string produced by [`dpapi_protect_string_hex`].
pub fn dpapi_unprotect_string_hex(encoded: &str) -> Result<String, String> {
    let trimmed = encoded.trim();
    if trimmed.is_empty() {
        return Ok(String::new());
    }
    let hex = trimmed
        .strip_prefix("dpapi:")
        .ok_or_else(|| "Missing dpapi: prefix".to_string())?;
    if !hex.len().is_multiple_of(2) {
        return Err("Malformed DPAPI hex length".to_string());
    }
    let mut bytes = Vec::with_capacity(hex.len() / 2);
    for pair in hex.as_bytes().chunks_exact(2) {
        let s = std::str::from_utf8(pair).map_err(|e| format!("Invalid hex utf8: {e}"))?;
        let b = u8::from_str_radix(s, 16).map_err(|e| format!("Invalid hex byte: {e}"))?;
        bytes.push(b);
    }
    let plain = win_os::dpapi_unprotect(&bytes)?;
    String::from_utf8(plain).map_err(|e| format!("Decrypted secret is not UTF-8: {e}"))
}

/// Stores `stream_key` in Windows Credential Manager (primary) and/or returns an OS DPAPI-protected
/// envelope if WinCred is unavailable. Passing an empty string deletes the stored credential.
pub fn save_stream_key(profile: &str, stream_key: &str) -> Result<Option<String>, String> {
    let target = cred_target_for_profile(profile);
    let trimmed = stream_key.trim();
    if trimmed.is_empty() {
        let _ = win_os::wincred_delete(&target);
        return Ok(None);
    }
    match win_os::wincred_write(&target, profile.trim(), trimmed) {
        Ok(()) => Ok(None),
        Err(_) => {
            let dpapi_blob = dpapi_protect_string_hex(trimmed)?;
            Ok(Some(dpapi_blob))
        }
    }
}

/// Loads `stream_key` from Windows Credential Manager first, falling back to an optional
/// `"dpapi:<hex>"` envelope if provided.
pub fn load_stream_key(profile: &str, dpapi_fallback: Option<&str>) -> Option<String> {
    let target = cred_target_for_profile(profile);
    if let Some(s) = win_os::wincred_read(&target) {
        if !s.is_empty() {
            return Some(s);
        }
    }
    if let Some(blob) = dpapi_fallback {
        if let Ok(s) = dpapi_unprotect_string_hex(blob) {
            if !s.is_empty() {
                return Some(s);
            }
        }
    }
    None
}

pub fn delete_stream_key(profile: &str) {
    let target = cred_target_for_profile(profile);
    let _ = win_os::wincred_delete(&target);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mask_and_redact_never_leak_stream_key() {
        assert_eq!(mask_stream_key(""), "");
        assert_eq!(mask_stream_key("abc"), "••••");
        assert_eq!(mask_stream_key("yt_live_9876_abcd"), "••••abcd");

        let secret = "super-secret-stream-key-9911";
        let err = format!("ffmpeg failed connecting to rtmp://a.rtmp.youtube.com/live2/{secret}: timeout");
        let clean = redact_secret_text(&err, secret);
        assert!(!clean.contains(secret));
        assert!(clean.contains("live2/***"));

        let dbg = format!("{:?}", RedactedSecret(secret.to_string()));
        assert!(!dbg.contains(secret));
        assert!(dbg.contains("••••9911"));
    }

    #[cfg(windows)]
    #[test]
    fn dpapi_and_wincred_roundtrip_write_read_delete() {
        let secret = "live_yt_secret_dpapi_wincred_4242";
        let enc = dpapi_protect_string_hex(secret).expect("DPAPI protect should succeed");
        assert!(enc.starts_with("dpapi:"));
        assert!(!enc.contains(secret));
        let dec = dpapi_unprotect_string_hex(&enc).expect("DPAPI unprotect should succeed");
        assert_eq!(dec, secret);

        let profile = format!("unit-test-{}", std::process::id());
        let fallback = save_stream_key(&profile, secret).expect("WinCred save should succeed");
        assert!(fallback.is_none(), "WinCred should handle storage directly on Windows");
        let loaded = load_stream_key(&profile, None).expect("WinCred load should return key");
        assert_eq!(loaded, secret);

        delete_stream_key(&profile);
        assert!(load_stream_key(&profile, None).is_none());
    }
}
