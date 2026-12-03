# Loop Deck layout: approved design, 24 Nov 2026 (HV-156)

Status: the user approved the design canvas "for now" on 24 Nov ("Design is ok for now."). Build from this note. Source of truth for every position and size: the four files in `reference/design/loopdeck-canvas/` (HTML with inline styles, one per size), copied from the design canvas at version 1795488344-f09d. As-built measurements to change from: `reference/research/loopdeck-measurements-as-built-2026-11-24.md`.

All sizes are egui points for a 1280 wide window, no-mixer four-deck layout: deck 634 wide, panel content 610 wide. Colours are the existing constants (`widgets.rs`) unless a hex is given.

## 0. UPDATE 24 Nov (later): three sizes, not four

User, verbatim: "second thoughts on the Loopdeck and Patterndeck sizes. I think all we need is 3 sizes. single deck would have mini and small. then the two deck view would be the Large. and thats enough i think. that goes for both Loopdeck and Patterndeck. happy to take your reccomendation on the mini and small UI."

Mapping (Strategy's recommendation, delegated by the user): **Mini** = the 'Small' of this note (file Small.dc.html); **Small** = the 'Large' of this note (file Main.dc.html), and it is the default; **Large** = the 'Extra large' of this note (file ExtraLarge.dc.html, two deck slots). **Medium is dropped** (its canvas file is removed). Header buttons: MINI, SMALL, LARGE. Read the sections below with that mapping. Also added on the canvas since this note was written: FX1 and FX2 buttons in the deck top strip (off / partial with a count such as 'FX1 2/5' / on) and per loop; the state text in the Large (two-slot) lane's top-right corner; row tempo = the loop's own tempo, header tempo = the deck tempo; delete is one click and UNDO restores it. The Pattern Deck (HV-158, 1.2) uses the same three sizes.

## 1. Deck top strip (every size)
- SYNC, MASTER as today.
- NEW, on the right before the deck letter: "Loop length" label (10) and four buttons 4 / 8 / 16 / 32, each 22 x 18, font 10; the active one in `DECK_BLUE`. This replaces the "Loop length N" button in the panel header, which is removed.

## 2. Panel header (every size)
- Left: header text, font 10, `DECK_FOCUS`: "LOOP DECK A   116.0 bpm   key 3d   bar 3 of 4   loops hold x MB". Clipped, never wrapped.
- Right: S M L (20 x 13) and XL (24 x 13), active one blue. Height 16.

## 3. What every row shows at every size
number, name (the widest cell, ellipsis, tooltip with the full name), key and tempo, length in beats ("16b" badge, 28 wide), REC, PLAY/STOP, a VOLUME DIAL (new: replaces the level slider), MUTE, progress bar, state text. Size changes only where the edit controls sit (UNDO, DEL, LIST, source, per-row length).

Rename: double-click or F2 only. A single click on the name SELECTS the row (as built, a click started a rename).

Small buttons are icons with a tooltip (REC dot, play triangle / stop square, undo arrow, bin, list lines). Text buttons remain where the note says so.

Empty row: number, "empty" (colour #8a8a8a), hint "REC records N beats, starting on the bar" (N = the deck loop length), REC, LIST.

## 4. Sizes
| Size | Row | Layout |
|---|---|---|
| Small | 18 | one line; buttons and dial 15; on hover (or selected) UNDO, DEL, LIST icons and the source button appear before REC |
| Medium | 28 (two lines of 14) | line 1: number, name, "3d · 116 BPM", length, state; line 2 (indent 18): REC, PLAY, UNDO, DEL, LIST icons 13, source, progress bar (flex), dial 13, MUTE |
| Large (default) | 19; selected row adds a block | core line as Small without hover controls, buttons 16, dial 16; selected row: waveform strip 22 high with playhead, then UNDO / DEL / LIST text buttons, "Length" 4 8 16 32, "Source", "started on bar N" |
| Extra large | 64 | see section 5 |

Medium as built was 34 per row, which does not fit eight rows in one slot (8 x 34 = 272 against about 228). 28 fits (224).

Column widths (Small and Large core line): number 12, name flex, key and tempo 50, length 28, buttons = button size, dial = knob size, progress 48 (Small) / 64 (Large), state 98, gap 6.

## 5. Extra large (two deck slots: A over C, B over D)
- Must take over the lower slot in BOTH layouts (with and without the mixer); the lower deck is not drawn.
- Top strip also shows the sync mode, tempo, key and bar.
- Beat ruler 16 high for one deck cycle: one cell per beat, bar starts brighter and taller; aligned with the lanes.
- Each row is a grid: left 176 | lane (flex) | right 204, gap 8.
  - Left: number + name (12); line 2 "3d · 116 BPM · 8 beats ×2"; line 3 "from bar 2 · source Deck B" (#8a8a8a).
  - Lane: 42 high, background #0c0c0c; the loop's waveform drawn at true length from its real start (anchor), repeats at 40 %; stopped loops at 55 %; a recording loop fills red up to the playhead; bar lines at each bar; two markers in `DECK_FOCUS` at the loop's start and end (they move with the trims).
  - Right, line 1: REC, PLAY/STOP, UNDO, DEL, LIST text buttons 18 high. Line 2: three labelled dials 20 (VOL blue ring; START and END orange ring), then MUTE and the state text.
- One shared playhead, white, 2 wide, through the ruler and all rows.
- Empty row: lane is a dashed box with the REC hint; REC and LIST only.
- Height: header 16 + ruler 16 + 8 x 64 = 544.

## 6. New functions the design needs (engine)
- Volume as a dial per loop (same value as today's level slider).
- START and END trim dials: see the trim spec sent to Packaging on 24 Nov (non-destructive, one beat per click, a sixteenth with SHIFT, trimmed part plays as silence, the loop keeps its place in the cycle).
- LATER (user, 24 Nov: "There are two more dials but the can come later. Loop Slide. And loop stretch."): leave room in the Extra large right column for two more dials (five in all, 32 wide each = 160 of 204). Not designed, not built.

## 7. Open points
- The font in the canvas is Ubuntu as a stand-in; use the app's own font.
- The canvas was not viewed rendered by the author; if a size cannot be met in egui, say which and why before changing it.
- Narrow widths (900) are not designed: keep the existing rule (below 520 the dial and source drop) and report what it looks like in frames.
- "universally across all decks we need to add loop length selector/indicator": applied to all four Loop Deck sizes; whether normal track decks also get one is an open question with the user.
