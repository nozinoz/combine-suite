//! Native read-only Combine Crate SQLite reader (`combine_library`) for DECKS v1.5.0.
//!
//! Opens `COMBINE_CRATE_DB_PATH` or `%LOCALAPPDATA%\Combine\Crate\library.db` strictly
//! read-only if present (never creates or modifies `C:\CrateLibrary`).

use std::path::{Path, PathBuf};

pub fn crate_db_path() -> PathBuf {
    if let Some(p) = std::env::var_os("COMBINE_CRATE_DB_PATH") {
        let pb = PathBuf::from(p);
        if !pb.as_os_str().is_empty() {
            return pb;
        }
    }
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("Combine").join("Crate").join("library.db")
}

/// Load tracks from a Combine Crate SQLite database strictly read-only.
/// Returns `Ok(entries)` or `Err(reason)` if the DB does not exist or cannot be opened.
pub fn load_tracks_readonly(db_path: &Path) -> Result<Vec<crate::library::Entry>, String> {
    if !db_path.exists() {
        return Err(format!("Combine Crate DB not found: {}", db_path.display()));
    }
    let session_path = std::env::temp_dir().join(format!("decks-crate-session-{}.db", std::process::id()));
    let (_svc, lib) = combine_library::LibraryService::start(db_path, &session_path)
        .map_err(|e| format!("LibraryService::start failed: {e:?}"))?;
    let page = lib
        .list_page(combine_library::api::ListQuery {
            sort: combine_library::api::SortKey::DateAdded,
            dir: combine_library::api::Dir::Desc,
            after: None,
            limit: Some(50_000),
            filter: combine_library::api::Filter::default(),
            columns: combine_library::api::ColumnSet(vec![
                combine_library::api::Column::Path,
                combine_library::api::Column::Title,
                combine_library::api::Column::Artist,
                combine_library::api::Column::Bpm,
                combine_library::api::Column::Key,
                combine_library::api::Column::Genre,
                combine_library::api::Column::Album,
            ]),
        })
        .map_err(|e| format!("list_page failed: {e:?}"))?;

    let mut out = Vec::with_capacity(page.rows.len());
    for row in page.rows {
        let mut e = crate::library::demo_entries().into_iter().next().unwrap();
        e.path = row.path.as_deref().map(PathBuf::from);
        e.title = row.title.unwrap_or_default();
        e.artist = row.artist.unwrap_or_default();
        e.bpm = row.bpm;
        e.key = row.key.as_deref().and_then(crate::crate_sync::parse_key_index);
        e.genre = row.genre.unwrap_or_default();
        e.album = row.album.unwrap_or_default();
        out.push(e);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn load_tracks_readonly_reads_scratch_combine_library_db() {
        let tmp = std::env::temp_dir().join(format!("decks-crate-db-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        let db_path = tmp.join("library.db");

        {
            let (_svc, lib) = combine_library::LibraryService::start(&db_path, &tmp.join("session.db")).unwrap();
            let rec = combine_library::NewRecord {
                uid: Some([1u8; 16]),
                title: "Scratch Title".into(),
                artist: "Scratch Artist".into(),
            };
            lib.insert_records(combine_library::Role::Prep, vec![rec]).unwrap();
        }

        let entries = load_tracks_readonly(&db_path).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].title, "Scratch Title");
        assert_eq!(entries[0].artist, "Scratch Artist");

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
