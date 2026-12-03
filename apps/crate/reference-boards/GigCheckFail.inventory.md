# GigCheckFail: inventory

Checklist DEV3 builds against. The board GigCheckFail.dc.html is the standard; wording is verbatim. Static board (no script state): a gig page with the Gig check panel showing failing rows, one slot menu open and one slot title being renamed.

## Shared shell (same as every Crate page)
1. Top bar 40 px: mark placeholder (dashed 14 px square), wordmark "Crate"; right: red pill "Harvesta live · heavy jobs paused", small button "This laptop · C:\CrateLibrary", small button "Open Harvesta".
2. Left rail 80 px: Home ⌂, Library ♪, Import ⇩, Get music ⌕, Organise ⚡, Gigs ▶ (selected here), Export ⇪, Prefs ⚙; bottom "Edit · View".
3. Footer 36 px: green dot "Import done: 3,311 of 3,311 tracks, 0 skipped, 14 marked unverified"; "Backup made before import · 27 Nov 13:02"; right "Pre-listen · nothing playing · Headphones (cue)".

## Tab strip (40 px, bar colour)
1. "≡ Library" (inactive tab).
2. "Sample wedding and party · 6 Dec" with "×" (active tab, page-bg colour, line border).
3. "Martin and Jenna's wedding · 22 Nov" with "×" (inactive).
4. Small icon button "+" (aria-label "New gig").

## Gig header (64 px)
1. Gig name "Sample wedding and party" (t1, dashed underline = editable).
2. Pills: "Upcoming · 6 Dec", "Sample venue", "From template: Wedding".
3. Right buttons: "Save as template", "Save gig", primary "Make gig copy".

## Summary strip
1. Stat blocks (value 18 px, caption sub): "12:00 – 03:00" / "the night"; "15 h" / "four slots"; "9" / "track lists"; "212" / "tracks"; "6" / "to fix".
2. Right sub: "Energy across the night, slot by slot".
3. Energy bars: four groups, six bars each, 34 px high area, right padding 162 px, flex widths 3 : 4 : 4 : 4:
   - "Warm-up" (blue #4C9AFF) "12:00 – 15:00"; bar heights 15,15,18,18,21,21.
   - "Afternoon" (green #5CC98A) "15:00 – 19:00"; 18,18,21,21,21,24.
   - "Evening" (amber #E3A24A) "19:00 – 23:00"; 21,24,24,27,27,30.
   - "Peak time" (red #F28B82) "23:00 – 03:00"; 30,30,33,33,33,27.

## Slot columns (four slots + add column)
Each slot: panel card with coloured 3 px top border; header (bar bg): drag handle "⋮⋮" (title "Drag to reorder", grab cursor), slot name, "⋯" slot menu button (aria-label "Slot menu"); second line: time range (dashed underline = editable) left, "N tracks · BPM a–b" right. Body: track-list boxes (▸ collapsed or ▾ expanded, name, right "count · length"), then two dashed buttons "+ Track list" and "+ From rules" (second in accent text).

1. Warm-up (blue, flex 3): name is being renamed: input with accent border and glow, text "Warm-up" and a text cursor. Times "12:00 – 15:00". "42 tracks · BPM 118–122". Lists: "Doors and arrivals" "24 · 1:40"; "Lunch background" "18 · 1:10". Both ▸.
2. Afternoon (green, flex 4): "15:00 – 19:00"; "30 tracks · BPM 120–124". Lists: "Dinner quiet" "30 · 2:00"; "Speeches and toasts" "12 · 0:40".
3. Evening (amber, flex 4): "19:00 – 23:00"; "48 tracks · BPM 122–126". Slot menu open (200 px, items in order): "Rename", "Change times…", "Move left", "Move right", "Duplicate slot", "Remove slot" (red). Lists: "Party opener" "28 · 1:50"; "First dance set" "20 · 1:20"; "Floor fillers" "30 · 1:40".
4. Peak time (red, flex 4): "23:00 – 03:00"; "92 tracks · BPM 124–128". List "Peak hour" ▾ expanded "38 · 2:30" with 4 rows (time 40 px muted, title, key green, BPM): 23:00 Sample track 10 8A 124; 23:00 Sample track 11 8A 124; 23:00 Sample track 12 8A 124; 23:00 Sample track 13 8A 124. Then collapsed "Late melodic" "34 · 2:10"; "Closer" "20 · 0:30".
5. "+ Add slot": 150 px dashed-border column, accent text.

## Gig check panel (right, 340 px)
1. Header: label "Gig check"; amber "6 to fix"; collapse button "›" (aria-label "Collapse panel", title "Collapse panel (Ctrl+B)").
2. Failing rows (amber "!" then title, sub line, small "Fix" button):
   - "1 file missing" / "C:\Music\Deep house\Sample track 21.flac" / Fix
   - "4 tracks unanalysed" / "BPM, key and grid missing" / Fix
   - "List "Closer" is short" / "20 of 30 minutes" / Fix
   - "Key clash at Evening to Peak time" / "8A into 3B" / Fix
   - "3 tracks without cues" / "Peak hour" / Fix
   - "1 track in two lists" / "Sample track 12 · Party opener, Floor fillers" / Fix
3. Pass row (green "✓"): "Stems ready for 52 tracks" (no button).
4. Divider, then card "Gig library copy": sub "All track lists, frozen for the gig laptop."; grid "Tracks" "212 + 40 spares · 7.9 GB"; "Send to" "Gig laptop over your network".

## Behaviour
1. Static: no script. Implied by drawing: slot menu items listed above; Fix buttons per failing row; names and times editable (dashed underline).
