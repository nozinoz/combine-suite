# HV-108 Vinyl mode: visual gaps in the two previews

Source: the user said both previews "require alot of work before theyre used" (2026-11-16). This note lists what is wrong, so the user can confirm or adjust.

Previews checked: `C:\HvCapture\vinyl\skin3-headless.png` (1920 x 1080) and `C:\HvCapture\vinyl\skin1-headless.png` (1706 x 926).
Targets: `reference/design/refs/hv108-skin3-vinyl-only.webp`, `reference/design/hv108-vinyl-photo.png`, the 1200 gold deck, the mixer template, and spec sections 2a, 3 and 4.

Pixel values are read off the screenshots. Treat them as close, not exact.

Severity: must = blocks use; should = needed before it feels right; nice = polish.

## Skin 3 (records only)

| # | Area | What the preview does | What the reference or spec wants | Sev | Concrete fix |
|---|---|---|---|---|---|
| 3.1 | Layout | Two 820 px records. Centres at x 510 and 1410, so each sits 30 px right of its half-screen centre. 140 px of dead space above. Record bottom is at y 957. | Records are huge and fill their cell. In the reference the grooves run off the cell edges. Cells touch, with no gap. | must | Split the screen into equal cells (960 x 1040 above the 40 px status strip). Centre each record in its cell. Decide on bleed (see question 1). |
| 3.2 | Scale | Record is 76 % of screen height. Label is 270 px. | Reference record is about 1.5 to 2 times the cell width, cropped. Label is about 350 px on a 1000 px cell (35 %). | should | Draw the record at 1.3 x the cell height, so about 1350 px, centred high. Keep label at 100 mm of 305 mm (32.8 %). |
| 3.3 | Label | Flat pure white (#FFFFFF) disc. A "DJ heydj.pro" logo, upside down. No deck letter. No cover art. | Cover art fills the label (round crop). With no art: a plain label with the deck letter. Logos stay out (spec section 3). | must | Remove the logo. Draw the cover art in a 100 mm circle, with a 6 px black spindle hole at the centre. No art: label #D9D6CC with a 96 px deck letter in the deck colour (A #4A90E2, B #F5922B). |
| 3.4 | Label | The label is a harsh white with jagged, noisy edges. | Label is matte and sits in a smooth circle. | should | Draw the label as an anti-aliased clip. Multiply it by a 12 % vignette so it is not pure white. |
| 3.5 | Record realism | Edge of the disc is speckled and jagged. Visible bright dots on the rim and noise at 45 degrees. | A clean, smooth black disc edge with a thin lit lip (spec 1.22.0 finish). | must | Render the cached record picture at 2 x and downsample. Draw the rim as a 3 px ring, #3A3A3E at the lit arcs and #151518 elsewhere. Clip with anti-aliasing. |
| 3.6 | Grooves and lighting | Deck A: wide flat grey bands with hard steps (posterised). Deck B: sharp white concentric lines. The two decks look like different records. | One consistent finish. Reference is near-black charcoal with faint grooves and soft broad sheens. | must | Use one shader for both. Base #141416. Groove contrast about 6 % (+/- #0A). Smooth gradient, no banding: add 1 level of dither noise. |
| 3.7 | Grooves and lighting | Highlights reach about #B8B8B8, nearly white. | Spec: grooves catch light in two opposite arcs. Reference sheen peaks at about #3C3C40. | must | Cap arc peak at #4A4A50. Arcs about 60 degrees wide, soft edges, 180 degrees apart. Same angle on both decks, as a single light source. |
| 3.8 | Record realism | The bare vinyl near the label is black (#050505) with a hard-edged 410 px ring. Run-out spiral is not visible. | Bare vinyl nearly black. Crisp ring where the music ends. Run-out turns catch a little light. Closed lock groove just outside the label. | should | Draw the run-out as a 1 px spiral at #2A2A2E, 8 to 10 turns, ending at 62 mm radius from the centre (about 116 px at the 820 px size, scaled with the record). Keep the end-of-music ring at 1 px #3A3A3E. |
| 3.9 | Stylus and tonearm | A round 14 px blue or orange dot with a white outline, at 12 o'clock on both decks (A at 510,182; B at 1410,215). No arm. | Reference shows a yellow wedge, about 70 x 30 px, pointing at the groove, at roughly 1 o'clock. | must | Replace the dot with a wedge, #F5D142, 70 x 30 px, tip on the playing groove, 1 o'clock rest. Keep the deck colour out of it. |
| 3.10 | Cues and loops | Deck A has a full 4 px opaque green ring (#55B96E) around the whole record. Deck B has none. One stray red pixel at (320,879). | Cues: 2 x 2 px dots, main #EBEBF0, hot cues #E64646 and so on. Loops: a 1 px line along the grooves at 50 % opacity, #5AEB82 on, #467D69 off. | must | Draw loops as an arc covering only the loop span, 1 px, 50 % alpha. Draw cues as 2 x 2 px dots. Check the stray red and white specks are real cues, not noise. |
| 3.11 | Text and typography | File name: 14 px grey (#B5B5B5), centred, tucked 15 px under the record, touching the bottom of the disc. | Reference: small, dim (#6A6A70), left-aligned at the cell bottom-left, 15 px, clear of the record. | should | Left-align at x = cell left + 8. Baseline 16 px above the meter. Colour #7A7A82. Truncate with an ellipsis, never clip. |
| 3.12 | Text and typography | Deck letters A and B: 24 px, thin, in the deck colour at the top-left. | Reference: small deck number in its deck colour, top-left. | nice | Fine as is. Use a 700 weight and 28 px so it reads from a distance. |
| 3.13 | Colour | Background flat navy (#141824). Status strip lighter navy. | Reference is near-black (#0B0B10) behind and between the records. | should | Set the background to #0B0B10 and the strip to #0F0F14. |
| 3.14 | Chrome | Level meter is a 23 px tall solid bright green (#55C96B) bar, with a dark track. It looks like a progress bar. | Spec: "a small level meter under each record". | must | Make it 6 px high, segmented (about 24 steps, green to amber to red at the top), driven by channel level. A separate 2 px position line is optional. |
| 3.15 | Chrome | CRATE button is greyed and nearly invisible at the bottom-left. | A visible way to open the crate (spec section 7). | should | Draw the button with a 1 px #3A3A42 outline and #C8C8D0 text. Active state in accent colour. |
| 3.16 | Other | No page arrows. No hide-text option shown. | Arrows to page decks when there are more decks than fit (4-up). | nice | Add < and > at 24 px, in the cell corners, shown only with more than the fitting decks. |

## Skin 1 (photo-real)

| # | Area | What the preview does | What the reference or spec wants | Sev | Concrete fix |
|---|---|---|---|---|---|
| 1.1 | Layout | Decks at y 159 to 686, left x 11 to 691, mixer 699 to 1006, right 1014 to 1694. Canvas 1706 x 926. | Approved image is 1706 x 960, with a 35 px header (HARVESTA, Essential, Extended, Vinyl, NFC status) and decks at y 193 to 719. | should | Add the 35 px header, or confirm it is dropped. Shift decks to y 193. Keep the status strip clear of the deck bottoms. |
| 1.2 | Record realism | The record is smaller than the platter. A dark gap shows between the record edge and the gold ring. It has heavy banding. | Mock-up: the record fills the slipmat, grooves with soft sheen. | should | Make the record diameter 470 px on the 680 px deck (96 % of the inner ring). Apply the shared groove finish from 3.6 and 3.7. |
| 1.3 | Label | A flat beige-grey (#C8C4B8) disc 140 px wide with a black spindle dot. No text. | Mock-up: a red (#B52A31) label with "Track title", "Artist" and "33 1/3 RPM" in white; the spindle is a small pale dot. Cover art when present. | must | Draw the label at 140 px. Cover art if present. Otherwise red #B52A31 with white 14 px bold title, 11 px artist, 11 px "33 1/3 RPM". Spindle 6 px #D9D9D9. |
| 1.4 | Grooves and lighting | Left and right decks look different. B has a lit ring low down. A is flat. | One finish, two decks, one light direction. | must | As for 3.6 and 3.7. |
| 1.5 | Stylus and tonearm | The tone arm sits parked in the base picture, as in the photo. The stylus marker is a round dot on the record at 12 o'clock. The arm never reaches the record. | Spec section 4: the arm moves from the outer groove to the inner groove along a 1200 arc. | must | Cut the arm out of the base picture into a layer. Pivot at about (585, 285) on the deck (the circle by the cartridge base). Rotate from about 18 degrees (outer groove) to 31 degrees (inner groove). Cartridge tip lands on the playing groove. |
| 1.6 | Stylus and tonearm | A round blue or orange marker, 14 px, at the top of the record. | Cues show as small marks, not a fat dot. | should | Remove the dot. The stylus is the real cartridge tip. Show the deck colour only on the deck letter. |
| 1.7 | Cues and loops | Deck A shows a 4 px solid green ring (#55C96B) around the record. | Loops: 1 px line at 50 % alpha. The mock-up shows small yellow, green and amber rectangles about 40 x 16 px for cues. | must | Same fix as 3.10. Resolve the mock-up/spec difference (see question 2). |
| 1.8 | Text and typography | The deck letter A and B (about 24 px, blue and orange) sits on top of the gold cue puck at the top-left (83, 232). | A clean area on the white plate. | must | Move to the white plate beside the puck, or drop the letter on skin 1 and show the deck colour as a small LED. Keep the letter off the puck. |
| 1.9 | Text and typography | File name "k A.mp3" is clipped at the left and overlaps the gold platter edge and white plate (about 150 x 14 px at 270, 643). | Nothing there in the approved image. | must | Remove it from the platter. Show the file name on the plate under the Harvesta wordmark, or in a strip below the decks. Never clip. |
| 1.10 | Chrome | A 150 x 10 px bright green bar (#55C96B) sits across the lower platter at y 643. It covers the gold ring. | Nothing in the approved image. | must | Delete it. Show position as a thin arc on the platter rim or as the arm angle. |
| 1.11 | Chrome | Status strip (40 px, from y 886) with a greyed CRATE button. | Spec section 3: a thin strip. | nice | As 3.15. Make it 28 px and keep text at 13 px #9A9AA2. |
| 1.12 | Other | The left deck's slipmat wordmark is hidden by the record. The right deck's slipmat wordmark is not shown at all. | Muted felt wordmark on the slipmat (spec section 3). | nice | Fine while a record is on. With no record loaded, show the "Harvesta" slipmat with its mirrored reflection, as in the mock-up. |
| 1.13 | Mixer | Looks right: Harvesta mark, gold plate, knobs, meter, faders. Static in the preview. | Gold Vestax-style template, no logo. Moving layers: knobs, faders, meters, cue lights (spec section 3). | should | Prove the moving layers work (level meter, fader caps, signal light) before signing off. Check meters clip at the top, not above it. |
| 1.14 | Colour | Backdrop is the dark wood. Matches the mock-up. | Same. | nice | None. |
| 1.15 | Chrome | The red strobe glow at the left of the platter matches the mock-up. | Same. | nice | None. |

## The 10 most important fixes, in order

1. Remove the progress bar and clipped file name from the skin 1 platter (1.9, 1.10).
2. Make the tone arm a rotating layer that reaches the groove (1.5).
3. Use one shared record finish, with no banding and no hot highlights (3.6, 3.7, 1.4).
4. Clean the disc edge: anti-aliased, a thin lit lip, no speckle (3.5).
5. Replace the labels: cover art or a proper plain label, no third-party logo (3.3, 1.3).
6. Fix loops and cues: 1 px loop arc at 50 %, 2 x 2 px cue dots (3.10, 1.7).
7. Replace the round dot with the yellow wedge stylus on skin 3 (3.9).
8. Centre and scale the skin 3 records in equal cells (3.1, 3.2).
9. Make the skin 3 level meter small and segmented, not a progress bar (3.14).
10. Move the deck letters off the gold puck on skin 1, and fix the header and vertical offset (1.8, 1.1).

## Questions for the user

1. Skin 3: should records bleed off the edge of the screen like the reference, or sit fully inside it? Bleeding looks closer to the reference but hides the rim and the cues at the edge.
2. Skin 1: the approved mock-up shows chunky yellow and green cue bars, but the spec says 2 x 2 px dots. Which do you want?
3. Skin 1: is the 35 px HARVESTA header with the Essential, Extended and Vinyl tabs part of Vinyl mode, or only part of the mock-up?
