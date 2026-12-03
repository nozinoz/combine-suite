# Loop Deck: the SooperLooper ideas 3 to 12, spec pass (24 Nov 2026)

Read-only pass, no code written. Numbering is the one Packaging used (3 to 12), not the numbering inside the study.
Study: `reference/research/sooperlooper-study-2026-11-24.md`. The user took ideas 3 to 12 and did not take 1 (multi-step undo/redo, undo-all)
or 2 (undo cancels a pending command).

Code read (not run): `looprec.rs`, `loopdeck.rs`, `loop_store.rs` at `origin/v1.1-loop-trim` 52a5ac07; `engine.rs` (`render_loop_decks`),
`rt.rs` (`LaneOp`), `ui_loopdeck.rs` at `origin/v1.1-loopdeck-sync` 67954de2; `x1.rs`, `ui_controller.rs` at `origin/v1.1-x1-loops` 43036af2.
Line numbers are left out on purpose: the branches still move.

## What the Loop Deck is today (facts the ten rest on)

- 8 rows. Each row is a `LoopRec` with `state` Empty, Armed, Recording or Ready, and `playing`, `overdub`, `anchor`, `beats`, `decay`, trims.
- **Record** is on the nearest beat of the Master Clock: a press up to half a beat after the beat is back-dated from a pre-roll; a press before it
  waits (Armed). The length is the row's size in beats (4, 8, 16, 32; the deck's length unless the row set its own) and the recording ends by
  itself at that length. A second press during the first pass cancels and keeps nothing (a HV-079 parity test says so).
- **Ready**: the REC button toggles overdub on and off at once. One undo level: the loop before the overdub session is kept, UNDO swaps it with
  the current one, a second UNDO is the redo. The overdub keeps `1 - decay%` of the old take each pass (global Preference, default 10 %, old
  settings 0 %).
- **Position** is read from the clock: `(clock beat - anchor) mod beats`. So the loop cannot drift against the Master Clock.
- **Start/stop** (`trigger`): unshifted is queued to the next whole beat, SHIFT is at once. One `pending` slot per row (`Play` or `Swap`). The
  queue is checked at every frame of the block, with the frame's own clock beat (`beats[k] = timeline + inc * n`), not once per block. A new loop
  for a playing row is a `Swap` on the next bar with an 8 ms equal-power crossfade.
- **Sync modes** (HV-156 sync): Beat Sync (default) keeps the anchor on the bar grid; Tempo Sync and SYNC off give a start its own phase (anchor =
  clock beat at the press, from the loop's top).
- **Mute** is a flag per row (`lane.mute`) and a level; the deck mixer does `if !l.mute { sum += y * level }`.
- **Cycle**: the deck's length (4/8/16/32, default 16), extended to the next power of two that fits the longest loop (up to 128 beats).
- **Store**: `loop.wav` (32-bit float stereo as recorded) + `loop.json` in the data folder, written on a worker thread, oldest first removed over
  2 GB, trims as optional manifest fields. A stored loop is fitted to the master tempo on load (`fit_loop`).
- **X1**: on a Loop Deck half the eight bottom buttons are rows 1 to 8 in every layer: press = start/stop on the beat, SHIFT = instant. Nothing else
  on the X1 reaches a row. The X1 reports presses and releases (`held` map, `Release` effects), so timing a hold is possible.
- **Found while reading (not one of the ten):** I found no ramp on start, stop, mute or undo. Start and stop flip `playing`, mute skips the row in
  the mix, undo swaps the buffer. Only the bar swap and the trims have an 8 ms ramp. A hard start or stop on non-zero audio will click. Not tested;
  a click test would show it. Ideas 7 and 9 both depend on this, so it is listed first in the order.

## The ten

### 3. Relative-sync record (start any moment, end rounded to the grid)

- **Already**: the start is already within half a beat of the press (back-dated), always on a whole beat. The end is fixed by the row's size.
- **Gap**: no free end. A second press cancels. No start that keeps the press moment.
- **Smallest design**: add a row size **Free** beside 4/8/16/32. With Free, the first pass runs until the second press, and the length is rounded
  to the nearest whole beat (at least 1, at most 32, the largest size, so the buffer allocation stays what it is today). With a fixed size the
  second press still cancels, so the HV-079 behaviour and its test are unchanged. The start stays beat-quantised in Beat Sync. In Tempo Sync and
  SYNC off (where a start already owns its phase) the record may start at the press, anchor = the clock beat then; Beat Sync would otherwise
  snap that anchor back (`snap_anchor`).
- **Size**: M (free end M; the press-moment start in the free modes S on top).
- **Conflicts**: the cancel rule above. Free lengths are not powers of two, which meets 8. The pre-roll back-date only covers half a beat.

### 4. Trigger returns the loop to its stored position in the bar

- **Already**: in Beat Sync a start does not move the anchor, so the loop comes back exactly where it sits in the bar. That is the stored
  position, and the golden test pins it. In Tempo Sync and SYNC off a start is "from its top" by the user's sync decision.
- **Gap**: the stored position is lost when the loop leaves the deck: the store has no anchor field. A loop brought back from the store is placed
  by the bar it is loaded on.
- **Smallest design**: one optional manifest field (the anchor modulo the loop's beats), written like the trims were, old manifests read as none.
  A load takes it when the user picks "Place as recorded". No new button.
- **Size**: S.
- **Conflicts**: none with the decisions. A "restart from the top while in Beat Sync" would collide with SHIFT = instant (no free modifier), so it
  is not proposed.

### 5. One button per row: record, overdub, play, double-tap undo

- **Already**: on screen REC does record and then overdub on/off, PLAY does start/stop, UNDO is separate. On the X1 the row button only
  starts and stops, and does nothing on an empty row.
- **Gap**: nothing on the X1 records, overdubs or undoes.
- **Smallest design**: by the row's state. Empty row: the X1 button records (the press is already beat-quantised, SHIFT changes nothing, a second
  press is the existing cancel). A row with audio: unchanged (start/stop, unshifted on beat, SHIFT instant). Overdub and undo from the X1 come
  from 6 (hold), not from extra presses.
- **Size**: S for empty = record; the rest rides on 6.
- **Conflicts**: **double-tap undo cannot be taken.** The deck has one undo level that swaps with redo, so undo twice is undo then redo, which
  leaves the loop as it was. SooperLooper's version needs the history of idea 1, which was not taken. Also the user's decision that the bottom
  buttons are start/stop in every layer stays: row state only decides what a press on an EMPTY row means.

### 6. Tap toggles, hold acts while held

- **Already**: row buttons act on the press only. The X1 gives presses and releases.
- **Gap**: no hold. No "while held" action.
- **Smallest design**: unshifted press on a row with audio: a tap (released within a set time, proposed 0.4 s; SooperLooper uses 1 s, too long for
  a DJ, the user chooses) does today's start/stop; a hold overdubs while held (on at the threshold, off at the release). Empty row: a hold records
  while held and ends at the release, rounded by 3 (needs row size Free). SHIFT + press acts on the press, with no hold meaning.
- **Size**: M (timing in the controller and in the screen buttons, the engine already has the overdub flag and record).
- **Conflicts**: a tap must wait for the release to tell it from a hold, so an unshifted tap fires up to the threshold later. Queued to the next
  beat it rarely shows, but it can slip a beat when the release lands just after one. This is the one real clash with "unshifted on beat, SHIFT
  instant": SHIFT must stay the no-wait way. A release that never arrives (device lost) must end the overdub (`release_all` exists). With
  hold = overdub, there is no hold left over for undo.

### 7. Queued actions fire on the exact sample of the beat

- **Already**: done for what is queued. The start/stop check runs per frame, with the frame's own clock beat, and fires on the first frame at or
  after the beat. The bar swap too. The error is under one frame (about 20 microseconds at 48 kHz). Record end is exact (frame count).
- **Gap**: not exactness, but what is queued at all: overdub on/off, mute, undo and record cancel act at the press (unqueued).
- **Smallest design**: nothing for start/stop/swap. Add a test that names the guarantee (a beat inside a block starts the loop on that frame).
  Queuing the rest is 9. Overdub on/off stays at the press (SooperLooper itself leaves the overdub start unquantised).
- **Size**: S (test only).
- **Conflicts**: `pending` holds ONE request per row. Idea 9 adds mute, so a mute asked for while a start waits has no slot (see conflicts below).

### 8. Cycle model (first recording sets the cycle, later loops are whole multiples)

- **Already**: the cycle is the deck's length, or the next power of two over the longest loop. Rows record 4/8/16/32 and a row may start on any
  bar. A stored loop of any beat count up to 128 fits and repeats inside the cycle.
- **Gap**: the cycle is the user's choice, not the first loop's. A loop that is not a power of two (a 12-beat one, or any Free length from 3)
  gets a power-of-two cycle it does not divide, so repeats and the timeline do not line up.
- **Smallest design**: a deck length choice **Auto**: the first recording sets the cycle (its beats); a later recording offers that length times
  2, 4, 8 and divided by 2, 4 (whole beats only). `cycle_beats` and `placed_spans` take the cycle from the first loop instead of the power of
  two. 4/8/16/32 stay as they are.
- **Size**: M.
- **Conflicts**: the HV-156 sizes decision (E: next power of two). Only worth doing after 3, since only odd lengths expose it. The length list in
  the row's size control changes with the cycle.

### 9. Quantised mute, play once then mute, solo that restores earlier mutes

- **Already**: M is an immediate flag. In Beat Sync, start/stop (`trigger`) already acts as an on-beat mute, because the position is read from
  the clock and the loop comes back in its place. No one-shot. No solo.
- **Gap**: mute on the beat with a SHIFT-instant way, a ramp on mute, a one-shot, solo.
- **Smallest design**:
  - Mute on beat: M queued to the next beat unshifted, SHIFT = instant, same pending display as start/stop. Add an 8 ms ramp to mute and to
    start/stop (the click found above).
  - Play once: a per-row mode Loop / Once on screen (no X1 control is free, and the X1 button keeps its meaning). A start in Once mode plays
    from the loop's top for exactly its length, then stops with a ramp. The anchor is put back so Beat Sync keeps its place.
  - Solo: a per-row button. Solo saves the mute flags, mutes the other rows of THIS deck, and a second press restores. A change to M during solo
    edits the saved flags, so the restore is what the user last set.
- **Size**: M in all (mute-on-beat and ramp S, once S to M, solo S).
- **Conflicts**: changes the immediate M the user has today. It matches the user's rule for start/stop, but is the user's call. The one `pending`
  slot: a Mute while a Play waits needs a second slot (a small fixed array, still no allocation on the audio thread). Once mode in Beat Sync
  plays from the top, not from its place in the bar (stated on the button).

### 10. Overdub with a feedback level and a safety cap

- **Already**: the feedback is there. `1 - decay%` is kept of the old take at each overdub pass; the engine takes the value per row (`LaneOp::Decay`);
  the Preferences slider is global. The stored buffer is float, so it does not clip; the output limiter catches the sum.
- **Gap**: no per-row control. No guard when the setting is 0 % (old settings): the loop adds up pass after pass until the limiter works.
- **Smallest design**: a small Decay control on the row (in the edit group with UNDO and DEL), named as the Preference is (LoopDecay), starting at
  the Preference value. Cap: the control stops at 4 % (keep 0.96, SooperLooper's figure) unless the user ticks "keep everything"; and the row
  shows a peak mark when the loop's stored peak is over 0 dBFS (the 512 peak buckets for the drawing already exist).
- **Size**: S.
- **Conflicts**: `LEGACY_DECAY` (0 % for settings saved before) was kept on purpose: the cap must not change those silently. One undo level covers
  a whole overdub session, however many passes it had, so a bad setting is one undo.

### 11. Re-align playback to the grid when an outside clock drifts

- **Already**: nothing can drift. The position is a function of the clock, and the clock is internal (Preferences states there is no MIDI clock).
  Only SYNC off runs a row on its own beat counter, on purpose.
- **Gap**: none today. It exists only with an outside clock (MIDI clock, Link, a second machine).
- **Smallest design**: nothing now. When an outside clock arrives, the Master Clock follows it and Beat Sync follows the Master Clock, so the work
  is the clock smoothing, not the loops. A manual "snap to the bar" for a SYNC-off row is `snap_anchor`, which mode-switching already calls.
- **Size**: none now; S for a manual snap button if wanted.
- **Conflicts**: a re-align would contradict SYNC off (the user's "own beat counter").

### 12. Loops saved and loaded as WAV, with a session file

- **Already**: loops are WAV (32-bit float stereo) + JSON in the data folder, saved on a worker thread, listed, loaded into a row (fitted to the
  master tempo, which SooperLooper does not do), trims included, 2 GB limit.
- **Gap**: (a) a loop cannot be exported to a folder the user chooses, and an outside WAV cannot be imported (a length in beats is needed and
  other sample formats and rates are not checked here). (b) no session file: which loop is in which row, with level, mute, size, trims, home
  position, decay, deck length, sync mode.
- **Smallest design**: (a) "Save as WAV" copies `loop.wav` out; "Import WAV" reads a WAV, fits it, and asks for or guesses the beats (length x
  master tempo, rounded, shown for the user to correct). (b) a session file (JSON, versioned like the manifests) that lists store ids and the
  row settings; "Save with audio" copies the WAVs beside it. Sessions pin their loops so the 2 GB clean-up skips them.
- **Size**: S to M for (a), M to L for (b).
- **Conflicts**: the store's oldest-first removal (pins needed). 4 (the anchor field) is part of what a session must save. I did not check whether
  a deck's rows return at restart; a session file makes that explicit if they do not.

## Conflicts between the ideas and with decisions

1. 5 and 6 together: with hold = overdub, a row button means start/stop (tap), overdub (hold), record (empty). No gesture is left for undo; undo stays
   on the screen button. Double-tap undo is not workable without a history.
2. 6 and "SHIFT = instant": the unshifted tap fires on the release. SHIFT + press stays on the press.
3. 3 and HV-079: the cancel on a second press stays for fixed sizes.
4. 3 and 8: Free lengths are not powers of two, so 8 matters only once 3 exists.
5. 9 and the one `pending` slot, and 7's guarantee: more queued actions mean a small fixed list per row.
6. 9 mute on beat and today's immediate M: a change of behaviour, the user's call.
7. 10's cap and `LEGACY_DECAY`: opt-in, not silent.
8. 12's session pins and the store's size limit.
9. 4 and 9 (Once from the top) and the sync modes: Tempo Sync and SYNC off already start from the top; in Beat Sync only Once does.

## Proposed order, and which fit 1.1

The order follows what each needs from the one before. Sizes: S about a day, M two to three, L more. Fit is my reading of the size and risk; the
user decides.

| Order | Item | Size | 1.1? |
|---|---|---|---|
| 0 | Ramps on start, stop, mute, undo (the click found above); a click test first | S | Yes. It is a fix, and 9 needs it |
| 1 | 9 mute on beat + solo + Once | M | Mute on beat and solo fit; Once can follow |
| 2 | 10 per-row decay + cap + peak mark | S | Yes |
| 3 | 7 the named test | S | Yes (test only) |
| 4 | 12a export/import WAV | S to M | Export yes; import after |
| 5 | 4 stored position in the manifest | S | Yes, with 12b |
| 6 | 3 Free-length record | M | 1.2 (touches the record path, the buffer and its tests) |
| 7 | 6 tap / hold | M | 1.2 (needs 3 for hold = record) |
| 8 | 5 X1 record on empty | S | With 6 |
| 9 | 8 Auto cycle | M | 1.2, after 3 |
| 10 | 12b session file | M to L | 1.2 |
| none | 11 | none now | With an outside clock, v2 |

Open questions for the user, one list, answers needed before 6 and 9: (1) the hold time for 6 (0.4 s proposed); (2) whether M on the deck should
become on-beat with SHIFT = instant; (3) whether a cap on the decay (4 %) is wanted, with "keep everything" as the way out; (4) whether Once from
the top in Beat Sync is the wanted meaning.

## Revision: sizes and conflicts under Strategy's rule (24 Nov)

Strategy's rule: ideas sized S with no conflict go into 1.1 (after the layout, each with its own acceptance); ideas sized M or L, or with an open conflict, go to 1.2.
This replaces the "1.1?" column of the first table. Where an idea has an S part and a part that is not, the parts are split and each is sized on its own.

| Idea | Part | Size | Open conflict | Goes to |
|---|---|---|---|---|
| 0 (found, not one of the ten) | ramps on start, stop, mute, undo | S | none (a fix) | 1.1 |
| 3 | free-length record | M | HV-079 cancel rule (solved for fixed sizes only) | 1.2 |
| 3 | start at the press in the free sync modes | S to M | Beat Sync snap; builds on the free length | 1.2 |
| 4 | stored position in the manifest + "place as recorded" | S | none | 1.1 |
| 5 | X1 button records on an EMPTY row | S | clashes with idea 6 (hold = record on an empty row); double-tap undo cannot be taken (no history) | 1.2, with 6 |
| 6 | tap / hold | M | an unshifted tap fires on release (vs SHIFT = instant); threshold value open | 1.2 |
| 7 | the named test for per-frame firing | S | none | 1.1 |
| 8 | Auto cycle (first loop sets it) | M | HV-156 sizes (power of two); odd lengths exist only with 3 | 1.2 |
| 9a | mute on the beat (SHIFT instant) | S to M | changes today's immediate M: the user's call; one pending slot per row | 1.2 |
| 9b | solo with restore | S | none (the edit-during-solo rule is stated in the spec) | 1.1 |
| 9c | play once (Once mode) | S to M | meaning from the top in Beat Sync is open; needs the ramps | 1.2 |
| 10a | per-row decay control + peak mark | S | none | 1.1 |
| 10b | cap at 4 % with "keep everything" | S | LEGACY_DECAY (opt-in); the user's question 3 | 1.2 until answered |
| 11 | re-align | none now | contradicts SYNC off; needs an outside clock | not scheduled |
| 12a | export a loop as a plain WAV | S | none | 1.1 |
| 12a | import a WAV (beats guessed or asked, format and rate checks) | M | none | 1.2 |
| 12b | session file | M to L | store pins vs the 2 GB clean-up; includes the 4 anchor field and the FX/level/mute flags | 1.2 |

So 1.1 takes: the ramps (0), 4, 7, 9b, 10a and the export in 12a. Each is small enough to carry its own acceptance (a click test for 0, a manifest round trip for 4, the frame-exact
test for 7, a solo restore test for 9b, a per-row decay render test for 10a, a WAV export compare for 12a). Everything else goes to 1.2.
