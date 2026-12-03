# Review of three bench gate drafts

Independent review, 15 Nov 2026. Subjects: `specs/protocols-v2.md` (gate item 3), `specs/technology-choices.md` (item 4) and `specs/design-system-note.md` (item 5). Checked against ROADMAP.md ("Main chat and the bench gate", "Decisions register", the outcomes log), ARCHITECTURE-platform.md, TECH-STRATEGY.md, MODULES-v2.md, BACKLOG-v2.md, the stage 1 spec and its review, the experiment and results files, vendor-code-review.md, and the code in `app/` (read only). No draft was edited. Nothing was committed.

Line numbers are lines in the draft named, as they stand today.

## 1. Verdicts

| Draft | Verdict | Why, in one line |
|---|---|---|
| protocols-v2.md | **Not ready** | Two blockers: the block contract ignores the measured cost of parameter changes, and the shared-file formats the user locked on 15 Nov are missing. Several real-time rules also contradict each other. |
| technology-choices.md | **Ready with fixes** | The shape is right. Several rows are a day out of date, the status words don't match the protocols draft, and about ten choices are missing. |
| design-system-note.md | **Ready with fixes** | The tokens are mostly right against the code. The Vinyl skin section is out of date, the type sizes miss the code's 0.93 scale, and the 13 Nov design pause needs the user's answer. |

Counts: **2 blockers, 18 major, 16 minor** (36 findings).

## 2. Findings

### protocols-v2.md

**F1. The block contract has no rule for the cost of parameter changes.** Blocker.
- Where: section 4.3 (line 395), 4.4 "Parameters and the command list" (line 433), 4.4 "State" (line 437), 4.5 and 4.7 (budget overrun), 4.8 (line 473).
- Problem: the draft still says no independent plug-in has run, and that the state round trip was byte-identical. Both are out of date. It also has no rule for how often parameter events reach a block. Its overrun rule (bypass, red indicator) would bypass or silence a synth whenever someone turns a few knobs.
- Evidence: experiments-results.md, "V2-E1 addendum: Surge XT 1.3.4 hosted". Surge XT ran in portable mode with 775 parameters. Ten changes per block gave a p99 of 49 ms and a maximum of 183 ms per block, against a 10.7 ms block. The state reload did not match the original render (max diff 0.38). ROADMAP outcomes log, 15 Nov: "That is an input for the block contract (batching and smoothing parameter changes)."
- Fix: add a parameter-delivery rule to P3:
  - one value per parameter per block (latest value wins);
  - a cap on parameter events per block for each block instance, with the rest carried to the next block;
  - the host does not add its own smoothing on top of a plug-in's own;
  - parameter cost reported separately in `Health`;
  - an overrun caused by a parameter burst is reported, not bypassed, for instruments.
  
  Re-measure on the Yoga with an audio device at realistic rates (1 to 3 per block). Correct 4.3, 4.4 and 4.8 to the Surge result.

**F2. The shared file formats are missing.** Blocker.
- Where: section 7 (P6) as a whole; section 0 table.
- Problem: the user locked on 15 Nov that "skins, controller mappings, settings and library data are files in one shared, versioned format that every Harvesta version reads". P6 covers only Crate's SQLite library and the `.cprec` file form. Skins, mappings (including K1 scripts and TSI imports), settings and layouts have no format, no version rule and no owner. P6 also migrates Harvesta 1 data one way only (7.7), which may not fit "every Harvesta version reads".
- Evidence: ROADMAP.md, "Product by product, one timeline", "Locked" list, item 4. The 1.1 draft list includes "skins as files" (outcomes log, V1+ requirements).
- Fix: add a protocol (call it P8, shared files). It should give the file kinds, a header with kind and version, the rule for reading newer and older versions, and who writes each kind. The user must first say what "every Harvesta version reads" covers (see section 3, U2).

**F3. Heap-owning commands enter the audio thread.** Major.
- Where: 2.4 (`RtMsg::Apply(Stamped)`, line 188), 3.4 (`FlightRecorder.commands: Ring<Stamped>`, line 329), 2.5 "Audio thread never waits".
- Problem: `Stamped` holds the public `Command`, with a `CommandName`, `Params` and strings. Sending it to the audio thread means the audio thread holds and frees heap memory. Copying it into a ring "without allocating" is not possible. That breaks the draft's own rule that real-time handlers never allocate, and stage1-review D6 (internal messages are a different form).
- Evidence: E2 measured fixed 32-byte slots only (experiments-results.md, V2-E2 "Variants"). The cost of the real envelope was never measured.
- Fix: the dispatcher turns each public command into a fixed-size internal form (a command number, the target, a typed value, the frame and the `Seq`). Big payloads go only through `Prepared` and the trash queue. The flight recorder keeps the compact form. Re-run E2's variant B with the real slot size.

**F4. The panic rule is left open, and P4 states it wrongly.** Major.
- Where: 2.7 (line 258: "The engine's panic policy is not settled here"), 5.7 (line 553: `panic = "unwind"` "in the host crate"), 4.7 (plug-in panic).
- Problem: the panic setting applies to the whole program, not to one crate. Three protocols depend on one answer.
- Evidence:
  - Today's app already has a rule. `rt.rs:596` catches a panic in the audio callback, fills the block with silence and counts it (`rt.rs:598` to `601`).
  - m6-lua-results.md says scripts in the same process need unwind, or else they need a separate process.
  - The E1 and E2 test programs were built with `panic=abort`.
- Fix: write one rule. The whole program uses unwind. The audio callback catches a panic, silences the block, counts it and writes a dump. Handlers must not panic. Test programs use the same profile as the product.

**F5. Controller mapping scripts would lose to Trellis.** Major.
- Where: 1.2 (line 95 and 103), 5.2 (`SourceClass::Script`), 5.5 "Priority".
- Problem: a mapping script turns the hand's controller input into commands. As written, those commands are class `Script`, so they lose to Trellis. That inverts "your hand wins" for every mapped controller. Also, P1 orders commands only by `Seq`. Nothing in P1 says where priority is applied.
- Evidence: MODULES-v2.md line 566 ("Your hand wins") and line 724 (hand, then Trellis, then script). trellis-v1.md line 199: ownership per lane, in the engine (task T6).
- Fix: the class follows where the input came from. A mapping script passes on `Hand` and the device time stamp; an event script is `Script`. State that priority is per-control ownership in the engine, as Trellis specifies, and not `Seq` order.

**F6. Latest-value-wins is too broad.** Major.
- Where: 2.5 "Continuous controls" (line 239); 1.3 `DropReason::Superseded`; addendum L4.
- Problem: relative controls (jog, scratch, step deltas) must add up, not be dropped. Future-dated commands must not be replaced by a later "now" value. The addendum says so for L4, but the body's coalescing rule does not.
- Evidence: stage1-review.md section 6, "relative controls ... must add up, not drop".
- Fix: add a rate class `Relative` (summed per block). Coalesce only commands for the same target, from the same source, due in the same block.

**F7. The v3 addendum is not folded in, so the draft contradicts itself.** Major.
- Where: 8.3 L2 (line 755, "open"), section 9 O16 (line 788), the addendum (lines 805 to 821), 3.4 `decks: [DeckStatus; 4]` (line 299).
- Problem:
  - The addendum answers O16 (add `user` and `machine` to `Source`) and adds L13 to L18, but section 1.2, the `Command` shape in 2.4 and the `Snapshot` in 3.4 do not carry them.
  - L15's flags (hand input, do not record, stable control ids) are missing from `Command`.
  - The snapshot fixes four decks, but stage 5 adds decks E to H (ROADMAP stage 5) and L13 asks for lists.
- Fix: fold the addendum into sections 1 to 3. Make decks and outputs lists with a fixed capacity. Mark O16 as decided by the main chat.

**F8. Performance mode is missing from the library protocol.** Major.
- Where: 7.2, 7.4 (`SaveCue`, `SaveSection`, `AddPlay`), 7.6 ("gig waits 250 ms and retries").
- Problem: in a performance, Harvesta must write only to the session journal. The request shapes don't say where a write goes. The busy-retry rule suggests the gig app waits on the main library.
- Evidence: crate-record.md D3, line 68 (`session.db`), line 120 (fold-in after the gig) and line 947 (the spike "confirms ... no writes to the library in performance mode").
- Fix: in performance mode every gig write goes to `session.db` and never waits on `crate.db`. Add a `FoldIn` job and its conflict reply.

**F9. Some items are marked "decided" when they are not.** Major.
- Where: section 0 P3 row (line 46), 4.8 (line 471), 7.7 (line 734).
- Problem: P3 calls CLAP decided because "ROADMAP gate item 4 lists it as decided". P6 says the same of BLAKE3. Gate item 4 only says "mostly decided; to collect in one place".
- Evidence:
  - ROADMAP stage 5 says "CLAP-compatible if E1 passes".
  - MODULES-v2.md lines 345 and 397 say "Dev to confirm".
  - technology-choices.md marks BLAKE3 "proposed".
- Fix: use one status rule in both drafts. CLAP is the agreed direction, conditional on E1 closing. BLAKE3 has V2.0 REQ's T4 decisions behind it (crate-record.md line 972), so cite those instead.

**F10. The controller-to-sound delay through a script is not budgeted.** Major.
- Where: 5.3, 5.5.
- Problem: a mapped controller move goes from the controller thread to the script thread, then to the dispatcher, then to the audio thread. That is one more thread hop than today, on every X1 move once mappings become scripts (V2-054). K1 measured the script's cost only, not the end-to-end delay. M2 (control-to-sound) has no result.
- Fix: add a delay budget for a mapped control. Measure it with M2 on the Yoga before mapping scripts are promised.

**F11. The rule for which plug-ins run in a worker is unclear.** Major.
- Where: 4.2 ("Outside CLAP plug-ins: loaded by the same host") against 4.3 ("CLAP inside a worker process").
- Problem: E1 hosted Surge in process. The worker arrives at stage 8, but instruments arrive at stage 6. The synthesizer (V2-096) may be built on an open-source engine. It is not said which of these run in process.
- Fix: one rule, for example: only blocks built from our own tree run in process, and everything else waits for the worker. Or state an exception list and its stage.

**F12. Stale open items.** Minor.
- Where: 5.3 (line 495) and O11; O15; 7.7 (cp1); 7.4 (line 704, "M4A `mdat`").
- Evidence:
  - BACKLOG-v2.md V2-087 already says "Rules adopted": all-or-nothing calls, the replay format and one script thread.
  - crate-record.md line 974 settles Q8 (FLAC's checksum for cross-format matching, payload hash otherwise).
  - Line 993 settles cp1.
  - Line 976 says "the mdat boxes".
- Fix: mark them decided and cite the sources.

**F13. Events carry no beat time.** Minor. Section 3.4, `Event` (line 316). Backbone rule 2 says every event has a time in samples and in beats, and stage1-review.md section 5 asks for it. Fix: add the beat time to `Event`.

**F14. A device reopen drops every scheduled command.** Minor. Sections 1.3 and 2.5 "Epoch". After a DB2 reset mid-set, every Trellis or next-bar command dies as `StaleEpoch`. Fix: re-resolve beat-based commands at a reopen. Drop only commands at an absolute frame, with an event naming them.

**F15. The snapshot uses `Vec` fields.** Minor. Section 3.4 (`outputs`, `block_budget`). Published per block through the triple buffer, cloning them allocates on the audio thread. Fix: fixed-capacity arrays.

**F16. Repeatability can't cover outside plug-ins.** Minor. Addendum L15, and the stage 7 gate "a captured set replays identically twice". Surge's reload differed from its own render, probably from random phase. Fix: limit the repeatability promise to our own blocks, and mark outside plug-ins as not repeatable.

**F17. Error codes are incomplete.** Minor. Section 1.3. `UnknownPath` is noted (3.7) but not added. `LibError` is separate, and the mapping to JSON-RPC error codes is not given. Fix: one error list, with the JSON-RPC mapping.

**F18. `device_time` has no unit or clock.** Minor. Section 2.4, line 180. Fix: name the clock and the unit, and say how the host converts it to `EngineTime`.

### technology-choices.md

**F19. The time-stretch rows are out of date.** Major.
- Where: lines 22 to 24, and Gaps line 39.
- Problem: they say the HV-103 bench-off and the blind listening are pending.
- Evidence: ROADMAP outcomes log, 15 Nov: HV-103 is ruled under best of breed. Signalsmith stays. Rubber Band stays behind a developer switch, with a lighter version on the 1.1 list. The listening is dropped. The latest commit, b1666846, removes Rubber Band from v1 preferences.
- Fix: Signalsmith is decided. Rubber Band is a developer switch and a 1.1 candidate. Bungee stays open.

**F20. The E1 row and gap are out of date.** Major. Line 20 and Gaps line 37 ("Surge XT was not tried"). Surge ran. Fix: record the addendum, and add the parameter-cost caveat (F1) to the clack-host row.

**F21. The status words don't match the protocols draft.** Major.
- Where: lines 5 to 8; rows 15, 16, 17, 19.
- Problem: "decided" here includes "a spec says so", so draft-spec choices count as decided. protocols-v2.md uses "the user's decision or an accepted result". BLAKE3 is "proposed" here and "decided" there. Gate item 4 asks for one decided list, and the note gives no way for a row to become decided.
- Fix: use the protocols marks. Add a column saying who decides and what closes the row.

**F22. About ten choices are missing.** Major.
- Missing rows:
  - Ableton Link (`rusty_link`, S1 U4);
  - the toolchain (windows-gnu, rustc 1.99.1, WinLibs g++), which the ASIO, Luau and Link builds depend on;
  - `triple_buffer` 9.0.0;
  - serde, and the libraries for the named pipe, WebSocket, JSON-RPC and MCP;
  - the shared-memory transport;
  - Chromaprint for fuzzy fingerprints;
  - the mixer DSP (HV-092 amalgam: Traktor's EQ, limiter and filter, our dry/wet);
  - key and tempo detection (HV-101 and HV-102, in-house wins);
  - the panic profile (F4).
- Fix: add the rows.

**F23. "Alternatives: none recorded" conflicts with the best-of-breed sweep.** Major.
- Where: rows for stems (line 25) and decoding (line 30); "Signalsmith stays unless R3 wins".
- Evidence: vendor-code-review.md, sweep rows S3 (zplane élastique), S4 (Traktor's stem path and Mixxx), S5, S6 and S12 (Traktor's decoder, Mixxx and FFmpeg). Under the user's 15 Nov rule, the best measured result wins.
- Fix: link each row to its sweep number, and mark it "pending sweep" where the bench-off has not run.

**F24. Wrong evidence for the message boundary.** Minor. Line 32 says "rtrb 0.4.1 in the test". E2 used its own ring, and rtrb was dropped (experiments-results.md, E2 "Program and version"). rtrb 0.4.1 is in today's app (`app/Cargo.toml`). Fix the citation, and note that E2 had no audio device and that about half its runs were stalled.

**F25. Decided rows are shown as open.** Minor. Line 26 (cp1, "no answer found") and line 17 (BLAKE3, "no settling decision found"). V2.0 REQ decided both: crate-record.md lines 993 and 972 to 976. Fix: update the status and cite those lines.

**F26. The CLAP row cites the wrong source.** Minor. Line 19 cites ARCHITECTURE-platform.md section 5, which is about a VST3 plug-in host. The CLAP basis is MODULES-v2.md "Two levels" and ROADMAP stage 5, "CLAP-compatible if E1 passes". Fix the citation.

### design-system-note.md

**F27. The Vinyl skin section is out of date.** Major.
- Where: "The skin rule" (lines 76 to 87).
- Problem: the note describes only the photo skin. It calls the link between the skin and the tokens open.
- Evidence: Decisions register, 15 Nov.
  - HV-108 has 3 skins and 2 modes.
  - Skin 2 is "in the same themes and visual design language as harvesta itself", which answers the open point for skin 2.
  - The default is skin 3: records only, no mixer, a small meter per record.
  - The photo skin's mixer is a gold Vestax, carrying the Harvesta wordmark.
- Fix: describe the three skins. Skin 2 uses the tokens. Skins 1 and 3 are photo art, inside the mode only.

**F28. The tokens have no file format.** Major. Lines 9 and 15. The tokens live in `fc.py` (a drawing script) and as constants in `widgets.rs`. The 15 Nov locked rule makes skins files in one shared, versioned format, and the 1.1 list has "skins as files". Fix: define the tokens as a versioned data file that Harvesta and the suite read. Check fc.py and widgets.rs against it. This is part of F2.

**F29. The type sizes miss the code's scale.** Major.
- Where: "Type tokens", lines 49 to 51.
- Problem: the code draws Segoe UI Semibold at 0.93 of the nominal size, so every listed size renders 7 % smaller. The user asked for text size to match "precisely".
- Evidence: `widgets.rs:72` (`UI_FACE_SCALE = 0.93`) and `widgets.rs:91` (applied to the font).
- Fix: give the nominal size and the rendered size, taken from the code.

**F30. The 13 Nov design pause is an undecided item.** Major. Open item 1, line 91. The bench gate, accepted on 15 Nov, needs item 5 now. The pause may still hold. Since then the user has approved HV-108 mock-ups, so the position isn't clear. Fix: ask the user (section 3, U1). Until then, keep the note to tokens and components only.

**F31. The list rows in the code differ from the note.** Minor. Components, "Lists" (line 72). The browser alternates `grey(28)` and `grey(20)` rows, uses `grey(40)` on hover and `LIST_SELECT` for the selection (`ui_browser.rs:1772`). It does not use ROW #1f1f1f. Fix: take the list pattern from the code.

**F32. The knob arc already has a code source.** Minor. Line 68 and open item 6. `KNOB_ARC` is #d0d0d0 at `widgets.rs:60`. Fix: add it to the table.

**F33. The radius rule is not universal in the code.** Minor. Lines 55 and 74. Banners use radius 3 (`app.rs:915`, `965`, `1055`) and setup frames use radius 4 (`setup.rs:480`, `531`). Those frames are a dialog pattern, so "no pattern named for dialogs" understates what exists. Fix: list the exceptions, and say whether new screens follow 2 px.

**F34. Some token sources are local constants.** Minor. REC comes from `RED` in `ui_x1map.rs:38` and OK from `ui_devices.rs:85`. Both are constants local to one screen. The re-check point (line 97) says rc.49, but rc.54 is on the Yoga (outcomes log). Fix: mark local sources, and re-check against the current branch.

**F35. Status indicators are missing from the component list.** Minor. The protocols draft needs the overload meter (P2), the red budget indicator (P3), the amber Trellis indicator, the pairing screen (P5) and the script console (P4). Fix: add status indicators, meters and the console to the component list.

### Across the drafts

**F36. ROADMAP contradicts itself on the gate and the repository.** Minor, but it affects gate item 6.
- Line 142 says the bench gate is accepted, but line 154 still lists it as "still recommendations, not decided".
- Line 12 locks "no copy", but line 304 says Combine Pro is "started as a copy of Harvesta's code at v1.0", and line 314 calls it open.
- Fix: the main chat cleans up the roadmap. It goes back to the user only if the user's own words really conflict.

## 3. Decisions that need the user

These are about what the user wants, not how to build it. Each is one question.

| # | Question | Why it is the user's call | Blocks |
|---|---|---|---|
| U1 | Is the 13 Nov pause on visual design lifted for the suite's tokens and components? Or is gate item 5 accepted as a tokens-only draft? | The user set the pause; the gate needs item 5 | Gate item 5 |
| U2 | "Every Harvesta version reads" the shared files: must Harvesta 1.x read files made by 2.x (skins, mappings, settings, library)? Or only 2.x and later read 1.x files? | It is the user's own locked rule, and both readings are possible | F2, F28, gate item 3 |
| U3 | Ableton Link in stage 1 or stage 2 (S1 U4)? | It changes what the user gets first and the stage 1 gate | Stage 1 gate |
| U4 | Are perform mode and the Package Manager's gig lock one switch or two (O13)? | It changes what the user does at a gig | P5 safety rules |
| U5 | Combine Assist's limits: may it start analysis jobs without a yes; what may leave the laptop; and is "no live control in v2" right (O14, API 3.3)? | Privacy and control are the user's choices | Stage "after 4" |

**The team can decide these itself.** The main chat records each one and tells the user.
- API 0.1 then 1.0. The stage 1 spec lists this as U5 for the user, but it is a numbering choice.
- The panic rule (F4).
- The internal command form (F3).
- The parameter rule (F1, apart from any sound check).
- Coalescing classes (F6).
- Source classes (F5).
- Performance-mode routing (F8).
- The isolation rule (F11).
- Snapshot fan-out (O7), must-arrive events and the dump format (O8), the manifest format (O12), multiple producers (O2), the one beat tick (O6).
- The token file format (F28).
- All the technology rows.

## 4. What is still missing from the six gate items

| # | Gate item | Missing |
|---|---|---|
| 1 | Framework | The stage 1 spec has not taken in its own review. It still contains T12 and the orig_dsp replacement (spec lines 175 to 183, 455, 480; T13 depends on T12; G4, R6 and R7), which ROADMAP line 301 took out of stage 1. It still lacks the missed welds M1 to M11 and the stage 1a, 1b and 1c split. An updated spec is needed; "written and reviewed" is not yet true of the current text. |
| 2 | Architecture | No independent review of ARCHITECTURE-platform.md was found. MODULES-v2.md item 12 says it needs one clean rewrite before Dev starts. E2 on the Yoga (about 65 minutes, idle machine) is not run. E1 items still open: 5 (a real reported latency), 6 (plug-in screen, with the user present), 8 (the 60-minute Yoga soak; the host has no audio-device path yet, about half a day of work), and the parameter cost re-measured on the Yoga (F1). |
| 3 | Protocols | F1 to F11 fixed. The shared-files protocol added after U2. The addendum folded in. E2 re-run with the real command slot. |
| 4 | Technology | F19 to F26 fixed, then a pass by the main chat that turns each row into decided, or open with an owner. Yoga runs owed for M1, M6, C1 and C5. M2 (control-to-sound) has no result at all. |
| 5 | Design | U1 answered. The token file (F28). Type sizes from the code (F29). The three Vinyl skins (F27). A re-check against the current branch. |
| 6 | Delivery approach | **No draft exists.** It needs to cover: the two developers and the one-writer-per-crate rule; the branches (the 1.x fixes branch, carried forward weekly); the test bench; the Yoga as the minimum spec, judged with DJ power mode on, with unsigned builds and Smart App Control off; the 3-hour gig test as the release bar; the user's "one at a time" install rule (ROADMAP line 306); where the engine's code lives while it is separated (ROADMAP line 25, open); and the cleaned-up roadmap (F36). |
