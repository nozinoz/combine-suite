# DEV2 handoff, 2026-11-24

Written from this session's summary and a git check on 24 Nov. I do not have first-hand detail on HV-020, HV-108 or the key finder in this context: read their BACKLOG rows and branches, not this note. Nothing here is uncommitted.

## Branches (code repo)
- origin/v1.1-hv179-bounded-wait 1ed26ecf (off v1.1-integration 2dcb0333): HV-179 part 1. A worker cannot claim a job while the breaker is open (AUDIO_ONLY bit in the claim word, workpool.rs). 3 new tests; mutation-checked (2 of 3 fail without it). Full suite 1137/0/62 at 20f3227e (1ed26ecf is an empty decision commit). DEV1 merges after Packaging's Yoga 30-min run. Decision: option A (tripping block left as is); B (deadline plus per-deck busy flag) only if the Yoga run shows trips.
- origin/dev2/hv179-test-breaker-reset 2dcb0333: test-only fix (cfg(test) reset_breaker_for_tests + STALL_LOCK). Already in integration.
- origin/v1.2-metadata a429e0c4 (1.2.0-meta.2, green): HV-180/181 metadata (MusicBrainz, Cover Art Archive, Discogs, AcoustID), the Preferences "Online song info" panel, request log in test builds. DEV4 later narrowed parts in v1.1-metadata-a1/a2/b (not mine; check those).
- LOCAL ONLY, unpushed: v1.2-metadata 0938e12f = a merge of origin/main 243dce91 (full suite 1155/1/62; the 1 failure was the HV-179 breaker test, since fixed). To finish: re-merge current main, check LF-only changes on autogrid.rs, fx.rs, fx_fit.rs, loadcost.rs, run the full suite, push only if green.
- origin/v1.2-dynamic-grid 86b01734 (HV-123 Follow tempo): HELD as a whole, in no build, green 958/0/70. Median anchor. When it next merges main, check loadcost.rs line endings. Beat This! allowed only within its recorded scope, not now.

## Worktrees (.claude/worktrees)
- hv020-remix-decks-d16fec: on v1.2-dynamic-grid, clean (this session's folder).
- dev2-meta: on v1.2-metadata 0938e12f, clean, 7 ahead of origin.
- dev2-hv179: detached at ccb96cbc (DEV3's loopdeck branch, left from a cause check), clean. Remove when done.

## Traps
- All cargo through C:\HvCapture\tools\with-build-slot.ps1, always --features asio,stems; pass args from a ps1 file (PowerShell drops `--`). Do not wrap it in `timeout`: a full suite takes ~10 min and the kill looks like a failure (exit 143).
- Process-global test state leaks: meta hub(), HEADLESS, workpool breaker statics, TEST_STALL_MS. Close hub().open in tests.
- A stale test exe holds the link: use `taskkill //F //PID`.
- Heredocs mangle quoting: write scripts with the Write tool.
- The AcoustID key and Discogs token are the user's own; no agent makes or types one. The HV-180 live check on the Yoga (exe2 sha e82e88d3...) is run by Harvesta-test, after HV-182.

## Next steps
1. HV-179: wait for the Yoga run, then DEV1 merges. 2. v1.2-metadata re-merge as above. 3. HV-123 only in spare capacity after 1.1/1.2.
