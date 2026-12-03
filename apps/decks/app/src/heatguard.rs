//! HV-139: the heat and power guard. On heat, throttling or a low battery it sheds OPTIONAL work, one step at a time and in a fixed
//! order, before audio is ever at risk, and gives it back when the conditions recover. Audio itself is never an input and never a shed
//! level: a loaded Stem Deck's live separation, the decks, the mixer and the recorder always keep running.
//!
//! The decision (`HeatGuard`) is pure: it is given readings and the time, and says which level is shed. The readings come from Windows
//! with no vendor software and no administrator rights (sys.rs: the clock limit, the thermal zones, the battery). The rest of Harvesta
//! reads the level with `shed_level()` / `is_shed(Shed::X)`; DEV2's waveform detail and DEV4's stem checks call those.

use std::sync::atomic::{AtomicU8, Ordering};

/// What is shed, in the order it is shed. Audio is deliberately not in this list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Shed {
    /// 1: the detail of the waveforms (fewer, simpler draws).
    WaveformDetail = 1,
    /// 2: animation (smooth scrolling, fades; the picture is still correct).
    Animation = 2,
    /// 3: background analysis of the library (a running job finishes; no new one starts).
    BackgroundAnalysis = 3,
    /// 4: BACKGROUND stem separation (library and queued work). The live separation of a loaded Stem Deck is performance and is NEVER shed or stopped (HV-240: when it is hot it goes at half pace, see `live_brake`).
    StemSeparation = 4,
    /// 5: the browser's stem AUDITION. Never a deck.
    StemPreview = 5,
}

/// All levels, in the order they are shed.
pub const ORDER: [Shed; 5] = [Shed::WaveformDetail, Shed::Animation, Shed::BackgroundAnalysis, Shed::StemSeparation, Shed::StemPreview];

impl Shed {
    /// Does this level shed anything on this build? The status note and the gauge name only what is really switched off. The browser has no stem
    /// preview yet, so level 5 is a level without work: it is never named (add the consumer, then say so here).
    pub fn in_effect(self) -> bool {
        self != Shed::StemPreview
    }

    /// Plain words for the status note and the gauge.
    pub fn name(self) -> &'static str {
        match self {
            Shed::WaveformDetail => "waveform detail",
            Shed::Animation => "animation",
            Shed::BackgroundAnalysis => "background analysis",
            Shed::StemSeparation => "background stem separation",
            Shed::StemPreview => "stem preview in the browser",
        }
    }
}

/// The limits, editable (Preferences). The defaults are the ones V1+ REQ set.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Thresholds {
    /// Shed at this CPU temperature (degrees C) ...
    pub hot_c: f32,
    /// ... or when the clock has been held back this many seconds in a row ...
    pub throttle_secs: f64,
    /// ... or when the battery is under this charge (percent) and unplugged.
    pub low_battery_pct: u8,
    /// Restore after this many seconds below `restore_c` ...
    pub restore_secs: f64,
    pub restore_c: f32,
    /// ... one level at a time: shedding takes a level every `step_secs`, giving back one every `DOWN_STEP_FACTOR` times that.
    pub step_secs: f64,
    /// Between `restore_c` and `hot_c` a shed level is not held forever: when the temperature has been steady or falling for this many
    /// seconds, one level comes back (at most one per this long); a reading at `hot_c` sheds again.
    pub band_secs: f64,
}

impl Default for Thresholds {
    fn default() -> Thresholds {
        Thresholds { hot_c: 85.0, throttle_secs: 10.0, low_battery_pct: 20, restore_secs: 45.0, restore_c: 82.0, step_secs: 10.0, band_secs: 180.0 }
    }
}

impl Thresholds {
    /// A value from Preferences that cannot make the guard misbehave: the restore temperature is below the shed one, the times are
    /// positive, the charge is a percentage.
    pub fn sane(self) -> Thresholds {
        let d = Thresholds::default();
        let hot_c = if self.hot_c.is_finite() { self.hot_c.clamp(60.0, 105.0) } else { d.hot_c };
        let restore_c = if self.restore_c.is_finite() { self.restore_c.clamp(40.0, hot_c - 3.0) } else { d.restore_c.min(hot_c - 3.0) };
        Thresholds {
            hot_c,
            restore_c,
            throttle_secs: if self.throttle_secs.is_finite() { self.throttle_secs.clamp(1.0, 120.0) } else { d.throttle_secs },
            restore_secs: if self.restore_secs.is_finite() { self.restore_secs.clamp(5.0, 600.0) } else { d.restore_secs },
            step_secs: if self.step_secs.is_finite() { self.step_secs.clamp(1.0, 60.0) } else { d.step_secs },
            band_secs: if self.band_secs.is_finite() { self.band_secs.clamp(30.0, 3600.0) } else { d.band_secs },
            low_battery_pct: self.low_battery_pct.clamp(5, 50),
        }
    }
}

/// Giving work back is slower than taking it away: one level per `step_secs` times this (30 s with the default 10 s).
pub const DOWN_STEP_FACTOR: f64 = 3.0;
/// While the computer is hot but has cooled by this many degrees since the last level was taken away, that step is working: no further level yet.
pub const FALLING_C: f32 = 2.0;
/// In the band, a rise of this many degrees over the lowest reading means "not steady": the wait starts again.
pub const RISING_C: f32 = 2.0;

/// What the computer says now.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Reading {
    /// CPU (thermal zone) temperature in degrees C; None: the computer does not report one.
    pub cpu_c: Option<f32>,
    /// The processors are working hard but run clearly under their base clock (sys::clock_held_back).
    pub throttled: bool,
    /// Battery charge in percent; None: no battery.
    pub battery_pct: Option<u8>,
    /// A power supply is connected.
    pub on_ac: bool,
}

/// Why the guard is shedding (the status note and the log say it).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cause {
    Heat,
    Throttling,
    Battery,
}

impl Cause {
    pub fn words(self) -> &'static str {
        match self {
            Cause::Heat => "the processor is hot",
            Cause::Throttling => "the processor is held back",
            Cause::Battery => "the battery is low",
        }
    }
}

/// The guard's state. `step` is called with each new reading and the time in seconds (any steady clock).
#[derive(Clone, Debug)]
pub struct HeatGuard {
    th: Thresholds,
    level: u8,
    /// When the clock started being held back (continuously), if it is.
    throttled_since: Option<f64>,
    /// When the temperature reached the shed limit (and has stayed there), if it has.
    hot_since: Option<f64>,
    /// When the computer became cool (below the restore temperature, not held back, battery fine), if it is.
    cool_since: Option<f64>,
    /// The last time a level was added or taken away.
    last_step: Option<f64>,
    /// The temperature when the last level was taken away (to tell whether that step is already working).
    temp_at_step: Option<f32>,
    /// Between the two temperatures: since when the temperature has been steady or falling, and the lowest it was in that time.
    band_since: Option<f64>,
    band_ref: f32,
    /// Shedding was started by heat or throttling (restoring then waits for a cool minute); a battery-only start is over when plugged in.
    heat_caused: bool,
    cause: Option<Cause>,
}

impl HeatGuard {
    pub fn new(th: Thresholds) -> HeatGuard {
        HeatGuard { th: th.sane(), level: 0, throttled_since: None, hot_since: None, cool_since: None, last_step: None, temp_at_step: None, band_since: None, band_ref: 0.0, heat_caused: false, cause: None }
    }

    pub fn thresholds(&self) -> Thresholds {
        self.th
    }

    pub fn set_thresholds(&mut self, th: Thresholds) {
        self.th = th.sane();
    }

    /// How many levels are shed now (0: none).
    pub fn level(&self) -> u8 {
        self.level
    }

    /// Why the guard is shedding now (None while nothing is shed).
    pub fn cause(&self) -> Option<Cause> {
        if self.level > 0 { self.cause } else { None }
    }

    pub fn step(&mut self, now: f64, r: &Reading) -> u8 {
        let th = self.th;
        // held back for long enough? (it must stay so: a single sample does not count)
        match (r.throttled, self.throttled_since) {
            (true, None) => self.throttled_since = Some(now),
            (false, _) => self.throttled_since = None,
            _ => {}
        }
        let throttle_hit = self.throttled_since.is_some_and(|t| now - t >= th.throttle_secs);
        // hot for long enough? 85 C or more must last as long as the clock rule (10 s) in a row: one reading never sheds anything
        match (r.cpu_c.is_some_and(|c| c >= th.hot_c), self.hot_since) {
            (true, None) => self.hot_since = Some(now),
            (false, _) => self.hot_since = None,
            _ => {}
        }
        let hot = self.hot_since.is_some_and(|t| now - t >= th.throttle_secs);
        let low_battery = !r.on_ac && r.battery_pct.is_some_and(|p| p < th.low_battery_pct);
        let pressure = hot || throttle_hit || low_battery;
        let can_step = self.last_step.is_none_or(|t| now - t >= th.step_secs);
        if pressure {
            self.cool_since = None;
            self.band_since = None;
            self.cause = Some(if hot { Cause::Heat } else if throttle_hit { Cause::Throttling } else { Cause::Battery });
            if hot || throttle_hit {
                self.heat_caused = true;
            }
            // heat only: a temperature that has already fallen since the last step means that step is working, so hold
            let working = hot && !throttle_hit && !low_battery && matches!((r.cpu_c, self.temp_at_step), (Some(c), Some(t)) if self.level > 0 && c <= t - FALLING_C);
            if can_step && !working && (self.level as usize) < ORDER.len() {
                self.level += 1;
                self.last_step = Some(now);
                self.temp_at_step = r.cpu_c;
            }
            return self.level;
        }
        if self.level == 0 {
            self.heat_caused = false;
            self.cool_since = None;
            self.band_since = None;
            return 0;
        }
        // no pressure now: is it cool enough to give work back? Between the two temperatures the level is held.
        let battery_fine = r.on_ac || r.battery_pct.is_none_or(|p| p >= th.low_battery_pct);
        let cool = r.cpu_c.is_none_or(|c| c < th.restore_c) && !r.throttled && battery_fine;
        if !cool {
            self.cool_since = None;
            // between the two temperatures: held, but not forever (D2) - after `band_secs` of steady or falling temperature one level comes back
            if let (true, true, Some(c)) = (self.heat_caused, !r.throttled && battery_fine, r.cpu_c.filter(|c| *c >= th.restore_c)) {
                match self.band_since {
                    None => {
                        self.band_since = Some(now);
                        self.band_ref = c;
                    }
                    Some(_) if c > self.band_ref + RISING_C => {
                        self.band_since = Some(now);
                        self.band_ref = c;
                    }
                    Some(_) => self.band_ref = self.band_ref.min(c),
                }
                let waited = self.band_since.is_some_and(|t| now - t >= th.band_secs) && self.last_step.is_none_or(|t| now - t >= th.band_secs);
                if waited {
                    self.level -= 1;
                    self.last_step = Some(now);
                    self.band_since = Some(now);
                    self.band_ref = c;
                    self.temp_at_step = None;
                    if self.level == 0 {
                        self.heat_caused = false;
                        self.band_since = None;
                        self.temp_at_step = None;
                    }
                }
            } else {
                self.band_since = None;
            }
            return self.level;
        }
        self.band_since = None;
        let since = *self.cool_since.get_or_insert(now);
        // heat and throttling need a cool minute; a battery-only start is over as soon as the computer is plugged in or the charge is fine
        let waited = !self.heat_caused || now - since >= th.restore_secs;
        // heat gives work back slowly; a battery-only start is over at the next step
        let can_give_back = self.last_step.is_none_or(|t| now - t >= th.step_secs * if self.heat_caused { DOWN_STEP_FACTOR } else { 1.0 });
        if waited && can_give_back {
            self.level -= 1;
            self.last_step = Some(now);
            self.temp_at_step = None;
            if self.level == 0 {
                self.heat_caused = false;
                self.cool_since = None;
                self.temp_at_step = None;
            }
        }
        self.level
    }
}

/// Is the temperature source believable? A source that does not move while the processors work hard is not a CPU temperature (some
/// computers report one fixed ACPI zone): after the processors were busy (over 70 %) for 2 minutes in a row and the reading moved
/// less than 2 C, it is marked unavailable for the session and the guard runs on throttling and the battery. Never a misleading figure.
#[derive(Clone, Debug, Default)]
pub struct TempTrust {
    busy_since: Option<f64>,
    min: f32,
    max: f32,
    untrusted: Option<String>,
}

/// The processors count as busy above this many percent ...
pub const BUSY_PCT: f32 = 70.0;
/// ... when they were so for this long in a row ...
pub const BUSY_SECS: f64 = 120.0;
/// ... and a believable temperature moves at least this much in that time.
pub const MIN_MOVE_C: f32 = 2.0;

impl TempTrust {
    /// The temperature to use: the reading, or None when the source is not believed (now or earlier in the session).
    pub fn filter(&mut self, now: f64, temp: Option<f32>, busy: Option<f32>) -> Option<f32> {
        if self.untrusted.is_some() {
            return None;
        }
        let Some(b) = busy.filter(|b| *b >= BUSY_PCT) else {
            // not busy (or not known): the window starts again
            self.busy_since = None;
            return temp;
        };
        let since = *self.busy_since.get_or_insert_with(|| {
            self.min = f32::MAX;
            self.max = f32::MIN;
            now
        });
        if let Some(t) = temp {
            self.min = self.min.min(t);
            self.max = self.max.max(t);
            if now - since >= BUSY_SECS && self.max - self.min < MIN_MOVE_C {
                self.untrusted = Some(format!("the temperature moved only {:.1} C ({:.0} to {:.0} C) while the processors were {:.0} % busy for {:.0} s: it is not a processor temperature", self.max - self.min, self.min, self.max, b, now - since));
                return None;
            }
        }
        temp
    }

    /// Why the source is not believed (None: it is, so far).
    pub fn reason(&self) -> Option<&str> {
        self.untrusted.as_deref()
    }
}

/// The level every part of Harvesta reads (0: nothing shed). One byte; written by the sampler only.
#[cfg(not(test))]
static LEVEL: AtomicU8 = AtomicU8::new(0);
// in tests the level belongs to the test's own thread, so a test that sheds a level never changes what another test (a waveform, a queue) sees
#[cfg(test)]
thread_local! { static LEVEL_T: std::cell::Cell<u8> = const { std::cell::Cell::new(0) }; }

/// How many levels are shed now.
pub fn shed_level() -> u8 {
    #[cfg(not(test))]
    return LEVEL.load(Ordering::Relaxed);
    #[cfg(test)]
    LEVEL_T.with(|c| c.get())
}

/// Is this kind of work shed now? (Level 3 sheds levels 1 to 3, and so on.)
pub fn is_shed(what: Shed) -> bool {
    shed_level() >= what as u8
}

/// Sets the level the rest of Harvesta reads (the sampler; tests).
pub fn publish(level: u8) {
    #[cfg(not(test))]
    LEVEL.store(level.min(ORDER.len() as u8), Ordering::Relaxed);
    #[cfg(test)]
    LEVEL_T.with(|c| c.set(level.min(ORDER.len() as u8)));
}

/// HV-139 (hold): heavy job STARTS wait while the computer is hot. On at 85 C or more, or at level 3 or more (no 10 s wait: a start is one frame),
/// off under 83 C with the level under 3 (the two lines keep a job from starting and stopping at one temperature).
pub const HOLD_ON_C: f32 = 85.0;
pub const HOLD_OFF_C: f32 = 83.0;

#[derive(Default, Debug)]
pub struct Hold {
    held: bool,
}

impl Hold {
    pub fn update(&mut self, temp: Option<f32>, level: u8) -> bool {
        let hot = temp.is_some_and(|c| c >= HOLD_ON_C) || level >= 3;
        let cool = temp.is_none_or(|c| c < HOLD_OFF_C) && level < 3;
        if !self.held && hot {
            self.held = true;
        } else if self.held && cool {
            self.held = false;
        }
        self.held
    }
}

// the published hold: bit 15 = held, the low byte = the whole degrees (0 = not known). In tests it belongs to the test's thread, as the level does.
#[cfg(not(test))]
static HOLD_RAW: std::sync::atomic::AtomicU16 = std::sync::atomic::AtomicU16::new(0);
#[cfg(test)]
thread_local! { static HOLD_T: std::cell::Cell<u16> = const { std::cell::Cell::new(0) }; }

pub fn publish_hold(held: bool, temp: Option<f32>) {
    let v = (if held { 0x8000 } else { 0 }) | temp.map_or(0, |c| c.round().clamp(1.0, 255.0) as u16);
    #[cfg(not(test))]
    HOLD_RAW.store(v, Ordering::Relaxed);
    #[cfg(test)]
    HOLD_T.with(|c| c.set(v));
}

fn hold_raw() -> u16 {
    #[cfg(not(test))]
    return HOLD_RAW.load(Ordering::Relaxed);
    #[cfg(test)]
    HOLD_T.with(|c| c.get())
}

/// Should a heavy job (a stem separation, library analysis, Find keys) wait to start? A deck's own live separation never asks.
pub fn hold_heavy() -> bool {
    hold_raw() & 0x8000 != 0
}

/// The temperature in whole degrees, when it is known.
pub fn hold_temp() -> Option<u8> {
    Some((hold_raw() & 0xff) as u8).filter(|&t| t > 0)
}

/// HV-139 (slope): the fast brake. A rise of `SLOPE_C` or more within `SLOPE_WINDOW` seconds pauses a running separation at once (the child's own
/// play/idle duty cycle: it waits between segments), whatever the temperature and independent of the 85 C rule and of the levels. It resumes after
/// `PAUSE_MIN` seconds once the temperature is flat or falling, and never stays paused longer than `PAUSE_MAX` (it then runs until a new rise). The
/// start-up spike and a deck's own live stems are not its business: it only pauses a separation job that is running (`StemJobs::step`).
pub const SLOPE_C: f32 = 5.0;
pub const SLOPE_WINDOW: f64 = 5.0;
pub const PAUSE_MIN: f64 = 6.0;
pub const PAUSE_MAX: f64 = 30.0;
/// HV-139 (slope2, hv139i15: 91-92 C plateau, the rise rule never fired): a separation also pauses while the temperature is `HIGH_C` or more, and
/// a pause ends only at `RESUME_C` or less with the temperature not rising. After a pause that ran its full `PAUSE_MAX` the temperature trigger
/// rests for `REST` seconds (the rise trigger does not), so a plateau the decks alone cause gets about half duty, never a full stop.
pub const HIGH_C: f32 = 90.0;
pub const RESUME_C: f32 = 86.0;
pub const REST: f64 = 30.0;

#[derive(Default, Debug)]
pub struct SlopeState {
    paused_since: Option<f64>,
    rest_until: f64,
}

impl SlopeState {
    pub fn paused(&self) -> bool {
        self.paused_since.is_some()
    }
}

/// The rise over the last `SLOPE_WINDOW` seconds of `history` (seconds, degrees C; oldest first), at least 3 s of it: None when there is not enough.
pub fn rise(history: &[(f64, f32)], now: f64) -> Option<f32> {
    let latest = history.last()?;
    let base = history.iter().find(|(t, _)| now - *t <= SLOPE_WINDOW + 0.01)?;
    (latest.0 - base.0 >= 3.0).then_some(latest.1 - base.1)
}

/// Pause (true) or run (false) now, from the temperature history. Pure: the state is the time the pause began.
pub fn decide(history: &[(f64, f32)], st: &mut SlopeState, now: f64) -> bool {
    let r = rise(history, now);
    let temp = history.last().map(|x| x.1);
    match st.paused_since {
        None => {
            let by_rise = r.is_some_and(|r| r >= SLOPE_C);
            let by_temp = temp.is_some_and(|c| c >= HIGH_C) && now >= st.rest_until;
            if by_rise || by_temp {
                st.paused_since = Some(now);
            }
        }
        Some(since) => {
            let waited = now - since;
            if waited >= PAUSE_MAX {
                st.paused_since = None;
                st.rest_until = now + REST;
            } else if waited >= PAUSE_MIN && r.is_none_or(|r| r <= 0.0) && temp.is_none_or(|c| c <= RESUME_C) {
                st.paused_since = None;
            }
        }
    }
    st.paused_since.is_some()
}

#[cfg(not(test))]
static SLOPE_PAUSE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
#[cfg(test)]
thread_local! { static SLOPE_T: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }

pub fn publish_slope_pause(p: bool) {
    #[cfg(not(test))]
    SLOPE_PAUSE.store(p, Ordering::Relaxed);
    #[cfg(test)]
    SLOPE_T.with(|c| c.set(p));
}

/// Is a running separation to be paused for a fast temperature rise?
pub fn slope_pause() -> bool {
    #[cfg(not(test))]
    return SLOPE_PAUSE.load(Ordering::Relaxed);
    #[cfg(test)]
    SLOPE_T.with(|c| c.get())
}

/// HV-240: why a deck's live separation is slowed for heat now: the fast brake (a quick rise or 90 C or more) or the guard at level 1 or more
/// (85 C held). None: not slowed. Pure; `slope` is `slope_pause()`, `level` is `shed_level()`.
pub fn live_brake(slope: bool, level: u8) -> Option<&'static str> {
    if slope {
        Some("the temperature is rising fast or very high")
    } else if level >= 1 {
        Some("the processor has stayed hot")
    } else {
        None
    }
}

/// HV-240: the log line when the live separation is slowed for heat or goes back to full pace. Plain words, no row id.
pub fn live_brake_line(why: Option<&str>, temp: Option<u8>) -> String {
    let t = temp.map_or(String::new(), |t| format!(" ({t} C)"));
    match why {
        Some(w) => format!("the stems being made for the decks go at half pace: {w}{t}; the stems come a little later and the sound is not touched"),
        None => format!("the stems being made for the decks are back at full pace: it has cooled{t}"),
    }
}

/// The names of what is shed at `level`, in order (the status note).
pub fn shed_names(level: u8) -> Vec<&'static str> {
    ORDER.iter().take(level as usize).filter(|s| s.in_effect()).map(|s| s.name()).collect()
}

/// The words of the status note while shedding.
pub fn status_note(level: u8, cause: Option<Cause>) -> Option<String> {
    if level == 0 {
        return None;
    }
    let why = cause.map_or("conditions", Cause::words);
    Some(format!("Reducing load because {why}: {} off. Audio is not affected.", shed_names(level).join(", ")))
}

// ---------------------------------------------------------------- the sampler, the gauge, the thresholds

use std::sync::Mutex;
use std::time::{Duration, Instant};

/// How often the computer is read.
const SAMPLE: Duration = Duration::from_secs(2);

/// What the gauge shows: the last reading, the level and why, and whether the computer reports a temperature at all.
#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub reading: Reading,
    pub level: u8,
    pub cause: Option<Cause>,
    /// The computer reports a temperature (thermal zones); false: the guard runs on throttling and battery only.
    pub has_temperature: bool,
    /// The measured clock and the base clock now (MHz), if known.
    pub clock: Option<(u32, u32)>,
    /// Why the temperature is not shown although the computer reports one (the source did not move under load).
    pub temp_note: Option<String>,
    /// Has the sampler read the computer yet?
    pub sampled: bool,
    /// HV-225: when the sampler made this snapshot (the health line gives the reading's age).
    pub at: Option<Instant>,
}

struct Shared {
    th: Thresholds,
    snap: Snapshot,
    started: bool,
}

static SHARED: Mutex<Shared> = Mutex::new(Shared { th: Thresholds { hot_c: 85.0, throttle_secs: 10.0, low_battery_pct: 20, restore_secs: 45.0, restore_c: 82.0, step_secs: 10.0, band_secs: 180.0 }, snap: Snapshot { reading: Reading { cpu_c: None, throttled: false, battery_pct: None, on_ac: true }, level: 0, cause: None, has_temperature: false, clock: None, temp_note: None, sampled: false, at: None }, started: false });

/// The last reading and level, for the gauge and the status note.
pub fn snapshot() -> Snapshot {
    SHARED.lock().map(|s| s.snap.clone()).unwrap_or_default()
}

pub fn thresholds() -> Thresholds {
    SHARED.lock().map(|s| s.th).unwrap_or_default()
}

/// A new limit from Preferences: kept (made sane), saved, and used by the next sample.
pub fn set_thresholds(th: Thresholds) {
    let th = th.sane();
    if let Ok(mut s) = SHARED.lock() {
        s.th = th;
    }
    let _ = std::fs::write(crate::library::data_dir().join(FILE), th_to_text(&th));
}

/// The file the limits are kept in (Harvesta's data folder).
pub const FILE: &str = "heatguard.txt";

pub fn th_to_text(t: &Thresholds) -> String {
    format!("hot_c={}\nthrottle_secs={}\nlow_battery_pct={}\nrestore_secs={}\nrestore_c={}\nstep_secs={}\nband_secs={}\n", t.hot_c, t.throttle_secs, t.low_battery_pct, t.restore_secs, t.restore_c, t.step_secs, t.band_secs)
}

/// Reads the limits back (a missing or damaged line keeps its default); always sane.
pub fn th_from_text(text: &str) -> Thresholds {
    let mut t = Thresholds::default();
    for l in text.lines() {
        let Some((k, v)) = l.split_once('=') else { continue };
        let v = v.trim();
        match k.trim() {
            "hot_c" => t.hot_c = v.parse().unwrap_or(t.hot_c),
            "throttle_secs" => t.throttle_secs = v.parse().unwrap_or(t.throttle_secs),
            "low_battery_pct" => t.low_battery_pct = v.parse().unwrap_or(t.low_battery_pct),
            "restore_secs" => t.restore_secs = v.parse().unwrap_or(t.restore_secs),
            "restore_c" => t.restore_c = v.parse().unwrap_or(t.restore_c),
            "step_secs" => t.step_secs = v.parse().unwrap_or(t.step_secs),
            "band_secs" => t.band_secs = v.parse().unwrap_or(t.band_secs),
            _ => {}
        }
    }
    t.sane()
}

/// The three readings, as Windows gives them now (no vendor software, no administrator rights).
fn read_now(thermal: &mut Option<crate::sys::ThermalQuery>, clockq: &mut Option<crate::sys::ClockQuery>, busy: Option<f32>) -> (Reading, Option<(u32, u32)>) {
    let max = crate::sys::cpu_clocks_mhz().map_or(0, |c| c.2);
    let clock = clockq.as_mut().and_then(|q| q.read_mhz(max));
    let cpu_c = thermal.as_mut().and_then(|t| t.read_c());
    let throttled = clock.is_some_and(|(m, b)| crate::sys::clock_held_back(m, b, busy, cpu_c, thermal_defaults().restore_c));
    let bat = crate::sys::battery();
    let r = Reading { cpu_c, throttled, battery_pct: bat.and_then(|b| b.percent), on_ac: bat.is_none_or(|b| b.ac) };
    (r, clock)
}

/// Starts the sampler once: every 2 s it reads the computer, steps the guard and publishes the level. It never touches audio, a deck
/// or a Windows setting; it only reads, and sets one number the rest of Harvesta looks at.
pub fn start() {
    {
        let Ok(mut s) = SHARED.lock() else { return };
        if s.started {
            return;
        }
        s.started = true;
        if let Ok(text) = std::fs::read_to_string(crate::library::data_dir().join(FILE)) {
            s.th = th_from_text(&text);
        }
    }
    let _ = std::thread::Builder::new().name("heat guard".into()).spawn(|| {
        let mut thermal = crate::sys::ThermalQuery::open();
        let mut guard = HeatGuard::new(thermal_defaults());
        let mut clockq = crate::sys::ClockQuery::open();
        let (mut trust, mut load) = (TempTrust::default(), crate::sys::CpuLoad::default());
        let (t0, mut said_untrusted) = (Instant::now(), false);
        let (mut last_level, mut last_log) = (0u8, Instant::now() - Duration::from_secs(3600));
        let mut hold = Hold::default();
        let (mut hist, mut slope, mut last_pause): (Vec<(f64, f32)>, SlopeState, bool) = (Vec::new(), SlopeState::default(), false);
        loop {
            let busy = load.read();
            let (mut reading, clock) = read_now(&mut thermal, &mut clockq, busy);
            let now = t0.elapsed().as_secs_f64();
            // a temperature that does not move while the processors work is not believed (and the guard runs on throttling and battery)
            reading.cpu_c = trust.filter(now, reading.cpu_c, busy);
            if let (Some(why), false) = (trust.reason(), said_untrusted) {
                said_untrusted = true;
                crate::health::event("heat_guard", &format!("temperature source not trusted: {why}"));
            }
            if let Ok(s) = SHARED.lock() {
                guard.set_thresholds(s.th);
            }
            let level = guard.step(now, &reading);
            publish(level);
            publish_hold(hold.update(reading.cpu_c, level), reading.cpu_c);
            if let Some(c) = reading.cpu_c {
                hist.push((now, c));
                hist.retain(|(t, _)| now - *t <= 12.0);
            }
            let pause = decide(&hist, &mut slope, now);
            publish_slope_pause(pause);
            if pause != last_pause {
                last_pause = pause;
                crate::health::event("heat_slope", &format!("{}: {}", if pause { "pause" } else { "resume" }, hist.last().map_or(String::new(), |(_, c)| format!("{c:.0} C, rise {:.0} C in 5 s", rise(&hist, now).unwrap_or(0.0)))));
            }
            if let Ok(mut s) = SHARED.lock() {
                s.snap = Snapshot { reading, level, cause: guard.cause(), has_temperature: reading.cpu_c.is_some(), clock, temp_note: trust.reason().map(str::to_string), sampled: true, at: Some(Instant::now()) };
            }
            // the log: every change of level, and one line a minute while the gauge could be looked at (the health log is one file per run)
            if level != last_level {
                crate::health::event("heat_guard", &format!("level {last_level} -> {level} ({}): {}", guard.cause().map_or("recovered", Cause::words), describe(&reading, clock)));
                last_level = level;
                last_log = Instant::now();
            } else if last_log.elapsed() >= Duration::from_secs(60) {
                crate::health::event("heat_sample", &describe(&reading, clock));
                last_log = Instant::now();
            }
            std::thread::sleep(SAMPLE);
        }
    });
}

fn thermal_defaults() -> Thresholds {
    thresholds()
}

/// One line of readings for the log and the gauge.
pub fn describe(r: &Reading, clock: Option<(u32, u32)>) -> String {
    let temp = r.cpu_c.map_or("temperature not available".to_string(), |c| format!("{c:.0} C"));
    let clk = clock.map_or(String::new(), |(now, base)| format!(", clock {now} MHz (base {base} MHz)"));
    let bat = match (r.battery_pct, r.on_ac) {
        (Some(p), true) => format!("battery {p} % (plugged in)"),
        (Some(p), false) => format!("battery {p} % (unplugged)"),
        (None, _) => "no battery".to_string(),
    };
    format!("{temp}, {}{clk}, {bat}", if r.throttled { "held back" } else { "not held back" })
}

/// `--heat-readings [n]`: reads the computer n times (default 30), 2 s apart, and says how long each part took, so a slow or stuck
/// counter shows up; written to `%TEMP%\harvesta-heat-readings.txt` too. Nothing is shed or changed: it only reads.
pub fn print_readings(samples: u32, load: bool) {
    let ms = |t: Instant| t.elapsed().as_secs_f64() * 1000.0;
    let mut text = String::new();
    let t = Instant::now();
    let mut thermal = crate::sys::ThermalQuery::open();
    text += &format!("open: {:.1} ms, thermal query opened: {}\n", ms(t), thermal.is_some());
    let (mut worst_thermal, mut worst_total) = (0.0f64, 0.0f64);
    // with --load: every core is kept busy for the whole run (about 2 minutes at 65 samples), so the file shows whether the temperature moves
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let mut workers = Vec::new();
    if load {
        for _ in 0..std::thread::available_parallelism().map_or(2, |n| n.get()) {
            let stop = stop.clone();
            workers.push(std::thread::spawn(move || {
                let mut x = 1u64;
                while !stop.load(Ordering::Relaxed) {
                    for _ in 0..100_000 {
                        x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                    }
                    std::hint::black_box(x);
                }
            }));
        }
        text += &format!("load: {} busy threads for the whole run\n", workers.len());
    }
    let (mut trust, mut cpu) = (TempTrust::default(), crate::sys::CpuLoad::default());
    let mut clockq = crate::sys::ClockQuery::open();
    let (mut tmin, mut tmax, t_run) = (f32::MAX, f32::MIN, Instant::now());
    cpu.read();
    for i in 0..samples.max(1) {
        let t_all = Instant::now();
        let t = Instant::now();
        let temp = thermal.as_mut().and_then(|q| q.read_c());
        let m_thermal = ms(t);
        let t = Instant::now();
        let clocks = crate::sys::cpu_clocks_mhz();
        // the measured clock (Windows' performance counter), not the "current" clock that can echo the limit
        let measured = clockq.as_mut().and_then(|q| q.read_mhz(clocks.map_or(0, |c| c.2)));
        let m_clock = ms(t);
        let t = Instant::now();
        let bat = crate::sys::battery();
        let m_bat = ms(t);
        let total = ms(t_all);
        let busy = cpu.read();
        if let Some(c) = temp {
            tmin = tmin.min(c);
            tmax = tmax.max(c);
        }
        let verdict = trust.filter(t_run.elapsed().as_secs_f64(), temp, busy);
        worst_thermal = worst_thermal.max(m_thermal);
        worst_total = worst_total.max(total);
        let r = Reading { cpu_c: temp, throttled: measured.is_some_and(|(m, b)| crate::sys::clock_held_back(m, b, busy, temp, thermal_defaults().restore_c)), battery_pct: bat.and_then(|b| b.percent), on_ac: bat.is_none_or(|b| b.ac) };
        text += &format!("{:>3}: thermal {m_thermal:.2} ms, clocks {m_clock:.2} ms, battery {m_bat:.2} ms, total {total:.2} ms, busy {} | {}{}\n", i + 1, busy.map_or("?".to_string(), |b| format!("{b:.0} %")), describe(&r, measured) + if measured.is_none() { ", clock not measured" } else { "" }, if verdict.is_none() && temp.is_some() { " | NOT TRUSTED" } else { "" });
        if i + 1 < samples {
            std::thread::sleep(SAMPLE);
        }
    }
    stop.store(true, Ordering::Relaxed);
    for w in workers {
        let _ = w.join();
    }
    text += &format!("worst thermal read {worst_thermal:.2} ms, worst whole sample {worst_total:.2} ms over {} samples\n", samples.max(1));
    if tmin <= tmax {
        text += &format!("temperature moved {:.1} C over the run ({tmin:.0} to {tmax:.0} C); source {}\n", tmax - tmin, trust.reason().map_or("believed so far (or not busy for 2 minutes in a row)".to_string(), |w| format!("NOT TRUSTED: {w}")));
    } else {
        text += "no temperature reported by this computer\n";
    }
    print!("{text}");
    let _ = std::fs::write(std::env::temp_dir().join("harvesta-heat-readings.txt"), &text);
}

/// The gauge, in Devices (its own function: one call there).
pub fn gauge(ui: &mut eframe::egui::Ui) {
    use eframe::egui::{Color32, RichText};
    let s = snapshot();
    // the numbers move every 2 s while the page is open
    ui.ctx().request_repaint_after(Duration::from_secs(2));
    ui.group(|ui| {
        ui.label(RichText::new("Heat and power").strong());
        if !s.sampled {
            ui.label(RichText::new("Reading the computer...").color(Color32::from_gray(150)));
            return;
        }
        let r = s.reading;
        let temp = match r.cpu_c {
            Some(c) => format!("{c:.0} C"),
            None => "temperature not available".to_string(),
        };
        let th = thresholds();
        let warm = r.cpu_c.is_some_and(|c| c >= th.hot_c);
        ui.horizontal(|ui| {
            ui.label("Processor:");
            ui.label(RichText::new(temp).color(if warm { Color32::from_rgb(235, 90, 70) } else { Color32::WHITE }));
            ui.label(RichText::new(if r.throttled { "held back by Windows" } else { "full speed" }).color(if r.throttled { Color32::from_rgb(235, 175, 50) } else { Color32::from_rgb(120, 200, 80) }));
        });
        if let Some((limit, max)) = s.clock {
            ui.label(RichText::new(format!("Processor clock: {limit} MHz (base {max} MHz)")).small().color(Color32::from_gray(150)));
        }
        ui.label(match (r.battery_pct, r.on_ac) {
            (Some(p), true) => format!("Battery: {p} %, plugged in"),
            (Some(p), false) => format!("Battery: {p} %, on battery"),
            (None, _) => "No battery".to_string(),
        });
        match status_note(s.level, s.cause) {
            Some(n) => ui.label(RichText::new(n).color(Color32::from_rgb(235, 175, 50))),
            None => ui.label(RichText::new("Nothing is reduced.").color(Color32::from_gray(150))),
        };
        if let Some(why) = &s.temp_note {
            ui.label(RichText::new(format!("Temperature not trusted: {why}. Harvesta watches the clock and the battery.")).small().color(Color32::from_gray(140)));
        } else if !s.has_temperature {
            ui.label(RichText::new("This computer does not report a temperature: Harvesta watches the clock and the battery.").small().color(Color32::from_gray(140)));
        }
    });
}

/// The ranges of the limits in Preferences (unchanged by HV-265; the sliders and the tests use these).
pub const RANGE_HOT_C: (f64, f64) = (60.0, 105.0);
pub const RANGE_THROTTLE_SECS: (f64, f64) = (1.0, 120.0);
pub const RANGE_LOW_BATTERY_PCT: (f64, f64) = (5.0, 50.0);
pub const RANGE_RESTORE_SECS: (f64, f64) = (5.0, 600.0);
pub const RANGE_RESTORE_C: (f64, f64) = (40.0, 102.0);
pub const RANGE_BAND_SECS: (f64, f64) = (30.0, 3600.0);

/// What the guard does, in plain words (the line over its rows).
pub const PREFS_ABOUT: &str = "When the processor is hot, held back, or the battery is low, Harvesta switches off optional work, one thing at a time: waveform detail, animation, background analysis, background stem separation. Audio and a deck's own stems are never reduced. It comes back when conditions recover.";

/// The limits, in Preferences > Global Settings (one block, one call there). HV-265: drawn like the pages around it (a panel with
/// rows and sliders with value boxes); the limits, their ranges and the stored `Thresholds` are unchanged.
pub fn prefs_block(ui: &mut eframe::egui::Ui) {
    use crate::ui_settings::{hint, row, tk_slider};
    let mut th = thresholds();
    let before = th;
    if crate::prefs_tidy::panel(ui, "Heat and power guard", true) {
        hint(ui, PREFS_ABOUT);
        let slider = |ui: &mut eframe::egui::Ui, v: &mut f64, (lo, hi): (f64, f64), step: f64, unit: &'static str, tip: &str| -> bool {
            tk_slider(ui, v, lo, hi, step, false, move |x| format!("{x:.0}{unit}"), true).on_hover_text(tip).changed()
        };
        row(ui, "Reduce at", |ui| {
            let mut v = th.hot_c as f64;
            if slider(ui, &mut v, RANGE_HOT_C, 1.0, " C", "Optional work is switched off when the processor reaches this temperature.") {
                th.hot_c = v as f32;
            }
        });
        row(ui, "Or when held back for", |ui| {
            let mut v = th.throttle_secs;
            if slider(ui, &mut v, RANGE_THROTTLE_SECS, 1.0, " s", "...or when the processor has been slowed down by the system for this long in a row.") {
                th.throttle_secs = v;
            }
        });
        row(ui, "Or on battery under", |ui| {
            let mut v = th.low_battery_pct as f64;
            if slider(ui, &mut v, RANGE_LOW_BATTERY_PCT, 1.0, " %", "...or when the laptop runs on its battery and the charge is under this.") {
                th.low_battery_pct = v as u8;
            }
        });
        row(ui, "Bring it back after", |ui| {
            let mut v = th.restore_secs;
            if slider(ui, &mut v, RANGE_RESTORE_SECS, 5.0, " s", "Switched-off work comes back after the processor has stayed below the temperature under for this long.") {
                th.restore_secs = v;
            }
        });
        row(ui, "Below", |ui| {
            let mut v = th.restore_c as f64;
            if slider(ui, &mut v, RANGE_RESTORE_C, 1.0, " C", "The temperature the processor must stay under for the work to come back.") {
                th.restore_c = v as f32;
            }
        });
        row(ui, "Give one back after", |ui| {
            let mut v = th.band_secs;
            if slider(ui, &mut v, RANGE_BAND_SECS, 10.0, " s", "Between the two temperatures, one switched-off thing comes back after the heat has been steady or falling for this long.") {
                th.band_secs = v;
            }
        });
        row(ui, "", |ui| {
            if ui.button("Defaults").on_hover_text("Puts the limits back to their original values.").clicked() {
                th = Thresholds::default();
            }
        });
    }
    if th != before {
        set_thresholds(th);
    }
}

/// The status note over the decks while something is reduced (its own function: one call in app.rs).
pub fn banner(ctx: &eframe::egui::Context) {
    use eframe::egui;
    let s = snapshot();
    let Some(note) = status_note(s.level, s.cause) else { return };
    egui::Area::new(egui::Id::unique("heat_guard_note")).order(egui::Order::Foreground).anchor(egui::Align2::CENTER_TOP, [0.0, 132.0]).interactable(false).show(ctx, |ui| {
        egui::Frame::new().fill(egui::Color32::from_rgb(150, 90, 20)).corner_radius(3.0).inner_margin(egui::Margin::symmetric(14, 7)).show(ui, |ui| {
            ui.label(egui::RichText::new(note).color(egui::Color32::WHITE).size(14.0));
        });
    });
}

/// Applies what is shed to egui itself: with animation shed, nothing eases (egui's own scroll and fade times go to zero).
pub fn apply_to_egui(ctx: &eframe::egui::Context) {
    let want = if is_shed(Shed::Animation) { 0.0 } else { 1.0 / 12.0 };
    if (ctx.global_style().animation_time - want).abs() > f32::EPSILON {
        ctx.global_style_mut(|s| s.animation_time = want);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cool() -> Reading {
        Reading { cpu_c: Some(60.0), throttled: false, battery_pct: Some(80), on_ac: true }
    }

    fn hot() -> Reading {
        Reading { cpu_c: Some(90.0), ..cool() }
    }

    /// Feeds `r` once a second from `t0` for `secs` seconds; returns the level at the end and the time.
    fn run(g: &mut HeatGuard, t0: f64, secs: u32, r: Reading) -> (u8, f64) {
        let mut lv = g.level();
        for k in 0..=secs {
            lv = g.step(t0 + k as f64, &r);
        }
        (lv, t0 + secs as f64)
    }

    #[test]
    fn audio_is_never_a_shed_level_and_the_order_is_the_one_set() {
        assert_eq!(ORDER.map(Shed::name), ["waveform detail", "animation", "background analysis", "background stem separation", "stem preview in the browser"]);
        assert_eq!(ORDER.map(|s| s as u8), [1, 2, 3, 4, 5]);
        // nothing in the list names audio, a deck, the mixer, the recorder or a Stem Deck's live separation
        for s in ORDER {
            let n = s.name();
            assert!(!n.contains("audio") && !n.contains("deck") && !n.contains("mixer") && !n.contains("record") && !n.contains("live"), "{n}");
        }
        // the status note names only what is really shed (the browser has no stem preview, so level 5 names nothing more than level 4)
        let note = status_note(5, Some(Cause::Heat)).unwrap();
        assert!(note.contains("Audio is not affected") && !note.contains("stem preview"), "{note}");
        assert_eq!(shed_names(5), shed_names(4));
        assert_eq!(status_note(1, Some(Cause::Heat)).unwrap(), "Reducing load because the processor is hot: waveform detail off. Audio is not affected.");
        assert!(status_note(3, Some(Cause::Heat)).unwrap().contains("waveform detail, animation, background analysis off"));
        assert!(!note.to_lowercase().contains("live"), "{note}");
    }

    #[test]
    fn heat_sheds_one_level_per_step_in_order_up_to_the_last() {
        let mut g = HeatGuard::new(Thresholds::default());
        let mut seen = vec![];
        for k in 0..60 {
            let lv = g.step(k as f64, &hot());
            if seen.last() != Some(&lv) {
                seen.push(lv);
            }
        }
        assert_eq!(seen, vec![0, 1, 2, 3, 4, 5], "one more level every 10 s once 85 C has lasted 10 s, never skipping, never past the last");
        assert_eq!(g.level(), 5);
        assert_eq!(g.cause(), Some(Cause::Heat));
        // the first level comes after 10 s in a row at 85 C or more, the next only after the step time
        let mut g = HeatGuard::new(Thresholds::default());
        assert_eq!(g.step(0.0, &hot()), 0);
        assert_eq!(g.step(9.0, &hot()), 0);
        assert_eq!(g.step(10.0, &hot()), 1);
        assert_eq!(g.step(15.0, &hot()), 1);
        assert_eq!(g.step(20.0, &hot()), 2);
    }

    #[test]
    fn a_single_hot_reading_sheds_nothing_and_a_spike_that_cools_restores_what_it_shed() {
        // one reading at 86 C in a minute of 79 C
        let mut g = HeatGuard::new(Thresholds::default());
        let mut top = 0;
        for k in 0..120 {
            let c = if k == 30 { 86.0 } else { 79.0 };
            top = top.max(g.step(k as f64, &Reading { cpu_c: Some(c), ..cool() }));
        }
        assert_eq!(top, 0, "a single 86 C reading sheds nothing");
        // a 20 s spike to 86 C (readings at 0..19 s), then 79 C: it sheds one level (at 10 s)
        let mut g = HeatGuard::new(Thresholds::default());
        for k in 0..20 {
            g.step(k as f64, &Reading { cpu_c: Some(86.0), ..cool() });
        }
        assert_eq!(g.level(), 1, "86 C for 20 s sheds one level");
        // then 79 C: under the restore line (82) for 45 s gives that level back, and not before
        let mut back = None;
        for k in 20..200 {
            if g.step(k as f64, &Reading { cpu_c: Some(79.0), ..cool() }) == 0 && back.is_none() {
                back = Some(k);
            }
        }
        assert_eq!(back, Some(20 + 45), "45 s after falling under 82 C");
    }

    #[test]
    fn a_steady_83_c_after_a_spike_gives_back_one_level_per_three_minutes() {
        let mut g = HeatGuard::new(Thresholds::default());
        for k in 0..60 {
            g.step(k as f64, &hot());
        }
        assert_eq!(g.level(), 5);
        let steady = Reading { cpu_c: Some(83.0), ..cool() };
        let mut back = vec![];
        for k in 60..=520 {
            let lv = g.step(k as f64, &steady);
            if back.last().map(|(l, _): &(u8, i32)| l) != Some(&lv) {
                back.push((lv, k as i32));
            }
        }
        assert_eq!(back, vec![(5, 60), (4, 240), (3, 420)], "in the 82-84 C band one level per 180 s");
    }

    #[test]
    fn below_the_limit_nothing_is_shed() {
        let mut g = HeatGuard::new(Thresholds::default());
        let (lv, _) = run(&mut g, 0.0, 300, Reading { cpu_c: Some(84.9), ..cool() });
        assert_eq!(lv, 0);
        assert_eq!(g.cause(), None);
        // no reading at all and no pressure: nothing either
        let (lv, _) = run(&mut g, 400.0, 100, Reading { cpu_c: None, ..cool() });
        assert_eq!(lv, 0);
    }

    #[test]
    fn throttling_counts_only_after_ten_seconds_in_a_row() {
        let mut g = HeatGuard::new(Thresholds::default());
        let held = Reading { throttled: true, ..cool() };
        for k in 0..10 {
            assert_eq!(g.step(k as f64, &held), 0, "second {k}");
        }
        assert_eq!(g.step(10.0, &held), 1, "10 s in a row");
        assert_eq!(g.cause(), Some(Cause::Throttling));
        // a break in the throttling starts the count again
        let mut g = HeatGuard::new(Thresholds::default());
        for k in 0..9 {
            g.step(k as f64, &held);
        }
        g.step(9.0, &cool());
        for k in 10..19 {
            assert_eq!(g.step(k as f64, &held), 0, "second {k}");
        }
    }

    #[test]
    fn a_low_battery_unplugged_sheds_and_plugging_in_restores_at_once() {
        let mut g = HeatGuard::new(Thresholds::default());
        let low = Reading { battery_pct: Some(19), on_ac: false, ..cool() };
        assert_eq!(g.step(0.0, &low), 1);
        assert_eq!(g.cause(), Some(Cause::Battery));
        // exactly 20 % is not low
        let mut g2 = HeatGuard::new(Thresholds::default());
        assert_eq!(run(&mut g2, 0.0, 30, Reading { battery_pct: Some(20), on_ac: false, ..cool() }).0, 0);
        // plugged in: the levels come back one per step, no minute to wait (the cause was the battery only)
        let plugged = Reading { on_ac: true, ..low };
        let mut lv = vec![];
        for k in 1..40 {
            lv.push(g.step(k as f64, &plugged));
        }
        assert_eq!(*lv.last().unwrap(), 0, "{lv:?}");
        assert!(lv.iter().position(|l| *l == 0).unwrap() <= 11, "back within one step time (10 s): {lv:?}");
        // a desktop with no battery is never "low"
        let mut g3 = HeatGuard::new(Thresholds::default());
        assert_eq!(run(&mut g3, 0.0, 30, Reading { battery_pct: None, on_ac: false, ..cool() }).0, 0);
    }

    #[test]
    fn it_restores_after_a_cool_spell_one_level_at_a_time_and_holds_in_between() {
        let mut g = HeatGuard::new(Thresholds::default());
        let (lv, t) = run(&mut g, 0.0, 60, hot());
        assert_eq!(lv, 5);
        // 83 C: below the shed limit, above the restore one (82): held for a while
        let warm = Reading { cpu_c: Some(83.0), ..cool() };
        let (lv, t) = run(&mut g, t + 1.0, 120, warm);
        assert_eq!(lv, 5, "held between 82 and 85 for a while (D2 gives one back after 3 minutes)");
        // cool: nothing comes back for the first 45 s ...
        let t0 = t + 1.0;
        let mut levels = vec![];
        for k in 0..=44 {
            levels.push(g.step(t0 + k as f64, &cool()));
        }
        assert!(levels.iter().all(|l| *l == 5), "still all shed before a cool spell of 45 s: {levels:?}");
        // ... then the first level, and one more every 30 s
        let mut back = vec![];
        for k in 45..260 {
            let lv = g.step(t0 + k as f64, &cool());
            if back.last().map(|(l, _)| l) != Some(&lv) {
                back.push((lv, k));
            }
        }
        assert_eq!(back, vec![(4, 45), (3, 75), (2, 105), (1, 135), (0, 165)], "restored in the reverse order: the first at 45 s, then one per 30 s");
        assert_eq!(g.cause(), None);
    }

    #[test]
    fn the_idle_plateau_of_the_yoga_gives_everything_back_after_a_hot_spell() {
        // the 18 Nov run: hot under load, then 72 to 76 C at idle; that must restore (the old 75 C line never completed a cool minute)
        let mut g = HeatGuard::new(Thresholds::default());
        run(&mut g, 0.0, 60, hot());
        assert!(g.level() >= 4);
        let mut lv = g.level();
        for k in 0..400 {
            let c = [72.0, 74.0, 76.0, 75.0, 73.0][k % 5];
            lv = g.step(100.0 + k as f64, &Reading { cpu_c: Some(c), ..cool() });
        }
        assert_eq!(lv, 0);
        // a single 83 C reading in the cool spell starts the 45 s again
        let mut g = HeatGuard::new(Thresholds::default());
        run(&mut g, 0.0, 60, hot());
        for k in 0..40 {
            g.step(100.0 + k as f64, &cool());
        }
        g.step(140.0, &Reading { cpu_c: Some(83.0), ..cool() });
        let mut first_back = None;
        for k in 141..300 {
            if g.step(k as f64, &cool()) < 5 && first_back.is_none() {
                first_back = Some(k);
            }
        }
        assert_eq!(first_back, Some(186), "45 s after the 83 C reading (141 + 45)");
    }

    #[test]
    fn in_the_band_a_level_is_not_held_forever_and_a_reading_at_the_limit_sheds_again() {
        let mut g = HeatGuard::new(Thresholds::default());
        run(&mut g, 0.0, 60, hot());
        assert_eq!(g.level(), 5);
        // a steady 83 C: one level back per 3 minutes
        let steady = Reading { cpu_c: Some(83.0), ..cool() };
        let mut back = vec![];
        for k in 61..=520 {
            let lv = g.step(k as f64, &steady);
            if back.last().map(|(l, _)| l) != Some(&lv) {
                back.push((lv, k));
            }
        }
        assert_eq!(back, vec![(5, 61), (4, 241), (3, 421)], "one level per 180 s");
        // 85 C for 10 s sheds again through the up rule
        let mut lv = 0;
        for k in 521..=531 {
            lv = g.step(k as f64, &Reading { cpu_c: Some(85.0), ..cool() });
        }
        assert_eq!(lv, 4);
        // a temperature that keeps rising in the band gives nothing back
        let mut g = HeatGuard::new(Thresholds::default());
        run(&mut g, 0.0, 60, hot());
        for k in 0..175 {
            let c = 82.0 + k as f32 / 60.0;
            assert_eq!(g.step(100.0 + k as f64, &Reading { cpu_c: Some(c), ..cool() }), 5, "second {k}");
        }
        // a falling one does (the wait counts from when it came into the band)
        let mut g = HeatGuard::new(Thresholds::default());
        run(&mut g, 0.0, 60, hot());
        let mut lv = 5;
        for k in 0..200 {
            lv = g.step(100.0 + k as f64, &Reading { cpu_c: Some(84.9 - k as f32 / 100.0), ..cool() });
        }
        assert_eq!(lv, 4);
    }

    #[test]
    fn a_temperature_already_falling_after_a_step_holds_the_next_level() {
        let mut g = HeatGuard::new(Thresholds::default());
        assert_eq!(g.step(0.0, &Reading { cpu_c: Some(97.0), ..cool() }), 0);
        assert_eq!(g.step(10.0, &Reading { cpu_c: Some(97.0), ..cool() }), 1, "the first level after 10 s in a row");
        // 10 s later it is 92 C: still over 85 but 5 C lower than at the step: that step is working, no new level
        assert_eq!(g.step(20.0, &Reading { cpu_c: Some(92.0), ..cool() }), 1);
        assert_eq!(g.step(30.0, &Reading { cpu_c: Some(95.5), ..cool() }), 2, "not falling any more");
        // one level per 10 s, never faster
        assert_eq!(g.step(35.0, &Reading { cpu_c: Some(97.0), ..cool() }), 2);
        assert_eq!(g.step(40.0, &Reading { cpu_c: Some(97.0), ..cool() }), 3);
    }

    #[test]
    fn a_reading_that_bounces_around_the_limit_does_not_flap() {
        let mut g = HeatGuard::new(Thresholds::default());
        let mut changes = 0;
        let mut last = 0;
        for k in 0..600 {
            // 84 and 86 C alternating every second: never 10 s in a row at 85 C or more
            let c = if k % 2 == 0 { 86.0 } else { 84.0 };
            let lv = g.step(k as f64, &Reading { cpu_c: Some(c), ..cool() });
            if lv != last {
                changes += 1;
                last = lv;
            }
        }
        assert_eq!((last, changes), (0, 0), "85 C never lasts 10 s in a row, so nothing is shed");
    }

    #[test]
    fn with_no_temperature_it_still_runs_on_throttling_and_battery() {
        let mut g = HeatGuard::new(Thresholds::default());
        let held = Reading { cpu_c: None, throttled: true, ..cool() };
        assert_eq!(run(&mut g, 0.0, 12, held).0, 1, "throttling alone sheds");
        // it restores after a cool minute with no temperature (not held back, battery fine)
        let (lv, _) = run(&mut g, 13.0, 90, Reading { cpu_c: None, ..cool() });
        assert_eq!(lv, 0);
    }

    #[test]
    fn the_thresholds_are_editable_and_a_silly_value_is_made_sane() {
        let mut g = HeatGuard::new(Thresholds { hot_c: 70.0, ..Thresholds::default() });
        assert_eq!(g.step(0.0, &Reading { cpu_c: Some(72.0), ..cool() }), 0);
        assert_eq!(g.step(10.0, &Reading { cpu_c: Some(72.0), ..cool() }), 1, "10 s at the (edited) limit sheds");
        // a restore temperature above the shed one would never restore: it is pulled under it
        let t = Thresholds { hot_c: 80.0, restore_c: 95.0, ..Thresholds::default() }.sane();
        assert!(t.restore_c < t.hot_c);
        // nonsense (NaN, zero, huge) becomes the default or a clamp
        let t = Thresholds { hot_c: f32::NAN, throttle_secs: 0.0, restore_secs: f64::NAN, step_secs: -1.0, low_battery_pct: 200, restore_c: f32::INFINITY, band_secs: 0.0 }.sane();
        assert_eq!(t.hot_c, 85.0);
        assert!(t.throttle_secs >= 1.0 && t.restore_secs >= 5.0 && t.step_secs >= 1.0 && t.low_battery_pct <= 50 && t.restore_c < t.hot_c);
        g.set_thresholds(Thresholds { hot_c: 90.0, ..Thresholds::default() });
        assert_eq!(g.thresholds().hot_c, 90.0);
    }

    #[test]
    fn the_published_level_says_which_work_is_shed() {
        publish(0);
        assert!(!is_shed(Shed::WaveformDetail));
        publish(3);
        assert!(is_shed(Shed::WaveformDetail) && is_shed(Shed::Animation) && is_shed(Shed::BackgroundAnalysis));
        assert!(!is_shed(Shed::StemSeparation) && !is_shed(Shed::StemPreview));
        publish(5);
        assert!(is_shed(Shed::StemPreview));
        publish(200);
        assert_eq!(shed_level(), 5, "never beyond the last level");
        publish(0);
        assert_eq!(shed_names(2), vec!["waveform detail", "animation"]);
        assert!(status_note(0, None).is_none());
    }

    /// A loaded Stem Deck's live separation is not one of the shed levels, whatever the level: nothing in this module can stop it.
    #[test]
    fn a_stem_decks_live_separation_is_not_a_shed_level_even_at_the_last_one() {
        publish(5);
        // the only stem levels are the background separation (4) and the browser's audition (5): both named so
        let stem: Vec<&str> = ORDER.iter().map(|s| s.name()).filter(|n| n.contains("stem")).collect();
        assert_eq!(stem, vec!["background stem separation", "stem preview in the browser"]);
        assert!(!status_note(5, Some(Cause::Heat)).unwrap().contains("Stem Deck"));
        // the module has no way to name or pause a deck: no deck, engine or audio item is imported or referred to
        let src = include_str!("heatguard.rs");
        let code = src.split("#[cfg(test)]").next().unwrap();
        for bad in ["crate::engine", "crate::audio", "crate::rt", "crate::livestems", "crate::stemdeck"] {
            assert!(!code.contains(bad), "heatguard.rs must not reach into {bad}");
        }
        publish(0);
    }

    #[test]
    fn the_limits_round_trip_through_their_file_and_a_damaged_file_gets_defaults() {
        let t = Thresholds { hot_c: 82.0, throttle_secs: 15.0, low_battery_pct: 25, restore_secs: 90.0, restore_c: 70.0, step_secs: 3.0, band_secs: 240.0 };
        assert_eq!(th_from_text(&th_to_text(&t)), t);
        assert_eq!(th_from_text(""), Thresholds::default());
        assert_eq!(th_from_text("hot_c=abc\nrestore_c=\nnonsense\nlow_battery_pct=7"), Thresholds { low_battery_pct: 7, ..Thresholds::default() });
        // a file that would make it misbehave is made sane on the way in
        assert!(th_from_text("hot_c=70\nrestore_c=90").restore_c < 70.0);
    }

    #[test]
    fn the_readings_say_what_they_are_in_plain_words() {
        let r = Reading { cpu_c: Some(71.4), throttled: true, battery_pct: Some(40), on_ac: false };
        let d = describe(&r, Some((2400, 3600)));
        assert!(d.contains("71 C") && d.contains("held back") && d.contains("clock 2400 MHz (base 3600 MHz)") && d.contains("battery 40 % (unplugged)"), "{d}");
        let d = describe(&Reading { cpu_c: None, ..cool() }, None);
        assert!(d.contains("temperature not available") && d.contains("plugged in"), "{d}");
    }

    #[test]
    fn the_measured_clock_is_the_performance_share_of_the_base_clock() {
        assert_eq!(crate::sys::clock_from_performance(100.0, 1992.0), Some(1992));
        assert_eq!(crate::sys::clock_from_performance(50.0, 2000.0), Some(1000));
        assert_eq!(crate::sys::clock_from_performance(120.0, 2000.0), Some(2400), "turbo is above the base clock");
        assert!(crate::sys::clock_from_performance(0.0, 2000.0).is_none() && crate::sys::clock_from_performance(f64::NAN, 2000.0).is_none());
        assert!(crate::sys::clock_from_performance(80.0, 0.0).is_none(), "no base clock: no reading");
    }

    #[test]
    fn held_back_is_judged_from_the_measured_clock_under_load_below_the_base_clock() {
        use crate::sys::clock_held_back as hb;
        // the Yoga: base 1992, measured 2847 at 97 C under load: turbo, not held back; at idle 3393 MHz: not held back
        assert!(!hb(2847, 1992, Some(100.0), Some(97.0), 78.0));
        assert!(!hb(3393, 1992, Some(2.0), Some(60.0), 78.0));
        // working hard (90 %) and hot, but running at 1500 of a 1992 base: held back
        assert!(hb(1500, 1992, Some(90.0), Some(95.0), 78.0));
        // within 10 % under the base clock is not held back
        assert!(!hb(1850, 1992, Some(90.0), Some(95.0), 78.0));
        // idle with a low clock is power saving, not heat
        assert!(!hb(800, 1992, Some(3.0), Some(95.0), 78.0));
        // a cool computer with a capped power plan is the user's setting
        assert!(!hb(1000, 1992, Some(100.0), Some(60.0), 78.0));
        // temperature unknown: the clock alone counts
        assert!(hb(1000, 1992, Some(100.0), None, 78.0));
        // unknown numbers: not held back
        assert!(!hb(0, 1992, Some(100.0), None, 78.0) && !hb(1000, 0, Some(100.0), None, 78.0) && !hb(1000, 1992, None, None, 78.0));
    }

    /// On the computer it runs on: what Windows really says (prints it; only when HARVESTA_REAL_READINGS is set). Not part of the normal suite: a computer may have no thermal zones.
    #[test]
    fn the_real_readings_of_this_computer() {
        if std::env::var_os("HARVESTA_REAL_READINGS").is_none() {
            return;
        }
        let mut q = crate::sys::ThermalQuery::open();
        let (r, clock) = read_now(&mut q, &mut crate::sys::ClockQuery::open(), None);
        let text = format!("THERMAL query opened: {}\nREADING: {}\n", q.is_some(), describe(&r, clock));
        println!("{text}");
        let _ = std::fs::write(std::env::temp_dir().join("hv139-real-readings.txt"), text);
        if let Some(c) = r.cpu_c {
            assert!(crate::sys::kelvin_is_believable(c), "{c}");
        }
        let _ = clock;
    }

    /// Feeds `trust` once a second for `secs` seconds from `t0` (temperature by `temp`, busy by `busy`); returns the last answer.
    fn feed(trust: &mut TempTrust, t0: f64, secs: u32, temp: impl Fn(u32) -> Option<f32>, busy: f32) -> Option<f32> {
        let mut last = None;
        for k in 0..=secs {
            last = trust.filter(t0 + k as f64, temp(k), Some(busy));
        }
        last
    }

    #[test]
    fn a_temperature_that_does_not_move_while_the_processors_work_is_not_believed() {
        let mut tr = TempTrust::default();
        // 100 % busy and a flat 20 C: believed for the first two minutes, then marked unavailable
        for k in 0..120 {
            assert_eq!(tr.filter(k as f64, Some(20.0), Some(100.0)), Some(20.0), "second {k}");
        }
        assert_eq!(tr.filter(120.0, Some(20.0), Some(100.0)), None);
        assert!(tr.reason().unwrap().contains("moved only 0.0 C") && tr.reason().unwrap().contains("not a processor temperature"), "{:?}", tr.reason());
        // for the rest of the session: even a later reading that moves is not used, and idling does not bring it back
        assert_eq!(tr.filter(130.0, Some(55.0), Some(100.0)), None);
        assert_eq!(tr.filter(500.0, Some(30.0), Some(2.0)), None);
    }

    #[test]
    fn a_temperature_that_rises_under_load_is_believed() {
        let mut tr = TempTrust::default();
        let last = feed(&mut tr, 0.0, 200, |k| Some(40.0 + k as f32 * 0.1), 95.0);
        assert!(last.is_some() && tr.reason().is_none(), "{:?}", tr.reason());
        // a small but real rise (2 C or more) is enough
        let mut tr = TempTrust::default();
        assert!(feed(&mut tr, 0.0, 130, |k| Some(50.0 + if k > 60 { 2.0 } else { 0.0 }), 90.0).is_some());
        // a flat source on an idle computer is not judged: nobody asked it to move
        let mut tr = TempTrust::default();
        assert!(feed(&mut tr, 0.0, 1000, |_| Some(20.0), 5.0).is_some() && tr.reason().is_none());
    }

    #[test]
    fn busy_time_must_be_two_minutes_in_a_row_and_a_break_starts_it_again() {
        let mut tr = TempTrust::default();
        feed(&mut tr, 0.0, 100, |_| Some(20.0), 100.0);
        // the load stops for a moment: the window starts again
        tr.filter(101.0, Some(20.0), Some(10.0));
        let last = feed(&mut tr, 102.0, 100, |_| Some(20.0), 100.0);
        assert!(last.is_some() && tr.reason().is_none(), "only 100 s since the break");
        // an unknown load does not count as busy
        let mut tr = TempTrust::default();
        for k in 0..400 {
            assert!(tr.filter(k as f64, Some(20.0), None).is_some());
        }
        assert!(tr.reason().is_none());
        // no temperature at all: nothing to judge
        let mut tr = TempTrust::default();
        assert_eq!(feed(&mut tr, 0.0, 300, |_| None, 100.0), None);
        assert!(tr.reason().is_none());
    }

    #[test]
    fn with_an_unbelieved_temperature_the_guard_runs_on_throttling_and_battery_and_never_on_that_figure() {
        let mut tr = TempTrust::default();
        let mut g = HeatGuard::new(Thresholds::default());
        // a stuck source that reads 95 C (above the limit) while the processors are busy: after two minutes it is dropped, and the level it caused ends
        let mut max_level = 0;
        for k in 0..=300u32 {
            let c = tr.filter(k as f64, Some(95.0), Some(100.0));
            let lv = g.step(k as f64, &Reading { cpu_c: c, ..cool() });
            if k < 120 {
                max_level = max_level.max(lv);
            }
        }
        assert!(tr.reason().is_some());
        assert!(max_level >= 1, "while it was believed a hot reading sheds");
        // with the figure gone nothing is pushing any more: it is restored after the cool minute
        assert_eq!(g.level(), 0, "restored once the stuck source is no longer used");
        // throttling still carries the guard
        let held = Reading { cpu_c: None, throttled: true, ..cool() };
        let mut g = HeatGuard::new(Thresholds::default());
        assert_eq!(run(&mut g, 0.0, 12, held).0, 1);
    }

    #[test]
    fn the_busy_percentage_is_worked_out_from_the_times() {
        assert_eq!(crate::sys::busy_percent(0, 100, 0), 100.0);
        assert_eq!(crate::sys::busy_percent(100, 100, 0), 0.0);
        assert!((crate::sys::busy_percent(25, 100, 0) - 75.0).abs() < 0.01);
        assert_eq!(crate::sys::busy_percent(0, 0, 0), 0.0);
        // idle time is part of kernel time: more idle than total clamps at 0
        assert_eq!(crate::sys::busy_percent(500, 100, 0), 0.0);
    }

    /// The flags that only print and exit are handled before any look at the file name: an exe called "...Setup..." given one of them
    /// must never reach the setup wizard (a Yoga run opened it once).
    #[test]
    fn the_print_and_exit_flags_come_before_the_setup_detection_whatever_the_file_is_called() {
        let main = include_str!("main.rs");
        let setup_at = main.find("install::is_setup(&args)").expect("main.rs still decides on the setup by name");
        for flag in ["\"--heat-readings\"", "\"--build-info\""] {
            let at = main.find(flag).unwrap_or_else(|| panic!("main.rs handles {flag}"));
            assert!(at < setup_at, "{flag} must be handled before the setup is detected by name");
        }
        // and they return: nothing after them runs
        let after_heat = &main[main.find("\"--heat-readings\"").unwrap()..];
        assert!(after_heat.lines().take(5).any(|l| l.contains("return Ok(())")), "--heat-readings returns at once");
    }

    #[test]
    fn each_level_reaches_its_consumer_and_the_banner_names_only_what_is_shed() {
        for (level, light, analysis, separation) in [(0u8, false, false, false), (1, true, false, false), (2, true, false, false), (3, true, true, false), (4, true, true, true), (5, true, true, true)] {
            publish(level);
            assert_eq!(crate::frameprof::detail_light(), light, "waveform detail at level {level}");
            assert_eq!(is_shed(Shed::BackgroundAnalysis), analysis, "analysis at level {level}");
            assert_eq!(!crate::stemjobs::heat_allows(false), separation, "a library song at level {level}");
            assert!(crate::stemjobs::heat_allows(true), "a song the user asked for is never held by the level ({level})");
        }
        let words: Vec<usize> = (0..=5u8).map(|l| status_note(l, Some(Cause::Heat)).map_or(0, |n| n.matches(',').count() + 1)).collect();
        assert!(words[1] < words[2] && words[3] < words[4] && words[4] == words[5]);
        publish(0);
    }

    #[test]
    fn the_hold_comes_on_at_85_or_level_3_and_goes_under_83_with_the_level_under_3() {
        let mut h = Hold::default();
        assert!(!h.update(Some(84.9), 0), "under the line");
        assert!(h.update(Some(85.0), 0), "on at 85 at once");
        assert!(h.update(Some(84.0), 0) && h.update(Some(83.0), 0), "between the lines it stays held (no flapping)");
        assert!(h.update(Some(70.0), 3), "level 3 holds whatever the temperature");
        assert!(!h.update(Some(82.9), 2), "released under 83 with the level under 3");
        assert!(!h.update(Some(84.0), 0), "and 84 alone does not bring it back");
        assert!(h.update(None, 4), "no temperature at level 4: still held");
        assert!(!h.update(None, 0));
        publish_hold(true, Some(88.4));
        assert!(hold_heavy());
        assert_eq!(hold_temp(), Some(88));
        publish_hold(false, None);
        assert!(!hold_heavy() && hold_temp().is_none());
    }

    fn series(v: &[(f64, f32)], st: &mut SlopeState) -> Vec<bool> {
        let mut hist: Vec<(f64, f32)> = Vec::new();
        v.iter()
            .map(|&(t, c)| {
                hist.push((t, c));
                hist.retain(|(x, _)| t - *x <= 12.0);
                decide(&hist, st, t)
            })
            .collect()
    }

    #[test]
    fn a_rise_of_five_degrees_in_five_seconds_pauses_flat_and_falling_do_not() {
        // the hv139i14 start, every 2 s: 79 C steady, then 81, 84, 90, 96 in 9 s
        let mut st = SlopeState::default();
        let run = series(&[(0.0, 79.0), (2.0, 79.0), (4.0, 79.0), (6.0, 79.0), (8.0, 79.0), (10.0, 81.0), (12.0, 84.0), (14.0, 90.0), (16.0, 96.0)], &mut st);
        assert_eq!(run, vec![false, false, false, false, false, false, true, true, true], "79 to 84 in 4 s is a rise of 5 C: it pauses at 84 C, 12 C before the 96 peak");
        let mut st = SlopeState::default();
        assert!(series(&[(0.0, 79.0), (2.0, 78.0), (4.0, 78.0), (6.0, 77.0), (8.0, 77.0), (10.0, 76.0)], &mut st).iter().all(|p| !p), "flat and falling never pause");
        let mut st = SlopeState::default();
        assert!(series(&[(0.0, 76.0), (2.0, 77.0), (4.0, 78.0), (6.0, 79.0), (8.0, 80.0), (10.0, 81.0)], &mut st).iter().all(|p| !p), "a slow climb of 1 C per 2 s (4 C in 5 s) is not the slope rule's");
        assert_eq!(rise(&[(0.0, 80.0)], 0.0), None, "one reading has no slope");
    }

    #[test]
    fn a_pause_lasts_at_least_six_seconds_resumes_when_flat_or_falling_and_ends_after_thirty() {
        let mut st = SlopeState::default();
        let mut v: Vec<(f64, f32)> = vec![(0.0, 75.0), (2.0, 75.0), (4.0, 80.0)];
        let mut p = series(&v, &mut st);
        assert!(p[2]);
        // 85 C flat from here: 2 s later still paused (minimum 6 s), after 6 s with a flat history it resumes (hysteresis: it does not flap)
        for t in [6.0, 8.0, 10.0, 12.0] {
            v.push((t, 80.0));
            p = series(&v, &mut st);
        }
        assert!(!p[p.len() - 1], "flat for 6 s after the pause: it runs again");
        assert!(p[3] && p[4], "and not before");
        // still climbing when the minimum has passed: it stays paused, but never more than 30 s
        let mut st = SlopeState::default();
        let hot: Vec<(f64, f32)> = (0..20).map(|k| (k as f64 * 2.0, 70.0 + k as f32 * 3.0)).collect();
        let p = series(&hot, &mut st);
        assert!(p[2] && p[10], "a steady climb keeps the pause");
        assert!(p.iter().skip(2).take(16).any(|x| !x), "but a pause ends after 30 s at the latest");
    }

    #[test]
    fn the_published_pause_is_read_by_the_queue() {
        publish_slope_pause(true);
        assert!(slope_pause());
        publish_slope_pause(false);
        assert!(!slope_pause());
    }

    #[test]
    fn the_i15_series_keeps_the_pause_until_it_is_at_86_or_less_not_only_until_the_rise_stops() {
        // hv139i15, 3 s steps: 79 steady, the separation starts, 87, 91, 88, 86, 91, 92, 91, 91, 92
        let mut st = SlopeState::default();
        let run = series(&[(0.0, 79.0), (3.0, 79.0), (6.0, 87.0), (9.0, 91.0), (12.0, 88.0), (15.0, 86.0), (18.0, 91.0), (21.0, 92.0), (24.0, 91.0), (27.0, 91.0), (30.0, 92.0)], &mut st);
        assert_eq!(run, vec![false, false, true, true, true, false, true, true, true, true, true], "paused from the 8 C rise on; at 88 C (rise stopped) still paused; ends at 86 C; the next 5 C rise pauses again and the 91-92 plateau stays paused");
    }

    #[test]
    fn a_plateau_at_90_or_more_gets_half_duty_never_a_full_stop_or_none() {
        // 92 C flat for two minutes (the decks and loops alone): 30 s paused, 30 s let run, and again
        let mut st = SlopeState::default();
        let v: Vec<(f64, f32)> = (0..=40).map(|k| (k as f64 * 3.0, 92.0)).collect();
        let run = series(&v, &mut st);
        let paused = run.iter().filter(|p| **p).count() as f64 / run.len() as f64;
        assert!((0.4..=0.6).contains(&paused), "about half the time paused on a plateau: {paused}");
        let longest_run = run.split(|p| *p).map(|w| w.len()).max().unwrap_or(0) as f64 * 3.0;
        assert!(longest_run >= 24.0, "the job runs for at least 24 s at a time between pauses: {longest_run}");
    }

    #[test]
    fn hv240_the_live_brake_follows_the_fast_brake_or_level_one_and_says_so_in_plain_words() {
        assert_eq!(live_brake(false, 0), None, "cool: full pace");
        assert!(live_brake(true, 0).is_some(), "a quick rise or 90 C slows it");
        assert!(live_brake(false, 1).is_some(), "guard level 1 slows it");
        assert!(live_brake(false, 3).is_some() && live_brake(true, 3).is_some());
        let on = live_brake_line(live_brake(true, 0), Some(94));
        let off = live_brake_line(None, Some(84));
        assert!(on.contains("half pace") && on.contains("94 C") && on.contains("sound is not touched"), "{on}");
        assert!(off.contains("full pace") && off.contains("84 C"), "{off}");
        assert!(live_brake_line(None, None).contains("full pace") && !live_brake_line(None, None).contains("()"));
        for l in [&on, &off] {
            assert!(!l.contains("HV-") && !l.contains("slope"), "no row id or jargon: {l}");
        }
    }

    /// HV-265: the panel keeps the original ranges, and drawing it changes no limit.
    #[test]
    fn the_prefs_panel_keeps_its_ranges_and_changes_nothing_by_being_drawn() {
        assert_eq!(RANGE_HOT_C, (60.0, 105.0));
        assert_eq!(RANGE_THROTTLE_SECS, (1.0, 120.0));
        assert_eq!(RANGE_LOW_BATTERY_PCT, (5.0, 50.0));
        assert_eq!(RANGE_RESTORE_SECS, (5.0, 600.0));
        assert_eq!(RANGE_RESTORE_C, (40.0, 102.0));
        assert_eq!(RANGE_BAND_SECS, (30.0, 3600.0));
        // every default sits inside its range, so a fresh install shows the sliders inside their bars
        let d = Thresholds::default();
        let inside = |v: f64, (lo, hi): (f64, f64)| v >= lo && v <= hi;
        assert!(inside(d.hot_c as f64, RANGE_HOT_C) && inside(d.throttle_secs, RANGE_THROTTLE_SECS) && inside(d.low_battery_pct as f64, RANGE_LOW_BATTERY_PCT));
        assert!(inside(d.restore_secs, RANGE_RESTORE_SECS) && inside(d.restore_c as f64, RANGE_RESTORE_C) && inside(d.band_secs, RANGE_BAND_SECS));
        let _g = crate::visual_tests::render_lock().lock().unwrap_or_else(|e| e.into_inner());
        let before = thresholds();
        let ctx = eframe::egui::Context::default();
        for _ in 0..2 {
            let _ = ctx.run_ui(eframe::egui::RawInput::default(), |ui| prefs_block(ui));
        }
        assert_eq!(thresholds(), before, "drawing the panel does not change a limit");
    }

    #[test]
    fn the_guard_description_is_one_plain_paragraph_that_says_audio_is_never_reduced() {
        assert!(!PREFS_ABOUT.contains('\n') && PREFS_ABOUT.contains("Audio") && PREFS_ABOUT.contains("never reduced"));
    }
}
