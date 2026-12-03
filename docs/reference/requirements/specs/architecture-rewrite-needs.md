# What ARCHITECTURE-platform.md still needs (bench gate item 2)

16 Nov 2026. Paper only; nothing edited or committed. ARCH = ARCHITECTURE-platform.md (398 lines). Other short names: ROAD = ROADMAP.md, 1A = specs/stage1a-plan.md, PR = protocols-v2.md, TC = technology-choices.md, S1 = stage1-engine-and-api.md, SC = screen-crash-analysis.md, DET = stage1a-determinism.md, TK = stage1a-testkit.md. SC, DET and TK exist only in the `Harvesta-stage1a` worktree (reference/requirements/specs and reference/handoff); they must reach main before ARCH cites them.

**Finding.** ARCH already is a rewrite (15 Nov, commit 382c070b, line 3). The independent review (architecture-review.md) judged the 13 Nov text; nothing reviews the rewrite. What it needs now is a second pass for the 16 Nov results and decisions and for the stage 1a plan. Names are clean (no "Hub", no "V2.0" outside history).

## 1. Stale, contradictory or superseded

| # | ARCH line, quote | Contradicted by | Correction |
|---|---|---|---|
| 1 | 53 "`ort` and `flacenc` behind the `stems` feature" (engine) | 1A 37, 376 (Dev accepts stems in IO) | Move to io row; engine row adds the Rubber Band build (1A 393) |
| 2 | 52 "`serde`, `serde_json` only" | 1A 32, 125: no serde in 1a; SC 42 | None until 1b (Q3) |
| 3 | 55 "Direct writes to engine state" | 1A 14, 101: mirror and `pub` fields stay through 1a | Date the rule: holds from 1b family 6g |
| 4 | 57 "An automated test reads `cargo tree`" | 1A 199; TK 44, 60: `testkit` feature, test-only `cfg(windows)` | Rules apply to product code; add testkit and "not in release" check |
| 5 | 48 "proposed: S1 4.1, written and reviewed; nothing built" | stage1a git: slices 1 to 5 built (afd03fc8); 1A 1.1 is the crate list | Cite 1A, not S1. S1 itself is stale (lines 160, 181, 201 stems; 207 Paths object; 528 Link) |
| 6 | 96 "Seam 4 (command list), seam 3 (the replica)" | ARCH 131 (replica is seam 4a), 135 (seam 3 is controls) | Seam 4a |
| 7 | 97 "Stage 1 (timeline T7, Link clock T11)"; 183, 311 (O4 open) | ROAD 235; PR 318: Link in stage 2 | Stage 2; close O4 |
| 8 | 99 "E2: provisional pass, mini PC only"; 240 | ROAD 120, 140, 146: Yoga PASS, real ASIO, decision 4 stands | Record Yoga numbers, DJ-power-mode result |
| 9 | 15, 239 E1 "Partial pass ... p99 49 ms" | ROAD 134-138: Yoga PASS items 1-5, 9; p99 16 ms; 60-min soak; item 6 open | Update; see Q6 |
| 10 | 247 M6 "Yoga to come" | ROAD 141: PASS on the Yoga | Update |
| 11 | 110-111, 119 "79 files, 83,834 lines", "681 test" | 1A 373 (94 files, 96.8k); 406 (774 tests); ROAD 119 (777) | Refresh after the weld script runs |
| 12 | 113, 248 "2 late ... in 57,718"; "3 hours on rc.42 passed" | ROAD 107, 117: rc.54 and rc.56 stem soaks failed; HV-094 1 late | State current status; rc.57 soak pending (unverified) |
| 13 | 80, 82 "Once gate 1a passes, the three shared crates move" | ROAD 206 (16 Nov): bench opens after 1.2; 1a stops before slice 6 | Add the 16 Nov order of work |
| 14 | 99, 222 "even inside one program"; "never as a separate tool" | ROAD 146 (second-process Console stands); stage2-console 21 | Q1 |
| 15 | 172 screen "Holds no mutable engine" | SC 7, 21: screen is the main thread and owns `AudioSystem` | "From 1b" |
| 16 | 199 "never read the wall clock ... seed their randomness" | DET 7-15: only offline, fixed 512-frame golden renders proven | Add DET conditions and record list |
| 17 | 263, 341 performance capture "is v3" | ROAD 207: V2-110 in v2; ROAD 219: sampled log in 1.2 | Q4 |
| 18 | 220 "Agreements exist with ... Mixxx" | ROAD 223 (16 Nov): five more passed, six pending | Update list |
| 19 | 226 "Key detection: ours won (HV-101)" | ROAD 111-113, 192: hybrid detector is primary in v1 | Update |
| 20 | 311-322 open questions 3, 5, 12, 13, 15 | ROAD 235 (Link stage 2, one Gig-mode switch, Assist limits a to c); PR 346 (O16); ROAD 223 | Move to decisions log |
| 21 | 355-398 "Changed in this rewrite" | History | Delete |
| 22 | MODULES-v2 202, 27, 59, 347, 377, 461 cite ARCH sections 13a, 15, 17, "5 step 7" | Renumbered in 15 Nov rewrite | Fix pointers; close item 12 |

Checked, not stale: Luau kept (ARCH 263; ROAD 141); SQLite for Crate (ARCH 45; TC 21; C1 passed on the Yoga, crate-storage-spike-results 110); one Harvesta and repository layout (ARCH 76-86; ROAD 12-13); five backbone rules; Combine names. Not verified: ARCH 175 script limits, TECH-STRATEGY section numbers.

## 2. Missing sections

1. **Cross-crate services and start-up order**: diag sink, paths global, thread hooks, reset hook, version, LR flag, `Rgb` (1A 49-72, 101, 346).
2. **Build and test architecture**: workspace root, `asio`, `stems`, `testkit` features, five `build.rs` jobs, static link, `target-dir`, `cfg(test)` not crossing crates, test data-folder isolation (1A 86-95, 376-396; TK 44-54; v2-s1a0-results).
3. **Failure containment**: what survives what; sound does not survive a screen crash; no gate unless crash data (SC 9-17; ROAD 216, 282).
4. **Determinism and replay** for V2-110 (DET 5-15, 36-44; ROAD 207).
5. **Panic and build profile**: unwind program-wide (PR 337-342; SC 26).
6. **Process model**: engine and screen, stem child, Console, plug-in worker (stage2-console 21; ROAD 146).
7. **Hand-over and branches**: bench after 1.2, `v1-x-fixes`, one writer per crate, carry-forward (ROAD 163, 206; 1A 229-300).
8. **Shared files**: forward-only reads, header rule (ROAD 235; PR 56; TC 53).
9. **Crate data**: one library per laptop, `Documents\Music\Crate Library`, `session.db` in performance mode (ROAD 236; bench-gate-review F8). Also an evidence row for C1 and the T-series.

## 3. Decisions for the main chat

- **Q1. Is a second process (Console) consistent with "one program" (ARCH 222)?** (a) Amend to "one install, several processes Harvesta starts"; (b) Console in-process; (c) separate exe. Recommend (a): stage2-console and ROAD 146 already assume it.
- **Q2. Replay promise for V2-110 (DET 56-63).** (a) Bit-exact on the same build and machine, tolerance (-120 dB) across builds; (b) tolerance only; (c) bit-exact everywhere. Live stems: record heard audio. Recommend (a).
- **Q3. serde in `combine-api`.** (a) None in 1a, add in first 1b slice; (b) from the start. Recommend (a).
- **Q4. Performance capture.** ROAD 207 puts V2-110 in v2; ROAD 219, 323, 394 say v3. (a) V2-110 in v2, editing v3; (b) all v3. Recommend (a); fix ROADMAP first.
- **Q5. Screen-crash trigger.** Define "reasonable crash data" (ROAD 216). (a) One screen panic or hang in a gig-mode run or soak; (b) a rate; (c) leave open. Recommend (a), and let X1 and MIDI submit from their own threads in 1b (SC 59).
- **Q6. Close E1 without item 6** (screen, needs the user)? (a) Yes, move item 6 to stage 5 checks (ROAD 390), CLAP becomes decided; (b) wait. Recommend (a).
- **Q7. Review of the revision.** (a) Independent paper review plus Dev read; (b) Dev read only. Recommend (a): gate item 2 says "reviewed independently" (ROAD 150).
- **Q8 (user). Crate and synthesizer repositories** (ARCH 86). Recommend own repositories on shared versioned parts, decided before stage 4.

## 4. Proposed outline

0. Status, sources, marks (keep ARCH 1-17, minus gate text). 1. The picture (keep 19-46). 2. Crates and rules (revise 1.1). 3. Cross-crate services (new). 4. Backbone rules (keep 94-100, fix). 5. Code today (refresh). 6. Seams (keep 125-137). 7. Data flow (keep 141-162). 8. Threads, processes, timing, panic (merge 166-185). 9. Failure containment (new). 10. Determinism, proof, compatibility (extend 189-200). 11. Safety (keep 204-212, add Gig mode). 12. Repositories, hand-over, branches (74-86 plus timeline). 13. Outside code (update 216-229). 14. Evidence, incl. Yoga and Crate (233-248). 15. Decisions log (add 16 Nov). 16. Limits and open questions. 17. v3 constraints (keep 277-303) and appendix (keep 327-342). Delete the changelog.

## 5. Effort

**M**: about 4 to 6 working days for the main chat, plus half a day for Dev and half a day for review. Depends on Q1 to Q7; the ROADMAP cleanup (lines 242, 323, 394, 403-413 still contradict decisions); SC, DET and TK reaching main; a rerun of the weld and test counts after slice 5; the S1 refresh; E1 item 6 (user).
