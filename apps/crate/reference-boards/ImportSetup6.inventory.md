# ImportSetup6: element and behaviour inventory

This list is the checklist DEV3 builds against. The board ImportSetup6.dc.html is the standard: Import setup guide, step 6, finished. Wording is verbatim.

## Shared shell (same on every Crate board)
1. Top bar, 40 px, dark bar colour: dashed square "Crate mark placeholder" (14 px), word "Crate" (Helvetica Neue Light 16 px); right side: red pill (danger) with dot "Harvesta live · heavy jobs paused"; small button "This laptop · C:\CrateLibrary"; small button "Open Harvesta".
2. Left rail, 80 px wide, label "Sections", items in order, each 66x58 icon over 11 px label: Home, Library, Import, Get music, Organise, Gigs, Export, Prefs; at the bottom "Edit · View". Selected item here: **Import** (selected background, white text); the others in muted text.
3. Footer, 36 px: green dot + "Import done: 3,311 of 3,311 tracks, 0 skipped, 14 marked unverified"; "Backup made before import · 27 Nov 13:02"; right-aligned "Pre-listen · nothing playing · Headphones (cue)".

## Page title bar (64 px, bottom line)
1. Title "Import" (20 px).
2. Subtitle "Setup guide · step 6 of 7: copying and checking".
3. Right: button "Back"; primary (blue) button "Next".

## Steps list (left column, 300 px, panel colour, label "Steps")
1. Seven rows, 40 px each, rounded, a 22 px round number badge then the label:
   - 1. Where is your music now?: done: badge green-dark background with ✓, text muted
   - 2. What Crate found: done: badge green-dark background with ✓, text muted
   - 3. Where the library lives: done: badge green-dark background with ✓, text muted
   - 4. How the folders look: done: badge green-dark background with ✓, text muted
   - 5. Check the plan: done: badge green-dark background with ✓, text muted
   - 6. Copying and checking: current: row selected background, white text, badge blue-fill with the number
   - 7. Keep your other DJ apps working: not reached: badge raised grey with the number, text muted
2. Under the rows, small grey line: "Nothing is moved until step 6."

## Main content
1. Card, title "Copying and checking"; right-aligned grey "3,311 of 3,311 tracks · 98.4 of 98.4 GB".
2. Progress bar at 100%.
3. Green pill "3,311 verified identical"; plain pill "0 failed"; right: small button "Pause" (45% opacity, disabled: finished) and "Show log".
4. Grey line: "Runs in the background. It pauses on its own while Harvesta is playing, and carries on after a restart or an unplugged drive."

## Right panel "Plan summary" (aside, 340 px, collapsible)
1. Header: label "Plan summary"; small collapse button "›" (aria "Collapse panel", tooltip "Collapse panel (Ctrl+B)").
2. Two-column list (label column 110 px, muted; value):
   - Tracks: 3,311 · 98.4 GB to copy
   - Free after: 312 GB
   - Duplicates: 27 copied once
   - Time: about 1 h 40 min
   - Online-only: 412 files in OneDrive, about 3.1 GB
   - Library: C:\CrateLibrary
   - Folder layout: Artist, then file
3. Card, muted text: "Traktor and rekordbox still point at the old locations. Crate writes an updated collection file for each one in step 7 and never edits their own files."
