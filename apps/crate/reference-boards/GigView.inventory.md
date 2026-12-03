# GigView: inventory

Checklist DEV3 builds against. The board (GigView.dc.html, canvas title "CURATED: A gig: slot headers are the editable column headers (first being renamed, third with its menu)") is the standard; the board is static.

## Shared shell
Top bar, rail (Gigs selected), footer: as on Gigs.inventory.md.

## Tab strip
1. "≡ Library".
2. "Sample wedding and party · 6 Dec" × (selected look).
3. "Martin and Jenna's wedding · 22 Nov" ×.
4. "+" (New gig).

## Page title row (64 px)
1. Title "Sample wedding and party" with dashed underline (editable name).
2. Pill "Upcoming · 6 Dec".
3. Pill "Sample venue".
4. Pill "From template: Wedding".
5. Buttons right: "Save as template", "Save gig", primary "Make gig copy".

## Summary strip
1. "12:00 – 03:00" / "the night".
2. "15 h" / "four slots".
3. "9" / "track lists".
4. "212" / "tracks".
5. "4" / "to fix".
6. Right: "Energy across the night, slot by slot".

## Energy bars (one block per slot, widths flex 3/4/4/4, 6 bars each, right padding 162 px)
1. Warm-up (blue), "12:00 – 15:00"; bar heights 15, 15, 18, 18, 21, 21.
2. Afternoon (green), "15:00 – 19:00"; 18, 18, 21, 21, 21, 24.
3. Evening (orange), "19:00 – 23:00"; 21, 24, 24, 27, 27, 30.
4. Peak time (red), "23:00 – 03:00"; 30, 30, 33, 33, 33, 27.

## Slot columns (the slot header is the editable column header)
Each column: header with 3 px coloured top border, drag handle "⋮⋮" (title "Drag to reorder"), slot name, "⋯" slot menu button (aria-label "Slot menu"); second line: time range with dashed underline (editable), right "N tracks · BPM a–b". Body: track-list cards (▸ collapsed / ▾ open, name, "count · duration"), then two dashed buttons "+ Track list" and "+ From rules" (second in accent text colour).
1. Column 1, Warm-up (blue), width flex 3. Name is in rename state: text field with blue border and glow, caret after "Warm-up". "12:00 – 15:00", "42 tracks · BPM 118–122". Lists: "Doors and arrivals" 24 · 1:40; "Lunch background" 18 · 1:10.
2. Column 2, Afternoon (green), flex 4. "15:00 – 19:00", "30 tracks · BPM 120–124". Lists: "Dinner quiet" 30 · 2:00; "Speeches and toasts" 12 · 0:40.
3. Column 3, Evening (orange), flex 4. "19:00 – 23:00", "48 tracks · BPM 122–126". Slot menu open (200 px, right-aligned under the header), items in order: Rename; Change times…; Move left; Move right; Duplicate slot; Remove slot (red). No separators. Lists: "Party opener" 28 · 1:50; "First dance set" 20 · 1:20; "Floor fillers" 30 · 1:40.
4. Column 4, Peak time (red), flex 4. "23:00 – 03:00", "92 tracks · BPM 124–128". Lists: "Peak hour" ▾ open, 38 · 2:30, with 4 rows (time 23:00 | name | key green | BPM): Sample track 10, 11, 12, 13, each "8A" "124"; "Late melodic" ▸ 34 · 2:10; "Closer" ▸ 20 · 0:30.
5. Right: dashed 150 px block "+ Add slot" (accent text).

## Right panel "GIG CHECK" (340 px)
1. Header: "GIG CHECK", amber "4 to fix", collapse "›".
2. ✓ (green) "All 212 files found".
3. ! (amber) "4 tracks unanalysed" / "BPM, key and grid missing" + "Fix".
4. ! "List "Closer" is short" / "20 of 30 minutes" + "Fix".
5. ! "Key clash at Evening to Peak time" / "8A into 3B" + "Fix".
6. ! "3 tracks without cues" / "Peak hour" + "Fix".
7. ✓ "No duplicates across lists".
8. ✓ "Stems ready for 52 tracks".
9. Divider, section "Gig library copy": "All track lists, frozen for the gig laptop."; Tracks | 212 + 40 spares · 7.9 GB; Send to | Gig laptop over your network.

## Behaviour
1. Static board; states drawn: Warm-up name being renamed, Evening slot menu open, Peak hour list expanded.
2. Dashed underlines mark editable text (title, slot names, times).
