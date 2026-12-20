use super::*;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::DEMOS;
    use crate::track::demo_track;

    fn demo(i: usize) -> Arc<Track> {
        // made once per test run: building and analysing a demo groove takes a while
        static CACHE: std::sync::OnceLock<Vec<std::sync::OnceLock<Arc<Track>>>> = std::sync::OnceLock::new();
        let c = CACHE.get_or_init(|| DEMOS.iter().map(|_| std::sync::OnceLock::new()).collect());
        c[i].get_or_init(|| {
            let d = &DEMOS[i];
            Arc::new(demo_track(d.title, d.bpm, d.bars, d.root, d.style))
        })
        .clone()
    }

    #[test]
    fn detects_demo_tempos_and_keys() {
        // roots: 60 = C major (0), 57 = A major (9), 62 = D major (2), 55 = G major (7)
        let keys = [0u8, 9, 2, 7];
        for (i, d) in DEMOS.iter().enumerate() {
            let t = demo(i);
            assert!((t.bpm - d.bpm).abs() < 0.01, "{}: got {} want {}", d.title, t.bpm, d.bpm);
            // the key or its relative (HV-101: the hybrid detector hears A major's demo as F# minor, the same notes)
            assert!(t.key.is_some_and(|k| crate::keydetect::mirex(k, keys[i]) >= 0.3), "{} key {:?}, want {} or its relative", d.title, t.key, keys[i]);
            // the demo kicks sit exactly on the beats from the first frame: the grid must too
            let b = t.beat_frames();
            let off = t.grid_offset.rem_euclid(b);
            let err_ms = off.min(b - off) / t.sr as f64 * 1000.0;
            assert!(err_ms < 3.0, "{}: grid {err_ms:.1} ms off the kicks", d.title);
        }
    }

    #[test]
    fn multicore_renders_the_same_as_one_core() {
        let run = |mc: bool| {
            let mut e = Engine::new(44100.0);
            e.multicore = mc;
            e.pool_prepare();
            for d in 0..3 {
                e.decks[d].load(demo(d), Some(d));
                e.decks[d].playing = true;
                // key lock at a changed tempo: the heavy path
                e.decks[d].tempo = 0.3 + 0.1 * d as f32;
            }
            e.decks[1].beat_tick = true;
            let mut out = Vec::new();
            let mut buf = vec![0.0f32; 2 * 512];
            for _ in 0..40 {
                e.render(&mut buf, 2);
                out.extend_from_slice(&buf);
            }
            out
        };
        let a = run(false);
        let b = run(true);
        assert!(a.iter().any(|x| x.abs() > 0.01), "silent");
        assert_eq!(a, b, "multi-core output differs from one core");
    }

    #[test]
    fn the_workers_leave_the_audio_thread_its_own_core() {
        use crate::workpool::workers_for;
        // the Yoga: 8 logical processors, 4 cores, 3 of them for audio: three, as measured so far
        assert_eq!(workers_for(8, 3), 3);
        // the mini PC: 16 logical, 7 of 8 cores for audio: the cap of three
        assert_eq!(workers_for(16, 7), 3);
        // below the minimum spec: 2 cores for audio leave one worker, 1 core still one
        assert_eq!(workers_for(8, 2), 1);
        assert_eq!(workers_for(4, 1), 1);
        assert_eq!(workers_for(2, 2), 0, "two processors: no workers, as before");
        assert_eq!(workers_for(8, 0), 3, "cores not known: by processors, as before");
        let cores = [(1u8, 0b11usize), (1, 0b1100), (1, 0b11_0000), (1, 0b1100_0000)];
        assert_eq!(crate::sys::audio_cores_in(&cores, 0b1111_1100), 3);
        assert_eq!(crate::sys::audio_cores_in(&cores, 0), 4);
    }

    // Real stalls and a process-wide wait counter that any other test using the pool also drains:
    // Promoted in 2.1.0: deterministic mock worker stall test guarded by STALL_LOCK + render_lock.
    #[test]
    fn a_held_up_worker_is_waited_for_measured_and_changes_nothing_in_the_sound() {
        let _stall = crate::workpool::STALL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        // HV-094: a worker Windows holds up after it took a deck (the Yoga's 35 ms worst): the
        // callback waits for it (it is writing that deck), the wait is kept for the soak log, and
        // the sound is the same as with one core
        let _g = crate::visual_tests::render_lock().lock().unwrap_or_else(|e| e.into_inner());
        let run = |mc: bool| {
            let mut e = Engine::new(44100.0);
            e.multicore = mc;
            e.pool_prepare();
            for d in 0..4 {
                e.decks[d].load(demo(d), Some(d));
                e.decks[d].playing = true;
                e.decks[d].tempo = 0.25;
            }
            let mut out = Vec::new();
            let mut buf = vec![0.0f32; 2 * 512];
            for _ in 0..30 {
                e.render(&mut buf, 2);
                out.extend_from_slice(&buf);
            }
            out
        };
        let one = run(false);
        let _ = crate::workpool::take_waits();
        crate::workpool::TEST_STALL_MS.store(12, std::sync::atomic::Ordering::SeqCst);
        let held = run(true);
        crate::workpool::TEST_STALL_MS.store(0, std::sync::atomic::Ordering::SeqCst);
        let (longest, over) = crate::workpool::take_waits();
        assert_eq!(one, held, "the sound is the same");
        assert!(longest >= 5.0 && over >= 1, "the wait for the held-up worker was kept: {longest:.2} ms, {over} over 5 ms");
        assert!(crate::workpool::describe_workers().contains("worker 0:"), "{}", crate::workpool::describe_workers());
    }

    /// HV-179: the pool is a wait on other threads, so it is used only when two decks have work: one playing deck and one that is loaded but
    /// stopped render on the audio thread alone; two playing decks use the pool.
    #[test]
    fn the_pool_is_used_only_when_two_decks_have_work() {
        let mut e = Engine::new(44100.0);
        e.multicore = true;
        e.pool_prepare();
        e.decks[0].load(demo(0), Some(0));
        e.decks[1].load(demo(1), Some(1));
        e.decks[0].playing = true;
        let mut buf = vec![0.0f32; 2 * 512];
        let before = crate::workpool::pool_runs();
        for _ in 0..20 {
            e.render(&mut buf, 2);
        }
        assert_eq!(crate::workpool::pool_runs(), before, "one deck playing, one stopped: no pool");
        e.decks[1].playing = true;
        for _ in 0..20 {
            e.render(&mut buf, 2);
        }
        assert!(crate::workpool::pool_runs() >= before + 20, "two decks playing: the pool runs");
    }

    /// HV-179: a worker held up for longer than 3 ms opens the circuit breaker: the audio thread then renders every deck itself for the next
    /// seconds (two decks, or all four: one core carries four Stem Decks with key lock at about half a period, M1), so it cannot wait on that
    /// worker again; the sound is the same as with one core.
    #[test]
    fn a_held_up_worker_opens_the_breaker_and_later_blocks_do_not_wait() {
        let _stall = crate::workpool::STALL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let run = |mc: bool, n: usize| {
            let mut e = Engine::new(44100.0);
            e.multicore = mc;
            e.pool_prepare();
            for d in 0..n {
                e.decks[d].load(demo(d), Some(d));
                e.decks[d].playing = true;
                e.decks[d].tempo = 0.25;
            }
            let mut out = Vec::new();
            let mut buf = vec![0.0f32; 2 * 512];
            for _ in 0..40 {
                e.render(&mut buf, 2);
                out.extend_from_slice(&buf);
            }
            out
        };
        for n in [2usize, 3, 4] {
            let one = run(false, n);
            // HV-305: a worker is held up only if one claims a job before the audio thread has taken them all, and on a machine under heavy
            // load (a parallel build) no worker may even be awake yet for a whole run: nothing is held up then, so run it again (the sound
            // is checked on every run; only a run in which a worker was held up can say anything about the breaker)
            let (mut held, mut over, mut trips) = (Vec::new(), 0, 0);
            for _attempt in 0..30 {
                let _ = crate::workpool::take_waits();
                let _ = crate::workpool::take_trips();
                // the breaker is process-wide and stays open for seconds: the pass before this one (or another test) may have tripped it
                crate::workpool::reset_breaker_for_tests();
                crate::workpool::TEST_STALL_MS.store(12, std::sync::atomic::Ordering::SeqCst);
                held = run(true, n);
                crate::workpool::TEST_STALL_MS.store(0, std::sync::atomic::Ordering::SeqCst);
                (_, over) = crate::workpool::take_waits();
                trips = crate::workpool::take_trips();
                assert_eq!(one, held, "{n} decks: the sound is the same");
                if trips >= 1 {
                    break;
                }
            }
            assert_eq!(one, held, "{n} decks: the sound is the same");
            assert!(trips >= 1, "{n} decks: a held-up worker tripped the breaker");
            assert!(over <= 2, "{n} decks: after it opened no more blocks waited for a worker (a stalled worker would have made 40 waits): {over}");
        }
    }

    #[test]
    fn the_worker_pool_runs_four_decks_for_a_long_time_without_hanging_or_changing_the_sound() {
        let run = |mc: bool| {
            let mut e = Engine::new(44100.0);
            e.multicore = mc;
            e.pool_prepare();
            for d in 0..4 {
                e.decks[d].load(demo(d), Some(d));
                e.decks[d].playing = true;
                e.decks[d].tempo = 0.2 + 0.05 * d as f32;
            }
            let mut sum = 0.0f64;
            let mut buf = vec![0.0f32; 2 * 256];
            for _ in 0..3000 {
                e.render(&mut buf, 2);
                sum += buf.iter().map(|x| *x as f64).sum::<f64>();
            }
            sum
        };
        assert_eq!(run(false), run(true));
    }

    /// Phase 1 clean-room DSP: Classic EQ, Filter, Dry/Wet, and Limiter all run clean-room paths.
    #[test]
    fn dsp_picks_keep_clean_paths_active_and_finite() {
        use crate::dsp_pick::{Pick, ALL_CLEAN, DEFAULT_PICKS};
        assert_eq!(DEFAULT_PICKS, ALL_CLEAN);
        assert_eq!(ALL_CLEAN.eq, Pick::Clean);
        let mut e = Engine::new(44100.0);
        e.limiter_type = LimiterType::Classic;
        e.limiter_on = true;
        e.master_vol = 1.0;
        for d in 0..2 {
            e.decks[d].load(demo(d), Some(d));
            e.decks[d].playing = true;
            e.decks[d].gain = 1.0;
            e.decks[d].eq = [0.8, 0.3, 0.1];
            e.decks[d].mfx_on = true;
            e.decks[d].mfx_sel = 0;
            e.decks[d].filter = if d == 0 { 0.25 } else { 0.8 };
        }
        let mut out = Vec::new();
        let mut buf = vec![0.0f32; 2 * 512];
        for _ in 0..200 {
            e.render(&mut buf, 2);
            out.extend_from_slice(&buf);
        }
        assert!(out.iter().any(|x| x.abs() > 0.05));
        assert!(out.iter().all(|x| x.is_finite() && x.abs() <= 1.01));
    }

    #[test]
    fn plays_loops_and_syncs() {
        let mut e = Engine::new(44100.0);
        e.eq_type = EqType::ZIso;
        e.decks[0].load(demo(0), Some(0));
        e.decks[1].load(demo(1), Some(1));
        e.xfader = 0.0;
        e.decks[0].pos = e.decks[0].track.as_ref().unwrap().grid_offset;
        e.decks[0].playing = true;
        let mut buf = vec![0.0f32; 2 * 4410];
        e.render(&mut buf, 2);
        let peak = buf.iter().fold(0.0f32, |m, x| m.max(x.abs()));
        assert!(peak > 0.05, "no sound: {peak}");
        assert_eq!(e.master_deck, Some(0));
        // loop of 1 beat keeps the playhead inside
        e.decks[0].set_loop_idx(5);
        e.decks[0].toggle_loop();
        let (li, lo) = (e.decks[0].loop_in, e.decks[0].loop_out);
        for _ in 0..20 {
            e.render(&mut buf, 2);
        }
        let p = e.decks[0].pos;
        assert!(p >= li && p < lo, "pos {p} not in loop {li}..{lo}");
        // sync deck B (120) to A (112)
        e.decks[1].playing = true;
        e.decks[1].sync = true;
        e.sync_deck(1, true);
        for _ in 0..10 {
            e.render(&mut buf, 2);
        }
        let ba = e.decks[0].bpm().unwrap();
        let bb = e.decks[1].bpm().unwrap();
        assert!((ba - bb).abs() < 0.01, "bpm {ba} vs {bb}");
        let mut dp = (e.decks[0].phase() - e.decks[1].phase()).abs();
        if dp > 0.5 {
            dp = 1.0 - dp;
        }
        assert!(dp < 0.01, "phase diff {dp}");
        // kills silence a deck (isolator EQ)
        e.decks[0].kill = [true; 3];
        e.decks[1].playing = false;
        for _ in 0..3 {
            e.render(&mut buf, 2);
        }
        let peak = buf.iter().fold(0.0f32, |m, x| m.max(x.abs()));
        assert!(peak < 0.01, "kill left sound: {peak}");
    }

    fn phase_gap(e: &Engine, a: usize, b: usize) -> f64 {
        let dp = (e.decks[a].phase() - e.decks[b].phase()).abs();
        if dp > 0.5 { 1.0 - dp } else { dp }
    }

    #[test]
    fn tempo_sync_aligns_on_sync_and_loop_exit_resyncs() {
        let mut e = Engine::new(44100.0);
        e.beat_sync = false; // TempoSync
        e.decks[0].load(demo(0), Some(0));
        e.decks[1].load(demo(1), Some(1));
        e.decks[0].playing = true;
        let mut buf = vec![0.0f32; 2 * 512];
        e.render(&mut buf, 2);
        // a deck started out of phase, then SYNC pressed: phase aligned even in TempoSync
        e.decks[1].pos = 0.37 * e.decks[1].beat_len() + e.decks[1].track.as_ref().unwrap().grid_offset;
        e.decks[1].playing = true;
        e.decks[1].sync = true;
        e.sync_deck(1, true);
        e.render(&mut buf, 2);
        assert!(phase_gap(&e, 0, 1) < 0.01, "tempo sync did not align: {}", phase_gap(&e, 0, 1));
        // a 1/4-beat loop on the synced deck, left after an odd number of passes, breaks the phase;
        // leaving the loop lines it up again
        e.decks[1].set_loop_idx(3);
        e.decks[1].toggle_loop();
        for _ in 0..7 {
            e.render(&mut buf, 2);
        }
        e.decks[1].pos += 0.25 * e.decks[1].beat_len();
        e.decks[1].toggle_loop();
        e.render(&mut buf, 2);
        assert!(phase_gap(&e, 0, 1) < 0.01, "loop exit did not resync: {}", phase_gap(&e, 0, 1));
        // master stops: the playing synced deck takes over
        e.decks[0].playing = false;
        e.render(&mut buf, 2);
        assert_eq!(e.master_deck, Some(1));
    }

    /// HV-013(a): a stopped deck's mixing chain rests once its channel is silent, and the deck
    /// plays on as if it had run all along; with an FX unit on it, it never rests (the echo goes on).
    #[test]
    fn a_stopped_silent_deck_rests_and_plays_again_the_same() {
        let blocks = |e: &mut Engine, n: usize, keep_awake: bool| {
            let mut buf = vec![0.0f32; 2 * 512];
            let mut out = Vec::new();
            for _ in 0..n {
                if keep_awake {
                    e.decks[0].quiet = false;
                }
                e.render(&mut buf, 2);
                out.extend_from_slice(&buf);
            }
            out
        };
        let run = |keep_awake: bool| {
            let mut e = Engine::new(44100.0);
            e.decks[0].load(demo(0), Some(0));
            e.decks[0].playing = true;
            e.decks[0].filter = 0.3;
            e.decks[0].mfx_on = true;
            blocks(&mut e, 40, keep_awake);
            e.decks[0].playing = false;
            blocks(&mut e, 200, keep_awake);
            let rested = e.decks[0].quiet;
            e.decks[0].playing = true;
            (rested, blocks(&mut e, 40, keep_awake))
        };
        let (rested, a) = run(false);
        let (_, b) = run(true);
        assert!(rested, "the stopped deck never rested");
        assert!(a.iter().any(|x| x.abs() > 0.01), "silent after play");
        let worst = a.iter().zip(&b).fold(0.0f32, |m, (x, y)| m.max((x - y).abs()));
        assert!(worst < 1e-4, "plays differently after its rest: {worst}");

        // a delay on the deck: its echoes are heard after the stop
        let mut e = fx_engine();
        e.fx.select(0, 0, fx::FxKind::Delay);
        e.fx.units[0].dw = 0.7;
        run_fx(&mut e, 20);
        e.decks[0].playing = false;
        let mut buf = vec![0.0f32; 2 * 512];
        let mut late = 0.0f32;
        for k in 0..100 {
            e.render(&mut buf, 2);
            if k >= 20 {
                late = late.max(buf.iter().fold(0.0f32, |m, x| m.max(x.abs())));
            }
        }
        assert!(late > 0.001, "the delay's echo stopped with the deck");
    }

    /// Play deck A through FX unit 1 for 2 s; returns the loudest output sample.
    fn run_fx(e: &mut Engine, blocks: usize) -> f32 {
        let mut buf = vec![0.0f32; 2 * 4410];
        let mut peak = 0.0f32;
        for _ in 0..blocks {
            e.fx_prepare();
            e.render(&mut buf, 2);
            assert!(buf.iter().all(|x| x.is_finite()), "not finite");
            peak = peak.max(buf.iter().fold(0.0f32, |m, x| m.max(x.abs())));
        }
        peak
    }

    fn fx_engine() -> Engine {
        let mut e = Engine::new(44100.0);
        e.decks[0].load(demo(0), Some(0));
        e.decks[0].playing = true;
        e.decks[0].fx[0] = true;
        e.fx.units[0].on = true;
        e
    }

    #[test]
    fn every_effect_makes_finite_sound() {
        // Single mode: each effect with its defaults, fully wet
        for &k in fx::ALL_FX.iter() {
            let mut e = fx_engine();
            e.fx.select(0, 0, k);
            e.fx.units[0].dw = 1.0;
            let peak = run_fx(&mut e, 20);
            assert!(peak > 0.001, "{k:?} silent in Single mode");
        }
        // Group mode: each effect in each slot of the chain, amount at 0.7
        for &k in fx::ALL_FX.iter() {
            let mut e = fx_engine();
            e.fx.set_mode(0, fx::FxMode::Group);
            for s in 0..3 {
                e.fx.select(0, s, k);
                e.fx.units[0].amount[s] = 0.7;
            }
            e.fx.units[0].slot_on = [true; 3];
            e.fx.units[0].dw = 0.8;
            let peak = run_fx(&mut e, 12);
            assert!(peak > 0.001, "{k:?} silent in Group mode");
        }
    }

    #[test]
    fn every_mixer_fx_makes_finite_sound() {
        // the Filter (selection 0), then every Mixer FX in slot 1
        for sel in 0..2 {
            for &kind in fx::MIXER_FX_CHOICES.iter().take(if sel == 0 { 1 } else { 9 }) {
                let mut e = Engine::new(44100.0);
                e.fx.mixer_slots[0] = kind;
                e.decks[0].load(demo(0), Some(0));
                e.decks[0].playing = true;
                e.decks[0].mfx_on = true;
                e.decks[0].mfx_sel = sel;
                for knob in [0.1f32, 0.9] {
                    e.decks[0].filter = knob;
                    let peak = run_fx(&mut e, 6);
                    assert!(peak > 0.001, "{kind:?} sel {sel} knob {knob} silent");
                }
            }
        }
    }

    #[test]
    fn rst_restores_defaults() {
        let mut e = fx_engine();
        e.fx.select(0, 0, fx::FxKind::Flanger);
        e.fx.units[0].k = [1.0, 0.0, 0.1];
        e.fx.units[0].b = [true, true, false];
        e.fx.reset(0);
        assert_eq!(e.fx.units[0].k, fx::FxKind::Flanger.info().defaults);
        assert_eq!(e.fx.units[0].b, [false; 3]);
    }

    #[test]
    fn post_fader_stays_audible_with_fader_down() {
        for routing in [fx::FxRouting::PostFader, fx::FxRouting::Insert] {
            let mut e = fx_engine();
            e.fx.units[0].routing = routing;
            e.fx.select(0, 0, fx::FxKind::Delay);
            e.fx.units[0].k = [0.0, 0.8, 0.95]; // long, strong echoes
            e.fx.units[0].dw = 0.7;
            run_fx(&mut e, 20);
            e.decks[0].volume = 0.0;
            // skip the block in which the fader moves, then listen
            run_fx(&mut e, 1);
            let tail = run_fx(&mut e, 4);
            match routing {
                fx::FxRouting::PostFader => assert!(tail > 0.005, "post fader tail gone: {tail}"),
                _ => assert!(tail < 1e-4, "insert heard with the fader down: {tail}"),
            }
        }
    }

    #[test]
    fn headphones_split_and_recorder() {
        let mut e = Engine::new(44100.0);
        e.decks[0].load(demo(0), Some(0));
        e.decks[0].playing = true;
        e.decks[0].volume = 0.0; // silent on the main mix
        e.decks[0].cue_phones = true;
        e.cue_mix = 0.0;
        e.routing = Routing::Split;
        let (tx, rx) = rtrb::RingBuffer::new(4 * 4410);
        e.rec_feed = Some(tx);
        let mut buf = vec![0.0f32; 2 * 4410];
        e.render(&mut buf, 2);
        let left = buf.iter().step_by(2).fold(0.0f32, |m, x| m.max(x.abs()));
        let right = buf.iter().skip(1).step_by(2).fold(0.0f32, |m, x| m.max(x.abs()));
        assert!(left < 1e-4 && right > 0.01, "left {left} right {right}");
        assert_eq!(rx.slots(), 2 * 4410, "the record bus reaches the recorder's ring");
    }

    /// A test tone track (220 Hz, 120 BPM grid from frame 0).
    fn tone(secs: f64, amp: f32) -> Arc<Track> {
        let sr = 44100usize;
        let frames = (secs * sr as f64) as usize;
        let mut data = Vec::with_capacity(frames * 2);
        for i in 0..frames {
            let v = amp * (2.0 * PI * 220.0 * i as f32 / sr as f32).sin();
            data.push(v);
            data.push(v);
        }
        Arc::new(Track {
            title: "tone".into(),
            artist: String::new(),
            sr: sr as u32,
            data,
            frames,
            bpm: 120.0,
            grid_offset: 0.0,
            auto_bpm: 120.0,
            auto_grid: 0.0,
            stream: None, wave: vec![[0.0; 6]; frames / crate::track::WAVE_HOP + 1],
            key: None,
        })
    }
    fn peak_after(e: &mut Engine, blocks: usize) -> f32 {
        let mut buf = vec![0.0f32; 2 * 1024];
        let mut peak = 0.0f32;
        for b in 0..blocks {
            e.render(&mut buf, 2);
            if b >= 2 {
                peak = peak.max(buf.iter().fold(0.0f32, |m, x| m.max(x.abs())));
            }
        }
        peak
    }
    fn tone_engine(hr: f32, lim: bool, t: LimiterType) -> Engine {
        let mut e = Engine::new(44100.0);
        e.decks[0].load(tone(5.0, 0.5), Some(0));
        e.decks[0].playing = true;
        e.decks[0].xf_side = XfSide::Thru;
        e.headroom_db = hr;
        e.limiter_on = lim;
        e.limiter_type = t;
        e
    }

    /// HV-292 / HV-302: the channel meters read after the channel fader by default (the LEDs fall with it); before it by choice.
    #[test]
    fn channel_meter_follows_the_fader_after_it_and_not_before_it() {
        assert!(Engine::new(44100.0).meter_post_fader, "post-fader is the default");
        let mut post = tone_engine(0.0, false, LimiterType::Classic);
        peak_after(&mut post, 10);
        let full = post.decks[0].meter;
        post.decks[0].volume = 0.25;
        peak_after(&mut post, 40);
        assert!(post.decks[0].meter < full * 0.5, "post-fader: the meter fell with the fader ({} of {full})", post.decks[0].meter);
        let mut pre = tone_engine(0.0, false, LimiterType::Classic);
        pre.meter_post_fader = false;
        peak_after(&mut pre, 10);
        let full = pre.decks[0].meter;
        pre.decks[0].volume = 0.25;
        peak_after(&mut pre, 40);
        assert!((pre.decks[0].meter - full).abs() < 0.05, "pre-fader: the meter ignores the fader ({} of {full})", pre.decks[0].meter);
    }

    /// HV-302: the lit LED count the mixer draws (the same `deck.meter` it reads) drops when the fader comes down.
    #[test]
    fn channel_leds_fall_with_the_fader() {
        use crate::widgets::meter16_lit;
        let mut e = tone_engine(0.0, false, LimiterType::Classic);
        peak_after(&mut e, 10);
        let up = meter16_lit(e.decks[0].meter);
        e.decks[0].volume = 0.25;
        peak_after(&mut e, 40);
        let down = meter16_lit(e.decks[0].meter);
        assert!(up >= 10 && down + 3 <= up, "LEDs lit: {up} at full fader, {down} at 0.25");
        e.decks[0].volume = 0.0;
        peak_after(&mut e, 80);
        assert_eq!(meter16_lit(e.decks[0].meter), 0, "fader at zero: no LED lit");
    }

    #[test]
    fn headroom_and_limiter_levels() {
        // defaults from sub_140c04fe0: limiter on, Transparent, headroom -3 dB, autogain on
        let d = Engine::new(44100.0);
        assert!(d.limiter_on && d.limiter_type == LimiterType::Maximizer && d.headroom_db == -3.0 && d.autogain);
        // headroom lowers the channel level by its amount (limiter off: nothing else acts)
        let p0 = peak_after(&mut tone_engine(0.0, false, LimiterType::Classic), 20);
        let p6 = peak_after(&mut tone_engine(-6.0, false, LimiterType::Classic), 20);
        assert!((p0 - 0.5).abs() < 0.01, "{p0}");
        assert!((20.0 * (p6 / p0).log10() + 6.0).abs() < 0.1, "{p0} {p6}");
        // channel meters: with Apply Headroom to Channel Meters they show the lowered level
        let mut e = tone_engine(-6.0, false, LimiterType::Classic);
        peak_after(&mut e, 10);
        assert!((e.decks[0].meter - 0.5).abs() < 0.02, "meter {}", e.decks[0].meter);
        e.headroom_meters = true;
        e.decks[0].meter = 0.0;
        peak_after(&mut e, 10);
        assert!((e.decks[0].meter - 0.25).abs() < 0.02, "meter {}", e.decks[0].meter);
        // a loud mix: past full scale without the limiter, held below it by each limiter type
        for t in mixer::LIMITER_TYPES {
            let mut e = tone_engine(0.0, true, t);
            e.decks[0].gain = 1.0; // +12 dB
            let p = peak_after(&mut e, 30);
            assert!(p <= 1.0 + 1e-5 && p > 0.8, "{t:?}: {p}");
        }
        let mut e = tone_engine(0.0, false, LimiterType::Classic);
        e.decks[0].gain = 1.0;
        assert!(peak_after(&mut e, 30) > 1.5, "limiter off must not limit");
        // the Maximizer's boost lifts a quiet mix: 0.5 at -12 dB headroom, +6 dB boost
        let mut e = tone_engine(-12.0, true, LimiterType::Maximizer);
        e.max_boost_db = 6.0;
        let p = peak_after(&mut e, 40);
        assert!((p - 0.5 * 0.2512 * 1.9953).abs() < 0.01, "{p}");
        // mono master output
        let mut e = tone_engine(0.0, false, LimiterType::Classic);
        e.decks[0].pan = 0.0; // left only
        e.master_mono = true;
        let mut buf = vec![0.0f32; 2 * 1024];
        for _ in 0..4 {
            e.render(&mut buf, 2);
        }
        assert!(buf.chunks(2).all(|f| (f[0] - f[1]).abs() < 1e-6));
        assert!(buf.iter().any(|x| x.abs() > 0.1));
    }

    #[test]
    fn maximizer_defaults_and_its_three_internal_instances() {
        // the user's Traktor 3.11.1: OzoneMaximizer.Threshold -3.0 (a 3 dB boost), Preset 0
        let d = Engine::new(44100.0);
        assert!(d.max_boost_db == 3.0 && d.max_release == mixer::REL_FAST && d.max_ceiling_db == mixer::DEFAULT_CEILING_DB);
        // a quiet cued deck: the Monitor bus instance lifts the headphones by the same boost as
        // the master, so the deck is heard at the level it has on the master
        let mut e = tone_engine(0.0, true, LimiterType::Maximizer);
        e.max_boost_db = 6.0;
        e.decks[0].load(tone(5.0, 0.1), Some(0));
        e.decks[0].playing = true;
        e.decks[0].cue_phones = true;
        e.routing = Routing::Outputs34;
        e.outputs.monitor = [Some(2), Some(3)];
        e.cue_mix = 0.0;
        e.cue_vol = 1.0;
        let mut buf = vec![0.0f32; 4 * 1024];
        let (mut pm, mut pp) = (0.0f32, 0.0f32);
        for b in 0..30 {
            e.render(&mut buf, 4);
            if b >= 4 {
                for f in buf.chunks(4) {
                    pm = pm.max(f[0].abs());
                    pp = pp.max(f[2].abs());
                }
            }
        }
        let boosted = 0.1 * 10f32.powf(6.0 / 20.0);
        assert!((pm - boosted).abs() < 0.005 && (pp - boosted).abs() < 0.005, "master {pm} phones {pp}");
        // a loud mix with the whole boost: master, headphones (MIX knob half way) and recording
        // all held at the ceiling
        let mut e = tone_engine(0.0, true, LimiterType::Maximizer);
        e.max_boost_db = mixer::MAX_BOOST_DB;
        e.decks[0].gain = 1.0;
        e.decks[0].cue_phones = true;
        e.routing = Routing::Outputs34;
        e.outputs.monitor = [Some(2), Some(3)];
        e.cue_mix = 0.5;
        e.cue_vol = 1.0;
        e.outputs.record = [Some(4), Some(5)];
        e.rec_gain = 1.0;
        let mut buf = vec![0.0f32; 6 * 1024];
        let mut p = [0.0f32; 6];
        for _ in 0..30 {
            e.render(&mut buf, 6);
            for f in buf.chunks(6) {
                for c in 0..6 {
                    p[c] = p[c].max(f[c].abs());
                }
            }
        }
        for c in [0, 2, 4] {
            // a new engine's Maximizer holds the peaks at its default ceiling (-1.0 dB, HV-261)
            let ceiling = 10f32.powf(mixer::DEFAULT_CEILING_DB / 20.0);
            assert!(p[c] <= ceiling + 1e-6 && p[c] > 0.85, "channel {}: {p:?}", c + 1);
        }
        assert!(e.limiters[0].take_reduction_db() > 12.0);
    }

    /// HV-303: the headphones' CUE / MIX knob measured at full cue, full master and half way.
    /// Deck A (0.2) is cued only (fader down); deck B (0.4) is on the master and not cued.
    #[test]
    fn hv303_cue_mix_knob_isolates_cue_or_master_or_blends() {
        let run = |mix: f32| {
            let mut e = tone_engine(0.0, false, LimiterType::Classic);
            e.decks[0].load(tone(5.0, 0.2), Some(0));
            e.decks[0].playing = true;
            e.decks[0].volume = 0.0;
            e.decks[0].cue_phones = true;
            e.decks[1].load(tone(5.0, 0.4), Some(0));
            e.decks[1].playing = true;
            e.decks[1].xf_side = XfSide::Thru;
            e.routing = Routing::Outputs34;
            e.outputs.monitor = [Some(2), Some(3)];
            e.cue_mix = mix;
            e.cue_vol = 1.0;
            let mut buf = vec![0.0f32; 4 * 1024];
            let (mut pm, mut pp) = (0.0f32, 0.0f32);
            for b in 0..20 {
                e.render(&mut buf, 4);
                if b >= 4 {
                    for f in buf.chunks(4) {
                        pm = pm.max(f[0].abs());
                        pp = pp.max(f[2].abs());
                    }
                }
            }
            (pm, pp)
        };
        let (main_c, cue_only) = run(0.0);
        let (_, master_only) = run(1.0);
        let (_, blend) = run(0.5);
        println!("HV-303 levels: main {main_c:.4}, full cue {cue_only:.4}, full master {master_only:.4}, half {blend:.4}");
        assert!(main_c > 0.3, "deck B is on the master: {main_c}");
        assert!((cue_only - 0.2).abs() < 0.01, "full cue is deck A alone: {cue_only}");
        assert!((master_only - main_c).abs() < 0.01, "full master is the master alone: {master_only} vs {main_c}");
        assert!((blend - 0.5 * (cue_only + master_only)).abs() < 0.02, "half way blends both: {blend}");
    }

    #[test]
    fn limiter_off_is_bit_exact_whatever_its_type() {
        // with the limiter off, its type, the Maximizer's boost and preset leave no trace on the
        // main, monitor or record output
        let run = |t: LimiterType, boost: f32, preset: usize| {
            let mut e = tone_engine(-3.0, false, t);
            e.decks[0].gain = 1.0; // +12 dB, past full scale
            e.decks[0].cue_phones = true;
            e.routing = Routing::Outputs34;
            e.outputs.monitor = [Some(2), Some(3)];
            e.cue_mix = 0.3;
            e.outputs.record = [Some(4), Some(5)];
            e.max_boost_db = boost;
            e.max_release = if preset == 1 { mixer::REL_SLOW } else { mixer::REL_FAST };
            let mut out = Vec::new();
            let mut buf = vec![0.0f32; 6 * 1024];
            for _ in 0..10 {
                e.render(&mut buf, 6);
                out.extend(buf.iter().map(|x| x.to_bits()));
            }
            out
        };
        let base = run(LimiterType::Classic, 0.0, 0);
        assert!(base.iter().any(|&b| f32::from_bits(b).abs() > 1.2), "the master is not limited");
        assert_eq!(base, run(LimiterType::Transparent, 0.0, 0));
        assert_eq!(base, run(LimiterType::Maximizer, mixer::MAX_BOOST_DB, 1));
    }

    #[test]
    fn autogain_is_applied_at_load() {
        let mut d = Deck::new(XfSide::Left, 44100.0);
        d.gain = 0.9;
        mixer::on_load(&mut d, true, Some(-6.0), false);
        assert!((knob_db(d.gain) + 6.0).abs() < 0.01, "{}", knob_db(d.gain));
        assert_eq!(d.auto_gain_db, Some(-6.0));
        // Enable Autogain off: the knob stays
        d.gain = 0.7;
        mixer::on_load(&mut d, false, Some(-6.0), false);
        assert_eq!(d.gain, 0.7);
        // Reset all mixer controls, then autogain
        d.eq = [0.1; 3];
        mixer::on_load(&mut d, true, Some(3.0), true);
        assert_eq!(d.eq, [0.5; 3]);
        assert!((knob_db(d.gain) - 3.0).abs() < 0.01);
        // no analysed gain: the reset leaves 0 dB
        mixer::on_load(&mut d, true, None, true);
        assert_eq!(d.gain, 0.5);
    }

    /// Two decks of the same tone playing, A the tempo master at +4 %, B synced to it.
    fn handover_rig() -> (Engine, Vec<f32>) {
        let mut e = Engine::new(44100.0);
        for d in 0..2 {
            e.decks[d].load(tone(60.0, 0.1), Some(d));
        }
        let mut buf = vec![0.0f32; 2 * 441];
        e.decks[0].tempo = 0.5;
        e.decks[0].playing = true;
        e.render(&mut buf, 2);
        e.decks[1].sync = true;
        e.decks[1].playing = true;
        for _ in 0..40 {
            e.render(&mut buf, 2);
        }
        assert_eq!(e.master_deck, Some(0));
        (e, buf)
    }

    fn ph_gap(a: f64, b: f64) -> f64 {
        let d = (a - b).rem_euclid(1.0);
        d.min(1.0 - d)
    }

    #[test]
    fn sync_on_the_master_hands_the_tempo_to_the_master_clock() {
        // HV-089, the user's requirement: SYNC on the master deck hands over to the Master Clock
        for already_lit in [false, true] {
            let (mut e, mut buf) = handover_rig();
            assert!(e.auto_master);
            if already_lit {
                // a master deck whose SYNC stayed lit (HV-033; lit here with the setting off,
                // as a synced deck that became master by AUTO): the press turns it off
                e.sync_to_clock = false;
                e.decks[0].sync = true;
                e.render(&mut buf, 2);
                assert_eq!(e.master_deck, Some(0));
                e.sync_to_clock = true;
                e.decks[0].sync = false;
            } else {
                e.decks[0].sync = true;
            }
            let (bpm_a, bpm_b) = (e.decks[0].bpm().unwrap(), e.decks[1].bpm().unwrap());
            let (ph_a, ph_b) = (e.decks[0].phase(), e.decks[1].phase());
            e.render(&mut buf, 2);
            // the clock is master, at the deck's tempo, and holds it (AUTO off)
            assert_eq!(e.master_deck, None, "lit before: {already_lit}");
            assert!(!e.auto_master);
            assert!((e.clock_bpm - bpm_a).abs() < 1e-6, "clock {} deck {}", e.clock_bpm, bpm_a);
            assert!(e.decks[0].sync, "the deck shows SYNC and follows the clock");
            // no tempo or phase jump on either deck (one 10 ms block on)
            let adv = bpm_a / 60.0 * 0.01;
            assert!((e.decks[0].bpm().unwrap() - bpm_a).abs() < 0.01 && (e.decks[1].bpm().unwrap() - bpm_b).abs() < 0.01);
            assert!(ph_gap(e.decks[0].phase(), ph_a + adv) < 0.01, "deck A's beat moved");
            assert!(ph_gap(e.decks[1].phase(), ph_b + adv) < 0.01, "deck B's beat moved");
            // both follow the clock, on its beat, for the next seconds
            for _ in 0..300 {
                e.render(&mut buf, 2);
            }
            assert_eq!(e.master_deck, None, "the clock holds the tempo master");
            assert!((e.clock_bpm - bpm_a).abs() < 1e-6, "the clock holds the tempo");
            for d in 0..2 {
                assert!((e.decks[d].bpm().unwrap() - bpm_a).abs() < 0.01);
                assert!(ph_gap(e.decks[d].phase(), e.master_phase()) < 0.02, "deck {d} on the clock's beat");
            }
            // a deck's MASTER takes it back
            e.set_master_deck(1);
            e.render(&mut buf, 2);
            assert_eq!(e.master_deck, Some(1));
        }
    }

    #[test]
    fn sync_on_the_master_in_manual_mode_and_with_the_setting_off() {
        // manual master mode: the same hand-over
        let (mut e, mut buf) = handover_rig();
        e.auto_master = false;
        e.set_master_deck(0);
        e.render(&mut buf, 2);
        let bpm = e.decks[0].bpm().unwrap();
        e.decks[0].sync = true;
        e.render(&mut buf, 2);
        assert_eq!(e.master_deck, None);
        assert!((e.clock_bpm - bpm).abs() < 1e-6);
        // the setting off: Traktor's behaviour, the deck stays master
        let (mut e, mut buf) = handover_rig();
        e.sync_to_clock = false;
        e.decks[0].sync = true;
        for _ in 0..10 {
            e.render(&mut buf, 2);
        }
        assert_eq!(e.master_deck, Some(0));
        assert!(e.auto_master);
        // SYNC on a deck that is not the master: as before
        let (mut e, mut buf) = handover_rig();
        e.decks[1].sync = false;
        e.render(&mut buf, 2);
        e.decks[1].sync = true;
        e.render(&mut buf, 2);
        assert_eq!(e.master_deck, Some(0));
    }

    #[test]
    fn master_clock_and_auto_rules() {
        let mut e = Engine::new(44100.0);
        for d in 0..3 {
            e.decks[d].load(tone(60.0, 0.1), Some(d));
        }
        let mut buf = vec![0.0f32; 2 * 441];
        // nothing plays: the Master Clock is tempo master
        e.render(&mut buf, 2);
        assert_eq!(e.master_deck, None);
        // AUTO: the deck that starts becomes master, the clock follows its tempo
        e.decks[0].tempo = 0.5; // +4 % at 8 %
        e.decks[0].playing = true;
        e.render(&mut buf, 2);
        assert_eq!(e.master_deck, Some(0));
        assert!((e.clock_bpm - 124.8).abs() < 0.01, "{}", e.clock_bpm);
        // a second deck started while the master plays does not take over
        e.decks[2].playing = true;
        e.render(&mut buf, 2);
        assert_eq!(e.master_deck, Some(0));
        // the master stops: a playing synced deck takes over
        e.decks[1].sync = true;
        e.decks[1].playing = true;
        e.render(&mut buf, 2);
        e.decks[0].playing = false;
        e.render(&mut buf, 2);
        assert_eq!(e.master_deck, Some(1));
        // the master stops and no synced deck plays: the Master Clock takes over
        e.decks[1].playing = false;
        e.render(&mut buf, 2);
        assert_eq!(e.master_deck, None, "deck C plays but is not synced");
        e.decks[2].playing = false;
        // Master Clock as tempo source: decks sync to its tempo and beat
        e.clock_as_master();
        assert!(!e.auto_master);
        e.set_clock_bpm(128.0);
        e.decks[1].pos = 0.3 * 22050.0 + 44100.0;
        e.decks[1].playing = true;
        e.decks[1].sync = true;
        e.sync_deck(1, true);
        for _ in 0..30 {
            e.render(&mut buf, 2);
        }
        assert_eq!(e.master_deck, None, "manual mode keeps the clock");
        assert!((e.decks[1].bpm().unwrap() - 128.0).abs() < 0.01, "{:?}", e.decks[1].bpm());
        let mut dp = (e.master_phase() - e.decks[1].phase()).abs();
        if dp > 0.5 {
            dp = 1.0 - dp;
        }
        assert!(dp < 0.02, "phase to the clock {dp}");
        // the clock bend moves the synced deck too
        e.clock_bend = 1.0;
        e.render(&mut buf, 2);
        assert!(e.decks[1].bpm().unwrap() > 128.5);
        e.clock_bend = 0.0;
        // a deck MASTER button in manual mode
        e.set_master_deck(0);
        e.render(&mut buf, 2);
        assert_eq!(e.master_deck, Some(0), "stays though deck A is stopped");
        // Only On-Air Decks can be Tempo Master: a deck with its fader down does not become master
        let mut e = Engine::new(44100.0);
        e.on_air_master = true;
        e.decks[0].load(tone(60.0, 0.1), Some(0));
        e.decks[0].volume = 0.0;
        e.decks[0].playing = true;
        e.render(&mut buf, 2);
        assert_eq!(e.master_deck, None);
        e.decks[0].volume = 1.0;
        e.render(&mut buf, 2);
        assert_eq!(e.master_deck, Some(0), "on air now");
    }

    #[test]
    fn eq_types_in_the_mixer_and_persist_key() {
        for t in mixer::EQ_TYPES {
            let mut e = tone_engine(0.0, false, LimiterType::Classic);
            e.eq_type = t;
            let p = peak_after(&mut e, 20);
            assert!((p - 0.5).abs() < 0.03, "{t:?} not flat: {p}");
            e.decks[0].kill = [true; 3];
            e.decks[0].kill_midlow = true;
            let p = peak_after(&mut e, 20);
            assert!(p < 0.01, "{t:?} kills left {p}");
        }
        // every filter type runs in the channel
        for ft in mixer::FILTER_TYPES {
            let mut e = tone_engine(0.0, false, LimiterType::Classic);
            e.filter_type = ft;
            e.decks[0].filter = 0.2;
            let p = peak_after(&mut e, 20);
            assert!(p.is_finite() && p > 0.01, "{ft:?}: {p}");
        }
        // Key Lock (Preserve Pitch): locks the key heard after a tempo change
        let mut d = Deck::new(XfSide::Left, 44100.0);
        d.keylock = false;
        d.tempo = 0.5; // +4 %
        d.keylock_preserve();
        assert!(d.keylock);
        let k = 12.0 * 1.04f64.log2();
        assert!((d.key_total() - k).abs() < 1e-9);
        assert!((d.pitch_semitones() - k).abs() < 1e-9);
        d.tempo = 0.0;
        assert!((d.pitch_semitones() - k).abs() < 1e-9, "the key stays when the tempo changes");
        // the stripe Key Lock off and on resets the key (and the Key knob)
        d.toggle_keylock();
        d.toggle_keylock();
        assert_eq!(d.key_total(), 0.0);
    }

    #[test]
    fn gain_curve_matches_sheet() {
        assert!((knob_db(0.5)).abs() < 1e-4);
        assert!((knob_db(1.0) - 12.04).abs() < 0.01);
        let (l, r) = Engine::xf_gains(0.0, 0.0);
        assert!((l - r).abs() < 1e-6 && (l - 0.7071).abs() < 0.001);
        let (l, r) = Engine::xf_gains(-1.0, 0.0);
        assert!((l - 1.0).abs() < 1e-6 && r.abs() < 1e-6);
        // Classic EQ fully left is floored at CLASSIC_EQ_MIN_DB
        let db = eq_db(EqType::Classic, 0.0);
        assert!((db - CLASSIC_EQ_MIN_DB).abs() < 0.2, "{db}");
    }

    #[test]
    fn a_manual_master_on_a_stopped_deck_is_ignored_in_auto() {
        // 1.F3: Traktor shows no change when MASTER is pressed on a stopped deck in AUTO
        let mut e = Engine::new(44100.0);
        e.decks[0].load(tone(60.0, 0.1), Some(0));
        e.decks[1].load(tone(60.0, 0.1), Some(1));
        assert!(e.auto_master);
        e.set_master_deck(1);
        assert_eq!(e.master_deck, None, "a stopped deck does not become master");
        // a playing deck does
        e.decks[1].playing = true;
        e.set_master_deck(1);
        assert_eq!(e.master_deck, Some(1));
        // AUTO off: any loaded deck, playing or not
        e.auto_master = false;
        e.set_master_deck(0);
        assert_eq!(e.master_deck, Some(0));
        // an empty deck never
        e.set_master_deck(3);
        assert_eq!(e.master_deck, Some(0));
    }
}

/// HV-168 investigation: where a CUE stab on a synced deck really starts.
#[cfg(test)]
mod cue_stab_tests {
    use super::*;
    use crate::library::DEMOS;
    use std::fmt::Write as _;

    fn track(i: usize) -> Arc<Track> {
        static C: std::sync::OnceLock<Vec<Arc<Track>>> = std::sync::OnceLock::new();
        C.get_or_init(|| DEMOS.iter().map(|d| Arc::new(crate::track::demo_track(d.title, d.bpm, d.bars, d.root, d.style))).collect())[i].clone()
    }

    /// A cue deck (1) with its cue on a beat, and a master: deck 0 playing (`clock` false) or the Master Clock.
    fn rig(clock: bool, sync: bool, beat_sync: bool, quant: bool) -> Engine {
        let mut e = Engine::new(44100.0);
        e.beat_sync = beat_sync;
        e.quant = quant;
        e.snap = true;
        e.auto_master = false;
        e.decks[0].load(track(1), Some(0));
        e.decks[1].load(track(0), Some(1));
        let cue = e.decks[1].grid.pos_of_beat(8.0);
        e.decks[1].cue = cue;
        e.decks[1].pos = cue;
        e.decks[1].sync = sync;
        if clock {
            e.clock_as_master();
            e.clock_bpm = 120.0;
        } else {
            e.decks[0].playing = true;
            e.master_deck = Some(0);
        }
        e
    }

    /// A long demo song (100 bars) at `bpm`, so that no deck reaches its end during a 64 bar test.
    fn long_track(bpm: f64) -> Arc<Track> {
        let d = &DEMOS[0];
        Arc::new(crate::track::demo_track(d.title, bpm, 100, d.root, d.style))
    }

    /// HV-156 (5), HV-147 per loop: a Loop Deck loop recorded from a deck stays on that deck's beat for 64 bars (while that deck has a tempo
    /// of its own and changes it), and a loop with no source deck stays on the Master Clock's.
    #[test]
    fn a_covered_deck_that_is_started_makes_no_sound_and_stays_stopped() {
        let mut e = Engine::new(44100.0);
        e.decks[2].load(long_track(120.0), Some(2));
        e.decks[2].covered = true;
        e.decks[2].playing = true; // any route
        let mut buf = vec![0.0f32; 2 * 1024];
        e.render(&mut buf, 2);
        assert!(buf.iter().all(|&x| x == 0.0), "a covered deck is silent from the very first block");
        assert!(!e.decks[2].playing && e.decks[2].start_refused && e.decks[2].track.is_some());
        e.decks[2].covered = false;
        e.decks[2].playing = true;
        e.render(&mut buf, 2);
        assert!(e.decks[2].playing && buf.iter().any(|&x| x != 0.0), "uncovered it plays as before");
    }

    #[test]
    fn every_start_route_on_a_covered_deck_leaves_the_flag_false_in_the_copy_too() {
        let mut e = Engine::new(44100.0);
        e.decks[2].load(long_track(120.0), Some(2));
        e.decks[2].covered = true;
        let d = &mut e.decks[2];
        d.toggle_play();
        assert!(!d.playing, "play button / key / X1");
        d.cue_down();
        assert!(!d.playing && d.hold.is_none(), "cue press (a stab)");
        d.cup_down();
        d.cup_up();
        assert!(!d.playing, "cue-play");
        d.hotcue_down(0);
        assert!(!d.playing && d.hold.is_none(), "hotcue press");
        assert!(d.start_refused, "the screen is told why");
        d.covered = false;
        d.toggle_play();
        assert!(d.playing, "uncovered it starts as before");
    }

    #[test]
    fn a_loop_deck_loop_stays_on_its_source_decks_beat_for_64_bars_and_on_the_masters_when_it_has_no_source() {
        use crate::loopdeck::LoopDeck;
        let mut e = Engine::new(44100.0);
        e.beat_sync = true;
        e.auto_master = false;
        e.decks[0].load(long_track(120.0), Some(0));
        e.decks[1].load(long_track(128.0), Some(1));
        e.decks[0].playing = true;
        e.master_deck = Some(0);
        e.decks[1].playing = true;
        e.decks[1].tempo = 0.02; // a tempo of its own, not the master's
        e.decks[2].loopdeck = true;
        e.decks[2].sync = true;
        let mut ld = LoopDeck::new(44100.0);
        for l in ld.lanes.iter_mut() {
            l.rec.size = 4;
            l.rec.quantise = false;
            l.rec.follow_tempo = false;
            l.rec.decay = 0.0;
            l.rec.dry_wet = 0.5;
        }
        ld.lanes[0].src_deck = Some(1); // loop 1 records deck B's own sound
        e.loopdecks[2] = Some(Box::new(ld));
        // (one block first so that the decks have their beats)
        let mut buf = vec![0.0f32; 2 * 2048];
        e.render(&mut buf, 2);
        e.lane_record(2, 0, 128.0, 44100.0);
        e.lane_record(2, 1, 120.0, 44100.0);
        {
            let ld = e.loopdecks[2].as_ref().unwrap();
            assert_eq!(ld.lanes[0].rec.lock_deck, 1, "loop 1 locks to deck B");
            assert_eq!(ld.lanes[1].rec.lock_deck, -1, "loop 2 has no source deck: the Master Clock");
        }
        let (mut worst_src, mut worst_master) = (0.0f64, 0.0f64);
        let bars64 = 64.0 * 4.0; // beats
        let start = e.decks[1].beats();
        let mut changed = false;
        let mut blocks = 0;
        while e.decks[1].beats() - start < bars64 {
            // half-way the source deck's tempo changes: the loop goes with it
            if !changed && e.decks[1].beats() - start > bars64 / 2.0 {
                e.decks[1].tempo = -0.03;
                changed = true;
            }
            e.render(&mut buf, 2);
            blocks += 1;
            assert!(blocks < 6000, "the source deck never got through 64 bars");
            let ld = e.loopdecks[2].as_ref().unwrap();
            assert!(e.decks[1].playing && e.decks[0].playing, "no deck reached its end");
            // the loop's own beat counter against the deck's beat grid (a block's worth of beats at most apart)
            worst_src = worst_src.max((ld.lanes[0].rec.beat_now() - e.decks[1].beats()).abs());
            worst_master = worst_master.max((ld.lanes[1].rec.beat_now() - e.fx_clock).abs());
        }
        assert!(changed, "the tempo change happened");
        assert!(worst_src < 0.05, "the locked loop moved {worst_src} beats away from its source deck's beat over 64 bars");
        assert!(worst_master < 0.05, "the free loop moved {worst_master} beats away from the Master Clock over 64 bars");
        // and the two are different timelines: the decks' tempi differ, so after 64 bars they are beats apart
        let ld = e.loopdecks[2].as_ref().unwrap();
        assert!((ld.lanes[0].rec.beat_now() - ld.lanes[1].rec.beat_now()).abs() > 2.0, "the locked and the free loop are on different beats");
        assert!(!ld.lanes[0].rec.lock_lost, "the lock held for the whole run");
    }

    /// A loop whose source deck stops goes over to the Master Clock with no jump of its beat counter.
    #[test]
    fn a_loop_whose_source_deck_stops_goes_over_to_the_master_clock_without_a_jump() {
        use crate::loopdeck::LoopDeck;
        let mut e = Engine::new(44100.0);
        e.auto_master = false;
        e.decks[0].load(long_track(120.0), Some(0));
        e.decks[1].load(long_track(128.0), Some(1));
        e.decks[0].playing = true;
        e.master_deck = Some(0);
        e.decks[1].playing = true;
        e.decks[2].loopdeck = true;
        e.decks[2].sync = true;
        let mut ld = LoopDeck::new(44100.0);
        ld.lanes[0].rec.size = 4;
        ld.lanes[0].rec.quantise = false;
        ld.lanes[0].rec.follow_tempo = false;
        ld.lanes[0].src_deck = Some(1);
        e.loopdecks[2] = Some(Box::new(ld));
        let mut buf = vec![0.0f32; 2 * 2048];
        e.render(&mut buf, 2);
        e.lane_record(2, 0, 128.0, 44100.0);
        for _ in 0..40 {
            e.render(&mut buf, 2);
        }
        let before = e.loopdecks[2].as_ref().unwrap().lanes[0].rec.beat_now();
        e.decks[1].playing = false;
        e.render(&mut buf, 2);
        let ld = e.loopdecks[2].as_ref().unwrap();
        let after = ld.lanes[0].rec.beat_now();
        assert!(ld.lanes[0].rec.lock_lost && ld.lanes[0].rec.lock_deck == -1, "the loop says it lost its source");
        // one block of 2048 frames at 128 BPM is 0.1 beat: a jump would be a lot more
        assert!((after - before).abs() < 0.3, "the loop's beat counter jumped {before} -> {after}");
        // and it follows the Master Clock from then on
        for _ in 0..40 {
            e.render(&mut buf, 2);
        }
        let ld = e.loopdecks[2].as_ref().unwrap();
        assert!((ld.lanes[0].rec.beat_now() - e.fx_clock).abs() < 0.3, "{} vs {}", ld.lanes[0].rec.beat_now(), e.fx_clock);
    }

    /// A Loop Deck on deck 2 with loop 1 recording deck 1 (128 BPM, playing), deck 0 the tempo master at 120 BPM; the first pass is recorded
    /// and the loop plays. Returns the engine and the render buffer.
    fn lane_rig(master: usize) -> (Engine, Vec<f32>) {
        use crate::loopdeck::LoopDeck;
        let mut e = Engine::new(44100.0);
        e.auto_master = false;
        e.decks[0].load(long_track(120.0), Some(0));
        e.decks[1].load(long_track(128.0), Some(1));
        e.decks[0].playing = true;
        e.decks[1].playing = true;
        e.master_deck = Some(master);
        e.decks[2].loopdeck = true;
        e.decks[2].sync = true;
        let mut ld = LoopDeck::new(44100.0);
        ld.lanes[0].rec.size = 4;
        ld.lanes[0].rec.quantise = false;
        ld.lanes[0].rec.follow_tempo = false;
        ld.lanes[0].rec.decay = 0.0;
        ld.lanes[0].rec.dry_wet = 0.5;
        ld.lanes[0].src_deck = Some(1);
        e.loopdecks[2] = Some(Box::new(ld));
        let mut buf = vec![0.0f32; 2 * 2048];
        e.render(&mut buf, 2);
        e.lane_record(2, 0, 128.0, 44100.0);
        for _ in 0..40 {
            e.render(&mut buf, 2);
        }
        (e, buf)
    }

    /// The loop's rate (beats per frame) over each block, from its beat counter, and whether it was the block where the loop's counter
    /// was moved over to the Master Clock's (the loop's content does not move: the counter is only relabelled, so that block's delta says
    /// nothing about the rate).
    fn lane_rates(e: &mut Engine, buf: &mut Vec<f32>, blocks: usize) -> Vec<(f64, bool)> {
        let mut prev = e.loopdecks[2].as_ref().unwrap().lanes[0].rec.beat_now();
        let mut was_ramp = e.loopdecks[2].as_ref().unwrap().lanes[0].ctx.ramp;
        let mut out = Vec::new();
        for _ in 0..blocks {
            e.render(buf, 2);
            let l = &e.loopdecks[2].as_ref().unwrap().lanes[0];
            let now = l.rec.beat_now();
            out.push(((now - prev) / 2048.0, was_ramp && !l.ctx.ramp));
            prev = now;
            was_ramp = l.ctx.ramp;
        }
        out
    }

    /// HV-156 (c1), V1+ REQ: a loop that lost its source deck reaches the Master Clock's tempo by the SMOOTH path: its rate never steps (it
    /// changes by at most the rate of a full 6 % Glide), it ends at the Master Clock's tempo, and the beat counter does not jump.
    #[test]
    fn a_loop_that_lost_its_source_ramps_to_the_master_clocks_tempo_and_never_steps() {
        let (mut e, mut buf) = lane_rig(0); // deck 0 (120 BPM) is the tempo master, deck 1 (128 BPM) the loop's source
        let before: Vec<f64> = lane_rates(&mut e, &mut buf, 4).iter().map(|r| r.0).collect();
        let src_inc = 128.0 / 60.0 / 44100.0;
        assert!((before[3] / src_inc - 1.0).abs() < 0.01, "locked: the loop runs at the source deck's tempo ({} vs {src_inc})", before[3]);
        e.decks[1].playing = false; // the source stops
        let rates = lane_rates(&mut e, &mut buf, 80);
        let master_inc = 120.0 / 60.0 / 44100.0;
        let cap = (GLIDE_MAX / PHASE_LOCK_SECS) * (2048.0 / 44100.0) * 1.02; // relative change per block at the full Glide rate
        let mut last = before[3];
        for (k, &(r, relabel)) in rates.iter().enumerate() {
            if relabel {
                continue; // (the counter is moved over to the Master Clock's here; the loop does not move)
            }
            assert!(((r - last) / last).abs() <= cap + 1e-6, "block {k}: the loop's rate stepped {last} -> {r}");
            last = r;
        }
        assert!(rates.iter().any(|&(r, _)| (r / src_inc - 1.0).abs() > 0.005 && (r / master_inc - 1.0).abs() > 0.005), "it was in between: a ramp, not a step");
        assert!((last / master_inc - 1.0).abs() < 0.002, "it ends at the Master Clock's tempo ({last} vs {master_inc})");
        let ld = e.loopdecks[2].as_ref().unwrap();
        assert!(ld.lanes[0].rec.lock_lost && !ld.lanes[0].ctx.ramp, "it says it lost the source, and the ramp is over");
        // the hand-over's own measures (what the soak's state line reports): one hand-over, the largest tempo change between blocks within the
        // HV-185 ramp's 12 %/s, the beat counter did not jump
        let c = &ld.lanes[0].ctx;
        assert_eq!(c.ho_count, 1, "one hand-over");
        assert!(c.ho_rate > 1.0 && c.ho_rate <= (GLIDE_MAX / PHASE_LOCK_SECS * 100.0) as f32 * 1.03, "the largest tempo change {} %/s", c.ho_rate);
        assert!(c.ho_jump < 0.3, "the largest beat jump {}", c.ho_jump);
        // on the Master Clock's own counter again
        assert!((ld.lanes[0].rec.beat_now() - e.fx_clock).abs() < 0.3, "{} vs {}", ld.lanes[0].rec.beat_now(), e.fx_clock);
    }

    /// HV-156 (c2), V1+ REQ: the source deck WAS the tempo master and stops: the Master Clock holds its last tempo (as Traktor does), and the
    /// loop keeps playing at that tempo, with no change to hear.
    #[test]
    fn a_loop_whose_source_was_the_tempo_master_keeps_its_tempo_when_the_source_stops() {
        let (mut e, mut buf) = lane_rig(1); // deck 1 (128 BPM) is the tempo master AND the loop's source
        let master_before = e.master_bpm();
        assert!((master_before - 128.0).abs() < 1.0, "{master_before}");
        let before: Vec<f64> = lane_rates(&mut e, &mut buf, 4).iter().map(|r| r.0).collect();
        e.decks[1].playing = false;
        let rates: Vec<f64> = lane_rates(&mut e, &mut buf, 60).iter().map(|r| r.0).collect();
        assert!((e.master_bpm() - master_before).abs() < 1e-9, "the Master Clock holds the last tempo: {} -> {}", master_before, e.master_bpm());
        let inc = 128.0 / 60.0 / 44100.0;
        for (k, r) in rates.iter().enumerate() {
            assert!((r / before[3] - 1.0).abs() < 0.003, "block {k}: the loop's rate changed {} -> {r} (the source's tempo is {inc})", before[3]);
        }
        let ld = e.loopdecks[2].as_ref().unwrap();
        assert!(ld.lanes[0].rec.lock_lost, "it still says it lost the source");
        // HV-156 (23 Nov, DEV5): the hand-over is COUNTED although its ramp has no length (the source ran at the Master Clock's tempo): once, and
        // not again while the loop stays on the Master Clock
        assert_eq!(ld.lanes[0].ctx.ho_count, 1, "one hand-over, counted on the lock loss");
        assert!(ld.lanes[0].ctx.ho_jump < 0.3, "no jump: {}", ld.lanes[0].ctx.ho_jump);
    }

    /// HV-156 (1), V1+ REQ: two Loop Decks of EIGHT loops each (16 loops), all playing: what a callback costs against its period, and that
    /// nothing is late (ignored; --ignored --nocapture; the numbers go to the report).
    #[test]
    #[ignore = "perf-gate: callback budget wall-clock timing probe"]
    fn two_loop_decks_of_eight_loops_cost_a_callback_little() {
        use crate::loopdeck::{LoopDeck, LANES};
        let _stall = crate::workpool::STALL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let sr = 44100.0f32;
        let time = |decks: usize, full: bool| {
            let mut e = Engine::new(sr);
            e.auto_master = false;
            for i in 0..decks {
                e.decks[i].loopdeck = true;
                e.decks[i].sync = true;
                let mut ld = LoopDeck::new(sr);
                if full {
                    for l in ld.lanes.iter_mut() {
                        l.rec.dry_wet = 0.5;
                        l.rec.follow_tempo = false;
                        let n = 88200usize;
                        let bufs = [vec![[0.2f32; 2]; n + 100], vec![[0.0; 2]; n + 100], vec![[0.0; 2]; n + 100]];
                        let _ = l.rec.install(bufs, n, 4.0);
                    }
                }
                e.loopdecks[i] = Some(Box::new(ld));
            }
            let mut buf = vec![0.0f32; 2 * 512];
            for _ in 0..50 {
                e.render(&mut buf, 2);
            }
            let (mut worst, mut sum, n) = (0.0f64, 0.0f64, 600);
            for _ in 0..n {
                let t = std::time::Instant::now();
                e.render(&mut buf, 2);
                let s = t.elapsed().as_secs_f64();
                worst = worst.max(s);
                sum += s;
            }
            (sum / n as f64, worst)
        };
        let period = 512.0 / sr as f64;
        let (m0, w0) = time(2, false);
        let (m1, w1) = time(1, true);
        let (m2, w2) = time(2, true);
        eprintln!("callback period {:.2} ms; {} loops per Loop Deck", period * 1e3, LANES);
        eprintln!("two idle Loop Decks (16 empty loops): mean {:.3} ms, worst {:.3} ms", m0 * 1e3, w0 * 1e3);
        eprintln!("one Loop Deck, 8 loops playing: mean {:.3} ms ({:.1} % of the period), worst {:.3} ms", m1 * 1e3, m1 / period * 100.0, w1 * 1e3);
        eprintln!("two Loop Decks, 16 loops playing: mean {:.3} ms ({:.1} % of the period), worst {:.3} ms ({:.1} %)", m2 * 1e3, m2 / period * 100.0, w2 * 1e3, w2 / period * 100.0);
        assert!(w2 < period, "a callback with 16 loops playing was late: {w2} s against {period} s");
    }

    /// The RMS of what a loop of the Loop Deck on deck C holds (its recorded buffer).
    fn lane_rms(e: &Engine, k: usize) -> f64 {
        let rec = &e.loopdecks[2].as_ref().unwrap().lanes[k].rec;
        let mut v = vec![[0.0f32; 2]; rec.len];
        rec.copy_loop(&mut v);
        let s: f64 = v.iter().map(|x| (x[0] as f64).powi(2) + (x[1] as f64).powi(2)).sum();
        (s.max(0.0) / (2.0 * v.len().max(1) as f64)).sqrt()
    }

    /// HV-156 (3), V1+ REQ: what a loop records is its own choice. A chosen deck's own sound is taken BEFORE that deck's fader (the loop hears
    /// it with the fader down); the main mix is what the other decks' faders let through, and never the Loop Deck's own sound.
    #[test]
    fn a_loop_records_a_chosen_decks_own_sound_or_the_main_mix_as_chosen() {
        let _stall = crate::workpool::STALL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        use crate::loopdeck::LoopDeck;
        let run = |fader: f32| {
            let mut e = Engine::new(44100.0);
            e.auto_master = false;
            e.decks[0].load(long_track(120.0), Some(0));
            e.decks[1].load(long_track(120.0), Some(1));
            e.decks[0].playing = true;
            e.decks[1].playing = true;
            e.master_deck = Some(0);
            e.decks[0].volume = fader;
            e.decks[1].volume = fader;
            e.decks[2].loopdeck = true;
            e.decks[2].sync = true;
            let mut ld = LoopDeck::new(44100.0);
            for l in ld.lanes.iter_mut() {
                l.rec.size = 4;
                l.rec.quantise = false;
                l.rec.follow_tempo = false;
                l.rec.decay = 0.0;
                l.rec.dry_wet = 0.5;
            }
            ld.lanes[0].src_deck = Some(0); // deck A's own sound
            ld.lanes[1].src_deck = Some(1); // deck B's own sound
            // lane 2: the main mix (the default); lane 3: this deck itself is not a source (silence)
            ld.lanes[3].src_deck = Some(2);
            e.loopdecks[2] = Some(Box::new(ld));
            let mut buf = vec![0.0f32; 2 * 2048];
            e.render(&mut buf, 2);
            for k in 0..4 {
                e.lane_record(2, k, 120.0, 44100.0);
            }
            for _ in 0..70 {
                e.render(&mut buf, 2);
            }
            (0..4).map(|k| lane_rms(&e, k)).collect::<Vec<f64>>()
        };
        let down = run(0.0);
        assert!(down[0] > 0.01 && down[1] > 0.01, "a chosen deck is heard with its fader down: {down:?}");
        assert!(down[2] < 1e-4, "the main mix is what the faders let through: silence with both down: {down:?}");
        assert!(down[3] < 1e-4, "a loop never records its own deck: {down:?}");
        let up = run(1.0);
        assert!(up[2] > 0.01, "with the faders up the main mix carries the decks: {up:?}");
        assert!((up[0] - down[0]).abs() < 0.01 * down[0].max(1e-6) + 1e-4, "a chosen deck's loop does not depend on its fader: {} vs {}", up[0], down[0]);
    }

    /// HV-156 (2), V1+ REQ: in External mixing the Loop Deck has its OWN output pair, like any deck (the pair of its slot), and nothing of it
    /// reaches the other pairs; this is what takes the fifth sound onto a hardware mixer channel (HV-155).
    #[test]
    fn in_external_mixing_a_loop_deck_plays_to_its_own_output_pair_only() {
        let _stall = crate::workpool::STALL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        use crate::loopdeck::LoopDeck;
        let mut e = Engine::new(44100.0);
        e.auto_master = false;
        e.mixing = MixingMode::External;
        e.outputs = crate::outputs::OutputMap::for_device("", 8);
        e.outputs.decks = [crate::outputs::pair(0), crate::outputs::pair(2), crate::outputs::pair(4), crate::outputs::pair(6)];
        e.decks[2].loopdeck = true;
        e.decks[2].sync = true;
        let mut ld = LoopDeck::new(44100.0);
        let n = 88200usize;
        let l = &mut ld.lanes[0].rec;
        l.dry_wet = 0.5;
        l.follow_tempo = false;
        let bufs = [vec![[0.25f32; 2]; n + 100], vec![[0.0; 2]; n + 100], vec![[0.0; 2]; n + 100]];
        let _ = l.install(bufs, n, 4.0);
        e.loopdecks[2] = Some(Box::new(ld));
        let mut buf = vec![0.0f32; 8 * 512];
        let mut pk = [0.0f32; 8];
        for blk in 0..60 {
            e.render(&mut buf, 8);
            if blk > 20 {
                for fr in buf.chunks(8) {
                    for c in 0..8 {
                        pk[c] = pk[c].max(fr[c].abs());
                    }
                }
            }
        }
        assert!(pk[4] > 0.01 && pk[5] > 0.01, "the Loop Deck's own pair (deck C: outputs 5 and 6) carries it: {pk:?}");
        for c in [0, 1, 2, 3, 6, 7] {
            assert!(pk[c] < 1e-4, "output {} must stay silent: {pk:?}", c + 1);
        }
    }

    /// HV-156 (iv): an engine with a Loop Deck on deck C (2), External mixing, and an External Input ring that the test feeds.
    fn ext_rig() -> (Engine, rtrb::Producer<f32>, rtrb::Producer<f32>) {
        use crate::loopdeck::LoopDeck;
        let mut e = Engine::new(44100.0);
        e.auto_master = false;
        e.mixing = MixingMode::External;
        // two rings with the same contents: the engine's, and the reference the test reads with the old per-frame rule
        let (tx, rx) = rtrb::RingBuffer::<f32>::new(44100 * 4);
        let (txr, rxr) = rtrb::RingBuffer::<f32>::new(44100 * 4);
        e.ext_ring = Some(rx);
        e.decks[2].loopdeck = true;
        e.decks[2].sync = true;
        let mut ld = LoopDeck::new(44100.0);
        for l in ld.lanes.iter_mut() {
            l.rec.size = 4;
            l.rec.quantise = false;
            l.rec.follow_tempo = false;
            l.rec.decay = 0.0;
            l.rec.dry_wet = 0.5;
        }
        ld.lanes[0].rec.source = looprec::Source::Ext;
        e.loopdecks[2] = Some(Box::new(ld));
        EXT_REF.with(|r| *r.borrow_mut() = Some(rxr));
        (e, tx, txr)
    }

    thread_local! {
        static EXT_REF: std::cell::RefCell<Option<rtrb::Consumer<f32>>> = const { std::cell::RefCell::new(None) };
    }

    /// The old rule, one pair per frame: the left sample (0.0 when missing), then the right (the left when missing).
    fn old_pairs(frames: usize) -> Vec<[f32; 2]> {
        EXT_REF.with(|r| {
            let mut b = r.borrow_mut();
            let q = b.as_mut().unwrap();
            (0..frames)
                .map(|_| {
                    let l = q.pop().unwrap_or(0.0);
                    [l, q.pop().unwrap_or(l)]
                })
                .collect()
        })
    }

    /// HV-156 (iv), V1+ REQ's test: the block's copy of the External Input is, sample for sample, what the Loop Recorder's per-frame pops gave
    /// (the same samples, order and zeros, a missing right sample included), the capacity of the scratch never changes (nothing allocates on the
    /// audio thread), the global Loop Recorder and a Loop Deck loop both record it, and no sample is lost or doubled in the loops.
    #[test]
    fn the_ext_input_copy_is_the_old_per_frame_reading_and_both_recorders_take_it_sample_for_sample() {
        let (mut e, mut tx, mut txr) = ext_rig();
        e.looprec.source = looprec::Source::Ext;
        let cap0 = e.ext_blk.capacity();
        assert!(cap0 >= MAX_BLOCK);
        let mut buf = vec![0.0f32; 2 * 2048];
        let step = 1e-3f32;
        let mut k = 0u64;
        let mut blocks = 0;
        let ready = |e: &Engine| e.looprec.state == looprec::State::Ready && e.loopdecks[2].as_ref().unwrap().lanes[0].rec.state == looprec::State::Ready;
        while blocks < 16 || !ready(&e) {
            // the first blocks are irregular (nothing records yet: underruns, and some with an odd number of samples, a missing right
            // sample); then both recorders (the global Loop Recorder and loop 1 of the Loop Deck) are armed and the ramp comes whole
            if blocks == 14 {
                e.loop_record(120.0, 44100.0);
                e.lane_record(2, 0, 120.0, 44100.0);
            }
            let n = match blocks {
                3 | 9 => 2048 * 2 - 300,
                5 | 11 => 2048 * 2 - 301,
                _ => 2048 * 2,
            };
            for i in 0..n {
                let v = (k + (i / 2) as u64) as f32 * step;
                let _ = tx.push(v);
                let _ = txr.push(v);
            }
            k += 2048;
            e.render(&mut buf, 2);
            let want = old_pairs(2048);
            assert_eq!(e.ext_blk.len(), 2048);
            assert_eq!(e.ext_blk, want, "block {blocks}: the copy is the per-frame reading");
            assert_eq!(e.ext_blk.capacity(), cap0, "the scratch did not grow: nothing allocated");
            blocks += 1;
            assert!(blocks < 400, "the loops never got ready");
        }
        // both loops hold a stretch of the ramp: every step between neighbouring samples is the ramp's (none lost, none doubled)
        let check = |name: &str, rec: &looprec::LoopRec| {
            let mut out = vec![[0.0f32; 2]; rec.len];
            rec.copy_loop(&mut out);
            assert!(out.len() > 4000, "{name}: a loop of {} frames", out.len());
            let mut ok = 0;
            for w in out.windows(2) {
                if (w[1][0] - w[0][0] - step).abs() < 2e-4 {
                    ok += 1;
                }
            }
            assert!(ok * 100 >= (out.len() - 1) * 98, "{name}: {ok} of {} steps are the ramp's", out.len() - 1);
        };
        check("the Loop Recorder", &e.looprec);
        check("the Loop Deck loop", &e.loopdecks[2].as_ref().unwrap().lanes[0].rec);
        // the Ext loop's input peak (what the soak's state line shows): the ramp rises well above 1.0, a loop that does not record Ext has none
        let ld = e.loopdecks[2].as_ref().unwrap();
        assert!(ld.lanes[0].ctx.in_peak > 1.0, "input peak {}", ld.lanes[0].ctx.in_peak);
        assert_eq!(ld.lanes[1].ctx.in_peak, 0.0);
    }

    /// HV-156 (iv): with Internal mixing nothing takes the External Input: the ring is thrown away, the scratch stays empty, a loop set to Ext
    /// hears silence.
    #[test]
    fn in_internal_mixing_an_ext_loop_hears_silence_and_the_input_is_thrown_away() {
        let (mut e, mut tx, _txr) = ext_rig();
        e.mixing = MixingMode::Internal;
        let mut buf = vec![0.0f32; 2 * 2048];
        for _ in 0..20 {
            for i in 0..2048 * 2 {
                let _ = tx.push(0.5 + i as f32 * 1e-6);
            }
            e.render(&mut buf, 2);
            assert!(e.ext_blk.is_empty(), "nobody takes the input");
            assert_eq!(e.ext_ring.as_ref().unwrap().slots(), 0, "the ring is emptied each block");
        }
        assert_eq!(e.loopdecks[2].as_ref().unwrap().lanes[0].ctx.in_peak, 0.0, "nothing was given to the loop");
    }

    /// The press lands `off_ms` after the master's beat (negative: before it).
    fn place_master(e: &mut Engine, clock: bool, off_ms: f64) {
        let beats = off_ms / 1000.0 * 120.0 / 60.0;
        if clock {
            e.fx_clock = 100.0 + beats;
        } else {
            e.decks[0].pos = e.decks[0].grid.pos_of_beat(100.0 + beats);
        }
    }

    /// (first sample's position against the cue in ms, playing, loudest sample of the first block)
    fn stab(clock: bool, sync: bool, beat_sync: bool, quant: bool, off_ms: f64, hot: bool) -> (f64, bool, f32) {
        let mut e = rig(clock, sync, beat_sync, quant);
        if hot {
            let c = e.decks[1].cue;
            let mut cp = crate::grid::CuePoint::new(crate::grid::CueType::Cue, c, 0.0);
            cp.hotcue = Some(0);
            e.decks[1].cues.push(cp);
        }
        place_master(&mut e, clock, off_ms);
        if hot { e.decks[1].hotcue_down(0) } else { e.decks[1].cue_down() }
        e.control_block();
        let cue = e.decks[1].cue;
        let first = (e.decks[1].pos - cue) / e.decks[1].sr() * 1000.0;
        let playing = e.decks[1].playing;
        let mut e = rig(clock, sync, beat_sync, quant);
        place_master(&mut e, clock, off_ms);
        e.decks[1].cue_down();
        let mut buf = vec![0.0f32; 2 * 512];
        e.render(&mut buf, 2);
        let peak = buf.iter().fold(0.0f32, |m, x| m.max(x.abs()));
        (first, playing, peak)
    }

    #[test]
    fn cue_stab_start_position_sweep() {
        let mut out = String::new();
        let offs = [0.0, 20.0, -20.0, 60.0, -60.0, 120.0, -120.0, 250.0, -250.0];
        for (label, clock, sync, bsync, quant) in [
            ("BeatSync, master = other deck, quant on", false, true, true, true),
            ("BeatSync, master = Master Clock, quant on", true, true, true, true),
            ("BeatSync, master = other deck, quant off", false, true, true, false),
            ("TempoSync, master = other deck", false, true, false, true),
            ("Sync off", false, false, true, true),
        ] {
            writeln!(out, "## {label}").unwrap();
            for off in offs {
                let (first, playing, peak) = stab(clock, sync, bsync, quant, off, false);
                writeln!(out, "press {off:+6.0} ms from master beat: starts {first:+8.2} ms from cue, playing={playing}, first-block peak {peak:.3}").unwrap();
            }
        }
        writeln!(out, "## hot-cue stab (BeatSync, other deck master)").unwrap();
        for off in offs {
            let (first, playing, peak) = stab(false, true, true, true, off, true);
            writeln!(out, "press {off:+6.0} ms: starts {first:+8.2} ms from cue, playing={playing}, peak {peak:.3}").unwrap();
        }
        // press and release before any block runs: no sound at all
        let mut e = rig(false, true, true, true);
        e.decks[1].cue_down();
        e.decks[1].cue_up();
        let mut buf = vec![0.0f32; 2 * 512];
        e.render(&mut buf, 2);
        let peak = buf.iter().fold(0.0f32, |m, x| m.max(x.abs()));
        writeln!(out, "## press+release in one drain: peak {peak:.4}, playing {}, pos == cue: {}", e.decks[1].playing, e.decks[1].pos == e.decks[1].cue).unwrap();
        // a second press while the first is still held (a late release): the cue moves to wherever the preview is
        let mut e = rig(false, true, true, true);
        let cue0 = e.decks[1].cue;
        e.decks[1].cue_down();
        for _ in 0..4 {
            e.render(&mut buf, 2);
        }
        e.decks[1].cue_down();
        writeln!(out, "## second press while held: cue moved {:+.1} ms, playing {}", (e.decks[1].cue - cue0) / e.decks[1].sr() * 1000.0, e.decks[1].playing).unwrap();
        // QUANT: a pending hotcue/CUP jump on a playing deck, then CUE
        let mut e = rig(false, false, true, true);
        e.decks[1].playing = true;
        e.decks[1].pos = e.decks[1].grid.pos_of_beat(20.4);
        e.decks[1].cup_down();
        let waiting = e.decks[1].qjump.is_some();
        e.decks[1].cue_down();
        writeln!(out, "## QUANT pending CUP jump: waiting={waiting}; after CUE: qjump={}, playing={}", e.decks[1].qjump.is_some(), e.decks[1].playing).unwrap();
        let _ = std::fs::write(r"C:\HvCapture\cue-sweep.txt", &out);
        println!("{out}");
    }

    // ---- HV-168: the two stab modes -------------------------------------------------------------------------

    fn blocks(e: &mut Engine, n: usize) {
        let mut buf = vec![0.0f32; 2 * 512];
        for _ in 0..n {
            e.render(&mut buf, 2);
        }
    }

    /// The master's beat minus the stab deck's beat, in beats (-0.5..0.5).
    fn gap(e: &Engine) -> f64 {
        wrap_half(e.master_phase() - e.decks[1].phase())
    }

    fn gap_beats(e: &Engine) -> f64 {
        gap(e)
    }

    /// The speed ratio that matches deck 1's tempo to the master's.
    fn need(e: &Engine) -> f64 {
        e.master_bpm() / e.decks[1].track_bpm().unwrap()
    }

    /// 120 BPM master: a beat is 500 ms; the offsets below are in beats.
    const OFFSETS: [f64; 11] = [-0.5, -0.4, -0.3, -0.2, -0.1, 0.0, 0.1, 0.2, 0.3, 0.4, 0.5];

    fn stab_rig(glide: bool, off_beats: f64) -> Engine {
        let mut e = rig(false, true, true, true);
        e.cue_stab_glide = glide;
        // one block so that SYNC counts as pressed long ago (sync_prev) and the master is the master
        e.control_block();
        place_master(&mut e, false, off_beats * 500.0);
        e
    }

    #[test]
    fn the_default_is_performative() {
        assert!(!Engine::new(44100.0).cue_stab_glide);
        assert!(!crate::app::Prefs::default().cue_stab_glide);
    }

    #[test]
    fn performative_a_stab_plays_from_the_cue_whatever_the_offset_and_play_snaps_onto_the_grid() {
        for off in OFFSETS {
            let mut e = stab_rig(false, off);
            let cue = e.decks[1].cue;
            e.decks[1].cue_down();
            e.control_block();
            assert!(e.decks[1].playing && (e.decks[1].pos - cue).abs() < 1e-9, "offset {off}: starts {} from the cue", e.decks[1].pos - cue);
            // held: nothing is corrected, the offset stays
            let g0 = gap(&e);
            blocks(&mut e, 12);
            assert!(wrap_half(gap(&e) - g0).abs() < 0.003, "offset {off}: held, the gap moved {} -> {}", g0, gap(&e));
            // PLAY pressed during the stab: onto the grid, once, and it stays there
            e.decks[1].toggle_play();
            e.control_block();
            assert!(gap(&e).abs() < 1e-4, "offset {off}: after PLAY the gap is {}", gap(&e));
            blocks(&mut e, 60);
            assert!(gap(&e).abs() < 0.003, "offset {off}: stays {}", gap(&e));
            assert!(!e.decks[1].stab_unaligned);
        }
        // released without PLAY: back at the cue, stopped, no leftover
        let mut e = stab_rig(false, -0.3);
        let cue = e.decks[1].cue;
        e.decks[1].cue_down();
        e.control_block();
        blocks(&mut e, 6);
        e.decks[1].cue_up();
        e.control_block();
        assert!(!e.decks[1].playing && e.decks[1].pos == cue && !e.decks[1].stab_unaligned);
    }

    /// HV-144(b), ruling (c): SYNC armed on a playing deck whose song was analysing; its tempo lands. A playing deck at `speed`
    /// (fader), `off` beats behind/ahead of the master; returns the engine just before the landing.
    fn landing_rig(sync: bool, tempo: f32, off_beats: f64) -> Engine {
        let mut e = rig(false, sync, true, true);
        e.decks[1].analysing = true;
        e.decks[1].tempo = tempo;
        e.decks[1].playing = true;
        e.control_block();
        place_master(&mut e, false, off_beats * 500.0);
        // an analysing deck does not follow: nothing moved it
        assert!(e.decks[1].trim == 0.0 && !e.decks[1].landing);
        e
    }

    #[test]
    fn sync_landing_joins_by_a_glide_with_no_jump_and_never_more_than_6_percent() {
        for (tempo, off) in [(0.0f32, 0.3f64), (0.5, -0.4), (-0.5, 0.45), (0.5, 0.1), (0.25, -0.2)] {
            let mut e = landing_rig(true, tempo, off);
            let sr_ratio = e.decks[1].sr() / 44100.0;
            let s0 = e.decks[1].speed();
            e.decks[1].analysing = false; // the tempo lands
            let n = need(&e);
            let mut buf = vec![0.0f32; 2 * 512];
            let (mut worst, mut worst_step, mut first) = (0.0f64, 0.0f64, None);
            for _ in 0..3000 {
                let before = e.decks[1].pos;
                e.render(&mut buf, 2);
                let step = (e.decks[1].pos - before) / (512.0 * sr_ratio);
                first.get_or_insert(step);
                worst = worst.max((step / n - 1.0).abs());
                worst_step = worst_step.max((step - s0).abs());
            }
            // (1) no phase jump: every block advanced like a rate, the first one at the speed before the landing (+/- 6 %)
            let f = first.unwrap();
            assert!((f / s0 - 1.0).abs() <= GLIDE_MAX + (n / s0 - 1.0).abs() + 0.002, "tempo {tempo} off {off}: the first block ran at {f} (was {s0}, match {n})");
            // (2) the rate is never further off the tempo match than what is left of the tempo ramp plus the 6 % phase pull
            let gap0 = (s0 / n - 1.0).abs();
            assert!(worst <= gap0 + GLIDE_MAX + 0.002, "tempo {tempo} off {off}: the rate moved {worst} from the match (gap {gap0})");
            // (3) converged within the Glide figures: in phase to the millisecond, at the tempo match, flags cleared
            assert!(gap(&e).abs() * 500.0 < 5.0, "tempo {tempo} off {off}: in phase to {} ms", gap(&e) * 500.0);
            assert!((e.decks[1].speed() / n - 1.0).abs() < 1e-3, "tempo {tempo} off {off}: speed {} vs match {n}", e.decks[1].speed());
            assert!(!e.decks[1].landing && !e.decks[1].stab_unaligned && !e.decks[1].glide_on);
        }
    }

    /// HV-185, V1+ REQ's ruling (b): a gap over 6 % never steps the tempo: it ramps, at the rate of a full 6 % Glide.
    #[test]
    fn sync_landing_ramps_a_10_and_a_15_percent_gap_without_ever_stepping() {
        for (want, name) in [(0.10f64, "+10 %"), (0.15, "+15 %"), (-0.10, "-10 %"), (-0.15, "-15 %")] {
            // the tempo range of 50 % so that the fader itself can stand 10 or 15 % off the tempo match (the two songs have
            // their own tempi, so the match is not 1.0: the fader is set from it); the phase is on the beat, so only the tempo
            // is in question
            let mut e = rig(false, true, true, true);
            e.decks[1].range = 50.0;
            e.decks[1].analysing = true;
            let n0 = need(&e);
            e.decks[1].tempo = (((n0 * (1.0 + want)) - 1.0) * 100.0 / 50.0) as f32;
            e.decks[1].playing = true;
            e.control_block();
            let g = e.decks[1].grid.clone();
            e.decks[0].pos = e.decks[0].grid.pos_of_beat(100.0);
            e.decks[1].pos = g.pos_of_beat(100.0);
            let s0 = e.decks[1].speed();
            e.decks[1].analysing = false; // the tempo lands
            let n = need(&e);
            let gap = s0 / n - 1.0;
            assert!((gap - want).abs() < 0.002, "{name}: the rig stands {gap} off");
            let sr_ratio = e.decks[1].sr() / 44100.0;
            let step_cap = GLIDE_MAX / PHASE_LOCK_SECS * (512.0 / 44100.0) * 1.001;
            let mut buf = vec![0.0f32; 2 * 512];
            let (mut prev_c, mut first_rate, mut blocks_to_zero) = (None::<f64>, None, None);
            for k in 0..4000 {
                let before = e.decks[1].pos;
                e.render(&mut buf, 2);
                let rate = (e.decks[1].pos - before) / (512.0 * sr_ratio);
                first_rate.get_or_insert(rate);
                let c = e.decks[1].land_c;
                if let Some(p) = prev_c {
                    // what is left to ramp only ever shrinks, by at most the Glide's rate per block (never a step)
                    assert!(c.abs() <= p.abs() + 1e-12 && (p.abs() - c.abs()) <= step_cap, "{name}: block {k}: ramp {p} -> {c}");
                } else {
                    assert!((c - gap).abs() <= step_cap + 1e-9, "{name}: the first block's ramp is {c}, the gap {gap}");
                }
                if c.abs() < 1e-9 && blocks_to_zero.is_none() {
                    blocks_to_zero = Some(k);
                }
                prev_c = Some(c);
            }
            // the first block runs at the speed from before the landing (to within a block's ramp step and no phase error)
            let f = first_rate.unwrap();
            assert!((f / s0 - 1.0).abs() < 0.004, "{name}: the first block ran at {f}, it was {s0}");
            // a bigger gap takes proportionally longer: at least gap / rate seconds
            let secs = blocks_to_zero.expect("the ramp ends") as f64 * 512.0 / 44100.0;
            assert!(secs >= gap.abs() / (GLIDE_MAX / PHASE_LOCK_SECS) * 0.95, "{name}: ramped in {secs} s");
            // and it converges: on the beat to the millisecond, at the tempo match, flags cleared
            assert!(gap_beats(&e).abs() * 500.0 < 5.0, "{name}: in phase to {} ms", gap_beats(&e) * 500.0);
            assert!((e.decks[1].speed() / n - 1.0).abs() < 1e-3, "{name}: speed {} vs match {n}", e.decks[1].speed());
            assert!(!e.decks[1].landing && !e.decks[1].stab_unaligned && !e.decks[1].glide_on, "{name}: flags");
        }
    }

    /// HV-185, the Yoga check (24 Nov): SYNC armed while a song analysed at a neutral grid; the tempo lands 5 % off the master's, the deck
    /// 0.3 beat out of phase. The ramp (5 %) plus the phase pull (up to 6 %) made the first step 9.46 %. The pull now uses only the headroom
    /// under 6 % that the ramp leaves: the speed is never more than 6 % off the tempo match, in any block, and the phase still comes in.
    #[test]
    fn sync_landing_first_step_and_every_step_stay_within_6_percent_with_the_phase_off_by_0_3_beat() {
        let _stall = crate::workpool::STALL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        for (want, off) in [(0.05f64, 0.306f64), (0.05, -0.306), (-0.05, 0.306), (0.03, 0.45), (0.0, 0.306)] {
            let mut e = rig(false, true, true, true);
            e.decks[1].range = 50.0;
            e.decks[1].analysing = true;
            let n0 = need(&e);
            e.decks[1].tempo = (((n0 * (1.0 + want)) - 1.0) * 100.0 / 50.0) as f32;
            e.decks[1].playing = true;
            e.control_block();
            let g = e.decks[1].grid.clone();
            e.decks[0].pos = e.decks[0].grid.pos_of_beat(100.0);
            e.decks[1].pos = g.pos_of_beat(100.0 - off); // off > 0: the deck is behind
            e.decks[1].analysing = false; // the tempo lands
            let n = need(&e);
            let sr_ratio = e.decks[1].sr() / 44100.0;
            let mut buf = vec![0.0f32; 2 * 512];
            let (mut worst, mut worst_phase, mut first) = (0.0f64, 0.0f64, None);
            let start_gap = gap_beats(&e).abs();
            for _ in 0..4000 {
                let before = e.decks[1].pos;
                e.render(&mut buf, 2);
                let rate = (e.decks[1].pos - before) / (512.0 * sr_ratio);
                first.get_or_insert(rate / n - 1.0);
                worst = worst.max((rate / n - 1.0).abs());
                worst_phase = worst_phase.max(gap_beats(&e).abs());
                if !e.decks[1].landing {
                    break; // the landing is over; what follows is the normal SYNC lock
                }
            }
            assert!(first.unwrap().abs() <= GLIDE_MAX + 0.003, "want {want} off {off}: the first step was {:.2} % from the match", first.unwrap() * 100.0);
            assert!(worst <= GLIDE_MAX + 0.003, "want {want} off {off}: a block ran {:.2} % from the match", worst * 100.0);
            // the phase error only ever shrinks from where the landing found it (no jump, no overshoot past it)
            assert!(worst_phase <= start_gap + 0.01, "want {want} off {off}: the phase went from {start_gap} to {worst_phase} beats off");
            assert!(gap_beats(&e).abs() * 500.0 < 5.0 && !e.decks[1].landing, "want {want} off {off}: converged");
        }
    }

    #[test]
    fn sync_landing_does_not_start_when_sync_is_off() {
        // SYNC off (unchanged): the landing changes nothing about the deck's own tempo and playhead
        let mut e = landing_rig(false, 0.5, 0.3);
        let (sp, pos) = (e.decks[1].speed(), e.decks[1].pos);
        e.decks[1].analysing = false;
        let mut buf = vec![0.0f32; 2 * 512];
        e.render(&mut buf, 2);
        assert!(!e.decks[1].landing && e.decks[1].trim == 0.0 && (e.decks[1].speed() - sp).abs() < 1e-12);
        assert!(e.decks[1].pos > pos);
    }

    #[test]
    fn sync_landing_on_a_stopped_deck_is_the_normal_sync() {
        let mut e = rig(false, true, true, true);
        e.decks[1].analysing = true;
        e.control_block();
        e.decks[1].analysing = false;
        e.control_block();
        assert!(!e.decks[1].landing);
    }

    #[test]
    fn glide_leaves_a_stab_within_an_eighth_beat_alone() {
        for off in [-0.12, -0.1, -0.05, 0.0, 0.05, 0.1, 0.12] {
            let mut e = stab_rig(true, off);
            let cue = e.decks[1].cue;
            e.decks[1].cue_down();
            e.control_block();
            assert!((e.decks[1].pos - cue).abs() < 1e-9);
            e.decks[1].toggle_play();
            let g0 = gap(&e);
            blocks(&mut e, 300);
            assert!(wrap_half(gap(&e) - g0).abs() < 0.003, "offset {off}: corrected {g0} -> {}", gap(&e));
            let n = need(&e);
            assert!((e.decks[1].speed() / n - 1.0).abs() < 1e-6, "offset {off}: speed off the tempo match");
        }
    }

    #[test]
    fn glide_pulls_a_bigger_stab_into_phase_at_most_6_percent_without_a_jump() {
        for off in [-0.5, -0.4, -0.3, -0.2, 0.2, 0.3, 0.4, 0.5] {
            let mut e = stab_rig(true, off);
            let cue = e.decks[1].cue;
            e.decks[1].cue_down();
            e.control_block();
            assert!((e.decks[1].pos - cue).abs() < 1e-9, "offset {off}: a stab starts at the cue");
            e.decks[1].toggle_play();
            let sr_ratio = e.decks[1].sr() / 44100.0;
            let n = need(&e);
            let mut worst = 0.0f64;
            let mut buf = vec![0.0f32; 2 * 512];
            for _ in 0..1800 {
                let before = e.decks[1].pos;
                e.render(&mut buf, 2);
                let step = (e.decks[1].pos - before) / (512.0 * sr_ratio);
                worst = worst.max((step / n - 1.0).abs());
            }
            assert!(worst <= GLIDE_MAX + 0.002, "offset {off}: the rate moved {worst}");
            assert!(worst > 0.01, "offset {off}: it was pulled ({worst})");
            assert!(gap(&e).abs() * 500.0 < 5.0, "offset {off}: pulled in to {} ms", gap(&e) * 500.0);
            assert!(!e.decks[1].stab_unaligned && !e.decks[1].glide_on);
            // then the normal lock closes the last milliseconds to under 1 ms, without a jump, and the rate returns to
            // the pure tempo match
            let mut closing = 0.0f64;
            for _ in 0..1200 {
                let before = e.decks[1].pos;
                e.render(&mut buf, 2);
                closing = closing.max((((e.decks[1].pos - before) / (512.0 * sr_ratio)) / n - 1.0).abs());
            }
            assert!(gap(&e).abs() * 500.0 < 1.0, "offset {off}: after the lock {} ms", gap(&e) * 500.0);
            assert!(closing <= 0.011, "offset {off}: the lock closed the rest by {closing}, a smooth trim not a jump");
            assert!((e.decks[1].speed() / n - 1.0).abs() < 0.001, "offset {off}: no trim left over ({})", e.decks[1].speed() / n - 1.0);
        }
    }

    #[test]
    fn a_follower_of_a_sub_beat_master_loop_holds_a_steady_tempo_with_no_phase_jumps() {
        for loop_beats in [0.5, 0.25] {
            let mut e = rig(false, true, true, true);
            e.control_block();
            let m = &mut e.decks[0];
            let (la, lb) = (m.grid.pos_of_beat(100.0), m.grid.pos_of_beat(100.0 + loop_beats));
            m.loop_in = la;
            m.loop_out = lb;
            m.loop_on = true;
            m.pos = la;
            // the follower plays, out of phase
            e.decks[1].pos = e.decks[1].grid.pos_of_beat(20.3);
            e.decks[1].playing = true;
            blocks(&mut e, 2);
            let sr_ratio = e.decks[1].sr() / 44100.0;
            let n = need(&e);
            let mut buf = vec![0.0f32; 2 * 512];
            for k in 0..800 {
                let before = e.decks[1].pos;
                e.render(&mut buf, 2);
                let step = (e.decks[1].pos - before) / (512.0 * sr_ratio);
                assert!((step / n - 1.0).abs() < 1e-6, "loop {loop_beats}: block {k}: a phase move of {}", step / n - 1.0);
            }
        }
    }

    #[test]
    fn a_stab_released_before_it_converges_leaves_nothing_behind() {
        for glide in [false, true] {
            let mut e = stab_rig(glide, 0.4);
            let cue = e.decks[1].cue;
            for _ in 0..3 {
                e.decks[1].cue_down();
                e.control_block();
                assert!((e.decks[1].pos - cue).abs() < 1e-9, "each stab starts at the cue");
                blocks(&mut e, 5);
                e.decks[1].cue_up();
                e.control_block();
                assert!(!e.decks[1].playing && e.decks[1].pos == cue);
                assert!(!e.decks[1].stab_unaligned && !e.decks[1].glide_on);
                let n = need(&e);
                assert!((e.decks[1].speed() / n - 1.0).abs() < 1e-9, "no pull left over in the rate");
            }
        }
    }

    #[test]
    fn both_modes_work_over_loops() {
        let bl = |e: &Engine| e.decks[1].beat_len();
        for glide in [false, true] {
            // L1/L2: a loop on the stab deck with the cue inside it: lined up inside the loop
            for off in [-0.4, -0.2, 0.2, 0.4] {
                let mut e = stab_rig(glide, off);
                let b = bl(&e);
                let (a, z) = (e.decks[1].cue, e.decks[1].cue + 2.0 * b);
                e.decks[1].loop_in = a;
                e.decks[1].loop_out = z;
                e.decks[1].loop_on = true;
                e.decks[1].cue_down();
                e.control_block();
                e.decks[1].toggle_play();
                let mut buf = vec![0.0f32; 2 * 512];
                for k in 0..1800 {
                    e.render(&mut buf, 2);
                    let p = e.decks[1].pos;
                    assert!(p >= a - 2.0 && p < z + 2.0 * 512.0, "glide {glide} offset {off}: left the loop at block {k}: {}", (p - a) / b);
                }
                assert!(gap(&e).abs() * 500.0 < 5.0, "glide {glide} offset {off}: in phase over the loop: {} ms", gap(&e) * 500.0);
            }
            // L3: the master loops half a beat: the stab deck is not re-phased (the tempo match only)
            let mut e = stab_rig(glide, 0.3);
            let m = &mut e.decks[0];
            let (la, lb) = (m.grid.pos_of_beat(100.0), m.grid.pos_of_beat(100.5));
            m.loop_in = la;
            m.loop_out = lb;
            m.loop_on = true;
            m.pos = m.grid.pos_of_beat(100.1);
            e.decks[1].cue_down();
            e.control_block();
            let p0 = e.decks[1].pos;
            e.decks[1].toggle_play();
            e.control_block();
            assert!((e.decks[1].pos - p0).abs() < 1e-9, "glide {glide}: a master looping half a beat does not move the stab deck");
            let n = need(&e);
            for _ in 0..200 {
                blocks(&mut e, 1);
                assert!((e.decks[1].speed() / n - 1.0).abs() < 1e-6, "glide {glide}: no pull against a master looping half a beat");
            }
            // the stab deck itself looping half a beat: the same
            let mut e = stab_rig(glide, 0.3);
            let (a, z) = (e.decks[1].cue, e.decks[1].cue + 0.5 * bl(&e));
            e.decks[1].loop_in = a;
            e.decks[1].loop_out = z;
            e.decks[1].loop_on = true;
            e.decks[1].cue_down();
            e.control_block();
            let p0 = e.decks[1].pos;
            e.decks[1].toggle_play();
            e.control_block();
            assert!((e.decks[1].pos - p0).abs() < 1e-9, "glide {glide}: a deck looping half a beat is not re-phased");
        }
    }
}

/// HV-156 (sync): a Loop Deck's loops follow the deck's SYNC and the sync mode like any deck: Beat Sync (the default) keeps them in phase with the
/// Master Clock, Tempo Sync follows its tempo with the loop's own phase, SYNC off runs them on their own tempo and phase.
#[cfg(test)]
mod lane_sync_tests {
    use super::*;
    use crate::loopdeck::LoopDeck;
    const SRL: f32 = 48000.0;
    const N: usize = 96000; // 4 beats at 120 BPM, a ramp 0..1: where it is can be read from its position

    fn rig(sync: bool, beat_sync: bool, loops: usize) -> (Engine, Vec<f32>) {
        let mut e = Engine::new(SRL);
        e.auto_master = false;
        e.set_clock_bpm(120.0);
        e.beat_sync = beat_sync;
        e.decks[2].loopdeck = true;
        e.decks[2].sync = sync;
        let mut ld = LoopDeck::new(SRL);
        for k in 0..loops {
            let ramp: Vec<[f32; 2]> = (0..N).map(|i| [i as f32 / N as f32; 2]).collect();
            let _ = ld.lanes[k].rec.install([ramp, vec![[0.0; 2]; N], vec![[0.0; 2]; N]], N, 4.0);
            ld.lanes[k].rec.lock_deck = -1;
            ld.lanes[k].rec.playing = false;
        }
        e.loopdecks[2] = Some(Box::new(ld));
        (e, vec![0.0f32; 2 * 2048])
    }
    fn run(e: &mut Engine, buf: &mut Vec<f32>, blocks: usize) {
        for _ in 0..blocks {
            e.render(buf, 2);
        }
    }
    fn lane(e: &mut Engine, k: usize) -> &mut crate::loopdeck::Lane {
        &mut e.loopdecks[2].as_mut().unwrap().lanes[k]
    }
    /// Where loop k is, in beats into its 4.
    fn at(e: &mut Engine, k: usize) -> f64 {
        let l = &lane(e, k).rec;
        l.progress() as f64 * l.beats
    }
    fn wrap_diff(a: f64, b: f64, m: f64) -> f64 {
        let d = (a - b).rem_euclid(m);
        d.min(m - d)
    }

    #[test]
    fn beat_sync_keeps_every_loop_on_the_clocks_beat_through_a_tempo_change_whatever_bar_it_started_on() {
        let _stall = crate::workpool::STALL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (mut e, mut buf) = rig(true, true, 2);
        run(&mut e, &mut buf, 3);
        lane(&mut e, 0).rec.trigger(true);
        run(&mut e, &mut buf, 60); // a bar and more later
        lane(&mut e, 1).rec.trigger(true);
        run(&mut e, &mut buf, 10);
        let (a0, a1) = (lane(&mut e, 0).rec.anchor, lane(&mut e, 1).rec.anchor);
        assert!(!lane(&mut e, 0).rec.free_phase && !lane(&mut e, 1).rec.free_phase);
        assert!(a0 % 4.0 == 0.0 && a1 % 4.0 == 0.0, "anchors on the bar grid: {a0} {a1}");
        for bpm in [120.0, 96.0, 140.0] {
            e.set_clock_bpm(bpm);
            run(&mut e, &mut buf, 30);
            let beat = e.fx_clock;
            for (k, a) in [(0, a0), (1, a1)] {
                assert!(wrap_diff(at(&mut e, k), beat - a, 4.0) < 0.2, "loop {k} at {bpm}: {} vs {}", at(&mut e, k), (beat - a).rem_euclid(4.0));
            }
        }
    }

    #[test]
    fn tempo_sync_follows_the_tempo_and_a_start_sets_the_loops_own_phase() {
        let _stall = crate::workpool::STALL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (mut e, mut buf) = rig(true, false, 1);
        run(&mut e, &mut buf, 7); // the clock is part way into a beat
        lane(&mut e, 0).rec.trigger(true);
        let press = lane(&mut e, 0).rec.anchor;
        run(&mut e, &mut buf, 1);
        assert!(lane(&mut e, 0).rec.free_phase);
        assert!(press % 4.0 != 0.0, "the start is off the bar grid: anchor {press}");
        assert!(at(&mut e, 0) < 0.3, "it plays from its top: {}", at(&mut e, 0));
        for bpm in [120.0, 90.0, 150.0] {
            e.set_clock_bpm(bpm);
            run(&mut e, &mut buf, 30);
            let beat = e.fx_clock;
            assert!(wrap_diff(at(&mut e, 0), beat - press, 4.0) < 0.2, "at {bpm}: {} vs {}", at(&mut e, 0), (beat - press).rem_euclid(4.0));
        }
    }

    #[test]
    fn sync_off_runs_the_loop_on_its_own_tempo_and_phase() {
        let _stall = crate::workpool::STALL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (mut e, mut buf) = rig(false, true, 1);
        run(&mut e, &mut buf, 3);
        lane(&mut e, 0).rec.trigger(true);
        run(&mut e, &mut buf, 2);
        e.set_clock_bpm(60.0); // half the loop's tempo: the loop does not follow
        let p0 = at(&mut e, 0);
        run(&mut e, &mut buf, 20);
        let moved = (at(&mut e, 0) - p0).rem_euclid(4.0);
        let own = 20.0 * 2048.0 / SRL as f64 * 2.0; // beats at the loop's own 120 BPM
        assert!((moved - own).abs() < 0.1, "moved {moved} beats, its own tempo gives {own}");
        assert!(lane(&mut e, 0).ctx.free);
    }

    #[test]
    fn switching_the_mode_while_playing_does_not_move_the_loop() {
        let _stall = crate::workpool::STALL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (mut e, mut buf) = rig(true, false, 1);
        run(&mut e, &mut buf, 5);
        lane(&mut e, 0).rec.trigger(true);
        run(&mut e, &mut buf, 20);
        let step = 2048.0 / SRL as f64 * 2.0; // one block, in beats
        for (sync, what) in [(false, "to SYNC off"), (true, "back to Tempo Sync")] {
            let before = at(&mut e, 0);
            e.decks[2].sync = sync;
            run(&mut e, &mut buf, 1);
            let moved = (at(&mut e, 0) - before).rem_euclid(4.0);
            assert!((moved - step).abs() < 0.1, "{what}: moved {moved}, a block is {step}");
        }
        // and the loop is still where the clock puts it after the switches
        let (beat, a) = (e.fx_clock, lane(&mut e, 0).rec.anchor);
        run(&mut e, &mut buf, 5);
        assert!(wrap_diff(at(&mut e, 0), e.fx_clock - a, 4.0) < 0.2, "{beat}");
    }

    #[test]
    fn the_default_sync_on_beat_sync_never_leaves_the_clock() {
        let _stall = crate::workpool::STALL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (mut e, mut buf) = rig(true, true, 1);
        run(&mut e, &mut buf, 5);
        lane(&mut e, 0).rec.trigger(true);
        let before = lane(&mut e, 0).rec.anchor;
        run(&mut e, &mut buf, 40);
        let l = lane(&mut e, 0);
        assert!(!l.ctx.free && !l.rec.free_phase && l.ctx.mode == 0 && l.rec.anchor == before, "nothing of the sync modes touched it");
    }
}

/// HV-156 (sync): the default (SYNC on, Beat Sync) renders a Loop Deck exactly as int.21 did: a fixed scenario (an 8-beat loop started at bar 2, a 4-beat loop
/// started on the beat, two tempo changes, a next-bar swap) through the loop-deck path, 400 blocks, hashed. The value was recorded on the int.21 tip (97ed6fed).
#[cfg(test)]
mod lane_golden_tests {
    use super::*;
    use crate::loopdeck::LoopDeck;
    const SRL: f32 = 48000.0;

    fn bufs(n: usize, f: f32) -> [Vec<[f32; 2]>; 3] {
        let t: Vec<[f32; 2]> = (0..n)
            .map(|i| {
                let v = (i as f32 * f).sin() * 0.5;
                [v, v * 0.5]
            })
            .collect();
        [t, vec![[0.0; 2]; n], vec![[0.0; 2]; n]]
    }

    fn scenario_hash() -> u64 {
        let mut e = Engine::new(SRL);
        e.auto_master = false;
        // LEGACY PIN, NOT A DEFAULT: this golden hash was recorded when the Maximizer's ceiling was fixed at -0.3 dB. A fresh Engine now starts at
        // mixer::DEFAULT_CEILING_DB (-1.0 dB, HV-261), so the scenario sets the old value to show the loop-deck path itself did not change.
        e.max_ceiling_db = mixer::LEGACY_CEILING_DB;
        e.set_clock_bpm(120.0);
        e.decks[2].loopdeck = true;
        e.decks[2].sync = true;
        let mut ld = LoopDeck::new(SRL);
        let n = 192000;
        let _ = ld.lanes[0].rec.install(bufs(n, 0.013), n, 8.0);
        let _ = ld.lanes[1].rec.install(bufs(n / 2, 0.029), n / 2, 4.0);
        for k in 0..2 {
            ld.lanes[k].rec.lock_deck = -1;
            ld.lanes[k].rec.playing = false;
        }
        e.loopdecks[2] = Some(Box::new(ld));
        let mut buf = vec![0.0f32; 2 * 2048];
        let mut h: u64 = 0xcbf29ce484222325;
        for blk in 0..400 {
            match blk {
                3 => e.loopdecks[2].as_mut().unwrap().lanes[0].rec.trigger(true),
                50 => e.loopdecks[2].as_mut().unwrap().lanes[1].rec.trigger(false),
                90 => e.set_clock_bpm(104.0),
                150 => {
                    let _ = e.loopdecks[2].as_mut().unwrap().lanes[0].rec.queue_swap(Box::new(crate::looprec::LoopLoad { bufs: bufs(n, 0.021), len: n, beats: 8.0, trim: (0, 0) }));
                }
                220 => e.set_clock_bpm(131.0),
                _ => {}
            }
            e.render(&mut buf, 2);
            for x in buf.iter() {
                h = (h ^ x.to_bits() as u64).wrapping_mul(0x100000001b3);
            }
        }
        h
    }

    #[test]
    fn beat_sync_renders_a_loop_deck_exactly_as_int21_did() {
        let _stall = crate::workpool::STALL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (a, b) = (scenario_hash(), scenario_hash());
        assert_eq!(a, b, "the scenario is deterministic");
        eprintln!("GOLDEN {a:#018x}");
        assert_eq!(a, GOLDEN, "the output of the loop-deck path changed");
    }
    // Updated after Phase 1 Clean-Room DSP cutover (`ALL_CLEAN`, `DryWetLaw::Linear`, `clean_dsp::Limiter`).
    const GOLDEN: u64 = 18004185035677567763;
}

#[cfg(test)]
mod hv214_step6_glide_tests {
    use super::*;
    use crate::screen_rate::{FrameClock, product_dt};
    use std::time::{Duration, Instant};

    /// The gain knob's whole travel takes about 7 s at 60, 40 and 10 frames a second.
    #[test]
    fn hv214s6_the_gain_glide_takes_the_same_real_time_at_any_frame_rate() {
        for fps in [60u32, 40, 10] {
            let mut e = Engine::new(44100.0);
            e.decks[0].gain = 0.0;
            e.decks[0].gain_target = Some(1.0);
            let (t0, mut clock) = (Instant::now(), FrameClock::default());
            let mut frames = 0u32;
            while e.decks[0].gain_target.is_some() && frames < 200 * fps {
                let dt = product_dt(clock.tick(t0 + Duration::from_micros(frames as u64 * 1_000_000 / fps as u64)));
                e.decks[0].step_gain_ramp(dt);
                frames += 1;
            }
            let secs = frames as f64 / fps as f64;
            assert!((6.3..=7.1).contains(&secs), "at {fps} fps the glide took {secs} s");
        }
    }
}

#[cfg(test)]
mod cmd_ring_dispatch_tests {
    use super::*;
    use combine_api::{CommandEnvelope, CommandSource, ControllerCommand, DeckId, TimestampNs};

    #[test]
    fn cmd_ring_dispatches_to_engine() {
        let mut e = Engine::new(44100.0);
        let (mut tx, mut rx) = combine_engine::cmd_ring::channel(16);
        tx.try_send(CommandEnvelope::new(
            1,
            TimestampNs(100),
            CommandSource::Controller,
            ControllerCommand::ChannelFader(DeckId::A, 0.75),
        ))
        .unwrap();
        tx.try_send(CommandEnvelope::new(
            2,
            TimestampNs(200),
            CommandSource::Controller,
            ControllerCommand::PlayToggle(DeckId::B),
        ))
        .unwrap();

        e.drain_cmd_ring(&mut rx);
        assert!((e.decks[0].volume - 0.75).abs() < 1e-6);
        assert!(e.decks[1].playing);

        tx.try_send(CommandEnvelope::new(
            3,
            TimestampNs(300),
            CommandSource::Controller,
            ControllerCommand::StemMute(DeckId::A, 0, true),
        ))
        .unwrap();
        e.drain_cmd_ring(&mut rx);
        assert!(e.decks[0].stem[0].mute);
        assert_eq!(e.decks[0].stem[0].gain(), 0.0);
    }

    #[test]
    fn dvs_control_vinyl_tracking_feeds_platter_velocity_and_telemetry() {
        use combine_engine::dvs::{DvsCarrier, DvsDirection, DvsRpmMode, DvsTimecodeGenerator};

        let sr = 48_000.0f32;
        let frames = (sr * 10.0) as usize;
        let t = Arc::new(Track {
            title: "dvs".into(),
            artist: String::new(),
            sr: sr as u32,
            data: vec![0.4f32; frames * 2],
            frames,
            bpm: 120.0,
            grid_offset: 0.0,
            auto_bpm: 120.0,
            auto_grid: 0.0,
            stream: None,
            wave: Vec::new(),
            key: None,
        });

        for (carrier, rpm_mode, expected_rpm) in [
            (DvsCarrier::Tone1000Hz, DvsRpmMode::Rpm33, 100.0 / 3.0),
            (DvsCarrier::Tone1200Hz, DvsRpmMode::Rpm33, 100.0 / 3.0),
            (DvsCarrier::Tone2000Hz, DvsRpmMode::Rpm45, 45.0),
        ] {
            let mut e = Engine::new(sr);
            e.decks[0].load(t.clone(), None);
            e.decks[0].pos = sr as f64 * 2.0;
            e.decks[0].dvs_enabled = true;
            e.decks[0].dvs_carrier = carrier;
            e.decks[0].dvs_rpm_mode = rpm_mode;

            let (mut tx, rx) = rtrb::RingBuffer::new(32768);
            e.dvs_rings[0] = Some(rx);

            let mut tc_gen = DvsTimecodeGenerator::new(sr, carrier);
            let blk = 512;
            let mut l = vec![0.0f32; blk];
            let mut r = vec![0.0f32; blk];
            let mut out = vec![0.0f32; blk * 2];

            // Forward at 1.0x speed for ~85 ms (8 blocks of 512 frames).
            let start_pos = e.decks[0].pos;
            for _ in 0..8 {
                tc_gen.generate(1.0, &mut l, &mut r);
                for i in 0..blk {
                    let _ = tx.push(l[i]);
                    let _ = tx.push(r[i]);
                }
                e.render_block(&mut out, 2);
            }
            let st = e.decks[0].dvs_state;
            assert!(st.signal_present, "carrier {carrier:?} should lock");
            assert!(st.signal_quality > 0.7, "quality {} for {carrier:?}", st.signal_quality);
            assert_eq!(st.direction, DvsDirection::Forward);
            assert!((st.rpm - expected_rpm).abs() < 1.5, "rpm {} vs {expected_rpm}", st.rpm);
            assert!(e.decks[0].pos > start_pos + blk as f64 * 2.0, "platter should advance forward");
            assert!(e.v2_shared.dvs[0].load().output.signal_present);

            // Reverse at -0.8x speed moves track playhead backwards.
            let fwd_pos = e.decks[0].pos;
            for _ in 0..10 {
                tc_gen.generate(-0.8, &mut l, &mut r);
                for i in 0..blk {
                    let _ = tx.push(l[i]);
                    let _ = tx.push(r[i]);
                }
                e.render_block(&mut out, 2);
            }
            let st_rev = e.decks[0].dvs_state;
            assert_eq!(st_rev.direction, DvsDirection::Reverse);
            assert!(e.decks[0].pos < fwd_pos, "reverse vinyl should scratch backwards: {} < {fwd_pos}", e.decks[0].pos);

            // Explicit needle-drop reset clears relative vinyl position.
            e.decks[0].dvs_needle_drop_reset();
            assert_eq!(e.decks[0].dvs_state.relative_position_sec, 0.0);
        }
    }

    #[test]
    fn dsp_convergence_delegates_to_combine_engine_clean_dsp_and_true_peak() {
        use crate::clean_dsp;

        for x in [0.0f32, 0.25, 0.5, 0.75, 1.0] {
            let knee = clean_dsp::DryWetLaw::Knee { knee: 0.5, dry_pow: 2.0, wet_pow: 2.0 }.gains(x as f64);
            assert_eq!(crate::fx::fx_dry_wet(x), (knee.0 as f32, knee.1 as f32));
            let pow = clean_dsp::DryWetLaw::Power { dry_pow: 2.0, wet_pow: 2.0 }.gains(x as f64);
            assert_eq!(crate::fx::fx_dry_wet_mix(x), (pow.0 as f32, pow.1 as f32));
        }

        let mut svf = crate::fx::Svf::default();
        let mut ref_svf = clean_dsp::Svf::default();
        ref_svf.set(48_000.0, 1200.0, 0.9);
        for i in 0..64 {
            let sample = ((i as f32) * 0.23).sin();
            let got = svf.tick(sample, 1200.0, 0.9, 48_000.0);
            let want = ref_svf.tick(sample as f64);
            assert!((got.0 - want.0 as f32).abs() < 1e-6);
            assert!((got.1 - want.1 as f32).abs() < 1e-6);
            assert!((got.2 - want.2 as f32).abs() < 1e-6);
        }

        let mut e = Engine::new(48_000.0);
        assert_eq!(e.dsp_picks, crate::dsp_pick::DEFAULT_PICKS);
        let data: Vec<f32> = (0..48_000 * 2)
            .map(|i| 0.5 * ((i / 2) as f32 * 0.1).sin())
            .collect();
        let t = Arc::new(Track {
            title: "tp".into(),
            artist: String::new(),
            sr: 48_000,
            data,
            frames: 48_000,
            bpm: 120.0,
            grid_offset: 0.0,
            auto_bpm: 120.0,
            auto_grid: 0.0,
            stream: None,
            wave: Vec::new(),
            key: None,
        });
        e.decks[0].load(t, None);
        e.decks[0].playing = true;
        e.decks[0].gain = 0.5;
        let mut out = vec![0.0f32; 512 * 2];
        e.render_block(&mut out, 2);
        let tp = e.master_true_peak_reading();
        assert!(tp.hold_peak_dbtp > -20.0 && e.master_true_peak_dbtp == tp.hold_peak_dbtp, "tp={tp:?} db={}", e.master_true_peak_dbtp);
    }
}
