# DEV1 handoff, 24 Nov 2026

## Standing rules
- Jobs come only from Packaging (local_fa0ca665-f711-49f7-8b16-7a5adaf32e55). Sonnet, low effort, per-job call cap, short reports.
- Every cargo build/test goes through C:\HvCapture\tools\with-build-slot.ps1, `--features asio,stems` (wrapper scripts tst-*.ps1 / bld*.ps1 in C:\HvCapture; logs UTF-16 *.log, *.done markers).
- Full suite incl. the breaker test at every tip; on a breaker failure capture the exact "n decks" text. Visual goldens: HARVESTA_ACCEPT_BASELINE=<region ids>, only the regions that changed.
- Never force-push. Integration only by plain fast-forward after a named yes relayed by Packaging. Never main, never release.ps1 or tags (Release Gate only). Do not touch int6..int14, int30..int32, int34 folders of others. No music-file changes, no generated images, delete nothing.

## Merge recipes
- HV-137: v1.1-hv137-readahead 3902792f = origin/v1.2-readahead 963852e8 merged into v1.1-integration (conflicts app.rs, ui_dialogs.rs, ui_settings.rs: both sides kept; check_ahead save line re-added). Suite 1146/0/63. HV-138: v1.1-hv138-audit 99c97918 (based on hv137 branch; v1.2-audit 0763c2ca contains HV-137). Suite 1160/0/64. Neither is in integration or the candidate.
- v1.1-final-candidate 6e7a5593: integration bb3ab60d -> merge origin/v1.1-heat-slope2 0e130c08 (fast-forward; int13 + heat commits cbb6e0b1, 93ae6461, 958919a7, 0e130c08) -> merge 34114220 (loop-inherit2 test). No conflicts. Suite 1233/0/67. Cherry-picking the heat commits onto old integration failed (heatguard.rs absent): merge, never cherry-pick, that chain. Recipe appended to C:\HvCapture\listen\packaging-state-2026-11-23-night.md.
- origin/v1.1-integration was fast-forwarded bb3ab60d -> 6e7a5593 on Packaging's relayed user yes (Q1).

## Int builds
- int10-14: earlier test builds, exes in C:\HvCapture\int10..int14 (do not touch; hashes in earlier notes).
- int33: C:\HvCapture\int33\harvesta_pro.exe, 1.1.0-int.33, sha256 prefix 42d518eb, commit 592639ee (dirty only app/Cargo.lock). = origin/v1.1-loop-layout eccbf5eb + the two accent commits (cherry-picked) + version bump. Branch v1.1-int33-build (local, not pushed), worktree C:\HvCapture\wt-int33. Suite 1184/0/63.

## Accent
- v1.1-accent-muted dacb399e (pushed), off integration 6e7a5593: DECK_FOCUS #fa7242 -> #bf522c at app/src/widgets.rs:64 (only literal use). Goldens re-accepted: essential-deckA-right-column, extended-deckA-tempo-empty, extended-deckA-tempo-empty-text, extended-deckA-header-loaded. regions.toml known_share of extended-deckA-tempo-empty-text 0.05585 -> 0.06062 (Traktor parity). Suite 1233/0/67. Worktree C:\HvCapture\wt-accent.
- Merging it into v1.1-loop-layout conflicts (engine.rs, rt.rs, ui_loopdeck.rs: integration base differs); cherry-pick of the two commits was clean.
- User accepted the accent app-wide (24 Nov).

## Audit of leftover oranges (read-only, source only, no frames)
No other use or derived variant of #fa7242 (no lerp/gamma_multiply on DECK_FOCUS). Separate hard-coded colours: red-orange near the old accent: stemdeck.rs:406 (232,96,72 DRUMS), ui_browser.rs:2684 (235,120,90), heatguard.rs:762 (235,90,70), ui_browser.rs:2276 (230,70,60). Amber/orange: (0xf0,0x8c,0x28) ui_deck.rs:2307, ui_controller.rs:1168, ui_firstrun.rs:587; INSERT_ORANGE ui_browser.rs:21; (0xf7,0x95,0x25) ui_master.rs:501; (220,120,30) ui_master.rs:921/960/961/1544; (230,150,60) ui_loops_view.rs:277, ui_loop_list.rs:236; (240,160,48) ui_oldcopy.rs:73/107/110; (190,110,10) app.rs:1072; WARN (0xf0,0xa0,0x30) ui_guide.rs:18, ui_firstrun.rs:12. Contrast: 10 px Loop Deck header (ui_loopdeck.rs:64), 10 px "Auto gain ready" (wave.rs:317), 11 px "LIVE INPUT" (ui_remix.rs:569) are the accent texts that get harder to read.

## Local throwaway branches / worktrees (mine, safe to remove when done)
v1.1-final-candidate (wt C:\HvCapture\wt-final, pushed), v1.1-accent-muted (wt-accent, pushed), v1.1-int33-build (wt-int33, local), Harvesta-h137 / Harvesta-h138 worktrees.

## Next steps
1. When Packaging says v1.1-loop-layout-2 is final (the int.37 commit): branch v1.1-accent-merge off it, merge/cherry-pick dacb399e~1 and dacb399e (resolve engine.rs, rt.rs, ui_loopdeck.rs keeping both if merged).
2. Re-run visual tests, accept only the changed regions, list them.
3. Full suite incl. breaker + golden through the build slot; push the branch only; report tip, counts, goldens.
4. HV-192 on hold pending the Yoga log; StemWave bench parked.
