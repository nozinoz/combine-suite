# Pattern Deck reference study (HV-158), 24 Nov 2026

Read-only desk study. Facts and options only. No keep/cut verdicts: the user decides.
Scope set by the user (24 Nov): same form factor as the Loop Deck, a SMALLISH pattern sequencer, 8 sounds ("8 seems good"), Maschine, Ableton and Serato Studio excluded as references. The user also calls it the "drum fill deck".

Evidence marks: **[source]** read in source code. **[manual]** read in an official manual (text extracted). **[page]** read on an official or vendor web page. **[search]** only seen in search-result excerpts of official or third-party pages, not read in full. **[memory]** general knowledge, not verified.

## 1. What Harvesta already has

Ref: `origin/v1.1-integration` of the code repo. All facts [source].

| Topic | Fact | Where |
|---|---|---|
| What it is | An FX unit mode next to Single and Group. One drum sample at a time, in a 16-step pattern, locked to the effects' master clock | pattern.rs:1-3; fx.rs:3108-3115 |
| Kit | One kit, "808": 8 sounds (Kick, Clave, Snare, Clap, Closed Hat, Open Hat, Shaker, Ride). Mono WAVs built into the exe, decoded once off the audio thread. CC0 samples (Fischer, via tidalcycles) | pattern.rs:22-39, 55-70 |
| Sounds per unit | Only ONE sound sounds per unit: the selected one (`sample`). Prev/Next picks another. Eight sounds are not played together today | pattern.rs:248 (sample), 438-470 |
| Patterns | 8 patterns per sound (64 in all), each 16 steps = one bar of 16ths. Stored as a 16-bit mask per pattern. Factory bank is Harvesta's own, sorted by rising activity | pattern.rs:18-20, 146-235 |
| Step data | On/off only. No velocity, accent, swing, probability, ratchet or per-step length | pattern.rs:259 (`steps: [[u16;8];8]`) |
| Choosing | Pattern knob 0..1 in 8 detents. Takes effect at the next step (the mask is read per step), not queued to the bar | pattern.rs:270, 438-470 |
| Editing | Click a grid square: toggles the step in the current pattern, kept per sound and pattern. "Pattern Reset" and "Clear Pattern" exist as commands | pattern.rs:278-283; traktor_commands.rs:168, 176 |
| Parameters | Volume, Pitch (-12..+12 semitones by resampling), Decay, Ducking on/off. One set per unit, not per sound | pattern.rs:241-262 |
| Clock | Play restarts on step 1, which falls on the beat nearest to the press. Step = a 16th of the master clock beat. If Play is pressed inside the first 16th after that beat, step 1 sounds now, else the pattern comes in at the next step | pattern.rs:303-310, 438-470 |
| Voices | 2 voices. A new hit cuts the sounding one with a 3 ms fade (one voice per sound idea, as a drum machine) | pattern.rs:382-391, 413-436 |
| Ducking | Lowers the deck signal at each hit by Volume, release 200-500 ms from Decay | pattern.rs:471-503; fx.rs:3403-3410 |
| Where it sounds | On the first channel assigned to the unit; other channels get only the ducking | fx.rs:3285, 3403 |
| Control | Commands: Play/Stop, Ducking, Sample Next/Prev, Volume, Pattern selector, Pitch, Decay; Traktor ids 373 (Kit Selector), 381 (Current Step), 382-397 (Step 1-16), 398 (Reset), 407 (Customized), 408 (Clear) | keyboard.rs:137-170, 529-536; traktor_commands.rs:150-176 |
| Saved | One settings line per unit, only when it differs from default: `fx_pp<unit>` = kit;sample;pattern;volume;pitch;decay;ducking;edits (edits only for patterns that differ from the factory bank). Snapshot keeps the settings, not Play/Stop | pattern.rs:325-336; fx.rs:3894-3896, 3674-3676 |
| Not there | Live pad hits, more than one sound at once, user samples, more kits, swing, fills, pattern chains, per-sound level or mute, own mixer channel, output on an empty deck as its own strip | (absence; also the HV-158 row lists "empty deck, own output, .tsi commands, more kits" as extras to absorb) |

Consequence: the Pattern Deck needs a NEW engine shape (8 sounds sounding together, a per-sound lane) on top of the existing kit, clock lock, decode path and settings-line storage. The 64 factory patterns are one-sound patterns; they could seed lanes but do not form a drum pattern together.

### Earlier prep note (dev3, 18 Nov): what is still valid

File: `origin/dev3/study-queue:reference/research/v2/eval/hv157-158-looper-sequencer-prep.md`.

| Part | Status |
|---|---|
| Table 2 facts on Traktor Pattern Player, DJS-1000 (16 step keys, patterns up to 16 bars per its search excerpts) | Valid as a start. Pattern length now corrected from the DJS-1000 manual: 1 to 64 steps (section 2) |
| Table 2 on Serato Studio Drum Deck, rekordbox Sampler Sequencer | Not used: Studio is excluded; the rekordbox sequencer is not a compact-sequencer reference the user named. Idea kept only as "record pad presses into a loop" (IR below) |
| "What Harvesta already has" for pattern.rs | Still correct. |
| "Looper Deck holds four loops (HV-156)" and 14 questions | Out of date: the Loop Deck now has 8 rows, four sizes, SYNC/MASTER, 4/8/16/32 selector, per-row FX1/FX2, dial and mute (loopdeck-layout-approved-2026-11-24.md). Questions 1-8 are about the Looper (HV-157) and not repeated here. Q9-Q14 (sounds together, saving, sound source, FX-unit relation, routing, tempo change) are carried into section 5 |
| Confidence marks (H/M/L) | Replaced by the marks above |

### Other in-house sources

| Source | What it gives for the Pattern Deck |
|---|---|
| loopdeck-layout-approved-2026-11-24.md | The form factor: deck 634 wide; header 16; rows S=18, M=28 (two lines), L=19 with the selected row opening, XL=64 per row with a beat ruler and one shared playhead (header 16 + ruler 16 + 8 x 64 = 544); deck top strip has SYNC, MASTER and 4/8/16/32 length buttons; per-row number, name, REC, PLAY/STOP, volume dial, MUTE, progress, state |
| BACKLOG.md row HV-158 | Starting points: deck type hosting the Pattern Player and kit; pads to play sounds live; 808-style sequencer with saved patterns, on the beat with sync and the Master Clock; absorbs the held extras (empty deck, own output, .tsi commands, more kits - the user's own or free-licence samples only); 1.2; V2-097 builds on it |
| fx-algorithms.md | Contains NO Pattern Player behaviour facts. Only a note that the Pattern Player may be FX unit type 5 and that its handler was not traced (line 2323) |
| IR-182 | Choke groups and per-pad swing (idea came from Maschine; the idea, not the product, is listed in section 3) |
| IR-183 | Patterns/scenes with quantised launching (Maschine, Ableton session view) |
| IR-184 | Note repeat; pads in key of the playing track (Maschine) |
| IR-185 | Sample from a deck/stem/master to pads, auto-slice |
| IR-191 | A sample over the track mutes the matching stem (VirtualDJ StemSwap, secondary source) |
| IR-206 | Drum stems split into kick, hat, snare, toms, cymbals as a second pass (Photon, launch coverage; none planned) |
| sooperlooper-study-2026-11-24.md | Quantised actions: a command waits for the next sync point and acts on that exact sample (plugin.cc:2287-2290, 4410-4425); quantise 0 off / cycle / 8th / loop; trigger restarts from the stored position, "once" plays then mutes; mute can be quantised (plugin.cc:2530-2664) |

## 2. Reference tools

### Traktor Pro 4 Pattern Player
- 8 samples in the 808 kit (kick, clave, snare, clap, closed hat, open hat, shaker, ride); Prev/Next selects the sample. [page: NI Traktor Play guide, docs.native-instruments.com/online-guides/traktor-play-user-guide/en/traktor-play-overview]
- Pattern knob chooses one of 8 patterns per sound, sorted by rising activity. 16-step grid, 8 over 8. Steps can be switched in Traktor Pro; "Rev" restores the factory pattern. [page; search: NI blog "pattern-player-traktor-pro"]
- Volume (also the ducking depth), Pitch -12..+12 with no time-stretch, Decay (sample length; also ducking release 200-500 ms), Ducking side-chains the decks. [page]
- Play/Stop restarts on beat 1 and syncs to the tempo master; step 1 falls on the nearest beat. [page]
- Does NOT play several sounds at once, has no pads, no fill, no swing. [page + Harvesta copy, section 1]
- Does not fit a slot: nothing; it is the model. Its one-sound-at-a-time design is the thing the deck changes.

### Roland TR-6S (TR-8S is not separately read)
- Steps: TR-REC step recording with 16 pads; sub steps, weak beats and flams are extra entry layers; INST REC records pad hits in real time. [manual: TR-6S_Manual_eng02_W.pdf, contents and pp. 9-23]
- Structure: per pattern 8 variations (A-H) of 16 steps, 2 fill-in patterns, 6 instruments (7 tracks incl. accent per the spec text). Pattern spec "16 steps per variation, A-H, 2 fill-ins". [manual; search: Roland spec page]
- Length: the last step is settable per variation and per track (p. 11-12). [manual]
- Switching: choose the next pattern during play; the pad blinks and the pattern switches when playback returns to the first step. Several variations can be held to play in sequence A to H. [manual p. 10-11]
- Fill: FILL IN TRIG inserts a fill at the moment of pressing (manual trigger); Auto Fill In inserts one every N measures; SCATTER is a digital effect that can act as the fill, with a depth set by holding FILL IN TRIG and turning VALUE; scatter does not apply to the first cycle of the loop. [manual p. 13]
- Per instrument: level fader, tune, decay, mute (muted fader is unlit), plus shuffle (bounce) amount and reverb/delay. Roll (16th, 32nd) and STEP LOOP (loop a chosen step) are live gestures. [manual]
- Live vs sequencing: pads play sounds live and can record. [manual]
- Does not fit a slot: 3 effect/sample-edit layers, kit/sample editing, SD card, 8 variations x 16 patterns.

### Pioneer DJ DJS-1000 / Toraiz SP-16
- 16 step keys show the selected track's sequence in track colour; the bar keys choose which 16 steps are shown. [manual: DJS-1000_DRI1489A, p. 13]
- Pattern length 1 to 64 steps, set by bar keys and then step keys. [manual p. 11]
- 16 scenes per project, one scene per step key; pattern switching mode lights the 16 step keys, and the switch obeys PATTERN QUANTIZE on the QUANTIZE screen. [manual p. 11, 19]
- Two quantise values: one for pads tapped during playback, one for pattern switching; PAD SEQUENCE START decides whether a pad tap starts the sequencer. [manual p. 19]
- Entering steps: tap a pad then press a step key, or hold a step key and tap a pad; or record live while playing. Per-step parameter changes via step modulation. [manual p. 12-13]
- SP-16: only seen in search excerpts as a related manual (not read). [search]
- Does not fit a slot: 64-step pages with bar keys, sample browse, per-step modulation.

### Teenage Engineering Pocket Operator PO-12 rhythm
- 16 sounds, 16 steps per pattern, 16 patterns; the 16 keys select sound, pattern or effect depending on the held button. [page: teenage.engineering/guides/po-12/en]
- Pattern chain of up to 16 patterns (hold pattern, press keys), repeats allowed; the chain loops. [page]
- Write mode enters notes; hold write and press a key while playing = live punch-in, quantised with the swing setting. Knobs A and B change sound parameters and can be recorded over time. [page]
- 16 punch-in effects (hold FX, press a key): bit crush, stutter, repeat, note shuffle, filters, delay and others. [page]
- Swing and tempo: hold bpm and turn A for swing. [page]
- Muting sounds is not mentioned on the page. [page]
- Does not fit a slot: 16-way modifier-button mapping; a hold-button language does not work with 8 buttons.

### Korg Volca Beats
- 16-step sequencer; 10 parts selected with FUNC + step buttons 1-10; MUTE button with step buttons; PART LEVEL knob; GLOBAL STUTTER; motion recording; step recording. [manual: volca beats owner's manual, index page]
- Active Step skips steps in playback; Step Jump plays only the pressed step. [page: korg.com volca beats product page]
- Swing: only found on the iOS app page, hardware swing not verified. [page]
- Does not fit a slot: knob-per-part panel and motion sequences.

### Novation Circuit (Circuit Rhythm for the 32-step part)
- Original Circuit: 6 tracks, 16 steps per pattern. Circuit Rhythm: Step Page button switches 1-16 / 17-32; 8 patterns per track in a project; chains up to 256 steps; sample hits live-recordable to steps. [search: Novation user guide pages]
- Per-step velocity, gate, probability groups exist on Circuit Tracks. [search]
- The "4 x 8 grid" of the brief is not confirmed by what was read. [search]
- Does not fit a slot: synth lanes, 8x4 note grid, macro knobs.

### Elektron (FILL mode and conditional trigs only)
- FILL condition: a trig plays only while fill mode is on; !FILL plays only while it is off. A:B plays A times out of B repeats of the pattern. [search: third-party Digitakt summary; Elektronauts]
- Fill can be armed for the next repetition, or held for immediate effect; the latch needs the sequencer stopped (per the same summary). [search]
- Does not fit a slot: conditions per step on 8 lanes; the idea fits as one flag per step ("fill-only step").

### io-808 (web TR-808)
Repository: https://github.com/vincentriemer/io-808 (declared in package.json repository.url; README title "iO-808"). Commit e744408089a4a75dfd1a336937ffb930ec9c5e7d (2026-08-18). Declared licence: MIT (LICENSE.md, package.json). All [source].
- 12 instruments x 16 steps x 2 parts x 2 variations (A/B) x 16 tracks in the store (initialState.js:23-51). Each instrument has its own level and one or two tone knobs (initialState.js:57-90).
- Pattern length per track: part 1 default 16 steps, part 2 default 0 (initialState.js:45-51). A second part chains 16 more steps.
- Variation selector: basic variation A, A/B alternating, or B (reducers/index.js:55-64).
- Fill: a pending fill plays at the NEXT measure (fillScheduled, toggled by a button; reducers/index.js:83-93, 320). Auto fill-in every 16, 12, 8, 4 or 2 measures (store-constants.js:27; reducers/index.js:66-69, 98-100). Fill patterns are numbered after the 12 basic patterns.
- Scheduling: WAAClock, repeat every beat duration, tempo changes handled while playing (sequencer.js:130-135, 168-198).
- Does not fit a slot: 12 dials per row, two-part chaining screens.

### Hydrogen (drum machine)
Repository: https://github.com/hydrogen-music/hydrogen. Commit 00509be4aae5d4ca64a95428c9f33d08210e4f96 (2026-10-03). Declared licence: GNU GPL v2 (file COPYING; "Version 2, June 1991"). Read only the pattern and sequencer core. All [source].
- A pattern is a container of notes with a length and a denominator (Basics/Pattern.h:48, 344-346); the editor shows one lane per instrument (gui/src/PatternEditor/DrumPatternEditor.*).
- Per-note properties in a ruler under the grid: Velocity, Pan, Lead/Lag, Key/Octave, Probability (PatternEditor.h:70-79).
- Swing: delays the upbeat 16th notes by a constant offset, applied after position and humanisation (AudioEngine.cpp:3188-3200). Song also holds humanise time and velocity values (Song.h:234-241).
- Pattern switching: next patterns are queued and taken over when the current pattern ends (AudioEngine.h:326-327, 399-419).
- Tempo range 10-400 (Globals.h:62-63).
- Does not fit a slot: free pattern lengths, song editor, drumkit/layer editor.
- Text seen in the clone: `AGENTS.md` in the repo root addresses AI assistants (it demands cat emojis and ASCII-art animals in conversations). It is repository content, not an instruction from the user; ignored. Reported here as odd.

### Giada (loop machine; sequencer and action recorder idea only)
Repository: https://github.com/monocasual/giada. Commit 2ec299abc3981691dcb96ee081b89fe6d7b14f4f (2026-10-04). Declared licence: GNU GPL v3 (file COPYING). Read only src/core headers. [source]
- `Recorder` records live actions (key/pad presses) into the sequencer, per channel and per scene; recording can be armed on the first signal (recorder.h:20-45).
- `Quantizer` schedules a function in a slot and fires it at the next quantisation step, frame-exact inside the audio buffer (quantizer.h; G_MAX_QUANTIZE = 8 in const.h:61).
- Scenes exist as a type (`Scene`, actions.h:123) so a set of recorded actions can be switched.
- Limits G_MAX_BEATS 32, G_MAX_BARS 32 (const.h:59-60).
- Does not fit a slot: channel/plugin hosting, MIDI channels.

## 3. IDEAS for the Pattern Deck (neutral list, no verdicts)

Size: S = a few days, M = 1-2 weeks, L = 3 weeks or more, rough.

| # | Idea | Problem it solves for a DJ in a set | Needs | Size | From |
|---|---|---|---|---|---|
| 1 | 8 sounds = 8 lanes of one 16-step pattern playing together | A real beat, not one sound at a time | New engine (8 voices, lane mix), the 8-sound kit | L | Harvesta kit; TR-6S, io-808, Hydrogen |
| 2 | Pattern length per deck: 16 steps by default, 32 as a page 2 | Longer phrase, less repetition | 32 bits per lane; page switch | M | DJS-1000 (to 64), Circuit Rhythm (32), io-808 (two parts) |
| 3 | Pattern switch queued to the bar end (or to the first step) | A change never breaks the groove | Quantiser on the clock; next-pattern marker | M | TR-6S, DJS-1000 PATTERN QUANTIZE, Hydrogen, SooperLooper study |
| 4 | Fill button: one press arms a fill pattern that plays at the next bar, then returns | The "drum fill deck" move before a drop | 1-2 fill patterns per deck, arm/return logic | M | TR-6S FILL IN TRIG, io-808 scheduled fill |
| 5 | Auto fill every N bars (off/2/4/8/16) | Fills come without a hand while the DJ mixes | Counter on the clock | S | TR-6S Auto Fill In, io-808 |
| 6 | Fill-only steps (a step flag that plays only when a fill is on) | One pattern carries both groove and fill | 1 extra bit per step | S | Elektron FILL condition |
| 7 | Variations A and B per deck; A/B alternate | Two bars of difference, one pattern | 2 pattern slots; alternate switch | M | io-808, TR-6S A-H |
| 8 | Live hits: 8 buttons or pads play the 8 sounds, quantised to the grid or free | Add a hit on top of the beat | Voice trigger path, quantise option | M | DJS-1000 pads, PO-12 punch-in, TR-6S |
| 9 | Record live hits into the pattern (write mode, quantised) | Build a beat by playing it | Hit capture, quantiser, a write toggle | M | PO-12 write, TR-6S INST REC, Giada recorder |
| 10 | Per-lane mute, volume dial and level on the row (as Loop Deck rows) | Drop the kick or the hats like a mixer would | Lane gain; mute state | S | TR-6S mute/level, Loop Deck rows |
| 11 | Per-lane tune and decay | A longer kick or shorter hat to fit the track | Two params per lane | S | TR-6S, Traktor Pitch/Decay |
| 12 | Choke group: closed hat cuts open hat | Natural hats | A group flag on two lanes | S | IR-182 (idea), 808/TR-6S behaviour [memory] |
| 13 | Swing amount for the whole deck (one dial, 16ths delayed) | Groove that matches the track | Delay of off 16ths, one value | S | Hydrogen swing, PO-12, TR-6S shuffle |
| 14 | Accent or velocity per step (two or three levels) | Beat has dynamics | 1-2 bits per step | M | io-808 accent, TR-6S weak beats, Hydrogen velocity |
| 15 | Roll / repeat while a button is held (16th, 32nd) | A hat roll or snare build | Repeater at the clock | S | TR-6S ROLL, PO-12 repeat |
| 16 | Step loop / stutter: hold a step to loop it | Build-up effect | A "loop this step" state | S | TR-6S STEP LOOP, Volca Step Jump |
| 17 | Pattern chain (up to 8) | Four to eight bars of change without a hand | Chain list per deck | M | PO-12 chain, Circuit chain, DJS-1000 |
| 18 | Mute-with-the-bar: mute and unmute on the next bar line | Drops land on the one | Quantised mute | S | SooperLooper quantised mute |
| 19 | Deck ducking and sidechain kept (existing feature, per deck) | Beat sits over the track | Existing code | S | Traktor, Harvesta pattern.rs |
| 20 | Kits: the 808 kit, then the user's own samples, then drum stems of a playing track | Beat that matches the track | Sample loader; stems split (IR-206) | L | IR-185, IR-206, HV-158 row |
| 21 | Tempo follow: lock to the master clock; one-bar re-sync button | Never off beat | Existing clock | S | Traktor, Giada |
| 22 | Pattern tools: clear, copy lane, random fill of a lane | Quick start from empty | Edit commands | S | TR-6S, Volca |
| 23 | Output: own mixer channel or send to FX; FX1/FX2 buttons | Same routing as the Loop Deck | Mixer routing | M | Loop Deck spec, HV-158 extras |
| 24 | Save: patterns with the set or global library; recall by number | Bring the same fills to each gig | File format; set storage | M | PO-12, DJS-1000 scenes |

## 4. How a pattern sequencer could map onto the four sizes and the X1

Grid under discussion: 8 sounds x 16 steps. Pixel budget from the Loop Deck spec: slot 634 x about 228 content after strip and header; row heights S=18, M=28, L=19, XL=64.

### 4a. Sizes

| Size | Option A: lanes as rows (as the Loop Deck) | Option B: grid for the selected lane only |
|---|---|---|
| Small | 8 rows of 18. Each row: number, sound name, a strip of 16 mini cells (about 6 wide = 96), dial, MUTE. Cells show on/off and the playhead. No editing in this size, or edit by click on a cell | One 18 high line: selected sound, 16 cells, prev/next sound; the other 7 as 7 dots (on/off/mute) |
| Medium | 8 rows of 28: line 1 number, name, tune/decay; line 2 16 cells (about 14 wide), dial, MUTE | Two big rows of 8 cells (as Traktor's grid) for the selected sound; below it the 8 sounds as a one-line mute strip |
| Large | 8 core rows of 19, the selected row opens: 16 cells with beat numbers, swing/accent controls, fill buttons | Core line for 8 sounds; selected lane opens as the 16-cell editor |
| Extra large | Ruler with 16 steps and beats; 8 lanes of 64 high with the step cells in the lane (about 22 wide), one shared playhead; right column: dial per lane (vol, tune, decay), MUTE, FILL button | Same, with a velocity/accent strip under the selected lane |

Common to all: sizes S/M/L/XL header buttons; deck top strip SYNC, MASTER; pattern length selector 16/32 (replacing 4/8/16/32 for loop length); pattern slot buttons 1-8 (+FILL) near the header.

### 4b. X1 MK1 half: 8 buttons, no pads, no jog

| Mapping | Buttons 1-8 do | Other controls needed | What it makes easy | What it makes hard |
|---|---|---|---|---|
| M1 Mutes | Toggle mute of lane 1-8 (quantised to the bar or immediate) | A shift layer for pattern switch and FILL; encoders for volume/pattern | Performing a beat like a mixer: drop and bring back lanes | No way to add hits or edit steps |
| M2 Live hits | Hit lane 1-8 now (quantised or free); a hold-toggle layer turns the same buttons into mutes | A mode button (HIT/MUTE); a FILL button | Live finger drumming | Eight buttons only; no pads feel; a mode must be remembered |
| M3 Step toggles | Buttons 1-8 = steps 1-8 (1-16 with a page button) of the selected lane; an encoder selects the lane | Page button, lane encoder | Editing with no screen click | Slow while performing; the DJ edits during a set only a little |
| M4 Mixed layers | Default = mutes (M1). Hold SHIFT = hits (M2). Hold EDIT = step toggles (M3). A fixed button (e.g. button 8 on a second press) = FILL | Layer indication on the screen | One logic for all uses | Layers must be learned; the X1 has few free buttons beside FX/loop functions |

Notes: the X1 MK1 has no jog and no pads, so any note-repeat or roll on a pad cannot be assumed; a held button is the way (idea 15). Which buttons are free on the X1 depends on the deck mapping for Loop Deck; not checked here.

## 5. Questions for the requirements session (one decision each, at most 12)

1. How many steps in a pattern: 16 only, 16 with an optional second page to 32, or longer (up to 64 as the DJS-1000)?
2. How many patterns does a deck hold, and how do they switch: by a number 1-8 chosen live, queued to the end of the bar, or at once?
3. Which sounds: the existing 808 kit only, the user's own samples on the 8 lanes, or drum stems of the playing track (kick, snare, hats) as lanes?
4. Fill behaviour: one FILL button that plays a fill pattern at the next bar, auto fill every N bars, both, or neither? Is the fill a second pattern or flagged steps inside the same pattern?
5. Swing: none, one amount for the deck, or an amount per lane?
6. Step values: on/off only (as today), or also accent/velocity per step?
7. Can the DJ play hits live on the 8 buttons, and if so quantised to the grid, free, or both?
8. Should live hits be recordable into the pattern (write mode), or only played over it?
9. Per-lane controls on a row: which of volume, mute, tune, decay, and are choke groups (closed hat cuts open hat) wanted?
10. Which X1 mapping: mutes, live hits, step toggles, or the mixed layers (section 4b)? Which button is FILL?
11. What is saved and where: the pattern with the set only, a library of named patterns, both? Does the deck remember its last pattern on reload?
12. How does the Pattern Deck relate to the FX-unit Pattern Player: the FX mode stays as it is, is replaced by the deck, or both share one engine?

## 6. What could not be verified

- TR-8S: not read separately; the TR-6S manual was read (extracted from PDF; sections on pp. 9-23).
- SP-16: only the DJS-1000 manual was read in text; SP-16 only seen as a search result.
- Volca Beats: the manual PDF has English, Spanish, German in one file; only the English index and button list were read, not the full chapters; hardware swing and accent not verified. Active Step and Step Jump come from Korg's product page text (via search).
- Circuit: only search excerpts; fill-in, mute and per-step details not read; the "4 x 8 grid" claim is not confirmed.
- Elektron: no official manual text read; FILL and conditional trig facts are from a third-party summary and forum threads.
- Traktor Pro 4 own manual: not read on the web (Traktor Play guide and blog used; the code repo's manual copy was not opened). Ducking text comes from the Play guide page.
- Choke group behaviour on the 808 / TR-6S: [memory], not read in the manual.
- io-808: the repository was verified by its package.json and README; whether it is the "official" site repository beyond that is not checked.
- Hydrogen and Giada: only headers and a few implementation snippets read; nothing built or run; line numbers are those of the cloned commit.
- Idea sizes (S/M/L) are rough estimates, not checked against the code.
- The X1 MK1 button map for the Loop Deck was not looked up.

## Appendix: clones (read only, nothing built or run)

| Folder | Repository | Commit | Declared licence (fact only) |
|---|---|---|---|
| C:\HvCapture\research\io-808-src | vincentriemer/io-808 | e744408089a4a75dfd1a336937ffb930ec9c5e7d | MIT |
| C:\HvCapture\research\hydrogen-src | hydrogen-music/hydrogen | 00509be4aae5d4ca64a95428c9f33d08210e4f96 | GNU GPL v2 |
| C:\HvCapture\research\giada-src | monocasual/giada | 2ec299abc3981691dcb96ee081b89fe6d7b14f4f | GNU GPL v3 |
