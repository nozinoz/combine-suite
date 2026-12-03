# Pattern Deck (HV-158): engine design note, 24 Nov 2026

Read-only. No code written, nothing built or run. For release 1.2. Inputs read: `patterndeck-requirements`, `patterndeck-design-draft` (specs, 24 Nov), the Pattern Deck study and the UI borrowing study; code `pattern.rs` and
`fx.rs` (Pattern Player) at `origin/v1.1-loopdeck-sync` 67954de2, the Loop Deck code on the same branch (`loopdeck.rs`, `engine.rs` `render_loop_decks`, `rt.rs`); the clones
`C:\HvCapture\research\eurorack-src` (Mutable Instruments, commit f4cfa769, 2026-10-12) and `io-808-src` (e7444080, 2026-08-18). The Loop Deck FX routing note
(`loopdeck-fx-routing-2026-11-24.md`) is assumed as the way FX1/FX2 reach lanes; it is not built yet.

## 0. What exists today (Pattern Player)

- An FX-unit MODE (`FxMode::PatternPlayer`), not a deck. `PpCtl` (plain, Copy: selected sample, pattern, 16-step mask, volume, pitch, decay, ducking) is copied to the audio thread by the real-time link;
  `PpRt` is the audio-thread state: 2 voices (the sounding hit and one fading under the next hit, a 3 ms choke), a 16th counter, a ducking envelope. It plays ONE sound per unit (`sample`) and ducks the assigned decks.
- The kit: 8 mono CC0 WAVs by Michael Fischer (Kick, Clave, Snare, Clap, Closed Hat, Open Hat, Shaker, Ride), `include_bytes!`, decoded once off the audio thread into a `OnceLock<Kit>` (`pattern::load()`), read by the audio thread through `get()` which never waits.
- `FACTORY[sample][pattern]`: 8 factory patterns of 16 steps for each of the 8 sounds. These seed the Pattern Deck's 8 patterns for free.
- The step clock: `pos = (clock beat - start) * 4`, a step fires when `floor(pos)` changes; the first step after Play comes in at the next step. Per frame, from the effects' clock.
- It stays (user answer 12). The deck is added beside it.

## PART 1. The eight-lane step engine

### 1.1 Where it sits

The Pattern Deck is a deck channel like the Loop Deck: the deck gets a kind (today `decks[d].loopdeck` is a bool; it becomes `loopdeck | patterndeck` or a small `DeckKind` enum), the engine holds
`patterndecks[i]: Option<Box<PatternDeck>>` handed over whole by the UI thread (as `Cmd::LoopDeck(i, Option<Box<LoopDeck>>)` does), and a `render_pattern_decks` beside `render_loop_decks` writes the deck's block into
`deck_buf[i]`. From there it passes the deck's channel strip (EQ, filter, fader, crossfader, headphone cue) like any deck, so volume, EQ and the master meters need nothing new.
`sounds()` and the idle rule treat it as a Loop Deck (never idle skipped).

### 1.2 State

All fixed size, no allocation after construction (made on the UI thread).

- **Pattern bank**, copied whole into the audio state: 8 patterns x 8 lanes x two `u32` (step on-bits, fill-only bits; bit n = step n, 32 steps) = 512 bytes. A step is on or off only (answer 7); a fill-only step is "on, plays only in a fill bar" (answer 5).
- **Lane settings** (8): sound (an index into the kit, or a user-sample slot), volume, mute, solo, tune (semitones), decay, sample start, sample end (fractions of the sample, non-destructive), FX1/FX2 flags, choke mask (lanes whose hit cuts this lane). Kept per deck, shared by the 8 patterns (a pattern is steps only; the sound belongs to the lane).
- **Deck settings**: length 16 or 32, swing (one amount), current pattern, queued pattern, fill-next flag, auto fill (off/2/4/8/16), record on/off, play/stop, kit.
- **Voices**: two per lane (the sounding one, one fading), so 16 in all, as the Pattern Player does per sound.

### 1.3 The clock and the step counter

- Same timeline as a Loop Deck (HV-156 sync): the per-frame beat `beats[n] = beat0 + beat_inc * n` of the block. **Beat Sync** (default): steps lock to the Master Clock's absolute beat, a step is a 16th: `step = floor(beat * 4)`, a pattern is one bar (16) or two (32).
  **Tempo Sync**: the deck follows the tempo and its own phase: its origin = the clock beat at Play, so step 1 is where the user pressed. **SYNC off**: the deck runs on its own beat counter at the tempo the clock had when SYNC went off (no new control; the mode switch keeps the position, as a loop does).
- **Sample-exact** by the same rule as the Loop Deck's queued starts: the check is per frame, with the frame's own beat, so a step fires on the first frame at or after its boundary (under one frame late).
- **Swing**: one amount, in the 16th pairs. The even step starts on the grid, the odd step starts later by `swing x 1/4` of a pair (0 = straight; the top of the range puts the odd 16th at 75 % of the pair, the usual 50 to 75 % scale). Only the boundary moves; the step counter stays the clock's, so nothing drifts and the swing changes smoothly while playing. A tempo or sync jump (more than one step in a frame) re-syncs without a burst: no hits fired for the steps jumped over.
- **Bar-quantised pattern switch** (answer 2): `queued_pattern` is taken at the next bar start (step 0 of the bar, for 32 steps the start of the 2-bar cycle). One slot, a second request replaces the first, a request for the current pattern cancels. For 32 steps the wait for the cycle end can be a whole 2 bars: say so on screen, or switch at any bar and take the page by the bar's parity. To confirm with the user.
- **Fill** (answers 4 and 5): FILL arms `fill_next`; at the next bar start the bar plays with the fill-only steps included, then `fill_next` clears. **Auto fill every N bars**: a fill bar is every bar where `(bar + 1) % N == 0`, with `bar = floor(beat / 4)` of the clock: no counter to keep, it survives seeks and sync jumps, and FILL pressed during an auto-fill bar changes nothing. Regular steps keep playing in a fill bar (the fill is additive): assumption, not asked. Fill-only steps are silent in all other bars.
- **Play/stop**: queued to the next bar, SHIFT = at once (as the Loop Deck rows are on the beat / instant): assumption, not asked.

### 1.4 The lanes' sound

Per lane, per frame (the Pattern Player's voice code, widened): read the sample with linear interpolation at `rate = 2^(tune/12) x sample_rate / out_rate`, between `start` and `end` (a 2 ms ramp at each edge, as the Loop Deck trim uses 8 ms ramps; the stored sample is never touched), the decay envelope as `pattern.rs` has it (full level to half, then a fade at `len`), volume squared as today. Output is mono and goes to the lane's bus.

- **Choke** (answer 11): a hit on lane A fades every voice of the lanes in A's choke list over 3 ms (`CHOKE_SECS` exists). Default kit: Closed Hat cuts Open Hat. A choke mask per lane (8 bits) is the general form; the screen offers "cut by" as one pick.
- **Mute / solo**: a lane gain with a 5 ms ramp (the click found in the Loop Deck review applies here too); solo saves the mute flags and restores them, one rule with the Loop Deck's solo.
- **Live hits** (answers 8 to 10): `Hit { lane }` arrives through the link. With QUANT on the hit sounds at the nearest step: a hit up to half a step after a step plays at once (it cannot be earlier) and is recorded in that step; a hit before the next step waits for it (up to half a step: 62 ms at 120 BPM, the cost of snapping). With QUANT off it sounds at once. **Recording always lands on a step**, snapped or free: a step is on or off and has no micro-timing, so "free" changes only when the hit is heard. The record switch writes the step on (adds only, never erases; erasing is on the screen). The audio thread writes the step in its own bank and sends one event back (lane, pattern, step) so the screen copy follows: no lock. Open question for the user: is "free" meant to be heard free and recorded on the nearest step?
- **FX1/FX2 per lane**: the same per-lane flags and buses as the Loop Deck FX note (dry, FX1 only, FX2 only, both; deck buttons = set-all and an indicator; flags are the truth). The bus code is shared (section 1.7).
- **0 audio-thread allocations**: the voices, buses and bank are fixed arrays; the kit samples are `&'static` (the shipped kit) or `Box<Sample>` slots handed in through the link (a user sample: decoded and capped off the audio thread, the old one handed back to be freed there, as `LoopLoad.retired` does for loops).
- **CPU**: 16 voices x about 10 operations per frame = under 8 Mflop/s, below 0.3 % of one core; the per-lane FX buses are the real cost (see the FX note).

### 1.5 Sound sources per lane

`Sound::Kit(i)` (the shipped 808 samples), `Sound::User(slot)` (the user's own file, decoded off the thread into a mono one-shot, capped at 10 s: 1.9 MB mono at 48 kHz, 15 MB for 8 lanes; the file is read, copied into Harvesta's data folder, never changed or moved), later `Sound::Voice(model)` (Part 2). A lane that is empty plays nothing.

### 1.6 Storage

A pattern store like the loop store: one folder per deck setup (`deck.json`: the bank, lane settings, deck settings, the kit, sample file names; `lane<n>.wav` copies of user samples), written on a worker thread, versioned like the loop manifests (an unknown major is listed, never half read). The deck remembers its last pattern (assumed in the requirements). Trims-style optional fields keep older files readable.

### 1.7 What can be SHARED with the Loop Deck

| Piece | Shared how | Size of the shared work |
|---|---|---|
| Deck kind, channel strip, `deck_buf`, `sounds()` and idle rule | generalise the `loopdeck` bool | S |
| Clock and sync (timeline, Beat/Tempo/off, mode switch) | a function both call (`lane_timeline` is Loop Deck specific today; the per-frame beat comes from the same `beat0/beat_inc`) | S to M |
| Per-lane FX buses and the FX1/FX2 set-all look | one `LaneBuses` module used by both (build it once, for the Loop Deck first) | M for the module (in the FX note); S more for the Pattern Deck |
| Lane ops and mirroring (`LaneOp`-style ops, a synced state copy) | same pattern: a `PdOp` enum, a small mirrored view | M |
| Sizes and dims (`LoopSize`, `row_heights`) | the Loop Deck code has four sizes (Small, Medium, Large, ExtraLarge taking the slot below); the Pattern Deck requirement has three (Mini, Small, Large). Reuse the enum with a three-size subset or a `PatternSize`; the draw code is separate. A difference to settle with the Loop Deck's final sizes | S |
| Header widgets, dials, `deck_btn`, the muted accent, lane strips | reuse `deck_btn` and the dial drawing; new: step cell, step row, pad | M for the new widgets |
| Solo with restore, ramps on mute/start/stop | one implementation | S |
| Delete / undo | no undo history for a pattern in the requirements; "clear lane" and "clear pattern" with one undo level (the deck's own pattern copy) | S |
| Store | same style as `loop_store` (folder, JSON, worker thread, 2 GB-style limit not needed) | S to M |

### 1.8 Size per piece (calls = tool calls of a DEV, rough; hours of a DEV day in brackets)

| Piece | Size | Calls | Notes |
|---|---|---|---|
| Engine core: bank, step clock, swing, bar switch, fill/auto fill, play/stop | M | 35 to 50 | tests: step positions, swing, switch at the bar, fill bar, auto fill, jump re-sync |
| Lane voices: sample playback, tune/decay/start/end, choke, mute/solo, mixing | M | 30 to 40 | extends `pattern.rs` voice code |
| Live hits and recording (snap, events back to the screen) | M | 25 to 35 | the part with the most open questions |
| Link, ops, mirror, deck kind, `render_pattern_decks`, sync modes | M | 30 to 40 | follows the Loop Deck's pattern |
| FX per lane (needs the shared buses) | S here, M once | 10 here | counted in the FX note |
| User samples (decode, cap, copy, waveform, start/end) | M | 25 to 35 | |
| Store (bank, lanes, samples) | M | 20 to 30 | |
| UI: header, step grid, lane strips, pads, tuning panel, three sizes | L | 80 to 120 | the biggest piece, as for the Loop Deck |
| X1 mapping (approved table in the design draft: press = play, HOTCUE layer = cue while held, SHIFT = mute) and LEDs | M | 20 to 30 | includes the held-cue voice |
| Tests, soak, bench with FX | M | 25 to 35 | |
| **Total** | **L (a large feature)** | **about 300 to 430 calls, roughly 8 to 12 DEV days** | a Loop-Deck-sized job |

### 1.9 Risks and open points

1. Live hit semantics and recording (section 1.4): a user decision.
2. The 32-step bar switch (section 1.3).
3. X1 buttons: APPROVED by the user on 24 Nov (design draft section 4): the eight bottom buttons play the sound on a press; with the HOTCUE layer (the X1's own toggle or hold setting) a button is a cue, sounding only while held, starting at once with no snap and cutting on release; with SHIFT the same buttons mute or unmute lanes 1-8. The engine therefore needs a per-lane momentary "cue" voice (gate on press, off on release, no quantise) beside the step-grid voices, and the mute flag per lane toggled from the X1. Still open: whether a normal press snaps to QUANT (the draft says QUANT decides).
4. Swing range and shape (50 to 75 % assumed).
5. Pattern Player and Pattern Deck on one machine: the kit is shared (`OnceLock`), their states are separate; ducking exists only in the Player (the deck does not duck other decks unless asked).
6. User sample size cap (10 s assumed) and the format check (sample rates, bit depths, mono fold of stereo).
7. The per-lane FX needs the Loop Deck's bus work first; without it the Pattern Deck has deck-level FX only (the strip's assign boxes already work).
8. The Loop Deck has four sizes in code and the Pattern Deck three in the requirement: to settle once with the final Loop Deck layout.

## PART 2. The cost of a generated kit

### 2.1 Sources and declared licences (facts only)

| Source | What | Declared licence |
|---|---|---|
| Mutable Instruments Plaits (`eurorack-src`, `plaits/dsp/drums`, commit f4cfa769) | five drum models: `analog_bass_drum.h`, `synthetic_bass_drum.h`, `analog_snare_drum.h`, `synthetic_snare_drum.h`, `hi_hat.h` (about 1,100 lines of C++ in all, 34 KB) | each of the five headers, `sine_oscillator.h`, `oscillator.h` and `hi_hat_engine.cc` carries the MIT permission text, "Copyright 2016 Emilie Gillet". The repository README states: code (STM32F projects) MIT, code (AVR projects) GPL 3.0 |
| `stmlib` (the support library Plaits includes: filters, random, units, parameter interpolation) | a git submodule (`pichenettes/stmlib`); **the folder in the clone is empty**, so its licence text was not read | not read |
| io-808 (`io-808-src`, e7444080) | ten voice files in `src/synth/drumModules` (about 18 KB of JS) on `src/synth/basics` and `effects` (about 10 KB) | MIT (`LICENSE.md`: "Copyright (c) 2016 Vincent Riemer"; `package.json` "license": "MIT") |
| The shipped kit | the eight Fischer TR-808 samples | CC0 1.0 (`pattern.rs` credit line) |

### 2.2 What each source gives

- **Plaits** has the most-played voices: analog bass drum (the 808 circuit model: pulse, one-pole filters, diode, a resonator, attack and self FM), synthetic bass drum (+ click and attack noise), analog snare (five modes: sine oscillators and resonators, noise filter, "snappy" control), synthetic snare, hi-hat (square-noise or ring-mod metallic source, two variants). Controls: tone, decay ("morph"), snappy / harmonics, accent. **No** clap, toms, cowbell, rim, clave, cymbal, shaker.
- **io-808** has what Plaits lacks: maracas/handclap, cowbell, three toms/congas, clave/rimshot, cymbal, plus its own kick, snare and hats. The voices are small graphs of oscillators, filters, gains, envelopes and a soft clipper. Its parameters are few (level, tone, decay).

### 2.3 Porting cost (writing, estimated from the source)

- Plaits: the five models are about 1,100 lines of C++ to Rust, M. They depend on `stmlib` (Svf filter, random, SemitonesToRatio lookup, ParameterInterpolator, SoftClip) which is not in the clone: it has to be fetched or its few pieces rewritten (about 200 lines). Plaits runs at a fixed 48 kHz (`kSampleRate = 48000`) in blocks of 12 samples; the pulse and decay times are written as `seconds x kSampleRate`, so a port takes the real sample rate (or renders at 48 kHz and resamples). Lookup tables (sine, the units table) are generated at start instead of read from `resources.cc`.
- io-808: ten files, about 650 lines of JS plus the basics, to Rust voices on our own oscillator, biquad and envelope code: M. Web Audio oscillators are band limited: the square bank used by hats and cymbal needs polyBLEP or an oversampled render to avoid aliasing at 6 to 10 kHz.
- Total for the full set: **M to L (about 80 to 130 calls)** for both ports with the bench; **M (about 50 to 70 calls)** if the first step is Plaits' kick/snare/hat and four io-808 voices.

### 2.4 CPU per voice (estimate from the operations read; not measured)

Per output sample, floating-point operations while the voice sounds (a voice that has decayed below a threshold is not run):

| Voice | Main parts | About flops per sample | At 48 kHz, one voice sounding |
|---|---|---|---|
| Plaits analog bass drum | pulse generator, 2 one-pole, diode, resonator, FM | 50 to 70 | 3 Mflop/s, about 0.1 % of a core |
| Plaits synthetic bass drum | + click filter, attack noise | 70 to 100 | 0.15 % |
| Plaits analog snare | 5 resonators + 5 sine oscillators + noise filter | 120 to 160 | 0.3 % |
| Plaits synthetic snare | oscillator, filter, noise | 70 to 100 | 0.15 % |
| Plaits hi-hat (square noise) | 6 phase accumulators, filters, VCA | 50 to 80 | 0.15 % |
| Plaits hi-hat (ring mod) | 6 band-limited oscillators, products | 110 to 150 | 0.3 % |
| io-808 kick / toms / cowbell | 1 to 2 oscillators, 1 filter, 2 to 3 VCA, 2 envelopes | 30 to 50 | 0.1 % |
| io-808 snare / clave / handclap | 2 to 3 oscillators or noise, 1 to 4 filters | 50 to 80 | 0.15 % |
| io-808 cymbal and hats | 6 square oscillators, 2 to 5 filters | 90 to 140 | 0.3 % |

Eight lanes all sounding, worst case: about 1 to 2 % of one core. The Yoga's slower core: perhaps twice that. Not significant against the decks, the key lock and the effects; the lane FX buses cost more.

**Three ways to use a voice** (the choice changes the cost, not the sound):
1. **Live voice** (DSP on the audio thread): needs a fixed-size voice enum; tune and decay live; the cost above while sounding.
2. **Baked on change**: the voice is rendered off the audio thread into a sample whenever tune or decay change (debounced, about 50 ms): one second of a drum at 48 kHz is about 7 Mflop, a few ms, so it is instant. The audio thread only plays a sample as today: **0 DSP cost, one playback path, same tests**, and the same rendered sample can be saved and bench-compared. Cannot vary per hit (no accent per step in the requirements, so nothing is lost).
3. **Baked once into assets**: the generated kit is rendered offline at build and shipped like the Fischer kit: no DSP code in the app at all, fixed tune/decay (the lane's tune and decay still act as sample tune and the envelope).

### 2.5 Offline listening bench plan (nothing on the audio device, no network)

1. A throwaway worktree and a test binary (the build-slot wrapper, as every build), Rust ports of the candidate voices, nothing in main. Python is not needed.
2. Render each candidate voice to 24-bit WAV at 48 kHz, 1.5 s: tune {-12, -6, 0, +6, +12 semitones} x decay {0.2, 0.5, 0.8}; for the snare also snappy {0, 0.5, 1}; for hats tone and decay; for io-808 level 1 with tone and decay at three steps each.
3. For the same voices the shipped Fischer sample, level-matched by RMS over the first 200 ms, as the reference.
4. Measure, with a script written to the scratch folder: peak and RMS, time to -60 dB (the tail), spectral centroid, energy above 18 kHz (aliasing), a click check at the start (first 2 ms), and render time per second of audio on the mini PC and on the Yoga (CPU per voice, run through the build slot wrapper).
5. A pattern render per candidate kit: the same 4-bar pattern (kick on the beats, snare on 2 and 4, closed hats on 16ths with an open hat on the offbeats, clap, ride), at 120 BPM, one WAV per kit: shipped 808, Plaits+io-808 mix, io-808 only.
6. The user listens to a numbered, randomised A/B/X sheet per voice (the shipped sample is the labelled reference) and names a pick per voice. Results are written into the planning repo; nothing is final before the user has listened (design draft section 3.3).
7. Size: the ports for the bench are most of Part 2's cost (50 to 70 calls); the bench itself S (15 to 20 calls).

### 2.6 Recommendation: which sound source(s)

1. **Keep the shipped Fischer 808 samples as the default kit.** They exist, cost no CPU, are known, and each lane already has the right sound (the eight lanes are the Pattern Player's eight sounds).
2. **Generated second kit: a mix, baked (way 2), chosen per voice after the bench.** Plaits for kick (analog bass drum), snare (analog snare, with snappy) and the hi-hats (square noise): these three carry the beat and Plaits gives them continuous tone and decay without sample artifacts. io-808 for what Plaits does not have: clap/maracas, cowbell, toms/congas, clave/rim, cymbal. Why a mix: the two sources cover different voices, so neither alone fills eight lanes. Why baked: it removes the audio-thread DSP, the second voice path and the aliasing risk, and a render is a sample the bench can compare directly.
3. **Order of work**: bench the three Plaits voices and the four io-808 voices first (the ports they need are the smallest useful set), then decide whether the rest of the ports are worth doing.
4. **No new sample library** until the user names one (design draft); the lanes already accept the user's own samples, which is the "mix of sounds" the user can extend himself.
5. Before any port: fetch `stmlib` (an empty submodule here) or confirm which of its pieces the five models use, and read its licence text; the rest of Part 2 stands on that.
