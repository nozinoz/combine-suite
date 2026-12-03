# Your controllers as a table (HV-281) checklist (TBL)

Option B of the board: a table in Preferences > Controller Manager with a Status column. Option A (no Status column) was not chosen. Real model names are used in this list only.

Board: board.dc.html. Status values: TODO, BUILT, DIMMED, HELD. Every row starts TODO.

| ID | Item | Where decided | Status |
|---|---|---|---|
| TBL-001 | Section "▾ Your controllers" on Preferences > Controller Manager contains a table | 30 Nov HV-281: "option B, a table in Preferences > Controller Manager" | BUILT (ui_addctl.rs; tests the_table_lists_..., the_five_columns_fit_the_default_panel_width) |
| TBL-002 | Columns in order: "Controller", "Unit and serial", "Status", "Decks", "Driver version", then an edit column | 30 Nov HV-281: "Controller / Unit and serial / Status / Driver version / edit" Later decision wins: the "Decks" column after Status is DKA-001 (1 Dec HV-286, W2: its own Decks column), shown in every view of this table. | BUILT (ui_addctl.rs; tests the_table_lists_..., the_five_columns_fit_the_default_panel_width) |
| TBL-003 | Row order: the keyboard first, then the X1 units by unit, then MIDI controllers | 30 Nov HV-281: "keyboard first, then X1 units, then MIDI controllers" | BUILT (ui_addctl.rs; tests the_table_lists_..., the_five_columns_fit_the_default_panel_width) |
| TBL-004 | Keyboard row: "Computer keyboard", "·", Status "active", Driver version "not needed" | 30 Nov HV-281 | BUILT (ui_addctl.rs; tests the_table_lists_..., the_five_columns_fit_the_default_panel_width) |
| TBL-005 | X1 row 1: "Traktor Kontrol X1 MK1", "Unit 1 · SN K0QMMTS7", Status "connected · decks A+C", Driver version "3.4.1" | 28 Nov HV-281: real model name overrides the no-product-names rule for this list | BUILT (Status reads "connected" only: DKA-004, 3 Dec, supersedes "connected - decks A+C"; the driver version is read from the installed driver) |
| TBL-006 | X1 row 2: "Traktor Kontrol X1 MK1", "Unit 2 · SN MX0P8R02", Status "not connected now", Driver version "3.4.1" | 28 Nov HV-281 | BUILT (ui_addctl.rs; tests the_table_lists_..., the_five_columns_fit_the_default_panel_width) |
| TBL-007 | MIDI controller row: "Numark Mixtrack Pro FX", "USB MIDI · no serial", Status "connected", Driver version "—" | 30 Nov HV-281 | BUILT (ui_addctl.rs; tests the_table_lists_..., the_five_columns_fit_the_default_panel_width) |
| TBL-008 | Every row has an edit pencil "✎" that opens that controller's Advanced device setup | 28 Nov HV-281: "An EDIT ICON on each row" | BUILT (X1 and keyboard rows open Advanced device setup; MIDI rows open the Controller editor, HV-285, which supersedes it) |
| TBL-009 | Double-clicking a row does the same as the edit pencil | 28 Nov HV-281: "DOUBLE-CLICK opens that controller's Advanced device setup" | BUILT (same route as the pencil) |
| TBL-010 | A button "+ Add controller" sits below the table and opens the existing three-step flow | 28 Nov HV-281: "An 'Add controller' button below the table" | BUILT (ui_addctl.rs; tests the_table_lists_..., the_five_columns_fit_the_default_panel_width) |
| TBL-011 | Below it a collapsed section "▸ Advanced (Device Setup)" | 30 Nov HV-281 | BUILT (ui_addctl.rs; tests the_table_lists_..., the_five_columns_fit_the_default_panel_width) |
| TBL-012 | Page footer buttons: "Reset Settings to Default", "Import", "Export", "Close" | 30 Nov HV-281 | BUILT (ui_addctl.rs; tests the_table_lists_..., the_five_columns_fit_the_default_panel_width) |
| TBL-013 | A cell with nothing to show: keyboard driver "not needed"; MIDI serial "USB MIDI · no serial"; unreadable driver "—" with the hover text "not read" | 30 Nov HV-281: board "Cells with nothing to show" | BUILT (ui_addctl.rs; tests the_table_lists_..., the_five_columns_fit_the_default_panel_width) |
| TBL-014 | Firmware has no column yet | 28 Nov HV-281: "Firmware comes later" | BUILT (ui_addctl.rs; tests the_table_lists_..., the_five_columns_fit_the_default_panel_width) |
| TBL-015 | In a narrow dialog the Controller column shrinks first (name cut with …); Unit and serial and Driver version keep their width; at very narrow widths the table scrolls sideways inside its box | 30 Nov HV-281: board "Narrow dialog" | BUILT (HV-286, user W2: columns share the width so all five show at the default Preferences size; below the minimums the table scrolls sideways inside its box) |
