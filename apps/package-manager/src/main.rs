#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use combine_package_manager::delta::{
    apply_delta_bundle_with_health_check, create_delta_bundle, create_file_delta,
    ensure_pre_update_backup, rollback_root_for, run_component_health_check, verify_delta_bundle,
    verify_live_install_or_rollback, DeltaPatchBundle, HealthCheckReport,
    HealthGuardedUpdateResult,
};
use combine_package_manager::diagnostics::{
    default_diagnostic_bundle_path, export_sanitized_diagnostic_bundle, DiagnosticBundleReport,
};
use combine_package_manager::manifest::{
    archive_for_rollback, build_component_views, build_component_views_from_manifest,
    component_exe_name, config_path, default_suite_manifest, download_release_asset,
    ensure_start_menu_shortcut, export_offline_bundle as write_offline_bundle,
    fetch_github_releases_manifest, fetch_manifest_url, forage_library_paths_file,
    forage_local_library_dir, forage_pack_dir, get_forage_pack_status_in,
    get_photon_runtime_status as probe_photon_runtime_status, get_stems_engine_status,
    import_forage_library_pack_in, import_offline_bundle as read_offline_bundle, install_dir_for,
    install_downloaded_asset, installed_state_path, is_component_process_running, keygen_ed25519,
    link_local_forage_library_in, list_component_releases as fetch_component_releases, load_config,
    load_forage_library_paths_in, load_installed_versions, load_manifest_file,
    manifest_cache_path, record_installed_version, remove_start_menu_shortcut,
    resolve_install_root, restore_rollback, save_config as write_config, save_manifest_file,
    sign_manifest_ed25519, stems_models_dir, sync_forage_library_pack_and_paths_in,
    sync_forage_library_paths_in, sync_stems_models, sync_windows_startup, verify_manifest_ed25519,
    ComponentView, ForageLibraryPackStatus, PackageManagerConfig, PhotonRuntimeStatus,
    ReleaseEntry, StemsStatus, DEFAULT_GITHUB_REPO, FORAGE_PACK_MANIFEST_URL,
    RELEASE_PUBLIC_KEY_ED25519, STEMS_MODEL_MANIFEST_URL,
};
use combine_package_manager::registry::{
    community_root_for, default_community_registry_path, import_local_community_file,
    install_community_item as install_registry_item, load_community_registry,
    uninstall_community_item as uninstall_registry_item, CommunityItem, RegistryItemKind,
};
use combine_package_manager::{ComponentId, SemVer, UpdateStatus};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Emitter, Manager};

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn active_installs() -> &'static Mutex<HashSet<String>> {
    static ACTIVE: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    ACTIVE.get_or_init(|| Mutex::new(HashSet::new()))
}

struct InstallLockGuard {
    slug: String,
}

impl InstallLockGuard {
    fn acquire(slug: &str) -> Result<Self, String> {
        let mut guard = active_installs()
            .lock()
            .map_err(|_| "Install lock poisoned".to_string())?;
        if !guard.insert(slug.to_string()) {
            return Err(format!(
                "An install or update for '{slug}' is already in progress."
            ));
        }
        Ok(Self {
            slug: slug.to_string(),
        })
    }
}

impl Drop for InstallLockGuard {
    fn drop(&mut self) {
        if let Ok(mut guard) = active_installs().lock() {
            guard.remove(&self.slug);
        }
    }
}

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

fn downloads_root() -> PathBuf {
    let cfg = load_config(&config_path());
    resolve_install_root(&cfg.install_dir).join("downloads")
}

fn user_downloads_bundle_path() -> PathBuf {
    let home = std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let dl = home.join("Downloads");
    if dl.is_dir() {
        dl.join("Combine-Offline-Bundle.zip")
    } else {
        home.join("Combine-Offline-Bundle.zip")
    }
}

/// When a user launches `combine-package-manager.exe` from Downloads, Desktop, or a legacy folder,
/// silently install it into `<install_dir>\bin\package-manager\combine-package-manager.exe`,
/// register Start Menu & optional Windows startup entries, and relaunch from its canonical home.
fn maybe_bootstrap_self_install() {
    if std::env::var_os("COMBINE_PM_NO_BOOTSTRAP").is_some() {
        return;
    }
    let Ok(current_exe) = std::env::current_exe() else {
        return;
    };
    let lower_cur = current_exe.to_string_lossy().replace('/', "\\").to_ascii_lowercase();
    // Do not relocate developer Cargo builds (`target\debug\` or `target\release\`).
    if lower_cur.contains("\\target\\debug\\") || lower_cur.contains("\\target\\release\\") {
        return;
    }

    let cfg = load_config(&config_path());
    let canonical_dir = install_dir_for("package-manager");
    let canonical_exe = canonical_dir.join("combine-package-manager.exe");
    let lower_canon = canonical_exe.to_string_lossy().replace('/', "\\").to_ascii_lowercase();

    if lower_cur == lower_canon {
        let _ = ensure_start_menu_shortcut(ComponentId::PackageManager, &canonical_exe);
        if cfg.start_with_windows {
            let _ = sync_windows_startup(true, &canonical_exe);
        }
        if let Some(ver) = SemVer::parse(env!("CARGO_PKG_VERSION")) {
            let _ = record_installed_version(&installed_state_path(), ComponentId::PackageManager, ver);
        }
        return;
    }

    if std::fs::create_dir_all(&canonical_dir).is_err() {
        return;
    }
    // Copy exe and adjacent WebView2Loader.dll (if present) into canonical `bin\package-manager`
    if std::fs::copy(&current_exe, &canonical_exe).is_ok() {
        if let Some(src_dir) = current_exe.parent() {
            let wv2 = src_dir.join("WebView2Loader.dll");
            if wv2.is_file() {
                let _ = std::fs::copy(&wv2, canonical_dir.join("WebView2Loader.dll"));
            }
        }
        let _ = ensure_start_menu_shortcut(ComponentId::PackageManager, &canonical_exe);
        if cfg.start_with_windows {
            let _ = sync_windows_startup(true, &canonical_exe);
        }
        if let Some(ver) = SemVer::parse(env!("CARGO_PKG_VERSION")) {
            let _ = record_installed_version(&installed_state_path(), ComponentId::PackageManager, ver);
        }

        let forwarded_args: Vec<String> = std::env::args().skip(1).collect();
        let mut cmd = Command::new(&canonical_exe);
        cmd.args(&forwarded_args)
            .current_dir(&canonical_dir)
            .env("COMBINE_PM_NO_BOOTSTRAP", "1");
        if cmd.spawn().is_ok() {
            std::process::exit(0);
        }
    }
}

#[tauri::command]
fn get_suite_status() -> Vec<ComponentView> {
    if let Ok(manifest) = load_manifest_file(&manifest_cache_path()) {
        return build_component_views_from_manifest(&manifest);
    }
    build_component_views(&default_suite_manifest())
}

#[tauri::command]
fn check_updates(repo: Option<String>) -> Result<Vec<ComponentView>, String> {
    let target = repo.unwrap_or_else(|| DEFAULT_GITHUB_REPO.to_string());
    let manifest = fetch_github_releases_manifest(&target)?;
    let _ = save_manifest_file(&manifest_cache_path(), &manifest);
    Ok(build_component_views_from_manifest(&manifest))
}

#[tauri::command]
fn check_manifest_url(url: String) -> Result<Vec<ComponentView>, String> {
    let manifest = fetch_manifest_url(&url)?;
    verify_manifest_ed25519(&manifest, &RELEASE_PUBLIC_KEY_ED25519)?;
    save_manifest_file(&manifest_cache_path(), &manifest)?;
    Ok(build_component_views_from_manifest(&manifest))
}

#[tauri::command]
fn get_config() -> PackageManagerConfig {
    load_config(&config_path())
}

#[tauri::command]
fn save_config(config: PackageManagerConfig) -> Result<PackageManagerConfig, String> {
    write_config(&config_path(), &config)?;
    let saved = load_config(&config_path());
    let pm_exe = install_dir_for("package-manager").join("combine-package-manager.exe");
    let exe_for_startup = if pm_exe.is_file() {
        pm_exe
    } else {
        std::env::current_exe().unwrap_or(pm_exe)
    };
    let _ = sync_windows_startup(saved.start_with_windows, &exe_for_startup);
    Ok(saved)
}

#[tauri::command]
fn list_component_releases(slug: String, repo: Option<String>) -> Result<Vec<ReleaseEntry>, String> {
    let target = repo.unwrap_or_else(|| DEFAULT_GITHUB_REPO.to_string());
    fetch_component_releases(&target, &slug)
}

#[tauri::command]
async fn download_update(
    app: tauri::AppHandle,
    slug: String,
    download_url: String,
    sha256: Option<String>,
    version: Option<String>,
) -> Result<String, String> {
    if load_config(&config_path()).gig_lock {
        return Err("Gig Lock is enabled — installs and updates are frozen.".to_string());
    }
    let _lock = InstallLockGuard::acquire(&slug)?;

    tauri::async_runtime::spawn_blocking(move || {
        if let Some(id) = ComponentId::from_slug(&slug) {
            if id != ComponentId::PackageManager && is_component_process_running(id) {
                return Err(format!(
                    "Please close {} first before updating or reinstalling it.",
                    id.display_name()
                ));
            }
        }

        let filename = download_url
            .rsplit('/')
            .next()
            .filter(|s| !s.is_empty())
            .unwrap_or("release.bin");
        let dest = downloads_root().join(&slug).join(filename);
        let bytes = download_release_asset(&download_url, &dest, sha256.as_deref().unwrap_or(""))?;

        if slug == "package-manager" {
            let ext = dest
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let canonical_dir = install_dir_for("package-manager");
            let _ = std::fs::create_dir_all(&canonical_dir);
            let canonical_exe = canonical_dir.join("combine-package-manager.exe");

            if let Some(ver) = version.as_deref().and_then(SemVer::parse) {
                let _ = record_installed_version(
                    &installed_state_path(),
                    ComponentId::PackageManager,
                    ver,
                );
            }

            if ext == "exe" {
                let relaunch_exe = if canonical_exe.is_file() {
                    canonical_exe
                } else {
                    std::env::current_exe().unwrap_or(canonical_exe)
                };
                let script_path = std::env::temp_dir().join("combine-pm-selfupdate.cmd");
                let script = format!(
                    "@echo off\r\ntimeout /t 2 /nobreak >nul\r\n\"{}\" /S\r\nstart \"\" \"{}\"\r\ndel \"%~f0\" >nul 2>&1\r\n",
                    dest.display(),
                    relaunch_exe.display()
                );
                std::fs::write(&script_path, script)
                    .map_err(|e| format!("Failed to write self-update script: {e}"))?;
                spawn_cmd_hidden(&["/C", &script_path.to_string_lossy()])
                    .map_err(|e| format!("Failed to launch self-updater: {e}"))?;
                app.exit(0);
                return Ok("Restarting Combine Package Manager…".to_string());
            }

            if ext == "zip" {
                let stage = std::env::temp_dir().join(format!("combine-pm-stage-{}", std::process::id()));
                install_downloaded_asset(&dest, &stage)?;
                let script_path = std::env::temp_dir().join("combine-pm-selfupdate.cmd");
                let script = format!(
                    "@echo off\r\nsetlocal\r\nset \"RETRIES=0\"\r\n:waitloop\r\ntimeout /t 1 /nobreak >nul\r\nxcopy /E /Y /I /Q \"{}\\*\" \"{}\" >nul 2>&1\r\nif errorlevel 1 (\r\n    set /a RETRIES+=1\r\n    if %RETRIES% LSS 15 goto waitloop\r\n)\r\nrmdir /S /Q \"{}\" >nul 2>&1\r\nstart \"\" \"{}\"\r\ndel \"%~f0\" >nul 2>&1\r\n",
                    stage.display(),
                    canonical_dir.display(),
                    stage.display(),
                    canonical_exe.display()
                );
                std::fs::write(&script_path, script)
                    .map_err(|e| format!("Failed to write self-update script: {e}"))?;
                spawn_cmd_hidden(&["/C", &script_path.to_string_lossy()])
                    .map_err(|e| format!("Failed to launch self-updater: {e}"))?;
                app.exit(0);
                return Ok("Restarting Combine Package Manager…".to_string());
            }
        }

        let comp_id = ComponentId::from_slug(&slug);
        let cfg_now = load_config(&config_path());
        let prev_ver_str = comp_id
            .and_then(|id| load_installed_versions(&installed_state_path()).get(&id).copied())
            .map(|v| v.to_string());
        let is_delta_asset = filename.to_ascii_lowercase().ends_with(".cdelta")
            || filename.to_ascii_lowercase().ends_with(".patch.json");

        let target_dir = install_dir_for(&slug);
        if is_delta_asset {
            let raw_patch = std::fs::read_to_string(&dest)
                .map_err(|e| format!("Failed reading delta patch {}: {e}", dest.display()))?;
            let bundle: DeltaPatchBundle = serde_json::from_str(&raw_patch)
                .map_err(|e| format!("Invalid delta patch JSON: {e}"))?;
            let rb_root = rollback_root_for(&cfg_now.install_dir);
            let res = apply_delta_bundle_with_health_check(
                &bundle,
                Some(&RELEASE_PUBLIC_KEY_ED25519),
                &target_dir,
                &rb_root,
                |dir| {
                    if let Some(id) = comp_id {
                        Ok(run_component_health_check(id, dir)?.summary)
                    } else {
                        Ok("delta verified".to_string())
                    }
                },
            )?;
            if let Some(id) = comp_id {
                record_installed_version(&installed_state_path(), id, bundle.to_version)?;
                if let Some(exe) = component_exe_name(id) {
                    let _ = ensure_start_menu_shortcut(id, &target_dir.join(exe));
                }
            }
            let disp = comp_id.map(|c| c.display_name()).unwrap_or(&slug);
            return Ok(format!(
                "Delta-updated {disp} to v{} ({})",
                res.new_version, res.health_check_summary
            ));
        }

        let _ = ensure_pre_update_backup(&slug, prev_ver_str.as_deref());

        install_downloaded_asset(&dest, &target_dir)?;

        if let Some(id) = comp_id {
            let target_ver = version
                .as_deref()
                .and_then(SemVer::parse)
                .unwrap_or(SemVer {
                    major: 0,
                    minor: 0,
                    patch: 0,
                });
            verify_live_install_or_rollback(id, prev_ver_str.as_deref(), target_ver)?;
            if let Some(ver) = version.as_deref().and_then(SemVer::parse) {
                record_installed_version(&installed_state_path(), id, ver)?;
            }
            if let Some(exe) = component_exe_name(id) {
                let _ = ensure_start_menu_shortcut(id, &target_dir.join(exe));
            }
        }

        let mb = (bytes as f64) / (1024.0 * 1024.0);
        let disp = comp_id.map(|c| c.display_name()).unwrap_or(&slug);
        Ok(format!(
            "Installed {disp} ({mb:.1} MB) to {}",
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
    let Some(id) = ComponentId::from_slug(&slug) else {
        return Err(format!("Unknown component '{slug}'"));
    };
    let Some(exe_name) = component_exe_name(id) else {
        return Err(format!("{} is not available as a standalone app yet.", id.display_name()));
    };

    let installed_candidate = install_dir_for(&slug).join(exe_name);
    let candidate = if installed_candidate.is_file() {
        installed_candidate
    } else {
        let sibling = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.join(exe_name)))
            .filter(|p| p.is_file());
        match sibling {
            Some(p) => p,
            None => {
                return Err(format!(
                    "{} is not installed yet — click Install first.",
                    id.display_name()
                ));
            }
        }
    };

    let mut cmd = Command::new(&candidate);
    if let Some(dir) = candidate.parent() {
        cmd.current_dir(dir);
    }
    cmd.spawn()
        .map_err(|e| format!("Failed to open {}: {e}", id.display_name()))?;
    Ok(format!("Opened {}", id.display_name()))
}

#[tauri::command]
fn uninstall_component(slug: String) -> Result<String, String> {
    if load_config(&config_path()).gig_lock {
        return Err("Gig Lock is enabled — uninstalls are frozen.".to_string());
    }
    if slug == "package-manager" {
        return Err("Combine Package Manager cannot uninstall itself while running.".to_string());
    }
    let comp_id = ComponentId::from_slug(&slug);
    if let Some(id) = comp_id {
        if is_component_process_running(id) {
            return Err(format!(
                "Please close {} first before uninstalling it.",
                id.display_name()
            ));
        }
    }

    let dir = install_dir_for(&slug);
    if dir.exists() {
        std::fs::remove_dir_all(&dir).map_err(|e| {
            format!("Could not remove {} (make sure the app is closed): {e}", dir.display())
        })?;
    }
    if let Some(id) = comp_id {
        remove_start_menu_shortcut(id);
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
    let disp = comp_id.map(|c| c.display_name()).unwrap_or(&slug);
    Ok(format!("Uninstalled {disp} (your music and settings were kept untouched)"))
}

#[tauri::command]
fn get_stems_status() -> StemsStatus {
    get_stems_engine_status()
}

#[tauri::command]
fn get_photon_runtime_status() -> PhotonRuntimeStatus {
    probe_photon_runtime_status()
}

#[tauri::command]
async fn get_forage_pack_status() -> Result<ForageLibraryPackStatus, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let managed = forage_pack_dir();
        let local = forage_local_library_dir();
        let paths_file = forage_library_paths_file();
        let status = get_forage_pack_status_in(&managed, &local, &paths_file);
        if status.managed_installed || status.local_linked {
            let existing = load_forage_library_paths_in(&paths_file);
            if !paths_file.is_file() || existing.active_sample_paths != status.active_paths {
                let _ = sync_forage_library_paths_in(&paths_file, &managed, &local);
                return get_forage_pack_status_in(&managed, &local, &paths_file);
            }
        }
        status
    })
    .await
    .map_err(|e| format!("Forage library probe failed: {e}"))
}

#[tauri::command]
async fn install_forage_library_pack(
    app: tauri::AppHandle,
    manifest_url: Option<String>,
) -> Result<String, String> {
    if load_config(&config_path()).gig_lock {
        return Err("Gig Lock is enabled — installs and updates are frozen.".to_string());
    }
    let _lock = InstallLockGuard::acquire("forage-library")?;
    let url = manifest_url
        .filter(|u| !u.trim().is_empty())
        .unwrap_or_else(|| FORAGE_PACK_MANIFEST_URL.to_string());

    tauri::async_runtime::spawn_blocking(move || {
        let managed = forage_pack_dir();
        let local = forage_local_library_dir();
        let paths_file = forage_library_paths_file();
        sync_forage_library_pack_and_paths_in(&url, &managed, &local, &paths_file, |prog| {
            let _ = app.emit("forage-pack-progress", prog);
        })
    })
    .await
    .map_err(|e| format!("Forage Sound Library install task failed: {e}"))?
}

#[tauri::command]
async fn import_forage_library_pack(source_path: String) -> Result<String, String> {
    if load_config(&config_path()).gig_lock {
        return Err("Gig Lock is enabled — library imports are frozen.".to_string());
    }
    let _lock = InstallLockGuard::acquire("forage-library")?;
    tauri::async_runtime::spawn_blocking(move || {
        let src = PathBuf::from(source_path.trim().trim_matches('"'));
        import_forage_library_pack_in(
            &src,
            &forage_pack_dir(),
            &forage_library_paths_file(),
            &forage_local_library_dir(),
        )
    })
    .await
    .map_err(|e| format!("Forage library import task failed: {e}"))?
}

#[tauri::command]
async fn link_local_forage_library(folder_path: Option<String>) -> Result<String, String> {
    if load_config(&config_path()).gig_lock {
        return Err("Gig Lock is enabled — library linking is frozen.".to_string());
    }
    let _lock = InstallLockGuard::acquire("forage-library")?;
    tauri::async_runtime::spawn_blocking(move || {
        let target = folder_path
            .as_deref()
            .map(|s| s.trim().trim_matches('"'))
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(forage_local_library_dir);
        link_local_forage_library_in(
            &target,
            &forage_library_paths_file(),
            &forage_pack_dir(),
            &forage_local_library_dir(),
        )
    })
    .await
    .map_err(|e| format!("Forage library link task failed: {e}"))?
}

#[tauri::command]
async fn pick_forage_pack_source(pick_folder: bool) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let picked = if pick_folder {
            rfd::FileDialog::new()
                .set_title("Select Local Sample Library Folder")
                .pick_folder()
        } else {
            rfd::FileDialog::new()
                .set_title("Select Forage Sound Pack (.zip)")
                .add_filter("Sound Pack Archive", &["zip"])
                .add_filter("All Files", &["*"])
                .pick_file()
        };
        Ok(picked.map(|p| p.to_string_lossy().to_string()))
    })
    .await
    .map_err(|e| format!("File picker failed: {e}"))?
}

#[tauri::command]
async fn install_stems_engine(app: tauri::AppHandle) -> Result<String, String> {
    if load_config(&config_path()).gig_lock {
        return Err("Gig Lock is enabled — installs and updates are frozen.".to_string());
    }
    let _lock = InstallLockGuard::acquire("stems-engine")?;

    tauri::async_runtime::spawn_blocking(move || {
        let dir = stems_models_dir();
        sync_stems_models(STEMS_MODEL_MANIFEST_URL, &dir, |prog| {
            let _ = app.emit("stems-install-progress", prog);
        })
    })
    .await
    .map_err(|e| format!("Stems Engine install task failed: {e}"))?
}

#[tauri::command]
fn open_install_folder(slug: String) -> Result<String, String> {
    let target = if slug == "root" {
        let cfg = load_config(&config_path());
        let root_bin = resolve_install_root(&cfg.install_dir).join("bin");
        let _ = std::fs::create_dir_all(&root_bin);
        root_bin
    } else if slug == "stems-engine" {
        let dir = stems_models_dir();
        let _ = std::fs::create_dir_all(&dir);
        dir
    } else if slug == "photon-models" {
        let st = probe_photon_runtime_status();
        let dir = PathBuf::from(&st.models_dir);
        if dir.is_dir() {
            dir
        } else {
            return Err(format!(
                "Photon models folder not found ({})",
                st.models_dir
            ));
        }
    } else if slug == "forage-library" {
        let st = get_forage_pack_status_in(
            &forage_pack_dir(),
            &forage_local_library_dir(),
            &forage_library_paths_file(),
        );
        if st.managed_installed {
            let dir = PathBuf::from(&st.pack_dir);
            let _ = std::fs::create_dir_all(&dir);
            dir
        } else if st.local_linked && Path::new(&st.local_library_dir).is_dir() {
            PathBuf::from(&st.local_library_dir)
        } else {
            let dir = forage_pack_dir();
            let _ = std::fs::create_dir_all(&dir);
            dir
        }
    } else {
        let dir = install_dir_for(&slug);
        if dir.is_dir() {
            dir
        } else if slug == "package-manager" {
            std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(Path::to_path_buf))
                .unwrap_or(dir)
        } else {
            return Err(format!(
                "'{}' is not installed yet — install it first to view its folder.",
                slug
            ));
        }
    };

    Command::new("explorer")
        .arg(&target)
        .spawn()
        .map_err(|e| format!("Failed to open Explorer: {e}"))?;
    Ok(format!("Opened {}", target.display()))
}

#[tauri::command]
fn rollback_component(slug: String) -> Result<String, String> {
    if load_config(&config_path()).gig_lock {
        return Err("Gig Lock is enabled — rollbacks are frozen.".to_string());
    }
    let prev = restore_rollback(&slug)?;
    let disp = ComponentId::from_slug(&slug)
        .map(|c| c.display_name())
        .unwrap_or(&slug);
    Ok(format!("Rolled back {disp} to v{prev}"))
}

#[tauri::command]
fn export_offline_bundle(dest_zip: Option<String>) -> Result<String, String> {
    let path = dest_zip
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(user_downloads_bundle_path);
    write_offline_bundle(&path)
}

#[tauri::command]
fn import_offline_bundle(src_zip: Option<String>) -> Result<String, String> {
    if load_config(&config_path()).gig_lock {
        return Err("Gig Lock is enabled — offline bundle import is frozen.".to_string());
    }
    let path = src_zip
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(user_downloads_bundle_path);
    read_offline_bundle(&path)
}

#[tauri::command]
fn run_health_check(slug: String) -> Result<HealthCheckReport, String> {
    let id = ComponentId::from_slug(&slug)
        .ok_or_else(|| format!("Unknown component '{slug}'"))?;
    let dir = install_dir_for(&slug);
    run_component_health_check(id, &dir)
}

#[tauri::command]
fn apply_delta_patch(slug: String, patch_path: String) -> Result<HealthGuardedUpdateResult, String> {
    if load_config(&config_path()).gig_lock {
        return Err("Gig Lock is enabled — delta updates are frozen.".to_string());
    }
    let id = ComponentId::from_slug(&slug)
        .ok_or_else(|| format!("Unknown component '{slug}'"))?;
    if id != ComponentId::PackageManager && is_component_process_running(id) {
        return Err(format!(
            "Please close {} before applying a delta patch.",
            id.display_name()
        ));
    }
    let raw = std::fs::read_to_string(patch_path.trim())
        .map_err(|e| format!("Failed reading delta patch: {e}"))?;
    let bundle: DeltaPatchBundle =
        serde_json::from_str(&raw).map_err(|e| format!("Invalid delta patch JSON: {e}"))?;
    if bundle.component != id {
        return Err(format!(
            "Delta patch is for '{}', expected '{slug}'",
            bundle.component.slug()
        ));
    }
    let cfg = load_config(&config_path());
    let target_dir = install_dir_for(&slug);
    let rb_root = rollback_root_for(&cfg.install_dir);
    let res = apply_delta_bundle_with_health_check(
        &bundle,
        None,
        &target_dir,
        &rb_root,
        |dir| Ok(run_component_health_check(id, dir)?.summary),
    )?;
    record_installed_version(&installed_state_path(), id, bundle.to_version)?;
    Ok(res)
}

#[tauri::command]
fn export_diagnostic_bundle(dest_zip: Option<String>) -> Result<DiagnosticBundleReport, String> {
    let dest = dest_zip
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(default_diagnostic_bundle_path);
    export_sanitized_diagnostic_bundle(&dest, None)
}

#[tauri::command]
fn list_community_registry() -> Vec<CommunityItem> {
    let cfg = load_config(&config_path());
    let root = resolve_install_root(&cfg.install_dir);
    load_community_registry(&default_community_registry_path(), &root)
}

#[tauri::command]
fn install_community_item(
    id: String,
    require_signed: Option<bool>,
) -> Result<CommunityItem, String> {
    if load_config(&config_path()).gig_lock {
        return Err("Gig Lock is enabled — community installs are frozen.".to_string());
    }
    let cfg = load_config(&config_path());
    let root = resolve_install_root(&cfg.install_dir);
    install_registry_item(
        &id,
        &default_community_registry_path(),
        &root,
        None,
        require_signed.unwrap_or(false),
    )
}

#[tauri::command]
fn uninstall_community_item(id: String) -> Result<String, String> {
    if load_config(&config_path()).gig_lock {
        return Err("Gig Lock is enabled — community removals are frozen.".to_string());
    }
    let cfg = load_config(&config_path());
    let root = resolve_install_root(&cfg.install_dir);
    uninstall_registry_item(&id, &default_community_registry_path(), &root)
}

#[tauri::command]
fn import_local_community_item(
    src_path: String,
    kind: RegistryItemKind,
    target_app: String,
    name: Option<String>,
) -> Result<CommunityItem, String> {
    if load_config(&config_path()).gig_lock {
        return Err("Gig Lock is enabled — community imports are frozen.".to_string());
    }
    let cfg = load_config(&config_path());
    let root = resolve_install_root(&cfg.install_dir);
    import_local_community_file(
        Path::new(src_path.trim()),
        kind,
        &target_app,
        name.as_deref(),
        &default_community_registry_path(),
        &root,
    )
}

#[tauri::command]
async fn pick_community_file() -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let file = rfd::FileDialog::new()
            .set_title("Select Preset, Controller Map, or Theme")
            .add_filter("Combine Community Files", &["json", "tsi", "xml", "css"])
            .add_filter("All Files", &["*"])
            .pick_file();
        Ok(file.map(|p| p.to_string_lossy().to_string()))
    })
    .await
    .map_err(|e| format!("File picker failed: {e}"))?
}

#[tauri::command]
fn open_community_folder() -> Result<String, String> {
    let cfg = load_config(&config_path());
    let dir = community_root_for(&resolve_install_root(&cfg.install_dir));
    let _ = std::fs::create_dir_all(&dir);
    Command::new("explorer")
        .arg(&dir)
        .spawn()
        .map_err(|e| format!("Failed to open Explorer: {e}"))?;
    Ok(format!("Opened {}", dir.display()))
}

fn try_handle_cli() -> Option<i32> {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--build-info") {
        println!(
            "app=combine-package-manager version={}",
            env!("CARGO_PKG_VERSION")
        );
        return Some(0);
    }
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
        let pkcs8_hex = if Path::new(key_arg).exists() {
            std::fs::read_to_string(key_arg).unwrap_or_default()
        } else if !key_arg.is_empty() {
            std::env::var(key_arg).unwrap_or_else(|_| key_arg.to_string())
        } else {
            eprintln!("Missing --key <key_path_or_env>");
            return Some(1);
        };
        let mut manifest = match load_manifest_file(Path::new(manifest_path)) {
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
        if let Err(e) = save_manifest_file(Path::new(manifest_path), &manifest) {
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
        let manifest = match load_manifest_file(Path::new(manifest_path)) {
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
            let pk_str = if Path::new(pk_hex).exists() {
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
    if let Some(pos) = args.iter().position(|a| a == "--export-manifest") {
        let Some(out_path) = args.get(pos + 1) else {
            eprintln!("Usage: --export-manifest <out.json>");
            return Some(1);
        };
        match fetch_github_releases_manifest(DEFAULT_GITHUB_REPO) {
            Ok(mut m) => {
                m.generated_at = Some(format!(
                    "{}",
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_secs())
                        .unwrap_or(0)
                ));
                if let Err(e) = save_manifest_file(Path::new(out_path), &m) {
                    eprintln!("{e}");
                    return Some(1);
                }
                println!("Exported manifest to {out_path}");
                return Some(0);
            }
            Err(e) => {
                eprintln!("Export manifest failed: {e}");
                return Some(1);
            }
        }
    }
    if let Some(pos) = args.iter().position(|a| a == "--export-diagnostics") {
        let dest = args
            .get(pos + 1)
            .filter(|a| !a.starts_with('-'))
            .map(PathBuf::from)
            .unwrap_or_else(default_diagnostic_bundle_path);
        match export_sanitized_diagnostic_bundle(&dest, None) {
            Ok(rep) => {
                println!(
                    "Exported sanitized diagnostics ({} files, {} redactions) to {}",
                    rep.included_files.len(),
                    rep.redacted_entries,
                    rep.output_zip
                );
                return Some(0);
            }
            Err(e) => {
                eprintln!("Diagnostics export failed: {e}");
                return Some(1);
            }
        }
    }
    if let Some(pos) = args.iter().position(|a| a == "--verify-delta") {
        let Some(patch_path) = args.get(pos + 1) else {
            eprintln!("Usage: --verify-delta <patch.cdelta> [--strict]");
            return Some(1);
        };
        let strict = args.iter().any(|a| a == "--strict");
        let raw = match std::fs::read_to_string(patch_path) {
            Ok(r) => r,
            Err(e) => {
                eprintln!("Failed reading {patch_path}: {e}");
                return Some(1);
            }
        };
        let bundle: DeltaPatchBundle = match serde_json::from_str(&raw) {
            Ok(b) => b,
            Err(e) => {
                eprintln!("Invalid delta bundle JSON: {e}");
                return Some(1);
            }
        };
        let pk = if strict {
            Some(RELEASE_PUBLIC_KEY_ED25519.as_slice())
        } else {
            None
        };
        match verify_delta_bundle(&bundle, pk) {
            Ok(()) => {
                println!(
                    "Verified delta {} v{} -> v{} ({} files)",
                    bundle.component.slug(),
                    bundle.from_version,
                    bundle.to_version,
                    bundle.files.len()
                );
                return Some(0);
            }
            Err(e) => {
                eprintln!("Delta verification failed: {e}");
                return Some(1);
            }
        }
    }
    if let Some(pos) = args.iter().position(|a| a == "--create-delta") {
        let (Some(slug), Some(from_s), Some(to_s), Some(base_f), Some(target_f), Some(out_f)) = (
            args.get(pos + 1),
            args.get(pos + 2),
            args.get(pos + 3),
            args.get(pos + 4),
            args.get(pos + 5),
            args.get(pos + 6),
        ) else {
            eprintln!("Usage: --create-delta <slug> <from_ver> <to_ver> <base_file> <target_file> <out.cdelta> [--key <key>]");
            return Some(1);
        };
        let (Some(id), Some(from_v), Some(to_v)) = (
            ComponentId::from_slug(slug),
            SemVer::parse(from_s),
            SemVer::parse(to_s),
        ) else {
            eprintln!("Invalid slug or semver in --create-delta");
            return Some(1);
        };
        let base_bytes = std::fs::read(base_f).unwrap_or_default();
        let target_bytes = std::fs::read(target_f).unwrap_or_default();
        let rel_name = Path::new(target_f)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("binary.bin");
        let key_hex = args
            .iter()
            .position(|a| a == "--key")
            .and_then(|i| args.get(i + 1))
            .and_then(|k| {
                if Path::new(k).exists() {
                    std::fs::read_to_string(k).ok()
                } else {
                    std::env::var(k).ok().or_else(|| Some(k.clone()))
                }
            });
        let patch = match create_file_delta(rel_name, &base_bytes, &target_bytes) {
            Ok(p) => p,
            Err(e) => {
                eprintln!("{e}");
                return Some(1);
            }
        };
        let bundle = match create_delta_bundle(id, from_v, to_v, vec![patch], key_hex.as_deref()) {
            Ok(b) => b,
            Err(e) => {
                eprintln!("{e}");
                return Some(1);
            }
        };
        if let Err(e) = std::fs::write(
            out_f,
            serde_json::to_string_pretty(&bundle).unwrap_or_default(),
        ) {
            eprintln!("Failed writing {out_f}: {e}");
            return Some(1);
        }
        println!("Created delta bundle {out_f}");
        return Some(0);
    }
    None
}

/// Runs a silent background version scan and, if `auto_update` is enabled (and `gig_lock` is off),
/// silently downloads, archives rollback, installs, records, and verifies any available updates
/// for non-running apps without any popups or console windows.
fn run_background_scan_and_auto_update(app: Option<&tauri::AppHandle>) -> Result<Vec<String>, String> {
    let manifest = fetch_github_releases_manifest(DEFAULT_GITHUB_REPO)?;
    let _ = save_manifest_file(&manifest_cache_path(), &manifest);

    let cfg = load_config(&config_path());
    let initial_views = build_component_views_from_manifest(&manifest);

    if !cfg.auto_update || cfg.gig_lock {
        if let Some(handle) = app {
            update_tray_tooltip(handle, &initial_views);
            let _ = handle.emit("suite-updated", Vec::<String>::new());
        }
        return Ok(Vec::new());
    }

    let dl_root = downloads_root();
    let mut updated = Vec::new();

    for view in initial_views {
        if view.status != UpdateStatus::UpdateAvailable {
            continue;
        }
        // Never self-replace the tray app unexpectedly in the background or touch a running DJ app
        if view.id == ComponentId::PackageManager || is_component_process_running(view.id) {
            continue;
        }
        let Some(avail_ver) = SemVer::parse(&view.available_version) else {
            continue;
        };
        let slug = view.id.slug();
        let Ok(_guard) = InstallLockGuard::acquire(slug) else {
            continue;
        };
        let filename = view
            .download_url
            .rsplit('/')
            .next()
            .filter(|s| !s.is_empty())
            .unwrap_or("release.bin");
        let dest = dl_root.join(slug).join(filename);
        if download_release_asset(&view.download_url, &dest, &view.sha256).is_err() {
            continue;
        }
        if let Some(prev_ver) = view.installed_version.as_deref() {
            let _ = archive_for_rollback(slug, prev_ver);
        }
        let target_dir = install_dir_for(slug);
        if install_downloaded_asset(&dest, &target_dir).is_err() {
            continue;
        }
        if verify_live_install_or_rollback(view.id, view.installed_version.as_deref(), avail_ver)
            .is_err()
        {
            continue;
        }
        if record_installed_version(&installed_state_path(), view.id, avail_ver).is_err() {
            continue;
        }
        if let Some(exe) = component_exe_name(view.id) {
            let _ = ensure_start_menu_shortcut(view.id, &target_dir.join(exe));
        }
        let verified = build_component_views_from_manifest(&manifest)
            .into_iter()
            .find(|v| v.id == view.id)
            .and_then(|v| v.installed_version)
            .and_then(|s| SemVer::parse(&s))
            == Some(avail_ver);
        if verified {
            updated.push(format!("{} v{avail_ver}", view.id.display_name()));
        }
    }

    if let Some(handle) = app {
        let post_views = build_component_views_from_manifest(&manifest);
        update_tray_tooltip(handle, &post_views);
        let _ = handle.emit("suite-updated", &updated);
    }
    Ok(updated)
}

fn update_tray_tooltip(app: &tauri::AppHandle, views: &[ComponentView]) {
    let pending = views
        .iter()
        .filter(|v| v.status == UpdateStatus::UpdateAvailable)
        .count();
    let tip = if pending == 0 {
        "Combine Package Manager — All apps up to date".to_string()
    } else if pending == 1 {
        "Combine Package Manager — 1 update available".to_string()
    } else {
        format!("Combine Package Manager — {pending} updates available")
    };
    if let Some(tray) = app.tray_by_id("main-tray") {
        let _ = tray.set_tooltip(Some(&tip));
    }
}

fn show_main_window(app: &tauri::AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
    }
}

fn parse_webview2_pv_from_reg_output(stdout: &str) -> Option<String> {
    for line in stdout.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("pv") {
            let parts: Vec<&str> = rest.split_whitespace().collect();
            if parts.len() >= 2 {
                let ver = parts.last().copied().unwrap_or("").trim();
                if !ver.is_empty() && ver != "0.0.0.0" {
                    return Some(ver.to_string());
                }
            }
        }
    }
    None
}

fn has_webview2_runtime() -> bool {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            if dir.join("msedgewebview2.exe").is_file() {
                return true;
            }
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let keys = [
            r"HKLM\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}",
            r"HKLM\SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}",
            r"HKCU\Software\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}",
        ];
        for key in keys {
            if let Ok(out) = Command::new("reg")
                .args(["query", key, "/v", "pv"])
                .creation_flags(CREATE_NO_WINDOW)
                .output()
            {
                if out.status.success() {
                    let stdout = String::from_utf8_lossy(&out.stdout);
                    if parse_webview2_pv_from_reg_output(&stdout).is_some() {
                        return true;
                    }
                }
            }
        }
        false
    }
    #[cfg(not(windows))]
    {
        true
    }
}

fn webview2_guidance_message(detail: Option<&str>) -> String {
    let mut msg = String::from(
        "Combine Package Manager requires Microsoft Edge WebView2 Runtime to display its desktop UI.\n\n\
        Please install the Microsoft Edge WebView2 Evergreen Runtime from:\n\
        https://developer.microsoft.com/en-us/microsoft-edge/webview2/\n\n\
        Then relaunch Combine Package Manager. (CLI tools like --verify-manifest and --export-diagnostics still work without WebView2.)",
    );
    if let Some(err) = detail.map(str::trim).filter(|s| !s.is_empty()) {
        msg.push_str(&format!("\n\nDetails: {err}"));
    }
    msg
}

fn show_startup_error_dialog(title: &str, msg: &str) {
    eprintln!("{msg}");
    let _ = rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        .set_title(title)
        .set_description(msg)
        .set_buttons(rfd::MessageButtons::Ok)
        .show();
}

fn main() {
    if let Some(code) = try_handle_cli() {
        std::process::exit(code);
    }
    maybe_bootstrap_self_install();

    if !has_webview2_runtime() {
        let msg = webview2_guidance_message(Some(
            "Microsoft Edge WebView2 Runtime registry key was not detected on this system.",
        ));
        show_startup_error_dialog("Combine Package Manager — WebView2 Required", &msg);
        std::process::exit(1);
    }

    let start_minimized = std::env::args().any(|a| a == "--minimized" || a == "--tray");

    let run_res = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            // If a second instance was launched interactively (not `--minimized`), bring window forward
            if !args.iter().any(|a| a == "--minimized" || a == "--tray") {
                show_main_window(app);
            }
        }))
        .setup(move |app| {
            if let Some(win) = app.get_webview_window("main") {
                let _ = win.set_background_color(Some(tauri::window::Color(0x12, 0x12, 0x14, 0xFF)));
                if !start_minimized {
                    let _ = win.show();
                    let _ = win.set_focus();
                }
            }

            let show_item = MenuItem::with_id(app, "show", "Open Combine Package Manager", true, None::<&str>)?;
            let scan_item = MenuItem::with_id(app, "scan", "Check for Updates Now", true, None::<&str>)?;
            let folder_item = MenuItem::with_id(app, "folder", "Open Apps Install Folder", true, None::<&str>)?;
            let sep1 = PredefinedMenuItem::separator(app)?;
            let github_item = MenuItem::with_id(app, "github", "Combine on GitHub", true, None::<&str>)?;
            let sep2 = PredefinedMenuItem::separator(app)?;
            let quit_item = MenuItem::with_id(app, "quit", "Quit Combine Package Manager", true, None::<&str>)?;
            let menu = Menu::with_items(
                app,
                &[&show_item, &scan_item, &folder_item, &sep1, &github_item, &sep2, &quit_item],
            )?;

            let mut tray_builder = TrayIconBuilder::with_id("main-tray")
                .menu(&menu)
                .tooltip("Combine Package Manager")
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" => show_main_window(app),
                    "scan" => {
                        let handle = app.clone();
                        std::thread::spawn(move || {
                            let _ = run_background_scan_and_auto_update(Some(&handle));
                        });
                    }
                    "folder" => {
                        let _ = open_install_folder("root".to_string());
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
                        show_main_window(tray.app_handle());
                    }
                });
            if let Some(icon) = app.default_window_icon().cloned() {
                tray_builder = tray_builder.icon(icon);
            }
            tray_builder.build(app)?;

            // Periodic background version scan & silent auto-update (every 6 hours after initial check)
            let bg_handle = app.handle().clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(12));
                loop {
                    let _ = run_background_scan_and_auto_update(Some(&bg_handle));
                    std::thread::sleep(Duration::from_secs(6 * 60 * 60));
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
            open_install_folder,
            get_stems_status,
            get_photon_runtime_status,
            install_stems_engine,
            get_forage_pack_status,
            install_forage_library_pack,
            import_forage_library_pack,
            link_local_forage_library,
            pick_forage_pack_source,
            run_health_check,
            apply_delta_patch,
            export_diagnostic_bundle,
            list_community_registry,
            install_community_item,
            uninstall_community_item,
            import_local_community_item,
            pick_community_file,
            open_community_folder
        ])
        .run(tauri::generate_context!());

    if let Err(err) = run_res {
        let msg = webview2_guidance_message(Some(&err.to_string()));
        show_startup_error_dialog("Combine Package Manager — Startup Error", &msg);
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn webview2_registry_output_parser_and_guidance_work() {
        let valid = "\r\nHKEY_LOCAL_MACHINE\\SOFTWARE\\WOW6432Node\\Microsoft\\EdgeUpdate\\Clients\\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}\r\n    pv    REG_SZ    159.0.4402.72\r\n";
        assert_eq!(
            parse_webview2_pv_from_reg_output(valid).as_deref(),
            Some("159.0.4402.72")
        );
        let zero = "    pv    REG_SZ    0.0.0.0\r\n";
        assert_eq!(parse_webview2_pv_from_reg_output(zero), None);
        assert_eq!(parse_webview2_pv_from_reg_output(""), None);

        let guidance = webview2_guidance_message(Some("WebView2 missing"));
        assert!(guidance.contains("WebView2"));
        assert!(guidance.contains("https://developer.microsoft.com/en-us/microsoft-edge/webview2/"));
        assert!(guidance.contains("WebView2 missing"));
    }
}
