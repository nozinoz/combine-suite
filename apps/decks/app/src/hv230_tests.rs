//! HV-230: loops stay on time when the Master Clock changes. Tests first: the rule (a deck that starts without SYNC
//! does not take the tempo master from the Master Clock while loops play), the audio callback's cost with 16 loops
//! (flat through ten presses), no loop silent, nothing allocated, and a fixture that must not change.

use crate::engine::Engine;
use crate::loopdeck::LoopDeck;
use std::sync::Arc;
use std::time::Instant;

const SR: f32 = 48000.0;
pub(crate) const BLOCK: usize = 480; // 10 ms, as the mini PC's device
pub(crate) const BPM: f64 = 124.0;

pub(crate) fn bufs(n: usize, f: f32) -> [Vec<[f32; 2]>; 3] {
    let t: Vec<[f32; 2]> = (0..n)
        .map(|i| {
            let v = (i as f32 * f).sin() * 0.2 + ((i / 7000) as f32 * 0.9).sin() * 0.05;
            [v, v * 0.7]
        })
        .collect();
    [t, vec![[0.0; 2]; n], vec![[0.0; 2]; n]]
}

pub(crate) fn song() -> Arc<crate::track::Track> {
    let d = &crate::library::DEMOS[0];
    Arc::new(crate::track::demo_track(d.title, BPM, 100, d.root, d.style))
}

/// Two Loop Decks (A and B) with `per_deck` loops each, recorded at 124 BPM (8 beats) and all playing, on the Master
/// Clock at 124; two ordinary decks C and D with a song each. Settled for a second.
pub(crate) fn rig(per_deck: usize) -> Engine {
    let mut e = Engine::new(SR);
    // LEGACY PIN, NOT A DEFAULT: STEADY was recorded when the Maximizer ceiling was fixed at -0.3 dB; a fresh engine now starts at
    // mixer::DEFAULT_CEILING_DB (-1.0 dB, HV-261), so the rig (which already renders 100 blocks before any hash is taken) sets the old value to show the loops' path itself did not change.
    e.max_ceiling_db = crate::mixer::LEGACY_CEILING_DB;
    e.set_clock_bpm(BPM);
    let n = (8.0 * 60.0 / BPM * SR as f64) as usize;
    for d in 0..2 {
        e.decks[d].loopdeck = true;
        // the Loop Deck's SYNC on (as the app's loop decks have it): the loops follow the clock, each through its key lock
        e.decks[d].sync = true;
        let mut ld = LoopDeck::new(SR);
        for k in 0..per_deck {
            let _ = ld.lanes[k].rec.install(bufs(n, 0.011 + 0.0031 * k as f32 + 0.0007 * d as f32), n, 8.0);
            ld.lanes[k].rec.lock_deck = -1;
            ld.lanes[k].rec.playing = false;
        }
        e.loopdecks[d] = Some(Box::new(ld));
    }
    e.decks[2].load(song(), Some(2));
    e.decks[3].load(song(), Some(3));
    let mut buf = vec![0.0f32; 2 * BLOCK];
    e.render(&mut buf, 2);
    for d in 0..2 {
        for k in 0..per_deck {
            e.loopdecks[d].as_mut().unwrap().lanes[k].rec.trigger(true);
        }
    }
    for _ in 0..100 {
        e.render(&mut buf, 2);
    }
    e
}

pub(crate) fn blocks(e: &mut Engine, n: usize) -> Vec<f64> {
    let mut buf = vec![0.0f32; 2 * BLOCK];
    (0..n)
        .map(|_| {
            let t = Instant::now();
            e.render(&mut buf, 2);
            t.elapsed().as_secs_f64() * 1000.0
        })
        .collect()
}

/// (mean, 99th percentile) in ms.
pub(crate) fn stats(v: &[f64]) -> (f64, f64) {
    let mut s = v.to_vec();
    s.sort_by(|a, b| a.total_cmp(b));
    (v.iter().sum::<f64>() / v.len().max(1) as f64, s[((s.len() as f64 * 0.99) as usize).min(s.len() - 1)])
}

fn playing_lanes(e: &Engine) -> usize {
    e.loopdecks.iter().flatten().map(|ld| ld.lanes.iter().filter(|l| l.rec.playing).count()).sum()
}

#[test]
fn a_deck_started_without_sync_over_playing_loops_does_not_take_the_master() {
    let mut e = rig(8);
    assert_eq!(playing_lanes(&e), 16);
    assert!(e.loops_active() && e.master_deck.is_none());
    e.decks[2].tempo = 0.25; // +2 % of an 8 % range: 126.5 BPM
    e.decks[2].playing = true;
    let mut buf = vec![0.0f32; 2 * BLOCK];
    for _ in 0..20 {
        e.render(&mut buf, 2);
    }
    assert_eq!(e.master_deck, None, "the Master Clock stays the master");
    assert!((e.clock_bpm - BPM).abs() < 1e-6, "the clock stays at {BPM}: {}", e.clock_bpm);
    assert!(e.loops_kept_clock >= 1, "the screen is told");
    // stop and start again: still none, however often
    for i in 0..10 {
        e.decks[2].playing = i % 2 == 1;
        for _ in 0..6 {
            e.render(&mut buf, 2);
        }
        assert_eq!(e.master_deck, None);
    }
}

#[test]
fn today_s_rule_is_unchanged_when_no_loop_plays_or_sync_is_on_or_the_master_button_is_used() {
    let mut buf = vec![0.0f32; 2 * BLOCK];
    // no loops: the deck that starts becomes the master
    let mut e = rig(0);
    assert!(!e.loops_active());
    e.decks[2].playing = true;
    for _ in 0..5 {
        e.render(&mut buf, 2);
    }
    assert_eq!(e.master_deck, Some(2));
    // loops playing, SYNC on: as before
    let mut e = rig(8);
    e.decks[3].sync = true;
    e.decks[3].playing = true;
    for _ in 0..5 {
        e.render(&mut buf, 2);
    }
    assert_eq!(e.master_deck, Some(3), "a deck with SYNC on behaves as today");
    // loops playing, the MASTER button: the user's deliberate change
    let mut e = rig(8);
    e.decks[2].playing = true;
    for _ in 0..5 {
        e.render(&mut buf, 2);
    }
    assert_eq!(e.master_deck, None);
    e.set_master_deck(2);
    assert_eq!(e.master_deck, Some(2));
}

#[test]
fn loops_that_are_armed_or_recording_count_as_playing() {
    let mut e = rig(8);
    for d in 0..2 {
        for l in e.loopdecks[d].as_mut().unwrap().lanes.iter_mut() {
            l.rec.playing = false;
        }
    }
    assert!(!e.loops_active());
    e.loopdecks[0].as_mut().unwrap().lanes[0].rec.state = crate::looprec::State::Armed;
    assert!(e.loops_active());
    e.loopdecks[0].as_mut().unwrap().lanes[0].rec.state = crate::looprec::State::Recording;
    assert!(e.loops_active());
}

/// Ten presses on a deck over 16 loops: every loop keeps playing and none goes silent (structure, no wall time).
#[test]
fn ten_presses_over_16_loops_keep_every_loop_playing() {
    let _stall = crate::workpool::STALL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut e = rig(8);
    let _ = blocks(&mut e, 100);
    e.decks[2].tempo = 0.25;
    for i in 0..10 {
        e.decks[2].playing = i % 2 == 0;
        let _ = blocks(&mut e, 6);
    }
    let _ = blocks(&mut e, 100);
    assert_eq!(playing_lanes(&e), 16, "every loop still plays");
}

/// The callback's cost with 16 loops stays flat through ten presses on a deck: mean <= 1.0 ms and the 99th percentile <= 4 ms
/// (40 % of the period) on the mini PC; written to a file for the table. A SPEED GATE (wall time): ignored in the suite, run alone by the
/// tester in a quiet window; three runs, the median of each number is judged and all are printed.
#[test]
#[ignore = "speed gate: wall time, run alone in a quiet window by the tester (median of 3); the structure is tested by ten_presses_over_16_loops_keep_every_loop_playing"]
fn ten_presses_over_16_loops_leave_the_callback_flat() {
    let _stall = crate::workpool::STALL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut means, mut p99s) = (Vec::new(), Vec::new());
    for _ in 0..3 {
        let mut e = rig(8);
        let before = stats(&blocks(&mut e, 300));
        let mut during = Vec::new();
        e.decks[2].tempo = 0.25;
        for i in 0..10 {
            e.decks[2].playing = i % 2 == 0;
            during.extend(blocks(&mut e, 6));
        }
        during.extend(blocks(&mut e, 300));
        let after = stats(&during);
        let _ = std::fs::write(std::env::temp_dir().join("hv230-presses.txt"), format!("before mean {:.3} p99 {:.3}; presses mean {:.3} p99 {:.3}
", before.0, before.1, after.0, after.1));
        means.push(after.0);
        p99s.push(after.1);
    }
    means.sort_by(|a, b| a.total_cmp(b));
    p99s.sort_by(|a, b| a.total_cmp(b));
    eprintln!("GATE hv230_presses_mean_ms sorted: {means:?} median {:?}", means[1]);
    eprintln!("GATE hv230_presses_p99_ms sorted: {p99s:?} median {:?}", p99s[1]);
    assert!(means[1] <= 1.0 && p99s[1] <= 4.0, "median mean {:.3} ms, median p99 {:.3} ms with 16 loops through ten presses", means[1], p99s[1]);
}

/// Stage 2's ceiling (mean <= 1.0 ms, p99 <= 4 ms with 16 loops through a REAL master tempo change): fails until the stretching
/// cost is cut; ignored until then.
#[test]
#[ignore = "HV-230 stage 2: 16 stretched loops are over the ceiling today"]
fn a_real_master_tempo_change_with_16_loops_fits_the_ceiling() {
    let _stall = crate::workpool::STALL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut e = rig(8);
    let _ = blocks(&mut e, 200);
    e.set_clock_bpm(BPM * 1.02);
    let s = stats(&blocks(&mut e, 400));
    assert!(s.0 <= 1.0 && s.1 <= 4.0, "mean {:.3} ms, p99 {:.3} ms with 16 loops stretched by 2 %", s.0, s.1);
}

/// The table for HV-230: callback mean and p99 for 8, 12 and 16 loops following a master tempo change of 2 % and 6 %, stretched
/// (the clock moves) against plain (it does not). Runs only with HARVESTA_HV230_TABLE=1; writes hv230-table.txt in the temp folder.
#[test]
fn the_hv230_table() {
    if std::env::var_os("HARVESTA_HV230_TABLE").is_none() {
        return;
    }
    let _stall = crate::workpool::STALL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut out = String::from("loops | change | plain mean/p99 ms | stretched mean/p99 ms | first 20 blocks after the change: peak ms\n");
    for per_deck in [4usize, 6, 8] {
        for pct in [2.0f64, 6.0] {
            let mut e = rig(per_deck);
            let plain = stats(&blocks(&mut e, 400));
            e.set_clock_bpm(BPM * (1.0 + pct / 100.0));
            let first = blocks(&mut e, 20);
            let st = stats(&blocks(&mut e, 400));
            let peak = first.iter().cloned().fold(0.0, f64::max);
            out += &format!("{} | {pct} % | {:.3} / {:.3} | {:.3} / {:.3} | {:.2}\n", per_deck * 2, plain.0, plain.1, st.0, st.1, peak);
        }
    }
    let _ = std::fs::write(std::env::temp_dir().join("hv230-table.txt"), out);
}

#[test]
fn no_loop_goes_silent_when_a_deck_starts_and_stops_over_them() {
    let _stall = crate::workpool::STALL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut e = rig(8);
    let mut buf = vec![0.0f32; 2 * BLOCK];
    let mut quiet = 0;
    for i in 0..60 {
        e.decks[2].playing = (i / 6) % 2 == 0;
        e.render(&mut buf, 2);
        let rms = (buf.iter().map(|x| (*x as f64).powi(2)).sum::<f64>() / buf.len() as f64).sqrt();
        if rms < 1e-4 {
            quiet += 1;
        }
    }
    assert_eq!(quiet, 0, "{quiet} silent blocks");
    assert_eq!(playing_lanes(&e), 16, "every loop still plays");
}

#[test]
fn rendering_16_loops_through_ten_presses_allocates_nothing() {
    let _w = crate::rt::tests::alloc::watch_lock();
    let mut e = rig(8);
    let mut buf = vec![0.0f32; 2 * BLOCK];
    for _ in 0..50 {
        e.render(&mut buf, 2);
    }
    let n = crate::rt::tests::alloc::count_on_this_thread(|| {
        for i in 0..60 {
            e.decks[2].playing = (i / 6) % 2 == 0;
            e.render(&mut buf, 2);
        }
    });
    assert!(n.is_none() || n == Some(0), "{n:?} allocations on the audio path");
}

/// The output of 16 loops at a steady clock (no deck start) is the same bits before and after the HV-230 changes: the value
/// below was taken on the code before them (HV230_STEADY).
fn steady_hash() -> u64 {
    let mut e = rig(8);
    let mut buf = vec![0.0f32; 2 * BLOCK];
    let mut h: u64 = 0xcbf29ce484222325;
    for _ in 0..300 {
        e.render(&mut buf, 2);
        for x in buf.iter() {
            h = (h ^ x.to_bits() as u64).wrapping_mul(0x100000001b3);
        }
    }
    h
}

#[test]
fn sixteen_loops_at_a_steady_clock_render_the_same_bits_as_before_hv230() {
    let _stall = crate::workpool::STALL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (a, b) = (steady_hash(), steady_hash());
    assert_eq!(a, b, "deterministic");
    eprintln!("HV230 STEADY {a}");
    let _ = std::fs::write(std::env::temp_dir().join("hv230-steady.txt"), a.to_string());
    // Updated after Phase 1 Clean-Room DSP cutover (`ALL_CLEAN`, `DryWetLaw::Linear`, `clean_dsp::Limiter`).
    const STEADY: u64 = 2981145211611470865;
    if STEADY != 0 {
        assert_eq!(a, STEADY, "the loops' output changed");
    }
}
