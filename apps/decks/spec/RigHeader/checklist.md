# Header at 1000 px: Layout, Rig, clock and meter (HV-289) checklist (RHD)

Geometry at a 1000 px window, header 40 px high. Option B of the board. Left and right groups unchanged.

Board: board.dc.html. Status values: TODO, BUILT, DIMMED, HELD. Every row starts TODO.

| ID | Item | Where decided | Status |
|---|---|---|---|
| RHD-001 | Left group in order: menu "☰", "Harvesta", version label showing the running build's own version (the board draws "v1.1.2" as sample; the 1.2 RC shows 1.2.0), then the indicator icons and CPU | 3 Dec HV-289: option B "drop Layout:" | BUILT (the header shows v + the running build's own version, 1.2.0) |
| RHD-002 | Meter starts at x 352 and is 58 px wide | 3 Dec HV-289: option B "drop Layout:" | BUILT (ui_master.rs top_bar; trace-audit PASS at b2ee6231) |
| RHD-003 | Rig box starts at x 418, is 157 px wide, reads "Rig: Booth rig copy ▾" and is the blue accent (#3F85F5) | 3 Dec HV-289: option B "drop Layout:" | BUILT (ui_master.rs top_bar; trace-audit PASS at b2ee6231) |
| RHD-004 | Clock starts at x 583 and is 56 px wide | 3 Dec HV-289: option B "drop Layout:" | BUILT (ui_master.rs top_bar; trace-audit PASS at b2ee6231) |
| RHD-005 | Layout box starts at x 648, is 97 px wide and reads "Mixer ▾" only; the word "Layout:" is not shown | 3 Dec HV-289: option B "drop Layout:" | BUILT (ui_master.rs top_bar; trace-audit PASS at b2ee6231) |
| RHD-006 | Right group ends at x 1000: "▤ ⚙ ⚭ ⓘ ⛶" icons, unchanged from today | 3 Dec HV-289: option B "drop Layout:" | BUILT (unchanged from today as the row says: the icon group keeps Traktor's 55 px for its logo at the right edge; the board's "x 1000" is the window edge) |
| RHD-007 | Nothing overlaps or covers the meter or the clock; none is hidden at 1000 px | 3 Dec HV-289: option B (supersedes the Rig box 130 px and the hide-below-1470 rulings) | BUILT (ui_master.rs top_bar; trace-audit PASS at b2ee6231) |
| RHD-008 | The Rig box shows the whole rig name (no truncation at 1000 px) | 3 Dec HV-289: option B | BUILT (ui_master.rs top_bar; trace-audit PASS at b2ee6231) |
| RHD-009 | In the 704 px window the Rig menu is not in the header; it stays in the Controller Manager only | 3 Dec HV-289: option B | BUILT (ui_master.rs top_bar; trace-audit PASS at b2ee6231) |
