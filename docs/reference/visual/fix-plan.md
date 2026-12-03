# Fix plan: align Harvesta with Traktor Pro 4.4.1

This plan comes from [`review.md`](review.md). Ids such as `1.V2` point at its tables.

- **Size:** each batch is about one agent-day.
- **Order:** gig-critical (G) batches come first.
- **Writers:** the project rule is never two writers in `app/`. Batches that share a file must run one after another; the "Touches" lines make the conflicts visible.
- **B1 goes first:** most of the deck and browser work depends on its new size constants.

Measured values (px at 96 dpi, Traktor's fixed pixel geometry) are in review.md §1.2, §2.2, §3 and §4.

---

## B1 (G): deck geometry and header legibility

**Ids:** 1.V1, 1.V2, 1.V3, 1.V4, 1.V5, 1.V12, 1.V17

**Touches:** `app/src/ui_deck.rs`, `app/src/widgets.rs` (font sizes, `flat`/`button`, `vfader`), `app/src/wave.rs` (heights only)

1. Re-base the size constants on Traktor's pixel sizes:
   - header 76 (`HDR3`)
   - Essential header row about 30 (`HDR1`)
   - SYNC row 19 (`ROW`)
   - waveform want 95
   - stripe 33 (`STRIPE_H`)
   - 12 px gap
   - transport button 31 (`BTN_H`)
   - hotcue bar 17 and cue row 26, so the advanced block (`ADV_H`) is about 47 below the transport
   - The deck heights should come out at 324 (Advanced) and 274 (Full).
2. Header as a 3x3 field grid:
   - left: cover 55x55 at (+17, +13), then title / artist / album;
   - right: two columns, remaining time and BPM (cap 14 px), total time and tempo % (cap 11 px), then a label line spanning both;
   - all text #afafaf;
   - deck letter 47x51, focused #fa7242, other decks #afafaf.
   - Update the default `HeaderField` set to match.
3. SYNC/MASTER as 60x19 boxes in #262626:
   - SYNC on colours the label #448bf6 instead of filling the box;
   - hover #373737.
   - Phase meter across the full width with 3 ticks; bend buttons 58x19.
4. Hotcue bar: 8 cells across the full content width, 2 px gaps.
   - Colours: set #448bf6, loop #bdf164, empty #323232; number top-left.
   - Move STORE and MAP into the cue row.
5. Tempo fader column 46 px:
   - track with ticks every 7 px;
   - handle 34x15 (#474747 edge, #282828 fill, #727272 centre line);
   - drop the on-deck range ("8") and reset ("0") buttons; reach them from the context menu or prefs.
6. **Done when:** a capture at 3840x2120 overlays Traktor's deck A within ±2 px on every row boundary listed in §1.2.

## B2 (G): header bar with MIDI and controller indicators

**Ids:** 3.F1, 3.V2, 3.V3

**Touches:** `app/src/ui_master.rs::top_bar`, `app/src/ui_controller.rs` (activity and connection state), `app/src/widgets.rs` (`draw_icon`: add midi, controller, speaker, gear, cruise, tooltip, fullscreen, list)

1. MIDI activity icon (5-pin DIN) that flashes on incoming MIDI.
2. Controller icon that lights while the two X1 MK1s are connected and turns red or crossed when one drops.
3. Header 33 px on #181818:
   - status cluster centred: MIDI, controller, audio, CPU, dotted main meter with the orange limit marker, clock, battery, record dot;
   - right side as icons: layout combo, maximise browser, settings, cruise, tooltips, fullscreen.
4. Clock in the OS locale format (12 h on this PC).

## B3 (G): mixer behaviour in External mode and per layout

**Ids:** 2.F2, 2.F1, 2.F3, 2.V6

**Touches:** `app/src/ui_main.rs` (`strip`, `full_mixer`, `xfader_row`), `app/src/app.rs` (layout mixer flags), `app/src/engine.rs` / `app/src/mixer.rs` (key lock default)

1. **External mixing mode:** hide, or draw disabled, the channel faders, crossfader, headphone CUE/VOL/MIX and meters. Keep GAIN, Mixer FX, FX assign and KEY.
2. **Per-layout mixer visibility**, mirroring Traktor's `Gui.Layouts2` keys 10-15:
   - Extended: compact mixer with GAIN, FLTR, FX 1/2, KEY, cue; no EQ, faders or crossfader;
   - Mixer: full mixer.
3. PAN shown only while the pair's advanced panel is open.
4. Key lock off by default on load, unless the user's preference says otherwise.

## B4 (G): browser list legibility

**Ids:** 4.V1, 4.V2, 4.V3, 4.V4

**Touches:** `app/src/collection.rs` (`row_height` default 16 → 40), `app/src/ui_browser.rs` (column specs, header painter, row painter)

1. Row height 40 by default, text scaled to it; selected row #253b5b with bold white text.
2. COVER ART column about 75 px wide, showing the artwork cropped to the row.
3. Default columns and order:
   - status, #, lock, deck letter, COVER ART, TITLE, ARTIST, BPM, KEY, RATING, COMMENT, LABEL, GENRE;
   - headers UPPERCASE, cap 8 px, #8a8a8a, header row 20 px #262626.
4. Deck letter in grey; don't dim played tracks by default.

## B5 (F): deck behaviour fixes

**Ids:** 1.F1, 1.F2, 1.F5, 1.F6, 1.F8, 1.F10, 2.F4, 1.F3

**Touches:** `app/src/ui_deck.rs` (`default_sizes`, `LOOP_WIN`, `deck_header` menu), `app/src/transport.rs` / `app/src/engine.rs` (`loop_size_click`, focus on load, master clock default), `app/src/grid.rs` (`CUE_TYPES`)

**Run after B1** (same file).

1. `default_sizes`: Essential=Essential, Extended=Advanced, Mixer=Full, Parallel=Parallel Full, Preparation=Full, Browser=Micro.
2. Loop size click: re-clicking the selected size keeps the loop on; only the loop button switches it off.
3. Show all 11 loop sizes (1/32...32) when the deck is wide enough; keep the 5-size window for narrow decks.
4. Add "---" (none) to the cue type menu.
5. Deck letter menu:
   - items: Track Deck, Remix Deck, Stem Deck, Live Input | Internal Playback, Scratch Control | Flux Mode;
   - unimplemented flavours greyed;
   - deck size stays on header double-click and in prefs;
   - Unload moves to the context menu.
6. Focus moves to a deck when a track is loaded into it.
7. Master clock tempo with no master: match Traktor (last master tempo, 135 here, not 120). A manual MASTER on a stopped deck in AUTO is ignored.

## B6 (V): waveform, stripe, key lock and loop colours

**Ids:** 1.V6, 1.V7, 1.V8, 1.V9, 1.F4, 1.V10, 1.V11, 1.V18

**Touches:** `app/src/wave.rs`, `app/src/ui_deck.rs` (`key_control`, `transport_row`), `app/src/widgets.rs` (`LOOP_GREEN`, `spectrum_color`)

**Run after B5.**

1. Waveform:
   - background #181818, no centre line;
   - playhead 1 px #e3423f with no triangles;
   - floating cue as a white line with ▲▲ at the bottom;
   - hotcue flags as numbered #448bf6 pentagons on the waveform and the stripe.
2. Stripe row:
   - ❙◀ jump-to-start box at the left;
   - key-lock block ‹ ♪ › at the right;
   - key lock on shows the key text in #f98c28 on #3b2109;
   - drop the permanent pink key box.
3. Transport:
   - play 60x31 boxed;
   - CUE CUP FLX REV as borderless text (FLUX renamed **FLX**);
   - loop button as an icon;
   - active loop colour #bdf164 everywhere (cells, button, loop cue, stripe region).
4. Empty deck: placeholder cover and no "Empty deck" text.
5. Waveform colour: compare `spectrum_color` against Traktor's mode 3 on the same track (pass 2 gives the mode name).

## B7 (V): advanced panel pages

**Ids:** 1.V13, 1.V14, 1.V15, 1.V16, 1.F7

**Touches:** `app/src/ui_deck.rs` (`advanced_panel`, `adv_cue`, `adv_move`, `adv_grid`, the advanced button in `transport_row`)

**Run after B6.**

1. **CUE row**, from the left: prev/next cue, cue-list ∨, number and position, name. From the right: type ∨, ‹ store ›, delete, MAP.
2. **MOVE:** a single row:
   - BeatJump ∨ menu, ‹;
   - xFNE, FINE, 1/32…32, LOOP, ›;
   - stacked LOOP/FINE labels and ← → arrows.
   - Selected size #448bf6. Add **xFNE**.
3. **GRID:** icon layout as Traktor:
   - left 2x3 icons;
   - wide BPM display in the middle;
   - marker select/set, reset grid, delete, /2, x2, reset BPM, TAP;
   - everything greyed while locked.
4. Page tabs: plain stacked labels; selected #5a5a5a.
5. Advanced button: a plain chevron, not blue.

## B8 (V): mixer and master panel look

**Ids:** 2.V1, 2.V2, 2.V3, 2.V4, 2.V5, 2.V7

**Touches:** `app/src/widgets.rs` (`knob`, `vfader`, `meter`), `app/src/ui_main.rs` (`strip`, `full_mixer`, `xfader_row`, `eq_knob`, `key_controls`), `app/src/ui_master.rs::master_panel`

**Run after B3.**

1. Knobs about 35 px with a #474747 ring and a value arc.
2. Round LEDs for kill, auto-gain, Mixer FX on and key lock.
3. Fader:
   - handle 32x14;
   - blue track fill;
   - ticks;
   - dotted level meter between the columns.
4. KEY knob plus LED instead of a KEY button; headphone icon for CUE.
5. Crossfader assign as 2x2 A B / C D grids in the crossfader row.
6. Master panel labels SNAP / QUANT / LINK / AUTO / MASTER / MAIN / **BOOST**. Show LINK greyed until it is implemented.

## B9 (V): global section, layouts combo and menu bar

**Ids:** 3.V1, 3.V4, 3.V5, 3.V6, 3.V7

**Touches:** `app/src/ui_main.rs` (`fx_row`, `fx_panel`), `app/src/ui_master.rs` (`audio_recorder_panel`, `loop_recorder_panel`), `app/src/app.rs` (`Layout` order, menu), `app/src/ui_dialogs.rs`

**Run after B8.**

1. Global section 81 px.
2. Panel selector icon buttons on the outer edges; panels flush to those edges.
3. FX unit header with its number in the mode colour (green pattern, orange group) and a ⋯/⋮ menu glyph.
4. Group mode laid out with 3 stacked selectors and OFF buttons.
5. Layout combo order Essential, Extended, Browser, Mixer, Parallel, Preparation; flat style.
6. File / View / Help menu bar.
7. Compare the loop and audio recorder panels against [the capture](traktor-4.4.1/03-global/global-section-recorders.png).

## B10 (V): browser chrome

**Ids:** 4.V5, 4.V6, 4.V7, 4.V8, 4.V9

**Touches:** `app/src/ui_browser.rs`

**Run after B4.**

1. Favourites in a 2x6 grid with icons and "not assigned" placeholders.
2. Search field (magnifier ∨, ×) at the top of the tree; move the preview player out of the tree header.
3. Drop the LOAD/PREVIEW/… button bar; its functions belong in the context menus.
4. Tree rows 26 px with icons.
5. Status bar on one line.

## B11: review pass 2 (not implementation)

Finish the unreviewed items listed at the end of review.md:

- Traktor playback behaviour, after routing audio to a silent device;
- mixer controls;
- recorders;
- context menus and the preview player;
- the Browser, Parallel and Preparation layouts, fullscreen, 2-deck and 4-deck;
- every Preferences page;
- hover and pressed states.

Make sure Mouse Without Borders is paused, or the PC is otherwise left idle: in this session key presses were cancelled and MWB took the foreground.

---

### Order and conflicts

| step | batches | why |
|---|---|---|
| 1 | **B1** and **B4** in parallel, then **B2** and **B3** | B1 is `ui_deck.rs` + `widgets.rs`; B4 is `collection.rs` + `ui_browser.rs`. B2 (`ui_master.rs`, `ui_controller.rs`, `widgets.rs` icons) and B3 (`ui_main.rs`, `app.rs`, `engine.rs`) each run after B1 has released `widgets.rs`. B2 and B3 can run in parallel if B3 leaves `widgets.rs` alone. |
| 2 | B5 → B6 → B7 | Strict sequence: `ui_deck.rs` |
| 3 | B8 → B9 | Strict sequence: `ui_main.rs` / `ui_master.rs` / `widgets.rs` |
| 4 | B10 | Run after B4 |

---

# Pass 2 additions

These come from the "Pass 2" part of [`review.md`](review.md).

## Items added to existing batches

| batch | gains | note |
|---|---|---|
| **B1** | 1.V19 | Two lit states for SYNC: text #448bf6 when stopped or tempo-only, a filled #448bf6 box when phase-locked. MASTER lit #448bf6, not orange. This replaces step 3's "SYNC on colours the label", which only holds for a stopped deck. |
| **B3** | 2.F6 | Store the Mixer Layout flags (EQ + Fader / Filter + Key + Gain + Cue + Balance / Crossfader) per layout. This is the mechanism for 2.F1. |
| **B5** | 1.F10 (refined), 5.F3 | Move focus on a drag-and-drop load only, not on a context-menu load. Preparation = one **Full** deck. |
| **B6** | 1.V20, 1.V21, 1.V22 | Play keeps ▶ and lights #bdf164, and only while actually playing (not during a CUE or hotcue hold). FLX, CUE-held, CUP and REV light #448bf6; FLX pulses #3460a3 while flux is engaged. The key-lock key is drawn in its key colour, with a "+n" offset line. |
| **B7** | 1.F14 | MOVE mode menu: BeatJump / Loop / Loop In / Loop Out. |
| **B8** | 2.V8, 2.V9, 2.F5 | On hover, the knob label turns into the value with −/+ marks. FX assign lights in the unit's mode colour. Limiter type "Ozone" with BOOST. |
| **B9** | 3.V8 | Single-mode FX panel: D/W with OFF/ON under it, about 350 px wide. |
| **B2, B4, B10** | none | |

## B12 (G): audio device robustness

**Ids:** P2.G2, P2.G3

**Touches:** `app/src/audio.rs` (the `Supervisor` open, reopen and backoff code), `app/src/app.rs` (`start_audio`, status line)

1. A failed **first** open must be retried with the same backoff as a lost device. Today `retry_at` is only set when `lost` is set (`Supervisor::open`, :667-683).
   - Test it with another app holding the device exclusively at launch: Traktor in WASAPI Exclusive mode.
2. Reopen on a thread whose COM apartment matches what cpal expects.
   - Tries 1-3 failed with RPC_E_CHANGED_MODE ("Cannot change thread mode after it is set").
   - Cap the wait between retries at about 2 s while the device is still listed.
3. **Done when:**
   - Harvesta started while Traktor holds the device gets audio within 3 s of Traktor quitting.
   - A taken-and-released device comes back within 3 s, with no RPC_E_CHANGED_MODE in the health log.

## B13 (G): self-contained Windows build

**Ids:** P2.G1

**Touches:** `app/.cargo/config.toml` or the workspace's, any build or release script, and the release checklist. Not `app/src`, so it can run beside any batch.

1. Link the GNU runtime statically (`-C target-feature=+crt-static`, static `libwinpthread`), or build the gig binary with the MSVC toolchain.
2. Add a release check: start the exe with `PATH=C:\Windows\System32;C:\Windows` and expect a window plus a health-log `start` event.
3. **Done when** the exe starts from Explorer, the Start menu, and a clean PATH.

## B14 (F): sync and master semantics

**Ids:** 1.F15, 1.F16, 1.F17

**Touches:** `app/src/engine.rs` (`follow_tempo` / trim around :1000-1084, `update_master` :955, `CLOCK_DEFAULT_BPM`), `app/src/ui_master.rs` (clock save/load :81, :152), `app/src/sync_tests.rs`

**Run after B5** (B5 item 7 touches the clock default).

1. SYNC switched off on a **stopped** deck: the tempo returns to the tempo-fader position. On a playing deck the synced tempo stays, as now.
2. Save the clock tempo on exit and whenever the master changes, so a restart comes back at the last master tempo (Traktor came back at 135.00).
3. A deck that becomes master by AUTO drops its SYNC.
   - Check Traktor first: put SYNC on B, then stop the master A.
4. Add tests for all three in `sync_tests.rs`.

## B15 (F): flux on auto loops

**Ids:** 1.F13

**Touches:** `app/src/transport.rs` (`start_auto_loop` :482, `loop_off` :526, the test `flux_resumes_where_the_track_would_have_been` :899)

1. **First confirm in Traktor:**
   - FLX on, set a 4-beat auto loop while playing, wait 10 s, then switch the loop off. Pass 2 saw no jump.
   - Repeat with a loop **hotcue**, and with a held loop size (loop roll) if the X1 mapping uses one.
2. If confirmed, auto loops switched on and off by the loop controls do not engage flux. Hotcue holds, held beat jumps, REV and loop hotcues still do.
3. **Done when** the transport tests encode the Traktor behaviour.

## B16 (F): FX list, unit menu and defaults

**Ids:** 3.F3, 3.F4, 3.F5

**Touches:** `app/src/fx.rs` (`ALL_FX`, `FxRouting`, snapshots), `app/src/ui_main.rs` (unit menu :104-117, effect combo), `app/src/ui_settings.rs` (Effects page :1287-1403)

**Run after B9** (same `ui_main.rs` panels).

1. Effect list:
   - add **"No effect"** as the first entry; choosing it empties the slot;
   - add plain **Filter 92**;
   - rename to Traktor's spelling: Beatmasher 2, Ringmodulator, BeatSlicer;
   - leave the mod-pack effects as a tracked gap.
2. Unit menu: Group / Single / Pattern Player (greyed) | Send (greyed) / Insert / Post Fader | Save Snapshot / Load Snapshot.
3. Defaults:
   - "Restore parameters when switching FX": off;
   - panel mode: FX1 Group, FX2 Group. Traktor has FX1 as Pattern Player, which Harvesta lacks; Group is the nearest.

## B17 (F): browser menus and defaults

**Ids:** 4.F2, 4.F3, 4.F4, 4.F5

**Touches:** `app/src/ui_browser.rs` (`track_menu` :1559, `tree_menu` :921/:990, `column_menu` :1534), `app/src/library.rs` (`ALL_COLS` :765), `app/src/collection.rs` (browser defaults)

**Run after B4 and B10** (same files).

1. Track menu in Traktor's order and wording:
   - Edit | Color › | Load into Track Deck A-D | (Generate Stems, greyed) | (Set Type To…, greyed) | Reset Played-State | Import / Delete Cover | Relocate / Analyze / Enable / Disable Analysis Lock | Show Track In Explorer | Search in Playlists | Check Consistency | Delete from Collection | Append / Add as Next to Preparation List;
   - keep Harvesta's extras (Preview, Restore AutoGain, BPM Lock) at the end.
2. Collection menu: Save Collection first. Add Select All and the Analysis Lock items.
3. Playlist menu: Rename Playlist first, then Traktor's order. Use the full names "Consolidate Playlist" and "Remove Duplicates from Playlist".
4. Column menu: alphabetical, Traktor's names. Add #, Analyzed, File Path, Lyrics and Preview (greyed if there is no data).
5. Defaults:
   - inline editing on;
   - font size 14;
   - row height 40 (B4);
   - Preview Player, Cover Art and Track Info off.

## B18 (F): layout definitions

**Ids:** 3.F6, 5.F2, 5.F4

**Touches:** `app/src/app.rs` (`LAYOUTS` :35, `shows_fx` :51, global panels), `app/src/layouts.rs`, `app/src/ui_prefs2.rs` (Layout Manager :345), `app/src/ui_settings.rs` (Decks Layout)

**Run after B3 and B5.**

1. Each layout stores:
   - its global-section panels: Extended = Loop Recorder + Audio Recorder; Mixer = FX 1 + FX 2;
   - whether the global section is shown: Parallel, Preparation, Essential and Browser show none;
   - its deck count, 1, 2 or 4: Preparation 1; Extended 4; the others 2.
2. Decks Layout gets the Decks 1/2/4 combo. The Layout Manager gets a Type column (1Deck / 2Deck / 4Deck).

## B19 (F): preferences parity and defaults

**Ids:** 6.F1-6.F11

**Touches:** `app/src/ui_settings.rs`, `app/src/ui_prefs2.rs`, `app/src/app.rs` (`Settings::default` :1015-1067), `app/src/engine.rs` (on-air and mouse defaults)

**Run after B14, B16 and B18** (shared files).

1. Loading defaults:
   - Loading only into stopped deck: off. Confirm with the user first; it is a safety choice for the gig.
   - Initially cue to load marker: on.
   - Fade markers: on.
2. Transport:
   - "Only On Air Decks can be Tempo Master": off.
   - Mouse Control: Snap.
   - Add "Remix Decks can be Tempo Master" (greyed).
3. Decks Layout:
   - Show Minute Markers: off.
   - Add the Overview Stripe section: Cue Point and Grid Marker Visibility.
   - Colour Mode lists all 4 names; only Spectrum is selectable until the others exist.
4. Track Decks:
   - add Stable BPM and Stable Tempo fields;
   - default rows: Title | Remaining Time | Stable BPM / Artist | Total Time | Stable Tempo / Release | Label | Off (B1 item 2).
5. Audio Setup: a Buffer Size control where the driver allows it.
6. Mixer: add "Match to connected NI hardware mixers" (greyed). Auto Crossfade default 4.0 s.
7. Mix Recorder:
   - Source External greyed;
   - default directory `Music\Traktor\Recordings`-style (`Music\Harvesta\Recordings`);
   - Split as a combo, default 650 MB.
8. Loop Recorder: LoopDecay default 10 %.
9. File Management:
   - analyze new imported tracks: on;
   - determine track-time: off;
   - tag writing: "Write all tags to files". Confirm with the user first; it writes to their files.
10. Analyze Options: BPM Range Automatic; key display Open Key.
11. External Sync and Timecode: keep them as "not part of" pages. LINK stays a tracked gap.

## B20 (V): hover, tooltip and lit-state tokens

**Ids:** 7.V1, 7.V2

**Touches:** `app/src/widgets.rs` (tooltip helper, colour tokens)

**Run after B1, B6 and B8.** It only removes the leftover colours.

1. Tooltip: uppercase title line, then a description.
2. Remove the remaining #266ed6, #263e68 and #288246 uses in favour of #448bf6 and #bdf164.

## B21: review pass 3 (not implementation)

Needed first:

- Traktor on a second audio device, or the full version, so its audio recorder works;
- the Claude overlay closed, so Harvesta SETTINGS can be clicked;
- knobs driven by wheel or MIDI.

What to cover:

- EQ, filter, gain, pan and crossfader curve by measurement;
- key lock pitch at ±8 %;
- Harvesta beat jump timing, manual-loop quantize and loop move;
- both recorders; clock TAP/tick;
- Harvesta browser search, sort, preview, ratings and Preparation;
- fullscreen;
- FX on/off and dry/wet audio, and snapshots.

### Order and conflicts (pass 2)

| step | batches | why |
|---|---|---|
| any time | **B12**, **B13** | `audio.rs` and the build config only |
| after B5 | **B14**, then **B15** | Both touch `transport.rs` / `engine.rs` |
| after B9 | **B16** | `ui_main.rs` FX panels |
| after B4 and B10 | **B17** | `ui_browser.rs` |
| after B3 and B5 | **B18** | `app.rs` layout table |
| last | **B19**, then **B20** | Prefs pages, then colour clean-up |
