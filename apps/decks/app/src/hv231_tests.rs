//! HV-231: one shared key-lock stretcher per group of loops in a Loop Deck. Tests first (the order of the design note): 1 and 2 (the group of one is the
//! per-loop key lock; N loops against the sum of N) are in kgroup.rs where the mix is built; here 3 (no loop silent), 4 (in tune), 5 (nothing changes
//! bit for bit at the clock tempo), 6 (no allocation), 7 (control timing), 8 (the pool), 9 (the budget, an ignored speed gate).

use crate::engine::Engine;
use crate::hv230_tests::{bufs, blocks, song, stats, BLOCK, BPM};
use crate::loopdeck::LoopDeck;

const SR: f32 = 48000.0;

/// `hv230_tests::rig` with the Loop Decks' stretchers shared (`shared`) or the int.63 per-loop ones: two Loop Decks with `per_deck` loops each at
/// 124 BPM (8 beats), the limit out of the way, a song on C and D (stopped). Settled for a second.
pub(crate) fn rig_with(per_deck: usize, shared: bool) -> Engine {
    rig_opts(per_deck, shared, true, false)
}

/// `rig_with` with fix B (`split`) and the fallback for instant gestures (`instant`) chosen.
pub(crate) fn rig_opts(per_deck: usize, shared: bool, split: bool, instant: bool) -> Engine {
    let mut e = Engine::new(SR);
    e.set_clock_bpm(BPM);
    e.loop_kl_limit = 16;
    let n = (8.0 * 60.0 / BPM * SR as f64) as usize;
    for d in 0..2 {
        e.decks[d].loopdeck = true;
        e.decks[d].sync = true;
        let mut ld = if shared { LoopDeck::new_shared(SR, split) } else { LoopDeck::new(SR) };
        if let Some(sh) = ld.shared.as_mut() {
            sh.instant = instant;
        }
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

fn render(e: &mut Engine, n: usize) -> Vec<f32> {
    let mut all = Vec::with_capacity(n * 2 * BLOCK);
    let mut buf = vec![0.0f32; 2 * BLOCK];
    for _ in 0..n {
        e.render(&mut buf, 2);
        all.extend_from_slice(&buf);
    }
    all
}

fn rms(v: &[f32]) -> f32 {
    (v.iter().map(|x| x * x).sum::<f32>() / v.len().max(1) as f32).sqrt()
}

/// Only loop `k` of deck A plays (every other loop stopped): the solo of one loop.
fn solo(e: &mut Engine, k: usize) {
    for d in 0..2 {
        for (j, l) in e.loopdecks[d].as_mut().unwrap().lanes.iter_mut().enumerate() {
            if d != 0 || j != k {
                l.rec.playing = false;
            }
        }
    }
}

/// 5. With the clock at the recorded tempo nothing stretches: a shared deck and an int.63 deck render the same bits.
#[test]
fn nothing_changes_bit_for_bit_at_the_clock_tempo_or_with_key_lock_off() {
    let mut a = rig_with(8, false);
    let mut b = rig_with(8, true);
    assert_eq!(render(&mut a, 150), render(&mut b, 150), "at the clock tempo");
    // key lock off on the Loop Decks and a tempo change: plain speed change on both
    for e in [&mut a, &mut b] {
        for d in 0..2 {
            e.decks[d].loop_keylock = false;
            e.decks[d].loop_keylock_hand = true;
        }
        e.set_clock_bpm(BPM * 1.04);
    }
    assert_eq!(render(&mut a, 150), render(&mut b, 150), "key lock off, +4 %");
}

/// 3. No loop is silent across a master change, a join or a leave: each loop alone, the output level above a floor in every block.
#[test]
fn no_loop_is_silent_across_a_master_change_a_join_or_a_leave() {
    for k in [0usize, 3, 7] {
        let mut e = rig_with(8, true);
        solo(&mut e, k);
        let _ = render(&mut e, 20);
        e.set_clock_bpm(BPM * 1.06);
        let after = render(&mut e, 80);
        for (i, blk) in after.chunks(2 * BLOCK).enumerate() {
            assert!(rms(blk) > 0.005, "loop {k}: silent block {i} after the change (rms {})", rms(blk));
        }
        // a leave (stop on the beat is the loop's own business: here the instant stop) and a join (trigger again)
        e.loopdecks[0].as_mut().unwrap().lanes[k].rec.trigger(true);
        let _ = render(&mut e, 40);
        e.loopdecks[0].as_mut().unwrap().lanes[k].rec.trigger(true);
        let rejoin = render(&mut e, 80);
        let tail: Vec<f32> = rejoin.chunks(2 * BLOCK).skip(40).flatten().copied().collect();
        assert!(rms(&tail) > 0.01, "loop {k} is back after a leave and a join (rms {})", rms(&tail));
    }
}

/// Zero crossings per second of the left channel (a pitch estimate good to about 0.5 % for a tone).
fn tone_hz(v: &[f32]) -> f64 {
    let l: Vec<f32> = v.chunks(2).map(|f| f[0]).collect();
    let z = l.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count();
    z as f64 / (l.len() as f64 / SR as f64)
}

/// 4. In tune: after a 6 % change every loop keeps the pitch it was recorded with (the plain speed change would put it 6 % up).
#[test]
fn loops_of_different_pitch_keep_their_pitch_after_a_tempo_change() {
    for k in [0usize, 2, 5, 7] {
        let mut e = rig_with(8, true);
        solo(&mut e, k);
        let before = tone_hz(&render(&mut e, 100));
        e.set_clock_bpm(BPM * 1.06);
        let _ = render(&mut e, 80);
        let after = tone_hz(&render(&mut e, 100));
        let r = after / before;
        assert!((r - 1.0).abs() < 0.01, "loop {k}: pitch ratio after/before {r:.4} (plain speed change would be 1.06)");
    }
}

/// 6. No allocation through a change, a join, a leave and the key lock switch.
#[test]
fn no_allocation_through_change_join_leave_and_the_key_lock_switch() {
    let (_a, _b) = crate::rt::tests::alloc::both_locks();
    let mut e = rig_with(8, true);
    let mut buf = vec![0.0f32; 2 * BLOCK];
    for _ in 0..30 {
        e.render(&mut buf, 2);
    }
    let n = crate::rt::tests::alloc::count_on_this_thread(|| {
        e.set_clock_bpm(BPM * 1.06);
        for i in 0..200 {
            if i == 60 {
                e.loopdecks[0].as_mut().unwrap().lanes[2].rec.trigger(true);
            }
            if i == 100 {
                e.loopdecks[0].as_mut().unwrap().lanes[2].rec.trigger(true);
            }
            if i == 140 {
                for d in 0..2 {
                    e.decks[d].loop_keylock = false;
                }
            }
            e.render(&mut buf, 2);
        }
    });
    assert!(n.is_none() || n == Some(0), "{n:?} allocations on the audio path");
}

/// 8. Pool: loops at six different speeds on one deck: five stretchers (the pool) and one plain loop, no silence.
#[test]
fn six_speeds_on_one_deck_take_five_stretchers_and_one_plain_loop() {
    let mut e = rig_with(6, true);
    // loops recorded at five different tempos: each loop's length in beats stays 8, its frames differ
    for k in 0..6 {
        let n = (8.0 * 60.0 / (BPM * (1.0 + 0.03 * k as f64)) * SR as f64) as usize;
        let l = &mut e.loopdecks[0].as_mut().unwrap().lanes[k].rec;
        let _ = l.install(bufs(n, 0.011 + 0.0031 * k as f32), n, 8.0);
        l.playing = true;
    }
    solo_deck_a_only(&mut e);
    e.set_clock_bpm(BPM * 1.2);
    let out = render(&mut e, 150);
    let ld = e.loopdecks[0].as_ref().unwrap();
    assert_eq!(ld.shared.as_ref().unwrap().live_groups(), 5, "the pool is five stretchers");
    for (i, blk) in out.chunks(2 * BLOCK).enumerate().skip(40) {
        assert!(rms(blk) > 0.005, "silent block {i}");
    }
}

fn solo_deck_a_only(e: &mut Engine) {
    for l in e.loopdecks[1].as_mut().unwrap().lanes.iter_mut() {
        l.rec.playing = false;
    }
}

/// 7. Control timing (a measurement, not a gate): how long after an instant stop the loop's sound is gone, in frames (the design says about the
/// stretcher's delay plus a fade).
#[test]
fn an_instant_stop_is_heard_about_the_stretcher_delay_late() {
    let mut e = rig_with(8, true);
    solo(&mut e, 0);
    e.set_clock_bpm(BPM * 1.06);
    let _ = render(&mut e, 80);
    e.loopdecks[0].as_mut().unwrap().lanes[0].rec.trigger(true); // instant (the deck's trigger mode is INSTANT in the rig)
    let out = render(&mut e, 40);
    let mut gone = None;
    for (i, blk) in out.chunks(2 * BLOCK).enumerate() {
        if rms(blk) < 0.001 {
            gone = Some(i);
            break;
        }
    }
    let ms = gone.map(|i| i as f64 * 10.0);
    eprintln!("instant stop: silent after {ms:?} ms (delay about {} frames)", e.loopdecks[0].as_ref().unwrap().shared.as_ref().unwrap().delay_of(0));
    let ms = ms.expect("the loop went silent");
    assert!(ms >= 50.0 && ms <= 200.0, "gone after {ms} ms, expected about the stretcher's delay (90-130 ms)");
}

/// 7b. The fallback: with two loops in a group, an instant stop of one takes it out of the sound within the fade (about 50 ms), not the stretcher's delay;
/// the other loop is still heard.
#[test]
fn the_fallback_takes_a_stopped_loop_out_within_the_fade_and_keeps_the_others() {
    let mut e = rig_with(8, true);
    for d in 0..2 {
        e.loopdecks[d].as_mut().unwrap().shared.as_mut().unwrap().instant = true;
        for (j, l) in e.loopdecks[d].as_mut().unwrap().lanes.iter_mut().enumerate() {
            if d != 0 || j > 1 {
                l.rec.playing = false;
            }
        }
    }
    e.set_clock_bpm(BPM * 1.06);
    let _ = render(&mut e, 80);
    e.loopdecks[0].as_mut().unwrap().lanes[0].rec.trigger(true);
    let out = render(&mut e, 40);
    // loop 1 plays on: the sound never goes silent, and loop 0's tone (0.011 rad per frame) is gone from about 80 ms on
    for (i, blk) in out.chunks(2 * BLOCK).enumerate() {
        assert!(rms(blk) > 0.005, "silent block {i}");
    }
    let hz0 = 0.011 * SR as f64 / std::f64::consts::TAU;
    let late: Vec<f32> = out.chunks(2 * BLOCK).skip(12).flatten().copied().collect();
    let hz = tone_hz(&late);
    let hz1 = (0.011 + 0.0031) * SR as f64 / std::f64::consts::TAU;
    assert!((hz - hz1).abs() < (hz - hz0).abs(), "the remaining sound is loop 1's ({hz:.1} Hz, loop 0 {hz0:.1}, loop 1 {hz1:.1})");
}

/// 9. The budget (a speed gate, run alone and in release): 16 loops over two Loop Decks, a 6 % master change: mean at most 1.0 ms, peak of the first 20
/// blocks at most 4 ms (the mini PC). Median of three runs.
#[test]
#[ignore = "perf-gate: release-only speed gate, run alone"]
fn sixteen_loops_through_a_six_percent_change_stay_inside_the_budget() {
    let _stall = crate::workpool::STALL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut means = Vec::new();
    let mut peaks = Vec::new();
    let mut p99s = Vec::new();
    for _ in 0..3 {
        let mut e = rig_with(8, true);
        e.set_clock_bpm(BPM * 1.06);
        let first = blocks(&mut e, 20);
        let st = stats(&blocks(&mut e, 400));
        means.push(st.0);
        p99s.push(st.1);
        peaks.push(first.iter().cloned().fold(0.0, f64::max));
    }
    for v in [&mut means, &mut peaks, &mut p99s] {
        v.sort_by(|a, b| a.total_cmp(b));
    }
    eprintln!("shared, 16 loops, +6 %: mean {:.3} p99 {:.3} peak of first 20 blocks {:.2} ms (medians of 3)", means[1], p99s[1], peaks[1]);
    assert!(means[1] <= 1.0, "mean {:.3} ms", means[1]);
    assert!(peaks[1] <= 4.0, "peak {:.2} ms", peaks[1]);
}

fn median(v: &mut Vec<f64>) -> f64 {
    v.sort_by(|a, b| a.total_cmp(b));
    v[v.len() / 2]
}

fn peak_of(v: &[f64]) -> f64 {
    v.iter().cloned().fold(0.0, f64::max)
}

/// The budget table (a measurement, not a gate; runs only with HARVESTA_BUDGET=1, alone, release): 16 loops over two Loop Decks, a 6 % master change.
/// Writes hv231-budget.txt in the temp folder. Per row, the median of 3 runs: mean and p99 of 400 blocks after the change, the peak of the first 20 blocks
/// after it, and the stretcher starts the pool made.
#[test]
fn the_budget_table() {
    if std::env::var_os("HARVESTA_BUDGET").is_none() {
        return;
    }
    let _stall = crate::workpool::STALL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    // (name, shared, split, instant, change)
    let rows: [(&str, bool, bool, bool, bool); 5] = [
        ("0 plain, 16 loops at the clock tempo (no change)", false, true, false, false),
        ("1 int.63 per-loop stretchers (+6 %)", false, true, false, true),
        ("2 shared, no fix B, summed path (+6 %)", true, false, false, true),
        ("3 shared + fix B, summed path (+6 %)", true, true, false, true),
        ("4 shared + fix B + fallback (+6 %)", true, true, true, true),
    ];
    let mut out = String::from("row | mean ms | p99 ms | peak of first 20 blocks ms | stretcher starts (pool, both decks)\n");
    for (name, shared, split, instant, change) in rows {
        let (mut means, mut p99s, mut peaks, mut primes) = (Vec::new(), Vec::new(), Vec::new(), 0u64);
        for _ in 0..3 {
            let mut e = rig_opts(8, shared, split, instant);
            if change {
                e.set_clock_bpm(BPM * 1.06);
            }
            let first = blocks(&mut e, 20);
            let st = stats(&blocks(&mut e, 400));
            means.push(st.0);
            p99s.push(st.1);
            peaks.push(peak_of(&first));
            primes = (0..2).filter_map(|d| e.loopdecks[d].as_ref().and_then(|l| l.shared.as_ref()).map(|sh| sh.primes())).sum();
        }
        out += &format!("{name} | {:.3} | {:.3} | {:.2} | {}\n", median(&mut means), median(&mut p99s), median(&mut peaks), if shared { primes.to_string() } else { "n/a".to_string() });
    }
    // 5: one loop stopped by hand while the other seven of its deck stretch: the cost of the gesture (peak of the 20 blocks after it)
    for (name, instant) in [("5a gesture, summed path", false), ("5b gesture, fallback", true)] {
        let (mut peaks, mut means) = (Vec::new(), Vec::new());
        for _ in 0..3 {
            let mut e = rig_opts(8, true, true, instant);
            e.set_clock_bpm(BPM * 1.06);
            let _ = blocks(&mut e, 300);
            e.loopdecks[0].as_mut().unwrap().lanes[0].rec.trigger(true);
            let after = blocks(&mut e, 20);
            peaks.push(peak_of(&after));
            means.push(after.iter().sum::<f64>() / after.len() as f64);
        }
        out += &format!("{name} | mean of the 20 blocks after {:.3} | peak {:.2}\n", median(&mut means), median(&mut peaks));
    }
    eprintln!("{out}");
    let _ = std::fs::write(std::env::temp_dir().join("hv231-budget.txt"), out);
}

/// Level of a sinusoid at `hz` in the left channel of `v` (interleaved stereo).
fn goertzel_left(v: &[f32], hz: f64) -> f64 {
    let w = std::f64::consts::TAU * hz / SR as f64;
    let (mut re, mut im) = (0.0f64, 0.0f64);
    let mut n = 0usize;
    for (i, f) in v.chunks(2).enumerate() {
        re += f[0] as f64 * (w * i as f64).cos();
        im += f[0] as f64 * (w * i as f64).sin();
        n += 1;
    }
    (re * re + im * im).sqrt() / n.max(1) as f64 * 2.0
}

/// The gesture latency (a measurement; runs only with HARVESTA_BUDGET=1): loop 0 is a 1.5 kHz tone, loop 1 an 84 Hz tone, both in one group at +6 %;
/// loop 0 is stopped by hand; the time until its tone is below -6 dB and below -20 dB of what it was, for the summed path (without and with fix B) and
/// the fallback. In ms and in beats at 124 BPM (484 ms).
#[test]
fn the_gesture_latency_table() {
    if std::env::var_os("HARVESTA_BUDGET").is_none() {
        return;
    }
    let _stall = crate::workpool::STALL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let n = (8.0 * 60.0 / BPM * SR as f64) as usize;
    let mut text = String::from("path | -6 dB after ms (beats) | -20 dB after ms (beats)\n");
    for (name, split, instant) in [("summed, no fix B", false, false), ("summed + fix B", true, false), ("fallback + fix B", true, true), ("fallback, no fix B", false, true)] {
        let mut e = rig_opts(2, true, split, instant);
        for d in 0..2 {
            for (j, l) in e.loopdecks[d].as_mut().unwrap().lanes.iter_mut().enumerate() {
                if d == 0 && j == 0 {
                    let _ = l.rec.install(bufs(n, 0.2), n, 8.0);
                    l.rec.playing = true;
                } else if d != 0 || j > 1 {
                    l.rec.playing = false;
                }
            }
        }
        e.set_clock_bpm(BPM * 1.06);
        let pre = render(&mut e, 120);
        let hz = 0.2 * SR as f64 / std::f64::consts::TAU;
        let before = goertzel_left(&pre[pre.len() - 2 * BLOCK * 20..], hz);
        e.loopdecks[0].as_mut().unwrap().lanes[0].rec.trigger(true);
        let after = render(&mut e, 40);
        // 10 ms windows every 2.5 ms
        let step = (SR as f64 * 0.0025) as usize;
        let win = 2 * BLOCK;
        let env: Vec<f64> = (0..).map(|i| i * step * 2).take_while(|s| s + win <= after.len()).map(|s| goertzel_left(&after[s..s + win], hz)).collect();
        let first_below = |thr: f64| -> Option<f64> {
            (0..env.len()).find(|&i| env[i..].iter().all(|v| *v < thr * before)).map(|i| i as f64 * 2.5 + 5.0)
        };
        let f = |o: Option<f64>| o.map_or("not within 400 ms".to_string(), |ms| format!("{ms:.1} ({:.2})", ms / 483.9));
        text += &format!("{name} | {} | {} (level before the stop {before:.3})\n", f(first_below(0.5)), f(first_below(0.1)));
    }
    eprintln!("{text}");
    let _ = std::fs::write(std::env::temp_dir().join("hv231-latency.txt"), text);
}

// ---- on-beat events (approach B): the shared path against the per-loop path (HARVESTA_LOOP_SHARED=0), in rendered sample positions ----

const STEP: usize = 48; // 1 ms

/// Frames until the next whole beat (`bar`: bar line) of the Master Clock, read from loop 0 of deck A.
fn gap_frames(e: &Engine, bar: bool) -> f64 {
    let (_, qb) = e.loopdecks[0].as_ref().unwrap().lanes[0].rec.pending_kind();
    let inc = e.clock_bpm / 60.0 / SR as f64;
    if bar { (((qb / 4.0).floor() + 1.0) * 4.0 - qb) / inc } else { ((qb.floor() + 1.0) - qb) / inc }
}

fn render_frames(e: &mut Engine, frames: usize) -> Vec<f32> {
    let mut all = Vec::with_capacity(frames * 2);
    let mut buf = vec![0.0f32; 2 * STEP];
    for _ in 0..frames / STEP {
        e.render(&mut buf, 2);
        all.extend_from_slice(&buf);
    }
    all
}

/// Renders in 1 ms steps until `target` frames before the next beat (bar), runs `press` there, then renders `after` frames; returns them.
fn press_before(e: &mut Engine, target: f64, bar: bool, press: impl FnOnce(&mut Engine), after: usize) -> Vec<f32> {
    let mut buf = vec![0.0f32; 2 * STEP];
    while gap_frames(e, bar) <= target + 2.0 * STEP as f64 {
        e.render(&mut buf, 2);
    }
    while gap_frames(e, bar) > target {
        e.render(&mut buf, 2);
    }
    press(e);
    render_frames(e, after)
}

/// Index (frames) of the first frame whose left channel is above `thr`, and one past the last such frame.
fn loud_span(v: &[f32], thr: f32) -> Option<(usize, usize)> {
    let l: Vec<f32> = v.chunks(2).map(|f| f[0].abs()).collect();
    let a = l.iter().position(|x| *x > thr)?;
    let b = l.iter().rposition(|x| *x > thr)? + 1;
    Some((a, b))
}

/// Loop 0 of deck A alone, `playing` as asked, at +6 %; `shared` or the per-loop path.
fn solo_rig(shared: bool, playing: bool) -> Engine {
    let mut e = rig_opts(1, shared, true, true);
    solo(&mut e, 0);
    e.set_clock_bpm(BPM * 1.06);
    let _ = render_frames(&mut e, 48_000 / 2);
    e.loopdecks[0].as_mut().unwrap().lanes[0].rec.playing = playing;
    let _ = render_frames(&mut e, 4800);
    e
}

/// An on-beat START lands on the same sample as on the per-loop path (the new loop starts in its own plain sound; the stretched one joins later).
#[test]
fn an_on_beat_start_lands_within_a_millisecond_of_the_per_loop_path() {
    let mut at = [0usize; 2];
    for (i, shared) in [false, true].into_iter().enumerate() {
        let mut e = solo_rig(shared, false);
        let out = press_before(&mut e, 14_400.0, false, |e| e.loopdecks[0].as_mut().unwrap().lanes[0].rec.trigger(false), 24_000);
        at[i] = loud_span(&out, 0.002).expect("the loop starts").0;
    }
    eprintln!("on-beat start: per-loop at frame {}, shared at {}", at[0], at[1]);
    assert!((at[0] as i64 - at[1] as i64).abs() <= 48, "start differs by {} samples", at[0] as i64 - at[1] as i64);
}

/// An on-beat STOP pressed 300 ms before the beat ends on the same sample as on the per-loop path (the loop's own stretcher is cut at the frame).
#[test]
fn an_on_beat_stop_pressed_early_lands_within_a_millisecond_of_the_per_loop_path() {
    let mut end = [0usize; 2];
    for (i, shared) in [false, true].into_iter().enumerate() {
        let mut e = solo_rig(shared, true);
        let out = press_before(&mut e, 14_400.0, false, |e| e.loopdecks[0].as_mut().unwrap().lanes[0].rec.trigger(false), 30_000);
        end[i] = loud_span(&out, 0.002).expect("the loop plays until the beat").1;
    }
    eprintln!("on-beat stop 300 ms ahead: per-loop ends at frame {}, shared at {}", end[0], end[1]);
    assert!((end[0] as i64 - end[1] as i64).abs() <= 48, "stop differs by {} samples", end[0] as i64 - end[1] as i64);
}

/// The sweep: a stop pressed 1..300 ms before the beat; the end of the sound against the per-loop path in samples (a table, printed and written to
/// hv231-sweep.txt). From 50 ms on it is within 1 ms; closer it is bounded by the shortened fade, 8 ms.
#[test]
fn the_press_sweep_of_an_on_beat_stop_stays_inside_its_bounds() {
    let mut table = String::from("press before the beat ms | per-loop end frame | shared end frame | error samples | error ms\n");
    let mut worst_close = 0i64;
    let mut worst_far = 0i64;
    for ms in [1usize, 3, 5, 10, 20, 30, 40, 50, 60, 100, 300] {
        let mut end = [0i64; 2];
        for (i, shared) in [false, true].into_iter().enumerate() {
            let mut e = solo_rig(shared, true);
            let out = press_before(&mut e, (ms * 48) as f64, false, |e| e.loopdecks[0].as_mut().unwrap().lanes[0].rec.trigger(false), 30_000);
            end[i] = loud_span(&out, 0.002).expect("plays until the beat").1 as i64;
        }
        let err = end[1] - end[0];
        table += &format!("{ms} | {} | {} | {err} | {:.2}\n", end[0], end[1], err as f64 / 48.0);
        if ms <= 50 {
            worst_close = worst_close.max(err.abs());
        } else {
            worst_far = worst_far.max(err.abs());
        }
    }
    eprintln!("{table}");
    let _ = std::fs::write(std::env::temp_dir().join("hv231-sweep.txt"), &table);
    assert!(worst_far <= 48, "presses 60 ms or more ahead: error {worst_far} samples");
    assert!(worst_close <= 384, "presses within 50 ms: error {worst_close} samples (8 ms = 384)");
}

/// An on-beat SWAP at the bar: the new loop (a 1.5 kHz tone in place of the 84 Hz one) starts on the same sample as on the per-loop path.
#[test]
fn a_bar_swap_lands_within_a_millisecond_of_the_per_loop_path() {
    let n = (8.0 * 60.0 / BPM * SR as f64) as usize;
    let mut at = [0usize; 2];
    for (i, shared) in [false, true].into_iter().enumerate() {
        let mut e = solo_rig(shared, true);
        let out = press_before(
            &mut e,
            14_400.0,
            true,
            |e| {
                let l = crate::looprec::LoopLoad { bufs: bufs(n, 0.2), len: n, beats: 8.0, trim: (0, 0) };
                let _ = e.loopdecks[0].as_mut().unwrap().lanes[0].rec.queue_swap(Box::new(l));
            },
            60_000,
        );
        // the 1.5 kHz tone's first strong window (5 ms, every 0.5 ms)
        let hz = 0.2 * SR as f64 / std::f64::consts::TAU;
        let l: Vec<f32> = out.chunks(2).map(|f| f[0]).collect();
        let win = 240;
        let lv = |a: usize| {
            let w = std::f64::consts::TAU * hz / SR as f64;
            let (mut re, mut im) = (0.0f64, 0.0f64);
            for (j, x) in l[a..a + win].iter().enumerate() {
                re += *x as f64 * (w * j as f64).cos();
                im += *x as f64 * (w * j as f64).sin();
            }
            (re * re + im * im).sqrt() / win as f64 * 2.0
        };
        at[i] = (0..l.len() - win).step_by(24).find(|&a| lv(a) > 0.05).expect("the new loop is heard");
    }
    eprintln!("bar swap: per-loop new loop at frame {}, shared at {}", at[0], at[1]);
    assert!((at[0] as i64 - at[1] as i64).abs() <= 48, "swap differs by {} samples", at[0] as i64 - at[1] as i64);
}

/// 16 loops over two Loop Decks, quantised stops pressed 120 ms apart before one beat (three on each deck): every one finds a spare stretcher
/// (pool of five): no late event, and the splits are counted.
#[test]
fn quantised_presses_over_sixteen_loops_find_a_spare_stretcher_every_time() {
    let mut e = rig_with(8, true);
    e.set_clock_bpm(BPM * 1.06);
    for d in 0..2 {
        e.loopdecks[d].as_mut().unwrap().shared.as_mut().unwrap().instant = true;
    }
    let _ = render_frames(&mut e, 24_000);
    let mut pressed = 0;
    let mut buf = vec![0.0f32; 2 * STEP];
    while gap_frames(&e, false) <= 3.0 * 5760.0 + 2.0 * STEP as f64 {
        e.render(&mut buf, 2);
    }
    for k in 0..3 {
        // wait until 120 ms * (3 - k) + 60 ms before the beat
        while gap_frames(&e, false) > (3 - k) as f64 * 5760.0 + 2880.0 {
            e.render(&mut buf, 2);
        }
        for d in 0..2 {
            e.loopdecks[d].as_mut().unwrap().lanes[k].rec.trigger(false);
            pressed += 1;
        }
    }
    let _ = render_frames(&mut e, 48_000);
    let (mut late, mut split) = (0, 0);
    for d in 0..2 {
        let sh = e.loopdecks[d].as_ref().unwrap().shared.as_ref().unwrap();
        late += sh.late_events;
        split += sh.split_events;
    }
    eprintln!("{pressed} presses: {split} split out, {late} late");
    assert_eq!(late, 0, "no press may be heard late with a pool of five");
    assert_eq!(split, pressed, "every press was split out");
}

/// The trim blend (a measurement; the difference is documented in the note): a trim that silences the part of the loop the playhead is in is set; the
/// level (RMS, 1 ms windows) falls over about 8 ms on the per-loop path (the blend); on the shared path the new trim is in the stretcher's input at
/// once, and the level falls later and over the stretcher's window. Writes hv231-trim.txt.
#[test]
fn the_trim_change_on_the_shared_path_against_the_per_loop_blend() {
    let mut text = String::from("path | level falls below 90 % after ms | below 10 % after ms | fall time 90 -> 10 % ms\n");
    for (name, shared) in [("per-loop (8 ms blend)", false), ("shared (in the feed)", true)] {
        let mut e = solo_rig(shared, true);
        let mut buf = vec![0.0f32; 2 * STEP];
        // wait for a playhead between 1 and 4 beats into the loop
        loop {
            let l = &e.loopdecks[0].as_ref().unwrap().lanes[0].rec;
            let ph = (l.pending_kind().1 - l.anchor).rem_euclid(l.beats);
            if (1.0..4.0).contains(&ph) {
                break;
            }
            e.render(&mut buf, 2);
        }
        let before = render_frames(&mut e, 48 * 30);
        let ph = {
            let l = &e.loopdecks[0].as_ref().unwrap().lanes[0].rec;
            (l.pending_kind().1 - l.anchor).rem_euclid(l.beats)
        };
        let new_start = ((ph + 1.5) * 16.0).ceil() as u16;
        e.loopdecks[0].as_mut().unwrap().lanes[0].rec.set_trim(new_start, 0);
        let after = render_frames(&mut e, 48 * 300);
        let env = |v: &[f32]| -> Vec<f64> { v.chunks(2 * STEP).map(|w| (w.iter().map(|x| (*x as f64).powi(2)).sum::<f64>() / w.len() as f64).sqrt()).collect() };
        let base = { let b = env(&before); b.iter().sum::<f64>() / b.len() as f64 };
        let e_after = env(&after);
        let first = |thr: f64| e_after.iter().position(|x| *x < thr * base).map(|i| i as f64 + 1.0);
        let (a, b) = (first(0.9), first(0.1));
        text += &format!("{name} | {a:?} | {b:?} | {:?}\n", a.zip(b).map(|(a, b)| b - a));
    }
    eprintln!("{text}");
    let _ = std::fs::write(std::env::temp_dir().join("hv231-trim.txt"), &text);
}
