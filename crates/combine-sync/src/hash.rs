use crate::protocol::{now_ms, SyncError};
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{BufReader, Read, Write};
use std::path::{Component, Path, PathBuf};

const CHUNK_SIZE: usize = 64 * 1024;

/// Computes lowercase hex SHA-256 and exact byte length by streaming `path`.
pub fn sha256_file(path: &Path) -> Result<(String, u64), SyncError> {
    let f = File::open(path)?;
    let mut reader = BufReader::with_capacity(CHUNK_SIZE, f);
    let mut hasher = Sha256::new();
    let mut buf = [0u8; CHUNK_SIZE];
    let mut total = 0u64;
    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        total += n as u64;
    }
    Ok((hex_lower(&hasher.finalize()), total))
}

/// Computes lowercase hex SHA-256 of an in-memory slice.
pub fn sha256_bytes(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex_lower(&hasher.finalize())
}

pub(crate) fn hex_lower(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

/// Normalizes a relative path and rejects traversal (`..`), drive prefixes, or rooted paths.
pub fn sanitize_rel_path(rel: &str) -> Result<PathBuf, SyncError> {
    let trimmed = rel.trim();
    if trimmed.is_empty() || trimmed.contains('\0') {
        return Err(SyncError::InvalidPath(rel.to_string()));
    }
    let normalized = trimmed.replace('\\', "/");
    if normalized.starts_with('/') || normalized.contains(':') {
        return Err(SyncError::InvalidPath(rel.to_string()));
    }
    let mut out = PathBuf::new();
    for comp in Path::new(&normalized).components() {
        match comp {
            Component::Normal(seg) => {
                let s = seg.to_string_lossy();
                if s.is_empty() || s == "." || s == ".." {
                    return Err(SyncError::InvalidPath(rel.to_string()));
                }
                out.push(seg);
            }
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(SyncError::InvalidPath(rel.to_string()));
            }
        }
    }
    if out.as_os_str().is_empty() {
        return Err(SyncError::InvalidPath(rel.to_string()));
    }
    Ok(out)
}

/// Streams `expected_size` bytes from `reader` into a temporary `.tmp` file, verifies exact size
/// and SHA-256 (when `expected_sha256` is non-empty), and atomically promotes to `dest_path`.
///
/// Safety guarantee: never overwrites or corrupts an existing file whose contents differ from the
/// incoming payload; if an identical verified file already exists at `dest_path`, the existing
/// live file is left completely untouched.
pub fn atomic_write_verified(
    dest_path: &Path,
    expected_size: u64,
    expected_sha256: &str,
    reader: &mut dyn Read,
) -> Result<(), SyncError> {
    let parent = dest_path
        .parent()
        .ok_or_else(|| SyncError::InvalidPath(dest_path.display().to_string()))?;
    fs::create_dir_all(parent)?;

    let file_name = dest_path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| SyncError::InvalidPath(dest_path.display().to_string()))?;

    let tmp_name = format!(
        ".{file_name}.{}.{}.tmp",
        std::process::id(),
        now_ms()
    );
    let tmp_path = parent.join(tmp_name);

    // Ensure cleanup on any error path.
    struct TmpGuard(PathBuf, bool);
    impl Drop for TmpGuard {
        fn drop(&mut self) {
            if self.1 {
                let _ = fs::remove_file(&self.0);
            }
        }
    }
    let mut guard = TmpGuard(tmp_path.clone(), true);

    let mut file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&tmp_path)?;

    let mut hasher = Sha256::new();
    let mut buf = [0u8; CHUNK_SIZE];
    let mut written = 0u64;

    while written < expected_size {
        let to_read = ((expected_size - written) as usize).min(buf.len());
        let n = reader.read(&mut buf[..to_read])?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n])?;
        hasher.update(&buf[..n]);
        written += n as u64;
    }

    if written != expected_size {
        return Err(SyncError::SizeMismatch {
            path: dest_path.display().to_string(),
            expected: expected_size,
            actual: written,
        });
    }

    let actual_sha = hex_lower(&hasher.finalize());
    if !expected_sha256.is_empty() && !actual_sha.eq_ignore_ascii_case(expected_sha256) {
        return Err(SyncError::HashMismatch {
            path: dest_path.display().to_string(),
            expected: expected_sha256.to_string(),
            actual: actual_sha,
        });
    }

    file.flush()?;
    file.sync_all()?;
    drop(file);

    // Never overwrite an existing live audio file.
    if dest_path.exists() {
        let (existing_sha, existing_size) = sha256_file(dest_path)?;
        if existing_size == expected_size
            && (expected_sha256.is_empty() || existing_sha.eq_ignore_ascii_case(expected_sha256))
        {
            // Identical verified file already on disk: keep live file untouched and remove .tmp.
            return Ok(());
        }
        return Err(SyncError::Io(format!(
            "refusing to overwrite existing differing file '{}'",
            dest_path.display()
        )));
    }

    fs::rename(&tmp_path, dest_path)?;
    guard.1 = false;
    Ok(())
}
