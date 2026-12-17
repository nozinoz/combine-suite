//! Q-12: the table follows another window's write. One thread with its own read-only connection (data_version is per connection, so it is
//! kept open) asks `PRAGMA data_version` every 250 ms while the window has the focus and every second otherwise; a change counts up and wakes
//! the window. Nothing runs when there is no library. The window then re-queries only the rows on screen (`Table::refresh_visible`).
use rusqlite::{Connection, OpenFlags};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::Arc;
use std::time::Duration;

pub const FOCUSED_MS: u64 = 250;
pub const UNFOCUSED_MS: u64 = 1000;

pub struct Poller {
    /// dropping it wakes the poll thread at once (no sleeping in steps), so closing never waits for a beat
    stop: Option<std::sync::mpsc::Sender<()>>,
    sub: Option<combine_library::Subscription>,
    pub focused: Arc<AtomicBool>,
    count: Arc<AtomicU64>,
    seen: u64,
    link_count: Arc<AtomicU64>,
    link_seen: u64,
    handle: Option<std::thread::JoinHandle<()>>,
}

fn file_stamp(path: &Path) -> Option<(u64, std::time::SystemTime)> {
    let m = std::fs::metadata(path).ok()?;
    Some((m.len(), m.modified().ok()?))
}

impl Poller {
    /// Subscribe to `LibraryHandle` `PRAGMA data_version` notifications while also watching `sync/link-import.json`.
    pub fn start_with_handle(
        handle: &combine_library::LibraryHandle,
        db: &Path,
        wake: impl Fn() + Send + Clone + 'static,
    ) -> Result<Poller, String> {
        let count = Arc::new(AtomicU64::new(0));
        let c_sub = count.clone();
        let wake_sub = wake.clone();
        let sub = handle
            .subscribe(move |_rev| {
                c_sub.fetch_add(1, SeqCst);
                wake_sub();
            })
            .map_err(|e| format!("{e:?}"))?;

        let link_signal_path = db.parent().map(crate::sync_bridge::link_import_signal_path);
        let mut last_link = link_signal_path.as_deref().and_then(file_stamp);
        let focused = Arc::new(AtomicBool::new(true));
        let link_count = Arc::new(AtomicU64::new(0));
        let (f2, lc2) = (focused.clone(), link_count.clone());
        let (stop, rx) = std::sync::mpsc::channel::<()>();
        let join = std::thread::spawn(move || loop {
            let every = Duration::from_millis(if f2.load(SeqCst) { FOCUSED_MS } else { UNFOCUSED_MS });
            if !matches!(rx.recv_timeout(every), Err(std::sync::mpsc::RecvTimeoutError::Timeout)) {
                break;
            }
            if let Some(p) = &link_signal_path {
                let stamp = file_stamp(p);
                if stamp != last_link && stamp.is_some() {
                    last_link = stamp;
                    lc2.fetch_add(1, SeqCst);
                    wake();
                }
            }
        });
        Ok(Poller {
            stop: Some(stop),
            sub: Some(sub),
            focused,
            count,
            seen: 0,
            link_count,
            link_seen: 0,
            handle: Some(join),
        })
    }

    pub fn set_focused(&self, focused: bool) {
        self.focused.store(focused, SeqCst);
        if let Some(s) = &self.sub {
            s.set_focused(focused);
        }
    }

    /// `wake` is called from the poll thread after each change (the window asks for a repaint there).
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn start(db: &Path, wake: impl Fn() + Send + 'static) -> Result<Poller, String> {
        let c = Connection::open_with_flags(db, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(|e| e.to_string())?;
        let version = |c: &Connection| c.query_row("PRAGMA data_version", [], |r| r.get::<_, i64>(0));
        let mut last = version(&c).map_err(|e| e.to_string())?;
        let link_signal_path = db.parent().map(crate::sync_bridge::link_import_signal_path);
        let mut last_link = link_signal_path.as_deref().and_then(file_stamp);
        // after the first read: never wait on a lock (rusqlite waits up to 5 s by default); a poll that finds the library busy is skipped and
        // tried again at the next beat, so closing the window never waits behind the library's own checkpoint
        c.busy_timeout(Duration::ZERO).map_err(|e| e.to_string())?;
        let (focused, count, link_count) = (Arc::new(AtomicBool::new(true)), Arc::new(AtomicU64::new(0)), Arc::new(AtomicU64::new(0)));
        let (f2, c2, lc2) = (focused.clone(), count.clone(), link_count.clone());
        let (stop, rx) = std::sync::mpsc::channel::<()>();
        let handle = std::thread::spawn(move || loop {
            let every = Duration::from_millis(if f2.load(SeqCst) { FOCUSED_MS } else { UNFOCUSED_MS });
            // a beat passes, or the sender is dropped (closing): then the thread ends at once
            if !matches!(rx.recv_timeout(every), Err(std::sync::mpsc::RecvTimeoutError::Timeout)) {
                break;
            }
            let mut woke = false;
            if let Ok(v) = version(&c) {
                if v != last {
                    last = v;
                    c2.fetch_add(1, SeqCst);
                    woke = true;
                }
            }
            if let Some(p) = &link_signal_path {
                let stamp = file_stamp(p);
                if stamp != last_link && stamp.is_some() {
                    last_link = stamp;
                    lc2.fetch_add(1, SeqCst);
                    woke = true;
                }
            }
            if woke {
                wake();
            }
        });
        Ok(Poller { stop: Some(stop), sub: None, focused, count, seen: 0, link_count, link_seen: 0, handle: Some(handle) })
    }

    /// True once for each SQLite change since the last call.
    pub fn changed(&mut self) -> bool {
        let n = self.count.load(SeqCst);
        let was = self.seen != n;
        self.seen = n;
        was
    }

    /// True once for each `sync/link-import.json` IPC signal update since the last call.
    pub fn link_changed(&mut self) -> bool {
        let n = self.link_count.load(SeqCst);
        let was = self.link_seen != n;
        self.link_seen = n;
        was
    }
}

impl Drop for Poller {
    fn drop(&mut self) {
        self.stop.take();
        self.sub.take();
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::table::{Column, LibrarySource, Table, TrackSource};
    use std::sync::atomic::AtomicUsize;
    use std::time::Instant;

    // a source that counts how many pages it is asked for
    struct Counting(LibrarySource, AtomicUsize);
    impl TrackSource for Counting {
        fn page(&self, q: &combine_library::api::ListQuery) -> Result<combine_library::api::Page, String> {
            self.1.fetch_add(1, SeqCst);
            self.0.page(q)
        }
        fn count(&self, f: &combine_library::api::Filter) -> Result<u64, String> {
            self.0.count(f)
        }
    }

    #[test]
    fn a_write_from_another_connection_shows_in_the_visible_rows_within_500_ms_and_other_pages_are_not_requeried() {
        let dir = std::env::temp_dir().join(format!("crate-live-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut lib = crate::library::Library::open(&dir).unwrap();
        let (done, phase) = (AtomicU64::new(0), std::sync::Mutex::new(String::new()));
        let nml = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join("collection-3.11.1.nml");
        crate::import_run::write_import(&lib.handle, &lib.dir, &nml, &crate::nml::map::PathMap::new(), &done, &phase).unwrap();
        let src = Counting(LibrarySource(lib.handle.clone()), AtomicUsize::new(0));
        let mut t = Table::new();
        t.columns = vec![Column::Title, Column::Artist];
        t.reset(&src);
        while t.has_more() {
            t.load_more(&src);
        }
        assert_eq!(t.rows.len(), 267);
        let db = lib.dir.join(crate::library::DB_NAME);
        let mut poller = Poller::start(&db, || {}).unwrap();
        std::thread::sleep(Duration::from_millis(300));
        assert!(!poller.changed(), "nothing changed: nothing wakes");
        // "another window": its own connection, its own commit
        let target = t.rows[3].uid;
        let other = rusqlite::Connection::open(&db).unwrap();
        other.busy_timeout(Duration::from_secs(2)).unwrap();
        let t0 = Instant::now();
        other.execute("UPDATE record SET title = 'Written elsewhere', rev = rev + 1 WHERE uid = ?1", [&target[..]]).unwrap();
        // the window's loop: poll, and on a change re-query the rows it shows (the first screenful, rows 0..40)
        let before = src.1.load(SeqCst);
        let mut shown = false;
        while t0.elapsed() < Duration::from_secs(2) {
            if poller.changed() {
                assert!(t.refresh_visible(&src, 0, 40), "the same rows come back: refreshed in place");
                shown = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let took = t0.elapsed();
        eprintln!("MEASURE change to visible row refreshed: {took:?}");
        assert!(shown, "the change was seen");
        assert!(took < Duration::from_millis(500), "seen and refreshed in {took:?}");
        assert_eq!(t.rows[3].title.as_deref(), Some("Written elsewhere"));
        assert_eq!(src.1.load(SeqCst) - before, 1, "one page re-queried (the rows on screen), not the other loaded pages");
        drop(poller);
        drop(other);
        drop(src);
        lib.close();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_page_that_no_longer_fits_asks_for_a_reload_and_the_poller_stops_when_dropped() {
        let dir = std::env::temp_dir().join(format!("crate-live2-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut lib = crate::library::Library::open(&dir).unwrap();
        let (done, phase) = (AtomicU64::new(0), std::sync::Mutex::new(String::new()));
        let nml = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join("collection-small.nml");
        crate::import_run::write_import(&lib.handle, &lib.dir, &nml, &crate::nml::map::PathMap::new(), &done, &phase).unwrap();
        let src = LibrarySource(lib.handle.clone());
        let mut t = Table::new();
        t.reset(&src);
        let db = lib.dir.join(crate::library::DB_NAME);
        // another window removes a song from view: the page is shorter, so it cannot be put in place
        let other = rusqlite::Connection::open(&db).unwrap();
        other.execute("UPDATE record SET state = 'hidden', rev = rev + 1 WHERE uid = ?1", [&t.rows[0].uid[..]]).unwrap();
        assert!(!t.refresh_visible(&src, 0, 10));
        drop(other);
        let p = Poller::start(&db, || {}).unwrap();
        let t0 = Instant::now();
        drop(p);
        eprintln!("MEASURE poller close: {:?}", t0.elapsed());
        assert!(t0.elapsed() < Duration::from_millis(500), "closing does not wait for a whole poll interval: took {:?}", t0.elapsed());
        // closing, many times, with a change to read each time: the slowest close
        let mut worst = Duration::ZERO;
        for i in 0..30 {
            let p = Poller::start(&db, || {}).unwrap();
            let w = rusqlite::Connection::open(&db).unwrap();
            w.execute("UPDATE record SET rev = rev + 1 WHERE id = 1", []).unwrap();
            std::thread::sleep(Duration::from_millis(5 + (i % 7) * 11));
            let t = Instant::now();
            drop(p);
            let took = t.elapsed();
            if took > Duration::from_millis(100) {
                eprintln!("MEASURE slow close at round {i}: {took:?}");
            }
            worst = worst.max(took);
        }
        eprintln!("MEASURE poller close, slowest of 30: {worst:?}");
        assert!(worst < Duration::from_millis(500), "the slowest close took {worst:?}");
        drop(src);
        lib.close();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn poller_wakes_within_500ms_when_combine_link_writes_ipc_refresh_signal() {
        let dir = std::env::temp_dir().join(format!("crate-live-link-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut lib = crate::library::Library::open(&dir).unwrap();
        let db = lib.dir.join(crate::library::DB_NAME);
        let woken = Arc::new(AtomicBool::new(false));
        let w2 = woken.clone();
        let mut poller = Poller::start(&db, move || w2.store(true, SeqCst)).unwrap();
        assert!(!poller.link_changed());

        let mut manifest = combine_sync::SyncManifest::new("yoga-1", "YOGA", "DECKS", combine_sync::SyncScope::WholeLibrary);
        manifest.transfer_id = "tx-live-wake".into();
        let summary = combine_sync::SqliteImportSummary { created: 3, existing: 0, playlists_created: 1, gigs_recorded: 0, db_rev: 7 };
        combine_sync::write_ipc_refresh_signal(&dir, &summary, &manifest).unwrap();

        let t0 = Instant::now();
        let mut detected = false;
        while t0.elapsed() < Duration::from_secs(2) {
            if poller.link_changed() {
                detected = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        assert!(detected, "Poller should detect link-import.json signal");
        assert!(woken.load(SeqCst), "Poller should call wake callback on IPC signal");
        drop(poller);
        lib.close();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
