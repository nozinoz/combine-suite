# Header at 1000 px with battery and recording dot (HV-289) checklist (RHP)

Same header as RHD with every real element. Option 2 of the board: battery moved into the left group.

Board: board.dc.html. Status values: TODO, BUILT, DIMMED, HELD. Every row starts TODO.

| ID | Item | Where decided | Status |
|---|---|---|---|
| RHP-001 | Battery icon sits in the left group at x 168, left of the MIDI, controller, audio and CPU indicators | 3 Dec HV-289: option 2 "move battery left" | BUILT (ui_master.rs header_status; trace-audit PASS at b2ee6231) |
| RHP-002 | Battery is an outline 21 x 12 px with a small nub, filled to the charge level | 3 Dec HV-289: option 2 "move battery left" | BUILT (ui_master.rs header_status; trace-audit PASS at b2ee6231) |
| RHP-003 | While the charger is connected a plug bolt is drawn on the battery | 3 Dec HV-289: option 2 "move battery left" | BUILT (ui_master.rs header_status; trace-audit PASS at b2ee6231) |
| RHP-004 | When the charge is low a warning mark is drawn on the battery | 3 Dec HV-289: option 2 "move battery left" | BUILT (ui_master.rs header_status; trace-audit PASS at b2ee6231) |
| RHP-005 | Recording dot is 14 px wide, starts at x 748, right of the Layout box, as built today | 3 Dec HV-289: option 2 "move battery left" | BUILT (ui_master.rs header_status; trace-audit PASS at b2ee6231) |
| RHP-006 | Rig box keeps 157 px and the full rig name; Layout box 97 px "Mixer ▾"; meter x 352; clock x 583; nothing dropped | 3 Dec HV-289: option 2 "move battery left" | BUILT (ui_master.rs header_status; trace-audit PASS at b2ee6231) |
| RHP-007 | While recording, the elapsed time follows the dot where it fits at the window width | 3 Dec HV-289 (recording-time ruling, Strategy) | BUILT (ui_master.rs header_status; trace-audit PASS at b2ee6231) |
| RHP-008 | Where the elapsed time does not fit beside the dot at 1000 px it is shown in the dot's tooltip only | 3 Dec HV-289 (recording-time ruling, Strategy) | BUILT (ui_master.rs header_status; trace-audit PASS at b2ee6231) |
| RHP-009 | Left group order from the left: battery, then the existing indicators; right group x 765 to 1000 unchanged | 3 Dec HV-289: option 2 "move battery left" | BUILT (battery first, indicators after; the right group is unchanged from today) |
| RHP-010 | In the 704 px window the Rig menu stays in the Controller Manager only, as built | 3 Dec HV-289: option 2 | BUILT (ui_master.rs header_status; trace-audit PASS at b2ee6231) |
