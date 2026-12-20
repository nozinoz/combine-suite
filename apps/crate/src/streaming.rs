//! Streaming provider configuration persistence (`%LOCALAPPDATA%\Combine\streaming.json`),
//! connection verification, and live public catalog/metadata search via `ureq` for
//! Bandcamp, Beatport, SoundCloud, Tidal, and MusicBrainz public catalog.
//! Honors `CRATE_STREAMING_PATH` and `CRATE_WANTLIST_PATH` overrides for tests.

use crate::soulseek::{self, JsonVal};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Provider {
    Bandcamp,
    Beatport,
    SoundCloud,
    #[allow(dead_code)] // Planned OAuth streaming search provider (handled in match; hidden from SearchSource::ALL)
    Tidal,
}

impl Provider {
    pub const ALL: [Provider; 3] = [
        Provider::Bandcamp,
        Provider::Beatport,
        Provider::SoundCloud,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::Bandcamp => "bandcamp",
            Self::Beatport => "beatport",
            Self::SoundCloud => "soundcloud",
            Self::Tidal => "tidal",
        }
    }

    pub fn from_id(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "bandcamp" => Some(Self::Bandcamp),
            "beatport" => Some(Self::Beatport),
            "soundcloud" => Some(Self::SoundCloud),
            "tidal" => Some(Self::Tidal),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Bandcamp => "Bandcamp",
            Self::Beatport => "Beatport",
            Self::SoundCloud => "SoundCloud",
            Self::Tidal => "Tidal",
        }
    }

    pub fn credential_hint(self) -> &'static str {
        match self {
            Self::Bandcamp => "Username (optional; public Bandcamp search works without a key)",
            Self::Beatport => "Beatport API v4 Bearer access token",
            Self::SoundCloud => "SoundCloud client_id or OAuth token",
            Self::Tidal => "Tidal OAuth Bearer access token",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProviderAccount {
    pub provider: Provider,
    pub account_name: String,
    pub token_or_key: String,
    pub connected: bool,
    pub last_checked_ms: Option<i64>,
    pub last_error: Option<String>,
}

impl ProviderAccount {
    pub fn empty(provider: Provider) -> Self {
        Self {
            provider,
            account_name: String::new(),
            token_or_key: String::new(),
            connected: false,
            last_checked_ms: None,
            last_error: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StreamingConfig {
    pub accounts: Vec<ProviderAccount>,
}

impl Default for StreamingConfig {
    fn default() -> Self {
        Self {
            accounts: Provider::ALL
                .iter()
                .map(|&p| ProviderAccount::empty(p))
                .collect(),
        }
    }
}

impl StreamingConfig {
    pub fn get(&self, provider: Provider) -> &ProviderAccount {
        self.accounts
            .iter()
            .find(|a| a.provider == provider)
            .expect("all providers initialized")
    }

    pub fn get_mut(&mut self, provider: Provider) -> &mut ProviderAccount {
        if let Some(pos) = self.accounts.iter().position(|a| a.provider == provider) {
            return &mut self.accounts[pos];
        }
        self.accounts.push(ProviderAccount::empty(provider));
        self.accounts.last_mut().expect("just pushed")
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn connected_count(&self) -> usize {
        self.accounts.iter().filter(|a| a.connected).count()
    }
}

pub fn streaming_config_path() -> PathBuf {
    if let Ok(override_path) = std::env::var("CRATE_STREAMING_PATH") {
        let trimmed = override_path.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    soulseek::combine_data_dir().join("streaming.json")
}

pub fn load_config() -> StreamingConfig {
    load_config_from(&streaming_config_path())
}

#[cfg(windows)]
mod dpapi {
    use std::ffi::c_void;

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

    pub fn encrypt(plain: &[u8]) -> Result<String, String> {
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

    pub fn decrypt(hex: &str) -> Result<String, String> {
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
}

pub fn load_config_from(path: &Path) -> StreamingConfig {
    let mut cfg = StreamingConfig::default();
    let Ok(raw) = fs::read_to_string(path) else {
        return cfg;
    };
    let Ok(val) = JsonVal::parse(&raw) else {
        return cfg;
    };
    let Some(obj) = val.as_obj() else {
        return cfg;
    };
    let Some(arr) = obj.get("providers").and_then(|v| v.as_arr()) else {
        return cfg;
    };
    for item in arr {
        let Some(po) = item.as_obj() else { continue };
        let Some(pid) = po.get("provider").and_then(|v| v.as_str()) else {
            continue;
        };
        let Some(provider) = Provider::from_id(pid) else {
            continue;
        };
        let acc = cfg.get_mut(provider);
        acc.account_name = po
            .get("account_name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        acc.token_or_key = {
            let dpapi_blob = po
                .get("token_or_key_dpapi")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            if !dpapi_blob.is_empty() {
                #[cfg(windows)]
                {
                    dpapi::decrypt(dpapi_blob).unwrap_or_default()
                }
                #[cfg(not(windows))]
                {
                    String::new()
                }
            } else {
                po.get("token_or_key")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string()
            }
        };
        acc.connected = po
            .get("connected")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        acc.last_checked_ms = po.get("last_checked_ms").and_then(|v| v.as_i64());
        acc.last_error = po
            .get("last_error")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
    }
    cfg
}

pub fn save_config(cfg: &StreamingConfig) -> Result<(), String> {
    save_config_to(&streaming_config_path(), cfg)
}

pub fn save_config_to(path: &Path, cfg: &StreamingConfig) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Could not create config dir: {e}"))?;
    }
    let mut out = String::from("{\n  \"providers\": [\n");
    for (idx, a) in cfg.accounts.iter().enumerate() {
        let last_ms = a
            .last_checked_ms
            .map_or_else(|| "null".to_string(), |v| v.to_string());
        let last_err = a
            .last_error
            .as_deref()
            .map_or_else(|| "null".to_string(), soulseek::json_escape);
        #[cfg(windows)]
        let secret_pair = {
            let enc = if a.token_or_key.is_empty() {
                String::new()
            } else {
                dpapi::encrypt(a.token_or_key.as_bytes())?
            };
            format!("\"token_or_key_dpapi\": {}", soulseek::json_escape(&enc))
        };
        #[cfg(not(windows))]
        let secret_pair = format!("\"token_or_key\": {}", soulseek::json_escape(&a.token_or_key));
        out.push_str(&format!(
            "    {{\"provider\": {}, \"account_name\": {}, {}, \"connected\": {}, \"last_checked_ms\": {}, \"last_error\": {}}}",
            soulseek::json_escape(a.provider.id()),
            soulseek::json_escape(&a.account_name),
            secret_pair,
            a.connected,
            last_ms,
            last_err
        ));
        if idx + 1 < cfg.accounts.len() {
            out.push(',');
        }
        out.push('\n');
    }
    out.push_str("  ]\n}\n");
    fs::write(path, out).map_err(|e| format!("Could not write {}: {e}", path.display()))
}

#[derive(Clone, Debug, PartialEq)]
pub struct CatalogTrack {
    pub source_label: String,
    pub provider: Option<Provider>,
    pub title: String,
    pub artist: String,
    pub release: String,
    pub duration_secs: Option<u32>,
    pub bpm: Option<f32>,
    pub key: Option<String>,
    pub url: String,
}

impl CatalogTrack {
    pub fn want_query(&self) -> String {
        let a = self.artist.trim();
        let t = self.title.trim();
        if a.is_empty() {
            t.to_string()
        } else if t.is_empty() {
            a.to_string()
        } else {
            format!("{a} - {t}")
        }
    }

    pub fn duration_text(&self) -> String {
        match self.duration_secs {
            Some(s) if s > 0 => format!("{}:{:02}", s / 60, s % 60),
            _ => "-".to_string(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchSource {
    Bandcamp,
    MusicBrainz,
    Beatport,
    SoundCloud,
    #[allow(dead_code)] // Planned OAuth streaming search provider (handled in match; hidden from SearchSource::ALL)
    Tidal,
}

impl SearchSource {
    pub const ALL: [SearchSource; 4] = [
        SearchSource::Bandcamp,
        SearchSource::MusicBrainz,
        SearchSource::Beatport,
        SearchSource::SoundCloud,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Bandcamp => "Bandcamp (public)",
            Self::MusicBrainz => "MusicBrainz (public)",
            Self::Beatport => "Beatport API",
            Self::SoundCloud => "SoundCloud API",
            Self::Tidal => "Tidal API",
        }
    }

    pub fn provider(self) -> Option<Provider> {
        match self {
            Self::Bandcamp => Some(Provider::Bandcamp),
            Self::MusicBrainz => None,
            Self::Beatport => Some(Provider::Beatport),
            Self::SoundCloud => Some(Provider::SoundCloud),
            Self::Tidal => Some(Provider::Tidal),
        }
    }
}

fn http_agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(6))
        .timeout_read(Duration::from_secs(10))
        .build()
}

pub fn url_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for b in input.as_bytes() {
        match *b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char);
            }
            b' ' => out.push_str("%20"),
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

fn format_ureq_error(provider: &str, err: ureq::Error) -> String {
    match err {
        ureq::Error::Status(code, resp) => {
            let status_txt = resp.status_text().to_string();
            if code == 401 || code == 403 {
                format!("{provider} rejected credentials (HTTP {code} {status_txt})")
            } else {
                format!("{provider} returned HTTP {code} {status_txt}")
            }
        }
        ureq::Error::Transport(t) => format!("{provider} connection failed: {t}"),
    }
}

/// Tests live connectivity / credentials for a streaming provider using `ureq`.
pub fn test_connection(account: &ProviderAccount) -> Result<String, String> {
    let agent = http_agent();
    let ua = "CombineCrate/0.4.0 (https://combine.audio)";
    match account.provider {
        Provider::Bandcamp => {
            let user = account.account_name.trim();
            let url = if user.is_empty() {
                "https://bandcamp.com/api/fuzzysearch/2/autocomplete?q=house".to_string()
            } else {
                format!("https://bandcamp.com/{}", url_encode(user))
            };
            match agent.get(&url).set("User-Agent", ua).call() {
                Ok(resp) if resp.status() < 400 => {
                    if user.is_empty() {
                        Ok("Connected to Bandcamp public storefront".to_string())
                    } else {
                        Ok(format!("Connected to Bandcamp (@{user})"))
                    }
                }
                Ok(resp) => Err(format!("Bandcamp returned HTTP {}", resp.status())),
                Err(e) => Err(format_ureq_error("Bandcamp", e)),
            }
        }
        Provider::Beatport => {
            let tok = account.token_or_key.trim();
            if tok.is_empty() {
                return Err("Beatport API Bearer token required (sign in or paste token)".to_string());
            }
            match agent
                .get("https://api.beatport.com/v4/catalog/genres/?per_page=1")
                .set("User-Agent", ua)
                .set("Authorization", &format!("Bearer {tok}"))
                .call()
            {
                Ok(_) => Ok("Connected to Beatport API v4".to_string()),
                Err(e) => Err(format_ureq_error("Beatport", e)),
            }
        }
        Provider::SoundCloud => {
            let key = account.token_or_key.trim();
            if key.is_empty() {
                return Err("SoundCloud client_id or OAuth token required".to_string());
            }
            let url = format!(
                "https://api-v2.soundcloud.com/search/tracks?q=house&limit=1&client_id={}",
                url_encode(key)
            );
            let req = agent.get(&url).set("User-Agent", ua);
            let req = if key.len() > 24 && key.contains('-') {
                req.set("Authorization", &format!("OAuth {key}"))
            } else {
                req
            };
            match req.call() {
                Ok(_) => Ok("Connected to SoundCloud API".to_string()),
                Err(e) => Err(format_ureq_error("SoundCloud", e)),
            }
        }
        Provider::Tidal => {
            let tok = account.token_or_key.trim();
            if tok.is_empty() {
                return Err("Tidal OAuth Bearer access token required".to_string());
            }
            match agent
                .get("https://api.tidal.com/v1/search/tracks?query=house&limit=1&countryCode=US")
                .set("User-Agent", ua)
                .set("Authorization", &format!("Bearer {tok}"))
                .call()
            {
                Ok(_) => Ok("Connected to Tidal API".to_string()),
                Err(e) => Err(format_ureq_error("Tidal", e)),
            }
        }
    }
}

/// Searches a live catalog source via `ureq` and parses matching tracks.
pub fn search_catalog(
    source: SearchSource,
    account: Option<&ProviderAccount>,
    query: &str,
) -> Result<Vec<CatalogTrack>, String> {
    let q = query.trim();
    if q.is_empty() {
        return Err("Enter a track, artist or release to search".to_string());
    }
    let agent = http_agent();
    let ua = "CombineCrate/0.4.0 (https://combine.audio)";

    match source {
        SearchSource::Bandcamp => {
            let url = format!(
                "https://bandcamp.com/api/fuzzysearch/2/autocomplete?q={}",
                url_encode(q)
            );
            let body = agent
                .get(&url)
                .set("User-Agent", ua)
                .call()
                .map_err(|e| format_ureq_error("Bandcamp", e))?
                .into_string()
                .map_err(|e| format!("Bandcamp read failed: {e}"))?;
            parse_bandcamp_autocomplete(&body)
        }
        SearchSource::MusicBrainz => {
            let url = format!(
                "https://musicbrainz.org/ws/2/recording/?query={}&fmt=json&limit=25",
                url_encode(q)
            );
            let body = agent
                .get(&url)
                .set("User-Agent", ua)
                .set("Accept", "application/json")
                .call()
                .map_err(|e| format_ureq_error("MusicBrainz", e))?
                .into_string()
                .map_err(|e| format!("MusicBrainz read failed: {e}"))?;
            parse_musicbrainz_recordings(&body)
        }
        SearchSource::Beatport => {
            let tok = account
                .map(|a| a.token_or_key.trim())
                .unwrap_or("");
            if tok.is_empty() {
                return Err(
                    "Beatport requires an API Bearer token in Provider Settings (use Bandcamp or MusicBrainz for public search)".to_string(),
                );
            }
            let url = format!(
                "https://api.beatport.com/v4/catalog/search/?q={}&per_page=25",
                url_encode(q)
            );
            let body = agent
                .get(&url)
                .set("User-Agent", ua)
                .set("Authorization", &format!("Bearer {tok}"))
                .call()
                .map_err(|e| format_ureq_error("Beatport", e))?
                .into_string()
                .map_err(|e| format!("Beatport read failed: {e}"))?;
            parse_beatport_search(&body)
        }
        SearchSource::SoundCloud => {
            let key = account
                .map(|a| a.token_or_key.trim())
                .unwrap_or("");
            if key.is_empty() {
                return Err(
                    "SoundCloud requires a client_id or OAuth token in Provider Settings (use Bandcamp or MusicBrainz for public search)".to_string(),
                );
            }
            let url = format!(
                "https://api-v2.soundcloud.com/search/tracks?q={}&limit=25&client_id={}",
                url_encode(q),
                url_encode(key)
            );
            let req = agent.get(&url).set("User-Agent", ua);
            let req = if key.len() > 24 && key.contains('-') {
                req.set("Authorization", &format!("OAuth {key}"))
            } else {
                req
            };
            let body = req
                .call()
                .map_err(|e| format_ureq_error("SoundCloud", e))?
                .into_string()
                .map_err(|e| format!("SoundCloud read failed: {e}"))?;
            parse_soundcloud_search(&body)
        }
        SearchSource::Tidal => {
            let tok = account
                .map(|a| a.token_or_key.trim())
                .unwrap_or("");
            if tok.is_empty() {
                return Err(
                    "Tidal requires an OAuth Bearer token in Provider Settings (use Bandcamp or MusicBrainz for public search)".to_string(),
                );
            }
            let url = format!(
                "https://api.tidal.com/v1/search/tracks?query={}&limit=25&countryCode=US",
                url_encode(q)
            );
            let body = agent
                .get(&url)
                .set("User-Agent", ua)
                .set("Authorization", &format!("Bearer {tok}"))
                .call()
                .map_err(|e| format_ureq_error("Tidal", e))?
                .into_string()
                .map_err(|e| format!("Tidal read failed: {e}"))?;
            parse_tidal_search(&body)
        }
    }
}

// ---------------------------------------------------------------------------
// Catalog Response Parsers (Pure & Unit-Tested)
// ---------------------------------------------------------------------------

pub fn parse_bandcamp_autocomplete(json_str: &str) -> Result<Vec<CatalogTrack>, String> {
    let val = JsonVal::parse(json_str).map_err(|e| format!("Bandcamp JSON error: {e}"))?;
    let obj = val.as_obj().ok_or("Expected Bandcamp JSON object")?;
    let results = obj
        .get("results")
        .and_then(|v| v.as_arr())
        .ok_or("Missing Bandcamp results array")?;
    let mut out = Vec::new();
    for item in results {
        let Some(o) = item.as_obj() else { continue };
        let kind = o.get("type").and_then(|v| v.as_str()).unwrap_or("");
        if !matches!(kind, "t" | "a") {
            continue;
        }
        let title = o
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if title.is_empty() {
            continue;
        }
        let artist = o
            .get("band_name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let release = o
            .get("album_name")
            .and_then(|v| v.as_str())
            .unwrap_or(if kind == "a" { "Album" } else { "" })
            .trim()
            .to_string();
        let url = o
            .get("url")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        out.push(CatalogTrack {
            source_label: "Bandcamp".to_string(),
            provider: Some(Provider::Bandcamp),
            title,
            artist,
            release,
            duration_secs: None,
            bpm: None,
            key: None,
            url,
        });
    }
    Ok(out)
}

pub fn parse_musicbrainz_recordings(json_str: &str) -> Result<Vec<CatalogTrack>, String> {
    let val = JsonVal::parse(json_str).map_err(|e| format!("MusicBrainz JSON error: {e}"))?;
    let obj = val.as_obj().ok_or("Expected MusicBrainz JSON object")?;
    let recs = obj
        .get("recordings")
        .and_then(|v| v.as_arr())
        .ok_or("Missing recordings array")?;
    let mut out = Vec::new();
    for item in recs {
        let Some(o) = item.as_obj() else { continue };
        let title = o
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if title.is_empty() {
            continue;
        }
        let mut artist_parts = Vec::new();
        if let Some(credits) = o.get("artist-credit").and_then(|v| v.as_arr()) {
            for c in credits {
                if let Some(co) = c.as_obj() {
                    if let Some(name) = co.get("name").and_then(|v| v.as_str()) {
                        artist_parts.push(name.trim().to_string());
                    }
                }
            }
        }
        let artist = artist_parts.join(", ");
        let release = o
            .get("releases")
            .and_then(|v| v.as_arr())
            .and_then(|a| a.first())
            .and_then(|r| r.as_obj())
            .and_then(|ro| ro.get("title"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let duration_secs = o
            .get("length")
            .and_then(|v| v.as_u64())
            .map(|ms| (ms / 1000) as u32);
        let mbid = o.get("id").and_then(|v| v.as_str()).unwrap_or("");
        let url = if mbid.is_empty() {
            String::new()
        } else {
            format!("https://musicbrainz.org/recording/{mbid}")
        };
        out.push(CatalogTrack {
            source_label: "MusicBrainz".to_string(),
            provider: None,
            title,
            artist,
            release,
            duration_secs,
            bpm: None,
            key: None,
            url,
        });
    }
    Ok(out)
}

pub fn parse_beatport_search(json_str: &str) -> Result<Vec<CatalogTrack>, String> {
    let val = JsonVal::parse(json_str).map_err(|e| format!("Beatport JSON error: {e}"))?;
    let obj = val.as_obj().ok_or("Expected Beatport JSON object")?;
    let tracks = obj
        .get("tracks")
        .or_else(|| obj.get("results"))
        .and_then(|v| v.as_arr())
        .ok_or("Missing Beatport tracks array")?;
    let mut out = Vec::new();
    for item in tracks {
        let Some(o) = item.as_obj() else { continue };
        let title = o
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if title.is_empty() {
            continue;
        }
        let mix_name = o
            .get("mix_name")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("Original Mix"));
        let full_title = match mix_name {
            Some(m) => format!("{title} ({m})"),
            None => title,
        };
        let mut artists = Vec::new();
        if let Some(arr) = o.get("artists").and_then(|v| v.as_arr()) {
            for a in arr {
                if let Some(name) = a.as_obj().and_then(|ao| ao.get("name")).and_then(|v| v.as_str()) {
                    artists.push(name.trim().to_string());
                }
            }
        }
        let release = o
            .get("release")
            .and_then(|v| v.as_obj())
            .and_then(|ro| ro.get("name"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let duration_secs = o
            .get("length_ms")
            .and_then(|v| v.as_u64())
            .map(|ms| (ms / 1000) as u32);
        let bpm = o
            .get("bpm")
            .and_then(|v| v.as_f64())
            .filter(|&b| b > 0.0)
            .map(|b| b as f32);
        let key = o
            .get("key")
            .and_then(|v| v.as_obj())
            .and_then(|ko| ko.get("name"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let url = o
            .get("url")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        out.push(CatalogTrack {
            source_label: "Beatport".to_string(),
            provider: Some(Provider::Beatport),
            title: full_title,
            artist: artists.join(", "),
            release,
            duration_secs,
            bpm,
            key,
            url,
        });
    }
    Ok(out)
}

pub fn parse_soundcloud_search(json_str: &str) -> Result<Vec<CatalogTrack>, String> {
    let val = JsonVal::parse(json_str).map_err(|e| format!("SoundCloud JSON error: {e}"))?;
    let obj = val.as_obj().ok_or("Expected SoundCloud JSON object")?;
    let col = obj
        .get("collection")
        .and_then(|v| v.as_arr())
        .ok_or("Missing SoundCloud collection array")?;
    let mut out = Vec::new();
    for item in col {
        let Some(o) = item.as_obj() else { continue };
        let title = o
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if title.is_empty() {
            continue;
        }
        let artist = o
            .get("user")
            .and_then(|v| v.as_obj())
            .and_then(|uo| uo.get("username"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let release = o
            .get("genre")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let duration_secs = o
            .get("duration")
            .and_then(|v| v.as_u64())
            .map(|ms| (ms / 1000) as u32);
        let url = o
            .get("permalink_url")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        out.push(CatalogTrack {
            source_label: "SoundCloud".to_string(),
            provider: Some(Provider::SoundCloud),
            title,
            artist,
            release,
            duration_secs,
            bpm: None,
            key: None,
            url,
        });
    }
    Ok(out)
}

pub fn parse_tidal_search(json_str: &str) -> Result<Vec<CatalogTrack>, String> {
    let val = JsonVal::parse(json_str).map_err(|e| format!("Tidal JSON error: {e}"))?;
    let obj = val.as_obj().ok_or("Expected Tidal JSON object")?;
    let items = obj
        .get("items")
        .and_then(|v| v.as_arr())
        .ok_or("Missing Tidal items array")?;
    let mut out = Vec::new();
    for item in items {
        let Some(o) = item.as_obj() else { continue };
        let title = o
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if title.is_empty() {
            continue;
        }
        let mut artists = Vec::new();
        if let Some(arr) = o.get("artists").and_then(|v| v.as_arr()) {
            for a in arr {
                if let Some(name) = a.as_obj().and_then(|ao| ao.get("name")).and_then(|v| v.as_str()) {
                    artists.push(name.trim().to_string());
                }
            }
        }
        let release = o
            .get("album")
            .and_then(|v| v.as_obj())
            .and_then(|ao| ao.get("title"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let duration_secs = o.get("duration").and_then(|v| v.as_u64()).map(|s| s as u32);
        let bpm = o
            .get("bpm")
            .and_then(|v| v.as_f64())
            .filter(|&b| b > 0.0)
            .map(|b| b as f32);
        let url = o
            .get("url")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        out.push(CatalogTrack {
            source_label: "Tidal".to_string(),
            provider: Some(Provider::Tidal),
            title,
            artist: artists.join(", "),
            release,
            duration_secs,
            bpm,
            key: None,
            url,
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn streaming_config_roundtrips_via_temp_file() {
        let dir = std::env::temp_dir().join(format!("crate-stream-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let cfg_path = dir.join("streaming.json");

        let mut cfg = StreamingConfig::default();
        let bc = cfg.get_mut(Provider::Bandcamp);
        bc.account_name = "dj_test".into();
        bc.connected = true;
        bc.last_checked_ms = Some(1700000100000);
        let bp = cfg.get_mut(Provider::Beatport);
        bp.token_or_key = "tok\"123\\abc".into();
        bp.last_error = Some("HTTP 401".into());

        save_config_to(&cfg_path, &cfg).unwrap();
        let raw_json = fs::read_to_string(&cfg_path).unwrap();
        #[cfg(windows)]
        {
            assert!(raw_json.contains("\"token_or_key_dpapi\":"), "expected DPAPI field in JSON: {raw_json}");
            assert!(!raw_json.contains("tok\\\"123\\\\abc"), "must never store plaintext token: {raw_json}");
        }
        let loaded = load_config_from(&cfg_path);
        assert_eq!(loaded, cfg);
        assert_eq!(loaded.connected_count(), 1);

        // Corrupt DPAPI blob falls back cleanly for token_or_key while keeping non-secret fields
        let bad_json = r#"{"providers":[{"provider":"beatport","account_name":"dj_bp","token_or_key_dpapi":"deadbeef","connected":false,"last_checked_ms":123,"last_error":"expired"}]}"#;
        fs::write(&cfg_path, bad_json).unwrap();
        let fallback = load_config_from(&cfg_path);
        let fbp = fallback.get(Provider::Beatport);
        assert_eq!(fbp.account_name, "dj_bp");
        assert_eq!(fbp.token_or_key, "");
        assert_eq!(fbp.last_error.as_deref(), Some("expired"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn parses_bandcamp_musicbrainz_beatport_soundcloud_and_tidal_responses() {
        let bc_json = r#"{
            "stat": "ok",
            "results": [
                {"type": "t", "name": "Midnight Groove", "band_name": "Kerri Chandler", "album_name": "Atmosphere EP", "url": "https://bandcamp.com/track/1"},
                {"type": "b", "name": "Ignored Band Entry", "band_name": "Nobody"}
            ]
        }"#;
        let bc = parse_bandcamp_autocomplete(bc_json).unwrap();
        assert_eq!(bc.len(), 1);
        assert_eq!(bc[0].want_query(), "Kerri Chandler - Midnight Groove");

        let mb_json = r#"{
            "recordings": [
                {
                    "id": "rec-123",
                    "title": "Da Funk",
                    "length": 328000,
                    "artist-credit": [{"name": "Daft Punk"}],
                    "releases": [{"title": "Homework"}]
                }
            ]
        }"#;
        let mb = parse_musicbrainz_recordings(mb_json).unwrap();
        assert_eq!(mb.len(), 1);
        assert_eq!(mb[0].duration_text(), "5:28");
        assert_eq!(mb[0].release, "Homework");

        let bp_json = r#"{
            "tracks": [
                {
                    "name": "Deep Inside",
                    "mix_name": "Extended Mix",
                    "length_ms": 402000,
                    "bpm": 124,
                    "artists": [{"name": "Hardrive"}],
                    "release": {"name": "Classic House"},
                    "key": {"name": "A Minor"},
                    "url": "https://beatport.com/track/deep-inside/1"
                }
            ]
        }"#;
        let bp = parse_beatport_search(bp_json).unwrap();
        assert_eq!(bp[0].title, "Deep Inside (Extended Mix)");
        assert_eq!(bp[0].bpm, Some(124.0));
        assert_eq!(bp[0].key.as_deref(), Some("A Minor"));

        let sc_json = r#"{
            "collection": [
                {"title": "Warehouse Dub", "duration": 245000, "genre": "Techno", "permalink_url": "https://soundcloud.com/x/y", "user": {"username": "dj_sc"}}
            ]
        }"#;
        let sc = parse_soundcloud_search(sc_json).unwrap();
        assert_eq!(sc[0].artist, "dj_sc");
        assert_eq!(sc[0].duration_text(), "4:05");

        let td_json = r#"{
            "items": [
                {"title": "Music Sounds Better With You", "duration": 404, "bpm": 124, "artists": [{"name": "Stardust"}], "album": {"title": "Single"}, "url": "https://tidal.com/browse/track/1"}
            ]
        }"#;
        let td = parse_tidal_search(td_json).unwrap();
        assert_eq!(td[0].want_query(), "Stardust - Music Sounds Better With You");
    }

    #[test]
    fn add_to_wantlist_appends_and_deduplicates_without_touching_library() {
        let dir = std::env::temp_dir().join(format!("crate-stream-want-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let wpath = dir.join("wantlist.json");
        assert_eq!(
            soulseek::append_wantlist_query_to(&wpath, "Daft Punk - Da Funk").unwrap(),
            true
        );
        assert_eq!(
            soulseek::append_wantlist_query_to(&wpath, "daft punk - da funk").unwrap(),
            false
        );
        let loaded = soulseek::load_wantlist_from(&wpath);
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].query, "Daft Punk - Da Funk");
        let _ = fs::remove_dir_all(&dir);
    }
}
