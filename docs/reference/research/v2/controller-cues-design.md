# Controller cues (proposed name: Trellis): design study

Design study, 13 Nov 2026. Names as in [NAMES-v2.md](../../requirements/NAMES-v2.md). Nothing here is built or decided. Statements marked **(A1, A2, ...)** are assumptions, collected in section 8.

## Summary (10 lines)

1. The user's idea: every effect, filter, dial move or added sound that shapes a track is stored as controller code beside the song, never in the file. Other apps play the raw file; Combine Pro plays it with the code applied.
2. Proposed name: **Trellis**, with "controller cues" kept as its plain description. A track's trellis is a frame of **lanes** that grows beside the track and never touches it.
3. A trellis belongs to one track (found again by content fingerprint plus path) and travels with it. It is stored in Crate's own store, so music files and tags are never touched.
4. Five kinds of lane: parameter moves (curves), effect regions, discrete actions, layered sounds from Crate's Sounds shelf, and a treatment fixed to a recorded loop.
5. Time is kept in beats against the track's grid, plus an audio-position reference, so a trellis follows tempo, SYNC and key lock, and survives a grid correction.
6. It is recorded live ("arm, play, move the knob") or drawn on the waveform, with overdub, undo and several named versions such as "club" and "warm-up".
7. It is not a second engine. Its events are the same commands and parameter events as performance capture (V2-065), played by the same blocks as live play; the only new thing is a track-relative time base.
8. Safety: the badge on every deck shows when a trellis is active, "hold to hear raw" is one press, a trellis can never stop the music, and any failure falls back to the raw track.
9. First version: three kinds of curve (filter, 3-band EQ, volume) plus stem levels, recorded live, played back, on/off, one version. It needs only slice 1; effect regions and sounds need the block graph (slice 3) and Crate's shelves.
10. Biggest risks: trust ("what you hear is the track"), grid drift, effect version drift, load on the low-spec laptop, and creep towards a DAW. Section 8 lists them with answers.

## 1. The concept in plain words

A **cue** marks a place in a song. A **controller cue** is a cue that also carries what the DJ's hands did there: a filter sweep, a dip in the bass, a slow build-in, an extra kick. Those moves are saved as data beside the song and played back with it.

The user's rule, kept exactly: the music file is never changed. Play the same file in any other app and you hear the raw song. Play it in Harvesta and you hear the song with its trellis, because Harvesta reads the data and applies it live through its own blocks.

### How it differs from what already exists

| Thing | What it is | Time base | Belongs to | How the trellis differs |
|---|---|---|---|---|
| Ordinary cues and loops | Markers and playhead repeats. They change where you are, not how it sounds. | Track position | One track | A cue is a place. A trellis is what happens to the sound around places. A trellis may switch a loop on or off, but cues and loops stay in Crate as they are. |
| Performance capture (V2-065) | Every command of a whole performance, across decks and tracks | Engine clock | One performance | A trellis is one track's layer. It belongs to the track and is replayed in every future performance. Same event format; different owner and time base (section 6). |
| Track enrichment (V2-055) | Facts the machine works out: grid, sections, key, stems, each with a quality level | Track position | One track | Enrichment is analysis, can be recomputed and improves by itself. A trellis is the user's creative intent and is never overwritten by analysis. It depends on enrichment (grid, stems, sections) but never feeds back into it. |
| Warp map (V2-037) | Grid markers that make a track's beats steady, optionally rendered to a new file | Audio samples to beats | One track | A warp map changes timing. A trellis never changes timing. A beat-anchored trellis works unchanged on the original, on a warped rendered copy and on a live-warped track, because beats are the shared coordinate. |
| Drum fill (V2-056) | Fills made on cue at play time, from the track's drum stem or a kit, driven by a dial | Track grid | A deck | A fill is generated live and differs each time. A trellis holds fixed, repeatable content. A fill the DJ likes can be kept into the trellis as sound placements. |
| Mastering (HV-090) | Final processing of the whole output, or of a file in Crate's editor | Output | The mix | Mastering shapes the finished mix. A trellis shapes one track before it reaches the mixer channel. They stack and never replace each other. |

### What it is not

- Not a recording of the sound. It stores moves, not audio (except a loop recorded fresh from a live source, section 2e).
- Not a DAW: no arranging, no multitrack, no tempo editing (section 8).
- Not a new product with its own screen. It is an extension of Harvesta (charter rule 5, with its own on/off setting), with its data in Crate and one addition to the Kit's block contract. Per charter rule 1 the work is split in section 9.

### The proposed name

**Trellis.** In a garden a trellis sits beside the plant, gives it shape, and can be removed without harming the plant. It fits the farm theme (Harvesta, Combine, Crate) and it does not collide with any name in NAMES-v2.md. "Controller cues" stays visible as the description everywhere it is introduced: "Trellis (controller cues)". Vocabulary that follows: a track's **trellis**, made of **lanes**, saved as **versions**. No trademark has been checked (same caveat as NAMES-v2.md note 2). Alternatives if the user prefers: **Graft** (attached to the plant, travels with it) and **Dressing** (as in top dressing).

## 2. The data model

### 2.0 The trellis and its lanes

A **trellis** is one named version of the treatment for one owner. The owner is normally a track. It can also be a clip in Crate (section 2e).

| Field | Meaning |
|---|---|
| Owner | Track: content fingerprint plus path (V2-017). Clip: Crate clip id. |
| Name and version | "club", "warm-up", "default". Several per owner; one is the default. |
| Format version | Version of the trellis format itself, for migration (section 5). |
| Grid revision | Which revision of the track's grid (V2-036) the positions were written against. |
| Time lock | Beats (default) or audio (per lane, section 2.1). |
| Origin | Recorded, drawn, copied from another track, imported from a file, or kept from a performance. |
| Lanes | A list, each one of the five kinds below. |
| Notes and colour | For the user. The colour is a visual addition and has its own on/off setting. |

Each lane has: a kind, a target, an on/off switch (mute), a time lock, and its content. Lanes never reach into each other. Targets are written relative to the deck ("this deck's filter", "this deck's bass stem"), so the same trellis plays on deck 1 today and deck 3 tomorrow.

### 2.1 Time base, for all kinds

| Question | Answer |
|---|---|
| What is stored? | Each position is stored as **beats on the track's grid** (the primary, because the meaning of a move is musical: "the bar before the drop"), together with the **audio sample position at the time it was written** (the reference, because a hand-played move was timed against what the DJ heard). |
| Grid corrected later? | The grid has revisions. When Crate sees a trellis written against an older revision, it converts each position from the old beat, through the old grid, to the audio position, then through the new grid to a new beat. The move stays on the same sound. A choice then offers "snap to the new grid" for quantised items. The old grid revision stays in Crate's history so this is always possible. **(A1)** V2-036 keeps grid history. |
| Another tempo? | Beats move with the tempo, so a 16-beat build takes 16 beats at any speed. The trellis is a function of the track's musical position, so it follows tempo changes, SYNC and the pitch fader with no extra work. |
| Key lock? | No effect on timing. Layered sounds have a pitch rule (section 2d): by default they follow what the track does, so they stay in tune with it. |
| Track has no grid? | The lane falls back to audio time lock (samples). Such lanes do not follow a later grid, and Crate says so. |
| Lane-level choice | **Beats** (default) or **audio**. Audio suits a move tied to a sound in the recording rather than to the music, such as a spoken word. |
| Sample rate | Positions are stored at the file's own sample rate. The engine converts at load. |

### 2a. Continuous parameter moves (breakpoint curves)

For filter sweeps, an EQ dip in the bass, volume build-ins, and stem level trims.

| Field | Meaning |
|---|---|
| Target | A parameter address: either a built-in deck parameter (filter, EQ band, gain, a stem's level) or a parameter of an effect region's block (by the block's stable parameter id, section 6). |
| Points | A list: position (beats plus audio reference), value in the parameter's own units, and the shape of the segment that leads to the next point. |
| Shape | Hold (step), straight, curved (one tension value), or smooth (S-shaped). The curve is drawn in the parameter's natural scale as the block declares it: frequency curves are logarithmic, level curves in decibels. A sweep therefore sounds even. |
| Range of effect | The lane controls the parameter only from its first to its last point. Outside that, the control belongs to the panel or the hand. This is deliberate: a trellis never leaves a knob permanently locked. |
| After the last point | Hold the last value until the lane ends (default), or glide back to the panel value over a set number of beats. |
| Density | Recorded moves are thinned to the fewest points that keep the shape, and the number of points per lane is capped. |
| Smoothing | The engine turns the curve into short parameter events, each stamped with its time. The block smooths between them. A jump in value (after a seek) is slewed over a few milliseconds so it never clicks. |

### 2b. Inserted effect blocks active over a region

| Field | Meaning |
|---|---|
| Block reference | Block id, block version, and a sound revision (section 2.2). |
| Settings | The block's complete saved state at the time of writing. The block's own parameters may also have move lanes (2a) targeting it. |
| Region | Start and end in beats. |
| Edges | A short fade in and out between dry and processed. Done by the layer's own wrapper, so a block does not have to implement it. Length is a setting, default a few tens of milliseconds. |
| Mix | A region-level dry/wet amount, held by the wrapper (separate from any wet/dry control the block has). |
| Chain order | Where this region sits among other regions on the same deck. |
| Tail | Whether the effect's tail rings out past the region end (default yes) before the block is bypassed. The block reports its tail length. |
| State on entry | The block is reset when a region starts (default), so a reverb does not carry old sound in. |

If two regions overlap, they run in series in chain order. A deck's trellis has a cap on simultaneous blocks, set from the measured budget (section 4).

### 2c. Discrete actions at a position

| Field | Meaning |
|---|---|
| Position | Beats (plus audio reference). |
| Action | An allowed action only (list below). |
| Arguments | For example loop length, jump distance, which stem. |
| Fire rule | Fires only when the playhead moves forward through it at normal speed. After a seek the state actions are chased (section 4), the triggers are not. |

Allowed actions: loop on with a length; loop off; stem mute, unmute and solo; a stepped (non-curve) parameter change; effect region on and off is done by 2b, not here. **Jump** (to a position, or forward or back by N beats) is allowed but sits in the third tranche, and it is the main creep risk (section 8). Actions that change the deck's identity or stop it (load, eject, play, stop, tempo change, key change) are never allowed in a trellis. **(A2)** This list is the user's call, see open questions.

### 2d. Layered sounds from Crate's Sounds shelf

For "the song doesn't have enough kick, so layer a thicker bass line".

| Field | Meaning |
|---|---|
| Sound | A Crate sound, by its content fingerprint (plus a name). The trellis holds a pointer, never a copy. Trims and settings are on the placement, so the sound file is untouched. |
| Placement | Either single placements (beat position, length) or a **pattern**: a step grid of N steps per bar between a start and an end beat, in the same pattern format as the drum machine block (V2-068), so one editor serves both. |
| Level | Gain, per placement or per lane, with its own move lane if wanted. |
| Pitch | "Follow the track" (default: moves with the track's key lock and pitch, so it stays in tune), "follow key only" (shifts to match the track's key, V2-055), or fixed. |
| Tempo | One-shots play at native speed, triggered on the beat (default for kicks and hits). Loops and bass lines are time-stretched to the track's current tempo with key lock, so they stay locked through SYNC changes. |
| Alignment | A fixed nudge in milliseconds for sounds with a slow attack, so the transient lands on the beat. |
| Target | See below. |
| Ducking (optional) | The track's own lows dip a little when the layered sound hits, so a thicker kick does not just add mud. Same idea as the Pattern Player's ducking. |
| Voices | A cap on simultaneous layered voices on a deck, set from the budget. |

**Per-stem targeting.** If the track has stems (HV-084), each sound lane chooses a bus:

| Target | Effect |
|---|---|
| Into a stem (drums, bass, vocals, other) | The sound joins that stem before the stem's own processing. The DJ's stem faders, a stem trim lane (2a) and a stem mute all treat the layered sound as part of that stem. Use for "thicker bass": put it in the bass stem and a bass dip lane dips both. |
| After the stems, on the deck bus | The sound is mixed in last, unaffected by stem moves. Use for a crash or a riser. |
| Replace | A stem mute action plus a sound lane: mute the track's kick region and put your own there. Two lanes, not a special case. |

A track without stems offers the second target only.

### 2e. Treatment of a recorded loop (loop record with filters fixed to it)

The user's case: record a loop and have its filters affixed to it.

- A recorded loop is saved by Crate as a **clip** on the Sounds shelf, with a link back to its source track and region and to the deck it came from (V2-074).
- The loop is **recorded dry** (default) and its filter and effect moves are captured as the clip's **own trellis**. The clip stays dry in Crate; the trellis rides with it. **(A3)** Harvesta 1's loop recorder records wet; recording dry plus a trellis is the proposal for Harvesta 2 and is an open question.
- The trellis owner is the clip. Its time base is the **clip's own beats**, with a stated loop length. Everything wherever the clip plays gets the treatment: a sampler deck, a remix slot, the drum fill tool, another track's trellis as a sound lane (2d).
- Lanes on a loop repeat on every cycle by default. "Evolve over N passes" (a filter that opens over eight passes) is later.
- **Freeze** is a Crate editor action: render the clip with its trellis into a new clip file, original dry clip kept. Use it to hand a loop to a tool that does not read trellises.
- If the loop is recorded from a live input (not pointing back to a track) it is real audio, saved as a new file in Combine's data folder, as any recording is.

### 2.2 Block identity and version, for repeatable playback

Every block reference in a trellis records:

| Field | Why |
|---|---|
| Block id | A stable, reverse-style id such as the maker's name plus the block's name. Never a display name. |
| Block version | The released version. |
| Sound revision | A counter the block's author raises only when the **audible behaviour** changes (a filter curve is retuned). Software updates that do not change the sound leave it alone. This is what decides "will it sound the same". |
| State schema version | For migrating the saved settings. |
| State blob and hash | The complete settings. The hash lets Crate detect drift or damage. |
| Parameter ids | Stable ids, never names, for every move lane that targets the block. |
| For outside plugins | Format (VST3, CLAP), plugin id, the plugin's version string and its saved state. Plugins are the user's own copies (NAMES-v2.md, plugin). |

Playback is repeatable when the same block id, sound revision and state are present: same trellis, same input, same output, within floating-point tolerance. The test bench checks this with offline renders (section 6). **(A4)** Bit-exact output across different processors is not promised.

## 3. How it is authored

| Way | How it works |
|---|---|
| **Record live** ("arm, play, move the knob, it is written") | Arm a deck's trellis. Press play (or start from a chosen position, with an optional count-in). Every move of a trellis-recordable control, from a controller or on screen, is written to a lane as the track plays. Stop, and the moves are thinned into a few points. |
| What can be recorded | The deck's trellis effects (filter, EQ, gain, any effect regions), stem levels, and any mapped control a mapping points at a trellis target. A hardware mixer's own analogue knobs cannot be recorded, because they act after the sound has left Harvesta. **(A5)** With the Xone:DB2 as an external mixer, a trellis filter or EQ is Harvesta's own insert *before* the DB2 channel. It does not move the DB2's knobs. |
| Recording modes | **Touch** (default): a lane is written only while the control is moving, the rest of the lane is kept. **Latch**: writing continues from the first move until stop. **Replace**: a punch in and out over a chosen range. |
| Quantise | Off for curves by default. On (to a chosen beat division) for discrete actions and layered-sound placements. |
| **Draw and edit** | On the waveform, lanes sit under the track. Click to add a point, drag to move, drag a segment to curve it, select a range to copy, nudge, scale or delete. Drag an effect from the block list onto a range to make a region. Drag a sound from Crate's browser onto a beat to place it. Everything snaps to the grid on request. |
| **Overdub** | Record a second pass on top. Touch mode replaces only where the control moved. Each pass is one undo step. |
| **Undo and redo** | Every edit is a command on the one command list (backbone decision 1), so undo and redo come for free and are shared with the rest of the app. Undo works across a whole recording pass. |
| **Versions** | A track can hold several named versions ("club", "warm-up", "radio"). One is the default. Choose per track on load, or per setup or playlist (see A6). "Raw" always exists and is not a version: it is the trellis off. |
| **Copy to another track** | Copy lanes to another track, positioned by an anchor: the first downbeat, a section start from V2-055 (intro, drop), or a chosen bar. Lane shapes keep their beat length. Effect and sound references come with them. Useful for a "slow build-in" used on many tracks. |
| **Templates** | A saved trellis shape ("8-bar build", "bass dip on the break") can be applied to any track at any anchor. Same machinery as copy. |
| Where edits happen | In Harvesta (the waveform) and in Crate (prep view). Both write through Crate's own interface, so there is one writer. During a performance Harvesta buffers a recording pass in memory and commits it when the pass stops, because Crate does not act as a writer during a performance (V2-001). **(A7)** |

## 4. How it plays

### Where it sits in the block graph

```
 deck source (track, or stem deck)
        |
   per-stem inputs  <-- layered sounds targeted "into a stem"
        |  stem level moves, stem mute actions, stem effects
        v
   deck sum  <-- layered sounds targeted "after stems"
        |
   TRELLIS INSERT CHAIN (effect regions, filter, EQ, gain: before the mixer channel)
        |
   mixer channel (Harvesta's own, or a USB output pair to an outside mixer)
```

The trellis chain is made of ordinary blocks in the engine's graph. It is the first thing after the deck, so the DJ's channel controls (internal or external) act on the treated sound. The trellis is a client of the engine: a small **trellis player** reads the plan and sends commands. It owns no sound code.

### How a trellis is evaluated

The trellis is a **function of the track's position, not a list of events fired on a clock.** At every audio chunk the player asks: where is the playhead, in beats? What is each lane's value there? It then sends the resulting commands, stamped on the engine clock (backbone decision 2). This is what makes scratching, jumping, looping and SYNC behave sensibly:

| Situation | What happens |
|---|---|
| **SYNC and tempo changes** | Nothing special. Positions are in beats; the clock and the deck handle tempo. |
| **Loops** | The playhead repeats, so the curve repeats. A ramp inside a loop restarts each cycle. ("Evolve over passes" is later.) |
| **Jumps, hot cues, seeks** | The curve value at the new position is used at once, slewed over a few milliseconds to avoid a click. State actions (loop on, stem mute) are chased to what the lane says is true at that position. Trigger actions and sound placements are not fired for positions skipped. An effect region the playhead lands inside starts cold, with the fade in. |
| **Scratching and reverse** | Moves and effect regions follow the playhead, backwards too. Layered sounds are silent unless the playhead moves forward at roughly normal speed. **(A8)** |
| **Pitch and key lock** | Layered sounds follow the track's pitch rule (section 2d). Moves and regions are unaffected. |

### Live hands and a recorded move

A control has three possible owners, strongest first: the **hand**, the **trellis**, the **panel value**. The screen shows two markers on a controlled knob: where the real knob is and where the trellis says it should be.

| Mode | What happens when the DJ moves the knob |
|---|---|
| **Override, then return** (proposed default) | The first real movement takes over at once (smoothed over a few milliseconds). When the knob has been still for a set time (default two beats) the control glides back to the trellis over a set time (default one beat). |
| **Latch** | The hand keeps the control until the DJ presses "resume" on that lane. |
| **Trim** | The knob is an offset on top of the curve. Useful for controllers with no position feedback. |

The mode is a setting, per lane group. There is also a global "release all" and a per-lane mute. **(A9)** The X1 MK1 and the DB2 are assumed not to have touch-sensitive knobs, so takeover is detected by movement, not touch.

### Processor budget and bypass

- A trellis block only exists in the active path from a little before its region starts to a little after it ends. Outside that, it is bypassed and costs nothing.
- Moves on existing parameters cost essentially nothing. Effect regions and layered sounds cost real processor time.
- Every block, as always, runs inside its time budget and is bypassed on overrun. **The trellis adds no new way to stop the music.** If a region's block overruns, only that region is bypassed, the badge turns red, and the raw track plays through.
- If the laptop is tight, load is shed in this order: layered sounds first, then heavy effect regions, then light effects. Curves are never shed. **(A10)**
- **Admission check:** when a trellis is loaded (or when a set is prepared), the Hub's performance check adds its measured cost to the deck's budget and says "fits" or "heavy" before the gig. A heavy trellis can be **rendered to a file** (section 5) so it costs nothing at play time. This is the main answer for the low-spec laptop (HV-086).

### Delay compensation

- The first version allows only zero-latency blocks in a trellis (gain, filter, EQ). Others come with the block graph.
- Later, any latency added by a trellis block is **fixed for the deck, whether the trellis is on or off**: the engine's delay compensation holds the deck's path at its worst-case latency, so switching the trellis on or off, or a region starting, never shifts the beat. The badge shows the added milliseconds so the DJ knows the cue and monitor path is later by that much.
- Layered sounds are placed on the clock sample-accurately, with any alignment nudge added.

### The visible indicator: always know a layer is active

| State | Deck badge |
|---|---|
| No trellis for this track | No badge |
| Trellis present, off | Grey badge with the version name |
| Trellis on | Lit badge with the version name |
| A lane is held by the DJ's hand | Amber, with "hand" |
| Degraded (a block is missing, overran or was substituted) | Red, with a one-line reason |
| Rendered copy playing | A different glyph: this is a rendered file, not a live trellis |

Controls:
- A **per-deck on/off** for the trellis.
- **Hold to hear raw:** while held, the deck plays the raw track (the trellis is bypassed with a short crossfade), then returns. Good for the quick check "is that me or the track?".
- A **global off** for all decks.
- A setting for what a loaded track does: **on**, **off**, or **ask**. Proposed default is on (the user's intent: "when you play it in Harvester, you're playing it with all of the effects") with the badge flashing on load. **(A11)**
- The badge is a visual addition and, under the standing rule, has its own on/off setting. A very small minimum remains, the deck title takes the badge colour, so the safety cue is not lost completely. **(A12)** Open question.
- The lane strip under the waveform is another visual addition, with its own on/off setting.

## 5. Storage and portability

### Where it lives

- In **Crate's store**, in its own table, keyed by the track's **content fingerprint** (V2-017) and not by path, so a moved file keeps its trellis. The path is stored as a hint.
- Never in the music file, never in tags, and never next to the music file in the music folder. Crate remains the only way modules reach audio files, and the only holder of per-track data.
- Separate from enrichment data (V2-055) so analysis can be redone without touching a trellis.
- Each save keeps a short history, so a recording pass or an edit can be undone across sessions.
- Crate takes an automatic backup before any import (V2-021).

### The sidecar file ("trellis file")

A portable file for backup and for moving between the user's laptops (v2 is one user with several laptops). **(A13)** Extension and exact format are decided at spec time.

| Part | Content |
|---|---|
| Header | Trellis format version; the track's fingerprint; the track's title, artist, duration and sample rate, for human matching; the grid revision and a snapshot of the grid so a different laptop can re-pin it. |
| Body | The trellis: lanes, points, regions, placements. |
| Block references | Id, version, sound revision, state hash, and the state itself. |
| Sound references | Crate sound fingerprints. |
| Bundle form | Optional: a folder holding several trellis files plus copies of the Sounds and clips they use (so a laptop that does not have the sound can still play it). |
| Check | A hash over the file, so damage is detected. |

Rules: the file is written to an export folder chosen by the user. Import matches by fingerprint. A trellis for a track the laptop does not have is kept as an "orphan" and attaches when the track arrives. Import never overwrites silently: it adds a new version ("imported from <laptop>, <date>").

### Export to rekordbox, Traktor or Serato

Nothing carries. Their libraries have no place for it, and the standing rule forbids writing it into the files. The export report from Crate (V2-075 rule 2) lists "trellis not carried" for each affected track. One optional extra, per export and chosen by the user: **render to a new file** (below), exported as an ordinary new audio file. The original is untouched and the rendered file is clearly labelled in Crate as derived from the original and a named trellis version.

### Render to a new file

- Played offline through the same engine (seam 4, step 7 of the order of work) into a new lossless file in Combine's own data folder, on Crate's Recordings shelf with a link back to the track and the trellis version.
- Timing is not changed, so the track's grid and cues can be copied to the rendered file. A short tail is added after the end if an effect rings out.
- Rendering also **preserves the sound for ever**: if an effect is retired or changes, the rendered file still sounds as it did.
- The render is a derived file with a new fingerprint. It is never a replacement for the original, and never written next to it.

### Versioning and migration

| Event | What happens |
|---|---|
| The trellis format changes | Crate migrates on open and keeps the old version as a backup version. |
| A block updates with the same sound revision | Plays as saved. The state is migrated if the schema changed. |
| A block updates with a **new sound revision** | The trellis is flagged "may sound different". It plays with the new block and the old version is kept in Crate as a backup. The user can compare using the A/B toggle if the Hub still holds the old block (one step back, per the Hub charter). |
| A block is **missing** (removed, or on another laptop) | The region is skipped, the raw track plays there, and the badge turns red with the reason. Never silence, never an error that stops playback. Crate offers a **substitute** block, with parameters mapped by stable id. Choosing one saves a new version and keeps the original. |
| The grid is corrected | Section 2.1. |
| Another laptop lacks a sound | The sound lane is skipped and flagged. The bundle form avoids this. |

The Hub should warn before removing a block version that trellises still use: "14 trellises use Filter 1.2". **(A14)**

## 6. How it uses the backbone

The trellis is **commands and parameter events on the one timeline**. It adds one thing: a track-relative time base. Nothing in the five decisions changes.

### The event format is the same as performance capture

| Field | In a performance capture (V2-065) | In a trellis |
|---|---|---|
| Time | Engine clock: samples and beats against the tempo map | Track position: beats on the track's grid plus an audio reference |
| Target | A parameter or action address | The same address, written relative to the deck |
| Operation | Set, ramp, trigger, insert or remove a block | The same |
| Value | In the parameter's own units | The same |
| Source tag | Hand, controller id, script | Hand, controller id, script, or **trellis** |

Recording a trellis is **performance capture, filtered to one deck, and re-based**. The deck knows the map between engine time and track position (a tempo map plus the playhead), so a recorded event stamped on the engine clock converts to a track position, and the other way round for playback. The same converter handles both, and the same offline render proves it.

### Playing it uses the same blocks as live play

- Trellis effects are ordinary blocks in the graph with ordinary delay compensation (decision 3). They are the same blocks the DJ would drop in by hand.
- The trellis player is one more client of the engine (decision 1): it sends commands, stamped on the clock (decision 2). The engine has no special-case code for it.
- The trellis player reads a prepared, read-only plan, loaded ahead of the playhead from Crate by message (decision 4). The audio thread never waits on Crate.
- A performance capture that included a trellis stores a **reference** (trellis id and version) per deck, not every emitted move, so the move is not stored twice and a replay uses the trellis again. A "keep this as the track's trellis" action instead **bakes** a capture's moves for one deck into a new trellis version. (A15)
- In v3 each laptop plays the trellis for its own decks, because sound is made where it plays. Combine Link carries the on/off command and the status, never the trellis blocks. The stream-input block (decision 5) is not involved.

### What the Kit's block contract must add (for a block to be automatable)

CLAP already has stable parameter ids and time-stamped parameter events. The contract needs to make some of that mandatory and add a little more. **(A16)** To be checked by Dev against the CLAP specification.

| Requirement | Why |
|---|---|
| Stable parameter ids, with unit, range, default and scale (linear, log, dB), kept for the life of the block | Move lanes point at ids, never names. The scale lets a curve sound even. |
| Every parameter says whether it can be automated and how fast it can safely move | The editor offers only valid targets and caps the slew. |
| Honour time-stamped parameter events inside an audio chunk, or declare a ramp | Sample-accurate moves. |
| Saved state is versioned and the block provides a migration from older state | Section 5. |
| A **sound revision** counter, raised only when the audible behaviour changes | Section 2.2. |
| Deterministic: same state, same input, same events gives the same output. Anything random or free-running (LFOs, noise) takes a seed and restarts on a region start, or locks to the timeline | Repeatable playback and offline render tests. |
| Report **tail length** and **latency** (latency is already needed for delay compensation) | Region ends do not chop tails. Compensation holds. |
| A **reset** call | A region starts clean. |
| Dry/wet and the fade at region edges are done by the trellis wrapper, not by the block | Authors do not have to implement them. |
| The block's measured processor budget is declared (already in the contract) | The admission check. |

For outside plugins the adapter (V2-073) supplies parameter ids and state from the plugin and adds the plugin's version string. It cannot supply a sound revision, so any change of plugin version is treated as "may sound different".

## 7. Tranche and order

### First useful version: "Trellis 1" (moves only)

- **One lane type:** parameter moves (2a).
- **Targets:** the deck's own filter, three-band EQ and gain (for the build-in), plus stem levels where the track has stems. All of this DSP already exists in Harvesta 1. Nothing new is needed in the block graph, because the first version uses the deck's fixed path (assumption A17, checked in the validation pass: in the external-mixer arrangement the deck's own EQ, gain and Mixer FX filter act only when two global External options are on; an FX-unit filter effect and stem moves always act).
- **Record live** from a controller or the screen, in Touch mode. Play it back. Edit points on the waveform. Undo. One version per track.
- **Per-deck on/off, hold-to-raw, and the badge.**
- Stored in Crate's store by fingerprint, with a trellis-file export for backup.
- **Gate (measured on the Yoga):** trellis off is bit-identical to no trellis at all; trellis on adds no delay and no extra under-runs; a recorded move replays at the same musical position at three different tempos; killing the trellis player mid-track leaves the raw sound with no gap.

### Order after that

| Step | What | Needs |
|---|---|---|
| T1 | Moves on fixed targets (above) | Slice 1 (command list, state, clock core); V2-017 fingerprint; Crate's store; a first grid revision (V2-036) |
| T2 | Effect regions with any block; several versions; copy and templates; discrete actions (loop, stem mute); trellis-file bundles; substitute and migration | Slice 3 (block graph, Kit contract); the Kit's contract additions (section 6); V2-055 sections for anchoring |
| T3 | Layered sounds with per-stem targeting; the loop treatment (clips with a trellis); render to a new file; jump actions; the admission check | Crate's shelves (V2-074); sampler and drum machine voices (V2-068); offline rendering (step 7) |
| T4 | Outside plugins as effect regions; "evolve over passes"; per-setlist version choice | Slice 4 (plugin adapter) |
| v3 | Each laptop plays its own trellis; a "use the club version" status carried in a session; shared editing across laptops (an open design question) | Combine Link (slices 6 and 7) |

T1 is small (S to M). T2 is M. T3 is M to L. Sizes are not set; everything waits for step 0 (Harvesta 1 and the gig), like the rest of V2.

## 8. Risks, assumptions and open questions

### Risks

| Risk | Why it matters | Answer |
|---|---|---|
| **Trust: "what you hear is the track"** | A DJ who forgot a trellis is playing something they did not intend. Worse, an invisible trellis could blur the DJ's own sense of what each track sounds like. | A badge on every deck; a flash on load; hold-to-hear-raw; trellis off reaches the output unchanged (tested bit-identical); an on/off per deck and a global off; the raw file is always what Crate analyses; and a render or recording says which trellis version it used. |
| **Load on the low-spec laptop** | Effect regions and layered sounds cost processor time. | Moves cost almost nothing; blocks run only inside their regions; a budget per block; shedding order; an admission check before the gig; render-to-file to remove the load completely. All measured on the Yoga (HV-086). |
| **Grid dependence** | A trellis written against a wrong grid drifts when the grid is fixed. | Beats plus an audio reference; re-pin on grid revision (2.1); audio time lock per lane; a "no grid" fallback. |
| **Effect version drift** | A block's update changes the sound of every trellis that uses it. | Sound revision; state hash; the migration rules in section 5; the Hub's warning; render to preserve; substitution keeps the old version. |
| **Scope creep towards a DAW** | Multi-clip arranging, tempo editing, MIDI notes and automation of everything lead to a second product. | A written charter (below). Jumps and many-lane editing wait until proven necessary. |
| **Mixed ownership of controls** | Hand, trellis and panel disagree. | One ownership order and a visible ghost marker; three modes. |
| **Sound licensing** | Layered sounds may be bundled or the user's own samples. | The trellis holds pointers, not copies; the bundle form copies only the user's own sounds; licences are checked before anything goes public (TECH-STRATEGY.md section 7). |
| **Name** | "Trellis" is a common word, no trademark checked. | Checked later with the other names. |

### Charter: what a trellis does not do

- No arranging: no moving, copying or reordering parts of a track, beyond the optional jump action.
- No tempo or timing changes (that is a warp map, V2-037).
- No new audio recording, except the clip a loop recorder makes.
- No MIDI note editing and no instrument writing: sounds are placed from Crate's shelf, patterns come from the drum machine format.
- No loudness or mastering stage (that is HV-090).
- No effect on the music files, their tags, or their analysis.

### Assumptions

| # | Assumption |
|---|---|
| A1 | Crate keeps a history of grid revisions per track (V2-036). |
| A2 | The allowed action list in 2c is the user's decision. Jump is included but late. |
| A3 | A loop recorded in Harvesta 2 is saved dry with a trellis, not recorded wet as Harvesta 1's loop recorder does. |
| A4 | Repeatability is within floating-point tolerance, not bit-exact across different processors. |
| A5 | With an external mixer, a trellis effect is Harvesta's own insert before the mixer channel. It cannot move the hardware mixer's own knobs, and those knobs cannot be recorded. |
| A6 | A version can be chosen per track, per setup or per playlist. The per-setlist choice is late (T4). |
| A7 | Crate does not write during a performance. Harvesta buffers a recording pass and commits it after stopping. |
| A8 | Layered sounds are silent during scratching and reverse. |
| A9 | The X1 MK1 and DB2 knobs are not touch-sensitive, so takeover is detected by movement. The hardware facts need a check on the real devices. |
| A10 | The shedding order in section 4 is the right one. |
| A11 | The default on load is "on", with a flash. |
| A12 | The badge has an on/off setting, but a small minimum cue stays. |
| A13 | The sidecar goes to an export folder, never beside music. File extension and format are decided later. |
| A14 | The Hub can see which block versions are referenced by trellises (through Crate). |
| A15 | A performance capture stores a reference to a trellis, with an optional bake. |
| A16 | CLAP's parameter events can carry what is needed. Dev confirms. |
| A17 | In the external-mixer arrangement Harvesta can place its own filter, EQ and gain on a deck before it leaves for the DB2 channel. Checked in the v1 code (see the validation pass): true for FX-unit effects and stems; the deck EQ, gain and Mixer FX filter act only when two global External options are on. |

### Open questions

1. **Name.** Is Trellis acceptable, or Graft or Dressing? Keep "controller cues" visible as the description?
2. **On load.** Should a track with a trellis start on, off or ask? (Proposed: on, with a flash.)
3. **Hand takeover.** Which default: override then return, latch or trim? How long before it returns?
4. **Grid correction.** When the grid changes, keep the audio position (proposed) or keep the beat?
5. **Recorded loops.** Record dry plus a trellis (proposed) or wet as Harvesta 1 does?
6. **Jumps.** Should a trellis be allowed to jump in a track at all, given the creep risk?
7. **The badge.** May the user turn it off, given the standing rule on visual additions and the safety value of the cue?
8. **Where the sidecar lives.** Is "export folder only, never beside the music" right?
9. **Performance capture.** Store a reference to the trellis (proposed) or bake the moves?
10. **Controller facts.** Which of the X1's and DB2's controls can be recorded and mapped? Does the DB2 send MIDI for the controls the user wants to move?
11. **Versions by situation.** Is a version chosen per track on load enough for v2, or per playlist or setup from the start?
12. **Clips with trellises.** Include the loop treatment in v2 (T3), or leave it for later?
13. **Hub and old blocks.** May the Hub remove a block version that trellises still use, or must it keep it?
14. **Evolve over passes.** Is it wanted at all, or are repeated loops fine?

## 9. Proposed backlog row and glossary entry

Per MODULES-v2.md rule 1 the item is split into one piece per module: **Harvesta** (record, edit, play, badge), **Crate** (store, versions, sidecar, copy, render to file), **Kit** (the automatable block contract additions), and the **Combine Engine** (nothing new: the track-relative converter sits beside the clock, an A17 check).

### BACKLOG-v2.md row (same table style)

| ID | Item | Source | What / why | Fit | Effort | Depends | Status |
|---|---|---|---|---|---|---|---|
| V2-076 | **Trellis (controller cues): effects, moves and sounds stored as code beside the track** | user, 2026-11-13 (V2.0 planning), verbatim: "controller queues as well ... any effects, any filters, any dial that shapes or tunes or limits the music ... is stored and saved as code. And not written onto the file ... You play that song in any other format and you're playing the raw file ... When you play it in Harvester, you're playing it with all of the effects" | A per-track layer of lanes, stored in Crate's store by content fingerprint, played by Harvesta through ordinary blocks, never written to the music file or its tags. Five lane kinds: (a) parameter moves as breakpoint curves (filter sweep, EQ dip, volume build-in, stem trims); (b) effect blocks active over a region with saved settings; (c) discrete actions (loop on/off, stem mute; jump late); (d) layered sounds from Crate's Sounds shelf, on the beat, with per-stem targeting; (e) a loop recorded dry with its own trellis, with Freeze to bake a copy. Time in beats on the track's grid plus an audio reference, so it follows tempo, SYNC and key lock and is re-pinned after a grid correction. Recorded live (arm, play, move the knob) or drawn on the waveform; overdub, undo, named versions (club, warm-up), copy and templates. Same event format as performance capture (V2-065), with a track-relative time base; same blocks as live play; no second engine. Per-deck on/off with a visible badge, hold-to-hear-raw, a block can never stop the music (bypass on overrun, raw track as the fallback). Exportable trellis file for backup and moving between laptops; nothing carries to rekordbox, Traktor or Serato except an optional render to a new file in Combine's data folder. Kit addition: stable parameter ids, versioned state, a sound revision, determinism, tail and reset. Design: reference/research/v2/controller-cues-design.md. | high (user requirement) | T1 (moves only) S-M; T2 M; T3 M-L | T1: V2-060 slice 1, V2-017, V2-036; T2: slice 3, V2-055, V2-070; T3: V2-074, V2-068, V2-065, V2-075 (export report) | candidate (the user's request, to be confirmed after review of this design) |

### NAMES-v2.md glossary entries

Add to **Products** (name, what it is, called until now):

| Name | What it is | Called until now |
|---|---|---|
| **Trellis** | An extension of Harvesta that stores a track's effects, filter and dial moves, and layered sounds as data beside the track (in Crate), and plays them with the track. The music file is never changed; other apps play the raw file. Plain description: controller cues. | "controller queues", "controller cues" |

Add to **Building blocks**:

| Word | Meaning | Not to be confused with |
|---|---|---|
| **Trellis** (a track's) | One named version of the treatment for one track, or for one clip: a set of lanes saved in Crate's store and played by Harvesta. A track can have several ("club", "warm-up"). | A cue, a setup, a rig |
| **Lane** | One row of a trellis: parameter moves, an effect region, actions, layered sounds, or a loop treatment. | A mixer channel; a deck |
| **Raw** | The track played with its trellis off, exactly as the file is. | |

Add a note under Notes: "Trellis is the proposed name for controller cues (V2-076, reference/research/v2/controller-cues-design.md). No trademark has been checked."

## Validation pass (2026-11-13)

Checked against the code on branch `rc37-integration` (read only) and the public CLAP headers (free-audio/clap). Line numbers are those of `rc37-integration`. The "mirror" is the user-interface copy of the engine that every control writes to; `Link::push` (rt.rs 804) sends its changes to the audio thread once per screen frame.

### What the code does today, in short

- **External mode.** Each deck goes to its own output pair. Kept in the path: the deck's FX units (Insert before the filter, Post Fader after), the analysed gain, headroom and one limiter per deck (engine.rs 1462-1472, 1658-1705; outputs.rs 5-14). Bypassed: channel fader, balance, crossfader, master section and the loop recorder. The deck's EQ + GAIN knob and its Mixer FX filter run **only if** "Enable EQ + GAIN" / "Enable Mixer FX" are on (engine.rs 1467-1468, 1680; outputs.rs 205-240). Both are off by default, as in the user's Traktor, and they are global settings, not per song.
- **Stems.** Stem volume, mute and stem filter act inside the deck, before the External branch, so they work in External mode (engine.rs 625-690).
- **One common point.** Screen knobs write straight into the mirror (ui_main.rs 339, 418, 552; ui_deck.rs 2194-2207). Keyboard, MIDI and X1 knobs go through `apply_key` / `key_value` (ui_controller.rs 447-575, 1347-1392) and `x1::apply` (x1.rs 1429-1489). All end as a changed field in the mirror, and `Link::push` finds the difference (rt.rs 804-845). That is the one place a recorder can watch.
- **No sample stamp.** Changes reach the audio thread in a batch once per screen frame and are applied at the start of the next audio block (rt.rs 804). They carry no sample position. The only time stamp is "frames rendered so far" (`at`, rt.rs 808).

### Answers to the seven questions

| # | Question | Answer | Evidence |
|---|---|---|---|
| 1 | External mode: what stays in the path? (A17) | FX unit effects, FX on/off, dry/wet and knobs all act (a filter effect in an FX unit works). Stem mutes and levels act. The deck EQ, GAIN knob and Mixer FX filter act only with the two External options on (off by default). Channel fader and crossfader never act. | engine.rs 1462-1472, 1514-1521, 1658-1705; outputs.rs 5-14, 731-935 (tests) |
| 2 | How are FX and stem controls represented? | `Ctl` values: `FxOn`, `FxDryWet`, `FxKnob(0-2)`, `FxButton(0-2)`, `FxSelectNext/Prev`, `FxEffect(i)`, `FxUnitOn(n)` (deck assigned to a unit), `MixerFxOn`, `Filter`, `StemMute(n)`, `StemVolume(n)`, `StemFilter(n)`, `StemFilterOn(n)`, `StemFxAmount(n)`, `StemFxOn(n)`. X1 `Act`: `Act::Fx(FxAct::{Value, Button, On, NextEffect})`, `Act::Key(Effect)`, `Act::Deck`. All end in the mirror, then `Link::push`. Several writers feed it (screen code, keyboard/MIDI, X1), so the watch point is the push, not the writers. | keyboard.rs 67-189, 520-546; x1.rs 1079-1084, 1429-1489; ui_controller.rs 447-575, 1347-1392; rt.rs 804-845 |
| 3 | What does the X1 do today? | Per half: 4 knobs (Dry/Wet, 1-3), FX ON, 3 FX buttons, 2 assign buttons, 2 encoders with push, 8 transport buttons. Four layers (normal, SHIFT, HOTCUE, HOTCUE+SHIFT). Default is Traktor's mapping. The mapping **is** user-editable (HV-048 editor, Learn, saved per unit). Stem mute, stem filter on and stem knobs can be given to any button or knob. Free in the default: all 8 knobs and both FX ON buttons in the SHIFT layer. No button is free in the normal layer. | x1.rs 87-175, 660-760, 889-940, 1358-1362; ui_x1map.rs 1-25 |
| 4 | Is there a filter among the effects? | Yes: Filter, Filter:92, Filter LFO, Filter:92 LFO, Filter Pulse, Filter:92 Pulse. Filter and Filter:92 have HP / RES / LP knobs and BRJ / DJM buttons. In Group mode the slot amount knob is the DJ-mode LP/HP knob (centre = open). The deck's own Mixer FX filter (one knob, `Ctl::Filter`) is separate and bypassed in External by default. | fx.rs 25-66, 143-148, 430-460, 1847-1904; engine.rs 1680 |
| 5 | What time information exists at a change? Deterministic? | Deck position in track frames (`Deck.pos`), beats from the grid (`grid.beats(pos)`, `Deck::beats`), and the effects clock (the tempo master's beat, else a free running clock). The mirror's position is the last published one, so it is up to about one screen frame plus one block old (tens of milliseconds). Plain Filter has no clock and no randomness. The LFO filters follow the **master deck's** beat (or free run), not the deck's own position. Noise effects use a random generator that is never re-seeded. A change lands on a block edge, so a replay matches within one block, not to the sample. | engine.rs 1373-1383, 1458-1465; rt.rs 804-845; fx.rs 751, 1036-1048, 1441, 2367, 2425; grid.rs 193-199 |
| 6 | How are stems muted or levelled? Click-free? | Per stem: `volume` (squared), `mute`, `filter_on`, `filter`, `fx_send_on`, `fx_send`. The gain is worked out once per block and applied with no ramp, so a mute or level change is a hard step at a block edge; the filter coefficient also steps per block. **Not click-free today.** | stemdeck.rs 279-316, 337-358; engine.rs 663-690 |
| 7 | CLAP (A16) | Confirmed with notes, see A16 below. | URLs in the A16 row |

### Verdicts for A1 to A17

| Assumption or question | Verdict | Evidence | What it means for the first version |
|---|---|---|---|
| A1 Crate keeps grid revisions | Cannot be checked yet | Harvesta 1 has no grid history; a grid is replaced as a whole (rt.rs `Cmd::Grid`; grid.rs has no revision) | Crate work (V2-036). The first version can store the grid it was written against and warn if it differs. |
| A2 Allowed action list is the user's decision | Cannot be checked yet | A decision, not code | First version: only the five elements. |
| A3 Recorded loop saved dry with moves | Confirmed that Harvesta 1 records wet: its loop recorder takes the finished main mix and does not run in External mode | looprec.rs 1-4; engine.rs 1665-1772, 1786-1792 | Matches the user's decision. Saving dry needs a new tap on the deck before its effects. |
| A4 Repeatable within tolerance, not bit exact | Consistent with the code | f32 maths; free running LFO phase and a random generator that is never re-seeded (fx.rs 751, 1036-1048); changes land on block edges | Do not promise identical sound for the LFO and noise effects. Plain Filter is repeatable. |
| A5 External: a trellis effect is Harvesta's insert before the mixer; hardware knobs cannot be recorded | Confirmed | Harvesta reads no DB2 control (db2.rs is USB presence only); engine.rs 1689-1705 | Say it in the screen text: "records Harvesta's own controls". |
| A6 Version per track, setup or playlist | Cannot be checked yet | Design choice | One version in the first version. |
| A7 Crate does not write during a performance | Cannot be checked yet | Crate does not exist in Harvesta 1 | Keep a pass in memory, write after stop. |
| A8 Layered sounds silent when scratching | Cannot be checked yet | Deck has reverse and scratch state (rt.rs 80-125) if needed later | No layered sounds in the first version. |
| A9 X1 and DB2 knobs are not touch sensitive | Confirmed for the X1, open for the DB2 | The X1 parser knows buttons, encoders and 8 knob values only, with a movement threshold (x1.rs 20-55) | Hand detection is "the knob moved". The DB2 is not a controller Harvesta reads today. |
| A10 Shedding order | Cannot be checked yet | Design choice | Not needed in the first version. |
| A11 Default on load is on, with a flash | Cannot be checked yet | Design choice; the user chose a gently flashing indicator | As decided. |
| A12 Badge has an on/off setting | Cannot be checked yet | Design choice | As decided. |
| A13 Sidecar to an export folder | Cannot be checked yet | Design choice | Decide at spec time. |
| A14 Hub sees block versions | Cannot be checked yet | No Hub in Harvesta 1 | Not needed. |
| A15 Capture stores a reference | Cannot be checked yet | No capture in Harvesta 1 | Not needed. |
| A16 CLAP events carry what Trellis needs | Confirmed, with notes | events.h: every event has a sample offset inside the block; `PARAM_VALUE` (sets the value) and `PARAM_MOD` (a modulation amount, kept apart) address a parameter by id; `PARAM_GESTURE_BEGIN/END` exist but are optional; flag `IS_LIVE` marks hand input, `DONT_RECORD` marks events not to record. params.h: the id is stable ("it must never change"); flags for stepped, automatable, modulatable. ext/latency.h: the host reads latency in samples; it may change only while inactive, otherwise the plugin asks for a restart. ext/tail.h: the host reads the tail in samples; INT32_MAX or more means endless. Sources: https://github.com/free-audio/clap/blob/main/include/clap/events.h, .../ext/params.h, .../ext/latency.h, .../ext/tail.h | Gesture events are optional, so a plugin may never send them: hand detection must not depend on them. Latency cannot change mid-play. Not used in the first version. |
| A17 Harvesta can place its own filter, EQ and gain before the DB2 channel | **Partly contradicted.** True for FX unit effects. By default false for the deck EQ, GAIN and the Mixer FX filter: they are bypassed unless two global External options are on | engine.rs 1467-1468, 1514-1521, 1680; outputs.rs 205-240 | The first version uses the filter **as an FX unit effect**, as decided. That works in External. Do not rely on the deck filter, EQ or gain there. Section 7 and the A17 line above are corrected to say this. |
| Statement (found in this pass): FX controls belong to a deck | **Contradicted.** FX knobs, dry/wet, on/off and effect choice belong to the FX **unit**, shared by every deck assigned to it. Only the assignment to a unit is per deck | fx.rs 2037-2050, 2149-2165; engine.rs 1524-1540 | A recorded move also moves any other deck on that unit. The first version needs a rule: record only a unit that has one deck, or warn. |

### Is the first version feasible on the current code?

First version, as decided: one song on one deck; five elements (filter as an FX unit effect, effect amount, effect on/off, effect settings, stem mutes); one record button per deck; a clean/overlay switch with a gently flashing indicator; when a hand touches a recorded control the value jumps to the hand, and the overlay takes the control back at the next bar line after the knob has been still for one bar; recorded loops are saved clean with their moves as an overlay.

**Yes, feasible, with new code in a few places. The sound parts already exist.** The filter effect, amount, on/off, settings and stem mutes all act in External mode, and all pass through one path to the audio thread. No new DSP is needed. The work is recording, playback and click-free changes.

What would have to change:

1. **A recorder** at `Link::push` (rt.rs 804) that notes each change of the five elements with the deck's beat position and "frames rendered". Screen, keyboard and X1 all end there.
2. **A player on the audio thread** (start of `control_block`, engine.rs 1329) that sets those values from the deck's own beat position each block. Without it, playback runs on screen frames only (tens of milliseconds late and uneven).
3. **A shared-unit rule:** FX values belong to the unit, not the deck. A trellis claims its unit, or recording is refused while two decks share it.
4. **Hand detection and return:** compare the knob with what the overlay wrote. "Jump to the hand" needs the X1's soft takeover (x1.rs 1017-1030, which waits until the knob reaches the value) switched off for recorded controls. "Still for one bar" and "next bar line" come from the grid (bars are beats in fours; there is no meter field).
5. **Click-free steps:** a short ramp on stem mute and level (engine.rs 663-690) and smoothing of the filter jump, or a replay clicks at block edges.
6. **Effect choice is not a smooth control:** picking another effect builds a new instance off the audio thread and swaps it in (rt.rs `Cmd::FxProc`; fx.rs `select`), and may reset settings ("restore parameters"). Store effect and settings as one state and set it before the section starts.
7. **External options:** if the deck's own filter, EQ or gain are wanted later, the two External options must be on (outputs.rs 205-240).
8. **Loops saved clean:** the loop recorder (looprec.rs) records the finished main mix and is off in External mode. A clean loop needs a new tap on the deck before its effects, with the moves stored beside it.
9. **Storage** of the overlay by song, with a grid check (A1).

Replay accuracy: with a player on the audio thread working from beat position, moves land within one block (about 11 ms at 512 frames on the DB2) and are repeatable for the plain Filter. The LFO and noise effects follow the master deck's clock or free run and are not exactly repeatable (question 5), so the first version should offer Filter and Filter:92 only.
