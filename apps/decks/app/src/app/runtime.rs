use super::*;

impl App {

    pub fn start_audio(&mut self) {
        // HV-065: the visual tests build an App with no sound card (visual_tests.rs)
        if HEADLESS.load(Ordering::SeqCst) {
            return;
        }
        self.audio = None;
        {
            // the audio engine gets every change first (headphone routing ...), then the
            // supervisor closes the old streams and opens the new ones
            let e = self.engine.clone();
            let mut eng = e.lock().unwrap();
            // the chosen device's output routing, when its channel count is known
            let drv = audio::driver();
            let want = self.main_device.clone();
            if let Some(d) = self.dev_infos.iter().find(|d| d.host == drv && Some(&d.name) == want.as_ref()).cloned() {
                self.route_for_device(&mut eng, &d.name, d.outputs);
            }
            self.link.push(&mut eng);
        }
        // HV-031: Mix Recorder > Source External opens its input pair with the device
        // HV-079: the Loop Recorder's External source also takes that input pair
        let lr_ext = {
            let eng = self.engine.lock().unwrap();
            eng.mixing == MixingMode::External
                && (eng.looprec.source == crate::looprec::Source::Ext
                    // HV-156 (iv): a Loop Deck loop that records Ext takes the same input pair
                    || eng.loopdecks.iter().flatten().any(|ld| ld.lanes.iter().any(|l| l.src_deck.is_none() && l.rec.source == crate::looprec::Source::Ext)))
        };
        recorder::set_capture_input((self.prefs.rec_external || lr_ext).then_some(self.prefs.rec_input));
        let r = self.audio_sys.open(self.main_device.as_deref(), self.phones_device.as_deref());
        self.audio_version = self.audio_sys.status.lock().map(|s| s.version).unwrap_or(0);
        match r {
            Ok(a) => {
                self.audio_status = a.description.clone();
                if self.engine.lock().unwrap().routing != Routing::Off {
                    self.message = format!("Headphones: {}", a.phones_status);
                }
                self.audio = Some(a);
            }
            Err(e) => {
                // the supervisor keeps trying (until another device is chosen) and says what it
                // is waiting for: "Waiting for <device>: <reason>"
                let s = self.audio_sys.status.lock().map(|s| s.clone()).unwrap_or_default();
                self.audio_status = if s.description.is_empty() { format!("NO AUDIO ({e})") } else { s.description };
                self.audio_banner = s.banner;
                if let Some(m) = s.message {
                    self.message = m;
                }
            }
        }
    }

    /// The output routing of `device` (remembered, or its default) into the engine.
    pub fn route_for_device(&mut self, eng: &mut Engine, device: &str, outputs: u16) {
        eng.outputs = self.dev_mem.map_for(device, outputs);
        self.routed_for = Some(device.to_string());
    }

    /// Output channels of the open sound card (2 while none is open).
    pub fn out_channels(&self) -> u16 {
        let n = self.audio_sys.status.lock().map(|s| s.channels).unwrap_or(0);
        if n > 0 { n } else { 2 }
    }

    /// The device list for Audio Setup: the watcher's when it has looked, else listed here.
    pub fn refresh_devices(&mut self) {
        let drv = audio::driver();
        let known: Vec<String> = self.dev_infos.iter().filter(|d| d.host == drv).map(|d| d.name.clone()).collect();
        self.devices = if known.is_empty() { audio::list_outputs() } else { known };
        self.phones_devices = audio::list_default_outputs();
    }

    /// The device watcher's newest list: Audio Setup's devices, and the External offer when a
    /// multichannel card appears while mixing internally (manual 318-330).
    pub(crate) fn device_watch_step(&mut self, eng: &mut Engine) {
        match self.watcher.as_ref().and_then(|w| w.poll()) {
            Some(list) => self.take_device_list(list, eng),
            None => {
                if self.db2_asked || self.auto_recheck_due(eng.mixing) {
                    self.auto_setup_step(eng, "the mixer is there and no audio set-up was chosen yet");
                }
            }
        }
    }

    /// HV-047: while the DB2's driver is listed but not set up (its mixer not on USB yet, or
    /// just arriving), look again every second: the device list may not change once more when
    /// the mixer is plugged in.
    pub(crate) fn auto_recheck_due(&mut self, mixing: MixingMode) -> bool {
        if self.audio_by_user || self.watcher.is_none() {
            return false;
        }
        let now = std::time::Instant::now();
        if self.auto_check_at.is_some_and(|t| now < t) {
            return false;
        }
        self.auto_check_at = Some(now + std::time::Duration::from_secs(1));
        let seen = self.seen_devices();
        let Some(db2) = crate::outputs::db2_asio(&seen) else { return false };
        let drv = audio::driver();
        !CurrentSetup { driver: &drv, device: self.main_device.as_deref(), mixing }.is_db2_setup(db2)
    }

    pub(crate) fn seen_devices(&self) -> Vec<SeenDevice> {
        self.dev_infos.iter().map(|d| SeenDevice { host: d.host.clone(), name: d.name.clone(), outputs: d.outputs }).collect()
    }

    /// HV-047: set up the Xone:DB2 by itself (outputs::AutoSetup) from the newest device list,
    /// or as asked by "Use the Xone:DB2 set-up". True when it was set up.
    pub fn auto_setup_step(&mut self, eng: &mut Engine, why: &str) -> bool {
        let seen = self.seen_devices();
        if std::mem::take(&mut self.db2_asked) {
            let Some(d) = crate::outputs::db2_asio(&seen).cloned() else {
                crate::health::event("auto_setup", "Use the Xone:DB2 set-up: its ASIO driver is not listed; nothing changed");
                self.message = "The mixer's ASIO driver is not listed: is it installed? Nothing changed.".into();
                return false;
            };
            // the user hands the choice back: the DB2's own routing again, and set up by itself
            // from now on (also after a replug)
            self.audio_by_user = false;
            self.dev_mem.remember_map(&d.name, crate::outputs::OutputMap::for_device(&d.name, d.outputs));
            self.apply_db2_setup(eng, &d, "asked for in Preferences (Use the mixer set-up)");
            return true;
        }
        // the mixer's USB presence (a SetupAPI query, nothing opened), asked only when its
        // driver is listed
        let on_usb = if crate::outputs::db2_asio(&seen).is_some() { crate::db2::present() } else { None };
        let drv = audio::driver();
        let now = CurrentSetup { driver: &drv, device: self.main_device.as_deref(), mixing: eng.mixing };
        match self.auto_setup.step(&seen, on_usb, self.audio_by_user, now) {
            AutoStep::Apply(d) => {
                self.apply_db2_setup(eng, &d, why);
                true
            }
            AutoStep::KeepUsers(d) => {
                let main = self.main_device.clone().unwrap_or_else(|| "the system default".into());
                crate::health::event("auto_setup", &format!("{} is there; the user's own audio set-up stays ({main} on {drv}, {} mixing)", d.name, eng.mixing.key()));
                false
            }
            AutoStep::Nothing => false,
        }
    }

    /// The DB2 set-up: its ASIO driver, External mixing, 48 kHz, 512 frames and its routing
    /// (remembered, else A 1/2, C 3/4, B 5/6, D 7/8). The supervisor opens it (and waits for it
    /// while its mixer is not on USB).
    pub(crate) fn apply_db2_setup(&mut self, eng: &mut Engine, d: &SeenDevice, why: &str) {
        let map = self.dev_mem.map_for(&d.name, d.outputs);
        let driver_changed = audio::driver() != d.host;
        audio::set_driver(&d.host);
        audio::set_preferred_rate(crate::outputs::DB2_RATE);
        audio::set_preferred_buffer(crate::outputs::DB2_BUFFER);
        self.main_device = Some(d.name.clone());
        eng.mixing = MixingMode::External;
        eng.outputs = map;
        self.dev_mem.remember_map(&d.name, map);
        self.dev_mem.remember_answer(&d.name, true);
        self.routed_for = Some(d.name.clone());
        if self.ext_offer.as_ref().is_some_and(|o| o.name == d.name) {
            self.ext_offer = None;
        }
        if driver_changed {
            // no ASIO stream is open while another driver plays: listing its devices is safe
            self.default_device = audio::default_output_label();
            self.refresh_devices();
        }
        self.restart_audio = true;
        crate::health::event(
            "auto_setup",
            &format!("{why}: {} on {}, External mixing, {} Hz, {} frames, {}", d.name, d.host, crate::outputs::DB2_RATE, crate::outputs::DB2_BUFFER, map.deck_summary()),
        );
        self.message = format!("Mixer set up: External mixing, {}.", map.deck_summary());
        self.save_settings(eng);
    }

    /// A new device list from the watcher: Audio Setup's devices, the DB2 auto set-up (HV-047)
    /// and the External offer when a multichannel card appears while mixing internally (manual
    /// 318-330).
    pub(crate) fn take_device_list(&mut self, list: Vec<audio::DevInfo>, eng: &mut Engine) {
        let seen: Vec<SeenDevice> = list.iter().map(|d| SeenDevice { host: d.host.clone(), name: d.name.clone(), outputs: d.outputs }).collect();
        self.dev_infos = list;
        self.auto_setup_step(eng, "the mixer is there and no audio set-up was chosen yet");
        let drv = audio::driver();
        let names: Vec<String> = self.dev_infos.iter().filter(|d| d.host == drv).map(|d| d.name.clone()).collect();
        // the chosen card is back while another plays in its place (it was not there at the last
        // try): open it again
        let listed = self.main_device.as_ref().is_some_and(|m| names.contains(m));
        if listed && !self.chosen_listed {
            let (connected, open) = self.audio_sys.status.lock().map(|s| (s.connected, s.device.clone())).unwrap_or_default();
            if connected && self.main_device.as_deref() != Some(open.as_str()) {
                crate::health::event("device_returned", &format!("{}: back while {open} plays in its place; switching to it", self.main_device.as_deref().unwrap_or_default()));
                self.restart_audio = true;
            }
        }
        self.chosen_listed = listed;
        if !names.is_empty() {
            self.devices = names;
        }
        if self.ext_offer.is_none() {
            if let Some(d) = self.pickup.step(&seen, eng.mixing, &self.dev_mem) {
                crate::health::event("device_appeared", &format!("{}: {}, {} outputs: External mixing offered", d.host, d.name, d.outputs));
                self.ext_offer = Some(d);
            }
        }
    }

    /// The offer to switch to External mixing (a small window; the app plays on meanwhile).
    pub fn ext_offer_window(&mut self, ctx: &egui::Context, eng: &mut Engine) {
        let Some(d) = self.ext_offer.clone() else { return };
        let map = self.dev_mem.map_for(&d.name, d.outputs);
        let mut answer: Option<bool> = None;
        egui::Window::new("Multichannel sound card")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::RIGHT_BOTTOM, [-16.0, -48.0])
            .show(ctx, |ui| {
                ui.set_max_width(360.0);
                ui.label(egui::RichText::new(format!("{}  ({}, {} outputs)", d.name, d.host, d.outputs)).strong());
                ui.label("Switch Mixing Mode to External? Each deck then plays on its own output pair, and the outside mixer does EQ, faders and crossfader.");
                ui.label(egui::RichText::new(format!("Routing: {}", map.deck_summary())).color(TEXT_DIM));
                ui.horizontal(|ui| {
                    if ui.button("Switch to External").clicked() {
                        answer = Some(true);
                    }
                    if ui.button("Keep Internal").clicked() {
                        answer = Some(false);
                    }
                });
            });
        let Some(yes) = answer else { return };
        self.ext_offer = None;
        self.dev_mem.remember_answer(&d.name, yes);
        // the user's own answer: the DB2 auto set-up leaves the audio set-up alone (HV-047)
        self.audio_by_user = true;
        if yes {
            // this card on its driver, External mixing with its routing
            audio::set_driver(&d.host);
            self.main_device = Some(d.name.clone());
            eng.mixing = MixingMode::External;
            eng.outputs = map;
            self.dev_mem.remember_map(&d.name, map);
            self.routed_for = Some(d.name.clone());
            self.default_device = audio::default_output_label();
            self.refresh_devices();
            self.restart_audio = true;
            self.message = format!("External mixing on {}: {}.", d.name, map.deck_summary());
        }
        self.save_settings(eng);
    }

    /// The sound card was lost or came back (the audio supervisor reopens it by itself).
    pub(crate) fn audio_status_step(&mut self, eng: &mut Engine) {
        let s = match self.audio_sys.status.lock() {
            Ok(s) if s.version != self.audio_version => s.clone(),
            _ => return,
        };
        self.audio_version = s.version;
        // another card took over (or the chosen one opened): its own routing
        if s.connected && !s.device.is_empty() && self.routed_for.as_deref() != Some(s.device.as_str()) {
            self.route_for_device(eng, &s.device, s.channels);
        }
        self.audio_status = s.description.clone();
        self.audio = s.connected.then(|| AudioOut { description: s.description.clone(), phones_status: s.phones_status.clone() });
        self.audio_banner = s.banner.clone();
        if let Some(m) = s.message {
            self.message = m;
        }
    }

    /// The banner while the sound card is lost or not responding. It blocks nothing: every
    /// control still works on the mirror, and the audio engine takes the changes in meanwhile
    /// (a deck started now plays as soon as the sound is back).
    pub(crate) fn audio_banner(&self, ctx: &egui::Context) {
        let Some(text) = &self.audio_banner else { return };
        egui::Area::new(egui::Id::unique("audio_banner"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_TOP, [0.0, 30.0])
            .interactable(false)
            .show(ctx, |ui| {
                egui::Frame::new().fill(egui::Color32::from_rgb(170, 30, 22)).corner_radius(3.0).inner_margin(egui::Margin::symmetric(14, 7)).show(ui, |ui| {
                    // HV-136: in booth mode the screen is one colour, so a warning also ends with " !"
                    let text = crate::darkbooth::cue_word(true, self.prefs.booth_on, text);
                    ui.label(egui::RichText::new(text).color(egui::Color32::WHITE).size(15.0).strong());
                });
            });
    }

    /// HV-088: DJ power mode in the frame: the ticks applied when they change (the first frame
    /// starts it), the battery and plan followed, and the idle close's clock.
    /// HV-237: WHEN the ticked DJ power mode features are applied. Today: from the first frame, for every start
    /// (A1). Only while a deck plays would be `any_playing(eng)` (A2); once a stream is open, the audio status
    /// (A3, as the HV-044 plan tick). The one place to change it.
    pub(crate) fn dj_apply_moment(&self, _eng: &Engine) -> bool {
        true
    }

    pub(crate) fn dj_step(&mut self, ctx: &egui::Context, eng: &Engine) {
        use crate::djmode::{Feature, Idle};
        let now = std::time::Instant::now();
        // a soak's `--dj-mode` settings, else the user's
        let s = self.dj_test.clone().unwrap_or_else(|| self.prefs.dj.clone());
        let ticks = s.ticks;
        if self.dj_ui.applied != Some(ticks) && self.dj_apply_moment(eng) {
            let mut before = crate::djmode::DjSettings::none();
            if let Some(t) = self.dj_ui.applied {
                before.ticks = t;
            } else if self.dj_test.is_some() {
                crate::health::event("dj_mode", &format!("on for this test run only (--dj-mode): {} features applied, put back at the end of the run", crate::djmode::ALL.iter().filter(|f| s.on(**f)).count()));
            } else if s.any_on() {
                crate::health::event("dj_mode", "on: DECKS started, the ticked features are applied");
            }
            self.dj.apply(&s);
            self.dj_ui.applied = Some(ticks);
            // Close other apps never runs by itself: its list is shown for confirmation
            if s.on(Feature::CloseApps) && !before.on(Feature::CloseApps) {
                self.dj_ui.close_list = Some(self.dj.close_candidates(&s.keep));
            }
        }
        self.dj.tick(now);
        let playing = any_playing(eng);
        crate::track::DECKS_PLAYING.store(playing, std::sync::atomic::Ordering::Relaxed);
        let recording = self.recording.is_some();
        let input = ctx.input(|i| !i.events.is_empty() || i.pointer.is_moving() || i.pointer.any_down());
        if input || playing || recording {
            self.dj_ui.last_input = now;
        }
        let d = &s;
        self.dj_ui.idle = crate::djmode::idle_decision(d.idle_close, playing, recording, self.dj_ui.last_input, now, d.idle_minutes);
        if self.dj_ui.idle == Idle::Close && !self.dj_ui.closing {
            self.dj_ui.closing = true;
            crate::health::event("dj_mode", &format!("idle close: no deck played, nothing was recorded and there was no input for {} min: DECKS closes", d.idle_minutes));
            note_close("DJ power mode's idle close (no deck played and no input for the set time)");
            crate::crash::clean_exit();
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            ctx.request_repaint();
        }
    }

    /// HV-088: what DJ power mode shows over the decks: on battery, the idle close's countdown
    /// (with Cancel) and the close-other-apps list for confirmation.
    pub(crate) fn dj_banners(&mut self, ctx: &egui::Context) {
        let white = |t: &str| egui::RichText::new(t).color(egui::Color32::WHITE).size(15.0).strong();
        let frame = |fill| egui::Frame::new().fill(fill).corner_radius(3.0).inner_margin(egui::Margin::symmetric(14, 7));
        if self.dj.on_battery() {
            egui::Area::new(egui::Id::unique("dj_battery")).order(egui::Order::Foreground).anchor(egui::Align2::CENTER_TOP, [0.0, 64.0]).interactable(false).show(ctx, |ui| {
                frame(egui::Color32::from_rgb(190, 110, 10)).show(ui, |ui| {
                    ui.label(white(&crate::darkbooth::cue_word(true, self.prefs.booth_on, "On battery: the charger is unplugged. Plug it in before the set (Windows saves power on battery).")));
                });
            });
        }
        if let crate::djmode::Idle::Countdown(left) = self.dj_ui.idle {
            let mut cancel = false;
            let text = format!("Nothing has played for {} min: DECKS closes in {left} s.", self.prefs.dj.idle_minutes);
            egui::Area::new(egui::Id::unique("dj_idle")).order(egui::Order::Foreground).anchor(egui::Align2::CENTER_TOP, [0.0, 98.0]).show(ctx, |ui| {
                frame(egui::Color32::from_rgb(28, 84, 150)).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(white(&text));
                        ui.add_space(10.0);
                        cancel = ui.button("Cancel").clicked();
                    });
                });
            });
            if cancel {
                self.dj_ui.last_input = std::time::Instant::now();
                self.dj_ui.idle = crate::djmode::Idle::Waiting;
                crate::health::event("dj_mode", "idle close: cancelled");
            }
        }
        let Some(list) = self.dj_ui.close_list.clone() else { return };
        let mut open = true;
        let mut confirm = false;
        let mut done = false;
        egui::Window::new("Close other apps").collapsible(false).resizable(false).open(&mut open).show(ctx, |ui| {
            if list.is_empty() {
                ui.label("No other app would be closed (Windows, security software, DECKS and the keep list are never touched).");
                done = ui.button("OK").clicked();
                return;
            }
            ui.label("These apps would be asked to close, the way their own close button does.\nAn app with unsaved work asks you first; nothing is force-closed.");
            ui.add_space(4.0);
            egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                for w in &list {
                    ui.label(format!("{}  —  {}", w.exe_name(), w.title));
                }
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                confirm = ui.button(egui::RichText::new(format!("Close these {} app window(s)", list.len())).strong()).clicked();
                if ui.button("Not now").clicked() {
                    crate::health::event("dj_mode", "close other apps: the list was shown; Not now was chosen");
                    done = true;
                }
            });
        });
        if confirm {
            let n = self.dj.close_confirmed(&list, &self.prefs.dj.keep);
            self.message = format!("Close other apps: {n} app window(s) were asked to close.");
            done = true;
        }
        if done || !open {
            self.dj_ui.close_list = None;
        }
    }

    /// HV-088: DJ power mode's status (the Power page and the pre-gig check).
    pub fn dj_status(&self) -> crate::djmode::Status {
        // soak and screenshot runs leave Windows alone: say so rather than "nothing ticked".
        // rc.42: also while the soak is taken out for its own frame (`soak_step`), which is when
        // its unattended pre-gig check (HARVESTA_PREGIG=1) asks: the run-wide test-run flag
        // (`NO_SAVE`, set by main for every soak and screenshot run) says so then
        // a soak with `--dj-mode` has it on: its real state
        if self.dj_test.is_some() && self.shot_path.is_none() {
            return self.dj.status();
        }
        if self.shot_path.is_some() || self.soak.is_some() || !saving_allowed() {
            let n = crate::djmode::ALL.iter().filter(|f| self.prefs.dj.on(**f)).count() + self.prefs.dj.idle_close as usize;
            return crate::djmode::Status { items: Vec::new(), test_run_ticks: n, test_run: true };
        }
        self.dj.status()
    }

    /// The reminder that a downloaded update is ready (update.rs). It shows only while no deck
    /// plays, so it never appears in the middle of a set; Later hides it until the next start.
    pub(crate) fn update_banner(&mut self, ctx: &egui::Context, eng: &Engine) {
        if self.update_later || self.audio_banner.is_some() || any_playing(eng) {
            return;
        }
        // HV-159: a newer version is found but its download is held (DJ mode on all session): say so, one click downloads
        if let Some(version) = self.updater.waiting() {
            egui::Area::new(egui::Id::unique("update_available_banner"))
                .order(egui::Order::Foreground)
                .anchor(egui::Align2::CENTER_TOP, [0.0, 30.0])
                .show(ctx, |ui| {
                    egui::Frame::new().fill(egui::Color32::from_rgb(28, 84, 150)).corner_radius(3.0).inner_margin(egui::Margin::symmetric(14, 7)).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new(format!("DECKS v{} is available. Download now?", crate::update::short(&version))).color(egui::Color32::WHITE).size(15.0).strong());
                            ui.add_space(10.0);
                            if ui.button("Download now").clicked() {
                                self.updater.download_now();
                            }
                            if ui.button("Later").on_hover_text("Reminds you again at the next start.").clicked() {
                                self.update_later = true;
                            }
                        });
                    });
                });
            return;
        }
        let Some((version, notes)) = self.updater.ready() else { return };
        egui::Area::new(egui::Id::unique("update_banner"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_TOP, [0.0, 30.0])
            .show(ctx, |ui| {
                egui::Frame::new().fill(egui::Color32::from_rgb(28, 84, 150)).corner_radius(3.0).inner_margin(egui::Margin::symmetric(14, 7)).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let text = format!("DECKS v{} is ready to install.", crate::update::short(&version));
                        let l = ui.label(egui::RichText::new(text).color(egui::Color32::WHITE).size(15.0).strong());
                        if !notes.is_empty() {
                            l.on_hover_text(format!("What's new:
{}", notes.join("
")));
                        }
                        ui.add_space(10.0);
                        if ui.button("Install and restart").clicked() {
                            self.install_update(ctx);
                        }
                        if ui.button("Later").on_hover_text("Reminds you again at the next start.").clicked() {
                            self.update_later = true;
                        }
                    });
                });
            });
    }

    /// Update status, Check Now and Install and restart (Preferences > Global Settings, About).
    pub fn update_controls(&mut self, ui: &mut egui::Ui, eng: &Engine) {
        let state = self.updater.state();
        ui.label(state.text());
        ui.horizontal(|ui| {
            let busy = matches!(state, crate::update::State::Checking | crate::update::State::Downloading { .. });
            if ui.add_enabled(!busy, egui::Button::new("Check Now")).clicked() {
                self.updater.check_now();
            }
            if matches!(state, crate::update::State::Ready { .. }) {
                let playing = any_playing(eng);
                let b = ui.add_enabled(!playing, egui::Button::new("Install and restart"));
                if b.on_disabled_hover_text("Stop all decks first.").clicked() {
                    self.install_update(ui.ctx());
                }
                if let crate::update::State::Ready { version, .. } = &state {
                    if ui.button("Skip this version").on_hover_text("Never offer this version again (not downloaded, not installed).").clicked() {
                        crate::rollback::skip(version);
                        self.updater.check_now();
                    }
                }
            }
            // HV-119: the kept earlier version, one click away (reads one small file)
            if let Some(words) = crate::rollback::row() {
                let playing = any_playing(eng);
                let b = ui.add_enabled(!playing, egui::Button::new(words));
                if b.on_disabled_hover_text("Stop all decks first.").clicked() {
                    // a version older than 1.0.1 offers the update again: say so first
                    match crate::rollback::go_back_ask() {
                        Some(text) => self.ask(&text, crate::ui_dialogs::Confirm::GoBackVersion),
                        None => self.go_back_version(ui.ctx()),
                    }
                }
            }
            if ui.link("Release notes").clicked() {
                ui.ctx().open_url(egui::OpenUrl::new_tab(crate::update::RELEASES_PAGE));
            }
        });
    }

    /// HV-119: puts the kept version back and restarts into it.
    pub(crate) fn go_back_version(&mut self, ctx: &egui::Context) {
        match crate::rollback::go_back() {
            Ok(v) => {
                crate::update::request_restart();
                self.message = format!("Going to v{}: DECKS restarts.", crate::update::short(&v));
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Err(e) => self.message = e,
        }
    }

    /// Puts the downloaded update in place and closes the app; main() starts the new version
    /// once the collection is saved and the sound card is closed.
    pub(crate) fn install_update(&mut self, ctx: &egui::Context) {
        match crate::update::install() {
            Ok(v) => {
                self.message = format!("Installing v{}: DECKS restarts.", crate::update::short(&v));
                note_close("Install and restart (an update was put in place)");
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Err(e) => self.message = format!("The update could not be installed: {e}"),
        }
    }

    pub fn save_settings(&self, eng: &Engine) {
        let mut xf_sides = [XfSide::Left; NDECKS];
        for d in 0..NDECKS {
            xf_sides[d] = eng.decks[d].xf_side;
        }
        Settings {
            four_decks: self.four_decks,
            layout: self.mx.real_layout.unwrap_or(self.layout),
            global: self.global,
            eq_type: eng.eq_type,
            routing: eng.routing,
            main_device: self.main_device.clone(),
            phones_device: self.phones_device.clone(),
            xf_sides,
            bpm_preset: track::bpm_preset(),
            auto_fade_secs: eng.auto_fade_secs,
            bend_sens: eng.bend_sens,
            beat_sync: eng.beat_sync,
            key_open: track::key_open(),
            phase_sync_exit: eng.phase_sync_on_exit,
            sync_to_clock: eng.sync_to_clock,
            loop_kl_limit: eng.loop_kl_limit,
            snap: eng.snap,
            quant: eng.quant,
            prefs: {
                // Layout Manager: preference changes are saved into the active layout
                let mut p = self.prefs.clone();
                let a = p.layouts.active;
                if let Some(l) = p.layouts.list.get_mut(a) {
                    l.base = self.mx.real_layout.unwrap_or(self.layout);
                    l.capture(&self.prefs, self.global);
                }
                p
            },
            fx: eng.fx.save_kv(),
            mx: crate::ui_master::mixer_kv(eng),
            devices: {
                // the routing being edited belongs to the open card
                let mut m = self.dev_mem.clone();
                if let Some(d) = &self.routed_for {
                    m.remember_map(d, eng.outputs);
                }
                m
            },
            audio_by_user: self.audio_by_user,
        }
        .save();
    }

    /// Use loaded preferences (after Import).
    /// rc.34: `e` is the engine the frame already holds (Import runs inside the frame); locking
    /// `self.engine` here again waited for ever on the frame's own lock.
    pub fn apply_settings(&mut self, s: Settings, e: &mut Engine) {
        {
            e.routing = s.routing;
            e.eq_type = s.eq_type;
            e.auto_fade_secs = s.auto_fade_secs;
            e.bend_sens = s.bend_sens;
            e.beat_sync = s.beat_sync;
            e.phase_sync_on_exit = s.phase_sync_exit;
            e.sync_to_clock = s.sync_to_clock;
            e.loop_kl_limit = s.loop_kl_limit;
            e.snap = s.snap;
            e.quant = s.quant;
            for d in 0..NDECKS {
                e.decks[d].xf_side = s.xf_sides[d];
                e.decks[d].stems_debleed = s.prefs.stems_debleed;
            }
            e.fx.reset_prefs();
            for (k, v) in &s.fx {
                e.fx.load_kv(k, v);
            }
            e.fx.apply_loaded();
            for (k, v) in &s.mx {
                crate::ui_master::load_mixer_kv(e, k, v);
            }
        }
        track::set_bpm_preset(s.bpm_preset);
        track::set_key_open(s.key_open);
        self.layout = s.layout;
        self.global = s.global;
        self.four_decks = s.layout.clamp_decks(s.prefs.decks) == 4;
        self.main_device = s.main_device;
        self.phones_device = s.phones_device;
        self.prefs = s.prefs;
        self.dev_mem = s.devices;
        self.audio_by_user = s.audio_by_user;
        self.routed_for = None;
        self.restart_audio = true;
    }

    /// Decks the screen layout draws now: the layout's deck count (Preferences > Decks Layout),
    /// or the most of them it can draw (the Browser layout of Maximize Browser has 2).
    pub fn shown_decks(&self) -> usize {
        self.layout.clamp_decks(self.prefs.decks) as usize
    }
    /// Keep `four_decks` in step with the deck count after a layout or count change.
    pub fn sync_decks(&mut self) {
        self.four_decks = self.shown_decks() == 4;
    }
    /// Show a screen layout with the settings of its (first) Personal Layout (--layout).
    pub fn set_screen_layout(&mut self, l: Layout) {
        let layouts = &mut self.prefs.layouts;
        if let Some(i) = layouts.list.iter().position(|x| x.base == l) {
            layouts.active = i;
        }
        if let Some(c) = layouts.current().cloned() {
            c.apply(&mut self.prefs, &mut self.global);
            if let Some(s) = c.skin {
                s.apply(&mut self.vinyl);
            }
        }
        self.layout = l;
        self.sync_decks();
    }

    /// Where mix recordings go (Preferences > Mix Recorder > Directory).
    pub fn rec_dir(&self) -> PathBuf {
        self.prefs.rec_dir.clone().unwrap_or_else(recorder::default_folder)
    }

    pub fn spawn_track_load(&self, idx: usize) -> Receiver<Result<Track, String>> {
        let e = self.entries[idx].clone();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            crate::sys::load_thread_priority();
            let r = match e.source {
                Source::Demo(i) => {
                    let d = &DEMOS[i];
                    Ok(track::demo_track(d.title, d.bpm, d.bars, d.root, d.style))
                }
                Source::File => match &e.path {
                    // (the preview player plays from the whole song in memory, never a stream)
                    Some(p) => track::load_file_whole(p, e.title.clone(), e.artist.clone()),
                    None => Err("missing file".into()),
                },
            };
            let _ = tx.send(r);
        });
        rx
    }

    /// rc.41 (rc.40 soak on the Yoga: a 107-180 ms frame at every load, all in "load: prepare"):
    /// a deck load whose track the collection will take a new analysis from (Analyze on load,
    /// or not analysed yet: `prepare_loaded`) gets that result made on the load worker, the
    /// auto gain's loudness over the whole song, the overview stripe and its file, instead of on
    /// the user interface's thread when the track arrives.
    pub fn spawn_deck_load(&self, idx: usize, stems_wanted: bool) -> Receiver<Result<(Track, Option<crate::library::AnalysisResult>), String>> {
        let e = self.entries[idx].clone();
        let on_load = self.lib.prefs.analyze_on_load;
        let markers = self.lib.prefs.auto_markers;
        let want = crate::browser_logic::new_analysis_wanted(&e, on_load);
        let stripe_key = crate::library::entry_ref(&e);
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            crate::sys::load_thread_priority();
            let r = match e.source {
                Source::Demo(i) => {
                    let d = &DEMOS[i];
                    Ok(track::demo_track(d.title, d.bpm, d.bars, d.root, d.style))
                }
                Source::File => match &e.path {
                    // HV-144(b): a song over 10 minutes streams, unless stems are wanted on it and it is short enough for stems (20
                    // minutes, HV-098): the stems path stays whole-song, as before
                    Some(p) if track::probe_seconds(p).is_some_and(|s| crate::stream::keep_whole_for_stems(stems_wanted, s)) => track::load_file_whole(p, e.title.clone(), e.artist.clone()),
                    Some(p) => track::load_file(p, e.title.clone(), e.artist.clone()),
                    None => Err("missing file".into()),
                },
            };
            let r = r.map(|mut t| {
                let res = want.then(|| {
                    // as prepare_loaded does before it takes the result
                    if markers == 0 {
                        t.grid_offset = 0.0;
                    }
                    let res = crate::library::result_of(&t);
                    crate::library::save_stripe(&stripe_key, &res.stripe);
                    res
                });
                // the stripe the first frame draws (a pass over the whole song, 1 to 3 s): made here, on the
                // loader's thread, so the user interface thread finds it in the cache (HV-021)
                crate::stripe::precompute(&t, crate::widgets::wave_mode().index());
                (t, res)
            });
            let _ = tx.send(r);
        });
        rx
    }

    pub fn request_load(&mut self, deck: usize, idx: usize, eng: &mut Engine, autoplay: bool) {
        if self.prefs.loading_only_stopped && eng.decks[deck].playing {
            self.message = format!("Deck {} is playing. Stop it first (or load into another deck).", deck_name(deck));
            self.deck_warning(deck, "Deck is playing: loading only into stopped decks");
            return;
        }
        // HV-020: a Remix Deck takes the file into a cell (or a Remix Set as its set)
        if self.prefs.remix_flavor[deck] && self.remix_load_entry(deck, idx, eng) {
            return;
        }
        if self.prefs.live_flavor[deck] {
            self.message = format!("Deck {} is a Live Input deck: set it to Track Deck to load a track", deck_name(deck));
            return;
        }
        if self.prefs.loop_flavor[deck] {
            self.message = format!("Deck {} is a Loop Deck: set it to Track Deck to load a track (a saved loop loads from the Loop Recorder's list)", deck_name(deck));
            return;
        }
        // Duplicate Deck when loading same track: the track and its playback position are
        // copied from the deck that has it (manual 6729-6732)
        if self.prefs.duplicate_same {
            if let Some(src) = (0..NDECKS).find(|&s| s != deck && eng.decks[s].lib_idx == Some(idx) && eng.decks[s].track.is_some()) {
                self.duplicate_deck(src, deck, eng);
                return;
            }
        }
        self.start_load(deck, idx, autoplay, false);
    }

    /// HV-087: the facts that decide whether files can be dragged in from Explorer, logged once
    /// from the first frame (the window's thread, after winit has set up its window and OLE):
    /// an elevated ("run as administrator") process gets no drops from Explorer, and the window
    /// thread must be an STA.
    pub(crate) fn dnd_startup_check(&mut self) {
        let elevated = crate::sys::process_elevated();
        let el = match elevated {
            Some(true) => "elevated (run as administrator): Windows blocks drops from Explorer",
            Some(false) => "not elevated",
            None => "elevation not known",
        };
        crate::health::event("startup_dnd", &format!("{el}; window thread COM apartment {}", crate::sys::com_apartment()));
        if elevated == Some(true) {
            self.message = "DECKS is running as administrator: Windows blocks dragging files in from Explorer".into();
        }
    }

    /// A track dropped on a deck (drag and drop from the browser): loads it and moves the deck
    /// focus there. A load by menu or button leaves the focus where it was (1.F10, refined).
    pub fn drop_load(&mut self, deck: usize, idx: usize, eng: &mut Engine) {
        self.request_load(deck, idx, eng, false);
        if self.loading[deck].as_ref().is_some_and(|p| p.idx == idx) || eng.decks[deck].lib_idx == Some(idx) {
            self.lib.focus_deck = deck;
        }
    }

    pub(crate) fn start_load(&mut self, deck: usize, idx: usize, autoplay: bool, force: bool) {
        // the stem gesture, as `poll` reads it when the load is done: stems (or live stems) may be wanted on this song
        let alt0 = self.load_alt;
        let as_stem = if self.soak_plain { self.prefs.stem_flavor[deck] } else { alt0 == self.prefs.stem_on_alt };
        let stems_wanted = as_stem || self.prefs.stem_flavor[deck];  // (stems_live was folded into stems_speed on integration; its old default was off, so the streaming gate stays as before)
        let rx = self.spawn_deck_load(idx, stems_wanted);
        self.message = format!("Loading \"{}\" into deck {}…", self.entries[idx].title, deck_name(deck));
        let alt = std::mem::take(&mut self.load_alt);
        self.loading[deck] = Some(PendingLoad { idx, rx, autoplay, force, alt });
    }

    /// Duplicate Deck (drag from a deck header onto another deck, or loading the same track).
    pub fn duplicate_deck(&mut self, from: usize, to: usize, eng: &mut Engine) {
        if from == to || eng.decks[from].track.is_none() {
            return;
        }
        if self.prefs.loading_only_stopped && eng.decks[to].playing {
            self.message = format!("Deck {} is playing. Stop it first (or load into another deck).", deck_name(to));
            return;
        }
        eng.duplicate(from, to);
        self.dui.edits_seen[to] = eng.decks[to].edits;
        self.loading[to] = None;
        self.message = format!("Deck {} duplicated to deck {}.", deck_name(from), deck_name(to));
    }

    /// HV-144(b): a streamed song that has no saved analysis is analysed whole, once, in a background job: the song is decoded,
    /// tempo, grid and key are found as for any song, the result is saved, and the buffer is freed. The job waits (and the song
    /// keeps its neutral grid) when the decode would take the decks over 60 % of the computer's RAM.
    pub(crate) fn start_stream_analysis(&mut self, t: &Track, idx: usize, d: usize, eng: &mut Engine) {
        let Some(path) = self.entries.get(idx).and_then(|e| e.path.clone()) else { return };
        if crate::track::has_saved_analysis_and_wave(&path) {
            return;
        }
        // until the analysis lands the grid is a neutral one: SYNC, QUANT, SNAP, beat jumps and beat loops stay off, and a SYNC that
        // was on does not stay on to engage itself later (not when only the waveform is missing: the saved grid is the song's)
        if crate::track::saved_analysis_version(&path) != Some(crate::track::CURRENT_ANALYSIS_VERSION) {
            eng.decks[d].analysing = true;
            eng.decks[d].sync = false;
        }
        // the decode, and the copies the analysis makes of it, at about three times the song
        let need = crate::memguard::track_bytes(t.frames) * 3;
        if let Some(total) = crate::sys::total_ram_bytes() {
            if need as f64 > total as f64 * 0.6 {
                crate::health::event("stream_analysis", &format!("{}: not started, it would need about {:.1} GB of {:.0} GB", path.display(), need as f64 / 1e9, total as f64 / 1e9));
                self.message = format!("Deck {}: \"{}\" is not analysed: that needs about {:.1} GB of memory. SYNC and beat tools stay off. Analyse it later: right-click it in the browser > Analyze.", deck_name(d), t.title, need as f64 / 1e9);
                return;
            }
        }
        let (tx, rx) = std::sync::mpsc::channel();
        self.lib.reanalyse.stream.push(rx);
        std::thread::spawn(move || {
            crate::sys::load_thread_priority();
            let t0 = std::time::Instant::now();
            let before = crate::sys::process_peak_commit_bytes().unwrap_or(0);
            match crate::track::reanalyse_file_with_gain(&path) {
                Some((d, sr, gain)) => {
                    let peak = crate::sys::process_peak_commit_bytes().unwrap_or(0);
                    crate::health::event("stream_analysis", &format!("{}: {:.2} bpm, key {:?}, in {:.1} s; the process peak commit went from {:.2} to {:.2} GB", path.display(), d.bpm, d.key, t0.elapsed().as_secs_f64(), before as f64 / 1e9, peak as f64 / 1e9));
                    let _ = tx.send((path, d, sr, Some(gain)));
                }
                None => {
                    crate::health::event("stream_analysis", &format!("{}: could not be analysed", path.display()));
                    let _ = tx.send((path, crate::track::Detected { bpm: 0.0, grid_offset: 0.0, key: None }, 0, None));
                }
            }
        });
    }

    /// A finished whole-song analysis of a streamed song: into its collection entry (a BPM Lock keeps its own), and onto a deck that
    /// still has the song's own grid.
    pub(crate) fn poll_stream_analysis(&mut self, eng: &mut Engine) {
        let mut got = Vec::new();
        self.lib.reanalyse.stream.retain(|rx| match rx.try_recv() {
            Ok(x) => {
                got.push(x);
                false
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => true,
            Err(_) => false,
        });
        got.extend(std::mem::take(&mut self.lib.reanalyse.stream_landed));
        let autogain = if eng.mixing == MixingMode::External { eng.ext.autogain } else { eng.autogain };
        for (path, d, sr, gain) in got {
            let Some(i) = self.index_of_ref(&path.to_string_lossy()) else { continue };
            if d.bpm <= 0.0 {
                // the analysis failed: the song stays on its neutral grid, with the beat tools off
                self.message = format!("\"{}\" could not be analysed: SYNC and the beat tools stay off for it.", self.entries[i].title);
                continue;
            }
            // (the Analyze dialog's result, sr 0, is in the entry already)
            if sr > 0 {
                crate::browser_logic::apply_reanalysis(&mut self.entries[i], &d, Some(sr));
                if !self.entries[i].bpm_locked {
                    self.entries[i].gain_db = gain;
                }
                self.lib.needs.touch(&self.entries, i);
                self.mark_dirty();
            }
            let locked = self.entries[i].bpm_locked;
            if land_on_streamed_decks(eng, i, &path, &d, sr, locked, gain, autogain) > 0 {
                self.message = format!("\"{}\": auto gain ready (click the note on the deck to apply it now; it applies the next time the song is loaded)", self.entries[i].title);
            }
        }
    }

    /// HV-214 step 4: what the engine and the app step once per frame, so the screen must not drop to a still tick while it runs.
    pub fn frame_stepped_sources(eng: &Engine, cruise_on: bool, test_run: bool) -> crate::screen_rate::Sources {
        crate::screen_rate::Sources { gliding: eng.decks.iter().any(|d| d.gain_target.is_some()), cruising: cruise_on, testing: test_run, ..Default::default() }
    }

    /// HV-214 step 3: background work whose progress shows on the screen (screen_rate.rs `Sources`).
    pub(crate) fn screen_sources(&self, eng: &Engine) -> crate::screen_rate::Sources {
        let stepped = Self::frame_stepped_sources(eng, self.cruise.on, self.soak.is_some() || self.test.is_some());
        crate::screen_rate::Sources {
            gliding: stepped.gliding,
            cruising: stepped.cruising,
            testing: stepped.testing,
            loading: self.loading.iter().any(|l| l.is_some()),
            scanning: self.scanning || self.scan_rx.is_some(),
            analysing: self.analyse_rx.is_some() || !self.lib.analysis_queue.is_empty() || !self.lib.reanalyse.stream.is_empty(),
            stems: stems_in_motion(self.stem_jobs.busy(), self.live_stems.iter().any(|j| j.as_ref().is_some_and(|j| !j.state().finished)), self.live_detached.iter().any(|(_, j, _)| !j.state().finished)),
            recording: self.recording.is_some(),
        }
    }

    /// A PLAY press at the end of a track that stops there did nothing (by design); the status line says so, each press, and the
    /// health log notes it at most once a second a deck (the press is the user's, never a timer).
    pub(crate) fn end_notice_step(&mut self, eng: &mut Engine) {
        for (i, d) in eng.decks.iter_mut().enumerate() {
            if std::mem::take(&mut d.end_refused) {
                self.message = end_notice_text(deck_name(i));
                if end_event_due(i, std::time::Instant::now()) {
                    crate::health::event("deck_play", &format!("deck {}: a press of PLAY was ignored: end of the track", deck_name(i)));
                }
            }
        }
    }

    /// Per frame: preferences into the engine, cue and grid edits into the collection, Load next
    /// at end of track.
    pub fn deck_housekeeping(&mut self, eng: &mut Engine) {
        self.poll_stream_analysis(eng);
        crate::audioprobe::drain();
        // a streamed song's reader gives way to heavy background work: a stems job, live stems, a whole-song analysis
        crate::stream::set_heavy_background(self.stem_jobs.busy() || !self.lib.reanalyse.stream.is_empty() || self.live_stems.iter().any(|j| j.as_ref().is_some_and(|j| !j.state().finished)));
        for d in eng.decks.iter_mut() {
            d.step_gain_ramp(crate::screen_rate::frame_dt());
        }
        for (i, d) in eng.decks.iter_mut().enumerate() {
            if std::mem::take(&mut d.refused) {
                self.message = format!("Deck {}: analysing this long song: SYNC, QUANT, SNAP, beat jumps and beat loops wait until it is done.", deck_name(i));
            }
        }
        // HV-168: a stab released in the frame of its press is released now
        for d in eng.decks.iter_mut() {
            d.release_stab_if_due();
        }
        // HV-168 trace (test builds, HARVESTA_STAB_TRACE=1): the audio side's records, and a deck's change of state
        if crate::stabtrace::enabled() {
            crate::stabtrace::drain();
            thread_local! {
                static LAST: std::cell::RefCell<[(bool, bool, bool); NDECKS]> = const { std::cell::RefCell::new([(false, false, false); NDECKS]) };
            }
            LAST.with(|l| {
                let mut l = l.borrow_mut();
                for (i, d) in eng.decks.iter().enumerate() {
                    let now = (d.playing, d.hold.is_some(), d.sync);
                    if now != l[i] {
                        l[i] = now;
                        crate::health::event("stab_trace", &format!("ui deck {i}: state playing {} hold {} sync {} pos {:.0}", now.0, now.1, now.2, d.pos));
                    }
                }
            });
        }
        // the stems capability, once, in words (a build without the stems feature made every live stems start "rough only" in rc.53 and rc.54)
        static STEMS_LOGGED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if !STEMS_LOGGED.swap(true, std::sync::atomic::Ordering::Relaxed) {
            crate::health::event("build_features", &crate::build_info::summary());
            crate::health::event("build_commit", &crate::build_info::commit_words());
            if let Some(b) = crate::sys::simulated_ram_bytes() {
                crate::health::event("sim_ram", &format!("HARVESTA_SIM_RAM_MB: the memory notice measures against {} MB instead of the real {} MB (test build only)", b >> 20, crate::sys::real_ram_mb()));
            }
            crate::health::event("stems_runtime_plan", &crate::stems::runtime_plan());
            match crate::stems::separate_blocker() {
                None => crate::health::event("stems", &format!("HT-Demucs available: models in {}", crate::stems::models_dir().display())),
                Some(why) => crate::health::event("stems_unavailable", &format!("stems cannot be made by this build here: {why}")),
            }
        }
        let p = &self.prefs;
        eng.stop_at_end = p.stop_at_end;
        eng.cup_release = p.cup_release;
        eng.cue_stab_glide = p.cue_stab_glide;
        eng.keylock_scratch = p.keylock_scratch;
        // Cruise handles Fade In / Fade Out markers itself (cruise.rs)
        eng.fade_markers = p.fade_markers && !self.cruise.on;
        eng.autodetect_secs = p.autodetect_secs as f64;
        eng.mute_cd = !self.four_decks;
        eng.push_switches();
        for d in 0..NDECKS {
            let deck = &eng.decks[d];
            if deck.edits != self.dui.edits_seen[d] {
                self.dui.edits_seen[d] = deck.edits;
                if let (Some(i), Some(_)) = (deck.lib_idx, deck.track.as_ref()) {
                    if let Some(e) = self.entries.get_mut(i) {
                        deck.store_edits(e);
                        self.mark_dirty();
                    }
                }
            }
        }
        if let Some((a, b)) = eng.fade_started.take() {
            self.message = format!("Fade Out marker on deck {}: deck {} starts from its Fade In marker.", deck_name(a), deck_name(b));
        }
        // Load next at end of track: the next track of the list the deck's track is in
        // (manual 6735-6736)
        for d in 0..NDECKS {
            if !eng.decks[d].ended {
                continue;
            }
            eng.decks[d].ended = false;
            if !self.prefs.load_next_at_end || self.loading[d].is_some() {
                continue;
            }
            let Some(cur) = eng.decks[d].lib_idx else { continue };
            let list: Vec<usize> = self.vis.iter().copied().filter(|&i| !self.entries[i].failed).collect();
            if let Some(p) = list.iter().position(|&i| i == cur) {
                if let Some(&next) = list.get(p + 1) {
                    let play = eng.decks[d].playing;
                    self.start_load(d, next, play, true);
                }
            }
        }
    }

    pub fn poll(&mut self, eng: &mut Engine) {
        self.note_play_starts(eng);
        self.poll_recording(eng);
        self.poll_rec_set(eng);
        // imports, analysis, History, background jobs (browser_logic.rs)
        self.poll_library(eng);
        crate::frameprof::mark("poll: library");
        self.poll_remix(eng);
        self.poll_stems(eng);
        crate::frameprof::mark("poll: stems");
        for d in 0..NDECKS {
            let done = match &self.loading[d] {
                Some(p) => p.rx.try_recv().ok().map(|r| (p.idx, p.autoplay, p.force, p.alt, r)),
                None => None,
            };
            if let Some((idx, autoplay, force, alt, r)) = done {
                self.loading[d] = None;
                match r {
                    Ok((t, res)) => {
                        crate::frameprof::mark("poll: decks");
                        let t = self.prepare_loaded(idx, t, res);
                        crate::frameprof::mark("load: prepare");
                        self.message = format!("Deck {}: {} ({:.1} BPM)", deck_name(d), t.title, t.bpm);
                        // HV-144 (a): what the decks hold with this track on deck d; over 60 % of the computer's RAM says so
                        let held = t.sample_bytes()
                            + (0..NDECKS)
                                .filter(|&k| k != d)
                                .map(|k| eng.decks[k].track.as_ref().map_or(0, |x| x.sample_bytes()) + eng.decks[k].stems.as_ref().map_or(0, |s| s.iter().map(|p| p.bytes() as u64).sum::<u64>()))
                                .sum::<u64>()
                            // HV-156: the loops that are armed in the Loop Decks
                            + loops_held_bytes(eng);
                        if let Some(n) = crate::memguard::load_notice(held, crate::sys::total_ram_bytes()) {
                            crate::health::event("memory_notice", &format!("deck {}: {}: {n}", deck_name(d), t.title));
                            self.message = format!("{} {n}", self.message);
                        }
                        // HV-068: a deck that started playing during the load keeps its track only
                        // while "Loading only into stopped Deck" is on (the manual's Preferences >
                        // Loading); with it off the new track goes in, stopped at its cue
                        if force || !self.prefs.loading_only_stopped || !eng.decks[d].playing {
                            eng.push_switches();
                            let streamed = t.stream.is_some();
                            let tr = Arc::new(t);
                            eng.decks[d].load(tr.clone(), Some(idx));
                            if streamed {
                                self.start_stream_analysis(&tr, idx, d, eng);
                            }
                            crate::frameprof::mark("load: onto the deck (the old track freed)");
                            // Preferences > Loading > Loading to Deck: which gesture loads the
                            // stems (rc.33; manual 3096-3110, 6745-6755)
                            let as_stem = if self.soak_plain { self.prefs.stem_flavor[d] } else { alt == self.prefs.stem_on_alt };
                            self.after_deck_load(d, idx, eng, as_stem);
                            crate::frameprof::mark("load: grid, cues, stems");
                            if self.prefs.reset_deck_on_load {
                                // Preferences > Loading > Reset all deck controls when loading track
                                eng.decks[d].reset_controls();
                            }
                            // Reset all mixer controls, then Enable Autogain (the gain knob goes to
                            // the track's analysed gain)
                            let g = self.entries.get(idx).and_then(|e| e.gain_db);
                            let ag = if eng.mixing == MixingMode::External { eng.ext.autogain } else { eng.autogain };
                            crate::health::event("auto_gain", &format!("deck {}: load: the song's stored gain is {} (autogain {}, knob goes to {})", deck_name(d), g.map_or("none".to_string(), |v| format!("{v:+.2} dB")), if ag { "on" } else { "off" }, if ag && g.is_some() { "the stored gain" } else { "unchanged" }));
                            crate::mixer::on_load(&mut eng.decks[d], ag, g, self.prefs.reset_mixer_on_load);
                            if autoplay && !eng.decks[d].covered {
                                eng.decks[d].playing = true;
                            }
                        }
                    }
                    Err(e) => {
                        if let Some(en) = self.entries.get_mut(idx) {
                            en.failed = true;
                            crate::health::event("track_load_failed", &format!("deck {}: {}: {e}", deck_name(d), en.title));
                        }
                        self.message = format!("Could not load that song: {e}");
                        self.deck_warning(d, "Could not load the track");
                    }
                }
            }
        }
        // preview player
        let pdone = match &self.preview_load {
            Some((idx, rx)) => rx.try_recv().ok().map(|r| (*idx, r)),
            None => None,
        };
        if let Some((idx, r)) = pdone {
            self.preview_load = None;
            match r {
                Ok(t) => {
                    // the Preview Player never changes the play count or played state
                    if let Some(e) = self.entries.get_mut(idx) {
                        e.seconds = Some(t.seconds());
                    }
                    eng.preview = Some(Arc::new(t));
                    eng.preview_pos = 0.0;
                    // a track dropped on the Preview Player waits for its play button
                    eng.preview_playing = self.lib.ui.preview_autoplay;
                    self.preview_idx = Some(idx);
                    self.lib.ui.preview_stripe = None;
                }
                Err(e) => self.message = format!("Could not preview that song: {e}"),
            }
        }
        if eng.preview.is_none() && self.preview_load.is_none() {
            self.preview_idx = None;
        }
    }

    /// Cruise (manual 4844-4883, cruise.rs): plays the visible list one track after the other on
    /// the playing deck and the opposite deck.
    pub fn cruise_step(&mut self, eng: &mut Engine, dt: f64) {
        if !self.cruise.on {
            return;
        }
        let list: Vec<usize> = self.vis.iter().copied().filter(|&i| !self.entries[i].failed).collect();
        // Preferences > Loading > Cruise loops playlist: start again at the top, or stop at the end
        let loops = self.prefs.cruise_loops;
        let next_after = |cur: Option<usize>| -> Option<usize> {
            match cur.and_then(|c| list.iter().position(|&x| x == c)) {
                Some(p) if p + 1 < list.len() => Some(list[p + 1]),
                Some(_) => loops.then(|| list[0]).filter(|&f| Some(f) != cur),
                None => list.first().copied(),
            }
        };
        let loading: [bool; NDECKS] = std::array::from_fn(|d| self.loading[d].is_some());
        match self.cruise.step(eng, dt, next_after, loading) {
            Some(crate::cruise::Ask::Load(d, idx)) => self.start_load(d, idx, false, false),
            Some(crate::cruise::Ask::End) => self.message = "Cruise reached the end of the list.".into(),
            None => {}
        }
    }

    /// The header's (and the browser's) Cruise button.
    pub fn toggle_cruise(&mut self, eng: &mut Engine) {
        if self.cruise.on {
            self.cruise.stop();
            self.message = "Cruise is off.".into();
            return;
        }
        match self.cruise.start(eng) {
            Ok(d) => {
                self.message = format!("Cruise is on: deck {} plays on, the next track of the list goes into deck {}.", deck_name(d), deck_name(d ^ 1));
            }
            Err(e) => self.message = e.into(),
        }
    }

    /// Poll an active recording for writer/disk errors so failures surface in `RecInfo` + UI banner instead of failing silently.
    pub fn poll_recording(&mut self, eng: &mut Engine) {
        let Some(info) = self.recording.as_ref() else { return };
        let err = info.error.lock().ok().and_then(|e| e.clone());
        let unexpected = info.finished.load(std::sync::atomic::Ordering::SeqCst) && self.rec_ctl.is_some();
        if err.is_none() && !unexpected {
            return;
        }
        let msg = err.unwrap_or_else(|| "Recording writer stopped unexpectedly.".to_string());
        if let Some(c) = self.rec_capture.take() {
            let _ = c.finish();
        } else {
            self.link.send(crate::rt::Cmd::RecFeed(None));
        }
        self.rec_ctl = None;
        let info = self.recording.take().unwrap();
        if let Some(set) = self.rec_set.take() {
            self.finish_set_sheets(info, set, eng.out_sr as u32);
        }
        crate::health::event("recorder", &format!("error: {msg}"));
        self.rec_refusal = Some(msg.clone());
        self.message = msg;
    }

    pub fn toggle_recording(&mut self, eng: &mut Engine) {
        if self.recording.is_some() {
            // the engine (or the input's pump) lets go of its feed; the writer then finishes the file
            let stats = match self.rec_capture.take() {
                Some(c) => {
                    let (frames, lost) = c.finish();
                    format!("{frames} frames from the input, {lost} lost to a full ring")
                }
                None => {
                    self.link.send(crate::rt::Cmd::RecFeed(None));
                    format!("{} frames, {} samples dropped so far this run", eng.rec_frames, eng.dropped)
                }
            };
            self.rec_ctl = None;
            let info = self.recording.take().unwrap();
            let err = info.error.lock().ok().and_then(|e| e.clone());
            // HV-126: the tracklist, the .cue sheets and the markers, once the writer has finished its files
            if let Some(set) = self.rec_set.take() {
                self.finish_set_sheets(info.clone(), set, eng.out_sr as u32);
            }
            let p = info.path.lock().unwrap().clone();
            if let Some(msg) = err {
                crate::health::event("recorder", &format!("stop with error: {}; {msg}", p.to_string_lossy()));
                self.rec_refusal = Some(msg.clone());
                self.message = msg;
            } else {
                crate::health::event("recorder", &format!("stop: {}; {stats}", p.to_string_lossy()));
                self.message = format!("Recording saved: {}", p.to_string_lossy());
                self.last_recording = Some(p);
                // HV-071: the new file shows in Audio Recordings at once, without Refresh
                self.refresh_recordings();
            }
        } else {
            // HV-050: never into a music folder
            let dir = self.rec_dir();
            let music = recorder::music_folders(&self.entries, &self.lib.prefs.music_folders);
            if let Some(why) = recorder::refusal(&dir, &music) {
                crate::health::event("recorder", &format!("refused: {why}"));
                // rc.33: a window, not only the status line (rc.32 review item 11: "nothing at all")
                self.rec_refusal = Some(why.clone());
                self.message = why;
                return;
            }
            // Source External: the input pair must be open with the sound card
            let external = self.prefs.rec_external;
            if external {
                if let Err(e) = recorder::capture_ready() {
                    crate::health::event("recorder", &format!("refused: {e}"));
                    self.message = format!("Could not start recording from the External Input: {e}");
                    self.rec_refusal = Some(self.message.clone());
                    return;
                }
            }
            let split = self.prefs.rec_split_mb.clamp(1, recorder::MAX_SPLIT_MB) as u64 * 1024 * 1024;
            match recorder::start(&dir, &self.prefs.rec_prefix, eng.out_sr as u32, split) {
                Ok((tx, info)) => {
                    let source = if external {
                        recorder::set_capture_gain(crate::engine::rec_ext_gain(eng.rec_gain));
                        match recorder::capture_feed(tx.clone()) {
                            Ok(c) => self.rec_capture = Some(c),
                            Err(e) => {
                                self.message = format!("Could not start recording from the External Input: {e}");
                                return;
                            }
                        }
                        format!("External Input ({})", recorder::capture_status())
                    } else {
                        self.link.send(crate::rt::Cmd::RecFeed(Some(recorder::feed(tx.clone(), eng.out_sr as u32))));
                        "Internal".to_string()
                    };
                    self.rec_ctl = Some(tx);
                    eng.rec_frames = 0;
                    let p = info.path.lock().unwrap().clone();
                    crate::health::event("recorder", &format!("start: {}; source {source}; {} Hz", p.to_string_lossy(), eng.out_sr as u32));
                    self.message = format!("Recording the mix to {}", p.to_string_lossy());
                    self.recording = Some(info);
                    let mut set = crate::rectracklist::RecSession::new(std::time::Instant::now(), recorder::timestamp(), &self.rec_deck_now(eng, None));
                    set.by_play = crate::rectracklist::listed_by_play(eng.mixing == crate::outputs::MixingMode::External, external);
                    self.rec_set = Some(set);
                }
                Err(e) => self.message = format!("Could not start recording: {e}"),
            }
        }
    }

    /// Open folder (HV-031): Explorer on the recordings folder, with the last recording selected.
    /// The folder is made first, unless it is inside a music folder (HV-050).
    pub fn open_recordings_folder(&mut self) {
        if let Some(f) = self.last_recording.clone().filter(|f| f.is_file()) {
            let _ = std::process::Command::new("explorer").arg(format!("/select,{}", f.to_string_lossy())).spawn();
            return;
        }
        let d = self.rec_dir();
        let music = recorder::music_folders(&self.entries, &self.lib.prefs.music_folders);
        if let Some(why) = recorder::refusal(&d, &music) {
            self.message = why;
            return;
        }
        let _ = std::fs::create_dir_all(&d);
        let _ = std::process::Command::new("explorer").arg(d).spawn();
    }

    /// HV-080 (rc.33): a recording running when the app closes is stopped, and the close waits
    /// (up to `wait`) for the writer to finish the WAV file's header, so the file is whole.
    pub fn stop_recording_and_wait(&mut self, eng: &mut Engine, wait: std::time::Duration) -> bool {
        let Some(finished) = self.recording.as_ref().map(|i| i.finished.clone()) else { return true };
        self.toggle_recording(eng);
        let t0 = std::time::Instant::now();
        while !finished.load(std::sync::atomic::Ordering::SeqCst) && t0.elapsed() < wait {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        // HV-126: the sheets are written after the files; the close waits for them within the same time
        while self.rec_sheets.as_ref().is_some_and(|(_, h)| !h.is_finished()) && t0.elapsed() < wait {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        self.take_rec_markers(eng);
        let ok = finished.load(std::sync::atomic::Ordering::SeqCst);
        crate::health::event("recorder", if ok { "closing: the recording is finished and its file whole" } else { "closing: the recording's writer did not finish in time" });
        ok
    }

    /// CUT: the file so far is saved and recording goes on seamlessly in a new file (manual 922-923).
    pub fn cut_recording(&mut self, eng: &mut Engine) {
        if let (Some(tx), Some(info)) = (&self.rec_ctl, &self.recording) {
            let old = info.path.lock().unwrap().clone();
            if tx.send(recorder::RecMsg::Cut).is_ok() {
                eng.rec_frames = 0;
                self.message = format!("Saved {}; recording goes on in a new file.", old.to_string_lossy());
            }
        }
    }

    /// PREVIEW button: preview the selected track in the headphones, or stop the preview.
    /// The Preview Player never changes the play count or played state.
    pub fn toggle_preview(&mut self, eng: &mut Engine) {
        if eng.preview_playing || self.preview_load.is_some() {
            eng.preview_playing = false;
            self.preview_load = None;
            return;
        }
        // HV-053: the Preview Player needs Output Preview (External) or Output Monitor (Internal)
        if let Some(why) = crate::outputs::preview_unassigned(eng.mixing, eng.routing, &eng.outputs) {
            self.message = why.into();
            return;
        }
        match self.selected.or(self.preview_idx) {
            Some(i) if self.preview_idx == Some(i) && eng.preview.is_some() => {
                if let Some(t) = &eng.preview {
                    if eng.preview_pos as usize >= t.frames {
                        eng.preview_pos = 0.0;
                    }
                }
                eng.preview_playing = true;
            }
            Some(i) => {
                self.start_preview(i, true, eng);
                self.message = format!("Previewing \"{}\" in the headphones.", self.entries[i].title);
            }
            None => {}
        }
    }
}

/// What the status line says when PLAY is pressed at the end of a track.
impl App {
    /// HV-080: Windows ending the session closes the app the normal way (session_end.rs), and a
    /// close (however asked for) finishes the recording, saves and closes the sound card. Runs
    /// in every frame, and (rc.37) in `logic` while the window is minimized or hidden, when
    /// eframe draws no frame: the Yoga, 12 Nov 2026, a Windows Update restart with Harvesta
    /// minimized held the restart with no frame to close in, and Windows ended it unsaved.
    pub(crate) fn closing_step(&mut self, ctx: &egui::Context, eng: &mut Engine) {
        if self.shot_path.is_none() {
            crate::session_end::install(ctx);
            if crate::session_end::ending() && !self.session_closing {
                self.session_closing = true;
                note_close("Windows is ending the session (shutdown, restart or sign-out)");
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        if self.closed_once {
            ctx.send_viewport_cmd_to(egui::ViewportId::from_hash_of("decks_preferences"), egui::ViewportCommand::Close);
            ctx.send_viewport_cmd_to(egui::ViewportId::from_hash_of("harvesta_preferences"), egui::ViewportCommand::Close);
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            ctx.request_repaint();
            return;
        }
        if ctx.input(|i| i.viewport().close_requested()) && !self.closed_once {
            self.closed_once = true;
            self.show_settings = false;
            self.prefs_full = false;
            ctx.send_viewport_cmd_to(egui::ViewportId::from_hash_of("harvesta_preferences"), egui::ViewportCommand::Close);
            ctx.send_viewport_cmd_to(egui::ViewportId::from_hash_of("decks_preferences"), egui::ViewportCommand::Close);
            // a close request no Harvesta code asked for: the window's close button, Alt+F4, the taskbar or
            // another program (a WM_CLOSE); the log says so, with what was going on
            let playing = self.last_playing;
            // who may have asked: how long ago a person last touched the keyboard or mouse, and which
            // program is in front (a close with no input for 40 minutes was not a person)
            let input = crate::sys::seconds_since_input().map(|s| format!("{s:.0} s since the last keyboard or mouse input")).unwrap_or_else(|| "last input unknown".into());
            let front = crate::sys::foreground_program().unwrap_or_else(|| "none or unknown".into());
            note_close(&format!("a close request DECKS did not ask for (the window's close button, Alt+F4, the taskbar or another program); a deck was {}; {input}; the program in front: {front}", if playing { "playing" } else { "not playing" }));
            // a recording is finished first: its WAV file gets its header (HV-080, rc.33)
            if self.shot_path.is_none() {
                self.stop_recording_and_wait(eng, std::time::Duration::from_secs(3));
            }
            // the collection is saved (with a backup) and History stored when the app closes
            self.on_close();
            if self.shot_path.is_none() && self.soak.is_none() {
                self.save_settings(eng);
            }
            // and the sound card is stopped and closed now, not left to the process's end
            // (the Xone:DB2 stays silent at the next start otherwise, HV-023)
            if self.shot_path.is_none() {
                self.audio_sys.shutdown();
                // HV-088: DJ power mode's changes go back before the power plan does
                self.dj.stop();
                self.power.shutdown();
                // HV-081: a separation running is stopped (politely; the job object ends it
                // with the app otherwise)
                self.stem_jobs.shutdown();
                // rc.40 (item 23): a close Windows asked for has saved and put everything back;
                // the process may be ended before main returns, so the marker goes now
                if self.session_closing {
                    crate::crash::clean_exit();
                    crate::health::event("session_end", "saved and closed for Windows");
                }
            }
            crate::crash::clean_exit();
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            ctx.request_repaint();
        }
    }
}

/// HV-144(b): a streamed song's analysis (from the background job, or the Analyze dialog with `sr` 0 and the grid in seconds)
/// lands on the decks that hold the song: the header stops saying "Analysing...", the key and the waveform the analysis saved
/// go onto the track, and the grid and BPM too unless the user edited the grid or the entry has a BPM Lock.
pub(crate) fn land_on_streamed_decks(eng: &mut Engine, entry: usize, path: &std::path::Path, d: &crate::track::Detected, sr: u32, locked: bool, gain_db: Option<f32>, autogain: bool) -> usize {
    let mut ready = 0;
    for (i, dk) in eng.decks.iter_mut().enumerate() {
        if dk.lib_idx != Some(entry) || !dk.track.as_ref().is_some_and(|t| t.stream.is_some()) {
            continue;
        }
        dk.analysing = false;
        dk.analysed_key = d.key;
        // the song's auto gain (a streamed song could not be measured at load): the deck knows it, and with Autogain on the knob
        // waits as a note (`gain_ready`) for the click that glides it in
        if let (Some(g), false) = (gain_db, locked) {
            dk.auto_gain_db = Some(g);
            crate::health::event("auto_gain", &format!("deck {}: found {g:+.2} dB after the streamed load (autogain {}, {}): applied at the next load of the song", deck_name(i), if autogain { "on" } else { "off" }, if autogain { "note on the deck" } else { "kept" }));
            // Traktor's rule: a gain found after the load is applied at the NEXT LOAD of the song (the entry holds it); the deck in hand keeps
            // its knob, whatever it is doing. The note on the deck applies it now (with the glide) when the user wants it.
            if autogain {
                dk.gain_ready = Some(g);
                ready += 1;
            }
        }
        if let Some(nt) = dk.track.as_ref().and_then(|t| crate::track::upgraded_streamed(t, path)) {
            dk.track = Some(Arc::new(nt));
        }
        if !locked && dk.edits == 0 && !dk.grid_locked {
            if let Some(t) = dk.track.as_ref() {
                let off = if sr == 0 { d.grid_offset * t.sr as f64 } else { d.grid_offset };
                dk.grid = crate::grid::Grid::single(off, d.bpm, t.sr as f64, t.frames as f64);
            }
            // a deck still at its load position (not played, no cue of its own) is placed now, as a load would have done
            if !dk.playing && dk.pos <= 0.0 && dk.cue <= 0.0 && dk.cues.is_empty() {
                dk.place_on_grid();
            }
        }
    }
    ready
}

impl App {
    /// --screenshot: draw ~120 frames, save the picture, then quit.
    pub(crate) fn screenshot_step(&mut self, ctx: &egui::Context) {
        shot_keep_drawing(ctx, self.shot_path.is_some());
        if let Some(path) = self.shot_path.clone() {
            // rc.40: the test commands' loads are on their decks first, and (rc.42) a Stem Deck's
            // stems, which come about 3 s after its track (at most 1,800 frames)
            let stems_coming = self.stem_loading.iter().any(|s| s.is_some());
            if (self.test.as_ref().is_some_and(|t| !t.settled()) || stems_coming) && self.shot_wait < 1800 {
                self.shot_wait += 1;
                return;
            }
            self.frames += 1;
            if self.frames >= 120 && !self.shot_requested {
                self.shot_requested = true;
                let done = self.shot_done.clone();
                ctx.request_screenshot(move |img| {
                    let [w, h] = img.size;
                    let mut bytes = Vec::with_capacity(w * h * 4);
                    for c in &img.pixels {
                        bytes.extend_from_slice(&c.to_srgba_unmultiplied());
                    }
                    if let Some(dir) = path.parent() {
                        let _ = std::fs::create_dir_all(dir);
                    }
                    match image::RgbaImage::from_raw(w as u32, h as u32, bytes) {
                        Some(im) => {
                            if let Err(e) = im.save(&path) {
                                eprintln!("could not save screenshot: {e}");
                            }
                        }
                        None => eprintln!("screenshot had an unexpected size"),
                    }
                    done.store(true, Ordering::SeqCst);
                });
            }
            if self.shot_done.load(Ordering::SeqCst) || self.frames > 900 {
                note_close("a screenshot run is done");
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }
}
impl App {
    /// HV-081: which models make the stems (Preferences > Harvesta).
    pub fn stems_mode(&self) -> crate::stems::Mode {
        if self.prefs.stems_vocal || self.prefs.stems_algorithm == combine_engine::stems::StemAlgorithm::Music4Ultra {
            crate::stems::Mode::VocalModel
        } else {
            crate::stems::Mode::Standard
        }
    }

    /// HV-084: queue every song of the collection that has no stems (in the chosen mode) yet, apart
    /// from those the user removed and those that failed. Returns how many.
    pub fn queue_library_stems(&mut self) -> usize {
        let Some((_, ready)) = self.stems_ready.as_ref() else { return 0 };
        let idxs: Vec<usize> = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, e)| e.source == crate::library::Source::File && !crate::library::entry_is_stem(e))
            .filter(|(_, e)| {
                let Some(p) = e.path.as_ref() else { return false };
                let name = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
                !ready.contains(&p.display().to_string()) && !ready.contains(&name) && !self.stem_jobs.skip.contains(p)
            })
            .map(|(i, _)| i)
            .collect();
        let n = idxs.len();
        if n > 0 {
            self.queue_stems(&idxs, false);
        }
        n
    }

    /// HV-084 "Remove Stems": the songs' stems are deleted from Harvesta's store (the songs stay).
    pub fn remove_stems(&mut self, idxs: &[usize]) {
        let store = crate::stems::cache_dir();
        let mut gone = 0;
        for &i in idxs {
            let Some(p) = self.entries.get(i).and_then(|e| e.path.clone()) else { continue };
            gone += crate::stems::remove(&store, &p);
            // the library-wide option leaves this song alone from now on (this session)
            self.stem_jobs.skip.insert(p);
        }
        self.stems_ready = None;
        self.message = if gone > 0 { format!("Removed the stems of {} song(s).", idxs.len()) } else { "These songs have no stems to remove.".into() };
    }

    /// HV-081: songs of the collection the user asked stems for ("Generate Stems", the Stem Deck
    /// offer): made now, while decks play too (the user, 15 Nov 2026).
    pub fn prepare_stems(&mut self, idxs: &[usize]) {
        // HV-146: one song starts at once; a list says how many songs and how much space first
        if idxs.len() > 1 && crate::stems::can_separate() {
            let (n, secs) = self.stems_request_size(idxs);
            if n > 1 {
                let text = crate::stems_store::request_question(n, secs, self.prefs.stems_compact);
                self.ask(&text, crate::ui_dialogs::Confirm::MakeStems(idxs.to_vec()));
                return;
            }
        }
        self.queue_stems(idxs, true);
    }

    /// HV-146: how many of these songs would get stems made (not Stems files, no stems yet) and how long they
    /// last in all (a song with no known length counts as 4 minutes).
    pub fn stems_request_size(&self, idxs: &[usize]) -> (usize, f64) {
        let ready = self.stems_ready.as_ref().map(|(_, s)| s);
        let mut n = 0;
        let mut secs = 0.0;
        for e in idxs.iter().filter_map(|&i| self.entries.get(i)) {
            if crate::library::entry_is_stem(e) || e.path.is_none() {
                continue;
            }
            let have = e.path.as_ref().is_some_and(|p| ready.is_some_and(|r| r.contains(&p.display().to_string())));
            if !have {
                n += 1;
                secs += e.seconds.unwrap_or(240.0);
            }
        }
        (n, secs)
    }

    /// HV-146: the question when "Make stems for the whole library" is switched on: the library's size now,
    /// what it becomes, and the time it takes. It stays off unless the user confirms.
    pub fn ask_stems_library(&mut self) {
        let all: Vec<usize> = (0..self.entries.len()).collect();
        let (n, secs) = self.stems_request_size(&all);
        let lib_bytes: u64 = self.entries.iter().filter_map(|e| e.path.as_ref()).filter_map(|p| std::fs::metadata(p).ok()).map(|m| m.len()).sum();
        let text = crate::stems_store::library_warning(lib_bytes, n, secs, self.prefs.stems_compact);
        self.ask(&text, crate::ui_dialogs::Confirm::StemsLibrary);
    }

    /// HV-173: the compact stems an upgrade could redo (song still where it was), and how long those songs last
    /// (the compact entry's frames at 44.1 kHz; the rate is only for the estimate).
    pub fn stems_upgrade_size(&self) -> (usize, f64) {
        let v = crate::stems::compact_entries(&crate::stems::cache_dir());
        (v.len(), v.iter().map(|c| c.frames as f64 / 44_100.0).sum())
    }

    /// HV-173: the question before the compact stems are made again as 16-bit FLAC (time and disk first).
    pub fn ask_stems_upgrade(&mut self) {
        let (n, secs) = self.stems_upgrade_size();
        if n == 0 {
            self.message = "There are no compact stems to upgrade.".into();
            return;
        }
        self.ask(&crate::stems_store::upgrade_question(n, secs), crate::ui_dialogs::Confirm::UpgradeStems);
    }

    /// HV-173: after the yes: every compact entry's song is queued as an upgrade (a library-kind job: one at a time,
    /// never while a deck plays, behind the user's own requests). The compact stems stay until the new ones check out.
    pub fn start_stems_upgrade(&mut self) -> usize {
        if !crate::stems::can_separate() {
            self.message = crate::model_dl::NO_MODEL_LINE.into();
            return 0;
        }
        let _ = crate::stems::recover_interrupted(&crate::stems::cache_dir());
        let jobs: Vec<crate::stemjobs::Job> = crate::stems::compact_entries(&crate::stems::cache_dir())
            .into_iter()
            .map(|c| crate::stemjobs::Job { title: c.file.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(), file: c.file, now: false, list: false })
            .collect();
        let n = jobs.len();
        crate::health::event("stems_queue", &format!("upgrade: {n} compact song(s) queued to be made again as 16-bit FLAC, while no deck plays"));
        self.stem_jobs.enqueue_upgrade(jobs);
        self.stems_info = None;
        self.message = format!("Stems: {n} song(s) will be made again as 16-bit FLAC, one at a time while no deck plays.");
        n
    }

    /// HV-146: the stems store's size for the storage display, read at most every 10 seconds.
    pub fn stems_store_info(&mut self) -> crate::stems_store::StoreInfo {
        if self.stems_info.as_ref().is_none_or(|(t, _)| t.elapsed().as_secs() >= 10) {
            self.stems_info = Some((std::time::Instant::now(), crate::stems_store::info(&crate::stems::cache_dir())));
        }
        self.stems_info.as_ref().map(|(_, i)| i.clone()).unwrap_or_default()
    }

    /// Queue songs for their stems: `now`, the user asked (made at once, decks playing or not), or
    /// the library-wide option's (made while no deck plays). Always says what happened.
    pub fn queue_stems(&mut self, idxs: &[usize], now: bool) {
        self.queue_stems_opts(idxs, now, false);
    }

    /// `allow_long`: songs over 20 minutes too (the person confirmed the dialog).
    pub fn queue_stems_opts(&mut self, idxs: &[usize], now: bool, allow_long: bool) {
        self.queue_stems_full(idxs, now, allow_long, false);
    }

    /// `list`: the songs are a list request (a selection, a playlist): they wait for DJ power mode (HV-146).
    pub fn queue_stems_full(&mut self, idxs: &[usize], now: bool, allow_long: bool, list: bool) {
        if !crate::stems::can_separate() {
            self.message = crate::model_dl::NO_MODEL_LINE.into();
            return;
        }
        // songs a deck is making live stems for already are left to it
        let live: Vec<PathBuf> = (0..NDECKS).filter(|&d| self.live_stems[d].is_some()).filter_map(|d| self.live_files[d].clone()).collect();
        let mut on_deck = 0;
        let mut stem_files = 0;
        // a recording or a mix over 20 minutes would hold the one separation for hours: never made in the
        // background; a right-click asks first, with the time it takes (a dialog)
        let secs_of = |i: usize| self.entries.get(i).and_then(|e| e.seconds);
        let (idxs_ok, idxs_long) = crate::stems::split_long(idxs, secs_of);
        let (idxs, too_long): (Vec<usize>, usize) = if allow_long { (idxs.to_vec(), 0) } else { (idxs_ok, idxs_long.len()) };
        let idxs = &idxs[..];
        if !allow_long && now && !idxs_long.is_empty() {
            let secs = secs_of(idxs_long[0]).unwrap_or(0.0);
            let title = self.entries.get(idxs_long[0]).map(|e| e.title.clone()).unwrap_or_default();
            let text = crate::stems::long_ask_text(&title, secs, idxs_long.len());
            self.ask(&text, crate::ui_dialogs::Confirm::MakeLongStems(idxs_long));
        }
        let jobs: Vec<crate::stemjobs::Job> = idxs
            .iter()
            .filter_map(|&i| self.entries.get(i))
            // rc.40: a Stems file has its stems already (they load from the file)
            .filter(|e| {
                let is = crate::library::entry_is_stem(e);
                stem_files += is as usize;
                !is
            })
            .filter_map(|e| e.path.clone().map(|p| crate::stemjobs::Job { file: p, title: e.title.clone(), now, list }))
            .filter(|j| {
                let l = live.contains(&j.file);
                on_deck += l as usize;
                !l
            })
            .collect();
        let n = jobs.len();
        // never invisible (Saturday 14 Nov: queued songs left no trace in the health log): what was
        // asked, and whether decks were playing at the time
        let playing = self.last_playing;
        crate::health::event("stems_queue", &format!("{}: {n} song(s) queued{}; {on_deck} already getting stems on a deck, {stem_files} Stems file(s); decks {}", if now { "asked for" } else { "library" }, if now { " to be made now" } else { " for when no deck plays" }, if playing { "playing" } else { "stopped" }));
        self.stem_jobs.enqueue(jobs);
        if now {
            let mut parts = Vec::new();
            if n > 0 {
                parts.push(if n == 1 { "Stems: making them now (the decks keep playing; progress below).".to_string() } else { format!("Stems: making {n} songs' stems now, one at a time (the decks keep playing).") });
            }
            if on_deck > 0 {
                parts.push(format!("{on_deck} song(s) are getting their stems on a deck already."));
            }
            if stem_files > 0 {
                parts.push(format!("{stem_files} Stems file(s) have their stems in the file."));
            }
            if too_long > 0 {
                parts.push(format!("{too_long} song(s) over 20 minutes wait for your answer."));
            }
            self.message = if parts.is_empty() { "Stems: nothing to make for these songs.".into() } else { parts.join(" ") };
        }
    }

    /// HV-081: read the stems of the song now on deck `d` from the store, off this thread, when
    /// they were made in the chosen mode and "Load prepared stems" is on.
    /// rc.33: `as_stem` (the song was loaded as stem): the deck becomes a Stem Deck when the
    /// stems are there; otherwise they are read only for a Stem Deck.
    pub fn start_stem_load(&mut self, d: usize, eng: &Engine, as_stem: bool) {
        self.stem_loading[d] = None;
        self.stem_switch[d] = as_stem;
        // this deck's earlier wish for stems ends here; the deck next in line may go
        if let Some((nd, nas)) = self.load_gate.cancel(d) {
            self.start_stem_load(nd, eng, nas);
        }
        let Some(song) = eng.decks[d].track.clone() else { return };
        // HV-144(b): a song over 10 minutes is read from its file, not held whole: the stems need the whole song (they come later)
        if song.stream.is_some() {
            crate::health::event("stream_stems", &format!("deck {}: {}: streamed track plays without stems (stems limit is {:.0} minutes)", deck_name(d), song.title, crate::stems::MAX_SONG_SECS / 60.0));
            return;
        }
        if !as_stem && !self.prefs.stem_flavor[d] {
            return;
        }
        let Some(path) = eng.decks[d].lib_idx.and_then(|i| self.entries.get(i)).and_then(|e| e.path.clone()) else { return };
        // one stem load at a time: a second one waits for the first (logged "load_gate")
        if !self.load_gate.request(d, as_stem, std::time::Instant::now()) {
            crate::health::event("load_gate", &format!("deck {}: {}: its stems wait for another deck's to be loaded", deck_name(d), song.title));
            return;
        }
        crate::health::event("load_gate", &format!("deck {}: {}: its stems load now (nobody ahead)", deck_name(d), song.title));
        let mode = self.stems_mode();
        self.stem_load_t0[d] = Some(std::time::Instant::now());
        let (tx, rx) = std::sync::mpsc::channel();
        let s2 = song.clone();
        // rc.40: a Stems file (NI's .stem.mp4) carries its four stems: they are read from it
        // (no separation, nothing from the store), with the file's names, colours and mastering
        if crate::library::is_stem_file(&path) {
            let deck = deck_name(d);
            let spawned = std::thread::Builder::new().name("stems load".into()).spawn(move || {
                crate::sys::load_thread_priority();
                let r = crate::nistem::load(&path, &s2).map(|l| {
                    let names: Vec<String> = l.labels.iter().map(|x| x.name.clone()).collect();
                    let file = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                    let fitted = l.decoded.iter().filter(|(sr, n)| *sr != s2.sr || *n != s2.frames).count();
                    crate::health::event("stems_load", &format!("deck {deck}: {file}: 4 stems from the file ({}), {} Hz, {} frames, {fitted} fitted to the mix; {}", names.join(", "), s2.sr, s2.frames, crate::nistem::describe_mastering(&l.mastering)));
                    (l.stems, None)
                });
                let _ = tx.send(r.map_err(|e| format!("Stems file: {e}")));
            });
            if spawned.is_ok() {
                self.stem_loading[d] = Some((song, rx));
            }
            return;
        }
        // the store is keyed by the song's content (portable stems): finding its entry reads the
        // song through, so it is done here, off the user interface's thread
        let pos = eng.decks[d].pos;
        let spawned = std::thread::Builder::new().name("stems load".into()).spawn(move || {
                crate::sys::load_thread_priority();
            let store = crate::stems::cache_dir();
            let Some(dir) = crate::stems::cached(&store, &path, mode) else {
                let why = if crate::stems::stale(&store, &path, mode) { "its stems are stale (the song changed since they were made)".to_string() } else { String::new() };
                let _ = tx.send(Err(why));
                return;
            };
            let r = crate::stems::cache_is_masks(&dir).and_then(|masks| {
                if masks {
                    // HV-084 phase C: compact stems are made from the song itself (they cannot be out
                    // of line with it), from the playhead outwards while the deck already plays
                    let crate::stems::Stored::Masks(m) = crate::stems::read_cache(&dir)? else { return Err("the compact stems could not be read".into()) };
                    if m.sr != s2.sr || m.frames != s2.frames {
                        return Err("the compact stems do not fit the song (made from another version of the file?)".into());
                    }
                    let stems = crate::stemdeck::stems_blank(&s2);
                    let job = crate::livestems::LiveJob::start_masks(s2.clone(), stems.clone(), pos, m);
                    Ok((stems, Some(job)))
                } else {
                    // HV-094 (overnight soak): the four stems are read one at a time, as 16-bit, so a load
                    // never holds all four in 32-bit; rc.37's alignment check is made on them
                    let (data, sr) = crate::stems::read_cache_packed(&dir)?;
                    Ok((crate::stemdeck::stems_of_packed(&s2, sr, data)?, None))
                }
            });
            let _ = tx.send(r);
        });
        if spawned.is_ok() {
            self.stem_loading[d] = Some((song, rx));
        }
    }

    /// HV-084 phase D: deck `d`'s song has no stems: it gets blank ones at once (the song, all in
    /// "other", so it sounds the same) that live stems fill in while it plays.
    /// The user, 15 Nov 2026: a song without stems on a Stem Deck plays the full mix at once,
    /// its stems are made straight away (decks playing or not), and the deck switches to them,
    /// click-free, as they come (HT-Demucs from the playhead on, then the finished stems). The
    /// rough signal-processing stems first only with Preferences > Loading's setting for them.
    pub fn start_live_stems(&mut self, d: usize, eng: &mut Engine) {
        crate::ui_deck::recheck_stems_model(crate::ui_deck::ModelCheck::StemPress);
        let Some(song) = eng.decks[d].track.clone() else { return };
        if song.stream.is_some() {
            let max_min = crate::stems::MAX_SONG_SECS / 60.0;
            self.message = format!("Deck {}: \"{}\": streamed playback plays without stems (stems support songs up to {max_min:.0} minutes).", deck_name(d), song.title);
            crate::health::event("stream_stems", &format!("deck {}: {}: streamed playback plays without stems (stems limit {max_min:.0} min)", deck_name(d), song.title));
            return;
        }
        // a recording or a mix over 20 minutes gets no stems (it would hold the one separation for hours)
        if crate::stems::too_long(song.frames as f64 / song.sr.max(1) as f64) {
            self.message = format!("Deck {}: \"{}\": {} The full song plays.", deck_name(d), song.title, crate::stems::too_long_words());
            crate::health::event("live_stems", &format!("deck {}: {}: over {:.0} minutes: no stems, the full song plays", deck_name(d), song.title, crate::stems::MAX_SONG_SECS / 60.0));
            return;
        }
        let file = eng.decks[d].lib_idx.and_then(|i| self.entries.get(i)).and_then(|e| e.path.clone());
        let speed = if self.live_stems_test { StemSpeed::Live } else { self.prefs.stems_speed };
        // the soak's test switch keeps the rough pass first, as before
        let rough = speed == StemSpeed::Instant || self.live_stems_test;
        // HV-145 "Wait for full": no live fill-in; the song plays as the mix and its stems come from the background job
        if speed == StemSpeed::Wait && crate::stems::can_separate() {
            if let Some(f) = file.clone() {
                self.stem_jobs.enqueue([crate::stemjobs::Job { file: f, title: song.title.clone(), now: true, list: false }]);
                self.message = format!("Deck {}: \"{}\" plays as the full mix; its stems are made in the background and the deck switches to them when they are in.", deck_name(d), song.title);
                crate::health::event("live_stems", &format!("deck {}: {}: speed wait for full: queued, the full mix plays meanwhile", deck_name(d), song.title));
                return;
            }
        }
        // one separation at a time (HV-086, the Yoga's benchmark): while another deck's stems or a
        // queued song are being made, this song waits in the queue and plays as the full mix; its
        // stems load when its turn is done
        let other_live = (0..NDECKS).any(|k| k != d && self.live_stems[k].as_ref().is_some_and(|j| !j.state().finished)) || self.live_detached.iter().any(|(_, j, _)| !j.state().finished);
        if queue_behind_running(speed, other_live, self.stem_jobs.user_busy(), crate::stems::can_separate()) {
            if let Some(f) = file.clone() {
                self.stem_jobs.enqueue([crate::stemjobs::Job { file: f, title: song.title.clone(), now: true, list: false }]);
                self.message = format!("Deck {}: another song's stems are being made; \"{}\" plays as the full mix and its stems follow.", deck_name(d), song.title);
                crate::health::event("live_stems", &format!("deck {}: {}: waits for the stems being made (one separation at a time): queued", deck_name(d), song.title));
                return;
            }
        }
        // HV-145 "Instant": the rough pass at once, then the full stems from the background job (the deck switches when they are in)
        if speed == StemSpeed::Instant && crate::stems::can_separate() {
            if let Some(f) = file.clone() {
                self.stem_jobs.enqueue([crate::stemjobs::Job { file: f, title: song.title.clone(), now: true, list: false }]);
                crate::health::event("live_stems", &format!("deck {}: {}: speed instant: rough stems now, the full stems follow from the background job", deck_name(d), song.title));
            }
        }
        // Wave 2: Photon lookahead bar-chunk separation ahead of the playhead ONLY when Photon is actually ready.
        // Never silently run loopback audio when Photon/DrumSep is selected without Photon installed: warn & fall back to ONNX (Auto).
        let algo = self.prefs.effective_stem_algorithm();
        let photon_wanted = self.prefs.stems_backend == crate::stems::StemsBackend::Photon
            || algo == combine_engine::stems::StemAlgorithm::DrumSep;
        let photon_ok = crate::stems::photon_ready();
        let mut fallback_warn: Option<&'static str> = None;
        if photon_wanted && !photon_ok {
            let why = if self.prefs.stems_backend == crate::stems::StemsBackend::Photon {
                "Photon backend selected but not installed"
            } else {
                "DrumSep requires Photon (not installed)"
            };
            fallback_warn = Some(why);
            crate::health::event(
                "live_stems",
                &format!("deck {}: {}: {why}; falling back to ONNX (Auto)", deck_name(d), song.title),
            );
        }
        let use_photon_lookahead = speed != StemSpeed::Wait && photon_ok;
        if use_photon_lookahead {
            let stems = if algo == combine_engine::stems::StemAlgorithm::DrumSep {
                crate::stemdeck::stems_blank_drum_sep(&song)
            } else {
                crate::stemdeck::stems_blank(&song)
            };
            eng.decks[d].stems = Some(stems.clone());
            if let Some(f) = file.as_ref() {
                self.stem_jobs.skip.remove(f);
            }
            self.stem_jobs.preempt_library();
            let bpm = eng.decks[d].track_bpm().unwrap_or(song.bpm).max(40.0);
            crate::health::event(
                "live_stems",
                &format!(
                    "deck {}: {}: Photon lookahead bar-chunk separation started ({:?}, {:.1} BPM)",
                    deck_name(d),
                    song.title,
                    algo,
                    bpm
                ),
            );
            self.message = format!(
                "Deck {}: lookahead bar-chunk stems started for \"{}\" ({}).",
                deck_name(d),
                song.title,
                algo.label()
            );
            self.live_files[d] = file;
            self.live_stems[d] = Some(crate::livestems::LiveJob::start_lookahead(
                song,
                stems,
                eng.decks[d].pos,
                algo,
                bpm,
                rough,
            ));
            return;
        }
        // Live separation (`--separate-live`) uses ONNX models; if only Photon is installed, queue the job via `StemJobs` (`--separate-photon`) while playing the full mix.
        if !crate::stems::onnx_models_ready() && crate::stems::can_separate() {
            if let Some(f) = file.clone() {
                self.stem_jobs.enqueue([crate::stemjobs::Job { file: f, title: song.title.clone(), now: true, list: false }]);
                self.message = format!("Deck {}: \"{}\" plays as the full mix while Photon prepares its stems.", deck_name(d), song.title);
                return;
            }
        }
        let ml = file.clone().filter(|_| crate::stems::onnx_models_ready() && speed != StemSpeed::Instant).map(|file| crate::livestems::MlPlan { file, mode: self.stems_mode(), models: crate::stems::models_dir(), store: crate::stems::cache_dir(), compact: self.prefs.stems_compact });
        if ml.is_none() && speed != StemSpeed::Instant {
            // never silent: say why there is no HT-Demucs plan (a build without the stems feature, or models missing)
            let why = crate::stems::separate_blocker().unwrap_or_else(|| "the song has no file".into());
            crate::health::event("stems_unavailable", &format!("deck {}: {}: no HT-Demucs plan: {why}", deck_name(d), song.title));
        }
        if ml.is_none() && !rough {
            self.message = if let Some(why) = fallback_warn {
                format!("Deck {}: {why}; no ONNX model either — get stems in Preferences > Stems model or Combine Package Manager.", deck_name(d))
            } else {
                crate::model_dl::no_stems_line(deck_name(d))
            };
            crate::health::event("live_stems", &format!("deck {}: {}: no stems and no models: the full song plays", deck_name(d), song.title));
            return;
        }
        if let Some(why) = fallback_warn {
            self.message = format!("Deck {}: {why} — falling back to ONNX (Auto).", deck_name(d));
        }
        // the song itself first (all of it in "other"): the deck sounds as the song meanwhile
        let stems = crate::stemdeck::stems_blank(&song);
        eng.decks[d].stems = Some(stems.clone());
        // one separation at a time: a library song being made gives way (it is queued again)
        if let Some(f) = file.as_ref() {
            self.stem_jobs.skip.remove(f);
        }
        if ml.is_some() {
            // a library song being made gives way to a song the user is playing (stopped, queued again)
            self.stem_jobs.preempt_library();
        }
        crate::health::event("live_stems", &format!("deck {}: {}: stems started on the deck ({})", deck_name(d), song.title, match (rough, ml.is_some()) { (true, true) => "rough, then HT-Demucs", (true, false) => "rough only", _ => "the full song, then HT-Demucs" }));
        self.message = format!("Deck {}: making the stems of \"{}\" now; the full song plays until they are in.", deck_name(d), song.title);
        self.live_files[d] = file;
        self.live_stems[d] = Some(crate::livestems::LiveJob::start_with(song, stems, eng.decks[d].pos, ml, rough));
    }

    /// A soak starts from a defined deck setup (HV-086, 15 Nov 2026: the Yoga's one-hour benchmark
    /// read the saved settings, where the decks were still Stem Decks from HV-098 runs, so every
    /// load started a separation): every deck a Track Deck, nothing made in the background, unless
    /// HARVESTA_SOAK_STEMDECKS=<n> asks for the first n decks to be Stem Decks.
    pub fn soak_deck_setup(&mut self) {
        let n: usize = std::env::var("HARVESTA_SOAK_STEMDECKS").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
        for d in 0..NDECKS {
            self.prefs.stem_flavor[d] = d < n;
            self.prefs.remix_flavor[d] = false;
            self.prefs.live_flavor[d] = false;
            self.prefs.loop_flavor[d] = false;
        }
        self.prefs.stems_library = false;
        // HV-145: a soak runs the DEFAULT path (Live: HT-Demucs ahead of the playhead, as the old stems_live=false did);
        // HARVESTA_SOAK_LIVE_STEMS=1 adds the rough first pass (live_stems_test), and Wait / Instant only when asked for
        // with HARVESTA_SOAK_STEMS_SPEED
        self.prefs.stems_speed = soak_stem_speed(std::env::var("HARVESTA_SOAK_STEMS_SPEED").ok().as_deref());
        // rc.53: the default Load as Stem gesture made every plain load a Stem Deck (a separation per load)
        self.soak_plain = true;
        crate::health::event("soak_decks", &format!("every deck a Track Deck{}; stems in the background off", if n > 0 { format!(" except the first {n} (Stem Decks)") } else { String::new() }));
    }

    /// HV-112: every song with stems queued or being made, each once: the separation running now,
    /// then the queue in order, then the decks' live passes (and detached ones) not yet finished.
    pub fn stem_job_files(&self) -> Vec<PathBuf> {
        let mut v = self.stem_jobs.files();
        let live = (0..NDECKS).filter_map(|d| self.live_stems[d].as_ref().zip(self.live_files[d].as_ref())).filter(|(j, _)| !j.state().finished).map(|(_, f)| f.clone());
        let detached = self.live_detached.iter().filter(|(_, j, _)| !j.state().finished).map(|(f, _, _)| f.clone());
        for f in live.chain(detached) {
            if !v.contains(&f) {
                v.push(f);
            }
        }
        v
    }

    /// HV-098: where a song's stems stand, for the deck's "preparing stems x %, about m:ss left" and the
    /// track list's column. Ready from the store's marks (`stems_ready`, read once per mode), running
    /// from the separation child or a deck's live pass (HT-Demucs share), queued with its place.
    pub fn stems_status(&self, file: &std::path::Path) -> crate::stemjobs::StemStatus {
        use crate::stemjobs::StemStatus;
        // rc.40: a Stems file carries its stems
        if crate::library::is_stem_file(file) {
            return StemStatus::Ready;
        }
        let ready = self.stems_ready.as_ref().is_some_and(|(_, set)| set.contains(&file.display().to_string()) || file.file_name().is_some_and(|n| set.contains(&n.to_string_lossy().to_lowercase())));
        if ready {
            return StemStatus::Ready;
        }
        if let Some(r) = self.stem_jobs.running_info().filter(|r| r.file == file) {
            return StemStatus::Running { pct: r.progress, eta_secs: r.eta_secs, paused: r.paused };
        }
        for d in 0..NDECKS {
            if let (Some(job), Some(f)) = (self.live_stems[d].as_ref(), self.live_files[d].as_ref()) {
                if f == file && !job.state().finished {
                    let ml = job.state().ml;
                    return StemStatus::Running { pct: ml, eta_secs: self.live_eta[d].secs_left(ml), paused: false };
                }
            }
        }
        if let Some((_, job, eta)) = self.live_detached.iter().find(|(f, j, _)| f == file && !j.state().finished) {
            let ml = job.state().ml;
            return StemStatus::Running { pct: ml, eta_secs: eta.secs_left(ml), paused: false };
        }
        match self.stem_jobs.position(file) {
            Some(position) => StemStatus::Queued { position },
            None => StemStatus::None,
        }
    }

    /// The live stems' words for the status line, None when none are being made.
    pub fn live_stems_status(&self) -> Option<String> {
        let parts: Vec<String> = (0..NDECKS)
            .filter_map(|d| {
                let st = self.live_stems[d].as_ref()?.state();
                Some(if st.note == "compact stems" {
                    format!("deck {} {:.0} %", deck_name(d), 100.0 * st.rough)
                } else if st.ml > 0.0 || st.full || st.rough == 0.0 {
                    match self.live_eta[d].secs_left(st.ml) {
                        Some(s) => format!("deck {} preparing {:.0} %, {}", deck_name(d), 100.0 * st.ml, crate::stemjobs::eta_words(s)),
                        None => format!("deck {} preparing {:.0} %", deck_name(d), 100.0 * st.ml),
                    }
                } else {
                    format!("deck {} rough {:.0} %, preparing {:.0} %", deck_name(d), 100.0 * st.rough, 100.0 * st.ml)
                })
            })
            .collect();
        (!parts.is_empty()).then(|| format!("Stems: {}", parts.join(", ")))
    }

    /// rc.33: deck `d` becomes a Stem Deck (its song's stems play; a song without stems gets the
    /// offer to make them) or a Track Deck (the full song plays), as Traktor 4's Deck Flavor.
    pub fn set_flavor(&mut self, d: usize, stem: bool, eng: &mut Engine) {
        if d >= NDECKS || self.prefs.stem_flavor[d] == stem {
            return;
        }
        self.prefs.stem_flavor[d] = stem;
        eng.decks[d].stems_off = !stem;
        crate::health::event("deck_flavor", &format!("deck {}: {}", deck_name(d), if stem { "Stem Deck" } else { "Track Deck" }));
        if stem && eng.decks[d].track.is_some() && eng.decks[d].stems.is_none() {
            self.start_stem_load(d, eng, false);
        }
        self.save_settings(eng);
    }

    /// HV-081, once per frame: stems read for a deck go onto it (if it still has that song),
    /// and the separation queue moves on (paused while any deck plays).
    pub(crate) fn poll_stems(&mut self, eng: &mut Engine) {
        for (d, stem) in std::mem::take(&mut self.flavor_req) {
            self.set_flavor(d, stem, eng);
        }
        for d in 0..NDECKS {
            let got = self.stem_loading[d].as_ref().and_then(|(song, rx)| rx.try_recv().ok().map(|r| (song.clone(), r)));
            let Some((song, r)) = got else { continue };
            self.stem_loading[d] = None;
            // this load is over: the deck waiting longest may load its stems now
            if let Some((nd, nas, waited)) = self.load_gate.finish(d, std::time::Instant::now()) {
                crate::health::event("load_gate", &format!("deck {}: its stems waited {:.0} ms for deck {}'s to be loaded", deck_name(nd), waited.as_secs_f64() * 1000.0, deck_name(d)));
                self.start_stem_load(nd, eng, nas);
            }
            let same = eng.decks[d].track.as_ref().is_some_and(|t| Arc::ptr_eq(t, &song));
            match r {
                Ok((stems, job)) if same => {
                    let mb = stems.iter().map(|s| s.bytes()).sum::<usize>() as f64 / 1e6;
                    // HV-145: from the start of the load to the stems being ready (read from the store, off the screen thread;
                    // a compact entry reads only its masks and is then made from the song as it plays)
                    let ms = self.stem_load_t0[d].take().map(|t| t.elapsed().as_secs_f64() * 1000.0);
                    let format = if job.is_some() { "compact" } else { "flac" };
                    let took = ms.map(|m| format!(" in {m:.0} ms")).unwrap_or_default();
                    crate::health::event("stems_load", &format!("deck {}: {} stems loaded ({mb:.0} MB, format {format}{}){took}", deck_name(d), song.title, if job.is_some() { ", compact: made from the song as it plays" } else { "" }));
                    eng.decks[d].stems = Some(stems);
                    self.live_stems[d] = job;
                    // loaded as stem: the deck becomes a Stem Deck (manual 3100)
                    if std::mem::take(&mut self.stem_switch[d]) {
                        self.set_flavor(d, true, eng);
                        eng.decks[d].stems_off = false;
                    }
                }
                Ok(_) => {}
                // no stems for this song: a Stem Deck (or a song loaded as stem) makes them now and
                // plays the full song until they are in (the user, 15 Nov 2026)
                Err(e) if e.is_empty() => {
                    if same && (self.prefs.stem_flavor[d] || self.stem_switch[d]) {
                        if std::mem::take(&mut self.stem_switch[d]) {
                            self.set_flavor(d, true, eng);
                            eng.decks[d].stems_off = false;
                        }
                        if eng.decks[d].stems.is_none() {
                            self.start_live_stems(d, eng);
                        }
                    }
                }
                Err(e) => {
                    crate::health::event("stems_load", &format!("deck {}: {}: {e}", deck_name(d), song.title));
                    // never silent: stale or unusable stems are made again on a Stem Deck
                    if same {
                        self.message = format!("Deck {}: the stems of \"{}\" could not be used ({e}); making them again.", deck_name(d), song.title);
                        if self.prefs.stem_flavor[d] || std::mem::take(&mut self.stem_switch[d]) {
                            self.start_live_stems(d, eng);
                        }
                    }
                }
            }
        }
        if let Some(msg) = self.stems_moving.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.stems_moving = None;
            // the marks are read again (imported stems show)
            self.stems_ready = None;
            self.message = msg;
        }
        // HV-094 (16 Nov rulings): three or more Stem Decks playing with key lock is the heavy case: a
        // song the user asked for is made at half pace then (the library's songs wait for the decks anyway)
        let heavy = (0..NDECKS).filter(|&k| eng.decks[k].playing && eng.decks[k].stems.is_some() && !eng.decks[k].stems_off && eng.decks[k].keylock_pitch(eng.decks[k].speed()).is_some()).count() >= 3;
        // HV-240: a hot machine slows a deck's own live separation to half pace too (never pauses it, never touches the sound)
        let brake = crate::heatguard::live_brake(crate::heatguard::slope_pause(), crate::heatguard::shed_level());
        let live_slow = heavy || brake.is_some();
        if brake.is_some() != self.live_braked && (self.live_stems.iter().any(Option::is_some) || !self.live_detached.is_empty()) {
            self.live_braked = brake.is_some();
            crate::health::event("live_stems_pace", &crate::heatguard::live_brake_line(brake, crate::heatguard::hold_temp()));
        }
        if brake.is_none() && self.live_stems.iter().all(Option::is_none) && self.live_detached.is_empty() {
            self.live_braked = false;
        }
        // HV-084 phase D: live stems follow their deck's playhead and stop when its song goes
        let mut live_busy = false;
        for d in 0..NDECKS {
            let Some(job) = self.live_stems[d].as_ref() else { continue };
            let same = eng.decks[d].track.as_ref().is_some_and(|t| Arc::ptr_eq(t, &job.song)) && eng.decks[d].stems.as_ref().is_some_and(|s| Arc::ptr_eq(s, &job.stems));
            if !same {
                // another song came onto the deck before its stems were in. HV-098 (rulings of 16 Nov):
                // a pass that is 50 % or more done goes on in the background and its stems are stored
                // for the song; an earlier one is dropped and the song is queued again as a song the user
                // asked for (it starts at once, ahead of the library's songs), from the start
                let st = job.state();
                if !st.finished {
                    let file = self.live_files[d].take();
                    if crate::livestems::keeps_going(st.ml) && file.is_some() {
                        let f = file.unwrap();
                        let job = self.live_stems[d].take().unwrap();
                        job.detach();
                        crate::health::event("live_stems", &format!("deck {}: {}: left the deck at {:.0} % of the HT-Demucs pass: the pass goes on in the background", deck_name(d), job.song.title, 100.0 * st.ml));
                        let eta = std::mem::take(&mut self.live_eta[d]);
                        self.live_detached.push((f, job, eta));
                        self.live_files[d] = None;
                        continue;
                    }
                    if let Some(f) = file {
                        self.stem_jobs.enqueue([crate::stemjobs::Job { file: f, title: job.song.title.clone(), now: true, list: false }]);
                        crate::health::event("live_stems", &format!("deck {}: {}: left the deck at {:.0} % of the HT-Demucs pass: queued again, first in line", deck_name(d), job.song.title, 100.0 * st.ml));
                    }
                }
                self.live_stems[d] = None;
                self.live_files[d] = None;
                self.live_eta[d] = Default::default();
                continue;
            }
            job.set_pos(eng.decks[d].pos);
            job.set_slow(live_slow);
            let st = job.state();
            self.live_eta[d].push(job.elapsed_secs(), st.ml);
            live_busy |= !st.finished;
            if st.finished {
                if st.full {
                    // done: the stems are in the store too (the browser's mark)
                    self.message = format!("Deck {}: the stems of \"{}\" are in.", deck_name(d), job.song.title);
                } else if !st.note.is_empty() && st.note != "compact stems" {
                    self.message = format!("Deck {}: the stems could not be made: {} (the full song plays).", deck_name(d), st.note);
                }
                self.stems_ready = None;
                self.live_stems[d] = None;
                self.live_files[d] = None;
            }
        }
        // passes that went on in the background: pace them, take in the finished ones
        let mut finished_bg: Vec<(PathBuf, String)> = Vec::new();
        for (f, job, eta) in self.live_detached.iter_mut() {
            job.set_slow(live_slow);
            let st = job.state();
            eta.push(job.elapsed_secs(), st.ml);
            if st.finished {
                finished_bg.push((f.clone(), job.song.title.clone()));
            } else {
                live_busy = true;
            }
        }
        for (f, title) in finished_bg {
            self.live_detached.retain(|(g, _, _)| *g != f);
            self.stems_ready = None;
            self.stem_jobs.mark_done(f);
            crate::health::event("live_stems", &format!("{title}: the pass that went on in the background is done: the stems are stored"));
            self.message = format!("The stems of \"{title}\" are ready.");
        }
        let playing = eng.decks.iter().any(|d| d.playing);
        // HV-118: the updater downloads nothing while a deck plays or DJ power mode is on
        crate::update::set_busy_why(playing, self.dj.status().on());
        self.last_playing = playing;
        let mode = self.stems_mode();
        if self.stems_ready.as_ref().is_none_or(|(m, _)| *m != mode) {
            self.stems_ready = Some((mode, crate::stems::ready(&crate::stems::cache_dir(), mode)));
        }
        // one separation at a time: the queue waits while live stems are being made
        for d in 0..NDECKS {
            eng.decks[d].stems_debleed = self.prefs.stems_debleed;
        }
        self.stem_jobs.compact = self.prefs.stems_compact;
        self.stem_jobs.eco = self.prefs.stems_eco;
        self.stem_jobs.library_compact = self.prefs.stems_compact || self.prefs.stems_library_compact;
        self.stem_jobs.backend = self.prefs.stems_backend;
        self.stem_jobs.algorithm = self.prefs.effective_stem_algorithm();
        self.stem_jobs.step(mode, playing, live_busy, heavy, self.dj.status().on());
        // never silent: a separation that failed says so
        if let Some(e) = self.stem_jobs.take_error() {
            self.message = format!("Stems could not be made: {e}");
        }
        // HV-084: the whole library, once the queue has run dry and again as songs come in
        if self.prefs.stems_library && !playing && !self.stem_jobs.busy() && crate::stems::can_separate() && self.stems_lib_at.is_none_or(|t| t.elapsed().as_secs() >= 60) {
            self.stems_lib_at = Some(std::time::Instant::now());
            self.queue_library_stems();
        }
        // a song whose stems were just made, already on a deck: they load now
        for file in self.stem_jobs.take_done() {
            if let Some((_, set)) = self.stems_ready.as_mut() {
                set.insert(file.display().to_string());
                if let Some(n) = file.file_name() {
                    set.insert(n.to_string_lossy().to_lowercase());
                }
            }
            for d in 0..NDECKS {
                let on = eng.decks[d].lib_idx.and_then(|i| self.entries.get(i)).and_then(|e| e.path.as_ref()) == Some(&file);
                if on && eng.decks[d].stems.is_none() {
                    self.start_stem_load(d, eng, false);
                }
            }
        }
    }
}

impl App {
    /// Portable stems, "Export Stems…": the songs' stems (every mode made) into a folder the
    /// user picks (a USB stick for the gig laptop), off this thread. Nothing next to the songs.
    pub fn export_stems(&mut self, idxs: &[usize]) {
        if self.stems_moving.is_some() {
            self.message = "Stems are being copied already.".into();
            return;
        }
        let files: Vec<std::path::PathBuf> = idxs.iter().filter_map(|&i| self.entries.get(i)).filter_map(|e| e.path.clone()).collect();
        let Some(dest) = rfd::FileDialog::new().set_title("Export the stems to").pick_folder() else { return };
        let dest = dest.join("DECKS Stems");
        self.stems_moving = Self::move_stems("export", move || crate::stems::export(&crate::stems::cache_dir(), &files, &dest).map(|m| (m, dest)));
        self.message = "Stems: exporting…".into();
    }

    /// Portable stems, "Import Stems…": an export's folder into the data folder's store; an
    /// entry whose song here differs (same name and size, other content) is skipped and reported.
    pub fn import_stems(&mut self) {
        if self.stems_moving.is_some() {
            self.message = "Stems are being copied already.".into();
            return;
        }
        let Some(src) = rfd::FileDialog::new().set_title("Import stems from (the \"DECKS Stems\" or \"Harvesta Stems\" folder)").pick_folder() else { return };
        let songs: Vec<std::path::PathBuf> = self.entries.iter().filter_map(|e| e.path.clone()).collect();
        self.stems_moving = Self::move_stems("import", move || crate::stems::import(&src, &crate::stems::cache_dir(), &songs).map(|m| (m, src)));
        self.message = "Stems: importing…".into();
    }

    pub(crate) fn move_stems(what: &'static str, job: impl FnOnce() -> Result<(crate::stems::Moved, std::path::PathBuf), String> + Send + 'static) -> Option<std::sync::mpsc::Receiver<String>> {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::Builder::new()
            .name(format!("stems {what}"))
            .spawn(move || {
                let msg = match job() {
                    Ok((m, dir)) => {
                        let mut msg = format!("Stems {what}: {} folder(s) copied ({}).", m.copied, dir.display());
                        if !m.skipped.is_empty() {
                            msg += &format!(" {} skipped: {}", m.skipped.len(), m.skipped.join("; "));
                        }
                        msg
                    }
                    Err(e) => format!("Stems {what} failed: {e}"),
                };
                crate::health::event("stems", &msg);
                let _ = tx.send(msg);
            })
            .ok()
            .map(|_| rx)
    }

    /// Attach this GUI instance to a running `--headless-service` TCP door (`--attach-door <addr>`).
    pub fn attach_to_door(&mut self, addr: &str) {
        self.v2_runtime.attach_to_door(addr);
        self.message = format!("Attached to headless EngineService at {addr}.");
    }

    fn sync_attached_door(&mut self, eng: &mut Engine) {
        let Some(client) = self.v2_runtime.attach_client.as_ref() else {
            return;
        };
        if let Some(snap) = client.take_latest_snapshot() {
            let epoch_changed = self
                .v2_runtime
                .attach_mirror
                .as_ref()
                .is_none_or(|m| m.last_epoch != snap.epoch);
            if epoch_changed {
                eng.set_clock_bpm(snap.master_bpm as f64);
                self.deck_bank_eh = snap.active_decks > 4;
                for d in 0..NDECKS {
                    eng.decks[d].playing = snap.decks[d].playing;
                    eng.decks[d].cue_phones = snap.decks[d].cue_active;
                }
                for i in 0..crate::v2_engine_bridge::EH_DECKS {
                    self.v2_runtime.eh_slots[i].active = snap.decks[4 + i].playing;
                }
                let mut faders = [1.0f32; 8];
                for d in 0..NDECKS {
                    faders[d] = eng.decks[d].volume;
                }
                for i in 0..crate::v2_engine_bridge::EH_DECKS {
                    faders[4 + i] = self.v2_runtime.eh_slots[i].gain;
                }
                let playing: [bool; 8] = std::array::from_fn(|i| snap.decks[i].playing);
                self.v2_runtime.attach_mirror = Some(crate::v2_engine_bridge::AttachMirrorState {
                    last_epoch: snap.epoch,
                    master_bpm: snap.master_bpm,
                    active_decks: snap.active_decks,
                    playing,
                    faders,
                });
            }
        }
        let Some(mirror) = self.v2_runtime.attach_mirror.as_mut() else {
            return;
        };
        let cur_bpm = eng.master_bpm() as f32;
        if (cur_bpm - mirror.master_bpm).abs() > 0.01 {
            client.send_action(combine_engine::service::DoorAction::SetMasterBpm { bpm: cur_bpm });
            mirror.master_bpm = cur_bpm;
        }
        let cur_active = if self.deck_bank_eh { 8 } else if self.four_decks { 4 } else { 2 };
        let norm_active = cur_active.clamp(4, 8);
        if norm_active != mirror.active_decks {
            client.send_action(combine_engine::service::DoorAction::SetActiveDecks { count: norm_active });
            mirror.active_decks = norm_active;
        }
        for d in 0..8 {
            let p = if d < NDECKS {
                eng.decks[d].playing
            } else {
                self.v2_runtime.eh_slots[d - 4].active
            };
            if p != mirror.playing[d] {
                client.send_action(combine_engine::service::DoorAction::PlayToggle { deck: d });
                mirror.playing[d] = p;
            }
            let f = if d < NDECKS {
                eng.decks[d].volume
            } else {
                self.v2_runtime.eh_slots[d - 4].gain
            };
            if (f - mirror.faders[d]).abs() > 0.005 {
                client.send_action(combine_engine::service::DoorAction::DeckFader { deck: d, value: f });
                mirror.faders[d] = f;
            }
        }
    }

    /// Per-frame DECKS v2.1.1 coordinator: pushes lock-free E-H/DrumFill/Plugin flags to audio,
    /// polls headless `EngineService` / `TcpDoorServer` actions & hot-reloadable macro scripts,
    /// and stamps `PerfCapture` events when live performance capture is active.
    pub(crate) fn step_v2_runtime(&mut self, eng: &mut Engine, run_dt: f64) {
        self.v2_runtime.plugins.pump_editors();
        self.sync_attached_door(eng);
        self.v2_runtime.push_rt_controls(
            self.deck_bank_eh,
            self.drum_fill_on,
            self.drum_fill_density,
            self.drum_fill_div,
        );
        let mut playing = [false; 8];
        let mut faders = [1.0f32; 8];
        for i in 0..NDECKS {
            playing[i] = eng.decks[i].playing;
            faders[i] = eng.decks[i].volume;
        }
        for i in 0..crate::v2_engine_bridge::EH_DECKS {
            playing[4 + i] = self.v2_runtime.eh_slots[i].active;
            faders[4 + i] = self.v2_runtime.eh_slots[i].gain;
        }
        let active_decks = if self.deck_bank_eh { 8 } else if self.four_decks { 4 } else { 2 };
        self.v2_runtime.service.sync_from_decks(
            eng.master_bpm() as f32,
            active_decks,
            self.dj_status().on(),
            eng.dropped > 0,
            playing,
            faders,
        );
        let (actions, reloaded) = self.v2_runtime.step_polls();
        if reloaded > 0 {
            self.hybrid_bar_open = true;
            self.hybrid_collapsed = false;
            self.message = format!("Reloaded {reloaded} macro script(s).");
        }
        for act in actions {
            use combine_engine::service::DoorAction;
            match act {
                DoorAction::MasterControl(mc) => eng.apply_master_control(mc),
                DoorAction::DeckFader { deck, value } => {
                    if deck < NDECKS {
                        eng.decks[deck].volume = value.clamp(0.0, 1.0);
                    } else if deck < 8 {
                        self.v2_runtime.eh_slots[deck - 4].gain = value.clamp(0.0, 1.5);
                    }
                }
                DoorAction::DeckCue { deck, active } => {
                    if deck < NDECKS {
                        eng.decks[deck].cue_phones = active;
                    }
                }
                DoorAction::PlayToggle { deck } => {
                    if deck < NDECKS {
                        eng.decks[deck].playing = !eng.decks[deck].playing;
                    } else if deck < 8 {
                        self.v2_runtime.eh_slots[deck - 4].active = !self.v2_runtime.eh_slots[deck - 4].active;
                    }
                }
                DoorAction::SetMasterBpm { bpm } => {
                    eng.set_clock_bpm(bpm as f64);
                }
                DoorAction::SetActiveDecks { count } => {
                    self.deck_bank_eh = count > 4;
                    if count > 4 {
                        self.hybrid_bar_open = true;
                        self.hybrid_collapsed = false;
                    }
                }
                DoorAction::SetDeckKind { deck, kind } => {
                    if deck < NDECKS {
                        eng.decks[deck].live = matches!(kind, combine_engine::deck_dsp::DeckKind::LiveInput);
                        eng.decks[deck].stems_off = !matches!(kind, combine_engine::deck_dsp::DeckKind::StemRemix);
                    } else if deck < 8 {
                        self.v2_runtime.eh_slots[deck - 4].kind = kind;
                    }
                }
                DoorAction::SetDeckRoute { deck, route } => {
                    if (4..8).contains(&deck) {
                        self.v2_runtime.eh_slots[deck - 4].route = route;
                    }
                }
                DoorAction::SetDeckEq { deck, low, mid, high } => {
                    if deck < NDECKS {
                        eng.decks[deck].eq = [
                            (high * 0.5).clamp(0.0, 1.0),
                            (mid * 0.5).clamp(0.0, 1.0),
                            (low * 0.5).clamp(0.0, 1.0),
                        ];
                    }
                }
                DoorAction::SetDeckFilter { deck, value } => {
                    if deck < NDECKS {
                        eng.decks[deck].filter = value.clamp(0.0, 1.0);
                    }
                }
                DoorAction::SetDeckGain { deck, value } => {
                    if deck < NDECKS {
                        eng.decks[deck].gain = (value * 0.5).clamp(0.0, 1.0);
                    } else if deck < 8 {
                        self.v2_runtime.eh_slots[deck - 4].gain = value.clamp(0.0, 1.5);
                    }
                }
                DoorAction::SetStemMute { deck, stem, muted } => {
                    if deck < NDECKS && (stem as usize) < 4 {
                        eng.decks[deck].stem[stem as usize].mute = muted;
                    }
                }
                DoorAction::DrumFill {
                    density,
                    toggle_buildup,
                    cancel_buildup,
                    trigger_crash,
                } => {
                    if let Some(d) = density {
                        self.drum_fill_density = d.clamp(0.0, 1.0);
                        self.drum_fill_on = self.drum_fill_density > 0.0;
                    }
                    if toggle_buildup && !cancel_buildup {
                        self.v2_runtime.shared.trigger_drum_fill_buildup();
                    }
                    if self.drum_fill_on || (toggle_buildup && !cancel_buildup) {
                        self.fill_tray_open = true;
                        self.fill_collapsed = false;
                    }
                    if cancel_buildup {
                        self.v2_runtime
                            .shared
                            .buildup_active
                            .store(false, std::sync::atomic::Ordering::Relaxed);
                    }
                    if trigger_crash {
                        self.v2_runtime
                            .shared
                            .crashes_triggered
                            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    }
                }
                DoorAction::SynthNote { deck, note, velocity, on } => {
                    let slot_idx = if deck >= 4 && deck < 8 { Some(deck - 4) } else { None };
                    if let Some(idx) = slot_idx {
                        let slot = &mut self.v2_runtime.eh_slots[idx];
                        slot.kind = combine_engine::deck_dsp::DeckKind::Synth;
                        slot.active = on;
                        slot.freq_hz = (440.0 * 2.0f32.powf((note as f32 - 69.0) / 12.0)).clamp(27.5, 1760.0);
                        if on {
                            slot.gain = (velocity.clamp(0.0, 1.0) * 0.85).clamp(0.05, 1.5);
                            self.hybrid_bar_open = true;
                            self.hybrid_collapsed = false;
                        }
                    }
                }
                DoorAction::SynthPatch {
                    deck,
                    waveform,
                    cutoff,
                    fm_amount: _,
                } => {
                    if (4..8).contains(&deck) {
                        use crate::v2_engine_bridge::SynthOscMode;
                        use combine_engine::deck_dsp::SynthWaveform;
                        let slot = &mut self.v2_runtime.eh_slots[deck - 4];
                        slot.osc_mode = match waveform {
                            SynthWaveform::Sine => SynthOscMode::Sine,
                            SynthWaveform::Saw => SynthOscMode::Saw,
                            SynthWaveform::Square => SynthOscMode::Pulse,
                            SynthWaveform::Triangle => SynthOscMode::SubBass,
                        };
                        slot.cutoff_norm = cutoff.clamp(0.05, 1.0);
                    }
                }
                DoorAction::PerfCaptureControl {
                    start,
                    stop,
                    clear,
                    session_id: _,
                } => {
                    if clear {
                        self.v2_runtime.perf.stop_recording();
                        self.v2_runtime.perf.script.events.clear();
                    } else if stop {
                        self.v2_runtime.perf.stop_recording();
                    } else if start {
                        self.hybrid_bar_open = true;
                        self.hybrid_collapsed = false;
                        self.v2_runtime
                            .perf
                            .start_recording(eng.out_sr as u32, active_decks, playing, faders, eng.master_vol);
                    }
                }
                DoorAction::PluginParam {
                    deck,
                    plugin_id,
                    param_id,
                    value,
                    ramp_samples,
                } => {
                    let target = if deck < NDECKS {
                        crate::v2_engine_bridge::PluginTarget::Deck(deck)
                    } else {
                        crate::v2_engine_bridge::PluginTarget::Master
                    };
                    if let Some(slot) = self
                        .v2_runtime
                        .plugins
                        .target_summaries(target)
                        .iter()
                        .find(|s| s.plugin_id == plugin_id)
                    {
                        let _ = self.v2_runtime.plugins.queue_target_slot_param(
                            target,
                            slot.slot_idx,
                            param_id,
                            value,
                        );
                    } else {
                        let _ = self.v2_runtime.plugins.host.queue_parameter(
                            combine_api::plugin_host::PluginId(plugin_id),
                            combine_api::plugin_host::ParameterId(param_id),
                            combine_api::plugin_host::ParameterValue(value),
                            ramp_samples,
                        );
                    }
                }
            }
        }
        if self.v2_runtime.perf.recording {
            let beat = eng.master_deck.map(|m| eng.decks[m].beats()).unwrap_or(eng.fx_clock);
            let t = self.v2_runtime.perf.script.events.len() as f64 * run_dt + ui_elapsed_or_step(run_dt);
            self.v2_runtime.perf.capture_frame_diff(t, beat, playing, faders, eng.master_vol);
        }
    }

    /// Live 8-deck snapshot arrays used to seed `PerfCaptureSession::start_recording`.
    pub(crate) fn perf_snapshot_arrays(&self, eng: &Engine) -> (u8, [bool; 8], [f32; 8]) {
        let active_decks: u8 = if self.four_decks { 4 } else { 2 } + if self.deck_bank_eh { 4 } else { 0 };
        let mut playing = [false; 8];
        let mut faders = [1.0f32; 8];
        for d in 0..4 {
            playing[d] = eng.decks[d].playing;
            faders[d] = eng.decks[d].volume;
        }
        for s in 0..4 {
            let slot = &self.v2_runtime.eh_slots[s];
            playing[4 + s] = slot.active;
            faders[4 + s] = slot.gain;
        }
        (active_decks, playing, faders)
    }

    /// Apply a macro [`ScriptCommand`] onto live DECKS / v2 controls.
    pub(crate) fn apply_script_command(&mut self, cmd: crate::v2_engine_bridge::macro_scripts::ScriptCommand, eng: &mut Engine) {
        use crate::v2_engine_bridge::macro_scripts::ScriptCommand;
        match cmd {
            ScriptCommand::PlayToggle { deck } => {
                if deck < NDECKS {
                    eng.decks[deck].playing = !eng.decks[deck].playing;
                } else if deck < 8 {
                    self.v2_runtime.eh_slots[deck - 4].active = !self.v2_runtime.eh_slots[deck - 4].active;
                }
            }
            ScriptCommand::SetDeckVolume { deck, value } => {
                if deck < NDECKS {
                    eng.decks[deck].volume = value.clamp(0.0, 1.0);
                } else if deck < 8 {
                    self.v2_runtime.eh_slots[deck - 4].gain = value.clamp(0.0, 1.5);
                }
            }
            ScriptCommand::SetCrossfader { value } => eng.xfader = value.clamp(-1.0, 1.0),
            ScriptCommand::TriggerDrumFill { on } => {
                self.drum_fill_on = on;
                if on {
                    self.fill_tray_open = true;
                    self.fill_collapsed = false;
                }
            }
            ScriptCommand::SetDrumFillDensity { density } => self.drum_fill_density = density.clamp(0.0, 1.0),
            ScriptCommand::TriggerBuildup => {
                self.v2_runtime.shared.trigger_drum_fill_buildup();
                self.fill_tray_open = true;
                self.fill_collapsed = false;
            }
            ScriptCommand::ToggleEhBank { on } => {
                self.deck_bank_eh = on;
                if on {
                    self.hybrid_bar_open = true;
                    self.hybrid_collapsed = false;
                }
            }
            ScriptCommand::SetEhSlotActive { slot, active } => {
                if slot < crate::v2_engine_bridge::EH_DECKS {
                    self.v2_runtime.eh_slots[slot].active = active;
                    if active {
                        self.hybrid_bar_open = true;
                        self.hybrid_collapsed = false;
                    }
                }
            }
            ScriptCommand::TriggerEhQuantized { slot, grid } => {
                if slot < crate::v2_engine_bridge::EH_DECKS {
                    self.v2_runtime.shared.clock_sync.set_slot_quant(slot, grid, true);
                    self.v2_runtime.shared.clock_sync.schedule_from_master(slot, grid);
                    self.v2_runtime.eh_slots[slot].active = true;
                    self.v2_runtime.shared.slots[slot].store(self.v2_runtime.eh_slots[slot]);
                    self.hybrid_bar_open = true;
                    self.hybrid_collapsed = false;
                }
            }
            ScriptCommand::TogglePerfRecord => {
                if self.v2_runtime.perf.recording {
                    self.v2_runtime.perf.stop_recording();
                } else {
                    self.hybrid_bar_open = true;
                    self.hybrid_collapsed = false;
                    let (active_decks, playing, faders) = self.perf_snapshot_arrays(eng);
                    self.v2_runtime.perf.start_recording(eng.out_sr as u32, active_decks, playing, faders, eng.master_vol);
                }
            }
            ScriptCommand::StatusMessage { text } => self.message = text,
        }
    }
}

fn ui_elapsed_or_step(dt: f64) -> f64 {
    dt.max(1.0 / 120.0)
}

