# Efficiency review, Track B: development (Packaging, 24 Nov 2026)

Reading and measuring only. Source: `C:\HvCapture\tools\build-slots.log` (every cargo job goes through the slot wrapper), git, the Packaging state file. Nothing was changed or deleted.

## Numbers (build-slots.log)
| Day | Jobs | Job-minutes | Failed (exit != 0) | Suite/test runs | Median suite | Builds | Median build |
|---|---|---|---|---|---|---|---|
| 24 Nov | 208 | 1329 (22 h) | 22 | 83 (10 failed) | 11.7 min (max 18.1) | 10 | 1.8 min (max 3.5) |
| 23 Nov | 56 | 434 (7 h) | 17 | 28 (10 failed) | 11.1 min (max 17.7) | 1 | 7.1 min |

(18 Nov was the busiest earlier day: 445 jobs.) Slot gate: 2 slots, 5 GB free-RAM gate, 4 jobs each.
By owner on 24 Nov: DEV3 118 jobs (99 + 19 "dev3"), DEV4 41, DEV1 36, DEV2 5, others 8.
Int builds today: int.33 to int.45 = 13 numbers; int.35 and int.38 superseded by a wording-test failure; int.29 greyed on the Yoga; int.44, 46, 47 not yet built.

## Findings, ranked
| # | Finding | Saving | Cost | Risk | Function touched |
|---|---|---|---|---|---|
| 1 | 83 full-suite runs = 794 min (13 h) of 22 h; 10 of them failed. A fast subset per commit (touched module + wording + golden tests) and the FULL suite only at the branch tip/before a push or build cuts most of the 83 to about 25 | about 8 h of job-time per busy day (about 60% of suite minutes) | S (a script that picks tests; cargo test filters) | low if the tip rule stays: full suite at EVERY tip before acceptance is unchanged | none |
| 2 | Two wording-test failures (int.35, int.38: "four", "4-deck") cost two builds and two full suites (about 30 min) | about 30 min per occurrence | S: run the wording test (seconds) before the full suite | none | none |
| 3 | Suite median 11.7 min even when only one file changed; the tests that call `rt.process` take the STALL_LOCK and run serially | unknown until profiled (ask DEV4 in Track A5: per-test timings `--report-time`) | M | medium (do not reorder STALL_LOCK tests) | none |
| 4 | Throwaway test builds each go to their own int folder (60 MB each, 38 folders = about 2.3 GB) and are rebuilt per number | small on disk (2.3 GB); the cost is the build minutes, only 18 min today | S: keep as is; the build is cheap (1.8 min incremental), the suite is the cost | none | none |
| 5 | Worktrees: 221 git worktrees registered (99 under Harvesta/.claude/worktrees, 77 folders under C:\Claude\ArtCraft); no per-worktree target folder was found in the usual places, so builds probably share one target dir (incremental builds already good: median 1.8 min) | disk: scan pending (see below) | S: list and prune merged/old worktrees after a named yes | low | none |
| 6 | Rework messages: results relayed twice (tester -> Packaging -> Strategy), several "blip" and "plateau" questions re-asked | fewer relays: tester copies Strategy on results | S (process) | none | none |
| 7 | Yoga runs lost to script flaws today: 4 of 9 launches (see the tester's note); dry-check on the mini PC first | about 4 Yoga runs | S | none | none |

## Sessions today
Working at once: up to 3 DEVs plus the tester plus Packaging and Strategy. Models: Sonnet/Haiku for DEVs, per the frugal plan. Repeated questions: the covered-deck blip took five round trips; the heat limits were re-asked.

## Cheaper without lowering the bar
1. Subset per commit, full suite at the tip (finding 1): biggest, needs one script.
2. Wording test first (finding 2).
3. Per-test timings to find the slow tests (finding 3; Track A5 can include it).
4. Prune old worktrees and int folders after a named yes (finding 5; list only here).

## Disk (list only, no deletion)
Measured: 38 int folders = about 2.3 GB (about 60 MB each); 221 registered git worktrees (99 under Harvesta/.claude/worktrees, 77 folders under C:\Claude\ArtCraft). The size scan of the worktree folders did not return numbers within its time (it was a deep du on 200+ trees; a thrash of its own), so worktree and target-folder disk is NOT measured; a per-folder listing is a later cheap job if the user wants it. C: has 889 GB free of 1.9 TB.
