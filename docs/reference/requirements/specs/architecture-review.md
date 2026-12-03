# Review of ARCHITECTURE-platform.md against the current decisions

Independent review for bench gate item 2, 15 Nov 2026. A document only: no code changed, nothing run, nothing committed. ARCHITECTURE-platform.md was **not edited**.

**Subject.** ARCHITECTURE-platform.md (sections 1 to 19 and a misplaced "8. What I did not check" at the end). It was written 13 Nov, reviewed against branch `rc37-integration` at `1ea85c2`.

**Checked against.**
- ROADMAP.md: the 15 Nov "Product by product" block, "Main chat and the bench gate", the stage tables, "Stage 1 after the independent review", and the decisions register.
- TECH-STRATEGY.md (TS): sections 2, 3, 4, 6, 7, 8.
- specs/protocols-v2.md (P1 to P7, L1 to L18, O1 to O16).
- For facts only: specs/stage1-engine-and-api.md (S1), specs/stage1-review.md (S1R), specs/vendor-code-review.md (VCR), NAMES-v2.md, MODULES-v2.md item 12.

**Severity.**
- **High**: following the text would lead to wrong work or a wrong decision.
- **Medium**: misleads a reader, or leaves a decided thing out.
- **Low**: tidy-up.

## Verdict

1. The ideas in the document still hold: the four seams, "separate first, network last", and the two-halves model. The current plan is built on them.
2. As a whole it is **not safe to hand to Dev as it stands**. Eight High findings, nearly all from decisions made after 13 Nov: no copy of the code, one Harvesta, the DSP not replaced in stage 1, the stage sizes, and the closed-for-now rule.
3. MODULES-v2.md item 12 already says it "needs one clean rewrite before Dev starts". I agree. A patch list would be long, and sections 9 to 18 are mostly v3 or history.
4. Recommended shape for the rewrite is at the end.
5. This review does not close gate item 2 on its own. The gate item also needs E2 on the Yoga and E1 closed with an independent plug-in (ROADMAP gate item 2). Those are not done.

---

## 1. Contradictions

| ID | Section | Severity | What it says, and what the current decision says | Proposed fix |
|---|---|---|---|---|
| C1 | 7 (intro, the "Decided 13 Nov" paragraph) and Q3; 10 "Risks" (last bullets: "only in the V2.0 repository") | High | Says Combine Pro "gets its own repository, started as a copy of v1's code once v1.0 parity is done". ROADMAP 15 Nov ("Locked"): one Harvesta repository, one process, **no copy of Harvesta's code anywhere**. The Combine Pro repository holds only the shared parts (combine-api, combine-engine, combine-io, later Kit, Console, Package Manager). S1's banner says the same. | Replace with the 15 Nov wording. Remove "copy". Say that stage 1a runs inside Harvesta's repository and the three crates move after gate 1a passes (ROADMAP "How the bench works"). |
| C2 | 5 (table, step 1) | High | Step 1 says "Replace the decompiled code" and "1–2 weeks". Replacing `orig_dsp.rs` is out of stage 1 (S1R verdict 4; ROADMAP "Stage 1 after the independent review"; S1 "Removed from stage 1"). Stage 1 is now about 16 to 22 weeks on the critical path and 20 to 26 of effort (ROADMAP; S1R section 3). S1R section 5 also notes that step 2 "about 1 week" is far too small. | Drop the DSP clause. Replace the whole size column with ROADMAP's stage sizes and say "Dev has not sized this". |
| C3 | 2 (row "Decompiled code") | High | "Legal risk for any public build. Replace with our own, fitted by measurement." Current rule: best of breed per piece, by a measured bench-off on the Yoga; a tie goes to in-house; HV-092 is a per-part selector (ROADMAP register, 15 Nov; VCR). The replacement of `orig_dsp.rs` is on TS section 7's remedy list, "no work now". Also, the user and counsel handle licensing (15 Nov), so the document should not advise on it. | Rewrite the row as a fact: "vendor-derived code is chosen part by part under best of breed (VCR); the remedy list is TS section 7". Remove the legal-risk wording. |
| C4 | 7 (Decisions for you, Q1 to Q4) | High | Four open questions. Q1 (direction) is accepted and built into ROADMAP. Q2 (open or closed) was answered 13 Nov: "keep the project closed for now ... remedy all issues as we progress to public in 2 years" (TS section 6, decision 3). Q3 (name and scope) was answered: one Harvesta, "Combine Pro" is the suite's name, "not a version" (user, 15 Nov). Q4 (replace `orig_dsp.rs`) is on the remedy list and in HV-092. The text still says "Questions 2 and 4 are still open". | Convert section 7 to a decision log with a pointer to the ROADMAP register. Delete the open questions. |
| C5 | 7 (Q3 and the paragraph before it); 5 (title of the step table: "V2.0 plan"); 1 | Medium | Uses "Combine Pro V2.0" as a version and "Harvesta v1 frozen as the gig app". Now: Combine Pro is the suite name; "Harvesta 2 is Harvesta on Combine Engine, Harvesta 3 is Harvesta with sessions" (user, 15 Nov); 1.x keeps gaining features until Harvesta 2 is on the bench. | Use NAMES-v2.md and the 15 Nov block. "Harvesta 2", "Harvesta 3" and "Combine Pro" (suite). |
| C6 | 13 (all, especially the second paragraph "What this settles") | High | Says Combine Pro is "a personal tool and is never distributed", so GPL code can be built in, "the 'open or closed' question ... is closed: private", and "nothing from Combine Pro ever goes out through the public Harvesta releases". Now: closed for now but public in about two years, with a remedy list (TS section 6 decision 3, section 7); Harvesta is one product with one public line (ROADMAP "One Harvesta"); public releases continue ("Don't wait", 15 Nov). The "never distributed" premise is false. | Restate: "closed now, public about November 2028; the remedy list is TS section 7". Keep the technical order of preference (adopt, host, rebuild) only where 13a still holds. Remove the "never distributed" sentence. |
| C7 | 4 (Seam 2 text: "a plugin host ... runs a VST3 plugin in a separate process") and 5 (step 7) | Medium | The block contract is CLAP, with VST3 through an adapter in a worker (TS section 4 slice 4; ROADMAP stages 5 and 8; P3). ARCH has no mention of CLAP or of the E1 result. | Replace the plug-in sentences with "CLAP contract; VST3 by adapter in a worker (ROADMAP stage 8, P3)". |
| C8 | 4 (the five layers: App, Control, Modules, Engine, IO) and the word "Modules" throughout; 13 ("the hub") | Medium | The layers use "Modules" for effects, mastering, instruments and the plug-in host. NAMES-v2.md uses the three layers Combine Engine, **modules** (Harvesta, Crate), **blocks** (decks, effects, instruments, plugins). The words clash. "The hub" in section 13 (the engine's clock, graph, command list) also clashes with "Hub", the old name of Combine Package Manager (NAMES, 15 Nov). The four crates of S1 4.1 are not mapped to the layers. | Add one table: ARCH layer, crate, NAMES term. Rename the ARCH "Modules" layer "Blocks and processors". Replace "the hub" with "the engine". |
| C9 | 4 and 5 against TS section 2 | High | The five accepted backbone rules (TS section 2, accepted 13 Nov) are the frame of every later document. ARCH has "four seams". Rule 3 (graph with delay compensation, spread over cores) is only half in Seam 2 and not named. Rule 5 (stream-input block) is only in section 16. Rule 4 (message boundaries) is not named; section 9 gives the idea but not the rule. Rule 2 (one timeline, every command timed) is spread across 11 and 17. | Add a table: each of the five rules, which seam gives it, which ROADMAP stage builds it, which protocol carries it (P1 to P7). |
| C10 | 2 (row "Commands"), 4 (Seam 4) | Medium | "The X1, keyboard and MIDI already act through one `Act` list and one `apply()`". S1 section 1: there are **three** command vocabularies side by side (`Ctl` and `Effect`, `Act`, and the screen's direct writes), and S1 T6 merges them. | Correct to "three vocabularies; stage 1 merges them" and cite S1 section 1. |
| C11 | 9 (table, rows 1 and 2; "Order" bullet), 10 (first bullets and the "adds to the plan" table), 17 | Medium | Puts "the engine as a service with a network API" two or three weeks after step 2 and says the engine "runs as a service". Now: stage 1 is one program, in-process only; local doors (named pipe, localhost WebSocket) are stage 2; the network service is stage 11 in v3 (ROADMAP; P5; S1 section 0 items 6). P1 also marks the engine behind a message boundary as an in-process queue. | Mark the service and network text as v3 and point to stages 2 and 11 and to P5 and P7. |
| C12 | 9 (table, "An API instead of direct mouse control": "OSC for controls, a WebSocket for state") | Low | P5: JSON-RPC 2.0 over a named pipe and a localhost WebSocket; MCP over stdio; OSC and script bindings are generated from the manifest later (S1 "Later, not stage 1", V2-092). | Change to the P5 wording. |
| C13 | 19 (table row v2) and 14 (point 3) against ROADMAP | Medium | Section 19 lists performance capture in v2. ROADMAP says "Moved 13 Nov (user): performance capture (V2-065) at every scope, and all its editing, is v3". ROADMAP stage 7 still lists V2-065 in v2 ("A captured set replays identically twice"). The two documents disagree, and ROADMAP disagrees with itself. | Main chat to settle in ROADMAP first (a replay-only part may stay in stage 7). Then align ARCH. |
| C14 | 13a (table: "Open source (any licence, GPL included, since Combine Pro is personal)") and "Open-source building blocks" list | Medium | TS section 8 records a limit found by validation: Mixxx's licence files say GPL 2 only, which cannot be combined in one program with GPL 3 only code (Snapcast) or Apache 2.0. ARCH lists Mixxx code and Snapcast side by side as things to build in. The "since Combine Pro is personal" reason is gone (C6). | Add the TS section 8 note as a pointer. Do not advise; refer the choice to the user and counsel (15 Nov: licensing is theirs). |
| C15 | 5 ("Rules for every step": "Each step ships in a normal build") and the intro "No rewrite and no long branch" | Medium | ROADMAP 15 Nov: 1.1 and v2 work runs on its own branches and "nothing from it reaches a v1 build"; stage 1a is a branch merged to main only when gate 1a passes (specs/delivery-approach.md, proposed). | Replace with a pointer to ROADMAP "How the bench works" and the delivery approach. |

## 2. Stale statements

| ID | Section | Severity | Stale text | Current fact | Proposed fix |
|---|---|---|---|---|---|
| S1 | 2 (rows "Structure", "Engine reaching into the screen", "Tests", "The mirror") and header | Medium | "77 files and 81,700 lines", "about 8 places", "664 tests", "`rt.rs` 1,596 lines", `fx.rs` 3,584, commit `1ea85c2`. | S1 section 1 at commit `0519b64`: 79 files, 83,834 lines; 681 tests; `rt.rs` 1,625; `fx.rs` 3,589. S1 found 17 welds, and S1R found about 10 more that would stop the split compiling (M1 to M11). | Update the numbers. Say "about 27 welds across crate boundaries (S1, S1R)". Give one commit in the header. |
| S2 | 2 (row "Real-time link": "0 gaps in the 30-minute Yoga soak") | Low | 30-minute soak. | The 3-hour soak on rc.42 passed (ROADMAP outcomes log); HV-094's multi-core workers are in. | Update, and mention HV-094. |
| S3 | 2 (row "Offline rendering": "Missing") | Low | "Only inside tests." | `Engine::render` exists (S1R, engine.rs:1447). Stage 1 builds an offline host (S1 T10). | Reword: "exists inside tests; stage 1 makes it a host". |
| S4 | 2 (row "Dependencies": "The licence choice is still open. No Mixxx or other GPL code.") | Medium | Licence choice open; no GPL code. | Closed for now, remedy later (TS section 6). GPL candidates for key detection, key lock and tempo are in the repository as bench-off candidates (HV-101 to HV-103; ROADMAP register, "Confirmed"). Ours won key detection; Signalsmith stays (ROADMAP outcomes log). | Replace with a one-line pointer to VCR and TS section 7. Remove the "no GPL code" claim. |
| S5 | 3 (whole section "Your requests today") | Low | A table of the user's requests, with "Done in rc.38" and "Seam 2 below". | Point-in-time, 13 Nov. The stage tables carry these items now. | Delete, or move to a history appendix. |
| S6 | 5 (the step table), 14 point 1, 10 (the "adds to the plan" table) | Medium | Steps 0 to 8 and "after step N" sizes. | ROADMAP stages 0 to 12 replace them. The top banner says "history", but sections 7, 10 and 14 still cite step numbers as live. | Remove the table. Cite stages. |
| S7 | 14 (point 2: "worth a second look as 'scripts on the command list'") | Low | Scripting is an open question. | Luau via mlua is decided (V2-087; K1; M6 passed; P4). | Replace with a pointer to P4. |
| S8 | 12 (last paragraph: "What must be proven early ... control-to-sound delay") | Low | Reads as a future job. | M2 is still owed, but E2 and M3 and M6 have results. Statuses: E2 and E1 passed on the mini PC only (ROADMAP gate item 2). | Add a small evidence-status table (E1, E2, E3, M1 to M6) with sources. |
| S9 | 4 (Seam 3: "removes the mirror friction") | Low | The mirror goes away. | S1: the mirror is replaced by a **replica** that predicts the audio side. Stage 1a keeps the old mirror on purpose; the one-state rule holds only from stage 1b on (P-spec section 10). | Say so. |
| S10 | Section order | Low | Sections run 1 to 7, then 9 to 19, then "8. What I did not check" at the end. | n/a | Renumber. Move "What I did not check" to the end as a plain heading. |

## 3. Gaps

| ID | Where | Severity | What is missing | Proposed fix |
|---|---|---|---|---|
| G1 | Whole document | High | The **four crates** (`combine-api`, `combine-engine`, `combine-io`, `harvesta`), their dependency rules, and the `cargo tree` checks (S1 4.1; ROADMAP gate item 1) are absent. The layer picture does not say where each layer lives. | One section: layers, crates, may-depend-on, must-not-contain. |
| G2 | Whole document | High | **Multi-core.** The M3 result (TS section 8): one audio thread cannot carry four key-locked stem decks on the low-spec target. TS decision 3 and ROADMAP stage 5 say spreading blocks across cores is required, not optional. ARCH only says "a speed check on the Yoga: 4 decks, 0 gaps". | Add the M3 finding and the HV-094 link to the engine section. |
| G3 | Whole document | Medium | **Proof and compatibility** (TS section 3): flight recorder, per-block processor meter, latency rig, versioning for the Kit contract, block state and saved sessions. P-spec section 1.4 has the versions. ARCH has none of it. | Add a short section with pointers to P1 to P4 and section 1.4 of the protocols spec. |
| G4 | Whole document | Medium | **Vendor-derived code and send-back.** Best of breed, the bench-off, the ledger and the four agreements (VCR; ROADMAP register, 15 Nov). Section 13a's "build open source in" has no ledger step. | Add a pointer and one rule: every pulled-in piece gets a ledger row naming its agreement or "unclear". |
| G5 | 10 (last risk bullet) | Medium | Security is one line ("off by default ... pairing"). P5 has scopes, pairing, an audit log, a gig lock and a rule that doors carry no meaning (L7, L8). | Replace with a pointer to P5 section 6.6 and L7, L8. |
| G6 | Whole document | Low | **Crate, Trellis, track record, Package Manager and Console.** They are the middle of the roadmap (stages 2 to 4, 9) and are not in the architecture. | Add the module list from NAMES-v2.md, with pointers to crate-record.md and trellis-v1.md. |
| G7 | 15 and 16 | Low | Section 16 needs a switch, cables and adapters; it flags that this goes against the no-new-hardware rule but does not cite it. | Cite the rule and the open question owner (the user). |
| G8 | Whole document | Medium | No **evidence status**. E1 partial, E2 mini PC only, E3 not run, M2 no result, M3 and M6 done. Without it the reader cannot tell what is proven. | A table in the opening section (see S8). |
| G9 | Whole document | Low | No pointer to the **delivery approach** (branches, the Yoga as the minimum machine, the 3-hour test, one-at-a-time installs). ARCH step rules ("The gig path is never changed in the same build as a seam") are a thinner version of it. | Add a pointer to specs/delivery-approach.md. |
| G10 | 13 and 13a | Low | The time-stretch line lists Rubber Band as a candidate. Signalsmith stays; Rubber Band is behind a developer switch with a lighter version on the 1.1 list (ROADMAP outcomes log, HV-103). | One-line update. |

---

## 4. Recommended shape for the rewrite

Keep it to about eight short sections. Keep the history in an appendix or drop it.

1. The picture: layers, crates and NAMES terms in one table.
2. The five backbone rules, and which seam, stage and protocol carries each.
3. What the code is today (numbers from S1, one commit named).
4. The four seams, each in a few lines, with the stage that builds it.
5. Evidence so far (E1, E2, E3, M1 to M6): what passed, where, and what is still owed.
6. Decisions log: pointers to the ROADMAP register, TS section 6, and the 15 Nov block.
7. Limits and open questions.
8. Appendix: sections 9 to 18 as "v3 and later ideas", each marked with its stage, and pointers to BACKLOG-v2 and BACKLOG-v3.

Who writes it: the main chat, with Dev reading the code facts. The rewrite should happen before the bench opens (MODULES-v2 item 12: "Before Dev starts").

## 5. What I did not check

- I did not read the code. All code facts are from S1 and S1R.
- I did not re-check every number in sections 6, 11, 12 and 16 (delays and rates). They say "to be measured" and I left them.
- I did not read BACKLOG-v2.md or BACKLOG-v3.md row by row. V2 and V3 item references in ARCH were compared only through ROADMAP.
- The author of ARCH and this review share the same planning team. A Dev read of the rewrite is still worth having.
