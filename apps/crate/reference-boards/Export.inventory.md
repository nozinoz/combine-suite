# Export: element and behaviour inventory

This list is the checklist DEV3 builds against. The board Export.dc.html is the standard: Export, with Serato as the default on the board (script: format switch, copy toggle, tag toggle, location choice, Cancel resets). Wording is verbatim.

## Shared shell (same on every Crate board)
1. Top bar, 40 px, dark bar colour: dashed square "Crate mark placeholder" (14 px), word "Crate" (Helvetica Neue Light 16 px); right side: red pill (danger) with dot "Harvesta live · heavy jobs paused"; small button "This laptop · C:\CrateLibrary"; small button "Open Harvesta".
2. Left rail, 80 px wide, label "Sections", items in order, each 66x58 icon over 11 px label: Home, Library, Import, Get music, Organise, Gigs, Export, Prefs; at the bottom "Edit · View". Selected item here: **Export** (selected background, white text); the others in muted text.
3. Footer, 36 px: green dot + "Import done: 3,311 of 3,311 tracks, 0 skipped, 14 marked unverified"; "Backup made before import · 27 Nov 13:02"; right-aligned "Pre-listen · nothing playing · Headphones (cue)".


## Page title bar (64 px)
1. Title "Export" (20 px).
2. Subtitle "Take your library, or part of it, to another app or a USB stick. Your library is never changed."
3. Right: button "Save as a preset"; button "Presets ▾" (150 px, aria-haspopup menu, drawn open on the board).
4. Presets menu (role menu, aria "Saved presets", 300 px wide, dropdown under the button, right-aligned), rows 32 px, first row in hover colour:
   - Wedding USB for CDJs (hover row)
   - Traktor, all music
   - Serato crates
   - Mixxx weekly
   - Folder backup
   - each row has a right-hand "×" (22 px, muted, tooltip "Delete preset", aria "Delete preset <name>")
   - footer grey line "5 of 6 saved"

## Main: four cards side by side (4 equal columns)
### Card 1, label "1. Format"
1. Grey line "Each DJ app reads its own format."
2. Six format buttons, one per row, each with a checkbox (✓ on the selected one) and a title with sub line. Selected: blue border, selected background. Others: dark border, transparent:
   - Traktor: "collection file (NML)"
   - Serato: "crates and library"
   - rekordbox (title shown as "rekordbox / Pioneer CDJ (USB)"): "export for CDJs and rekordbox"
   - VirtualDJ: "database and playlists"
   - Mixxx: "library and playlists"
   - Other: "M3U, text list"
3. Switch: clicking a format selects it (one only) and resets the location choice. Board default is Serato (board property "format": Traktor, Serato, rekordbox, VirtualDJ, Mixxx, Other).

### Card 2, label "2. Location"
1. Grey line "Where the export is written."
2. Three location buttons (checkbox, title, sub line); the selected one has blue border + ✓:
   - "A folder on this computer" / "choose any folder"
   - "A USB stick" / "E:\ Gig stick (exFAT, 18 GB free)"
   - "A USB stick and a folder" / "rekordbox / CDJ only: the stick for the booth, the folder as your copy" (drawn at 40% opacity and not clickable unless the format is rekordbox)
3. Defaults: "A USB stick" for every format except rekordbox, where "A USB stick and a folder" is the default. Choosing "both" while on a non-rekordbox format falls back to "A USB stick".
4. Below the options, fields shown by choice:
   - USB stick or both: grey label "USB stick", field "E:\ Gig stick (exFAT, 18 GB free) ▾"
   - Folder or both: grey label "Folder", field "C:\GigExports\6 Dec" with blue right-aligned "Choose…"

### Card 3, label "3. What"
1. Grey line "Whole gigs and playlists only. Open a gig with + to pick single playlists."
2. Row (unticked): "All music" with grey "3,311 tracks".
3. Section label "Gigs, with their playlists in order".
4. Gig row, expanded: "−" (aria "Collapse"), partly-ticked box "–", "Sample wedding and party, 6 Dec", grey "8 of 9 · 195".
5. Nine child rows (28 px, small checkbox, number, name, grey time range):
   - ✓ 01 Doors and arrivals 12:00–13:40
   - ✓ 02 Lunch background 13:40–14:50
   - ✓ 03 Dinner quiet 16:00–18:00
   - ✓ 04 Party opener 19:00–20:30
   - ✓ 05 First dance set 20:30–21:50
   - ✓ 06 Floor fillers 21:50–23:00
   - ✓ 07 Peak hour 23:00–01:00
   - (unticked) 08 Late melodic 01:00–02:30
   - ✓ 09 Closer 02:30–03:00
6. Gig row, collapsed: "+", unticked box, "Club night, 13 Dec", grey "4 playlists · 88".
7. Section label "Playlists": rows (unticked) "Warm-up" 42; "Prep" 17.
8. Section label "Smart playlists": row (unticked) "Smart: 124-128, 4+ stars" 211.
9. Section label "Mashups"; grey note "Mashup projects are not exportable. The rendered track is an ordinary track and is listed with them."; row (unticked) "Sample track 03 × Sample track 12 (Mashup)" grey "track · 6:12".

### Card 4, label "4. How"
1. Toggle (button, aria-pressed): "Copy the music files with it (a self-contained export pack)": on by default (✓). Click toggles.
2. Option (unticked): "Point at the files where they are (collection file only)".
3. Option (ticked): "Convert files the target cannot play".
4. Two small buttons under it: "to AIFF 16-bit (Club / CDJ)" (selected) and "to MP3 320".
5. Option (ticked): "Include cues, loops, grids, colours and ratings".
6. Option (ticked): "Correct MP3 cue times for this app".
7. Option (unticked): "Copy stems as audio files in a folder".
8. Only when format = Traktor: toggle "Also write cues into the copied files' tags (optional)" (on by default; click toggles).
9. Amber note box (role note, ⓘ, bold title then text), shown only in these cases:
   - Serato, copy on: **Serato keeps cues inside the audio files.** / Crate writes them into the copied files only; your originals are not changed.
   - Serato, copy off: **Serato keeps cues inside the audio files, so cues need copied files.** / Turn on “Copy the music files with it”, or no cues will appear in Serato.
   - Traktor, tag on, copy on: **Optional tag: cues are also written into the files.** / Crate writes them into the copied files only; your originals are not changed.
   - Traktor, tag on, copy off: **The tag option needs copied files.** / Turn on “Copy the music files with it”, or only the collection file is written.
   - No note for any other combination.
10. Preview box (bordered, panel colour), label "How it will look in <format name>" (format name is "rekordbox" for rekordbox, else the chosen format):
   - Root row (26 px): glyph + name + grey kind. Serato: glyph ▤, "Sample wedding and party, 6 Dec", "a crate with sub-crates". Traktor/rekordbox/Other: glyph "▾ ▣" (amber), "Sample wedding and party, 6 Dec", "a folder". VirtualDJ: "Playlists", "a flat list". Mixxx: "Playlists", "flat, no folders".
   - Three rows with ≡ : "01 Doors and arrivals 12:00–13:40", "02 Lunch background 13:40–14:50", "03 Dinner quiet 16:00–18:00". For VirtualDJ and Mixxx each is prefixed "Sample wedding and party, 6 Dec - ".
   - Grey line "… 5 more numbered, timed playlists" (Serato: "… 5 more numbered, timed sub-crates").
   - Last row: green ▤ "Gig sheet" with grey "(one-page running order)".

### Below the cards
1. Grey line "To export a few tracks, right-click them in the Library → Export or Add to playlist, then pick that playlist here."

## Right panel "Check before export" (aside, 340 px, collapsible)
1. Header label "Check before export"; collapse button "›" (tooltip "Collapse panel (Ctrl+B)").
2. Grey line "195 tracks · nothing has been written yet".
3. Two-column list (label 110 px muted):
   - Format: <format name>
   - What: Sample wedding and party · 8 of 9 playlists
   - Tracks: 195 · <7.2 GB when copy is on, "collection file only" when off>
   - Time: about 8 min
   - USB stick: E:\ Gig stick (exFAT, 18 GB free) (only when location is stick or both)
   - Folder: C:\GigExports\6 Dec (only when location is folder or both)
4. Green pill "fits".
5. Card, label "Won't carry over to <format name>", rows with amber ✕:
   - Gig info: date, venue, notes | short note → Comment
   - Energy arc
   - Your notes on the gig | short note → Comment
   - Mashup projects | not exportable; the rendered track is
   - Stems | "exported as stem files" for Traktor, otherwise "copied as audio files"
6. Primary button "Export" (36 px).
7. Red button "Cancel" (36 px, tooltip "Clears every choice back to the defaults"); click resets format, copy, tag and location to the defaults.
8. Grey line "Cancel clears every choice back to the defaults".
