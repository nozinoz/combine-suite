//! Create or open the library (one per laptop, default C:\CrateLibrary; CONFIRMED 27 Nov) on the shared library service.
//! Creates the library folder only if it is absent and writes nothing else; never touches a music file.
use combine_library::{ErrorCode, LibraryHandle, LibraryService, Refused};
use std::path::{Path, PathBuf};

pub const DEFAULT_DIR: &str = r"C:\CrateLibrary";
pub const DB_NAME: &str = "library.db";
pub const SESSION_NAME: &str = "session.db";

/// Folders that sync themselves are refused outright (setup-guide rule).
pub fn is_cloud_synced(p: &Path) -> bool {
    let s = p.to_string_lossy().to_lowercase();
    ["onedrive", "dropbox", "google drive", "googledrive", "icloud"].iter().any(|k| s.contains(k))
}

// shortcut: the service reports a too-new library only as text (c4's "needs a Crate that knows schema"), so match on it; upgrade when combine-library gives it its own ErrorCode.
fn refusal(r: Refused) -> OpenError {
    match &r.code {
        ErrorCode::Storage(m) if m.contains("needs a Crate that knows schema") => OpenError::NewerSchema(m.clone()),
        _ => OpenError::Service(r),
    }
}

/// A library creation that was killed part way leaves a database file with no tables in it (the tables and the identity are written in one
/// transaction, which is rolled back). The service reads that file as "not a Crate library" and refuses it, so such a leftover is removed and the
/// library made again. A file with any table in it is never touched.
fn clear_half_made(db: &Path) {
    if !db.exists() {
        return;
    }
    let empty = rusqlite::Connection::open(db).ok().and_then(|c| c.query_row("SELECT count(*) FROM sqlite_master", [], |r| r.get::<_, i64>(0)).ok()) == Some(0);
    if empty {
        for ext in ["", "-wal", "-shm", "-journal"] {
            let mut f = db.as_os_str().to_owned();
            f.push(ext);
            let _ = std::fs::remove_file(PathBuf::from(f));
        }
    }
}

pub struct Library {
    pub dir: PathBuf,
    pub handle: LibraryHandle,
    service: Option<LibraryService>,
}

#[derive(Debug)]
pub enum OpenError {
    CloudSynced,
    Folder(String),
    /// The library was made by a newer Crate than this one; the text names the build that may open it.
    NewerSchema(String),
    Service(Refused),
}

impl std::fmt::Display for OpenError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            OpenError::CloudSynced => write!(f, "that folder is synced by a cloud service; pick a folder on this laptop's own drive"),
            OpenError::NewerSchema(m) => write!(f, "{m}"),
            OpenError::Folder(e) => write!(f, "could not create the library folder: {e}"),
            OpenError::Service(r) => write!(f, "the library would not open: {r:?}"),
        }
    }
}

impl Library {
    /// Open the library in `dir`, creating the folder and an empty library when there is none.
    pub fn open(dir: &Path) -> Result<Library, OpenError> {
        if is_cloud_synced(dir) {
            return Err(OpenError::CloudSynced);
        }
        std::fs::create_dir_all(dir).map_err(|e| OpenError::Folder(e.to_string()))?;
        clear_half_made(&dir.join(DB_NAME));
        let (service, handle) = LibraryService::start(&dir.join(DB_NAME), &dir.join(SESSION_NAME)).map_err(refusal)?;
        Ok(Library { dir: dir.to_path_buf(), handle, service: Some(service) })
    }

    /// Switch to the library in `dir`. The new one opens first; on any refusal the current library stays open.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn switch(&mut self, dir: &Path) -> Result<(), OpenError> {
        *self = Library::open(dir)?;
        Ok(())
    }

    pub fn close(&mut self) {
        let _ = self.handle.close();
        if let Some(s) = self.service.take() {
            s.join();
        }
    }
}

impl Drop for Library {
    fn drop(&mut self) {
        self.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("crate-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn a_new_library_is_created_in_an_absent_folder_and_reopens_empty() {
        let d = temp("new");
        {
            let mut lib = Library::open(&d).expect("creates");
            let st = lib.handle.status().expect("status");
            assert_eq!(st.records, 0);
            lib.close();
        }
        assert!(d.join(DB_NAME).exists());
        let lib = Library::open(&d).expect("reopens");
        assert_eq!(lib.handle.status().unwrap().records, 0);
        drop(lib);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_creation_killed_part_way_leaves_a_file_that_opens_again() {
        let d = temp("halfmade");
        std::fs::create_dir_all(&d).unwrap();
        {
            // what a kill leaves: the file exists, WAL on, the identity pragma maybe set, no tables
            let c = rusqlite::Connection::open(d.join(DB_NAME)).unwrap();
            c.pragma_update(None, "journal_mode", "WAL").unwrap();
        }
        assert!(std::fs::metadata(d.join(DB_NAME)).unwrap().len() > 0);
        let lib = Library::open(&d).expect("a half-made library is made again");
        assert_eq!(lib.handle.status().unwrap().records, 0);
        drop(lib);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_cloud_synced_folder_is_refused_and_nothing_is_created() {
        let d = std::env::temp_dir().join(format!("OneDrive-crate-{}", std::process::id())).join("lib");
        assert!(matches!(Library::open(&d), Err(OpenError::CloudSynced)));
        assert!(!d.exists());
    }

    #[test]
    fn a_library_from_a_newer_crate_is_refused_and_left_unchanged() {
        let d = temp("newer");
        Library::open(&d).expect("creates").close();
        let db = d.join(DB_NAME);
        {
            let c = rusqlite::Connection::open(&db).unwrap();
            c.execute("INSERT INTO library_meta(k, v) VALUES ('reader_min', '999') ON CONFLICT(k) DO UPDATE SET v = excluded.v", []).unwrap();
        }
        let before = std::fs::read(&db).unwrap();
        match Library::open(&d) {
            Err(OpenError::NewerSchema(m)) => assert!(m.contains("999"), "{m}"),
            other => panic!("expected NewerSchema, got {:?}", other.map(|_| ())),
        }
        assert_eq!(std::fs::read(&db).unwrap(), before, "a refused library is not touched");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn switching_opens_the_other_library_and_a_refusal_keeps_the_current_one() {
        let (a, b) = (temp("sw-a"), temp("sw-b"));
        let mut lib = Library::open(&a).expect("a");
        lib.switch(&b).expect("switch to a fresh folder");
        assert_eq!(lib.dir, b);
        assert!(b.join(DB_NAME).exists());
        let cloud = std::env::temp_dir().join(format!("Dropbox-crate-{}", std::process::id())).join("lib");
        assert!(matches!(lib.switch(&cloud), Err(OpenError::CloudSynced)));
        assert_eq!(lib.dir, b);
        assert_eq!(lib.handle.status().expect("still open").records, 0);
        lib.switch(&a).expect("back to the first, an existing library");
        assert_eq!(lib.dir, a);
        drop(lib);
        let _ = std::fs::remove_dir_all(&a);
        let _ = std::fs::remove_dir_all(&b);
    }
}
