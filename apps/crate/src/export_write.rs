//! Q-33: what Export writes. Supports all six targets (Other/M3U, Traktor NML, rekordbox XML, Serato crates + Markers2 tags, VirtualDJ XML, Mixxx SQLite),
//! including copying/converting audio files and writing metadata/cue tags via `lofty` ONLY into the exported copies. The write rules, each with a test:
//!  1. new files only: a new folder every time, every file made with `create_new`, nothing is overwritten;
//!  2. never into another app's live data: a destination in or at Traktor's, rekordbox's, Serato's (`_Serato_`), VirtualDJ's or Mixxx's folders, or a
//!     folder holding a live `collection.nml` / `master.db`, is refused;
//!  3. never into Music: a destination inside the folder of any listed music file is refused, and the music files are only read (size and time are
//!     checked again after each copy);
//!  4. nothing is deleted: this module has no call that removes a file or a folder (a test reads the source to see that).

use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Track {
    pub title: String,
    pub artist: String,
    pub secs: Option<f64>,
    pub path: String,
    /// the library record, to read its cues from (the Traktor file)
    pub uid: Option<[u8; 16]>,
    pub bpm: Option<f64>,
    pub key: String,
    pub album: String,
    pub genre: String,
    pub comment: String,
    pub rating: Option<i64>,
    pub cues: Vec<crate::export_nml::Cue>,
}

/// A playlist: its name, the times of its slot ("12:00–13:40", or empty), and its tracks.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plist {
    pub name: String,
    pub times: String,
    pub tracks: Vec<Track>,
}

/// A gig: its folder name ("Wedding, 6 Dec") and the playlists picked, each with its number in the gig.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GigOut {
    pub root: String,
    pub lists: Vec<(usize, Plist)>,
}

#[derive(Clone, Debug, Default)]
pub struct Plan {
    pub gigs: Vec<GigOut>,
    pub playlists: Vec<Plist>,
    pub copy: bool,
    /// write a Traktor collection file (NML) in place of the M3U lists
    pub traktor: bool,
    /// the NML carries the cues, loops and grid
    pub cues: bool,
    /// Mixxx and VirtualDJ: flat M3U8 playlists, a gig's playlists named "<gig> - NN <list>"; the database file of each app (`database.xml`, `mixxxdb.sqlite`) is written beside them as a new file in the pack, never into the app's own
    pub flat: bool,
    /// Serato: crates (a gig is a crate with its playlists as sub-crates) in `_Serato_/Subcrates` inside the new folder, never in Serato's own
    pub serato: bool,
    /// rekordbox: a `rekordbox.xml` (the exchange file) in place of the playlist lists; never rekordbox's own master.db, and no CDJ stick files
    pub rekordbox: bool,
    /// VirtualDJ: a `database.xml` (songs with their cues, loops and grid) in the new folder, beside the flat playlists
    pub virtualdj: bool,
    /// Mixxx: a `mixxxdb.sqlite` (Mixxx's library tables with cues, loops and BPM) in the new folder, beside the flat playlists
    pub mixxx: bool,
    /// "Convert files the target cannot play": the type to convert to, in the copies only (None: nothing is converted)
    pub convert: Option<crate::export_convert::To>,
    /// Write library metadata tags into the exported audio copies via `lofty` (copies only; originals strictly read-only)
    pub tag: bool,
    /// Write Pioneer / CDJ USB pack (`PIONEER/rekordbox/export.pdb`, `PIONEER/USBANLZ/`, `Contents/`) inside the export folder
    pub pioneer: bool,
    /// Copy cached separated stem files (`vocals`, `drums`, `bass`, `other`) into `Stems/<Artist - Title>/` inside the export folder
    pub stems: bool,
    /// Optional override for the stems cache folder (defaults to `mashup::stems_store()`)
    pub stems_dir: Option<PathBuf>,
}

#[derive(Clone, Debug, Default)]
pub struct Written {
    pub folder: PathBuf,
    pub files: usize,
    pub copied: usize,
    pub bytes: u64,
    /// listed music files that were not on disk (not copied)
    pub missing: usize,
    /// copies that got their cue tag (Serato), copies left as they were because they already carried Serato cues or had no hot cue, and copies of a type the tag writer does not handle
    pub tagged: usize,
    pub tag_skipped: usize,
    pub tag_unsupported: usize,
    /// copies converted to another type, and files that needed it but could not be converted (copied as they are)
    pub converted: usize,
    pub convert_failed: usize,
    /// cues offered to the cue writers (the Traktor file, the rekordbox file, the Serato tags): only cues that have a millisecond position are ever in a plan
    pub cues: usize,
    /// Mixxx: songs whose sample rate could not be read, so their cues were left out
    pub cues_skipped: Vec<String>,
    /// stem files copied into `Stems/` inside the export folder
    pub stems_copied: usize,
}

/// A name a file system accepts.
pub fn safe(name: &str) -> String {
    let s: String = name.chars().map(|c| if "<>:\"/\\|?*".contains(c) || (c as u32) < 0x20 { '_' } else { c }).collect();
    let s = s.trim().trim_end_matches('.').to_string();
    if s.is_empty() { "untitled".to_string() } else { s }
}

fn all_sources(plan: &Plan) -> Vec<&str> {
    let mut seen = std::collections::HashSet::new();
    plan.gigs.iter().flat_map(|g| g.lists.iter().map(|l| &l.1)).chain(plan.playlists.iter()).flat_map(|l| l.tracks.iter()).map(|t| t.path.as_str()).filter(|p| !p.is_empty() && seen.insert(*p)).collect()
}

/// Whether `dest` is, or lies in, a folder another app keeps its live collection or database in.
pub fn live_app_folder(dest: &Path) -> Option<&'static str> {
    const NAMES: [(&str, &str); 6] = [("_serato_", "Serato"), ("native instruments", "Traktor"), ("rekordbox", "rekordbox"), ("pioneer", "rekordbox"), ("virtualdj", "VirtualDJ"), ("mixxx", "Mixxx")];
    for c in dest.components() {
        let n = c.as_os_str().to_string_lossy().to_lowercase();
        if let Some((_, app)) = NAMES.iter().find(|(k, _)| *k == n) {
            return Some(app);
        }
    }
    // a stick that already has a PIONEER folder: that is rekordbox's live export, which Export never writes into
    if dest.join("PIONEER").exists() {
        return Some("rekordbox");
    }
    // a folder that holds a live collection file
    for f in ["collection.nml", "master.db"] {
        if dest.join(f).exists() {
            return Some(if f == "master.db" { "rekordbox" } else { "Traktor" });
        }
    }
    None
}

/// The path with its nearest existing folder made absolute and canonical (a folder not made yet still compares).
fn canon(p: &Path) -> PathBuf {
    let mut rest: Vec<std::ffi::OsString> = Vec::new();
    let mut cur = p.to_path_buf();
    loop {
        if let Ok(c) = cur.canonicalize() {
            return rest.iter().rev().fold(c, |a, n| a.join(n));
        }
        match (cur.file_name().map(|n| n.to_os_string()), cur.parent().map(|x| x.to_path_buf())) {
            (Some(n), Some(par)) => {
                rest.push(n);
                cur = par;
            }
            _ => return p.to_path_buf(),
        }
    }
}

/// The destination must be a folder this export may write into: not another app's live data, and not inside the folder of any listed music file.
pub fn check_destination(dest: &Path, plan: &Plan) -> Result<(), String> {
    if let Some(app) = live_app_folder(dest) {
        return Err(format!("{} is {app}'s own folder: Export never writes there.", dest.display()));
    }
    let d = canon(dest);
    for p in all_sources(plan) {
        if let Some(parent) = Path::new(p).parent() {
            let parent = canon(parent);
            if !parent.as_os_str().is_empty() && d.starts_with(&parent) {
                return Err(format!("{} is inside a music folder: Export never writes into Music.", dest.display()));
            }
        }
    }
    Ok(())
}

/// Writes a track's library metadata tags into the exported COPY at `copy` (which must lie inside `export_root`) via `lofty`.
/// Originals are never opened for writing. Returns `Ok(true)` if tags were written, `Ok(false)` if the file format is unsupported or has no tags to write.
pub fn write_metadata_to_copy(copy: &Path, export_root: &Path, t: &Track) -> Result<bool, String> {
    use lofty::config::WriteOptions;
    use lofty::file::TaggedFileExt;
    use lofty::prelude::Accessor;
    use lofty::tag::{ItemKey, ItemValue, Tag, TagExt, TagItem};

    let c = canon(copy);
    let r = canon(export_root);
    if !c.starts_with(&r) {
        return Err(format!("{} is not inside the export folder: Export only tags copies", copy.display()));
    }
    let has_any = !t.title.trim().is_empty()
        || !t.artist.trim().is_empty()
        || !t.album.trim().is_empty()
        || !t.genre.trim().is_empty()
        || !t.comment.trim().is_empty()
        || t.bpm.is_some_and(|b| b > 0.0)
        || !t.key.trim().is_empty();
    if !has_any {
        return Ok(false);
    }
    let Ok(mut tf) = lofty::read_from_path(copy) else {
        return Ok(false);
    };
    if tf.primary_tag().is_none() && tf.first_tag().is_none() {
        let tag_type = tf.primary_tag_type();
        tf.insert_tag(Tag::new(tag_type));
    }
    let tag = if tf.primary_tag().is_some() {
        tf.primary_tag_mut()
    } else {
        tf.first_tag_mut()
    };
    let Some(tag) = tag else {
        return Ok(false);
    };
    if !t.title.trim().is_empty() {
        tag.set_title(t.title.trim().to_string());
    }
    if !t.artist.trim().is_empty() {
        tag.set_artist(t.artist.trim().to_string());
    }
    if !t.album.trim().is_empty() {
        tag.set_album(t.album.trim().to_string());
    }
    if !t.genre.trim().is_empty() {
        tag.set_genre(t.genre.trim().to_string());
    }
    if !t.comment.trim().is_empty() {
        tag.set_comment(t.comment.trim().to_string());
    }
    if let Some(bpm) = t.bpm.filter(|b| *b > 0.0) {
        let bpm_str = if (bpm - bpm.round()).abs() < 0.05 {
            format!("{}", bpm.round() as u32)
        } else {
            format!("{bpm:.2}")
        };
        tag.insert_unchecked(TagItem::new(ItemKey::Bpm, ItemValue::Text(bpm_str)));
        tag.insert_unchecked(TagItem::new(ItemKey::IntegerBpm, ItemValue::Text(format!("{}", bpm.round() as u32))));
    }
    if !t.key.trim().is_empty() {
        tag.insert_unchecked(TagItem::new(ItemKey::InitialKey, ItemValue::Text(t.key.trim().to_string())));
    }
    match tag.save_to_path(copy, WriteOptions::default()) {
        Ok(()) => Ok(true),
        Err(_) => Ok(false),
    }
}

/// A new file `<stem><ext>` in `dir` (a number is added to the stem while the name is taken); never opens an existing file.
pub(crate) fn new_file(dir: &Path, stem: &str, ext: &str) -> Result<(std::fs::File, PathBuf), String> {
    let stem = safe(stem);
    for n in 1.. {
        let name = if n == 1 { format!("{stem}{ext}") } else { format!("{stem} {n}{ext}") };
        let p = dir.join(name);
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&p) {
            Ok(f) => return Ok((f, p)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("{} could not be made: {e}", p.display())),
        }
    }
    unreachable!()
}

fn m3u(l: &Plist, rel: &HashMap<String, String>, up: &str) -> String {
    let mut s = String::from("#EXTM3U\r\n");
    for t in &l.tracks {
        let who = if t.artist.is_empty() { t.title.clone() } else { format!("{} - {}", t.artist, t.title) };
        s.push_str(&format!("#EXTINF:{},{}\r\n", t.secs.map_or(-1, |x| x.round() as i64), who));
        match rel.get(&t.path) {
            Some(r) => s.push_str(&format!("{up}{r}\r\n")),
            None => s.push_str(&format!("{}\r\n", t.path)),
        }
    }
    s
}

/// Writes the plan into a new folder under `dest`: a folder per gig with its numbered playlists (M3U) and its gig sheet, the playlists, and (with
/// `copy`) the music files under `Music`. `done` counts the bytes copied so far.
pub fn write(plan: &Plan, dest: &Path, done: &AtomicU64) -> Result<Written, String> {
    check_destination(dest, plan)?;
    std::fs::create_dir_all(dest).map_err(|e| format!("{} could not be made: {e}", dest.display()))?;
    // a new folder, named "Crate export", "Crate export 2", ...
    let mut root = dest.join("Crate export");
    let mut n = 1;
    loop {
        match std::fs::create_dir(&root) {
            Ok(()) => break,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                n += 1;
                root = dest.join(format!("Crate export {n}"));
            }
            Err(e) => return Err(format!("{} could not be made: {e}", root.display())),
        }
    }
    let mut out = Written { folder: root.clone(), ..Default::default() };
    // the music, copied (read only at the source) to Music/NNNN name; lists then point at the copies
    let mut rel: HashMap<String, String> = HashMap::new();
    if plan.copy {
        let music = root.join("Music");
        std::fs::create_dir(&music).map_err(|e| format!("{} could not be made: {e}", music.display()))?;
        for (i, p) in all_sources(plan).into_iter().enumerate() {
            let src = Path::new(p);
            let Ok(before) = std::fs::metadata(src) else {
                out.missing += 1;
                continue;
            };
            if !before.is_file() {
                out.missing += 1;
                continue;
            }
            let mut name = format!("{:04} {}", i + 1, safe(&src.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default()));
            // a type the target cannot play is decoded (read only) and written to the copy as the chosen type
            let ext = src.extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default();
            if let Some(kind) = plan.convert.filter(|_| crate::export_convert::needs(&ext)) {
                match crate::export_convert::convert(src, kind)? {
                    Some(bytes) => {
                        let stem = src.file_stem().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
                        let cname = format!("{:04} {}.{}", i + 1, safe(&stem), kind.ext());
                        let cto = music.join(&cname);
                        let mut f = std::fs::OpenOptions::new().write(true).create_new(true).open(&cto).map_err(|e| format!("{} could not be made: {e}", cto.display()))?;
                        f.write_all(&bytes).map_err(|e| format!("{} could not be written: {e}", cto.display()))?;
                        let after = std::fs::metadata(src).map_err(|e| e.to_string())?;
                        if after.len() != before.len() || after.modified().ok() != before.modified().ok() {
                            return Err(format!("{p} changed while it was converted; the export was stopped"));
                        }
                        out.copied += 1;
                        out.converted += 1;
                        out.bytes += bytes.len() as u64;
                        done.fetch_add(bytes.len() as u64, Ordering::Relaxed);
                        rel.insert(p.to_string(), format!("Music/{cname}"));
                        continue;
                    }
                    None => out.convert_failed += 1,
                }
            }
            if name.is_empty() {
                name = format!("{:04}", i + 1);
            }
            let to = music.join(&name);
            let mut input = std::fs::File::open(src).map_err(|e| format!("{p} could not be read: {e}"))?;
            let mut output = std::fs::OpenOptions::new().write(true).create_new(true).open(&to).map_err(|e| format!("{} could not be made: {e}", to.display()))?;
            let len = std::io::copy(&mut input, &mut output).map_err(|e| format!("{p} could not be copied: {e}"))?;
            output.flush().map_err(|e| e.to_string())?;
            let after = std::fs::metadata(src).map_err(|e| e.to_string())?;
            if len != before.len() || after.len() != before.len() || after.modified().ok() != before.modified().ok() {
                return Err(format!("{p} changed while it was copied; the export was stopped"));
            }
            out.copied += 1;
            out.bytes += len;
            done.fetch_add(len, Ordering::Relaxed);
            rel.insert(p.to_string(), format!("Music/{name}"));
        }
    }
    let up = if plan.copy { "../" } else { "" };
    if plan.traktor {
        // the Traktor collection file, a new file in the new folder; its entries point at the copies (absolute), or at the files where they are
        let file_of: HashMap<String, String> = rel.iter().map(|(k, v)| (k.clone(), root.join(v).display().to_string())).collect();
        let text = crate::export_nml::build(plan, &file_of);
        let (mut f, p) = new_file(&root, "collection", ".nml")?;
        f.write_all(text.as_bytes()).map_err(|e| format!("{} could not be written: {e}", p.display()))?;
        out.files += 1;
    }
    if plan.rekordbox {
        let file_of: HashMap<String, String> = rel.iter().map(|(k, v)| (k.clone(), root.join(v).display().to_string())).collect();
        let text = crate::export_rekordbox::build(plan, &file_of);
        let (mut f, p) = new_file(&root, "rekordbox", ".xml")?;
        f.write_all(text.as_bytes()).map_err(|e| format!("{} could not be written: {e}", p.display()))?;
        out.files += 1;
    }
    if plan.virtualdj {
        let file_of: HashMap<String, String> = rel.iter().map(|(k, v)| (k.clone(), root.join(v).display().to_string())).collect();
        let text = crate::export_vdj::build(plan, &file_of);
        let (mut f, p) = new_file(&root, "database", ".xml")?;
        f.write_all(text.as_bytes()).map_err(|e| format!("{} could not be written: {e}", p.display()))?;
        out.files += 1;
    }
    if plan.mixxx {
        let file_of: HashMap<String, String> = rel.iter().map(|(k, v)| (k.clone(), root.join(v).display().to_string())).collect();
        let (f, p) = new_file(&root, "mixxxdb", ".sqlite")?;
        drop(f);
        out.cues_skipped = crate::export_mixxx::write(plan, &p, &file_of)?;
        for f in &out.cues_skipped {
            eprintln!("Mixxx: sample rate of {f} could not be read; its cues are left out");
        }
        out.files += 1;
    }
    if plan.cues && (plan.traktor || plan.rekordbox || plan.serato || plan.virtualdj || plan.mixxx) {
        let mut seen = std::collections::HashSet::new();
        for t in plan.gigs.iter().flat_map(|g| g.lists.iter().map(|l| &l.1)).chain(plan.playlists.iter()).flat_map(|l| l.tracks.iter()) {
            if !t.path.is_empty() && seen.insert(t.path.clone()) {
                out.cues += t.cues.len();
            }
        }
    }
    if plan.copy && (plan.tag || (plan.serato && plan.cues)) {
        // Metadata and cue tags go into the COPIES only (each path is verified inside the new export folder; originals are never opened for writing)
        let mut seen = std::collections::HashSet::new();
        for t in plan.gigs.iter().flat_map(|g| g.lists.iter().map(|l| &l.1)).chain(plan.playlists.iter()).flat_map(|l| l.tracks.iter()) {
            let Some(r) = rel.get(&t.path) else { continue };
            if !seen.insert(t.path.clone()) {
                continue;
            }
            let copy_path = root.join(r);
            let mut meta_tagged = false;
            if plan.tag {
                if write_metadata_to_copy(&copy_path, &root, t)? {
                    meta_tagged = true;
                }
            }
            if plan.serato && plan.cues && !t.cues.is_empty() {
                match crate::export_tags::write_copy(&copy_path, &root, &t.cues)? {
                    crate::export_tags::Outcome::Written => out.tagged += 1,
                    crate::export_tags::Outcome::Skipped => {
                        if meta_tagged {
                            out.tagged += 1;
                        } else {
                            out.tag_skipped += 1;
                        }
                    }
                    crate::export_tags::Outcome::Unsupported => {
                        if meta_tagged {
                            out.tagged += 1;
                        } else {
                            out.tag_unsupported += 1;
                        }
                    }
                }
            } else if meta_tagged {
                out.tagged += 1;
            } else if plan.tag {
                out.tag_unsupported += 1;
            }
        }
    }
    if plan.serato {
        out.files += crate::export_serato::write(plan, &root, &rel)?;
    }
    if plan.pioneer {
        out.files += crate::export_pioneer::write(plan, &root, &rel)?;
    }
    if plan.stems {
        copy_stems_for_plan(plan, &root, &mut out, done)?;
    }
    let mut write_text = |dir: &Path, stem: &str, ext: &str, body: String| -> Result<(), String> {
        let (mut f, p) = new_file(dir, stem, ext)?;
        f.write_all(body.as_bytes()).map_err(|e| format!("{} could not be written: {e}", p.display()))?;
        out.files += 1;
        Ok(())
    };
    if plan.flat {
        let dir = root.join("Playlists");
        std::fs::create_dir_all(&dir).map_err(|e| format!("{} could not be made: {e}", dir.display()))?;
        for g in &plan.gigs {
            let mut sheet = format!("{}\r\n\r\n", g.root);
            for (num, l) in &g.lists {
                write_text(&dir, &format!("{} - {num:02} {}", g.root, l.name), ".m3u8", m3u(l, &rel, up))?;
                sheet.push_str(&format!("{num:02}  {}{}  ({} {})\r\n", if l.times.is_empty() { String::new() } else { format!("{}  ", l.times) }, l.name, l.tracks.len(), if l.tracks.len() == 1 { "track" } else { "tracks" }));
            }
            write_text(&root, &format!("{} - Gig sheet", g.root), ".txt", sheet)?;
        }
    }
    for g in plan.gigs.iter().filter(|_| !plan.flat && !plan.serato) {
        let dir = root.join(safe(&g.root));
        std::fs::create_dir_all(&dir).map_err(|e| format!("{} could not be made: {e}", dir.display()))?;
        let mut sheet = format!("{}\r\n\r\n", g.root);
        for (num, l) in &g.lists {
            if !plan.traktor && !plan.rekordbox {
                write_text(&dir, &format!("{num:02} {}", l.name), ".m3u8", m3u(l, &rel, up))?;
            }
            sheet.push_str(&format!("{num:02}  {}{}  ({} {})\r\n", if l.times.is_empty() { String::new() } else { format!("{}  ", l.times) }, l.name, l.tracks.len(), if l.tracks.len() == 1 { "track" } else { "tracks" }));
        }
        write_text(&dir, "Gig sheet", ".txt", sheet)?;
    }
    if !plan.playlists.is_empty() && !plan.traktor && !plan.serato && !plan.rekordbox {
        let dir = root.join("Playlists");
        std::fs::create_dir_all(&dir).map_err(|e| format!("{} could not be made: {e}", dir.display()))?;
        for l in &plan.playlists {
            write_text(&dir, &l.name, ".m3u8", m3u(l, &rel, up))?;
        }
    }
    Ok(out)
}

fn find_track_stem_dir(store: &Path, t: &Track) -> Option<PathBuf> {
    if !store.is_dir() {
        return None;
    }
    let stem_names = ["vocals", "drums", "bass", "other"];
    let has_any_stem = |dir: &Path| -> bool {
        dir.is_dir()
            && stem_names.iter().any(|s| dir.join(format!("{s}.wav")).is_file() || dir.join(format!("{s}.flac")).is_file())
    };
    let label = track_stem_label(t);
    let src = Path::new(&t.path);
    let mut candidates = vec![store.join(&label)];
    if !t.title.trim().is_empty() {
        candidates.push(store.join(safe(t.title.trim())));
    }
    if let Some(stem) = src.file_stem().and_then(|s| s.to_str()) {
        candidates.push(store.join(safe(stem)));
    }
    for cand in candidates {
        if has_any_stem(&cand) {
            return Some(cand);
        }
    }
    if src.is_file() {
        if let Some(dir) = crate::mashup::stems_entry(store, src) {
            return Some(dir);
        }
        if let Some(key) = crate::mashup::content_key(src) {
            for mode in ["vocal-model", "standard"] {
                let dir = store.join(format!("{key}-{mode}"));
                if has_any_stem(&dir) {
                    return Some(dir);
                }
            }
        }
    }
    None
}

fn track_stem_label(t: &Track) -> String {
    let artist = t.artist.trim();
    let title = t.title.trim();
    let raw = match (artist.is_empty(), title.is_empty()) {
        (false, false) => format!("{artist} - {title}"),
        (true, false) => title.to_string(),
        (false, true) => artist.to_string(),
        (true, true) => Path::new(&t.path)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Track")
            .to_string(),
    };
    let s = safe(&raw);
    if s.is_empty() { "Track".to_string() } else { s }
}

fn copy_stems_for_plan(plan: &Plan, root: &Path, out: &mut Written, done: &AtomicU64) -> Result<(), String> {
    let store = plan.stems_dir.clone().unwrap_or_else(crate::mashup::stems_store);
    let mut seen = std::collections::HashSet::new();
    let stems_root = root.join("Stems");
    for t in plan
        .gigs
        .iter()
        .flat_map(|g| g.lists.iter().map(|l| &l.1))
        .chain(plan.playlists.iter())
        .flat_map(|l| l.tracks.iter())
    {
        if t.path.is_empty() {
            continue;
        }
        let Some(src_dir) = find_track_stem_dir(&store, t) else { continue };
        if !seen.insert(t.path.clone()) {
            continue;
        }
        let dest_dir = stems_root.join(track_stem_label(t));
        let mut made_dir = false;
        for name in ["vocals", "drums", "bass", "other"] {
            let found = ["wav", "flac"]
                .iter()
                .map(|ext| (ext, src_dir.join(format!("{name}.{ext}"))))
                .find(|(_, p)| p.is_file());
            let Some((ext, src_file)) = found else { continue };
            if !made_dir {
                std::fs::create_dir_all(&dest_dir).map_err(|e| format!("{} could not be made: {e}", dest_dir.display()))?;
                made_dir = true;
            }
            let before = std::fs::metadata(&src_file).map_err(|e| e.to_string())?;
            let mut input = std::fs::File::open(&src_file).map_err(|e| format!("{} could not be read: {e}", src_file.display()))?;
            let (mut output, to) = new_file(&dest_dir, name, &format!(".{ext}"))?;
            let len = std::io::copy(&mut input, &mut output).map_err(|e| format!("{} could not be copied: {e}", to.display()))?;
            output.flush().map_err(|e| e.to_string())?;
            let after = std::fs::metadata(&src_file).map_err(|e| e.to_string())?;
            if len != before.len() || after.len() != before.len() || after.modified().ok() != before.modified().ok() {
                return Err(format!("{} changed while it was copied; the export was stopped", src_file.display()));
            }
            out.files += 1;
            out.stems_copied += 1;
            out.bytes += len;
            done.fetch_add(len, Ordering::Relaxed);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("crate-xw-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn song(dir: &Path, name: &str, n: usize) -> Track {
        let p = dir.join(name);
        std::fs::write(&p, vec![7u8; n]).unwrap();
        Track { title: name.trim_end_matches(".wav").to_string(), artist: "A".into(), secs: Some(200.0), path: p.display().to_string(), ..Default::default() }
    }

    fn plan(music: &Path) -> Plan {
        let (a, b, c) = (song(music, "a.wav", 5000), song(music, "b.wav", 300), song(music, "c.wav", 40));
        Plan {
            gigs: vec![GigOut { root: "Wedding, 6 Dec".into(), lists: vec![(1, Plist { name: "Doors".into(), times: "12:00–13:40".into(), tracks: vec![a.clone(), b.clone()] }), (3, Plist { name: "Party".into(), times: String::new(), tracks: vec![b, c] })] }],
            playlists: vec![Plist { name: "Warm-up".into(), times: String::new(), tracks: vec![a] }],
            copy: true,
            ..Default::default()
        }
    }

    #[test]
    fn the_output_matches_the_preview_and_the_lists_point_at_the_copies() {
        let (music, dest) = (scratch("m1"), scratch("d1"));
        let p = plan(&music);
        let w = write(&p, &dest, &AtomicU64::new(0)).unwrap();
        let g = w.folder.join("Wedding, 6 Dec");
        // a folder per gig, its playlists numbered as in the gig, then the gig sheet
        let mut names: Vec<String> = std::fs::read_dir(&g).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        assert_eq!(names, ["01 Doors.m3u8", "03 Party.m3u8", "Gig sheet.txt"]);
        let sheet = std::fs::read_to_string(g.join("Gig sheet.txt")).unwrap();
        assert!(sheet.contains("01  12:00–13:40  Doors  (2 tracks)") && sheet.contains("03  Party  (2 tracks)"));
        // each track once in Music (3 different files), every list entry resolves to a copy with the same bytes
        assert_eq!((w.copied, w.bytes, w.missing, w.files), (3, 5340, 0, 4));
        let list = std::fs::read_to_string(g.join("01 Doors.m3u8")).unwrap();
        let first = list.lines().find(|l| l.starts_with("../Music/")).unwrap();
        assert_eq!(std::fs::read(g.join(first)).unwrap(), vec![7u8; 5000]);
        assert!(w.folder.join("Playlists").join("Warm-up.m3u8").exists());
        let _ = std::fs::remove_dir_all(&music);
        let _ = std::fs::remove_dir_all(&dest);
    }

    #[test]
    fn rule_1_only_new_files_nothing_is_overwritten() {
        let (music, dest) = (scratch("m2"), scratch("d2"));
        let p = plan(&music);
        // a folder of the same name with a file in it
        std::fs::create_dir_all(dest.join("Crate export")).unwrap();
        std::fs::write(dest.join("Crate export").join("keep.txt"), b"mine").unwrap();
        let w = write(&p, &dest, &AtomicU64::new(0)).unwrap();
        assert_eq!(w.folder.file_name().unwrap().to_string_lossy(), "Crate export 2");
        assert_eq!(std::fs::read(dest.join("Crate export").join("keep.txt")).unwrap(), b"mine");
        // two lists with one name go into two files
        let mut q = p.clone();
        q.playlists.push(Plist { name: "Warm-up".into(), times: String::new(), tracks: vec![] });
        let w2 = write(&q, &dest, &AtomicU64::new(0)).unwrap();
        let n = std::fs::read_dir(w2.folder.join("Playlists")).unwrap().count();
        assert_eq!(n, 2);
        let _ = std::fs::remove_dir_all(&music);
        let _ = std::fs::remove_dir_all(&dest);
    }

    #[test]
    fn rule_2_another_apps_live_data_is_refused() {
        let music = scratch("m3");
        let p = plan(&music);
        for bad in ["C:/Users/x/Documents/Native Instruments/Traktor 3.11", "C:/Users/x/AppData/Roaming/Pioneer/rekordbox", "D:/_Serato_", "C:/Users/x/Documents/VirtualDJ", "C:/Users/x/AppData/Local/Mixxx/lib"] {
            let r = write(&p, Path::new(bad), &AtomicU64::new(0));
            assert!(r.is_err(), "{bad} must be refused");
            assert!(!Path::new(bad).exists(), "nothing was made at {bad}");
        }
        // a folder that holds a live collection file or database
        let d = scratch("d3");
        std::fs::write(d.join("collection.nml"), b"<NML/>").unwrap();
        assert!(write(&p, &d, &AtomicU64::new(0)).is_err());
        assert_eq!(std::fs::read(d.join("collection.nml")).unwrap(), b"<NML/>");
        let d2 = scratch("d3b");
        std::fs::write(d2.join("master.db"), b"x").unwrap();
        assert!(write(&p, &d2, &AtomicU64::new(0)).is_err());
        let _ = std::fs::remove_dir_all(&music);
        let _ = std::fs::remove_dir_all(&d);
        let _ = std::fs::remove_dir_all(&d2);
    }

    #[test]
    fn rule_3_music_is_never_written_into_and_only_read() {
        let music = scratch("m4");
        let p = plan(&music);
        let stamp = |f: &str| {
            let m = std::fs::metadata(music.join(f)).unwrap();
            (m.len(), m.modified().unwrap())
        };
        let before = (stamp("a.wav"), stamp("b.wav"), stamp("c.wav"));
        // a destination in the music folder (or under it) is refused
        assert!(write(&p, &music, &AtomicU64::new(0)).is_err());
        assert!(write(&p, &music.join("export"), &AtomicU64::new(0)).is_err());
        assert_eq!(std::fs::read_dir(&music).unwrap().count(), 3, "no file was added to Music");
        // a good destination: the music is unchanged by the copy
        let dest = scratch("d4");
        write(&p, &dest, &AtomicU64::new(0)).unwrap();
        assert_eq!((stamp("a.wav"), stamp("b.wav"), stamp("c.wav")), before);
        let _ = std::fs::remove_dir_all(&music);
        let _ = std::fs::remove_dir_all(&dest);
    }

    #[test]
    fn without_copying_the_lists_hold_the_original_paths_and_no_music_folder_is_made() {
        let (music, dest) = (scratch("m5"), scratch("d5"));
        let mut p = plan(&music);
        p.copy = false;
        let w = write(&p, &dest, &AtomicU64::new(0)).unwrap();
        assert_eq!((w.copied, w.bytes), (0, 0));
        assert!(!w.folder.join("Music").exists());
        let list = std::fs::read_to_string(w.folder.join("Playlists").join("Warm-up.m3u8")).unwrap();
        assert!(list.contains(&p.playlists[0].tracks[0].path));
        let _ = std::fs::remove_dir_all(&music);
        let _ = std::fs::remove_dir_all(&dest);
    }

    #[test]
    fn traktor_writes_a_new_collection_file_that_points_at_the_copies_and_leaves_the_live_collection_alone() {
        let (music, dest, live) = (scratch("m6"), scratch("d6"), scratch("l6"));
        // the user's own collection, somewhere else: its bytes must stay
        let own = live.join("collection.nml");
        std::fs::write(&own, b"<NML>mine</NML>").unwrap();
        let mut p = plan(&music);
        p.traktor = true;
        p.cues = true;
        let w = write(&p, &dest, &AtomicU64::new(0)).unwrap();
        // a new file in the new folder, no M3U lists, the gig sheet still written
        let nml = w.folder.join("collection.nml");
        assert!(nml.is_file());
        assert!(!w.folder.join("Playlists").exists());
        assert!(!w.folder.join("Wedding, 6 Dec").join("01 Doors.m3u8").exists());
        assert!(w.folder.join("Wedding, 6 Dec").join("Gig sheet.txt").is_file());
        // every entry of it resolves to a copy in the export folder, with the bytes of the original
        let mut got = Vec::new();
        let (_, rep) = crate::nml::reader::read_nml(std::fs::read(&nml).unwrap().as_slice(), |t| got.push(t));
        assert_eq!((rep.error, rep.tracks), (None, 3));
        for t in &got {
            let f = Path::new(&t.path);
            assert!(f.starts_with(&w.folder.join("Music")) && f.is_file(), "{} must be a copy", t.path);
        }
        // a second export is a second folder; the first collection file is not touched
        let first = std::fs::read(&nml).unwrap();
        let w2 = write(&p, &dest, &AtomicU64::new(0)).unwrap();
        assert_ne!(w2.folder, w.folder);
        assert_eq!(std::fs::read(&nml).unwrap(), first);
        // the live collection is untouched, and Traktor's own folders are refused for the file
        assert_eq!(std::fs::read(&own).unwrap(), b"<NML>mine</NML>");
        assert!(write(&p, &live, &AtomicU64::new(0)).is_err());
        assert!(write(&p, Path::new("C:/Users/x/Documents/Native Instruments/Traktor Pro 4"), &AtomicU64::new(0)).is_err());
        assert_eq!(std::fs::read(&own).unwrap(), b"<NML>mine</NML>");
        // the music is only read; nothing is removed by the Traktor writer either
        assert_eq!(std::fs::read_dir(&music).unwrap().count(), 3);
        assert!(!include_str!("export_nml.rs").contains("remove_") && !include_str!("export_nml.rs").contains("rename("));
        for d in [&music, &dest, &live] {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    #[test]
    fn traktor_without_copying_points_at_the_files_where_they_are() {
        let (music, dest) = (scratch("m7"), scratch("d7"));
        let mut p = plan(&music);
        p.traktor = true;
        p.copy = false;
        let w = write(&p, &dest, &AtomicU64::new(0)).unwrap();
        assert!(!w.folder.join("Music").exists());
        let mut got = Vec::new();
        crate::nml::reader::read_nml(std::fs::read(w.folder.join("collection.nml")).unwrap().as_slice(), |t| got.push(t.path));
        got.sort();
        let mut own: Vec<String> = ["a.wav", "b.wav", "c.wav"].iter().map(|f| music.join(f).display().to_string().replace('/', "\\")).collect();
        own.sort();
        assert_eq!(got, own);
        let _ = std::fs::remove_dir_all(&music);
        let _ = std::fs::remove_dir_all(&dest);
    }

    #[test]
    fn mixxx_writes_flat_playlists_named_for_the_gig_and_no_database() {
        let (music, dest, live) = (scratch("m8"), scratch("d8"), scratch("l8"));
        // the user's own Mixxx library, somewhere else: its bytes must stay
        let own = live.join("mixxxdb.sqlite");
        std::fs::write(&own, b"SQLite mine").unwrap();
        let mut p = plan(&music);
        p.flat = true;
        let w = write(&p, &dest, &AtomicU64::new(0)).unwrap();
        let mut names: Vec<String> = std::fs::read_dir(w.folder.join("Playlists")).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        // flat: gig playlists carry the gig's name and number, then the library playlist; no folder per gig and no database
        assert_eq!(names, ["Warm-up.m3u8", "Wedding, 6 Dec - 01 Doors.m3u8", "Wedding, 6 Dec - 03 Party.m3u8"]);
        assert!(w.folder.join("Wedding, 6 Dec - Gig sheet.txt").is_file());
        assert!(!w.folder.join("Wedding, 6 Dec").exists());
        assert!(!w.folder.join("mixxxdb.sqlite").exists() && !w.folder.join("collection.nml").exists());
        // every list entry resolves to a copy
        let list = std::fs::read_to_string(w.folder.join("Playlists").join("Wedding, 6 Dec - 01 Doors.m3u8")).unwrap();
        let first = list.lines().find(|l| l.starts_with("../Music/")).unwrap();
        assert_eq!(std::fs::read(w.folder.join("Playlists").join(first)).unwrap(), vec![7u8; 5000]);
        // the live Mixxx data is untouched and Mixxx's own folders are refused
        assert!(write(&p, Path::new("C:/Users/x/AppData/Local/Mixxx"), &AtomicU64::new(0)).is_err());
        assert_eq!(std::fs::read(&own).unwrap(), b"SQLite mine");
        assert_eq!(std::fs::read_dir(&music).unwrap().count(), 3);
        for d in [&music, &dest, &live] {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    #[test]
    fn virtualdj_writes_flat_playlists_and_never_its_own_database() {
        let (music, dest, live) = (scratch("m9"), scratch("d9"), scratch("l9"));
        // the user's own VirtualDJ database, somewhere else: its bytes must stay
        let own = live.join("database.xml");
        std::fs::write(&own, b"<VirtualDJ_Database>mine</VirtualDJ_Database>").unwrap();
        let mut p = plan(&music);
        p.flat = true;
        let w = write(&p, &dest, &AtomicU64::new(0)).unwrap();
        let mut names: Vec<String> = std::fs::read_dir(w.folder.join("Playlists")).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        assert_eq!(names, ["Warm-up.m3u8", "Wedding, 6 Dec - 01 Doors.m3u8", "Wedding, 6 Dec - 03 Party.m3u8"]);
        assert!(!w.folder.join("database.xml").exists() && !w.folder.join("Wedding, 6 Dec").exists());
        // the lists point at copies with the original bytes; the music is only read
        let list = std::fs::read_to_string(w.folder.join("Playlists").join("Wedding, 6 Dec - 03 Party.m3u8")).unwrap();
        let first = list.lines().find(|l| l.starts_with("../Music/")).unwrap();
        assert_eq!(std::fs::read(w.folder.join("Playlists").join(first)).unwrap().len(), 300);
        assert_eq!(std::fs::read_dir(&music).unwrap().count(), 3);
        // VirtualDJ's folders and a folder holding a live database are refused; the live file is untouched
        for bad in ["C:/Users/x/Documents/VirtualDJ", "D:/VirtualDJ/Playlists"] {
            assert!(write(&p, Path::new(bad), &AtomicU64::new(0)).is_err(), "{bad}");
        }
        assert_eq!(std::fs::read(&own).unwrap(), b"<VirtualDJ_Database>mine</VirtualDJ_Database>");
        for d in [&music, &dest, &live] {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    #[test]
    fn serato_writes_crates_with_sub_crates_as_new_files_and_never_into_a_live_serato_folder() {
        let (music, dest, live) = (scratch("m10"), scratch("d10"), scratch("l10"));
        // the user's own _Serato_ folder, somewhere else: its files must stay as they are
        let own = live.join("_Serato_").join("Subcrates");
        std::fs::create_dir_all(&own).unwrap();
        std::fs::write(own.join("Mine.crate"), b"mine").unwrap();
        let mut p = plan(&music);
        p.serato = true;
        let w = write(&p, &dest, &AtomicU64::new(0)).unwrap();
        let sub = w.folder.join("_Serato_").join("Subcrates");
        let mut names: Vec<String> = std::fs::read_dir(&sub).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        // the gig is a crate, its numbered playlists are sub-crates (parent%%child), the library playlist is a crate of its own
        assert_eq!(names, ["Warm-up.crate", "Wedding, 6 Dec%%01 Doors.crate", "Wedding, 6 Dec%%03 Party.crate", "Wedding, 6 Dec.crate"]);
        assert!(w.folder.join("Wedding, 6 Dec - Gig sheet.txt").is_file());
        assert!(!w.folder.join("Playlists").exists() && !w.folder.join("Wedding, 6 Dec").exists());
        // the crates read back: the order of the list, each path pointing at the copy (relative to the drive root, "/" separators)
        let (v, t) = crate::export_serato::tests::read(&std::fs::read(sub.join("Wedding, 6 Dec%%01 Doors.crate")).unwrap());
        assert_eq!(v, "1.0/Serato ScratchLive Crate");
        assert_eq!(t.len(), 2);
        assert!(t[0].ends_with("Crate export/Music/0001 a.wav") && t[1].ends_with("Crate export/Music/0002 b.wav") && !t[0].contains('\\') && !t[0].contains(':'), "{t:?}");
        assert_eq!(std::fs::read(w.folder.join("Music").join("0001 a.wav")).unwrap().len(), 5000);
        assert_eq!(crate::export_serato::tests::read(&std::fs::read(sub.join("Wedding, 6 Dec.crate")).unwrap()).1.len(), 0);
        // a second export is a new folder; the first is not touched
        let first = std::fs::read(sub.join("Warm-up.crate")).unwrap();
        let w2 = write(&p, &dest, &AtomicU64::new(0)).unwrap();
        assert_ne!(w2.folder, w.folder);
        assert_eq!(std::fs::read(sub.join("Warm-up.crate")).unwrap(), first);
        // Serato's own folders are refused as a destination; the live crate is untouched; Music is only read
        for bad in ["D:/_Serato_", "D:/_Serato_/Subcrates", "C:/Users/x/Music/_Serato_"] {
            assert!(write(&p, Path::new(bad), &AtomicU64::new(0)).is_err(), "{bad}");
        }
        assert!(write(&p, &live.join("_Serato_"), &AtomicU64::new(0)).is_err());
        assert_eq!(std::fs::read(own.join("Mine.crate")).unwrap(), b"mine");
        assert_eq!(std::fs::read_dir(&own).unwrap().count(), 1);
        assert_eq!(std::fs::read_dir(&music).unwrap().count(), 3);
        let src = include_str!("export_serato.rs");
        assert!(!src.contains("remove_") && !src.contains("rename(") && !src.contains("truncate"), "the Serato writer never deletes, renames or truncates");
        for d in [&music, &dest, &live] {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    #[test]
    fn rekordbox_writes_a_new_xml_that_points_at_the_copies_and_never_touches_master_db() {
        let (music, stick, folder, live) = (scratch("m11"), scratch("s11"), scratch("f11"), scratch("l11"));
        // the user's own rekordbox database, somewhere else: its bytes must stay
        std::fs::write(live.join("master.db"), b"encrypted mine").unwrap();
        let mut p = plan(&music);
        p.rekordbox = true;
        p.cues = true;
        // the stick and the folder of "A USB stick and a folder": each gets its own complete export
        let (w1, w2) = (write(&p, &stick, &AtomicU64::new(0)).unwrap(), write(&p, &folder, &AtomicU64::new(0)).unwrap());
        for w in [&w1, &w2] {
            let xml = w.folder.join("rekordbox.xml");
            assert!(xml.is_file());
            assert!(!w.folder.join("Playlists").exists() && !w.folder.join("PIONEER").exists(), "no M3U lists, and no CDJ stick files are claimed");
            let el = crate::export_rekordbox::tests::elements(&std::fs::read_to_string(&xml).unwrap());
            let tracks: Vec<_> = el.iter().filter(|e| e.0 == "TRACK" && e.1.iter().any(|a| a.0 == "Location")).collect();
            assert_eq!(tracks.len(), 3);
            assert_eq!((w.copied, w.missing), (3, 0));
            // every entry names a copy that exists in this export
            for t in tracks {
                let loc = &t.1.iter().find(|a| a.0 == "Location").unwrap().1;
                assert!(loc.starts_with("file://localhost/") && loc.contains("Crate%20export"), "{loc}");
            }
            assert_eq!(std::fs::read(w.folder.join("Music").join("0001 a.wav")).unwrap().len(), 5000);
        }
        // a second export is a new folder; the first xml is not touched
        let first = std::fs::read(w1.folder.join("rekordbox.xml")).unwrap();
        let w3 = write(&p, &stick, &AtomicU64::new(0)).unwrap();
        assert_ne!(w3.folder, w1.folder);
        assert_eq!(std::fs::read(w1.folder.join("rekordbox.xml")).unwrap(), first);
        // rekordbox's own folders and a folder holding a live master.db are refused; the live database is untouched
        for bad in ["C:/Users/x/AppData/Roaming/Pioneer/rekordbox", "C:/Users/x/Documents/rekordbox"] {
            assert!(write(&p, Path::new(bad), &AtomicU64::new(0)).is_err(), "{bad}");
        }
        assert!(write(&p, &live, &AtomicU64::new(0)).is_err());
        assert_eq!(std::fs::read(live.join("master.db")).unwrap(), b"encrypted mine");
        assert_eq!(std::fs::read_dir(&music).unwrap().count(), 3, "Music is only read");
        let src = include_str!("export_rekordbox.rs");
        assert!(!src.contains("remove_") && !src.contains("rename("), "the rekordbox writer never deletes or renames");
        for d in [&music, &stick, &folder, &live] {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    #[test]
    fn a_stick_that_already_has_a_pioneer_folder_is_refused() {
        let (music, stick) = (scratch("m12"), scratch("s12"));
        let p = plan(&music);
        std::fs::create_dir_all(stick.join("PIONEER").join("rekordbox")).unwrap();
        std::fs::write(stick.join("PIONEER").join("rekordbox").join("export.pdb"), b"live").unwrap();
        let r = write(&p, &stick, &AtomicU64::new(0));
        assert!(r.is_err());
        assert_eq!(std::fs::read(stick.join("PIONEER").join("rekordbox").join("export.pdb")).unwrap(), b"live");
        assert_eq!(std::fs::read_dir(&stick).unwrap().count(), 1, "nothing was added to the stick");
        let _ = std::fs::remove_dir_all(&music);
        let _ = std::fs::remove_dir_all(&stick);
    }

    #[test]
    fn serato_cues_go_into_the_copies_only_and_the_originals_keep_their_bytes() {
        let (music, dest) = (scratch("m13"), scratch("d13"));
        let mp3 = music.join("a.mp3");
        std::fs::write(&mp3, crate::export_tags::tests::mp3_bytes()).unwrap();
        let wavp = music.join("b.wav");
        std::fs::write(&wavp, b"riff").unwrap();
        let cue = |s: i64, ms: f64| crate::export_nml::Cue { name: "c".into(), kind: 0, start_ms: ms, len_ms: 0.0, hotcue: s };
        let a = Track { title: "a".into(), path: mp3.display().to_string(), cues: vec![cue(0, 500.0)], ..Default::default() };
        let b = Track { title: "b".into(), path: wavp.display().to_string(), cues: vec![cue(1, 900.0)], ..Default::default() };
        let mut p = Plan { playlists: vec![Plist { name: "P".into(), times: String::new(), tracks: vec![a, b] }], copy: true, serato: true, cues: true, ..Default::default() };
        let before = (std::fs::read(&mp3).unwrap(), std::fs::read(&wavp).unwrap());
        let stamp = std::fs::metadata(&mp3).unwrap().modified().unwrap();
        let w = write(&p, &dest, &AtomicU64::new(0)).unwrap();
        // the originals are byte-identical (and not even touched); the mp3 copy carries the tag, the wav copy was left as it was
        assert_eq!((std::fs::read(&mp3).unwrap(), std::fs::read(&wavp).unwrap()), before);
        assert_eq!(std::fs::metadata(&mp3).unwrap().modified().unwrap(), stamp);
        assert_eq!((w.tagged, w.tag_skipped, w.tag_unsupported), (1, 0, 1));
        let copy = std::fs::read(w.folder.join("Music").join("0001 a.mp3")).unwrap();
        assert!(copy.len() > before.0.len() && copy.ends_with(&before.0));
        assert_eq!(std::fs::read(w.folder.join("Music").join("0002 b.wav")).unwrap(), before.1);
        // copy off: nothing is tagged (the tag option needs copies), cues off: nothing either
        p.copy = false;
        assert_eq!(write(&p, &dest, &AtomicU64::new(0)).unwrap().tagged, 0);
        p.copy = true;
        p.cues = false;
        assert_eq!(write(&p, &dest, &AtomicU64::new(0)).unwrap().tagged, 0);
        assert_eq!(std::fs::read(&mp3).unwrap(), before.0);
        let _ = std::fs::remove_dir_all(&music);
        let _ = std::fs::remove_dir_all(&dest);
    }

    #[test]
    fn convert_makes_the_new_type_in_the_copy_only_and_the_original_keeps_its_bytes() {
        let (music, dest) = (scratch("m14"), scratch("d14"));
        let ogg = music.join("a.ogg");
        std::fs::write(&ogg, include_bytes!("../tests/fixtures/tiny.ogg")).unwrap();
        let mp3 = music.join("b.mp3");
        std::fs::write(&mp3, include_bytes!("../tests/fixtures/tiny.mp3")).unwrap();
        let junk = music.join("c.wma");
        std::fs::write(&junk, b"not audio at all").unwrap();
        let t = |p: &std::path::Path| Track { title: "t".into(), path: p.display().to_string(), ..Default::default() };
        let mut p = Plan { playlists: vec![Plist { name: "P".into(), times: String::new(), tracks: vec![t(&ogg), t(&mp3), t(&junk)] }], copy: true, convert: Some(crate::export_convert::To::Aiff16), ..Default::default() };
        let before = (std::fs::read(&ogg).unwrap(), std::fs::read(&mp3).unwrap(), std::fs::read(&junk).unwrap());
        let stamp = std::fs::metadata(&ogg).unwrap().modified().unwrap();
        let w = write(&p, &dest, &AtomicU64::new(0)).unwrap();
        let m = w.folder.join("Music");
        // the ogg became an AIFF that decodes; the playable mp3 was copied as it is; the file that cannot be decoded was copied as it is and counted
        let aiff = m.join("0001 a.aiff");
        let d = crate::prelisten::decode(&aiff).unwrap();
        assert!(d.sr == 44100 && d.data.len() > 40_000);
        assert_eq!(std::fs::read(m.join("0002 b.mp3")).unwrap(), before.1);
        assert_eq!(std::fs::read(m.join("0003 c.wma")).unwrap(), before.2);
        assert_eq!((w.copied, w.converted, w.convert_failed), (3, 1, 1));
        assert!(!m.join("0001 a.ogg").exists());
        // the originals: same bytes, not touched
        assert_eq!((std::fs::read(&ogg).unwrap(), std::fs::read(&mp3).unwrap(), std::fs::read(&junk).unwrap()), before);
        assert_eq!(std::fs::metadata(&ogg).unwrap().modified().unwrap(), stamp);
        // MP3 320 as the choice
        p.convert = Some(crate::export_convert::To::Mp3_320);
        let w2 = write(&p, &dest, &AtomicU64::new(0)).unwrap();
        assert!(w2.folder.join("Music").join("0001 a.mp3").is_file());
        // convert off: the ogg is copied as an ogg
        p.convert = None;
        let w3 = write(&p, &dest, &AtomicU64::new(0)).unwrap();
        assert_eq!(std::fs::read(w3.folder.join("Music").join("0001 a.ogg")).unwrap(), before.0);
        assert_eq!(std::fs::read_dir(&music).unwrap().count(), 3, "Music is only read");
        let src = include_str!("export_convert.rs").split("#[cfg(test)]").next().unwrap();
        assert!(!src.contains("remove_") && !src.contains("rename("), "the converter never deletes or renames");
        let _ = std::fs::remove_dir_all(&music);
        let _ = std::fs::remove_dir_all(&dest);
    }

    #[test]
    fn the_export_counts_only_the_cues_it_writes_and_each_song_once() {
        let (music, dest) = (scratch("m15"), scratch("d15"));
        let c = |s: i64, ms: f64| crate::export_nml::Cue { name: "c".into(), kind: 0, start_ms: ms, len_ms: 0.0, hotcue: s };
        let a = Track { title: "a".into(), path: music.join("a.wav").display().to_string(), cues: vec![c(0, 10.0), c(1, 20.0)], ..Default::default() };
        let b = Track { title: "b".into(), path: music.join("b.wav").display().to_string(), cues: vec![], ..Default::default() };
        let mut p = Plan { playlists: vec![Plist { name: "P".into(), times: String::new(), tracks: vec![a.clone(), b.clone()] }, Plist { name: "Q".into(), times: String::new(), tracks: vec![a] }], traktor: true, cues: true, ..Default::default() };
        assert_eq!(write(&p, &dest, &AtomicU64::new(0)).unwrap().cues, 2, "a song in two playlists counts once; a song with no positioned cue adds none");
        p.cues = false;
        assert_eq!(write(&p, &dest, &AtomicU64::new(0)).unwrap().cues, 0);
        p.cues = true;
        p.traktor = false;
        assert_eq!(write(&p, &dest, &AtomicU64::new(0)).unwrap().cues, 0, "the Other target writes no cues");
        let _ = std::fs::remove_dir_all(&music);
        let _ = std::fs::remove_dir_all(&dest);
    }

    /// A 1-second mono 16-bit WAV at `rate` Hz (a real header, so a rate can be read back from it).
    fn wav_file(path: &Path, rate: u32) {
        let data = vec![0u8; rate as usize * 2];
        let mut b = Vec::new();
        b.extend_from_slice(b"RIFF");
        b.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
        b.extend_from_slice(b"WAVEfmt ");
        b.extend_from_slice(&16u32.to_le_bytes());
        b.extend_from_slice(&[1, 0, 1, 0]);
        b.extend_from_slice(&rate.to_le_bytes());
        b.extend_from_slice(&(rate * 2).to_le_bytes());
        b.extend_from_slice(&[2, 0, 16, 0]);
        b.extend_from_slice(b"data");
        b.extend_from_slice(&(data.len() as u32).to_le_bytes());
        b.extend_from_slice(&data);
        std::fs::write(path, b).unwrap();
    }

    /// The sample gig as Export builds it: three real songs at three sample rates (44.1, 48 and 96 kHz) with BPM, a grid, a hot cue and a loop; two numbered
    /// playlists in the gig, a library playlist, and a smart playlist (its rule already resolved to the songs that match, as the export thread hands it over).
    fn rc_plan(music: &Path) -> Plan {
        use crate::export_nml::Cue;
        let cue = |name: &str, kind: i64, start_ms: f64, len_ms: f64, hotcue: i64| Cue { name: name.into(), kind, start_ms, len_ms, hotcue };
        let mut tracks = Vec::new();
        for (i, (name, rate, bpm)) in [("a.wav", 44_100u32, 122.0f64), ("b.wav", 48_000, 124.0), ("c.wav", 96_000, 126.0)].into_iter().enumerate() {
            let p = music.join(name);
            wav_file(&p, rate);
            tracks.push(Track {
                title: format!("Sample track {}", i + 1),
                artist: format!("Artist {}", i + 1),
                secs: Some(1.0),
                path: p.display().to_string(),
                bpm: Some(bpm),
                key: "8A".into(),
                cues: vec![cue("AutoGrid", 4, 40.0, 0.0, -1), cue("Drop", 0, 500.0, 0.0, 1), cue("Loop", 5, 700.0, 250.0, -1)],
                ..Default::default()
            });
        }
        Plan {
            gigs: vec![GigOut {
                root: "Sample wedding and party, 6 Dec".into(),
                lists: vec![(1, Plist { name: "Doors".into(), times: "12:00\u{2013}13:40".into(), tracks: vec![tracks[0].clone(), tracks[1].clone()] }), (3, Plist { name: "Party".into(), times: String::new(), tracks: vec![tracks[2].clone(), tracks[0].clone()] })],
            }],
            playlists: vec![
                Plist { name: "Warm-up".into(), times: String::new(), tracks: vec![tracks[0].clone()] },
                Plist { name: "Smart: 124-128, 4+ stars".into(), times: String::new(), tracks: vec![tracks[1].clone(), tracks[2].clone()] },
            ],
            copy: true,
            cues: true,
            ..Default::default()
        }
    }

    /// Nothing but the export folder is written: no PIONEER folder, nothing outside `dest`, the music folder holds only its three songs.
    fn rc_only_the_export_folder(w: &Written, dest: &Path, music: &Path) {
        assert!(w.folder.starts_with(dest), "{:?}", w.folder);
        assert!(!w.folder.join("PIONEER").exists() && !dest.join("PIONEER").exists());
        assert_eq!(std::fs::read_dir(music).unwrap().count(), 3, "the music is only read");
        assert_eq!(std::fs::read_dir(dest).unwrap().count(), 1, "one new export folder");
    }

    #[test]
    fn rc_traktor_export_of_the_sample_gig_has_bpm_cues_and_all_four_playlists() {
        let (music, dest) = (scratch("rc1m"), scratch("rc1d"));
        let mut p = rc_plan(&music);
        p.traktor = true;
        let w = write(&p, &dest, &AtomicU64::new(0)).unwrap();
        rc_only_the_export_folder(&w, &dest, &music);
        let bytes = std::fs::read(w.folder.join("collection.nml")).unwrap();
        let mut got = Vec::new();
        let (tree, rep) = crate::nml::reader::read_nml(bytes.as_slice(), |x| got.push(x));
        assert_eq!((rep.error.clone(), rep.tracks, rep.duplicates), (None, 3, 0), "each song once");
        for (i, bpm) in [122.0, 124.0, 126.0].into_iter().enumerate() {
            assert_eq!(got[i].bpm, Some(bpm), "BPM of song {}", i + 1);
            // the grid, the hot cue (button 1) and the loop with its length
            assert_eq!(got[i].cues.len(), 3);
            assert!(got[i].cues.iter().any(|c| c.hotcue == 1 && c.start_ms == 500.0 && c.name == "Drop"));
            assert!(got[i].path.contains("Crate export") && got[i].path.contains("Music"), "points at the copy: {}", got[i].path);
        }
        let root = &tree[0];
        assert_eq!(root.children.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["Sample wedding and party, 6 Dec", "Warm-up", "Smart: 124-128, 4+ stars"]);
        assert_eq!(root.children[0].children.iter().map(|c| (c.name.as_str(), c.tracks.len())).collect::<Vec<_>>(), [("01 Doors", 2), ("03 Party", 2)]);
        assert_eq!(root.children[2].tracks.len(), 2, "the smart playlist is written as the songs it matched");
        let text = String::from_utf8(bytes).unwrap();
        assert!(text.contains("<TEMPO BPM=\"124.000000\"") && text.contains("TYPE=\"5\"") && text.contains("<GRID BPM=\"122.000000\">"));
        for d in [&music, &dest] {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    #[test]
    fn rc_rekordbox_export_of_the_sample_gig_has_tempo_marks_and_all_four_playlists() {
        let (music, dest) = (scratch("rc2m"), scratch("rc2d"));
        let mut p = rc_plan(&music);
        p.rekordbox = true;
        let w = write(&p, &dest, &AtomicU64::new(0)).unwrap();
        rc_only_the_export_folder(&w, &dest, &music);
        let el = crate::export_rekordbox::tests::elements(&std::fs::read_to_string(w.folder.join("rekordbox.xml")).unwrap());
        let get = |e: &(String, Vec<(String, String)>), k: &str| e.1.iter().find(|a| a.0 == k).map(|a| a.1.clone()).unwrap_or_default();
        let tracks: Vec<_> = el.iter().filter(|e| e.0 == "TRACK" && !get(e, "Location").is_empty()).collect();
        assert_eq!(tracks.iter().map(|t| get(t, "AverageBpm")).collect::<Vec<_>>(), ["122.00", "124.00", "126.00"]);
        assert_eq!(el.iter().filter(|e| e.0 == "TEMPO").count(), 3);
        assert_eq!(el.iter().filter(|e| e.0 == "POSITION_MARK").count(), 6, "a hot cue and a loop per song");
        assert!(el.iter().any(|e| e.0 == "POSITION_MARK" && get(e, "Type") == "4" && get(e, "Start") == "0.700" && get(e, "End") == "0.950"));
        let names: Vec<(String, String)> = el.iter().filter(|e| e.0 == "NODE").map(|n| (get(n, "Name"), get(n, "Type"))).collect();
        assert_eq!(names, [("ROOT", "0"), ("Sample wedding and party, 6 Dec", "0"), ("01 Doors", "1"), ("03 Party", "1"), ("Warm-up", "1"), ("Smart: 124-128, 4+ stars", "1")].map(|(a, b)| (a.to_string(), b.to_string())));
        for d in [&music, &dest] {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    #[test]
    fn rc_serato_export_of_the_sample_gig_has_the_gig_crate_its_sub_crates_and_the_library_crates() {
        let (music, dest) = (scratch("rc3m"), scratch("rc3d"));
        let mut p = rc_plan(&music);
        p.serato = true;
        let w = write(&p, &dest, &AtomicU64::new(0)).unwrap();
        rc_only_the_export_folder(&w, &dest, &music);
        let sub = w.folder.join("_Serato_").join("Subcrates");
        let mut names: Vec<String> = std::fs::read_dir(&sub).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        assert_eq!(names.len(), 5, "{names:?}");
        for want in ["Sample wedding and party, 6 Dec%%01 Doors.crate", "Sample wedding and party, 6 Dec%%03 Party.crate", "Sample wedding and party, 6 Dec.crate", "Warm-up.crate"] {
            assert!(names.iter().any(|n| n == want), "{want} in {names:?}");
        }
        assert!(names.iter().any(|n| n.starts_with("Smart") && n.ends_with("124-128, 4+ stars.crate")), "the smart playlist is a crate of its own: {names:?}");
        let (v, t) = crate::export_serato::tests::read(&std::fs::read(sub.join("Sample wedding and party, 6 Dec%%03 Party.crate")).unwrap());
        assert_eq!((v.as_str(), t.len()), ("1.0/Serato ScratchLive Crate", 2));
        assert!(t[0].contains("Crate export/Music/") && !t[0].contains(':') && !t[0].contains('\\'), "{t:?}");
        for d in [&music, &dest] {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    #[test]
    fn rc_virtualdj_export_of_the_sample_gig_has_a_database_with_beats_cues_and_the_flat_playlists() {
        let (music, dest) = (scratch("rc4m"), scratch("rc4d"));
        let mut p = rc_plan(&music);
        p.flat = true;
        p.virtualdj = true;
        let w = write(&p, &dest, &AtomicU64::new(0)).unwrap();
        rc_only_the_export_folder(&w, &dest, &music);
        let x = std::fs::read_to_string(w.folder.join("database.xml")).unwrap();
        assert!(x.starts_with("<?xml") && x.contains("<VirtualDJ_Database Version=\"8.1\">") && x.trim_end().ends_with("</VirtualDJ_Database>"));
        assert_eq!(x.matches("<Song ").count(), 3, "each song once");
        // Scan Bpm is the seconds between two beats; positions are seconds; the loop carries its length
        for (bpm, rate_free) in [(122.0f64, ()), (124.0, ()), (126.0, ())] {
            let _ = rate_free;
            assert!(x.contains(&format!("Bpm=\"{:.6}\"", 60.0 / bpm)), "{bpm}");
        }
        assert_eq!(x.matches("Type=\"beatgrid\"").count(), 3);
        assert_eq!(x.matches("Type=\"cue\"").count(), 3);
        assert!(x.contains("Pos=\"0.700000\" Size=\"0.250000\"") && x.contains("Type=\"loop\""));
        assert!(x.contains("FilePath=\"") && x.contains("Crate export\\Music\\"), "points at the copies");
        let mut lists: Vec<String> = std::fs::read_dir(w.folder.join("Playlists")).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        lists.sort();
        assert_eq!(lists.len(), 4);
        for d in [&music, &dest] {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    #[test]
    fn rc_mixxx_export_of_the_sample_gig_has_a_library_at_each_files_own_rate_with_cues_and_playlists() {
        let (music, dest) = (scratch("rc5m"), scratch("rc5d"));
        let mut p = rc_plan(&music);
        p.flat = true;
        p.mixxx = true;
        let w = write(&p, &dest, &AtomicU64::new(0)).unwrap();
        rc_only_the_export_folder(&w, &dest, &music);
        assert!(w.cues_skipped.is_empty(), "every rate was readable: {:?}", w.cues_skipped);
        let c = rusqlite::Connection::open(w.folder.join("mixxxdb.sqlite")).unwrap();
        let n = |sql: &str| c.query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap();
        assert_eq!(n("SELECT count(*) FROM library"), 3);
        assert_eq!((n("SELECT samplerate FROM library WHERE title = 'Sample track 1'"), n("SELECT samplerate FROM library WHERE title = 'Sample track 2'"), n("SELECT samplerate FROM library WHERE title = 'Sample track 3'")), (44_100, 48_000, 96_000));
        assert_eq!(n("SELECT cast(bpm AS INTEGER) FROM library WHERE title = 'Sample track 3'"), 126);
        // positions are frames at the song's own rate: the hot cue at 0.5 s of the 96 kHz song is frame 48000, its loop at 0.7 s for 0.25 s
        assert_eq!(n("SELECT position FROM cues c JOIN library l ON l.id = c.track_id WHERE l.title = 'Sample track 3' AND c.type = 1"), 48_000);
        assert_eq!(n("SELECT position FROM cues c JOIN library l ON l.id = c.track_id WHERE l.title = 'Sample track 2' AND c.type = 4"), 33_600);
        assert_eq!(n("SELECT length FROM cues c JOIN library l ON l.id = c.track_id WHERE l.title = 'Sample track 2' AND c.type = 4"), 12_000);
        assert_eq!(n("SELECT count(*) FROM Playlists"), 4);
        assert_eq!(n("SELECT count(*) FROM PlaylistTracks"), 7, "2 + 2 + 1 + 2");
        drop(c);
        for d in [&music, &dest] {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    #[test]
    fn rule_4_this_module_never_removes_a_file_or_a_folder() {
        let src = include_str!("export_write.rs");
        let code = &src[..src.find("#[cfg(test)]").unwrap()];
        for call in ["remove_file", "remove_dir", "remove_dir_all", ".truncate(", "fs::rename", "OpenOptions::new().write(true).open"] {
            assert!(!code.replace("//!", "").lines().filter(|l| !l.trim_start().starts_with("//")).any(|l| l.contains(call)), "{call} is not allowed in the export writer");
        }
    }

    #[test]
    fn metadata_tags_write_into_exported_copies_only_via_lofty_and_leave_originals_unchanged() {
        use lofty::file::TaggedFileExt;
        use lofty::prelude::Accessor;
        use lofty::tag::ItemKey;

        let (music, dest) = (scratch("meta_m"), scratch("meta_d"));
        let mp3 = music.join("a.mp3");
        let flac = music.join("b.flac");
        std::fs::write(&mp3, crate::export_tags::tests::mp3_bytes()).unwrap();
        std::fs::write(&flac, crate::export_tags::tests::flac_bytes()).unwrap();
        let before_mp3 = std::fs::read(&mp3).unwrap();
        let before_flac = std::fs::read(&flac).unwrap();
        let stamp_mp3 = std::fs::metadata(&mp3).unwrap().modified().unwrap();

        let t1 = Track {
            title: "Edited Title".into(),
            artist: "DJ Test".into(),
            album: "Club Pack".into(),
            genre: "House".into(),
            comment: "Peak opener".into(),
            bpm: Some(126.0),
            key: "8A".into(),
            path: mp3.display().to_string(),
            ..Default::default()
        };
        let t2 = Track {
            title: "Flac Track".into(),
            artist: "Artist B".into(),
            bpm: Some(124.5),
            key: "9A".into(),
            path: flac.display().to_string(),
            ..Default::default()
        };
        let p = Plan {
            playlists: vec![Plist { name: "Set".into(), times: String::new(), tracks: vec![t1.clone(), t2] }],
            copy: true,
            traktor: true,
            tag: true,
            ..Default::default()
        };
        let w = write(&p, &dest, &AtomicU64::new(0)).unwrap();
        assert_eq!(w.tagged, 2);
        // Originals are strictly byte-identical and untouched
        assert_eq!(std::fs::read(&mp3).unwrap(), before_mp3);
        assert_eq!(std::fs::read(&flac).unwrap(), before_flac);
        assert_eq!(std::fs::metadata(&mp3).unwrap().modified().unwrap(), stamp_mp3);

        // Exported copies carry the written metadata tags via lofty
        let copy_mp3 = w.folder.join("Music").join("0001 a.mp3");
        let tf_mp3 = lofty::read_from_path(&copy_mp3).unwrap();
        let tag_mp3 = tf_mp3.primary_tag().unwrap();
        assert_eq!(tag_mp3.title().as_deref(), Some("Edited Title"));
        assert_eq!(tag_mp3.artist().as_deref(), Some("DJ Test"));
        assert_eq!(tag_mp3.album().as_deref(), Some("Club Pack"));
        assert_eq!(tag_mp3.genre().as_deref(), Some("House"));
        assert_eq!(tag_mp3.comment().as_deref(), Some("Peak opener"));
        assert_eq!(tag_mp3.get_string(&ItemKey::Bpm).or_else(|| tag_mp3.get_string(&ItemKey::IntegerBpm)), Some("126"));
        assert_eq!(tag_mp3.get_string(&ItemKey::InitialKey), Some("8A"));

        let copy_flac = w.folder.join("Music").join("0002 b.flac");
        let tf_flac = lofty::read_from_path(&copy_flac).unwrap();
        let tag_flac = tf_flac.primary_tag().unwrap();
        assert_eq!(tag_flac.title().as_deref(), Some("Flac Track"));
        assert_eq!(tag_flac.artist().as_deref(), Some("Artist B"));
        assert_eq!(tag_flac.get_string(&ItemKey::Bpm), Some("124.50"));
        assert_eq!(tag_flac.get_string(&ItemKey::InitialKey), Some("9A"));

        // Direct call on an original file outside the export root is refused
        assert!(write_metadata_to_copy(&mp3, &w.folder, &t1).is_err());
        assert_eq!(std::fs::read(&mp3).unwrap(), before_mp3);

        let _ = std::fs::remove_dir_all(&music);
        let _ = std::fs::remove_dir_all(&dest);
    }

    #[test]
    fn pioneer_usb_pack_writes_pioneer_tree_inside_new_export_folder_only() {
        let (music, dest) = (scratch("m-pio"), scratch("d-pio"));
        let mut p = plan(&music);
        p.rekordbox = true;
        p.pioneer = true;
        p.cues = true;
        p.playlists[0].tracks[0].cues.push(crate::export_nml::Cue {
            name: "Intro".into(),
            kind: 0,
            hotcue: 0,
            start_ms: 1500.0,
            len_ms: 0.0,
        });
        let w = write(&p, &dest, &AtomicU64::new(0)).unwrap();
        assert!(w.folder.join("rekordbox.xml").is_file());
        assert!(w.folder.join("PIONEER").join("rekordbox").join("export.pdb").is_file());
        assert!(w.folder.join("Contents").is_dir());
        assert!(crate::rb_usb::read(&w.folder).is_ok());
        let _ = std::fs::remove_dir_all(&music);
        let _ = std::fs::remove_dir_all(&dest);
    }

    #[test]
    fn stems_export_copies_cached_stems_into_stems_folder_safely() {
        let (music, dest, stems_dir) = (scratch("m-stems"), scratch("d-stems"), scratch("s-stems"));
        let mut p = plan(&music);
        p.playlists[0].tracks[0].artist = "DJ Alpha".into();
        p.playlists[0].tracks[0].title = "Sunrise".into();
        let track_stems = stems_dir.join("DJ Alpha - Sunrise");
        std::fs::create_dir_all(&track_stems).unwrap();
        std::fs::write(track_stems.join("vocals.wav"), b"VOCAL").unwrap();
        std::fs::write(track_stems.join("drums.wav"), b"DRUMS").unwrap();
        std::fs::write(track_stems.join("bass.wav"), b"BASS").unwrap();
        std::fs::write(track_stems.join("other.wav"), b"OTHER").unwrap();
        let before = std::fs::read(track_stems.join("vocals.wav")).unwrap();

        p.stems = true;
        p.stems_dir = Some(stems_dir.clone());
        let w = write(&p, &dest, &AtomicU64::new(0)).unwrap();
        assert_eq!(w.stems_copied, 4);
        let out_dir = w.folder.join("Stems").join("DJ Alpha - Sunrise");
        assert_eq!(std::fs::read(out_dir.join("vocals.wav")).unwrap(), b"VOCAL");
        assert_eq!(std::fs::read(out_dir.join("drums.wav")).unwrap(), b"DRUMS");
        assert_eq!(std::fs::read(out_dir.join("bass.wav")).unwrap(), b"BASS");
        assert_eq!(std::fs::read(out_dir.join("other.wav")).unwrap(), b"OTHER");
        assert_eq!(std::fs::read(track_stems.join("vocals.wav")).unwrap(), before);
        let _ = std::fs::remove_dir_all(&music);
        let _ = std::fs::remove_dir_all(&dest);
        let _ = std::fs::remove_dir_all(&stems_dir);
    }
}
