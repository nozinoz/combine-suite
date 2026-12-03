//! HV-230 stage 2: a Loop Deck's key lock switch. Tests first: the count limit and the measured guard decide BEFORE a stretcher primes,
//! the whole deck changes together with an equal-power crossfade, nothing goes silent, the callback stays inside its budget through a real
//! master tempo change, nothing is allocated, and where nothing changes the output is the same bits.

use crate::engine::Engine;
use crate::hv230_tests::{blocks, rig, stats, BLOCK, BPM};

fn render(e: &mut Engine, n: usize) {
    let mut buf = vec![0.0f32; 2 * BLOCK];
    for _ in 0..n {
        e.render(&mut buf, 2);
    }
}

fn shares(e: &Engine, deck: usize) -> Vec<f32> {
    e.loopdecks[deck].as_ref().unwrap().lanes.iter().filter(|l| l.rec.playing).map(|l| l.rec.kl_share).collect()
}

/// The count limit: more loops would be stretched than the limit allows: the WHOLE deck goes to follow-tempo (all its loops together),
/// before any of them primes a stretcher; the screen is told.
#[test]
fn past_the_count_limit_the_whole_deck_follows_the_tempo_together() {
    let mut e = rig(8); // 16 loops, limit 4
    assert!(e.decks[0].loop_keylock && e.decks[1].loop_keylock, "key lock is on by default");
    e.set_clock_bpm(BPM * 1.06);
    render(&mut e, 5);
    assert!(!e.decks[0].loop_keylock && !e.decks[1].loop_keylock, "both decks switched");
    assert!(e.loops_kl_auto >= 2 && e.loops_kl_auto_decks & 0b11 == 0b11, "counted: {} {:b}", e.loops_kl_auto, e.loops_kl_auto_decks);
    render(&mut e, 20); // the crossfade (50 ms) is over
    for d in 0..2 {
        let s = shares(&e, d);
        assert_eq!(s.len(), 8);
        assert!(s.iter().all(|x| *x == 0.0), "all loops of deck {d} moved together: {s:?}");
    }
    // it does not switch back by itself
    e.set_clock_bpm(BPM);
    render(&mut e, 50);
    assert!(!e.decks[0].loop_keylock && !e.decks[1].loop_keylock);
}

#[test]
fn within_the_limit_the_loops_keep_their_key_lock() {
    let mut e = rig(2); // 4 loops
    e.loops_guard_peak_ms = 1e9; // (the count limit only: the guard has its own tests)
    e.loops_guard_mean_ms = 1e9;
    e.set_clock_bpm(BPM * 1.06);
    render(&mut e, 60);
    assert!(e.decks[0].loop_keylock && e.decks[1].loop_keylock);
    assert_eq!(e.loops_kl_auto, 0);
    assert!(shares(&e, 0).iter().all(|x| *x == 1.0));
}

#[test]
fn the_setting_at_zero_never_keeps_pitch_and_at_sixteen_never_switches_by_count() {
    let mut e = rig(1);
    e.loop_kl_limit = 0;
    e.set_clock_bpm(BPM * 1.06);
    render(&mut e, 5);
    assert!(!e.decks[0].loop_keylock && !e.decks[1].loop_keylock, "0: never keep pitch");
    let mut e = rig(8);
    e.loop_kl_limit = 16;
    e.loops_guard_peak_ms = 1e9;
    e.loops_guard_mean_ms = 1e9;
    e.set_clock_bpm(BPM * 1.06);
    render(&mut e, 60);
    assert!(e.decks[0].loop_keylock && e.decks[1].loop_keylock, "16: never switch by count");
    assert_eq!(e.loops_kl_auto, 0);
}

/// The measured guard: the Loop Decks' render time over its limit in a callback (or its one-second mean) switches them at once, even
/// within the count limit.
#[test]
fn the_measured_guard_switches_the_loop_decks_at_once() {
    let mut e = rig(2); // 4 loops: within the limit
    e.loop_kl_limit = 16;
    e.loops_guard_peak_ms = 0.0001; // any callback is "too slow"
    e.set_clock_bpm(BPM * 1.06);
    render(&mut e, 5);
    assert!(!e.decks[0].loop_keylock && !e.decks[1].loop_keylock, "the guard acted");
    assert!(e.loops_kl_auto >= 1);
    // the mean over a second does it too
    let mut e = rig(2);
    e.loop_kl_limit = 16;
    e.loops_guard_mean_ms = 0.0001;
    e.set_clock_bpm(BPM * 1.06);
    render(&mut e, 300);
    assert!(!e.decks[0].loop_keylock, "the one-second mean acted");
}

/// The peak trigger is a named pair (count of window): 1 of 1 switches on the first callback over the limit, 2 of 10 needs a second one.
#[test]
fn the_peak_trigger_is_a_count_within_a_window() {
    assert_eq!((crate::engine::GUARD_PEAK_COUNT, crate::engine::GUARD_PEAK_WINDOW), (2, 10), "the proposal");
    for (count, window, off_after_2) in [(1u32, 1u32, true), (2, 10, false)] {
        let mut e = rig(2);
        e.loop_kl_limit = 16;
        e.loops_guard_mean_ms = 1e9;
        e.loops_guard_peak_ms = 0.0001; // every callback is over
        e.loops_guard_count = count;
        e.loops_guard_window = window;
        e.set_clock_bpm(BPM * 1.06);
        render(&mut e, 2);
        assert_eq!(!e.decks[0].loop_keylock, off_after_2, "{count} of {window}: after two callbacks");
        render(&mut e, 6);
        assert!(!e.decks[0].loop_keylock, "{count} of {window}: switched in the end");
    }
    // one slow callback among many fast ones does not trip 2 of 10
    let mut e = rig(2);
    e.loop_kl_limit = 16;
    e.loops_guard_mean_ms = 1e9;
    e.loops_guard_peak_ms = 1e9;
    e.set_clock_bpm(BPM * 1.06);
    render(&mut e, 2);
    e.loops_over_bits = 0b1; // one over, long ago nothing else
    render(&mut e, 30);
    assert!(e.decks[0].loop_keylock, "a single hiccup does not switch the deck");
}

/// Strategy's cases for 2 of 10: a SINGLE slow callback among normal ones does not trip; two within ten do; two spread more than ten apart do not.
#[test]
fn a_single_slow_callback_does_not_trip_two_within_ten_do_and_two_far_apart_do_not() {
    use crate::engine::guard_peak;
    let run = |over_at: &[usize], n: usize| {
        let (mut bits, mut tripped) = (0u16, false);
        for i in 0..n {
            let (b, t) = guard_peak(bits, over_at.contains(&i), 2, 10);
            bits = b;
            tripped |= t;
        }
        tripped
    };
    assert!(!run(&[40], 100), "one 6 ms callback among normal ones");
    assert!(run(&[40, 49], 100), "two within ten (nine apart)");
    assert!(run(&[40, 41], 100), "two in a row");
    assert!(!run(&[40, 51], 100), "two eleven apart");
    assert!(!run(&[10, 60, 90], 100), "three far apart");
    assert!(run(&[10, 14, 90], 100), "two within ten, one far");
}

/// A deck the user set to key lock ON by hand is never switched by itself, past the limit or not.
#[test]
fn key_lock_set_on_by_hand_past_the_limit_stays_on() {
    let mut e = rig(8);
    for d in 0..2 {
        e.decks[d].loop_keylock = true;
        e.decks[d].loop_keylock_hand = true;
    }
    e.loops_guard_peak_ms = 0.0001;
    e.set_clock_bpm(BPM * 1.06);
    render(&mut e, 60);
    assert!(e.decks[0].loop_keylock && e.decks[1].loop_keylock, "the user's switch always wins");
    assert_eq!(e.loops_kl_auto, 0);
    // and set to follow-tempo by hand it stays off: the loops are plain
    let mut e = rig(2);
    e.decks[0].loop_keylock = false;
    e.set_clock_bpm(BPM * 1.06);
    render(&mut e, 30);
    assert!(!e.decks[0].loop_keylock);
    assert!(shares(&e, 0).iter().all(|x| *x == 0.0));
}

/// Each cause alone (the test above has both at once): a hand-set key lock (`loop_keylock_hand`) is not taken away by the COUNT LIMIT alone
/// (the guard switched off) nor by the MEASURED GUARD alone (the count limit at "never"). Structure only, no timing assert.
#[test]
fn a_hand_set_key_lock_survives_the_count_limit_alone_and_the_measured_guard_alone() {
    // the count limit alone: 16 loops, default limit, guard off
    let mut e = rig(8);
    e.loops_guard_peak_ms = 1e9;
    e.loops_guard_mean_ms = 1e9;
    for d in 0..2 {
        e.decks[d].loop_keylock = true;
        e.decks[d].loop_keylock_hand = true;
    }
    e.set_clock_bpm(BPM * 1.06);
    render(&mut e, 60);
    assert!(e.decks[0].loop_keylock && e.decks[1].loop_keylock, "the count limit alone does not override the hand");
    assert_eq!(e.loops_kl_auto, 0);
    // the measured guard alone: count limit at 16 (never by count), guard tripping at once
    let mut e = rig(8);
    e.loop_kl_limit = 16;
    e.loops_guard_peak_ms = 0.0001;
    for d in 0..2 {
        e.decks[d].loop_keylock = true;
        e.decks[d].loop_keylock_hand = true;
    }
    e.set_clock_bpm(BPM * 1.06);
    render(&mut e, 60);
    assert!(e.decks[0].loop_keylock && e.decks[1].loop_keylock, "the measured guard alone does not override the hand");
    assert_eq!(e.loops_kl_auto, 0);
}

/// Budget rows, structure (no wall time, so it holds on a loaded machine): 16 loops through a 6 % master change go to follow-tempo by the
/// count limit (both decks, together, said once each), nothing stretches afterwards; 4 loops (the limit) keep their key lock and all stretch.
#[test]
fn sixteen_loops_through_a_six_percent_master_change_follow_and_four_loops_keep_their_pitch() {
    let _locks = crate::rt::tests::alloc::both_locks();
    let mut e = rig(8);
    render(&mut e, 200);
    // the change completes: no block is silent, nothing is allocated on the audio path
    let mut buf = vec![0.0f32; 2 * BLOCK];
    let mut quiet = 0;
    let n = crate::rt::tests::alloc::count_on_this_thread(|| {
        e.set_clock_bpm(BPM * 1.06);
        for _ in 0..30 {
            e.render(&mut buf, 2);
            let rms = (buf.iter().map(|x| (*x as f64).powi(2)).sum::<f64>() / buf.len() as f64).sqrt();
            if rms < 1e-4 {
                quiet += 1;
            }
        }
    });
    assert_eq!(quiet, 0, "{quiet} silent blocks through the change");
    assert!(n.is_none() || n == Some(0), "{n:?} allocations through the change");
    assert!(!e.decks[0].loop_keylock && !e.decks[1].loop_keylock, "16 loops are over the limit: both decks follow by plain speed change");
    assert_eq!(e.loops_kl_auto, 2, "one automatic switch per deck");
    assert!(shares(&e, 0).iter().chain(shares(&e, 1).iter()).all(|x| *x == 0.0), "no loop stretches after the crossfade");
    assert!(e.loops_active());
    // four stretched loops, within the limit
    let mut e = rig(2);
    render(&mut e, 200);
    e.set_clock_bpm(BPM * 1.06);
    render(&mut e, 30);
    assert!(e.decks[0].loop_keylock && e.decks[1].loop_keylock, "4 loops are within the default limit");
    assert_eq!(e.loops_kl_auto, 0);
    assert!(shares(&e, 0).iter().chain(shares(&e, 1).iter()).all(|x| *x == 1.0), "all four keep their pitch (stretch)");
}

/// Budget rows, wall time (a SPEED GATE like the others: ignored in the suite, run alone by the tester in a quiet window): 16 loops following a
/// 6 % master change (the count limit takes them to plain speed change): mean <= 1.0 ms, p99 <= 4 ms per callback and no spike at the change.
/// 4 stretched loops (the limit): their p99 is REPORTED against a named ceiling, not asserted (see STRETCHED_4_P99_CEILING_MS).
/// Three runs; the MEDIAN of each number is judged, all are printed ("GATE ... sorted:").
#[test]
#[ignore = "speed gate: wall time, run alone in a quiet window by the tester (median of 3); the structure is tested by sixteen_loops_through_a_six_percent_master_change_follow_and_four_loops_keep_their_pitch"]
fn sixteen_loops_through_a_six_percent_master_change_fit_the_budget() {
    let _stall = crate::workpool::STALL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut means, mut p99s, mut peaks, mut p6) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let mut e_ok = true;
    for _ in 0..3 {
        let mut e = rig(8);
        let _ = blocks(&mut e, 200);
        e.set_clock_bpm(BPM * 1.06);
        let first = blocks(&mut e, 30);
        let s = stats(&blocks(&mut e, 400));
        means.push(s.0);
        p99s.push(s.1);
        peaks.push(first.iter().cloned().fold(0.0, f64::max));
        // four stretched loops, within the limit
        let mut e = rig(2);
        e.loops_guard_peak_ms = 1e9;
        e.loops_guard_mean_ms = 1e9;
        let _ = blocks(&mut e, 200);
        e.set_clock_bpm(BPM * 1.06);
        p6.push(stats(&blocks(&mut e, 400)).1);
        e_ok &= e.decks[0].loop_keylock && e.decks[1].loop_keylock;
    }
    for v in [&mut means, &mut p99s, &mut peaks, &mut p6] {
        v.sort_by(|a, b| a.total_cmp(b));
    }
    eprintln!("GATE hv230_16loops_mean_ms sorted: {means:?} median {:?}", means[1]);
    eprintln!("GATE hv230_16loops_p99_ms sorted: {p99s:?} median {:?}", p99s[1]);
    eprintln!("GATE hv230_16loops_change_peak_ms sorted: {peaks:?} median {:?}", peaks[1]);
    eprintln!("GATE hv230_4loops_p99_ms sorted: {p6:?} median {:?}", p6[1]);
    assert!(means[1] <= 1.0 && p99s[1] <= 4.0, "16 loops: median mean {:.3} ms, median p99 {:.3} ms", means[1], p99s[1]);
    assert!(peaks[1] <= 4.0, "the change itself peaked at a median of {:.2} ms", peaks[1]);
    // REPORT ONLY (Strategy, 26 Nov): stretched loops cost ~1 ms each on the mini PC; the user chose a count limit of 4 (26 Nov), the ceiling is reported, not asserted
    eprintln!("GATE hv230_4loops_p99_ceiling_ms {STRETCHED_4_P99_CEILING_MS} (report only): median {:.3} ms {}", p6[1], if p6[1] <= STRETCHED_4_P99_CEILING_MS { "within" } else { "OVER" });
    assert!(e_ok, "4 loops are within the default limit");
}

/// The p99 ceiling for the stretched-loop count the limit allows; reported by the gate, asserted when the user's count limit is decided.
const STRETCHED_4_P99_CEILING_MS: f64 = 4.0;

#[test]
fn no_loop_goes_silent_across_the_switch() {
    let _stall = crate::workpool::STALL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut e = rig(8);
    let mut buf = vec![0.0f32; 2 * BLOCK];
    let mut quiet = 0;
    let mut rms_min = f64::MAX;
    e.set_clock_bpm(BPM * 1.06);
    for _ in 0..80 {
        e.render(&mut buf, 2);
        let rms = (buf.iter().map(|x| (*x as f64).powi(2)).sum::<f64>() / buf.len() as f64).sqrt();
        rms_min = rms_min.min(rms);
        if rms < 1e-4 {
            quiet += 1;
        }
    }
    assert_eq!(quiet, 0, "{quiet} silent blocks (quietest {rms_min:.6})");
    // switching back on by hand: the same
    for d in 0..2 {
        e.decks[d].loop_keylock = true;
        e.decks[d].loop_keylock_hand = true;
    }
    for _ in 0..80 {
        e.render(&mut buf, 2);
        let rms = (buf.iter().map(|x| (*x as f64).powi(2)).sum::<f64>() / buf.len() as f64).sqrt();
        assert!(rms > 1e-4, "silent while the key lock came back");
    }
    assert!(shares(&e, 0).iter().all(|x| *x == 1.0));
}

#[test]
fn the_crossfade_is_equal_power_and_takes_fifty_milliseconds() {
    // stretchers that are running (key lock kept at +6 % for a while), then the limit is lowered: the deck switches and the stretched sound fades out
    let mut e = rig(8);
    e.loop_kl_limit = 16;
    e.loops_guard_peak_ms = 1e9;
    e.loops_guard_mean_ms = 1e9;
    e.set_clock_bpm(BPM * 1.06);
    render(&mut e, 40);
    assert!(e.decks[0].loop_keylock && shares(&e, 0).iter().all(|x| *x == 1.0));
    e.loop_kl_limit = 6;
    let mut seen = Vec::new();
    let mut buf = vec![0.0f32; 2 * BLOCK];
    for _ in 0..12 {
        e.render(&mut buf, 2);
        seen.push(e.loopdecks[0].as_ref().unwrap().lanes[0].rec.kl_share);
    }
    // 480-frame blocks: about 5 blocks (2400 frames) from 1 to 0, falling steadily
    assert!(seen.windows(2).all(|w| w[1] <= w[0] + 1e-6), "{seen:?}");
    assert_eq!(*seen.last().unwrap(), 0.0, "{seen:?}");
    let steps = seen.iter().filter(|x| **x > 0.0 && **x < 1.0).count();
    assert!((3..=7).contains(&steps), "{steps} blocks in the fade: {seen:?}");
}

#[test]
fn a_master_change_with_16_loops_allocates_nothing() {
    let _w = crate::rt::tests::alloc::watch_lock();
    let mut e = rig(8);
    let mut buf = vec![0.0f32; 2 * BLOCK];
    for _ in 0..50 {
        e.render(&mut buf, 2);
    }
    let n = crate::rt::tests::alloc::count_on_this_thread(|| {
        e.set_clock_bpm(BPM * 1.06);
        for _ in 0..80 {
            e.render(&mut buf, 2);
        }
        for d in 0..2 {
            e.decks[d].loop_keylock = true;
            e.decks[d].loop_keylock_hand = true;
        }
        for _ in 0..80 {
            e.render(&mut buf, 2);
        }
    });
    assert!(n.is_none() || n == Some(0), "{n:?} allocations through the change, the switch and the switch back");
}
