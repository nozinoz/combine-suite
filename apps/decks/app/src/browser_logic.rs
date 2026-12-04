//! What the browser does behind the screen: the collection kept on the App, importing,
//! analysis, History, playlist actions, relocating, deleting, exporting, tag writing and the
//! cover-art cache. Drawing is in ui_browser.rs and ui_dialogs.rs.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Instant;

use eframe::egui;

use crate::app::App;
use crate::dropin::{self, Choice, Done, DropBatch, DropItem, DropOn};
use crate::collection::{self as coll, BrowserPrefs, HistItem, ITunesLib, NodeKind, Playlists, View};
use crate::engine::{Engine, NDECKS};
use crate::grid::{CuePoint, CueType, Grid};
use crate::library::{self, AnalyzeOpts, Col, Entry, ScanMsg, Source};
use crate::tags;
use crate::track::Track;

/// Messages from background jobs (existence checks, tag reading, tag writing, exports).
pub enum JobMsg {
    Missing(Vec<(String, bool)>),
    Tags(PathBuf, Box<tags::TagData>),
    Status(String),
    /// A background autosave finished (Err: the reason it failed).
    Autosaved(Result<(), String>),
    /// HV-087: songs dropped from Explorer, with their lengths (for the duplicate check).
    DropProbed(DropOn, Vec<(PathBuf, Option<f64>)>),
    /// HV-087: the copies of a drop are made: (where, folder, files dropped, what happened to
    /// each song, with the tags of a new one).
    DropCopied(DropOn, PathBuf, usize, Vec<(Done, Option<Box<tags::TagData>>)>),
}

/// Browser fonts offered in Preferences (HV-057): name shown, file in the Windows fonts folder.
/// Only the ones installed are listed; "Default" (the app's own font) is always there.
pub const FONT_CHOICES: &[(&str, &str)] = &[
    ("Segoe UI", "segoeui.ttf"),
    ("Arial", "arial.ttf"),
    ("Calibri", "calibri.ttf"),
    ("Tahoma", "tahoma.ttf"),
    ("Verdana", "verdana.ttf"),
    ("Trebuchet MS", "trebuc.ttf"),
    ("Georgia", "georgia.ttf"),
    ("Consolas", "consola.ttf"),
    ("Lucida Console", "lucon.ttf"),
    ("Courier New", "cour.ttf"),
];

pub fn windows_fonts_dir() -> PathBuf {
    PathBuf::from(std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into())).join("Fonts")
}

/// The font file for a chosen face, if that face is in the list and installed in `dir`.
pub fn font_file(dir: &Path, face: &str) -> Option<PathBuf> {
    let (_, file) = FONT_CHOICES.iter().find(|(n, _)| *n == face)?;
    let p = dir.join(file);
    p.is_file().then_some(p)
}

/// Names from `FONT_CHOICES` that are installed in `dir`.
pub fn available_fonts(dir: &Path) -> Vec<&'static str> {
    FONT_CHOICES.iter().filter(|(_, f)| dir.join(f).is_file()).map(|(n, _)| *n).collect()
}

/// Seconds between autosaves (HV-052).
pub const AUTOSAVE_SECS: f64 = 30.0;
/// Set once the app is closing, so a late autosave cannot re-create the live History file.
static CLOSING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub struct CoverReq {
    key: String,
    file: Option<PathBuf>,
    custom: Option<PathBuf>,
    size: u32,
}

/// Cover art thumbnails, read and decoded on a worker thread.
pub struct Covers {
    tx: Sender<CoverReq>,
    rx: Receiver<(String, Option<egui::ColorImage>)>,
    tex: HashMap<String, Option<egui::TextureHandle>>,
    pending: HashSet<String>,
    order: VecDeque<String>,
}

impl Covers {
    fn new() -> Covers {
        let (tx, req_rx) = channel::<CoverReq>();
        let (res_tx, rx) = channel();
        std::thread::spawn(move || {
            while let Ok(r) = req_rx.recv() {
                let bytes = match &r.custom {
                    Some(c) => std::fs::read(c).ok(),
                    None => r.file.as_deref().and_then(tags::read_cover),
                };
                let img = bytes.and_then(|b| tags::decode_image(&b, r.size));
                if res_tx.send((r.key, img)).is_err() {
                    return;
                }
            }
        });
        Covers { tx, rx, tex: HashMap::new(), pending: HashSet::new(), order: VecDeque::new() }
    }
    fn forget(&mut self, prefix: &str) {
        self.tex.retain(|k, _| !k.starts_with(prefix));
    }
}

/// The library and browser state kept on the App.
/// HV-150: from this many new songs an import with analysis on asks first.
pub const LARGE_IMPORT: usize = 50;

/// What analysing `n` songs costs: seconds of work, the threads used, the disk the analysis files take.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AnalysisCost {
    pub secs: f64,
    pub threads: usize,
    pub disk_mb: f64,
}

/// About 3 s of one core and up to 1.3 MB (analysis plus saved waveform) a song, measured on the mini PC; the Yoga is slower.
pub fn analysis_cost(n: usize, threads: usize) -> AnalysisCost {
    let threads = threads.max(1);
    AnalysisCost { secs: n as f64 * 3.0 / threads as f64, threads, disk_mb: n as f64 * 1.3 }
}

/// The cost in words for the confirmation.
pub fn analysis_cost_words(n: usize, threads: usize) -> String {
    let c = analysis_cost(n, threads);
    let time = if c.secs < 90.0 { format!("{:.0} seconds", c.secs.max(1.0)) } else { format!("{:.0} minutes", (c.secs / 60.0).ceil()) };
    let disk = if c.disk_mb < 1000.0 { format!("{:.0} MB", c.disk_mb.ceil()) } else { format!("{:.1} GB", c.disk_mb / 1000.0) };
    format!("{n} songs: about {time} in the background, {} thread{} at low priority (the CPU is busy meanwhile), up to {disk} of analysis files.", c.threads, if c.threads == 1 { "" } else { "s" })
}

/// HV-150: what an import that finished does about analysing its songs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AfterImport {
    Nothing,
    Analyse,
    Ask,
}

pub fn after_import(analyze_on_import: bool, n: usize) -> AfterImport {
    match (analyze_on_import, n) {
        (false, _) | (_, 0) => AfterImport::Nothing,
        (true, n) if n >= LARGE_IMPORT => AfterImport::Ask,
        _ => AfterImport::Analyse,
    }
}

/// HV-150: what waits for the user's yes before a whole-library analysis runs.
#[derive(Clone, Debug, PartialEq)]
pub enum ImportConfirm {
    /// Turning "Analyze new imported tracks" on (the songs now in the library, for the size).
    TurnOn(usize),
    /// A large import finished with the option on: these songs are not analysed yet.
    Import(Vec<PathBuf>),
}

pub struct Lib {
    /// HV-150: the question the user is being asked, if any.
    pub import_confirm: Option<ImportConfirm>,
    pub tree: Playlists,
    pub prefs: BrowserPrefs,
    pub history: Vec<HistItem>,
    /// History row timed for each deck.
    pub hist_live: [Option<usize>; NDECKS],
    /// Selected tracks (entry indices) and the row Shift-clicks extend from.
    pub sel: HashSet<usize>,
    pub anchor: Option<usize>,
    /// Sorting of the track list: column and ascending (not saved; # = original order).
    pub sort: (Col, bool),
    /// Per row: position in the playlist / History (for Delete, reorder, Start Time ...).
    pub vis_pos: Vec<Option<usize>>,
    vis_key: Option<(u64, View, String, (Col, bool))>,
    /// Bumped whenever the collection or the playlists change.
    pub generation: u64,
    /// HV-112: what each song still needs (analysis, tags), kept up to date in steps.
    pub needs: coll::NeedsIndex,
    /// HV-112: re-analysing the songs with an older analysis (DEV2's track::start_reanalyse_older).
    pub reanalyse: Reanalyse,
    /// The collection changed since it was last saved.
    pub dirty: bool,
    pub changed_since_start: bool,
    pub index: HashMap<String, usize>,
    pub expanded: HashSet<String>,
    pub itunes: Option<ITunesLib>,
    pub itunes_tried: bool,
    pub dir_cache: HashMap<PathBuf, Vec<PathBuf>>,
    pub archive_items: (Option<PathBuf>, Vec<HistItem>),
    pub last_loaded: Option<String>,
    pub focus_deck: usize,
    pub covers: Covers,
    pub stripe: Option<(String, Vec<[u8; 4]>)>,
    pub job_tx: Sender<JobMsg>,
    pub job_rx: Receiver<JobMsg>,
    pub analysis_queue: Vec<(PathBuf, AnalyzeOpts)>,
    pub new_imports: Vec<PathBuf>,
    /// HV-087: drops of songs from Explorer waiting for their duplicate questions (front first).
    pub drops: VecDeque<DropBatch>,
    /// HV-087: the start-up drag and drop facts were logged (elevation, COM apartment).
    pub dnd_checked: bool,
    last_poll: Instant,
    pub closed: bool,
    /// Autosave (HV-052): when it last ran, and whether a background write is still going.
    last_autosave: Instant,
    autosave_busy: bool,
    /// Open dialog windows.
    pub dlg: crate::ui_dialogs::Dialogs,
    /// Inline editing: (entry, column, text).
    pub inline: Option<(usize, Col, String)>,
    pub saved_prefs: BrowserPrefs,
    /// Analyze dialog > Parallel Processing (for the analysis started next).
    pub parallel: bool,
    /// Drawing state of the browser (drag and drop, tree caches, preview stripe).
    pub ui: crate::ui_browser::BrowserUi,
}

impl Lib {
    pub fn new() -> Lib {
        let (job_tx, job_rx) = channel();
        Lib {
            tree: Playlists::default(),
            prefs: BrowserPrefs::default(),
            history: Vec::new(),
            hist_live: [None; NDECKS],
            sel: HashSet::new(),
            anchor: None,
            sort: (Col::Index, true),
            vis_pos: Vec::new(),
            vis_key: None,
            generation: 1,
            needs: Default::default(),
            reanalyse: Default::default(),
            dirty: false,
            changed_since_start: false,
            index: HashMap::new(),
            expanded: ["collection", "playlists", "explorer"].iter().map(|s| s.to_string()).collect(),
            itunes: None,
            itunes_tried: false,
            dir_cache: HashMap::new(),
            archive_items: (None, Vec::new()),
            last_loaded: None,
            focus_deck: 0,
            covers: Covers::new(),
            stripe: None,
            job_tx,
            job_rx,
            import_confirm: None,
            analysis_queue: Vec::new(),
            new_imports: Vec::new(),
            drops: VecDeque::new(),
            dnd_checked: false,
            last_poll: Instant::now(),
            last_autosave: Instant::now(),
            autosave_busy: false,
            closed: false,
            dlg: Default::default(),
            inline: None,
            saved_prefs: BrowserPrefs::default(),
            parallel: false,
            ui: Default::default(),
        }
    }
}

/// Seconds-of-day arithmetic for History start times.
fn clock_minus(secs: f64) -> String {
    let (_, _, _, h, m, s) = library::local_now();
    let now = h as i64 * 3600 + m as i64 * 60 + s as i64;
    let t = (now - secs.max(0.0) as i64).rem_euclid(86400);
    format!("{:02}:{:02}:{:02}", t / 3600, t % 3600 / 60, t % 60)
}

/// Is this a path or demo reference on disk?
fn file_exists(r: &str) -> bool {
    r.starts_with("demo:") || Path::new(r).exists()
}

/// A loaded track keeps the collection's tempo, grid and key: locked, an edited beatgrid, or
/// analysed with Analyze on load off.
pub fn keeps_its_analysis(e: &library::Entry, on_load: bool) -> bool {
    e.bpm_locked || e.grid_user || !e.grid_markers.is_empty() || (!on_load && e.analyzed)
}

/// HV-177: how many of these songs have a grid edited by hand that this explicit Analyze would
/// replace (it sets the BPM, and a lock does not already keep the grid): the question is asked first.
pub fn user_grids_to_replace(entries: &[library::Entry], idxs: &[usize], o: &AnalyzeOpts) -> usize {
    idxs.iter()
        .filter_map(|&i| entries.get(i))
        .filter(|e| o.bpm && e.grid_user && !(e.bpm_locked && !o.replace_locked))
        .count()
}

/// The collection takes a new analysis from the loaded track (`prepare_loaded`).
pub fn new_analysis_wanted(e: &library::Entry, on_load: bool) -> bool {
    !keeps_its_analysis(e, on_load) && (on_load || !e.analyzed)
}

impl App {
    // ------------------------------------------------------------ start, save, close

    /// Load browser preferences and the collection; import music folders when needed.
    pub fn init_library(&mut self, ctx: &egui::Context, screenshot: bool) {
        let first_run = !coll::collection_file().exists();
        if !screenshot {
            if let Some(p) = BrowserPrefs::load() {
                self.lib.prefs = p;
            }
            self.lib.saved_prefs = self.lib.prefs.clone();
            // a History left behind by a crash becomes a normal archive session
            coll::promote_live_history();
            let text = coll::read_collection_text();
            // a file from before the trailer loads this once; the autosave then rewrites it with one
            if text.as_deref().is_some_and(coll::is_legacy_text) {
                self.lib.dirty = true;
            }
            if let Some((list, tree)) = text.and_then(|t| coll::parse_collection(&t)) {
                for e in list {
                    match e.source {
                        Source::Demo(i) => {
                            // keep the demo's edits (colour, rating, comments ...)
                            if let Some(d) = self.entries.iter_mut().find(|x| x.source == Source::Demo(i)) {
                                let (bpm, secs) = (d.bpm, d.seconds);
                                *d = e;
                                // HV-074: a demo still saved under its old name takes the new one
                                if library::LEGACY_DEMO_TITLES.contains(&d.title.as_str()) {
                                    d.title = library::DEMOS[i].title.to_string();
                                    self.lib.dirty = true;
                                }
                                // 1.1.1: a collection saved before the rename shows the demo's artist under the new name (Harvesta's own row only; no file is touched)
                                if let Some(n) = library::renamed_demo_artist(&d.artist) {
                                    d.artist = n.to_string();
                                    self.lib.dirty = true;
                                }
                                d.bpm = d.bpm.or(bpm);
                                d.seconds = d.seconds.or(secs);
                            }
                        }
                        Source::File => {
                            let mut e = e;
                            // 1.1.1: a mix recorded before the rename shows its artist as Harvesta recording (the collection row only; the recording file is never touched)
                            if let Some(n) = library::renamed_recording_artist(&e.artist) {
                                e.artist = n.to_string();
                                self.lib.dirty = true;
                            }
                            self.entries.push(e)
                        }
                    }
                }
                self.lib.tree = tree;
                self.lib.tree.rename_legacy_playlist();
            }
        }
        // every playlist track needs an entry (missing ones show the "!" mark)
        self.rebuild_index();
        let keys: Vec<String> = self.lib.tree.all().iter().flat_map(|(_, n)| match &n.kind {
            NodeKind::Playlist(v) => v.clone(),
            _ => Vec::new(),
        }).collect();
        for k in keys {
            if !self.lib.index.contains_key(&k) && !k.starts_with("demo:") {
                let i = self.add_file_entry(Path::new(&k));
                self.entries[i].in_collection = true;
            }
        }
        if self.lib.tree.prep.is_none() {
            let id = self.lib.tree.add(None, "Preparation", NodeKind::Playlist(Vec::new()));
            self.lib.tree.prep = Some(id);
        }
        if first_run && !screenshot {
            // earlier versions: one music folder, one playlist (`playlist.txt`) and an analysis cache
            let old = library::load_saved_folder().or_else(library::default_music_folder);
            if self.lib.prefs.music_folders.is_empty() {
                self.lib.prefs.music_folders.extend(old);
            }
            let pl = library::load_old_playlist();
            if !pl.is_empty() {
                for k in &pl {
                    if !self.lib.index.contains_key(k) && !k.starts_with("demo:") {
                        let i = self.add_file_entry(Path::new(k));
                        self.entries[i].in_collection = true;
                    }
                }
                self.lib.tree.add(None, coll::LEGACY_PLAYLIST, NodeKind::Playlist(pl));
            }
            self.old_analysis = library::load_old_analysis();
            self.offer_traktor_on_first_start();
            self.save_browser_prefs();
            let dirs = self.lib.prefs.music_folders.clone();
            self.import_folders(dirs, ctx);
        } else if self.lib.prefs.import_at_startup && !screenshot {
            let dirs = self.lib.prefs.music_folders.clone();
            self.import_folders(dirs, ctx);
        }
        // missing files and stripes are checked in the background
        if !screenshot {
            self.check_files();
            if self.lib.prefs.consistency_on_startup {
                self.lib.dlg.consistency_pending = true;
            }
        }
        self.lib.generation += 1;
    }

    pub fn rebuild_index(&mut self) {
        self.lib.index = self.entries.iter().enumerate().map(|(i, e)| (library::entry_ref(e), i)).collect();
        self.lib.generation += 1;
    }

    pub fn index_of_ref(&self, r: &str) -> Option<usize> {
        self.lib.index.get(r).copied()
    }

    /// An entry for a file, created (outside the collection) if it is not known yet.
    pub fn add_file_entry(&mut self, p: &Path) -> usize {
        let k = p.to_string_lossy().to_string();
        if let Some(&i) = self.lib.index.get(&k) {
            return i;
        }
        let mut e = Entry::new_file(p);
        e.missing = !p.exists();
        if let Some((b, key, s)) = self.old_analysis.get(&k) {
            e.bpm = Some(*b);
            e.key = *key;
            e.seconds = Some(*s);
            e.analyzed = true;
        }
        self.entries.push(e);
        let i = self.entries.len() - 1;
        self.lib.index.insert(k, i);
        self.lib.generation += 1;
        i
    }

    /// Using a track (deck, playlist, edit, analysis) adds it to the Track Collection.
    pub fn ensure_in_collection(&mut self, i: usize) {
        if let Some(e) = self.entries.get_mut(i) {
            if !e.in_collection {
                e.in_collection = true;
                if e.import_date.is_empty() {
                    e.import_date = library::today();
                }
                self.mark_dirty();
            }
        }
    }

    pub fn mark_dirty(&mut self) {
        self.lib.dirty = true;
        self.lib.changed_since_start = true;
        self.lib.generation += 1;
    }

    pub fn save_browser_prefs(&mut self) {
        self.lib.prefs.save();
        self.lib.saved_prefs = self.lib.prefs.clone();
    }

    /// Save Collection.
    pub fn save_library(&mut self) -> bool {
        if self.shot_path.is_some() || !crate::app::saving_allowed() {
            return true;
        }
        match coll::save_collection(&self.entries, &self.lib.tree) {
            Ok(()) => {
                self.lib.dirty = false;
                true
            }
            Err(e) => {
                self.message = format!("Could not save the collection: {e}");
                false
            }
        }
    }

    /// Autosave (HV-052): every `AUTOSAVE_SECS`, a changed collection (with the playlists) and the
    /// running session's History are written on a worker thread, so the user interface and the
    /// audio never wait for the disk. Closing still saves everything itself.
    fn autosave(&mut self) {
        if self.shot_path.is_some() || self.soak.is_some() || self.lib.closed || self.lib.autosave_busy {
            return;
        }
        if self.lib.last_autosave.elapsed().as_secs_f64() < AUTOSAVE_SECS {
            return;
        }
        self.lib.last_autosave = Instant::now();
        if self.lib.prefs != self.lib.saved_prefs {
            self.save_browser_prefs();
        }
        let hist = (!self.lib.history.is_empty()).then(|| coll::history_text(&self.lib.history, &self.entries, &self.lib.index));
        let coll_text = self.lib.dirty.then(|| (coll::collection_text(&self.entries, &self.lib.tree), coll::next_seq()));
        if hist.is_none() && coll_text.is_none() {
            return;
        }
        if coll_text.is_some() {
            self.lib.dirty = false;
        }
        self.lib.autosave_busy = true;
        let tx = self.lib.job_tx.clone();
        std::thread::spawn(move || {
            let mut res = Ok(());
            if let Some(t) = hist.filter(|_| !CLOSING.load(std::sync::atomic::Ordering::SeqCst)) {
                let _ = crate::safe_write::write_atomic(&coll::history_live_file(), t.as_bytes(), false);
            }
            if let Some((t, seq)) = coll_text {
                res = coll::write_collection_text(&t, seq);
            }
            let _ = tx.send(JobMsg::Autosaved(res));
        });
    }

    /// Closing: save the collection (with a backup when it changed) and store History.
    pub fn on_close(&mut self) {
        // screenshot and soak runs leave the collection, play counts and History as they were
        if self.lib.closed || self.shot_path.is_some() || self.soak.is_some() {
            return;
        }
        self.lib.closed = true;
        CLOSING.store(true, std::sync::atomic::Ordering::SeqCst);
        if self.lib.dirty || self.lib.changed_since_start {
            self.save_library();
            coll::backup_collection();
        }
        if !self.lib.history.is_empty() {
            let dir = coll::history_dir();
            let _ = std::fs::create_dir_all(&dir);
            let text = coll::history_text(&self.lib.history, &self.entries, &self.lib.index);
            let fname = format!("history_{}.m3u", library::stamp_now());
            let _ = crate::safe_write::write_atomic(&dir.join(&fname), text.as_bytes(), false);
            crate::crate_sync::mirror_history(&crate::crate_sync::library_dir(), &fname, &text);
            let _ = std::fs::remove_file(coll::history_live_file());
        }
        if self.lib.prefs != self.lib.saved_prefs {
            self.save_browser_prefs();
        }
    }

    /// Check in the background which files are missing and which stripes exist.
    pub fn check_files(&mut self) {
        let refs: Vec<String> = self.entries.iter().filter(|e| e.source == Source::File).map(library::entry_ref).collect();
        let tx = self.lib.job_tx.clone();
        std::thread::spawn(move || {
            let res: Vec<(String, bool)> = refs.into_iter().map(|r| {
                let ok = file_exists(&r);
                (r, ok)
            }).collect();
            let _ = tx.send(JobMsg::Missing(res));
        });
        for e in self.entries.iter_mut() {
            e.has_stripe = library::stripe_file(&library::entry_ref(e)).exists();
        }
    }

    // ------------------------------------------------------------ importing

    /// Import Music Folders: add the audio files below these folders that are not in the
    /// collection yet.
    pub fn import_folders(&mut self, dirs: Vec<PathBuf>, ctx: &egui::Context) {
        if dirs.is_empty() {
            self.message = "No music folders yet. Add one in Preferences > File Management.".into();
            return;
        }
        if self.scan_rx.is_some() {
            self.message = "Already importing music folders…".into();
            return;
        }
        let known: HashSet<String> = self.entries.iter().filter(|e| e.in_collection).map(library::entry_ref).collect();
        self.scan_rx = Some(library::scan(dirs, known, ctx.clone()));
        self.scanning = true;
        self.lib.new_imports.clear();
    }

    /// Drop files or folders on the browser: audio files go into the collection, playlists
    /// (M3U, NML) become playlists.
    pub fn import_dropped(&mut self, paths: Vec<PathBuf>, ctx: &egui::Context) {
        let mut audio = Vec::new();
        for p in paths {
            let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
            if ["m3u", "m3u8", "pls", "nml", "trak"].contains(&ext.as_str()) {
                self.import_playlist_file(&p, None);
            } else if p.is_dir() || library::is_audio(&p) {
                audio.push(p);
            } else if file_is_pak(&p) {
                // HV-058: a Traktor Pak, known by its content (its extension is not known)
                self.import_playlist_file(&p, None);
            }
        }
        if !audio.is_empty() {
            self.import_folders(audio, ctx);
        }
    }

    // ------------------------------------------------------------ songs from Explorer (HV-087)

    /// Songs dropped from Explorer: their lengths are read in the background (for the duplicate
    /// check); then each is copied (or the collection's own entry is used) and goes where it was
    /// dropped.
    pub fn drop_songs(&mut self, on: DropOn, songs: Vec<PathBuf>) {
        let tx = self.lib.job_tx.clone();
        std::thread::spawn(move || {
            let probed = songs.into_iter().map(|p| {
                let s = tags::read(&p).seconds;
                (p, s)
            });
            let _ = tx.send(JobMsg::DropProbed(on, probed.collect()));
        });
    }

    /// The lengths are known: songs the collection has already wait for the question
    /// (ui_dialogs.rs), the others are copied.
    fn drop_probed(&mut self, on: DropOn, songs: Vec<(PathBuf, Option<f64>)>) {
        let dest = dropin::target_folder(&on, &dropin::inbox(&crate::sys::known_music_folder()));
        let items = songs
            .into_iter()
            .map(|(src, secs)| {
                let choice = match dropin::find_duplicate(&self.entries, &src, secs) {
                    Some(i) => Choice::Ask(library::entry_ref(&self.entries[i])),
                    None => Choice::Copy,
                };
                DropItem { src, choice }
            })
            .collect();
        self.lib.drops.push_back(DropBatch { on, dest, items });
        self.drop_next();
    }

    /// A drop whose questions are answered: its copies are made in the background (the
    /// original files are only read).
    pub fn drop_next(&mut self) {
        while self.lib.drops.front().is_some_and(|b| b.asking().is_none()) {
            let Some(b) = self.lib.drops.pop_front() else { break };
            let tx = self.lib.job_tx.clone();
            std::thread::spawn(move || {
                let done = dropin::run_copies(&b.dest, &b.items)
                    .into_iter()
                    .map(|d| {
                        let t = match &d {
                            Done::Copied(p) | Done::InPlace(p) => Some(Box::new(tags::read(p))),
                            _ => None,
                        };
                        (d, t)
                    })
                    .collect();
                let _ = tx.send(JobMsg::DropCopied(b.on, b.dest, b.items.len(), done));
            });
        }
    }

    /// The copies are made: they join the collection and are analysed straight away; a deck
    /// loads the first song, a playlist gets them all.
    fn drop_finished(&mut self, on: DropOn, dest: PathBuf, files: usize, done: Vec<(Done, Option<Box<tags::TagData>>)>, eng: &mut Engine) {
        let read_time = self.lib.prefs.read_time;
        let mut idxs = Vec::new();
        let mut fresh = Vec::new();
        for (d, t) in &done {
            let i = match d {
                Done::Copied(p) | Done::InPlace(p) => {
                    let i = self.add_file_entry(p);
                    let e = &mut self.entries[i];
                    e.missing = false;
                    if let (false, Some(t)) = (e.in_collection, t) {
                        library::apply_tags(e, t, read_time);
                    }
                    self.ensure_in_collection(i);
                    if !self.entries[i].analyzed {
                        fresh.push(i);
                    }
                    i
                }
                Done::Used(r) => match self.index_of_ref(r) {
                    Some(i) => i,
                    None => continue,
                },
                Done::Skipped | Done::Failed(..) => continue,
            };
            idxs.push(i);
        }
        let all: Vec<Done> = done.iter().map(|(d, _)| d.clone()).collect();
        let outcome = dropin::outcome(&dest, &all);
        let outcome = if outcome.is_empty() { "nothing".to_string() } else { outcome };
        crate::health::event("files_dropped", &format!("{files} song file(s) on {}: {outcome}", on.describe()));
        // a deck analyses its song while loading it
        if let (DropOn::Deck(_), Some(&first)) = (&on, idxs.first()) {
            fresh.retain(|&f| f != first);
        }
        if !fresh.is_empty() {
            self.analyze_entries(&fresh, AnalyzeOpts::all());
        }
        self.message = format!("Dropped songs: {outcome}.");
        match &on {
            DropOn::Deck(d) => {
                if let Some(&i) = idxs.first() {
                    self.drop_load(*d, i, eng);
                }
            }
            DropOn::Playlist(id) => {
                if !idxs.is_empty() {
                    self.append_to(*id, &idxs, None);
                }
            }
            DropOn::Folder(_) => {
                // the folder's list shows the new file
                self.lib.dir_cache.remove(&dest);
            }
            DropOn::Elsewhere => {}
        }
        let failed: Vec<String> = all.iter().filter_map(|d| if let Done::Failed(n, e) = d { Some(format!("{n} ({e})")) } else { None }).collect();
        if !failed.is_empty() {
            self.message = format!("Could not copy {}.", failed.join(", "));
        }
        self.mark_dirty();
    }

    /// Import Playlist (M3U, M3U8, PLS or NML): the tracks are added to the collection.
    pub fn import_playlist_file(&mut self, path: &Path, parent: Option<u64>) {
        self.import_list_file(path, parent, false);
    }

    /// Import a Traktor collection.nml as a whole: every track joins the Track Collection (not only
    /// the ones in playlists), and the playlists come with it.
    pub fn import_nml_collection(&mut self, path: &Path) {
        self.import_list_file(path, None, true);
    }

    /// Imported files join the collection (tags read in the background); their playlist keys.
    fn import_files(&mut self, files: Vec<PathBuf>, n: &mut usize) -> Vec<String> {
        let mut keys = Vec::new();
        for f in files {
            let i = self.add_file_entry(&f);
            self.ensure_in_collection(i);
            self.read_tags_later(f.clone());
            keys.push(library::entry_ref(&self.entries[i]));
            *n += 1;
        }
        keys
    }

    /// HV-058: an NML's playlist tree under `parent`, nesting kept: folders, playlists (their
    /// streaming entries left out and counted) and Smartlists (an unreadable query comes in as an
    /// empty Smartlist named so).
    fn add_nml_nodes(&mut self, nodes: &[coll::NmlNode], parent: Option<u64>, n: &mut usize, streams: &mut usize) {
        for node in nodes {
            match node {
                coll::NmlNode::Folder(name, kids) => {
                    let name = self.lib.tree.unique_name(name);
                    let id = self.lib.tree.add(parent, &name, NodeKind::Folder(Vec::new()));
                    self.add_nml_nodes(kids, Some(id), n, streams);
                }
                coll::NmlNode::Playlist(name, items) => {
                    let files: Vec<PathBuf> = items
                        .iter()
                        .filter_map(|it| match it {
                            coll::NmlItem::File(p) => Some(p.clone()),
                            coll::NmlItem::Streaming(_) => {
                                *streams += 1;
                                None
                            }
                        })
                        .collect();
                    let keys = self.import_files(files, n);
                    let name = self.lib.tree.unique_name(name);
                    self.lib.tree.add(parent, &name, NodeKind::Playlist(keys));
                }
                coll::NmlNode::Smart(name, rules, _query) => {
                    let (name, s) = match rules {
                        Some(s) => (name.clone(), s.clone()),
                        None => (format!("{name} (Traktor query not converted)"), coll::Smartlist { match_all: true, rules: Vec::new() }),
                    };
                    let name = self.lib.tree.unique_name(&name);
                    self.lib.tree.add(parent, &name, NodeKind::Smart(s));
                }
            }
        }
    }

    fn import_list_file(&mut self, path: &Path, parent: Option<u64>, whole: bool) {
        if file_is_pak(path) {
            // HV-058: a Traktor Pak comes into the Collection as its Remix Set's samples, in slot
            // and cell order, as a playlist named after the set (as a .trak does)
            match crate::remix::pak_files(path) {
                Ok((name, files)) => {
                    let missing = files.iter().filter(|f| !f.exists()).count();
                    let mut n = 0;
                    let keys = self.import_files(files, &mut n);
                    let (new_name, exists) = self.lib.tree.remix_set_name(&name);
                    let id = self.lib.tree.add(parent, &new_name, NodeKind::Playlist(keys));
                    self.lib.tree.remix_sets.push((id, path.to_path_buf()));
                    self.mark_dirty();
                    self.message = if exists {
                        format!("The Traktor Pak holds a Remix Set \"{name}\" that already exists in the Collection: imported as \"{new_name}\" ({n} samples).")
                    } else {
                        format!("Imported the Traktor Pak \"{new_name}\" as a Remix Set: {n} samples.")
                    };
                    if missing > 0 {
                        self.message.push_str(&format!(" {missing} are neither next to the Pak nor stored in it."));
                    }
                }
                Err(e) => self.message = format!("Could not import the Traktor Pak: {e}"),
            }
            return;
        }
        let Ok(text) = std::fs::read_to_string(path) else {
            self.message = format!("Could not read {}", path.to_string_lossy());
            return;
        };
        let dir = path.parent().unwrap_or(Path::new("")).to_path_buf();
        let is_nml = path.extension().map(|e| e.eq_ignore_ascii_case("nml")).unwrap_or(false);
        let mut note = String::new();
        let is_trak = path.extension().map(|e| e.eq_ignore_ascii_case("trak")).unwrap_or(false);
        // HV-058: an NML's playlist tree (folders, playlists, Smartlists), when it has one
        let mut nml_tree: Vec<coll::NmlNode> = Vec::new();
        let lists: Vec<(String, Vec<PathBuf>)> = if is_nml {
            // Traktor collection: tags, BPM, key, gain, beatgrid, cues, hotcues and loops come
            // with the entries; files that are not there stay as missing entries (Relocate)
            let imp = coll::parse_nml_collection(&text);
            for t in &imp.tracks {
                if let Some(p) = &t.path {
                    let i = self.add_file_entry(p);
                    coll::merge_nml_entry(&mut self.entries[i], t);
                    if whole {
                        self.ensure_in_collection(i);
                    }
                }
            }
            if whole {
                note = format!(" {} tracks.", imp.tracks.len());
            }
            let miss = imp.tracks.iter().filter(|t| t.missing).count();
            if miss > 0 {
                note.push_str(&format!(" {miss} of {} files are missing; use Relocate to find them.", imp.tracks.len()));
            }
            // streaming tracks have no file here: not added, not counted as missing
            if !imp.streaming.is_empty() {
                note.push_str(&format!(" {} Beatport / Beatsource tracks: {}, not added.", imp.streaming.len(), coll::STREAMING_NO_FILE));
            }
            nml_tree = imp.tree;
            imp.playlists
        } else {
            let name = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "Imported".into());
            // a Remix Set (.trak) comes in as a playlist of its sample files
            vec![(name, if is_trak { coll::parse_trak(&text) } else { coll::parse_m3u(&text, &dir) })]
        };
        let mut n = 0;
        if !nml_tree.is_empty() {
            let mut streams = 0;
            self.add_nml_nodes(&nml_tree, parent, &mut n, &mut streams);
            if streams > 0 {
                note.push_str(&format!(" {streams} playlist entries are streaming tracks ({}) and were left out.", coll::STREAMING_NO_FILE));
            }
        } else {
            for (name, files) in lists {
                let keys = self.import_files(files, &mut n);
                let name = self.lib.tree.unique_name(&name);
                let id = self.lib.tree.add(parent, &name, NodeKind::Playlist(keys));
                if is_trak {
                    // HV-058: listed under All Remix Sets
                    self.lib.tree.remix_sets.push((id, path.to_path_buf()));
                }
            }
        }
        self.mark_dirty();
        self.message = if whole {
            format!("Imported the Traktor collection:{note}")
        } else {
            format!("Imported a playlist with {n} tracks.{note}")
        };
    }

    /// Read a file's tags in the background (Explorer, iTunes and imported playlists).
    pub fn read_tags_later(&self, p: PathBuf) {
        let tx = self.lib.job_tx.clone();
        std::thread::spawn(move || {
            if p.exists() {
                let t = tags::read(&p);
                let _ = tx.send(JobMsg::Tags(p, Box::new(t)));
            }
        });
    }

    /// Import another Collection (for example a backup): its tracks and playlists are merged in.
    pub fn import_collection_file(&mut self, path: &Path) {
        if path.extension().map(|e| e.eq_ignore_ascii_case("nml")).unwrap_or(false) {
            self.import_nml_collection(path);
            return;
        }
        let Some((list, tree)) = std::fs::read_to_string(path).ok().and_then(|t| coll::parse_collection(&t)) else {
            self.message = "That file is not a Harvesta collection.".into();
            return;
        };
        let mut n = 0;
        for e in list {
            let k = library::entry_ref(&e);
            match self.lib.index.get(&k) {
                Some(&i) => self.entries[i] = Entry { played_session: self.entries[i].played_session, missing: self.entries[i].missing, ..e },
                None => {
                    self.entries.push(e);
                    self.lib.index.insert(k, self.entries.len() - 1);
                }
            }
            n += 1;
        }
        let have: HashSet<String> = self.lib.tree.all().iter().map(|(_, n)| n.name.clone()).collect();
        for node in tree.root {
            if !have.contains(&node.name) {
                fn readd(t: &mut Playlists, parent: Option<u64>, n: coll::Node) {
                    match n.kind {
                        NodeKind::Folder(c) => {
                            let id = t.add(parent, &n.name, NodeKind::Folder(Vec::new()));
                            for x in c {
                                readd(t, Some(id), x);
                            }
                        }
                        k => {
                            t.add(parent, &n.name, k);
                        }
                    }
                }
                readd(&mut self.lib.tree, None, node);
            }
        }
        self.rebuild_index();
        self.check_files();
        self.mark_dirty();
        self.message = format!("Imported a collection with {n} tracks.");
    }

    /// iTunes Library XML, read once when the iTunes folder is opened.
    pub fn load_itunes(&mut self) {
        if self.lib.itunes_tried {
            return;
        }
        self.lib.itunes_tried = true;
        self.lib.itunes = coll::itunes_xml_path(self.lib.prefs.itunes_xml.as_deref())
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|t| coll::parse_itunes(&t));
        if self.lib.itunes.is_none() {
            self.message = "No iTunes Library XML found (set its path in Preferences > File Management).".into();
        }
    }

    fn itunes_entry(&mut self, k: usize) -> Option<usize> {
        let t = self.lib.itunes.as_ref()?.tracks.get(k)?.clone();
        let known = self.lib.index.contains_key(&*t.path.to_string_lossy());
        let i = self.add_file_entry(&t.path);
        if !known {
            // a track not seen before takes iTunes' title and artist as its own
            let e = &mut self.entries[i];
            e.title = if t.title.is_empty() { e.title.clone() } else { t.title.clone() };
            e.artist = t.artist.clone();
        }
        // ratings, play counts, comments, grouping and dates: only into empty fields, in the collection only
        coll::apply_itunes(&mut self.entries[i], &t);
        Some(i)
    }

    /// Audio files directly in an Explorer folder (sub-folders are shown in the tree).
    pub fn dir_files(&mut self, dir: &Path, refresh: bool) -> Vec<PathBuf> {
        if refresh || !self.lib.dir_cache.contains_key(dir) {
            let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
                .map(|rd| rd.flatten().map(|e| e.path()).filter(|p| p.is_file() && library::is_audio(p)).collect())
                .unwrap_or_default();
            v.sort();
            for p in &v {
                if !self.lib.index.contains_key(&*p.to_string_lossy()) {
                    self.read_tags_later(p.clone());
                }
            }
            self.lib.dir_cache.insert(dir.to_path_buf(), v);
        }
        self.lib.dir_cache.get(dir).cloned().unwrap_or_default()
    }

    /// Mix recordings (Audio Recordings folder).
    pub fn refresh_recordings(&mut self) {
        let dir = self.rec_dir();
        self.lib.dir_cache.remove(&dir);
        let files = self.dir_files(&dir, true);
        for p in files {
            if Some(&p) == self.recording_path().as_ref() {
                continue;
            }
            let i = self.add_file_entry(&p);
            if self.entries[i].artist.is_empty() {
                self.entries[i].artist = "Harvesta recording".into();
            }
        }
        // HV-071: the list is drawn again with the new file in it
        self.lib.generation += 1;
    }

    // ------------------------------------------------------------ the track list

    /// Rows of a view, before search and sorting: (entry, position in its list).
    pub fn rows_for(&mut self, view: &View) -> Vec<(usize, Option<usize>)> {
        let all = |s: &App, f: &dyn Fn(&Entry) -> bool| -> Vec<(usize, Option<usize>)> {
            (0..s.entries.len()).filter(|&i| s.entries[i].in_collection && f(&s.entries[i])).map(|i| (i, None)).collect()
        };
        match view {
            View::Collection | View::AllTracks | View::Artists | View::Releases | View::Labels | View::Genres => all(self, &|_| true),
            View::Artist(a) => all(self, &|e| &e.artist == a),
            View::Release(a) => all(self, &|e| &e.album == a),
            View::Label(a) => all(self, &|e| &e.label == a),
            View::Genre(a) => all(self, &|e| &e.genre == a),
            View::Demos => (0..self.entries.len()).filter(|&i| matches!(self.entries[i].source, Source::Demo(_))).map(|i| (i, None)).collect(),
            View::Node(id) => match self.lib.tree.find(*id).map(|n| n.kind.clone()) {
                Some(NodeKind::Playlist(items)) => {
                    let user: Vec<(usize, Option<usize>)> = items.iter().enumerate().filter_map(|(p, k)| self.index_of_ref(k).map(|i| (i, Some(p)))).collect();
                    if self.lib.tree.prep == Some(*id) {
                        // HV-112: the Preparation list also shows the songs whose stems are being
                        // made or wait their turn (shown, never stored)
                        // and every song that still needs analysis or tags, grouped by reason
                        let mut auto: Vec<usize> = self.stem_job_files().iter().map(|f| self.add_file_entry(f)).collect();
                        self.lib.needs.refresh(&self.entries, self.lib.generation);
                        auto.extend(self.lib.needs.with(coll::NEED_ANALYSIS));
                        auto.extend(self.lib.needs.with(coll::NEED_TAGS));
                        prep_rows(&user, &auto)
                    } else {
                        user
                    }
                }
                Some(NodeKind::Smart(s)) => coll::smartlist_rows(&self.entries, &s).into_iter().map(|i| (i, None)).collect(),
                Some(NodeKind::Folder(_)) => {
                    let keys = self.lib.tree.keys_under(*id);
                    keys.iter().filter_map(|k| self.index_of_ref(k)).map(|i| (i, None)).collect()
                }
                None => Vec::new(),
            },
            View::Dir(d) => {
                let files = self.dir_files(d, false);
                files.iter().map(|p| (self.add_file_entry(p), None)).collect()
            }
            View::Recordings => {
                let dir = self.rec_dir();
                let files = self.dir_files(&dir, false);
                let rec = self.recording_path();
                files.iter().filter(|p| Some(*p) != rec.as_ref()).map(|p| (self.add_file_entry(p), None)).collect()
            }
            View::ITunes => {
                self.load_itunes();
                let n = self.lib.itunes.as_ref().map(|l| l.tracks.len()).unwrap_or(0);
                (0..n).filter_map(|k| self.itunes_entry(k)).map(|i| (i, None)).collect()
            }
            View::ITunesList(p) => {
                self.load_itunes();
                let ks = self.lib.itunes.as_ref().and_then(|l| l.playlists.get(*p)).map(|x| x.1.clone()).unwrap_or_default();
                ks.into_iter().filter_map(|k| self.itunes_entry(k)).map(|i| (i, None)).collect()
            }
            View::History => {
                let keys: Vec<String> = self.lib.history.iter().map(|h| h.key.clone()).collect();
                keys.iter().enumerate().map(|(p, k)| (self.key_entry(k), Some(p))).collect()
            }
            View::ArchiveFile(f) => {
                if self.lib.archive_items.0.as_ref() != Some(f) {
                    let items = std::fs::read_to_string(f).map(|t| coll::parse_history(&t)).unwrap_or_default();
                    self.lib.archive_items = (Some(f.clone()), items);
                }
                let keys: Vec<String> = self.lib.archive_items.1.iter().map(|h| h.key.clone()).collect();
                keys.iter().enumerate().map(|(p, k)| (self.key_entry(k), Some(p))).collect()
            }
            View::MusicFolders => {
                // the collection's tracks inside the music folders (selecting the folder imports new files)
                let dirs = self.lib.prefs.music_folders.clone();
                all(self, &|e| e.path.as_ref().map(|p| dirs.iter().any(|d| p.starts_with(d))).unwrap_or(false))
            }
            // HV-058: no streaming here, so the LINK folders list nothing
            // All Remix Sets lists the sets themselves (ui_browser draws them), not tracks
            View::Playlists | View::Explorer | View::Archive | View::Link(_) | View::LinkFolder(..) | View::RemixSets | View::Loops => Vec::new(),
        }
    }

    fn key_entry(&mut self, k: &str) -> usize {
        match self.index_of_ref(k) {
            Some(i) => i,
            None => self.add_file_entry(Path::new(k)),
        }
    }

    /// History item for a row of a History or Archive list.
    pub fn hist_item(&self, pos: Option<usize>) -> Option<&HistItem> {
        let p = pos?;
        match &self.view {
            View::History => self.lib.history.get(p),
            View::ArchiveFile(_) => self.lib.archive_items.1.get(p),
            _ => None,
        }
    }

    /// Work out the rows shown in the track list (cached until something changes).
    pub fn refresh_vis(&mut self, eng: &Engine) {
        // HV-112: the Preparation list also changes when stems advance or a song's needs change,
        // which do not bump the generation: fold those into the key for that view only
        let generation = match self.view {
            View::Node(id) if self.lib.tree.prep == Some(id) => {
                use std::hash::{Hash, Hasher};
                self.lib.needs.refresh(&self.entries, self.lib.generation);
                let mut h = std::collections::hash_map::DefaultHasher::new();
                self.stem_job_files().hash(&mut h);
                self.lib.needs.version.hash(&mut h);
                self.lib.generation ^ h.finish().rotate_left(17)
            }
            _ => self.lib.generation,
        };
        let key = (generation, self.view.clone(), self.search.clone(), self.lib.sort);
        if self.lib.vis_key.as_ref() == Some(&key) {
            return;
        }
        let view = self.view.clone();
        let mut rows = self.rows_for(&view);
        if !self.search.trim().is_empty() {
            let q = self.search.clone();
            rows.retain(|(i, _)| library::matches_search(&self.entries[*i], &q));
        }
        let (col, asc) = self.lib.sort;
        if col.history_only() {
            let items: Vec<Option<HistItem>> = rows.iter().map(|(_, p)| self.hist_item(*p).cloned()).collect();
            let mut order: Vec<usize> = (0..rows.len()).collect();
            order.sort_by(|&a, &b| {
                let (x, y) = (&items[a], &items[b]);
                let o = match (x, y, col) {
                    (Some(x), Some(y), Col::Duration) => x.duration.partial_cmp(&y.duration).unwrap_or(std::cmp::Ordering::Equal),
                    (Some(x), Some(y), Col::Deck) => x.deck.cmp(&y.deck),
                    (Some(x), Some(y), _) => (x.date.clone() + &x.start).cmp(&(y.date.clone() + &y.start)),
                    _ => std::cmp::Ordering::Equal,
                };
                if asc { o } else { o.reverse() }
            });
            rows = order.into_iter().map(|k| rows[k]).collect();
        } else if !(col == Col::Index && asc) {
            let playing: HashSet<usize> = eng.decks.iter().filter(|d| d.playing).filter_map(|d| d.lib_idx).collect();
            let mut ents: Vec<usize> = rows.iter().map(|r| r.0).collect();
            library::sort_rows(&self.entries, &mut ents, col, asc, &|i| playing.contains(&i));
            // give each entry back its positions, in order (duplicates are interchangeable)
            let mut queues: HashMap<usize, VecDeque<Option<usize>>> = HashMap::new();
            let src = if col == Col::Index { rows.iter().rev().copied().collect::<Vec<_>>() } else { rows.clone() };
            for (i, p) in src {
                queues.entry(i).or_default().push_back(p);
            }
            rows = ents.into_iter().map(|i| (i, queues.get_mut(&i).and_then(|q| q.pop_front()).flatten())).collect();
        }
        self.vis = rows.iter().map(|r| r.0).collect();
        self.lib.vis_pos = rows.iter().map(|r| r.1).collect();
        self.lib.sel.retain(|i| *i < self.entries.len());
        self.lib.vis_key = Some(key);
    }

    /// Selected entries in list order (or the focused one).
    pub fn selection(&self) -> Vec<usize> {
        let mut seen = HashSet::new();
        let v: Vec<usize> = self.vis.iter().copied().filter(|i| self.lib.sel.contains(i) && seen.insert(*i)).collect();
        if v.is_empty() { self.selected.into_iter().collect() } else { v }
    }

    pub fn current_playlist(&self) -> Option<u64> {
        match self.view {
            View::Node(id) if self.lib.tree.items(id).is_some() => Some(id),
            _ => None,
        }
    }

    // ------------------------------------------------------------ loading and playing

    /// Before a loaded track goes onto a deck: locked or stored values win; otherwise the
    /// analysis made while loading is stored (File Management > Analyze new tracks when loading).
    /// `pre`: the analysis result the load worker made (`spawn_deck_load`), when it did.
    pub fn prepare_loaded(&mut self, idx: usize, mut t: Track, pre: Option<library::AnalysisResult>) -> Track {
        let on_load = self.lib.prefs.analyze_on_load;
        let markers = self.lib.prefs.auto_markers;
        self.ensure_in_collection(idx);
        let Some(e) = self.entries.get_mut(idx) else { return t };
        // an edited beatgrid (stored markers) is kept like a locked one
        let keep = keeps_its_analysis(e, on_load);
        if keep {
            if let Some(b) = e.bpm {
                t.bpm = b;
            }
            if let Some(g) = e.grid_secs {
                t.grid_offset = g * t.sr as f64;
            }
            // a beatgrid with several markers: the first one gives tempo and offset
            if let Some(&(g, b)) = e.grid_markers.first() {
                t.grid_offset = g * t.sr as f64;
                t.bpm = b;
            }
            if e.key.is_some() {
                t.key = e.key;
            }
        } else if markers == 0 {
            // Automatic Markers: No Markers (the grid starts at the file start)
            t.grid_offset = 0.0;
        }
        // HV-144(b): a streamed track has no samples to measure a gain on (its 0 dB is not a measurement): the entry keeps the gain it has (the one
        // the whole-song analysis found after the first load applies at this, the NEXT load)
        let streamed_gain = t.stream.is_some().then_some(e.gain_db);
        if !keep && (on_load || !e.analyzed) {
            match pre {
                // made on the load worker, stripe file included (rc.41)
                Some(r) => library::store_analysis_fields(e, &r, &AnalyzeOpts::all()),
                // the entry changed while it loaded: made here as before
                None => {
                    let r = library::result_of(&t);
                    library::store_analysis(e, &r, &AnalyzeOpts::all());
                }
            }
        }
        if let Some(g) = streamed_gain {
            e.gain_db = g;
        }
        e.seconds = Some(t.seconds());
        e.failed = false;
        e.missing = false;
        self.mark_dirty();
        t
    }

    /// After loading into a deck: Grid Marker and Cue Point, last loaded track, deck focus.
    /// (`new_analysis_wanted` decides with `prepare_loaded`'s own rule.)
    pub fn after_deck_load(&mut self, d: usize, idx: usize, eng: &mut Engine, as_stem: bool) {
        // HV-081: the song's prepared stems, read from the store. rc.33 Load as Stem: loaded as
        // stem, the deck becomes a Stem Deck when the song has stems; loaded as track, it is a
        // Track Deck and plays the original song (manual 3096-3105)
        if as_stem {
            self.start_stem_load(d, eng, true);
        } else {
            self.stem_loading[d] = None;
            // a deck loaded as a track wants no stems: it leaves the line; the next deck in line may go
            if let Some((nd, nas)) = self.load_gate.cancel(d) {
                self.start_stem_load(nd, eng, nas);
            }
            self.set_flavor(d, false, eng);
            eng.decks[d].stems_off = true;
        }
        let deck = &mut eng.decks[d];
        // the track's stored beatgrid (tempo zones), cue points, hotcues and Analysis Lock
        if let (Some(e), Some(t)) = (self.entries.get(idx), deck.track.clone()) {
            let sr = t.sr as f64;
            if !e.grid_markers.is_empty() {
                deck.grid = Grid::from_secs(&e.grid_markers, sr, t.frames as f64, t.bpm);
            }
            deck.cues = e.cues.iter().map(|c| c.scaled(sr)).collect();
            deck.grid_locked = e.bpm_locked;
            deck.grid_user = e.grid_user;
        }
        let mut added = false;
        if self.lib.prefs.auto_markers == 2 && deck.cues.is_empty() && deck.track.is_some() {
            // Automatic Markers: Grid Marker and Hotcue (Browser.BPM.AutomaticMarkers = 2)
            let g = deck.grid.m(0).pos;
            deck.cue = g;
            let mut c = CuePoint::new(CueType::Cue, g, 0.0);
            c.name = "AutoGrid".into();
            c.hotcue = Some(0);
            deck.cues.push(c);
            added = true;
        }
        // Initially Cue to Load Marker (Loading.Advanced.CueToMarker, manual 6738-6739)
        let mut placed = false;
        if self.prefs.cue_to_load {
            if let Some(p) = deck.cues.iter().find(|c| c.kind == CueType::Load).map(|c| c.pos) {
                deck.pos = p;
                deck.cue = p;
                placed = true;
            }
        }
        // HV-099: with SNAP a song with a known grid starts on its first grid beat (or its
        // Cue Point), never between two beats, so beat jumps from there stay on the grid
        if !placed {
            deck.first_sound_cue = self.prefs.cue_first_beat;
            deck.place_on_grid();
        }
        // what came from the collection is already stored; a new AutoGrid hotcue gets saved
        self.dui.edits_seen[d] = if added { deck.edits.wrapping_sub(1) } else { deck.edits };
        self.lib.last_loaded = self.entries.get(idx).map(library::entry_ref);
        // the deck focus moves when a track is dropped on a deck (`drop_load`), not on a load by
        // menu or button (1.F10)
        self.lib.generation += 1;
    }

    // ------------------------------------------------------------ polling

    pub fn poll_library(&mut self, eng: &mut Engine) {
        let dt = self.lib.last_poll.elapsed().as_secs_f64().min(1.0);
        self.lib.last_poll = Instant::now();
        // folder import
        let mut scan_done = false;
        if let Some(rx) = &self.scan_rx {
            let read_time = self.lib.prefs.read_time;
            let mut changed = false;
            while let Ok(m) = rx.try_recv() {
                match m {
                    ScanMsg::Found(list) => {
                        let n = list.len();
                        for e in list {
                            let k = library::entry_ref(&e);
                            self.lib.new_imports.extend(e.path.clone());
                            match self.lib.index.get(&k) {
                                Some(&i) => self.entries[i].in_collection = true,
                                None => {
                                    let mut e = e;
                                    if let Some((b, key, s)) = self.old_analysis.get(&k) {
                                        e.bpm = Some(*b);
                                        e.key = *key;
                                        e.seconds = Some(*s);
                                        e.analyzed = true;
                                    }
                                    e.has_stripe = library::stripe_file(&k).exists();
                                    self.entries.push(e);
                                    self.lib.index.insert(k, self.entries.len() - 1);
                                }
                            }
                        }
                        self.message = format!("Importing {n} new songs into the Track Collection…");
                        changed = true;
                    }
                    ScanMsg::Tags { path, tags } => {
                        if let Some(&i) = self.lib.index.get(&*path.to_string_lossy()) {
                            library::apply_tags(&mut self.entries[i], &tags, read_time);
                            changed = true;
                        }
                    }
                    ScanMsg::Done => scan_done = true,
                }
            }
            if changed {
                self.mark_dirty();
            }
        }
        if scan_done {
            self.scan_rx = None;
            self.scanning = false;
            let n = self.lib.new_imports.len();
            self.message = format!("Import finished: {n} new songs.");
            let act = after_import(self.lib.prefs.analyze_on_import, n);
            if act == AfterImport::Ask {
                // HV-150: a large import asks first (time, CPU, disk)
                self.lib.import_confirm = Some(ImportConfirm::Import(self.lib.new_imports.drain(..).collect()));
            } else if act == AfterImport::Analyse {
                let jobs: Vec<(PathBuf, AnalyzeOpts)> = self.lib.new_imports.drain(..).map(|p| (p, AnalyzeOpts::all())).collect();
                self.queue_analysis(jobs);
            }
        }
        // HV-150: the cost window is drawn on every frame while a question is open (it was drawn only on the frame a scan
        // ended, so the "Analyze new imported tracks" box snapped back off and a large import's question vanished)
        self.import_confirm_window();
        // background analysis: jobs held back by the heat guard start when it gives that level back
        if self.analyse_rx.is_none() && !self.lib.analysis_queue.is_empty() && !crate::heatguard::is_shed(crate::heatguard::Shed::BackgroundAnalysis) && !crate::heatguard::hold_heavy() {
            let q = std::mem::take(&mut self.lib.analysis_queue);
            self.queue_analysis(q);
        }
        if let Some(rx) = &self.analyse_rx {
            let mut finished = false;
            let mut results = Vec::new();
            loop {
                match rx.try_recv() {
                    Ok(a) => results.push(a),
                    Err(std::sync::mpsc::TryRecvError::Empty) => break,
                    Err(_) => {
                        finished = true;
                        break;
                    }
                }
            }
            for a in results {
                self.analyse_done += 1;
                if let Some(&i) = self.lib.index.get(&*a.path.to_string_lossy()) {
                    match &a.result {
                        Ok(r) => {
                            library::store_analysis(&mut self.entries[i], r, &a.opts);
                            // HV-144(b): a streamed song on a deck takes it as the background job's result (sr 0: the grid is in seconds)
                            if a.opts.bpm {
                                self.lib.reanalyse.stream_landed.push((a.path.clone(), crate::track::Detected { bpm: r.bpm, grid_offset: r.grid_secs, key: r.key }, 0, Some(r.gain_db)));
                            }
                        }
                        Err(_) => self.entries[i].failed = true,
                    }
                    self.mark_dirty();
                }
                if self.analyse_done >= self.analyse_total {
                    finished = true;
                }
            }
            if finished {
                self.analyse_rx = None;
                if self.lib.analysis_queue.is_empty() {
                    self.message = format!("Analysis finished: {} songs.", self.analyse_done);
                } else {
                    let q = std::mem::take(&mut self.lib.analysis_queue);
                    self.queue_analysis(q);
                }
            }
        }
        // jobs
        while let Ok(m) = self.lib.job_rx.try_recv() {
            match m {
                JobMsg::Missing(list) => {
                    for (r, ok) in list {
                        if let Some(&i) = self.lib.index.get(&r) {
                            self.entries[i].missing = !ok;
                        }
                    }
                    self.lib.generation += 1;
                    if self.lib.dlg.consistency_pending {
                        self.lib.dlg.consistency_pending = false;
                        self.open_consistency();
                    }
                }
                JobMsg::Tags(p, t) => {
                    if let Some(&i) = self.lib.index.get(&*p.to_string_lossy()) {
                        let e = &mut self.entries[i];
                        if !e.in_collection {
                            library::apply_tags(e, &t, true);
                            self.lib.generation += 1;
                        }
                    }
                }
                JobMsg::Status(s) => self.message = s,
                JobMsg::Autosaved(r) => {
                    self.lib.autosave_busy = false;
                    if let Err(e) = r {
                        // keep it marked as changed, so the next round tries again
                        self.lib.dirty = true;
                        self.message = format!("Could not autosave the collection: {e}");
                    }
                }
                JobMsg::DropProbed(on, songs) => self.drop_probed(on, songs),
                JobMsg::DropCopied(on, dest, files, done) => self.drop_finished(on, dest, files, done, eng),
            }
        }
        self.autosave();
        // played tracks go into History (start time, duration, deck)
        for d in 0..NDECKS {
            let deck = &eng.decks[d];
            let Some(i) = deck.lib_idx else {
                self.lib.hist_live[d] = None;
                continue;
            };
            if deck.playing && deck.elapsed_secs() > self.prefs.min_playtime && self.entries.get(i).map(|e| !e.played_session).unwrap_or(false) {
                let elapsed = deck.elapsed_secs();
                let e = &mut self.entries[i];
                e.played = true;
                e.played_session = true;
                e.play_count += 1;
                e.last_played = library::today();
                let key = library::entry_ref(e);
                self.lib.history.push(HistItem { key, date: library::today(), start: clock_minus(elapsed), duration: elapsed, deck: d });
                self.lib.hist_live[d] = Some(self.lib.history.len() - 1);
                self.mark_dirty();
            }
            if let Some(h) = self.lib.hist_live[d] {
                let same = self.lib.history.get(h).map(|x| Some(&x.key) == self.entries.get(i).map(library::entry_ref).as_ref()).unwrap_or(false);
                if !same {
                    self.lib.hist_live[d] = None;
                } else if deck.playing {
                    self.lib.history[h].duration += dt;
                }
            }
        }
        self.poll_covers();
    }

    // ------------------------------------------------------------ analysis

    /// HV-150: the question before a whole-library analysis: what it costs, then Analyse or not.
    fn import_confirm_window(&mut self) {
        let Some(q) = self.lib.import_confirm.clone() else { return };
        let threads = if self.lib.parallel { std::thread::available_parallelism().map(|n| n.get().clamp(2, 4)).unwrap_or(2) } else { 1 };
        let (title, n, yes, no) = match &q {
            ImportConfirm::TurnOn(n) => ("Analyze new imported tracks", *n, "Turn on", "Keep off"),
            ImportConfirm::Import(v) => ("Analyze the imported tracks", v.len(), "Analyse them", "Not now"),
        };
        let mut answer = None;
        egui::Window::new(title).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(&self.ctx.clone(), |ui| {
            if matches!(q, ImportConfirm::TurnOn(_)) {
                ui.label("Every song you import from now on would be analysed. For a library of this size that would be:");
            } else {
                ui.label("This import is large. Analysing all of it would be:");
            }
            ui.label(analysis_cost_words(n, threads));
            ui.label("Tracks are always analysed when you load them and when you ask. Nothing is written to your music files.");
            ui.horizontal(|ui| {
                if ui.button(yes).clicked() {
                    answer = Some(true);
                }
                if ui.button(no).clicked() {
                    answer = Some(false);
                }
            });
        });
        let Some(yes) = answer else { return };
        self.lib.import_confirm = None;
        match (q, yes) {
            (ImportConfirm::TurnOn(_), true) => {
                self.lib.prefs.analyze_on_import = true;
                self.mark_dirty();
            }
            (ImportConfirm::Import(v), true) => {
                let jobs = v.into_iter().map(|p| (p, AnalyzeOpts::all())).collect();
                self.queue_analysis(jobs);
            }
            _ => {}
        }
    }

    pub fn queue_analysis(&mut self, jobs: Vec<(PathBuf, AnalyzeOpts)>) {
        if jobs.is_empty() {
            return;
        }
        if self.analyse_rx.is_some() {
            self.lib.analysis_queue.extend(jobs);
            self.message = "Added to the analysis queue.".into();
            return;
        }
        // heat guard level 3: a running job finishes, no new one starts; it waits in the queue and starts when the level is given back
        if crate::heatguard::is_shed(crate::heatguard::Shed::BackgroundAnalysis) || crate::heatguard::hold_heavy() {
            self.lib.analysis_queue.extend(jobs);
            self.message = "Analysis waits: the processor is hot or the battery is low.".into();
            return;
        }
        self.analyse_total = jobs.len();
        self.analyse_done = 0;
        self.message = format!("Analysing {} songs…", jobs.len());
        let threads = if self.lib.parallel { std::thread::available_parallelism().map(|n| n.get().clamp(2, 4)).unwrap_or(2) } else { 1 };
        self.analyse_rx = Some(library::analyse_all(jobs, self.ctx.clone(), threads));
    }

    /// Analyze (Async) on entries.
    pub fn analyze_entries(&mut self, idxs: &[usize], opts: AnalyzeOpts) {
        let mut jobs = Vec::new();
        for &i in idxs {
            self.ensure_in_collection(i);
            let e = &self.entries[i];
            if e.source == Source::File && !e.missing {
                if let Some(p) = &e.path {
                    jobs.push((p.clone(), opts));
                }
            }
        }
        if jobs.is_empty() {
            self.message = "Nothing to analyse here (demo grooves are analysed already).".into();
        }
        self.queue_analysis(jobs);
    }

    // ------------------------------------------------------------ playlists

    pub fn keys_of(&self, idxs: &[usize]) -> Vec<String> {
        idxs.iter().filter_map(|&i| self.entries.get(i)).map(library::entry_ref).collect()
    }

    pub fn create_playlist(&mut self, parent: Option<u64>, name: &str, idxs: &[usize]) -> u64 {
        for &i in idxs {
            self.ensure_in_collection(i);
        }
        let keys = self.keys_of(idxs);
        let name = if name.trim().is_empty() { "New Playlist".to_string() } else { name.trim().to_string() };
        let id = self.lib.tree.add(parent, &name, NodeKind::Playlist(keys));
        self.mark_dirty();
        id
    }

    pub fn append_to(&mut self, id: u64, idxs: &[usize], at: Option<usize>) {
        for &i in idxs {
            self.ensure_in_collection(i);
        }
        let keys = self.keys_of(idxs);
        if let Some(v) = self.lib.tree.items_mut(id) {
            match at {
                Some(p) => coll::insert_at(v, p, &keys),
                None => v.extend(keys),
            }
            let name = self.lib.tree.find(id).map(|n| n.name.clone()).unwrap_or_default();
            self.message = format!("Added {} tracks to \"{name}\".", idxs.len());
            self.mark_dirty();
        }
    }

    fn prep_id(&mut self) -> u64 {
        match self.lib.tree.prep.filter(|&p| self.lib.tree.items(p).is_some()) {
            Some(p) => p,
            None => {
                let id = self.lib.tree.add(None, &self.lib.tree.unique_name("Preparation"), NodeKind::Playlist(Vec::new()));
                self.lib.tree.prep = Some(id);
                id
            }
        }
    }

    pub fn prep_append(&mut self, idxs: &[usize]) {
        let id = self.prep_id();
        self.append_to(id, idxs, None);
    }

    pub fn prep_add_next(&mut self, idxs: &[usize]) {
        let id = self.prep_id();
        for &i in idxs {
            self.ensure_in_collection(i);
        }
        let keys = self.keys_of(idxs);
        let last = self.lib.last_loaded.clone();
        if let Some(v) = self.lib.tree.items_mut(id) {
            coll::add_as_next(v, last.as_deref(), &keys);
        }
        self.message = format!("Added {} tracks as next to the Preparation list.", idxs.len());
        self.mark_dirty();
    }

    pub fn prep_keys(&self) -> HashSet<String> {
        self.lib.tree.prep.and_then(|p| self.lib.tree.items(p)).map(|v| v.iter().cloned().collect()).unwrap_or_default()
    }

    /// Delete selected entries from the current playlist (not from the collection).
    pub fn delete_from_playlist(&mut self) {
        let Some(id) = self.current_playlist() else { return };
        let pos: HashSet<usize> = self.vis.iter().zip(self.lib.vis_pos.iter()).filter(|(i, _)| self.lib.sel.contains(i) || self.selected == Some(**i) && self.lib.sel.is_empty()).filter_map(|(_, p)| *p).collect();
        if let Some(v) = self.lib.tree.items_mut(id) {
            coll::remove_positions(v, &pos);
        }
        self.lib.sel.clear();
        self.mark_dirty();
    }

    /// Consolidate: make the current sorting the playlist's original order.
    pub fn consolidate(&mut self, id: u64) {
        if self.view != View::Node(id) {
            self.message = "Select the playlist and sort it first, then Consolidate.".into();
            return;
        }
        if !self.search.is_empty() {
            self.message = "Clear the search before Consolidate, so no tracks are left out.".into();
            return;
        }
        let keys = self.keys_of(&self.vis.clone());
        if let Some(v) = self.lib.tree.items_mut(id) {
            *v = keys;
        }
        self.lib.sort = (Col::Index, true);
        self.mark_dirty();
        self.message = "The sorted order is now the playlist's order.".into();
    }

    /// Drag rows inside a playlist in original order: move the selected entries before row `to`.
    pub fn reorder_selection(&mut self, to_row: usize) {
        let Some(id) = self.current_playlist() else { return };
        if self.lib.sort != (Col::Index, true) || !self.search.is_empty() {
            return;
        }
        let pos: Vec<usize> = self.vis.iter().zip(self.lib.vis_pos.iter()).filter(|(i, _)| self.lib.sel.contains(i)).filter_map(|(_, p)| *p).collect();
        let to = self.lib.vis_pos.get(to_row).copied().flatten().unwrap_or(self.lib.vis_pos.len());
        if let Some(v) = self.lib.tree.items_mut(id) {
            coll::move_positions(v, &pos, to);
        }
        self.mark_dirty();
    }

    pub fn reset_played(&mut self, idxs: &[usize]) {
        for &i in idxs {
            let e = &mut self.entries[i];
            e.played = false;
            e.played_session = false;
            e.play_count = 0;
        }
        self.mark_dirty();
    }

    // ------------------------------------------------------------ collection maintenance

    /// Remove entries from the app (decks, loads and selections keep pointing at the right ones).
    pub fn remove_entries(&mut self, kill: &HashSet<usize>, eng: &mut Engine) {
        if kill.is_empty() {
            return;
        }
        let mut map = vec![None; self.entries.len()];
        let mut n = 0;
        for (i, m) in map.iter_mut().enumerate() {
            if !kill.contains(&i) {
                *m = Some(n);
                n += 1;
            }
        }
        let remap = |x: Option<usize>| x.and_then(|i| map.get(i).copied().flatten());
        for d in eng.decks.iter_mut() {
            d.lib_idx = remap(d.lib_idx);
        }
        for l in self.loading.iter_mut() {
            if let Some(p) = l {
                match remap(Some(p.idx)) {
                    Some(ni) => p.idx = ni,
                    None => *l = None,
                }
            }
        }
        self.preview_idx = remap(self.preview_idx);
        if let Some((pi, _)) = &self.preview_load {
            if remap(Some(*pi)).is_none() {
                self.preview_load = None;
            }
        }
        self.selected = remap(self.selected);
        let mut i = 0;
        self.entries.retain(|_| {
            let keep = !kill.contains(&i);
            i += 1;
            keep
        });
        self.lib.sel.clear();
        self.lib.inline = None;
        // dialogs holding entry numbers would point at other tracks now
        self.lib.dlg.drop_track_dialogs();
        self.lib.ui.preview_stripe = None;
        self.vis.clear();
        self.rebuild_index();
        self.mark_dirty();
    }

    /// Delete from Collection: the tracks leave the collection and all playlists. The files stay
    /// exactly as they are: no tags are touched, nothing goes to the Recycle Bin (HV-050).
    pub fn delete_from_collection(&mut self, idxs: &[usize], eng: &mut Engine) {
        let keys: HashSet<String> = self.keys_of(idxs).into_iter().collect();
        self.lib.tree.remove_keys(&keys);
        // demo grooves stay available (they are built in); their edits are dropped
        let mut kill = HashSet::new();
        for &i in idxs {
            match self.entries[i].source {
                Source::Demo(d) => {
                    let fresh = library::demo_entries().remove(d);
                    self.entries[i] = Entry { bpm: self.entries[i].bpm, seconds: self.entries[i].seconds, key: self.entries[i].key, ..fresh };
                }
                Source::File => {
                    kill.insert(i);
                }
            }
        }
        self.remove_entries(&kill, eng);
        self.message = format!("Deleted {} tracks from the collection. The files were not touched.", keys.len());
    }

    /// Relocate missing tracks: look for files with the same name below a folder.
    pub fn relocate_entries(&mut self, idxs: &[usize], folder: &Path) {
        let found = coll::relocate(&self.entries, idxs, folder);
        let n = self.apply_relocations(found);
        self.message = format!("Relocated {n} of {} tracks.", idxs.len());
    }

    /// Entries pointed at the files found for them (the collection only; no file is touched).
    /// Returns how many were relinked.
    pub fn apply_relocations(&mut self, found: Vec<(usize, PathBuf)>) -> usize {
        let mut n = 0;
        for (i, p) in found {
            let old = library::entry_ref(&self.entries[i]);
            let new = p.to_string_lossy().to_string();
            if self.lib.index.contains_key(&new) && new != old {
                continue; // that file is already its own entry
            }
            self.entries[i].path = Some(p);
            self.entries[i].missing = false;
            self.lib.tree.rekey(&old, &new);
            for h in self.lib.history.iter_mut() {
                if h.key == old {
                    h.key = new.clone();
                }
            }
            n += 1;
        }
        self.rebuild_index();
        self.mark_dirty();
        n
    }

    pub fn open_consistency(&mut self) {
        self.lib.dlg.consistency = Some((coll::consistency(&self.entries), 0));
    }

    // ------------------------------------------------------------ tags in files

    /// Tags, covers and ratings live only in the collection; no music file is ever written
    /// (HV-050). Kept as a no-op so callers need no change.
    pub fn write_tags(&mut self, _idxs: &[usize], _cover: Option<()>) {}

    // ------------------------------------------------------------ export

    /// Export Playlist / Export the Collection: a folder with the list file and, if asked,
    /// copies of the tracks named by File structure mode.
    pub fn export_list(&mut self, title: &str, idxs: &[usize], dest: &Path, fmt: usize, copy: bool) {
        let mode = self.lib.prefs.file_structure;
        let folders = library::music_folders(&self.entries, &library::user_music_folder());
        if let Err(m) = library::check_outside(dest, &folders) {
            self.message = m;
            return;
        }
        let list: Vec<Entry> = idxs.iter().map(|&i| self.entries[i].clone()).filter(|e| e.source == Source::File).collect();
        let name = title.trim_start_matches('$').trim().to_string();
        let name = if name.is_empty() { "Export".to_string() } else { name };
        let dest = dest.to_path_buf();
        let tx = self.lib.job_tx.clone();
        let shown = name.clone();
        std::thread::spawn(move || {
            let msg = coll::run_export(&name, &list, &dest, fmt, copy, mode, &folders, &mut |m| {
                let _ = tx.send(JobMsg::Status(m));
            });
            let _ = tx.send(JobMsg::Status(msg));
        });
        self.message = format!("Exporting \"{shown}\"…");
    }

    // ------------------------------------------------------------ covers and stripes

    fn poll_covers(&mut self) {
        while let Ok((k, img)) = self.lib.covers.rx.try_recv() {
            self.lib.covers.pending.remove(&k);
            let tex = img.map(|im| self.ctx.load_texture(k.clone(), im, egui::TextureOptions::LINEAR));
            self.lib.covers.tex.insert(k.clone(), tex);
            self.lib.covers.order.push_back(k);
            while self.lib.covers.order.len() > 400 {
                if let Some(old) = self.lib.covers.order.pop_front() {
                    self.lib.covers.tex.remove(&old);
                }
            }
        }
    }

    /// The cover texture of an entry (None while it loads or when it has no cover).
    pub fn cover_texture(&mut self, i: usize, size: u32) -> Option<egui::TextureHandle> {
        let e = self.entries.get(i)?;
        if e.cover_removed && e.cover_file.is_none() {
            return None;
        }
        if !e.has_cover && e.cover_file.is_none() {
            return None;
        }
        let key = format!("{}|{size}", library::entry_ref(e));
        if let Some(t) = self.lib.covers.tex.get(&key) {
            return t.clone();
        }
        if self.lib.covers.pending.insert(key.clone()) {
            let _ = self.lib.covers.tx.send(CoverReq { key, file: e.path.clone(), custom: e.cover_file.clone(), size });
        }
        None
    }

    /// Import Cover: the picture is kept with the collection, never written into the file.
    pub fn import_cover(&mut self, idxs: &[usize], img: &Path) {
        let Ok(bytes) = std::fs::read(img) else {
            self.message = "Could not read that picture.".into();
            return;
        };
        if tags::decode_image(&bytes, 16).is_none() {
            self.message = "That file is not a JPEG or PNG picture.".into();
            return;
        }
        let dir = library::data_dir().join("Covers");
        let _ = std::fs::create_dir_all(&dir);
        let ext = if tags::image_mime(&bytes) == "image/png" { "png" } else { "jpg" };
        for &i in idxs {
            self.ensure_in_collection(i);
            let r = library::entry_ref(&self.entries[i]);
            let f = dir.join(format!("{}.{ext}", library::hash_str(&r)));
            if std::fs::write(&f, &bytes).is_ok() {
                self.entries[i].cover_file = Some(f);
                self.entries[i].cover_removed = false;
            }
            self.lib.covers.forget(&format!("{r}|"));
        }
        self.mark_dirty();
    }

    pub fn delete_cover(&mut self, idxs: &[usize]) {
        for &i in idxs {
            let r = library::entry_ref(&self.entries[i]);
            if let Some(f) = self.entries[i].cover_file.take() {
                let _ = std::fs::remove_file(f);
            }
            self.entries[i].cover_removed = true;
            self.lib.covers.forget(&format!("{r}|"));
        }
        self.mark_dirty();
    }

    /// The saved overview stripe of an entry (for the Preview Player before it has loaded).
    pub fn stripe_of(&mut self, i: usize) -> Option<Vec<[u8; 4]>> {
        let r = library::entry_ref(self.entries.get(i)?);
        if self.lib.stripe.as_ref().map(|s| s.0 != r).unwrap_or(true) {
            self.lib.stripe = library::load_stripe(&r).map(|s| (r.clone(), s));
        }
        self.lib.stripe.as_ref().filter(|s| s.0 == r).map(|s| s.1.clone())
    }

    /// Show in Explorer.
    pub fn show_in_explorer(&mut self, i: usize) {
        if let Some(p) = self.entries.get(i).and_then(|e| e.path.clone()) {
            #[cfg(windows)]
            let r = std::process::Command::new("explorer").arg(format!("/select,{}", p.to_string_lossy())).spawn();
            #[cfg(not(windows))]
            let r = std::process::Command::new("xdg-open").arg(p.parent().unwrap_or(Path::new("/"))).spawn();
            if r.is_err() {
                self.message = "Could not open the file explorer.".into();
            }
        }
    }

    /// Search in Playlists: report which playlists hold the selected tracks.
    pub fn search_in_playlists(&mut self, idxs: &[usize]) {
        let mut lines = Vec::new();
        for &i in idxs {
            let e = &self.entries[i];
            let found = self.lib.tree.containing(&library::entry_ref(e));
            let name = if e.artist.is_empty() { e.title.clone() } else { format!("{} - {}", e.artist, e.title) };
            lines.push((name, found));
        }
        self.lib.dlg.report = Some(lines);
    }
}

/// HV-112: the Preparation list's re-analyse line: how many songs have an older analysis (taken
/// when the view opens and when a run ends) and the run in progress.
#[derive(Default)]
pub struct Reanalyse {
    pub count: Option<usize>,
    pub progress: Option<std::sync::Arc<crate::track::ReanalyseProgress>>,
    /// What the run sends: the song, what was found and its sample rate (for the grid).
    pub rx: Option<std::sync::mpsc::Receiver<(PathBuf, crate::track::Detected, u32)>>,
    /// Preparing the saved waveforms ahead of a set (DEV2's track::start_prepare_waves): how many
    /// songs have an analysis but no waveform yet (taken like `count`), and the run.
    pub waves_missing: Option<usize>,
    pub waves: Option<std::sync::Arc<crate::track::ReanalyseProgress>>,
    /// `--script` "analyse <path>": one song each, taken into its collection entry by
    /// `App::poll_script_analyse`.
    pub script: Vec<std::sync::mpsc::Receiver<(PathBuf, crate::track::Detected, u32)>>,
    /// HV-144(b): the whole-song analysis of a streamed song (one background decode, then freed), taken into its entry and
    /// its deck by `App::poll_stream_analysis`.
    pub stream: Vec<std::sync::mpsc::Receiver<(PathBuf, crate::track::Detected, u32, Option<f32>)>>,
    /// The Analyze dialog's results (sr 0: `grid_offset` is in seconds), for the decks that hold the song streamed.
    pub stream_landed: Vec<(PathBuf, crate::track::Detected, u32, Option<f32>)>,
}

/// The waveform line: "312 tracks need their waveform prepared", or "Preparing waveforms: 120 of
/// 312" while it runs; None (hidden) at 0.
pub fn waves_line(missing: usize, run: Option<(usize, usize)>) -> Option<String> {
    match run {
        Some((done, total)) => Some(format!("Preparing waveforms: {} of {}", thousands(done), thousands(total))),
        None if missing > 0 => Some(format!("{} {} their waveform prepared", thousands(missing), if missing == 1 { "track needs" } else { "tracks need" })),
        None => None,
    }
}

/// How many saved analyses in `dir` have no saved waveform beside them (`<hash>.analysis` without
/// `<hash>.wave`): the songs start_prepare_waves would work on. One folder read, so it stays quick
/// with 10k songs; nothing is written.
pub fn waves_missing_in(dir: &std::path::Path) -> usize {
    let Ok(rd) = std::fs::read_dir(dir) else { return 0 };
    let (mut analyses, mut waves) = (HashSet::new(), HashSet::new());
    for e in rd.flatten() {
        let p = e.path();
        let (Some(stem), Some(ext)) = (p.file_stem().map(|s| s.to_os_string()), p.extension()) else { continue };
        if ext == "analysis" {
            analyses.insert(stem);
        } else if ext == "wave" {
            waves.insert(stem);
        }
    }
    analyses.difference(&waves).count()
}

/// The app's saved analyses: `Analysis` in its data folder (where track.rs keeps them).
pub fn waves_missing() -> usize {
    waves_missing_in(&crate::library::data_dir().join("Analysis"))
}

/// The line's words, None when there is nothing to say (no older analyses, nothing running):
/// "1,240 tracks can be re-analysed with the newer analyser", "Re-analysing with the newer
/// analyser: 120 of 1,240". `run` is (done, total) while a run is going.
pub fn reanalyse_line(count: usize, run: Option<(usize, usize)>) -> Option<String> {
    match run {
        Some((done, total)) => Some(format!("Re-analysing with the newer analyser: {} of {}", thousands(done), thousands(total))),
        None if count > 0 => Some(format!("{} {} can be re-analysed with the newer analyser", thousands(count), if count == 1 { "track" } else { "tracks" })),
        None => None,
    }
}

/// 1240 as "1,240".
pub fn thousands(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (k, c) in s.chars().enumerate() {
        if k > 0 && (s.len() - k) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// A song the re-analysis finished: its BPM, beatgrid (when the rate is known) and key go into
/// its collection entry; a BPM Lock keeps the BPM and grid. The analysis and waveform are already
/// saved by the re-analysis; nothing is written to the music file.
pub fn apply_reanalysis(e: &mut Entry, d: &crate::track::Detected, sr: Option<u32>) {
    // HV-177: a grid edited by hand (not only a locked one) is never replaced by this automatic re-analysis
    if !e.bpm_locked && !e.grid_user {
        e.bpm = Some(d.bpm);
        if let Some(sr) = sr.filter(|r| *r > 0) {
            e.grid_secs = Some(d.grid_offset / sr as f64);
            e.grid_markers.clear();
        }
    }
    if d.key.is_some() {
        e.key = d.key;
    }
    e.analyzed = true;
    e.failed = false;
}

/// HV-112: the Preparation list's rows. The user's own items come first, exactly as they are
/// (their order, their place numbers); then the songs with stems queued or being made that are
/// not among them, in job order, with no place (they are shown, never stored). A song the user
/// did not add is therefore gone once its stems are done, and the user's list is never changed.
pub fn prep_rows(user: &[(usize, Option<usize>)], jobs: &[usize]) -> Vec<(usize, Option<usize>)> {
    let mut out = user.to_vec();
    let mut seen: HashSet<usize> = user.iter().map(|r| r.0).collect();
    for &j in jobs {
        if seen.insert(j) {
            out.push((j, None));
        }
    }
    out
}

/// HV-112: what the Preparation list says about a song's stems: "stems queued (2nd)", "stems 42
/// %, about 3:45 left"; nothing once they are ready (the status is cleared) or when there are
/// none.
pub fn prep_stem_words(s: &crate::stemjobs::StemStatus) -> Option<String> {
    use crate::stemjobs::StemStatus;
    match *s {
        StemStatus::Queued { .. } => s.words().map(|w| w.replacen("waiting for stems", "stems queued", 1)),
        StemStatus::Running { .. } => s.words().map(|w| w.replacen("preparing stems", "stems", 1)),
        StemStatus::Ready | StemStatus::None => None,
    }
}

/// HV-058: is this file a Traktor Pak? (remix::file_is_pak)
fn file_is_pak(p: &Path) -> bool {
    crate::remix::file_is_pak(p)
}

#[cfg(test)]
mod font_tests {
    use super::*;

    /// HV-112, rule 1: songs with stems queued or being made show in the Preparation list, with
    /// "stems queued" or "stems x %" and the time left.
    #[test]
    fn prep_shows_songs_with_stem_jobs_and_their_words() {
        use crate::stemjobs::StemStatus;
        let user = vec![(4, Some(0)), (9, Some(1))];
        let rows = prep_rows(&user, &[7, 2]);
        assert_eq!(rows, vec![(4, Some(0)), (9, Some(1)), (7, None), (2, None)]);
        assert_eq!(prep_stem_words(&StemStatus::Queued { position: 2 }).as_deref(), Some("stems queued (2nd)"));
        let w = prep_stem_words(&StemStatus::Running { pct: 0.42, eta_secs: Some(225.0), paused: false }).unwrap();
        assert!(w.starts_with("stems 42 %") && w.contains("3:45"), "{w}");
    }

    /// HV-112, rule 2: a song the user did not add leaves the list when its stems are done.
    #[test]
    fn prep_drops_a_song_it_added_once_its_stems_are_done() {
        let user = vec![(4, Some(0))];
        assert_eq!(prep_rows(&user, &[7]).len(), 2);
        // stems done: no longer a job, so no longer a row
        assert_eq!(prep_rows(&user, &[]), user);
    }

    /// HV-112, rule 3: a song the user did add stays, with the stems status cleared.
    #[test]
    fn prep_keeps_a_users_song_and_clears_its_status() {
        use crate::stemjobs::StemStatus;
        let user = vec![(4, Some(0)), (7, Some(1))];
        // while its stems are made it appears once, in its own place
        assert_eq!(prep_rows(&user, &[7]), user);
        // done: still there, and nothing is said about stems
        assert_eq!(prep_rows(&user, &[]), user);
        assert_eq!(prep_stem_words(&StemStatus::Ready), None);
        assert_eq!(prep_stem_words(&StemStatus::None), None);
    }

    fn song(title: &str, artist: &str, analysed: bool) -> Entry {
        Entry {
            title: title.into(),
            artist: artist.into(),
            path: Some(PathBuf::from(format!("C:/m/{title}.mp3"))),
            in_collection: true,
            analyzed: analysed,
            bpm: analysed.then_some(124.0),
            grid_markers: if analysed { vec![(0.1, 124.0)] } else { Vec::new() },
            key: analysed.then_some(3),
            gain_db: analysed.then_some(-1.0),
            ..Default::default()
        }
    }

    /// HV-112: each reason a song needs preparing, with its words, and leaving once it is met.
    #[test]
    fn prep_needs_each_reason_and_leaves_when_fixed() {
        use crate::collection::{need_words, NeedsIndex, NEED_ANALYSIS, NEED_TAGS};
        let mut es = vec![song("Ready", "A", true), song("Raw", "B", false), song("", "C", true), song("Bare", "", false)];
        es[1].bpm = Some(120.0); // BPM known, the rest not
        let mut idx = NeedsIndex::default();
        idx.refresh(&es, 1);
        assert_eq!(idx.with(NEED_ANALYSIS), vec![1, 3]);
        assert_eq!(idx.with(NEED_TAGS), vec![2, 3]);
        assert_eq!((idx.count(NEED_ANALYSIS), idx.count(NEED_TAGS)), (2, 2));
        assert_eq!(need_words(&es[0]), None);
        assert_eq!(need_words(&es[1]).as_deref(), Some("not analysed: grid, key, gain"));
        assert_eq!(need_words(&es[2]).as_deref(), Some("missing tags: title"));
        assert_eq!(need_words(&es[3]).as_deref(), Some("not analysed: BPM, grid, key, gain; missing tags: artist"));
        // a missing file or a song outside the collection needs nothing here
        let mut gone = song("Gone", "D", false);
        gone.missing = true;
        assert_eq!(crate::collection::entry_needs(&gone), 0);
        // fixed: analysed and tagged, it leaves (seen at once by touch, or by the next rebuild)
        es[1] = song("Raw", "B", true);
        idx.touch(&es, 1);
        assert_eq!(idx.with(NEED_ANALYSIS), vec![3]);
        es[2].title = "Named".into();
        idx.refresh(&es, 2);
        assert_eq!(idx.with(NEED_TAGS), vec![3]);
        // the version (the track list's cache key) moves only when a song's needs change
        let v = idx.version;
        idx.refresh(&es, 2);
        assert_eq!(idx.version, v, "nothing changed");
        // a change that did not bump the generation is seen within a round of steps
        es[3] = song("Bare", "E", true);
        for _ in 0..(es.len() / NeedsIndex::STEP + 1) {
            idx.refresh(&es, 2);
        }
        assert_eq!((idx.count(NEED_ANALYSIS), idx.count(NEED_TAGS)), (0, 0));
        assert!(idx.version > v, "the change moved the version");
        // the user's own entries stay in front, untouched, whatever the needs
        let user = vec![(0, Some(0)), (3, Some(1))];
        let rows = prep_rows(&user, &[1, 3, 2]);
        assert_eq!(rows, vec![(0, Some(0)), (3, Some(1)), (1, None), (2, None)]);
    }

    /// HV-112: stays fast with 10,000 songs: a rebuild, a step and the Preparation rows.
    #[test]
    fn prep_needs_are_fast_with_ten_thousand_songs() {
        use crate::collection::{NeedsIndex, NEED_ANALYSIS, NEED_TAGS};
        let es: Vec<Entry> = (0..10_000).map(|i| song(&format!("t{i}"), if i % 7 == 0 { "" } else { "a" }, i % 3 != 0)).collect();
        let mut idx = NeedsIndex::default();
        let t = std::time::Instant::now();
        idx.refresh(&es, 1);
        let rebuild = t.elapsed();
        let t = std::time::Instant::now();
        idx.refresh(&es, 1);
        let step = t.elapsed();
        let t = std::time::Instant::now();
        let mut auto = idx.with(NEED_ANALYSIS);
        auto.extend(idx.with(NEED_TAGS));
        let user: Vec<(usize, Option<usize>)> = (0..200).map(|i| (i * 3, Some(i))).collect();
        let rows = prep_rows(&user, &auto);
        let list = t.elapsed();
        assert!(rows.len() > 3_000);
        // generous limits for a debug build on a busy machine; release is far faster
        assert!(rebuild.as_millis() < 50, "rebuild {rebuild:?}");
        assert!(step.as_millis() < 5, "step {step:?}");
        assert!(list.as_millis() < 50, "rows {list:?}");
    }

    /// HV-112: the re-analyse line: the count, the run's progress, hidden when there is nothing.
    #[test]
    fn prep_reanalyse_line_counts_runs_and_hides() {
        assert_eq!(reanalyse_line(1240, None).as_deref(), Some("1,240 tracks can be re-analysed with the newer analyser"));
        assert_eq!(reanalyse_line(1, None).as_deref(), Some("1 track can be re-analysed with the newer analyser"));
        assert_eq!(reanalyse_line(0, None), None, "hidden at 0");
        assert_eq!(reanalyse_line(0, Some((120, 1240))).as_deref(), Some("Re-analysing with the newer analyser: 120 of 1,240"));
        assert_eq!((thousands(0), thousands(999), thousands(1000), thousands(1234567)), ("0".into(), "999".into(), "1,000".into(), "1,234,567".into()));
        // the waveform line: the count, the run's progress, hidden at 0
        assert_eq!(waves_line(312, None).as_deref(), Some("312 tracks need their waveform prepared"));
        assert_eq!(waves_line(1, None).as_deref(), Some("1 track needs their waveform prepared"));
        assert_eq!(waves_line(0, None), None, "hidden at 0");
        assert_eq!(waves_line(0, Some((3, 1240))).as_deref(), Some("Preparing waveforms: 3 of 1,240"));
    }

    /// HV-112/HV-113: the waveform count is the analyses without a waveform beside them.
    #[test]
    fn prep_counts_the_analyses_without_a_waveform() {
        let dir = std::env::temp_dir().join(format!("hv112-waves-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(waves_missing_in(&dir), 0);
        for f in ["a.analysis", "a.wave", "b.analysis", "c.analysis", "d.wave", "e.txt"] {
            std::fs::write(dir.join(f), b"x").unwrap();
        }
        assert_eq!(waves_missing_in(&dir), 2, "b and c");
        std::fs::write(dir.join("b.wave"), b"x").unwrap();
        assert_eq!(waves_missing_in(&dir), 1);
        assert_eq!(waves_missing_in(&dir.join("gone")), 0, "no folder: nothing to do");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// HV-112: a re-analysed song's results go into its entry; a BPM Lock keeps BPM and grid.
    #[test]
    fn prep_reanalysis_updates_the_entry_and_keeps_a_lock() {
        use crate::track::Detected;
        let d = Detected { bpm: 125.0, grid_offset: 4410.0, key: Some(7) };
        let mut e = song("Old", "A", true);
        apply_reanalysis(&mut e, &d, Some(44100));
        assert_eq!((e.bpm, e.grid_secs, e.key, e.grid_markers.is_empty()), (Some(125.0), Some(0.1), Some(7), true));
        // no rate known: the grid stays as it was
        let mut f = song("Old", "A", true);
        let grid = f.grid_markers.clone();
        apply_reanalysis(&mut f, &d, None);
        assert_eq!((f.bpm, f.grid_markers.clone()), (Some(125.0), grid));
        // a BPM Lock keeps the BPM and grid; the key still updates
        let mut g = song("Locked", "A", true);
        g.bpm_locked = true;
        apply_reanalysis(&mut g, &d, Some(44100));
        assert_eq!((g.bpm, g.key), (Some(124.0), Some(7)));
    }

    fn result(bpm: f64, grid_secs: f64) -> library::AnalysisResult {
        library::AnalysisResult { bpm, grid_secs, key: Some(9), seconds: 300.0, gain_db: -2.0, stripe: Vec::new() }
    }

    /// HV-177: automatic re-analysis (the version re-analysis, a load, an import) never changes a grid
    /// edited by hand; the key and gain still update.
    #[test]
    fn hv177_automatic_reanalysis_never_changes_a_hand_edited_grid() {
        use crate::track::Detected;
        let mut e = song("Edited", "A", true);
        e.grid_user = true;
        e.grid_secs = Some(0.37);
        e.grid_markers = vec![(0.37, 123.5), (90.0, 124.0)];
        let before = (e.bpm, e.grid_secs, e.grid_markers.clone());
        apply_reanalysis(&mut e, &Detected { bpm: 125.0, grid_offset: 4410.0, key: Some(7) }, Some(44100));
        assert_eq!((e.bpm, e.grid_secs, e.grid_markers.clone()), before.clone());
        assert_eq!(e.key, Some(7));
        // the load and import path (AnalyzeOpts::all)
        library::store_analysis_fields(&mut e, &result(126.0, 0.2), &AnalyzeOpts::all());
        assert_eq!((e.bpm, e.grid_secs, e.grid_markers.clone()), before);
        assert!(e.grid_user && e.key == Some(9) && e.gain_db == Some(-2.0));
        // a load keeps it too
        assert!(keeps_its_analysis(&e, true) && !new_analysis_wanted(&e, true));
    }

    /// HV-177: an explicit Analyze asks first; "Keep grid" keeps it, "Replace" replaces it as Traktor
    /// does (a lock still keeps it unless Replace Locked Values is ticked) and the flag goes.
    #[test]
    fn hv177_explicit_analyze_asks_then_keeps_or_replaces() {
        let mut v = vec![song("Edited", "A", true), song("Plain", "A", true), song("Locked", "A", true)];
        v[0].grid_user = true;
        v[2].grid_user = true;
        v[2].bpm_locked = true;
        let all = AnalyzeOpts::all();
        assert_eq!(user_grids_to_replace(&v, &[0, 1, 2], &all), 1, "only the unlocked edited grid is asked about");
        assert_eq!(user_grids_to_replace(&v, &[0, 1, 2], &AnalyzeOpts { replace_locked: true, ..all }), 2);
        assert_eq!(user_grids_to_replace(&v, &[0, 1, 2], &AnalyzeOpts { bpm: false, ..all }), 0, "no BPM, no grid change");
        assert_eq!(user_grids_to_replace(&v, &[1], &all), 0);
        // Keep grid
        let mut k = v[0].clone();
        library::store_analysis_fields(&mut k, &result(126.0, 0.2), &all);
        assert_eq!((k.bpm, k.grid_markers.clone(), k.grid_user), (Some(124.0), vec![(0.1, 124.0)], true));
        // Replace
        let mut r = v[0].clone();
        library::store_analysis_fields(&mut r, &result(126.0, 0.2), &AnalyzeOpts { replace_user_grid: true, ..all });
        assert_eq!((r.bpm, r.grid_secs, r.grid_markers.is_empty(), r.grid_user), (Some(126.0), Some(0.2), true, false));
        // a locked one keeps its grid even on Replace, unless Replace Locked Values
        let mut l = v[2].clone();
        library::store_analysis_fields(&mut l, &result(126.0, 0.2), &AnalyzeOpts { replace_user_grid: true, ..all });
        assert_eq!(l.bpm, Some(124.0));
        library::store_analysis_fields(&mut l, &result(126.0, 0.2), &AnalyzeOpts { replace_user_grid: true, replace_locked: true, ..all });
        assert_eq!((l.bpm, l.grid_user), (Some(126.0), false));
    }

    /// HV-177: the flag is saved with the collection.
    #[test]
    fn hv177_flag_saved_with_the_collection() {
        let mut e = song("Edited", "A", true);
        for on in [true, false] {
            e.grid_user = on;
            let back = library::parse_entry_line(&library::entry_line(&e)).unwrap();
            assert_eq!(back.grid_user, on);
            assert_eq!(back.bpm_locked, e.bpm_locked);
        }
    }

    /// HV-112, rule 4: the user's own list is never reordered or trimmed by stem jobs.
    #[test]
    fn prep_never_reorders_or_removes_the_users_items() {
        let user = vec![(5, Some(0)), (3, Some(1)), (8, Some(2))];
        for jobs in [vec![], vec![3], vec![1, 8, 2], vec![8, 5, 3]] {
            let rows = prep_rows(&user, &jobs);
            assert_eq!(rows[..user.len()], user[..], "jobs {jobs:?}");
            assert!(rows[user.len()..].iter().all(|r| r.1.is_none()), "added rows have no place in the list");
        }
    }

    #[test]
    fn browser_fonts_list_only_installed_files() {
        let d = std::env::temp_dir().join(format!("harvesta_fonts_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        assert!(available_fonts(&d).is_empty());
        assert!(font_file(&d, "Arial").is_none());
        std::fs::write(d.join("arial.ttf"), b"x").unwrap();
        assert_eq!(available_fonts(&d), vec!["Arial"]);
        assert!(font_file(&d, "Arial").is_some());
        assert!(font_file(&d, "Not A Font").is_none());
        let _ = std::fs::remove_dir_all(&d);
    }
}

#[cfg(test)]
mod import_cost_tests {
    use super::*;

    #[test]
    fn a_large_import_with_analysis_on_asks_first_and_nothing_else_does() {
        assert_eq!(after_import(false, 5000), AfterImport::Nothing, "off: never");
        assert_eq!(after_import(true, 0), AfterImport::Nothing);
        assert_eq!(after_import(true, 1), AfterImport::Analyse);
        assert_eq!(after_import(true, LARGE_IMPORT - 1), AfterImport::Analyse);
        assert_eq!(after_import(true, LARGE_IMPORT), AfterImport::Ask);
        assert_eq!(after_import(true, 5000), AfterImport::Ask);
    }

    #[test]
    fn the_cost_says_time_threads_and_disk() {
        let c = analysis_cost(312, 2);
        assert_eq!((c.secs, c.threads), (468.0, 2));
        assert!((c.disk_mb - 405.6).abs() < 0.01);
        let w = analysis_cost_words(312, 2);
        assert!(w.contains("312 songs") && w.contains("8 minutes") && w.contains("2 threads") && w.contains("406 MB"), "{w}");
        let w = analysis_cost_words(20, 1);
        assert!(w.contains("60 seconds") && w.contains("1 thread ") && w.contains("26 MB"), "{w}");
        assert!(analysis_cost_words(5000, 4).contains("GB"));
    }
}
