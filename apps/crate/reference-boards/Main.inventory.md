# Main (Home) — inventory

Checklist DEV3 builds against. The board Main.dc.html is the standard; every line below is on it.

## Shell (same on every page; listed once)
1. Top bar, 40 px: Crate mark placeholder (14 px dashed square), word "Crate" (Helvetica Neue light 16 px); right side: red pill "Harvesta live · heavy jobs paused" (red dot, `pill bad`), small button "This laptop · C:\CrateLibrary", small button "Open Harvesta".
2. Rail, 80 px, icon above label, 66x58 tiles, in order: ⌂ Home, ♪ Library, ⇩ Import, ⌕ Get music, ⚡ Organise, ▶ Gigs, ⇪ Export, ⚙ Prefs. Selected tile = blue-grey fill, white text (here Home). At the bottom: "Edit · View".
3. Footer, 36 px: green dot "Import done: 3,311 of 3,311 tracks, 0 skipped, 14 marked unverified"; "Backup made before import · 27 Nov 13:02"; right: "Pre-listen · nothing playing · Headphones (cue)".

## Page title row (64 px)
4. Title "Home" (20 px).
5. Sub text "C:\CrateLibrary · Crate opens here".
6. Right: primary button "Open Library".

## Cards (grid, 3 columns, 16 px gap, 6 cards, each: label, big line, line, sub line, small button)
7. LIBRARY: "3,311 tracks" / "14 unverified" / "3 files missing" / button "Open Missing files".
8. INBOX: "12 new arrivals" / "since the last import" / "from Soulseek and folders" / button "Open Inbox".
9. NEXT GIG · 6 DEC: "Sample wedding and party" / "9 playlists · 212 tracks" / "4 things to fix before the gig" / button "Open the gig".
10. WANT LIST: "7 tracks" / "2 found, waiting to download" / "Soulseek search ready" / button "Open want list".
11. DEVICES: "3 of 4 online" / "Mini PC 4,020 · Carbon 2,870" / "Gig laptop offline" / button "Open device list".
12. LAST IMPORT: "27 Nov 13:02" / "3,311 of 3,311, 0 skipped" / "backup made before import" / button "Open the report".

## Recently added (card below the grid)
13. Label "Recently added"; five rows, each: name (300 px), second text (240 px), key·BPM or BPM·key, right-aligned age:
    1. "Sample track 03 × Sample track 12 (Mashup)" / "rendered from a mashup" / "124 · 8A" / "today"
    2. "Sample track 12" / "Artist 12" / "8A · 125" / "yesterday"
    3. "Sample track 27" / "Artist 27" / "9A · 123" / "yesterday"
    4. "Sample track 08" / "Artist 08" / "7A · 125" / "2 days ago"
    5. "Sample track 31" / "Artist 31" / "8B · 124" / "2 days ago"

## Behaviour
14. Static board (no script state). Buttons are drawn only; Home is the opening page, first in the rail.
15. Empty versions of every card and of Recently added are on EmptyStates.
