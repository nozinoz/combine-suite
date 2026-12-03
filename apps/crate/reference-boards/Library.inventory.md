# Library — inventory

Checklist DEV3 builds against. The board Library.dc.html is the standard; every line below is on it. Interactive: the view switch and the panel button work on the board.

## Shell
1. Top bar, rail (Library tile selected), footer: as in Main.inventory.md items 1–3.

## Library tree (left, 260 px)
2. Mode buttons, 3 equal: "Tracks" (selected here), "Recordings", "Sounds".
3. Label "Library"; rows (glyph, name, count; selected row blue-grey, white): ♪ "All tracks" 3,311 (selected) · ↓ "Inbox: new arrivals" 12 · ! "Missing files" 3 · ◷ "Recently added" 48.
4. Label "Playlists"; rows: ▸ "Gigs" · ≡ "6 Dec warm-up" 42 (indented 24 px) · ≡ "6 Dec peak" 38 (indented) · ▸ "Prep" · ⚡ "Smart: 124-128, 4+ stars" 211.
5. Label "Other devices"; rows with status dot: green "Mini PC" 4,020 · green "Carbon" 2,870 · grey (muted text) "Gig laptop" "offline".

## Toolbar (above the list)
6. Search field (36 px high) holding two chips "bpm:120-128 ×" and "key:8A ×", then the text input (placeholder "Search the library", hidden label "Search the library"), then right-aligned "16 of 3,311".
7. View switch (segment, 4 buttons): "List", "Columns", "Covers", "Grouped". Selected = blue-grey fill, white. Default List. Clicking one swaps the page body (items 12–21).
8. Icon button "≡" (aria "Column picker").
9. Icon button "▥" (aria "Show or hide the track panel"): blue-grey when the panel is open; click toggles the right panel (items 22–23).

## Heading row
10. "All tracks" (t2), "· filtered by search", pill "Sample track 03 · 124 BPM · 8A · 6:05" (the selected track), right-aligned hint "Click a header to sort · double-click a cell to edit · ▶ to pre-listen".

## View: List (default) and the table used by Columns
11. Table columns in order (widths): checkbox 32 px · colour bar 16 px · "#" 40 px · "Title" 24% · "Artist" 16% · "BPM" 64 px · "Key" 64 px · "Time" 64 px · "Genre" (rest) · "Rating" 90 px · "Status" 100 px.
12. Row cells: checkbox (ticked ✓ on rows 3 and 12, those rows have the selected fill); 4 px wide colour bar (track colour); number; title; artist (grey); BPM; key as small green pill; time (grey); genre (grey); rating stars in amber; status text 11 px.
13. Status wording and colour: "Analysed" grey · "Unverified" amber · "File missing" red.
14. The 16 rows (n, title, artist, BPM, key, time, genre, stars, bar colour, status):
    1 Sample track 01 / Artist 01 / 122 / 8A / 6:41 / Deep house / ★★★★☆ / blue / Analysed
    2 Sample track 02 / Artist 02 / 124 / 9A / 7:12 / Deep house / ★★★★★ / blue / Analysed
    3 Sample track 03 / Artist 03 / 124 / 8A / 6:05 / Deep house / ★★★☆☆ / amber / Analysed (ticked, selected)
    4 Sample track 04 / Artist 04 / 125 / 8B / 7:58 / Tech house / ★★★★☆ / green / Analysed
    5 Sample track 05 / Artist 05 / 126 / 10A / 6:22 / Deep house / ★★★★☆ / blue / Unverified
    6 Sample track 06 / Artist 06 / 126 / 9A / 8:10 / Melodic / ★★★☆☆ / purple / Analysed
    7 Sample track 07 / Artist 07 / 127 / 7A / 6:48 / Melodic / ★★★★★ / purple / Analysed
    8 Sample track 08 / Artist 08 / 120 / 8A / 5:59 / Deep house / ★★☆☆☆ / blue / File missing
    9 Sample track 09 / Artist 09 / 123 / 8A / 7:30 / Deep house / ★★★★☆ / blue / Analysed
    10 Sample track 10 / Artist 10 / 128 / 9B / 6:15 / Tech house / ★★★☆☆ / green / Analysed
    11 Sample track 11 / Artist 11 / 121 / 7A / 7:05 / Deep house / ★★★★☆ / blue / Analysed
    12 Sample track 12 / Artist 12 / 125 / 8A / 6:33 / Deep house / ★★★☆☆ / amber / Analysed (ticked, selected)
    13 Sample track 13 / Artist 13 / 124 / 9A / 8:44 / Melodic / ★★★★☆ / purple / Analysed
    14 Sample track 14 / Artist 14 / 122 / 8A / 6:02 / Deep house / ★★★☆☆ / blue / Unverified
    15 Sample track 15 / Artist 15 / 126 / 10A / 7:19 / Tech house / ★★★★☆ / green / Analysed
    16 Sample track 16 / Artist 16 / 127 / 9A / 6:57 / Deep house / ★★★★★ / blue / Analysed

## View: Columns
15. Same table as List, with a browser strip (200 px high, darker fill) above it holding three equal columns, each with a header cell and rows (24 px high, name left, count right):
    - "Genre": Deep house 10 (selected) · Tech house 3 · Melodic 3 (counts computed from the 16 rows above).
    - "Artist": the first nine artists, each with count 1 ("Artist 01" … "Artist 09").
    - "Key": 8A 6 (selected) · 9A 4 · 8B 1 · 10A 2 · 7A 2 · 9B 1 (computed from the rows).
16. Selected entry in a column: blue-grey fill, white text.

## View: Covers
17. Grid of 6 columns, 16 px gap, first 12 tracks as cards (no table).
18. Card: art placeholder 130 px high, word "art", 3 px bottom border in the track colour; title (one line, ellipsis); artist (grey 12 px); line with BPM, key (green), time right-aligned.
19. Track 3 card has a 2 px blue outline (selected); the others none.

## View: Grouped
20. Three groups by genre, in order "Deep house", "Tech house", "Melodic". Group header bar (34 px): ▾, genre name (bold), "N tracks" (Deep house 10, Tech house 3, Melodic 3).
21. Group rows (32 px) in a grid: colour bar · number · title · artist · BPM · key (green) · time · stars. No checkbox, no Genre or Status column. Selected rows (3, 12) have the blue-grey fill.

## Right panel "Selected track" (340 px), open state
22. Header: label "Selected track" and button "›" (aria "Collapse panel", tooltip "Collapse panel (Ctrl+B)"). Contents in order:
    1. Art placeholder 72 px ("art"), title "Sample track 03", artist "Artist 03", "124 BPM · 8A · 6:05".
    2. Button "Edit grid and cues" (blue outline).
    3. Waveform preview 64 px high, 90 thin bars, first 30 bars blue, rest lighter blue (aria "Waveform preview").
    4. Label "Cues and loops (from Traktor)"; rows (30 px): number chip + name + time: 1 "Intro" 0:00 (blue) · 2 "First drop" 1:04 (green) · 3 "Breakdown" 3:12 (amber) · L "Loop 16 beats" 4:48 (purple).
    5. Two-column facts: Genre "Deep house" · Rating "★★★☆☆" (amber) · Added "10 Nov" · Source "Traktor 3.11.1" · File "found, unchanged" (green).

## Right panel, collapsed state
23. 40 px strip: button "‹" (aria "Expand panel", tooltip "Expand panel (Ctrl+B)", blue-grey fill) and the vertical text "Selected track". Toggled by the same panel button in the toolbar.

## Behaviour on the board
24. Only two things react: the four view buttons (one selected at a time; default List) and the panel toggle (toolbar ▥ and the panel's ›/‹). Everything else is drawn only.
25. Companion boards: Recordings (Recordings mode), EmptyStates, EditorFloating (editor floats over this page).
