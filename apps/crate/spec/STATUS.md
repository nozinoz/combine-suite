# Combine Crate v0.5.0 -- Spec Verification Ledger (`apps/crate/spec/STATUS.md`)

Generated against `apps/crate` **0.5.0** (branched from `c92e066`). Per `AGENTS.md` Section 4 and `.agents/skills/crate-verify/SKILL.md`:
- Rows verified directly via captured screenshots or named `cargo test --release --offline` tests in this session carry explicit `PASS` citations.
- Rows carried from prior `HANDOFF.md` / checklist statuses (`BUILT`, `DIMMED`, `HELD`) that were not re-audited on screen in this builder pass are marked `PENDING-AUDIT` / `DIMMED-OK` / `HELD-OK` for independent `verifier-2` audit.

## Test & Screenshot Evidence Summary

- `combine_library`: 46 passed, 0 failed, 2 ignored (`100k` benchmarks)
- `combine_adapters`: 62 passed (25 lib + 3 `rbkill` + 9 `diff` + 15 `merge` + 3 `path_rule` + 7 `service`), 0 failed, 3 ignored (`100k` scale benchmarks)
- `crate` (`apps/crate`): 439 passed, 0 failed, 5 ignored (`100k` & `CRATE_REAL_*` manual runners)
- Observed screenshots (scratch `CRATE_LIBRARY_DIR`): `crate-v05-editor.png`, `crate-v05-mashup-stems.png`, `crate-v05-quality-export.png`, plus 1440x800 / 1080p verification renders covering all 10 `HANDOFF.md` FAILs.

## Per-Screen Row Inventory

| Screen | Total Rows | Verified PASS (this pass) | DIMMED / HELD / Pending Independent Audit |
|---|---:|---:|---:|
| CustomiseRail | 22 | 0 | 22 |
| Editor | 134 | 11 | 123 |
| EditorFloating | 10 | 0 | 10 |
| EditorWriteTags | 15 | 0 | 15 |
| EmptyStates | 25 | 0 | 25 |
| Export | 72 | 7 | 65 |
| GetMusic | 42 | 0 | 42 |
| GigAdd | 31 | 0 | 31 |
| GigCheckFail | 48 | 0 | 48 |
| GigCopy | 11 | 0 | 11 |
| GigMove | 10 | 0 | 10 |
| GigProfile | 31 | 1 | 30 |
| GigRules | 15 | 0 | 15 |
| GigTick | 15 | 0 | 15 |
| GigTimes | 13 | 0 | 13 |
| GigView | 47 | 0 | 47 |
| Gigs | 40 | 0 | 40 |
| Import | 82 | 0 | 82 |
| ImportSetup | 33 | 0 | 33 |
| ImportSetup1 | 27 | 0 | 27 |
| ImportSetup2 | 28 | 0 | 28 |
| ImportSetup3 | 26 | 0 | 26 |
| ImportSetup4 | 25 | 0 | 25 |
| ImportSetup6 | 26 | 0 | 26 |
| ImportSetup7 | 25 | 0 | 25 |
| Library | 86 | 1 | 85 |
| Main | 23 | 0 | 23 |
| Mashup | 59 | 2 | 57 |
| NewGig | 20 | 0 | 20 |
| Organise | 34 | 9 | 25 |
| Preferences | 51 | 2 | 49 |
| Recordings | 24 | 0 | 24 |
| System | 43 | 1 | 42 |
| **TOTAL** | **1193** | **34** | **1159** |

### CustomiseRail (22 rows)

| ID | Status / Evidence | Requirement |
|---|---|---|
| RAIL-001 | PENDING-AUDIT (checklist: BUILT) | Right-clicking the rail opens a menu "Rail menu" 220 px wide at the top left over the rail (no extra button on the rail) |
| RAIL-002 | PENDING-AUDIT (checklist: BUILT) | Menu item 1 "Customise the rail…" (drawn hovered) |
| RAIL-003 | PENDING-AUDIT (checklist: BUILT) | Menu item 2 "Reset the rail" in muted text |
| RAIL-004 | PENDING-AUDIT (checklist: BUILT) | Header "Customise the rail" with right sub "drag ⋮⋮ to reorder · switch off to hide" |
| RAIL-005 | PENDING-AUDIT (checklist: BUILT) | Section label "In the rail" |
| RAIL-006 | PENDING-AUDIT (checklist: BUILT) | Row 1 (40 px): ⌂ "Home" with note "opening page · always first" and "fixed"; no drag handle and no switch |
| RAIL-007 | PENDING-AUDIT (checklist: BUILT) | Row 2: ⋮⋮ ♪ "Library" with a switch, on |
| RAIL-008 | PENDING-AUDIT (checklist: BUILT) | Row 3: ⋮⋮ ⇩ "Import" with a switch, on |
| RAIL-009 | PENDING-AUDIT (checklist: BUILT) | Row 4: ⋮⋮ ⌕ "Get music" with a switch, on |
| RAIL-010 | PENDING-AUDIT (checklist: BUILT) | Row 5: ⋮⋮ ⚡ "Organise" with a switch, on |
| RAIL-011 | PENDING-AUDIT (checklist: BUILT) | Row 6: ⋮⋮ ▶ "Gigs" with a switch, on |
| RAIL-012 | PENDING-AUDIT (checklist: BUILT) | Row 7: ⋮⋮ ⇪ "Export" with a switch, on |
| RAIL-013 | PENDING-AUDIT (checklist: BUILT) | Row 8: ⚙ "Preferences" with note "always last" and "fixed"; no drag handle and no switch |
| RAIL-014 | PENDING-AUDIT (checklist: BUILT) | Section label "Not in the rail (switch on to add)" above a line |
| RAIL-015 | PENDING-AUDIT (checklist: BUILT) | Muted row ◉ "Recordings" with note "shelf" and a switch, off |
| RAIL-016 | PENDING-AUDIT (checklist: BUILT) | Muted row ♫ "Sounds" with note "shelf" and a switch, off |
| RAIL-017 | HELD-OK (pending independent audit; checklist: HELD) | Muted row ☆ "Want list" with note "from Get music" and a switch, off |
| RAIL-018 | HELD-OK (pending independent audit; checklist: HELD) | Muted row ▣ "Devices" with note "other libraries" and a switch, off |
| RAIL-019 | PENDING-AUDIT (checklist: BUILT) | Footer: blue text "Reset to default" and a primary button "Done" on the right |
| RAIL-020 | PENDING-AUDIT (checklist: BUILT) | Dragging ⋮⋮ reorders the six movable items; Home stays first and Preferences stays last |
| RAIL-021 | PENDING-AUDIT (checklist: BUILT) | Switching an item off moves it to "Not in the rail"; switching it on adds it back to the rail |
| RAIL-022 | PENDING-AUDIT (checklist: BUILT) | The dialog opens over the Home page (the page behind is the Home board) |

### Editor (134 rows)

| ID | Status / Evidence | Requirement |
|---|---|---|
| EDT-001 | PENDING-AUDIT (checklist: BUILT) | Editor is 1440 px wide; it floats over the Library (see EDF-*). Start state: zoom 16 beats, cue pad 2 selected, grid unlocked, metronome on, jump step "4", loop size "4", tab "Track info", no stems, look-up off, preset Club / CDJ |
| EDT-002 | PENDING-AUDIT (checklist: BUILT) | Title bar 38 px high, background #15171B, with a drag handle bar 32x4 #3A3F48 (aria-hidden) |
| EDT-003 | PENDING-AUDIT (checklist: BUILT) | Title bar shows "Sample track 03" (medium weight), "Artist 03" (text2) and "124.00 BPM Â· 8A Â· 6:05" (muted 12 px) |
| EDT-004 | PENDING-AUDIT (checklist: BUILT) | An amber dot with "edited in Crate only" shows; tooltip "Changes stay in Crate. The music file is not touched." |
| EDT-005 | PENDING-AUDIT (checklist: BUILT) | Normal mode right group, in order: "Edit audio" (waveform icon, blue-line border), "Open in Audacity â–¾", "Revert all", "Done" (primary) |
| EDT-006 | PASS (observed in scratch/check-edt-tip.png @ 1440x800: Order::Tooltip above waveform, unclipped) | "Open in Audacity â–¾" tooltip reads "Your chosen external editor, set in Preferences" |
| EDT-007 | PENDING-AUDIT (checklist: BUILT (audio edit built 3 Dec; edits go to a new file, never the source)) | "Edit audio" enters audio mode |
| EDT-008 | PENDING-AUDIT (checklist: BUILT (audio edit built 3 Dec; edits go to a new file, never the source)) | Audio mode right group: blue chip "Editing audio Â· 3 changes not saved", "Discard", "Back to grid and cues", "Save as new file â–¾" (primary) |
| EDT-009 | PENDING-AUDIT (checklist: BUILT (audio edit built 3 Dec; edits go to a new file, never the source)) | In audio mode "Discard", "Back to grid and cues" and "Save as new file â–¾" each leave audio mode |
| EDT-010 | PENDING-AUDIT (checklist: BUILT (audio edit built 3 Dec; edits go to a new file, never the source)) | In audio mode "Edit audio", "Revert all" and "Done" are hidden |
| EDT-011 | PENDING-AUDIT (checklist: BUILT (audio edit built 3 Dec; edits go to a new file, never the source)) | Audio tools toolbar shows only in audio mode (role toolbar, aria "Audio tools"); icon buttons 32x30 in groups with 1 px separators, none after the last; tooltip format "Name (key)" |
| EDT-012 | PENDING-AUDIT (checklist: BUILT (audio edit built 3 Dec; edits go to a new file, never the source)) | Toolbar Play group: Play selection (Space), Loop selection (L), To start (Home) |
| EDT-013 | PENDING-AUDIT (checklist: BUILT (audio edit built 3 Dec; edits go to a new file, never the source)) | Toolbar Select group: Select range (S) shown active (#24303F, blue border), Select whole bars (B), Zoom to selection (Ctrl+E) |
| EDT-014 | PENDING-AUDIT (checklist: BUILT (audio edit built 3 Dec; edits go to a new file, never the source)) | Toolbar Edit group: Cut (Ctrl+X), Copy (Ctrl+C), Paste (Ctrl+V), Delete (Del), Trim to selection (Ctrl+T), Silence (Ctrl+L) |
| EDT-015 | PENDING-AUDIT (checklist: BUILT (audio edit built 3 Dec; edits go to a new file, never the source)) | Toolbar History group: Undo (Ctrl+Z), Redo (Ctrl+Y) |
| EDT-016 | PENDING-AUDIT (checklist: BUILT (audio edit built 3 Dec; edits go to a new file, never the source)) | Toolbar right hint reads "Hover a tool for its name and key Â· Space plays Â· Ctrl+Z undoes" |
| EDT-017 | PASS (observed in crate-v05-editor.png @ 1920x1080) | Waveform block frame: background #0B0C0F, 1 px #262930 border, 8 px radius |
| EDT-018 | PASS (observed in crate-v05-editor.png @ 1920x1080) | Overview strip 39 px high with 240 bars, blue #3B82F6, grey #5B6B86 between 50 % and 62 % |
| EDT-019 | PASS (observed in crate-v05-editor.png @ 1920x1080) | Overview: start trim shade at left 0.6 % with red right edge and label "start 0:02"; end trim shade at right 2 % with red left edge and label "end 5:58" |
| EDT-020 | PASS (observed in crate-v05-editor.png @ 1920x1080) | Overview: four cue lines (blue, green, amber, purple at beats 0, 128, 192, 136 of 752) |
| EDT-021 | PASS (observed in crate-v05-editor.png @ 1920x1080) | Overview: white-outline window rectangle showing the zoomed section (left 128/752, width N/752, min 0.8 %) |
| EDT-022 | PASS (observed in crate-v05-editor.png @ 1920x1080) | Bar ruler 16 px high: "bar 33" first, then a label every 4 beats at zoom 4, 8, 16 or every 16 beats at zoom 32, 64, written "bar 33 + b/4" |
| EDT-023 | PASS (observed in crate-v05-editor.png @ 1920x1080) | Zoom area is 104 px high (230 px in audio mode); default view Waveform: 320 bars, kick blue #3B82F6, hat light #9CC1F5, rest #5B6B86 |
| EDT-024 | PASS (observed in crate-v05-editor.png @ 1920x1080) | Beat grid lines over every view: one per beat; bar lines every 4th (2 px, 50 % white), beat lines 1 px 16 % white; at 64 beats only bar lines |
| EDT-025 | PENDING-AUDIT (checklist: BUILT) | Playhead is a 2 px red #FF5A4E line at 40 % of the zoomed section; readout "1:06.4" and "bar 34.2" |
| EDT-026 | PENDING-AUDIT (checklist: BUILT) | Loop region: purple tint with purple edges from beat 136, length 8, cropped to the window; hidden in audio mode |
| EDT-027 | PENDING-AUDIT (checklist: BUILT) | Cue flags for cues 1â€“3 inside the window: vertical line and tag at the bottom "n Label" (for example "2 First drop"); cue 4 is the loop and has no flag; hidden in audio mode |
| EDT-028 | DIMMED-OK (pending independent audit; checklist: DIMMED (no spectral engine: drawn dimmed)) | Spectral view (button "Spectral"): 96 x 16 colour cells, dashed white box (58 %, 20 %, 9 x 22 %), labels "20 kHz" top-left and "100 Hz" bottom-left |
| EDT-029 | DIMMED-OK (pending independent audit; checklist: DIMMED (no stem engine in the Editor: drawn dimmed, no action)) | Stem view (stems present and "Stems: on"): four lanes Drums red #F28B82, Bass amber #E3A24A, Vocals green #5CC98A, Other purple #B98CF5 with the label top-left in the lane colour; muted or non-soloed lanes grey #3A3F48 |
| EDT-030 | PENDING-AUDIT (checklist: BUILT (audio edit built 3 Dec; edits go to a new file, never the source)) | Audio mode only: blue selection overlay from 30 % width 25 % with tag "Selection Â· drag the edges" |
| EDT-031 | PENDING-AUDIT (checklist: BUILT) | Transport row 36 px high, #15171B: "â®" (Back to start), "â—€â—€" (Beat jump back), "â–¶" (Play, wider), "â–¶â–¶" (Beat jump forward), "Cue" |
| EDT-032 | PENDING-AUDIT (checklist: BUILT) | "Jump" label and five buttons "1", "2", "4", "16", "32"; the selected one #24303F, default "4"; clicking selects |
| EDT-033 | PENDING-AUDIT (checklist: BUILT) | Transport shows "1:06.4" and "bar 34.2" |
| EDT-034 | DIMMED-OK (pending independent audit; checklist: DIMMED (no stem engine in the Editor: drawn dimmed, no action)) | Stems button, no stems: "Stems" with blue-line border; tooltip "No stems yet: press to make high-quality stems" |
| EDT-035 | DIMMED-OK (pending independent audit; checklist: DIMMED (no stem engine in the Editor: drawn dimmed, no action)) | Stems button, after click (working): "Making high-quality stemsâ€¦ 62%" with a 62 % bar and a "skip ahead (mock)" button; skip ahead finishes and turns stem view on |
| EDT-036 | DIMMED-OK (pending independent audit; checklist: DIMMED (no stem engine in the Editor: drawn dimmed, no action)) | Stems button, done: toggle "Stems: on" / "Stems: off" (aria-pressed) |
| EDT-037 | PENDING-AUDIT (checklist: BUILT (audio edit built 3 Dec; edits go to a new file, never the source)) | Stems control is hidden in audio mode |
| EDT-038 | DIMMED-OK (pending independent audit; checklist: DIMMED (no spectral engine: drawn dimmed)) | "Spectral" toggle with tooltip "Spectral view: frequency over time"; selected #24303F |
| EDT-039 | PENDING-AUDIT (checklist: BUILT) | Zoom controls after a separator: "âˆ’" (Zoom out), label "N beats" (4, 8, 16, 32 or 64; min 64 px wide), "+" (Zoom in); steps 4, 8, 16, 32, 64 |
| EDT-040 | DIMMED-OK (pending independent audit; checklist: DIMMED (no stem engine in the Editor: drawn dimmed, no action)) | Stem strips show only with stem view on and not in audio mode: four 44 px cards Drums, Bass, Vocals, Other with a left border in the stem colour |
| EDT-041 | DIMMED-OK (pending independent audit; checklist: DIMMED (no stem engine in the Editor: drawn dimmed, no action)) | Each stem card has a label and a "bleed" mini-bar (tooltip "Bleed from the other stems"): Drums 18 % green, Bass 30 % green, Vocals 64 % amber, Other 22 % green |
| EDT-042 | DIMMED-OK (pending independent audit; checklist: DIMMED (no stem engine in the Editor: drawn dimmed, no action)) | Each stem card has "M" mute (muted fill #5A2A2A; aria "Mute <name>") and "S" solo (solo fill #24303F; aria "Solo <name>"); one solo at a time, click again clears |
| EDT-043 | DIMMED-OK (pending independent audit; checklist: DIMMED (no stem engine in the Editor: drawn dimmed, no action)) | Each stem card has four arc dials "HP", "LP", "Gate", "Level" (aria "<Stem> <label> <n> percent"): Drums 20/90/10/70, Bass 10/50/0/80, Vocals 45/85/35/60, Other 15/80/0/65 |
| EDT-044 | PENDING-AUDIT (checklist: BUILT) | Tab strip (role tablist "Tools") without stems: "Track info", "Beat grid", "Cue points", "Loops, trim and gain", "Format" |
| EDT-045 | DIMMED-OK (pending independent audit; checklist: DIMMED (no stem engine in the Editor: drawn dimmed, no action)) | Tab strip with stems: "Track info", "Beat grid", "Cue points", "Loops, trim and gain", "Stems", "Format" |
| EDT-046 | PENDING-AUDIT (checklist: BUILT) | Selected tab #15171B with a border; the others transparent; removing stems returns to "Track info" |
| EDT-047 | PENDING-AUDIT (checklist: BUILT) | Track info: image drop box 112x112, dashed, camera icon, text "Song image" / "drop an image here" (aria "Song image, drop a new image here") |
| EDT-048 | DIMMED-OK (pending independent audit; checklist: DIMMED (no cover store or online look-up)) | Track info: buttons "Add imageâ€¦" and "Ã—" (aria "Remove image", red); note "Kept in Crate. Can be written to the file with the tags." |
| EDT-049 | DIMMED-OK (pending independent audit; checklist: DIMMED (no cover store or online look-up)) | Track info: "Look up online" toggle, default off |
| EDT-050 | DIMMED-OK (pending independent audit; checklist: DIMMED (no cover store or online look-up)) | Look up on: source buttons "Discogs 96%" (green), "Beatport 88%" (green), "MusicBrainz 41% other version" (amber); selected source has a blue border; button "Accept all empty fields"; hint "Suggestions show beside each field; âœ“ to take one" |
| EDT-051 | PASS (observed in scratch/check-edt-info.png @ 1440x800: Sample album + Sample album (Deluxe) full fit) | Look up suggestions show as a green button "âœ“ <value>" (tooltip "Suggested from <source>") only when different from the current value; Discogs: Mix "Original Mix", Album "Sample album", Catalog no. "SMP-003", Producer "Artist 03", Composer "Artist 03", Release "2024-05-10", Track no. "3 / 8"; Beatport: Mix "Original Mix", Label "Sample label", Release "2024-05-10"; MusicBrainz: Mix "Original", Album "Sample album (Deluxe)" |
| EDT-052 | PENDING-AUDIT (checklist: BUILT) | Fields grid, 4 columns, label 66 px and input 24 px high, in order: Title, Artist, Remixer, Mix, Album, Label, Catalog no., Producer, Genre, Release, Track no., Composer, Key, BPM, Rating, Colour, Comment, Comment 2, Grouping, Tags |
| EDT-053 | PASS (observed in scratch/check-edt-fields-1080.png @ 1920x1080: Tags vocal, groovy, sunset unclipped) | Field values: Title "Sample track 03"; Artist "Artist 03"; Remixer empty; Mix "Original mix"; Album "Sample album"; Label "Sample label"; Catalog no. "SMP-003"; Producer empty; Genre "Deep house"; Release "2024-05-10"; Track no. "3 / 8"; Composer empty; Key "8A Â· A minor"; BPM "124.00"; Rating "â˜…â˜…â˜…â˜†â˜†"; Colour "Amber"; Comment "vocal at 2:10"; Comment 2 empty; Grouping "Warm-up"; Tags "vocal, groovy, sunset" |
| EDT-054 | PENDING-AUDIT (checklist: BUILT) | Edited fields (Genre, Tags) have an amber border and amber dot; dot tooltip "edited in Crate only" |
| EDT-055 | PENDING-AUDIT (checklist: BUILT) | File column 250 px with left border, heading "File" |
| EDT-056 | PENDING-AUDIT (checklist: BUILT) | File rows: Format "FLAC (lossless)"; Sample rate "44.1 kHz"; Bit depth "16-bit"; Bitrate "912 kbps (average)"; Channels "Stereo"; Length "6:05"; File size "41.6 MB"; Location "D:\Music\Sample label\Sample track 03.flac"; Added "10 Nov 2026 Â· from Traktor"; Played "2 times Â· last 22 Nov" |
| EDT-057 | PENDING-AUDIT (checklist: BUILT) | File column buttons "Show in folder" and "Write tags to fileâ€¦" (amber border; tooltip "A separate choice: Crate keeps edits in its own library unless you write them") |
| EDT-058 | PENDING-AUDIT (checklist: BUILT) | "Write tags to fileâ€¦" opens the EditorWriteTags dialog (see EWT-*) |
| EDT-059 | PENDING-AUDIT (checklist: BUILT) | Beat grid row 1: "BPM", "âˆ’" (aria "BPM down 0.01"), input "124.00" (66 px), "+" (aria "BPM up 0.01"), "Tap", "Ã·2", "Ã—2", "Ã—â…”" |
| EDT-060 | PENDING-AUDIT (checklist: BUILT) | Beat grid row 2: "Move grid", "â—€â—€" (left a lot), "â—€" (left a little), "â–¶" (right a little), "â–¶â–¶" (right a lot), "Downbeat here" |
| EDT-061 | PENDING-AUDIT (checklist: BUILT) | Beat grid row 3: "Set marker", "Delete marker", "Re-analyse", toggle "Lock grid" / "Grid locked" (selected #24303F), toggle "Metronome on" / "Metronome off" (default on, selected) |
| EDT-062 | PENDING-AUDIT (checklist: BUILT) | A grid edit is saved in Crate's library with 'grid:before' kept |
| EDT-063 | PENDING-AUDIT (checklist: BUILT) | Cue points note row (role note, aria "Cue limits in other apps"): "Fits in:" then green chips "Traktor 8 hot cues âœ“", "Serato 8 âœ“", "Engine DJ 8 âœ“", amber chip "Traktor: loop 4 uses a hot cue slot" (tooltip "Loop 4 sits in a hot cue slot; Traktor counts it as a hot cue"), then "Â· a cue past a limit shows amber here and in exports" |
| EDT-064 | PENDING-AUDIT (checklist: BUILT) | Eight pad buttons 40x34: pads 1â€“4 filled with the cue colour (1 blue Intro, 2 green First drop, 3 amber Breakdown, 4 purple Loop 8) with a dark number; pads 5â€“8 empty dashed (aria "Empty hot cue n"); aria "Hot cue n, <label>" |
| EDT-065 | PENDING-AUDIT (checklist: BUILT) | Selected pad has a white 2 px border; default pad 2; clicking a pad selects it and fills Name, Type and position |
| EDT-066 | PENDING-AUDIT (checklist: BUILT) | "Name" input (130 px) shows the selected cue's label; "Type" select options in order: current type, Cue, Fade in, Fade out, Load, Grid, Loop; text "<at> Â· bar <bar>" |
| EDT-067 | PENDING-AUDIT (checklist: BUILT) | Cue data: 1 Intro, Cue, 0:02.0, bar 1.1; 2 First drop, Cue, 1:04.0, bar 33.1; 3 Breakdown, Fade out, 3:12.0, bar 49.1; 4 Loop 8, Loop, 1:08.0, bar 35.1; empty pad shows empty name, type "Cue", "â€“" and bar "â€“" |
| EDT-068 | PENDING-AUDIT (checklist: BUILT) | Six colour swatches 18 px: #4C9AFF, #5CC98A, #E3A24A, #B98CF5, #F28B82, #E8E9EB; the cue's own colour has a white ring |
| EDT-069 | PENDING-AUDIT (checklist: BUILT) | Cue buttons: "Add at playhead", "Snap to grid", "Delete" (red text) |
| EDT-070 | PENDING-AUDIT (checklist: BUILT) | Loops tab: label "Loop", seven size buttons "1/2", "1", "2", "4", "8", "16", "32" (selected #3A2A55, default "4"), then "In", "Out", "Save as cue" |
| EDT-071 | PENDING-AUDIT (checklist: BUILT) | Loops tab: "Trim" with "Set start here", "Set end here", "Clear trim" |
| EDT-072 | PENDING-AUDIT (checklist: BUILT (Auto gain measures the file when no gain is stored; the box stays empty for a song with no gain set)) | Loops tab: "Gain" input "+1.5 dB" (70 px) and button "Auto gain" |
| EDT-073 | DIMMED-OK (pending independent audit; checklist: DIMMED (no stem engine in the Editor: drawn dimmed, no action)) | Stems tab shows only with stems: five cards in a row (icon, title, description, items) |
| EDT-074 | DIMMED-OK (pending independent audit; checklist: DIMMED (no stem engine in the Editor: drawn dimmed, no action)) | Stems card "Clean up" (green) "Pick a stem, then remove what leaked into it": target buttons "Drums", "Bass", "Vocals", "Other" (default Vocals, one selected, border in stem colour); items "De-bleed", "De-reverb", "De-noise" |
| EDT-075 | DIMMED-OK (pending independent audit; checklist: DIMMED (no stem engine in the Editor: drawn dimmed, no action)) | Stems card "Rebuild" (blue) "Separate again, or split finer": "Re-separate selection", "Finer splitâ€¦", "Move sound to stemâ€¦" |
| EDT-076 | DIMMED-OK (pending independent audit; checklist: DIMMED (no stem engine in the Editor: drawn dimmed, no action)) | Stems card "Vocal" (amber) "Works on the vocals stem": "Pitch / key Â±", "Tune to 8A", "Cut phrase" |
| EDT-077 | DIMMED-OK (pending independent audit; checklist: DIMMED (no stem engine in the Editor: drawn dimmed, no action)) | Stems card "Check" (purple) "See and hear the result": "Spectral view", "A/B with original", "Sum check" |
| EDT-078 | DIMMED-OK (pending independent audit; checklist: DIMMED (no stem engine in the Editor: drawn dimmed, no action)) | Stems card "Versions" (grey) "Version 2 Â· cleaned (1 earlier)": "Earlier versionsâ€¦", "Export stems", "Remove stems" (red) |
| EDT-079 | DIMMED-OK (pending independent audit; checklist: DIMMED (no stem engine in the Editor: drawn dimmed, no action)) | "Remove stems" removes the stems, turns stem view off and returns to "Track info" |
| EDT-080 | DIMMED-OK (pending independent audit; checklist: DIMMED (no stem engine in the Editor: drawn dimmed, no action)) | With stems and not in audio mode, a line under the editor reads "Stems separated 27 Nov Â· HT-Demucs Â· 16-bit FLAC" (right-aligned, muted 10 px) |
| EDT-081 | PENDING-AUDIT (checklist: BUILT) | Format tab: three columns (1.6fr / 1fr / 210 px); left heading "Choose a target"; radio group "Format preset" of five cards (icon, name, sub, badge); selected card #1D2A3D with border in its colour; default Club / CDJ |
| EDT-082 | PENDING-AUDIT (checklist: BUILT (sizes worked out from the real length; no sample numbers)) | Preset "Club / CDJ" "Plays everywhere", AIFF 16-bit Â· 44.1 kHz, badge "AIFF Â· lossless", 64.4 MB, cut 22 kHz |
| EDT-083 | PENDING-AUDIT (checklist: BUILT (sizes worked out from the real length; no sample numbers)) | Preset "Compact" "Small, high quality", MP3 320 kbps CBR, badge "MP3 Â· lossy" (amber), 14.6 MB, cut 20 kHz |
| EDT-084 | PENDING-AUDIT (checklist: BUILT (sizes worked out from the real length; no sample numbers)) | Preset "Archive" "Lossless, smallest", FLAC Level 8, badge "FLAC Â· lossless", 40.2 MB, cut 22 kHz |
| EDT-085 | PENDING-AUDIT (checklist: BUILT (sizes worked out from the real length; no sample numbers)) | Preset "Apple" "For Apple devices", ALAC 16-bit Â· 44.1 kHz, badge "ALAC Â· lossless", 40.9 MB, cut 22 kHz |
| EDT-086 | PENDING-AUDIT (checklist: BUILT (Custom shows Format, Quality, Rate)) | Preset "Custom" "Pick it yourself", MP3 320 kbps, badge "MP3 Â· lossy", 14.6 MB, cut 20 kHz; only Custom shows "Format" select (MP3, AAC, AIFF, WAV, FLAC, ALAC), "Quality" slider 128â€“320 step 32 (value 320) with "320 kbps", and "Rate" select (44.1 kHz, 48 kHz) |
| EDT-087 | PENDING-AUDIT (checklist: BUILT) | Middle card "Before and after": verdict "Nothing lost" (green) for lossless or "Some detail above <cut> kHz is lost" (amber) for lossy |
| EDT-088 | PENDING-AUDIT (checklist: BUILT (3 Dec: the 44 bars are the song's own spectrum, read from the file on a thread)) | Before/after: 44-bar spectrum, blue up to the cut and grey above, dashed amber line at the cut; axis "0 Hz", "kept up to <cut> kHz", "22 kHz"; aria "Lossy: frequencies above <cut> kHz are cut" or "Lossless: the full range is kept" |
| EDT-089 | PENDING-AUDIT (checklist: BUILT) | Before/after size bars: "Now" (blue, full) "41.6 MB" and "After" (green lossless / amber lossy; width = size/41.6 capped 100 %) with the preset size |
| EDT-090 | PENDING-AUDIT (checklist: BUILT (Save as and Apply to as far as built; Replace original left out (music files are never replaced); Convert dimmed)) | Right column: text "<format> Â· <quality>"; "Save as" select ("New file, linked "converted from"", "Ask each time", "Replace original (backup kept)"); "Apply to" select ("This track", "Selected tracks (12)", "Playlist: 6 Dec warm-up"); note "Tags, image, cues, loops and grid carried over"; primary "Convert in background" |
| EDT-091 | PENDING-AUDIT (checklist: BUILT (audio edit built 3 Dec; edits go to a new file, never the source)) | Audio mode body replaces the tab strip; selection row: "Selection", inputs Start "1:30.000", End "1:40.840", Length "10.840 s", "= 21.5 beats", checked boxes "Snap to beats" and "Cues and grid follow edits" |
| EDT-092 | PENDING-AUDIT (checklist: BUILT (audio edit built 3 Dec; edits go to a new file, never the source)) | Audio mode three columns (230 px / flex / 240 px, min height 150): effects list (nav "Effects"), effect settings, history |
| EDT-093 | PENDING-AUDIT (checklist: BUILT (audio edit built 3 Dec; edits go to a new file, never the source)) | Effects list groups: LEVEL (Fade in, Fade out, Normalise, Gain); TIME AND PITCH (Tempo, Pitch, Reverse); REPAIR (Noise reduction, De-click, Spectral repair); each with a dot, blue when selected, default "Fade out" |
| EDT-094 | PENDING-AUDIT (checklist: BUILT (audio edit built 3 Dec; edits go to a new file, never the source)) | Effect settings for "Fade in": description "Gradually raise the start of the selection"; sliders Length 2.0 s, Curve smooth; 160x60 shape preview |
| EDT-095 | PENDING-AUDIT (checklist: BUILT (audio edit built 3 Dec; edits go to a new file, never the source)) | Effect settings for "Fade out": description "Gradually lower the end of the selection"; sliders Length 4.0 s, Curve smooth; 160x60 shape preview |
| EDT-096 | PENDING-AUDIT (checklist: BUILT (audio edit built 3 Dec; edits go to a new file, never the source)) | Effect settings for "Normalise": description "Raise the level so the loudest peak hits a target"; sliders Target -1.0 dB, Loudness -14 LUFS; 160x60 shape preview |
| EDT-097 | PENDING-AUDIT (checklist: BUILT (audio edit built 3 Dec; edits go to a new file, never the source)) | Effect settings for "Gain": description "Make the selection louder or quieter"; sliders Change +1.5 dB; 160x60 shape preview |
| EDT-098 | PENDING-AUDIT (checklist: BUILT (audio edit built 3 Dec; edits go to a new file, never the source; Tempo "Quality" and Pitch "Keep formants" use the one engine whatever they are set to)) | Effect settings for "Tempo": description "Change speed, keep the pitch"; sliders Change 0 %, Quality high; 160x60 shape preview |
| EDT-099 | PENDING-AUDIT (checklist: BUILT (audio edit built 3 Dec; edits go to a new file, never the source; Tempo "Quality" and Pitch "Keep formants" use the one engine whatever they are set to)) | Effect settings for "Pitch": description "Change pitch, keep the speed"; sliders Semitones 0, Keep formants on; 160x60 shape preview |
| EDT-100 | PENDING-AUDIT (checklist: BUILT (audio edit built 3 Dec; edits go to a new file, never the source)) | Effect settings for "Reverse": description "Play the selection backwards"; sliders no parameters; 160x60 shape preview |
| EDT-101 | PENDING-AUDIT (checklist: BUILT (audio edit built 3 Dec; edits go to a new file, never the source)) | Effect settings for "Noise reduction": description "Learn a noise, then remove it"; sliders Reduce by -12 dB, Sensitivity medium; 160x60 shape preview |
| EDT-102 | PENDING-AUDIT (checklist: BUILT (audio edit built 3 Dec; edits go to a new file, never the source)) | Effect settings for "De-click": description "Remove clicks and pops"; sliders Strength medium; 160x60 shape preview |
| EDT-103 | PENDING-AUDIT (checklist: BUILT (audio edit built 3 Dec; edits go to a new file, never the source)) | Effect settings for "Spectral repair": description "Box a sound in the spectral view and lower it"; sliders Reduce by -18 dB; 160x60 shape preview |
| EDT-104 | PENDING-AUDIT (checklist: BUILT (audio edit built 3 Dec; edits go to a new file, never the source)) | Effect settings buttons "â–¶ Preview" and primary "Apply to selection"; note "Applies to the selection, or the whole track if nothing is selected" |
| EDT-105 | PENDING-AUDIT (checklist: BUILT (audio edit built 3 Dec; edits go to a new file, never the source)) | History section "History" rows with dots: "Opened Sample track 03" (grey), "Fade in 0:00-0:02", "Cut 1:30-1:40 (repeated bar)", "Normalise to -1.0 dB" (blue), "Not saved yet" (amber); footer "Click a step to go back to it" |
| EDT-OP-001 | PENDING-AUDIT (checklist: BUILT) | Every grid edit below keeps the grid as it was in 'grid:before' the first time it is changed, then saves the new grid to the Crate library copy (not the music file) |
| EDT-OP-002 | PENDING-AUDIT (checklist: BUILT) | "âˆ’" (BPM down 0.01) lowers the BPM by 0.01; the BPM input and the beat lines at the right of the anchor update at once |
| EDT-OP-003 | PENDING-AUDIT (checklist: BUILT) | "+" (BPM up 0.01) raises the BPM by 0.01; same update |
| EDT-OP-004 | PENDING-AUDIT (checklist: BUILT) | Typing a value in the BPM input and confirming sets that BPM; the grid is re-spaced from the anchor |
| EDT-OP-005 | PENDING-AUDIT (checklist: BUILT) | "Tap" sets the BPM from the tempo of successive clicks; the BPM input and grid update after each tap; amount of taps used: not on the board |
| EDT-OP-006 | PENDING-AUDIT (checklist: BUILT) | "Ã·2" halves the BPM, "Ã—2" doubles it, "Ã—â…”" multiplies it by two thirds; the grid lines get wider, closer or 3:2 spaced to match |
| EDT-OP-007 | PENDING-AUDIT (checklist: BUILT) | "Move grid" arms grid moving; "â—€â—€" and "â–¶â–¶" shift every beat left or right by a large step, "â—€" and "â–¶" by a small step; step sizes: not on the board; bar and beat lines move together, cues do not move unless "Cues and grid follow edits" applies |
| EDT-OP-008 | PENDING-AUDIT (checklist: BUILT) | Dragging the grid sideways in a waveform view moves all beats together; the grid is saved to the library on release |
| EDT-OP-009 | PENDING-AUDIT (checklist: BUILT) | "Downbeat here" makes the beat at the playhead beat 1 of a bar; the bar lines and the ruler's "bar N" labels renumber from there |
| EDT-OP-010 | DIMMED-OK (pending independent audit; checklist: DIMMED (constant grids only: markers need variable-tempo grids, not built)) | "Set marker" adds a grid marker at the playhead; the grid before it and after it can then have different tempos; "Delete marker" removes the marker at the playhead and the grid closes up |
| EDT-OP-011 | PENDING-AUDIT (checklist: BUILT) | "Re-analyse" runs the analysis again on this track and replaces the grid with the result; it is a grid edit (grid:before kept) |
| EDT-OP-012 | PENDING-AUDIT (checklist: BUILT) | "Lock grid" toggles to "Grid locked" (selected): while locked, BPM, Ã·2/Ã—2/Ã—â…”, Tap, Move grid, dragging, Downbeat here, Set marker, Delete marker and Re-analyse change nothing; clicking again unlocks |
| EDT-OP-013 | PENDING-AUDIT (checklist: BUILT) | "Metronome on"/"Metronome off" toggles the click on each beat during playback and pre-listen; default on |
| EDT-OP-014 | PENDING-AUDIT (checklist: BUILT) | Clicking a hot cue pad 1 to 8 selects it (white border), shows its name, type, time and bar in the cue row, and moves the playhead to it; an empty pad selects the empty slot |
| EDT-OP-015 | PENDING-AUDIT (checklist: BUILT) | "Add at playhead" puts a cue at the playhead in the selected slot (or the first empty slot); the pad fills with the next colour, a flag appears on the waveform and the overview; saved to the library |
| EDT-OP-016 | PENDING-AUDIT (checklist: BUILT) | "Snap to grid" moves the selected cue to the nearest beat; saved to the library |
| EDT-OP-017 | PENDING-AUDIT (checklist: BUILT) | "Delete" removes the selected cue; the pad goes back to empty dashed; the flag disappears; saved to the library |
| EDT-OP-018 | PENDING-AUDIT (checklist: BUILT) | Editing the "Name" input renames the selected cue; the pad's tooltip and the flag tag show the new name; saved on leaving the field |
| EDT-OP-019 | PENDING-AUDIT (checklist: BUILT) | The "Type" select changes the selected cue's type (Cue, Fade in, Fade out, Load, Grid, Loop); saved to the library |
| EDT-OP-020 | PENDING-AUDIT (checklist: BUILT) | Clicking a colour swatch sets the selected cue's colour; the pad, flag and overview line change; the swatch gets the white ring |
| EDT-OP-021 | PENDING-AUDIT (checklist: BUILT) | Dragging a cue flag sideways moves that cue; its time and bar update; saved on release; whether it snaps to the grid: not on the board |
| EDT-OP-022 | PENDING-AUDIT (checklist: BUILT) | A cue past another app's limit shows the amber chip in the "Fits in:" row and in the exports |
| EDT-OP-023 | PENDING-AUDIT (checklist: BUILT) | Loop size buttons "1/2" to "32" select the loop length in beats; the selected button is highlighted (#3A2A55); the loop region in the waveform changes to that length |
| EDT-OP-024 | PENDING-AUDIT (checklist: BUILT) | "In" sets the loop start at the playhead, "Out" sets the loop end at the playhead; the purple region redraws |
| EDT-OP-025 | PENDING-AUDIT (checklist: BUILT) | "Save as cue" stores the loop as a Loop cue in the selected slot (the board's cue 4 "Loop 8" is the example) |
| EDT-OP-026 | PENDING-AUDIT (checklist: BUILT) | "Set start here" and "Set end here" set the trim start and end at the playhead; "Clear trim" removes both; trim is saved in the library, the file is not cut |
| EDT-OP-027 | PENDING-AUDIT (checklist: BUILT) | The Gain input sets the gain in dB (shown "+1.5 dB"); "Auto gain" fills it with the value measured from the track; saved in the library |
| EDT-OP-028 | PENDING-AUDIT (checklist: BUILT) | Transport "Cue" sets or jumps to the cue point at the playhead as in a player; "â®" goes to the start; "â—€â—€" and "â–¶â–¶" jump back and forward by the jump step; the jump step control shows "4" at start |
| EDT-OP-029 | PENDING-AUDIT (checklist: BUILT) | Zoom "âˆ’" and "+" step through 4, 8, 16, 32, 64 beats and redraw the waveform, ruler and grid lines; at 64 only bar lines show (EDT-024) |

### EditorFloating (10 rows)

| ID | Status / Evidence | Requirement |
|---|---|---|
| EDF-001 | PENDING-AUDIT (checklist: BUILT) | Full-size Library page sits underneath the window |
| EDF-002 | PENDING-AUDIT (checklist: BUILT) | A 62 % near-black scrim covers the whole page |
| EDF-003 | PENDING-AUDIT (checklist: BUILT (left 240, top 150, 12 px radius; width shrinks to fit a narrower window)) | The Editor floats as a window: left 240, top 150, 1440 px wide, max height 880, 1 px #3A3F48 border, 12 px radius, background #111317, content clipped |
| EDF-004 | PENDING-AUDIT (checklist: BUILT (left 240, top 150, 12 px radius; width shrinks to fit a narrower window)) | The window contains the Editor exactly as on the Editor board (see EDT-*) |
| EDF-005 | PENDING-AUDIT (checklist: BUILT (left 240, top 150, 12 px radius; width shrinks to fit a narrower window)) | A caption chip above the window (left 240, top 112) reads "Opened from Edit grid and cues Â· floats over the library Â· Esc or Done closes it" (12 px, text2, 92 % bar colour, line2 border, 6 px radius). The chip is a board note, not an app element unless wording is later curated |
| EDF-006 | PENDING-AUDIT (checklist: BUILT) | The window opens from the Library action "Edit grid and cues" |
| EDF-007 | PENDING-AUDIT (checklist: BUILT) | The Library stays visible but dimmed behind the window |
| EDF-008 | PENDING-AUDIT (checklist: BUILT) | Esc closes the window |
| EDF-009 | PENDING-AUDIT (checklist: BUILT) | The Editor's "Done" button closes the window |
| EDF-010 | PENDING-AUDIT (checklist: BUILT) | The window keeps its position when reopened |

### EditorWriteTags (15 rows)

| ID | Status / Evidence | Requirement |
|---|---|---|
| EWT-001 | PENDING-AUDIT (checklist: BUILT) | Behind the dialog the floating Editor over the Library (EditorFloating) is shown, dimmed by a 62 % near-black scrim |
| EWT-002 | PENDING-AUDIT (checklist: BUILT) | Dialog is centred, 720 px wide, role dialog, aria-label "Write tags to file", background #1A1D22, 1 px #3A3F48 border, 12 px radius, large shadow |
| EWT-003 | PENDING-AUDIT (checklist: BUILT) | Title reads "Write tags to file" |
| EWT-004 | PENDING-AUDIT (checklist: BUILT) | Under the title the file name "Nightcall.flac" is shown in secondary colour |
| EWT-005 | PENDING-AUDIT (checklist: BUILT) | Small uppercase label reads "What will change in the file" |
| EWT-006 | PENDING-AUDIT (checklist: BUILT) | Table lists only the tags that change, one 34 px row each, four columns: tag name (70 px, secondary), old value (text2), "â†’" (28 px, muted, centred), new value (normal text) |
| EWT-007 | PENDING-AUDIT (checklist: BUILT) | Row 1 reads Title / Nightcall (2) / â†’ / Nightcall |
| EWT-008 | PENDING-AUDIT (checklist: BUILT) | Row 2 reads Artist / (empty) / â†’ / Kavinsky |
| EWT-009 | PENDING-AUDIT (checklist: BUILT) | Row 3 reads Year / 2009 / â†’ / 2010 |
| EWT-010 | PENDING-AUDIT (checklist: BUILT) | An empty old value shows as "(empty)" |
| EWT-011 | PENDING-AUDIT (checklist: BUILT) | Left of the buttons a note reads "Crate keeps these edits in its own library unless you write them." |
| EWT-012 | PENDING-AUDIT (checklist: BUILT) | Footer has two buttons on the right: "Cancel" (normal) and "Write" (primary, blue) |
| EWT-013 | PENDING-AUDIT (checklist: BUILT) | Cancel closes the dialog and writes nothing |
| EWT-014 | PENDING-AUDIT (checklist: BUILT) | Write changes only the Crate library copy, never the user's original, and a backup exists before the write |
| EWT-015 | PENDING-AUDIT (checklist: BUILT) | The dialog opens from the Editor's Track info tab button "Write tags to fileâ€¦" |

### EmptyStates (25 rows)

| ID | Status / Evidence | Requirement |
|---|---|---|
| EMP-001 | PENDING-AUDIT (checklist: BUILT) | LIBRARY card: "0 tracks" / "Nothing imported yet" / button "Start the setup guide" |
| EMP-002 | PENDING-AUDIT (checklist: BUILT) | INBOX card: "Nothing new" / "New arrivals will show here" |
| EMP-003 | PENDING-AUDIT (checklist: BUILT) | NEXT GIG card: "No upcoming gig" / button "New gig" (no sub line) |
| EMP-004 | HELD-OK (pending independent audit; checklist: HELD) | WANT LIST card: "0 tracks" / "Nothing on the list" |
| EMP-005 | HELD-OK (pending independent audit; checklist: HELD) | DEVICES card: "This laptop only" |
| EMP-006 | PENDING-AUDIT (checklist: BUILT) | LAST IMPORT card: "No import yet" |
| EMP-007 | PENDING-AUDIT (checklist: BUILT) | Label "Recently added" with a dashed box "Tracks you add will show here" |
| EMP-008 | PENDING-AUDIT (checklist: BUILT) | Label "Not in the rail (switch on to add)" with a dashed box "Everything is in the rail" |
| EMP-009 | PENDING-AUDIT (checklist: BUILT) | Label "In the rail" with text "Home and Preferences are fixed. The other six always have a switch, so this list is never empty." |
| EMP-010 | PENDING-AUDIT (checklist: BUILT) | Label "Smart playlist" with a dashed box "No rules yet. Add a rule to see matching tracks." |
| EMP-011 | PENDING-AUDIT (checklist: BUILT) | Label "MyTag" with a dashed box "No tags yet" |
| EMP-012 | HELD-OK (pending independent audit; checklist: HELD) | Label "Related" with a dashed box "Select a track to see related tracks" |
| EMP-013 | HELD-OK (pending independent audit; checklist: HELD) | Label "To play" with a dashed box "Nothing queued" |
| EMP-014 | PENDING-AUDIT (checklist: BUILT) | Label "Search results · 0" with a dashed box "Search Soulseek for a song" |
| EMP-015 | PENDING-AUDIT (checklist: BUILT) | Label "Downloads · 0" with a dashed box "No downloads" |
| EMP-016 | HELD-OK (pending independent audit; checklist: HELD) | Label "Want list · 0" with a dashed box "Nothing on the want list" |
| EMP-017 | PENDING-AUDIT (checklist: BUILT) | Text "Soulseek: not connected" |
| EMP-018 | PENDING-AUDIT (checklist: BUILT) | Label "Recordings" with a dashed box "No recordings yet" |
| EMP-019 | PENDING-AUDIT (checklist: BUILT) | Label "Tracklist" with a dashed box "Select a recording to see its tracks" |
| EMP-020 | PENDING-AUDIT (checklist: BUILT) | Label "Cues" with a dashed box "No cue points yet" |
| EMP-021 | PENDING-AUDIT (checklist: BUILT) | Label "Waveform" with a dashed box "Load a track to edit it" |
| EMP-022 | PENDING-AUDIT (checklist: BUILT (mashup_page.rs)) | Label "Tracks" with a dashed box "Add a track from the Library to start" |
| EMP-023 | PENDING-AUDIT (checklist: BUILT (mashup_page.rs)) | Label "Lanes" with a dashed box "Lanes appear when you add a track" |
| EMP-024 | PENDING-AUDIT (checklist: BUILT) | Empty areas use a dashed border box with centred muted text; panels with no information are shown empty, never hidden |
| EMP-025 | PENDING-AUDIT (checklist: BUILT) | Not on the board: an empty Library list and an empty Import, Gigs, Export or Preferences page (no row; build only what is drawn) |

### Export (72 rows)

| ID | Status / Evidence | Requirement |
|---|---|---|
| EXP-001 | PENDING-AUDIT (checklist: BUILT) | Top bar, 40 px: dashed 14 px square placeholder, then the word "Crate" in Helvetica Light 16 px |
| EXP-002 | PENDING-AUDIT (checklist: BUILT) | Top bar right side, in order: red pill with dot "Harvesta live · heavy jobs paused"; small button "This laptop · C:\CrateLibrary"; small button "Open Harvesta" |
| EXP-003 | PENDING-AUDIT (checklist: BUILT) | Left rail, 80 px, items in order: Home, Library, Import, Get music, Organise, Gigs, Export, Prefs; "Edit · View" at the bottom; "Export" shown selected (selected background, white text), the rest muted |
| EXP-004 | PENDING-AUDIT (checklist: BUILT) | Footer, 36 px: green dot + "Import done: 3,311 of 3,311 tracks, 0 skipped, 14 marked unverified"; "Backup made before import · 27 Nov 13:02"; right-aligned "Pre-listen · nothing playing · Headphones (cue)" |
| EXP-005 | PENDING-AUDIT (checklist: BUILT) | Page title bar 64 px: title "Export" (20 px) |
| EXP-006 | PENDING-AUDIT (checklist: BUILT) | Subtitle reads exactly "Take your library, or part of it, to another app or a USB stick. Your library is never changed." |
| EXP-007 | PENDING-AUDIT (checklist: BUILT) | Right of the title bar: button "Save as a preset" |
| EXP-008 | PENDING-AUDIT (checklist: BUILT) | Right of the title bar: button "Presets ▾" (150 px, opens a menu); drawn open on the board |
| EXP-009 | PENDING-AUDIT (checklist: BUILT) | Presets menu (aria "Saved presets", 300 px, under the button, right-aligned) rows in order: "Wedding USB for CDJs" (first row in hover colour), "Traktor, all music", "Serato crates", "Mixxx weekly", "Folder backup" |
| EXP-010 | PENDING-AUDIT (checklist: BUILT) | Each preset row has a right-hand "×" (muted, tooltip "Delete preset") |
| EXP-011 | PENDING-AUDIT (checklist: BUILT) | Preset menu footer grey line "5 of 6 saved" |
| EXP-012 | PENDING-AUDIT (checklist: BUILT) | Four cards side by side in equal columns: "1. Format", "2. Location", "3. What", "4. How" |
| EXP-013 | PENDING-AUDIT (checklist: BUILT) | Card 1 grey line "Each DJ app reads its own format." |
| EXP-014 | PENDING-AUDIT (checklist: BUILT) | Card 1 has six format buttons, one per row, each with a checkbox, a title and a sub line; the selected one has a blue border, selected background and ✓; clicking one selects it (one only) and resets the location choice; board default is Serato |
| EXP-015 | PENDING-AUDIT (checklist: BUILT) | Format "Traktor" / "collection file (NML)" |
| EXP-016 | PENDING-AUDIT (checklist: BUILT) | Format "Serato" / "crates and library" |
| EXP-017 | DIMMED-OK (pending independent audit; checklist: DIMMED (drawn as on the board; not clickable until CDJ writing is built, Strategy 3 Dec)) | Format "rekordbox / Pioneer CDJ (USB)" / "export for CDJs and rekordbox" |
| EXP-018 | PENDING-AUDIT (checklist: BUILT) | Format "VirtualDJ" / "database and playlists" |
| EXP-019 | PENDING-AUDIT (checklist: BUILT) | Format "Mixxx" / "library and playlists" |
| EXP-020 | PENDING-AUDIT (checklist: BUILT) | Format "Other" / "M3U, text list" |
| EXP-021 | PENDING-AUDIT (checklist: BUILT) | Card 2 grey line "Where the export is written." |
| EXP-022 | PENDING-AUDIT (checklist: BUILT) | Card 2 has three location buttons (checkbox, title, sub line); the selected one has blue border and ✓ |
| EXP-023 | PENDING-AUDIT (checklist: BUILT) | Location "A folder on this computer" / "choose any folder" |
| EXP-024 | PENDING-AUDIT (checklist: BUILT) | Location "A USB stick" / "E:\ Gig stick (exFAT, 18 GB free)" |
| EXP-025 | DIMMED-OK (pending independent audit; checklist: DIMMED (drawn as on the board at 40% opacity; not clickable until CDJ writing is built, Strategy 3 Dec)) | Location "A USB stick and a folder" / "rekordbox / CDJ only: the stick for the booth, the folder as your copy"; drawn at 40% opacity and not clickable unless the format is rekordbox |
| EXP-026 | PENDING-AUDIT (checklist: BUILT) | Default location is "A USB stick" for every format except rekordbox, where it is "A USB stick and a folder"; choosing "both" on a non-rekordbox format falls back to "A USB stick" |
| EXP-027 | PENDING-AUDIT (checklist: BUILT) | With USB stick or both: grey label "USB stick" and field "E:\ Gig stick (exFAT, 18 GB free) ▾" |
| EXP-028 | PENDING-AUDIT (checklist: BUILT) | With folder or both: grey label "Folder" and field "C:\GigExports\6 Dec" with blue right-aligned "Choose…" |
| EXP-029 | PENDING-AUDIT (checklist: BUILT) | Card 3 grey line "Whole gigs and playlists only. Open a gig with + to pick single playlists." |
| EXP-030 | PENDING-AUDIT (checklist: BUILT) | Card 3 row (unticked) "All music" with grey "3,311 tracks" |
| EXP-031 | PENDING-AUDIT (checklist: BUILT) | Card 3 section label "Gigs, with their playlists in order" |
| EXP-032 | PASS (observed in scratch/check-exp-serato.png and crate-v05-quality-export.png: single-line ellipsis) | Gig row expanded: "−" (aria "Collapse"), partly-ticked box "–", "Sample wedding and party, 6 Dec", grey "8 of 9 · 195" |
| EXP-033 | PENDING-AUDIT (checklist: BUILT) | Nine child rows (28 px) each with small checkbox, number, name, grey time range: ✓ 01 Doors and arrivals 12:00–13:40; ✓ 02 Lunch background 13:40–14:50; ✓ 03 Dinner quiet 16:00–18:00; ✓ 04 Party opener 19:00–20:30; ✓ 05 First dance set 20:30–21:50; ✓ 06 Floor fillers 21:50–23:00; ✓ 07 Peak hour 23:00–01:00; unticked 08 Late melodic 01:00–02:30; ✓ 09 Closer 02:30–03:00 |
| EXP-034 | PENDING-AUDIT (checklist: BUILT) | Gig row collapsed: "+", unticked box, "Club night, 13 Dec", grey "4 playlists · 88" |
| EXP-035 | PENDING-AUDIT (checklist: BUILT) | Section label "Playlists" with unticked rows "Warm-up" 42 and "Prep" 17 |
| EXP-036 | PENDING-AUDIT (checklist: BUILT) | Section label "Smart playlists" with unticked row "Smart: 124-128, 4+ stars" 211 |
| EXP-037 | PENDING-AUDIT (checklist: BUILT (label, note and, in CRATE_SHOT_FIXTURE=1, the board sample row; no real mashup render is listed because nothing links a render to its project)) | Section label "Mashups", grey note "Mashup projects are not exportable. The rendered track is an ordinary track and is listed with them.", unticked row "Sample track 03 × Sample track 12 (Mashup)" grey "track · 6:12" |
| EXP-038 | PENDING-AUDIT (checklist: BUILT) | Card 4 toggle (aria-pressed) "Copy the music files with it (a self-contained export pack)", on (✓) by default; a click toggles it |
| EXP-039 | PENDING-AUDIT (checklist: BUILT) | Card 4 option unticked "Point at the files where they are (collection file only)" |
| EXP-040 | PENDING-AUDIT (checklist: BUILT) | Card 4 option ticked "Convert files the target cannot play" |
| EXP-041 | PENDING-AUDIT (checklist: BUILT (side by side with the board metrics; fits at the boards' 1920x1080 preview: `CRATE_SHOT_PAGE_EXPORT=1 CRATE_SHOT_EXPORT_GIG=1 CRATE_SHOT_SIZE=1920x1080`; at 1440 the column is narrower than the pair)) | Under it two small buttons "to AIFF 16-bit (Club / CDJ)" (selected) and "to MP3 320" |
| EXP-042 | PENDING-AUDIT (checklist: BUILT) | Card 4 option ticked "Include cues, loops, grids, colours and ratings" |
| EXP-043 | PENDING-AUDIT (checklist: BUILT) | Card 4 option ticked "Correct MP3 cue times for this app" |
| EXP-044 | DIMMED-OK (pending independent audit; checklist: DIMMED (stem copy and tag writing for Traktor not built: drawn dimmed)) | Card 4 option unticked "Copy stems as audio files in a folder" |
| EXP-045 | DIMMED-OK (pending independent audit; checklist: DIMMED (stem copy and tag writing for Traktor not built: drawn dimmed)) | Format Traktor only: toggle "Also write cues into the copied files' tags (optional)", on by default; a click toggles it |
| EXP-046 | PENDING-AUDIT (checklist: BUILT) | Amber note (ⓘ, bold title then text), Serato with copy on: "Serato keeps cues inside the audio files." / "Crate writes them into the copied files only; your originals are not changed." |
| EXP-047 | PENDING-AUDIT (checklist: BUILT) | Amber note, Serato with copy off: "Serato keeps cues inside the audio files, so cues need copied files." / "Turn on “Copy the music files with it”, or no cues will appear in Serato." |
| EXP-048 | DIMMED-OK (pending independent audit; checklist: DIMMED (stem copy and tag writing for Traktor not built: drawn dimmed)) | Amber note, Traktor with tag on and copy on: "Optional tag: cues are also written into the files." / "Crate writes them into the copied files only; your originals are not changed." |
| EXP-049 | DIMMED-OK (pending independent audit; checklist: DIMMED (stem copy and tag writing for Traktor not built: drawn dimmed)) | Amber note, Traktor with tag on and copy off: "The tag option needs copied files." / "Turn on “Copy the music files with it”, or only the collection file is written." |
| EXP-050 | PENDING-AUDIT (checklist: BUILT) | No amber note for any other format and option combination |
| EXP-051 | PENDING-AUDIT (checklist: BUILT) | Preview box label reads "How it will look in <format>" ("rekordbox" for the rekordbox format, otherwise the chosen format name) |
| EXP-052 | PASS (observed in scratch/check-exp-serato.png: root row kind a crate with sub-crates unclipped) | Preview, Serato: root row ▤ "Sample wedding and party, 6 Dec" with grey "a crate with sub-crates"; last line "… 5 more numbered, timed sub-crates" |
| EXP-053 | PASS (observed in crate-v05-quality-export.png: root row kind a folder unclipped, no orphan a) | Preview, Traktor, rekordbox and Other: root row "▾ ▣" (amber) "Sample wedding and party, 6 Dec" with grey "a folder"; last line "… 5 more numbered, timed playlists" |
| EXP-054 | PASS (shared root_max formula in export_check.rs subtracting glyph_resp.rect.width()) | Preview, VirtualDJ: root row "Playlists" with grey "a flat list"; each playlist row prefixed "Sample wedding and party, 6 Dec - "; last line "… 5 more numbered, timed playlists" |
| EXP-055 | PASS (shared root_max formula in export_check.rs subtracting glyph_resp.rect.width()) | Preview, Mixxx: root row "Playlists" with grey "flat, no folders"; each playlist row prefixed "Sample wedding and party, 6 Dec - "; last line "… 5 more numbered, timed playlists" |
| EXP-056 | PENDING-AUDIT (checklist: BUILT) | Preview shows three ≡ rows in every format: "01 Doors and arrivals 12:00–13:40", "02 Lunch background 13:40–14:50", "03 Dinner quiet 16:00–18:00" |
| EXP-057 | PENDING-AUDIT (checklist: BUILT) | Preview last row: green ▤ "Gig sheet" with grey "(one-page running order)" |
| EXP-058 | PENDING-AUDIT (checklist: BUILT) | Grey line under the cards: "To export a few tracks, right-click them in the Library → Export or Add to playlist, then pick that playlist here." |
| EXP-059 | PENDING-AUDIT (checklist: BUILT) | Right panel "Check before export", 340 px, collapse button "›" (tooltip "Collapse panel (Ctrl+B)") collapses it |
| EXP-060 | PENDING-AUDIT (checklist: BUILT) | Grey line under the header: "195 tracks · nothing has been written yet" |
| EXP-061 | PASS (observed in crate-v05-quality-export.png: Time about 8 min) | Check list rows in order: Format <format name>; What "Sample wedding and party · 8 of 9 playlists"; Tracks "195 · 7.2 GB" when copy is on, "195 · collection file only" when off; Time "about 8 min" |
| EXP-062 | PENDING-AUDIT (checklist: BUILT) | Check list row "USB stick" "E:\ Gig stick (exFAT, 18 GB free)" appears only when location is stick or both; row "Folder" "C:\GigExports\6 Dec" only when folder or both |
| EXP-063 | PENDING-AUDIT (checklist: BUILT) | Green pill "fits" |
| EXP-064 | PASS (observed in crate-v05-quality-export.png: Wont carry over card + ms-less cues) | Card label "Won't carry over to <format name>" with amber ✕ rows |
| EXP-065 | PENDING-AUDIT (checklist: BUILT) | Won't-carry row "Gig info: date, venue, notes" with note "short note → Comment" |
| EXP-066 | DIMMED-OK (pending independent audit; checklist: DIMMED (Crate has no energy arc, gig notes or mashup projects, so there is nothing to lose and no row)) | Won't-carry row "Energy arc" |
| EXP-067 | DIMMED-OK (pending independent audit; checklist: DIMMED (Crate has no energy arc, gig notes or mashup projects, so there is nothing to lose and no row)) | Won't-carry row "Your notes on the gig" with note "short note → Comment" |
| EXP-068 | DIMMED-OK (pending independent audit; checklist: DIMMED (Crate has no energy arc, gig notes or mashup projects, so there is nothing to lose and no row)) | Won't-carry row "Mashup projects" with note "not exportable; the rendered track is" |
| EXP-069 | PENDING-AUDIT (checklist: BUILT) | Won't-carry row "Stems" with note "exported as stem files" for Traktor, otherwise "copied as audio files" |
| EXP-070 | PENDING-AUDIT (checklist: BUILT) | Primary button "Export" (36 px) |
| EXP-071 | PENDING-AUDIT (checklist: BUILT) | Red button "Cancel" (36 px, tooltip "Clears every choice back to the defaults"); a click resets format, copy, tag and location to the defaults |
| EXP-072 | PENDING-AUDIT (checklist: BUILT) | Grey line under Cancel: "Cancel clears every choice back to the defaults" |

### GetMusic (42 rows)

| ID | Status / Evidence | Requirement |
|---|---|---|
| GET-001 | PENDING-AUDIT (checklist: BUILT) | Top bar is 40 px high: a 14 px dashed square mark placeholder, then the word "Crate" in thin Helvetica Neue 16 px |
| GET-002 | PENDING-AUDIT (checklist: BUILT) | Top bar right side, in order: a red pill with a red dot reading "Harvesta live · heavy jobs paused"; small button "This laptop · C:\CrateLibrary"; small button "Open Harvesta" |
| GET-003 | PENDING-AUDIT (checklist: BUILT) | Rail is 80 px wide with tiles 66 x 58, icon above label, in this order: ⌂ "Home", ♪ "Library", ⇩ "Import", ⌕ "Get music", ⚡ "Organise", ▶ "Gigs", ⇪ "Export", ⚙ "Prefs" |
| GET-004 | PENDING-AUDIT (checklist: BUILT) | The "Get music" rail tile is selected (blue-grey fill, white text); the others have grey text and no fill |
| GET-005 | PENDING-AUDIT (checklist: BUILT) | Rail bottom shows "Edit · View" in small grey text |
| GET-006 | PENDING-AUDIT (checklist: BUILT) | Footer is 36 px high: a green dot and "Import done: 3,311 of 3,311 tracks, 0 skipped, 14 marked unverified"; then grey "Backup made before import · 27 Nov 13:02"; right-aligned grey "Pre-listen · nothing playing · Headphones (cue)" |
| GET-007 | PENDING-AUDIT (checklist: BUILT) | Title "Get music"; sub "Everything lands in Inbox: new arrivals, analysed, for you to accept" |
| GET-008 | PENDING-AUDIT (checklist: BUILT) | Right buttons "Add a list of songs…" and "Search all missing" |
| GET-009 | PENDING-AUDIT (checklist: BUILT) | Segment with two tabs "Search results · 5" (selected by default) and "Downloads · 5" |
| GET-010 | DIMMED-OK (pending independent audit; checklist: DIMMED (Strategy 3 Dec, from the user's 13 and 27 Nov rules: "Inbox watch now, native client later"; no Soulseek engine, so nothing to search and no results or transfers to show)) | On Search results the note beside it reads "Right-click a result for options (click a row on this board)" |
| GET-011 | DIMMED-OK (pending independent audit; checklist: DIMMED (Strategy 3 Dec, from the user's 13 and 27 Nov rules: "Inbox watch now, native client later"; no Soulseek engine, so nothing to search and no results or transfers to show)) | On Downloads the note reads "Right-click a download for options (click a row on this board). Options depend on its state." |
| GET-012 | DIMMED-OK (pending independent audit; checklist: DIMMED (Strategy 3 Dec, from the user's 13 and 27 Nov rules: "Inbox watch now, native client later"; no Soulseek engine, so nothing to search and no results or transfers to show)) | Search field 36 px high with ⌕ and the query "Sample track 12"; primary button "Search Soulseek"; button "Filter"; green pill "Soulseek: connected" |
| GET-013 | PENDING-AUDIT (checklist: BUILT) | Result table columns in order: "File" (wide), "Format" 80 px, "Quality" 110 px, "Size" 90 px, "Length" 80 px, "From" 130 px, "Speed" 100 px, "Check" 120 px |
| GET-014 | DIMMED-OK (pending independent audit; checklist: DIMMED (no Soulseek engine: nothing to search, no results or transfers to show)) | Row 1: Artist 12 - Sample track 12 (Extended).flac / FLAC / 1411 kbps / 41.2 MB / 7:02 / user_one / 4.1 MB/s / checked |
| GET-015 | DIMMED-OK (pending independent audit; checklist: DIMMED (no Soulseek engine: nothing to search, no results or transfers to show)) | Row 2: Artist 12 - Sample track 12.mp3 / MP3 / 320 kbps / 16.8 MB / 7:01 / user_two / 1.8 MB/s / checked |
| GET-016 | DIMMED-OK (pending independent audit; checklist: DIMMED (no Soulseek engine: nothing to search, no results or transfers to show)) | Row 3: Artist 12 - Sample track 12 (Radio edit).mp3 / MP3 / 256 kbps / 9.4 MB / 3:58 / user_three / 0.9 MB/s / not checked |
| GET-017 | DIMMED-OK (pending independent audit; checklist: DIMMED (no Soulseek engine: nothing to search, no results or transfers to show)) | Row 4: Artist 12 - Sample track 12 (Remix).flac / FLAC / 1411 kbps / 38.9 MB / 6:41 / user_four / 2.2 MB/s / checked |
| GET-018 | DIMMED-OK (pending independent audit; checklist: DIMMED (no Soulseek engine: nothing to search, no results or transfers to show)) | Row 5: Artist 12 - Sample track 12.aiff / AIFF / 1411 kbps / 78.0 MB / 7:02 / user_five / 3.4 MB/s / checked |
| GET-019 | DIMMED-OK (pending independent audit; checklist: DIMMED (no Soulseek engine: nothing to search, no results or transfers to show)) | Quality text is green for FLAC and grey otherwise; Check pill "checked" is green, "not checked" is amber |
| GET-020 | DIMMED-OK (pending independent audit; checklist: DIMMED (no Soulseek engine: nothing to search, no results or transfers to show)) | The first row is selected by default (blue-grey fill); clicking a row selects it and opens its menu next to it |
| GET-021 | DIMMED-OK (pending independent audit; checklist: DIMMED (no Soulseek engine: nothing to search, no results or transfers to show)) | Result menu "Result options", 250 px wide, items in order: ⇩ "Download file(s)"; ⇩ "Download folder(s)"; ▤ "Browse folder" |
| GET-022 | DIMMED-OK (pending independent audit; checklist: DIMMED (no Soulseek engine: nothing to search, no results or transfers to show)) | Result menu after a separator: ✉ "Message user"; + "Add user to list"; ▤ "Browse user's files"; ⓘ "Get user info"; ✎ "Add user note"; ◔ "Alert when user goes online" |
| GET-023 | DIMMED-OK (pending independent audit; checklist: DIMMED (no Soulseek engine: nothing to search, no results or transfers to show)) | Result menu after a second separator: ⊘ "Unshare files from user"; ✕ "Ignore user" |
| GET-024 | DIMMED-OK (pending independent audit; checklist: DIMMED (no Soulseek engine: nothing to search, no results or transfers to show)) | Clicking any result menu item closes the menu |
| GET-025 | PENDING-AUDIT (checklist: BUILT) | Top row sub "Files land in Inbox, where you accept them. Pauses while Harvesta is playing."; right small buttons "Pause all" and "Clear finished" |
| GET-026 | PENDING-AUDIT (checklist: BUILT) | Table columns in order: "File" (wide), "From" 130 px, "Size" 90 px, "Progress" 260 px (bar and percent), "Speed" 100 px, "Status" 200 px |
| GET-027 | PENDING-AUDIT (checklist: BUILT) | Row 1: Artist 12 - Sample track 11.flac / user_one / 38.2 MB / 64% / 4.1 MB/s / blue chip "Downloading", blue bar |
| GET-028 | DIMMED-OK (pending independent audit; checklist: DIMMED (no Soulseek engine: nothing to search, no results or transfers to show)) | Row 2: Artist 12 - Sample track 12 (Extended).flac / user_one / 41.2 MB / 0% / - / plain pill "Queued (place 3)" |
| GET-029 | PENDING-AUDIT (checklist: BUILT) | Row 3: Artist 12 - Sample track 09.mp3 / user_two / 16.8 MB / 100% / - / green pill "Done, in Inbox", green bar |
| GET-030 | DIMMED-OK (pending independent audit; checklist: DIMMED (no Soulseek engine: nothing to search, no results or transfers to show)) | Row 4: Artist 12 - Sample track 04 (Remix).mp3 / user_three / 9.4 MB / 31% / 0.9 MB/s / blue chip "Downloading", blue bar |
| GET-031 | DIMMED-OK (pending independent audit; checklist: DIMMED (no Soulseek engine: nothing to search, no results or transfers to show)) | Row 5: Artist 12 - Sample track 07.flac / user_four / 36.0 MB / 12% / - / red pill "Failed: user went offline", red bar |
| GET-032 | DIMMED-OK (pending independent audit; checklist: DIMMED (no Soulseek engine: nothing to search, no results or transfers to show)) | The menu "Download options" (250 px) shows for the first row when the tab opens; clicking a row moves it; clicking an item closes it |
| GET-033 | DIMMED-OK (pending independent audit; checklist: DIMMED (no Soulseek engine: nothing to search, no results or transfers to show)) | Menu for a Downloading row (rows 1 and 4): ‖ "Pause"; ✕ "Cancel download"; separator; ▤ "Browse user's files"; ✉ "Message user"; ⓘ "Get user info" |
| GET-034 | DIMMED-OK (pending independent audit; checklist: DIMMED (no Soulseek engine: nothing to search, no results or transfers to show)) | Menu for the Queued row (row 2): ↑ "Move to top of queue"; ‖ "Pause"; ✕ "Cancel download"; separator; ▤ "Browse user's files"; ✉ "Message user"; ⓘ "Get user info" |
| GET-035 | DIMMED-OK (pending independent audit; checklist: DIMMED (no Soulseek engine: nothing to search, no results or transfers to show)) | Menu for the Done row (row 3): ▤ "Show in Inbox"; ▤ "Open folder"; separator; ✕ "Clear from list" |
| GET-036 | DIMMED-OK (pending independent audit; checklist: DIMMED (no Soulseek engine: nothing to search, no results or transfers to show)) | Menu for the Failed row (row 5): ↻ "Retry now"; ◔ "Retry when the user is online"; separator; ✕ "Clear from list"; separator; ▤ "Browse user's files"; ✉ "Message user" |
| GET-037 | PENDING-AUDIT (checklist: BUILT) | Header label "Downloads", "2 active" and a button "›" (accessible name "Collapse panel", tooltip "Collapse panel (Ctrl+B)") |
| GET-038 | DIMMED-OK (pending independent audit; checklist: DIMMED (no Soulseek engine: nothing to search, no results or transfers to show)) | Card "Sample track 11" with "64%" and a blue bar filled to 64% |
| GET-039 | DIMMED-OK (pending independent audit; checklist: DIMMED (no Soulseek engine: nothing to search, no results or transfers to show)) | Card "Sample track 12" with "queued (place 3)" |
| GET-040 | PENDING-AUDIT (checklist: BUILT) | Sub "Pauses while Harvesta is playing" |
| GET-041 | DIMMED-OK (pending independent audit; checklist: DIMMED (feature not built)) | Label "Want list · 7" with text "Songs you did not have when you needed them: guest requests, tracks from a set check, and ones you noted at a gig. Crate keeps looking for them." |
| GET-042 | PENDING-AUDIT (checklist: BUILT) | Label "Streaming" with text "Streaming services appear as extra sources in the library tree, later in the plan." and small button "Connect (later)" |

### GigAdd (31 rows)

| ID | Status / Evidence | Requirement |
|---|---|---|
| GAD-001 | PENDING-AUDIT (checklist: BUILT (board frame, not an app page)) | Page title "How songs get into a gig track list" with sub "Both options are approved (1 Dec)." |
| GAD-002 | PENDING-AUDIT (checklist: BUILT (board frame, not an app page)) | Two columns: Option A left, Option B right, each a 470 px high framed area |
| GAD-003 | PENDING-AUDIT (checklist: BUILT (board frame, not an app page)) | Option A heading "Option A · on the Library page" |
| GAD-004 | PENDING-AUDIT (checklist: BUILT) | Option A selection bar (44 px): chip "2 selected", primary small button "Add to a gig list", small button "Clear", right-aligned sub "Library · All tracks" |
| GAD-005 | PENDING-AUDIT (checklist: BUILT) | Option A Library rows have a tick box, title, artist (130 px), key (40 px, green), BPM (40 px), length (50 px); 32 px high |
| GAD-006 | PENDING-AUDIT (checklist: BUILT) | Row 1 ticked and highlighted: Sample track 12, Artist 12, 8A, 124, 6:33 |
| GAD-007 | PENDING-AUDIT (checklist: BUILT) | Row 2 ticked and highlighted: Sample track 14, Artist 14, 8A, 122, 6:02 |
| GAD-008 | PENDING-AUDIT (checklist: BUILT) | Row 3 unticked: Sample track 15, Artist 15, 10A, 126, 7:19 |
| GAD-009 | PENDING-AUDIT (checklist: BUILT) | Row 4 unticked: Sample track 16, Artist 16, 9A, 127, 6:57 |
| GAD-010 | PENDING-AUDIT (checklist: BUILT) | Row 5 unticked: Sample track 18, Artist 18, 9B, 125, 5:48 |
| GAD-011 | PENDING-AUDIT (checklist: BUILT) | Dialog "Add to a gig list" is 460 px wide over the rows; header with title "Add to a gig list", sub "2 tracks", close "×" (aria-label "Close") |
| GAD-012 | PENDING-AUDIT (checklist: BUILT) | Dialog field "Gig" (full width drop-down) shows "Sample wedding and party · 6 Dec ▾" |
| GAD-013 | PENDING-AUDIT (checklist: BUILT) | Dialog field "Slot" (half width drop-down) shows an amber dot "●" and "Evening ▾" |
| GAD-014 | PENDING-AUDIT (checklist: BUILT) | Dialog field "Track list" (half width drop-down) shows "Party opener ▾" |
| GAD-015 | PENDING-AUDIT (checklist: BUILT) | Dialog footer buttons right-aligned: "Cancel", primary "Add 2 tracks" |
| GAD-016 | PENDING-AUDIT (checklist: BUILT) | "Add 2 tracks" adds the selected tracks to the chosen gig, slot and list |
| GAD-017 | PENDING-AUDIT (checklist: BUILT (board frame, not an app page)) | Option B heading "Option B · inside the track list" |
| GAD-018 | PENDING-AUDIT (checklist: BUILT) | Option B slot card is 380 px wide with an amber 3 px top border; header has drag handle "⋮⋮", name "Evening", "⋯" button, and sub "19:00 – 23:00" |
| GAD-019 | PENDING-AUDIT (checklist: BUILT) | Option B list box header: "▾", "Party opener", right sub "28 · 1:50" |
| GAD-020 | PENDING-AUDIT (checklist: BUILT) | Option B list rows: Sample track 21, 8A (green), 124; Sample track 22, 9A (green), 125 |
| GAD-021 | PENDING-AUDIT (checklist: BUILT) | Option B dashed small button "+ Add songs" (accent text) inside the list box |
| GAD-022 | PENDING-AUDIT (checklist: BUILT) | Below the box two dashed small buttons side by side: "+ Track list" and "+ From rules" (accent text) |
| GAD-023 | PENDING-AUDIT (checklist: BUILT) | Dialog "Add songs" (aria-label "Add songs to Party opener") is 520 px wide; header title "Add songs", sub "Party opener", close "×" |
| GAD-024 | PENDING-AUDIT (checklist: BUILT) | Dialog search input with "⌕" and placeholder "Search the library" |
| GAD-025 | PENDING-AUDIT (checklist: BUILT) | Result row: Sample track 12 · Artist 12, 6:33, 8A, 124, green pill "in this list" and no "+" button |
| GAD-026 | PENDING-AUDIT (checklist: BUILT) | Result row: Sample track 14 · Artist 14, 6:02, 8A, 122, small "+" button |
| GAD-027 | PENDING-AUDIT (checklist: BUILT) | Result row: Sample track 15 · Artist 15, 7:19, 10A, 126, small "+" button |
| GAD-028 | PENDING-AUDIT (checklist: BUILT) | Result row: Sample track 16 · Artist 16, 6:57, 9A, 127, small "+" button |
| GAD-029 | PENDING-AUDIT (checklist: BUILT) | Dialog footer: sub "Each + adds the song to the end of the list."; primary button "Done" on the right |
| GAD-030 | PENDING-AUDIT (checklist: BUILT) | Pressing "+" appends the song to the end of the list; a song already in the list shows "in this list" instead of "+" |
| GAD-031 | PENDING-AUDIT (checklist: BUILT) | Both paths exist in the product, not one or the other |

### GigCheckFail (48 rows)

| ID | Status / Evidence | Requirement |
|---|---|---|
| GCF-001 | PENDING-AUDIT (checklist: BUILT) | Shell as on GIG-001 to GIG-003, with "Gigs" selected in the rail |
| GCF-002 | PENDING-AUDIT (checklist: BUILT) | Tab strip (40 px) starts with the tab "≡ Library", not selected |
| GCF-003 | PENDING-AUDIT (checklist: BUILT) | Second tab reads "Sample wedding and party · 6 Dec" with a "×", in the selected look |
| GCF-004 | PENDING-AUDIT (checklist: BUILT) | Third tab reads "Martin and Jenna's wedding · 22 Nov" with a "×", not selected |
| GCF-005 | PENDING-AUDIT (checklist: BUILT) | A "+" button ends the strip (aria-label "New gig") |
| GCF-006 | PENDING-AUDIT (checklist: BUILT) | Page title row (64 px): the gig name "Sample wedding and party" with a dashed underline (editable) |
| GCF-007 | PENDING-AUDIT (checklist: BUILT) | Pill "Upcoming · 6 Dec" |
| GCF-008 | PENDING-AUDIT (checklist: BUILT) | Pill "Sample venue" |
| GCF-009 | PENDING-AUDIT (checklist: BUILT) | Pill "From template: Wedding" |
| GCF-010 | PENDING-AUDIT (checklist: BUILT) | Buttons on the right in order: "Save as template", "Save gig", primary "Make gig copy" |
| GCF-011 | PENDING-AUDIT (checklist: BUILT (from real data; the night shows once slot times are set, to fix once the gig check has run)) | Summary strip block "12:00 – 03:00" with caption "the night" |
| GCF-012 | PENDING-AUDIT (checklist: BUILT (from real data; the night shows once slot times are set, to fix once the gig check has run)) | Summary strip block "15 h" with caption "four slots" |
| GCF-013 | PENDING-AUDIT (checklist: BUILT (from real data; the night shows once slot times are set, to fix once the gig check has run)) | Summary strip block "9" with caption "track lists" |
| GCF-014 | PENDING-AUDIT (checklist: BUILT (from real data; the night shows once slot times are set, to fix once the gig check has run)) | Summary strip block "212" with caption "tracks" |
| GCF-015 | PENDING-AUDIT (checklist: BUILT (from real data; the night shows once slot times are set, to fix once the gig check has run)) | Summary strip block "6" with caption "to fix" |
| GCF-016 | DIMMED-OK (pending independent audit; checklist: DIMMED (no source data yet: bars drawn at the board's heights, dimmed, with group names and times)) | Summary strip right side reads "Energy across the night, slot by slot" |
| GCF-017 | DIMMED-OK (pending independent audit; checklist: DIMMED (no source data yet: bars drawn at the board's heights, dimmed, with group names and times)) | Energy bars: four groups with flex widths 3:4:4:4 and right padding 162 px, six bars each, 34 px high area |
| GCF-018 | DIMMED-OK (pending independent audit; checklist: DIMMED (no source data yet: bars drawn at the board's heights, dimmed, with group names and times)) | Energy group "Warm-up" (blue) "12:00 – 15:00", bar heights 15, 15, 18, 18, 21, 21 |
| GCF-019 | DIMMED-OK (pending independent audit; checklist: DIMMED (no source data yet: bars drawn at the board's heights, dimmed, with group names and times)) | Energy group "Afternoon" (green) "15:00 – 19:00", bar heights 18, 18, 21, 21, 21, 24 |
| GCF-020 | DIMMED-OK (pending independent audit; checklist: DIMMED (no source data yet: bars drawn at the board's heights, dimmed, with group names and times)) | Energy group "Evening" (orange) "19:00 – 23:00", bar heights 21, 24, 24, 27, 27, 30 |
| GCF-021 | DIMMED-OK (pending independent audit; checklist: DIMMED (no source data yet: bars drawn at the board's heights, dimmed, with group names and times)) | Energy group "Peak time" (red) "23:00 – 03:00", bar heights 30, 30, 33, 33, 33, 27 |
| GCF-022 | PENDING-AUDIT (checklist: BUILT) | Each slot column has a 3 px coloured top border and a header with drag handle "⋮⋮" (title "Drag to reorder"), the slot name, and a "⋯" button (aria-label "Slot menu") |
| GCF-023 | PENDING-AUDIT (checklist: BUILT) | Each slot header second line: time range with a dashed underline (editable) on the left, "N tracks · BPM a–b" on the right |
| GCF-024 | PENDING-AUDIT (checklist: BUILT) | Warm-up column (blue, width flex 3): name field is in rename state: blue border and glow, caret after "Warm-up" |
| GCF-025 | PENDING-AUDIT (checklist: BUILT) | Warm-up column: "12:00 – 15:00", "42 tracks · BPM 118–122" |
| GCF-026 | PENDING-AUDIT (checklist: BUILT) | Warm-up lists, collapsed ▸: "Doors and arrivals" "24 · 1:40"; "Lunch background" "18 · 1:10" |
| GCF-027 | PENDING-AUDIT (checklist: BUILT) | Warm-up column ends with two dashed buttons "+ Track list" and "+ From rules" (the second in accent text colour) |
| GCF-028 | PENDING-AUDIT (checklist: BUILT) | Afternoon column (green, flex 4): "15:00 – 19:00", "30 tracks · BPM 120–124" |
| GCF-029 | PENDING-AUDIT (checklist: BUILT) | Afternoon lists ▸: "Dinner quiet" "30 · 2:00"; "Speeches and toasts" "12 · 0:40"; then "+ Track list", "+ From rules" |
| GCF-030 | PENDING-AUDIT (checklist: BUILT) | Evening column (orange, flex 4): "19:00 – 23:00", "48 tracks · BPM 122–126" |
| GCF-031 | PENDING-AUDIT (checklist: BUILT) | Evening slot menu is open: 200 px wide, right-aligned under the header, items in order Rename; Change times…; Move left; Move right; Duplicate slot; Remove slot (red); no separators |
| GCF-032 | PENDING-AUDIT (checklist: BUILT) | Evening lists ▸: "Party opener" "28 · 1:50"; "First dance set" "20 · 1:20"; "Floor fillers" "30 · 1:40"; then "+ Track list", "+ From rules" |
| GCF-033 | PENDING-AUDIT (checklist: BUILT) | Peak time column (red, flex 4): "23:00 – 03:00", "92 tracks · BPM 124–128" |
| GCF-034 | PENDING-AUDIT (checklist: BUILT) | Peak time list "Peak hour" is open ▾ with "38 · 2:30"; its rows are Sample track 10, 11, 12, 13, each time "23:00", key "8A" (green), BPM "124" |
| GCF-035 | PENDING-AUDIT (checklist: BUILT) | Peak time collapsed lists ▸: "Late melodic" "34 · 2:10"; "Closer" "20 · 0:30"; then "+ Track list", "+ From rules" |
| GCF-036 | PENDING-AUDIT (checklist: BUILT) | A dashed 150 px block "+ Add slot" (accent text) to the right of the columns |
| GCF-037 | PENDING-AUDIT (checklist: BUILT) | Slot header is the editable column header: renaming, times and menu all live on the header (slot name and times have dashed underlines) |
| GCF-038 | PENDING-AUDIT (checklist: BUILT) | Right panel is 340 px: label "Gig check", amber pill "6 to fix", collapse button "›" (aria-label "Collapse panel", title "Collapse panel (Ctrl+B)") |
| GCF-039 | PENDING-AUDIT (checklist: BUILT) | Failing row 1 (amber !): "1 file missing", sub "C:\Music\Deep house\Sample track 21.flac", small button "Fix" |
| GCF-040 | PENDING-AUDIT (checklist: PASS-on-fixture (real check from library data, test CRATE_SHOT_FIXTURE=1; the board's numbers are sample data, a list is checked against its slot's length so the minutes differ; with no data the row is dimmed "not checked yet"; gigs::tests_more_checks)) | Failing row 2: "4 tracks unanalysed", sub "BPM, key and grid missing", "Fix" |
| GCF-041 | PENDING-AUDIT (checklist: PASS-on-fixture (real check from library data, test CRATE_SHOT_FIXTURE=1; the board's numbers are sample data, a list is checked against its slot's length so the minutes differ; with no data the row is dimmed "not checked yet"; gigs::tests_more_checks)) | Failing row 3: "List "Closer" is short", sub "20 of 30 minutes", "Fix" |
| GCF-042 | PENDING-AUDIT (checklist: PASS-on-fixture (real check from library data, test CRATE_SHOT_FIXTURE=1; the board's numbers are sample data, a list is checked against its slot's length so the minutes differ; with no data the row is dimmed "not checked yet"; gigs::tests_more_checks)) | Failing row 4: "Key clash at Evening to Peak time", sub "8A into 3B", "Fix" |
| GCF-043 | PENDING-AUDIT (checklist: BUILT) | Failing row 5: "3 tracks without cues", sub "Peak hour", "Fix" |
| GCF-044 | PENDING-AUDIT (checklist: BUILT) | Failing row 6: "1 track in two lists", sub "Sample track 12 · Party opener, Floor fillers", "Fix" |
| GCF-045 | PENDING-AUDIT (checklist: PASS-on-fixture (real check from library data, test CRATE_SHOT_FIXTURE=1; the board's numbers are sample data, a list is checked against its slot's length so the minutes differ; with no data the row is dimmed "not checked yet"; gigs::tests_more_checks)) | Pass row (green ✓): "Stems ready for 52 tracks", no button |
| GCF-046 | DIMMED-OK (pending independent audit; checklist: DIMMED (no source data yet: drawn dimmed in the board's wording, dash for the count; hook in HOOKS.md)) | Divider, then card "Gig library copy": sub "All track lists, frozen for the gig laptop."; Tracks "212 + 40 spares · 7.9 GB"; Send to "Gig laptop over your network" |
| GCF-047 | PENDING-AUDIT (checklist: BUILT) | "Fix" on "1 file missing" only points Crate at a file; it never moves, renames or deletes music |
| GCF-048 | PENDING-AUDIT (checklist: BUILT) | Duplicate detection counts a track in two lists of the same gig and shows the title and both list names |

### GigCopy (11 rows)

| ID | Status / Evidence | Requirement |
|---|---|---|
| GCP-001 | PENDING-AUDIT (checklist: BUILT (board frame, not an app page)) | Page title "Gig library copy: copying, done, some files not on disk" |
| GCP-002 | PENDING-AUDIT (checklist: BUILT (board frame, not an app page)) | Four cards side by side, each 380 px wide, each with a heading and a sub caption above |
| GCP-003 | PENDING-AUDIT (checklist: BUILT) | Every card: panel card with heading "Gig library copy" and sub "All track lists, frozen for the gig laptop." |
| GCP-004 | DIMMED-OK (pending independent audit; checklist: DIMMED (no source data yet: drawn dimmed in the board's wording, dash for the count; hook in HOOKS.md)) | Every card: a two-column grid (110 px label column, 12 px text): Tracks "212 + 40 spares · 7.9 GB"; Send to "Gig laptop over your network" |
| GCP-005 | PENDING-AUDIT (checklist: BUILT) | No button that starts the copy and no cancel button in any state |
| GCP-006 | PENDING-AUDIT (checklist: BUILT) | State "Now": nothing below the grid |
| GCP-007 | PENDING-AUDIT (checklist: BUILT) | State A (copying): the line "Copying 84 of 212" and below it an 8 px progress bar, fill 40 %, accent blue |
| GCP-008 | PENDING-AUDIT (checklist: BUILT) | State B (done): a green "✓" and the line "Copied 212 of 212 tracks to D:\Gig laptop copy" |
| GCP-009 | PENDING-AUDIT (checklist: BUILT) | State C (some not on disk): an amber "!" and "Copied 208 of 212 tracks to D:\Gig laptop copy", then a grey second line "4 not on disk, not copied" |
| GCP-010 | PENDING-AUDIT (checklist: BUILT) | The count line updates while the copy runs ("Copying X of Y") |
| GCP-011 | DIMMED-OK (pending independent audit; checklist: DIMMED (no source data yet: drawn dimmed in the board's wording, dash for the count; hook in HOOKS.md)) | The copy goes over the home network first, with the USB stick as fallback |

### GigMove (10 rows)

| ID | Status / Evidence | Requirement |
|---|---|---|
| GMV-001 | PENDING-AUDIT (checklist: BUILT) | behind: GTK (the GigTick board unchanged except as listed below) |
| GMV-002 | PENDING-AUDIT (checklist: BUILT) | The "Ticked tracks" menu is open with heading "2 tracks", items in order: "Remove from list"; "Move to another list…" (now the highlighted row); "Export…" |
| GMV-003 | PENDING-AUDIT (checklist: BUILT) | A second menu, the list picker (aria-label "Lists in this gig"), is 210 px wide at left 386 px, top 166 px, over the Peak time column |
| GMV-004 | PENDING-AUDIT (checklist: BUILT) | Picker item 1 "Late melodic" |
| GMV-005 | PENDING-AUDIT (checklist: BUILT) | Picker item 2 "Closer" |
| GMV-006 | PENDING-AUDIT (checklist: BUILT) | Picker item 3 "Doors and arrivals" |
| GMV-007 | PENDING-AUDIT (checklist: BUILT) | Picker shows names only: no counts, no search box, no separators |
| GMV-008 | PENDING-AUDIT (checklist: BUILT) | "Peak hour" open with Sample track 10 (unticked), 11 (ticked), 12 (ticked), 13 (unticked); each "23:00", key 8A, BPM 124 |
| GMV-009 | PENDING-AUDIT (checklist: BUILT) | Clicking a name in the picker moves the ticked tracks into that list of this gig |
| GMV-010 | PENDING-AUDIT (checklist: BUILT) | Other states drawn as on GTK: Warm-up rename, Evening slot menu open, Gig check panel "4 to fix", "+ Add slot" |

### GigProfile (31 rows)

| ID | Status / Evidence | Requirement |
|---|---|---|
| GPR-001 | PENDING-AUDIT (checklist: BUILT) | Shell as on GIG-001 to GIG-003, with "Gigs" selected in the rail |
| GPR-002 | PENDING-AUDIT (checklist: BUILT) | Tab strip (40 px) starts with the tab "≡ Library", not selected |
| GPR-003 | PENDING-AUDIT (checklist: BUILT) | Second tab reads "Sample wedding and party · 6 Dec" with a "×", not selected |
| GPR-004 | PENDING-AUDIT (checklist: BUILT) | Third tab reads "Martin and Jenna's wedding · 22 Nov" with a "×", in the selected look |
| GPR-005 | PENDING-AUDIT (checklist: BUILT) | A "+" button ends the strip (aria-label "New gig") |
| GPR-006 | PENDING-AUDIT (checklist: BUILT) | Title "Martin and Jenna's wedding" |
| GPR-007 | PENDING-AUDIT (checklist: BUILT) | Green pill "Played · 22 Nov" |
| GPR-008 | PENDING-AUDIT (checklist: BUILT) | Pill "Sample venue" |
| GPR-009 | PENDING-AUDIT (checklist: BUILT) | Pill "From template: Wedding" |
| GPR-010 | PENDING-AUDIT (checklist: BUILT) | Buttons on the right in order: "Export set list", "Save as template", primary "Use as basis for a new gig" |
| GPR-011 | DIMMED-OK (pending independent audit; checklist: DIMMED (no source data yet: drawn dimmed with a dash; no play log)) | Six stat cards across: "187" songs played |
| GPR-012 | PENDING-AUDIT (checklist: BUILT (card always drawn: "-" dimmed with no slot lengths)) | Stat card "14 h" in four slots |
| GPR-013 | DIMMED-OK (pending independent audit; checklist: DIMMED (no source data yet: drawn dimmed with a dash; no play log)) | Stat card "8A" most played key |
| GPR-014 | PENDING-AUDIT (checklist: BUILT) | Stat card "124" average BPM |
| GPR-015 | DIMMED-OK (pending independent audit; checklist: DIMMED (no source data yet: drawn dimmed with a dash; no play log)) | Stat card "00:40" floor at its fullest |
| GPR-016 | DIMMED-OK (pending independent audit; checklist: DIMMED (no source data yet: drawn dimmed with a dash; no play log)) | Stat card "23" requests played |
| GPR-017 | PENDING-AUDIT (checklist: BUILT) | Four slot columns, flex 3/4/4/4; headers as on the gig page (3 px coloured top border, "⋮⋮" handle titled "Drag to reorder", slot name with dashed underline, "⋯" aria-label "Slot menu", dashed time range, "N tracks · BPM a–b"); no rename state, no open menu, no add buttons |
| GPR-018 | DIMMED-OK (pending independent audit; checklist: DIMMED (no source data yet: drawn dimmed with a dash; no play log)) | Warm-up (blue): "12:00 – 15:00", "42 tracks · BPM 118–122"; pills green "47 songs played" and "quiet" |
| GPR-019 | PENDING-AUDIT (checklist: BUILT) | Warm-up rows (time played / "Sample track N · Artist M" / key green / BPM, 32 px high): 12:00 Sample track 1 · Artist 1 8A 118; 12:13 track 2 9A 119; 12:26 track 3 8B 120; 12:39 track 4 7A 121; 12:52 track 5 8A 118; 13:05 track 6 9A 119; 13:18 track 7 8B 120; 13:31 track 8 7A 121; 13:44 track 9 8A 118 |
| GPR-020 | PENDING-AUDIT (checklist: BUILT) | Warm-up ends with muted "+ 38 more" |
| GPR-021 | DIMMED-OK (pending independent audit; checklist: DIMMED (no source data yet: drawn dimmed with a dash; no play log)) | Afternoon (green): "15:00 – 19:00", "30 tracks · BPM 120–124"; pills "50 songs played", "warm" |
| GPR-022 | PENDING-AUDIT (checklist: BUILT) | Afternoon rows: 15:00 Sample track 21 · Artist 1 8A 121; 15:13 track 22 9A 122; 15:26 track 23 8B 123; 15:39 track 24 7A 124; 15:52 track 25 8A 121; 16:05 track 26 9A 122; 16:18 track 27 8B 123; 16:31 track 28 7A 124; 16:44 track 29 8A 121; then "+ 41 more" |
| GPR-023 | DIMMED-OK (pending independent audit; checklist: DIMMED (no source data yet: drawn dimmed with a dash; no play log)) | Evening (orange): "19:00 – 23:00", "48 tracks · BPM 122–126"; pills "58 songs played", "full floor" |
| GPR-024 | PENDING-AUDIT (checklist: BUILT) | Evening rows: 19:00 Sample track 41 · Artist 1 8A 124; 19:13 track 42 9A 125; 19:26 track 43 8B 126; 19:39 track 44 7A 127; 19:52 track 45 8A 124; 20:05 track 46 9A 125; 20:18 track 47 8B 126; 20:31 track 48 7A 127; 20:44 track 49 8A 124; then "+ 49 more" |
| GPR-025 | DIMMED-OK (pending independent audit; checklist: DIMMED (no source data yet: drawn dimmed with a dash; no play log)) | Peak time (red): "23:00 – 03:00", "92 tracks · BPM 124–128"; pills "68 songs played", "peak 00:40" |
| GPR-026 | PENDING-AUDIT (checklist: BUILT) | Peak time rows: 23:00 Sample track 61 · Artist 1 8A 127; 23:13 track 62 9A 128; 23:26 track 63 8B 129; 23:39 track 64 7A 130; 23:52 track 65 8A 127; 00:05 track 66 9A 128; 00:18 track 67 8B 129; 00:31 track 68 7A 130; 00:44 track 69 8A 127; then "+ 59 more" |
| GPR-027 | PENDING-AUDIT (checklist: BUILT) | Right panel is 340 px: header "NOTES", the word "saved", collapse "›" |
| GPR-028 | PENDING-AUDIT (checklist: BUILT) | Panel sub "Written after the gig, kept with the profile." |
| GPR-029 | PENDING-AUDIT (checklist: BUILT) | Notes card text: "Floor full from 22:30. Slow start at the dinner. Three requests for older tracks; two were not in the library (now on the want list). First dance was a request." |
| GPR-030 | PASS (observed in scratch/check-gpr.png @ 1440x800: copy 21 Nov, 7.6 GB) | Panel facts: Want list "2 added from this gig"; Missing at the time "1 track"; Gig laptop "copy 21 Nov, 7.6 GB" |
| GPR-031 | PENDING-AUDIT (checklist: BUILT) | Button "Edit notes"; clicking it opens editing of the notes (editing state not drawn) |

### GigRules (15 rows)

| ID | Status / Evidence | Requirement |
|---|---|---|
| GRL-001 | PENDING-AUDIT (checklist: BUILT) | behind: see GVW (one-gig page, full size) |
| GRL-002 | PENDING-AUDIT (checklist: BUILT) | Scrim over the page: near-black at 62 % opacity |
| GRL-003 | PENDING-AUDIT (checklist: BUILT) | Dialog (aria-label "Track list from rules") is 640 px wide at x640 y210 |
| GRL-004 | PENDING-AUDIT (checklist: BUILT) | Header title "From rules" with sub "Evening · 19:00 – 23:00" and a close "×" (aria-label "Close") |
| GRL-005 | PENDING-AUDIT (checklist: BUILT) | Step 1, label "NAME": an empty field with the placeholder "Name the track list" |
| GRL-006 | PENDING-AUDIT (checklist: BUILT) | Step 2, label "RULE": a mono-font text box with a blue border (64 px min height) holding bpm:122-126 rating:>=3 genre:"deep house" |
| GRL-007 | PENDING-AUDIT (checklist: BUILT) | Under the rule box: "The same text as the search box. Use AND, OR, -( … ) for groups; up to 4 levels." |
| GRL-008 | PENDING-AUDIT (checklist: BUILT) | Step 3, label "CHIPS AND CANONICAL TEXT": chips "bpm 122-126", "rating ≥ 3", "genre deep house" |
| GRL-009 | PENDING-AUDIT (checklist: BUILT) | Under the chips: label "CANONICAL" and the mono text bpm:122-126 rating:>=3 genre:"deep house" |
| GRL-010 | PENDING-AUDIT (checklist: BUILT) | Step 4 reads "No problems with this rule." |
| GRL-011 | PENDING-AUDIT (checklist: BUILT) | Step 5, right of step 4: green pill "64 tracks · 4:10 match" (track count and hours) |
| GRL-012 | PENDING-AUDIT (checklist: BUILT) | Steps are numbered 1 to 5 in small blue round badges |
| GRL-013 | PENDING-AUDIT (checklist: BUILT) | Footer buttons: "Cancel", primary "Add track list" |
| GRL-014 | PENDING-AUDIT (checklist: BUILT) | Undrawn states (bad rule, empty name): field outlined, save button off, smart-playlist problem states reused, no new strings |
| GRL-015 | DIMMED-OK (pending independent audit; checklist: DIMMED (Fill and freeze not built)) | The rules are kept with the list so it can be refilled later; "Fill and freeze" makes a fixed list you can reorder (27 Nov decision; not drawn on this board) |

### GigTick (15 rows)

| ID | Status / Evidence | Requirement |
|---|---|---|
| GTK-001 | PENDING-AUDIT (checklist: BUILT) | behind: GVW (shell, tabs, title row, summary strip, energy bars, columns 1 to 3, "+ Add slot", Gig check panel are unchanged from the GigView board) |
| GTK-002 | PENDING-AUDIT (checklist: BUILT) | In the open list "Peak hour" (▾, "38 · 2:30") every track row has a tick box at its left: 16 px square, 4 px radius |
| GTK-003 | PENDING-AUDIT (checklist: BUILT) | Row 1 "Sample track 10", time 23:00, key 8A (green), BPM 124: tick box unticked |
| GTK-004 | PENDING-AUDIT (checklist: BUILT) | Row 2 "Sample track 11", 23:00, 8A, 124: ticked (blue box with ✓) and the row fill is the selected blue |
| GTK-005 | PENDING-AUDIT (checklist: BUILT) | Row 3 "Sample track 12", 23:00, 8A, 124: ticked, same look |
| GTK-006 | PENDING-AUDIT (checklist: BUILT) | Row 4 "Sample track 13", 23:00, 8A, 124: unticked |
| GTK-007 | PENDING-AUDIT (checklist: BUILT) | A right-click menu (aria-label "Ticked tracks", 230 px wide) floats beside the list |
| GTK-008 | PENDING-AUDIT (checklist: BUILT) | Menu heading "2 tracks" (the count of ticked tracks) |
| GTK-009 | PENDING-AUDIT (checklist: BUILT) | Menu item "Remove from list" (drawn highlighted) |
| GTK-010 | PENDING-AUDIT (checklist: BUILT) | Menu item "Move to another list…" |
| GTK-011 | PENDING-AUDIT (checklist: BUILT) | Menu item "Export…" |
| GTK-012 | PENDING-AUDIT (checklist: BUILT) | The menu has exactly these three items and no separators |
| GTK-013 | PENDING-AUDIT (checklist: BUILT) | Ticking is per track; right-click on ticked rows opens the menu and the action applies to all ticked tracks (no selection bar) |
| GTK-014 | PENDING-AUDIT (checklist: BUILT) | Choosing "Move to another list…" opens the list picker drawn on GMV |
| GTK-015 | PENDING-AUDIT (checklist: BUILT) | Other states still drawn: Warm-up name in rename state; Evening slot menu open (Rename; Change times…; Move left; Move right; Duplicate slot; Remove slot in red); "Late melodic" and "Closer" collapsed ▸; "+ Track list", "+ From rules", "+ Add slot" |

### GigTimes (13 rows)

| ID | Status / Evidence | Requirement |
|---|---|---|
| GTM-001 | PENDING-AUDIT (checklist: BUILT) | behind: see GVW (one-gig page, full size) |
| GTM-002 | PENDING-AUDIT (checklist: BUILT) | Scrim over the page: near-black at 62 % opacity |
| GTM-003 | PENDING-AUDIT (checklist: BUILT) | Dialog (aria-label "Change times") is 520 px wide at x700 y270 |
| GTM-004 | PENDING-AUDIT (checklist: BUILT) | Header title "Change times", sub "Evening", close "×" (aria-label "Close") |
| GTM-005 | PENDING-AUDIT (checklist: BUILT) | Slot strip (12 px): Warm-up blue and Afternoon green and Peak time red are dimmed to 50 %; Evening orange is wider (flex 4.5) with a white outline |
| GTM-006 | PENDING-AUDIT (checklist: BUILT) | Field "Starts" (140 px) holds "19:00" |
| GTM-007 | PENDING-AUDIT (checklist: BUILT) | Field "Ends" (140 px) holds "23:30" |
| GTM-008 | PENDING-AUDIT (checklist: BUILT) | Grey text "4 h 30 min" shows the new length |
| GTM-009 | PENDING-AUDIT (checklist: BUILT) | Checkbox "Move the later slots too" is ticked by default |
| GTM-010 | PENDING-AUDIT (checklist: BUILT) | Sub under the checkbox reads "Peak time: 23:30 – 03:30" |
| GTM-011 | PENDING-AUDIT (checklist: BUILT) | When the box is ticked the later slot preview moves by the same 30 minutes |
| GTM-012 | PENDING-AUDIT (checklist: BUILT) | Footer buttons: "Cancel", primary "Save times" |
| GTM-013 | PENDING-AUDIT (checklist: BUILT) | Undrawn states (bad time, overlap): field outlined, "Save times" off, no new strings |

### GigView (47 rows)

| ID | Status / Evidence | Requirement |
|---|---|---|
| GVW-001 | PENDING-AUDIT (checklist: BUILT) | Shell as on GIG-001 to GIG-003, with "Gigs" selected in the rail |
| GVW-002 | PENDING-AUDIT (checklist: BUILT) | Tab strip (40 px) starts with the tab "≡ Library", not selected |
| GVW-003 | PENDING-AUDIT (checklist: BUILT) | Second tab reads "Sample wedding and party · 6 Dec" with a "×", in the selected look |
| GVW-004 | PENDING-AUDIT (checklist: BUILT) | Third tab reads "Martin and Jenna's wedding · 22 Nov" with a "×", not selected |
| GVW-005 | PENDING-AUDIT (checklist: BUILT) | A "+" button ends the strip (aria-label "New gig") |
| GVW-006 | PENDING-AUDIT (checklist: BUILT) | Page title row (64 px): the gig name "Sample wedding and party" with a dashed underline (editable) |
| GVW-007 | PENDING-AUDIT (checklist: BUILT) | Pill "Upcoming · 6 Dec" |
| GVW-008 | PENDING-AUDIT (checklist: BUILT) | Pill "Sample venue" |
| GVW-009 | PENDING-AUDIT (checklist: BUILT) | Pill "From template: Wedding" |
| GVW-010 | PENDING-AUDIT (checklist: BUILT) | Buttons on the right in order: "Save as template", "Save gig", primary "Make gig copy" |
| GVW-011 | PENDING-AUDIT (checklist: BUILT (from real data; the night shows once slot times are set, to fix once the gig check has run)) | Summary strip block "12:00 – 03:00" with caption "the night" |
| GVW-012 | PENDING-AUDIT (checklist: BUILT (from real data; the night shows once slot times are set, to fix once the gig check has run)) | Summary strip block "15 h" with caption "four slots" |
| GVW-013 | PENDING-AUDIT (checklist: BUILT (from real data; the night shows once slot times are set, to fix once the gig check has run)) | Summary strip block "9" with caption "track lists" |
| GVW-014 | PENDING-AUDIT (checklist: BUILT (from real data; the night shows once slot times are set, to fix once the gig check has run)) | Summary strip block "212" with caption "tracks" |
| GVW-015 | PENDING-AUDIT (checklist: BUILT (from real data; the night shows once slot times are set, to fix once the gig check has run)) | Summary strip block "4" with caption "to fix" |
| GVW-016 | DIMMED-OK (pending independent audit; checklist: DIMMED (no source data yet: bars drawn at the board's heights, dimmed, with group names and times)) | Summary strip right side reads "Energy across the night, slot by slot" |
| GVW-017 | DIMMED-OK (pending independent audit; checklist: DIMMED (no source data yet: bars drawn at the board's heights, dimmed, with group names and times)) | Energy bars: four groups with flex widths 3:4:4:4 and right padding 162 px, six bars each, 34 px high area |
| GVW-018 | DIMMED-OK (pending independent audit; checklist: DIMMED (no source data yet: bars drawn at the board's heights, dimmed, with group names and times)) | Energy group "Warm-up" (blue) "12:00 – 15:00", bar heights 15, 15, 18, 18, 21, 21 |
| GVW-019 | DIMMED-OK (pending independent audit; checklist: DIMMED (no source data yet: bars drawn at the board's heights, dimmed, with group names and times)) | Energy group "Afternoon" (green) "15:00 – 19:00", bar heights 18, 18, 21, 21, 21, 24 |
| GVW-020 | DIMMED-OK (pending independent audit; checklist: DIMMED (no source data yet: bars drawn at the board's heights, dimmed, with group names and times)) | Energy group "Evening" (orange) "19:00 – 23:00", bar heights 21, 24, 24, 27, 27, 30 |
| GVW-021 | DIMMED-OK (pending independent audit; checklist: DIMMED (no source data yet: bars drawn at the board's heights, dimmed, with group names and times)) | Energy group "Peak time" (red) "23:00 – 03:00", bar heights 30, 30, 33, 33, 33, 27 |
| GVW-022 | PENDING-AUDIT (checklist: BUILT) | Each slot column has a 3 px coloured top border and a header with drag handle "⋮⋮" (title "Drag to reorder"), the slot name, and a "⋯" button (aria-label "Slot menu") |
| GVW-023 | PENDING-AUDIT (checklist: BUILT) | Each slot header second line: time range with a dashed underline (editable) on the left, "N tracks · BPM a–b" on the right |
| GVW-024 | PENDING-AUDIT (checklist: BUILT) | Warm-up column (blue, width flex 3): name field is in rename state: blue border and glow, caret after "Warm-up" |
| GVW-025 | PENDING-AUDIT (checklist: BUILT) | Warm-up column: "12:00 – 15:00", "42 tracks · BPM 118–122" |
| GVW-026 | PENDING-AUDIT (checklist: BUILT) | Warm-up lists, collapsed ▸: "Doors and arrivals" "24 · 1:40"; "Lunch background" "18 · 1:10" |
| GVW-027 | PENDING-AUDIT (checklist: BUILT) | Warm-up column ends with two dashed buttons "+ Track list" and "+ From rules" (the second in accent text colour) |
| GVW-028 | PENDING-AUDIT (checklist: BUILT) | Afternoon column (green, flex 4): "15:00 – 19:00", "30 tracks · BPM 120–124" |
| GVW-029 | PENDING-AUDIT (checklist: BUILT) | Afternoon lists ▸: "Dinner quiet" "30 · 2:00"; "Speeches and toasts" "12 · 0:40"; then "+ Track list", "+ From rules" |
| GVW-030 | PENDING-AUDIT (checklist: BUILT) | Evening column (orange, flex 4): "19:00 – 23:00", "48 tracks · BPM 122–126" |
| GVW-031 | PENDING-AUDIT (checklist: BUILT) | Evening slot menu is open: 200 px wide, right-aligned under the header, items in order Rename; Change times…; Move left; Move right; Duplicate slot; Remove slot (red); no separators |
| GVW-032 | PENDING-AUDIT (checklist: BUILT) | Evening lists ▸: "Party opener" "28 · 1:50"; "First dance set" "20 · 1:20"; "Floor fillers" "30 · 1:40"; then "+ Track list", "+ From rules" |
| GVW-033 | PENDING-AUDIT (checklist: BUILT) | Peak time column (red, flex 4): "23:00 – 03:00", "92 tracks · BPM 124–128" |
| GVW-034 | PENDING-AUDIT (checklist: BUILT) | Peak time list "Peak hour" is open ▾ with "38 · 2:30"; its rows are Sample track 10, 11, 12, 13, each time "23:00", key "8A" (green), BPM "124" |
| GVW-035 | PENDING-AUDIT (checklist: BUILT) | Peak time collapsed lists ▸: "Late melodic" "34 · 2:10"; "Closer" "20 · 0:30"; then "+ Track list", "+ From rules" |
| GVW-036 | PENDING-AUDIT (checklist: BUILT) | A dashed 150 px block "+ Add slot" (accent text) to the right of the columns |
| GVW-037 | PENDING-AUDIT (checklist: BUILT) | Slot header is the editable column header: renaming, times and menu all live on the header (slot name and times have dashed underlines) |
| GVW-038 | PENDING-AUDIT (checklist: BUILT) | Right panel is 340 px: header "GIG CHECK", amber pill "4 to fix", collapse button "›" |
| GVW-039 | PENDING-AUDIT (checklist: BUILT) | Gig check row (green ✓): "All 212 files found" |
| GVW-040 | PENDING-AUDIT (checklist: PASS-on-fixture (real check from library data, test CRATE_SHOT_FIXTURE=1; the board's numbers are sample data, a list is checked against its slot's length so the minutes differ; with no data the row is dimmed "not checked yet"; gigs::tests_more_checks)) | Gig check row (amber !): "4 tracks unanalysed", sub "BPM, key and grid missing", button "Fix" |
| GVW-041 | PENDING-AUDIT (checklist: PASS-on-fixture (real check from library data, test CRATE_SHOT_FIXTURE=1; the board's numbers are sample data, a list is checked against its slot's length so the minutes differ; with no data the row is dimmed "not checked yet"; gigs::tests_more_checks)) | Gig check row (amber !): "List "Closer" is short", sub "20 of 30 minutes", button "Fix" |
| GVW-042 | PENDING-AUDIT (checklist: PASS-on-fixture (real check from library data, test CRATE_SHOT_FIXTURE=1; the board's numbers are sample data, a list is checked against its slot's length so the minutes differ; with no data the row is dimmed "not checked yet"; gigs::tests_more_checks)) | Gig check row (amber !): "Key clash at Evening to Peak time", sub "8A into 3B", button "Fix" |
| GVW-043 | PENDING-AUDIT (checklist: BUILT) | Gig check row (amber !): "3 tracks without cues", sub "Peak hour", button "Fix" |
| GVW-044 | PENDING-AUDIT (checklist: BUILT) | Gig check row (green ✓): "No duplicates across lists" |
| GVW-045 | PENDING-AUDIT (checklist: PASS-on-fixture (real check from library data, test CRATE_SHOT_FIXTURE=1; the board's numbers are sample data, a list is checked against its slot's length so the minutes differ; with no data the row is dimmed "not checked yet"; gigs::tests_more_checks)) | Gig check row (green ✓): "Stems ready for 52 tracks" |
| GVW-046 | DIMMED-OK (pending independent audit; checklist: DIMMED (no source data yet: drawn dimmed in the board's wording, dash for the count; hook in HOOKS.md)) | Divider, then section "Gig library copy": "All track lists, frozen for the gig laptop."; Tracks "212 + 40 spares · 7.9 GB"; Send to "Gig laptop over your network" |
| GVW-047 | PENDING-AUDIT (checklist: BUILT) | Clicking "Fix" on a row fixes or opens the fix for that problem (behaviour implied by the button; the row is not drawn clicked) |

### Gigs (40 rows)

| ID | Status / Evidence | Requirement |
|---|---|---|
| GIG-001 | PENDING-AUDIT (checklist: BUILT) | Top bar is 40 px: dashed 14 px mark placeholder, the word "Crate" (Helvetica Neue Light 16 px); right side: red pill "Harvesta live · heavy jobs paused", buttons "This laptop · C:\CrateLibrary" and "Open Harvesta" |
| GIG-002 | PENDING-AUDIT (checklist: BUILT) | Rail is 80 px wide, in order: ⌂ Home, ♪ Library, ⇩ Import, ⌕ Get music, ⚡ Organise, ▶ Gigs, ⇪ Export, ⚙ Prefs; "Edit · View" at the bottom; "Gigs" is the selected item |
| GIG-003 | PENDING-AUDIT (checklist: BUILT) | Footer is 36 px: green dot "Import done: 3,311 of 3,311 tracks, 0 skipped, 14 marked unverified"; "Backup made before import · 27 Nov 13:02"; right side "Pre-listen · nothing playing · Headphones (cue)" |
| GIG-004 | PENDING-AUDIT (checklist: BUILT (tree filters the cards; groups = templates the gigs were made from)) | Left tree is 240 px wide; first row "All gigs" with count 16, selected |
| GIG-005 | PENDING-AUDIT (checklist: BUILT (tree filters the cards; groups = templates the gigs were made from)) | Left tree row "Upcoming" with count 2 |
| GIG-006 | PENDING-AUDIT (checklist: BUILT (tree filters the cards; groups = templates the gigs were made from)) | Left tree row "Past" with count 13 |
| GIG-007 | PENDING-AUDIT (checklist: BUILT (tree filters the cards; groups = templates the gigs were made from)) | Left tree row "Drafts" with count 1 |
| GIG-008 | PENDING-AUDIT (checklist: BUILT (tree filters the cards; groups = templates the gigs were made from)) | Left tree row "Templates" with count 4 |
| GIG-009 | PENDING-AUDIT (checklist: BUILT (tree filters the cards; groups = templates the gigs were made from)) | Left tree heading "GROUPS" |
| GIG-010 | PENDING-AUDIT (checklist: BUILT (tree filters the cards; groups = templates the gigs were made from)) | Group row "Weddings" 6 |
| GIG-011 | PENDING-AUDIT (checklist: BUILT (tree filters the cards; groups = templates the gigs were made from)) | Group row "Club nights" 7 |
| GIG-012 | PENDING-AUDIT (checklist: BUILT (tree filters the cards; groups = templates the gigs were made from)) | Group row "Private parties" 3 |
| GIG-013 | PENDING-AUDIT (checklist: BUILT) | Tab strip (40 px) starts with the tab "≡ Library" in the selected look |
| GIG-014 | PENDING-AUDIT (checklist: BUILT) | Second tab reads "Sample wedding and party · 6 Dec" with a "×", not selected |
| GIG-015 | PENDING-AUDIT (checklist: BUILT) | Third tab reads "Martin and Jenna's wedding · 22 Nov" with a "×", not selected |
| GIG-016 | PENDING-AUDIT (checklist: BUILT) | A "+" button ends the strip (aria-label "New gig") |
| GIG-017 | PENDING-AUDIT (checklist: BUILT) | Page title row (64 px) shows the title "Gigs" and the sub "Your library of gigs and templates" |
| GIG-018 | PENDING-AUDIT (checklist: BUILT) | Switch with "Cards" (on) and "List"; List view is not drawn |
| GIG-019 | PENDING-AUDIT (checklist: BUILT) | Button "New from template" on the right |
| GIG-020 | PENDING-AUDIT (checklist: BUILT) | Primary button "+ New gig" on the right |
| GIG-021 | PENDING-AUDIT (checklist: BUILT) | Section label "UPCOMING" over a 4-column card grid with 16 px gap |
| GIG-022 | PENDING-AUDIT (checklist: BUILT (pill from the real Gig check)) | Upcoming card 1: top strip of slot colours (8 px; blue #4C9AFF, green #5CC98A, orange #E3A24A, red #F28B82, flex 3/4/4/4), name "Sample wedding and party", "6 Dec · Sample venue", grey line "From Wedding · 15 h · 4 slots · 212 tracks", amber pill "4 to fix", button "Open" |
| GIG-023 | PENDING-AUDIT (checklist: BUILT (pill from the real Gig check)) | Upcoming card 2: name "Club night", "13 Dec · Sample club", grey line "From Club night · 6 h · 2 slots · 88 tracks", green pill "ready", button "Open" |
| GIG-024 | PENDING-AUDIT (checklist: BUILT) | Upcoming card 3 is a dashed card "+ New gig", centred, muted |
| GIG-025 | PENDING-AUDIT (checklist: BUILT) | Section label "PAST, WITH EVERY SONG THAT PLAYED" |
| GIG-026 | DIMMED-OK (pending independent audit; checklist: DIMMED (no source data yet: drawn dimmed in the board's wording, dash for the count; hook in HOOKS.md)) | Past card 1: "Martin and Jenna's wedding", "22 Nov · Sample venue", "From Wedding · 14 h · 4 slots", green pill "187 songs played", "Open"; drawn selected with a blue 2 px outline |
| GIG-027 | DIMMED-OK (pending independent audit; checklist: DIMMED (no source data yet: drawn dimmed in the board's wording, dash for the count; hook in HOOKS.md)) | Past card 2: "Sample venue night", "8 Nov · Sample venue", "From Club night · 5 h · 2 slots", green pill "96 songs played", "Open" |
| GIG-028 | DIMMED-OK (pending independent audit; checklist: DIMMED (no source data yet: drawn dimmed in the board's wording, dash for the count; hook in HOOKS.md)) | Past card 3: "Birthday, Sample hall", "25 Oct · Sample hall", "From Birthday · 6 h · 3 slots", green pill "112 songs played", "Open" |
| GIG-029 | DIMMED-OK (pending independent audit; checklist: DIMMED (no source data yet: drawn dimmed in the board's wording, dash for the count; hook in HOOKS.md)) | Past card 4: "Garden party", "11 Oct · Sample garden", "From Blank · 4 h · 1 slot", green pill "60 songs played", "Open" |
| GIG-030 | PENDING-AUDIT (checklist: BUILT) | Section label "TEMPLATES"; template cards have dashed borders |
| GIG-031 | PENDING-AUDIT (checklist: BUILT) | Template "Wedding": slot chips (grey) Warm-up, Afternoon, Evening, Peak time; grey line "4 slots · 15 h · used 6 times"; primary small "Use template" and small "Edit" |
| GIG-032 | PENDING-AUDIT (checklist: BUILT) | Template "Club night": chips Opening, Main, Closing; "3 slots · 6 h · used 7 times"; "Use template", "Edit" |
| GIG-033 | PENDING-AUDIT (checklist: BUILT) | Template "Birthday": chips Arrival, Party, Late; "3 slots · 6 h · used 3 times"; "Use template", "Edit" |
| GIG-034 | PENDING-AUDIT (checklist: BUILT) | Template "Blank" is listed: chip "One slot"; "start from nothing"; "Use template", "Edit" |
| GIG-035 | PENDING-AUDIT (checklist: BUILT) | Right panel is 340 px: header label "SELECTED GIG", the word "past", collapse button "›" (title "Collapse panel (Ctrl+B)") |
| GIG-036 | PENDING-AUDIT (checklist: BUILT) | Panel shows the name "Martin and Jenna's wedding" and a 10 px slot colour strip |
| GIG-037 | DIMMED-OK (pending independent audit; checklist: DIMMED (no source data yet: drawn dimmed in the board's wording, dash for the count; hook in HOOKS.md)) | Panel facts: Date 22 Nov; Venue Sample venue; From template Wedding; Played "187 songs in 14 h"; Busiest slot "Peak time, 71 songs"; Most played key 8A |
| GIG-038 | PENDING-AUDIT (checklist: BUILT) | Panel buttons: primary "Open the gig profile", then "Use as basis for a new gig", then "Save as template" |
| GIG-039 | PENDING-AUDIT (checklist: BUILT) | The panel content follows the selected past card (one card is drawn selected) |
| GIG-040 | PENDING-AUDIT (checklist: BUILT) | Clicking "›" collapses the panel and it can be reopened (right panel collapses on every screen of the curated shell) |

### Import (82 rows)

| ID | Status / Evidence | Requirement |
|---|---|---|
| IMP-001 | PENDING-AUDIT (checklist: BUILT) | Top bar is 40 px high: a 14 px dashed square mark placeholder, then the word "Crate" in thin Helvetica Neue 16 px |
| IMP-002 | PENDING-AUDIT (checklist: BUILT) | Top bar right side, in order: a red pill with a red dot reading "Harvesta live · heavy jobs paused"; small button "This laptop · C:\CrateLibrary"; small button "Open Harvesta" |
| IMP-003 | PENDING-AUDIT (checklist: BUILT) | Rail is 80 px wide with tiles 66 x 58, icon above label, in this order: ⌂ "Home", ♪ "Library", ⇩ "Import", ⌕ "Get music", ⚡ "Organise", ▶ "Gigs", ⇪ "Export", ⚙ "Prefs" |
| IMP-004 | PENDING-AUDIT (checklist: BUILT) | The "Import" rail tile is selected (blue-grey fill, white text); the others have grey text and no fill |
| IMP-005 | PENDING-AUDIT (checklist: BUILT) | Rail bottom shows "Edit · View" in small grey text |
| IMP-006 | PENDING-AUDIT (checklist: BUILT) | Footer is 36 px high: a green dot and "Import done: 3,311 of 3,311 tracks, 0 skipped, 14 marked unverified"; then grey "Backup made before import · 27 Nov 13:02"; right-aligned grey "Pre-listen · nothing playing · Headphones (cue)" |
| IMP-007 | PENDING-AUDIT (checklist: BUILT) | Title "Import"; sub "Bring in a stick or another DJ app: cues, loops, grids, playlists and settings. The source is never changed." |
| IMP-008 | PENDING-AUDIT (checklist: BUILT) | Right buttons "Choose a file or folder…" and "Look again" |
| IMP-009 | PENDING-AUDIT (checklist: BUILT) | Four step cards side by side in equal columns, labelled "1. Source", "2. What", "3. How", "4. If a track is already in Crate" |
| IMP-010 | PENDING-AUDIT (checklist: BUILT) | Under the cards: sub "First time with Crate? The setup guide finds your music folders." with a blue link "Open the setup guide" |
| IMP-011 | PENDING-AUDIT (checklist: BUILT) | Label "1. Source"; sub "Plugged-in sticks and installed apps are found for you. Pick one." |
| IMP-012 | PENDING-AUDIT (checklist: BUILT) | Seven radio rows each with a round tick, title, sub line and badge; the selected row has a blue outline, blue-grey fill and ✓ |
| IMP-013 | PENDING-AUDIT (checklist: BUILT) | Row 1 "rekordbox / Pioneer CDJ USB", sub "E:\ Gig stick (exFAT)", green badge "plugged in"; selected by default |
| IMP-014 | PENDING-AUDIT (checklist: BUILT) | Row 2 "rekordbox on this computer", sub "its library on C:\", badge "installed" |
| IMP-015 | PENDING-AUDIT (checklist: BUILT) | Row 3 "Serato", sub "crates and library on C:\", badge "installed" |
| IMP-016 | PENDING-AUDIT (checklist: BUILT) | Row 4 "Traktor", sub "collection on C:\", badge "installed" |
| IMP-017 | PENDING-AUDIT (checklist: BUILT) | Row 5 "VirtualDJ", sub "database and playlists on C:\", badge "installed" |
| IMP-018 | PENDING-AUDIT (checklist: BUILT) | Row 6 "Mixxx", sub "library and playlists on C:\", badge "installed" |
| IMP-019 | PENDING-AUDIT (checklist: BUILT) | Row 7 "Something else…", sub "a file or folder: M3U, text list, XML, Engine DJ", badge "choose" |
| IMP-020 | PENDING-AUDIT (checklist: BUILT) | Picking a source resets every choice to its defaults and re-fills cards 2 to 4 and the side panel |
| IMP-021 | PENDING-AUDIT (checklist: BUILT) | Green note with 🔒: bold "Read only." then "Crate only reads. Nothing on the stick or in {source name} is changed." where {source name} is "rekordbox / Pioneer CDJ USB", "rekordbox", "Serato", "Traktor", "VirtualDJ", "Mixxx" or "the file" for the picked source |
| IMP-022 | PENDING-AUDIT (checklist: BUILT) | Label "2. What"; sub "Everything, or only the playlists and crates you tick. Folders keep their layout." |
| IMP-023 | PENDING-AUDIT (checklist: BUILT) | Tick row "Everything in {source name}" with right text "{total} tracks"; ticked by default; clicking toggles it |
| IMP-024 | PENDING-AUDIT (checklist: BUILT) | Unticking "Everything" clears every list tick |
| IMP-025 | PENDING-AUDIT (checklist: BUILT (readers: src/vdj_import.rs, src/rb_usb.rs, src/rb_db.rs, other_import.rs; read only)) | List label per source: USB "Playlists on the stick"; rekordbox "Playlists and folders"; Serato "Crates"; Traktor "Playlists and folders"; VirtualDJ "Playlists and folders"; Mixxx "Crates and playlists"; Other "Lists in the file" |
| IMP-026 | PENDING-AUDIT (checklist: BUILT) | List rows (34 px: tick box, name, count); while "Everything" is ticked all rows are ticked |
| IMP-027 | PENDING-AUDIT (checklist: BUILT) | Clicking a list row unticks "Everything" and leaves only that row ticked; further clicks toggle each row |
| IMP-028 | PENDING-AUDIT (checklist: BUILT (readers: src/vdj_import.rs, src/rb_usb.rs, src/rb_db.rs, other_import.rs; read only)) | USB lists: Doors and arrivals 112, Dinner quiet 96, Party opener 140, First dance set 88, Floor fillers 210, Peak hour 260, Closer 44, Warm-up 254 |
| IMP-029 | PENDING-AUDIT (checklist: BUILT (readers: src/vdj_import.rs, src/rb_usb.rs, src/rb_db.rs, other_import.rs; read only)) | rekordbox lists: Warm-up 320, Peak 540, Weddings 288, Radio 150, Archive 1,980 |
| IMP-030 | PENDING-AUDIT (checklist: BUILT) | Serato lists: Warm-up 342, Peak 410, Open format 520, Weddings 238, Hip hop 1,016 |
| IMP-031 | PENDING-AUDIT (checklist: BUILT) | Traktor lists: Club nights 380, Residency 296, Warm-up 210, Radio 124, Archive 1,402 |
| IMP-032 | PENDING-AUDIT (checklist: BUILT (readers: src/vdj_import.rs, src/rb_usb.rs, src/rb_db.rs, other_import.rs; read only)) | VirtualDJ lists: Favourites 188, Latin 412, Disco 276, Requests 94 |
| IMP-033 | PENDING-AUDIT (checklist: BUILT) | Mixxx lists: Hot 160, Chill 140, Last gig 72 |
| IMP-034 | PENDING-AUDIT (checklist: BUILT) | Other list: gig-list.m3u8 64 |
| IMP-035 | PENDING-AUDIT (checklist: BUILT) | Label "Configuration"; sub "The look and feel you set up in {source name}." |
| IMP-036 | PENDING-AUDIT (checklist: BUILT) | Configuration tick rows: ticked "Cue colours and names"; ticked "Key display (Camelot / Open Key / classic)"; ticked "Grid and quantise defaults"; unticked "Controller mappings (saved as a note)" |
| IMP-037 | PENDING-AUDIT (checklist: BUILT) | Label "3. How"; sub "Where the music files end up." |
| IMP-038 | PENDING-AUDIT (checklist: BUILT) | Radio "Copy the music files into the Crate library" with sub "a safe copy; the originals stay where they are"; selected by default |
| IMP-039 | PENDING-AUDIT (checklist: BUILT) | Radio "Use the files where they are" with sub "library data only, no copying" |
| IMP-040 | PENDING-AUDIT (checklist: BUILT (readers: src/vdj_import.rs, src/rb_usb.rs, src/rb_db.rs, other_import.rs; read only)) | Amber note ⓘ, shown only for the USB source when "Use the files where they are" is picked: bold "The stick will not be there at the gig." then "Tracks used in place stop working when it is unplugged. Copy them to keep them." |
| IMP-041 | PENDING-AUDIT (checklist: BUILT) | After a divider, tick rows: ticked "Bring cues, loops, grids, colours and ratings"; ticked "Bring playlists and folders"; ticked "Correct MP3 cue times (other apps count a few ms differently)"; unticked "Bring play counts and history" |
| IMP-042 | PENDING-AUDIT (checklist: BUILT) | Box labelled "How it reads {source name}" with text per source, then always "If {source name} is open, Crate reads a copy, so it is not disturbed." |
| IMP-043 | PENDING-AUDIT (checklist: BUILT (readers: src/vdj_import.rs, src/rb_usb.rs, src/rb_db.rs, other_import.rs; read only)) | USB text: "Reads the stick's export: tracks, cues, loops, grids, playlists and folders." |
| IMP-044 | PENDING-AUDIT (checklist: BUILT (readers: src/vdj_import.rs, src/rb_usb.rs, src/rb_db.rs, other_import.rs; read only)) | rekordbox text: "Reads the rekordbox library: tracks, cues, loops, grids, playlists and folders." |
| IMP-045 | PENDING-AUDIT (checklist: BUILT) | Serato text: "Reads the crates and library. Cues and loops stored inside the audio files are read from the files." |
| IMP-046 | PENDING-AUDIT (checklist: BUILT) | Traktor text: "Reads the collection file: tracks, cues, loops, grids, playlists and folders." |
| IMP-047 | PENDING-AUDIT (checklist: BUILT (readers: src/vdj_import.rs, src/rb_usb.rs, src/rb_db.rs, other_import.rs; read only)) | VirtualDJ text: "Reads the database and playlists: tracks, cues, loops, grids." |
| IMP-048 | PENDING-AUDIT (checklist: BUILT) | Mixxx text: "Reads the library and playlists: tracks, cues, loops, grids, crates." |
| IMP-049 | PENDING-AUDIT (checklist: BUILT) | Other text: "Reads whatever the file holds: track lists, and cues, loops and grids when it has them." |
| IMP-050 | PENDING-AUDIT (checklist: BUILT) | Label "4. If a track is already in Crate"; sub "Matched by file, then by title and length." |
| IMP-051 | PENDING-AUDIT (checklist: BUILT) | Group "Which music file to keep" with radios: "Keep the better quality" / "format, then bitrate and sample rate" (default); "Keep the one in Crate" / "the new file is not copied"; "Keep both files" / "both stay in the library" |
| IMP-052 | PENDING-AUDIT (checklist: BUILT) | Two grey paragraphs: "Better quality is judged by format first (lossless over lossy), then bitrate and sample rate. A bigger file is not always the better one." and "The other file stays where it is; Crate never deletes music." |
| IMP-053 | PENDING-AUDIT (checklist: BUILT) | Group "Cues and loops": "Keep mine" / "theirs are left out"; "Use theirs" / "mine are replaced, kept in History"; "Keep both" / "theirs go in a second set named “From {source name}”" (default Keep both) |
| IMP-054 | PENDING-AUDIT (checklist: BUILT) | Group "Beat grids": "Keep mine" / "theirs are left out" (default); "Use theirs" / "mine are replaced, kept in History"; "Ask me for each track" / "a list opens before anything is written" |
| IMP-055 | PENDING-AUDIT (checklist: BUILT) | Group "Ratings, colours, comments": "Fill the gaps only" / "only empty fields get theirs" (default); "Use theirs" / "overwrite" |
| IMP-056 | PENDING-AUDIT (checklist: BUILT) | Group "Playlists with the same name": "Merge into mine" / "tracks are added, none removed" (default); "Keep both" / "theirs get “(from {source name})”"; "Skip theirs" / "nothing is added" |
| IMP-057 | PENDING-AUDIT (checklist: BUILT) | Header label "Check before import" and button "›" (accessible name "Collapse panel", tooltip "Collapse panel (Ctrl+B)") |
| IMP-058 | PENDING-AUDIT (checklist: BUILT) | Line "{total} tracks · nothing has been written yet" |
| IMP-059 | PENDING-AUDIT (checklist: BUILT) | Facts: Source "{source name}" (USB adds " · E:\"); What "everything · {n} lists" or "{k} of {n} lists"; New to Crate 62% of the total "tracks"; Already in Crate 38% of the total "tracks" |
| IMP-060 | PENDING-AUDIT (checklist: BUILT) | Fact Music files "copied · {GB} GB" (total x 0.0064) or "used in place · library data only" |
| IMP-061 | PENDING-AUDIT (checklist: BUILT) | Fact Time "about {m} min" (copy: total / 60, in place: total / 900, minimum 1) |
| IMP-062 | PENDING-AUDIT (checklist: BUILT) | Green pill "🔒 read only" |
| IMP-063 | PENDING-AUDIT (checklist: BUILT) | Card "Conflicts and how they resolve" with four rows with an amber ● |
| IMP-064 | PENDING-AUDIT (checklist: BUILT) | Conflict row "{n} tracks have a different music file" with result "keep the better", "keep mine" or "keep both" following the card 4 choice |
| IMP-065 | PENDING-AUDIT (checklist: BUILT) | Conflict row "{n} tracks have different cues" with result "keep mine", "use theirs" or "keep both" |
| IMP-066 | PENDING-AUDIT (checklist: BUILT) | Conflict row "{n} tracks have a different beat grid" with result "keep mine", "use theirs" or "you decide" |
| IMP-067 | PENDING-AUDIT (checklist: BUILT) | Conflict row "{n} playlists share a name" with result "merge", "keep both" or "skip" |
| IMP-068 | PENDING-AUDIT (checklist: BUILT) | Conflict counts: files 18% of "already", cues 31%, grids 12%, playlists the smaller of 2 and the lists picked; results change live with the card 4 choices |
| IMP-069 | PENDING-AUDIT (checklist: BUILT (readers: src/vdj_import.rs, src/rb_usb.rs, src/rb_db.rs, other_import.rs; read only)) | Blue link "Review the conflicts one by one…" |
| IMP-070 | PENDING-AUDIT (checklist: BUILT) | Card "Won't come in from {source name}" with rows ✕ in amber, item and a small reason on the right |
| IMP-071 | PENDING-AUDIT (checklist: BUILT (readers: src/vdj_import.rs, src/rb_usb.rs, src/rb_db.rs, other_import.rs; read only)) | USB rows: "Phrase analysis" / "Crate analyses again"; "Sampler banks" / "not read"; "Hot-cue colour names" / "nearest Crate colour" |
| IMP-072 | PENDING-AUDIT (checklist: BUILT (readers: src/vdj_import.rs, src/rb_usb.rs, src/rb_db.rs, other_import.rs; read only)) | rekordbox rows: "Phrase analysis" / "Crate analyses again"; "Sampler banks" / "not read"; "Cloud library links" / "not read" |
| IMP-073 | PENDING-AUDIT (checklist: BUILT (readers: src/vdj_import.rs, src/rb_usb.rs, src/rb_db.rs, other_import.rs; read only)) | Serato rows: "Sample banks" / "not read"; "Flips" / "not read"; "Beat-grid lock flags" / "nearest Crate setting" |
| IMP-074 | PENDING-AUDIT (checklist: BUILT (readers: src/vdj_import.rs, src/rb_usb.rs, src/rb_db.rs, other_import.rs; read only)) | Traktor rows: "Remix sets" / "not read"; "Stem files made by Traktor" / "listed, not imported"; "Cue types with no Crate match" / "become plain cues" |
| IMP-075 | PENDING-AUDIT (checklist: BUILT (readers: src/vdj_import.rs, src/rb_usb.rs, src/rb_db.rs, other_import.rs; read only)) | VirtualDJ rows: "Sampler banks" / "not read"; "Video settings" / "not read"; "Automix rules" / "not read" |
| IMP-076 | PENDING-AUDIT (checklist: BUILT (readers: src/vdj_import.rs, src/rb_usb.rs, src/rb_db.rs, other_import.rs; read only)) | Mixxx rows: "Effect chains" / "not read"; "Controller scripts" / "not read"; "Skin settings" / "not read" |
| IMP-077 | PENDING-AUDIT (checklist: BUILT (readers: src/vdj_import.rs, src/rb_usb.rs, src/rb_db.rs, other_import.rs; read only)) | Other rows: "Anything the file does not hold" / "nothing to read"; "Unknown fields" / "skipped, listed in the log" |
| IMP-078 | PENDING-AUDIT (checklist: BUILT) | Every source ends with the row "Controller mappings" / "saved as a note" |
| IMP-079 | PENDING-AUDIT (checklist: BUILT) | Primary button "Import" 36 px high at the bottom |
| IMP-080 | PENDING-AUDIT (checklist: BUILT) | Red button "Cancel" (tooltip "Clears every choice back to the defaults"); clicking it resets all choices to the defaults |
| IMP-081 | PENDING-AUDIT (checklist: BUILT) | Sub text "Cancel clears every choice back to the defaults" |
| IMP-082 | PENDING-AUDIT (checklist: BUILT (readers: src/vdj_import.rs, src/rb_usb.rs, src/rb_db.rs, other_import.rs; read only)) | Source USB first; Everything ticked; music files copied; Keep file "better"; Cues "both"; Grids "mine"; Ratings "gaps"; Playlists "merge" |

### ImportSetup (33 rows)

| ID | Status / Evidence | Requirement |
|---|---|---|
| IS5-001 | PENDING-AUDIT (checklist: BUILT) | Top bar, 40 px: dashed 14 px square placeholder, then the word "Crate" in Helvetica Light 16 px |
| IS5-002 | PENDING-AUDIT (checklist: BUILT) | Top bar right side, in order: red pill with dot "Harvesta live · heavy jobs paused"; small button "This laptop · C:\CrateLibrary"; small button "Open Harvesta" |
| IS5-003 | PENDING-AUDIT (checklist: BUILT) | Left rail, 80 px, items in order: Home, Library, Import, Get music, Organise, Gigs, Export, Prefs; "Edit · View" at the bottom; "Import" shown selected (selected background, white text), the rest muted |
| IS5-004 | PENDING-AUDIT (checklist: BUILT) | Footer, 36 px: green dot + "Import done: 3,311 of 3,311 tracks, 0 skipped, 14 marked unverified"; "Backup made before import · 27 Nov 13:02"; right-aligned "Pre-listen · nothing playing · Headphones (cue)" |
| IS5-005 | PENDING-AUDIT (checklist: BUILT) | Page title bar 64 px: title "Import" (20 px) |
| IS5-006 | PENDING-AUDIT (checklist: BUILT) | Subtitle reads exactly "Setup guide · step 5 of 7: check the plan" |
| IS5-007 | PENDING-AUDIT (checklist: BUILT) | Right of the title bar: button "Back" |
| IS5-008 | PENDING-AUDIT (checklist: BUILT) | Right of the title bar: primary (blue) button "Start copying" |
| IS5-009 | PENDING-AUDIT (checklist: BUILT) | Left column 300 px, label "Steps", seven rows 40 px each with a 22 px round number badge, in order: 1 Where is your music now?; 2 What Crate found; 3 Where the library lives; 4 How the folders look; 5 Check the plan; 6 Copying and checking; 7 Keep your other DJ apps working |
| IS5-010 | PENDING-AUDIT (checklist: BUILT) | Step 1 "Where is your music now?" is done: green-dark badge with ✓, muted text |
| IS5-011 | PENDING-AUDIT (checklist: BUILT) | Step 2 "What Crate found" is done: green-dark badge with ✓, muted text |
| IS5-012 | PENDING-AUDIT (checklist: BUILT) | Step 3 "Where the library lives" is done: green-dark badge with ✓, muted text |
| IS5-013 | PENDING-AUDIT (checklist: BUILT) | Step 4 "How the folders look" is done: green-dark badge with ✓, muted text |
| IS5-014 | PENDING-AUDIT (checklist: BUILT) | Step 5 "Check the plan" is current: selected row background, white text, blue-fill badge with the number |
| IS5-015 | PENDING-AUDIT (checklist: BUILT) | Step 6 "Copying and checking" is not reached: grey badge with the number, muted text |
| IS5-016 | PENDING-AUDIT (checklist: BUILT) | Step 7 "Keep your other DJ apps working" is not reached: grey badge with the number, muted text |
| IS5-017 | PENDING-AUDIT (checklist: BUILT) | Grey line under the rows: "Nothing is moved until step 6." |
| IS5-018 | PENDING-AUDIT (checklist: BUILT) | Heading "Check the plan" |
| IS5-019 | PENDING-AUDIT (checklist: BUILT) | Sub text "This is exactly what will happen. Nothing runs until you press Start." |
| IS5-020 | PENDING-AUDIT (checklist: BUILT (long paths end in an ellipsis with the full path in the tooltip; test is5_020_a_long_path_ends_in_an_ellipsis_and_a_short_one_is_whole)) | Plan table in a card; columns From (wide), To (wide), Note (240 px) |
| IS5-021 | PENDING-AUDIT (checklist: BUILT) | Plan row: From "D:\Music\Deep\Sample track 01.mp3" · To "C:\CrateLibrary\Music\Artist 01\Sample track 01.mp3" · Note "copy" |
| IS5-022 | PENDING-AUDIT (checklist: BUILT) | Plan row: From "E:\Sets\Sample track 02.flac" · To "C:\CrateLibrary\Music\Artist 02\Sample track 02.flac" · Note "copy" |
| IS5-023 | DIMMED-OK (pending independent audit; checklist: DIMMED (duplicates are not detected in the plan)) | Plan row: From "E:\Sample track 02.mp3" · To "(same song as the FLAC)" · Note "duplicate, copied once" (amber text) |
| IS5-024 | PENDING-AUDIT (checklist: BUILT) | Plan row: From "OneDrive\Tunes\Sample track 09.mp3" · To "C:\CrateLibrary\Music\Artist 09\Sample track 09.mp3" · Note "online-only, download first" (amber text) |
| IS5-025 | PENDING-AUDIT (checklist: BUILT) | Plan row: From "F:\Gig stick\Sample track 13.aiff" · To "C:\CrateLibrary\Music\Artist 13\Sample track 13.aiff" · Note "copy" |
| IS5-026 | PENDING-AUDIT (checklist: BUILT) | Progress card below the table, title "Copying and checking", right-aligned grey "1,284 of 3,311 tracks · 38.2 of 98.4 GB · about 58 min left" |
| IS5-027 | PENDING-AUDIT (checklist: BUILT) | Progress bar at 39% |
| IS5-028 | PENDING-AUDIT (checklist: BUILT) | Green pill "1,284 verified identical"; plain pill "0 failed"; amber pill "Waiting for USB "Gig stick" (unplugged)" |
| IS5-029 | PENDING-AUDIT (checklist: BUILT) | Small buttons right of the pills: "Pause" and "Show log" |
| IS5-030 | PENDING-AUDIT (checklist: BUILT) | Grey line: "Runs in the background. It pauses on its own while Harvesta is playing, and carries on after a restart or an unplugged drive." |
| IS5-031 | PENDING-AUDIT (checklist: BUILT) | Right panel "Plan summary", 340 px, header label "Plan summary" and a small collapse button "›" (tooltip "Collapse panel (Ctrl+B)"); clicking it collapses the panel |
| IS5-032 | DIMMED-OK (pending independent audit; checklist: DIMMED (duplicates are not detected in the plan)) | Plan summary list, label column muted 110 px, rows in order: Tracks "3,311 · 98.4 GB to copy"; Free after "312 GB"; Duplicates "27 copied once"; Time "about 1 h 40 min"; Online-only "412 files in OneDrive, about 3.1 GB"; Library "C:\CrateLibrary"; Folder layout "Artist, then file" |
| IS5-033 | PENDING-AUDIT (checklist: BUILT) | Plan summary card, muted text: "Traktor and rekordbox still point at the old locations. Crate writes an updated collection file for each one in step 7 and never edits their own files." |

### ImportSetup1 (27 rows)

| ID | Status / Evidence | Requirement |
|---|---|---|
| IS1-001 | PENDING-AUDIT (checklist: BUILT) | Top bar, 40 px: dashed 14 px square placeholder, then the word "Crate" in Helvetica Light 16 px |
| IS1-002 | PENDING-AUDIT (checklist: BUILT) | Top bar right side, in order: red pill with dot "Harvesta live · heavy jobs paused"; small button "This laptop · C:\CrateLibrary"; small button "Open Harvesta" |
| IS1-003 | PENDING-AUDIT (checklist: BUILT) | Left rail, 80 px, items in order: Home, Library, Import, Get music, Organise, Gigs, Export, Prefs; "Edit · View" at the bottom; "Import" shown selected (selected background, white text), the rest muted |
| IS1-004 | PENDING-AUDIT (checklist: BUILT) | Footer, 36 px: green dot + "Import done: 3,311 of 3,311 tracks, 0 skipped, 14 marked unverified"; "Backup made before import · 27 Nov 13:02"; right-aligned "Pre-listen · nothing playing · Headphones (cue)" |
| IS1-005 | PENDING-AUDIT (checklist: BUILT) | Page title bar 64 px: title "Import" (20 px) |
| IS1-006 | PENDING-AUDIT (checklist: BUILT) | Subtitle reads exactly "Setup guide · step 1 of 7: where is your music now?" |
| IS1-007 | PENDING-AUDIT (checklist: BUILT) | Right of the title bar: button "Back" drawn at 45% opacity (disabled on step 1) |
| IS1-008 | PENDING-AUDIT (checklist: BUILT) | Right of the title bar: primary (blue) button "Next" |
| IS1-009 | PENDING-AUDIT (checklist: BUILT) | Left column 300 px, label "Steps", seven rows 40 px each with a 22 px round number badge, in order: 1 Where is your music now?; 2 What Crate found; 3 Where the library lives; 4 How the folders look; 5 Check the plan; 6 Copying and checking; 7 Keep your other DJ apps working |
| IS1-010 | PENDING-AUDIT (checklist: BUILT) | Step 1 "Where is your music now?" is current: selected row background, white text, blue-fill badge with the number |
| IS1-011 | PENDING-AUDIT (checklist: BUILT) | Step 2 "What Crate found" is not reached: grey badge with the number, muted text |
| IS1-012 | PENDING-AUDIT (checklist: BUILT) | Step 3 "Where the library lives" is not reached: grey badge with the number, muted text |
| IS1-013 | PENDING-AUDIT (checklist: BUILT) | Step 4 "How the folders look" is not reached: grey badge with the number, muted text |
| IS1-014 | PENDING-AUDIT (checklist: BUILT) | Step 5 "Check the plan" is not reached: grey badge with the number, muted text |
| IS1-015 | PENDING-AUDIT (checklist: BUILT) | Step 6 "Copying and checking" is not reached: grey badge with the number, muted text |
| IS1-016 | PENDING-AUDIT (checklist: BUILT) | Step 7 "Keep your other DJ apps working" is not reached: grey badge with the number, muted text |
| IS1-017 | PENDING-AUDIT (checklist: BUILT) | Grey line under the rows: "Nothing is moved until step 6." |
| IS1-018 | PENDING-AUDIT (checklist: BUILT) | Heading "Where is your music now?" |
| IS1-019 | PENDING-AUDIT (checklist: BUILT) | Sub text: "Crate looked in the usual places first. Tick everywhere you keep tracks for DJing or production. Add any other drive or folder, including USB, network and cloud folders." |
| IS1-020 | PENDING-AUDIT (checklist: BUILT) | Card with four rows (44 px), each: blue ticked checkbox (✓), muted "This PC", folder path, track count, size (grey) |
| IS1-021 | PENDING-AUDIT (checklist: BUILT) | Row 1: "D:\Music\Deep" · "1,420 tracks" · "41.6 GB", ticked |
| IS1-022 | PENDING-AUDIT (checklist: BUILT) | Row 2: "E:\Sets" · "1,100 tracks" · "33.0 GB", ticked |
| IS1-023 | PENDING-AUDIT (checklist: BUILT) | Row 3: "OneDrive\Tunes" · "412 tracks" · "3.1 GB", ticked |
| IS1-024 | PENDING-AUDIT (checklist: BUILT) | Row 4: "F:\Gig stick" · "379 tracks" · "20.7 GB", ticked |
| IS1-025 | PENDING-AUDIT (checklist: BUILT) | Button "Add a folder or drive…" |
| IS1-026 | PENDING-AUDIT (checklist: BUILT) | Button "Deep scan a whole drive…" |
| IS1-027 | PENDING-AUDIT (checklist: BUILT) | No right panel on this step |

### ImportSetup2 (28 rows)

| ID | Status / Evidence | Requirement |
|---|---|---|
| IS2-001 | PENDING-AUDIT (checklist: BUILT) | Top bar, 40 px: dashed 14 px square placeholder, then the word "Crate" in Helvetica Light 16 px |
| IS2-002 | PENDING-AUDIT (checklist: BUILT) | Top bar right side, in order: red pill with dot "Harvesta live · heavy jobs paused"; small button "This laptop · C:\CrateLibrary"; small button "Open Harvesta" |
| IS2-003 | PENDING-AUDIT (checklist: BUILT) | Left rail, 80 px, items in order: Home, Library, Import, Get music, Organise, Gigs, Export, Prefs; "Edit · View" at the bottom; "Import" shown selected (selected background, white text), the rest muted |
| IS2-004 | PENDING-AUDIT (checklist: BUILT) | Footer, 36 px: green dot + "Import done: 3,311 of 3,311 tracks, 0 skipped, 14 marked unverified"; "Backup made before import · 27 Nov 13:02"; right-aligned "Pre-listen · nothing playing · Headphones (cue)" |
| IS2-005 | PENDING-AUDIT (checklist: BUILT) | Page title bar 64 px: title "Import" (20 px) |
| IS2-006 | PENDING-AUDIT (checklist: BUILT) | Subtitle reads exactly "Setup guide · step 2 of 7: what Crate found" |
| IS2-007 | PENDING-AUDIT (checklist: BUILT) | Right of the title bar: button "Back" |
| IS2-008 | PENDING-AUDIT (checklist: BUILT) | Right of the title bar: primary (blue) button "Next" |
| IS2-009 | PENDING-AUDIT (checklist: BUILT) | Left column 300 px, label "Steps", seven rows 40 px each with a 22 px round number badge, in order: 1 Where is your music now?; 2 What Crate found; 3 Where the library lives; 4 How the folders look; 5 Check the plan; 6 Copying and checking; 7 Keep your other DJ apps working |
| IS2-010 | PENDING-AUDIT (checklist: BUILT) | Step 1 "Where is your music now?" is done: green-dark badge with ✓, muted text |
| IS2-011 | PENDING-AUDIT (checklist: BUILT) | Step 2 "What Crate found" is current: selected row background, white text, blue-fill badge with the number |
| IS2-012 | PENDING-AUDIT (checklist: BUILT) | Step 3 "Where the library lives" is not reached: grey badge with the number, muted text |
| IS2-013 | PENDING-AUDIT (checklist: BUILT) | Step 4 "How the folders look" is not reached: grey badge with the number, muted text |
| IS2-014 | PENDING-AUDIT (checklist: BUILT) | Step 5 "Check the plan" is not reached: grey badge with the number, muted text |
| IS2-015 | PENDING-AUDIT (checklist: BUILT) | Step 6 "Copying and checking" is not reached: grey badge with the number, muted text |
| IS2-016 | PENDING-AUDIT (checklist: BUILT) | Step 7 "Keep your other DJ apps working" is not reached: grey badge with the number, muted text |
| IS2-017 | PENDING-AUDIT (checklist: BUILT) | Grey line under the rows: "Nothing is moved until step 6." |
| IS2-018 | PENDING-AUDIT (checklist: BUILT) | Heading "What Crate found" |
| IS2-019 | PENDING-AUDIT (checklist: BUILT) | Sub text "Read only. Nothing has been changed." |
| IS2-020 | PENDING-AUDIT (checklist: BUILT) | Seven cards, four in the first row and three in the second; each has a small grey label, a large value, a small grey note |
| IS2-021 | PENDING-AUDIT (checklist: BUILT) | Card "Tracks found" · 3,311 · "in 4 places" |
| IS2-022 | PENDING-AUDIT (checklist: BUILT) | Card "Total size" · 98.4 GB · "audio only" |
| IS2-023 | PENDING-AUDIT (checklist: BUILT) | Card "Unreadable" · 0 · "damaged or protected" |
| IS2-024 | PENDING-AUDIT (checklist: BUILT) | Card "MP3" · 2,104 · no note |
| IS2-025 | PENDING-AUDIT (checklist: BUILT) | Card "AIFF / WAV" · 611 · no note |
| IS2-026 | PENDING-AUDIT (checklist: BUILT) | Card "FLAC / ALAC" · 596 · no note |
| IS2-027 | PENDING-AUDIT (checklist: BUILT) | Card "Poor tags" · 38 shown in amber · "go to Unsorted" |
| IS2-028 | PENDING-AUDIT (checklist: BUILT) | No right panel on this step |

### ImportSetup3 (26 rows)

| ID | Status / Evidence | Requirement |
|---|---|---|
| IS3-001 | PENDING-AUDIT (checklist: BUILT) | Top bar, 40 px: dashed 14 px square placeholder, then the word "Crate" in Helvetica Light 16 px |
| IS3-002 | PENDING-AUDIT (checklist: BUILT) | Top bar right side, in order: red pill with dot "Harvesta live · heavy jobs paused"; small button "This laptop · C:\CrateLibrary"; small button "Open Harvesta" |
| IS3-003 | PENDING-AUDIT (checklist: BUILT) | Left rail, 80 px, items in order: Home, Library, Import, Get music, Organise, Gigs, Export, Prefs; "Edit · View" at the bottom; "Import" shown selected (selected background, white text), the rest muted |
| IS3-004 | PENDING-AUDIT (checklist: BUILT) | Footer, 36 px: green dot + "Import done: 3,311 of 3,311 tracks, 0 skipped, 14 marked unverified"; "Backup made before import · 27 Nov 13:02"; right-aligned "Pre-listen · nothing playing · Headphones (cue)" |
| IS3-005 | PENDING-AUDIT (checklist: BUILT) | Page title bar 64 px: title "Import" (20 px) |
| IS3-006 | PENDING-AUDIT (checklist: BUILT) | Subtitle reads exactly "Setup guide · step 3 of 7: where the library lives" |
| IS3-007 | PENDING-AUDIT (checklist: BUILT) | Right of the title bar: button "Back" |
| IS3-008 | PENDING-AUDIT (checklist: BUILT) | Right of the title bar: primary (blue) button "Next" |
| IS3-009 | PENDING-AUDIT (checklist: BUILT) | Left column 300 px, label "Steps", seven rows 40 px each with a 22 px round number badge, in order: 1 Where is your music now?; 2 What Crate found; 3 Where the library lives; 4 How the folders look; 5 Check the plan; 6 Copying and checking; 7 Keep your other DJ apps working |
| IS3-010 | PENDING-AUDIT (checklist: BUILT) | Step 1 "Where is your music now?" is done: green-dark badge with ✓, muted text |
| IS3-011 | PENDING-AUDIT (checklist: BUILT) | Step 2 "What Crate found" is done: green-dark badge with ✓, muted text |
| IS3-012 | PENDING-AUDIT (checklist: BUILT) | Step 3 "Where the library lives" is current: selected row background, white text, blue-fill badge with the number |
| IS3-013 | PENDING-AUDIT (checklist: BUILT) | Step 4 "How the folders look" is not reached: grey badge with the number, muted text |
| IS3-014 | PENDING-AUDIT (checklist: BUILT) | Step 5 "Check the plan" is not reached: grey badge with the number, muted text |
| IS3-015 | PENDING-AUDIT (checklist: BUILT) | Step 6 "Copying and checking" is not reached: grey badge with the number, muted text |
| IS3-016 | PENDING-AUDIT (checklist: BUILT) | Step 7 "Keep your other DJ apps working" is not reached: grey badge with the number, muted text |
| IS3-017 | PENDING-AUDIT (checklist: BUILT) | Grey line under the rows: "Nothing is moved until step 6." |
| IS3-018 | PENDING-AUDIT (checklist: BUILT) | Heading "Where should your library live?" |
| IS3-019 | PENDING-AUDIT (checklist: BUILT) | Sub text "One place for all your music, so Crate and Harvesta share one library. It must be on this computer and out of reach of cloud sync." |
| IS3-020 | PENDING-AUDIT (checklist: BUILT) | Two radio rows stacked |
| IS3-021 | PENDING-AUDIT (checklist: BUILT) | Selected row (blue border, selected background, filled radio): path "C:\CrateLibrary" |
| IS3-022 | PENDING-AUDIT (checklist: BUILT) | Selected row green line: "Recommended. On this computer, not synced by any cloud service." |
| IS3-023 | PENDING-AUDIT (checklist: BUILT) | Selected row right-aligned grey "410 GB free" |
| IS3-024 | PENDING-AUDIT (checklist: BUILT) | Refused row (red border, dark background, 80% opacity, empty radio): path "C:\Users\Sample\OneDrive\Documents\Music\CrateLibrary" |
| IS3-025 | PENDING-AUDIT (checklist: BUILT) | Refused row red line: "Not allowed: OneDrive would copy the library off this computer." |
| IS3-026 | PENDING-AUDIT (checklist: BUILT) | No right panel on this step |

### ImportSetup4 (25 rows)

| ID | Status / Evidence | Requirement |
|---|---|---|
| IS4-001 | PENDING-AUDIT (checklist: BUILT) | Top bar, 40 px: dashed 14 px square placeholder, then the word "Crate" in Helvetica Light 16 px |
| IS4-002 | PENDING-AUDIT (checklist: BUILT) | Top bar right side, in order: red pill with dot "Harvesta live · heavy jobs paused"; small button "This laptop · C:\CrateLibrary"; small button "Open Harvesta" |
| IS4-003 | PENDING-AUDIT (checklist: BUILT) | Left rail, 80 px, items in order: Home, Library, Import, Get music, Organise, Gigs, Export, Prefs; "Edit · View" at the bottom; "Import" shown selected (selected background, white text), the rest muted |
| IS4-004 | PENDING-AUDIT (checklist: BUILT) | Footer, 36 px: green dot + "Import done: 3,311 of 3,311 tracks, 0 skipped, 14 marked unverified"; "Backup made before import · 27 Nov 13:02"; right-aligned "Pre-listen · nothing playing · Headphones (cue)" |
| IS4-005 | PENDING-AUDIT (checklist: BUILT) | Page title bar 64 px: title "Import" (20 px) |
| IS4-006 | PENDING-AUDIT (checklist: BUILT) | Subtitle reads exactly "Setup guide · step 4 of 7: how the folders look" |
| IS4-007 | PENDING-AUDIT (checklist: BUILT) | Right of the title bar: button "Back" |
| IS4-008 | PENDING-AUDIT (checklist: BUILT) | Right of the title bar: primary (blue) button "Next" |
| IS4-009 | PENDING-AUDIT (checklist: BUILT) | Left column 300 px, label "Steps", seven rows 40 px each with a 22 px round number badge, in order: 1 Where is your music now?; 2 What Crate found; 3 Where the library lives; 4 How the folders look; 5 Check the plan; 6 Copying and checking; 7 Keep your other DJ apps working |
| IS4-010 | PENDING-AUDIT (checklist: BUILT) | Step 1 "Where is your music now?" is done: green-dark badge with ✓, muted text |
| IS4-011 | PENDING-AUDIT (checklist: BUILT) | Step 2 "What Crate found" is done: green-dark badge with ✓, muted text |
| IS4-012 | PENDING-AUDIT (checklist: BUILT) | Step 3 "Where the library lives" is done: green-dark badge with ✓, muted text |
| IS4-013 | PENDING-AUDIT (checklist: BUILT) | Step 4 "How the folders look" is current: selected row background, white text, blue-fill badge with the number |
| IS4-014 | PENDING-AUDIT (checklist: BUILT) | Step 5 "Check the plan" is not reached: grey badge with the number, muted text |
| IS4-015 | PENDING-AUDIT (checklist: BUILT) | Step 6 "Copying and checking" is not reached: grey badge with the number, muted text |
| IS4-016 | PENDING-AUDIT (checklist: BUILT) | Step 7 "Keep your other DJ apps working" is not reached: grey badge with the number, muted text |
| IS4-017 | PENDING-AUDIT (checklist: BUILT) | Grey line under the rows: "Nothing is moved until step 6." |
| IS4-018 | PENDING-AUDIT (checklist: BUILT) | Heading "How should the folders look?" |
| IS4-019 | PENDING-AUDIT (checklist: BUILT) | Sub text "Crate’s database does the real sorting, so the folders stay simple." |
| IS4-020 | PENDING-AUDIT (checklist: BUILT) | Three layout choices side by side |
| IS4-021 | PENDING-AUDIT (checklist: BUILT) | Choice 1, selected (blue border): "Artist, then file (recommended)" over "Music\Artist\Artist - Title (Mix).ext" |
| IS4-022 | PENDING-AUDIT (checklist: BUILT) | Choice 2: "Artist and album" over "Music\Artist\Album\No - Title.ext" |
| IS4-023 | PENDING-AUDIT (checklist: BUILT) | Choice 3: "Keep source folders" over "Music\<source>\<original folders>" |
| IS4-024 | PENDING-AUDIT (checklist: BUILT) | Preview box (dark, bordered, monospace) shows, in order: C:\CrateLibrary\ ; Unsorted\ ; Downloads\ ; track_0042.mp3 ; Music\ ; Artist 01\ with "Artist 01 - Sample track 01 (Original Mix).mp3" and "Artist 01 - Sample track 04 (Dub).mp3" ; Artist 02\ with "Artist 02 - Sample track 02 (Extended).flac" ; Artist 13\ with "Artist 13 - Sample track 13.aiff" ; "Recordings\   Sounds\   Data\" |
| IS4-025 | PENDING-AUDIT (checklist: BUILT) | No right panel on this step |

### ImportSetup6 (26 rows)

| ID | Status / Evidence | Requirement |
|---|---|---|
| IS6-001 | PENDING-AUDIT (checklist: BUILT) | Top bar, 40 px: dashed 14 px square placeholder, then the word "Crate" in Helvetica Light 16 px |
| IS6-002 | PENDING-AUDIT (checklist: BUILT) | Top bar right side, in order: red pill with dot "Harvesta live · heavy jobs paused"; small button "This laptop · C:\CrateLibrary"; small button "Open Harvesta" |
| IS6-003 | PENDING-AUDIT (checklist: BUILT) | Left rail, 80 px, items in order: Home, Library, Import, Get music, Organise, Gigs, Export, Prefs; "Edit · View" at the bottom; "Import" shown selected (selected background, white text), the rest muted |
| IS6-004 | PENDING-AUDIT (checklist: BUILT) | Footer, 36 px: green dot + "Import done: 3,311 of 3,311 tracks, 0 skipped, 14 marked unverified"; "Backup made before import · 27 Nov 13:02"; right-aligned "Pre-listen · nothing playing · Headphones (cue)" |
| IS6-005 | PENDING-AUDIT (checklist: BUILT) | Page title bar 64 px: title "Import" (20 px) |
| IS6-006 | PENDING-AUDIT (checklist: BUILT) | Subtitle reads exactly "Setup guide · step 6 of 7: copying and checking" |
| IS6-007 | PENDING-AUDIT (checklist: BUILT) | Right of the title bar: button "Back" |
| IS6-008 | PENDING-AUDIT (checklist: BUILT) | Right of the title bar: primary (blue) button "Next" |
| IS6-009 | PENDING-AUDIT (checklist: BUILT) | Left column 300 px, label "Steps", seven rows 40 px each with a 22 px round number badge, in order: 1 Where is your music now?; 2 What Crate found; 3 Where the library lives; 4 How the folders look; 5 Check the plan; 6 Copying and checking; 7 Keep your other DJ apps working |
| IS6-010 | PENDING-AUDIT (checklist: BUILT) | Step 1 "Where is your music now?" is done: green-dark badge with ✓, muted text |
| IS6-011 | PENDING-AUDIT (checklist: BUILT) | Step 2 "What Crate found" is done: green-dark badge with ✓, muted text |
| IS6-012 | PENDING-AUDIT (checklist: BUILT) | Step 3 "Where the library lives" is done: green-dark badge with ✓, muted text |
| IS6-013 | PENDING-AUDIT (checklist: BUILT) | Step 4 "How the folders look" is done: green-dark badge with ✓, muted text |
| IS6-014 | PENDING-AUDIT (checklist: BUILT) | Step 5 "Check the plan" is done: green-dark badge with ✓, muted text |
| IS6-015 | PENDING-AUDIT (checklist: BUILT) | Step 6 "Copying and checking" is current: selected row background, white text, blue-fill badge with the number |
| IS6-016 | PENDING-AUDIT (checklist: BUILT) | Step 7 "Keep your other DJ apps working" is not reached: grey badge with the number, muted text |
| IS6-017 | PENDING-AUDIT (checklist: BUILT) | Grey line under the rows: "Nothing is moved until step 6." |
| IS6-018 | PENDING-AUDIT (checklist: BUILT) | Card title "Copying and checking", right-aligned grey "3,311 of 3,311 tracks · 98.4 of 98.4 GB" |
| IS6-019 | PENDING-AUDIT (checklist: BUILT) | Progress bar at 100% |
| IS6-020 | PENDING-AUDIT (checklist: BUILT) | Green pill "3,311 verified identical"; plain pill "0 failed" |
| IS6-021 | PENDING-AUDIT (checklist: BUILT) | No time-left text and no USB waiting pill are shown |
| IS6-022 | PENDING-AUDIT (checklist: BUILT) | Button "Pause" drawn at 45% opacity (disabled, finished); button "Show log" normal |
| IS6-023 | PENDING-AUDIT (checklist: BUILT) | Grey line: "Runs in the background. It pauses on its own while Harvesta is playing, and carries on after a restart or an unplugged drive." |
| IS6-024 | PENDING-AUDIT (checklist: BUILT) | Right panel "Plan summary", 340 px, header label "Plan summary" and a small collapse button "›" (tooltip "Collapse panel (Ctrl+B)"); clicking it collapses the panel |
| IS6-025 | DIMMED-OK (pending independent audit; checklist: DIMMED (duplicates are not detected in the plan)) | Plan summary list, label column muted 110 px, rows in order: Tracks "3,311 · 98.4 GB to copy"; Free after "312 GB"; Duplicates "27 copied once"; Time "about 1 h 40 min"; Online-only "412 files in OneDrive, about 3.1 GB"; Library "C:\CrateLibrary"; Folder layout "Artist, then file" |
| IS6-026 | PENDING-AUDIT (checklist: BUILT) | Plan summary card, muted text: "Traktor and rekordbox still point at the old locations. Crate writes an updated collection file for each one in step 7 and never edits their own files." |

### ImportSetup7 (25 rows)

| ID | Status / Evidence | Requirement |
|---|---|---|
| IS7-001 | PENDING-AUDIT (checklist: BUILT) | Top bar, 40 px: dashed 14 px square placeholder, then the word "Crate" in Helvetica Light 16 px |
| IS7-002 | PENDING-AUDIT (checklist: BUILT) | Top bar right side, in order: red pill with dot "Harvesta live · heavy jobs paused"; small button "This laptop · C:\CrateLibrary"; small button "Open Harvesta" |
| IS7-003 | PENDING-AUDIT (checklist: BUILT) | Left rail, 80 px, items in order: Home, Library, Import, Get music, Organise, Gigs, Export, Prefs; "Edit · View" at the bottom; "Import" shown selected (selected background, white text), the rest muted |
| IS7-004 | PENDING-AUDIT (checklist: BUILT) | Footer, 36 px: green dot + "Import done: 3,311 of 3,311 tracks, 0 skipped, 14 marked unverified"; "Backup made before import · 27 Nov 13:02"; right-aligned "Pre-listen · nothing playing · Headphones (cue)" |
| IS7-005 | PENDING-AUDIT (checklist: BUILT) | Page title bar 64 px: title "Import" (20 px) |
| IS7-006 | PENDING-AUDIT (checklist: BUILT) | Subtitle reads exactly "Setup guide · step 7 of 7: keep your other DJ apps working" |
| IS7-007 | PENDING-AUDIT (checklist: BUILT) | Right of the title bar: button "Back" |
| IS7-008 | PENDING-AUDIT (checklist: BUILT) | Right of the title bar: primary (blue) button "Open the Library" |
| IS7-009 | PENDING-AUDIT (checklist: BUILT) | Left column 300 px, label "Steps", seven rows 40 px each with a 22 px round number badge, in order: 1 Where is your music now?; 2 What Crate found; 3 Where the library lives; 4 How the folders look; 5 Check the plan; 6 Copying and checking; 7 Keep your other DJ apps working |
| IS7-010 | PENDING-AUDIT (checklist: BUILT) | Step 1 "Where is your music now?" is done: green-dark badge with ✓, muted text |
| IS7-011 | PENDING-AUDIT (checklist: BUILT) | Step 2 "What Crate found" is done: green-dark badge with ✓, muted text |
| IS7-012 | PENDING-AUDIT (checklist: BUILT) | Step 3 "Where the library lives" is done: green-dark badge with ✓, muted text |
| IS7-013 | PENDING-AUDIT (checklist: BUILT) | Step 4 "How the folders look" is done: green-dark badge with ✓, muted text |
| IS7-014 | PENDING-AUDIT (checklist: BUILT) | Step 5 "Check the plan" is done: green-dark badge with ✓, muted text |
| IS7-015 | PENDING-AUDIT (checklist: BUILT) | Step 6 "Copying and checking" is done: green-dark badge with ✓, muted text |
| IS7-016 | PENDING-AUDIT (checklist: BUILT) | Step 7 "Keep your other DJ apps working" is current: selected row background, white text, blue-fill badge with the number |
| IS7-017 | PENDING-AUDIT (checklist: BUILT) | Grey line under the rows: "Nothing is moved until step 6." |
| IS7-018 | PENDING-AUDIT (checklist: BUILT) | Heading "Keep your other DJ apps working" |
| IS7-019 | PENDING-AUDIT (checklist: BUILT) | Sub text "Traktor and rekordbox still point at the old locations. Crate can write an updated collection file for each one. It never edits their own files; you import the new one when you’re ready." |
| IS7-020 | PENDING-AUDIT (checklist: BUILT) | Card "Traktor": name, text "collection.nml not found", button "Write updated collection…" |
| IS7-021 | PENDING-AUDIT (checklist: BUILT) | Card "rekordbox": name, text "pick the XML you exported from rekordbox", button "Write updated XML…" |
| IS7-022 | PENDING-AUDIT (checklist: BUILT (test: is7_022_open_the_library_ends_the_guide_on_the_library_page; hook CRATE_SHOT_SETUP_OPENED=1)) | Clicking "Open the Library" closes the guide and opens the Library |
| IS7-023 | PENDING-AUDIT (checklist: BUILT) | Right panel "Plan summary", 340 px, header label "Plan summary" and a small collapse button "›" (tooltip "Collapse panel (Ctrl+B)"); clicking it collapses the panel |
| IS7-024 | DIMMED-OK (pending independent audit; checklist: DIMMED (duplicates are not detected in the plan)) | Plan summary list, label column muted 110 px, rows in order: Tracks "3,311 · 98.4 GB to copy"; Free after "312 GB"; Duplicates "27 copied once"; Time "about 1 h 40 min"; Online-only "412 files in OneDrive, about 3.1 GB"; Library "C:\CrateLibrary"; Folder layout "Artist, then file" |
| IS7-025 | PENDING-AUDIT (checklist: BUILT) | Plan summary card, muted text: "Traktor and rekordbox still point at the old locations. Crate writes an updated collection file for each one in step 7 and never edits their own files." |

### Library (86 rows)

| ID | Status / Evidence | Requirement |
|---|---|---|
| LIB-001 | PENDING-AUDIT (checklist: BUILT) | Top bar is 40 px high: a 14 px dashed square mark placeholder, then the word "Crate" in thin Helvetica Neue 16 px |
| LIB-002 | PENDING-AUDIT (checklist: BUILT) | Top bar right side, in order: a red pill with a red dot reading "Harvesta live Â· heavy jobs paused"; small button "This laptop Â· C:\CrateLibrary"; small button "Open Harvesta" |
| LIB-003 | PENDING-AUDIT (checklist: BUILT) | Rail is 80 px wide with tiles 66 x 58, icon above label, in this order: âŒ‚ "Home", â™ª "Library", â‡© "Import", âŒ• "Get music", âš¡ "Organise", â–¶ "Gigs", â‡ª "Export", âš™ "Prefs" |
| LIB-004 | PENDING-AUDIT (checklist: BUILT) | The "Library" rail tile is selected (blue-grey fill, white text); the others have grey text and no fill |
| LIB-005 | PENDING-AUDIT (checklist: BUILT) | Rail bottom shows "Edit Â· View" in small grey text |
| LIB-006 | PENDING-AUDIT (checklist: BUILT) | Footer is 36 px high: a green dot and "Import done: 3,311 of 3,311 tracks, 0 skipped, 14 marked unverified"; then grey "Backup made before import Â· 27 Nov 13:02"; right-aligned grey "Pre-listen Â· nothing playing Â· Headphones (cue)" |
| LIB-007 | PENDING-AUDIT (checklist: BUILT) | Three equal mode buttons: "Tracks" (selected here), "Recordings", "Sounds" |
| LIB-008 | PENDING-AUDIT (checklist: BUILT) | Label "Library"; row â™ª "All tracks" with count 3,311, selected (blue-grey fill, white text) |
| LIB-009 | PENDING-AUDIT (checklist: BUILT) | Row â†“ "Inbox: new arrivals" with count 12 |
| LIB-010 | PENDING-AUDIT (checklist: BUILT) | Row ! "Missing files" with count 3 |
| LIB-011 | PENDING-AUDIT (checklist: BUILT) | Row â—· "Recently added" with count 48 |
| LIB-012 | PENDING-AUDIT (checklist: BUILT) | Label "Playlists"; row â–¸ "Gigs" (no count) |
| LIB-013 | PENDING-AUDIT (checklist: BUILT) | Row â‰¡ "6 Dec warm-up" with count 42, indented 24 px |
| LIB-014 | PENDING-AUDIT (checklist: BUILT) | Row â‰¡ "6 Dec peak" with count 38, indented 24 px |
| LIB-015 | PENDING-AUDIT (checklist: BUILT) | Row â–¸ "Prep" |
| LIB-016 | PENDING-AUDIT (checklist: BUILT) | Row âš¡ "Smart: 124-128, 4+ stars" with count 211 |
| LIB-017 | HELD-OK (pending independent audit; checklist: HELD (Other devices (Q-38b/devices) held per Strategy)) | Label "Other devices"; row with green dot "Mini PC" 4,020 |
| LIB-018 | HELD-OK (pending independent audit; checklist: HELD (Other devices (Q-38b/devices) held per Strategy)) | Row with green dot "Carbon" 2,870 |
| LIB-019 | HELD-OK (pending independent audit; checklist: HELD (Other devices (Q-38b/devices) held per Strategy)) | Row with grey dot, muted text "Gig laptop" and "offline" |
| LIB-020 | PASS (observed in scratch/check-lib-chips.png @ 1440x800: placeholder vertically centred with chips) | Search field 36 px high holds two chips "bpm:120-128 Ã—" and "key:8A Ã—", then the text input (placeholder "Search the library"), then right-aligned "16 of 3,311" |
| LIB-021 | PENDING-AUDIT (checklist: BUILT) | View switch of four buttons in order "List", "Columns", "Covers", "Grouped"; "List" is selected by default (blue-grey fill, white text) |
| LIB-022 | PENDING-AUDIT (checklist: BUILT) | Clicking a view button selects it alone and swaps the page body to that view |
| LIB-023 | PENDING-AUDIT (checklist: BUILT) | Icon button "â‰¡" (accessible name "Column picker") |
| LIB-024 | PENDING-AUDIT (checklist: BUILT) | Icon button "â–¥" (accessible name "Show or hide the track panel"); blue-grey fill while the right panel is open |
| LIB-025 | PENDING-AUDIT (checklist: BUILT) | Clicking "â–¥" toggles the right panel open and closed |
| LIB-026 | PENDING-AUDIT (checklist: BUILT) | Heading "All tracks" followed by "Â· filtered by search" |
| LIB-027 | PENDING-AUDIT (checklist: BUILT) | A pill "Sample track 03 Â· 124 BPM Â· 8A Â· 6:05" (the selected track) |
| LIB-028 | PENDING-AUDIT (checklist: BUILT) | Right-aligned hint "Click a header to sort Â· double-click a cell to edit Â· â–¶ to pre-listen" |
| LIB-029 | PENDING-AUDIT (checklist: BUILT) | Columns in order: checkbox 32 px, colour bar 16 px, "#" 40 px, "Title" 24%, "Artist" 16%, "BPM" 64 px, "Key" 64 px, "Time" 64 px, "Genre" (rest), "Rating" 90 px, "Status" 100 px |
| LIB-030 | PENDING-AUDIT (checklist: BUILT) | Each row starts with a tick box; rows 3 and 12 are ticked (âœ“) and have the selected fill |
| LIB-031 | PENDING-AUDIT (checklist: BUILT) | Each row has a 4 px wide colour bar in the track colour |
| LIB-032 | PENDING-AUDIT (checklist: BUILT) | Artist, Time and Genre cells are grey; Key is a small green pill; Rating is amber stars; Status is 11 px text |
| LIB-033 | PENDING-AUDIT (checklist: BUILT) | Status "Analysed" is grey, "Unverified" is amber, "File missing" is red |
| LIB-034 | PENDING-AUDIT (checklist: BUILT) | Sixteen rows in this order: 1 Sample track 01 / Artist 01 / 122 / 8A / 6:41 / Deep house / â˜…â˜…â˜…â˜…â˜† / blue bar / Analysed |
| LIB-035 | PENDING-AUDIT (checklist: BUILT) | Row 2: Sample track 02 / Artist 02 / 124 / 9A / 7:12 / Deep house / â˜…â˜…â˜…â˜…â˜… / blue / Analysed |
| LIB-036 | PENDING-AUDIT (checklist: BUILT) | Row 3: Sample track 03 / Artist 03 / 124 / 8A / 6:05 / Deep house / â˜…â˜…â˜…â˜†â˜† / amber / Analysed (ticked, selected) |
| LIB-037 | PENDING-AUDIT (checklist: BUILT) | Row 4: Sample track 04 / Artist 04 / 125 / 8B / 7:58 / Tech house / â˜…â˜…â˜…â˜…â˜† / green / Analysed |
| LIB-038 | PENDING-AUDIT (checklist: BUILT) | Row 5: Sample track 05 / Artist 05 / 126 / 10A / 6:22 / Deep house / â˜…â˜…â˜…â˜…â˜† / blue / Unverified |
| LIB-039 | PENDING-AUDIT (checklist: BUILT) | Row 6: Sample track 06 / Artist 06 / 126 / 9A / 8:10 / Melodic / â˜…â˜…â˜…â˜†â˜† / purple / Analysed |
| LIB-040 | PENDING-AUDIT (checklist: BUILT) | Row 7: Sample track 07 / Artist 07 / 127 / 7A / 6:48 / Melodic / â˜…â˜…â˜…â˜…â˜… / purple / Analysed |
| LIB-041 | PENDING-AUDIT (checklist: BUILT) | Row 8: Sample track 08 / Artist 08 / 120 / 8A / 5:59 / Deep house / â˜…â˜…â˜†â˜†â˜† / blue / File missing |
| LIB-042 | PENDING-AUDIT (checklist: BUILT) | Row 9: Sample track 09 / Artist 09 / 123 / 8A / 7:30 / Deep house / â˜…â˜…â˜…â˜…â˜† / blue / Analysed |
| LIB-043 | PENDING-AUDIT (checklist: BUILT) | Row 10: Sample track 10 / Artist 10 / 128 / 9B / 6:15 / Tech house / â˜…â˜…â˜…â˜†â˜† / green / Analysed |
| LIB-044 | PENDING-AUDIT (checklist: BUILT) | Row 11: Sample track 11 / Artist 11 / 121 / 7A / 7:05 / Deep house / â˜…â˜…â˜…â˜…â˜† / blue / Analysed |
| LIB-045 | PENDING-AUDIT (checklist: BUILT) | Row 12: Sample track 12 / Artist 12 / 125 / 8A / 6:33 / Deep house / â˜…â˜…â˜…â˜†â˜† / amber / Analysed (ticked, selected) |
| LIB-046 | PENDING-AUDIT (checklist: BUILT) | Row 13: Sample track 13 / Artist 13 / 124 / 9A / 8:44 / Melodic / â˜…â˜…â˜…â˜…â˜† / purple / Analysed |
| LIB-047 | PENDING-AUDIT (checklist: BUILT) | Row 14: Sample track 14 / Artist 14 / 122 / 8A / 6:02 / Deep house / â˜…â˜…â˜…â˜†â˜† / blue / Unverified |
| LIB-048 | PENDING-AUDIT (checklist: BUILT) | Row 15: Sample track 15 / Artist 15 / 126 / 10A / 7:19 / Tech house / â˜…â˜…â˜…â˜…â˜† / green / Analysed |
| LIB-049 | PENDING-AUDIT (checklist: BUILT) | Row 16: Sample track 16 / Artist 16 / 127 / 9A / 6:57 / Deep house / â˜…â˜…â˜…â˜…â˜… / blue / Analysed |
| LIB-050 | PENDING-AUDIT (checklist: BUILT) | Ticking a row tick box ticks that row and unticking clears it; ticked rows feed "Add to a gig list" in the selection bar |
| LIB-051 | PENDING-AUDIT (checklist: BUILT) | Same table as List, with a browser strip 200 px high with a darker fill above it, holding three equal columns |
| LIB-052 | PENDING-AUDIT (checklist: BUILT) | Column "Genre": header cell "Genre"; entries "Deep house" 10 (selected), "Tech house" 3, "Melodic" 3 |
| LIB-053 | PENDING-AUDIT (checklist: BUILT) | Column "Artist": header "Artist"; nine entries "Artist 01" to "Artist 09", each with count 1 |
| LIB-054 | PENDING-AUDIT (checklist: BUILT) | Column "Key": header "Key"; entries 8A 6 (selected), 9A 4, 8B 1, 10A 2, 7A 2, 9B 1 |
| LIB-055 | PENDING-AUDIT (checklist: BUILT) | Entries are 24 px high rows, name left and count right; the selected entry has blue-grey fill and white text |
| LIB-056 | PENDING-AUDIT (checklist: BUILT) | Clicking a value in a column filters the other columns and the table to those songs, and the counts match the table |
| LIB-057 | PENDING-AUDIT (checklist: BUILT) | Grid of 6 columns with 16 px gap showing the first 12 tracks as cards, no table |
| LIB-058 | PENDING-AUDIT (checklist: BUILT) | Card: art placeholder 130 px high with the word "art" and a 3 px bottom border in the track colour |
| LIB-059 | PENDING-AUDIT (checklist: BUILT) | Card text: title on one line with ellipsis; artist in grey 12 px; a line with BPM, key (green) and time right-aligned |
| LIB-060 | PENDING-AUDIT (checklist: BUILT) | Track 3's card has a 2 px blue outline; no other card does |
| LIB-061 | PENDING-AUDIT (checklist: BUILT) | Three groups by genre in order "Deep house", "Tech house", "Melodic" |
| LIB-062 | PENDING-AUDIT (checklist: BUILT) | Group header bar 34 px high: â–¾, genre name in bold, "N tracks" (Deep house 10, Tech house 3, Melodic 3) |
| LIB-063 | PENDING-AUDIT (checklist: BUILT) | Group rows 32 px: colour bar, number, title, artist, BPM, key (green), time, stars; no checkbox, no Genre column, no Status column |
| LIB-064 | PENDING-AUDIT (checklist: BUILT) | Rows 3 and 12 have the blue-grey selected fill |
| LIB-065 | PENDING-AUDIT (checklist: BUILT) | Header: label "Selected track" and a button "â€º" (accessible name "Collapse panel", tooltip "Collapse panel (Ctrl+B)") |
| LIB-066 | PENDING-AUDIT (checklist: BUILT) | Art placeholder 72 px with "art"; title "Sample track 03"; artist "Artist 03"; line "124 BPM Â· 8A Â· 6:05" |
| LIB-067 | PENDING-AUDIT (checklist: BUILT) | Button "Edit grid and cues" with a blue outline |
| LIB-068 | PENDING-AUDIT (checklist: BUILT) | Waveform preview 64 px high with 90 thin bars, the first 30 blue and the rest lighter blue (accessible name "Waveform preview") |
| LIB-069 | PENDING-AUDIT (checklist: BUILT) | Label "Cues and loops (from Traktor)" |
| LIB-070 | PENDING-AUDIT (checklist: BUILT) | Cue rows 30 px high: chip 1 "Intro" 0:00 (blue); chip 2 "First drop" 1:04 (green); chip 3 "Breakdown" 3:12 (amber); chip L "Loop 16 beats" 4:48 (purple) |
| LIB-071 | PENDING-AUDIT (checklist: BUILT) | Facts in two columns: Genre "Deep house"; Rating "â˜…â˜…â˜…â˜†â˜†" (amber); Added "10 Nov"; Source "Traktor 3.11.1"; File "found, unchanged" (green) |
| LIB-072 | PENDING-AUDIT (checklist: BUILT) | Collapsed panel is a 40 px strip with a button "â€¹" (accessible name "Expand panel", tooltip "Expand panel (Ctrl+B)", blue-grey fill) and the vertical text "Selected track" |
| LIB-073 | PENDING-AUDIT (checklist: BUILT) | The toolbar "â–¥" button and the panel's "â€º" / "â€¹" button both toggle the panel; the state is kept after a restart |
| LIB-074 | PENDING-AUDIT (checklist: BUILT) | With no track selected the panel stays visible and empty, not hidden |
| LIB-RC-001 | PENDING-AUDIT (checklist: BUILT) | Right-clicking a track row in any Library view opens a track menu next to the pointer |
| LIB-RC-002 | PENDING-AUDIT (checklist: BUILT) | Right-clicking one of several ticked rows opens the same menu, and the action applies to all ticked rows |
| LIB-RC-003 | PENDING-AUDIT (checklist: BUILT) | Menu item "Edit grid and cues": opens the Editor (floating, EDF) on that track |
| LIB-RC-004 | PENDING-AUDIT (checklist: BUILT) | Menu item "Add to gigâ€¦": starts the GigAdd flow (see GAD-*) for the track or ticked tracks |
| LIB-RC-005 | PENDING-AUDIT (checklist: BUILT (the gig-list items are on the Gigs page's track menu (GTK-009..011); a Library view never shows a gig list)) | Wherever a gig list is in view, the menu also carries the GigTick items: "Remove from list", "Move to another listâ€¦" (see GTK-009 to GTK-011) |
| LIB-RC-006 | PENDING-AUDIT (checklist: BUILT) | Menu item "Pre-listen": plays the track on the pre-listen output (footer "Pre-listen Â· nothing playing Â· Headphones (cue)" changes to the track) |
| LIB-RC-007 | PENDING-AUDIT (checklist: BUILT) | Menu item "Show in Explorer": opens the file's folder in Windows Explorer with the file selected |
| LIB-RC-008 | PENDING-AUDIT (checklist: BUILT (track_menu.rs, export_page.rs: the chosen songs open as a "Chosen songs" list in What)) | Menu item "Exportâ€¦": opens Export (see EXP-*) with the track or ticked tracks chosen |
| LIB-RC-009 | PENDING-AUDIT (checklist: BUILT) | Item order: Edit grid and cues, Add to gigâ€¦, [gig-list items when a gig list is in view], Pre-listen, Show in Explorer, Exportâ€¦ ; separator placement: not on a board |
| LIB-RC-010 | PENDING-AUDIT (checklist: BUILT) | Any item whose feature is held (not built yet) is drawn dimmed and does nothing when clicked |
| LIB-RC-011 | PENDING-AUDIT (checklist: BUILT) | The menu uses the shared menu look described above (panel, border, radius, shadow, 30 px items) |
| LIB-RC-012 | PENDING-AUDIT (checklist: BUILT) | Clicking elsewhere, or pressing Escape, closes the menu without doing anything |

### Main (23 rows)

| ID | Status / Evidence | Requirement |
|---|---|---|
| HOM-001 | PENDING-AUDIT (checklist: BUILT) | Top bar is 40 px high: a 14 px dashed square mark placeholder, then the word "Crate" in thin Helvetica Neue 16 px |
| HOM-002 | PENDING-AUDIT (checklist: BUILT) | Top bar right side, in order: a red pill with a red dot reading "Harvesta live · heavy jobs paused"; small button "This laptop · C:\CrateLibrary"; small button "Open Harvesta" |
| HOM-003 | PENDING-AUDIT (checklist: BUILT) | Rail is 80 px wide with tiles 66 x 58, icon above label, in this order: ⌂ "Home", ♪ "Library", ⇩ "Import", ⌕ "Get music", ⚡ "Organise", ▶ "Gigs", ⇪ "Export", ⚙ "Prefs" |
| HOM-004 | PENDING-AUDIT (checklist: BUILT) | The "Home" rail tile is selected (blue-grey fill, white text); the others have grey text and no fill |
| HOM-005 | PENDING-AUDIT (checklist: BUILT) | Rail bottom shows "Edit · View" in small grey text |
| HOM-006 | PENDING-AUDIT (checklist: BUILT) | Footer is 36 px high: a green dot and "Import done: 3,311 of 3,311 tracks, 0 skipped, 14 marked unverified"; then grey "Backup made before import · 27 Nov 13:02"; right-aligned grey "Pre-listen · nothing playing · Headphones (cue)" |
| HOM-007 | PENDING-AUDIT (checklist: BUILT) | Title "Home" in 20 px |
| HOM-008 | PENDING-AUDIT (checklist: BUILT) | Grey sub text "C:\CrateLibrary · Crate opens here" |
| HOM-009 | PENDING-AUDIT (checklist: BUILT) | Right side holds one primary (blue) button "Open Library" |
| HOM-010 | PENDING-AUDIT (checklist: BUILT) | Card 1 label "LIBRARY"; big line "3,311 tracks"; line "14 unverified"; sub "3 files missing"; small button "Open Missing files" |
| HOM-011 | PENDING-AUDIT (checklist: BUILT) | Card 2 label "INBOX"; big line "12 new arrivals"; line "since the last import"; sub "from Soulseek and folders"; small button "Open Inbox" |
| HOM-012 | PENDING-AUDIT (checklist: BUILT) | Card 3 label "NEXT GIG · 6 DEC"; big line "Sample wedding and party"; line "9 playlists · 212 tracks"; sub "4 things to fix before the gig"; small button "Open the gig" |
| HOM-013 | HELD-OK (pending independent audit; checklist: HELD) | Card 4 label "WANT LIST"; big line "7 tracks"; line "2 found, waiting to download"; sub "Soulseek search ready"; small button "Open want list" |
| HOM-014 | HELD-OK (pending independent audit; checklist: HELD) | Card 5 label "DEVICES"; big line "3 of 4 online"; line "Mini PC 4,020 · Carbon 2,870"; sub "Gig laptop offline"; small button "Open device list" |
| HOM-015 | PENDING-AUDIT (checklist: BUILT) | Card 6 label "LAST IMPORT"; big line "27 Nov 13:02"; line "3,311 of 3,311, 0 skipped"; sub "backup made before import"; small button "Open the report" |
| HOM-016 | PENDING-AUDIT (checklist: BUILT) | A card below the grid with the label "Recently added" and five rows (name, second text, key and BPM, right-aligned age) |
| HOM-017 | HELD-OK (pending independent audit; checklist: HELD) | Row 1: "Sample track 03 × Sample track 12 (Mashup)" / "rendered from a mashup" / "124 · 8A" / "today" |
| HOM-018 | PENDING-AUDIT (checklist: BUILT) | Row 2: "Sample track 12" / "Artist 12" / "8A · 125" / "yesterday" |
| HOM-019 | PENDING-AUDIT (checklist: BUILT) | Row 3: "Sample track 27" / "Artist 27" / "9A · 123" / "yesterday" |
| HOM-020 | PENDING-AUDIT (checklist: BUILT) | Row 4: "Sample track 08" / "Artist 08" / "7A · 125" / "2 days ago" |
| HOM-021 | PENDING-AUDIT (checklist: BUILT) | Row 5: "Sample track 31" / "Artist 31" / "8B · 124" / "2 days ago" |
| HOM-022 | PENDING-AUDIT (checklist: BUILT) | Crate opens on this page (Home) and Home is first in the rail |
| HOM-023 | PENDING-AUDIT (checklist: BUILT) | When a card or Recently added has no data it shows the empty version listed in EMP-001 to EMP-007 |

### Mashup (59 rows)

| ID | Status / Evidence | Requirement |
|---|---|---|
| MSH-001 | PENDING-AUDIT (checklist: BUILT (src/mashup.rs, src/app/mashup_page.rs; hooks in HOOKS.md)) | Top bar 40 px high: mark placeholder, wordmark "Crate" (thin Helvetica), right side red pill "Harvesta live · heavy jobs paused", small buttons "This laptop · C:\CrateLibrary" and "Open Harvesta" |
| MSH-002 | PENDING-AUDIT (checklist: BUILT (src/mashup.rs, src/app/mashup_page.rs; hooks in HOOKS.md)) | Left rail 80 px wide with tiles Home, Library, Import, Get music, Organise, Gigs, Export, Prefs and "Edit · View" at the bottom |
| MSH-003 | PENDING-AUDIT (checklist: BUILT (src/mashup.rs, src/app/mashup_page.rs; hooks in HOOKS.md)) | Footer 36 px high: green dot "Import done: 3,311 of 3,311 tracks, 0 skipped, 14 marked unverified", "Backup made before import · 27 Nov 13:02", right "Pre-listen · nothing playing · Headphones (cue)" |
| MSH-004 | PENDING-AUDIT (checklist: BUILT (src/mashup.rs, src/app/mashup_page.rs; hooks in HOOKS.md)) | Mashup has no rail tile; it opens from "Start a mashup" in Organise / Library |
| MSH-005 | PENDING-AUDIT (checklist: BUILT (src/mashup.rs, src/app/mashup_page.rs; hooks in HOOKS.md)) | Page header 64 px: title "Mashup" and sub "Layer tracks and their stems on lanes, trim, split, loop and shape the volume of each block, then render a new track" |
| MSH-006 | PENDING-AUDIT (checklist: BUILT (src/mashup.rs, src/app/mashup_page.rs; hooks in HOOKS.md)) | Header right buttons in order: "Play pair", "Save mashup", "Render" (primary), "Back to Library" |
| MSH-007 | PENDING-AUDIT (checklist: BUILT (src/mashup.rs, src/app/mashup_page.rs; hooks in HOOKS.md)) | Project strip: label "Project", name "Untitled mashup" |
| MSH-008 | PENDING-AUDIT (checklist: BUILT (src/mashup.rs, src/app/mashup_page.rs; hooks in HOOKS.md)) | Project strip: "Tempo" "124.00 BPM" and "Key" "8A" |
| MSH-009 | PENDING-AUDIT (checklist: BUILT (src/mashup.rs, src/app/mashup_page.rs; hooks in HOOKS.md)) | Project strip note "Sample track 12: +0.8% tempo, key matches" |
| MSH-010 | PENDING-AUDIT (checklist: BUILT (src/mashup.rs, src/app/mashup_page.rs; hooks in HOOKS.md)) | Project strip note "Sources untouched · the result is a new file in Crate's folder" |
| MSH-011 | PASS (observed in crate-v05-mashup-stems.png @ 1920x1080) | Tracks row: label "Tracks", pills "● Sample track 03" and "● Sample track 12", small button "+ Add track from the Library", sub "or drag one in · 5 partners suggested: 94% 8A, 91% 9A…" |
| MSH-012 | PENDING-AUDIT (checklist: BUILT (src/mashup.rs, src/app/mashup_page.rs; hooks in HOOKS.md)) | Tracks row right legend: "M mute · S solo · ↻ loops · dashed = copy" |
| MSH-013 | PENDING-AUDIT (checklist: BUILT (src/mashup.rs, src/app/mashup_page.rs; hooks in HOOKS.md)) | Tool strip: label "Tool" and a segmented switch (aria "Timeline tool") with "⌖ Select", "✂ Split", "∿ Volume" |
| MSH-014 | PENDING-AUDIT (checklist: BUILT (src/mashup.rs, src/app/mashup_page.rs; hooks in HOOKS.md)) | Default active tool is "∿ Volume" |
| MSH-015 | PENDING-AUDIT (checklist: BUILT (src/mashup.rs, src/app/mashup_page.rs; hooks in HOOKS.md)) | Clicking a tool makes it active (highlighted) and changes the hint and the overlays on the timeline |
| MSH-016 | PENDING-AUDIT (checklist: BUILT (src/mashup.rs, src/app/mashup_page.rs; hooks in HOOKS.md)) | Select active: hint reads "Drag a block to move it. Drag an edge to shorten it, or pull it out to show more of the track: the music keeps its speed." |
| MSH-017 | PENDING-AUDIT (checklist: BUILT (src/mashup.rs, src/app/mashup_page.rs; hooks in HOOKS.md)) | Select active: white 9 px edge handles with a grip line on both edges of the "chorus" block, tooltip/label "bars 33–64 · 32 bars" |
| MSH-018 | PENDING-AUDIT (checklist: BUILT (src/mashup.rs, src/app/mashup_page.rs; hooks in HOOKS.md)) | Select active: hatched dashed strip left of the "chorus" block (left 41 %, width 9 %) labelled "more of the track" |
| MSH-019 | PENDING-AUDIT (checklist: BUILT (src/mashup.rs, src/app/mashup_page.rs; hooks in HOOKS.md) (test: msh_019_dragging_moves_a_block_and_the_edges_trim_without_stretching; hook CRATE_SHOT_MASHUP_AFTER=move\|trim)) | Select: dragging a block moves it; dragging an edge shortens it; pulling an edge out shows more of the track at the same speed (trim, not stretch) |
| MSH-020 | PENDING-AUDIT (checklist: BUILT (src/mashup.rs, src/app/mashup_page.rs; hooks in HOOKS.md)) | Split active: hint reads "Click a block to cut it in two at that point. It snaps to the bar." |
| MSH-021 | PENDING-AUDIT (checklist: BUILT (src/mashup.rs, src/app/mashup_page.rs; hooks in HOOKS.md)) | Split active: white dashed vertical cut line at 75 % (bar 49) across the Sample track 03 lanes with tag "✂ Split at bar 49" |
| MSH-022 | PENDING-AUDIT (checklist: BUILT (src/mashup.rs, src/app/mashup_page.rs; hooks in HOOKS.md) (test: splitting_a_block_cuts_it_at_the_bar_and_keeps_the_music_in_place; hook CRATE_SHOT_MASHUP_AFTER=split)) | Split: clicking a block cuts it in two, snapped to the bar |
| MSH-023 | PENDING-AUDIT (checklist: BUILT (src/mashup.rs, src/app/mashup_page.rs; hooks in HOOKS.md)) | Volume active: hint reads "Click a block's line to add a point, drag a point to change the level, right-click a point to remove it." |
| MSH-024 | PENDING-AUDIT (checklist: BUILT (src/mashup.rs, src/app/mashup_page.rs; hooks in HOOKS.md)) | Volume active: a volume line with white round 9 px point handles on every block |
| MSH-025 | PENDING-AUDIT (checklist: BUILT (src/mashup.rs, src/app/mashup_page.rs; hooks in HOOKS.md)) | Volume active: the picked block's points carry dB labels "0 dB", "0 dB", "-9 dB", "-9 dB", "0 dB", "0 dB" |
| MSH-026 | PENDING-AUDIT (checklist: BUILT (src/mashup.rs, src/app/mashup_page.rs; hooks in HOOKS.md) (test: msh_026_a_point_is_added_in_order_and_removed_and_the_curve_follows; hook CRATE_SHOT_MASHUP_AFTER=point_add\|point_remove)) | Volume: click on a block's line adds a point; drag changes the level; right-click removes a point |
| MSH-027 | PENDING-AUDIT (checklist: BUILT (src/mashup.rs, src/app/mashup_page.rs; hooks in HOOKS.md)) | Timeline left column 210 px with header "Bars · snap to bar" |
| MSH-028 | PENDING-AUDIT (checklist: BUILT (src/mashup.rs, src/app/mashup_page.rs; hooks in HOOKS.md)) | Bar ruler across 64 bars with labels "1", "9", "17", "25", "33", "41", "49", "57" |
| MSH-029 | PENDING-AUDIT (checklist: BUILT (src/mashup.rs, src/app/mashup_page.rs; hooks in HOOKS.md)) | Two track groups, each a header row then four stem lanes (Vocals green, Drums red, Bass amber, Other purple); each lane has a 210 px left cell with lane name and small "M" and "S" buttons |
| MSH-030 | PENDING-AUDIT (checklist: BUILT (src/mashup.rs, src/app/mashup_page.rs; hooks in HOOKS.md)) | Group header 1: "Sample track 03" with "▾", pill "124 BPM · 8A", chips "tempo: project" and "key: project" |
| MSH-031 | PENDING-AUDIT (checklist: BUILT (src/mashup.rs, src/app/mashup_page.rs; hooks in HOOKS.md)) | Sample track 03 Vocals: block "verse 1" (left 25 %, width 18.75 %) and dashed lighter block "copy" (left 62.5 %, width 18.75 %) |
| MSH-032 | PENDING-AUDIT (checklist: BUILT (src/mashup.rs, src/app/mashup_page.rs; hooks in HOOKS.md)) | Sample track 03 Drums: blocks at left/width 0/12.5 (label "intro", badge "↻ ×2"), 12.5/18, 30.9/19.1, 56.25/43.75 |
| MSH-033 | PENDING-AUDIT (checklist: BUILT (src/mashup.rs, src/app/mashup_page.rs; hooks in HOOKS.md)) | Sample track 03 Bass: blocks 12.5/37.5 and 56.25/31.25 |
| MSH-034 | PENDING-AUDIT (checklist: BUILT (src/mashup.rs, src/app/mashup_page.rs; hooks in HOOKS.md)) | Sample track 03 Other: one block 0/50 |
| MSH-035 | PENDING-AUDIT (checklist: BUILT (src/mashup.rs, src/app/mashup_page.rs; hooks in HOOKS.md)) | Group header 2: "Sample track 12" with "▾", pill "123 BPM · 8A", chips "tempo +0.8%" and "key 0" |
| MSH-036 | PENDING-AUDIT (checklist: BUILT (src/mashup.rs, src/app/mashup_page.rs; hooks in HOOKS.md)) | Sample track 12 Vocals: "S" button amber-filled (soloed); selected block "chorus" (left 50 %, width 50 %) |
| MSH-037 | PENDING-AUDIT (checklist: BUILT (src/mashup.rs, src/app/mashup_page.rs; hooks in HOOKS.md)) | Sample track 12 Drums: "M" button red-filled (muted); hatched block labelled "muted" across the lane |
| MSH-038 | PENDING-AUDIT (checklist: BUILT (src/mashup.rs, src/app/mashup_page.rs; hooks in HOOKS.md)) | Sample track 12 Bass: block 56.25/43.75 |
| MSH-039 | PENDING-AUDIT (checklist: BUILT (src/mashup.rs, src/app/mashup_page.rs; hooks in HOOKS.md)) | Sample track 12 Other: blocks 37.5/12.5 and 75/25 (label "hook", badge "↻ ×4") |
| MSH-040 | PENDING-AUDIT (checklist: BUILT (src/mashup.rs, src/app/mashup_page.rs; hooks in HOOKS.md)) | Blocks are filled in the stem colour at about 19 %; blocks not selected are drawn at 55 % opacity |
| MSH-041 | PENDING-AUDIT (checklist: BUILT (src/mashup.rs, src/app/mashup_page.rs; hooks in HOOKS.md)) | Transport row: "⏮" (Start), "▶" (Play), "■" (Stop), "↻" (Loop), time "0:42.6", sub "bar 22.1" |
| MSH-042 | PASS (observed in crate-v05-mashup-stems.png @ 1920x1080) | Selection summary reads "Selected: Sample track 12 · Vocals · bars 33–64" |
| MSH-043 | PENDING-AUDIT (checklist: BUILT (src/mashup.rs, src/app/mashup_page.rs; hooks in HOOKS.md)) | Selection buttons: "Split at playhead", "Loop ×4", "Copy", "Repeat", "Delete" |
| MSH-044 | PENDING-AUDIT (checklist: BUILT (src/mashup.rs, src/app/mashup_page.rs; hooks in HOOKS.md)) | Right panel 340 px "Selected clip" (aria-label "Selected clip") with collapse button "›" (aria "Collapse panel") |
| MSH-045 | PENDING-AUDIT (checklist: BUILT (src/mashup.rs, src/app/mashup_page.rs; hooks in HOOKS.md)) | Panel title "Sample track 12 · Vocals" |
| MSH-046 | PENDING-AUDIT (checklist: BUILT (src/mashup.rs, src/app/mashup_page.rs; hooks in HOOKS.md)) | Property grid: "Source" "Sample track 12"; "Section" "bars 33–64 of the track"; "Position" "bars 33–64 in the mashup"; "Loop" "×1"; "Tempo" "project 124.00 (+0.8%)"; "Key shift" "0 (8A matches)"; "Level" "-3 dB" |
| MSH-047 | PENDING-AUDIT (checklist: BUILT (src/mashup.rs, src/app/mashup_page.rs; hooks in HOOKS.md)) | Panel buttons: "Trim to selection", "Loop ×4", "Copy", "Repeat" |
| MSH-048 | PENDING-AUDIT (checklist: BUILT (src/mashup.rs, src/app/mashup_page.rs; hooks in HOOKS.md)) | Card "Volume curve · 6 points" with small button "Reset to flat" |
| MSH-049 | PENDING-AUDIT (checklist: BUILT (src/mashup.rs, src/app/mashup_page.rs; hooks in HOOKS.md)) | Volume curve rows: "bar 33" "0 dB"; "bar 37" "0 dB"; "bar 41" "-9 dB"; "bar 53" "-9 dB"; "bar 57" "0 dB"; "bar 64" "0 dB" |
| MSH-050 | PENDING-AUDIT (checklist: BUILT (src/mashup.rs, src/app/mashup_page.rs; hooks in HOOKS.md)) | Volume curve sub "Each block has its own curve. Drag a point on the block, or change it here." |
| MSH-051 | PENDING-AUDIT (checklist: BUILT (src/mashup.rs, src/app/mashup_page.rs; hooks in HOOKS.md)) | Card text "Each clip follows the project tempo and key. Override stretch or key shift here when a clip needs its own." |
| MSH-052 | PENDING-AUDIT (checklist: BUILT (src/mashup.rs, src/app/mashup_page.rs; hooks in HOOKS.md)) | Green card after Render: "✓" "After Render: added to Library as a new track", name "Sample track 03 × Sample track 12 (Mashup)", sub "It has its own metadata, stems, preparation and cues, like any song. The project file stays reopenable.", buttons "Open in Library" and primary "Prepare" |
| MSH-053 | PENDING-AUDIT (checklist: BUILT (src/mashup.rs, src/app/mashup_page.rs; hooks in HOOKS.md)) | Label "Finish the mashup" |
| MSH-054 | PENDING-AUDIT (checklist: BUILT (src/mashup.rs, src/app/mashup_page.rs; hooks in HOOKS.md)) | Card "1. Save mashup" with button "Save mashup" and sub "The project file: lanes, clips, loops and settings. Reopen it later to keep working." |
| MSH-055 | PENDING-AUDIT (checklist: BUILT (src/mashup.rs, src/app/mashup_page.rs; hooks in HOOKS.md)) | Card "2. Render" with primary button "Render" and sub "Mixes down to one stereo file, a new track in the Crate folder linked "made from"." |
| MSH-056 | PENDING-AUDIT (checklist: BUILT (src/mashup.rs, src/app/mashup_page.rs; hooks in HOOKS.md)) | Option "Also render stems" with sub "A stem version is made at the same time, next to the stereo file." |
| MSH-057 | PENDING-AUDIT (checklist: BUILT (src/mashup.rs, src/app/mashup_page.rs; hooks in HOOKS.md)) | Closing sub "Sources untouched. The stereo file appears in the Library and in Harvesta like any track." |
| MSH-058 | PENDING-AUDIT (checklist: BUILT (src/mashup.rs, src/app/mashup_page.rs; hooks in HOOKS.md) (test: msh_058_the_render_is_listed_in_the_library_as_an_ordinary_track; hook CRATE_SHOT_MASHUP_LIBRARY=1)) | The rendered track is listed in the Library as an ordinary track; source tracks are unchanged |
| MSH-059 | PENDING-AUDIT (checklist: BUILT (src/mashup.rs, src/app/mashup_page.rs; hooks in HOOKS.md) (test: msh_059_a_mashup_project_is_not_in_the_library_or_in_an_export)) | A mashup project is not exported to DJ apps and is not played live |

### NewGig (20 rows)

| ID | Status / Evidence | Requirement |
|---|---|---|
| NGG-001 | PENDING-AUDIT (checklist: BUILT) | behind: see GIG (Gigs page, full size) |
| NGG-002 | PENDING-AUDIT (checklist: BUILT) | A scrim covers the Gigs page: near-black at 62 % opacity |
| NGG-003 | PENDING-AUDIT (checklist: BUILT) | Dialog (aria-label "New gig from a template") is 1160 px wide at x380 y150, radius 12, with a shadow |
| NGG-004 | PENDING-AUDIT (checklist: BUILT) | Dialog title "New gig" with sub "Start from a template or from a past gig" |
| NGG-005 | PENDING-AUDIT (checklist: BUILT) | Left column label "BASIS" (460 px), radio-style choices, exactly one selected |
| NGG-006 | PENDING-AUDIT (checklist: BUILT) | Choice "Wedding" is selected: blue border, selected fill, filled check ✓; right text "15 h · used 6 times"; chips Warm-up, Afternoon, Evening, Peak time |
| NGG-007 | PENDING-AUDIT (checklist: BUILT) | Choice "Club night": right text "6 h · used 7 times"; chips Opening, Main, Closing |
| NGG-008 | PENDING-AUDIT (checklist: BUILT) | Choice "Birthday": right text "6 h · used 3 times"; chips Arrival, Party, Late |
| NGG-009 | PENDING-AUDIT (checklist: BUILT) | Choice "Martin and Jenna's wedding": right text "a past gig, as a basis"; chips Warm-up, Afternoon, Evening, Peak time |
| NGG-010 | PENDING-AUDIT (checklist: BUILT) | Choice "Blank": right text "start from nothing"; chip "One slot" |
| NGG-011 | PENDING-AUDIT (checklist: BUILT) | Right column label "DETAILS"; field "Gig name" holds "Sample party" |
| NGG-012 | PENDING-AUDIT (checklist: BUILT) | Field "Date" holds "20 Dec" |
| NGG-013 | PENDING-AUDIT (checklist: BUILT) | Field "Venue" holds "Sample venue" |
| NGG-014 | PENDING-AUDIT (checklist: BUILT) | Sub "Slots from the template. Rename, add, remove or reorder them in the gig." |
| NGG-015 | PENDING-AUDIT (checklist: BUILT) | Slot colour strip, 12 px high: blue, green, orange, red, flex 3/4/4/4 |
| NGG-016 | PENDING-AUDIT (checklist: BUILT) | Slot chips with coloured dot: "Warm-up · 12:00 – 15:00"; "Afternoon · 15:00 – 19:00"; "Evening · 19:00 – 23:00"; "Peak time · 23:00 – 03:00" |
| NGG-017 | PENDING-AUDIT (checklist: BUILT) | Ticked checkbox "Copy the track lists too (not just the slots)" |
| NGG-018 | PENDING-AUDIT (checklist: BUILT) | Footer note "Nothing is changed in the template or in the past gig." |
| NGG-019 | PENDING-AUDIT (checklist: BUILT) | Footer buttons: "Cancel", primary "Create gig" |
| NGG-020 | PENDING-AUDIT (checklist: BUILT) | Choosing another Basis changes the slot chips and the slot list on the right (not drawn) |

### Organise (34 rows)

| ID | Status / Evidence | Requirement |
|---|---|---|
| ORG-001 | PENDING-AUDIT (checklist: BUILT) | Top bar is 40 px high: a 14 px dashed square mark placeholder, then the word "Crate" in thin Helvetica Neue 16 px |
| ORG-002 | PENDING-AUDIT (checklist: BUILT) | Top bar right side, in order: a red pill with a red dot reading "Harvesta live · heavy jobs paused"; small button "This laptop · C:\CrateLibrary"; small button "Open Harvesta" |
| ORG-003 | PENDING-AUDIT (checklist: BUILT) | Rail is 80 px wide with tiles 66 x 58, icon above label, in this order: ⌂ "Home", ♪ "Library", ⇩ "Import", ⌕ "Get music", ⚡ "Organise", ▶ "Gigs", ⇪ "Export", ⚙ "Prefs" |
| ORG-004 | PENDING-AUDIT (checklist: BUILT) | The "Organise" rail tile is selected (blue-grey fill, white text); the others have grey text and no fill |
| ORG-005 | PENDING-AUDIT (checklist: BUILT) | Rail bottom shows "Edit · View" in small grey text |
| ORG-006 | PENDING-AUDIT (checklist: BUILT) | Footer is 36 px high: a green dot and "Import done: 3,311 of 3,311 tracks, 0 skipped, 14 marked unverified"; then grey "Backup made before import · 27 Nov 13:02"; right-aligned grey "Pre-listen · nothing playing · Headphones (cue)" |
| ORG-007 | PENDING-AUDIT (checklist: BUILT) | Title "Organise"; sub "Smart playlists, MyTag, related tracks and the To play list" |
| ORG-008 | PENDING-AUDIT (checklist: BUILT (src/related.rs, src/to_play.rs, organise_page.rs)) | Right buttons "Update live" and primary "Save smart playlist" |
| ORG-009 | PENDING-AUDIT (checklist: BUILT) | Header "Smart playlist"; name field "Deep, 124-128, 4+ stars" 280 px wide; right-aligned green pill "211 tracks match" |
| ORG-010 | PENDING-AUDIT (checklist: BUILT) | Line "Match", small button "all", then "of these" |
| ORG-011 | PENDING-AUDIT (checklist: BUILT) | Rule 1: field "BPM" (160 px), operator "between" (140 px), value "124 and 128" (200 px), remove button "×" (accessible name "Remove rule") |
| ORG-012 | PENDING-AUDIT (checklist: BUILT) | Rule 2: "Rating", "at least", "4 stars", remove button "×" |
| ORG-013 | PENDING-AUDIT (checklist: BUILT) | Rule 3: "Genre", "is", "deep house", remove button "×" |
| ORG-014 | PENDING-AUDIT (checklist: BUILT) | Small buttons "+ Rule" and "+ Group (any of)" |
| ORG-015 | PENDING-AUDIT (checklist: BUILT) | Sub text: Same as search: bpm:124-128 rating:>=4 genre:"deep house" (mytag:peak OR energy:>=7) |
| ORG-016 | PENDING-AUDIT (checklist: BUILT) | Header "MyTag"; right sub "3 tracks selected · tap to tag, Alt-click to filter" |
| ORG-017 | PENDING-AUDIT (checklist: BUILT) | Tag pills 28 px high in order: "peak", "opener", "vocal", "dub", "closer", "warm", "sing-along" |
| ORG-018 | PENDING-AUDIT (checklist: BUILT) | Small buttons "+" and "+ Tag group" after the pills |
| ORG-019 | PENDING-AUDIT (checklist: BUILT (src/related.rs, src/to_play.rs, organise_page.rs)) | Header "Related to Sample track 03"; sub "124 BPM · 8A"; right small button "Start a mashup" |
| ORG-020 | PENDING-AUDIT (checklist: BUILT (src/related.rs, src/to_play.rs, organise_page.rs)) | Five rows with match percent (blue), title, key (green), BPM (grey) and a "▶" button (accessible name "Pre-listen") |
| ORG-021 | PASS (observed in scratch/check-org.png @ 1440x800) | Row 1: 94% / Sample track 12 / 8A / 124 |
| ORG-022 | PASS (observed in scratch/check-org.png @ 1440x800) | Row 2: 91% / Sample track 27 / 9A / 123 |
| ORG-023 | PASS (observed in scratch/check-org.png @ 1440x800) | Row 3: 88% / Sample track 08 / 7A / 125 |
| ORG-024 | PASS (observed in scratch/check-org.png @ 1440x800) | Row 4: 85% / Sample track 31 / 8B / 124 |
| ORG-025 | PASS (observed in scratch/check-org.png @ 1440x800) | Row 5: 80% / Sample track 19 / 8A / 126 |
| ORG-026 | PENDING-AUDIT (checklist: BUILT (src/related.rs, src/to_play.rs, organise_page.rs)) | Header label "To play", "4 tracks" and a button "›" (accessible name "Collapse panel", tooltip "Collapse panel (Ctrl+B)") |
| ORG-027 | PENDING-AUDIT (checklist: BUILT (src/related.rs, src/to_play.rs, organise_page.rs)) | Sub "What you mean to play next; shared with Harvesta." |
| ORG-028 | PASS (observed in scratch/check-org.png @ 1440x800) | Row 1 (38 px): drag handle ⋮⋮, purple bar, "Sample track 07", "7A · 127" |
| ORG-029 | PASS (observed in scratch/check-org.png @ 1440x800) | Row 2: ⋮⋮, green bar, "Sample track 10", "9B · 128" |
| ORG-030 | PASS (observed in scratch/check-org.png @ 1440x800) | Row 3: ⋮⋮, purple bar, "Sample track 13", "9A · 124" |
| ORG-031 | PASS (observed in scratch/check-org.png @ 1440x800: Sample track 16 shows 9A 127 + test org_031) | Row 4: ⋮⋮, blue bar, "Sample track 16", "9A · 127" |
| ORG-032 | PENDING-AUDIT (checklist: BUILT (src/related.rs, src/to_play.rs, organise_page.rs)) | Label "Palettes"; text "Drop tracks into a colour while you dig; then build the night." |
| ORG-033 | PENDING-AUDIT (checklist: BUILT (src/related.rs, src/to_play.rs, organise_page.rs)) | Five 28 px colour squares in order: blue, green, amber, purple, red |
| ORG-034 | PENDING-AUDIT (checklist: BUILT) | Empty Smart playlist shows "No rules yet. Add a rule to see matching tracks." and empty MyTag "No tags yet" (see EMP-010 to EMP-013) |

### Preferences (51 rows)

| ID | Status / Evidence | Requirement |
|---|---|---|
| PRF-001 | PENDING-AUDIT (checklist: BUILT) | Top bar, 40 px: dashed 14 px square placeholder, then the word "Crate" in Helvetica Light 16 px |
| PRF-002 | PENDING-AUDIT (checklist: BUILT) | Top bar right side, in order: red pill with dot "Harvesta live · heavy jobs paused"; small button "This laptop · C:\CrateLibrary"; small button "Open Harvesta" |
| PRF-003 | PENDING-AUDIT (checklist: BUILT) | Left rail, 80 px, items in order: Home, Library, Import, Get music, Organise, Gigs, Export, Prefs; "Edit · View" at the bottom; "Prefs" shown selected (selected background, white text), the rest muted |
| PRF-004 | PENDING-AUDIT (checklist: BUILT) | Footer, 36 px: green dot + "Import done: 3,311 of 3,311 tracks, 0 skipped, 14 marked unverified"; "Backup made before import · 27 Nov 13:02"; right-aligned "Pre-listen · nothing playing · Headphones (cue)" |
| PRF-005 | PENDING-AUDIT (checklist: BUILT) | Page title bar 64 px: title "Preferences" (20 px) |
| PRF-006 | PENDING-AUDIT (checklist: BUILT) | Subtitle reads exactly "Crate and Harvesta share one library" |
| PRF-007 | PENDING-AUDIT (checklist: BUILT) | Right of the title bar: primary button "Done" |
| PRF-008 | PASS (observed in scratch/check-prefs.png @ 1440x800: zero scrollbars, all 8 cards fit cleanly) | Eight cards in a two-column grid, all shown at once |
| PRF-009 | PENDING-AUDIT (checklist: BUILT) | Card "Harvesta and this library" sub text: "Crate builds and curates your library. Harvesta loads the same library to play from, so a playlist, cue or grid changed in either one is the same everywhere." |
| PRF-010 | PENDING-AUDIT (checklist: BUILT) | Row "Library" shows "C:\CrateLibrary" |
| PRF-011 | PENDING-AUDIT (checklist: BUILT (version number not shown: not recorded anywhere in the library)) | Row "Harvesta" shows "1.1.1 on this laptop · uses this library" and a green pill "connected" |
| PRF-012 | PENDING-AUDIT (checklist: BUILT) | Row "While Harvesta is playing" shows a switch (on) and grey "heavy jobs pause on their own" |
| PRF-013 | PENDING-AUDIT (checklist: BUILT) | Card "Pre-listen audio" sub text: "Where Crate plays a track when you press ▶ in the table or the editor. Usually your headphones." |
| PRF-014 | PASS (observed in scratch/check-prefs.png @ 1440x800: open Output dropdown constrained inside window) | Row "Output" with drop-down (340 px) "Headphones: laptop headphone socket (default) ▾" |
| PRF-015 | PENDING-AUDIT (checklist: BUILT) | Row "Volume" with slider (200 px, 60% filled) and "-6 dB" |
| PRF-016 | PENDING-AUDIT (checklist: BUILT) | Row "Check" with small button "Play a test sound" |
| PRF-017 | PENDING-AUDIT (checklist: BUILT (usage 0 GB / 0 tracks: no stems exist; limits and warn choices are the simplest set)) | Card "Stems storage" sub text: "Stems are never made for every song. You make them yourself. Crate watches the space they use and warns you before C: fills up." |
| PRF-018 | PENDING-AUDIT (checklist: BUILT (usage 0 GB / 0 tracks: no stems exist; limits and warn choices are the simplest set)) | Usage bar (10 px high, 64% filled) and grey line "Stems use 38.6 GB of your 60 GB limit · 412 tracks have stems · C: has 410 GB free" |
| PRF-019 | PENDING-AUDIT (checklist: BUILT (usage 0 GB / 0 tracks: no stems exist; limits and warn choices are the simplest set)) | Row "Make stems automatically" with drop-down (160 px) "Never ▾" |
| PRF-020 | PENDING-AUDIT (checklist: BUILT (usage 0 GB / 0 tracks: no stems exist; limits and warn choices are the simplest set)) | Row "Limit for stems" with drop-down "60 GB ▾" |
| PRF-021 | PENDING-AUDIT (checklist: BUILT (usage 0 GB / 0 tracks: no stems exist; limits and warn choices are the simplest set)) | Row "Warn me at" with drop-down "80% of the limit ▾" |
| PRF-022 | PENDING-AUDIT (checklist: BUILT) | Card "Soulseek account" sub text: "Sign in once and Crate stays connected for Get music. Your password is kept by Windows, not in Crate's files." |
| PRF-023 | PENDING-AUDIT (checklist: BUILT) | Row "User name" with field (240 px) "sample_user" |
| PRF-024 | PENDING-AUDIT (checklist: BUILT) | Row "Connect when Crate starts" with a switch (on) |
| PRF-025 | PENDING-AUDIT (checklist: BUILT) | Row "Sharing" with drop-down (240 px) "Share only what you choose ▾" |
| PRF-026 | DIMMED-OK (pending independent audit; checklist: DIMMED (feature not built)) | Card "Other devices" sub text: "Open another computer's library over your own network, copy tracks between them, and keep chosen playlists in sync. Nothing goes through the internet." |
| PRF-027 | DIMMED-OK (pending independent audit; checklist: DIMMED (feature not built)) | Row "Mini PC" with green pill "online" and grey "4,020 tracks" |
| PRF-028 | DIMMED-OK (pending independent audit; checklist: DIMMED (feature not built)) | Row "Carbon" with green pill "online" and grey "2,870 tracks" |
| PRF-029 | DIMMED-OK (pending independent audit; checklist: DIMMED (feature not built)) | Row "Gig laptop" with plain pill "offline" and grey "syncs when back on your network" |
| PRF-030 | PENDING-AUDIT (checklist: BUILT) | Card "Import, export and mashups" sub text: "Defaults for Import, Export and Render. You can still change them each time." |
| PRF-031 | PENDING-AUDIT (checklist: BUILT) | Row "Music files on import" with drop-down (300 px) "Copy into the Crate library ▾" |
| PRF-032 | PENDING-AUDIT (checklist: BUILT) | Row "Track already in Crate: cues" with drop-down "Keep both ▾" |
| PRF-033 | PENDING-AUDIT (checklist: BUILT) | Row "Track already in Crate: grids" with drop-down "Keep mine ▾" |
| PRF-034 | PENDING-AUDIT (checklist: BUILT) | Row "Rendered mashups go to" with drop-down "C:\CrateLibrary\Mashups ▾" |
| PRF-035 | PENDING-AUDIT (checklist: BUILT) | Card "External audio editor" sub text: "Used for "Open in editor" when a job is too big for Crate's built-in editing. Crate never bundles these apps." |
| PRF-036 | PENDING-AUDIT (checklist: BUILT) | Row "After editing, bring the result back as" with drop-down (300 px) "A new file, linked "edited from" ▾" |
| PRF-037 | PENDING-AUDIT (checklist: BUILT) | Small button "Find editors already installed on this computer" |
| PRF-038 | PENDING-AUDIT (checklist: BUILT) | Card "Library" sub text: "How Crate shows things in the library. This changes only what you see: your files and tags are not touched." |
| PRF-039 | PENDING-AUDIT (checklist: BUILT) | Row "Key notation" with drop-down (300 px) "Camelot (default) ▾" |
| PRF-040 | PENDING-AUDIT (checklist: BUILT) | Grey line "The same key in each: Camelot 8A · Open Key 1m · Musical Am" |
| PRF-041 | PENDING-AUDIT (checklist: BUILT) | Static board: drop-downs and switches are drawn closed, switches on where stated above |
| PRF-042 | PENDING-AUDIT (checklist: BUILT) | Aside, 260 px wide at the left of the page, full height from the top bar to the footer, panel colour, 1 px line on its right edge; 12 px padding, items 36 px high with 2 px between |
| PRF-043 | PENDING-AUDIT (checklist: BUILT) | Aside item 1 reads "Harvesta and this library", 13 px, the first item is selected (selected row colour, white text); a click selects it and scrolls to its card |
| PRF-044 | PENDING-AUDIT (checklist: BUILT) | Aside item 2 reads "Pre-listen audio", 13 px, light grey text, no fill; a click selects it and scrolls to its card |
| PRF-045 | PENDING-AUDIT (checklist: BUILT) | Aside item 3 reads "Stems storage", 13 px, light grey text, no fill; a click selects it and scrolls to its card |
| PRF-046 | PENDING-AUDIT (checklist: BUILT) | Aside item 4 reads "Soulseek account", 13 px, light grey text, no fill; a click selects it and scrolls to its card |
| PRF-047 | PENDING-AUDIT (checklist: BUILT) | Aside item 5 reads "Other devices", 13 px, light grey text, no fill; a click selects it and scrolls to its card |
| PRF-048 | PENDING-AUDIT (checklist: BUILT) | Aside item 6 reads "External audio editor", 13 px, light grey text, no fill; a click selects it and scrolls to its card |
| PRF-049 | PENDING-AUDIT (checklist: BUILT) | Aside item 7 reads "Import, export and mashups", 13 px, light grey text, no fill; a click selects it and scrolls to its card |
| PRF-050 | PENDING-AUDIT (checklist: BUILT) | Aside item 8 reads "Library", 13 px, light grey text, no fill; a click selects it and scrolls to its card |
| PRF-051 | PENDING-AUDIT (checklist: BUILT) | Cards sit to the right of the aside in two columns, each 756 px wide at 1920 px, 20 px apart both ways, 24 px from the title bar and the edges |

### Recordings (24 rows)

| ID | Status / Evidence | Requirement |
|---|---|---|
| REC-001 | PENDING-AUDIT (checklist: BUILT) | Top bar is 40 px high: a 14 px dashed square mark placeholder, then the word "Crate" in thin Helvetica Neue 16 px |
| REC-002 | PENDING-AUDIT (checklist: BUILT) | Top bar right side, in order: a red pill with a red dot reading "Harvesta live · heavy jobs paused"; small button "This laptop · C:\CrateLibrary"; small button "Open Harvesta" |
| REC-003 | PENDING-AUDIT (checklist: BUILT) | Rail is 80 px wide with tiles 66 x 58, icon above label, in this order: ⌂ "Home", ♪ "Library", ⇩ "Import", ⌕ "Get music", ⚡ "Organise", ▶ "Gigs", ⇪ "Export", ⚙ "Prefs" |
| REC-004 | PENDING-AUDIT (checklist: BUILT) | The "Library" rail tile is selected (blue-grey fill, white text); the others have grey text and no fill |
| REC-005 | PENDING-AUDIT (checklist: BUILT) | Rail bottom shows "Edit · View" in small grey text |
| REC-006 | PENDING-AUDIT (checklist: BUILT) | Footer is 36 px high: a green dot and "Import done: 3,311 of 3,311 tracks, 0 skipped, 14 marked unverified"; then grey "Backup made before import · 27 Nov 13:02"; right-aligned grey "Pre-listen · nothing playing · Headphones (cue)" |
| REC-007 | PENDING-AUDIT (checklist: BUILT) | Mode buttons "Tracks", "Recordings" (selected), "Sounds" |
| REC-008 | PENDING-AUDIT (checklist: BUILT (list rows from the WAV files in <library>Recordings, newest first, with date, name and length; the place is not known: Harvesta writes none; recordings.rs tests)) | Label "Recordings"; row ● "22 Nov, Sample venue" 3:12:40 (selected) |
| REC-009 | PENDING-AUDIT (checklist: BUILT (list rows from the WAV files in <library>Recordings, newest first, with date, name and length; the place is not known: Harvesta writes none; recordings.rs tests)) | Row ● "15 Nov, Sample club" 2:05:10 |
| REC-010 | PENDING-AUDIT (checklist: BUILT (list rows from the WAV files in <library>Recordings, newest first, with date, name and length; the place is not known: Harvesta writes none; recordings.rs tests)) | Row ● "8 Nov, rehearsal" 48:22 |
| REC-011 | DIMMED-OK (pending independent audit; checklist: DIMMED (no source data yet: title and sub line built, the place is not known)) | Title "Recordings"; sub "Tracklist · 22 Nov, Sample venue" |
| REC-012 | DIMMED-OK (pending independent audit; checklist: DIMMED (no source data yet: drawn as on the board, empty or dimmed; Harvesta writes no tracklist or waveform data)) | Buttons in order: "Open in editor", "Save .cue sheet", "Export as MP3 for sharing", primary "Make a playlist from it" |
| REC-013 | DIMMED-OK (pending independent audit; checklist: DIMMED (no source data yet: drawn as on the board, empty or dimmed; Harvesta writes no tracklist or waveform data)) | Waveform panel 90 px high with about 190 blue bars of varying height (accessible name "Recording waveform") |
| REC-014 | DIMMED-OK (pending independent audit; checklist: DIMMED (no source data yet: drawn as on the board, empty or dimmed; Harvesta writes no tracklist or waveform data)) | Tracklist card with columns "Time" 100 px, "Title", "Artist", "Key" 80 px |
| REC-015 | DIMMED-OK (pending independent audit; checklist: DIMMED (no source data yet: drawn as on the board, empty or dimmed; Harvesta writes no tracklist or waveform data)) | Row 1: 00:00 / Sample track 01 / Artist 01 / 8A |
| REC-016 | DIMMED-OK (pending independent audit; checklist: DIMMED (no source data yet: drawn as on the board, empty or dimmed; Harvesta writes no tracklist or waveform data)) | Row 2: 06:41 / Sample track 02 / Artist 02 / 9A |
| REC-017 | DIMMED-OK (pending independent audit; checklist: DIMMED (no source data yet: drawn as on the board, empty or dimmed; Harvesta writes no tracklist or waveform data)) | Row 3: 13:50 / Sample track 03 / Artist 03 / 8A |
| REC-018 | DIMMED-OK (pending independent audit; checklist: DIMMED (no source data yet: drawn as on the board, empty or dimmed; Harvesta writes no tracklist or waveform data)) | Row 4: 19:55 / Sample track 07 / Artist 07 / 7A |
| REC-019 | DIMMED-OK (pending independent audit; checklist: DIMMED (no source data yet: drawn as on the board, empty or dimmed; Harvesta writes no tracklist or waveform data)) | Row 5: 26:40 / Sample track 10 / Artist 10 / 9B |
| REC-020 | DIMMED-OK (pending independent audit; checklist: DIMMED (no source data yet: drawn as on the board, empty or dimmed; Harvesta writes no tracklist or waveform data)) | Cells after Time are grey |
| REC-021 | PENDING-AUDIT (checklist: BUILT) | Header label "Recording" and a button "›" (accessible name "Collapse panel", tooltip "Collapse panel (Ctrl+B)") |
| REC-022 | DIMMED-OK (pending independent audit; checklist: DIMMED (no source data yet: Date, Length and Format from the file; Place and Tracks found drawn as "–")) | Facts: Date "22 Nov"; Place "Sample venue"; Length "3:12:40"; Tracks found "41 of 44"; Format "WAV 24-bit" |
| REC-023 | PENDING-AUDIT (checklist: BUILT) | Card text "Drag a recording onto a Remix Deck in Harvesta, or into Forage." |
| REC-024 | PENDING-AUDIT (checklist: BUILT) | With no recordings the tree shows "No recordings yet" and the tracklist "Select a recording to see its tracks" (see EMP-018, EMP-019) |

### System (43 rows)

| ID | Status / Evidence | Requirement |
|---|---|---|
| SYS-001 | PENDING-AUDIT (checklist: BUILT) | Top bar, rail and footer drawn as on every board (see Main): top bar 40, rail 80, footer 36 |
| SYS-002 | DIMMED-OK (pending independent audit; checklist: DIMMED (no design-system page in the app: the tokens live in theme.rs; the board is a reference sheet)) | Rail shows Home first (selected, no drag handle), then Library, Import, Get music, Organise, Gigs, Export each with a drag handle "⋮⋮" at the tile's top-left, then Prefs last (no handle), "Edit · View" at the bottom |
| SYS-003 | DIMMED-OK (pending independent audit; checklist: DIMMED (no design-system page in the app: the tokens live in theme.rs; the board is a reference sheet) (test sys_003_019_to_041_the_sheet_carries_every_board_text; view CRATE_SHOT_VIEW=system)) | Main area is three cards in a 3-column grid, 24 px gap, 28 px padding: "Colour", "Type, space, shape", "Controls" |
| SYS-004 | PENDING-AUDIT (checklist: BUILT) | Colour card row: swatch 36x24 in #0E0F12, name "bg", hex "#0E0F12", role "App ground" |
| SYS-005 | PENDING-AUDIT (checklist: BUILT) | Colour card row: swatch 36x24 in #15171B, name "bar", hex "#15171B", role "Bars, table head" |
| SYS-006 | PENDING-AUDIT (checklist: BUILT) | Colour card row: swatch 36x24 in #121418, name "panel", hex "#121418", role "Panels, sidebars" |
| SYS-007 | PENDING-AUDIT (checklist: BUILT) | Colour card row: swatch 36x24 in #1E2127, name "raise", hex "#1E2127", role "Buttons, inputs" |
| SYS-008 | PENDING-AUDIT (checklist: BUILT) | Colour card row: swatch 36x24 in #262930, name "line", hex "#262930", role "Dividers" |
| SYS-009 | PENDING-AUDIT (checklist: BUILT) | Colour card row: swatch 36x24 in #30343C, name "line2", hex "#30343C", role "Control borders" |
| SYS-010 | PENDING-AUDIT (checklist: BUILT) | Colour card row: swatch 36x24 in #E8E9EB, name "text", hex "#E8E9EB", role "Text" |
| SYS-011 | PENDING-AUDIT (checklist: BUILT) | Colour card row: swatch 36x24 in #B9BDC4, name "text2", hex "#B9BDC4", role "Secondary text" |
| SYS-012 | PENDING-AUDIT (checklist: BUILT) | Colour card row: swatch 36x24 in #8A8F98, name "muted", hex "#8A8F98", role "Labels, hints" |
| SYS-013 | PENDING-AUDIT (checklist: BUILT) | Colour card row: swatch 36x24 in #4C9AFF, name "accent", hex "#4C9AFF", role "Accent" |
| SYS-014 | PENDING-AUDIT (checklist: BUILT) | Colour card row: swatch 36x24 in #1D3A66, name "accentfill", hex "#1D3A66", role "Accent fill" |
| SYS-015 | PENDING-AUDIT (checklist: BUILT) | Colour card row: swatch 36x24 in #1D2A3D, name "sel", hex "#1D2A3D", role "Selected row" |
| SYS-016 | PENDING-AUDIT (checklist: BUILT) | Colour card row: swatch 36x24 in #5CC98A, name "ok", hex "#5CC98A", role "Good" |
| SYS-017 | PENDING-AUDIT (checklist: BUILT) | Colour card row: swatch 36x24 in #E3C06A, name "warn", hex "#E3C06A", role "Attention" |
| SYS-018 | PENDING-AUDIT (checklist: BUILT) | Colour card row: swatch 36x24 in #F28B82, name "danger", hex "#F28B82", role "Problem" |
| SYS-019 | PENDING-AUDIT (checklist: BUILT (test sys_003_019_to_041_the_sheet_carries_every_board_text; view CRATE_SHOT_VIEW=system)) | Type card: "Page title 20 / 500" at 20 px weight 500 |
| SYS-020 | PENDING-AUDIT (checklist: BUILT (test sys_003_019_to_041_the_sheet_carries_every_board_text; view CRATE_SHOT_VIEW=system)) | Type card: "Section title 15 / 500" at 15 px weight 500 |
| SYS-021 | PASS (observed in cargo test --release sys_021_inter_is_embedded_and_is_the_first_body_font) | Type card: "Body 13 / 400, Inter" at 13 px |
| SYS-022 | PENDING-AUDIT (checklist: BUILT (test sys_003_019_to_041_the_sheet_carries_every_board_text; view CRATE_SHOT_VIEW=system)) | Type card: "Secondary 12 · muted on dark, 5.5:1 or better" at 12 px muted |
| SYS-023 | PENDING-AUDIT (checklist: BUILT (test sys_003_019_to_041_the_sheet_carries_every_board_text; view CRATE_SHOT_VIEW=system)) | Type card: "Label 11, capitals" in 11 px uppercase label style |
| SYS-024 | PENDING-AUDIT (checklist: BUILT (test sys_003_019_to_041_the_sheet_carries_every_board_text; view CRATE_SHOT_VIEW=system)) | Type card: "Crate wordmark, thin Helvetica" in Helvetica Neue Light 16 |
| SYS-025 | PENDING-AUDIT (checklist: BUILT (test sys_003_019_to_041_the_sheet_carries_every_board_text; view CRATE_SHOT_VIEW=system)) | Type card table row "Spacing" "4 · 8 · 12 · 16 · 24" |
| SYS-026 | PENDING-AUDIT (checklist: BUILT (test sys_003_019_to_041_the_sheet_carries_every_board_text; view CRATE_SHOT_VIEW=system)) | Type card table row "Radius" "6 small · 8 controls · 10 cards · 12 windows" |
| SYS-027 | PENDING-AUDIT (checklist: BUILT (test sys_003_019_to_041_the_sheet_carries_every_board_text; view CRATE_SHOT_VIEW=system)) | Type card table row "Control height" "26 small · 32 standard · 36 search" |
| SYS-028 | PENDING-AUDIT (checklist: BUILT (test sys_003_019_to_041_the_sheet_carries_every_board_text; view CRATE_SHOT_VIEW=system)) | Type card table row "Shell" "top bar 40 · rail 80 · panel 340 · footer 36" |
| SYS-029 | PENDING-AUDIT (checklist: BUILT (test sys_003_019_to_041_the_sheet_carries_every_board_text; view CRATE_SHOT_VIEW=system)) | Type card table row "Page header" "64, title 20, actions right" |
| SYS-030 | DIMMED-OK (pending independent audit; checklist: DIMMED (no design-system page in the app: the tokens live in theme.rs; the board is a reference sheet) (test sys_003_019_to_041_the_sheet_carries_every_board_text; view CRATE_SHOT_VIEW=system)) | Controls card: buttons "Secondary", primary "Primary", small "Small", icon button "≡" (aria-label "Icon") |
| SYS-031 | DIMMED-OK (pending independent audit; checklist: DIMMED (no design-system page in the app: the tokens live in theme.rs; the board is a reference sheet) (test sys_003_019_to_041_the_sheet_carries_every_board_text; view CRATE_SHOT_VIEW=system)) | Controls card: chip "key:8A ×" |
| SYS-032 | DIMMED-OK (pending independent audit; checklist: DIMMED (no design-system page in the app: the tokens live in theme.rs; the board is a reference sheet) (test sys_003_019_to_041_the_sheet_carries_every_board_text; view CRATE_SHOT_VIEW=system)) | Controls card: pills green "checked", amber "attention", red "problem" |
| SYS-033 | DIMMED-OK (pending independent audit; checklist: DIMMED (no design-system page in the app: the tokens live in theme.rs; the board is a reference sheet) (test sys_003_019_to_041_the_sheet_carries_every_board_text; view CRATE_SHOT_VIEW=system)) | Controls card: two toggles, one on, one off |
| SYS-034 | DIMMED-OK (pending independent audit; checklist: DIMMED (no design-system page in the app: the tokens live in theme.rs; the board is a reference sheet) (test sys_003_019_to_041_the_sheet_carries_every_board_text; view CRATE_SHOT_VIEW=system)) | Controls card: checked checkbox "✓" with "Checked", empty checkbox with "Unchecked" |
| SYS-035 | DIMMED-OK (pending independent audit; checklist: DIMMED (no design-system page in the app: the tokens live in theme.rs; the board is a reference sheet) (test sys_003_019_to_041_the_sheet_carries_every_board_text; view CRATE_SHOT_VIEW=system)) | Controls card: amber notice with ⓘ reading "Notice, attention (amber)" |
| SYS-036 | DIMMED-OK (pending independent audit; checklist: DIMMED (no design-system page in the app: the tokens live in theme.rs; the board is a reference sheet) (test sys_003_019_to_041_the_sheet_carries_every_board_text; view CRATE_SHOT_VIEW=system)) | Controls card: green notice with 🔒 reading "Notice, reassurance (green), e.g. read only" |
| SYS-037 | DIMMED-OK (pending independent audit; checklist: DIMMED (no design-system page in the app: the tokens live in theme.rs; the board is a reference sheet) (test sys_003_019_to_041_the_sheet_carries_every_board_text; view CRATE_SHOT_VIEW=system)) | Controls card: choice row (round ✓, selected fill, blue border) reading "Choice row (one of several)" |
| SYS-038 | DIMMED-OK (pending independent audit; checklist: DIMMED (no design-system page in the app: the tokens live in theme.rs; the board is a reference sheet) (test sys_003_019_to_041_the_sheet_carries_every_board_text; view CRATE_SHOT_VIEW=system)) | Controls card: segmented switch "List" (on), "Columns", "Covers", "Grouped" |
| SYS-039 | DIMMED-OK (pending independent audit; checklist: DIMMED (no design-system page in the app: the tokens live in theme.rs; the board is a reference sheet) (test sys_003_019_to_041_the_sheet_carries_every_board_text; view CRATE_SHOT_VIEW=system)) | Controls card: input showing "Input with text" |
| SYS-040 | DIMMED-OK (pending independent audit; checklist: DIMMED (no design-system page in the app: the tokens live in theme.rs; the board is a reference sheet) (test sys_003_019_to_041_the_sheet_carries_every_board_text; view CRATE_SHOT_VIEW=system)) | Controls card: progress bar filled to 60 % |
| SYS-041 | DIMMED-OK (pending independent audit; checklist: DIMMED (no design-system page in the app: the tokens live in theme.rs; the board is a reference sheet) (test sys_003_019_to_041_the_sheet_carries_every_board_text; view CRATE_SHOT_VIEW=system)) | Controls card note: "Right panels: › in the header collapses to a 40 px strip with ‹ and a vertical label. Ctrl+B toggles. Home first and Preferences last in the rail, neither hideable; right-click the rail to customise. No channel letters, no version tags in any label." |
| SYS-042 | PENDING-AUDIT (checklist: BUILT) | In the app, right panels collapse with › to a 40 px strip with ‹ and a vertical label, and Ctrl+B toggles |
| SYS-043 | PENDING-AUDIT (checklist: BUILT) | In the app no label carries a channel letter or version tag |

