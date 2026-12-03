# HV-079 Loop Recorder: what ours does now (read 16 Nov 2026, app/src/looprec.rs, engine.rs, rt.rs, ui_master.rs)

By DEV5 for Packaging and V2.0 REQ, before the diff list of Traktor's state machine arrives. Code read only, nothing changed. The DB2 sitting says: "doesnt line up with sync, it keeps recording over the previous 4 bars ... this needs more work before its even usable."

## The state machine (looprec.rs)

States: `Empty`, `Recording`, `Ready` (playing, with the flag `overdub`, and `playing`). One buffer `buf` plus an undo and a redo copy.

| Event | What happens |
|---|---|
| **Record, Empty** | Immediately (no wait for a beat or a bar): `want` = SIZE beats at `master_bpm()` *at that moment*, in frames (`frames_for`: size x 60 / bpm x sr). Buffers cleared, `pos` = 0, state Recording. For the Ext source the first `rec_latency` ms (default 10) of input are skipped (`skip`) and the loop later starts playing that far in (`lead`). |
| **tick, Recording** | One frame per call: writes `input` to `buf[pos]`; at `pos == want` the loop **auto-stops**: `len = want`, `pos = lead`, state Ready, `playing = true`. Overdub is off. |
| **Record, Recording** | Stops early: `len = pos`, so the loop is whatever was recorded (not rounded to a beat), plays from `lead`. |
| **Record, Ready** | Toggles `overdub`. Turning it on copies the loop to `undo` (one level) and clears redo. **Overdub then stays on until Record is pressed again**: every pass of the loop adds the input to the loop (`buf = old x keep + input`, `keep = 1 - decay/100`, HV-110; default decay 10 %). |
| **Play** | Toggles `playing`; stopping it also ends overdub. Restarting continues from `pos` (no re-alignment to anything). |
| **DEL / UNDO / REDO** | One button: UNDO after an overdub, REDO after an undo, else DEL (state Empty). |
| **tick, Ready** | Reads `buf[pos]`, adds the (optionally decayed) input when overdubbing, advances `pos` modulo `len`, mixes dry/wet into the main mix. |

Where it runs: `Engine::render` calls `looprec.tick(input, mix)` once per frame (source Main, Cue or Aux), or in the External mixing mode a second path with the device's input pair (source Ext) and the loop played to Output Send (or Master). The record button arrives as `LrOp::Record { bpm, sr }` through the link (rt.rs); rt.rs makes the buffers off the audio thread before the command.

## What it does not do (the "sync" gaps)

1. **No quantisation.** Recording starts the instant the button is pressed, not on the next beat or bar of the Master Clock, even though the engine knows the master beat position (`clock_tick` uses `beat0`). So the loop's first frame has no fixed relation to the beat grid: the loop is the right length for the tempo at the press, but its beats sit wherever the press fell.
2. **No phase relation on playback.** When the recording ends the loop starts at `lead` (0 for non-Ext), and Play/Stop/overdub restart wherever `pos` is. Nothing re-aligns the loop to the master clock's bar, so it drifts against the decks' beat grids by the press offset forever.
3. **Fixed length, not following the master.** `len` is in frames: when the master tempo changes (a sync master's tempo fader, a master change) the loop keeps its frame length and no stretch or re-sync is applied, so its beats slide against the tempo.
4. **Early stop is not rounded.** Pressing Record while recording gives a loop of any length (not a whole number of beats), which cannot line up with the grid even once tempo is steady.
5. **SIZE is in beats** (4, 8, 16, 32). "4 bars" for the user is SIZE 16; a loop of SIZE 4 is one bar.

## Likely causes of "keeps recording over the previous 4 bars" (suspects, not yet reproduced)

- **A. Overdub never ends by itself.** After the first pass the next Record press switches overdub on and it stays on indefinitely: each following pass records again over the loop (at 90 % keep with the HV-110 default), so the loop keeps changing over the previous 4 bars until someone presses Record again. If Traktor limits an overdub to one pass, or shows it differently, this is the difference.
- **B. Ext source feeds the loop back into itself.** In External mixing the loop is played to Output Send, the mixer's channel brings it into the set, and the Ext input (the mixer's return) then contains the loop's own playback: an overdub records it again every pass. With decay keep 0.9 the loop builds up instead of fading. This would look exactly like "it keeps recording over the previous bars".
- **C. Early/late press.** Because the start is not quantised (1), a press a little late records the next bar's start into the loop's end and the first part of the music of the next bar is missing.

## Smaller things seen

- `record_button` resizes the buffers if they are short (`b.resize`) on the audio thread: rt.rs prevents it (buffers sent first), but a direct call would allocate in the callback.
- The mirror (UI copy) holds no audio; copy_loop and swap_buffers are the only paths that move it.
- Latency compensation exists only for Ext (`rec_latency`, default 10 ms, setting 0..100): the first `rec_latency` of input is skipped and playback starts that far in. Main/Cue/Aux are sample-exact with the engine's own clock.

## Tests today (looprec.rs and rt.rs)

`record_overdub_undo_redo`, the HV-110 decay test, the Ext alignment test (`the_ext_recording_is_aligned_by_the_recording_latency`), and in rt.rs the record command making its buffers first and the mirror showing the audio side's loop. None checks the loop against the master clock's beat phase, tempo changes, or overdub ending after one pass.

## Next

When V2.0 REQ's diff list of Traktor's state machine lands: fix each difference with a test; the HV-110 decay law stays.
