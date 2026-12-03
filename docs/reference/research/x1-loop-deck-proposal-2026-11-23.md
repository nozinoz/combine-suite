# X1 buttons for the Loop Deck (HV-156): read-only research, 23 Nov 2026

Read on origin/v1.1-integration (bb3ab60d) in a worktree; nothing built, no hardware, no sends. Line numbers are x1.rs on that tree.

## 1. What the code does today
- Each half has 8 bottom buttons, `Tb` In, Out, BeatBack, BeatFwd, Cue, Cup, Play, Sync (x1.rs:66-85; `Tb::hotcue()` gives slot 0-7 in that order). CONFIRMED.
- Layers `Layer::{Normal, Shift, Hotcue, HotcueShift}` (x1.rs:611). Default table (x1.rs:938-950): Hotcue layer = `Hotcue(i)`, HotcueShift layer = `DeleteHotcue(i)` (so today SHIFT in the hotcue layer DELETES the cue; it does not play anything).
- The HOTCUE key toggles the layer (`hotcue_mode` default Toggle, Hold optional, x1.rs:386-403, 1211-1252). The layer flag is one per unit (Mapper.hotcue), not per half: both halves of a unit switch together.
- A half drives engine deck `Mapper.decks[s]`. x1.rs has NO reference to the Loop Deck: a half whose deck is a Loop Deck acts on that (empty) deck: Play/Cue/Hotcue do nothing, hotcue LEDs stay dark. The Loop Deck is run only from the screen (ui_loopdeck.rs) through `Cmd::LaneOp` (rt.rs).
- LEDs (x1.rs:1575-1670): one brightness byte per LED, `led_frame` gives on or off per button from `job_lit` (the job in the active layer). Blinking exists in practice: Cup lights on beat phase < 0.5; BeatBack/Fwd mimic the Phase Meter. Only two levels (led_on / led_off from settings) today; a third (dim) level needs `led_frame` to return per-LED levels (small change).
- Mapping file: text, header `# Harvesta Kontrol X1 MK1 mapping v1`, lines `control<TAB>layer<TAB>jobname`; lines it does not understand are skipped (x1.rs:902-1000). New job names are backwards safe; old files still load.

## 2. Which code is where
- On integration already: loopdeck.rs (LANES = 4, each lane a full Loop Recorder), engine.rs (loopdecks[deck]), rt.rs (`LaneOp` Record/Play/Delete/UndoRedo/Size/Source/Level/Mute..., `LaneBufs`, `LaneLoad`), ui_loopdeck.rs.
- v1.1-loopdeck-finish adds on top (6 files, 281 insertions): engine.rs, rt.rs, ui_master.rs, ui_loop_list.rs, ui_loopdeck.rs, pregigfix.rs (LIST load, per-loop DEL fix, hand-over counting). x1.rs, midi.rs and ui_x1map.rs are identical on both: nothing for the X1 exists yet on either.
- Needed first, whichever way the X1 goes: LANES 4 -> 8 (the user's decision: 8 loop rows) in loopdeck.rs/engine.rs/rt.rs/ui; memory and CPU of 8 recorders per Loop Deck, two Loop Decks = 16 to be measured.

## 3. Proposal (user's design), per half whose deck is a Loop Deck
| X1 control | unshifted (HOTCUE layer on) | shifted (HOTCUE layer + SHIFT) | LED | replaces |
|---|---|---|---|---|
| bottom button 1-8 (In, Out, BeatBack, BeatFwd, Cue, Cup, Play, Sync) = loop 1-8 | start or stop loop n ON the master-clock beat (quantised) | play loop n INSTANTLY (stop if running) | off = empty; dim = has audio, stopped; bright = playing; blinking on the beat = armed or recording | Hotcue(n) / DeleteHotcue(n) on that half (nothing today, the deck is empty) |
| same buttons, Normal / Shift layers | unchanged (no-ops on a Loop Deck) | unchanged | as today | nothing |
| HOTCUE key | the existing toggle (or Hold) switches the half into the loop layer | - | HOTCUE LED as today | nothing; no new control |
| other controls of the half (FX, assign, encoders, browse, loop push, faders, knobs) | unchanged; the Loop encoder could later set the selected loop's size | | | |

## 4. How to build it, smallest first
(a) No new jobs: at dispatch time, when the half's deck is a Loop Deck, `Hotcue(n)` = loop n quantised start/stop and `DeleteHotcue(n)` = loop n instant play. No change to the mapping table, file format or tests that pin it; deleting a loop is then screen-only. (b) New jobs `LoopRow(n)` and `LoopRowNow(n)` in the Hotcue/HotcueShift layers of the table: cleaner, user-remappable, changes the default table (tests pinning it update) and adds job names to the file format (safe). Recommendation: (a), because the layer, the toggle and the file stay as they are.

## 5. Files I would change
x1.rs (dispatch `Job` handling ~1302, `job_lit` ~1649, `led_frame` for the dim level, tests), rt.rs (`LaneOp` for quantised toggle and instant play; check LoopRec for a quantised STOP, only the record start has the Armed state, looprec.rs:122), loopdeck.rs + engine.rs (LANES 8), ui_loopdeck.rs (8 rows), ui_x1map.rs (labels), the cheat sheet text.

## 6. Risks
Quantised stop may not exist in LoopRec (only quantised record start does). The hotcue layer is per unit: with a Loop Deck on one half and a normal deck on the other, both go into the layer (the other half's buttons become hotcues 1-8, as now), which fits but must be said on screen. Losing hardware Delete (a). 8 lanes x 2 decks CPU/memory on the Yoga; audio-thread allocations must stay 0 (existing tests). Tests that build a Mapper (x1.rs 36 tests, ui_controller.rs, rt.rs 2507) need a pass. Hold-mode hotcue.

## 7. Open questions for the user (3)
1. With (a), hardware DELETE of a loop is gone (screen only). OK, or keep a hardware delete (for example SHIFT + the Loop push)?
2. A half on a Loop Deck outside the HOTCUE layer: leave the buttons as today (dead), or make loops 1-8 live there too, so the HOTCUE key is not needed for a Loop Deck half?
3. LEDs: is "dim = has a loop, stopped" wanted (needs the third brightness level) or only on/off plus blink?

## 8. Final mapping after the user's answers (23 Nov; read-only, nothing built)
User, verbatim: "1. screen only. 2. make them live. 3. yes dim."

### a) Normal and Shift layers on a Loop Deck half today, and what changes
Today (x1.rs:942-949) every half has, on its 8 bottom buttons, Normal: LoopIn, LoopOut, BeatJumpBack, BeatJumpFwd, Cue, Cup, Play, Sync; Shift: TempoDown, TempoUp, BendDown, BendUp, JumpStart, NextCue, KeyLock, Tap; Hotcue layers: Hotcue(n) / DeleteHotcue(n). On a Loop Deck half these act on the Loop Deck's engine deck, which holds no song, so they do nothing useful: nothing is lost. The Loop Deck follows the Master Clock (lane timelines in engine.rs), so it has no tempo, bend, key lock or tap of its own.
Controls that change (only the 16 Normal/Shift entries and 16 Hotcue-layer entries of the 8 bottom buttons of the Loop Deck half, in all four layers): all 8 buttons become loop 1-8. This includes SYNC (button 8 = loop 8); SYNC and MASTER stay on screen: SET MASTER is the ASSIGN buttons' SHIFT job (x1.rs:930), not a bottom button, so it is untouched. Everything else keeps its job: SHIFT and HOTCUE keys, FX on/buttons, ASSIGN, browse encoder and push, loop encoder and push, faders, knobs.

### b) Quantised STOP in LoopRec (looprec.rs): there is none
`play_button()` (looprec.rs:485) toggles `playing` at once on a ready loop; a restart sets `needs_align` (it comes back in phase with the clock, it does not wait for a beat). Only the record start waits for a beat (State::Armed, :122). Smallest way: in LoopRec add `pending_play: Option<bool>` and `request_play(on, quantised)`: quantised stores the wish, and the per-sample/per-block tick (where `beat_now` advances) applies it when `floor(beat_now)` changes, then clears it; not quantised applies it at once (the `play_button` path). About 25-35 lines in looprec.rs, plus `LaneOp::PlayAt { on: bool, quant: bool }` in rt.rs (about 8 lines). Test (looprec.rs style, no audio device): a quantised stop mid-beat keeps `playing` until the beat boundary and then stops, a second request replaces the first, an instant request applies at once and cancels a pending one; a quantised start from stopped begins on the next beat in phase. No audio-thread allocation (an Option<bool>). Design point to confirm: a quantised START resumes at the loop's phase-aligned position on the next beat (as if it had never stopped), not from the loop's first frame.

### c) One half a Loop Deck, the other half a normal deck
Decided per half by `eng.loopdecks[deck].is_some()` at press time. The normal half keeps every job in every layer exactly as today (Normal transport, Shift tempo, HOTCUE layers = hotcues, SHIFT in the HOTCUE layer = delete hotcue). The Loop Deck half ignores the layer: loops 1-8 live in all four layers. The SHIFT and HOTCUE keys are per unit: SHIFT held for the normal half also makes the Loop half's presses instant; the HOTCUE key toggles only the normal half's layer. Both halves' LEDs follow their own jobs.

### d) Final table (Loop Deck half)
| control | any layer, unshifted | any layer, SHIFT held | LED | replaces |
|---|---|---|---|---|
| bottom 1-8 (IN, OUT, < BEAT, BEAT >, CUE, CUP, PLAY, SYNC) = loop 1-8 | start or stop loop n on the next Master Clock beat | play (or stop) loop n at once | off: empty; dim: holds audio, stopped; bright: playing; blinking on the beat: armed or recording | all 32 per-layer jobs of those buttons on a Loop Deck half |
| delete a loop | screen only | screen only | - | - |
| all other controls | unchanged | unchanged | as today | nothing |
LED third level: `led_frame` (x1.rs ~1660) gives on/off per LED; make it return per-LED levels: off = settings.led_off, bright = led_on, dim = off + (on - off) / 3 (editable constant); blink reuses the beat-phase rule of CUP (phase < 0.5).

### Files and tests
Files: looprec.rs (pending play), rt.rs (`LaneOp::PlayAt`), loopdeck.rs/engine.rs/ui_loopdeck.rs (LANES 4 -> 8 first), x1.rs (Job dispatch for a Loop Deck half, `job_lit` and `led_frame` with the dim level, the Hotcue/Shift jobs routed by `loopdecks[d]`), ui_x1map.rs (a note that these buttons are loops on a Loop Deck), the cheat-sheet text. The mapping file format and default table stay unchanged.
Tests: looprec.rs as in b); x1.rs with a Mapper over a Loop Deck engine: each of the 8 buttons in Normal, Shift, Hotcue, HotcueShift gives the right `LaneOp::PlayAt` (quant false only with SHIFT) and a normal-deck half beside it keeps its old jobs in all four layers; LED test: off, dim, bright, blink (phase 0.2 and 0.7) for empty, stopped, playing, recording lanes; the existing x1 and ui_controller tests that build a Mapper must still pass; full suite at the tip.

## 9. Loop browsing and naming (user request 23 Nov; read-only, nothing built)
User, verbatim: "On the X1, I want to be able to press the load on that particular loop deck and open the browse for the loops and be able to browse loops and select them with the load on the load encoder. I'd also like the loops to be in a playlist or found somewhere in the browser below, so I can go in there and click on them and rename them, because recorded loops often don't have names, and I want to be able to give them particular names so I can find them easier when I browse for them."

### What exists today (integration bb3ab60d; v1.1-loopdeck-finish for the LIST window)
- X1 LOAD = the BROWSE push (`Button::BrowsePush`, labelled "LOAD", x1.rs:593): Normal = `Load` (Ctl::LoadSelected for the half's deck d), SHIFT = Only Browser (x1.rs:935-936). The "load encoder" = the BROWSE turn: Normal = `Browse` (Ctl::ListDown/ListUp, the one browser list cursor, x1.rs:1336), SHIFT = Seek. Both are in every layer. This is the control the user means (one control, push + turn).
- Recorded loops: `loop_store.rs`, a folder per loop under `<data dir>\Loops` (`LoopStore::default_dir`, manifest + audio, 2 GB default limit, Harvesta data only; no music file is involved). `LoopInfo`: id, name, created_ms, beats, bpm, source, sample_rate, frames, bytes, error. Default name today "Loop N" (next number). Rename already exists: `LoopStore::rename` (rewrites the manifest's name, max 80 chars, atomic), used by the Recorded loops window (`ui_loop_list.rs`, click the name). The window has a pick mode `pick: Option<(deck, loop)>` (HV-156 (6), on the finish branch): the next Load goes into that loop of a Loop Deck. Loops are not in the library browser: `browser_logic.rs` has Views History, Playlists, Explorer, Archive, Link, RemixSets.

### (A) X1 loop browsing: proposal
- On a half whose deck is a Loop Deck, the LOAD push (Normal) opens loop browsing = the Recorded loops list in pick mode for the SELECTED row (the same window the on-screen LIST button opens); a second LOAD push on a highlighted loop loads it into that row (`ListAction::Load` -> `Cmd::LaneLoad`, fitted to the Master Clock as now). SHIFT + LOAD stays Only Browser. LOAD turn moves the highlight (Ctl::ListDown/Up routed to the open loop list instead of the track list while it is open); the window is closed by pressing LOAD on a loop (loaded) or by a second SHIFT+LOAD, or a timeout.
- Which row: the selected row (the loop row last touched by a button press or a click on screen), else the first empty row, else row 1. Row select on the X1 is not needed because the 8 bottom buttons are the loops: a press of button n (the user's rule: quantised start/stop) also makes row n the selected row. If wanted later, hold LOAD + button n to pick the target row without starting it (an open question, not needed for the first build).
- Screen while browsing: the Recorded loops window in pick mode with the title "Pick a loop for Loop Deck X, loop n" (exists), the highlighted row drawn, name, length (beats), BPM, key if known, date, source; a status line "turn LOAD to browse, push LOAD to load".

### (B) Loops in the main browser and rename: proposal
- A "Loops" entry in the library tree (a new `View::Loops` beside RemixSets), shown always, listing every stored loop: name, length (beats), BPM, key if known (not stored today; shown as blank until analysed, optional later), date, source. Click selects, double-click loads into the selected Loop Deck row (or the Loop Recorder); the right-click and F2 / click-on-name edits the name inline (the same `LoopStore::rename`). Drag to a Loop Deck row or a Remix Deck cell works as in the window (`LoopDrag`).
- The rename is kept in the loop's own manifest (the store, one place), so the Recorded loops window, the pick list, the X1 browse and the new tree all show the same name; there is no second copy. No music file is renamed or moved; loops are Harvesta data, and a rename touches only that loop's manifest file.
- Default name for an unnamed loop: now "Loop N". Proposed: "Loop 23 Nov 22:14 125 BPM" (local date and time, tempo), made when the loop is stored; names already stored keep their "Loop N". The number-based default can stay as the fallback for a loop without a tempo.

### Size, files, tests
- (A): M. Files: x1.rs (Load on a Loop Deck half opens pick mode; the encoder is routed while it is open), app.rs (route ListUp/Down and Load to the loop list while open, selected-row bookkeeping), ui_loop_list.rs (highlight cursor, keyboard/encoder steps), rt/engine untouched. Tests: a Mapper over a Loop Deck engine: LOAD push opens pick mode for the selected row (and the first empty row when none); encoder steps move the highlight and clamp at the ends; a second push sends `LaneLoad` into that row; a normal-deck half's LOAD is unchanged; the full suite.
- (B): M. Files: browser_logic.rs and ui_browser.rs (View::Loops, the list, inline rename), loop_store.rs (default name format, a `list` re-used), tests: the default name text and uniqueness; rename through the tree changes the manifest and is read back by the window; an empty or over-long name is refused as today; the tree lists without touching audio files.
- Together L only if built in one go; as two steps (A then B) each is M. Order: the Loop Deck 8 rows and the X1 mapping first, then A, then B.

### Questions for the user (3)
1. Should a loop carry a key (needs the key analysed from the recording) so the browser can show and sort by key, or is name, tempo and date enough for now?
2. When a loop is loaded from the X1 while that row is already playing, should it replace it at once, or wait for the next bar so the change is on the beat?
3. Default name "Loop 23 Nov 22:14 125 BPM": OK, or do you prefer a shorter form (for example "Loop 22:14 125")?

## 10. After the user's answers (23 Nov; read-only, nothing built)
User, verbatim: "1. add key and make the key highlight to match current playing track, same as other songs in the browser. 2. next bar. 3. full name is fine." (A) X1 loop browsing and (B) Loops in the library browser with inline rename approved as in section 9.

### 1) Key of a loop
- Detector: the shipped hybrid one, `keyhybrid::detect(data, sr) -> Option<u8>` (keyhybrid.rs:40; `track::detect_key` uses it and falls back to the older `keydetect::detect`; 75 % exact on 105 Carbon tracks, about 38 ms a track). It works on 96 frames of 16384 decimated samples and returns None for a clip under 2 x 16384 decimated samples (about 7.4 s at 4410 Hz). A 4-beat loop at 125 BPM is 7.7 s, so short loops return None from the hybrid and need the fallback or a loop of the clip repeated.
- When: once, when a loop is stored (the saver thread, `loop_store::keep`, never the audio thread, never a library-wide job): one clip of a few seconds, about 40 ms.
- Confidence (so no wrong key shows): the hybrid detector returns only the key. Add a scored variant `detect_scored -> Option<(u8, f64 best, f64 second)>` (the same cosine similarities it already computes against the 24 profiles; about 10 lines). Show the key only when best >= a floor AND best - second >= a margin AND the clip has enough tonal energy (not a drum-only or silent loop: total chroma energy above a floor) AND is 4 s or longer. The three numbers are set on a bench BEFORE the build: cut the 50 MUSDB18-HQ test songs into 4, 8 and 16 beat clips, compare with the full-song key, and pick the floor and margin where the shown keys are at least about 90 % correct (so coverage is traded for correctness; the unknown case shows "-"). Not guessed here.
- Show: Key column in the Loops list (new View::Loops), the pick window (ui_loop_list.rs) and the X1 pick screen; highlight = the existing browser rule exactly: `coll::key_highlighted(self.lib.prefs.key_highlight, k, r.ref_key)` with `ref_key` from the reference deck (`keymatch::reference_deck`), drawn in `widgets::key_color(k)` (ui_browser.rs:2333-2335); a loop row uses the same call with its key. The Loops view sorts by key like the song list.
- Storage: a "key" field (0-23, absent = unknown) and "key_conf" in the loop's manifest JSON (loop_store.rs `manifest_text`; `LoopInfo` gets `key: Option<u8>`). Old manifests have no field: they read as unknown and still load (the parser already skips unknown/absent fields; to be checked by a test with an old manifest). A rename rewrites the manifest with `Json::set`, so the key survives.
- Existing loops: unknown until the user chooses "Find keys" in the Loops view (a button, one-time, on demand, shows the number of loops and the estimated time first, off by default as for other heavy jobs; it writes the field per loop on a worker thread, music files untouched; loops are Harvesta data).

### 2) Loading into a row that is playing: next bar
- Loading into an empty or stopped row: at once (nothing to interrupt), as today (`Cmd::LaneLoad`, buffers made off the audio thread).
- Loading into a PLAYING row: keep the new buffers aside and swap at the next BAR of the Master Clock; the screen shows "loading at next bar" on that row until it happens. Fit: the same mechanism as the quantised stop of section 8b: a `pending` slot in LoopRec, applied when the beat counter crosses a bar boundary (beat % 4 == 0 in the loop's meter) instead of a beat. So one new piece serves both: `pending: Option<Pending>` with `Pending::Play(bool)` (beat) and `Pending::Swap(buffers)` (bar). Allocation: the new buffers are already built by the UI thread and sent with `LaneLoad`; the audio thread only moves them in at the boundary and returns the old ones through the trash, so 0 audio-thread allocations. If the user presses another loop before the bar, the pending one is replaced (the older buffers go back through the trash). Test: swap not before the bar, exactly at the bar, replaced by a second request, 0 allocations.

### 3) Default name
"Loop 23 Nov 22:14 125 BPM" (local date and time, tempo rounded to a whole number; "Loop 23 Nov 22:14" when the tempo is unknown); existing names stay as they are, including "Loop N". Made in `loop_store::keep` where "Loop N" is made today (loop_store.rs:140); two loops in the same minute at the same tempo get " (2)". A test pins the format and the uniqueness.

### 4) Revised sizes, in the order to build
| step | what | size | main files | tests |
|---|---|---|---|---|
| 0 | Loop Deck 8 rows (LANES 4 -> 8), pending slot (quantised stop/start, bar swap) | M | loopdeck.rs, engine.rs, rt.rs, looprec.rs, ui_loopdeck.rs | looprec pending tests, 8-lane tests, 0 allocations |
| 1 | X1 mapping: loops live in all layers, dim/bright/blink LEDs | M | x1.rs (dispatch, job_lit, led_frame), ui_x1map.rs | Mapper over a Loop Deck engine in 4 layers; LED states; normal-deck half unchanged |
| 2 | (A) X1 loop browsing (LOAD push, encoder, target row, "loading at next bar") | M | x1.rs, app.rs, ui_loop_list.rs | open/move/clamp/load; selected row; first empty row |
| 3 | key: scored detector, bench for the floor/margin, manifest field, Find keys button | M | keyhybrid.rs, loop_store.rs, ui_loop_list.rs | old manifest loads; low-confidence shows none; key survives rename; bench numbers in the note |
| 4 | (B) Loops view in the library browser, inline rename, key column, sort, highlight | M | browser_logic.rs, ui_browser.rs, collection.rs (View), loop_store.rs | list, rename read back, sort by key, highlight equals the song rule |
| 5 | default name | S | loop_store.rs | format and uniqueness |
Total L, in 4-6 sessions' worth; each step ends with the full suite at its tip. The bench for step 3 (loop-length clips vs the song key) can run on the mini PC before any of this is built.
