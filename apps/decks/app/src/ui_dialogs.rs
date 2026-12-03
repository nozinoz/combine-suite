//! Browser dialogs: name entry, Smartlist editor, Edit (track metadata), Analyze, Delete from
//! Collection, Consistency Check Report, Search in Playlists report, Export and Save as Webpage,
//! confirmations, and the file choosers they need (run after the frame, so the music keeps
//! playing while a chooser is open).

use std::path::PathBuf;

use eframe::egui::{self, Align2, Color32, CornerRadius, Rect, RichText, Ui, pos2, vec2};

use crate::app::{App, View};
use crate::collection::{self as coll, NodeKind, Report, Rule, SFIELDS, SKind, SOp, Smartlist};
use crate::engine::Engine;
use crate::library::{self, AnalyzeOpts, COLORS, Col, Entry};
use crate::ui_prefs2::{self as prefs2, CATS, Cat, CatSet};
use crate::widgets::*;

/// What a name dialog does with the name.
pub enum NameAction {
    CreatePlaylist { parent: Option<u64>, tracks: Vec<usize> },
    CreateFolder { parent: Option<u64> },
    Rename(u64),
    ITunesImport(usize),
    SaveAsPlaylist(Vec<usize>),
}

pub struct NameDlg {
    title: String,
    text: String,
    action: NameAction,
    focus: bool,
}

/// Actions that ask first.
pub enum Confirm {
    DeleteNode(u64),
    ClearPlaylist(u64),
    /// HV-098: a right-click Generate Stems on songs over 20 minutes (indices), after the time was shown.
    MakeLongStems(Vec<usize>),
    /// HV-146: a list request (a selection, a playlist), after it said how many songs and how much space.
    MakeStems(Vec<usize>),
    /// HV-146: switching on "Make stems for the whole library", after the size and time warning.
    StemsLibrary,
    /// HV-173: making the compact stems again as 16-bit FLAC, after the time and disk cost was shown.
    UpgradeStems,
    /// HV-119: going back to a version older than 1.0.1, after the warning that its updater offers the update again.
    GoBackVersion,
}

pub struct ConfirmDlg {
    text: String,
    action: Confirm,
}

/// File and folder choosers, opened after the frame.
pub enum FileReq {
    ImportPlaylist(Option<u64>),
    ImportCollection,
    ImportCover(Vec<usize>),
    Relocate(Vec<usize>),
    ExportDest,
    WebDest,
    AddMusicFolder,
    ChangeMusicFolder(usize),
    ITunesXml,
}

pub struct SmartDlg {
    id: Option<u64>,
    parent: Option<u64>,
    name: String,
    list: Smartlist,
}

/// A field of the Edit dialog.
#[derive(Clone, Copy, PartialEq)]
pub enum EF {
    Col(Col),
    Lyrics,
    Bpm,
    Lock,
    Rating,
    Color,
}

const EFIELDS: [EF; 19] = [
    EF::Col(Col::Title),
    EF::Col(Col::Artist),
    EF::Col(Col::Remixer),
    EF::Col(Col::Producer),
    EF::Col(Col::Release),
    EF::Col(Col::Mix),
    EF::Col(Col::Label),
    EF::Col(Col::CatalogNo),
    EF::Col(Col::Genre),
    EF::Col(Col::KeyText),
    EF::Col(Col::Comment),
    EF::Col(Col::Comment2),
    EF::Col(Col::TrackNo),
    EF::Col(Col::ReleaseDate),
    EF::Lyrics,
    EF::Bpm,
    EF::Lock,
    EF::Rating,
    EF::Color,
];

impl EF {
    fn name(self) -> &'static str {
        match self {
            EF::Col(c) => c.name(),
            EF::Lyrics => "Lyrics",
            EF::Bpm => "BPM",
            EF::Lock => "BPM Lock",
            EF::Rating => "Rating",
            EF::Color => "Color",
        }
    }
}

fn ef_get(e: &Entry, f: EF) -> String {
    match f {
        EF::Col(Col::Comment) => e.comment.clone(),
        EF::Col(c) => library::cell_text(e, c),
        EF::Lyrics => e.lyrics.clone(),
        EF::Bpm => e.bpm.map(|b| format!("{b:.2}")).unwrap_or_default(),
        EF::Lock => if e.bpm_locked { "1" } else { "0" }.into(),
        EF::Rating => e.rating.to_string(),
        EF::Color => e.color.to_string(),
    }
}

fn ef_set(e: &mut Entry, f: EF, v: &str) {
    match f {
        EF::Col(c) => library::set_cell(e, c, v),
        EF::Lyrics => e.lyrics = v.to_string(),
        EF::Bpm => {
            if v.trim().is_empty() {
                e.bpm = None;
            } else if let Ok(b) = v.trim().parse::<f64>() {
                if b > 0.0 {
                    e.bpm = Some(b);
                }
            }
        }
        EF::Lock => e.bpm_locked = v == "1",
        EF::Rating => e.rating = v.parse::<u8>().unwrap_or(0).min(5),
        EF::Color => e.color = v.parse::<u8>().unwrap_or(0).min(COLORS.len() as u8),
    }
}

pub struct EditDlg {
    idxs: Vec<usize>,
    /// None: all selected tracks at once; Some(k): track k (Previous / Next).
    cur: Option<usize>,
    /// Value and tick box per field.
    vals: Vec<(EF, String, bool)>,
    /// Values when the dialog opened (Restore).
    snapshot: Vec<(usize, Vec<String>)>,
    applied: bool,
}

pub struct AnalyzeDlg {
    idxs: Vec<usize>,
    special: bool,
    opts: AnalyzeOpts,
    /// 0 = as on the Analyze Options page, 1.. = BPM_PRESETS, last = the custom Min / Max.
    range: usize,
    parallel: bool,
}

/// HV-177: songs to analyse, the options, and how many of them have a grid edited by hand.
pub struct GridAskDlg {
    idxs: Vec<usize>,
    opts: AnalyzeOpts,
    n: usize,
}

/// The Traktor import offer: what was found and what is ticked.
pub struct TraktorDlg {
    setup: coll::TraktorSetup,
    collection: bool,
    x1: bool,
}

pub struct DeleteDlg {
    idxs: Vec<usize>,
    clear: bool,
}

/// Preferences > Import / Export: the filter dialog that follows the file choice (manual 6506-6537).
pub struct IoDlg {
    export: bool,
    /// The file written (Export) or read (Import).
    path: PathBuf,
    /// What is ticked, and what the import file holds (Export: what Harvesta has).
    cats: CatSet,
    present: CatSet,
    /// Import: the file's contents.
    files: Vec<(String, String)>,
}

pub struct ExportDlg {
    title: String,
    idxs: Vec<usize>,
    dest: String,
    /// 0 = M3U, 1 = NML, 2 = rekordbox XML (HV-091).
    fmt: usize,
    copy: bool,
}

pub struct WebDlg {
    title: String,
    idxs: Vec<usize>,
    dest: String,
    cols: Vec<(Col, bool)>,
}

/// Controller Manager > Add... > Import... of a Traktor .tsi (HV-062): the filter dialog that
/// lists Traktor's categories, then the report of what did not come in.
pub struct TsiDlg {
    imp: crate::midi::TsiMidi,
    /// Category, assignments in it, ticked.
    cats: Vec<(String, usize, bool)>,
    report: Option<Vec<String>>,
}

/// The open dialogs.
#[derive(Default)]
pub struct Dialogs {
    /// The Traktor .tsi import of Generic MIDI mappings.
    pub tsi: Option<TsiDlg>,
    /// Show the Consistency Check Report once the file check has finished.
    pub consistency_pending: bool,
    /// Report and the selected tab (0 Overview, 1 Missing Tracks, 2 Tracks To Analyze).
    pub consistency: Option<(Report, usize)>,
    /// Search in Playlists: (track, playlists containing it).
    pub report: Option<Vec<(String, Vec<String>)>>,
    pub name: Option<NameDlg>,
    pub smart: Option<SmartDlg>,
    pub edit: Option<EditDlg>,
    pub analyze: Option<AnalyzeDlg>,
    /// HV-177: the question before an explicit Analyze replaces grids edited by hand.
    pub grid_ask: Option<GridAskDlg>,
    pub delete: Option<DeleteDlg>,
    pub export: Option<ExportDlg>,
    pub webpage: Option<WebDlg>,
    pub confirm: Option<ConfirmDlg>,
    /// The offer to bring in the user's Traktor set-up (HV-061).
    pub traktor: Option<TraktorDlg>,
    /// The Import / Export filter dialog of Preferences.
    pub io: Option<IoDlg>,
    pub file_req: Option<FileReq>,
}

impl Dialogs {
    /// Entries were removed: dialogs holding entry numbers are closed.
    pub fn drop_track_dialogs(&mut self) {
        self.edit = None;
        self.analyze = None;
        self.grid_ask = None;
        self.delete = None;
        self.export = None;
        self.webpage = None;
        self.consistency = None;
        if matches!(self.name, Some(NameDlg { action: NameAction::CreatePlaylist { .. } | NameAction::SaveAsPlaylist(_), .. })) {
            self.name = None;
        }
        if matches!(self.file_req, Some(FileReq::ImportCover(_) | FileReq::Relocate(_))) {
            self.file_req = None;
        }
    }
}

fn dlg(title: &str) -> egui::Window<'static> {
    egui::Window::new(title.to_string()).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, [0.0, -40.0])
}

fn track_name(e: &Entry) -> String {
    if e.artist.is_empty() { e.title.clone() } else { format!("{} - {}", e.artist, e.title) }
}

fn default_dest() -> String {
    library::default_music_folder()
        .or_else(|| std::env::var_os("USERPROFILE").map(PathBuf::from))
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default()
}

impl App {
    // ------------------------------------------------------------ opening

    pub fn open_name(&mut self, title: &str, text: &str, action: NameAction) {
        self.lib.dlg.name = Some(NameDlg { title: title.to_string(), text: text.to_string(), action, focus: true });
    }

    pub fn ask(&mut self, text: &str, action: Confirm) {
        self.lib.dlg.confirm = Some(ConfirmDlg { text: text.to_string(), action });
    }

    pub fn open_smart(&mut self, id: Option<u64>, parent: Option<u64>) {
        let (name, list) = match id.and_then(|i| self.lib.tree.find(i)) {
            Some(n) => match &n.kind {
                NodeKind::Smart(s) => (n.name.clone(), s.clone()),
                _ => return,
            },
            None => (self.lib.tree.unique_name("New Smartlist"), Smartlist::default()),
        };
        self.lib.dlg.smart = Some(SmartDlg { id, parent, name, list });
    }

    pub fn open_edit(&mut self, idxs: Vec<usize>) {
        if idxs.is_empty() {
            return;
        }
        let snapshot = idxs.iter().map(|&i| (i, EFIELDS.iter().map(|f| ef_get(&self.entries[i], *f)).collect())).collect();
        let mut d = EditDlg { idxs, cur: None, vals: Vec::new(), snapshot, applied: false };
        self.edit_load(&mut d);
        self.lib.dlg.edit = Some(d);
    }

    pub fn open_analyze(&mut self, idxs: Vec<usize>) {
        if idxs.is_empty() {
            self.message = "There are no tracks to analyse here.".into();
            return;
        }
        self.lib.dlg.analyze = Some(AnalyzeDlg { idxs, special: false, opts: AnalyzeOpts::all(), range: 0, parallel: false });
    }

    pub fn open_delete(&mut self, idxs: Vec<usize>, clear: bool) {
        if idxs.is_empty() {
            return;
        }
        self.lib.dlg.delete = Some(DeleteDlg { idxs, clear });
    }

    pub fn open_export(&mut self, title: &str, idxs: Vec<usize>) {
        self.lib.dlg.export = Some(ExportDlg { title: title.to_string(), idxs, dest: default_dest(), fmt: 0, copy: true });
    }

    pub fn open_webpage(&mut self, title: &str, idxs: Vec<usize>) {
        let shown = self.lib.prefs.columns.clone();
        let cols = library::ALL_COLS
            .iter()
            .copied()
            .filter(|c| !matches!(c, Col::Status | Col::Lock | Col::DeckLetter | Col::Cover | Col::Preview) && !c.history_only())
            .map(|c| (c, c == Col::Index || shown.contains(&c)))
            .collect();
        self.lib.dlg.webpage = Some(WebDlg { title: title.to_string(), idxs, dest: default_dest(), cols });
    }

    // ------------------------------------------------------------ drawing

    pub fn library_windows(&mut self, ctx: &egui::Context, eng: &mut Engine) {
        self.name_window(ctx);
        self.confirm_window(ctx, eng);
        self.drop_window(ctx);
        self.smart_window(ctx);
        self.edit_window(ctx);
        self.analyze_window(ctx);
        self.grid_ask_window(ctx);
        self.crash_window(ctx);
        self.rec_refusal_window(ctx);
        self.stem_offer_window(ctx, eng);
        self.delete_window(ctx, eng);
        self.export_window(ctx);
        self.webpage_window(ctx);
        self.consistency_window(ctx, eng);
        self.report_window(ctx);
        self.traktor_window(ctx);
        self.io_window(ctx, eng);
        self.tsi_window(ctx);
    }

    // ------------------------------------------------------------ Controller Manager > Import (.tsi)

    /// Asks for a Traktor Settings.tsi and offers the categories of its Generic MIDI mappings.
    pub fn tsi_midi_start(&mut self) {
        let mut d = rfd::FileDialog::new().set_title("Import Generic MIDI mappings from a Traktor .tsi").add_filter("Traktor settings", &["tsi"]);
        if let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
            let ni = PathBuf::from(home).join("Documents").join("Native Instruments");
            if ni.is_dir() {
                d = d.set_directory(ni);
            }
        }
        let Some(p) = d.pick_file() else { return };
        let text = match std::fs::read_to_string(&p) {
            Ok(t) => t,
            Err(e) => {
                self.message = format!("Could not read {}: {e}", p.to_string_lossy());
                return;
            }
        };
        let imp = crate::midi::import_tsi_midi(&text);
        let cats: Vec<(String, usize, bool)> = imp.sections().into_iter().map(|(s, n)| (s, n, true)).collect();
        // nothing to choose: the report says why
        let report = cats.is_empty().then(|| imp.notes.clone());
        self.lib.dlg.tsi = Some(TsiDlg { imp, cats, report });
    }

    pub fn tsi_window(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.lib.dlg.tsi.take() else { return };
        let (mut ok, mut keep) = (false, true);
        if let Some(report) = &d.report {
            dlg("Import Report").show(ctx, |ui| {
                ui.set_width(520.0);
                egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                    for l in report {
                        ui.label(l);
                    }
                });
                ui.add_space(6.0);
                if ui.button("  Close  ").clicked() {
                    keep = false;
                }
            });
        } else {
            dlg("Import Filter").show(ctx, |ui| {
                ui.set_width(320.0);
                ui.label(RichText::new("Select the categories to import").strong());
                ui.add_space(4.0);
                for (name, n, on) in d.cats.iter_mut() {
                    ui.checkbox(on, format!("{name} ({n})"));
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.add_enabled(d.cats.iter().any(|c| c.2), egui::Button::new("    OK    ")).clicked() {
                        ok = true;
                    }
                    if ui.button("  Cancel  ").clicked() {
                        keep = false;
                    }
                });
            });
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                keep = false;
            }
        }
        if ok {
            let on: Vec<&str> = d.cats.iter().filter(|c| c.2).map(|c| c.0.as_str()).collect();
            let (maps, report) = d.imp.build(&|s| on.contains(&s));
            let n: usize = maps.iter().map(|m| m.rows.len()).sum();
            if !maps.is_empty() {
                // an import always adds new devices; loaded ones stay
                self.kb.maps.extend(maps);
                self.kb.sel = self.kb.maps.len() - 1;
                self.kb.row = None;
                self.kb.save();
            }
            self.message = format!("Imported {n} Generic MIDI assignment(s) from Traktor.");
            d.report = Some(report);
            self.lib.dlg.tsi = Some(d);
        } else if keep {
            self.lib.dlg.tsi = Some(d);
        }
    }

    // ------------------------------------------------------------ Preferences > Import / Export

    /// Is the folder one the app may write into: outside the Music folder, the folders holding
    /// collection tracks and the chosen music folders (HV-050)?
    fn write_folder_ok(&self, dir: &std::path::Path) -> Result<(), String> {
        library::check_outside_music(dir, &self.entries).and_then(|_| library::check_outside(dir, &self.lib.prefs.music_folders))
    }

    /// Export: the file to write is chosen first, then the categories.
    pub fn settings_export_start(&mut self) {
        let Some(dest) = rfd::FileDialog::new().set_title("Export Preferences").set_file_name("Harvesta settings.txt").save_file() else { return };
        if let Some(dir) = dest.parent() {
            if let Err(m) = self.write_folder_ok(dir) {
                self.message = m;
                return;
            }
        }
        let have = CATS.map(|c| c.exists());
        self.lib.dlg.io = Some(IoDlg { export: true, path: dest, cats: have, present: have, files: Vec::new() });
    }

    /// Import: the file is read first, then the categories it holds are offered.
    pub fn settings_import_start(&mut self) {
        let Some(src) = rfd::FileDialog::new().set_title("Import Preferences").add_filter("Settings", &["txt"]).pick_file() else { return };
        let files = match std::fs::read_to_string(&src) {
            Ok(t) => prefs2::parse_bundle(&t),
            Err(e) => {
                self.message = format!("Could not read the preferences file: {e}");
                return;
            }
        };
        let present = prefs2::bundle_cats(&files);
        if !present.iter().any(|&b| b) {
            self.message = "That file holds no preferences.".into();
            return;
        }
        self.lib.dlg.io = Some(IoDlg { export: false, path: src, cats: present, present, files });
    }

    pub fn io_window(&mut self, ctx: &egui::Context, eng: &mut Engine) {
        let Some(mut d) = self.lib.dlg.io.take() else { return };
        let (mut ok, mut keep) = (false, true);
        dlg(if d.export { "Export Filter" } else { "Import Filter" }).show(ctx, |ui| {
            ui.set_width(300.0);
            ui.label(RichText::new(if d.export { "Select the settings to export" } else { "Select the settings to import" }).strong());
            ui.add_space(4.0);
            for (i, c) in CATS.iter().enumerate() {
                let on = d.present[i];
                let r = ui.add_enabled(on, egui::Checkbox::new(&mut d.cats[i], c.label())).on_hover_text(c.hint());
                if !on && !d.export {
                    r.on_disabled_hover_text("The file holds none of these");
                } else if !on {
                    r.on_disabled_hover_text(c.hint());
                }
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.add_enabled(d.cats.iter().zip(d.present.iter()).any(|(&a, &b)| a && b), egui::Button::new("    OK    ")).clicked() {
                    ok = true;
                }
                if ui.button("  Cancel  ").clicked() {
                    keep = false;
                }
            });
        });
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            keep = false;
        }
        if ok {
            let mut sel = d.cats;
            for (s, p) in sel.iter_mut().zip(d.present.iter()) {
                *s &= *p;
            }
            if d.export {
                self.settings_export_write(&d.path, &sel, eng);
            } else {
                self.settings_import_apply(&d.files, &sel, eng);
            }
        } else if keep {
            self.lib.dlg.io = Some(d);
        }
    }

    /// The data-folder files that take part, with their present text.
    pub(crate) fn io_files(&self) -> Vec<(String, String)> {
        let dir = library::data_dir();
        let mut names = vec![prefs2::SETTINGS_FILE.to_string(), prefs2::BROWSER_FILE.to_string(), prefs2::KEYBOARD_FILE.to_string(), "x1.txt".to_string()];
        if let Ok(rd) = std::fs::read_dir(&dir) {
            let mut maps: Vec<String> = rd.flatten().filter_map(|e| e.file_name().to_str().map(String::from)).filter(|n| n.starts_with("x1-mapping-") && prefs2::io_file_ok(n)).collect();
            maps.sort();
            names.extend(maps);
        }
        names.into_iter().filter_map(|n| std::fs::read_to_string(dir.join(&n)).ok().map(|t| (n, t))).collect()
    }

    fn settings_export_write(&mut self, dest: &std::path::Path, sel: &CatSet, eng: &Engine) {
        // the file the person chose may have been made inside a music folder since the start
        if let Some(dir) = dest.parent() {
            if let Err(m) = self.write_folder_ok(dir) {
                self.message = m;
                return;
            }
        }
        // the settings file is brought up to date first
        self.save_settings(eng);
        let text = prefs2::export_bundle(&self.io_files(), sel);
        self.message = match std::fs::write(dest, text) {
            Ok(()) => format!("Preferences exported to {}", dest.to_string_lossy()),
            Err(e) => format!("Could not export preferences: {e}"),
        };
    }

    pub(crate) fn settings_import_apply(&mut self, files: &[(String, String)], sel: &CatSet, eng: &mut Engine) {
        let dir = library::data_dir();
        let current = |n: &str| std::fs::read_to_string(dir.join(n)).ok();
        // a folder the app writes into is taken from the file only when it is outside the music folders
        let path_ok = |p: &str| self.write_folder_ok(std::path::Path::new(p)).is_ok();
        let plan = prefs2::import_plan(files, sel, &current, &path_ok);
        let mut written = Vec::new();
        for (name, text) in &plan {
            let keep_backup = name == prefs2::SETTINGS_FILE;
            match crate::safe_write::write_atomic(&dir.join(name), text.as_bytes(), keep_backup) {
                Ok(()) => written.push(name.clone()),
                Err(e) => {
                    self.message = format!("Could not import {name}: {e}");
                    return;
                }
            }
        }
        let has = |n: &str| written.iter().any(|w| w == n);
        if has(prefs2::SETTINGS_FILE) {
            // the sound is restarted only when the sound card's settings came in
            let restart = self.restart_audio;
            self.apply_settings(crate::app::Settings::load(), eng);
            if !sel[Cat::Audio.idx()] {
                self.restart_audio = restart;
            }
        }
        if has(prefs2::BROWSER_FILE) {
            if let Some(p) = coll::BrowserPrefs::load() {
                self.lib.saved_prefs = p.clone();
                self.lib.prefs = p;
            }
        }
        if has(prefs2::KEYBOARD_FILE) {
            self.kb = crate::ui_controller::KbState::load();
        }
        let controllers = written.iter().any(|w| w.starts_with("x1"));
        self.message = match (written.is_empty(), controllers) {
            (true, _) => "Nothing to import: the file holds none of the ticked settings.".into(),
            (false, true) => "Preferences imported. Controller mappings are used from the next start.".into(),
            (false, false) => "Preferences imported.".into(),
        };
    }

    // ------------------------------------------------------------ the Traktor set-up (HV-061)

    /// File > Import from Traktor: look in Documents\Native Instruments for the newest Traktor
    /// folder and offer what is in it. `quiet`: say nothing when there is none (first start).
    pub fn open_traktor_offer(&mut self, quiet: bool) {
        let ni = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(|h| PathBuf::from(h).join("Documents").join("Native Instruments"));
        match ni.and_then(|d| coll::find_traktor_setup(&d)) {
            Some(setup) => {
                let (collection, x1) = (setup.collection.is_some(), setup.x1);
                self.lib.dlg.traktor = Some(TraktorDlg { setup, collection, x1 });
            }
            None if !quiet => self.message = "No Traktor folder with a collection or settings was found in Documents\\Native Instruments.".into(),
            None => {}
        }
    }

    /// First start of a new install: offer the import once (declining leaves the File menu entry).
    pub fn offer_traktor_on_first_start(&mut self) {
        if !library::data_file("traktor_offer_done").exists() {
            self.open_traktor_offer(true);
        }
    }

    fn traktor_window(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.lib.dlg.traktor.take() else { return };
        let (mut ok, mut no) = (false, false);
        dlg("Bring in your Traktor set-up").show(ctx, |ui| {
            ui.set_width(430.0);
            ui.label(format!("Harvesta found your Traktor set-up in {}. Nothing there is changed; Harvesta only reads it.", d.setup.folder.to_string_lossy()));
            ui.add_space(6.0);
            let lines = d.setup.lines();
            if d.setup.collection.is_some() {
                ui.checkbox(&mut d.collection, &lines[0]);
            }
            if d.setup.x1 {
                ui.checkbox(&mut d.x1, lines.last().cloned().unwrap_or_default());
            }
            ui.label(RichText::new("Your music files are not touched or copied. Tracks that are not where Traktor had them show as missing; Relocate finds them.").small().color(TEXT_DIM));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.add_enabled(d.collection || d.x1, egui::Button::new("  Bring it in  ")).clicked() {
                    ok = true;
                }
                if ui.button("  Not now  ").clicked() {
                    no = true;
                }
            });
        });
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            no = true;
        }
        if !ok && !no {
            self.lib.dlg.traktor = Some(d);
            return;
        }
        library::write_data("traktor_offer_done", "asked\n");
        if no {
            return;
        }
        let mut done = Vec::new();
        if d.collection {
            if let Some(p) = d.setup.collection.clone() {
                self.import_nml_collection(&p);
                done.push(self.message.clone());
            }
        }
        if d.x1 {
            if let Some(text) = d.setup.tsi.as_ref().and_then(|p| std::fs::read_to_string(p).ok()) {
                let imp = crate::x1::import_tsi(&text);
                if let Some(m) = crate::ui_controller::with_x1(|st| st.apply_import(imp)) {
                    done.push(m);
                }
            }
        }
        self.message = done.join(" ");
    }

    fn expand_parent(&mut self, parent: Option<u64>) {
        self.lib.expanded.insert("playlists".into());
        if let Some(p) = parent {
            self.lib.expanded.insert(format!("node:{p}"));
        }
    }

    fn name_window(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.lib.dlg.name.take() else { return };
        let (mut ok, mut keep) = (false, true);
        dlg(&d.title).show(ctx, |ui| {
            ui.label("Name");
            let r = ui.add(egui::TextEdit::singleline(&mut d.text).desired_width(280.0));
            if d.focus {
                r.request_focus();
                d.focus = false;
            }
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                ok = true;
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("    OK    ").clicked() {
                    ok = true;
                }
                if ui.button("  Cancel  ").clicked() {
                    keep = false;
                }
            });
        });
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            keep = false;
        }
        if !ok {
            if keep {
                self.lib.dlg.name = Some(d);
            }
            return;
        }
        let name = if d.text.trim().is_empty() { "New Playlist".to_string() } else { d.text.trim().to_string() };
        match d.action {
            NameAction::CreatePlaylist { parent, tracks } => {
                let id = self.create_playlist(parent, &name, &tracks);
                self.expand_parent(parent);
                if tracks.is_empty() {
                    self.set_view(View::Node(id));
                }
                self.message = format!("Playlist \"{name}\" created with {} tracks.", tracks.len());
            }
            NameAction::CreateFolder { parent } => {
                self.lib.tree.add(parent, &name, NodeKind::Folder(Vec::new()));
                self.expand_parent(parent);
                self.mark_dirty();
            }
            NameAction::Rename(id) => {
                if let Some(n) = self.lib.tree.find_mut(id) {
                    n.name = name;
                }
                self.mark_dirty();
            }
            NameAction::ITunesImport(i) => {
                let t = self.view_tracks(&View::ITunesList(i));
                self.create_playlist(None, &name, &t);
                self.expand_parent(None);
                self.message = format!("Imported {} iTunes tracks to the playlist \"{name}\".", t.len());
            }
            NameAction::SaveAsPlaylist(t) => {
                self.create_playlist(None, &name, &t);
                self.expand_parent(None);
                self.message = format!("Saved {} tracks as the playlist \"{name}\".", t.len());
            }
        }
    }

    /// HV-087: a song dropped from Explorer is in the collection already (the same file, or the
    /// same name and length elsewhere): use that one, or add this one too. Cancel (or Esc)
    /// copies nothing and changes nothing for that song.
    fn drop_window(&mut self, ctx: &egui::Context) {
        use crate::dropin::Choice;
        let Some(b) = self.lib.drops.front() else { return };
        let Some(k) = b.asking() else { return };
        let Choice::Ask(r) = b.items[k].choice.clone() else { return };
        let name = b.items[k].src.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let same_file = self.index_of_ref(&r).and_then(|i| self.entries[i].path.clone()).is_some_and(|p| p.to_string_lossy().eq_ignore_ascii_case(&b.items[k].src.to_string_lossy()));
        let have = match self.index_of_ref(&r).map(|i| &self.entries[i]) {
            Some(e) if same_file => format!("\"{name}\" is in the Track Collection already ({}).", track_name(e)),
            Some(e) => {
                let folder = e.path.as_ref().and_then(|p| p.parent()).and_then(|p| p.file_name()).map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                format!("The Track Collection has this song already: \"{}\" in the folder \"{folder}\" ({}), the same name and length.", e.file_name(), track_name(e))
            }
            None => format!("\"{name}\" is in the Track Collection already."),
        };
        let mut pick = None;
        dlg("Song already in the collection").show(ctx, |ui| {
            ui.set_max_width(420.0);
            ui.add(egui::Label::new(RichText::new(&have).color(TEXT)).wrap());
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button(" Use the one in the collection ").on_hover_text("Nothing is copied; the collection's song is used").clicked() {
                    pick = Some(Choice::Use(r.clone()));
                }
                if ui.button(" Add this one too ").on_hover_text("A copy goes into the Harvesta Inbox (or the folder dropped on)").clicked() {
                    pick = Some(Choice::Copy);
                }
                if ui.button("  Cancel  ").on_hover_text("Nothing is copied and nothing changes").clicked() {
                    pick = Some(Choice::Skip);
                }
            });
        });
        if pick.is_none() && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            pick = Some(Choice::Skip);
        }
        if let Some(c) = pick {
            if let Some(b) = self.lib.drops.front_mut() {
                b.items[k].choice = c;
            }
            self.drop_next();
        }
    }

    fn confirm_window(&mut self, ctx: &egui::Context, eng: &mut Engine) {
        let Some(d) = self.lib.dlg.confirm.take() else { return };
        let (mut yes, mut keep) = (false, true);
        let danger = false;
        dlg("Please confirm").show(ctx, |ui| {
            ui.set_max_width(380.0);
            ui.add(egui::Label::new(RichText::new(&d.text).color(if danger { Color32::from_rgb(240, 170, 120) } else { TEXT })).wrap());
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let yes_label = if matches!(d.action, Confirm::MakeLongStems(_) | Confirm::MakeStems(_)) { " Make stems " } else if matches!(d.action, Confirm::StemsLibrary) { " Turn it on " } else if matches!(d.action, Confirm::UpgradeStems) { " Upgrade " } else if matches!(d.action, Confirm::GoBackVersion) { " Go back " } else if danger { " Yes, change the files " } else { "    Yes    " };
                if ui.button(yes_label).clicked() {
                    yes = true;
                }
                if ui.button("  Cancel  ").clicked() {
                    keep = false;
                }
            });
        });
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            keep = false;
        }
        if !yes {
            if keep {
                self.lib.dlg.confirm = Some(d);
            }
            return;
        }
        match d.action {
            Confirm::DeleteNode(id) => {
                let inside = matches!(self.view, View::Node(v) if self.lib.tree.is_within(v, id));
                self.lib.tree.remove(id);
                if inside {
                    self.set_view(View::Playlists);
                }
                self.mark_dirty();
            }
            Confirm::ClearPlaylist(id) => {
                if let Some(v) = self.lib.tree.items_mut(id) {
                    v.clear();
                }
                self.mark_dirty();
            }
            Confirm::MakeLongStems(idxs) => self.queue_stems_opts(&idxs, true, true),
            Confirm::MakeStems(idxs) => self.queue_stems_full(&idxs, true, false, true),
            Confirm::GoBackVersion => self.go_back_version(ctx),
            Confirm::UpgradeStems => {
                self.start_stems_upgrade();
            }
            Confirm::StemsLibrary => {
                self.prefs.stems_library = true;
                self.stems_lib_at = None;
                self.save_settings(eng);
            }
        }
    }

    fn smart_window(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.lib.dlg.smart.take() else { return };
        let (mut ok, mut keep) = (false, true);
        let title = if d.id.is_some() { "Edit Smartlist" } else { "Create Smartlist" };
        dlg(title).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("Name");
                ui.add(egui::TextEdit::singleline(&mut d.name).desired_width(300.0));
            });
            ui.horizontal(|ui| {
                ui.label("Match");
                ui.radio_value(&mut d.list.match_all, true, "all");
                ui.radio_value(&mut d.list.match_all, false, "any");
                ui.label("of these filters:");
            });
            ui.add_space(4.0);
            let mut remove = None;
            egui::Grid::new("smart_rules").num_columns(4).spacing([6.0, 4.0]).show(ui, |ui| {
                for (k, r) in d.list.rules.iter_mut().enumerate() {
                    egui::ComboBox::from_id_salt(("sf", k)).width(150.0).selected_text(r.field.name()).show_ui(ui, |ui| {
                        egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                            for f in SFIELDS {
                                if ui.selectable_label(r.field == f, f.name()).clicked() && r.field != f {
                                    r.field = f;
                                    let ops = coll::ops_for(f.kind());
                                    if !ops.contains(&r.op) {
                                        r.op = ops[0];
                                    }
                                    r.value.clear();
                                }
                            }
                        });
                    });
                    let ops = coll::ops_for(r.field.kind());
                    egui::ComboBox::from_id_salt(("so", k)).width(130.0).selected_text(r.op.name()).show_ui(ui, |ui| {
                        for &o in ops {
                            ui.selectable_value(&mut r.op, o, o.name());
                        }
                    });
                    if r.op.needs_value() {
                        match r.field.kind() {
                            SKind::Key => {
                                egui::ComboBox::from_id_salt(("sk", k)).width(150.0).selected_text(r.value.clone()).show_ui(ui, |ui| {
                                    for key in 0..24u8 {
                                        let t = crate::track::key_label(key);
                                        if ui.selectable_label(r.value == t, &t).clicked() {
                                            r.value = t;
                                        }
                                    }
                                });
                            }
                            SKind::Color => {
                                egui::ComboBox::from_id_salt(("sc", k)).width(150.0).selected_text(r.value.clone()).show_ui(ui, |ui| {
                                    for c in std::iter::once("None").chain(COLORS.iter().map(|c| c.0)) {
                                        if ui.selectable_label(r.value == c, c).clicked() {
                                            r.value = c.to_string();
                                        }
                                    }
                                });
                            }
                            kind => {
                                let hint = match (kind, r.op, r.field) {
                                    (_, SOp::InRange, coll::SField::Time) => "3:00-5:30",
                                    (_, SOp::InRange, _) => "120-128",
                                    (SKind::Date, SOp::InLastDays, _) => "days",
                                    (SKind::Date, _, _) => "2026-01-31",
                                    (_, _, coll::SField::Time) => "3:30",
                                    _ => "",
                                };
                                ui.add(egui::TextEdit::singleline(&mut r.value).desired_width(150.0).hint_text(hint));
                            }
                        }
                    } else {
                        ui.label("");
                    }
                    if ui.button(" x ").on_hover_text("Remove this filter").clicked() {
                        remove = Some(k);
                    }
                    ui.end_row();
                    if let Some(note) = r.field.note() {
                        ui.label("");
                        ui.label(RichText::new(note).small().color(TEXT_DIM));
                        ui.end_row();
                    }
                }
            });
            if let Some(k) = remove {
                d.list.rules.remove(k);
            }
            if ui.button("+ Add Filter").clicked() {
                d.list.rules.push(Rule { field: coll::SField::Genre, op: SOp::Contains, value: String::new() });
            }
            ui.add_space(4.0);
            let n = coll::smartlist_rows(&self.entries, &d.list).len();
            ui.label(RichText::new(format!("{n} tracks of the Track Collection match. The list updates by itself when tracks change.")).small().color(TEXT_DIM));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("    OK    ").clicked() {
                    ok = true;
                }
                if ui.button("  Cancel  ").clicked() {
                    keep = false;
                }
            });
        });
        if !ok {
            if keep {
                self.lib.dlg.smart = Some(d);
            }
            return;
        }
        let name = if d.name.trim().is_empty() { "New Smartlist".to_string() } else { d.name.trim().to_string() };
        let id = match d.id.filter(|&i| self.lib.tree.find(i).is_some()) {
            Some(id) => {
                if let Some(n) = self.lib.tree.find_mut(id) {
                    n.name = name;
                    n.kind = NodeKind::Smart(d.list);
                }
                id
            }
            None => {
                let id = self.lib.tree.add(d.parent, &name, NodeKind::Smart(d.list));
                self.expand_parent(d.parent);
                id
            }
        };
        self.mark_dirty();
        self.set_view(View::Node(id));
    }

    // ------------------------------------------------------------ Edit dialog

    fn edit_targets(d: &EditDlg) -> Vec<usize> {
        match d.cur {
            Some(k) => d.idxs.get(k).copied().into_iter().collect(),
            None => d.idxs.clone(),
        }
    }

    /// Fill the fields: shared values are ticked, differing ones are empty and unticked.
    fn edit_load(&self, d: &mut EditDlg) {
        let t = Self::edit_targets(d);
        d.vals = EFIELDS
            .iter()
            .map(|&f| {
                let vs: Vec<String> = t.iter().filter_map(|&i| self.entries.get(i)).map(|e| ef_get(e, f)).collect();
                let same = vs.windows(2).all(|w| w[0] == w[1]);
                (f, if same { vs.first().cloned().unwrap_or_default() } else { String::new() }, same)
            })
            .collect();
    }

    fn edit_apply(&mut self, d: &mut EditDlg) {
        let t = Self::edit_targets(d);
        let multi = t.len() > 1;
        let mut changed = Vec::new();
        for &i in &t {
            if i >= self.entries.len() {
                continue;
            }
            let mut any = false;
            for (f, v, chk) in &d.vals {
                // several tracks: ticked fields are written to all of them
                let apply = if multi { *chk } else { ef_get(&self.entries[i], *f) != *v };
                if apply && ef_get(&self.entries[i], *f) != *v {
                    ef_set(&mut self.entries[i], *f, v);
                    any = true;
                }
            }
            if any {
                self.ensure_in_collection(i);
                changed.push(i);
            }
        }
        if !changed.is_empty() {
            d.applied = true;
            self.mark_dirty();
            self.message = format!("Changes saved for {} tracks.", changed.len());
        }
        self.edit_load(d);
    }

    fn edit_restore(&mut self, d: &mut EditDlg) {
        if d.applied {
            let mut idxs = Vec::new();
            for (i, vals) in &d.snapshot {
                if let Some(e) = self.entries.get_mut(*i) {
                    for (f, v) in EFIELDS.iter().zip(vals) {
                        ef_set(e, *f, v);
                    }
                    idxs.push(*i);
                }
            }
            self.mark_dirty();
            d.applied = false;
        }
        self.edit_load(d);
    }

    /// Values stored in the collection for a field (the drop-down of each field).
    fn stored_values(&self, f: EF) -> Vec<String> {
        let mut seen = std::collections::HashSet::new();
        let mut v: Vec<String> = self
            .entries
            .iter()
            .filter(|e| e.in_collection)
            .map(|e| ef_get(e, f))
            .filter(|s| !s.trim().is_empty() && seen.insert(s.to_lowercase()))
            .take(400)
            .collect();
        v.sort_by_key(|s| s.to_lowercase());
        v
    }

    fn edit_window(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.lib.dlg.edit.take() else { return };
        let (mut keep, mut ok, mut apply, mut restore) = (true, false, false, false);
        let mut go: Option<isize> = None;
        let t = Self::edit_targets(&d);
        let multi = t.len() > 1;
        let n = d.idxs.len();
        let cover_tex = t.first().and_then(|&i| self.cover_texture(i, 128));
        let mut cover_req: Option<bool> = None;
        dlg("Edit").show(ctx, |ui| {
            ui.set_width(470.0);
            ui.horizontal(|ui| {
                let (cr, _) = ui.allocate_exact_size(vec2(72.0, 72.0), egui::Sense::hover());
                match &cover_tex {
                    Some(tex) => {
                        ui.painter().image(tex.id(), cr, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                    }
                    None => {
                        ui.painter().rect_filled(cr, CornerRadius::from(2.0), grey(24));
                        ui.painter().text(cr.center(), Align2::CENTER_CENTER, "No Cover", font(10.0), TEXT_DIM);
                    }
                }
                ui.vertical(|ui| {
                    let head = match d.cur {
                        Some(k) => format!("Track {} of {n}", k + 1),
                        None if n > 1 => format!("{n} tracks: ticked fields are saved to all of them"),
                        None => "1 track".to_string(),
                    };
                    ui.label(RichText::new(head).strong());
                    if let Some(e) = t.first().and_then(|&i| self.entries.get(i)).filter(|_| !multi) {
                        let path = e.path.as_ref().map(|p| p.to_string_lossy().to_string()).unwrap_or_else(|| "built-in demo".into());
                        ui.add(egui::Label::new(RichText::new(path).small().color(TEXT_DIM)).wrap());
                    }
                    ui.horizontal(|ui| {
                        if ui.button("Import Cover…").clicked() {
                            cover_req = Some(true);
                        }
                        if ui.button("Delete Cover").clicked() {
                            cover_req = Some(false);
                        }
                    });
                });
            });
            ui.separator();
            egui::ScrollArea::vertical().max_height(430.0).show(ui, |ui| {
                egui::Grid::new("edit_fields").num_columns(3).spacing([6.0, 3.0]).show(ui, |ui| {
                    for k in 0..d.vals.len() {
                        let f = d.vals[k].0;
                        ui.label(RichText::new(f.name()).color(grey(186)));
                        if multi {
                            ui.checkbox(&mut d.vals[k].2, "").on_hover_text("Ticked: this value is saved to every selected track");
                        } else {
                            ui.label("");
                        }
                        let mut edited = false;
                        ui.horizontal(|ui| {
                            let v = &mut d.vals[k].1;
                            match f {
                                EF::Lock => {
                                    let mut on = v == "1";
                                    if ui.checkbox(&mut on, "").changed() {
                                        *v = if on { "1" } else { "0" }.into();
                                        edited = true;
                                    }
                                }
                                EF::Rating => {
                                    let cur: u8 = v.parse().unwrap_or(0);
                                    egui::ComboBox::from_id_salt("ed_rating").width(120.0).selected_text(if v.is_empty() { "-".to_string() } else { format!("{cur} of 5") }).show_ui(ui, |ui| {
                                        for s in 0..=5u8 {
                                            if ui.selectable_label(cur == s && !v.is_empty(), format!("{s} of 5")).clicked() {
                                                *v = s.to_string();
                                                edited = true;
                                            }
                                        }
                                    });
                                }
                                EF::Color => {
                                    let cur: u8 = v.parse().unwrap_or(0);
                                    let shown = if v.is_empty() { "-" } else if cur == 0 { "None" } else { library::color_name(cur) };
                                    egui::ComboBox::from_id_salt("ed_color").width(120.0).selected_text(shown).show_ui(ui, |ui| {
                                        for c in 0..=COLORS.len() as u8 {
                                            let name = if c == 0 { "None" } else { library::color_name(c) };
                                            if ui.selectable_label(cur == c && !v.is_empty(), name).clicked() {
                                                *v = c.to_string();
                                                edited = true;
                                            }
                                        }
                                    });
                                }
                                EF::Lyrics => {
                                    edited |= ui.add(egui::TextEdit::multiline(v).desired_rows(2).desired_width(330.0)).changed();
                                }
                                EF::Bpm => {
                                    edited |= ui.add(egui::TextEdit::singleline(v).desired_width(80.0)).changed();
                                }
                                EF::Col(_) => {
                                    edited |= ui.add(egui::TextEdit::singleline(v).desired_width(300.0)).changed();
                                    // a tag stored before in the collection
                                    ui.menu_button("v", |ui| {
                                        egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                                            for s in self.stored_values(f) {
                                                if ui.button(&s).clicked() {
                                                    *v = s;
                                                    edited = true;
                                                    ui.close();
                                                }
                                            }
                                        });
                                    });
                                }
                            }
                        });
                        if edited {
                            d.vals[k].2 = true;
                        }
                        ui.end_row();
                    }
                });
            });
            ui.separator();
            ui.horizontal(|ui| {
                if ui.add_enabled(n > 1, egui::Button::new("< Previous")).clicked() {
                    go = Some(-1);
                }
                if ui.add_enabled(n > 1, egui::Button::new("Next >")).clicked() {
                    go = Some(1);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(" Cancel ").clicked() {
                        keep = false;
                    }
                    if ui.button("   OK   ").clicked() {
                        ok = true;
                    }
                    if ui.button(" Apply ").clicked() {
                        apply = true;
                    }
                    if ui.button(" Restore ").on_hover_text("Undo the changes made in this dialog").clicked() {
                        restore = true;
                    }
                });
            });
        });
        if let Some(set) = cover_req {
            let targets = Self::edit_targets(&d);
            if set {
                self.lib.dlg.file_req = Some(FileReq::ImportCover(targets));
            } else {
                self.delete_cover(&targets);
            }
        }
        if restore {
            self.edit_restore(&mut d);
        }
        if apply || ok {
            self.edit_apply(&mut d);
        }
        if let Some(step) = go {
            // Previous / Next: edit the selected tracks one by one (changes so far are kept)
            self.edit_apply(&mut d);
            let k = match d.cur {
                None => if step > 0 { 0 } else { n - 1 },
                Some(k) => (k as isize + step).rem_euclid(n as isize) as usize,
            };
            d.cur = Some(k);
            self.edit_load(&mut d);
        }
        if keep && !ok {
            self.lib.dlg.edit = Some(d);
        }
    }

    // ------------------------------------------------------------ Analyze dialog

    /// HV-080: once at start, after a run that crashed or ended without closing.
    fn crash_window(&mut self, ctx: &egui::Context) {
        let Some(report) = self.crash_notice.clone() else { return };
        let mut keep = true;
        dlg("Harvesta closed unexpectedly").show(ctx, |ui| {
            ui.set_width(380.0);
            ui.label("Harvesta closed unexpectedly last time; a report was saved.");
            ui.label(RichText::new(report.display().to_string()).small().color(TEXT_DIM));
            ui.label(RichText::new("Nothing is sent anywhere. Bring the report back on a USB stick so the problem can be found.").small().color(TEXT_DIM));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("Open folder").clicked() {
                    crate::crash::open_folder();
                }
                if ui.button("Copy report to...").clicked() {
                    if let Some(dir) = rfd::FileDialog::new().set_title("Copy the crash report to").pick_folder() {
                        self.message = match crate::crash::copy_to(&report, &dir) {
                            Ok(p) => format!("Crash report copied to {}.", p.display()),
                            Err(e) => format!("The crash report could not be copied: {e}"),
                        };
                    }
                }
                if ui.button("OK").clicked() {
                    keep = false;
                }
            });
        });
        if !keep {
            self.crash_notice = None;
        }
    }

    /// rc.33: RECORD was pressed and recording did not start: the reason in a window (the status
    /// line alone went unnoticed in the rc.32 review).
    fn rec_refusal_window(&mut self, ctx: &egui::Context) {
        let Some(why) = self.rec_refusal.clone() else { return };
        let mut keep = true;
        dlg("Recording did not start").show(ctx, |ui| {
            ui.set_width(420.0);
            ui.label(why);
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("Choose a folder...").clicked() {
                    self.want_rec_dir = true;
                    keep = false;
                }
                if ui.button("OK").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    keep = false;
                }
            });
        });
        if !keep {
            self.rec_refusal = None;
        }
    }

    /// rc.33: a Stem Deck got a song without stems: Generate Stems, made while no deck plays (as
    /// the separation always is), or later.
    /// rc.33 freeze fix: `eng` is the engine the frame already holds. Locking `self.engine` here
    /// again waited for ever on the frame's own lock (the Carbon, 12 Nov 2026: Stem Deck D, a song
    /// without stems dropped on it, the window went white).
    pub fn stem_offer_window(&mut self, ctx: &egui::Context, eng: &Engine) {
        let Some((d, idx)) = self.stem_offer else { return };
        let playing = eng.decks.iter().any(|x| x.playing);
        let title = idx.and_then(|i| self.entries.get(i)).map(|e| e.title.clone()).unwrap_or_default();
        let mut keep = true;
        dlg("This song has no stems yet").show(ctx, |ui| {
            ui.set_width(420.0);
            ui.label(format!("Deck {} is a Stem Deck, and \"{title}\" has no stems yet.", crate::app::deck_name(d)));
            if !crate::stems::can_separate() {
                ui.label(RichText::new("The stems models are not in Harvesta's data folder: stems cannot be made here.").color(TEXT_DIM));
            } else {
                ui.label(RichText::new("Generate Stems makes them now, while the decks play; they load on the deck when they are ready.").color(TEXT_DIM));
            }
            let _ = playing;
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let can = crate::stems::can_separate() && idx.is_some();
                if ui.add_enabled(can, egui::Button::new("Generate Stems")).clicked() {
                    if let Some(i) = idx {
                        self.prepare_stems(&[i]);
                    }
                    keep = false;
                }
                if ui.button(if can { "Not now" } else { "OK" }).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    keep = false;
                }
            });
        });
        if !keep {
            self.stem_offer = None;
        }
    }

    fn analyze_window(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.lib.dlg.analyze.take() else { return };
        let (mut ok, mut keep) = (false, true);
        let presets = crate::track::BPM_PRESETS;
        let range_name = |r: usize| -> String {
            if r == 0 {
                "As set in Analyze Options".to_string()
            } else if r <= presets.len() {
                presets[r - 1].0.to_string()
            } else {
                let (lo, hi) = crate::track::bpm_custom();
                format!("Custom  {lo:.0}-{hi:.0}")
            }
        };
        dlg("Analyze").show(ctx, |ui| {
            ui.set_width(330.0);
            ui.label(format!("{} tracks", d.idxs.len()));
            ui.radio_value(&mut d.special, false, "All");
            ui.label(RichText::new("As set on the Analyze Options page. Locked tracks keep their BPM, beat grid, gain and key.").small().color(TEXT_DIM));
            ui.radio_value(&mut d.special, true, "Special");
            ui.add_enabled_ui(d.special, |ui| {
                ui.indent("an_special", |ui| {
                    ui.checkbox(&mut d.opts.bpm, "BPM");
                    ui.add_enabled_ui(d.opts.bpm, |ui| {
                        egui::ComboBox::from_id_salt("an_range").width(220.0).selected_text(range_name(d.range)).show_ui(ui, |ui| {
                            for r in 0..=presets.len() + 1 {
                                ui.selectable_value(&mut d.range, r, range_name(r));
                            }
                        });
                        // the beat grid needs the BPM (manual line 4389)
                        ui.checkbox(&mut d.opts.grid, "Set Beatgrid");
                    });
                    ui.checkbox(&mut d.opts.key, "Key");
                    ui.checkbox(&mut d.opts.gain, "Gain");
                    ui.checkbox(&mut d.opts.replace_locked, "Replace Locked Values");
                });
            });
            ui.checkbox(&mut d.parallel, "Parallel Processing").on_hover_text("Analyse several tracks at once (more processor load; not for live use)");
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("    OK    ").clicked() {
                    ok = true;
                }
                if ui.button("  Cancel  ").clicked() {
                    keep = false;
                }
            });
        });
        if ok {
            let mut opts = if d.special { d.opts } else { AnalyzeOpts::all() };
            if d.special {
                opts.grid &= opts.bpm;
                opts.range = match d.range {
                    0 => None,
                    r if r <= presets.len() => Some((presets[r - 1].1, presets[r - 1].2)),
                    _ => Some(crate::track::bpm_custom()),
                };
            }
            self.lib.parallel = d.parallel;
            let n = crate::browser_logic::user_grids_to_replace(&self.entries, &d.idxs, &opts);
            if n > 0 {
                self.lib.dlg.grid_ask = Some(GridAskDlg { idxs: d.idxs.clone(), opts, n });
            } else {
                self.analyze_entries(&d.idxs, opts);
            }
        } else if keep {
            self.lib.dlg.analyze = Some(d);
        }
    }

    /// HV-177: "Keep grid" (the default: Enter or Escape) analyses the rest and keeps those grids;
    /// "Replace" analyses them as Traktor does (a lock still keeps its grid).
    fn grid_ask_window(&mut self, ctx: &egui::Context) {
        let Some(d) = self.lib.dlg.grid_ask.take() else { return };
        let mut answer = None;
        let q = if d.n == 1 { "This song's grid was edited by hand. Replace it?".to_string() } else { format!("{} songs have a grid edited by hand. Replace them?", d.n) };
        dlg("Analyze").show(ctx, |ui| {
            ui.label(q);
            ui.label(RichText::new("Keep grid analyses everything else and leaves these grids as they are.").small().color(TEXT_DIM));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let keep = ui.button("  Keep grid  ");
                keep.request_focus();
                if keep.clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Escape)) {
                    answer = Some(false);
                }
                if ui.button("  Replace  ").clicked() {
                    answer = Some(true);
                }
            });
        });
        match answer {
            None => self.lib.dlg.grid_ask = Some(d),
            Some(replace) => {
                let mut opts = d.opts;
                opts.replace_user_grid = replace;
                self.analyze_entries(&d.idxs, opts);
            }
        }
    }

    // ------------------------------------------------------------ Delete from Collection

    fn delete_window(&mut self, ctx: &egui::Context, eng: &mut Engine) {
        let Some(d) = self.lib.dlg.delete.take() else { return };
        let (mut ok, mut keep) = (false, true);
        let n = d.idxs.len();
        dlg(if d.clear { "Clear Collection" } else { "Delete from Collection" }).show(ctx, |ui| {
            ui.set_width(380.0);
            ui.label(if d.clear { format!("Remove all {n} tracks from the Track Collection?") } else { format!("Delete {n} tracks from the Track Collection?") });
            ui.add_space(4.0);
            ui.label(RichText::new("Tracks are removed from all playlists too. The music files are never changed or deleted.").small().color(TEXT_DIM));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("    OK    ").clicked() {
                    ok = true;
                }
                if ui.button("  Cancel  ").clicked() {
                    keep = false;
                }
            });
        });
        if !ok {
            if keep {
                self.lib.dlg.delete = Some(d);
            }
            return;
        }
        self.delete_from_collection(&d.idxs, eng);
    }

    // ------------------------------------------------------------ Export and Save as Webpage

    fn export_window(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.lib.dlg.export.take() else { return };
        let (mut ok, mut keep) = (false, true);
        dlg("Export Tracks").show(ctx, |ui| {
            ui.set_width(430.0);
            egui::Grid::new("export_grid").num_columns(2).spacing([8.0, 5.0]).show(ui, |ui| {
                ui.label("Playlist Title");
                ui.add(egui::TextEdit::singleline(&mut d.title).desired_width(300.0));
                ui.end_row();
                ui.label("Destination");
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut d.dest).desired_width(266.0));
                    if ui.button(" … ").clicked() {
                        self.lib.dlg.file_req = Some(FileReq::ExportDest);
                    }
                });
                ui.end_row();
                ui.label("Export Format");
                egui::ComboBox::from_id_salt("export_fmt").width(160.0).selected_text(["M3U", "NML", "rekordbox XML"][d.fmt.min(2)]).show_ui(ui, |ui| {
                    ui.selectable_value(&mut d.fmt, 0, "M3U");
                    ui.selectable_value(&mut d.fmt, 1, "NML");
                    ui.selectable_value(&mut d.fmt, 2, "rekordbox XML");
                });
                ui.end_row();
                ui.label("");
                ui.checkbox(&mut d.copy, "Copy Tracks To Destination");
                ui.end_row();
            });
            let mode = coll::FILE_STRUCTURES[self.lib.prefs.file_structure.min(3)];
            ui.label(RichText::new(format!("{} tracks. A folder named after the title is made at the destination; copies are named by File structure mode: {mode}.", d.idxs.len())).small().color(TEXT_DIM));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.add_enabled(!d.dest.trim().is_empty(), egui::Button::new("    OK    ")).clicked() {
                    ok = true;
                }
                if ui.button("  Cancel  ").clicked() {
                    keep = false;
                }
            });
        });
        if ok {
            let dest = PathBuf::from(d.dest.trim());
            if let Err(m) = library::check_outside_music(&dest, &self.entries) {
                self.message = m;
                self.lib.dlg.export = Some(d);
                return;
            }
            self.export_list(&d.title, &d.idxs, &dest, d.fmt, d.copy);
        } else if keep {
            self.lib.dlg.export = Some(d);
        }
    }

    fn webpage_window(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.lib.dlg.webpage.take() else { return };
        let (mut ok, mut keep) = (false, true);
        dlg("Save as Webpage").show(ctx, |ui| {
            ui.set_width(430.0);
            egui::Grid::new("web_grid").num_columns(2).spacing([8.0, 5.0]).show(ui, |ui| {
                ui.label("Name");
                ui.add(egui::TextEdit::singleline(&mut d.title).desired_width(300.0));
                ui.end_row();
                ui.label("Destination");
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut d.dest).desired_width(266.0));
                    if ui.button(" … ").clicked() {
                        self.lib.dlg.file_req = Some(FileReq::WebDest);
                    }
                });
                ui.end_row();
            });
            ui.add_space(4.0);
            ui.label(RichText::new("List Options").strong());
            egui::Grid::new("web_cols").num_columns(3).show(ui, |ui| {
                for (k, (c, on)) in d.cols.iter_mut().enumerate() {
                    ui.checkbox(on, c.name());
                    if k % 3 == 2 {
                        ui.end_row();
                    }
                }
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.add_enabled(!d.dest.trim().is_empty(), egui::Button::new("    OK    ")).clicked() {
                    ok = true;
                }
                if ui.button("  Cancel  ").clicked() {
                    keep = false;
                }
            });
        });
        if ok {
            let cols: Vec<Col> = d.cols.iter().filter(|c| c.1).map(|c| c.0).collect();
            let list: Vec<&Entry> = d.idxs.iter().filter_map(|&i| self.entries.get(i)).collect();
            let name: String = d.title.chars().map(|c| if "\\/:*?\"<>|".contains(c) { '_' } else { c }).collect();
            let name = if name.trim().is_empty() { "Playlist".to_string() } else { name.trim().to_string() };
            let folders = library::music_folders(&self.entries, &library::user_music_folder());
            let refused = library::check_outside(std::path::Path::new(d.dest.trim()), &folders).is_err();
            self.message = coll::save_webpage(std::path::Path::new(d.dest.trim()), &name, &d.title, &list, &cols, &folders);
            if refused {
                self.lib.dlg.webpage = Some(d);
                return;
            }
        } else if keep {
            self.lib.dlg.webpage = Some(d);
        }
    }

    // ------------------------------------------------------------ reports

    fn track_lines(&self, ui: &mut Ui, idxs: &[usize], id: &str) {
        egui::ScrollArea::vertical().id_salt(id).max_height(220.0).show(ui, |ui| {
            if idxs.is_empty() {
                ui.label(RichText::new("none").color(TEXT_DIM));
            }
            for &i in idxs.iter().take(2000) {
                if let Some(e) = self.entries.get(i) {
                    let path = e.path.as_ref().map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
                    ui.label(RichText::new(format!("{}    {path}", track_name(e))).small());
                }
            }
        });
    }

    fn consistency_window(&mut self, ctx: &egui::Context, eng: &mut Engine) {
        let Some((r, mut tab)) = self.lib.dlg.consistency.take() else { return };
        let mut keep = true;
        let mut act = 0;
        dlg("Consistency Check Report").show(ctx, |ui| {
            ui.set_width(520.0);
            ui.horizontal(|ui| {
                for (k, name) in ["Show Overview", "Missing Tracks", "Tracks To Analyze"].iter().enumerate() {
                    if ui.selectable_label(tab == k, *name).clicked() {
                        tab = k;
                    }
                }
            });
            ui.separator();
            match tab {
                0 => {
                    egui::Grid::new("cons_overview").num_columns(2).spacing([24.0, 3.0]).show(ui, |ui| {
                        for (name, v) in [
                            ("Total Tracks", r.total),
                            ("Tracks Missing", r.missing.len()),
                            ("Tracks Not Analyzed", r.not_analyzed),
                            ("Tracks Missing Stripe", r.missing_stripe),
                            ("Total Tracks To Analyze", r.to_analyze.len()),
                        ] {
                            ui.label(name);
                            ui.label(RichText::new(v.to_string()).strong());
                            ui.end_row();
                        }
                    });
                    ui.add_space(4.0);
                    ui.label(RichText::new("Missing tracks").color(grey(186)));
                    self.track_lines(ui, &r.missing, "cons_m0");
                }
                1 => self.track_lines(ui, &r.missing, "cons_m1"),
                _ => self.track_lines(ui, &r.to_analyze, "cons_a"),
            }
            ui.separator();
            ui.horizontal(|ui| {
                if ui.add_enabled(!r.missing.is_empty(), egui::Button::new("Relocate")).on_hover_text("Find moved files below a folder you choose").clicked() {
                    act = 1;
                }
                if ui.add_enabled(!r.missing.is_empty(), egui::Button::new("Remove Missing")).on_hover_text("Remove the missing tracks from the Track Collection (no files are touched)").clicked() {
                    act = 2;
                }
                if ui.add_enabled(!r.to_analyze.is_empty(), egui::Button::new("Analyze")).clicked() {
                    act = 3;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("  Close  ").clicked() {
                        keep = false;
                    }
                });
            });
        });
        match act {
            1 => self.lib.dlg.file_req = Some(FileReq::Relocate(r.missing.clone())),
            2 => {
                self.delete_from_collection(&r.missing, eng);
                self.open_consistency();
                if let Some(c) = self.lib.dlg.consistency.as_mut() {
                    c.1 = tab;
                }
                return;
            }
            3 => self.analyze_entries(&r.to_analyze, AnalyzeOpts::all()),
            _ => {}
        }
        if keep {
            self.lib.dlg.consistency = Some((r, tab));
        }
    }

    fn report_window(&mut self, ctx: &egui::Context) {
        let Some(lines) = self.lib.dlg.report.take() else { return };
        let mut keep = true;
        dlg("Search in Playlists").show(ctx, |ui| {
            ui.set_width(420.0);
            egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                for (name, lists) in &lines {
                    ui.label(RichText::new(name).strong());
                    if lists.is_empty() {
                        ui.label(RichText::new("    not in any playlist").color(TEXT_DIM));
                    }
                    for l in lists {
                        ui.label(format!("    {l}"));
                    }
                    ui.add_space(3.0);
                }
            });
            if ui.button("  Close  ").clicked() {
                keep = false;
            }
        });
        if keep && !ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.lib.dlg.report = Some(lines);
        }
    }

    // ------------------------------------------------------------ file choosers

    pub fn library_file_dialogs(&mut self, _ctx: &egui::Context) {
        let Some(req) = self.lib.dlg.file_req.take() else { return };
        match req {
            FileReq::ImportPlaylist(parent) => {
                if let Some(p) = rfd::FileDialog::new().set_title("Import Playlist").add_filter("Playlists", &["nml", "m3u", "m3u8", "pls", "trak"]).add_filter("Traktor Pak (any file)", &["*"]).pick_file() {
                    self.import_playlist_file(&p, parent);
                    self.expand_parent(parent);
                }
            }
            FileReq::ImportCollection => {
                let dir = coll::backup_dir();
                let mut fd = rfd::FileDialog::new().set_title("Import another Collection").add_filter("Harvesta backup or Traktor Collection", &["txt", "nml"]);
                if dir.is_dir() {
                    fd = fd.set_directory(dir);
                }
                if let Some(p) = fd.pick_file() {
                    self.import_collection_file(&p);
                }
            }
            FileReq::ImportCover(idxs) => {
                if let Some(p) = rfd::FileDialog::new().set_title("Import Cover").add_filter("Pictures", &["jpg", "jpeg", "png"]).pick_file() {
                    self.import_cover(&idxs, &p);
                }
            }
            FileReq::Relocate(idxs) => {
                if let Some(dir) = rfd::FileDialog::new().set_title("Relocate: choose the folder the tracks were moved to").pick_folder() {
                    self.relocate_entries(&idxs, &dir);
                    if let Some(tab) = self.lib.dlg.consistency.as_ref().map(|c| c.1) {
                        self.open_consistency();
                        if let Some(c) = self.lib.dlg.consistency.as_mut() {
                            c.1 = tab;
                        }
                    }
                }
            }
            FileReq::ExportDest => {
                if let Some(dir) = rfd::FileDialog::new().set_title("Export destination").pick_folder() {
                    if let Some(d) = self.lib.dlg.export.as_mut() {
                        d.dest = dir.to_string_lossy().to_string();
                    }
                }
            }
            FileReq::WebDest => {
                if let Some(dir) = rfd::FileDialog::new().set_title("Save as Webpage: destination").pick_folder() {
                    if let Some(d) = self.lib.dlg.webpage.as_mut() {
                        d.dest = dir.to_string_lossy().to_string();
                    }
                }
            }
            FileReq::AddMusicFolder => {
                if let Some(dir) = rfd::FileDialog::new().set_title("Add a Music Folder").pick_folder() {
                    if !self.lib.prefs.music_folders.contains(&dir) {
                        self.lib.prefs.music_folders.push(dir);
                        self.save_browser_prefs();
                    }
                }
            }
            FileReq::ChangeMusicFolder(i) => {
                if let Some(dir) = rfd::FileDialog::new().set_title("Change Music Folder").pick_folder() {
                    if let Some(f) = self.lib.prefs.music_folders.get_mut(i) {
                        *f = dir;
                        self.save_browser_prefs();
                    }
                }
            }
            FileReq::ITunesXml => {
                if let Some(p) = rfd::FileDialog::new().set_title("iTunes Library XML").add_filter("iTunes Library", &["xml"]).pick_file() {
                    self.lib.prefs.itunes_xml = Some(p);
                    self.lib.itunes_tried = false;
                    self.lib.itunes = None;
                    self.save_browser_prefs();
                }
            }
        }
    }
}

/// The menu bar: File, View and Help, 20 px, white with dark text (review 3.V1).
pub const MENU_BAR_H: f32 = 20.0;

impl App {
    pub fn menu_bar(&mut self, ui: &mut Ui, eng: &mut Engine) {
        let r = ui.max_rect();
        ui.painter().rect_filled(r, CornerRadius::ZERO, Color32::WHITE);
        let ink = Color32::from_rgb(0x10, 0x10, 0x10);
        let mut x = r.left() + 2.0;
        for (i, title) in ["File", "View", "Help"].into_iter().enumerate() {
            let w = ui.painter().layout_no_wrap(title.to_string(), font(11.0), ink).size().x + 14.0;
            let br = Rect::from_min_size(pos2(x, r.top()), vec2(w, r.height()));
            x += w;
            let resp = ui.interact(br, ui.scope_id().with(("menubar", i)), egui::Sense::click());
            let open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&resp));
            if resp.hovered() || open {
                ui.painter().rect_filled(br, CornerRadius::ZERO, Color32::from_rgb(0xd8, 0xe6, 0xf6));
            }
            ui.painter().text(br.center(), Align2::CENTER_CENTER, title, font(11.0), ink);
            egui::Popup::menu(&resp).show(|ui| {
                ui.set_min_width(170.0);
                match i {
                    0 => {
                        if ui.button("Preferences...").clicked() {
                            self.show_settings = true;
                            self.refresh_devices();
                            ui.close();
                        }
                        // HV-061: also for an upgraded data folder (the first-start offer only comes
                        // with no collection); read-only, nothing in Traktor's folders changes
                        if ui.button("Import from Traktor...").clicked() {
                            self.open_traktor_offer(false);
                            ui.close();
                        }
                        ui.separator();
                        if ui.button("Exit").clicked() {
                            crate::app::note_close("File > Exit");
                            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                            ui.close();
                        }
                    }
                    1 => {
                        // the View menu has Layouts and Fullscreen, in that order (manual 591-620):
                        // the Personal Layouts, in the Layout Manager's order
                        let mut pick = None;
                        ui.menu_button("Layouts", |ui| {
                            for (i, l) in self.prefs.layouts.list.iter().enumerate() {
                                if ui.selectable_label(i == self.prefs.layouts.active, &l.name).clicked() {
                                    pick = Some(i);
                                    ui.close();
                                }
                            }
                        });
                        if let Some(i) = pick {
                            self.activate_layout(i, eng);
                        }
                        let fs = self.mx.fullscreen;
                        if ui.selectable_label(fs, "Fullscreen").clicked() {
                            let ctx = ui.ctx().clone();
                            self.set_fullscreen(&ctx, !fs);
                            ui.close();
                        }
                    }
                    _ => {
                        // HV-049, HV-046
                        if ui.button("Pre-gig Check...").clicked() {
                            crate::ui_devices::open(true);
                            ui.close();
                        }
                        if ui.button("Devices...").clicked() {
                            crate::ui_devices::open(false);
                            ui.close();
                        }
                        // HV-085
                        if ui.button("Set Up Harvesta...").clicked() {
                            self.open_rig_guide(0);
                            ui.close();
                        }
                        ui.separator();
                        if ui.button("Check for Updates...").clicked() {
                            self.updater.check_now();
                            self.mx.about = true;
                            ui.close();
                        }
                        if ui.button("About Harvesta").clicked() {
                            self.mx.about = true;
                            ui.close();
                        }
                    }
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edit_fields_round_trip() {
        let mut e = Entry { title: "Old".into(), comment: String::new(), source: library::Source::File, ..Default::default() };
        for (f, v) in [
            (EF::Col(Col::Title), "New Title"),
            (EF::Col(Col::Comment), "warm-up"),
            (EF::Col(Col::TrackNo), "7"),
            (EF::Lyrics, "la la"),
            (EF::Bpm, "123.50"),
            (EF::Lock, "1"),
            (EF::Rating, "4"),
            (EF::Color, "3"),
        ] {
            ef_set(&mut e, f, v);
            assert_eq!(ef_get(&e, f), v, "{}", f.name());
        }
        assert!(e.bpm_locked);
        // nonsense is ignored or clamped
        ef_set(&mut e, EF::Bpm, "fast");
        assert_eq!(e.bpm, Some(123.5));
        ef_set(&mut e, EF::Rating, "9");
        assert_eq!(e.rating, 5);
        ef_set(&mut e, EF::Bpm, "");
        assert_eq!(e.bpm, None);
    }
}
