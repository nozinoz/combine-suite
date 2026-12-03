# Editor: inventory

Checklist DEV3 builds against. The board Editor.dc.html is the standard (the Editor on its own, "his, content unchanged"; 1440 px wide, floats over the Library in EditorFloating); wording is verbatim. Properties: `startWithStems` (boolean, default false) starts with stems already separated.

## Initial state (script)
1. Zoom 16 beats (zoom steps 4, 8, 16, 32, 64; start index 2); selected cue pad = index 1 (cue 2); grid unlocked; metronome on; jump step = "4" (index 2); loop size = "4" (index 3); active tab = Track info; stems none (or done and stem view on when startWithStems); no mute, no solo; look-up off (source Discogs); preset Club / CDJ; effect "Fade out" selected; target stem "vocals"; spectral off; audio mode off.
2. Zoom window starts at beat 128 of 752 total beats. Playhead (red #FF5A4E, 2 px) at 40 % of the zoomed section. Time readout "1:06.4", "bar 34.2".

## A. Title bar (38 px, #15171B)
1. Drag handle bar (32x4, #3A3F48), aria-hidden.
2. "Sample track 03" (medium), "Artist 03" (text2), "124.00 BPM · 8A · 6:05" (muted 12 px).
3. Amber dot + "edited in Crate only" (tooltip "Changes stay in Crate. The music file is not touched.").
4. Right group, normal mode: "Edit audio" (waveform icon, blue-line border; enters audio mode), "Open in Audacity ▾" (tooltip "Your chosen external editor, set in Preferences"), "Revert all", primary "Done".
5. Right group, audio mode: label "Editing audio · 3 changes not saved" (blue chip), "Discard", "Back to grid and cues" (both leave audio mode), primary "Save as new file ▾" (leaves audio mode). In audio mode Edit audio, Revert all and Done are hidden.

## B. Audio tools toolbar (audio mode only; role toolbar "Audio tools")
Icon buttons 32x30, grouped with 1px separators (no separator after last). Tooltip is "Name (key)".
1. Group Play: Play selection (Space); Loop selection (L); To start (Home).
2. Group Select: Select range (S) shown as active (#24303F, blue border); Select whole bars (B); Zoom to selection (Ctrl+E).
3. Group Edit: Cut (Ctrl+X); Copy (Ctrl+C); Paste (Ctrl+V); Delete (Del); Trim to selection (Ctrl+T); Silence (Ctrl+L).
4. Group History: Undo (Ctrl+Z); Redo (Ctrl+Y).
5. Right hint: "Hover a tool for its name and key · Space plays · Ctrl+Z undoes".

## C. Waveform block (frame #0B0C0F, 1px #262930, radius 8)
1. Overview strip (39 px): 240 bars (blue #3B82F6; grey #5B6B86 between 50 % and 62 %); start trim shade at left 0.6 % with red right edge and label "start 0:02"; end trim shade at right 2 % with red left edge and label "end 5:58" (red-tinted labels); four cue lines (blue, green, amber, purple at beats 0, 128, 192, 136 of 752); a white-outline window rectangle showing the zoomed section (left 128/752, width = N/752, min 0.8 %).
2. Bar ruler (16 px): labels "bar 33", then every 4 beats (zoom 4, 8, 16) or every 16 beats (zoom 32, 64): "bar 33 + b/4".
3. Zoom area (104 px; 230 px in audio mode) in one of three views:
   - Waveform (default): 320 bars (kick = blue #3B82F6, hat = light #9CC1F5, rest #5B6B86).
   - Stem view (needs stems, button "Stems: on"): four lanes (Drums red #F28B82, Bass amber #E3A24A, Vocals green #5CC98A, Other purple #B98CF5), each with label top-left in its colour; muted or non-soloed lanes go grey #3A3F48.
   - Spectral (button "Spectral"): 96 x 16 colour cells, dashed white box (58 %, 20 %, 9 x 22 %), labels "20 kHz" top-left and "100 Hz" bottom-left.
   - Beat grid lines over all views: one per beat (bar lines every 4th: 2 px 50 % white; beat lines 1 px 16 % white); at 64 beats only bar lines.
   - Loop region (purple tint, purple edges) from beat 136, length 8 (cropped to window); hidden in audio mode.
   - Cue flags: for cues 1–3 within the window (cue 4 is the loop and has no flag), vertical line + tag at bottom "n Label" (e.g. "2 First drop"). Hidden in audio mode.
   - Audio mode only: blue selection overlay from 30 % width 25 % with tag "Selection · drag the edges".
   - Playhead red line.
4. Transport row (36 px, #15171B):
   - Buttons: "⏮" (Back to start), "◀◀" (Beat jump back), "▶" (Play, wider), "▶▶" (Beat jump forward), "Cue".
   - "Jump" label + five selectable buttons "1", "2", "4", "16", "32" (selected one #24303F; default "4").
   - "1:06.4" and "bar 34.2".
   - Right group: stems button states — no stems: "Stems" (blue-line, tooltip "No stems yet: press to make high-quality stems"; click = working); working: "Making high-quality stems… 62%" with a 62 % bar and a "skip ahead (mock)" button (finishes, turns stem view on); done: toggle "Stems: on" / "Stems: off" (aria-pressed). Hidden in audio mode.
   - "Spectral" toggle (tooltip "Spectral view: frequency over time"; selected #24303F).
   - Separator, "−" (Zoom out), zoom label "N beats" (4, 8, 16, 32 or 64; min 64 px wide), "+" (Zoom in).

## D. Stem strips (only when stem view is on, not in audio mode)
Four cards in a row (44 px, left border in stem colour): Drums, Bass, Vocals, Other.
1. Label + "bleed" mini-bar (tooltip "Bleed from the other stems"): Drums 18 % green, Bass 30 % green, Vocals 64 % amber, Other 22 % green.
2. "M" mute button (muted = #5A2A2A; aria "Mute <name>"), "S" solo button (solo = #24303F; one solo at a time, click again to clear; aria "Solo <name>").
3. Four dials per stem labelled "HP", "LP", "Gate", "Level" (arc dials; aria "<Stem> <label> <n> percent"). Values: Drums 20/90/10/70, Bass 10/50/0/80, Vocals 45/85/35/60, Other 15/80/0/65.

## E. Tab strip (normal mode; role tablist "Tools")
1. Tabs without stems: "Track info", "Beat grid", "Cue points", "Loops, trim and gain", "Format".
2. Tabs with stems: "Track info", "Beat grid", "Cue points", "Loops, trim and gain", "Stems", "Format".
3. Selected tab #15171B with border; others transparent. Removing stems returns to "Track info".

## F. Tab "Track info"
1. Left column 112 px: image drop box 112x112 dashed, camera icon, text "Song image" / "drop an image here" (aria "Song image, drop a new image here"); buttons "Add image…" and "×" (aria "Remove image", red); note "Kept in Crate. Can be written to the file with the tags."
2. "Look up online" toggle. When on: source buttons "Discogs 96%" (green), "Beatport 88%" (green), "MusicBrainz 41% other version" (amber); selected source highlighted (blue border); button "Accept all empty fields"; hint "Suggestions show beside each field; ✓ to take one". Source suggestions: Discogs: Mix "Original Mix", Album "Sample album", Catalog no. "SMP-003", Producer "Artist 03", Composer "Artist 03", Release "2024-05-10", Track no. "3 / 8" (Remixer empty-string is not offered); Beatport: Mix "Original Mix", Label "Sample label", Release "2024-05-10"; MusicBrainz: Mix "Original", Album "Sample album (Deluxe)". A suggestion shows as a green button "✓ <value>" (tooltip "Suggested from <source>") only when it differs from the current value.
3. Fields grid, 4 columns, label 66 px + input 24 px high. In order (label: value): Title: Sample track 03; Artist: Artist 03; Remixer: (empty); Mix: Original mix; Album: Sample album; Label: Sample label; Catalog no.: SMP-003; Producer: (empty); Genre: Deep house (edited: amber border and amber dot); Release: 2024-05-10; Track no.: 3 / 8; Composer: (empty); Key: 8A · A minor; BPM: 124.00; Rating: ★★★☆☆; Colour: Amber; Comment: vocal at 2:10; Comment 2: (empty); Grouping: Warm-up; Tags: vocal, groovy, sunset (edited: amber border and dot). Edited dot tooltip "edited in Crate only".
4. File column (250 px, left border): heading "File"; rows (label | value): Format | FLAC (lossless); Sample rate | 44.1 kHz; Bit depth | 16-bit; Bitrate | 912 kbps (average); Channels | Stereo; Length | 6:05; File size | 41.6 MB; Location | D:\Music\Sample label\Sample track 03.flac; Added | 10 Nov 2026 · from Traktor; Played | 2 times · last 22 Nov. Buttons "Show in folder" and "Write tags to file…" (amber border; tooltip "A separate choice: Crate keeps edits in its own library unless you write them"). "Write tags to file…" opens the EditorWriteTags dialog.

## G. Tab "Beat grid"
1. Row 1: "BPM" label, "−" (aria "BPM down 0.01"), input "124.00" (66 px), "+" (aria "BPM up 0.01"), "Tap", "÷2", "×2", "×⅔".
2. Row 2: "Move grid", "◀◀" (left a lot), "◀" (left a little), "▶" (right a little), "▶▶" (right a lot), "Downbeat here".
3. Row 3: "Set marker", "Delete marker", "Re-analyse", toggle "Lock grid" / "Grid locked" (selected #24303F), toggle "Metronome on" / "Metronome off" (default on, selected).

## H. Tab "Cue points"
1. Note row (role note, aria "Cue limits in other apps"): "Fits in:" then green chips "Traktor 8 hot cues ✓", "Serato 8 ✓", "Engine DJ 8 ✓", amber chip "Traktor: loop 4 uses a hot cue slot" (tooltip "Loop 4 sits in a hot cue slot; Traktor counts it as a hot cue"), then "· a cue past a limit shows amber here and in exports".
2. Eight pad buttons 40x34: pads 1–4 filled with cue colour (1 blue Intro, 2 green First drop, 3 amber Breakdown, 4 purple Loop 8) with dark number; pads 5–8 empty dashed (aria "Empty hot cue n"); aria "Hot cue n, <label>"; selected pad has a white 2 px border (default pad 2).
3. "Name" input (130 px) with the selected cue's label; "Type" select (options in order: current type, Cue, Fade in, Fade out, Load, Grid, Loop); text "<at> · bar <bar>". Cues: 1 Intro Cue 0:02.0 bar 1.1; 2 First drop Cue 1:04.0 bar 33.1; 3 Breakdown Fade out 3:12.0 bar 49.1; 4 Loop 8 Loop 1:08.0 bar 35.1. Empty pad: name empty, type "Cue", "–" · bar "–".
4. Six colour swatches 18 px (#4C9AFF, #5CC98A, #E3A24A, #B98CF5, #F28B82, #E8E9EB); the cue's colour has a white ring.
5. Buttons "Add at playhead", "Snap to grid", "Delete" (red text).

## I. Tab "Loops, trim and gain"
1. "Loop" label + seven size buttons "1/2", "1", "2", "4", "8", "16", "32" (selected #3A2A55, default "4"), then "In", "Out", "Save as cue".
2. "Trim": "Set start here", "Set end here", "Clear trim".
3. "Gain" input "+1.5 dB" (70 px), button "Auto gain".

## J. Tab "Stems" (only with stems)
Five cards in a row (icon, title, description, items):
1. "Clean up" (green) "Pick a stem, then remove what leaked into it": target toggle buttons "Drums", "Bass", "Vocals", "Other" (default Vocals, one selected, border in stem colour); items "De-bleed", "De-reverb", "De-noise".
2. "Rebuild" (blue) "Separate again, or split finer": "Re-separate selection", "Finer split…", "Move sound to stem…".
3. "Vocal" (amber) "Works on the vocals stem": "Pitch / key ±", "Tune to 8A", "Cut phrase".
4. "Check" (purple) "See and hear the result": "Spectral view", "A/B with original", "Sum check".
5. "Versions" (grey) "Version 2 · cleaned (1 earlier)": "Earlier versions…", "Export stems", "Remove stems" (red; removes stems, turns stem view off, returns to Track info).
6. Line under the editor (right-aligned, muted 10 px, when stems exist and not in audio mode): "Stems separated 27 Nov · HT-Demucs · 16-bit FLAC".

## K. Tab "Format"
Three columns (1.6fr | 1fr | 210 px).
1. Left: heading "Choose a target"; radio group "Format preset", five cards (icon, name, sub, badge); selected card #1D2A3D with border in its colour (default Club / CDJ):
   - "Club / CDJ" "Plays everywhere" — AIFF 16-bit · 44.1 kHz — badge "AIFF · lossless" — 64.4 MB, cut 22 kHz.
   - "Compact" "Small, high quality" — MP3 320 kbps CBR — badge "MP3 · lossy" (amber) — 14.6 MB, cut 20 kHz.
   - "Archive" "Lossless, smallest" — FLAC Level 8 — badge "FLAC · lossless" — 40.2 MB, cut 22 kHz.
   - "Apple" "For Apple devices" — ALAC 16-bit · 44.1 kHz — badge "ALAC · lossless" — 40.9 MB, cut 22 kHz.
   - "Custom" "Pick it yourself" — MP3 320 kbps — badge "MP3 · lossy" — 14.6 MB, cut 20 kHz. Only for Custom: row "Format" select (MP3, AAC, AIFF, WAV, FLAC, ALAC), "Quality" slider 128–320 step 32 (value 320) with "320 kbps", "Rate" select (44.1 kHz, 48 kHz).
2. Middle card "Before and after": verdict at right: "Nothing lost" (green) for lossless or "Some detail above <cut> kHz is lost" (amber) for lossy; 44-bar spectrum (blue up to the cut, grey above) with dashed amber line at the cut; axis "0 Hz", "kept up to <cut> kHz", "22 kHz"; size bars "Now" (blue, full) "41.6 MB" and "After" (green lossless / amber lossy; width = size/41.6 capped 100 %) with the preset size. aria: "Lossy: frequencies above <cut> kHz are cut" or "Lossless: the full range is kept".
3. Right: text "<format> · <quality>" of the preset; "Save as" select (options "New file, linked "converted from"", "Ask each time", "Replace original (backup kept)"); "Apply to" select ("This track", "Selected tracks (12)", "Playlist: 6 Dec warm-up"); note "Tags, image, cues, loops and grid carried over"; primary "Convert in background".

## L. Audio mode body (replaces the tab strip)
1. Selection row: "Selection"; inputs Start "1:30.000", End "1:40.840", Length "10.840 s"; "= 21.5 beats"; checkboxes (both checked) "Snap to beats", "Cues and grid follow edits".
2. Three columns (230 px | flex | 240 px), min height 150:
   - Effects list (nav "Effects"), groups with uppercase names; each item has a dot (blue when selected, default "Fade out"):
     - LEVEL: Fade in, Fade out, Normalise, Gain.
     - TIME AND PITCH: Tempo, Pitch, Reverse.
     - REPAIR: Noise reduction, De-click, Spectral repair.
   - Effect settings (section "Effect settings"): name + description, a 160x60 shape preview curve, sliders (label 90 px, slider, value 60 px). Per effect (desc; params):
     - Fade in: "Gradually raise the start of the selection"; Length 2.0 s; Curve smooth.
     - Fade out: "Gradually lower the end of the selection"; Length 4.0 s; Curve smooth.
     - Normalise: "Raise the level so the loudest peak hits a target"; Target -1.0 dB; Loudness -14 LUFS.
     - Gain: "Make the selection louder or quieter"; Change +1.5 dB.
     - Tempo: "Change speed, keep the pitch"; Change 0 %; Quality high.
     - Pitch: "Change pitch, keep the speed"; Semitones 0; Keep formants on.
     - Reverse: "Play the selection backwards"; no parameters.
     - Noise reduction: "Learn a noise, then remove it"; Reduce by -12 dB; Sensitivity medium.
     - De-click: "Remove clicks and pops"; Strength medium.
     - Spectral repair: "Box a sound in the spectral view and lower it"; Reduce by -18 dB.
     - Buttons: "▶ Preview", primary "Apply to selection"; note "Applies to the selection, or the whole track if nothing is selected".
   - History (section "History"): rows with dots — "Opened Sample track 03" (grey), "Fade in 0:00-0:02", "Cut 1:30-1:40 (repeated bar)", "Normalise to -1.0 dB" (blue dots), "Not saved yet" (amber); footer "Click a step to go back to it".
3. The right-hand "Audio edit" tab-style panel (aGroups) also defined: groups "Edit" (Cut, Copy, Paste, Delete, Silence, Trim to sel.), "Level" (Fade in, Fade out, Normalise, Gain), "Change" (Reverse, Pitch, Tempo), "Repair" (Box reduce, Lasso, De-click), "History" (Undo, Redo) with a Selection side column ("1:30.000 to 1:40.840 · 21.5 beats · drag on the waveform, snaps to beats"; "Spectral view: box a sound to reduce it (-18 dB), guided by the other stems"; "Save as" select "New file, linked "edited from"" / "Replace original (backup kept)"; "3 unsaved audio changes · cues and grid follow the edit"). This panel is defined in the script but "Audio edit" is not among the tab names, so it is not shown on the board.
