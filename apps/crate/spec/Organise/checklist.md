# Organise: checklist

The Organise page: smart playlist rules, MyTag, Related tracks and the To play panel. Approved 30 Nov.

Board: board.dc.html (the standard). Wording: strings.md. Status values: TODO, DONE, FAIL. All rows start at TODO.


### Shell (same on every page)

| ID | Item | Where decided | Status |
|---|---|---|---|
| ORG-001 | Top bar is 40 px high: a 14 px dashed square mark placeholder, then the word "Crate" in thin Helvetica Neue 16 px | - | BUILT |
| ORG-002 | Top bar right side, in order: a red pill with a red dot reading "Harvesta live · heavy jobs paused"; small button "This laptop · C:\CrateLibrary"; small button "Open Harvesta" | - | BUILT |
| ORG-003 | Rail is 80 px wide with tiles 66 x 58, icon above label, in this order: ⌂ "Home", ♪ "Library", ⇩ "Import", ⌕ "Get music", ⚡ "Organise", ▶ "Gigs", ⇪ "Export", ⚙ "Prefs" | User 29 Nov: "home and preferences are always visible" and "right click to edit is enough"; User 29 Nov: "I want the section rail editable menu on the left" | BUILT |
| ORG-004 | The "Organise" rail tile is selected (blue-grey fill, white text); the others have grey text and no fill | - | BUILT |
| ORG-005 | Rail bottom shows "Edit · View" in small grey text | - | BUILT |
| ORG-006 | Footer is 36 px high: a green dot and "Import done: 3,311 of 3,311 tracks, 0 skipped, 14 marked unverified"; then grey "Backup made before import · 27 Nov 13:02"; right-aligned grey "Pre-listen · nothing playing · Headphones (cue)" | - | BUILT |

### Page title row

| ID | Item | Where decided | Status |
|---|---|---|---|
| ORG-007 | Title "Organise"; sub "Smart playlists, MyTag, related tracks and the To play list" | - | BUILT |
| ORG-008 | Right buttons "Update live" and primary "Save smart playlist" | - | BUILT (src/related.rs, src/to_play.rs, organise_page.rs) |

### Smart playlist card (left column)

| ID | Item | Where decided | Status |
|---|---|---|---|
| ORG-009 | Header "Smart playlist"; name field "Deep, 124-128, 4+ stars" 280 px wide; right-aligned green pill "211 tracks match" | User 30 Nov: Edit smart playlist dialog = Option A, the rule shown as chips under the box | BUILT |
| ORG-010 | Line "Match", small button "all", then "of these" | - | BUILT |
| ORG-011 | Rule 1: field "BPM" (160 px), operator "between" (140 px), value "124 and 128" (200 px), remove button "×" (accessible name "Remove rule") | - | BUILT |
| ORG-012 | Rule 2: "Rating", "at least", "4 stars", remove button "×" | - | BUILT |
| ORG-013 | Rule 3: "Genre", "is", "deep house", remove button "×" | - | BUILT |
| ORG-014 | Small buttons "+ Rule" and "+ Group (any of)" | - | BUILT |
| ORG-015 | Sub text: Same as search: bpm:124-128 rating:>=4 genre:"deep house" (mytag:peak OR energy:>=7) | Q-7 (user 30 Nov): search box on the C6 grammar, chips plus the canonical text line | BUILT |

### MyTag card

| ID | Item | Where decided | Status |
|---|---|---|---|
| ORG-016 | Header "MyTag"; right sub "3 tracks selected · tap to tag, Alt-click to filter" | - | BUILT |
| ORG-017 | Tag pills 28 px high in order: "peak", "opener", "vocal", "dub", "closer", "warm", "sing-along" | - | BUILT |
| ORG-018 | Small buttons "+" and "+ Tag group" after the pills | - | BUILT |

### Related card (right column)

| ID | Item | Where decided | Status |
|---|---|---|---|
| ORG-019 | Header "Related to Sample track 03"; sub "124 BPM · 8A"; right small button "Start a mashup" | - | BUILT (src/related.rs, src/to_play.rs, organise_page.rs) |
| ORG-020 | Five rows with match percent (blue), title, key (green), BPM (grey) and a "▶" button (accessible name "Pre-listen") | - | BUILT (src/related.rs, src/to_play.rs, organise_page.rs) |
| ORG-021 | Row 1: 94% / Sample track 12 / 8A / 124 | - | BUILT (src/related.rs, src/to_play.rs, organise_page.rs) |
| ORG-022 | Row 2: 91% / Sample track 27 / 9A / 123 | - | BUILT (src/related.rs, src/to_play.rs, organise_page.rs) |
| ORG-023 | Row 3: 88% / Sample track 08 / 7A / 125 | - | BUILT (src/related.rs, src/to_play.rs, organise_page.rs) |
| ORG-024 | Row 4: 85% / Sample track 31 / 8B / 124 | - | BUILT (src/related.rs, src/to_play.rs, organise_page.rs) |
| ORG-025 | Row 5: 80% / Sample track 19 / 8A / 126 | - | BUILT (src/related.rs, src/to_play.rs, organise_page.rs) |

### Right panel "To play" (340 px)

| ID | Item | Where decided | Status |
|---|---|---|---|
| ORG-026 | Header label "To play", "4 tracks" and a button "›" (accessible name "Collapse panel", tooltip "Collapse panel (Ctrl+B)") | User 29 Nov: right-side panel collapsible on every screen; Q-20: collapses and reopens, state kept after a restart | BUILT (src/related.rs, src/to_play.rs, organise_page.rs) |
| ORG-027 | Sub "What you mean to play next; shared with Harvesta." | - | BUILT (src/related.rs, src/to_play.rs, organise_page.rs) |
| ORG-028 | Row 1 (38 px): drag handle ⋮⋮, purple bar, "Sample track 07", "7A · 127" | - | BUILT (src/related.rs, src/to_play.rs, organise_page.rs) |
| ORG-029 | Row 2: ⋮⋮, green bar, "Sample track 10", "9B · 128" | - | BUILT (src/related.rs, src/to_play.rs, organise_page.rs) |
| ORG-030 | Row 3: ⋮⋮, purple bar, "Sample track 13", "9A · 124" | - | BUILT (src/related.rs, src/to_play.rs, organise_page.rs) |
| ORG-031 | Row 4: ⋮⋮, blue bar, "Sample track 16", "9A · 127" | - | BUILT (src/related.rs, src/to_play.rs, organise_page.rs) |
| ORG-032 | Label "Palettes"; text "Drop tracks into a colour while you dig; then build the night." | - | BUILT (src/related.rs, src/to_play.rs, organise_page.rs) |
| ORG-033 | Five 28 px colour squares in order: blue, green, amber, purple, red | - | BUILT (src/related.rs, src/to_play.rs, organise_page.rs) |

### Empty versions

| ID | Item | Where decided | Status |
|---|---|---|---|
| ORG-034 | Empty Smart playlist shows "No rules yet. Add a rule to see matching tracks." and empty MyTag "No tags yet" (see EMP-010 to EMP-013) | User 27 Nov (Q4): panels with no information are shown empty, never hidden, "so we know what we're looking at" | BUILT |
