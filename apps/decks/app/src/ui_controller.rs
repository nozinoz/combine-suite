//! Keyboard control: carries out the keyboard mappings' controls (keyboard.rs) and draws
//! Preferences > Controller Manager (manual 5441-5765, 7605-7624).

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use eframe::egui::{self, Color32, RichText, Sense, Ui, vec2};

use crate::app::{App, View};
use crate::engine::{BEND_AMOUNT, Engine, LOOP_SIZES, NDECKS, XfSide};
use crate::rt::{Cmd, LrOp};
use crate::keyboard::{self, Assign, Br, COLUMNS, CTL_TYPES, Combo, CtlType, Ctl, Device, Effect, Gr, Io, Kind, Mapping, Mode};
use crate::midi::{self, ENC_MODES, Port};
use crate::widgets::*;
use crate::x1;

pub struct KbState {
    pub maps: Vec<Mapping>,
    /// Device (mapping) shown on the page.
    pub sel: usize,
    /// HV-289: the personal setups list on the Controller Manager page.
    pub setups: crate::setups::SetupsUi,
    /// HV-289: the controller rigs (ui_rigs.rs).
    pub rigs: crate::ui_rigs::RigsUi,
    /// HV-285: the controller editor was asked for on this mapping (the table's edit pencil); the frame opens it.
    pub edit_request: Option<(usize, bool)>,
    /// Selected row of the Assignment Table.
    pub row: Option<usize>,
    /// Learn: the next key pressed is assigned to the selected row.
    pub learn: bool,
    /// Sort column and direction of the Assignment Table.
    pub sort: Option<(usize, bool)>,
    pub want_import: bool,
    /// Import Generic MIDI mappings from a Traktor .tsi (HV-062).
    pub want_tsi: bool,
    /// HV-085: Add... > Guided Set-up / the built-in Kontrol X1 MK1.
    pub want_guided: bool,
    pub want_x1: bool,
    pub want_export: bool,
    /// HV-085: Edit... > Export as Traktor .tsi (a Generic MIDI mapping).
    pub want_export_tsi: bool,
    edit_comment: bool,
    /// Controller Manager shows the keyboard and MIDI mappings (otherwise the Kontrol X1 MK1s).
    pub show_keyboard: bool,
    /// HV-197: the "Add a controller" flow.
    pub add: crate::ui_addctl::AddCtl,
    pub newdev: crate::ui_addctl::NewDevice,
    /// The MIDI layer (HV-010), started on the first frame.
    midi: Option<midi::Midi>,
    midi_rx: Option<std::sync::mpsc::Receiver<midi::Event>>,
    midi_started: bool,
    /// HV-085: the guided set-up of an unknown MIDI controller (it takes that port's messages).
    pub guided: Option<crate::ui_rig::Guided>,
    /// The MIDI ports there are now (for the In-Port / Out-Port pickers).
    pub midi_ins: Vec<String>,
    pub midi_outs: Vec<String>,
    /// What each Out row last sent: (mapping, row) -> value.
    out_sent: HashMap<(usize, usize), u8>,
    /// When a row last got MIDI (egui time), for the table's light.
    midi_seen: HashMap<(usize, usize), f64>,
    /// The last MIDI message, shown on the page.
    midi_last: Option<String>,
    /// HV-083: per deck, jog Scratch Mode switched off by a controller (on by default), and the
    /// tempo nudge a jog turn set with the time (egui) it ends.
    jog_no_scratch: [bool; NDECKS],
    jog_nudge: [(f32, f64); NDECKS],
    /// Mappings (name and Out port) whose start-up SysEx went out since the ports last changed.
    sysex_sent: HashSet<String>,
}

/// HV-188: offer each saved keyboard mapping the default key rows that came after it was saved, once (see
/// `Mapping::add_new_default_rows`; MIDI mappings are left as they are). Returns the mappings, a line per row added,
/// and whether anything changed (a row or a marker), so the file is written back once.
pub fn add_new_default_rows(mut maps: Vec<Mapping>) -> (Vec<Mapping>, Vec<String>, bool) {
    let mut added = Vec::new();
    let mut changed = false;
    for i in 0..maps.len() {
        let before = maps[i].defaults_seen;
        let others: Vec<Mapping> = maps.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, m)| m.clone()).collect();
        added.extend(maps[i].add_new_default_rows(&others));
        changed |= maps[i].defaults_seen != before;
    }
    (maps, added, changed)
}

impl KbState {
    /// Sends one MIDI message to a port (HV-149: the light test); nothing happens until a Generic MIDI device has started the layer.
    pub fn send_midi(&self, port: &Port, msg: u32) {
        if let Some(mm) = &self.midi {
            mm.send(port, msg);
        }
    }
    /// When (egui time) a mapping's row last got a message from its controller (HV-149: the test-your-controls page).
    /// The last MIDI message seen, as text (the Add a controller "try it" step).
    pub fn last_message(&self) -> Option<&str> {
        self.midi_last.as_deref()
    }
    pub fn row_seen(&self, mapping: usize, row: usize) -> Option<f64> {
        self.midi_seen.get(&(mapping, row)).copied()
    }
    fn file() -> Option<PathBuf> {
        crate::app::Settings::file().map(|f| f.with_file_name("keyboard.txt"))
    }
    /// The saved mappings, or the default Generic Keyboard mapping.
    pub fn load() -> KbState {
        let maps = Self::file().and_then(|f| std::fs::read_to_string(f).ok()).map(|t| Mapping::parse_all(&t)).unwrap_or_default();
        if maps.is_empty() {
            return Self::load_from(vec![Mapping::default_keyboard()]);
        }
        let (maps, added, changed) = add_new_default_rows(maps);
        for line in &added {
            crate::health::event("keymap_row_added", line);
        }
        let st = Self::load_from(maps);
        if changed {
            st.save();
        }
        st
    }
    fn load_from(maps: Vec<Mapping>) -> KbState {
        KbState {
            maps,
            sel: 0,
            row: None,
            learn: false,
            sort: None,
            want_import: false,
            want_tsi: false,
            want_guided: false,
            want_x1: false,
            want_export: false,
            want_export_tsi: false,
            edit_comment: false,
            show_keyboard: false,
            add: Default::default(),
            newdev: Default::default(),
            midi: None,
            midi_rx: None,
            midi_started: false,
            guided: None,
            midi_ins: Vec::new(),
            midi_outs: Vec::new(),
            out_sent: HashMap::new(),
            midi_seen: HashMap::new(),
            setups: Default::default(),
            rigs: Default::default(),
            edit_request: None,
            midi_last: None,
            jog_no_scratch: [false; NDECKS],
            jog_nudge: [(0.0, 0.0); NDECKS],
            sysex_sent: HashSet::new(),
        }
    }
    /// Send Monitor State: the Out rows of one device (or of every device) send their state again on
    /// the next frame, changed or not.
    pub fn resend_state(&mut self, device: Option<usize>) {
        match device {
            Some(d) => self.out_sent.retain(|(mi, _), _| *mi != d),
            None => self.out_sent.clear(),
        }
    }
    pub fn save(&self) {
        if !crate::app::saving_allowed() {
            return;
        }
        if let Some(f) = Self::file() {
            if let Some(d) = f.parent() {
                let _ = std::fs::create_dir_all(d);
            }
            let _ = std::fs::write(f, self.maps.iter().map(|m| m.to_text()).collect::<Vec<_>>().join("\n"));
        }
    }
}

/// The X1 module on the UI thread (App's fields live in app.rs; this state is the UI thread's own).
#[derive(Default)]
pub(crate) struct X1Ui {
    started: bool,
    pub shared: Option<Arc<x1::Shared>>,
    rx: Option<std::sync::mpsc::Receiver<x1::Msg>>,
    /// Each connected unit's layers and mapping, by serial.
    pub maps: Vec<(String, x1::Mapper)>,
    /// Preferences > Traktor X1 (x1.txt in the app's data folder).
    pub settings: x1::X1Settings,
    loaded: bool,
    /// The saved mapping of each unit seen (x1-mapping-<serial>.txt).
    mappings: HashMap<String, x1::Mapping>,
    /// What each unit's controls are doing now, for the editor's picture.
    pub live: HashMap<String, X1Live>,
    pub ed: X1Editor,
}

/// A unit's controls as they are now.
#[derive(Default)]
pub(crate) struct X1Live {
    pub down: HashSet<x1::Control>,
    /// When an encoder or knob last moved (egui time).
    pub moved: HashMap<x1::Control, f64>,
    pub knobs: HashMap<x1::Control, f32>,
}

/// The mapping editor's state.
#[derive(Default)]
pub(crate) struct X1Editor {
    pub unit: Option<String>,
    pub control: Option<x1::Control>,
    pub layer: x1::Layer,
    /// The layer the unit was in last frame (the editor follows it).
    pub live_layer: Option<x1::Layer>,
    /// Learn: the next control used on the unit is selected.
    pub learn: bool,
    pub want_import: bool,
    /// What the last import could not bring in.
    pub notes: Vec<String>,
    /// The unit being recalibrated.
    pub recal: Option<String>,
    /// The editor was drawn since the last X1 frame (Learn only works while it is on screen).
    pub shown: bool,
}

impl X1Ui {
    fn ensure_loaded(&mut self) {
        if !self.loaded {
            self.loaded = true;
            if let Some(d) = x1::data_dir() {
                self.settings = x1::load_settings_from(&d);
            }
        }
    }
    /// The unit's mapping (its saved one, or Traktor's default).
    pub fn mapping(&mut self, serial: &str) -> &x1::Mapping {
        let key = serial.to_ascii_uppercase();
        self.mappings.entry(key).or_insert_with(|| x1::data_dir().map(|d| x1::load_mapping_from(&d, serial)).unwrap_or_else(x1::Mapping::traktor_default))
    }
    /// A changed mapping: saved for the unit's serial and driving the unit straight away.
    pub fn set_mapping(&mut self, serial: &str, m: x1::Mapping) -> Result<(), String> {
        let key = serial.to_ascii_uppercase();
        for (s, mp) in self.maps.iter_mut() {
            if s.eq_ignore_ascii_case(&key) {
                mp.map = m.clone();
            }
        }
        self.mappings.insert(key.clone(), m.clone());
        match x1::data_dir() {
            Some(d) => x1::save_mapping_to(&d, &key, &m).map_err(|e| e.to_string()),
            None => Err("no data folder".into()),
        }
    }
    pub fn save_settings(&self) {
        if let Some(d) = x1::data_dir() {
            if let Err(e) = x1::save_settings_to(&d, &self.settings) {
                crate::health::event("x1", &format!("could not save the X1 preferences: {e}"));
            }
        }
    }
    /// The units the editor offers: those seen now, then the 1st and 2nd of Default Setups.
    pub fn serials(&self) -> Vec<String> {
        let mut v: Vec<String> = self.shared.as_ref().map(|sh| sh.snapshot().into_iter().map(|u| u.0).collect()).unwrap_or_default();
        for u in self.settings.units.iter().flatten() {
            if !v.iter().any(|s| s.eq_ignore_ascii_case(u)) {
                v.push(u.clone());
            }
        }
        v
    }
    pub fn mapper(&mut self, serial: &str) -> Option<&mut x1::Mapper> {
        self.maps.iter_mut().find(|(s, _)| s.eq_ignore_ascii_case(serial)).map(|(_, m)| m)
    }
    /// A Traktor Settings.tsi read in: its preferences and each unit's mapping; a summary.
    pub fn apply_import(&mut self, imp: x1::TsiImport) -> String {
        imp.apply_to(&mut self.settings);
        self.save_settings();
        let mut units = Vec::new();
        for (serial, m) in &imp.maps {
            if let Err(e) = self.set_mapping(serial, m.clone()) {
                crate::health::event("x1", &format!("could not save the mapping of {serial}: {e}"));
            }
            units.push(serial.clone());
        }
        self.ed.notes = imp.notes.clone();
        format!(
            "Imported the controller settings from Traktor{}; {} difference(s) are listed on the Controller Manager page.",
            if units.is_empty() { String::new() } else { format!(" and the mappings of {}", units.join(", ")) },
            imp.notes.len()
        )
    }
}

thread_local! {
    static X1_UI: std::cell::RefCell<Option<X1Ui>> = std::cell::RefCell::new(Some(X1Ui::default()));
}

/// Tests: this thread's X1 module as if the driver had found `units` (serial, decks, state).
#[cfg(test)]
pub(crate) fn test_fake_x1_units(units: &[(&str, [usize; 2], x1::UnitState)]) {
    let sh = Arc::new(x1::Shared::default());
    if let Ok(mut g) = sh.units.lock() {
        for (s, d, st) in units {
            g.push(x1::UnitInfo { serial: s.to_string(), decks: *d, state: st.clone(), leds: [0; x1::NLEDS], recovery: Default::default() });
        }
    }
    X1_UI.with(|s| {
        let mut b = s.borrow_mut();
        let st = b.get_or_insert_with(X1Ui::default);
        st.started = true;
        st.shared = Some(sh);
    });
}

/// The X1 state of the UI thread, for the mapping editor (None while the frame holds it).
pub(crate) fn with_x1<R>(f: impl FnOnce(&mut X1Ui) -> R) -> Option<R> {
    X1_UI.with(|s| {
        s.borrow_mut().as_mut().map(|st| {
            st.ensure_loaded();
            f(st)
        })
    })
}

/// The header's controller icon from what the X1 module really drives.
struct X1Source(Arc<x1::Shared>);
impl ControllerSource for X1Source {
    fn report(&self) -> ControllerReport {
        x1_report(&self.0.report())
    }
}

fn x1_report(units: &[(String, [usize; 2], x1::UnitState, x1::Recovery)]) -> ControllerReport {
    let present = units.iter().filter(|u| u.2.driving()).count();
    let detail = if units.is_empty() {
        "none found through Native Instruments' driver".to_string()
    } else {
        units.iter().map(|(s, d, st, r)| format!("{} {s}: {}", x1::pair_name(*d), x1::unit_text(st, r))).collect::<Vec<_>>().join("; ")
    };
    ControllerReport { name: "Controllers".into(), present, expected: X1_EXPECTED, detail }
}

impl App {
    /// Keys to the keyboard mappings (not while a text field has the keyboard); the Kontrol X1
    /// units' controls and LEDs (x1.rs) every frame.
    pub fn handle_keys(&mut self, ctx: &egui::Context, eng: &mut Engine) {
        self.new_device_prompt(ctx);
        self.x1_frame(ctx, eng);
        self.midi_frame(ctx, eng);
        let mut events = ctx.input(|i| i.events.clone());
        // HV-258: keys typed in the Preferences window (its own window) reach the Keyboard page's Learn too
        events.extend(crate::ui_settings::take_pref_events());
        let typing = ctx.egui_wants_keyboard_input();
        let learning = self.kb.learn && self.show_settings && self.kb.show_keyboard;
        // Learn on a MIDI device waits for MIDI, not a key
        let learn_keys = learning && !self.kb.maps.get(self.kb.sel).is_some_and(|m| m.is_midi());
        let focus = self.lib.focus_deck.min(NDECKS - 1);
        let mut effects = Vec::new();
        for ev in events {
            match ev {
                egui::Event::Key { key, pressed, repeat, modifiers, .. } => {
                    if repeat {
                        continue;
                    }
                    let combo = Combo::from_event(key, modifiers);
                    if pressed && learn_keys && !typing {
                        // Learn: the key goes to the selected assignment
                        let m = self.kb.sel.min(self.kb.maps.len().saturating_sub(1));
                        if let Some(a) = self.kb.row.and_then(|r| self.kb.maps.get_mut(m).and_then(|mm| mm.rows.get_mut(r))) {
                            a.key = Some(combo);
                            self.kb.save();
                        }
                        continue;
                    }
                    if pressed && !keyboard::should_dispatch(typing, learning) {
                        continue;
                    }
                    for m in self.kb.maps.iter_mut() {
                        effects.extend(m.dispatch(combo, pressed, focus));
                    }
                }
                egui::Event::WindowFocused(false) => {
                    for m in self.kb.maps.iter_mut() {
                        effects.extend(m.release_all(focus));
                    }
                }
                _ => {}
            }
        }
        if effects.is_empty() {
            return;
        }
        eng.push_switches();
        for e in effects {
            crate::playdiag::from("the keyboard", || self.apply_key(e, eng, ctx));
        }
    }

    /// The X1 module: started on the first frame; the units' events applied through their
    /// mappings (x1.rs) and the keyboard's paths, Learn feeding the editor, then each unit's LED
    /// frame from the decks' state.
    fn x1_frame(&mut self, ctx: &egui::Context, eng: &mut Engine) {
        let Some(mut st) = X1_UI.with(|s| s.borrow_mut().take()) else { return };
        st.ensure_loaded();
        let time = ctx.input(|i| i.time);
        if !st.started {
            st.started = true;
            let (tx, rx) = std::sync::mpsc::channel();
            let c = ctx.clone();
            st.shared = x1::start(tx, Arc::new(move || c.request_repaint()));
            st.rx = Some(rx);
            if let Some(sh) = &st.shared {
                Hub::global().set_x1_source(Arc::new(X1Source(sh.clone())));
            }
        }
        let mut acts = Vec::new();
        let msgs: Vec<x1::Msg> = st.rx.as_ref().map(|rx| rx.try_iter().collect()).unwrap_or_default();
        for m in msgs {
            match m {
                x1::Msg::Connected { serial, .. } => {
                    st.maps.retain(|(s, _)| *s != serial);
                    let taken: Vec<[usize; 2]> = st.maps.iter().map(|(_, m)| m.decks).collect();
                    let decks = st.settings.decks_for(&serial, &taken);
                    let map = st.mapping(&serial).clone();
                    let mut mp = x1::Mapper::with(decks, &st.settings, map);
                    mp.calib = st.settings.calib_of(&serial);
                    st.maps.push((serial, mp));
                }
                x1::Msg::Input { serial, input } => {
                    // a person pressed something (the knob and encoder reports at connect are not)
                    if matches!(input, x1::Input::Button(_, true)) {
                        crate::soak::user_input("X1");
                    }
                    // the header's MIDI icon flashes while an X1 sends, as on MIDI traffic
                    Hub::global().midi_ping();
                    let live = st.live.entry(serial.clone()).or_default();
                    match input {
                        x1::Input::Button(b, down) => {
                            if down {
                                live.down.insert(x1::Control::Button(b));
                            } else {
                                live.down.remove(&x1::Control::Button(b));
                            }
                        }
                        x1::Input::Encoder(e, _) => {
                            live.moved.insert(x1::Control::Encoder(e), time);
                        }
                        x1::Input::Knob(k, v) => {
                            live.moved.insert(x1::Control::Knob(k), time);
                            live.knobs.insert(x1::Control::Knob(k), v);
                        }
                    }
                    let learning = st.ed.learn && st.ed.shown;
                    let Some((_, m)) = st.maps.iter_mut().find(|(s, _)| *s == serial) else { continue };
                    if learning {
                        // Learn: the control is selected in the editor, not carried out
                        if let Some((c, layer)) = m.learn_input(input, eng) {
                            st.ed.unit = Some(serial.clone());
                            st.ed.control = Some(c);
                            st.ed.layer = layer;
                        }
                    } else {
                        // Deck Focus: Hardware: the focus follows the half last used
                        if let Some(d) = m.focus_deck(input).filter(|_| hw_focus(self.prefs.deck_focus, self.prefs.deck_focus_hw)) {
                            self.lib.focus_deck = d;
                        }
                        acts.extend(m.input(input, eng));
                    }
                }
                x1::Msg::Lost { serial } => {
                    if let Some((_, m)) = st.maps.iter_mut().find(|(s, _)| *s == serial) {
                        acts.extend(m.release_all());
                    }
                    if let Some(l) = st.live.get_mut(&serial) {
                        l.down.clear();
                    }
                }
            }
        }
        let acts = if stalled_frame(&X1_LAST_DRAIN, time) { merge_stale_acts(acts) } else { acts };
        if !acts.is_empty() {
            eng.push_switches();
            for a in acts {
                match a {
                    x1::Act::Key(e) => crate::playdiag::from("the USB controller", || self.apply_key(e, eng, ctx)),
                    x1::Act::Deck(d, x1::DeckAct::Tap) => {
                        let d = d.min(NDECKS - 1);
                        x1::tap(&mut self.dui.taps[d], time, &mut eng.decks[d]);
                    }
                    // "Beatjump by move size" (HV-008, HV-167): the deck's MOVE size; BEAT < / > jump 1 beat (x1::apply)
                    x1::Act::Deck(d, x1::DeckAct::MoveJump(n)) => {
                        let d = d.min(NDECKS - 1);
                        x1::apply_move_jump(&mut eng.decks[d], n, self.dui.move_size[d]);
                    }
                    // HV-156: a loop button of a Loop Deck half (a start/stop on the beat, or at once with SHIFT)
                    x1::Act::Deck(d, x1::DeckAct::LoopRow { row, instant }) => {
                        let d = d.min(NDECKS - 1);
                        self.link.lane_op(d, row as usize, crate::rt::LaneOp::Trigger { instant }, 0);
                        // a press selects the row a loop picked on the X1 goes into
                        self.mx.loops.touch(d, row as usize);
                    }
                    // HV-156 (step 2): LOAD on a Loop Deck half: open the loop list for the selected row; the second push loads the highlight
                    x1::Act::Deck(d, x1::DeckAct::LoopLoad) => {
                        let d = d.min(NDECKS - 1);
                        let picking = self.mx.loops.open && self.mx.loops.pick.is_some_and(|(pd, _)| pd == d);
                        if picking {
                            match self.mx.loops.highlighted_id() {
                                Some(id) => self.on_list_action(crate::ui_loop_list::ListAction::Load(id), eng),
                                None => self.mx.loops.message = Some("No loop to load: turn LOAD to pick one".into()),
                            }
                        } else {
                            let row = x1::selected_row(self.mx.loops.touched[d], eng, d);
                            self.mx.loops.open_pick(d, row);
                        }
                    }
                    // the browse turn: the list's highlight while a pick is open, otherwise the browser's list as on any half
                    x1::Act::Deck(_, x1::DeckAct::LoopBrowse(n)) => {
                        if self.mx.loops.open && self.mx.loops.pick.is_some() {
                            self.mx.loops.step_cursor(n);
                        } else {
                            let k = if n > 0 { Ctl::ListDown } else { Ctl::ListUp };
                            for _ in 0..n.unsigned_abs().min(16) {
                                self.apply_key(Effect::Trigger(k, None), eng, ctx);
                            }
                        }
                    }
                    a => x1::apply(&a, eng),
                }
            }
        }
        // Preferences > Traktor X1 drive the units as they change (Default Setups, layer keys)
        let mut taken = Vec::new();
        let decks: Vec<[usize; 2]> = st
            .maps
            .iter()
            .map(|(serial, _)| {
                let d = st.settings.decks_for(serial, &taken);
                taken.push(d);
                d
            })
            .collect();
        let (shift_mode, hotcue_mode) = (st.settings.shift_mode, st.settings.hotcue_mode);
        for ((serial, m), d) in st.maps.iter_mut().zip(decks) {
            if m.decks != d {
                m.decks = d;
                if let Some(sh) = &st.shared {
                    sh.set_decks(serial, d);
                }
            }
            m.shift_mode = shift_mode;
            m.hotcue_mode = hotcue_mode;
        }
        if let Some(sh) = &st.shared {
            let (on, off) = (x1::led_level(st.settings.led_on), x1::led_level(st.settings.led_off));
            for (serial, m) in &st.maps {
                sh.set_leds(serial, x1::led_frame(m, eng, on, off));
            }
        }
        // Learn ends when the editor is no longer on screen
        if !st.ed.shown {
            st.ed.learn = false;
        }
        st.ed.shown = false;
        X1_UI.with(|s| *s.borrow_mut() = Some(st));
    }

    pub(crate) fn apply_key(&mut self, e: Effect, eng: &mut Engine, ctx: &egui::Context) {
        crate::soak::user_input("a key or MIDI control");
        match e {
            Effect::Set(c, d, v) => self.key_state(c, d, Some(v), eng, ctx),
            Effect::Toggle(c, d) => self.key_state(c, d, None, eng, ctx),
            Effect::Press(c, d) => self.key_momentary(c, d, true, eng),
            Effect::Release(c, d) => self.key_momentary(c, d, false, eng),
            Effect::Trigger(c, d) => self.key_trigger(c, d, eng, ctx),
            Effect::Value(c, d, v) => self.key_value(c, d, Some(v), eng),
            Effect::Step(c, d, n) => self.key_step(c, d, n, eng, ctx),
            // Grid > BPM Adjust has no value to go back to: Reset is the GRID page's Reset BPM
            Effect::Reset(Ctl::BpmAdjust, d) => eng.decks[d.unwrap_or(self.lib.focus_deck).min(NDECKS - 1)].grid_reset_bpm(),
            Effect::Reset(c, d) => self.key_value(c, d, c.default_value(), eng),
        }
    }

    /// A state control's state now (`None`: not a state control).
    fn state_of(&self, c: Ctl, d: usize, eng: &Engine) -> Option<bool> {
        let nunits = eng.fx.count();
        Some(match c {
            Ctl::PlayPause => eng.decks[d].playing,
            Ctl::Sync => eng.decks[d].sync,
            Ctl::KeyLock => eng.decks[d].keylock,
            Ctl::Flux => eng.decks[d].flux,
            Ctl::LoopActive => eng.decks[d].loop_on,
            Ctl::MonitorCue => eng.decks[d].cue_phones,
            Ctl::KillHigh => eng.decks[d].kill[0],
            Ctl::KillMid => eng.decks[d].kill[1],
            Ctl::KillLow => eng.decks[d].kill[2],
            Ctl::KillMidLow => eng.decks[d].kill_midlow,
            Ctl::FxUnitOn(n) => eng.decks[d].fx[(n as usize).min(3)],
            Ctl::MixerFxOn => eng.decks[d].mfx_on,
            Ctl::XfAssignLeft => eng.decks[d].xf_side == XfSide::Left,
            Ctl::XfAssignRight => eng.decks[d].xf_side == XfSide::Right,
            Ctl::LimiterOn => eng.limiter_on,
            Ctl::Snap => eng.snap,
            Ctl::DarkBooth => self.prefs.booth_on,
            Ctl::CueStabGlide => eng.cue_stab_glide,
            Ctl::Quant => eng.quant,
            Ctl::Cruise => self.cruise.on,
            Ctl::Tooltips => self.prefs.show_tooltips,
            Ctl::ShowValues => self.prefs.show_values,
            Ctl::Fullscreen => self.mx.fullscreen,
            Ctl::OnlyBrowser => self.mx.browser_max,
            Ctl::AutoMaster => eng.auto_master,
            Ctl::ClockTick => eng.clock_tick,
            Ctl::Grid(Gr::Lock) => eng.decks[d].grid_locked,
            Ctl::Grid(Gr::Tick) => eng.decks[d].beat_tick,
            Ctl::RecRecord => self.recording.is_some(),
            // the FX unit controls carry the unit in place of the deck
            // a Pattern Player unit's FX On is its Play / Stop (as the X1's FX ON button)
            Ctl::FxOn => d < nunits && if eng.fx.units[d].mode == crate::fx::FxMode::PatternPlayer { eng.fx.units[d].pp.playing } else { eng.fx.units[d].on },
            Ctl::PpPlay => d < nunits && eng.fx.units[d].mode == crate::fx::FxMode::PatternPlayer && eng.fx.units[d].pp.playing,
            Ctl::PpDucking => d < nunits && eng.fx.units[d].pp.ducking,
            // HV-081 step 5: a stem deck's stems and flavour
            Ctl::StemMute(n) => eng.decks[d].stem[(n as usize).min(3)].mute,
            Ctl::StemFilterOn(n) => eng.decks[d].stem[(n as usize).min(3)].filter_on,
            Ctl::StemFxOn(n) => eng.decks[d].stem[(n as usize).min(3)].fx_send_on,
            Ctl::StemDeck => !eng.decks[d].stems_off,
            Ctl::JogScratch => !self.kb.jog_no_scratch[d],
            _ => return None,
        })
    }

    /// State controls: `v` = None flips them.
    fn key_state(&mut self, c: Ctl, d: Option<usize>, v: Option<bool>, eng: &mut Engine, ctx: &egui::Context) {
        let d = d.unwrap_or(self.lib.focus_deck).min(NDECKS - 1);
        let nunits = eng.fx.count();
        let Some(cur) = self.state_of(c, d, eng) else { return };
        let pp_unit = d < nunits && eng.fx.units[d].mode == crate::fx::FxMode::PatternPlayer;
        if c == Ctl::PpPlay || (c == Ctl::FxOn && pp_unit) {
            // Play / Stop of a Pattern Player unit, on the effects' master clock
            if pp_unit && v.unwrap_or(!cur) != cur {
                let beat = eng.fx_clock;
                eng.fx.pp_play(d, beat);
            }
            return;
        }
        if c == Ctl::PpDucking {
            if d < nunits {
                eng.fx.units[d].pp.ducking = v.unwrap_or(!cur);
            }
            return;
        }
        if c == Ctl::FxOn {
            if d < nunits {
                eng.fx.units[d].on = v.unwrap_or(!cur);
            }
            return;
        }
        let new = v.unwrap_or(!cur);
        if new == cur {
            return;
        }
        let deck = &mut eng.decks[d];
        match c {
            Ctl::PlayPause => {
                // HV-156: proof that a play key reached the handler (one line per press; no per-frame work)
                let covered = deck.covered;
                crate::health::event("key_event", &format!("play deck={} covered={covered} refused={covered}", crate::app::deck_name(d)));
                deck.toggle_play()
            }
            Ctl::Sync => {
                deck.sync = new;
                // while the song is analysing SYNC only arms (inert until the landing, then off)
                if new && !deck.analysing {
                    eng.sync_deck(d, true);
                }
            }
            Ctl::KeyLock => deck.toggle_keylock(),
            Ctl::Flux => deck.set_flux(new),
            Ctl::LoopActive => deck.toggle_loop(),
            Ctl::MonitorCue => deck.cue_phones = new,
            Ctl::KillHigh => deck.kill[0] = new,
            Ctl::KillMid => deck.kill[1] = new,
            Ctl::KillLow => deck.kill[2] = new,
            Ctl::KillMidLow => deck.kill_midlow = new,
            Ctl::FxUnitOn(n) => {
                if (n as usize) < nunits {
                    deck.fx[n as usize] = new;
                }
            }
            Ctl::MixerFxOn => deck.mfx_on = new,
            Ctl::XfAssignLeft => deck.xf_side = if new { XfSide::Left } else { XfSide::Thru },
            Ctl::XfAssignRight => deck.xf_side = if new { XfSide::Right } else { XfSide::Thru },
            Ctl::LimiterOn => eng.limiter_on = new,
            Ctl::Snap => eng.snap = new,
            Ctl::DarkBooth => self.prefs.booth_on = new,
            Ctl::CueStabGlide => {
                eng.cue_stab_glide = new;
                self.prefs.cue_stab_glide = new;
            }
            Ctl::Quant => eng.quant = new,
            Ctl::Cruise => self.toggle_cruise(eng),
            Ctl::Tooltips => self.prefs.show_tooltips = new,
            Ctl::StemMute(n) => deck.stem[(n as usize).min(3)].mute = new,
            Ctl::StemFilterOn(n) => deck.stem[(n as usize).min(3)].filter_on = new,
            Ctl::StemFxOn(n) => deck.stem[(n as usize).min(3)].fx_send_on = new,
            Ctl::StemDeck => deck.stems_off = !new,
            Ctl::JogScratch => self.kb.jog_no_scratch[d] = !new,
            Ctl::ShowValues => self.prefs.show_values = new,
            Ctl::Fullscreen => self.set_fullscreen(ctx, new),
            Ctl::OnlyBrowser => self.mx.browser_max = new,
            Ctl::AutoMaster => eng.auto_master = new,
            Ctl::ClockTick => eng.clock_tick = new,
            // the GRID page's lock and Beat Tick buttons
            Ctl::Grid(Gr::Lock) => deck.toggle_grid_lock(),
            Ctl::Grid(Gr::Tick) => deck.beat_tick = new,
            Ctl::RecRecord => self.toggle_recording(eng),
            _ => {}
        }
    }

    fn key_momentary(&mut self, c: Ctl, d: Option<usize>, down: bool, eng: &mut Engine) {
        if c == Ctl::CheatSheet {
            // HV-136: held, the cheat sheet is shown
            self.cheat_open = down;
            return;
        }
        let d = d.unwrap_or(self.lib.focus_deck).min(NDECKS - 1);
        let bend = BEND_AMOUNT * eng.bend_sens / 100.0;
        let deck = &mut eng.decks[d];
        match (c, down) {
            (Ctl::Cue, true) => deck.cue_down(),
            (Ctl::Cue, false) => deck.cue_up(),
            (Ctl::Cup, true) => deck.cup_down(),
            (Ctl::Cup, false) => deck.cup_up(),
            (Ctl::Reverse, true) => deck.reverse_down(),
            (Ctl::Reverse, false) => deck.reverse_up(),
            (Ctl::Hotcue(n), true) => deck.hotcue_down(n as usize),
            (Ctl::Hotcue(n), false) => deck.hotcue_up(n as usize),
            (Ctl::TempoBendDown, true) => deck.bend = -bend,
            (Ctl::TempoBendUp, true) => deck.bend = bend,
            (Ctl::TempoBendDown | Ctl::TempoBendUp, false) => deck.bend = 0.0,
            (Ctl::ClockBendDown, true) => eng.clock_bend = -1.0,
            (Ctl::ClockBendUp, true) => eng.clock_bend = 1.0,
            (Ctl::ClockBendDown | Ctl::ClockBendUp, false) => eng.clock_bend = 0.0,
            // a hand on the platter holds the record (Scratch Mode on); letting go plays on
            (Ctl::JogTouch, true) if !self.kb.jog_no_scratch[d] => deck.scratch_begin(),
            (Ctl::JogTouch, false) => deck.scratch_end(),
            _ => {}
        }
    }

    /// HV-083: a jog wheel turned `ticks` (signed, after the row's sensitivity): touched, it moves
    /// the record; untouched on a playing deck it nudges the tempo while it turns; on a paused deck
    /// it moves the playhead slowly.
    fn jog_turn(&mut self, d: usize, ticks: f32, eng: &mut Engine, time: f64) {
        let deck = &mut eng.decks[d];
        let Some(end) = deck.track.as_ref().map(|t| (t.frames as f64 - 1.0).max(0.0)) else { return };
        match crate::controllers::jog_action(deck.scratch.is_some(), deck.playing, ticks, deck.sr()) {
            crate::controllers::JogAct::Move(f) => deck.pos = (deck.pos + f).clamp(0.0, end),
            crate::controllers::JogAct::Nudge(b) => {
                deck.bend = b;
                self.kb.jog_nudge[d] = (b, time + crate::controllers::JOG_NUDGE_HOLD);
            }
        }
    }

    /// HV-083: a jog nudge ends a moment after the wheel stops (a held bend button keeps its own).
    pub(crate) fn jog_frame(&mut self, eng: &mut Engine, ctx: &egui::Context, time: f64) {
        for d in 0..NDECKS {
            let (b, until) = self.kb.jog_nudge[d];
            if b == 0.0 {
                continue;
            }
            if time >= until {
                if eng.decks[d].bend == b {
                    eng.decks[d].bend = 0.0;
                }
                self.kb.jog_nudge[d] = (0.0, 0.0);
            } else {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(until - time));
            }
        }
    }

    /// The key a deck's song is known by: the library's (it may have been corrected there), else the song's own.
    pub fn deck_song_key(&self, deck: &crate::engine::Deck) -> Option<u8> {
        deck.track.as_ref().and_then(|t| deck.lib_idx.and_then(|i| self.entries.get(i)).and_then(|e| e.key).or(t.key))
    }

    /// Notes each deck's start (stopped to playing) in order, for Key Match's "started last" tie-break.
    pub fn note_play_starts(&mut self, eng: &Engine) {
        for d in 0..NDECKS {
            let p = eng.decks[d].playing;
            if p && !self.play_prev[d] {
                self.play_seq += 1;
                self.play_started[d] = self.play_seq;
            }
            self.play_prev[d] = p;
        }
    }

    /// HV-129 Key Match on deck `d`: its key shift is set to fit the reference deck's heard key (`keymatch`); with
    /// nothing to match the status line says why.
    pub fn key_match(&mut self, d: usize, eng: &mut Engine) {
        let keys: [Option<u8>; NDECKS] = std::array::from_fn(|i| self.deck_song_key(&eng.decks[i]));
        let own = keys[d];
        let playing: [bool; NDECKS] = std::array::from_fn(|i| i != d && eng.decks[i].playing && eng.decks[i].track.is_some());
        let known: [bool; NDECKS] = std::array::from_fn(|i| keys[i].is_some());
        let level: [f32; NDECKS] = std::array::from_fn(|i| eng.decks[i].meter);
        let (Some(own), Some(r)) = (own, crate::keymatch::reference_deck(d, eng.master_deck, playing, known, level, self.play_started)) else {
            self.message = crate::keymatch::refusal(own.is_some(), playing.iter().any(|p| *p)).into();
            return;
        };
        let rd = &eng.decks[r];
        let (target, off) = crate::keymatch::heard(keys[r].unwrap_or(0), rd.keylock, rd.key_shift, rd.key_fine, rd.speed());
        let shift = crate::keymatch::match_shift(own, target);
        eng.decks[d].set_key_match(shift, off);
        let cents = (off * 100.0).round() as i32;
        let cents = if cents != 0 { format!(", {cents:+} cents") } else { String::new() };
        self.message = format!("Key Match: deck {} shifted {:+}{} to fit deck {} ({}).", ["A", "B", "C", "D"][d.min(3)], shift, cents, ["A", "B", "C", "D"][r.min(3)], crate::track::key_label(target));
    }

    fn key_trigger(&mut self, c: Ctl, d: Option<usize>, eng: &mut Engine, ctx: &egui::Context) {
        let d = d.unwrap_or(self.lib.focus_deck).min(NDECKS - 1);
        let time = ctx.input(|i| i.time);
        match c {
            // the command has no device of its own: every Generic MIDI device sends its LEDs again
            Ctl::SendMonitorState => self.kb.resend_state(None),
            Ctl::SetMaster => eng.set_master_deck(d),
            Ctl::KeyLockPreserve => eng.decks[d].keylock_preserve(),
            Ctl::LoadSelected => {
                if let Some(i) = self.selected {
                    self.request_load(d, i, eng, false);
                }
            }
            Ctl::LoadNext => {
                let cur = eng.decks[d].lib_idx.or(self.selected);
                let next = match cur.and_then(|c| self.vis.iter().position(|&x| x == c)) {
                    Some(p) => self.vis.get(p + 1).copied(),
                    None => self.vis.first().copied(),
                };
                if let Some(i) = next {
                    self.selected = Some(i);
                    self.request_load(d, i, eng, false);
                }
            }
            Ctl::Unload => {
                if !eng.decks[d].playing {
                    eng.decks[d].eject();
                }
            }
            Ctl::TempoDown | Ctl::TempoUp => {
                let deck = &mut eng.decks[d];
                if !deck.sync {
                    let s = if c == Ctl::TempoUp { 0.01 } else { -0.01 };
                    deck.tempo = (deck.tempo + s).clamp(-1.0, 1.0);
                }
            }
            Ctl::LoopSet => eng.decks[d].start_auto_loop(),
            Ctl::LoopHalve => {
                eng.decks[d].loop_size_step(-1);
            }
            Ctl::LoopDouble => {
                eng.decks[d].loop_size_step(1);
            }
            Ctl::LoopIn => eng.decks[d].loop_in_press(),
            Ctl::LoopOut => eng.decks[d].loop_out_press(),
            Ctl::BeatJumpBack | Ctl::BeatJumpFwd => {
                let b = LOOP_SIZES[eng.decks[d].loop_idx];
                eng.decks[d].beat_jump(if c == Ctl::BeatJumpFwd { b } else { -b });
            }
            Ctl::PrevCue => eng.decks[d].prev_cue(),
            Ctl::NextCue => eng.decks[d].next_cue(),
            Ctl::StoreCue => {
                eng.decks[d].store_cue();
            }
            Ctl::SemitoneDown => eng.decks[d].key_semitone(-1),
            Ctl::SemitoneUp => eng.decks[d].key_semitone(1),
            Ctl::KeyMatch => self.key_match(d, eng),
            Ctl::VolumeDown | Ctl::VolumeUp => {
                let v = &mut eng.decks[d].volume;
                *v = (*v + if c == Ctl::VolumeUp { 0.1 } else { -0.1 }).clamp(0.0, 1.0);
            }
            Ctl::XfaderLeft | Ctl::XfaderRight => {
                eng.xf_target = None;
                eng.xfader = (eng.xfader + if c == Ctl::XfaderRight { 0.1 } else { -0.1 }).clamp(-1.0, 1.0);
            }
            Ctl::XfaderCentre => {
                eng.xf_target = None;
                eng.xfader = 0.0;
            }
            Ctl::AutoXfadeLeft => eng.start_auto_fade(false),
            Ctl::AutoXfadeRight => eng.start_auto_fade(true),
            Ctl::ClockMaster => eng.clock_as_master(),
            Ctl::ClockTap => self.clock_tap(time, eng),
            Ctl::ClockTempoDown => eng.set_clock_bpm(eng.clock_bpm - crate::engine::CLOCK_STEP_BPM),
            Ctl::ClockTempoUp => eng.set_clock_bpm(eng.clock_bpm + crate::engine::CLOCK_STEP_BPM),
            Ctl::RecCut => self.cut_recording(eng),
            // the LOOP RECORDER's buttons run on the audio thread, which holds the recording
            Ctl::LoopRecRecord => {
                let (bpm, sr) = (eng.master_bpm(), eng.out_sr);
                self.link.send(Cmd::LoopOp(LrOp::Record { bpm, sr }));
            }
            Ctl::LoopRecPlay => self.link.send(Cmd::LoopOp(LrOp::Play)),
            Ctl::LoopRecDelete => self.link.send(Cmd::LoopOp(LrOp::Delete)),
            Ctl::LoopRecUndo => self.link.send(Cmd::LoopOp(LrOp::UndoRedo)),
            Ctl::ListUp => self.list_step(-1, false),
            Ctl::ListDown => self.list_step(1, false),
            Ctl::PreviewPlay => self.toggle_preview(eng),
            Ctl::Browser(b) => self.browser_cmd(b, eng, ctx),
            Ctl::Favorite(n) => {
                if let Some(v) = self.fav_view(n as usize) {
                    self.set_view(v);
                }
            }
            Ctl::DeleteHotcue(n) => {
                let deck = &mut eng.decks[d];
                if let Some(i) = deck.hotcue_index((n as usize).min(crate::engine::HOTCUES - 1)) {
                    deck.delete_cue(i);
                }
            }
            Ctl::MoveCueBwd | Ctl::MoveCueFwd => {
                let dir = if c == Ctl::MoveCueFwd { 1.0 } else { -1.0 };
                move_cue(&mut eng.decks[d], self.dui.move_size[d], dir);
            }
            Ctl::Grid(g) => grid_cmd(g, &mut eng.decks[d], &mut self.dui.taps[d], time),
            Ctl::FxDryWetDown | Ctl::FxDryWetUp | Ctl::FxKnobDown(_) | Ctl::FxKnobUp(_) => {
                let (param, up) = match c {
                    Ctl::FxDryWetDown => (x1::FxParam::DryWet, false),
                    Ctl::FxDryWetUp => (x1::FxParam::DryWet, true),
                    Ctl::FxKnobDown(i) => (x1::FxParam::Knob(i as usize), false),
                    Ctl::FxKnobUp(i) => (x1::FxParam::Knob(i as usize), true),
                    _ => return,
                };
                if d < eng.fx.count() {
                    let v = x1::fx_value(eng, d, param) + if up { FX_STEP } else { -FX_STEP };
                    x1::apply(&x1::Act::Fx(x1::FxAct::Value { unit: d, param, v }), eng);
                }
            }
            Ctl::FxButton(i) => x1::apply(&x1::Act::Fx(x1::FxAct::Button { unit: d, slot: i as usize }), eng),
            Ctl::PpSampleNext | Ctl::PpSamplePrev => {
                if d < eng.fx.count() {
                    eng.fx.units[d].pp.step_sample(if c == Ctl::PpSampleNext { 1 } else { -1 });
                }
            }
            Ctl::FxSelectNext(i) => x1::apply(&x1::Act::Fx(x1::FxAct::NextEffect { unit: d, slot: i as usize }), eng),
            Ctl::FxSelectPrev(i) => {
                if d < eng.fx.count() {
                    let u = &eng.fx.units[d];
                    let s = if u.mode == crate::fx::FxMode::Group { (i as usize).min(2) } else { 0 };
                    if let Some(k) = prev_effect(&eng.fx.presel, u.kinds[s]) {
                        eng.fx.select(d, s, k);
                    }
                }
            }
            _ => {}
        }
    }

    /// Import / Export of a mapping file (after the frame, so the music keeps playing).
    pub fn kb_file_dialogs(&mut self) {
        if with_x1(|st| std::mem::take(&mut st.ed.want_import)).unwrap_or(false) {
            self.x1_import_dialog();
        }
        if self.kb.want_import {
            self.kb.want_import = false;
            if let Some(p) = rfd::FileDialog::new().set_title("Import a keyboard mapping").add_filter("Keyboard mapping", &["txt"]).pick_file() {
                match std::fs::read_to_string(&p).map(|t| Mapping::parse_all(&t)) {
                    Ok(maps) if !maps.is_empty() => {
                        // an import always adds a new device; loaded ones stay (manual 5482-5485)
                        let n = maps.len();
                        self.kb.maps.extend(maps);
                        self.kb.sel = self.kb.maps.len() - 1;
                        self.kb.save();
                        self.message = format!("Imported {n} keyboard mapping(s).");
                    }
                    _ => self.message = "That file holds no keyboard mapping.".into(),
                }
            }
        }
        if self.kb.want_tsi {
            self.kb.want_tsi = false;
            self.tsi_midi_start();
        }
        if self.kb.want_guided {
            self.kb.want_guided = false;
            self.open_rig_guide(crate::firstrun::Step::Controllers.index());
        }
        if self.kb.want_x1 {
            self.kb.want_x1 = false;
            self.kb.show_keyboard = false;
        }
        if self.kb.want_export_tsi {
            self.kb.want_export_tsi = false;
            if let Some(ex) = self.kb.maps.get(self.kb.sel).and_then(crate::tsi_export::export) {
                let name = self.kb.maps[self.kb.sel].name.clone();
                if let Some(p) = rfd::FileDialog::new().set_title("Export the mapping as a Traktor .tsi").add_filter("Traktor mapping", &["tsi"]).set_file_name(format!("{name}.tsi")).save_file() {
                    self.message = match crate::safe_write::write_atomic(&p, ex.text.as_bytes(), false) {
                        Ok(()) if ex.left_out.is_empty() => format!("Mapping exported to {}", p.display()),
                        Ok(()) => format!("Mapping exported to {}; {} rows left out: {}", p.display(), ex.left_out.len(), ex.left_out.join("; ")),
                        Err(e) => format!("Could not export: {e}"),
                    };
                }
            }
        }
        if self.kb.want_export {
            self.kb.want_export = false;
            if let Some(m) = self.kb.maps.get(self.kb.sel) {
                if let Some(p) = rfd::FileDialog::new().set_title("Export the keyboard mapping").set_file_name(format!("{}.txt", m.name)).save_file() {
                    self.message = match std::fs::write(&p, m.to_text()) {
                        Ok(_) => format!("Keyboard mapping saved to {}", p.to_string_lossy()),
                        Err(e) => format!("Could not save the mapping: {e}"),
                    };
                }
            }
        }
    }

    /// The X1 editor's Import: the user's Traktor Settings.tsi (Traktor's settings folder first).
    fn x1_import_dialog(&mut self) {
        let mut d = rfd::FileDialog::new().set_title("Import the controller settings and mappings from Traktor").add_filter("Traktor settings", &["tsi"]);
        if let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
            let ni = PathBuf::from(home).join("Documents").join("Native Instruments");
            if ni.is_dir() {
                d = d.set_directory(ni);
            }
        }
        let Some(p) = d.pick_file() else { return };
        self.message = match std::fs::read_to_string(&p) {
            Ok(text) => {
                let imp = x1::import_tsi(&text);
                if imp.maps.is_empty() && imp.shift_mode.is_none() {
                    "That file holds no controller settings.".into()
                } else {
                    with_x1(|st| st.apply_import(imp)).unwrap_or_default()
                }
            }
            Err(e) => format!("Could not read {}: {e}", p.to_string_lossy()),
        };
    }

    /// Preferences > Controller Manager.
    /// HV-008 and HV-048 (asked by the user): the Kontrol X1 MK1 mapping editor sits on this page,
    /// beside Traktor's own Device Setup, Assignment Table, Device Mapping and Mapping Details.
    pub fn page_controller(&mut self, ui: &mut Ui) {
        self.rigs_panel(ui);
        ui.add_space(6.0);
        crate::ui_addctl::top(ui, &mut self.kb);
        ui.add_space(6.0);
        // HV-197: Traktor-style Device Setup, kept whole, under Advanced
        let force = std::mem::take(&mut self.kb.add.show_advanced);
        let mut head = egui::CollapsingHeader::new("Advanced (Device Setup)").id_salt("adv_devsetup");
        if force {
            head = head.open(Some(true));
        }
        head.show(ui, |ui| self.page_device_setup(ui));
    }

    fn page_device_setup(&mut self, ui: &mut Ui) {
        let kb = &mut self.kb;
        let mut changed = false;
        if kb.maps.is_empty() {
            kb.maps.push(Mapping::default_keyboard());
        }
        kb.sel = kb.sel.min(kb.maps.len() - 1);
        // the Kontrol X1 MK1s (their mapping editor and Preferences > Traktor X1, ui_x1map.rs) or
        // the keyboard mappings, each with the whole page
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut kb.show_keyboard, false, "Built-in controllers");
            ui.selectable_value(&mut kb.show_keyboard, true, "Keyboard and MIDI");
        });
        ui.add_space(4.0);
        if !kb.show_keyboard {
            crate::ui_x1map::x1_section(ui);
            return;
        }
        ui.label(RichText::new("Device Setup").strong().color(Color32::WHITE));
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Device").color(grey(186)));
            let cur = &kb.maps[kb.sel];
            let label = |m: &Mapping| if m.comment.is_empty() { m.name.clone() } else { format!("{} - {}", m.comment, m.name) };
            egui::ComboBox::from_id_salt("kb_dev").width(220.0).selected_text(label(cur)).show_ui(ui, |ui| {
                for (i, m) in kb.maps.iter().enumerate() {
                    if ui.selectable_label(i == kb.sel, label(m)).clicked() {
                        kb.sel = i;
                        kb.row = None;
                    }
                }
            });
            ui.menu_button("Add...", |ui| {
                if ui.button("Generic Keyboard").clicked() {
                    kb.maps.push(Mapping::empty("Generic Keyboard"));
                    kb.sel = kb.maps.len() - 1;
                    kb.row = None;
                    changed = true;
                    ui.close();
                }
                if ui.button("Generic MIDI").clicked() {
                    kb.maps.push(Mapping::generic_midi());
                    kb.sel = kb.maps.len() - 1;
                    kb.row = None;
                    changed = true;
                    ui.close();
                }
                if ui.button("Import...").clicked() {
                    kb.want_import = true;
                    ui.close();
                }
                if ui.button("Import from Traktor (.tsi)...").on_hover_text("Generic MIDI mappings of a Traktor Settings.tsi").clicked() {
                    kb.want_tsi = true;
                    ui.close();
                }
                ui.separator();
                // HV-085: an unknown controller learned step by step, and the built-in devices
                if ui.button("Guided Set-up...").on_hover_text("Harvesta asks you to press each control of a MIDI controller in turn").clicked() {
                    kb.want_guided = true;
                    ui.close();
                }
                if ui.button("Built-in controller").on_hover_text("Native support: set up by itself when plugged in; its mapping editor").clicked() {
                    kb.want_x1 = true;
                    ui.close();
                }
            });
            ui.menu_button("Edit...", |ui| {
                if ui.button("Edit Comment").clicked() {
                    kb.edit_comment = true;
                    ui.close();
                }
                if ui.button("Duplicate").clicked() {
                    let mut m = kb.maps[kb.sel].clone();
                    m.name = format!("{} (copy)", m.name);
                    kb.maps.insert(kb.sel + 1, m);
                    kb.sel += 1;
                    changed = true;
                    ui.close();
                }
                if ui.button("Export...").clicked() {
                    kb.want_export = true;
                    ui.close();
                }
                // HV-085: Traktor's own format, for a Generic MIDI or Generic Keyboard mapping
                if ui.add_enabled(kb.maps.get(kb.sel).is_some(), egui::Button::new("Export as Traktor .tsi...")).on_hover_text("The mapping in Traktor's own mapping format, to open in Traktor's Controller Manager").clicked() {
                    kb.want_export_tsi = true;
                    ui.close();
                }
                if ui.button("Delete").clicked() {
                    kb.maps.remove(kb.sel);
                    if kb.maps.is_empty() {
                        kb.maps.push(Mapping::empty("Generic Keyboard"));
                    }
                    kb.sel = kb.sel.min(kb.maps.len() - 1);
                    kb.row = None;
                    changed = true;
                    ui.close();
                }
                if ui.button("Restore Default Mapping").clicked() {
                    kb.maps[kb.sel] = Mapping::default_keyboard();
                    kb.row = None;
                    changed = true;
                    ui.close();
                }
            });
        });
        let sel = kb.sel;
        if kb.edit_comment {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Comment").color(grey(186)));
                changed |= ui.text_edit_singleline(&mut kb.maps[sel].comment).changed();
                if ui.button("OK").clicked() {
                    kb.edit_comment = false;
                }
            });
        }
        let time = ui.input(|i| i.time);
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("In-Port / Out-Port").color(grey(186)));
            let (ins, outs) = (kb.midi_ins.clone(), kb.midi_outs.clone());
            let m = &mut kb.maps[sel];
            match &mut m.device {
                Device::Keyboard => {
                    ui.add_enabled(false, egui::Button::new("Computer keyboard")).on_disabled_hover_text("Keyboard mappings have no MIDI ports");
                }
                Device::Midi { input, output } => {
                    changed |= port_pick(ui, "kb_in", input, &ins);
                    changed |= port_pick(ui, "kb_out", output, &outs);
                }
            }
            ui.label(RichText::new("Device Target").color(grey(186)));
            let name = |t: Option<usize>| t.map(|d| format!("Deck {}", ["A", "B", "C", "D"][d])).unwrap_or_else(|| "Focus".into());
            egui::ComboBox::from_id_salt("kb_target").width(80.0).selected_text(name(m.device_target)).show_ui(ui, |ui| {
                for t in [None, Some(0), Some(1), Some(2), Some(3)] {
                    if ui.selectable_label(m.device_target == t, name(t)).clicked() {
                        m.device_target = t;
                        changed = true;
                    }
                }
            });
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Modifier State").color(grey(186)));
            for (i, v) in kb.maps[sel].mods.iter().enumerate() {
                ui.label(RichText::new(format!("M{} {v}", i + 1)).monospace().color(if *v > 0 { PRELISTEN } else { TEXT_DIM }));
            }
        });
        if kb.maps[sel].is_midi() {
            ui.horizontal_wrapped(|ui| {
                let can_send = kb.maps[sel].out_port() != Port::None;
                if ui.add_enabled(can_send, egui::Button::new("Send Monitor State")).on_hover_text("Send every Out row's state to the controller now (its LEDs)").on_disabled_hover_text("Pick an Out-Port first").clicked() {
                    kb.resend_state(Some(sel));
                }
                let last = kb.midi_last.clone().unwrap_or_else(|| if kb.midi_ins.is_empty() { "No MIDI input found".into() } else { format!("MIDI in: {}", kb.midi_ins.join(", ")) });
                ui.label(RichText::new(last).small().color(TEXT_DIM));
            });
        }
        ui.add_space(6.0);
        // HV-085: the live picture of a MIDI controller (any device): one cell per control it
        // sends, lit while used; a click selects that control's row (Learn then assigns it again)
        if kb.maps[sel].is_midi() {
            let cells = crate::rig::picture(&kb.maps[sel].rows);
            if !cells.is_empty() {
                ui.label(RichText::new("Device picture").strong().color(Color32::WHITE));
                ui.label(RichText::new("Use a control on the device: its cell lights. Click a cell to select its row.").small().color(TEXT_DIM));
                let mut pick = None;
                ui.columns(3, |cols| {
                    for (ci, col) in cols.iter_mut().enumerate() {
                        col.label(RichText::new(["Left deck", "Global", "Right deck"][ci]).small().color(TEXT_DIM));
                        col.horizontal_wrapped(|ui| {
                            for c in cells.iter().filter(|c| c.col as usize == ci) {
                                let lit = c.rows.iter().any(|r| kb.midi_seen.get(&(sel, *r)).is_some_and(|&t| time - t < 0.25));
                                let chosen = kb.row.is_some_and(|r| c.rows.contains(&r));
                                let fill = if lit { Color32::from_rgb(0xf0, 0x8c, 0x28) } else if chosen { Color32::from_rgb(0x2a, 0x5a, 0x9a) } else { Color32::from_rgb(0x3a, 0x3a, 0x3a) };
                                if ui.add(egui::Button::new(RichText::new(&c.label).small().color(Color32::WHITE)).fill(fill).min_size(egui::vec2(64.0, 26.0))).clicked() {
                                    pick = c.rows.first().copied();
                                }
                            }
                        });
                    }
                });
                if let Some(r) = pick {
                    kb.row = Some(r);
                }
                ui.add_space(4.0);
            }
        }
        ui.label(RichText::new("Assignment Table").strong().color(Color32::WHITE));
        // HV-085: one MIDI message driving two rows under the same conditions
        for w in crate::rig::midi_clashes(&kb.maps[sel].rows) {
            ui.label(RichText::new(w).small().color(Color32::from_rgb(0xf0, 0xa0, 0x30)));
        }
        // rows in the chosen order (a click on a column header sorts, a second click inverts)
        let m = &kb.maps[sel];
        let mut order: Vec<usize> = (0..m.rows.len()).collect();
        if let Some((col, asc)) = kb.sort {
            order.sort_by(|&a, &b| {
                let o = keyboard::cell(&m.rows[a], col).to_lowercase().cmp(&keyboard::cell(&m.rows[b], col).to_lowercase());
                if asc { o } else { o.reverse() }
            });
        }
        let widths = [118.0, 22.0, 60.0, 50.0, 62.0, 36.0, 36.0, 58.0];
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            for (c, w) in widths.iter().enumerate() {
                let arrow = match kb.sort {
                    Some((sc, true)) if sc == c => " ▲",
                    Some((sc, false)) if sc == c => " ▼",
                    _ => "",
                };
                let (r, resp) = ui.allocate_exact_size(vec2(*w, 16.0), Sense::click());
                ui.painter().rect_filled(r, egui::CornerRadius::ZERO, grey(44));
                ui.painter().text(r.left_center() + vec2(3.0, 0.0), egui::Align2::LEFT_CENTER, format!("{}{arrow}", COLUMNS[c]), font(10.0), grey(200));
                if resp.clicked() {
                    kb.sort = match kb.sort {
                        Some((sc, asc)) if sc == c => Some((c, !asc)),
                        _ => Some((c, true)),
                    };
                }
            }
        });
        let selected_key = kb.row.and_then(|r| m.rows.get(r)).and_then(|a| a.key);
        let selected_midi = kb.row.and_then(|r| m.rows.get(r)).and_then(|a| a.midi);
        let mut click: Option<usize> = None;
        egui::Frame::new().fill(grey(20)).show(ui, |ui| {
            egui::ScrollArea::vertical().id_salt("kb_table").max_height(190.0).min_scrolled_height(190.0).show(ui, |ui| {
                ui.set_min_width(widths.iter().sum::<f32>() + 16.0);
                ui.spacing_mut().item_spacing.y = 1.0;
                for &i in &order {
                    let a = &m.rows[i];
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        // the selected row in yellow, rows with the same key in darker yellow (manual 5547-5550)
                        let fill = if Some(i) == kb.row {
                            Some(Color32::from_rgb(170, 150, 30))
                        } else if (a.key.is_some() && a.key == selected_key) || (a.midi.is_some() && a.midi == selected_midi) {
                            Some(Color32::from_rgb(90, 80, 20))
                        } else if kb.midi_seen.get(&(sel, i)).is_some_and(|&t| time - t < 0.25) {
                            // lit as the controller sends it
                            Some(Color32::from_rgb(70, 92, 30))
                        } else {
                            None
                        };
                        for (c, w) in widths.iter().enumerate() {
                            let (r, resp) = ui.allocate_exact_size(vec2(*w, 15.0), Sense::click());
                            if let Some(f) = fill {
                                ui.painter().rect_filled(r, egui::CornerRadius::ZERO, f);
                            }
                            ui.painter().with_clip_rect(r).text(r.left_center() + vec2(3.0, 0.0), egui::Align2::LEFT_CENTER, keyboard::cell(a, c), font(10.0), if fill.is_some() { Color32::WHITE } else { TEXT });
                            if resp.clicked() {
                                click = Some(i);
                            }
                        }
                    });
                }
            });
        });
        if let Some(i) = click {
            kb.row = Some(i);
        }
        ui.horizontal_wrapped(|ui| {
            ui.menu_button("Add In...", |ui| {
                let mut cats: Vec<&str> = Vec::new();
                for c in keyboard::all().into_iter().filter(|c| !c.out_only()) {
                    let cat = c.info().1;
                    if !cats.contains(&cat) {
                        cats.push(cat);
                    }
                }
                for cat in cats {
                    ui.menu_button(cat, |ui| {
                        egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                            for c in keyboard::all().into_iter().filter(|c| c.info().1 == cat && !c.out_only()) {
                                if ui.button(c.name()).clicked() {
                                    let rows = &mut kb.maps[sel].rows;
                                    rows.push(Assign::new(c));
                                    kb.row = Some(rows.len() - 1);
                                    changed = true;
                                    ui.close();
                                }
                            }
                        });
                    });
                }
            });
            let midi_dev = kb.maps[sel].is_midi();
            ui.add_enabled_ui(midi_dev, |ui| {
                ui.menu_button("Add Out...", |ui| {
                    let mut cats: Vec<&str> = Vec::new();
                    for c in keyboard::all() {
                        let cat = c.info().1;
                        if !cats.contains(&cat) {
                            cats.push(cat);
                        }
                    }
                    for cat in cats {
                        ui.menu_button(cat, |ui| {
                            egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                                for c in keyboard::all().into_iter().filter(|c| c.info().1 == cat) {
                                    if ui.button(c.name()).clicked() {
                                        let rows = &mut kb.maps[sel].rows;
                                        rows.push(Assign::out(c));
                                        kb.row = Some(rows.len() - 1);
                                        changed = true;
                                        ui.close();
                                    }
                                }
                            });
                        });
                    }
                });
            })
            .response
            .on_disabled_hover_text("Out controls send LED states to MIDI controllers; a keyboard has none");
            if ui.add_enabled(kb.row.is_some(), egui::Button::new("Delete")).clicked() {
                if let Some(r) = kb.row.take() {
                    if r < kb.maps[sel].rows.len() {
                        kb.maps[sel].rows.remove(r);
                        changed = true;
                    }
                }
            }
        });
        ui.add_space(6.0);
        ui.label(RichText::new("Device Mapping").strong().color(Color32::WHITE));
        let row = kb.row.filter(|&r| r < kb.maps[sel].rows.len());
        let learn = &mut kb.learn;
        ui.add_enabled_ui(row.is_some(), |ui| {
            ui.horizontal_wrapped(|ui| {
                let resp = ui.add(egui::Button::selectable(*learn, "Learn")).on_hover_text("Learn: press a key (keyboard) or move a control on the MIDI controller to assign it to the selected row. Stays on until clicked again.");
                if resp.clicked() {
                    *learn = !*learn;
                }
                if let Some(r) = row {
                    let midi_dev = kb.maps[sel].is_midi();
                    let a = &mut kb.maps[sel].rows[r];
                    ui.label(RichText::new("Mapped to").color(grey(186)));
                    let shown = a.mapped_text();
                    ui.label(RichText::new(if shown.is_empty() { "-".to_string() } else { shown }).color(Color32::WHITE));
                    if ui.button("Reset").on_hover_text("Delete the key or MIDI assignment").clicked() {
                        a.key = None;
                        a.midi = None;
                        changed = true;
                    }
                    if midi_dev {
                        changed |= midi_src_edit(ui, a);
                    }
                    ui.label(RichText::new("Comment").color(grey(186)));
                    changed |= ui.add(egui::TextEdit::singleline(&mut a.comment).desired_width(150.0)).changed();
                }
            });
        });
        if *learn {
            let txt = if kb.maps[sel].is_midi() {
                "Learn is on: move a control on the MIDI controller (its note or CC goes to the selected row). Click Learn again when done."
            } else {
                "Learn is on: press a key (with Shift / Ctrl / Alt if wanted). Click Learn again when done."
            };
            ui.label(RichText::new(txt).small().color(PRELISTEN));
        }
        ui.add_space(6.0);
        ui.label(RichText::new("Mapping Details").strong().color(Color32::WHITE));
        if let Some(r) = row {
            let a = &mut kb.maps[sel].rows[r];
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Modifier Conditions").color(grey(186)));
                for i in 0..2 {
                    let cur = a.cond[i];
                    let txt = |c: Option<(u8, u8)>| c.map(|(m, _)| format!("M{}", m + 1)).unwrap_or_else(|| "-".into());
                    egui::ComboBox::from_id_salt(("kb_cond", i)).width(44.0).selected_text(txt(cur)).show_ui(ui, |ui| {
                        if ui.selectable_label(cur.is_none(), "-").clicked() {
                            a.cond[i] = None;
                            changed = true;
                        }
                        for m in 0..8u8 {
                            if ui.selectable_label(cur.map(|c| c.0) == Some(m), format!("M{}", m + 1)).clicked() {
                                a.cond[i] = Some((m, cur.map(|c| c.1).unwrap_or(1)));
                                changed = true;
                            }
                        }
                    });
                    if let Some((m, v)) = a.cond[i] {
                        let mut val = v as u32;
                        if ui.add(egui::DragValue::new(&mut val).range(0..=7).prefix("= ")).changed() {
                            a.cond[i] = Some((m, val as u8));
                            changed = true;
                        }
                    }
                }
            });
            let midi_dev = kb.maps[sel].is_midi();
            let a = &mut kb.maps[sel].rows[r];
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Type of Controller").color(grey(186)));
                if a.io == Io::Out {
                    ui.label("LED (Out)");
                } else if midi_dev {
                    egui::ComboBox::from_id_salt("kb_ctype").width(90.0).selected_text(a.ctype.name()).show_ui(ui, |ui| {
                        for t in CTL_TYPES {
                            if ui.selectable_label(a.ctype == t, t.name()).clicked() {
                                a.ctype = t;
                                changed = true;
                            }
                        }
                    });
                } else {
                    ui.label("Button");
                }
                ui.label(RichText::new("Interaction Mode").color(grey(186)));
                match (a.io, a.ctype) {
                    (Io::Out, _) => {
                        ui.label("Output");
                    }
                    (_, CtlType::FaderKnob) => {
                        ui.label("Direct");
                    }
                    (_, CtlType::Encoder) => {
                        egui::ComboBox::from_id_salt("kb_enc").width(70.0).selected_text(a.enc.name()).show_ui(ui, |ui| {
                            for e in ENC_MODES {
                                if ui.selectable_label(a.enc == e, e.name()).clicked() {
                                    a.enc = e;
                                    changed = true;
                                }
                            }
                        });
                    }
                    (_, CtlType::Button) => {
                        egui::ComboBox::from_id_salt("kb_mode").width(70.0).selected_text(a.mode.name()).show_ui(ui, |ui| {
                            for &md in Mode::for_ctl(a.ctl) {
                                if ui.selectable_label(a.mode == md, md.name()).clicked() {
                                    a.mode = md;
                                    changed = true;
                                }
                            }
                        });
                        if a.mode == Mode::Direct || matches!(a.ctl, Ctl::Modifier(_)) {
                            // whole numbers for modifiers and buttons; fractions for a knob or fader target
                            let (max, speed) = match a.ctl.kind() {
                                Kind::Modifier => (7.0, 0.05),
                                Kind::Continuous => (1.0, 0.005),
                                _ => (1.0, 0.05),
                            };
                            let mut v = a.value;
                            let mut dv = egui::DragValue::new(&mut v).range(0.0..=max).speed(speed).prefix("Value ");
                            if a.ctl.kind() != Kind::Continuous {
                                dv = dv.fixed_decimals(0);
                            }
                            if ui.add(dv).changed() {
                                a.value = if a.ctl.kind() == Kind::Continuous { v } else { v.round() };
                                changed = true;
                            }
                        }
                    }
                }
                let relative = a.io == Io::In && (a.ctype == CtlType::Encoder || matches!(a.mode, Mode::Inc | Mode::Dec) && a.ctype == CtlType::Button);
                if relative {
                    ui.label(RichText::new("Rotary Sensitivity").color(grey(186)));
                    changed |= ui.add(egui::DragValue::new(&mut a.sens).range(1.0..=1000.0).speed(1.0).suffix(" %")).changed();
                }
                if a.io == Io::Out || a.ctype != CtlType::Button {
                    changed |= ui.checkbox(&mut a.invert, "Invert").changed();
                }
                // HV-107: a 14-bit fader or knob (MSB on this CC, LSB on the CC 32 above)
                if a.io == Io::In && a.ctype == CtlType::FaderKnob && a.lsb_src().is_some() {
                    changed |= ui.checkbox(&mut a.bits14, "14-bit").on_hover_text("The fader or knob sends 14 bits: its CC is the MSB and the CC 32 above it (same channel) the LSB. 16,384 steps instead of 128.").changed();
                }
                // HV-106: Traktor's "Soft Takeover (Direct mode)"
                if a.io == Io::In && a.ctype == CtlType::FaderKnob {
                    changed |= ui.checkbox(&mut a.soft, "Soft Takeover").on_hover_text("A knob or fader that is not where the parameter is does not make it jump: it takes over once it reaches the value").changed();
                }
                ui.label(RichText::new("Assignment").color(grey(186)));
                egui::ComboBox::from_id_salt("kb_assign").width(96.0).selected_text(a.target.name()).show_ui(ui, |ui| {
                    for &t in keyboard::targets_for(a.ctl) {
                        if ui.selectable_label(a.target == t, t.name()).clicked() {
                            a.target = t;
                            changed = true;
                        }
                    }
                });
            });
        } else {
            ui.label(RichText::new("Select an assignment in the table.").small().color(TEXT_DIM));
        }
        if changed {
            self.kb.save();
        }
    }
}

impl App {
    /// A knob or fader target's value now, 0..1 (`None`: not one, or nothing to show).
    fn ctl_value(&self, c: Ctl, d: usize, eng: &Engine) -> Option<f32> {
        Self::ctl_value_of(c, d, eng)
    }

    /// `ctl_value` without the app (HV-106: Soft Takeover reads it while the mappings are borrowed).
    fn ctl_value_of(c: Ctl, d: usize, eng: &Engine) -> Option<f32> {
        let deck = &eng.decks[d.min(NDECKS - 1)];
        Some(match c {
            Ctl::Volume => deck.volume,
            Ctl::Gain => deck.gain,
            Ctl::EqHigh => deck.eq[0],
            Ctl::EqMid => deck.eq[1],
            Ctl::EqLow => deck.eq[2],
            Ctl::EqMidLow => deck.eq_midlow,
            Ctl::Filter => deck.filter,
            Ctl::Pan => deck.pan,
            Ctl::Tempo => (deck.tempo + 1.0) / 2.0,
            Ctl::Seek => {
                let frames = deck.track.as_ref()?.frames as f64;
                (deck.pos / frames.max(1.0)) as f32
            }
            Ctl::LoopSize => deck.loop_idx as f32 / (LOOP_SIZES.len() - 1) as f32,
            Ctl::LoopRecGain => loop_gain_pos(eng.looprec.gain_db),
            Ctl::FxDryWet if d < eng.fx.count() => x1::fx_value(eng, d, x1::FxParam::DryWet),
            Ctl::FxKnob(i) if d < eng.fx.count() => x1::fx_value(eng, d, x1::FxParam::Knob(i as usize)),
            Ctl::FxEffect(i) => fx_effect_pos(eng, d, i as usize)?,
            Ctl::PpVolume if d < eng.fx.count() => eng.fx.units[d].pp.volume,
            Ctl::PpPattern if d < eng.fx.count() => eng.fx.units[d].pp.pattern_knob(),
            Ctl::PpPitch if d < eng.fx.count() => eng.fx.units[d].pp.pitch,
            Ctl::PpDecay if d < eng.fx.count() => eng.fx.units[d].pp.decay,
            Ctl::Crossfader => (eng.xfader + 1.0) / 2.0,
            Ctl::MasterVolume => eng.master_vol,
            Ctl::MonitorMix => eng.cue_mix,
            Ctl::MonitorVolume => eng.cue_vol,
            Ctl::StemVolume(n) => deck.stem[(n as usize).min(3)].volume,
            Ctl::StemFilter(n) => deck.stem[(n as usize).min(3)].filter,
            Ctl::StemFxAmount(n) => deck.stem[(n as usize).min(3)].fx_send,
            _ => return None,
        })
    }

    /// A knob or fader target set to `v` (0..1); `v` None does nothing.
    fn key_value(&mut self, c: Ctl, d: Option<usize>, v: Option<f32>, eng: &mut Engine) {
        let Some(v) = v.map(|v| v.clamp(0.0, 1.0)) else { return };
        let d = d.unwrap_or(self.lib.focus_deck).min(NDECKS - 1);
        let units = eng.fx.count();
        let deck = &mut eng.decks[d];
        match c {
            Ctl::Volume => deck.volume = v,
            Ctl::Gain => deck.gain = v,
            Ctl::EqHigh => deck.eq[0] = v,
            Ctl::EqMid => deck.eq[1] = v,
            Ctl::EqLow => deck.eq[2] = v,
            Ctl::EqMidLow => deck.eq_midlow = v,
            Ctl::Filter => deck.filter = v,
            Ctl::Pan => deck.pan = v,
            // a synced deck follows the master; its fader does not move it (as the screen's)
            Ctl::Tempo => {
                if !deck.sync {
                    deck.tempo = v * 2.0 - 1.0;
                }
            }
            Ctl::Seek => {
                if let Some(frames) = deck.track.as_ref().map(|t| t.frames as f64) {
                    deck.seek_to(v as f64 * (frames - 1.0).max(0.0));
                }
            }
            Ctl::LoopSize => deck.set_loop_idx((v * (LOOP_SIZES.len() - 1) as f32).round() as usize),
            // a fader on BPM Adjust: a step per STEP of its travel since the last message
            Ctl::BpmAdjust => bpm_adjust(deck, BPM_FADER.with(|f| fader_steps(&mut f.borrow_mut()[d], v))),
            Ctl::LoopRecGain => eng.looprec.gain_db = loop_gain_db(v),
            Ctl::FxDryWet if d < units => x1::apply(&x1::Act::Fx(x1::FxAct::Value { unit: d, param: x1::FxParam::DryWet, v }), eng),
            Ctl::FxKnob(i) if d < units => x1::apply(&x1::Act::Fx(x1::FxAct::Value { unit: d, param: x1::FxParam::Knob(i as usize), v }), eng),
            Ctl::FxEffect(i) => fx_effect_pick(eng, d, i as usize, v),
            Ctl::PpVolume if d < units => eng.fx.units[d].pp.volume = v,
            Ctl::PpPattern if d < units => eng.fx.units[d].pp.set_pattern_knob(v),
            Ctl::PpPitch if d < units => eng.fx.units[d].pp.pitch = v,
            Ctl::PpDecay if d < units => eng.fx.units[d].pp.decay = v,
            Ctl::Crossfader => {
                eng.xf_target = None;
                eng.xfader = v * 2.0 - 1.0;
            }
            Ctl::MasterVolume => eng.master_vol = v,
            Ctl::MonitorMix => eng.cue_mix = v,
            Ctl::MonitorVolume => eng.cue_vol = v,
            Ctl::StemVolume(n) => deck.stem[(n as usize).min(3)].volume = v,
            Ctl::StemFilter(n) => deck.stem[(n as usize).min(3)].filter = v,
            Ctl::StemFxAmount(n) => deck.stem[(n as usize).min(3)].fx_send = v,
            _ => {}
        }
    }

    /// A knob, fader or selector moved by `n` steps (encoders, Inc / Dec).
    fn key_step(&mut self, c: Ctl, d: Option<usize>, n: f32, eng: &mut Engine, ctx: &egui::Context) {
        let dd = d.unwrap_or(self.lib.focus_deck).min(NDECKS - 1);
        if c == Ctl::JogTurn {
            let time = ctx.input(|i| i.time);
            self.jog_turn(dd, n, eng, time);
            return;
        }
        if c.stepped() {
            let k = n.round() as i64;
            if k == 0 {
                return;
            }
            match c {
                Ctl::ListSelect => self.list_step(k, false),
                Ctl::TreeSelect => {
                    for _ in 0..k.unsigned_abs().min(32) {
                        self.browser_cmd(if k > 0 { Br::TreeDown } else { Br::TreeUp }, eng, ctx);
                    }
                }
                Ctl::LoopSize => {
                    eng.decks[dd].loop_size_step(k);
                }
                Ctl::BpmAdjust => bpm_adjust(&mut eng.decks[dd], k),
                Ctl::FxEffect(i) => fx_effect_step(eng, dd, i as usize, k),
                Ctl::PpPattern if dd < eng.fx.count() => {
                    let p = &mut eng.fx.units[dd].pp;
                    p.pattern = (p.pattern as i64 + k).clamp(0, crate::pattern::NPATTERNS as i64 - 1) as u8;
                }
                _ => {}
            }
            return;
        }
        if let Some(cur) = self.ctl_value(c, dd, eng) {
            self.key_value(c, d, Some(cur + n * keyboard::STEP), eng);
        }
    }

    /// What an Out row shows of a control, 0..1 (`None`: nothing to show).
    fn ctl_level(&self, c: Ctl, d: Option<usize>, eng: &Engine) -> Option<f32> {
        let d = d.unwrap_or(self.lib.focus_deck).min(NDECKS - 1);
        if let Some(on) = self.state_of(c, d, eng) {
            return Some(if on { 1.0 } else { 0.0 });
        }
        if c.kind() == Kind::Continuous {
            return self.ctl_value(c, d, eng);
        }
        let deck = &eng.decks[d];
        let lit = match c {
            Ctl::Hotcue(n) | Ctl::DeleteHotcue(n) => deck.hotcue_index((n as usize).min(crate::engine::HOTCUES - 1)).is_some(),
            Ctl::Cue => deck.track.is_some() && !deck.playing,
            Ctl::Cup => deck.cup_held,
            Ctl::Reverse => deck.reverse,
            Ctl::SetMaster => eng.master_deck == Some(d),
            Ctl::PreviewPlay => eng.preview_playing,
            Ctl::Modifier(n) => self.kb.maps.iter().any(|m| m.mods[n as usize] > 0),
            _ => return out_extra(c, d, eng),
        };
        Some(if lit { 1.0 } else { 0.0 })
    }

    /// The MIDI layer (HV-010): started once a Generic MIDI device is set up (no MIDI port is
    /// opened before); messages go through each Generic MIDI device's rows (or to Learn), then the
    /// Out rows send what changed.
    fn midi_frame(&mut self, ctx: &egui::Context, eng: &mut Engine) {
        if !self.kb.midi_started && (self.kb.maps.iter().any(|m| m.is_midi()) || self.kb.guided.is_some()) {
            self.kb.midi_started = true;
            let (tx, rx) = std::sync::mpsc::channel();
            let c = ctx.clone();
            self.kb.midi = midi::Midi::start(tx, Arc::new(move || c.request_repaint()));
            self.kb.midi_rx = Some(rx);
        }
        let evs: Vec<midi::Event> = self.kb.midi_rx.as_ref().map(|rx| rx.try_iter().collect()).unwrap_or_default();
        let learning = self.kb.learn && self.show_settings && self.kb.show_keyboard;
        let mut focus = self.lib.focus_deck.min(NDECKS - 1);
        let time = ctx.input(|i| i.time);
        let mut effects = Vec::new();
        for ev in evs {
            match ev {
                midi::Event::Ports { ins, outs } => {
                    // a device went away: nothing it held may stick; LEDs are sent again
                    if ins != self.kb.midi_ins {
                        for m in self.kb.maps.iter_mut() {
                            effects.extend(m.release_all(focus));
                        }
                    }
                    self.kb.midi_ins = ins;
                    self.kb.midi_outs = outs;
                    self.kb.out_sent.clear();
                    self.kb.sysex_sent.clear();
                }
                midi::Event::Msg { port, src, value, value14 } => {
                    self.kb.midi_last = Some(format!("{port}: {} = {value}", src.text()));
                    // HV-085: the guided set-up takes its device's messages
                    if self.kb.guided.as_mut().is_some_and(|g| g.feed(&port, src, value)) {
                        continue;
                    }
                    // HV-285: the controller editor takes the message for Learn, or lights the control's twin
                    if self.editor_midi(&port, src, time) {
                        continue;
                    }
                    if learning && learn_midi(&mut self.kb, &port, src) {
                        self.kb.save();
                        continue;
                    }
                    let mut acts = Vec::new();
                    for (mi, m) in self.kb.maps.iter_mut().enumerate() {
                        for (ri, a) in m.rows.iter().enumerate() {
                            if a.midi == Some(src) && a.io == Io::In {
                                self.kb.midi_seen.insert((mi, ri), time);
                            }
                        }
                        acts.extend(m.dispatch_midi_cur14(&port, src, value, value14, focus, &|c, d| Self::ctl_value_of(c, d, eng)));
                    }
                    // Deck Focus: Hardware: the focus follows the deck the controller acted on
                    // (not while Learn takes the messages), as the X1's does
                    if let Some(d) = midi_focus_deck(&acts, learning, hw_focus(self.prefs.deck_focus, self.prefs.deck_focus_hw)) {
                        focus = d.min(NDECKS - 1);
                        self.lib.focus_deck = focus;
                    }
                    effects.extend(acts);
                }
            }
        }
        let mut effects = if stalled_frame(&MIDI_LAST_DRAIN, time) { merge_stale(effects) } else { effects };
        // HV-149: while the guide's test-your-controls page is open the controller's commands are held (the controls still light on
        // the page), so a wrong mapping cannot start the music
        if self.rig.open && self.rig.step == crate::firstrun::Step::Controllers.index() {
            effects.clear();
        }
        // while the controller editor is open the controller's commands are held: pressing a control there only lights its twin
        if self.ceditor.is_some() {
            effects.clear();
        }
        if !effects.is_empty() {
            eng.push_switches();
            for e in effects {
                crate::playdiag::from("a MIDI controller", || self.apply_key(e, eng, ctx));
            }
        }
        self.jog_frame(eng, ctx, time);
        self.midi_out(eng);
    }

    /// Out rows: each Generic MIDI device's LEDs from its controls' state, sent when they change.
    fn midi_out(&mut self, eng: &Engine) {
        let focus = self.lib.focus_deck.min(NDECKS - 1);
        // HV-083: a mapping's start-up SysEx, once its named Out port is there (never to All
        // Ports: one device's message is not for the others)
        if let Some(mm) = &self.kb.midi {
            for m in &self.kb.maps {
                let port = m.out_port();
                if m.sysex.is_empty() || !matches!(port, Port::Name(_)) || !self.kb.midi_outs.iter().any(|n| port.matches(n)) {
                    continue;
                }
                if self.kb.sysex_sent.insert(format!("{}|{}", m.name, port.text())) {
                    for x in &m.sysex {
                        mm.send_sysex(&port, x);
                    }
                    crate::health::event("midi", &format!("start-up SysEx sent to {} ({} message(s))", port.text(), m.sysex.len()));
                }
            }
        }
        let mut sends = Vec::new();
        for (mi, m) in self.kb.maps.iter().enumerate() {
            let port = m.out_port();
            if port == Port::None {
                continue;
            }
            for (ri, c, d, src, invert) in m.out_rows(focus) {
                let Some(v) = self.ctl_level(c, d, eng) else { continue };
                let mut b = (v.clamp(0.0, 1.0) * 127.0).round() as u8;
                if invert {
                    b = 127 - b;
                }
                if self.kb.out_sent.get(&(mi, ri)) != Some(&b) {
                    sends.push(((mi, ri), port.clone(), midi::encode(src, b), b));
                }
            }
        }
        for (k, port, msg, b) in sends {
            if let Some(mm) = &self.kb.midi {
                mm.send(&port, msg);
            }
            self.kb.out_sent.insert(k, b);
        }
    }
}

/// A Generic MIDI device's In-Port or Out-Port: All Ports, None or one port (a port not there now
/// stays chosen, marked). True when it changed.
fn port_pick(ui: &mut Ui, id: &str, port: &mut Port, names: &[String]) -> bool {
    let mut changed = false;
    let shown = match &*port {
        Port::Name(n) if !names.contains(n) => format!("{n} (not connected)"),
        p => p.text(),
    };
    egui::ComboBox::from_id_salt(id).width(150.0).selected_text(shown).show_ui(ui, |ui| {
        let mut choices = vec![Port::All, Port::None];
        choices.extend(names.iter().map(|n| Port::Name(n.clone())));
        for c in choices {
            if ui.selectable_label(*port == c, c.text()).clicked() {
                *port = c;
                changed = true;
            }
        }
    });
    changed
}

/// The row's MIDI channel, Note / CC and number, edited by hand. True when it changed.
fn midi_src_edit(ui: &mut Ui, a: &mut Assign) -> bool {
    let mut changed = false;
    let mut src = a.midi.unwrap_or(midi::MidiSrc::cc(0, 0));
    let kinds = [(midi::SrcKind::Note, "Note"), (midi::SrcKind::Cc, "CC"), (midi::SrcKind::PitchBend, "Pitch Bend")];
    let name = kinds.iter().find(|k| k.0 == src.kind).map(|k| k.1).unwrap_or("CC");
    let mut ch = src.ch as u32 + 1;
    changed |= ui.add(egui::DragValue::new(&mut ch).range(1..=16).prefix("Ch ")).changed();
    egui::ComboBox::from_id_salt("kb_srckind").width(64.0).selected_text(name).show_ui(ui, |ui| {
        for (k, n) in kinds {
            if ui.selectable_label(src.kind == k, n).clicked() {
                src.kind = k;
                changed = true;
            }
        }
    });
    let mut num = src.num as u32;
    if src.kind != midi::SrcKind::PitchBend {
        changed |= ui.add(egui::DragValue::new(&mut num).range(0..=127)).changed();
    }
    if changed {
        src.ch = (ch - 1) as u8;
        src.num = if src.kind == midi::SrcKind::PitchBend { 0 } else { num as u8 };
        a.midi = Some(src);
        a.key = None;
    }
    changed
}

/// Learn on a Generic MIDI device: the message's note / CC goes to the selected row (its type
/// guessed from the message: a note is a button, a CC on a knob or fader target a fader).
/// False when it was not for Learn.
fn learn_midi(kb: &mut KbState, port: &str, src: midi::MidiSrc) -> bool {
    let m = kb.sel.min(kb.maps.len().saturating_sub(1));
    let Some(map) = kb.maps.get_mut(m) else { return false };
    let Device::Midi { input, .. } = &map.device else { return false };
    if !input.matches(port) {
        return false;
    }
    let Some(a) = kb.row.and_then(|r| map.rows.get_mut(r)) else { return false };
    learn_into(a, src);
    true
}

/// A learned note / CC into a row.
pub fn learn_into(a: &mut Assign, src: midi::MidiSrc) {
    a.midi = Some(src);
    a.key = None;
    if a.io == Io::In {
        a.ctype = match (src.kind, a.ctl.kind()) {
            (midi::SrcKind::Note, _) => CtlType::Button,
            (_, Kind::Continuous) if a.ctype == CtlType::Encoder => CtlType::Encoder,
            (_, Kind::Continuous) => CtlType::FaderKnob,
            _ => CtlType::Button,
        };
    }
}

/// Step of the FX Dry/Wet and knob Adjust commands (**estimated**).
pub const FX_STEP: f32 = 0.05;
/// Rows of List > Select Page Up / Down (**estimated**).
pub const LIST_PAGE: i64 = 10;

thread_local! {
    /// The last position of a fader on Grid > BPM Adjust, per deck.
    static BPM_FADER: std::cell::RefCell<[Option<f32>; NDECKS]> = const { std::cell::RefCell::new([None; NDECKS]) };
}

/// Grid > BPM Adjust (HV-020): `k` steps of the GRID page's BPM Decrease (-) / Increase (+) on
/// the current tempo zone (nothing with the Analysis Lock on).
pub fn bpm_adjust(deck: &mut crate::engine::Deck, k: i64) {
    let k = k.clamp(-16, 16);
    if k != 0 {
        deck.grid_bpm_step(k as f64);
    }
}

/// Whole `STEP`s an absolute fader moved since `last` (the first message only sets where it is).
pub fn fader_steps(last: &mut Option<f32>, v: f32) -> i64 {
    let Some(l) = *last else {
        *last = Some(v);
        return 0;
    };
    let x = (v - l) / keyboard::STEP;
    let k = (x + x.signum() * 1e-3).trunc() as i64;
    if k != 0 {
        *last = Some(l + k as f32 * keyboard::STEP);
    }
    k
}

/// Preferences > Interface > Deck Focus is Hardware: the controller moves the focus, a click in a
/// deck does not.
pub fn hw_focus(deck_focus: bool, deck_focus_hw: bool) -> bool {
    deck_focus && deck_focus_hw
}

/// Deck Focus: Hardware for a Generic MIDI device, like the X1's (`x1::Mapper::focus_deck`): the
/// deck its rows just acted on, when Deck Focus is Hardware (`hw`) and Learn is not taking the
/// messages. A press, a fader or knob move and an encoder turn count; a button let go, global
/// rows (crossfader, master, browser), FX unit rows and modifiers leave the focus alone.
pub fn midi_focus_deck(effects: &[Effect], learning: bool, hw: bool) -> Option<usize> {
    if learning || !hw {
        return None;
    }
    effects.iter().rev().find_map(|e| {
        let (c, d) = match *e {
            Effect::Release(..) => return None,
            Effect::Set(c, d, _) | Effect::Toggle(c, d) | Effect::Press(c, d) | Effect::Trigger(c, d) | Effect::Value(c, d, _) | Effect::Step(c, d, _) | Effect::Reset(c, d) => (c, d),
        };
        d.filter(|_| c.is_deck() && !c.is_fx())
    })
}

/// Cue > Move current Hotcue BWD (-1) / FWD (+1): the selected cue point moves by the MOVE page's
/// size, as the CUE page's Move Cue buttons (HV-020).
pub fn move_cue(deck: &mut crate::engine::Deck, size: crate::transport::MoveSize, dir: f64) {
    if let Some(i) = deck.sel_cue {
        let step = deck.move_beats(size) * deck.beat_len();
        deck.move_cue(i, dir * step);
    }
}

/// A Grid > command (HV-020): what the GRID page's button does (`taps`: the deck's TAP times).
/// With the Analysis Lock on only the lock itself changes anything.
pub fn grid_cmd(g: Gr, deck: &mut crate::engine::Deck, taps: &mut Vec<f64>, now: f64) {
    match g {
        Gr::SetMarker => deck.grid_set_marker(),
        Gr::DeleteMarker => deck.grid_delete_marker(),
        Gr::MoveMarkerBwd => deck.grid_move(-1.0),
        Gr::MoveMarkerFwd => deck.grid_move(1.0),
        Gr::BpmDouble => deck.grid_scale(2.0),
        Gr::BpmHalf => deck.grid_scale(0.5),
        Gr::BpmTwoThirds => deck.grid_scale(2.0 / 3.0),
        Gr::MoveGridLeft => deck.grid_move_beat(-1.0),
        Gr::MoveGridRight => deck.grid_move_beat(1.0),
        Gr::SetDownbeat => deck.grid_set_downbeat(),
        Gr::ResetBpm => deck.grid_reset_bpm(),
        Gr::Tap => {
            if !deck.grid_locked {
                x1::tap(taps, now, deck);
            }
        }
        Gr::Lock => deck.toggle_grid_lock(),
        Gr::Tick => deck.beat_tick = !deck.beat_tick,
    }
}

/// Deck > Is In Active Loop: a loop is on and the playhead is inside it (not merely a loop active).
pub fn in_active_loop(deck: &crate::engine::Deck) -> bool {
    deck.loop_on && deck.loop_out > deck.loop_in && deck.pos >= deck.loop_in && deck.pos < deck.loop_out
}

/// What an Out row shows of the controls that read the engine alone (0..1; `None`: not one of
/// them). `d` is the deck, or the FX unit for the FX unit controls.
pub fn out_extra(c: Ctl, d: usize, eng: &Engine) -> Option<f32> {
    let deck = &eng.decks[d.min(NDECKS - 1)];
    let lr = &eng.looprec;
    let on = match c {
        Ctl::LoopInside => in_active_loop(deck),
        Ctl::DeckLoaded => deck.track.is_some(),
        Ctl::DeckLevel => return Some(deck.meter.clamp(0.0, 1.0)),
        Ctl::MasterLevel => return Some(eng.master_meter[0].max(eng.master_meter[1]).clamp(0.0, 1.0)),
        Ctl::KeyLockPreserve => deck.keylock,
        // the same lamps as the X1's LOOP buttons
        Ctl::LoopSet | Ctl::LoopIn | Ctl::LoopOut => deck.loop_on,
        Ctl::TempoBendDown => deck.bend < 0.0,
        Ctl::TempoBendUp => deck.bend > 0.0,
        Ctl::AutoXfadeLeft => eng.xf_target == Some(-1.0),
        Ctl::AutoXfadeRight => eng.xf_target == Some(1.0),
        Ctl::ClockBendDown => eng.clock_bend < 0.0,
        Ctl::ClockBendUp => eng.clock_bend > 0.0,
        Ctl::ClockMaster => eng.master_deck.is_none(),
        Ctl::FxButton(i) => {
            let i = (i as usize).min(2);
            let u = eng.fx.units.get(d).filter(|_| d < eng.fx.count())?;
            match u.mode {
                crate::fx::FxMode::Group => u.slot_on[i],
                crate::fx::FxMode::Single => u.b[i] && !u.kinds[0].momentary(i),
                crate::fx::FxMode::PatternPlayer => i == 0 && u.pp.ducking,
            }
        }
        Ctl::LoopRecRecord => lr.state == crate::looprec::State::Recording || lr.overdub,
        Ctl::LoopRecPlay => lr.playing,
        Ctl::LoopRecDelete => lr.state != crate::looprec::State::Empty,
        Ctl::LoopRecUndo => lr.has_undo || lr.has_redo,
        _ => return None,
    };
    Some(if on { 1.0 } else { 0.0 })
}

/// The slot an Effect Selector row drives: Group mode the slot of its number, Single mode the one effect.
fn fx_effect_slot(eng: &Engine, unit: usize, slot: usize) -> Option<usize> {
    let u = eng.fx.units.get(unit).filter(|_| unit < eng.fx.count())?;
    Some(if u.mode == crate::fx::FxMode::Group { slot.min(2) } else { 0 })
}

/// Where the slot's effect sits in the FX Pre-Selection, 0 = first, 1 = last (an effect outside the
/// Pre-Selection counts as the first).
pub fn fx_effect_pos(eng: &Engine, unit: usize, slot: usize) -> Option<f32> {
    let s = fx_effect_slot(eng, unit, slot)?;
    let n = eng.fx.presel.len();
    let i = eng.fx.presel.iter().position(|&k| k == eng.fx.units[unit].kinds[s]).unwrap_or(0);
    Some(if n > 1 { i as f32 / (n - 1) as f32 } else { 0.0 })
}

/// A direct pick: `v` 0..1 over the FX Pre-Selection (an Effect Selector fader, knob or Direct value).
pub fn fx_effect_pick(eng: &mut Engine, unit: usize, slot: usize, v: f32) {
    let (Some(s), n) = (fx_effect_slot(eng, unit, slot), eng.fx.presel.len()) else { return };
    if n == 0 {
        return;
    }
    let i = (v.clamp(0.0, 1.0) * (n - 1) as f32).round() as usize;
    let k = eng.fx.presel[i.min(n - 1)];
    eng.fx.select(unit, s, k);
}

/// An Effect Selector moved by `k` effects of the FX Pre-Selection (an encoder, Inc / Dec), wrapping.
pub fn fx_effect_step(eng: &mut Engine, unit: usize, slot: usize, k: i64) {
    let Some(s) = fx_effect_slot(eng, unit, slot) else { return };
    let n = eng.fx.presel.len() as i64;
    if n == 0 {
        return;
    }
    let cur = eng.fx.presel.iter().position(|&x| x == eng.fx.units[unit].kinds[s]);
    let i = match cur {
        Some(c) => (c as i64 + k).rem_euclid(n),
        None => if k > 0 { (k - 1).rem_euclid(n) } else { (n + k).rem_euclid(n) },
    };
    let kind = eng.fx.presel[i as usize];
    eng.fx.select(unit, s, kind);
}

/// The effect before the slot's one in the FX Pre-Selection (the last before the start or when it
/// is not there).
pub fn prev_effect(presel: &[crate::fx::FxKind], cur: crate::fx::FxKind) -> Option<crate::fx::FxKind> {
    let n = presel.len();
    if n == 0 {
        return None;
    }
    Some(match presel.iter().position(|&k| k == cur) {
        Some(i) => presel[(i + n - 1) % n],
        None => presel[n - 1],
    })
}

/// The cursor moved by `step` rows in a list of `n` (`None`: nothing selected yet: the first row).
pub fn list_pos(cur: Option<usize>, step: i64, n: usize) -> Option<usize> {
    if n == 0 {
        return None;
    }
    Some(match cur {
        Some(p) => (p as i64 + step).clamp(0, n as i64 - 1) as usize,
        None if step < 0 => n - 1,
        None => 0,
    })
}

/// The Browser Tree's rows for the Tree commands, as the tree draws them: the item and its expand
/// key (HV-054).
pub fn tree_views(items: &[crate::ui_browser::TItem]) -> Vec<(View, Option<String>)> {
    items.iter().map(|t| (t.view.clone(), t.exp.clone())).collect()
}

/// Tree > Select Up / Down from `cur`: the row `step` rows on (a view the tree does not show:
/// the first or last row).
pub fn tree_step(rows: &[(View, Option<String>)], cur: &View, step: i64) -> Option<View> {
    let p = rows.iter().position(|r| r.0 == *cur);
    list_pos(p, step, rows.len()).map(|i| rows[i].0.clone())
}

impl App {
    /// List > Select Up / Down / Page / Top / Bottom (`extend`: Select Extend, as Shift+click).
    pub(crate) fn list_step(&mut self, step: i64, extend: bool) {
        let n = self.vis.len();
        let cur = self.selected.and_then(|s| self.vis.iter().position(|&x| x == s));
        let Some(np) = list_pos(cur, step, n) else { return };
        self.select_row(np, extend);
    }
    pub(crate) fn select_row(&mut self, pos: usize, extend: bool) {
        let Some(&i) = self.vis.get(pos) else { return };
        match (extend, self.lib.anchor) {
            (true, Some(a)) => {
                let (lo, hi) = (a.min(pos), a.max(pos).min(self.vis.len() - 1));
                self.lib.sel = self.vis[lo..=hi].iter().copied().collect();
            }
            _ => {
                self.lib.sel = [i].into_iter().collect();
                self.lib.anchor = Some(pos);
            }
        }
        self.selected = Some(i);
        // every keyboard / controller move (step, page, top, bottom) keeps the row in view (HV-065)
        self.follow_sel = true;
    }

    /// The playlist, folder or Smartlist selected in the tree.
    fn tree_node(&self) -> Option<(u64, crate::collection::NodeKind, String)> {
        let View::Node(id) = self.view else { return None };
        let n = self.lib.tree.find(id)?;
        Some((id, n.kind.clone(), n.name.clone()))
    }

    /// A browser command (HV-054): what the matching menu item or button does.
    fn browser_cmd(&mut self, b: Br, eng: &mut Engine, ctx: &egui::Context) {
        use crate::collection::NodeKind;
        use crate::ui_dialogs::{Confirm, FileReq, NameAction};
        let sel = self.selection();
        let view = self.view.clone();
        match b {
            Br::PageUp => self.list_step(-LIST_PAGE, false),
            Br::PageDown => self.list_step(LIST_PAGE, false),
            Br::Top => self.select_row(0, false),
            Br::Bottom => self.select_row(self.vis.len().saturating_sub(1), false),
            Br::All => self.lib.sel = self.vis.iter().copied().collect(),
            Br::ExtendUp => self.list_step(-1, true),
            Br::ExtendDown => self.list_step(1, true),
            Br::Edit => self.open_edit(sel),
            Br::Analyze => self.open_analyze(sel),
            Br::Relocate => {
                let files: Vec<usize> = sel.into_iter().filter(|&i| self.entries[i].source == crate::library::Source::File).collect();
                if !files.is_empty() {
                    self.lib.dlg.file_req = Some(FileReq::Relocate(files));
                }
            }
            Br::Delete if self.current_playlist().is_some() => self.delete_from_playlist(),
            Br::Delete | Br::DeleteFromCollection => {
                let t: Vec<usize> = sel.into_iter().filter(|&i| self.entries[i].in_collection).collect();
                self.open_delete(t, false);
            }
            Br::DeleteFromPlaylist => {
                if self.current_playlist().is_some() {
                    self.delete_from_playlist();
                }
            }
            Br::ResetPlayed => self.reset_played(&sel),
            Br::LockOn => self.set_lock(&sel, true),
            Br::LockOff => self.set_lock(&sel, false),
            Br::ShowInExplorer => {
                if let Some(&i) = sel.first().filter(|&&i| self.entries[i].path.is_some()) {
                    self.show_in_explorer(i);
                }
            }
            Br::SearchInPlaylists => {
                if !sel.is_empty() {
                    self.search_in_playlists(&sel);
                }
            }
            Br::CheckConsistency => {
                self.check_files();
                self.lib.dlg.consistency_pending = true;
            }
            Br::AppendPrep => self.prep_append(&sel),
            Br::AddNextPrep => self.prep_add_next(&sel),
            Br::ImportToCollection => {
                let outside: Vec<usize> = sel.into_iter().filter(|&i| !self.entries[i].in_collection).collect();
                for &i in &outside {
                    self.ensure_in_collection(i);
                    if let Some(p) = self.entries[i].path.clone() {
                        self.read_tags_later(p);
                    }
                }
                if !outside.is_empty() {
                    self.message = format!("Added {} tracks to the Track Collection.", outside.len());
                }
            }
            Br::RestoreAutoGain => self.restore_autogain(&sel, eng),
            Br::PreviewLoad => {
                if let Some(&i) = sel.first() {
                    self.start_preview(i, false, eng);
                }
            }
            Br::Export | Br::SaveWebpage => {
                let name = match &view {
                    View::Collection | View::AllTracks => "$COLLECTION".to_string(),
                    v => self.view_name(v),
                };
                let t = self.view_tracks(&view);
                if b == Br::Export {
                    self.open_export(&name, t);
                } else {
                    let title = if name == "$COLLECTION" { "Track Collection".to_string() } else { name };
                    self.open_webpage(&title, t);
                }
            }
            Br::TreeUp | Br::TreeDown => {
                let rows = tree_views(&self.build_tree());
                let step = if b == Br::TreeDown { 1 } else { -1 };
                if let Some(v) = tree_step(&rows, &view, step) {
                    self.set_view(v);
                }
            }
            Br::Expand | Br::Collapse | Br::ExpandCollapse => {
                let rows = tree_views(&self.build_tree());
                if let Some(k) = rows.iter().find(|r| r.0 == view).and_then(|r| r.1.clone()) {
                    let open = self.lib.expanded.contains(&k);
                    let want = match b {
                        Br::Expand => true,
                        Br::Collapse => false,
                        _ => !open,
                    };
                    // as a click on the tree's triangle
                    if want != open {
                        self.toggle_expand(&k);
                    }
                }
            }
            Br::CreatePlaylist | Br::CreateFolder | Br::CreateSmartlist => {
                // inside the selected folder, as the folder's menu does
                let parent = match self.tree_node() {
                    Some((id, NodeKind::Folder(_), _)) => Some(id),
                    _ => None,
                };
                match b {
                    Br::CreatePlaylist => {
                        let n = self.lib.tree.unique_name("New Playlist");
                        self.open_name("Create Playlist", &n, NameAction::CreatePlaylist { parent, tracks: Vec::new() });
                    }
                    Br::CreateFolder => {
                        let n = self.lib.tree.unique_name("New Folder");
                        self.open_name("Create Folder", &n, NameAction::CreateFolder { parent });
                    }
                    _ => self.open_smart(None, parent),
                }
            }
            Br::DeletePlaylist => match self.tree_node() {
                Some((id, NodeKind::Playlist(_), name)) => self.ask(&format!("Delete the playlist \"{name}\"? (Its tracks stay in the Track Collection.)"), Confirm::DeleteNode(id)),
                Some((id, NodeKind::Folder(_), name)) => self.ask(&format!("Delete the folder \"{name}\" and every playlist in it?"), Confirm::DeleteNode(id)),
                Some((id, NodeKind::Smart(_), name)) => self.ask(&format!("Delete the Smartlist \"{name}\"?"), Confirm::DeleteNode(id)),
                None => {}
            },
            Br::RenamePlaylist => {
                if let Some((id, kind, name)) = self.tree_node() {
                    match kind {
                        NodeKind::Smart(_) => self.open_smart(Some(id), None),
                        NodeKind::Folder(_) => self.open_name("Rename Folder", &name, NameAction::Rename(id)),
                        NodeKind::Playlist(_) => self.open_name("Rename Playlist", &name, NameAction::Rename(id)),
                    }
                }
            }
            Br::DuplicatePlaylist => {
                if let Some((id, kind @ (NodeKind::Playlist(_) | NodeKind::Smart(_)), name)) = self.tree_node() {
                    let parent = self.lib.tree.parent_of(id);
                    let n = self.lib.tree.unique_name(&name);
                    self.lib.tree.add(parent, &n, kind);
                    self.mark_dirty();
                }
            }
            Br::ClearPlaylist => {
                if let Some((id, NodeKind::Playlist(items), name)) = self.tree_node() {
                    self.ask(&format!("Remove all {} tracks from \"{name}\"? (The files stay on your computer.)", items.len()), Confirm::ClearPlaylist(id));
                }
            }
            Br::Consolidate => {
                if let Some((id, NodeKind::Playlist(_), _)) = self.tree_node() {
                    self.consolidate(id);
                }
            }
            Br::RemoveDuplicates => {
                if let Some((id, NodeKind::Playlist(_), name)) = self.tree_node() {
                    let n = self.lib.tree.items_mut(id).map(crate::collection::remove_duplicates).unwrap_or(0);
                    self.mark_dirty();
                    self.message = format!("Removed {n} double entries from \"{name}\".");
                }
            }
            Br::SetPrep => {
                if let Some((id, NodeKind::Playlist(_), _)) = self.tree_node() {
                    self.lib.tree.prep = Some(id);
                    self.mark_dirty();
                }
            }
            Br::SaveCollection => {
                if self.save_library() {
                    self.message = "Collection saved.".into();
                }
            }
            Br::ImportMusicFolders => {
                let d = self.lib.prefs.music_folders.clone();
                self.import_folders(d, ctx);
            }
            Br::ShowCollection => self.set_view(View::Collection),
            Br::ShowPlaylists => self.set_view(View::Playlists),
            Br::ShowExplorer => self.set_view(View::Explorer),
            Br::ShowHistory => self.set_view(View::History),
            Br::ShowPrep => {
                if let Some(id) = self.lib.tree.prep {
                    self.set_view(View::Node(id));
                }
            }
            Br::SearchCollection => {
                if !self.search.trim().is_empty() {
                    let s = self.search.clone();
                    self.set_view(View::AllTracks);
                    self.search = s;
                }
            }
            Br::Search => self.lib.ui.search_focus = true,
            Br::ClearSearch => self.search.clear(),
        }
    }
}

// ---- header state: MIDI activity and controller connection ----------------------------------------
//
// The header's MIDI icon flashes on incoming MIDI and its controller icon shows whether the two
// Kontrol X1 MK1 are there. The MIDI thread (midi.rs) calls `Hub::midi_ping` on every message it
// reads; the controller icon follows a
// `ControllerSource`. Today that is `UsbPresence` (are the X1s plugged in); the X1 module replaces
// it through `Hub::set_x1_source` with a source that reports what it really drives.

use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Native Instruments USB vendor id and the Kontrol X1 MK1's product id.
pub const X1_VID: u16 = 0x17CC;
pub const X1_PID: u16 = 0x2305;
/// Two X1s are used.
pub const X1_EXPECTED: usize = 2;
/// The MIDI icon stays lit this long after a message (**estimated**).
pub const MIDI_FLASH: Duration = Duration::from_millis(150);
/// How often the USB and MIDI device lists are read, off the UI thread.
const PROBE_EVERY: Duration = Duration::from_secs(2);

/// Connection of a controller set: all of it, part of it or none of it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LinkState {
    Disconnected,
    /// Some but not all of the expected devices (one X1 dropped).
    Partial,
    Connected,
}

pub fn link_state(present: usize, expected: usize) -> LinkState {
    if present == 0 || expected == 0 {
        LinkState::Disconnected
    } else if present < expected {
        LinkState::Partial
    } else {
        LinkState::Connected
    }
}

/// What a controller module tells the header.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ControllerReport {
    pub name: String,
    pub present: usize,
    pub expected: usize,
    /// Tooltip line about the state (e.g. "found on USB, not driven yet").
    pub detail: String,
}

impl ControllerReport {
    pub fn state(&self) -> LinkState {
        link_state(self.present, self.expected)
    }
    /// "2 of 2", for the tooltip.
    pub fn count_text(&self) -> String {
        format!("{} of {}", self.present.min(self.expected), self.expected)
    }
}

/// A controller module (the coming Kontrol X1 module) reports its state through this.
pub trait ControllerSource: Send + Sync {
    fn report(&self) -> ControllerReport;
}

/// The X1 pair seen from the USB bus only: the count a background thread keeps up to date.
#[derive(Default)]
pub struct UsbPresence {
    count: AtomicUsize,
}

impl UsbPresence {
    pub fn set_count(&self, n: usize) {
        self.count.store(n, Ordering::Relaxed);
    }
}

impl ControllerSource for UsbPresence {
    fn report(&self) -> ControllerReport {
        ControllerReport {
            name: "Controllers".into(),
            present: self.count.load(Ordering::Relaxed),
            expected: X1_EXPECTED,
            detail: "found on USB; the controller module is starting".into(),
        }
    }
}

/// Milliseconds the MIDI flash has left, or `None` when it is not lit. Times are on one clock;
/// a `last_ms` of 0 means no message yet.
pub fn flash_left_ms(last_ms: u64, now_ms: u64) -> Option<u64> {
    let len = MIDI_FLASH.as_millis() as u64;
    if last_ms == 0 || now_ms < last_ms {
        return None;
    }
    let age = now_ms - last_ms;
    (age < len).then(|| len - age)
}

/// Everything the header draws for MIDI and controllers, one snapshot per frame.
pub struct HeaderStatus {
    pub midi_devices: Vec<String>,
    /// The MIDI icon is flashing; repaint after this many ms to turn it off.
    pub midi_flash_ms: Option<u64>,
    pub x1: ControllerReport,
}

pub struct Hub {
    start: Instant,
    last_midi_ms: AtomicU64,
    midi_devices: Arc<Mutex<Vec<String>>>,
    x1: Mutex<Arc<dyn ControllerSource>>,
}

impl Hub {
    fn new(x1: Arc<dyn ControllerSource>) -> Hub {
        Hub { start: Instant::now(), last_midi_ms: AtomicU64::new(0), midi_devices: Arc::new(Mutex::new(Vec::new())), x1: Mutex::new(x1) }
    }

    /// The program's hub; the first call starts the probe thread.
    pub fn global() -> &'static Hub {
        static HUB: OnceLock<Hub> = OnceLock::new();
        HUB.get_or_init(|| {
            let usb = Arc::new(UsbPresence::default());
            let hub = Hub::new(usb.clone());
            let midi = hub.midi_devices.clone();
            let _ = std::thread::Builder::new().name("usb-probe".into()).spawn(move || {
                loop {
                    if let Some(n) = crate::sys::usb_device_count(X1_VID, X1_PID) {
                        usb.set_count(n);
                    }
                    *midi.lock().unwrap() = crate::sys::midi_in_names();
                    std::thread::sleep(PROBE_EVERY);
                }
            });
            hub
        })
    }

    /// The X1 module reports through its own source from now on.
    pub fn set_x1_source(&self, s: Arc<dyn ControllerSource>) {
        *self.x1.lock().unwrap() = s;
    }

    /// A MIDI message arrived (called by the MIDI thread, midi.rs).
    pub fn midi_ping(&self) {
        self.last_midi_ms.store(self.now_ms(), Ordering::Relaxed);
    }

    fn now_ms(&self) -> u64 {
        // +1: 0 means "no message yet"
        self.start.elapsed().as_millis() as u64 + 1
    }

    pub fn status(&self) -> HeaderStatus {
        HeaderStatus {
            midi_devices: self.midi_devices.lock().unwrap().clone(),
            midi_flash_ms: flash_left_ms(self.last_midi_ms.load(Ordering::Relaxed), self.now_ms()),
            x1: self.x1.lock().unwrap().report(),
        }
    }
}

// ---------------------------------------------------------------- HV-140: a stalled frame's queued controller events

/// A frame that comes later than this after the one before drained events that waited that long.
const STALE_S: f64 = 0.1;

thread_local! {
    static MIDI_LAST_DRAIN: std::cell::Cell<f64> = const { std::cell::Cell::new(f64::NEG_INFINITY) };
    static X1_LAST_DRAIN: std::cell::Cell<f64> = const { std::cell::Cell::new(f64::NEG_INFINITY) };
}

/// Notes this frame's time and says whether the frame before was more than `STALE_S` ago (the UI stalled, so what
/// the controller sent meanwhile is old).
fn stalled_frame(last: &'static std::thread::LocalKey<std::cell::Cell<f64>>, time: f64) -> bool {
    last.with(|l| {
        let was = l.replace(time);
        was.is_finite() && time - was > STALE_S
    })
}

/// Merges what a controller queued during a stall: runs of encoder / jog deltas (`Step`) of one control become one
/// summed delta, and of absolute controls (`Value`) only the newest value is kept. Button presses, toggles and
/// every other effect stay, in order, and end a run: a delta is never moved across one.
pub fn merge_stale(effects: Vec<Effect>) -> Vec<Effect> {
    let mut out: Vec<Effect> = Vec::with_capacity(effects.len());
    // where this run starts in `out`
    let mut run = 0usize;
    for e in effects {
        match e {
            Effect::Step(c, d, n) => {
                if let Some(Effect::Step(_, _, m)) = out[run..].iter_mut().find(|x| matches!(x, Effect::Step(c2, d2, _) if *c2 == c && *d2 == d)) {
                    *m += n;
                } else {
                    out.push(Effect::Step(c, d, n));
                }
            }
            Effect::Value(c, d, v) => {
                out.retain_with_run(run, |x| !matches!(x, Effect::Value(c2, d2, _) | Effect::Step(c2, d2, _) if *c2 == c && *d2 == d));
                out.push(Effect::Value(c, d, v));
            }
            other => {
                out.push(other);
                run = out.len();
            }
        }
    }
    out
}

trait RetainFrom {
    fn retain_with_run(&mut self, from: usize, keep: impl Fn(&Effect) -> bool);
}

impl RetainFrom for Vec<Effect> {
    fn retain_with_run(&mut self, from: usize, keep: impl Fn(&Effect) -> bool) {
        let tail: Vec<Effect> = self.drain(from..).filter(|x| keep(x)).collect();
        self.extend(tail);
    }
}

/// The same for the X1's actions: only `Act::Key` steps and values merge.
fn merge_stale_acts(acts: Vec<x1::Act>) -> Vec<x1::Act> {
    let mut out = Vec::with_capacity(acts.len());
    let mut run: Vec<Effect> = Vec::new();
    for a in acts {
        match a {
            x1::Act::Key(e @ (Effect::Step(..) | Effect::Value(..))) => run.push(e),
            other => {
                out.extend(merge_stale(std::mem::take(&mut run)).into_iter().map(x1::Act::Key));
                out.push(other);
            }
        }
    }
    out.extend(merge_stale(run).into_iter().map(x1::Act::Key));
    out
}

/// The Loop Recorder's LOOP GAIN dial: -18..+18 dB over the knob's 0..1, 0.5 = 0 dB (unity); the middle snaps to unity.
pub fn loop_gain_db(v: f32) -> f32 {
    let db = v.clamp(0.0, 1.0) * 36.0 - 18.0;
    if db.abs() < 0.3 { 0.0 } else { db }
}

pub fn loop_gain_pos(db: f32) -> f32 {
    ((db.clamp(-18.0, 18.0) + 18.0) / 36.0).clamp(0.0, 1.0)
}

#[cfg(test)]
mod header_state_tests {
    use super::*;

    struct Fake(usize);
    impl ControllerSource for Fake {
        fn report(&self) -> ControllerReport {
            ControllerReport { name: "fake".into(), present: self.0, expected: 2, detail: String::new() }
        }
    }

    #[test]
    fn deck_focus_hardware_follows_the_half_last_used() {
        // HV-020 group 6: Hardware moves the focus with the X1, Software and None do not
        assert!(hw_focus(true, true));
        assert!(!hw_focus(true, false));
        assert!(!hw_focus(false, false));
        assert!(!hw_focus(false, true));
        let m = x1::Mapper::new([2, 1]);
        use x1::{Button, Encoder, Input, Knob, Tb, LEFT, RIGHT};
        assert_eq!(m.focus_deck(Input::Button(Button::Transport(LEFT, Tb::Play), true)), Some(2));
        assert_eq!(m.focus_deck(Input::Button(Button::Transport(RIGHT, Tb::Cue), true)), Some(1));
        assert_eq!(m.focus_deck(Input::Encoder(Encoder::Browse(RIGHT), 1)), Some(1));
        assert_eq!(m.focus_deck(Input::Encoder(Encoder::Loop(LEFT), -1)), Some(2));
        assert_eq!(m.focus_deck(Input::Button(Button::Transport(RIGHT, Tb::Cue), false)), None, "a release");
        assert_eq!(m.focus_deck(Input::Button(Button::Shift, true)), None, "layer key");
        assert_eq!(m.focus_deck(Input::Button(Button::Hotcue, true)), None, "layer key");
        assert_eq!(m.focus_deck(Input::Knob(Knob::DryWet(RIGHT), 0.5)), None, "FX knob");
    }

    #[test]
    fn deck_focus_hardware_follows_the_deck_a_midi_row_acts_on() {
        use crate::keyboard::Target;
        use crate::midi::MidiSrc;
        let row = |ctl: Ctl, src: MidiSrc, target: Target, ctype: CtlType| {
            let mut a = Assign::new(ctl);
            a.midi = Some(src);
            a.target = target;
            a.ctype = ctype;
            a
        };
        let mut m = Mapping::generic_midi();
        m.rows = vec![
            row(Ctl::PlayPause, MidiSrc::note(0, 36), Target::Deck(2), CtlType::Button),
            row(Ctl::Volume, MidiSrc::cc(0, 7), Target::Deck(3), CtlType::FaderKnob),
            row(Ctl::Cue, MidiSrc::note(0, 37), Target::Deck(1), CtlType::Button),
            row(Ctl::Crossfader, MidiSrc::cc(0, 8), Target::Deck(1), CtlType::FaderKnob),
            row(Ctl::FxDryWet, MidiSrc::cc(0, 9), Target::FxUnit(1), CtlType::FaderKnob),
            row(Ctl::PlayPause, MidiSrc::note(0, 38), Target::DeviceTarget, CtlType::Button),
        ];
        let p = "Launch Control";
        // Deck Focus Software / None, or Learn on: the focus stays
        let press = m.dispatch_midi(p, MidiSrc::note(0, 36), 127, 0);
        assert_eq!(midi_focus_deck(&press, false, false), None);
        assert_eq!(midi_focus_deck(&press, true, true), None, "Learn");
        assert_eq!(midi_focus_deck(&press, false, true), Some(2));
        m.dispatch_midi(p, MidiSrc::note(0, 36), 0, 0);
        let midi_focus_deck = |e: &[Effect]| midi_focus_deck(e, false, true);
        // a deck row: to its deck (a press, a fader move)
        assert_eq!(midi_focus_deck(&m.dispatch_midi(p, MidiSrc::note(0, 36), 127, 0)), Some(2));
        assert_eq!(midi_focus_deck(&m.dispatch_midi(p, MidiSrc::cc(0, 7), 90, 0)), Some(3));
        // a button let go does not move it
        assert_eq!(midi_focus_deck(&m.dispatch_midi(p, MidiSrc::note(0, 37), 127, 0)), Some(1));
        assert_eq!(midi_focus_deck(&m.dispatch_midi(p, MidiSrc::note(0, 37), 0, 0)), None, "a release");
        // global and FX unit rows leave the focus alone
        assert_eq!(midi_focus_deck(&m.dispatch_midi(p, MidiSrc::cc(0, 8), 64, 0)), None, "crossfader");
        assert_eq!(midi_focus_deck(&m.dispatch_midi(p, MidiSrc::cc(0, 9), 64, 0)), None, "FX unit");
        // a Device Target row on the focus deck keeps it there
        assert_eq!(midi_focus_deck(&m.dispatch_midi(p, MidiSrc::note(0, 38), 127, 3)), Some(3));
    }

    #[test]
    fn list_and_tree_steps() {
        // HV-054: List > Select Up / Down / Page / Top / Bottom
        assert_eq!(list_pos(None, 1, 0), None);
        assert_eq!(list_pos(None, 1, 5), Some(0));
        assert_eq!(list_pos(None, -1, 5), Some(4));
        assert_eq!(list_pos(Some(2), LIST_PAGE, 5), Some(4));
        assert_eq!(list_pos(Some(2), -LIST_PAGE, 5), Some(0));
        assert_eq!(list_pos(Some(2), 1, 5), Some(3));
        // Tree > Select Up / Down walk the tree exactly as it is drawn (its open folders, the tag
        // groups' members, the Explorer's folders, the archive, iTunes' playlists)
        use crate::collection::{NodeKind, Playlists};
        use crate::ui_browser::{TreeSrc, tree_items};
        use std::path::PathBuf;
        let mut t = Playlists::default();
        let f = t.add(None, "Sets", NodeKind::Folder(Vec::new()));
        let inner = t.add(Some(f), "Friday", NodeKind::Playlist(Vec::new()));
        let groups: [Vec<String>; 4] = [vec!["Adam".into(), "Bea".into()], Vec::new(), Vec::new(), vec!["House".into()]];
        let (music, drives, archive) = (vec![PathBuf::from("M:/Music")], vec![PathBuf::from("D:/")], vec![PathBuf::from("a/history.nml")]);
        let itunes = vec!["Party".to_string()];
        let rows = |ex: &HashSet<String>| {
            let src = TreeSrc { expanded: ex, tree: &t, groups: &groups, music_folders: &music, drives: &drives, archive: &archive, itunes: &itunes };
            // a folder holds one sub-folder, "Sub"
            tree_views(&tree_items(&src, &mut |p| vec![p.join("Sub")]))
        };
        let views = |ex: &HashSet<String>| rows(ex).into_iter().map(|r| r.0).collect::<Vec<View>>();
        let mut ex = HashSet::new();
        assert_eq!(views(&ex), vec![View::Collection, View::Playlists, View::Link(0), View::Explorer, View::Recordings, View::ITunes, View::History]);
        ex.insert("playlists".into());
        assert_eq!(views(&ex)[1..3], [View::Playlists, View::Node(f)]);
        assert!(!views(&ex).contains(&View::Node(inner)));
        ex.insert(format!("node:{f}"));
        assert_eq!(views(&ex)[1..4], [View::Playlists, View::Node(f), View::Node(inner)]);
        assert_eq!(rows(&ex)[2].1.as_deref(), Some(format!("node:{f}").as_str()));
        ex.insert("collection".into());
        ex.insert("artists".into());
        ex.insert("genres".into());
        assert_eq!(views(&ex)[..7], [View::Collection, View::AllTracks, View::RemixSets, View::Loops, View::Artists, View::Artist("Adam".into()), View::Artist("Bea".into())]);
        assert!(views(&ex).contains(&View::Genre("House".into())));
        // the Explorer: Music Folders and its folders, the drives, the archive
        ex.insert("explorer".into());
        ex.insert("musicfolders".into());
        ex.insert("archive".into());
        ex.insert("itunes".into());
        ex.insert(format!("dir:{}", PathBuf::from("D:/").to_string_lossy()));
        let v = views(&ex);
        let at = |x: &View| v.iter().position(|y| y == x).unwrap();
        let e = at(&View::Explorer);
        assert_eq!(v[e + 1..e + 3], [View::MusicFolders, View::Dir(PathBuf::from("M:/Music"))]);
        assert_eq!(v[at(&View::Dir(PathBuf::from("D:/"))) + 1], View::Dir(PathBuf::from("D:/").join("Sub")));
        assert_eq!(v[at(&View::Archive) + 1], View::ArchiveFile(PathBuf::from("a/history.nml")));
        assert_eq!(v[at(&View::ITunes) + 1], View::ITunesList(0));
        // stepping: from a tag member down to the next, from the last row nowhere further
        let r = rows(&ex);
        assert_eq!(tree_step(&r, &View::Artist("Adam".into()), 1), Some(View::Artist("Bea".into())));
        assert_eq!(tree_step(&r, &View::ITunesList(0), 1), Some(View::History));
        assert_eq!(tree_step(&r, &View::History, 1), Some(View::History), "the last row stays");
        assert_eq!(tree_step(&r, &View::Collection, -1), Some(View::Collection));
        // FX Effect Selector Previous
        use crate::fx::FxKind;
        let p = [FxKind::Delay, FxKind::Reverb, FxKind::Flanger];
        assert_eq!(prev_effect(&p, FxKind::Reverb), Some(FxKind::Delay));
        assert_eq!(prev_effect(&p, FxKind::Delay), Some(FxKind::Flanger));
        assert_eq!(prev_effect(&[], FxKind::Delay), None);
    }

    #[test]
    fn move_cue_and_grid_commands_do_what_the_pages_do() {
        // HV-020: Cue > Move current Hotcue and the Grid > controls, through the deck functions
        use crate::grid::{CuePoint, CueType};
        use crate::track::{Track, WAVE_HOP};
        use crate::transport::{GRID_MOVE_SECS, MoveSize};
        const SR: f64 = 44100.0;
        const BL: f64 = SR / 2.0; // a beat at 120 BPM
        let frames = (120.0 * SR) as usize;
        let t = std::sync::Arc::new(Track {
            title: "t".into(),
            artist: "a".into(),
            sr: SR as u32,
            data: vec![0.1; frames * 2],
            frames,
            bpm: 120.0,
            grid_offset: 0.0,
            auto_bpm: 120.0,
            auto_grid: 0.0,
            stream: None, wave: vec![[0.0; 6]; frames / WAVE_HOP + 1],
            key: Some(12),
        });
        let mut e = Engine::new(SR as f32);
        e.decks[0].load(t, Some(0));
        let d = &mut e.decks[0];
        // Move Cue: the selected cue moves by the MOVE page's size; nothing selected, nothing moves
        d.cues.push(CuePoint::new(CueType::Cue, 10.0 * BL, 0.0));
        move_cue(d, MoveSize::Beats(5), 1.0);
        assert!((d.cues[0].pos - 10.0 * BL).abs() < 1e-6);
        d.sel_cue = Some(0);
        move_cue(d, MoveSize::Beats(5), 1.0); // 1 beat
        assert!((d.cues[0].pos - 11.0 * BL).abs() < 1e-6);
        move_cue(d, MoveSize::Beats(4), -1.0); // 1/2 beat back
        assert!((d.cues[0].pos - 10.5 * BL).abs() < 1e-6);
        // set / delete a marker, x2 and /2, move, reset BPM
        let mut taps = Vec::new();
        d.pos = 3.0 * BL;
        grid_cmd(Gr::SetMarker, d, &mut taps, 0.0);
        assert_eq!(d.grid.markers.len(), 2);
        grid_cmd(Gr::DeleteMarker, d, &mut taps, 0.0);
        assert_eq!(d.grid.markers.len(), 1);
        grid_cmd(Gr::BpmDouble, d, &mut taps, 0.0);
        assert!((d.grid.zone_bpm(0) - 240.0).abs() < 1e-9);
        grid_cmd(Gr::BpmHalf, d, &mut taps, 0.0);
        grid_cmd(Gr::BpmHalf, d, &mut taps, 0.0);
        assert!((d.grid.zone_bpm(0) - 60.0).abs() < 1e-9);
        grid_cmd(Gr::ResetBpm, d, &mut taps, 0.0);
        assert!((d.grid.zone_bpm(0) - 120.0).abs() < 1e-9);
        let p0 = d.grid.markers[0].pos;
        grid_cmd(Gr::MoveMarkerFwd, d, &mut taps, 0.0);
        assert!((d.grid.markers[0].pos - p0 - GRID_MOVE_SECS * SR).abs() < 1e-6);
        grid_cmd(Gr::MoveMarkerBwd, d, &mut taps, 0.0);
        assert!((d.grid.markers[0].pos - p0).abs() < 1e-6);
        // Beat Tap: the BPM after the fourth tap
        for i in 0..4 {
            grid_cmd(Gr::Tap, d, &mut taps, 10.0 + i as f64 * 0.48);
        }
        assert!((d.grid.zone_bpm(0) - 125.0).abs() < 1e-9);
        // BPM Lock On: nothing else changes the grid until it is off again
        grid_cmd(Gr::Lock, d, &mut taps, 0.0);
        assert!(d.grid_locked);
        for g in [Gr::SetMarker, Gr::BpmDouble, Gr::MoveMarkerFwd, Gr::ResetBpm, Gr::BpmTwoThirds, Gr::MoveGridLeft, Gr::MoveGridRight, Gr::SetDownbeat] {
            grid_cmd(g, d, &mut taps, 0.0);
        }
        for i in 0..4 {
            grid_cmd(Gr::Tap, d, &mut taps, 20.0 + i as f64 * 0.5);
        }
        assert_eq!(d.grid.markers.len(), 1);
        assert!((d.grid.zone_bpm(0) - 125.0).abs() < 1e-9);
        grid_cmd(Gr::Lock, d, &mut taps, 0.0);
        assert!(!d.grid_locked);
        // HV-069: Move Grid Right / Left by one beat and BPM x2/3 keep the anchor's beat
        let (a, b) = (d.grid.markers[0].pos, d.grid.zone_bpm(0));
        grid_cmd(Gr::MoveGridRight, d, &mut taps, 0.0);
        assert!((d.grid.markers[0].pos - a - 60.0 * SR / b).abs() < 1e-6);
        grid_cmd(Gr::MoveGridLeft, d, &mut taps, 0.0);
        assert!((d.grid.markers[0].pos - a).abs() < 1e-6);
        grid_cmd(Gr::BpmTwoThirds, d, &mut taps, 0.0);
        assert!((d.grid.zone_bpm(0) - b * 2.0 / 3.0).abs() < 1e-9 && (d.grid.markers[0].pos - a).abs() < 1e-9);
        // Tick On: the deck's Beat Tick
        grid_cmd(Gr::Tick, d, &mut taps, 0.0);
        assert!(d.beat_tick);
        grid_cmd(Gr::Tick, d, &mut taps, 0.0);
        assert!(!d.beat_tick);
        // Grid > BPM Adjust: the GRID page's BPM - / + per step, back and forth
        grid_cmd(Gr::ResetBpm, d, &mut taps, 0.0);
        let b0 = d.grid.zone_bpm(0);
        bpm_adjust(d, 1);
        let b1 = d.grid.zone_bpm(0);
        assert!(b1 > b0 && b1 - b0 < 1.0, "{b0} -> {b1}: a small step up");
        bpm_adjust(d, 2);
        assert!(d.grid.zone_bpm(0) > b1);
        bpm_adjust(d, -3);
        assert!((d.grid.zone_bpm(0) - b0).abs() < 1e-9);
        bpm_adjust(d, 0);
        assert!((d.grid.zone_bpm(0) - b0).abs() < 1e-9);
        grid_cmd(Gr::Lock, d, &mut taps, 0.0);
        bpm_adjust(d, 4);
        assert!((d.grid.zone_bpm(0) - b0).abs() < 1e-9, "the Analysis Lock holds it");
        grid_cmd(Gr::Lock, d, &mut taps, 0.0);
    }

    #[test]
    fn bpm_adjust_is_a_knob_control_on_every_controller() {
        use crate::midi::MidiSrc;
        // listed with the Track Deck's Grid > controls, as a knob / encoder target with steps
        let c = Ctl::BpmAdjust;
        assert_eq!(c.name(), "Grid > BPM Adjust");
        assert_eq!(c.kind(), Kind::Continuous);
        assert!(c.is_deck() && c.stepped() && c.default_value().is_none());
        assert_eq!(Ctl::from_key(&c.key()), Some(c));
        // keyboard Inc / Dec
        let mut m = Mapping::empty("k");
        let mut inc = Assign::new(c);
        inc.key = Some(Combo::new(egui::Key::F8));
        inc.mode = Mode::Inc;
        let mut dec = Assign::new(c);
        dec.key = Some(Combo::new(egui::Key::F9));
        dec.mode = Mode::Dec;
        m.rows = vec![inc, dec];
        assert_eq!(m.dispatch(Combo::new(egui::Key::F8), true, 1), vec![Effect::Step(c, Some(1), 1.0)]);
        assert_eq!(m.dispatch(Combo::new(egui::Key::F9), true, 1), vec![Effect::Step(c, Some(1), -1.0)]);
        // MIDI encoder and fader
        let mut midi = Mapping::generic_midi();
        let enc = Assign { midi: Some(MidiSrc::cc(0, 20)), ctype: CtlType::Encoder, enc: crate::midi::EncMode::E7F01, ..Assign::new(c) };
        let fad = Assign { midi: Some(MidiSrc::cc(0, 21)), ctype: CtlType::FaderKnob, ..Assign::new(c) };
        midi.rows = vec![enc, fad];
        assert!(matches!(midi.dispatch_midi("p", MidiSrc::cc(0, 20), 1, 0).as_slice(), [Effect::Step(Ctl::BpmAdjust, Some(0), n)] if *n > 0.0));
        assert!(matches!(midi.dispatch_midi("p", MidiSrc::cc(0, 21), 64, 0).as_slice(), [Effect::Value(Ctl::BpmAdjust, Some(0), _)]));
        // a fader: a step per STEP of travel, the first message only sets where it is
        let mut last = None;
        assert_eq!(fader_steps(&mut last, 0.5), 0);
        assert_eq!(fader_steps(&mut last, 0.5 + keyboard::STEP * 0.5), 0);
        assert_eq!(fader_steps(&mut last, 0.5 + keyboard::STEP * 2.0), 2);
        assert_eq!(fader_steps(&mut last, 0.5 + keyboard::STEP * 2.5), 0);
        assert_eq!(fader_steps(&mut last, 0.5 - keyboard::STEP), -3);
        // the X1: an encoder job on the half's deck
        let mut map = x1::Mapping::traktor_default();
        let enc = x1::Control::Encoder(x1::Encoder::Loop(x1::RIGHT));
        assert!(x1::Job::choices(x1::Kind::Encoder, x1::Layer::Normal).contains(&x1::Job::BpmAdjust));
        assert!(!x1::Job::choices(x1::Kind::Button, x1::Layer::Normal).contains(&x1::Job::BpmAdjust));
        assert_eq!(x1::Job::from_name(&x1::Job::BpmAdjust.name()), Some(x1::Job::BpmAdjust));
        map.set(enc, x1::Layer::Normal, x1::Job::BpmAdjust);
        let mut mp = x1::Mapper::with([0, 1], &x1::X1Settings::default(), map);
        let e = Engine::new(44100.0);
        assert_eq!(mp.input(x1::Input::Encoder(x1::Encoder::Loop(x1::RIGHT), -2), &e), vec![x1::Act::Key(Effect::Step(c, Some(1), -2.0))]);
    }

    #[test]
    fn midi_learn_fills_the_row() {
        use crate::midi::MidiSrc;
        let mut a = Assign::new(Ctl::Volume);
        a.key = Some(Combo::new(egui::Key::F1));
        learn_into(&mut a, MidiSrc::cc(2, 7));
        assert_eq!((a.midi, a.key, a.ctype), (Some(MidiSrc::cc(2, 7)), None, CtlType::FaderKnob));
        // an encoder stays an encoder; a note is a button
        a.ctype = CtlType::Encoder;
        learn_into(&mut a, MidiSrc::cc(2, 8));
        assert_eq!(a.ctype, CtlType::Encoder);
        learn_into(&mut a, MidiSrc::note(0, 36));
        assert_eq!(a.ctype, CtlType::Button);
        let mut play = Assign::new(Ctl::PlayPause);
        learn_into(&mut play, MidiSrc::cc(0, 20));
        assert_eq!(play.ctype, CtlType::Button);
        // Learn goes to the selected row of the selected MIDI device, from its In-Port only
        let mut kb = KbState::load_from(vec![Mapping::default_keyboard(), Mapping::generic_midi()]);
        kb.sel = 1;
        kb.maps[1].rows.push(Assign::new(Ctl::Cue));
        kb.row = Some(0);
        assert!(learn_midi(&mut kb, "Pads", MidiSrc::note(9, 40)));
        assert_eq!(kb.maps[1].rows[0].midi, Some(MidiSrc::note(9, 40)));
        kb.maps[1].device = Device::Midi { input: Port::Name("Other".into()), output: Port::None };
        assert!(!learn_midi(&mut kb, "Pads", MidiSrc::note(9, 41)));
        kb.sel = 0;
        assert!(!learn_midi(&mut kb, "Pads", MidiSrc::note(9, 41)));
    }

    #[test]
    fn link_states() {
        assert_eq!(link_state(0, 2), LinkState::Disconnected);
        assert_eq!(link_state(1, 2), LinkState::Partial);
        assert_eq!(link_state(2, 2), LinkState::Connected);
        // an extra device is still "all there"
        assert_eq!(link_state(3, 2), LinkState::Connected);
        // nothing expected: nothing to show as connected
        assert_eq!(link_state(1, 0), LinkState::Disconnected);
    }

    #[test]
    fn usb_presence_follows_the_count() {
        let u = UsbPresence::default();
        assert_eq!(u.report().state(), LinkState::Disconnected);
        u.set_count(1);
        assert_eq!(u.report().state(), LinkState::Partial);
        assert_eq!(u.report().count_text(), "1 of 2");
        u.set_count(2);
        assert_eq!(u.report().state(), LinkState::Connected);
        u.set_count(0);
        assert_eq!(u.report().state(), LinkState::Disconnected);
    }

    #[test]
    fn x1_report_counts_the_units_driving() {
        use crate::x1::{Recovery, UnitState};
        assert_eq!(x1_report(&[]).state(), LinkState::Disconnected);
        let a = ("KOQMMTS7".to_string(), [0, 2], UnitState::Reading, Recovery::default());
        let b = ("MX0P8RO2".to_string(), [1, 3], UnitState::Error("lost (reconnecting)".into()), Recovery::default());
        let r = x1_report(&[a.clone(), b.clone()]);
        assert_eq!(r.state(), LinkState::Partial);
        assert!(r.detail.contains("A+C KOQMMTS7: connected, driving its decks") && r.detail.contains("B+D MX0P8RO2: error"), "{}", r.detail);
        // the self-recovery shows in the detail (the pre-gig check reads it)
        let b = (b.0, b.1, UnitState::Connected, Recovery { resent: 1, steps: 1, ..Default::default() });
        let r = x1_report(&[a.clone(), b.clone()]);
        assert!(r.detail.contains("B+D MX0P8RO2: connected, waiting for its first report (recovering: start resent 1×, reopened 0×)"), "{}", r.detail);
        assert_eq!(x1_report(&[a, b]).state(), LinkState::Connected);
    }

    #[test]
    fn midi_flash_window() {
        let len = MIDI_FLASH.as_millis() as u64;
        assert_eq!(flash_left_ms(0, 1000), None);
        assert_eq!(flash_left_ms(1000, 1000), Some(len));
        assert_eq!(flash_left_ms(1000, 1000 + len - 1), Some(1));
        assert_eq!(flash_left_ms(1000, 1000 + len), None);
        // a clock that went back does not light it
        assert_eq!(flash_left_ms(2000, 1000), None);
    }

    #[test]
    fn hub_reports_ping_and_replaced_source() {
        let hub = Hub::new(Arc::new(Fake(2)));
        assert!(hub.status().midi_flash_ms.is_none());
        hub.midi_ping();
        assert!(hub.status().midi_flash_ms.is_some());
        assert_eq!(hub.status().x1.state(), LinkState::Connected);
        hub.set_x1_source(Arc::new(Fake(1)));
        assert_eq!(hub.status().x1.state(), LinkState::Partial);
    }
}

#[cfg(test)]
mod fx_selector_tests {
    use super::*;
    use crate::fx::FxMode;

    #[test]
    fn effect_selector_picks_steps_and_reads_back() {
        let mut e = Engine::new(44100.0);
        e.fx.units[0].mode = FxMode::Group;
        let n = e.fx.presel.len();
        assert!(n > 4);
        // a direct pick over the pre-selection: the ends and a place in the middle
        fx_effect_pick(&mut e, 0, 1, 0.0);
        assert_eq!(e.fx.units[0].kinds[1], e.fx.presel[0]);
        fx_effect_pick(&mut e, 0, 1, 1.0);
        assert_eq!(e.fx.units[0].kinds[1], e.fx.presel[n - 1]);
        fx_effect_pick(&mut e, 0, 2, 3.0 / (n - 1) as f32);
        assert_eq!(e.fx.units[0].kinds[2], e.fx.presel[3]);
        // the other slots stay put
        let k0 = e.fx.units[0].kinds[0];
        fx_effect_pick(&mut e, 0, 1, 0.5);
        assert_eq!(e.fx.units[0].kinds[0], k0);
        // read back: the position of the slot's effect along the list
        fx_effect_pick(&mut e, 0, 0, 2.0 / (n - 1) as f32);
        assert!((fx_effect_pos(&e, 0, 0).unwrap() - 2.0 / (n - 1) as f32).abs() < 1e-6);
        // steps wrap at both ends
        fx_effect_pick(&mut e, 0, 0, 0.0);
        fx_effect_step(&mut e, 0, 0, -1);
        assert_eq!(e.fx.units[0].kinds[0], e.fx.presel[n - 1]);
        fx_effect_step(&mut e, 0, 0, 2);
        assert_eq!(e.fx.units[0].kinds[0], e.fx.presel[1]);
        // a pre-selection of three: Direct covers it all
        e.fx.presel.truncate(3);
        fx_effect_pick(&mut e, 0, 2, 0.5);
        assert_eq!(e.fx.units[0].kinds[2], e.fx.presel[1]);
        fx_effect_pick(&mut e, 0, 2, 1.0);
        assert_eq!(e.fx.units[0].kinds[2], e.fx.presel[2]);
    }

    #[test]
    fn effect_selector_in_single_mode_drives_the_one_effect_and_ignores_missing_units() {
        let mut e = Engine::new(44100.0);
        e.fx.units[1].mode = FxMode::Single;
        let (k1, k2) = (e.fx.units[1].kinds[1], e.fx.units[1].kinds[2]);
        let n = e.fx.presel.len();
        // Effect 2 / 3 Selector in Single mode both pick the unit's one effect
        fx_effect_pick(&mut e, 1, 2, 1.0);
        assert_eq!(e.fx.units[1].kinds[0], e.fx.presel[n - 1]);
        assert_eq!((e.fx.units[1].kinds[1], e.fx.units[1].kinds[2]), (k1, k2));
        // 2 FX units: unit 3 does not exist
        assert!(!e.fx.four);
        assert_eq!(fx_effect_pos(&e, 2, 0), None);
        let before = e.fx.units[2].kinds;
        fx_effect_pick(&mut e, 2, 0, 1.0);
        fx_effect_step(&mut e, 2, 0, 1);
        assert_eq!(e.fx.units[2].kinds, before);
    }
}

#[cfg(test)]
mod monitor_state_tests {
    use super::*;
    use crate::midi::MidiSrc;

    #[test]
    fn send_monitor_state_is_a_global_command_that_makes_every_out_row_send_again() {
        // an assignable command (Global), a button press fires it once
        assert_eq!(Ctl::SendMonitorState.name(), "Send Monitor State");
        assert_eq!(Ctl::SendMonitorState.info().1, "Global");
        assert!(keyboard::all().contains(&Ctl::SendMonitorState));
        assert_eq!(Ctl::from_key(&Ctl::SendMonitorState.key()), Some(Ctl::SendMonitorState));
        assert_eq!(crate::traktor_commands::simple_ctl(3048), Some(Ctl::SendMonitorState));
        let mut m = Mapping::generic_midi();
        let mut a = Assign::new(Ctl::SendMonitorState);
        a.midi = Some(MidiSrc::note(0, 36));
        m.rows.push(a);
        assert_eq!(m.dispatch_midi("X", MidiSrc::note(0, 36), 127, 0), vec![keyboard::Effect::Trigger(Ctl::SendMonitorState, None)]);
        // what each Out row last sent is forgotten: of one device, or of all
        let mut kb = KbState::load_from(vec![Mapping::generic_midi(), Mapping::generic_midi()]);
        kb.out_sent.insert((0, 1), 127);
        kb.out_sent.insert((0, 2), 0);
        kb.out_sent.insert((1, 1), 64);
        kb.resend_state(Some(0));
        assert_eq!(kb.out_sent.len(), 1);
        assert!(kb.out_sent.contains_key(&(1, 1)));
        kb.resend_state(None);
        assert!(kb.out_sent.is_empty());
    }
}

#[cfg(test)]
mod out_state_tests {
    use super::*;

    fn deck_with_track(e: &mut Engine, d: usize) {
        let frames = 44100 * 60;
        let t = std::sync::Arc::new(crate::track::Track {
            title: "t".into(),
            artist: "a".into(),
            sr: 44100,
            data: vec![0.1; frames * 2],
            frames,
            bpm: 120.0,
            grid_offset: 0.0,
            auto_bpm: 120.0,
            auto_grid: 0.0,
            stream: None, wave: vec![[0.0; 6]; frames / crate::track::WAVE_HOP + 1],
            key: Some(12),
        });
        e.decks[d].load(t, Some(0));
    }

    #[test]
    fn is_in_active_loop_means_the_playhead_is_inside_a_running_loop() {
        let mut e = Engine::new(44100.0);
        deck_with_track(&mut e, 0);
        let d = &mut e.decks[0];
        d.loop_in = 1000.0;
        d.loop_out = 5000.0;
        // a loop that is not active: never inside
        d.loop_on = false;
        d.pos = 2000.0;
        assert!(!in_active_loop(d));
        // active, playhead before / inside / at the end / after
        d.loop_on = true;
        d.pos = 500.0;
        assert!(!in_active_loop(d), "the loop is active but the playhead has not reached it");
        d.pos = 1000.0;
        assert!(in_active_loop(d));
        d.pos = 4999.0;
        assert!(in_active_loop(d));
        d.pos = 5000.0;
        assert!(!in_active_loop(d), "the loop's end is outside");
        d.pos = 90000.0;
        assert!(!in_active_loop(d));
        // an empty loop is nothing
        d.loop_out = d.loop_in;
        d.pos = 1000.0;
        assert!(!in_active_loop(d));
        // the Out read: 1 inside, 0 outside, and not the same as Loop Active On
        d.loop_out = 5000.0;
        d.pos = 2000.0;
        assert_eq!(out_extra(Ctl::LoopInside, 0, &e), Some(1.0));
        e.decks[0].pos = 500.0;
        assert_eq!(out_extra(Ctl::LoopInside, 0, &e), Some(0.0));
        assert!(e.decks[0].loop_on, "Loop Active On would still be lit");
        // another deck is not affected
        assert_eq!(out_extra(Ctl::LoopInside, 1, &e), Some(0.0));
    }

    #[test]
    fn engine_reads_for_the_out_rows() {
        let mut e = Engine::new(44100.0);
        assert_eq!(out_extra(Ctl::DeckLoaded, 0, &e), Some(0.0));
        deck_with_track(&mut e, 0);
        assert_eq!(out_extra(Ctl::DeckLoaded, 0, &e), Some(1.0));
        e.decks[0].keylock = true;
        assert_eq!(out_extra(Ctl::KeyLockPreserve, 0, &e), Some(1.0));
        e.decks[0].loop_on = true;
        for c in [Ctl::LoopSet, Ctl::LoopIn, Ctl::LoopOut] {
            assert_eq!(out_extra(c, 0, &e), Some(1.0));
        }
        e.decks[0].bend = -0.01;
        assert_eq!((out_extra(Ctl::TempoBendDown, 0, &e), out_extra(Ctl::TempoBendUp, 0, &e)), (Some(1.0), Some(0.0)));
        e.xf_target = Some(1.0);
        assert_eq!((out_extra(Ctl::AutoXfadeLeft, 0, &e), out_extra(Ctl::AutoXfadeRight, 0, &e)), (Some(0.0), Some(1.0)));
        e.clock_bend = 1.0;
        assert_eq!((out_extra(Ctl::ClockBendDown, 0, &e), out_extra(Ctl::ClockBendUp, 0, &e)), (Some(0.0), Some(1.0)));
        assert_eq!(out_extra(Ctl::ClockMaster, 0, &e), Some(1.0));
        e.master_deck = Some(0);
        assert_eq!(out_extra(Ctl::ClockMaster, 0, &e), Some(0.0));
        // levels
        e.decks[2].meter = 0.5;
        e.master_meter = [0.25, 0.75];
        assert_eq!(out_extra(Ctl::DeckLevel, 2, &e), Some(0.5));
        assert_eq!(out_extra(Ctl::MasterLevel, 0, &e), Some(0.75));
        // an FX button of a unit that is there / not
        e.fx.units[0].mode = crate::fx::FxMode::Group;
        e.fx.units[0].slot_on = [false; 3];
        e.fx.units[0].slot_on[1] = true;
        assert_eq!((out_extra(Ctl::FxButton(1), 0, &e), out_extra(Ctl::FxButton(0), 0, &e)), (Some(1.0), Some(0.0)));
        assert_eq!(out_extra(Ctl::FxButton(0), 3, &e), None);
        // the Loop Recorder
        assert_eq!((out_extra(Ctl::LoopRecRecord, 0, &e), out_extra(Ctl::LoopRecPlay, 0, &e), out_extra(Ctl::LoopRecDelete, 0, &e)), (Some(0.0), Some(0.0), Some(0.0)));
        e.looprec.playing = true;
        e.looprec.has_redo = true;
        assert_eq!((out_extra(Ctl::LoopRecPlay, 0, &e), out_extra(Ctl::LoopRecUndo, 0, &e)), (Some(1.0), Some(1.0)));
        // what is not one of these
        assert_eq!(out_extra(Ctl::PlayPause, 0, &e), None);
    }

    /// HV: every Traktor command with an Out direction that Harvesta has a control for is either
    /// read (a state, a level or a lamp) or listed with the reason it cannot be.
    #[test]
    fn every_out_command_with_a_control_is_read_or_has_a_reason() {
        use crate::traktor_commands as tc;
        let e = Engine::new(44100.0);
        // read elsewhere in ctl_level (state_of, ctl_value, the lamps)
        let app_reads = |c: Ctl| matches!(c, Ctl::SetMaster | Ctl::PreviewPlay | Ctl::DeleteHotcue(_));
        let (mut read, mut listed) = (0, 0);
        for t in tc::TABLE.iter().filter(|t| t.dir != "in") {
            let Some(c) = tc::simple_ctl(t.id) else { continue };
            match c.out_unreadable() {
                Some(why) => {
                    assert!(!why.is_empty());
                    listed += 1;
                }
                None => {
                    if c.kind() == Kind::Trigger && !app_reads(c) {
                        assert!(out_extra(c, 0, &e).is_some(), "{} ({}) has an Out direction but nothing reads it", t.name, t.id);
                    }
                    read += 1;
                }
            }
        }
        assert!(read > 80, "{read}");
        assert!(listed >= 8, "{listed}");
        // the Out-only readouts and the commands taken from the value of the assignment
        for (id, c) in [(203, Ctl::LoopInside), (2349, Ctl::Flux), (2591, Ctl::DeckLoaded), (2703, Ctl::MasterLevel), (2712, Ctl::DeckLevel)] {
            assert_eq!(tc::simple_ctl(id), Some(c));
            assert_eq!(tc::lookup(id).map(|t| t.dir), Some("out"));
        }
        // readouts are never offered as inputs
        for c in [Ctl::LoopInside, Ctl::DeckLoaded, Ctl::DeckLevel, Ctl::MasterLevel] {
            assert!(c.out_only() && c.out_unreadable().is_none());
        }
        assert!(!Ctl::PlayPause.out_only());
    }
}

#[cfg(test)]
mod stem_fx_send_tests {
    use super::*;
    use crate::keyboard::Target;
    use crate::midi::MidiSrc;
    use crate::stemdeck::StemCtl;

    #[test]
    fn stem_fx_send_commands_are_assignable_and_set_the_deck_s_stem() {
        // rc.40: each stem's FX Send button and knob, from a keyboard key, a MIDI note / knob and
        // a Reset row, onto the deck the row targets
        for n in 0..4u8 {
            for c in [Ctl::StemFxOn(n), Ctl::StemFxAmount(n)] {
                assert!(keyboard::all().contains(&c), "{c:?} is in the command list");
                assert_eq!(Ctl::from_key(&c.key()), Some(c), "{c:?} is saved and read back in a mapping");
                assert_eq!(c.info().1, "Stem Deck");
            }
        }
        assert_eq!(Ctl::StemFxOn(1).name(), "Submix > Stem 2 FX On");
        assert_eq!(Ctl::StemFxAmount(3).name(), "Submix > Stem 4 FX Amount");
        assert_eq!(Ctl::StemFxAmount(0).default_value(), Some(1.0), "Reset: the maximum, as the knob's double-click");
        let _g = crate::visual_tests::render_lock().lock().unwrap_or_else(|e| e.into_inner());
        crate::app::HEADLESS.store(true, std::sync::atomic::Ordering::SeqCst);
        let ctx = egui::Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = App::new(&cc, Some(PathBuf::from("headless.png")), false);
        let engine = app.engine.clone();
        let mut eng = engine.lock().unwrap();
        eng.decks[1].stem = [StemCtl::default(); 4];
        let row = |ctl: Ctl, src: MidiSrc, mode: Mode, ctype: CtlType| {
            let mut a = Assign::new(ctl);
            a.midi = Some(src);
            a.target = Target::Deck(1);
            a.mode = mode;
            a.ctype = ctype;
            a
        };
        let mut m = Mapping::generic_midi();
        m.rows = vec![
            row(Ctl::StemFxOn(2), MidiSrc::note(0, 40), Mode::Toggle, CtlType::Button),
            row(Ctl::StemFxAmount(2), MidiSrc::cc(0, 20), Mode::Direct, CtlType::FaderKnob),
            row(Ctl::StemFxAmount(2), MidiSrc::note(0, 41), Mode::Reset, CtlType::Button),
        ];
        let mut midi = |app: &mut App, eng: &mut Engine, src: MidiSrc, v: u8| {
            for e in m.dispatch_midi("X", src, v, 0) {
                app.apply_key(e, eng, &ctx);
            }
        };
        // the button: FX Send mode on, then off again (a toggle)
        midi(&mut app, &mut eng, MidiSrc::note(0, 40), 127);
        midi(&mut app, &mut eng, MidiSrc::note(0, 40), 0);
        assert!(eng.decks[1].stem[2].fx_send_on);
        assert!(!eng.decks[1].stem[0].fx_send_on && !eng.decks[0].stem[2].fx_send_on, "only that stem of that deck");
        // the knob: the amount, and with it what the audio sends
        midi(&mut app, &mut eng, MidiSrc::cc(0, 20), 0);
        assert_eq!(eng.decks[1].stem[2].fx_send, 0.0);
        assert_eq!(eng.decks[1].stem[2].send(), 0.0, "in FX Send mode at 0: round the FX");
        midi(&mut app, &mut eng, MidiSrc::cc(0, 20), 127);
        assert_eq!(eng.decks[1].stem[2].fx_send, 1.0);
        midi(&mut app, &mut eng, MidiSrc::cc(0, 20), 32);
        assert!((eng.decks[1].stem[2].send() - 32.0 / 127.0).abs() < 1e-6);
        // Reset: back to the maximum
        midi(&mut app, &mut eng, MidiSrc::note(0, 41), 127);
        midi(&mut app, &mut eng, MidiSrc::note(0, 41), 0);
        assert_eq!(eng.decks[1].stem[2].fx_send, 1.0);
        midi(&mut app, &mut eng, MidiSrc::note(0, 40), 127);
        midi(&mut app, &mut eng, MidiSrc::note(0, 40), 0);
        assert!(!eng.decks[1].stem[2].fx_send_on);
        assert_eq!(eng.decks[1].stem[2].send(), 1.0, "out of FX Send mode: fully sent");
        // a keyboard key (Hold: on while held) on the focus deck, and the state an LED reads
        let mut kb = Mapping::empty("keys");
        let mut k = Assign::new(Ctl::StemFxOn(0));
        k.key = Some(Combo::new(egui::Key::F9));
        kb.rows.push(k);
        app.lib.focus_deck = 0;
        for e in kb.dispatch(Combo::new(egui::Key::F9), true, 0) {
            app.apply_key(e, &mut eng, &ctx);
        }
        assert!(eng.decks[0].stem[0].fx_send_on);
        assert_eq!(app.state_of(Ctl::StemFxOn(0), 0, &eng), Some(true));
        for e in kb.dispatch(Combo::new(egui::Key::F9), false, 0) {
            app.apply_key(e, &mut eng, &ctx);
        }
        assert!(!eng.decks[0].stem[0].fx_send_on);
        // a new song on the deck: its stems' controls start again (as the other stem controls;
        // none of them are saved)
        eng.decks[1].stem[2] = StemCtl { fx_send_on: true, fx_send: 0.2, ..StemCtl::default() };
        let t = eng.decks[1].track.clone();
        if let Some(t) = t {
            eng.decks[1].load(t, None);
            assert_eq!(eng.decks[1].stem[2], StemCtl::default());
        }
    }

    #[test]
    fn the_loop_gain_dial_maps_to_minus_18_to_plus_18_db_with_unity_in_the_middle() {
        assert_eq!(loop_gain_db(0.0), -18.0);
        assert_eq!(loop_gain_db(1.0), 18.0);
        assert_eq!(loop_gain_db(0.5), 0.0);
        assert_eq!(loop_gain_db(0.502), 0.0, "the middle snaps to unity");
        assert!((loop_gain_db(0.75) - 9.0).abs() < 1e-5);
        for db in [-18.0f32, -6.0, 0.0, 6.0, 18.0] {
            assert!((loop_gain_db(loop_gain_pos(db)) - db).abs() < 1e-4, "{db}");
        }
        let mut e = Engine::new(44100.0);
        e.looprec.gain_db = 6.0;
        assert!((App::ctl_value_of(Ctl::LoopRecGain, 0, &e).unwrap() - 24.0 / 36.0).abs() < 1e-6);
        assert_eq!(Ctl::LoopRecGain.default_value(), Some(0.5));
        assert!(keyboard::all().contains(&Ctl::LoopRecGain));
    }

    #[test]
    fn a_stall_merges_jog_deltas_keeps_every_press_and_the_newest_fader_value() {
        use crate::keyboard::Effect::*;
        // 300 ms stall: 30 jog ticks, a fader moving, a press in the middle, more ticks after it
        let mut q = Vec::new();
        for i in 0..30 {
            q.push(Step(Ctl::Seek, Some(0), 0.001));
            q.push(Value(Ctl::Volume, Some(1), i as f32 / 29.0));
        }
        q.push(Press(Ctl::PlayPause, Some(0)));
        q.push(Step(Ctl::Seek, Some(0), 0.002));
        q.push(Step(Ctl::Seek, Some(0), 0.002));
        q.push(Release(Ctl::PlayPause, Some(0)));
        q.push(Trigger(Ctl::LoopSet, Some(1)));
        let m = merge_stale(q);
        assert_eq!(m.len(), 2 + 1 + 1 + 1 + 1, "{m:?}");
        let Step(_, _, sum) = m[0] else { panic!("{m:?}") };
        assert!((sum - 0.030).abs() < 1e-6, "one summed delta: {sum}");
        assert_eq!(m[1], Value(Ctl::Volume, Some(1), 1.0), "the fader keeps its last value");
        assert_eq!(m[2], Press(Ctl::PlayPause, Some(0)));
        let Step(_, _, after) = m[3] else { panic!("{m:?}") };
        assert!((after - 0.004).abs() < 1e-6);
        assert_eq!((m[4].clone(), m[5].clone()), (Release(Ctl::PlayPause, Some(0)), Trigger(Ctl::LoopSet, Some(1))));
    }

    #[test]
    fn the_presses_in_a_burst_all_survive_in_order() {
        use crate::keyboard::Effect::*;
        let q: Vec<_> = (0..5).flat_map(|i| [Press(Ctl::Hotcue(i), Some(0)), Release(Ctl::Hotcue(i), Some(0))]).collect();
        assert_eq!(merge_stale(q.clone()), q);
    }

    #[test]
    fn only_a_frame_later_than_a_tenth_of_a_second_counts_as_a_stall() {
        thread_local! { static L: std::cell::Cell<f64> = const { std::cell::Cell::new(f64::NEG_INFINITY) }; }
        assert!(!stalled_frame(&L, 10.0), "the first frame");
        assert!(!stalled_frame(&L, 10.016));
        assert!(stalled_frame(&L, 10.316), "a 300 ms stall");
        assert!(!stalled_frame(&L, 10.33));
    }
}

#[cfg(test)]
mod new_default_rows_tests {
    use super::*;
    use crate::keyboard::{DEFAULTS_NOW, Target};

    fn row(ctl: Ctl, target: Target, mode: crate::keyboard::Mode, key: Combo) -> Assign {
        let mut a = Assign::new(ctl);
        a.target = target;
        a.mode = mode;
        a.key = Some(key);
        a
    }

    fn has(m: &Mapping, ctl: Ctl, key: egui::Key) -> bool {
        m.rows.iter().any(|a| a.ctl == ctl && a.key == Some(Combo::new(key)))
    }

    /// A keyboard mapping as a version before HV-188 saved it: the default rows without the F8 / F9 rows and no
    /// "defaults=" line.
    fn old_saved() -> String {
        let mut m = Mapping::default_keyboard();
        m.rows.retain(|a| a.ctl != Ctl::DarkBooth && a.ctl != Ctl::CheatSheet);
        m.to_text().lines().filter(|l| !l.starts_with("defaults=")).collect::<Vec<_>>().join("\n")
    }

    /// (1) A fresh install's default mapping carries the current marker, is saved with it, and is never offered
    /// anything: it stays exactly the default.
    #[test]
    fn a_fresh_install_has_the_current_marker_and_stays_the_default() {
        let d = Mapping::default_keyboard();
        assert_eq!(d.defaults_seen, DEFAULTS_NOW);
        assert!(d.to_text().lines().any(|l| l == format!("defaults={DEFAULTS_NOW}")), "saved with the marker");
        assert!(has(&d, Ctl::DarkBooth, egui::Key::F9) && has(&d, Ctl::CheatSheet, egui::Key::F8));
        let (maps, added, changed) = add_new_default_rows(Mapping::parse_all(&d.to_text()));
        assert!(added.is_empty() && !changed, "nothing added: {added:?}");
        assert_eq!(maps[0].rows, d.rows, "exactly the default");
    }

    /// (2) An old saved mapping with no "defaults=" line reads as marker 0 and gets F8 / F9 once; the marker is saved,
    /// so a second start adds nothing.
    #[test]
    fn an_old_saved_mapping_gets_f8_and_f9_once() {
        let old = Mapping::parse_all(&old_saved());
        assert_eq!(old[0].defaults_seen, 0, "no marker line: 0");
        let (maps, added, changed) = add_new_default_rows(old);
        assert!(changed && added.len() == 2, "{added:?}");
        assert!(has(&maps[0], Ctl::DarkBooth, egui::Key::F9) && has(&maps[0], Ctl::CheatSheet, egui::Key::F8));
        assert!(added.iter().any(|l| l.contains("F9")) && added.iter().any(|l| l.contains("F8")), "logged: {added:?}");
        let saved = maps.iter().map(|m| m.to_text()).collect::<Vec<_>>().join("\n");
        let again = Mapping::parse_all(&saved);
        assert_eq!(again[0].defaults_seen, DEFAULTS_NOW);
        let (maps2, added2, changed2) = add_new_default_rows(again);
        assert!(added2.is_empty() && !changed2, "once only");
        assert_eq!(maps2[0].rows.iter().filter(|a| a.ctl == Ctl::DarkBooth).count(), 1);
    }

    /// A key the mapping already uses, or a command it already has on another key, is not added.
    #[test]
    fn a_used_key_or_command_is_not_added() {
        let mut m = Mapping::parse_all(&old_saved()).remove(0);
        // the user's own F9 (a deck's play) and their own key for the cheat sheet (F7)
        m.rows.push(row(Ctl::PlayPause, Target::Deck(0), crate::keyboard::Mode::Toggle, Combo::new(egui::Key::F9)));
        m.rows.push(row(Ctl::CheatSheet, Target::Global, crate::keyboard::Mode::Hold, Combo::new(egui::Key::F7)));
        let (maps, added, changed) = add_new_default_rows(vec![m]);
        assert!(added.is_empty() && changed, "nothing added, the marker moves on: {added:?}");
        assert!(!maps[0].rows.iter().any(|a| a.ctl == Ctl::DarkBooth), "F9 is the user's");
        assert_eq!(maps[0].rows.iter().filter(|a| a.ctl == Ctl::CheatSheet).count(), 1, "the cheat sheet stays on the user's F7");
        // a key used in another loaded mapping (an imported one) wins too
        let mut kb = Mapping::parse_all(&old_saved()).remove(0);
        kb.name = "Mine".into();
        let mut imported = Mapping::empty("Imported");
        imported.defaults_seen = DEFAULTS_NOW;
        imported.rows.push(row(Ctl::XfaderCentre, Target::Global, crate::keyboard::Mode::Hold, Combo::new(egui::Key::F8)));
        let (maps, added, _) = add_new_default_rows(vec![kb, imported]);
        assert_eq!(added.len(), 1, "only F9: {added:?}");
        assert!(has(&maps[0], Ctl::DarkBooth, egui::Key::F9) && !maps[0].rows.iter().any(|a| a.ctl == Ctl::CheatSheet));
    }

    /// A row the user deletes after it was added is never added again.
    #[test]
    fn a_deleted_row_is_not_added_again() {
        let (mut maps, _, _) = add_new_default_rows(Mapping::parse_all(&old_saved()));
        maps[0].rows.retain(|a| a.ctl != Ctl::CheatSheet);
        let saved = maps[0].to_text();
        let (maps, added, changed) = add_new_default_rows(Mapping::parse_all(&saved));
        assert!(added.is_empty() && !changed);
        assert!(!maps[0].rows.iter().any(|a| a.ctl == Ctl::CheatSheet), "the deleted row stays deleted");
    }

    /// Keyboard mappings only: a Generic MIDI mapping (a controller's, such as an X1 bound as MIDI) is never touched,
    /// has no marker line, and does not count as a keyboard mapping to add rows to. (The X1's own mapping lives in
    /// x1.rs and is never passed here.)
    #[test]
    fn midi_mappings_are_never_touched() {
        let mut midi = Mapping::generic_midi();
        midi.name = "Traktor Kontrol X1 (MIDI)".into();
        midi.rows.push(Assign::new(Ctl::PlayPause));
        let text = midi.to_text();
        assert!(!text.lines().any(|l| l.starts_with("defaults=")), "no marker on a MIDI mapping");
        let parsed = Mapping::parse_all(&text);
        let rows = parsed[0].rows.clone();
        let (maps, added, changed) = add_new_default_rows(parsed);
        assert!(added.is_empty() && !changed);
        assert_eq!(maps[0].rows, rows, "untouched");
        assert_eq!(maps[0].defaults_seen, 0);
    }
}

#[cfg(test)]
mod key_event_tests {
    use super::*;

    #[test]
    fn a_play_key_logs_one_key_event_line_and_a_covered_deck_stays_stopped() {
        // HV-156: proof that a play key reached the handler; the line is the only addition
        let _g = crate::visual_tests::render_lock().lock().unwrap_or_else(|e| e.into_inner());
        crate::app::HEADLESS.store(true, std::sync::atomic::Ordering::SeqCst);
        let ctx = egui::Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = App::new(&cc, Some(PathBuf::from("headless.png")), false);
        let engine = app.engine.clone();
        let mut eng = engine.lock().unwrap();
        crate::health::take_events();
        eng.decks[2].covered = true;
        app.key_state(Ctl::PlayPause, Some(2), Some(true), &mut eng, &ctx);
        let ev = crate::health::take_events();
        let lines: Vec<_> = ev.iter().filter(|e| e.0 == "key_event").collect();
        assert_eq!(lines.len(), 1, "one line per press: {ev:?}");
        assert_eq!(lines[0].1, "play deck=C covered=true refused=true");
        assert!(!eng.decks[2].playing, "a covered deck stays stopped");
        eng.decks[2].covered = false;
        app.key_state(Ctl::PlayPause, Some(2), Some(true), &mut eng, &ctx);
        let ev = crate::health::take_events();
        assert!(ev.iter().any(|e| e.0 == "key_event" && e.1 == "play deck=C covered=false refused=false"), "{ev:?}");
    }
}
