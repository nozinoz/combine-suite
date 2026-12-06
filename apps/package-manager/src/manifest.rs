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
}

/// Embedded Ed25519 release public key (32 bytes) for verifying signed `manifest.json` payloads.
pub const RELEASE_PUBLIC_KEY_ED25519: [u8; 32] = [
    0x3b, 0x6a, 0x27, 0xbc, 0xce, 0xb6, 0xa4, 0x2d, 0x62, 0xa3, 0xa8, 0xd0, 0x2a, 0x6f, 0x0d, 0x73,
    0x65, 0x32, 0x15, 0x77, 0x1d, 0xe2, 0x43, 0xa6, 0x3a, 0xc0, 0x48, 0xa1, 0x8b, 0x59, 0xda, 0x29,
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
}

/// Parse a per-component release tag such as `decks-v1.2.1` or `package-manager-v0.1.0`.
pub fn parse_component_tag(tag: &str) -> Option<(ComponentId, SemVer)> {
    let (slug, ver_str) = tag.trim().rsplit_once("-v")?;
    let id = ComponentId::from_slug(slug)?;
    let ver = SemVer::parse(ver_str)?;
    Some((id, ver))
}

/// Build the default local suite manifest for all 8 components (offline-safe fallback).
pub fn default_suite_manifest() -> Vec<ComponentRelease> {
    ComponentId::ALL
        .into_iter()
        .map(|id| {
            let (ver, sha256, download_url) = match id {
                ComponentId::Decks => (
                    SemVer { major: 1, minor: 5, patch: 0 },
                    String::new(),
                    "https://github.com/nozinoz/combine-suite-releases/releases/download/decks-v1.5.0/decks-v1.5.0-win64.zip".to_string(),
                ),
                ComponentId::Crate => (
                    SemVer { major: 0, minor: 4, patch: 1 },
                    String::new(),
                    "https://github.com/nozinoz/combine-suite-releases/releases/download/crate-v0.4.1/crate-v0.4.1-win64.zip".to_string(),
                ),
                ComponentId::Console => (
                    SemVer { major: 0, minor: 1, patch: 0 },
                    String::new(),
                    "https://github.com/nozinoz/combine-suite-releases/releases/download/console-v0.1.0/console-v0.1.0-win64.zip".to_string(),
                ),
                ComponentId::PackageManager => (
                    SemVer { major: 0, minor: 3, patch: 1 },
                    String::new(),
                    "https://github.com/nozinoz/combine-suite-releases/releases/download/package-manager-v0.3.1/Combine.Package.Manager_0.3.1_x64-setup.exe".to_string(),
                ),
                _ => (
                    SemVer { major: 0, minor: 0, patch: 0 },
                    String::new(),
                    String::new(),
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

/// Baseline installed versions for components actually present on disk.
pub fn default_installed_version(id: ComponentId) -> Option<SemVer> {
    let exe_name = match id {
        ComponentId::Decks => "decks.exe",
        ComponentId::Crate => "crate.exe",
        ComponentId::Console => "console.exe",
        ComponentId::PackageManager => "combine-package-manager.exe",
        _ => return None,
    };
    let on_disk = install_dir_for(id.slug()).join(exe_name).exists()
        || std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.join(exe_name).exists()))
            .unwrap_or(false);
    if !on_disk {
        return None;
    }
    match id {
        ComponentId::Decks => Some(SemVer { major: 1, minor: 5, patch: 0 }),
        ComponentId::Crate => Some(SemVer { major: 0, minor: 4, patch: 1 }),
        ComponentId::Console => Some(SemVer { major: 0, minor: 1, patch: 0 }),
        ComponentId::PackageManager => Some(SemVer { major: 0, minor: 3, patch: 1 }),
        _ => None,
    }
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
        .set("User-Agent", "combine-package-manager/0.1.0")
        .set("Accept", "application/json")
        .call()
        .map_err(|e| format!("Manifest fetch failed: {e}"))?;
    let body = resp
        .into_string()
        .map_err(|e| format!("Failed to read manifest response: {e}"))?;
    parse_manifest_json(&body)
}

/// Record an installed component version in `installed.json`.
pub fn record_installed_version(path: &Path, id: ComponentId, version: SemVer) -> Result<(), String> {
    let mut map = load_installed_versions(path);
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
/// falling back to `default_installed_version` for any component not listed.
pub fn load_installed_versions(path: &Path) -> HashMap<ComponentId, SemVer> {
    let mut map = HashMap::new();
    for id in ComponentId::ALL {
        if let Some(ver) = default_installed_version(id) {
            map.insert(id, ver);
        }
    }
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
}

fn default_update_policy() -> String {
    "notify".to_string()
}

impl Default for PackageManagerConfig {
    fn default() -> Self {
        let base = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        Self {
            install_dir: base.join("Combine").to_string_lossy().to_string(),
            auto_update: true,
            pre_release: false,
            gig_lock: false,
            theme: "dark".to_string(),
            global_update_policy: default_update_policy(),
            update_policies: HashMap::new(),
            onboarding_done: false,
        }
    }
}

/// Path to `%LOCALAPPDATA%/Combine/config.json`.
pub fn config_path() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("Combine").join("config.json")
}

/// Load `PackageManagerConfig` from `path`, falling back to defaults.
pub fn load_config(path: &Path) -> PackageManagerConfig {
    let Ok(raw) = fs::read_to_string(path) else {
        return PackageManagerConfig::default();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

/// Save `PackageManagerConfig` to `path`.
pub fn save_config(path: &Path, cfg: &PackageManagerConfig) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create config dir: {e}"))?;
    }
    let json = serde_json::to_string_pretty(cfg)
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

/// Fetch all non-draft GitHub releases for `slug` from `repo`.
pub fn list_component_releases(repo: &str, slug: &str) -> Result<Vec<ReleaseEntry>, String> {
    let Some(target_id) = ComponentId::from_slug(slug) else {
        return Err(format!("Unknown component '{slug}'"));
    };
    let url = format!("https://api.github.com/repos/{repo}/releases?per_page=30");
    let resp = ureq::get(&url)
        .set("User-Agent", "combine-package-manager/0.2.3")
        .set("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| format!("GitHub API request failed: {e}"))?;
    let body = resp
        .into_string()
        .map_err(|e| format!("Failed to read GitHub API response: {e}"))?;
    let releases: Vec<GitHubRelease> =
        serde_json::from_str(&body).map_err(|e| format!("Failed to parse GitHub releases: {e}"))?;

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
    Ok(out)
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

/// Archive the current install directory for `slug` under `<install_root>/.rollback/<slug>/<prev_version>/`.
pub fn archive_for_rollback(slug: &str, prev_version: &str) -> Result<(), String> {
    let current = install_dir_for(slug);
    if !current.exists() {
        return Ok(());
    }
    let cfg = load_config(&config_path());
    let root = if cfg.install_dir.trim().is_empty() {
        PackageManagerConfig::default().install_dir
    } else {
        cfg.install_dir
    };
    let rb_dir = PathBuf::from(root).join(".rollback").join(slug).join(prev_version);
    if rb_dir.exists() {
        let _ = fs::remove_dir_all(&rb_dir);
    }
    if let Some(parent) = rb_dir.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Failed creating rollback dir: {e}"))?;
    }
    fs::rename(&current, &rb_dir).map_err(|e| format!("Failed archiving rollback: {e}"))?;
    Ok(())
}

/// Restore the most recent rollback snapshot for `slug` into `install_dir_for(slug)`.
pub fn restore_rollback(slug: &str) -> Result<String, String> {
    let cfg = load_config(&config_path());
    let root = if cfg.install_dir.trim().is_empty() {
        PackageManagerConfig::default().install_dir
    } else {
        cfg.install_dir
    };
    let rb_parent = PathBuf::from(root).join(".rollback").join(slug);
    let mut versions: Vec<PathBuf> = fs::read_dir(&rb_parent)
        .map_err(|_| format!("No rollback snapshot found for '{slug}'"))?
        .filter_map(|e| e.ok().map(|x| x.path()))
        .filter(|p| p.is_dir())
        .collect();
    versions.sort();
    let latest_rb = versions
        .pop()
        .ok_or_else(|| format!("No rollback snapshot found for '{slug}'"))?;
    let prev_ver_str = latest_rb
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("0.0.0")
        .to_string();
    let target = install_dir_for(slug);
    if target.exists() {
        let _ = fs::remove_dir_all(&target);
    }
    if let Some(parent) = target.parent() {
        let _ = fs::create_dir_all(parent);
    }
    fs::rename(&latest_rb, &target).map_err(|e| format!("Rollback restore failed: {e}"))?;
    if let (Some(id), Some(ver)) = (ComponentId::from_slug(slug), SemVer::parse(&prev_ver_str)) {
        let _ = record_installed_version(&installed_state_path(), id, ver);
    }
    Ok(prev_ver_str)
}

/// Export cached `manifest.json` and installed binaries into an offline `.zip` bundle.
pub fn export_offline_bundle(dest_zip: &Path) -> Result<String, String> {
    let cfg = load_config(&config_path());
    let root = PathBuf::from(if cfg.install_dir.trim().is_empty() {
        PackageManagerConfig::default().install_dir
    } else {
        cfg.install_dir
    });
    let bin_dir = root.join("bin");
    if let Some(parent) = dest_zip.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let status = std::process::Command::new("powershell")
        .args([
            "-NoProfile",
            "-Command",
            &format!(
                "Compress-Archive -Path '{}' -DestinationPath '{}' -Force",
                bin_dir.display(),
                dest_zip.display()
            ),
        ])
        .status()
        .map_err(|e| format!("Failed to run Compress-Archive: {e}"))?;
    if !status.success() {
        return Err(format!("Offline bundle export failed with status {status}"));
    }
    Ok(format!("Exported offline bundle to {}", dest_zip.display()))
}

/// Import an offline `.zip` bundle into `<install_dir>/bin`.
pub fn import_offline_bundle(src_zip: &Path) -> Result<String, String> {
    let cfg = load_config(&config_path());
    let root = PathBuf::from(if cfg.install_dir.trim().is_empty() {
        PackageManagerConfig::default().install_dir
    } else {
        cfg.install_dir
    });
    let bin_dir = root.join("bin");
    fs::create_dir_all(&bin_dir).map_err(|e| format!("Failed creating bin dir: {e}"))?;
    let status = std::process::Command::new("powershell")
        .args([
            "-NoProfile",
            "-Command",
            &format!(
                "Expand-Archive -LiteralPath '{}' -DestinationPath '{}' -Force",
                src_zip.display(),
                bin_dir.display()
            ),
        ])
        .status()
        .map_err(|e| format!("Failed to run Expand-Archive: {e}"))?;
    if !status.success() {
        return Err(format!("Offline bundle import failed with status {status}"));
    }
    Ok(format!("Imported offline bundle from {}", src_zip.display()))
}

/// Expand `%LOCALAPPDATA%` if present in a configured path.
fn expand_install_dir(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return PackageManagerConfig::default().install_dir;
    }
    if trimmed.contains("%LOCALAPPDATA%") {
        let local = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        return trimmed.replace("%LOCALAPPDATA%", &local.to_string_lossy());
    }
    trimmed.to_string()
}

/// Target install directory for a component (`<config.install_dir>/bin/<slug>`).
pub fn install_dir_for(slug: &str) -> PathBuf {
    let cfg = load_config(&config_path());
    let base = expand_install_dir(&cfg.install_dir);
    PathBuf::from(base).join("bin").join(slug)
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
        let status = std::process::Command::new("powershell")
            .args([
                "-NoProfile",
                "-Command",
                &format!(
                    "Expand-Archive -LiteralPath '{}' -DestinationPath '{}' -Force",
                    asset_path.display(),
                    stage_dir.display()
                ),
            ])
            .status()
            .map_err(|e| {
                let _ = fs::remove_dir_all(&stage_dir);
                format!("Failed to run Expand-Archive: {e}")
            })?;
        if !status.success() {
            let _ = fs::remove_dir_all(&stage_dir);
            return Err(format!("Archive extraction failed with status {status}"));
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
            format!("Failed to backup existing install: {e}")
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

/// Download a release asset to `dest_path` and verify its SHA-256 if provided.
pub fn download_release_asset(url: &str, dest_path: &Path, expected_sha256: &str) -> Result<u64, String> {
    let resp = ureq::get(url)
        .set("User-Agent", "combine-package-manager/0.1.0")
        .call()
        .map_err(|e| format!("Download failed: {e}"))?;
    let mut buf = Vec::new();
    resp.into_reader()
        .read_to_end(&mut buf)
        .map_err(|e| format!("Failed reading download stream: {e}"))?;
    verify_sha256(&buf, expected_sha256)?;
    if let Some(parent) = dest_path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Failed creating staging dir: {e}"))?;
    }
    fs::write(dest_path, &buf).map_err(|e| format!("Failed writing asset: {e}"))?;
    Ok(buf.len() as u64)
}

/// Parse GitHub Releases API JSON into the latest `ComponentRelease` per component.
pub fn parse_github_releases_json(json: &str) -> Result<Vec<ComponentRelease>, String> {
    let releases: Vec<GitHubRelease> =
        serde_json::from_str(json).map_err(|e| format!("Failed to parse GitHub releases JSON: {e}"))?;

    let mut latest: HashMap<ComponentId, ComponentRelease> = HashMap::new();
    for rel in releases {
        if rel.draft {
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
            let download_url = rel
                .assets
                .iter()
                .find(|a| a.name.ends_with(".zip") || a.name.ends_with(".msi") || a.name.ends_with(".exe"))
                .map(|a| a.browser_download_url.clone())
                .unwrap_or(rel.html_url);
            let sha256 = extract_sha256_from_body(rel.body.as_deref());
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
    Ok(merged)
}

/// Fetch per-component manifests from GitHub Releases (`decks-v*`, `crate-v*`, etc.).
pub fn fetch_github_releases(repo: &str) -> Result<Vec<ComponentRelease>, String> {
    let url = format!("https://api.github.com/repos/{repo}/releases?per_page=30");
    let resp = ureq::get(&url)
        .set("User-Agent", "combine-package-manager/0.1.0")
        .set("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| format!("GitHub API request failed: {e}"))?;
    let body = resp
        .into_string()
        .map_err(|e| format!("Failed to read GitHub API response: {e}"))?;
    let mut parsed = parse_github_releases_json(&body)?;
    let defaults = default_suite_manifest();
    for rel in &mut parsed {
        if rel.sha256.trim().is_empty() {
            if let Some(def) = defaults.iter().find(|d| d.id == rel.id) {
                rel.sha256 = def.sha256.clone();
            }
        }
    }
    Ok(parsed)
}

/// Combine manifest releases with installed versions to produce UI-ready component rows.
pub fn build_component_views(releases: &[ComponentRelease]) -> Vec<ComponentView> {
    let installed_map = load_installed_versions(&installed_state_path());
    releases
        .iter()
        .map(|rel| {
            let installed = if rel.id == ComponentId::PackageManager {
                SemVer::parse(env!("CARGO_PKG_VERSION"))
            } else {
                installed_map.get(&rel.id).copied()
            };
            let status = check_update(installed, rel);
            ComponentView {
                id: rel.id,
                slug: rel.id.slug(),
                name: rel.id.display_name(),
                description: rel.id.description(),
                installed_version: installed.map(|v| v.to_string()),
                previous_version: None,
                available_version: rel.version.to_string(),
                status,
                download_url: rel.download_url.clone(),
                sha256: rel.sha256.clone(),
                min_api_version: rel.min_api_version,
                size_bytes: 0,
                changelog: format!("Release {} v{}", rel.id.display_name(), rel.version),
                health: if installed.is_some() { "healthy" } else { "not_installed" },
                last_used: None,
                disk_bytes: 0,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_manifest_covers_all_eight_components() {
        let m = default_suite_manifest();
        assert_eq!(m.len(), 8);
        assert_eq!(m[0].id, ComponentId::Decks);
        assert_eq!(m[1].id, ComponentId::Crate);
        assert_eq!(m[7].id, ComponentId::PackageManager);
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
        // Draft crate-v0.0.5 is ignored, so crate stays at default 0.4.1
        assert_eq!(m[1].id, ComponentId::Crate);
        assert_eq!(m[1].version, SemVer { major: 0, minor: 4, patch: 1 });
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
}
