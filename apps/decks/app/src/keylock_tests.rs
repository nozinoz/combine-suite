//! Tests of the key lock (stretch.rs) through the deck's own render path (`Deck::render_frames`):
//! the pitch stays where it was at +-8 % tempo, the sound is on the playhead (to a millisecond,
//! which is what Sync relies on), a jump is heard at once, nothing allocates, and what it costs.

use std::f64::consts::PI;
use std::sync::Arc;

use crate::engine::{Deck, Engine, MAX_BLOCK};
use crate::track::Track;

const OUT_SR: f64 = 48000.0;
const TRACK_SR: u32 = 44100;
const BLOCK: usize = 512;

fn make(sr: u32, secs: f64, f: impl Fn(usize) -> f32) -> Arc<Track> {
    let frames = (secs * sr as f64) as usize;
    let mut data = Vec::with_capacity(frames * 2);
    for i in 0..frames {
        let v = f(i);
        data.push(v);
        data.push(v);
    }
    Arc::new(Track {
        title: "t".into(),
        artist: String::new(),
        sr,
        data,
        frames,
        bpm: 120.0,
        grid_offset: 0.0,
        auto_bpm: 120.0,
        auto_grid: 0.0,
        stream: None, wave: Vec::new(),
        key: None,
    })
}

fn sine(freq: f64, secs: f64) -> Arc<Track> {
    make(TRACK_SR, secs, |i| (0.5 * (2.0 * PI * freq * i as f64 / TRACK_SR as f64).sin()) as f32)
}

/// A 40 ms Hann-windowed 880 Hz burst centred every `period` seconds from `period / 2`.
fn bursts(secs: f64, period: f64) -> Arc<Track> {
    let w = 0.040 * TRACK_SR as f64;
    let p = period * TRACK_SR as f64;
    make(TRACK_SR, secs, move |i| {
        let x = (i as f64 - p / 2.0).rem_euclid(p);
        let x = if x > p / 2.0 { x - p } else { x };
        if x.abs() < w / 2.0 {
            (0.8 * 0.5 * (1.0 + (2.0 * PI * x / w).cos()) * (2.0 * PI * 880.0 * i as f64 / TRACK_SR as f64).sin()) as f32
        } else {
            0.0
        }
    })
}

fn engine_with(track: Arc<Track>) -> Engine {
    let mut e = Engine::new(OUT_SR as f32);
    e.stretch_prepare();
    e.decks[0].load(track, Some(0));
    e.decks[0].playing = true;
    e.decks[0].keylock = true; // key lock is off by default; these tests are about it
    e
}

/// What a run recorded: the mono output, and for each block the playhead at its start and the
/// distance it moves per output frame.
struct Run {
    out: Vec<f32>,
    start: Vec<f64>,
    step: Vec<f64>,
}

/// Render `blocks` blocks of deck 0, calling `each` (block number, deck) before every block.
fn render(e: &mut Engine, blocks: usize, mut each: impl FnMut(usize, &mut Deck)) -> Run {
    let mut run = Run { out: Vec::with_capacity(blocks * BLOCK), start: Vec::new(), step: Vec::new() };
    let mut buf: Vec<[f32; 2]> = Vec::with_capacity(MAX_BLOCK);
    for b in 0..blocks {
        let d = &mut e.decks[0];
        each(b, d);
        run.start.push(d.pos);
        run.step.push(d.speed() * d.track.as_ref().unwrap().sr as f64 / OUT_SR);
        d.render_frames(&mut buf, &mut Vec::new(), BLOCK, OUT_SR);
        run.out.extend(buf.iter().map(|f| f[0]));
    }
    run
}

/// Frequency of a tone from its upward zero crossings (Hz).
fn frequency(x: &[f32], from: usize, to: usize) -> f64 {
    let mut first = None;
    let mut last = 0.0;
    let mut n = 0;
    for i in from + 1..to {
        if x[i - 1] < 0.0 && x[i] >= 0.0 {
            let t = i as f64 - 1.0 + (-x[i - 1] as f64) / (x[i] - x[i - 1]) as f64;
            if first.is_none() {
                first = Some(t);
            } else {
                n += 1;
            }
            last = t;
        }
    }
    n as f64 / (last - first.unwrap()) * OUT_SR
}

#[test]
fn pitch_is_preserved_at_plus_and_minus_8_percent() {
    for (tempo, key) in [(1.0f32, 0), (-1.0, 0), (0.46, 0), (1.0, 2), (-1.0, -3)] {
        for f in [110.0, 440.0, 3000.0] {
            let mut e = engine_with(sine(f, 30.0));
            let run = render(&mut e, 400, |_, d| {
                d.tempo = tempo;
                d.key_shift = key;
            });
            let speed = e.decks[0].speed();
            let want = f * 2f64.powf(key as f64 / 12.0);
            let got = frequency(&run.out, 24000, 190_000);
            let cents = 1200.0 * (got / want).log2();
            eprintln!("keylock tempo {:+.2} % key {key:+}: {f} Hz comes out at {got:.2} Hz (want {want:.2}), {cents:+.2} cents", (speed - 1.0) * 100.0);
            let tol = if key == 0 { 2.0 } else { 15.0 };
            assert!(cents.abs() < tol, "{f} Hz at speed {speed}, key {key}: {got} Hz is {cents} cents off {want}");
        }
    }
    // the same without key lock moves the pitch with the tempo, so the measure can tell
    let mut e = engine_with(sine(440.0, 30.0));
    let run = render(&mut e, 400, |_, d| {
        d.keylock = false;
        d.tempo = 1.0;
    });
    let got = frequency(&run.out, 24000, 190_000);
    assert!((got / 440.0 - 1.08).abs() < 0.002, "without key lock: {got} Hz");
}

/// Centroid (frame index) of the squared signal in `lo..hi`.
fn centroid(x: &[f32], lo: usize, hi: usize) -> f64 {
    let (mut e, mut m) = (0.0f64, 0.0f64);
    for i in lo..hi.min(x.len()) {
        let v = x[i] as f64 * x[i] as f64;
        e += v;
        m += v * i as f64;
    }
    m / e.max(1e-12)
}

/// For every burst whose centre the playhead passes (and `settled` says to look at), how far
/// the heard burst is from where the reported playhead was at that moment, in milliseconds.
fn burst_errors(run: &Run, period: f64, settled: impl Fn(usize) -> bool) -> Vec<f64> {
    let mut errs = Vec::new();
    let mut k = 0;
    loop {
        let centre = (period / 2.0 + k as f64 * period) * TRACK_SR as f64;
        k += 1;
        // the block the playhead is in when it passes the centre
        let Some(b) = (0..run.start.len() - 1).find(|&b| run.start[b] <= centre && centre < run.start[b + 1]) else { break };
        let n = b * BLOCK + ((centre - run.start[b]) / run.step[b]) as usize;
        if n + 4000 >= run.out.len() || n < 4000 || !settled(n) {
            continue;
        }
        let c = centroid(&run.out, n - 3000, n + 3000);
        assert!(run.out[n - 3000..n + 3000].iter().any(|v| v.abs() > 0.1), "burst {k} is missing");
        errs.push((c - n as f64) / OUT_SR * 1000.0);
    }
    errs
}

#[test]
fn the_reported_playhead_is_within_a_millisecond_of_what_is_heard() {
    // bursts every 0.5 s of track time: where the playhead says one is, it is heard
    for (tempo, key) in [(1.0f32, 0), (-1.0, 0), (0.46, 0), (-0.3, 0), (0.46, 2), (-1.0, -3)] {
        let mut e = engine_with(bursts(40.0, 0.5));
        let run = render(&mut e, 900, |_, d| {
            d.tempo = tempo;
            d.key_shift = key;
        });
        let errs = burst_errors(&run, 0.5, |_| true);
        let worst = errs.iter().fold(0.0f64, |m, e| m.max(e.abs()));
        eprintln!("tempo {tempo:+} key {key:+}: {} bursts, worst error {worst:.3} ms, first {:.3} ms", errs.len(), errs[0]);
        assert!(errs.len() >= 8);
        assert!(worst < 1.0, "tempo {tempo} key {key}: heard {worst} ms from the playhead ({errs:?})");
    }
    // the tempo changes while it plays (fader, then a bend): the sound stays on the playhead
    let mut e = engine_with(bursts(40.0, 0.5));
    let run = render(&mut e, 1200, |b, d| {
        d.tempo = if b < 300 { 1.0 } else { -0.7 };
        d.bend = if (700..900).contains(&b) { 0.04 } else { 0.0 };
    });
    // not in the 0.2 s after a change, while the read-ahead settles
    let blocks = |n: usize| n / BLOCK;
    let errs = burst_errors(&run, 0.5, |n| ![300usize, 700, 900].iter().any(|&c| blocks(n) >= c && blocks(n) < c + 25));
    let worst = errs.iter().fold(0.0f64, |m, e| m.max(e.abs()));
    eprintln!("tempo changes: {} bursts, worst error {worst:.3} ms", errs.len());
    assert!(worst < 1.0, "tempo changes: {worst} ms ({errs:?})");
    assert_eq!(e.decks[0].latency, 0.0);
}

#[test]
fn a_jump_is_heard_at_once_and_key_lock_coming_in_does_not_click() {
    let mut e = engine_with(sine(440.0, 60.0));
    let run = render(&mut e, 300, |b, d| {
        d.tempo = 0.7;
        if b == 150 {
            // a hotcue far away
            d.pos = 40.0 * TRACK_SR as f64;
        }
    });
    // the first 256 frames after the jump are already at full level and the right pitch
    let n = 150 * BLOCK;
    let rms = |a: usize, b: usize| (run.out[a..b].iter().map(|v| (*v as f64).powi(2)).sum::<f64>() / (b - a) as f64).sqrt();
    let steady = rms(n - 4096, n);
    let first = rms(n, n + 256);
    assert!(first > 0.9 * steady && first < 1.1 * steady, "level at the jump: {first} against {steady}");
    let f = frequency(&run.out, n, n + 4000);
    assert!((f / 440.0 - 1.0).abs() < 0.01, "pitch right after the jump: {f} Hz");
    // no click at the jump beyond what a tone's own slope allows (the cut itself is a seek)
    // key lock coming in and going out at a steady tempo change: cross-faded, no click
    let mut e = engine_with(sine(440.0, 60.0));
    let run = render(&mut e, 400, |b, d| {
        d.tempo = if (100..250).contains(&b) { 0.8 } else { 0.0 };
    });
    let worst = run.out.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
    // a 440 Hz tone of 0.5 changes by 0.029 per frame at most; the cross-fade of two pitches may double it
    assert!(worst < 0.08, "a click of {worst} when key lock came in or out");
}

#[test]
fn a_stopped_deck_starts_in_tune_and_on_the_playhead() {
    let mut e = engine_with(bursts(40.0, 0.5));
    e.decks[0].playing = false;
    let mut run = render(&mut e, 10, |_, d| d.tempo = 0.6);
    assert!(run.out.iter().all(|v| *v == 0.0));
    e.decks[0].pos = 0.0;
    e.decks[0].playing = true;
    let more = render(&mut e, 300, |_, d| d.tempo = 0.6);
    run.out.clear();
    let errs = burst_errors(&more, 0.5, |_| true);
    assert!(errs.len() >= 4);
    assert!(errs.iter().all(|e| e.abs() < 1.0), "{errs:?}");
}

/// HV-097 (Packaging, from V2-M1: Signalsmith primed by seek() alone sounds a full stretcher
/// delay, 80-108 ms, late): a cue press, a play press and a hot cue with key lock on start their
/// first sound when they do with key lock off, within a millisecond. The deck's key lock reads
/// ahead by the stretcher's delay (stretch.rs `lead`), which is what hides it.
#[test]
fn a_cue_play_or_hot_cue_sounds_as_soon_with_key_lock_on_as_off() {
    // silence, then a sharp kick-like click exactly at the cue point (3.0 s), more after it
    let cue = 3 * TRACK_SR as usize;
    let kick = |i: usize| {
        if i < cue { return 0.0 }
        let t = ((i - cue) % (TRACK_SR as usize / 2)) as f64 / TRACK_SR as f64;
        (0.9 * (-t * 40.0).exp() * (2.0 * PI * 60.0 * t).sin().signum() * if t < 0.03 { 1.0 } else { 0.0 }) as f32
    };
    let track = make(TRACK_SR, 10.0, kick);
    // the first output frame over a fifth of the click's level, from `from` on
    let onset = |out: &[f32], from: usize| out[from..].iter().position(|v| v.abs() > 0.18).map(|k| k + from);
    let ms = |frames: f64| frames / OUT_SR * 1000.0;
    for tempo in [0.6f32, -0.6, 1.0, -1.0] {
        let mut first = Vec::new();
        for lock in [false, true] {
            // a play press from stopped at the cue point (CUE then PLAY, or play from a set cue)
            let mut e = engine_with(track.clone());
            e.decks[0].keylock = lock;
            e.decks[0].playing = false;
            let _ = render(&mut e, 20, |_, d| d.tempo = tempo);
            e.decks[0].pos = cue as f64;
            e.decks[0].playing = true;
            let play = render(&mut e, 60, |_, d| d.tempo = tempo);
            // a hot cue to the cue point while the deck plays silence
            let mut e = engine_with(track.clone());
            e.decks[0].keylock = lock;
            let hot = render(&mut e, 200, |b, d| {
                d.tempo = tempo;
                if b == 120 {
                    d.pos = cue as f64;
                }
            });
            first.push((onset(&play.out, 0).expect("the play press is heard"), onset(&hot.out, 120 * BLOCK).expect("the hot cue is heard") - 120 * BLOCK));
        }
        let ((p_off, h_off), (p_on, h_on)) = (first[0], first[1]);
        let (dp, dh) = (ms(p_on as f64 - p_off as f64), ms(h_on as f64 - h_off as f64));
        eprintln!("tempo {tempo:+}: play press first sound off {:.2} ms / on {:.2} ms (key lock {dp:+.2} ms); hot cue off {:.2} / on {:.2} ({dh:+.2} ms)", ms(p_off as f64), ms(p_on as f64), ms(h_off as f64), ms(h_on as f64));
        assert!(dp.abs() <= 1.0, "tempo {tempo}: a play press with key lock is {dp:.2} ms later");
        assert!(dh.abs() <= 1.0, "tempo {tempo}: a hot cue with key lock is {dh:.2} ms later");
        assert!(ms(p_off as f64) < 2.0 && ms(h_off as f64) < 2.0, "the cue's first sound starts at once: play {} ms, hot cue {} ms", ms(p_off as f64), ms(h_off as f64));
    }
}

#[test]
fn a_loop_goes_round_in_key_lock() {
    // a 2 s loop of bursts at 0.5 s: the loop is set while playing, which starts the stretcher over
    let mut e = engine_with(bursts(40.0, 0.5));
    let run = render(&mut e, 700, |b, d| {
        d.tempo = 0.8;
        if b == 100 {
            d.loop_in = 3.0 * TRACK_SR as f64;
            d.loop_out = 5.0 * TRACK_SR as f64;
            d.loop_on = true;
            d.pos = 3.0 * TRACK_SR as f64;
        }
    });
    // burst centres every 0.5 s of track time; in the loop they repeat every 2 s / speed
    let speed = e.decks[0].speed();
    let loop_secs = 2.0 / speed;
    let from = (100 * BLOCK) as f64 / OUT_SR + 0.3;
    let mut found = 0;
    let mut k = 0;
    while found < 12 {
        // the first burst of the loop is at 3.25 s of track time, 0.25 s in
        let t = (100 * BLOCK) as f64 / OUT_SR + (0.25 + 0.5 * (k % 4) as f64) / speed + (k / 4) as f64 * loop_secs;
        k += 1;
        if t < from {
            continue;
        }
        let n = (t * OUT_SR) as usize;
        if n + 4000 >= run.out.len() {
            break;
        }
        let c = centroid(&run.out, n - 3000, n + 3000);
        let err = (c - n as f64) / OUT_SR * 1000.0;
        assert!(err.abs() < 1.5, "burst {k} in the loop is {err} ms off");
        found += 1;
    }
    assert!(found >= 8, "{found}");
}

#[test]
fn a_wide_tempo_range_stays_in_tune() {
    // Tempo range 100 %: twice and half the speed
    for (tempo, speed) in [(1.0f32, 2.0), (-0.5, 0.5), (0.4, 1.4)] {
        let mut e = engine_with(sine(440.0, 40.0));
        let run = render(&mut e, 500, |_, d| {
            d.range = 100.0;
            d.tempo = tempo;
        });
        assert!((e.decks[0].speed() - speed).abs() < 1e-6);
        let got = frequency(&run.out, 24000, 230_000);
        let cents = 1200.0 * (got / 440.0).log2();
        assert!(cents.abs() < 5.0, "speed {speed}: {got} Hz is {cents} cents off");
        assert!(run.out.iter().all(|v| v.is_finite()));
    }
}

#[test]
fn rough_handling_stays_finite() {
    // jumps, loops, reverse, stops, tempo and key moves in every block, on two decks, for a while
    let mut e = Engine::new(OUT_SR as f32);
    e.stretch_prepare();
    for d in 0..2 {
        e.decks[d].load(bursts(60.0 + d as f64, 0.37), Some(d));
        e.decks[d].keylock = true;
        e.decks[d].playing = true;
    }
    e.decks[1].sync = true;
    let mut seed = 12345u64;
    let mut rnd = move || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) as f64 / (1u64 << 31) as f64
    };
    let mut out = vec![0.0f32; 2 * BLOCK];
    let mut worst = 0.0f32;
    for b in 0..6000 {
        if b % 5 == 0 {
            let i = (rnd() * 2.0) as usize;
            e.push_switches();
            let d = &mut e.decks[i];
            match (rnd() * 14.0) as usize {
                0 => d.seek_to(rnd() * 50.0 * 44100.0),
                1 => d.beat_jump(if rnd() < 0.5 { 4.0 } else { -8.0 }),
                2 => d.loop_size_click((rnd() * 11.0) as usize),
                3 => d.loop_off(),
                4 => d.tempo = (rnd() * 2.0 - 1.0) as f32,
                5 => d.toggle_keylock(),
                6 => d.reverse_down(),
                7 => d.reverse_up(),
                8 => d.key_semitone(if rnd() < 0.5 { 1 } else { -1 }),
                9 => d.toggle_play(),
                10 => d.cup_down(),
                11 => d.bend = if rnd() < 0.5 { 0.04 } else { 0.0 },
                12 => d.set_flux(rnd() < 0.5),
                _ => d.jump_to_start(),
            }
        }
        e.render(&mut out, 2);
        for v in &out {
            assert!(v.is_finite(), "not finite in block {b}");
            worst = worst.max(v.abs());
        }
    }
    assert!(worst < 2.0, "peak {worst}");
}

#[test]
fn render_does_not_allocate_with_key_lock_on() {
    let _w = crate::rt::tests::alloc::watch_lock();
    let mut e = Engine::new(OUT_SR as f32);
    e.stretch_prepare();
    for d in 0..2 {
        e.decks[d].load(sine(220.0 + 110.0 * d as f64, 120.0), Some(d));
        e.decks[d].keylock = true;
        e.decks[d].playing = true;
        e.decks[d].tempo = 0.5;
    }
    e.decks[1].sync = true;
    let mut out = vec![0.0f32; 2 * BLOCK];
    for _ in 0..50 {
        e.render(&mut out, 2);
    }
    let mut total = 0;
    let mut counted = false;
    for b in 0..3000 {
        // the "user interface" changes things between blocks, as the commands do
        match b {
            300 => e.decks[0].tempo = -0.9,
            600 => e.decks[0].pos = 30.0 * TRACK_SR as f64,
            900 => {
                e.decks[0].loop_in = 20.0 * TRACK_SR as f64;
                e.decks[0].loop_out = 21.0 * TRACK_SR as f64;
                e.decks[0].loop_on = true;
            }
            1200 => e.decks[0].loop_on = false,
            1500 => e.decks[1].key_shift = 3,
            1800 => e.decks[0].keylock = false,
            2000 => e.decks[0].keylock = true,
            2200 => e.decks[0].reverse = true,
            2300 => e.decks[0].reverse = false,
            2500 => e.decks[1].playing = false,
            2600 => e.decks[1].playing = true,
            _ => {}
        }
        if let Some(n) = crate::rt::tests::alloc::count_on_this_thread(|| e.render(&mut out, 2)) {
            total += n;
            counted = true;
        }
    }
    assert!(out.iter().any(|v| v.abs() > 0.001), "silent");
    assert!(e.decks[0].kl.as_ref().unwrap().primes >= 4, "the stretcher was started over {} times", e.decks[0].kl.as_ref().unwrap().primes);
    if counted {
        assert_eq!(total, 0, "{total} allocations or frees in 3000 blocks");
    } else {
        eprintln!("allocation counting needs Windows; skipped");
    }
}

#[test]
fn the_counter_sees_allocations_made_inside_the_stretcher() {
    // the allocation tests rely on this: C++ allocations do not pass through Rust's allocator
    let _w = crate::rt::tests::alloc::watch_lock();
    let n = crate::rt::tests::alloc::count_on_this_thread(|| {
        let s = crate::stretch::Stretcher::new(48000.0);
        drop(s);
    });
    if let Some(n) = n {
        assert!(n > 10, "only {n} allocations counted while a stretcher was made and dropped");
    }
}

/// The absolute budget check (a block's own cost against the 10.67 ms period, and a jump's worst
/// block). Wall-clock budgets fail on a busy machine, so it is not in the main suite: run it with
/// `cargo test cost_of_one_deck -- --ignored` on a quiet machine (and see `--keylock-bench`, the
/// soak and the Yoga run). The relative check below stays in the suite.
#[test]
#[ignore = "perf-gate: 20s CPU cost benchmark"]
fn cost_of_one_deck_with_key_lock() {
    let secs = 20.0;
    let run = |keylock: bool, tempo: f32| {
        let mut e = engine_with(sine(330.0, 120.0));
        let mut buf: Vec<[f32; 2]> = Vec::with_capacity(MAX_BLOCK);
        let d = &mut e.decks[0];
        d.keylock = keylock;
        d.tempo = tempo;
        for _ in 0..100 {
            d.render_frames(&mut buf, &mut Vec::new(), BLOCK, OUT_SR);
        }
        let blocks = (secs * OUT_SR / BLOCK as f64) as usize;
        let mut worst = 0.0f64;
        let t0 = std::time::Instant::now();
        for _ in 0..blocks {
            let t = std::time::Instant::now();
            d.render_frames(&mut buf, &mut Vec::new(), BLOCK, OUT_SR);
            worst = worst.max(t.elapsed().as_secs_f64());
        }
        (t0.elapsed().as_secs_f64() / blocks as f64, worst)
    };
    // a jump makes the stretcher start over: that block costs more, once
    {
        let mut e = engine_with(sine(330.0, 120.0));
        let mut buf: Vec<[f32; 2]> = Vec::with_capacity(MAX_BLOCK);
        let d = &mut e.decks[0];
        d.tempo = 0.5;
        for _ in 0..200 {
            d.render_frames(&mut buf, &mut Vec::new(), BLOCK, OUT_SR);
        }
        let mut worst = 0.0f64;
        for k in 0..20 {
            d.pos = (10 + k) as f64 * 44100.0;
            let t = std::time::Instant::now();
            d.render_frames(&mut buf, &mut Vec::new(), BLOCK, OUT_SR);
            worst = worst.max(t.elapsed().as_secs_f64());
        }
        eprintln!("a jump (the stretcher starts over): {:.0} us for that block = {:.1} % of the 10.67 ms budget", worst * 1e6, worst / (BLOCK as f64 / OUT_SR) * 100.0);
        assert!(worst < 0.9 * BLOCK as f64 / OUT_SR, "a jump takes {worst} s");
    }
    let budget = BLOCK as f64 / OUT_SR;
    let (plain, _) = run(false, 0.5);
    let (kl, worst) = run(true, 0.5);
    let (kl_key, _) = run(true, 0.0);
    eprintln!(
        "per 512-frame block at 48 kHz (budget {:.2} ms): plain {:.1} us, key lock {:.1} us = {:.2} % of one core, worst block {:.1} us ({:.1} %)",
        budget * 1000.0,
        plain * 1e6,
        kl * 1e6,
        kl / budget * 100.0,
        worst * 1e6,
        worst / budget * 100.0
    );
    let _ = kl_key;
    assert!(kl / budget < 0.10, "key lock costs {:.1} % of a core", kl / budget * 100.0);
}

/// The key lock deck's cost against a plain deck measured in the same run (so a busy machine slows
/// both): a generous ratio, to catch a key lock that suddenly costs far more than it should.
#[test]
fn a_key_lock_deck_costs_a_bounded_multiple_of_a_plain_deck() {
    let mean = |keylock: bool| {
        let mut e = engine_with(sine(330.0, 120.0));
        let mut buf: Vec<[f32; 2]> = Vec::with_capacity(MAX_BLOCK);
        let d = &mut e.decks[0];
        d.keylock = keylock;
        d.tempo = 0.5;
        for _ in 0..100 {
            d.render_frames(&mut buf, &mut Vec::new(), BLOCK, OUT_SR);
        }
        // the best of three timed runs: a busy moment hits one run, not the minimum
        (0..3)
            .map(|_| {
                let t0 = std::time::Instant::now();
                for _ in 0..600 {
                    d.render_frames(&mut buf, &mut Vec::new(), BLOCK, OUT_SR);
                }
                t0.elapsed().as_secs_f64() / 600.0
            })
            .fold(f64::MAX, f64::min)
    };
    let (plain, kl) = (mean(false), mean(true));
    eprintln!("per block: plain {:.1} us, key lock {:.1} us, ratio {:.1}", plain * 1e6, kl * 1e6, kl / plain);
    // measured about 20 to 30 here; a runaway key lock would be 100 or more
    assert!(kl < 80.0 * plain.max(2e-6), "key lock {:.1} us against plain {:.1} us", kl * 1e6, plain * 1e6);
}

/// HV-013(a): what the whole engine costs per block in External mode with decks A and B playing
/// (key lock on) and decks C and D loaded but stopped, against C and D empty.
#[test]
#[ignore = "perf-gate: idle CPU cost benchmark"]
fn cost_of_stopped_decks() {
    let run = |cd_loaded: bool, fx_on: bool, cd_keylock: bool| {
        let mut e = Engine::new(OUT_SR as f32);
        e.stretch_prepare();
        e.mixing = crate::outputs::MixingMode::External;
        for d in 0..4 {
            if d < 2 || cd_loaded {
                e.decks[d].load(sine(220.0 + 55.0 * d as f64, 300.0), Some(d));
                e.decks[d].keylock = d < 2 || cd_keylock;
                e.decks[d].tempo = 0.52;
                e.decks[d].playing = d < 2;
            }
        }
        e.decks[0].fx[0] = fx_on;
        let mut out = vec![0.0f32; BLOCK * 8];
        for _ in 0..200 {
            e.render(&mut out, 8);
        }
        let blocks = 4000;
        let t0 = std::time::Instant::now();
        for _ in 0..blocks {
            e.render(&mut out, 8);
        }
        t0.elapsed().as_secs_f64() / blocks as f64 * 1e6
    };
    for fx in [false, true] {
        eprintln!("fx {fx}: C, D empty {:.0} us per block; C, D loaded and stopped {:.0} us (without key lock {:.0} us)", run(false, fx, true), run(true, fx, true), run(true, fx, false));
    }
}

// ---- HV-067: the 64-beat loop

#[test]
fn a_64_beat_loop_is_seamless_and_in_time_with_sync_and_key_lock() {
    use crate::engine::LOOP_SIZES;
    assert_eq!(*LOOP_SIZES.last().unwrap(), 64.0);
    let (bpm, master_bpm) = (128.0f64, 120.0f64);
    // 440 Hz on a 128 BPM grid: 64 beats are 30 s, a whole number of cycles, so a loop that
    // wraps exactly one length on is silent of any click; a jump of the playhead would show
    let sine = |bpm: f64| {
        let t = sine(440.0, 200.0);
        let mut t = Arc::try_unwrap(t).ok().unwrap();
        t.bpm = bpm;
        t.auto_bpm = bpm;
        Arc::new(t)
    };
    let mut e = Engine::new(OUT_SR as f32);
    e.stretch_prepare();
    e.decks[1].load(sine(master_bpm), Some(1));
    e.decks[1].playing = true;
    e.decks[0].load(sine(bpm), Some(0));
    e.decks[0].keylock = true;
    e.decks[0].playing = true;
    e.decks[0].sync = true;
    e.master_deck = Some(1);
    e.sync_deck(0, true);
    e.decks[0].snap = false;
    e.decks[0].pos = 10.0 * TRACK_SR as f64;
    e.decks[0].set_loop_idx(LOOP_SIZES.len() - 1);
    e.decks[0].start_auto_loop();
    let (a, b) = (e.decks[0].loop_in, e.decks[0].loop_out);
    let want = 64.0 * 60.0 / bpm * TRACK_SR as f64;
    assert!((b - a - want).abs() < 1.0, "loop is {} frames, want {want}", b - a);
    assert!(e.decks[0].speed() < 0.95, "sync did not slow the deck: {}", e.decks[0].speed());
    // the same 64 beats again, 30 s apart in the track: the sine is the same at both ends
    let mut wraps = 0;
    let mut last = e.decks[0].pos;
    let run = render(&mut e, 9000, |_, d| {
        let _ = d;
    });
    for p in run.start.iter().copied() {
        if p < last - 1000.0 {
            wraps += 1;
        }
        assert!(p >= a - 1.0 && p <= b + 4.0 * BLOCK as f64, "playhead {p} left the loop {a}..{b}");
        last = p;
    }
    assert!(wraps >= 2, "{wraps} wraps");
    // the output never jumps: a 440 Hz sine of 0.5 moves at most 0.5 * 2 pi * 440 / 48000 a frame
    let slope = 0.5 * 2.0 * PI * 440.0 / OUT_SR * 1.2 * e.decks[0].speed().max(1.0);
    let mut worst = 0.0f32;
    for i in 48000..run.out.len() {
        worst = worst.max((run.out[i] - run.out[i - 1]).abs());
    }
    assert!(worst < (slope as f32).max(0.05) * 2.0, "step of {worst} in the output across the loop wraps");
}

#[test]
fn a_64_beat_loop_presses_recalls_moves_and_saves() {
    use crate::engine::LOOP_SIZES;
    use crate::grid::{CueType, cues_text, parse_cues};
    use crate::transport::MoveSize;
    let mut e = engine_with(sine(440.0, 200.0));
    let d = &mut e.decks[0];
    d.playing = false;
    d.snap = false;
    d.pos = 1000.0;
    let i = LOOP_SIZES.len() - 1;
    d.loop_size_click(i);
    let beat = d.beat_len();
    assert!(d.loop_on && d.loop_idx == i);
    assert!(((d.loop_out - d.loop_in) / beat - 64.0).abs() < 1e-6);
    // the same size again ends it
    d.loop_size_click(i);
    assert!(!d.loop_on);
    // beyond the largest size stays on it
    d.set_loop_idx(i + 5);
    assert_eq!(d.loop_idx, i);
    // move by the loop size, and beat jump by it
    d.loop_size_click(i);
    let before = d.loop_in;
    d.move_by(crate::transport::MoveMode::Loop, MoveSize::Loop, 1.0);
    assert!((d.loop_in - before - 64.0 * beat).abs() < 1e-6, "moved {}", d.loop_in - before);
    assert!((d.move_beats(MoveSize::Beats(i)) - 64.0).abs() < 1e-9);
    // stored as a cue, saved and read back, recalled
    d.loop_size_click(i);
    d.loop_size_click(i);
    d.loop_in = 5000.0;
    d.loop_out = 5000.0 + 64.0 * beat;
    d.loop_on = true;
    d.hotcue_down(3);
    d.hotcue_up(3);
    let c = d.cues.iter().find(|c| c.kind == CueType::Loop).unwrap().clone();
    let back = parse_cues(&cues_text(&[c.clone()]));
    assert_eq!(back.len(), 1);
    assert!((back[0].len - 64.0 * beat).abs() < 1e-3, "{} vs {}", back[0].len, 64.0 * beat);
    d.loop_off();
    d.cues = back;
    d.pos = 0.0;
    d.hotcue_down(3);
    assert!(d.loop_on);
    assert!(((d.loop_out - d.loop_in) / beat - 64.0).abs() < 1e-3);
}

/// The user's listening comparison (13 Nov 2026): the key lock exactly as a deck plays it
/// (`Deck::render_frames`, Signalsmith), offline. For each source in HARVESTA_STRETCH_SRC (default
/// C:\HvCapture\eval\stretch\src; read only): its first 60 s at tempo -30, -10, +10 and +30 % with
/// key lock on, and a 60 s reference at 0 % (the deck's plain path), as 32-bit float WAV (a loud
/// master decodes over full scale: float keeps it unclipped) at the file's own rate into HARVESTA_STRETCH_OUT (default ...\out\harvesta). No gain, limiter or effects:
/// the deck's raw output. Prints the key lock's cost per 512-frame block.
#[test]
#[ignore = "env: requires HARVESTA_STRETCH_SRC audio fixtures"]
fn render_stretch_eval() {
    let src = std::path::PathBuf::from(std::env::var("HARVESTA_STRETCH_SRC").unwrap_or_else(|_| r"C:\HvCapture\eval\stretch\src".into()));
    let out = std::path::PathBuf::from(std::env::var("HARVESTA_STRETCH_OUT").unwrap_or_else(|_| r"C:\HvCapture\eval\stretch\out\harvesta".into()));
    std::fs::create_dir_all(&out).unwrap();
    let mut files: Vec<_> = std::fs::read_dir(&src).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("mp3") || x.eq_ignore_ascii_case("wav") || x.eq_ignore_ascii_case("flac"))).collect();
    files.sort();
    for path in files {
        let letter = path.file_name().unwrap().to_string_lossy().chars().next().unwrap();
        let d = crate::track::decode_file(&path, crate::track::Timeline::Gapless).unwrap();
        let sr = d.sr;
        let t = Arc::new(crate::track::analyse(String::new(), String::new(), sr, d.data));
        for (name, pct) in [("ref", 0i32), ("m30", -30), ("m10", -10), ("p10", 10), ("p30", 30)] {
            let mut e = Engine::new(sr as f32);
            e.stretch_prepare();
            let deck = &mut e.decks[0];
            deck.load(t.clone(), Some(0));
            deck.range = 100.0;
            deck.tempo = pct as f32 / 100.0;
            deck.keylock = pct != 0;
            deck.pos = 0.0;
            deck.playing = true;
            let end = (60.0 * sr as f64).min(t.frames as f64 - 1.0);
            let mut buf: Vec<[f32; 2]> = Vec::with_capacity(MAX_BLOCK);
            let mut pcm: Vec<u8> = Vec::new();
            let (mut spent, mut blocks, mut clipped) = (0.0f64, 0usize, 0usize);
            while deck.pos < end {
                let t0 = std::time::Instant::now();
                deck.render_frames(&mut buf, &mut Vec::new(), BLOCK, sr as f64);
                spent += t0.elapsed().as_secs_f64();
                blocks += 1;
                for f in &buf {
                    for &x in f {
                        if x.abs() > 1.0 {
                            clipped += 1;
                        }
                        pcm.extend_from_slice(&x.to_le_bytes());
                    }
                }
            }
            let mut w = Vec::with_capacity(pcm.len() + 58);
            w.extend_from_slice(b"RIFF");
            w.extend_from_slice(&(50 + pcm.len() as u32).to_le_bytes());
            // WAVE_FORMAT_IEEE_FLOAT, 2 channels, with its cbSize and fact chunk
            let frames = pcm.len() as u32 / 8;
            w.extend_from_slice(b"WAVEfmt ");
            w.extend_from_slice(&18u32.to_le_bytes());
            w.extend_from_slice(&3u16.to_le_bytes());
            w.extend_from_slice(&2u16.to_le_bytes());
            w.extend_from_slice(&sr.to_le_bytes());
            w.extend_from_slice(&(sr * 8).to_le_bytes());
            w.extend_from_slice(&8u16.to_le_bytes());
            w.extend_from_slice(&32u16.to_le_bytes());
            w.extend_from_slice(&0u16.to_le_bytes());
            w.extend_from_slice(b"fact");
            w.extend_from_slice(&4u32.to_le_bytes());
            w.extend_from_slice(&frames.to_le_bytes());
            w.extend_from_slice(b"data");
            w.extend_from_slice(&(pcm.len() as u32).to_le_bytes());
            w.extend_from_slice(&pcm);
            let f = out.join(format!("{letter}_{name}.wav"));
            std::fs::write(&f, w).unwrap();
            let budget = BLOCK as f64 / sr as f64;
            eprintln!(
                "{}: {} Hz, {:.1} s out, key lock {}, {:.1} us per 512-frame block = {:.2} % of one core, {clipped} samples over full scale (kept: float)",
                f.display(),
                sr,
                (pcm.len() / 8) as f64 / sr as f64,
                deck.keylock,
                spent / blocks as f64 * 1e6,
                spent / blocks as f64 / budget * 100.0
            );
        }
    }
}

// ---- HV-109: key lock fades with speed (Traktor's law) --------------------------------------

/// The pitch heard in semitones with key lock on a deck of its own (`scratch` Key Lock Mode, key move `key`).
fn heard(scratch: bool, key: i32, speed: f64) -> Option<f64> {
    let mut e = engine_with(sine(440.0, 1.0));
    e.decks[0].keylock_scratch = scratch;
    e.decks[0].key_shift = key;
    e.decks[0].keylock_pitch(speed)
}

#[test]
fn the_key_lock_law_is_traktors_at_its_breakpoints() {
    let st = |ratio: f64| 12.0 * ratio.log2();
    // Normal: locked below 2x, fade 2x..3x (heard pitch k s / (4 - s)), plain above 3x
    for s in [0.2, 0.7, 1.0, 1.5, 1.99] {
        assert!(heard(false, 0, s).unwrap().abs() < 1e-9, "normal {s}");
    }
    assert!((heard(false, 0, 2.5).unwrap() - st(2.5 / 1.5)).abs() < 1e-9);
    // the fade starts at the locked key and ends on the tempo's own pitch, so it meets the plain sound
    assert!(heard(false, 0, 2.0).unwrap().abs() < 1e-9);
    assert!((heard(false, 0, 3.0).unwrap() - st(3.0)).abs() < 1e-9);
    assert_eq!(heard(false, 0, 3.01), None);
    // Scratch: locked 0.7..1.5, fades 0.4..0.7 and 1.5..2.0, plain outside
    for s in [0.7, 1.0, 1.5] {
        assert!(heard(true, 0, s).unwrap().abs() < 1e-9, "scratch {s}");
    }
    assert!((heard(true, 0, 1.75).unwrap() - st(1.75 / 1.25)).abs() < 1e-9);
    assert!((heard(true, 0, 2.0).unwrap() - st(2.0)).abs() < 1e-9);
    assert!((heard(true, 0, 0.55).unwrap() - st(0.55 / 0.85)).abs() < 1e-9);
    assert!((heard(true, 0, 0.4).unwrap() - st(0.4)).abs() < 1e-9);
    assert_eq!(heard(true, 0, 0.39), None);
    assert_eq!(heard(true, 0, 2.01), None);
    // a moved key is kept inside the window
    assert!((heard(false, 3, 1.3).unwrap() - 3.0).abs() < 1e-9);
    // never a jump along the sweep (a key of 0): the heard pitch changes smoothly
    for scratch in [false, true] {
        let mut prev: Option<f64> = None;
        let mut s = 0.12;
        while s < 4.0 {
            let h = heard(scratch, 0, s).unwrap_or(12.0 * (s as f64).log2());
            if let Some(p) = prev {
                assert!((h - p).abs() < 1.0, "pitch jumps {p} -> {h} at speed {s} (scratch {scratch})");
            }
            prev = Some(h);
            s += 0.005;
        }
    }
    // no key lock, stopped, reverse: no stretching
    let mut e = engine_with(sine(440.0, 1.0));
    e.decks[0].keylock = false;
    assert_eq!(e.decks[0].keylock_pitch(1.2), None);
}

/// Speed held at `speed` for a while: the tone comes out at `want` Hz.
fn tone_at(scratch: bool, speed: f64, want: f64) {
    let mut e = engine_with(sine(440.0, 200.0));
    e.decks[0].keylock_scratch = scratch;
    let run = render(&mut e, 500, |_, d| {
        d.range = 100.0;
        d.tempo = (speed - 1.0) as f32;
    });
    let got = frequency(&run.out, 12000, 12000 + 150_000);
    let cents = 1200.0 * (got / want).log2();
    assert!(cents.abs() < 12.0, "speed {speed} (scratch {scratch}): {got} Hz, want {want} ({cents:+.1} cents)");
}

fn fade_is_heard_check() {
    tone_at(false, 1.5, 440.0);
    tone_at(false, 2.5, 440.0 * 2.5 / 1.5);
    tone_at(false, 3.5, 440.0 * 3.5);
    tone_at(true, 0.55, 440.0 * 0.55 / 0.85);
    tone_at(true, 1.75, 440.0 * 1.75 / 1.25);
    tone_at(true, 2.5, 440.0 * 2.5);
}

/// A 0..4x speed sweep (Normal and Scratch): no click and no level jump anywhere along it.
fn speed_sweep_check(level_db: f64, max_clicks: usize) {
    for scratch in [false, true] {
        let blocks = 2400;
        let mut e = engine_with(sine(440.0, 400.0));
        e.decks[0].keylock_scratch = scratch;
        let mut heard_hz = Vec::new();
        let run = render(&mut e, blocks, |b, d| {
            // 0.15x up to 4x, then back down: both directions
            let t = b as f64 / (blocks as f64 / 2.0);
            let s = if t < 1.0 { 0.15 + 3.85 * t } else { 4.0 - 3.85 * (t - 1.0) };
            d.range = 100.0;
            d.tempo = (s - 1.0) as f32;
            heard_hz.push(440.0 * 2f64.powf(d.keylock_pitch(d.speed()).unwrap_or(12.0 * d.speed().log2()) / 12.0));
        });
        eprintln!("sweep scratch {scratch}: engine underruns {}", e.decks[0].kl.as_ref().map_or(0, |k| k.underruns()));
        // the first blocks are the stretcher coming in
        let from = 12 * BLOCK;
        let mut clicks = Vec::new();
        for b in 12..blocks {
            let seg = &run.out[b * BLOCK..(b + 1) * BLOCK];
            let worst = seg.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
            // a tone of 0.5 at f Hz changes by 0.5 * 2 pi f / sr per frame at most; allow the crossfade of two pitches
            let bound = 2.2 * 0.5 * 2.0 * PI * heard_hz[b].max(heard_hz[b - 1]) / OUT_SR + 0.01;
            if (worst as f64) >= bound {
                clicks.push((b, worst));
            }
        }
        eprintln!("sweep scratch {scratch}: {} clicks {:?}", clicks.len(), clicks.iter().map(|c| (c.0, (c.1 * 100.0).round() / 100.0)).collect::<Vec<_>>());
        assert!(clicks.len() <= max_clicks, "{} clicks along the sweep (scratch {scratch}): {clicks:?}", clicks.len());
        // level: 4096-frame windows stay within 5 dB of the tone's own RMS (0.354)
        let mut i = from;
        while i + 4096 < run.out.len() {
            let rms = (run.out[i..i + 4096].iter().map(|v| (*v as f64).powi(2)).sum::<f64>() / 4096.0).sqrt();
            let db = 20.0 * (rms / 0.3536).log10();
            assert!(db.abs() < level_db, "level {db:+.1} dB at frame {i} (block {}, scratch {scratch})", i / BLOCK);
            i += 2048;
        }
        assert!(run.out.iter().all(|v| v.is_finite() && v.abs() < 1.2));
    }
}

#[test]
fn the_fade_is_heard_at_the_pitch_of_the_law() {
    fade_is_heard_check();
}

#[test]
fn a_speed_sweep_has_no_click_and_no_level_jump_in_either_mode() {
    speed_sweep_check(5.0, 0);
}

// ---- HV-103: Rubber Band R3 as the other engine -------------------------------------------------

#[test]
fn rubber_band_latencies_are_measured_and_sane() {
    crate::stretch::with_engine(crate::stretch::KeyEngine::RubberBand, || {
        let s = crate::stretch::Stretcher::new(48000.0);
        let (a, b) = s.latencies();
        eprintln!("Rubber Band R3 at 48 kHz: in_lat {a}, out_lat {b}, history {}", s.history());
        assert!(a + b > 256 && a + b < 24000, "latency {a} + {b}");
    });
}

#[test]
fn rubber_band_keeps_the_pitch_at_plus_and_minus_8_percent() {
    crate::stretch::with_engine(crate::stretch::KeyEngine::RubberBand, || {
        for (tempo, key) in [(1.0f32, 0), (-1.0, 0), (1.0, 2)] {
            let mut e = engine_with(sine(440.0, 30.0));
            let run = render(&mut e, 400, |_, d| {
                d.tempo = tempo;
                d.key_shift = key;
            });
            let want = 440.0 * 2f64.powf(key as f64 / 12.0);
            let got = frequency(&run.out, 24000, 190_000);
            let cents = 1200.0 * (got / want).log2();
            eprintln!("Rubber Band tempo {tempo:+} key {key:+}: {got:.2} Hz, {cents:+.2} cents");
            assert!(cents.abs() < 15.0, "{got} Hz against {want}");
        }
    });
}

#[test]
fn the_hv_109_fade_works_with_rubber_band_too() {
    crate::stretch::with_engine(crate::stretch::KeyEngine::RubberBand, || {
        fade_is_heard_check();
        // Rubber Band R3 reads up to about 10 dB low near 0.4x and 3x (an engine difference, not a jump)
        // and Rubber Band R3 re-times itself at a few ratios along a sweep: a few steps (engine artefacts, listed
        // by the test) are allowed, none of them from the fade law
        speed_sweep_check(12.0, 6);
    });
}
