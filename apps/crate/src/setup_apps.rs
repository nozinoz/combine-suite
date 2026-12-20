//! Q-65c: step 7 of the setup guide, "Keep your other DJ apps working". After the copy, Traktor and rekordbox still point at the old locations: Crate writes an UPDATED collection
//! file for each (the Traktor `collection.nml`, a rekordbox XML export) as a NEW file in `<library>/Updated collections/`, with every track that was copied (the copy's journal says
//! verified) pointing at its new place and everything else exactly as it was. The app's own file is only read (never edited, moved or deleted), nothing is written into a
//! folder of the app itself, and the user imports the new file when he is ready.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Discovers the installed DECKS (or legacy Harvesta) executable in priority order:
/// 1. `CRATE_DECKS_EXE` / `CRATE_HARVESTA_EXE` environment overrides
/// 2. `%LOCALAPPDATA%\Combine\bin\decks\decks.exe`
/// 3. `%LOCALAPPDATA%\Combine\apps\decks\decks.exe`
/// 4. `decks.exe` adjacent to the running Crate executable
/// 5. `C:\DECKS` and `%LOCALAPPDATA%\Programs\DECKS`
/// 6. Legacy `C:\Harvesta-portable` and `%LOCALAPPDATA%\Programs\Harvesta`
pub fn find_decks_exe() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("CRATE_DECKS_EXE").or_else(|| std::env::var_os("CRATE_HARVESTA_EXE")) {
        if !p.is_empty() {
            return Some(PathBuf::from(p));
        }
    }
    let local_appdata = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    let current_exe_dir = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf));
    find_decks_exe_in(
        local_appdata.as_deref(),
        current_exe_dir.as_deref(),
        Path::new(r"C:\DECKS"),
        Path::new(r"C:\Harvesta-portable"),
    )
}

fn find_exe_in_dir(dir: &Path, prefixes: &[&str]) -> Option<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe"))
                && p.file_name().is_some_and(|n| {
                    let lo = n.to_string_lossy().to_ascii_lowercase();
                    prefixes.iter().any(|pfx| lo.starts_with(pfx))
                })
        })
        .collect();
    found.sort_by_key(|p| {
        let is_exact_decks = p.file_name().is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case("decks.exe"));
        let mtime = std::fs::metadata(p).and_then(|m| m.modified()).ok();
        (is_exact_decks, mtime)
    });
    found.pop()
}

pub fn find_decks_exe_in(
    local_appdata: Option<&Path>,
    current_exe_dir: Option<&Path>,
    system_decks_dir: &Path,
    legacy_portable_dir: &Path,
) -> Option<PathBuf> {
    if let Some(la) = local_appdata {
        let suite_bin = la.join("Combine").join("bin").join("decks").join("decks.exe");
        if suite_bin.is_file() {
            return Some(suite_bin);
        }
        let suite_apps = la.join("Combine").join("apps").join("decks").join("decks.exe");
        if suite_apps.is_file() {
            return Some(suite_apps);
        }
    }
    if let Some(dir) = current_exe_dir {
        let adj = dir.join("decks.exe");
        if adj.is_file() {
            return Some(adj);
        }
    }
    if let Some(hit) = find_exe_in_dir(system_decks_dir, &["decks"]) {
        return Some(hit);
    }
    if let Some(la) = local_appdata {
        let prog_decks = la.join("Programs").join("DECKS");
        if let Some(hit) = find_exe_in_dir(&prog_decks, &["decks"]) {
            return Some(hit);
        }
    }
    if let Some(hit) = find_exe_in_dir(legacy_portable_dir, &["decks", "harvesta"]) {
        return Some(hit);
    }
    if let Some(la) = local_appdata {
        let prog_harvesta = la.join("Programs").join("Harvesta");
        if let Some(hit) = find_exe_in_dir(&prog_harvesta, &["decks", "harvesta"]) {
            return Some(hit);
        }
    }
    None
}

/// The copy journal's finished files: old path to new path (only what was copied and verified).
pub fn moved(lib_dir: &Path) -> HashMap<String, String> {
    std::fs::read_to_string(lib_dir.join("setup-copy.txt"))
        .map(|t| t.lines().filter_map(|l| l.strip_prefix("done\t").and_then(|r| r.split_once('\t')).map(|(a, b)| (a.to_string(), b.to_string()))).collect())
        .unwrap_or_default()
}

/// Traktor's path key for a Windows path, case-insensitively matched ("C:/:Users/:me/:a.mp3" in lower case).
fn tkey(p: &str) -> String {
    crate::export_nml::key_of(p).to_lowercase()
}

/// A Traktor collection with the moved tracks pointing at their copies: LOCATION (DIR, FILE, VOLUME) of each entry, and the playlists' PRIMARYKEY. Returns the new text and the
/// number of entries rewritten. Everything else (every other element, attribute and the text between them) is written back as it was read.
pub fn rewrite_nml(text: &str, moved: &HashMap<String, String>) -> Result<(String, usize), String> {
    use quick_xml::events::{BytesStart, Event};
    let map: HashMap<String, &String> = moved.iter().map(|(k, v)| (tkey(k), v)).collect();
    let mut reader = quick_xml::Reader::from_str(text);
    let mut writer = quick_xml::Writer::new(Vec::new());
    let mut n = 0;
    let fix = |e: &BytesStart<'_>, n: &mut usize| -> Result<BytesStart<'static>, String> {
        let name = String::from_utf8_lossy(e.name().as_ref()).to_string();
        let attrs: Vec<(String, String)> = e.attributes().flatten().map(|a| (String::from_utf8_lossy(a.key.as_ref()).to_string(), a.unescape_value().map(|v| v.to_string()).unwrap_or_default())).collect();
        let get = |k: &str| attrs.iter().find(|a| a.0 == k).map(|a| a.1.clone()).unwrap_or_default();
        let mut out = BytesStart::new(name.clone());
        let mut changed: Option<Vec<(String, String)>> = None;
        if name == "LOCATION" {
            let key = format!("{}{}{}", get("VOLUME"), get("DIR"), get("FILE")).to_lowercase();
            if let Some(new) = map.get(&key) {
                let (vol, dir, file) = crate::export_nml::location(new);
                *n += 1;
                changed = Some(vec![("DIR".into(), dir), ("FILE".into(), file), ("VOLUME".into(), vol)]);
            }
        } else if name == "PRIMARYKEY" && get("TYPE") == "TRACK" {
            if let Some(new) = map.get(&get("KEY").to_lowercase()) {
                changed = Some(vec![("KEY".into(), crate::export_nml::key_of(new))]);
            }
        }
        for (k, v) in &attrs {
            let v = changed.as_ref().and_then(|c| c.iter().find(|x| &x.0 == k)).map(|x| x.1.clone()).unwrap_or_else(|| v.clone());
            out.push_attribute((k.as_str(), v.as_str()));
        }
        Ok(out.into_owned())
    };
    loop {
        match reader.read_event().map_err(|e| format!("the collection could not be read: {e}"))? {
            Event::Eof => break,
            Event::Start(e) => writer.write_event(Event::Start(fix(&e, &mut n)?)),
            Event::Empty(e) => writer.write_event(Event::Empty(fix(&e, &mut n)?)),
            ev => writer.write_event(ev),
        }
        .map_err(|e| e.to_string())?;
    }
    String::from_utf8(writer.into_inner()).map(|s| (s, n)).map_err(|e| e.to_string())
}

/// The Windows path of a rekordbox Location ("file://localhost/C:/Users/me/a%20b.mp3").
fn rb_path(loc: &str) -> String {
    let p = loc.strip_prefix("file://localhost/").or_else(|| loc.strip_prefix("file:///")).unwrap_or(loc);
    let mut out = Vec::new();
    let b = p.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() + 0 && i + 2 <= b.len() - 1 {
            if let Ok(v) = u8::from_str_radix(&p[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).replace('/', "\\")
}

/// A rekordbox XML export with the moved tracks' Location pointing at their copies (the same rules as `rewrite_nml`).
pub fn rewrite_rekordbox(text: &str, moved: &HashMap<String, String>) -> Result<(String, usize), String> {
    use quick_xml::events::{BytesStart, Event};
    let map: HashMap<String, &String> = moved.iter().map(|(k, v)| (k.replace('/', "\\").to_lowercase(), v)).collect();
    let mut reader = quick_xml::Reader::from_str(text);
    let mut writer = quick_xml::Writer::new(Vec::new());
    let mut n = 0;
    let fix = |e: &BytesStart<'_>, n: &mut usize| -> BytesStart<'static> {
        let name = String::from_utf8_lossy(e.name().as_ref()).to_string();
        let mut out = BytesStart::new(name.clone());
        for a in e.attributes().flatten() {
            let k = String::from_utf8_lossy(a.key.as_ref()).to_string();
            let mut v = a.unescape_value().map(|v| v.to_string()).unwrap_or_default();
            if name == "TRACK" && k == "Location" {
                if let Some(new) = map.get(&rb_path(&v).to_lowercase()) {
                    v = crate::export_rekordbox::location(new);
                    *n += 1;
                }
            }
            out.push_attribute((k.as_str(), v.as_str()));
        }
        out.into_owned()
    };
    loop {
        match reader.read_event().map_err(|e| format!("the XML could not be read: {e}"))? {
            Event::Eof => break,
            Event::Start(e) => writer.write_event(Event::Start(fix(&e, &mut n))),
            Event::Empty(e) => writer.write_event(Event::Empty(fix(&e, &mut n))),
            ev => writer.write_event(ev),
        }
        .map_err(|e| e.to_string())?;
    }
    String::from_utf8(writer.into_inner()).map(|s| (s, n)).map_err(|e| e.to_string())
}

/// Writes `bytes` as a NEW file `<stem><ext>` in `<library>/Updated collections/` (its name is never "collection.nml": a folder holding a file of that name counts as Traktor's own) (a number is added while the name is taken); never into an app's own folder.
pub fn write_new(lib_dir: &Path, stem: &str, ext: &str, bytes: &[u8]) -> Result<PathBuf, String> {
    let dir = lib_dir.join("Updated collections");
    if let Some(app) = crate::export_write::live_app_folder(&dir) {
        return Err(format!("{} is {app}'s own folder: nothing is written there.", dir.display()));
    }
    std::fs::create_dir_all(&dir).map_err(|e| format!("{} could not be made: {e}", dir.display()))?;
    let (mut f, p) = crate::export_write::new_file(&dir, stem, ext)?;
    std::io::Write::write_all(&mut f, bytes).map_err(|e| format!("{} could not be written: {e}", p.display()))?;
    Ok(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn moved_map() -> HashMap<String, String> {
        let mut m = HashMap::new();
        m.insert("C:\\Users\\me\\Music\\House\\a b.mp3".to_string(), "C:\\CrateLibrary\\Music\\Art\\Art - a b.mp3".to_string());
        m
    }

    const NML: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"no\" ?>\n<NML VERSION=\"19\"><HEAD COMPANY=\"www.native-instruments.com\" PROGRAM=\"Traktor\"></HEAD>\n<COLLECTION ENTRIES=\"2\"><ENTRY TITLE=\"A\" ARTIST=\"X &amp; Y\"><LOCATION DIR=\"/:Users/:me/:Music/:House/:\" FILE=\"a b.mp3\" VOLUME=\"C:\" VOLUMEID=\"8efd9f99\"></LOCATION>\n<INFO BITRATE=\"320000\"></INFO>\n</ENTRY>\n<ENTRY TITLE=\"B\"><LOCATION DIR=\"/:Users/:me/:Music/:\" FILE=\"other.mp3\" VOLUME=\"C:\"></LOCATION>\n</ENTRY>\n</COLLECTION>\n<PLAYLISTS><NODE TYPE=\"FOLDER\" NAME=\"$ROOT\"><SUBNODES COUNT=\"1\"><NODE TYPE=\"PLAYLIST\" NAME=\"P\"><PLAYLIST ENTRIES=\"2\" TYPE=\"LIST\"><ENTRY><PRIMARYKEY TYPE=\"TRACK\" KEY=\"C:/:Users/:me/:Music/:House/:a b.mp3\"></PRIMARYKEY></ENTRY>\n<ENTRY><PRIMARYKEY TYPE=\"TRACK\" KEY=\"C:/:Users/:me/:Music/:other.mp3\"></PRIMARYKEY></ENTRY>\n</PLAYLIST>\n</NODE>\n</SUBNODES>\n</NODE>\n</PLAYLISTS>\n</NML>\n";

    #[test]
    fn a_traktor_collection_is_rewritten_for_the_moved_tracks_only_and_reads_back() {
        let (out, n) = rewrite_nml(NML, &moved_map()).unwrap();
        assert_eq!(n, 1);
        // read back with our own reader: the moved track points at its copy, the other is untouched, tags and cues are as they were
        let mut got = Vec::new();
        let (tree, rep) = crate::nml::reader::read_nml(out.as_bytes(), |t| got.push(t));
        assert_eq!((rep.error.clone(), rep.tracks), (None, 2));
        assert_eq!(got[0].path, "C:\\CrateLibrary\\Music\\Art\\Art - a b.mp3");
        assert_eq!((got[0].title.as_str(), got[0].artist.as_str(), got[0].bitrate), ("A", "X & Y", 320));
        assert_eq!(got[1].path, "C:\\Users\\me\\Music\\other.mp3");
        let pl = &tree[0].children[0];
        assert_eq!(pl.tracks, ["C:/:CrateLibrary/:Music/:Art/:Art - a b.mp3", "C:/:Users/:me/:Music/:other.mp3"]);
        // only the paths changed: with no moved track the text is byte for byte the same
        let (same, k) = rewrite_nml(NML, &HashMap::new()).unwrap();
        assert_eq!((k, same.as_str()), (0, NML));
    }

    #[test]
    fn a_real_collection_keeps_all_its_tracks_and_only_the_moved_ones_change() {
        let text = include_str!("../tests/fixtures/collection-3.11.1.nml");
        let mut before = Vec::new();
        let (tree_before, _) = crate::nml::reader::read_nml(text.as_bytes(), |t| before.push(t));
        assert!(before.len() > 50);
        // the first 40 are "moved" to the library
        let moved: HashMap<String, String> = before.iter().take(40).enumerate().map(|(i, t)| (t.path.clone(), format!("C:/CrateLibrary/Music/t{i}.mp3"))).collect();
        let (out, n) = rewrite_nml(text, &moved).unwrap();
        assert_eq!(n, 40);
        let mut after = Vec::new();
        let (tree_after, rep) = crate::nml::reader::read_nml(out.as_bytes(), |t| after.push(t));
        assert_eq!((rep.error, after.len()), (None, before.len()));
        for (i, (b, a)) in before.iter().zip(&after).enumerate() {
            if i < 40 {
                assert_eq!(a.path, format!(r"C:\CrateLibrary\Music\t{i}.mp3"));
            } else {
                assert_eq!(a.path, b.path);
            }
            // everything but the place is the same: title, key, BPM, cues, gain
            assert_eq!((&a.title, &a.artist, a.bpm, a.cues.len(), a.musical_key, a.perceived_db), (&b.title, &b.artist, b.bpm, b.cues.len(), b.musical_key, b.perceived_db));
        }
        // the playlists: the same shape and counts; a moved track's entry points at its new place
        fn count(n: &[crate::nml::reader::NmlNode]) -> usize {
            n.iter().map(|x| x.tracks.len() + count(&x.children)).sum()
        }
        assert_eq!(count(&tree_after), count(&tree_before));
        let all: Vec<String> = { fn walk(n: &[crate::nml::reader::NmlNode], v: &mut Vec<String>) { for x in n { v.extend(x.tracks.clone()); walk(&x.children, v); } } let mut v = Vec::new(); walk(&tree_after, &mut v); v };
        assert!(all.iter().any(|k| k.starts_with("C:/:CrateLibrary/:Music/:t")), "a playlist entry follows its track");
    }

    #[test]
    fn a_rekordbox_xml_is_rewritten_for_the_moved_tracks_only() {
        let xml = "<?xml version=\"1.0\" encoding=\"UTF-8\" ?>\n<DJ_PLAYLISTS Version=\"1.0.0\"><COLLECTION Entries=\"2\"><TRACK TrackID=\"1\" Name=\"A\" Location=\"file://localhost/C:/Users/me/Music/House/a%20b.mp3\"><TEMPO Inizio=\"0.040\" Bpm=\"124.00\" Metro=\"4/4\" Battito=\"1\"/></TRACK>\n<TRACK TrackID=\"2\" Name=\"B\" Location=\"file://localhost/C:/Users/me/Music/other.mp3\"/></COLLECTION></DJ_PLAYLISTS>\n";
        let (out, n) = rewrite_rekordbox(xml, &moved_map()).unwrap();
        assert_eq!(n, 1);
        assert!(out.contains("Location=\"file://localhost/C:/CrateLibrary/Music/Art/Art%20-%20a%20b.mp3\""), "{out}");
        assert!(out.contains("Location=\"file://localhost/C:/Users/me/Music/other.mp3\"") && out.contains("<TEMPO Inizio=\"0.040\""));
        assert_eq!(rewrite_rekordbox(xml, &HashMap::new()).unwrap().0, xml);
        assert_eq!(rb_path("file://localhost/C:/Users/me/a%20b.mp3"), "C:\\Users\\me\\a b.mp3");
    }

    #[test]
    fn the_updated_file_is_new_and_the_original_is_never_touched_or_overwritten() {
        let d = std::env::temp_dir().join(format!("crate-apps-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let orig = d.join("collection.nml");
        std::fs::write(&orig, NML).unwrap();
        let stamp = std::fs::metadata(&orig).unwrap().modified().unwrap();
        let (text, _) = rewrite_nml(&std::fs::read_to_string(&orig).unwrap(), &moved_map()).unwrap();
        let lib = d.join("lib");
        let a = write_new(&lib, "Traktor collection", ".nml", text.as_bytes()).unwrap();
        let b = write_new(&lib, "Traktor collection", ".nml", text.as_bytes()).unwrap();
        assert_ne!(a, b, "a second file gets a number, the first is not overwritten");
        assert!(a.starts_with(lib.join("Updated collections")) && a.is_file() && b.is_file());
        assert_eq!((std::fs::read_to_string(&orig).unwrap().as_str(), std::fs::metadata(&orig).unwrap().modified().unwrap()), (NML, stamp));
        // a library folder that is an app's own is refused
        assert!(write_new(Path::new("C:/Users/x/Documents/Native Instruments/Traktor Pro 4"), "collection", ".nml", b"x").is_err());
        assert!(write_new(Path::new("C:/Users/x/AppData/Roaming/Pioneer/rekordbox"), "x", ".xml", b"x").is_err());
        // the journal gives the moved tracks
        std::fs::create_dir_all(&lib).unwrap();
        std::fs::write(lib.join("setup-copy.txt"), "done\tC:\\a.mp3\tC:\\CrateLibrary\\a.mp3\nfailed\tx\n").unwrap();
        assert_eq!(moved(&lib).get("C:\\a.mp3").map(String::as_str), Some("C:\\CrateLibrary\\a.mp3"));
        let src = include_str!("setup_apps.rs").split("#[cfg(test)]").next().unwrap().to_string();
        assert!(!src.contains("remove_") && !src.contains("rename("), "nothing is deleted or renamed");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn find_decks_exe_in_prioritizes_combine_bin_over_adjacent_and_legacy() {
        let d = std::env::temp_dir().join(format!("crate-find-decks-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let la = d.join("LocalAppData");
        let adj = d.join("CurrentExe");
        let sys = d.join("SysDecks");
        let leg = d.join("LegacyHarvesta");
        for dir in [
            la.join("Combine").join("bin").join("decks"),
            la.join("Programs").join("DECKS"),
            la.join("Programs").join("Harvesta"),
            adj.clone(),
            sys.clone(),
            leg.clone(),
        ] {
            std::fs::create_dir_all(&dir).unwrap();
        }
        let legacy_exe = leg.join("harvesta_pro.exe");
        let prog_decks_exe = la.join("Programs").join("DECKS").join("decks.exe");
        let adj_exe = adj.join("decks.exe");
        let bin_exe = la.join("Combine").join("bin").join("decks").join("decks.exe");
        std::fs::write(&legacy_exe, b"exe").unwrap();
        assert_eq!(find_decks_exe_in(Some(&la), Some(&adj), &sys, &leg), Some(legacy_exe));
        std::fs::write(&prog_decks_exe, b"exe").unwrap();
        assert_eq!(find_decks_exe_in(Some(&la), Some(&adj), &sys, &leg), Some(prog_decks_exe));
        std::fs::write(&adj_exe, b"exe").unwrap();
        assert_eq!(find_decks_exe_in(Some(&la), Some(&adj), &sys, &leg), Some(adj_exe));
        std::fs::write(&bin_exe, b"exe").unwrap();
        assert_eq!(find_decks_exe_in(Some(&la), Some(&adj), &sys, &leg), Some(bin_exe));
        let _ = std::fs::remove_dir_all(&d);
    }
}
