# Pattern Deck, Large size: UI elements to borrow (read-only study, 24 Nov 2026)

Scope: the LARGE size of the Pattern Deck (HV-158): two stacked deck slots, panel content 610 wide, about 500 high, dark theme. The user wants to borrow proven elements instead of inventing new ones. Functional facts are in `patterndeck-study-2026-11-24.md` and are not repeated. Requirements are in `patterndeck-requirements-2026-11-24.md`. Visual language is the approved Loop Deck canvas (`loopdeck-layout-approved-2026-11-24.md`, `loopdeck-canvas/ExtraLarge.dc.html`).

Facts only. No keep or cut verdicts except where an element clearly does not fit. Licences are given as declared and carry no advice.

Evidence marks: **source** = read in source code (file:line). **manual** = official manual (read in the earlier study, not re-read today). **in-house capture** = a Harvesta capture of Traktor, one state only. **search** = search result, not verified.

## 0. Loop Deck language to reuse (read in the canvas file)

| Element | Value |
|---|---|
| Deck width / padding | 634 / 6, so panel content 610 |
| Colours | deck #181818, panel #121212, lane background #0c0c0c, buttons #262626, text #afafaf, muted text #8a8a8a, active blue #448bf6, playhead white 2 wide |
| Top strip | height 24: SYNC, MASTER (60 x 19 style), FX1, FX2 (height 20), length buttons 22 x 18 (4 / 8 / 16 / 32), deck letter 22 px |
| Panel header | height 16, text 10 px, S M L buttons 20 x 13 |
| Ruler | height 16, one cell per beat, bar starts taller and brighter |
| Dials | 20 px, blue ring for volume, orange ring for edit values |

## 1. Inventory per tool

### 1.1 io-808 (web TR-808). Declared licence: MIT. All entries: source.

Component styles are in StyleX. Whole app is 1400 x 800 (`layouts/app/index.js:37-39`), step area 901 x 162 at left 321, top 115 (`layouts/bottomSection/index.js:168-177`).

| Element | What it does | How it looks | Reference |
|---|---|---|---|
| Step button row | 16 buttons; shows the SELECTED instrument's steps. One row only | each wrapper 46.9375 wide, button 46.9375 x 87, radius 4, padding 5, a light centred at the top. Space-between in 901 wide, so gap about 10 | bottomSection/index.js:210-224; stepButton/index.js:18-25 |
| Step number | small number above each button | row height 18, colour #f6edc6, 13 px bold | bottomSection/index.js:216-220, 225-227 |
| Rhythm label | big number below (1-12, 1-4) | row 47 high, margin-top 10, colour #232425, 27 px | bottomSection/index.js:228-236 |
| Grouping in fours | four colour tones | steps 1-4 red #d03933, 5-8 orange #e98e2f, 9-12 yellow #dfd442, 13-16 off-white #e9e8e7 | bottomSection/index.js:24-41; variables.stylex.js:9-13 |
| Step light | round lamp | outer 18 px, rgba(0,0,0,0.4); inner dot inset 4 (10 px); off #570000, on #FE0000; fades in 0.1 s | light/index.js:6-39; variables.stylex.js:7-8, 31 |
| Current step | while playing, the light at the current step is INVERTED: a lit step goes dark, a dark step lights | rule in the selector | selectors/stepButton.js:81-91 |
| Same 16 buttons as selectors | the 16 buttons also pick the pattern (1-12 basic, 13-16 intro/fill) in other modes | stopped: the chosen pattern's button blinks; blink toggles every 750 ms | stepButton.js:104-129; sequencer.js:111-117 |
| Queued fill | fill scheduled: its button lit steady, in other state blinking | see selector | stepButton.js:111-124 |
| Fill trigger | one button toggles "fill scheduled"; at the next bar line the fill pattern plays once, then back | button 57.75 x 57.75, colour #eab210, label "TAP", caption "FILL IN TRIGGER" | bottomSection/index.js:126-135, 486-529; reducers/index.js:83-92, 316-321 |
| Auto fill | rotary with positions Manual / 16 / 12 / 8 / 4 / 2 measures; a fill every N measures | control 151 x 151, knob 76, dot guides, "MEASURES" and "AUTO FILL IN" labels | autoFillInKnob/index.js:13-20, 75-82, 88-134; store-constants.js:27; reducers/index.js:66-69, 99-101 |
| Variation switches | A / AB / B (80 x 30) and I/F A / B (65 x 30), slide switch with a 22 px silver handle, dark #181b1a track | sliding handle | basicVariationSwitch/index.js:18-70; IFVariationSwtich/index.js:9-60 |
| Part lights | "1st PART" and "2nd PART" lamps, one lit | two 18 px lamps with 13 px labels, panel 129 x 97 | partLights/index.js:10-50; bottomSection/index.js:321-325 |
| Instrument selector | 12-way rotary picks which instrument's steps the row shows | 151 x 151, knob 76; two-letter labels (BD, SD, CH ...) in 27 wide chips #f6edc6 on #232425 | instrumentSelectorKnob/index.js:26-55, 69-101 |
| Instrument knobs | level, tone, decay per instrument | wrapper 65 x 65, knob 39 x 39, 8 px dark border, 11 guide ticks; level knob #ff5a00, other knobs #C8D4C8; label 13 px grey | drumKnob/index.js:25-80 |
| Instrument column | one column per instrument | 89 x 355, 1 px separators 345 high | topRightSection/index.js:67-75 |
| Start / Stop | one button, START over STOP labels | 134.4 x 57.75, #eab210 | bottomSection/index.js:122-125, 443-476 |

Not found in io-808 source: a swing control, a mute button per instrument, a choke indicator, a record switch, user sample loading (synth is generated: `synth/drumModules`).

### 1.2 Hydrogen, pattern editor only. Declared licence: GPL v2. All entries: source.

| Element | What it does | How it looks | Reference |
|---|---|---|---|
| Drum grid | one row per instrument, columns are time | default grid height 21 px per row, width 3 px per tick; 48 ticks per quarter (so a sixteenth = 12 ticks = 36 px) | Preferences.cpp:163-164; Globals.h:59; DrumPatternEditor.cpp:55 |
| Left margin | space before the first column | 42 px (sidebar 32 + 10) | PatternEditor.h:65-68 |
| Row colours | selected row, alternate rows, empty background | rows alternate; selected row filled in its own colour; dotted 1 px horizontal separators; default theme is LIGHT grey (165,166,160), alternate (133,134,129), selected (194,195,187) | DrumPatternEditor.cpp:250-259, 295-300; Theme.cpp:45-47 |
| Vertical lines | 5 strengths: beat, 1/8, 1/16, ... | grey values 55, 75, 95, 105, 115, drawn in passes; finer resolution adds lighter lines | PatternEditor.cpp:3228-3358; Theme.cpp:57-61 |
| Grid resolution | combo: 1/4, 1/8, 1/16, 1/32, 1/64, triplets, off | toolbar combo, items "1/16 - sixteenth" | PatternEditorPanel.cpp:393-422 |
| Toolbar | hear-new-notes, quantise, pattern size N/M, resolution | height 28 | PatternEditorPanel.h:147; .cpp:308-429 |
| Note | a toggled cell is a dot | 8 x 8 ellipse, black outline, drawn at x-4, y-3; colour from velocity (we will not use) | PatternEditor.cpp:3422-3426, 3520 |
| Background note | notes of OTHER patterns shown as dotted outline, hatched fill (Qt Dense4) | style "Background" | PatternEditor.cpp:2917-2922, 2937-2952 |
| Muted lane note | notes that will not play get a ring in the mute colour, slightly toned down | "NoPlayback" | PatternEditor.cpp:2985-3004, 3437-3440 |
| Hover | the cell under the pointer shows a preview note | hovered note drawn lighter or darker | DrumPatternEditor.cpp:324-331; PatternEditor.cpp:3009-3025 |
| Ruler | beat numbers, ticks, playhead | height 25; a number every beat (1, 2, 3 ...); beat tick from height-13 to height-1; fine ticks from height-6 | PatternEditorRuler.cpp:65, 324-346 |
| Playhead | marker in the ruler plus a vertical line through the grid | triangle marker 11 wide, shaft line from y 8; a second, lighter one follows the hover | Skin.h:59, 92-94; PatternEditorRuler.cpp:410-433; PatternEditor.cpp:1000-1009 |
| Inactive area | part of the grid beyond the current pattern length | different background and darker lines | DrumPatternEditor.cpp:244-248, 289-292; PatternEditorRuler.cpp:311-316 |
| Instrument list (sidebar) | name, type label, mute, solo | width 301; mute and solo 18 wide, full row height; type label 100; rows follow the grid height | PatternEditorSidebar.h:134-135, 234; .cpp:602-621, 1057-1064 |
| Mute / solo colours | checked state | mute (170,29,29) red, solo (219,177,50) yellow | Theme.cpp:106-108; Sidebar.cpp:1029-1032 |
| Click behaviour | add and remove notes, lasso selection, move | handled in a generic base class (`Editor::Base`); not traced to the toggle itself | PatternEditor.cpp:943-970 (press guard only) |
| Velocity / properties ruler | per-note editing strip, 100 high | not used here | NotePropertiesRuler.h:92 |

Note: the Hydrogen default theme is light. Dark values would be our own; the structure (5 line strengths, dotted rows, background-note style) is what transfers.

### 1.3 Traktor Pro 4 Pattern Player (in-house capture, one state only)

Sources: MECHANICS.md "Pattern Player (rc.41)" (lines 250-271; that is Harvesta's own reading of the manual), review.md 3.F2 and 3.V6, the screenshot `traktor-4.4.1/03-global/global-section-fx-mixerlayout.png` and `p2/prefs-14-effects.png`. No Traktor sitting has been done.

The screenshot is 3840 x 86; I saw it downscaled to 2000 x 45, so all sizes below are estimates, multiplied by 1.92.

| Element | What it shows | Measured from the picture (estimate) | Source |
|---|---|---|---|
| Unit header | "FX" panel button at the far left edge, unit number "1" in green (#00d690 reported) with a menu glyph | number at about x 40-60 of 3840 | capture; review 3.V6 |
| VOL knob | round knob, label VOL, green ring, at the place of D/W | about 34 px across; PLAY button below it, about 30 x 15 | capture; MECHANICS:257 |
| Kit selector | drop-down "808 Kit" | about 115 x 25 at x 120-235 | capture |
| Step grid | 2 rows x 8 steps = 16 steps, dark green cells; in column 1 one cell is orange (top row) and one bright green (bottom row); the meaning of the two bright cells is not captured | grid about 115 x 40, cells about 14 x 17 with about 2 gap, no group spacing visible | capture; review 3.F2 |
| Sound / pattern knob | label "KICK P1" (sound name and pattern number), with PREV under it | knob about 34 px, at x 265 | capture; MECHANICS:257 |
| PITCH, DECAY knobs | knobs; PITCH has a green ring, others the same style; NEXT under PITCH, DUCK under DECAY | knobs about 34 px, about 50 px pitch between columns | capture |
| Whole panel | sits left in the 81 px global section, flush to the left edge | about 395 px wide, 86 high | capture; review 3.V5 |
| Set-up | Preferences > Effects > FX Panel Mode: FX1 combo "Pattern Player", FX2 "Group" | combo about 110 x 14 in a 491-wide dialog | `p2/prefs-14-effects.png` |
| Behaviour already in Harvesta | step click toggles, edits kept per sound and pattern; Play restarts on the nearest beat | see MECHANICS:268, 260 | MECHANICS |

What a Traktor sitting would still need to capture: the full-resolution panel at 100 %; each state of a step cell (off, on, current step, edited, hover); which of the two bright cells is the play marker; the muted or stopped look; the kit drop-down open; long sound and pattern names; the panel when Pattern Player is on FX3 or FX4; the grid tooltip and the PREV/NEXT feedback; a measured px table in the app's own units.

### 1.4 Hardware and other sequencers (official manual unless marked)

| Tool | Elements | Mark |
|---|---|---|
| Roland TR-6S | TR-REC: 16 step pads show the chosen instrument's steps; INST REC records live pad hits; per-instrument level fader, tune, decay, mute (muted fader unlit), shuffle amount; FILL IN TRIG (manual) and Auto Fill In (every N measures); chosen pattern blinks and switches when playback returns to step 1 | manual (TR-8S panel not read separately) |
| Pioneer DJS-1000 | 16 step keys in track colour show the selected track's sequence; bar keys choose which 16 steps; pattern-switching mode lights all 16 step keys; switching obeys PATTERN QUANTIZE | manual |
| Novation Circuit / Rhythm | 4 x 8 RGB grid; drum hits entered on dim blue pads, bright blue when set, pink if flipped; Step Page button 1-16 / 17-32; Row 1 pads as track mutes (model unclear); hold a step and tap a sample pad to set its sample | search, not verified |
| Teenage Engineering PO-12 | 16 keys, meaning changes with the held button; write mode; hold bpm + knob A for swing; 16 punch-in effects | page, read in the earlier study |
| Korg Volca Beats | 16 step buttons with LEDs; FUNC + 1-10 selects a part; MUTE then step button mutes a part; Step Jump plays only the pressed step; PART LEVEL knob | search today (a manual PDF listing), page in the study; the MUTE mapping of the Beats is not verified (a Volca Sample text mixed in) |

## 2. What to borrow, Large size

Where two tools differ both are shown. "Change" = what has to change for 610 x 500 dark.

| Part | Best existing element | How it works there | What has to change |
|---|---|---|---|
| Lane list | Hydrogen sidebar rows (name, mute 18 wide, rows equal to grid rows). io-808 column of knobs per instrument (89 wide) | Hydrogen: one row per instrument, tied to grid row height. io-808: a column per instrument, steps shown for one at a time | Hydrogen row design fits layout A; io-808 columns do not fit 8 in 610. Lane list 200 wide, rows 44 |
| 8 x 16 step grid | Hydrogen drum grid (row per instrument, 5 line strengths, dotted row lines). Roland, DJS-1000, Volca: 16 step keys for the chosen instrument only | Hydrogen shows all instruments at once; the hardware shows one | Cell 23 x 44 instead of an 8 px dot; fills with colour (on/off only); no velocity |
| Selected-instrument step row | io-808 row of 16 big buttons in four colour groups with step numbers; the hardware step keys (TR-6S, DJS-1000) | One row, shows the selected instrument; the 16 buttons are also the pattern selector in other modes | Buttons 34 x 84 instead of 46.9 x 87; instrument chosen by clicking a lane row, not a 12-way rotary |
| Beat ruler and playhead | Hydrogen ruler (number per beat, tall beat tick, short fine ticks, playhead marker 11 wide + shaft line through the grid). Loop Deck ruler (16 high, white 2 px playhead) | Both: numbers per beat | Use the Loop Deck ruler (already approved): 1 2 3 4 per bar over 16 steps; keep the single shared white playhead |
| Page 1 / 2 switch | io-808 part lights ("1st PART", "2nd PART"); Circuit Step Page button (1-16 / 17-32); DJS-1000 bar keys | lamps show the playing part; Circuit has one button that flips | Two buttons "1-16" and "17-32" in the Loop Deck length-button style (22 x 18), the playing page marked with a blue underline; shown only when length is 32 |
| Pattern selector with queued state | io-808: selected pattern button blinks (750 ms), scheduled fill steady. Roland TR-6S: chosen pad blinks until the bar line. DJS-1000: 16 step keys lit, PATTERN QUANTIZE | blink until the change happens | 8 buttons 1-8, 26 x 20, playing one blue fill, queued one blinking blue outline; blink 750 ms as io-808 |
| FILL and auto fill | io-808: one trigger button (57.75 square) toggling "fill next bar", plus rotary Manual/16/12/8/4/2. Roland: FILL IN TRIG, Auto Fill In | trigger arms the fill for the next bar, then it clears itself | FILL = one 40 x 20 button (lit while armed, lit steady while the fill plays); auto fill = a row of buttons OFF 2 4 8 16, 22 x 18, the same element as the Loop length buttons |
| Fill-only step marking | Hydrogen "background note" style (dotted outline, hatched fill) is its way to show notes that belong elsewhere. io-808 and the hardware use a separate fill pattern, not marks | style difference between normal and not-played-now notes | A fill-only step: dotted outline plus hatch in the lane colour; shown on all the time while editing. A fill mode switch (EDIT: pattern / fill) as in Elektron FILL condition (search) is an alternative to show them both; not read in a product panel |
| Swing | Roland: shuffle amount; PO-12: hold bpm + knob A. No visible swing control found in io-808 | amount knob | One dial 20 px, orange ring, in the control row, labelled SWING, value tooltip in percent |
| Record switch | Roland INST REC; PO-12 write mode; Loop Deck REC (icon button) | latch | REC icon button as in the Loop Deck, red when armed |
| Lane volume, mute, tune, decay | Roland per-instrument level, tune, decay, mute (mute dims the fader). io-808 drum knob (39 px, level knob orange, others sage). Hydrogen mute 18 wide, red when on | knobs plus a mute | Loop Deck dials 20 px; VOL blue ring, TUNE and DECAY orange ring (Loop Deck convention); mute button 18 x 14, text M; muted lane dims to about 40 % (Hydrogen ring style is an option) |
| Sample picker | Traktor Pattern Player: "808 Kit" drop-down plus PREV / NEXT and a name | one chooser for the kit; name shown | One button per lane showing the sample name (ellipsis) that opens a list; the first entry set is the 808 kit. In-house capture shows kit-level, not lane-level, picking; there is no lane picker to copy |
| Choke indication | none found: not in io-808 source, not in the Traktor capture | - | New element needed: a small link mark between the closed and open hat rows (a 6 x 12 bracket) or a "C" lamp on the open hat; this is the one part with nothing to borrow |
| Live-hit pads | DJS-1000 / Roland pads; io-808 step buttons used as pads in Manual Play mode | pad lights while hit | Footer row of 8 pads 70 x 40, one per lane, lane colour; shows the SHIFT hits of the X1; clickable with the mouse |
| FX buttons | Loop Deck canvas FX1 / FX2 (off / partial "FX1 2/5" / on) | already approved | Reuse as is, in the top strip; per lane two 16 x 14 buttons only in layout A if the left column has room |

## 3. Two LARGE layouts (610 x 500)

Common top (both): top strip 24 (SYNC, MASTER, FX1, FX2, status text, length 16 / 32, deck letter), gap 4, panel header 16 ("PATTERN DECK A", size buttons), control row 28: pattern selector 8 x 26 = 208 + 6 gaps, FILL 40, auto fill (OFF 2 4 8 16 = 5 x 22 = 110), page 1-16 / 17-32 (2 x 40), SWING dial 20, REC 22. Region sizes below add to 500 in height and 610 in width.

### 3a. Full 8 x 16 grid (Hydrogen style)

| Region | Height | Width |
|---|---|---|
| Top strip | 24 | 610 |
| gap | 4 | |
| Panel header | 16 | 610 |
| Control row | 28 | 610 |
| Ruler (left gap 208, beats 1-4 over 16 steps) | 14 | 208 + 402 |
| 8 lane rows | 8 x 44 = 352 | left column 200 + gap 8 + grid 402 = 610 |
| gap | 4 | |
| Live-hit pads, 8 x 70 + 7 x 7 | 40 | 609 |
| Status / hint line (sample, page, queued pattern) | 18 | 610 |
| Total | 24 + 4 + 16 + 28 + 14 + 352 + 4 + 40 + 18 = 500 | |

Lane column (200 x 44): line 1 colour chip 12, sample button flexible about 90, M 18; line 2 three 20 px dials VOL, TUNE, DECAY, choke mark, FX1 / FX2 16 x 14. Grid 402 wide: 16 cells 23 wide, 1 px gap inside groups, 7 px between groups of four (368 + 12 + 21 = 401).

Better for a DJ mid-set: see the whole pattern at once; spot which lane is busy; mute and edit any lane without selecting first; the fill-only steps show in context. Worse: small cells (23 x 44) are harder to hit with a mouse or touch; the left column is dense (three dials, sample, mute per row); little room for step numbers.

### 3b. Selected-instrument row plus lane list (TR-808 / io-808 style)

| Region | Height | Width |
|---|---|---|
| Top strip | 24 | 610 |
| gap | 4 | |
| Panel header | 16 | 610 |
| Control row | 28 | 610 |
| Ruler over the big row | 14 | 610 |
| Selected-instrument step row, 16 cells 34 wide, 2 inside gaps, 10 between groups (544 + 24 + 30 = 598, 6 margin each side) | 84 | 610 |
| gap | 6 | |
| 8 lane rows (colour chip, sample button, M, VOL TUNE DECAY dials, 16-dot mini strip 100 wide, FX1 FX2) | 8 x 32 = 256 | 610 |
| gap | 4 | |
| Live-hit pads | 40 | 609 |
| Status line (selected lane name, queued pattern) | 24 | 610 |
| Total | 24 + 4 + 16 + 28 + 14 + 84 + 6 + 256 + 4 + 40 + 24 = 500 | |

Selected lane is chosen by clicking its lane row; its colour tints the big row (the io-808 four-tone groups of four can be kept as step-group tints or replaced by the lane colour).

Better for a DJ mid-set: big, easy targets (34 x 84, io-808 sizing); quick one-lane edits; the lane list with mini strips still shows the whole pattern at a glance. Worse: only one lane is edited at a time, so a change needs a lane click first; fill-only steps of other lanes are visible only in the mini strips (100 px for 16 steps, about 6 px per step); more elements to keep in sync.

## 4. Step-cell details worth copying

| Detail | io-808 | Hydrogen | Loop Deck / our fit |
|---|---|---|---|
| Cell size | 46.9 x 87 | row 21, dot 8 x 8, sixteenth 36 px wide | A: 23 x 44. B: 34 x 84 |
| Spacing | about 10 px between buttons (space-between) | continuous grid, lines only | 1 px inside a group, 7 px (A) or 10 px (B) between groups of four |
| Grouping in fours | four tones red, orange, yellow, off-white by group | line strength: beat line strongest, then lighter lines | group gap as above, plus a brighter vertical line at each beat, same as the Loop Deck ruler cells |
| Off | lamp #570000 | empty cell, dotted row line | #1c1c1c cell on the #0c0c0c lane |
| On | lamp #FE0000 | filled 8 px dot | lane colour, full |
| Fill-only | not present | "background" style: dotted outline and hatch (for other patterns) | dotted outline plus hatch in the lane colour |
| Current step | the lamp inverts (on goes off, off goes on) | playhead line through the grid | white playhead 2 px (Loop Deck); optional: invert the cell at the playhead, as io-808 |
| Muted lane | not present | ring in the mute colour, toned down | whole row about 40 % |
| Selected / hover | not present | selected row lighter; hover preview note | hover: cell border #448bf6 |

## 5. Not verified, and anything odd

- Part C is thin: today I fetched no vendor page successfully (a PO-12 page returned 404 and I did not retry). The Roland, DJS-1000 and PO-12 facts come from the earlier study's manual reads and are not re-read; the TR-8S panel was not read at all. Novation Circuit and Volca Beats entries are search results (snippets and listings), not verified; the Volca MUTE mapping was mixed with a Volca Sample text.
- No on-screen pixel sizes were obtained for any hardware product; their panels have no pixel sizes by nature, so only layout ideas can be borrowed.
- Traktor: one state only; sizes are estimated from a downscaled 2000 px view of a 3840 px picture. No Traktor sitting has been done (what it needs is in section 1.3).
- io-808: no swing control, mute, choke, record or sample picker found in the UI code. Hydrogen: the click-to-toggle code sits in a base class that I did not read; the choke idea (hat groups) exists in neither UI as read.
- Hydrogen's pattern editor is large (see file sizes); I read the grid, ruler, sidebar and note drawing, not the rest. Its default colour theme is light, so the colours listed do not match a dark panel.
- Odd: in io-808 the same 16 step buttons serve as pattern selector, step editor and fill selector depending on mode, and the current step INVERTS the lamp. This means a lit current step looks dark, which could confuse a viewer.
- `AGENTS.md` in the Hydrogen clone was not opened; nothing in either clone was run, built or installed.
- Layout px sums were checked arithmetically (heights and widths above); they were not rendered.

## 6. Code and engines that could be borrowed (facts only)

Question from the user: "are there any open source tools where we can borrow code and engines from ? TR-808?". Licences are stated as declared. Nothing was built or run.

### 6.1 io-808 (JavaScript on Web Audio). Declared licence: MIT. Source read.

| Part | Where | What it is |
|---|---|---|
| Voices | `src/synth/drumModules/` (10 files, 666 lines in all), `synth/basics/` (8 files, 301 lines), `synth/effects/` (3 files, 72 lines) | Each voice is a function that builds a small graph of Web Audio nodes per hit and returns its output gain node (e.g. `bassDrum.js:12-73`). Building blocks: VCO (sine, square bank, white noise), VCF (low, high, band pass), VCA, an attack/decay envelope generator (linear or exponential), a pulse trigger (click), a soft clipper, an output limiter |
| Bass drum (read) | `bassDrum.js:9-73` | sine VCO starting at 48 Hz, exponential pitch envelope (amount 50, attack 0.11), linear amplitude envelope; a click pulse into the VCA; low-pass 200 + tone x 20 Hz, Q 1; soft clipper 0.6. Parameters: level, tone, decay (decay time = decay x 5 + 50 ms) |
| Snare (read) | `snareDrum.js:7-45` | two sine oscillators at 238 and 476 Hz plus white noise through a high-pass at 800 + tone x 100 Hz; noise envelope 75 ms (0.5), snappy envelope 50 ms scaled by snappy / 200. Parameters: level, tone, snappy |
| Hi-hat core (read) | `hiHat.js:6-50` | bank of square oscillators, band-pass 10 kHz, then high-pass 8 kHz, linear envelope with a decay argument. `clsdHat.js` and `openHat.js` are 10 lines each (the hat core with a different decay; values not read) |
| Others | `tomConga.js` 113, `claveRimshot.js` 86, `maracasHandclap.js` 76, `cowbell.js` 86, `cymbal.js` 93 lines | line counts only; parameters per voice in `layouts/topRightSection/index.js:78-175` (tone / decay / snappy / tuning knobs; conga-tom, claves-rimshot, maracas-handclap are two-way switches) |
| Sequencer | `src/sequencer.js` 231, `reducers/index.js` 377, `reducers/stepClick.js` 92, `initialState.js` 144, `store-constants.js` 46, `synth/stepTrigger.js` 154 | Redux state. Steps are a flat map keyed by pattern, instrument, part, variation, step (`stepKey`); 2 parts x 2 variations, part 2 default length 0 (`initialState.js:45-51`); accent is a 12th "instrument" (`stepTrigger.js:73-93`). Next step scheduling: an audio clock callback every 60 / tempo / 4 seconds with a 0.01 s late tolerance, started 0.1 s ahead (`sequencer.js:123-150`); each tick runs `stepTrigger` at the deadline, a tempo change time-stretches the repeat (`sequencer.js:168-200`). Fill: `fillScheduled` flag, next measure plays the fill pattern (`reducers/index.js:83-92`); auto fill every N measures from [off, 16, 12, 8, 4, 2] (`store-constants.js:27`; `reducers/index.js:66-69, 99-101`). A hit cuts the previous hit of the same instrument with a ramp to zero at the new deadline (`stepTrigger.js:132-143`) |
| Size | about 2,200 lines for synth + sequencer + state (counted); the UI is on top of that | |

What a port to a Rust audio engine involves: the models would be re-implemented, not linked. The Web Audio nodes (oscillators, biquad filters, gain ramps) become per-sample oscillators, filters and envelopes; the per-hit graph becomes a voice with state; scheduling by `setTimeout` and the audio clock becomes the engine's own clock; accent, parts and variations are not needed for the Pattern Deck (steps are on/off only); the synthesis constants above are the part that carries over. The voices would be synthesised, in addition to the CC0 sample kit already in Harvesta.

### 6.2 Hydrogen (C++, Qt). Declared licence: GPL v2. Source read.

| Part | Where | Size (counted) | What it does that the Pattern Deck needs |
|---|---|---|---|
| Audio engine and transport | `src/core/AudioEngine/AudioEngine.cpp` 3,699, `Transport.cpp` 1,097 (tests file 3,248) | about 4,800 | pattern playback, note scheduling per tick; swing of 16ths (`AudioEngine.cpp:3192-3203`, `note->swing()`); humanize (`:2935, 3190`; time and velocity) |
| Sampler | `src/core/Sampler/Sampler.cpp` | 2,057 | plays notes: layers, per-instrument pitch, ADSR (`Basics/Adsr.cpp` 357), mute groups: a note stops sounding notes whose instrument has the same mute group (`Sampler.cpp:352-363`) which is the hi-hat choke |
| Data | `Basics/Pattern.cpp` 863, `Note.cpp` 1,103, `Instrument.cpp` 1,184, `InstrumentList.cpp` 426, `Sample.cpp` 1,450 | about 5,000 | patterns, notes, instruments, samples |

Separability from the Qt app: the core is a separate directory (`src/core`) from the GUI (`src/gui`), but 58 core source and header files include Qt headers (counted with `#include <Q`), and the core uses its own `Object`, `Preferences`, `Hydrogen` singleton and event queue; so it is a library tied to Qt types and its singletons, not a drop-in. Not traced further.

### 6.3 Giada

A clone exists at `C:\HvCapture\research\giada-src` (top level seen: `src`, `tests`, `COPYING`, `README.md`). It was not read for this study; nothing is claimed about its engine or licence.

### 6.4 Mutable Instruments (Plaits drum models)

Repository check: `https://github.com/pichenettes/eurorack`. The Plaits documentation page `pichenette.readthedocs.io/en/latest/modules/plaits/open_source/` says the Plaits source code is in the `plaits` directory of "our Eurorack modules git repository" at that address, and that it is "available under the MIT licence". The repository README (read) says: code for AVR projects GPL3.0, code for STM32F projects MIT, hardware cc-by-sa-3.0. The MI DIY archive page did not link to the repository, so the confirmation rests on the Plaits documentation page. Shallow clone (depth 1) made at `C:\HvCapture\research\eurorack-src`, commit f4cfa7697095a28d292bff758beb51deb49b5a86 (2026-10-12); the source file headers read carry a permission notice ("Permission is hereby granted, free of charge", Copyright 2016 Emilie Gillet).

| File (`plaits/dsp/drums/`) | Lines | Technique | Parameters (Render arguments) |
|---|---|---|---|
| `analog_bass_drum.h` | 195 | models a 808-style circuit: trigger pulse into a resonant band-pass filter (Svf) with an FM pulse, diode shaper, self-FM, tone low-pass; a sine oscillator replaces the resonator in "sustain" mode | sustain, trigger, accent, f0, tone, decay, attack_fm_amount, self_fm_amount |
| `analog_snare_drum.h` | 201 | two resonators plus noise through a filter, noise envelope, exciter leak | sustain, trigger, accent, f0, tone, decay, snappy |
| `hi_hat.h` | 265 | metallic noise from either six square oscillators (`SquareNoise`) or ring-modulated oscillators (`RingModNoise`), band-pass and high-pass coloration, VCA envelope | f0, accent, tone, decay, noisiness, plus trigger, sustain, resonance flags |
| `synthetic_bass_drum.h` | 248 | a non-analog-circuit model (sine with envelopes and distortion; not read in detail) | not read |
| `synthetic_snare_drum.h` | 198 | not read in detail | not read |

Total 1,107 lines for the five files. Dependencies seen in the includes: `stmlib/dsp` (filter, units, parameter interpolator, random), `plaits/dsp/dsp.h` (sample rate) and the oscillator headers in the same repository. So the voices are plain C++ DSP with no hardware or OS calls in the files read, header-only, but not standalone: they need `stmlib` and a few Plaits headers. The licence of `stmlib` itself was not checked. Search result, not verified: a Rust port of the Plaits DSP exists (`sourcebox/mi-plaits-dsp-rs`, reported as MIT and based on firmware 1.2).

### 6.5 Candidates at a glance

| Candidate | Offers | Language, size | Declared licence | How self-contained |
|---|---|---|---|---|
| io-808 | voices + step sequencer (808 models, A/B, fill, auto fill) | JavaScript on Web Audio, about 2,200 lines | MIT | tied to Web Audio nodes and Redux; models must be re-implemented |
| Hydrogen core | sequencer + sampler (swing, humanize, mute groups, ADSR, pitch) | C++ with Qt types, about 15,000 lines in the files counted | GPL v2 | library tied to Qt and singletons; not traced further |
| Plaits drums | voices only (analog and synthetic bass drum, snare, hi-hat) | C++ headers, 1,107 lines | MIT for Plaits (docs page); README split AVR GPL3.0 / STM32F MIT | header-only DSP, needs `stmlib` and Plaits oscillator headers |
| Giada | not read | C++ (not read) | not read | not read |
| Roland TR-808 clones in other projects (e.g. open synth packs) | not checked | not checked | not checked | general knowledge only, not verified |
