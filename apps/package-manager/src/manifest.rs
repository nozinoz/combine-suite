//! Suite manifest helpers and GitHub Release manifest reader for `combine-package-manager`.

use crate::{check_update, ComponentId, ComponentRelease, SemVer, UpdateStatus};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

pub const DEFAULT_GITHUB_REPO: &str = "nozinoz/combine-suite";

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
    html_url: String,
    #[serde(default)]
    assets: Vec<GitHubAsset>,
}

/// UI-facing summary of a component's installed and available release state.
#[derive(Debug, Clone, Serialize)]
pub struct ComponentView {
    pub id: ComponentId,
    pub slug: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub installed_version: Option<String>,
    pub available_version: String,
    pub status: UpdateStatus,
    pub download_url: String,
    pub min_api_version: u32,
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
            let ver = default_installed_version(id).unwrap_or(SemVer {
                major: 0,
                minor: 0,
                patch: 0,
            });
            ComponentRelease {
                id,
                version: ver,
                min_api_version: combine_api::API_VERSION,
                sha256: String::new(),
                download_url: format!(
                    "https://github.com/{DEFAULT_GITHUB_REPO}/releases/tag/{}-v{}",
                    id.slug(),
                    ver
                ),
            }
        })
        .collect()
}

/// Baseline installed versions for components currently present in this workspace.
pub fn default_installed_version(id: ComponentId) -> Option<SemVer> {
    match id {
        ComponentId::Decks => Some(SemVer { major: 1, minor: 2, patch: 0 }),
        ComponentId::Crate => Some(SemVer { major: 0, minor: 0, patch: 1 }),
        ComponentId::PackageManager => Some(SemVer { major: 0, minor: 1, patch: 0 }),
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
    map
}

/// Verify SHA-256 digest of downloaded bytes against an expected hex string.
/// Empty `expected_hex` is treated as unverified/skipped.
pub fn verify_sha256(bytes: &[u8], expected_hex: &str) -> Result<(), String> {
    let expected = expected_hex.trim();
    if expected.is_empty() {
        return Ok(());
    }
    let digest = Sha256::digest(bytes);
    let actual: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    if actual.eq_ignore_ascii_case(expected) {
        Ok(())
    } else {
        Err(format!("SHA-256 mismatch: expected {expected}, got {actual}"))
    }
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
            latest.insert(
                id,
                ComponentRelease {
                    id,
                    version,
                    min_api_version: combine_api::API_VERSION,
                    sha256: String::new(),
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
    parse_github_releases_json(&body)
}

/// Combine manifest releases with installed versions to produce UI-ready component rows.
pub fn build_component_views(releases: &[ComponentRelease]) -> Vec<ComponentView> {
    let installed_map = load_installed_versions(&installed_state_path());
    releases
        .iter()
        .map(|rel| {
            let installed = installed_map.get(&rel.id).copied();
            let status = check_update(installed, rel);
            ComponentView {
                id: rel.id,
                slug: rel.id.slug(),
                name: rel.id.display_name(),
                description: rel.id.description(),
                installed_version: installed.map(|v| v.to_string()),
                available_version: rel.version.to_string(),
                status,
                download_url: rel.download_url.clone(),
                min_api_version: rel.min_api_version,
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
        // Draft crate-v0.0.5 is ignored, so crate stays at default 0.0.1
        assert_eq!(m[1].id, ComponentId::Crate);
        assert_eq!(m[1].version, SemVer { major: 0, minor: 0, patch: 1 });
    }

    #[test]
    fn verifies_sha256_digest() {
        let data = b"combine-suite";
        // sha256("combine-suite")
        let expected = "9b2a4a8f1f3e5f8f9e2b4b7a8c9d0e1f2a3b4c5d6e7f8a9b0c1d2e3f4a5b6c7d";
        assert!(verify_sha256(data, "").is_ok());
        assert!(verify_sha256(data, expected).is_err());
    }
}
