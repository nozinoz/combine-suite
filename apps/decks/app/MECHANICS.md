# Mechanics sheet: what the original does and the numbers Harvesta PRO v0.1 uses

Sources: Traktor Pro 4.exe (decompiled with Ghidra in Deep mode; stripped MSVC x64, so functions only
have generated names), the original's own QML/screen definition files under Resources64\qml, the two
reference pictures of the original the person supplied, and facts the person supplied
(marked "the person"). Anything marked **estimated** was searched for and not found; the value is my
choice. This app's code was written from this sheet, not copied from the decompiled code.

## Decks and transport

| Item | Value | Source |
|---|---|---|
| Decks | 4 (A, B, C, D); a 2-deck view with the full mixer, and a 4-deck view | reference pictures 2 and 1 |
| Hot cues per deck | 8 | strings "Hotcue1 State" to "Hotcue8 State" referenced in sub_140583e40; format string `track.cue.hotcues.%d.*` in sub_140781cf0 |
| Cue types, in order | Cue, Fade-In, Fade-Out, Load, Grid, Loop (0 to 5); all are used (see "Decks and transport (manual)") | QML enum metadata `QtEnumCueType` at 0x14322a8a0 |
| Loop sizes | 1/32 … 32 beats (index 0 to 10); the loop bar shows 1/8 … 32 | Defines/LoopSize.qml; reference pictures |
| Default loop size | 4 beats | highlighted in both reference pictures |
| Beat jump sizes | 1/32 to 32 beats, forward and back, plus "loop size" | Defines/JumpSize.qml |
| Default tempo range | 8 % | `Transport.Pitch.Fine` default 8.0 (float at 0x143184be0) set in sub_140c04fe0 |
| Tempo range choices | ±2, 4, 6, 8, 10, 12, 14, 16, 18, 20, 25, 35, 50, 100 % | the person (Preferences > Transport); 6/10/16/Wide also in sub_140923640 and TempoRangeSwitch.qml (Range100ct) |
| Tempo formula | speed = 1 + fader x range/100 (fader -1..+1) | standard pitch-fader behaviour, **estimated** |
| Tempo bend sensitivity | 100 % (progressive bend off), adjustable 0-200 % | `Transport.PitchBend.Sens` 100.0 (0x143174320), `Transport.PitchBend.Progressive` 0, sub_140c04fe0; range from the online manual (Preferences > Transport > Tempo Bend) |
| Tempo bend amount at 100 % | +/-4 % speed while held | **estimated** (searched the settings defaults in sub_140c04fe0 and the manual: only the sensitivity is given) |
| Cue button | stopped: set cue at playhead, held it plays from the cue; playing: jump to cue and stop | manual 1128-1129, 2273-2278 (see "Decks and transport (manual)") |
| Sync | tempo sync plus beat (phase) sync to the master deck; MASTER button picks the master | `IDS_TRANSPORT_TEMPOSYNC` / `IDS_TRANSPORT_BEATSYNC` in sub_140a203e0; pictures |
| Sync Mode settings | `Transport.SyncMode` stored 0 (shown as Beat Sync in picture 9); `Transport.MasterQualified` on (automatic tempo master); `Transport.Synchronize.Start` off; `Transport.Loops.PhaseSyncOnExit` on | settings defaults in sub_140c04fe0 (0x140c0a994, 0x140c0a9eb, 0x140c0a2a8, 0x140c0a3ca); settings model sub_140c68640 |
| TempoSync | tempo locked; the beat is lined up only when SYNC is pressed | online manual, Sync Modes / Preferences > Transport |
| BeatSync | tempo and beat locked to the grid; after any nudge or drag the beat is lined up again when the deck plays normally | online manual, Sync Modes / Preferences > Transport |
| Phase sync on loop exit | leaving a loop on a synced deck lines its beat up with the master again (Preferences > Transport > Loops, on) | `Transport.Loops.PhaseSyncOnExit` = 1, sub_140c04fe0 at 0x140c0a3ca |
| Tempo master hand-over | the deck you start becomes master; when it stops or ends, a playing synced deck takes over | online manual, Automatic Tempo Master Assignment |
| Keylock | keeps pitch when tempo changes | `IDS_SAMPLEDECKS_SLOT_KEYLOCK`; method here is Signalsmith Stretch (MIT), fed from ahead of the playhead so the sound is on the playhead (src/stretch.rs; **estimated** method) |

## Decks and transport (manual)

Source: the original's user manual (text copy; line numbers given), the settings defaults function
**sub_140c04fe0** (setting names given), and strings in the original's executable (Preferences dialog
layout and tooltip texts `IDS_T4_DECK_*`, `IDS_LOADING_*`, `IDS_TRANSPORT_*`, `IDS_TRACK_DECKS_*`,
`IDS_DECKS_LAYOUT_*`). Code: src/grid.rs (beatgrid, cue points, keys, tap), src/transport.rs (deck
actions), src/engine.rs (Deck, render), src/ui_deck.rs (deck sizes, header, Advanced Panel), src/wave.rs.
Items marked **estimated** are not stated in any of these.

### Transport

| Item | Value | Source |
|---|---|---|
| Transport buttons | Play/Pause, CUE, CUP, Flux, Reverse | manual 1118-1134 |
| CUE | playing: back to the Floating Cue Point and pause; paused: a new Floating Cue Point at the playhead (closest beat with SNAP); held on a paused deck it plays from the cue, released it returns there and pauses; Play while holding keeps playing | manual 1128-1129, 2273-2278, 2551-2557; tooltip IDS_T4_DECK_PLAY_CUE_SWITCH |
| CUP | jump to the Floating Cue Point and play: Instant (at the click) or On Release; with QUANT on a playing deck the jump keeps the beat phase | manual 1130, 6879-6882; dialog strings "Cue Play (CUP) Mode", "Instant", "On Release"; default Instant **estimated** |
| Flux mode | a button arms it; while a loop runs, a hotcue or beat jump is held, or Reverse is held, a virtual playhead runs on at the playing speed; when the action ends playback continues there; green Flux playhead in the waveform; a FLUX indicator flashes in the deck header (4 Hz **estimated**) | manual 1131, 2290-2310; tooltip IDS_T4_DECK_PLAY_FLUX_SWITCH ("selected transport functions work in a momentary fashion") |
| Reverse | held: plays backwards with Flux engaged; released: playback goes on where the track would have been | manual 1133, 2312-2318; tooltip IDS_T4_DECK_PLAY_REVERSE_SWITCH |
| Hotcue on a stopped deck | click and hold: plays from the hotcue while held, back to it and paused on release | manual 2270-2278 |
| Hotcue on a playing deck | jumps there and plays on (QUANT keeps the phase); in Flux mode momentary | manual 2271-2272, 2292-2301 |
| Floating cue follows a triggered hotcue | yes | **estimated** |
| SNAP | engine flag `snap`: cue points, hotcues, loop in/out, auto loops and stripe clicks go to the closest beat | manual 742-743, 2486-2487 |
| QUANT | engine flag `quant`: on a playing deck jumps (hotcues, cue list, prev/next cue, CUP, stripe clicks) land on the same beat phase as the playhead (offset kept within ±1/2 beat) | manual 762-765, 3515-3516 |
| SNAP / QUANT default | both on; the buttons themselves belong to the Master panel (mixer package) | **estimated** (no setting in sub_140c04fe0) |
| Jump to track start | button at the stripe | tooltip IDS_T4_DECK_STRIPE_BACK_SWITCH; manual 1191-1192 |
| Stop playback at end of track | on: the deck stops at the end; off: it stays in play at the end (silent), so a newly loaded track plays | manual 6728; Loading.Security.StopDeck = 1 (sub_140c04fe0) |
| Mouse Control | Vinyl (default): a click on the waveform stops the track like a hand on a record, dragging scratches, releasing plays on; Snap: a click jumps to the nearest beat and stops, held on a paused deck it works like CUE, right-click works like Play | manual 2464-2475, 6864-6877; dialog strings "Vinyl", "Snap"; default **estimated** |
| Tempo Bend Progressive | off; on: the bend grows while held, 1 + 1.5 x seconds, up to 4x | manual 6789-6792; Transport.PitchBend.Progressive = 0 (sub_140c04fe0); growth **estimated** |
| SYNC dims | when the phase differs from the master by more than 3 % of a beat | manual 6798-6806; threshold **estimated** |

### Cue points

| Item | Value | Source |
|---|---|---|
| Types and colours | Floating Cue white; Cue blue; Fade-In and Fade-Out orange; Load yellow; Loop green; grid markers white | manual 2512-2540; QtEnumCueType order 0-5 (0x14322a8a0) |
| Cue Type menu | Cue, Fade-In, Fade-Out, Load, Grid, Loop; Loop turns the cue into a Loop In point (length = current loop size, **estimated**); Grid turns it into a grid marker | manual 2606-2625, 6442-6443 |
| Stored per track | the cue list (type, position, length, name, hotcue 1-8) and the beatgrid are written to the collection (`cues=` and `gridm=` fields) and come back when the track is loaded | manual 2503-2506 |
| New cue name | "n.n." | **estimated** |
| STORE | stores the Floating Cue Point (or the active loop) in the cue list and maps it to the next free hotcue | manual 1384, 2559-2565; tooltip IDS_T4_DECK_ADV_CUE_STORE_SWITCH |
| Empty hotcue clicked | stores a cue at the playhead (closest beat with SNAP) or the active loop | manual 2252-2266 |
| MAP | the next hotcue pressed gets the displayed cue; the button it was on becomes empty | manual 1382-1383, 2280-2288 |
| Prev / Next Cue | the stored cue before / after the playhead (10 ms tolerance, **estimated**); jumps and selects it | manual 1372-1373, 2582-2587 |
| Cue list | stored cues and grid markers ("Beat Marker") in track order; choosing one jumps there | manual 1379, 2589-2597; tooltip IDS_T4_DECK_ADV_CUE_CUE_LIST_DROPDOWN |
| Cue position | mm:ss:ms | manual 1375-1376 |
| Rename | click the name field | manual 2599-2604 |
| Delete (bin) | deletes the selected cue or grid marker | manual 1381, 2627-2632 |
| Move Cue BWD / FWD | nudges the selected cue by the MOVE page's size | manual 2568-2575; tooltips IDS_T4_DECK_ADV_CUE_MOVE_*; step **estimated** |
| Load marker | with "Initially cue to Load Marker" a loaded track cues to its Load marker | manual 2529-2533, 6738-6739; Loading.Advanced.CueToMarker = 0 (sub_140c04fe0) |
| Fade Out / Fade In | with "Activate Fade In & Fade Out Markers": when a playing deck's playhead passes a Fade Out marker, the other deck of its pair (A-B, C-D), if loaded and stopped, starts from its (first) Fade In marker and the crossfader auto-fades to it; Cruise loads the next track in time and leaves the start to the markers | manual 2634-2664, 6741-6742; tooltip IDS_LOADING_ACTIVATE_FADE_IN_AND_FADE_OUT_MARKERS; Transport.Synchronize.FadeMarkers = 0 (sub_140c04fe0); pair rule and crossfade **estimated** |
| Automatic Markers "Grid Marker and Hotcue" | a track without stored cues gets an "AutoGrid" cue on hotcue 1 at the first beat | Browser.BPM.AutomaticMarkers = 2 (sub_140c04fe0); dialog string "Grid Marker and Hotcue" |

### Loops

| Item | Value | Source |
|---|---|---|
| Loop size click | starts a loop of that size at the playhead at once (ACTIVE lights green); on an active loop it resizes it; the active size again switches it off (**estimated**) | manual 2694-2700 |
| Loop size control | shows 5 sizes at a time; the arrows scroll and flash when the selected size is out of view | manual 1164-1167; 5 **estimated** |
| ACTIVE | on: switches the loop off; off: the loop around the playhead or the next one ahead (stored loops and the last loop's markers), else a new auto loop | manual 1174-1175, 2702-2703, 2718-2724 |
| Loop markers | stay visible (green lines) after the loop is switched off | manual 2722-2724 |
| IN / OUT | IN sets the Loop In point, which is also the Floating Cue Point; OUT sets the end and activates the loop (from the IN point, or moves the end of an active loop) | manual 1169-1172, 2705-2716; tooltips IDS_T4_DECK_LOOP_IN_SWITCH / _OUT_SWITCH |
| Backward loop | right-click a loop size: a loop of that size ending at the playhead | manual 6016-6018 (Backward Loop Size Select + Set); control **estimated** |
| Auto-Detect Size | a track shorter than this many seconds is looped as a whole when loaded (green markers at start and end) | manual 6846-6848; Transport.Loops.AutodetectSize = 10 (sub_140c04fe0); unit from the dialog's "%3d sec" |
| Phase sync on loop exit | as before (Transport.Loops.PhaseSyncOnExit = 1) | sub_140c04fe0 |

### Advanced Panel

| Item | Value | Source |
|---|---|---|
| Where | below the loop controls, per deck pair; only in the Full and Advanced deck sizes; the Advanced Panel button switches the pair between Full and Advanced | manual 1032-1034, 1339-1344, 6898-6900 |
| Pages | MOVE, CUE, GRID; the page shown on opening is set per deck in Preferences > Track Decks > Advanced Tabs (default CUE, **estimated**) | manual 1346-1356, 6945-6948 |
| CUE page | Hotcue 1-8, STORE, MAP, Prev / Next Cue, Cue Position, Cue List with the name, Cue Type, Delete, Move Cue | manual 1358-1384 |
| MOVE page | Move Mode BeatJump / Loop / Loop In / Loop Out; Move Size 1/32..32 beats, LOOP (current loop size), FINE and xFNE; BWD / FWD | manual 1386-1405, 2740-2774 |
| FINE / xFNE steps | 1/64 and 1/512 beat | **estimated** |
| MOVE BeatJump | jumps along the grid (an active loop moves with the playhead); held in Flux mode it is momentary | manual 1401-1405 |
| MOVE Loop / Loop In / Loop Out | moves the loop (and the playhead with it), or only its start or end (loop size changes) | manual 2740-2771 |
| GRID page | Set Grid Marker, Delete (the marker on or left of the playhead), Prev / Next marker (sets the playhead there), Move marker BWD / FWD, BPM display (double-click to type, drag to change), BPM - / + (right-click: 4 beat lines), x2, /2, TAP, Reset BPM, Reset GRID, Analysis Lock, Beat Tick | manual 1407-1451 |
| Move Grid Marker step | 1 ms | **estimated** |
| Stripe while editing | GRID page open: cue flags hidden in the stripe; MOVE or CUE page open: grid markers hidden in the stripe | manual 3540-3542 |
| Grid Edit Contrast | GRID page open: outside the tempo zone being edited the waveform is darkened by 60 % x 170/255 | WaveDisplay.GridEditContrast = 60 (sub_140c04fe0); tooltip IDS_DECKS_LAYOUT_GRID_EDIT_CONTRAST; darkening **estimated** |

### Beatgrid

| Item | Value | Source |
|---|---|---|
| Grid markers | one or more; each sets the tempo until the next (tempo zones); analysis sets one | manual 1731-1745 |
| Whole beats per zone | a zone between two markers always holds a whole number of beats; setting or moving a marker fits the zone tempo to the nearest whole count; in-between tempos are not allowed | manual 1449-1451, 3574-3580 |
| BPM - / + | one beat line less / more in the current zone (the last zone counts to the track end) | manual 1444-1447, 3572-3575 |
| x2, /2 | double / halve the zone tempo (an inner zone stays whole) | manual 1433-1434 |
| TAP | the tempo of the taps, set after the fourth tap; taps more than 2 s apart start again; the last 8 are averaged | manual 1430; tooltip IDS_T4_DECK_ADV_GRID_TAP_SWITCH; 2 s / 8 **estimated** |
| Reset BPM | the analysed tempo for the current zone; markers stay | manual 1431-1432 |
| Reset GRID | back to the analysed tempo and first beat, manual markers removed | manual 1428-1429 |
| Analysis Lock | locks grid and tempo against analysis and user (grid edits do nothing); stored as the track's lock flag | manual 1419-1420; tooltip IDS_T4_DECK_ADV_GRID_LOCK_SWITCH |
| Beat Tick | a 1.5 kHz, 25 ms tick on every beat of the grid, only in the headphones (internal mixer) | manual 1436-1442, 3544-3551; sound **estimated** |
| Sync and phase | tempo and phase come from the zone at the playhead; Beat Sync and phase sync on SYNC use it (tested with a 120 / 128 BPM two-zone grid) | manual 1735-1738, 3515-3523 |
| Grid Markers reset Downbeat | on: bar lines count from each grid marker | Wavedisplay.GridResetDownbeat = 1 (sub_140c04fe0); tooltip IDS_DECKS_LAYOUT_GRID_RESET_DOWNBEAT |
| Edited grids kept | a track with a stored (edited) beatgrid keeps it when loaded, like a locked one; a new analysis from the Analyze dialog replaces it | **estimated** |

### Key lock

| Item | Value | Source |
|---|---|---|
| Key Lock button | in the stripe; locked it shows the original key in its key colour, transposed the resulting key and the offset ("5m +1") | manual 1785-1806, 2334-2386; tooltip IDS_T4_DECK_STRIPE_KEY_LOCK_SWITCH |
| Semitone up / down | transposes the locked key (-12..+12, **estimated** limit; the manual advises at most 2); locks the key first if needed | manual 2354-2386 |
| Off then on | resets the transposition | manual 2429-2440 |
| Key Lock Mode | Normal (default) or Scratch (off below -30 % or above +50 % speed) | manual 6833-6837; dialog strings "Scratch", "Normal"; TimeStretch.KeyLockRange (sub_140c04fe0 writes 0 and then 1; default Normal **estimated**) |
| Appearance | "Displaying resulting key and offset" on; off: the button is blue without key information | manual 6839-6842; TimeStretch.ShowResultingKey (sub_140c04fe0) |
| Resulting Key field | the nearest key and the cents away from it ("9m +48c"), with or without Key Lock (tempo change counted when unlocked) | manual 2408-2427; format "%+.0fc" in the executable |

### Waveform and stripe

| Item | Value | Source |
|---|---|---|
| Zoom | + / - / = buttons on the waveform while the mouse is over it; -1..+1, default -0.75; 16 s across fully out, 0.25 s fully in, 2^(4-3(z+1)) s; step 0.25 | manual 2468-2471, 6966-6970; Deck.Default.Zoom = -0.75 (sub_140c04fe0); mapping and step **estimated** |
| PlayMarker Position | 0-100, default 50 (0 left, 100 right) | manual 6958-6960; Wavedisplay.PlayMarkerPos = 50 (sub_140c04fe0) |
| Grid Mode | Full / Dim (default) / Ticks / Invisible | manual 6920; WaveDisplay.GridMode = 1 (sub_140c04fe0); dialog strings |
| Bar markers | on: bar lines brighter (every 4 beats); in Invisible mode a short tick | manual 6922; Wavedisplay.ShowBarMarkers = 1 |
| Minute markers | ticks on the stripe each minute | manual 6921; Wavedisplay.ShowMinuteMarkers = 1 |
| Track End Warning | the stripe flashes red (2 Hz, **estimated**) from N seconds before the end, 0-120 s, default 30 | manual 2482, 6953-6956; Wavedisplay.WarningClock = 30 (sub_140c04fe0) |
| Stripe clicks | jump with SNAP and QUANT | manual 2484-2487 |
| Stripe View Fit | Track (Record needs timecode, not part of this app) | manual 6962-6964 |
| Colour mode | Spectrum only (as before) | Wavedisplay.ColorMode = 0 |

### Deck sizes and header

| Item | Value | Source |
|---|---|---|
| Sizes | Micro: header row 1 (title, remaining time, tempo), Play, stripe. Small: + transport, Key Lock, bend, tempo fader, phase meter, SYNC / MASTER, cover. Essential: + waveform, loop controls. Full: + full header (3 rows). Advanced: + Advanced Panel | manual 448-526, 6898-6900 |
| Per deck pair | Size A & B, Size C & D, saved per screen layout; a double-click in the deck header switches to the next size | manual 429-446, 6898-6900 |
| Defaults per screen layout | Essential: Essential; Extended: Essential; Mixer: Full; Parallel: Small (Parallel Slim); Preparation: Advanced; Browser: Micro | **estimated** (reference pictures) |
| Parallel layouts | the deck waveforms are stacked above the decks (Parallel Slim = Small, Parallel Full = Full / Advanced) | manual 528-559 |
| Show Deck C & D | off: decks C and D hidden and muted | manual 6902-6903 |
| Tempo Fader | shown per deck (A-D) | manual 6905-6907 |
| Deck header rows | Top / Middle / Bottom row with three fields each (top row larger); fields Nothing, Title, Artist, Album, Genre, Label, Comment, Remixer, Mix, Catalog No, Key Text, Key, Resulting Key, BPM, Base Tempo, Tempo, Tempo Range, Elapsed Time, Remaining Time, Total Time, Beats, Beats to Cue, Gain | manual 1044-1063, 6938-6943; field names after the executable's list ("Beats to Cue", "CatNo", "Pitchfader Range", "Resulting Key", "Track BPM", "Total Time", "Total Gain") |
| Default header | Title / Remaining / BPM; Artist / Elapsed / Tempo; Album / Resulting Key / Base Tempo | manual 1050-1063; arrangement **estimated** (Fileinfo.* are strings not read) |
| Beats / Beats to Cue | phrase.bar.beat with Bars per Phrase (bar.beat when 0); Beats to Cue counts down to the next cue ahead | manual 6858-6862; formats "{:3}.{}.{}", "-{:3}.{}.{}", "{:3}.{:1}" in the executable; Bars per Phrase default 4 **estimated** (View.PhraseLength has no value in sub_140c04fe0) |
| Deck letter | orange for the focused deck (a click in a deck focuses it); a click on the letter opens the deck menu (Track Deck flavour, deck size, Unload) | manual 1012-1014 |
| Duplicate Deck | drag a deck header onto another deck, or load a track that another deck holds: track, position, play state, cues, grid, loop, tempo and key lock are copied | manual 6729-6732, 6409-6416; Loading.Security.DuplicateWhenLoadingSameTrack = 1; copied tempo / key lock **estimated** |

### Loading

| Item | Value | Source |
|---|---|---|
| Loading only into stopped Deck | on | manual 6725-6726; Loading.Security.NoLoading = 1 |
| Load next at end of track | off; on: when a track ends, the next one of the list it came from loads (into the playing deck too, and plays if the deck still plays) | manual 6735-6736; Loading.Advanced.AutoLoad = 0 |
| Reset all Deck controls when loading | off; on: tempo, bend, sync, key lock (off), transposition, Flux, loop size, Beat Tick | manual 6761-6762; Loading.Reset.Deck = 0 |
| Reset all mixer controls when loading | off; on: gain, EQ, kills, filter, volume, FX assignment, Mixer FX | manual 6764-6765; Loading.Reset.Mixer = 0 |

### Not rebuilt (and why)

| Item | Why |
|---|---|
| Stem Deck, Remix Deck, Live Input, scratch (timecode) control, Platter / Scope | other deck flavours and hardware; only the Track Deck is part of this app |
| AUTO GRID button | in the tooltips but not in the manual's GRID page |
| Cue Point / Grid Marker Visibility settings | in the dialog but not in the manual; the manual's fixed rule (hidden while editing) is used |

## Mixer

| Item | Value | Source |
|---|---|---|
| Gain knob curve | gain = 4 x^2 (knob x 0..1): -inf at 0, 0 dB at centre, +12.04 dB at full | dB display helper sub_14057ce20: 20 log10(4 x^2), constants 4.0 @0x143179438, 20.0 @0x143179468 |
| EQ types in the original | Classic, P600, NUO, P800, Z ISO, Xone, Ladder | strings referenced from sub_140583e40 (0x14058b66e onwards) |
| EQ classes in the code | EQClassic, EQP600Legacy, EQNeo4Legacy (NUO), EQP800, EQP900Iso (Z ISO), EQXoneLegacy; channel filters ZFilter, XoneFilterHand, LadderFilterHand | C++ class names (RTTI) in .data, e.g. `.?AVEQClassic@FX4@NI@@` at 0x161c86278; EQClassic function table at 0x143ff2aa0, ZFilter at 0x143ff0ec0 |
| EQ types here | Classic (default, from the code below), P600, NUO, Xone, Z ISO, P800 (see "Mixer, master and preferences (manual)") | the five besides Classic are an **estimated method** (their code was not read) |
| Gain table | gain(i) = 2^(i/60 - 20), i = 0..2400, read with linear interpolation (1/60 octave per step) | sub_1404de380 (2.0 @0x143179410, 1/60 @0x1431793d8, 20.0 @0x143212070) |
| Classic EQ knob -> gain | i = 239.17882 x + 1080.41064 for x < 0.5; i = 119.58941 x + 1140.20532 for x >= 0.5; per-stage gain 0.2509 .. 1.0 .. 1.9952; kill = gain 0 | sub_140dbce10 (0.5 @0x143172040, constants @0x143ff2b58..64); kill sub_140dbd050 |
| Classic EQ structure | two cascaded state-variable filters with damping 2 (hp = x - 2 bp - lp; out = gH hp + 2 gM bp + gL lp; bp += c hp; lp += c bp), the same band gains in both stages, so -24 dB .. +12 dB overall | process sub_140dbcbb0 (mid gain doubled in sub_140dbce10); matches the person's +12/-24 dB |
| Classic EQ frequencies | c1 = 3298.575/sr (about 525 Hz), c2 = 6597.15/sr (about 1050 Hz) | sub_140dbcb70 (@0x143ff2b68, @0x143ff2b6c) |
| Classic EQ smoothing | gains glide over 128 samples (1/128 per sample); 1e-12 added against denormals | sub_140dbd1e0 (1/128 @0x14318371c), 1e-12 @0x143184b28 |
| Isolator EQ | band split at 250 Hz and 2.5 kHz with 24 dB/octave slopes (two 12 dB stages), 4 x^2 knob curve, full kill at 0 | slope: online manual ("Z ISO: a full kill isolator EQ with a 24 dB/octave slope"); split points and curve **estimated** |
| Kill | HI / MID / LOW (and Xone MID LO) Kill buttons next to the EQ knobs; right-click on a knob is now the manual's "jump to value" gesture | manual 1565-1566, 4963-4976 |
| Filter knob (ZFilter) | left of 0.5: 4-pole low-pass at MIDI note 131 + 88 (2x - 1) (15.8 kHz .. 98 Hz); right: 4-pole high-pass at note 30 + 82 (2x - 1) (46 Hz .. 5.3 kHz); cutoff Hz = gain table at 5 note + 1381.8816; tan prewarp w + w^3/3 + 0.1333 w^5; fixed feedback 0.252, make-up gain 1.252; wet fades in over (x - 0.46)·25 / (x - 0.5)·25 | process sub_140d9ff80 (constants @0x143ff22c4, 0x143219bd0, 0x143184be8, 0x143ff22c0, 0x143184bd0, 0x1433141b4, 0x143184b44, 0x143ff2270, 0x143ff22e0, 0x143ff22b0, 0x143ff2284, 0x14317946c); the w = fc·pi/sr scaling is inferred |
| Crossfader assignment | A and C left, B and D right (changeable) | `IDS_T4_CHANNEL_CROSSFADER_A_LEFT_SWITCH` etc. in sub_140a203e0; C/D sides **estimated** |
| Crossfader curve | smooth .. sharp, set in Preferences > Mixer; w = 1 - 0.96 c; left = sin(pi/2 x clamp((1-p)/w)), right = sin(pi/2 x clamp(p/w)) | setting confirmed by the person and `Mixer.Crossfader.Curve` (sub_140962f40); formula **estimated** after three searches: the crossfader form sub_140b2d150 only formats "%+3.0f%%"; no pow/powf calls in the mixer code (0x140570000-0x140700000); the 19 loads of pi/2 belong to effects |
| Auto-fade time | 3.0 s | `Mixer.CrossfadeTime` default 3.0 (0x143172078) in sub_140c04fe0; read as a whole number in sub_1405367f0 |
| Headphones | per-channel CUE, MIX and VOL knobs; outputs 3-4, split, or a second device | pictures; routing choices **estimated** |

## Effects

| Item | Value | Source |
|---|---|---|
| FX units | 4 (2 by default; 1/3 share the left panel, 2/4 the right) | manual 805-809, 4885-4892; reference pictures |
| Effects offered | the 31 of the Effect Reference plus Filter:92, preceded by "No effect" in each selector; Traktor's 11 mod-pack effects are listed greyed as not yet available (B16), see "Effects (manual Effect Reference)" below | manual 7652-8544; ids from sub_1405a2b10 |
| Dry/wet law | dry = cos^2(x pi/2), wet = cos^2((1 - x) pi/2) = sin^2(x pi/2) | sub_140e2e730 (pi/2 @0x1431e5198), called for parameter 4 of an effect's parameter handler sub_140e287b0; applied here to all effects except the D/RNG ones (inferred) |
| Default effect per FX slot | chosen per unit and slot by the effects manager | sub_140598ac0 (MixerDeck.cpp) via sub_14059f110 |

## Effects (manual Effect Reference)

Code: src/fx.rs (all effect DSP, units, Mixer FX), driven from engine.rs `render`. Effect ids are the
original's (EffectsManager::initFXDescriptors, **sub_1405a2b10**, read with the Deep engine); the Mixer FX table is
**sub_140599660**. "Estimated method" = the manual describes the behaviour but not the algorithm; a standard DSP
method was used. Rates written as fractions are fractions of a bar (4/4 = one bar = 4 beats of the master clock).

### FX units

| Item | Value | Source |
|---|---|---|
| Units | FX 1-4; Preferences > Effects "2 FX Units / 4 FX Units" (default 2) | manual 805-806, 7260-7261 |
| 4 FX Units | FX 1 and 3 share the left global panel, 2 and 4 the right; a small 1/3 (2/4) selector under the unit number switches which is shown; every mixer channel gets four FX Unit On buttons | manual 4885-4892 |
| Assigning | FX Unit On button per channel, lit orange; any unit on any number of channels | manual 2784-2792 |
| Instances | each channel assigned to a unit runs its own instance of the effect (the original keeps effects per mixer deck: MixerDeck.cpp, sub_140598ac0) | sub_140598ac0 / sub_14059f110; per-channel instances **inferred** |
| Unit number menu | Traktor's order: Group / Single / Pattern Player | Send (greyed) / Insert / Post Fader | Save Snapshot / Load Snapshot (greyed until one is saved); one dot = Single, three dots = Group, none for the Pattern Player. Routing here is the same setting as Preferences > Effects > FX Unit Routing | manual 825-826, 2799-2806, 2954-2962; review 3.F4 |
| Single mode | D/W, FX selector, three parameter knobs, three buttons, RST, FX On | manual 817-841 |
| Group mode | three FX selectors, three Effect Amount knobs, three Effect On buttons, chain D/W, FX On; chain order 1 > 2 > 3 | manual 843-862, 2913-2915 |
| Group amount knob | each effect follows its "Group Mode (1-Knob Control)" rule (fx.rs `group_params`); other parameters at the effect's defaults | Effect Reference |
| Group chain mixing | the chain D/W uses the dry/wet law; delays and reverbs add their echoes to the signal passing the chain, other effects replace it | **estimated** |
| Double-click a Group knob | back to its default | manual 2861-2863 |
| RST | Single mode: the three knobs and three buttons back to the effect's defaults (D/W kept); offered for every effect | manual 838-840, 2834-2836; "not for all effects" list not given, so **estimated** for all |
| Save Snapshot / Load Snapshot | Save: Single keeps the knobs and buttons, Group the three amounts; it becomes the effect's defaults (RST and switching recall it); saved in the settings file (fx_snap&lt;id&gt; lines). Load: puts the saved settings of the unit's effect(s) back at once (Single: knobs and buttons; Group: the amounts) | manual 2954-2962 |
| Restore parameters when switching FX | **off by default** (as Traktor's Preferences picture; the checkbox is on in the old setting file if it was saved on): picking an effect loads its defaults (or snapshot); off: the knobs keep their positions unless a snapshot exists | manual 7263-7264 |
| Routing | Insert (default): right before the channel filter. Post Fader: after the channel volume fader (before the crossfader), so tails stay audible with the fader down. Send: shown disabled (external mixer only) | manual 7243-7258, 4902-4936; crossfader position **estimated** |
| FX Panel Mode | FX1-FX4: Single / Group / Pattern Player (rc.41); default **Group** for all four (Traktor: FX1 Pattern Player, FX2-FX4 Group; kept on Group so existing set-ups and the X1 stay as they were). Saved as the fx_unit&lt;n&gt; line's mode letter G / S / P | manual 7266-7273, 2808-2812; prefs picture 14 |
| FX Pre-Selection | Available Effects / Pre-Selected Effects, Add, Remove, Up, Down; selectors list the pre-selected effects in that order (default: all, in reference order) | manual 7275-7286 (the manual swaps the column names in the Add / Remove text; the sensible direction is used) |
| Default effects | unit u starts on Delay, Reverb, Flanger rotated (unit 1: Delay, 2: Reverb, 3: Flanger, 4: Delay); Group slots the same trio | the original's default pre-selected FX for controllers, ids 13, 19, 1; per-unit rotation **estimated** |
| LFO RESET | Master panel button; restarts every LFO at phase 0 (highest point); Filter LFO / Filter:92 LFO / Phaser also have their own LFO RST button | manual 7735-7739, 7916, 8018, 8091-8094 |
| Master clock | the tempo master's beat grid (beats since its grid marker); free running at the last tempo when no master plays | manual 7663-7665 ("controlled by the Master Clock") |
| FX On light | orange (app colour #D06800 family); effect buttons light yellow | manual 841 ("light up yellow") |

### Pattern Player (rc.41)

Code: src/pattern.rs (kit, patterns, sequencer, voice, ducking), fx.rs `FxUnit::process_pattern`, ui_main.rs `pattern_panel`.

| Item | Value | Source |
|---|---|---|
| Mode | a third FX unit mode beside Single and Group, picked in Preferences > Effects > FX Panel Mode or the unit menu; assigned to decks and routed (Insert / Post Fader) like any unit; Send not available (as for the other units) | manual 864-873, 2796-2812, 2898-2926 |
| Controls | Volume (where D/W is), PLAY / STOP (where FX On is), Kit, Sample previous / next with its name, the 16-step grid with the play marker, Pattern, Pitch and Decay knobs, DUCK | manual 874-901 |
| Kit | one kit, "808": kick, clave, snare, clap, closed hi-hat, open hi-hat, shaker, ride (the manual's list). Samples: CC0 TR-808 set by Michael Fischer (Technopolis, 1994) via tidalcycles/sounds-tr808-fischer (app/assets/kits/tr808, CREDITS.md); not NI's kit | manual 893-895 |
| Patterns | Harvesta's own bank: 8 patterns of 16 steps (one bar of 16ths) per sound, sorted by increasing number of hits | manual 883-884 ("sorted by increasing activity"); contents **own** |
| Play / Stop | step 1 falls on the beat of the effects' master clock nearest to the press; pressed within the first 16th after that beat, step 1 sounds at once, otherwise the pattern comes in at the next step | manual 899-901; the late-press rule **estimated** |
| Clock | the effects' master clock (fx.rs `Clock`, the tempo master's beat grid or the free-running clock); one step per 16th; a jump of the clock (loop, cue) carries on at the step of the new position | manual 2884-2886 |
| Pitch | -12 .. +12 semitones by resampling (linear interpolation), no time stretch: +12 halves the length | manual 877-880 |
| Decay | the sound's length from 2 % to 100 % of the (pitched) sample, full level for the first half then a linear fade; full right = the sample untouched. Ducking release 200 ms .. 500 ms | manual 881-883; curve **estimated** |
| Volume | the sample's level (squared law) and the ducking depth | manual 874-875 |
| Ducking | at each hit the signal of every deck the unit is on drops by the Volume (1 - Volume) and recovers linearly over the release | manual 885-892; envelope shape **estimated** |
| Sample added | once, to the first deck the unit is on (A before B ...), into that deck's signal at the unit's place (Insert: before the channel filter; Post Fader: after the fader) | manual 2916-2926; one-deck rule **estimated** |
| One voice | a new hit cuts the sounding one with a 3 ms fade | **estimated** |
| Step edits | click a square to switch the step; kept per sound and pattern (turning the Pattern knob back and forth keeps them) and saved in the settings (fx_pp&lt;n&gt; line, edits as hex masks) | manual 2927-2935 |
| Snapshot | Save Snapshot on a Pattern Player unit keeps its settings and edits (fx_ppsnap line); Load Snapshot and switching a unit to the Pattern Player put them back | manual 2936-2940 |
| Controllers | Controller Manager: Pattern Player > Play/Stop, Ducking On, Sample Next / Previous, Volume / Pattern Selector / Pitch / Decay Adjust (FX Unit 1-4). The generic FX controls (X1 MK1 FX section) drive a Pattern Player unit: FX ON = Play / Stop, D/W = Volume, knobs 1-3 = Pattern, Pitch, Decay, buttons 1-3 = Ducking, Sample previous, next | own mapping of the X1's FX section |
| Not yet | the Pattern Player on an empty deck (a deck with no track does not run its units), more kits, Traktor's Pattern Player .tsi commands (ids 373-408) | manual 2898-2905 |

### Effects

| Effect (UI name) | id | Knobs / buttons | Values used | Group rule | Source |
|---|---|---|---|---|---|
| Delay | 13 | FILTER, FEEDB, RATE / FRZ, SPRD | RATE 1/32, 1/16, 1/8, 3/16, 1/4, 3/8, 4/4; SPRD L 1/32, 1/16, 1/8, 3/16, 2/4, 3/8, 4/4, R 1/32, 1/8, 3/16, 3/8, 3/8, 2/4, 4/4; FILTER open at left, cuts lows and highs to the right (HP 20 Hz-1.5 kHz, LP 20-2 kHz, **estimated**); FRZ closes the input, feedback 100 %; FEEDB 0-92 % (**estimated**); rate changes crossfade over 30 ms | RATE at medium feedback | manual 7656-7694 |
| Reverb | 19 | HP, LP, SIZE / FRZ | HP open at left, LP open at right, filters in the loop; FRZ input closed, output open | SIZE | manual 7695-7712 |
| Flanger | 1 | SPRD, FEEDB, RATE / UP, FR.R | RATE (min to max) 1/16, 1/8, 3/16, 1/4, 3/8, 2/4, 4/4, 2, 4, 8, 16 bars; FR.R 1/30 s .. 30 s; SPRD 0 .. 1/2 period; delay 0.3-6.3 ms (**estimated**) | RATE with FR.R | manual 7713-7745 |
| Flanger Pulse | 2 | SHAPE, FEEDB, AMNT / FB-, SPR | peak-triggered envelope (SHAPE: attack 0-0.3 s, decay 0.05-1.5 s, **estimated method**); AMNT bipolar | AMNT | manual 7746-7777 |
| Flanger Flux | 3 | FEEDB, PITCH / FB-, SPR | PITCH centre neutral, to either side 0.05 ms -> 10 ms (high -> low) | PITCH | manual 7778-7800 |
| Gater | 17 | NOISE, SHAPE, RATE / MTE, STT | RATE Off, 1/4, 1/8, 1/16, 1/32; SHAPE min-centre 1 %->50 % hold, 0 decay; centre-max 50 %->0 % hold, 0->100 % decay; STT 3/16; MTE passes only the noise | RATE | manual 7801-7830 |
| Beatmasher 2 | 14 | GATE, ROT, LEN / WRP, REV | FX On samples one bar; GATE left bypass -> centre buffer -> right gated; ROT 1/8 steps, continuous at minimum LEN; LEN 1/32, 1/16, 1/8, 1/4, 1/2, 4/4 (**estimated**); WRP re-sync each bar; REV reverse | LEN | manual 7831-7860 |
| Delay T3 | 29 | FILTER, FEEDB, RATE / FRZ, FR.R | FILTER centre open, left LP, right HP; RATE 4/4, 3/8, 1/4, 3/16, 1/8, 1/16, 1/32; FRZ input closed with the set feedback; FR.R continuous 4/4 .. 1/32 (exponential, **estimated**) without crossfade | RATE at medium feedback | manual 7861-7904 |
| Filter LFO | 7 | D/RNG, SHAPE, RES, RATE / UP, FR.R, LFO RST | D/RNG replaces D/W: bypass at full left, otherwise filter fully in and LFO range grows (9.5 octaves at max, **estimated**); SHAPE triangle -> saw with sharp decay; 4-pole ladder (**estimated method**) | RATE with FR.R (D/RNG 0.5, **estimated**) | manual 7905-7943 |
| Filter Pulse | 8 | SOFTEN, RES, AMT / P.SN, P.MD | envelope follower; P.MD peak mode, threshold 50 %, 80 % with P.SN; AMT centre neutral, right up, left down | AMT | manual 7944-7972 |
| Filter | 9 | HP, RES, LP / BRJ, DJM | HP bypass at left (20 Hz-10 kHz), LP bypass at right (40 Hz-20 kHz); BRJ removes the band between; DJM: LP becomes LP/HP, centre bypass | DJM LP/HP | manual 7973-8009 |
| Filter:92 LFO | 10 | as Filter LFO | 2-pole state-variable filter (mellower, less resonance; **estimated method**) | as Filter LFO (**estimated**: not stated) | manual 8010-8041, 7065-7066 |
| Filter:92 Pulse | 11 | as Filter Pulse | 2-pole state-variable filter | AMT (**estimated**: not stated) | manual 8042-8066 |
| Filter:92 | 12 | HP, RES, LP / BRJ, DJM | the Filter's controls on a 2-pole state-variable filter (mellower slope, less resonance; the manual describes the Xone model only in Preferences > Mixer and gives no controls for the plain Filter:92, so this is **estimated**) | DJM LP/HP | manual 7062-7064; sub_1405a2b10 |
| No effect | 0 | - | empty slot: passes the signal unchanged; picking it empties the slot; no knobs, no Group amount knob | - | review 3.F3 |
| Mod pack (WormHole, LaserSlicer, GranuPhase, Bass-o-Matic, PolarWind, EventHorizon, Zzzurp, FlightTest, Strrretch Slow, Strrretch Fast, DarkMatter) | - | - | **not yet available**: in Traktor's list, absent from the manual, so no controls or sound to build from; shown greyed at the end of every effect menu | - | review 3.F3 |
| Phaser | 4 | SPRD, FEEDB, RATE / UP, FR.R, LFO RST | as Flanger; 6 all-pass stages 200 Hz-6.4 kHz (**estimated method**) | RATE with FR.R | manual 8067-8101 |
| Phaser Pulse | 5 | SHAPE, FEEDB, AMNT / 8PL, SPRD | 6 or 8 poles | AMNT | manual 8102-8131 |
| Phaser Flux | 6 | FEEDB, PITCH / 8PL, SPR | PITCH centre neutral (16 kHz) to either side down to 200 Hz | PITCH | manual 8132-8155 |
| Reverse Grain | 15 | PITCH, GRAIN, SPEED / INV, FWD | FX On samples one bar, played backwards in two Hann-windowed grains (**estimated method**); PITCH normal at right, down 3 octaves at left; GRAIN 10-500 ms; SPEED normal at right; INV reversed grain order; FWD forward | GRAIN | manual 8156-8182 |
| Turntable FX | 16 | AMNT, R.SPD, B.SPD / BRK, RCK, REW | variable-rate read of the recent signal; B.SPD brake / spin-up 3 s .. 0.09 s, rewind to -3x (**estimated**); RCK 0.5-8 Hz | FX On = BRK, knob = B.SPD | manual 8183-8212 |
| Iceverb | 18 | ICING, COLOR, SIZE / FRZ | filter outside the loop (150 Hz-19 kHz, Q to 25); SIZE changes the comb lengths, so it bends the pitch in freeze | SIZE | manual 8213-8231 |
| Reverb T3 | 28 | LP, HP, SIZE / FRZ | LP open at full left, HP open at full right (as the manual says) | SIZE | manual 8232-8247 |
| Ringmodulator (manual: Ring Modulator) | 25 | AM-RM, RAW, PITCH | PITCH 100-8371 Hz (exponential, **estimated**); RAW sine -> filtered square | RAW and PITCH together | manual 8248-8269 |
| Digital LoFi | 24 | BIT, SMTH, SRTE / SPREAD | BIT 16 -> 1.2 bits; SRTE none -> 100 Hz; SMTH lag on the held samples; SPREAD offsets the right channel by half a sample period | SRTE and BIT together | manual 8270-8293 |
| Mulholland Drive | 26 | TONE, FEEDB, DRIVE / FB- | two tanh drive units (one biased) morphed by DRIVE; feedback through a band-pass at TONE (80 Hz-5 kHz) so it can self-oscillate (**estimated method**) | DRIVE | manual 8294-8323 |
| Transpose Stretch | 27 | STRCH, GRNSZ, KEY / GRN, ST.2 | KEY centre 0, +1 octave right, -5 octaves left; GRNSZ 333 ms .. 5 ms with GRN (else 60 ms, **estimated**); STRCH away from full left records 1 bar (2 with ST.2) and loops it, slower to the right, full right = one grain | KEY | manual 8324-8361 |
| BeatSlicer (manual: BeatSlicer Buffer) | 31 | BUZZ, STYLE, PAT / GO, 2 BAR | 5 styles x 4 patterns of 1/16 slices, first of each neutral (pattern contents **estimated**); FX On samples two bars first; GO slices while buffering; 2 BAR uses both bars; BUZZ beat-roll up to 8x | PAT | manual 8362-8389 |
| Formant Filter | 32 | SHARP, TALK / TYP | three band-passes morphing u, o, a, e, i (dark -> bright); TYP German / English formant tables (textbook values, **estimated**) | TALK | manual 8390-8408 |
| Peak Filter | 33 | PUMP, EDGE, FREQ / KILL | peak up to 4x (+12 dB); D/W also raises the frequency (one octave, **estimated**); brickwall limiter at 0 dB; KILL = notch | FREQ | manual 8409-8430 |
| Tape Delay | 34 | FILT, FBK, SPEED / FRZ, ACCL | SPEED steps as Delay T3 (**estimated**); tape glide 0.6 s, 0.08 s with ACCL; tanh saturation; FILT high-pass in the loop | "like ACCL": SPEED with ACCL on, medium feedback (**estimated reading**) | manual 8431-8460 |
| Ramp Delay | 35 | FILTER, DURATION, RATE / FRZ, FB+ | DURATION 1/4, 2/4, 4/4, 2, 4, 8, 16 bars (time to glide to a new rate); RATE 4/4 .. 1/32; FB+ 90 %, otherwise 50 % (**estimated**) | RATE with 2-bar duration | manual 8461-8500 |
| Auto Bouncer | 36 | TRANS, BEND, PATTERN / X2, ALT | captures 1 beat; patterns 0-4 and ALT 0-4 as step lengths in 1/16 (**estimated**); TRANS +/-12 semitones along the pattern; BEND speed along the pattern | BEND | manual 8501-8523 |
| Bouncer | 37 | TRANS, FILTER, SPEED / AUT, X2 | captures 1 beat; SPEED repeat 1, 1/2, 1/4, 1/8, 1/16 beat (**estimated**); TRANS +/-1 octave; FILTER low-pass open at right; AUT re-samples every 2 beats | SPEED | manual 8524-8544 |

Knob defaults (fx.rs `FxKind::info`) are **estimated**; the manual gives none.

### Mixer FX

| Item | Value | Source |
|---|---|---|
| Per channel | Mixer FX On button lit in the effect's colour, a label that opens the drop-down (Filter + slots 1-4), one amount knob (the channel filter knob) | manual 2166-2226 |
| Filter | always available, cannot be removed; orange; ccw low-pass, cw high-pass: the decompiled ZFilter (sub_140d9ff80) | manual 2189-2191, 2218-2226 |
| Slots 1-4 (Preferences > Mixer > Mixer FX) | choices Reverb, Dual Delay, Noise, Time Gater, Flanger, Shepard, Barber Pole, Dotted Delay, Modern Krush; default Reverb, Dual Delay, Noise, Time Gater | manual 2171-2195, 7070-7073; defaults also Audio.ChannelFX.1-4.Type = 0-3 in sub_1405a2b10 (inferred) |
| Original table | RVRB Reverb id 122, DLDL Dual Delay 119, NOISE Noise 109, TIMG Time Gater 121, FLNG Flanger 120, BRPL Barber Pole 124, DTDL Dotted Delay 125, CRSH Crush 126, FLTR Filter 127 (a flag is 0 for Noise and Filter, 1 for the others); Shepard is not in this table | sub_140599660 |
| Colours | Filter orange, Reverb red, Dual Delay green, Noise blue, Time Gater yellow (manual 2189-2195); Flanger violet, Shepard cyan, Barber Pole magenta, Dotted Delay lime, Modern Krush pink **estimated** | manual |
| On default | on (**estimated**) | - |
| Sound (all but Filter) | one knob, centre = no effect, more effect away from the centre; left adds a low-pass colour, right a high-pass colour. Reverb: reverb send; Dual Delay: 3/4 beat (left) / 1/2 beat (right) echoes; Noise: filtered white noise; Time Gater: 1/2 beat (left) / 1/4 beat (right) gating; Flanger: 4-bar (left) / 1-bar (right) sweep; Shepard: six octave-spaced band-passes gliding endlessly up (right) / down (left); Barber Pole: two crossfaded flanger taps sweeping one way; Dotted Delay: 3/4-beat ping-pong; Modern Krush: drive + 5-bit crush | **estimated method** (single-knob versions) |

## Library and analysis

| Item | Value | Source |
|---|---|---|
| BPM auto-detect | on | `Browser.BPM.Auto` default 2 in sub_140c04fe0 |
| Original BPM range mode | Automatic (AI-based) | `Browser.BPMRange.Mode` default 9 (sub_140c04fe0), meaning given by the person |
| BPM range here | presets: 85-170 (default), 70-140, 60-120, 88-176, 100-200 | the person asked for simple presets instead of AI; values **estimated** |
| Musical key | Open Key + name, coloured with the original's key colours | key colours: Colors.qml musicalKeyColors; detection method **estimated** |
| Cruise (auto-play the playlist) | on/off | `IDS_LOADING_CRUISE_LOOPS_PLAYLIST` in sub_140a203e0 |
| Played threshold | 10 s | `Transport.Played...` default 10.0 in sub_140c04fe0 (name cut off; meaning inferred) |
| Mix recorder | WAV, 16-bit stereo | "Mix Recorder" in sub_140c04fe0; format **estimated** |

## Preferences (reference pictures 3-25)

| Item | Value | Source |
|---|---|---|
| Categories | 23, in this order: Audio Setup, Output Routing, Input Routing, External Sync, Timecode Setup, Loading, Transport, Decks Layout, Track Decks, Remix Decks, Mixer, Maximizer (the original's "Ozone Maximizer"; another company's product name is not shown), Global Settings, Effects, Mix Recorder, Loop Recorder, Streaming, Broadcasting, Browser Details, Layout Manager, File Management, Analyze Options, Controller Manager | reference pictures |
| Bottom bar | Reset Settings to Default, Import, Export, Close | reference pictures |
| Audio Setup | Audio Device (real device name with the driver type, cut at the box edge), Sample Rate drop-down (the rates the device supports), Buffer Size and Latency (processing = output = buffer / rate, overall = both, as picture 3's 512 frames / 48 kHz = 10.7 + 10.7 = 21.4 ms), Phono/Line and Swap Channels (shown inactive, hardware), Win Built-In (fallback output when the chosen device is missing), Multi-Core Processing (on, as ticked in picture 3: each playing deck renders its block on its own core; tested to give exactly the same sound as one core) | picture 3; online manual Preferences > Audio Setup (6541-6591) |
| Working here | Audio Setup, Output Routing (headphones), Loading (only into stopped deck, Cruise loops playlist, reset deck controls), Transport (tempo range, bend sensitivity, Tempo/Beat sync, Min. Playtime), Decks Layout and Track Decks (deck sizes, Show Deck C & D, tempo faders, grid and marker display, deck header rows, Advanced Tabs, Track End Warning, PlayMarker, Default Zoom; see Decks and transport (manual)), Loading and Transport additions (see the same section), Mixer (EQ type, filter Z, Mixer FX slots 1-4, auto crossfade time, smooth/sharp, crossfader sides), Effects (routing, 2/4 units, restore on switch, panel mode, pre-selection), Mix Recorder (directory, prefix), File Management, Analyze Options (BPM range presets, Open Key / Musical) | pictures 3, 4, 8, 9, 10, 13, 16, 17, 24 |
| Not in this app | External Sync, Timecode Setup, Remix Decks, Streaming, Broadcasting (each page says so); Input Routing, Maximizer, Global Settings, Loop Recorder, Layout Manager and Controller Manager are working pages now (mixer package) | n/a |

## Look

| Item | Value | Source |
|---|---|---|
| Layout | header, FX 1 / master panel / FX 2, decks, crossfader bar, browser with tree, list and status line | reference pictures 1 and 2 |
| Layout menu | Essential (2 decks, no mixer), Extended (4 decks), Mixer (2 decks + full mixer, default), Parallel (stacked waveforms above the Mixer view), Preparation (one big deck), Browser (slim deck strips + browser) | reference pictures 26-32 |
| Window | 1280 x 990, the original window's 1.3 : 1 proportions | reference pictures 26-32 |
| Button / hot cue blue | (38,110,214) | reference pictures |
| Deck letter | orange for the focused deck (manual 1012-1014); the tempo master shows on its MASTER button | manual; reference pictures |
| Waveform shape | true signal: top = highest sample, bottom = lowest sample in each column (256-frame steps), full scale = 92 % of the half height; a faint centre line where the song is silent | reference pictures 28, 30, 31, 34; drawing method and 92 % **estimated** |
| Waveform colour | continuous "Spectrum" scale from each column's band energies (low < 200 Hz, mid, high > 2 kHz; weights 1 / 1 / 3.2): bass red-orange, mids yellow-orange, then green, cyan, blue, violet, pink for the brightest sounds; saturation 0.72 | colours sampled from reference pictures 28, 30, 34; band weights **estimated** |
| Waveform texture | translucent body (34 %), denser core around the average level (42 %), and a fixed grain of dots that does not flicker while scrolling | reference pictures (grainy look); amounts **estimated** |
| Waveform colour modes | the original has Ultraviolet, Infrared, X-Ray and Spectrum; only Spectrum (the one in the reference pictures) is rebuilt | online manual, Preferences > Decks Layout > Color Mode |
| How the original draws waveforms | triangles with one colour per corner, built on the main processor; the graphics card only passes the colour through | shader text at 0x1432280a6 (`gl_FragColor = c`); classes QWaveform (function table 0x14320d980) and QWaveformRenderer (0x14320e278); the colour formula itself is not yet found |
| Controller-screen waveform colours | low (24,48,80,180)/(24,56,96,190), mid (80,160,160,100)/(48,112,112,150), high (184,240,232,120)/(208,255,248,180) | Colors.qml `waveformColorsMap[0]`, used by the controller screens' QWaveformColors (0x14320d5b8), not by the desktop Spectrum mode, so not used here |
| Overview stripe | same colours, softened (15 % towards grey, 85 % opacity) | reference pictures |
| Beat grid on load | rough tempo from the onset envelope, then (autogrid.rs) the exact tempo (to 0.001 BPM) and the first beat from a 0.7 ms onset function that rises where a kick or hit starts (250-1500 Hz log rise + above 1.5 kHz rise), fitted through every beat; matches Traktor's markers within 5 ms on 91 % of the 207 comparable tracks of the user's collection (reference/parity/grid-sync-verify.md); white grid-marker triangle at that beat | the person ("Beat Sync is predicated on the grid marking the beats on load"); grid marker as in the reference pictures; demo grooves' grid within 3 ms of the kicks (tested) |
| Beat Sync (how it is done here) | the deck follows the tempo master's BPM exactly (an f64 rate correction on top of the tempo fader, so the fader's f32 and its range do not matter); on SYNC (both modes), and in Beat Sync whenever a synced deck starts playing or leaves a loop, it jumps onto the master's beat phase; at a song's start it moves forward one beat rather than before the start; in Beat Sync the beat phase is compared with the master's every block and the deck's rate is nudged to close the gap (error in seconds divided by 0.5 s, at most 3 %), so there are no jumps; an error of more than 0.06 beat (a jump the player made) is moved back onto the beat at once; the bend buttons do nothing on a synced deck in Beat Sync, as in the manual (3 hours at 123.47 against 128 BPM stay within 1 ms, tested in src/sync_tests.rs) | the person; Preferences > Transport > Sync Mode (picture 9); manual, Sync Modes |
| FX orange | (208,104,0) | Colors.qml colorOrange |
| Play marker | red (255,0,0) | Colors.qml colorRedPlaymarker |
| App name | Harvesta PRO v0.1 | the person |

## Browser and collection (manual)

Source: the original's user manual (text copy; line numbers given). Items marked **estimated** are not stated there.

| Item | Value | Source |
|---|---|---|
| Browser parts | Preview Player, search field, Browser Tree, cover artwork, status bar, track list, Favorites | manual 1598-1635 |
| Browser Tree | Track Collection (All Tracks, Artists, Releases, Labels, Genres, Demo Tracks), Playlists (folders, playlists, Smartlists), Explorer (Music Folders, drives, Archive), Audio Recordings, iTunes, History | manual 1612-1630, 3615-3700, 4268 |
| Search | live filter of the current list over all text tags while typing; Enter searches the whole Track Collection; "color:red" filters by colour tag | manual 1862-1872, 3735-3742 |
| Preview Player | drop a track on it: its stripe shows; the play button starts / stops; click the stripe to skip; never changes play count or played state; plays on Output Monitor (headphones) | manual 1876-1893 |
| Load into deck | drag a track onto a deck, or context menu "Load into Deck A-D" | manual 1897-1913 |
| Create Playlist / Create Folder | right-click Playlists (or a playlist folder) > name dialog > OK | manual 3624-3631, 3745-3753 |
| Tracks dropped on Playlists | a new playlist from them (name dialog) | manual 3632-3637 |
| Tracks dropped on a playlist | appended at the end; dropped into the open playlist: inserted at the orange line | manual 3639-3650 |
| Smartlists | 31 filters (Analysis Lock ... Title), match all / any, update by themselves; menu Edit, Duplicate, Save as Playlist, Export, Save as Webpage, Delete, Analyze (Async), Select All; cannot be ordered by hand | manual 3651-3706 |
| Sorting | a click on a column header sorts; a second click inverts; # = original order; the order resets on restart; Consolidate makes a sorting permanent | manual 3707-3720 |
| Reordering | drag selected tracks only while sorted by # (the orange line shows where they go) | manual 3721-3727 |
| Color Picker | context menu Color > Red, Orange, Yellow, Green, Blue, Violet, Magenta, None; the Color column sorts; the magnifier on hover filters by that colour | manual 3728-3744 |
| Export Playlist | title, destination, format (M3U / NML), copy tracks; copies named by File structure mode | manual 3754-3763, 4469-4479 |
| Import Playlist | context menu, or drop an .nml / .m3u file on Playlists or a playlist folder; its tracks join the collection | manual 3764-3779 |
| iTunes playlists | Import to Playlists (name dialog) | manual 3780-3786 |
| Preparation list | any playlist via "Select as Preparation List" (diamond icon); "Append to Preparation List"; "Add as Next to Preparation List" inserts after the last loaded track (at the top when that track is not in the list: **estimated**) | manual 3787-3803 |
| History | played tracks with Start Time, Duration and Deck columns; stored as a dated file when the app closes; cleared at start; earlier sessions under Explorer > Archive | manual 1630-1632, 3804-3818 |
| Status icons | deck letters (green while playing), check = played, ! = file missing, lock = beat grid locked, triangle in History / Archive, diamond = in the Preparation list | manual 3819-3833, 3796 |
| Status sort order | played, playing, unplayed, missing | manual 3834-3840 |
| Playlist maintenance | Rename, Delete (track from playlist), Restore AutoGain, Reset Played State, Delete Playlist, Remove Duplicates, Save as Webpage (choose columns), Search in Playlists (report), Clear Playlist | manual 3841-3900 |
| Restore AutoGain here | decks holding the tracks get the analysed auto-gain on their gain knob | **estimated** (how the original stores per-track gain is not stated) |
| Inline editing | only with Allow Inline Editing; double-click a tag; Enter confirms, Esc cancels | manual 4199-4208, 7404-7408 |
| Edit dialog | every tag; with several tracks, ticked fields are shared and are saved to all; Previous / Next edit them one by one; Apply, OK, Restore (undo), Cancel; drop-down of stored values; Import Cover / Delete Cover | manual 4209-4252 |
| Favorites | 12 slots in two rows (**estimated**); defaults Preparation, History, Track Collection, All Tracks, Demo Tracks; drag a tree item onto a slot to assign it | manual 4253-4270 |
| Consistency Check Report | tabs Overview (Total, Missing, Not Analyzed, Missing Stripe, To Analyze), Missing Tracks, Tracks To Analyze; buttons Relocate, Remove Missing, Analyze; optionally at startup (default off) | manual 4277-4321, 7517-7520 |
| Analyze dialog | All (Analyze Options settings; locked values kept) or Special: BPM + range, Set Beatgrid (needs BPM), Key, Gain, Replace Locked Values; Parallel Processing (2-4 workers here, **estimated**) | manual 4322-4366 |
| Relocate | choose a folder; missing tracks are found by file name below it | manual 4367-4377 |
| Delete from Collection | delete from collection / also remove this app's tags / also delete the files; here the files go to the Recycle Bin, and only after a second confirmation | manual 4378-4390 (Recycle Bin and confirmation: this app's safety choice) |
| Collection | saved when the app closes (and on Save Collection); a backup after changes (newest 20 kept, **estimated**); Import another Collection restores one; Export the Collection ("$" title); Clear Collection | manual 4391-4433 |
| Browser Details page | Allow Inline Editing (off), Font Size, List Row Height (16), Show Preview Player, Show Cover Art, Show Playlist Favorites, Show Track Info, Show Status Bar (all on), Key Highlighting: Do not color / Only matching (default) / Also adjacent / All keys | manual 7397-7440; row height 16 from the person |
| Key matching | same key, one step on the Open Key wheel, or the relative major / minor; "adjacent" adds a semitone up and down; reference = tempo master, or the focused deck | **estimated** (the manual names the modes only) |
| File Management page | Import Music-Folders at Startup, Determine track-time automatically, Analyze new imported tracks, Analyze new tracks when loading into deck, Show Consistency Check Report on Startup (off); File structure mode None / Flat / Artist / Label; Tag writing mode (default Do not write); Music Folders Add / Delete / Change | manual 7480-7560 |
| Analyze Options page | BPM range (presets here, see Library and analysis), Automatic Markers: No Markers / Only Grid Marker (default) / Grid Marker and Cue Point; key Displayed in Musical / Musical (all sharps) / Open Key; Written to File Tags adds Key Text | manual 7565-7602 |

## Mixer, master and preferences (manual)

Source: the original's user manual (text copy; line numbers given) and the settings defaults function
**sub_140c04fe0** (setting names given; float constant addresses where known). Code: src/mixer.rs (EQ types,
Ladder / Xone filters, limiters, balance, auto-gain), src/engine.rs (render, tempo master, Master Clock),
src/looprec.rs, src/recorder.rs, src/cruise.rs, src/keyboard.rs, src/layouts.rs, src/sys.rs, src/ui_master.rs
(header, Master Control panel, recorder panels), src/ui_main.rs (global section, channel strips, crossfader
row), src/ui_prefs2.rs and src/ui_controller.rs (preference pages), src/widgets.rs (mouse controls).
**Estimated** = not stated in the manual and not found in the code; "estimated method" = the manual describes
the behaviour and a standard DSP method was used.

### Master Control panel and Master Clock

| Item | Value | Source |
|---|---|---|
| SNAP / QUANT | buttons lit blue; drive the engine flags `snap` / `quant` used by the transport (saved) | manual 742-743, 762-765 |
| MASTER CLOCK display | tempo of the tempo master; double-click to type a tempo; "BPM" and the source (DECK A-D or CLOCK) under it | manual 744-745 |
| Hover controls | TAP (tempo of the taps; a gap over 2 s restarts, last 8 averaged, as the deck TAP; tapping in AUTO mode makes the clock master), Bend - / + (held: clock tempo -/+ the deck bend amount x Tempo Bend Sensitivity), Tempo - / + (1 BPM steps, **estimated**), TICK (metronome) | manual 767-783 |
| MAIN knob | 4 x^2 knob law, as the gain knob | manual 746; sub_14057ce20 |
| LIMITER / BOOST label | clickable, switches the limiter; reads BOOST with the Maximizer | manual 747-750, 7097-7099 |
| AUTO | default on (Transport.MasterQualified = 1): a deck that starts becomes tempo master when the current master is not playing; when the master stops or ends, a playing synced deck takes over; with none left, the Master Clock is tempo master; the clock follows the master deck's tempo | manual 756-757, 1686-1694; sub_140c04fe0 |
| MASTER | the Master Clock is tempo master (AUTO goes off); synced decks follow its tempo and beat phase (the clock's free-running beat); its tempo can be set and its Bend moves the synced decks | manual 753-755, 1677-1681 |
| Manual assignment | AUTO off: the master stays as chosen with a deck's MASTER button or the clock's MASTER button (an unloaded master deck hands over to the clock) | manual 1664-1675 |
| Clock tempo with a deck as master | typing / stepping the clock tempo moves the master deck's tempo fader to it | **estimated** |
| Only On-Air Decks can be Tempo Master | Preferences > Transport; the original is off (Transport.OnAirDecksMaster = 0), here on by default as in the person's Traktor setup (reference/baseline/laptop/traktor-setup.md); on-air = channel fader above 1 % and crossfader gain above 1 % | manual 1702-1704; sub_140c04fe0; thresholds **estimated** |
| Clock default / range | 120 BPM, 60-200 BPM | **estimated** |
| Metronome | 1.5 kHz 25 ms tick per clock beat, 2.25 kHz on every 4th beat; headphones when routed, else the main output | **estimated** sound and routing |
| LINK / EXT, MIDI clock | not rebuilt (Ableton Link and MIDI are outside this app) | manual 758-761, 785-801, 4647-4714 |
| LFO RESET | kept in the Master panel (effects package) | manual 7735-7739 |

### Limiter, headroom, auto-gain

| Item | Value | Source |
|---|---|---|
| Enable Autogain | on (Mixer.Intern.Autogain = 1): when a track is loaded the gain knob goes to its analysed gain (after Reset all mixer controls if that is on); Restore AutoGain in the browser does the same | manual 2084-2091, 7094-7095; sub_140c04fe0 |
| Limiter Enabled | on (Mixer.Intern.Limiter.Enable = 1) | manual 7097-7099; sub_140c04fe0 |
| Limiter/Boost Type | Classic / Transparent / Maximizer (the manual's Ozone) in that order; default index 1 = Transparent (Mixer.Intern.Limiter.Select = 1) | manual 7101-7108; sub_140c04fe0 |
| Classic | the original's limiter class NI::FXCORE::Limiter (function table 0x143fefca8, created in sub_140d95660). Defaults from its constructor sub_140dd43a0: threshold 1.0 (0 dBFS), release 0.2 s, look-ahead 0.0007 s. Set-up sub_140dd4660: release coefficient exp(-1 / (sr x 0.2)) (-1.0 @0x1431720c8), look-ahead N = sr x 0.0007 samples (30 at 44.1 kHz), window w[k] = (1 - cos(2 pi k / N)) / N (2 pi @0x1431a6b78). Per sample sub_140dd43f0: peak = max(\|L\|,\|R\|) + 1e-18 (@0x143ff2628) held over the window; envelope = max(threshold, held peak), falling back towards the threshold by the release coefficient; gain = threshold / (window-smoothed envelope), applied to the sample leaving the look-ahead delay. Rebuilt exactly in orig_dsp::OrigLimiter (tested: quiet audio passes unchanged, peaks never above 0 dBFS) | decompiled; manual 7103 |
| Transparent | look-ahead peak limiter: 64-sample look-ahead, the gain glides 1/8 of the way per sample, 80 ms release, ceiling -0.3 dB (0.966) | manual 7104; **estimated method** |
| Maximizer | Boost 0-12 dB (default 3 dB) into the look-ahead limiter; presets Smooth (250 ms release) and Punch (60 ms release, light tanh saturation); live gain-reduction meter on the Maximizer page | manual 2093-2121, 7105-7108, 7163-7169; OzoneMaximizer.Preset = 0; OzoneMaximizer.Threshold has no constant in sub_140c04fe0; values **estimated** |
| Instances | one each on the Master, Monitor (headphones) and Record bus | manual 2119-2121 |
| Main meter | a white mark before the red LEDs while the limiter is on | manual 747-748 |
| Headroom | None / -3 / -6 / -9 / -12 dB, default -3 dB (Mixer.Intern.Headroom.Value = -3.0, float constant at 0x143218890); lowers each channel (after EQ and Mixer FX) and the AUX input by that amount | manual 2075-2082, 7110-7113; sub_140c04fe0 |
| Apply Headroom to Channel Meters | off (Mixer.Intern.Headroom.ApplyOnChannelMeters = 0); on: the channel meters show the lowered level | manual 7115-7116; sub_140c04fe0 |
| External Mixing Mode | not rebuilt (the page says so) | manual 7119-7161 |

### Channel strip

| Item | Value | Source |
|---|---|---|
| Controls | GAIN with GAIN View, meter, HI / MID / LOW with Kill buttons, Mixer FX On / menu / amount, channel fader, CUE, Key Lock (Preserve Pitch), Key knob, FX assign, PAN (only with the Advanced deck size), crossfader assign L / R | manual 1558-1580 |
| Mixer per layout and mode (MixerShown, app.rs) | Extended: compact mixer (GAIN, FLTR, FX assign, KEY, cue; no EQ, faders, meters or crossfader; Gui.Layouts2 keys 10-15 are 0). Mixer / Parallel: full mixer. External mixing: no channel faders, meters, cue, crossfader row or PAN; GAIN knob and EQ only with Enable EQ + GAIN (else just the auto-gain value), FLTR only with Enable Mixer FX; FX assign and KEY stay | manual 1530-1531, 7119-7138; per-layout flags review 2.F1 |
| GAIN View | on by default; off hides the knob and puts the gain back to the auto-gain | manual 1560-1561; default **estimated** |
| Key Lock (Preserve Pitch) | locks the key heard now (after a tempo change): key offset = 12 log2(speed); the Key knob fine-tunes it (-12..+12 semitones, centre = original key, **estimated** range); turning the Key knob locks the key first; the stripe's Key Lock off and on again resets it and centres the knob; whole semitones show on the stripe's Key Lock button | manual 1573-1574, 2390-2440 |
| PAN | balance: left gain min(1, 2(1-p)), right min(1, 2p) | manual 1579-1580; law **estimated** |
| Slim 4-deck strip | GAIN, EQ (kill bars at the knobs' left), Mixer FX, PAN when it fits, fader, FX assign, KEY + CUE; the Key knob is only in the 2-deck mixer (no room) | layout choice |
| Mixer Layout | EQ + Fader; Filter + Key + Gain + Cue + Balance; Crossfader: show / hide (all shown) | manual 7082-7088; defaults **estimated** |
| Crossfader assign | L / R per channel in the 2-deck mixer, and the channel letters left / right of the crossfader (lit = assigned; a lit one clicked = thru) | manual 1593-1594 |
| AUX knob | in the crossfader row: the Input Aux level (default 0 = off) | manual 1526-1527, 5407-5412 |

### EQ and filter types

| Type | Here | Source |
|---|---|---|
| Classic | decompiled (see Mixer above) | sub_140dbcbb0, sub_140dbce10 |
| P600 | 3 bands, Linkwitz-Riley 24 dB/oct splits at 200 Hz / 3.2 kHz, +12 / -26 dB | manual 7046; **estimated method** |
| NUO | 3 bands, splits 320 Hz / 4 kHz, +10 dB to full kill | manual 7048; **estimated method** |
| Xone | 4 bands (LOW, MID LO, MID, HI) with four kills, splits 200 Hz / 1.2 kHz / 6 kHz, +6 dB to full kill | manual 7050-7052; "EQ > MidLow Adjust / Kill" (5774-6467); **estimated method** |
| Z ISO | 3 bands, 24 dB/oct splits at 250 Hz / 2.5 kHz, 4 x^2 knob (+12 dB, full kill) | manual 7054-7056; split points **estimated** |
| P800 | 3 bands, splits 220 Hz / 2.8 kHz, +6 / -26 dB | manual 7058-7059; **estimated method** |
| Band EQ method | LR4 crossovers (two Butterworth stages each); lower bands are phase-matched through the higher crossovers' all-passes, so the bands add up flat at the centre and a band at zero (or killed) is fully out | **estimated method** (tested: flat within 2 %, kills) |
| Knob law of the band EQs | above the centre dB = max (2x - 1); below it dB = min (1 - 2x), or (2x)^2 for the full-kill types | **estimated** |
| Filter types | Ladder / Xone / Z; Z (the decompiled ZFilter) is the default; all three use Z's knob law and cutoffs | manual 7062-7068 |
| Ladder | zero-delay 4-pole ladder, feedback 2.9 through tanh, low-pass make-up 1 + k/2 | manual 7063-7064 ("steep, a lot of resonance"); **estimated method** |
| Xone filter | 12 dB/oct state variable filter, Q 0.85 | manual 7065-7066 ("more mellow slope, less resonance"); **estimated method** |

### Header

| Item | Value | Source |
|---|---|---|
| Logo | opens the about screen (version, credits) | manual 640-641, 688-689 |
| Audio indicator | blue = external audio interface, orange = built-in sound card, red = none; built-in is told from the device name (Realtek, High Definition Audio, Speakers (, ...) | manual 650-652; word list **estimated** |
| LOAD | audio processing time per buffer / the buffer's time (peak, falling 3 % per buffer); orange above 60 %, red above 80 % | manual 655-658; colours **estimated** |
| System clock | local time HH:MM (GetLocalTime) | manual 662 |
| Battery | GetSystemPowerStatus (kernel32, no new crate): blue with a power supply, red under 20 % on battery, grey otherwise; polled every 10 s | manual 664-665; 20 % **estimated** |
| Recording indicator | red dot and time while the AUDIO RECORDER records; a click shows the AUDIO RECORDER | manual 667-668 |
| Layout selector | the Personal Layouts in the Layout Manager's order | manual 670-671, 5027-5038 |
| Maximize Browser | the decks shrink to the Browser layout's strips; mixer, crossfader row and global section are hidden | manual 673-674 |
| Tooltip button | lit blue = on; off: no hover texts anywhere | manual 683, 1809-1819; Informer.On = 1 (sub_140c04fe0, read as the tooltip default) |
| Fullscreen | window fullscreen on / off; Global Settings > Switch to Fullscreen on Startup (Misc.Fullscreen.OnStartup = 0) | manual 685-686, 7197-7198 |
| MIDI / connection indicators | not rebuilt (no MIDI controllers) | manual 643-648 |

### Global section and Global Settings

| Item | Value | Source |
|---|---|---|
| Panels | left: FX Unit 1 or LOOP RECORDER; right: FX Unit 2 or AUDIO RECORDER; small buttons at the far left / right switch them; the Master Control panel is always shown | manual 693-698, 7182-7187 |
| Show Global Section | on | manual 7181 |
| Show Tooltips | on (Informer.On = 1) | manual 7200-7201 |
| Deck Focus | Software (default) / None (no orange focus letter); Hardware shown disabled | manual 7203-7206; View.DeckFocusMode (no value in sub_140c04fe0) |
| Show value when over control | on (UltraControl.ShowValue = 1): knobs show their value over them while hovered or turned (instead of a tooltip) | manual 7208-7209; sub_140c04fe0 |
| Enable Deck Header Warnings | on: "deck is playing" (load refused) and load failures also show in the deck header for 4 s (**estimated**) | manual 7211-7213 |
| Reset Hidden Dialogs | clears the hidden-dialog list (this app has no "don't show again" dialogs yet) | manual 7215-7216 |
| Fullscreen Resolution, Usage Data | Desktop only; no usage data | manual 7191-7194, 7218-7233 |

### AUDIO RECORDER and LOOP RECORDER

| Item | Value | Source |
|---|---|---|
| AUDIO RECORDER | Record button, GAIN knob (recording level, 4 x^2, centre 0 dB), L / R recording meter, display with the file size (MB) and time, CUT; Broadcast shown disabled | manual 917-929 |
| Record bus | the main mix before the MAIN knob at the recorder's GAIN, through its own limiter | **estimated** (manual 4734-4743 only says the GAIN sets the recording level) |
| CUT | the file so far is finished and recording goes on seamlessly in a new file (no sample lost, tested) | manual 922-923, 4752-4753 |
| Split File at Size | Preferences > Mix Recorder, 1-2048 MB, default 2048 (Recording.Splitsize = 2048); a new file starts when the size is reached | manual 4729, 4749-4750, 7307-7309; sub_140c04fe0 |
| File names | "Prefix yyyy-mm-dd hh-mm-ss.wav" in local time, " (2)" etc. when taken | **estimated** |
| LOOP RECORDER | DRY/WET, progress bar (red recording, orange overdub, blue playing), SIZE 4 / 8 / 16 / 32 beats of the Master Clock (default 4, **estimated**), DEL, UNDO / REDO, Play, Record, SOURCE Main / Cue / Ext / Aux | manual 931-953 |
| Recording | Record on an empty recorder records SIZE beats at the clock tempo, then plays the loop; Record on a loop = overdub on / off; Undo restores the loop before the last overdub, Redo brings it back | manual 942-948; flow **estimated** |
| DRY/WET law | dry = min(1, 2(1-x)), wet = min(1, 2x): both at full level in the centre | **estimated** |
| LoopDecay | Preferences > Loop Recorder, 0-100 %: the part of the loop kept on each overdub pass, default 100 % (LoopRecorder.OverdubDecay has no constant) | manual 7322-7325; default **estimated** |
| SOURCE | Main = the main mix before the loop is added (no feedback); Cue = the headphone cue sum; Aux = Input Aux (enabled only when connected); Ext disabled (External Mixing Mode) | manual 949, 952-953, 5414-5419 |
| Buffers | made by the user interface when recording starts, never in the audio thread | design |
| Rec. Latency | shown disabled (External Mixing Mode only) | manual 7320 |

### Cruise

| Item | Value | Source |
|---|---|---|
| Switching on | needs a playing track (otherwise a message); the playing deck's channel fader goes fully up, the opposite deck's (pair A-B / C-D) to minimum, the crossfader to the centre, where it stays | manual 4853-4866, 4874 |
| Next track | the next track of the list is loaded into the opposite deck | manual 4867 |
| Transition | the next track starts 8 s before the end of the playing one (**estimated** "a few seconds") and the channel faders cross over in that time; the old deck then stops | manual 4868-4870 |
| Fade markers | a Fade Out marker ahead starts the transition there (4 s, **estimated**); the next track starts at its first Fade In marker; the engine's own fade-marker hand-over is paused while Cruise runs | manual 4878-4881, 2634-2664 |
| Manual trigger | pulling the playing deck's channel fader below 70 % starts the transition at once (4 s); threshold **estimated** | manual 4882-4883 |
| End of list | Cruise loops playlist (Loading page) starts again at the top; otherwise Cruise switches off when the last track ends | manual 6744 |

### Mouse controls

| Item | Value | Source |
|---|---|---|
| + / - buttons | shown under the left / right of a knob (at the top / bottom of the tempo fader) while hovered; one step per click; + on the tempo fader = faster | manual 4940-4948 |
| Sensitivity | right-click + or -: Min / Fine / Default / Coarse / Switch, per control; steps 0.2 %, 1 %, 2.5 %, 10 % of the travel; Switch jumps between minimum, default and maximum | manual 4950-4961; step sizes **estimated** |
| Mouse wheel | one step per wheel notch at the control's sensitivity | manual 4959 |
| Jump to value | right-click and hold a knob (or the tempo fader): a grey pointer follows the mouse; a left click while holding sets the value there | manual 4963-4976 |
| Right-click kill | removed (it clashed with the jump gesture); the Kill buttons replace it | manual 1565-1566, 4963-4976 |

### Keyboard control (Controller Manager)

| Item | Value | Source |
|---|---|---|
| Devices | Generic Keyboard mappings (several, all active together); Add... Generic Keyboard / Import...; Edit... Edit Comment, Duplicate, Export..., Delete, Restore Default Mapping; Generic MIDI shown disabled | manual 5452-5495 |
| Device Target | Focus (default) or Deck A-D, for assignments set to Device Target | manual 5497-5498, 5599-5603 |
| Modifier State | M1-M8 values shown | manual 5501-5504 |
| Assignment Table | Control, I/O, Assignment, Mode, Mapped to, Cond1, Cond2, Comment; a header click sorts, a second click inverts; the selected row yellow, rows with the same key darker yellow | manual 5506-5550 |
| Add In... / Delete | controls by category (Track Deck, Mixer, Global, Layout, Master Clock, Audio Recorder, Loop Recorder, Browser, Modifier), named after the manual's lists; Add Out... disabled (a keyboard has no LEDs) | manual 5519-5521, 5744-5772, 5774-6467 |
| Learn | the next key (with Shift / Ctrl / Alt) goes to the selected row; Learn stays on until clicked again; Reset deletes the key | manual 5559-5572 |
| Modes | Toggle (flips on press), Hold (on while held; the default for new rows), Direct (sets the value on press); momentary controls press / release; trigger controls act on press | manual 5609-5630 |
| Modifiers | Modifier #1-#8 set M1-M8 (Hold: the value while held, Toggle, Direct value 0-7); each row may need up to two conditions Mx = v | manual 5583-5591 |
| Typing | keys are not sent to the mappings while a text field has the keyboard, nor while Learn waits for a key | requirement |
| Release | a key pressed with Shift is released on its release even when Shift went up first | **estimated** behaviour |
| Default mapping | deck A: Q Play, A Cue, Z CUP, W Sync, S Load, E Loop Active, D Loop Set, R Loop /2, F Loop x2, X / C beat jump back / forward (loop size), T / G tempo bend, 1-4 hotcues 1-4; deck B: P, ;, /, O, L, I, K, U, J, M, comma, Y, H, 7-0; decks C / D: the same keys with Shift; arrows left / right step the crossfader, Shift+arrows auto-fade, Shift+Down centres it, Up / Down select in the track list | **estimated** (the original's default keyboard mapping file was not read) |
| File | text file ("# Harvesta PRO keyboard mapping"), one row per assignment; the mappings are kept in keyboard.txt next to the settings | own format |

### Layout Manager

| Item | Value | Source |
|---|---|---|
| Personal Layouts | a list of named layouts, each a standard screen layout with its own deck sizes, Show Deck C & D, Show Global Section and Mixer Layout; "Active" marks the active one; a click activates it | manual 7445-7452 |
| Buttons | Change Name + Rename, Add... (a standard layout), Remove (one always stays), Duplicate, Move Up / Down | manual 4985-5038, 7447-7457 |
| Saving | preference changes are saved into the active layout; the list order is the header menu's order | manual 5003-5013, 5027-5038 |
| Defaults | the six standard layouts, Mixer active | **estimated** |

### Output and Input Routing

| Item | Value | Source |
|---|---|---|
| Output Monitor Mono / Output Master Mono | off (Routing.Out.Internal.Monitor.Mono = 0, Routing.Out.Internal.Master.Mono = 0) | manual 6614, 6617; sub_140c04fe0 |
| Output Master / Monitor / Record (Internal) | each a L/R pair of output channels or "-" (Routing.Out.Internal.*); defaults master 1/2, monitor 3/4 when the card has 4+ outputs, record off. Record never overwrites the master or headphone channels | manual 6602-6621; sub_140c04fe0 |
| Input Aux | a sound input (cpal input stream at the output's rate, 32-bit float); the AUX knob mixes it into the main output; level meter on the page; not connected by default (Routing.Input.Channel.Auxiliary.* = -1) | manual 1526-1527, 5386-5419, 6651-6653; sub_140c04fe0 |
| Input Deck A-D / FX Send | shown disabled (Live Input and send effects are not part of this app) | manual 6647-6650 |
| Audio Setup | Driver (ASIO in builds with the `asio` feature, else WASAPI), Audio Device with its output count, Sample Rate, Latency (buffer frames when the driver offers a range; an ASIO driver with a fixed buffer, like the Xone:DB2 at 512, is set in its own control panel). Settings: mx_driver_name, main_device, mx_sample_rate, mx_latency (Traktor: driver name, device, sample rate, latency) | manual 6541-6591 |

### External Mixing Mode (outputs.rs, engine.rs render_block)

What the manual says, in short: with External selected on the Output Routing page the deck signals skip the internal mixer and go straight to the sound card's outputs, one pair per deck (decks may share a pair; the manual 6630-6633). The Mixer page's External section can bring back the MAIN knob, EQ + GAIN and Mixer FX, and sets autogain, the limiter type, Enabled and headroom (7119-7161). One limiter instance runs on each deck in External mode (2120). The Beat Tick is heard on the deck's own channel in External mode (1437-1442). Preview and the FX send return get their own pairs (6634-6636). Plugging in a multichannel interface switches Traktor to External mixing (318-330).

What Harvesta sends on each deck pair, in order:

| Stage | External mode | Source |
|---|---|---|
| Track reading, key lock, loops | as always | |
| Gain | the track's analysed gain when Enable Autogain is on (the GAIN knob is not used); the GAIN knob only with Enable EQ + GAIN | manual 2084-2091, 7137-7138 |
| Channel EQ | bypassed; on with Enable EQ + GAIN | manual 7130-7133 |
| Insert FX units | kept | manual 7247 |
| Filter / Mixer FX | bypassed; on with Enable Mixer FX | manual 7134-7136 |
| Headroom | the External headroom (user: none) | manual 7155-7158 |
| Balance, channel fader, crossfader | bypassed (the outside mixer does them) | manual 7119-7125 |
| MAIN knob | bypassed; on with Enable Master Volume Control | manual 7126-7129 |
| Post Fader FX units | kept (after where the fader would be) | manual 7255-7257 |
| Beat Tick | added to the deck's own signal | manual 1437-1442 |
| Limiter | one per deck, the External type and Enabled (user: Transparent, on) | manual 2120, 7140-7153 |

Not on the deck pairs: the master limiter, AUX input, loop recorder playback and the headphone cue mix. Output Preview carries the preview player (at the headphone volume) with the Master Clock tick; a headphone device gets the same. Output Send stays silent until send effects have an Input FX Send. The mix recorder records the decks' sum (not the outside mixer's mix).

Defaults (the user's Traktor 3.11.1 setup): autogain on, limiter on, Transparent (Traktor's type 1), headroom none, EQ + GAIN / Mixer FX / Master Volume off. Routing for the Xone:DB2, or any card with 8+ outputs: A 1/2, C 3/4, B 5/6, D 7/8; 4-7 outputs: A and C on 1/2, B and D on 3/4; fewer: every deck on 1/2 (summed). Routing is remembered per device (out_dev lines in the settings file).

Device pick-up: a watcher thread lists the system (WASAPI) outputs every 2 s. ASIO is listed once at start and again only when the system list changes, which happens whenever a USB card is plugged in or out. It is never listed while an ASIO stream is open, since ASIO loads one driver per process. ASIO isn't polled because loading the drivers can disturb another program, such as Traktor, using the same card. When a device with 4+ outputs appears (or is there at start) while mixing internally and has no remembered answer, a small window offers to switch to External with its routing; the answer is remembered per device.
