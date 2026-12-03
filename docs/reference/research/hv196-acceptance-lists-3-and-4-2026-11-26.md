# HV-196 acceptance lists (3) and (4), for the user to rank (desk, DEV4, 26 Nov; nothing built)

Source: hv194-prefs-sweep-and-add-controller-mockup.md sections 2 and 3 (sweep at 50a71b45), re-read against code at 2d49bbc9 (int.63).

## Status of HV-196 items (1) and (2): DONE
Built in 542774a1 (ancestor of 2d49bbc9; merged e6796934): per-item reasons WHY_* (app/src/ui_settings.rs:145-157), Stem Files Location live (ui_settings.rs:2425), test why_tests::every_greyed_reason_names_its_release_or_says_not_planned. `git grep -n -E "NOT_YET\b|Not available yet|planned for a later" 2d49bbc9 -- app/src/ui_*.rs` leaves only a header comment (ui_settings.rs:4).
One greyed item the sweep left "not read in detail" (item 24): ui_master.rs:829, the broadcast button ((*)) in the AUDIO RECORDER panel. It is disabled WITH a reason on hover: "Broadcasting is not part of Harvesta v<version>" (ui_master.rs:~836). Gap: it names no release (HV-160 builds Broadcasting); the other reasons say a release or "not planned". Text-only fix, XS, optional.

## List (3): "make it work" items, for the user to RANK (none built)
| Sweep # | Item | What it needs | Size |
|---|---|---|---|
| 9 | Stripe View Fit "Record" (Decks Layout) | Record vs Track fit of the overview stripe | S |
| 10 | Overview Stripe Cue Point / Grid Marker Visibility | check on the Yoga whether live (STRIPE_CUE_CHOICES exists) | XS verify |
| 17 | Mix Recorder Rec. Latency slider | record-path delay compensation; decide with HV-126 | S |
| 18 | Save created Loops and Samples automatically | stays greyed (WHY_LOOPS_SAVE, ui_settings.rs:2141): feature work, the Loop Recorder keeps loops in memory | S-M |
| 4 | External Clock Source LINK / EXT, Enable MIDI Clock | Ableton Link and MIDI clock | L |
| 5, 2, 3 | Effects Send routing, Input FX Send, Output FX Return | send effects, one feature | M |
| 13 | Broadcasting (proxy, server, metadata) | HV-160 | L |
| 1 | Input Deck A-D | line-in or timecode decks | L (not wanted: reason says use Input Aux) |
Kept with a reason and no build planned: Timecode (6, 7), Remix Decks (8, 11, 19), Streaming (12), NI mixers (14), Fullscreen Resolution (15), usage radio (16), Open Key tag write (20, user rule no tag writes).

## List (4): missing Traktor 4 items (sweep section 3), become rows only after the user ranks them
| Item | In 1.1/2d49bbc9 | Size |
|---|---|---|
| Load as Track text (Shift + drag-drop) | label present, behaviour not checked | XS verify |
| Tag writing mode (3 radios) | absent, deliberate (HV-050); could show greyed with the reason | XS |
| Beatport Results Retrieved | label present, only meaningful with Beatport | XS, keep |
| Pioneer CDJ-3000 page, Nudging Sensitivity | absent; the user has no CDJ | S, ask first |
| Advanced Tabs 2x2 (Track Decks) | one row in HV-078 | S |
| Pattern Player effect | 84 hits in src, exists; verify | verify |
| Timecode, Remix, External Clock, Streaming, Broadcasting pages | placeholders | L each |
Eye icons per page: built (EYE_LAYOUT), done.

## One-line verdict for V1+ REQ
HV-196 (1) and (2) are DONE (542774a1, merged e6796934, test in tree at 2d49bbc9); (3) and (4) are the two lists above for the user to rank; remaining build: nothing required, optional XS text fix to add the release (HV-160) to the broadcast button's reason at ui_master.rs:829; "Save created Loops and Samples" stays greyed as feature work. Row can be CLOSED or narrowed to "user ranks lists 3 and 4".
