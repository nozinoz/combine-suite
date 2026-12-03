# Delivery approach (bench gate item 6)

Draft, 15 Nov 2026. A document only: no code changed, nothing run, nothing committed. Owner: main chat (V2.0 REQ). Written for the bench gate in ROADMAP.md ("Main chat and the bench gate", item 6) and for the gap listed in specs/bench-gate-review.md section 4, row 6.

**Revision log.**
- 15 Nov 2026: first draft.
- [rev 16 Nov] Checked against the gate-item-6 list (bench-gate-review.md section 4, row 6). Added: section 2A (the real state of the branches), 2B (the carry-forward rhythm, by reference), 3A (test tiers), 4A (minimum spec and the Yoga), section 12 (what in ROADMAP.md is stale, F36) and section 13 (the coverage check). Corrected: the bench now opens after 1.2, not 1.0 (sections 10 and 11); the question "where the engine's code lives" is closed (section 2 and 11); the old count of tests and weeks noted. Every addition is marked [rev 16 Nov]. Nothing else in the draft was changed. Still a document only: Dev has not reviewed it.

**Marks.** **Decided** = the user's decision, with the source. **Proposed** = my draft, not yet accepted by the user or confirmed by Dev. Dev has not sized or reviewed any of it. Sizes quoted are the stage 1 review's, not Dev's.

**Short names.** ROADMAP = ROADMAP.md. S1 = specs/stage1-engine-and-api.md. S1R = specs/stage1-review.md. VCR = specs/vendor-code-review.md. BL = BACKLOG.md. TS = TECH-STRATEGY.md.

---

## 1. Two developers and four crates

**Decided.** "add the second developer" (user, 15 Nov; ROADMAP, end of the decisions block). Stage 1 is accepted at its re-sized length (about 16 to 22 weeks; stage 1a about 6 to 9). The second developer works on the parallel tasks, after v1.0. Packaging arranges the developers.

**Decided.** One writer per crate at a time (S1 section 9, the lesson of Harvesta 1: never two writers in the same files). BL 6b (V1+ REQ, 15 Nov) applies the same idea to v1: one owner per file, and a change needed in someone else's file goes to its owner as a small request.

**Proposed split.** Names here mean the two roles, not particular chats.

| Crate | Writer | Work (S1 task numbers) |
|---|---|---|
| `combine-engine` (existing files) | Developer A | Cutting welds (T3), moving files (T4), commands in families (T6), timeline and scheduler (T7). This is the critical path. |
| `harvesta` (the app) | Developer A | The same tasks, on the app side: screen functions take `&Engine`, controllers submit commands. |
| `combine-api` | Developer B | Shared types, envelope, error codes (T5 types). Small, and it has no dependants until A needs it. |
| `combine-io` | Developer B once the crate exists | Sound card, supervisor, recorder writer. Moves in with T4. |
| New files in `combine-engine` (host, offline host, clock) and the `xtask` | Developer B | Manifest generator (T8), ask and watch (T9), offline host (T10), Link-compatible clock (T11). |

Rules (proposed):
- A file list names the owner of each file. B's new engine files are listed apart from A's, so the one-writer rule holds inside one crate.
- A change in the other developer's files is a small request, as in BL 6b.
- B starts on `combine-io` only after A has moved those files (T4). Until then B works on T2 baselines, E2 and T10, which touch no existing file.
- Review: each developer reviews the other's merges. Packaging runs the gate checks.

[rev 16 Nov] Later facts. Stage 1a now has its own plan, specs/stage1a-plan.md, which is the working version of this table: section 3 gives the owners by file group before slice 6 and by crate after it (A: `combine-engine` and `harvesta`; B: `combine-io`, `combine-api`, the workspace root and the check scripts). Dev (16 Nov, on rc.56) accepted all seven proposals in that plan and revised the estimate for one developer on the critical path from 8 to 9 to 10 weeks, so the "6 to 9 weeks" above is now the user's accepted figure and Dev's is higher; it is re-sized after slice 3. The owner list is kept in `reference/handoff/stage1a-owners.md` (stage1a branch, commit 26cf2682).

The user's wish for the spare developers is already recorded: "use the spare developers to work on v1 work" (user, 15 Nov, ROADMAP). Until the bench opens they stay on v1 items.

## 2. Branches

**Decided** (ROADMAP "How the bench works", accepted as written by the user, 15 Nov: "I accept the bench, gate and handover to Harvest 2 as written."):
- Until the bench, 1.x keeps adding features. Engine work is paper and experiments only. App code is not changed for v2.
- At the bench the last 1.x feature release is tagged. A **1.x fixes-only branch** opens, run by V1+ requirements. **Each fix is carried forward to the main branch the same week.** The main branch becomes Harvesta 2.
- Stage 1a happens inside Harvesta's own repository. Once 1a passes, `combine-api`, `combine-engine` and `combine-io` move to the Combine Pro repository, created with the user's OK at that time.
- The 1.x fixes branch ends when Harvesta 2 passes the 3-hour gig test.
- One repository, no copy of Harvesta's code (user, 15 Nov, ROADMAP "Product by product"). ROADMAP line 25 still lists "where the engine's code lives" as open. Line 118 answers it. I treat line 118 as the answer, because the user accepted it.
- [rev 16 Nov] **Where the engine's code lives: closed.** While separated, it lives in Harvesta's own repository, on branch `stage1a`, as the crates `combine-api`, `combine-engine` and `combine-io`. It moves to the Combine Pro repository only after gate 1a passes and with the user's OK at that time (ROADMAP "Product by product" and "How the bench works"; stage1a-plan.md sections 0 and 6). The sources agree. Two notes. (a) The line numbers cited above (25 and 118) do not match the file as it stands on 16 Nov: the open list is at line 25, but the answer is at lines 12 to 13 and 160, and line 118 is an outcomes-log entry. (b) ROADMAP line 403 still says Combine Pro's repository is "started as a copy of Harvesta's code at v1.0". That is stale and contradicts the no-copy decision (section 12, item 3). Nothing was lost by closing the question, but the main chat should correct line 403.

**Decided.** 1.1 and v2 work runs on its own branches, never in files a v1 developer is working in, and nothing from it reaches a v1 build (user, 15 Nov: "Don't waste time. Keep developing other tranches of work overnight"; ROADMAP).

**Proposed branch names and rules.**

| Branch | Purpose | Merges into |
|---|---|---|
| `main` | Harvesta 1.x until the bench; Harvesta 2 after it | n/a |
| `v1-x-fixes` | Fixes only, from the last 1.x tag. Run by V1+ requirements. Built and released by Packaging | Each fix goes to `main` the same week (cherry-pick) |
| `1.1` (exists as a plan: commit fbe80f1f, "1.1 branch and file split") | 1.1 work in spare capacity | `main` after v1 ships, by the user's say-so (user, 15 Nov: "I don't want to work on it until after version 1 ships completely") |
| `stage1a` | The four-crate split with no change in behaviour | `main` only when gate 1a passes (section 3) |
| `bench/<name>` | One bench-off candidate (section 9) | Never directly; the winner is brought in on its own branch |

Carry-forward rule (proposed detail):
1. The fix author names the commit and says whether it touches a file that `stage1a` has moved or cut.
2. If it does not, V1+ requirements cherry-picks it to `main` that week.
3. If it does, the fix is ported by hand on the same week. The developer who owns that file does the port. Packaging records it.
4. Every fix that touches engine files goes on a list (S1 R4 and U6: "record every v1 fix that touches engine files").
5. A fix that is not carried by Friday is reported to the main chat. It does not wait silently.

### 2A. [rev 16 Nov] The branches as they are now

**Decided** (user, 16 Nov: "A."): Harvesta 1.1 and 1.2 ship first as 1.x feature releases. The bench opens after 1.2 and the accepted gate pack. Until then stage 1a stays on its branch and moves no file (ROADMAP decisions register, 16 Nov).

Read from git on 16 Nov (read-only):

| Branch | State |
|---|---|
| `main` | Harvesta 1.x. Use `origin/main` (301a2d14 on 16 Nov, after rc.61): the LOCAL `main` branch in the shared checkout is stale (22e42805, rc.52 plus 6) and must not be used as a base. |
| `stage1a` | Exists, in its own worktree (`C:\Claude\ArtCraft\Harvesta-stage1a`), head e3f1f033. Slices 3 to 5 are committed there (the welds cut in place, `afd03fc8` for slice 5; the owner list and determinism audit `26cf2682`; the testkit design). It was cut from `origin/main` at 8bfb97f6 (rc.61); `origin/main` has moved on since (301a2d14), so the next merge brings only the newer 1.x commits. |
| `v1-x-fixes` | Not yet opened. It opens at the bench. |

Correction [rev 16 Nov, by the 1a writer]: an earlier revision of this section said `stage1a` was cut at rc.52 plus 6 and lacked rc.61; that came from comparing with the stale local `main` branch. `git merge-base stage1a origin/main` is 8bfb97f6 (rc.61). One note on the main chat's brief: (b) The brief said "no file moves before the bench". Slices 3 to 5 cut welds in place and move no file, so they are consistent with that. Slice 6 is the first slice that moves files; it waits for the bench.

**Proposed rule for `stage1a` until the bench** (from the main chat's instruction of 16 Nov):
1. `main` is merged into `stage1a` at each 1.x release tag (1.0, 1.0.1, 1.1, 1.2), and also whenever the main chat asks.
2. After each merge the golden renders and the other baselines in `reference/handoff/stage1a-baseline/` are taken again (stage1a-plan.md slice 2, risk b). Each re-baseline is recorded in `stage1a-v1-fixes.md`.
3. No file moves. Only the in-place cuts of slices 3 to 5, and their tests.
4. The first merge brings the 1.x work since rc.61 (the rc.62 to 1.0 commits). Do it at the 1.0 tag, as in rule 1.
5. After the bench opens, the weekly rhythm in 2B replaces this.

### 2B. [rev 16 Nov] The weekly carry-forward rhythm

Defined in specs/stage1a-plan.md section 4 (4.1 keep the diff small, 4.2 the rerunnable codemods, 4.3 the weekly rhythm, 4.4 rules for the 1.x side, 4.5 what does not carry). It is not copied here. In short:

| When | What | Who |
|---|---|---|
| Each fix | Name the commit, say whether it touches a moved or cut file, add one line to `stage1a-v1-fixes.md` | Fix author, then V1+ requirements |
| Within 2 working days of a fix reaching `main` | `main` merged into `stage1a`, codemods rerun, checks C1 to C4 | Writer of the files touched |
| Move days (slices 6 and 7) | Short freeze, announced a week ahead | Packaging calls it |
| Friday | Report to the main chat: carried, not carried, branches open | Packaging |

This rhythm applies once the bench is open. Before it, the release-tag merges in 2A apply.

## 3. The test bench and the checks

**Decided (already in the code and the specs).** 681 tests as of the stage 1 spec (S1 T2; ARCHITECTURE-platform.md says 664, an older count), 20 picture tests, the `--soak` script, offline rendering through `Engine::render`, and the stage 1 gates G1 to G12 (S1 section 10). The 15 Nov decision on "done for 1.0" also sets the pattern: built rows close once they pass the tests, the 3-hour soak and an overnight run on the Yoga (user, 15 Nov: "You're free to run an overnight test for as long as you need").

**Proposed: three levels.**

| Level | Where | When | What |
|---|---|---|---|
| 1. Every push | The mini PC (scheduled task or a pre-push script; no hosted CI is decided and no new hardware is allowed) | Each push to `main`, `v1-x-fixes` and `stage1a` | `cargo build`, `cargo test` for the whole workspace, the test census (no test lost), the `cargo tree` rules (G8), the check script (no weights, no release script in the engine crates, no update network code), the 20 picture tests |
| 2. Every release candidate | Mini PC and Yoga | Each tagged rc | Golden renders compared by hash (G3), six full-window screen captures (G2), load probe and delay probe against the baseline (G5, G6) |
| 3. Every milestone | The Yoga, in windows Packaging books | Gate 1a, 1b, 1c; each 1.x tag; the bench | One-hour soak (G9), overnight run, the user's feel check (G10), the 3-hour gig test (section 5) |

Rules (proposed):
- Baselines are taken before any code moves (S1R section 3: test census, three or four golden renders, the screen captures, the M3 load baseline re-run with HV-094's workers).
- Add the injected-lag test: render the same session with a delay between the screen position and the audio position. Offline golden renders cannot see that difference (S1R verdict 5 and risk 1).
- A failing level 1 check blocks the merge. A failing level 2 or 3 check blocks the tag.
- Packaging owns the windows on the Yoga. A v1 test window always has priority over a v2 measurement (TS section 8, scheduling rules).

### 3A. [rev 16 Nov] Test tiers: who runs what, and when

The user, 16 Nov: "i dont have alot of time to put towards testing so much." The tiers come from specs/test-plan.md section 2 (the standing runs). The three levels above are kept; this table maps them.

| Tier (test-plan.md) | DA level | Machine and who | When | What it covers |
|---|---|---|---|---|
| **Commit** | 1 | Mini PC; the push check (stage1a-plan slice 1, `tools/stage1a/push-check.ps1`); Packaging and the writer of the change | Every push to `main`, `v1-x-fixes` and `stage1a` | All code tests, a 1-minute smoke run, load-time and grid checks, picture tests against the stored pictures. 5 to 10 minutes |
| **Slice-end checks C1 to C5** (stage1a-plan.md section 2) | 1 and 2 | Mini PC; the slice's writer, reviewed by the other developer | End of every stage 1a slice | C1 build and tests with the census (no test lost); C2 20 picture tests and the six captures; C3 golden hashes, three runs; C4 the weld count never rises; C5 a 75-second `--soak` smoke run against the baseline |
| **Release candidate** | 2 | Yoga with the DB2, in a window booked through Packaging; run by Harvesta-test | Every rc | Install and feature check, DB2 smoke, cues and loops, load times, stems, crash recovery, the Loop Recorder through the real DB2. About 45 minutes |
| **Nightly** | 3 | Yoga, unattended, Packaging's scheduled task | Every night while a v1 window is not needed | Multi-core, a 20-minute plain run, the 3-hour stems soak (4 Stem Decks), stems on request, a DB2 reset during play. 5 to 6 hours |
| **One-hour soak** (G9) | 3 | Yoga, DJ power mode on | End of slices 6 and 7 (short form) and the gate (full hour) | Zero late callbacks, memory growth under 5 percent after ten minutes, no crash report |
| **Pre-release** | 3 | Yoga, Carbon, mini PC | Before each release: about a day | The nightly twice, 8 hours idle with sleep, the same on the Carbon, then the user's sittings |
| **The 3-hour gig test** | 3 | Yoga, whole rig (DB2 and two X1 MK1), DJ power mode on | Before every 1.x tag; before Harvesta 2 replaces 1.x, twice in a row (section 5) | The release bar |
| **The user's sitting** (G10) | n/a | The user, X1s and DB2 | Once at gate 1a, 15 minutes; then one sitting of 10 to 15 minutes per release, only for what is new (test-plan.md section 4) | Ears, eyes, hands only. Accepted items never come back |

Rules:
- **Baselines** are kept in `reference/handoff/stage1a-baseline/` (census, golden renders, six captures, the M3 load numbers, the delay probe; stage1a-plan.md slice 2). That folder was not found on the `v0.5` checkout on 16 Nov; it is created on `stage1a` in slice 2.
- A run that did not do its job fails as INVALID (no loads, no audio, no separation passes), not as a pass (test-plan.md section 2).
- The DB2 stays in the user's standard position for every run: faders fully up, EQs fully open, trims set so the master does not clip (user, 16 Nov; test-plan.md section 6, point 4).
- Yoga windows go through Packaging. A v1 window has priority over any stage 1a or v2 measurement.
- The 3-hour stems soak in the nightly tier is not the 3-hour gig test: it has four Stem Decks and no controllers. Question 9 in section 11 asks whether it counts toward the bar.
- Test counts differ by source (681 in S1, 895 in test-plan.md as of 16 Nov, 774 from the slice 0 dry run with `cargo test --workspace`). The census in slice 2 settles the number.

## 4. The Yoga is the minimum machine

**Decided.** The X1 Yoga is the minimum supported spec, judged with DJ power mode on (user, 14 Nov; BL HV-086 and HV-088; the budgets are in HV-086: 4 decks with waveforms and FX, 0 gaps at 512 frames and 48 kHz, audio callback under 50 percent of its budget, screen never under 30 frames a second). The Yoga is the test laptop and the Carbon is backup (user, 12 Nov).

**Decided.** Builds stay unsigned for private use, and the user turns Smart App Control off on the Yoga: "Unsigned, SAC off" (user, 15 Nov; BL HV-100). Signing comes before Harvesta goes to anyone else.

**Decided.** The user paused Windows Update and turned off screen lock and lid sleep for the testing days, then handed the Yoga over: "You have the yoga now, it's all yours" (user, 15 Nov; ROADMAP open questions 17 and 18). After a testing session the Yoga is put back to sleep and shut down (ROADMAP, 15 Nov batch answers, item 8).

**Proposed.**
- Every performance number in a gate is taken on the Yoga with DJ power mode on. A number from the mini PC is "provisional" until it is repeated on the Yoga. E2 and E1 are in that state today (ROADMAP gate item 2).
- Each number is compared with the baseline for the same build type, and the scatter between baseline runs sets the tolerance (S1 G5, G6).
- A budget miss on the Yoga is a defect in the build, not a reason to change the machine. No new hardware (user's standing rule).

### 4A. [rev 16 Nov] Minimum spec and the Yoga

**The machine.** The X1 Yoga: Intel i7-8550U, 4 cores (8 threads), DirectX 12 only. It is the minimum supported spec (user, 14 Nov; section 4). The Carbon is the backup.

**Judged with DJ power mode on.** Harvesta's DJ power mode is part of the spec, not an extra. Measured on 16 Nov (specs/experiments-results.md, "V2-E2 through the Xone:DB2 ASIO driver" and "V2-E2 re-runs with Harvesta's aggressive DJ mode", rc.58 and rc.60):
- Without DJ mode, at ASIO buffer 128 on the Balanced plan, the stand-in engine work overran 3.8 percent of callbacks (4,174 overruns in 112,532; callback p99 3.69 ms). At buffer 256 there were 0 overruns.
- With DJ mode on, the 4.2 ms callback mode disappeared. The second-process queue's callback p99 fell from 4.2 to 1.55 ms, and ASIO at buffer 128 had p99 1.13 ms and 0 overruns.
- The cause was the CPU clock ramp under the Balanced plan. DJ mode acts through other settings than the plan choice (the plan GUID stayed Balanced).
- Rule: a gate number taken on the Yoga counts only with DJ mode on, and the log says so. A number taken without it is recorded as such and is not a pass.

**Rules for the Yoga** (decided unless marked):
- Builds are unsigned for private use, and Smart App Control is off on the Yoga. The user turns it off himself: "Unsigned, SAC off" (15 Nov, HV-100). Signing comes before Harvesta goes to anyone else.
- One program at a time (section 6). The Yoga holds one Harvesta build, and each run logs which.
- Never restart the Yoga, and never change a Windows setting, outside Harvesta-test's window. Windows Update is paused and screen lock and lid sleep are off for the testing days, by the user (15 Nov). After testing the Yoga is put to sleep and shut down (15 Nov, answer 8). [proposed: the standing form of the user's request]
- Test runs may put the Yoga to sleep and wake it, and cycle the DB2's and X1s' USB ports (administrator), and a virtual MIDI driver may be installed (user, 16 Nov: "yes"; test-plan.md section 7). Harvesta-test checks Windows MIDI Services loopback first.
- Yoga windows are booked only through Packaging. A v1 window has priority over any stage 1a or v2 measurement.
- **v1 first until the bench:** v1 work and v1 windows come first; stage 1a and the v2 experiments use spare capacity (user, 15 Nov: "v1 stays first").
- A miss on the Yoga is a defect in the build, not a reason to change the machine. No new hardware (standing rule).

## 5. The 3-hour gig test is the release bar

**Decided.** Harvesta 2 replaces 1.x on the laptop only after it passes the 3-hour gig test (ROADMAP, "How the bench works"). The 3-hour run is also the start of the whole plan: stage 0 is "The 3-hour gig, no gaps" (ROADMAP stage table; TS section 4, slice 0).

**What the test is (proposed, from BL HV-032 and HV-013).** An unattended 3-hour run on the Yoga, with the Xone:DB2 and two X1 MK1 attached, four decks playing, effects and waveforms on, and DJ power mode on. It passes when there are zero gaps, zero DB2 stalls, no memory growth beyond 5 percent after the first ten minutes, no crash report, and the screen never falls under 30 frames a second. It passes twice in a row. The user then does one short live check with the X1s and the DB2 (S1 G10).

**Proposed.** The same bar applies to every 1.x tag, every stage gate that changes the audio path, and the bench. A lower bar is possible only by the user's word, recorded in ROADMAP.

## 6. One at a time on a laptop

**Decided.** "No, make them one at a time. Installing two replaces one." (user, 15 Nov; ROADMAP, end). The two builds are never installed side by side. A laptop is either a 1.x gig laptop or a 2.x test laptop at any moment. The installer must say plainly which version it is replacing.

**Why it matters in the code.** S1R section 1.6 found shared data folders, a shared single-instance mutex, a shared power-plan note and one exclusive sound device. Two programs at once would harm each other. "One at a time" removes the need for the side-by-side renames in S1 section 2.5, because there is now one product.

**Proposed.**
- The installer shows "This will replace Harvesta X.Y with Harvesta Z.W" and asks once.
- Before an upgrade or a downgrade it copies the settings and library files to a dated backup folder. Skins, mappings, settings and library data are files in one shared, versioned format that every Harvesta version reads (user, 15 Nov; ROADMAP "Product by product"), so going back must work.
- A test run on the Yoga records which version is installed at the start and at the end.
- The gig laptop is offline. A new version arrives by a copy that the user installs at home.

## 7. Nothing private goes through release.ps1

**Rule given to this draft by the main chat.** Nothing private goes through `tools/release.ps1`. That script publishes to the public releases repository, so only finished, intended builds may pass through it. Supporting facts:
- Nothing from 1.1 or v2 work reaches a v1 build (user, 15 Nov, ROADMAP).
- Stem model weights, the 1.1 branch and any experiment code are not for a public build (TS section 7; the 15 Nov one-Harvesta decision: no repository copy, so no script is dropped from one).
- An earlier memo asked for a v2 marker and a refusal in `release.ps1` (cited in the old S1 section 2.4, removed 16 Nov).
- Public releases do not wait for HV-092 ("Don't wait", user, 15 Nov; VCR).
- This rule is about keeping unfinished and private work out of public builds. It is not a licensing rule. Licences stay with the user and counsel (user, 15 Nov), so it does not change any repository or code.

**Proposed mechanism.**
1. `release.ps1` refuses to run unless the current branch is `main` or `v1-x-fixes` and the commit is tagged.
2. It refuses if a marker file lists a path that is private (experiments, the `bench/` branches, model weights). A check script lists tracked files that match.
3. The level 1 check (section 3) runs the same test on every push, so a private path is found before a release.
4. Only Packaging runs `release.ps1`. A developer never publishes.
5. Each release note names the branch and the commit.

## 8. How the chats coordinate

**Decided.**
- One main chat: V2.0 REQ. It holds this roadmap, the architecture and the specs, directs Packaging, and owns the bench gate. The user can still talk to every chat (user, 15 Nov: "let's make this the V2 planning and strategy chat").
- All questions for the user come to the main chat, which asks and sends each answer back in the user's words ("Ensure all questions and decisions are brought here", user, 15 Nov).
- Every decision and request reaches every chat and subagent ("Make sure all decisions and requests are propagated", user, 15 Nov).
- V1+ requirements owns BACKLOG.md and the 1.x fixes (user, 15 Nov: "I want backlog V1 backlog ownership managed by the V1 requirements chat").
- V3.0 planning owns v3 research and BACKLOG-v3.md. Nothing of v3 is built before v2 is published (ROADMAP table).

| Chat | Owns | Sends to the main chat | Gets from the main chat |
|---|---|---|---|
| Main (V2.0 REQ) | Roadmap, specs, bench gate, sorting new asks | n/a | n/a |
| Packaging | Builds, tests, releases, the Yoga windows, `release.ps1` | Test results, gate numbers, blockers | Gate pack, windows to book, decisions |
| V1+ requirements | BACKLOG.md, 1.x improvements, `v1-x-fixes` | Status changes, fixes carried forward, questions for the user | Decisions, new asks sorted to v1 |
| DEV sessions (DEV to DEV5) | Narrow jobs, one owner per file | Finished work and results, through Packaging | Jobs with a file list and a done test |
| V3.0 planning | v3 research | Outcomes | Decisions that touch v3 |

**Proposed rules.**
- A DEV session takes one job with named files. It never edits a file that another session owns.
- A developer who finds a decision gap asks the main chat through Packaging. No one asks the user directly.
- The main chat records every decision in the ROADMAP decisions register on the day, with the user's words.
- A weekly list: fixes carried forward, fixes not carried, branches open, gates passed.

## 9. The best-of-breed bench-off rule

**Decided** (user, 15 Nov, VCR and ROADMAP register): "If it's the core code that comes out of the native instruments product ... and gets us the best result, then I want to use that. If it's something that we've developed in-house, then that should be the primary". "Don't be lazy with the amount of work." Confirmed for effects built from Traktor's decompiled algorithms and for the GPL candidates inside the repository: "Confirmed".

**The rule, from VCR.**
1. Add a send-back ledger row. If no agreement covers the piece, mark it "unclear" for the contract manager and carry on.
2. List every candidate: ours, the vendor's, open source, and any third-party part inside a vendor product.
3. Bench-off on the Yoga with the same tests for all: accuracy against the reference, processor cost per callback and the worst callback, added delay, no clicks on change, all existing tests pass. For non-audio parts: correctness, speed and memory.
4. The best result wins. A tie, within measurement noise, goes to in-house.
5. If the winner is not wired in, estimate the days and put it on the pipeline as a backlog row with the numbers. The current version stays until it lands.
6. Bring the winner in on its own branch. The file header names the source. The release bar is the 3-hour gig test.

**Proposed how it fits delivery.**
- Bench-off code lives on `bench/<name>` branches and in test builds only. It never reaches a public build until it has won (section 7).
- HV-092 is the first case: a per-part selector for EQ, filter, limiter and dry/wet, each picked by closeness to Traktor within 0.5 dB, then cost, then in-house on a tie (user, 15 Nov: "Good, proceed."). It is a 1.x row. Stage 1 does not touch `orig_dsp.rs` (S1, "Removed from stage 1").
- A bench-off result is a file in `reference/` with the raw numbers. The main chat records the outcome in the register.

## 10. The first four weeks of stage 1a

**Proposed.** Based on the stage 1 review's list for 1a (S1R section 3). Stage 1a is 6 to 9 weeks with one writer on the critical path. Four weeks do not finish it. They end with the welds cut and a workspace that builds. The date of week 1 is the day the bench opens: the later of 1.2 shipped and the gate pack accepted (ROADMAP). [rev 16 Nov: was "1.0 shipped"; the user changed it on 16 Nov, "A."] Nothing here starts before that. [rev 16 Nov: stage1a-plan.md has since replaced this four-week table with nine slices; Dev's estimate is 9 to 10 weeks. The table here is kept as the draft's first view.]

The first task of the old plan (T1, make a copy and rename it) is gone: there is no copy (user, 15 Nov). T1 shrinks to the keep list and the compile-time file reads (S1R M9).

| Week | Developer A (critical path) | Developer B | End-of-week check |
|---|---|---|---|
| 1 | Tag the last 1.x release. Open `v1-x-fixes` and `stage1a`. Take the test census. List the tests that read files outside the crates (S1R M9) and decide the one that reads `release.ps1`. | Run E2 variants A and B on the Yoga (about 65 minutes, an idle machine; ROADMAP gate item 2). Re-run the M3 load baseline with HV-094's workers, three runs. | Census saved. Baselines saved. Branches open. First weekly carry-forward list. |
| 2 | Golden renders (three or four sessions through `Engine::render`), six screen captures, the delay probe behind a `probe` feature. | First version of the offline host (T10), as the golden renders need it. The check script for G8. | Baselines repeat: three runs give the same hashes. |
| 3 | Cut the welds that stop the split compiling, in place, in the order of S1R section 3 (W9, W10, W11, W13, W14, W15 and the missed M1 to M5). Each weld is one commit that passes level 1. | The test-helper crate for the cross-crate helpers (M7). Draft the file owner list. | Every commit passes census, picture tests and goldens. |
| 4 | Create the workspace. Move `combine-api` (types only) and start moving engine files in the order of S1 section 4.5. The `cargo tree` rules go on. | Move `combine-io` files once A has freed them. Start the `xtask` skeleton (T8). | Workspace builds. Level 1 passes. A one-hour soak on the Yoga of the build at the end of the week (G9). |

After week 4 (proposed): weeks 5 to 8 finish the move, fix tests that read other files, and run gate 1a (G1, G2, G3, G6, G8, side-by-side checks, one-hour soak). If a 1.x fix touches a moved file, the carry-forward rule in section 2 applies.

**Stop rule (proposed).** If any week ends with a gate check failing, the next week starts by fixing it. No new weld is cut on a red build.

---

## 11. What is still open

| # | Question | Who | Status |
|---|---|---|---|
| 1 | Accept the crate and developer split in section 1 | Dev, then the user | Proposed |
| 2 | Accept the branch names and carry-forward detail in section 2 | V1+ requirements, Packaging | Proposed |
| 3 | The three check levels and the mini PC as the push check (no hosted CI) | Packaging | Proposed |
| 4 | The exact 3-hour test definition (section 5) | Packaging, then the user | Proposed |
| 5 | The `release.ps1` refusal and marker (section 7) | Packaging | Proposed |
| 6 | Which chat is the one Harvesta chat (ROADMAP line 25) | The user | Open. [rev 16 Nov: probably answered by "the V2.0 REQ chat is the main chat" (15 Nov) and V1+ REQ owning BACKLOG.md, but the register does not say "the one Harvesta chat". Confirm] |
| 7 | The order of work where a Harvesta change and stage 1a touch the same code (ROADMAP line 25) | The user | Open. The carry-forward rule is my answer for fixes only. [rev 16 Nov: answered in practice by "A." (16 Nov): 1.1 and 1.2 first, stage 1a stays on its branch; confirm] |
| 8 | What puts Harvesta 2 "on the bench" (ROADMAP line 25) | The user | Answered by ROADMAP gate text. [rev 16 Nov: now the later of 1.2 shipped and the gate pack accepted] |
| 9 | [rev 16 Nov] Does the nightly 3-hour stems soak count toward the two 3-hour gig tests, or must the gig test be its own run with the DB2 and two X1s? | Packaging, then the user | ANSWERED 16 Nov (main chat): the gig test is its own run, the release build with the DB2 and both X1s, played like a gig; the nightly stems soak is supporting evidence, not the gig test |
| 10 | [rev 16 Nov] The first `main` into `stage1a` merge (the 1.x work since rc.61): at the 1.0 tag, or later | Packaging, V1+ requirements | ANSWERED 16 Nov (main chat): yes, at the 1.0 tag (section 2A) |
| 11 | [rev 16 Nov] Where the engine's code lives while separated | n/a | Closed (section 2): Harvesta's repository, branch `stage1a`; to Combine Pro after gate 1a, with the user's OK |

---

## 12. [rev 16 Nov] The cleaned-up roadmap (F36): what is stale or contradictory in ROADMAP.md

Found by reading ROADMAP.md as it stands on 16 Nov (414 lines). ROADMAP.md was not edited. Line numbers are today's. For the main chat to fix.

| # | Where | Problem | Suggested fix |
|---|---|---|---|
| 1 | Line 25 | Lists five questions as "still open". Where the engine's code lives (answered at lines 12 to 13 and 160), what puts Harvesta 2 on the bench (line 163: later of 1.2 and the gate pack), fixes after 1.x closes (line 159) and which chat is the one chat (line 169) are answered. | Cut the list to what is really open: the order of work where a Harvesta change and stage 1a touch the same code, if "A." (line 206) does not cover it. |
| 2 | Lines 150 to 153 (gate items 2 to 5 status) | Item 2 says E2 and E1 passed "on the mini PC only"; the Yoga runs passed on 16 Nov (lines 120, 134, 139 to 146). Item 3 says "the one spec is not written"; specs/protocols-v2.md exists. Item 5 says the design-system note is not written; specs/design-system-note.md exists (decision at line 235). Item 6 (line 154) has no status. | Update each status line; add a status to item 6 pointing at this document. |
| 3 | Line 403 | "Repository route: withdrawn" says Combine Pro gets its own repository "started as a copy of Harvesta's code at v1.0". That contradicts the no-copy decision (lines 12 and 160, 15 Nov, and the later withdrawal of the same-day licensing advice). | Replace with the no-copy rule, or mark the paragraph history. |
| 4 | Line 413 and lines 409 to 412 | The alignment check is marked superseded, but its closing "Open for the user" asks the copy question again and "when 1.x stops gaining features", both answered. | Delete the open line, or mark it answered. |
| 5 | Line 242 | "Still recommendations, not decided: the bench gate and the 1.x to Harvesta 2 hand-over ... the send-back terms". Line 184 says the bench and hand-over are accepted; line 224 and open question 11 (line 258) say the send-back terms are accepted. | Delete the line. |
| 6 | Lines 176 and 181 | Line 176 says "Get a certificate" for signing; line 181 (same day, later) says "Unsigned, SAC off". Line 58 (outcomes log) says the user chose the certificate. Line 176 is not marked superseded. | Mark line 176 superseded by line 181. |
| 7 | Lines 244 to 283 (open questions) | About 30 of the 36 rows are answered, closed, superseded or deferred, yet the table is headed "Open questions" and "updated 15 Nov evening". Rows 5 and 19 are CLOSED, 17, 18, 20 and 21 are answered or superseded, 29 to 33 are deferred. | Move answered rows to the decisions register or an archive; keep only open and deferred rows. |
| 8 | Lines 165 to 240 (decisions register) | Not in date order: the 15 Nov rows from line 236 (Crate questions) to line 240 (HV-108 Vestax) come after the 16 Nov rows. Rows at lines 205 and 206 have no closing table bar and line 205's "Where" cell is cut off. Lines 227 to 228 are split by a stray control character in "c60-recheck.md". | Sort by date; repair the three rows. |
| 9 | Lines 303, 309, 325 (tranche headings) | "Tranche v1: Harvesta 1", "Tranche v2: Combine Pro 2", "Tranche v3: Combine Pro 3" use the old tranche language that the 15 Nov one-Harvesta decision replaced (line 7 says "replaces the v1/v2/v3 tranche split"). | Rename to "Harvesta 1", "Harvesta 2 and the suite (stages 1 to 9)", "Harvesta 3 (stages 10 to 12)". |
| 10 | Line 313 (stage 1 row) | Still the single "L", and "Harvesta runs on it unchanged". Line 396 says it was re-sized to 13 weeks and then to 16 to 22 (line 401); stage 1a and 1b are separate (line 399); Dev's 1a estimate is now 9 to 10 weeks (stage1a-plan.md). | Put the split and the sizes in the row, or point to stage1a-plan.md. |
| 11 | Lines 5 and 396 | "Dev has not reviewed or sized anything" (line 5); Dev has now answered stage1a-plan.md (16 Nov). Line 401 also says Dev has not sized. | Update, with the 9 to 10 week figure and its source. |
| 12 | Lines 158 and 163 | Line 158 says "Until the bench ... app code is not changed". Stage 1a slices 3 to 5 have been cut in place on the `stage1a` branch. It is a branch, not a v1 build, so it is consistent, but the sentence should say "no change reaches a 1.x build". | Reword. |
| 13 | Line 3 | Says Every item in BACKLOG-v2 and v3 "has a place here", but the Feature review items on hold (line 213) and HV-124's move to Harvesta 2 (line 205) are not placed in any stage. | Add a pointer to where the held items live. |
| 14 | Lines 363 and 374 to 383 | The "Parked" list and "To check before a stage is promised" have no date or owner, and several rows are struck through. | Archive the struck-through rows. |

Item 14 is low confidence (a quick read). Nothing here was checked against BACKLOG.md.

## 13. [rev 16 Nov] Coverage check against the gate-item-6 list

| Required topic | Where | Status |
|---|---|---|
| Two developers and one writer per crate | Section 1 (and stage1a-plan.md section 3) | Covered in the draft; updated |
| The branches: the 1.x fixes branch, carried forward weekly | Section 2, 2A, 2B | Covered; 2A and 2B added |
| Test tiers | Sections 3 and 3A | Section 3 had three levels only; 3A added |
| The Yoga as the minimum spec, DJ power mode on | Sections 4 and 4A | Covered in 4 in brief; 4A added with the measurements |
| Unsigned builds, Smart App Control off | Sections 4 and 4A | Covered in 4 |
| The 3-hour gig test as the release bar, twice in a row | Section 5 | Covered. "Twice in a row" is stated there |
| The user's "one at a time" install rule | Section 6 | Covered |
| Where the engine's code lives while separated | Section 2 | Draft said "treat line 118 as the answer"; now closed, with a note on the stale ROADMAP line 403 |
| The cleaned-up roadmap (F36) | Section 12 | Added |
