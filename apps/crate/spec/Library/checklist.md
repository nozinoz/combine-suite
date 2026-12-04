# Library: checklist

The Library page: tree, toolbar, four views (List, Columns, Covers, Grouped), tick boxes and the Selected track panel. Approved 30 Nov; tick boxes 2 Dec.

Board: board.dc.html (the standard). Wording: strings.md. Status values: TODO, DONE, FAIL. All rows start at TODO.


### Shell (same on every page)

| ID | Item | Where decided | Status |
|---|---|---|---|
| LIB-001 | Top bar is 40 px high: a 14 px dashed square mark placeholder, then the word "Crate" in thin Helvetica Neue 16 px | - | BUILT |
| LIB-002 | Top bar right side, in order: a red pill with a red dot reading "Harvesta live Â· heavy jobs paused"; small button "This laptop Â· C:\CrateLibrary"; small button "Open Harvesta" | - | BUILT |
| LIB-003 | Rail is 80 px wide with tiles 66 x 58, icon above label, in this order: âŒ‚ "Home", â™ª "Library", â‡© "Import", âŒ• "Get music", âš¡ "Organise", â–¶ "Gigs", â‡ª "Export", âš™ "Prefs" | User 29 Nov: "home and preferences are always visible" and "right click to edit is enough"; User 29 Nov: "I want the section rail editable menu on the left" | BUILT |
| LIB-004 | The "Library" rail tile is selected (blue-grey fill, white text); the others have grey text and no fill | - | BUILT |
| LIB-005 | Rail bottom shows "Edit Â· View" in small grey text | - | BUILT |
| LIB-006 | Footer is 36 px high: a green dot and "Import done: 3,311 of 3,311 tracks, 0 skipped, 14 marked unverified"; then grey "Backup made before import Â· 27 Nov 13:02"; right-aligned grey "Pre-listen Â· nothing playing Â· Headphones (cue)" | - | BUILT |

### Library tree (left, 260 px)

| ID | Item | Where decided | Status |
|---|---|---|---|
| LIB-007 | Three equal mode buttons: "Tracks" (selected here), "Recordings", "Sounds" | - | BUILT |
| LIB-008 | Label "Library"; row â™ª "All tracks" with count 3,311, selected (blue-grey fill, white text) | - | BUILT |
| LIB-009 | Row â†“ "Inbox: new arrivals" with count 12 | - | BUILT |
| LIB-010 | Row ! "Missing files" with count 3 | - | BUILT |
| LIB-011 | Row â—· "Recently added" with count 48 | - | BUILT |
| LIB-012 | Label "Playlists"; row â–¸ "Gigs" (no count) | - | BUILT |
| LIB-013 | Row â‰¡ "6 Dec warm-up" with count 42, indented 24 px | - | BUILT |
| LIB-014 | Row â‰¡ "6 Dec peak" with count 38, indented 24 px | - | BUILT |
| LIB-015 | Row â–¸ "Prep" | - | BUILT |
| LIB-016 | Row âš¡ "Smart: 124-128, 4+ stars" with count 211 | - | BUILT |
| LIB-017 | Label "Other devices"; row with green dot "Mini PC" 4,020 | - | HELD (Other devices (Q-38b/devices) held per Strategy) |
| LIB-018 | Row with green dot "Carbon" 2,870 | - | HELD (Other devices (Q-38b/devices) held per Strategy) |
| LIB-019 | Row with grey dot, muted text "Gig laptop" and "offline" | - | HELD (Other devices (Q-38b/devices) held per Strategy) |

### Toolbar

| ID | Item | Where decided | Status |
|---|---|---|---|
| LIB-020 | Search field 36 px high holds two chips "bpm:120-128 Ã—" and "key:8A Ã—", then the text input (placeholder "Search the library"), then right-aligned "16 of 3,311" | Q-7 (user 30 Nov): search box on the C6 grammar, chips plus the canonical text line | BUILT |
| LIB-021 | View switch of four buttons in order "List", "Columns", "Covers", "Grouped"; "List" is selected by default (blue-grey fill, white text) | User 30 Nov: "Crate Library keeps all four views on the switch: List, Columns, Covers, Grouped" | BUILT |
| LIB-022 | Clicking a view button selects it alone and swaps the page body to that view | User 30 Nov: "Crate Library keeps all four views on the switch: List, Columns, Covers, Grouped" | BUILT |
| LIB-023 | Icon button "â‰¡" (accessible name "Column picker") | - | BUILT |
| LIB-024 | Icon button "â–¥" (accessible name "Show or hide the track panel"); blue-grey fill while the right panel is open | User 29 Nov: right-side panel collapsible on every screen; Q-20: collapses and reopens, state kept after a restart | BUILT |
| LIB-025 | Clicking "â–¥" toggles the right panel open and closed | User 29 Nov: right-side panel collapsible on every screen; Q-20: collapses and reopens, state kept after a restart | BUILT |

### Heading row

| ID | Item | Where decided | Status |
|---|---|---|---|
| LIB-026 | Heading "All tracks" followed by "Â· filtered by search" | - | BUILT |
| LIB-027 | A pill "Sample track 03 Â· 124 BPM Â· 8A Â· 6:05" (the selected track) | - | BUILT |
| LIB-028 | Right-aligned hint "Click a header to sort Â· double-click a cell to edit Â· â–¶ to pre-listen" | - | BUILT |

### List view (default): table

| ID | Item | Where decided | Status |
|---|---|---|---|
| LIB-029 | Columns in order: checkbox 32 px, colour bar 16 px, "#" 40 px, "Title" 24%, "Artist" 16%, "BPM" 64 px, "Key" 64 px, "Time" 64 px, "Genre" (rest), "Rating" 90 px, "Status" 100 px | User 2 Dec (Q-35b, ROADMAP ddcdf70): "Add tick boxes", same look as the GigAdd board, no new strings | BUILT |
| LIB-030 | Each row starts with a tick box; rows 3 and 12 are ticked (âœ“) and have the selected fill | User 2 Dec (Q-35b, ROADMAP ddcdf70): "Add tick boxes", same look as the GigAdd board, no new strings | BUILT |
| LIB-031 | Each row has a 4 px wide colour bar in the track colour | - | BUILT |
| LIB-032 | Artist, Time and Genre cells are grey; Key is a small green pill; Rating is amber stars; Status is 11 px text | - | BUILT |
| LIB-033 | Status "Analysed" is grey, "Unverified" is amber, "File missing" is red | - | BUILT |
| LIB-034 | Sixteen rows in this order: 1 Sample track 01 / Artist 01 / 122 / 8A / 6:41 / Deep house / â˜…â˜…â˜…â˜…â˜† / blue bar / Analysed | - | BUILT |
| LIB-035 | Row 2: Sample track 02 / Artist 02 / 124 / 9A / 7:12 / Deep house / â˜…â˜…â˜…â˜…â˜… / blue / Analysed | - | BUILT |
| LIB-036 | Row 3: Sample track 03 / Artist 03 / 124 / 8A / 6:05 / Deep house / â˜…â˜…â˜…â˜†â˜† / amber / Analysed (ticked, selected) | - | BUILT |
| LIB-037 | Row 4: Sample track 04 / Artist 04 / 125 / 8B / 7:58 / Tech house / â˜…â˜…â˜…â˜…â˜† / green / Analysed | - | BUILT |
| LIB-038 | Row 5: Sample track 05 / Artist 05 / 126 / 10A / 6:22 / Deep house / â˜…â˜…â˜…â˜…â˜† / blue / Unverified | - | BUILT |
| LIB-039 | Row 6: Sample track 06 / Artist 06 / 126 / 9A / 8:10 / Melodic / â˜…â˜…â˜…â˜†â˜† / purple / Analysed | - | BUILT |
| LIB-040 | Row 7: Sample track 07 / Artist 07 / 127 / 7A / 6:48 / Melodic / â˜…â˜…â˜…â˜…â˜… / purple / Analysed | - | BUILT |
| LIB-041 | Row 8: Sample track 08 / Artist 08 / 120 / 8A / 5:59 / Deep house / â˜…â˜…â˜†â˜†â˜† / blue / File missing | - | BUILT |
| LIB-042 | Row 9: Sample track 09 / Artist 09 / 123 / 8A / 7:30 / Deep house / â˜…â˜…â˜…â˜…â˜† / blue / Analysed | - | BUILT |
| LIB-043 | Row 10: Sample track 10 / Artist 10 / 128 / 9B / 6:15 / Tech house / â˜…â˜…â˜…â˜†â˜† / green / Analysed | - | BUILT |
| LIB-044 | Row 11: Sample track 11 / Artist 11 / 121 / 7A / 7:05 / Deep house / â˜…â˜…â˜…â˜…â˜† / blue / Analysed | - | BUILT |
| LIB-045 | Row 12: Sample track 12 / Artist 12 / 125 / 8A / 6:33 / Deep house / â˜…â˜…â˜…â˜†â˜† / amber / Analysed (ticked, selected) | - | BUILT |
| LIB-046 | Row 13: Sample track 13 / Artist 13 / 124 / 9A / 8:44 / Melodic / â˜…â˜…â˜…â˜…â˜† / purple / Analysed | - | BUILT |
| LIB-047 | Row 14: Sample track 14 / Artist 14 / 122 / 8A / 6:02 / Deep house / â˜…â˜…â˜…â˜†â˜† / blue / Unverified | - | BUILT |
| LIB-048 | Row 15: Sample track 15 / Artist 15 / 126 / 10A / 7:19 / Tech house / â˜…â˜…â˜…â˜…â˜† / green / Analysed | - | BUILT |
| LIB-049 | Row 16: Sample track 16 / Artist 16 / 127 / 9A / 6:57 / Deep house / â˜…â˜…â˜…â˜…â˜… / blue / Analysed | - | BUILT |
| LIB-050 | Ticking a row tick box ticks that row and unticking clears it; ticked rows feed "Add to a gig list" in the selection bar | User 2 Dec (Q-35b, ROADMAP ddcdf70): "Add tick boxes", same look as the GigAdd board, no new strings | BUILT |

### Columns view

| ID | Item | Where decided | Status |
|---|---|---|---|
| LIB-051 | Same table as List, with a browser strip 200 px high with a darker fill above it, holding three equal columns | Q-18: one column per chosen field; clicking a value filters the other columns; counts match the table | BUILT |
| LIB-052 | Column "Genre": header cell "Genre"; entries "Deep house" 10 (selected), "Tech house" 3, "Melodic" 3 | Q-18: one column per chosen field; clicking a value filters the other columns; counts match the table | BUILT |
| LIB-053 | Column "Artist": header "Artist"; nine entries "Artist 01" to "Artist 09", each with count 1 | Q-18: one column per chosen field; clicking a value filters the other columns; counts match the table | BUILT |
| LIB-054 | Column "Key": header "Key"; entries 8A 6 (selected), 9A 4, 8B 1, 10A 2, 7A 2, 9B 1 | Q-18: one column per chosen field; clicking a value filters the other columns; counts match the table | BUILT |
| LIB-055 | Entries are 24 px high rows, name left and count right; the selected entry has blue-grey fill and white text | Q-18: one column per chosen field; clicking a value filters the other columns; counts match the table | BUILT |
| LIB-056 | Clicking a value in a column filters the other columns and the table to those songs, and the counts match the table | Q-18: one column per chosen field; clicking a value filters the other columns; counts match the table | BUILT |

### Covers view

| ID | Item | Where decided | Status |
|---|---|---|---|
| LIB-057 | Grid of 6 columns with 16 px gap showing the first 12 tracks as cards, no table | User 30 Nov: "Crate Library keeps all four views on the switch: List, Columns, Covers, Grouped" | BUILT |
| LIB-058 | Card: art placeholder 130 px high with the word "art" and a 3 px bottom border in the track colour | - | BUILT |
| LIB-059 | Card text: title on one line with ellipsis; artist in grey 12 px; a line with BPM, key (green) and time right-aligned | - | BUILT |
| LIB-060 | Track 3's card has a 2 px blue outline; no other card does | - | BUILT |

### Grouped view

| ID | Item | Where decided | Status |
|---|---|---|---|
| LIB-061 | Three groups by genre in order "Deep house", "Tech house", "Melodic" | Q-20: rows grouped by a chosen field with a count per group; counts sum to the table count | BUILT |
| LIB-062 | Group header bar 34 px high: â–¾, genre name in bold, "N tracks" (Deep house 10, Tech house 3, Melodic 3) | Q-20: rows grouped by a chosen field with a count per group; counts sum to the table count | BUILT |
| LIB-063 | Group rows 32 px: colour bar, number, title, artist, BPM, key (green), time, stars; no checkbox, no Genre column, no Status column | - | BUILT |
| LIB-064 | Rows 3 and 12 have the blue-grey selected fill | - | BUILT |

### Right panel "Selected track" (340 px), open

| ID | Item | Where decided | Status |
|---|---|---|---|
| LIB-065 | Header: label "Selected track" and a button "â€º" (accessible name "Collapse panel", tooltip "Collapse panel (Ctrl+B)") | User 29 Nov: right-side panel collapsible on every screen; Q-20: collapses and reopens, state kept after a restart | BUILT |
| LIB-066 | Art placeholder 72 px with "art"; title "Sample track 03"; artist "Artist 03"; line "124 BPM Â· 8A Â· 6:05" | - | BUILT |
| LIB-067 | Button "Edit grid and cues" with a blue outline | - | BUILT |
| LIB-068 | Waveform preview 64 px high with 90 thin bars, the first 30 blue and the rest lighter blue (accessible name "Waveform preview") | - | BUILT |
| LIB-069 | Label "Cues and loops (from Traktor)" | - | BUILT |
| LIB-070 | Cue rows 30 px high: chip 1 "Intro" 0:00 (blue); chip 2 "First drop" 1:04 (green); chip 3 "Breakdown" 3:12 (amber); chip L "Loop 16 beats" 4:48 (purple) | - | BUILT |
| LIB-071 | Facts in two columns: Genre "Deep house"; Rating "â˜…â˜…â˜…â˜†â˜†" (amber); Added "10 Nov"; Source "Traktor 3.11.1"; File "found, unchanged" (green) | - | BUILT |

### Right panel collapsed

| ID | Item | Where decided | Status |
|---|---|---|---|
| LIB-072 | Collapsed panel is a 40 px strip with a button "â€¹" (accessible name "Expand panel", tooltip "Expand panel (Ctrl+B)", blue-grey fill) and the vertical text "Selected track" | User 29 Nov: right-side panel collapsible on every screen; Q-20: collapses and reopens, state kept after a restart | BUILT |
| LIB-073 | The toolbar "â–¥" button and the panel's "â€º" / "â€¹" button both toggle the panel; the state is kept after a restart | User 29 Nov: right-side panel collapsible on every screen; Q-20: collapses and reopens, state kept after a restart | BUILT |

### Panel with no track

| ID | Item | Where decided | Status |
|---|---|---|---|
| LIB-074 | With no track selected the panel stays visible and empty, not hidden | User 27 Nov (Q4): panels with no information are shown empty, never hidden, "so we know what we're looking at" | BUILT |

## Right-click track menu (LIB-RC)

User, 3 Dec: "Crate library.. right click on a song and nothing appears". No board draws this menu; the items and rules below are Strategy's relay of that requirement (3 Dec), transcribed without a layout. The System board has no menu sample, so "the System board's menu" is read as the shared menu look drawn on GetMusic ("Result options") and GigTick ("Ticked tracks"): raised #1E2127 panel, 1 px #30343C border, 8 px radius, shadow, 30 px items, 1 px #30343C separator lines. Where a checker cannot find that, ask Design Studio.

| ID | Item | Where decided | Status |
|---|---|---|---|
| LIB-RC-001 | Right-clicking a track row in any Library view opens a track menu next to the pointer | 3 Dec: "right click on a song and nothing appears" | BUILT |
| LIB-RC-002 | Right-clicking one of several ticked rows opens the same menu, and the action applies to all ticked rows | 3 Dec (as LIB-RC-001); 2 Dec tick boxes on Library | BUILT |
| LIB-RC-003 | Menu item "Edit grid and cues": opens the Editor (floating, EDF) on that track | 3 Dec (Strategy relay) | BUILT |
| LIB-RC-004 | Menu item "Add to gigâ€¦": starts the GigAdd flow (see GAD-*) for the track or ticked tracks | 3 Dec (Strategy relay) | BUILT |
| LIB-RC-005 | Wherever a gig list is in view, the menu also carries the GigTick items: "Remove from list", "Move to another listâ€¦" (see GTK-009 to GTK-011) | 3 Dec (Strategy relay); 2 Dec GigTick · test: `lib_rc_005_the_library_menu_has_no_gig_list_items_and_the_gigs_page_menu_has_them` | BUILT (the gig-list items are on the Gigs page's track menu (GTK-009..011); a Library view never shows a gig list) |
| LIB-RC-006 | Menu item "Pre-listen": plays the track on the pre-listen output (footer "Pre-listen Â· nothing playing Â· Headphones (cue)" changes to the track) | 3 Dec (Strategy relay) | BUILT |
| LIB-RC-007 | Menu item "Show in Explorer": opens the file's folder in Windows Explorer with the file selected | 3 Dec (Strategy relay) | BUILT |
| LIB-RC-008 | Menu item "Exportâ€¦": opens Export (see EXP-*) with the track or ticked tracks chosen | 3 Dec (Strategy relay) | BUILT (track_menu.rs, export_page.rs: the chosen songs open as a "Chosen songs" list in What) |
| LIB-RC-009 | Item order: Edit grid and cues, Add to gigâ€¦, [gig-list items when a gig list is in view], Pre-listen, Show in Explorer, Exportâ€¦ ; separator placement: not on a board | 3 Dec (Strategy relay) | BUILT |
| LIB-RC-010 | Any item whose feature is held (not built yet) is drawn dimmed and does nothing when clicked | 3 Dec (Strategy relay) | BUILT |
| LIB-RC-011 | The menu uses the shared menu look described above (panel, border, radius, shadow, 30 px items) | 3 Dec (Strategy relay) | BUILT |
| LIB-RC-012 | Clicking elsewhere, or pressing Escape, closes the menu without doing anything | 3 Dec (as LIB-RC-001; standard menu behaviour, not on a board) · test: `lib_rc_012_the_track_menu_closes_on_esc_and_on_a_click_outside_it` | BUILT |
