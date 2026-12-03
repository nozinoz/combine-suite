# Import — inventory

Checklist DEV3 builds against. The board Import.dc.html is the standard; every line below is on it. Interactive: source list, tick boxes and option rows work on the board; the numbers recompute.

## Shell
1. Top bar, rail (Import tile selected), footer: as in Main.inventory.md items 1–3.

## Page title row
2. Title "Import"; sub text "Bring in a stick or another DJ app: cues, loops, grids, playlists and settings. The source is never changed."
3. Right buttons: "Choose a file or folder…", "Look again".

## Four step cards (4 equal columns)
### Card 1 — label "1. Source"
4. Sub "Plugged-in sticks and installed apps are found for you. Pick one."
5. Seven radio rows (round tick, title, sub line, badge right). Selected row: blue outline, blue-grey fill, ✓. Order, wording, badge:
   1. "rekordbox / Pioneer CDJ USB" — "E:\ Gig stick (exFAT)" — badge "plugged in" (green) — default selected
   2. "rekordbox on this computer" — "its library on C:\" — "installed"
   3. "Serato" — "crates and library on C:\" — "installed"
   4. "Traktor" — "collection on C:\" — "installed"
   5. "VirtualDJ" — "database and playlists on C:\" — "installed"
   6. "Mixxx" — "library and playlists on C:\" — "installed"
   7. "Something else…" — "a file or folder: M3U, text list, XML, Engine DJ" — "choose"
6. Picking a source resets every choice to its defaults and re-fills cards 2–4 and the side panel.
7. Green note with 🔒: bold "Read only." then "Crate only reads. Nothing on the stick or in {source name} is changed." ({source name} = the app name of the picked source: "rekordbox / Pioneer CDJ USB", "rekordbox", "Serato", "Traktor", "VirtualDJ", "Mixxx", "the file").

### Card 2 — label "2. What"
8. Sub "Everything, or only the playlists and crates you tick. Folders keep their layout."
9. Row with tick box: "Everything in {source name}" and right text "{total} tracks". Ticked by default; clicking toggles. Unticking clears every list tick.
10. Label (per source): USB "Playlists on the stick"; rekordbox "Playlists and folders"; Serato "Crates"; Traktor "Playlists and folders"; VirtualDJ "Playlists and folders"; Mixxx "Crates and playlists"; Other "Lists in the file".
11. List rows (tick box, name, count; 34 px). While "Everything" is ticked all are ticked; clicking one list unticks "Everything" and leaves only that list ticked; further clicks toggle each. Data per source (name, tracks):
    - USB: Doors and arrivals 112 · Dinner quiet 96 · Party opener 140 · First dance set 88 · Floor fillers 210 · Peak hour 260 · Closer 44 · Warm-up 254
    - rekordbox: Warm-up 320 · Peak 540 · Weddings 288 · Radio 150 · Archive 1,980
    - Serato: Warm-up 342 · Peak 410 · Open format 520 · Weddings 238 · Hip hop 1,016
    - Traktor: Club nights 380 · Residency 296 · Warm-up 210 · Radio 124 · Archive 1,402
    - VirtualDJ: Favourites 188 · Latin 412 · Disco 276 · Requests 94
    - Mixxx: Hot 160 · Chill 140 · Last gig 72
    - Other: gig-list.m3u8 64
12. Label "Configuration"; sub "The look and feel you set up in {source name}."; four tick rows: ✓ "Cue colours and names" · ✓ "Key display (Camelot / Open Key / classic)" · ✓ "Grid and quantise defaults" · unticked "Controller mappings (saved as a note)".

### Card 3 — label "3. How"
13. Sub "Where the music files end up."
14. Two radio rows: "Copy the music files into the Crate library" / "a safe copy; the originals stay where they are" (default selected); "Use the files where they are" / "library data only, no copying".
15. Amber note (ⓘ), shown only for the USB source when "Use the files where they are" is picked: bold "The stick will not be there at the gig." then "Tracks used in place stop working when it is unplugged. Copy them to keep them."
16. Divider, then four tick rows: ✓ "Bring cues, loops, grids, colours and ratings" · ✓ "Bring playlists and folders" · ✓ "Correct MP3 cue times (other apps count a few ms differently)" · unticked "Bring play counts and history".
17. Box, label "How it reads {source name}", text per source:
    - USB: "Reads the stick's export: tracks, cues, loops, grids, playlists and folders."
    - rekordbox: "Reads the rekordbox library: tracks, cues, loops, grids, playlists and folders."
    - Serato: "Reads the crates and library. Cues and loops stored inside the audio files are read from the files."
    - Traktor: "Reads the collection file: tracks, cues, loops, grids, playlists and folders."
    - VirtualDJ: "Reads the database and playlists: tracks, cues, loops, grids."
    - Mixxx: "Reads the library and playlists: tracks, cues, loops, grids, crates."
    - Other: "Reads whatever the file holds: track lists, and cues, loops and grids when it has them."
    then always: "If {source name} is open, Crate reads a copy, so it is not disturbed."

### Card 4 — label "4. If a track is already in Crate"
18. Sub "Matched by file, then by title and length."
19. Group "Which music file to keep" (radio rows: round tick, title 200 px, grey explanation): "Keep the better quality" / "format, then bitrate and sample rate" (default) · "Keep the one in Crate" / "the new file is not copied" · "Keep both files" / "both stay in the library".
20. Two grey paragraphs: "Better quality is judged by format first (lossless over lossy), then bitrate and sample rate. A bigger file is not always the better one." and "The other file stays where it is; Crate never deletes music."
21. Group "Cues and loops": "Keep mine" / "theirs are left out" · "Use theirs" / "mine are replaced, kept in History" · "Keep both" / "theirs go in a second set named “From {source name}”" (default Keep both).
22. Group "Beat grids": "Keep mine" / "theirs are left out" (default) · "Use theirs" / "mine are replaced, kept in History" · "Ask me for each track" / "a list opens before anything is written".
23. Group "Ratings, colours, comments": "Fill the gaps only" / "only empty fields get theirs" (default) · "Use theirs" / "overwrite".
24. Group "Playlists with the same name": "Merge into mine" / "tracks are added, none removed" (default) · "Keep both" / "theirs get “(from {source name})”" · "Skip theirs" / "nothing is added".

## Below the cards
25. Sub line "First time with Crate? The setup guide finds your music folders." with blue link "Open the setup guide".

## Right panel "Check before import" (340 px)
26. Header label "Check before import" and "›" (aria "Collapse panel", tooltip "Collapse panel (Ctrl+B)").
27. Line "{total} tracks · nothing has been written yet".
28. Facts grid: Source = "{source name}" (USB adds " · E:\") · What = "everything · {n} lists" or "{k} of {n} lists" · New to Crate = 62% of total "tracks" · Already in Crate = 38% of total "tracks" · Music files = "copied · {GB} GB" (total × 0.0064) or "used in place · library data only" · Time = "about {m} min" (copy: total/60, in place: total/900, minimum 1).
29. Green pill "🔒 read only".
30. Card "Conflicts and how they resolve": four rows, amber ●, text, right small result:
    - "{n} tracks have a different music file" → "keep the better" / "keep mine" / "keep both"
    - "{n} tracks have different cues" → "keep mine" / "use theirs" / "keep both"
    - "{n} tracks have a different beat grid" → "keep mine" / "use theirs" / "you decide"
    - "{n} playlists share a name" → "merge" / "keep both" / "skip"
    Counts: file = 18% of "already", cues = 31%, grids = 12%, playlists = min(2, lists picked). Results follow the card-4 choices live.
    Blue link "Review the conflicts one by one…".
31. Card "Won't come in from {source name}": rows ✕ amber, item, right small reason; per source then always a last row "Controller mappings" / "saved as a note":
    - USB: Phrase analysis / Crate analyses again · Sampler banks / not read · Hot-cue colour names / nearest Crate colour
    - rekordbox: Phrase analysis / Crate analyses again · Sampler banks / not read · Cloud library links / not read
    - Serato: Sample banks / not read · Flips / not read · Beat-grid lock flags / nearest Crate setting
    - Traktor: Remix sets / not read · Stem files made by Traktor / listed, not imported · Cue types with no Crate match / become plain cues
    - VirtualDJ: Sampler banks / not read · Video settings / not read · Automix rules / not read
    - Mixxx: Effect chains / not read · Controller scripts / not read · Skin settings / not read
    - Other: Anything the file does not hold / nothing to read · Unknown fields / skipped, listed in the log
32. Bottom: primary button "Import" (36 px); red button "Cancel" (tooltip "Clears every choice back to the defaults") which resets all choices; sub text "Cancel clears every choice back to the defaults".

## Defaults
33. Source: first (USB). Everything ticked. Files: copy. Keep file: better. Cues: both. Grids: mine. Ratings etc.: gaps. Playlists: merge.
34. Board prop "source" can preselect any of the seven sources.
