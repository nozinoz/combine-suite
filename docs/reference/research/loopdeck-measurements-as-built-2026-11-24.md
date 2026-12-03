# Loop Deck: measurements as built (v1.1-loopdeck-sync tip 5dd5c2f6, int.22), 24 Nov 2026

All sizes are egui points (1 point = 1 px at 100 % scale). Source: `app/src/ui_loopdeck.rs` (the panel), `loopdeck.rs` (sizes, row heights, cycle),
`widgets.rs` (colours, `deck_btn`), `ui_deck.rs` / `ui_main.rs` (where the panel gets its rectangle). Numbers marked (est.) are computed from the layout code, not measured on screen.

## 1. Where the panel gets its room
- The Loop Deck panel `loop_panel(ui, r, d, eng)` draws into `remix_rect` = the deck's waveform area, from below the deck's SYNC / MASTER row down to 2 px above the deck's bottom (`ui_deck.rs` ~794-806, "a Loop Deck takes the room of the rows it has not got"). Width = the deck's content width (deck minus the tempo-fader column, about 56 px). Height = deck height minus header, row, stripe-less gap.
- Layouts (`ui_main.rs decks_area_inner`):
  1. **No mixer, four decks** (the layout in the int.21 frames): A, B above C, D; deck w = (window − 3 × `DECKS_GAP`(2)) / 2; the two rows share the height by `deck_height(size)` of A and C. At 1280: deck about 634 wide, panel about 578 wide x 243 high (measured in the frame: panel top y 247, bottom 490).
  2. **Mixer, four decks**: left column A over C, right column B over D, mixer 120 wide (`MIXER_W`) between; deck_w = (window − 120 − 4 × 2) / 2 (est. 575 at 1280, panel about 520); each deck gets (height − gap) split by `deck_height`.
  3. **Mixer, two decks**: one deck each side of the full mixer (`mixer2_width`, 248 / compact 120), full height (a Loop Deck gets the whole column: est. 300-330 px panel height at 1280 x 800).
  4. **No mixer, 1-3 decks**: side by side, full height.
- At 900 wide (est.): layout 1 deck 444, panel about 384; layout 2 deck about 385, panel about 330. Below `wide` = 520 the panel drops the per-loop level slider and the source button (`let wide = r.width() >= 520.0`). So at 1280 layout 2 is borderline (about 520), layout 1 is wide, 900 is narrow in both.
- Extra large (XL): offered only when four decks are shown and the deck below (C for A, D for B) is empty and stopped (`xl_allowed`, `xl_partner`); in layout 2 the lower deck is not drawn and A takes the whole column. In layout 1 (no mixer) the int.21 build did NOT span the slots (only layout 2 is handled in `ui_main.rs`): a design item.

## 2. Panel header (all sizes)
- Header text at (left + 6, top + 2), font 10, colour `DECK_FOCUS` #fa7242: "LOOP DECK A   loops hold x MB   125.0 bpm  key 1d  bar 4 of 4". Clipped at right − 112 − 96 so it never runs under the buttons.
- Buttons (`deck_btn`, font 9.5, 13 high, top + 1): **Loop length N** 106 x 13 at right − 112 (cycles 4 / 8 / 16 / 32); size buttons **S M L** 20 x 13 and **XL** 24 x 13 at x = right − 202 + i x 22 (XL only on decks A and B).
- Rows start at top + 15 (`let top`); in XL the beat ruler takes 14 more (rows start at top + 29).

## 3. Row heights (`loopdeck.rs row_heights`, `MIN_ROW` 12)
| Size | row | notes |
|---|---|---|
| Small | 17 | one line; edit controls replace the bar on hover or on the selected row |
| Medium | 34 | two lines (17 + 17); controls on line 2, all visible |
| Large | 19 per row, selected row 19 + 46 = 65 | selected row: strip 17 high at y + 21, controls at y + 41 |
| Extra large | 57 | three lines of 19: core line, edit line, timeline lane (about 18 high) |
If the sum is more than the panel, every row is scaled by avail / sum and not below 12 (this is what made the XL rows about 24 high in layout 1: the panel was about 220 px for 8 x 57 = 456). Eight rows need: S 136, M 272, L 217, XL 456 + 14 ruler + 15 header.

## 4. Fonts (egui proportional)
number 11; name 10; length ("16b") 9.5; button labels 10 (header buttons 9.5); state text 9.5; strip hint 9.5; ruler numbers 8.5; header 10. Buttons: label centred, raised 1 px (`deck_btn_up`), corner radius 1.

## 5. Columns, left to right (core line; x from panel left)
6 pad | number 12 | name W (the widest cell: clamp(40, 170) of panel − (6+12+30+36+32+28+[68 if wide]+100+36); at 578 wide about 170, at 384 about 40-60) | length text 30 | REC 32 (+2 gap) | PLAY 30 (XL: 40 "PLAY"/"STOP") +2 | level slider 64 (+4, wide only) | MUTE 24 (XL: 40 "MUTE") +4 | progress bar (to right − 106, 6 high, centred on the line) | state text (`LBL_W` 100 wide: "loading at next bar" is the longest).
Edit line (Large selected, Medium line 2, XL line 2, Small on hover): starts at left + 18: UNDO/REDO 40 (+2) | DEL 32 (+4) | LIST 32 (+4) | length 30 (+2) | source 54 (wide only). Button height = line height − 3 (min 8); y offset 1.
Strip / lane: x from left + 18 to right − 6; Large strip 17 high; XL lane = row height − 2 x line − 1.
Name: ellipsis by measured width (`fit_text`), tooltip with full name; double-click or F2 renames (egui TextEdit in the name cell).

## 6. Colours (`widgets.rs`)
- Panel background `WAVE_BG` #121212; deck background `DECK_BG` #181818; button fill `DECK_BLOCK_BG` #262626; hovered button `DECK_BTN_HOVER` #373737; button text off = white, on = the button's colour; text `DECK_TEXT` #afafaf; empty progress bar / ruler / unlit strip lines `DECK_EMPTY_CUE` #323232.
- REC on (recording, armed, overdub): `PLAY_RED` #ff0000. PLAY on: `GREEN` #14c30d. MUTE on: #ff0000. UNDO / DEL / LIST / length / source: `DECK_BLUE` #448bf6 (on colour only; they show white).
- Row states: **empty** name at 55 % of #afafaf, bar #323232, text "empty"; **armed / recording** REC lit red, text "armed"/"recording" (XL lane fills red 60 % up to its place); **playing** bar fill `LOOP_GREEN` #bdf164, PLAY lit green, text "playing"; **stopped** same bar, PLAY unlit, text "stopped" (no separate colour); **overdub** bar red; **pending** text "starts on the beat" / "stops on the beat" / "loading at next bar"; **muted** MUTE lit red (XL waveform dimmed to 40 % of #afafaf); **selected** (not Small) row background #323232 at 45 %; **hovered** row (Small only) shows the edit controls; hovered button #373737.
- Waveform: peaks `LOOP_GREEN` (Large strip 70 %, XL full), repeats x 0.4, repeat boundary lines #323232; playhead white 1.5 px across ruler and rows; ruler ticks #afafaf (bar ticks 7 high, beat ticks 3 high, labels every bar).

## 7. What drops at narrow widths
- Panel < 520: level slider and source button are gone (the source stays reachable only by widening); name cell shrinks to 40.
- Header text is clipped, never wrapped. Row heights shrink (never below 12) when the panel is short; XL rows under 42 px overlap (open defect, not fixed: layout rework on hold).
- No other breakpoint exists.

## 8. Code map for an approved design
`LoopSize`, `LoopView` (size, selected, names, renaming, peaks), `row_heights`, `MIN_ROW`, `PEAK_N` 512, `xl_partner`, `xl_allowed`, `covered`, `placed_spans`, `DECK_LENGTHS`, `MAX_CYCLE_BEATS` 128: `loopdeck.rs`. `loop_panel`, `LBL_W`, `fit_text`, `draw_peaks`: `ui_loopdeck.rs`. Colours and `deck_btn`: `widgets.rs`. Layout rectangles: `ui_main.rs decks_area_inner`, `ui_deck.rs deck()`.
