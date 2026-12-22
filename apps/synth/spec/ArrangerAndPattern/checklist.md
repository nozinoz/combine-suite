# Arranger, Ideas & Pattern Editor: Checklist (`ARR`, `PAT`)

Source baseline: Maschine `3.4.1` (`TopLevel.txt`, `Arranger.txt`, `GroupPanel.txt`, `PatternEditor.txt`, `Metrics.txt`) and user reference screenshots. All rows start `TODO`.

| ID | Item | Reference Metric / Token | Status |
|---|---|---|---|
| ARR-001 | Top Song/Ideas panel supports resizable height (`min-height: 147`, `max-height: 600`, presets `167 / 255 / 343`) | `Bar#m_pSongPanel` (`TopLevel.txt`), `$metricSongPanelHeight: 280` | TODO |
| ARR-002 | Left vertical toggle rail (`Arranger` vs `Ideas` view switch) sits beside the scene matrix | Icon rail on left edge of Song/Ideas panel (Screenshot 1) | TODO |
| ARR-003 | Ideas Space header shows `Scene 1`, `Scene 2`, `Scene 3` color-accented tabs (`32 px` height, `12 px` medium font) and `+` add button | `ArrangerHeader` `height: 32`, `font-size: 12` (`Arranger.txt`, Screenshot 1) | TODO |
| ARR-004 | Ideas matrix displays Group columns (`A1 Group A1`, `B1 Group B1`, `C1 Group C1`, `D1 Group D1`, `+`) with color-coded bottom footers and pattern slot cells (`Pattern 1`, empty slots) | Color-coded Group cards & highlighted active pattern pill (Screenshot 1) | TODO |
| ARR-005 | Arranger timeline mode renders `18 px` bar/beat ruler (`SongTimeline`), `1 px` white playhead, and loop-region highlight | `height: 18`, `playhead width: 1` white (`Arranger.txt`) | TODO |
| PAT-001 | Middle Slot Strip header shows `MASTER | GROUP | SOUND` tabs, active entity title (`Sound 5`), search icon, and `+` insert slot button | Vertical left sidebar (`Sampler` / `Plugin` icons) + slot chip (`#323232`) (Screenshot 1) | TODO |
| PAT-002 | Lower Group/Pattern panel (`min-height: 340`) splits into `163 px` Sound List column and Pattern/Timeline canvas separated by `1 px` black splitter | `Bar#m_pColumnsManager` `width: 163`, `Bar#m_pGroupPanel` `min-height: 340` (`TopLevel.txt`, `GroupPanel.txt`) | TODO |
| PAT-003 | Sound List header shows active Group dropdown (`Group A1`), Pad/Group view icon, Keyboard/Piano-roll toggle icon, and `1..16` Sound rows (`24 px` row height) | `$sizeTrackHeight: 24`, color bar on selected Sound (`Sound 5`), active pad/keyboard highlight (Metrics.txt, Screenshots 1 & 2) | TODO |
| PAT-004 | Keyboard mode displays vertical octave piano-key strip (`C1..C5` labeled `1..5`) alongside Sound rows (Screenshot 1 vs Screenshot 2) | Contrast between Screenshot 1 (Keyboard strip visible) and Screenshot 2 (Group/Pad view) | TODO |
| PAT-005 | Pattern timeline shows `39 px` header (`Pattern 1`, `Start: 1:1:1`, `Length: Auto`), bar/beat gridlines (`rgb(21,21,21)` / `rgb(37,37,37)`), and dashed/solid playhead | `ClipEditorHeader` `height: 39`, `min-height: 188` upper (`PatternEditor.txt`, `TopLevel.txt`) | TODO |
| PAT-006 | `7 px` horizontal splitter (`1 px` visible line) separates Note Grid from Modulation/Velocity lane (`min-height: 61`) | `Splitter#m_modulationSplitter` `height: 7`, `m_modulationBody` `min-height: 61` (`PatternEditor.txt`, `TopLevel.txt`) | TODO |
| PAT-007 | Lower-left modulation sidebar has target selector (`Velocity` `0..127` + `+` lane), grid quantization selector (`# 1/16`), and step-edit pencil toggle | Matches Screenshot 1–2 bottom-left footer | TODO |
