# Mashup: inventory

Checklist DEV3 builds against. The board Mashup.dc.html is the standard (lanes timeline, "a small DAW page"; the other models MashupB and MashupC are not chosen); wording is verbatim. Mashup is not yet built in the app.

## Shell
1. Top bar 40 px: mark placeholder, "Crate"; right: red pill "Harvesta live · heavy jobs paused", small buttons "This laptop · C:\CrateLibrary", "Open Harvesta".
2. Left rail 80 px: Home ⌂, Library ♪, Import ⇩, Get music ⌕, Organise ⚡, Gigs ▶, Export ⇪, Prefs ⚙, bottom "Edit · View" (Mashup is reached from Library / Organise "Start a mashup", it has no rail tile).
3. Footer 36 px: green dot "Import done: 3,311 of 3,311 tracks, 0 skipped, 14 marked unverified"; "Backup made before import · 27 Nov 13:02"; right "Pre-listen · nothing playing · Headphones (cue)".
4. Right panel 340 px "Selected clip" (aria-label "Selected clip"), with collapse button "›" (aria "Collapse panel").

## Page header (64 px)
1. Title "Mashup"; sub "Layer tracks and their stems on lanes, trim, split, loop and shape the volume of each block, then render a new track".
2. Right buttons: "Play pair", "Save mashup", primary "Render", "Back to Library".

## Project strip
1. Label "Project"; name "Untitled mashup".
2. "Tempo" "124.00 BPM"; "Key" "8A".
3. Note: "Sample track 12: +0.8% tempo, key matches".
4. Note: "Sources untouched · the result is a new file in Crate's folder".

## Tracks row
1. Label "Tracks"; pills "● Sample track 03", "● Sample track 12"; small button "+ Add track from the Library"; sub "or drag one in · 5 partners suggested: 94% 8A, 91% 9A…".
2. Right legend: "M mute · S solo · ↻ loops · dashed = copy".

## Tool switch and the three tools (the script state `tool`, default Volume)
1. Label "Tool"; segmented switch (aria "Timeline tool"): "⌖ Select", "✂ Split", "∿ Volume". Clicking a segment makes it the active tool (default "∿ Volume" on).
2. Note beside the switch changes with the tool:
   - Select: "Drag a block to move it. Drag an edge to shorten it, or pull it out to show more of the track: the music keeps its speed."
   - Split: "Click a block to cut it in two at that point. It snaps to the bar."
   - Volume: "Click a block's line to add a point, drag a point to change the level, right-click a point to remove it."
3. Select tool: shows the hatched dashed "more of the track" extension on Sample track 12 Vocals (left 41 %, width 9 %, label "more of the track") and white edge handles (9 px, with grip line) on the "chorus" block.
4. Split tool: shows a white dashed vertical cut line at 75 % (bar 49) across the Sample track 03 lanes with a tag "✂ Split at bar 49".
5. Volume tool: shows white round point handles (9 px) on the lane blocks' volume lines (positions below) and dB labels on Sample track 12 Vocals.

## Timeline
1. Left column 210 px (bar colour) header: "Bars · snap to bar".
2. Bar ruler across the rest (64 bars wide, tick every 8 bars, 12.5 % steps): labels "1", "9", "17", "25", "33", "41", "49", "57".
3. Two track groups, each a header row (bar colour) then four stem lanes; every lane has a left cell (210 px, panel colour) with lane name, small "M" and "S" buttons (24 px wide), then the lane area with blocks (block left/width given in % of the 64 bars; block fill = stem colour at ~19 %; non-selected blocks drawn at 55 % opacity).
4. Group header "Sample track 03" with "▾"; pill "124 BPM · 8A"; chips "tempo: project", "key: project".
   - Vocals (green): block "verse 1" (left 25 %, width 18.75 %); dashed block "copy" (left 62.5 %, width 18.75 %, lighter fill, dashed border). Volume points: block 1 at 0 %, 9 %, 88 %, 100 %; copy at 0 %, 100 %.
   - Drums (red): blocks at left/width 0/12.5 (label "intro", badge "↻ ×2"), 12.5/18, 30.9/19.1, 56.25/43.75; volume points at each block's edges (one block has an extra point at 60 %).
   - Bass (amber): blocks 12.5/37.5 and 56.25/31.25; volume points at edges (second block has an extra point at 70 %).
   - Other (purple): block 0/50; volume points at 0, 20 %, 100 %.
5. Group header "Sample track 12" with "▾"; pill "123 BPM · 8A"; chips "tempo +0.8%", "key 0".
   - Vocals (green): "S" button amber-filled (soloed); block "chorus" (left 50 %, width 50 %), selected, with edge handles in the Select tool; label "bars 33–64 · 32 bars" at 50 % in the Select tool; dB-labelled volume points at left 0 %, 12.9 %, 25.8 %, 64.5 %, 77.4 %, 100 % with labels "0 dB", "0 dB", "-9 dB", "-9 dB", "0 dB", "0 dB"; hatched "more of the track" extension (41 %–50 %) in the Select tool.
   - Drums (red): "M" button red-filled (muted); hatched block labelled "muted" across the lane; volume points at 0 and 100 %.
   - Bass (amber): block 56.25/43.75; volume points at 0 and 100 %.
   - Other (purple): blocks 37.5/12.5 and 75/25 (badge "↻ ×4", label "hook"); volume points at edges.
6. Lane block labels shown on the board: "verse 1", "copy", "intro", "chorus", "muted", "hook".

## Transport and selection bar
1. Buttons (30 px, aria): "⏮" (Start), "▶" (Play), "■" (Stop), "↻" (Loop).
2. "0:42.6"; sub "bar 22.1".
3. Selection summary: "Selected: Sample track 12 · Vocals · bars 33–64".
4. Small buttons: "Split at playhead", "Loop ×4", "Copy", "Repeat", "Delete".

## Right panel "Selected clip"
1. Header: label "Selected clip"; collapse "›".
2. Title "Sample track 12 · Vocals".
3. Property grid: "Source" "Sample track 12"; "Section" "bars 33–64 of the track"; "Position" "bars 33–64 in the mashup"; "Loop" "×1"; "Tempo" "project 124.00 (+0.8%)"; "Key shift" "0 (8A matches)"; "Level" "-3 dB".
4. Buttons: "Trim to selection", "Loop ×4", "Copy", "Repeat".
5. Card "Volume curve · 6 points": small button "Reset to flat"; rows "bar 33" "0 dB"; "bar 37" "0 dB"; "bar 41" "-9 dB"; "bar 53" "-9 dB"; "bar 57" "0 dB"; "bar 64" "0 dB"; sub "Each block has its own curve. Drag a point on the block, or change it here."
6. Card: "Each clip follows the project tempo and key. Override stretch or key shift here when a clip needs its own."
7. Green card (after render): "✓" "After Render: added to Library as a new track"; track name "Sample track 03 × Sample track 12 (Mashup)"; sub "It has its own metadata, stems, preparation and cues, like any song. The project file stays reopenable."; buttons "Open in Library", primary "Prepare".
8. Label "Finish the mashup":
   - Card "1. Save mashup" with button "Save mashup" and sub "The project file: lanes, clips, loops and settings. Reopen it later to keep working."
   - Card "2. Render" with primary button "Render", sub "Mixes down to one stereo file, a new track in the Crate folder linked "made from"."; option "Also render stems" with sub "A stem version is made at the same time, next to the stereo file."
   - Sub: "Sources untouched. The stereo file appears in the Library and in Harvesta like any track."

## Behaviour
1. Only the tool switch is interactive on the board (Select / Split / Volume), as listed above; everything else is drawn static.
2. Rules in the wording: Split snaps to the bar; pulling a block out shows more of the track at the same speed; volume curve per block, point add/drag/right-click remove; each clip follows project tempo and key unless overridden; sources are untouched; Render makes one new stereo track (optionally also stems) linked "made from".
