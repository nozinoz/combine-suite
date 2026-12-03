//! HV-103: `harvesta --keylock-bench [signalsmith|rubberband|both] [seconds] [song file]`
//!
//! The key lock's cost at -10, -3, +3 and +10 % tempo, on four playing decks, rendered the way the
//! audio callback renders them (512-frame blocks at 48 kHz) but without a sound card, so it can be
//! run beside anything. For each engine and tempo it prints the processor share per deck (the
//! time a deck's block took against the block's length, mean and worst), the worst whole
//! callback (the four decks together) against the period, and the engine's underruns. A callback
//! over the period is a late callback on a sound card.
//! The song is a synthetic one (a bass line, a tone and clicks) unless a file is named.

use std::sync::Arc;
use std::time::Instant;

use crate::engine::{Engine, NDECKS};
use crate::stretch::{set_key_engine, KeyEngine};
use crate::track::Track;

const SR: f64 = 48000.0;
const BLOCK: usize = 512;

fn synthetic(secs: f64) -> Arc<Track> {
    let sr = 44100u32;
    let frames = (secs * sr as f64) as usize;
    let mut data = Vec::with_capacity(frames * 2);
    let mut seed = 12345u32;
    for i in 0..frames {
        let t = i as f64 / sr as f64;
        let beat = (t * 2.0).fract();
        let kick = (-beat * 12.0).exp() * (2.0 * std::f64::consts::PI * 55.0 * t).sin();
        let tone = 0.2 * (2.0 * std::f64::consts::PI * (220.0 + 110.0 * (t * 0.25).sin()) * t).sin();
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let noise = ((seed >> 9) as f32 / 4_194_304.0 - 1.0) as f64 * 0.05 * (-beat * 30.0).exp();
        let v = (0.5 * kick + tone + noise) as f32;
        data.push(v);
        data.push(v * 0.95);
    }
    Arc::new(Track { title: "bench".into(), artist: String::new(), sr, data, frames, bpm: 120.0, grid_offset: 0.0, auto_bpm: 120.0, auto_grid: 0.0, stream: None, wave: Vec::new(), key: None })
}

fn run_engine(engine: KeyEngine, secs: f64, song: &Arc<Track>) {
    set_key_engine(engine);
    println!("== {} ==", engine.name());
    let blocks = (secs * SR / BLOCK as f64) as usize;
    let period_ms = BLOCK as f64 / SR * 1000.0;
    for pct in [-10.0f32, -3.0, 3.0, 10.0] {
        let mut e = Engine::new(SR as f32);
        e.stretch_prepare();
        for d in 0..NDECKS {
            e.decks[d].load(song.clone(), Some(0));
            e.decks[d].playing = true;
            e.decks[d].keylock = true;
            e.decks[d].range = 100.0;
            e.decks[d].tempo = pct / 100.0;
            // the decks do not start in step: each is somewhere else in the song
            e.decks[d].pos = d as f64 * 3.7 * song.sr as f64;
        }
        let mut buf: Vec<[f32; 2]> = Vec::with_capacity(crate::engine::MAX_BLOCK);
        let mut dry: Vec<[f32; 2]> = Vec::new();
        let mut per_deck: Vec<Vec<f64>> = vec![Vec::with_capacity(blocks); NDECKS];
        let mut calls: Vec<f64> = Vec::with_capacity(blocks);
        for b in 0..blocks {
            let t0 = Instant::now();
            for d in 0..NDECKS {
                let t = Instant::now();
                e.decks[d].render_frames(&mut buf, &mut dry, BLOCK, SR);
                // render_frames moves the playhead through next_frame; the loop point is the song's end
                if b % 256 == 0 && e.decks[d].pos > song.frames as f64 * 0.8 {
                    e.decks[d].pos = 0.0;
                }
                per_deck[d].push(t.elapsed().as_secs_f64() * 1000.0);
            }
            calls.push(t0.elapsed().as_secs_f64() * 1000.0);
        }
        // the first second is the stretchers coming in
        let skip = (SR / BLOCK as f64) as usize;
        let stat = |v: &[f64]| {
            let w = &v[skip.min(v.len() - 1)..];
            let mean = w.iter().sum::<f64>() / w.len() as f64;
            let mut s = w.to_vec();
            s.sort_by(|a, b| a.total_cmp(b));
            (mean, s[(s.len() as f64 * 0.999) as usize % s.len()], *s.last().unwrap())
        };
        let mut line = format!("{pct:+4.0} %:");
        for (d, v) in per_deck.iter().enumerate() {
            let (m, _, w) = stat(v);
            line += &format!("  deck {} {:4.1} % (worst {:4.1} %)", (b'A' + d as u8) as char, 100.0 * m / period_ms, 100.0 * w / period_ms);
        }
        let (m, p999, worst) = stat(&calls);
        let late = calls[skip.min(calls.len() - 1)..].iter().filter(|c| **c > period_ms).count();
        let under: u64 = e.decks.iter().map(|d| d.kl.as_ref().map_or(0, |k| k.underruns())).sum();
        line += &format!("\n        callback mean {:4.1} %, 99.9 % {:4.1} %, worst {:5.2} ms = {:4.0} % of {period_ms:.2} ms; late {late}; engine underruns {under}", 100.0 * m / period_ms, 100.0 * p999 / period_ms, worst, 100.0 * worst / period_ms);
        println!("{line}");
    }
}

/// `args` are the arguments after `--keylock-bench`.
pub fn run(args: &[String]) -> i32 {
    let which = args.first().map(|s| s.as_str()).unwrap_or("both");
    let secs: f64 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(20.0);
    let song = match args.get(2) {
        Some(f) => match crate::track::load_file_quiet(std::path::Path::new(f), "song".into(), String::new()) {
            Ok(t) => Arc::new(t),
            Err(e) => {
                eprintln!("keylock-bench: {f}: {e}");
                return 2;
            }
        },
        None => synthetic(180.0),
    };
    println!("Key lock bench: 4 decks, {secs:.0} s per tempo, blocks of {BLOCK} frames at {SR} Hz, song {:.0} s", song.seconds());
    let engines: Vec<KeyEngine> = match which {
        "signalsmith" => vec![KeyEngine::Signalsmith],
        "rubberband" => vec![KeyEngine::RubberBand],
        "both" => vec![KeyEngine::Signalsmith, KeyEngine::RubberBand],
        other => {
            eprintln!("keylock-bench: signalsmith, rubberband or both, not {other}");
            return 2;
        }
    };
    for e in engines {
        run_engine(e, secs, &song);
    }
    0
}
