//! Q-10: tag and rating edits in the table. An edit changes the library's record only ("edited in Crate only"): the music file is never
//! opened, so its bytes stay as they were. A tag edit is marked and can be put back to the file's value in one click; a rating is the
//! user's own data (no mark, no revert, as in the library). Edits are guarded by the row's revision, so a song changed elsewhere is refused.
use crate::table::Column;
use combine_library::api::{Field, FieldEdit, FieldValue, Uid};
use combine_library::{LibraryHandle, Role};
use rusqlite::{Connection, OpenFlags};
use std::collections::HashMap;
use std::path::Path;

/// The library field a table column edits; None for a column that cannot be edited here.
pub fn field_of(c: Column) -> Option<Field> {
    match c {
        Column::Title => Some(Field::Title),
        Column::Artist => Some(Field::Artist),
        Column::Album => Some(Field::Album),
        Column::Genre => Some(Field::Genre),
        Column::Comment => Some(Field::Comment),
        Column::Year => Some(Field::Year),
        Column::Rating => Some(Field::Rating),
        _ => None,
    }
}

/// The name the library keeps in `edited_fields` for a column.
fn stored_name(c: Column) -> Option<&'static str> {
    Some(match c {
        Column::Title => "title",
        Column::Artist => "artist",
        Column::Album => "album",
        Column::Genre => "genre",
        Column::Comment => "comment",
        Column::Year => "year",
        _ => return None,
    })
}

const EDITABLE: [Column; 6] = [Column::Title, Column::Artist, Column::Album, Column::Genre, Column::Comment, Column::Year];

/// The typed text as the field's value. Empty text clears a field that may be empty.
pub fn parse(c: Column, text: &str) -> Result<FieldValue, String> {
    let t = text.trim();
    match c {
        Column::Rating => {
            let n: i64 = t.parse().map_err(|_| "A rating is a number from 0 to 5.".to_string())?;
            Ok(FieldValue::Int(n))
        }
        Column::Year => {
            if t.is_empty() {
                return Ok(FieldValue::Null);
            }
            t.parse::<i64>().map(FieldValue::Int).map_err(|_| "A year is a number.".to_string())
        }
        Column::Title | Column::Artist | Column::Album | Column::Genre | Column::Comment => Ok(FieldValue::Text(t.to_string())),
        _ => Err("That column cannot be edited.".to_string()),
    }
}

/// Edit one cell. `rev` is the revision of the row as shown; the new revision comes back.
pub fn set(h: &LibraryHandle, uid: Uid, rev: i64, c: Column, text: &str) -> Result<i64, String> {
    let field = field_of(c).ok_or("That column cannot be edited.")?;
    let value = parse(c, text)?;
    let s = h.edit_fields(Role::Prep, uid, Some(rev), vec![FieldEdit { field, value }]).map_err(|e| e.plain)?;
    Ok(s.saved.rev)
}

/// The fields of a song the table has no column for (EDT-052): what the library keeps for Remixer, Mix, Label, Catalog no., Producer, Track no. and Comment 2.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Extra {
    pub remixer: String,
    pub mix: String,
    pub label: String,
    pub catalog_no: String,
    pub producer: String,
    pub track_no: String,
    pub comment2: String,
}

/// Read only, beside the service (one small query for the song the Editor shows).
pub fn read_extra(db: &Path, uid: Uid) -> Option<Extra> {
    let c = Connection::open_with_flags(db, OpenFlags::SQLITE_OPEN_READ_ONLY).ok()?;
    c.query_row("SELECT remixer, mix, label, catalog_no, producer, track_no, comment2 FROM record WHERE uid = ?1", [&uid[..]], |r| {
        let s = |i: usize| r.get::<_, Option<String>>(i).map(|v| v.unwrap_or_default());
        Ok(Extra { remixer: s(0)?, mix: s(1)?, label: s(2)?, catalog_no: s(3)?, producer: s(4)?, track_no: r.get::<_, Option<i64>>(5)?.map(|n| n.to_string()).unwrap_or_default(), comment2: s(6)? })
    })
    .ok()
}

/// Edit one of those fields; the new revision comes back.
pub fn set_extra(h: &LibraryHandle, uid: Uid, rev: i64, field: Field, text: &str) -> Result<i64, String> {
    let t = text.trim();
    let value = if field == Field::TrackNo {
        // "3" or "3 / 8": the song's own number is the first one
        let first = t.split(|c: char| !c.is_ascii_digit()).find(|p| !p.is_empty());
        match (t.is_empty(), first) {
            (true, _) => FieldValue::Null,
            (false, Some(n)) => FieldValue::Int(n.parse().map_err(|_| "A track number is a number.".to_string())?),
            _ => return Err("A track number is a number.".to_string()),
        }
    } else if t.is_empty() {
        FieldValue::Null
    } else {
        FieldValue::Text(t.to_string())
    };
    let s = h.edit_fields(Role::Prep, uid, Some(rev), vec![FieldEdit { field, value }]).map_err(|e| e.plain)?;
    Ok(s.saved.rev)
}

/// Put a tag back to the value the file had.
pub fn revert(h: &LibraryHandle, uid: Uid, c: Column) -> Result<(), String> {
    match field_of(c) {
        Some(f) if f.is_tag() => h.revert_field(Role::Prep, uid, f).map(|_| ()).map_err(|e| e.plain),
        _ => Err("Only a tag can be put back to the file value.".to_string()),
    }
}

/// Which of the shown songs have which tags edited in Crate only. Read only, beside the service: one query for the page.
pub fn edited(db: &Path, uids: &[Uid]) -> Result<HashMap<Uid, Vec<Column>>, String> {
    let mut out = HashMap::new();
    if uids.is_empty() {
        return Ok(out);
    }
    let c = Connection::open_with_flags(db, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(|e| e.to_string())?;
    let mut st = c.prepare("SELECT edited_fields FROM record WHERE uid = ?1 AND edited_fields <> '[]'").map_err(|e| e.to_string())?;
    for u in uids {
        let ef: Option<String> = st.query_row([&u[..]], |r| r.get(0)).map(Some).or_else(|e| if e == rusqlite::Error::QueryReturnedNoRows { Ok(None) } else { Err(e) }).map_err(|e| e.to_string())?;
        let Some(ef) = ef else { continue };
        let cols: Vec<Column> = ef.split('"').skip(1).step_by(2).filter_map(|n| EDITABLE.iter().copied().find(|c| stored_name(*c) == Some(n))).collect();
        if !cols.is_empty() {
            out.insert(*u, cols);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nml::map::PathMap;
    use crate::table::{LibrarySource, Table};
    use std::sync::{atomic::AtomicU64, Mutex};

    fn fixture() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join("collection-small.nml")
    }

    #[test]
    fn a_tag_edit_is_marked_and_reverts_in_one_step_a_rating_is_plain_and_the_file_bytes_never_change() {
        let dir = std::env::temp_dir().join(format!("crate-edits-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut lib = crate::library::Library::open(&dir).unwrap();
        // one real file the library points at, to prove its bytes stay as they are
        let song = dir.join("song.mp3");
        std::fs::write(&song, b"ID3 not really audio, only bytes to compare").unwrap();
        let before = (std::fs::read(&song).unwrap(), std::fs::metadata(&song).unwrap().modified().unwrap());
        let (done, phase) = (AtomicU64::new(0), Mutex::new(String::new()));
        let mut map = PathMap::new();
        map.add(r"C:\Users\nosta\Music", &dir.display().to_string());
        crate::import_run::write_import(&lib.handle, &lib.dir, &fixture(), &map, &done, &phase).unwrap();
        let src = LibrarySource(lib.handle.clone());
        let mut t = Table::new();
        t.columns = vec![Column::Title, Column::Artist, Column::Genre, Column::Rating];
        t.reset(&src);
        let row = t.rows[0].clone();
        let old_title = row.title.clone().unwrap();
        // no tag scan: the library kept the value the title had before the first edit, and the revert puts that back
        // title edit: new text shows, marked, and the library says so
        let rev = set(&lib.handle, row.uid, row.rev, Column::Title, "Edited title").unwrap();
        assert!(rev > row.rev);
        let db = lib.dir.join(crate::library::DB_NAME);
        assert_eq!(edited(&db, &[row.uid]).unwrap().get(&row.uid), Some(&vec![Column::Title]));
        t.reset(&src);
        assert!(t.rows.iter().any(|r| r.uid == row.uid && r.title.as_deref() == Some("Edited title")));
        // an edit from a stale row is refused (the song changed since it was read)
        assert!(set(&lib.handle, row.uid, row.rev, Column::Title, "Stale").is_err());
        // a rating: shown, no mark
        let r2 = set(&lib.handle, row.uid, rev, Column::Rating, "4").unwrap();
        assert_eq!(edited(&db, &[row.uid]).unwrap().get(&row.uid), Some(&vec![Column::Title]), "a rating is user data: no mark");
        assert!(set(&lib.handle, row.uid, r2, Column::Rating, "9").is_err(), "a rating is 0 to 5");
        assert!(revert(&lib.handle, row.uid, Column::Rating).is_err(), "only a tag reverts");
        // one-click revert: the file's value is back and the mark is gone
        revert(&lib.handle, row.uid, Column::Title).unwrap();
        assert!(edited(&db, &[row.uid]).unwrap().is_empty());
        t.reset(&src);
        assert_eq!(t.rows.iter().find(|r| r.uid == row.uid).unwrap().title.as_deref(), Some(old_title.as_str()));
        assert_eq!(t.rows.iter().find(|r| r.uid == row.uid).unwrap().rating, Some(4));
        // not editable
        assert!(set(&lib.handle, row.uid, 0, Column::Bpm, "120").is_err());
        let after = (std::fs::read(&song).unwrap(), std::fs::metadata(&song).unwrap().modified().unwrap());
        assert_eq!(before, after, "the file's bytes and time are as they were");
        drop(src);
        lib.close();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
