//! Suite manifest helpers and GitHub Release manifest reader for `combine-package-manager`.

use crate::{check_update, ComponentId, ComponentRelease, SemVer, UpdateStatus};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

pub const DEFAULT_GITHUB_REPO: &str = "nozinoz/combine-suite-releases";

/// Per-component GitHub release repository mapping (unified `combine-suite` feed).
pub fn github_repo_for(_id: ComponentId) -> &'static str {
    DEFAULT_GITHUB_REPO
}

#[derive(Debug, Deserialize)]
struct GitHubAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
}

#[derive(Debug, Deserialize)]
struct GitHubRelease {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    published_at: Option<String>,
    html_url: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    assets: Vec<GitHubAsset>,
}

fn extract_sha256_from_body(body: Option<&str>) -> String {
    let Some(text) = body else {
        return String::new();
    };
    for line in text.lines() {
        let lower = line.to_ascii_lowercase();
        if let Some(pos) = lower.find("sha-256:") {
            let rest = line[pos + 8..].trim();
            let token: String = rest
                .chars()
                .take_while(|c| c.is_ascii_hexdigit())
                .collect();
            if token.len() == 64 {
                return token.to_ascii_uppercase();
            }
        }
    }
    String::new()
}

/// UI-facing summary of a component's installed and available release state.
#[derive(Debug, Clone, Serialize)]
pub struct ComponentView {
    pub id: ComponentId,
    pub slug: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub installed_version: Option<String>,
    pub previous_version: Option<String>,
    pub available_version: String,
    pub status: UpdateStatus,
    pub download_url: String,
    pub sha256: String,
    pub min_api_version: u32,
    pub size_bytes: u64,
    pub changelog: String,
    pub health: &'static str,
    pub last_used: Option<String>,
    pub disk_bytes: u64,
    pub published_at: Option<String>,
}

/// Embedded Ed25519 release public key (32 bytes) for verifying signed `manifest.json` payloads.
pub const RELEASE_PUBLIC_KEY_ED25519: [u8; 32] = [
    0x17, 0x45, 0xd8, 0x52, 0x2f, 0x6d, 0xf5, 0xca, 0xdd, 0xfd, 0xbc, 0xc4, 0x0b, 0xdb, 0x13, 0xf9,
    0xd8, 0xea, 0xf7, 0x5a, 0x5e, 0x0d, 0xa2, 0x51, 0x45, 0x90, 0xcb, 0xf1, 0xc1, 0x6e, 0xee, 0x1f,
];

/// On-disk / remote `manifest.json` schema for the Combine suite.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SuiteManifest {
    pub schema_version: u32,
    #[serde(default)]
    pub generated_at: Option<String>,
    #[serde(default)]
    pub signature: Option<String>,
    #[serde(default)]
    pub signature_ed25519: Option<String>,
    pub components: Vec<ComponentRelease>,
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub release_dates: HashMap<String, String>,
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub release_sizes: HashMap<String, u64>,
}

/// Parse a per-component release tag such as `decks-v1.2.1` or `package-manager-v0.1.0`.
pub fn parse_component_tag(tag: &str) -> Option<(ComponentId, SemVer)> {
    let (slug, ver_str) = tag.trim().rsplit_once("-v")?;
    let id = ComponentId::from_slug(slug)?;
    let ver = SemVer::parse(ver_str)?;
    Some((id, ver))
}

/// Build the default local suite manifest for all 9 components (offline-safe fallback).
pub fn default_suite_manifest() -> Vec<ComponentRelease> {
    ComponentId::ALL
        .into_iter()
        .map(|id| {
            let (ver, sha256, download_url) = match id {
                ComponentId::Decks => (
                    SemVer { major: 2, minor: 3, patch: 1 },
                    String::new(),
                    "https://github.com/nozinoz/combine-suite-releases/releases/download/decks-v2.3.1/decks-v2.3.1-win64.zip".to_string(),
                ),
                ComponentId::Crate => (
                    SemVer { major: 0, minor: 7, patch: 1 },
                    String::new(),
                    "https://github.com/nozinoz/combine-suite-releases/releases/download/crate-v0.7.1/crate-v0.7.1-win64.zip".to_string(),
                ),
                ComponentId::Console => (
                    SemVer { major: 0, minor: 7, patch: 2 },
                    String::new(),
                    "https://github.com/nozinoz/combine-suite-releases/releases/download/console-v0.7.2/console-v0.7.2-win64.zip".to_string(),
                ),
                ComponentId::Trellis => (
                    SemVer { major: 0, minor: 5, patch: 0 },
                    String::new(),
                    "https://github.com/nozinoz/combine-suite-releases/releases/download/trellis-v0.5.0/trellis-v0.5.0-win64.zip".to_string(),
                ),
                ComponentId::Kit => (
                    SemVer { major: 0, minor: 3, patch: 3 },
                    String::new(),
                    "https://github.com/nozinoz/combine-suite-releases/releases/download/kit-v0.3.3/kit-v0.3.3-win64.zip".to_string(),
                ),
                ComponentId::Assist => (
                    SemVer { major: 0, minor: 5, patch: 0 },
                    String::new(),
                    "https://github.com/nozinoz/combine-suite-releases/releases/download/assist-v0.5.0/assist-v0.5.0-win64.zip".to_string(),
                ),
                ComponentId::Link => (
                    SemVer { major: 0, minor: 5, patch: 1 },
                    String::new(),
                    "https://github.com/nozinoz/combine-suite-releases/releases/download/link-v0.5.1/link-v0.5.1-win64.zip".to_string(),
                ),
                ComponentId::PackageManager => (
                    SemVer { major: 0, minor: 7, patch: 1 },
                    String::new(),
                    "https://github.com/nozinoz/combine-suite-releases/releases/download/package-manager-v0.7.1/combine-package-manager-v0.7.1-windows-x64.zip".to_string(),
                ),
                ComponentId::Synth => (
                    SemVer { major: 0, minor: 5, patch: 1 },
                    String::new(),
                    "https://github.com/nozinoz/combine-suite-releases/releases/download/synth-v0.5.1/synth-v0.5.1-win64.zip".to_string(),
                ),
            };
            ComponentRelease {
                id,
                version: ver,
                min_api_version: combine_api::API_VERSION,
                sha256,
                download_url,
            }
        })
        .collect()
}

/// Mapped executable filename for runnable desktop components.
pub const fn component_exe_name(id: ComponentId) -> Option<&'static str> {
    match id {
        ComponentId::Decks => Some("decks.exe"),
        ComponentId::Crate => Some("crate.exe"),
        ComponentId::Console => Some("console.exe"),
        ComponentId::Trellis => Some("trellis.exe"),
        ComponentId::Kit => Some("combine-kit.exe"),
        ComponentId::Assist => Some("combine-assist.exe"),
        ComponentId::Link => Some("combine-link.exe"),
        ComponentId::PackageManager => Some("combine-package-manager.exe"),
        ComponentId::Synth => Some("synth.exe"),
    }
}

/// Resolve the on-disk executable path for `id` (configured install dir or adjacent to `current_exe`).
pub fn find_component_exe(id: ComponentId) -> Option<PathBuf> {
    let exe_name = component_exe_name(id)?;
    let in_install = install_dir_for(id.slug()).join(exe_name);
    if in_install.is_file() {
        return Some(in_install);
    }
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join(exe_name)))
        .filter(|p| p.is_file())
}

/// True if the component's executable actually exists on disk (or is the running Package Manager).
pub fn component_is_on_disk(id: ComponentId) -> bool {
    if id == ComponentId::PackageManager {
        return true;
    }
    find_component_exe(id).is_some()
}

/// Parse a `version=X.Y.Z` token from a component's `--build-info` stdout line.
pub fn parse_build_info_version(output: &str) -> Option<SemVer> {
    for token in output.split_whitespace() {
        if let Some(raw_ver) = token.strip_prefix("version=") {
            if let Some(ver) = SemVer::parse(raw_ver) {
                return Some(ver);
            }
        }
    }
    None
}

/// Probe an installed binary's version via `--build-info` (never `--help`/`-h`).
/// Returns `None` if the binary is not a valid executable, times out, or does not emit `version=X.Y.Z`.
pub fn probe_binary_build_info_version(exe_path: &Path) -> Option<SemVer> {
    if !exe_path.is_file() {
        return None;
    }
    #[cfg(windows)]
    {
        let mut head = [0u8; 2];
        let mut file = fs::File::open(exe_path).ok()?;
        if file.read_exact(&mut head).is_err() || &head != b"MZ" {
            return None;
        }
    }

    let mut cmd = std::process::Command::new(exe_path);
    cmd.arg("--build-info")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = cmd.spawn().ok()?;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                if !status.success() {
                    return None;
                }
                let mut stdout_str = String::new();
                if let Some(mut out) = child.stdout.take() {
                    let _ = out.read_to_string(&mut stdout_str);
                }
                return parse_build_info_version(&stdout_str);
            }
            Ok(None) if std::time::Instant::now() < deadline => {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            Ok(None) | Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

/// Detect installed version for a component on disk by probing `--build-info`
/// (or `CARGO_PKG_VERSION` for Package Manager), avoiding stale hardcoded version guesses.
pub fn default_installed_version(id: ComponentId) -> Option<SemVer> {
    if id == ComponentId::PackageManager {
        return SemVer::parse(env!("CARGO_PKG_VERSION"));
    }
    let exe = find_component_exe(id)?;
    probe_binary_build_info_version(&exe)
}

/// Path to the local installed-versions registry (`%LOCALAPPDATA%/Combine/installed.json`).
pub fn installed_state_path() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("Combine").join("installed.json")
}

/// Path to the cached suite manifest (`%LOCALAPPDATA%/Combine/manifest.json`).
pub fn manifest_cache_path() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("Combine").join("manifest.json")
}

/// Parse a `manifest.json` string into a `SuiteManifest`.
pub fn parse_manifest_json(json: &str) -> Result<SuiteManifest, String> {
    serde_json::from_str(json).map_err(|e| format!("Failed to parse manifest.json: {e}"))
}

/// Load a `SuiteManifest` from disk.
pub fn load_manifest_file(path: &Path) -> Result<SuiteManifest, String> {
    let raw = fs::read_to_string(path)
        .map_err(|e| format!("Failed to read {}: {e}", path.display()))?;
    parse_manifest_json(&raw)
}

/// Save a `SuiteManifest` to disk as pretty-printed JSON.
pub fn save_manifest_file(path: &Path, manifest: &SuiteManifest) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create manifest dir: {e}"))?;
    }
    let json = serde_json::to_string_pretty(manifest)
        .map_err(|e| format!("Failed to serialize manifest.json: {e}"))?;
    fs::write(path, json).map_err(|e| format!("Failed to write {}: {e}", path.display()))
}

/// Fetch a `manifest.json` from a remote URL.
pub fn fetch_manifest_url(url: &str) -> Result<SuiteManifest, String> {
    let resp = ureq::get(url)
        .set("User-Agent", concat!("combine-package-manager/", env!("CARGO_PKG_VERSION")))
        .set("Accept", "application/json")
        .call()
        .map_err(|e| format!("Manifest fetch failed: {e}"))?;
    let body = resp
        .into_string()
        .map_err(|e| format!("Failed to read manifest response: {e}"))?;
    parse_manifest_json(&body)
}

fn load_recorded_versions_raw(path: &Path) -> HashMap<ComponentId, SemVer> {
    let mut map = HashMap::new();
    let Ok(raw) = fs::read_to_string(path) else {
        return map;
    };
    let Ok(parsed) = serde_json::from_str::<HashMap<String, String>>(&raw) else {
        return map;
    };
    for (slug, ver_str) in parsed {
        if let (Some(id), Some(ver)) = (ComponentId::from_slug(&slug), SemVer::parse(&ver_str)) {
            map.insert(id, ver);
        }
    }
    map
}

/// Record an installed component version in `installed.json`.
pub fn record_installed_version(path: &Path, id: ComponentId, version: SemVer) -> Result<(), String> {
    let mut map = load_recorded_versions_raw(path);
    map.insert(id, version);
    let serializable: HashMap<&'static str, String> = map
        .into_iter()
        .map(|(k, v)| (k.slug(), v.to_string()))
        .collect();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create installed state dir: {e}"))?;
    }
    let json = serde_json::to_string_pretty(&serializable)
        .map_err(|e| format!("Failed to serialize installed.json: {e}"))?;
    fs::write(path, json).map_err(|e| format!("Failed to write {}: {e}", path.display()))
}

/// Load installed component versions from a JSON map (`slug -> "major.minor.patch"`),
/// falling back to `--build-info` probing via `default_installed_version` only for components
/// not already recorded in `path`.
pub fn load_installed_versions(path: &Path) -> HashMap<ComponentId, SemVer> {
    let mut map = load_recorded_versions_raw(path);
    for id in ComponentId::ALL {
        if !map.contains_key(&id) {
            if let Some(ver) = default_installed_version(id) {
                map.insert(id, ver);
            }
        }
    }
    if let Some(self_ver) = SemVer::parse(env!("CARGO_PKG_VERSION")) {
        map.insert(ComponentId::PackageManager, self_ver);
    }
    map
}

/// Verify SHA-256 digest of downloaded bytes against an expected hex string.
/// Empty `expected_hex` is rejected.
pub fn verify_sha256(bytes: &[u8], expected_hex: &str) -> Result<(), String> {
    let expected = expected_hex.trim();
    if expected.is_empty() {
        return Err("SHA-256 hash is required (empty hash rejected)".to_string());
    }
    let digest = Sha256::digest(bytes);
    let actual: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    if actual.eq_ignore_ascii_case(expected) {
        Ok(())
    } else {
        Err(format!("SHA-256 mismatch: expected {expected}, got {actual}"))
    }
}

/// Compute the canonical SHA-256 signature of a `SuiteManifest`'s `components` payload.
pub fn compute_manifest_signature(manifest: &SuiteManifest) -> Result<String, String> {
    let payload = serde_json::to_vec(&manifest.components)
        .map_err(|e| format!("Failed to serialize manifest payload: {e}"))?;
    let digest = Sha256::digest(&payload);
    Ok(digest.iter().map(|b| format!("{b:02x}")).collect())
}

/// Verify that a `SuiteManifest` carries a valid non-empty `signature` matching its `components` payload.
pub fn verify_manifest_signature(manifest: &SuiteManifest) -> Result<(), String> {
    let sig = manifest
        .signature
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "Manifest signature is missing".to_string())?;
    let expected = compute_manifest_signature(manifest)?;
    if sig.eq_ignore_ascii_case(&expected) {
        Ok(())
    } else {
        Err(format!("Manifest signature mismatch: expected {expected}, got {sig}"))
    }
}

/// Persistent Package Manager configuration (`%LOCALAPPDATA%/Combine/config.json`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PackageManagerConfig {
    pub install_dir: String,
    pub auto_update: bool,
    pub pre_release: bool,
    pub gig_lock: bool,
    pub theme: String,
    #[serde(default = "default_update_policy")]
    pub global_update_policy: String,
    #[serde(default)]
    pub update_policies: HashMap<String, String>,
    #[serde(default)]
    pub onboarding_done: bool,
    #[serde(default)]
    pub start_with_windows: bool,
}

fn default_update_policy() -> String {
    "notify".to_string()
}

pub fn default_install_root() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("Combine")
}

/// Case-insensitive `%VAR%` token replacement helper.
fn replace_env_token_ci(input: &str, token: &str, env_key: &str) -> String {
    let lower_in = input.to_ascii_lowercase();
    let lower_tok = token.to_ascii_lowercase();
    let Some(pos) = lower_in.find(&lower_tok) else {
        return input.to_string();
    };
    let Some(val) = std::env::var_os(env_key) else {
        return input.to_string();
    };
    let val_str = val.to_string_lossy();
    let mut out = String::with_capacity(input.len() + val_str.len());
    out.push_str(&input[..pos]);
    out.push_str(&val_str);
    out.push_str(&input[pos + token.len()..]);
    out
}

/// Resolve and sanitize a configured install root directory.
/// Expands `%LOCALAPPDATA%`, `%APPDATA%`, `%USERPROFILE%`, `%PROGRAMDATA%` (case-insensitively),
/// strips accidental trailing `\bin`, and falls back to `%LOCALAPPDATA%\Combine` if empty,
/// relative, or still containing unexpanded `%` placeholders.
pub fn resolve_install_root(raw: &str) -> PathBuf {
    let trimmed = raw.trim().trim_matches('"');
    if trimmed.is_empty() {
        return default_install_root();
    }
    let mut expanded = trimmed.to_string();
    for (tok, key) in [
        ("%LOCALAPPDATA%", "LOCALAPPDATA"),
        ("%APPDATA%", "APPDATA"),
        ("%USERPROFILE%", "USERPROFILE"),
        ("%PROGRAMDATA%", "PROGRAMDATA"),
    ] {
        expanded = replace_env_token_ci(&expanded, tok, key);
    }
    if expanded.contains('%') {
        return default_install_root();
    }
    let mut candidate = PathBuf::from(&expanded);
    if !candidate.is_absolute() {
        return default_install_root();
    }
    if candidate
        .file_name()
        .and_then(|n| n.to_str())
        .map(|n| n.eq_ignore_ascii_case("bin"))
        .unwrap_or(false)
    {
        if let Some(parent) = candidate.parent() {
            candidate = parent.to_path_buf();
        }
    }
    candidate
}

impl Default for PackageManagerConfig {
    fn default() -> Self {
        Self {
            install_dir: default_install_root().to_string_lossy().to_string(),
            auto_update: true,
            pre_release: false,
            gig_lock: false,
            theme: "dark".to_string(),
            global_update_policy: default_update_policy(),
            update_policies: HashMap::new(),
            onboarding_done: false,
            start_with_windows: false,
        }
    }
}

/// Path to `%LOCALAPPDATA%/Combine/config.json`.
pub fn config_path() -> PathBuf {
    default_install_root().join("config.json")
}

/// Load `PackageManagerConfig` from `path`, normalizing `install_dir` and self-healing `config.json` if needed.
pub fn load_config(path: &Path) -> PackageManagerConfig {
    let Ok(raw) = fs::read_to_string(path) else {
        return PackageManagerConfig::default();
    };
    let mut cfg: PackageManagerConfig = serde_json::from_str(&raw).unwrap_or_default();
    let normalized = resolve_install_root(&cfg.install_dir)
        .to_string_lossy()
        .to_string();
    if cfg.install_dir != normalized {
        cfg.install_dir = normalized;
        let _ = save_config(path, &cfg);
    }
    cfg
}

/// Save `PackageManagerConfig` to `path`, always persisting a resolved absolute `install_dir`.
pub fn save_config(path: &Path, cfg: &PackageManagerConfig) -> Result<(), String> {
    let mut clean = cfg.clone();
    clean.install_dir = resolve_install_root(&clean.install_dir)
        .to_string_lossy()
        .to_string();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create config dir: {e}"))?;
    }
    let json = serde_json::to_string_pretty(&clean)
        .map_err(|e| format!("Failed to serialize config.json: {e}"))?;
    fs::write(path, json).map_err(|e| format!("Failed to write {}: {e}", path.display()))
}

/// A single GitHub release entry for a component (for version picker & release notes).
#[derive(Debug, Clone, Serialize)]
pub struct ReleaseEntry {
    pub tag_name: String,
    pub version: String,
    pub body: String,
    pub download_url: String,
    pub sha256: String,
    pub published_at: String,
    pub prerelease: bool,
}

fn github_http_agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(std::time::Duration::from_secs(15))
        .timeout_read(std::time::Duration::from_secs(45))
        .build()
}

fn fetch_all_github_releases(repo: &str) -> Result<Vec<GitHubRelease>, String> {
    let agent = github_http_agent();
    let mut all_releases: Vec<GitHubRelease> = Vec::new();
    for page in 1..=10 {
        let url = format!("https://api.github.com/repos/{repo}/releases?per_page=100&page={page}");
        let resp = agent
            .get(&url)
            .set("User-Agent", concat!("combine-package-manager/", env!("CARGO_PKG_VERSION")))
            .set("Accept", "application/vnd.github+json")
            .call()
            .map_err(|e| format!("GitHub API request failed: {e}"))?;
        let body = resp
            .into_string()
            .map_err(|e| format!("Failed to read GitHub API response: {e}"))?;
        let mut page_releases: Vec<GitHubRelease> = serde_json::from_str(&body)
            .map_err(|e| format!("Failed to parse GitHub releases JSON: {e}"))?;
        let count = page_releases.len();
        all_releases.append(&mut page_releases);
        if count < 100 {
            break;
        }
    }
    Ok(all_releases)
}

fn filter_component_releases(releases: Vec<GitHubRelease>, target_id: ComponentId) -> Vec<ReleaseEntry> {
    let mut out = Vec::new();
    for rel in releases {
        if rel.draft {
            continue;
        }
        let Some((id, ver)) = parse_component_tag(&rel.tag_name) else {
            continue;
        };
        if id != target_id {
            continue;
        }
        let download_url = rel
            .assets
            .iter()
            .find(|a| a.name.ends_with(".zip") || a.name.ends_with(".msi") || a.name.ends_with(".exe"))
            .map(|a| a.browser_download_url.clone())
            .unwrap_or(rel.html_url);
        let sha256 = extract_sha256_from_body(rel.body.as_deref());
        out.push(ReleaseEntry {
            tag_name: rel.tag_name,
            version: ver.to_string(),
            body: rel.body.unwrap_or_default(),
            download_url,
            sha256,
            published_at: rel.published_at.unwrap_or_default(),
            prerelease: rel.prerelease,
        });
    }
    out
}

/// Fetch all non-draft GitHub releases for `slug` from `repo` (paginating up to 10x100 pages).
pub fn list_component_releases(repo: &str, slug: &str) -> Result<Vec<ReleaseEntry>, String> {
    let Some(target_id) = ComponentId::from_slug(slug) else {
        return Err(format!("Unknown component '{slug}'"));
    };
    let releases = fetch_all_github_releases(repo)?;
    Ok(filter_component_releases(releases, target_id))
}

/// Generate an Ed25519 keypair, returning `(pkcs8_hex, pubkey_hex)`.
pub fn keygen_ed25519() -> Result<(String, String), String> {
    use ring::signature::{Ed25519KeyPair, KeyPair};
    let rng = ring::rand::SystemRandom::new();
    let pkcs8 = Ed25519KeyPair::generate_pkcs8(&rng)
        .map_err(|_| "Failed to generate Ed25519 keypair".to_string())?;
    let kp = Ed25519KeyPair::from_pkcs8(pkcs8.as_ref())
        .map_err(|_| "Failed to parse generated PKCS8 key".to_string())?;
    let pkcs8_hex: String = pkcs8.as_ref().iter().map(|b| format!("{b:02x}")).collect();
    let pub_hex: String = kp.public_key().as_ref().iter().map(|b| format!("{b:02x}")).collect();
    Ok((pkcs8_hex, pub_hex))
}

/// Sign `manifest.components` using a hex-encoded PKCS8 Ed25519 key, setting `manifest.signature_ed25519`.
pub fn sign_manifest_ed25519(manifest: &mut SuiteManifest, pkcs8_hex: &str) -> Result<String, String> {
    use ring::signature::Ed25519KeyPair;
    let pkcs8_bytes = (0..pkcs8_hex.trim().len())
        .step_by(2)
        .map(|i| u8::from_str_radix(pkcs8_hex.trim().get(i..i + 2).unwrap_or(""), 16))
        .collect::<Result<Vec<u8>, _>>()
        .map_err(|_| "Invalid hex in Ed25519 PKCS8 key".to_string())?;
    let kp = Ed25519KeyPair::from_pkcs8(&pkcs8_bytes)
        .map_err(|_| "Invalid Ed25519 PKCS8 key".to_string())?;
    let payload = serde_json::to_vec(&manifest.components)
        .map_err(|e| format!("Failed to serialize manifest payload: {e}"))?;
    let sig = kp.sign(&payload);
    let sig_hex: String = sig.as_ref().iter().map(|b| format!("{b:02x}")).collect();
    manifest.signature_ed25519 = Some(sig_hex.clone());
    Ok(sig_hex)
}

/// Verify `signature_ed25519` (hex-encoded 64-byte Ed25519 signature) over canonical `components` JSON.
/// Falls back to `verify_manifest_signature` (SHA-256) for unsigned local/fallback manifests.
pub fn verify_manifest_ed25519(manifest: &SuiteManifest, pub_key_bytes: &[u8]) -> Result<(), String> {
    if let Some(sig_hex) = manifest.signature_ed25519.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let sig_bytes = (0..sig_hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(sig_hex.get(i..i + 2).unwrap_or(""), 16))
            .collect::<Result<Vec<u8>, _>>()
            .map_err(|_| "Invalid hex in signature_ed25519".to_string())?;
        let payload = serde_json::to_vec(&manifest.components)
            .map_err(|e| format!("Failed to serialize manifest payload: {e}"))?;
        let pk = ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, pub_key_bytes);
        return pk
            .verify(&payload, &sig_bytes)
            .map_err(|_| "Ed25519 manifest signature verification failed".to_string());
    }
    verify_manifest_signature(manifest)
}

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Run a hidden, non-interactive PowerShell command with zero console popup or window flash.
pub fn run_powershell_hidden(script: &str) -> Result<(), String> {
    let wrapped = format!("$ErrorActionPreference = 'Stop'; {script}");
    let mut cmd = std::process::Command::new("powershell");
    cmd.args([
        "-NoProfile",
        "-NonInteractive",
        "-WindowStyle",
        "Hidden",
        "-Command",
        &wrapped,
    ]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let output = cmd
        .output()
        .map_err(|e| format!("Failed to invoke PowerShell: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        if stderr.is_empty() {
            return Err(format!("PowerShell exited with status {}", output.status));
        }
        return Err(stderr);
    }
    Ok(())
}

/// Check whether a component's process is currently running so background updates never interrupt live use.
pub fn is_component_process_running(id: ComponentId) -> bool {
    let Some(exe) = component_exe_name(id) else {
        return false;
    };
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let filter = format!("IMAGENAME eq {exe}");
        let Ok(out) = std::process::Command::new("tasklist")
            .args(["/FI", &filter, "/NH"])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
        else {
            return false;
        };
        let stdout = String::from_utf8_lossy(&out.stdout).to_ascii_lowercase();
        stdout.contains(&exe.to_ascii_lowercase())
    }
    #[cfg(not(windows))]
    {
        let _ = exe;
        false
    }
}

fn shortcut_display_name(id: ComponentId) -> &'static str {
    match id {
        ComponentId::Decks => "Combine DECKS",
        ComponentId::Crate => "Combine Crate",
        ComponentId::Console => "Combine Console",
        ComponentId::PackageManager => "Combine Package Manager",
        _ => id.display_name(),
    }
}

/// Create or update the per-user Windows Start Menu shortcut under `Programs\Combine Suite\`.
pub fn ensure_start_menu_shortcut(id: ComponentId, target_exe: &Path) -> Result<(), String> {
    if !target_exe.is_file() {
        return Ok(());
    }
    let Some(appdata) = std::env::var_os("APPDATA").map(PathBuf::from) else {
        return Ok(());
    };
    let menu_dir = appdata
        .join("Microsoft")
        .join("Windows")
        .join("Start Menu")
        .join("Programs")
        .join("Combine Suite");
    let _ = fs::create_dir_all(&menu_dir);
    let lnk_path = menu_dir.join(format!("{}.lnk", shortcut_display_name(id)));
    let work_dir = target_exe.parent().unwrap_or_else(|| Path::new(""));
    let escape = |p: &Path| p.to_string_lossy().replace('\'', "''");
    let script = format!(
        "$ws = New-Object -ComObject WScript.Shell; $s = $ws.CreateShortcut('{}'); $s.TargetPath = '{}'; $s.WorkingDirectory = '{}'; $s.Description = '{}'; $s.Save()",
        escape(&lnk_path),
        escape(target_exe),
        escape(work_dir),
        id.description().replace('\'', "''")
    );
    let _ = run_powershell_hidden(&script);
    Ok(())
}

/// Remove the per-user Windows Start Menu shortcut when a component is uninstalled.
pub fn remove_start_menu_shortcut(id: ComponentId) {
    let Some(appdata) = std::env::var_os("APPDATA").map(PathBuf::from) else {
        return;
    };
    let lnk_path = appdata
        .join("Microsoft")
        .join("Windows")
        .join("Start Menu")
        .join("Programs")
        .join("Combine Suite")
        .join(format!("{}.lnk", shortcut_display_name(id)));
    let _ = fs::remove_file(lnk_path);
}

/// Register or unregister `CombinePackageManager` (`"<exe>" --minimized`) in `HKCU\...\Run`.
pub fn sync_windows_startup(enabled: bool, pm_exe: &Path) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let run_key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
        if enabled && pm_exe.is_file() {
            let value = format!("\"{}\" --minimized", pm_exe.display());
            let _ = std::process::Command::new("reg")
                .args(["add", run_key, "/v", "CombinePackageManager", "/t", "REG_SZ", "/d", &value, "/f"])
                .creation_flags(CREATE_NO_WINDOW)
                .status();
        } else {
            let _ = std::process::Command::new("reg")
                .args(["delete", run_key, "/v", "CombinePackageManager", "/f"])
                .creation_flags(CREATE_NO_WINDOW)
                .status();
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (enabled, pm_exe);
    }
    Ok(())
}

/// Return the highest available rollback version snapshot for `slug`, if any.
pub fn latest_rollback_version(slug: &str) -> Option<String> {
    let cfg = load_config(&config_path());
    let root = resolve_install_root(&cfg.install_dir);
    let rb_parent = root.join(".rollback").join(slug);
    let mut versions: Vec<SemVer> = fs::read_dir(&rb_parent)
        .ok()?
        .filter_map(|e| e.ok().map(|x| x.path()))
        .filter(|p| p.is_dir())
        .filter_map(|p| p.file_name()?.to_str().and_then(SemVer::parse))
        .collect();
    versions.sort();
    versions.pop().map(|v| v.to_string())
}

fn dir_size_bytes(dir: &Path) -> u64 {
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    let mut total = 0u64;
    for entry in entries.flatten() {
        let path = entry.path();
        if let Ok(meta) = entry.metadata() {
            if meta.is_file() {
                total = total.saturating_add(meta.len());
            } else if meta.is_dir() {
                total = total.saturating_add(dir_size_bytes(&path));
            }
        }
    }
    total
}

/// Archive the current install directory for `slug` under `<install_root>/.rollback/<slug>/<prev_version>/`.
pub fn archive_for_rollback(slug: &str, prev_version: &str) -> Result<(), String> {
    let current = install_dir_for(slug);
    if !current.exists() {
        return Ok(());
    }
    let cfg = load_config(&config_path());
    let root = resolve_install_root(&cfg.install_dir);
    let rb_dir = root.join(".rollback").join(slug).join(prev_version);
    if rb_dir.exists() {
        let _ = fs::remove_dir_all(&rb_dir);
    }
    if let Some(parent) = rb_dir.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Failed creating rollback dir: {e}"))?;
    }
    fs::create_dir_all(&rb_dir).map_err(|e| format!("Failed creating rollback snapshot: {e}"))?;
    if let Ok(entries) = fs::read_dir(&current) {
        for entry in entries.flatten() {
            let src = entry.path();
            if src.is_file() {
                if let Some(name) = src.file_name() {
                    let _ = fs::copy(&src, rb_dir.join(name));
                }
            }
        }
    }
    Ok(())
}

/// Restore the most recent rollback snapshot for `slug` into `install_dir_for(slug)`.
pub fn restore_rollback(slug: &str) -> Result<String, String> {
    if let Some(id) = ComponentId::from_slug(slug) {
        if id != ComponentId::PackageManager && is_component_process_running(id) {
            return Err(format!(
                "Please close {} before rolling back.",
                id.display_name()
            ));
        }
    }
    let cfg = load_config(&config_path());
    let root = resolve_install_root(&cfg.install_dir);
    let rb_parent = root.join(".rollback").join(slug);
    let prev_ver_str = latest_rollback_version(slug)
        .ok_or_else(|| format!("No previous version snapshot found for '{slug}'"))?;
    let latest_rb = rb_parent.join(&prev_ver_str);
    let target = install_dir_for(slug);
    if target.exists() {
        fs::remove_dir_all(&target).map_err(|e| {
            format!("Could not replace {} (close the app if running): {e}", target.display())
        })?;
    }
    if let Some(parent) = target.parent() {
        let _ = fs::create_dir_all(parent);
    }
    fs::rename(&latest_rb, &target).map_err(|e| format!("Rollback restore failed: {e}"))?;
    if let (Some(id), Some(ver)) = (ComponentId::from_slug(slug), SemVer::parse(&prev_ver_str)) {
        let _ = record_installed_version(&installed_state_path(), id, ver);
        if let Some(exe) = component_exe_name(id) {
            let _ = ensure_start_menu_shortcut(id, &target.join(exe));
        }
    }
    Ok(prev_ver_str)
}

fn copy_tree_overwrite(src: &Path, dst: &Path) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|e| format!("Failed creating {}: {e}", dst.display()))?;
    let entries = fs::read_dir(src).map_err(|e| format!("Failed reading {}: {e}", src.display()))?;
    for entry in entries.flatten() {
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if from.is_dir() {
            copy_tree_overwrite(&from, &to)?;
        } else if from.is_file() {
            fs::copy(&from, &to)
                .map_err(|e| format!("Failed copying {} -> {}: {e}", from.display(), to.display()))?;
        }
    }
    Ok(())
}

/// Export installed binaries (and `installed.json` if present) into an offline `.zip` bundle.
pub fn export_offline_bundle_from(
    bin_dir: &Path,
    installed_json_path: &Path,
    dest_zip: &Path,
) -> Result<String, String> {
    if !bin_dir.exists() {
        return Err("No installed apps found to export yet.".to_string());
    }
    if let Some(parent) = dest_zip.parent() {
        if !parent.as_os_str().is_empty() {
            let _ = fs::create_dir_all(parent);
        }
    }
    let stage = std::env::temp_dir().join(format!("combine-offline-export-{}", std::process::id()));
    let _ = fs::remove_dir_all(&stage);
    let stage_bin = stage.join("bin");
    let res = (|| -> Result<(), String> {
        copy_tree_overwrite(bin_dir, &stage_bin)?;
        if installed_json_path.is_file() {
            let _ = fs::copy(installed_json_path, stage.join("installed.json"));
        }
        let script = format!(
            "Compress-Archive -Path '{}' -DestinationPath '{}' -Force",
            stage.join("*").to_string_lossy().replace('\'', "''"),
            dest_zip.to_string_lossy().replace('\'', "''")
        );
        run_powershell_hidden(&script)
            .map_err(|e| format!("Offline bundle export failed: {e}"))
    })();
    let _ = fs::remove_dir_all(&stage);
    res?;
    Ok(format!("Exported offline bundle to {}", dest_zip.display()))
}

/// Export cached `manifest.json` and installed binaries into an offline `.zip` bundle.
pub fn export_offline_bundle(dest_zip: &Path) -> Result<String, String> {
    let cfg = load_config(&config_path());
    let root = resolve_install_root(&cfg.install_dir);
    export_offline_bundle_from(&root.join("bin"), &installed_state_path(), dest_zip)
}

/// Import an offline `.zip` bundle into `bin_dir` and record imported component versions
/// into `installed_json_path` (probing `--build-info` first, falling back to bundled `installed.json`).
pub fn import_offline_bundle_into(
    src_zip: &Path,
    bin_dir: &Path,
    installed_json_path: &Path,
) -> Result<String, String> {
    if !src_zip.is_file() {
        return Err(format!("Bundle file not found: {}", src_zip.display()));
    }
    fs::create_dir_all(bin_dir).map_err(|e| format!("Failed creating bin dir: {e}"))?;

    let stage = std::env::temp_dir().join(format!("combine-offline-import-{}", std::process::id()));
    let _ = fs::remove_dir_all(&stage);
    fs::create_dir_all(&stage).map_err(|e| format!("Failed creating staging dir: {e}"))?;

    let res = (|| -> Result<usize, String> {
        let script = format!(
            "Expand-Archive -LiteralPath '{}' -DestinationPath '{}' -Force",
            src_zip.to_string_lossy().replace('\'', "''"),
            stage.to_string_lossy().replace('\'', "''")
        );
        run_powershell_hidden(&script)
            .map_err(|e| format!("Offline bundle import failed: {e}"))?;

        let bundled_versions = [stage.join("installed.json"), stage.join("bin").join("installed.json")]
            .into_iter()
            .find(|p| p.is_file())
            .map(|p| load_recorded_versions_raw(&p))
            .unwrap_or_default();

        let source_bin = if stage.join("bin").is_dir() {
            stage.join("bin")
        } else {
            stage.clone()
        };
        copy_tree_overwrite(&source_bin, bin_dir)?;
        let _ = fs::remove_file(bin_dir.join("installed.json"));

        let mut recorded = 0usize;
        for id in ComponentId::ALL {
            let Some(exe_name) = component_exe_name(id) else {
                continue;
            };
            let exe_path = bin_dir.join(id.slug()).join(exe_name);
            if !exe_path.is_file() {
                continue;
            }
            let ver_opt = probe_binary_build_info_version(&exe_path)
                .or_else(|| bundled_versions.get(&id).copied())
                .or_else(|| {
                    if id == ComponentId::PackageManager {
                        SemVer::parse(env!("CARGO_PKG_VERSION"))
                    } else {
                        None
                    }
                });
            if let Some(ver) = ver_opt {
                record_installed_version(installed_json_path, id, ver)?;
                recorded += 1;
            }
        }
        Ok(recorded)
    })();
    let _ = fs::remove_dir_all(&stage);
    let recorded = res?;
    Ok(format!(
        "Imported offline bundle from {} ({recorded} component version(s) recorded)",
        src_zip.display()
    ))
}

/// Import an offline `.zip` bundle into `<install_dir>/bin` and update `installed.json`.
pub fn import_offline_bundle(src_zip: &Path) -> Result<String, String> {
    let cfg = load_config(&config_path());
    let root = resolve_install_root(&cfg.install_dir);
    import_offline_bundle_into(src_zip, &root.join("bin"), &installed_state_path())
}

/// Target install directory for a component (`<resolved install_dir>/bin/<slug>`).
pub fn install_dir_for(slug: &str) -> PathBuf {
    let cfg = load_config(&config_path());
    resolve_install_root(&cfg.install_dir).join("bin").join(slug)
}

/// Extract (for `.zip`) or copy (for `.exe`/`.msi`/raw) a downloaded asset into `target_dir`,
/// backing up any existing `target_dir` and rolling back on failure.
pub fn install_downloaded_asset(asset_path: &Path, target_dir: &Path) -> Result<(), String> {
    let stage_dir = target_dir.with_extension("staging");
    let backup_dir = target_dir.with_extension("backup");
    let _ = fs::remove_dir_all(&stage_dir);
    fs::create_dir_all(&stage_dir)
        .map_err(|e| format!("Failed to create staging dir {}: {e}", stage_dir.display()))?;

    let is_zip = asset_path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("zip"))
        .unwrap_or(false);

    if is_zip {
        let script = format!(
            "Expand-Archive -LiteralPath '{}' -DestinationPath '{}' -Force",
            asset_path.to_string_lossy().replace('\'', "''"),
            stage_dir.to_string_lossy().replace('\'', "''")
        );
        if let Err(e) = run_powershell_hidden(&script) {
            let _ = fs::remove_dir_all(&stage_dir);
            return Err(format!("Archive extraction failed: {e}"));
        }
    } else {
        let file_name = asset_path
            .file_name()
            .ok_or_else(|| "Downloaded asset has no filename".to_string())?;
        fs::copy(asset_path, stage_dir.join(file_name)).map_err(|e| {
            let _ = fs::remove_dir_all(&stage_dir);
            format!("Failed to stage asset: {e}")
        })?;
    }

    let had_existing = target_dir.exists();
    if had_existing {
        let _ = fs::remove_dir_all(&backup_dir);
        fs::rename(target_dir, &backup_dir).map_err(|e| {
            let _ = fs::remove_dir_all(&stage_dir);
            if e.kind() == std::io::ErrorKind::PermissionDenied {
                "App is currently running — please close it before updating.".to_string()
            } else {
                format!("Failed to backup existing install: {e}")
            }
        })?;
    }

    if let Some(parent) = target_dir.parent() {
        let _ = fs::create_dir_all(parent);
    }

    if let Err(e) = fs::rename(&stage_dir, target_dir) {
        if had_existing {
            let _ = fs::rename(&backup_dir, target_dir);
        }
        let _ = fs::remove_dir_all(&stage_dir);
        return Err(format!("Failed to place staged install (rolled back): {e}"));
    }

    if had_existing {
        let _ = fs::remove_dir_all(&backup_dir);
    }
    Ok(())
}

/// Strictly verify an Ed25519 signature (never falling back to unsigned SHA-256).
pub fn verify_manifest_ed25519_strict(
    manifest: &SuiteManifest,
    pub_key_bytes: &[u8],
) -> Result<(), String> {
    let has_sig = manifest
        .signature_ed25519
        .as_deref()
        .map(str::trim)
        .is_some_and(|s| !s.is_empty());
    if !has_sig {
        return Err("Manifest missing mandatory signature_ed25519".to_string());
    }
    verify_manifest_ed25519(manifest, pub_key_bytes)
}

/// Atomically stage, SHA-256 + Ed25519 verify, extract, validate, and swap an asset into `target_dir`.
///
/// If manifest Ed25519 verification, asset SHA-256 check, staged extraction, or `post_stage_check`
/// fails at any point, `target_dir` is either untouched or restored atomically from `.backup`,
/// and `.staging` is cleaned up.
pub fn staged_verified_install<F>(
    asset_path: &Path,
    expected_sha256: &str,
    signed_manifest: Option<(&SuiteManifest, &[u8])>,
    target_dir: &Path,
    post_stage_check: F,
) -> Result<(), String>
where
    F: FnOnce(&Path) -> Result<(), String>,
{
    if let Some((manifest, pubkey)) = signed_manifest {
        verify_manifest_ed25519_strict(manifest, pubkey)?;
    }
    let bytes = fs::read(asset_path)
        .map_err(|e| format!("Failed reading staged asset {}: {e}", asset_path.display()))?;
    verify_sha256(&bytes, expected_sha256)?;

    let stage_dir = target_dir.with_extension("staging");
    let backup_dir = target_dir.with_extension("backup");
    let _ = fs::remove_dir_all(&stage_dir);
    fs::create_dir_all(&stage_dir)
        .map_err(|e| format!("Failed to create staging dir {}: {e}", stage_dir.display()))?;

    let is_zip = asset_path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("zip"));
    if is_zip {
        let script = format!(
            "Expand-Archive -LiteralPath '{}' -DestinationPath '{}' -Force -ErrorAction Stop",
            asset_path.to_string_lossy().replace('\'', "''"),
            stage_dir.to_string_lossy().replace('\'', "''")
        );
        if let Err(e) = run_powershell_hidden(&script) {
            let _ = fs::remove_dir_all(&stage_dir);
            return Err(format!("Staged archive extraction failed (aborted): {e}"));
        }
        let has_files = fs::read_dir(&stage_dir)
            .map(|mut rd| rd.next().is_some())
            .unwrap_or(false);
        if !has_files {
            let _ = fs::remove_dir_all(&stage_dir);
            return Err("Staged archive extraction failed (empty archive aborted)".to_string());
        }
    } else {
        let file_name = asset_path
            .file_name()
            .ok_or_else(|| "Staged asset has no filename".to_string())?;
        fs::copy(asset_path, stage_dir.join(file_name)).map_err(|e| {
            let _ = fs::remove_dir_all(&stage_dir);
            format!("Failed to copy asset into staging: {e}")
        })?;
    }

    // Validate staged tree BEFORE touching existing target_dir.
    if let Err(e) = post_stage_check(&stage_dir) {
        let _ = fs::remove_dir_all(&stage_dir);
        return Err(format!("Staged payload validation failed (aborted cleanly): {e}"));
    }

    let had_existing = target_dir.exists();
    if had_existing {
        let _ = fs::remove_dir_all(&backup_dir);
        fs::rename(target_dir, &backup_dir).map_err(|e| {
            let _ = fs::remove_dir_all(&stage_dir);
            format!("Failed backing up prior install: {e}")
        })?;
    }

    if let Some(parent) = target_dir.parent() {
        let _ = fs::create_dir_all(parent);
    }

    if let Err(e) = fs::rename(&stage_dir, target_dir) {
        if had_existing {
            let _ = fs::rename(&backup_dir, target_dir);
        }
        let _ = fs::remove_dir_all(&stage_dir);
        return Err(format!("Failed swapping staged install (restored backup): {e}"));
    }

    if had_existing {
        let _ = fs::remove_dir_all(&backup_dir);
    }
    Ok(())
}

/// Stream a release asset to a `.part` temp file in chunks with timeout and retry,
/// verifying its SHA-256 before moving into `dest_path`.
/// Reuses an already-cached download if its streaming SHA-256 already matches.
pub fn download_release_asset(url: &str, dest_path: &Path, expected_sha256: &str) -> Result<u64, String> {
    use std::io::{BufWriter, Write};

    let expected = expected_sha256.trim();
    if expected.is_empty() {
        return Err("SHA-256 hash is required (empty hash rejected)".to_string());
    }

    if dest_path.is_file() {
        if let (Some(actual_hex), Ok(meta)) = (file_sha256_hex(dest_path), fs::metadata(dest_path)) {
            if actual_hex.eq_ignore_ascii_case(expected) {
                return Ok(meta.len());
            }
        }
    }

    if let Some(parent) = dest_path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Failed creating staging dir: {e}"))?;
    }

    let part_path = dest_path.with_file_name(format!(
        "{}.part",
        dest_path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "asset".to_string())
    ));

    let agent = ureq::AgentBuilder::new()
        .timeout_connect(std::time::Duration::from_secs(15))
        .timeout_read(std::time::Duration::from_secs(45))
        .build();

    let max_attempts = 3usize;
    let mut last_err = String::new();

    for attempt in 1..=max_attempts {
        let _ = fs::remove_file(&part_path);
        let attempt_res: Result<(u64, bool), String> = (|| {
            let resp = agent
                .get(url)
                .set("User-Agent", concat!("combine-package-manager/", env!("CARGO_PKG_VERSION")))
                .call()
                .map_err(|e| format!("Download failed: {e}"))?;
            let mut reader = resp.into_reader();
            let file = fs::File::create(&part_path)
                .map_err(|e| format!("Failed creating temp asset {}: {e}", part_path.display()))?;
            let mut writer = BufWriter::new(file);
            let mut hasher = Sha256::new();
            let mut buf = vec![0u8; 256 * 1024];
            let mut total = 0u64;
            loop {
                let n = reader
                    .read(&mut buf)
                    .map_err(|e| format!("Failed reading download stream: {e}"))?;
                if n == 0 {
                    break;
                }
                writer
                    .write_all(&buf[..n])
                    .map_err(|e| format!("Failed writing asset: {e}"))?;
                hasher.update(&buf[..n]);
                total = total.saturating_add(n as u64);
            }
            writer
                .flush()
                .map_err(|e| format!("Failed flushing asset: {e}"))?;
            let file = writer
                .into_inner()
                .map_err(|e| format!("Failed finalizing asset buffer: {e}"))?;
            file.sync_all()
                .map_err(|e| format!("Failed syncing asset to disk: {e}"))?;
            drop(file);

            let actual: String = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect();
            if !actual.eq_ignore_ascii_case(expected) {
                return Err(format!("SHA-256 mismatch: expected {expected}, got {actual}"));
            }
            Ok((total, true))
        })();

        match attempt_res {
            Ok((total, _)) => {
                let _ = fs::remove_file(dest_path);
                fs::rename(&part_path, dest_path).map_err(|e| {
                    let _ = fs::remove_file(&part_path);
                    format!("Failed finalizing downloaded asset: {e}")
                })?;
                return Ok(total);
            }
            Err(err) => {
                let _ = fs::remove_file(&part_path);
                let is_sha_mismatch = err.starts_with("SHA-256 mismatch:");
                last_err = err;
                if is_sha_mismatch || attempt == max_attempts {
                    return Err(last_err);
                }
                std::thread::sleep(std::time::Duration::from_millis(250 * attempt as u64));
            }
        }
    }

    Err(last_err)
}

fn parse_github_releases_slice(
    releases: &[GitHubRelease],
    include_prerelease: bool,
) -> Result<SuiteManifest, String> {
    let mut latest: HashMap<ComponentId, ComponentRelease> = HashMap::new();
    let mut release_dates: HashMap<String, String> = HashMap::new();
    let mut release_sizes: HashMap<String, u64> = HashMap::new();

    for rel in releases {
        if rel.draft || (!include_prerelease && rel.prerelease) {
            continue;
        }
        let Some((id, version)) = parse_component_tag(&rel.tag_name) else {
            continue;
        };
        let replace = match latest.get(&id) {
            Some(existing) => version > existing.version,
            None => true,
        };
        if replace {
            let asset = rel
                .assets
                .iter()
                .find(|a| a.name.ends_with(".zip") || a.name.ends_with(".msi") || a.name.ends_with(".exe"));
            let download_url = asset
                .map(|a| a.browser_download_url.clone())
                .unwrap_or_else(|| rel.html_url.clone());
            let size = asset.map(|a| a.size).unwrap_or(0);
            let sha256 = extract_sha256_from_body(rel.body.as_deref());
            if let Some(pub_at) = rel.published_at.clone() {
                release_dates.insert(id.slug().to_string(), pub_at);
            }
            if size > 0 {
                release_sizes.insert(id.slug().to_string(), size);
            }
            latest.insert(
                id,
                ComponentRelease {
                    id,
                    version,
                    min_api_version: combine_api::API_VERSION,
                    sha256,
                    download_url,
                },
            );
        }
    }

    let mut merged = default_suite_manifest();
    for entry in &mut merged {
        if let Some(found) = latest.get(&entry.id) {
            *entry = found.clone();
        }
    }

    let mut manifest = SuiteManifest {
        schema_version: 1,
        generated_at: None,
        signature: None,
        signature_ed25519: None,
        components: merged,
        release_dates,
        release_sizes,
    };
    manifest.signature = compute_manifest_signature(&manifest).ok();
    Ok(manifest)
}

/// Parse GitHub Releases API JSON into a full `SuiteManifest` (including release dates & sizes).
pub fn parse_github_releases_manifest(json: &str, include_prerelease: bool) -> Result<SuiteManifest, String> {
    let releases: Vec<GitHubRelease> =
        serde_json::from_str(json).map_err(|e| format!("Failed to parse GitHub releases JSON: {e}"))?;
    parse_github_releases_slice(&releases, include_prerelease)
}

/// Parse GitHub Releases API JSON into the latest `ComponentRelease` per component.
pub fn parse_github_releases_json(json: &str) -> Result<Vec<ComponentRelease>, String> {
    Ok(parse_github_releases_manifest(json, false)?.components)
}

fn extract_signed_manifest_asset_url_from_releases(releases: &[GitHubRelease]) -> Option<String> {
    for rel in releases {
        if rel.draft {
            continue;
        }
        if let Some(asset) = rel
            .assets
            .iter()
            .find(|a| a.name.eq_ignore_ascii_case("suite-manifest.json"))
        {
            return Some(asset.browser_download_url.clone());
        }
    }
    None
}

/// Extract the browser download URL of an attached `suite-manifest.json` asset from a GitHub Releases payload.
pub fn extract_signed_manifest_asset_url(json: &str) -> Option<String> {
    let releases: Vec<GitHubRelease> = serde_json::from_str(json).ok()?;
    extract_signed_manifest_asset_url_from_releases(&releases)
}

/// Fetch and strictly verify an Ed25519-signed `suite-manifest.json` against `pub_key_bytes`.
pub fn fetch_and_verify_signed_manifest(
    url: &str,
    pub_key_bytes: &[u8],
) -> Result<SuiteManifest, String> {
    let manifest = fetch_manifest_url(url)?;
    let has_ed25519 = manifest
        .signature_ed25519
        .as_deref()
        .map(str::trim)
        .is_some_and(|s| !s.is_empty());
    if !has_ed25519 {
        return Err("Signed suite-manifest.json is missing signature_ed25519".to_string());
    }
    verify_manifest_ed25519(&manifest, pub_key_bytes)?;
    Ok(manifest)
}

/// Merge an Ed25519-verified `signed` manifest into `manifest`, copying upgraded component entries
/// as well as `release_dates` and `release_sizes` when present in `signed` and missing/older in `manifest`.
pub fn merge_signed_manifest(manifest: &mut SuiteManifest, signed: &SuiteManifest) {
    for signed_rel in &signed.components {
        let slug = signed_rel.id.slug();
        if let Some(dst) = manifest
            .components
            .iter_mut()
            .find(|c| c.id == signed_rel.id)
        {
            let upgraded = signed_rel.version > dst.version;
            if upgraded
                || (signed_rel.version == dst.version && !signed_rel.sha256.trim().is_empty())
            {
                *dst = signed_rel.clone();
                if upgraded {
                    if let Some(date) = signed.release_dates.get(slug).filter(|d| !d.trim().is_empty()) {
                        manifest.release_dates.insert(slug.to_string(), date.clone());
                    }
                    if let Some(&size) = signed.release_sizes.get(slug).filter(|&&s| s > 0) {
                        manifest.release_sizes.insert(slug.to_string(), size);
                    }
                }
            }
        }
    }
    for (slug, date) in &signed.release_dates {
        if !date.trim().is_empty() {
            let needs = manifest
                .release_dates
                .get(slug)
                .map(|d| d.trim().is_empty())
                .unwrap_or(true);
            if needs {
                manifest.release_dates.insert(slug.clone(), date.clone());
            }
        }
    }
    for (slug, &size) in &signed.release_sizes {
        if size > 0 {
            let needs = manifest.release_sizes.get(slug).copied().unwrap_or(0) == 0;
            if needs {
                manifest.release_sizes.insert(slug.clone(), size);
            }
        }
    }
    manifest.signature_ed25519 = signed.signature_ed25519.clone();
    if manifest.generated_at.is_none() {
        manifest.generated_at = signed.generated_at.clone();
    }
}

/// Fetch full `SuiteManifest` from GitHub Releases (`decks-v*`, `crate-v*`, etc.).
/// Paginates through GitHub Releases (`per_page=100`) so component tags beyond page 1
/// are never truncated. When a signed `suite-manifest.json` asset is published on the feed,
/// verifies its Ed25519 signature against `RELEASE_PUBLIC_KEY_ED25519` before applying its component table.
pub fn fetch_github_releases_manifest(repo: &str) -> Result<SuiteManifest, String> {
    let include_prerelease = load_config(&config_path()).pre_release;
    let all_releases = fetch_all_github_releases(repo)?;
    let mut manifest = parse_github_releases_slice(&all_releases, include_prerelease)?;

    if let Some(signed_url) = extract_signed_manifest_asset_url_from_releases(&all_releases) {
        let signed = fetch_and_verify_signed_manifest(&signed_url, &RELEASE_PUBLIC_KEY_ED25519)?;
        merge_signed_manifest(&mut manifest, &signed);
    }

    let defaults = default_suite_manifest();
    for rel in &mut manifest.components {
        if rel.sha256.trim().is_empty() {
            if let Some(def) = defaults.iter().find(|d| d.id == rel.id) {
                rel.sha256 = def.sha256.clone();
            }
        }
    }
    manifest.signature = compute_manifest_signature(&manifest).ok();
    Ok(manifest)
}

/// Fetch per-component manifests from GitHub Releases (`decks-v*`, `crate-v*`, etc.).
pub fn fetch_github_releases(repo: &str) -> Result<Vec<ComponentRelease>, String> {
    Ok(fetch_github_releases_manifest(repo)?.components)
}

/// Combine a `SuiteManifest` with verified on-disk installed versions to produce UI-ready component rows.
pub fn build_component_views_from_manifest(manifest: &SuiteManifest) -> Vec<ComponentView> {
    let installed_map = load_installed_versions(&installed_state_path());
    manifest
        .components
        .iter()
        .map(|rel| {
            let installed = if rel.id == ComponentId::PackageManager {
                SemVer::parse(env!("CARGO_PKG_VERSION"))
            } else if component_is_on_disk(rel.id) {
                installed_map.get(&rel.id).copied()
            } else {
                None
            };
            let status = check_update(installed, rel);
            let slug = rel.id.slug();
            let disk_bytes = if installed.is_some() {
                dir_size_bytes(&install_dir_for(slug))
            } else {
                0
            };
            let size_bytes = manifest.release_sizes.get(slug).copied().unwrap_or(0);
            let published_at = manifest.release_dates.get(slug).cloned();
            ComponentView {
                id: rel.id,
                slug,
                name: rel.id.display_name(),
                description: rel.id.description(),
                installed_version: installed.map(|v| v.to_string()),
                previous_version: latest_rollback_version(slug),
                available_version: rel.version.to_string(),
                status,
                download_url: rel.download_url.clone(),
                sha256: rel.sha256.clone(),
                min_api_version: rel.min_api_version,
                size_bytes,
                changelog: format!("Release {} v{}", rel.id.display_name(), rel.version),
                health: if installed.is_some() { "healthy" } else { "not_installed" },
                last_used: None,
                disk_bytes,
                published_at,
            }
        })
        .collect()
}

/// Combine manifest releases with installed versions to produce UI-ready component rows.
pub fn build_component_views(releases: &[ComponentRelease]) -> Vec<ComponentView> {
    let manifest = SuiteManifest {
        schema_version: 1,
        generated_at: None,
        signature: None,
        signature_ed25519: None,
        components: releases.to_vec(),
        release_dates: HashMap::new(),
        release_sizes: HashMap::new(),
    };
    build_component_views_from_manifest(&manifest)
}

/// Build the `ComponentView` list from a `SuiteManifest`. (Moved to `build_component_views_from_manifest` above.)

/// Canonical URL for the Stems Engine model manifest (`harvesta-model.txt`).
pub const STEMS_MODEL_MANIFEST_URL: &str =
    "https://github.com/nozinoz/harvesta-releases/releases/download/models/harvesta-model.txt";

/// Canonical models directory shared by DECKS and Crate (`%APPDATA%\Harvesta\models`).
pub fn stems_models_dir() -> PathBuf {
    if let Some(appdata) = std::env::var_os("APPDATA") {
        if !appdata.is_empty() {
            return PathBuf::from(appdata).join("Harvesta").join("models");
        }
    }
    default_install_root().join("models")
}

/// UI-facing status of the Stems Engine (`onnxruntime.dll` + `htdemucs.onnx` + OpenVINO runtime).
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct StemsStatus {
    pub installed: bool,
    pub models_dir: String,
    pub file_count: usize,
    pub disk_bytes: u64,
}

fn count_files_and_bytes(dir: &Path) -> (usize, u64) {
    let Ok(entries) = fs::read_dir(dir) else {
        return (0, 0);
    };
    let mut count = 0usize;
    let mut bytes = 0u64;
    for entry in entries.flatten() {
        let path = entry.path();
        if let Ok(meta) = entry.metadata() {
            if meta.is_file() {
                count += 1;
                bytes = bytes.saturating_add(meta.len());
            } else if meta.is_dir() {
                let (c, b) = count_files_and_bytes(&path);
                count += c;
                bytes = bytes.saturating_add(b);
            }
        }
    }
    (count, bytes)
}

/// Inspect a models directory and report whether all required Stems Engine files are present
/// (`onnxruntime.dll`, `htdemucs.onnx`, and `htdemucs_ft-3.onnx` non-empty) so partial installs
/// are never reported as ready.
pub fn get_stems_engine_status_in(dir: &Path) -> StemsStatus {
    let installed = ["onnxruntime.dll", "htdemucs.onnx", "htdemucs_ft-3.onnx"]
        .iter()
        .all(|f| {
            fs::metadata(dir.join(f))
                .map(|m| m.is_file() && m.len() > 0)
                .unwrap_or(false)
        });
    let (file_count, disk_bytes) = if dir.is_dir() {
        count_files_and_bytes(dir)
    } else {
        (0, 0)
    };
    StemsStatus {
        installed,
        models_dir: dir.to_string_lossy().to_string(),
        file_count,
        disk_bytes,
    }
}

/// Inspect the default Stems Engine models directory.
pub fn get_stems_engine_status() -> StemsStatus {
    get_stems_engine_status_in(&stems_models_dir())
}

/// Optional status of the authorized BorisFX / iZotope Photon inference runtime if installed locally.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct PhotonRuntimeStatus {
    pub installed: bool,
    pub exe_path: String,
    pub models_dir: String,
    pub model_count: usize,
    pub backends: Vec<String>,
}

/// Non-intrusive probe checking an explicit Photon install/models root pair.
pub fn get_photon_runtime_status_in(app_dir: &Path, models_dir: &Path) -> PhotonRuntimeStatus {
    let exe = app_dir.join("photon_inference.exe");
    let has_exe = exe.is_file();
    let mut backends = Vec::new();
    for (dll, label) in [
        ("ggml-vulkan.dll", "GGML Vulkan"),
        ("onnxruntime_providers_nv_tensorrt_rtx.dll", "TensorRT-RTX"),
        ("onnxruntime_providers_tensorrt_rtx.dll", "TensorRT-RTX"),
        ("cudart64_12.dll", "CUDA"),
        ("onnxruntime_providers_cuda.dll", "CUDA"),
        ("onnxruntime.dll", "ONNX Runtime"),
    ] {
        if app_dir.join(dll).is_file() && !backends.iter().any(|b| b == label) {
            backends.push(label.to_string());
        }
    }
    let model_count = count_model4_files_in(models_dir);
    PhotonRuntimeStatus {
        installed: has_exe && model_count > 0,
        exe_path: if has_exe {
            exe.to_string_lossy().to_string()
        } else {
            String::new()
        },
        models_dir: models_dir.to_string_lossy().to_string(),
        model_count,
        backends,
    }
}

/// Inspect default Photon app and model locations without mutating host files.
pub fn get_photon_runtime_status() -> PhotonRuntimeStatus {
    let app_candidates = [
        std::env::var_os("COMBINE_PHOTON_DIR").map(PathBuf::from),
        std::env::var_os("PHOTON_DIR").map(PathBuf::from),
        Some(PathBuf::from(r"C:\Program Files\Common Files\BorisFX\iZotope\Photon")),
        Some(PathBuf::from(r"C:\Program Files\BorisFX\iZotope\Photon")),
    ];
    let app_dir = app_candidates
        .into_iter()
        .flatten()
        .find(|d| d.join("photon_inference.exe").is_file())
        .unwrap_or_else(|| PathBuf::from(r"C:\Program Files\Common Files\BorisFX\iZotope\Photon"));

    let model_candidates: Vec<PathBuf> = [
        std::env::var_os("PHOTON_MODELS_DIR").map(PathBuf::from),
        Some(PathBuf::from(r"C:\Users\Public\Documents\BorisFX\iZotope\models")),
        Some(PathBuf::from(r"C:\ProgramData\iZotope\Photon\models")),
    ]
    .into_iter()
    .flatten()
    .collect();
    let models_dir = model_candidates
        .iter()
        .find(|d| count_model4_files_in(d) > 0)
        .or_else(|| model_candidates.iter().find(|d| d.is_dir()))
        .cloned()
        .unwrap_or_else(|| PathBuf::from(r"C:\Users\Public\Documents\BorisFX\iZotope\models"));

    get_photon_runtime_status_in(&app_dir, &models_dir)
}

fn count_model4_files_in(dir: &Path) -> usize {
    let Ok(rd) = fs::read_dir(dir) else {
        return 0;
    };
    let mut count = 0usize;
    for entry in rd.flatten() {
        let p = entry.path();
        if p.is_dir() {
            count += count_model4_files_in(&p);
        } else if p.extension().and_then(|e| e.to_str()) == Some("model4") {
            count += 1;
        }
    }
    count
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelManifestEntry {
    pub path: String,
    pub sha256: String,
    pub size: u64,
    pub asset: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ModelManifest {
    pub label: String,
    pub base: Option<String>,
    pub files: Vec<ModelManifestEntry>,
}

fn is_safe_model_rel_path(p: &str) -> bool {
    let lower = p.to_ascii_lowercase();
    !p.is_empty()
        && !p.starts_with('/')
        && !p.contains(['\\', ':'])
        && p.split('/').all(|c| !c.is_empty() && c != "." && c != "..")
        && (lower.ends_with(".onnx") || lower.ends_with(".dll") || lower.ends_with(".json"))
}

impl ModelManifest {
    /// Parse `harvesta-model.txt` manifest text into a validated `ModelManifest`.
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut m = Self::default();
        for line in text.lines() {
            let Some((k, v)) = line.trim_end_matches('\r').split_once('=') else {
                continue;
            };
            match k.trim() {
                "models" => m.label = v.trim().to_string(),
                "base" => m.base = Some(v.trim().to_string()).filter(|b| !b.is_empty()),
                "file" => {
                    let parts: Vec<&str> = v.split('|').collect();
                    if parts.len() != 4 {
                        return Err(format!("Malformed model manifest line: '{v}'"));
                    }
                    let size = parts[2]
                        .trim()
                        .parse::<u64>()
                        .map_err(|_| format!("Invalid size for {}", parts[0]))?;
                    let entry = ModelManifestEntry {
                        path: parts[0].trim().to_string(),
                        sha256: parts[1].trim().to_ascii_lowercase(),
                        size,
                        asset: parts[3].trim().to_string(),
                    };
                    if !is_safe_model_rel_path(&entry.path) {
                        return Err(format!("Disallowed model path: '{}'", entry.path));
                    }
                    if entry.sha256.len() != 64
                        || !entry.sha256.chars().all(|c| c.is_ascii_hexdigit())
                        || entry.size == 0
                        || entry.asset.is_empty()
                        || entry.asset.contains(['/', '\\'])
                    {
                        return Err(format!("Incomplete model entry for {}", entry.path));
                    }
                    m.files.push(entry);
                }
                _ => {}
            }
        }
        if m.files.is_empty() {
            return Err("Model manifest contains no files".to_string());
        }
        Ok(m)
    }
}

/// Progress update emitted while installing or repairing the Stems Engine.
#[derive(Debug, Clone, Serialize)]
pub struct StemsProgress {
    pub stage: String,
    pub file: String,
    pub index: usize,
    pub count: usize,
    pub done_bytes: u64,
    pub total_bytes: u64,
}

fn file_sha256_hex(path: &Path) -> Option<String> {
    let mut f = fs::File::open(path).ok()?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        let n = f.read(&mut buf).ok()?;
        if n == 0 {
            let digest = hasher.finalize();
            return Some(digest.iter().map(|b| format!("{b:02x}")).collect());
        }
        hasher.update(&buf[..n]);
    }
}

/// Download and SHA-256 verify all Stems Engine files listed in `manifest_url` into `dir`.
pub fn sync_stems_models<F: FnMut(StemsProgress)>(
    manifest_url: &str,
    dir: &Path,
    mut on_progress: F,
) -> Result<String, String> {
    use std::io::Write;

    on_progress(StemsProgress {
        stage: "checking".to_string(),
        file: String::new(),
        index: 0,
        count: 0,
        done_bytes: 0,
        total_bytes: 0,
    });

    let resp = ureq::get(manifest_url)
        .set("User-Agent", concat!("combine-package-manager/", env!("CARGO_PKG_VERSION")))
        .call()
        .map_err(|e| format!("Failed to fetch stems manifest: {e}"))?;
    let text = resp
        .into_string()
        .map_err(|e| format!("Failed to read stems manifest: {e}"))?;
    let manifest = ModelManifest::parse(&text)?;

    let base = manifest.base.clone().unwrap_or_else(|| {
        manifest_url
            .rsplit_once('/')
            .map(|(b, _)| format!("{b}/"))
            .unwrap_or_default()
    });
    let base = if base.ends_with('/') {
        base
    } else {
        format!("{base}/")
    };

    fs::create_dir_all(dir)
        .map_err(|e| format!("Failed to create models folder {}: {e}", dir.display()))?;

    let count = manifest.files.len();
    let mut downloaded = 0usize;
    let mut kept = 0usize;
    let mut total_downloaded_bytes = 0u64;

    for (idx, entry) in manifest.files.iter().enumerate() {
        let dest = dir.join(&entry.path);
        let already_valid = fs::metadata(&dest)
            .map(|m| m.len() == entry.size)
            .unwrap_or(false)
            && file_sha256_hex(&dest).as_deref() == Some(entry.sha256.as_str());
        if already_valid {
            kept += 1;
            continue;
        }

        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create dir for {}: {e}", entry.path))?;
        }
        let part = dest.with_file_name(format!(
            "{}.part",
            dest.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "model".to_string())
        ));

        let url = format!("{base}{}", entry.asset);
        on_progress(StemsProgress {
            stage: "downloading".to_string(),
            file: entry.path.clone(),
            index: idx,
            count,
            done_bytes: 0,
            total_bytes: entry.size,
        });

        let dl_res: Result<(), String> = (|| {
            let asset_resp = ureq::get(&url)
                .set("User-Agent", concat!("combine-package-manager/", env!("CARGO_PKG_VERSION")))
                .call()
                .map_err(|e| format!("Download failed for {}: {e}", entry.path))?;
            let mut reader = asset_resp.into_reader();
            let mut out = fs::File::create(&part)
                .map_err(|e| format!("Failed to create {}: {e}", part.display()))?;
            let mut hasher = Sha256::new();
            let mut buf = vec![0u8; 256 * 1024];
            let mut got = 0u64;
            let mut last_emit = 0u64;
            loop {
                let n = reader
                    .read(&mut buf)
                    .map_err(|e| format!("Download interrupted for {}: {e}", entry.path))?;
                if n == 0 {
                    break;
                }
                got = got.saturating_add(n as u64);
                if got > entry.size {
                    return Err(format!("{} exceeded expected size ({} bytes)", entry.path, entry.size));
                }
                out.write_all(&buf[..n])
                    .map_err(|e| format!("Write failed for {}: {e}", entry.path))?;
                hasher.update(&buf[..n]);
                if got.saturating_sub(last_emit) >= 512 * 1024 || got == entry.size {
                    last_emit = got;
                    on_progress(StemsProgress {
                        stage: "downloading".to_string(),
                        file: entry.path.clone(),
                        index: idx,
                        count,
                        done_bytes: got,
                        total_bytes: entry.size,
                    });
                }
            }
            out.sync_all()
                .map_err(|e| format!("Flush failed for {}: {e}", entry.path))?;
            drop(out);

            if got != entry.size {
                return Err(format!(
                    "Size mismatch for {}: expected {} bytes, got {}",
                    entry.path, entry.size, got
                ));
            }
            let actual_hex: String = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect();
            if actual_hex != entry.sha256 {
                return Err(format!("SHA-256 mismatch for {}", entry.path));
            }
            Ok(())
        })();

        if let Err(err) = dl_res {
            let _ = fs::remove_file(&part);
            return Err(err);
        }

        let _ = fs::remove_file(&dest);
        fs::rename(&part, &dest)
            .map_err(|e| format!("Failed placing {}: {e}", entry.path))?;
        downloaded += 1;
        total_downloaded_bytes = total_downloaded_bytes.saturating_add(entry.size);
    }

    if downloaded == 0 {
        Ok(format!(
            "Stems Engine is already up to date ({kept} files verified) in {}",
            dir.display()
        ))
    } else {
        let mb = (total_downloaded_bytes as f64) / (1024.0 * 1024.0);
        Ok(format!(
            "Installed Stems Engine ({downloaded} downloaded, {kept} kept · {mb:.1} MB) to {}",
            dir.display()
        ))
    }
}

/// Canonical URL for the downloadable Combine:Forage Sound & Sample Library pack manifest.
pub const FORAGE_PACK_MANIFEST_URL: &str =
    "https://github.com/nozinoz/combine-suite-releases/releases/download/forage-library-v1/forage-library-manifest.json";

/// Default authorized factory library location on Windows (read-only probe; never bundled or mutated).
pub const DEFAULT_MASCHINE_LIBRARY_DIR: &str = r"C:\Users\Public\Documents\Maschine 2 Library";

/// Managed Combine:Forage sound & sample pack directory
/// (`%LOCALAPPDATA%\Combine\packs\forage-library` or `FORAGE_PACK_DIR`).
pub fn forage_pack_dir() -> PathBuf {
    if let Some(val) = std::env::var_os("FORAGE_PACK_DIR").filter(|v| !v.is_empty()) {
        return PathBuf::from(val);
    }
    default_install_root().join("packs").join("forage-library")
}

/// Authorized local factory sample library directory
/// (`C:\Users\Public\Documents\Maschine 2 Library` or `FORAGE_LIBRARY_DIR`).
pub fn forage_local_library_dir() -> PathBuf {
    if let Some(val) = std::env::var_os("FORAGE_LIBRARY_DIR").filter(|v| !v.is_empty()) {
        return PathBuf::from(val);
    }
    PathBuf::from(DEFAULT_MASCHINE_LIBRARY_DIR)
}

/// Path to `%LOCALAPPDATA%\Combine\packs\library-paths.json` (or `FORAGE_LIBRARY_PATHS_FILE`).
pub fn forage_library_paths_file() -> PathBuf {
    if let Some(val) = std::env::var_os("FORAGE_LIBRARY_PATHS_FILE").filter(|v| !v.is_empty()) {
        return PathBuf::from(val);
    }
    default_install_root().join("packs").join("library-paths.json")
}

/// UI-facing status for the Combine:Forage Sound & Sample Library pack.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ForageLibraryPackStatus {
    pub installed: bool,
    pub managed_installed: bool,
    pub local_linked: bool,
    pub status_kind: String,
    pub pack_dir: String,
    pub local_library_dir: String,
    pub active_paths: Vec<String>,
    pub managed_sample_count: usize,
    pub managed_disk_bytes: u64,
    pub local_sample_count: usize,
    pub local_disk_bytes: u64,
    pub sample_count: usize,
    pub disk_bytes: u64,
    pub manifest_url: String,
}

/// Progress update emitted while downloading, verifying, or extracting the Forage pack.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ForagePackProgress {
    pub stage: String,
    pub file: String,
    pub index: usize,
    pub count: usize,
    pub done_bytes: u64,
    pub total_bytes: u64,
}

/// Active sample library discovery manifest persisted at `%LOCALAPPDATA%\Combine\packs\library-paths.json`
/// so `Combine:Forage` (`apps/synth/`) automatically discovers installed packs and linked local libraries.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ForageLibraryPathsConfig {
    pub schema_version: u32,
    #[serde(default)]
    pub managed_pack_dir: Option<String>,
    #[serde(default)]
    pub linked_library_dirs: Vec<String>,
    #[serde(default)]
    pub active_sample_paths: Vec<String>,
    #[serde(default)]
    pub updated_at: Option<String>,
}

impl Default for ForageLibraryPathsConfig {
    fn default() -> Self {
        Self {
            schema_version: 1,
            managed_pack_dir: None,
            linked_library_dirs: Vec::new(),
            active_sample_paths: Vec::new(),
            updated_at: None,
        }
    }
}

/// Individual file entry inside a `ForagePackManifest`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ForagePackFileEntry {
    pub path: String,
    pub sha256: String,
    pub size: u64,
    #[serde(default)]
    pub asset: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
}

fn default_forage_pack_id() -> String {
    "forage-library".to_string()
}

/// Manifest describing either a single SHA-256 verified ZIP pack or a list of SHA-256 verified sample files.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ForagePackManifest {
    #[serde(default = "default_forage_pack_id")]
    pub pack_id: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub base: Option<String>,
    #[serde(default)]
    pub zip_url: Option<String>,
    #[serde(default)]
    pub zip_sha256: Option<String>,
    #[serde(default)]
    pub zip_size: Option<u64>,
    #[serde(default)]
    pub files: Vec<ForagePackFileEntry>,
}

fn is_audio_sample_file(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|ext| {
            ext.eq_ignore_ascii_case("wav")
                || ext.eq_ignore_ascii_case("ogg")
                || ext.eq_ignore_ascii_case("flac")
                || ext.eq_ignore_ascii_case("mp3")
        })
        .unwrap_or(false)
}

/// Read-only recursive count of audio samples (`.wav`/`.ogg`/`.flac`/`.mp3`) and total disk bytes.
pub fn count_audio_samples_and_bytes(dir: &Path) -> (usize, u64) {
    let Ok(entries) = fs::read_dir(dir) else {
        return (0, 0);
    };
    let mut samples = 0usize;
    let mut bytes = 0u64;
    for entry in entries.flatten() {
        let path = entry.path();
        if let Ok(meta) = entry.metadata() {
            if meta.is_file() {
                bytes = bytes.saturating_add(meta.len());
                if is_audio_sample_file(&path) {
                    samples += 1;
                }
            } else if meta.is_dir() {
                let (s, b) = count_audio_samples_and_bytes(&path);
                samples += s;
                bytes = bytes.saturating_add(b);
            }
        }
    }
    (samples, bytes)
}

fn is_valid_sha256_hex(s: &str) -> bool {
    let t = s.trim();
    t.len() == 64 && t.chars().all(|c| c.is_ascii_hexdigit())
}

fn is_safe_forage_rel_path(p: &str) -> bool {
    let lower = p.to_ascii_lowercase();
    !p.is_empty()
        && !p.starts_with('/')
        && !p.contains(['\\', ':'])
        && p.split('/').all(|c| !c.is_empty() && c != "." && c != "..")
        && (lower.ends_with(".wav")
            || lower.ends_with(".ogg")
            || lower.ends_with(".flac")
            || lower.ends_with(".mp3")
            || lower.ends_with(".json")
            || lower.ends_with(".txt")
            || lower.ends_with(".sfz")
            || lower.ends_with(".sf2"))
}

impl ForagePackManifest {
    /// Parse either JSON (`ForagePackManifest`) or line-based (`models=`/`pack=`/`file=`/`zip=`) manifest text.
    pub fn parse(raw: &str) -> Result<Self, String> {
        let trimmed = raw.trim();
        let mut manifest = if trimmed.starts_with('{') {
            serde_json::from_str::<Self>(trimmed)
                .map_err(|e| format!("Failed to parse Forage pack manifest JSON: {e}"))?
        } else {
            let mut m = Self {
                pack_id: default_forage_pack_id(),
                version: String::new(),
                base: None,
                zip_url: None,
                zip_sha256: None,
                zip_size: None,
                files: Vec::new(),
            };
            for line in trimmed.lines() {
                let Some((k, v)) = line.trim_end_matches('\r').split_once('=') else {
                    continue;
                };
                match k.trim() {
                    "pack" | "models" => m.pack_id = v.trim().to_string(),
                    "version" => m.version = v.trim().to_string(),
                    "base" => m.base = Some(v.trim().to_string()).filter(|b| !b.is_empty()),
                    "zip" => {
                        let parts: Vec<&str> = v.split('|').collect();
                        if parts.len() < 2 || parts.len() > 3 {
                            return Err(format!("Malformed Forage zip line: '{v}'"));
                        }
                        m.zip_url = Some(parts[0].trim().to_string());
                        m.zip_sha256 = Some(parts[1].trim().to_ascii_lowercase());
                        if parts.len() == 3 {
                            let sz = parts[2]
                                .trim()
                                .parse::<u64>()
                                .map_err(|_| "Invalid size in Forage zip line".to_string())?;
                            m.zip_size = Some(sz);
                        }
                    }
                    "file" => {
                        let parts: Vec<&str> = v.split('|').collect();
                        if parts.len() != 4 {
                            return Err(format!("Malformed Forage manifest line: '{v}'"));
                        }
                        let size = parts[2]
                            .trim()
                            .parse::<u64>()
                            .map_err(|_| format!("Invalid size for {}", parts[0]))?;
                        m.files.push(ForagePackFileEntry {
                            path: parts[0].trim().to_string(),
                            sha256: parts[1].trim().to_ascii_lowercase(),
                            size,
                            asset: Some(parts[3].trim().to_string()),
                            url: None,
                        });
                    }
                    _ => {}
                }
            }
            m
        };

        if let Some(ref z_url) = manifest.zip_url {
            if z_url.trim().is_empty() {
                return Err("Forage pack manifest zip_url is empty".to_string());
            }
            let z_sha = manifest
                .zip_sha256
                .as_deref()
                .map(str::trim)
                .unwrap_or("");
            if !is_valid_sha256_hex(z_sha) {
                return Err("Forage pack manifest requires a valid 64-char zip_sha256".to_string());
            }
            manifest.zip_sha256 = Some(z_sha.to_ascii_lowercase());
            return Ok(manifest);
        }

        if manifest.files.is_empty() {
            return Err("Forage pack manifest contains no zip_url or files".to_string());
        }
        for entry in &mut manifest.files {
            entry.path = entry.path.trim().to_string();
            entry.sha256 = entry.sha256.trim().to_ascii_lowercase();
            if !is_safe_forage_rel_path(&entry.path) {
                return Err(format!("Disallowed Forage pack path: '{}'", entry.path));
            }
            if !is_valid_sha256_hex(&entry.sha256) || entry.size == 0 {
                return Err(format!("Incomplete Forage pack entry for {}", entry.path));
            }
            let has_asset = entry
                .asset
                .as_deref()
                .map(|a| !a.trim().is_empty() && !a.contains(['/', '\\']))
                .unwrap_or(false);
            let has_url = entry
                .url
                .as_deref()
                .map(|u| !u.trim().is_empty())
                .unwrap_or(false);
            if !has_asset && !has_url {
                return Err(format!("Missing asset/url for {}", entry.path));
            }
        }
        Ok(manifest)
    }
}

fn push_unique_path(list: &mut Vec<String>, candidate: &Path) {
    let s = candidate.to_string_lossy().to_string();
    let norm = s.replace('/', "\\").to_ascii_lowercase();
    if !list
        .iter()
        .any(|existing| existing.replace('/', "\\").to_ascii_lowercase() == norm)
    {
        list.push(s);
    }
}

fn atomic_write_bytes(path: &Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create dir for {}: {e}", path.display()))?;
    }
    let tmp_name = format!(
        "{}.{}.tmp",
        path.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("file"),
        std::process::id()
    );
    let tmp_path = path.with_file_name(tmp_name);
    let write_res = (|| -> Result<(), String> {
        let mut f = fs::File::create(&tmp_path)
            .map_err(|e| format!("Failed creating temp file {}: {e}", tmp_path.display()))?;
        f.write_all(bytes)
            .map_err(|e| format!("Failed writing temp file {}: {e}", tmp_path.display()))?;
        f.sync_all()
            .map_err(|e| format!("Failed syncing temp file {}: {e}", tmp_path.display()))?;
        Ok(())
    })();
    if let Err(e) = write_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(e);
    }
    fs::rename(&tmp_path, path).map_err(|e| {
        let _ = fs::remove_file(&tmp_path);
        format!("Failed replacing {}: {e}", path.display())
    })
}

/// Read `%LOCALAPPDATA%\Combine\packs\library-paths.json` from `path` (falling back to empty config).
pub fn load_forage_library_paths_in(path: &Path) -> ForageLibraryPathsConfig {
    let Ok(raw) = fs::read_to_string(path) else {
        return ForageLibraryPathsConfig::default();
    };
    serde_json::from_str::<ForageLibraryPathsConfig>(&raw).unwrap_or_default()
}

/// Atomically persist `ForageLibraryPathsConfig` to `path`.
pub fn save_forage_library_paths_in(
    path: &Path,
    cfg: &ForageLibraryPathsConfig,
) -> Result<(), String> {
    let json = serde_json::to_string_pretty(cfg)
        .map_err(|e| format!("Failed to serialize library-paths.json: {e}"))?;
    atomic_write_bytes(path, json.as_bytes())
}

fn resolve_sample_root_for_library(dir: &Path) -> Option<PathBuf> {
    if !dir.is_dir() {
        return None;
    }
    let samples_sub = dir.join("Samples");
    if samples_sub.is_dir() && count_audio_samples_and_bytes(&samples_sub).0 > 0 {
        return Some(samples_sub);
    }
    if count_audio_samples_and_bytes(dir).0 > 0 {
        return Some(dir.to_path_buf());
    }
    None
}

/// Reconcile existing `library-paths.json` with `managed_dir` and `local_dir` and write atomically.
pub fn sync_forage_library_paths_in(
    paths_json: &Path,
    managed_dir: &Path,
    local_dir: &Path,
) -> Result<ForageLibraryPathsConfig, String> {
    let prev = load_forage_library_paths_in(paths_json);
    let mut linked_dirs: Vec<String> = Vec::new();
    for existing in &prev.linked_library_dirs {
        let p = Path::new(existing);
        if p.is_dir() && count_audio_samples_and_bytes(p).0 > 0 {
            push_unique_path(&mut linked_dirs, p);
        }
    }
    if local_dir.is_dir() && count_audio_samples_and_bytes(local_dir).0 > 0 {
        push_unique_path(&mut linked_dirs, local_dir);
    }

    let managed_pack_dir = if managed_dir.is_dir() && count_audio_samples_and_bytes(managed_dir).0 > 0
    {
        Some(managed_dir.to_string_lossy().to_string())
    } else {
        None
    };

    let mut active_sample_paths = Vec::new();
    if let Some(ref m_dir) = managed_pack_dir {
        if let Some(sample_root) = resolve_sample_root_for_library(Path::new(m_dir)) {
            push_unique_path(&mut active_sample_paths, &sample_root);
        }
    }
    for l_dir in &linked_dirs {
        if let Some(sample_root) = resolve_sample_root_for_library(Path::new(l_dir)) {
            push_unique_path(&mut active_sample_paths, &sample_root);
        }
    }

    let now_secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs().to_string())
        .unwrap_or_else(|_| "0".to_string());

    let cfg = ForageLibraryPathsConfig {
        schema_version: 1,
        managed_pack_dir,
        linked_library_dirs: linked_dirs,
        active_sample_paths,
        updated_at: Some(now_secs),
    };
    save_forage_library_paths_in(paths_json, &cfg)?;
    Ok(cfg)
}

/// Read-only probe of managed Forage pack directory, authorized local library directory, and `library-paths.json`.
pub fn get_forage_pack_status_in(
    managed_dir: &Path,
    local_dir: &Path,
    paths_json: &Path,
) -> ForageLibraryPackStatus {
    let paths_cfg = load_forage_library_paths_in(paths_json);
    let (managed_sample_count, managed_disk_bytes) = if managed_dir.is_dir() {
        count_audio_samples_and_bytes(managed_dir)
    } else {
        (0, 0)
    };

    let mut local_candidates: Vec<PathBuf> = Vec::new();
    let mut push_local_candidate = |p: &Path| {
        if !p.is_dir() {
            return;
        }
        let norm = p.to_string_lossy().replace('/', "\\").to_ascii_lowercase();
        if !local_candidates
            .iter()
            .any(|c| c.to_string_lossy().replace('/', "\\").to_ascii_lowercase() == norm)
        {
            local_candidates.push(p.to_path_buf());
        }
    };
    push_local_candidate(local_dir);
    for saved in &paths_cfg.linked_library_dirs {
        push_local_candidate(Path::new(saved));
    }

    let mut local_sample_count = 0usize;
    let mut local_disk_bytes = 0u64;
    let mut primary_local_dir: Option<PathBuf> = None;
    for cand in &local_candidates {
        let (s, b) = count_audio_samples_and_bytes(cand);
        if s > 0 && primary_local_dir.is_none() {
            primary_local_dir = Some(cand.clone());
        }
        local_sample_count += s;
        local_disk_bytes = local_disk_bytes.saturating_add(b);
    }

    let mut active_paths: Vec<String> = Vec::new();
    if managed_sample_count > 0 {
        if let Some(root) = resolve_sample_root_for_library(managed_dir) {
            push_unique_path(&mut active_paths, &root);
        }
    }
    for cand in &local_candidates {
        if let Some(root) = resolve_sample_root_for_library(cand) {
            push_unique_path(&mut active_paths, &root);
        }
    }
    for saved_active in &paths_cfg.active_sample_paths {
        let p = Path::new(saved_active);
        if p.is_dir() {
            push_unique_path(&mut active_paths, p);
        }
    }

    let managed_installed = managed_sample_count > 0;
    let local_linked = local_sample_count > 0;
    let status_kind = if managed_installed {
        "installed".to_string()
    } else if local_linked {
        "local_linked".to_string()
    } else {
        "ready".to_string()
    };

    let sample_count = managed_sample_count + local_sample_count;
    let disk_bytes = managed_disk_bytes.saturating_add(local_disk_bytes);

    ForageLibraryPackStatus {
        installed: managed_installed,
        managed_installed,
        local_linked,
        status_kind,
        pack_dir: managed_dir.to_string_lossy().to_string(),
        local_library_dir: primary_local_dir
            .unwrap_or_else(|| local_dir.to_path_buf())
            .to_string_lossy()
            .to_string(),
        active_paths,
        managed_sample_count,
        managed_disk_bytes,
        local_sample_count,
        local_disk_bytes,
        sample_count,
        disk_bytes,
        manifest_url: FORAGE_PACK_MANIFEST_URL.to_string(),
    }
}

/// Probe the default Forage pack & local factory library status.
pub fn get_forage_pack_status() -> ForageLibraryPackStatus {
    get_forage_pack_status_in(
        &forage_pack_dir(),
        &forage_local_library_dir(),
        &forage_library_paths_file(),
    )
}

fn staging_and_backup_dirs_for(target_dir: &Path) -> (PathBuf, PathBuf) {
    let parent = target_dir.parent().unwrap_or_else(|| Path::new("."));
    let leaf = target_dir
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("forage-library");
    (
        parent.join(format!(".{leaf}.staging")),
        parent.join(format!(".{leaf}.backup")),
    )
}

/// Extract a `.zip` sound pack atomically into `target_dir`, verifying at least one audio sample exists.
pub fn extract_forage_zip_to_dir(zip_path: &Path, target_dir: &Path) -> Result<(usize, u64), String> {
    if !zip_path.is_file() {
        return Err(format!("Pack archive not found: {}", zip_path.display()));
    }
    let (stage_dir, backup_dir) = staging_and_backup_dirs_for(target_dir);
    let _ = fs::remove_dir_all(&stage_dir);
    fs::create_dir_all(&stage_dir)
        .map_err(|e| format!("Failed creating staging dir {}: {e}", stage_dir.display()))?;

    let script = format!(
        "Expand-Archive -LiteralPath '{}' -DestinationPath '{}' -Force -ErrorAction Stop",
        zip_path.to_string_lossy().replace('\'', "''"),
        stage_dir.to_string_lossy().replace('\'', "''")
    );
    if let Err(e) = run_powershell_hidden(&script) {
        let _ = fs::remove_dir_all(&stage_dir);
        return Err(format!("Sound pack archive extraction failed: {e}"));
    }

    let (samples, bytes) = count_audio_samples_and_bytes(&stage_dir);
    if samples == 0 {
        let _ = fs::remove_dir_all(&stage_dir);
        return Err("Archive does not contain any supported audio samples (.wav, .ogg, .flac, .mp3)".to_string());
    }

    let had_existing = target_dir.exists();
    if had_existing {
        let _ = fs::remove_dir_all(&backup_dir);
        fs::rename(target_dir, &backup_dir).map_err(|e| {
            let _ = fs::remove_dir_all(&stage_dir);
            format!("Failed backing up existing Forage pack: {e}")
        })?;
    }
    if let Some(parent) = target_dir.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Err(e) = fs::rename(&stage_dir, target_dir) {
        if had_existing {
            let _ = fs::rename(&backup_dir, target_dir);
        }
        let _ = fs::remove_dir_all(&stage_dir);
        return Err(format!("Failed swapping Forage pack into place (restored backup): {e}"));
    }
    if had_existing {
        let _ = fs::remove_dir_all(&backup_dir);
    }
    Ok((samples, bytes))
}

fn resolve_manifest_asset_url(base: &str, raw_target: &str) -> String {
    let t = raw_target.trim();
    if t.starts_with("http://") || t.starts_with("https://") {
        return t.to_string();
    }
    format!("{base}{}", t.trim_start_matches('/'))
}

fn download_and_verify_stream_to_part<F: FnMut(u64, u64)>(
    url: &str,
    part_path: &Path,
    expected_sha256: &str,
    expected_size: Option<u64>,
    label: &str,
    mut on_chunk: F,
) -> Result<u64, String> {
    use std::io::Write;
    let resp = ureq::get(url)
        .set("User-Agent", concat!("combine-package-manager/", env!("CARGO_PKG_VERSION")))
        .call()
        .map_err(|e| format!("Download failed for {label}: {e}"))?;
    let total_hint = expected_size.unwrap_or_else(|| {
        resp.header("Content-Length")
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(0)
    });
    let mut reader = resp.into_reader();
    let mut out = fs::File::create(part_path)
        .map_err(|e| format!("Failed creating {}: {e}", part_path.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 256 * 1024];
    let mut got = 0u64;
    let mut last_emit = 0u64;
    loop {
        let n = reader
            .read(&mut buf)
            .map_err(|e| format!("Download interrupted for {label}: {e}"))?;
        if n == 0 {
            break;
        }
        got = got.saturating_add(n as u64);
        if let Some(max_sz) = expected_size {
            if got > max_sz {
                return Err(format!("{label} exceeded expected size ({max_sz} bytes)"));
            }
        }
        out.write_all(&buf[..n])
            .map_err(|e| format!("Write failed for {label}: {e}"))?;
        hasher.update(&buf[..n]);
        if got.saturating_sub(last_emit) >= 256 * 1024 || (total_hint > 0 && got == total_hint) {
            last_emit = got;
            on_chunk(got, total_hint);
        }
    }
    out.sync_all()
        .map_err(|e| format!("Flush failed for {label}: {e}"))?;
    drop(out);

    if let Some(req_sz) = expected_size {
        if got != req_sz {
            return Err(format!(
                "Size mismatch for {label}: expected {req_sz} bytes, got {got}"
            ));
        }
    }
    let actual_hex: String = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if !actual_hex.eq_ignore_ascii_case(expected_sha256.trim()) {
        return Err(format!("SHA-256 mismatch for {label}"));
    }
    Ok(got)
}

/// Download and SHA-256 verify the Combine:Forage Sound & Sample Library pack from `manifest_url` into `dir`.
pub fn sync_forage_library_pack<F: FnMut(ForagePackProgress)>(
    manifest_url: &str,
    dir: &Path,
    mut on_progress: F,
) -> Result<String, String> {
    on_progress(ForagePackProgress {
        stage: "checking".to_string(),
        file: String::new(),
        index: 0,
        count: 0,
        done_bytes: 0,
        total_bytes: 0,
    });

    let resp = ureq::get(manifest_url)
        .set("User-Agent", concat!("combine-package-manager/", env!("CARGO_PKG_VERSION")))
        .call()
        .map_err(|e| format!("Failed to fetch Forage pack manifest: {e}"))?;
    let raw = resp
        .into_string()
        .map_err(|e| format!("Failed to read Forage pack manifest: {e}"))?;
    let manifest = ForagePackManifest::parse(&raw)?;

    let base = manifest.base.clone().unwrap_or_else(|| {
        manifest_url
            .rsplit_once('/')
            .map(|(b, _)| format!("{b}/"))
            .unwrap_or_default()
    });
    let base = if base.ends_with('/') {
        base
    } else {
        format!("{base}/")
    };

    if let Some(ref zip_raw) = manifest.zip_url {
        let expected_sha = manifest
            .zip_sha256
            .as_deref()
            .ok_or_else(|| "Forage pack ZIP SHA-256 missing".to_string())?;
        let zip_url = resolve_manifest_asset_url(&base, zip_raw);
        let zip_name = zip_url
            .rsplit('/')
            .next()
            .filter(|s| !s.is_empty())
            .unwrap_or("forage-library.zip")
            .to_string();
        let total_hint = manifest.zip_size.unwrap_or(0);
        on_progress(ForagePackProgress {
            stage: "downloading".to_string(),
            file: zip_name.clone(),
            index: 0,
            count: 1,
            done_bytes: 0,
            total_bytes: total_hint,
        });

        let parent = dir.parent().unwrap_or_else(|| Path::new("."));
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create packs dir {}: {e}", parent.display()))?;
        let zip_part = parent.join(format!(".forage-pack-{}.zip.part", std::process::id()));
        let zip_verified = parent.join(format!(".forage-pack-{}.verified.zip", std::process::id()));
        let _ = fs::remove_file(&zip_part);
        let _ = fs::remove_file(&zip_verified);

        let dl_res = download_and_verify_stream_to_part(
            &zip_url,
            &zip_part,
            expected_sha,
            manifest.zip_size,
            &zip_name,
            |done, total| {
                on_progress(ForagePackProgress {
                    stage: "downloading".to_string(),
                    file: zip_name.clone(),
                    index: 0,
                    count: 1,
                    done_bytes: done,
                    total_bytes: total,
                });
            },
        );
        let dl_bytes = match dl_res {
            Ok(b) => b,
            Err(e) => {
                let _ = fs::remove_file(&zip_part);
                return Err(e);
            }
        };

        if let Err(e) = fs::rename(&zip_part, &zip_verified) {
            let _ = fs::remove_file(&zip_part);
            return Err(format!("Failed finalizing verified pack archive: {e}"));
        }

        on_progress(ForagePackProgress {
            stage: "extracting".to_string(),
            file: zip_name.clone(),
            index: 0,
            count: 1,
            done_bytes: dl_bytes,
            total_bytes: dl_bytes,
        });
        let extract_res = extract_forage_zip_to_dir(&zip_verified, dir);
        let _ = fs::remove_file(&zip_verified);
        let (samples, disk_bytes) = extract_res?;

        on_progress(ForagePackProgress {
            stage: "done".to_string(),
            file: zip_name,
            index: 1,
            count: 1,
            done_bytes: dl_bytes,
            total_bytes: dl_bytes,
        });
        let mb = (disk_bytes as f64) / (1024.0 * 1024.0);
        return Ok(format!(
            "Installed Combine:Forage Sound Library ({samples} samples · {mb:.1} MB) to {}",
            dir.display()
        ));
    }

    fs::create_dir_all(dir)
        .map_err(|e| format!("Failed to create Forage pack folder {}: {e}", dir.display()))?;

    let count = manifest.files.len();
    let mut downloaded = 0usize;
    let mut kept = 0usize;
    let mut total_downloaded_bytes = 0u64;

    for (idx, entry) in manifest.files.iter().enumerate() {
        let dest = dir.join(&entry.path);
        let already_valid = fs::metadata(&dest)
            .map(|m| m.len() == entry.size)
            .unwrap_or(false)
            && file_sha256_hex(&dest).as_deref() == Some(entry.sha256.as_str());
        if already_valid {
            kept += 1;
            continue;
        }

        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create dir for {}: {e}", entry.path))?;
        }
        let part = dest.with_file_name(format!(
            "{}.part",
            dest.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "sample".to_string())
        ));
        let url = if let Some(ref u) = entry.url {
            resolve_manifest_asset_url(&base, u)
        } else {
            resolve_manifest_asset_url(&base, entry.asset.as_deref().unwrap_or(&entry.path))
        };

        on_progress(ForagePackProgress {
            stage: "downloading".to_string(),
            file: entry.path.clone(),
            index: idx,
            count,
            done_bytes: 0,
            total_bytes: entry.size,
        });

        let dl_res = download_and_verify_stream_to_part(
            &url,
            &part,
            &entry.sha256,
            Some(entry.size),
            &entry.path,
            |done, total| {
                on_progress(ForagePackProgress {
                    stage: "downloading".to_string(),
                    file: entry.path.clone(),
                    index: idx,
                    count,
                    done_bytes: done,
                    total_bytes: total,
                });
            },
        );
        if let Err(err) = dl_res {
            let _ = fs::remove_file(&part);
            return Err(err);
        }

        let _ = fs::remove_file(&dest);
        fs::rename(&part, &dest)
            .map_err(|e| format!("Failed placing {}: {e}", entry.path))?;
        downloaded += 1;
        total_downloaded_bytes = total_downloaded_bytes.saturating_add(entry.size);
    }

    on_progress(ForagePackProgress {
        stage: "done".to_string(),
        file: String::new(),
        index: count,
        count,
        done_bytes: total_downloaded_bytes,
        total_bytes: total_downloaded_bytes,
    });

    if downloaded == 0 {
        Ok(format!(
            "Combine:Forage Sound Library is up to date ({kept} files verified) in {}",
            dir.display()
        ))
    } else {
        let mb = (total_downloaded_bytes as f64) / (1024.0 * 1024.0);
        Ok(format!(
            "Installed Combine:Forage Sound Library ({downloaded} downloaded, {kept} kept · {mb:.1} MB) to {}",
            dir.display()
        ))
    }
}

/// Sync Forage pack from `manifest_url` into `managed_dir` and update `library-paths.json` atomically.
pub fn sync_forage_library_pack_and_paths_in<F: FnMut(ForagePackProgress)>(
    manifest_url: &str,
    managed_dir: &Path,
    local_dir: &Path,
    paths_json: &Path,
    on_progress: F,
) -> Result<String, String> {
    let msg = sync_forage_library_pack(manifest_url, managed_dir, on_progress)?;
    sync_forage_library_paths_in(paths_json, managed_dir, local_dir)?;
    Ok(msg)
}

/// Link an existing local sample library folder (read-only) into `library-paths.json`.
pub fn link_local_forage_library_in(
    folder: &Path,
    paths_json: &Path,
    managed_dir: &Path,
    default_local_dir: &Path,
) -> Result<String, String> {
    if !folder.is_dir() {
        return Err(format!(
            "Local library folder does not exist: {}",
            folder.display()
        ));
    }
    let (samples, bytes) = count_audio_samples_and_bytes(folder);
    if samples == 0 {
        return Err(format!(
            "No supported audio samples (.wav, .ogg, .flac, .mp3) found in {}",
            folder.display()
        ));
    }
    let mut cfg = load_forage_library_paths_in(paths_json);
    push_unique_path(&mut cfg.linked_library_dirs, folder);
    save_forage_library_paths_in(paths_json, &cfg)?;
    sync_forage_library_paths_in(paths_json, managed_dir, default_local_dir)?;
    let mb = (bytes as f64) / (1024.0 * 1024.0);
    Ok(format!(
        "Linked local sound library ({samples} samples · {mb:.1} MB) from {}",
        folder.display()
    ))
}

/// Import either a local `.zip` sound pack bundle into `managed_dir` OR link a local library folder read-only.
pub fn import_forage_library_pack_in(
    source_path: &Path,
    managed_dir: &Path,
    paths_json: &Path,
    default_local_dir: &Path,
) -> Result<String, String> {
    if source_path.is_dir() {
        return link_local_forage_library_in(
            source_path,
            paths_json,
            managed_dir,
            default_local_dir,
        );
    }
    let is_zip = source_path.is_file()
        && source_path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("zip"));
    if is_zip {
        let (samples, bytes) = extract_forage_zip_to_dir(source_path, managed_dir)?;
        sync_forage_library_paths_in(paths_json, managed_dir, default_local_dir)?;
        let mb = (bytes as f64) / (1024.0 * 1024.0);
        return Ok(format!(
            "Imported Forage Sound Library ({samples} samples · {mb:.1} MB) to {}",
            managed_dir.display()
        ));
    }
    Err(format!(
        "Expected a .zip sound pack archive or local library folder: {}",
        source_path.display()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_manifest_covers_all_eight_components() {
        let m = default_suite_manifest();
        assert_eq!(m.len(), 9);
        assert_eq!(m[0].id, ComponentId::Decks);
        assert_eq!(m[1].id, ComponentId::Crate);
        assert_eq!(m[7].id, ComponentId::PackageManager);
        assert_eq!(m[8].id, ComponentId::Synth);
    }

    #[test]
    fn default_suite_manifest_covers_all_9_components_with_synced_valid_versions() {
        let manifest = default_suite_manifest();
        assert_eq!(manifest.len(), ComponentId::ALL.len());
        let expected = [
            (ComponentId::Decks, "2.3.1"),
            (ComponentId::Crate, "0.7.1"),
            (ComponentId::Console, "0.7.2"),
            (ComponentId::Trellis, "0.5.0"),
            (ComponentId::Kit, "0.3.3"),
            (ComponentId::Assist, "0.5.0"),
            (ComponentId::Link, "0.5.1"),
            (ComponentId::PackageManager, "0.7.1"),
            (ComponentId::Synth, "0.5.1"),
        ];
        for (id, ver_str) in expected {
            let entry = manifest
                .iter()
                .find(|r| r.id == id)
                .unwrap_or_else(|| panic!("missing component {id:?}"));
            let want = SemVer::parse(ver_str).expect("valid expected semver");
            assert_eq!(entry.version, want, "version mismatch for {}", id.slug());
            assert!(
                entry.download_url.contains(ver_str),
                "download URL for {} should contain {ver_str}: {}",
                id.slug(),
                entry.download_url
            );
            assert!(entry.min_api_version <= combine_api::API_VERSION);
        }
        assert_eq!(env!("CARGO_PKG_VERSION"), "0.7.1");
    }

    #[test]
    fn parses_per_component_tags() {
        assert_eq!(
            parse_component_tag("decks-v1.2.1"),
            Some((ComponentId::Decks, SemVer { major: 1, minor: 2, patch: 1 }))
        );
        assert_eq!(
            parse_component_tag("package-manager-v0.2.0"),
            Some((ComponentId::PackageManager, SemVer { major: 0, minor: 2, patch: 0 }))
        );
        assert_eq!(parse_component_tag("unrelated-tag"), None);
    }

    #[test]
    fn parses_github_releases_and_picks_highest_version() {
        let json = r#"[
            {
                "tag_name": "decks-v1.2.0",
                "draft": false,
                "html_url": "https://github.com/nozinoz/combine-suite/releases/tag/decks-v1.2.0",
                "assets": []
            },
            {
                "tag_name": "decks-v1.3.0",
                "draft": false,
                "html_url": "https://github.com/nozinoz/combine-suite/releases/tag/decks-v1.3.0",
                "assets": [
                    { "name": "decks-win64.zip", "browser_download_url": "https://example.com/decks-win64.zip" }
                ]
            },
            {
                "tag_name": "crate-v0.0.5",
                "draft": true,
                "html_url": "https://github.com/nozinoz/combine-suite/releases/tag/crate-v0.0.5",
                "assets": []
            }
        ]"#;
        let m = parse_github_releases_json(json).unwrap();
        assert_eq!(m[0].id, ComponentId::Decks);
        assert_eq!(m[0].version, SemVer { major: 1, minor: 3, patch: 0 });
        assert_eq!(m[0].download_url, "https://example.com/decks-win64.zip");
        // Draft crate-v0.0.5 is ignored, so crate stays at default 0.7.1
        assert_eq!(m[1].id, ComponentId::Crate);
        assert_eq!(m[1].version, SemVer { major: 0, minor: 7, patch: 1 });
    }

    #[test]
    fn verifies_sha256_digest() {
        let data = b"combine-suite";
        let digest = Sha256::digest(data);
        let valid_hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
        let wrong_hex = "0000000000000000000000000000000000000000000000000000000000000000";
        assert!(verify_sha256(data, "").is_err());
        assert!(verify_sha256(data, wrong_hex).is_err());
        assert!(verify_sha256(data, &valid_hex).is_ok());
    }

    #[test]
    fn parses_saves_and_loads_suite_manifest_json() {
        let mut manifest = SuiteManifest {
            schema_version: 1,
            generated_at: Some("2026-12-04T00:00:00Z".to_string()),
            signature: None,
            signature_ed25519: None,
            components: default_suite_manifest(),
            release_dates: HashMap::new(),
            release_sizes: HashMap::new(),
        };
        manifest.signature = Some(compute_manifest_signature(&manifest).unwrap());
        assert!(verify_manifest_signature(&manifest).is_ok());

        let dir = std::env::temp_dir().join("combine_pkg_mgr_manifest_test");
        let path = dir.join("manifest.json");
        save_manifest_file(&path, &manifest).unwrap();
        let loaded = load_manifest_file(&path).unwrap();
        assert_eq!(loaded, manifest);
        assert!(verify_manifest_signature(&loaded).is_ok());

        let mut tampered = loaded.clone();
        tampered.components[0].version.patch += 1;
        assert!(verify_manifest_signature(&tampered).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn installs_asset_and_replaces_existing_dir() {
        let dir = std::env::temp_dir().join("combine_pkg_mgr_install_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let target = dir.join("bin").join("decks");
        fs::create_dir_all(&target).unwrap();
        fs::write(target.join("old.txt"), b"old").unwrap();

        let asset = dir.join("decks.exe");
        fs::write(&asset, b"new-binary").unwrap();
        install_downloaded_asset(&asset, &target).unwrap();

        assert!(target.join("decks.exe").exists());
        assert!(!target.join("old.txt").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn records_and_loads_installed_version() {
        let dir = std::env::temp_dir().join("combine_pkg_mgr_installed_test");
        let path = dir.join("installed.json");
        let _ = fs::remove_dir_all(&dir);

        record_installed_version(
            &path,
            ComponentId::Decks,
            SemVer { major: 1, minor: 2, patch: 5 },
        )
        .unwrap();
        let map = load_installed_versions(&path);
        assert_eq!(
            map.get(&ComponentId::Decks).copied(),
            Some(SemVer { major: 1, minor: 2, patch: 5 })
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn verifies_ed25519_manifest_signature_and_rejects_tampering() {
        use ring::signature::{Ed25519KeyPair, KeyPair};

        let rng = ring::rand::SystemRandom::new();
        let pkcs8 = Ed25519KeyPair::generate_pkcs8(&rng).unwrap();
        let key_pair = Ed25519KeyPair::from_pkcs8(pkcs8.as_ref()).unwrap();

        let mut manifest = SuiteManifest {
            schema_version: 1,
            generated_at: Some("2026-12-04T00:00:00Z".to_string()),
            signature: None,
            signature_ed25519: None,
            components: default_suite_manifest(),
            release_dates: HashMap::new(),
            release_sizes: HashMap::new(),
        };
        let payload = serde_json::to_vec(&manifest.components).unwrap();
        let sig = key_pair.sign(&payload);
        let sig_hex: String = sig.as_ref().iter().map(|b| format!("{b:02x}")).collect();
        manifest.signature_ed25519 = Some(sig_hex);

        assert!(verify_manifest_ed25519(&manifest, key_pair.public_key().as_ref()).is_ok());

        let mut tampered = manifest.clone();
        tampered.components[0].version.patch += 1;
        assert!(verify_manifest_ed25519(&tampered, key_pair.public_key().as_ref()).is_err());
    }

    #[test]
    fn resolve_install_root_expands_env_and_rejects_relative_paths() {
        let expected_default = default_install_root();
        assert_eq!(resolve_install_root(""), expected_default);
        assert_eq!(resolve_install_root("relative\\folder"), expected_default);
        assert_eq!(resolve_install_root("%UNKNOWN_VAR%\\Combine"), expected_default);
        assert_eq!(resolve_install_root("%LOCALAPPDATA%\\Combine"), expected_default);
        assert_eq!(resolve_install_root("%localappdata%\\Combine\\bin"), expected_default);

        let dir = std::env::temp_dir().join("combine_pkg_mgr_cfg_heal_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let cfg_file = dir.join("config.json");
        fs::write(
            &cfg_file,
            r#"{"install_dir":"%LOCALAPPDATA%\\Combine","auto_update":true,"pre_release":false,"gig_lock":false,"theme":"dark"}"#,
        )
        .unwrap();
        let loaded = load_config(&cfg_file);
        assert!(!loaded.install_dir.contains('%'));
        assert!(Path::new(&loaded.install_dir).is_absolute());
        let healed_raw = fs::read_to_string(&cfg_file).unwrap();
        assert!(!healed_raw.contains("%LOCALAPPDATA%"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn link_component_is_first_class_in_manifest_and_views() {
        assert_eq!(component_exe_name(ComponentId::Link), Some("combine-link.exe"));
        assert_eq!(
            parse_component_tag("link-v0.1.0"),
            Some((ComponentId::Link, SemVer { major: 0, minor: 1, patch: 0 }))
        );

        let manifest = default_suite_manifest();
        let link_rel = manifest
            .iter()
            .find(|r| r.id == ComponentId::Link)
            .expect("ComponentId::Link missing from default_suite_manifest");
        assert_eq!(link_rel.version, SemVer { major: 0, minor: 5, patch: 1 });
        assert_eq!(
            link_rel.download_url,
            "https://github.com/nozinoz/combine-suite-releases/releases/download/link-v0.5.1/link-v0.5.1-win64.zip"
        );

        let views = build_component_views(&manifest);
        let link_view = views
            .iter()
            .find(|v| v.id == ComponentId::Link)
            .expect("ComponentId::Link missing from build_component_views");
        assert_eq!(link_view.slug, "link");
        assert_eq!(link_view.name, "Combine Link");
        assert_eq!(link_view.description, ComponentId::Link.description());
        assert!(link_view.description.contains("LAN library/gig sync"));
        assert!(link_view.description.contains("Combine Assist"));
        assert_eq!(link_view.available_version, "0.5.1");
        assert_eq!(link_view.download_url, link_rel.download_url);

        if component_is_on_disk(ComponentId::Link) {
            assert!(link_view.installed_version.is_some());
        } else {
            assert_eq!(link_view.installed_version, None);
            assert_eq!(link_view.status, UpdateStatus::NotInstalled);
            assert_eq!(default_installed_version(ComponentId::Link), None);
        }
    }

    #[test]
    fn parses_github_release_for_link_and_extracts_root_exe_zip() {
        let sha = "ABCDEF0123456789ABCDEF0123456789ABCDEF0123456789ABCDEF0123456789";
        let json = format!(
            r#"[{{
                "tag_name": "link-v0.1.0",
                "draft": false,
                "prerelease": false,
                "published_at": "2026-12-07T00:00:00Z",
                "html_url": "https://github.com/nozinoz/combine-suite-releases/releases/tag/link-v0.1.0",
                "body": "Combine Link v0.1.0\nSHA-256: {sha}",
                "assets": [{{
                    "name": "link-v0.1.0-win64.zip",
                    "browser_download_url": "https://github.com/nozinoz/combine-suite-releases/releases/download/link-v0.1.0/link-v0.1.0-win64.zip",
                    "size": 1234567
                }}]
            }}]"#
        );
        let parsed = parse_github_releases_manifest(&json, false).unwrap();
        let link_rel = parsed
            .components
            .iter()
            .find(|r| r.id == ComponentId::Link)
            .unwrap();
        assert_eq!(link_rel.version, SemVer { major: 0, minor: 1, patch: 0 });
        assert_eq!(link_rel.sha256, sha);
        assert_eq!(parsed.release_sizes.get("link").copied(), Some(1234567));

        let dir = std::env::temp_dir().join("combine_pkg_mgr_link_zip_test");
        let _ = fs::remove_dir_all(&dir);
        let src = dir.join("src");
        fs::create_dir_all(&src).unwrap();
        let exe_src = src.join("combine-link.exe");
        fs::write(&exe_src, b"dummy-combine-link").unwrap();
        let zip_path = dir.join("link-v0.1.0-win64.zip");
        let compress_script = format!(
            "Compress-Archive -Path '{}' -DestinationPath '{}' -Force",
            exe_src.to_string_lossy().replace('\'', "''"),
            zip_path.to_string_lossy().replace('\'', "''")
        );
        run_powershell_hidden(&compress_script).unwrap();

        let target = dir.join("bin").join("link");
        install_downloaded_asset(&zip_path, &target).unwrap();
        assert!(target.join("combine-link.exe").is_file());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn model_manifest_parses_and_validates_paths() {
        let sha = "2fb97e3996f6f002c31937f326b1061dad0f146f8462c3fe5205d8b1eb7fb773";
        let raw = format!(
            "models=20261119\n\
             file=htdemucs.onnx|{sha}|174264717|htdemucs.onnx\n\
             file=openvino/onnxruntime.dll|{sha}|16161648|openvino__onnxruntime.dll\n"
        );
        let parsed = ModelManifest::parse(&raw).unwrap();
        assert_eq!(parsed.label, "20261119");
        assert_eq!(parsed.files.len(), 2);
        assert_eq!(parsed.files[1].path, "openvino/onnxruntime.dll");
        assert_eq!(parsed.files[1].asset, "openvino__onnxruntime.dll");

        let traversal = format!("file=../evil.dll|{sha}|100|evil.dll\n");
        assert!(ModelManifest::parse(&traversal).is_err());

        let bad_ext = format!("file=script.exe|{sha}|100|script.exe\n");
        assert!(ModelManifest::parse(&bad_ext).is_err());

        let bad_sha = "file=htdemucs.onnx|deadbeef|100|htdemucs.onnx\n";
        assert!(ModelManifest::parse(bad_sha).is_err());
    }

    #[test]
    fn stems_status_checks_required_core_files() {
        let dir = std::env::temp_dir().join("combine_pkg_mgr_stems_status_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let s0 = get_stems_engine_status_in(&dir);
        assert!(!s0.installed);
        assert_eq!(s0.file_count, 0);

        fs::write(dir.join("onnxruntime.dll"), b"ort").unwrap();
        let s1 = get_stems_engine_status_in(&dir);
        assert!(!s1.installed);
        assert_eq!(s1.file_count, 1);

        // Partial 2-file install must NOT report ready/installed
        fs::write(dir.join("htdemucs.onnx"), b"model").unwrap();
        let s2 = get_stems_engine_status_in(&dir);
        assert!(!s2.installed);
        assert_eq!(s2.file_count, 2);
        assert_eq!(s2.disk_bytes, 8);

        fs::write(dir.join("htdemucs_ft-3.onnx"), b"ft3").unwrap();
        let s3 = get_stems_engine_status_in(&dir);
        assert!(s3.installed);
        assert_eq!(s3.file_count, 3);
        assert_eq!(s3.disk_bytes, 11);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn build_info_parser_and_no_stale_fallback_guesses() {
        assert_eq!(
            parse_build_info_version("version=2.2.0 asio=on stems=on test_build=no"),
            Some(SemVer { major: 2, minor: 2, patch: 0 })
        );
        assert_eq!(
            parse_build_info_version("crate version=0.6.0 commit=abc1234 dirty=no"),
            Some(SemVer { major: 0, minor: 6, patch: 0 })
        );
        assert_eq!(parse_build_info_version("no-version-here"), None);

        // Non-PE dummy file must return None (never a stale 1.5.0/0.4.1 guess)
        let dir = std::env::temp_dir().join("combine_pkg_mgr_build_info_stub_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let stub = dir.join("decks.exe");
        fs::write(&stub, b"not-a-pe-binary").unwrap();
        assert_eq!(probe_binary_build_info_version(&stub), None);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn merge_signed_manifest_copies_release_dates_and_sizes() {
        let mut base = SuiteManifest {
            schema_version: 1,
            generated_at: None,
            signature: None,
            signature_ed25519: None,
            components: default_suite_manifest(),
            release_dates: HashMap::new(),
            release_sizes: HashMap::new(),
        };
        let mut signed = base.clone();
        signed.generated_at = Some("2026-12-20T00:00:00Z".to_string());
        signed.signature_ed25519 = Some("ab".repeat(64));
        signed.components[0].version = SemVer { major: 2, minor: 4, patch: 0 };
        signed.release_dates.insert("decks".to_string(), "2026-12-20T01:00:00Z".to_string());
        signed.release_sizes.insert("decks".to_string(), 99_000_000);
        signed.release_dates.insert("crate".to_string(), "2026-12-19T12:00:00Z".to_string());
        signed.release_sizes.insert("crate".to_string(), 44_000_000);

        merge_signed_manifest(&mut base, &signed);
        assert_eq!(base.components[0].version, SemVer { major: 2, minor: 4, patch: 0 });
        assert_eq!(base.release_dates.get("decks").map(String::as_str), Some("2026-12-20T01:00:00Z"));
        assert_eq!(base.release_sizes.get("decks").copied(), Some(99_000_000));
        assert_eq!(base.release_dates.get("crate").map(String::as_str), Some("2026-12-19T12:00:00Z"));
        assert_eq!(base.release_sizes.get("crate").copied(), Some(44_000_000));
        assert_eq!(base.generated_at.as_deref(), Some("2026-12-20T00:00:00Z"));
    }

    #[test]
    fn filter_component_releases_collects_matching_entries_across_slices() {
        let releases = vec![
            GitHubRelease {
                tag_name: "decks-v2.2.0".to_string(),
                draft: false,
                prerelease: false,
                published_at: Some("2026-12-20T00:00:00Z".to_string()),
                html_url: "https://example.invalid/decks-2.2.0".to_string(),
                body: Some("Deck updates".to_string()),
                assets: vec![],
            },
            GitHubRelease {
                tag_name: "assist-v0.4.0".to_string(),
                draft: false,
                prerelease: false,
                published_at: Some("2026-12-20T00:00:00Z".to_string()),
                html_url: "https://example.invalid/assist-0.4.0".to_string(),
                body: Some("Assist notes".to_string()),
                assets: vec![],
            },
            GitHubRelease {
                tag_name: "assist-v0.3.0".to_string(),
                draft: true,
                prerelease: false,
                published_at: None,
                html_url: "https://example.invalid/assist-0.3.0".to_string(),
                body: None,
                assets: vec![],
            },
        ];
        let assist = filter_component_releases(releases, ComponentId::Assist);
        assert_eq!(assist.len(), 1);
        assert_eq!(assist[0].version, "0.4.0");
        assert_eq!(assist[0].body, "Assist notes");
    }

    #[test]
    fn offline_bundle_export_and_import_records_installed_versions() {
        let root = std::env::temp_dir().join(format!("combine_pkg_mgr_offline_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let src_bin = root.join("src").join("bin");
        let dst_bin = root.join("dst").join("bin");
        fs::create_dir_all(src_bin.join("decks")).unwrap();
        fs::create_dir_all(src_bin.join("crate")).unwrap();
        fs::write(src_bin.join("decks").join("decks.exe"), b"decks-bin").unwrap();
        fs::write(src_bin.join("crate").join("crate.exe"), b"crate-bin").unwrap();

        let src_installed = root.join("src").join("installed.json");
        record_installed_version(&src_installed, ComponentId::Decks, SemVer { major: 2, minor: 2, patch: 0 }).unwrap();
        record_installed_version(&src_installed, ComponentId::Crate, SemVer { major: 0, minor: 6, patch: 0 }).unwrap();

        let bundle_zip = root.join("Combine-Offline-Bundle.zip");
        export_offline_bundle_from(&src_bin, &src_installed, &bundle_zip).unwrap();
        assert!(bundle_zip.is_file());

        let dst_installed = root.join("dst").join("installed.json");
        let msg = import_offline_bundle_into(&bundle_zip, &dst_bin, &dst_installed).unwrap();
        assert!(msg.contains("2 component version(s) recorded"), "msg={msg}");
        assert!(dst_bin.join("decks").join("decks.exe").is_file());
        assert!(dst_bin.join("crate").join("crate.exe").is_file());

        let loaded = load_recorded_versions_raw(&dst_installed);
        assert_eq!(loaded.get(&ComponentId::Decks).copied(), Some(SemVer { major: 2, minor: 2, patch: 0 }));
        assert_eq!(loaded.get(&ComponentId::Crate).copied(), Some(SemVer { major: 0, minor: 6, patch: 0 }));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn download_release_asset_streams_retries_and_verifies_sha256() {
        use std::io::{Read as _, Write as _};
        use std::net::TcpListener;
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Arc;

        let payload = vec![0x5A_u8; 600 * 1024]; // > 2 chunks of 256 KB
        let sha: String = Sha256::digest(&payload).iter().map(|b| format!("{b:02x}")).collect();

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let hits = Arc::new(AtomicUsize::new(0));
        let hits_srv = Arc::clone(&hits);
        let payload_srv = payload.clone();

        let srv = std::thread::spawn(move || {
            for stream_res in listener.incoming().take(2) {
                let mut stream = stream_res.unwrap();
                let mut req_buf = [0u8; 1024];
                let _ = stream.read(&mut req_buf);
                let n = hits_srv.fetch_add(1, Ordering::SeqCst);
                if n == 0 {
                    // Simulate transient 503 error on attempt 1 so retry logic triggers.
                    let _ = stream.write_all(b"HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                } else {
                    let hdr = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        payload_srv.len()
                    );
                    let _ = stream.write_all(hdr.as_bytes());
                    let _ = stream.write_all(&payload_srv);
                }
            }
        });

        let dir = std::env::temp_dir().join(format!("combine_pkg_mgr_dl_stream_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let dest = dir.join("asset.zip");
        let url = format!("http://{addr}/asset.zip");

        let bytes = download_release_asset(&url, &dest, &sha).unwrap();
        assert_eq!(bytes, payload.len() as u64);
        assert_eq!(hits.load(Ordering::SeqCst), 2);
        assert_eq!(fs::read(&dest).unwrap(), payload);

        // Second call reuses verified cache without hitting server.
        let cached_bytes = download_release_asset(&url, &dest, &sha).unwrap();
        assert_eq!(cached_bytes, payload.len() as u64);
        assert_eq!(hits.load(Ordering::SeqCst), 2);

        let _ = srv.join();
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn photon_runtime_status_detects_exe_and_model4_files() {
        let root = std::env::temp_dir().join("combine_pkg_mgr_photon_probe_test");
        let _ = fs::remove_dir_all(&root);
        let app = root.join("app");
        let models = root.join("models");
        fs::create_dir_all(&app).unwrap();
        fs::create_dir_all(models.join("stem1")).unwrap();

        let empty = get_photon_runtime_status_in(&app, &models);
        assert!(!empty.installed);
        assert_eq!(empty.model_count, 0);

        fs::write(app.join("photon_inference.exe"), b"exe").unwrap();
        fs::write(app.join("ggml-vulkan.dll"), b"vk").unwrap();
        fs::write(models.join("stem1").join("bs_roformer.model4"), b"m4").unwrap();

        let ready = get_photon_runtime_status_in(&app, &models);
        assert!(ready.installed);
        assert_eq!(ready.model_count, 1);
        assert!(ready.backends.contains(&"GGML Vulkan".to_string()));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn kit_trellis_assist_exe_names_and_signed_manifest_asset_extraction_work() {
        assert_eq!(component_exe_name(ComponentId::Kit), Some("combine-kit.exe"));
        assert_eq!(component_exe_name(ComponentId::Trellis), Some("trellis.exe"));
        assert_eq!(component_exe_name(ComponentId::Assist), Some("combine-assist.exe"));
        assert_eq!(component_exe_name(ComponentId::Synth), Some("synth.exe"));

        let json = r#"[
            {
                "tag_name": "suite-manifest-latest",
                "draft": false,
                "prerelease": false,
                "html_url": "https://example.invalid/suite-manifest-latest",
                "body": "Signed manifest",
                "assets": [
                    {
                        "name": "suite-manifest.json",
                        "browser_download_url": "https://example.invalid/suite-manifest.json",
                        "size": 2048
                    }
                ]
            }
        ]"#;
        assert_eq!(
            extract_signed_manifest_asset_url(json).as_deref(),
            Some("https://example.invalid/suite-manifest.json")
        );
    }

    #[test]
    fn signed_manifest_ed25519_rejects_tampered_payload() {
        let (pkcs8_hex, pub_hex) = keygen_ed25519().unwrap();
        let pub_bytes: Vec<u8> = (0..pub_hex.len())
            .step_by(2)
            .filter_map(|i| u8::from_str_radix(&pub_hex[i..i + 2], 16).ok())
            .collect();

        let mut manifest = SuiteManifest {
            schema_version: 1,
            generated_at: None,
            signature: None,
            signature_ed25519: None,
            components: default_suite_manifest(),
            release_dates: HashMap::new(),
            release_sizes: HashMap::new(),
        };
        sign_manifest_ed25519(&mut manifest, &pkcs8_hex).unwrap();
        assert!(verify_manifest_ed25519(&manifest, &pub_bytes).is_ok());

        // Tamper with a single component hash after signing: Ed25519 verification must fail.
        manifest.components[0].sha256 = "00".repeat(32);
        assert!(verify_manifest_ed25519(&manifest, &pub_bytes).is_err());
    }

    #[test]
    fn staged_extraction_aborts_on_corrupt_sha256_or_bad_ed25519_and_preserves_prior_binary() {
        let dir = std::env::temp_dir().join(format!("combine_pkg_mgr_rollback_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let target = dir.join("bin").join("console");
        fs::create_dir_all(&target).unwrap();
        let prior_exe = target.join("console.exe");
        let prior_bytes = b"PRIOR-WORKING-CONSOLE-V0.4.0";
        fs::write(&prior_exe, prior_bytes).unwrap();

        // Build a valid zip archive for v0.5.0
        let src_dir = dir.join("new_src");
        fs::create_dir_all(&src_dir).unwrap();
        let new_exe = src_dir.join("console.exe");
        fs::write(&new_exe, b"NEW-CONSOLE-V0.5.0").unwrap();
        let zip_path = dir.join("console-v0.5.0-win64.zip");
        let compress_script = format!(
            "Compress-Archive -Path '{}' -DestinationPath '{}' -Force",
            new_exe.to_string_lossy().replace('\'', "''"),
            zip_path.to_string_lossy().replace('\'', "''")
        );
        run_powershell_hidden(&compress_script).unwrap();

        let zip_bytes = fs::read(&zip_path).unwrap();
        let valid_sha: String = Sha256::digest(&zip_bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let corrupt_sha = "ff".repeat(32);

        // Generate real Ed25519 release signing keys
        let (pkcs8_hex, pub_hex) = keygen_ed25519().unwrap();
        let pub_bytes: Vec<u8> = (0..pub_hex.len())
            .step_by(2)
            .filter_map(|i| u8::from_str_radix(&pub_hex[i..i + 2], 16).ok())
            .collect();
        let mut manifest = SuiteManifest {
            schema_version: 1,
            generated_at: None,
            signature: None,
            signature_ed25519: None,
            components: default_suite_manifest(),
            release_dates: HashMap::new(),
            release_sizes: HashMap::new(),
        };
        sign_manifest_ed25519(&mut manifest, &pkcs8_hex).unwrap();

        // 1. Corrupted SHA-256 must abort and preserve prior binary atomically
        let err_sha = staged_verified_install(
            &zip_path,
            &corrupt_sha,
            Some((&manifest, &pub_bytes)),
            &target,
            |_| Ok(()),
        )
        .unwrap_err();
        assert!(err_sha.contains("SHA-256 mismatch"), "unexpected err: {err_sha}");
        assert_eq!(fs::read(&prior_exe).unwrap(), prior_bytes);
        assert!(!target.with_extension("staging").exists());

        // 2. Invalid / tampered Ed25519 signature must abort and preserve prior binary atomically
        let mut bad_manifest = manifest.clone();
        bad_manifest.components[2].sha256 = "aa".repeat(32); // tamper after signing
        let err_sig = staged_verified_install(
            &zip_path,
            &valid_sha,
            Some((&bad_manifest, &pub_bytes)),
            &target,
            |_| Ok(()),
        )
        .unwrap_err();
        assert!(err_sig.contains("Ed25519"), "unexpected err: {err_sig}");
        assert_eq!(fs::read(&prior_exe).unwrap(), prior_bytes);
        assert!(!target.with_extension("staging").exists());

        // 3. Missing Ed25519 signature must be rejected strictly
        let mut unsigned = manifest.clone();
        unsigned.signature_ed25519 = None;
        let err_missing_sig = staged_verified_install(
            &zip_path,
            &valid_sha,
            Some((&unsigned, &pub_bytes)),
            &target,
            |_| Ok(()),
        )
        .unwrap_err();
        assert!(err_missing_sig.contains("signature_ed25519"));
        assert_eq!(fs::read(&prior_exe).unwrap(), prior_bytes);

        // 4. Corrupt ZIP bytes (even with matching SHA-256) fail staged extraction & preserve prior binary
        let bad_zip = dir.join("corrupt.zip");
        let bad_bytes = b"NOT-A-VALID-ZIP-ARCHIVE";
        fs::write(&bad_zip, bad_bytes).unwrap();
        let bad_zip_sha: String = Sha256::digest(bad_bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let err_zip = staged_verified_install(
            &bad_zip,
            &bad_zip_sha,
            Some((&manifest, &pub_bytes)),
            &target,
            |_| Ok(()),
        )
        .unwrap_err();
        assert!(err_zip.contains("extraction failed"), "unexpected err: {err_zip}");
        assert_eq!(fs::read(&prior_exe).unwrap(), prior_bytes);
        assert!(!target.with_extension("staging").exists());

        // 5. Post-stage validation failure aborts cleanly & preserves prior binary
        let err_val = staged_verified_install(
            &zip_path,
            &valid_sha,
            Some((&manifest, &pub_bytes)),
            &target,
            |_| Err("missing required dll".into()),
        )
        .unwrap_err();
        assert!(err_val.contains("validation failed"));
        assert_eq!(fs::read(&prior_exe).unwrap(), prior_bytes);

        // 6. Valid Ed25519 + valid SHA-256 + valid zip succeeds cleanly
        staged_verified_install(
            &zip_path,
            &valid_sha,
            Some((&manifest, &pub_bytes)),
            &target,
            |stage| {
                if stage.join("console.exe").is_file() {
                    Ok(())
                } else {
                    Err("console.exe missing".into())
                }
            },
        )
        .unwrap();
        assert_eq!(fs::read(&prior_exe).unwrap(), b"NEW-CONSOLE-V0.5.0");
        assert!(!target.with_extension("staging").exists());
        assert!(!target.with_extension("backup").exists());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn forage_pack_probe_distinguishes_managed_pack_local_library_and_ready() {
        let root = std::env::temp_dir().join(format!(
            "combine_pkg_mgr_forage_probe_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        let managed = root.join("packs").join("forage-library");
        let local = root.join("Maschine 2 Library");
        let paths_json = root.join("packs").join("library-paths.json");

        // 1. Neither managed pack nor local library exists -> ready
        let st_ready = get_forage_pack_status_in(&managed, &local, &paths_json);
        assert_eq!(st_ready.status_kind, "ready");
        assert!(!st_ready.installed);
        assert!(!st_ready.managed_installed);
        assert!(!st_ready.local_linked);
        assert_eq!(st_ready.sample_count, 0);
        assert_eq!(st_ready.disk_bytes, 0);

        // 2. Authorized local library present with mixed audio & non-audio files -> local_linked (read-only)
        let local_samples = local.join("Samples");
        fs::create_dir_all(&local_samples).unwrap();
        fs::write(local_samples.join("kick.wav"), b"RIFF1234").unwrap();
        fs::write(local_samples.join("snare.FLAC"), b"fLaC123456").unwrap();
        fs::write(local_samples.join("hat.ogg"), b"OggS12").unwrap();
        fs::write(local_samples.join("pad.mp3"), b"ID31234").unwrap();
        fs::write(local.join("readme.txt"), b"notes").unwrap();

        let st_local = get_forage_pack_status_in(&managed, &local, &paths_json);
        assert_eq!(st_local.status_kind, "local_linked");
        assert!(!st_local.managed_installed);
        assert!(st_local.local_linked);
        assert_eq!(st_local.local_sample_count, 4);
        assert_eq!(st_local.local_disk_bytes, 8 + 10 + 6 + 7 + 5);
        assert!(st_local
            .active_paths
            .iter()
            .any(|p| p.ends_with("Samples")));

        // 3. Managed pack installed alongside local library -> installed
        fs::create_dir_all(managed.join("Samples")).unwrap();
        fs::write(managed.join("Samples").join("bass.wav"), b"RIFFBASS").unwrap();
        let st_inst = get_forage_pack_status_in(&managed, &local, &paths_json);
        assert_eq!(st_inst.status_kind, "installed");
        assert!(st_inst.installed);
        assert!(st_inst.managed_installed);
        assert!(st_inst.local_linked);
        assert_eq!(st_inst.managed_sample_count, 1);
        assert_eq!(st_inst.sample_count, 5);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn forage_library_paths_json_roundtrip_and_atomic_sync() {
        let root = std::env::temp_dir().join(format!(
            "combine_pkg_mgr_forage_paths_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        let managed = root.join("packs").join("forage-library");
        let local = root.join("Maschine 2 Library");
        let custom = root.join("CustomSamples");
        let paths_json = root.join("packs").join("library-paths.json");

        fs::create_dir_all(managed.join("Samples")).unwrap();
        fs::write(managed.join("Samples").join("808.wav"), b"RIFF808").unwrap();
        fs::create_dir_all(local.join("Samples")).unwrap();
        fs::write(local.join("Samples").join("clap.flac"), b"fLaCCLAP").unwrap();
        fs::create_dir_all(&custom).unwrap();
        fs::write(custom.join("perc.ogg"), b"OggSPERC").unwrap();

        let msg = link_local_forage_library_in(&custom, &paths_json, &managed, &local).unwrap();
        assert!(msg.contains("1 samples"), "msg={msg}");

        let loaded = load_forage_library_paths_in(&paths_json);
        assert_eq!(loaded.schema_version, 1);
        assert_eq!(
            loaded.managed_pack_dir.as_deref(),
            Some(managed.to_string_lossy().as_ref())
        );
        assert_eq!(loaded.linked_library_dirs.len(), 2);
        assert_eq!(loaded.active_sample_paths.len(), 3);
        assert!(loaded
            .active_sample_paths
            .iter()
            .any(|p| p == &managed.join("Samples").to_string_lossy().to_string()));
        assert!(loaded
            .active_sample_paths
            .iter()
            .any(|p| p == &local.join("Samples").to_string_lossy().to_string()));
        assert!(loaded
            .active_sample_paths
            .iter()
            .any(|p| p == &custom.to_string_lossy().to_string()));

        // No stray .tmp files left next to library-paths.json
        let tmp_count = fs::read_dir(paths_json.parent().unwrap())
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
            .count();
        assert_eq!(tmp_count, 0);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn forage_pack_http_zip_install_verifies_sha256_and_rejects_tampering() {
        use std::io::{Read as _, Write as _};
        use std::net::TcpListener;

        let root = std::env::temp_dir().join(format!(
            "combine_pkg_mgr_forage_zip_http_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        let src_tree = root.join("src_pack");
        fs::create_dir_all(src_tree.join("Samples")).unwrap();
        fs::write(src_tree.join("Samples").join("kick.wav"), b"RIFFKICKDATA").unwrap();
        fs::write(src_tree.join("Samples").join("synth.flac"), b"fLaCSYNTHDATA").unwrap();

        let zip_path = root.join("forage-pack.zip");
        let compress_script = format!(
            "Compress-Archive -Path '{}' -DestinationPath '{}' -Force",
            src_tree.join("*").to_string_lossy().replace('\'', "''"),
            zip_path.to_string_lossy().replace('\'', "''")
        );
        run_powershell_hidden(&compress_script).unwrap();
        let zip_bytes = fs::read(&zip_path).unwrap();
        let valid_sha: String = Sha256::digest(&zip_bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let wrong_sha = "ab".repeat(32);

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let base_url = format!("http://{addr}");

        let bad_manifest = serde_json::json!({
            "pack_id": "forage-library",
            "version": "1.0.0",
            "zip_url": format!("{base_url}/forage-pack.zip"),
            "zip_sha256": wrong_sha,
            "zip_size": zip_bytes.len()
        })
        .to_string();
        let good_manifest = serde_json::json!({
            "pack_id": "forage-library",
            "version": "1.0.0",
            "zip_url": format!("{base_url}/forage-pack.zip"),
            "zip_sha256": valid_sha,
            "zip_size": zip_bytes.len()
        })
        .to_string();

        let zip_bytes_srv = zip_bytes.clone();
        let srv = std::thread::spawn(move || {
            for stream_res in listener.incoming().take(4) {
                let mut stream = stream_res.unwrap();
                let mut req_buf = [0u8; 2048];
                let n = stream.read(&mut req_buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&req_buf[..n]);
                let path = req
                    .lines()
                    .next()
                    .and_then(|l| l.split_whitespace().nth(1))
                    .unwrap_or("/");
                if path == "/bad-manifest.json" {
                    let hdr = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        bad_manifest.len()
                    );
                    let _ = stream.write_all(hdr.as_bytes());
                    let _ = stream.write_all(bad_manifest.as_bytes());
                } else if path == "/good-manifest.json" {
                    let hdr = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        good_manifest.len()
                    );
                    let _ = stream.write_all(hdr.as_bytes());
                    let _ = stream.write_all(good_manifest.as_bytes());
                } else {
                    let hdr = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        zip_bytes_srv.len()
                    );
                    let _ = stream.write_all(hdr.as_bytes());
                    let _ = stream.write_all(&zip_bytes_srv);
                }
            }
        });

        let packs_dir = root.join("dst").join("packs");
        let managed = packs_dir.join("forage-library");
        let local = root.join("missing-local");
        let paths_json = packs_dir.join("library-paths.json");

        // 1. Tampered SHA-256 must fail cleanly without creating target pack or leaving .part files
        let mut bad_events = Vec::new();
        let err = sync_forage_library_pack_and_paths_in(
            &format!("{base_url}/bad-manifest.json"),
            &managed,
            &local,
            &paths_json,
            |p| bad_events.push(p),
        )
        .unwrap_err();
        assert!(err.contains("SHA-256 mismatch"), "unexpected err: {err}");
        assert!(!managed.exists());
        assert!(!paths_json.exists());

        // 2. Valid SHA-256 downloads, verifies, extracts, emits progress, and writes library-paths.json
        let mut good_events = Vec::new();
        let msg = sync_forage_library_pack_and_paths_in(
            &format!("{base_url}/good-manifest.json"),
            &managed,
            &local,
            &paths_json,
            |p| good_events.push(p),
        )
        .unwrap();
        assert!(msg.contains("2 samples"), "msg={msg}");
        assert!(managed.join("Samples").join("kick.wav").is_file());
        assert!(managed.join("Samples").join("synth.flac").is_file());
        assert!(good_events.iter().any(|e| e.stage == "checking"));
        assert!(good_events.iter().any(|e| e.stage == "downloading"));
        assert!(good_events.iter().any(|e| e.stage == "extracting"));
        assert!(good_events.iter().any(|e| e.stage == "done"));

        let saved_paths = load_forage_library_paths_in(&paths_json);
        assert_eq!(
            saved_paths.managed_pack_dir.as_deref(),
            Some(managed.to_string_lossy().as_ref())
        );
        assert_eq!(saved_paths.active_sample_paths.len(), 1);

        let _ = srv.join();
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn forage_import_zip_and_link_folder_work_cleanly() {
        let root = std::env::temp_dir().join(format!(
            "combine_pkg_mgr_forage_import_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);

        let src_pack = root.join("src_zip");
        fs::create_dir_all(src_pack.join("Samples")).unwrap();
        fs::write(src_pack.join("Samples").join("rim.wav"), b"RIFFRIM").unwrap();
        let zip_file = root.join("forage-factory.zip");
        let compress_script = format!(
            "Compress-Archive -Path '{}' -DestinationPath '{}' -Force",
            src_pack.join("*").to_string_lossy().replace('\'', "''"),
            zip_file.to_string_lossy().replace('\'', "''")
        );
        run_powershell_hidden(&compress_script).unwrap();

        let managed = root.join("packs").join("forage-library");
        let default_local = root.join("missing-default-local");
        let paths_json = root.join("packs").join("library-paths.json");

        let zip_msg =
            import_forage_library_pack_in(&zip_file, &managed, &paths_json, &default_local)
                .unwrap();
        assert!(zip_msg.contains("1 samples"), "zip_msg={zip_msg}");
        assert!(managed.join("Samples").join("rim.wav").is_file());

        // Empty folder without audio samples must be rejected
        let empty_dir = root.join("empty_lib");
        fs::create_dir_all(&empty_dir).unwrap();
        assert!(
            import_forage_library_pack_in(&empty_dir, &managed, &paths_json, &default_local)
                .is_err()
        );

        // Local library folder with samples links read-only without copying/modifying source
        let local_lib = root.join("UserSampleLib");
        fs::create_dir_all(local_lib.join("Samples")).unwrap();
        fs::write(local_lib.join("Samples").join("tom.mp3"), b"ID3TOM").unwrap();
        let link_msg =
            import_forage_library_pack_in(&local_lib, &managed, &paths_json, &default_local)
                .unwrap();
        assert!(link_msg.contains("Linked local sound library"), "link_msg={link_msg}");
        assert!(local_lib.join("Samples").join("tom.mp3").is_file());

        let st = get_forage_pack_status_in(&managed, &default_local, &paths_json);
        assert!(st.managed_installed);
        assert!(st.local_linked);
        assert_eq!(st.sample_count, 2);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn forage_pack_http_individual_files_sync_and_tamper_rejection() {
        use std::io::{Read as _, Write as _};
        use std::net::TcpListener;

        let root = std::env::temp_dir().join(format!(
            "combine_pkg_mgr_forage_files_http_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);

        let sample_bytes = b"OggS-FORAGE-LEAD-SAMPLE".to_vec();
        let valid_sha: String = Sha256::digest(&sample_bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let base_url = format!("http://{addr}");

        let good_manifest = format!(
            "pack=forage-library\nversion=1.0.0\nbase={base_url}/\nfile=Samples/lead.ogg|{valid_sha}|{}|lead.ogg\n",
            sample_bytes.len()
        );
        let bad_manifest = format!(
            "pack=forage-library\nversion=1.0.0\nbase={base_url}/\nfile=Samples/lead.ogg|{}|{}|bad_lead.ogg\n",
            valid_sha,
            sample_bytes.len()
        );
        let tampered_bytes = b"OggS-TAMPERED-BYTES!!!!".to_vec(); // same 23-byte length, wrong SHA-256

        let sample_srv = sample_bytes.clone();
        let srv = std::thread::spawn(move || {
            for stream_res in listener.incoming().take(5) {
                let mut stream = stream_res.unwrap();
                let mut req_buf = [0u8; 2048];
                let n = stream.read(&mut req_buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&req_buf[..n]);
                let path = req
                    .lines()
                    .next()
                    .and_then(|l| l.split_whitespace().nth(1))
                    .unwrap_or("/");
                let body: &[u8] = match path {
                    "/good.txt" => good_manifest.as_bytes(),
                    "/bad.txt" => bad_manifest.as_bytes(),
                    "/bad_lead.ogg" => &tampered_bytes,
                    _ => &sample_srv,
                };
                let hdr = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(hdr.as_bytes());
                let _ = stream.write_all(body);
            }
        });

        let managed = root.join("forage-library");
        let mut events = Vec::new();
        let msg1 = sync_forage_library_pack(&format!("{base_url}/good.txt"), &managed, |p| {
            events.push(p);
        })
        .unwrap();
        assert!(msg1.contains("1 downloaded"), "msg1={msg1}");
        assert_eq!(
            fs::read(managed.join("Samples").join("lead.ogg")).unwrap(),
            sample_bytes
        );

        // Second sync keeps verified file without re-downloading
        let msg2 = sync_forage_library_pack(&format!("{base_url}/good.txt"), &managed, |_| {}).unwrap();
        assert!(msg2.contains("1 files verified"), "msg2={msg2}");

        // Tampered file bytes targeting a fresh dir must fail SHA-256 verification cleanly
        let bad_dir = root.join("bad-forage");
        let err = sync_forage_library_pack(&format!("{base_url}/bad.txt"), &bad_dir, |_| {})
            .unwrap_err();
        assert!(err.contains("SHA-256 mismatch"), "unexpected err: {err}");
        assert!(!bad_dir.join("Samples").join("lead.ogg").exists());

        let _ = srv.join();
        let _ = fs::remove_dir_all(&root);
    }
}
