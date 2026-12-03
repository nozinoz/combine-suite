//! V2-C4 / Crate T3: schema 1 and the migration framework (crate-record.md section 4), with the
//! database settings the T1 spike confirmed (C1).
//!
//! - Numbered, forward-only migrations compiled into the build (`migrations()`); the schema
//!   number is kept in both `PRAGMA user_version` and `library_meta.schema`.
//! - `library_meta` holds `reader_min` and `writer_min`: a build older than `reader_min` may not
//!   open the library; older than `writer_min` opens it read-only (4.3).
//! - Every migration: a dry-run plan first; a verified backup first (no backup, no migration);
//!   schema steps in one transaction; data steps in resumable batches under `migration_state`;
//!   a verify step (foreign keys, integrity, row counts against the plan) before the end; on a
//!   failed verify the library is restored from the backup; every run journaled in
//!   `migration_log`. No downgrade: a library newer than the build is never migrated.
//! - Enum values the build does not know are stored as `x:<text>` and never rejected.

use rusqlite::{params, Connection, OpenFlags, OptionalExtension, Transaction, TransactionBehavior};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// `PRAGMA application_id`: "CRTE", tells a Crate library from any other SQLite file.
pub const APPLICATION_ID: i32 = 0x4352_5445;
/// The standard (record format) version this build writes.
pub const STANDARD: &str = "1.0";
/// The page size of a library created by this build.
pub const NEW_PAGE_SIZE: i64 = 16384;

pub fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as i64
}

/// A time-ordered 128-bit id: 48 bits of milliseconds, then 80 random bits.
pub fn new_uid() -> [u8; 16] {
    use std::hash::{BuildHasher, Hasher};
    let ms = now_ms() as u64;
    let mut r = [0u8; 16];
    r[..6].copy_from_slice(&ms.to_be_bytes()[2..]);
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u64(ms);
    h.write_u128(std::time::Instant::now().elapsed().as_nanos());
    let a = h.finish();
    let mut h2 = std::collections::hash_map::RandomState::new().build_hasher();
    h2.write_u64(a);
    let b = h2.finish();
    r[6..14].copy_from_slice(&a.to_be_bytes());
    r[14..].copy_from_slice(&b.to_be_bytes()[..2]);
    r
}

/// An enum value as stored: known values as they are, anything else as `x:<text>` (3.1).
pub fn enum_value(known: &[&str], v: &str) -> String {
    if known.contains(&v) || v.starts_with("x:") {
        v.to_string()
    } else {
        format!("x:{v}")
    }
}

// ---- the build and its migrations ---------------------------------------------------------

/// What this build of Crate knows.
#[derive(Clone, Copy, Debug)]
pub struct Build {
    /// The newest schema it knows (its last migration).
    pub schema: u32,
    pub id: &'static str,
}

/// One batch of a data migration: work on rows after `after`, at most `limit`; returns the last
/// key done, or None when there is nothing left.
pub type BatchFn = fn(&Transaction, i64, usize) -> rusqlite::Result<Option<i64>>;
/// How many rows a data migration will touch (for the plan).
pub type PlanFn = fn(&Connection) -> rusqlite::Result<i64>;
/// An extra check of a data migration's result (a sample re-read): Err says what is wrong.
pub type CheckFn = fn(&Connection) -> Result<(), String>;

pub enum Step {
    Sql(&'static str),
    Data { rows: PlanFn, batch: BatchFn, check: Option<CheckFn> },
}

pub struct Migration {
    /// The schema number it leads to (1 = the initial schema).
    pub to: u32,
    pub name: &'static str,
    pub step: Step,
    /// Tables whose row count this migration may change (others must keep theirs).
    pub changes_rows: &'static [&'static str],
    /// Raise `writer_min` / `reader_min` to this, when older builds must no longer write / read.
    pub writer_min: Option<u32>,
    pub reader_min: Option<u32>,
}

/// The migrations compiled into this build.
pub fn migrations() -> Vec<Migration> {
    vec![
        Migration { to: 1, name: "initial schema", step: Step::Sql(include_str!("schema_v1.sql")), changes_rows: &[], writer_min: Some(1), reader_min: Some(1) },
        Migration { to: 2, name: "import undo rows", step: Step::Sql(include_str!("schema_v2.sql")), changes_rows: &[], writer_min: Some(2), reader_min: None },
        Migration { to: 3, name: "blob content", step: Step::Sql(include_str!("schema_v3.sql")), changes_rows: &[], writer_min: Some(3), reader_min: None },
        Migration { to: 4, name: "sort indexes", step: Step::Sql(include_str!("schema_v4.sql")), changes_rows: &[], writer_min: None, reader_min: None },
        Migration { to: 5, name: "duration ms", step: Step::Sql(include_str!("schema_v5.sql")), changes_rows: &[], writer_min: None, reader_min: None },
        Migration { to: 6, name: "foreign key indexes", step: Step::Sql(include_str!("schema_v6.sql")), changes_rows: &[], writer_min: None, reader_min: None },
    ]
}

pub fn this_build() -> Build {
    Build { schema: migrations().last().map(|m| m.to).unwrap_or(0), id: concat!("crate_schema ", env!("CARGO_PKG_VERSION")) }
}

// ---- settings (C1) ------------------------------------------------------------------------

/// The settings every connection gets (C1: confirmed by the T1 spike).
pub fn apply_settings(c: &Connection, write: bool) -> rusqlite::Result<()> {
    c.busy_timeout(std::time::Duration::from_secs(5))?;
    if write {
        c.pragma_update(None, "journal_mode", "WAL")?;
    }
    c.pragma_update(None, "synchronous", "NORMAL")?;
    c.pragma_update(None, "foreign_keys", "ON")?;
    c.pragma_update(None, "wal_autocheckpoint", 1000)?;
    c.pragma_update(None, "journal_size_limit", 64i64 << 20)?;
    c.pragma_update(None, "cache_size", -65536)?;
    c.pragma_update(None, "mmap_size", 256i64 << 20)?;
    Ok(())
}

// ---- library_meta -------------------------------------------------------------------------

pub fn meta_get(c: &Connection, k: &str) -> rusqlite::Result<Option<String>> {
    c.query_row("SELECT v FROM library_meta WHERE k = ?1", [k], |r| r.get(0)).optional()
}

pub fn meta_set(c: &Connection, k: &str, v: &str) -> rusqlite::Result<()> {
    c.execute("INSERT INTO library_meta(k, v) VALUES (?1, ?2) ON CONFLICT(k) DO UPDATE SET v = excluded.v", params![k, v]).map(|_| ())
}

fn meta_u32(c: &Connection, k: &str) -> u32 {
    meta_get(c, k).ok().flatten().and_then(|v| v.parse().ok()).unwrap_or(0)
}

/// The next value of the library-wide change counter.
pub fn next_rev(c: &Connection) -> rusqlite::Result<i64> {
    let r: i64 = meta_get(c, "rev")?.and_then(|v| v.parse().ok()).unwrap_or(0) + 1;
    meta_set(c, "rev", &r.to_string())?;
    Ok(r)
}

// ---- opening ------------------------------------------------------------------------------

#[derive(Debug, PartialEq)]
pub enum Access {
    ReadWrite,
    /// Opened read-only, and why (a newer `writer_min`).
    ReadOnly(String),
}

#[derive(Debug)]
pub enum OpenError {
    /// The file is an SQLite database that is not a Crate library.
    NotCrate,
    /// This build may not open the library (`reader_min`); the message says which build may,
    /// and the matching backup.
    Refused(String),
    /// Migrating failed; the library is as it was (restored from its backup if needed).
    Migration(String),
    Sqlite(rusqlite::Error),
    Io(String),
}

impl From<rusqlite::Error> for OpenError {
    fn from(e: rusqlite::Error) -> Self {
        OpenError::Sqlite(e)
    }
}

pub struct Library {
    pub conn: Connection,
    pub access: Access,
    pub schema: u32,
    /// The migrations this open ran (none on an up-to-date library).
    pub migrated: Vec<MigrationReport>,
}

/// Where backups go, next to the library (crate-record.md 5.1).
pub fn backup_dir(db: &Path) -> PathBuf {
    db.parent().unwrap_or(Path::new(".")).join("backups")
}

/// Open (or create) a library with this build's migrations.
pub fn open(db: &Path) -> Result<Library, OpenError> {
    open_with(db, this_build(), &migrations(), &MigrateOpts::default())
}

pub fn open_with(db: &Path, build: Build, migs: &[Migration], opts: &MigrateOpts) -> Result<Library, OpenError> {
    let fresh = std::fs::metadata(db).map(|m| m.len() == 0).unwrap_or(true);
    if fresh {
        return create(db, build, migs);
    }
    // what is it?
    {
        let c = Connection::open_with_flags(db, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let app: i32 = c.query_row("PRAGMA application_id", [], |r| r.get(0))?;
        if app != APPLICATION_ID {
            return Err(OpenError::NotCrate);
        }
        let schema = meta_u32(&c, "schema");
        let reader_min = meta_u32(&c, "reader_min");
        let writer_min = meta_u32(&c, "writer_min");
        if reader_min > build.schema {
            let backup = newest_backup_at_most(db, build.schema).map(|p| p.display().to_string()).unwrap_or_else(|| "none found".into());
            return Err(OpenError::Refused(format!("this library needs a Crate that knows schema {reader_min} or later (this build knows {}); a backup this build can open: {backup}", build.schema)));
        }
        if schema > build.schema || writer_min > build.schema {
            // newer than this build: never migrated down; read-only when older builds may not write
            drop(c);
            let conn = Connection::open(db)?;
            apply_settings(&conn, true)?;
            let access = if writer_min > build.schema {
                Access::ReadOnly(format!("this library was last changed by a newer Crate (it needs schema {writer_min} to write; this build knows {}): read-only", build.schema))
            } else {
                Access::ReadWrite
            };
            if access != Access::ReadWrite {
                conn.pragma_update(None, "query_only", true)?;
            }
            return Ok(Library { conn, access, schema, migrated: Vec::new() });
        }
    }
    let mut migrated = Vec::new();
    let schema_now = {
        let c = Connection::open(db)?;
        meta_u32(&c, "schema")
    };
    if schema_now < build.schema {
        let rep = migrate(db, build, migs, opts).map_err(OpenError::Migration)?;
        migrated.push(rep);
    } else if pending_state(db)?.is_some() {
        // a data migration was stopped in the middle at this schema: finish it
        let rep = migrate(db, build, migs, opts).map_err(OpenError::Migration)?;
        migrated.push(rep);
    }
    let conn = Connection::open(db)?;
    apply_settings(&conn, true)?;
    let schema = meta_u32(&conn, "schema");
    Ok(Library { conn, access: Access::ReadWrite, schema, migrated })
}

fn pending_state(db: &Path) -> rusqlite::Result<Option<u32>> {
    let c = Connection::open(db)?;
    c.query_row("SELECT migration FROM migration_state WHERE done = 0 ORDER BY migration LIMIT 1", [], |r| r.get(0)).optional()
}

/// A new, empty library at this build's schema (no backup needed: nothing to lose).
fn create(db: &Path, build: Build, migs: &[Migration]) -> Result<Library, OpenError> {
    if let Some(p) = db.parent() {
        std::fs::create_dir_all(p).map_err(|e| OpenError::Io(e.to_string()))?;
    }
    let mut conn = Connection::open(db)?;
    // a NEW library's page size (before the first page is written; WAL fixes it). 16 KB keeps 1-2 KB blobs inline
    // instead of one overflow page each. Existing libraries keep theirs: changing it would need a VACUUM.
    conn.pragma_update(None, "page_size", NEW_PAGE_SIZE)?;
    apply_settings(&conn, true)?;
    conn.pragma_update(None, "application_id", APPLICATION_ID)?;
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let mut writer_min = 0;
    let mut reader_min = 0;
    for m in migs.iter().filter(|m| m.to <= build.schema) {
        match &m.step {
            Step::Sql(sql) => tx.execute_batch(sql)?,
            Step::Data { .. } => {} // nothing to migrate in an empty library
        }
        writer_min = m.writer_min.unwrap_or(writer_min).max(writer_min);
        reader_min = m.reader_min.unwrap_or(reader_min).max(reader_min);
    }
    let uid = new_uid();
    meta_set(&tx, "library_id", &hex(&uid))?;
    meta_set(&tx, "created_at", &now_ms().to_string())?;
    meta_set(&tx, "schema", &build.schema.to_string())?;
    meta_set(&tx, "standard", STANDARD)?;
    meta_set(&tx, "writer_min", &writer_min.to_string())?;
    meta_set(&tx, "reader_min", &reader_min.to_string())?;
    meta_set(&tx, "kind", "library")?;
    meta_set(&tx, "rev", "0")?;
    meta_set(&tx, "build", build.id)?;
    tx.execute("INSERT INTO migration_log(kind, name, from_v, to_v, started, finished, result) VALUES ('schema', 'create', 0, ?1, ?2, ?2, 'ok')", params![build.schema, now_ms()])?;
    tx.pragma_update(None, "user_version", build.schema)?;
    tx.commit()?;
    Ok(Library { conn, access: Access::ReadWrite, schema: build.schema, migrated: Vec::new() })
}

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

// ---- the plan (dry run) -------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct PlanStep {
    pub to: u32,
    pub name: String,
    pub kind: &'static str,
    pub rows: i64,
}

#[derive(Debug, Clone)]
pub struct Plan {
    pub from: u32,
    pub to: u32,
    pub steps: Vec<PlanStep>,
    /// Row count of every table before the migration.
    pub counts: BTreeMap<String, i64>,
    pub file_bytes: u64,
    /// Space a backup needs (the database's size) and what is free there, if known.
    pub backup_bytes: u64,
}

pub fn table_counts(c: &Connection) -> rusqlite::Result<BTreeMap<String, i64>> {
    let mut s = c.prepare("SELECT name FROM sqlite_schema WHERE type = 'table' AND name NOT LIKE 'sqlite_%' AND name NOT LIKE 'record_fts%' ORDER BY name")?;
    let names: Vec<String> = s.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    let mut out = BTreeMap::new();
    for n in names {
        let k: i64 = c.query_row(&format!("SELECT count(*) FROM \"{n}\""), [], |r| r.get(0))?;
        out.insert(n, k);
    }
    Ok(out)
}

/// What a migration to `build` would do, without doing it.
pub fn plan(db: &Path, build: Build, migs: &[Migration]) -> Result<Plan, String> {
    let c = Connection::open_with_flags(db, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(|e| e.to_string())?;
    let from = meta_u32(&c, "schema");
    let resuming = c.query_row("SELECT migration FROM migration_state WHERE done = 0 ORDER BY migration LIMIT 1", [], |r| r.get::<_, u32>(0)).optional().map_err(|e| e.to_string())?;
    let mut steps: Vec<PlanStep> = Vec::new();
    for m in migs.iter().filter(|m| (m.to > from && m.to <= build.schema) || Some(m.to) == resuming) {
        let (kind, rows) = match &m.step {
            Step::Sql(_) => ("schema", 0),
            // a data step that reads what an earlier step of this run makes (a new column) can
            // only be counted once that step has run: the plan says so (-1) instead of failing
            Step::Data { rows, .. } => match rows(&c) {
                Ok(n) => ("data", n),
                Err(_) if !steps.is_empty() => ("data", -1),
                Err(e) => return Err(e.to_string()),
            },
        };
        steps.push(PlanStep { to: m.to, name: m.name.into(), kind, rows });
    }
    let file_bytes = std::fs::metadata(db).map(|m| m.len()).unwrap_or(0) + std::fs::metadata(wal_of(db)).map(|m| m.len()).unwrap_or(0);
    Ok(Plan { from, to: build.schema.max(from), steps, counts: table_counts(&c).map_err(|e| e.to_string())?, file_bytes, backup_bytes: file_bytes })
}

fn wal_of(db: &Path) -> PathBuf {
    PathBuf::from(format!("{}-wal", db.display()))
}
fn shm_of(db: &Path) -> PathBuf {
    PathBuf::from(format!("{}-shm", db.display()))
}

// ---- import undo rows (schema 2) -------------------------------------------------------------

/// How many finished import runs keep their undo rows.
pub const UNDO_RUNS_KEPT: usize = 5;

/// Retention, run in the same transaction that finishes a run: the undo rows of every finished run
/// but the newest `keep` are deleted and that run's `undo_state` becomes 'expired' (its backup_id
/// stays). Returns how many runs expired.
pub fn expire_old_undo(tx: &Transaction, keep: usize) -> rusqlite::Result<usize> {
    let old: Vec<i64> = tx
        .prepare("SELECT id FROM import_run WHERE finished IS NOT NULL AND undo_state = 'available' ORDER BY finished DESC, id DESC LIMIT -1 OFFSET ?1")?
        .query_map([keep as i64], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    for id in &old {
        tx.execute("DELETE FROM import_undo_row WHERE run = ?1", [id])?;
        tx.execute("UPDATE import_run SET undo_state = 'expired' WHERE id = ?1", [id])?;
    }
    Ok(old.len())
}

/// A finished undo: the run's undo rows go and its state is 'used'.
pub fn finish_undo(tx: &Transaction, run: i64) -> rusqlite::Result<()> {
    tx.execute("DELETE FROM import_undo_row WHERE run = ?1", [run])?;
    tx.execute("UPDATE import_run SET undo_state = 'used' WHERE id = ?1", [run])?;
    Ok(())
}

// ---- backups ------------------------------------------------------------------------------

/// A verified copy of the library (VACUUM INTO: consistent, compact). The name holds the schema.
pub fn backup(db: &Path, why: &str) -> Result<PathBuf, String> {
    let c = Connection::open_with_flags(db, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(|e| e.to_string())?;
    let schema = meta_u32(&c, "schema");
    let lib = meta_get(&c, "library_id").ok().flatten().unwrap_or_else(|| "library".into());
    let dir = backup_dir(db);
    std::fs::create_dir_all(&dir).map_err(|e| format!("the backup folder {}: {e}", dir.display()))?;
    let path = dir.join(format!("{}-schema{schema}-{}-{why}.db", &lib[..lib.len().min(12)], now_ms()));
    c.execute("VACUUM INTO ?1", [path.to_string_lossy()]).map_err(|e| format!("the backup could not be written: {e}"))?;
    // verified: whole, and the same records
    let b = Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(|e| e.to_string())?;
    let ok: String = b.query_row("PRAGMA quick_check", [], |r| r.get(0)).map_err(|e| e.to_string())?;
    let n0: i64 = c.query_row("SELECT count(*) FROM record", [], |r| r.get(0)).unwrap_or(0);
    let n1: i64 = b.query_row("SELECT count(*) FROM record", [], |r| r.get(0)).unwrap_or(-1);
    if ok != "ok" || n0 != n1 {
        let _ = std::fs::remove_file(&path);
        return Err(format!("the backup did not verify ({ok}, {n1} of {n0} records)"));
    }
    Ok(path)
}

/// The newest backup whose schema is at most `schema` (for "a backup this build can open").
pub fn newest_backup_at_most(db: &Path, schema: u32) -> Option<PathBuf> {
    let mut best: Option<(i64, PathBuf)> = None;
    for e in std::fs::read_dir(backup_dir(db)).ok()?.flatten() {
        let n = e.file_name().to_string_lossy().to_string();
        let Some(rest) = n.split("-schema").nth(1) else { continue };
        let mut it = rest.split('-');
        let (Some(s), Some(t)) = (it.next().and_then(|x| x.parse::<u32>().ok()), it.next().and_then(|x| x.parse::<i64>().ok())) else { continue };
        if s <= schema && best.as_ref().is_none_or(|(bt, _)| t > *bt) {
            best = Some((t, e.path()));
        }
    }
    best.map(|(_, p)| p)
}

/// Put a backup back in place of the library (after a failed migration).
pub fn restore(db: &Path, from: &Path) -> Result<(), String> {
    for p in [wal_of(db), shm_of(db)] {
        let _ = std::fs::remove_file(p);
    }
    std::fs::copy(from, db).map(|_| ()).map_err(|e| format!("restoring {}: {e}", from.display()))
}

// ---- migrating ----------------------------------------------------------------------------

#[derive(Default)]
pub struct MigrateOpts {
    /// Rows per batch for data migrations.
    pub batch: usize,
    /// Tests: stop (as a crash would) after this many batches of a data migration.
    pub stop_after_batches: Option<usize>,
}

#[derive(Debug, Clone)]
pub struct MigrationReport {
    pub from: u32,
    pub to: u32,
    pub backup: Option<PathBuf>,
    pub steps: Vec<String>,
    pub resumed: bool,
}

/// Verify a step: foreign keys, integrity, and the row counts the plan expects.
fn verify(c: &Connection, plan: &Plan, may_change: &[&str]) -> Result<(), String> {
    let mut fk = c.prepare("PRAGMA foreign_key_check").map_err(|e| e.to_string())?;
    let bad: Vec<String> = fk.query_map([], |r| Ok(format!("{} row {}", r.get::<_, String>(0)?, r.get::<_, Option<i64>>(1)?.unwrap_or(-1)))).map_err(|e| e.to_string())?.filter_map(|x| x.ok()).collect();
    if !bad.is_empty() {
        return Err(format!("foreign key check: {} broken references ({})", bad.len(), bad.iter().take(3).cloned().collect::<Vec<_>>().join(", ")));
    }
    let ic: String = c.query_row("PRAGMA quick_check", [], |r| r.get(0)).map_err(|e| e.to_string())?;
    if ic != "ok" {
        return Err(format!("integrity check: {ic}"));
    }
    let now = table_counts(c).map_err(|e| e.to_string())?;
    for (t, n) in &plan.counts {
        // the framework's own bookkeeping changes during every migration
        if may_change.contains(&t.as_str()) || matches!(t.as_str(), "migration_state" | "migration_log" | "library_meta") {
            continue;
        }
        match now.get(t) {
            Some(m) if m == n => {}
            Some(m) => return Err(format!("row count of {t}: {m}, the plan said {n}")),
            None => return Err(format!("table {t} is gone")),
        }
    }
    Ok(())
}

/// Migrate the library at `db` to `build.schema`: backup, then each step, verified, journaled.
pub fn migrate(db: &Path, build: Build, migs: &[Migration], opts: &MigrateOpts) -> Result<MigrationReport, String> {
    let plan = plan(db, build, migs)?;
    if plan.from > build.schema {
        return Err(format!("the library is at schema {}, newer than this build's {}: no downgrade", plan.from, build.schema));
    }
    let mut c = Connection::open(db).map_err(|e| e.to_string())?;
    apply_settings(&c, true).map_err(|e| e.to_string())?;
    let resumed_state: Option<(u32, String)> = c.query_row("SELECT migration, coalesce(backup_id, '') FROM migration_state WHERE done = 0 ORDER BY migration LIMIT 1", [], |r| Ok((r.get(0)?, r.get(1)?))).optional().map_err(|e| e.to_string())?;
    // 1. backup first, always (a resumed run keeps the backup it started with)
    let backup = match &resumed_state {
        Some((_, b)) if !b.is_empty() && Path::new(b).exists() => PathBuf::from(b),
        _ => {
            drop(c);
            let b = backup(db, &format!("before-schema{}", build.schema)).map_err(|e| format!("no migration without a backup: {e}"))?;
            c = Connection::open(db).map_err(|e| e.to_string())?;
            apply_settings(&c, true).map_err(|e| e.to_string())?;
            b
        }
    };
    let mut report = MigrationReport { from: plan.from, to: build.schema, backup: Some(backup.clone()), steps: Vec::new(), resumed: resumed_state.is_some() };
    let log_id: i64 = {
        c.execute("INSERT INTO migration_log(kind, name, from_v, to_v, started, backup_id, result) VALUES ('schema', ?1, ?2, ?3, ?4, ?5, 'running')", params![if report.resumed { "resume" } else { "migrate" }, plan.from, build.schema, now_ms(), backup.to_string_lossy()]).map_err(|e| e.to_string())?;
        c.last_insert_rowid()
    };
    let fail = |c: &Connection, why: String| -> String {
        let _ = c.execute("UPDATE migration_log SET finished = ?1, result = ?2 WHERE id = ?3", params![now_ms(), format!("failed: {why}"), log_id]);
        why
    };
    let todo: Vec<&Migration> = migs.iter().filter(|m| (m.to > plan.from && m.to <= build.schema) || resumed_state.as_ref().is_some_and(|(r, _)| *r == m.to)).collect();
    let mut stopped = false;
    // counts to verify against are taken again before each step (an earlier step may change rows)
    for m in todo {
        let before = Plan { counts: table_counts(&c).map_err(|e| fail(&c, e.to_string()))?, ..plan.clone() };
        match &m.step {
            Step::Sql(sql) => {
                // 2. a schema step in one transaction, verified before commit
                let tx = c.transaction_with_behavior(TransactionBehavior::Immediate).map_err(|e| e.to_string())?;
                let r = tx.execute_batch(sql).map_err(|e| format!("migration {} ({}): {e}", m.to, m.name)).and_then(|_| {
                    set_versions(&tx, m).map_err(|e| e.to_string())?;
                    verify(&tx, &before, m.changes_rows).map_err(|e| format!("migration {} ({}) did not verify: {e}", m.to, m.name))
                });
                match r {
                    Ok(()) => tx.commit().map_err(|e| e.to_string())?,
                    Err(e) => {
                        drop(tx); // rolled back: the library is as it was
                        return Err(fail(&c, format!("{e}; rolled back, nothing changed")));
                    }
                }
                report.steps.push(format!("{}: {} (schema)", m.to, m.name));
            }
            Step::Data { batch, check, .. } => {
                // 3. a data step in resumable batches
                let mut last: i64 = c.query_row("SELECT last_key FROM migration_state WHERE migration = ?1", [m.to], |r| r.get(0)).optional().map_err(|e| e.to_string())?.unwrap_or(i64::MIN);
                if last == i64::MIN {
                    c.execute("INSERT INTO migration_state(migration, last_key, done, started, backup_id) VALUES (?1, ?2, 0, ?3, ?4)", params![m.to, i64::MIN, now_ms(), backup.to_string_lossy()]).map_err(|e| e.to_string())?;
                }
                let mut n = 0usize;
                loop {
                    if opts.stop_after_batches.is_some_and(|k| n >= k) {
                        stopped = true;
                        break;
                    }
                    let tx = c.transaction_with_behavior(TransactionBehavior::Immediate).map_err(|e| e.to_string())?;
                    let got = batch(&tx, last, opts.batch.max(1)).map_err(|e| format!("migration {} batch after {last}: {e}", m.to));
                    match got {
                        Ok(Some(k)) => {
                            tx.execute("UPDATE migration_state SET last_key = ?1 WHERE migration = ?2", params![k, m.to]).map_err(|e| e.to_string())?;
                            tx.commit().map_err(|e| e.to_string())?;
                            last = k;
                            n += 1;
                        }
                        Ok(None) => {
                            drop(tx);
                            break;
                        }
                        Err(e) => {
                            drop(tx);
                            return Err(fail(&c, format!("{e}; the batches done so far stay, and the next open continues")));
                        }
                    }
                }
                if stopped {
                    let _ = c.execute("UPDATE migration_log SET finished = ?1, result = 'stopped' WHERE id = ?2", params![now_ms(), log_id]);
                    return Err(format!("migration {} stopped after {n} batches; the next open continues from row {last}", m.to));
                }
                // 4. verify the whole step; a failure restores the backup
                let mut why = verify(&c, &before, m.changes_rows).err();
                if why.is_none() {
                    if let Some(ch) = check {
                        why = ch(&c).err();
                    }
                }
                if let Some(w) = why {
                    let msg = format!("migration {} ({}) did not verify: {w}", m.to, m.name);
                    drop(c);
                    restore(db, &backup)?;
                    let c2 = Connection::open(db).map_err(|e| e.to_string())?;
                    let _ = c2.execute("INSERT INTO migration_log(kind, name, from_v, to_v, started, finished, result, backup_id) VALUES ('schema', 'migrate', ?1, ?2, ?3, ?3, ?4, ?5)", params![plan.from, build.schema, now_ms(), format!("rolled_back: {msg}; the library was restored from its backup"), backup.to_string_lossy()]);
                    return Err(format!("{msg}; the library was restored from its backup {}", backup.display()));
                }
                let tx = c.transaction_with_behavior(TransactionBehavior::Immediate).map_err(|e| e.to_string())?;
                set_versions(&tx, m).map_err(|e| e.to_string())?;
                tx.execute("UPDATE migration_state SET done = 1 WHERE migration = ?1", [m.to]).map_err(|e| e.to_string())?;
                tx.commit().map_err(|e| e.to_string())?;
                report.steps.push(format!("{}: {} (data, {n} batches{})", m.to, m.name, if report.resumed { ", resumed" } else { "" }));
            }
        }
    }
    c.execute("UPDATE migration_log SET finished = ?1, result = ?2 WHERE id = ?3", params![now_ms(), if report.resumed { "ok (resumed)" } else { "ok" }, log_id]).map_err(|e| e.to_string())?;
    meta_set(&c, "build", build.id).map_err(|e| e.to_string())?;
    Ok(report)
}

fn set_versions(tx: &Connection, m: &Migration) -> rusqlite::Result<()> {
    meta_set(tx, "schema", &m.to.to_string())?;
    tx.pragma_update(None, "user_version", m.to)?;
    for (k, v) in [("writer_min", m.writer_min), ("reader_min", m.reader_min)] {
        if let Some(v) = v {
            if v > meta_u32(tx, k) {
                meta_set(tx, k, &v.to_string())?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;

// ---- blob content (schema 3) --------------------------------------------------------------

/// zstd level used when a blob is stored compressed.
pub const ZSTD_LEVEL: i32 = 3;

/// Store the bytes of a blob inside the library: the `blob` row (hash = BLAKE3 of the PLAIN bytes, size =
/// the plain size) and its `blob_content` row (`enc` 0 = as they are, 1 = zstd). With `compress` the bytes
/// are compressed; if that does not make them smaller they are stored plain. Returns the hash. A blob
/// already stored is left as it is.
pub fn put_blob_content(c: &Connection, kind: &str, plain: &[u8], compress: bool, rev: i64, now: i64) -> Result<[u8; 32], String> {
    let hash = *blake3::hash(plain).as_bytes();
    let e = |x: rusqlite::Error| x.to_string();
    c.execute("INSERT OR IGNORE INTO blob(hash, kind, size, first_seen, rev) VALUES (?1, ?2, ?3, ?4, ?5)", params![&hash[..], kind, plain.len() as i64, now, rev]).map_err(e)?;
    let packed = if compress { Some(zstd::bulk::compress(plain, ZSTD_LEVEL).map_err(|x| x.to_string())?).filter(|z| z.len() < plain.len()) } else { None };
    match &packed {
        Some(z) => c.execute("INSERT OR IGNORE INTO blob_content(hash, enc, data) VALUES (?1, 1, ?2)", params![&hash[..], z]),
        None => c.execute("INSERT OR IGNORE INTO blob_content(hash, enc, data) VALUES (?1, 0, ?2)", params![&hash[..], plain]),
    }
    .map_err(e)?;
    Ok(hash)
}

/// The PLAIN bytes of a blob stored in the library, whichever way they were stored; checked against the
/// hash. `None` when the library holds no content for it (a blob kept as a file in the blobs folder).
pub fn get_blob_content(c: &Connection, hash: &[u8]) -> Result<Option<Vec<u8>>, String> {
    let row: Option<(i64, Vec<u8>, i64)> = c
        .query_row("SELECT bc.enc, bc.data, b.size FROM blob_content bc JOIN blob b ON b.hash = bc.hash WHERE bc.hash = ?1", [hash], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .optional()
        .map_err(|x| x.to_string())?;
    let Some((enc, data, size)) = row else { return Ok(None) };
    let plain = match enc {
        0 => data,
        1 => zstd::bulk::decompress(&data, size.max(0) as usize).map_err(|x| format!("blob {}: {x}", hex(hash)))?,
        n => return Err(format!("blob {}: unknown encoding {n} (a newer Crate wrote it)", hex(hash))),
    };
    if plain.len() as i64 != size || blake3::hash(&plain).as_bytes()[..] != hash[..] {
        return Err(format!("blob {} does not match its hash", hex(hash)));
    }
    Ok(Some(plain))
}
