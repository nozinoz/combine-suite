# T2 library service: proven-gate results (2026-11-27)

Code: nozinoz/combine, branch `t2-service`, crate `combine-library` (tip 7243ce0 at the time of the runs). Synthetic data only; nothing of Harvesta or any music file was touched.

| Gate (crate-stage4-plan.md) | Result |
|---|---|
| (a) 50+ random kills mid-write | PASS: 50/50 kills (seed 20261126, kills 0.2-6 s into a mixed prep/background/gig load): reopened every time (worst 57 ms), integrity_check ok, every acknowledged song/batch present, plays >= acknowledged, no half batch (0 or 50 rows). Plus 50/50 kills inside backup and FoldIn (seed 20261127): worst reopen 26 ms, no lost or doubled play, journal empty after the follow-up fold, every finished backup passes quick_check. |
| (b) reader and writer at once: no deadlock, no stale read | PASS: unit tests (4 threads, 3 s, watchdog; rev monotonic against acknowledged writes) and the 30-min timed run: 5 threads (prep, background, gig, 2 readers' mix), 1800 s, worst request 661 ms, about 5.65 M ops, 0 stale reads, 0 unexpected errors. |
| (c) gig-mode run with zero writes to the main library | PASS: unit test (crate.db byte-identical before/after) and the 600 s timed run in performance mode: worst request 216 ms, 0 stale, 0 unexpected errors; run through the Mini PC tester, `killtest soak <dir> 600 perf` (checks crate.db unchanged, every gig write in session.db, prep/background refused). |
| (d) dated results doc | this file |

Notes
- The Mini PC tester ran both soaks; the exit codes were not captured, the RESULT lines were read (Packaging, 27 Nov). The soak folders were deleted after reading, as the brief said.
- What the service does beyond the gate: three ranked queues (gig, prep, background; batches of 50, gig checked between batches); backup on a reader thread (`.part`, quick_check, fsync, rename, free-space check, refused in performance mode); FoldIn (journal into the library, idempotent by uid, a newer library cue wins; refused in performance mode).
- Known limits: the journal-overlay for reads counts distinct journal slots only (row-by-key overlay is FoldIn's job); the free-space check uses 2x the library plus 16 MB.
