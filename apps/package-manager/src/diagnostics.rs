//! One-click sanitized Flight-Recorder diagnostic bundle exporter.

use crate::manifest::{
    build_component_views, config_path, default_install_root, default_suite_manifest,
    installed_state_path, load_manifest_file, manifest_cache_path, run_powershell_hidden,
};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Configurable source directories for collecting diagnostic logs (overridable in tests).
#[derive(Debug, Clone)]
pub struct DiagnosticSources {
    pub combine_data_dir: PathBuf,
    pub flight_dumps_dir: PathBuf,
    pub telemetry_json: PathBuf,
    pub harvesta_logs_dir: PathBuf,
    pub combine_logs_dir: PathBuf,
    pub config_json: PathBuf,
    pub installed_json: PathBuf,
}

impl Default for DiagnosticSources {
    fn default() -> Self {
        let combine_data_dir = default_install_root();
        let appdata = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        Self {
            flight_dumps_dir: combine_data_dir.join("flight-dumps"),
            telemetry_json: combine_data_dir.join("console-telemetry.json"),
            harvesta_logs_dir: appdata.join("Harvesta").join("logs"),
            combine_logs_dir: combine_data_dir.join("logs"),
            config_json: config_path(),
            installed_json: installed_state_path(),
            combine_data_dir,
        }
    }
}

/// Summary returned after creating a sanitized diagnostic bundle archive.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DiagnosticBundleReport {
    pub output_zip: String,
    pub created_at_unix: u64,
    pub included_files: Vec<String>,
    pub skipped_sensitive_files: Vec<String>,
    pub redacted_entries: usize,
    pub size_bytes: u64,
}

#[derive(Serialize)]
struct BundleManifest {
    schema_version: u32,
    package_manager_version: &'static str,
    os: &'static str,
    arch: &'static str,
    created_at_unix: u64,
    included_files: Vec<String>,
    skipped_sensitive_files: Vec<String>,
    redacted_entries: usize,
    components_summary: Vec<String>,
}

fn replace_ci(input: &str, needle: &str, replacement: &str) -> (String, usize) {
    if needle.is_empty() {
        return (input.to_string(), 0);
    }
    let lower_in = input.to_ascii_lowercase();
    let lower_needle = needle.to_ascii_lowercase();
    let mut out = String::with_capacity(input.len());
    let mut idx = 0usize;
    let mut count = 0usize;
    while let Some(found) = lower_in[idx..].find(&lower_needle) {
        let start = idx + found;
        out.push_str(&input[idx..start]);
        out.push_str(replacement);
        idx = start + needle.len();
        count += 1;
    }
    out.push_str(&input[idx..]);
    (out, count)
}

fn redact_json_field_values(line: &str, sensitive_keys: &[&str], replacement: &str) -> (String, usize) {
    let mut current = line.to_string();
    let mut total = 0usize;
    for key in sensitive_keys {
        let pattern = format!("\"{key}\"");
        let mut search_from = 0usize;
        while let Some(pos) = current.to_ascii_lowercase()[search_from..].find(&pattern) {
            let key_end = search_from + pos + pattern.len();
            let rest = &current[key_end..];
            let Some(colon_rel) = rest.find(':') else {
                search_from = key_end;
                continue;
            };
            let after_colon = &rest[colon_rel + 1..];
            let ws_len = after_colon.len() - after_colon.trim_start().len();
            let val_start = key_end + colon_rel + 1 + ws_len;
            if current.as_bytes().get(val_start) == Some(&b'"') {
                let mut esc = false;
                let mut val_end = None;
                for (off, ch) in current[val_start + 1..].char_indices() {
                    if esc {
                        esc = false;
                        continue;
                    }
                    if ch == '\\' {
                        esc = true;
                        continue;
                    }
                    if ch == '"' {
                        val_end = Some(val_start + 1 + off);
                        break;
                    }
                }
                if let Some(end_quote) = val_end {
                    let inner = &current[val_start + 1..end_quote];
                    if inner != replacement && !inner.is_empty() {
                        current.replace_range(val_start + 1..end_quote, replacement);
                        total += 1;
                        search_from = val_start + 1 + replacement.len() + 1;
                        continue;
                    }
                }
            }
            search_from = val_start.min(current.len());
        }
    }
    (current, total)
}

fn redact_user_profile_paths(input: &str) -> (String, usize) {
    let mut out = String::with_capacity(input.len());
    let mut count = 0usize;
    let bytes = input.as_bytes();
    let mut i = 0usize;
    let prefixes = ["C:\\\\Users\\\\", "C:\\Users\\", "C:/Users/"];
    while i < bytes.len() {
        let rem = &input[i..];
        let matched_prefix = prefixes
            .iter()
            .find(|p| rem.len() >= p.len() && rem[..p.len()].eq_ignore_ascii_case(p))
            .map(|p| p.len());
        if let Some(plen) = matched_prefix {
            let after = &rem[plen..];
            let user_len = after
                .find(['\\', '/', '"', ' ', '\n', '\r', '\t'])
                .unwrap_or(after.len());
            if user_len > 0 && &after[..user_len] != "<USER>" {
                out.push_str(&rem[..plen]);
                out.push_str("<USER>");
                i += plen + user_len;
                count += 1;
                continue;
            }
        }
        let ch = rem.chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    (out, count)
}

/// Sanitize diagnostic logs/JSON by stripping PII, credentials, user paths, and audio filenames.
pub fn sanitize_diagnostic_text(input: &str, extra_tokens: &[&str]) -> (String, usize) {
    let (mut text, mut count) = redact_user_profile_paths(input);

    for env_key in ["USERPROFILE", "USERNAME", "COMPUTERNAME", "USER", "HOSTNAME"] {
        if let Some(val) = std::env::var_os(env_key) {
            let v = val.to_string_lossy();
            if v.len() >= 3 {
                let placeholder = if env_key.contains("COMPUTER") || env_key == "HOSTNAME" {
                    "<HOST>"
                } else if env_key == "USERPROFILE" {
                    "<USERPROFILE>"
                } else {
                    "<USER>"
                };
                let (next, c) = replace_ci(&text, &v, placeholder);
                text = next;
                count += c;
            }
        }
    }

    for tok in extra_tokens {
        if tok.len() >= 3 {
            let (next, c) = replace_ci(&text, tok, "<REDACTED>");
            text = next;
            count += c;
        }
    }

    let secret_keys = [
        "stream_key",
        "password",
        "passwd",
        "secret",
        "token",
        "api_key",
        "auth_token",
        "authorization",
        "cookie",
        "credential",
        "rtmp_url",
    ];
    let (next, c1) = redact_json_field_values(&text, &secret_keys, "<REDACTED_SECRET>");
    text = next;
    count += c1;

    let library_keys = [
        "track_path",
        "file_path",
        "audio_path",
        "deck_file",
        "track_title",
        "title",
        "artist",
        "album",
        "library_db",
        "crate_library",
    ];
    let (next, c2) = redact_json_field_values(&text, &library_keys, "<REDACTED_MEDIA>");
    text = next;
    count += c2;

    // Redact key=value secret patterns in plain-text logs.
    let mut sanitized_lines = Vec::new();
    for line in text.lines() {
        let lower = line.to_ascii_lowercase();
        let mut out_line = line.to_string();
        for pat in ["stream_key=", "password=", "token=", "secret=", "api_key="] {
            if let Some(pos) = lower.find(pat) {
                let start = pos + pat.len();
                let end = line[start..]
                    .find([' ', '\t', ',', ';', '"'])
                    .map(|off| start + off)
                    .unwrap_or(line.len());
                if end > start && &line[start..end] != "<REDACTED_SECRET>" {
                    out_line.replace_range(start..end, "<REDACTED_SECRET>");
                    count += 1;
                }
            }
        }
        sanitized_lines.push(out_line);
    }
    let mut joined = sanitized_lines.join("\n");
    if text.ends_with('\n') {
        joined.push('\n');
    }
    (joined, count)
}

fn is_sensitive_excluded_file(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".db")
        || lower.ends_with(".db-wal")
        || lower.ends_with(".db-shm")
        || lower.ends_with(".sqlite")
        || lower.ends_with(".key")
        || lower == "soulseek.json"
        || lower.ends_with(".wav")
        || lower.ends_with(".flac")
        || lower.ends_with(".mp3")
        || lower.ends_with(".aiff")
        || lower.ends_with(".m4a")
}

fn collect_newest_matching_files(dir: &Path, prefix: &str, exts: &[&str], limit: usize) -> Vec<PathBuf> {
    let Ok(rd) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<(std::time::SystemTime, PathBuf)> = rd
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            if !p.is_file() {
                return None;
            }
            let name = p.file_name()?.to_string_lossy().to_ascii_lowercase();
            if !prefix.is_empty() && !name.starts_with(prefix) {
                return None;
            }
            if !exts.is_empty() && !exts.iter().any(|ext| name.ends_with(ext)) {
                return None;
            }
            let mtime = e
                .metadata()
                .and_then(|m| m.modified())
                .unwrap_or(SystemTime::UNIX_EPOCH);
            Some((mtime, p))
        })
        .collect();
    files.sort_by(|a, b| b.0.cmp(&a.0));
    files.into_iter().take(limit).map(|(_, p)| p).collect()
}

/// Stage and zip a sanitized Flight-Recorder diagnostic bundle into `dest_zip`.
pub fn export_sanitized_diagnostic_bundle(
    dest_zip: &Path,
    sources: Option<DiagnosticSources>,
) -> Result<DiagnosticBundleReport, String> {
    let src = sources.unwrap_or_default();
    let now_unix = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    let stage_dir = std::env::temp_dir().join(format!(
        "combine-diag-stage-{}-{}",
        std::process::id(),
        now_unix
    ));
    let _ = fs::remove_dir_all(&stage_dir);
    fs::create_dir_all(&stage_dir)
        .map_err(|e| format!("Failed creating diagnostic staging dir: {e}"))?;

    let mut included_files = Vec::new();
    let mut skipped_sensitive_files = Vec::new();
    let mut redacted_entries = 0usize;

    let mut stage_sanitized = |rel_dst: &str, src_path: &Path| {
        let Some(name) = src_path.file_name().and_then(|n| n.to_str()) else {
            return;
        };
        if is_sensitive_excluded_file(name) {
            skipped_sensitive_files.push(rel_dst.to_string());
            return;
        }
        let Ok(raw) = fs::read_to_string(src_path) else {
            return;
        };
        let (clean, c) = sanitize_diagnostic_text(&raw, &[]);
        redacted_entries += c;
        let out_path = stage_dir.join(rel_dst);
        if let Some(parent) = out_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if fs::write(&out_path, clean).is_ok() {
            included_files.push(rel_dst.replace('\\', "/"));
        }
    };

    if src.telemetry_json.is_file() {
        stage_sanitized("telemetry/console-telemetry.json", &src.telemetry_json);
    }
    if src.config_json.is_file() {
        stage_sanitized("state/config.json", &src.config_json);
    }
    if src.installed_json.is_file() {
        stage_sanitized("state/installed.json", &src.installed_json);
    }

    for dump in collect_newest_matching_files(&src.flight_dumps_dir, "", &[".json"], 25) {
        if let Some(name) = dump.file_name().and_then(|n| n.to_str()) {
            stage_sanitized(&format!("flight-dumps/{name}"), &dump);
        }
    }
    for log in collect_newest_matching_files(&src.harvesta_logs_dir, "health-", &[".jsonl", ".log"], 10) {
        if let Some(name) = log.file_name().and_then(|n| n.to_str()) {
            stage_sanitized(&format!("decks-logs/{name}"), &log);
        }
    }
    for log in collect_newest_matching_files(&src.combine_logs_dir, "", &[".jsonl", ".log", ".txt"], 10) {
        if let Some(name) = log.file_name().and_then(|n| n.to_str()) {
            stage_sanitized(&format!("combine-logs/{name}"), &log);
        }
    }

    drop(stage_sanitized);

    // Explicitly check for sensitive files in combine_data_dir so they are recorded as skipped.
    if let Ok(rd) = fs::read_dir(&src.combine_data_dir) {
        for entry in rd.flatten() {
            let p = entry.path();
            if p.is_file() {
                if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                    if is_sensitive_excluded_file(name) {
                        skipped_sensitive_files.push(name.to_string());
                    }
                }
            }
        }
    }

    let views = if let Ok(m) = load_manifest_file(&manifest_cache_path()) {
        build_component_views(&m.components)
    } else {
        build_component_views(&default_suite_manifest())
    };
    let components_summary: Vec<String> = views
        .into_iter()
        .map(|v| {
            format!(
                "{}: installed={} available={} health={}",
                v.slug,
                v.installed_version.unwrap_or_else(|| "none".to_string()),
                v.available_version,
                v.health
            )
        })
        .collect();

    let manifest = BundleManifest {
        schema_version: 1,
        package_manager_version: env!("CARGO_PKG_VERSION"),
        os: std::env::consts::OS,
        arch: std::env::consts::ARCH,
        created_at_unix: now_unix,
        included_files: included_files.clone(),
        skipped_sensitive_files: skipped_sensitive_files.clone(),
        redacted_entries,
        components_summary,
    };
    let manifest_json = serde_json::to_string_pretty(&manifest)
        .map_err(|e| format!("Failed serializing bundle manifest: {e}"))?;
    fs::write(stage_dir.join("bundle-manifest.json"), manifest_json)
        .map_err(|e| format!("Failed writing bundle-manifest.json: {e}"))?;
    included_files.push("bundle-manifest.json".to_string());

    if let Some(parent) = dest_zip.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Failed creating output dir {}: {e}", parent.display()))?;
        }
    }
    let _ = fs::remove_file(dest_zip);

    let script = format!(
        "Compress-Archive -Path '{}' -DestinationPath '{}' -Force",
        stage_dir.join("*").to_string_lossy().replace('\'', "''"),
        dest_zip.to_string_lossy().replace('\'', "''")
    );
    let zip_res = run_powershell_hidden(&script);
    let _ = fs::remove_dir_all(&stage_dir);
    zip_res.map_err(|e| format!("Diagnostic bundle compression failed: {e}"))?;

    let size_bytes = fs::metadata(dest_zip).map(|m| m.len()).unwrap_or(0);
    Ok(DiagnosticBundleReport {
        output_zip: dest_zip.to_string_lossy().to_string(),
        created_at_unix: now_unix,
        included_files,
        skipped_sensitive_files,
        redacted_entries,
        size_bytes,
    })
}

/// Default output path for diagnostic bundles (`%USERPROFILE%\Downloads\Combine-Diagnostics-<ts>.zip`).
pub fn default_diagnostic_bundle_path() -> PathBuf {
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let home = std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let dl = home.join("Downloads");
    let dir = if dl.is_dir() { dl } else { home };
    dir.join(format!("Combine-Diagnostics-{ts}.zip"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_redacts_secrets_user_paths_and_media_fields() {
        let raw = r#"{
            "user_path": "C:\\Users\\alice\\Music\\SecretTrack.flac",
            "stream_key": "live_9999_super_secret_token",
            "track_title": "Unreleased Demo",
            "artist": "DJ Alice",
            "busy_ratio": 0.42
        }
        2026-12-19 password=hunter2 path=C:\Users\bob\Desktop\set.wav"#;

        let (clean, count) = sanitize_diagnostic_text(raw, &[]);
        assert!(count >= 5, "expected multiple redactions, got {count}");
        assert!(!clean.contains("alice"));
        assert!(!clean.contains("bob"));
        assert!(!clean.contains("live_9999_super_secret_token"));
        assert!(!clean.contains("Unreleased Demo"));
        assert!(!clean.contains("DJ Alice"));
        assert!(!clean.contains("hunter2"));
        assert!(clean.contains("<REDACTED_SECRET>"));
        assert!(clean.contains("<REDACTED_MEDIA>"));
        assert!(clean.contains("0.42"));
    }

    #[test]
    fn exports_sanitized_flight_recorder_zip_and_skips_sensitive_dbs() {
        let root = std::env::temp_dir().join(format!("combine_pm_diag_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);

        let data_dir = root.join("Combine");
        let dumps_dir = data_dir.join("flight-dumps");
        let h_logs = root.join("Harvesta").join("logs");
        let c_logs = data_dir.join("logs");
        fs::create_dir_all(&dumps_dir).unwrap();
        fs::create_dir_all(&h_logs).unwrap();
        fs::create_dir_all(&c_logs).unwrap();

        fs::write(
            dumps_dir.join("flight-dump-001.json"),
            r#"{"busy_ratio":0.95,"track_title":"Private Track","stream_key":"sk_live_123"}"#,
        )
        .unwrap();
        fs::write(
            h_logs.join("health-20261219-120000.jsonl"),
            "{\"path\":\"C:\\\\Users\\\\dj_jane\\\\Music\\\\track.mp3\",\"xruns\":0}\n",
        )
        .unwrap();
        fs::write(data_dir.join("soulseek.json"), r#"{"password":"leak"}"#).unwrap();
        fs::write(data_dir.join("library.db"), b"SQLite format 3").unwrap();

        let sources = DiagnosticSources {
            combine_data_dir: data_dir.clone(),
            flight_dumps_dir: dumps_dir,
            telemetry_json: data_dir.join("console-telemetry.json"),
            harvesta_logs_dir: h_logs,
            combine_logs_dir: c_logs,
            config_json: data_dir.join("config.json"),
            installed_json: data_dir.join("installed.json"),
        };

        let out_zip = root.join("diag-out.zip");
        let rep = export_sanitized_diagnostic_bundle(&out_zip, Some(sources)).unwrap();
        assert!(out_zip.is_file());
        assert!(rep.size_bytes > 0);
        assert!(rep
            .included_files
            .contains(&"flight-dumps/flight-dump-001.json".to_string()));
        assert!(rep
            .included_files
            .contains(&"decks-logs/health-20261219-120000.jsonl".to_string()));
        assert!(rep.included_files.contains(&"bundle-manifest.json".to_string()));
        assert!(rep.skipped_sensitive_files.contains(&"soulseek.json".to_string()));
        assert!(rep.skipped_sensitive_files.contains(&"library.db".to_string()));
        assert!(rep.redacted_entries >= 3);

        // Extract and verify zero leaked strings inside archive
        let inspect_dir = root.join("extracted");
        let script = format!(
            "Expand-Archive -LiteralPath '{}' -DestinationPath '{}' -Force",
            out_zip.to_string_lossy().replace('\'', "''"),
            inspect_dir.to_string_lossy().replace('\'', "''")
        );
        run_powershell_hidden(&script).unwrap();

        let dump_content =
            fs::read_to_string(inspect_dir.join("flight-dumps").join("flight-dump-001.json"))
                .unwrap();
        assert!(!dump_content.contains("sk_live_123"));
        assert!(!dump_content.contains("Private Track"));
        assert!(dump_content.contains("0.95"));

        assert!(!inspect_dir.join("soulseek.json").exists());
        assert!(!inspect_dir.join("library.db").exists());

        let _ = fs::remove_dir_all(&root);
    }
}
