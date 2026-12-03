# Driver links in Controller Manager (HV-282) checklist (DRV)

Chosen frames only: A2 (text link in the Driver version cell), B1 (confirm line inline under the table), C1 (result inline). A1, A3, B2, C2 were not chosen.

Board: board.dc.html. Status values: TODO, BUILT, DIMMED, HELD. Every row starts TODO.

| ID | Item | Where decided | Status |
|---|---|---|---|
| DRV-001 | Driver version cell: where the list has a page-only entry the dash is replaced by a text link "Get driver ↗" | 30 Nov HV-282: A2; "HV-282 : approved." | BUILT (driver_links.rs, ui_addctl.rs; tests) |
| DRV-002 | Where the list has one exact file the link reads "Download driver…" instead | 30 Nov HV-282: A2 | BUILT (the code path is built; no entry of the curated list has one exact file yet, so every row shows "Get driver") |
| DRV-003 | Rows with no entry (the X1 MK1 row) keep "—" and show no link | 30 Nov HV-282: A2; board "No entry" | BUILT (the X1 MK1 has no entry in the curated list: it keeps "—" and shows no link; the curated board of 30 Nov / 1 Dec is later than the HV-282 note, Strategy 3 Dec) |
| DRV-004 | Keyboard row Driver version reads "not needed" | 30 Nov HV-282 | BUILT (driver_links.rs, ui_addctl.rs; tests) |
| DRV-005 | "Get driver ↗" opens the maker's page only; nothing is downloaded | 30 Nov HV-282: A2 | BUILT (driver_links.rs, ui_addctl.rs; tests) (Covered by unit test: a_page_only_entry_has_no_file_to_fetch_so_the_button_opens_its_page; the browser opening is not renderable. Shot: --shot-state drv=page-only.) |
| DRV-006 | "Download driver…" shows the confirm line inline under the table: "Download <file> (<size>) from <host>?" (example "Download DDJ-FLX4_Driver_Win.exe (38.2 MB) from pioneerdj.com?") | 30 Nov HV-282: B1 | BUILT (driver_links.rs, ui_addctl.rs; tests) |
| DRV-007 | Under the confirm line: "It is saved to the drivers folder. Harvesta does not run it." | 30 Nov HV-282: B1 | BUILT (driver_links.rs, ui_addctl.rs; tests) |
| DRV-008 | Confirm buttons: "Download", "Open maker's page instead", "Cancel" | 30 Nov HV-282: B1 | BUILT (driver_links.rs, ui_addctl.rs; tests) |
| DRV-009 | Nothing is fetched until "Download" is pressed | 30 Nov HV-282: B1 | BUILT (driver_links.rs, ui_addctl.rs; tests) |
| DRV-010 | After the download the result shows inline: "Saved <file> (<size>) to …\Harvesta\drivers\" and "Harvesta has not run it and never will. Open the folder and run it yourself if you want it." | 30 Nov HV-282: C1 "Saved <file> to ...\Harvesta\drivers - Harvesta has not run it and never will" | BUILT (driver_links.rs, ui_addctl.rs; tests) |
| DRV-011 | Result buttons: "Open folder", "Copy path", "Done" | 30 Nov HV-282: C1 | BUILT (driver_links.rs, ui_addctl.rs; tests) |
| DRV-012 | A download is refused when it is not confirmed, not the maker's own https host, not a plain .exe/.msi/.zip, or size/checksum differ | 30 Nov HV-282: board "Refused" | BUILT (driver_links.rs, ui_addctl.rs; tests) |
| DRV-013 | Harvesta never runs the downloaded file | 30 Nov HV-282: C1 wording | BUILT (driver_links.rs, ui_addctl.rs; tests) (Covered by unit test: a_downloaded_file_is_only_stored_and_never_run.) |
