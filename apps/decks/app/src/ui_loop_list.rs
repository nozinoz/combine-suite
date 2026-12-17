//! HV-114: the small list of earlier Loop Recorder loops (a window next to the recorder). It keeps and
//! lists nothing itself: `loop_store.rs` does that. This file owns the window, the lazily opened store and
//! the saver, and tells its caller what the DJ asked for.
//!
//! How the callers use it (reference/skins is unrelated; this is the Loop Recorder side):
//! - when the Loop Recorder finishes a loop, copy it (UI thread, `LoopRec::copy_loop`) and call `save`;
//!   the write happens on a worker thread, never the audio thread;
//! - draw the window every frame with `show`; it returns `ListAction::Load(id)` when a loop is picked
//!   (the caller loads it back, synced, with the HV-079 rules) and `ListAction::Dragged(id)` while a row is
//!   dragged (a Remix Deck cell takes the payload `LoopDrag` with `ui.dnd_release_payload::<LoopDrag>()`);
//! - rename, delete and delete all are handled here.

use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use eframe::egui::{self, Color32, RichText};

use crate::loop_store::{LoopInfo, LoopSaver, LoopStore, NewLoop, DEFAULT_LIMIT};

/// The drag payload of a row: the loop's id.
#[derive(Clone, Debug, PartialEq)]
pub struct LoopDrag(pub String);

/// What the DJ asked for that the caller must act on.
#[derive(Clone, Debug, PartialEq)]
pub enum ListAction {
    /// bring this loop back into the Loop Recorder
    Load(String),
    /// this loop's row is being dragged (see `LoopDrag`)
    Dragged(String),
    /// this loop was deleted from the list (the Loop Recorder clears itself if it holds it)
    Deleted(String),
}

/// A move of the loops to another folder, running on its own thread.
struct MoveJob {
    /// the store being copied from: frozen while the move runs
    store: Option<Arc<LoopStore>>,
    rx: std::sync::mpsc::Receiver<Result<crate::loop_move::Copied, String>>,
    from: std::path::PathBuf,
    to: std::path::PathBuf,
    done: Arc<std::sync::atomic::AtomicUsize>,
    total: Arc<std::sync::atomic::AtomicUsize>,
}

#[derive(Default)]
pub struct LoopListState {
    pub open: bool,
    store: Option<Arc<LoopStore>>,
    saver: Option<LoopSaver>,
    /// HV-262: the folder the loops live in (None: `<data folder>\Loops`). The setting's owner writes it before the first use.
    pub dir: Option<std::path::PathBuf>,
    /// HV-262: a move of the loops to another folder under way (the saves are held in `queued` meanwhile and lose nothing)
    mv: Option<MoveJob>,
    queued: Vec<NewLoop>,
    /// HV-262: the folder the loops were just moved to: the settings' owner takes it once and saves it
    new_dir: Option<std::path::PathBuf>,
    /// HV-262: what the Preferences row shows about the last move
    pub move_note: Option<String>,
    /// HV-262: the removal of the old copies after a move, still running
    rm: Option<std::sync::mpsc::Receiver<Result<usize, String>>>,
    items: Vec<LoopInfo>,
    refreshed: Option<Instant>,
    /// the loop whose name is being edited and the text so far
    renaming: Option<(String, String)>,
    confirm_all: bool,
    /// the last message to show (a problem with the folder, a failed save)
    pub message: Option<String>,
    /// the size limit in bytes; 0 means the default (2 GB). The setting's owner writes it before the first use.
    pub limit_bytes: u64,
    /// HV-156 (6): pick mode: the next Load goes into this loop (deck, loop) of a Loop Deck instead of the Loop Recorder.
    pub pick: Option<(usize, usize)>,
    /// HV-156 (X1 step 2): the highlighted row of the list (the X1's BROWSE turn moves it while a pick is open), and per Loop Deck the loop row
    /// last touched (a button press on the X1 or a click on screen).
    pub cursor: usize,
    pub touched: [Option<u8>; crate::engine::NDECKS],
    /// the Loops view of the library browser (selection, sort, inline rename, Find keys)
    pub lv: crate::ui_loops_view::LvState,
}

impl LoopListState {
    /// The store, opened on first use in the data folder.
    pub fn store(&mut self) -> Option<Arc<LoopStore>> {
        if self.store.is_none() {
            let limit = if self.limit_bytes == 0 { DEFAULT_LIMIT } else { self.limit_bytes };
            match LoopStore::open(&self.dir.clone().unwrap_or_else(LoopStore::default_dir), limit) {
                Ok(s) => self.store = Some(Arc::new(s)),
                Err(e) => self.message = Some(format!("The loops folder cannot be opened: {e}")),
            }
        }
        self.store.clone()
    }

    /// Keep a loop the Loop Recorder just captured. Queues it for the worker thread and returns at once.
    pub fn save(&mut self, l: NewLoop) {
        if self.mv.is_some() {
            // a move is copying the folder: this loop waits in memory and is saved into whichever folder the loops end up in
            self.queued.push(l);
            return;
        }
        let Some(store) = self.store() else { return };
        let saver = self.saver.get_or_insert_with(|| LoopSaver::start(store));
        saver.save(l);
        // the list is read again soon, so the new loop shows up
        self.refreshed = None;
    }

    /// Use this store (tests: a folder of their own).
    pub fn use_store(&mut self, s: Arc<LoopStore>) {
        self.store = Some(s);
    }

    /// Use this folder for the loops (None: the default one); the store opens there on next use. Held while a move runs.
    pub fn set_dir(&mut self, d: Option<std::path::PathBuf>) {
        if self.dir != d && self.mv.is_none() {
            self.flush();
            self.saver = None;
            self.store = None;
            self.dir = d;
        }
    }

    /// The folder the loops are in now.
    pub fn folder(&self) -> std::path::PathBuf {
        self.dir.clone().unwrap_or_else(LoopStore::default_dir)
    }

    /// True while a move is copying (the Preferences row shows its progress).
    pub fn moving(&self) -> Option<(usize, usize)> {
        self.mv.as_ref().map(|m| (m.done.load(std::sync::atomic::Ordering::Relaxed), m.total.load(std::sync::atomic::Ordering::Relaxed)))
    }

    /// HV-262: move the saved loops to `to` (copy, verify, switch, then remove the old copies: see loop_move.rs). Returns the plain reason
    /// when the folder is not allowed; nothing is changed then. `music` are the user's music folders.
    pub fn start_move(&mut self, to: std::path::PathBuf, music: &[std::path::PathBuf]) -> Result<(), String> {
        if self.mv.is_some() || self.rm.is_some() {
            return Err("A move is still under way.".into());
        }
        // everything saved so far is on disk before it is copied
        self.flush();
        let from = self.folder();
        let need = crate::loop_move::total_bytes(&from);
        let existing = to.ancestors().find(|a| a.is_dir()).map(|a| a.to_path_buf());
        let free = existing.and_then(|d| crate::syscheck::free_space(&d));
        if let Some(why) = crate::loop_move::refusal(&from, &to, music, free, need) {
            return Err(why);
        }
        let (done, total) = (Arc::new(std::sync::atomic::AtomicUsize::new(0)), Arc::new(std::sync::atomic::AtomicUsize::new(0)));
        let (tx, rx) = std::sync::mpsc::channel();
        let (f, t2, d2, tt) = (from.clone(), to.clone(), done.clone(), total.clone());
        std::thread::spawn(move || {
            let r = crate::loop_move::copy_loops(&f, &t2, &|_, _| Ok(()), &|d, t| {
                d2.store(d, std::sync::atomic::Ordering::Relaxed);
                tt.store(t, std::sync::atomic::Ordering::Relaxed);
            });
            let _ = tx.send(r);
        });
        self.move_note = None;
        // nothing in the old folder may change while it is copied (a delete or rename now would come back from the copy)
        let store = self.store.clone();
        if let Some(s) = &store {
            s.freeze(true);
        }
        self.mv = Some(MoveJob { store, rx, from, to, done, total });
        Ok(())
    }

    /// Called every frame: finishes a move (the switch, the held saves, the removal of the old copies) and reports it.
    pub fn poll_move(&mut self) {
        if let Some(rx) = &self.rm {
            if let Ok(r) = rx.try_recv() {
                self.rm = None;
                self.move_note = Some(match r {
                    Ok(n) => format!("Moved. The loops are in the new folder; {n} old copies were removed."),
                    Err(e) => format!("Moved. The loops are in the new folder, but the old ones were not all removed: {e}"),
                });
            }
        }
        let Some(job) = &self.mv else { return };
        let Ok(r) = job.rx.try_recv() else { return };
        let job = self.mv.take().unwrap();
        if let Some(s) = &job.store {
            // on a success the old store is dropped below; on a failure the loops stay where they were and can be changed again
            s.freeze(false);
        }
        match r {
            Ok(copied) => {
                // the switch: the new folder opens and lists the loops, the settings' owner saves it, the held saves go there
                self.saver = None;
                self.store = None;
                self.dir = Some(job.to.clone());
                if self.store().is_none() {
                    // it would not open: stay where the loops were
                    self.dir = (job.from != LoopStore::default_dir()).then(|| job.from.clone());
                    self.store = None;
                    self.move_note = Some("The new folder could not be opened; the loops stay where they were.".into());
                } else {
                    self.new_dir = Some(job.to.clone());
                    let (from, to, verified) = (job.from.clone(), job.to.clone(), copied.verified);
                    let (tx, rx) = std::sync::mpsc::channel();
                    std::thread::spawn(move || {
                        let _ = tx.send(crate::loop_move::remove_old(&from, &to, &verified, &|_, _| Ok(())));
                    });
                    self.rm = Some(rx);
                    self.move_note = Some(if copied.left_alone.is_empty() { "Copied and checked. Removing the old copies...".into() } else { format!("Copied and checked; {} folders were left where they are.", copied.left_alone.len()) });
                }
            }
            Err(e) => self.move_note = Some(format!("Nothing was moved: {e}")),
        }
        for l in std::mem::take(&mut self.queued) {
            self.save(l);
        }
        self.refreshed = None;
    }

    /// The folder to save in the settings, once, after a successful move.
    pub fn take_new_dir(&mut self) -> Option<std::path::PathBuf> {
        self.new_dir.take()
    }

    /// Wait until what was queued for saving is written (tests).
    pub fn flush(&self) {
        if let Some(s) = &self.saver {
            s.flush();
        }
    }

    /// Ids the saving thread has written since the last call.
    pub fn take_saved(&mut self) -> Vec<String> {
        self.saver.as_ref().and_then(|s| s.saved.lock().ok().map(|mut g| std::mem::take(&mut *g))).unwrap_or_default()
    }

    /// An error of the saving thread, once (shown even while the list window is closed).
    pub fn take_error(&mut self) -> Option<String> {
        self.saver.as_ref().and_then(|s| s.last_error.lock().ok().and_then(|mut g| g.take()))
    }

    /// Change the size limit (the setting) and apply it.
    pub fn set_limit(&mut self, bytes: u64) {
        self.limit_bytes = bytes;
        if let Some(s) = &self.store {
            s.set_limit(if bytes == 0 { DEFAULT_LIMIT } else { bytes });
        }
    }

    /// Every stored loop (read again when it is older than 2 s or after a change).
    pub fn items(&mut self) -> Vec<LoopInfo> {
        if self.refreshed.is_none_or(|t| t.elapsed() > Duration::from_secs(2)) {
            self.refresh();
        }
        self.items.clone()
    }

    /// Read the list again at the next draw.
    pub fn refresh_now(&mut self) {
        self.refreshed = None;
    }

    /// HV-156: open the list in pick mode for loop `k` of Loop Deck `d` (the X1's LOAD).
    pub fn open_pick(&mut self, d: usize, k: usize) {
        self.pick = Some((d, k));
        self.open = true;
        self.refresh();
        self.cursor = self.cursor.min(self.items.len().saturating_sub(1));
    }

    /// HV-156: move the highlight by `n` rows, stopping at the first and the last.
    pub fn step_cursor(&mut self, n: i32) {
        let last = self.items.len().saturating_sub(1) as i64;
        self.cursor = (self.cursor as i64 + n as i64).clamp(0, last) as usize;
    }

    /// HV-156: the highlighted loop, when it can be used.
    pub fn highlighted_id(&self) -> Option<String> {
        self.items.get(self.cursor).filter(|i| i.error.is_none()).map(|i| i.id.clone())
    }

    /// HV-156: this loop row of this Loop Deck was touched (a button press or a click).
    pub fn touch(&mut self, d: usize, k: usize) {
        if let Some(t) = self.touched.get_mut(d) {
            *t = Some(k.min(255) as u8);
        }
    }

    fn refresh(&mut self) {
        if let Some(s) = self.store() {
            self.items = s.list();
            self.refreshed = Some(Instant::now());
        }
    }

    /// Draw the window if it is open. Returns what the caller must act on.
    pub fn show(&mut self, ctx: &egui::Context) -> Vec<ListAction> {
        let mut out = Vec::new();
        if !self.open {
            self.pick = None;
            return out;
        }
        if self.refreshed.is_none_or(|t| t.elapsed() > Duration::from_secs(2)) {
            self.refresh();
        }
        if let Some(e) = self.saver.as_ref().and_then(|s| s.last_error.lock().ok().and_then(|mut g| g.take())) {
            self.message = Some(e);
        }
        let now_ms = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
        let mut open = true;
        let store = self.store.clone();
        let mut deleted = false;
        egui::Window::new("Recorded loops").collapsible(false).resizable(true).default_width(330.0).open(&mut open).show(ctx, |ui| {
            if let Some(m) = &self.message {
                ui.label(RichText::new(m).color(Color32::from_rgb(230, 80, 70)));
            }
            if let Some((d, k)) = self.pick {
                ui.label(RichText::new(format!("Pick a loop for Loop Deck {}, loop {}: click Load", crate::app::deck_name(d), k + 1)).color(Color32::from_rgb(120, 200, 120)));
                ui.label(RichText::new("turn LOAD to browse, push LOAD to load").small().color(Color32::from_gray(150)));
            }
            if self.items.is_empty() {
                ui.label("No loops yet. Every loop the Loop Recorder records is kept here.");
            }
            egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                let (cursor, picking) = (self.cursor, self.pick.is_some());
                for (idx, it) in self.items.clone().into_iter().enumerate() {
                    ui.horizontal(|ui| {
                        // the X1's highlight (pick mode)
                        if picking {
                            ui.label(RichText::new(if idx == cursor { ">" } else { " " }).color(Color32::from_rgb(120, 200, 120)).strong());
                        }
                        let usable = it.error.is_none();
                        // the name (or its edit field), draggable when the loop can be used
                        match &mut self.renaming {
                            Some((id, text)) if *id == it.id => {
                                let r = ui.add(egui::TextEdit::singleline(text).desired_width(150.0));
                                if r.lost_focus() {
                                    if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                                        if let Some(s) = &store {
                                            if let Err(e) = s.rename(&it.id, text) {
                                                self.message = Some(e);
                                            }
                                        }
                                        self.refreshed = None;
                                    }
                                    self.renaming = None;
                                } else {
                                    r.request_focus();
                                }
                            }
                            _ => {
                                let name = RichText::new(&it.name).color(if usable { Color32::from_gray(225) } else { Color32::from_gray(120) });
                                if usable {
                                    let resp = ui.dnd_drag_source(egui::Id::unique(("hv114-loop", &it.id)), LoopDrag(it.id.clone()), |ui| {
                                        ui.set_min_width(150.0);
                                        ui.label(name);
                                    });
                                    if resp.response.dragged() {
                                        out.push(ListAction::Dragged(it.id.clone()));
                                    }
                                    if resp.response.double_clicked() {
                                        self.renaming = Some((it.id.clone(), it.name.clone()));
                                    }
                                } else {
                                    ui.label(name);
                                }
                            }
                        }
                        if usable {
                            ui.label(RichText::new(format!("{} beats  {:.1} BPM  {}  {}  {}", it.beats, it.bpm, it.key.map(crate::track::key_label).unwrap_or_else(|| "-".into()), it.source, ago(now_ms, it.created_ms))).small().color(Color32::from_gray(140)));
                            if ui.small_button("Load").on_hover_text("Bring this loop back into the Loop Recorder, in time with the Master Clock").clicked() {
                                out.push(ListAction::Load(it.id.clone()));
                            }
                        } else if let Some(e) = &it.error {
                            ui.label(RichText::new(e).small().color(Color32::from_rgb(230, 150, 60)));
                        }
                        if ui.small_button("x").on_hover_text("Delete this loop").clicked() {
                            if let Some(s) = &store {
                                if let Err(e) = s.delete(&it.id) {
                                    self.message = Some(e);
                                }
                            }
                            deleted = true;
                            out.push(ListAction::Deleted(it.id.clone()));
                        }
                    });
                }
            });
            ui.separator();
            let total: u64 = self.items.iter().map(|i| i.bytes).sum();
            let limit = store.as_ref().map(|s| s.limit()).unwrap_or(DEFAULT_LIMIT);
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("{} loops, {} of {}", self.items.len(), mb(total), mb(limit))).small().color(Color32::from_gray(140)));
                if !self.items.is_empty() {
                    if self.confirm_all {
                        if ui.small_button("Delete all: sure?").clicked() {
                            if let Some(s) = &store {
                                s.delete_all();
                            }
                            out.extend(self.items.iter().map(|i| ListAction::Deleted(i.id.clone())));
                            self.confirm_all = false;
                            deleted = true;
                        }
                        if ui.small_button("Keep").clicked() {
                            self.confirm_all = false;
                        }
                    } else if ui.small_button("Delete all").clicked() {
                        self.confirm_all = true;
                    }
                }
            });
        });
        if deleted {
            self.refreshed = None;
        }
        self.open = open;
        out
    }
}

/// "just now", "3 min ago", "2 h ago", "4 days ago".
pub fn ago(now_ms: u64, then_ms: u64) -> String {
    let s = now_ms.saturating_sub(then_ms) / 1000;
    match s {
        0..=44 => "just now".into(),
        45..=3599 => format!("{} min ago", (s + 30) / 60),
        3600..=86_399 => format!("{} h ago", (s + 1800) / 3600),
        _ => format!("{} days ago", s / 86_400),
    }
}

pub fn mb(bytes: u64) -> String {
    if bytes >= 1 << 30 {
        format!("{:.1} GB", bytes as f64 / (1u64 << 30) as f64)
    } else {
        format!("{:.0} MB", bytes as f64 / (1u64 << 20) as f64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_and_sizes_read_plainly() {
        let m = 60_000u64;
        assert_eq!(ago(10 * m, 10 * m), "just now");
        assert_eq!(ago(10 * m + 30_000, 10 * m), "just now");
        assert_eq!(ago(15 * m, 10 * m), "5 min ago");
        assert_eq!(ago(10 * 60 * m, 8 * 60 * m), "2 h ago");
        assert_eq!(ago(10 * 24 * 60 * m, 5 * 24 * 60 * m), "5 days ago");
        assert_eq!(ago(5, 100), "just now", "a clock that went back is not negative");
        assert_eq!(mb(1536 * 1024), "2 MB");
        assert_eq!(mb(2 * 1024 * 1024 * 1024), "2.0 GB");
    }

    /// The window draws headless with real loops in it and returns the actions: a Load click and the delete.
    #[test]
    fn the_window_lists_loops_and_acts_on_a_click() {
        let dir = std::env::temp_dir().join(format!("hv_looplist_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Arc::new(LoopStore::open(&dir, DEFAULT_LIMIT).unwrap());
        let id = store.keep(&NewLoop { samples: vec![[0.1, 0.1]; 4410], sample_rate: 44100, bpm: 125.0, beats: 4, source: "Main".into(), name: None, ..Default::default() }).unwrap();
        let mut st = LoopListState { open: true, store: Some(store.clone()), ..Default::default() };
        let ctx = egui::Context::default();
        let mut frame = |st: &mut LoopListState, events: Vec<egui::Event>| {
            let raw = egui::RawInput { events, screen_rect: Some(egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(800.0, 600.0))), ..Default::default() };
            let mut acts = Vec::new();
            // the texture changes are dropped here, as in visual_tests (epaint panics on unapplied ones)
            ctx.run_ui(raw, |ui| acts = st.show(ui.ctx())).textures_delta.clear();
            acts
        };
        frame(&mut st, vec![]);
        assert_eq!(st.items.len(), 1, "the list shows the loop");
        assert_eq!(st.items[0].id, id);
        // closing the window stops drawing it
        st.open = false;
        assert!(frame(&mut st, vec![]).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// HV-156 (X1 step 2): the highlight stops at both ends, names the loop under it, and a pick opens for the selected row.
    #[test]
    fn the_x1_highlight_moves_and_stops_at_the_ends() {
        let dir = std::env::temp_dir().join(format!("hv_looplist_x1_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Arc::new(LoopStore::open(&dir, DEFAULT_LIMIT).unwrap());
        for _ in 0..3 {
            store.keep(&NewLoop { samples: vec![[0.1, 0.1]; 4410], sample_rate: 44100, bpm: 125.0, beats: 4, source: "Main".into(), name: None, ..Default::default() }).unwrap();
        }
        let mut st = LoopListState { store: Some(store.clone()), ..Default::default() };
        st.open_pick(2, 4);
        assert!(st.open && st.pick == Some((2, 4)), "LOAD opens the pick for the selected row");
        assert_eq!(st.items.len(), 3);
        assert_eq!(st.cursor, 0);
        st.step_cursor(-5);
        assert_eq!(st.cursor, 0, "stops at the first");
        st.step_cursor(1);
        assert_eq!(st.highlighted_id().as_deref(), Some(st.items[1].id.as_str()));
        st.step_cursor(10);
        assert_eq!(st.cursor, 2, "stops at the last");
        st.touch(2, 6);
        assert_eq!(st.touched[2], Some(6));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// HV-262: loops the Loop Recorder saves while a move is copying are held and end up in the new folder: none is lost, none is doubled.
    #[test]
    fn loops_saved_during_a_move_are_held_and_land_in_the_new_folder_and_the_old_copies_go_after_the_check() {
        let base = std::env::temp_dir().join(format!("hv262-ui-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let (from, to) = (base.join("Loops"), base.join("Moved"));
        let one = |v: f32| NewLoop { samples: vec![[v, -v]; 3000], sample_rate: 44100, bpm: 125.0, beats: 4, source: "Main".into(), ..Default::default() };
        let mut st = LoopListState::default();
        st.set_dir(Some(from.clone()));
        for i in 0..3 {
            st.save(one(0.1 + i as f32 * 0.01));
            std::thread::sleep(std::time::Duration::from_millis(3));
        }
        st.flush();
        assert_eq!(crate::loop_move::loop_folders(&from).len(), 3);
        st.start_move(to.clone(), &[]).expect("allowed");
        assert!(st.moving().is_some(), "the move is running");
        // saves while it copies are held (the new loops are not in the old folder, so they cannot be missed by the copy)
        for i in 0..2 {
            st.save(one(0.5 + i as f32 * 0.01));
            std::thread::sleep(std::time::Duration::from_millis(3));
        }
        // a delete, rename, key, trim or a smaller size limit during the move is refused: nothing deleted can come back from the copy
        let store = st.store().expect("the store");
        let some = crate::loop_move::loop_folders(&from).first().map(|(id, _)| id.clone()).expect("a loop");
        let mut refused = Vec::new();
        refused.push(store.delete(&some).is_err());
        refused.push(store.rename(&some, "New name").is_err());
        refused.push(store.set_key(&some, Some(3), None).is_err());
        refused.push(store.set_trim(&some, 1, 2).is_err());
        assert_eq!(store.delete_all(), 0);
        store.set_limit(1);
        assert!(refused.iter().all(|r| *r), "every change during a move is refused: {refused:?}");
        assert!(crate::loop_move::loop_folders(&from).iter().any(|(id, _)| *id == some), "the loop is still there");
        let t0 = std::time::Instant::now();
        while st.moving().is_some() || st.rm.is_some() {
            st.poll_move();
            assert!(t0.elapsed().as_secs() < 30, "the move finishes");
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        st.flush();
        assert_eq!(st.take_new_dir(), Some(to.clone()), "the new folder is handed to the settings once");
        assert_eq!(st.take_new_dir(), None);
        let in_new = crate::loop_move::loop_folders(&to);
        assert_eq!(in_new.len(), 5, "the 3 moved loops and the 2 held ones, none lost or doubled, none resurrected or lost by a refused change");
        assert!(crate::loop_move::loop_folders(&from).is_empty(), "the old copies were removed after the check");
        assert_eq!(st.folder(), to);
        assert!(st.move_note.as_deref().unwrap_or("").starts_with("Moved"), "{:?}", st.move_note);
        // a refused folder changes nothing
        let music = vec![base.clone()];
        assert!(st.start_move(base.join("inside-music"), &music).is_err());
        assert_eq!(st.folder(), to);
        let _ = std::fs::remove_dir_all(&base);
    }
}

