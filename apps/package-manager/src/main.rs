#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use combine_package_manager::manifest::{
    build_component_views, compute_manifest_signature, config_path, default_suite_manifest,
    download_release_asset, fetch_github_releases, fetch_manifest_url, install_dir_for,
    install_downloaded_asset, installed_state_path, list_component_releases as fetch_component_releases,
    load_config, load_manifest_file, manifest_cache_path, record_installed_version,
    save_config as write_config, save_manifest_file, verify_manifest_signature, ComponentView,
    PackageManagerConfig, ReleaseEntry, SuiteManifest, DEFAULT_GITHUB_REPO,
};
use combine_package_manager::{ComponentId, SemVer};
use std::path::PathBuf;
use std::process::Command;

#[tauri::command]
fn get_suite_status() -> Vec<ComponentView> {
    let manifest = load_manifest_file(&manifest_cache_path())
        .map(|m| m.components)
        .unwrap_or_else(|_| default_suite_manifest());
    build_component_views(&manifest)
}

#[tauri::command]
fn check_updates(repo: Option<String>) -> Result<Vec<ComponentView>, String> {
    let target = repo.unwrap_or_else(|| DEFAULT_GITHUB_REPO.to_string());
    let releases = fetch_github_releases(&target)?;
    let mut manifest = SuiteManifest {
        schema_version: 1,
        generated_at: None,
        signature: None,
        components: releases.clone(),
    };
    manifest.signature = compute_manifest_signature(&manifest).ok();
    let _ = save_manifest_file(&manifest_cache_path(), &manifest);
    Ok(build_component_views(&releases))
}

#[tauri::command]
fn check_manifest_url(url: String) -> Result<Vec<ComponentView>, String> {
    let manifest = fetch_manifest_url(&url)?;
    verify_manifest_signature(&manifest)?;
    save_manifest_file(&manifest_cache_path(), &manifest)?;
    Ok(build_component_views(&manifest.components))
}

#[tauri::command]
fn get_config() -> PackageManagerConfig {
    load_config(&config_path())
}

#[tauri::command]
fn save_config(config: PackageManagerConfig) -> Result<(), String> {
    write_config(&config_path(), &config)
}

#[tauri::command]
fn list_component_releases(slug: String, repo: Option<String>) -> Result<Vec<ReleaseEntry>, String> {
    let target = repo.unwrap_or_else(|| DEFAULT_GITHUB_REPO.to_string());
    fetch_component_releases(&target, &slug)
}

#[tauri::command]
async fn download_update(
    slug: String,
    download_url: String,
    sha256: Option<String>,
    version: Option<String>,
) -> Result<String, String> {
    if load_config(&config_path()).gig_lock {
        return Err("Gig Lock is enabled — installs and updates are frozen".to_string());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let base = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        let filename = download_url
            .rsplit('/')
            .next()
            .filter(|s| !s.is_empty())
            .unwrap_or("release.bin");
        let dest = base.join("Combine").join("downloads").join(&slug).join(filename);
        let bytes = download_release_asset(&download_url, &dest, sha256.as_deref().unwrap_or(""))?;
        if slug == "package-manager" && dest.extension().and_then(|e| e.to_str()) == Some("exe") {
            Command::new(&dest)
                .arg("/S")
                .spawn()
                .map_err(|e| format!("Failed to launch updater {}: {e}", dest.display()))?;
            std::process::exit(0);
        }
        let target_dir = install_dir_for(&slug);
        install_downloaded_asset(&dest, &target_dir)?;
        if let (Some(id), Some(ver)) = (
            ComponentId::from_slug(&slug),
            version.as_deref().and_then(SemVer::parse),
        ) {
            record_installed_version(&installed_state_path(), id, ver)?;
        }
        Ok(format!(
            "Installed {bytes} bytes to {}",
            target_dir.display()
        ))
    })
    .await
    .map_err(|e| format!("Update task failed: {e}"))?
}

#[tauri::command]
fn launch_component(slug: String) -> Result<String, String> {
    let exe_name = match slug.as_str() {
        "decks" => "decks.exe",
        "crate" => "crate.exe",
        "package-manager" => "combine-package-manager.exe",
        other => return Err(format!("No executable mapped for component '{other}'")),
    };
    let installed_candidate = install_dir_for(&slug).join(exe_name);
    let candidate = if installed_candidate.exists() {
        installed_candidate
    } else {
        let current_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()));
        current_dir
            .map(|d| d.join(exe_name))
            .filter(|p| p.exists())
            .unwrap_or_else(|| PathBuf::from(exe_name))
    };

    Command::new(&candidate)
        .spawn()
        .map_err(|e| format!("Failed to launch {}: {e}", candidate.display()))?;
    Ok(format!("Launched {}", candidate.display()))
}

#[tauri::command]
fn uninstall_component(slug: String) -> Result<String, String> {
    if load_config(&config_path()).gig_lock {
        return Err("Gig Lock is enabled — uninstalls are frozen".to_string());
    }
    let dir = install_dir_for(&slug);
    if dir.exists() {
        std::fs::remove_dir_all(&dir)
            .map_err(|e| format!("Failed to remove {}: {e}", dir.display()))?;
    }
    if installed_state_path().exists() {
        if let Ok(raw) = std::fs::read_to_string(installed_state_path()) {
            if let Ok(mut map) = serde_json::from_str::<std::collections::HashMap<String, String>>(&raw) {
                map.remove(&slug);
                if let Ok(json) = serde_json::to_string_pretty(&map) {
                    let _ = std::fs::write(installed_state_path(), json);
                }
            }
        }
    }
    Ok(format!("Uninstalled {slug}"))
}

#[tauri::command]
fn open_install_folder(slug: String) -> Result<String, String> {
    let dir = install_dir_for(&slug);
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("Failed to access {}: {e}", dir.display()))?;
    Command::new("explorer")
        .arg(&dir)
        .spawn()
        .map_err(|e| format!("Failed to open folder: {e}"))?;
    Ok(format!("Opened {}", dir.display()))
}

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            get_suite_status,
            check_updates,
            check_manifest_url,
            get_config,
            save_config,
            list_component_releases,
            download_update,
            launch_component,
            uninstall_component,
            open_install_folder
        ])
        .run(tauri::generate_context!())
        .expect("error while running Combine Package Manager");
}
