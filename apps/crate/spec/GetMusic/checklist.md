# Get music: checklist

The Get music page: Soulseek search results, downloads, right-click menus and the Downloads panel. Approved 30 Nov.

Board: board.dc.html (the standard). Wording: strings.md. Status values: TODO, DONE, FAIL. All rows start at TODO.


### Shell (same on every page)

| ID | Item | Where decided | Status |
|---|---|---|---|
| GET-001 | Top bar is 40 px high: a 14 px dashed square mark placeholder, then the word "Crate" in thin Helvetica Neue 16 px | - | BUILT |
| GET-002 | Top bar right side, in order: a red pill with a red dot reading "Harvesta live · heavy jobs paused"; small button "This laptop · C:\CrateLibrary"; small button "Open Harvesta" | - | BUILT |
| GET-003 | Rail is 80 px wide with tiles 66 x 58, icon above label, in this order: ⌂ "Home", ♪ "Library", ⇩ "Import", ⌕ "Get music", ⚡ "Organise", ▶ "Gigs", ⇪ "Export", ⚙ "Prefs" | User 29 Nov: "home and preferences are always visible" and "right click to edit is enough"; User 29 Nov: "I want the section rail editable menu on the left" | BUILT |
| GET-004 | The "Get music" rail tile is selected (blue-grey fill, white text); the others have grey text and no fill | - | BUILT |
| GET-005 | Rail bottom shows "Edit · View" in small grey text | - | BUILT |
| GET-006 | Footer is 36 px high: a green dot and "Import done: 3,311 of 3,311 tracks, 0 skipped, 14 marked unverified"; then grey "Backup made before import · 27 Nov 13:02"; right-aligned grey "Pre-listen · nothing playing · Headphones (cue)" | - | BUILT |

### Page title row

| ID | Item | Where decided | Status |
|---|---|---|---|
| GET-007 | Title "Get music"; sub "Everything lands in Inbox: new arrivals, analysed, for you to accept" | User 27 Nov: signs in once inside Crate; downloads go to Inbox; nothing shared by default; pauses while Harvesta plays | BUILT |
| GET-008 | Right buttons "Add a list of songs…" and "Search all missing" | - | BUILT |

### Tab row

| ID | Item | Where decided | Status |
|---|---|---|---|
| GET-009 | Segment with two tabs "Search results · 5" (selected by default) and "Downloads · 5" | User 30 Nov: approved the Get music board (ROADMAP 30 Nov, canvas v17) | BUILT |
| GET-010 | On Search results the note beside it reads "Right-click a result for options (click a row on this board)" | - | DIMMED (Strategy 3 Dec, from the user's 13 and 27 Nov rules: "Inbox watch now, native client later"; no Soulseek engine, so nothing to search and no results or transfers to show) |
| GET-011 | On Downloads the note reads "Right-click a download for options (click a row on this board). Options depend on its state." | - | DIMMED (Strategy 3 Dec, from the user's 13 and 27 Nov rules: "Inbox watch now, native client later"; no Soulseek engine, so nothing to search and no results or transfers to show) |

### Search results tab

| ID | Item | Where decided | Status |
|---|---|---|---|
| GET-012 | Search field 36 px high with ⌕ and the query "Sample track 12"; primary button "Search Soulseek"; button "Filter"; green pill "Soulseek: connected" | User 27 Nov: signs in once inside Crate; downloads go to Inbox; nothing shared by default; pauses while Harvesta plays | DIMMED (Strategy 3 Dec, from the user's 13 and 27 Nov rules: "Inbox watch now, native client later"; no Soulseek engine, so nothing to search and no results or transfers to show) |
| GET-013 | Result table columns in order: "File" (wide), "Format" 80 px, "Quality" 110 px, "Size" 90 px, "Length" 80 px, "From" 130 px, "Speed" 100 px, "Check" 120 px | - | BUILT |
| GET-014 | Row 1: Artist 12 - Sample track 12 (Extended).flac / FLAC / 1411 kbps / 41.2 MB / 7:02 / user_one / 4.1 MB/s / checked | - | DIMMED (no Soulseek engine: nothing to search, no results or transfers to show) |
| GET-015 | Row 2: Artist 12 - Sample track 12.mp3 / MP3 / 320 kbps / 16.8 MB / 7:01 / user_two / 1.8 MB/s / checked | - | DIMMED (no Soulseek engine: nothing to search, no results or transfers to show) |
| GET-016 | Row 3: Artist 12 - Sample track 12 (Radio edit).mp3 / MP3 / 256 kbps / 9.4 MB / 3:58 / user_three / 0.9 MB/s / not checked | - | DIMMED (no Soulseek engine: nothing to search, no results or transfers to show) |
| GET-017 | Row 4: Artist 12 - Sample track 12 (Remix).flac / FLAC / 1411 kbps / 38.9 MB / 6:41 / user_four / 2.2 MB/s / checked | - | DIMMED (no Soulseek engine: nothing to search, no results or transfers to show) |
| GET-018 | Row 5: Artist 12 - Sample track 12.aiff / AIFF / 1411 kbps / 78.0 MB / 7:02 / user_five / 3.4 MB/s / checked | - | DIMMED (no Soulseek engine: nothing to search, no results or transfers to show) |
| GET-019 | Quality text is green for FLAC and grey otherwise; Check pill "checked" is green, "not checked" is amber | - | DIMMED (no Soulseek engine: nothing to search, no results or transfers to show) |
| GET-020 | The first row is selected by default (blue-grey fill); clicking a row selects it and opens its menu next to it | - | DIMMED (no Soulseek engine: nothing to search, no results or transfers to show) |
| GET-021 | Result menu "Result options", 250 px wide, items in order: ⇩ "Download file(s)"; ⇩ "Download folder(s)"; ▤ "Browse folder" | - | DIMMED (no Soulseek engine: nothing to search, no results or transfers to show) |
| GET-022 | Result menu after a separator: ✉ "Message user"; + "Add user to list"; ▤ "Browse user's files"; ⓘ "Get user info"; ✎ "Add user note"; ◔ "Alert when user goes online" | - | DIMMED (no Soulseek engine: nothing to search, no results or transfers to show) |
| GET-023 | Result menu after a second separator: ⊘ "Unshare files from user"; ✕ "Ignore user" | - | DIMMED (no Soulseek engine: nothing to search, no results or transfers to show) |
| GET-024 | Clicking any result menu item closes the menu | - | DIMMED (no Soulseek engine: nothing to search, no results or transfers to show) |

### Downloads tab

| ID | Item | Where decided | Status |
|---|---|---|---|
| GET-025 | Top row sub "Files land in Inbox, where you accept them. Pauses while Harvesta is playing."; right small buttons "Pause all" and "Clear finished" | User 27 Nov: signs in once inside Crate; downloads go to Inbox; nothing shared by default; pauses while Harvesta plays | BUILT |
| GET-026 | Table columns in order: "File" (wide), "From" 130 px, "Size" 90 px, "Progress" 260 px (bar and percent), "Speed" 100 px, "Status" 200 px | - | BUILT |
| GET-027 | Row 1: Artist 12 - Sample track 11.flac / user_one / 38.2 MB / 64% / 4.1 MB/s / blue chip "Downloading", blue bar | - | BUILT |
| GET-028 | Row 2: Artist 12 - Sample track 12 (Extended).flac / user_one / 41.2 MB / 0% / - / plain pill "Queued (place 3)" | - | DIMMED (no Soulseek engine: nothing to search, no results or transfers to show) |
| GET-029 | Row 3: Artist 12 - Sample track 09.mp3 / user_two / 16.8 MB / 100% / - / green pill "Done, in Inbox", green bar | - | BUILT |
| GET-030 | Row 4: Artist 12 - Sample track 04 (Remix).mp3 / user_three / 9.4 MB / 31% / 0.9 MB/s / blue chip "Downloading", blue bar | - | DIMMED (no Soulseek engine: nothing to search, no results or transfers to show) |
| GET-031 | Row 5: Artist 12 - Sample track 07.flac / user_four / 36.0 MB / 12% / - / red pill "Failed: user went offline", red bar | - | DIMMED (no Soulseek engine: nothing to search, no results or transfers to show) |
| GET-032 | The menu "Download options" (250 px) shows for the first row when the tab opens; clicking a row moves it; clicking an item closes it | - | DIMMED (no Soulseek engine: nothing to search, no results or transfers to show) |
| GET-033 | Menu for a Downloading row (rows 1 and 4): ‖ "Pause"; ✕ "Cancel download"; separator; ▤ "Browse user's files"; ✉ "Message user"; ⓘ "Get user info" | - | DIMMED (no Soulseek engine: nothing to search, no results or transfers to show) |
| GET-034 | Menu for the Queued row (row 2): ↑ "Move to top of queue"; ‖ "Pause"; ✕ "Cancel download"; separator; ▤ "Browse user's files"; ✉ "Message user"; ⓘ "Get user info" | - | DIMMED (no Soulseek engine: nothing to search, no results or transfers to show) |
| GET-035 | Menu for the Done row (row 3): ▤ "Show in Inbox"; ▤ "Open folder"; separator; ✕ "Clear from list" | - | DIMMED (no Soulseek engine: nothing to search, no results or transfers to show) |
| GET-036 | Menu for the Failed row (row 5): ↻ "Retry now"; ◔ "Retry when the user is online"; separator; ✕ "Clear from list"; separator; ▤ "Browse user's files"; ✉ "Message user" | - | DIMMED (no Soulseek engine: nothing to search, no results or transfers to show) |

### Right panel "Downloads" (340 px)

| ID | Item | Where decided | Status |
|---|---|---|---|
| GET-037 | Header label "Downloads", "2 active" and a button "›" (accessible name "Collapse panel", tooltip "Collapse panel (Ctrl+B)") | User 29 Nov: right-side panel collapsible on every screen; Q-20: collapses and reopens, state kept after a restart | BUILT |
| GET-038 | Card "Sample track 11" with "64%" and a blue bar filled to 64% | - | DIMMED (no Soulseek engine: nothing to search, no results or transfers to show) |
| GET-039 | Card "Sample track 12" with "queued (place 3)" | - | DIMMED (no Soulseek engine: nothing to search, no results or transfers to show) |
| GET-040 | Sub "Pauses while Harvesta is playing" | User 27 Nov: signs in once inside Crate; downloads go to Inbox; nothing shared by default; pauses while Harvesta plays | BUILT |
| GET-041 | Label "Want list · 7" with text "Songs you did not have when you needed them: guest requests, tracks from a set check, and ones you noted at a gig. Crate keeps looking for them." | - | DIMMED (feature not built) |
| GET-042 | Label "Streaming" with text "Streaming services appear as extra sources in the library tree, later in the plan." and small button "Connect (later)" | - | BUILT |
