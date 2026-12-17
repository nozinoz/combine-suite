//! The write half of Import > Traktor collection: backup first, then the run, the songs in chunks, the playlists, and the report. Traktor's
//! file is not opened here at all (it was read already); the library is the only thing written.
use crate::nml::map::PathMap;
use crate::nml::reader::{read_nml, traktor_to_windows, NmlNode, NodeKind};
use crate::nml::records::to_import_record;
use crate::stage::{LibView, MatchLine, Verdict};
use std::collections::{HashMap, HashSet};
use combine_library::api::{Column, ColumnSet, Dir, Filter, ImportRecord, ListQuery, PlaylistKind, PlaylistNode, SortKey, Uid, PAGE_MAX};
use combine_library::{LibraryHandle, Role};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::{Arc, Mutex};

/// Which music file a track keeps when the import finds it already in Crate with a different music file (Q-21b). Nothing here ever deletes, moves or
/// renames a music file: "keep" only decides which file the Crate track points to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum KeepFile {
    /// the better file by quality (lossless over lossy, then bitrate, then sample rate): the Crate track points to it
    #[default]
    Better,
    /// the track keeps pointing to the file it already has
    InCrate,
    /// both files stay: the other file comes in as a track of its own
    Both,
}

/// What an import did, for the closing message.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Summary {
    pub created: usize,
    /// the path was already in the library: left alone
    pub existing: usize,
    /// every entry the file held (songs with a location, the same path twice counted once): created + existing + matched + ambiguous
    pub entries: usize,
    /// matched on the path: left alone
    pub matched_path: usize,
    /// matched on file name and length (another folder or drive): left alone
    pub matched_name: usize,
    /// several library songs fit: left alone, listed
    pub ambiguous: usize,
    /// songs already in Crate that the file lists with a different music file (found by file name or by title and length)
    pub different_file: usize,
    /// of those, tracks that now point to the better file ("Keep the better quality")
    pub pointed_to_better: usize,
    /// songs already in Crate whose rating or comment was set from the source (card 4, "Ratings, colours, comments")
    pub fields_changed: usize,
    /// songs already in Crate whose cues were replaced or got a second set, and whose grid was replaced (card 4)
    pub cues_changed: usize,
    pub grids_changed: usize,
    /// every match and ambiguity, in file order
    pub matches: Vec<MatchLine>,
    /// playlists and folders made new by this import
    pub playlists: usize,
    /// playlists and folders the library already had at the same place in the tree (same names from the root): reused, not made again
    pub playlists_matched: usize,
    /// songs added to playlists that were already there
    pub members_added: usize,
    /// songs taken out of playlists the file no longer lists them in (the songs stay in the library)
    pub members_removed: usize,
    /// reused playlists left as they were because some songs the file lists could not be found in the library (nothing is removed on a guess)
    pub lists_not_mirrored: usize,
    pub backup: String,
    /// the file was damaged part-way: what was read before that is in the library
    pub damaged: Option<String>,
}

/// An import under way on its own thread.
pub struct ImportRun {
    pub total: u64,
    pub done: Arc<AtomicU64>,
    pub phase: Arc<Mutex<String>>,
    rx: Receiver<Result<Summary, String>>,
}

impl ImportRun {
    /// An import under way on a thread of its own: `job` gets the progress counter and the phase text.
    pub fn spawn(total: u64, job: impl FnOnce(&AtomicU64, &Mutex<String>) -> Result<Summary, String> + Send + 'static) -> ImportRun {
        let (tx, rx) = channel();
        let done = Arc::new(AtomicU64::new(0));
        let phase = Arc::new(Mutex::new(String::from("Starting")));
        let (d2, p2) = (done.clone(), phase.clone());
        std::thread::spawn(move || {
            let _ = tx.send(job(&d2, &p2));
        });
        ImportRun { total, done, phase, rx }
    }

    pub fn finished(&self) -> Option<Result<Summary, String>> {
        match self.rx.try_recv() {
            Ok(r) => Some(r),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err("the import stopped unexpectedly".into())),
        }
    }
}

const CHUNK: usize = 500;

fn mapped_path(map: &PathMap, windows_path: &str) -> String {
    map.apply(windows_path).unwrap_or_else(|| windows_path.to_string())
}

/// What the playlist step knows while it walks the file's tree: what the library already had, and the counts.
pub(crate) struct Tree {
    pub(crate) existing: Vec<PlaylistNode>,
    /// library playlists already matched to a node of this file (two nodes of one name get two playlists)
    pub(crate) used: HashSet<i64>,
    pub(crate) created: usize,
    pub(crate) matched: usize,
    pub(crate) members_added: usize,
    pub(crate) members_removed: usize,
    pub(crate) not_mirrored: usize,
}

impl Tree {
    pub(crate) fn new(existing: Vec<PlaylistNode>) -> Tree {
        Tree { existing, used: HashSet::new(), created: 0, matched: 0, members_added: 0, members_removed: 0, not_mirrored: 0 }
    }
}

/// The songs a playlist holds now.
pub(crate) fn members_of(h: &LibraryHandle, playlist: i64) -> Result<HashSet<Uid>, String> {
    let (mut out, mut after) = (HashSet::new(), None);
    loop {
        let page = h
            .list_page(ListQuery { sort: SortKey::Path, dir: Dir::Asc, after: after.take(), limit: Some(PAGE_MAX), filter: Filter { playlist: Some(playlist), ..Default::default() }, columns: ColumnSet(vec![Column::Title]) })
            .map_err(|e| format!("{e:?}"))?;
        out.extend(page.rows.iter().map(|r| r.uid));
        match page.next {
            Some(n) => after = Some(n),
            None => return Ok(out),
        }
    }
}

pub(crate) fn add_nodes(h: &LibraryHandle, nodes: &[NmlNode], parent: Option<i64>, map: &PathMap, resolved: &HashMap<String, Uid>, t: &mut Tree) -> Result<(), String> {
    for node in nodes {
        // Traktor's own root folder is not a playlist of its own
        if node.name == "$ROOT" && node.kind == NodeKind::Folder {
            add_nodes(h, &node.children, parent, map, resolved, t)?;
            continue;
        }
        let kind = match node.kind {
            NodeKind::Folder => PlaylistKind::Folder,
            NodeKind::List => PlaylistKind::List,
            // a smart list comes in as a plain list (empty: Traktor keeps no members for it) with Traktor's expression kept as it was
            // written; it is not evaluated (Traktor's search text is not Crate's own search grammar)
            // (now: a rule Crate's grammar can say makes a smart list; one it cannot say stays a plain empty list keeping the expression,
            // and the tree marks it "not supported")
            NodeKind::Smart => if node.expression.as_deref().and_then(crate::traktor_rule::translate).is_some() { PlaylistKind::Smart } else { PlaylistKind::List },
        };
        let smart_rule: Option<String> = if node.kind == NodeKind::Smart { node.expression.as_deref().map(|e| crate::traktor_rule::translate(e).unwrap_or_else(|| e.to_string())) } else { None };
        // the same place in the tree (same parent, same name, folder or not) in the library already: it is reused, not made again
        let found = t.existing.iter().find(|x| x.parent == parent && x.name == node.name && (x.kind == PlaylistKind::Folder) == (kind == PlaylistKind::Folder) && !t.used.contains(&x.id)).map(|x| x.id);
        let id = match found {
            Some(id) => {
                t.used.insert(id);
                t.matched += 1;
                id
            }
            None => {
                let id = h.create_playlist(Role::Prep, parent, &node.name, kind, smart_rule.as_deref()).map_err(|e| format!("{e:?}"))?;
                t.used.insert(id);
                t.created += 1;
                id
            }
        };
        if kind == PlaylistKind::List {
            let mut uids: Vec<Uid> = Vec::new();
            for key in &node.tracks {
                let p = mapped_path(map, &traktor_to_windows(key));
                if let Some(u) = resolved.get(&p) {
                    uids.push(*u);
                } else if let Some(u) = h.find_by_path(&p).map_err(|e| format!("{e:?}"))? {
                    uids.push(u);
                }
            }
            if found.is_some() {
                let have = members_of(h, id)?;
                // the re-import mirrors the file: what the file no longer lists comes out of the list (a smart list has no members in the
                // file, so it is never emptied; and if some of the file's songs could not be found, nothing is removed on a guess)
                if node.kind == NodeKind::List {
                    if uids.len() == node.tracks.len() {
                        let want: HashSet<Uid> = uids.iter().copied().collect();
                        let gone: Vec<Uid> = have.iter().filter(|u| !want.contains(*u)).copied().collect();
                        if !gone.is_empty() {
                            t.members_removed += h.remove_playlist_items(Role::Prep, id, gone).map_err(|e| format!("{e:?}"))?;
                        }
                    } else {
                        t.not_mirrored += 1;
                    }
                }
                uids.retain(|u| !have.contains(u));
            }
            if !uids.is_empty() {
                t.members_added += h.add_playlist_items(Role::Prep, id, uids).map_err(|e| format!("{e:?}"))?;
            }
        }
        add_nodes(h, &node.children, Some(id), map, resolved, t)?;
    }
    Ok(())
}

/// The write on the calling thread, STREAMING: the file is read once and each song goes into the library in chunks of 500 and is dropped, so
/// the memory does not grow with the collection. An import whose backup failed is refused: nothing is written. The playlists come after the
/// songs (Traktor writes them after the collection).
pub fn write_import(h: &LibraryHandle, lib_dir: &Path, source: &Path, map: &PathMap, done: &AtomicU64, phase: &Mutex<String>) -> Result<Summary, String> {
    write_import_with(h, lib_dir, source, map, done, phase, KeepFile::default())
}

/// `write_import` with the choice of which music file to keep when a track is already in Crate with a different one.
pub fn write_import_with(h: &LibraryHandle, lib_dir: &Path, source: &Path, map: &PathMap, done: &AtomicU64, phase: &Mutex<String>, keep: KeepFile) -> Result<Summary, String> {
    let set = |s: &str| *phase.lock().unwrap_or_else(|e| e.into_inner()) = s.to_string();
    set("Backing up the library");
    let backup = h.backup(&lib_dir.join("backups")).map_err(|e| format!("The backup failed, so nothing was imported: {e:?}"))?;
    set("Matching songs");
    let view = LibView::load(h)?;
    let mut resolved: HashMap<String, Uid> = HashMap::new();
    set("Importing songs");
    let run = h.begin_import(Role::Prep, "Traktor collection", &source.display().to_string()).map_err(|e| format!("{e:?}"))?;
    let mut sum = Summary { backup: backup.display().to_string(), ..Default::default() };
    let file = std::fs::File::open(source).map_err(|e| format!("could not open the file: {e}"))?;
    let flush = |chunk: &mut Vec<ImportRecord>, sum: &mut Summary| -> Result<(), String> {
        if chunk.is_empty() {
            return Ok(());
        }
        let n = chunk.len() as u64;
        let s = h.import_records(Role::Prep, run, std::mem::take(chunk)).map_err(|e| format!("{e:?}"))?;
        sum.created += s.created;
        sum.existing += s.existing;
        done.fetch_add(n, Relaxed);
        Ok(())
    };
    let mut chunk: Vec<ImportRecord> = Vec::with_capacity(CHUNK);
    let mut err: Option<String> = None;
    let (tree, rep) = read_nml(std::io::BufReader::with_capacity(1 << 20, file), |t| {
        if err.is_some() {
            return;
        }
        let p = mapped_path(map, &t.path);
        sum.entries += 1;
        match view.judge_track(&p, t.seconds, &t.title, &t.artist) {
            Verdict::New => {
                let found = Path::new(&p).exists();
                {
                    let mut r = to_import_record(&t, &p, found);
                    crate::mp3_lead::correct(&mut r);
                    chunk.push(r);
                }
            }
            // the same song as a different music file, and the choice is to keep both: the other file comes in as a track of its own
            Verdict::NameLength(_) | Verdict::TitleLength(_) if keep == KeepFile::Both => {
                sum.different_file += 1;
                let found = Path::new(&p).exists();
                {
                    let mut r = to_import_record(&t, &p, found);
                    crate::mp3_lead::correct(&mut r);
                    chunk.push(r);
                }
            }
            v => {
                match &v {
                    Verdict::Path(_) => sum.matched_path += 1,
                    Verdict::NameLength(u) | Verdict::TitleLength(u) => {
                        sum.matched_name += 1;
                        sum.different_file += 1;
                        resolved.insert(p.clone(), *u);
                        // "keep the better quality": only when both files are there to be measured and the imported one is strictly better does the
                        // Crate track point to it; the old file is left where it is, untouched
                        if keep == KeepFile::Better {
                            if let Some(old) = view.path_of(u) {
                                if let (Some(nq), Some(oq)) = (crate::quality::of(Path::new(&p), t.seconds), crate::quality::of(Path::new(old), t.seconds)) {
                                    if nq > oq && h.relink(Role::Prep, *u, None, &p).is_ok() {
                                        sum.pointed_to_better += 1;
                                    }
                                }
                            }
                        }
                    }
                    _ => sum.ambiguous += 1,
                }
                sum.matches.push(MatchLine { path: p, verdict: v });
            }
        }
        if chunk.len() >= CHUNK {
            if let Err(e) = flush(&mut chunk, &mut sum) {
                err = Some(e);
            }
        }
    });
    if let Some(e) = err {
        return Err(e);
    }
    flush(&mut chunk, &mut sum)?;
    set("Making the playlists");
    let mut walk = Tree { existing: h.playlist_tree().map_err(|e| format!("{e:?}"))?, used: HashSet::new(), created: 0, matched: 0, members_added: 0, members_removed: 0, not_mirrored: 0 };
    add_nodes(h, &tree, None, map, &resolved, &mut walk)?;
    (sum.playlists, sum.playlists_matched, sum.members_added) = (walk.created, walk.matched, walk.members_added);
    (sum.members_removed, sum.lists_not_mirrored) = (walk.members_removed, walk.not_mirrored);
    if let Some(e) = &rep.error {
        sum.damaged = Some(e.clone());
    }
    let report = format!("{{\"created\":{},\"existing\":{},\"matched_path\":{},\"matched_name\":{},\"ambiguous\":{},\"playlists\":{},\"playlists_matched\":{},\"members_added\":{},\"members_removed\":{},\"backup\":{:?},\"damaged\":{}}}", sum.created, sum.existing, sum.matched_path, sum.matched_name, sum.ambiguous, sum.playlists, sum.playlists_matched, sum.members_added, sum.members_removed, sum.backup, sum.damaged.is_some());
    h.finish_import(Role::Prep, run, &report).map_err(|e| format!("{e:?}"))?;
    Ok(sum)
}

/// Start the write on a thread of its own (`total` is the song count the scan found, for the progress bar).
pub fn start_import(h: LibraryHandle, lib_dir: PathBuf, source: PathBuf, total: u64, map: PathMap, keep: KeepFile) -> ImportRun {
    let (tx, rx) = channel();
    let done = Arc::new(AtomicU64::new(0));
    let phase = Arc::new(Mutex::new(String::from("Starting")));
    let (d2, p2) = (done.clone(), phase.clone());
    std::thread::spawn(move || {
        let _ = tx.send(write_import_with(&h, &lib_dir, &source, &map, &d2, &p2, keep));
    });
    ImportRun { total, done, phase, rx }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::import::{Loaded, ReadJob};

    fn fixture(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join(name)
    }

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("crate-import-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    fn loaded(name: &str) -> Loaded {
        let job = ReadJob::start(&fixture(name));
        loop {
            if let Some(r) = job.done() {
                break r.unwrap();
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    #[test]
    fn an_import_backs_up_first_lays_songs_and_playlists_in_and_a_second_one_adds_nothing() {
        let dir = temp("w");
        let mut lib = crate::library::Library::open(&dir).unwrap();
        let l = loaded("collection-3.11.1.nml");
        let want = l.tracks.len();
        let (done, phase) = (AtomicU64::new(0), Mutex::new(String::new()));
        let src = fixture("collection-3.11.1.nml");
        let s = write_import(&lib.handle, &lib.dir, &src, &PathMap::new(), &done, &phase).expect("imports");
        assert_eq!(s.created, want);
        assert_eq!(s.existing, 0);
        assert!(Path::new(&s.backup).exists(), "the backup exists");
        assert_eq!(lib.handle.status().unwrap().records as usize, want);
        assert!(s.playlists >= 6);
        let tree = lib.handle.playlist_tree().unwrap();
        assert!(tree.iter().any(|n| n.name == "afro"), "Traktor's playlists are in the tree");
        assert!(tree.iter().all(|n| n.name != "$ROOT"), "Traktor's root folder is not a playlist");
        let s2 = write_import(&lib.handle, &lib.dir, &src, &PathMap::new(), &done, &phase).unwrap();
        assert_eq!((s2.created, s2.matched_path), (0, want), "every path is already there");
        lib.close();
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// (name, depth, kind, expression) in tree order, for the file's own tree and for the library's.
    fn flat_file(nodes: &[NmlNode], depth: usize, out: &mut Vec<(String, usize, &'static str, Option<String>)>) {
        for n in nodes {
            if n.name == "$ROOT" && n.kind == NodeKind::Folder {
                flat_file(&n.children, depth, out);
                continue;
            }
            let k = match n.kind {
                NodeKind::Folder => "folder",
                NodeKind::List | NodeKind::Smart => "list",
            };
            out.push((n.name.clone(), depth, k, n.expression.as_deref().map(|e| crate::traktor_rule::translate(e).unwrap_or_else(|| e.to_string()))));
            flat_file(&n.children, depth + 1, out);
        }
    }

    fn flat_lib(h: &LibraryHandle, parent: Option<i64>, depth: usize, out: &mut Vec<(String, usize, &'static str, Option<String>)>) {
        let tree = h.playlist_tree().unwrap();
        fn go(tree: &[combine_library::api::PlaylistNode], parent: Option<i64>, depth: usize, out: &mut Vec<(String, usize, &'static str, Option<String>)>) {
            let mut kids: Vec<_> = tree.iter().filter(|n| n.parent == parent).collect();
            kids.sort_by_key(|n| (n.position, n.id));
            for n in kids {
                let k = if n.kind == PlaylistKind::Folder { "folder" } else { "list" };
                out.push((n.name.clone(), depth, k, n.rule.clone()));
                go(tree, Some(n.id), depth + 1, out);
            }
        }
        go(&tree, parent, depth, out);
    }

    #[test]
    fn a_re_import_mirrors_the_source_a_song_dropped_from_a_playlist_leaves_it_and_stays_in_the_library() {
        let dir = temp("mirror");
        std::fs::create_dir_all(&dir).unwrap();
        let src = fixture("collection-3.11.1.nml");
        let mut lib = crate::library::Library::open(&dir.join("lib")).unwrap();
        let (done, phase) = (AtomicU64::new(0), Mutex::new(String::new()));
        let s1 = write_import(&lib.handle, &lib.dir, &src, &PathMap::new(), &done, &phase).unwrap();
        assert_eq!(s1.created, 267);
        let counts = |h: &LibraryHandle| -> Vec<(String, u64)> { h.playlist_tree().unwrap().into_iter().map(|n| (n.name, n.items)).collect() };
        let before = counts(&lib.handle);
        assert_eq!(before.iter().find(|n| n.0 == "afro").unwrap().1, 143);
        // the same file with one song taken out of "afro" (the first one it lists)
        let text = std::fs::read_to_string(&src).unwrap();
        let at = text.find("NAME=\"afro\"").unwrap();
        let first = at + text[at..].find("<ENTRY>").unwrap();
        let last = first + text[first..].find("</ENTRY>").unwrap() + "</ENTRY>".len();
        let gone_key = text[first..last].split("KEY=\"").nth(1).unwrap().split('"').next().unwrap().to_string();
        let edited = dir.join("edited.nml");
        std::fs::write(&edited, format!("{}{}", &text[..first], text[last..].trim_start_matches(['\r', '\n']))).unwrap();
        let s2 = write_import(&lib.handle, &lib.dir, &edited, &PathMap::new(), &done, &phase).unwrap();
        assert_eq!((s2.created, s2.playlists, s2.members_added, s2.members_removed, s2.lists_not_mirrored), (0, 0, 0, 1, 0), "{s2:?}");
        let after = counts(&lib.handle);
        for (name, items) in &after {
            let was = before.iter().find(|b| &b.0 == name).unwrap().1;
            assert_eq!(*items, if name == "afro" { was - 1 } else { was }, "{name}: only afro changes");
        }
        assert_eq!(lib.handle.status().unwrap().records, 267, "the song is still in the library");
        let p = mapped_path(&PathMap::new(), &traktor_to_windows(&gone_key));
        assert!(lib.handle.find_by_path(&p).unwrap().is_some());
        // the original file again puts it back, and still nothing else moves
        let s3 = write_import(&lib.handle, &lib.dir, &src, &PathMap::new(), &done, &phase).unwrap();
        assert_eq!((s3.playlists, s3.members_added, s3.members_removed), (0, 1, 0), "{s3:?}");
        assert_eq!(counts(&lib.handle), before);
        lib.close();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_same_file_imported_twice_makes_no_playlist_or_folder_twice_and_a_new_member_is_added() {
        let dir = temp("tree-twice");
        std::fs::create_dir_all(&dir).unwrap();
        let nml = dir.join("twice.nml");
        let entry = |f: &str| format!("<ENTRY TITLE=\"{f}\"><LOCATION DIR=\"/:Music/:\" FILE=\"{f}.mp3\" VOLUME=\"C:\"></LOCATION><INFO PLAYTIME=\"200\"></INFO></ENTRY>");
        let key = |f: &str| format!("<ENTRY><PRIMARYKEY TYPE=\"TRACK\" KEY=\"C:/:Music/:{f}.mp3\"></PRIMARYKEY></ENTRY>");
        let file = |opening: &[&str]| {
            format!(
                "<NML VERSION=\"19\"><COLLECTION ENTRIES=\"3\">{}{}{}</COLLECTION><PLAYLISTS><NODE TYPE=\"FOLDER\" NAME=\"$ROOT\"><SUBNODES COUNT=\"2\">\
                 <NODE TYPE=\"FOLDER\" NAME=\"Sets\"><SUBNODES COUNT=\"2\">\
                 <NODE TYPE=\"PLAYLIST\" NAME=\"Opening\"><PLAYLIST ENTRIES=\"{}\" TYPE=\"LIST\">{}</PLAYLIST></NODE>\
                 <NODE TYPE=\"SMARTLIST\" NAME=\"Fresh\"><SMARTLIST UUID=\"x\"><SEARCH_EXPRESSION VERSION=\"1\" QUERY=\"$RATING == 5\"></SEARCH_EXPRESSION></SMARTLIST></NODE>\
                 </SUBNODES></NODE>\
                 <NODE TYPE=\"PLAYLIST\" NAME=\"Loose\"><PLAYLIST ENTRIES=\"1\" TYPE=\"LIST\">{}</PLAYLIST></NODE>\
                 </SUBNODES></NODE></PLAYLISTS></NML>",
                entry("a"),
                entry("b"),
                entry("c"),
                opening.len(),
                opening.iter().map(|f| key(f)).collect::<String>(),
                key("a")
            )
        };
        let mut lib = crate::library::Library::open(&dir.join("lib")).unwrap();
        let (done, phase) = (AtomicU64::new(0), Mutex::new(String::new()));
        std::fs::write(&nml, file(&["a", "b"])).unwrap();
        let s1 = write_import(&lib.handle, &lib.dir, &nml, &PathMap::new(), &done, &phase).unwrap();
        assert_eq!((s1.playlists, s1.playlists_matched, s1.members_added), (4, 0, 3), "Sets, Opening, Fresh, Loose are new; three members");
        let tree1 = lib.handle.playlist_tree().unwrap();
        // the same file again: nothing new, nothing added
        let s2 = write_import(&lib.handle, &lib.dir, &nml, &PathMap::new(), &done, &phase).unwrap();
        assert_eq!((s2.playlists, s2.playlists_matched, s2.members_added), (0, 4, 0), "0 new playlists and folders, 0 members added: {s2:?}");
        assert_eq!(lib.handle.playlist_tree().unwrap(), tree1, "the tree is exactly as it was");
        // the file now has one more song in Opening: the playlist is updated, nothing else is made
        std::fs::write(&nml, file(&["a", "b", "c"])).unwrap();
        let s3 = write_import(&lib.handle, &lib.dir, &nml, &PathMap::new(), &done, &phase).unwrap();
        assert_eq!((s3.playlists, s3.playlists_matched, s3.members_added), (0, 4, 1), "{s3:?}");
        let t = lib.handle.playlist_tree().unwrap();
        assert_eq!(t.len(), tree1.len());
        assert_eq!(t.iter().find(|x| x.name == "Opening").unwrap().items, 3);
        lib.close();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_playlist_and_folder_tree_imports_with_folders_intact_and_every_smart_list_keeps_its_expression_unchanged() {
        for name in ["collection-3.11.1.nml", "collection-4.0.0.nml", "collection-small.nml"] {
            let dir = temp(&format!("tree-{}", name.len()));
            let mut lib = crate::library::Library::open(&dir).unwrap();
            let src = fixture(name);
            let (tree, _) = read_nml(std::io::BufReader::new(std::fs::File::open(&src).unwrap()), |_| {});
            let (done, phase) = (AtomicU64::new(0), Mutex::new(String::new()));
            write_import(&lib.handle, &lib.dir, &src, &PathMap::new(), &done, &phase).unwrap();
            let (mut want, mut got) = (Vec::new(), Vec::new());
            flat_file(&tree, 0, &mut want);
            flat_lib(&lib.handle, None, 0, &mut got);
            assert_eq!(got, want, "{name}: the same tree, same order, folders intact, every smart expression unchanged");
            // a smart list is a list with no members (not evaluated)
            for n in lib.handle.playlist_tree().unwrap().iter().filter(|n| n.rule.is_some()) {
                // a rule Crate can say is a smart list; one it cannot is an empty plain list keeping the expression
                if n.kind == PlaylistKind::List {
                    assert_eq!((n.items, crate::traktor_rule::translate(n.rule.as_deref().unwrap())), (0, None), "{name}: {}", n.name);
                }
            }
            lib.close();
            let _ = std::fs::remove_dir_all(&dir);
        }
        // the user's own copies keep no folder of theirs, so nested folders are checked on a file made for it
        let dir = temp("tree-nested");
        std::fs::create_dir_all(&dir).unwrap();
        let nml = dir.join("nested.nml");
        let entry = |f: &str| format!("<ENTRY TITLE=\"{f}\"><LOCATION DIR=\"/:Music/:\" FILE=\"{f}.mp3\" VOLUME=\"C:\"></LOCATION><INFO PLAYTIME=\"200\"></INFO></ENTRY>");
        let key = |f: &str| format!("<ENTRY><PRIMARYKEY TYPE=\"TRACK\" KEY=\"C:/:Music/:{f}.mp3\"></PRIMARYKEY></ENTRY>");
        let xml = format!(
            "<NML VERSION=\"19\"><COLLECTION ENTRIES=\"2\">{}{}</COLLECTION><PLAYLISTS><NODE TYPE=\"FOLDER\" NAME=\"$ROOT\"><SUBNODES COUNT=\"2\">             <NODE TYPE=\"FOLDER\" NAME=\"Sets\"><SUBNODES COUNT=\"2\">             <NODE TYPE=\"FOLDER\" NAME=\"Warmup\"><SUBNODES COUNT=\"2\">             <NODE TYPE=\"PLAYLIST\" NAME=\"Opening\"><PLAYLIST ENTRIES=\"2\" TYPE=\"LIST\">{}{}</PLAYLIST></NODE>             <NODE TYPE=\"SMARTLIST\" NAME=\"Fresh\"><SMARTLIST UUID=\"x\"><SEARCH_EXPRESSION VERSION=\"1\" QUERY=\"$IMPORTDATE &gt;= MONTHS_AGO(1)\"></SEARCH_EXPRESSION></SMARTLIST></NODE>             </SUBNODES></NODE>             <NODE TYPE=\"PLAYLIST\" NAME=\"Peak\"><PLAYLIST ENTRIES=\"1\" TYPE=\"LIST\">{}</PLAYLIST></NODE>             </SUBNODES></NODE>             <NODE TYPE=\"PLAYLIST\" NAME=\"Loose\"><PLAYLIST ENTRIES=\"0\" TYPE=\"LIST\"></PLAYLIST></NODE>             </SUBNODES></NODE></PLAYLISTS></NML>",
            entry("a"),
            entry("b"),
            key("a"),
            key("b"),
            key("b")
        );
        std::fs::write(&nml, xml).unwrap();
        let mut lib = crate::library::Library::open(&dir.join("lib")).unwrap();
        let (tree, _) = read_nml(std::io::BufReader::new(std::fs::File::open(&nml).unwrap()), |_| {});
        let (done, phase) = (AtomicU64::new(0), Mutex::new(String::new()));
        write_import(&lib.handle, &lib.dir, &nml, &PathMap::new(), &done, &phase).unwrap();
        let (mut want, mut got) = (Vec::new(), Vec::new());
        flat_file(&tree, 0, &mut want);
        flat_lib(&lib.handle, None, 0, &mut got);
        assert_eq!(want.iter().filter(|w| w.2 == "folder").count(), 2, "two nested folders in the file");
        assert_eq!(got, want, "folders, order and depth as in the file");
        let t = lib.handle.playlist_tree().unwrap();
        let items = |n: &str| t.iter().find(|x| x.name == n).unwrap().items;
        assert_eq!((items("Opening"), items("Peak"), items("Fresh"), items("Loose")), (2, 1, 0, 0));
        let kept = t.iter().find(|x| x.name == "Fresh").unwrap().rule.clone();
        assert_eq!(kept, want.iter().find(|w| w.0 == "Fresh").unwrap().3.clone(), "the rule is the file's expression put into Crate's grammar");
        assert_eq!(kept.unwrap(), "added:30d", "a month ago is a smart list rule");
        assert_eq!(t.iter().find(|x| x.name == "Fresh").unwrap().kind, PlaylistKind::Smart);
        lib.close();
        let _ = std::fs::remove_dir_all(&dir);
        let n = read_nml(std::io::BufReader::new(std::fs::File::open(fixture("collection-small.nml")).unwrap()), |_| {}).0;
        let mut flat = Vec::new();
        flat_file(&n, 0, &mut flat);
        assert_eq!(flat.iter().filter(|f| f.3.is_some()).count(), 3, "collection-small has three smart lists");
    }

    #[test]
    fn the_267_song_copy_stages_with_no_entry_lost_every_match_reported_and_a_reimport_creates_nothing() {
        let dir = temp("stage");
        let mut lib = crate::library::Library::open(&dir).unwrap();
        let want = loaded("collection-3.11.1.nml").tracks.len();
        assert_eq!(want, 267);
        let (done, phase) = (AtomicU64::new(0), Mutex::new(String::new()));
        let src = fixture("collection-3.11.1.nml");
        let s1 = write_import(&lib.handle, &lib.dir, &src, &PathMap::new(), &done, &phase).unwrap();
        assert_eq!(s1.entries, want);
        assert_eq!(s1.created + s1.existing + s1.matched_path + s1.matched_name + s1.ambiguous, s1.entries, "no entry lost: each is created or accounted for");
        assert_eq!(lib.handle.status().unwrap().records as usize, s1.created);
        // the same file again: every song is matched on its path, listed, none written
        let s2 = write_import(&lib.handle, &lib.dir, &src, &PathMap::new(), &done, &phase).unwrap();
        assert_eq!((s2.created, s2.entries), (0, want));
        assert_eq!(s2.matched_path + s2.ambiguous, want);
        assert_eq!(s2.matches.len(), want, "every match is reported");
        assert_eq!(lib.handle.status().unwrap().records as usize, s1.created, "no duplicates");
        // the same songs found on another drive: matched on file name and length, still no duplicates
        let mut map = PathMap::new();
        map.add(r"C:", r"Z:");
        let s3 = write_import(&lib.handle, &lib.dir, &src, &map, &done, &phase).unwrap();
        assert_eq!(s3.created, 0, "the moved copy adds nothing: {s3:?}");
        assert_eq!(s3.entries, want);
        assert_eq!(lib.handle.status().unwrap().records as usize, s1.created);
        lib.close();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_table_shows_what_was_imported_pages_sorts_and_searches_through_the_library() {
        use crate::table::{Column, LibrarySource, Table};
        let dir = temp("tbl");
        let mut lib = crate::library::Library::open(&dir).unwrap();
        let l = loaded("collection-3.11.1.nml");
        let want = l.tracks.len() as u64;
        let artist = l.tracks[3].artist.clone();
        let (done, phase) = (AtomicU64::new(0), Mutex::new(String::new()));
        write_import(&lib.handle, &lib.dir, &fixture("collection-3.11.1.nml"), &PathMap::new(), &done, &phase).unwrap();
        let src = LibrarySource(lib.handle.clone());
        let mut t = Table::new();
        t.reset(&src);
        assert_eq!(t.total, Some(want));
        assert!(!t.rows.is_empty() && t.rows.len() <= 100, "only the first page is loaded");
        assert!(t.rows.iter().filter(|r| r.length_s.is_some()).count() > 50, "Length is filled for the imported songs (from Traktor's play time)");
        t.click_header(Column::Title, &src);
        let titles: Vec<String> = t.rows.iter().map(|r| r.title.clone().unwrap_or_default().to_lowercase()).collect();
        let mut sorted = titles.clone();
        sorted.sort();
        assert_eq!(titles, sorted, "sorted by title");
        t.search = artist.clone();
        t.reset(&src);
        assert!(t.total.unwrap() >= 1 && t.total.unwrap() < want, "the search narrows: {:?}", t.total);
        assert!(t.rows.iter().any(|r| r.artist.as_deref() == Some(artist.as_str())));
        drop(src);
        lib.close();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_playlist_in_the_tree_narrows_the_table_to_its_songs_and_a_folder_to_all_lists_under_it() {
        use crate::table::{LibrarySource, Scope, Table};
        let dir = temp("tree");
        let mut lib = crate::library::Library::open(&dir).unwrap();
        let l = loaded("collection-3.11.1.nml");
        let (done, phase) = (AtomicU64::new(0), Mutex::new(String::new()));
        write_import(&lib.handle, &lib.dir, &fixture("collection-3.11.1.nml"), &PathMap::new(), &done, &phase).unwrap();
        let tree = lib.handle.playlist_tree().unwrap();
        let src = LibrarySource(lib.handle.clone());
        let mut t = Table::new();
        let mut checked = 0;
        for n in tree.iter().filter(|n| n.kind == combine_library::api::PlaylistKind::List && n.items > 0) {
            t.scope = Scope::Playlist(n.id);
            t.reset(&src);
            assert_eq!(t.total, Some(n.items), "the list {:?} shows exactly its songs", n.name);
            checked += 1;
        }
        assert!(checked >= 1, "at least one filled list was checked");
        t.scope = Scope::All;
        t.reset(&src);
        assert_eq!(t.total, Some(l.tracks.len() as u64));
        drop(src);
        lib.close();
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A 48 kHz file: the library is told the file's own rate, so the pending millisecond positions become frames at 48 kHz, not 44.1.
    #[test]
    fn a_48_khz_song_is_converted_at_its_own_rate() {
        let dir = temp("48");
        let lib = crate::library::Library::open(&dir).unwrap();
        let wav = dir.join("synthetic48.wav");
        let n = 4800u32;
        let mut w: Vec<u8> = Vec::new();
        w.extend(b"RIFF");
        w.extend((36 + n * 4).to_le_bytes());
        w.extend(b"WAVEfmt ");
        w.extend(16u32.to_le_bytes());
        w.extend([1, 0, 2, 0]);
        w.extend(48000u32.to_le_bytes());
        w.extend((48000u32 * 4).to_le_bytes());
        w.extend([4, 0, 16, 0]);
        w.extend(b"data");
        w.extend((n * 4).to_le_bytes());
        w.extend(vec![0u8; (n * 4) as usize]);
        std::fs::write(&wav, &w).unwrap();
        let rate = crate::prelisten::decode(&wav).unwrap().sr;
        assert_eq!(rate, 48000, "the rate comes from the file");
        // a one-song collection whose location is that file: two cues (2000.5 ms and 500 ms) and a grid marker
        let w = wav.display().to_string().replace('\\', "/:");
        let (vol, rest) = w.split_at(2);
        let (d, f) = rest.rsplit_once("/:").unwrap();
        let xml = format!(
            "<NML VERSION=\"19\"><COLLECTION ENTRIES=\"1\"><ENTRY TITLE=\"t\" ARTIST=\"a\"><LOCATION DIR=\"{d}/:\" FILE=\"{f}\" VOLUME=\"{vol}\"></LOCATION><TEMPO BPM=\"120.0\"></TEMPO>\
<CUE_V2 NAME=\"c\" TYPE=\"0\" START=\"2000.5\" LEN=\"0.0\" HOTCUE=\"1\"></CUE_V2><CUE_V2 NAME=\"g\" TYPE=\"4\" START=\"500.0\" LEN=\"0.0\" HOTCUE=\"0\"></CUE_V2></ENTRY></COLLECTION></NML>"
        );
        std::fs::write(dir.join("x.nml"), xml).unwrap();
        let (done, phase) = (AtomicU64::new(0), Mutex::new(String::new()));
        let s = write_import(&lib.handle, &lib.dir, &dir.join("x.nml"), &PathMap::new(), &done, &phase).unwrap();
        assert_eq!(s.created, 1);
        let uid = lib.handle.find_by_path(&wav.display().to_string()).unwrap().expect("the song is in");
        // two cues and one grid wait for frames
        // under the gig lock the first load does nothing at all: nothing is decoded, nothing is converted
        let lock = std::sync::atomic::AtomicBool::new(true);
        assert!(crate::prelisten::first_load(&lib.handle, uid, &wav, &lock).is_err());
        // a song that will not decode converts nothing
        lock.store(false, std::sync::atomic::Ordering::Relaxed);
        assert!(crate::prelisten::first_load(&lib.handle, uid, &dir.join("missing.wav"), &lock).is_err());
        // the pre-listen hook: the decoder's rate (48 kHz) goes to the library: 2 cues + 1 grid converted, then nothing left
        let (song, n) = crate::prelisten::first_load(&lib.handle, uid, &wav, &lock).unwrap();
        assert_eq!((song.sr, n), (48000, 3));
        // the exact length came with it: 4800 frames at 48 kHz = 0.1 s, shown in the table's Length column
        let page = lib
            .handle
            .list_page(combine_library::api::ListQuery {
                sort: combine_library::api::SortKey::Title,
                dir: combine_library::api::Dir::Asc,
                after: None,
                limit: Some(10),
                filter: combine_library::api::Filter::default(),
                columns: combine_library::api::ColumnSet(vec![combine_library::api::Column::Title, combine_library::api::Column::Length]),
            })
            .unwrap();
        let row = page.rows.iter().find(|r| r.uid == uid).expect("the song is listed");
        assert_eq!(row.length_s, Some(0.1), "length from the decoded frames at the file's rate");
        assert_eq!(lib.handle.convert_pending(Role::Prep, uid, rate, 0).unwrap(), 0, "nothing is left pending");
        // the real frames: round(2000.5 ms * 48000 / 1000) = 96,024 for the cue, round(500 ms * 48000 / 1000) = 24,000 for the grid; the ms stay
        let cues = lib.handle.get_cues(uid).unwrap();
        let hot = cues.iter().find(|c| c.slot == Some(1)).expect("the hot cue");
        assert_eq!((hot.pos_frames, hot.pending), (Some(96_024), false), "2000.5 ms at 48 kHz");
        assert_eq!(hot.pos_ms, Some(2000.5), "the milliseconds Traktor wrote are kept");
        assert!(hot.unverified, "still flagged unverified");
        let g = lib.handle.get_grid(uid).unwrap().expect("the grid");
        assert_eq!((g.first_frame, g.pending, g.first_ms), (Some(24_000), false, Some(500.0)));
        assert_eq!(g.bpm, Some(120.0));
        drop(lib);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Size check for the facts trim: the same 267-song import with the earlier wide fact set and with the mapped-fields-only set.
    #[test]
    fn the_trimmed_facts_are_fewer_rows_and_a_smaller_library_for_the_same_import() {
        use crate::nml::records::{facts_of, to_import_record};
        let l = loaded("collection-3.11.1.nml");
        let n = l.tracks.len();
        let rows_old: usize = l.tracks.iter().map(|t| facts_of(t, true).len()).sum();
        let rows_new: usize = l.tracks.iter().map(|t| facts_of(t, false).len()).sum();
        let mut sizes = [0u64; 2];
        for (i, all) in [true, false].into_iter().enumerate() {
            let dir = temp(&format!("facts{i}"));
            let mut lib = crate::library::Library::open(&dir).unwrap();
            let run = lib.handle.begin_import(Role::Prep, "size", "size").unwrap();
            let recs = l
                .tracks
                .iter()
                .map(|t| {
                    let mut r = to_import_record(t, &t.path, false);
                    r.facts = facts_of(t, all);
                    r
                })
                .collect();
            lib.handle.import_records(Role::Prep, run, recs).unwrap();
            lib.close();
            sizes[i] = std::fs::metadata(dir.join(crate::library::DB_NAME)).unwrap().len();
            let _ = std::fs::remove_dir_all(&dir);
        }
        eprintln!(
            "facts for {n} tracks: before {rows_old} rows ({:.1}/track, library {:.2} MB, {:.2} MB per 1000 tracks); after {rows_new} rows ({:.1}/track, library {:.2} MB, {:.2} MB per 1000 tracks)",
            rows_old as f64 / n as f64,
            sizes[0] as f64 / 1e6,
            sizes[0] as f64 / 1e6 / n as f64 * 1000.0,
            rows_new as f64 / n as f64,
            sizes[1] as f64 / 1e6,
            sizes[1] as f64 / 1e6 / n as f64 * 1000.0
        );
        assert!(rows_new < rows_old && rows_new as f64 / (n as f64) <= 16.0, "the mapped fields only");
        assert!(sizes[1] <= sizes[0]);
    }

    #[cfg(windows)]
    pub(crate) fn peak_working_set_mb() -> f64 {
        #[repr(C)]
        struct Counters {
            cb: u32,
            page_faults: u32,
            peak_working_set: usize,
            working_set: usize,
            _rest: [usize; 6],
        }
        extern "system" {
            fn GetCurrentProcess() -> isize;
            fn K32GetProcessMemoryInfo(p: isize, c: *mut Counters, cb: u32) -> i32;
        }
        let mut c = Counters { cb: std::mem::size_of::<Counters>() as u32, page_faults: 0, peak_working_set: 0, working_set: 0, _rest: [0; 6] };
        unsafe {
            K32GetProcessMemoryInfo(GetCurrentProcess(), &mut c, c.cb);
        }
        c.peak_working_set as f64 / 1e6
    }

    /// The 100,000-song measurement (run on request, never on the Yoga with this build: INDICATIVE only): synthetic NML -> read -> import into a
    /// temp library -> library size, times, peak memory of this process, then first page and search on that library. Deletes everything after.
    #[test]
    fn measure_the_100k_import() {
        // runs only when asked (CRATE_MEASURE_100K=1): it writes ~70 MB and ~1 GB of temp files
        if std::env::var_os("CRATE_MEASURE_100K").is_none() {
            return;
        }
        use crate::table::{LibrarySource, Table};
        use std::time::Instant;
        let dir = temp("m100k");
        std::fs::create_dir_all(&dir).unwrap();
        let nml = dir.join("synthetic-100k.nml");
        crate::nml::synth::write_synthetic_nml(std::io::BufWriter::new(std::fs::File::create(&nml).unwrap()), 100_000, "E:").unwrap();
        let nml_mb = std::fs::metadata(&nml).unwrap().len() as f64 / 1e6;
        let lib_dir = dir.join("lib");
        let mut lib = crate::library::Library::open(&lib_dir).unwrap();
        // the dry-run pass (counts only), then the streaming write: the peak is read after each
        let t0 = Instant::now();
        let progress = AtomicU64::new(0);
        let scan = crate::import::scan_file(&nml, &PathMap::new(), &progress).unwrap();
        let t_read = t0.elapsed();
        assert_eq!(scan.dry.tracks, 100_000);
        let mem_after_read = peak_working_set_mb();
        let t1 = Instant::now();
        let (done, phase) = (AtomicU64::new(0), Mutex::new(String::new()));
        let s = write_import(&lib.handle, &lib.dir, &nml, &PathMap::new(), &done, &phase).unwrap();
        let t_import = t1.elapsed();
        let mem_peak = peak_working_set_mb();
        assert_eq!(s.created, 100_000);
        let src = LibrarySource(lib.handle.clone());
        let mut t = Table::new();
        let t2 = Instant::now();
        t.reset(&src);
        let first = t2.elapsed();
        let mut times = Vec::new();
        for q in ["Night", "Velvet Echo", "Glass", "bpm:>120", "artist:velvet bpm:100-130", "-genre:house year:>2000", "-artist:neon -title:glass bpm:>=100", "-genre:house"] {
            t.search = q.into();
            let t3 = Instant::now();
            t.reset(&src);
            let dt = t3.elapsed();
            // the same search again straight after: what the box does once the pages are warm
            let t4 = Instant::now();
            t.reset(&src);
            let again = t4.elapsed();
            times.push((q, dt, t.total));
            eprintln!("MEASURE search {q:?}: first {dt:?}, again {again:?}, {:?} songs", t.total);
        }
        drop(src);
        lib.close();
        let db_path = lib_dir.join(crate::library::DB_NAME);
        let db_mb = std::fs::metadata(&db_path).unwrap().len() as f64 / 1e6;
        // how much of the raw entry sits in the file as plain text? (compressed entries leave none)
        let plain = {
            use std::io::Read;
            let mut f = std::io::BufReader::new(std::fs::File::open(&db_path).unwrap());
            let (mut buf, mut n, mut tail) = (vec![0u8; 1 << 20], 0u64, Vec::<u8>::new());
            loop {
                let k = f.read(&mut buf).unwrap();
                if k == 0 {
                    break;
                }
                tail.extend_from_slice(&buf[..k]);
                n += tail.windows(11).filter(|w| *w == b"<ENTRY MODI").count() as u64;
                let keep = tail.len().saturating_sub(10);
                tail.drain(..keep);
            }
            n
        };
        eprintln!("MEASURE plain-text <ENTRY occurrences in library.db: {plain}");
        eprintln!("MEASURE 100k: nml {nml_mb:.0} MB; read {t_read:?}; import {t_import:?}; library.db {db_mb:.0} MB ({:.2} MB per 1000 tracks); peak working set after read {mem_after_read:.0} MB, after import {mem_peak:.0} MB; first page (count + 100 rows) {first:?}; searches {times:?}", db_mb / 100.0);
        let _ = std::fs::remove_dir_all(&dir);
        for (q, dt, _) in &times {
            assert!(*dt < std::time::Duration::from_millis(100), "search {q:?} took {dt:?}, over 100 ms at 100,000 songs");
        }
    }

    /// Not a test of the code: a real-data run, started by hand (`cargo test --release real_import_into -- --ignored`) with CRATE_REAL_NML (a collection file,
    /// only read) and CRATE_REAL_LIB (a fresh library folder), so the screens can be shot on a library filled by a real import. Does nothing without them.
    #[test]
    #[ignore = "manual real-data runner; requires CRATE_REAL_NML and CRATE_REAL_LIB"]
    fn real_import_into() {
        let (Some(nml), Some(dir)) = (std::env::var_os("CRATE_REAL_NML"), std::env::var_os("CRATE_REAL_LIB")) else { return };
        let lib = crate::library::Library::open(Path::new(&dir)).unwrap();
        let (done, phase) = (AtomicU64::new(0), Mutex::new(String::new()));
        let s = write_import(&lib.handle, &lib.dir, Path::new(&nml), &PathMap::new(), &done, &phase).expect("imports");
        eprintln!("REAL IMPORT: {s:?}");
    }

    /// The child of the kill test below: runs one whole import into the library named by CRATE_KILL_CHILD ("<library dir>|<nml>|<songs>"), and
    /// does nothing in a normal run. It kills itself, hard (no clean-up, no flush), the moment the import is writing songs and `<songs>` of them are
    /// in: a fixed point in the run, so no sleep and no race with the machine's load.
    #[test]
    fn kill_child_entry() {
        let Some(spec) = std::env::var_os("CRATE_KILL_CHILD") else { return };
        let spec = spec.to_string_lossy().to_string();
        let mut parts = spec.split('|');
        let (dir, nml) = (parts.next().unwrap(), parts.next().unwrap());
        let target: u64 = parts.next().unwrap().parse().unwrap();
        let lib = crate::library::Library::open(Path::new(dir)).unwrap();
        let (done, phase) = (std::sync::Arc::new(AtomicU64::new(0)), std::sync::Arc::new(Mutex::new(String::new())));
        let (d2, p2) = (done.clone(), phase.clone());
        std::thread::spawn(move || loop {
            if *p2.lock().unwrap_or_else(|e| e.into_inner()) == "Importing songs" && d2.load(std::sync::atomic::Ordering::Relaxed) >= target {
                std::process::abort();
            }
            std::thread::yield_now();
        });
        let _ = write_import(&lib.handle, &lib.dir, Path::new(nml), &PathMap::new(), &done, &phase);
    }

    /// Q-5: an import killed at a random moment leaves a library that passes the integrity check and opens, holds no half song, and a
    /// second import finishes the job with no song twice. Synthetic songs only; scratch folders under temp, removed at the end.
    #[test]
    fn a_kill_in_the_middle_of_an_import_leaves_a_library_that_opens_and_a_rerun_finishes_it() {
        const N: usize = 5_000;
        let root = temp("kill");
        std::fs::create_dir_all(&root).unwrap();
        let nml = root.join("synthetic.nml");
        crate::nml::synth::write_synthetic_nml(std::io::BufWriter::new(std::fs::File::create(&nml).unwrap()), N, "E:").unwrap();
        let mut partial = 0;
        // the child kills itself once this many songs are in (0: as soon as the songs phase starts, so the backup is done and no song need be in)
        for (round, delay_ms) in [0u64, 500, 1_500, 2_500, 3_500, 4_500].into_iter().enumerate() {
            let dir = root.join(format!("lib{round}"));
            let mut child = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "import_run::tests::kill_child_entry", "--test-threads=1"])
                .env("CRATE_KILL_CHILD", format!("{}|{}|{delay_ms}", dir.display(), nml.display()))
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .unwrap();
            let _ = child.wait(); // the child ends itself at its point
            let db = dir.join(crate::library::DB_NAME);
            if db.exists() {
                let c = rusqlite::Connection::open_with_flags(&db, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
                let ic: String = c.query_row("PRAGMA integrity_check", [], |r| r.get(0)).unwrap();
                assert_eq!(ic, "ok", "round {round}, killed at {delay_ms} songs");
            }
            // the backup comes first and survives the kill: every finished backup (a .part file is a half one, never named as a backup) passes the check
            let backups: Vec<_> = std::fs::read_dir(dir.join("backups")).map(|d| d.flatten().map(|e| e.path()).filter(|p| p.extension().map_or(false, |x| x != "part")).collect()).unwrap_or_default();
            for b in &backups {
                let c = rusqlite::Connection::open_with_flags(b, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
                let ic: String = c.query_row("PRAGMA integrity_check", [], |r| r.get(0)).unwrap();
                assert_eq!(ic, "ok", "round {round}: the backup {}", b.display());
            }
            let mut lib = crate::library::Library::open(&dir).expect("opens after the kill");
            let have = lib.handle.status().unwrap().records as usize;
            assert!(have <= N, "round {round}");
            assert!(have == 0 || !backups.is_empty(), "round {round}: songs were written, so the backup was made first");
            eprintln!("kill round {round}: killed at {delay_ms} songs with {have} of {N} songs in");
            partial += (have > 0 && have < N) as usize;
            let (done, phase) = (AtomicU64::new(0), Mutex::new(String::new()));
            let s = write_import(&lib.handle, &lib.dir, &nml, &PathMap::new(), &done, &phase).expect("the rerun imports");
            assert_eq!((s.matched_path, s.created), (have, N - have), "round {round}: what was there stays, the rest is added");
            assert_eq!(lib.handle.status().unwrap().records as usize, N, "round {round}: no song twice, none missing");
            lib.close();
        }
        assert!(partial >= 1, "no round was killed in the middle of the songs: the test did not test what it says");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A collection file of twelve entries with awkward names (an apostrophe, an ampersand, double spaces, brackets, accents, a long name), one
    /// path twice, one entry with no location and one on another drive: every entry is either imported or counted in the report with its
    /// reason, and a file that is not on disk still comes in (marked for relink). Nothing is lost without a word.
    #[test]
    fn every_entry_of_a_twelve_entry_file_is_imported_or_reported() {
        fn entry(title: &str, dir: &str, file: &str, vol: &str) -> String {
            format!("<ENTRY TITLE=\"{title}\" ARTIST=\"A\"><LOCATION DIR=\"{dir}\" FILE=\"{file}\" VOLUME=\"{vol}\" VOLUMEID=\"x\"></LOCATION><INFO RANKING=\"102\"></INFO></ENTRY>")
        }
        let d = "/:Users/:nosta/:Music/:New folder (2)/:";
        let long = format!("{} long.mp3", "x".repeat(150));
        let entries = [
            entry("Comin&apos; 2 Get You", d, "08. Comin&apos; 2 Get You (Attaboy Remix)2.mp3", "C:"),
            entry("Feat A &amp; B", d, "xxSing It Back (feat. DJ Maphorisa &amp; Kabza De Small).mp3", "C:"),
            entry("Double  space", d, "xx. Eurythmics x  Tasha LaRae.mp3", "C:"),
            entry("Brackets", d, "02 Doctor Rockit [Charles Webster&apos;s Latin Lovers Mix].mp3", "C:"),
            entry("Caf\u{e9} \u{dc}n\u{ef}code", d, "Caf\u{e9} \u{dc}n\u{ef}code.mp3", "C:"),
            entry("Long", d, &long, "C:"),
            entry("Plain one", d, "07 plain.mp3", "C:"),
            entry("Plain two", d, "09 plain.mp3", "C:"),
            entry("Plain one again", d, "07 plain.mp3", "C:"),
            "<ENTRY TITLE=\"No location\" ARTIST=\"A\"><INFO RANKING=\"0\"></INFO></ENTRY>".to_string(),
            entry("Other drive", "/:Music/:", "elsewhere.mp3", "Z:"),
            entry("Last", d, "12 last.mp3", "C:"),
        ];
        let dir = temp("twelve");
        std::fs::create_dir_all(&dir).unwrap();
        let nml = dir.join("twelve.nml");
        let xml = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"no\" ?><NML VERSION=\"19\"><HEAD COMPANY=\"x\" PROGRAM=\"Traktor\"></HEAD><COLLECTION ENTRIES=\"12\">{}</COLLECTION><PLAYLISTS><NODE TYPE=\"FOLDER\" NAME=\"$ROOT\"><SUBNODES COUNT=\"0\"></SUBNODES></NODE></PLAYLISTS></NML>",
            entries.concat()
        );
        std::fs::write(&nml, xml).unwrap();
        let progress = AtomicU64::new(0);
        let scan = crate::import::scan_file(&nml, &PathMap::new(), &progress).unwrap();
        let dry = &scan.dry;
        // every one of the twelve is accounted for
        assert_eq!(dry.declared, Some(12));
        assert_eq!((dry.tracks, dry.duplicates, dry.without_location), (10, 1, 1));
        assert_eq!(dry.tracks + dry.duplicates + dry.without_location, 12, "nothing unaccounted for");
        let text = dry.text();
        assert!(text.contains("1 repeated") && text.contains("1 without a location"), "the report says what was left out and why: {text}");
        // written: the ten come in, files that are not on disk included (marked for relink, not dropped)
        let mut lib = crate::library::Library::open(&dir.join("lib")).unwrap();
        let (done, phase) = (AtomicU64::new(0), Mutex::new(String::new()));
        let s = write_import(&lib.handle, &lib.dir, &nml, &PathMap::new(), &done, &phase).unwrap();
        assert_eq!(s.created, 10);
        assert_eq!(lib.handle.count(combine_library::api::Filter::default()).unwrap(), 10);
        for q in ["Comin", "Feat A", "Double", "Brackets", "\u{dc}n\u{ef}code", "Plain two", "Other drive", "Last"] {
            assert_eq!(lib.handle.count(combine_library::api::Filter { text: Some(q.into()), ..Default::default() }).unwrap(), 1, "{q}");
        }
        lib.close();
        let _ = std::fs::remove_dir_all(&dir);
    }
    /// Q-21b: a library with one song at a lossy file; a collection file that lists the same song (same title, artist and length) at a lossless
    /// file in another folder. The three choices, and no music file is ever deleted, moved, renamed or changed.
    fn keep_setup(name: &str) -> (PathBuf, PathBuf, PathBuf, PathBuf) {
        let dir = temp(name);
        std::fs::create_dir_all(dir.join("music")).unwrap();
        let mp3 = dir.join("music").join("a song.mp3");
        let flac = dir.join("music").join("lossless").join("a song.flac");
        std::fs::create_dir_all(flac.parent().unwrap()).unwrap();
        std::fs::write(&mp3, vec![1u8; 3_000_000]).unwrap(); // 200 s at ~120 kbps
        std::fs::write(&flac, vec![2u8; 20_000_000]).unwrap();
        let col = |p: &Path, t: &str| {
            let parent = p.parent().unwrap().display().to_string();
            let (vol, rest) = (parent[..2].to_string(), parent[2..].replace('\\', "/:"));
            format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"no\" ?><NML VERSION=\"19\"><HEAD COMPANY=\"x\" PROGRAM=\"Traktor\"></HEAD><COLLECTION ENTRIES=\"1\"><ENTRY TITLE=\"{t}\" ARTIST=\"The Artist\"><LOCATION DIR=\"{rest}/:\" FILE=\"{}\" VOLUME=\"{vol}\" VOLUMEID=\"x\"></LOCATION><INFO PLAYTIME=\"200\" RANKING=\"0\"></INFO></ENTRY></COLLECTION><PLAYLISTS><NODE TYPE=\"FOLDER\" NAME=\"$ROOT\"><SUBNODES COUNT=\"0\"></SUBNODES></NODE></PLAYLISTS></NML>",
                p.file_name().unwrap().to_string_lossy()
            )
        };
        let first = dir.join("first.nml");
        let second = dir.join("second.nml");
        std::fs::write(&first, col(&mp3, "A Song")).unwrap();
        std::fs::write(&second, col(&flac, "A Song")).unwrap();
        (dir, mp3, flac, second)
    }

    fn run_keep(name: &str, keep: KeepFile) -> (Summary, Vec<(String, u64)>, Vec<(PathBuf, Vec<u8>)>, usize) {
        let (dir, mp3, flac, second) = keep_setup(name);
        let mut lib = crate::library::Library::open(&dir.join("lib")).unwrap();
        let (done, phase) = (AtomicU64::new(0), Mutex::new(String::new()));
        // the song comes in from the lossy file first
        let s1 = write_import_with(&lib.handle, &lib.dir, &dir.join("first.nml"), &PathMap::new(), &done, &phase, keep).unwrap();
        assert_eq!(s1.created, 1);
        let before: Vec<(PathBuf, Vec<u8>)> = [mp3.clone(), flac.clone()].iter().map(|p| (p.clone(), std::fs::read(p).unwrap())).collect();
        let s = write_import_with(&lib.handle, &lib.dir, &second, &PathMap::new(), &done, &phase, keep).unwrap();
        let records = lib.handle.count(combine_library::api::Filter::default()).unwrap() as usize;
        let page = lib
            .handle
            .list_page(ListQuery { sort: SortKey::Path, dir: Dir::Asc, after: None, limit: Some(10), filter: Filter::default(), columns: ColumnSet(vec![Column::Title, Column::Path]) })
            .unwrap();
        let paths: Vec<(String, u64)> = page.rows.iter().map(|r| (r.path.clone().unwrap_or_default(), 0)).collect();
        // every music file is still there, under its own name, byte for byte
        for (p, bytes) in &before {
            assert_eq!(&std::fs::read(p).unwrap(), bytes, "{} is untouched", p.display());
        }
        assert_eq!(std::fs::read_dir(dir.join("music")).unwrap().count(), 2, "no file was added or taken out of the folder");
        lib.close();
        let _ = std::fs::remove_dir_all(&dir);
        (s, paths, before, records)
    }

    #[test]
    fn keep_the_better_quality_points_the_track_at_the_lossless_file() {
        let (s, paths, _, records) = run_keep("keep-better", KeepFile::Better);
        assert_eq!((records, s.created, s.different_file, s.pointed_to_better), (1, 0, 1, 1));
        assert_eq!(paths.len(), 1);
        assert!(paths[0].0.to_lowercase().ends_with("a song.flac"), "the track points to the lossless file: {}", paths[0].0);
    }

    #[test]
    fn keep_the_one_in_crate_leaves_the_pointer_where_it_is() {
        let (s, paths, _, records) = run_keep("keep-crate", KeepFile::InCrate);
        assert_eq!((records, s.created, s.different_file, s.pointed_to_better), (1, 0, 1, 0));
        assert!(paths[0].0.to_lowercase().ends_with("a song.mp3"), "{}", paths[0].0);
    }

    #[test]
    fn the_check_counts_the_songs_that_come_with_a_different_music_file() {
        let (dir, _mp3, _flac, second) = keep_setup("keep-count");
        let mut lib = crate::library::Library::open(&dir.join("lib")).unwrap();
        let (done, phase) = (AtomicU64::new(0), Mutex::new(String::new()));
        write_import(&lib.handle, &lib.dir, &dir.join("first.nml"), &PathMap::new(), &done, &phase).unwrap();
        let view = LibView::load(&lib.handle).unwrap();
        let diff = |p: &str, secs: Option<f64>, t: &str, a: &str| matches!(view.judge_track(p, secs, t, a), Verdict::NameLength(_) | Verdict::TitleLength(_));
        let progress = AtomicU64::new(0);
        let other = crate::import::scan_file_with(&second, &PathMap::new(), &progress, None, Some(&diff)).unwrap();
        assert_eq!(other.dry.different, 1, "the lossless file of a song Crate has as a lossy one");
        let same = crate::import::scan_file_with(&dir.join("first.nml"), &PathMap::new(), &progress, None, Some(&diff)).unwrap();
        assert_eq!(same.dry.different, 0, "the same file is not a different one");
        lib.close();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn keep_both_files_leaves_two_tracks() {
        let (s, paths, _, records) = run_keep("keep-both", KeepFile::Both);
        assert_eq!((records, s.created, s.different_file, s.pointed_to_better), (2, 1, 1, 0));
        assert_eq!(paths.len(), 2);
    }

    #[test]
    fn a_lossy_file_never_replaces_a_lossless_one_and_the_default_is_the_better_quality() {
        assert_eq!(KeepFile::default(), KeepFile::Better);
        // the other way round: the library holds the lossless file, the collection lists the lossy one: the pointer stays
        let dir = temp("keep-other-way");
        std::fs::create_dir_all(dir.join("music").join("lossless")).unwrap();
        let mp3 = dir.join("music").join("a song.mp3");
        let flac = dir.join("music").join("lossless").join("a song.flac");
        std::fs::write(&mp3, vec![1u8; 3_000_000]).unwrap();
        std::fs::write(&flac, vec![2u8; 20_000_000]).unwrap();
        let mut lib = crate::library::Library::open(&dir.join("lib")).unwrap();
        let rec = |p: &Path| combine_library::api::ImportRecord { title: "A Song".into(), artist: "The Artist".into(), path: p.display().to_string(), length_s: Some(200.0), ..Default::default() };
        let run = lib.handle.begin_import(Role::Prep, "t", "synthetic").unwrap();
        lib.handle.import_records(Role::Prep, run, vec![rec(&flac)]).unwrap();
        lib.handle.finish_import(Role::Prep, run, "{}").unwrap();
        let view = LibView::load(&lib.handle).unwrap();
        let v = view.judge_track(&mp3.display().to_string(), Some(200.0), "A Song", "The Artist");
        assert!(matches!(v, Verdict::TitleLength(_)), "{v:?}");
        let (nq, oq) = (crate::quality::of(&mp3, Some(200.0)).unwrap(), crate::quality::of(&flac, Some(200.0)).unwrap());
        assert!(!(nq > oq), "the lossy file is not better than the lossless one");
        // a different artist is a different song
        assert_eq!(view.judge_track(&mp3.display().to_string(), Some(200.0), "A Song", "Someone Else"), Verdict::New);
        lib.close();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
