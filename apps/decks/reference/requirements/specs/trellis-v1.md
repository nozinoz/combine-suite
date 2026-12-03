# Trellis, first version: build specification

Combine Pro 2, ROADMAP.md stage 3. Written 14 Nov 2026 by the V2.0 planning session. Names as in [NAMES-v2.md](../NAMES-v2.md). This is a specification, not code. Nothing here is built, and Dev has not reviewed or sized it.

Trellis is the product name. "Controller cues" is the everyday word. Both mean the same thing: a song's saved moves, kept beside the song in Crate and played in Harvesta 2, never written into the music file.

Sources: MODULES-v2.md (the user's decisions, with their words), BACKLOG-v2.md row V2-076, ROADMAP.md stage 3, TECH-STRATEGY.md section 2 (the five backbone rules), reference/research/v2/controller-cues-design.md and its "Validation pass (2026-11-13)", the screen sketch reference/design/trellis-deck.png and harvesta-screen.png, and a read-only look at rc37-integration (rt.rs, engine.rs, fx.rs, stemdeck.rs, x1.rs, ui_deck.rs). Line numbers quoted from the validation pass are those of rc37-integration.

The Crate record that holds Trellis's data is specified in parallel in specs/crate-record.md. This document defines only Trellis's own section of that record and what Trellis needs from Crate (section 2.5).

## Summary in ten lines

1. Five elements only: filter, effect amount, effect on/off, effect settings, stem mutes. One overlay per song. One deck in Trellis view at a time.
2. Each deck owns two effect slots. The overlay plays in them, so the shared X1 effects units are never touched and two songs never fight.
3. The overlay is stored in Crate's record for the song, keyed by the content fingerprint. Positions are beats on the song's grid plus an audio-position anchor.
4. A player on the audio thread works out each lane's value from the deck's own position every block. It is a function of position, not a list of timed events.
5. A recorder watches the control path, stamps each move with the deck's position, thins it and stores it when recording stops.
6. A hand on a recorded control jumps the value to the hand. The overlay takes the control back on the next bar line after the knob has been still for one bar. A "back to overlay" action does it at once.
7. Stem mutes and filter jumps get short ramps so nothing clicks. The clean/overlay switch is a short crossfade.
8. Screen: a TRELLIS button in the deck stripe and a fourth advanced-panel tab, TRELLIS, drawn exactly as the sketch with Harvesta's own widgets and colours.
9. Hard dependency on stage 1 (one state changed only by commands, with time stamps) and on Crate's record model (V2-077, V2-017), which is part of stage 3 itself.
10. Size L (several weeks). Gate: a recorded move plays back to the beat after a restart and after the file is moved, and the clean/overlay switch is click-free.

## 1. Scope

### 1.1 In

| # | Element | What is saved | Where it acts |
|---|---|---|---|
| 1 | Filter | The position of the deck slot's filter over time (low pass below centre, high pass above, centre open) | Slot 1 (the filter slot) |
| 2 | Effect amount | The dry/wet amount of the second effect over time | Slot 2 |
| 3 | Effect on/off | When the second effect is on and off | Slot 2 |
| 4 | Effect settings | The second effect's three parameter knobs over time (for example echo time, feedback) | Slot 2 |
| 5 | Stem mutes | When each of the four stems is muted and unmuted | The deck's stems, before the slots |

Also in the first version, because the user decided them:

- One overlay per song. One song on one deck at a time.
- A record button, undo, clear (per element and for everything), re-recording a stretch to change it.
- A clean/overlay switch. The overlay is on when a song with one loads.
- A gently flashing indicator when the song has an overlay.
- Hand takeover and automatic return (section 3.6).
- The deck-owned effect slots (section 3.1) and the rule that the deck already playing wins any competition (section 3.8).
- The Trellis view as a TRELLIS tab of the advanced panel. Showing the tools and hearing the overlay are two separate switches (user, 13 Nov, "yes").
- Recorded loops saved clean with their moves as an overlay (user, 13 Nov). This is the last task and may follow the gate (section 7, T10).
- Works with the Xone:DB2 as an external mixer: the slots and stems sit before the DB2 channel and stay in the path in external mode (validation answer 1).

### 1.2 Out, on purpose

| Out | Why or when |
|---|---|
| EQ, volume, stem levels | Second wave (stage 6). The user cannot reach them from the X1 today. The DB2's own EQ and fader are analogue and are not recorded (accepted by the user). |
| Effects over a region of the song, with any block | Stage 6. Needs the block graph (stage 5). |
| More than one overlay or named versions per song ("club", "warm-up") | Not decided by the user. The data form leaves room (section 2.2) so adding them is not a migration. |
| Drawing and editing moves with the mouse, copy to another song, templates | Later. Editing in the first version is by re-recording. |
| Layered sounds, jump actions, action cues, scripts | Later. |
| LFO, pulse and noise effects in a slot | They follow the master deck's clock or free-run, and noise is never re-seeded, so they do not replay identically (validation question 5). Plain Filter effects only in slot 1. Slot 2 gets an audited list (section 3.1). |
| The deck's own Mixer FX filter, EQ and gain as Trellis targets | They are bypassed in external mode unless two global options are on (validation A17). |
| Outside plugins, Kit blocks as slot effects | Stages 5 and 8. |
| A separate trellis file, export packs carrying it, hint markers, DAW export, render to a new file | The overlay travels inside the song record's own file form (Crate spec). The other exports are V2-079, V2-080 and later. |
| Performance capture, v3 sessions | Combine Pro 3. |
| Recording the DB2's own knobs | Not read by Harvesta; to check with a MIDI monitor before the second wave (V2-076). |
| More than one deck in Trellis view | Keeps the X1's knobs unambiguous. |
| Meters other than 4/4 | The grid has no meter field; a bar is four beats counted from the grid's first beat. |

## 2. Data

### 2.1 What Trellis stores, in one picture

Crate keeps one record per song, keyed by the content fingerprint (V2-017). A record has a section per module. Trellis owns one section, "controller cues", written only by Harvesta through Crate's interface. The music file, its tags and its folder are never touched.

### 2.2 The Trellis section

| Part | Contents |
|---|---|
| Section format version | A whole number. Raised when this layout changes. Crate migrates on open and keeps the old copy as a backup version (V2-021). |
| Overlays | A list. In the first version it always has one entry. Each entry has an id, a name (always "default" for now), created and changed dates, and where it came from (recorded). The list exists so that named versions can be added later with no migration. |
| Song facts it was written against | Length in frames, sample rate, and a check value of the decoded audio (the fingerprint already says this, kept as a cross-check). |
| Grid snapshot | The grid the positions were written against: the grid revision number if Crate has one, the first-beat position in frames, the tempo, the bar phase (which beat counts as beat 1 of a bar), and for later multi-marker grids the marker list. This is what makes re-pinning possible (section 2.4). |
| Slots | Two entries, slot 1 (filter) and slot 2 (second effect). Each has the effect identity (below) and the effect's saved resting state: its knob and button values when no lane is moving it. Slot 2 also saves the resting amount. |
| Effect identity | Effect id (a fixed text id such as the maker's name plus the effect name, never a display name), effect version, sound revision (a counter raised only when the sound changes), settings-layout version, and a hash of the saved state to detect damage. For Harvesta's built-in effects these four numbers are new bookkeeping in fx.rs (section 3.1). |
| Lanes | A list, up to ten: filter, amount, on/off, setting 1, setting 2, setting 3, stem 1 to 4 mute. Each lane has: the element, a target written relative to the deck ("this deck, slot 2, amount"), a time lock (beats, or audio when the song had no grid), and its segments. |
| Segment | A stretch of the song the lane controls: start, end, and the events between. Outside segments the lane does not control anything (section 3.4). |
| Event | Position, value, shape, source. See below. |
| History | Crate keeps a short history of saved copies of this section (for example the last ten saves), so a recording pass can be undone in a later session. |

**Event**

| Field | Meaning |
|---|---|
| Position in beats | Whole ticks of 1/960 beat, counted from the grid's first beat. A whole number, so nothing drifts through repeated saves. At 124 BPM a tick is about half a millisecond. |
| Audio anchor | The song position, in frames at the file's own sample rate, at the time the move was written. This is the reference the move was actually timed against. |
| Value | A number from 0 to 1 in the control's own scale. The effect's parameter table says what 0 and 1 mean (for example filter 0 = fully low-pass, 0.5 = open, 1 = fully high-pass). On/off and mute lanes use 0 and 1. |
| Shape | Step (on/off, mutes) or straight line to the next event (knobs). Curved shapes are not in the first version. |
| Source | Hand or program. Kept for the later hand-flag work (IR-136). |

**Size limits (to tune).** At most about 400 events per lane. Recorded knob moves are thinned to the fewest points that keep the shape (tolerance about 1% of the range and about 1/16 beat). A hand-wiggle of ten minutes must still end under the cap.

### 2.3 Where it is stored

| Rule | Detail |
|---|---|
| Place | Crate's store, in the song's record, section "controller cues". Not in the music file, not in tags, not beside the music. |
| Key | The content fingerprint (V2-017), not the path. A moved or renamed file finds its overlay again. The path is a hint only. |
| Writer | Only Harvesta, through Crate's interface. One writer. |
| When written | Harvesta keeps a recording pass in memory and writes it when recording stops (design assumption A7: Crate is not a writer in the middle of a performance). Also written when the user presses clear or undo. |
| Backup | Crate takes its automatic backup before any migration or import (V2-021). Trellis adds nothing to this. |
| A song Crate has never seen | No overlay. The record button stays available; the first save creates the record (or asks Crate to). |
| An overlay for a song that is not here | Kept in the store untouched. It attaches when the song arrives. |
| A different encode of the same music | A different fingerprint, so no overlay. Matching a re-encode is Crate's fuzzy identity (IR-075), later. |
| Damaged section | The song loads and plays raw. The indicator turns red with a one-line reason. The damaged copy is kept, never deleted, and the last good copy from history is offered. |

### 2.4 How it survives grid edits

Rule: **the sound stays where it was; the beat number changes.** A move belongs to the place in the music where the DJ made it, so when the grid is corrected the move must stay on the same sound. This is the design study's choice (open question 4, "keep the audio position").

1. Positions are stored as beats on the grid (the primary: it is what makes the overlay follow tempo, SYNC and the pitch fader) and as an audio anchor (the reference).
2. Whenever the grid changes, Trellis re-pins. For each event: take the stored beat, go through the grid snapshot to a frame, go through the new grid to a new beat. The audio anchor is used as a check: if the two frames disagree by more than one audio block, the section is marked "check" and the audio anchor wins.
3. Two ways the change reaches Trellis: (a) a live grid edit in a deck or in Crate sends a "grid changed" notice carrying the old and new grid, and the re-pin is done before the edit is committed, as one undoable step; (b) at load, the stored grid snapshot differs from the song's current grid (for example after re-analysis or a grid fixed in another tool), and the re-pin is done then and the section saved.
4. The result is stored with a new grid snapshot. The old section is kept in history, so a re-pin can be undone.
5. A song with no grid: lanes use an audio time lock (frames) and are marked so. They do not follow a later grid, and the tab says so.
6. Tempo changes, SYNC and the pitch fader need nothing: positions are beats.
7. A grid-edit that moves the first beat of a bar (bar phase) changes where "the next bar line" falls for the return rule. It does not move the moves.

What Trellis does not do: it does not offer "snap to the new grid" in the first version (the design study's later option for quantised items).

### 2.5 What Trellis needs from Crate (for the Crate spec to supply)

| Need | Why |
|---|---|
| Look up a song's record by fingerprint when a deck loads it, returning the Trellis section or "none" | Load |
| Read and write one section by name, versioned, unknown sections kept untouched | Storage |
| A short per-save history of a section, restorable | Undo across sessions, re-pin undo |
| A "grid changed" notice with the old and new grid (and the grid revision number when it exists) | Re-pin |
| Orphan sections kept when the song is absent | Moved or missing songs |
| The section included in the record's own file form for backup and moving between laptops | Replaces a separate trellis file |
| Crate never writes during a performance, and Harvesta's write after a pass does not stall the audio thread | Safety |
| Open: the clips a loop recorder makes (section 3.10) need a record of their own | T10 |

## 3. Engine

Everything here is the Combine Engine and Harvesta 2's use of it. Terms: "audio thread" is the real-time part; "mirror" is the screen's copy of the engine state, which every control writes to; `Link::push` (rt.rs 804) sends the mirror's changes to the audio thread once per screen frame.

### 3.1 The deck-owned effect slot

Today an effects unit belongs to every deck assigned to it, so a recorded move would also move any other deck on that unit (validation, "Contradicted" row). The user decided (13 Nov): "deck attributed filters rather than global filters". So:

| Point | Specification |
|---|---|
| What it is | Two slots per deck, inside the deck, each holding one running effect instance owned by that deck. Slot 1 holds a Filter effect. Slot 2 holds one other effect, Echo by default. |
| Where in the sound path | After the deck's stems are summed, before the deck's shared-unit effects and before everything else (so before the DB2 channel in external mode). It is the first thing after the deck source. |
| Slot 1 effects | Filter or Filter:92 only. They have no clock and no randomness, so they replay identically (validation question 5). |
| Slot 2 effects | A short list fixed by an audit task (T4): effects that give the same sound for the same input, state and moves. The audit checks each effect in fx.rs for free-running phase, random generators and dependence on the master deck. The list must include at least Echo. Anything with noise or an LFO that cannot be locked is left off. |
| Effects clock | A slot effect that needs a beat takes the **deck's own** beat, not the tempo master's. This is what makes it repeatable and independent of other decks. |
| Not shared | A slot is never assigned to or read by an X1 effects unit. The shared units stay free for the DJ's hands. The X1's effect knobs act on the slot only while that deck's Trellis view is open (section 5). |
| Instances | Built off the audio thread when an overlay loads or the DJ picks an effect, and swapped in at a block edge, the same way `Cmd::FxProc` hands over effect instances today (rt.rs). A swap is a short crossfade. An empty or bypassed slot costs nothing. |
| Effect choice in the middle of a song | Not a lane. The effect is fixed per overlay. Picking another effect for slot 2 in the Trellis view asks first, and clears the amount and settings lanes (their meaning changes). The on/off lane stays. |
| Bypass for bit-identity | When the overlay is off and no hand holds a slot, the slot is not in the path at all (skipped, not just set to neutral), so the output is bit-identical to a deck with no Trellis. The switch to and from this state is faded (section 3.5). |
| Version bookkeeping | fx.rs gets, for each effect usable in a slot, an effect id, a version and a sound revision. A missing effect, or a changed sound revision, is flagged on load: missing = slot bypassed and the red indicator; newer sound revision = plays, amber "may sound different". |

### 3.2 The recorder: where changes are observed

All writers (screen widgets, keyboard and MIDI through `apply_key`, the X1 through `x1::apply`) end as a changed field in the mirror, and `Link::push` finds the difference (validation, "One common point"). The recorder uses that single point rather than each writer.

| Point | Specification |
|---|---|
| What it watches | Changes to the slot 1 and slot 2 fields of the deck in Trellis view (the five elements) and the four stem-mute fields of that deck. While the deck is armed and playing. |
| Stamp | The exact deck position (frames, then beats through the grid) at the audio block that applies the change, plus "frames rendered" (`at`, rt.rs 808). Before stage 1 the change reaches the audio thread in a batch per screen frame with no sample stamp; the stamp is taken on the audio thread when the batch is applied, so it is exact to the block and not to the screen frame. After stage 1 the same event arrives as a time-stamped command and the stamp is taken from it. The recorder's input is defined as "control event: deck, target, value, hand flag, time", so only the source changes. |
| Hand versus overlay | The slot has two sets of values: **hand values**, written from the mirror, and **overlay values**, written by the player on the audio thread and published back to the screen as read-only. Only a change to a hand value is a hand move. This is how the recorder and the takeover logic tell the overlay's own writes from the hand without comparing numbers. |
| Take | While armed and playing, a hand move on a lane starts a **take segment**. The segment lasts as long as the hand holds the lane under the rule of section 3.6. It ends where the overlay would take the control back (the next bar line after one still bar). The segment replaces whatever the lane held over that stretch (touch mode: only where the control moved; the rest of the lane is kept). Moves in the segment are stored; the hand's last value is held to the segment's end. |
| What a take means for playback | Playback of a take is the same function the live hand and return gave while recording, so what was heard is what is stored. |
| Thinning | When recording stops, knob moves are thinned to the fewest points that keep the shape (section 2.2). |
| Snap | On/off and mute presses are snapped to the nearest 1/16 beat (a setting, default on). Knob moves are never snapped. |
| Memory | The pass is kept in memory and written to Crate once, on stop. A crash during a pass loses that pass, not the stored overlay. |
| Undo | One take (one arm-to-stop pass) is one undo step. Undo and clear are commands on the one command list, so they share the app's undo. Clear is per element and for all. Undo across sessions uses Crate's per-save history. |
| Arm and stop | One key or button arms and stops. The REC button flashes while armed and goes solid at the first move (IR-019). Recording can start and stop on a beat. Pressing REC while the overlay is set to clean switches to overlay first. |
| Refused cases | No recording on a deck with no song, with no grid and no audio lock available, or while the deck is not the one in Trellis view. A stem lane is unavailable for a song without stems (greyed). The reason is shown in the status text. |
| Record from a controller or the screen | Both work. They end at the same point. |

### 3.3 The player on the audio thread

| Point | Specification |
|---|---|
| Plan | A prepared, read-only, sorted copy of the overlay for the loaded song, handed to the audio thread as a whole box, the way `Cmd::Grid` and `Cmd::FxProc` hand over big things today, and freed off the audio thread. The audio thread never waits on Crate. Loaded from Crate when the deck loads the song, before play. |
| When it runs | At the start of each audio block, in `control_block` (engine.rs 1341), for each deck that has a plan, after the deck's position for the block is known. |
| What it evaluates | The deck's position in beats at the start and end of the block, through the deck's grid. Then each lane's value at those two points. The lane value is a function of position, not a list of events fired on a clock. |
| Knobs | The block's start and end values are used as a straight ramp across the block, so a moving knob is smooth inside the block. |
| On/off and mutes | A step event that falls inside the block is placed at its frame offset inside the block, with a short ramp (section 3.5). If this proves hard, it lands at the block start, which is accurate to one block (about 11 ms at 512 frames and 48 kHz). Either is accepted for the gate ("to the beat"). |
| Tempo, SYNC, pitch fader | Nothing special: positions are beats. |
| Loops | While a loop is active the position repeats, so the curve repeats from the loop start each pass. |
| Seeks, hot cues, jumps | The lane value at the new position is used at once, with the short ramp. On/off and mute lanes are "chased": their state is set to what the lane says is true at the new position. |
| Scratch, reverse, paused deck | The value follows the position, backwards too. A paused deck holds its value. |
| Cost | A cursor per lane and a few comparisons per block. Effect cost is the slot effect's own. Moves on existing parameters cost nearly nothing. |
| Failure | If the plan is missing, empty or damaged, or a slot effect is missing, the player does nothing and the deck plays raw. The player cannot stop the music. If a slot effect overruns its time budget it is bypassed and the indicator turns red. |
| Output to the screen | The player publishes each lane's current overlay value (read-only) so the screen can show a ghost marker for where the program says the control should be. |

### 3.4 Who owns a control

Strongest first: **hand, then overlay, then panel.** Ownership is per lane, so a hand on the filter does not capture the stems.

| Lane group | Outside a segment | Inside a segment, no hand |
|---|---|---|
| Slot lanes (filter, amount, on/off, settings) | The slot's resting state: filter open, second effect off, amount and settings at their saved resting values. The slot is the overlay's own, so there is no other "panel" value. | The overlay's value |
| Stem mutes | The stem's own panel state (whatever the DJ or screen set) | The overlay's value |

A lane controls a control only from the start to the end of its segments. Outside them the control belongs to the hand or the panel. This is deliberate: an overlay never leaves a control locked.

### 3.5 Click-free changes

Today a stem mute or level change is a hard step at a block edge, and the filter coefficient also steps per block (validation question 6). A replay would click. The first version fixes this.

| Change | Fix | Length (estimated, to tune by ear on the Yoga) |
|---|---|---|
| Stem mute and unmute | The stem's gain moves by a short linear ramp across samples from the old value to the new one, instead of one step per block (change in stemdeck.rs `StemCtl::gain` use, engine.rs 663-690) | about 6 to 8 ms |
| Stem level (second wave) | Same ramp | |
| Filter position, overlay-driven | The block's start and end values are used, and the coefficient is interpolated across the block | one block |
| Filter position, after a seek or a hand jump | A short slew from the old value to the new one | about 5 ms |
| Second effect on/off | Dry/wet ramp (the effect is switched on with wet at 0 and ramped up, and ramped down before it is dropped) | about 10 ms |
| Clean/overlay switch | All five elements ramp together to their target: overlay to clean means slot values go to rest and stem mutes go to panel state; clean to overlay is the reverse. When the ramp ends and the slot is idle, it is dropped from the path (bit-identity). | about 30 ms |
| Slot effect swap | Crossfade | about 20 ms |

Open: whether the stem ramp should apply to every mute, including the DJ's own presses (one code path, a small change from Harvesta 1's sound), or only to overlay mutes. Proposed: every mute.

A hand jump is musically instant: the user said "a quick jump ... a learned experience for DJing ... no automatic smoothing." The 5 ms slew is only there to avoid an electrical click. Confirm with the user that this reading is right (section 8).

### 3.6 Hand takeover: the state machine

Each lane has its own small state machine. There are three states.

| State | Meaning | Who owns the control |
|---|---|---|
| FOLLOW | The overlay owns the control (inside a segment) | Overlay |
| HAND | The hand moved it | Hand |
| STILL | The hand has stopped moving it, and the one-bar wait is running | Hand |

Moves between states:

| From | Event | To | What happens |
|---|---|---|---|
| FOLLOW | The control is moved by the hand (a change past the threshold, or a button press) | HAND | The value jumps to the hand's value (slewed 5 ms, section 3.5). Soft takeover is off for this control (section 5), so the first move already sets the value. |
| HAND | The hand moves again | HAND | Value follows the hand. The still counter is reset. |
| HAND | No movement for the wait (default one bar) | STILL | See next row. |
| STILL | The next bar line arrives | FOLLOW | The control returns to the overlay's value for that position. By default a jump (slewed 5 ms). A one-beat glide is a setting. If the position is outside a segment, the control returns to the lane's rest (section 3.4) and the lane has no owner but the panel. |
| HAND or STILL | The hand moves again | HAND | Reset. |
| HAND or STILL | "Back to overlay" (per deck, or per lane) | FOLLOW | Immediately, jump (slewed). |
| Any | The overlay is switched to clean | (no state) | Hand and overlay both release to rest. The next time overlay is on, all lanes start FOLLOW. |
| Any | The deck is ejected or another song loads | (no state) | Reset. |

Details that make this exact:

1. **Movement threshold.** A knob counts as moved when it changes by more than about 1.5% of its range (**estimated**, to tune on the real X1 whose knobs jitter). The X1's parser already uses a movement threshold (x1.rs 20-55). The X1 and screen knobs cannot sense touch, so release is detected by stillness (validation A9). Buttons (effect on/off, stem mutes) count as moved on each press.
2. **One bar.** Four beats, counted in beats played forward by this deck (the counter does not advance while paused and is not thrown by seeks). The grid has no meter field, so a bar is four beats counted from the grid's first beat (the bar phase stored in the grid snapshot).
3. **Next bar line.** The first multiple of four beats, counted from that first beat, at or after the end of the still wait. Example: the hand stops at beat 17.3; the wait ends at 21.3; the overlay takes over at beat 24.
4. **Wait and glide are settings.** Wait length (default one bar), jump or glide (default jump). Both were left as settings by the user.
5. **While recording,** the same machine runs, and its output is what is stored (section 3.2).
6. **Hand beats overlay beats panel,** always. The screen shows the hand's value and the overlay's ghost value on a controlled knob, and the status text shows the state (section 4).
7. **A button press that opposes the overlay** (unmuting a stem the overlay mutes) is a hand move on that stem's lane and follows the same wait.

### 3.7 Slot behaviour when Trellis view is closed or the overlay is off

| Situation | What plays |
|---|---|
| Overlay on, view closed | The overlay plays in the slots. The X1's effect knobs act on the shared unit as usual. Stem controls still reach the hand. |
| Overlay on, view open | The overlay plays and the hand can take over lanes. The X1's effect controls for this deck act on its slots. |
| Clean, view closed | Raw song. Slots out of the path. |
| Clean, view open | Recorded lanes do not play. The hand can still play the slot (auditioning an effect before recording). On leaving the view the hand values ramp to rest and the slots drop out. |
| REC pressed in clean | Switches to overlay first. |

### 3.8 The deck already playing wins

User, 13 Nov: "it will probably be the one that's playing. So it'll be Deck A that wins that fight." With deck-owned slots two overlays never fight over an effect. The rule therefore covers the few things that can still be contested, and it is written once so later contested things use it.

| Contested thing | Rule |
|---|---|
| The number of running second-effect instances (a cost cap, default two on the Yoga, a setting) | Decks that are playing keep theirs, earliest start first. A deck that starts later and finds the cap full gets no slot 2: its overlay plays without it. The filter slot is cheap and has no cap. |
| The X1 half's effect knobs, if more than one deck could claim them | Only the deck in Trellis view claims them. There is only one. |
| A future shared resource | The deck that is already playing keeps it. |

The deck that loses gets an amber indicator with the reason ("second effect busy"). It is never an error and never silence. If decks start together, the lower deck letter wins.

### 3.9 Delay

Slot effects used in the first version must add no delay (the filter and the delay-type effects process in place). A slot effect that reports latency is refused in the first version. The block graph with delay compensation comes in stage 5. The overlay on or off never shifts the beat.

### 3.10 Recorded loops saved clean (user, 13 Nov)

"Recorded loops are also saved with an overlay. So they can be edited again, just in case the loop wasn't effectively done right." Harvesta 1's loop recorder records the finished main mix and does not run in external mode (looprec.rs; validation verdict A3). So a clean loop needs a new tap.

| Point | Specification |
|---|---|
| New tap | A tap on the deck's sound after the stems and **before** the slots, so the loop audio is clean. It works in external mode. |
| What is stored | The clean loop audio as a clip, with its own small record (identity: a fingerprint of its clean audio), and a Trellis section of the same shape as a song's, whose time base is beats from the loop's start. The moves made while the loop was recorded are the overlay. |
| Playing it | The loop plays through a deck with the same slots and player as a song. The overlay can be edited by re-recording like a song's. |
| Never | The effects are never baked into the loop audio. |
| Open | The loop recorder takes the main mix, which holds all decks. A clean tap is per deck. Which deck's tap and moves a loop takes (the deck the loop is of) needs the user's confirmation. Where clips live is the Crate Recordings shelf (stage 6); until then a plain place in Combine's data folder is used. |

This part is separable from the rest. It is the last task (T10) and may follow the stage 3 gate. It is in the first version because the user said so, but the five elements on songs do not depend on it.

## 4. Screen

Sketch: reference/design/trellis-deck.png (deck A normal view with the Trellis tab) and harvesta-screen.png (four decks, deck A with the tab open, deck D with TRELLIS lit in its stripe). Approved by the user ("Looks right"). Every Combine Pro screen is drawn in Harvesta 1's own widgets and tokens (fc.py lists them): Segoe UI Semibold, deck #181818, rows #1f1f1f, buttons with 2 px corners, 31 px high, text #c8c8c8 and dim #787878, deck blue #448bf6 for lit buttons, insert orange #f08c14 for Trellis. No new widget kinds: Trellis extends the patterns that exist (a fourth advanced-panel tab and one stripe button).

### 4.1 The TRELLIS button in the deck stripe

It sits beside SYNC and MASTER, using the same stripe button widget (`deck_btn`, ui_deck.rs 670-677).

| State | Look |
|---|---|
| Song has no overlay, view closed | Plain label like MASTER when off |
| Song has an overlay, on | Label in insert orange, gently pulsing (about one cycle in two seconds, brightness between about 60% and 100%; "not bright blinking red lights, but just a gentle cue") |
| Song has an overlay, clean chosen | Label dim orange, no pulse |
| View open | Orange outline around the button (deck A in the sketch). Pressing again closes the view. |
| A hand holds a lane | Amber, labelled "HAND" in the status text |
| Degraded (effect missing, overran, section damaged) | Red, with a one-line reason in the status text |

The pulse is a visual addition, so under the standing rule it has its own on/off setting. A very small minimum remains when it is off (the button's orange label), so the safety cue is not lost (design A12, open).

### 4.2 The TRELLIS tab of the advanced panel

The advanced panel has MOVE, CUE and GRID today (ui_deck.rs 386-388). TRELLIS is the fourth. The tab is shown in orange fill when active (deck A in harvesta-screen.png). The panel is two rows high, like the others.

Row one, left to right, exactly as the sketch:

| Control | Behaviour |
|---|---|
| REC (red outline, dot) | Arms and stops recording. Flashes while armed, solid at the first move. |
| UNDO | Undoes the last take. |
| CLR | Clears all moves of this song's overlay after a confirm. (Per-element clear is the x on each chip below.) |
| SLOT, with the effect name and a drop-down, then a value bar | Shows slot 1's effect (Filter) and its current value ("LP 36%"). The drop-down picks Filter or Filter:92. |
| 2ND FX, with a drop-down | Slot 2's effect (Echo). The drop-down offers the audited list. |
| CLEAN, OVERLAY | Two-state switch. OVERLAY lit orange when the overlay is heard. This switch alone decides what is heard. |

Row two:

| Control | Behaviour |
|---|---|
| Five chips with a colour square and an x: FILTER (orange), AMOUNT (green), FX ON (blue), SETTING (red-orange), STEMS (lime) | The colour is the lane's line on the waveform. The x clears that element. Clicking the chip name turns that element's line on or off on the waveform (each visual addition has its own setting). |
| Status text on the right | "HAND: program" when the overlay owns the controls; when a hand holds a lane it names the lane, and shows "knob still 1 bar -> overlay back" (the sketch's text) with the next bar line. The text becomes a "back to overlay" button while a hand holds a lane (an addition to the sketch; open question 4). |

On the waveform: one thin coloured line per element, in the chip colours (the sketch: filter and amount as value lines, effect on as a short bar at the top, stem mutes as a short bar at the bottom). The red playhead, grid and waveform are unchanged. A controlled knob shows the program's ghost marker beside the hand's value.

Also on the screen:

- The song list gets a TRELLIS column with the same small orange mark (harvesta-screen.png).
- The status bar line at the bottom of the window says "Trellis overlay on" for the loaded deck (harvesta-screen.png).
- Text on the tab says what is recorded: "records Harvesta's own controls" (validation A5), so nobody expects the DB2's knobs to be recorded.

### 4.3 Rules

- One deck at a time in Trellis view. Opening it on another deck closes the first.
- Leaving the view does not turn the overlay off (user, 13 Nov, "yes").
- The song keeps playing through every switch.
- Screen commands go through the one command list, so the Console and tests see them.

## 5. Controller

The X1 MK1 per half has four knobs, FX ON, three FX buttons, two assign buttons and encoders; four layers (normal, SHIFT, HOTCUE, HOTCUE+SHIFT). The mapping is user-editable (HV-048 editor, Learn, saved per unit). The validation found free by default: all eight knobs in the SHIFT layer and both FX ON buttons in the SHIFT layer. No button is free in the normal layer.

### 5.1 Default mapping

| Element | Default control | Notes |
|---|---|---|
| Filter | The X1 half's FX knob that would be the unit's filter amount (dry/wet), **redirected** to the deck's slot 1 while the deck's Trellis view is open | No new control needed: "arm, turn the X1's effect knob as usual" (the user) |
| Effect amount | The dry/wet knob, redirected to slot 2 | See below |
| Effect on/off | The FX ON button, redirected to slot 2's on/off | |
| Effect settings | Knobs 1 to 3, redirected to slot 2's three settings | |
| Stem mutes | SHIFT layer: the four knobs of the half act as stem 1 to 4 mutes, with a switch point (below about 25% mutes, above about 75% unmutes) | A knob used as a switch is a new small action. The same four knobs become stem levels in the second wave. |
| Record | SHIFT + FX ON of the half | Arms and stops for the deck in Trellis view |
| Back to overlay, clean/overlay | Not on the X1 by default (no free buttons). Commands in the keyboard and mapping lists. | |

The slot 1 and slot 2 redirect needs one rule for which half follows which deck. Proposed: the half whose effects unit has the deck assigned; if both halves do, the lower unit; if neither, the knobs stay with the shared unit and the tab shows "assign this deck to an X1 unit to use its knobs". To confirm on the real X1 (open question 7).

Where slot 1 and slot 2 share one half's knobs, the filter is on the half's dry/wet knob and the second effect uses the half's three knobs plus the FX ON button; the second effect's amount uses the SHIFT layer's first knob. This split is a proposal: the mapping editor lets the user change it, and the task T9 settles it on the real X1.

### 5.2 Soft takeover off for recorded controls

x1.rs gives each knob a soft takeover: it waits until the knob reaches the value (`Takeover::take`, TAKEOVER_NEAR 0.03). The user wants "a quick jump to where my hand position is". So:

- For a control that has a recorded lane on a deck in Trellis view, or any control while that deck is armed, the soft takeover is bypassed: the first move past the movement threshold sets the value directly.
- All other controls keep soft takeover as today.
- While overlay values are being written to the slot, the knob's physical position and the parameter will differ. That is normal: the screen shows the ghost marker. The first movement jumps the parameter to the knob.

### 5.3 Rules

- The mapping is per unit and user-editable like the rest (HV-048). Trellis ships a default, not a lock.
- Controls that act on the shared units are unchanged when the view is closed.
- No new hardware, and no software on the DB2 (the user will not buy anything).

## 6. What depends on stage 1, and what can be done before it

**Stated plainly.** Trellis v1 depends on stage 1 (ROADMAP.md: the Combine Pro repository, the engine split out, one state changed only by commands, one timeline with time stamps, parts talking by messages). It also depends on Crate's record model and the content fingerprint (V2-077, V2-017, with V2-021 backups), which ROADMAP.md places in stage 3 itself. It does not depend on stage 2 (the Console and flight recorder), though the flight recorder will help diagnose a bad recording.

### 6.1 What stage 1 gives, and what happens without it

| What stage 1 provides | What Trellis does with it | Without it (on rc37-integration's code) |
|---|---|---|
| Hand input as time-stamped commands on the one timeline | The recorder reads it as "control event: deck, target, value, hand flag, time" | Changes arrive in a batch per screen frame with no sample stamp (rt.rs 804). The stamp is taken on the audio thread when the batch is applied, so it is exact to the block, but a move is up to a screen frame (about 16 ms) later than the hand made it. At 124 BPM that is about 1/30 of a beat. Acceptable, not ideal. |
| One state, changed only by commands | Overlay on/off, record, undo, clear, "back to overlay" are commands, so the app's undo, the Console and tests all see them | They would be ad-hoc UI actions. |
| The tempo map and one timeline | Beat-to-frame conversion in one place | Done per deck from the grid (works). |
| Message boundaries | The player's plan is loaded by message, never by waiting on Crate | A direct hand-over like `Cmd::Grid` today. |
| The command list as an API (V2-088) | Scripts, assistants and tests drive Trellis the same way as the screen | Not needed for the first version. |

### 6.2 What can be done before stage 1

All of this can be written and tested without the engine split, in a separate library or on a branch of the Combine Pro copy:

| Before stage 1 | Why it is safe |
|---|---|
| The Trellis core library: the section's data model, lane evaluation by position, tick and frame conversion, thinning, re-pin, and the hand takeover state machine as pure logic | It takes positions and events in and gives values out; no engine, no screen. Tests are plain input and output. |
| A recorded-event test harness: recorded sequences of control events fed in, expected lane values checked | Needed for every later test. |
| The click-free ramps in stemdeck.rs and the filter smoothing (T3) | Small engine changes that do not need the split. They improve Harvesta 1's own sound too, so they can be made on the Harvesta 1 side after the gig (a decision for Reqs: Harvesta 1 stays parity-first). |
| The effect audit (which effects are repeatable) and the effect id, version and sound-revision table | Reading and bookkeeping. |
| The screen work with fake data (T8) | Widgets and layout against the sketch. |

What cannot be done before: the Crate store side (needs the record spec and the fingerprint), the real recorder (needs the control path in its stage 1 form), the real player and slots in the final engine (they touch `control_block`, which stage 1 will move), the X1 mapping on the final control path. Writing these twice (once before and once after the split) is the cost of starting early. The recommendation is to build the pure parts and the ramps early, and to start the engine parts after stage 1's engine split is stable.

## 7. Work breakdown

Sizes as in ROADMAP.md: S is days, M is 1 to 2 weeks, L is several weeks. These are the planning session's guesses; Dev has not reviewed them.

| # | Task | Size | Needs | Can run alongside | Tests |
|---|---|---|---|---|---|
| T0 | Settle the open questions in section 9 with the user (one short session) | S | None | Everything | The answers recorded in BACKLOG-v2.md |
| T1 | **Trellis core library.** Data model of the section, lane evaluation by position (knob line, step), tick and frame conversion, thinning, re-pin, the hand state machine as pure logic | M | T0 for details | T3, T8 | Unit tests: values at known positions; same output at three tempos; thinning keeps shape within tolerance and under the event cap; re-pin keeps a move on the same sound within 1 ms after a grid shift; state machine runs every row of the table in 3.6 including the 17.3 to 24 example, pause, seek, loop |
| T2 | **Trellis section in Crate's record.** Section layout, version, migration, history, orphans, damaged-section handling, load by fingerprint, write after a pass, grid-changed notice | S to M | Crate record spec; V2-017 | T1, T3 | Round trip; unknown section kept; damaged section loads raw and keeps the copy; file moved or renamed finds the overlay; copy with a new fingerprint finds none; old section migrates |
| T3 | **Click-free ramps.** Stem mute and level ramp, filter smoothing and slew, dry/wet ramp, crossfade for swaps | S | None | T1, T2, T8 | Offline render: a mute and a filter jump produce no sample-to-sample step above the limit; hand mutes behave as decided in open question 6 |
| T4 | **Deck-owned effect slots.** Two slots per deck, instance ownership, chain position (before shared units, before the external branch), deck-beat clock for slot effects, skip-when-idle (bit-identity), effect swap off the audio thread, effect id and version table, the slot-2 effect audit and list | M | Stage 1 for the final form | T1, T2, T3 (design only) | Slot off is bit-identical to no Trellis; two decks run two slots without touching the shared units (the units' state compared before and after); works with the DB2 in external mode with the two external options off; repeat render of Echo and Filter gives the same output; swap is click-free |
| T5 | **The player on the audio thread.** The plan hand-over, evaluation each block from the deck's position, chase after seek, loop repeat, on/off placement inside the block, publishing values to the screen, failure behaviour | M | T1, T3, T4 | T6 design, T8 | Offline render at three tempos and after seeks and loops: each move at the right beat within one block; a missing slot effect plays raw with no gap; killing the player mid-song leaves the raw sound |
| T6 | **Hand takeover in the engine and the X1.** Hand values versus overlay values, per-lane state, still counter in beats played, next bar line, "back to overlay", X1 soft takeover off for recorded controls, redirect of the X1 half's effect controls to the deck's slots while the view is open | M | T5 | T7, T8 | Scripted hand events: jump within a block; hold; return exactly at the bar line; per-lane independence; stems versus slots; pause, seek, loop, SYNC change; soft takeover bypassed only for recorded controls and the others unchanged |
| T7 | **The recorder.** Observation point, stamping, take segments, thinning on stop, snap, undo, clear per element and all, commit to Crate on stop, in-memory buffer, REC arm and flash behaviour | M | T1, T2, T5 | T6, T8 | Record a scripted pass, restart, play: matches the recording; over-record a stretch: only that stretch changes; undo and clear; a crash mid-pass leaves the stored overlay intact |
| T8 | **The screen.** TRELLIS stripe button and its states, the TRELLIS tab (REC, UNDO, CLR, SLOT, 2ND FX, CLEAN/OVERLAY, five chips, status text), lane lines on the waveform, ghost markers, TRELLIS column, status bar text, settings for the pulse and the line toggles, commands for the keyboard | M | Fake data first; real data after T5 | T1 to T7 | Screenshot comparison against the sketch; every state of the stripe button; one deck in view at a time; the view closes and the overlay keeps playing |
| T9 | **X1 default mapping.** Slot redirect, stem-mute knobs (the knob-as-switch action), SHIFT + FX ON as record, the "which half follows which deck" rule, the unit file with the defaults | S | T6 | T8 | On the real X1 on the Yoga: each element reaches its lane; no clash with existing mappings; the mapping editor can change every default |
| T10 | **Recorded loops saved clean.** The per-deck clean tap before the slots (works in external mode), the loop clip and its record, loop overlay time base, playback and re-edit | M to L | T5, T7; the open decision on which deck | None | Record a loop with moves, replay: audio is dry and the overlay applies it; re-record a stretch; same in external mode |
| T11 | **Gate tests, the Yoga cost check, the soak.** The acceptance tests of section 8 as automated and manual runs; a one-hour soak | S to M | T1 to T9 | Runs through the work | Section 8 |

**Order and parallelism.** Three tracks can run at the same time after T0.

- Engine track: T3, T4, T5, T6, T9 in that order.
- Data track: T1, then T2, then T7.
- Screen track: T8 on fake data from the start, joined to the real data after T5.

T7 needs both the data track and the player. T10 comes last and can follow the gate. Everything from T4 on waits for stage 1's engine split (section 6). Total: L (several weeks), as ROADMAP.md says.

## 8. Acceptance tests

The stage 3 gate in ROADMAP.md reads: "A recorded move plays back to the beat after a restart and after the file is moved; clean/overlay switch is click-free." Made concrete below. "Offline render" means the engine run without a sound card on a fixed set of test songs; "on the Yoga" means the real test laptop (X1 Yoga, DX12 only), with the X1s and the DB2 attached for the live ones.

Test songs: a steady 124 BPM song with a verified grid; the same song with its grid shifted by a known amount; a song with stems; a song with no grid; a song with a tempo change. All are test copies, never the user's music files.

| # | Test | Pass condition |
|---|---|---|
| A1 | **Plays back to the beat after a restart.** Record a filter sweep, an effect on/off pair with an echo amount and a setting, and a stem mute. Stop. Quit Harvesta. Start it, load the song, play from the same start | Each move starts and ends within one audio block (about 11 ms) of where it was in the recording, and the sound matches the recorded take's sound. The overlay is on with the indicator pulsing. |
| A2 | **After the file is moved.** Move and rename the song to another folder, and to another drive. Re-open | The overlay is found by fingerprint and plays as in A1. A copy re-encoded to a different file gets none and plays raw. |
| A3 | **Tempo.** Play the song at three tempos (for example -6%, 0, +6%, and with SYNC to another deck) | Each move stays at the same musical position (the same beats). |
| A4 | **Grid edit.** Shift the grid by a known amount, then re-play | The moves stay on the same sound within 1 ms; the change is one undoable step; undo restores the old section. A song with no grid uses audio time and says so. |
| A5 | **Clean/overlay switch is click-free.** Toggle during a loud passage with the filter well closed, the echo on, and a stem muted. 20 toggles at random positions, offline and live on the Yoga | No sample-to-sample step above the limit measured on the same passage played without a toggle plus a fixed margin (to be set by Dev, proposed 6 dB), and no click heard in a listening check. The switch takes about 30 ms. |
| A6 | **Overlay off is bit-identical.** Render the same song with no Trellis, and with an overlay present and switched to clean | The two outputs are identical to the bit. |
| A7 | **Hand takeover.** Scripted hand events against a playing overlay, offline and then on the real X1 | The value jumps to the hand within one block (and slews about 5 ms). It stays. After one still bar it returns at the next bar line (within one block). The example of section 3.6 (stop at 17.3, back at 24) holds. Per-lane independence holds. "Back to overlay" returns at once. Soft takeover is off only for recorded controls. |
| A8 | **Hand takeover under stress.** The same with a pause, a seek, a loop, a SYNC tempo change, and a track change in the middle | The still counter ignores pauses and seeks, loops repeat, nothing sticks; ejecting resets everything. |
| A9 | **Loops.** Play a song with an active loop (4 and 8 beats) across a recorded filter sweep. Leave the loop | The curve repeats each pass; leaving the loop continues from the true position. If T10 is in the gate: record a loop with moves, replay, re-record a stretch, and the loop audio is dry, the overlay applies the moves, and effects are never baked in. |
| A10 | **Two decks.** Two songs with overlays play at once, each with its own filter and echo. Shared X1 unit effects are used by hand meanwhile | Each song gets its own filter and effect. The shared units' state is unchanged by the overlays. The deck already playing keeps its second effect when the cap is full; the other gets an amber indicator, with sound uninterrupted. |
| A11 | **External mixer.** The DB2 attached with its channel in the path and the two External options off | Slot effects and stem mutes act on the deck's output before the DB2. The DB2's own EQ and fader work on top. |
| A12 | **Failure.** A slot effect missing; a damaged section; the player killed in the middle; a version with a newer sound revision | Raw sound with no gap in each case. The indicator is red or amber with a one-line reason. Nothing is deleted. |
| A13 | **Recorder.** Ten minutes of wiggling a knob; undo; clear one element; a crash mid-pass | The stored lane stays under the event cap and keeps its shape; undo and clear work; the stored overlay survives the crash. |
| A14 | **Processor cost on the Yoga.** Four decks playing (two stem decks, two track decks) with the X1s attached, ten minutes each: (a) no overlays; (b) overlays on two decks, filter only; (c) overlays on two decks with the echo; (d) the same with the hand moving the knobs. Record the average and worst audio callback time and the number of late callbacks, as in measurement M3 | Proposed: the filter-only overlay adds no more than about 1 percentage point of average load per deck, an echo no more than about 3, and no new late callbacks compared with (a). Four key-locked stem decks already overload one audio thread (M3, 13 Nov), so that case is outside this gate until stage 5 spreads the work across cores. The numbers are to be agreed with Dev. |
| A15 | **Soak.** One hour with random overlays, switches, takeovers and seeks across four decks | No glitch beyond the baseline and no memory growth. |

Manual listening checks accompany A1, A5 and A7. Screenshots are compared with the sketch for the screen (T8).

## 9. Risks and open questions

### 9.1 Risks

| Risk | Why it matters | Answer in this specification |
|---|---|---|
| Trust: "what you hear is the track" | A DJ who forgot an overlay plays something they did not intend | The flashing indicator, the CLEAN/OVERLAY switch, overlay off bit-identical, and a status text that says who holds each control |
| Recording accuracy before stage 1 | A move is stamped up to a screen frame late | Stamp on the audio thread; accepted for the first version; exact once stage 1 delivers stamped commands |
| Effects that do not replay identically | LFO and noise effects follow the master clock or free-run | Plain filters in slot 1; an audited list for slot 2; the deck's own beat as clock |
| Hand detection on knobs that cannot sense touch | Jitter can look like a hand; a real hand can look still | A movement threshold and a stillness wait, both settings; "back to overlay" as the escape; to tune on the real X1 |
| Soft takeover off causes a jump | The user asked for it, but a sudden jump on a loud effect is audible | A 5 ms slew only to avoid a click; the ghost marker shows where the program is; the user's own reading, to confirm |
| X1 redirect takes the shared unit away | While the view is open the X1 half's effect knobs act on the slot, not the unit | Only while the view is open; one deck at a time; shown on the tab |
| Grid edits drifting the overlay | A corrected grid would shift every move | Re-pin by audio position (section 2.4), one undoable step |
| Click on ramps changing Harvesta's feel | A ramp on every mute is a change from Harvesta 1's sound | Open question 6 |
| Load on the low-spec laptop | Slot effects add processor cost; four stem decks already overload one thread | Idle slots cost nothing; a cap on second effects; the A14 check; blocks spread over cores arrive in stage 5 |
| Crate's record is not ready | Storage cannot be tested without it | T2 follows the Crate spec; T1 and T3 do not wait |
| Early engine work done twice | Slots and player touch code that stage 1 moves | Build the pure parts and ramps first; start the engine parts after stage 1 |
| Scope creep toward a DAW | The user wants production features eventually | The five elements only until the first version is in use (the user's own order) |
| Effect bookkeeping | Built-in effects have no ids, versions or sound revisions today | T4 adds the table |
| Name | "Trellis" is a common word | No trademark is checked or wanted (user, 13 Nov) |

### 9.2 Open questions

Answers recorded by the user stand. These are the points this specification could not settle from the record.

| # | Question | Proposed answer used above |
|---|---|---|
| 1 | **Named versions per song.** Still undecided by the user ("we'll have to think about that"). The first version has one overlay per song, and the data form keeps a list so versions can be added without a migration. Does the user want named versions before the second wave, and chosen per song, per playlist or per setup? | One overlay, a list in the data |
| 2 | **Does "no automatic smoothing" mean only musical smoothing?** The 5 ms slew exists only to avoid a click. | Yes |
| 3 | **A song that always starts clean.** The overlay always starts on. Should a song be able to remember "start clean"? | Always starts on |
| 4 | **Showing the clean/overlay switch and "back to overlay" in the normal deck view.** The sketch shows them only on the TRELLIS tab. A DJ with the view closed has no way to hear clean except opening the tab. | A mappable command always; the status text becomes a "back to overlay" button; a shift-click on the TRELLIS button toggles clean/overlay (an addition to the sketch) |
| 5 | **Where the five elements live in slot terms.** Filter in slot 1; amount, on/off and settings on the second effect. Is that what the user meant by "effect settings"? | As in section 1.1 |
| 6 | **Does the stem-mute ramp apply to the DJ's own mute presses too?** | Yes, one code path |
| 7 | **Which X1 half follows which deck**, and is a knob acceptable as a stem-mute switch (otherwise stem mutes are screen-only in the first version)? | The unit-assignment rule of section 5.1; knob as a switch |
| 8 | **Recorded loops: which deck's sound and moves?** The loop recorder takes the main mix; a clean loop is per deck. | The deck the loop is of |
| 9 | **A button press as a hand move.** After a stem is unmuted by hand against the overlay, the overlay takes it back one still bar later at the next bar line. Is that right for buttons as well as knobs? | Yes |
| 10 | **The effects list for slot 2 beyond Echo.** The audit decides; the user may have favourites (reverb, flanger). | Audit first |
| 11 | **Bar means four beats** from the grid's first beat, with no meter field. Is that enough for the user's music? | Yes for the first version |
| 12 | **Stage order.** Should the ramps (T3) be given to Harvesta 1 after the gig, so v1 also stops clicking on stem mutes? | Reqs to decide |
| 13 | **Cost numbers and the second-effect cap** (A14), set by Dev after the first measurement on the Yoga. | As proposed |
| 14 | **The visual additions' own switches.** The pulse and each element's line have on/off settings. May the pulse be fully off, or does a minimum stay (design A12)? | A minimum stays |

## 10. Related files

- C:\Claude\ArtCraft\Harvesta\reference\requirements\NAMES-v2.md
- C:\Claude\ArtCraft\Harvesta\reference\requirements\ROADMAP.md (stage 3)
- C:\Claude\ArtCraft\Harvesta\reference\requirements\TECH-STRATEGY.md (section 2)
- C:\Claude\ArtCraft\Harvesta\reference\requirements\MODULES-v2.md (the user's decisions on controller cues)
- C:\Claude\ArtCraft\Harvesta\reference\requirements\BACKLOG-v2.md (V2-076, V2-077, V2-017, V2-021, V2-036, V2-079)
- C:\Claude\ArtCraft\Harvesta\reference\research\v2\controller-cues-design.md (design study and validation pass)
- C:\Claude\ArtCraft\Harvesta\reference\design\trellis-deck.png and harvesta-screen.png (screen sketch), fc.py (tokens)
- C:\Claude\ArtCraft\Harvesta\reference\requirements\specs\crate-record.md (the Crate record, written in parallel)

## Built: Trellis core logic T1 (14 Nov, DEV2; results in [trellis-core-t1-results.md](trellis-core-t1-results.md))

A stand-alone library with grid and ticks, the section model with validation, position-based lane evaluation with an allocation-free block cursor, thinning, grid re-pin with the anchor check, and the per-lane follow/hand/still machine. All 30 unit tests on this spec's T1 list pass. Decisions taken by V2.0 REQ on its seven questions:
1. **Event cap:** a density cap of 400 events per 16 bars, not 400 per song; if a take still exceeds it, the take is kept coarser and the user sees a warning.
2. **Tolerance:** the combined rule (1% of the value or 1/16 beat, whichever binds) is accepted; an error near 1% on steep parts is inaudible.
3. **Return timing:** "at or after" the bar line is kept. A knob that stops on beat 16 returns at beat 20: one bar of stillness ending exactly on a bar line returns there, which matches the user's "has not moved for 1 bar ... on the next bar line".
4. **Loops with no bar line inside:** the loop start counts as a bar line for the return.
5. **Seek while still:** the next bar line is taken from the new position. Confirmed.
6. **Segment edges get audio anchors** at both ends, like events.
7. **Segment edges on switch lanes** are changes, placed by the player like events.

**Follow-ups built (14 Nov, DEV2):** answers 1, 4 and 6 are in the library with tests (34 pass). A ten-minute fast wiggle now keeps 7,151 events, at most 386 in any 16 bars, within tolerance. Note on answer 2, accepted: on a steep move a single point can be up to 10% off in value while within 1/16 beat in time (about 30 ms at 124 BPM), which is the combined tolerance working as intended.

## Measured: stretch delay and stem mutes (M1, 14 Nov, mini PC; results in [m1-stretch-results.md](m1-stretch-results.md))

With key lock on, a stem mute applied before a single stretcher (mix the stems, then stretch) is heard 75 to 280 ms late depending on the engine and tempo. With one stretcher per stem it lands within the next block (at most 10.7 ms). Decision for Trellis (V2.0 REQ):
- **Recorded stem mutes are applied early by the stretcher's reported delay.** Trellis knows its moves in advance, so the player schedules each recorded mute ahead by exactly that delay and it is heard on the beat with no extra processor cost. This is the default.
- **Live hand presses** of a stem mute still carry the delay with one shared stretcher. One stretcher per stem removes it but costs about four times as much per stem deck; that choice belongs to the engine work in stage 5 (multi-core), measured on the Yoga, not to Trellis.
- The default engine stays Signalsmith (as in Harvesta 1) until a listening round. Bungee is cheaper (0.39× the cost) but 160 ms slower to respond; Rubber Band R3 costs 4.65× for only 11 ms less delay.

## Built: click-free ramps, T3 (14 Nov, DEV2; [trellis-ramps-t3-results.md](trellis-ramps-t3-results.md))

Every ramp in section 3.5 is built and click-free in offline renders against a stated measure (largest sample step and second difference around each change, compared with the same passage 6 dB louder); every hard version is caught, every ramped version passes; clean, and an effect ramped off, are bit-identical to the raw sound. 8 tests pass. Settled values: stem mute and level 7 ms linear; the filter follows the overlay across each block and slews over 5 ms after a seek or a hand jump, with its coefficients updated every sample during the slew (every 16 samples clicked); second effect 10 ms wet ramp; clean/overlay 30 ms crossfade; effect swap 20 ms crossfade. Still to do: the engine wiring (T4, T5) and a listening check on the Yoga.

**Check on the early scheduling (14 Nov, Dev, mini PC; addendum in m1-stretch-results.md).** Signalsmith and Bungee report their delay correctly (measured minus reported within about 1 ms at every speed and after a speed change), so recorded stem mutes are scheduled early by the reported figure. Rubber Band R3's reported figure (42.7 ms) is not its delay for input-side changes (measured 72 to 97 ms); if Rubber Band is ever used, Trellis must use a per-speed measured table instead, checked on the Yoga. Priming the stretcher before a cue does not shorten the delay; only reading ahead by the reported delay hides it.
