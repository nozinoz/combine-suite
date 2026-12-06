#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use combine_package_manager::manifest::{
    build_component_views, compute_manifest_signature, config_path, default_suite_manifest,
    download_release_asset, export_offline_bundle as write_offline_bundle, fetch_github_releases,
    fetch_manifest_url, import_offline_bundle as read_offline_bundle, install_dir_for,
    install_downloaded_asset, installed_state_path, keygen_ed25519,
    list_component_releases as fetch_component_releases, load_config, load_manifest_file,
    manifest_cache_path, record_installed_version, restore_rollback, save_config as write_config,
    save_manifest_file, sign_manifest_ed25519, verify_manifest_ed25519, ComponentView,
    PackageManagerConfig, ReleaseEntry, SuiteManifest, DEFAULT_GITHUB_REPO,
    RELEASE_PUBLIC_KEY_ED25519,
};
use combine_package_manager::{ComponentId, SemVer, UpdateStatus};
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Emitter, Manager};

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn spawn_cmd_hidden(args: &[&str]) -> std::io::Result<std::process::Child> {
    let mut cmd = Command::new("cmd");
    cmd.args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd.spawn()
}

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
        signature_ed25519: None,
        components: releases.clone(),
    };
    manifest.signature = compute_manifest_signature(&manifest).ok();
    let _ = save_manifest_file(&manifest_cache_path(), &manifest);
    Ok(build_component_views(&releases))
}

#[tauri::command]
fn check_manifest_url(url: String) -> Result<Vec<ComponentView>, String> {
    let manifest = fetch_manifest_url(&url)?;
    verify_manifest_ed25519(&manifest, &RELEASE_PUBLIC_KEY_ED25519)?;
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
        if slug == "package-manager" {
            let ext = dest.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
            let current_exe = std::env::current_exe()
                .map_err(|e| format!("Could not locate current executable: {e}"))?;
            if ext == "exe" {
                let script_path = std::env::temp_dir().join("combine-pm-selfupdate.cmd");
                let script = format!(
                    "@echo off\r\ntimeout /t 2 /nobreak >nul\r\n\"{}\" /S\r\nstart \"\" \"{}\"\r\ndel \"%~f0\" >nul 2>&1\r\n",
                    dest.display(),
                    current_exe.display()
                );
                std::fs::write(&script_path, script)
                    .map_err(|e| format!("Failed to write self-update script: {e}"))?;
                spawn_cmd_hidden(&["/C", &script_path.to_string_lossy()])
                    .map_err(|e| format!("Failed to launch self-updater: {e}"))?;
                std::process::exit(0);
            }
            if ext == "zip" {
                let stage = std::env::temp_dir().join(format!("combine-pm-stage-{}", std::process::id()));
                install_downloaded_asset(&dest, &stage)?;
                let target_dir = current_exe
                    .parent()
                    .ok_or_else(|| "Could not determine install directory".to_string())?;
                let script_path = std::env::temp_dir().join("combine-pm-selfupdate.cmd");
                let script = format!(
                    "@echo off\r\ntimeout /t 2 /nobreak >nul\r\nxcopy /E /Y /I /Q \"{}\\*\" \"{}\" >nul\r\nrmdir /S /Q \"{}\" >nul 2>&1\r\nstart \"\" \"{}\"\r\ndel \"%~f0\" >nul 2>&1\r\n",
                    stage.display(),
                    target_dir.display(),
                    stage.display(),
                    current_exe.display()
                );
                std::fs::write(&script_path, script)
                    .map_err(|e| format!("Failed to write self-update script: {e}"))?;
                spawn_cmd_hidden(&["/C", &script_path.to_string_lossy()])
                    .map_err(|e| format!("Failed to launch self-updater: {e}"))?;
                std::process::exit(0);
            }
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
    if slug == "package-manager" {
        return Ok("Combine Package Manager is already running".to_string());
    }
    let exe_name = match slug.as_str() {
        "decks" => "decks.exe",
        "crate" => "crate.exe",
        "console" => "console.exe",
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

#[tauri::command]
fn rollback_component(slug: String) -> Result<String, String> {
    if load_config(&config_path()).gig_lock {
        return Err("Gig Lock is enabled — rollbacks are frozen".to_string());
    }
    let prev = restore_rollback(&slug)?;
    Ok(format!("Rolled back {slug} to v{prev}"))
}

#[tauri::command]
fn export_offline_bundle(dest_zip: String) -> Result<String, String> {
    write_offline_bundle(std::path::Path::new(&dest_zip))
}

#[tauri::command]
fn import_offline_bundle(src_zip: String) -> Result<String, String> {
    if load_config(&config_path()).gig_lock {
        return Err("Gig Lock is enabled — offline bundle import is frozen".to_string());
    }
    read_offline_bundle(std::path::Path::new(&src_zip))
}

fn try_handle_cli() -> Option<i32> {
    let args: Vec<String> = std::env::args().collect();
    if let Some(pos) = args.iter().position(|a| a == "--keygen") {
        let prefix = args.get(pos + 1).map(String::as_str).unwrap_or("combine-release");
        match keygen_ed25519() {
            Ok((pkcs8_hex, pub_hex)) => {
                if let Err(e) = std::fs::write(format!("{prefix}.key"), &pkcs8_hex) {
                    eprintln!("Failed writing {prefix}.key: {e}");
                    return Some(1);
                }
                if let Err(e) = std::fs::write(format!("{prefix}.pub"), &pub_hex) {
                    eprintln!("Failed writing {prefix}.pub: {e}");
                    return Some(1);
                }
                println!("Generated {prefix}.key and {prefix}.pub (pubkey={pub_hex})");
                return Some(0);
            }
            Err(e) => {
                eprintln!("{e}");
                return Some(1);
            }
        }
    }
    if let Some(pos) = args.iter().position(|a| a == "--sign-manifest") {
        let Some(manifest_path) = args.get(pos + 1) else {
            eprintln!("Usage: --sign-manifest <manifest.json> --key <key_path_or_env>");
            return Some(1);
        };
        let key_arg = args
            .iter()
            .position(|a| a == "--key")
            .and_then(|i| args.get(i + 1))
            .map(String::as_str)
            .unwrap_or("");
        let pkcs8_hex = if std::path::Path::new(key_arg).exists() {
            std::fs::read_to_string(key_arg).unwrap_or_default()
        } else if !key_arg.is_empty() {
            std::env::var(key_arg).unwrap_or_else(|_| key_arg.to_string())
        } else {
            eprintln!("Missing --key <key_path_or_env>");
            return Some(1);
        };
        let mut manifest = match load_manifest_file(std::path::Path::new(manifest_path)) {
            Ok(m) => m,
            Err(e) => {
                eprintln!("{e}");
                return Some(1);
            }
        };
        if let Err(e) = sign_manifest_ed25519(&mut manifest, &pkcs8_hex) {
            eprintln!("{e}");
            return Some(1);
        }
        if let Err(e) = save_manifest_file(std::path::Path::new(manifest_path), &manifest) {
            eprintln!("{e}");
            return Some(1);
        }
        println!("Signed {manifest_path}");
        return Some(0);
    }
    if let Some(pos) = args.iter().position(|a| a == "--verify-manifest") {
        let Some(manifest_path) = args.get(pos + 1) else {
            eprintln!("Usage: --verify-manifest <manifest.json> [--pubkey <hex>]");
            return Some(1);
        };
        let manifest = match load_manifest_file(std::path::Path::new(manifest_path)) {
            Ok(m) => m,
            Err(e) => {
                eprintln!("{e}");
                return Some(1);
            }
        };
        let pub_bytes: Vec<u8> = if let Some(pk_hex) = args
            .iter()
            .position(|a| a == "--pubkey")
            .and_then(|i| args.get(i + 1))
        {
            let pk_str = if std::path::Path::new(pk_hex).exists() {
                std::fs::read_to_string(pk_hex).unwrap_or_default()
            } else {
                pk_hex.clone()
            };
            (0..pk_str.trim().len())
                .step_by(2)
                .filter_map(|i| u8::from_str_radix(pk_str.trim().get(i..i + 2)?, 16).ok())
                .collect()
        } else {
            RELEASE_PUBLIC_KEY_ED25519.to_vec()
        };
        match verify_manifest_ed25519(&manifest, &pub_bytes) {
            Ok(()) => {
                println!("Verified {manifest_path}");
                return Some(0);
            }
            Err(e) => {
                eprintln!("Verification failed: {e}");
                return Some(1);
            }
        }
    }
    None
}

/// Runs a background version scan and, if `auto_update` is enabled (and `gig_lock` is off),
/// silently downloads, installs, records, and verifies any available app updates.
fn run_background_scan_and_auto_update(app: Option<&tauri::AppHandle>) -> Result<Vec<String>, String> {
    let releases = fetch_github_releases(DEFAULT_GITHUB_REPO)?;
    let mut manifest = SuiteManifest {
        schema_version: 1,
        generated_at: None,
        signature: None,
        signature_ed25519: None,
        components: releases.clone(),
    };
    manifest.signature = compute_manifest_signature(&manifest).ok();
    let _ = save_manifest_file(&manifest_cache_path(), &manifest);

    let cfg = load_config(&config_path());
    if !cfg.auto_update || cfg.gig_lock {
        return Ok(Vec::new());
    }

    let views = build_component_views(&releases);
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let mut updated = Vec::new();

    for view in views {
        if view.status != UpdateStatus::UpdateAvailable {
            continue;
        }
        // Skip self-replacing the running tray process in the background
        if view.id == ComponentId::PackageManager {
            continue;
        }
        let Some(avail_ver) = SemVer::parse(&view.available_version) else {
            continue;
        };
        let slug = view.id.slug();
        let filename = view
            .download_url
            .rsplit('/')
            .next()
            .filter(|s| !s.is_empty())
            .unwrap_or("release.bin");
        let dest = base.join("Combine").join("downloads").join(slug).join(filename);
        if download_release_asset(&view.download_url, &dest, &view.sha256).is_err() {
            continue;
        }
        let target_dir = install_dir_for(slug);
        if install_downloaded_asset(&dest, &target_dir).is_err() {
            continue;
        }
        if record_installed_version(&installed_state_path(), view.id, avail_ver).is_err() {
            continue;
        }
        // Verify the newly installed version is reflected in the suite state
        let verified = build_component_views(&releases)
            .into_iter()
            .find(|v| v.id == view.id)
            .and_then(|v| v.installed_version)
            .and_then(|s| SemVer::parse(&s))
            == Some(avail_ver);
        if verified {
            updated.push(format!("{slug} v{avail_ver}"));
        }
    }
    if let Some(handle) = app {
        let _ = handle.emit("suite-updated", &updated);
    }
    Ok(updated)
}

fn main() {
    if let Some(code) = try_handle_cli() {
        std::process::exit(code);
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(win) = app.get_webview_window("main") {
                let _ = win.unminimize();
                let _ = win.show();
                let _ = win.set_focus();
            }
        }))
        .setup(|app| {
            let show_item = MenuItem::with_id(app, "show", "Show Combine Package Manager", true, None::<&str>)?;
            let scan_item = MenuItem::with_id(app, "scan", "Check for Updates", true, None::<&str>)?;
            let sep1 = PredefinedMenuItem::separator(app)?;
            let github_item = MenuItem::with_id(app, "github", "Combine on GitHub", true, None::<&str>)?;
            let sep2 = PredefinedMenuItem::separator(app)?;
            let quit_item = MenuItem::with_id(app, "quit", "Quit Combine Package Manager", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show_item, &scan_item, &sep1, &github_item, &sep2, &quit_item])?;

            let mut tray_builder = TrayIconBuilder::with_id("main-tray")
                .menu(&menu)
                .tooltip("Combine Package Manager")
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" => {
                        if let Some(win) = app.get_webview_window("main") {
                            let _ = win.unminimize();
                            let _ = win.show();
                            let _ = win.set_focus();
                        }
                    }
                    "scan" => {
                        let handle = app.clone();
                        std::thread::spawn(move || {
                            let _ = run_background_scan_and_auto_update(Some(&handle));
                        });
                    }
                    "github" => {
                        let _ = spawn_cmd_hidden(&["/c", "start", "https://github.com/nozinoz/combine-suite"]);
                    }
                    "quit" => {
                        app.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        if let Some(win) = tray.app_handle().get_webview_window("main") {
                            let _ = win.unminimize();
                            let _ = win.show();
                            let _ = win.set_focus();
                        }
                    }
                });
            if let Some(icon) = app.default_window_icon().cloned() {
                tray_builder = tray_builder.icon(icon);
            }
            tray_builder.build(app)?;

            // Periodic 24-hour background version scan & silent auto-update
            let bg_handle = app.handle().clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(10));
                loop {
                    let _ = run_background_scan_and_auto_update(Some(&bg_handle));
                    std::thread::sleep(Duration::from_secs(24 * 60 * 60));
                }
            });
            Ok(())
        })
        .on_window_event(|window, event| match event {
            tauri::WindowEvent::CloseRequested { api, .. } => {
                let _ = window.hide();
                api.prevent_close();
            }
            tauri::WindowEvent::Resized(_) => {
                if window.is_minimized().unwrap_or(false) {
                    let _ = window.hide();
                }
            }
            _ => {}
        })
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
            rollback_component,
            export_offline_bundle,
            import_offline_bundle,
            open_install_folder
        ])
        .run(tauri::generate_context!())
        .expect("error while running Combine Package Manager");
}
