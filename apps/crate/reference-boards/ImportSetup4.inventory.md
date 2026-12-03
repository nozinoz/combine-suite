# ImportSetup4: element and behaviour inventory

This list is the checklist DEV3 builds against. The board ImportSetup4.dc.html is the standard: Import setup guide, step 4. Wording is verbatim.

## Shared shell (same on every Crate board)
1. Top bar, 40 px, dark bar colour: dashed square "Crate mark placeholder" (14 px), word "Crate" (Helvetica Neue Light 16 px); right side: red pill (danger) with dot "Harvesta live · heavy jobs paused"; small button "This laptop · C:\CrateLibrary"; small button "Open Harvesta".
2. Left rail, 80 px wide, label "Sections", items in order, each 66x58 icon over 11 px label: Home, Library, Import, Get music, Organise, Gigs, Export, Prefs; at the bottom "Edit · View". Selected item here: **Import** (selected background, white text); the others in muted text.
3. Footer, 36 px: green dot + "Import done: 3,311 of 3,311 tracks, 0 skipped, 14 marked unverified"; "Backup made before import · 27 Nov 13:02"; right-aligned "Pre-listen · nothing playing · Headphones (cue)".

## Page title bar (64 px, bottom line)
1. Title "Import" (20 px).
2. Subtitle "Setup guide · step 4 of 7: how the folders look".
3. Right: button "Back"; primary (blue) button "Next".

## Steps list (left column, 300 px, panel colour, label "Steps")
1. Seven rows, 40 px each, rounded, a 22 px round number badge then the label:
   - 1. Where is your music now?: done: badge green-dark background with ✓, text muted
   - 2. What Crate found: done: badge green-dark background with ✓, text muted
   - 3. Where the library lives: done: badge green-dark background with ✓, text muted
   - 4. How the folders look: current: row selected background, white text, badge blue-fill with the number
   - 5. Check the plan: not reached: badge raised grey with the number, text muted
   - 6. Copying and checking: not reached: badge raised grey with the number, text muted
   - 7. Keep your other DJ apps working: not reached: badge raised grey with the number, text muted
2. Under the rows, small grey line: "Nothing is moved until step 6."

## Main content
1. Heading "How should the folders look?".
2. Sub text "Crate’s database does the real sorting, so the folders stay simple."
3. Three layout choices side by side:
   - Selected (blue border): "Artist, then file (recommended)" / "Music\Artist\Artist - Title (Mix).ext"
   - "Artist and album" / "Music\Artist\Album\No - Title.ext"
   - "Keep source folders" / "Music\<source>\<original folders>"
4. Preview box (dark, bordered, monospace) showing exactly:

       C:\CrateLibrary\
         Unsorted\
           Downloads\
             track_0042.mp3
         Music\
           Artist 01\
             Artist 01 - Sample track 01 (Original Mix).mp3
             Artist 01 - Sample track 04 (Dub).mp3
           Artist 02\
             Artist 02 - Sample track 02 (Extended).flac
           Artist 13\
             Artist 13 - Sample track 13.aiff
         Recordings\   Sounds\   Data\

5. No right panel on this step. Static board.
