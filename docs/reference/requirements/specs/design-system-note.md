# Design system note: the one-look rule (bench gate item 5)

Draft, 15 Nov 2026, revised the same day for the independent review ([bench-gate-review.md](bench-gate-review.md); fixes listed at the end). This note turns the one-look rule into tokens and components. It does not describe screens. It decides nothing new.

## Scope (U1 decided 16 Nov)

**Decided 16 Nov (user), U1.** On 13 Nov the user paused visual design: "I need to put the visual design aside for now and decide closer to build time." On 16 Nov the user lifted that pause for tokens, fonts and components. The user, verbatim: "i agree with 1, 2 and 3." (ROADMAP decisions register, 16 Nov: "(1) The visual-design pause is lifted for tokens, fonts and components.")
- Chosen: the pause is lifted for the suite's tokens, fonts and components. Screens stay paused until build time, as the user asked.
- Considered and not chosen: a tokens-only draft with components left for build time; lifting the pause fully.
- This note covers tokens, fonts and components only (review F30). Gate item 5 no longer waits on this question.

## The rule

The user, 13 Nov: every tool in the suite must align "precisely" to Harvesta's look, feel and visual cues, including button size and text size (MODULES-v2.md, "One look across the suite").

So every Combine Pro screen is drawn from Harvesta 1's own tokens. New features extend Harvesta's own patterns. For example, Trellis is a fourth advanced-panel tab and a button in the deck stripe.

## Where the tokens live

Today the tokens live in two places: `reference/design/fc.py` (a drawing script) and constants in `app/src/widgets.rs` and a few screen files. Neither is a format that other tools can read.

**Proposed: one token file** (review F28; part of the shared-files protocol, [protocols-v2.md](protocols-v2.md) section 7A, kind `harvesta.tokens`).
- `tokens.json`, with the common header (`kind`, `format_version`, `min_reader`) and four groups: colour, type, spacing and radius.
- Each token has a name, a value and its code source (file and constant).
- Harvesta, Crate, the Console and every suite tool read it. A skin may refer to a token by name (skin 2 does).
- A test checks `tokens.json` against `widgets.rs` and `fc.py`, so the three cannot drift.
- The table below is the first content of that file.
- Which Harvesta versions read it is decided (U2, 16 Nov, protocols-v2.md 7A.7): 2.x reads 1.x files; 1.x does not read 2.x files.

## Colour tokens

Checked against the current branch (v0.5 at a4ba972d; review F34). The fc.py note "rc37-integration" is replaced by this check. Every value below matches the code unless the row says otherwise.

| Token (fc.py) | Hex | Code source | Use |
|---|---|---|---|
| BG | #0f0f0f | window | Gaps between panels |
| PANEL | #181818 | DECK_BG (widgets.rs); BROWSER_BG (local to the browser) | Deck and browser panels |
| ROW | #1f1f1f | DECK_ROW_BG | Deck rows. Browser lists use their own pattern (see "Lists") |
| PANEL2 | #262626 | DECK_BLOCK_BG | Button blocks |
| PANEL3 | #3c3c3c | KNOB_BODY | Knob body |
| WAVE_BG | #121212 | WAVE_BG | Waveform background |
| LINE | #363636 | DECK_BTN_BORDER | Button borders |
| DIVIDER | #3a3a3a | DECK_DIVIDER | Dividers |
| TXT | #c8c8c8 | TEXT | Body text |
| BRIGHT | #e6e6e6 | titles | Titles |
| DECK_TEXT | #afafaf | DECK_TEXT | Deck text |
| MUTED | #787878 | TEXT_DIM | Dim text |
| DIM | #5a5a5a | KEY_ARROW (local constant) | Faintest text |
| ACCENT | #448bf6 | DECK_BLUE | Lit buttons, hot cues |
| ONOFF | #6ba6ff | DECK_BLUE_HOVER | Hover and on/off |
| SELECT | #253b5b | SELECT_BLUE (widgets.rs); LIST_SELECT (local to `ui_browser.rs:44`) | List selection |
| GOLD | #e86e28 | LETTER_ORANGE | Deck letters |
| FILTER | #f08c14 | INSERT_ORANGE | Trellis and inserts |
| AMOUNT | #00d690 | FX_PATTERN_GREEN | FX amount |
| SETTING | #fa7242 | DECK_FOCUS | Focus |
| STEM | #bdf164 | LOOP_GREEN, DECK_LIME | Loops, stems |
| REC | **#e63228** in code; fc.py has #e6322b | RED, local to `ui_x1map.rs:38` | Record. fc.py is one step off; the code value wins |
| OK | #78c850 | OK, local to `ui_devices.rs:85` | Good state |
| WAVE, WAVE_HI | #c8323a, #3c6ad9 | waveform look | Red and blue waveform |
| KNOB_RING, KNOB_POINTER | #474747, #d9d9d9 | widgets.rs | Knob ring and pointer |
| KNOB_ARC | #d0d0d0 | KNOB_ARC, `widgets.rs:60` | Knob value arc (review F32) |

"Local" means the constant belongs to one screen file, not to `widgets.rs`. The token file should name one shared source, so these move to `widgets.rs` when the code is next touched by its owner (review F34).

Other constants exist in `widgets.rs` and are not in fc.py: FX_ORANGE, PLAY_RED, GREEN, PRELISTEN, DECK_BTN_HOVER, DECK_BTN_TEXT, DECK_LOOP_TEXT, DECK_PAGE_TEXT, DECK_EMPTY_CUE (#323232), MIXER_LABEL (#a0a0a0), SPEC_SILENT. Whether the suite needs them is open.

fc.py's meter colours (#15181c, #3fbf6a, #e0c04a) are fc.py's own and have no code source. Treat them as sketch values until checked.

## Type tokens

- Face: Segoe UI Semibold (`seguisb.ttf`) for every label (widgets.rs `UI_FACE_FILE`; MODULES-v2.md). The tempo digits use a regular-weight face (Arial, `TEMPO_FACE_FILE`), which is not scaled.
- **The 0.93 scale** (review F29). The code loads Segoe UI Semibold at 0.93 of the nominal size (`widgets.rs:72`, `UI_FACE_SCALE = 0.93`, applied at `widgets.rs:91`). This gives the face the cap height of egui's default font at the same size, so every size in the drawing code keeps its meaning. So a token has two numbers: the nominal size the code asks for, and the size the glyphs are drawn at.

| Use | Nominal size (code and MODULES-v2.md) | Rendered size (× 0.93) |
|---|---|---|
| Titles | 17 | 15.8 |
| Times and BPM | 20 | 18.6 (tempo digits in Arial are not scaled: 20) |
| Labels | 15 | 14.0 |
| fc.py default | 12 | 11.2 |
| fc.py buttons | 11 | 10.2 |
| Small caps | 9 to 11 | 8.4 to 10.2 |
| Other sizes in `ui_main.rs` | 7, 7.5, 8.5, 9, 11 | 6.5, 7.0, 7.9, 8.4, 10.2 |

- A suite tool that uses another font engine must match the **rendered** size and the cap height, not the nominal number. A tool on egui with the same font setup uses the nominal number.
- The full size scale is open.

## Spacing and radius tokens

- Radius: 2 px on buttons. Panels are square. fc.py clamps every radius to 2.
- **Exceptions in the code** (review F33): banners use radius 3 (`app.rs:915`, `965`, `1055`); setup frames use radius 4 (`setup.rs:480`, `531`).
- Proposed: new screens follow 2 px for buttons and square panels. Banners keep 3 and dialog frames keep 4, because they are existing patterns. The token file lists all three.
- Button height: 31 px (BTN_H, `ui_deck.rs:119`).
- Gap between decks: 2 px (DECKS_GAP, `ui_deck.rs:148`). Window edge: 3 px (WINDOW_EDGE, `ui_deck.rs:150`).
- Tempo handle: 33 by 13 px (`widgets.rs`).
- Banner padding: 14 by 7 px. Dialog frame padding: 12 by 9 or 10 px (the same lines).
- A wider spacing scale (padding inside panels, row heights) is not named in the sources read. Open.

## Components

Each row says where the look comes from. A component is built from the tokens above and nothing else.

| Component | Rule from the sources | What fc.py already has |
|---|---|---|
| Buttons | 31 px high, 2 px corners, PANEL2 fill, LINE border, TXT text. Lit state uses ACCENT. | `button()` (it draws radius 6, clamped to 2) |
| Knobs | PANEL3 body, KNOB_RING outline, KNOB_POINTER line, KNOB_ARC value arc. | `knob()` (pointer only; no arc) |
| Faders | Tempo handle is 33 by 13 px. No other fader size is named. | none |
| Meters | Green, then yellow. The levels and colours come from the sketch. | `meter()` |
| Waveform | WAVE_BG ground, red bars with blue accents, white playhead. | `waveform()` |
| Lists | From the browser code (`ui_browser.rs:1772`; review F31): rows alternate grey(28) #1c1c1c and grey(20) #141414; hover grey(40) #282828; selection LIST_SELECT #253b5b with white text; missing files grey(105). Square corners. | `rect()` and `text()` |
| Panels | Square, PANEL fill, DIVIDER lines, 2 px gaps. | `frame()` |
| Banners | Radius 3, padding 14 by 7, a solid fill per kind (for example #aa1e16 for an error, #1c5496 for information; `app.rs:915`, `1055`). | none |
| Dialog frames | Radius 4, padding 12 by 9 or 10, grey(31) or grey(32) fill, optional grey(48) 1 px border (`setup.rs:480`, `531`). | none |

**Status indicators, meters and the console** (review F35). The protocols need these, and none is drawn yet. Each is built from the tokens above.

| Component | Needed by | Proposed look |
|---|---|---|
| Overload meter | P2 (`Health`: flag, count, busy ratio) | A small meter in the meter pattern, with REC lit while the flag is set |
| Block budget indicator | P3: red for "block too slow", amber for "parameter storm" (protocols-v2.md 4.4a) | A dot on the slot: REC for red; FILTER (#f08c14) for amber |
| Trellis indicator | Trellis (amber state) | The same dot, in FILTER |
| Pairing screen | P5 (a new client asks for scopes) | A dialog frame with the client name, the scopes asked for, and two buttons |
| Script console | P4 (log lines tagged with the script name) | A list in the list pattern, MUTED for info, FILTER for warn, REC for stopped |

## The Vinyl mode skins (HV-108)

Source: specs/hv108-vinyl-mode.md section 2a and the ROADMAP decisions register, 15 Nov (review F27). Vinyl mode is one behaviour with **three skins** and two modes (DJ, and Jukebox). Any skin works in either mode.

| Skin | Look | Relation to the tokens | Status |
|---|---|---|---|
| Skin 1: photo-real | White and gold 1200s and a gold Vestax-style mixer (main reference a gold Vestax PCV-275). In place of makers' logos, the Harvesta mark and "Vinyl Mode", the mixer's wordmark in muted red | Photo art. Applies inside the mode only | Approved mock-up: `reference/design/hv108-vinyl-photo.png` ("Yes, looks right") |
| Skin 2: Harvesta style | The same turntables and mixer, drawn in Harvesta's own flat design language, "not realistic" | **Uses the tokens and components of this note.** This answers the old open point for skin 2 | Parked: the user is designing it outside; it comes back as a reference |
| Skin 3: records only | The brother's Vinyl View look: large records, no turntables and no mixer on screen, a small level meter per record. 2 records to start, 4 once Vinyl mode has 4 decks | Record art. Applies inside the mode only. Its level meters follow the meter component | **The default skin, for now** (the user: "make (skin 3) the default for now") |

Rules that follow from the sources:
- **Skins are files** (HV-111, decided 15 Nov): each skin is a folder Harvesta reads, with picture layers and a placement list, in the shared, versioned format (protocols-v2.md 7A, kind `harvesta.skin`). Adding a skin is data, not code.
- Skins switch while decks play; only the look changes, the sound never stops.
- Switching into Vinyl mode sets what it needs. Switching away restores the previous layout.
- Skins 1 and 3 apply inside the mode only. Every other screen keeps the grey tokens.
- Makers' logos are left out (HV-108, item 16).
- Every skin must run well on the Yoga, the minimum spec (item 7).
- Vinyl mode waits for v1 ("keep if for after v1"); phase 1 (skin 3 on HV-111's skin files) runs on the 1.1 branch in spare capacity only.

## Open items

1. ~~Is the 13 Nov pause lifted for tokens and components?~~ **Decided 16 Nov (user), U1** (above): lifted for tokens, fonts and components; screens stay paused.
2. Build-time decisions listed in MODULES-v2.md: base Harvesta screens on real screenshots; a pixel-matching pass for the new screens, with Harvesta's real icons as vectors; a final design review.
3. fc.py covers 25 colours. `widgets.rs` has about 12 more (KNOB_ARC is now in the table). Decide which join the token file.
4. The full type-size scale and the spacing scale.
5. Fader, tooltip and icon specs. None is named.
6. The meter colours need a code source.
7. The token file's format and its test (above). Which Harvesta versions read it is decided (U2): forward only.
8. The V2 screen toolkit is not decided (see technology-choices.md). A toolkit other than egui must match the rendered type sizes.
9. Whether Crate and the Console, which can run on their own, use the same tokens with no Harvesta deck patterns. The sketches in `reference/design` (crate, console, hub) exist; they are not reviewed here.
10. Skin 2's design, when the user's reference arrives.

## Sources read

`reference/design/fc.py`, `app/src/widgets.rs`, `ui_deck.rs`, `ui_browser.rs`, `ui_x1map.rs`, `ui_devices.rs`, `app.rs` and `setup.rs` (constants and frame lines only, read only, branch v0.5 at a4ba972d), MODULES-v2.md "One look across the suite", BACKLOG.md HV-108 and HV-111, specs/hv108-vinyl-mode.md section 2a, the ROADMAP decisions register (15 Nov), TECH-STRATEGY.md, protocols-v2.md section 7A.

## Review fixes (15 Nov)

| Finding | What changed |
|---|---|
| F27 | Vinyl section rewritten: three skins and two modes; skin 3 is the default for now; skin 2 uses the tokens (parked); skins 1 and 3 are art inside the mode only; skins are files |
| F28 | Proposed `tokens.json` in the shared-files format (protocols-v2.md 7A), with a test against `widgets.rs` and fc.py |
| F29 | Type table gives nominal and rendered sizes, from the 0.93 scale in `widgets.rs:72` and `91` |
| F30 | U1 marked "open: user decision" with options and a recommendation; the note keeps to tokens and components until then |
| F31 | Lists taken from `ui_browser.rs:1772` |
| F32 | KNOB_ARC #d0d0d0 added to the table and the knob component |
| F33 | Radius exceptions listed (banners 3, dialog frames 4); banner and dialog frame components added |
| F34 | Local sources marked; tokens re-checked against the current branch; REC differs (#e63228 in code) |
| F35 | Status indicators, the overload meter, the pairing screen and the script console added to the components |
| 16 Nov | 16 Nov: U1-U5 decided by the user |
