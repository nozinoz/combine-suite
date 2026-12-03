# GigProfile: inventory

Checklist DEV3 builds against. The board (GigProfile.dc.html, canvas title "CURATED: A saved gig: the profile with every song that played") is the standard; the board is static.

## Shared shell
Top bar, rail (Gigs selected), footer: as on Gigs.inventory.md.

## Tab strip
1. "≡ Library".
2. "Sample wedding and party · 6 Dec" ×.
3. "Martin and Jenna's wedding · 22 Nov" × (selected look).
4. "+" (New gig).

## Page title row
1. Title "Martin and Jenna's wedding".
2. Green pill "Played · 22 Nov".
3. Pill "Sample venue".
4. Pill "From template: Wedding".
5. Buttons right: "Export set list", "Save as template", primary "Use as basis for a new gig".

## Stat cards (6 across)
1. "187" songs played.
2. "14 h" in four slots.
3. "8A" most played key.
4. "124" average BPM.
5. "00:40" floor at its fullest.
6. "23" requests played.

## Slot columns (flex 3/4/4/4; header and list as on GigView, but no drag-rename state, no menu open, no add buttons)
Header per column: 3 px coloured top border, "⋮⋮" handle (title "Drag to reorder"), slot name with dashed underline, "⋯" (aria-label "Slot menu"); time range with dashed underline, right "N tracks · BPM a–b". Body: two pills, then rows of grid 52 px | flexible | 44 px | 44 px (time played | "Sample track N · Artist M" | key green | BPM), 32 px high, then a muted "+ N more" line.
1. Warm-up (blue): "12:00 – 15:00", "42 tracks · BPM 118–122"; pills green "47 songs played", "quiet". Rows: 12:00 Sample track 1 · Artist 1, 8A, 118; 12:13 track 2, 9A, 119; 12:26 track 3, 8B, 120; 12:39 track 4, 7A, 121; 12:52 track 5, 8A, 118; 13:05 track 6, 9A, 119; 13:18 track 7, 8B, 120; 13:31 track 8, 7A, 121; 13:44 track 9, 8A, 118. "+ 38 more".
2. Afternoon (green): "15:00 – 19:00", "30 tracks · BPM 120–124"; pills "50 songs played", "warm". Rows: 15:00 Sample track 21 · Artist 1, 8A, 121; 15:13 track 22, 9A, 122; 15:26 track 23, 8B, 123; 15:39 track 24, 7A, 124; 15:52 track 25, 8A, 121; 16:05 track 26, 9A, 122; 16:18 track 27, 8B, 123; 16:31 track 28, 7A, 124; 16:44 track 29, 8A, 121. "+ 41 more".
3. Evening (orange): "19:00 – 23:00", "48 tracks · BPM 122–126"; pills "58 songs played", "full floor". Rows: 19:00 Sample track 41 · Artist 1, 8A, 124; 19:13 track 42, 9A, 125; 19:26 track 43, 8B, 126; 19:39 track 44, 7A, 127; 19:52 track 45, 8A, 124; 20:05 track 46, 9A, 125; 20:18 track 47, 8B, 126; 20:31 track 48, 7A, 127; 20:44 track 49, 8A, 124. "+ 49 more".
4. Peak time (red): "23:00 – 03:00", "92 tracks · BPM 124–128"; pills "68 songs played", "peak 00:40". Rows: 23:00 Sample track 61 · Artist 1, 8A, 127; 23:13 track 62, 9A, 128; 23:26 track 63, 8B, 129; 23:39 track 64, 7A, 130; 23:52 track 65, 8A, 127; 00:05 track 66, 9A, 128; 00:18 track 67, 8B, 129; 00:31 track 68, 7A, 130; 00:44 track 69, 8A, 127. "+ 59 more".

## Right panel "NOTES" (340 px)
1. Header: "NOTES", "saved", collapse "›".
2. Sub "Written after the gig, kept with the profile."
3. Notes card: "Floor full from 22:30. Slow start at the dinner. Three requests for older tracks; two were not in the library (now on the want list). First dance was a request."
4. Facts: Want list | 2 added from this gig; Missing at the time | 1 track; Gig laptop | copy 21 Nov, 7.6 GB.
5. Button "Edit notes".

## Behaviour
1. Static board. Slot headers use the same editable look (dashed underline) as GigView.
2. Panel shows "saved" state; "Edit notes" opens editing (not drawn).
