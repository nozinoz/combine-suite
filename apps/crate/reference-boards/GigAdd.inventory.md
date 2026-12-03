# GigAdd: inventory

Checklist DEV3 builds against. The board GigAdd.dc.html is the standard; wording is verbatim. Static board (no script state). Both options are approved (1 Dec) and both are built.

## Page
1. Title "How songs get into a gig track list" (t1); sub "Both options are approved (1 Dec)."
2. Two columns side by side: Option A (left), Option B (right). Each: heading + caption, then a 470 px high framed area (1px line, radius 10, page bg).

## Option A · on the Library page
Caption: Select songs in the Library, then use "Add to a gig list". A small dialog picks the gig, the slot and the list.
Heading: "Option A · on the Library page".

Selection bar (44 px, bar colour, bottom line):
1. Chip "2 selected".
2. Primary small button "Add to a gig list".
3. Small button "Clear".
4. Right-aligned sub "Library · All tracks".

Library rows (32 px each; checkbox, title (flex), artist 130 px, key 40 px green, BPM 40 px, length 50 px):
1. ☑ (checked, row highlighted selected) Sample track 12 | Artist 12 | 8A | 124 | 6:33
2. ☑ (checked, selected) Sample track 14 | Artist 14 | 8A | 122 | 6:02
3. ☐ Sample track 15 | Artist 15 | 10A | 126 | 7:19
4. ☐ Sample track 16 | Artist 16 | 9A | 127 | 6:57
5. ☐ Sample track 18 | Artist 18 | 9B | 125 | 5:48

Dialog "Add to a gig list" (role dialog, 460 px wide, panel bg, radius 12, shadow, over the rows):
1. Header: title "Add to a gig list", sub "2 tracks", close button "×" (aria-label Close) right.
2. Field "Gig" (full width drop-down): "Sample wedding and party · 6 Dec" with "▾".
3. Field "Slot" (drop-down, half width): amber dot "●" + "Evening" with "▾".
4. Field "Track list" (drop-down, half width): "Party opener" with "▾".
5. Footer (top line): "Cancel" button, primary "Add 2 tracks" button, right-aligned.

## Option B · inside the track list
Caption: Open a track list in the slot, press "+ Add songs", and pick songs from a search over the Library.
Heading: "Option B · inside the track list".

Slot card (380 px wide, panel bg, radius 10, amber 3 px top border):
1. Slot header (bar bg): drag handle "⋮⋮", name "Evening" (15 px, medium), "⋯" small icon button; second line sub "19:00 – 23:00".
2. Track list box (bar bg, 1px line, radius 8):
   - Header: "▾", "Party opener", right sub "28 · 1:50".
   - Row: Sample track 21 | 8A (green) | 124
   - Row: Sample track 22 | 9A (green) | 125
   - Dashed small button "+ Add songs" (accent text).
3. Below the box, two dashed small buttons side by side: "+ Track list" and "+ From rules" (accent text).

Dialog "Add songs" (role dialog, aria-label "Add songs to Party opener", 520 px wide):
1. Header: title "Add songs", sub "Party opener", close "×".
2. Search input with "⌕": "Search the library".
3. Result rows (32 px; title · artist (flex), length 50, key 28 green, BPM 34, action 80 right-aligned):
   - Sample track 12 · Artist 12 | 6:33 | 8A | 124 | green pill "in this list" (no + button)
   - Sample track 14 · Artist 14 | 6:02 | 8A | 122 | "+" small button
   - Sample track 15 · Artist 15 | 7:19 | 10A | 126 | "+" small button
   - Sample track 16 · Artist 16 | 6:57 | 9A | 127 | "+" small button
4. Footer: sub "Each + adds the song to the end of the list."; primary button "Done" on the right.

## Behaviour
1. Static: no script; the text states the behaviour (Option A dialog adds the selected tracks to chosen gig/slot/list; "+" appends to end of the list; a track already in the list shows "in this list" instead of "+").
