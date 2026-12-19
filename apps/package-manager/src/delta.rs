//! Binary delta-patch verification and automatic pre-update backup / health-check rollback.

use crate::manifest::{
    archive_for_rollback, component_exe_name, install_dir_for, installed_state_path,
    latest_rollback_version, record_installed_version, resolve_install_root, restore_rollback,
    RELEASE_PUBLIC_KEY_ED25519,
};
use crate::{ComponentId, SemVer};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Chunk size used when generating deterministic binary delta patches.
const DELTA_CHUNK_SIZE: usize = 512;

/// A single reconstruction operation inside a binary delta patch.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum DeltaOp {
    Copy { offset: u64, len: u64 },
    Insert { data_hex: String },
}

/// Verified delta patch specification for one file inside a component install directory.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DeltaFilePatch {
    pub relative_path: String,
    pub base_sha256: String,
    pub target_sha256: String,
    pub target_size: u64,
    pub ops: Vec<DeltaOp>,
}

/// Signed multi-file binary delta patch bundle for upgrading a single component.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DeltaPatchBundle {
    pub schema_version: u32,
    pub component: ComponentId,
    pub from_version: SemVer,
    pub to_version: SemVer,
    #[serde(default)]
    pub created_at: String,
    pub files: Vec<DeltaFilePatch>,
    pub payload_sha256: String,
    #[serde(default)]
    pub signature_ed25519: Option<String>,
}

#[derive(Serialize)]
struct DeltaCanonicalPayload<'a> {
    schema_version: u32,
    component: ComponentId,
    from_version: SemVer,
    to_version: SemVer,
    files: &'a [DeltaFilePatch],
}

/// Result of an update guarded by pre-update backup and post-swap health verification.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HealthGuardedUpdateResult {
    pub component: String,
    pub previous_version: Option<String>,
    pub new_version: String,
    pub backup_snapshot: Option<String>,
    pub health_check_summary: String,
}

/// Outcome of probing an installed component binary after update.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HealthCheckReport {
    pub component: String,
    pub exe_path: String,
    pub healthy: bool,
    pub probe_mode: String,
    pub summary: String,
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

fn encode_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn decode_hex(hex: &str) -> Result<Vec<u8>, String> {
    let clean = hex.trim();
    if clean.len() % 2 != 0 {
        return Err("Odd hex length in delta payload".to_string());
    }
    (0..clean.len())
        .step_by(2)
        .map(|i| {
            u8::from_str_radix(&clean[i..i + 2], 16)
                .map_err(|_| "Invalid hex byte in delta payload".to_string())
        })
        .collect()
}

/// Validate that a relative file path inside a delta bundle cannot escape the component root.
pub fn is_safe_delta_rel_path(rel: &str) -> bool {
    let norm = rel.replace('\\', "/");
    !norm.is_empty()
        && !norm.starts_with('/')
        && !norm.contains(':')
        && norm
            .split('/')
            .all(|seg| !seg.is_empty() && seg != "." && seg != "..")
}

/// Generate a deterministic copy/insert delta patch transforming `base` into `target`.
pub fn create_file_delta(
    relative_path: &str,
    base: &[u8],
    target: &[u8],
) -> Result<DeltaFilePatch, String> {
    if !is_safe_delta_rel_path(relative_path) {
        return Err(format!("Unsafe delta relative path: '{relative_path}'"));
    }

    let mut chunk_index: HashMap<Vec<u8>, u64> = HashMap::new();
    if base.len() >= DELTA_CHUNK_SIZE {
        for off in (0..=base.len() - DELTA_CHUNK_SIZE).step_by(DELTA_CHUNK_SIZE) {
            chunk_index
                .entry(base[off..off + DELTA_CHUNK_SIZE].to_vec())
                .or_insert(off as u64);
        }
    }

    let mut ops: Vec<DeltaOp> = Vec::new();
    let mut pending_insert: Vec<u8> = Vec::new();
    let mut pos = 0usize;

    while pos < target.len() {
        if pos + DELTA_CHUNK_SIZE <= target.len() {
            let window = &target[pos..pos + DELTA_CHUNK_SIZE];
            if let Some(&base_off) = chunk_index.get(window) {
                if !pending_insert.is_empty() {
                    ops.push(DeltaOp::Insert {
                        data_hex: encode_hex(&pending_insert),
                    });
                    pending_insert.clear();
                }
                // Extend contiguous copy match as far as possible.
                let mut match_len = DELTA_CHUNK_SIZE;
                while pos + match_len < target.len()
                    && (base_off as usize) + match_len < base.len()
                    && target[pos + match_len] == base[(base_off as usize) + match_len]
                {
                    match_len += 1;
                }
                if let Some(DeltaOp::Copy { offset, len }) = ops.last_mut() {
                    if *offset + *len == base_off {
                        *len += match_len as u64;
                        pos += match_len;
                        continue;
                    }
                }
                ops.push(DeltaOp::Copy {
                    offset: base_off,
                    len: match_len as u64,
                });
                pos += match_len;
                continue;
            }
        }
        pending_insert.push(target[pos]);
        pos += 1;
    }

    if !pending_insert.is_empty() {
        ops.push(DeltaOp::Insert {
            data_hex: encode_hex(&pending_insert),
        });
    }

    Ok(DeltaFilePatch {
        relative_path: relative_path.replace('\\', "/"),
        base_sha256: sha256_hex(base),
        target_sha256: sha256_hex(target),
        target_size: target.len() as u64,
        ops,
    })
}

fn canonical_bundle_payload(
    schema_version: u32,
    component: ComponentId,
    from_version: SemVer,
    to_version: SemVer,
    files: &[DeltaFilePatch],
) -> Result<Vec<u8>, String> {
    let payload = DeltaCanonicalPayload {
        schema_version,
        component,
        from_version,
        to_version,
        files,
    };
    serde_json::to_vec(&payload).map_err(|e| format!("Failed serializing delta payload: {e}"))
}

/// Build (and optionally Ed25519-sign) a multi-file `DeltaPatchBundle`.
pub fn create_delta_bundle(
    component: ComponentId,
    from_version: SemVer,
    to_version: SemVer,
    files: Vec<DeltaFilePatch>,
    pkcs8_hex: Option<&str>,
) -> Result<DeltaPatchBundle, String> {
    if files.is_empty() {
        return Err("Delta bundle must contain at least one file patch".to_string());
    }
    for f in &files {
        if !is_safe_delta_rel_path(&f.relative_path) {
            return Err(format!("Unsafe delta file path: '{}'", f.relative_path));
        }
    }
    let schema_version = 1;
    let payload = canonical_bundle_payload(schema_version, component, from_version, to_version, &files)?;
    let payload_sha256 = sha256_hex(&payload);

    let signature_ed25519 = if let Some(key_hex) = pkcs8_hex.map(str::trim).filter(|s| !s.is_empty()) {
        use ring::signature::Ed25519KeyPair;
        let key_bytes = decode_hex(key_hex)?;
        let kp = Ed25519KeyPair::from_pkcs8(&key_bytes)
            .map_err(|_| "Invalid Ed25519 PKCS8 key for delta signing".to_string())?;
        Some(encode_hex(kp.sign(&payload).as_ref()))
    } else {
        None
    };

    Ok(DeltaPatchBundle {
        schema_version,
        component,
        from_version,
        to_version,
        created_at: String::new(),
        files,
        payload_sha256,
        signature_ed25519,
    })
}

/// Verify delta bundle integrity, safe paths, payload SHA-256, and optional/required Ed25519 signature.
pub fn verify_delta_bundle(
    bundle: &DeltaPatchBundle,
    required_pubkey: Option<&[u8]>,
) -> Result<(), String> {
    if bundle.schema_version != 1 {
        return Err(format!(
            "Unsupported delta schema_version {}",
            bundle.schema_version
        ));
    }
    if bundle.files.is_empty() {
        return Err("Delta bundle contains zero files".to_string());
    }
    for f in &bundle.files {
        if !is_safe_delta_rel_path(&f.relative_path) {
            return Err(format!("Unsafe delta path rejected: '{}'", f.relative_path));
        }
    }

    let payload = canonical_bundle_payload(
        bundle.schema_version,
        bundle.component,
        bundle.from_version,
        bundle.to_version,
        &bundle.files,
    )?;
    let actual_sha = sha256_hex(&payload);
    if !actual_sha.eq_ignore_ascii_case(bundle.payload_sha256.trim()) {
        return Err(format!(
            "Delta payload SHA-256 mismatch: expected {}, got {actual_sha}",
            bundle.payload_sha256
        ));
    }

    if let Some(pubkey) = required_pubkey {
        let sig_hex = bundle
            .signature_ed25519
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| "Delta bundle missing mandatory signature_ed25519".to_string())?;
        let sig_bytes = decode_hex(sig_hex)?;
        let pk = ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, pubkey);
        pk.verify(&payload, &sig_bytes)
            .map_err(|_| "Ed25519 delta signature verification failed".to_string())?;
    } else if let Some(sig_hex) = bundle
        .signature_ed25519
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let sig_bytes = decode_hex(sig_hex)?;
        let pk = ring::signature::UnparsedPublicKey::new(
            &ring::signature::ED25519,
            &RELEASE_PUBLIC_KEY_ED25519,
        );
        pk.verify(&payload, &sig_bytes)
            .map_err(|_| "Ed25519 delta signature verification failed".to_string())?;
    }

    Ok(())
}

/// Verify base SHA-256, apply copy/insert operations bounds-checked, and verify target size + SHA-256.
pub fn verify_and_apply_file_delta(
    base_bytes: &[u8],
    patch: &DeltaFilePatch,
) -> Result<Vec<u8>, String> {
    if !is_safe_delta_rel_path(&patch.relative_path) {
        return Err(format!("Unsafe delta file path: '{}'", patch.relative_path));
    }
    let actual_base_sha = sha256_hex(base_bytes);
    if !actual_base_sha.eq_ignore_ascii_case(patch.base_sha256.trim()) {
        return Err(format!(
            "Delta base SHA-256 mismatch for {}: expected {}, got {actual_base_sha}",
            patch.relative_path, patch.base_sha256
        ));
    }

    let mut out = Vec::with_capacity(patch.target_size.min(64 * 1024 * 1024) as usize);
    for op in &patch.ops {
        match op {
            DeltaOp::Copy { offset, len } => {
                let start = usize::try_from(*offset)
                    .map_err(|_| "Delta copy offset overflow".to_string())?;
                let count =
                    usize::try_from(*len).map_err(|_| "Delta copy length overflow".to_string())?;
                let end = start
                    .checked_add(count)
                    .ok_or_else(|| "Delta copy range overflow".to_string())?;
                let slice = base_bytes.get(start..end).ok_or_else(|| {
                    format!(
                        "Delta copy out of bounds ({start}..{end} > {} bytes) for {}",
                        base_bytes.len(),
                        patch.relative_path
                    )
                })?;
                out.extend_from_slice(slice);
            }
            DeltaOp::Insert { data_hex } => {
                let bytes = decode_hex(data_hex)?;
                out.extend_from_slice(&bytes);
            }
        }
        if (out.len() as u64) > patch.target_size {
            return Err(format!(
                "Delta output exceeded expected target_size ({}) for {}",
                patch.target_size, patch.relative_path
            ));
        }
    }

    if (out.len() as u64) != patch.target_size {
        return Err(format!(
            "Delta target size mismatch for {}: expected {}, got {}",
            patch.relative_path,
            patch.target_size,
            out.len()
        ));
    }

    let actual_target_sha = sha256_hex(&out);
    if !actual_target_sha.eq_ignore_ascii_case(patch.target_sha256.trim()) {
        return Err(format!(
            "Delta reconstructed SHA-256 mismatch for {}: expected {}, got {actual_target_sha}",
            patch.relative_path, patch.target_sha256
        ));
    }

    Ok(out)
}

/// Copy all files from `src` to `dst` recursively (used for staging delta updates and backups).
fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|e| format!("Failed creating {}: {e}", dst.display()))?;
    let entries = fs::read_dir(src)
        .map_err(|e| format!("Failed reading {}: {e}", src.display()))?;
    for entry in entries.flatten() {
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if from.is_dir() {
            copy_dir_recursive(&from, &to)?;
        } else if from.is_file() {
            fs::copy(&from, &to).map_err(|e| {
                format!("Failed copying {} -> {}: {e}", from.display(), to.display())
            })?;
        }
    }
    Ok(())
}

/// Snapshot `target_dir` into `<rollback_root>/<slug>/<version>/`.
pub fn create_pre_update_backup(
    target_dir: &Path,
    rollback_root: &Path,
    slug: &str,
    prev_version: &str,
) -> Result<Option<String>, String> {
    if !target_dir.exists() {
        return Ok(None);
    }
    let snap_dir = rollback_root.join(slug).join(prev_version);
    if snap_dir.exists() {
        let _ = fs::remove_dir_all(&snap_dir);
    }
    copy_dir_recursive(target_dir, &snap_dir)?;
    Ok(Some(prev_version.to_string()))
}

/// Restore a backup snapshot directory back into `target_dir`.
fn restore_dir_from_backup(backup_dir: &Path, target_dir: &Path) -> Result<(), String> {
    if target_dir.exists() {
        fs::remove_dir_all(target_dir)
            .map_err(|e| format!("Failed clearing failed update at {}: {e}", target_dir.display()))?;
    }
    if let Some(parent) = target_dir.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Failed creating parent dir: {e}"))?;
    }
    fs::rename(backup_dir, target_dir)
        .or_else(|_| copy_dir_recursive(backup_dir, target_dir))
        .map_err(|e| format!("Automatic rollback failed: {e}"))
}

/// Run a non-destructive health check on an installed component directory.
///
/// Safety rule: for `ComponentId::Decks`, strictly uses `--build-info` and NEVER `--help` or `-h`.
pub fn run_component_health_check(
    id: ComponentId,
    target_dir: &Path,
) -> Result<HealthCheckReport, String> {
    let exe_name = component_exe_name(id)
        .ok_or_else(|| format!("No executable defined for {}", id.slug()))?;
    let exe_path = target_dir.join(exe_name);
    if !exe_path.is_file() {
        return Err(format!(
            "Health check failed: missing executable {}",
            exe_path.display()
        ));
    }
    let meta = fs::metadata(&exe_path)
        .map_err(|e| format!("Health check failed reading {}: {e}", exe_path.display()))?;
    if meta.len() == 0 {
        return Err(format!(
            "Health check failed: empty executable {}",
            exe_path.display()
        ));
    }

    let head = fs::read(&exe_path)
        .map(|b| b.into_iter().take(2).collect::<Vec<u8>>())
        .unwrap_or_default();
    let is_pe = head == b"MZ";

    // Only spawn real Windows PE binaries if requested; DECKS strictly uses --build-info.
    if is_pe && id == ComponentId::Decks {
        let mut cmd = Command::new(&exe_path);
        cmd.arg("--build-info");
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = cmd
            .spawn()
            .map_err(|e| format!("Health check failed spawning {}: {e}", exe_path.display()))?;
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            match child.try_wait() {
                Ok(Some(status)) if status.success() => {
                    return Ok(HealthCheckReport {
                        component: id.slug().to_string(),
                        exe_path: exe_path.to_string_lossy().to_string(),
                        healthy: true,
                        probe_mode: "decks --build-info".to_string(),
                        summary: format!("{exe_name} verified ({} bytes, --build-info ok)", meta.len()),
                    });
                }
                Ok(Some(status)) => {
                    return Err(format!(
                        "Health check failed: {exe_name} --build-info exited with {status}"
                    ));
                }
                Ok(None) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(25));
                }
                Ok(None) => {
                    let _ = child.kill();
                    return Err(format!(
                        "Health check timed out probing {exe_name} --build-info"
                    ));
                }
                Err(e) => {
                    return Err(format!("Health check wait error for {exe_name}: {e}"));
                }
            }
        }
    }

    let probe_mode = if is_pe {
        "pe-header+size"
    } else {
        "artifact-presence+size"
    };
    Ok(HealthCheckReport {
        component: id.slug().to_string(),
        exe_path: exe_path.to_string_lossy().to_string(),
        healthy: true,
        probe_mode: probe_mode.to_string(),
        summary: format!("{exe_name} present and valid ({} bytes)", meta.len()),
    })
}

/// Apply a verified `DeltaPatchBundle` to `target_dir` with automatic pre-update backup
/// and automatic health-check rollback on any failure.
pub fn apply_delta_bundle_with_health_check<F>(
    bundle: &DeltaPatchBundle,
    required_pubkey: Option<&[u8]>,
    target_dir: &Path,
    rollback_root: &Path,
    health_check: F,
) -> Result<HealthGuardedUpdateResult, String>
where
    F: FnOnce(&Path) -> Result<String, String>,
{
    verify_delta_bundle(bundle, required_pubkey)?;

    if !target_dir.is_dir() {
        return Err(format!(
            "Cannot apply delta patch: target install dir {} does not exist",
            target_dir.display()
        ));
    }

    let slug = bundle.component.slug();
    let prev_ver = bundle.from_version.to_string();
    let backup_snapshot = create_pre_update_backup(target_dir, rollback_root, slug, &prev_ver)?;

    let stage_dir = target_dir.with_extension("delta_staging");
    let swap_backup = target_dir.with_extension("delta_backup");
    let _ = fs::remove_dir_all(&stage_dir);
    let _ = fs::remove_dir_all(&swap_backup);

    // Seed staging directory with current installed files, then patch each delta entry.
    if let Err(e) = copy_dir_recursive(target_dir, &stage_dir) {
        let _ = fs::remove_dir_all(&stage_dir);
        return Err(e);
    }

    for patch in &bundle.files {
        let rel_path = Path::new(&patch.relative_path);
        let src_file = target_dir.join(rel_path);
        let base_bytes = fs::read(&src_file).map_err(|e| {
            let _ = fs::remove_dir_all(&stage_dir);
            format!(
                "Missing base file {} for delta patch: {e}",
                src_file.display()
            )
        })?;
        let patched_bytes = match verify_and_apply_file_delta(&base_bytes, patch) {
            Ok(bytes) => bytes,
            Err(e) => {
                let _ = fs::remove_dir_all(&stage_dir);
                return Err(e);
            }
        };
        let dst_file = stage_dir.join(rel_path);
        if let Some(parent) = dst_file.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Err(e) = fs::write(&dst_file, &patched_bytes) {
            let _ = fs::remove_dir_all(&stage_dir);
            return Err(format!("Failed writing patched {}: {e}", dst_file.display()));
        }
    }

    // Swap live target -> swap_backup, stage -> target.
    fs::rename(target_dir, &swap_backup).map_err(|e| {
        let _ = fs::remove_dir_all(&stage_dir);
        format!("Failed backing up live dir before delta swap: {e}")
    })?;
    if let Err(e) = fs::rename(&stage_dir, target_dir) {
        let _ = restore_dir_from_backup(&swap_backup, target_dir);
        let _ = fs::remove_dir_all(&stage_dir);
        return Err(format!("Failed swapping delta stage (restored backup): {e}"));
    }

    // Run post-update health check; automatically roll back if it fails.
    match health_check(target_dir) {
        Ok(summary) => {
            let _ = fs::remove_dir_all(&swap_backup);
            Ok(HealthGuardedUpdateResult {
                component: slug.to_string(),
                previous_version: Some(prev_ver),
                new_version: bundle.to_version.to_string(),
                backup_snapshot,
                health_check_summary: summary,
            })
        }
        Err(hc_err) => {
            let rb_res = restore_dir_from_backup(&swap_backup, target_dir);
            match rb_res {
                Ok(()) => Err(format!(
                    "Post-update health check failed ({hc_err}); automatically rolled back to v{prev_ver}"
                )),
                Err(rb_err) => Err(format!(
                    "Post-update health check failed ({hc_err}) AND rollback error ({rb_err})"
                )),
            }
        }
    }
}

/// Run a post-install health check for `slug` using the default live install paths,
/// automatically restoring the prior rollback snapshot if health verification fails.
pub fn verify_live_install_or_rollback(
    id: ComponentId,
    prev_version: Option<&str>,
    new_version: SemVer,
) -> Result<HealthCheckReport, String> {
    let target_dir = install_dir_for(id.slug());
    match run_component_health_check(id, &target_dir) {
        Ok(report) => Ok(report),
        Err(err) => {
            if prev_version.is_some() && latest_rollback_version(id.slug()).is_some() {
                if let Ok(restored) = restore_rollback(id.slug()) {
                    if let Some(prev_sem) = SemVer::parse(&restored) {
                        let _ = record_installed_version(&installed_state_path(), id, prev_sem);
                    }
                    return Err(format!(
                        "{err}; automatically rolled back {} to v{restored}",
                        id.display_name()
                    ));
                }
            }
            let _ = new_version;
            Err(err)
        }
    }
}

/// Ensure a pre-update backup snapshot exists under `<install_root>/.rollback/<slug>/<prev>/`
/// for any existing installation before an update proceeds.
pub fn ensure_pre_update_backup(slug: &str, prev_version: Option<&str>) -> Result<Option<String>, String> {
    let target = install_dir_for(slug);
    if !target.exists() {
        return Ok(None);
    }
    let ver = prev_version.unwrap_or("0.0.0");
    archive_for_rollback(slug, ver)?;
    Ok(Some(ver.to_string()))
}

/// Convenience helper returning the `.rollback` root for an install root path.
pub fn rollback_root_for(install_dir: &str) -> std::path::PathBuf {
    resolve_install_root(install_dir).join(".rollback")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delta_roundtrip_verifies_and_applies_patch() {
        let mut base = vec![0xAA; 2048];
        base[512..1024].fill(0xBB);
        let mut target = base.clone();
        target[600..660].fill(0xCC);
        target.extend_from_slice(b"COMBINE-DELTA-TAIL");

        let patch = create_file_delta("console.exe", &base, &target).unwrap();
        assert!(
            patch.ops.iter().any(|op| matches!(op, DeltaOp::Copy { .. })),
            "expected Copy ops reusing unchanged blocks"
        );

        let rebuilt = verify_and_apply_file_delta(&base, &patch).unwrap();
        assert_eq!(rebuilt, target);
    }

    #[test]
    fn delta_rejects_wrong_base_and_corrupted_target_hash() {
        let base = b"HEADER-0123456789-PAYLOAD-0123456789".repeat(32);
        let mut target = base.clone();
        target.extend_from_slice(b"PATCHED");

        let patch = create_file_delta("crate.exe", &base, &target).unwrap();

        let wrong_base = b"DIFFERENT-BINARY".repeat(32);
        let err_base = verify_and_apply_file_delta(&wrong_base, &patch).unwrap_err();
        assert!(err_base.contains("base SHA-256 mismatch"));

        let mut bad_target_patch = patch.clone();
        bad_target_patch.target_sha256 = "00".repeat(32);
        let err_target = verify_and_apply_file_delta(&base, &bad_target_patch).unwrap_err();
        assert!(err_target.contains("reconstructed SHA-256 mismatch"));

        let mut oob_patch = patch;
        oob_patch.ops = vec![DeltaOp::Copy {
            offset: 999_999,
            len: 64,
        }];
        let err_oob = verify_and_apply_file_delta(&base, &oob_patch).unwrap_err();
        assert!(err_oob.contains("out of bounds"));
    }

    #[test]
    fn signed_delta_bundle_applies_and_auto_rolls_back_on_health_check_failure() {
        use crate::manifest::keygen_ed25519;

        let dir = std::env::temp_dir().join(format!("combine_pm_delta_rb_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let target_dir = dir.join("bin").join("console");
        let rollback_root = dir.join(".rollback");
        fs::create_dir_all(&target_dir).unwrap();

        let v1_bytes = b"CONSOLE-V0.5.1-WORKING-BINARY-DATA".repeat(40);
        let mut v2_bytes = v1_bytes.clone();
        v2_bytes[100..120].copy_from_slice(b"CONSOLE-V0.5.2-PATCH");
        fs::write(target_dir.join("console.exe"), &v1_bytes).unwrap();

        let file_patch = create_file_delta("console.exe", &v1_bytes, &v2_bytes).unwrap();
        let (pkcs8_hex, pub_hex) = keygen_ed25519().unwrap();
        let pub_bytes = decode_hex(&pub_hex).unwrap();

        let bundle = create_delta_bundle(
            ComponentId::Console,
            SemVer { major: 0, minor: 5, patch: 1 },
            SemVer { major: 0, minor: 5, patch: 2 },
            vec![file_patch],
            Some(&pkcs8_hex),
        )
        .unwrap();

        // 1. Tampered signature must fail before touching target_dir
        let mut tampered = bundle.clone();
        tampered.files[0].relative_path = "evil.exe".to_string();
        let err_tamper = apply_delta_bundle_with_health_check(
            &tampered,
            Some(&pub_bytes),
            &target_dir,
            &rollback_root,
            |_| Ok("ok".to_string()),
        )
        .unwrap_err();
        assert!(err_tamper.contains("SHA-256 mismatch") || err_tamper.contains("Ed25519"));
        assert_eq!(fs::read(target_dir.join("console.exe")).unwrap(), v1_bytes);

        // 2. Valid signed delta whose post-update health check fails must automatically roll back to v1!
        let err_hc = apply_delta_bundle_with_health_check(
            &bundle,
            Some(&pub_bytes),
            &target_dir,
            &rollback_root,
            |_| Err("simulated crash on startup".to_string()),
        )
        .unwrap_err();
        assert!(err_hc.contains("automatically rolled back"));
        assert_eq!(fs::read(target_dir.join("console.exe")).unwrap(), v1_bytes);
        assert!(rollback_root.join("console").join("0.5.1").join("console.exe").is_file());

        // 3. Valid signed delta + passing health check succeeds and preserves 0.5.1 rollback snapshot
        let ok = apply_delta_bundle_with_health_check(
            &bundle,
            Some(&pub_bytes),
            &target_dir,
            &rollback_root,
            |stage| {
                let rep = run_component_health_check(ComponentId::Console, stage)?;
                Ok(rep.summary)
            },
        )
        .unwrap();
        assert_eq!(ok.new_version, "0.5.2");
        assert_eq!(ok.backup_snapshot.as_deref(), Some("0.5.1"));
        assert_eq!(fs::read(target_dir.join("console.exe")).unwrap(), v2_bytes);

        let _ = fs::remove_dir_all(&dir);
    }
}
