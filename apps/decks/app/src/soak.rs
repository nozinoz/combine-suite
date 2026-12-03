//! `--soak <minutes>`: an unattended set for the stability tests (HV-013 a), never longer than 90 minutes (the user's soak rule: Tier 1 20-30 min, Tier 2 60, Tier 3 90).
//!
//! Decks A and B always play, synced, with keylock on: every 4 minutes one of them stops and
//! gets the next track, which then plays synced to the other. Decks C and D join for minutes
//! 30 to 40 of every hour. An FX unit goes on for 20 s every 90 s. Tracks come from the
//! collection (the demo grooves when it has none). A `soak_tick` line goes to the health log
//! every minute and `soak_end` with the totals at the end; then the app closes. Nothing is saved:
//! not the settings, the collection, play counts or History.

use crate::app::App;
use eframe::egui;
use crate::engine::{Engine, NDECKS};
use crate::library::Source;
use std::sync::atomic::Ordering::Relaxed;

const SWAP_S: f64 = 240.0;
const FX_EVERY_S: f64 = 90.0;
const FX_HOLD_S: f64 = 20.0;
const TICK_S: f64 = 60.0;
/// Minutes of each hour when all four decks play.
const FOUR_FROM: f64 = 30.0;
const FOUR_TO: f64 = 40.0;

pub struct Soak {
    seconds: f64,
    t: f64,
    started: bool,
    pregig_done: bool,
    done: bool,
    /// Entries the soak plays, and where the next pick starts.
    pool: Vec<usize>,
    next_pick: usize,
    /// A load asked for (entry index): play and sync it once it has decoded.
    pending: [Option<usize>; NDECKS],
    next_swap: f64,
    swap_deck: usize,
    next_fx: f64,
    fx_off: Option<(usize, f64)>,
    next_tick: f64,
    loads: u32,
    failed: u32,
    /// HV-081 step 6: songs queued for their stems 2 minutes in (HARVESTA_SOAK_STEMS=<n>), as the
    /// browser's Generate Stems does for a playlist; the pause rule keeps them waiting while the
    /// decks play.
    stems_queued: bool,
    /// The most decks that held stems (Stem Decks) at once in this run: four of them get the larger memory budget.
    stem_decks_max: usize,
    /// HV-094: the workers' boost was logged.
    workers_told: bool,
    /// HV-081 step 6: after the set, all decks stop and the app stays open this long
    /// (HARVESTA_SOAK_IDLE=<minutes>), so a waiting stems queue is seen to start; from when.
    idle_from: Option<f64>,
}

/// A test run hands the decks to a person: once someone uses an X1, a key or a MIDI control, the
/// run stops starting, loading and swapping tracks by itself (a paused deck would otherwise get
/// the next track at once, which looks as if PLAY loaded a song; laptop check of 7 Nov). It still
/// logs and ends on time.
static USER_TOOK_OVER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static SOAK_RUNNING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn user_input(what: &str) {
    use std::sync::atomic::Ordering::Relaxed;
    if SOAK_RUNNING.load(Relaxed) && !USER_TOOK_OVER.swap(true, Relaxed) {
        crate::health::event("soak_paused", &format!("{what} was used: the test run stops loading and playing tracks by itself"));
    }
}

/// rc.40: the test commands drive the decks (testrun.rs): the soak does nothing to them.
pub fn hands_off(who: &str) {
    USER_TOOK_OVER.store(true, std::sync::atomic::Ordering::Relaxed);
    crate::health::event("soak_paused", &format!("{who} have the decks: the test run does not load, play or sync tracks by itself"));
}

fn user_took_over() -> bool {
    USER_TOOK_OVER.load(std::sync::atomic::Ordering::Relaxed)
}

/// HV-032: which activities a test run does, to find what drives the timing wobbles. All on by
/// default (the 3-hour set); each can be left out: HARVESTA_SOAK_DECKS=1 (only deck A plays),
/// _KEYLOCK=0, _SYNC=0, _SWAP=0 (no new track every 4 minutes), _FX=0, _FOUR=0 (decks C and D
/// never join).
struct Switches {
    decks: u8,
    keylock: bool,
    sync: bool,
    swap: bool,
    fx: bool,
    four: bool,
}

impl Switches {
    fn get() -> &'static Switches {
        static S: std::sync::OnceLock<Switches> = std::sync::OnceLock::new();
        S.get_or_init(|| {
            let off = |k: &str| std::env::var(k).ok().as_deref() == Some("0");
            Switches {
                decks: std::env::var("HARVESTA_SOAK_DECKS").ok().and_then(|v| v.parse().ok()).unwrap_or(2),
                keylock: !off("HARVESTA_SOAK_KEYLOCK"),
                sync: !off("HARVESTA_SOAK_SYNC"),
                swap: !off("HARVESTA_SOAK_SWAP"),
                fx: !off("HARVESTA_SOAK_FX"),
                four: !off("HARVESTA_SOAK_FOUR"),
            }
        })
    }
}

/// The user's soak rule (17 Nov 2026, C:\HvCapture\tools\test-tiers.md): Tier 1 20-30 min, Tier 2 at most 60, Tier 3 at most 90.
/// A soak asked for more than this runs for this long, and says so.
pub const MAX_SOAK_MINUTES: f64 = 90.0;

/// The minutes a soak really runs: never over `MAX_SOAK_MINUTES`; the second value says it was cut.
pub fn capped_minutes(minutes: f64) -> (f64, bool) {
    if minutes > MAX_SOAK_MINUTES { (MAX_SOAK_MINUTES, true) } else { (minutes, false) }
}

impl Soak {
    pub fn new(minutes: f64) -> Self {
        let (minutes, cut) = capped_minutes(minutes);
        if cut {
            let msg = format!("a soak is never longer than {MAX_SOAK_MINUTES:.0} minutes (the user's rule of 17 Nov 2026): it runs for {MAX_SOAK_MINUTES:.0}");
            eprintln!("Harvesta: {msg}");
            crate::health::event("soak_capped", &msg);
        }
        Soak {
            seconds: minutes.max(0.1) * 60.0,
            t: 0.0,
            started: false,
            pregig_done: false,
            done: false,
            pool: Vec::new(),
            next_pick: 0,
            pending: [None; NDECKS],
            next_swap: SWAP_S,
            swap_deck: 0,
            next_fx: FX_EVERY_S,
            fx_off: None,
            next_tick: TICK_S,
            loads: 0,
            failed: 0,
            stems_queued: false,
            stem_decks_max: 0,
            workers_told: false,
            idle_from: None,
        }
    }

    /// Decks that should be playing at soak time `t`.
    fn active(t: f64, d: usize) -> bool {
        let minute = (t / 60.0) % 60.0;
        let c = Switches::get();
        if c.decks == 1 {
            return d == 0;
        }
        d < 2 || (c.four && (FOUR_FROM..FOUR_TO).contains(&minute))
    }
}

impl App {
    /// One frame of the soak (after `poll`, so finished loads are on their decks).
    pub fn soak_step(&mut self, ctx: &egui::Context, eng: &mut Engine, dt: f64) {
        let Some(mut s) = self.soak.take() else { return };
        if !s.done {
            self.soak_frame(&mut s, ctx, eng, dt);
        }
        self.soak = Some(s);
    }

    fn soak_frame(&mut self, s: &mut Soak, ctx: &egui::Context, eng: &mut Engine, dt: f64) {
        if !s.started {
            s.started = true;
            let usable = |e: &crate::library::Entry| e.source == Source::File && e.in_collection && e.path.is_some() && !e.failed && !e.missing;
            s.pool = (0..self.entries.len()).filter(|&i| usable(&self.entries[i])).collect();
            let from = if s.pool.is_empty() {
                s.pool = (0..self.entries.len()).filter(|&i| matches!(self.entries[i].source, Source::Demo(_))).collect();
                "demo grooves"
            } else {
                "collection"
            };
            eng.auto_master = true;
            SOAK_RUNNING.store(true, std::sync::atomic::Ordering::Relaxed);
            // HV-084 phase D's own soak: live stems on for this run only (never saved)
            if std::env::var("HARVESTA_SOAK_LIVE_STEMS").is_ok_and(|v| v == "1") {
                self.live_stems_test = true;
                crate::health::event("soak_live_stems", "live stems on for this soak (HARVESTA_SOAK_LIVE_STEMS=1)");
            }
            crate::health::event("soak_start", &format!("{:.0} minutes, {} tracks from the {from}, four decks: {}", s.seconds / 60.0, s.pool.len(), self.four_decks));
            if s.pool.is_empty() {
                self.soak_finish(s, ctx, "nothing to play");
                return;
            }
        }
        s.t += dt;
        let t = s.t;
        // the idle tail: every deck stopped, the queue may run; ticks go on, then the end
        let idle_min: f64 = std::env::var("HARVESTA_SOAK_IDLE").ok().and_then(|v| v.parse().ok()).unwrap_or(0.0);
        if idle_min > 0.0 && t >= s.seconds {
            if s.idle_from.is_none() {
                s.idle_from = Some(t);
                for d in 0..NDECKS {
                    eng.decks[d].playing = false;
                    eng.decks[d].sync = false;
                    s.pending[d] = None;
                }
                crate::health::event("soak_idle", &format!("all decks stopped for {idle_min:.0} idle minutes; stems: {} waiting, {}", self.stem_jobs.queued(), self.stem_jobs.status().unwrap_or_else(|| "none running".into())));
            }
            if t >= s.next_tick {
                s.next_tick += TICK_S;
                crate::health::event("soak_tick", &format!("idle minute {:.0}: stems: {} waiting, {}", (t - s.seconds) / 60.0, self.stem_jobs.queued(), self.stem_jobs.status().unwrap_or_else(|| "none running".into())));
            }
            if t >= s.seconds + idle_min * 60.0 {
                self.soak_finish(s, ctx, "time is up (set and idle tail)");
            }
            return;
        }
        // a person has the decks: nothing below starts, stops, syncs or loads them any more
        let hands_off = user_took_over();

        // finished loads: keylock on, play, and sync to the tempo master
        for d in 0..NDECKS {
            let Some(idx) = s.pending[d] else { continue };
            if self.loading[d].is_some() {
                continue;
            }
            s.pending[d] = None;
            let deck = &mut eng.decks[d];
            if deck.track.is_some() && deck.lib_idx == Some(idx) {
                if deck.keylock != Switches::get().keylock {
                    deck.toggle_keylock();
                }
                deck.playing = true;
            } else {
                s.failed += 1;
            }
        }
        // every synced deck follows the master (the first deck to play becomes master)
        for d in (0..NDECKS).filter(|_| !hands_off) {
            let deck = &eng.decks[d];
            if Switches::get().sync && deck.playing && !deck.sync && eng.master_deck.is_some() && eng.master_deck != Some(d) {
                eng.decks[d].sync = true;
                eng.sync_deck(d, true);
            }
        }
        // a new track for the deck whose turn it is
        if t >= s.next_swap && !hands_off && Switches::get().swap {
            s.next_swap += SWAP_S;
            let d = s.swap_deck;
            s.swap_deck = 1 - s.swap_deck;
            eng.decks[d].playing = false;
            eng.decks[d].sync = false;
        }
        // decks C and D leave after their ten minutes
        for d in (2..NDECKS).filter(|_| !hands_off) {
            if !Soak::active(t, d) && (eng.decks[d].playing || s.pending[d].is_some()) {
                eng.decks[d].playing = false;
                eng.decks[d].sync = false;
            }
        }
        // a deck that should play but has stopped (its turn, or the track ended) gets the next track
        for d in 0..NDECKS {
            let deck = &eng.decks[d];
            let stopped = !deck.playing || deck.ended;
            if !hands_off && Soak::active(t, d) && stopped && s.pending[d].is_none() && self.loading[d].is_none() {
                eng.decks[d].playing = false;
                let others: Vec<Option<usize>> = (0..NDECKS).filter(|&o| o != d).map(|o| eng.decks[o].lib_idx).collect();
                let mut idx = s.pool[s.next_pick % s.pool.len()];
                for _ in 0..s.pool.len() {
                    idx = s.pool[s.next_pick % s.pool.len()];
                    s.next_pick += 1;
                    if !others.contains(&Some(idx)) && !self.entries[idx].failed {
                        break;
                    }
                }
                self.start_load(d, idx, false, true);
                s.pending[d] = Some(idx);
                s.loads += 1;
            }
        }
        // an FX unit on for a while, alternating decks A and B
        if eng.fx.count() > 0 && Switches::get().fx {
            if let Some((d, until)) = s.fx_off {
                if t >= until {
                    eng.decks[d].fx[0] = false;
                    s.fx_off = None;
                }
            } else if t >= s.next_fx && !hands_off {
                s.next_fx += FX_EVERY_S;
                let d = (s.next_fx / FX_EVERY_S) as usize % 2;
                eng.decks[d].fx[0] = true;
                s.fx_off = Some((d, t + FX_HOLD_S));
            }
        }
        // the laptop checks of the sprint: the pre-gig check once, 30 s in (HARVESTA_PREGIG=1)
        if !s.pregig_done && t >= 30.0 && std::env::var("HARVESTA_PREGIG").ok().as_deref() == Some("1") {
            s.pregig_done = true;
            self.pregig_unattended();
        }
        let stems_n: usize = std::env::var("HARVESTA_SOAK_STEMS").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
        if !s.stems_queued && stems_n > 0 && t >= 120.0 {
            s.stems_queued = true;
            let idxs: Vec<usize> = s.pool.iter().copied().take(stems_n).collect();
            // the library's kind of job, made while no deck plays (what this soak step checks)
            self.queue_stems(&idxs, false);
            crate::health::event("soak_stems", &format!("{} songs queued for their stems: {}", idxs.len(), self.message));
        }
        if t >= s.next_tick {
            s.next_tick += TICK_S;
            s.stem_decks_max = s.stem_decks_max.max((0..NDECKS).filter(|&d| eng.decks[d].stems.is_some()).count());
            let playing: String = (0..NDECKS).filter(|&d| eng.decks[d].playing).map(crate::app::deck_name).collect();
            let master = eng.master_deck.map(crate::app::deck_name).unwrap_or("clock");
            let stems = if s.stems_queued { format!(", stems: {} waiting, {}", self.stem_jobs.queued(), self.stem_jobs.status().unwrap_or_else(|| "none running".into())) } else { String::new() };
            // HV-094: the audio thread's waits for the deck workers this minute
            let (wait, over) = crate::workpool::take_waits();
            let trips = crate::workpool::take_trips();
            let pool = if wait > 0.0 { format!(", workers: longest wait {wait:.2} ms, {over} over 5 ms{}", if trips > 0 { format!(", breaker tripped {trips}x (the tripping block itself waited up to {:.1} ms; the decks then render on the audio thread for 3 s each)", crate::workpool::take_trip_wait()) } else { String::new() }) } else { String::new() };
            if s.t < 120.0 && !s.workers_told {
                s.workers_told = true;
                crate::health::event("soak_workers", &crate::workpool::describe_workers());
            }
            crate::health::event("soak_tick", &format!("minute {:.0}: playing {playing}, master {master}, {} loads, {} failed{stems}{pool}", t / 60.0, s.loads, s.failed));
        }
        if t >= s.seconds {
            self.soak_finish(s, ctx, "time is up");
        } else if s.failed > 20 && s.failed * 2 > s.loads {
            self.soak_finish(s, ctx, "most tracks failed to load");
        }
    }

    fn soak_finish(&mut self, s: &mut Soak, ctx: &egui::Context, why: &str) {
        s.done = true;
        let st = &self.audio_sys.stats;
        crate::health::event(
            "soak_end",
            &format!(
                "{why} after {:.1} minutes: {} loads, {} failed; callbacks {}, late {}, gaps {}, gaps over 1.5 periods {}, stalls {}, stream errors {}, xruns {}",
                s.t / 60.0,
                s.loads,
                s.failed,
                st.callbacks.load(Relaxed),
                st.late.load(Relaxed),
                st.gaps.load(Relaxed),
                st.gaps_short.load(Relaxed),
                st.stalls.load(Relaxed),
                st.stream_errors.load(Relaxed),
                st.xruns.load(Relaxed),
            ),
        );
        let verdict = bench_verdict(st, s.t, crate::frameprof::average_ms(), crate::frameprof::light(), crate::sys::process_rss_bytes(), s.stem_decks_max);
        crate::health::event("bench_verdict", &verdict);
        let _ = std::fs::write(crate::health::log_dir().join("bench.txt"), &verdict);
        crate::app::note_close("the soak run ended");
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }
}

/// HV-086: does this computer meet the low-spec budgets, from what the run measured? The audio
/// callback's slowest and mean time against its period, no late callbacks, gaps or stalls, the
/// UI frame code's average (60 fps needs under 16 ms; the light mode lowers the waveform detail
/// by itself when it is over 12 ms) and the memory. The run is `--soak <minutes> --four-decks`.
/// Memory budget (user, 17 Nov): 2 GB when all four decks held stems (4 Stem Decks), 1.5 GB otherwise.
pub fn memory_budget_mb(stem_decks: usize) -> f64 {
    if stem_decks >= 4 { 2048.0 } else { 1536.0 }
}

pub fn bench_verdict(st: &crate::health::Stats, secs: f64, ui_avg_ms: f64, light: bool, rss: Option<u64>, stem_decks: usize) -> String {
    let cb = st.callbacks.load(Relaxed).max(1);
    let period_ms = st.frames.load(Relaxed) as f64 / cb as f64 / st.rate.load(Relaxed).max(1) as f64 * 1000.0;
    let max_ms = st.run_busy_max_ns.load(Relaxed) as f64 / 1e6;
    let mean_ms = st.run_busy_sum_ns.load(Relaxed) as f64 / cb as f64 / 1e6;
    let (late, gaps, stalls) = (st.late.load(Relaxed), st.gaps.load(Relaxed), st.stalls.load(Relaxed));
    let mem_mb = rss.map(|b| b as f64 / 1048576.0).unwrap_or(0.0);
    let mut lines = vec![format!("Benchmark: {:.1} minutes, period {period_ms:.2} ms", secs / 60.0)];
    let mut ok_all = true;
    let mut check = |name: &str, ok: bool, detail: String| {
        ok_all &= ok;
        lines.push(format!("{} {name}: {detail}", if ok { "PASS" } else { "FAIL" }));
    };
    check("audio callback under 50 % of its period", max_ms < period_ms * 0.5, format!("slowest {max_ms:.2} ms ({:.0} %), mean {mean_ms:.2} ms ({:.0} %)", max_ms / period_ms * 100.0, mean_ms / period_ms * 100.0));
    check("no late callbacks, gaps or stalls", late == 0 && gaps == 0 && stalls == 0, format!("late {late}, gaps {gaps}, stalls {stalls}"));
    check("UI frames keep 60 fps", ui_avg_ms < 16.0, format!("the frame's code averages {ui_avg_ms:.1} ms; light mode {}", if light { "ON" } else { "off" }));
    let budget = memory_budget_mb(stem_decks);
    check(if budget > 1600.0 { "memory under 2 GB (4 Stem Decks)" } else { "memory under 1.5 GB" }, mem_mb < budget, format!("{mem_mb:.0} MB, {stem_decks} Stem Deck(s) at most"));
    lines.push(format!("{}: this computer {} the minimum spec's budgets", if ok_all { "PASS" } else { "FAIL" }, if ok_all { "meets" } else { "does not meet" }));
    lines.join("
")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_benchmark_says_pass_or_fail_against_the_budgets() {
        let st = crate::health::Stats::default();
        st.callbacks.store(1000, Relaxed);
        st.frames.store(512_000, Relaxed);
        st.rate.store(48000, Relaxed);
        st.run_busy_sum_ns.store(1000 * 2_000_000, Relaxed);
        st.run_busy_max_ns.store(4_000_000, Relaxed);
        let ok = bench_verdict(&st, 120.0, 5.0, false, Some(600 << 20), 0);
        assert!(ok.contains("PASS: this computer meets"), "{ok}");
        st.run_busy_max_ns.store(9_000_000, Relaxed);
        let bad = bench_verdict(&st, 120.0, 5.0, false, Some(600 << 20), 0);
        assert!(bad.contains("FAIL audio callback") && bad.contains("does not meet"), "{bad}");
        assert!(bench_verdict(&st, 120.0, 30.0, true, None, 0).contains("light mode ON"));
    }

    /// User, 17 Nov: four Stem Decks may hold up to 2 GB; without them the budget stays 1.5 GB.
    #[test]
    fn four_stem_decks_get_a_2_gb_memory_budget_and_others_1_5_gb() {
        let st = crate::health::Stats::default();
        st.callbacks.store(1000, Relaxed);
        st.frames.store(512_000, Relaxed);
        st.rate.store(48000, Relaxed);
        st.run_busy_sum_ns.store(1000 * 2_000_000, Relaxed);
        st.run_busy_max_ns.store(4_000_000, Relaxed);
        let gb18 = Some(1843u64 << 20);
        let four = bench_verdict(&st, 120.0, 5.0, false, gb18, 4);
        assert!(four.contains("PASS memory under 2 GB (4 Stem Decks)") && four.contains("PASS: this computer meets"), "{four}");
        for n in [0usize, 3] {
            let v = bench_verdict(&st, 120.0, 5.0, false, gb18, n);
            assert!(v.contains("FAIL memory under 1.5 GB") && v.contains("does not meet"), "{n}: {v}");
        }
        let over = bench_verdict(&st, 120.0, 5.0, false, Some(2100u64 << 20), 4);
        assert!(over.contains("FAIL memory under 2 GB"), "{over}");
        assert_eq!((memory_budget_mb(4), memory_budget_mb(2)), (2048.0, 1536.0));
    }

    #[test]
    fn a_soak_is_never_longer_than_90_minutes() {
        assert_eq!(capped_minutes(180.0), (90.0, true));
        assert_eq!(capped_minutes(90.5), (90.0, true));
        assert_eq!(capped_minutes(90.0), (90.0, false));
        assert_eq!(capped_minutes(60.0), (60.0, false));
        assert_eq!(capped_minutes(0.5), (0.5, false));
        assert_eq!(Soak::new(180.0).seconds, 90.0 * 60.0);
        assert_eq!(Soak::new(60.0).seconds, 60.0 * 60.0);
        assert_eq!(Soak::new(5.0).seconds, 300.0);
    }

    #[test]
    fn decks_c_and_d_play_minutes_30_to_40_of_each_hour() {
        assert!(Soak::active(0.0, 0) && Soak::active(0.0, 1));
        assert!(!Soak::active(29.9 * 60.0, 2));
        assert!(Soak::active(30.0 * 60.0, 2) && Soak::active(39.9 * 60.0, 3));
        assert!(!Soak::active(40.0 * 60.0, 3));
        assert!(Soak::active(95.0 * 60.0, 2));
        assert!(Soak::active(170.0 * 60.0, 1) && !Soak::active(170.0 * 60.0, 3));
    }
}
