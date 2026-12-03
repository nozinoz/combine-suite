//! Q-55d: writing a song's edited tags into its file, for Crate's OWN library copies only. A song whose file lies outside the library folder (the user's own
//! music) is refused: that file is never opened for writing. Before a write the file is copied into `<library>/backups/tags/` and the copy is checked, the
//! change is shown first (`preview`), and after the write the tags are read back; if they differ the file is put back from the backup. Nothing is deleted,
//! moved or renamed, and the backup stays. Only title, artist, album, genre, comment and year are written (the tags the table edits); rating, BPM and key are not.
use lofty::config::WriteOptions;
use lofty::file::TaggedFileExt;
use lofty::prelude::Accessor;
use lofty::tag::{Tag, TagExt};
use std::path::{Path, PathBuf};

/// One tag the write would change: its name, what the file has now and what it would hold.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub name: &'static str,
    pub from: String,
    pub to: String,
}

/// The tags to write: `(name, text)` with the library's value; empty text clears the tag.
pub type Wanted = Vec<(&'static str, String)>;

/// The library field for a tag name of `Wanted`.
pub fn field_of(name: &str) -> Option<combine_library::api::Field> {
    use combine_library::api::Field as F;
    Some(match name {
        "Title" => F::Title,
        "Artist" => F::Artist,
        "Album" => F::Album,
        "Genre" => F::Genre,
        "Comment" => F::Comment,
        "Year" => F::Year,
        _ => return None,
    })
}

/// Whether `file` is one of the library's own copies (inside its folder, outside `backups`). The user's own music is not.
pub fn is_library_copy(lib_dir: &Path, file: &Path) -> bool {
    let (Ok(d), Ok(f)) = (lib_dir.canonicalize(), file.canonicalize()) else { return false };
    f.starts_with(&d) && !f.starts_with(d.join("backups"))
}

fn current(tag: &Tag, name: &str) -> String {
    match name {
        "Title" => tag.title().map(|s| s.to_string()),
        "Artist" => tag.artist().map(|s| s.to_string()),
        "Album" => tag.album().map(|s| s.to_string()),
        "Genre" => tag.genre().map(|s| s.to_string()),
        "Comment" => tag.comment().map(|s| s.to_string()),
        "Year" => tag.year().map(|y| y.to_string()),
        _ => None,
    }
    .unwrap_or_default()
}

fn put(tag: &mut Tag, name: &str, text: &str) {
    let t = text.trim();
    match (name, t.is_empty()) {
        ("Title", false) => tag.set_title(t.to_string()),
        ("Title", true) => tag.remove_title(),
        ("Artist", false) => tag.set_artist(t.to_string()),
        ("Artist", true) => tag.remove_artist(),
        ("Album", false) => tag.set_album(t.to_string()),
        ("Album", true) => tag.remove_album(),
        ("Genre", false) => tag.set_genre(t.to_string()),
        ("Genre", true) => tag.remove_genre(),
        ("Comment", false) => tag.set_comment(t.to_string()),
        ("Comment", true) => tag.remove_comment(),
        ("Year", false) => {
            if let Ok(y) = t.parse::<u32>() {
                tag.set_year(y)
            }
        }
        ("Year", true) => tag.remove_year(),
        _ => {}
    }
}

/// What writing `wanted` would change in `file`'s tags (only the tags that differ). Read only. Refused for a file that is not a library copy.
pub fn preview(lib_dir: &Path, file: &Path, wanted: &Wanted) -> Result<Vec<Change>, String> {
    if !is_library_copy(lib_dir, file) {
        return Err("This file is not one of Crate's own copies; it is never written.".into());
    }
    let tf = lofty::read_from_path(file).map_err(|e| e.to_string())?;
    let empty = Tag::new(tf.primary_tag_type());
    let tag = tf.primary_tag().or(tf.first_tag()).unwrap_or(&empty);
    Ok(wanted
        .iter()
        .filter_map(|(n, t)| {
            let (from, to) = (current(tag, n), if *n == "Year" { t.trim().parse::<u32>().map(|y| y.to_string()).unwrap_or_default() } else { t.trim().to_string() });
            (from != to).then(|| Change { name: n, from, to })
        })
        .collect())
}

fn write_tags(file: &Path, wanted: &Wanted) -> Result<(), String> {
    let mut tf = lofty::read_from_path(file).map_err(|e| e.to_string())?;
    if tf.primary_tag().is_none() && tf.first_tag().is_none() {
        let t = Tag::new(tf.primary_tag_type());
        tf.insert_tag(t);
    }
    let tag = tf.primary_tag_mut().ok_or("no tag to write")?;
    for (n, t) in wanted {
        put(tag, n, t);
    }
    tag.save_to_path(file, WriteOptions::default()).map_err(|e| e.to_string())
}

/// Writes `wanted` into the library copy `file`. Returns the backup's path. The file is backed up first (copy checked byte for byte), the tags are read
/// back after the write, and on any failure the file is restored from the backup.
pub fn write(lib_dir: &Path, file: &Path, wanted: &Wanted) -> Result<PathBuf, String> {
    if !is_library_copy(lib_dir, file) {
        return Err("This file is not one of Crate's own copies; it is never written.".into());
    }
    let dir = lib_dir.join("backups").join("tags");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let name = file.file_name().and_then(|n| n.to_str()).unwrap_or("song");
    // never over an earlier backup: a number is added when two writes fall in the same second
    let backup = (0..)
        .map(|n| dir.join(if n == 0 { format!("{stamp}-{name}") } else { format!("{stamp}-{n}-{name}") }))
        .find(|p| !p.exists())
        .unwrap();
    std::fs::copy(file, &backup).map_err(|e| e.to_string())?;
    if std::fs::read(file).map_err(|e| e.to_string())? != std::fs::read(&backup).map_err(|e| e.to_string())? {
        return Err("The backup does not match the file; nothing was written.".into());
    }
    let result = write_tags(file, wanted).and_then(|_| {
        let tf = lofty::read_from_path(file).map_err(|e| e.to_string())?;
        let tag = tf.primary_tag().or(tf.first_tag()).ok_or("no tag after the write")?;
        let wrong: Vec<&str> = wanted
            .iter()
            .filter(|(n, t)| current(tag, n) != if *n == "Year" { t.trim().parse::<u32>().map(|y| y.to_string()).unwrap_or_default() } else { t.trim().to_string() })
            .map(|(n, _)| *n)
            .collect();
        if wrong.is_empty() {
            Ok(())
        } else {
            Err(format!("Read back differently: {}", wrong.join(", ")))
        }
    });
    if let Err(e) = result {
        let _ = std::fs::copy(&backup, file);
        return Err(format!("{e}; the file was put back from its backup."));
    }
    Ok(backup)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup(name: &str) -> (PathBuf, PathBuf, PathBuf) {
        let root = std::env::temp_dir().join(format!("crate-tagwrite-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (lib, music) = (root.join("lib"), root.join("music"));
        std::fs::create_dir_all(&lib).unwrap();
        std::fs::create_dir_all(&music).unwrap();
        (root, lib, music)
    }

    fn wanted() -> Wanted {
        vec![("Title", "New Title".into()), ("Artist", "New Artist".into()), ("Year", "1999".into()), ("Comment", "hello".into())]
    }

    #[test]
    fn a_library_copy_is_backed_up_previewed_and_written_and_a_music_file_is_refused() {
        let (root, lib, music) = setup("mp3");
        let bytes = include_bytes!("../tests/fixtures/tiny.mp3");
        let (copy, own) = (lib.join("a.mp3"), music.join("a.mp3"));
        std::fs::write(&copy, bytes).unwrap();
        std::fs::write(&own, bytes).unwrap();
        // the user's own file: no preview, no write, bytes unchanged
        assert!(preview(&lib, &own, &wanted()).is_err());
        assert!(write(&lib, &own, &wanted()).is_err());
        assert_eq!(std::fs::read(&own).unwrap(), bytes);
        // the copy: the preview lists each tag that differs, from empty to the new text
        let p = preview(&lib, &copy, &wanted()).unwrap();
        assert_eq!(p.len(), 4);
        assert_eq!((p[0].name, p[0].from.as_str(), p[0].to.as_str()), ("Title", "", "New Title"));
        assert_eq!(std::fs::read(&copy).unwrap(), bytes, "a preview writes nothing");
        // the write: backup is the old file, the tags are new
        let b = write(&lib, &copy, &wanted()).unwrap();
        assert!(b.starts_with(lib.join("backups")) && std::fs::read(&b).unwrap() == bytes);
        let tf = lofty::read_from_path(&copy).unwrap();
        let t = tf.primary_tag().or(tf.first_tag()).unwrap();
        assert_eq!((t.title().unwrap().to_string(), t.artist().unwrap().to_string(), t.year(), t.comment().unwrap().to_string()), ("New Title".into(), "New Artist".into(), Some(1999), "hello".into()));
        assert!(preview(&lib, &copy, &wanted()).unwrap().is_empty(), "nothing left to change");
        assert_eq!(std::fs::read(&own).unwrap(), bytes, "the music file is untouched");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_flac_copy_is_written_and_a_cleared_tag_is_removed() {
        let (root, lib, _) = setup("flac");
        let copy = lib.join("a.flac");
        std::fs::write(&copy, include_bytes!("../tests/fixtures/tiny.flac")).unwrap();
        write(&lib, &copy, &wanted()).unwrap();
        write(&lib, &copy, &vec![("Comment", String::new())]).unwrap();
        let tf = lofty::read_from_path(&copy).unwrap();
        let t = tf.primary_tag().or(tf.first_tag()).unwrap();
        assert_eq!(t.title().unwrap(), "New Title");
        assert!(t.comment().is_none(), "an empty value clears the tag");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_verified_write_clears_the_edited_marks_through_the_library_and_a_refused_one_keeps_them() {
        use combine_library::api::{Field, FieldEdit, FieldValue, ImportRecord};
        use combine_library::Role;
        let dir = std::env::temp_dir().join(format!("crate-tagmark-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut lib = crate::library::Library::open(&dir).unwrap();
        let file = dir.join("a.mp3");
        std::fs::write(&file, include_bytes!("../tests/fixtures/tiny.mp3")).unwrap();
        let outside = std::env::temp_dir().join(format!("crate-tagmark-out-{}.mp3", std::process::id()));
        std::fs::write(&outside, include_bytes!("../tests/fixtures/tiny.mp3")).unwrap();
        let run = lib.handle.begin_import(Role::Prep, "t", "synthetic").unwrap();
        let rec = |p: &std::path::Path| ImportRecord { title: "Old".into(), artist: "B".into(), path: p.display().to_string(), ..Default::default() };
        lib.handle.import_records(Role::Prep, run, vec![rec(&file), rec(&outside)]).unwrap();
        let (u1, u2) = (lib.handle.find_by_path(&file.display().to_string()).unwrap().unwrap(), lib.handle.find_by_path(&outside.display().to_string()).unwrap().unwrap());
        for u in [u1, u2] {
            lib.handle.edit_fields(Role::Prep, u, None, vec![FieldEdit { field: Field::Title, value: FieldValue::Text("New".into()) }]).unwrap();
        }
        let wanted: Wanted = vec![("Title", "New".into())];
        let db = dir.join(crate::library::DB_NAME);
        assert_eq!(crate::edits::edited(&db, &[u1, u2]).unwrap().len(), 2);
        // the outside file is refused: nothing is written and its mark stays
        assert!(write(&dir, &outside, &wanted).is_err());
        // the library copy: written, read back, then the library drops the mark
        write(&dir, &file, &wanted).unwrap();
        lib.handle.mark_written(Role::Prep, u1, wanted.iter().filter_map(|(n, _)| field_of(n)).collect()).unwrap();
        let m = crate::edits::edited(&db, &[u1, u2]).unwrap();
        assert!(!m.contains_key(&u1) && m.contains_key(&u2), "only the written song lost its mark");
        lib.close();
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_file(&outside);
    }

    #[test]
    fn a_dotdot_path_and_a_junction_out_of_the_library_are_refused() {
        let (root, lib, music) = setup("escape");
        let bytes = include_bytes!("../tests/fixtures/tiny.mp3");
        let own = music.join("x.mp3");
        std::fs::write(&own, bytes).unwrap();
        // (a) a path through ".." starts with the library path but lies outside it
        let dotdot = lib.join("..").join("music").join("x.mp3");
        assert!(!is_library_copy(&lib, &dotdot));
        assert!(write(&lib, &dotdot, &wanted()).is_err() && preview(&lib, &dotdot, &wanted()).is_err());
        // (b) a junction inside the library that points at the music folder
        let link = lib.join("link");
        let out = std::process::Command::new("cmd").args(["/C", "mklink", "/J"]).arg(&link).arg(&music).output().unwrap();
        assert!(out.status.success(), "junction made: {}", String::from_utf8_lossy(&out.stdout));
        let through = link.join("x.mp3");
        assert!(through.exists() && !is_library_copy(&lib, &through));
        assert!(write(&lib, &through, &wanted()).is_err());
        assert_eq!(std::fs::read(&own).unwrap(), bytes, "the music file is untouched");
        assert!(!lib.join("backups").exists(), "no backup made for a refused write");
        // remove the junction itself (not its target) before the folder is cleaned
        let _ = std::fs::remove_dir(&link);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_backup_folder_is_not_a_library_copy_and_a_missing_file_is_refused() {
        let (root, lib, _) = setup("guard");
        std::fs::create_dir_all(lib.join("backups")).unwrap();
        std::fs::write(lib.join("backups").join("x.mp3"), b"x").unwrap();
        assert!(!is_library_copy(&lib, &lib.join("backups").join("x.mp3")));
        assert!(!is_library_copy(&lib, &lib.join("nope.mp3")));
        let _ = std::fs::remove_dir_all(&root);
    }
}
