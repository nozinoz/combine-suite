//! HV-046: the Devices page (Help > Devices): the Xone:DB2, both Kontrol X1s and the laptop, each
//! with its state, its driver and firmware read live (with a warning when one is not what Harvesta
//! is tested with), its last 24 hours from the health logs, and one-click fixes. HV-049's pre-gig
//! check runs from here and shows its pass / fix list.
//!
//! Nothing on the page changes a system setting. The DB2 reset goes through the audio supervisor
//! (`AudioSystem::request_db2_reset`), under the watchdog's rules; it asks first, since the sound
//! stops for a few seconds.

use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, RichText};

use crate::app::App;
use crate::devprobe::{Connection, Power, UsbDev};
use crate::engine::Engine;
use crate::pregig::{self, Event, Health, Item, Level};
use crate::pregigfix::{self, Facts, Plan};

/// What the page reads off the user interface's thread.
struct Snapshot {
    db2: Option<UsbDev>,
    db2_conn: Option<Result<Connection, String>>,
    x1: Vec<UsbDev>,
    power: Option<Power>,
    health: Health,
    awake: Option<Event>,
    cpus: Option<String>,
    thread: Option<String>,
    opened: Option<String>,
    /// HV-148: the mixer's ASIO driver is installed (its section is shown on that computer).
    db2_driver: bool,
    read_in: Duration,
}

fn read_snapshot() -> Snapshot {
    let t = Instant::now();
    let db2 = crate::devprobe::usb_devices(crate::devprobe::DB2_VID, crate::devprobe::DB2_PID).into_iter().next();
    let db2_conn = db2.as_ref().map(crate::devprobe::open_pipes);
    let ev = pregig::current_events();
    let last = |kinds: &[&str]| ev.iter().rev().find(|e| kinds.contains(&e.kind.as_str())).cloned();
    Snapshot {
        db2,
        db2_conn,
        x1: crate::devprobe::usb_devices(crate::devprobe::X1_VID, crate::devprobe::X1_PID),
        power: crate::devprobe::power(),
        health: pregig::health_24h(),
        awake: last(&["keep_awake", "keep_awake_failed"]),
        cpus: last(&["audio_cpus"]).map(|e| e.detail),
        thread: last(&["callback_thread"]).map(|e| e.detail),
        opened: last(&["device_opened"]).map(|e| e.detail),
        db2_driver: crate::syscheck::asio_drivers().iter().any(|a| crate::syscheck::is_db2(a)),
        read_in: t.elapsed(),
    }
}

/// HV-175: the optional Xone:DB2 reset: shown only when a DB2 is plugged in or its driver is installed and the reset task is not set
/// up yet. One button, one Windows permission prompt, said plainly; Harvesta works without it.
fn db2_setup_row(ui: &mut egui::Ui, st: &mut DevUi) {
    db2_setup_row_with(ui, st, crate::install::setup_db2_reset);
}

/// `db2_setup_row`, with what the button starts given (the test passes a stand-in that creates no task).
fn db2_setup_row_with(ui: &mut egui::Ui, st: &mut DevUi, setup: fn() -> Result<(), String>) {
    if st.db2_missing.is_none() && st.db2_look_rx.is_none() {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(crate::syscheck::db2_present() && !crate::install::db2_reset_installed());
        });
        st.db2_look_rx = Some(rx);
    }
    if let Some(rx) = &st.db2_look_rx {
        if let Ok(v) = rx.try_recv() {
            st.db2_missing = Some(v);
            st.db2_look_rx = None;
        }
    }
    if let Some(rx) = &st.db2_setup_rx {
        if let Ok(r) = rx.try_recv() {
            if r.is_ok() {
                st.db2_missing = Some(false);
            }
            st.db2_said = Some(r);
            st.db2_setup_rx = None;
        }
    }
    if st.db2_look_rx.is_some() || st.db2_setup_rx.is_some() {
        ui.ctx().request_repaint_after(Duration::from_millis(250));
    }
    if st.db2_missing != Some(true) && st.db2_said.is_none() {
        return;
    }
    ui.group(|ui| {
        ui.label(RichText::new("Sound card reset").strong());
        ui.label(RichText::new("Restarts the mixer's sound card driver when it gets stuck, and only that device. Windows asks for permission once to set it up. Harvesta works without it.").color(DIM));
        let busy = st.db2_setup_rx.is_some();
        // the question first, in Harvesta's own words; only a Yes leads to Windows' permission prompt, and No is where it starts
        if st.db2_confirm && !busy {
            ui.label(RichText::new(crate::install::consent::DB2_SETUP_TITLE).strong().color(Color32::WHITE));
            ui.label(RichText::new(crate::install::consent::DB2_SETUP_BODY).color(DIM));
            ui.horizontal(|ui| {
                if ui.button(crate::install::consent::DB2_SETUP_YES).clicked() {
                    st.db2_confirm = false;
                    let (tx, rx) = std::sync::mpsc::channel();
                    std::thread::spawn(move || {
                        let _ = tx.send(setup());
                    });
                    st.db2_setup_rx = Some(rx);
                    st.db2_said = None;
                }
                if ui.button(crate::install::consent::NO).clicked() {
                    st.db2_confirm = false;
                }
            });
        } else if st.db2_missing == Some(true) {
            ui.horizontal(|ui| {
                if ui.add_enabled(!busy, egui::Button::new("Set up the reset")).clicked() {
                    st.db2_confirm = true;
                }
                if busy {
                    ui.spinner();
                    ui.label("Answer Yes in Windows' permission window (it may be behind this one).");
                }
            });
        }
        match &st.db2_said {
            Some(Ok(())) => {
                ui.label(RichText::new("The reset is set up.").color(OK));
            }
            Some(Err(e)) => {
                ui.label(RichText::new(format!("It was not set up: {e}")).color(WARN));
            }
            None => {}
        }
    });
}

/// How often the page reads the devices again while it is open.
const REFRESH: Duration = Duration::from_secs(30);

#[derive(Default)]
struct DevUi {
    open: bool,
    snap: Option<Snapshot>,
    snap_rx: Option<Receiver<Snapshot>>,
    snap_at: Option<Instant>,
    check: Option<pregig::Report>,
    check_rx: Option<Receiver<pregig::Report>>,
    check_at: Option<Instant>,
    /// The DB2 reset: asked to confirm, waiting for the supervisor's answer, its answer.
    confirm_reset: bool,
    reset_rx: Option<Receiver<Result<String, String>>>,
    reset_said: Option<Result<String, String>>,
    message: Option<String>,
    /// HV-165: the changes "Fix it for me" would make, shown for a yes; what it changed (the state before, one line each), to undo;
    /// and when the check runs again after a fix or an undo.
    fix_plan: Option<Vec<Plan>>,
    fix_done: Option<(pregigfix::Own, Vec<String>)>,
    recheck_at: Option<Instant>,
    /// HV-175: whether a DB2 is present and the reset task is missing (None: not looked at yet), the look in progress, and the
    /// optional "Set up the reset" run (one Windows permission prompt) with its answer.
    db2_missing: Option<bool>,
    db2_look_rx: Option<Receiver<bool>>,
    db2_setup_rx: Option<Receiver<Result<(), String>>>,
    /// HV-175: Harvesta's own question is open (asked before Windows' permission prompt; nothing runs until Yes).
    db2_confirm: bool,
    db2_said: Option<Result<(), String>>,
}

thread_local! {
    static DEV_UI: std::cell::RefCell<DevUi> = std::cell::RefCell::new(DevUi::default());
    static RUN_CHECK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Open the Devices page (Help menu); `check`: start the pre-gig check too.
pub fn open(check: bool) {
    DEV_UI.with(|s| s.borrow_mut().open = true);
    if check {
        RUN_CHECK.with(|c| c.set(true));
    }
}

const OK: Color32 = Color32::from_rgb(120, 200, 80);
const BAD: Color32 = Color32::from_rgb(235, 70, 55);
const WARN: Color32 = Color32::from_rgb(235, 175, 50);
const DIM: Color32 = Color32::from_rgb(150, 150, 150);

fn level_color(l: Level) -> Color32 {
    match l {
        Level::Pass => OK,
        Level::Fix => BAD,
        Level::Note => WARN,
    }
}

fn heading(ui: &mut egui::Ui, text: &str) {
    ui.add_space(6.0);
    ui.label(RichText::new(text).strong().size(14.0).color(Color32::WHITE));
}

fn line(ui: &mut egui::Ui, key: &str, value: impl Into<String>, color: Color32) {
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(format!("{key}:")).color(DIM));
        ui.label(RichText::new(value.into()).color(color));
    });
}

fn show_item(ui: &mut egui::Ui, i: &Item) {
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(i.level.word()).strong().monospace().color(level_color(i.level)));
        ui.label(RichText::new(format!("{}:", i.title)).strong().color(Color32::WHITE));
        ui.label(&i.detail);
    });
    if !i.fix.is_empty() && i.fix != "See above." {
        ui.horizontal_wrapped(|ui| {
            ui.add_space(42.0);
            ui.label(RichText::new(format!("Fix: {}", i.fix)).color(if i.level == Level::Fix { WARN } else { DIM }));
        });
    }
    if i.fixable.is_some() && i.level == Level::Fix {
        ui.horizontal_wrapped(|ui| {
            ui.add_space(42.0);
            ui.label(RichText::new("Harvesta can fix this itself: press Fix it for me.").color(OK));
        });
    }
}

fn plural(n: u32, one: &str) -> String {
    if n == 1 { format!("1 {one}") } else { format!("{n} {one}s") }
}

impl App {
    /// The Devices page, when open (called every frame).
    pub fn devices_window(&mut self, ctx: &egui::Context, eng: &mut Engine) {
        DEV_UI.with(|s| {
            let mut guard = s.borrow_mut();
            let st = &mut *guard;
            if !st.open {
                return;
            }
            self.devices_poll(st);
            let mut open = true;
            egui::Window::new("Devices")
                .collapsible(false)
                .resizable(true)
                .default_width(640.0)
                .default_height(620.0)
                .open(&mut open)
                .show(ctx, |ui| {
                    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| self.devices_page(ui, st, eng));
                });
            st.open = open;
            if st.check_rx.is_some() || st.snap_rx.is_some() || st.reset_rx.is_some() || st.recheck_at.is_some() {
                ctx.request_repaint_after(Duration::from_millis(100));
            }
        });
    }

    /// Answers from the threads; a new read when it is due; the pre-gig check when asked for.
    fn devices_poll(&mut self, st: &mut DevUi) {
        if let Some(rx) = &st.snap_rx {
            if let Ok(s) = rx.try_recv() {
                st.snap = Some(s);
                st.snap_rx = None;
            }
        }
        if let Some(rx) = &st.check_rx {
            if let Ok(r) = rx.try_recv() {
                st.check = Some(r);
                st.check_rx = None;
            }
        }
        if let Some(rx) = &st.reset_rx {
            match rx.try_recv() {
                Ok(r) => {
                    st.reset_said = Some(r);
                    st.reset_rx = None;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => st.reset_rx = None,
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
        if st.snap_rx.is_none() && st.snap_at.is_none_or(|t| t.elapsed() >= REFRESH) {
            st.snap_at = Some(Instant::now());
            let (tx, rx) = std::sync::mpsc::channel();
            let _ = std::thread::Builder::new().name("devices page".into()).spawn(move || {
                let _ = tx.send(read_snapshot());
            });
            st.snap_rx = Some(rx);
        }
        if RUN_CHECK.with(|c| c.replace(false)) {
            self.start_pregig(st);
        }
        // after a fix or an undo the check runs again, once the sound has restarted
        if st.recheck_at.is_some_and(|t| Instant::now() >= t) && st.check_rx.is_none() {
            st.recheck_at = None;
            self.start_pregig(st);
        }
    }

    /// The pre-gig check with no window (soak runs, HARVESTA_PREGIG=1): it writes its result to
    /// the health log as the page's check does.
    pub fn pregig_unattended(&mut self) {
        let mut st = DevUi::default();
        self.start_pregig(&mut st);
    }

    fn start_pregig(&mut self, st: &mut DevUi) {
        if st.check_rx.is_some() {
            return;
        }
        let paths = |idx: &mut dyn Iterator<Item = usize>| idx.filter_map(|i| self.entries.get(i).and_then(|e| e.path.clone())).collect::<Vec<_>>();
        let input = pregig::Input {
            stats: self.audio_sys.stats.clone(),
            status: self.audio_sys.status.lock().map(|s| s.clone()).unwrap_or_default(),
            device: self.audio_sys.device.lock().map(|d| d.clone()).unwrap_or_default(),
            want_buffer: crate::audio::preferred_buffer(),
            set: paths(&mut self.vis.iter().copied()),
            collection: paths(&mut (0..self.entries.len())),
            rec_dir: self.rec_dir(),
            rig: self.rig_expect(),
            dj: Some(self.dj_status()),
            set_secs: self.vis.iter().filter_map(|&i| self.entries.get(i)).filter_map(|e| e.seconds.map(|s| (e.title.clone(), s))).collect(),
            ram_bytes: crate::sys::total_ram_bytes(),
        };
        let midi_ins = if self.kb.midi_ins.is_empty() { crate::sys::midi_in_names() } else { self.kb.midi_ins.clone() };
        let mapped = self
            .kb
            .maps
            .iter()
            .filter_map(|m| match &m.device {
                crate::keyboard::Device::Midi { input: crate::midi::Port::Name(p), .. } => Some(p.clone()),
                _ => None,
            })
            .collect();
        st.check_rx = Some(pregig::start_with(input, midi_ins, mapped));
        st.check_at = Some(Instant::now());
        st.check = None;
    }

    fn devices_page(&mut self, ui: &mut egui::Ui, st: &mut DevUi, eng: &mut Engine) {
        // ---- the pre-gig check
        ui.horizontal(|ui| {
            let running = st.check_rx.is_some();
            if ui.add_enabled(!running, egui::Button::new(RichText::new("Run the pre-gig check").strong())).on_hover_text("Reads everything a set depends on (about 2 to 20 s). It only reads: nothing is sent to the devices and no setting changes.").clicked() {
                self.start_pregig(st);
            }
            if running {
                ui.spinner();
                ui.label(format!("checking… {:.0} s", st.check_at.map_or(0.0, |t| t.elapsed().as_secs_f32())));
            }
            if ui.button("Read the devices again").clicked() {
                st.snap_at = None;
            }
            if ui.button("Open the log folder").on_hover_text("The health logs, one file per run").clicked() {
                let dir = crate::health::log_dir();
                let _ = std::fs::create_dir_all(&dir);
                if std::process::Command::new("explorer").arg(&dir).spawn().is_err() {
                    st.message = Some(format!("Could not open {}", dir.to_string_lossy()));
                }
            }
        });
        if let Some(m) = &st.message {
            ui.label(RichText::new(m).color(WARN));
        }
        db2_setup_row(ui, st);
        let check_items: Option<Vec<Item>> = st.check.as_ref().map(|r| r.items.clone());
        if let Some(r) = &st.check {
            ui.group(|ui| {
                let fixes = r.items.iter().filter(|i| i.level == Level::Fix).count();
                let head = if fixes == 0 { RichText::new("Ready for the set").color(OK) } else { RichText::new(format!("{fixes} to fix before the set")).color(BAD) };
                ui.horizontal(|ui| {
                    ui.label(head.strong().size(15.0));
                    ui.label(RichText::new(format!("({}, in {:.1} s; written to the health log)", pregig::summary(&r.items), r.took.as_secs_f64())).color(DIM));
                });
                for i in r.items.iter().filter(|i| i.level == Level::Fix).chain(r.items.iter().filter(|i| i.level != Level::Fix)) {
                    show_item(ui, i);
                }
            });
        }
        if let Some(items) = check_items {
            self.fix_panel(ui, st, eng, &items);
        } else if st.fix_done.is_some() {
            self.fix_panel(ui, st, eng, &[]);
        }
        crate::heatguard::gauge(ui);
        let Some(snap) = st.snap.take() else {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Reading the devices…");
            });
            return;
        };
        self.devices_body(ui, st, &snap);
        // a newer read that came meanwhile wins
        if st.snap.is_none() {
            st.snap = Some(snap);
        }
    }

    /// HV-165: "Fix it for me": the button, the preview that asks first, what was changed with its Undo. Only Harvesta's own state is
    /// ever written (pregigfix.rs); nothing changes until the user confirms the preview.
    fn fix_panel(&mut self, ui: &mut egui::Ui, st: &mut DevUi, eng: &mut Engine, items: &[Item]) {
        let own = self.own_state(eng);
        let (cards, outs) = self.fix_facts();
        let facts = Facts { cards: &cards, midi_outs: &outs };
        let plans = pregigfix::plan(items, &own, &facts);
        let fixes = items.iter().filter(|i| i.level == Level::Fix).count();
        let (mut ask, mut confirm, mut cancel, mut undo) = (false, false, false, false);
        if let Some((_, lines)) = &st.fix_done {
            ui.group(|ui| {
                ui.label(RichText::new("Harvesta changed in its own settings:").strong().color(OK));
                for l in lines {
                    ui.label(format!("  {l}"));
                }
                ui.label(RichText::new("The check runs again in a few seconds.").color(DIM));
                if ui.button("Undo these changes").on_hover_text("Puts every setting back as it was before the fix").clicked() {
                    undo = true;
                }
            });
        }
        if let Some(plan) = &st.fix_plan {
            ui.group(|ui| {
                ui.label(RichText::new("Fix it for me: Harvesta would change").strong().color(Color32::WHITE));
                for p in plan {
                    ui.label(RichText::new(&p.title).color(DIM));
                    for l in &p.lines {
                        ui.label(format!("  {l}"));
                    }
                }
                ui.label(RichText::new("Nothing changes until you press the button. Only Harvesta's own settings are touched: never Windows, DJ mode, drivers or your music.").color(DIM));
                ui.horizontal(|ui| {
                    if ui.button(RichText::new("Make these changes").strong()).clicked() {
                        confirm = true;
                    }
                    if ui.button("Cancel").clicked() {
                        cancel = true;
                    }
                });
            });
        } else if !plans.is_empty() {
            if ui.button(RichText::new("Fix it for me").strong()).on_hover_text("Shows what Harvesta would change in its own settings first; nothing changes until you confirm").clicked() {
                ask = true;
            }
        } else if fixes > 0 {
            ui.label(RichText::new("Nothing here can be fixed by Harvesta itself: the instructions above are for you.").color(DIM));
        }
        if ask {
            st.fix_plan = Some(plans);
        }
        if cancel {
            st.fix_plan = None;
        }
        if confirm {
            if let Some(plan) = st.fix_plan.take() {
                let new = pregigfix::apply(&own, &plan, &facts);
                let lines: Vec<String> = plan.iter().flat_map(|p| p.lines.clone()).collect();
                crate::health::event("pregig_fix", &format!("fix it for me: {}", lines.join("; ")));
                self.set_own_state(&new, eng);
                st.fix_done = Some((own.clone(), lines));
                st.recheck_at = Some(Instant::now() + Duration::from_secs(6));
            }
        }
        if undo {
            if let Some((before, _)) = st.fix_done.take() {
                crate::health::event("pregig_fix", "fix it for me: undone");
                self.set_own_state(&before, eng);
                st.recheck_at = Some(Instant::now() + Duration::from_secs(6));
            }
        }
    }

    fn devices_body(&mut self, ui: &mut egui::Ui, st: &mut DevUi, snap: &Snapshot) {
        let h = &snap.health;

        // ---- the mixer (HV-148: shown only on a computer that has it: its driver, on USB, or in use)
        let status = self.audio_sys.status.lock().map(|s| s.clone()).unwrap_or_default();
        let dev = self.audio_sys.device.lock().map(|d| d.clone()).unwrap_or_default();
        let stats = &self.audio_sys.stats;
        use std::sync::atomic::Ordering::Relaxed;
        let on_db2 = crate::db2::is_db2(&dev.name) || crate::db2::is_db2(&status.device);
        let gig_here = snap.db2_driver || snap.db2.is_some() || on_db2;
        if gig_here {
            heading(ui, "Mixer");
            match &snap.db2 {
                None => line(ui, "USB", "not connected: plug it straight into the laptop, not through a monitor hub or dock", BAD),
                Some(d) => line(ui, "USB", if d.problem == 0 { "connected".to_string() } else { format!("connected, Windows reports problem code {}", d.problem) }, if d.problem == 0 { OK } else { BAD }),
            }
            let sound = if status.connected && on_db2 {
                (format!("playing: {} over {}, {} Hz, {} frames, {} outputs", dev.name, dev.host, stats.rate.load(Relaxed), stats.buffer.load(Relaxed), dev.channels), OK)
            } else if on_db2 {
                (status.banner.clone().unwrap_or_else(|| "not playing".into()), BAD)
            } else if status.connected {
                (format!("Harvesta plays on {}, not the mixer", status.device), WARN)
            } else {
                ("no sound card is playing".into(), BAD)
            };
            line(ui, "Sound", sound.0, sound.1);
            if let Some(o) = &snap.opened {
                line(ui, "Last opened", o.clone(), DIM);
            }
            if let Some(d) = &snap.db2 {
                let (l, t) = pregig::db2_driver(d.driver_version.as_deref());
                line(ui, "Driver", format!("{}{}", d.driver_provider.as_deref().map(|p| format!("{p}, ")).unwrap_or_default(), t), level_color(l));
                match &snap.db2_conn {
                    Some(Ok(c)) => {
                        let (l, t) = pregig::db2_firmware(c);
                        line(ui, "Firmware", t, level_color(l));
                    }
                    Some(Err(e)) => line(ui, "Firmware", format!("not read: {e} (USB revision {})", d.rev.map_or("?".to_string(), |r| format!("{r:04x}"))), WARN),
                    None => {}
                }
            }
            line(
                ui,
                "Last 24 h",
                format!(
                    "{}, {}, {} ({} asked for here), {}, {}, {}",
                    plural(h.db2.stalls, "stall"),
                    plural(h.db2.losses, "loss"),
                    plural(h.db2.resets, "reset"),
                    h.db2.resets_asked,
                    plural(h.db2.recoveries, "recovery"),
                    plural(h.db2.gaps, "dropout"),
                    plural(h.db2.power_cycles_asked, "power-cycle request")
                )
                .replace("recoverys", "recoveries")
                .replace("losss", "losses"),
                if h.db2.stalls + h.db2.losses + h.db2.gaps > 0 { WARN } else { OK },
            );
            ui.horizontal(|ui| {
                let waiting = st.reset_rx.is_some();
                if st.confirm_reset {
                    ui.label(RichText::new("The sound stops for a few seconds while the mixer restarts. Reset it now?").color(WARN));
                    if ui.button("Reset").clicked() {
                        st.confirm_reset = false;
                        st.reset_said = None;
                        st.reset_rx = Some(self.audio_sys.request_db2_reset());
                    }
                    if ui.button("Cancel").clicked() {
                        st.confirm_reset = false;
                    }
                } else if ui
                    .add_enabled(!waiting && on_db2, egui::Button::new("Reset the mixer"))
                    .on_hover_text("The same reset Harvesta makes by itself when the mixer goes silent: its stream is closed, its USB port cycled (Windows' restart if that does not bring it back), then it is opened again. At most once every 10 s.")
                    .on_disabled_hover_text("Choose the mixer in Preferences > Audio Setup first.")
                    .clicked()
                {
                    st.confirm_reset = true;
                }
                if waiting {
                    ui.spinner();
                }
                match &st.reset_said {
                    Some(Ok(m)) => {
                        ui.label(RichText::new(m).color(OK));
                    }
                    Some(Err(e)) => {
                        ui.label(RichText::new(format!("Not reset: {e}.")).color(BAD));
                    }
                    None => {}
                }
            });
        }

        // ---- the controllers (on the computer with the mixer, or when one is plugged in)
        let detail = crate::ui_controller::Hub::global().status().x1.detail;
        for (serial, decks) in crate::x1::UNIT_PAIRS.into_iter().filter(|_| gig_here || !snap.x1.is_empty()) {
            heading(ui, &format!("Controller {serial} (decks {})", crate::x1::pair_name(decks)));
            let d = snap.x1.iter().find(|d| crate::devprobe::x1_serial(&d.instance).is_some_and(|s| s.eq_ignore_ascii_case(serial)));
            match d {
                None => line(ui, "USB", "not connected: plug it straight into the laptop, not through a monitor hub or dock", BAD),
                Some(d) => line(ui, "USB", if d.problem == 0 { "connected".to_string() } else { format!("connected, Windows reports problem code {}", d.problem) }, if d.problem == 0 { OK } else { BAD }),
            }
            let m = pregig::module_state(&detail, serial);
            line(ui, "Harvesta", m.clone().unwrap_or_else(|| "not taken by the controller module".into()), if m.as_deref().is_some_and(|m| m.contains("driving")) { OK } else { WARN });
            if let Some(d) = d {
                let (l, t) = pregig::x1_driver(d.driver_version.as_deref());
                line(ui, "Driver", format!("{}{}", d.driver_provider.as_deref().map(|p| format!("{p}, ")).unwrap_or_default(), t), level_color(l));
                line(ui, "Firmware", d.rev.map_or("not known".to_string(), |r| format!("USB revision {r:04x} (from Windows' hardware id)")), DIM);
            }
            let x = h.x1(serial);
            line(ui, "Last 24 h", format!("{}, {}, {}", plural(x.connects, "connect"), plural(x.losses, "loss").replace("losss", "losses"), plural(x.open_errors, "failed open")), if x.losses + x.open_errors > 0 { WARN } else { OK });
            ui.horizontal(|ui| {
                if ui.button("Reconnect").on_hover_text("Drops the unit's connection and opens it again, like a replug (about 1 s)").clicked() {
                    crate::x1::request_reconnect(serial);
                    crate::health::event("x1", &format!("{serial}: reconnect asked from the Devices page"));
                }
                if ui.button("Test LEDs").on_hover_text("Lights every LED on the unit for 1 s").clicked() {
                    crate::x1::led_test(serial);
                }
            });
        }

        // ---- the laptop
        heading(ui, "Laptop");
        let awake_item = pregig::awake_item(snap.awake.as_ref());
        show_item(ui, &awake_item);
        let held = awake_item.level == Level::Pass;
        for i in pregig::power_items(snap.power.as_ref(), held) {
            show_item(ui, &i);
        }
        show_item(ui, &pregig::cpus_item(snap.cpus.as_deref()));
        if snap.thread.is_some() {
            show_item(ui, &pregig::thread_item(snap.thread.as_deref()));
        }
        if let Some(b) = crate::sys::battery().and_then(|b| b.percent.map(|p| (b.ac, p))) {
            line(ui, "Battery", format!("{}%{}", b.1, if b.0 { ", charging" } else { "" }), if b.1 < crate::sys::BATTERY_LOW && !b.0 { BAD } else { DIM });
        }
        line(
            ui,
            "Last 24 h",
            format!("{} of the whole machine (health tick over 20 ms late), {}, {} Harvesta starts", plural(h.laptop.machine_stops, "stop"), plural(h.laptop.keep_awake_failed, "failed keep-awake request"), h.laptop.starts),
            if h.laptop.machine_stops + h.laptop.keep_awake_failed > 0 { WARN } else { OK },
        );
        ui.add_space(6.0);
        ui.label(
            RichText::new(format!(
                "Read in {:.1} s from Windows and {} health log{} ({} events in the last 24 h); read again every {} s. Nothing here changes a setting.",
                snap.read_in.as_secs_f64(),
                h.files,
                if h.files == 1 { "" } else { "s" },
                h.events,
                REFRESH.as_secs()
            ))
            .small()
            .color(DIM),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    static CALLS: AtomicU32 = AtomicU32::new(0);

    /// What "Yes" starts in these tests: it counts the call and creates no task.
    fn fake_setup() -> Result<(), String> {
        CALLS.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }

    /// One frame of the row with the given input events; returns every text painted with where it is.
    fn frame(ctx: &egui::Context, st: &mut DevUi, n: u32, events: Vec<egui::Event>) -> Vec<(String, egui::Pos2)> {
        fn walk(s: &egui::epaint::Shape, out: &mut Vec<(String, egui::Pos2)>) {
            match s {
                egui::epaint::Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
                egui::epaint::Shape::Text(t) => out.push((t.galley.text().to_string(), t.pos + t.galley.rect.center().to_vec2())),
                _ => {}
            }
        }
        let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(700.0, 500.0))), time: Some(n as f64 * 0.05), events, ..Default::default() };
        let out = ctx.run_ui(raw, |ui| db2_setup_row_with(ui, st, fake_setup));
        let mut texts = Vec::new();
        out.shapes.iter().for_each(|c| walk(&c.shape, &mut texts));
        texts
    }

    fn at(texts: &[(String, egui::Pos2)], what: &str) -> Option<egui::Pos2> {
        texts.iter().find(|(t, _)| t == what).map(|(_, p)| *p)
    }

    /// Click the button that shows `what`: a move onto it, a press and a release, in three frames (`n` counts frames). Returns the frame count after.
    fn click(ctx: &egui::Context, st: &mut DevUi, mut n: u32, what: &str) -> u32 {
        let pos = at(&frame(ctx, st, n, vec![]), what).unwrap_or_else(|| panic!("no button \"{what}\""));
        let button = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        frame(ctx, st, n + 1, vec![egui::Event::PointerMoved(pos)]);
        frame(ctx, st, n + 2, vec![button(true)]);
        frame(ctx, st, n + 3, vec![button(false)]);
        n += 4;
        n
    }

    fn wait_for_calls(want: u32) {
        let t0 = std::time::Instant::now();
        while CALLS.load(Ordering::SeqCst) < want && t0.elapsed() < std::time::Duration::from_secs(5) {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }

    #[test]
    fn the_button_asks_first_and_only_a_yes_starts_the_call() {
        let ctx = egui::Context::default();
        let mut st = DevUi { db2_missing: Some(true), ..Default::default() };
        let before = CALLS.load(Ordering::SeqCst);
        assert!(at(&frame(&ctx, &mut st, 0, vec![]), "Set up the reset").is_some(), "the row shows the button when a reset is missing");
        // the button opens Harvesta's own question: nothing runs yet
        let mut n = click(&ctx, &mut st, 1, "Set up the reset");
        assert!(st.db2_confirm, "the question is open");
        let texts = frame(&ctx, &mut st, n, vec![]);
        n += 1;
        for t in [crate::install::consent::DB2_SETUP_TITLE, crate::install::consent::DB2_SETUP_YES, "No"] {
            assert!(at(&texts, t).is_some(), "{t} in {texts:?}");
        }
        assert!(texts.iter().any(|(t, _)| t == crate::install::consent::DB2_SETUP_BODY), "the question says what happens and that No keeps everything working");
        std::thread::sleep(std::time::Duration::from_millis(100));
        assert_eq!(CALLS.load(Ordering::SeqCst), before, "asking starts nothing");
        // Yes: the call runs, once, on its own thread
        n = click(&ctx, &mut st, n, crate::install::consent::DB2_SETUP_YES);
        wait_for_calls(before + 1);
        assert_eq!(CALLS.load(Ordering::SeqCst), before + 1, "Yes starts setup_db2_reset''s stand-in exactly once");
        assert!(!st.db2_confirm);
        // its answer is read on a later frame: the row says it is set up and the button is gone
        let mut texts = Vec::new();
        for k in 0..60 {
            texts = frame(&ctx, &mut st, n + k, vec![]);
            if st.db2_said.is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(matches!(st.db2_said, Some(Ok(()))));
        assert_eq!(st.db2_missing, Some(false));
        assert!(at(&texts, "The reset is set up.").is_some(), "{texts:?}");
        assert!(at(&frame(&ctx, &mut st, n + 100, vec![]), "Set up the reset").is_none(), "no button once it is set up");
        assert_eq!(CALLS.load(Ordering::SeqCst), before + 1);
    }

    #[test]
    fn no_leaves_everything_as_it_was_and_the_window_closing_does_not_ask_windows() {
        let ctx = egui::Context::default();
        let mut st = DevUi { db2_missing: Some(true), ..Default::default() };
        let mut n = click(&ctx, &mut st, 0, "Set up the reset");
        assert!(st.db2_confirm);
        // No: the question closes, no call, the button is back, nothing was set up
        n = click(&ctx, &mut st, n, "No");
        assert!(!st.db2_confirm && st.db2_setup_rx.is_none() && st.db2_said.is_none(), "No starts nothing");
        assert!(at(&frame(&ctx, &mut st, n, vec![]), "Set up the reset").is_some());
        // the question left open (the window is closed, as the user may): still nothing runs
        click(&ctx, &mut st, n + 1, "Set up the reset");
        assert!(st.db2_confirm);
        // (the call counter is shared with the Yes test, which runs at the same time: this row's own state says nothing was started)
        assert!(st.db2_setup_rx.is_none() && st.db2_said.is_none(), "No and closing the window create no task");
        drop(st);
    }

    #[test]
    fn the_row_is_not_shown_when_no_reset_is_missing() {
        let ctx = egui::Context::default();
        let mut st = DevUi { db2_missing: Some(false), ..Default::default() };
        let texts = frame(&ctx, &mut st, 0, vec![]);
        assert!(at(&texts, "Set up the reset").is_none() && at(&texts, "Sound card reset").is_none(), "{texts:?}");
    }
}