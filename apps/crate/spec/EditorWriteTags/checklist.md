# EditorWriteTags checklist (EWT)

The "Write tags to file" preview dialog: old value then new value for each changed tag. Approved ROADMAP 2 Dec ("looks good"). The error variant (EditorWriteTagsError) is PROPOSED and not listed.

Board: board.dc.html (the standard). Wording: strings.md. Status starts at TODO.

| ID | Item | Where decided | Status |
|---|---|---|---|
| EWT-001 | Behind the dialog the floating Editor over the Library (EditorFloating) is shown, dimmed by a 62 % near-black scrim | Q-55d (2 Dec): tags written only to Crate library copies, backup first, preview shown | BUILT |
| EWT-002 | Dialog is centred, 720 px wide, role dialog, aria-label "Write tags to file", background #1A1D22, 1 px #3A3F48 border, 12 px radius, large shadow | Q-55d (2 Dec): tags written only to Crate library copies, backup first, preview shown | BUILT |
| EWT-003 | Title reads "Write tags to file" | Q-55d (2 Dec): tags written only to Crate library copies, backup first, preview shown | BUILT |
| EWT-004 | Under the title the file name "Nightcall.flac" is shown in secondary colour | Q-55d (2 Dec): tags written only to Crate library copies, backup first, preview shown | BUILT |
| EWT-005 | Small uppercase label reads "What will change in the file" | Q-55d (2 Dec): tags written only to Crate library copies, backup first, preview shown | BUILT |
| EWT-006 | Table lists only the tags that change, one 34 px row each, four columns: tag name (70 px, secondary), old value (text2), "â†’" (28 px, muted, centred), new value (normal text) | Q-55d: "show a preview of what will change"; "the preview matches what changed" | BUILT |
| EWT-007 | Row 1 reads Title / Nightcall (2) / â†’ / Nightcall | Q-55d (2 Dec): tags written only to Crate library copies, backup first, preview shown | BUILT |
| EWT-008 | Row 2 reads Artist / (empty) / â†’ / Kavinsky | Q-55d (2 Dec): tags written only to Crate library copies, backup first, preview shown | BUILT |
| EWT-009 | Row 3 reads Year / 2009 / â†’ / 2010 | Q-55d (2 Dec): tags written only to Crate library copies, backup first, preview shown | BUILT |
| EWT-010 | An empty old value shows as "(empty)" | Q-55d (2 Dec): tags written only to Crate library copies, backup first, preview shown | BUILT |
| EWT-011 | Left of the buttons a note reads "Crate keeps these edits in its own library unless you write them." | ROADMAP 27 Nov Q12: a tag changed in Crate but not in the file shows a small mark labelled "edited in Crate only" (option A) | BUILT |
| EWT-012 | Footer has two buttons on the right: "Cancel" (normal) and "Write" (primary, blue) | Q-55d (2 Dec): tags written only to Crate library copies, backup first, preview shown | BUILT |
| EWT-013 | Cancel closes the dialog and writes nothing | Q-55d (2 Dec): tags written only to Crate library copies, backup first, preview shown · test: `ewt_013_cancel_writes_nothing_a_preview_is_read_only_and_makes_no_backup` | BUILT |
| EWT-014 | Write changes only the Crate library copy, never the user's original, and a backup exists before the write | Q-55d (2 Dec): tags written only to Crate library copies, backup first, preview shown | BUILT |
| EWT-015 | The dialog opens from the Editor's Track info tab button "Write tags to fileâ€¦" | Q-55d (2 Dec): tags written only to Crate library copies, backup first, preview shown | BUILT |
