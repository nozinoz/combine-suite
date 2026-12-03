# ImportSetup2: element and behaviour inventory

This list is the checklist DEV3 builds against. The board ImportSetup2.dc.html is the standard: Import setup guide, step 2. Wording is verbatim.

## Shared shell (same on every Crate board)
1. Top bar, 40 px, dark bar colour: dashed square "Crate mark placeholder" (14 px), word "Crate" (Helvetica Neue Light 16 px); right side: red pill (danger) with dot "Harvesta live · heavy jobs paused"; small button "This laptop · C:\CrateLibrary"; small button "Open Harvesta".
2. Left rail, 80 px wide, label "Sections", items in order, each 66x58 icon over 11 px label: Home, Library, Import, Get music, Organise, Gigs, Export, Prefs; at the bottom "Edit · View". Selected item here: **Import** (selected background, white text); the others in muted text.
3. Footer, 36 px: green dot + "Import done: 3,311 of 3,311 tracks, 0 skipped, 14 marked unverified"; "Backup made before import · 27 Nov 13:02"; right-aligned "Pre-listen · nothing playing · Headphones (cue)".

## Page title bar (64 px, bottom line)
1. Title "Import" (20 px).
2. Subtitle "Setup guide · step 2 of 7: what Crate found".
3. Right: button "Back"; primary (blue) button "Next".

## Steps list (left column, 300 px, panel colour, label "Steps")
1. Seven rows, 40 px each, rounded, a 22 px round number badge then the label:
   - 1. Where is your music now?: done: badge green-dark background with ✓, text muted
   - 2. What Crate found: current: row selected background, white text, badge blue-fill with the number
   - 3. Where the library lives: not reached: badge raised grey with the number, text muted
   - 4. How the folders look: not reached: badge raised grey with the number, text muted
   - 5. Check the plan: not reached: badge raised grey with the number, text muted
   - 6. Copying and checking: not reached: badge raised grey with the number, text muted
   - 7. Keep your other DJ apps working: not reached: badge raised grey with the number, text muted
2. Under the rows, small grey line: "Nothing is moved until step 6."

## Main content
1. Heading "What Crate found".
2. Sub text "Read only. Nothing has been changed."
3. Grid of 7 cards, 4 per row (second row has 3). Each card: small grey label, large value, small grey note:
   - "Tracks found" / 3,311 / "in 4 places"
   - "Total size" / 98.4 GB / "audio only"
   - "Unreadable" / 0 / "damaged or protected"
   - "MP3" / 2,104 / (no note)
   - "AIFF / WAV" / 611 / (no note)
   - "FLAC / ALAC" / 596 / (no note)
   - "Poor tags" / 38 (amber value colour) / "go to Unsorted"
4. No right panel on this step. Static board.
