# Pattern Deck (HV-158): engine design note v2, 25 Nov 2026 (DEV4, desk only)

No code, no cargo, no executable run, nothing touches the candidate. For release 1.2. This note replaces `research/patterndeck-engine-design-2026-11-24.md` as the build reference: it keeps that note's engine (its sections 1.1 to 1.9 and Part 2 stand) and adds what was decided since (X1 mapping approved, normal press snaps by QUANT, Large rules shared with the Loop Deck) and the efficiency lines the 25 Nov budget work asked for.

Read first: `research/patterndeck-engine-design-2026-11-24.md`, `patterndeck-study-2026-11-24.md`, `patterndeck-ui-borrowing-2026-11-24.md`, `loopdeck-fx-routing-2026-11-24.md`, and the specs `patterndeck-requirements` and `patterndeck-design-draft` (24 Nov). Code references are at `origin/v1.1-candidate-stage` 7a6d7583 (int.58): file:line may move.

## 1. The sequencer clock: on the AUDIO thread, tied to the master clock and QUANT

**Where.** A `render_pattern_decks` beside `render_loop_decks` (`engine.rs:2146`), called from the same place in the mixer loop; the deck's block goes into `deck_buf[i]` and then through the ordinary channel strip (EQ, FX inserts, filter, fader, crossfader, headphone cue). The deck kind generalises the `loopdeck` flag; `sounds()` and the idle skip treat it like a Loop Deck. The engine holds `patterndecks[i]: Option<Box<PatternDeck>>`, handed over whole by the UI thread exactly as `Cmd::LoopDeck(i, Option<Box<LoopDeck>>)` is (`rt.rs:365`, handler `rt.rs:710`, which returns the old box to be freed on the UI thread).

**The clock.** The sequencer owns no clock and no thread. Each block it gets the block's beat timeline, the same one the Loop Deck lanes get (`lane_timeline` `engine.rs:2033`, `lane_timeline_inner` `engine.rs:2054`): `beat[n] = beat0 + beat_inc * n`, with `beat_inc` from the Master Clock (or the master deck) at that frame. A step is a 16th: `step = floor(beat * 4)`. Per block the engine computes the (usually zero or one) frame(s) at which `floor(beat * 4)` changes; between those frames it does nothing but mix the sounding voices. So the sequencer's cost per block is a handful of comparisons, not a per-frame loop over lanes.
- **Beat Sync** (default): steps lock to the master's absolute beat. **Tempo Sync**: the deck follows tempo, its step 1 is where PLAY was pressed (origin = beat at play). **SYNC off**: own beat counter at the tempo the clock had (same three modes and the same mode-switch rule as the Loop Deck, HV-156).
- **A master tempo change does NOT re-prime anything and cannot spike.** The step counter is a pure function of the clock's beat, so a tempo change only changes `beat_inc`: the next step boundary simply arrives sooner or later. There are no pre-rendered or pre-stretched buffers (a sound is a sample played at its own rate, a decay is in seconds, not beats), no look-ahead queue to flush, no grid to rebuild, no re-synchronisation burst. A jump of more than one step in one block (a seek, a sync jump) re-syncs the counter and fires no hits for the steps jumped over (so no burst of simultaneous voices). State this in the tests: change tempo 80 to 160 mid-pattern, the voice count and the block time stay inside the budget (section 7).
- **Sample-exact** by the Loop Deck's rule: a step fires on the first frame at or after its boundary (under one frame late). Swing moves only the odd step's boundary, never the counter.

**QUANT and live presses.** A press arrives through the real-time link as a `PdOp::Hit { lane, snap }`, resolved by the audio thread at the next block, so the hit is heard within one block of the press (10.7 ms at 512 frames and 48 kHz). With QUANT on (the user's setting; Strategy ruled that a normal X1 press snaps by QUANT): a hit at most half a step after a step boundary sounds at once, a hit before the next boundary is held in a one-slot-per-lane `pending` register and fires at that boundary (up to half a step: 62 ms at 120 BPM). With QUANT off it sounds at once. A HOTCUE-layer press (the lane CUE) never snaps (section 4). Recording (R on) writes the step the hit belongs to, adds only (the screen erases). The audio thread writes its own bank and sends one event back (lane, pattern, step) so the screen copy follows: no lock.

## 2. The 8 sounds and their voices

- **8 lanes**, each one sound: Kick, Clave, Snare, Clap, Closed Hat, Open Hat, Shaker, Ride (the shipped CC0 TR-808 samples by Michael Fischer; decoded once into `OnceLock<Kit>`, `pattern.rs:53`, read through `get()` which never waits, `pattern.rs:56`). A lane can later take a user sample (decoded off-thread, mono, capped at 10 s: 1.9 MB per lane at 48 kHz, 15 MB for 8) or a generated voice (Part 2 of the 24 Nov note).
- **Voices: 2 per lane = 16**, as the Pattern Player does per sound (`PpRt`, `pattern.rs:390`; its voice code `pattern.rs:408` onward is widened, not rewritten): the sounding voice and one fading under the next hit (3 ms choke, `CHOKE_SECS` `pattern.rs:382`, ramp `pattern.rs:467`).
- **Per voice, per frame**: linear-interpolated read at `2^(tune/12) * sample_rate / out_rate` between the lane's `start` and `end` (non-destructive, 2 ms ramps at the edges), the decay envelope as `pattern.rs` has it, volume squared as today, mono out to the lane's bus. Choke mask per lane (Closed Hat cuts Open Hat by default). Mute/solo = a lane gain with a 5 ms ramp (the click found in the Loop Deck review).
- **The cue (stab) voice**: the user's per-lane "play only while held". It is the same voice machinery with a `held` flag: press = the lane's voices fade out (3 ms) and a voice starts at once with no snap; release = the voice fades over 3 ms. No third voice is needed. If the sample ends before the release the lane is silent until release (to confirm, open question 3). The existing precedent for a held press with an unsent-press guard is the deck CUE stab (`transport.rs:277` `stab_unsent`, `transport.rs:286`): the release must never overtake its press on the way to the audio thread; the Pattern Deck keeps the same rule (a release in the same frame as its press waits one frame).
- **0 audio-thread allocations**: voices, buses and the bank are fixed arrays; kit samples are `&'static`; a user sample comes as a `Box<Sample>` made on the UI thread and the old one is handed back to be freed there (the `retired` pattern, `rt.rs:520`).

## 3. Pattern storage

- **In the engine**: 8 patterns x 8 lanes x two `u32` (on bits, fill-only bits; 32 steps) = 512 bytes, copied whole into the audio state; lane settings (sound, volume, mute, solo, tune, decay, start, end, FX flags, choke mask) about 50 bytes a lane; deck settings (length 16/32, swing, current and queued pattern, fill, auto fill, record, kit). Step edits travel as tiny `PdOp`s (`lane, pattern, step, on`), not whole banks; the whole bank travels only at load, boxed (above).
- **On disk**: one folder per deck setup like the loop store: `deck.json` (bank, lanes, deck settings, kit, sample names) plus `lane<n>.wav` copies of user samples, written on a worker thread, versioned (an unknown major is listed, never half read), the last pattern remembered. User samples are copied into Harvesta's data folder; the file is never moved or changed.
- **Factory seed**: `FACTORY[sample][pattern]` (`pattern.rs`) gives the 8 patterns for free.

## 4. The X1 mapping (approved 24 Nov; normal press snaps by QUANT, Strategy 24 Nov)

| Control | Unshifted | With SHIFT |
|---|---|---|
| Eight bottom buttons, HOTCUE layer off | PLAY sound 1-8 (the whole sound); snap follows QUANT | mute / unmute lane 1-8 |
| Eight bottom buttons, HOTCUE layer on | CUE sound 1-8: sounds only while held, starts at once (no snap), cuts on release | mute / unmute lane 1-8 |
| FX assign 1 / 2 | FX1 / FX2 for the whole deck (set-all, as on the Loop Deck) | unchanged |
Editing steps stays on screen (the X1 MK1 has no pads and only eight buttons per half). LEDs: lit = lane not muted, flash on the lane that just sounded (state comes back from the audio thread in the status the screen already receives). Where it goes in the code: the X1 events are `Button` (`x1.rs:87`) handled in the controller UI code (`ui_controller.rs`, jobs such as `FxAssign`); the Loop Deck's lane buttons are the model for how an event becomes an op (`rt.rs:335` `LaneOp`). I did not trace the X1 event path line by line for this note (a first step of the X1 piece below).

## 5. Sizes and the Large rules shared with the Loop Deck

- Three sizes (requirement): Mini (header, play/stop, pattern pick, a row of 16 step lamps), Small (default: the selected sound's 16 big step buttons, its tuning line, eight thin lane strips with mute and volume), Large (step row with page switch 1-16 / 17-32, eight lanes with mute, solo, volume and choke note, eight free-play pads, the sound tuning panel). The Loop Deck has four (`LoopSize`, `loopdeck.rs:239`; `row_heights`, `loopdeck.rs:583`): reuse the enum with a three-size subset or a `PatternSize`; the draw code is separate (to settle with the Loop Deck's final sizes).
- **Large rules shared with the Loop Deck**: a Large deck covers its partner deck slot: the partner keeps its track but cannot play; the engine refuses a start before any audio of the block (`covered`, `engine.rs:2322`; the command-handler refusal `rt.rs:598`; the screen's backstop and message `ui_loopdeck.rs:604-615`). The Pattern Deck uses the same flag and the same refusal, with its own words. Same rule for the loop-output share and for the mixer channel.

## 6. What is REUSED (file:line at 7a6d7583)

| Reused | From | Pattern Deck use |
|---|---|---|
| Whole-box hand-over and retire | `rt.rs:365`, `rt.rs:710`, `rt.rs:520` | deck, bank and user samples reach the audio thread without allocation |
| Block timeline, Beat/Tempo/off sync | `engine.rs:2033`, `engine.rs:2054`, `engine.rs:2146` | the clock (section 1) |
| Deck kind, channel strip, idle rule, covered | `loopdeck` flag, `engine.rs:2322` | section 1 and 5 |
| Lane array and mute/solo ramps | `loopdeck.rs:9` (`LANES` = 8), `loopdeck.rs:43` (`Lane`), `loopdeck.rs:94` (`LoopDeck`), `loopdeck.rs:212` (`tick`) | lane structure, solo-with-restore |
| Lane ops and mirrored view | `rt.rs:335` (`LaneOp`) | `PdOp` and a small mirrored copy |
| Per-lane FX buses (FX note, not built yet) | `loopdeck-fx-routing` sections 2 and 3; `fx.rs:3283` (`begin_block`) | build once for the Loop Deck first |
| Voice, kit, factory patterns, choke | `pattern.rs:53/56/241/382/390/408/467` | widened to 8 lanes |
| Held-press guard | `transport.rs:277`, `transport.rs:286` | the cue voice |
| Remix trigger quantisation | `remix.rs:209` (`trigger`) | one rule for "a press waits for the next step with QUANT" |
| Diagnostics | `cbmarks.rs` (8 marks, "loops" among them), `health.rs` `EventCap`, the `callback_marks` line | section 7 |
| Dials, `deck_btn`, lane strips, mesh cache | `ui_deck.rs`, `ui_loopdeck.rs`, HV-214's cached meshes (`wave.rs`) | the step grid is static: draw once, redraw on change |

## 7. EFFICIENCY LINE per part, and the CALLBACK BUDGET

**Why this section is first-class (25 Nov).** The callback marks (`callback_marks` health line: a callback past half its period, with where its time went; `cbmarks.rs`) and the budget work showed that the audio callback is the scarcest thing on the machine: with a stream open it is the busiest thread (2.7 to 4 % of a core at idle, int.58 gate). A new deck must not add to that at idle and must say what it adds when playing.

**Callback budget.** Period = frames / rate = 10.67 ms at 512 / 48 kHz (the mini PC's WASAPI case; ASIO at 256 is 5.3 ms; the budget is a fraction of the period, so it scales).
- **Pattern Deck with no lane sounding and not playing: 0 added** (idle deck skipped; no voice runs).
- **8 lanes all sounding, FX off: at most 1.0 % of the period** (107 us at 512 / 48 kHz) at the 99th percentile. **With FX1 + FX2 set-all on the deck: at most 3 %** of the period. The Loop Deck reference point: HV-156's 2 x 8 lane bench was 3.6 % of the period (FX note).
- **Per-voice cost, stated**: about 10 to 12 floating-point operations a frame while sounding (read, interpolate, envelope, gain, accumulate) = about 6 kflop per voice per 512-frame block = about 2 to 3 us. A voice that has decayed below -90 dB or reached its end is not run. 16 voices all sounding = about 40 us per block (0.4 % of the period); the budget is 2.5 times that. A lane with no voice costs a compare.
- **Per-callback allocation: 0.** Every buffer is a fixed array made at construction on the UI thread; user samples and banks are handed over boxed; nothing is formatted, pushed to a `Vec` or logged in the render path.
- **Master tempo change: no re-prime spike** (section 1): no buffers depend on tempo, so the block time before, during and after a tempo ramp is the same within noise.

**Tests planned from the start (not at the end):**
1. **Per-callback TIME-CEILING test**: a bench that renders 2,000 blocks at 512 / 48 kHz with 8 lanes on the densest pattern (a hit every 16th on every lane, tune and decay at the extremes, FX off and FX set-all), records each block's time and asserts the 99th percentile against the budget above, and that the slowest block stays under half the period (the line `callback_marks` writes at). It is wall-clock, so it is an `#[ignore]` test and part of tools/candidate-gate.ps1's unloaded-machine reading, never the normal suite (load flakes). A deterministic twin in the normal suite counts work instead of time: voice-frames processed per block never exceed lanes x 2 x frames, and a silent deck processes zero.
2. **0-allocation test**: the existing counting-allocator pattern (`keylock_tests.rs:395`, `fx.rs:4337`, the stream probe in `audioprobe.rs`) over 3,000 blocks including hits, mutes, pattern switches, a user-sample swap and a tempo ramp.
3. **Tempo-change test**: tempo 80 to 160 and back across a bar, steps fire at the right beats, no hits fired for jumped steps, voice count bounded.
4. **Step clock tests** (the 24 Nov list): positions, swing, bar switch, fill and auto fill, jump re-sync.
5. **Screen**: the step grid is drawn from cached meshes and redrawn only on change (HV-214); a playing deck keeps the busy tier (60/40 fps) for the moving lamp only, a stopped deck is the 1 fps still tick.

**Efficiency line per part** (CPU on the audio thread / memory / UI cost):

| Part | Audio thread | Memory | Screen |
|---|---|---|---|
| Step clock | a few compares per block | 0 | none |
| 16 voices | 0 idle; about 2-3 us per sounding voice per block; budget 1 % of period for all 8 lanes | voices 16 x about 64 B | none |
| Live hits and recording | one pending slot per lane; a bank write per recorded hit | none | none |
| Per-lane FX buses | shared with the Loop Deck: 0 when off; one deck's worth of FX per used bus combination (set-all = one group) | up to 4 bus instances | none |
| User samples | none (a sample is read like the kit) | up to 1.9 MB a lane, 15 MB for 8 | none |
| Store | none (worker thread) | none | none |
| Step grid and lanes UI | none | cached meshes (a few kB) | static; only the lit lamp changes; no continuous repaint beyond the busy tier |
| X1 mapping and LEDs | an op per press | none | none |

## 8. Sizes per step (a DEV's tool calls; roughly hours of one DEV day)

| # | Step | Size | Calls |
|---|---|---|---|
| 1 | Deck kind generalised, `render_pattern_decks`, hand-over, `covered` reuse, empty deck silent, 0-alloc test | M | 30 to 40 |
| 2 | Step clock, swing, Beat/Tempo/off sync, bar switch, fill/auto fill, tempo-change test | M | 35 to 50 |
| 3 | Lane voices (play, tune, decay, start/end, choke, mute/solo), time-ceiling and work-count tests | M | 30 to 40 |
| 4 | Live hits, QUANT snap, recording, cue (held) voice | M | 30 to 40 |
| 5 | Store and factory seed | M | 20 to 30 |
| 6 | Per-lane FX (needs the Loop Deck bus module first) | S here, M once | 10 here |
| 7 | UI: Small, Large, Mini; step grid; lane strips; pads; tuning | L | 80 to 120 |
| 8 | X1 mapping and LEDs (trace the event path first) | M | 20 to 30 |
| 9 | User samples | M | 25 to 35 |
| 10 | Soak, bench with FX, gate rows | M | 25 to 35 |
Total: a Loop-Deck-sized feature, about 300 to 430 calls. Steps 1 to 4 and 8 are the first playable slice (a deck that plays patterns and answers the X1).

## 9. Open questions for the user

1. A pattern switch for a 32-step deck: wait for the end of the 2-bar cycle (a long wait) or switch at any bar and take the page by parity?
2. Live hit with QUANT off: heard at once, recorded on the nearest step: is that what "free" means?
3. A cue (held) sound whose sample ends before the button is released: silence until release, or repeat? (Assumed: silence.)
4. Fill bars: regular steps keep playing and the fill-only steps are added (assumed). Play/stop: queued to the next bar, SHIFT = at once (assumed).
5. Swing range (50 to 75 % assumed) and the user-sample cap (10 s assumed).
6. Large covers its partner deck like the Loop Deck's Large: confirm.
7. Per-lane FX1/FX2 waits for the Loop Deck bus work: is deck-level FX enough for the first release of the Pattern Deck?

## 10. Not checked

Nothing built or run. CPU figures per voice are estimates from the operations in the Pattern Player code, not measurements; the 1 % / 3 % budget numbers are proposals for Strategy, to be replaced by the first bench. The X1 event path and the LED return path were not traced for this note. `cbmarks` has 8 marks, all used: the Pattern Deck needs one more or shares "loops" (decide at step 1).
