use super::*;

// ---- tests ---------------------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fx::FxMode;
    use crate::track::{Track, WAVE_HOP};
    use std::sync::mpsc;

    const SR: f64 = 44100.0;

    fn synth(secs: f64, bpm: f64) -> Arc<Track> {
        let frames = (secs * SR) as usize;
        Arc::new(Track {
            title: "t".into(),
            artist: "a".into(),
            sr: SR as u32,
            data: vec![0.1; frames * 2],
            frames,
            bpm,
            grid_offset: 0.0,
            auto_bpm: bpm,
            auto_grid: 0.0,
            stream: None, wave: vec![[0.0; 6]; frames / WAVE_HOP + 1],
            key: Some(12),
        })
    }
    fn engine() -> Engine {
        let mut e = Engine::new(SR as f32);
        for d in 0..NDECKS {
            e.decks[d].load(synth(120.0, 120.0), Some(d));
        }
        e.push_switches();
        e
    }
    /// A button message with these bits held and these encoder counters.
    fn buttons(bits: &[u8], enc: [u8; 4]) -> Vec<u8> {
        let mut b: u64 = 0;
        for &x in bits {
            b |= 1 << x;
        }
        let mut m = vec![MSG_BUTTONS];
        m.extend((0..5).map(|i| (b >> (8 * i)) as u8));
        m.push(enc[0] | enc[1] << 4);
        m.push(enc[2] | enc[3] << 4);
        m
    }
    fn knobs(w: [u16; 8]) -> Vec<u8> {
        let mut m = vec![MSG_KNOBS];
        for v in w {
            m.extend(v.to_be_bytes());
        }
        m
    }
    fn feed(p: &mut Parser, msg: &[u8]) -> Vec<Input> {
        let mut out = Vec::new();
        p.message(msg, &mut out);
        out
    }

    /// The bit table against the captured fixture (reference/parity/x1mk1-capture-20261105.json).
    #[test]
    fn button_bits_match_the_capture() {
        let cap: String = include_str!("../../../reference/parity/x1mk1-capture-20261105.json").chars().filter(|c| !c.is_whitespace()).collect();
        let name = |b: Button| -> String {
            let side = |s: Side| if s == LEFT { "LEFT" } else { "RIGHT" };
            match b {
                Button::FxOn(s) => format!("{}FXON", side(s)),
                Button::Fx(s, i) => format!("{}FX{}", side(s), i + 1),
                Button::Assign(s, i) => format!("{}FXASSIGN{}", side(s), i + 1),
                Button::BrowsePush(s) => format!("{}BROWSEpush", side(s)),
                Button::LoopPush(s) => format!("{}LOOPpush", side(s)),
                Button::Shift => "SHIFT".into(),
                Button::Hotcue => "HOTCUE(on)".into(),
                Button::Transport(s, t) => format!(
                    "{}{}",
                    side(s),
                    ["IN", "OUT", "BEAT<", "BEAT>", "CUE/REL", "CUP/ABS", "PLAY", "SYNC"][t.hotcue()]
                ),
            }
        };
        for (bit, b) in BUTTON_BITS {
            let key = format!("\"{}\":{{\"bits\":[{bit}]", name(b));
            assert!(cap.contains(&key), "{key} not in the capture");
        }
        for (w, k) in KNOBS.iter().enumerate() {
            let n = match *k {
                Knob::DryWet(s) => format!("{}knobDRY/WET", if s == LEFT { "LEFT" } else { "RIGHT" }),
                Knob::Fx(s, i) => format!("{}knob{}", if s == LEFT { "LEFT" } else { "RIGHT" }, i + 1),
            };
            assert!(cap.contains(&format!("\"{n}\":{{\"knobs\":{{\"{w}\":[")), "{n} word {w}");
        }
        for (j, e) in ENCODERS.iter().enumerate() {
            let n = match *e {
                Encoder::Browse(s) => format!("{}BROWSEturn", if s == LEFT { "LEFT" } else { "RIGHT" }),
                Encoder::Loop(s) => format!("{}LOOPturn", if s == LEFT { "LEFT" } else { "RIGHT" }),
            };
            // and the capture's first step (turned clockwise first) was a count down
            assert!(cap.contains(&format!("\"{n}\":{{\"encoders\":{{\"{j}\":{{")), "{n} nibble {j}");
        }
        // every bit at most once
        let mut seen = std::collections::HashSet::new();
        assert!(BUTTON_BITS.iter().all(|(b, _)| seen.insert(*b)));
    }

    #[test]
    fn buttons_encoders_and_knobs_from_messages() {
        let mut p = Parser::default();
        // the first message is the baseline: nothing
        assert!(feed(&mut p, &buttons(&[], [3, 0, 15, 8])).is_empty());
        // LEFT PLAY down (bit 0), up
        assert_eq!(feed(&mut p, &buttons(&[0], [3, 0, 15, 8])), vec![Input::Button(Button::Transport(LEFT, Tb::Play), true)]);
        assert_eq!(feed(&mut p, &buttons(&[], [3, 0, 15, 8])), vec![Input::Button(Button::Transport(LEFT, Tb::Play), false)]);
        // SHIFT (36) and HOTCUE (39) live in byte 5
        assert_eq!(feed(&mut p, &buttons(&[36, 39], [3, 0, 15, 8])), vec![Input::Button(Button::Shift, true), Input::Button(Button::Hotcue, true)]);
        // encoders: counter up = clockwise (HV-065); 15 -> 0 is one count up, 0 -> 15 down
        let ev = feed(&mut p, &buttons(&[36, 39], [2, 15, 0, 8]));
        assert_eq!(ev, vec![Input::Encoder(Encoder::Browse(LEFT), -1), Input::Encoder(Encoder::Browse(RIGHT), -1), Input::Encoder(Encoder::Loop(LEFT), 1)]);
        // a fast turn of 3 counts
        assert_eq!(feed(&mut p, &buttons(&[36, 39], [2, 15, 0, 11])), vec![Input::Encoder(Encoder::Loop(RIGHT), 3)]);
        // unused bits (4-7, 10, 11) give nothing
        assert!(feed(&mut p, &buttons(&[36, 39, 4, 5, 10, 11], [2, 15, 0, 11])).is_empty());
        // knobs: big-endian words, the first message gives all eight
        let k = feed(&mut p, &knobs([0, 4095, 2045, 12, 4053, 0, 0, 0]));
        assert_eq!(k.len(), 8);
        assert_eq!(k[1], Input::Knob(Knob::Fx(RIGHT, 0), 1.0));
        assert_eq!(k[4], Input::Knob(Knob::DryWet(LEFT), knob_value(4053)));
        assert!((knob_value(2045) - 0.5).abs() < 0.001);
        // jitter below the hysteresis gives nothing; a real move does
        assert!(feed(&mut p, &knobs([1, 4094, 2047, 12, 4053, 0, 0, 0])).is_empty());
        assert_eq!(feed(&mut p, &knobs([1, 4094, 2100, 12, 4053, 0, 0, 0])), vec![Input::Knob(Knob::DryWet(RIGHT), knob_value(2100))]);
        // a small move onto an end still reaches 0 / 100 %
        assert_eq!(feed(&mut p, &knobs([1, 4094, 2100, 12, 4053, 0, 0, 33])), vec![Input::Knob(Knob::Fx(LEFT, 1), knob_value(33))]);
        assert!(feed(&mut p, &knobs([1, 4094, 2100, 12, 4053, 0, 0, 35])).is_empty());
        assert_eq!(feed(&mut p, &knobs([1, 4094, 2100, 12, 4053, 0, 0, 30])), vec![Input::Knob(Knob::Fx(LEFT, 1), 0.0)]);
        // short or unknown messages are ignored
        assert!(feed(&mut p, &[MSG_BUTTONS, 1, 2]).is_empty());
        assert!(feed(&mut p, &[0x7F; 20]).is_empty());
        assert!(feed(&mut p, &[]).is_empty());
    }

    #[test]
    fn encoder_wraparound() {
        assert_eq!(counter_delta(15, 0), 1);
        assert_eq!(counter_delta(0, 15), -1);
        assert_eq!(counter_delta(14, 1), 3);
        assert_eq!(counter_delta(1, 14), -3);
        assert_eq!(counter_delta(7, 7), 0);
        // a full lap of single counts down sums to -16, i.e. 16 anticlockwise steps
        let mut p = Parser::default();
        feed(&mut p, &buttons(&[], [0, 0, 0, 0]));
        let mut total = 0;
        for i in 1..=16u8 {
            for ev in feed(&mut p, &buttons(&[], [(16 - i) % 16, 0, 0, 0])) {
                if let Input::Encoder(Encoder::Browse(LEFT), s) = ev {
                    total += s;
                }
            }
        }
        assert_eq!(total, -16);
    }

    #[test]
    fn batch_and_single_reads() {
        let b = buttons(&[0], [0; 4]);
        let k = knobs([5; 8]);
        // length = the message only
        let mut buf = 2u32.to_le_bytes().to_vec();
        for m in [&b, &k] {
            buf.extend((m.len() as u32).to_le_bytes());
            buf.extend(123u64.to_le_bytes());
            buf.extend(m.iter());
        }
        assert_eq!(batch_messages(&buf), vec![b.clone(), k.clone()]);
        assert_eq!(read_messages(&buf, true), vec![b.clone(), k.clone()]);
        // length counting the 12-byte head
        let mut buf2 = 1u32.to_le_bytes().to_vec();
        buf2.extend((k.len() as u32 + 12).to_le_bytes());
        buf2.extend(0u64.to_le_bytes());
        buf2.extend(k.iter());
        assert_eq!(batch_messages(&buf2), vec![k.clone()]);
        // garbage gives nothing; a single message stays one
        assert!(batch_messages(&[1, 0, 0, 0, 200, 0, 0, 0]).is_empty());
        assert!(batch_messages(&[]).is_empty());
        assert_eq!(read_messages(&b, false), vec![b.clone()]);
        assert_eq!(read_messages(&b, true), vec![b.clone()]);
        // the LED command
        let mut f = [13u8; NLEDS];
        f[0] = 200;
        let c = led_command(&f);
        assert_eq!((c.len(), c[0], c[1], c[2]), (32, 0x0C, 127, 13));
    }

    #[test]
    fn serials_and_deck_pairs() {
        let p1 = r"\\?\usb#vid_17cc&pid_2305#sn-koqmmts7_____#{612601db-4776-4127-bab5-d84b8644e530}";
        let p2 = r"\\?\USB#VID_17CC&PID_2305#SN-MX0P8RO2_____#{612601db-4776-4127-bab5-d84b8644e530}";
        assert_eq!(serial_of_path(p1).as_deref(), Some("KOQMMTS7"));
        assert_eq!(serial_of_path(p2).as_deref(), Some("MX0P8RO2"));
        assert_eq!(serial_of_path(r"\\?\usb#vid_17cc&pid_2305#abc123#{x}").as_deref(), Some("ABC123"));
        assert_eq!(serial_of_path(r"\\?\usb#vid_17cc&pid_1220#sn-x#{x}"), None);
        // the user's units: 1st A+C, 2nd B+D, whatever order they are found in
        assert_eq!(pair_for("KOQMMTS7", &[]), [0, 2]);
        assert_eq!(pair_for("MX0P8RO2", &[]), [1, 3]);
        assert_eq!(pair_for("MX0P8RO2", &[[1, 3]]), [1, 3]);
        assert_eq!(pair_name(pair_for("koqmmts7", &[[0, 2]])), "A+C");
        // another unit: the free pair
        assert_eq!(pair_for("OTHER", &[]), [0, 2]);
        assert_eq!(pair_for("OTHER", &[[0, 2]]), [1, 3]);
        // the A+C unit's left PLAY plays A, right PLAY plays C; the B+D unit's B and D
        let e = engine();
        let mut a = Mapper::new(pair_for("KOQMMTS7", &[]));
        let mut b = Mapper::new(pair_for("MX0P8RO2", &[[0, 2]]));
        let play = |s| Input::Button(Button::Transport(s, Tb::Play), true);
        assert_eq!(a.input(play(LEFT), &e), vec![Act::Key(Effect::Toggle(Ctl::PlayPause, Some(0)))]);
        assert_eq!(a.input(play(RIGHT), &e), vec![Act::Key(Effect::Toggle(Ctl::PlayPause, Some(2)))]);
        assert_eq!(b.input(play(LEFT), &e), vec![Act::Key(Effect::Toggle(Ctl::PlayPause, Some(1)))]);
        assert_eq!(b.input(play(RIGHT), &e), vec![Act::Key(Effect::Toggle(Ctl::PlayPause, Some(3)))]);
        // load: browse push loads the half's deck
        assert_eq!(b.input(Input::Button(Button::BrowsePush(RIGHT), true), &e), vec![Act::Key(Effect::Trigger(Ctl::LoadSelected, Some(3)))]);
    }

    fn down(b: Button) -> Input {
        Input::Button(b, true)
    }
    fn up(b: Button) -> Input {
        Input::Button(b, false)
    }

    #[test]
    fn shift_holds_and_hotcue_toggles() {
        let e = engine();
        let mut m = Mapper::new([0, 2]);
        let cue = Button::Transport(LEFT, Tb::Cue);
        // normal: CUE held
        assert_eq!(m.input(down(cue), &e), vec![Act::Key(Effect::Press(Ctl::Cue, Some(0)))]);
        assert_eq!(m.input(up(cue), &e), vec![Act::Key(Effect::Release(Ctl::Cue, Some(0)))]);
        // SHIFT held: PLAY is key lock, IN tempo down; let go: normal again
        m.input(down(Button::Shift), &e);
        assert!(m.shift);
        assert_eq!(m.input(down(Button::Transport(LEFT, Tb::Play)), &e), vec![Act::Key(Effect::Toggle(Ctl::KeyLock, Some(0)))]);
        assert_eq!(m.input(down(Button::Transport(RIGHT, Tb::In)), &e), vec![Act::Key(Effect::Trigger(Ctl::TempoDown, Some(2)))]);
        // a bend pressed under SHIFT is let go even after SHIFT went up first
        assert_eq!(m.input(down(Button::Transport(LEFT, Tb::BeatFwd)), &e), vec![Act::Key(Effect::Press(Ctl::TempoBendUp, Some(0)))]);
        m.input(up(Button::Shift), &e);
        assert!(!m.shift);
        assert_eq!(m.input(up(Button::Transport(LEFT, Tb::BeatFwd)), &e), vec![Act::Key(Effect::Release(Ctl::TempoBendUp, Some(0)))]);
        assert_eq!(m.input(down(Button::Transport(LEFT, Tb::Play)), &e), vec![Act::Key(Effect::Toggle(Ctl::PlayPause, Some(0)))]);
        // HOTCUE toggles: press and let go, the bottom buttons are hotcues 1-8
        m.input(down(Button::Hotcue), &e);
        m.input(up(Button::Hotcue), &e);
        assert!(m.hotcue);
        assert_eq!(m.input(down(Button::Transport(LEFT, Tb::In)), &e), vec![Act::Key(Effect::Press(Ctl::Hotcue(0), Some(0)))]);
        assert_eq!(m.input(up(Button::Transport(LEFT, Tb::In)), &e), vec![Act::Key(Effect::Release(Ctl::Hotcue(0), Some(0)))]);
        assert_eq!(m.input(down(Button::Transport(RIGHT, Tb::Sync)), &e), vec![Act::Key(Effect::Press(Ctl::Hotcue(7), Some(2)))]);
        m.input(up(Button::Transport(RIGHT, Tb::Sync)), &e);
        // HOTCUE + SHIFT: delete
        m.input(down(Button::Shift), &e);
        assert_eq!(m.input(down(Button::Transport(LEFT, Tb::Cup)), &e), vec![Act::Deck(0, DeckAct::DeleteHotcue(5))]);
        // SHIFT + HOTCUE (the original's MIDI mode) leaves the layer as it is
        m.input(down(Button::Hotcue), &e);
        assert!(m.hotcue);
        m.input(up(Button::Shift), &e);
        // the FX section and the encoders do not change with HOTCUE
        assert_eq!(m.input(down(Button::FxOn(LEFT)), &e), vec![Act::Fx(FxAct::On { unit: 0 })]);
        assert_eq!(m.input(Input::Encoder(Encoder::Browse(LEFT), 2), &e), vec![Act::Key(Effect::Trigger(Ctl::ListDown, None)); 2]);
        // HOTCUE again: off
        m.input(down(Button::Hotcue), &e);
        assert!(!m.hotcue);
        // the unit went away while CUE was held: CUE is let go
        m.input(down(cue), &e);
        assert_eq!(m.release_all(), vec![Act::Key(Effect::Release(Ctl::Cue, Some(0)))]);
    }

    #[test]
    fn loop_encoder_reaches_64_and_comes_back() {
        use crate::engine::LOOP_SIZES;
        let mut e = engine();
        let mut m = Mapper::new([0, 2]);
        let top = LOOP_SIZES.len() - 1;
        assert_eq!(LOOP_SIZES[top], 64.0);
        // turn up well past the top: the size stops at 64
        for _ in 0..(top + 4) {
            assert_eq!(m.input(Input::Encoder(Encoder::Loop(LEFT), 1), &e), vec![Act::Key(Effect::Trigger(Ctl::LoopDouble, Some(0)))]);
            e.decks[0].loop_size_step(1);
        }
        assert_eq!(e.decks[0].loop_idx, top);
        // and one detent down comes back from it
        assert_eq!(m.input(Input::Encoder(Encoder::Loop(LEFT), -1), &e), vec![Act::Key(Effect::Trigger(Ctl::LoopHalve, Some(0)))]);
        e.decks[0].loop_size_step(-1);
        assert_eq!(e.decks[0].loop_idx, top - 1);
        assert_eq!(LOOP_SIZES[top - 1], 32.0);
    }

    #[test]
    fn loop_push_twice_ends_the_loop() {
        let mut e = engine();
        let mut m = Mapper::new([0, 2]);
        let push = Button::LoopPush(LEFT);
        let acts = m.input(down(push), &e);
        assert_eq!(acts, vec![Act::Deck(0, DeckAct::LoopPush)]);
        for a in &acts {
            apply(a, &mut e);
        }
        assert!(e.decks[0].loop_on);
        let len = e.decks[0].loop_out - e.decks[0].loop_in;
        // turning the LOOP encoder clockwise doubles (also the running loop)
        assert_eq!(m.input(Input::Encoder(Encoder::Loop(LEFT), 1), &e), vec![Act::Key(Effect::Trigger(Ctl::LoopDouble, Some(0)))]);
        let i = e.decks[0].loop_idx;
        e.decks[0].set_loop_idx(i + 1);
        assert!((e.decks[0].loop_out - e.decks[0].loop_in - 2.0 * len).abs() < 1.0);
        // push again on the size that loops: the loop ends (HV-018)
        m.input(up(push), &e);
        for a in m.input(down(push), &e) {
            apply(&a, &mut e);
        }
        assert!(!e.decks[0].loop_on);
        // SHIFT + LOOP push: the loop active toggle; SHIFT + turn moves the loop
        m.input(down(Button::Shift), &e);
        assert_eq!(m.input(down(push), &e), vec![Act::Key(Effect::Toggle(Ctl::LoopActive, Some(0)))]);
        assert_eq!(m.input(Input::Encoder(Encoder::Loop(LEFT), 2), &e), vec![Act::Deck(0, DeckAct::LoopMove(2))]);
        let (a, b) = (e.decks[0].loop_in, e.decks[0].loop_out);
        apply(&Act::Deck(0, DeckAct::LoopMove(2)), &mut e);
        assert!((e.decks[0].loop_in - a - 2.0 * 22050.0).abs() < 1.0, "moved by {}", e.decks[0].loop_in - a);
        assert!((e.decks[0].loop_out - e.decks[0].loop_in - (b - a)).abs() < 1.0);
    }

    #[test]
    fn in_out_and_beat_jumps() {
        let mut e = engine();
        let mut m = Mapper::new([0, 2]);
        let (inb, outb) = (Button::Transport(LEFT, Tb::In), Button::Transport(LEFT, Tb::Out));
        // OUT alone: an automatic loop
        assert_eq!(m.input(down(outb), &e), vec![Act::Key(Effect::Trigger(Ctl::LoopSet, Some(0)))]);
        // IN then OUT: the manual loop
        assert_eq!(m.input(down(inb), &e), vec![Act::Key(Effect::Trigger(Ctl::LoopIn, Some(0)))]);
        assert!(m.in_pending(LEFT));
        assert_eq!(m.input(down(outb), &e), vec![Act::Key(Effect::Trigger(Ctl::LoopOut, Some(0)))]);
        assert!(!m.in_pending(LEFT));
        // IN twice cancels
        m.input(down(inb), &e);
        assert!(m.input(down(inb), &e).is_empty());
        assert!(!m.in_pending(LEFT));
        // HV-167: BEAT > jumps exactly 1 beat (22050 frames here), whatever the MOVE page's size is
        let p = e.decks[0].pos;
        let acts = m.input(down(Button::Transport(LEFT, Tb::BeatFwd)), &e);
        assert_eq!(acts, vec![Act::Deck(0, DeckAct::BeatJump(1.0))]);
        for a in &acts {
            apply(a, &mut e);
        }
        assert!((e.decks[0].pos - p - 22050.0).abs() < 1.0, "{}", e.decks[0].pos - p);
        // "Beatjump by move size" (mappable): the MOVE page's default 4 beats, or the size the app passes in
        let p = e.decks[0].pos;
        apply(&Act::Deck(0, DeckAct::MoveJump(1.0)), &mut e);
        assert!((e.decks[0].pos - p - 4.0 * 22050.0).abs() < 1.0, "{}", e.decks[0].pos - p);
        let p = e.decks[0].pos;
        apply_move_jump(&mut e.decks[0], 1.0, MoveSize::Beats(5));
        assert!((e.decks[0].pos - p - 22050.0).abs() < 1.0, "{}", e.decks[0].pos - p);
        let back = m.input(down(Button::Transport(LEFT, Tb::BeatBack)), &e);
        assert_eq!(back, vec![Act::Deck(0, DeckAct::BeatJump(-1.0))]);
        // a button given the move-size job sends MoveJump
        assert_eq!(m.button_job(Job::MoveJumpFwd, LEFT, &e).0, vec![Act::Deck(0, DeckAct::MoveJump(1.0))]);
        let p = e.decks[0].pos;
        apply_move_jump(&mut e.decks[0], -1.0, MoveSize::Beats(4));
        assert!((p - e.decks[0].pos - 11025.0).abs() < 1.0, "{}", p - e.decks[0].pos);
        let p = e.decks[0].pos;
        // SHIFT + CUE: track start; SHIFT + BROWSE: seek
        m.input(down(Button::Shift), &e);
        for a in m.input(Input::Encoder(Encoder::Browse(LEFT), 3), &e) {
            apply(&a, &mut e);
        }
        assert!(e.decks[0].pos > p + 0.02 * 120.0 * SR);
        for a in m.input(down(Button::Transport(LEFT, Tb::Cue)), &e) {
            apply(&a, &mut e);
        }
        assert_eq!(e.decks[0].pos, 0.0);
    }

    #[test]
    fn fx_section_drives_units_one_and_two() {
        let mut e = engine();
        let mut m = Mapper::new([1, 3]);
        e.fx.units[0].mode = FxMode::Group;
        e.fx.units[1].mode = FxMode::Single;
        // knobs take over only at the parameter's value (dry/wet starts at 0.5)
        assert!(m.input(Input::Knob(Knob::DryWet(LEFT), 0.9), &e).is_empty());
        let a = m.input(Input::Knob(Knob::DryWet(LEFT), 0.4), &e);
        assert_eq!(a, vec![Act::Fx(FxAct::Value { unit: 0, param: FxParam::DryWet, v: 0.4 })]);
        apply(&a[0], &mut e);
        assert_eq!(e.fx.units[0].dw, 0.4);
        for a in m.input(Input::Knob(Knob::DryWet(LEFT), 0.8), &e) {
            apply(&a, &mut e);
        }
        assert_eq!(e.fx.units[0].dw, 0.8);
        // the mouse moved it: the knob waits until it reaches the value again
        e.fx.units[0].dw = 0.2;
        assert!(m.input(Input::Knob(Knob::DryWet(LEFT), 0.7), &e).is_empty());
        assert_eq!(m.input(Input::Knob(Knob::DryWet(LEFT), 0.1), &e).len(), 1);
        // Group mode: knob 2 is slot 2's amount, button 2 slot 2 on/off
        let cur = e.fx.units[0].amount[1];
        for a in m.input(Input::Knob(Knob::Fx(LEFT, 1), cur + 0.01), &e) {
            apply(&a, &mut e);
        }
        assert!((e.fx.units[0].amount[1] - cur - 0.01).abs() < 1e-6);
        let was = e.fx.units[0].slot_on[1];
        for a in m.input(down(Button::Fx(LEFT, 1)), &e) {
            apply(&a, &mut e);
        }
        assert_eq!(e.fx.units[0].slot_on[1], !was);
        // Single mode (right block, unit 2): knob 1 is the effect's knob 1
        let k0 = e.fx.units[1].k[0];
        for a in m.input(Input::Knob(Knob::Fx(RIGHT, 0), k0), &e) {
            apply(&a, &mut e);
        }
        for a in m.input(Input::Knob(Knob::Fx(RIGHT, 0), 0.95), &e) {
            apply(&a, &mut e);
        }
        assert_eq!(e.fx.units[1].k[0], 0.95);
        // ON
        for a in m.input(down(Button::FxOn(RIGHT)), &e) {
            apply(&a, &mut e);
        }
        assert!(e.fx.units[1].on);
        // assign: the half's deck (B) to unit 1 / 2; SHIFT: MASTER, SNAP (left), QUANT (right)
        assert_eq!(m.input(down(Button::Assign(LEFT, 1)), &e), vec![Act::Key(Effect::Toggle(Ctl::FxUnitOn(1), Some(1)))]);
        assert_eq!(m.input(down(Button::Assign(RIGHT, 0)), &e), vec![Act::Key(Effect::Toggle(Ctl::FxUnitOn(0), Some(3)))]);
        m.input(down(Button::Shift), &e);
        assert_eq!(m.input(down(Button::Assign(RIGHT, 0)), &e), vec![Act::Key(Effect::Trigger(Ctl::SetMaster, Some(3)))]);
        assert_eq!(m.input(down(Button::Assign(LEFT, 1)), &e), vec![Act::Key(Effect::Toggle(Ctl::Snap, None))]);
        assert_eq!(m.input(down(Button::Assign(RIGHT, 1)), &e), vec![Act::Key(Effect::Toggle(Ctl::Quant, None))]);
        // with 4 FX units the B+D unit drives 3 and 4
        e.fx.four = true;
        assert_eq!(m.fx_units(true), [2, 3]);
        assert_eq!(Mapper::new([0, 2]).fx_units(true), [0, 1]);
    }

    #[test]
    fn hv106_takeover_agrees_with_mixxx_s_soft_takeover_matrix() {
        // Mixxx (controllers/softtakeover.cpp, test/SoftTakeoverTestCaseMatrix.csv): with the
        // parameter at `p`, a value is ignored only when it and the one before are both far from
        // p and on the same side of it (its 50 ms rule only lets values through, and our knob
        // has no clock: a value we accepted keeps the parameter on the knob, `still_ours`)
        let p = 0.5f32;
        let near = [p - 0.01, p + 0.01];
        let far = [p - 0.3, p + 0.3];
        let all: Vec<f32> = near.iter().chain(far.iter()).copied().collect();
        let mut cases = 0;
        for &prev in &all {
            for &new in &all {
                let far_of = |x: f32| (x - p).abs() > TAKEOVER_NEAR;
                let mixxx_ignores = far_of(prev) && far_of(new) && (prev < p) == (new < p);
                let mut t = Takeover::default();
                t.take(prev, p); // the earlier value (its own result is not under test)
                let ours = t.take(new, p);
                assert_eq!(!ours, mixxx_ignores, "previous {prev}, new {new}, parameter {p}");
                cases += 1;
            }
        }
        assert_eq!(cases, 16);
        // the same, the knob having been followed by the parameter: a flick away from the value
        let mut t = Takeover::default();
        assert!(t.take(0.51, 0.5));
        assert!(t.take(0.9, 0.51));
    }

    /// HV-167: the BEAT buttons light like the Phase Meter: the side the bar goes to once the deck is out of phase.
    #[test]
    fn the_beat_buttons_mimic_the_phase_meter() {
        let mut e = engine();
        e.auto_master = false;
        e.master_deck = Some(2);
        let m = Mapper::new([0, 2]);
        let (on, off) = (127, 13);
        let (back, fwd) = (transport_led(LEFT, Tb::BeatBack), transport_led(LEFT, Tb::BeatFwd));
        let beat = |e: &mut Engine, o: f64| {
            let g = e.decks[2].grid.clone();
            e.decks[2].pos = g.pos_of_beat(10.0);
            let g0 = e.decks[0].grid.clone();
            e.decks[0].pos = g0.pos_of_beat(10.0 + o);
        };
        beat(&mut e, 0.0);
        let f = led_frame(&m, &e, on, off);
        assert_eq!((f[back], f[fwd]), (off, off), "in phase");
        beat(&mut e, 0.02);
        let f = led_frame(&m, &e, on, off);
        assert_eq!((f[back], f[fwd]), (off, off), "inside the meter's green band");
        beat(&mut e, -0.2);
        let f = led_frame(&m, &e, on, off);
        assert_eq!((f[back], f[fwd]), (on, off), "the bar goes left");
        beat(&mut e, 0.2);
        let f = led_frame(&m, &e, on, off);
        assert_eq!((f[back], f[fwd]), (off, on), "the bar goes right");
        // the tempo master itself, and a half with no master deck: dark
        let f = led_frame(&m, &e, on, off);
        assert_eq!((f[transport_led(RIGHT, Tb::BeatBack)], f[transport_led(RIGHT, Tb::BeatFwd)]), (off, off));
        e.master_deck = None;
        let f = led_frame(&m, &e, on, off);
        assert_eq!((f[back], f[fwd]), (off, off));
    }

    /// HV-168: the Cue stab mode is a toggle a button can be given (and a keyboard / MIDI control), its light follows it.
    #[test]
    fn the_cue_stab_mode_is_a_mappable_toggle() {
        let mut e = engine();
        let mut m = Mapper::new([0, 2]);
        assert_eq!(m.button_job(Job::CueStabGlide, LEFT, &e).0, vec![Act::Key(Effect::Toggle(Ctl::CueStabGlide, None))]);
        assert!(Job::choices(Kind::Button, Layer::Normal).contains(&Job::CueStabGlide));
        assert!(Job::CueStabGlide.global());
        assert_eq!(Job::from_name(&Job::CueStabGlide.name()), Some(Job::CueStabGlide));
        assert!(!job_lit(&m, Job::CueStabGlide, LEFT, &e));
        e.cue_stab_glide = true;
        assert!(job_lit(&m, Job::CueStabGlide, LEFT, &e));
        assert!(crate::keyboard::all().contains(&Ctl::CueStabGlide));
        let d = Mapping::traktor_default();
        for c in all_controls() {
            for l in LAYERS {
                assert_ne!(d.get(c, l), Job::CueStabGlide, "{} {}", c.name(), l.name());
            }
        }
    }

    /// HV-129: Key Match is a job a button can be given, and no default mapping uses it.
    #[test]
    fn key_match_is_a_mappable_job_with_no_default_place() {
        let e = engine();
        let mut m = Mapper::new([0, 2]);
        assert_eq!(m.button_job(Job::KeyMatch, LEFT, &e).0, vec![Act::Key(Effect::Trigger(Ctl::KeyMatch, Some(0)))]);
        assert_eq!(m.button_job(Job::KeyMatch, RIGHT, &e).0, vec![Act::Key(Effect::Trigger(Ctl::KeyMatch, Some(2)))]);
        assert!(Job::choices(Kind::Button, Layer::Normal).contains(&Job::KeyMatch));
        let d = Mapping::traktor_default();
        for c in all_controls() {
            for l in LAYERS {
                assert_ne!(d.get(c, l), Job::KeyMatch, "{} {}", c.name(), l.name());
            }
        }
    }

    #[test]
    fn takeover_rules() {
        let mut t = Takeover::default();
        assert!(!t.take(0.9, 0.5));
        assert!(!t.take(0.7, 0.5));
        // passed the value between two reports
        assert!(t.take(0.45, 0.5));
        assert!(t.take(0.3, 0.45));
        // close enough at once
        let mut t = Takeover::default();
        assert!(t.take(0.52, 0.5));
    }

    #[test]
    fn led_frame_follows_the_decks() {
        let mut e = engine();
        let mut m = Mapper::new([0, 2]);
        let st = X1Settings::default();
        let (on, off) = (led_level(st.led_on), led_level(st.led_off));
        assert_eq!((on, off), (127, 13));
        let f = led_frame(&m, &e, on, off);
        // stopped, loaded: CUE lit, PLAY dim
        assert_eq!((f[23], f[21], f[9], f[11]), (off, on, off, on));
        assert_eq!((f[SHIFT_LED], f[HOTCUE_LED], f[MIDI_LED]), (off, off, 0));
        // A playing (left PLAY 23), C synced (right SYNC 8), a loop on A (IN 17, OUT 16)
        e.decks[0].toggle_play();
        e.decks[2].sync = true;
        e.decks[0].loop_size_click(7);
        e.fx.units[0].on = true;
        e.decks[2].fx[1] = true;
        let f = led_frame(&m, &e, on, off);
        assert_eq!((f[23], f[22], f[8], f[9]), (on, off, on, off));
        assert_eq!((f[17], f[16], f[15], f[14]), (on, on, off, off));
        // FX ON of the left block (unit 1) at 7; the C deck's assign 2 at 27
        assert_eq!((f[7], f[3], f[27], f[26]), (on, off, on, off));
        // Group mode slot 1 is on by default: FX 1 of both blocks at 6 and 2
        assert_eq!((f[6], f[2], f[5]), (on, on, off));
        // SHIFT: its LED, and the assign buttons show MASTER / SNAP / QUANT
        e.snap = true;
        e.quant = false;
        e.master_deck = Some(2);
        m.shift = true;
        let f = led_frame(&m, &e, on, off);
        assert_eq!((f[SHIFT_LED], f[24], f[25], f[26], f[27]), (on, off, on, on, off));
        // HOTCUE layer: stored hotcues light
        m.shift = false;
        m.hotcue = true;
        e.decks[0].loop_off();
        e.decks[0].hotcue_down(2);
        e.decks[0].hotcue_up(2);
        let f = led_frame(&m, &e, on, off);
        assert_eq!(f[HOTCUE_LED], on);
        assert_eq!(f[transport_led(LEFT, Tb::BeatBack)], on);
        assert_eq!(f[transport_led(LEFT, Tb::In)], off);
        assert_eq!(f[transport_led(RIGHT, Tb::BeatBack)], off);
        // IN waiting for OUT lights IN
        m.hotcue = false;
        e.decks[1].loop_off();
        let mut m2 = Mapper::new([1, 3]);
        m2.input(down(Button::Transport(RIGHT, Tb::In)), &e);
        let f = led_frame(&m2, &e, on, off);
        assert_eq!((f[15], f[14]), (on, off));
        // every LED index used once
        let mut idx: Vec<usize> = Vec::new();
        for s in [LEFT, RIGHT] {
            idx.extend(TRANSPORT.iter().map(|&t| transport_led(s, t)));
            idx.push(fx_led(s, None));
            idx.extend((0..3).map(|i| fx_led(s, Some(i))));
            idx.extend((0..2).map(|i| assign_led(s, i)));
        }
        idx.extend([SHIFT_LED, HOTCUE_LED, MIDI_LED]);
        idx.sort();
        assert_eq!(idx, (0..NLEDS).collect::<Vec<_>>());
    }

    // ---- device threads with a fake bus

    #[derive(Default)]
    struct FakeState {
        present: bool,
        /// Reads to give before the unit "is unplugged".
        reads: Vec<Vec<Vec<u8>>>,
        opens: usize,
        leds: Vec<[u8; NLEDS]>,
        /// Another unit's path (empty: KOQMMTS7).
        path: String,
        /// When the reads run out the unit stays (nothing to read) instead of going away.
        endless: bool,
        /// The unit gives no report (its reads stay waiting) ...
        silent: bool,
        /// ... until the start sequence is sent again ...
        wakes_on_restart: bool,
        /// ... or until its n-th open (0: never).
        wakes_at_open: usize,
        restarts: usize,
    }
    struct FakeBus(Arc<Mutex<FakeState>>);
    struct FakeLink(Arc<Mutex<FakeState>>);
    const PATH: &str = r"\\?\usb#vid_17cc&pid_2305#sn-koqmmts7_____#{612601db-4776-4127-bab5-d84b8644e530}";
    impl Bus for FakeBus {
        fn paths(&self) -> Vec<String> {
            let g = self.0.lock().unwrap();
            if !g.present {
                Vec::new()
            } else if g.path.is_empty() {
                vec![PATH.into()]
            } else {
                vec![g.path.clone()]
            }
        }
        fn open(&self, _: &str) -> Result<Box<dyn Link>, String> {
            let mut g = self.0.lock().unwrap();
            g.opens += 1;
            if !g.present {
                return Err("gone".into());
            }
            if g.wakes_at_open != 0 && g.opens >= g.wakes_at_open {
                g.silent = false;
            }
            Ok(Box::new(FakeLink(self.0.clone())))
        }
    }
    impl Link for FakeLink {
        fn read(&mut self, _: u32) -> Result<Vec<Vec<u8>>, String> {
            std::thread::sleep(Duration::from_millis(1));
            let mut g = self.0.lock().unwrap();
            if !g.present {
                return Err("device removed".into());
            }
            if g.silent || (g.reads.is_empty() && g.endless) {
                return Ok(Vec::new());
            }
            if g.reads.is_empty() {
                // the reads ran out: the unit is unplugged
                g.present = false;
                return Err("device removed".into());
            }
            Ok(g.reads.remove(0))
        }
        fn write_leds(&mut self, f: &[u8; NLEDS]) -> Result<(), String> {
            self.0.lock().unwrap().leds.push(*f);
            Ok(())
        }
        fn restart(&mut self) -> Result<(), String> {
            let mut g = self.0.lock().unwrap();
            g.restarts += 1;
            if g.wakes_on_restart {
                g.silent = false;
            }
            Ok(())
        }
    }

    #[test]
    fn unplug_and_replug_reconnects() {
        let st = Arc::new(Mutex::new(FakeState { present: true, ..Default::default() }));
        let play = |on: bool| buttons(if on { &[0] } else { &[] }, [0; 4]);
        st.lock().unwrap().reads = vec![vec![play(false)], vec![play(true)], vec![], vec![play(false)]];
        let shared = Arc::new(Shared::default());
        let (tx, rx) = mpsc::channel();
        let bus: Arc<dyn Bus> = Arc::new(FakeBus(st.clone()));
        let wake: Wake = Arc::new(|| {});
        let (b, s, t, w) = (bus.clone(), shared.clone(), tx.clone(), wake.clone());
        let scan = std::thread::spawn(move || run_scan(b, s, t, w, Duration::from_millis(5)));
        let wait_for = |what: &dyn Fn() -> bool| {
            let t0 = Instant::now();
            while !what() {
                assert!(t0.elapsed() < Duration::from_secs(30), "timed out");
                std::thread::sleep(Duration::from_millis(2));
            }
        };
        // connected, PLAY down and up, then lost
        let mut msgs = Vec::new();
        wait_for(&|| shared.snapshot().first().is_some_and(|u| matches!(u.2, UnitState::Error(_) | UnitState::Searching)) && st.lock().unwrap().opens >= 1);
        while let Ok(m) = rx.recv_timeout(Duration::from_millis(200)) {
            let lost = matches!(m, Msg::Lost { .. });
            msgs.push(m);
            if lost {
                break;
            }
        }
        let serial = "KOQMMTS7".to_string();
        assert_eq!(msgs[0], Msg::Connected { serial: serial.clone(), decks: [0, 2] });
        assert_eq!(msgs[1], Msg::Input { serial: serial.clone(), input: Input::Button(Button::Transport(LEFT, Tb::Play), true) });
        assert_eq!(msgs[2], Msg::Input { serial: serial.clone(), input: Input::Button(Button::Transport(LEFT, Tb::Play), false) });
        assert_eq!(msgs[3], Msg::Lost { serial: serial.clone() });
        // plugged in again: a new session, a new baseline
        {
            let mut g = st.lock().unwrap();
            g.reads = vec![vec![play(true)], vec![play(false)], vec![play(true)]];
            g.present = true;
        }
        shared.set_leds(&serial, [127; NLEDS]);
        let m = rx.recv_timeout(Duration::from_secs(30)).unwrap();
        assert_eq!(m, Msg::Connected { serial: serial.clone(), decks: [0, 2] });
        let m = rx.recv_timeout(Duration::from_secs(30)).unwrap();
        assert_eq!(m, Msg::Input { serial: serial.clone(), input: Input::Button(Button::Transport(LEFT, Tb::Play), false) });
        // only one unit thread for the serial, and the LED frame went out
        assert_eq!(shared.snapshot().len(), 1);
        wait_for(&|| st.lock().unwrap().leds.contains(&[127; NLEDS]));
        shared.stop.store(true, Ordering::Relaxed);
        scan.join().unwrap();
    }

    // ---- the mapping editor (HV-048)

    fn ctl(id: &str) -> Control {
        Control::from_id(id).unwrap_or_else(|| panic!("no control {id}"))
    }
    fn temp_dir(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("harvesta-x1-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn controls_and_jobs_have_unique_ids() {
        let cs = all_controls();
        assert_eq!(cs.len(), 2 * 22 + 2);
        let mut ids = std::collections::HashSet::new();
        for c in &cs {
            assert!(ids.insert(c.id()), "{}", c.id());
            assert_eq!(Control::from_id(&c.id()), Some(*c));
        }
        let mut names = std::collections::HashSet::new();
        for j in all_jobs() {
            assert!(names.insert(j.name()), "{}", j.name());
            assert_eq!(Job::from_name(&j.name()), Some(j));
        }
        // the lists offer only what fits: no knob job for a button, keys only in Normal
        assert!(!Job::choices(Kind::Button, Layer::Normal).contains(&Job::DryWet));
        assert!(Job::choices(Kind::Button, Layer::Normal).contains(&Job::ShiftKey));
        assert!(!Job::choices(Kind::Button, Layer::Shift).contains(&Job::ShiftKey));
        let mut knobs = vec![Job::Nothing, Job::DryWet, Job::FxKnob(0), Job::FxKnob(1), Job::FxKnob(2)];
        knobs.extend(stem_knobs().into_iter().map(Job::DeckKnob));
        assert_eq!(Job::choices(Kind::Knob, Layer::Shift), knobs);
        // HV-081 step 5: the stem switches are deck commands for a button
        assert!(Job::choices(Kind::Button, Layer::Normal).contains(&Job::DeckCommand(Ctl::StemMute(3))));
        assert!(Job::choices(Kind::Button, Layer::Normal).contains(&Job::DeckCommand(Ctl::StemDeck)));
        let mut m = Mapping::default();
        m.set(ctl("L.PLAY"), Layer::Normal, Job::DryWet);
        m.set(ctl("L.PLAY"), Layer::Shift, Job::ShiftKey);
        assert_eq!(m.len(), 0);
        // HV-054: the browser commands are X1 button jobs too, saved by name and carried out as
        // the keyboard's
        use crate::keyboard::Br;
        let del = Job::Command(Ctl::Browser(Br::Delete));
        assert!(Job::choices(Kind::Button, Layer::Shift).contains(&del));
        assert!(!Job::choices(Kind::Encoder, Layer::Normal).contains(&del));
        assert!(Job::choices(Kind::Button, Layer::Normal).contains(&Job::Command(Ctl::Favorite(11))));
        let mut m = Mapping::traktor_default();
        m.set(ctl("L.SYNC"), Layer::Shift, del);
        m.set(ctl("R.SYNC"), Layer::Shift, Job::Command(Ctl::Browser(Br::TreeDown)));
        let back = Mapping::parse(&m.to_text()).unwrap();
        assert_eq!(back.get(ctl("L.SYNC"), Layer::Shift), del);
        let e = engine();
        let mut mp = Mapper::with([0, 2], &X1Settings::default(), back);
        mp.input(Input::Button(Button::Shift, true), &e);
        assert_eq!(mp.input(Input::Button(Button::Transport(LEFT, Tb::Sync), true), &e), vec![Act::Key(Effect::Trigger(Ctl::Browser(Br::Delete), None))]);
        assert_eq!(mp.input(Input::Button(Button::Transport(RIGHT, Tb::Sync), true), &e), vec![Act::Key(Effect::Trigger(Ctl::Browser(Br::TreeDown), None))]);
        // one command on two controls of a layer is a clash, whichever half they are on
        let mut two = Mapping::traktor_default();
        two.set(ctl("L.SYNC"), Layer::Shift, del);
        two.set(ctl("R.SYNC"), Layer::Shift, del);
        assert!(two.clashes().iter().any(|c| matches!(c, Clash::Twice { job, .. } if *job == del)));
        // HV-020: the cue and grid commands act on the half's deck; TAP stays the Tap job
        use crate::keyboard::Gr;
        let lock = Job::DeckCommand(Ctl::Grid(Gr::Lock));
        let set = Job::DeckCommand(Ctl::Grid(Gr::SetMarker));
        let nudge = Job::DeckCommand(Ctl::MoveCueBwd);
        let shift_btn = Job::choices(Kind::Button, Layer::Shift);
        assert!(shift_btn.contains(&lock) && shift_btn.contains(&set) && shift_btn.contains(&nudge));
        assert!(!shift_btn.contains(&Job::DeckCommand(Ctl::Grid(Gr::Tap))));
        assert!(!lock.global());
        let mut m = Mapping::traktor_default();
        m.set(ctl("L.SYNC"), Layer::Shift, lock);
        m.set(ctl("R.SYNC"), Layer::Shift, set);
        m.set(ctl("R.CUE"), Layer::Shift, nudge);
        let back = Mapping::parse(&m.to_text()).unwrap();
        assert_eq!(back.get(ctl("L.SYNC"), Layer::Shift), lock);
        let mut mp = Mapper::with([0, 2], &X1Settings::default(), back);
        mp.input(Input::Button(Button::Shift, true), &e);
        assert_eq!(mp.input(Input::Button(Button::Transport(LEFT, Tb::Sync), true), &e), vec![Act::Key(Effect::Toggle(Ctl::Grid(Gr::Lock), Some(0)))]);
        assert_eq!(mp.input(Input::Button(Button::Transport(RIGHT, Tb::Sync), true), &e), vec![Act::Key(Effect::Trigger(Ctl::Grid(Gr::SetMarker), Some(2)))]);
        assert_eq!(mp.input(Input::Button(Button::Transport(RIGHT, Tb::Cue), true), &e), vec![Act::Key(Effect::Trigger(Ctl::MoveCueBwd, Some(2)))]);
    }

    #[test]
    fn mapping_saved_and_loaded_per_serial() {
        let dir = temp_dir("maps");
        let mut a = Mapping::traktor_default();
        a.set(ctl("L.SYNC"), Layer::Normal, Job::KeyLock);
        a.set(ctl("R.K2"), Layer::Shift, Job::DryWet);
        a.inherit(ctl("L.IN"), Layer::Hotcue);
        save_mapping_to(&dir, "KOQMMTS7", &a).unwrap();
        save_mapping_to(&dir, "MX0P8RO2", &Mapping::traktor_default()).unwrap();
        assert_eq!(load_mapping_from(&dir, "KOQMMTS7"), a);
        assert_eq!(load_mapping_from(&dir, "koqmmts7"), a);
        assert_eq!(load_mapping_from(&dir, "MX0P8RO2"), Mapping::traktor_default());
        // a unit never saved: Traktor's default
        assert_eq!(load_mapping_from(&dir, "OTHER123"), Mapping::traktor_default());
        // the inherited Hotcue entry falls back to Normal
        assert_eq!(a.get(ctl("L.IN"), Layer::Hotcue), Job::LoopIn);
        // a file that is not a mapping is not one; broken lines are skipped
        assert!(Mapping::parse("hello").is_none());
        let t = format!("{MAPPING_HEADER}\nL.PLAY\tnormal\tSync\nX.NOPE\tnormal\tPlay\nL.CUE\tweird\tPlay\nR.PLAY\tshift\tNo such job\n");
        let m = Mapping::parse(&t).unwrap();
        assert_eq!((m.len(), m.get(ctl("L.PLAY"), Layer::Normal)), (1, Job::Sync));
        // the preferences
        let mut s = X1Settings::default();
        s.shift_mode = LayerMode::Toggle;
        s.led_on = 80;
        s.led_off = 0;
        s.first = [0, 1];
        s.swap_units();
        s.set_calib("KOQMMTS7", [(0.05, 0.9); 8]);
        save_settings_to(&dir, &s).unwrap();
        let back = load_settings_from(&dir);
        assert_eq!(back.to_text(), s.to_text());
        assert_eq!(back.units, s.units);
        assert!((back.calib_of("KOQMMTS7")[3].1 - 0.9).abs() < 1e-4);
        assert_eq!(back.calib_of("MX0P8RO2"), CALIB_NONE);
        assert_eq!(load_settings_from(&temp_dir("none")), X1Settings::default());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn default_setups_choose_the_decks() {
        let mut s = X1Settings::default();
        assert_eq!(s.decks_for("KOQMMTS7", &[]), [0, 2]);
        assert_eq!(s.decks_for("mx0p8ro2", &[]), [1, 3]);
        assert_eq!(s.decks_for("OTHER", &[[0, 2]]), [1, 3]);
        // 1st X1 on A+B, 2nd on C+D
        s.first = PAIR_CHOICES[0];
        s.second = PAIR_CHOICES[1];
        assert_eq!((s.decks_for("KOQMMTS7", &[]), s.decks_for("MX0P8RO2", &[])), ([0, 1], [2, 3]));
        // Swap: the units change places; Restore: A+C, B+D
        s.swap_units();
        assert_eq!((s.decks_for("KOQMMTS7", &[]), s.decks_for("MX0P8RO2", &[])), ([2, 3], [0, 1]));
        s.restore_setups();
        assert_eq!((s.first, s.second), ([0, 2], [1, 3]));
    }

    #[test]
    fn learn_picks_the_control_and_layer() {
        let e = engine();
        let mut m = Mapper::new([0, 2]);
        // SHIFT still switches the layer while learning; SHIFT + SYNC picks SYNC's SHIFT job
        assert_eq!(m.learn_input(down(Button::Shift), &e), None);
        assert!(m.shift);
        let picked = m.learn_input(down(Button::Transport(LEFT, Tb::Sync)), &e);
        assert_eq!(picked, Some((ctl("L.SYNC"), Layer::Shift)));
        // nothing was carried out: SYNC is not held, and its release picks nothing
        assert_eq!(m.learn_input(up(Button::Transport(LEFT, Tb::Sync)), &e), None);
        assert_eq!(m.learn_input(up(Button::Shift), &e), None);
        assert!(!m.shift);
        // the user picks Key Lock for it: SHIFT + SYNC is now Key Lock
        let (c, l) = picked.unwrap();
        m.map.set(c, l, Job::KeyLock);
        m.input(down(Button::Shift), &e);
        assert_eq!(m.input(down(Button::Transport(LEFT, Tb::Sync)), &e), vec![Act::Key(Effect::Toggle(Ctl::KeyLock, Some(0)))]);
        m.input(up(Button::Shift), &e);
        // a knob and an encoder are picked by moving them; HOTCUE (toggle) learns the Hotcue layer
        assert_eq!(m.learn_input(Input::Knob(Knob::Fx(RIGHT, 2), 0.3), &e), Some((ctl("R.K3"), Layer::Normal)));
        assert_eq!(m.learn_input(Input::Encoder(Encoder::Loop(RIGHT), -1), &e), Some((ctl("R.LOOP"), Layer::Normal)));
        m.learn_input(down(Button::Hotcue), &e);
        m.learn_input(up(Button::Hotcue), &e);
        assert_eq!(m.learn_input(down(Button::Transport(RIGHT, Tb::Cue)), &e), Some((ctl("R.CUE"), Layer::Hotcue)));
        // a knob given a button job does nothing
        m.map.set(ctl("R.K1"), Layer::Normal, Job::Nothing);
        assert!(m.input(Input::Knob(Knob::Fx(RIGHT, 0), 0.5), &e).is_empty());
    }

    #[test]
    fn clashes_are_flagged() {
        let d = Mapping::traktor_default();
        assert!(d.clashes().is_empty(), "{:?}", d.clashes());
        // PLAY made a second CUE in Normal
        let mut m = d.clone();
        m.set(ctl("L.PLAY"), Layer::Normal, Job::Cue);
        let c = m.clashes();
        assert_eq!(c, vec![Clash::Twice { layer: Layer::Normal, job: Job::Cue, controls: vec![ctl("L.CUE"), ctl("L.PLAY")] }]);
        assert!(c[0].involves(ctl("L.PLAY"), Layer::Normal) && !c[0].involves(ctl("L.PLAY"), Layer::Shift));
        // the same job on the two halves is no clash (two decks); a global job is
        let mut m = d.clone();
        m.set(ctl("R.SYNC"), Layer::Shift, Job::Snap);
        assert_eq!(m.clashes().len(), 1);
        assert!(m.clashes()[0].text().contains("Snap on Left FX 2 and Right SYNC"), "{}", m.clashes()[0].text());
        // the Hotcue layer: SYNC given hotcue 1, which IN has; and a Normal job inherited counts
        let mut m = d.clone();
        m.set(ctl("L.SYNC"), Layer::Hotcue, Job::Hotcue(0));
        m.set(ctl("L.ON"), Layer::Normal, Job::FxButton(0));
        let c = m.clashes();
        assert!(c.contains(&Clash::Twice { layer: Layer::Hotcue, job: Job::Hotcue(0), controls: vec![ctl("L.IN"), ctl("L.SYNC")] }), "{c:?}");
        assert!(c.contains(&Clash::Twice { layer: Layer::Hotcue, job: Job::FxButton(0), controls: vec![ctl("L.ON"), ctl("L.B1")] }), "{c:?}");
        // a layer key mapped away
        let mut m = d.clone();
        m.set(ctl("SHIFT"), Layer::Normal, Job::Nothing);
        assert_eq!(m.clashes(), vec![Clash::NoKey(Job::ShiftKey)]);
        let mut m = d.clone();
        m.set(ctl("HOTCUE"), Layer::Normal, Job::Play);
        assert!(m.clashes().contains(&Clash::NoKey(Job::HotcueKey)));
        // ... and moved to another control: no clash, and that control is the layer key now
        m.set(ctl("L.LOOPPUSH"), Layer::Normal, Job::HotcueKey);
        m.set(ctl("HOTCUE"), Layer::Normal, Job::Nothing);
        assert!(m.clashes().is_empty(), "{:?}", m.clashes());
        let e = engine();
        let mut mp = Mapper::with([0, 2], &X1Settings::default(), m);
        mp.input(down(Button::LoopPush(LEFT)), &e);
        assert!(mp.hotcue);
        assert_eq!(led_frame(&mp, &e, 127, 13)[HOTCUE_LED], 13);
    }

    #[test]
    fn reset_to_traktor_default() {
        let e = engine();
        let mut m = Mapper::new([0, 2]);
        m.map.set(ctl("L.PLAY"), Layer::Normal, Job::Nothing);
        m.map.set(ctl("SHIFT"), Layer::Normal, Job::Nothing);
        assert!(m.input(down(Button::Transport(LEFT, Tb::Play)), &e).is_empty());
        m.map = Mapping::traktor_default();
        assert_eq!(m.input(down(Button::Transport(LEFT, Tb::Play)), &e), vec![Act::Key(Effect::Toggle(Ctl::PlayPause, Some(0)))]);
        m.input(down(Button::Shift), &e);
        assert!(m.shift);
    }

    #[test]
    fn traktor_settings_import() {
        let text = include_str!("../../../reference/parity/x1mk1-traktor-3.11.1-fixture.tsi");
        let imp = import_tsi(text);
        assert_eq!((imp.shift_mode, imp.hotcue_mode), (Some(LayerMode::Hold), Some(LayerMode::Toggle)));
        assert_eq!((imp.led_on, imp.led_off), (Some(100), Some(10)));
        assert_eq!((imp.first, imp.second), (Some([0, 2]), Some([1, 3])));
        let serials: Vec<&str> = imp.maps.iter().map(|(s, _)| s.as_str()).collect();
        assert_eq!(serials, vec!["KOQMMTS7", "MX0P8RO2"]);
        // control by control, both units' Traktor mappings are what Harvesta's default does
        let d = Mapping::traktor_default();
        for (serial, m) in &imp.maps {
            for c in all_controls() {
                for l in LAYERS {
                    assert_eq!(m.get(c, l), d.get(c, l), "{serial} {} {}", c.name(), l.name());
                }
            }
            assert_eq!(*m, d, "{serial}");
        }
        // what Harvesta can not do is listed: SHIFT + ON picks effects directly, the MIDI mode
        let notes = imp.notes.join("\n");
        assert!(notes.contains("KOQMMTS7: Left ON (SHIFT): Traktor command 362 (pick effect 1 directly)"), "{notes}");
        assert!(notes.contains("MX0P8RO2: Right ON (SHIFT)"), "{notes}");
        assert!(notes.contains("MIDI mode"), "{notes}");
        // and the preferences come in (the user's are the defaults)
        let mut s = X1Settings::default();
        s.shift_mode = LayerMode::Toggle;
        s.led_off = 50;
        s.units = [None, None];
        imp.apply_to(&mut s);
        assert_eq!(s, X1Settings::default());
        // a file without X1 entries changes nothing
        let empty = import_tsi("<NIXML></NIXML>");
        assert!(empty.maps.is_empty() && empty.shift_mode.is_none() && !empty.notes.is_empty());
        assert_eq!(base64_decode("TWFu").unwrap(), b"Man");
        assert_eq!(base64_decode("TWE=").unwrap(), b"Ma");
    }

    #[test]
    fn shift_sync_taps_and_shift_fx_picks_the_next_effect() {
        let mut e = engine();
        let mut m = Mapper::new([0, 2]);
        m.input(down(Button::Shift), &e);
        assert_eq!(m.input(down(Button::Transport(RIGHT, Tb::Sync)), &e), vec![Act::Deck(2, DeckAct::Tap)]);
        // TAP: the BPM after the fourth tap, a new count after a pause
        let mut taps = Vec::new();
        for i in 0..3 {
            assert_eq!(tap(&mut taps, 10.0 + i as f64 * 0.4, &mut e.decks[2]), None);
        }
        assert_eq!(tap(&mut taps, 11.2, &mut e.decks[2]), Some(150.0));
        let z = e.decks[2].grid_zone();
        assert!((e.decks[2].grid.zone_bpm(z) - 150.0).abs() < 0.01, "{}", e.decks[2].grid.zone_bpm(z));
        assert_eq!(tap(&mut taps, 20.0, &mut e.decks[2]), None);
        assert_eq!(taps, vec![20.0]);
        // SHIFT + FX button 2: the next effect in slot 2 (Group mode)
        e.fx.units[0].mode = FxMode::Group;
        let acts = m.input(down(Button::Fx(LEFT, 1)), &e);
        assert_eq!(acts, vec![Act::Fx(FxAct::NextEffect { unit: 0, slot: 1 })]);
        let before = e.fx.units[0].kinds[1];
        apply(&acts[0], &mut e);
        assert_eq!(Some(e.fx.units[0].kinds[1]), next_effect(&e.fx.presel, before));
        assert_ne!(e.fx.units[0].kinds[1], before);
        // Single mode: the effect itself
        e.fx.units[1].mode = FxMode::Single;
        let before = e.fx.units[1].kinds[0];
        for a in m.input(down(Button::Fx(RIGHT, 2)), &e) {
            apply(&a, &mut e);
        }
        assert_eq!(Some(e.fx.units[1].kinds[0]), next_effect(&e.fx.presel, before));
        // the list wraps; an effect not in it goes to the first
        use crate::fx::FxKind;
        let list = [FxKind::Delay, FxKind::Reverb];
        assert_eq!(next_effect(&list, FxKind::Reverb), Some(FxKind::Delay));
        assert_eq!(next_effect(&list, FxKind::Gater), Some(FxKind::Delay));
        assert_eq!(next_effect(&[], FxKind::Gater), None);
    }

    #[test]
    fn leds_follow_the_jobs_and_shift() {
        let mut e = engine();
        let mut m = Mapper::new([0, 2]);
        e.decks[0].toggle_keylock();
        // SHIFT layer: PLAY shows Key Lock (as Traktor's SHIFT + PLAY)
        m.shift = true;
        let f = led_frame(&m, &e, 127, 13);
        assert_eq!(f[transport_led(LEFT, Tb::Play)], 127);
        assert_eq!(f[transport_led(RIGHT, Tb::Play)], 13);
        // a remapped SYNC shows its new job
        m.shift = false;
        m.map.set(ctl("L.SYNC"), Layer::Normal, Job::KeyLock);
        assert_eq!(led_frame(&m, &e, 127, 13)[transport_led(LEFT, Tb::Sync)], 127);
    }

    #[test]
    fn knob_recalibration() {
        let mut e = engine();
        let mut m = Mapper::new([0, 2]);
        // a worn knob that only reaches 10-85 %
        m.start_recal();
        for v in [0.5, 0.1, 0.3, 0.85, 0.6] {
            m.input(Input::Knob(Knob::DryWet(LEFT), v), &e);
        }
        // a knob turned only a little keeps its calibration
        m.input(Input::Knob(Knob::Fx(LEFT, 0), 0.4), &e);
        m.input(Input::Knob(Knob::Fx(LEFT, 0), 0.6), &e);
        assert!(m.recalibrating().is_some());
        let c = m.finish_recal();
        assert_eq!(c[Knob::DryWet(LEFT).index()], (0.1, 0.85));
        assert_eq!(c[Knob::Fx(LEFT, 0).index()], (0.0, 1.0));
        assert!(m.recalibrating().is_none());
        // its ends now reach 0 and 100 %
        assert_eq!(m.calibrated(Knob::DryWet(LEFT), 0.85), 1.0);
        assert_eq!(m.calibrated(Knob::DryWet(LEFT), 0.1), 0.0);
        e.fx.units[0].dw = 1.0;
        let a = m.input(Input::Knob(Knob::DryWet(LEFT), 0.85), &e);
        assert_eq!(a, vec![Act::Fx(FxAct::Value { unit: 0, param: FxParam::DryWet, v: 1.0 })]);
        apply(&a[0], &mut e);
    }

    /// A unit thread on the fake bus with another serial (so the global requests of these tests
    /// never reach the other tests' unit).
    fn fake_unit(serial: &str) -> (Arc<Mutex<FakeState>>, Arc<Shared>, mpsc::Receiver<Msg>, std::thread::JoinHandle<()>) {
        let path = format!(r"\\?\usb#vid_17cc&pid_2305#sn-{}_____#{{612601db-4776-4127-bab5-d84b8644e530}}", serial.to_ascii_lowercase());
        let st = Arc::new(Mutex::new(FakeState { present: true, endless: true, path, ..Default::default() }));
        st.lock().unwrap().reads = vec![vec![buttons(&[], [0; 4])]];
        let shared = Arc::new(Shared::default());
        register(&shared);
        let (tx, rx) = mpsc::channel();
        let bus: Arc<dyn Bus> = Arc::new(FakeBus(st.clone()));
        let s = shared.clone();
        let scan = std::thread::spawn(move || run_scan(bus, s, tx, Arc::new(|| {}), Duration::from_millis(5)));
        (st, shared, rx, scan)
    }

    #[test]
    fn request_reconnect_reopens_the_unit() {
        let (st, shared, rx, scan) = fake_unit("RECONN01");
        let m = rx.recv_timeout(Duration::from_secs(30)).unwrap();
        assert!(matches!(m, Msg::Connected { ref serial, .. } if serial == "RECONN01"), "{m:?}");
        assert_eq!(st.lock().unwrap().opens, 1);
        // an unknown unit: nothing happens
        request_reconnect("NOSUCH99");
        assert!(rx.recv_timeout(Duration::from_millis(100)).is_err());
        request_reconnect("reconn01");
        assert_eq!(rx.recv_timeout(Duration::from_secs(30)).unwrap(), Msg::Lost { serial: "RECONN01".into() });
        assert_eq!(rx.recv_timeout(Duration::from_secs(30)).unwrap(), Msg::Connected { serial: "RECONN01".into(), decks: [0, 2] });
        assert_eq!(st.lock().unwrap().opens, 2);
        shared.stop.store(true, Ordering::Relaxed);
        scan.join().unwrap();
    }

    #[test]
    fn led_test_lights_everything_for_a_second() {
        let (st, shared, rx, scan) = fake_unit("LEDTEST1");
        rx.recv_timeout(Duration::from_secs(30)).unwrap();
        let normal = [5u8; NLEDS];
        shared.set_leds("LEDTEST1", normal);
        let wait_for = |what: &dyn Fn(&[[u8; NLEDS]]) -> bool, secs: u64| {
            let t0 = Instant::now();
            while !what(&st.lock().unwrap().leds) {
                assert!(t0.elapsed() < Duration::from_secs(secs), "timed out");
                std::thread::sleep(Duration::from_millis(2));
            }
            t0.elapsed()
        };
        wait_for(&|l| l.last() == Some(&normal), 30);
        let t0 = Instant::now();
        led_test("LEDTEST1");
        wait_for(&|l| l.last() == Some(&[127; NLEDS]), 30);
        // back to the normal frame after about a second
        wait_for(&|l| l.last() == Some(&normal), 30);
        // HV-227: the LOWER bound only (the lights stayed on for about a second); the upper window is the ignored gate below
        let took = t0.elapsed();
        assert!(took >= Duration::from_millis(900), "{took:?}");
        shared.stop.store(true, Ordering::Relaxed);
        scan.join().unwrap();
    }

    /// HV-227 candidate gate (alone, quiet machine): `cargo test --release --features asio,stems -- --ignored led_test_window --test-threads=1`.
    /// The LED test lasts about a second: the median of 3 runs is under 2.5 s.
    #[test]
    #[ignore = "perf-gate: median-of-3 under 2.5s LED probe"]
    fn led_test_window_median_of_three_under_2_5_s() {
        let mut secs: Vec<f64> = (0..3)
            .map(|_| {
                let (st, shared, rx, scan) = fake_unit("LEDTEST1");
                rx.recv_timeout(Duration::from_secs(30)).unwrap();
                let normal = [5u8; NLEDS];
                shared.set_leds("LEDTEST1", normal);
                let wait_for = |what: &dyn Fn(&[[u8; NLEDS]]) -> bool| {
                    let t0 = Instant::now();
                    while !what(&st.lock().unwrap().leds) {
                        assert!(t0.elapsed() < Duration::from_secs(30), "timed out");
                        std::thread::sleep(Duration::from_millis(2));
                    }
                };
                wait_for(&|l| l.last() == Some(&normal));
                let t0 = Instant::now();
                led_test("LEDTEST1");
                wait_for(&|l| l.last() == Some(&[127; NLEDS]));
                wait_for(&|l| l.last() == Some(&normal));
                let took = t0.elapsed().as_secs_f64();
                shared.stop.store(true, Ordering::Relaxed);
                scan.join().unwrap();
                took
            })
            .collect();
        secs.sort_by(|a, b| a.partial_cmp(b).unwrap());
        eprintln!("GATE led_test_window_s sorted: {:?} median {:?}", secs, secs[1]);
        assert!(secs[1] < 2.5, "median {:.2} s of {secs:.2?}", secs[1]);
    }

    // ---- self-recovery of a unit with no first report (7 Nov, rc.14)

    #[test]
    fn recovery_steps_and_texts() {
        assert_eq!((0..5).map(next_step).collect::<Vec<_>>(), vec![Step::Resend, Step::Reopen(1), Step::Reopen(2), Step::GiveUp, Step::GiveUp]);
        let r = Recovery::default();
        assert_eq!(r.log_line("MX0P8RO2", Step::Resend, Duration::from_millis(1500)), "MX0P8RO2: no report 1.5 s after connecting: start sequence sent again (this session: start resent 1×, reopened 0×)");
        let r = Recovery { resent: 1, steps: 1, ..r };
        assert_eq!(r.log_line("MX0P8RO2", Step::Reopen(1), Duration::from_millis(1500)), "MX0P8RO2: no report 1.5 s after the last recovery step: reopening the connection (1 of 2) (this session: start resent 1×, reopened 1×)");
        let r = Recovery { reopened: 2, steps: 3, ..r };
        assert!(r.log_line("MX0P8RO2", Step::GiveUp, Duration::from_millis(1500)).contains("recovery gave up, still reading"));
        // the status texts the pre-gig check reads
        let none = Recovery::default();
        assert_eq!(unit_text(&UnitState::Connected, &none), "connected, waiting for its first report");
        assert_eq!(unit_text(&UnitState::Reading, &none), "connected, driving its decks");
        let busy = Recovery { resent: 1, steps: 1, ..none };
        assert_eq!(unit_text(&UnitState::Connected, &busy), "connected, waiting for its first report (recovering: start resent 1×, reopened 0×)");
        let out = Recovery { resent: 1, reopened: 2, steps: 3, gave_up: true };
        assert_eq!(unit_text(&UnitState::Connected, &out), "connected, waiting for its first report (recovery gave up: start resent 1×, reopened 2×)");
        let done = Recovery { resent: 1, ..none };
        assert_eq!(unit_text(&UnitState::Reading, &done), "connected, driving its decks (recovered: start resent 1×, reopened 0×)");
    }

    /// A unit that gives no report after connecting, with a short first-report wait.
    fn silent_unit(serial: &str, wakes_on_restart: bool, wakes_at_open: usize) -> (Arc<Mutex<FakeState>>, Arc<Shared>, mpsc::Receiver<Msg>, std::thread::JoinHandle<()>) {
        let path = format!(r"\\?\usb#vid_17cc&pid_2305#sn-{}_____#{{612601db-4776-4127-bab5-d84b8644e530}}", serial.to_ascii_lowercase());
        let st = Arc::new(Mutex::new(FakeState { present: true, endless: true, path, silent: true, wakes_on_restart, wakes_at_open, ..Default::default() }));
        st.lock().unwrap().reads = vec![vec![buttons(&[], [0; 4])], vec![buttons(&[0], [0; 4])]];
        let shared = Arc::new(Shared::default());
        shared.first_wait_ms.store(40, Ordering::Relaxed);
        let (tx, rx) = mpsc::channel();
        let bus: Arc<dyn Bus> = Arc::new(FakeBus(st.clone()));
        let s = shared.clone();
        let scan = std::thread::spawn(move || run_scan(bus, s, tx, Arc::new(|| {}), Duration::from_millis(5)));
        (st, shared, rx, scan)
    }
    fn wait_until(what: &dyn Fn() -> bool) {
        let t0 = Instant::now();
        while !what() {
            assert!(t0.elapsed() < Duration::from_secs(30), "timed out");
            std::thread::sleep(Duration::from_millis(2));
        }
    }
    /// (start sequences sent again, opens)
    fn tries(st: &Mutex<FakeState>) -> (usize, usize) {
        let g = st.lock().unwrap();
        (g.restarts, g.opens)
    }
    fn reading(shared: &Shared) -> bool {
        shared.snapshot().first().is_some_and(|u| u.2 == UnitState::Reading)
    }
    fn play_down(serial: &str) -> Msg {
        Msg::Input { serial: serial.into(), input: Input::Button(Button::Transport(LEFT, Tb::Play), true) }
    }
    /// The messages until (and with) the first input.
    fn until_input(rx: &mpsc::Receiver<Msg>) -> Vec<Msg> {
        let mut out = Vec::new();
        while let Ok(m) = rx.recv_timeout(Duration::from_secs(5)) {
            let input = matches!(m, Msg::Input { .. });
            out.push(m);
            if input {
                break;
            }
        }
        out
    }

    #[test]
    fn no_first_report_sends_the_start_sequence_again() {
        let (st, shared, rx, scan) = silent_unit("SILENT01", true, 0);
        wait_until(&|| reading(&shared));
        let msgs = until_input(&rx);
        assert_eq!(msgs, vec![Msg::Connected { serial: "SILENT01".into(), decks: [0, 2] }, play_down("SILENT01")]);
        assert_eq!(tries(&st),(1, 1));
        let (_, _, state, r) = shared.report().remove(0);
        assert_eq!(r, Recovery { resent: 1, reopened: 0, steps: 0, gave_up: false });
        assert_eq!(unit_text(&state, &r), "connected, driving its decks (recovered: start resent 1×, reopened 0×)");
        shared.stop.store(true, Ordering::Relaxed);
        scan.join().unwrap();
    }

    #[test]
    fn no_report_after_the_start_sequence_reopens_the_unit() {
        let (st, shared, rx, scan) = silent_unit("SILENT02", false, 2);
        wait_until(&|| reading(&shared));
        let c = Msg::Connected { serial: "SILENT02".into(), decks: [0, 2] };
        let msgs = until_input(&rx);
        assert_eq!(msgs, vec![c.clone(), Msg::Lost { serial: "SILENT02".into() }, c, play_down("SILENT02")]);
        assert_eq!(tries(&st),(1, 2));
        assert_eq!(shared.report()[0].3, Recovery { resent: 1, reopened: 1, steps: 0, gave_up: false });
        shared.stop.store(true, Ordering::Relaxed);
        scan.join().unwrap();
    }

    #[test]
    fn recovery_gives_up_after_two_reopens_and_still_reads() {
        let (st, shared, rx, scan) = silent_unit("SILENT03", false, 0);
        wait_until(&|| shared.report().first().is_some_and(|u| u.3.gave_up));
        // no endless loop: nothing more is tried
        std::thread::sleep(Duration::from_millis(400));
        assert_eq!(tries(&st),(1, 3));
        let (_, _, state, r) = shared.report().remove(0);
        assert_eq!(state, UnitState::Connected);
        assert_eq!(r, Recovery { resent: 1, reopened: 2, steps: 3, gave_up: true });
        assert!(unit_text(&state, &r).contains(RECOVERY_GAVE_UP));
        // the unit reports at last (a button pressed): it drives its decks at once
        st.lock().unwrap().silent = false;
        wait_until(&|| reading(&shared));
        let msgs = until_input(&rx);
        assert_eq!(msgs.last(), Some(&play_down("SILENT03")));
        let (_, _, state, r) = shared.report().remove(0);
        assert_eq!(unit_text(&state, &r), "connected, driving its decks (recovered: start resent 1×, reopened 2×)");
        assert_eq!(st.lock().unwrap().opens, 3);
        shared.stop.store(true, Ordering::Relaxed);
        scan.join().unwrap();
    }

    #[test]
    fn units_found_together_open_one_after_the_other() {
        struct Two(Mutex<Vec<Instant>>);
        impl Bus for Two {
            fn paths(&self) -> Vec<String> {
                ["aaaaaaa1", "bbbbbbb2"].iter().map(|s| format!(r"\\?\usb#vid_17cc&pid_2305#sn-{s}_____#{{612601db-4776-4127-bab5-d84b8644e530}}")).collect()
            }
            fn open(&self, _: &str) -> Result<Box<dyn Link>, String> {
                self.0.lock().unwrap().push(Instant::now());
                Err("test".into())
            }
        }
        let bus = Arc::new(Two(Mutex::new(Vec::new())));
        let shared = Arc::new(Shared::default());
        let (tx, _rx) = mpsc::channel();
        let b: Arc<dyn Bus> = bus.clone();
        let s = shared.clone();
        // a scan every second, as in the app
        let scan = std::thread::spawn(move || run_scan(b, s, tx, Arc::new(|| {}), Duration::from_secs(1)));
        wait_until(&|| bus.0.lock().unwrap().len() >= 2);
        let t = bus.0.lock().unwrap().clone();
        // (together they would open within a millisecond or two; some slack for a busy machine)
        assert!(t[1] - t[0] >= STAGGER - Duration::from_millis(50), "{:?}", t[1] - t[0]);
        shared.stop.store(true, Ordering::Relaxed);
        scan.join().unwrap();
    }

    /// HV-156: on a Loop Deck half the eight bottom buttons are loops 1-8 in all four layers; SHIFT only changes quantised to instant.
    #[test]
    fn a_loop_deck_half_has_loops_one_to_eight_live_in_every_layer() {
        let mut e = engine();
        e.decks[2].loopdeck = true;
        let mut m = Mapper::new([0, 2]);
        for hotcue in [false, true] {
            if hotcue {
                m.input(down(Button::Hotcue), &e);
                m.input(up(Button::Hotcue), &e);
            }
            for shift in [false, true] {
                if shift {
                    m.input(down(Button::Shift), &e);
                }
                for (row, &t) in TRANSPORT.iter().enumerate() {
                    let b = Button::Transport(RIGHT, t);
                    let acts = m.input(down(b), &e);
                    assert_eq!(acts, vec![Act::Deck(2, DeckAct::LoopRow { row: row as u8, instant: shift })], "hotcue {hotcue} shift {shift} button {row}");
                    assert!(m.input(up(b), &e).is_empty(), "nothing on release");
                }
                if shift {
                    m.input(up(Button::Shift), &e);
                }
            }
        }
        // no hardware delete: SHIFT + a button in the HOTCUE layer is an instant play, never DeleteHotcue
        assert_eq!(m.layer(), Layer::Hotcue);
    }

    /// HV-156: the other half (a normal deck) keeps every job in every layer, with or without a Loop Deck beside it.
    #[test]
    fn the_half_beside_a_loop_deck_is_unchanged() {
        let plain = engine();
        let mut e = engine();
        e.decks[2].loopdeck = true;
        let (mut a, mut b) = (Mapper::new([0, 2]), Mapper::new([0, 2]));
        for hotcue in [false, true] {
            if hotcue {
                for m in [&mut a, &mut b] {
                    m.input(down(Button::Hotcue), &plain);
                    m.input(up(Button::Hotcue), &plain);
                }
            }
            for shift in [false, true] {
                if shift {
                    a.input(down(Button::Shift), &plain);
                    b.input(down(Button::Shift), &e);
                }
                for &t in TRANSPORT.iter() {
                    let x = Button::Transport(LEFT, t);
                    assert_eq!(a.input(down(x), &plain), b.input(down(x), &e), "hotcue {hotcue} shift {shift} {t:?}");
                    assert_eq!(a.input(up(x), &plain), b.input(up(x), &e));
                }
                // the half's other buttons too (FX, browse push)
                for x in [Button::FxOn(LEFT), Button::BrowsePush(LEFT), Button::LoopPush(LEFT), Button::Assign(LEFT, 0)] {
                    assert_eq!(a.input(down(x), &plain), b.input(down(x), &e));
                    assert_eq!(a.input(up(x), &plain), b.input(up(x), &e));
                }
                if shift {
                    a.input(up(Button::Shift), &plain);
                    b.input(up(Button::Shift), &e);
                }
            }
        }
    }

    /// HV-156: loop LEDs: off = empty, DIM = holds audio and is stopped, bright = playing, blinking with the beat = armed or recording.
    #[test]
    fn the_loop_leds_show_empty_stopped_playing_and_recording() {
        use crate::looprec::State;
        let mut e = engine();
        e.decks[2].loopdeck = true;
        let mut ld = crate::loopdeck::LoopDeck::new(44100.0);
        ld.lanes[1].rec.state = State::Ready;
        ld.lanes[1].rec.playing = false;
        ld.lanes[2].rec.state = State::Ready;
        ld.lanes[2].rec.playing = true;
        ld.lanes[3].rec.state = State::Recording;
        ld.lanes[4].rec.state = State::Armed;
        e.loopdecks[2] = Some(Box::new(ld));
        let m = Mapper::new([0, 2]);
        let (on, off) = (127u8, 13u8);
        let led = |row: usize| transport_led(RIGHT, TRANSPORT[row]);
        let dim = dim_level(on, off);
        assert!(off < dim && dim < on, "a third level between off and on: {dim}");
        for phase in [0.2, 0.7] {
            for l in [3, 4] {
                e.loopdecks[2].as_mut().unwrap().lanes[l].rec.rebase_to(phase);
            }
            let f = led_frame(&m, &e, on, off);
            assert_eq!(f[led(0)], off, "empty");
            assert_eq!(f[led(1)], dim, "holds audio, stopped");
            assert_eq!(f[led(2)], on, "playing");
            let blink = if phase < 0.5 { on } else { off };
            assert_eq!((f[led(3)], f[led(4)]), (blink, blink), "recording and armed blink with the beat (phase {phase})");
            assert_eq!(f[led(7)], off, "the other empty loops are dark");
        }
        // the half beside it (a normal deck) lights as before: CUE is lit on a stopped deck with a song
        let f = led_frame(&m, &e, on, off);
        assert_eq!(f[transport_led(LEFT, Tb::Cue)], on);
    }

    /// HV-156 (step 2): LOAD and the browse turn on a Loop Deck half go to the loop list; the other half and SHIFT + LOAD are as before.
    #[test]
    fn load_and_the_browse_turn_on_a_loop_deck_half_go_to_the_loop_list() {
        let mut e = engine();
        e.decks[2].loopdeck = true;
        let mut m = Mapper::new([0, 2]);
        assert_eq!(m.input(down(Button::BrowsePush(RIGHT)), &e), vec![Act::Deck(2, DeckAct::LoopLoad)]);
        m.input(up(Button::BrowsePush(RIGHT)), &e);
        assert_eq!(m.input(Input::Encoder(Encoder::Browse(RIGHT), 3), &e), vec![Act::Deck(2, DeckAct::LoopBrowse(3))]);
        assert_eq!(m.input(Input::Encoder(Encoder::Browse(RIGHT), -2), &e), vec![Act::Deck(2, DeckAct::LoopBrowse(-2))]);
        // the normal half: Load selected track, and the browser's list
        assert_eq!(m.input(down(Button::BrowsePush(LEFT)), &e), vec![Act::Key(Effect::Trigger(Ctl::LoadSelected, Some(0)))]);
        let acts = m.input(Input::Encoder(Encoder::Browse(LEFT), 2), &e);
        assert_eq!(acts, vec![Act::Key(Effect::Trigger(Ctl::ListDown, None)); 2]);
        // SHIFT + LOAD on the Loop Deck half stays Only Browser
        m.input(down(Button::Shift), &e);
        let acts = m.input(down(Button::BrowsePush(RIGHT)), &e);
        assert!(!acts.contains(&Act::Deck(2, DeckAct::LoopLoad)), "SHIFT + LOAD is not the loop pick: {acts:?}");
        assert!(!acts.is_empty(), "SHIFT + LOAD still does its job (Only Browser)");
    }

    /// HV-156 (step 2): the row a pick goes into: the touched row, else the first empty one, else row 1.
    #[test]
    fn the_pick_goes_to_the_touched_row_else_the_first_empty_row_else_row_one() {
        use crate::looprec::State;
        let mut e = engine();
        e.decks[2].loopdeck = true;
        assert_eq!(selected_row(None, &e, 2), 0, "no loops made yet: row 1");
        assert_eq!(selected_row(Some(5), &e, 2), 5, "a touched row wins");
        let mut ld = crate::loopdeck::LoopDeck::new(44100.0);
        ld.lanes[0].rec.state = State::Ready;
        ld.lanes[1].rec.state = State::Ready;
        e.loopdecks[2] = Some(Box::new(ld));
        assert_eq!(selected_row(None, &e, 2), 2, "the first empty row");
        for l in e.loopdecks[2].as_mut().unwrap().lanes.iter_mut() {
            l.rec.state = State::Ready;
        }
        assert_eq!(selected_row(None, &e, 2), 0, "every row holds a loop: row 1");
    }
}

/// Lock-free bridge that forwards X1 MK1 controller actions straight into `combine_engine::cmd_ring`.
pub fn push_x1_command(
    tx: &mut combine_engine::cmd_ring::CommandTx,
    seq: u64,
    ts_ns: u64,
    cmd: combine_api::ControllerCommand,
) -> Result<(), combine_api::EngineError> {
    tx.try_send(combine_api::CommandEnvelope::new(
        seq,
        combine_api::TimestampNs(ts_ns),
        combine_api::CommandSource::Controller,
        cmd,
    ))
}

#[cfg(test)]
mod x1_cmd_ring_tests {
    use super::*;
    use combine_api::{ControllerCommand, DeckId};

    #[test]
    fn x1_cmd_ring_bridge() {
        let (mut tx, mut rx) = combine_engine::cmd_ring::channel(16);
        push_x1_command(&mut tx, 1, 250, ControllerCommand::PlayToggle(DeckId::A)).unwrap();
        let mut eng = crate::engine::Engine::new(44100.0);
        eng.drain_cmd_ring(&mut rx);
        assert!(eng.decks[0].playing);
    }
}
