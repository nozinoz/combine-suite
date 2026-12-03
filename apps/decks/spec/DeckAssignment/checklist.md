# Deck assignment per controller (HV-286) checklist (DKA)

Chosen frames only: W2 (its own Decks column), C1 (four drop-downs), N2 (default stays visible, change marked). Frames W1, W3, C2, N1, N3 on the board were not chosen. Case: two Traktor Kontrol X1 MK1.

Board: board.dc.html. Status values: TODO, BUILT, DIMMED, HELD. Every row starts TODO.

| ID | Item | Where decided | Status |
|---|---|---|---|
| DKA-001 | Controller Manager controllers table has its own column headed "Decks" after Status | 1 Dec HV-286: "W2. C1. N2." (W2: its own Decks column) | BUILT (ui_addctl.rs decks_cell / pick_panel; deck_pick.rs tests) |
| DKA-002 | Keyboard row Decks cell shows "—" | 1 Dec HV-286: "W2. C1. N2." | BUILT (ui_addctl.rs decks_cell / pick_panel; deck_pick.rs tests) |
| DKA-003 | Each X1 MK1 row has a small drop-down in the Decks cell: Unit 1 reads "A+C ▾", Unit 2 reads "B+D ▾" | 1 Dec HV-286: "W2. C1. N2." | BUILT (ui_addctl.rs decks_cell / pick_panel; deck_pick.rs tests) |
| DKA-004 | The Status cell keeps only the connection ("connected"); the deck text is no longer in Status | 1 Dec HV-286: "W2. C1. N2." | BUILT (ui_addctl.rs decks_cell / pick_panel; deck_pick.rs tests) |
| DKA-005 | Opening the Decks drop-down opens the picker for that controller, titled "Traktor Kontrol X1 MK1 · which deck each side drives" (or the "which Harvesta deck each controller deck drives" line) | 1 Dec HV-286: "W2. C1. N2." (C1) | BUILT (picker title "<model> - <unit>: which Harvesta deck each controller deck drives", the alternate wording the row allows) |
| DKA-006 | Picker has four drop-downs, one per controller deck: "Controller A → Deck A ▾", "Controller B → Deck B ▾", "Controller C → Deck C ▾", "Controller D → Deck D ▾" | 1 Dec HV-286: C1 "four drop-downs, one per controller deck" | BUILT (ui_addctl.rs decks_cell / pick_panel; deck_pick.rs tests) |
| DKA-007 | Default mapping is A>A, B>B, C>C, D>D | 1 Dec HV-286: C1 default A>A B>B C>C D>D | BUILT (ui_addctl.rs decks_cell / pick_panel; deck_pick.rs tests) |
| DKA-008 | Decks the unit does not have (B and D on an X1 MK1) are dimmed and say "not used by this unit" | 1 Dec HV-286: C1 "unused decks dimmed" | BUILT (ui_addctl.rs decks_cell / pick_panel; deck_pick.rs tests) |
| DKA-009 | Two controller decks may drive the same Harvesta deck (allowed) | 1 Dec HV-286: "W2. C1. N2." (board case: two sides on one deck) | BUILT (ui_addctl.rs decks_cell / pick_panel; deck_pick.rs tests) |
| DKA-010 | Picker buttons: "Reset to default" and "Done" | 1 Dec HV-286: C1 | BUILT (ui_addctl.rs decks_cell / pick_panel; deck_pick.rs tests) |
| DKA-011 | A choice that differs from the default is marked: the Decks cell shows the new routing with the default beside it as "A+C" and "(not B+D)" | 1 Dec HV-286: N2 "the default stays visible and the change is marked" | BUILT (ui_addctl.rs decks_cell / pick_panel; deck_pick.rs tests) |
| DKA-012 | A row left at its default shows nothing extra (no mark, no "(not ...)" text) | 1 Dec HV-286: N2; board "nothing is drawn as changed until a choice differs" | BUILT (ui_addctl.rs decks_cell / pick_panel; deck_pick.rs tests) |
| DKA-013 | "Reset to default" returns the row to its default and removes the mark | 1 Dec HV-286: C1/N2 | BUILT (ui_addctl.rs decks_cell / pick_panel; deck_pick.rs tests) |
| DKA-014 | FX Unit controls stay on FX Units (not part of this picker) | 1 Dec HV-286: "FX Unit controls stay on FX Units (Traktor parity)" | BUILT (ui_addctl.rs decks_cell / pick_panel; deck_pick.rs tests) |
