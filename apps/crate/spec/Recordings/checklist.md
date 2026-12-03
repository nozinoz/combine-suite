# Recordings: checklist

The Recordings shelf inside Library: recording list, tracklist and the Recording panel. Approved 30 Nov.

Board: board.dc.html (the standard). Wording: strings.md. Status values: TODO, DONE, FAIL. All rows start at TODO.


### Shell (same on every page)

| ID | Item | Where decided | Status |
|---|---|---|---|
| REC-001 | Top bar is 40 px high: a 14 px dashed square mark placeholder, then the word "Crate" in thin Helvetica Neue 16 px | - | BUILT |
| REC-002 | Top bar right side, in order: a red pill with a red dot reading "Harvesta live · heavy jobs paused"; small button "This laptop · C:\CrateLibrary"; small button "Open Harvesta" | - | BUILT |
| REC-003 | Rail is 80 px wide with tiles 66 x 58, icon above label, in this order: ⌂ "Home", ♪ "Library", ⇩ "Import", ⌕ "Get music", ⚡ "Organise", ▶ "Gigs", ⇪ "Export", ⚙ "Prefs" | User 29 Nov: "home and preferences are always visible" and "right click to edit is enough"; User 29 Nov: "I want the section rail editable menu on the left" | BUILT |
| REC-004 | The "Library" rail tile is selected (blue-grey fill, white text); the others have grey text and no fill | - | BUILT |
| REC-005 | Rail bottom shows "Edit · View" in small grey text | - | BUILT |
| REC-006 | Footer is 36 px high: a green dot and "Import done: 3,311 of 3,311 tracks, 0 skipped, 14 marked unverified"; then grey "Backup made before import · 27 Nov 13:02"; right-aligned grey "Pre-listen · nothing playing · Headphones (cue)" | - | BUILT |

### Library tree in Recordings mode

| ID | Item | Where decided | Status |
|---|---|---|---|
| REC-007 | Mode buttons "Tracks", "Recordings" (selected), "Sounds" | - | BUILT |
| REC-008 | Label "Recordings"; row ● "22 Nov, Sample venue" 3:12:40 (selected) | - | BUILT (list rows from the WAV files in <library>Recordings, newest first, with date, name and length; the place is not known: Harvesta writes none; recordings.rs tests) |
| REC-009 | Row ● "15 Nov, Sample club" 2:05:10 | - | BUILT (list rows from the WAV files in <library>Recordings, newest first, with date, name and length; the place is not known: Harvesta writes none; recordings.rs tests) |
| REC-010 | Row ● "8 Nov, rehearsal" 48:22 | - | BUILT (list rows from the WAV files in <library>Recordings, newest first, with date, name and length; the place is not known: Harvesta writes none; recordings.rs tests) |

### Page title row

| ID | Item | Where decided | Status |
|---|---|---|---|
| REC-011 | Title "Recordings"; sub "Tracklist · 22 Nov, Sample venue" | User 27 Nov: Harvesta mix recordings are recorded into C:\CrateLibrary\Recordings and visible in Crate | DIMMED (no source data yet: title and sub line built, the place is not known) |
| REC-012 | Buttons in order: "Open in editor", "Save .cue sheet", "Export as MP3 for sharing", primary "Make a playlist from it" | - | DIMMED (no source data yet: drawn as on the board, empty or dimmed; Harvesta writes no tracklist or waveform data) |

### Body

| ID | Item | Where decided | Status |
|---|---|---|---|
| REC-013 | Waveform panel 90 px high with about 190 blue bars of varying height (accessible name "Recording waveform") | - | DIMMED (no source data yet: drawn as on the board, empty or dimmed; Harvesta writes no tracklist or waveform data) |
| REC-014 | Tracklist card with columns "Time" 100 px, "Title", "Artist", "Key" 80 px | - | DIMMED (no source data yet: drawn as on the board, empty or dimmed; Harvesta writes no tracklist or waveform data) |
| REC-015 | Row 1: 00:00 / Sample track 01 / Artist 01 / 8A | - | DIMMED (no source data yet: drawn as on the board, empty or dimmed; Harvesta writes no tracklist or waveform data) |
| REC-016 | Row 2: 06:41 / Sample track 02 / Artist 02 / 9A | - | DIMMED (no source data yet: drawn as on the board, empty or dimmed; Harvesta writes no tracklist or waveform data) |
| REC-017 | Row 3: 13:50 / Sample track 03 / Artist 03 / 8A | - | DIMMED (no source data yet: drawn as on the board, empty or dimmed; Harvesta writes no tracklist or waveform data) |
| REC-018 | Row 4: 19:55 / Sample track 07 / Artist 07 / 7A | - | DIMMED (no source data yet: drawn as on the board, empty or dimmed; Harvesta writes no tracklist or waveform data) |
| REC-019 | Row 5: 26:40 / Sample track 10 / Artist 10 / 9B | - | DIMMED (no source data yet: drawn as on the board, empty or dimmed; Harvesta writes no tracklist or waveform data) |
| REC-020 | Cells after Time are grey | - | DIMMED (no source data yet: drawn as on the board, empty or dimmed; Harvesta writes no tracklist or waveform data) |

### Right panel "Recording" (340 px)

| ID | Item | Where decided | Status |
|---|---|---|---|
| REC-021 | Header label "Recording" and a button "›" (accessible name "Collapse panel", tooltip "Collapse panel (Ctrl+B)") | User 29 Nov: right-side panel collapsible on every screen; Q-20: collapses and reopens, state kept after a restart | BUILT |
| REC-022 | Facts: Date "22 Nov"; Place "Sample venue"; Length "3:12:40"; Tracks found "41 of 44"; Format "WAV 24-bit" | - | DIMMED (no source data yet: Date, Length and Format from the file; Place and Tracks found drawn as "–") |
| REC-023 | Card text "Drag a recording onto a Remix Deck in Harvesta, or into Forage." | - | BUILT |

### Empty versions

| ID | Item | Where decided | Status |
|---|---|---|---|
| REC-024 | With no recordings the tree shows "No recordings yet" and the tracklist "Select a recording to see its tracks" (see EMP-018, EMP-019) | User 27 Nov (Q4): panels with no information are shown empty, never hidden, "so we know what we're looking at" | BUILT |
