//! T2: the shared library service (design: planning `crate-library-service-design-2026-11-25.md`).
//!
//! One owner thread holds the only read-write connection and runs every write, one request at a
//! time, from three queues in strict order gig, prep, background (a write batch is at most
//! `BATCH` rows; between batches the gig queue is looked at again). Two reader threads hold
//! read-only connections, so a search never waits behind a write and a write never waits behind a
//! search. The audio thread never calls the service.
//!
//! In performance mode the service itself routes a gig write to `session.db` and refuses every
//! prep or background write; `crate.db` is not written at all. Synthetic data only in the tests.

pub mod api;
mod import;
mod edit;
mod query;
mod relink;
mod state;
mod tags;
mod undo;
pub use undo::{column, current_text, esc, typed, undo_import_on, ColType, UndoReport};
pub use query::parse_query;
pub use import::{path_key, ImportSaved};
use crate_schema as cs;
use rusqlite::{params, Connection, OpenFlags, OptionalExtension};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{channel, sync_channel, Receiver, Sender, SyncSender};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Rows per write batch (C1: about 50, under 25 ms).
pub const BATCH: usize = 50;
const READERS: usize = 2;

/// Who is calling (CR 1.3). The rank decides the queue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Gig,
    Prep,
    Background,
}

impl Role {
    fn rank(self) -> usize {
        match self {
            Role::Gig => 0,
            Role::Prep => 1,
            Role::Background => 2,
        }
    }

    /// SQLite busy_timeout per caller role: Gig never blocks (50 ms -> session fallback), Prep gets 5 s, Background gets 250 ms.
    pub fn busy_timeout(self) -> Duration {
        match self {
            Role::Gig => Duration::from_millis(50),
            Role::Prep => Duration::from_millis(5000),
            Role::Background => Duration::from_millis(250),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WriteTarget {
    Library,
    SessionJournal,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ErrorCode {
    /// Performance mode: the library is read-only for everyone but the gig journal.
    PerformanceMode,
    /// SQLite busy / locked beyond the caller's role timeout.
    Busy,
    Closed,
    NotFound,
    Conflict { current_rev: i64 },
    Storage(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refused {
    pub code: ErrorCode,
    pub plain: String,
}

fn refused(code: ErrorCode, plain: &str) -> Refused {
    Refused { code, plain: plain.to_string() }
}

fn is_busy_err(e: &rusqlite::Error) -> bool {
    matches!(
        e,
        rusqlite::Error::SqliteFailure(f, _)
            if matches!(f.code, rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked)
    )
}

fn storage_or_busy(e: rusqlite::Error) -> Refused {
    if is_busy_err(&e) {
        refused(ErrorCode::Busy, "The library database is busy right now.")
    } else {
        storage(e)
    }
}

fn storage(e: impl std::fmt::Display) -> Refused {
    refused(ErrorCode::Storage(e.to_string()), "The library could not be written; nothing was changed.")
}

#[derive(Clone, Debug)]
pub struct NewRecord {
    /// A stable id; None makes a new one.
    pub uid: Option<[u8; 16]>,
    pub title: String,
    pub artist: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Saved {
    pub rev: i64,
    pub to: WriteTarget,
    /// Records written (for a batch insert).
    pub count: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RecordView {
    pub uid: [u8; 16],
    pub title: String,
    pub artist: String,
    pub rev: i64,
    pub cues: usize,
    pub plays: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Status {
    pub rev: i64,
    pub schema: u32,
    pub performance_mode: bool,
    pub data_version: i64,
    pub records: i64,
    pub library_path: PathBuf,
    /// hook batches over `SLOW_BATCH_MS` (a gig request waited that long behind one), and the longest
    pub slow_batches: u64,
    pub max_batch_ms: u64,
}

/// What a hook batch says after it ran.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Progress {
    More,
    Done,
}

/// One batch of a hook write: the transaction is the service's, committed after the closure
/// returns `Ok` (the closure writes at most `BATCH` rows per call) and dropped, so rolled back, on
/// `Err`. All `rev` numbers must come from `next_rev` (grid, playlist and item edits too).
pub struct BatchTx<'a> {
    tx: &'a rusqlite::Transaction<'a>,
}

impl BatchTx<'_> {
    pub fn tx(&self) -> &rusqlite::Transaction<'_> {
        self.tx
    }
    pub fn next_rev(&self) -> Result<i64, Refused> {
        cs::next_rev(self.tx).map_err(storage)
    }
}

type Hook = Box<dyn FnMut(&BatchTx) -> Result<Progress, Refused> + Send>;

/// Two memory cues of one song closer than 5 ms are one cue: a new one replaces the old.
pub const MEMORY_CUE_WINDOW_MS: i64 = 5;

/// A hook batch that holds the owner thread longer than this counts as slow in `Status`.
pub const SLOW_BATCH_MS: u64 = 25;

/// During a hook run: a passive checkpoint every this many batches (when no gig request waits).
const CHECKPOINT_EVERY: usize = 200;
/// A run of fewer batches than this (an edit, a playlist create) needs no checkpoint at its end.
const CHECKPOINT_MIN_BATCHES: usize = 20;
/// The library's normal automatic checkpoint size (c4 apply_settings: 1000 pages).
const AUTOCHECKPOINT_PAGES: i64 = 1000;

/// Songs per import batch: about 15 rows each, so one batch stays near 10 ms and a gig request
/// never waits behind more than that. Callers may pass any number of songs; the split is here.
pub const IMPORT_BATCH: usize = 10;

/// What a FoldIn did: journal rows laid into the library.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Folded {
    pub plays: usize,
    pub cues: usize,
    /// a journal cue older than the library's own cue for that slot: the library's stays
    pub conflicts: usize,
    /// a journal row for a song that is no longer in the library (dropped, counted)
    pub missing: usize,
}

type Reply<T> = SyncSender<Result<T, Refused>>;

enum Write {
    InsertRecords(Role, Vec<NewRecord>, Reply<Saved>),
    AddPlay { role: Role, record: [u8; 16], deck: String, reply: Reply<Saved> },
    SaveCue { role: Role, record: [u8; 16], slot: i64, pos_frames: i64, if_rev: Option<i64>, reply: Reply<Saved> },
    SetPerformanceMode(bool, Reply<()>),
    FoldIn(Reply<Folded>),
    Run(Role, Hook, Reply<Saved>),
    MemoryCue { role: Role, record: [u8; 16], pos_frames: i64, sample_rate: u32, reply: Reply<Saved> },
    Hold(Duration, Sender<()>),
    Close(Reply<()>),
}

enum Read {
    Get([u8; 16], Reply<RecordView>),
    Status(Reply<Status>),
    Backup(PathBuf, Reply<PathBuf>),
    FindPath(String, Reply<Option<api::Uid>>),
    PlaylistTree(Reply<Vec<api::PlaylistNode>>),
    GetCues(api::Uid, Reply<Vec<api::CueView>>),
    GetGrid(api::Uid, Reply<Option<api::GridView>>),
    ListRuns(Reply<Vec<api::ImportRunView>>),
    TagTree(Reply<Vec<api::TagGroupView>>),
    GetTags(api::Uid, Reply<Vec<api::TagRef>>),
    List(api::ListQuery, Reply<api::Page>),
    Count(api::Filter, Reply<u64>),
    ValueCounts(api::Column, api::Filter, usize, Reply<Vec<api::ValueCount>>),
    PlaylistPage(i64, Option<api::Cursor>, usize, api::ColumnSet, Reply<api::Page>),
    Stop,
}

struct Queues {
    q: [VecDeque<Write>; 3],
}

struct Shared {
    db_path: PathBuf,
    m: Mutex<Queues>,
    cv: Condvar,
    closed: AtomicBool,
    perf: AtomicBool,
    /// hook batches that held the owner thread longer than SLOW_BATCH_MS, and the longest one
    slow_batches: AtomicU64,
    max_batch_ms: AtomicU64,
}

/// Active `PRAGMA data_version` change subscription; drops its background watcher cleanly when dropped.
pub struct Subscription {
    stop: Arc<AtomicBool>,
    focused: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
}

impl Subscription {
    /// Hint whether the UI is active (250 ms polling) or idle/unfocused (1000 ms polling).
    pub fn set_focused(&self, focused: bool) {
        self.focused.store(focused, Ordering::Relaxed);
    }

    pub fn stop(mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

impl Drop for Subscription {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

/// What callers hold: cloneable, only sends messages.
#[derive(Clone)]
pub struct LibraryHandle {
    shared: Arc<Shared>,
    read_tx: Sender<Read>,
}

pub struct LibraryService {
    owner: Option<JoinHandle<()>>,
    readers: Vec<JoinHandle<()>>,
}

fn open_reader(db: &Path) -> rusqlite::Result<Connection> {
    let c = Connection::open_with_flags(db, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
    cs::apply_settings(&c, false)?;
    c.pragma_update(None, "query_only", true)?;
    let _ = c.pragma_update(None, "cache_size", -65536);
    let _ = c.pragma_update(None, "mmap_size", 268_435_456i64);
    combine_query::compile::register(&c)?;
    Ok(c)
}

fn open_session(path: &Path, start_rev: i64) -> rusqlite::Result<Connection> {
    let c = Connection::open(path)?;
    c.pragma_update(None, "journal_mode", "WAL")?;
    c.pragma_update(None, "synchronous", "NORMAL")?;
    c.execute_batch(
        "CREATE TABLE IF NOT EXISTS session_meta(k TEXT PRIMARY KEY, v TEXT);
         CREATE TABLE IF NOT EXISTS session_play(uid BLOB PRIMARY KEY, record_uid BLOB NOT NULL, played_at INTEGER NOT NULL, deck TEXT);
         CREATE TABLE IF NOT EXISTS session_cue(uid BLOB PRIMARY KEY, record_uid BLOB NOT NULL, slot INTEGER NOT NULL, pos_frames INTEGER NOT NULL, written_at INTEGER NOT NULL);",
    )?;
    c.execute("INSERT OR IGNORE INTO session_meta(k, v) VALUES ('start_rev', ?1)", [start_rev.to_string()])?;
    Ok(c)
}

/// Recover any orphaned WAL frames on an existing database before `c4-crate-schema`'s read-only header check (`Q-62`).
fn recover_wal_before_open(db: &Path) {
    let Ok(meta) = std::fs::metadata(db) else { return };
    if meta.len() == 0 {
        return;
    }
    let mut wal_os = db.as_os_str().to_os_string();
    wal_os.push("-wal");
    let wal = PathBuf::from(wal_os);
    if !wal.exists() {
        return;
    }
    if let Ok(c) = Connection::open(db) {
        let _ = c.busy_timeout(Duration::from_millis(5000));
        let _ = c.query_row("SELECT count(*) FROM sqlite_master", [], |r| r.get::<_, i64>(0));
        let _ = c.query_row("PRAGMA wal_checkpoint(PASSIVE)", [], |_| Ok(()));
    }
}

impl LibraryService {
    /// Open (or create and migrate) the library at `db`; `session` is where gig writes go in
    /// performance mode. Returns the service (to wait for its end) and the handle.
    pub fn start(db: &Path, session: &Path) -> Result<(LibraryService, LibraryHandle), Refused> {
        recover_wal_before_open(db);
        let lib = cs::open(db).map_err(|e| storage(format!("{e:?}")))?;
        let conn = lib.conn;
        let shared = Arc::new(Shared {
            db_path: db.to_path_buf(),
            m: Mutex::new(Queues { q: [VecDeque::new(), VecDeque::new(), VecDeque::new()] }),
            cv: Condvar::new(),
            closed: AtomicBool::new(false),
            perf: AtomicBool::new(false),
            slow_batches: AtomicU64::new(0),
            max_batch_ms: AtomicU64::new(0),
        });
        let (read_tx, read_rx) = channel::<Read>();
        let read_rx = Arc::new(Mutex::new(read_rx));
        let mut readers = Vec::new();
        for _ in 0..READERS {
            let (rx, dbp, sh) = (read_rx.clone(), db.to_path_buf(), shared.clone());
            let sess = session.to_path_buf();
            let c = open_reader(db).map_err(storage)?;
            readers.push(std::thread::spawn(move || reader_loop(c, rx, sh, dbp, sess)));
        }
        let (sh, sess) = (shared.clone(), session.to_path_buf());
        let rtx = read_tx.clone();
        let owner = std::thread::spawn(move || Owner { conn, shared: sh, session_path: sess, session: None, read_tx: rtx }.run());
        Ok((LibraryService { owner: Some(owner), readers }, LibraryHandle { shared, read_tx }))
    }

    /// Wait for the threads (after `close` on a handle).
    pub fn join(mut self) {
        if let Some(o) = self.owner.take() {
            let _ = o.join();
        }
        for r in self.readers.drain(..) {
            let _ = r.join();
        }
    }
}

// ---- the owner ----------------------------------------------------------------------------

struct Owner {
    conn: Connection,
    shared: Arc<Shared>,
    session_path: PathBuf,
    session: Option<Connection>,
    read_tx: Sender<Read>,
}

impl Owner {
    fn run(mut self) {
        loop {
            let job = {
                let mut g = self.shared.m.lock().unwrap();
                loop {
                    if let Some(j) = (0..3).find_map(|r| g.q[r].pop_front()) {
                        break j;
                    }
                    g = self.shared.cv.wait(g).unwrap();
                }
            };
            if self.handle(job) {
                break;
            }
        }
        let _ = self.conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()));
        drop(self.session.take());
        drop(self.conn);
        for _ in 0..READERS {
            let _ = self.read_tx.send(Read::Stop);
        }
    }

    /// True when the service ends.
    fn handle(&mut self, job: Write) -> bool {
        match job {
            Write::Close(reply) => {
                self.shared.closed.store(true, Ordering::SeqCst);
                // anything still queued is refused, nothing is lost silently
                let rest: Vec<Write> = {
                    let mut g = self.shared.m.lock().unwrap();
                    g.q.iter_mut().flat_map(|q| q.drain(..)).collect()
                };
                for w in rest {
                    self.refuse(w, ErrorCode::Closed, "The library is closed.");
                }
                let _ = reply.send(Ok(()));
                return true;
            }
            Write::FoldIn(reply) => {
                let _ = self.conn.busy_timeout(Role::Prep.busy_timeout());
                let r = self.fold_in();
                let _ = reply.send(r);
            }
            Write::Run(role, mut f, reply) => {
                let _ = self.conn.busy_timeout(role.busy_timeout());
                let r = self.run_hook(&mut f);
                let _ = reply.send(r);
            }
            Write::MemoryCue { role, record, pos_frames, sample_rate, reply } => {
                let _ = self.conn.busy_timeout(role.busy_timeout());
                let _ = reply.send(self.memory_cue(record, pos_frames, sample_rate));
            }
            Write::Hold(d, done) => {
                std::thread::sleep(d);
                let _ = done.send(());
            }
            Write::SetPerformanceMode(on, reply) => {
                let _ = self.conn.busy_timeout(Role::Gig.busy_timeout());
                let r = self.set_mode(on);
                let _ = reply.send(r);
            }
            Write::InsertRecords(role, recs, reply) => {
                let _ = self.conn.busy_timeout(role.busy_timeout());
                let r = self.insert_records(recs);
                let _ = reply.send(r);
            }
            Write::AddPlay { role, record, deck, reply } => {
                let _ = self.conn.busy_timeout(role.busy_timeout());
                let _ = reply.send(self.add_play(role, record, &deck));
            }
            Write::SaveCue { role, record, slot, pos_frames, if_rev, reply } => {
                let _ = self.conn.busy_timeout(role.busy_timeout());
                let _ = reply.send(self.save_cue(role, record, slot, pos_frames, if_rev));
            }
        }
        false
    }

    fn refuse(&self, w: Write, code: ErrorCode, plain: &str) {
        match w {
            Write::InsertRecords(_, _, r) => {
                let _ = r.send(Err(refused(code, plain)));
            }
            Write::AddPlay { reply, .. } | Write::SaveCue { reply, .. } => {
                let _ = reply.send(Err(refused(code, plain)));
            }
            Write::SetPerformanceMode(_, r) | Write::Close(r) => {
                let _ = r.send(Err(refused(code, plain)));
            }
            Write::FoldIn(r) => {
                let _ = r.send(Err(refused(code, plain)));
            }
            Write::Run(_, _, r) | Write::MemoryCue { reply: r, .. } => {
                let _ = r.send(Err(refused(code, plain)));
            }
            Write::Hold(_, d) => {
                let _ = d.send(());
            }
        }
    }

    fn ensure_session(&mut self) -> Result<&Connection, Refused> {
        if self.session.is_none() {
            let start = self.rev();
            self.session = Some(open_session(&self.session_path, start).map_err(storage)?);
        }
        self.session.as_ref().ok_or_else(|| storage("no session journal"))
    }

    fn rev(&self) -> i64 {
        cs::meta_get(&self.conn, "rev").ok().flatten().and_then(|v| v.parse().ok()).unwrap_or(0)
    }

    fn set_mode(&mut self, on: bool) -> Result<(), Refused> {
        if on {
            let start = self.rev();
            self.session = Some(open_session(&self.session_path, start).map_err(storage)?);
        } else {
            self.session = None;
        }
        self.shared.perf.store(on, Ordering::SeqCst);
        Ok(())
    }

    /// Run any gig request that arrived while a prep or background batch was running.
    fn run_gig_now(&mut self) {
        loop {
            let j = self.shared.m.lock().unwrap().q[0].pop_front();
            match j {
                Some(j) => {
                    if self.handle(j) {
                        // a close from the gig rank during a batch: the caller will find the flag set
                        return;
                    }
                }
                None => return,
            }
        }
    }

    fn record_id(&self, uid: &[u8; 16]) -> Result<i64, Refused> {
        self.conn
            .query_row("SELECT id FROM record WHERE uid = ?1", [&uid[..]], |r| r.get(0))
            .optional()
            .map_err(storage)?
            .ok_or_else(|| refused(ErrorCode::NotFound, "That song is not in the library."))
    }

    fn insert_records(&mut self, recs: Vec<NewRecord>) -> Result<Saved, Refused> {
        if self.shared.perf.load(Ordering::SeqCst) {
            return Err(refused(ErrorCode::PerformanceMode, "Performance mode: the library is read-only."));
        }
        let mut done = 0;
        let mut last = self.rev();
        for chunk in recs.chunks(BATCH) {
            let tx = self.conn.transaction().map_err(storage)?;
            let mut rev = last;
            for r in chunk {
                rev = cs::next_rev(&tx).map_err(storage)?;
                let t = cs::now_ms();
                let uid = r.uid.unwrap_or_else(cs::new_uid);
                tx.execute(
                    "INSERT INTO record(uid, title, artist, created_at, modified_at, rev, first_imported) VALUES (?1, ?2, ?3, ?4, ?4, ?5, ?4)",
                    params![&uid[..], r.title, r.artist, t, rev],
                )
                .map_err(storage)?; // a failure drops the transaction: the batch is whole or absent
            }
            tx.commit().map_err(storage)?;
            done += chunk.len();
            last = rev;
            self.run_gig_now(); // a gig request never waits for more than one batch
        }
        Ok(Saved { rev: last, to: WriteTarget::Library, count: done })
    }

    /// A hook write (prep or background; refused in performance mode): the closure is called
    /// again and again, each call one transaction that is whole or absent, and between calls a
    /// gig request runs. An `Err` rolls back only the batch it came from.
    fn run_hook(&mut self, f: &mut Hook) -> Result<Saved, Refused> {
        if self.shared.perf.load(Ordering::SeqCst) {
            return Err(refused(ErrorCode::PerformanceMode, "Performance mode: the library is read-only."));
        }
        // SQLite's automatic checkpoint can fire inside a commit and hold the owner thread for
        // tens of ms (measured: it caused ~90 % of the batches over 25 ms). For the length of a
        // hook run it is off; one passive checkpoint is done in an idle gap every
        // CHECKPOINT_EVERY batches and one at the end. The setting is put back on EVERY way out.
        let _ = self.conn.pragma_update(None, "wal_autocheckpoint", 0);
        let r = self.run_hook_batches(f);
        let _ = self.conn.pragma_update(None, "wal_autocheckpoint", AUTOCHECKPOINT_PAGES);
        if matches!(&r, Ok(s) if s.count >= CHECKPOINT_MIN_BATCHES) {
            let _ = self.conn.query_row("PRAGMA wal_checkpoint(PASSIVE)", [], |_| Ok(()));
        }
        r
    }

    fn run_hook_batches(&mut self, f: &mut Hook) -> Result<Saved, Refused> {
        let mut batches = 0;
        loop {
            let t0 = Instant::now();
            let tx = self.conn.transaction().map_err(storage)?;
            let p = f(&BatchTx { tx: &tx })?; // an Err drops tx: this batch is absent
            tx.commit().map_err(storage)?;
            let ms = t0.elapsed().as_millis() as u64;
            self.shared.max_batch_ms.fetch_max(ms, Ordering::SeqCst);
            if ms > SLOW_BATCH_MS {
                self.shared.slow_batches.fetch_add(1, Ordering::SeqCst);
            }
            batches += 1;
            self.run_gig_now();
            if self.shared.closed.load(Ordering::SeqCst) {
                return Err(refused(ErrorCode::Closed, "The library is closed."));
            }
            if p == Progress::Done {
                return Ok(Saved { rev: self.rev(), to: WriteTarget::Library, count: batches });
            }
            // keep the WAL bounded on a long run: a passive checkpoint, only when no gig request waits
            if batches % CHECKPOINT_EVERY == 0 && self.shared.m.lock().unwrap().q[0].is_empty() {
                let _ = self.conn.query_row("PRAGMA wal_checkpoint(PASSIVE)", [], |_| Ok(()));
            }
        }
    }

    /// A memory cue (kind 'cue', bank 'memory', no slot) replaces any memory cue of the same song
    /// within `MEMORY_CUE_WINDOW_MS`.
    fn memory_cue(&mut self, record: [u8; 16], pos: i64, rate: u32) -> Result<Saved, Refused> {
        if self.shared.perf.load(Ordering::SeqCst) {
            return Err(refused(ErrorCode::PerformanceMode, "Performance mode: the library is read-only."));
        }
        let window = (rate as i64 * MEMORY_CUE_WINDOW_MS) / 1000;
        let id = self.record_id(&record)?;
        let tx = self.conn.transaction().map_err(storage)?;
        let rev = cs::next_rev(&tx).map_err(storage)?;
        let t = cs::now_ms();
        tx.execute("DELETE FROM cue WHERE record = ?1 AND bank = 'memory' AND abs(pos_frames - ?2) <= ?3", params![id, pos, window]).map_err(storage)?;
        tx.execute(
            "INSERT INTO cue(uid, record, kind, bank, slot, pos_frames, name, modified_at, rev) VALUES (?1, ?2, 'cue', 'memory', NULL, ?3, '', ?4, ?5)",
            params![&cs::new_uid()[..], id, pos, t, rev],
        )
        .map_err(storage)?;
        tx.execute("UPDATE record SET rev = ?1, modified_at = ?2 WHERE id = ?3", params![rev, t, id]).map_err(storage)?;
        tx.commit().map_err(storage)?;
        Ok(Saved { rev, to: WriteTarget::Library, count: 1 })
    }

    fn add_play(&mut self, role: Role, record: [u8; 16], deck: &str) -> Result<Saved, Refused> {
        if self.shared.perf.load(Ordering::SeqCst) {
            if role != Role::Gig {
                return Err(refused(ErrorCode::PerformanceMode, "Performance mode: the library is read-only."));
            }
            let s = self.session.as_ref().ok_or_else(|| storage("no session journal"))?;
            s.execute(
                "INSERT INTO session_play(uid, record_uid, played_at, deck) VALUES (?1, ?2, ?3, ?4)",
                params![&cs::new_uid()[..], &record[..], cs::now_ms(), deck],
            )
            .map_err(storage)?;
            return Ok(Saved { rev: 0, to: WriteTarget::SessionJournal, count: 1 });
        }
        let mut try_lib = || -> Result<Saved, Refused> {
            let id = self.conn
                .query_row("SELECT id FROM record WHERE uid = ?1", [&record[..]], |r| r.get::<_, i64>(0))
                .optional()
                .map_err(storage_or_busy)?
                .ok_or_else(|| refused(ErrorCode::NotFound, "That song is not in the library."))?;
            let tx = self.conn.transaction().map_err(storage_or_busy)?;
            let rev = cs::next_rev(&tx).map_err(storage_or_busy)?;
            tx.execute(
                "INSERT INTO play(uid, record, played_at, deck, rev) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![&cs::new_uid()[..], id, cs::now_ms(), deck, rev],
            )
            .map_err(storage_or_busy)?;
            tx.commit().map_err(storage_or_busy)?;
            Ok(Saved { rev, to: WriteTarget::Library, count: 1 })
        };
        match try_lib() {
            Ok(s) => Ok(s),
            Err(e) if e.code == ErrorCode::Busy && role == Role::Gig => {
                // Gig never blocks: spill into the session journal if an external lock outlasted 50 ms
                let s = self.ensure_session()?;
                s.execute(
                    "INSERT INTO session_play(uid, record_uid, played_at, deck) VALUES (?1, ?2, ?3, ?4)",
                    params![&cs::new_uid()[..], &record[..], cs::now_ms(), deck],
                )
                .map_err(storage)?;
                Ok(Saved { rev: 0, to: WriteTarget::SessionJournal, count: 1 })
            }
            Err(e) => Err(e),
        }
    }

    fn save_cue(&mut self, role: Role, record: [u8; 16], slot: i64, pos: i64, if_rev: Option<i64>) -> Result<Saved, Refused> {
        if self.shared.perf.load(Ordering::SeqCst) {
            if role != Role::Gig {
                return Err(refused(ErrorCode::PerformanceMode, "Performance mode: the library is read-only."));
            }
            let s = self.session.as_ref().ok_or_else(|| storage("no session journal"))?;
            s.execute(
                "INSERT INTO session_cue(uid, record_uid, slot, pos_frames, written_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![&cs::new_uid()[..], &record[..], slot, pos, cs::now_ms()],
            )
            .map_err(storage)?;
            return Ok(Saved { rev: 0, to: WriteTarget::SessionJournal, count: 1 });
        }
        let mut try_lib = || -> Result<Saved, Refused> {
            let id = self.conn
                .query_row("SELECT id FROM record WHERE uid = ?1", [&record[..]], |r| r.get::<_, i64>(0))
                .optional()
                .map_err(storage_or_busy)?
                .ok_or_else(|| refused(ErrorCode::NotFound, "That song is not in the library."))?;
            let tx = self.conn.transaction().map_err(storage_or_busy)?;
            let cur: i64 = tx.query_row("SELECT rev FROM record WHERE id = ?1", [id], |r| r.get(0)).map_err(storage_or_busy)?;
            if let Some(want) = if_rev {
                if want != cur {
                    return Err(refused(ErrorCode::Conflict { current_rev: cur }, "This song changed since you read it."));
                }
            }
            let rev = cs::next_rev(&tx).map_err(storage_or_busy)?;
            let t = cs::now_ms();
            tx.execute("DELETE FROM cue WHERE record = ?1 AND kind = 'hot' AND slot = ?2", params![id, slot]).map_err(storage_or_busy)?;
            tx.execute(
                "INSERT INTO cue(uid, record, kind, bank, slot, pos_frames, name, modified_at, rev) VALUES (?1, ?2, 'hot', 'hot', ?3, ?4, '', ?5, ?6)",
                params![&cs::new_uid()[..], id, slot, pos, t, rev],
            )
            .map_err(storage_or_busy)?;
            tx.execute("UPDATE record SET rev = ?1, modified_at = ?2 WHERE id = ?3", params![rev, t, id]).map_err(storage_or_busy)?;
            tx.commit().map_err(storage_or_busy)?;
            Ok(Saved { rev, to: WriteTarget::Library, count: 1 })
        };
        match try_lib() {
            Ok(s) => Ok(s),
            Err(e) if e.code == ErrorCode::Busy && role == Role::Gig => {
                // Gig never blocks: spill into the session journal if an external lock outlasted 50 ms
                let s = self.ensure_session()?;
                s.execute(
                    "INSERT INTO session_cue(uid, record_uid, slot, pos_frames, written_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![&cs::new_uid()[..], &record[..], slot, pos, cs::now_ms()],
                )
                .map_err(storage)?;
                Ok(Saved { rev: 0, to: WriteTarget::SessionJournal, count: 1 })
            }
            Err(e) => Err(e),
        }
    }

    /// FoldIn (after a gig): lay the session journal into the library, a batch at a time, whole
    /// or absent each, then drop the folded journal rows. Safe to run twice and to be killed at any
    /// point: a play keeps the journal row's own uid (merging twice is safe) and a cue whose uid is
    /// already there counts as done. Conflict rule: a library cue for the same song and slot that
    /// was changed after the journal cue was written stays; the journal cue is dropped and counted.
    fn fold_in(&mut self) -> Result<Folded, Refused> {
        if self.shared.perf.load(Ordering::SeqCst) {
            return Err(refused(ErrorCode::PerformanceMode, "Performance mode: the library is read-only."));
        }
        let mut out = Folded::default();
        if !self.session_path.exists() {
            return Ok(out);
        }
        let sc = Connection::open(&self.session_path).map_err(storage)?;
        type PlayRow = (Vec<u8>, Vec<u8>, i64, Option<String>);
        type CueRow = (Vec<u8>, Vec<u8>, i64, i64, i64);
        let plays: Vec<PlayRow> = {
            let mut st = sc.prepare("SELECT uid, record_uid, played_at, deck FROM session_play ORDER BY played_at").map_err(storage)?;
            let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).map_err(storage)?;
            rows.collect::<Result<_, _>>().map_err(storage)?
        };
        let cues: Vec<CueRow> = {
            let mut st = sc.prepare("SELECT uid, record_uid, slot, pos_frames, written_at FROM session_cue ORDER BY written_at").map_err(storage)?;
            let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))).map_err(storage)?;
            rows.collect::<Result<_, _>>().map_err(storage)?
        };
        for chunk in plays.chunks(BATCH) {
            let tx = self.conn.transaction().map_err(storage)?;
            let (mut done, mut missing) = (0, 0);
            for (uid, rec, at, deck) in chunk {
                let id: Option<i64> = tx.query_row("SELECT id FROM record WHERE uid = ?1", [rec], |r| r.get(0)).optional().map_err(storage)?;
                match id {
                    None => missing += 1,
                    Some(id) => {
                        let rev = cs::next_rev(&tx).map_err(storage)?;
                        let n = tx.execute("INSERT OR IGNORE INTO play(uid, record, played_at, deck, rev) VALUES (?1, ?2, ?3, ?4, ?5)", params![uid, id, at, deck, rev]).map_err(storage)?;
                        done += n;
                    }
                }
            }
            tx.commit().map_err(storage)?;
            for (uid, ..) in chunk {
                sc.execute("DELETE FROM session_play WHERE uid = ?1", [uid]).map_err(storage)?;
            }
            out.plays += done;
            out.missing += missing;
            self.run_gig_now();
        }
        for chunk in cues.chunks(BATCH) {
            let tx = self.conn.transaction().map_err(storage)?;
            let (mut done, mut conflicts, mut missing) = (0, 0, 0);
            for (uid, rec, slot, pos, at) in chunk {
                let id: Option<i64> = tx.query_row("SELECT id FROM record WHERE uid = ?1", [rec], |r| r.get(0)).optional().map_err(storage)?;
                let Some(id) = id else {
                    missing += 1;
                    continue;
                };
                let already: i64 = tx.query_row("SELECT count(*) FROM cue WHERE uid = ?1", [uid], |r| r.get(0)).map_err(storage)?;
                if already > 0 {
                    continue; // folded before a kill: counted then
                }
                let newer: i64 = tx
                    .query_row("SELECT count(*) FROM cue WHERE record = ?1 AND kind = 'hot' AND slot = ?2 AND modified_at > ?3", params![id, slot, at], |r| r.get(0))
                    .map_err(storage)?;
                if newer > 0 {
                    conflicts += 1;
                    continue;
                }
                let rev = cs::next_rev(&tx).map_err(storage)?;
                tx.execute("DELETE FROM cue WHERE record = ?1 AND kind = 'hot' AND slot = ?2", params![id, slot]).map_err(storage)?;
                tx.execute(
                    "INSERT INTO cue(uid, record, kind, bank, slot, pos_frames, name, modified_at, rev) VALUES (?1, ?2, 'hot', 'hot', ?3, ?4, '', ?5, ?6)",
                    params![uid, id, slot, pos, at, rev],
                )
                .map_err(storage)?;
                tx.execute("UPDATE record SET rev = ?1, modified_at = ?2 WHERE id = ?3", params![rev, at, id]).map_err(storage)?;
                done += 1;
            }
            tx.commit().map_err(storage)?;
            for (uid, ..) in chunk {
                sc.execute("DELETE FROM session_cue WHERE uid = ?1", [uid]).map_err(storage)?;
            }
            out.cues += done;
            out.conflicts += conflicts;
            out.missing += missing;
            self.run_gig_now();
        }
        Ok(out)
    }
}

// ---- the readers --------------------------------------------------------------------------

fn reader_loop(c: Connection, rx: Arc<Mutex<Receiver<Read>>>, shared: Arc<Shared>, db: PathBuf, session: PathBuf) {
    loop {
        let job = { rx.lock().unwrap().recv() };
        match job {
            Ok(Read::Get(uid, reply)) => {
                let _ = reply.send(get_record(&c, &uid, shared.perf.load(Ordering::SeqCst).then_some(session.as_path())));
            }
            Ok(Read::Status(reply)) => {
                let _ = reply.send(status(&c, &shared, &db));
            }
            Ok(Read::FindPath(p, reply)) => {
                let _ = reply.send(import::find_by_path(&c, &p));
            }
            Ok(Read::List(q, reply)) => {
                let _ = reply.send(query::list_page(&c, &q));
            }
            Ok(Read::Count(f, reply)) => {
                let _ = reply.send(query::count(&c, &f));
            }
            Ok(Read::ValueCounts(col, f, limit, reply)) => {
                let _ = reply.send(query::value_counts(&c, col, &f, limit));
            }
            Ok(Read::PlaylistPage(id, after, limit, cols, reply)) => {
                let _ = reply.send(query::playlist_page(&c, id, after.as_ref(), limit, &cols));
            }
            Ok(Read::TagTree(reply)) => {
                let _ = reply.send(tags::tag_tree(&c));
            }
            Ok(Read::GetTags(u, reply)) => {
                let _ = reply.send(tags::get_tags(&c, &u));
            }
            Ok(Read::ListRuns(reply)) => {
                let _ = reply.send(undo::list_runs(&c));
            }
            Ok(Read::GetCues(u, reply)) => {
                let _ = reply.send(query::get_cues(&c, &u));
            }
            Ok(Read::GetGrid(u, reply)) => {
                let _ = reply.send(query::get_grid(&c, &u));
            }
            Ok(Read::PlaylistTree(reply)) => {
                let _ = reply.send(import::playlist_tree(&c));
            }
            Ok(Read::Backup(dir, reply)) => {
                let _ = reply.send(backup(&db, &dir, shared.perf.load(Ordering::SeqCst)));
            }
            Ok(Read::Stop) | Err(_) => return,
        }
    }
}

/// Free bytes on the volume that holds `p` (None when it cannot be read).
#[cfg(windows)]
fn free_bytes(p: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    extern "system" {
        fn GetDiskFreeSpaceExW(dir: *const u16, avail: *mut u64, total: *mut u64, free: *mut u64) -> i32;
    }
    let w: Vec<u16> = p.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    let (mut a, mut t, mut f) = (0u64, 0u64, 0u64);
    (unsafe { GetDiskFreeSpaceExW(w.as_ptr(), &mut a, &mut t, &mut f) } != 0).then_some(a)
}
#[cfg(not(windows))]
fn free_bytes(_p: &Path) -> Option<u64> {
    None
}

/// Free space a backup of `db_bytes` needs: the copy, the same again as head-room, and 16 MB.
pub fn backup_space_needed(db_bytes: u64) -> u64 {
    db_bytes.saturating_mul(2) + 16 * 1024 * 1024
}

/// A backup on a reader's connection, so the owner (and the gig) never waits for it: a snapshot
/// read in WAL mode, written to `<name>.part`, checked, flushed, then renamed. A kill leaves at
/// most a `.part` file (removed by the next backup), never a half-named backup.
fn backup(db: &Path, dir: &Path, perf: bool) -> Result<PathBuf, Refused> {
    if perf {
        return Err(refused(ErrorCode::PerformanceMode, "Performance mode: no backup now."));
    }
    std::fs::create_dir_all(dir).map_err(storage)?;
    let need = backup_space_needed(std::fs::metadata(db).map(|m| m.len()).unwrap_or(0));
    if let Some(free) = free_bytes(dir) {
        if free < need {
            return Err(storage(format!("not enough free space for a backup: {free} bytes free, {need} needed")));
        }
    }
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            if e.path().extension().is_some_and(|x| x == "part") {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
    let name = format!("crate-{}", cs::now_ms());
    let part = dir.join(format!("{name}.db.part"));
    let fin = dir.join(format!("{name}.db"));
    // a read-only source (the readers' own connections are query_only, which also stops VACUUM INTO)
    let src = Connection::open_with_flags(db, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(storage)?;
    src.execute("VACUUM INTO ?1", [part.to_string_lossy()]).map_err(storage)?;
    drop(src);
    let ok = {
        let b = Connection::open_with_flags(&part, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(storage)?;
        let q: String = b.query_row("PRAGMA quick_check", [], |r| r.get(0)).map_err(storage)?;
        q == "ok"
    };
    if !ok {
        let _ = std::fs::remove_file(&part);
        return Err(storage("the backup did not verify"));
    }
    std::fs::OpenOptions::new().write(true).open(&part).and_then(|f| f.sync_all()).map_err(storage)?;
    std::fs::rename(&part, &fin).map_err(storage)?;
    Ok(fin)
}

fn status(c: &Connection, shared: &Shared, db: &Path) -> Result<Status, Refused> {
    let rev = cs::meta_get(c, "rev").map_err(storage)?.and_then(|v| v.parse().ok()).unwrap_or(0);
    let schema = cs::meta_get(c, "schema").map_err(storage)?.and_then(|v| v.parse().ok()).unwrap_or(0);
    let data_version: i64 = c.query_row("PRAGMA data_version", [], |r| r.get(0)).map_err(storage)?;
    let records: i64 = c.query_row("SELECT count(*) FROM record", [], |r| r.get(0)).map_err(storage)?;
    Ok(Status { rev, schema, performance_mode: shared.perf.load(Ordering::SeqCst), data_version, records, library_path: db.to_path_buf(), slow_batches: shared.slow_batches.load(Ordering::SeqCst), max_batch_ms: shared.max_batch_ms.load(Ordering::SeqCst) })
}

fn get_record(c: &Connection, uid: &[u8; 16], session: Option<&Path>) -> Result<RecordView, Refused> {
    let row: Option<(i64, String, String, i64)> = c
        .query_row("SELECT id, coalesce(title, ''), coalesce(artist, ''), rev FROM record WHERE uid = ?1", [&uid[..]], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
        .optional()
        .map_err(storage)?;
    let (id, title, artist, rev) = row.ok_or_else(|| refused(ErrorCode::NotFound, "That song is not in the library."))?;
    let mut cues: usize = c.query_row("SELECT count(*) FROM cue WHERE record = ?1", [id], |r| r.get::<_, i64>(0)).map_err(storage)? as usize;
    let mut plays: usize = c.query_row("SELECT count(*) FROM play WHERE record = ?1", [id], |r| r.get::<_, i64>(0)).map_err(storage)? as usize;
    if let Some(p) = session {
        // the gig journal laid on top of the frozen library
        if let Ok(s) = Connection::open_with_flags(p, OpenFlags::SQLITE_OPEN_READ_ONLY) {
            if let Ok(n) = s.query_row("SELECT count(*) FROM session_play WHERE record_uid = ?1", [&uid[..]], |r| r.get::<_, i64>(0)) {
                plays += n as usize;
            }
            if let Ok(n) = s.query_row("SELECT count(DISTINCT slot) FROM session_cue WHERE record_uid = ?1", [&uid[..]], |r| r.get::<_, i64>(0)) {
                cues += n as usize; // a journal slot the library also has would replace it; the overlay of rows by key comes with FoldIn
            }
        }
    }
    Ok(RecordView { uid: *uid, title, artist, rev, cues, plays })
}

// ---- the handle ---------------------------------------------------------------------------

impl LibraryHandle {
    fn closed(&self) -> Refused {
        refused(ErrorCode::Closed, "The library is closed.")
    }

    fn write<T>(&self, role: Role, make: impl FnOnce(Reply<T>) -> Write) -> Result<T, Refused> {
        if self.shared.closed.load(Ordering::SeqCst) {
            return Err(self.closed());
        }
        let (tx, rx) = sync_channel(1);
        {
            let mut g = self.shared.m.lock().unwrap();
            g.q[role.rank()].push_back(make(tx));
        }
        self.shared.cv.notify_one();
        rx.recv().map_err(|_| self.closed())?
    }

    fn read<T>(&self, make: impl FnOnce(Reply<T>) -> Read) -> Result<T, Refused> {
        if self.shared.closed.load(Ordering::SeqCst) {
            return Err(self.closed());
        }
        let (tx, rx) = sync_channel(1);
        self.read_tx.send(make(tx)).map_err(|_| self.closed())?;
        rx.recv().map_err(|_| self.closed())?
    }

    /// Prep and background imports: batches of 50, whole or absent each.
    pub fn insert_records(&self, role: Role, recs: Vec<NewRecord>) -> Result<Saved, Refused> {
        self.write(role, |r| Write::InsertRecords(role, recs, r))
    }

    pub fn add_play(&self, role: Role, record: [u8; 16], deck: &str) -> Result<Saved, Refused> {
        self.write(role, |r| Write::AddPlay { role, record, deck: deck.to_string(), reply: r })
    }

    pub fn save_cue(&self, role: Role, record: [u8; 16], slot: i64, pos_frames: i64, if_rev: Option<i64>) -> Result<Saved, Refused> {
        // a prep or background cue write in performance mode is refused here, before it is queued
        self.write(role, |r| Write::SaveCue { role, record, slot, pos_frames, if_rev, reply: r })
    }

    /// Run batches on the owner thread (Prep or Background; see `BatchTx`). Returns when the
    /// closure said `Done`; `count` is the number of batches.
    pub fn run_write(&self, role: Role, f: impl FnMut(&BatchTx) -> Result<Progress, Refused> + Send + 'static) -> Result<Saved, Refused> {
        self.write(role, |r| Write::Run(role, Box::new(f), r))
    }

    /// Add a memory cue; one within 5 ms of an existing memory cue replaces it.
    pub fn save_memory_cue(&self, role: Role, record: [u8; 16], pos_frames: i64, sample_rate: u32) -> Result<Saved, Refused> {
        self.write(role, |r| Write::MemoryCue { role, record, pos_frames, sample_rate, reply: r })
    }

    pub fn get_record(&self, uid: [u8; 16]) -> Result<RecordView, Refused> {
        self.read(|r| Read::Get(uid, r))
    }

    pub fn status(&self) -> Result<Status, Refused> {
        self.read(Read::Status)
    }

    /// Prep: lay the session journal into the library (see `Owner::fold_in`).
    pub fn fold_in(&self, role: Role) -> Result<Folded, Refused> {
        self.write(role, Write::FoldIn)
    }

    /// A verified copy of the library into `dir`, made on a reader so no write waits for it.
    pub fn backup(&self, dir: &Path) -> Result<PathBuf, Refused> {
        let d = dir.to_path_buf();
        self.read(|r| Read::Backup(d, r))
    }

    pub fn set_performance_mode(&self, on: bool) -> Result<(), Refused> {
        self.write(Role::Gig, |r| Write::SetPerformanceMode(on, r))
    }

    /// Subscribe to database mutations via SQLite `PRAGMA data_version` (250 ms focused, 1000 ms unfocused).
    /// Fires `on_change(rev)` whenever another connection or process updates the library.
    pub fn subscribe(&self, on_change: impl Fn(i64) + Send + 'static) -> Result<Subscription, Refused> {
        if self.shared.closed.load(Ordering::SeqCst) {
            return Err(self.closed());
        }
        let db = self.shared.db_path.clone();
        let conn = open_reader(&db).map_err(storage)?;
        let _ = conn.busy_timeout(Duration::ZERO);
        let mut last_dv: i64 = conn.query_row("PRAGMA data_version", [], |r| r.get(0)).unwrap_or(0);
        let mut last_rev: i64 = cs::meta_get(&conn, "rev").ok().flatten().and_then(|v| v.parse().ok()).unwrap_or(0);
        let stop = Arc::new(AtomicBool::new(false));
        let focused = Arc::new(AtomicBool::new(true));
        let stop_w = stop.clone();
        let foc_w = focused.clone();
        let shared = self.shared.clone();
        let join = std::thread::spawn(move || {
            let mut waited_ms = 0u64;
            while !stop_w.load(Ordering::Relaxed) && !shared.closed.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(50));
                waited_ms += 50;
                let interval_ms = if foc_w.load(Ordering::Relaxed) { 250 } else { 1000 };
                if waited_ms < interval_ms {
                    continue;
                }
                waited_ms = 0;
                if let Ok(dv) = conn.query_row("PRAGMA data_version", [], |r| r.get::<_, i64>(0)) {
                    if dv != last_dv {
                        last_dv = dv;
                        if let Some(rev) = cs::meta_get(&conn, "rev").ok().flatten().and_then(|v| v.parse::<i64>().ok()) {
                            last_rev = rev;
                        }
                        on_change(last_rev);
                    }
                }
            }
        });
        Ok(Subscription { stop, focused, join: Some(join) })
    }

    /// Ends the service: queued requests are refused as closed, the WAL is checkpointed.
    pub fn close(&self) -> Result<(), Refused> {
        self.write(Role::Gig, Write::Close)
    }

    /// Test hook: occupy the owner for `d`.
    #[doc(hidden)]
    pub fn hold(&self, d: Duration) -> std::sync::mpsc::Receiver<()> {
        let (tx, rx) = channel();
        self.shared.m.lock().unwrap().q[1].push_back(Write::Hold(d, tx));
        self.shared.cv.notify_one();
        rx
    }
}

#[cfg(test)]
mod tests;
