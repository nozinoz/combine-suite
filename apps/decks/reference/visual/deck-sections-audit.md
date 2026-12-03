# HV-076: deck section audit (deck A), v0.5 against Traktor Pro 4.4.1

User report: the deck sections are "not the right colours and visually dont look the same".
Measurement only: no drawing code was changed. Captures used: only those already in the repo
(`reference/visual/traktor-4.4.1/05-layouts/{extended-empty,essential,preparation-empty}.png`,
`01-deck/adv-grid.png`, `01-deck/adv-move.png`). Crops (Traktor above, Harvesta, diff x3, stacked
or side by side) are in `reference/visual/hv076/<region>.png`.

The 13 new regions are in `reference/visual/regions.toml` (HV-076 block at the end), golden crops
in `reference/visual/golden/`. Where a region is over its 2 % limit, `known_share` records the
value measured now.

## Method

- share (masked): the test's own number (per-channel tolerance 8, Harvesta's text boxes taken out).
- share / mean abs / RGB distance (unmasked): my own numbers with text left in, only the region's
  `mask_rects` out. Mean abs = mean per-channel difference 0..255; RGB distance = mean Euclidean
  distance in RGB (a stand-in for dE). These show what the 8-level tolerance and text mask hide.
- Traktor y = Harvesta y + 23 (title bar).

## Regions, worst first (unmasked mean RGB distance)

| # | region | masked share | unmasked share | mean abs | mean RGB dist | state |
|---|--------|-------------:|---------------:|---------:|--------------:|-------|
| 1 | essential-deckA-waveform (HV-070, other track) | 32.70 % | 32.73 % | 24.37 | 47.38 | known, unmatchable content |
| 2 | essential-deckA-overview-frame (stripe interior masked) | 11.90 % | 12.25 % | 7.67 | 13.82 | known_share |
| 3 | preparation-deckA-transport-empty | 1.68 % | 8.68 % | 7.56 | 13.10 | pass |
| 4 | extended-deckA-adv-grid (GRID page) | 11.68 % | 13.35 % | 6.44 | 11.25 | known_share |
| 5 | extended-deckA-tempo-empty (letter, fader, MOVE/CUE/GRID) | 5.58 % | 10.15 % | 6.19 | 11.16 | known_share |
| 6 | extended-deckA-waveform-empty | 0.51 % | 0.51 % | 6.23 | 10.86 | pass (see C1: hidden by tolerance) |
| 7 | preparation-deckA-waveform-empty | 0.24 % | 0.24 % | 5.98 | 10.36 | pass (see C1) |
| 8 | essential-deckA-sync-row (MASTER masked) | 5.73 % | 6.27 % | 3.19 | 5.52 | known_share |
| 9 | essential-deckA-header (title/time/BPM/letter) | 0.00 % | 3.31 % | 3.40 | 5.89 | pass (text masked) |
| 10 | extended-deckA-adv-move (MOVE page) | 1.38 % | 4.26 % | 2.82 | 4.91 | pass |
| 11 | extended-deckA-sync-row-empty | 0.69 % | 2.16 % | 2.81 | 4.89 | pass |
| 12 | extended-deckA-overview-empty | 1.11 % | 1.11 % | 0.91 | 1.62 | pass |
| 13 | preparation-deckA-overview-empty | 0.67 % | 0.66 % | 0.58 | 1.03 | pass |
| 14 | extended-deckA-header-empty | 0.01 % | 0.01 % | 0.00 | 0.01 | pass (identical) |

Reading: flat areas (header, rows, button faces, overview background, transport block, hotcue
cells, panel backgrounds) already match to the pixel (`#181818`, `#1f1f1f`, `#212121`, `#262626`,
`#323232`, `#373737` selected loop button, `#000` slots and edges are identical). The existing
and new regions pass at about 1 % because of the 8-level tolerance and the text mask; what the
user sees comes from the items below.

## Colour mismatches (Traktor -> Harvesta)

| # | where | Traktor | Harvesta | constant | note |
|---|-------|---------|----------|----------|------|
| C1 | waveform background, empty deck and behind the tempo column (164 535 px of the Extended waveform region, 177 891 px of Preparation) | `#181818` | `#121212` | `widgets.rs:33` `WAVE_BG` (drawn in `wave.rs:189`) | 6 levels, under the tolerance of 8, so no test sees it. It is the user's own HV-024 pick (see the comment at `widgets.rs:31`); an explicit requirement wins over parity. Listed because it is the largest area and a visible step against the `#181818` deck around it. |
| C2 | 1 px line under the header / above SYNC row | none (`#181818`) | `#3a3a3a` (2 192 px in the Essential sync-row crop) | `widgets.rs:35` `DECK_DIVIDER`, drawn at `ui_deck.rs:620` | HV-024 pick as well. |
| C3 | GRID page BPM field | `#323232` | `#2e2e2e` (62 906 px) | `ui_deck.rs:1456` `grey(0x2e)`; `widgets.rs` `DECK_EMPTY_CUE` is the right `#323232` | 4 levels; Traktor uses the same grey as the empty hotcue cell. |
| C4 | loop size labels (1/32 ... 32) and MOVE / CUE / GRID page labels | text peak `#a7a7a7` (loop), `#a0a0a0` (page labels) | `#c0c0c0` for both | `widgets.rs:42` `DECK_BTN_TEXT`, used by the loop cells at `ui_deck.rs:990`; page labels `ui_deck.rs:1088` | Harvesta's label text is about 25 levels brighter and, for the loop sizes, heavier (118 bright pixels against 63 for "1/32"). CUE / CUP / FLX / REV / IN / OUT peak at `#c0c0c0` in both, they match. |
| C5 | Advanced Panel icons (cue in/out, grid bars, trash, nudge arrows), visual impression from the crops, not pixel-measured | dim thin line icons | brighter, bolder | icon calls in `ui_deck.rs` (`adv_icon`, `draw_icon`, `KEY_ARROW`) | Visible in the GRID and tempo crops: icons in Harvesta are brighter and thicker than Traktor's thin, dim line icons. |
| C6 | overview markers on an empty deck | red `#e3423f` playhead, lime `#bdf164` cue triangle at the left end | markers drawn lower/other place; some missing | overview drawing in `wave.rs` | Colours exist (`DECK_LIME`); position and presence differ. |
| C7 | GRID page lock button (state) | lit blue `#448bf6` | unlit | `DECK_BLUE` `widgets.rs` | State of the capture (track grid locked), not drawing. |
| C8 | MASTER button (state) | grey `#262626` | lit blue | | State: the capture's master is another deck. Masked in the new sync-row region. |
| C9 | waveform colours (loaded deck) | multi-hue spectrum (blue, green, magenta, red per frequency band) | red + teal | `wave.rs` | Existing known region essential-deckA-waveform; the same shows in the overview stripe (region 2). `#448bf6` blue and `#e3423f` red are Traktor's marker colours. Content differs, the palette and the dark played-portion tint of Harvesta's overview also differ. |

The deck letter is right: both use `#fa7242` (`widgets.rs:61` `DECK_FOCUS`), only the position
differs (below). Button faces, panel blocks and row backgrounds are right.

## Size and spacing differences (px, 3840 wide, Extended capture)

| element | Traktor | Harvesta |
|---------|---------|----------|
| CUE / CUP / FLX / REV, loop size labels, IN / OUT text (top edge) | y 387 | y 389 (2 px lower) |
| SYNC / MASTER label | y 219 | y 220 (1 px lower); MASTER text 1 px wider |
| MOVE label (right side) | y 421 | y 423 (2 px lower) |
| GRID label | y 447 | y 452 (5 px lower) |
| deck letter A (box) | x 1816-1841, y 151-174 (26 x 24) | x 1820-1840, y 153-175 (21 x 23): 4 px right, 2 px lower, 5 px narrower |
| tempo fader knob | y 278-280 | y 277-279 (1 px higher), x 1 px right |
| text weight | CUE 92 bright px, 1/32 63 px | CUE 117, 1/32 118: Harvesta glyphs are heavier/larger |
| overview stripe | waveform starts at x 40, skip-to-start button small | waveform starts at x 50, skip icon larger and brighter |
| GRID page | BPM field spans x 130-1640, no extra icons | field spans x 178-1590, two extra grid-bar icons next to it, a "T 1" and "x2/3" cluster at the right, TAP drawn lit |
| tempo fader scale | two columns of short ticks | taller, bolder tick columns |
| header row (Extended) | no divider under it | 1 px `#3a3a3a` line |

## Sections with no usable capture (ask the user for a capture session on the mini PC Traktor)

- Advanced Panel CUE page with the hotcue bar filled, and the GRID/MOVE pages of an empty deck: the
  only captures (`adv-*.png`) have a track loaded, so BPM text, lock state and hotcue colours
  cannot be matched by an empty Harvesta deck (GRID and MOVE are compared on their chrome only).
- Essential layout with an EMPTY deck (the only Essential capture has "A Wee Dub" loaded).
- Preparation layout with the Advanced panel open, and any Advanced-size deck in Preparation.
- Deck header rows with a loaded track (title, artist, BPM, key, time, remaining): need a track
  Harvesta can load too (same file in both apps) and a stopped, reproducible position.
- Playing deck, hotcue 1..8 set, loop active, key lock on (`p2/` crops have no position in a
  full-screen capture; Harvesta's headless render has no way to set those states).
- Tempo area states: bend buttons, range, sync/master lit, fader at other positions.

## Notes

- `visual_tests.rs` got a test-only `adv_page` option (and the dump file names now carry `-empty`,
  the adv page and `-ext`) so the MOVE and GRID pages can be rendered; no app code changed.
- Suggested order for the fixes (for Reqs to schedule, user requirements first): C4 (loop size and
  page label colour/weight), C5 (icon brightness), the 2 px text baseline, the GRID page layout,
  C3, then the overview and letter positions. C1 and C2 are the user's HV-024 choices: ask before
  touching them.
