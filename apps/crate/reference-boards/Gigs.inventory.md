# Gigs: inventory

Checklist DEV3 builds against. The board (Gigs.dc.html, canvas title "CURATED: Gigs: library of gigs and templates") is the standard; the board is static (no script states).

## Shared shell (same on every Crate board)
1. Top bar 40 px: Crate mark placeholder (14 px dashed square), word "Crate" (Helvetica Neue Light 16 px); right side: red pill "Harvesta live · heavy jobs paused", button "This laptop · C:\CrateLibrary", button "Open Harvesta".
2. Rail 80 px, icon + label, in order: ⌂ Home, ♪ Library, ⇩ Import, ⌕ Get music, ⚡ Organise, ▶ Gigs (selected on this board), ⇪ Export, ⚙ Prefs; at the bottom "Edit · View".
3. Footer 36 px: green dot "Import done: 3,311 of 3,311 tracks, 0 skipped, 14 marked unverified"; "Backup made before import · 27 Nov 13:02"; right: "Pre-listen · nothing playing · Headphones (cue)".

## Left tree (240 px)
1. "All gigs" 16 (selected).
2. "Upcoming" 2.
3. "Past" 13.
4. "Drafts" 1.
5. "Templates" 4.
6. Heading "GROUPS".
7. "Weddings" 6.
8. "Club nights" 7.
9. "Private parties" 3.

## Tab strip (40 px)
1. Tab "≡ Library" (selected look on this board).
2. Tab "Sample wedding and party · 6 Dec" with ×.
3. Tab "Martin and Jenna's wedding · 22 Nov" with ×.
4. "+" button (aria-label "New gig").

## Page title row (64 px)
1. Title "Gigs".
2. Sub "Your library of gigs and templates".
3. Switch "Cards" (on) | "List".
4. Button "New from template".
5. Primary button "+ New gig".

## Section "UPCOMING" (4-column card grid, 16 px gap)
Each gig card: top strip of slot colours (8 px, flex 3/4/4/4: blue #4C9AFF, green #5CC98A, orange #E3A24A, red #F28B82), then name, date · venue, grey line, status pill, "Open" button.
1. Card "Sample wedding and party" · "6 Dec · Sample venue" · "From Wedding · 15 h · 4 slots · 212 tracks" · amber pill "4 to fix" · "Open".
2. Card "Club night" · "13 Dec · Sample club" · "From Club night · 6 h · 2 slots · 88 tracks" · green pill "ready" · "Open".
3. Dashed card "+ New gig" (centred, muted).

## Section "PAST, WITH EVERY SONG THAT PLAYED"
1. Card "Martin and Jenna's wedding" · "22 Nov · Sample venue" · "From Wedding · 14 h · 4 slots" · green pill "187 songs played" · "Open"; blue 2 px outline (selected).
2. Card "Sample venue night" · "8 Nov · Sample venue" · "From Club night · 5 h · 2 slots" · green pill "96 songs played" · "Open".
3. Card "Birthday, Sample hall" · "25 Oct · Sample hall" · "From Birthday · 6 h · 3 slots" · green pill "112 songs played" · "Open".
4. Card "Garden party" · "11 Oct · Sample garden" · "From Blank · 4 h · 1 slot" · green pill "60 songs played" · "Open".

## Section "TEMPLATES" (dashed-border cards)
Each: name, slot chips (grey), grey line, primary small "Use template" and small "Edit".
1. "Wedding": chips Warm-up, Afternoon, Evening, Peak time; "4 slots · 15 h · used 6 times".
2. "Club night": chips Opening, Main, Closing; "3 slots · 6 h · used 7 times".
3. "Birthday": chips Arrival, Party, Late; "3 slots · 6 h · used 3 times".
4. "Blank": chip "One slot"; "start from nothing".

## Right panel "SELECTED GIG" (340 px)
1. Header: label "SELECTED GIG", "past", collapse button "›" (title "Collapse panel (Ctrl+B)").
2. Name "Martin and Jenna's wedding".
3. Slot colour strip (10 px).
4. Facts (label | value): Date | 22 Nov; Venue | Sample venue; From template | Wedding; Played | 187 songs in 14 h; Busiest slot | Peak time, 71 songs; Most played key | 8A.
5. Primary button "Open the gig profile".
6. Button "Use as basis for a new gig".
7. Button "Save as template".

## Behaviour
1. Static board: no switches work. Cards/List switch shows "Cards" on; List view is not drawn.
2. One past card is shown selected (blue outline); the right panel follows the selection.
