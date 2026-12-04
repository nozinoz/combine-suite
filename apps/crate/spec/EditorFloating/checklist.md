# EditorFloating checklist (EDF)

The Editor as a floating window over the Library. Approved ROADMAP 30 Nov. Static board.

Board: board.dc.html (the standard). Wording: strings.md. Status starts at TODO.

| ID | Item | Where decided | Status |
|---|---|---|---|
| EDF-001 | Full-size Library page sits underneath the window | ROADMAP 30 Nov: Editor floating approved | BUILT |
| EDF-002 | A 62 % near-black scrim covers the whole page | ROADMAP 30 Nov | BUILT |
| EDF-003 | The Editor floats as a window: left 240, top 150, 1440 px wide, max height 880, 1 px #3A3F48 border, 12 px radius, background #111317, content clipped | Q-55 (BACKLOG-v2): "Built as drawn ... No invented strings; rows without real data hidden"; approved ROADMAP 30 Nov | BUILT (left 240, top 150, 12 px radius; width shrinks to fit a narrower window) |
| EDF-004 | The window contains the Editor exactly as on the Editor board (see EDT-*) | ROADMAP 29 Nov: "his Editor ... fixed" | BUILT (left 240, top 150, 12 px radius; width shrinks to fit a narrower window) |
| EDF-005 | A caption chip above the window (left 240, top 112) reads "Opened from Edit grid and cues Â· floats over the library Â· Esc or Done closes it" (12 px, text2, 92 % bar colour, line2 border, 6 px radius). The chip is a board note, not an app element unless wording is later curated | - | BUILT (left 240, top 150, 12 px radius; width shrinks to fit a narrower window) |
| EDF-006 | The window opens from the Library action "Edit grid and cues" | Q-55 (BACKLOG-v2): "Built as drawn ... No invented strings; rows without real data hidden"; approved ROADMAP 30 Nov | BUILT |
| EDF-007 | The Library stays visible but dimmed behind the window | Q-55 (BACKLOG-v2): "Built as drawn ... No invented strings; rows without real data hidden"; approved ROADMAP 30 Nov | BUILT |
| EDF-008 | Esc closes the window | Q-55 (BACKLOG-v2): "Built as drawn ... No invented strings; rows without real data hidden"; approved ROADMAP 30 Nov · test: `edf_008_esc_closes_the_editor_window` | BUILT |
| EDF-009 | The Editor's "Done" button closes the window | Q-55 (BACKLOG-v2): "Built as drawn ... No invented strings; rows without real data hidden"; approved ROADMAP 30 Nov · test: `edf_009_done_and_esc_close_through_one_function_and_clear_the_dialog` | BUILT |
| EDF-010 | The window keeps its position when reopened | Q-55 done: "the window floats, opens and closes as drawn, and keeps its position" · test: `edf_010_the_window_opens_at_the_same_place_every_time` | BUILT |
