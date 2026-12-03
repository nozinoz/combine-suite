# Gigs checklist

Gig library: upcoming and past gigs as cards, templates, and the selected-gig panel.

Source of truth: board.dc.html in this folder (strings.md has the wording). Status starts at TODO.

| ID | Item | Where decided | Status |
|---|---|---|---|
| GIG-001 | Top bar is 40 px: dashed 14 px mark placeholder, the word "Crate" (Helvetica Neue Light 16 px); right side: red pill "Harvesta live · heavy jobs paused", buttons "This laptop · C:\CrateLibrary" and "Open Harvesta" | - | BUILT |
| GIG-002 | Rail is 80 px wide, in order: ⌂ Home, ♪ Library, ⇩ Import, ⌕ Get music, ⚡ Organise, ▶ Gigs, ⇪ Export, ⚙ Prefs; "Edit · View" at the bottom; "Gigs" is the selected item | - | BUILT |
| GIG-003 | Footer is 36 px: green dot "Import done: 3,311 of 3,311 tracks, 0 skipped, 14 marked unverified"; "Backup made before import · 27 Nov 13:02"; right side "Pre-listen · nothing playing · Headphones (cue)" | - | BUILT |
| GIG-004 | Left tree is 240 px wide; first row "All gigs" with count 16, selected | 30 Nov (ROADMAP): user APPROVED "gig library (upcoming, past, templates)" | BUILT (tree filters the cards; groups = templates the gigs were made from) |
| GIG-005 | Left tree row "Upcoming" with count 2 | 30 Nov (ROADMAP): user APPROVED "gig library (upcoming, past, templates)" | BUILT (tree filters the cards; groups = templates the gigs were made from) |
| GIG-006 | Left tree row "Past" with count 13 | 30 Nov (ROADMAP): user APPROVED "gig library (upcoming, past, templates)" | BUILT (tree filters the cards; groups = templates the gigs were made from) |
| GIG-007 | Left tree row "Drafts" with count 1 | 30 Nov (ROADMAP): user APPROVED "gig library (upcoming, past, templates)" | BUILT (tree filters the cards; groups = templates the gigs were made from) |
| GIG-008 | Left tree row "Templates" with count 4 | 30 Nov (ROADMAP): user APPROVED "gig library (upcoming, past, templates)" | BUILT (tree filters the cards; groups = templates the gigs were made from) |
| GIG-009 | Left tree heading "GROUPS" | 30 Nov (ROADMAP): user APPROVED "gig library (upcoming, past, templates)" | BUILT (tree filters the cards; groups = templates the gigs were made from) |
| GIG-010 | Group row "Weddings" 6 | 30 Nov (ROADMAP): user APPROVED "gig library (upcoming, past, templates)" | BUILT (tree filters the cards; groups = templates the gigs were made from) |
| GIG-011 | Group row "Club nights" 7 | 30 Nov (ROADMAP): user APPROVED "gig library (upcoming, past, templates)" | BUILT (tree filters the cards; groups = templates the gigs were made from) |
| GIG-012 | Group row "Private parties" 3 | 30 Nov (ROADMAP): user APPROVED "gig library (upcoming, past, templates)" | BUILT (tree filters the cards; groups = templates the gigs were made from) |
| GIG-013 | Tab strip (40 px) starts with the tab "≡ Library" in the selected look | - | BUILT |
| GIG-014 | Second tab reads "Sample wedding and party · 6 Dec" with a "×", not selected | - | BUILT |
| GIG-015 | Third tab reads "Martin and Jenna's wedding · 22 Nov" with a "×", not selected | - | BUILT |
| GIG-016 | A "+" button ends the strip (aria-label "New gig") | - | BUILT |
| GIG-017 | Page title row (64 px) shows the title "Gigs" and the sub "Your library of gigs and templates" | 30 Nov (ROADMAP): user APPROVED "gig library (upcoming, past, templates)" | BUILT |
| GIG-018 | Switch with "Cards" (on) and "List"; List view is not drawn | 30 Nov (ROADMAP): user APPROVED "gig library (upcoming, past, templates)" | BUILT |
| GIG-019 | Button "New from template" on the right | 30 Nov (ROADMAP): user APPROVED "gig library (upcoming, past, templates)" | BUILT |
| GIG-020 | Primary button "+ New gig" on the right | 30 Nov (ROADMAP): user APPROVED "gig library (upcoming, past, templates)" | BUILT |
| GIG-021 | Section label "UPCOMING" over a 4-column card grid with 16 px gap | 30 Nov (ROADMAP): user APPROVED "gig library (upcoming, past, templates)" | BUILT |
| GIG-022 | Upcoming card 1: top strip of slot colours (8 px; blue #4C9AFF, green #5CC98A, orange #E3A24A, red #F28B82, flex 3/4/4/4), name "Sample wedding and party", "6 Dec · Sample venue", grey line "From Wedding · 15 h · 4 slots · 212 tracks", amber pill "4 to fix", button "Open" | 30 Nov (ROADMAP): user APPROVED "gig library (upcoming, past, templates)" | BUILT (pill from the real Gig check) |
| GIG-023 | Upcoming card 2: name "Club night", "13 Dec · Sample club", grey line "From Club night · 6 h · 2 slots · 88 tracks", green pill "ready", button "Open" | 30 Nov (ROADMAP): user APPROVED "gig library (upcoming, past, templates)" | BUILT (pill from the real Gig check) |
| GIG-024 | Upcoming card 3 is a dashed card "+ New gig", centred, muted | 30 Nov (ROADMAP): user APPROVED "gig library (upcoming, past, templates)" | BUILT |
| GIG-025 | Section label "PAST, WITH EVERY SONG THAT PLAYED" | 30 Nov (ROADMAP): user APPROVED "gig library (upcoming, past, templates)" | BUILT |
| GIG-026 | Past card 1: "Martin and Jenna's wedding", "22 Nov · Sample venue", "From Wedding · 14 h · 4 slots", green pill "187 songs played", "Open"; drawn selected with a blue 2 px outline | 30 Nov (ROADMAP): user APPROVED "gig library (upcoming, past, templates)" | DIMMED (no source data yet: drawn dimmed in the board's wording, dash for the count; hook in HOOKS.md) |
| GIG-027 | Past card 2: "Sample venue night", "8 Nov · Sample venue", "From Club night · 5 h · 2 slots", green pill "96 songs played", "Open" | 30 Nov (ROADMAP): user APPROVED "gig library (upcoming, past, templates)" | DIMMED (no source data yet: drawn dimmed in the board's wording, dash for the count; hook in HOOKS.md) |
| GIG-028 | Past card 3: "Birthday, Sample hall", "25 Oct · Sample hall", "From Birthday · 6 h · 3 slots", green pill "112 songs played", "Open" | 30 Nov (ROADMAP): user APPROVED "gig library (upcoming, past, templates)" | DIMMED (no source data yet: drawn dimmed in the board's wording, dash for the count; hook in HOOKS.md) |
| GIG-029 | Past card 4: "Garden party", "11 Oct · Sample garden", "From Blank · 4 h · 1 slot", green pill "60 songs played", "Open" | 30 Nov (ROADMAP): user APPROVED "gig library (upcoming, past, templates)" | DIMMED (no source data yet: drawn dimmed in the board's wording, dash for the count; hook in HOOKS.md) |
| GIG-030 | Section label "TEMPLATES"; template cards have dashed borders | 30 Nov (ROADMAP): user APPROVED "gig library (upcoming, past, templates)" | BUILT |
| GIG-031 | Template "Wedding": slot chips (grey) Warm-up, Afternoon, Evening, Peak time; grey line "4 slots · 15 h · used 6 times"; primary small "Use template" and small "Edit" | 30 Nov (ROADMAP): user APPROVED "gig library (upcoming, past, templates)" | BUILT |
| GIG-032 | Template "Club night": chips Opening, Main, Closing; "3 slots · 6 h · used 7 times"; "Use template", "Edit" | 30 Nov (ROADMAP): user APPROVED "gig library (upcoming, past, templates)" | BUILT |
| GIG-033 | Template "Birthday": chips Arrival, Party, Late; "3 slots · 6 h · used 3 times"; "Use template", "Edit" | 30 Nov (ROADMAP): user APPROVED "gig library (upcoming, past, templates)" | BUILT |
| GIG-034 | Template "Blank" is listed: chip "One slot"; "start from nothing"; "Use template", "Edit" | 2 Dec (ROADMAP, Q-60): Templates list keeps the built-in "Blank" card; other built-in templates do not ship | BUILT |
| GIG-035 | Right panel is 340 px: header label "SELECTED GIG", the word "past", collapse button "›" (title "Collapse panel (Ctrl+B)") | 30 Nov (ROADMAP): user APPROVED "gig library (upcoming, past, templates)" | BUILT |
| GIG-036 | Panel shows the name "Martin and Jenna's wedding" and a 10 px slot colour strip | 30 Nov (ROADMAP): user APPROVED "gig library (upcoming, past, templates)" | BUILT |
| GIG-037 | Panel facts: Date 22 Nov; Venue Sample venue; From template Wedding; Played "187 songs in 14 h"; Busiest slot "Peak time, 71 songs"; Most played key 8A | 30 Nov (ROADMAP): user APPROVED "gig library (upcoming, past, templates)" | DIMMED (no source data yet: drawn dimmed in the board's wording, dash for the count; hook in HOOKS.md) |
| GIG-038 | Panel buttons: primary "Open the gig profile", then "Use as basis for a new gig", then "Save as template" | 30 Nov (ROADMAP): user APPROVED "gig library (upcoming, past, templates)" | BUILT |
| GIG-039 | The panel content follows the selected past card (one card is drawn selected) | 30 Nov (ROADMAP): user APPROVED "gig library (upcoming, past, templates)" | BUILT |
| GIG-040 | Clicking "›" collapses the panel and it can be reopened (right panel collapses on every screen of the curated shell) | 29 Nov (ROADMAP): user requirement "in crate, make the right side panel collapseable." | BUILT |
