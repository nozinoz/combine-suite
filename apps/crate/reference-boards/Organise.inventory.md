# Organise — inventory

Checklist DEV3 builds against. The board Organise.dc.html is the standard; every line below is on it. Static board (no script state).

## Shell
1. Top bar, rail (Organise tile selected), footer: as in Main.inventory.md items 1–3.

## Page title row
2. Title "Organise"; sub "Smart playlists, MyTag, related tracks and the To play list".
3. Right buttons: "Update live", primary "Save smart playlist".

## Left column (3 fr), two cards
### Card "Smart playlist"
4. Header: "Smart playlist"; name field "Deep, 124-128, 4+ stars" (280 px); green pill "211 tracks match" (right).
5. Line "Match", small button "all", "of these".
6. Three rule rows (field 160 px · operator 140 px · value 200 px · remove button "×" aria "Remove rule"):
   1. BPM · between · 124 and 128
   2. Rating · at least · 4 stars
   3. Genre · is · deep house
7. Small buttons "+ Rule", "+ Group (any of)".
8. Sub: `Same as search: bpm:124-128 rating:>=4 genre:"deep house" (mytag:peak OR energy:>=7)`

### Card "MyTag"
9. Header "MyTag"; right sub "3 tracks selected · tap to tag, Alt-click to filter".
10. Tag pills (28 px): peak · opener · vocal · dub · closer · warm · sing-along; then small buttons "+" and "+ Tag group".

## Right column (2 fr): card "Related to Sample track 03"
11. Header: "Related to Sample track 03", sub "124 BPM · 8A", right small button "Start a mashup".
12. Five rows: match percent (blue), title, key (green), BPM (grey), play button "▶" (aria "Pre-listen"):
    1. 94% Sample track 12 · 8A · 124
    2. 91% Sample track 27 · 9A · 123
    3. 88% Sample track 08 · 7A · 125
    4. 85% Sample track 31 · 8B · 124
    5. 80% Sample track 19 · 8A · 126

## Right panel "To play" (340 px)
13. Header: label "To play", "4 tracks", "›" (aria "Collapse panel", tooltip "Collapse panel (Ctrl+B)").
14. Sub "What you mean to play next; shared with Harvesta."
15. Four rows (38 px): drag handle ⋮⋮, colour bar, title, key · BPM:
    1. purple · Sample track 07 · 7A · 127
    2. green · Sample track 10 · 9B · 128
    3. purple · Sample track 13 · 9A · 124
    4. blue · Sample track 16 · 9A · 127
16. Label "Palettes"; text "Drop tracks into a colour while you dig; then build the night."; five colour squares 28 px: blue, green, amber, purple, red.

## Empty version
17. See EmptyStates: "No rules yet. Add a rule to see matching tracks.", "No tags yet", "Select a track to see related tracks", "Nothing queued".
