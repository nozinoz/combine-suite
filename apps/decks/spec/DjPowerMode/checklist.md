# DJ power mode wording (HV-237) checklist (PWR)

The chosen wordings only. (1) First-run guide hint, option B. (2) Preferences > Global Settings > DJ Power Mode note replaced by the user's own text. (3) Default label A: a fourth segment "Custom" with a sub-line. Defaults: Lid and USB on, on the charger only; saved profiles kept, all-off included.

Board: board.dc.html. Status values: TODO, BUILT, DIMMED, HELD. Every row starts TODO.

| ID | Item | Where decided | Status |
|---|---|---|---|
| PWR-001 | First-run guide Settings step has the heading "DJ power mode" with three segments "Off", "Mild", "Aggressive" and a fourth "Custom" | 30 Nov HV-237: (1) option B hint; (3) "a fourth segment Custom" | BUILT (ui_firstrun.rs, ui_prefs2.rs, djmode.rs tests) |
| PWR-002 | First-run hint text (option B): "On the charger, Harvesta keeps the laptop awake with the lid closed and stops USB power saving. Off leaves Windows alone; Mild and Aggressive do more. Everything it changes is put back when Harvesta closes." | 30 Nov HV-237: (1) "first-run hint = option B" | BUILT (ui_firstrun.rs, ui_prefs2.rs, djmode.rs tests) |
| PWR-003 | On a new install the "Custom" segment is highlighted; none of Off, Mild, Aggressive is highlighted | 30 Nov HV-237: (3) "default label = A, a fourth segment Custom" | BUILT (ui_firstrun.rs, ui_prefs2.rs, djmode.rs tests) |
| PWR-004 | The Custom segment has the sub-line "Lid and USB, on the charger only" | 30 Nov HV-237: (3) sub-line "Lid and USB, on the charger only" | BUILT (ui_firstrun.rs, ui_prefs2.rs, djmode.rs tests) |
| PWR-005 | Preferences > Global Settings > DJ Power Mode note reads exactly: "The laptop enters the following selected mode when the Harvesta application starts and ends when the application closes. You can customise your DJ Power Mode profile here." | 30 Nov HV-237: (2) "his text" | BUILT (ui_firstrun.rs, ui_prefs2.rs, djmode.rs tests) |
| PWR-006 | Preferences page lists presets "Mild" and "Aggressive" and the tick boxes "Closing the lid does nothing", "USB power saving off", "No sleep and no screen-off", "Best performance settings" and the other ticks | 30 Nov HV-237 board | BUILT (ui_firstrun.rs, ui_prefs2.rs, djmode.rs tests) |
| PWR-007 | New install: Lid and USB are ticked, on the charger only (mains power) | 26 Nov HV-237: "DJ power mode ticks Lid and USB power by default"; "DJing only occurs on 'mains power only'" | BUILT (default Lid + USB on the charger only; djmode tests with a fake backend; the real Windows effect is for the laptop tests) |
| PWR-008 | Saved profiles are kept as they are, an all-unticked profile included | 26 Nov HV-237: "saved DJ-mode profiles are left as they are" | BUILT (ui_firstrun.rs, ui_prefs2.rs, djmode.rs tests) |
| PWR-009 | DJ power mode applies from the moment Harvesta opens and is restored on exit, crash recovery or session end | 26 Nov HV-237: "From the moment Harvesta opens" | BUILT (applied at start, restored on exit, crash recovery and session end; djmode tests with a fake backend; real Windows effect for the laptop tests) (Covered by unit test: hv237_a_killed_run_is_put_back_at_the_next_start_from_the_note and a_windows_session_end_puts_everything_back_at_once; not visible in a render.) || PWR-010 | Page footer buttons: "Reset Settings to Default", "Import", "Export", "Close" | 30 Nov HV-237 board | BUILT (ui_firstrun.rs, ui_prefs2.rs, djmode.rs tests) |
