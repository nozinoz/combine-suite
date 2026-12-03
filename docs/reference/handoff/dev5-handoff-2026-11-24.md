# DEV5 handoff, 24 Nov 2026

Role: DEV5 builder on Harvesta (app/, Rust/egui). Instructions only from Packaging / V1+ REQ. Idle, nothing uncommitted except an untracked `target-shots/` (screenshots) in the session worktree.

## Built
- HV-064 screen-match gaps (session worktree `.claude/worktrees/hv064-pixel-gaps-1f0dfd`).
- HV-186 splash art + logo: branch `v1.1-splash-art`, tip 33182c84 (user's splash/background pictures embedded unchanged; HARVESTA logo in the user's Helvetica Light, `app/src/logo.rs`). Check Packaging whether it is in integration; I did not verify the push state.
- HV-187 text rename "Harvesta PRO" -> "Harvesta":
  - `v1.1-hv187-ui-strings` 7d958c90 (62 lines, 17 files; single.rs finds both window titles) - in int.9. Suite 1135/0/62.
  - `v1.1-hv187-leftovers` 3ca5f252 (syscheck + install.rs:744, 13 strings). Suite 1134/0/62.
  - Compat strings kept on purpose: PRODUCT_NAME, old shortcut name, DB2 reset task path, exe markers, rig header, BUNDLE_HEAD, data headers, folder paths, log lines, window storage name. Exe stays `harvesta_pro.exe`.
- HV-165 "Fix it for me" wording: `v1.1-hv165-wording` bb3ab60d, already in integration. Nothing more.

## Other branches/worktrees (all under .claude/worktrees)
dev5-int (dev5-int-merge 313b1b4a), dev5-tests (v1.1-hv165-tests 50a71b45), dev5-ho (v1.1-hv156-ho-count 0cc66d82), dev5-heat (v1.2-heat-testbuild5 295e1780), dev5-shed (v1.2-heat-testbuild6 4f3f6925), dev5-setup (v1.1-setup-restyle 674c6322), dev5-eol (v1.1-peruser-eol bce3d515), dev5-leftovers, dev5-wording, dev5-uistr.

## HV-192 (priority bug: stem freeze/dropout, deck click needed to restart)
Cause UNKNOWN. Runs I (int.6) and N (1.0.2, no stem job) were clean: no lates, gaps, stalls, xruns, callback_panic. Ruled out: stop_at_end, callback_panic for those runs. Best lead: tempo/key-lock on a Stem Deck (stretcher bail-out/re-prime, stretch.rs:531-562). Other leads: real input (scratch/hotcue/loop/sync), DB2/ASIO silent-stream path, load/workpool.
Run N2 (30 min, tempo steps, stem cut/restore, beatjumps, hotcue, loops) is written and held until V1+ REQ's question to the user is answered: `C:\HvCapture\listen\hv192-repro.md`, `hv192-repro-script-N2.txt`. Evidence: `C:\HvCapture\hv192-int6\{I,L,N}`. Next: read N2 logs, send cause report (<150 words) BEFORE any fix; fix only on `v1.1-hv192` off integration after V1+ REQ rules.

## On hold, do not start
HV-187 exe self-rename + migration (design B), DB2 consent card, `--migrate-plan`. Open notes: unknown-option guard in cli.rs (local c4756121, uncompiled); heat-guard prefs_block line when HV-172 merges; heat.7 Yoga pass; v1.1-background WIP branch.

## Traps
- Build/test only via `powershell -NoProfile -File C:/HvCapture/tools/with-build-slot.ps1 -Label x -Run "powershell -NoProfile -File ..\tools\asio-probe\build-asio.ps1 test --release --features asio,stems"` from `app`. The `& 'script'` call form gives empty logs.
- Read the full-suite pass count at the branch tip before saying done (a silent python-heredoc failure once dropped a test; the count 1134 vs 1135 caught it). Use script files / raw strings for edits with `\u{..}`.
- Files are LF. Never run Setup exe on the Yoga. Only Release Gate publishes. Only DEV3 pushes main; DEV1 merges my branches. Planning clone is read-only for me. Use the user's images unchanged, never generate. No music file touched.
