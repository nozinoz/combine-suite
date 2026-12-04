#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use combine_package_manager::manifest::{
    build_component_views, default_suite_manifest, download_release_asset, fetch_github_releases,
    ComponentView, DEFAULT_GITHUB_REPO,
};
use std::path::PathBuf;
use std::process::Command;

#[tauri::command]
fn get_suite_status() -> Vec<ComponentView> {
    let manifest = default_suite_manifest();
    build_component_views(&manifest)
}

#[tauri::command]
fn check_updates(repo: Option<String>) -> Result<Vec<ComponentView>, String> {
    let target = repo.unwrap_or_else(|| DEFAULT_GITHUB_REPO.to_string());
    let releases = fetch_github_releases(&target)?;
    Ok(build_component_views(&releases))
}

#[tauri::command]
fn download_update(slug: String, download_url: String, sha256: Option<String>) -> Result<String, String> {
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
    Ok(format!("Downloaded {bytes} bytes to {}", dest.display()))
}

#[tauri::command]
fn launch_component(slug: String) -> Result<String, String> {
    let exe_name = match slug.as_str() {
        "decks" => "decks.exe",
        "crate" => "crate.exe",
        "package-manager" => "combine-package-manager.exe",
        other => return Err(format!("No executable mapped for component '{other}'")),
    };
    let current_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()));
    let candidate = current_dir
        .map(|d| d.join(exe_name))
        .filter(|p| p.exists())
        .unwrap_or_else(|| PathBuf::from(exe_name));

    Command::new(&candidate)
        .spawn()
        .map_err(|e| format!("Failed to launch {}: {e}", candidate.display()))?;
    Ok(format!("Launched {}", candidate.display()))
}

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            get_suite_status,
            check_updates,
            download_update,
            launch_component
        ])
        .run(tauri::generate_context!())
        .expect("error while running Combine Package Manager");
}
