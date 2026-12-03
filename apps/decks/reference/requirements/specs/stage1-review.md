# Review of the stage 1 build specification (engine and API)

Independent technical review, 14 Nov 2026. Subject: specs/stage1-engine-and-api.md. Checked against commit 0519b64 (read-only, from a plain export of that tree), the roadmap's stage 1 row and TECH-STRATEGY.md sections 2, 6 and 7. No repository file was changed except this one. Line numbers are lines in 0519b64.

## Verdict

1. **Sound with changes.** The design is right and the code facts are mostly accurate. The plan is not yet safe to promise.
2. The weld inventory is real but mis-aimed. All 17 welds exist. Only about 7 of them cross a planned crate boundary. About 10 welds that do cross a boundary are missing.
3. The missed welds are the ones that would stop the split compiling: the engine calls the library, the sound-card code calls the library, the stem code calls the sound-card code, and the event log is not real-time safe.
4. T12 (replace the decompiled DSP) contradicts the user's recorded decision of 13 Nov: "dont change the code, i will remedy all issues as we progress to public in 2 years". TECH-STRATEGY.md section 7 lists the DSP replacement as a remedy for later, "no work now". It should leave stage 1, with G4, U7, U9, R6 and R7.
5. The biggest technical risk is moving about 60 to 80 stateful handlers (cue, loops, jumps, sync, flux, effect changes) onto the audio thread. The offline golden renders cannot detect drift here, because offline there is no stale screen position to differ from.
6. The tests will not all pass after the copy as the spec lists it. Several tests read files the spec drops (reference/baseline, reference/parity, reference/handoff/hv085, tools/release.ps1). Tests in one crate use test helpers from another crate that cannot be seen across a crate boundary.
7. Sizes: T6 is not "L". Realistic is XL (8 to 12 weeks). The critical path of about 13 weeks is optimistic. With T12 out, I would plan 16 to 22 weeks critical path and about 20 to 26 weeks of effort.
8. Recommended first milestone: the same app, four crates, the old mirror kept, only the welds that block the split cut. About 6 to 9 weeks. It meets the roadmap's literal deliverable ("the same app on a separate engine") and its three gate items.
9. Second milestone: one vertical slice (transport and loops) through registry, dispatcher and replica, after E2 has run. This proves the risky idea before the bulk of the work.
10. Rule check: rules 1, 2 and 4 are mostly met; rule 2 is only half delivered (every real command is still "now"); rules 3 and 5 are correctly out of scope.

---

## 1. Claims checked

Verdicts: confirmed, corrected, wrong, unverified.

### 1.1 What the code is today (spec section 1)

| Claim | Verdict | Evidence | Note |
|---|---|---|---|
| 79 source files | confirmed | git ls-tree app/src: 79 | |
| 83,834 lines | confirmed (close) | 83,710 by line count | Immaterial. |
| Engine side about 16,800 lines; screen side about 26,400 | confirmed | 16,795 and 26,406 for the spec's two file groups | |
| 681 test functions | confirmed (close) | 679 test attributes; audio 49, collection 35, x1 32, fx 24, djmode 22, engine 21 match exactly | Two may be written another way. Run the census in T2 to settle it. |
| 20 picture tests | confirmed | visual_tests.rs: 20 | |
| rt.rs 1,625 lines; queue 4,096 slots | confirmed | rt.rs:36 (CMD_QUEUE), file length | |
| About 138 synced fields in 5 groups | confirmed (within 1) | rt.rs:80 to 250: deck 57, engine 53, loop recorder 13, effect unit 12, rack 2 = 137 | |
| 10 hand-written message kinds | confirmed | rt.rs:291 to 313: Track, Stems, Cues, Grid, Preview, FxProc, LoopBufs, LoopOp, AuxRing, RecFeed | Plus Pos and Flux, which are special-cased. |
| Link::push compares the mirror with the last known state and sends differences | confirmed | rt.rs:807 to 900; pull at 761 | Pull also calls push first (rt.rs:762). |
| Positions patched with a catch-up rule | confirmed | rt.rs:323 (catch_up), 341, 456, 788 | Applied on both sides. |
| About 120 functions take &mut Engine or &mut Deck | corrected (low) | 130 take &mut Engine and 13 take &mut Deck; about 129 of those are in screen, driver and test-script files | Expect 130 to 140, not 120. |
| About 1,600 lines in screen files read or write engine state | unverified | A narrow count gives about 1,000 lines | The figure depends on what counts. 93 direct assignments and about 87 field borrows in the ui_ files are the writes that matter. |
| Ctl has about 130 entries; Effect has eight ways to act | confirmed | keyboard.rs: 127 Ctl entries; Effect has Set, Toggle, Press, Release, Trigger, Value, Step, Reset | |
| Act has Key, Fx, Deck; apply handles Fx and Deck | confirmed | x1.rs:1079 to 1084, 1429 to 1431 | |
| Test script Action is a third vocabulary | confirmed | testrun.rs:39 to 57: 13 kinds | It only covers play, sync, master, clock, pattern player, key lock, tempo, effect, stem, load. See section 3, T2 note. |
| Commands are carried out in ui_controller.rs, apply_key and its helpers, lines 447 to 1500 | confirmed | ui_controller.rs:447, 509, 585, 608, 1347, 1397; file is 2,935 lines | The helpers mix engine and screen work, as the spec says. |
| The screen already sends some commands directly | not in spec | ui_controller.rs:684 to 690: loop recorder buttons call the link's send with a loop operation | A precedent for the new design. |
| audio.rs 5,324 lines, 21 process-wide statics | confirmed | audio.rs: 21 | |
| workpool.rs 179 lines, HV-094 pool | confirmed | workpool.rs | Uses raw pointers to decks (workpool.rs:28 to 75). |
| orig_dsp.rs 410 lines | confirmed | | |
| Statics: recorder 9, track 9, sys 8, rt 6, witness 4, health 4 | confirmed except health | health has 3 | Immaterial. |
| Windows-only blocks: audio 12, sys 47 | unverified | Different count method gives 15 and 77 | Immaterial. Nearly all have a non-Windows fallback, as the spec says. |
| health::event called from about 180 places | confirmed | 181 calls | |

### 1.2 The orig_dsp inventory (spec section 8.1)

| Claim | Verdict | Evidence | Note |
|---|---|---|---|
| Users of the Classic EQ, the Z filter, dry/wet, the limiter | confirmed | engine.rs:80, 234, 251, 352, 360, 1462, 1464, 1503, 2767; fx.rs:2227, 2348, 2362, 2376, 3578; mixer.rs:241, 368, 378 | Lines match the spec. The spec omits fx.rs:3578, a test use. |
| mixer.rs filter_coef reuses the Z filter's constants | confirmed | mixer.rs:241 (glob import of orig_dsp) | |
| Five tests in orig_dsp.rs | confirmed | five test attributes (orig_dsp.rs:348 to 403) | |

### 1.3 The earlier review (spec 3.1)

| Claim | Verdict | Evidence | Note |
|---|---|---|---|
| outputs.rs calls ui_master only in tests | confirmed | outputs.rs:1051, 1054, 1065 | |
| pattern.rs uses X1 code only in a test | confirmed | pattern.rs:810 | |
| track.rs uses app settings only in a test | confirmed | track.rs:1136 | |
| wave.rs uses ui_deck constants at lines 427 and 429 | corrected | wave.rs:425 and 427 | Both are screen files, so harmless. |
| egui in library, stemdeck, nistem, wave, keyboard, tags | confirmed | library.rs:9, 34, 36, 199, 945; stemdeck.rs:17, 34, 52, 260 to 271; nistem.rs:21; tags.rs:139 to 143; keyboard.rs:7, 738 | |

### 1.4 The welds W1 to W17 (spec 3.2)

All 17 are real. The last column says whether the weld crosses a planned crate boundary. Only those must be cut for the split. The others are tidy-ups between two files that both end up in the app crate.

| ID | Verdict | Evidence | Crosses a crate boundary? |
|---|---|---|---|
| W1 | confirmed | midi.rs:311 (ui_controller Hub midi_ping) | No (app to app). |
| W2 | confirmed | rig.rs:654, 662 (learn_into) | No. |
| W3 | confirmed | pregig.rs:799 | No. |
| W4 | confirmed | syscheck.rs:189 (X1 ids), 215 (update URL) | No. |
| W5 | confirmed | collection.rs:1629 (x1 import), 2261 (app saving_allowed) | No. |
| W6 | confirmed | dropin.rs:33 (app deck_name) | No. |
| W7 | confirmed | x1.rs:2033 (app Settings file) | No. |
| W8 | confirmed | midi.rs:536 (x1 tsi helpers) | No. |
| W9 | confirmed | library.rs:725 (wave column), 1227 (wave fmt_time) | Only because the spec moves the analysis half of library.rs into the engine. Then yes. |
| W10 | confirmed | lines as listed | Yes for stemdeck.rs and nistem.rs (engine). No for library, tags, keyboard (app). |
| W11 | confirmed | audio.rs:3030, 3051, 3073 (install reset functions) | Yes (sound card to app). |
| W12 | confirmed | install.rs:157, 282, 743 (update) | No. Goes away with the updater. |
| W13 | confirmed, fix is wrong | engine.rs:1608 calls recorder set_lr_on; the flag is a process-wide atomic (recorder.rs:361 to 364) | Yes. See note below. |
| W14 | confirmed | workpool.rs:113 (sys boost_audio_thread) | Yes. |
| W15 | confirmed | track.rs:244 (health event), 321 (library data_dir), 352 (library hash_str) | Yes. |
| W16 | confirmed | ui_master.rs:98 (mixer_kv), 149 (apply_audio_kv), 159 (load_mixer_kv); app.rs:1131, 1645 | No compile weld. The screen reads engine fields, which is the right direction. It is a design tidy-up, not a split blocker. |
| W17 | confirmed | engine.rs:119, 288, 457, 484, 498; rt.rs:83 | No compile weld. It is only a number. Renaming it "source" is optional. |

Note on W13: the spec says "the engine sets a field; the audio side reads it". The flag is read by the sound-card input callback, which runs on a different thread and has no access to the engine (the output callback owns it). A field in the engine cannot be read there. The fix needs a shared flag handle given to the engine when it is made, or a message to the input side.

### 1.5 Welds the spec missed

Found by listing every reference from engine-side and sound-card-side files to files the spec puts in the app, in product code and in tests.

| ID | What | Evidence | Why it matters |
|---|---|---|---|
| M1 | transport.rs (engine) names the library's track entry type | transport.rs:794 (store_edits takes the library Entry); tests at 1206 to 1236 | The engine would depend on the app's library. Needs the entry type or a plain "edits" struct in the engine. Not in the spec. |
| M2 | stems.rs (engine, behind the stems feature) calls the sound-card crate and the library | stems.rs:111, 858, 860 (sys), 811 (crash), 469, 797 (library data_dir), 390, 780 (health) | The engine cannot depend on combine-io. Needs hooks or a move of the child-process side. D9 touches this but the spec does not list it. |
| M3 | Sound-card side files call the library for the data folder and clock | audio.rs:213, 237 (library data_file, write_data); sys.rs:1414, 1419 (user_music_folder); power.rs:197; crash.rs:23, 39; health.rs:239, 246, 446 | The spec's Paths object (W15) is only designed for track.rs. combine-io would depend on the app. All of these need the same Paths object. |
| M4 | crash.rs and health.rs call the app's version function | crash.rs:46, 101; health.rs:258 | Small. Needs a version passed in. |
| M5 | fx.rs, pattern.rs, rt.rs also use the health log | fx.rs:2650, 2655, 2664; pattern.rs:63; rt.rs:28 (the Stats type) | Covered by the spec's diag idea (4.4). But see M10: the call is not real-time safe. |
| M6 | Test-only references the spec does not list | engine.rs:2015 (library DEMOS); transport.rs:1206 to 1236 (library); outputs.rs:692 (recorder); track.rs:1152, 1215, 1259, 1360, 1462, 1572; stems.rs:902, 920; stemdeck.rs:616, 618 (egui colour) | These tests cannot move into the engine crate unchanged. |
| M7 | Test helpers shared across the planned crates | audio.rs:4352, 4374 use rt::tests::alloc; sync_tests.rs:260 uses rt::tests::clicks | A test-only module in one crate is invisible to another crate. The counting allocator (rt.rs:1600) is a global allocator for one test binary. A shared test-helper crate or feature is needed. Not in the spec. |
| M8 | Engine-side file has Windows-only code in a test helper | rt.rs:1558 (cfg windows, in the alloc helper) | The spec says the engine crate has no Windows-only code. True for product code, false for this helper. |
| M9 | Source files read other repository files at compile time | fx.rs:2841 (reference/parity/fx-defaults.md); library.rs:1400; collection.rs:2773, 2774; midi.rs:1104, 1105; x1.rs (reference/parity files); stems.rs:1038 (tools/release.ps1); visual_tests.rs (reference/handoff/hv085); pattern.rs:28 to 35 (kit sounds in app/assets) | These fail to compile if the file is missing or the relative path changes. The spec's keep list (2.4) does not name reference/baseline or reference/parity, and drops reference/handoff and tools/release.ps1. G1 and G8 would fail. |
| M10 | The event log is not safe on the audio thread | health.rs:213 to 223: takes a lock, builds two strings, sends on a channel. The callers build their text with a format call first (fx.rs:2650 to 2664) | If effect-unit handlers run on the audio thread, these calls break the no-lock, no-allocation rule. "Same calls, no dependency on the app" (spec 4.4) is not enough. The event needs a fixed kind and plain numbers, formatted elsewhere. |
| M11 | build.rs does four jobs, not two | build.rs: Signalsmith stretcher; ASIO native code; the exe icon resource; the commit stamp | The spec sends build.rs to the engine. The icon and commit stamp belong to the app, the ASIO part to combine-io. |

### 1.6 Side-by-side hazards (spec 2.5)

| Claim | Verdict | Evidence | Note |
|---|---|---|---|
| install.rs around 427 removes other installs | confirmed | install.rs:415 to 436 (old_copies, standing permission, deletes for good) | It finds copies by file name containing "harvesta" and the product name inside the file (install.rs:508 to 513). |
| datafolder.rs line 26 and 42: shared %APPDATA%\Harvesta | confirmed | datafolder.rs:25 to 26 (DATA_DIR), 41 to 42 (HARVESTA_DATA_DIR) | |
| install.rs lines 12, 13, 173, 276, 369 | confirmed | 12 (folder), 13 (exe), 14 (uninstall key), 173 (DB2 reset task name), 276 (Settings > Apps entry), 369 (LOCALAPPDATA folder) | |
| single.rs lines 117, 119: single-instance mutex | corrected | The mutex name is single.rs:18. Lines 117 and 119 are the window title prefix and the splash class name. | The title prefix matters: the running instance is found by title and can be asked to close (WM_CLOSE posted at single.rs:203). Same danger, different line. |
| Not in the spec: v1 can delete Combine Pro | missed | install.rs:508 to 513 (marker strings "Harvesta PRO" and "harvesta_pro"; file name must contain "harvesta") | The reverse danger. The proposed exe name combine_pro.exe is safe. But the app crate is to be called harvesta, and a binary named after its crate would match. Name the binary explicitly. |
| Not in the spec: power plan | missed | power.rs:17, 19, 197: switches to a plan named "DJ USB audio" and keeps a restore note in the data folder | Two programs with two data folders can each record the other's plan as "the previous plan". Only one program should run at a time. |
| Not in the spec: devices | missed | One ASIO device (the DB2) and the X1 are exclusive; the DB2 reset task restarts the device | Running both at once on the Yoga is not possible. State "one at a time" in T1. |

### 1.7 The mirror, the queue and the threads

| Claim | Verdict | Evidence | Note |
|---|---|---|---|
| The audio thread owns the true engine; the screen owns a predicted copy | corrected | rt.rs:661 to 694 and Snap (rt.rs:250 to 264) | Only the synced values (deck 57, engine 53, loop recorder 13) flow back to the screen. Effect unit values, cue lists, grids, tracks and stems flow one way only, from the screen to the audio thread. The screen is the owner of those today. The spec's "one true state in the audio thread" is a change, not the current situation. See D4. |
| Queue is lock-free | confirmed | rt.rs:23, 377, 662, 699: rtrb ring buffer, one producer | Single producer. The producer sits in the link, which is in the app, used only on the screen's thread (app.rs:634, 2473 to 2655). |
| Status comes back through a triple buffer | confirmed | rt.rs:379, 664, 702 | Also single consumer. See D2. |
| Pull puts unfinished edits on top of a fresh status | confirmed | rt.rs:761 to 805 | |
| X1 and MIDI input arrive on the screen's thread | confirmed | x1.rs (thread sends messages on a channel); midi.rs:234 (own thread, channel to the screen); ui_controller.rs poll | So every writer today is the screen thread. |
| The audio thread today applies only field values and objects, never the handler functions | confirmed | rt.rs:388 to 410 (apply_commands then render) | This is why the move to audio-thread handlers is a real change of behaviour, not a refactor. |
| An offline render without a sound card already exists | confirmed | engine.rs:1447 (render), engine.rs:2046 (multi-core test renders 40 blocks offline) | T10 is smaller than the spec says. T2's golden renders can start from this. |

---

## 2. Answers to D1 to D12

**D1. Same handler on the replica and the audio thread for playhead-reading actions?**
Yes in principle, with four conditions. I read the handlers in transport.rs (cue_down 135, loop_in_press 571, loop_out_press 585, beat_jump 606, hotcue_down 283, store_cue 338) and engine.rs sync_deck (1259).
- They are plain functions of deck state. They use no clock and no screen state, so they can run on both sides. They read the playhead and write it back (cue_down sets the playhead to the cue point). On the audio thread they would use the true playhead, which is more accurate than today (the screen's is up to a frame stale, and catch_up patches it).
- Condition 1: several handlers sometimes allocate. hotcue_down jumps if the cue exists but adds a cue if not (a list push). store_cue pushes. rename_cue takes text. So "real-time or prepared" must be decided per path, not per command. Split into a jump command (real-time) and a set command (prepared, whole list handed in), and let the client pick using the replica. Queue order guarantees the new list arrives before the jump.
- Condition 2: a few handlers use screen state. Move size (ui_controller.rs:708), tap-tempo points (710) and the clock tap's screen time (679) must become parameters carried by the command, with the device event time instead of frame time.
- Condition 3: toggles. Today the screen sends the resulting value, which is idempotent. If a toggle runs on the audio thread, a stale screen can show "playing" while the audio side has just stopped at track end; the press then restarts play. Prefer commands that say "set to on/off" from what the user saw, and keep true toggles for hardware buttons that mean "flip".
- Condition 4: Pattern Player play uses the effects' clock read from the screen (ui_controller.rs:515 to 518 and fx.rs:2662). It has the same staleness and the same fix.
- Not needed in the screen's copy: an absolute seek (a waveform drag) carries its own target; the spec says so.
- What the golden renders cannot show: offline, the screen's position equals the audio position, so old and new paths give identical output even if live they differ. Only the live test (G10) and an injected-lag test can see this. See section 3.

**D2. How can several threads submit? What does rt.rs use?**
rt.rs uses the rtrb ring buffer (rt.rs:23, 699), which has exactly one producer and one consumer. The producer is held by the link (rt.rs:662), which the app owns and calls only from the screen's thread. Every controller reaches it through that thread. So there is no multi-producer problem today.
Options if several threads must submit:
- One lock around the producer. Simple. Safe, because only non-real-time threads take it and the audio thread never does. Cost: a rare wait between two client threads.
- One ring per client thread, all read by the audio thread in a fixed order, with a shared counter giving a global sequence number. Lock-free. A little more audio-thread work. Best fit for the later Console and network doors.
- A channel from all clients to one host thread that owns the single producer. Adds a thread hop (delay).
I recommend the lock first (stage 1 has one real submitter anyway), designed so it can become the per-client rings. E2 variant B has no result and its folder is empty ("start again", experiments-results.md:22), so run it before T5.
Also note the status path has the same limit: the triple buffer has one consumer (rt.rs:664). The spec's "Console reads the same view" needs a second stage that fans the snapshot out to several readers. Not in the spec.

**D3. Macro table or derive?** Keep the existing declarative macro (rt.rs:42) and extend it. A derive needs a separate proc-macro crate and more build time. The extension must carry unit, range, help text and access class per field. That writing is real work: about 137 fields and 60 to 80 actions each need a unit, range and sentence. Budget it in T8; it is not just a generator.

**D4. Replica inside the host; is it acceptable given the screen locks for a frame?** Acceptable, and better than today, but state two corrections. First, the audio thread does not own all state today (section 1.7); the new split of ownership must be written down per field group. Second, the screen holds the engine mutex across a whole frame (app.rs: 7 places, visual_tests.rs: 25). If the replica is private to the host and the screen gets only a read view, the mutex goes away and the compiler enforces rule 1. But then the 25 picture-test locks and the 7 app locks all change in one step.

**D5. Where does the pending-edit overlay go?** Keep it inside the replica, keyed by command sequence number, as the spec proposes. It replaces rt.rs's pending list and the applied count (rt.rs:768). Caution: the applied count today counts commands popped. With coalescing and a shared sequence number the count must be per submitted command, not per queue slot, or merged commands will leave stale overlays.

**D6. serde only in combine-api and the xtask?** No objection. The engine has no serde today. Internal messages carry track objects and buffers (rt.rs:291 to 313), so they cannot be serialised anyway; only the API-level commands can. Keep the line between the two clear in the registry.

**D7. Rate-independent tick instead of frames plus epoch?** Frames plus epoch is enough. The frame counter lives in the engine object that survives a device reopen (rt.rs:380 to 383), so it continues. A tick adds a conversion for no stage 1 gain. Name the clock domain in the time type, so a second sound card in stage 10 can have its own.

**D8. Which Ctl entries are screen-only?** From ui_controller.rs state_of, key_trigger and key_step:
- Pure screen: Tooltips, ShowValues, Fullscreen, OnlyBrowser, ListUp, ListDown, ListSelect, TreeSelect, Browser, Favorite, Modifier (a controller shift state), SendMonitorState (resends LED state), Cruise (an app client).
- Library-selection dependent, so they become "load this track" after the app resolves the track: LoadSelected, LoadNext, PreviewPlay.
- Recorder, app-side: RecRecord, RecCut.
- Read-only feedback for lights: DeckLoaded, DeckLevel, MasterLevel.
- Engine commands but using screen-held parameters: ClockTap, Grid, BpmAdjust, MoveCueBwd, MoveCueFwd.
That is about 20 of 127. The rest map to engine commands. A complete table is a T5 deliverable.

**D9. Stem paths.** stemdeck.rs plays stems in the engine; stems.rs makes them in a child process through stemjobs.rs. Today stems.rs (engine side) calls the sound-card crate and the library (M2). Treat stem creation as an app job in stage 1, as proposed, and move the child-process parts (sys and crash calls, data folder) to combine-io or the app. Do not make it an engine job until the dependency is cut.

**D10. Which machine has the reference product?** Cannot be answered from code. The memory notes say the Yoga is the test laptop and the Carbon had Traktor. This only matters if T12 stays.

**D11. First run on a test laptop before T1's renames?** No. T1's renames must come first. In addition to the spec's list: only one of the two programs can run at a time on a laptop (the DB2 and the X1 are exclusive devices), the power plan restore note can confuse the two programs, the DB2 reset task would restart the device under the other program, and the exe's binary name must not contain "harvesta" or Harvesta 1's Setup may delete it.

**D12. Picture tests and the engine lock.** The tests lock the engine in 25 places (visual_tests.rs) and the app in 7. Replace with one call that gives the test a read-only view of the host's replica (a function that takes the view). That is a small, mechanical change if the view type exists first, so do it at the start of T6, not the end.

---

## 3. Sizing, order and a faster first milestone

### Is about 13 weeks critical and about 22 weeks of effort plausible?

The arithmetic holds (S 0.6, M 1.5, L 5 weeks gives 13.7 and about 24). The sizes do not.

| Task | Spec | My view | Reason |
|---|---|---|---|
| T1 | S | S to M | Add the missing keep-list items (M9), the binary name, and a decision on the test that reads release.ps1. |
| T2 | M | M to L | The test script language cannot express loops, cues, EQ, filters or the crossfader (testrun.rs:39 to 57). Golden sessions need a richer driver. The common driver is the Effect path, which needs a headless app. |
| T3 | M | M to L (2 to 3 weeks) | Cut only the welds that cross a boundary (about 7 plus M1 to M5). If all 17 are cut as listed it is longer, with no gain. |
| T4 | M | M to L | Cross-crate test helpers (M7), file reads (M9), build.rs split (M11), the asio feature and the vendored patch. |
| T5 | M | M | Fine, if E2 has run. Writing the declaration syntax is the hard part. |
| T6 | L | XL (8 to 12 weeks) | About 130 functions, 127 controls, 60 to 80 hand-written actions, a replica, per-family probes. Plus the real-time rework of conditional allocation, event logging and panic exposure (a panic on the audio thread silences the block, rt.rs:582). |
| T7 | M | M to L | Splitting a block at a command frame touches the key-lock stretcher, the worker pool, EQ glides and the limiter look-ahead. Whether the stretcher gives the same output when fed in two pieces is not checked anywhere. |
| T8 | M | M to L | Includes writing help text, units and ranges for 200 to 300 entries. |
| T9, T10 | M, S | M, S | T10 is cheaper than it looks: offline render exists already (engine.rs:1447). |
| T11 | M | M | A separate, switchable piece. Fine. |
| T12 | L | Remove from stage 1 | See below. |

With T12 out, I would plan about 16 to 22 weeks on the critical path and about 20 to 26 weeks of effort. These are my estimates. Dev has not sized anything.

### T12 and the user's plan of record

TECH-STRATEGY.md section 6, decision 3 (user, 13 Nov, verbatim): "keep the project closed for now, and dont change the code, i will remedy all issues as we progress to public in 2 years." Section 7 lists "orig_dsp.rs ... must be replaced with our own before anything public" under "To remedy before going public (kept as a list, no work now)". ARCHITECTURE-platform.md section 7 question 4 ("OK to replace orig_dsp.rs ... before anything is published?") is still marked open. The spec's 2.1 labels the replacement a user decision for the new repository. I found no record of that decision. I recommend: take T12, G4, R6, R7, U7, U9 and the MECHANICS.md cut out of stage 1, keep them on the remedy list, and ask the user once if they want it earlier. This also removes the awkward rule that the clean-room worker must not open files in the tree they work in.

### Proposed faster first milestone (call it stage 1a)

Goal: the roadmap's literal deliverable, "the same app on a separate engine". Keep the old mirror and the old three command vocabularies. No behaviour changes, so the delay risk is nil by construction.

1. T1 with the corrections: renames, guards, the keep list including reference/baseline, reference/parity, the assets, a decision on the release.ps1 test, an explicit binary name.
2. E2 variants A and B in parallel (needed later; no dependence).
3. T2 reduced: the test census; three to four golden renders that Engine::render can already produce offline; the screen captures; the M3 load baseline on the copy.
4. T3 reduced: cut only the welds that cross a boundary: W9 (if analysis moves), W10 (stemdeck, nistem), W11, W13 (with a shared flag), W14, W15, plus M1 to M5. Leave W1 to W8, W12, W16, W17 for later.
5. T4: four crates, with a small test-helper crate for the cross-crate helpers (M7).
6. Gate 1a: tests (G1), screen (G2), load (G6), cargo tree rules (G8), side-by-side checks, a one-hour soak (G9). Delay (G5) is only a sanity check here.

Estimate: 6 to 9 weeks, one writer, T2/T3/T4 mostly in sequence. This gives Dev a working four-crate repository early, and the user something to compare.

### Second milestone (stage 1b): one vertical slice

After E2: registry, dispatcher, replica and the transport and loop families only (6a and part of 6b), with the old path kept for everything else. This is where D1, D2 and R1 are tested on the actual gig-critical actions with live data. If it goes badly, there is a cheaper fallback: run the command handler on the host thread against the replica, as today, and send the resulting field changes. That keeps one command list, a log, a registry and a manifest, and moves only the future-dated commands (those that need the true playhead at their time) onto the audio thread. Decide after the slice.

### Stage 1c

The remaining families, timeline, manifest, ask and watch, Link as its own optional task. Then T13.

### Order changes worth making

- Do the compile-blocking welds before the rest of T3 (smaller, proves the split).
- Run E2 before T5, not inside it.
- Do the read-only view for tests (D12) at the start of T6.
- Do T10 (offline host) with T2, since it already largely exists.
- Take T12 out.

---

## 4. Biggest technical risks, in order

1. **Audio-thread handlers (R1 and more).** Moving about 60 to 80 stateful actions to the audio thread changes behaviour for cue, loops, jumps, SYNC and Flux, and exposes the audio thread to allocation (cue lists, text), locks and logging (M10) and panics. The offline golden renders cannot see the staleness difference, so G3 gives false comfort. Add a test that renders the same session with an injected delay between screen position and audio position, and keep the live G10 test.
2. **T6 size and coordination.** An XL task with a risk that the first family reveals the design is wrong. Mitigation: the vertical slice (stage 1b) and the host-side fallback.
3. **Scope conflict over T12.** Work the user said not to do now would consume the stage's largest single task.
4. **Test and build plumbing.** Tests that read files outside the crates, cross-crate test helpers, compile-time file includes. These make G1 fail for dull reasons if they are not found early.
5. **Single-producer limits twice** (command queue and status buffer). Fine for stage 1 with one thread submitting. They will bite in stage 2 when the Console is a second reader and later writer.
6. **Block splitting in the scheduler (T7)** against the key-lock stretcher, the worker pool and the limiter. Not checked in the spec.
7. **Event log on the audio thread (M10).** A small thing that silently breaks the real-time rule.
8. **A dispatcher stamps and logs each command.** Cost is small if the ring is lock-free and writes are fixed-size. The spec says so; E2 variant A will confirm.

---

## 5. Check against the five backbone rules and the roadmap gate

| Rule or gate | Result | Notes |
|---|---|---|
| 1. One state, changed only by commands | Mostly met | The replica is a second copy, labelled a prediction. That is acceptable but the spec should say which fields are owned by the audio thread (status, time-critical) and which by the host (cue lists, grids, effect unit values, tracks; they are host-owned today, section 1.7). The "no back door" check is good. The compiler-driven plan (5.6) only works if the engine is no longer reachable through the mutex (D4). |
| 2. One timeline, time in samples and beats, Link-compatible, outputs report delay | Half met | The scheduler, epochs, tempo map, delay reporting are present. But all real commands stay "now" in stage 1 (controllers still arrive on the screen's thread). Events in watch (7.1) do not say they carry a frame and a beat; the rule says every event does. Add that. The Link clock is conditional (G11, "only if T11 is in the stage"). The roadmap's note at ROADMAP.md:107 adds the 3 ms test to the gate. The spec makes it optional; U4 asks the user. Say so plainly. |
| 3. Graph of blocks with delay compensation | Out of scope (stage 5) | Fine. Names carry the namespace (7.2), which keeps the door open. |
| 4. Message boundaries between parts | Partly met | Screen-to-engine is by command. Analysis (the library's analyse function) and stem creation remain direct calls with callbacks. Say that these are not yet message boundaries, so no one assumes they are. The track-load job needs a "track reference" that the engine can resolve; the engine has no registry of tracks today (the test script loads by path, testrun.rs:53). Define the reference and who resolves it. |
| 5. One stream-input block | Out of scope (stage 10) | Name the clock domain in time types, as above. |
| Roadmap gate: all existing tests pass | Present (G1) | Will fail on the missing files (M9) and cross-crate helpers (M7) unless T1 and T4 are fixed. |
| Roadmap gate: no added delay | Present (G5) | The measurement is well designed. E2 has no result yet. |
| Roadmap gate: same processor load | Present (G6) | Good: re-baselined with HV-094. |
| Roadmap line 107: Link 3 ms alignment | Present, conditional | See rule 2. |
| Roadmap: "Harvesta runs on it unchanged" | Present (G2, G10) | |
| V2-060 seam 4a, "all screen actions through the command list" | Present | ARCHITECTURE-platform.md:80 sized it at about one week. The spec shows it is far larger. Update the roadmap when the re-size is agreed. |
| V2-063 and V2-064, v2 parts | Present | Time stamps, delay reporting, E2 and the timing probes. |
| The user's closed-for-now, no-clean-up decision | Violated by T12 | Section 3. |
| Memory rules: Demucs weights, never delete music | Respected | T1 check script covers weights; no command deletes music (7.6). |

## 6. Things in the spec worth keeping

- The compiler-finds-the-writes method (5.6), with the screen given a read view.
- Latest-value-wins for continuous controls, with one correction: relative controls (steps, jog, scratch deltas) must add up, not drop. In today's code a step is turned into an absolute value from the replica (ui_controller.rs:1397 to 1420), which is safe; keep that, and mark the class explicitly.
- The side-by-side rules (2.5). They are right and the order (before any run) is right.
- The probes and the three-run scatter rule for gates G5 and G6.
- One command family per merge, with the old path kept until the family passes.
- The test census and the "no lost test" rule.
