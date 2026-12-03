# Controller recognition in the Your controllers table (HV-283) checklist (RCG)

Chosen frames only: S2 (badge in Status with the connection line below) and U3 (the row opens a short note with the offer). S1, S3, U1, U2 were not chosen. The HV-282 driver link (A2) is in the Driver version cell.

Board: board.dc.html. Status values: TODO, BUILT, DIMMED, HELD. Every row starts TODO.

| ID | Item | Where decided | Status |
|---|---|---|---|
| RCG-001 | Table columns in order: "Controller", "Unit and serial", "Status", "Decks", "Driver version" | 30 Nov HV-283: S2 and U3; "HV-283 approved." Later decision wins: the "Decks" column after Status is DKA-001 (1 Dec HV-286, W2: its own Decks column), shown in every view of this table. | BUILT (ui_addctl.rs badge / note_line, controller_check.rs; tests) |
| RCG-002 | Status cell is a badge on the first line and the connection line below it | 30 Nov HV-283: "S2, a badge in the Status column ... with the connection line below" | BUILT (ui_addctl.rs badge / note_line, controller_check.rs; tests) |
| RCG-003 | Known device with a ready-made mapping: badge "✓ Ready" | 30 Nov HV-283: S2 | BUILT (ui_addctl.rs badge / note_line, controller_check.rs; tests) |
| RCG-004 | On the curated list but no mapping yet: badge "◐ Set up by learning" | 30 Nov HV-283: S2 | BUILT (ui_addctl.rs badge / note_line, controller_check.rs; tests) |
| RCG-005 | On neither list: badge "Not recognised" (never guessed) | 30 Nov HV-283: S2 | BUILT (ui_addctl.rs badge / note_line, controller_check.rs; tests) |
| RCG-006 | Connection line under the badge: "connected" (X1 MK1 row also "connected · decks A+C") | 30 Nov HV-283: S2 | BUILT (the connection line reads "connected"; "decks A+C" moved to the Decks column by DKA-004) |
| RCG-007 | Keyboard row has no badge; it keeps "active" and "not needed" in the Driver version cell | 30 Nov HV-283: board note "The Keyboard row has no class, so it keeps 'active'" | BUILT (ui_addctl.rs badge / note_line, controller_check.rs; tests) |
| RCG-008 | Rows with a ready-made mapping keep the edit pencil "✎" | 30 Nov HV-283: board | BUILT (ui_addctl.rs badge / note_line, controller_check.rs; tests) |
| RCG-009 | Clicking an unrecognised or learn-to-set-up row opens a short note: "Harvesta does not know this controller yet. You can still use it: set it up by learning." | 30 Nov HV-283: "U3 ... clicking an unrecognised or learn-to-set-up row opens a short note" | BUILT (ui_addctl.rs badge / note_line, controller_check.rs; tests) |
| RCG-010 | The note has two buttons: "Set up by learning…" and "Not now" | 30 Nov HV-283: U3 [Set up by learning...] [Not now] | BUILT (ui_addctl.rs badge / note_line, controller_check.rs; tests) |
| RCG-011 | "Set up by learning…" opens the existing add-controller learn path (its words are not redrawn) | 30 Nov HV-283: U3 | BUILT (opens the learn path, now the Controller editor in learn mode) (Shot: --shot-state rcg=learn-open shows the editor in learn mode with the Waiting prompt.) |
| RCG-012 | "Not now" closes the note and changes nothing | 30 Nov HV-283: U3 | BUILT (ui_addctl.rs badge / note_line, controller_check.rs; tests) |
| RCG-013 | Recognition is by port names only; nothing is sent to the controller; one look on demand and at a device change | 30 Nov HV-283: board "How it scans" | BUILT (ui_addctl.rs badge / note_line, controller_check.rs; tests) (Covered by unit test: controller_check the_scan_skips_the_windows_synth_and_labels_each_port; not visible in a render.) || RCG-014 | Driver version cell shows the HV-282 link "Get driver ↗" where the list has an entry, else "—" | 30 Nov HV-282: A2 | BUILT (ui_addctl.rs badge / note_line, controller_check.rs; tests) |
