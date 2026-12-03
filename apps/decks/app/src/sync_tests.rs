//! Long-run tests of Beat Sync. The decks' playheads are moved with `Engine::step_silent`, which
//! runs the same control logic (`control_block`: tempo master, Master Clock, SYNC, phase lock) and
//! the same `Deck::advance` as `render_block`; only the sound is left out, so hours of playing take
//! seconds. `silent_steps_match_the_real_render` shows the two agree.

use std::sync::Arc;

use crate::engine::{Engine, NDECKS};
use crate::track::Track;

const OUT_SR: f32 = 48000.0;
const BLOCK: usize = 512;

/// A track of `secs` seconds that carries no sound (the silent steps never read it) with a beat
/// grid of `bpm` whose first beat is at `offset` seconds.
fn long_track(secs: f64, bpm: f64, offset: f64, sr: u32) -> Arc<Track> {
    let frames = (secs * sr as f64) as usize;
    Arc::new(Track {
        title: format!("{bpm}"),
        artist: String::new(),
        sr,
        data: Vec::new(),
        frames,
        bpm,
        grid_offset: offset * sr as f64,
        auto_bpm: bpm,
        auto_grid: offset * sr as f64,
        stream: None, wave: Vec::new(),
        key: None,
    })
}

/// Beat phase difference between two decks, as milliseconds at the tempo they play.
fn gap_ms(e: &Engine, a: usize, b: usize) -> f64 {
    let mut d = e.decks[a].phase() - e.decks[b].phase();
    if d > 0.5 {
        d -= 1.0;
    }
    if d < -0.5 {
        d += 1.0;
    }
    d.abs() * 60.0 / e.decks[a].bpm().unwrap_or(120.0) * 1000.0
}

/// Deck A (the master) plays; deck B is synced to it and starts playing.
fn two_decks(bpm_a: f64, bpm_b: f64, secs: f64) -> Engine {
    let mut e = Engine::new(OUT_SR);
    e.decks[0].load(long_track(secs, bpm_a, 0.37, 44100), Some(0));
    e.decks[1].load(long_track(secs, bpm_b, 0.1234, 44100), Some(1));
    e.decks[0].playing = true;
    e.step_silent(BLOCK);
    assert_eq!(e.master_deck, Some(0));
    // deck B joins out of phase, SYNC on, then plays
    e.decks[1].pos = 5.55 * 44100.0;
    e.decks[1].sync = true;
    e.decks[1].playing = true;
    e
}

/// Worst phase gap (ms) over `blocks` blocks, calling `each` before every block.
fn run(e: &mut Engine, blocks: u64, mut each: impl FnMut(&mut Engine, u64)) -> f64 {
    let mut worst = 0.0f64;
    for b in 0..blocks {
        each(e, b);
        e.step_silent(BLOCK);
        worst = worst.max(gap_ms(e, 0, 1));
    }
    worst
}

#[test]
fn three_hours_at_a_fractional_tempo_stay_within_a_millisecond() {
    // 123.47 against 128 BPM: the slave runs 3.67 % faster than its own track. The tracks are
    // 3.2 hours long and play from the start to the 3 hour mark.
    let secs = 3.2 * 3600.0;
    let mut e = two_decks(128.0, 123.47, secs);
    let blocks = (3.0 * 3600.0 * OUT_SR as f64 / BLOCK as f64) as u64;
    let t0 = std::time::Instant::now();
    let worst = run(&mut e, blocks, |_, _| {});
    eprintln!("3 hours, 123.47 vs 128 BPM: worst phase gap {worst:.4} ms ({:.1} s to simulate)", t0.elapsed().as_secs_f64());
    assert!(worst < 1.0, "worst phase gap {worst} ms");
    let (a, b) = (e.decks[0].bpm().unwrap(), e.decks[1].bpm().unwrap());
    assert!((a - b).abs() < 1e-4, "tempo {a} vs {b}");
    assert!(e.decks[0].playing && e.decks[1].playing, "still playing at the 3 hour mark");
    assert!(e.decks[1].pos > 3.0 * 3600.0 * 44100.0 * 0.9, "the slave played its track, not a loop");
}

#[test]
fn tempo_changes_on_the_master_mid_run() {
    let secs = 1.6 * 3600.0;
    let mut e = two_decks(128.0, 123.47, secs);
    let blocks = (1.5 * 3600.0 * OUT_SR as f64 / BLOCK as f64) as u64;
    let per_min = (60.0 * OUT_SR as f64 / BLOCK as f64) as u64;
    let mut changes = 0;
    let worst = run(&mut e, blocks, |e, b| {
        if b % per_min == 0 && b > 0 {
            changes += 1;
            match changes % 4 {
                // fader moves: jumps, then a slow ramp of the fader over 20 s, a bend and the end of it
                1 => e.decks[0].tempo = 0.37,
                2 => e.decks[0].tempo = -0.61,
                3 => e.decks[0].bend = 0.04,
                _ => {
                    e.decks[0].bend = 0.0;
                    e.decks[0].tempo = 0.0;
                }
            }
        }
        // a continuous fader ramp in between (one block's step each)
        if b % per_min > per_min / 2 && b % per_min < per_min / 2 + 1500 {
            e.decks[0].tempo = (e.decks[0].tempo + 0.0004).min(1.0);
        }
    });
    eprintln!("master tempo changes: {changes} changes, worst phase gap {worst:.4} ms");
    assert!(changes > 80);
    assert!(worst < 1.0, "worst phase gap {worst} ms");
    let (a, b) = (e.decks[0].bpm().unwrap(), e.decks[1].bpm().unwrap());
    assert!((a - b).abs() < 1e-4, "tempo {a} vs {b}");
}

#[test]
fn loops_and_beat_jumps_on_the_slave() {
    let secs = 1.2 * 3600.0;
    let mut e = two_decks(128.0, 123.47, secs);
    e.step_silent(BLOCK);
    let blocks = (1.0 * 3600.0 * OUT_SR as f64 / BLOCK as f64) as u64;
    let per_10s = (10.0 * OUT_SR as f64 / BLOCK as f64) as u64;
    let mut worst_after = 0.0f64;
    let mut worst_all = 0.0f64;
    let mut worst_hit = 0.0f64;
    let mut events = 0;
    for b in 0..blocks {
        let k = b % (per_10s * 6);
        // every minute: a loop with SNAP, left again, jumps by whole beats, a jump with QUANT off
        // and not whole beats, a loop that is not on the grid
        if b > 0 && k % per_10s == 0 {
            events += 1;
            e.push_switches();
            let d = &mut e.decks[1];
            match k / per_10s {
                0 => {
                    d.set_loop_idx(7);
                    d.start_auto_loop();
                }
                1 => d.loop_off(),
                2 => d.beat_jump(16.0),
                3 => d.beat_jump(-4.0),
                4 => {
                    // a jump of 2.37 beats: the deck is off the beat; BeatSync brings it back
                    d.pos += 2.37 * d.beat_len();
                }
                _ => {
                    // a loop set without SNAP, out of the grid, then left
                    e.snap = false;
                    e.push_switches();
                    let d = &mut e.decks[1];
                    d.pos += 0.31 * d.beat_len();
                    d.set_loop_idx(6);
                    d.start_auto_loop();
                    e.decks[1].loop_off();
                    e.snap = true;
                    e.push_switches();
                }
            }
            // how far the event itself put the deck off the beat, before the next block corrects it
            worst_hit = worst_hit.max(gap_ms(&e, 0, 1));
        }
        e.step_silent(BLOCK);
        let g = gap_ms(&e, 0, 1);
        worst_all = worst_all.max(g);
        // after an event, a few blocks for the correction; then the beat is back
        if k % per_10s > 4 {
            worst_after = worst_after.max(g);
        }
    }
    eprintln!("slave loops/jumps: {events} events, the worst put the deck {worst_hit:.1} ms off, worst gap after the next block {worst_all:.3} ms, {worst_after:.4} ms otherwise");
    assert!(worst_hit > 100.0, "the events did not disturb the phase ({worst_hit} ms)");
    assert!(events > 300);
    assert!(worst_after < 1.0, "worst phase gap {worst_after} ms outside the correction");
    // the correction itself: never more than a beat out, and the tempo never left the master's
    assert!(worst_all < 60.0 / 123.47 * 1000.0 / 2.0);
    let (a, b) = (e.decks[0].bpm().unwrap(), e.decks[1].bpm().unwrap());
    assert!((a - b).abs() < 1e-4, "tempo {a} vs {b}");
}

#[test]
fn a_small_error_is_slewed_in_without_a_jump() {
    let mut e = two_decks(128.0, 123.47, 1200.0);
    run(&mut e, 400, |_, _| {});
    assert!(gap_ms(&e, 0, 1) < 0.01);
    // knock the slave 8 ms late (a nudge by hand, say): below the snap threshold
    let d = &mut e.decks[1];
    d.pos -= 0.008 * d.track.as_ref().unwrap().sr as f64 * d.speed();
    let start = gap_ms(&e, 0, 1);
    assert!((start - 8.0).abs() < 0.1, "{start}");
    let mut max_trim = 0.0f64;
    let mut worst_jump = 0.0f64;
    let mut at_half_second = f64::NAN;
    let mut at_three = f64::NAN;
    for b in 0..(4.0 * OUT_SR as f64 / BLOCK as f64) as usize {
        let before = e.decks[1].pos;
        e.step_silent(BLOCK);
        let d = &e.decks[1];
        // the playhead moves a block's worth of the tempo it plays at, never more than the rate
        // correction allows: no jump
        let own = BLOCK as f64 * d.speed() * 44100.0 / OUT_SR as f64;
        worst_jump = worst_jump.max(((d.pos - before) - own).abs() / own);
        max_trim = max_trim.max(d.trim.abs());
        let t = (b + 1) as f64 * BLOCK as f64 / OUT_SR as f64;
        if (0.5..0.52).contains(&t) {
            at_half_second = gap_ms(&e, 0, 1);
        }
        if (3.0..3.02).contains(&t) {
            at_three = gap_ms(&e, 0, 1);
        }
    }
    eprintln!("8 ms error: {at_half_second:.2} ms after 0.5 s, {at_three:.4} ms after 3 s; largest rate correction {:.3} %", max_trim * 100.0);
    assert!(worst_jump < 1e-9, "the playhead jumped ({worst_jump})");
    assert!(max_trim < 0.03 + 1e-6 + 0.0005);
    assert!(at_half_second < 4.0 && at_half_second > 1.0, "{at_half_second}");
    assert!(at_three < 0.05, "{at_three}");
    assert!(gap_ms(&e, 0, 1) < 0.01);
}

#[test]
fn a_track_loaded_on_a_synced_deck_joins_in_phase() {
    let mut e = two_decks(128.0, 123.47, 1200.0);
    run(&mut e, 2000, |_, _| {});
    assert!(gap_ms(&e, 0, 1) < 0.01);
    // load a track of another tempo and another grid onto deck B while the set goes on: the deck
    // stops (a load does), SYNC stays on and the tempo follows the master at once, stopped
    e.decks[1].load(long_track(1200.0, 117.9, 0.7731, 44100), Some(5));
    assert!(e.decks[1].sync && !e.decks[1].playing);
    e.step_silent(BLOCK);
    let want = 128.0;
    assert!((e.decks[1].bpm().unwrap() - want).abs() < 1e-4, "stopped, tempo {}", e.decks[1].bpm().unwrap());
    for _ in 0..100 {
        e.step_silent(BLOCK);
    }
    // cue it up somewhere off the beat and play: it lands on the master's beat in the first block
    e.decks[1].pos = 61.234 * 44100.0;
    e.decks[1].playing = true;
    e.step_silent(BLOCK);
    assert!(gap_ms(&e, 0, 1) < 0.01, "joined {} ms off", gap_ms(&e, 0, 1));
    let worst = run(&mut e, 20_000, |_, _| {});
    assert!(worst < 1.0, "{worst} ms");
    // and the master is never a deck that is only loaded
    e.decks[0].playing = false;
    e.step_silent(BLOCK);
    assert_eq!(e.master_deck, Some(1), "the playing synced deck takes over");
}

#[test]
fn the_beats_you_hear_coincide() {
    // Whole engine, with sound and the key lock running: deck A on the left, deck B (123.47 BPM,
    // 3.67 % faster than its own tempo, so stretched) on the right. The clicks of the two channels
    // are where the phase meter says they are: on top of each other.
    let mut e = Engine::new(OUT_SR);
    e.stretch_prepare();
    let a = crate::rt::tests::clicks(120.0, 128.0);
    let b = crate::rt::tests::clicks(120.0, 123.47);
    e.decks[0].load(a, Some(0));
    e.decks[1].load(b, Some(1));
    e.decks[0].keylock = true;
    e.decks[1].keylock = true;
    e.decks[0].pan = 0.0;
    e.decks[1].pan = 1.0;
    e.limiter_on = false;
    e.decks[0].playing = true;
    e.decks[0].loop_on = false;
    let mut buf = vec![0.0f32; 2 * BLOCK];
    e.render(&mut buf, 2);
    e.decks[1].loop_on = false;
    e.decks[1].pos = 9.3 * 44100.0;
    e.decks[1].sync = true;
    e.decks[1].playing = true;
    let (mut l, mut r) = (Vec::new(), Vec::new());
    let blocks = (90.0 * OUT_SR as f64 / BLOCK as f64) as usize;
    for _ in 0..blocks {
        e.render(&mut buf, 2);
        for f in buf.chunks(2) {
            l.push(f[0]);
            r.push(f[1]);
        }
    }
    assert!(e.decks[1].kl.as_ref().unwrap().engaged(), "deck B should be stretched");
    // the clicks of a channel: groups of samples above a threshold, with their centre of energy
    let clicks_of = |x: &[f32]| -> Vec<f64> {
        let mut out = Vec::new();
        let (mut e0, mut m0, mut last) = (0.0f64, 0.0f64, 0usize);
        for (i, v) in x.iter().enumerate() {
            if v.abs() > 0.02 {
                if e0 > 0.0 && i > last + 480 {
                    out.push(m0 / e0);
                    e0 = 0.0;
                    m0 = 0.0;
                }
                let p = (*v as f64).powi(2);
                e0 += p;
                m0 += p * i as f64;
                last = i;
            }
        }
        out
    };
    let (ca, cb) = (clicks_of(&l), clicks_of(&r));
    let mut worst = 0.0f64;
    let mut n = 0;
    for &t in &ca {
        if t < 10.0 * OUT_SR as f64 {
            continue;
        }
        let nearest = cb.iter().copied().min_by(|x, y| (x - t).abs().total_cmp(&(y - t).abs())).unwrap();
        worst = worst.max((nearest - t).abs() / OUT_SR as f64 * 1000.0);
        n += 1;
    }
    eprintln!("heard clicks: {n} compared, worst offset between the decks {worst:.3} ms");
    assert!(n > 100);
    assert!(worst < 1.0, "the clicks of the two decks are {worst} ms apart");
}

#[test]
fn the_master_follows_the_deck_on_air() {
    let mut e = Engine::new(OUT_SR);
    for d in 0..2 {
        e.decks[d].load(long_track(600.0, 126.0 + 2.0 * d as f64, 0.2, 44100), Some(d));
    }
    // off in a new install; the person's setup has it on
    e.on_air_master = true;
    e.xfader = -1.0; // deck A (left) only
    e.decks[0].playing = true;
    e.step_silent(BLOCK);
    assert_eq!(e.master_deck, Some(0));
    e.decks[1].sync = true;
    e.decks[1].playing = true;
    for _ in 0..10 {
        e.step_silent(BLOCK);
    }
    assert_eq!(e.master_deck, Some(0), "B plays but is not on air");
    // the crossfader goes over: B is heard, A is not
    e.xfader = 1.0;
    e.step_silent(BLOCK);
    assert_eq!(e.master_deck, Some(1), "the master moves to the deck on air");
    // B keeps the tempo it had; A, no longer synced to anything, plays on at its own
    assert!((e.decks[1].bpm().unwrap() - 126.0).abs() < 1e-6, "{}", e.decks[1].bpm().unwrap());
    assert!((e.master_bpm() - 126.0).abs() < 1e-6);
    assert!(gap_ms(&e, 0, 1) < 1.0);
}

#[test]
fn silent_steps_match_the_real_render() {
    // the same control logic and playhead movement as render_block, a few seconds of it
    let setup = || {
        let mut e = Engine::new(OUT_SR);
        let sr = 44100u32;
        let frames = 40 * sr as usize;
        let mk = |bpm: f64, off: f64| {
            Arc::new(Track {
                title: String::new(),
                artist: String::new(),
                sr,
                data: vec![0.0; frames * 2],
                frames,
                bpm,
                grid_offset: off * sr as f64,
                auto_bpm: bpm,
                auto_grid: off * sr as f64,
                stream: None, wave: Vec::new(),
                key: None,
            })
        };
        e.decks[0].load(mk(128.0, 0.37), Some(0));
        e.decks[1].load(mk(123.47, 0.1234), Some(1));
        e.decks[0].playing = true;
        e.decks[1].pos = 5.55 * sr as f64;
        e.decks[1].sync = true;
        e.decks[1].playing = true;
        e.decks[1].loop_idx = 5;
        e
    };
    let (mut a, mut b) = (setup(), setup());
    let mut buf = vec![0.0f32; 2 * BLOCK];
    for n in 0..800 {
        if n == 300 {
            for e in [&mut a, &mut b] {
                e.push_switches();
                e.decks[1].start_auto_loop();
            }
        }
        if n == 500 {
            for e in [&mut a, &mut b] {
                e.decks[1].loop_off();
            }
        }
        a.render(&mut buf, 2);
        b.step_silent(BLOCK);
    }
    for i in 0..2 {
        assert_eq!(a.decks[i].pos, b.decks[i].pos, "deck {i}");
        assert_eq!(a.decks[i].trim, b.decks[i].trim, "deck {i}");
    }
    assert_eq!(a.fx_clock, b.fx_clock);
    let _ = NDECKS;
}

#[test]
fn external_mixing_keeps_the_playing_deck_as_master_and_locks_the_phase() {
    // Live test 4 Nov: External mixing on the Xone:DB2, Only On-Air Decks can be Tempo Master on.
    // The internal channel faders are bypassed (here: down), so they must not decide who is on
    // air. Before the fix deck B took over as master when it started and kept its offset.
    let mut e = Engine::new(OUT_SR);
    e.mixing = crate::outputs::MixingMode::External;
    e.on_air_master = true; // the person's setting; a new install has it off
    for d in e.decks.iter_mut() {
        d.volume = 0.0;
    }
    e.decks[0].load(long_track(600.0, 128.0, 0.37, 44100), Some(0));
    e.decks[1].load(long_track(600.0, 123.47, 0.1234, 44100), Some(1));
    e.decks[0].playing = true;
    e.step_silent(BLOCK);
    assert_eq!(e.master_deck, Some(0), "the playing deck is master in External mode");
    // deck B joins out of phase, SYNC on, then plays
    e.decks[1].pos = 5.55 * 44100.0;
    e.decks[1].sync = true;
    e.decks[1].playing = true;
    let worst_after_start = run(&mut e, (10.0 * OUT_SR as f64 / BLOCK as f64) as u64, |_, _| {});
    assert_eq!(e.master_deck, Some(0), "deck A stays master when synced deck B starts");
    assert!(gap_ms(&e, 0, 1) < 1.0, "phase gap after 10 s: {} ms (worst {worst_after_start} ms)", gap_ms(&e, 0, 1));
    // Internal mixing with the faders down: nobody is heard, the old rule still applies
    e.mixing = crate::outputs::MixingMode::Internal;
    assert!(!e.on_air(0));
}

// ---- B14: sync and master semantics (review 1.F15, 1.F16, 1.F17) ------------------------------

/// Settings lines as the file holds them and as `Settings::load` hands them to `load_mixer_kv`.
fn settings_round_trip(from: &Engine, to: &mut Engine) {
    let text: String = crate::ui_master::mixer_kv(from).iter().map(|(k, v)| format!("{k}={v}\n")).collect();
    for line in text.lines() {
        let (k, v) = line.split_once('=').unwrap();
        crate::ui_master::load_mixer_kv(to, k, v);
    }
}

#[test]
fn sync_off_on_a_stopped_deck_returns_to_the_tempo_fader() {
    // 1.F15. No deck is master, so SYNC follows the Master Clock (120). The fader sits at +20 %
    // of its range; SYNC takes the deck to the clock, SYNC off puts it back on the fader.
    let mut e = Engine::new(OUT_SR);
    e.clock_bpm = 120.0;
    e.decks[1].load(long_track(600.0, 135.0, 0.1, 44100), Some(1));
    e.decks[1].tempo = 0.2;
    let own = e.decks[1].tempo;
    e.decks[1].sync = true;
    e.step_silent(BLOCK);
    assert_eq!(e.master_deck, None);
    assert!((e.decks[1].bpm().unwrap() - 120.0).abs() < 1e-4, "synced to the clock: {}", e.decks[1].bpm().unwrap());
    assert_ne!(e.decks[1].tempo, own);
    e.decks[1].sync = false;
    e.step_silent(BLOCK);
    assert_eq!(e.decks[1].tempo, own, "tempo back on the fader");
    assert_eq!(e.decks[1].trim, 0.0);
    assert!(e.decks[1].fader_tempo.is_none());
    let want = 135.0 * (1.0 + own as f64 * e.decks[1].range as f64 / 100.0);
    assert!((e.decks[1].bpm().unwrap() - want).abs() < 1e-6);
    // the same against a playing deck master
    e.decks[0].load(long_track(600.0, 128.0, 0.37, 44100), Some(0));
    e.decks[0].playing = true;
    e.step_silent(BLOCK);
    assert_eq!(e.master_deck, Some(0));
    e.decks[1].sync = true;
    e.step_silent(BLOCK);
    assert!((e.decks[1].bpm().unwrap() - 128.0).abs() < 1e-4);
    e.decks[1].sync = false;
    e.step_silent(BLOCK);
    assert_eq!(e.decks[1].tempo, own);
}

#[test]
fn sync_off_on_a_playing_deck_keeps_the_synced_tempo() {
    let mut e = two_decks(128.0, 123.47, 1200.0);
    let own = e.decks[1].tempo;
    run(&mut e, 400, |_, _| {});
    assert!((e.decks[1].bpm().unwrap() - 128.0).abs() < 1e-4);
    assert_eq!(e.decks[1].fader_tempo, Some(own), "the fader position is kept while SYNC is on");
    e.decks[1].sync = false;
    run(&mut e, 400, |_, _| {});
    assert!((e.decks[1].bpm().unwrap() - 128.0).abs() < 0.01, "still at the synced tempo: {}", e.decks[1].bpm().unwrap());
    assert!(e.decks[1].fader_tempo.is_none());
    // stopping it afterwards changes nothing: SYNC is long off
    e.decks[1].playing = false;
    run(&mut e, 10, |_, _| {});
    assert!((e.decks[1].bpm().unwrap() - 128.0).abs() < 0.01);
}

#[test]
fn a_synced_deck_stopped_and_unsynced_goes_back_to_its_fader() {
    // played synced, paused, then SYNC off: it is a stopped deck at that point
    let mut e = two_decks(128.0, 123.47, 1200.0);
    let own = e.decks[1].tempo;
    run(&mut e, 200, |_, _| {});
    e.decks[1].playing = false;
    e.step_silent(BLOCK);
    assert!((e.decks[1].bpm().unwrap() - 128.0).abs() < 1e-4);
    e.decks[1].sync = false;
    e.step_silent(BLOCK);
    assert_eq!(e.decks[1].tempo, own);
}

#[test]
fn a_deck_that_becomes_master_by_auto_keeps_its_sync_lit() {
    // 1.F17, changed by HV-033 (the user's requirement; Traktor puts SYNC out here). A plays as
    // master, B follows it. A is stopped: B takes over with SYNC still lit, goes on at the tempo
    // it had, and its tempo fader is free again. The clock keeps that tempo.
    let mut e = two_decks(128.0, 123.47, 1200.0);
    run(&mut e, 400, |_, _| {});
    assert!(e.decks[1].sync && e.master_deck == Some(0));
    e.decks[0].playing = false;
    e.step_silent(BLOCK);
    assert_eq!(e.master_deck, Some(1));
    assert!(e.decks[1].sync, "the new master keeps SYNC lit");
    assert!(e.decks[1].fader_tempo.is_none(), "the master's fader is the user's");
    for _ in 0..400 {
        e.step_silent(BLOCK);
    }
    assert_eq!(e.master_deck, Some(1));
    assert!((e.decks[1].bpm().unwrap() - 128.0).abs() < 0.01, "tempo kept: {}", e.decks[1].bpm().unwrap());
    assert!((e.clock_bpm - 128.0).abs() < 0.01, "clock {}", e.clock_bpm);
    // the master's fader moves its tempo, and the clock follows
    let t = e.decks[1].tempo;
    e.decks[1].tempo = t + 0.05;
    for _ in 0..10 {
        e.step_silent(BLOCK);
    }
    assert!(e.decks[1].bpm().unwrap() > 128.3, "fader moved the master: {}", e.decks[1].bpm().unwrap());
    assert!((e.clock_bpm - e.decks[1].bpm().unwrap()).abs() < 0.01);
    // a deck that starts playing and takes the master place from the clock keeps SYNC too
    let mut e = Engine::new(OUT_SR);
    e.decks[2].load(long_track(600.0, 124.0, 0.2, 44100), Some(2));
    e.decks[2].sync = true;
    e.decks[2].playing = true;
    e.step_silent(BLOCK);
    assert_eq!(e.master_deck, Some(2));
    assert!(e.decks[2].sync);
}

#[test]
fn a_manual_master_on_a_synced_deck_keeps_working() {
    // AUTO off: MASTER on the synced deck makes it master; SYNC stays lit (HV-033) and the deck
    // plays on at the synced tempo
    let mut e = two_decks(128.0, 123.47, 1200.0);
    run(&mut e, 100, |_, _| {});
    e.auto_master = false;
    e.set_master_deck(1);
    e.step_silent(BLOCK);
    assert_eq!(e.master_deck, Some(1));
    assert!(e.decks[1].sync);
    assert!((e.decks[1].bpm().unwrap() - 128.0).abs() < 0.01);
    // and A, SYNC on, now follows B
    e.decks[0].sync = true;
    run(&mut e, 400, |_, _| {});
    assert!(gap_ms(&e, 0, 1) < 0.5, "A in phase with B: {} ms", gap_ms(&e, 0, 1));
}

#[test]
fn sync_stays_on_for_every_next_track_until_it_is_switched_off() {
    // HV-033 (user, 5 Nov 2026): "when a song ends and a new one is loaded, IF sync is enabled,
    // then it should be enabled for the next tracks until it's disabled manually". Decks A and B
    // both with SYNC on, AUTO on; each deck's track ends in turn and a new one is loaded onto it,
    // with Reset deck on load on half the time. Each new track follows the master from its start.
    let mut e = two_decks(128.0, 123.47, 1200.0);
    // the master's SYNC is lit too: it follows nobody (lit as a synced deck's SYNC stays lit when
    // it becomes master, HV-033: not a press of SYNC on the master, which HV-089 hands over)
    e.sync_to_clock = false;
    e.decks[0].sync = true;
    e.step_silent(BLOCK);
    e.sync_to_clock = true;
    run(&mut e, 400, |_, _| {});
    assert!(gap_ms(&e, 0, 1) < 0.01);
    let bpms = [121.3, 126.0, 118.75, 131.2, 124.9, 119.5];
    for (n, &bpm) in bpms.iter().enumerate() {
        // the deck that is master now ends; the other one takes over
        let m = e.master_deck.unwrap();
        let o = 1 - m;
        let held = e.decks[o].bpm().unwrap();
        e.decks[m].playing = false;
        e.step_silent(BLOCK);
        assert_eq!(e.master_deck, Some(o), "round {n}: the playing deck takes over");
        assert!(e.decks[o].sync && e.decks[m].sync, "round {n}: SYNC stays lit on both");
        // a new track onto the deck that ended, played from its start
        e.decks[m].load(long_track(1200.0, bpm, 0.05 + 0.07 * n as f64, 44100), Some(10 + n));
        if n % 2 == 1 {
            e.decks[m].reset_controls(); // Preferences > Loading > Reset deck on load
        }
        assert!(e.decks[m].sync, "round {n}: SYNC survives the load");
        e.decks[m].playing = true;
        run(&mut e, 400, |_, _| {});
        assert_eq!(e.master_deck, Some(o));
        assert!((e.decks[m].bpm().unwrap() - held).abs() < 1e-3, "round {n}: new track at the master's {held}: {}", e.decks[m].bpm().unwrap());
        assert!(gap_ms(&e, 0, 1) < 0.5, "round {n}: in phase, {} ms", gap_ms(&e, 0, 1));
    }
    // only pressing SYNC switches it off: the deck then keeps its tempo and stays off for the
    // next track
    let m = e.master_deck.unwrap();
    let o = 1 - m;
    e.decks[o].sync = false;
    run(&mut e, 10, |_, _| {});
    e.decks[o].load(long_track(1200.0, 140.0, 0.3, 44100), Some(99));
    e.decks[o].playing = true;
    run(&mut e, 100, |_, _| {});
    assert!(!e.decks[o].sync);
    assert!((e.decks[o].bpm().unwrap() - 140.0).abs() > 1.0, "not synced: {}", e.decks[o].bpm().unwrap());
}

#[test]
fn the_clock_tempo_survives_a_save_and_load() {
    // 1.F16. Traktor came back at its last master tempo (135.00); Harvesta at 120.
    let mut a = Engine::new(OUT_SR);
    a.set_clock_bpm(135.0);
    let mut b = Engine::new(OUT_SR);
    assert_eq!(b.clock_bpm, crate::engine::CLOCK_DEFAULT_BPM);
    settings_round_trip(&a, &mut b);
    assert_eq!(b.clock_bpm, 135.0);
    // SYNC with no master then leaves a 135 BPM track where it is (1.F9: it used to jump +7.1 %)
    b.decks[1].load(long_track(600.0, 135.0, 0.1, 44100), Some(1));
    b.decks[1].sync = true;
    b.step_silent(BLOCK);
    assert!(b.decks[1].tempo.abs() < 1e-6, "tempo {}", b.decks[1].tempo);
    assert!((b.decks[1].bpm().unwrap() - 135.0).abs() < 1e-6);
}

#[test]
fn the_clock_follows_a_deck_master_into_the_saved_settings() {
    // the master deck's tempo (not a round number) reaches the clock, the settings and the next run
    let mut a = Engine::new(OUT_SR);
    a.decks[0].load(long_track(600.0, 123.0, 0.37, 44100), Some(0));
    a.decks[0].tempo = 0.1;
    a.decks[0].playing = true;
    a.step_silent(BLOCK);
    assert_eq!(a.master_deck, Some(0));
    let tempo = a.decks[0].bpm().unwrap();
    a.decks[0].playing = false;
    a.step_silent(BLOCK);
    assert_eq!(a.master_deck, None);
    assert!((a.clock_bpm - tempo).abs() < 1e-9, "the clock keeps the last master tempo");
    let mut b = Engine::new(OUT_SR);
    settings_round_trip(&a, &mut b);
    assert!((b.clock_bpm - tempo).abs() < 5e-4, "{} vs {tempo}", b.clock_bpm);
    // nonsense in the file falls back to the default, out-of-range values to the range
    for (v, want) in [("abc", crate::engine::CLOCK_DEFAULT_BPM), ("NaN", crate::engine::CLOCK_DEFAULT_BPM), ("9999", crate::engine::CLOCK_MAX_BPM), ("1", crate::engine::CLOCK_MIN_BPM)] {
        crate::ui_master::load_mixer_kv(&mut b, "mx_clock_bpm", v);
        assert_eq!(b.clock_bpm, want, "{v}");
    }
}

#[test]
fn the_clock_memo_saves_a_settled_tempo_once() {
    use crate::ui_master::{CLOCK_SAVE_SETTLE as S, ClockMemo};
    let mut m = ClockMemo::default();
    assert!(!m.step(135.0, 0.0), "the first call only learns the loaded tempo");
    assert!(!m.step(135.0, 10.0), "nothing changed, nothing to save");
    // a ramp of the master's tempo writes nothing while it moves ...
    for k in 0..100 {
        assert!(!m.step(135.0 + k as f64 * 0.05, 20.0 + k as f64 * 0.02));
    }
    // ... and one save when it has rested for the settle time
    let t = 22.0;
    assert!(!m.step(139.95, t + S * 0.5));
    assert!(m.step(139.95, t + S + 0.1));
    assert!(!m.step(139.95, t + S + 0.2), "saved once");
    // going back to the saved value needs no save
    let mut m = ClockMemo::default();
    m.step(120.0, 0.0);
    m.step(121.0, 1.0);
    assert!(!m.step(120.0, 1.1));
    assert!(!m.step(120.0, 5.0));
}
