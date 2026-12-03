# Import setup guide, step 7 checklist (IS7)

Purpose: Write updated collection files for other DJ apps as new files; finish the guide.

Standard: board.dc.html in this folder; wording in strings.md. Each row is one visible element or behaviour a checker can answer yes/no from a screenshot or a click. Status values: TODO, DONE, FAIL.

| ID | Item | Where decided | Status |
|---|---|---|---|
| IS7-001 | Top bar, 40 px: dashed 14 px square placeholder, then the word "Crate" in Helvetica Light 16 px | - | BUILT |
| IS7-002 | Top bar right side, in order: red pill with dot "Harvesta live · heavy jobs paused"; small button "This laptop · C:\CrateLibrary"; small button "Open Harvesta" | - | BUILT |
| IS7-003 | Left rail, 80 px, items in order: Home, Library, Import, Get music, Organise, Gigs, Export, Prefs; "Edit · View" at the bottom; "Import" shown selected (selected background, white text), the rest muted | 29 Nov: "home and preferences are always visible"; right-click the rail to edit (ROADMAP) | BUILT |
| IS7-004 | Footer, 36 px: green dot + "Import done: 3,311 of 3,311 tracks, 0 skipped, 14 marked unverified"; "Backup made before import · 27 Nov 13:02"; right-aligned "Pre-listen · nothing playing · Headphones (cue)" | - | BUILT |
| IS7-005 | Page title bar 64 px: title "Import" (20 px) | - | BUILT |
| IS7-006 | Subtitle reads exactly "Setup guide · step 7 of 7: keep your other DJ apps working" | 2 Dec: step 7 approved as drawn, closing button "Open the Library" (option B) (ROADMAP) | BUILT |
| IS7-007 | Right of the title bar: button "Back" | 2 Dec: step 7 approved as drawn, closing button "Open the Library" (option B) (ROADMAP) | BUILT |
| IS7-008 | Right of the title bar: primary (blue) button "Open the Library" | 2 Dec: step 7 approved as drawn, closing button "Open the Library" (option B) (ROADMAP) | BUILT |
| IS7-009 | Left column 300 px, label "Steps", seven rows 40 px each with a 22 px round number badge, in order: 1 Where is your music now?; 2 What Crate found; 3 Where the library lives; 4 How the folders look; 5 Check the plan; 6 Copying and checking; 7 Keep your other DJ apps working | - | BUILT |
| IS7-010 | Step 1 "Where is your music now?" is done: green-dark badge with ✓, muted text | - | BUILT |
| IS7-011 | Step 2 "What Crate found" is done: green-dark badge with ✓, muted text | - | BUILT |
| IS7-012 | Step 3 "Where the library lives" is done: green-dark badge with ✓, muted text | - | BUILT |
| IS7-013 | Step 4 "How the folders look" is done: green-dark badge with ✓, muted text | - | BUILT |
| IS7-014 | Step 5 "Check the plan" is done: green-dark badge with ✓, muted text | - | BUILT |
| IS7-015 | Step 6 "Copying and checking" is done: green-dark badge with ✓, muted text | - | BUILT |
| IS7-016 | Step 7 "Keep your other DJ apps working" is current: selected row background, white text, blue-fill badge with the number | - | BUILT |
| IS7-017 | Grey line under the rows: "Nothing is moved until step 6." | - | BUILT |
| IS7-018 | Heading "Keep your other DJ apps working" | 2 Dec: step 7 approved as drawn, closing button "Open the Library" (option B) (ROADMAP) | BUILT |
| IS7-019 | Sub text "Traktor and rekordbox still point at the old locations. Crate can write an updated collection file for each one. It never edits their own files; you import the new one when you’re ready." | Q-65c: new files only, never edit other apps' files (BACKLOG-v2) | BUILT |
| IS7-020 | Card "Traktor": name, text "collection.nml not found", button "Write updated collection…" | 2 Dec: step 7 approved as drawn, closing button "Open the Library" (option B) (ROADMAP) | BUILT |
| IS7-021 | Card "rekordbox": name, text "pick the XML you exported from rekordbox", button "Write updated XML…" | 2 Dec: step 7 approved as drawn, closing button "Open the Library" (option B) (ROADMAP) | BUILT |
| IS7-022 | Clicking "Open the Library" closes the guide and opens the Library | 2 Dec: step 7 approved as drawn, closing button "Open the Library" (option B) (ROADMAP) | BUILT (test: is7_022_open_the_library_ends_the_guide_on_the_library_page; hook CRATE_SHOT_SETUP_OPENED=1) |
| IS7-023 | Right panel "Plan summary", 340 px, header label "Plan summary" and a small collapse button "›" (tooltip "Collapse panel (Ctrl+B)"); clicking it collapses the panel | 29 Nov: right side panel collapsible on every screen (ROADMAP) | BUILT |
| IS7-024 | Plan summary list, label column muted 110 px, rows in order: Tracks "3,311 · 98.4 GB to copy"; Free after "312 GB"; Duplicates "27 copied once"; Time "about 1 h 40 min"; Online-only "412 files in OneDrive, about 3.1 GB"; Library "C:\CrateLibrary"; Folder layout "Artist, then file" | 27 Nov: library C:\CrateLibrary confirmed; duplicates copied once (ROADMAP) | DIMMED (duplicates are not detected in the plan) |
| IS7-025 | Plan summary card, muted text: "Traktor and rekordbox still point at the old locations. Crate writes an updated collection file for each one in step 7 and never edits their own files." | 2 Dec: "Setup guide, no clean-up" (ImportSetup approved as drawn, step 8 removed; ROADMAP) | BUILT |
