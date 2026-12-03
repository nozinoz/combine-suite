# Import setup guide, step 5 checklist (IS5)

Purpose: Show the exact copy plan before anything runs; the Start copying button begins step 6.

Standard: board.dc.html in this folder; wording in strings.md. Each row is one visible element or behaviour a checker can answer yes/no from a screenshot or a click. Status values: TODO, DONE, FAIL.

| ID | Item | Where decided | Status |
|---|---|---|---|
| IS5-001 | Top bar, 40 px: dashed 14 px square placeholder, then the word "Crate" in Helvetica Light 16 px | - | BUILT |
| IS5-002 | Top bar right side, in order: red pill with dot "Harvesta live · heavy jobs paused"; small button "This laptop · C:\CrateLibrary"; small button "Open Harvesta" | - | BUILT |
| IS5-003 | Left rail, 80 px, items in order: Home, Library, Import, Get music, Organise, Gigs, Export, Prefs; "Edit · View" at the bottom; "Import" shown selected (selected background, white text), the rest muted | 29 Nov: "home and preferences are always visible"; right-click the rail to edit (ROADMAP) | BUILT |
| IS5-004 | Footer, 36 px: green dot + "Import done: 3,311 of 3,311 tracks, 0 skipped, 14 marked unverified"; "Backup made before import · 27 Nov 13:02"; right-aligned "Pre-listen · nothing playing · Headphones (cue)" | - | BUILT |
| IS5-005 | Page title bar 64 px: title "Import" (20 px) | - | BUILT |
| IS5-006 | Subtitle reads exactly "Setup guide · step 5 of 7: check the plan" | 2 Dec: "Setup guide, no clean-up" (ImportSetup approved as drawn, step 8 removed; ROADMAP) | BUILT |
| IS5-007 | Right of the title bar: button "Back" | 2 Dec: "Setup guide, no clean-up" (ImportSetup approved as drawn, step 8 removed; ROADMAP) | BUILT |
| IS5-008 | Right of the title bar: primary (blue) button "Start copying" | 2 Dec: "Setup guide, no clean-up" (ImportSetup approved as drawn, step 8 removed; ROADMAP) | BUILT |
| IS5-009 | Left column 300 px, label "Steps", seven rows 40 px each with a 22 px round number badge, in order: 1 Where is your music now?; 2 What Crate found; 3 Where the library lives; 4 How the folders look; 5 Check the plan; 6 Copying and checking; 7 Keep your other DJ apps working | - | BUILT |
| IS5-010 | Step 1 "Where is your music now?" is done: green-dark badge with ✓, muted text | - | BUILT |
| IS5-011 | Step 2 "What Crate found" is done: green-dark badge with ✓, muted text | - | BUILT |
| IS5-012 | Step 3 "Where the library lives" is done: green-dark badge with ✓, muted text | - | BUILT |
| IS5-013 | Step 4 "How the folders look" is done: green-dark badge with ✓, muted text | - | BUILT |
| IS5-014 | Step 5 "Check the plan" is current: selected row background, white text, blue-fill badge with the number | - | BUILT |
| IS5-015 | Step 6 "Copying and checking" is not reached: grey badge with the number, muted text | - | BUILT |
| IS5-016 | Step 7 "Keep your other DJ apps working" is not reached: grey badge with the number, muted text | - | BUILT |
| IS5-017 | Grey line under the rows: "Nothing is moved until step 6." | - | BUILT |
| IS5-018 | Heading "Check the plan" | 2 Dec: "Setup guide, no clean-up" (ImportSetup approved as drawn, step 8 removed; ROADMAP) | BUILT |
| IS5-019 | Sub text "This is exactly what will happen. Nothing runs until you press Start." | 27 Nov: dry-run plan before any copy (ROADMAP) | BUILT |
| IS5-020 | Plan table in a card; columns From (wide), To (wide), Note (240 px) | 2 Dec: "Step 5 Note column keeps only the v37 notes" (ROADMAP) | BUILT (long paths end in an ellipsis with the full path in the tooltip; test is5_020_a_long_path_ends_in_an_ellipsis_and_a_short_one_is_whole) |
| IS5-021 | Plan row: From "D:\Music\Deep\Sample track 01.mp3" · To "C:\CrateLibrary\Music\Artist 01\Sample track 01.mp3" · Note "copy" | 2 Dec: "Setup guide, no clean-up" (ImportSetup approved as drawn, step 8 removed; ROADMAP) | BUILT |
| IS5-022 | Plan row: From "E:\Sets\Sample track 02.flac" · To "C:\CrateLibrary\Music\Artist 02\Sample track 02.flac" · Note "copy" | 2 Dec: "Setup guide, no clean-up" (ImportSetup approved as drawn, step 8 removed; ROADMAP) | BUILT |
| IS5-023 | Plan row: From "E:\Sample track 02.mp3" · To "(same song as the FLAC)" · Note "duplicate, copied once" (amber text) | 2 Dec: "Setup guide, no clean-up" (ImportSetup approved as drawn, step 8 removed; ROADMAP) | DIMMED (duplicates are not detected in the plan) |
| IS5-024 | Plan row: From "OneDrive\Tunes\Sample track 09.mp3" · To "C:\CrateLibrary\Music\Artist 09\Sample track 09.mp3" · Note "online-only, download first" (amber text) | 2 Dec: "Setup guide, no clean-up" (ImportSetup approved as drawn, step 8 removed; ROADMAP) | BUILT |
| IS5-025 | Plan row: From "F:\Gig stick\Sample track 13.aiff" · To "C:\CrateLibrary\Music\Artist 13\Sample track 13.aiff" · Note "copy" | 2 Dec: "Setup guide, no clean-up" (ImportSetup approved as drawn, step 8 removed; ROADMAP) | BUILT |
| IS5-026 | Progress card below the table, title "Copying and checking", right-aligned grey "1,284 of 3,311 tracks · 38.2 of 98.4 GB · about 58 min left" | 2 Dec: "Setup guide, no clean-up" (ImportSetup approved as drawn, step 8 removed; ROADMAP) | BUILT |
| IS5-027 | Progress bar at 39% | 2 Dec: "Setup guide, no clean-up" (ImportSetup approved as drawn, step 8 removed; ROADMAP) | BUILT |
| IS5-028 | Green pill "1,284 verified identical"; plain pill "0 failed"; amber pill "Waiting for USB "Gig stick" (unplugged)" | Q-64b: copy byte-verified, resumes after unplug (BACKLOG-v2) | BUILT |
| IS5-029 | Small buttons right of the pills: "Pause" and "Show log" | 2 Dec: "Setup guide, no clean-up" (ImportSetup approved as drawn, step 8 removed; ROADMAP) | BUILT |
| IS5-030 | Grey line: "Runs in the background. It pauses on its own while Harvesta is playing, and carries on after a restart or an unplugged drive." | Q-64b; 27 Nov: pauses while Harvesta plays (ROADMAP) | BUILT |
| IS5-031 | Right panel "Plan summary", 340 px, header label "Plan summary" and a small collapse button "›" (tooltip "Collapse panel (Ctrl+B)"); clicking it collapses the panel | 29 Nov: right side panel collapsible on every screen (ROADMAP) | BUILT |
| IS5-032 | Plan summary list, label column muted 110 px, rows in order: Tracks "3,311 · 98.4 GB to copy"; Free after "312 GB"; Duplicates "27 copied once"; Time "about 1 h 40 min"; Online-only "412 files in OneDrive, about 3.1 GB"; Library "C:\CrateLibrary"; Folder layout "Artist, then file" | 27 Nov: library C:\CrateLibrary confirmed; duplicates copied once (ROADMAP) | DIMMED (duplicates are not detected in the plan) |
| IS5-033 | Plan summary card, muted text: "Traktor and rekordbox still point at the old locations. Crate writes an updated collection file for each one in step 7 and never edits their own files." | 2 Dec: "Setup guide, no clean-up" (ImportSetup approved as drawn, step 8 removed; ROADMAP) | BUILT |
