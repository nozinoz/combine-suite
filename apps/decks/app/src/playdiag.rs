//! HV-192 diagnostic: why a deck's playing state changed, and whether the stems were heard. The
//! audio thread only bumps small counters (no allocation, no event, nothing per block that is not a
//! change); the user interface thread reads them from the published status and writes the health
//! events, once per change, with a cap so a toggling flag cannot grow the log.

use crate::engine::{Deck, Level, NDECKS};
use crate::loopdeck::LANES;
use crate::rt::{DeckVals, EngVals, LrVals};
use std::time::{Duration, Instant};

/// Why the audio thread cleared a deck's playing flag (or refused a start).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Why {
    #[default]
    None,
    End,
    Covered,
    MuteCd,
    DeferStop,
}

impl Why {
    pub fn words(self) -> &'static str {
        match self {
            Why::None => "unknown",
            Why::End => "the engine: the end of the track was reached (stop at end)",
            Why::Covered => "the engine: a Large Loop Deck covers the deck",
            Why::MuteCd => "the engine: the external decks are muted",
            Why::DeferStop => "the engine: a stop that waited for the first sound block of a start",
        }
    }
}

/// What the stems did on a deck, as the audio thread last decided it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Pack {
    /// No stems on the deck.
    #[default]
    None,
    /// The stems are what the deck plays.
    Playing,
    /// A stem pack is there but the deck plays the plain song: stems switched off.
    FellBackOff,
    /// ... the stems' length or rate differs from the song's.
    FellBackNoFit,
    /// ... the output rate differs from the stems'.
    FellBackRate,
}

impl Pack {
    pub fn words(self) -> &'static str {
        match self {
            Pack::None => "no stems on the deck",
            Pack::Playing => "the stems are playing",
            Pack::FellBackOff => "the deck plays the plain song: stems are switched off",
            Pack::FellBackNoFit => "the deck plays the plain song: the stems do not fit the song (length or rate)",
            Pack::FellBackRate => "the deck plays the plain song: the stems' rate differs from the output's",
        }
    }
}

/// The audio thread's side: plain numbers, copied into the status.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct DeckDiag {
    pub why: Why,
    pub stop_seq: u32,
    pub refuse_seq: u32,
    pub pack: Pack,
    pub pack_seq: u32,
}

impl DeckDiag {
    pub fn stop(&mut self, why: Why) {
        self.why = why;
        self.stop_seq = self.stop_seq.wrapping_add(1);
    }
    pub fn refuse(&mut self) {
        self.refuse_seq = self.refuse_seq.wrapping_add(1);
    }
    /// Only a change counts.
    pub fn set_pack(&mut self, p: Pack) {
        if self.pack != p {
            self.pack = p;
            self.pack_seq = self.pack_seq.wrapping_add(1);
        }
    }
}

thread_local! {
    static SOURCE: std::cell::Cell<&'static str> = const { std::cell::Cell::new("") };
}

/// Runs `f` with the input source of a press (the keyboard, a controller, a click on the screen)
/// known to `Deck::toggle_play`, which notes it for the health log. User interface thread only.
pub fn from<T>(source: &'static str, f: impl FnOnce() -> T) -> T {
    let old = SOURCE.with(|s| s.replace(source));
    let r = f();
    SOURCE.with(|s| s.set(old));
    r
}

/// The source of the press being handled now ("" outside `from`).
pub fn source() -> &'static str {
    SOURCE.with(|s| s.get())
}

/// At most this many events in `WINDOW`; the rest are counted and said once.
const MAX_EVENTS: u32 = 30;
const WINDOW: Duration = Duration::from_secs(60);
/// The screen's idea of playing and the audio thread's differ for this long: said once.
const DISAGREE: Duration = Duration::from_millis(250);

/// The user interface's side.
pub struct Watch {
    seen: [DeckDiag; NDECKS],
    playing: [bool; NDECKS],
    started: bool,
    since: [Option<Instant>; NDECKS],
    said: [bool; NDECKS],
    window: Option<Instant>,
    used: u32,
    suppressed: u32,
    /// The Loop Decks' output, said when it changes (a loop starts or stops, the level moves 6 dB) and every minute.
    loops_prev: [Level; NDECKS],
    loops_at: Option<Instant>,
    loops_last: [Option<(usize, i32)>; NDECKS],
    loops_said: [Option<Instant>; NDECKS],
    /// The tempo master and the Master Clock's tempo as last seen, and what the decks were doing then.
    master_prev: Option<(Option<usize>, f64)>,
    master_play: [bool; NDECKS],
    master_sync: [bool; NDECKS],
    clock_said: Option<(Instant, f64)>,
    /// Each Loop Deck's key lock switch as last seen (None: not seen yet), and the automatic switches counted so far.
    kl_prev: [Option<bool>; NDECKS],
    kl_auto_seen: u32,
    /// The effects' state as last said, and when (HV-230 fx_state: said on change, at the start, and once a minute while anything is on).
    fx_said: Option<(String, Instant)>,
}

fn name(i: usize) -> char {
    (b'A' + i as u8) as char
}

impl Watch {
    pub fn new() -> Watch {
        Watch { seen: [DeckDiag::default(); NDECKS], playing: [false; NDECKS], started: false, since: [None; NDECKS], said: [false; NDECKS], window: None, used: 0, suppressed: 0, loops_prev: [Level::default(); NDECKS], loops_at: None, loops_last: [None; NDECKS], loops_said: [None; NDECKS], master_prev: None, kl_prev: [None; NDECKS], kl_auto_seen: 0, master_play: [false; NDECKS], master_sync: [false; NDECKS], clock_said: None, fx_said: None }
    }

    /// HV-230 stage 2: each Loop Deck's key lock switch, said at the start and on every change: on or off, by hand or automatically (the count
    /// limit or the measured guard), how many of its loops are stretched and the count limit.
    pub fn keylock(&mut self, eng: &EngVals, decks: &[DeckVals; NDECKS], ld: &[Option<[LrVals; LANES]>; NDECKS], now: Instant) {
        let auto_now = eng.loops_kl_auto != self.kl_auto_seen;
        for i in 0..NDECKS {
            if ld[i].is_none() {
                self.kl_prev[i] = None;
                continue;
            }
            let on = decks[i].loop_keylock;
            if self.kl_prev[i] != Some(on) {
                let first = self.kl_prev[i].is_none();
                let (n, p) = Self::stretched_loops(eng, decks, ld);
                let how = if first {
                    "at the start".to_string()
                } else if auto_now && !on && eng.loops_kl_auto_decks >> i & 1 == 1 {
                    format!("automatically ({})", if eng.loops_kl_auto_why == 2 { "the measured guard" } else { "the count limit" })
                } else {
                    "by hand".to_string()
                };
                self.say(now, "loop_keylock", format!("Loop Deck {}: key lock {} ({how}); {n} of {p} loops playing stretched; limit {} loops", name(i), if on { "on" } else { "off" }, eng.loop_kl_limit));
                self.kl_prev[i] = Some(on);
            }
        }
        self.kl_auto_seen = eng.loops_kl_auto;
    }

    /// What is on in the effects, as one line: each effect unit that is on (its mode and effects) with the decks that send to it, and each
    /// deck whose Mixer FX is on. The Loop Decks' channels are decks like the others, so their sends are the deck flags.
    pub fn fx_text(e: &crate::engine::Engine) -> (String, bool) {
        let mut parts: Vec<String> = Vec::new();
        for u in 0..e.fx.count() {
            let unit = &e.fx.units[u];
            if !unit.on {
                continue;
            }
            let kinds: Vec<&str> = match unit.mode {
                crate::fx::FxMode::Single => vec![unit.kinds[0].name()],
                _ => (0..3).filter(|&s| unit.slot_on[s]).map(|s| unit.kinds[s].name()).collect(),
            };
            let decks: String = (0..NDECKS).filter(|&d| e.decks[d].fx[u]).map(name).collect();
            parts.push(format!("unit {} on ({}: {}) sent from decks {}", u + 1, unit.mode.name(), if kinds.is_empty() { "no effect on".to_string() } else { kinds.join("+") }, if decks.is_empty() { "none".to_string() } else { decks }));
        }
        let mfx: Vec<String> = (0..NDECKS).filter(|&d| e.decks[d].mfx_on).map(|d| format!("{}={:?}", name(d), e.fx.mixer_kind(e.decks[d].mfx_sel))).collect();
        if !mfx.is_empty() {
            parts.push(format!("mixer FX on: {}", mfx.join(" ")));
        }
        // engine.rs's idle test (2569): a stopped deck whose channel has gone silent is skipped, unless an effect unit is assigned to it
        // (whatever its On state) or a Mixer FX other than the Filter is on. Only a unit that is ON runs its chain on the silence (fx.rs
        // process returns the input at once when it is off), so those decks are named as running effects; the others only keep the strip awake.
        let stopped = |d: usize| {
            let k = &e.decks[d];
            !k.live && !k.loopdeck && !k.playing && k.sounds()
        };
        let units = |d: usize| (0..e.fx.count()).filter(move |&u| e.decks[d].fx[u] && e.fx.units[u].routing != crate::fx::FxRouting::Send);
        let running: Vec<String> = (0..NDECKS).filter(|&d| stopped(d) && (units(d).any(|u| e.fx.units[u].on) || (e.decks[d].mfx_on && e.decks[d].mfx_sel != 0))).map(|d| name(d).to_string()).collect();
        let awake: Vec<String> = (0..NDECKS).filter(|&d| stopped(d) && !running.contains(&name(d).to_string()) && units(d).next().is_some()).map(|d| name(d).to_string()).collect();
        if !running.is_empty() {
            parts.push(format!("stopped decks still running effects: {}", running.join(" ")));
        }
        if !awake.is_empty() {
            parts.push(format!("stopped decks kept awake by an effect unit that is off: {}", awake.join(" ")));
        }
        let any = !parts.is_empty();
        (if any { parts.join("; ") } else { "no effect on".to_string() }, any)
    }

    /// HV-230 fx_state: the effects' state is said when it changes (a unit or a Mixer FX switched, an effect or a send changed), once at the
    /// start, and once a minute while anything is on (so a log shows what was on when a section of the callback ran long); idle, nothing is written.
    pub fn fx_state(&mut self, e: &crate::engine::Engine, now: Instant) {
        let (text, any) = Self::fx_text(e);
        let say_it = match &self.fx_said {
            None => true,
            Some((t, at)) => *t != text || (any && now.duration_since(*at) >= Duration::from_secs(60)),
        };
        if say_it {
            self.fx_said = Some((text.clone(), now));
            self.say(now, "fx_state", text);
        }
    }

    /// How many of the Loop Decks' loops play at a tempo other than the one they were recorded at: each of them
    /// then runs its own key lock stretcher (looprec.rs prepare_block), the steady cost HV-192 found.
    /// Only a deck whose key lock switch is ON stretches: with it off the loops follow the tempo by plain speed change (not counted).
    pub fn stretched_loops(eng: &EngVals, decks: &[DeckVals; NDECKS], ld: &[Option<[LrVals; LANES]>; NDECKS]) -> (usize, usize) {
        let (mut stretched, mut playing) = (0, 0);
        for (i, lanes) in ld.iter().enumerate() {
            let Some(lanes) = lanes else { continue };
            for lane in lanes.iter() {
                if lane.playing && lane.len > 0 && lane.state == crate::looprec::State::Ready {
                    playing += 1;
                    let loop_bpm = lane.beats.max(1.0) * 60.0 * eng.out_sr as f64 / lane.len as f64;
                    if decks[i].loop_keylock && (eng.clock_bpm / loop_bpm - 1.0).abs() > 0.0005 {
                        stretched += 1;
                    }
                }
            }
        }
        (stretched, playing)
    }

    /// Every change of the tempo master (a deck, or the Master Clock) is said once, with the old and the new tempo, why it
    /// changed (read from what the decks did since the last look) and how many loops are stretched at the new tempo;
    /// a change of the Master Clock's tempo of half a BPM or more is said too (at most once a second).
    pub fn master(&mut self, eng: &EngVals, decks: &[DeckVals; NDECKS], ld: &[Option<[LrVals; LANES]>; NDECKS], now: Instant) {
        let cur = (eng.master_deck, eng.clock_bpm);
        let play: [bool; NDECKS] = std::array::from_fn(|i| decks[i].playing);
        let sync: [bool; NDECKS] = std::array::from_fn(|i| decks[i].sync);
        let Some((old_m, old_bpm)) = self.master_prev else {
            self.master_prev = Some(cur);
            self.master_play = play;
            self.master_sync = sync;
            self.clock_said = Some((now, eng.clock_bpm));
            return;
        };
        let started = |i: usize| play[i] && !self.master_play[i];
        let who = |m: Option<usize>| m.map_or("the Master Clock".to_string(), |d| format!("deck {}", name(d)));
        if old_m != eng.master_deck {
            let new_m = eng.master_deck;
            let why = match (old_m, new_m) {
                (None, Some(d)) if started(d) => format!("deck {} started playing (automatic tempo master)", name(d)),
                (None, Some(d)) if !eng.auto_master => format!("deck {} was made master (MASTER button)", name(d)),
                (None, Some(d)) => format!("deck {} became master", name(d)),
                (Some(a), None) if sync[a] && !self.master_sync[a] => format!("SYNC pressed on the master deck {}: the Master Clock takes over at its tempo", name(a)),
                (Some(_), None) if !eng.auto_master => "the Master Clock was made master (MASTER button)".to_string(),
                (Some(a), None) if !play[a] => format!("deck {} stopped or ended: the Master Clock took over", name(a)),
                (Some(_), None) => "the Master Clock took over".to_string(),
                (Some(_), Some(b)) if !eng.auto_master => format!("deck {} was made master (MASTER button)", name(b)),
                (Some(a), Some(b)) if !play[a] => format!("deck {} stopped or ended: deck {} took over", name(a), name(b)),
                (Some(_), Some(b)) if started(b) => format!("deck {} started playing and took over", name(b)),
                (Some(_), Some(b)) if sync[b] => format!("deck {} (SYNC on) took over", name(b)),
                (Some(_), Some(b)) => format!("deck {} was made master (MASTER button)", name(b)),
                (None, None) => unreachable!(),
            };
            let (n, p) = Self::stretched_loops(eng, decks, ld);
            self.say(now, "tempo_master", format!("tempo master {} (was {}), {:.1} to {:.1} BPM: {why}; {n} of {p} loops playing now play stretched", who(new_m), who(old_m), old_bpm, eng.clock_bpm));
            self.clock_said = Some((now, eng.clock_bpm));
        } else if (eng.clock_bpm - self.clock_said.map_or(eng.clock_bpm, |c| c.1)).abs() >= 0.5 && self.clock_said.is_none_or(|c| now.duration_since(c.0) >= Duration::from_secs(1)) {
            let (n, p) = Self::stretched_loops(eng, decks, ld);
            let from = self.clock_said.map_or(old_bpm, |c| c.1);
            self.say(now, "tempo_master", format!("tempo of {} changed, {:.1} to {:.1} BPM (tempo entry, TAP, or the master deck's tempo moved); {n} of {p} loops playing now play stretched", who(eng.master_deck), from, eng.clock_bpm));
            self.clock_said = Some((now, eng.clock_bpm));
        }
        self.master_prev = Some(cur);
        self.master_play = play;
        self.master_sync = sync;
    }

    /// Once a second, from each Loop Deck's published state: how many loops play and the deck's
    /// output level over the last second. A line is written only when the number of loops playing
    /// changes, the level moves by 6 dB or more, or a minute has passed without one (so that a log
    /// can show that the loops went on, or that they stopped, at a cost of a few lines a minute).
    pub fn loops(&mut self, lv: &[(Level, [Level; 4]); NDECKS], ld: &[Option<[LrVals; LANES]>; NDECKS], now: Instant) {
        let Some(at) = self.loops_at else {
            self.loops_at = Some(now);
            self.loops_prev = std::array::from_fn(|i| lv[i].0);
            return;
        };
        if now.duration_since(at) < Duration::from_secs(1) {
            return;
        }
        self.loops_at = Some(now);
        for i in 0..NDECKS {
            let Some(lanes) = ld[i].as_ref() else { continue };
            let n = lanes.iter().filter(|l| l.playing).count();
            let db = lv[i].0.since(&self.loops_prev[i]).0.map_or(-120, |d| d.round() as i32);
            self.loops_prev[i] = lv[i].0;
            let changed = match self.loops_last[i] {
                None => true,
                Some((ln, ldb)) => ln != n || (db - ldb).abs() >= 6,
            };
            let minute = self.loops_said[i].is_none_or(|t| now.duration_since(t) >= Duration::from_secs(60));
            if changed || minute {
                self.loops_last[i] = Some((n, db));
                self.loops_said[i] = Some(now);
                let level = if db <= -120 { "silent".to_string() } else { format!("{db} dBFS rms") };
                self.say(now, "loops", format!("Loop Deck {}: {n} loop{} playing, output {level}", name(i), if n == 1 { "" } else { "s" }));
            }
        }
    }

    fn say(&mut self, now: Instant, kind: &str, text: String) {
        if self.window.is_none_or(|w| now.duration_since(w) >= WINDOW) {
            if self.suppressed > 0 {
                crate::health::event("deck_play", &format!("{} more deck events in the last minute were not written (the log is capped at {MAX_EVENTS} a minute)", self.suppressed));
            }
            self.window = Some(now);
            self.used = 0;
            self.suppressed = 0;
        }
        if self.used < MAX_EVENTS {
            self.used += 1;
            crate::health::event(kind, &text);
        } else {
            self.suppressed += 1;
        }
    }

    /// After a status was taken in: `diag` and `playing` are the audio thread's, `mirror` the
    /// screen's decks (with the edits still in flight on top).
    pub fn look(&mut self, diag: &[DeckDiag; NDECKS], playing: &[bool; NDECKS], mirror: &mut [Deck], now: Instant) {
        if !self.started {
            // the first status is the starting point: nothing changed yet
            self.started = true;
            self.seen = *diag;
            self.playing = *playing;
            return;
        }
        for i in 0..NDECKS {
            let (d, s) = (&diag[i], self.seen[i]);
            let secs = mirror[i].track.as_ref().map_or(0.0, |t| mirror[i].pos / t.sr as f64);
            let engine_cause = (d.stop_seq != s.stop_seq).then_some(d.why);
            if playing[i] != self.playing[i] {
                let cause = match engine_cause {
                    Some(w) => w.words().to_string(),
                    None if !mirror[i].press.is_empty() => format!("a press of PLAY from {}", mirror[i].press),
                    None if mirror[i].play_why.is_empty() => "a command from the screen, keyboard or controller (the source was not noted)".to_string(),
                    None => format!("a command from the program: {}", mirror[i].play_why),
                };
                self.say(now, "deck_play", format!("deck {}: {} at {secs:.1} s: {cause}", name(i), if playing[i] { "started" } else { "stopped" }));
                mirror[i].play_why = "";
                mirror[i].press = "";
            } else if let Some(w) = engine_cause {
                // the engine cleared a flag that was already clear in the status (a start it refused in the same block)
                self.say(now, "deck_play", format!("deck {}: stays stopped at {secs:.1} s: {}", name(i), w.words()));
            }
            if d.refuse_seq != s.refuse_seq {
                self.say(now, "deck_play", format!("deck {}: a start was refused at {secs:.1} s: a Large Loop Deck covers the deck", name(i)));
            }
            if d.pack_seq != s.pack_seq {
                self.say(now, "stems_pack", format!("deck {}: {} (was: {}) at {secs:.1} s", name(i), d.pack.words(), s.pack.words()));
            }
            // the screen and the audio thread disagree for too long: a command that did not arrive
            if mirror[i].playing != playing[i] {
                let since = *self.since[i].get_or_insert(now);
                if now.duration_since(since) >= DISAGREE && !self.said[i] {
                    self.said[i] = true;
                    self.say(now, "deck_play", format!("deck {}: the screen shows {} but the audio thread has been {} for over {} ms", name(i), if mirror[i].playing { "playing" } else { "stopped" }, if playing[i] { "playing" } else { "stopped" }, DISAGREE.as_millis()));
                }
            } else {
                self.since[i] = None;
                self.said[i] = false;
            }
        }
        self.seen = *diag;
        self.playing = *playing;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Engine;

    fn mirror() -> Engine {
        Engine::new(48000.0)
    }

    fn events() -> Vec<(String, String)> {
        crate::health::take_events()
    }

    fn look(w: &mut Watch, e: &mut Engine, d: &[DeckDiag; NDECKS], p: [bool; NDECKS], t: Instant) {
        w.look(d, &p, &mut e.decks, t);
    }

    /// HV-230 fx_state: said at the start, on every change, and once a minute while anything is on; an idle or steady run adds nothing.
    #[test]
    fn fx_state_is_said_on_change_and_a_steady_run_writes_no_extra_lines() {
        let (mut w, mut e, t0) = (Watch::new(), mirror(), Instant::now());
        let _ = events();
        w.fx_state(&e, t0);
        let ev = events();
        assert_eq!(ev.len(), 1, "{ev:?}");
        assert_eq!((ev[0].0.as_str(), ev[0].1.as_str()), ("fx_state", "no effect on"));
        // two idle hours, a call every 100 ms of the screen's time: not one more line
        let mut t = t0;
        for _ in 0..72_000 {
            t += Duration::from_millis(100);
            w.fx_state(&e, t);
        }
        assert!(events().is_empty(), "an idle run writes nothing");
        // unit 1 on, deck A sends to it, deck B's Mixer FX on: one line says all of it
        e.fx.units[0].on = true;
        e.decks[0].fx[0] = true;
        e.decks[1].mfx_on = true;
        t += Duration::from_millis(100);
        w.fx_state(&e, t);
        let ev = events();
        assert_eq!(ev.len(), 1, "{ev:?}");
        assert!(ev[0].1.starts_with("unit 1 on (") && ev[0].1.contains("sent from decks A") && ev[0].1.contains("mixer FX on: B="), "{ev:?}");
        assert!(!ev[0].1.contains("stopped decks still running"), "no track loaded: the deck has no sound to keep awake: {ev:?}");
        // a loaded, stopped deck with the FX flag is kept out of idle: said, and not said once it plays or the flag is off
        e.decks[0].rmx.on = true;
        t += Duration::from_millis(100);
        w.fx_state(&e, t);
        let ev = events();
        assert_eq!(ev.len(), 1, "{ev:?}");
        assert!(ev[0].1.ends_with("stopped decks still running effects: A"), "{ev:?}");
        e.decks[0].playing = true;
        t += Duration::from_millis(100);
        w.fx_state(&e, t);
        assert!(!events()[0].1.contains("stopped decks"), "playing is not idle-kept");
        e.decks[0].playing = false;
        // the unit off: the deck is only kept awake, no chain runs
        e.fx.units[0].on = false;
        t += Duration::from_millis(100);
        w.fx_state(&e, t);
        let ev = events();
        assert!(ev[0].1.contains("kept awake by an effect unit that is off: A") && !ev[0].1.contains("still running effects"), "{ev:?}");
        e.fx.units[0].on = true;
        e.decks[0].rmx.on = false;
        t += Duration::from_millis(100);
        w.fx_state(&e, t);
        let _ = events();
        // steady with it on: once a minute, no more (30 s: nothing; 60 s: one)
        for _ in 0..299 {
            t += Duration::from_millis(100);
            w.fx_state(&e, t);
        }
        assert!(events().is_empty(), "30 s on: nothing new");
        for _ in 0..301 {
            t += Duration::from_millis(100);
            w.fx_state(&e, t);
        }
        assert_eq!(events().len(), 1, "after a minute one line");
        // a change is said at once; switching everything off says it once and then stays quiet
        e.decks[0].fx[0] = false;
        t += Duration::from_millis(100);
        w.fx_state(&e, t);
        assert_eq!(events().len(), 1);
        e.fx.units[0].on = false;
        e.decks[1].mfx_on = false;
        t += Duration::from_millis(100);
        w.fx_state(&e, t);
        let ev = events();
        assert_eq!(ev.len(), 1, "{ev:?}");
        assert_eq!(ev[0].1, "no effect on");
        for _ in 0..6000 {
            t += Duration::from_millis(100);
            w.fx_state(&e, t);
        }
        assert!(events().is_empty());
    }

    #[test]
    fn a_change_of_playing_is_said_once_with_its_cause_both_ways() {
        let (mut w, mut e, t0) = (Watch::new(), mirror(), Instant::now());
        let mut d = [DeckDiag::default(); NDECKS];
        let mut p = [false; NDECKS];
        look(&mut w, &mut e, &d, p, t0);
        let _ = events();
        // a command starts deck B
        p[1] = true;
        e.decks[1].playing = true;
        look(&mut w, &mut e, &d, p, t0);
        let ev = events();
        assert_eq!(ev.len(), 1, "{ev:?}");
        assert!(ev[0].1.starts_with("deck B: started") && ev[0].1.contains("a command from the screen"), "{ev:?}");
        // nothing changes: nothing is said
        look(&mut w, &mut e, &d, p, t0);
        assert!(events().is_empty());
        // the engine stops it at the end of the track
        p[1] = false;
        e.decks[1].playing = false;
        d[1].stop(Why::End);
        look(&mut w, &mut e, &d, p, t0);
        let ev = events();
        assert_eq!(ev.len(), 1, "{ev:?}");
        assert!(ev[0].1.starts_with("deck B: stopped") && ev[0].1.contains("end of the track"), "{ev:?}");
        // a stop by the program with its reason (Cruise)
        p[0] = true;
        e.decks[0].playing = true;
        look(&mut w, &mut e, &d, p, t0);
        let _ = events();
        p[0] = false;
        e.decks[0].playing = false;
        e.decks[0].play_why = "Cruise ended the fade";
        look(&mut w, &mut e, &d, p, t0);
        let ev = events();
        assert!(ev.len() == 1 && ev[0].1.contains("Cruise ended the fade"), "{ev:?}");
        assert!(e.decks[0].play_why.is_empty(), "the hint is used once");
    }

    #[test]
    fn a_press_names_where_it_came_from() {
        for src in ["the keyboard", "a controller", "a click on the screen"] {
            let (mut w, mut e, t0) = (Watch::new(), mirror(), Instant::now());
            let d = [DeckDiag::default(); NDECKS];
            let mut p = [false; NDECKS];
            look(&mut w, &mut e, &d, p, t0);
            let _ = events();
            // the real press path: toggle_play inside `from`
            let demo = &crate::library::DEMOS[0];
            e.decks[1].track = Some(std::sync::Arc::new(crate::track::demo_track(demo.title, 120.0, 8, demo.root, demo.style)));
            from(src, || e.decks[1].toggle_play());
            assert!(e.decks[1].playing);
            assert_eq!(source(), "", "the tag does not outlive the call");
            p[1] = true;
            look(&mut w, &mut e, &d, p, t0);
            let ev = events();
            assert!(ev.len() == 1 && ev[0].1.contains(&format!("a press of PLAY from {src}")), "{ev:?}");
            assert!(e.decks[1].press.is_empty(), "used once");
        }
        // a press outside any source says so
        let (mut w, mut e, t0) = (Watch::new(), mirror(), Instant::now());
        let d = [DeckDiag::default(); NDECKS];
        let mut p = [false; NDECKS];
        look(&mut w, &mut e, &d, p, t0);
        let _ = events();
        e.decks[0].playing = true;
        p[0] = true;
        look(&mut w, &mut e, &d, p, t0);
        assert!(events()[0].1.contains("the source was not noted"));
    }

    #[test]
    fn every_engine_cause_is_named() {
        for (why, word) in [(Why::End, "end of the track"), (Why::Covered, "covers"), (Why::MuteCd, "muted"), (Why::DeferStop, "waited for the first sound block")] {
            let (mut w, mut e, t0) = (Watch::new(), mirror(), Instant::now());
            let mut d = [DeckDiag::default(); NDECKS];
            let mut p = [false; NDECKS];
            look(&mut w, &mut e, &d, p, t0);
            p[2] = true;
            e.decks[2].playing = true;
            look(&mut w, &mut e, &d, p, t0);
            let _ = events();
            p[2] = false;
            e.decks[2].playing = false;
            d[2].stop(why);
            look(&mut w, &mut e, &d, p, t0);
            let ev = events();
            assert!(ev.len() == 1 && ev[0].1.starts_with("deck C: stopped") && ev[0].1.contains(word), "{why:?}: {ev:?}");
        }
    }

    #[test]
    fn a_refused_start_names_its_reason() {
        let (mut w, mut e, t0) = (Watch::new(), mirror(), Instant::now());
        let mut d = [DeckDiag::default(); NDECKS];
        let p = [false; NDECKS];
        look(&mut w, &mut e, &d, p, t0);
        let _ = events();
        d[3].refuse();
        look(&mut w, &mut e, &d, p, t0);
        let ev = events();
        assert!(ev.len() == 1 && ev[0].1.starts_with("deck D: a start was refused") && ev[0].1.contains("covers"), "{ev:?}");
    }

    #[test]
    fn a_screen_that_disagrees_for_over_250_ms_is_said_once() {
        let (mut w, mut e, t0) = (Watch::new(), mirror(), Instant::now());
        let d = [DeckDiag::default(); NDECKS];
        let p = [false; NDECKS];
        look(&mut w, &mut e, &d, p, t0);
        let _ = events();
        e.decks[0].playing = true; // the screen believes it plays, the audio thread does not
        look(&mut w, &mut e, &d, p, t0 + Duration::from_millis(100));
        assert!(events().is_empty(), "not yet");
        look(&mut w, &mut e, &d, p, t0 + Duration::from_millis(400));
        let ev = events();
        assert!(ev.len() == 1 && ev[0].1.contains("the screen shows playing") && ev[0].1.contains("audio thread"), "{ev:?}");
        look(&mut w, &mut e, &d, p, t0 + Duration::from_millis(900));
        assert!(events().is_empty(), "once per disagreement");
        // it agrees again, then disagrees again: said again
        e.decks[0].playing = false;
        look(&mut w, &mut e, &d, p, t0 + Duration::from_secs(1));
        e.decks[0].playing = true;
        look(&mut w, &mut e, &d, p, t0 + Duration::from_secs(2));
        look(&mut w, &mut e, &d, p, t0 + Duration::from_secs(3));
        assert_eq!(events().len(), 1);
    }

    #[test]
    fn the_stem_pack_states_are_said_on_change_only() {
        let (mut w, mut e, t0) = (Watch::new(), mirror(), Instant::now());
        let mut d = [DeckDiag::default(); NDECKS];
        let p = [false; NDECKS];
        look(&mut w, &mut e, &d, p, t0);
        let _ = events();
        d[0].set_pack(Pack::Playing);
        look(&mut w, &mut e, &d, p, t0);
        let ev = events();
        assert!(ev.len() == 1 && ev[0].0 == "stems_pack" && ev[0].1.contains("the stems are playing"), "{ev:?}");
        // the same state again, block after block: nothing
        for _ in 0..1000 {
            d[0].set_pack(Pack::Playing);
            look(&mut w, &mut e, &d, p, t0);
        }
        assert!(events().is_empty());
        d[0].set_pack(Pack::FellBackNoFit);
        look(&mut w, &mut e, &d, p, t0);
        let ev = events();
        assert!(ev.len() == 1 && ev[0].1.contains("do not fit"), "{ev:?}");
        for (st, word) in [(Pack::FellBackOff, "switched off"), (Pack::FellBackRate, "rate differs"), (Pack::None, "no stems")] {
            d[0].set_pack(st);
            look(&mut w, &mut e, &d, p, t0);
            let ev = events();
            assert!(ev.len() == 1 && ev[0].1.contains(word), "{ev:?}");
        }
    }

    fn eng(master: Option<usize>, bpm: f64, auto: bool) -> EngVals {
        let mut e = EngVals::read(&mirror());
        e.master_deck = master;
        e.clock_bpm = bpm;
        e.auto_master = auto;
        e.out_sr = 48000.0;
        e
    }

    fn dvals(play: [bool; NDECKS], sync: [bool; NDECKS]) -> [DeckVals; NDECKS] {
        let e = mirror();
        std::array::from_fn(|i| {
            let mut v = DeckVals::read(&e.decks[i]);
            v.playing = play[i];
            v.sync = sync[i];
            v
        })
    }

    /// 16 loops recorded at 124 BPM (8 beats), as the 16-lane run had them.
    fn loops16() -> [Option<[LrVals; LANES]>; NDECKS] {
        let e = mirror();
        let mk = || -> [LrVals; LANES] {
            std::array::from_fn(|_| {
                let mut v = LrVals::read(&e.looprec);
                v.playing = true;
                v.state = crate::looprec::State::Ready;
                v.beats = 8.0;
                v.len = (8.0 * 60.0 * 48000.0 / 124.0) as usize;
                v
            })
        };
        let mut ld: [Option<[LrVals; LANES]>; NDECKS] = [None; NDECKS];
        ld[0] = Some(mk());
        ld[1] = Some(mk());
        ld
    }

    /// Every tempo master change is said with the old and new tempo, its reason and how many loops it stretches.
    #[test]
    fn a_change_of_tempo_master_says_who_why_and_how_many_loops_it_stretches() {
        let (mut w, t0) = (Watch::new(), Instant::now());
        let ld = loops16();
        let none = [false; NDECKS];
        let _ = events();
        w.master(&eng(None, 124.0, true), &dvals(none, none), &ld, t0);
        assert!(events().is_empty(), "the first look is the starting point");
        let say = |w: &mut Watch, e: EngVals, d: [DeckVals; NDECKS], at: u64| -> Vec<String> {
            w.master(&e, &d, &ld, t0 + Duration::from_secs(at));
            events().into_iter().filter(|(k, _)| k == "tempo_master").map(|(_, t)| t).collect()
        };
        // deck D starts at 126.48: the automatic master, 16 of 16 loops stretched
        let ev = say(&mut w, eng(Some(3), 126.48, true), dvals([false, false, false, true], none), 1);
        assert!(ev.len() == 1 && ev[0].contains("deck D (was the Master Clock), 124.0 to 126.5 BPM: deck D started playing (automatic tempo master); 16 of 16 loops"), "{ev:?}");
        // it stops: the Master Clock takes over (and stays at 126.48: still stretched)
        let ev = say(&mut w, eng(None, 126.48, true), dvals(none, none), 2);
        assert!(ev.len() == 1 && ev[0].contains("the Master Clock (was deck D)") && ev[0].contains("deck D stopped or ended"), "{ev:?}");
        // the clock goes back to the loops' tempo: nothing is stretched
        let ev = say(&mut w, eng(None, 124.0, true), dvals(none, none), 4);
        assert!(ev.len() == 1 && ev[0].contains("tempo of the Master Clock changed, 126.5 to 124.0 BPM") && ev[0].contains("0 of 16 loops"), "{ev:?}");
        // SYNC pressed on the master deck
        let _ = say(&mut w, eng(Some(2), 124.0, true), dvals([false, false, true, false], none), 5);
        let ev = say(&mut w, eng(None, 124.0, false), dvals([false, false, true, false], [false, false, true, false]), 6);
        assert!(ev.len() == 1 && ev[0].contains("SYNC pressed on the master deck C"), "{ev:?}");
        // the MASTER button with automatic off
        let ev = say(&mut w, eng(Some(1), 124.0, false), dvals(none, none), 7);
        assert!(ev.len() == 1 && ev[0].contains("deck B was made master (MASTER button)"), "{ev:?}");
        let ev = say(&mut w, eng(None, 124.0, false), dvals(none, none), 8);
        assert!(ev.len() == 1 && ev[0].contains("the Master Clock was made master (MASTER button)"), "{ev:?}");
        // deck to deck: A stopped, B (synced) took over
        let _ = say(&mut w, eng(Some(0), 124.0, true), dvals([true, true, false, false], none), 9);
        let ev = say(&mut w, eng(Some(1), 124.0, true), dvals([false, true, false, false], [false, true, false, false]), 10);
        assert!(ev.len() == 1 && ev[0].contains("deck A stopped or ended: deck B took over"), "{ev:?}");
        // nothing changed: nothing said; a small tempo move: nothing
        assert!(say(&mut w, eng(Some(1), 124.2, true), dvals([false, true, false, false], none), 11).is_empty());
    }

    /// HV-230 stage 2: each Loop Deck's key lock switch is said at the start and on every change, with how it changed and the limit.
    #[test]
    fn a_loop_deck_key_lock_change_is_said_with_its_reason() {
        let (mut w, t0) = (Watch::new(), Instant::now());
        let ld = loops16();
        let mk = |a_on: bool, b_on: bool| {
            let mut d = dvals([false; NDECKS], [false; NDECKS]);
            d[0].loop_keylock = a_on;
            d[1].loop_keylock = b_on;
            d
        };
        let mut e = eng(None, 124.0, true);
        let _ = events();
        let say = |w: &mut Watch, e: &EngVals, d: &[DeckVals; NDECKS], at: u64| -> Vec<String> {
            w.keylock(e, d, &ld, t0 + Duration::from_secs(at));
            events().into_iter().filter(|(k, _)| k == "loop_keylock").map(|(_, t)| t).collect()
        };
        let ev = say(&mut w, &e, &mk(true, true), 0);
        assert!(ev.len() == 2 && ev[0].contains("Loop Deck A: key lock on (at the start)") && ev[0].contains("limit 4 loops"), "{ev:?}");
        assert!(say(&mut w, &e, &mk(true, true), 1).is_empty(), "nothing changed");
        // by hand
        let ev = say(&mut w, &e, &mk(false, true), 2);
        assert!(ev.len() == 1 && ev[0].contains("Loop Deck A: key lock off (by hand)"), "{ev:?}");
        // the count limit, then the guard
        e.loops_kl_auto = 1;
        e.loops_kl_auto_decks = 0b10;
        e.loops_kl_auto_why = 1;
        let ev = say(&mut w, &e, &mk(false, false), 3);
        assert!(ev.len() == 1 && ev[0].contains("Loop Deck B: key lock off (automatically (the count limit))"), "{ev:?}");
        let ev = say(&mut w, &e, &mk(true, false), 4);
        assert!(ev.len() == 1 && ev[0].contains("Loop Deck A: key lock on (by hand)"), "{ev:?}");
        e.loops_kl_auto = 2;
        e.loops_kl_auto_decks = 0b1;
        e.loops_kl_auto_why = 2;
        let ev = say(&mut w, &e, &mk(false, false), 5);
        assert!(ev.len() == 1 && ev[0].contains("Loop Deck A: key lock off (automatically (the measured guard))"), "{ev:?}");
    }

    #[test]
    fn stretched_loops_counts_only_playing_loops_off_their_tempo() {
        let ld = loops16();
        let on = {
            let mut d = dvals([false; NDECKS], [false; NDECKS]);
            d[0].loop_keylock = true;
            d[1].loop_keylock = true;
            d
        };
        assert_eq!(Watch::stretched_loops(&eng(None, 124.0, true), &on, &ld), (0, 16));
        assert_eq!(Watch::stretched_loops(&eng(None, 126.48, true), &on, &ld), (16, 16));
        let mut one = loops16();
        one[0].as_mut().map(|l| l[0].playing = false);
        assert_eq!(Watch::stretched_loops(&eng(None, 126.48, true), &on, &one), (15, 15));
        // key lock OFF on a deck: its loops follow the change by plain speed change and are NOT counted as stretched (the tester's int.60 finding)
        let mut off = on;
        off[0].loop_keylock = false;
        assert_eq!(Watch::stretched_loops(&eng(None, 126.48, true), &off, &ld), (8, 16));
        off[1].loop_keylock = false;
        assert_eq!(Watch::stretched_loops(&eng(None, 126.48, true), &off, &ld), (0, 16));
    }

    /// Ten presses that flip the master ten times write ten lines, not more than the cap.
    #[test]
    fn a_master_that_flips_forever_stays_under_the_log_budget() {
        let (mut w, t0) = (Watch::new(), Instant::now());
        let ld = loops16();
        w.master(&eng(None, 124.0, true), &dvals([false; NDECKS], [false; NDECKS]), &ld, t0);
        let _ = events();
        let mut n = 0;
        for k in 1..36_000u64 {
            let on = k % 2 == 1;
            w.master(&eng(if on { Some(3) } else { None }, if on { 126.5 } else { 124.0 }, true), &dvals([false, false, false, on], [false; NDECKS]), &ld, t0 + Duration::from_millis(100 * k));
            n += events().iter().filter(|(k, _)| k == "tempo_master").count();
        }
        assert!(n <= 61 * 31, "{n} lines in an hour");
    }

    fn lanes(playing: usize) -> [LrVals; LANES] {
        let e = mirror();
        std::array::from_fn(|k| {
            let mut v = LrVals::read(&e.looprec);
            v.playing = k < playing;
            v
        })
    }

    fn level(db: f64, frames: u64) -> Level {
        Level { sumsq: 10f64.powf(db / 10.0) * frames as f64, frames, peak: 0.5 }
    }

    /// The Loop Decks' output is said when it changes and once a minute, and "the loops stopped"
    /// shows as a count and as silence.
    #[test]
    fn the_loop_decks_output_is_said_on_change_and_once_a_minute() {
        let (mut w, t0) = (Watch::new(), Instant::now());
        let mut ld: [Option<[LrVals; LANES]>; NDECKS] = [None; NDECKS];
        ld[0] = Some(lanes(8));
        let mut lv = [(Level::default(), [Level::default(); 4]); NDECKS];
        let mut sec = 0u64;
        let mut step = |w: &mut Watch, lv: &mut [(Level, [Level; 4]); NDECKS], ld: &[Option<[LrVals; LANES]>; NDECKS], db: f64, silent: bool| {
            sec += 1;
            let before = lv[0].0;
            lv[0].0 = if silent { Level { sumsq: before.sumsq, frames: before.frames + 48000, peak: 0.0 } } else { Level { sumsq: before.sumsq + level(db, 48000).sumsq, frames: before.frames + 48000, peak: 0.5 } };
            w.loops(lv, ld, t0 + Duration::from_secs(sec));
            events().into_iter().filter(|(k, _)| k == "loops").map(|(_, t)| t).collect::<Vec<_>>()
        };
        let _ = events();
        assert!(step(&mut w, &mut lv, &ld, -17.0, false).is_empty(), "the first look is the starting point");
        let ev = step(&mut w, &mut lv, &ld, -17.0, false);
        assert!(ev.len() == 1 && ev[0].contains("Loop Deck A: 8 loops playing, output -17 dBFS"), "{ev:?}");
        // steady: nothing for a minute
        for _ in 0..30 {
            assert!(step(&mut w, &mut lv, &ld, -17.0, false).is_empty());
        }
        // a small move: nothing; 6 dB: said
        assert!(step(&mut w, &mut lv, &ld, -19.0, false).is_empty());
        let ev = step(&mut w, &mut lv, &ld, -26.0, false);
        assert!(ev.len() == 1 && ev[0].contains("-26 dBFS"), "{ev:?}");
        // loops stop: the count and silence
        ld[0] = Some(lanes(0));
        let ev = step(&mut w, &mut lv, &ld, 0.0, true);
        assert!(ev.len() == 1 && ev[0].contains("0 loops playing, output silent"), "{ev:?}");
        // the heartbeat: a line a minute even when nothing changes
        let mut n = 0;
        for _ in 0..125 {
            n += step(&mut w, &mut lv, &ld, 0.0, true).len();
        }
        assert!((1..=3).contains(&n), "{n} heartbeat lines in two minutes");
        // a deck without loops says nothing
        assert!(ld[1].is_none());
    }

    /// The log budget: a flag that flips on every status, for an hour, writes at most 30 events a
    /// minute plus one summary: far under 2 MB an hour.
    #[test]
    fn a_flag_that_toggles_forever_stays_under_the_log_budget() {
        let (mut w, mut e, t0) = (Watch::new(), mirror(), Instant::now());
        let mut d = [DeckDiag::default(); NDECKS];
        let mut p = [false; NDECKS];
        look(&mut w, &mut e, &d, p, t0);
        let _ = events();
        let mut bytes = 0usize;
        let mut n = 0usize;
        // 100 statuses a second for an hour on a fake clock
        for k in 0..360_000u32 {
            let t = t0 + Duration::from_millis(10 * k as u64);
            p[0] = !p[0];
            e.decks[0].playing = p[0];
            d[0].stop(Why::End);
            look(&mut w, &mut e, &d, p, t);
            if k % 500 == 0 {
                for (kind, text) in events() {
                    bytes += kind.len() + text.len() + 40;
                    n += 1;
                }
            }
        }
        for (kind, text) in events() {
            bytes += kind.len() + text.len() + 40;
            n += 1;
        }
        assert!(n <= 61 * 31 + 61, "{n} events in an hour");
        assert!(bytes < 2 * 1024 * 1024, "{bytes} bytes in an hour");
    }
}
