# Import: checklist

The Import page: choose a source, what, how, and conflict rules; the Check before import panel. Approved 30 Nov.

Board: board.dc.html (the standard). Wording: strings.md. Status values: TODO, DONE, FAIL. All rows start at TODO.


### Shell (same on every page)

| ID | Item | Where decided | Status |
|---|---|---|---|
| IMP-001 | Top bar is 40 px high: a 14 px dashed square mark placeholder, then the word "Crate" in thin Helvetica Neue 16 px | - | BUILT |
| IMP-002 | Top bar right side, in order: a red pill with a red dot reading "Harvesta live · heavy jobs paused"; small button "This laptop · C:\CrateLibrary"; small button "Open Harvesta" | - | BUILT |
| IMP-003 | Rail is 80 px wide with tiles 66 x 58, icon above label, in this order: ⌂ "Home", ♪ "Library", ⇩ "Import", ⌕ "Get music", ⚡ "Organise", ▶ "Gigs", ⇪ "Export", ⚙ "Prefs" | User 29 Nov: "home and preferences are always visible" and "right click to edit is enough"; User 29 Nov: "I want the section rail editable menu on the left" | BUILT |
| IMP-004 | The "Import" rail tile is selected (blue-grey fill, white text); the others have grey text and no fill | - | BUILT |
| IMP-005 | Rail bottom shows "Edit · View" in small grey text | - | BUILT |
| IMP-006 | Footer is 36 px high: a green dot and "Import done: 3,311 of 3,311 tracks, 0 skipped, 14 marked unverified"; then grey "Backup made before import · 27 Nov 13:02"; right-aligned grey "Pre-listen · nothing playing · Headphones (cue)" | - | BUILT |

### Page title row

| ID | Item | Where decided | Status |
|---|---|---|---|
| IMP-007 | Title "Import"; sub "Bring in a stick or another DJ app: cues, loops, grids, playlists and settings. The source is never changed." | User 29 Nov: import from USB sticks and rekordbox, Serato, Traktor, VirtualDJ, Mixxx "and anything else"; read-only on the source; music files never moved or renamed | BUILT |
| IMP-008 | Right buttons "Choose a file or folder…" and "Look again" | - | BUILT |

### Layout

| ID | Item | Where decided | Status |
|---|---|---|---|
| IMP-009 | Four step cards side by side in equal columns, labelled "1. Source", "2. What", "3. How", "4. If a track is already in Crate" | User 30 Nov: approved the Import board (source, what, how, conflicts, check panel, red Cancel) | BUILT |
| IMP-010 | Under the cards: sub "First time with Crate? The setup guide finds your music folders." with a blue link "Open the setup guide" | - | BUILT |

### Card 1, Source

| ID | Item | Where decided | Status |
|---|---|---|---|
| IMP-011 | Label "1. Source"; sub "Plugged-in sticks and installed apps are found for you. Pick one." | - | BUILT |
| IMP-012 | Seven radio rows each with a round tick, title, sub line and badge; the selected row has a blue outline, blue-grey fill and ✓ | - | BUILT |
| IMP-013 | Row 1 "rekordbox / Pioneer CDJ USB", sub "E:\ Gig stick (exFAT)", green badge "plugged in"; selected by default | - | BUILT |
| IMP-014 | Row 2 "rekordbox on this computer", sub "its library on C:\", badge "installed" | - | BUILT |
| IMP-015 | Row 3 "Serato", sub "crates and library on C:\", badge "installed" | - | BUILT |
| IMP-016 | Row 4 "Traktor", sub "collection on C:\", badge "installed" | - | BUILT |
| IMP-017 | Row 5 "VirtualDJ", sub "database and playlists on C:\", badge "installed" | - | BUILT |
| IMP-018 | Row 6 "Mixxx", sub "library and playlists on C:\", badge "installed" | - | BUILT |
| IMP-019 | Row 7 "Something else…", sub "a file or folder: M3U, text list, XML, Engine DJ", badge "choose" | - | BUILT |
| IMP-020 | Picking a source resets every choice to its defaults and re-fills cards 2 to 4 and the side panel | - | BUILT |
| IMP-021 | Green note with 🔒: bold "Read only." then "Crate only reads. Nothing on the stick or in {source name} is changed." where {source name} is "rekordbox / Pioneer CDJ USB", "rekordbox", "Serato", "Traktor", "VirtualDJ", "Mixxx" or "the file" for the picked source | User 29 Nov: import from USB sticks and rekordbox, Serato, Traktor, VirtualDJ, Mixxx "and anything else"; read-only on the source; music files never moved or renamed | BUILT |

### Card 2, What

| ID | Item | Where decided | Status |
|---|---|---|---|
| IMP-022 | Label "2. What"; sub "Everything, or only the playlists and crates you tick. Folders keep their layout." | - | BUILT |
| IMP-023 | Tick row "Everything in {source name}" with right text "{total} tracks"; ticked by default; clicking toggles it | - | BUILT |
| IMP-024 | Unticking "Everything" clears every list tick | - | BUILT |
| IMP-025 | List label per source: USB "Playlists on the stick"; rekordbox "Playlists and folders"; Serato "Crates"; Traktor "Playlists and folders"; VirtualDJ "Playlists and folders"; Mixxx "Crates and playlists"; Other "Lists in the file" | - | BUILT (readers: src/vdj_import.rs, src/rb_usb.rs, src/rb_db.rs, other_import.rs; read only) |
| IMP-026 | List rows (34 px: tick box, name, count); while "Everything" is ticked all rows are ticked | - | BUILT |
| IMP-027 | Clicking a list row unticks "Everything" and leaves only that row ticked; further clicks toggle each row | - | BUILT |
| IMP-028 | USB lists: Doors and arrivals 112, Dinner quiet 96, Party opener 140, First dance set 88, Floor fillers 210, Peak hour 260, Closer 44, Warm-up 254 | - | BUILT (readers: src/vdj_import.rs, src/rb_usb.rs, src/rb_db.rs, other_import.rs; read only) |
| IMP-029 | rekordbox lists: Warm-up 320, Peak 540, Weddings 288, Radio 150, Archive 1,980 | - | BUILT (readers: src/vdj_import.rs, src/rb_usb.rs, src/rb_db.rs, other_import.rs; read only) |
| IMP-030 | Serato lists: Warm-up 342, Peak 410, Open format 520, Weddings 238, Hip hop 1,016 | - | BUILT |
| IMP-031 | Traktor lists: Club nights 380, Residency 296, Warm-up 210, Radio 124, Archive 1,402 | - | BUILT |
| IMP-032 | VirtualDJ lists: Favourites 188, Latin 412, Disco 276, Requests 94 | - | BUILT (readers: src/vdj_import.rs, src/rb_usb.rs, src/rb_db.rs, other_import.rs; read only) |
| IMP-033 | Mixxx lists: Hot 160, Chill 140, Last gig 72 | - | BUILT |
| IMP-034 | Other list: gig-list.m3u8 64 | - | BUILT |
| IMP-035 | Label "Configuration"; sub "The look and feel you set up in {source name}." | - | BUILT |
| IMP-036 | Configuration tick rows: ticked "Cue colours and names"; ticked "Key display (Camelot / Open Key / classic)"; ticked "Grid and quantise defaults"; unticked "Controller mappings (saved as a note)" | User 29 Nov: import from USB sticks and rekordbox, Serato, Traktor, VirtualDJ, Mixxx "and anything else"; read-only on the source; music files never moved or renamed | BUILT |

### Card 3, How

| ID | Item | Where decided | Status |
|---|---|---|---|
| IMP-037 | Label "3. How"; sub "Where the music files end up." | - | BUILT |
| IMP-038 | Radio "Copy the music files into the Crate library" with sub "a safe copy; the originals stay where they are"; selected by default | User 2 Dec: originals are never deleted, moved or renamed | BUILT |
| IMP-039 | Radio "Use the files where they are" with sub "library data only, no copying" | - | BUILT |
| IMP-040 | Amber note ⓘ, shown only for the USB source when "Use the files where they are" is picked: bold "The stick will not be there at the gig." then "Tracks used in place stop working when it is unplugged. Copy them to keep them." | - | BUILT (readers: src/vdj_import.rs, src/rb_usb.rs, src/rb_db.rs, other_import.rs; read only) |
| IMP-041 | After a divider, tick rows: ticked "Bring cues, loops, grids, colours and ratings"; ticked "Bring playlists and folders"; ticked "Correct MP3 cue times (other apps count a few ms differently)"; unticked "Bring play counts and history" | - | BUILT |
| IMP-042 | Box labelled "How it reads {source name}" with text per source, then always "If {source name} is open, Crate reads a copy, so it is not disturbed." | - | BUILT |
| IMP-043 | USB text: "Reads the stick's export: tracks, cues, loops, grids, playlists and folders." | - | BUILT (readers: src/vdj_import.rs, src/rb_usb.rs, src/rb_db.rs, other_import.rs; read only) |
| IMP-044 | rekordbox text: "Reads the rekordbox library: tracks, cues, loops, grids, playlists and folders." | - | BUILT (readers: src/vdj_import.rs, src/rb_usb.rs, src/rb_db.rs, other_import.rs; read only) |
| IMP-045 | Serato text: "Reads the crates and library. Cues and loops stored inside the audio files are read from the files." | - | BUILT |
| IMP-046 | Traktor text: "Reads the collection file: tracks, cues, loops, grids, playlists and folders." | - | BUILT |
| IMP-047 | VirtualDJ text: "Reads the database and playlists: tracks, cues, loops, grids." | - | BUILT (readers: src/vdj_import.rs, src/rb_usb.rs, src/rb_db.rs, other_import.rs; read only) |
| IMP-048 | Mixxx text: "Reads the library and playlists: tracks, cues, loops, grids, crates." | - | BUILT |
| IMP-049 | Other text: "Reads whatever the file holds: track lists, and cues, loops and grids when it has them." | - | BUILT |

### Card 4, If a track is already in Crate

| ID | Item | Where decided | Status |
|---|---|---|---|
| IMP-050 | Label "4. If a track is already in Crate"; sub "Matched by file, then by title and length." | - | BUILT |
| IMP-051 | Group "Which music file to keep" with radios: "Keep the better quality" / "format, then bitrate and sample rate" (default); "Keep the one in Crate" / "the new file is not copied"; "Keep both files" / "both stay in the library" | User 30 Nov: approved the Import board (source, what, how, conflicts, check panel, red Cancel) | BUILT |
| IMP-052 | Two grey paragraphs: "Better quality is judged by format first (lossless over lossy), then bitrate and sample rate. A bigger file is not always the better one." and "The other file stays where it is; Crate never deletes music." | User 2 Dec: originals are never deleted, moved or renamed | BUILT |
| IMP-053 | Group "Cues and loops": "Keep mine" / "theirs are left out"; "Use theirs" / "mine are replaced, kept in History"; "Keep both" / "theirs go in a second set named “From {source name}”" (default Keep both) | - | BUILT |
| IMP-054 | Group "Beat grids": "Keep mine" / "theirs are left out" (default); "Use theirs" / "mine are replaced, kept in History"; "Ask me for each track" / "a list opens before anything is written" | - | BUILT |
| IMP-055 | Group "Ratings, colours, comments": "Fill the gaps only" / "only empty fields get theirs" (default); "Use theirs" / "overwrite" | - | BUILT |
| IMP-056 | Group "Playlists with the same name": "Merge into mine" / "tracks are added, none removed" (default); "Keep both" / "theirs get “(from {source name})”"; "Skip theirs" / "nothing is added" | - | BUILT |

### Right panel "Check before import" (340 px)

| ID | Item | Where decided | Status |
|---|---|---|---|
| IMP-057 | Header label "Check before import" and button "›" (accessible name "Collapse panel", tooltip "Collapse panel (Ctrl+B)") | User 29 Nov: right-side panel collapsible on every screen; Q-20: collapses and reopens, state kept after a restart | BUILT |
| IMP-058 | Line "{total} tracks · nothing has been written yet" | - | BUILT |
| IMP-059 | Facts: Source "{source name}" (USB adds " · E:\"); What "everything · {n} lists" or "{k} of {n} lists"; New to Crate 62% of the total "tracks"; Already in Crate 38% of the total "tracks" | - | BUILT |
| IMP-060 | Fact Music files "copied · {GB} GB" (total x 0.0064) or "used in place · library data only" | - | BUILT |
| IMP-061 | Fact Time "about {m} min" (copy: total / 60, in place: total / 900, minimum 1) | - | BUILT |
| IMP-062 | Green pill "🔒 read only" | - | BUILT |
| IMP-063 | Card "Conflicts and how they resolve" with four rows with an amber ● | - | BUILT |
| IMP-064 | Conflict row "{n} tracks have a different music file" with result "keep the better", "keep mine" or "keep both" following the card 4 choice | - | BUILT |
| IMP-065 | Conflict row "{n} tracks have different cues" with result "keep mine", "use theirs" or "keep both" | - | BUILT |
| IMP-066 | Conflict row "{n} tracks have a different beat grid" with result "keep mine", "use theirs" or "you decide" | - | BUILT |
| IMP-067 | Conflict row "{n} playlists share a name" with result "merge", "keep both" or "skip" | - | BUILT |
| IMP-068 | Conflict counts: files 18% of "already", cues 31%, grids 12%, playlists the smaller of 2 and the lists picked; results change live with the card 4 choices | - | BUILT |
| IMP-069 | Blue link "Review the conflicts one by one…" | - | BUILT (readers: src/vdj_import.rs, src/rb_usb.rs, src/rb_db.rs, other_import.rs; read only) |
| IMP-070 | Card "Won't come in from {source name}" with rows ✕ in amber, item and a small reason on the right | - | BUILT |
| IMP-071 | USB rows: "Phrase analysis" / "Crate analyses again"; "Sampler banks" / "not read"; "Hot-cue colour names" / "nearest Crate colour" | - | BUILT (readers: src/vdj_import.rs, src/rb_usb.rs, src/rb_db.rs, other_import.rs; read only) |
| IMP-072 | rekordbox rows: "Phrase analysis" / "Crate analyses again"; "Sampler banks" / "not read"; "Cloud library links" / "not read" | - | BUILT (readers: src/vdj_import.rs, src/rb_usb.rs, src/rb_db.rs, other_import.rs; read only) |
| IMP-073 | Serato rows: "Sample banks" / "not read"; "Flips" / "not read"; "Beat-grid lock flags" / "nearest Crate setting" | - | BUILT (readers: src/vdj_import.rs, src/rb_usb.rs, src/rb_db.rs, other_import.rs; read only) |
| IMP-074 | Traktor rows: "Remix sets" / "not read"; "Stem files made by Traktor" / "listed, not imported"; "Cue types with no Crate match" / "become plain cues" | - | BUILT (readers: src/vdj_import.rs, src/rb_usb.rs, src/rb_db.rs, other_import.rs; read only) |
| IMP-075 | VirtualDJ rows: "Sampler banks" / "not read"; "Video settings" / "not read"; "Automix rules" / "not read" | - | BUILT (readers: src/vdj_import.rs, src/rb_usb.rs, src/rb_db.rs, other_import.rs; read only) |
| IMP-076 | Mixxx rows: "Effect chains" / "not read"; "Controller scripts" / "not read"; "Skin settings" / "not read" | - | BUILT (readers: src/vdj_import.rs, src/rb_usb.rs, src/rb_db.rs, other_import.rs; read only) |
| IMP-077 | Other rows: "Anything the file does not hold" / "nothing to read"; "Unknown fields" / "skipped, listed in the log" | - | BUILT (readers: src/vdj_import.rs, src/rb_usb.rs, src/rb_db.rs, other_import.rs; read only) |
| IMP-078 | Every source ends with the row "Controller mappings" / "saved as a note" | - | BUILT |
| IMP-079 | Primary button "Import" 36 px high at the bottom | - | BUILT |
| IMP-080 | Red button "Cancel" (tooltip "Clears every choice back to the defaults"); clicking it resets all choices to the defaults | User 30 Nov: approved the Import board (source, what, how, conflicts, check panel, red Cancel) | BUILT |
| IMP-081 | Sub text "Cancel clears every choice back to the defaults" | - | BUILT |

### Defaults

| ID | Item | Where decided | Status |
|---|---|---|---|
| IMP-082 | Source USB first; Everything ticked; music files copied; Keep file "better"; Cues "both"; Grids "mine"; Ratings "gaps"; Playlists "merge" | - | BUILT (readers: src/vdj_import.rs, src/rb_usb.rs, src/rb_db.rs, other_import.rs; read only) |
