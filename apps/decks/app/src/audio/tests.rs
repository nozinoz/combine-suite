use super::*;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Engine;
    /// The health log's events since the last call, without HV-043's keep_awake lines (their own
    /// test reads them with `health::take_events`).
    fn take_events() -> Vec<(String, String)> {
        crate::health::take_events().into_iter().filter(|(k, _)| k != "keep_awake").collect()
    }
    use crate::rt::{self, tests::clicks};

    /// A sound system of named devices that can be pulled out; its "stream" is the engine in its
    /// slot, called back by the test.
    #[derive(Default)]
    struct World {
        devices: Vec<String>,
        /// Opens that fail before one works.
        fail: u32,
        /// Opens that fail as if no device were there (and `has_device` says so): the mixer is off.
        off_for: u32,
        /// Opens that work but whose stream never calls back (the DB2 after a power cycle).
        dead: u32,
        /// The streams opened now block in their teardown until the test lets go (a wedged driver).
        hang: bool,
        hung: Vec<Sender<()>>,
        opened: Vec<String>,
        /// Another program holds this device for itself (Traktor in WASAPI exclusive mode): it is
        /// listed, and opening it fails as WASAPI does.
        busy: Option<String>,
        /// The streams call back by themselves, every 5 ms on a thread of their own (for the
        /// tests on the real supervisor thread).
        autoplay: bool,
        /// Every call of `open`.
        tries: u32,
        /// The device can be reset (HV-023), how often it was, and whether a reset brings it back.
        resettable: bool,
        resets: u32,
        reset_fixes: bool,
        /// Windows refuses the restart (3010), or takes until the test answers `reset_reply`.
        reset_refused: bool,
        reset_slow: bool,
        reset_reply: Option<Sender<Result<String, String>>>,
        /// HV-037: the reset is a port cycle (the device is back on USB, `reset_fixes` says whether
        /// its sound is), and Windows' restart after it: how often, and whether that fixes it.
        cycle: bool,
        restarts: u32,
        restart_fixes: bool,
        /// HV-038: whether its hardware is on USB, for a device that can tell (None: it cannot).
        plugged: Option<bool>,
        /// HV-043: whether the computer is asked to stay on, and every change of that.
        awake: bool,
        awake_changes: Vec<bool>,
        /// HV-060: the latency the driver reports (frames in, out).
        latency: Option<(u32, u32)>,
        /// HV-034: how often the devices were looked for (`has_device`: a listing of the drivers).
        listed: u32,
        /// HV-060: the device has a driver control panel; it is on the screen; how often it was
        /// opened and let go.
        panel_ok: bool,
        panel_up: bool,
        panels: u32,
        panel_closes: u32,
        /// HV-034: how often the backend was told an open failed, and to let go of its driver.
        open_fails: u32,
        releases: u32,
        /// HV-217: the device watcher's arrival count.
        arrivals: u64,
    }
    struct Fake(Arc<Mutex<World>>);
    struct FakeStreams {
        slot: Arc<EngineSlot>,
        flags: Arc<StreamFlags>,
        /// The device calls back (`render` below).
        alive: bool,
        hang: Option<Receiver<()>>,
        player: Option<(Arc<AtomicBool>, std::thread::JoinHandle<()>)>,
    }
    /// What WASAPI says to an open of a device another program has in exclusive mode (from the
    /// health log of P2.G2).
    const IN_USE: &str = "Failed to initialize audio client: OS Error -2004287478 (FormatMessageW() returned error 317) (os error -2004287478)";
    impl Backend for Fake {
        type Streams = FakeStreams;
        fn reset_device_possible(&self, _name: &str) -> bool {
            self.0.lock().unwrap().resettable
        }
        fn reset_device(&mut self, name: &str) -> Option<Receiver<Result<String, String>>> {
            if !self.reset_device_possible(name) {
                return None;
            }
            let mut w = self.0.lock().unwrap();
            w.resets += 1;
            let (tx, rx) = std::sync::mpsc::channel();
            if w.reset_refused {
                let _ = tx.send(Err("Windows put the restart off until a reboot".into()));
            } else if w.reset_slow {
                w.reset_reply = Some(tx);
            } else {
                if w.reset_fixes {
                    w.dead = 0;
                }
                let how = if w.cycle { format!("{}: the call took 0.1 s, gone after 0.2 s, on USB after 1.5 s", crate::db2::CYCLED) } else { "Windows restarted it".into() };
                let _ = tx.send(Ok(how));
            }
            Some(rx)
        }
        fn restart_device(&mut self, name: &str) -> Option<Receiver<Result<String, String>>> {
            if !self.reset_device_possible(name) {
                return None;
            }
            let mut w = self.0.lock().unwrap();
            w.restarts += 1;
            if w.restart_fixes {
                w.dead = 0;
            }
            let (tx, rx) = std::sync::mpsc::channel();
            let _ = tx.send(Ok("Windows restarted it".into()));
            Some(rx)
        }
        fn has_device(&self, name: &str) -> bool {
            let mut w = self.0.lock().unwrap();
            w.listed += 1;
            w.off_for == 0 && w.devices.iter().any(|d| d == name)
        }
        fn control_panel_missing(&self, _name: &str) -> Option<String> {
            (!self.0.lock().unwrap().panel_ok).then(|| "no panel here".into())
        }
        fn open_control_panel(&mut self, _name: &str) -> Result<(), String> {
            let mut w = self.0.lock().unwrap();
            w.panels += 1;
            w.panel_up = true;
            Ok(())
        }
        fn control_panel_up(&self) -> bool {
            self.0.lock().unwrap().panel_up
        }
        fn close_control_panel(&mut self) {
            self.0.lock().unwrap().panel_closes += 1;
        }
        fn present(&self, _name: &str) -> Option<bool> {
            self.0.lock().unwrap().plugged
        }
        fn arrivals(&self) -> u64 {
            self.0.lock().unwrap().arrivals
        }
        fn open_failed(&mut self) {
            self.0.lock().unwrap().open_fails += 1;
        }
        fn release_driver(&mut self) {
            self.0.lock().unwrap().releases += 1;
        }
        fn keep_awake(&mut self, on: bool) -> Result<(), String> {
            let mut w = self.0.lock().unwrap();
            w.awake = on;
            w.awake_changes.push(on);
            Ok(())
        }
        fn default_name(&self) -> Option<String> {
            let w = self.0.lock().unwrap();
            if w.off_for == 0 { w.devices.first().cloned() } else { None }
        }
        fn open(&mut self, rt: &mut RtEngine, slot: Arc<EngineSlot>, main: Option<&str>, _phones: Option<&str>, flags: Arc<StreamFlags>) -> Result<(FakeStreams, Opened), String> {
            let mut w = self.0.lock().unwrap();
            w.tries += 1;
            if w.fail > 0 {
                w.fail -= 1;
                return Err("busy".into());
            }
            if w.off_for > 0 {
                w.off_for -= 1;
                return Err("no sound output found".into());
            }
            // the default output is the first device
            let name = match main {
                Some(n) if w.devices.iter().any(|d| d == n) => n.to_string(),
                Some(_) => return Err("not found".into()),
                None => match w.devices.first() {
                    Some(d) => d.clone(),
                    None => return Err("no sound output found".into()),
                },
            };
            if w.busy.as_deref() == Some(name.as_str()) {
                return Err(IN_USE.into());
            }
            w.opened.push(name.clone());
            let alive = w.dead == 0;
            w.dead = w.dead.saturating_sub(1);
            let hang = w.hang.then(|| {
                let (tx, rx) = std::sync::mpsc::channel();
                w.hung.push(tx);
                rx
            });
            let player = (w.autoplay && alive).then(|| {
                let stop = Arc::new(AtomicBool::new(false));
                let (st, sl) = (stop.clone(), slot.clone());
                let t = std::thread::spawn(move || {
                    let mut buf = vec![0.0f32; 2 * 240];
                    while !st.load(Acquire) {
                        sl.render(&mut buf, 2);
                        std::thread::sleep(Duration::from_millis(5));
                    }
                });
                (stop, t)
            });
            rt.set_rate(48000.0);
            let channels = if name.contains("DB2") { 8 } else { 2 };
            let latency = w.latency;
            Ok((FakeStreams { slot, flags, alive, hang, player }, Opened { description: "48.0 kHz".into(), phones_status: "off".into(), device: name, rate: 48000, host: "Fake".into(), channels, latency }))
        }
        fn stop(s: FakeStreams) {
            if let Some((stop, t)) = s.player {
                stop.store(true, Release);
                let _ = t.join();
            }
            if let Some(rx) = &s.hang {
                let _ = rx.recv();
            }
        }
    }

    /// The device calls back `blocks` times (a dead stream does not).
    fn render(sup: &Supervisor<Fake>, blocks: usize) {
        let mut buf = vec![0.0f32; 2 * 480];
        let s = sup.streams.as_ref().expect("no stream");
        if s.alive {
            for _ in 0..blocks {
                s.slot.render(&mut buf, 2);
            }
        }
    }

    /// A look at the engine, in the stream's slot or with the supervisor.
    fn eng<R>(sup: &Supervisor<Fake>, f: impl FnOnce(&Engine) -> R) -> R {
        match &sup.slot {
            Some(s) => s.peek(|rt| f(&rt.engine)).expect("the engine is not in the slot"),
            None => f(&sup.rt.as_ref().expect("the engine is lost").engine),
        }
    }

    fn kinds(ev: &[(String, String)]) -> Vec<&str> {
        ev.iter().map(|(k, _)| k.as_str()).collect()
    }

    const TICK: Duration = Duration::from_millis(20);

    #[test]
    fn a_lost_device_is_reopened_with_backoff_and_the_decks_play_on() {
        let world = Arc::new(Mutex::new(World { devices: vec!["Speakers".into(), "Xone:DB2".into()], ..Default::default() }));
        let mut ui = Engine::new(48000.0);
        let (mut link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world.clone()), rt);
        let o = sup.open(Some("Xone:DB2".into()), None).unwrap();
        assert_eq!(o.device, "Xone:DB2");
        // the channel count and driver reach the user interface and the health log
        assert_eq!((o.channels, sup.status.lock().unwrap().channels), (8, 8));
        let di = sup.device.lock().unwrap().clone();
        assert_eq!((di.host.as_str(), di.channels), ("Fake", 8));
        ui.decks[0].load(clicks(60.0, 124.0), Some(0));
        ui.decks[0].playing = true;
        link.push(&mut ui);
        render(&sup, 100);
        let pos = eng(&sup, |e| e.decks[0].pos);
        assert!(pos > 40000.0);

        // the mixer is unplugged: the error callback flags the stream
        let t0 = Instant::now();
        world.lock().unwrap().devices.retain(|d| d != "Xone:DB2");
        world.lock().unwrap().fail = 1;
        let fl = sup.streams.as_ref().unwrap().flags.clone();
        fl.code.store(ErrorCode::DeviceNotAvailable as u32, Relaxed);
        fl.fatal.store(true, Release);
        sup.step(t0);
        assert!(!sup.running() && sup.retrying());
        let st = sup.status.lock().unwrap().clone();
        assert!(!st.connected && st.message.as_deref().unwrap_or("").contains("Xone:DB2"), "{st:?}");
        assert!(st.banner.as_deref().unwrap_or("").contains("Xone:DB2"), "{st:?}");
        // while it is away the user interface's changes are still taken
        ui.decks[0].volume = 0.4;
        link.push(&mut ui);
        sup.step(t0 + Duration::from_millis(100));
        assert_eq!(sup.rt.as_ref().unwrap().engine.decks[0].volume, 0.4);
        // backoff: the first try (at 200 ms) fails, the next comes 400 ms later
        sup.step(t0 + Duration::from_millis(200));
        assert!(!sup.running());
        sup.step(t0 + Duration::from_millis(500));
        assert!(!sup.running(), "tried again too soon");
        sup.step(t0 + Duration::from_millis(600));
        assert!(sup.running(), "not reopened");
        // the mixer is gone, so the default output took over
        assert_eq!(world.lock().unwrap().opened, ["Xone:DB2", "Speakers"]);
        assert_eq!(sup.status.lock().unwrap().device, "Speakers");
        // same state: the deck plays on from where it was
        assert!(eng(&sup, |e| e.decks[0].playing && e.decks[0].pos == pos && e.decks[0].volume == 0.4));
        render(&sup, 10);
        let now_pos = eng(&sup, |e| e.decks[0].pos);
        assert!(now_pos > pos);
        link.pull(&mut ui);
        assert_eq!(ui.decks[0].pos, now_pos);

        // plugged back in and chosen again
        world.lock().unwrap().devices.push("Xone:DB2".into());
        let o = sup.open(Some("Xone:DB2".into()), None).unwrap();
        assert_eq!(o.device, "Xone:DB2");
        assert!(eng(&sup, |e| e.decks[0].playing));
    }

    #[test]
    fn the_computer_stays_awake_while_a_stream_plays_and_while_a_lost_device_comes_back() {
        // HV-043: Modern Standby (the screen off after the idle timeout) dropped the sound
        crate::health::take_events();
        let world = Arc::new(Mutex::new(World { devices: vec!["Xone:DB2".into()], ..Default::default() }));
        let (_link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world.clone()), rt);
        let t0 = Instant::now();
        sup.step(t0);
        assert!(!world.lock().unwrap().awake, "nothing open yet");
        sup.open(Some("Xone:DB2".into()), None).unwrap();
        sup.step(t0);
        assert!(world.lock().unwrap().awake);
        // the mixer is unplugged: while it is away and tried again, the computer stays on
        world.lock().unwrap().devices.clear();
        let fl = sup.streams.as_ref().unwrap().flags.clone();
        fl.code.store(ErrorCode::DeviceNotAvailable as u32, Relaxed);
        fl.fatal.store(true, Release);
        let mut t = t0;
        run_for(&mut sup, &mut t, 5);
        assert!(!sup.running());
        assert!(world.lock().unwrap().awake, "let go while the device was being brought back");
        // back, and playing
        world.lock().unwrap().devices.push("Xone:DB2".into());
        run_for(&mut sup, &mut t, 5);
        assert!(sup.running());
        // closed on purpose: Windows may idle the screen again; asked once each way, no repeats
        sup.close();
        sup.step(t);
        assert_eq!(world.lock().unwrap().awake_changes, [true, false]);
        let ev = crate::health::take_events();
        assert_eq!(ev.iter().filter(|(k, _)| k == "keep_awake").count(), 2, "{ev:?}");
    }

    /// HV-217: a device that is there but will not open (its unit is off) is tried less and less
    /// often: 1.5 s for 20 tries, then 5 s, 15 s and 30 s, on a fake clock.
    #[test]
    fn a_present_device_that_will_not_open_is_tried_less_and_less_often() {
        take_events();
        let world = Arc::new(Mutex::new(World { devices: vec!["Move".into()], fail: u32::MAX, ..Default::default() }));
        let (_link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world.clone()), rt);
        let t0 = Instant::now();
        assert!(sup.open(Some("Move".into()), None).is_err());
        let mut t = t0;
        let mut last = (t0, 1);
        let mut gaps = Vec::new();
        while t < t0 + Duration::from_secs(3600) {
            t += TICK;
            sup.step(t);
            let n = world.lock().unwrap().tries;
            if n != last.1 {
                gaps.push(t - last.0);
                last = (t, n);
            }
        }
        assert!(gaps[..19].iter().all(|&g| g <= RETRY_PRESENT_MAX + TICK), "{gaps:?}");
        assert!(gaps[19..].iter().any(|&g| g >= Duration::from_secs(5)), "{gaps:?}");
        assert!(gaps[100..].iter().all(|&g| g >= Duration::from_secs(29) && g <= Duration::from_secs(31)), "{:?}", &gaps[100..]);
        let tries = world.lock().unwrap().tries;
        assert!(tries < 200, "{tries} tries in an hour (2400 at one every 1.5 s)");
        assert_eq!(present_cap(0), RETRY_PRESENT_MAX);
        assert_eq!(present_cap(SLOW_AFTER), Duration::from_secs(5));
        assert_eq!(present_cap(SLOW_AFTER * 2), Duration::from_secs(15));
        assert_eq!(present_cap(SLOW_AFTER * 9), Duration::from_secs(30));
    }

    /// HV-217: a device arrival from the watcher sends the waiting reopen at once, however long
    /// the wait had grown; without one it keeps waiting.
    #[test]
    fn a_device_arrival_reopens_at_once_however_long_the_wait() {
        take_events();
        let world = Arc::new(Mutex::new(World { devices: vec!["Move".into()], fail: u32::MAX, ..Default::default() }));
        let (_link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world.clone()), rt);
        let t0 = Instant::now();
        assert!(sup.open(Some("Move".into()), None).is_err());
        let mut t = t0;
        while t < t0 + Duration::from_secs(900) {
            t += TICK;
            sup.step(t);
        }
        assert_eq!(sup.backoff, Duration::from_secs(30));
        // a step with no arrival: no early try
        let before = world.lock().unwrap().tries;
        t += TICK;
        sup.step(t);
        assert_eq!(world.lock().unwrap().tries, before, "tried without an arrival");
        // the unit is switched on; the watcher says so; the very next step tries and it opens
        {
            let mut w = world.lock().unwrap();
            w.fail = 0;
            w.arrivals += 1;
        }
        t += TICK;
        sup.step(t);
        assert_eq!(world.lock().unwrap().tries, before + 1, "not tried at the arrival");
        assert!(sup.running());
    }

    #[test]
    fn backoff_grows_to_its_limit_while_nothing_can_open() {
        let world = Arc::new(Mutex::new(World { devices: vec!["Card".into()], ..Default::default() }));
        let (_link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world.clone()), rt);
        sup.open(Some("Card".into()), None).unwrap();
        world.lock().unwrap().devices.clear();
        sup.streams.as_ref().unwrap().flags.fatal.store(true, Release);
        let t0 = Instant::now();
        sup.step(t0);
        let mut t = t0;
        let mut tries = Vec::new();
        for _ in 0..400 {
            t += Duration::from_millis(50);
            let before = world.lock().unwrap().opened.len();
            sup.step(t);
            if sup.retry_at.is_some_and(|r| r > t) && sup.backoff > RETRY_FIRST && tries.last() != Some(&sup.backoff) {
                tries.push(sup.backoff);
            }
            assert_eq!(world.lock().unwrap().opened.len(), before);
        }
        assert_eq!(tries.first(), Some(&Duration::from_millis(400)));
        assert_eq!(tries.last(), Some(&RETRY_MAX));
        // a device appears: picked up at the next try, and it calls back
        world.lock().unwrap().devices.push("USB Audio".into());
        for _ in 0..80 {
            t += Duration::from_millis(50);
            if sup.running() {
                render(&sup, 1);
            }
            sup.step(t);
        }
        assert!(sup.running());
        let st = sup.status.lock().unwrap().clone();
        assert_eq!(st.device, "USB Audio");
        assert!(st.connected && st.banner.is_none(), "{st:?}");
    }

    #[test]
    fn a_device_that_stops_calling_back_is_found_within_the_threshold_and_reopened_with_its_state() {
        take_events();
        let world = Arc::new(Mutex::new(World { devices: vec!["Xone:DB2".into()], ..Default::default() }));
        let mut ui = Engine::new(48000.0);
        let (mut link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world.clone()), rt);
        sup.open(Some("Xone:DB2".into()), None).unwrap();
        ui.decks[0].load(clicks(60.0, 124.0), Some(0));
        ui.decks[0].playing = true;
        ui.decks[1].load(clicks(60.0, 128.0), Some(1));
        link.push(&mut ui);
        // a callback every 10 ms; the supervisor looks every 20 ms
        let mut t = Instant::now();
        for _ in 0..100 {
            render(&sup, 2);
            sup.step(t);
            t += TICK;
        }
        assert!(sup.running() && sup.status.lock().unwrap().banner.is_none());
        let last_seen = t - TICK;
        let (pos, pos_b) = eng(&sup, |e| (e.decks[0].pos, e.decks[1].pos));
        assert!(pos > 80000.0);

        // the mixer is switched off: no more callbacks, and no error either
        let stalled_at = loop {
            sup.step(t);
            if !sup.running() {
                break t;
            }
            assert!(t - last_seen < RIDE_OUT + TICK * 2, "the silent device was not noticed");
            t += TICK;
        };
        let after = stalled_at - last_seen;
        assert!(after >= RIDE_OUT && after < RIDE_OUT + TICK, "given up after {after:?}");
        assert!(sup.retrying());
        assert_eq!(sup.stats.stalls.load(Relaxed), 1);
        let st = sup.status.lock().unwrap().clone();
        assert_eq!(st.banner.as_deref(), Some("Audio device not responding: reconnecting… (Xone:DB2)"));
        assert!(!st.connected && st.description == "RECONNECTING", "{st:?}");
        // the engine is back with the supervisor, as it was
        assert!(eng(&sup, |e| e.decks[0].playing && e.decks[0].pos == pos && e.decks[1].track.is_some() && !e.decks[1].playing));

        // play is pressed on deck B during the outage: the mirror and the engine take it at once,
        // the playheads stand still
        link.pull(&mut ui);
        ui.decks[1].playing = true;
        link.push(&mut ui);
        sup.step(stalled_at + TICK);
        link.pull(&mut ui);
        assert!(ui.decks[1].playing && link.backlog() == 0, "the press was lost");
        assert!(eng(&sup, |e| e.decks[1].playing && e.decks[1].pos == pos_b && e.decks[0].pos == pos));

        // the mixer is back: reopened at the first retry, 200 ms later; the banner stays until it
        // calls back
        sup.step(stalled_at + RETRY_FIRST);
        assert!(sup.running());
        assert!(sup.status.lock().unwrap().banner.is_some());
        render(&sup, 1);
        sup.step(stalled_at + RETRY_FIRST + TICK);
        let st = sup.status.lock().unwrap().clone();
        assert!(st.connected && st.banner.is_none() && st.message.as_deref().unwrap_or("").contains("Sound is back"), "{st:?}");
        // both decks play from where they were: A on, B from where it was started
        render(&sup, 5);
        assert!(eng(&sup, |e| e.decks[0].pos > pos && e.decks[1].pos > pos_b && e.decks[0].playing && e.decks[1].playing));
        assert_eq!(world.lock().unwrap().opened, ["Xone:DB2", "Xone:DB2"]);

        // HV-192: the deck-play diagnostic's lines (and HV-230's fx_state line) are not what this test is about
        let ev: Vec<_> = take_events().into_iter().filter(|(k, _)| k != "deck_play" && k != "fx_state").collect();
        assert_eq!(kinds(&ev), ["device_opened", "stream_gap", "device_stalled", "device_opened", "device_reopened"], "{ev:?}");
        assert!(ev[1].1.starts_with("Xone:DB2: no callback for 400 ms after 200 callbacks"), "{ev:?}");
        assert!(ev[1].1.ends_with("the stream stays open for up to 5 s"), "{ev:?}");
        assert!(ev[2].1.starts_with("Xone:DB2: no callback for 5000 ms after 200 callbacks"), "{ev:?}");
        assert!(ev[4].1.contains("after 0 failed tries"), "{ev:?}");
    }

    #[test]
    fn a_short_silence_in_mid_set_is_ridden_out_without_a_reopen() {
        // HV-032: a device without a reset stops calling back for 2 s, no error, then goes on by itself
        take_events();
        let world = Arc::new(Mutex::new(World { devices: vec!["Xone:DB2".into()], ..Default::default() }));
        let mut ui = Engine::new(48000.0);
        let (mut link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world.clone()), rt);
        sup.open(Some("Xone:DB2".into()), None).unwrap();
        ui.decks[0].load(clicks(60.0, 124.0), Some(0));
        ui.decks[0].playing = true;
        link.push(&mut ui);
        let mut t = Instant::now();
        for _ in 0..50 {
            render(&sup, 2);
            sup.step(t);
            t += TICK;
        }
        let pos = eng(&sup, |e| e.decks[0].pos);
        for _ in 0..100 {
            sup.step(t);
            assert!(sup.running(), "closed during a 2 s silence");
            t += TICK;
        }
        // the deck waits where it was, and plays on when the callbacks come back
        render(&sup, 2);
        sup.step(t);
        render(&sup, 2);
        sup.step(t + TICK);
        assert!(eng(&sup, |e| e.decks[0].pos > pos && e.decks[0].playing));
        let w = world.lock().unwrap();
        assert_eq!((w.opened.len(), w.resets), (1, 0), "no reopen, no reset");
        drop(w);
        assert_eq!(sup.stats.stalls.load(Relaxed), 0);
        assert!(sup.status.lock().unwrap().banner.is_none());
        let ev = take_events();
        assert_eq!(kinds(&ev), ["device_opened", "stream_gap", "stream_gap"], "{ev:?}");
        assert!(ev[1].1.starts_with("Xone:DB2: no callback for 400 ms after 100 callbacks"), "{ev:?}");
        assert!(ev[2].1.starts_with("Xone:DB2: callbacks back after 20") && ev[2].1.ends_with("ms, without a reopen"), "{ev:?}");
    }

    // Real sleeps (a callback held 700 ms against the close's wait): it fails on a busy machine, so it is
    // not in the main suite. Run it on a quiet one: cargo test an_engine_a_slow_callback -- --ignored
    #[test]
    #[ignore = "perf-gate: 700ms slow callback recovery timing"]
    fn an_engine_a_slow_callback_held_at_close_is_fetched_back_at_the_next_open() {
        take_events();
        let world = Arc::new(Mutex::new(World { devices: vec!["Xone:DB2".into()], ..Default::default() }));
        let (_link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world.clone()), rt);
        sup.open(Some("Xone:DB2".into()), None).unwrap();
        let slot = sup.slot.clone().unwrap();
        let holder = std::thread::spawn(move || {
            slot.peek(|_| std::thread::sleep(Duration::from_millis(700)));
        });
        std::thread::sleep(Duration::from_millis(50));
        sup.close();
        assert!(sup.rt.is_none(), "the callback still had the engine");
        // before the fix this stayed "the engine is not here" for good
        sup.open(Some("Xone:DB2".into()), None).expect("the engine must be fetched back");
        assert!(sup.running());
        holder.join().unwrap();
        let ev = take_events();
        assert!(ev.iter().any(|(k, _)| k == "engine_recovered"), "{ev:?}");
    }

    #[test]
    fn a_teardown_that_never_returns_is_left_behind_and_the_reopen_still_works() {
        take_events();
        let world = Arc::new(Mutex::new(World { devices: vec!["Xone:DB2".into()], hang: true, ..Default::default() }));
        let mut ui = Engine::new(48000.0);
        let (mut link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world.clone()), rt);
        sup.teardown_wait = Duration::from_millis(100);
        sup.open(Some("Xone:DB2".into()), None).unwrap();
        ui.decks[0].load(clicks(60.0, 124.0), Some(0));
        ui.decks[0].playing = true;
        link.push(&mut ui);
        render(&sup, 50);
        let t0 = Instant::now();
        sup.step(t0);
        let pos = eng(&sup, |e| e.decks[0].pos);
        // the device goes silent, and its driver never comes back from stopping the stream
        world.lock().unwrap().hang = false;
        let wall = Instant::now();
        sup.step(t0 + RIDE_OUT);
        let waited = wall.elapsed();
        assert!(!sup.running() && sup.retrying());
        assert!(waited >= Duration::from_millis(100) && waited < Duration::from_secs(1), "waited {waited:?} for the stuck teardown");
        assert_eq!(world.lock().unwrap().hung.len(), 1, "the old stream's teardown is still blocked");
        // the user interface goes on: its changes are taken while the device is away
        ui.decks[0].volume = 0.5;
        link.push(&mut ui);
        sup.step(t0 + RIDE_OUT + TICK);
        assert!(eng(&sup, |e| e.decks[0].volume == 0.5 && e.decks[0].pos == pos && e.decks[0].playing));
        // the reopen works, the deck plays on
        sup.step(t0 + RIDE_OUT + RETRY_FIRST);
        assert!(sup.running());
        render(&sup, 3);
        sup.step(t0 + RIDE_OUT + RETRY_FIRST + TICK);
        assert!(sup.status.lock().unwrap().banner.is_none());
        assert!(eng(&sup, |e| e.decks[0].pos > pos));
        let ev = take_events();
        assert_eq!(kinds(&ev), ["device_opened", "stream_gap", "device_stalled", "teardown_stuck", "device_opened", "device_reopened"], "{ev:?}");
        // the stuck driver lets go at last: noted in the log
        world.lock().unwrap().hung.clear();
        let until = Instant::now() + Duration::from_secs(5);
        let mut t = t0 + RIDE_OUT + RETRY_FIRST + TICK;
        while !take_events().iter().any(|(k, d)| k == "teardown_finished" && d.starts_with("Xone:DB2")) {
            assert!(Instant::now() < until, "the finished teardown was not noticed");
            std::thread::sleep(Duration::from_millis(5));
            render(&sup, 1);
            t += TICK;
            sup.step(t);
        }
        assert!(sup.running());
    }

    #[test]
    fn a_device_that_comes_back_after_several_tries_is_picked_up() {
        take_events();
        let world = Arc::new(Mutex::new(World { devices: vec!["Xone:DB2".into()], ..Default::default() }));
        let mut ui = Engine::new(48000.0);
        let (mut link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world.clone()), rt);
        sup.open(Some("Xone:DB2".into()), None).unwrap();
        ui.decks[0].load(clicks(60.0, 124.0), Some(0));
        ui.decks[0].playing = true;
        link.push(&mut ui);
        let t0 = Instant::now();
        render(&sup, 50);
        sup.step(t0);
        let pos = eng(&sup, |e| e.decks[0].pos);
        // switched off: three tries find no device, then two opens never call back (as the
        // DB2's driver did), then it plays
        {
            let mut w = world.lock().unwrap();
            w.off_for = 3;
            w.dead = 2;
        }
        sup.streams.as_mut().unwrap().alive = false;
        let mut t = t0;
        let back = loop {
            t += TICK;
            if sup.running() {
                render(&sup, 2);
            }
            sup.step(t);
            if sup.running() && sup.status.lock().unwrap().banner.is_none() && t > t0 + RIDE_OUT {
                break t - t0;
            }
            assert!(t - t0 < Duration::from_secs(30), "never came back");
            if !sup.running() {
                assert!(eng(&sup, |e| e.decks[0].pos == pos && e.decks[0].playing), "the state changed during the outage");
            }
        };
        // silent from the start: given up at 5 s (RIDE_OUT); the tries 0.2, 0.4 and 0.8 s later
        // find no device; 1.6 s later a stream opens and never calls back (given up after
        // STALL_FIRST, 0.6 s), 3 s later (RETRY_MAX) another (given up after twice that), and 3 s
        // after that the good one: 15.8 s in all
        let expect = RIDE_OUT + Duration::from_millis(200 + 400 + 800 + 1600) + STALL_FIRST + RETRY_MAX + STALL_FIRST * 2 + RETRY_MAX;
        assert!(back + Duration::from_millis(1000) > expect && back < expect + Duration::from_millis(500), "back after {back:?}, expected about {expect:?}");
        assert_eq!(world.lock().unwrap().opened.len(), 4, "1 + 2 dead + 1");
        let ev = take_events();
        let count = |k: &str| ev.iter().filter(|(x, _)| x == k).count();
        // (failed tries are logged up to the third, then every 20th)
        assert_eq!((count("device_stalled"), count("reopen_failed"), count("device_reopened")), (3, 3, 1), "{ev:?}");
        // the first dead stream is given up after STALL_FIRST, the second after twice that
        for wait in [STALL_FIRST, STALL_FIRST * 2] {
            let text = format!("no callback at all in the {} ms", wait.as_millis());
            assert_eq!(ev.iter().filter(|(k, d)| k == "device_stalled" && d.contains(&text)).count(), 1, "{text}: {ev:?}");
        }
        assert!(ev.iter().any(|(k, d)| k == "device_reopened" && d.contains("after 5 failed tries")), "{ev:?}");
        assert!(eng(&sup, |e| e.decks[0].playing && e.decks[0].pos > pos));
    }

    /// The DB2's driver needs more than a second before its first callback, after every open.
    #[test]
    fn a_slow_first_callback_gets_a_longer_wait_with_each_try_and_ends_in_sound() {
        // (delay of the first callback after each open, the waits given up after before sound:
        // STALL_FIRST doubled per silent open in a row, 0.6, 1.2, 2.4, 4.8 s, up to STALL_FIRST_MAX)
        let w = |n: u32| (STALL_FIRST * 2u32.pow(n)).min(STALL_FIRST_MAX).as_millis() as u64;
        for (delay_ms, waits) in [(1500u64, vec![w(0), w(1)]), (3000, vec![w(0), w(1), w(2)]), (7000, vec![w(0), w(1), w(2), w(3)])] {
            take_events();
            let world = Arc::new(Mutex::new(World { devices: vec!["Xone:DB2".into()], ..Default::default() }));
            let (_link, rt) = rt::pair(Engine::new(48000.0));
            let mut sup = Supervisor::new(Fake(world.clone()), rt);
            sup.open(Some("Xone:DB2".into()), None).unwrap();
            let delay = Duration::from_millis(delay_ms);
            let mut t = Instant::now();
            let mut opened_at = t;
            let mut seen = 1;
            let mut sound = false;
            for _ in 0..3000 {
                t += TICK;
                // the device calls back `delay` after each open, and then goes on calling
                if sup.running() && t >= opened_at + delay {
                    render(&sup, 1);
                }
                sup.step(t);
                let n = world.lock().unwrap().opened.len();
                if n != seen {
                    seen = n;
                    opened_at = t;
                }
                if sup.running() && sup.status.lock().unwrap().banner.is_none() && sup.slot.as_ref().is_some_and(|s| s.beats() > 0) {
                    sound = true;
                    break;
                }
            }
            assert!(sound, "a device that calls back {delay_ms} ms after each open never got sound");
            let ev = take_events();
            let got: Vec<u64> = ev
                .iter()
                .filter(|(k, _)| k == "device_stalled")
                .map(|(_, d)| d.split("in the ").nth(1).unwrap().split(" ms").next().unwrap().parse().unwrap())
                .collect();
            assert_eq!(got, waits, "{delay_ms} ms: {ev:?}");
            assert_eq!(ev.iter().filter(|(k, _)| k == "device_reopened").count(), 1, "{ev:?}");
            assert_eq!(sup.silent_opens, 0, "the wait starts at STALL_FIRST again after sound");
        }
    }

    /// Run the supervisor on its own clock `t` for `secs`, rendering whenever a live stream runs.
    fn run_for(sup: &mut Supervisor<Fake>, t: &mut Instant, secs: u64) {
        for _ in 0..(secs * 1000 / TICK.as_millis() as u64) {
            *t += TICK;
            if sup.running() {
                render(sup, 1);
            }
            sup.step(*t);
        }
    }

    #[test]
    fn a_reset_asked_for_on_the_devices_page_closes_the_stream_first_and_keeps_the_10_s_rule() {
        // HV-046: the one-click DB2 reset goes through the watchdog's own reset path
        take_events();
        let world = Arc::new(Mutex::new(World { devices: vec!["Speakers".into(), "Xone:DB2".into()], resettable: true, reset_fixes: true, plugged: Some(true), ..Default::default() }));
        let (_link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world.clone()), rt);
        let mut t = Instant::now();
        // not on another sound card
        sup.open(Some("Speakers".into()), None).unwrap();
        run_for(&mut sup, &mut t, 1);
        assert!(sup.ask_reset(t).is_err());
        assert_eq!(world.lock().unwrap().resets, 0);
        sup.open(Some("Xone:DB2".into()), None).unwrap();
        run_for(&mut sup, &mut t, 1);
        take_events();
        let said = sup.ask_reset(t);
        assert!(said.is_ok(), "{said:?}");
        // the stream was closed before the reset went to the driver
        assert!(!sup.running());
        assert_eq!(world.lock().unwrap().resets, 1);
        // a second ask while the reset runs, or within 10 s, is refused and does not reach the driver
        let again = sup.ask_reset(t);
        assert!(again.as_ref().is_err_and(|e| e.contains("already under way")), "{again:?}");
        t += TICK;
        sup.step(t);
        let again = sup.ask_reset(t + Duration::from_secs(3));
        assert!(again.as_ref().is_err_and(|e| e.contains("less than 10 s ago")), "{again:?}");
        run_for(&mut sup, &mut t, 3);
        assert!(sup.slot.as_ref().is_some_and(|s| s.beats() > 0), "sound back");
        assert!(sup.status.lock().unwrap().banner.is_none());
        let ev = take_events();
        assert_eq!(kinds(&ev)[..2], ["reset_asked", "db2_reset"], "{ev:?}");
        assert!(kinds(&ev).contains(&"device_reopened"), "{ev:?}");
        assert_eq!(world.lock().unwrap().resets, 1);
        // after 10 s it may be asked again
        t += crate::db2::CYCLE_EVERY;
        assert!(sup.ask_reset(t).is_ok());
        assert_eq!(world.lock().unwrap().resets, 2);
        // unplugged: nothing is sent
        run_for(&mut sup, &mut t, 3);
        t += crate::db2::CYCLE_EVERY;
        world.lock().unwrap().plugged = Some(false);
        assert!(sup.ask_reset(t).is_err());
        assert_eq!(world.lock().unwrap().resets, 2);
    }

    #[test]
    fn a_db2_that_stops_in_mid_set_is_reset_after_1_s_and_plays_on() {
        // HV-023/032: the DB2 stops calling back with no error and opens silent until its USB
        // device is restarted; it is reset at once, with no reopen first
        take_events();
        let world = Arc::new(Mutex::new(World { devices: vec!["Xone:DB2".into()], resettable: true, reset_fixes: true, ..Default::default() }));
        let mut ui = Engine::new(48000.0);
        let (mut link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world.clone()), rt);
        sup.open(Some("Xone:DB2".into()), None).unwrap();
        ui.decks[0].load(clicks(60.0, 124.0), Some(0));
        ui.decks[0].playing = true;
        link.push(&mut ui);
        let mut t = Instant::now();
        for _ in 0..50 {
            render(&sup, 2);
            sup.step(t);
            t += TICK;
        }
        let last_seen = t - TICK;
        let pos = eng(&sup, |e| e.decks[0].pos);
        world.lock().unwrap().dead = 1000;
        sup.streams.as_mut().unwrap().alive = false;
        let stalled_at = loop {
            sup.step(t);
            if !sup.running() {
                break t;
            }
            t += TICK;
        };
        let after = stalled_at - last_seen;
        assert!(after >= RESET_GAP && after < RESET_GAP + TICK, "given up after {after:?}");
        {
            let w = world.lock().unwrap();
            assert_eq!((w.opened.len(), w.resets), (1, 1), "reset at once, no reopen before it");
        }
        run_for(&mut sup, &mut t, 3);
        assert!(sup.slot.as_ref().is_some_and(|s| s.beats() > 0), "sound");
        assert!(sup.status.lock().unwrap().banner.is_none());
        assert!(eng(&sup, |e| e.decks[0].playing && e.decks[0].pos > pos));
        let ev = take_events();
        assert_eq!(
            kinds(&ev),
            ["device_opened", "stream_gap", "device_stalled", "db2_reset", "db2_reset", "device_opened", "device_reopened", "db2_reset"],
            "{ev:?}"
        );
        assert!(ev[1].1.ends_with("the stream stays open for up to 1 s"), "{ev:?}");
        assert!(ev[3].1.starts_with("asking Windows to restart Xone:DB2 after 1.0 s"), "{ev:?}");
        assert_eq!(world.lock().unwrap().resets, 1);
    }

    #[test]
    fn an_unplugged_db2_is_waited_for_without_a_reset_and_plays_again_once_back() {
        // HV-038 (the cable-pull drill of 6 Nov): no pnputil, no power-cycle banner, no opens
        // while it is off USB; the sound is back within a poll of its return
        take_events();
        let world = Arc::new(Mutex::new(World { devices: vec!["Xone:DB2".into()], resettable: true, reset_fixes: true, plugged: Some(true), ..Default::default() }));
        let mut ui = Engine::new(48000.0);
        let (mut link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world.clone()), rt);
        sup.open(Some("Xone:DB2".into()), None).unwrap();
        ui.decks[0].load(clicks(60.0, 124.0), Some(0));
        ui.decks[0].playing = true;
        link.push(&mut ui);
        let mut t = Instant::now();
        for _ in 0..50 {
            render(&sup, 2);
            sup.step(t);
            t += TICK;
        }
        let last_seen = t - TICK;
        // the cable comes out: no more callbacks, and its USB device is gone
        world.lock().unwrap().plugged = Some(false);
        sup.streams.as_mut().unwrap().alive = false;
        let gone_at = loop {
            sup.step(t);
            if !sup.running() {
                break t;
            }
            t += TICK;
        };
        assert!(gone_at - last_seen < STALL_AFTER + 2 * TICK, "given up {:?} after the last callback, not after a ride-out", gone_at - last_seen);
        let tries = world.lock().unwrap().tries;
        for _ in 0..(30_000 / TICK.as_millis() as u64) {
            t += TICK;
            sup.step(t);
        }
        {
            let w = world.lock().unwrap();
            assert_eq!((w.tries, w.resets), (tries, 0), "nothing opened or reset while it is off USB");
        }
        let banner = sup.status.lock().unwrap().banner.clone().unwrap_or_default();
        assert!(banner.contains("disconnected") && banner != POWER_CYCLE_TEXT, "{banner}");
        // back on USB
        world.lock().unwrap().plugged = Some(true);
        let back_at = t;
        let sound_at = loop {
            t += TICK;
            if sup.running() {
                render(&sup, 1);
            }
            sup.step(t);
            if sup.slot.as_ref().is_some_and(|s| s.beats() > 0) && sup.status.lock().unwrap().banner.is_none() {
                break t;
            }
            assert!(t - back_at < Duration::from_secs(2), "no sound within 2 s of its return");
        };
        assert!(sound_at - back_at <= ABSENT_POLL + 2 * TICK, "{:?}", sound_at - back_at);
        // the fake stream's callbacks are not timed: its first one, as the real callback marks it
        sup.stats.first_callback_ms.store(crate::health::unix_ms(), Relaxed);
        sup.step(t + TICK);
        let ev = take_events();
        assert!(!ev.iter().any(|(k, d)| k == "db2_reset" || (k == "device_opened" && d.contains("44100"))), "{ev:?}");
        assert!(ev.iter().any(|(k, _)| k == "device_disconnected"), "{ev:?}");
        // HV-072: its return is logged once, and the first callback after it says how long after
        assert_eq!(ev.iter().filter(|(k, d)| k == "db2_present" && d.starts_with("Xone:DB2: its USB device is back")).count(), 1, "{ev:?}");
        let present = ev.iter().position(|(k, _)| k == "db2_present").unwrap();
        let first = ev.iter().rposition(|(k, _)| k == "first_callback").unwrap();
        assert!(first > present && ev[first].1.contains(" ms after its USB device came back"), "{ev:?}");
        // the silence counts from the last callback
        let away: f64 = ev.iter().find(|(k, _)| k == "device_reopened").unwrap().1.split(" s without").next().unwrap().rsplit(' ').next().unwrap().parse().unwrap();
        let heard = (sound_at - last_seen).as_secs_f64();
        assert!((away - heard).abs() < 0.2, "logged {away} s, silent {heard} s");
    }

    #[test]
    fn a_db2_not_on_usb_at_the_start_is_not_opened_until_it_is() {
        // HV-038: its ASIO driver is listed and "opens" without it (at 44100 Hz, silent)
        take_events();
        let world = Arc::new(Mutex::new(World { devices: vec!["Xone:DB2".into()], resettable: true, plugged: Some(false), ..Default::default() }));
        let (_link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world.clone()), rt);
        assert!(sup.open(Some("Xone:DB2".into()), None).is_err());
        let mut t = Instant::now();
        run_for(&mut sup, &mut t, 10);
        assert_eq!(world.lock().unwrap().tries, 0);
        assert!(sup.status.lock().unwrap().banner.clone().unwrap_or_default().contains("disconnected"));
        world.lock().unwrap().plugged = Some(true);
        run_for(&mut sup, &mut t, 1);
        assert_eq!(world.lock().unwrap().tries, 1);
        assert!(sup.slot.as_ref().is_some_and(|s| s.beats() > 0) && sup.status.lock().unwrap().banner.is_none());
        let ev = take_events();
        assert!(!ev.iter().any(|(k, _)| k == "db2_reset"), "{ev:?}");
    }

    #[test]
    fn a_stuck_db2_is_reset_once_0_6_s_after_it_opened_and_comes_back() {
        // HV-023: the DB2 opens but never calls back until its USB device is restarted; HV-042:
        // the reset comes RESET_AFTER (0.6 s) after the open, and the banner says it is starting
        // until then
        take_events();
        let world = Arc::new(Mutex::new(World { devices: vec!["Xone:DB2".into()], dead: 1000, resettable: true, reset_fixes: true, ..Default::default() }));
        let (_link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world.clone()), rt);
        sup.open(Some("Xone:DB2".into()), None).unwrap();
        assert_eq!(sup.status.lock().unwrap().banner.as_deref(), Some(starting_text("Xone:DB2").as_str()));
        let mut t = Instant::now();
        run_for(&mut sup, &mut t, 30);
        assert_eq!(world.lock().unwrap().resets, 1, "one reset");
        let ev = take_events();
        let resets: Vec<&String> = ev.iter().filter(|(k, _)| k == "db2_reset").map(|(_, d)| d).collect();
        assert_eq!(resets.len(), 3, "{ev:?}");
        let after = format!("asking Windows to restart Xone:DB2 after {:.1} s", RESET_AFTER.as_secs_f64());
        assert!(resets[0].starts_with(&after) && resets[0].ends_with("(its stream is closed)"), "about RESET_AFTER after the open: {resets:?}");
        assert_eq!(resets[1], "Xone:DB2: Windows restarted it", "{resets:?}");
        assert!(resets[2].starts_with("sound back"), "{resets:?}");
        assert!(sup.slot.as_ref().is_some_and(|s| s.beats() > 0), "sound");
        assert!(sup.status.lock().unwrap().banner.is_none());
    }

    #[test]
    fn a_stuck_db2_start_is_heard_within_2_s() {
        // HV-042: open, silent for RESET_AFTER, one reset, RESET_SETTLE, reopen, first callback:
        // the whole stuck start is under 2 s of the fake clock
        take_events();
        let world = Arc::new(Mutex::new(World { devices: vec!["Xone:DB2".into()], dead: 1000, resettable: true, reset_fixes: true, ..Default::default() }));
        let (_link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world.clone()), rt);
        let t0 = Instant::now();
        sup.open(Some("Xone:DB2".into()), None).unwrap();
        let mut t = t0;
        let heard = loop {
            t += TICK;
            if sup.running() {
                render(&sup, 1);
            }
            sup.step(t);
            if sup.slot.as_ref().is_some_and(|s| s.beats() > 0) && sup.status.lock().unwrap().banner.is_none() {
                break t - t0;
            }
            assert!(t - t0 < Duration::from_secs(10), "no sound");
        };
        assert_eq!(world.lock().unwrap().resets, 1, "one reset");
        assert_eq!(world.lock().unwrap().opened.len(), 2, "the stuck open and the one after the reset");
        assert!(heard >= RESET_AFTER + RESET_SETTLE, "heard after {heard:?}");
        assert!(heard < Duration::from_secs(2), "a stuck start took {heard:?}");
    }

    #[test]
    fn a_db2_still_silent_after_its_reset_asks_for_a_power_cycle() {
        take_events();
        let world = Arc::new(Mutex::new(World { devices: vec!["Xone:DB2".into()], dead: 1000, resettable: true, reset_fixes: false, ..Default::default() }));
        let (_link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world.clone()), rt);
        sup.open(Some("Xone:DB2".into()), None).unwrap();
        let mut t = Instant::now();
        run_for(&mut sup, &mut t, 60);
        assert_eq!(world.lock().unwrap().resets, 1, "one reset only, never a loop");
        assert_eq!(world.lock().unwrap().restarts, 0, "Windows' restart was the reset: not again");
        let ev = take_events();
        assert_eq!(ev.iter().filter(|(k, d)| k == "db2_reset" && d.contains("switch it off and on")).count(), 1, "{ev:?}");
        assert_eq!(sup.status.lock().unwrap().banner.as_deref(), Some(POWER_CYCLE_TEXT));
        // the power cycle: the device works again and the usual retries find it
        world.lock().unwrap().dead = 0;
        run_for(&mut sup, &mut t, 30);
        assert!(sup.slot.as_ref().is_some_and(|s| s.beats() > 0), "sound after the power cycle");
        assert!(sup.status.lock().unwrap().banner.is_none());
    }

    #[test]
    fn a_port_cycle_that_brings_the_db2_back_silent_is_followed_by_one_windows_restart() {
        // HV-037 (approved 6 Nov): the cycle works on USB but not for the sound; pnputil does
        take_events();
        let world = Arc::new(Mutex::new(World { devices: vec!["Xone:DB2".into()], dead: 1000, resettable: true, cycle: true, restart_fixes: true, ..Default::default() }));
        let (_link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world.clone()), rt);
        sup.open(Some("Xone:DB2".into()), None).unwrap();
        let mut t = Instant::now();
        run_for(&mut sup, &mut t, 40);
        let counts = { let w = world.lock().unwrap(); (w.resets, w.restarts) };
        assert_eq!(counts, (1, 1), "one cycle, one restart");
        assert!(sup.slot.as_ref().is_some_and(|s| s.beats() > 0), "sound");
        assert!(sup.status.lock().unwrap().banner.is_none());
        let ev = take_events();
        let resets: Vec<&String> = ev.iter().filter(|(k, _)| k == "db2_reset").map(|(_, d)| d).collect();
        assert!(resets[1].starts_with("Xone:DB2: its USB port was cycled"), "{resets:?}");
        let asked = resets.iter().find(|d| d.starts_with("the port cycle brought Xone:DB2 back on USB")).unwrap_or_else(|| panic!("{resets:?}"));
        // the reopen comes RESET_SETTLE after the cycle, and is silent for RESTART_SILENT
        let back: f64 = asked.split(" USB ").nth(1).and_then(|r| r.split(' ').next()).and_then(|v| v.parse().ok()).unwrap();
        let due = (RESET_SETTLE + RESTART_SILENT).as_secs_f64();
        assert!((due..due + 2.5).contains(&back), "asked {back} s after the cycle, due {due} s: {resets:?}");
        assert!(resets.iter().any(|d| *d == "Xone:DB2: Windows restarted it"), "{resets:?}");
        assert!(!resets.iter().any(|d| d.contains("switch it off and on")), "{resets:?}");
    }

    #[test]
    fn a_db2_still_silent_after_the_port_cycle_and_the_restart_asks_for_a_power_cycle() {
        take_events();
        let world = Arc::new(Mutex::new(World { devices: vec!["Xone:DB2".into()], dead: 1000, resettable: true, cycle: true, ..Default::default() }));
        let (_link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world.clone()), rt);
        sup.open(Some("Xone:DB2".into()), None).unwrap();
        let mut t = Instant::now();
        run_for(&mut sup, &mut t, 90);
        let counts = { let w = world.lock().unwrap(); (w.resets, w.restarts) };
        assert_eq!(counts, (1, 1), "at most one restart per stall");
        assert_eq!(sup.status.lock().unwrap().banner.as_deref(), Some(POWER_CYCLE_TEXT));
        let ev = take_events();
        assert_eq!(ev.iter().filter(|(k, d)| k == "db2_reset" && d.contains("switch it off and on")).count(), 1, "{ev:?}");
        // the power cycle at last brings it back
        world.lock().unwrap().dead = 0;
        run_for(&mut sup, &mut t, 30);
        assert!(sup.slot.as_ref().is_some_and(|s| s.beats() > 0), "sound after the power cycle");
    }

    #[test]
    fn a_db2_on_asio_at_another_rate_than_chosen_counts_as_not_there() {
        // HV-038: the DB2's driver without its mixer opens at 44100 Hz and never calls back
        let absent = db2_absent_by_rate("Xone:DB2 USB ASIO driver", "ASIO", 44100, 0);
        assert_eq!(absent.as_deref(), Some("not connected: its driver offers only 44100 Hz, so the mixer is not on USB"));
        assert_eq!(db2_absent_by_rate("Xone:DB2 USB ASIO driver", "ASIO", 48000, 0), None);
        // the rate chosen in Audio Setup is the one expected
        assert_eq!(db2_absent_by_rate("Xone:DB2 USB ASIO driver", "ASIO", 44100, 44100), None);
        assert!(db2_absent_by_rate("Xone:DB2 USB ASIO driver", "asio", 48000, 44100).is_some());
        // other devices and the DB2's Windows outputs are not judged by their rate
        assert_eq!(db2_absent_by_rate("Speakers (Realtek)", "ASIO", 44100, 0), None);
        assert_eq!(db2_absent_by_rate("Xone:DB2 (Windows)", "WASAPI", 44100, 0), None);
    }

    #[test]
    fn nothing_is_opened_while_windows_restarts_the_db2() {
        take_events();
        let world = Arc::new(Mutex::new(World { devices: vec!["Xone:DB2".into()], dead: 1000, resettable: true, reset_slow: true, ..Default::default() }));
        let (_link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world.clone()), rt);
        sup.open(Some("Xone:DB2".into()), None).unwrap();
        let mut t = Instant::now();
        run_for(&mut sup, &mut t, 15);
        let opens = world.lock().unwrap().opened.len();
        assert!(world.lock().unwrap().reset_reply.is_some(), "the reset was asked for");
        assert!(!sup.running(), "no stream is open while the device restarts");
        // Windows takes its time: no open meanwhile
        for _ in 0..(20_000 / TICK.as_millis() as u64) {
            t += TICK;
            sup.step(t);
        }
        assert_eq!(world.lock().unwrap().opened.len(), opens, "opened during the restart");
        // done: the device works again, and the next open finds it
        {
            let mut w = world.lock().unwrap();
            w.dead = 0;
            let _ = w.reset_reply.take().unwrap().send(Ok("Windows restarted it (5.0 s)".into()));
        }
        for _ in 0..(3_000 / TICK.as_millis() as u64) {
            t += TICK;
            if sup.running() {
                render(&sup, 1);
            }
            sup.step(t);
        }
        assert!(sup.slot.as_ref().is_some_and(|s| s.beats() > 0), "sound");
        assert!(sup.status.lock().unwrap().banner.is_none());
        let ev = take_events();
        assert!(ev.iter().any(|(k, d)| k == "db2_reset" && d == "Xone:DB2: Windows restarted it (5.0 s)"), "{ev:?}");
    }

    #[test]
    fn a_restart_windows_puts_off_asks_for_a_power_cycle_at_once() {
        take_events();
        let world = Arc::new(Mutex::new(World { devices: vec!["Xone:DB2".into()], dead: 1000, resettable: true, reset_refused: true, ..Default::default() }));
        let (_link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world.clone()), rt);
        sup.open(Some("Xone:DB2".into()), None).unwrap();
        let mut t = Instant::now();
        run_for(&mut sup, &mut t, 15);
        assert_eq!(world.lock().unwrap().resets, 1);
        assert_eq!(sup.status.lock().unwrap().banner.as_deref(), Some(POWER_CYCLE_TEXT));
        let ev = take_events();
        assert!(ev.iter().any(|(k, d)| k == "db2_reset" && d.contains("the restart did not happen: Windows put the restart off")), "{ev:?}");
    }

    #[test]
    fn a_db2_that_keeps_stalling_is_restarted_at_most_3_times_in_2_minutes() {
        take_events();
        let world = Arc::new(Mutex::new(World { devices: vec!["Xone:DB2".into()], dead: 1000, resettable: true, reset_fixes: true, ..Default::default() }));
        let (_link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world.clone()), rt);
        sup.open(Some("Xone:DB2".into()), None).unwrap();
        let mut t = Instant::now();
        let mut starts = Vec::new();
        for _ in 0..8 {
            run_for(&mut sup, &mut t, 6);
            let back = {
                let mut w = world.lock().unwrap();
                let back = w.dead == 0;
                if back {
                    w.dead = 1000;
                    starts.push(w.resets);
                }
                back
            };
            if back {
                // the restart brought the sound back; the DB2 stalls again at once (no more callbacks)
                for _ in 0..(2_000 / TICK.as_millis() as u64) {
                    t += TICK;
                    sup.step(t);
                }
            }
        }
        run_for(&mut sup, &mut t, 20);
        assert_eq!(world.lock().unwrap().resets, 3, "never a fourth restart in 2 minutes ({starts:?})");
        assert_eq!(sup.status.lock().unwrap().banner.as_deref(), Some(POWER_CYCLE_TEXT));
        let ev = take_events();
        assert!(ev.iter().any(|(k, d)| k == "db2_reset" && d.contains("stalled again") && d.contains("no more")), "{ev:?}");
        // the user's power cycle works again
        world.lock().unwrap().dead = 0;
        run_for(&mut sup, &mut t, 30);
        assert!(sup.slot.as_ref().is_some_and(|s| s.beats() > 0));
    }

    #[test]
    fn a_restart_gate_spaces_restarts_10_s_apart() {
        let world = Arc::new(Mutex::new(World { devices: vec!["Xone:DB2".into()], ..Default::default() }));
        let (_link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world), rt);
        let t = Instant::now();
        assert!(sup.restart_gate(t, "Xone:DB2", true));
        sup.restart_log.push(t);
        assert!(!sup.restart_gate(t + Duration::from_secs(9), "Xone:DB2", true), "too soon");
        assert!(!sup.asked_power_cycle, "too soon is not the cap");
        assert!(sup.restart_gate(t + Duration::from_secs(11), "Xone:DB2", true));
        sup.restart_log.push(t + Duration::from_secs(11));
        sup.restart_log.push(t + Duration::from_secs(22));
        assert!(!sup.restart_gate(t + Duration::from_secs(33), "Xone:DB2", true));
        assert!(sup.asked_power_cycle, "the cap asks for a power cycle");
        // 2 minutes after the first, the oldest has aged out
        sup.asked_power_cycle = false;
        assert!(sup.restart_gate(t + Duration::from_secs(125), "Xone:DB2", true));
    }

    #[test]
    fn a_device_without_a_reset_keeps_the_usual_retries() {
        take_events();
        let world = Arc::new(Mutex::new(World { devices: vec!["Speakers".into()], dead: 1000, ..Default::default() }));
        let (_link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world.clone()), rt);
        sup.open(Some("Speakers".into()), None).unwrap();
        let mut t = Instant::now();
        run_for(&mut sup, &mut t, 40);
        assert!(!take_events().iter().any(|(k, _)| k == "db2_reset"));
        assert_ne!(sup.status.lock().unwrap().banner.as_deref(), Some(POWER_CYCLE_TEXT));
    }

    #[test]
    fn a_late_callback_of_the_given_up_stream_plays_silence() {
        let _w = rt::tests::alloc::watch_lock();
        let world = Arc::new(Mutex::new(World { devices: vec!["Xone:DB2".into()], ..Default::default() }));
        let mut ui = Engine::new(48000.0);
        let (mut link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world.clone()), rt);
        sup.open(Some("Xone:DB2".into()), None).unwrap();
        ui.decks[0].load(clicks(60.0, 124.0), Some(0));
        ui.decks[0].playing = true;
        link.push(&mut ui);
        render(&sup, 20);
        let t0 = Instant::now();
        sup.step(t0);
        // the stalled stream's callback, as its driver thread still holds it
        let old = sup.slot.clone().unwrap();
        sup.step(t0 + RIDE_OUT);
        assert!(!sup.running());
        sup.step(t0 + RIDE_OUT + RETRY_FIRST);
        assert!(sup.running());
        render(&sup, 5);
        let pos = eng(&sup, |e| e.decks[0].pos);
        // the old driver wakes up after all and calls back: silence, the engine is not touched
        let mut buf = vec![0.7f32; 8 * 512];
        let allocs = rt::tests::alloc::count_on_this_thread(|| {
            for _ in 0..10 {
                assert!(!old.render(&mut buf, 8));
            }
        });
        assert!(buf.iter().all(|&x| x == 0.0), "the old stream must play silence");
        assert_eq!(eng(&sup, |e| e.decks[0].pos), pos);
        if let Some(n) = allocs {
            assert_eq!(n, 0, "the late callback allocated");
        }
        // the new stream plays on
        render(&sup, 5);
        assert!(eng(&sup, |e| e.decks[0].pos) > pos);
        drop(old);
    }

    /// The process's private memory (commit charge), bytes.
    #[cfg(windows)]
    fn private_bytes() -> u64 {
        #[repr(C)]
        #[derive(Default)]
        struct Counters {
            cb: u32,
            page_fault_count: u32,
            sizes: [usize; 8],
        }
        // psapi's name for sys::process_rss_bytes' call (kernel32's under that name would clash
        // with its declaration there)
        #[link(name = "psapi")]
        unsafe extern "system" {
            fn GetProcessMemoryInfo(process: isize, c: *mut Counters, cb: u32) -> i32;
        }
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetCurrentProcess() -> isize;
        }
        let mut c = Counters { cb: std::mem::size_of::<Counters>() as u32, ..Default::default() };
        // SAFETY: the call only fills the struct it is given, whose size it is told
        if unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &mut c, c.cb) } == 0 {
            return 0;
        }
        // PROCESS_MEMORY_COUNTERS: ... QuotaNonPagedPoolUsage, PagefileUsage (= private bytes)
        c.sizes[6] as u64
    }
    #[cfg(not(windows))]
    fn private_bytes() -> u64 {
        0
    }

    /// HV-034: something whose going is counted (a kept driver's ASIOExit).
    struct Held(Arc<AtomicU32>);
    impl Drop for Held {
        fn drop(&mut self) {
            self.0.fetch_add(1, Relaxed);
        }
    }

    fn key(name: &str, rate: u32, buffer: u32) -> KeepKey {
        KeepKey { name: name.into(), rate, buffer }
    }

    #[test]
    fn a_kept_driver_is_used_again_only_for_the_same_device_rate_and_buffer() {
        // HV-034: reopens of the DB2 use the instance loaded at the last open; a device change
        // (another driver, rate or buffer) lets it go before the new one loads
        let gone = Arc::new(AtomicU32::new(0));
        let mut keep = DriverKeep::default();
        keep.keep(key("Xone:DB2 USB ASIO driver", 48000, 0), Held(gone.clone()));
        let again = keep.take_for(&key("Xone:DB2 USB ASIO driver", 48000, 0));
        assert!(again.is_some(), "the same device is used again");
        assert_eq!(gone.load(Relaxed), 0, "and stays loaded");
        keep.keep(key("Xone:DB2 USB ASIO driver", 48000, 0), again.unwrap());
        for other in [key("ASIO4ALL v2", 48000, 0), key("Xone:DB2 USB ASIO driver", 44100, 0), key("Xone:DB2 USB ASIO driver", 48000, 256)] {
            let before = gone.load(Relaxed);
            assert!(keep.take_for(&other).is_none(), "{other:?} loads afresh");
            assert_eq!(gone.load(Relaxed), before + 1, "the kept one goes first ({other:?})");
            keep.keep(other, Held(gone.clone()));
        }
        assert!(keep.release().is_some());
        assert!(keep.release().is_none(), "let go once");
    }

    #[test]
    fn a_failed_open_loads_the_driver_afresh() {
        // HV-034: the open takes the kept driver out and keeps it again only when the stream
        // plays; when it fails, the driver goes with it, and the backend is told (open_failed)
        let gone = Arc::new(AtomicU32::new(0));
        let mut keep = DriverKeep::default();
        let k = key("Xone:DB2 USB ASIO driver", 48000, 0);
        keep.keep(k.clone(), Held(gone.clone()));
        drop(keep.take_for(&k));
        assert_eq!(gone.load(Relaxed), 1);
        assert!(keep.take_for(&k).is_none(), "the next open loads it afresh");

        let world = Arc::new(Mutex::new(World { devices: vec!["Xone:DB2".into()], fail: 1, ..Default::default() }));
        let (_link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world.clone()), rt);
        assert!(sup.open(Some("Xone:DB2".into()), None).is_err());
        assert_eq!(world.lock().unwrap().open_fails, 1);
    }

    #[test]
    fn losing_the_device_from_usb_lets_go_of_the_kept_driver() {
        // HV-034: a DB2 gone from USB is loaded afresh when it is back
        let world = Arc::new(Mutex::new(World { devices: vec!["Xone:DB2".into()], plugged: Some(true), ..Default::default() }));
        let (_link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world.clone()), rt);
        sup.open(Some("Xone:DB2".into()), None).unwrap();
        assert_eq!(world.lock().unwrap().releases, 0, "kept while it plays");
        sup.open(Some("Xone:DB2".into()), None).unwrap();
        assert_eq!(world.lock().unwrap().releases, 0, "and over a reopen while it is there");
        world.lock().unwrap().plugged = Some(false);
        assert!(sup.open(Some("Xone:DB2".into()), None).is_err());
        assert!(world.lock().unwrap().releases >= 1, "let go once it is off USB");
    }

    #[test]
    fn the_open_logs_the_latency_the_driver_reports() {
        // HV-060: the panel check compares the driver's own latency with Traktor's
        take_events();
        let world = Arc::new(Mutex::new(World { devices: vec!["Xone:DB2".into()], latency: Some((512, 1024)), ..Default::default() }));
        let (_link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world.clone()), rt);
        sup.open(Some("Xone:DB2".into()), None).unwrap();
        let ev = take_events();
        let opened = ev.iter().find(|(k, _)| k == "device_opened").map(|(_, d)| d.clone()).unwrap_or_default();
        assert!(opened.contains("driver latency in 512 frames (10.7 ms), out 1024 frames (21.3 ms)"), "{opened}");
        world.lock().unwrap().latency = None;
        sup.open(Some("Xone:DB2".into()), None).unwrap();
        assert!(take_events().iter().any(|(k, d)| k == "device_opened" && d.contains("driver latency not reported")));
    }

    /// HV-034: open and close the real sound card many times (HARVESTA_REOPENS, 30 by default; the
    /// acceptance asks for 200) and count the process's handles (in all and by type) and private
    /// memory. The counts after the first 5 reopens are the start: the end must be within a few
    /// percent. WASAPI on the mini PC. On the laptop, the ASIO build (`--features asio`) with
    /// HARVESTA_DEVICE set to the DB2's ASIO driver name: a name with "ASIO" in it (or
    /// HARVESTA_HOST=ASIO) selects the ASIO host and reads Windows' ASIO registry. Each stream is
    /// given up to HARVESTA_FIRST_CALLBACK_MS (3000) for its first callback, with this thread's
    /// window messages pumped meanwhile as the supervisor pumps them (some drivers start through
    /// their hidden window). HARVESTA_TEARDOWN=here stops each stream on this thread, the one that
    /// opened it, instead of on a teardown thread.
    #[test]
    #[ignore = "hardware: opens real Windows audio/ASIO device"]
    fn reopening_the_real_sound_card_leaves_no_handles() {
        let _com = com::enter_sta();
        let device = std::env::var("HARVESTA_DEVICE").ok();
        let host = std::env::var("HARVESTA_HOST").ok().or_else(|| device.as_ref().filter(|d| d.to_ascii_uppercase().contains(ASIO)).map(|_| ASIO.to_string()));
        if let Some(h) = &host {
            let Some(h) = drivers().into_iter().find(|d| d.eq_ignore_ascii_case(h)) else { panic!("this build has no {h} (ASIO needs --features asio): {:?}", drivers()) };
            if h == ASIO {
                REAL_REG.store(true, Release);
            }
            set_driver(&h);
        }
        let n: usize = std::env::var("HARVESTA_REOPENS").ok().and_then(|v| v.parse().ok()).unwrap_or(30).max(10);
        let wait = Duration::from_millis(std::env::var("HARVESTA_FIRST_CALLBACK_MS").ok().and_then(|v| v.parse().ok()).unwrap_or(3000));
        let (_link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(CpalBackend::default(), rt);
        sup.teardown_here = std::env::var("HARVESTA_TEARDOWN").is_ok_and(|v| v == "here");
        eprintln!("host {}, device {device:?}, {n} reopens, teardown on {}", driver(), if sup.teardown_here { "this thread" } else { "a teardown thread" });
        let pump_for = |ms: u64| {
            let t = Instant::now();
            while t.elapsed() < Duration::from_millis(ms) {
                com::pump();
                std::thread::sleep(Duration::from_millis(2));
            }
        };
        let mut counts = Vec::new();
        let mut private = Vec::new();
        let mut types = Vec::new();
        let mut first_ms = Vec::new();
        let t0 = Instant::now();
        for i in 0..n {
            sup.open(device.clone(), None).expect("open");
            let opened = Instant::now();
            // the first callback (the step below logs it as `callback_thread`)
            while sup.flags.boost.load(Relaxed) == 0 && opened.elapsed() < wait {
                com::pump();
                std::thread::sleep(Duration::from_millis(2));
            }
            if sup.flags.boost.load(Relaxed) != 0 {
                first_ms.push(opened.elapsed().as_millis() as u64);
            }
            // a few callbacks more, a short play
            pump_for(50);
            sup.step(Instant::now());
            sup.close();
            pump_for(100);
            counts.push(crate::sys::process_handles().unwrap_or(0));
            private.push(private_bytes());
            if i == 4 || i == n - 1 {
                types.push(crate::sys::handle_types().unwrap_or_default());
            }
        }
        let mb = |b: u64| b as f64 / 1048576.0;
        eprintln!("{n} reopens in {:.0} s; handles after each: {counts:?}", t0.elapsed().as_secs_f64());
        eprintln!("private memory: {:.1} MB after 5, {:.1} MB at the end", mb(private[4]), mb(private[n - 1]));
        // the handle types whose count changed from reopen 5 to the end
        let (a, b) = (&types[0], &types[1]);
        let mut names: Vec<&String> = a.iter().chain(b.iter()).map(|t| &t.0).collect();
        names.sort();
        names.dedup();
        let of = |v: &Vec<(String, u32)>, k: &str| v.iter().find(|t| t.0 == k).map(|t| t.1 as i64).unwrap_or(0);
        let changed: Vec<String> = names.iter().filter(|k| of(a, k) != of(b, k)).map(|k| format!("{k} {} -> {} ({:+})", of(a, k), of(b, k), of(b, k) - of(a, k))).collect();
        eprintln!("handles by type after 5: {a:?}");
        eprintln!("changed by the end: {}", if changed.is_empty() { "none".to_string() } else { changed.join(", ") });
        let ev = take_events();
        let opens: Vec<&String> = ev.iter().filter(|(k, _)| k == "device_opened").map(|(_, d)| d).collect();
        eprintln!("the first open: {:?}", opens.first());
        let boosts: Vec<&String> = ev.iter().filter(|(k, _)| k == "callback_thread").map(|(_, d)| d).collect();
        first_ms.sort();
        eprintln!(
            "{} of {n} streams called back within {} ms (after the open returned: median {:?} ms, slowest {:?} ms); the first one's thread: {:?}",
            first_ms.len(),
            wait.as_millis(),
            first_ms.get(first_ms.len() / 2),
            first_ms.last(),
            boosts.first()
        );
        let stream_held = crate::sys::stream_audio_threads_held();
        drop(sup);
        drop(_link);
        let held = crate::sys::audio_threads_held();
        eprintln!("MMCSS registrations still held: stream={stream_held}, total={held}");
        REAL_REG.store(false, Release);
        let (h0, h1) = (counts[4] as f64, counts[n - 1] as f64);
        assert!(h1 <= h0 * 1.02 + 5.0, "handles grow with each reopen: {h0} after 5, {h1} after {n}: {counts:?}");
        let (p0, p1) = (private[4] as f64, private[n - 1] as f64);
        assert!(p1 <= p0 * 1.03 + 2.0 * 1048576.0, "private memory grows with each reopen: {:.1} MB after 5, {:.1} MB after {n}", mb(private[4]), mb(private[n - 1]));
        assert_eq!(first_ms.len(), n, "every stream called back within {} ms", wait.as_millis());
        assert_eq!(boosts.len(), n, "every stream's callback thread is boosted once");
        assert_eq!(stream_held, 0, "an MMCSS stream registration outlived its stream");
        assert_eq!(held, 0, "an MMCSS registration outlived its stream");
    }

    /// HV-063 tests share the ASIO globals (the made-up registry, ASIO_OPEN, the caps).
    static ASIO_TESTS: Mutex<()> = Mutex::new(());

    fn fake_asio() -> Arc<crate::sys::FakeReg> {
        let mut reg = crate::sys::FakeReg::default();
        reg.driver("ASIO4ALL v2", "{232685C6-6548-49D8-846D-4141A3EF7560}", Some("ASIO4ALL v2"), r"C:\x\asio4all64.dll");
        reg.driver("XONE_DB2", "{11111111-2222-3333-4444-555555555555}", Some("XONE:DB2"), r"C:\x\XONE_DB2_x64.dll");
        let reg = Arc::new(reg);
        *TEST_REG.lock().unwrap() = Some(reg.clone());
        reg
    }

    #[test]
    fn asio_devices_are_listed_from_the_registry_without_loading_a_driver() {
        let _t = ASIO_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        let _reg = fake_asio();
        with_caps(|all| all.clear());
        let loads = ASIO_LOADS.load(Relaxed);
        let (rate, fb) = (preferred_rate(), fallback());
        set_fallback(None);
        // every listing and lookup the app, Audio Setup, the auto set-up, the watcher and the
        // supervisor make, before any open
        let list = list_devices(ASIO);
        assert_eq!(list.iter().map(|d| d.name.as_str()).collect::<Vec<_>>(), ["ASIO4ALL v2", "XONE:DB2"]);
        // nothing is known of a driver until its first open
        assert!(list.iter().all(|d| d.outputs == 0 && d.rates.is_empty() && d.buffer.is_none()), "{list:?}");
        assert!(has_device_on(ASIO, "XONE:DB2") && !has_device_on(ASIO, "Xone:DB4"));
        assert_eq!(default_name_on(ASIO).as_deref(), Some("ASIO4ALL v2"));
        assert_eq!(default_output_label_on(ASIO).as_deref(), Some("ASIO4ALL v2 (ASIO)"));
        assert!(supported_rates_on(ASIO, Some("XONE:DB2")).is_empty());
        // the start-up probe: the chosen 48 kHz, confirmed at the open
        set_preferred_rate(48000);
        assert_eq!(probe_rate_on(ASIO, Some("XONE:DB2")), Some(48000.0));
        // no rate chosen and never opened: not known (the app starts at FALLBACK_SR)
        set_preferred_rate(0);
        assert_eq!(probe_rate_on(ASIO, Some("XONE:DB2")), None);
        // the last good open said 8 outputs at 48 kHz: shown, and the probe uses it
        remember_asio_caps("XONE:DB2", AsioCaps { outputs: 8, inputs: 8, rate: 48000, rates: vec![44100, 48000], format: "f32".into(), buffer: Some((512, 512)) });
        let db2 = list_devices(ASIO).into_iter().find(|d| d.name == "XONE:DB2").unwrap();
        assert_eq!((db2.outputs, db2.rates.clone(), db2.format.as_str(), db2.buffer), (8, vec![44100, 48000], "f32", Some((512, 512))));
        assert_eq!(probe_rate_on(ASIO, Some("XONE:DB2")), Some(48000.0));
        assert_eq!(supported_rates_on(ASIO, Some("XONE:DB2")), vec![44100, 48000]);
        // a chosen rate the driver did not offer: the rate it ran at
        set_preferred_rate(96000);
        assert_eq!(probe_rate_on(ASIO, Some("XONE:DB2")), Some(48000.0));
        // a chosen device that is not installed: the Built-in Soundcard choice, else the first
        set_fallback(Some("XONE:DB2".into()));
        assert_eq!(supported_rates_on(ASIO, Some("Gone")), vec![44100, 48000]);
        set_fallback(None);
        assert!(supported_rates_on(ASIO, Some("Gone")).is_empty());
        assert_eq!(ASIO_LOADS.load(Relaxed), loads, "a listing loaded an ASIO driver");
        set_preferred_rate(rate);
        set_fallback(fb);
        *TEST_REG.lock().unwrap() = None;
        with_caps(|all| all.clear());
    }

    #[test]
    fn nothing_lists_asio_while_an_asio_stream_is_open() {
        let _t = ASIO_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        let reg = fake_asio();
        with_caps(|all| all.clear());
        let before = list_devices(ASIO);
        ASIO_OPEN.store(true, Release);
        let reads = reg.reads.load(Relaxed);
        let loads = ASIO_LOADS.load(Relaxed);
        // the watcher, Audio Setup, the auto set-up and the supervisor's checks while it plays
        assert_eq!(list_devices(ASIO), before);
        assert!(has_device_on(ASIO, "XONE:DB2"));
        assert_eq!(default_name_on(ASIO).as_deref(), Some("ASIO4ALL v2"));
        let _ = probe_rate_on(ASIO, Some("XONE:DB2"));
        let _ = supported_rates_on(ASIO, Some("XONE:DB2"));
        // what the open said shows at once (it is not read from the driver or the registry)
        remember_asio_caps("XONE:DB2", AsioCaps { outputs: 8, inputs: 8, rate: 48000, rates: vec![48000], format: "f32".into(), buffer: None });
        assert_eq!(list_devices(ASIO).iter().find(|d| d.name == "XONE:DB2").map(|d| d.outputs), Some(8));
        assert_eq!(reg.reads.load(Relaxed), reads, "the registry was read while a stream was open");
        assert_eq!(ASIO_LOADS.load(Relaxed), loads, "a driver was loaded while a stream was open");
        ASIO_OPEN.store(false, Release);
        // closed: listed afresh
        let _ = list_devices(ASIO);
        assert!(reg.reads.load(Relaxed) > reads);
        *TEST_REG.lock().unwrap() = None;
        with_caps(|all| all.clear());
    }

    #[test]
    fn what_an_asio_driver_said_at_its_last_good_open_is_kept_and_read_back() {
        let a = AsioCaps { outputs: 8, inputs: 8, rate: 48000, rates: vec![44100, 48000], format: "f32".into(), buffer: Some((512, 512)) };
        let b = AsioCaps { outputs: 2, inputs: 0, rate: 44100, rates: vec![], format: "i32".into(), buffer: None };
        let all = vec![("XONE:DB2".to_string(), a.clone()), ("ASIO4ALL v2".to_string(), b.clone())];
        let text = caps_text(&all);
        assert_eq!(text, "XONE:DB2\t8\t8\t48000\t44100,48000\tf32\t512-512\nASIO4ALL v2\t2\t0\t44100\t\ti32\t-\n");
        assert_eq!(caps_parse(&text), all);
        // a damaged line is left out, the rest reads
        assert_eq!(caps_parse(&format!("junk\nX\t1\t2\n{text}nope\tx\t0\t0\t\tf32\t-\n")), all);
        // through a file, as the data folder keeps it (a temp folder here)
        let dir = std::env::temp_dir().join(format!("hv063-caps-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join(ASIO_CAPS_FILE);
        std::fs::write(&f, &text).unwrap();
        assert_eq!(caps_parse(&std::fs::read_to_string(&f).unwrap()), all);
        let _ = std::fs::remove_dir_all(&dir);
        // in memory: a changed open is kept, the same one again changes nothing
        let _t = ASIO_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        with_caps(|all| all.clear());
        assert_eq!(asio_caps("XONE:DB2"), None);
        remember_asio_caps("XONE:DB2", a.clone());
        assert_eq!(asio_caps("XONE:DB2"), Some(a.clone()));
        let c = AsioCaps { rate: 44100, ..a.clone() };
        remember_asio_caps("XONE:DB2", c.clone());
        assert_eq!(asio_caps("XONE:DB2"), Some(c));
        assert_eq!(with_caps(|all| all.len()), 1);
        with_caps(|all| all.clear());
    }

    #[test]
    fn an_unplugged_chosen_device_is_not_looked_for_among_the_drivers() {
        // HV-034: while the DB2 is off, no ASIO listing (each loaded its driver, which keeps
        // handles), only the cheap USB check
        take_events();
        let world = Arc::new(Mutex::new(World { devices: vec!["Xone:DB2".into()], plugged: Some(false), ..Default::default() }));
        let (_link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world.clone()), rt);
        assert!(sup.open(Some("Xone:DB2".into()), None).is_err());
        let t0 = Instant::now();
        for i in 1..=20 {
            sup.step(t0 + ABSENT_POLL * i);
        }
        assert!(!sup.running());
        assert_eq!(world.lock().unwrap().listed, 0, "listed while unplugged");
        assert_eq!(world.lock().unwrap().tries, 0, "opened while unplugged");
        let st = sup.status.lock().unwrap().clone();
        assert!(st.description.starts_with("Waiting for Xone:DB2: disconnected"), "{st:?}");
        // plugged in: looked for and opened at the next poll
        world.lock().unwrap().plugged = Some(true);
        sup.step(t0 + ABSENT_POLL * 21 + RETRY_MAX);
        assert!(sup.running());
        assert!(world.lock().unwrap().listed >= 1);
    }

    #[test]
    fn the_latency_the_driver_reports_reaches_audio_setup() {
        // HV-060: Status carries the open stream's reported latency, and loses it with the stream
        let world = Arc::new(Mutex::new(World { devices: vec!["Xone:DB2".into()], latency: Some((512, 1056)), ..Default::default() }));
        let (_link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world.clone()), rt);
        let o = sup.open(Some("Xone:DB2".into()), None).unwrap();
        assert_eq!(o.latency, Some((512, 1056)));
        assert_eq!(sup.status.lock().unwrap().latency, Some((512, 1056)));
        sup.close();
        assert_eq!(sup.status.lock().unwrap().latency, None);
        // Audio Setup's row: Processing the buffer, Output the driver's, Overall both
        let cols = crate::ui_settings::latency_columns(512, 48000.0, Some((512, 1056)));
        assert!((cols[0].1 - 10.67).abs() < 0.01 && (cols[1].1 - 22.0).abs() < 0.01 && (cols[2].1 - 32.67).abs() < 0.01, "{cols:?}");
        // without a report (WASAPI) as before: output = processing (picture 3: 10.7 + 10.7 = 21.4)
        let cols = crate::ui_settings::latency_columns(512, 48000.0, None);
        assert_eq!(format!("{:.1} {:.1} {:.1}", cols[0].1, cols[1].1, cols[2].1), "10.7 10.7 21.3");
        assert_eq!(crate::ui_settings::reported_text(512, 1056, 48000.0), "Reported by the driver: input 512 samples (10.7 ms), output 1056 samples (22.0 ms).");
    }

    #[test]
    fn the_driver_control_panel_closes_the_stream_and_it_opens_again_after() {
        // HV-060: Settings closes the stream through the supervisor first (the DB2 rule: nothing
        // asked of the driver while audio plays), and the stream opens again when the panel is gone
        take_events();
        let world = Arc::new(Mutex::new(World { devices: vec!["Xone:DB2".into()], panel_ok: true, ..Default::default() }));
        let (_link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world.clone()), rt);
        sup.open(Some("Xone:DB2".into()), None).unwrap();
        render(&sup, 3);
        let t0 = Instant::now();
        sup.step(t0);
        let said = sup.ask_control_panel(t0).expect("the panel opens");
        assert!(said.contains("Xone:DB2"), "{said}");
        assert!(!sup.running() && sup.panel_open());
        assert_eq!(world.lock().unwrap().panels, 1);
        let st = sup.status.lock().unwrap().clone();
        assert!(!st.connected && st.description == PANEL_STATUS && st.banner.as_deref().is_some_and(|b| b.contains("control panel")), "{st:?}");
        // a second ask, a DB2 reset and the device watcher's turn wait for it
        assert!(sup.ask_control_panel(t0).is_err());
        assert!(sup.ask_reset(t0).is_err());
        // nothing opens while the panel is up, however long
        for ms in [100u64, 500, 2000, 10_000] {
            sup.step(t0 + Duration::from_millis(ms));
            assert!(!sup.running(), "{ms} ms");
        }
        assert_eq!(world.lock().unwrap().tries, 1);
        // closed: the driver is let go and the stream opens again at once
        world.lock().unwrap().panel_up = false;
        let t1 = t0 + Duration::from_millis(10_100);
        sup.step(t1);
        assert!(sup.running() && !sup.panel_open());
        assert_eq!(world.lock().unwrap().panel_closes, 1);
        render(&sup, 3);
        sup.step(t1 + Duration::from_millis(20));
        let st = sup.status.lock().unwrap().clone();
        assert!(st.connected && st.banner.is_none(), "{st:?}");
        let ev = take_events();
        assert!(ev.iter().any(|(k, d)| k == "control_panel" && d.contains("opened") && d.contains("closed first")), "{ev:?}");
        assert!(ev.iter().any(|(k, d)| k == "control_panel" && d.contains("was closed after")), "{ev:?}");
        assert!(ev.iter().any(|(k, _)| k == "device_reopened"), "{ev:?}");
    }

    #[test]
    fn the_control_panel_waits_a_moment_for_its_window_and_ends_when_devices_are_chosen() {
        let world = Arc::new(Mutex::new(World { devices: vec!["Xone:DB2".into(), "Speakers".into()], panel_ok: true, ..Default::default() }));
        let (_link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world.clone()), rt);
        sup.open(Some("Xone:DB2".into()), None).unwrap();
        let t0 = Instant::now();
        sup.ask_control_panel(t0).unwrap();
        // a driver that puts its window up late (or a modal panel that has returned): the
        // driver stays loaded for PANEL_GRACE before the window is looked for
        world.lock().unwrap().panel_up = false;
        sup.step(t0 + PANEL_GRACE / 2);
        assert!(sup.panel_open() && !sup.running());
        sup.step(t0 + PANEL_GRACE);
        assert!(!sup.panel_open() && sup.running());
        // other devices chosen while it is open: the panel's driver goes first
        sup.ask_control_panel(t0 + PANEL_GRACE * 2).unwrap();
        sup.open(Some("Speakers".into()), None).unwrap();
        assert!(!sup.panel_open() && sup.running());
        assert_eq!(world.lock().unwrap().panel_closes, 2);
    }

    #[test]
    fn the_control_panel_is_refused_without_closing_the_stream_when_there_is_none() {
        // WASAPI (or a build without ASIO): said why, the sound plays on
        let world = Arc::new(Mutex::new(World { devices: vec!["Speakers".into()], ..Default::default() }));
        let (_link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world.clone()), rt);
        sup.open(Some("Speakers".into()), None).unwrap();
        assert_eq!(sup.ask_control_panel(Instant::now()), Err("no panel here".into()));
        assert!(sup.running());
        assert_eq!(world.lock().unwrap().panels, 0);
    }

    #[test]
    fn asio_reset_and_resync_requests_end_the_stream() {
        // cpal's ASIO host turns these driver messages into StreamInvalidated errors
        for (msg, code) in [
            ("Stream reset was requested by the ASIO driver", ErrorCode::AsioReset),
            ("Stream resynchronization was requested by the ASIO driver", ErrorCode::AsioResync),
            ("Sample rate changed to 44100 Hz by the ASIO driver", ErrorCode::RateChanged),
            ("Stream lock poisoned", ErrorCode::StreamInvalidated),
        ] {
            let flags = Arc::new(StreamFlags::default());
            let mut h = error_handler(Arc::new(Stats::default()), flags.clone());
            h(cpal::Error::with_message(cpal::ErrorKind::StreamInvalidated, msg));
            assert!(flags.fatal.load(Acquire), "{msg}");
            assert_eq!(ErrorCode::from_u32(flags.code.load(Relaxed)), code, "{msg}");
        }
        // an overload (kAsioOverload) is counted, not fatal
        let flags = Arc::new(StreamFlags::default());
        let stats = Arc::new(Stats::default());
        let mut h = error_handler(stats.clone(), flags.clone());
        h(cpal::Error::new(cpal::ErrorKind::Xrun));
        assert!(!flags.fatal.load(Acquire) && stats.xruns.load(Relaxed) == 1);

        // and the supervisor reopens on them, saying why
        take_events();
        let world = Arc::new(Mutex::new(World { devices: vec!["Xone:DB2".into()], ..Default::default() }));
        let (_link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world.clone()), rt);
        sup.open(Some("Xone:DB2".into()), None).unwrap();
        render(&sup, 3);
        let t0 = Instant::now();
        let fl = sup.streams.as_ref().unwrap().flags.clone();
        let mut h = error_handler(Arc::new(Stats::default()), fl);
        h(cpal::Error::with_message(cpal::ErrorKind::StreamInvalidated, "Stream reset was requested by the ASIO driver"));
        sup.step(t0);
        assert!(!sup.running());
        sup.step(t0 + RETRY_FIRST);
        assert!(sup.running());
        let ev = take_events();
        assert!(ev.iter().any(|(k, d)| k == "device_lost" && d == "Xone:DB2: the ASIO driver asked for a reset"), "{ev:?}");
    }

    /// Steps the supervisor every `TICK` from `t` (the device calls back while a stream runs)
    /// until the sound is back: a stream runs, has called back, and the banner is gone. Returns
    /// when that was, None when it did not happen before `until`.
    fn until_back(sup: &mut Supervisor<Fake>, mut t: Instant, until: Instant) -> Option<Instant> {
        while t < until {
            t += TICK;
            if sup.running() {
                render(sup, 2);
            }
            sup.step(t);
            if sup.running() && sup.status.lock().unwrap().banner.is_none() && sup.lost.is_none() {
                return Some(t);
            }
        }
        None
    }

    #[test]
    fn reasons_are_said_in_words() {
        // as WASAPI said them in the health logs of P2.G2 and P2.G3
        assert!(reason_text(IN_USE).starts_with("in use by another program"), "{}", reason_text(IN_USE));
        let mode = "Failed to get audio client: Cannot change thread mode after it is set. (os error -2147417850)";
        assert_eq!(reason_text(mode), "Windows refused to open it (COM thread mode)");
        assert!(reason_text("The requested device is temporarily busy. [device busy]").starts_with("in use by another program"));
        assert_eq!(reason_text("no WASAPI sound output found"), "not connected");
        assert_eq!(reason_text("Failed to build stream: something odd (os error 5)"), "Failed to build stream: something odd");
        assert_eq!(reason_text("busy"), "busy");
    }

    #[test]
    fn a_first_open_that_fails_is_tried_again_until_it_works() {
        take_events();
        // the chosen card does not open four times (its driver is starting); the default output
        // is there but is not swapped in for a chosen card that is there
        let world = Arc::new(Mutex::new(World { devices: vec!["Speakers".into(), "Xone:DB2".into()], fail: 4, ..Default::default() }));
        let mut ui = Engine::new(48000.0);
        let (mut link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world.clone()), rt);
        let t0 = Instant::now();
        assert!(sup.open(Some("Xone:DB2".into()), None).is_err());
        assert!(!sup.running() && sup.retrying(), "a failed first open must be tried again");
        let st = sup.status.lock().unwrap().clone();
        assert!(!st.connected && st.description == "Waiting for Xone:DB2: busy", "{st:?}");
        assert_eq!(st.banner.as_deref(), Some("Waiting for Xone:DB2: busy"));
        assert_eq!(st.device, "Xone:DB2");
        // the decks are loaded and started while it waits: taken in, played once it is there
        ui.decks[0].load(clicks(60.0, 124.0), Some(0));
        ui.decks[0].playing = true;
        link.push(&mut ui);
        let back = until_back(&mut sup, t0, t0 + Duration::from_secs(30)).expect("never opened") - t0;
        // tries at 0, 0.2, 0.6 and 1.4 s fail; the wait is then held at 1.5 s while the card is
        // there: open at 2.9 s
        assert!(back >= Duration::from_millis(2900) && back <= Duration::from_millis(2900) + TICK * 2, "back after {back:?}");
        assert_eq!(world.lock().unwrap().opened, ["Xone:DB2"], "only the chosen card was opened");
        assert_eq!(world.lock().unwrap().tries, 5);
        let st = sup.status.lock().unwrap().clone();
        assert!(st.connected && st.device == "Xone:DB2" && st.message.as_deref() == Some("Sound is back on \"Xone:DB2\"."), "{st:?}");
        assert!(eng(&sup, |e| e.decks[0].playing && e.decks[0].pos > 0.0));
        let ev = take_events();
        // (the first open is try 1; tries 2 and 3 are logged, then every 20th or a new reason)
        assert_eq!(kinds(&ev), ["open_failed", "reopen_failed", "reopen_failed", "device_opened", "device_reopened"], "{ev:?}");
        assert_eq!(ev[0].1, "Xone:DB2: busy (busy)");
        assert_eq!(ev[1].1, "try 2: Xone:DB2: busy (busy)");
        assert!(ev[4].1.contains("after 4 failed tries"), "{ev:?}");
    }

    #[test]
    fn a_device_another_program_holds_is_waited_for_and_back_within_the_cap_once_it_lets_go() {
        take_events();
        // Harvesta starts while Traktor holds the default output in WASAPI exclusive mode (P2.G2)
        let hdmi = "Digital Audio (HDMI) (2- High Definition Audio Device)";
        let world = Arc::new(Mutex::new(World { devices: vec![hdmi.into(), "Speakers".into()], busy: Some(hdmi.into()), ..Default::default() }));
        let (_link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world.clone()), rt);
        let t0 = Instant::now();
        assert!(sup.open(None, None).is_err());
        let want = format!("Waiting for {hdmi}: in use by another program (one that takes it for itself, like Traktor in WASAPI exclusive mode)");
        let st = sup.status.lock().unwrap().clone();
        assert!(!st.connected && st.description == want && st.banner.as_deref() == Some(want.as_str()), "{st:?}");
        // Traktor holds it for 90 minutes: tried every 1.5 s at most, the status stays as it is,
        // the log gets the first tries and every 20th
        let version = st.version;
        let held = Duration::from_secs(90 * 60);
        let mut t = t0;
        let mut last_try = (t0, 1);
        let mut gaps = Vec::new();
        while t < t0 + held {
            t += TICK;
            sup.step(t);
            let n = world.lock().unwrap().tries;
            if n != last_try.1 {
                gaps.push(t - last_try.0);
                last_try = (t, n);
            }
        }
        assert!(!sup.running() && sup.retrying(), "given up");
        assert!(gaps.iter().all(|&g| g >= RETRY_FIRST && g <= RETRY_PRESENT_MAX + TICK), "{gaps:?}");
        assert!(gaps[3..].iter().all(|&g| g >= RETRY_PRESENT_MAX), "{gaps:?}");
        let tries = world.lock().unwrap().tries;
        assert!(tries >= 3590 && tries <= 3605, "{tries} tries in 90 min");
        assert_eq!(sup.status.lock().unwrap().version, version, "the status was rewritten while nothing changed");
        let ev = take_events();
        assert_eq!(ev.iter().filter(|(k, _)| k == "open_failed").count(), 1);
        let logged = ev.iter().filter(|(k, _)| k == "reopen_failed").count();
        assert!(logged == 2 + tries as usize / 20, "{logged} of {tries} tries logged");
        assert!(ev.iter().all(|(_, d)| !d.contains("thread mode")), "{ev:?}");
        // Traktor quits just after a try: the sound is back within the cap
        let let_go = last_try.0 + TICK;
        world.lock().unwrap().busy = None;
        let back = until_back(&mut sup, last_try.0, let_go + Duration::from_secs(10)).expect("never came back");
        let reopen = back - let_go;
        assert!(reopen <= RETRY_PRESENT_MAX + TICK, "back {reopen:?} after the device was free");
        eprintln!("reopen after release (simulated clock): {reopen:?}");
        assert_eq!(world.lock().unwrap().opened, [hdmi], "nothing else was opened meanwhile");
        let ev = take_events();
        let done = ev.iter().find(|(k, _)| k == "device_reopened").expect("no device_reopened");
        assert!(done.1.contains("s without sound") && done.1.contains("the open took"), "{ev:?}");
    }

    #[test]
    fn nothing_busy_loops_while_no_device_opens() {
        // no device at all for ten minutes, stepped every millisecond: tries at most every 3 s
        take_events();
        let world = Arc::new(Mutex::new(World::default()));
        let (_link, rt) = rt::pair(Engine::new(48000.0));
        let mut sup = Supervisor::new(Fake(world.clone()), rt);
        assert!(sup.open(Some("Xone:DB2".into()), None).is_err());
        let st = sup.status.lock().unwrap().clone();
        assert_eq!(st.description, "Waiting for Xone:DB2: not connected");
        let t0 = Instant::now();
        let mut t = t0;
        while t < t0 + Duration::from_secs(600) {
            t += Duration::from_millis(1);
            sup.step(t);
        }
        let tries = world.lock().unwrap().tries;
        // 1 + 4 while the wait grows (0.2 .. 1.6 s), then one each 3 s
        assert!(tries <= 6 + 600 / 3, "{tries} tries");
        assert_eq!(sup.status.lock().unwrap().version, st.version);
        let ev = take_events();
        assert!(ev.len() <= 1 + 2 + tries as usize / 20, "{} events: {ev:?}", ev.len());
        // it is plugged in: at the next try, within RETRY_MAX
        world.lock().unwrap().devices.push("Xone:DB2".into());
        let back = until_back(&mut sup, t, t + Duration::from_secs(10)).expect("not picked up") - t;
        assert!(back <= RETRY_MAX + TICK * 2, "{back:?}");
    }

    #[test]
    fn the_supervisor_thread_gets_the_sound_back_soon_after_the_device_is_free() {
        // the real loop on its own thread and the wall clock: the device is held at launch and
        // let go just after a try, the worst moment
        let hdmi = "Digital Audio (HDMI)";
        let world = Arc::new(Mutex::new(World { devices: vec![hdmi.into()], busy: Some(hdmi.into()), autoplay: true, ..Default::default() }));
        let (_link, rt) = rt::pair(Engine::new(48000.0));
        let sys = AudioSystem::start_with(Fake(world.clone()), rt);
        let e = sys.open(None, None).err().expect("opened a busy device");
        assert!(e.contains("-2004287478"), "{e}");
        assert!(sys.status.lock().unwrap().description.starts_with("Waiting for Digital Audio (HDMI): in use"));
        // the fifth try comes 2.9 s after the first (0.2, 0.6, 1.4, 2.9 s)
        let until = Instant::now() + Duration::from_secs(10);
        while world.lock().unwrap().tries < 5 {
            assert!(Instant::now() < until, "not tried again");
            std::thread::sleep(Duration::from_millis(1));
        }
        let freed = Instant::now();
        world.lock().unwrap().busy = None;
        let until = freed + Duration::from_secs(10);
        loop {
            let st = sys.status.lock().unwrap().clone();
            if st.connected && st.banner.is_none() {
                break;
            }
            assert!(Instant::now() < until, "never came back: {st:?}");
            std::thread::sleep(Duration::from_millis(1));
        }
        let took = freed.elapsed();
        eprintln!("reopen after release (supervisor thread, wall clock): {took:?}");
        assert!(took <= RETRY_PRESENT_MAX + Duration::from_millis(300), "back {took:?} after the device was free");
        assert_eq!(world.lock().unwrap().tries, 6);
        drop(sys);
    }

    #[cfg(windows)]
    mod windows_com {
        use super::super::*;
        use std::ffi::c_void;

        #[link(name = "ole32")]
        unsafe extern "system" {
            fn CoInitializeEx(reserved: *mut c_void, coinit: u32) -> i32;
            fn CoGetApartmentType(kind: *mut i32, qualifier: *mut i32) -> i32;
        }
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn TrySubmitThreadpoolCallback(cb: unsafe extern "system" fn(*mut c_void, *mut c_void), ctx: *mut c_void, env: *mut c_void) -> i32;
        }
        const APTTYPE_STA: i32 = 0;
        /// The process's first STA.
        const APTTYPE_MAINSTA: i32 = 3;
        const COINIT_MULTITHREADED: u32 = 0;

        fn apartment() -> i32 {
            let (mut k, mut q) = (-1, 0);
            // SAFETY: reads the calling thread's COM state into the two integers.
            unsafe { CoGetApartmentType(&mut k, &mut q) };
            k
        }

        #[test]
        fn the_driver_threads_are_single_threaded_apartments_that_cpal_leaves_alone() {
            std::thread::spawn(|| {
                let com = com::enter_sta();
                assert_eq!(com.hr, com::S_OK, "{}", com.describe());
                // cpal lists and reads the devices here (its own CoInitializeEx is then a no-op)
                let _ = list_devices("WASAPI");
                let _ = default_output(&host_named("WASAPI")).map(|d| d.default_output_config().is_ok());
                assert!([APTTYPE_STA, APTTYPE_MAINSTA].contains(&apartment()), "apartment type {}", apartment());
                assert_eq!(com::enter_sta().hr, com::S_FALSE);
            })
            .join()
            .unwrap();
            // a thread something else made an MTA first is told apart
            std::thread::spawn(|| {
                // SAFETY: COM initialisation of this thread.
                unsafe { CoInitializeEx(std::ptr::null_mut(), COINIT_MULTITHREADED) };
                let com = com::enter_sta();
                assert_eq!(com.hr, com::RPC_E_CHANGED_MODE);
                assert!(com.describe().contains("MTA"));
            })
            .join()
            .unwrap();
        }

        unsafe extern "system" fn make_sta(_instance: *mut c_void, ctx: *mut c_void) {
            // what cpal's device-notification callback does to the thread it is called on
            // SAFETY: COM initialisation of this pool thread; ctx is the test's Barrier.
            unsafe {
                CoInitializeEx(std::ptr::null_mut(), 0x2);
                (*(ctx as *const std::sync::Barrier)).wait();
            }
        }

        /// P2.G3: thread-pool threads left as STAs (by cpal's notification callback) make
        /// cpal's default-output handle fail with RPC_E_CHANGED_MODE; the device itself opens.
        /// No stream is started: only an IAudioClient is activated and its format read.
        #[test]
        fn the_default_output_opens_although_pool_threads_were_made_stas() {
            let host = host_named("WASAPI");
            if host.id().name() != "WASAPI" || host.default_output_device().is_none() {
                return;
            }
            let _com = com::enter_sta();
            // the default handle is used first, as it was before the device went: the pool
            // threads that serve its activations exist and are idle
            for _ in 0..5 {
                let _ = host.default_output_device().unwrap().default_output_config();
            }
            const N: usize = 64;
            let bar: &'static std::sync::Barrier = Box::leak(Box::new(std::sync::Barrier::new(N + 1)));
            for _ in 0..N {
                // SAFETY: the callback only initialises COM and waits on the leaked barrier.
                assert_ne!(unsafe { TrySubmitThreadpoolCallback(make_sta, bar as *const _ as *mut c_void, std::ptr::null_mut()) }, 0);
            }
            bar.wait();
            // (until the pool threads are idle again, ready for the next work item)
            std::thread::sleep(Duration::from_millis(100));
            // cpal's own handle goes through ActivateAudioInterfaceAsync on those threads
            // ... and fails as in the health log of P2.G3: "Failed to get audio client: Cannot
            // change thread mode after it is set. (os error -2147417850)"
            let handle = (0..5).map(|_| host.default_output_device().unwrap().default_output_config().map_err(|e| e.to_string())).find(|r| r.is_err());
            if let Some(Err(e)) = &handle {
                assert!(e.contains("-2147417850"), "{e}");
            }
            // the device it stands for is activated on this thread and opens every time
            for _ in 0..5 {
                let d = default_output(&host).expect("no default output");
                assert!(d.default_output_config().is_ok(), "the default output did not open");
            }
            assert!(handle.is_some(), "the STA pool threads no longer break cpal's default-output handle: the test does not show P2.G3 any more");
        }
    }

    /// The device watcher's source in the tests: named devices, counted reads, a stream that can
    /// be open, Windows' notification by hand.
    #[derive(Default)]
    struct FakeWatch {
        devices: Vec<(String, Vec<DevInfo>)>,
        open: bool,
        change: bool,
        names_read: u32,
        probes: u32,
        asio_reads: u32,
    }

    impl FakeWatch {
        fn new() -> FakeWatch {
            let mut w = FakeWatch::default();
            w.devices.push(("WASAPI".into(), vec![dev("WASAPI", "Speakers", 2), dev("WASAPI", "Headphones", 2)]));
            w.devices.push((ASIO.into(), vec![dev(ASIO, "XONE:DB2", 8)]));
            w
        }
        fn plug(&mut self, host: &str, d: DevInfo) {
            self.devices.iter_mut().find(|(h, _)| h == host).unwrap().1.push(d);
        }
    }

    fn dev(host: &str, name: &str, outputs: u16) -> DevInfo {
        DevInfo { host: host.into(), name: name.into(), outputs, rates: vec![44100, 48000], format: "f32".into(), buffer: None }
    }

    impl WatchSource for FakeWatch {
        fn names(&mut self, host: &str) -> Vec<String> {
            self.names_read += 1;
            self.devices.iter().find(|(h, _)| h == host).map(|(_, l)| l.iter().map(|d| d.name.clone()).collect()).unwrap_or_default()
        }
        fn probe(&mut self, host: &str) -> Vec<DevInfo> {
            if host == ASIO {
                self.asio_reads += 1;
            } else {
                self.probes += 1;
            }
            self.devices.iter().find(|(h, _)| h == host).map(|(_, l)| l.clone()).unwrap_or_default()
        }
        fn stream_open(&self) -> bool {
            self.open
        }
        fn changed(&mut self) -> bool {
            std::mem::take(&mut self.change)
        }
    }

    fn watch_events() -> Vec<String> {
        crate::health::take_events().into_iter().filter(|(k, _)| k == "device_watch").map(|(_, d)| d).collect()
    }

    /// Steps the watcher every 100 ms for `secs`; returns how many steps said the list changed.
    fn run_watch(core: &mut WatchCore, src: &mut FakeWatch, t: &mut Instant, secs: f64) -> usize {
        let mut n = 0;
        for _ in 0..(secs * 10.0).round() as usize {
            *t += Duration::from_millis(100);
            n += core.step(src, *t) as usize;
        }
        n
    }

    /// HV-221: the watcher sleeps until something is due (the registry look every 2 s, the settle
    /// after a notification, the stream check) instead of waking every 100 ms; HV-217: a
    /// notification or a new ASIO driver is an arrival, once.
    #[test]
    fn the_watcher_sleeps_until_something_is_due_and_reports_arrivals_once() {
        let _ = watch_events();
        let mut src = FakeWatch::new();
        let mut core = WatchCore::new(vec!["WASAPI".into(), ASIO.into()], false);
        let mut t = Instant::now();
        assert_eq!(core.wait(t), Duration::ZERO, "the first listing is due at once");
        assert!(core.step(&mut src, t));
        assert!(!core.take_arrival(), "the start is not an arrival");
        // quiet: the next look is the registry's, 2 s on, not 100 ms
        assert_eq!(core.wait(t), WATCH_EVERY);
        t += Duration::from_millis(500);
        assert_eq!(core.wait(t), WATCH_EVERY - Duration::from_millis(500));
        // a minute of waits as the thread does them: about 31 wakeups, not 600
        let mut wakes = 0;
        let end = t + Duration::from_secs(60);
        while t < end {
            t += core.wait(t).max(Duration::from_millis(20));
            core.step(&mut src, t);
            wakes += 1;
        }
        assert!(wakes <= 35, "{wakes} wakeups in a minute");
        assert!(!core.take_arrival());
        // Windows reports a change: the settle is waited for, the arrival told once
        src.change = true;
        core.step(&mut src, t);
        assert_eq!(core.wait(t), WATCH_SETTLE);
        assert!(core.take_arrival());
        assert!(!core.take_arrival(), "told twice");
        t += WATCH_SETTLE;
        assert!(core.step(&mut src, t));
        assert!(!core.take_arrival());
        // an ASIO driver that appears in the registry is an arrival too
        src.plug(ASIO, dev(ASIO, "Move", 2));
        t += WATCH_EVERY;
        assert!(core.step(&mut src, t));
        assert!(core.take_arrival());
        // a stream open with a listing owed: looked at often enough to hear it close
        src.open = true;
        src.change = true;
        core.step(&mut src, t);
        t += WATCH_SETTLE;
        core.step(&mut src, t);
        assert!(core.owed);
        assert_eq!(core.wait(t), Duration::from_millis(250));
        let _ = watch_events();
    }

    #[test]
    fn the_watcher_lists_at_the_start_and_then_only_when_windows_reports_a_change() {
        let _ = watch_events();
        let mut src = FakeWatch::new();
        let mut core = WatchCore::new(vec!["WASAPI".into(), ASIO.into()], false);
        let mut t = Instant::now();
        assert!(core.step(&mut src, t));
        assert_eq!(core.all().iter().map(|d| d.name.as_str()).collect::<Vec<_>>(), ["Speakers", "Headphones", "XONE:DB2"]);
        assert_eq!(src.probes, 1);
        let ev = watch_events();
        assert_eq!(ev.len(), 1, "{ev:?}");
        assert!(ev[0].starts_with("start: WASAPI 2, ASIO 1; formats read"), "{ev:?}");
        // a minute with nothing changing: no WASAPI listing at all (ASIO's registry as before,
        // nothing logged while it says the same)
        run_watch(&mut core, &mut src, &mut t, 60.0);
        assert_eq!((src.probes, src.names_read), (1, 0));
        assert!((25..=31).contains(&src.asio_reads), "{}", src.asio_reads);
        assert!(watch_events().is_empty());
        // a card plugged in: Windows' burst of notifications gives one listing
        src.plug("WASAPI", dev("WASAPI", "USB Audio", 4));
        src.change = true;
        t += Duration::from_millis(100);
        assert!(!core.step(&mut src, t), "listed before the burst settled");
        src.change = true;
        assert_eq!(run_watch(&mut core, &mut src, &mut t, 1.0), 1);
        assert_eq!(src.probes, 2);
        assert_eq!(core.all().iter().find(|d| d.name == "USB Audio").map(|d| d.outputs), Some(4));
        let ev = watch_events();
        assert_eq!(ev.len(), 1, "{ev:?}");
        assert!(ev[0].starts_with("Windows reported a device change: WASAPI 3, ASIO 1; formats read"), "{ev:?}");
        run_watch(&mut core, &mut src, &mut t, 10.0);
        assert_eq!(src.probes, 2);
    }

    #[test]
    fn the_watcher_probes_no_device_while_a_stream_is_open() {
        let _ = watch_events();
        let mut src = FakeWatch::new();
        let mut core = WatchCore::new(vec!["WASAPI".into(), ASIO.into()], false);
        let mut t = Instant::now();
        core.step(&mut src, t);
        let (probes, asio) = (src.probes, src.asio_reads);
        let _ = watch_events();
        // a 60 s play: nothing at all is read
        src.open = true;
        assert_eq!(run_watch(&mut core, &mut src, &mut t, 60.0), 0);
        assert_eq!((src.probes, src.asio_reads, src.names_read), (probes, asio, 0));
        assert!(watch_events().is_empty());
        // a device change during the play is only noted: nothing is read, not even names
        let before = core.all();
        src.plug("WASAPI", dev("WASAPI", "USB Audio", 4));
        src.devices[0].1.retain(|d| d.name != "Headphones");
        src.change = true;
        assert_eq!(run_watch(&mut core, &mut src, &mut t, 1.0), 1);
        assert_eq!((src.probes, src.asio_reads, src.names_read), (probes, asio, 0), "a device was read while a stream was open");
        assert_eq!(core.all(), before);
        let ev = watch_events();
        assert_eq!(ev.len(), 1, "{ev:?}");
        assert!(ev[0].contains("noted; the devices are listed when the stream closes"), "{ev:?}");
        // still playing: nothing more
        run_watch(&mut core, &mut src, &mut t, 10.0);
        assert_eq!((src.probes, src.names_read), (probes, 0));
        // the stream closes: the formats are read then, once
        src.open = false;
        assert_eq!(run_watch(&mut core, &mut src, &mut t, 0.1), 1);
        assert_eq!(src.probes, probes + 1);
        assert_eq!(core.all()[1], dev("WASAPI", "USB Audio", 4));
        let ev = watch_events();
        assert_eq!(ev.len(), 1, "{ev:?}");
        assert!(ev[0].starts_with("the stream closed"), "{ev:?}");
        run_watch(&mut core, &mut src, &mut t, 10.0);
        assert_eq!(src.probes, probes + 1);
    }

    #[test]
    fn without_windows_notifications_the_watcher_looks_on_a_timer_only_while_nothing_plays() {
        let _ = watch_events();
        let mut src = FakeWatch::new();
        let mut core = WatchCore::new(vec!["WASAPI".into(), ASIO.into()], true);
        let mut t = Instant::now();
        core.step(&mut src, t);
        run_watch(&mut core, &mut src, &mut t, 10.0);
        assert!((5..=6).contains(&src.probes), "{}", src.probes);
        // the same list: nothing logged or sent
        assert_eq!(watch_events().len(), 1);
        let probes = src.probes;
        src.open = true;
        src.plug("WASAPI", dev("WASAPI", "USB Audio", 4));
        assert_eq!(run_watch(&mut core, &mut src, &mut t, 60.0), 0);
        assert_eq!((src.probes, src.names_read), (probes, 0));
        src.open = false;
        assert_eq!(run_watch(&mut core, &mut src, &mut t, 2.1), 1);
        assert!(core.all().iter().any(|d| d.name == "USB Audio"));
        assert!(watch_events()[0].starts_with("looked again"));
    }
}
