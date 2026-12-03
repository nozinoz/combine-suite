# Get music — inventory

Checklist DEV3 builds against. The board GetMusic.dc.html is the standard; every line below is on it. Interactive: the two tabs, row selection and the right-click menus (shown by clicking a row on the board).

## Shell
1. Top bar, rail (Get music tile selected), footer: as in Main.inventory.md items 1–3.

## Page title row
2. Title "Get music"; sub "Everything lands in Inbox: new arrivals, analysed, for you to accept".
3. Right buttons: "Add a list of songs…", "Search all missing".

## Tab row
4. Segment with two tabs: "Search results · 5" (default selected), "Downloads · 5". Selected = blue-grey fill, white.
5. Note beside it: on Search results "Right-click a result for options (click a row on this board)"; on Downloads "Right-click a download for options (click a row on this board). Options depend on its state."

## Tab: Search results
6. Search row: field (36 px) with ⌕ and the query "Sample track 12"; primary button "Search Soulseek"; button "Filter"; green pill "Soulseek: connected".
7. Result table columns in order (widths): "File" (3 fr) · "Format" 80 px · "Quality" 110 px · "Size" 90 px · "Length" 80 px · "From" 130 px · "Speed" 100 px · "Check" 120 px.
8. Five result rows (file, format, quality, size, length, from, speed, check):
   1. Artist 12 - Sample track 12 (Extended).flac / FLAC / 1411 kbps / 41.2 MB / 7:02 / user_one / 4.1 MB/s / checked
   2. Artist 12 - Sample track 12.mp3 / MP3 / 320 kbps / 16.8 MB / 7:01 / user_two / 1.8 MB/s / checked
   3. Artist 12 - Sample track 12 (Radio edit).mp3 / MP3 / 256 kbps / 9.4 MB / 3:58 / user_three / 0.9 MB/s / not checked
   4. Artist 12 - Sample track 12 (Remix).flac / FLAC / 1411 kbps / 38.9 MB / 6:41 / user_four / 2.2 MB/s / checked
   5. Artist 12 - Sample track 12.aiff / AIFF / 1411 kbps / 78.0 MB / 7:02 / user_five / 3.4 MB/s / checked
9. Quality text green for FLAC, grey otherwise. Check pill: "checked" green, "not checked" amber. Selected row (first by default) has the blue-grey fill; clicking a row selects it and opens its menu.
10. Result menu "Result options" (250 px, opens at x 420 beside the selected row), items in order with glyph, separator lines marked ―:
    1. ⇩ Download file(s)
    2. ⇩ Download folder(s)
    3. ▤ Browse folder
    ― 4. ✉ Message user
    5. + Add user to list
    6. ▤ Browse user's files
    7. ⓘ Get user info
    8. ✎ Add user note
    9. ◔ Alert when user goes online
    ― 10. ⊘ Unshare files from user
    11. ✕ Ignore user
    Clicking any item closes the menu.

## Tab: Downloads
11. Top row: sub "Files land in Inbox, where you accept them. Pauses while Harvesta is playing."; right small buttons "Pause all", "Clear finished".
12. Table columns: "File" (3 fr) · "From" 130 px · "Size" 90 px · "Progress" 260 px (bar + percent) · "Speed" 100 px · "Status" 200 px.
13. Five rows (file, from, size, percent, speed, status pill):
    1. Artist 12 - Sample track 11.flac / user_one / 38.2 MB / 64% / 4.1 MB/s / "Downloading" (blue chip), blue bar
    2. Artist 12 - Sample track 12 (Extended).flac / user_one / 41.2 MB / 0% / - / "Queued (place 3)" (plain pill), blue bar
    3. Artist 12 - Sample track 09.mp3 / user_two / 16.8 MB / 100% / - / "Done, in Inbox" (green pill), green bar
    4. Artist 12 - Sample track 04 (Remix).mp3 / user_three / 9.4 MB / 31% / 0.9 MB/s / "Downloading" (blue chip), blue bar
    5. Artist 12 - Sample track 07.flac / user_four / 36.0 MB / 12% / - / "Failed: user went offline" (red pill), red bar
14. Menu "Download options" (250 px, at x 300) depends on the row; ― marks a separator:
    - Row 1 (Downloading) and row 4: Pause · Cancel download ― Browse user's files · Message user · Get user info (icons ‖ ✕ ▤ ✉ ⓘ)
    - Row 2 (Queued): Move to top of queue · Pause · Cancel download ― Browse user's files · Message user · Get user info (icons ↑ ‖ ✕ ▤ ✉ ⓘ)
    - Row 3 (Done): Show in Inbox · Open folder ― Clear from list (icons ▤ ▤ ✕)
    - Row 5 (Failed): Retry now (↻) · Retry when the user is online (◔) ― Clear from list (✕) ― Browse user's files (▤) · Message user (✉)
15. The menu shows for the first row when the tab opens; clicking a row moves it; clicking an item closes it.

## Right panel "Downloads" (340 px)
16. Header: label "Downloads", "2 active", "›" (aria "Collapse panel", tooltip "Collapse panel (Ctrl+B)").
17. Card: "Sample track 11" and "64%" with a blue bar at 64%.
18. Card: "Sample track 12" and "queued (place 3)".
19. Sub "Pauses while Harvesta is playing".
20. Label "Want list · 7"; text "Songs you did not have when you needed them: guest requests, tracks from a set check, and ones you noted at a gig. Crate keeps looking for them."
21. Label "Streaming"; text "Streaming services appear as extra sources in the library tree, later in the plan."; small button "Connect (later)".

## Empty version
22. See EmptyStates: "Search results · 0", "Search Soulseek for a song", "Downloads · 0", "No downloads", "Want list · 0", "Nothing on the want list", "Soulseek: not connected".
