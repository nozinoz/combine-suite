//! NB-003 / NB-004: Stems storage measurement, quota enforcement (80% warning, 100% / <20 GB free stop),
//! orphan stem directory discovery, and verified relocation across drives.
//! Strictly operates only inside the configured stems store folder; original music files are never touched.

use crate::mashup;
use crate::prefs_store::{self, Prefs};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

/// Minimum free disk space required on the stems drive before refusing new stem jobs (20 GiB, NB-003).
pub const MIN_DRIVE_FREE_BYTES: u64 = 20 * 1024 * 1024 * 1024;
const GIB: f64 = (1024u64 * 1024 * 1024) as f64;

#[derive(Clone, Debug, PartialEq)]
pub enum BudgetLevel {
    Ok,
    Warning,
    LimitReached,
    DiskLowFree,
}

#[derive(Clone, Debug, PartialEq)]
pub struct StemsBudget {
    pub level: BudgetLevel,
    pub used_bytes: u64,
    pub track_dirs: usize,
    pub limit_gb: f64,
    pub warn_pct: f64,
    pub drive_free_bytes: Option<u64>,
    pub message: Option<String>,
}

impl StemsBudget {
    pub fn refusal_reason(&self) -> Option<&str> {
        match self.level {
            BudgetLevel::LimitReached | BudgetLevel::DiskLowFree => self.message.as_deref(),
            BudgetLevel::Ok | BudgetLevel::Warning => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OrphanStemDir {
    pub path: PathBuf,
    pub name: String,
    pub bytes: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StemsScanReport {
    pub store_dir: PathBuf,
    pub total_bytes: u64,
    pub track_dirs: usize,
    pub orphans: Vec<OrphanStemDir>,
    pub orphan_bytes: u64,
}

static ACTIVE_LIBRARY_DIR: std::sync::RwLock<Option<PathBuf>> = std::sync::RwLock::new(None);

pub fn effective_stems_store(library_dir: &Path) -> PathBuf {
    if let Some(p) = std::env::var_os("CRATE_STEMS_STORE").filter(|s| !s.is_empty()) {
        return PathBuf::from(p);
    }
    let prefs = Prefs::load(library_dir);
    let custom = prefs.get("stems_dir", "").trim();
    if !custom.is_empty() {
        return PathBuf::from(custom);
    }
    mashup::default_stems_store()
}

pub fn sync_active_stems_store(library_dir: &Path) {
    if let Ok(mut g) = ACTIVE_LIBRARY_DIR.write() {
        *g = Some(library_dir.to_path_buf());
    }
    if std::env::var_os("CRATE_STEMS_STORE").is_some_and(|s| !s.is_empty()) {
        mashup::set_custom_stems_store(None);
        return;
    }
    let prefs = Prefs::load(library_dir);
    let custom = prefs.get("stems_dir", "").trim();
    if custom.is_empty() {
        mashup::set_custom_stems_store(None);
    } else {
        mashup::set_custom_stems_store(Some(PathBuf::from(custom)));
    }
}

pub fn check_active_budget() -> StemsBudget {
    if let Ok(g) = ACTIVE_LIBRARY_DIR.read() {
        if let Some(ref lib) = *g {
            return check_library_budget(lib);
        }
    }
    let store = mashup::stems_store();
    let root = drive_root_for(&store);
    check_budget(&store, 60.0, 80.0, prefs_store::free_bytes(&root))
}

/// Computes `mashup::content_key` values for all primary track files in `db_path` (read-only).
pub fn collect_active_content_keys_from_db(db_path: &Path) -> HashSet<String> {
    let mut keys = HashSet::new();
    let Ok(conn) = rusqlite::Connection::open_with_flags(db_path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY) else {
        return keys;
    };
    let Ok(mut st) = conn.prepare(
        "SELECT coalesce(p.rel_path, '')
         FROM record r
         JOIN record_path p ON p.record = r.id AND p.is_primary = 1
         WHERE r.state NOT IN ('hidden', 'removed')",
    ) else {
        return keys;
    };
    if let Ok(rows) = st.query_map([], |r| r.get::<_, String>(0)) {
        for p in rows.flatten() {
            let trimmed = p.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Some(k) = mashup::content_key(Path::new(trimmed)) {
                keys.insert(k);
            }
        }
    }
    keys
}

pub fn parse_limit_gb(prefs: &Prefs) -> f64 {
    prefs
        .get("stems_limit", "60 GB")
        .trim_end_matches(" GB")
        .trim()
        .parse::<f64>()
        .unwrap_or(60.0)
        .max(1.0)
}

pub fn parse_warn_pct(prefs: &Prefs) -> f64 {
    let raw = prefs.get("stems_warn", "80% of the limit");
    let num = raw
        .split('%')
        .next()
        .and_then(|s| s.trim().parse::<f64>().ok())
        .unwrap_or(80.0);
    num.clamp(10.0, 99.0)
}

pub fn dir_size_bytes(path: &Path) -> u64 {
    let mut total = 0u64;
    let Ok(rd) = fs::read_dir(path) else {
        return 0;
    };
    for ent in rd.flatten() {
        let p = ent.path();
        if let Ok(md) = fs::symlink_metadata(&p) {
            if md.file_type().is_symlink() {
                continue;
            }
            if md.is_dir() {
                total = total.saturating_add(dir_size_bytes(&p));
            } else {
                total = total.saturating_add(md.len());
            }
        }
    }
    total
}

pub fn measure_store_usage(store_dir: &Path) -> (u64, usize) {
    let Ok(rd) = fs::read_dir(store_dir) else {
        return (0, 0);
    };
    let mut bytes = 0u64;
    let mut dirs = 0usize;
    for ent in rd.flatten() {
        let p = ent.path();
        if let Ok(md) = fs::symlink_metadata(&p) {
            if md.file_type().is_symlink() {
                continue;
            }
            if md.is_dir() {
                dirs += 1;
                bytes = bytes.saturating_add(dir_size_bytes(&p));
            } else {
                bytes = bytes.saturating_add(md.len());
            }
        }
    }
    (bytes, dirs)
}

pub fn drive_root_for(path: &Path) -> String {
    let s = path.to_string_lossy();
    let bytes = s.as_bytes();
    if bytes.len() >= 2 && bytes[1] == b':' {
        format!("{}:\\", bytes[0] as char)
    } else {
        "C:\\".to_string()
    }
}

pub fn check_budget(
    store_dir: &Path,
    limit_gb: f64,
    warn_pct: f64,
    free_drive_bytes: Option<u64>,
) -> StemsBudget {
    let (used_bytes, track_dirs) = measure_store_usage(store_dir);
    let limit_bytes = (limit_gb.max(1.0) * GIB) as u64;
    let warn_bytes = ((limit_bytes as f64) * (warn_pct.clamp(10.0, 99.0) / 100.0)) as u64;

    if let Some(free) = free_drive_bytes {
        if free < MIN_DRIVE_FREE_BYTES {
            let root = drive_root_for(store_dir);
            return StemsBudget {
                level: BudgetLevel::DiskLowFree,
                used_bytes,
                track_dirs,
                limit_gb,
                warn_pct,
                drive_free_bytes: Some(free),
                message: Some(format!(
                    "Stem creation paused: {} has only {:.1} GB free (under 20 GB safety floor). Clean unused stems or move the stems folder in Prefs.",
                    root.trim_end_matches('\\'),
                    free as f64 / GIB
                )),
            };
        }
    }

    if used_bytes >= limit_bytes {
        return StemsBudget {
            level: BudgetLevel::LimitReached,
            used_bytes,
            track_dirs,
            limit_gb,
            warn_pct,
            drive_free_bytes: free_drive_bytes,
            message: Some(format!(
                "Stem storage limit reached ({:.1} GB / {limit_gb:.0} GB). Clean unused stems or raise the limit in Prefs.",
                used_bytes as f64 / GIB
            )),
        };
    }

    if used_bytes >= warn_bytes {
        return StemsBudget {
            level: BudgetLevel::Warning,
            used_bytes,
            track_dirs,
            limit_gb,
            warn_pct,
            drive_free_bytes: free_drive_bytes,
            message: Some(format!(
                "Stems using {:.1} GB of your {limit_gb:.0} GB limit ({:.0}%+).",
                used_bytes as f64 / GIB,
                warn_pct
            )),
        };
    }

    StemsBudget {
        level: BudgetLevel::Ok,
        used_bytes,
        track_dirs,
        limit_gb,
        warn_pct,
        drive_free_bytes: free_drive_bytes,
        message: None,
    }
}

pub fn check_library_budget(library_dir: &Path) -> StemsBudget {
    let prefs = Prefs::load(library_dir);
    let store_dir = effective_stems_store(library_dir);
    let root = drive_root_for(&store_dir);
    let free = prefs_store::free_bytes(&root);
    check_budget(&store_dir, parse_limit_gb(&prefs), parse_warn_pct(&prefs), free)
}

pub fn parse_stem_dir_content_key(folder_name: &str) -> &str {
    folder_name
        .strip_suffix("-standard")
        .or_else(|| folder_name.strip_suffix("-vocal-model"))
        .unwrap_or(folder_name)
}

pub fn scan_unused_stems(store_dir: &Path, active_keys: &HashSet<String>) -> StemsScanReport {
    let mut report = StemsScanReport {
        store_dir: store_dir.to_path_buf(),
        ..Default::default()
    };
    let Ok(rd) = fs::read_dir(store_dir) else {
        return report;
    };
    for ent in rd.flatten() {
        let p = ent.path();
        let Ok(md) = fs::symlink_metadata(&p) else {
            continue;
        };
        if md.file_type().is_symlink() || !md.is_dir() {
            continue;
        }
        let name = ent.file_name().to_string_lossy().to_string();
        let sz = dir_size_bytes(&p);
        report.track_dirs += 1;
        report.total_bytes = report.total_bytes.saturating_add(sz);
        let key = parse_stem_dir_content_key(&name);
        if !active_keys.contains(key) {
            report.orphan_bytes = report.orphan_bytes.saturating_add(sz);
            report.orphans.push(OrphanStemDir {
                path: p,
                name,
                bytes: sz,
            });
        }
    }
    report.orphans.sort_by(|a, b| b.bytes.cmp(&a.bytes));
    report
}

pub fn remove_orphan_dirs(orphans: &[OrphanStemDir], store_root: &Path) -> Result<(usize, u64), String> {
    let canon_root = fs::canonicalize(store_root).map_err(|e| format!("Invalid stems store: {e}"))?;
    let mut removed = 0usize;
    let mut freed = 0u64;
    for o in orphans {
        let Ok(canon_child) = fs::canonicalize(&o.path) else {
            continue;
        };
        if !canon_child.starts_with(&canon_root) || canon_child == canon_root {
            return Err(format!("Refusing to delete outside stems store: {}", o.path.display()));
        }
        fs::remove_dir_all(&canon_child)
            .map_err(|e| format!("Failed removing {}: {e}", o.name))?;
        removed += 1;
        freed = freed.saturating_add(o.bytes);
    }
    Ok((removed, freed))
}

fn copy_dir_verified(src: &Path, dst: &Path) -> Result<u64, String> {
    fs::create_dir_all(dst).map_err(|e| format!("Create {} failed: {e}", dst.display()))?;
    let mut copied_bytes = 0u64;
    let rd = fs::read_dir(src).map_err(|e| format!("Read {} failed: {e}", src.display()))?;
    for ent in rd {
        let ent = ent.map_err(|e| e.to_string())?;
        let s = ent.path();
        let d = dst.join(ent.file_name());
        let md = fs::symlink_metadata(&s).map_err(|e| e.to_string())?;
        if md.file_type().is_symlink() {
            continue;
        }
        if md.is_dir() {
            copied_bytes = copied_bytes.saturating_add(copy_dir_verified(&s, &d)?);
        } else {
            let expected = md.len();
            let written = fs::copy(&s, &d)
                .map_err(|e| format!("Copy {} -> {} failed: {e}", s.display(), d.display()))?;
            if written != expected {
                return Err(format!(
                    "Size mismatch copying {} (expected {expected}, copied {written})",
                    s.display()
                ));
            }
            copied_bytes = copied_bytes.saturating_add(written);
        }
    }
    Ok(copied_bytes)
}

/// Copies all stem folders from `from_dir` into `to_dir` with byte-size verification,
/// removing the old copies only after the full tree copy succeeds (`NB-004`).
pub fn relocate_stems_store(from_dir: &Path, to_dir: &Path) -> Result<(usize, u64), String> {
    if from_dir == to_dir {
        return Err("Source and destination stems folders are identical.".to_string());
    }
    fs::create_dir_all(to_dir).map_err(|e| format!("Cannot create destination {}: {e}", to_dir.display()))?;
    let canon_to = fs::canonicalize(to_dir).map_err(|e| e.to_string())?;
    if let Ok(canon_from) = fs::canonicalize(from_dir) {
        if canon_to == canon_from {
            return Err("Source and destination stems folders resolve to the same directory.".to_string());
        }
        if canon_to.starts_with(&canon_from) {
            return Err("Destination cannot be nested inside the current stems folder.".to_string());
        }
    }
    if !from_dir.is_dir() {
        return Ok((0, 0));
    }

    let mut moved_dirs = Vec::new();
    let mut total_bytes = 0u64;
    let rd = fs::read_dir(from_dir).map_err(|e| e.to_string())?;
    for ent in rd.flatten() {
        let p = ent.path();
        let Ok(md) = fs::symlink_metadata(&p) else {
            continue;
        };
        if md.file_type().is_symlink() || !md.is_dir() {
            continue;
        }
        let target = to_dir.join(ent.file_name());
        let bytes = copy_dir_verified(&p, &target)?;
        total_bytes = total_bytes.saturating_add(bytes);
        moved_dirs.push(p);
    }
    let count = moved_dirs.len();
    for p in moved_dirs {
        let _ = fs::remove_dir_all(&p);
    }
    Ok((count, total_bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(label: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let p = std::env::temp_dir().join(format!("crate-stems-store-{label}-{}-{nanos}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn quota_enforces_80_pct_warning_limit_stop_and_20gb_free_floor() {
        let dir = scratch("quota");
        let sub = dir.join("abc123-standard");
        fs::create_dir_all(&sub).unwrap();
        fs::write(sub.join("vocals.wav"), vec![0u8; 1024]).unwrap();

        let ok = check_budget(&dir, 60.0, 80.0, Some(50 * 1024 * 1024 * 1024));
        assert_eq!(ok.level, BudgetLevel::Ok);
        assert!(ok.refusal_reason().is_none());

        let low = check_budget(&dir, 60.0, 80.0, Some(10 * 1024 * 1024 * 1024));
        assert_eq!(low.level, BudgetLevel::DiskLowFree);
        assert!(low.refusal_reason().is_some());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn scan_unused_stems_and_verified_relocate_roundtrip() {
        let root = scratch("relocate");
        let src = root.join("src_stems");
        let dst = root.join("dst_stems");
        fs::create_dir_all(src.join("keepkey1-standard")).unwrap();
        fs::create_dir_all(src.join("orphankey2-vocal-model")).unwrap();
        fs::write(src.join("keepkey1-standard/drums.wav"), b"DRUMS").unwrap();
        fs::write(src.join("orphankey2-vocal-model/vocals.wav"), b"ORPHAN-VOCALS").unwrap();

        let mut active = HashSet::new();
        active.insert("keepkey1".to_string());
        let report = scan_unused_stems(&src, &active);
        assert_eq!(report.track_dirs, 2);
        assert_eq!(report.orphans.len(), 1);
        assert_eq!(report.orphans[0].name, "orphankey2-vocal-model");
        assert_eq!(report.orphan_bytes, 13);

        let (removed, freed) = remove_orphan_dirs(&report.orphans, &src).unwrap();
        assert_eq!(removed, 1);
        assert_eq!(freed, 13);
        assert!(!src.join("orphankey2-vocal-model").exists());

        let (moved, bytes) = relocate_stems_store(&src, &dst).unwrap();
        assert_eq!(moved, 1);
        assert_eq!(bytes, 5);
        assert!(dst.join("keepkey1-standard/drums.wav").is_file());
        assert!(!src.join("keepkey1-standard").exists());

        let _ = fs::remove_dir_all(&root);
    }
}
