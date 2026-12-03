# Traktor Pro 4.4.1 vs Harvesta PRO: side-by-side review

Reviewed on the mini PC, 2026-11-04. Traktor Pro 4 (4.4.1.22 Demo) and Harvesta PRO v0.1 (main @ `ee73362`, no ASIO) were both maximised on the primary 3840x2160 display at **100 % Windows scaling (96 dpi)**. Both window captures are 3840x2120.

## How the measurements were taken

- **Captures** use `PrintWindow(PW_RENDERFULLCONTENT)`. The screen grab in `tools/visual/capture.ps1` picks up the computer-use overlay, which tints a band about 150 px wide along every screen edge and the title bar orange-red, so its colours are wrong near the edges. The PrintWindow captures are cropped by the 8 px window border, so **image x/y = screen x/y**.
- **Colours** are sampled single pixels (hex). Element sizes are bounding boxes of pixels brighter than the background.
- **Fonts:** both apps use a grotesque sans. Traktor's looks like Pragmatica/Helvetica-like; Harvesta's is the egui default (Ubuntu-Light-like). Sizes are given as cap height in px, measured from capitals.
- **Severity:** **G** = gig-critical (playing a set with the DB2 in External mode and 2x X1 MK1); **F** = functional, not gig-critical; **V** = visual only.
- **Ids** in `[...]` are `reference/parity/features.json` ids.

### Limits on functional testing this session

- **No playback in Traktor.** Traktor's MAIN knob could not be turned down. Neither a computer-use drag, raw relative `mouse_event` moves nor the mouse wheel moved the knob (see [knob drag](#k-knob)). So that nothing would play through the speakers, nothing that starts playback was pressed in Traktor: Play, CUE/CUP, hotcues on a stopped deck, and REV/FLX while playing. The behaviour of those controls comes from the manual (summarised) and is marked *(manual)*. Harvesta ran with **no audio device** (header shows `NO AUDIO`), so its transport could be pressed silently.
- **Unreliable inputs.** Key presses, `wait` and batched actions were all cancelled as "user interrupt". Mouse Without Borders (`MwbLite.Helper`) is running and grabbed the foreground once. Only single clicks, drags and screenshots were reliable.
- **Traktor restarted.** At 21:42 Traktor exited, saving its settings and collection as it always does on exit, and was relaunched with empty decks, by someone other than this review. The 4 decks were reloaded by drag-and-drop. Deck A now holds **A Wee Dub**, not *Bumpy*; dragging *Bumpy* onto deck A twice did nothing (see 1.F12).
- <a id="k-knob"></a>**Knob drag.** Traktor's rotary knobs did not respond to synthetic drags at all, although buttons and track drag-and-drop did. Mixer knobs and faders were therefore not exercised in Traktor; see module 2.

### Global finding: scale

**Traktor does not scale its UI with the window.** At 96 dpi its geometry is fixed in pixels: deck header 76 px, transport buttons 31 px. Only widths stretch with the window; the 1373 px wide reference picture `reference pics/111-extended.jpg` has the same heights.

**Harvesta runs at `pixels_per_point = 1.0`, but its layout constants are about 0.55-0.8x Traktor's pixel sizes:** header 26/44 pt, row 14, stripe 18, button 18. Everything is smaller, and text is smaller still: cap height about 9 px against Traktor's 12-14 px.

- This is the largest single visual difference and it is **G**: time, BPM and phase readouts are hard to read at gig distance.
- **Fix:** adopt Traktor's pixel sizes as the constants (tables below) rather than a global zoom. Traktor's own widths are not proportional either.

---

## 1. Track deck

Captures:

- **Traktor:** [full deck A](traktor-4.4.1/01-deck/deckA-full.png), [left half](traktor-4.4.1/01-deck/deckA-left.png), [right half](traktor-4.4.1/01-deck/deckA-right.png), [hover state with zoom buttons and snap marker](traktor-4.4.1/01-deck/deckA-awdub-hover.png), [empty deck](traktor-4.4.1/01-deck/deckA-empty.png)
- **Traktor advanced panel:** [CUE](traktor-4.4.1/01-deck/adv-cue.png), [MOVE](traktor-4.4.1/01-deck/adv-move.png), [GRID](traktor-4.4.1/01-deck/adv-grid.png), [deck D on MOVE](traktor-4.4.1/01-deck/deckD-move-page.png)
- **Traktor details:** [deck letter menu](traktor-4.4.1/01-deck/deck-letter-menu.png), [cue type menu](traktor-4.4.1/01-deck/cue-type-menu.png), [key lock on](traktor-4.4.1/01-deck/keylock-on.png), [tempo fader](traktor-4.4.1/01-deck/tempo-fader.png), [playhead 3x](traktor-4.4.1/01-deck/playhead-zoom.png)
- **Harvesta:** [Advanced deck A](harvesta/01-deck/deckA-advanced.png) ([left](harvesta/01-deck/deckA-advanced-left.png) / [right](harvesta/01-deck/deckA-advanced-right.png)), [Essential (the Extended default)](harvesta/01-deck/deckAC-full.png), [CUE](harvesta/01-deck/adv-cue.png), [MOVE](harvesta/01-deck/adv-move.png), [GRID](harvesta/01-deck/adv-grid.png), [deck letter menu](harvesta/01-deck/deck-letter-menu.png), [playhead 3x](harvesta/01-deck/playhead-zoom.png)
- **Comparison at the same scale:** [Traktor on top, Harvesta (Advanced) below](compare-deckA-traktor-top-harvesta-bottom.png)
- **Full windows:** [Traktor](traktor-4.4.1/05-main-4decks-awdub.png), [Harvesta Essential](harvesta/04-main-4decks.png), [Harvesta Full](harvesta/05-decks-full.png), [Harvesta Advanced](harvesta/06-decks-advanced.png)

### 1.1 Differences

| id | sev | Traktor | Harvesta | fix hint |
|---|---|---|---|---|
| 1.V1 | **G** | Fixed pixel geometry (heights in 1.2) | All rows 0.55-0.8x, text about 0.7x | Re-base `HDR1/HDR3/ROW/STRIPE_H/BTN_H/ADV_H` and font sizes on the Traktor values in 1.2 (`ui_deck.rs`, `widgets.rs`) |
| 1.F1 `setup.layouts.extended` | F | The Extended layout shows **Advanced** decks, with the advanced panel open, on both pairs. In `Traktor Settings.tsi`, `Gui.Layouts2` keys 23/24 hold the A/B and C/D deck size. Codes: 0 Micro, 1 Small, 2 Essential, 3 Full, 4 Advanced, 5 Parallel Slim, 6 Parallel Full. Saved values: Essential 2, Extended **4**, Browser 0, Mixer 3, Parallel **6**, Preparation 3. The manual (Extended layout) agrees: the decks show the advanced panels. | `default_sizes()`: Extended = **Essential**, Parallel = **Small**, Preparation = **Advanced** | Essential=Essential, Extended=Advanced, Mixer=Full, Parallel=Parallel Full, Preparation=Full, Browser=Micro (`ui_deck.rs::default_sizes`) |
| 1.V2 `deck.header.fields` | **G** | Header 76 px. Left: cover 55x55 at +17,+13, then 3 lines (title / artist / album) in #afafaf. Right: 2 columns, remaining time and BPM (cap 14 px), then total time and tempo % (cap 11), then a full-width label line | Advanced: 65 px, cover 44x44, 2 lines (title #ffffff, artist #c8c8c8; no album). Right: remaining / elapsed / key in **pink**; BPM / % / base BPM. Essential: title, remaining time placed mid-header (x≈1393), BPM | Same 3x3 grid and default fields: title, artist, album; remaining, total time, label; BPM, tempo, empty. Text #afafaf, not white. Right-align the remaining time next to BPM |
| 1.V3 `deck.focus` | V | Deck letter 47x51 px, focused deck #fa7242, others #afafaf. Focus moves to the deck last loaded | Letter about 47x21, focused deck #e86e28 | Letter cap height about 50 px; colour #fa7242 |
| 1.F2 `deck.focus` | F | Letter menu: **Track Deck / Remix Deck / Stem Deck / Live Input** \| **Internal Playback / Scratch Control** \| **Flux Mode**, with checked items marked by a diamond. Flat dark menu, square corners | Menu: "Deck Flavor: Track Deck", "Deck Size: Micro...Advanced", "Unload"; egui style with rounded corners and blue highlight | Same items. Grey out flavours that aren't implemented. Move deck size to a double-click and a prefs page only; add Flux Mode. Square menu, #2a2a2a background (`ui_deck.rs::deck_header`, `widgets.rs`) |
| 1.V4 `deck.sync.sync_button` | **G** | SYNC/MASTER row 19 px, background #1f1f1f. Buttons are 60x19 boxes in #262626 with white 10 px-cap text. **SYNC on** shows blue *text* #448bf6, box unchanged. Hover background #373737 | Row 14 px. SYNC on is a **filled** #266ed6 box with white text | Keep the box and colour the label #448bf6 when on. Row height 19, button 60x19 |
| 1.F3 `sync.auto_handover` | F | MASTER pressed on a **stopped** deck in AUTO: no visible change, the deck does not become master | Not tested on a stopped deck (code: `make_master` needs only a loaded track, `ui_deck.rs:487`) | Check that AUTO ignores a manual MASTER on a stopped deck, or mirror Traktor's rule |
| 1.V5 `deck.sync.phase_meter` | **G** | Phase meter runs the full row width (x 141-1673) on #1f1f1f, with **3 white ticks** at 1/4, 1/2 and 3/4. Tempo-bend buttons ◂❙ and ❙▸ are 58x19 at the right | 1 centre tick, row 14 px, bend buttons 18x14 | 3 ticks, 19 px row, 58 px bend buttons |
| 1.V6 `deck.waveform.display` | V | Waveform 95 px, background **#181818** (same as the deck, no frame). Beat lines are 1 px grey, downbeats brighter. Playhead is **1 px #e3423f** with no head. Floating cue is a white line with a white ▼ at the top. Hotcue flags are blue #448bf6 pentagons with a number | Waveform 91 px on **#0e0e0e** with a #2a2a2a centre line. Playhead 1.5 px #ff0000 with triangle heads top and bottom | Background #181818, remove the centre line, playhead 1 px #e3423f without triangles. The floating-cue triangles sit at the bottom (white ▲▲) (`wave.rs`) |
| 1.V7 `deck.waveform.color_modes` | V | `Wavedisplay.ColorMode = 3` (multicolour: lows red/pink, mids green, highs cyan/blue, on black) | Spectrum only. The demo tracks render orange/yellow, so the colour mix differs | Check the mapping of mode 3 in prefs (module 6) and the `spectrum_color` hue weights (`widgets.rs:398`) |
| 1.V8 `deck.waveform.zoom` | V | On hover the waveform shows **+ = -** zoom buttons at the right edge and a red "snap" marker under the cursor | Zoom buttons shown (code) | Confirm the hover-only behaviour and the snap marker label |
| 1.V9 `deck.stripe.overview` | **G** | Stripe row 33 px, background #212121. Left: ❙◀ jump-to-start in a 32x33 box. Right: **‹ ♪ ›** key-lock block. Cue flags are blue pentagons with numbers along the top edge. Loop region shown with lime #bdf164 flags. The stripe fills the full content width | Stripe 18 px. Left: `- [1d] + |<` key block (key shown permanently in key colour) | Move the key/key-lock block to the right of the stripe. Stripe 33 px; numbered cue flags on the stripe (`ui_deck.rs` key_control, `wave.rs::draw_overview`) |
| 1.F4 `deck.keylock.button` | F | Key lock off: ♪ icon. **On: shows the key text "10m" in #f98c28 on #3b2109.** The ‹ › arrows on either side shift the key | The key is always visible in a pink box; `-`/`+` shift it | Show ♪ when off and the key in orange on dark orange when on (`ui_deck.rs::key_control`) |
| 1.V10 `deck.transport.*` | V | Transport row 31 px tall (y+239..+269 in the deck); bottom block background #262626. **Play** is a 60x31 box (fill #282828, border #353535) with a ▶ icon. **CUE CUP FLX REV** are borderless text buttons, cap 11 px, #c0c0c0 | Play 28x18. CUE, CUP, **FLUX** and REV are boxed, #222222 | Play 60x31 boxed, the rest borderless text. Rename FLUX to **FLX** (`ui_deck.rs::transport_row`) |
| 1.F5 `loop.sizes` `deck.loop.size_scroll` | F | Loop selector shows **all 11 sizes 1/32...32**: 40x31 cells with #373737 1 px separators and ‹ › arrows 16 px each. Selected cell #373737; selected **and active** #bdf164 (lime) with dark text | Window of 5 sizes (1/2...8, `LOOP_WIN = 5`) with arrows | Show all 11 when the deck is ≥ about 900 px wide; keep the window only for narrow decks |
| 1.F6 `loop.auto.enable` | F | Clicking a size on a stopped deck **selects it and switches the loop on** (cell and loop button lime). **Clicking the same size again keeps the loop on**; only the loop button turns it off | First click is the same. **The second click on the same size turns the loop OFF** | Re-click must not toggle (`engine/transport loop_size_click`) |
| 1.V11 `deck.loop.active` | V | Loop on/off is a 40x31 **loop icon** button; lit fill #bdf164. IN/OUT are 40x31 boxes | `ACTIVE` text button; lit #288246 | Icon button; lime #bdf164 (`LOOP_GREEN` is #60c080 and the active fill #288246: change both) |
| 1.F7 `deck.adv.button` | F | **^ / v** button at the far right of the transport row (x 1808-1845). Opens or closes the panel for the deck **pair** and hides or shows the mixer **PAN** knobs of that pair. The deck shrinks from 324 to 274 px and the decks below move up | Same button (blue when open). Switches the pair between Full and Advanced | Plain chevron with no blue fill. Check that PAN hides in the mixer (module 2) |
| 1.V12 `deck.adv.cue.hotcues` | **G** | Hotcue bar 17 px, 8 cells spanning the full content width (each (W-14)/8 ≈ 221 px, 2 px gaps). Set cue: #448bf6 with a dark number top-left. Loop cue: #bdf164. Load cue: yellow, fade cues: orange (manual). Empty: #323232 with a grey number | 18 px cells, empty #202020, all visible. STORE and MAP are at the right of the hotcue row, so the cells are narrower | Full-width 8 cells, colours as Traktor. Move STORE and MAP to the cue row (`ui_deck.rs::adv_cue`) |
| 1.V13 `deck.adv.cue.*` | V | Cue row 26 px, from left: ⊺◂ ⊺▸ (prev/next cue), **∨ cue list**, then "1 0:0.1" (cue number and position) and the cue name ("n.n."). From the right: **∨ Cue** (type menu), ‹ ⊺ › (move cue bwd, **store**, move cue fwd), 🗑 delete, **MAP** | ◀ ▶, position "00:00:000", a wide name field, "v", **Type**, **DEL**, ◀◀ ▶▶; STORE/MAP in the row above | Mirror the order and the icons. Store is the ⊺ icon between the ‹ › arrows (`ui_deck.rs::adv_cue`) |
| 1.F8 `cue.type.change` | F | The cue type menu lists **--- / Cue / Fade-In / Fade-Out / Load / Loop** | Check that "---" (none) is offered | Add "---" (`grid.rs CUE_TYPES`) |
| 1.V14 `deck.adv.pages` | V | Page tabs are a vertical stack of 3 text labels MOVE / CUE / GRID, 36 px wide, cap 8 px; the selected tab gets a #5a5a5a box | 38 px tabs, selected #263e68 (blue) | Grey #5a5a5a selection, smaller labels |
| 1.V15 `deck.adv.move.*` | V | One row: **BeatJump ∨** menu, ‹, xFNE, FINE, 1/16...32, LOOP, ›; sizes in 41 px cells, selected #448bf6. At the right, stacked "LOOP / FINE" and ← → (move bwd/fwd) | Two rows: BeatJump button and 1/32...32 at full width plus LOOP and FINE; second row BWD/FWD and "Step: 4 beats". No xFNE | One row as Traktor; add **xFNE** (`ui_deck.rs::adv_move`) |
| 1.V16 `grid.adv.*` | V | Icon controls. Left, 2x3: move marker ⊺◂ ⊺▸, BPM ❙❙❙◂ ❙❙❙▸, **Lock** (blue #448bf6 when locked), beat tick 🎧. Centre: wide **BPM display "135.000"**. Right: ‹ ⊺ › marker select/set, ↻GRID, 🗑, /2, x2, ↻BPM, large **TAP**. Everything greys out while locked | Text buttons SET DEL ◀ ▶ ◀◀ ▶▶, BPM, - + x2 /2; second row TAP / RESET BPM / RESET GRID / LOCK / TICK, "Zone 1 of 1" | Rebuild with icons in Traktor's order; grey out while locked (`ui_deck.rs::adv_grid`) |
| 1.V17 `deck.sync.tempo_fader` | **G** | Tempo fader column 46 px (x 1800-1846 for deck A), track 126 px with ticks every 7 px, handle 34x15 (#474747 edge, #282828 fill, #727272 centre line). **No range or reset buttons** on the deck | 20 px strip; range button "8" at the top, "0" reset at the bottom; handle 14 px with an orange line | 46 px fader with ticks, handle as Traktor. Move range and reset to prefs or the context menu (`ui_deck.rs::tempo_strip`, `widgets.rs::vfader`) |
| 1.F9 `mix.sync_tutorial` | F | SYNC on deck A (135.00, master 135) leaves the tempo at +0.0 % | SYNC on deck A (112.00) **jumped to 120.00 / +7.1 %** (master clock 120) and stayed there after SYNC off | Same behaviour as Traktor, but note that the master clock is 120 when no deck is master (see 2.x) |
| 1.F10 `deck.focus` | F | **Loading** a deck moves the focus letter (orange) to that deck | Focus follows the click | Set focus on load as well |
| 1.F11 `load.drag_drop` | **G** | Drag from the list onto a deck loads it; the waveform draws progressively while it is built | Works; the deck shows "Loading <title>..." | OK. Optionally draw progressively |
| 1.F12 | F | Dragging a row that was **already selected** (Bumpy) did not load it twice in a row; dragging an unselected row did. Possibly a Traktor quirk of drag timing; noted only | — | none |
| 1.V18 empty deck | V | Empty deck: grey placeholder cover (55x55, #262626 with a dark ● disc), no title. Full waveform area with red playhead, grey grid, lime ▲ marker; stripe present | "Empty deck: load a song from the list below" text; Essential size | Traktor-style empty state: no text, placeholder cover |

*(manual)* behaviours that could not be observed in Traktor (no playback) and that Harvesta implements per `features.json` "done":

- CUE on a paused deck sets the floating cue; held, it plays from the cue and returns on release.
- CUP jumps to the cue and plays.
- FLX makes jumps and loops momentary, showing a green timeline.
- REV plays in reverse while held, with Flux.
- A hotcue on a stopped deck plays while held.

**They need a second pass with Traktor's audio routed to a silent device, through Preferences > Audio Setup (Cancel afterwards).**

### 1.2 Measured specs (Traktor deck A, full window, y relative to the screen)

| element | y range (h) | x range (w) | colours |
|---|---|---|---|
| deck block A | 161-484 (324) | 0-1846 (to the mixer) | background #181818; 2 px #000000 separators at 159-160 and 485-486 |
| header | 161-236 (76) | | text #afafaf |
| cover | 174-228 (55) | 17-71 (55) | |
| title / artist / album | caps at 177 / 196 / 214; cap 12 / 11 / 11 px | x 84 | #afafaf |
| remaining time / BPM | 176-189, cap 14 px | right-aligned at 1706 / 1794 | #afafaf |
| total time / tempo % | 197-207, cap 11 | right-aligned at 1707 / 1794 | |
| label | 215-225, cap 11 | right-aligned at 1794 | |
| deck letter | 174-224 (51) | 1795-1841 (47) | focus #fa7242, else #afafaf |
| SYNC/MASTER row | 237-255 (19) | SYNC 17-76, MASTER 78-137, phase meter 141-1673, bend 1678-1735 and 1739-1796 | row #1f1f1f, buttons #262626, hover #373737, SYNC on: text #448bf6 |
| waveform | 256-350 (95) | 17-1796 | background #181818, playhead #e3423f 1 px, hotcue flag #448bf6 |
| stripe | 351-383 (33) | jump-to-start box 17-48; stripe to about 1735; key-lock block 1750-1790 | #212121 / #1f1f1f |
| gap | 384-395 (12) | | #181818 |
| bottom block | 396-484 (89) | | #262626 |
| transport buttons | 400-430 (31) | play 16-75; text buttons 76-270; loop ‹ 271-286, cells 286-725 at 40 px, › 725-740; IN 1678-1718, OUT 1718-1758, loop button 1759-1798; advanced toggle 1808-1845 | button border #353535-#373737, selected cell #373737, active #bdf164, text #c0c0c0 |
| hotcue bar | 442-458 (17) | 17-1796, 8 cells of 221 px with 2 px gaps | set #448bf6, loop #bdf164, empty #323232 |
| cue row | 459-484 (26) | small icon buttons 463-480 (18) | |
| MOVE/CUE/GRID tabs | about 440-482 | 1808-1845 | selected #5a5a5a |
| tempo fader | track 238-363 | 1800-1846, handle 1812-1845, 296-310 | |

Harvesta deck A, **Advanced** size:

- y 114-376: header 114-166 (53), SYNC row 165-178 (14), waveform 179-269 (91), stripe 270-289 (18), transport 290-313 (buttons 18), hotcue row 317-334 (18), cue row 339-356 (18), tabs to about 373.
- Colours: deck background #161616, waveform #0e0e0e, buttons #222222 with #c8c8c8 text, focus letter #e86e28.
- **Essential**, the Harvesta Extended default: deck 110-297 (188 px) against Traktor's 324 px.

---

## 2. Mixer channel and master section

Captures:

- **Traktor:** [Extended layout, 4 channels](traktor-4.4.1/02-mixer/mixer-4ch.png), [Mixer layout, 2 channels](traktor-4.4.1/02-mixer/mixer-layout-2ch.png), [crossfader row](traktor-4.4.1/02-mixer/crossfader-row.png), [whole window in the Mixer layout](traktor-4.4.1/05-layouts/mixer.png), [master clock panel (in the module 1 window captures)](traktor-4.4.1/05-main-4decks-awdub.png)
- **Harvesta:** [Extended, 4 channels](harvesta/02-mixer/mixer-4ch.png), [Mixer layout, 2 channels](harvesta/02-mixer/mixer-layout-2ch.png), [whole window in the Mixer layout](harvesta/05-layouts/mixer.png)

**Functional testing was not possible** in Traktor (see [knob drag](#k-knob)) and no Harvesta mixer controls were operated. The rows below are visual and structural, plus what the manual and code say.

### 2.1 Differences

| id | sev | Traktor | Harvesta | fix hint |
|---|---|---|---|---|
| 2.F1 `setup.layouts.extended` | F | **Extended hides the EQ, channel faders, meters and crossfader.** Each channel shows only GAIN (with a blue auto-gain dot), ∨FLTR (Mixer FX with an On LED), FX assign 1 2, KEY (knob and lock LED), headphone cue and PAN (when advanced is open). From `Gui.Layouts2`: Extended `10 0, 13 0, 15 0`, Mixer `10 1 … 15 1` | Extended shows GAIN, HI, MID, LOW, FLTR, PAN, faders and meters in a single column per channel | Follow the per-layout mixer visibility flags (keys 10-15). Extended = compact mixer (`ui_main.rs::strip`, `full_mixer`, `app.rs` layout flags) |
| 2.F2 `mixer.external_mode_bypass` | **G** | In External mixing mode the channel faders, crossfader and headphone controls are **deactivated** (manual, Mixer overview) | Internal mixer always drawn (feature status "missing") | In External mode hide or disable the faders, crossfader and cue/mix (`ui_main.rs`) |
| 2.V1 `mixer.*` knobs | V | Knobs about 35 px across: dark body, a #474747 ring with a lighter value arc, a white pointer from the centre. Label below (cap 9 px, #afafaf) and a small round LED to the right (kill, auto-gain, Mixer FX on, key lock) | Knobs 18-22 px, white dot; kills are square boxes (Mixer layout) or thin bars (Extended) | Knob radius about 17 px with a ring arc; round LEDs, not boxes or bars (`widgets.rs::knob`) |
| 2.V2 `mixer.channel_fader` `mixer.channel_meter` | V | Mixer layout: the fader sits in the inner column with ticks; handle 32x14, a blue line from the handle down the track. Dotted vertical level meter between the columns | Thin 12 px fader with an orange handle line, segmented green/yellow/red meter | Fader 32 px handle, blue fill, dotted meter (`widgets.rs::vfader`, `meter`) |
| 2.V3 `mixer.keylock_preserve` `mixer.key_knob` | V | **KEY knob** with a lock LED; no separate KEY button | Separate blue **KEY** button plus a knob (Mixer layout) or button only (Extended) | Knob plus LED |
| 2.F3 key lock default | F | `Status.Key Lock = 0;0;0;0`: key lock off on all decks | Mixer KEY is **lit on all 4 decks** after a demo load | Default key lock off, or follow the Transport preference (`engine.rs` deck init) |
| 2.V4 `mixer.cue_button` | V | Headphone **icon** button | "CUE" text button | Icon |
| 2.V5 `mixer.xf_assign` | V | Crossfader assign lives in the **crossfader row**: a 2x2 "A B / C D" letter grid each side, active letters #448bf6. A › button on the right (auto-fade) | L A R buttons in each channel plus A B by the crossfader; ◀ ▶ fade buttons | Move assign to the crossfader row, 2x2 grid (`ui_main.rs::xfader_row`) |
| 2.V6 `mixer.pan` | V | PAN shown only when the advanced panel is open (manual) | PAN in Extended when Advanced and it fits | Tie PAN visibility to the pair's advanced panel (`ui_main.rs::strip`) |
| 2.V7 `master.*` | V | Master clock panel about 250x80 px, black background with a #262626 border. Top row SNAP (blue box); then QUANT and LINK as text labels; centre "135.00" (cap 16 px, white); **AUTO** and **MASTER** as #448bf6 filled boxes; MAIN knob (blue arc) with **BOOST** in orange below | SNAP / QUANT boxes, LFO RST, "120.00 BPM CLOCK", AUTO / MASTER / **LIMITER** | Use Traktor's labels: BOOST, not LIMITER; LINK, not LFO RST (LINK is missing, `master.link`). Layout as Traktor (`ui_master.rs::master_panel`) |
| 2.F4 `sync.master_clock` | F | Master clock 135.00 (follows the auto master) | 120.00 with no master; decks synced to it jump to 120 (1.F9) | Check the default clock tempo when no deck is master |

### 2.2 Specs (Traktor)

- **Mixer layout, channel A:** outer column x 1805-1868, inner column x 1870-1930.
  - Knob bodies 35 px.
  - Rows: GAIN 170-197, FLTR about 225-252, FX assign buttons 22x16 at about 287, KEY knob 337-364, headphones about 407-422.
  - Fader track about 335-427, handle 336-349.
- **Crossfader row:** y 437-478; crossfader centred on x 1920.
- **Extended mixer (4 decks):** channel A x 1849-1918, B x 1921-1979 (about 60-70 px each).
- **Harvesta Extended mixer:** 55 px per channel (1864-1918, 1921-1975).

---

## 3. Global section and header

Captures:

- **Header bar:** [Traktor](traktor-4.4.1/03-global/header-bar.png), [Harvesta](harvesta/03-global/header-bar.png)
- **Global section, Traktor:** [loop and audio recorder (Extended)](traktor-4.4.1/03-global/global-section-recorders.png), [FX 1 pattern player and FX 2 group (Mixer layout)](traktor-4.4.1/03-global/global-section-fx-mixerlayout.png)
- **Global section, Harvesta:** [FX 1 single](harvesta/03-global/global-section.png)
- **Layout selector open:** [Traktor](traktor-4.4.1/05-layouts/layout-selector-open.png)

### 3.1 Differences

| id | sev | Traktor | Harvesta | fix hint |
|---|---|---|---|---|
| 3.V1 | V | Native **File / View / Help** menu bar, 20 px, white | No menu bar | Add a menu bar, or put File/View/Help in the header (`menu.file.preferences` partial) |
| 3.V2 | V | Header bar 33 px, #181818. Logo "TRAKTOR Pro 4" left. **Status cluster centred**: MIDI icon, controller icon, audio (speaker) icon, CPU with meter, dotted main-level meter with an orange limit marker, clock, battery icon, recording dot. Right: layout combo, browser-maximise, settings, Cruise and Tooltips as icons, fullscreen, NI logo | 23 px, #0c0c0c. Logo then a left-aligned cluster: red bar + "AUDIO NO AUDIO", LOAD, MAIN, clock, battery, "● REC". Right: combo, ▭, **SETTINGS / CRUISE / ? / []** as text | Height 33, background #181818, cluster centred, icon glyphs instead of words (`ui_master.rs::top_bar`) |
| 3.F1 `header.midi_indicator` `header.connection_indicator` | **G** | MIDI activity and controller connection icons | Missing | Add both; they are the only on-screen check that the 2 X1s are alive |
| 3.V3 `header.clock` | V | Clock follows the system 12 h format ("9:45 PM") | 24 h "21:45" | Use the OS locale format |
| 3.V4 `setup.layouts.select` | V | Combo order: **Essential, Extended, Browser, Mixer, Parallel, Preparation**. Flat list, highlight #3a3a3a | Order: Essential, Extended, **Mixer, Parallel, Preparation, Browser**; rounded egui combo | Same order, flat style (`ui_master.rs`, `app.rs Layout`) |
| 3.V5 `global.panel_switch` | V | Global section 81 px. Panel selector buttons on the **outer edges**: **FX** and a loop-recorder icon on the left, FX and an audio-recorder icon on the right. Each panel is flush against its edge, about 1000 px wide | 57 px, buttons **FX / LR** and **FX / AR** as text; the FX 2 panel sits near the centre | Height 81, icon buttons, panels flush to the edges (`ui_main.rs::fx_row`, `ui_master.rs` panels) |
| 3.V6 `fx.single.*` `fx.group.*` | V | FX unit header shows the unit number (1, 2) with a ⋯/⋮ menu glyph, coloured by mode: green for pattern player, orange for group. Group mode: D/W, 3 stacked selectors, 3 knobs, each with an **OFF/ON** button below | Single mode "FX 1" with D/W, ON, RST, a description line, 3 knobs and FRZ/SPRD | Match the group-mode layout and the coloured unit number (`ui_main.rs::fx_panel`) |
| 3.F2 `fx.pattern_player` | F | FX 1 runs as **Pattern Player** ("808 Kit", 2x8 step grid, VOL, play, KICK P1/PITCH/DECAY, PREV/NEXT/DUCK) | Missing | Feature gap; already "missing" in features.json |
| 3.V7 `looprec.*` `rec.*` | V | Loop recorder: "LOOP RECORDER" title, DRY/WET knob, a 4-segment size display "4", SIZE and DEL, SOURCE: MAIN combo, ● and ▶. Audio recorder: "AUDIO RECORDER", broadcast and ● buttons, GAIN knob, "Not Rec." status, L/R dotted meters, CUT | Panels exist (`--recorder-panel`, `--loop-recorder-panel`), not compared this session | Compare in pass 2 |

---

## 4. Browser

Captures:

- **Traktor:** [tree, favourites, list](traktor-4.4.1/04-browser/tree-favs-list.png), [status bar](traktor-4.4.1/04-browser/status-bar.png)
- **Harvesta:** [tree, favourites, list](harvesta/04-browser/tree-favs-list.png), [list, right half](harvesta/04-browser/list-right.png), [cover and status bar](harvesta/04-browser/cover-status-bar.png)

### 4.1 Differences

| id | sev | Traktor | Harvesta | fix hint |
|---|---|---|---|---|
| 4.V1 `browser.track_list` | **G** | **Row height 40 px** (`Browser.List.RowHeight = 40`). Title text cap about 11 px, #c8c8c8; the selected row is #253b5b with bold white text | Row height **16 px** (`collection.rs` default `row_height: 16.0`), cap about 8 px; selected #263e68 | Default 40 and scale the text with it; selected #253b5b (`collection.rs`, `ui_browser.rs`) |
| 4.V2 `browser.cover_art` | V | **COVER ART column 75 px** showing the artwork scaled to the 40 px row (full width, cropped) | "Cov" column with a 16 px icon; a separate large cover pane at the bottom-left of the tree | Cover column at the row height, about 75 px wide. Keep the bottom-left pane only if Traktor's is enabled (it is off in this layout) |
| 4.V3 list columns | V | Default order: status ○, **#**, lock, deck letter, **COVER ART, TITLE, ARTIST, BPM, KEY, RATING, COMMENT, LABEL, GENRE** (from `Browser.List.Normal`). Headers UPPERCASE, cap 8 px, #8a8a8a, header row 20 px #262626 | #, icons, Cov, **Title, Artist, Release, Genre, BPM, Key, Time, Rating, Color, Comment**; mixed case; header 17 px | Same default column set and order, uppercase headers (`ui_browser.rs` Col list) |
| 4.V4 deck letter and played state | V | Deck letter (A-D) in grey in its own column; lock icon; played tracks are **not** dimmed | Orange deck letter plus ✓ played; played rows dimmed grey | Grey letter; no dimming by default |
| 4.V5 `browser.favorites` | V | Favourites: **2 rows x 6 slots** spread over the full browser width, each with an icon (playlist, history clock, collection, list, folders, dotted "not assigned"). Selected slot #253b5b | One row of 5 centred text tabs, no icons | 2x6 grid with icons and "not assigned" placeholders (`ui_browser.rs`) |
| 4.V6 | V | No button bar between the favourites and the list | Extra **LOAD A/B/C/D, PREVIEW, + PREP, ANALYZE, CRUISE OFF, ADD MUSIC FOLDER** bar | Move these to the context menu or hide behind a preference |
| 4.V7 `browser.search` | V | Search field at the top of the tree: magnifier with a dropdown arrow, ×, 34 px high, #262626 | "Search" text field under a **Preview Player** block | Move the preview player out of the tree header |
| 4.V8 `browser.tree.*` | V | Tree rows 26 px with coloured icons. Default nodes: Track Collection, Playlists (Played in this session, Recently added, Top rated tracks, Native Instruments, Preparation), Beatport (Preview), Explorer, Audio Recordings, iTunes, History | 21 px rows, folder glyphs. Track Collection expands to All Tracks / Artists / Releases / Labels / Genres / Demo Tracks | Row 26 px with icons |
| 4.V9 `browser.status_bar` | V | One line, 60 px: "Ready..." left, "13 songs, 29.7 mins, 64.1 MB" right | Two lines (track info, then hints) plus a counter | One line |
| 4.F1 `load.drag_drop` | **G** | Drag onto a deck loads it (tested) | Works (tested) | OK |

Context menus and the preview player were **not exercised**.

---

## 5. Layouts

Captures:

- **Traktor:** [Extended](traktor-4.4.1/05-main-4decks-awdub.png), [Mixer](traktor-4.4.1/05-layouts/mixer.png), [Essential](traktor-4.4.1/05-layouts/essential.png)
- **Harvesta:** [Extended](harvesta/04-main-4decks.png), [Mixer](harvesta/05-layouts/mixer.png)

| id | sev | Traktor | Harvesta | fix hint |
|---|---|---|---|---|
| 5.V1 `setup.layouts.essential` | V | Essential: **no global section**, 2 Essential decks (one header row; remaining time and BPM at the right), no mixer, browser below | Not captured | Check in pass 2 |
| 5.V2 `setup.layouts.mixer` | V | Mixer: global section with FX units, 2 **Full** decks, full mixer with crossfader row, browser | Global section, 2 decks (Full), full mixer; deck heights smaller (see 1.V1) | Sizes only |
| 5.F1 deck sizes per layout | F | See 1.F1 | See 1.F1 | See 1.F1 |

Browser, Parallel and Preparation layouts, fullscreen, and the 2-deck vs 4-deck switch are **not yet captured**.

---

## 6. Preferences

**Not reviewed this session.** Opening Preferences and walking all pages needs reliable clicks, and they were not available.

Two things to check in pass 2:

- what `Wavedisplay.ColorMode = 3` is called;
- the Decks > Deck Layout page.

---

## Not yet reviewed (pass 2)

1. **Traktor playback behaviour**: CUE/CUP hold, FLX, REV, hotcue trigger, loop while playing, beat jump, SYNC phase while playing. Route Traktor's audio to a silent device first (Preferences > Audio Setup, then Cancel), or ask the user to mute.
2. **Mixer controls**: knob and fader response, kill buttons, Mixer FX menu, FX assign, crossfader curve, auto-fade.
3. Loop and audio recorder in Harvesta; the master clock panel functions (TAP, bend, metronome).
4. Browser context menus, preview player, column header menu, tree context menus.
5. The Browser, Parallel and Preparation layouts, fullscreen, 2-deck and 4-deck.
6. Preferences, every page.
7. Hover and pressed states for each button type (only SYNC/MASTER hover, #373737, was sampled).

---

# Pass 2: functional review, with audio

Run on the mini PC on 2026-11-04, 22:25-23:20.

- **Apps:** Traktor Pro 4.4.1 Demo, and Harvesta PRO v0.1. Harvesta was a release build of main at `C:\Claude\ArtCraft\Harvesta\app\target\release`, first as PID 6224, then relaunched as PID 33912 (see P2.0).
- **Layout:** both windows maximised at 3840x2120, Extended layout.
- **Captures:**
  - Traktor: [`traktor-4.4.1/p2/`](traktor-4.4.1/p2/)
  - Harvesta: [`harvesta/p2/`](harvesta/p2/)
- **Ids** continue pass 1's numbering. Pass-2-wide findings are `P2.Gn`.

## P2.0 How this pass was run, and its limits

- **Input.**
  - Key presses, `wait` and batched actions were again cancelled as "user interrupt". `MwbLite` (PID 28128) was still running, with Traktor or Harvesta in the foreground at the time. Typed text did get through: `type` worked in Traktor's search field.
  - Both apps often missed a very fast synthetic click. A separate mouse-down and mouse-up always worked, and every press below was made that way.
  - Traktor **knobs do not follow drags**, even multi-step ones, but they **do turn with the mouse wheel**: about 0.13 % per notch, so about 770 notches from end to end. Traktor faders do follow a multi-step drag. This corrects pass 1's knob note.
- **The overlay panel.** The Claude desktop window sits invisibly over the top-right of the screen, at screen px 3292-3828 × 20-748, and swallows clicks there. Two consequences:
  - Harvesta's SETTINGS button could not be clicked. Harvesta's Preferences were compared from the code instead (`ui_settings.rs`, `ui_prefs2.rs`).
  - Traktor's layout combo, FX 2 and fullscreen buttons only worked some of the time.
- **Audio.**
  - **Traktor** opens *2- High Definition Audio Device* (HDMI, the default output) in **WASAPI Exclusive** mode at 48 kHz/512. While it runs, no other app can play, and WASAPI loopback capture is refused (`AUDCLNT_E_DEVICE_IN_USE`). Harvesta PID 6224 had been started while Traktor held the device, so it showed `NO AUDIO` for 90 minutes (see P2.G2).
  - **Harvesta** audio was therefore measured after Traktor had quit, with a WASAPI **loopback recorder** written for this pass. Levels and silence come from `ffmpeg astats` on those captures. Harvesta played at 44.1 kHz, shared mode; deck A at the default gain peaked at −6.3 dBFS, RMS −21 dB.
  - **No listening.** The reviewer is not a human listener. "By ear" tests were replaced by measurements where it was practical; the rest are listed as untested.
- **Traktor Demo limits.** The demo dialog states that the demo **disables recording and quits after 30 minutes**.
  - This explains both "unexplained" Traktor exits: 21:42 in pass 1, and 22:56:46 here. The second was a clean exit; the settings and `collection.nml` were saved at 22:56:46.
  - The audio recorder's ● therefore did nothing, and there was no test recording to delete.
- **Harvesta restart (caused by this review).**
  - A window-placement helper passed a height of 23 201 222 px to `SetWindowPos`; a PowerShell variable-name clash (`$h` versus `$H`) made it the window handle. Harvesta PID 6224 exited at 22:58:49. This is not a Harvesta bug report.
  - The relaunch exposed P2.G1. Harvesta was restarted at 23:02 as PID 33912, with the same binary.
  - Saved settings were not changed: `settings.txt` is the same as before this pass.

## P2.1 Track deck: transport and behaviour

Traktor behaviour observed this pass, with the matching manual sections:

| control | Traktor 4.4.1 (observed) | Harvesta (observed / code) |
|---|---|---|
| Play | Lit play box #bdf164 keeps the ▶ icon; MASTER lights #448bf6 under AUTO; stopping drops MASTER | Lit #1e8c28 with a **‖ pause icon**; MASTER lights **#aa5514 orange** |
| CUE while playing | Back to the cue point, paused, MASTER released | Same (loopback: silence after the press) |
| CUE held on a stopped deck | Plays while held (CUE box blue, MASTER lit, **play button not lit**). Released: back to the cue, paused | Same audio (RMS −21 dB held, −inf after). **Play button lights** #1e8c28 while held; CUE #266ed6 |
| CUP | CUP mode Instant (Transport prefs, manual 6879-6882). Stopped: plays from the cue at once. Playing: jumps back to the cue and keeps playing | Same logic (`transport.rs::cup_down`) |
| FLX + hotcue held | Hotcue momentary while held. Released: jumps to the flux timeline (held about 12 s: −01:52 → −01:29). FLX box pulses #448bf6/#3460a3 while flux is engaged. No green flux playhead was seen at this zoom | Same logic (`hotcue_down/up`). Header shows a green **FLUX** badge; FLUX button lit **green** |
| FLX + auto loop | 4-beat loop set with FLX on, left about 20 s, then switched off: **playback continued from the loop** (−02:07 → −02:06), no flux jump | **Flux-jumps** on loop off (about 20 s loop: −01:29 → −01:08). `start_auto_loop` engages flux; `loop_off` → `flux_release` |
| REV held | Plays backwards (REV and FLX lit). Released: resumes at the flux position | Same logic (`reverse_down/up`) |
| Hotcue set | Click an empty slot on a stopped deck: a blue cue **snapped to the nearest beat** (flag 6 px after the playhead) | Same (`cue_here` is snapped) |
| Hotcue held on a stopped deck | Plays while held; back to the cue on release | Same logic |
| Delete cue | Select the hotcue, then 🗑: slot empty, cue row shows "---", prev/next icons greyed | DEL button |
| Manual loop IN/OUT (QUANT) | Length snapped to a loop size (2 beats); that size cell lit #bdf164 | Not compared |
| Resize an active loop | Click 8: same IN point, longer loop | Not compared |
| MOVE mode menu | BeatJump ∨ opens **BeatJump / Loop / Loop In / Loop Out**. Loop mode moves the active loop by the move size | BeatJump button plus LOOP/FINE (pass 1 1.V15); no Loop In / Loop Out modes found |
| Beat jump | Paused, size 32, → : −00:57 → −00:43 (32 beats at 136 BPM = 14.1 s) | Not measured |
| Tempo fader | Multi-step drag **down = faster** (9 px → +1.4 %, 137.92). **Double-click resets to 0 %** | Double-click resets (`vfader` default 0.5) |
| Key lock | ♪ → key text in **the key's own colour** on a dark tint of it (7m green; 2m purple). The shifted key shows a second line with the offset ("2m / +1"). ‹ › shift ±1 semitone; the mixer KEY LED lights | Permanent pink key box; `key_semitone` locks first (matches). Refines pass 1 1.F4, which saw orange for 10m |
| SYNC, stopped deck, no deck master | Deck B 135 → **136.00 (+0.7 %)**, the clock's tempo. SYNC shows **blue text only** | Syncs to the clock (pass 1: 120 → +7.1 %). SYNC is a filled #266ed6 box |
| SYNC **off**, stopped deck | **Tempo returns to the fader: 135.00, +0.0 %** | Keeps the synced tempo (pass 1 saw +7.1 % stay) |
| SYNC on a playing, phase-locked deck | **Filled #448bf6 box** (hover #6ba6ff) | Filled #266ed6 box |
| SYNC off, playing deck | Keeps 136.00 (+0.7 %) | Same |
| Auto master handover | A master and playing, B synced and playing; stop A → **B becomes MASTER**; the clock stays 136 | Same: B becomes master, clock "112.00 DECK B". **B keeps SYNC lit while it is master** |
| Clock with no deck master | Clock's MASTER box lit #448bf6; it keeps the last master's tempo (136.00). Tempo restored on start: 135.00 from `Status.Master Tempo`. While a deck is master, the clock MASTER box is unlit (#262626, text #939393) | Keeps the last master tempo in-session ("112.00 BPM CLOCK"). Starts from the saved `mx_clock_bpm`, here 120.00, which is saved only with the settings |
| Focus on load | Loading A-D by **context menu** left the focus letter on A | Focus follows the click |

### P2.1 differences

| id | sev | Traktor | Harvesta | evidence | fix hint |
|---|---|---|---|---|---|
| 1.V19 `deck.sync.sync_button` `deck.sync.master_button` | **G** | SYNC has 2 lit states: stopped/tempo-only = text #448bf6 in an unlit box; playing and phase-locked = **filled #448bf6**. MASTER lit = filled #448bf6. Hover lightens to #6ba6ff. **Corrects 1.V4**, which was sampled on a stopped deck | SYNC always a filled #266ed6 box; MASTER **orange #aa5514** | [T sync stopped](traktor-4.4.1/p2/sync-B-no-master.png), [T sync playing](traktor-4.4.1/p2/sync-AB-playing.png), [H](harvesta/p2/sync-AB-playing.png) | Two SYNC states keyed on phase lock; MASTER #448bf6 (`ui_deck.rs` sync row, `widgets.rs` colour tokens) |
| 1.F13 `deck.flux` | F | Auto loop with FLX on, then switched off: continues from the loop (observed once) | Jumps to the flux timeline | [T](traktor-4.4.1/p2/deckA-flux-loop.png), [H](harvesta/p2/deckA-flux-loop.png) | Flux only for momentary actions: hotcue/loop-hotcue hold, held beat jump, REV. Re-check against a hardware loop roll before changing (`transport.rs::start_auto_loop`, `loop_off`; test `flux_resumes_where_the_track_would_have_been`) |
| 1.F14 | F | MOVE mode menu: BeatJump / Loop / Loop In / Loop Out | BeatJump plus LOOP/FINE toggles | screenshot only | Add the 4-mode menu; Loop In / Loop Out move a single loop marker (`ui_deck.rs::adv_move`, `transport.rs`) |
| 1.F15 `sync.tempo_sync` | F | SYNC off on a **stopped** deck: tempo back to the fader position | Keeps the synced tempo | [T](traktor-4.4.1/p2/sync-B-no-master.png) | When sync ends on a stopped deck, restore `tempo` from the fader (`engine.rs` follow_tempo / trim, about :1063-1084) |
| 1.F16 `sync.master_clock` | F | Clock tempo restored on start (135.00, saved on exit) | Starts at the last *saved* `mx_clock_bpm` (120.00), saved only with the other settings. Explains 1.F9 / 2.F4 | `settings.txt:93` | Save the clock on exit and whenever the master changes (`ui_master.rs:81,152`) |
| 1.F17 `sync.auto_handover` | F | Not seen with SYNC lit on the new master (to check) | An auto-assigned master keeps SYNC lit (`engine.rs::update_master` :955); a manual MASTER clears it | [H](harvesta/p2/sync-A-stopped.png) | Check Traktor's rule; probably drop SYNC when a deck becomes master |
| 1.V20 `deck.transport.play` | V | Lit play box #bdf164 with ▶; not lit during a CUE/hotcue hold | ‖ icon on #1e8c28; lit during holds | [T](traktor-4.4.1/p2/deckA-playing.png), [H](harvesta/p2/deckA-playing.png) | ▶ always; #bdf164; light only on real play (`ui_deck.rs::transport_row`) |
| 1.V21 `deck.transport.flux` | V | FLX lit and CUE held are #448bf6 boxes; FLX pulses #3460a3 while flux is engaged | FLUX green; CUE #266ed6; separate FLUX badge in the header | as above | One accent blue #448bf6 for lit transport buttons; flux as FLX pulsing |
| 1.V22 `deck.keylock.button` | V | Key text in the key colour, with a "+n" offset line when shifted | Pink box, no offset line | [T](traktor-4.4.1/p2/deckA-keyshift-up1.png), [T on](traktor-4.4.1/p2/deckA-keylock-on.png) | Refines 1.F4 (`ui_deck.rs::key_control`) |
| 1.F10 (refined) | F | Focus did not move when loading by **context menu** (pass 1: it did move on drag-and-drop) | Focus follows the click | screenshot | Move focus on drag-and-drop loads only |

## P2.2 Mixer and master (Internal mode)

- **Traktor knobs.**
  - Hovering a knob replaces its label with the **value** ("−75 %", "+0 %") and shows − and + marks at the sides.
  - Knobs turn with the wheel (P2.0). A double-click on a knob does *not* reset it; on the tempo fader it does.
- **Traktor kills.** The Traktor 4 mixer shows **no EQ kill buttons**. The LEDs beside the knobs are auto-gain (GAIN), FX on (FLTR) and key lock (KEY).
- **Mixer FX selector (∨FLTR):** Filter, Reverb, Dual Delay, Noise, Time Gater. Harvesta has the same five, in the same order.
- **FX assign** lights in the **colour of its FX unit's mode**: #00d690 green for FX 1 in Pattern Player mode. The headphone cue icon lights #448bf6.
- **Not exercised by ear:** EQ, filter, gain, pan, faders, crossfader curve, main level and limiter.
  - Traktor's knobs need about 770 wheel notches end to end, and this pass ran out of time.
  - Harvesta's mixer was not driven with audio.

| id | sev | Traktor | Harvesta | evidence | fix hint |
|---|---|---|---|---|---|
| 2.V8 `mixer.*` hover | V | Hover: the label becomes the value with −/+ marks | Dark tooltip above the knob ("Gain +3.0 dB"); hover +/− buttons at the knob's corners | [T](traktor-4.4.1/p2/mixer-fx1-cue-B-on.png) | `widgets.rs::value_tip` |
| 2.V9 `mixer.fx_assign` | V | Lit FX assign in the unit's mode colour (green pattern / orange group) | Blue | [T](traktor-4.4.1/p2/mixer-fx1-cue-B-on.png) | `ui_main.rs::strip` |
| 2.F5 `mixer.limiter` | F | Limiter/Boost type is **"Ozone"** with an Enabled checkbox, for Internal and External. Header shows BOOST | "Transparent" type; LIMITER label | [T prefs](traktor-4.4.1/p2/prefs-11-mixer.png) | Rename the type and label (`ui_prefs2.rs` Mixer, `ui_master.rs`); see 2.V7 |
| 2.F6 `setup.layouts.*` | F | Prefs > Mixer > **Mixer Layout** (EQ + Fader / Filter + Key + Gain + Cue + Balance / Crossfader) is **per layout**: Extended = off / on / off | 3 checkboxes, all on, not tied to the layout | [T prefs](traktor-4.4.1/p2/prefs-11-mixer.png) | Store per layout (`layouts.rs`, `app.rs`); the mechanism behind 2.F1 |

## P2.3 FX units

| id | sev | Traktor | Harvesta | evidence | fix hint |
|---|---|---|---|---|---|
| 3.F3 `fx.list` | F | 43 effects: "No effect", Delay … Bouncer, plus Filter 92 and 11 mod-pack effects (WormHole, LaserSlicer, GranuPhase, Bass-o-Matic, PolarWind, EventHorizon, Zzzurp, FlightTest, Strrretch Slow/Fast, DarkMatter) | 31 (`fx.rs::ALL_FX`). Missing: **No effect**, plain **Filter 92**, the mod pack. Names "Beat Masher 2", "Ring Modulator", "BeatSlicer Buffer" | screenshot of the open list | Add "No effect" first (it is how a slot is emptied); add Filter 92; rename; mod pack later |
| 3.F4 `fx.unit_menu` | F | Unit-number menu: **Group / Single / Pattern Player \| Send / Insert / Post Fader \| Save Snapshot / Load Snapshot** | Single, Group, Save Snapshot. Routing only in Prefs; no Load Snapshot (auto-recall instead) | screenshot | `ui_main.rs:104-117`, `fx.rs::FxRouting` |
| 3.F5 `fx.*` defaults | F | Prefs > Effects: FX1 **Pattern Player**, FX2 **Group**; "Restore parameters when switching FX" **off** | Single / Single; restore **on** | [T prefs](traktor-4.4.1/p2/prefs-14-effects.png) | `ui_settings.rs:1287-1403`; Pattern Player is missing (3.F2) |
| 3.F6 `global.panel_switch` | F | **Extended** layout shows **Loop Recorder (left) and Audio Recorder (right)** in the global section (Prefs > Global Settings; per layout). Mixer layout shows FX 1 / FX 2 | Extended shows FX 1 / FX 2 (`global_left=Effect 1`, `global_right=Effect 2`) | [T prefs](traktor-4.4.1/p2/prefs-13-global.png), [T Extended](traktor-4.4.1/p2/recorders-playing.png) | Per-layout global panels (`app.rs` layout table) |
| 3.V8 `fx.single.*` | V | Single mode is about 350 px: "2·" number, D/W knob with **OFF/ON under it**, effect combo, 3 knobs with buttons below (Delay T3: FILTER/FEEDB/RATE and RST/FRZ/FR.R) | D/W, ON, RST and a description line, 3 knobs, FRZ/SPRD | [T](traktor-4.4.1/p2/fx2-single.png), [T group](traktor-4.4.1/p2/global-mixerlayout.png) | `ui_main.rs::fx_panel` |

Not tested: FX on/off and dry/wet by ear (OFF→ON did not toggle on the one try, and knobs need the wheel); snapshot save/load.

## P2.4 Global section

| item | Traktor | Harvesta |
|---|---|---|
| Loop recorder | ● starts recording: ● red, size display fills red. After the size it auto-plays: ▶ blue, blue progress outline. SIZE and DEL are greyed while running. ▶ stops it; DEL (tooltip DELETE/UNDO/REDO) clears it. [rec](traktor-4.4.1/p2/looprec-recording.png), [play](traktor-4.4.1/p2/looprec-playing.png), [cleared](traktor-4.4.1/p2/looprec-after-del.png) | Not exercised: the LR panel needs a panel switch in Extended |
| Audio recorder | ● inert: recording is disabled in the Demo | Not exercised |
| Master clock | No TAP/tick panel in Extended; tempo and AUTO/MASTER behaviour as in P2.1 | `CLOCK_DEFAULT_BPM` 120; TAP in the master panel |

## P2.5 Browser

- **Traktor search** filters live as you type, matching any tag: "drum" found the 3 *Drum State* tracks. × clears it.
- **Sorting:** clicking a header sorts ▲, again ▼. The `#` column keeps each track's original number.
- **Played tracks** get a ✓ after the minimum playtime.
- **Harvesta** search and sort were not driven this pass.

| id | sev | Traktor | Harvesta | evidence | fix hint |
|---|---|---|---|---|---|
| 4.F2 `browser.track_list` | F | **Track** menu: Edit \| Color › \| Load into Track Deck A-D \| Generate Stems \| Set Type To Track / One-Shot Sample / Looped Sample \| Reset Played-State \| Import Cover, Delete Cover \| Relocate, Analyze, Enable/Disable Analysis Lock \| Show Track In Explorer \| Search in Playlists \| Check Consistency \| Delete from Collection \| Append to / Add as Next to Preparation List | Load into Deck A-D, Preview \| Prep items \| Edit…, Color \| Analyze (Async)…, Reset Played State, Restore AutoGain, BPM Lock \| Search in Playlists, Show in Explorer, Relocate…, Import/Delete Cover \| Delete from Collection… \| Select All. Missing: Generate Stems, Set Type, Analysis Lock, Check Consistency. Order and names differ | [T](traktor-4.4.1/p2/ctx-track.png), [H](harvesta/p2/ctx-track.png) | Traktor order, names and separators; extras behind them (`ui_browser.rs::track_menu` :1559) |
| 4.F3 `browser.tree.*` | F | **Collection** menu: Save Collection, Check Consistency, Import Music Folders, Import Traktor Pak, Import another Collection, Export the Collection, Save as Webpage, Reset Played-State, Analyze, Enable/Disable Analysis Lock, Select All, Clear Collection. **Playlist** menu: Rename, Duplicate, Consolidate, Remove Duplicates from Playlist, Export Playlist (m3u), Save as Webpage, Clear, Delete, Select as Preparation List, Reset Played-State, Analyze, Select All | Collection: 10 items, no Traktor Pak / Analysis Lock / Select All, plus Import Playlist; Save Collection third. Playlist: starts with Select as Preparation List; "Consolidate", "Remove Duplicates"; extra Restore AutoGain | screenshots | `ui_browser.rs::tree_menu` :921, :990 |
| 4.F4 `browser.columns` | F | Header right-click: a checklist of 31 columns in **alphabetical** order (#, Analyzed, Artist, BPM, Bitrate, Catalog No., Color, Comment, Comment 2, Cover Art, File Name, File Path, Genre, Icons, Import Date, Key, Key Text, Label, Last Played, Lyrics, Mix, Play Count, Preview, Producer, Rating, Release, Release Date, Remixer, Time, Title, Track) | "Columns" list in `ALL_COLS` order. Missing: #, Analyzed, File Path, Lyrics, Preview. Extra: Gain, Default Columns | screenshot | Alphabetical, Traktor's names (`library.rs::ALL_COLS` :765, `ui_browser.rs::column_menu` :1534) |
| 4.F5 `browser.*` defaults | F | Prefs > Browser Details: **inline editing on**; font "Traktor" **14**; row **40 px**; **Preview Player off, Cover Art off, Track Info off**; Favorites and status bar on; Key Reference Master Deck / Deck Focus; Beatport results 100 | Inline editing off; font 12; row 16; preview, cover and track info **on** | [T prefs](traktor-4.4.1/p2/prefs-19-browser.png) | Defaults in `collection.rs` / `ui_settings.rs:1050`. With these, pass 1's 4.V2 (cover pane) and 4.V7 (preview block) vanish by default |

Not tested: the preview player (it is hidden by default in Traktor), drag-to-deck (done in pass 1), track editing, ratings (left alone so the demo collection was not edited), and the Preparation list.

## P2.6 Layouts, 2 and 4 decks

- [Browser](traktor-4.4.1/p2/layout-browser-top.png): 2 **Micro** decks (title, ▶, stripe, time, BPM, letter); no global section, no mixer. Harvesta matches.
- [Parallel](traktor-4.4.1/p2/layout-parallel-top.png): 2 full-width waveforms (A over B), then 2 decks without their own waveform, the full mixer and the crossfader; **no global section**.
- [Preparation](traktor-4.4.1/p2/layout-preparation-top.png): **1 Full deck** across the full width, transport centred; no mixer, no global section.
- [2 decks](traktor-4.4.1/p2/extended-2decks.png): Prefs > Decks Layout > Decks **1 Deck / 2 Decks / 4 Decks** for the current layout. Layout Manager shows each layout's **Type** (Essential 2Deck, Extended 4Deck, Browser 2Deck, Mixer 2Deck, Parallel 2Deck, Preparation 1Deck). The setting was restored to 4 Decks.

| id | sev | Traktor | Harvesta | fix hint |
|---|---|---|---|---|
| 5.F2 `setup.layouts.parallel` | F | No global section | Shows the global section (`shows_fx`) | `app.rs:51` |
| 5.F3 `setup.layouts.preparation` | F | One **Full** deck | One **Advanced** deck | `ui_deck.rs::default_sizes` (B5 item 1 already says Full) |
| 5.F4 `setup.layouts.decks` | F | Deck count 1/2/4 per layout; Layout Manager has a Type column | 4 decks only in Extended, via `four_decks` / "Show Deck C & D" | Per-layout deck count (`layouts.rs`, `app.rs`, `ui_prefs2.rs` Layout Manager) |

Not tested: fullscreen (its button is under the overlay panel), and Harvesta's own layouts with this build (pass 1 covers Extended and Mixer).

## P2.7 Preferences

Traktor's 23 pages were captured in [`prefs-*.png`](traktor-4.4.1/p2/); Remix Decks, Streaming, Broadcasting and Controller Manager were not captured. Harvesta has the same 23 page names, except "Maximizer" for "Ozone Maximizer".

- **Pages with no Harvesta content:** External Sync, Timecode Setup, Remix Decks, Streaming and Broadcasting have no code; they show "not part of Harvesta PRO v0.1".
- **Defaults:** the Traktor values are this install's saved ones.

| id | sev | page | Traktor | Harvesta | fix hint |
|---|---|---|---|---|---|
| 6.F1 | F | Loading | **Loading only into stopped deck OFF**; **Initially cue to load marker ON**; **Activate fade in/out markers ON**; Loading to Deck (Load as Stem / Load as Track) | Only-stopped **ON** (`loading_only_stopped: true`, app.rs:1021); cue-to-load off; fade markers off; no Loading to Deck section | `app.rs` Settings::default |
| 6.F2 | F | Transport | Auto Master: "Remix Decks can be Tempo Master" on, "**Only On Air Decks** can be Tempo Master" **off**; Mouse Control **Snap** | On-Air **on** (engine.rs:~777); no Remix option; Mouse Control **Vinyl** (a click in the waveform stops the deck like a hand on a record) | `engine.rs`, `ui_settings.rs:759-871` |
| 6.F3 | F | Decks Layout | Deck Flavor per deck; Decks 1/2/4; Color Mode **Ultraviolet / Infrared / X-Ray / Spectrum** (Spectrum = `ColorMode 3`, answers pass 1 §6); **Show Minute Markers off**; **Overview Stripe**: Cue Point / Grid Marker Visibility "Always" | One flavor box; C&D checkbox; Spectrum only; minute markers **on**; no Overview Stripe section | `ui_settings.rs:873-952` |
| 6.F4 | F | Track Decks | Header defaults Title \| Remaining Time \| **Stable BPM** / Artist \| **Total Time** \| **Stable Tempo** / **Release** \| **Label** \| **Off** | Title \| Remaining \| BPM / Artist \| Elapsed \| Tempo / Album \| Resulting Key \| Base Tempo; the field list has no Stable BPM / Stable Tempo; "Album" for Release, "Nothing" for Off | `ui_deck.rs::HEADER_FIELDS` :124, `DEFAULT_HEADER` :184; matches 1.V2 |
| 6.F5 | F | Audio Setup | Sample Rate 48000; **Buffer Size slider** (512 = 10.7 ms) | Device rate; buffer read-only "Set by the sound card"; extra Driver and Channels | `ui_settings.rs:418-642` |
| 6.F6 | F | Mixer | EQ **Z ISO**, Filter Z, "Match to connected NI hardware mixers"; Auto Crossfade **4.0 s**; Smooth/Sharp | EQ Classic (saved `eq=classic`); no Match option; auto-fade 6 s saved (code 3 s) | `ui_prefs2.rs:16-183` |
| 6.F7 | F | Mix Recorder | Source **Internal / External** plus External Input; Directory `…\Music\Traktor\Recordings`; **Split file at size 650 MB** (combo) | Internal only; empty directory (the app folder); split slider, default 2048 MB | `ui_settings.rs:1017` |
| 6.F8 | F | Loop Recorder | Rec. Latency **10 ms**; LoopDecay **10 %** | Latency disabled; LoopDecay **100 %** | `ui_prefs2.rs:330` |
| 6.F9 | F | File Management | Determine track-time **off**; **Analyze new imported tracks on**; Save loops and samples **on**; **Write all tags to files**; Sample Dir, Remix Sets Dir | track-time on; analyze-on-import off; save loops disabled; **Do not write any tags**; no Sample / Remix dirs | `ui_settings.rs:1099` |
| 6.F10 | F | Analyze Options | BPM Range **Automatic**; Key **Open Key** for display and tags; Stem Files Location | Standard 85-170; Musical; no stems | `ui_settings.rs:1209` |
| 6.F11 | F | Input Routing / External Sync / Timecode | L(Mono)/R pairs per input; LINK / EXT and MIDI Clock; Timecode scopes and tracking | Disabled stubs; External Sync and Timecode missing (`master.link` already "missing") | Low priority for the DB2 + X1 gig |

**Matching pages** (structure and defaults): Output Routing (plus Harvesta extras), Ozone Maximizer (Boost 3.0 dB, preset; Harvesta adds a meter), Global Settings Miscellaneous, Browser Details structure, Track Decks Miscellaneous (warning 30 s, playmarker 50, Stripe View Fit Track, zoom −0.75).

## P2.8 States: hover, pressed, lit

Hover on Traktor buttons lightens the box (#373737, pass 1); a lit blue box hovers to #6ba6ff. Tooltips are 2-line boxes: an uppercase title, then a sentence ("CUE / During playback, it stops to the current Cue Point…", "LOOP CONTROL / Sets Auto Loops…", "LOW KNOB / Adjusts the low frequencies…").

Lit colours measured from PrintWindow captures:

| control | Traktor | Harvesta |
|---|---|---|
| Play (playing) | #bdf164, ▶ | #1e8c28, ‖ |
| MASTER (deck) | #448bf6 fill | #aa5514 fill |
| SYNC | text #448bf6 (stopped) / fill #448bf6 (phase-locked) | fill #266ed6 |
| CUE held, CUP pressed, FLX, REV held | #448bf6 fill (FLX engaged pulses #3460a3) | CUE #266ed6, FLUX green |
| Loop size active, loop button | #bdf164 | ACTIVE #288246 (1.V11) |
| FX assign (FX 1 in Pattern Player mode) | #00d690 | blue |
| Headphone cue | icon #448bf6 | KEY/CUE blue boxes |
| Loop recorder ● / ▶ | red / #448bf6 | not compared |

| id | sev | Traktor | Harvesta | fix hint |
|---|---|---|---|---|
| 7.V1 | V | Tooltip: uppercase title, then a description | egui hover text | `widgets.rs` tooltip helper |
| 7.V2 | V | One accent blue #448bf6 and one lime #bdf164 for every lit state | Several blues (#266ed6, #263e68), green, orange | Colour tokens in `widgets.rs`; see 1.V19-1.V21 |

## P2.9 Pass-2-wide findings (gig-critical)

| id | sev | finding | evidence | fix hint |
|---|---|---|---|---|
| P2.G1 | **G** | **The release exe needs a MinGW runtime DLL on PATH.** It is a GNU-toolchain build. From this session's environment, where `~/.cargo/bin` (which holds a `libwinpthread-1.dll`) comes before WinLibs: <br>• `open_application` and `Start-Process` failed with **0xC0000139** (entry point not found); <br>• with only System32 on PATH it failed with **0xC0000135** (DLL not found); <br>• it started only with WinLibs `mingw64\bin` first on PATH. <br>A gig PC or shortcut with a different PATH may not start Harvesta | exit codes in this pass | Link the runtime statically (`-C target-feature=+crt-static`, static winpthread), or build with MSVC; add a "starts from a clean PATH" check to the release steps (`.cargo/config.toml`, build scripts) |
| P2.G2 | **G** | **No retry after a failed first open.** Harvesta started while Traktor held the device in exclusive mode. It logged `open_failed` (0x8889000A, device in use) and stayed **NO AUDIO** until it was restarted, more than 90 min later, although the device was free from 22:56. The same would happen if the audio interface (the DB2's or another) were unplugged or busy at launch | `health-20261104-213015.jsonl` | Retry a failed initial open with backoff, as for a lost device (`audio.rs::Supervisor::open` :667-683; `retry_at` is only set when `lost` is set) |
| P2.G3 | **G** | **Slow recovery after device loss.** When Traktor took the device at 23:11:32, Harvesta logged `device_lost`, then `reopen_failed` "Cannot change thread mode after it is set" (RPC_E_CHANGED_MODE) on tries 1-3. It reopened only at 23:12:11, **39 s and 15 tries later**. Expected while another app holds the device exclusively; the COM-apartment error suggests the reopen thread's COM initialisation conflicts with cpal's | `health-20261104-230208.jsonl` | Reopen on a fresh thread (or one initialised MTA); cap the backoff at a few seconds while the device is present (`audio.rs` :817-884) |

## P2.10 Counts and what is left

New this pass:

- **G: 4** (1.V19, P2.G1, P2.G2, P2.G3)
- **F: 30**:
  - deck: 1.F13-1.F17, plus 1.F10 refined;
  - mixer: 2.F5, 2.F6;
  - FX: 3.F3-3.F6;
  - browser: 4.F2-4.F5;
  - layouts: 5.F2-5.F4;
  - preferences: 6.F1-6.F11.
- **V: 8**: 1.V20-1.V22, 2.V8, 2.V9, 3.V8, 7.V1, 7.V2, and the 1.V4 correction (counted under 1.V19).

Still untested, for a pass 3. Needed first: Traktor's audio on a second device (or full version), Harvesta SETTINGS reachable (overlay closed), and knobs driven by wheel or MIDI:

- **EQ, filter, gain, pan and crossfader curve by measurement.** In Traktor, record the master output with the audio recorder; the full version is needed for that.
- **Key lock** pitch at ±8 % tempo, by loopback spectral centroid.
- **Harvesta:** beat jump timing, manual-loop quantize, loop move.
- **Harvesta:** loop and audio recorders; master clock TAP/tick.
- **Harvesta:** browser search, sort, preview player, ratings, Preparation list.
- **Both apps:** fullscreen; FX on/off and dry/wet audio; snapshots.
