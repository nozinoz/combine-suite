# ImportSetup1: element and behaviour inventory

This list is the checklist DEV3 builds against. The board ImportSetup1.dc.html is the standard: Import setup guide, step 1. Wording is verbatim.

## Shared shell (same on every Crate board)
1. Top bar, 40 px, dark bar colour: dashed square "Crate mark placeholder" (14 px), word "Crate" (Helvetica Neue Light 16 px); right side: red pill (danger) with dot "Harvesta live · heavy jobs paused"; small button "This laptop · C:\CrateLibrary"; small button "Open Harvesta".
2. Left rail, 80 px wide, label "Sections", items in order, each 66x58 icon over 11 px label: Home, Library, Import, Get music, Organise, Gigs, Export, Prefs; at the bottom "Edit · View". Selected item here: **Import** (selected background, white text); the others in muted text.
3. Footer, 36 px: green dot + "Import done: 3,311 of 3,311 tracks, 0 skipped, 14 marked unverified"; "Backup made before import · 27 Nov 13:02"; right-aligned "Pre-listen · nothing playing · Headphones (cue)".

## Page title bar (64 px, bottom line)
1. Title "Import" (20 px).
2. Subtitle "Setup guide · step 1 of 7: where is your music now?".
3. Right: button "Back" (drawn at 45% opacity: disabled on step 1); primary (blue) button "Next".

## Steps list (left column, 300 px, panel colour, label "Steps")
1. Seven rows, 40 px each, rounded, a 22 px round number badge then the label:
   - 1. Where is your music now?: current: row selected background, white text, badge blue-fill with the number
   - 2. What Crate found: not reached: badge raised grey with the number, text muted
   - 3. Where the library lives: not reached: badge raised grey with the number, text muted
   - 4. How the folders look: not reached: badge raised grey with the number, text muted
   - 5. Check the plan: not reached: badge raised grey with the number, text muted
   - 6. Copying and checking: not reached: badge raised grey with the number, text muted
   - 7. Keep your other DJ apps working: not reached: badge raised grey with the number, text muted
2. Under the rows, small grey line: "Nothing is moved until step 6."

## Main content
1. Heading "Where is your music now?" (15 px).
2. Sub text: "Crate looked in the usual places first. Tick everywhere you keep tracks for DJing or production. Add any other drive or folder, including USB, network and cloud folders."
3. Card with four rows (44 px each). Each row: ticked checkbox (blue, ✓), muted "This PC" (70 px), folder path, track count (110 px), size (90 px, grey):
   - D:\Music\Deep · 1,420 tracks · 41.6 GB
   - E:\Sets · 1,100 tracks · 33.0 GB
   - OneDrive\Tunes · 412 tracks · 3.1 GB
   - F:\Gig stick · 379 tracks · 20.7 GB
4. Button "Add a folder or drive…".
5. Button "Deep scan a whole drive…".
6. No right panel on this step. Static board (no script); every row's checkbox is on.
