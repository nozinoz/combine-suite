# Combine Pro and Harvesta 2: the platform architecture

**Revision 16 Nov 2026.** Second pass of the 15 Nov rewrite, for bench gate item 2. It brings the text up to the 16 Nov experiment results and decisions and to the stage 1a plan, corrects the 22 stale or contradictory statements and adds the 9 missing sections listed in specs/architecture-rewrite-needs.md, and writes the 8 open decisions as the main chat answered them on 16 Nov (section 15). Sources: specs/architecture-rewrite-needs.md, specs/stage1a-plan.md, specs/stage1-engine-and-api.md, specs/stage1-review.md, ROADMAP.md, specs/experiments-results.md, specs/screen-crash-analysis.md, reference/handoff/stage1a-determinism.md, reference/handoff/stage1a-testkit.md, specs/stage2-console.md, specs/protocols-v2.md, NAMES-v2.md. **This revision awaits its independent review** (decided 16 Nov, Q7: an independent review plus a Dev read; the main chat arranges both). Nothing in it has been read by Dev yet. A document only: nothing here is built by it.

**Where else to look.**
- Order of work, stages and decisions: [ROADMAP.md](ROADMAP.md) (ROAD). This file names stages but never sets the order.
- Names: [NAMES-v2.md](NAMES-v2.md). Combine Pro is the suite's name, not a version.
- Message shapes, ordering, versions and errors: [specs/protocols-v2.md](specs/protocols-v2.md) (PR; P1 to P8). This file points there instead of repeating them.
- Stage 1: specs/stage1a-plan.md (1A, the current build plan for 1a), [specs/stage1-engine-and-api.md](specs/stage1-engine-and-api.md) (S1, revised 16 Nov; parts are older than 1A and 1A wins where they differ) and specs/stage1-review.md (S1R). Stage 2: specs/stage2-console.md (S2C).
- Technology list: [specs/technology-choices.md](specs/technology-choices.md). Branches, tests and the release bar: [specs/delivery-approach.md](specs/delivery-approach.md) (DA). Vendor-derived code: [specs/vendor-code-review.md](specs/vendor-code-review.md) (VCR).
- Screen crash: specs/screen-crash-analysis.md (SC). Replay: reference/handoff/stage1a-determinism.md (DET). Test welds: reference/handoff/stage1a-testkit.md (TK). Experiments: specs/experiments-results.md (EXP).
- The backbone and the remedy list: [TECH-STRATEGY.md](TECH-STRATEGY.md) (TS).

**Marks.** **Decided** = the user's decision, with its source. **DECIDED 16 Nov (main chat)** = answered by the main chat on 16 Nov; the tag names the question (Qn) so one line can change if the user overrules it. **Proposed** = written in a spec, not yet accepted or confirmed by Dev. **Open** = not settled; each open item carries a recommendation. **[unverified]** = could not be checked from the files read for this revision. Code facts are from 1A (rc.49 scan; Dev's check on rc.56) and the v2-s1a0 dry run, read-only; the older S1 facts at `0519b64` (rc.43) are kept only where marked.

**Gate status.** This revision is one part of gate item 2. E2 has passed on the Yoga, with the real DB2 ASIO driver and again under DJ power mode (EXP, section 14). E1 passed on the Yoga for items 1 to 5 and 9, and is closed without item 6 (DECIDED 16 Nov, Q6). What remains of the item is the independent review of this text.

---

## 1. The picture

NAMES-v2.md gives three layers, bottom to top: the **Combine Engine**, **modules** that connect to it (Harvesta, Crate, later ones), and **blocks** that plug into a module (decks, effects, instruments, plug-ins). A block's sound is processed by the engine on the module's behalf.

Inside the code, the engine side splits further. This table maps the architecture layers to the crates of 1A and to the NAMES terms.

| Layer | What it holds | Crate | NAMES term |
|---|---|---|---|
| Screens and modules | The Traktor-style screen, Preferences, panels, controllers (X1, MIDI, keyboard), the library until Crate takes over, the updater | `harvesta` (later each module's own crate) | Module: Harvesta, Crate; the Console's screen |
| Contract | Command envelope, time types, ids, scopes, error codes, manifest structures, API version | `combine-api` | Combine API |
| Command list | Registry, dispatcher, command log, policy hook, manifest (stage 1b) | `combine-engine` | Combine API (the engine side of it) |
| Blocks and processors | Decks, effects, instruments; from stage 5 a graph of slots holding blocks; outside plug-ins in a worker | `combine-engine`; worker process from stage 8 | Block, slot, plugin |
| Engine | Clock and timeline, mixer, buses, the host (real-time link, snapshots, scheduler), the offline host, the time-stretch builds (Signalsmith, Rubber Band R3) | `combine-engine` | Combine Engine |
| IO | Sound cards (cpal, ASIO), the audio supervisor, thread priority and keep-awake, the recorder's device half, the stem code and child process (`stems`, `stemjobs`, `stemmask`, `livestems`), log and crash tools | `combine-io` | Part of the Combine Engine to a user |

In stage 1, decks and effects are still inside `combine-engine`. Stage 5 moves them onto the block contract, which is why command names carry a namespace and targets are parameters (S1 7.2).

```
  Modules      Harvesta · Crate · Console · scripts · Combine Assist      (clients)
                   |  commands down, state and events up, all time-stamped (P1, P2, P5)
  Contract     combine-api: types only
                   |
  Engine       combine-engine: registry · dispatcher · host · timeline · decks · mixer · effects
                   |  from stage 5: graph of blocks, delay compensation, scheduler across cores (P3)
  IO           combine-io: sound cards · supervisor · threads · recorder device half · stem jobs
  Data         Crate's library service: one SQLite file per library (P6)
  Files        skins, mappings, settings, layouts in one shared versioned format (P8)
```

### 1.1 Products on the platform

| Product | What it is to the architecture | Stage | Spec |
|---|---|---|---|
| Harvesta | The first module; Harvesta 2 is the 1.x screen on the new engine, then grows | 1 onwards | 1A, S1 |
| Combine Console | A second client in a second process: watch-only first, a full desk later | 2, 7 | V2-066; S2C |
| Trellis (controller cues) | A song's saved moves, stored in Crate's record, played through ordinary blocks | 3, 6 | specs/trellis-v1.md |
| Crate | The library service and its own window; every module reads tracks and sounds through it | 4, 6, 9 | specs/crate-record.md, specs/crate-stage4-plan.md |
| Combine Kit | The block contract, dev host, test bench and template | 5; 1.0 in 6 | V2-070 |
| Combine Assist | An MCP client of the local door, read-only at first | After 4 | P5, V2-093 |
| Combine Package Manager | Installs and updates the engine, modules and blocks | 9 | V2-072 |
| Combine Link | The wired link between laptops | 11 (v3) | P7 |

---

## 2. Crates and rules

### 2.1 Crate rules (accepted by Dev, 16 Nov: 1A section 1.1, "Dev's answers", all seven proposals accepted with conditions; slices 1 to 5 are built on the `stage1a` branch, slices 6 to 9 are not)

Slices 1 to 5 (workspace, baselines, the two hubs, engine-side welds, sound-card-side welds) exist as commits on `stage1a` (git log: slice 5 is `afd03fc8`). Slice 6 onwards, where files move into crates, waits for the bench (section 12). Whether the weld inventory is empty after slice 5 is [unverified]: the weld script was not run for this revision.

| Crate | May depend on | Must not contain |
|---|---|---|
| `combine-api` | Nothing of ours; no `serde` in 1a (DECIDED 16 Nov, Q3: added in the first 1b slice) | Any sound, device, screen or file code |
| `combine-engine` | `combine-api`, symphonia, rustfft, rtrb, triple_buffer; the C++ builds of Signalsmith and Rubber Band R3 (1A Dev answers, item 4) | egui, eframe, cpal, windows-sys, `ort`, any `cfg(windows)` in product code |
| `combine-io` | `combine-engine`, `combine-api`, cpal, windows-sys, the `asio` build; `ort` and `flacenc` behind the `stems` feature (1A 1.1, Dev accepted 16 Nov) | egui, screen code |
| `harvesta` | All of the above, eframe, rfd, image, ureq, windows-sys | Writes to engine state: the rule holds from the first 1b command family (see below) |

**Dated rules.** In 1a the old mirror, the three command vocabularies and `pub` engine fields stay on purpose (1A 0.2, 1.3). "The screen never writes engine state directly" therefore holds family by family from stage 1b, not before. "`combine-api` has no `serde`" holds until the first 1b slice (DECIDED 16 Nov, Q3).

**The rules are tests.** An automated test reads `cargo tree` and enforces the table (S1 gate G8; 1A slice 8). The rules apply to product code. Test-only code may reach across: the `testkit` feature of `combine-engine` (section 2.2) and its test-only `cfg(windows)` allocator helper are allowed (1A slice 6; TK "Design"). A push check confirms that the release build's `cargo tree -e features` shows no `testkit` (TK risk 3). Only `combine-io` and `harvesta` hold `cfg(windows)` product code (1A slice 7).

### 2.2 Build and test architecture

From 1A (sections 1.2 group E, 2) and the slice 0 dry run (v2-s1a0-results.md, 16 Nov).

- **Workspace root.** A root `Cargo.toml` with `[workspace]`, members `app` and the crates. The `[patch.crates-io] asio-sys` (path `vendor/asio-sys`), the dev profiles and `.cargo/config.toml` (static libstdc++, libgcc and winpthread flags, `CXXSTDLIB = ""`) sit at the root, with `[build] target-dir = "app/target"` so the exe still lands where Packaging's scripts expect it. Dry run: the static flags work from the root with no extra DLL imports, and `target-dir` works for the debug build. Not yet tried: the release and sign build, `tools/release.ps1`, `tools/laptop-run.ps1`, and opening the DB2 through the new exe (v2-s1a0-results.md).
- **Features.** `asio` and `stems` live in `combine-io`; the App forwards both (`asio = ["combine-io/asio"]`), so Packaging's build commands do not change (1A group E). `cfg!` in the App no longer sees IO's features: IO exports them as a const and `build_info.rs` reads that (1A, Dev's answers, Q1). The `testkit` feature of `combine-engine` is off by default; IO and the App list it under dev-dependencies.
- **Five `build.rs` jobs** (1A, Dev's answers, item 4): Signalsmith and Rubber Band R3 go to the engine crate; ASIO to IO; the icon and the commit stamp stay in the App. A library crate's `cargo:rustc-link-arg` does not reach the exe, so `-lmingwex` stays in the App's `build.rs` or the root config.
- **Output names.** The package keeps `[[bin]] name = "harvesta_pro"`: setup finds old copies by the strings "Harvesta PRO" and "harvesta_pro" (1A R3). The exe, data folder, mutex, window title and install paths do not change.
- **`cfg(test)` does not cross crates.** Test hooks that were `cfg(test)` become runtime calls or the `testkit` feature: test data-folder isolation through `testkit::isolate()` calling `paths::set_data_dir(temp)` or the `HARVESTA_DATA_DIR` variable; `stretch::with_engine` and `TEST_STALL_MS` likewise (1A, Dev's answers, Q2; TK "Data folder"). With `testkit` no test can reach the real `%APPDATA%\Harvesta` (TK).
- **Test welds.** 52 test lines cross a boundary in 22 tests and 4 fallbacks. Each is moved to the App or IO, copied, or served by `testkit` (TK table). The test census counts by crate plus test name, because 6 moves are splits (TK risk 1).
- **Numbers from the dry run.** `cargo test --workspace`: 774 passed, 52 ignored in the app, on the rc.57 head the dry run used (not the G1 baseline, which is the 891-test census on rc.61; section 5, "Tests"). Clean build 6 min 23 s, incremental 18 s; ASIO build 4 min 36 s; the target directory grows to 8.2 GB after tests (v2-s1a0-results.md).
- **Speed across a crate boundary** (1A R1) is untested. Keep today's `lto` and `codegen-units` (Dev, Q3); run `--keylock-bench` before and after slice 6 as an early signal and G6 on the Yoga as the proof.

---

## 3. Cross-crate services and start-up order

Six small interfaces replace the dependencies that crossed a crate boundary (1A 1.2 and 1.3). They are the only new seams of 1a. All six exist as modules in the one crate as of slice 5 and move with their crate at slice 6 (1A slices 3 to 5; [unverified] as built, from the commit titles only).

| Service | Where it lives | What it does | Set by |
|---|---|---|---|
| Diag sink | `combine-engine::diag`: `event(kind, detail)`, `Stats`, `take_events`, `set_version`, `version()` | The event log every file calls (about 180 call sites). Forwards to a sink; same strings, same lock, same behaviour in 1a. A real-time-safe version is a 1b item (1A slice 3 risk a; S1R M10). It also carries the version string for crash reports and the health log: `version()` is "" until set (1A C5; the 1A plan lists six interfaces and passes the version through diag) | IO installs the sink at start-up (health's file writer); the App sets the version at start-up |
| Paths | `combine-engine::paths`: the data folder (a `OnceLock` global with a setter), `data_file`, `write_data` (with `safe_write`), `hash_str`, `user_music_folder` | One data folder for the engine and IO. `library` re-exports the names, so App call sites do not change. The `Paths` object form is a 1b tidy-up (1A Q2) | The App, once, from `datafolder` |
| Thread hooks | `ThreadHooks` trait in the engine; default no-op | The worker pool's thread boost, core lists and follow-the-audio-cores calls (1A B4). The pool is otherwise untouched | IO supplies the Windows version at start-up |
| Reset hook | `audio::set_reset_hook` | The DB2 reset task, which is Windows set-up code in the App (1A C1) | The App, at start-up |
| LR flag | `engine::io_flags`: the same static with the same setter | The left-right recording flag read by the input callback (1A B1) | Read by IO's recorder |
| `Rgb` | Plain `Rgb(u8,u8,u8)` in the engine | Stem colours without `egui::Color32` (1A B3). The App converts at draw time | n/a |

**Start-up order** (1A R7, slice 3 risk b). The data folder and the sink must be set before the first `event` call, and the hooks and reset hook before the audio stream opens, or early log lines are lost, a worker runs without its priority boost, or the DB2 does not reset. One start-up function in the App installs all of them in one place, with a test that each is set before the stream opens. A test sends an event before set-up and checks that it is kept or queued.

**Tests.** `testkit` supplies the counting allocator, `clicks`, `render_lock`, the demo rows, `scratch`, `song`, `data_base()` and `init()` (TK). `init()` is idempotent, sets the version to "test" and asserts the data folder is under the temp folder. Real hooks are installed only by IO tests, once per test binary (`OnceLock`, first wins).

---

## 4. The five backbone rules

Accepted by the user on 13 Nov (TS section 2). They are the frame for every later document. The four seams (section 6) are how the code gets there.

| Rule | What it means | Seam | Stage that builds it | Protocol | Status |
|---|---|---|---|---|---|
| 1. One state, changed only by commands | The engine holds the one true state. Screens, controllers, scripts and later other laptops are clients | Seam 4a (command list and the replica) | 1b and the rest of stage 1 | P1, P2 | Rule decided. Stage 1a keeps the old mirror on purpose; the rule holds family by family from 1b |
| 2. One timeline | Every event has a time in samples and beats against the engine clock; commands say when; each output reports its delay; the clock is Ableton Link compatible | Seam 4a | Timeline in stage 1; the Link clock (T11) in stage 2 (decided 16 Nov, user, U3; PR 2.5; ROAD register) | P1 (shared time types) | Rule decided; shapes proposed |
| 3. A block graph with delay compensation, spread over cores | Sources, slots, buses, outputs; paths lined up to the sample; each block has a time budget | Seam 2 | Stage 5 | P3 | Rule decided. Spreading over cores is required, not optional (M3, section 14) |
| 4. Message boundaries between parts | Engine, screens, plug-in workers, scripts and the library talk only by messages. Some of those parts are separate processes Harvesta starts (section 8.2) | Seams 1 and 4a | Stage 1 (in-process queue); stage 2 (second-process Console); stage 8 (worker); stage 11 (network, v3) | P1 to P6 | Rule decided. E2 passed on the mini PC and on the Yoga, including a real DB2 ASIO driver (with a 1 ms stand-in load and silent output, variant B only) and DJ power mode. Decision 4 stands (ROAD outcomes log, 16 Nov), with one residue: under DJ mode C's p99 is 1.55 ms against A's 1.20 ms (A not re-measured), +0.35 ms against the S2C limit of +0.2 ms; checked in stage 2 slice 0 (section 14, E2) |
| 5. One stream-input block | Audio arriving on another clock, locked to the engine by fine resampling | None of the four; a source kind in the graph | Stage 10 (v3) | P3 (source kind), P7 | Rule decided; not specified for v2 |

---

## 5. What the code is today

From 1A (rc.49 scan; Dev's checks on rc.56), S1 section 1, S1R and v2-s1a0-results.md.

| Area | Fact | Good or a problem |
|---|---|---|
| Structure | One binary crate, `harvesta_pro`: 85 files and 90,524 lines at rc.49 (1A header), 94 files and 96.8k lines at rc.56 (1A Dev's checks). Older: 79 files, 83,834 lines at `0519b64` (S1). By 1A's file list the engine takes about 22,500 lines, IO about 12,900 and the App about 55,000. Latest count: 95 files at rc.61 (S1 section 4, citing stage1a-owners.md) | Problem: no library boundary yet |
| Welds | S1 found 17 places where engine-side code depends on screen, app or Windows code (W1 to W17); S1R about 10 more (M1 to M11); about 27 in all. 1A groups them in A to E and Dev added more (rt.rs harness, new modules since rc.49). The weld script counted 52 test-code lines (TK) | Problem, with a plan; cut in place in slices 3 to 5 |
| Real-time link (`rt.rs`, 1,702 lines; `audio.rs`, 5,324 at rc.49) | The audio thread owns the engine and never locks, allocates or reads files. The screen edits a copy (the mirror); once a frame the differences go over a lock-free queue. A supervisor reopens a failed sound card. The audio callback catches an engine panic and plays silence (SC, rt.rs 594-621) | Good |
| Multi-core | HV-094's worker pool (`workpool.rs`) gives one deck's block to each worker. On the Yoga with the DB2: 2 late callbacks in 57,718 (25 late with Multi-Core off; ROAD outcomes log, 15 Nov). In the rc.54 overnight run HV-094 Multi-Core showed 1 late callback and was marked FAIL (ROAD, 16 Nov) | Mixed: good in the 15 Nov Yoga run, FAIL in the rc.54 overnight run; replaced by the graph scheduler in stage 5 |
| Stem soaks | The rc.54 and rc.56 3-hour stem soaks failed (8 late and 9 late). rc.53 to rc.55 were built without the stems feature, so rc.54's stem numbers do not count; on rc.56 separation never finished (ROAD, 16 Nov). rc.57 is the 1.0 candidate and its 3-hour soak was running when this was written [unverified: result not in the files read] | A v1 blocker until the soak passes |
| The mirror | A macro lists 138 plain fields; 10 message kinds are hand-written. Every new engine setting needs compare-and-send code | Friction; replaced by a replica in stage 1b (S1 5.7) |
| Commands | Three vocabularies side by side: `Ctl` and `Effect` (keyboard and MIDI), `Act` with `apply()` (the X1), and `Action` (the test script). The screen's widgets bypass all three and write fields | Problem; stage 1b merges them (S1 T6) |
| Signal path (`engine.rs`) | Fixed decks, mixer and master chain. No insert points | Problem; stage 5 |
| Effects (`fx.rs`, 3,589 lines) | One closed list and one processor. Pattern Player lives inside the FX unit | Problem; stage 5 |
| Offline rendering | `Engine::render` exists. Six golden sessions run through it in `golden_tests.rs` (DET); stage 1 makes it an offline host (S1 T10) | Partly there |
| Tests | **The G1 baseline is the stage 1a census: 891 tests, 57 of them ignored, taken on origin/main at rc.61** (`reference/handoff/stage1a-baseline/test-census.txt` and `test-census-ignored.txt` on branch `stage1a`, commit `07a1c4f3`); G1 compares the final run against that list. The other counts are from other heads and are not the baseline: 736 tests with 35 ignored in the first census (`eadcbb43`, an older head, v0.5 base), 774 passed and 52 ignored in the slice 0 dry run (v2-s1a0-results.md, main at `bec203bf`, rc.57) and 777 tests in the ROADMAP outcomes log (rc.57 tag, main `7d834869`). They differ because the code had different heads and tests were added between them. 20 picture tests against reference images. Older: 681 (S1) | Good: they let code move safely |
| Vendor-derived code | `orig_dsp.rs` (410 lines) and values in other files come from Traktor's decompiled code. Each piece is chosen part by part under best of breed (VCR); HV-092 is a per-part selector. Not touched in stage 1 | A fact; see section 13 |
| Dependencies | cpal 0.18.2 with ASIO, symphonia 0.6.1, rustfft, Signalsmith Stretch, Rubber Band R3 (developer switch), ONNX Runtime for HT-Demucs. KeyFinder-based key detection (hybrid) and other GPL candidates are bench-off results (HV-101 to HV-103) | See technology-choices.md |

---

## 6. The four seams

Each seam is a cut through today's code. The screen looks and sounds the same after each one.

**Seam 1: an engine library (stage 1a).** Split the one crate into the four of section 1, cutting the welds that cross a boundary. No behaviour change: same tests, same screens to the pixel, same sound by hash, same load. The gate is in 1A section 5 and DA section 3. Cut in place first (slices 3 to 5), files moved later (slices 6 and 7), rules as tests (slice 8).

**Seam 4a: one command list (stage 1b, then the remaining families).** The three vocabularies become one registry of commands, state paths and events, each declared once. One dispatcher (`submit`) checks, stamps, logs and passes on every command. Handlers move to the engine one family at a time (transport and loops first, after E2, which has passed). The order is S1 section 5.9: 6a deck transport, 6b loops, hotcues, cues and grid, 6c mixer, 6d effects, 6e loop recorder, clock and stems, 6f loading, 6g configuration. If moving them onto the audio thread goes badly, the fallback is to run them on the host side (ROAD "Stage 1 after the independent review"). The mirror is replaced by a **replica** that predicts the audio side and reconciles with each snapshot (S1 5.7). Stage 1 also adds the timeline, the manifest and the verbs do, ask and watch. Stage 1 is in process only. Local doors come in stage 2 (P5).

**Seam 2: blocks and slots (stage 5).** The fixed path becomes a graph with delay compensation, spread over cores. The block contract is **CLAP**, now decided: E1 passed on the Yoga with an independent plug-in (section 14; DECIDED 16 Nov, Q6). Our own blocks run in process. Outside plug-ins, CLAP or VST3, run in a hidden worker process, VST3 through an adapter (stage 8, V2-073). The parameter-rate rule (P3, "parameter delivery rule", section 4.4a) answers E1's finding that parameter changes can overrun a block. The plug-in screen (E1 item 6) is checked in the stage 5 checks. The first new block is the drum machine deck; then decks 5 to 8. The mastering chain is stage 7.

**Seam 3: controls that draw themselves (stages 2, 5 and 7).** Every block lists its controls (name, range, unit). Panels are drawn from that list, and focus mapping lets a few knobs drive whichever panel is open (stage 5). The Combine Console starts as a watch-only second screen in a second process (stage 2, S2C) and becomes a full mixing desk in stage 7 (V2-066). A module that deserves a designed screen still gets one.

**Seam 4b: offline rendering (stage 1 as a tool, stage 7 as a feature).** The offline host renders a list of time-stamped commands without a sound card. In stage 1 it gives the golden renders and repeatable tests (S1 T10). In stage 7 it masters recordings and serves Crate's batch jobs. It is also the engine of replay for V2-110 (section 10).

---

## 7. Data flow

```
  screen · X1 · MIDI · keyboard · test script · (stage 2) Console via local door · (stage 5) scripts
        |  submit(command, When)
        v
  dispatcher: check -> Seq number -> command log -> policy hook (scope, Gig mode)
        |  lock-free ring (big objects built off the audio thread, handed in)
        v
  audio thread: drain at block start -> scheduler splits the block at each due command
                -> apply -> render -> publish snapshot            -> trash queue back
        |  triple-buffer snapshot
        v
  host replica: applies the client's own commands at once, reconciles with each snapshot
        |  ask (read) · watch (events, rate-capped)
        v
  screens, Console, tests, scripts
```

- **Commands and time:** P1. **Snapshots, events and health:** P2. **Blocks and the worker:** P3. **Scripts:** P4 (one script thread for all scripts; a mapped control's commands carry the hand's source class). **Doors and Combine Assist:** P5. **Library:** P6. **Shared files:** P8.
- **Music files.** No command, request or door can delete, move, rename or write a music file. That command does not exist (the user's hard rule; P5, P6).

### 7.1 Crate data

From ROAD register (15 Nov, Crate questions), specs/crate-record.md and specs/bench-gate-review.md F8.
- **One library per laptop**, one set of audio files indexed under one library (user, 15 Nov). It lives in its own subfolder, `Documents\Music\Crate Library` (user, 15 Nov: "I prefer the library to go into the document music folder"). If the folder is cloud-synced, Crate warns once and keeps local backups. Songs are never written, moved, renamed or deleted.
- Modules send requests to one library service thread, which owns every SQLite connection (WAL mode). The audio thread never calls the database; track data arrives on a loading thread before play (P6).
- **Performance mode.** Harvesta writes only to `session.db` (plays, Trellis takes, deck memory), never to `crate.db`, so there is no writer contention during a gig. The journal is folded into the library after the gig (crate-record.md, section "Harvesta in performance mode"; bench-gate-review F8, which asks that `FoldIn` and its conflict reply be added to the protocol).
- **Evidence.** C1 (SQLite storage spike) passes every 1.2 target on the Yoga: 100,000 records built in 31.8 s; a page of 50 has first-page p99 0.04 to 0.06 ms and a random-offset page p99 2.4 to 3.2 ms; FTS5 trigram title search p99 1.47 ms; loading one record p99 0.13 ms (specs/crate-storage-spike-results.md, section 7). Not run on the Yoga: an open right after a restart. The other Crate spikes (T3, T4, C6, C7, C10, C11) have results files in specs/; their numbers were not read for this revision [unverified].

### 7.2 Shared files

Skins, controller mappings, settings, layouts and library data are files in one shared, versioned format (P8; decided, user, 15 Nov, ROAD "Locked" item 4). Each carries a common header with its kind and a `major.minor` format version (PR 7A.3). **Forward only** (decided 16 Nov, user, U2; PR 7A.7): Harvesta 2.x and later read every 1.x file; a 1.x build refuses a newer major with a plain message and uses its default. No downgrade writer exists. Settings and library files are backed up before an upgrade or downgrade (1A section 5, "one at a time" row; DA section 6).

---

## 8. Threads, processes, timing and panic

### 8.1 Threads

| Thread | Job | Rules |
|---|---|---|
| Audio thread | Owns the true state. Drains the command ring, schedules, applies, renders, publishes | Never locks, allocates or reads files. No serde on the audio side |
| Worker pool | Today HV-094: one deck's block per worker; the audio thread takes a job itself if a worker is late | Treated as a black box in stage 1 (S1 R5). Stage 5 replaces it with the graph's scheduler across cores |
| Screen thread | Today the process's main thread: runs the window, owns `AudioSystem` and the mirror. From 1b it draws from the replica and submits commands | Holds no mutable engine from 1b (S1 5.6). Until then `App` owns the audio system (SC, app.rs 197; main.rs 338) |
| Controller input | X1, MIDI and keyboard. Today the X1 and MIDI threads only send messages to the screen thread (SC, x1.rs 2501, midi.rs 245) | Several producers: a short lock among producers, never the audio thread (proposed; open O2). Where the X1 and MIDI translation runs in 1b is not settled in S1 5.5 (SC, "Open question for Dev") |
| Script thread | One thread for every Luau script | 2 ms per call, 4 MB per state (P4 5.5, "Built (K1)") |
| Library service thread | Every SQLite connection | Busy waits stay off the audio and screen threads (P6) |
| Audio supervisor | Reopens a failed sound card; own COM apartment and message pump (SC, audio.rs 3131) | Independent of the screen |
| Jobs | Track loads, analysis; stem separation in a child process | Return a job id; progress as events (S1 7.5) |
| Door threads (stage 2) | Named pipe, localhost WebSocket (later), MCP over stdio | Never on the audio thread (P5) |

### 8.2 Process model

DECIDED 16 Nov (main chat), Q1: **one install, several processes Harvesta starts.** "One program" (the user, 13 Nov) means one install that the user never manages piece by piece; it does not mean one process.

| Process | Role | Source |
|---|---|---|
| Harvesta (main) | The screen, the engine, controllers, the audio supervisor. Starts the others | 1A; SC |
| Stem child | Stem separation (HT-Demucs) runs in our own program started a second time, as today (`stemjobs.rs` header: one separation at a time, below-normal priority, in a job object that ends it with Harvesta) | 1A (stems in IO); `app/src/stemjobs.rs` |
| Combine Console | Proposed: its own small program linked only to `combine-api`, in a second process, talking through the local door with the `observe` scope (S2C section 0 item 7, section 5). The second-process Console stands: E2 variant C (shared-memory queue to a second process) passed on the Yoga in the stand-in test with no device; it never ran through a sound card, and under DJ mode its p99 is +0.35 ms over A, past the S2C limit of +0.2 ms, to be checked in stage 2 slice 0 (section 14, E2; ROAD outcomes log, 16 Nov) | S2C; ROAD |
| Plug-in worker | Outside plug-ins (stage 8). Audio and events over shared-memory rings; a worker crash never stops the sound | P3 |

Backbone rule 4 and the "never as a separate tool" line of earlier versions are read this way: a second process is allowed when Harvesta starts it and the user does not install or manage it.

### 8.3 Timing

- Engine time is a sound-card domain, an epoch (raised each time the card is reopened) and a frame count. Beat positions use one tick size; 1/960 beat is proposed (P1 shared types; open O6).
- "Now" means the start of the next audio block, as today. A command may also name a frame, a beat, or the next beat, bar or phrase.
- Each output reports its delay. The clock can lead or follow an Ableton Link session: **stage 2**, switchable, off by default, with its 3 ms alignment test in the stage 2 gate (decided 16 Nov, user, U3; PR 2.5; S2C). The old question O4 is closed.
- **Budgets on the Yoga** (decided, HV-086): 48 kHz, 512 frames (a 10.7 ms period); 4 decks with waveforms and effects; 0 gaps; audio callback under 50 % of its budget; screen never under 30 frames a second; DJ power mode on. The Yoga is the minimum supported spec, judged with DJ power mode on (user, 14 Nov; DA section 4A).
- **Buffer size.** With DJ power mode on, a 1 ms engine load fits a 128-sample ASIO buffer on the Yoga: p99 1.13 ms, 0 overruns; without it, 3.8 % of callbacks overran, from CPU clock ramping on the Balanced plan (EXP, "re-runs with Harvesta's aggressive DJ mode", rc.60).
- **Mapped control delay** (proposed, P1): at most one audio block plus 2 ms over today's direct path. Gig mappings keep the direct path until M2 shows the whole path on the Yoga.

### 8.4 Panic and build profile

The panic rule is one rule for the whole program (PR 2.7, proposed, team decision; review F4), because Rust's panic setting applies to the whole program.
1. Every crate and every test program builds with `panic = "unwind"`, Rust's default. Today neither Cargo.toml sets `panic` (SC, evidence). mlua needs unwind for scripts in process (M6; V2-087).
2. The audio callback catches a panic, fills the block with silence, counts it and raises a flag, as today (rt.rs 594-621; SC). The audio thread carries on with the next block.
3. `combine-io` sees the flag and writes a flight recorder dump (trigger `Crash`). The audio thread never writes the dump.
4. Handlers, block hosts and script host functions must not panic; tests check this. Catching is the safety net, not the design.
5. Test programs use the product's profile. E2 was built with `panic=abort` (EXP, E2 section: "release build, opt-level 3, panic=abort"), so a re-run should use unwind; no such re-run is recorded [unverified]. For E1 the build profile is not recorded in EXP.
The crash hook (`crash.rs`, SC lines 143-157) writes a report for named threads and then calls the previous hook; it does not abort.

---

## 9. Failure containment

What survives what, today and after each stage (SC, 16 Nov; a careful reading of the code, nothing was run).

| Case | Today (rc.61) | After 1a | After 1b as planned |
|---|---|---|---|
| Engine panic in the audio callback | Silence for that block, logged; the supervisor carries on | same | same |
| Panic on the screen thread | **Sound stops** (the process ends) | same | same (the screen is still the main thread) |
| GPU device lost | Probably the panic path (not verified) | same | same |
| Native crash (driver access violation) | A report is written; the process ends | same | same |
| Hung screen (loop, not a panic) | Audio keeps playing; no fader, X1 or MIDI reaches the engine; Windows shows "Not responding" | same | Could improve if X1 and MIDI submitted from their own threads (SC, open question for Dev) |
| Closing the window | Stops audio on purpose | same | same |
| Stem child crash (separation process, section 8.2) | The child is a separate process in a job object (`stemjobs.rs` header, code read, not run). An exit without a word is logged to the health log with the exit code, the job is skipped and shown as an error, and the crash report records the panic (HV-080). Harvesta itself carries on; whether a stem deck already loaded keeps playing is [unverified] (the sources do not say) | same | same |
| Stem child hang | `stemjobs.rs` has no timeout or watchdog on a silent child; the job object ends the child only when Harvesta ends. What a hung child does to the queue is [unverified] | same | same |
| Console process crash (stage 2) | Not built | Not built | Not built; the S2C design: "Nothing happens to the sound or to Harvesta. The engine drops the subscription", and the Console reconnects when restarted (S2C 2.3 and 5.3; gate G2-11, the kill test at minute 45) |
| Library service thread dies or blocks (Crate, stage 4) | Not a separate thread yet: today's library code is inside the one program, so a panic there is a panic on its own thread, not on the audio thread [unverified: not traced]. Designed: the audio thread never calls the database and track data arrives on a loading thread before play (P6), so playing decks do not depend on it | same | same; whether the service is restarted after a failure [unverified] (P6 does not say) |
| Script thread fault (scripts, stage 5) | Not in the product (K1 is a test program) | Not built | Not built. K1 design (P4 5.7): a script error, overrun or memory overrun stops that script only and the others run; a panic in a host function is caught and that script stops; a broken reload keeps the old version. A fault that kills the script thread itself is [unverified] (P4 does not say) |
| Plug-in worker crash (stage 8) | Not built; the design says the sound is not interrupted | | |

**"Sound survives a screen crash" is not true today, after 1a, or after 1b as planned**, and no gate or document may claim it (SC; 1A gate G6 must not claim it). The reason is that the screen is the process's main thread and owns the audio system; the audio callback itself is already isolated.

**DECIDED 16 Nov (main chat), Q5; the user's answer, verbatim (ROAD register, 16 Nov): "keep it simple. this doesnt happen all that often. only introduce the reccomendation IF there is reasonable crash data to support the need and not before."** So there is no gate in stage 1b and no automatic trigger. When HV-080 crash reports show a screen panic or hang in a gig or soak run, the main chat brings the screen-crash analysis back to the user, who decides. The two ways to get the property are kept as paper (SC): option B, catch a panic in one process (L before 1b, M after; Rust panics only), and option A, the screen as a second process (several L, after 1b; also covers native crashes and hangs; needs `serde`, which `combine-api` gets in 1b). The test shape SC proposes (`--kill-ui-after`, variants panic, hang, gpu) is not scheduled. Whether X1 and MIDI submit from their own threads is a separate 1.x hardening candidate for V1+ requirements, not part of this decision.

---

## 10. Determinism, proof and compatibility

"Never stops the music" has to be measurable, and modules built at different times must keep working (TS section 3).

| Need | How | Stage |
|---|---|---|
| Flight recorder | The command log is kept from stage 1; stage 2 dumps the last minute of commands and timings on any glitch (V2-053; S2C) | 1, 2 |
| Per-block processor meter | Process time and parameter time per block instance, reported live in the health state (P2, P3) | 5 |
| Latency rig | M2, control to sound through the DB2 | Owed (section 14) |
| Repeatable sound tests | Golden renders through the offline host, compared by hash; an injected-lag test, which golden renders alone cannot see (DA section 3) | 1 |
| Versions | API `major.minor`; per-command `since` and `deprecated`; manifest hash; Kit contract version; block identity and sound revision; library schema, standard and section versions; a common header on shared files. Details: PR, shared types, "Versions" | 1 onwards |
| Replay of a recorded set (V2-110) | Section 10.1 | v2 |

### 10.1 Determinism and replay

Audit of branch `stage1a` at rc.61 (DET, read-only, 16 Nov).
- **Proven:** `Engine::render`, driven directly, is bit-identical for the 6 golden sessions (`golden_tests.rs`): 3 repeats, pool on equals pool off, dev equals release. Conditions: fixed 512-frame blocks, synthetic audio, one machine (the mini PC).
- **Not proven:** other block sizes or callback partitions; the real path (screen, mirror, `Link`, rtrb, `RtEngine`); other machines; the ASIO thread; decoded files; the stem model; Pattern Player, Remix, Loop Recorder, 25 of the 32 effects (the six goldens use 7; the 32 are `ALL_FX: [FxKind; 32]` in `app/src/fx.rs`, line 63, with a test asserting 32; golden-test notes, `stage1a-baseline/slice2-notes.md`), stem mastering, Rubber Band.
- **Why it can work.** The render path uses no time of day and no unseeded randomness (DET). The earlier line "our engine never reads the wall clock in the audio path and seeds its randomness" is therefore true of the offline render path under the conditions above, and not yet proven for the live path. Outside plug-ins declare themselves not repeatable (P1).
- **What breaks it** (DET findings 1 to 13): commands apply at callback start with no time stamp, so a different callback partition changes the result; live stems depend on the speed of the HT-Demucs child; the stem model's output depends on CPU features; mirror lag decides which callback gets a command; decode runs on up to 4 threads; analysis (rustfft AVX or SSE, core count) feeds sync and gain; external audio; globals read at creation; effect state persists; nothing sets MXCSR; another toolchain may differ in the last bit.

DECIDED 16 Nov (main chat), Q2: **bit-exact replay on the same build and machine; across builds a tolerance of -120 dB; live stems are replayed from the recorded stem cache**, never separated again. The conditions: commands are recorded where the audio thread applies them, replay uses the same callback frame counts, and stem and analysis results are recorded, not made again (DET "Verdict").

**Record at gig time** (DET): (1) the commands at `RtEngine::apply` as (engine frame, command), objects as recipes (track by PCM hash, effect by kind and rate, loop by hash); (2) the frames of each callback, channel count, rate changes and device gaps; (3) sample rate and output map; (4) file and PCM hashes, plus grid, cues and auto gain; (5) the stem cache entries and their hashes; (6) external input samples; (7) a settings snapshot and the `HARVESTA_*` environment; (8) build id and CPU model.

**Golden additions for V2-110** (DET): the partition at 64, 256, 1024 and a varying sequence; the `Link` path recorded and replayed; coverage of Pattern Player, Remix, Loop Recorder, all 32 effects (`ALL_FX` in `app/src/fx.rs`; 7 are used by today's goldens), stem mastering and Rubber Band; decode on 1 and 4 threads; cross-machine goldens on the Yoga and the Carbon; FTZ on and off; a rate change mid-session. Set MXCSR at callback entry, in workers and in the offline renderer.

**Placement (DECIDED 16 Nov (main chat), Q4).** The user put capture, replay **and editing** in v2 (ROAD register, 16 Nov, verbatim: "this should also allow you to move the settings for all the capture elements, essentially post-mixing the set to make it \"right\"", then "agree with your placement recommendations"). V2-110, the re-mixable session (capture, replay, editable lanes, render), is v2. HV-133 (1.2) records every action to a file aligned with the Mix Recorder recording; V2-109 is the gig session view in Crate (stage 6); V2-111 is DB2 channel emulation. Only capture across several laptops (V3-002) stays in v3. The stage in the stage table is not yet set, and ROAD's stage 7 note and "Moved 13 Nov" paragraph still say v3: they are stale and need the main chat's ROADMAP cleanup [unverified: the V2-110 stage].

---

## 11. Safety and security

Pointers only; the rules are in P5 ("Error handling and safety rules") and P7 (constraints L7 and L8).
- One dispatcher for every door, so the Gig mode check and the scope check sit in one place.
- **Gig mode** is one switch: perform mode and the Package Manager's gig lock are the same (decided 16 Nov, user, bench-gate decision 4; ROAD register). While it is on, the policy blocks installs and updates, pairing changes and analysis jobs run by Assist (decision 5a). The Console shows it and cannot change it (S2C).
- Four scopes (observe, control, library, admin). Pairing once, on the screen. An audit log of every changing command.
- A door adds framing, authentication and encoding only. No meaning lives in a transport (L7).
- Pairing and per-client scopes exist before any network door (L8).
- A block never stops the music: a too-slow effect is bypassed and a too-slow instrument is muted; a parameter storm only throttles the block's parameters (P3).
- **Combine Assist limits** (decided 16 Nov, user, decision 5 (a) to (c)): analysis jobs run without asking each time, never in Gig mode; nothing leaves the laptop without the user's yes, per assistant and per query, with a privacy setting; no live control in v2.
- The never-exposed list: the audio thread, any music-file write, free write paths, install and update, pairing and scope grants, secrets (P5).

---

## 12. Repositories, hand-over and branches

**Decided (user, 15 Nov; ROAD "Product by product", Locked).**
- **One Harvesta.** One repository (Harvesta's own), one development process and one chat for 1.0, 1.x, 2 and 3. There is no copy of Harvesta's code anywhere.
- **The Combine Pro repository holds only the shared parts:** `combine-api`, `combine-engine` and `combine-io` first; later Combine Kit, Console, Package Manager and Combine Link. Harvesta uses them as versioned parts.
- **Harvesta 2** is Harvesta on the Combine Engine. **Harvesta 3** is Harvesta with sessions. 1.x keeps gaining features until Harvesta 2 is on the bench.
- **One at a time (user, 15 Nov):** "Installing two replaces one." A laptop is either a 1.x gig laptop or a 2.x test laptop. The installer says which version it replaces. This removes the side-by-side renames in S1 2.5.

**Order of work (decided 16 Nov, user: "A."; ROAD register).**
1. Harvesta 1.0, then 1.1 and 1.2 ship first as 1.x feature releases.
2. **The bench opens after 1.2** (and the accepted gate pack): at the later of "1.2 shipped" and "gate pack accepted". Earlier text said after 1.0.
3. Until then stage 1a stays on its branch `stage1a` and stops before slice 6 (no file moves). The move-day condition also waits for the bench.
4. At the bench the last 1.x feature release (1.2) is tagged and 1.x becomes fixes-only on the branch `v1-x-fixes`, run by the Harvesta 1 requirements chat; each fix is carried forward to `main` the same week (DA section 2). `v1-x-fixes` is not yet opened (DA section 2A).
5. Slices 6 to 9 follow, then the three shared crates move to the Combine Pro repository with the user's OK at that time (1A section 6), then stage 1b after E2, which has passed.
6. Harvesta 2 replaces 1.x on the gig laptop only after it passes the 3-hour gig test twice in a row (DA section 5). The 1.x fixes branch ends then.
The gate pack's six items are in ROAD "The bench gate". 1A's estimate for 1a is 9 to 10 weeks on one critical path (Dev, 16 Nov; ROAD stage 1 row); stage 1 as a whole 16 to 22 weeks (S1R; Dev has not sized it).

**Stage 1 in parts** (S1 0.1; only 1a is sized by Dev). **1a:** 9 to 10 weeks (Dev, 16 Nov); gates G1, G2, G3, G6, G8, G9, G10 (one short sitting) and G12, with G5 as a sanity check only. **1b-i:** registry, dispatcher with command log, replica, E2 first (passed), transport and loops through them (families 6a and part of 6b), old path kept for the rest; 4 to 6 weeks (a guess); no gate of its own, with D1, D2 and R1 tested on live data. **1b-ii:** the other families (6b to 6g), timeline and scheduler (T7), manifest and its checks (T8), ask and watch (T9), offline host (T10), the Link clock (T11, but see open question 7) and the gate run (T13); 8 to 12 weeks (a guess); gates **G5** (no added delay), **G7** (the API is real), **G10** (it feels the same, again at the end of 1b) and **G11** (the clock), and every 1a row again on the final build. The order of command families is in S1 section 5.9.

**One writer per crate** (1A section 3). Before slice 6 the rule is applied by file group: developer A writes the engine-bound files and the App files that change with them, and the IO-bound files in slices 3 to 5; developer B writes the new files (the workspace root, `combine-api`, `tools/stage1a/`, baselines, `testkit` design) and takes `combine-io` from slice 7. After slice 6: A owns `combine-engine` and `harvesta`, B owns `combine-io`, `combine-api`, the root and the push check. An owner list is kept in `reference/handoff/stage1a-owners.md`. A change in the other's files is a small request through Packaging.

**Carry-forward of 1.x fixes** (1A section 4; DA 2B). Pure move commits with no edits; re-export shims in the App (deleted right after the gate); rerunnable codemods (`rewrite-diag.ps1`, `rewrite-paths.ps1`, `rewrite-shims.ps1`); `main` merged into `stage1a` within 2 working days of a fix; announced move days; a weekly report from Packaging. The hottest files are `audio.rs`, `sys.rs`, `engine.rs`, `stems.rs`, `stemdeck.rs` and `rt.rs`: 276 commits to `app/src` in 10 days at the time of writing (1A section 4). A 1.x fix that changes the audio path triggers a re-baseline of slice 2's numbers for that session.

**DECIDED 16 Nov (user, via main chat), Q8.** Crate and the synthesizer each get their own repository, on Combine Pro's shared, versioned parts, as Harvesta does. The user, verbatim: "agree with your 'repo' recommendation. but Crate is more urgent than the other tools to follow." **Crate comes first:** its repository is set up and built ahead of the synthesizer and the other tools. This matches the stage table (Crate in stage 4, the synthesizer from stage 6) and replaces "to be decided" in the ROAD lane table, which the main chat should update.

---

## 13. Outside code and vendor-derived code

**Best of breed (decided, user 15 Nov; VCR).** Each piece is chosen by a measured bench-off on the Yoga, with the same tests for every candidate. The best result wins. A tie goes to in-house. A slow port goes on the pipeline as a backlog row, and the current version stays until it lands. Confirmed for effects built from Traktor's decompiled algorithms and for the GPL candidates in the repository ("Confirmed", user, 15 Nov).

**The ledger rule.** Every piece of vendor-derived or pulled-in code gets a send-back ledger row naming its agreement, or "unclear" (VCR; specs/send-back-ledger.md).
- Agreements passed (user, 15 and 16 Nov; ROAD register): Native Instruments (blanket yes), AlphaTheta, Serato and Mixxx (15 Nov), and, reported 16 Nov, Signalsmith Audio, Meta AI Research, Deep Symmetry, inMusic and zplane.
- Pending (16 Nov): Rubber Band, Queen Mary C4DM, KeyFinder (being expedited by the user), Steinberg VST3, AcoustID and Chromaprint, Ableton.
- Send-back terms accepted (user, 16 Nov): at milestones, through the commercial manager, as files plus a note.

**One install (decided, user 13 Nov; read as in section 8.2).** Outside code is built into the engine or a module, or runs in a process Harvesta starts, never as a separate tool the user installs or manages. Stem separation does this today. Closed commercial products (Ozone, Ableton Live, Melodyne) are never copied: they can only be loaded as the user's own licensed plug-in in a slot (stage 8).

**Outside dependencies and versions** (from specs/technology-choices.md, which lists the rest, with its status per row): clack-host 0.2.0 (clack-extensions 0.2.0) as the CLAP host; clap-sys 0.5.0 for our own CLAP blocks; Luau through mlua 0.10.5 (Luau 0.663) for scripts; rusqlite 0.32.1 with the bundled SQLite for Crate; `rusty_link` for the Link clock (version not pinned); `ort` =2.0.0-rc.15 for HT-Demucs (app/Cargo.toml). Already in section 5: cpal 0.18.2 and symphonia 0.6.1.

**Results so far.**
- Time-stretch: Signalsmith stays the key-lock engine (HV-103; ROAD, 15 Nov). Rubber Band R3 on 4 decks cost about 14 % CPU per deck and showed late callbacks, against about 2 % and 0 late for Signalsmith. Rubber Band stays behind a developer switch; a lighter version is on the 1.1 list. Bungee: no decision.
- Key detection: the **hybrid detector is the primary detector in v1** (user, 16 Nov: "Add it in"; ROAD register). Our FFT front end feeds KeyFinder's chroma kernel, tone profiles and octave weights: 77.1 % exact against Traktor's keys on 105 tracks (KeyFinder alone 75.2 %, in-house 70.5 %, Queen Mary port 60.0 %) and 74.2 % against in-house's 66.5 % on 182 fresh tracks, at about 17 ms a track (ROAD outcomes log, 16 Nov). In-house stays as a fallback behind a selector. The detector uses KeyFinder's chroma kernel, tone profiles and octave weights, and KeyFinder is listed among the pending agreements (above).
- Tempo: ours closes the row (HV-102); the Queen Mary port is a 1.1 candidate.
- HV-092: Traktor's EQ, limiter and filter, and our dry/wet, by the per-part rule.
- The updater stays in the App; the three shared crates must contain no update network code (1A section 1.2 "What does not need a cut", W12; gate G8).

**Licensing** is handled by the user and counsel (15 Nov). This document gives no licensing advice and nothing is changed or removed on licence grounds. **Closed now, public about November 2028** (TS section 6, decision 3); TS section 7 keeps the list of what will need remedy on the way.

---

## 14. Evidence so far

A number from the mini PC is provisional until it is repeated on the Yoga (DA section 4). The Yoga is the X1 Yoga (i7-8550U, 4 cores and 8 threads).

| # | What | Result | Where | Source |
|---|---|---|---|---|
| E1 | Host a CLAP block from Rust | **Passed on the Yoga for items 1 to 5 and 9** with an independent plug-in, Surge XT 1.3.4 in portable mode under clack-host 0.2.0 (775 parameters, 12 of 12 change the sound; no extension of our own needed). A 60-minute paced soak: 0 bad values, working set flat at 40 to 48 MB, 241 of 337,500 blocks over the 10.67 ms block time (0.07 %), worst 46.8 ms, all during parameter spam. Parameter changes are costly: 10 per block gives p99 16.2 ms and max 42 ms on the Yoga (p99 49 ms on the mini PC), so the parameter-rate rule of P3 4.4a applies. State reload did not match the render (unconfirmed cause, probably random start phase). **Closed without item 6 (plug-in screen); it moves to the stage 5 checks** (DECIDED 16 Nov, Q6). Not done: item 7 (thread pool, optional) and a soak through a real audio callback | Mini PC and Yoga | EXP "V2-E1 ... Yoga run with Surge XT"; ROAD outcomes log, 16 Nov |
| E2 | Engine behind a message boundary | **Passed on the Yoga**: 21 of 21 runs clean, 0 dropped, 0 reordered, exact-sample landing (0 wrong of about 50,000 per run); the queue (B) and the shared-memory queue to a second process (C) add +0.02 to +0.03 ms median delay over direct (A). **Through the real DB2 ASIO driver: pass for what it ran**: 0 dropped in two runs, not one run of 900,000 (about 601,000 commands at buffer 256 over 10 minutes with 0 overruns and median command delay 2.7 ms, and about 301,000 at buffer 128 over 5 minutes). Limits of that run: the engine work was a 1 ms stand-in busy loop, the callback output silence, and only variant B (queue inside one process) ran through the device; the second-process variant C never ran through a device. C's 10-minute callback p99 of 4.2 to 4.6 ms (against 1.2 ms) was CPU clock ramping on the Balanced plan: under Harvesta's DJ power mode C's p99 is 1.55 ms and ASIO at buffer 128 has p99 1.13 ms and 0 overruns. A was not re-measured under DJ mode; against A's 1.20 ms, C's 1.55 ms is +0.35 ms, over the S2C limit of +0.2 ms (G2-7). Backbone decision 4 stands with that residue, checked in stage 2 slice 0 (S2C section 6, slice 0 and its consequence note; gate G2-7). Not done: a re-run with the real command size (the stand-in is 32 bytes) [unverified whether planned]. E2 was built with `panic=abort` (EXP, E2 section); for E1 the build profile is not recorded (section 8.4) | Mini PC and Yoga | EXP "V2-E2" sections; ROAD outcomes log, 16 Nov |
| E3 | Two laptops on a cable: delay and drift | Not run (v3 budget) | | TS section 8 |
| M1 | Delay and cost of three time-stretch engines | Done; Signalsmith kept | Mini PC | specs/m1-stretch-results.md; ROAD HV-103 |
| M2 | Control-to-sound delay through the DB2 | No result | | TS section 8 |
| M3 | Processor budget, four stem decks | One audio thread cannot carry four key-locked stem decks (42 % average, worst callback 16 ms, 38 late). Since then HV-094's workers: 2 late in 57,718 on the Yoga with the DB2. Stage 1a slice 2 retook baselines on rc.61 (git `07a1c4f3`, `5c5c1625`: captures identical, tolerance zero); the load baseline numbers were not read [unverified] | Yoga | TS section 8; ROAD outcomes log; 1A slice 2 |
| M4 | Unsigned program from a USB stick under Defender | Later (stage 9) | | TS section 8 |
| M5 | What the DB2 sends as MIDI | Declined: "DB2 midi.. no." (user, 16 Nov) | | ROAD register |
| M6 | Luau scripting | **Passed on the Yoga: Luau stays.** At 1,000 events/s to 8 scripts for 10 minutes: handler p99 1.8 microseconds for Luau against 2.4 for Lua 5.4, 0 pre-empted handlers, flat memory; start-up 0.29 ms per state; a Luau state is 476 KB against Lua's 40 KB. Sandbox probes as on the mini PC | Mini PC and Yoga | specs/m6-lua-results.md; ROAD outcomes log, 16 Nov |
| C1 | SQLite for Crate | Passed on the Yoga (section 7.1) | Mini PC and Yoga | specs/crate-storage-spike-results.md |
| S1a0 | Stage 1a slice 0 dry run | Workspace with three crates links; static flags and `target-dir` work from the root; ASIO and stems builds work; 774 tests pass. Release and sign build, DB2 open: not tried | Scratch worktree | specs/v2-s1a0-results.md |
| Soaks | v1 3-hour soaks | rc.42 passed (15 Nov); rc.54 and rc.56 stem soaks failed; rc.57 soak running [unverified] (section 5) | Yoga | ROAD outcomes log |

---

## 15. Decisions log

The full register, in the user's words, is in ROADMAP.md ("Decisions register"). The ones that shape this architecture:

| Date | Decision | Source |
|---|---|---|
| 13 Nov | v1 is Traktor parity; the next generation is built on the four seams | User, via Reqs |
| 13 Nov | The five backbone rules accepted ("Accept them") | TS section 6, decision 1 |
| 13 Nov | Closed for now; remedy on the way to public in about two years | TS section 6, decision 3 |
| 13 Nov | One program: outside code built in, no separate tools to manage. Read since 16 Nov as one install with several processes Harvesta starts (Q1) | User |
| 13 Nov | Any live performance, even practice, is on a wired switch | User |
| 13 Nov | Performance capture (V2-065) at every scope is v3. **Superseded 16 Nov** (see below) | BACKLOG-v3.md V2-065 |
| 13 Nov | Luau through mlua for scripts. Confirmed 16 Nov: M6 passed on the Yoga | V2-087; M6 |
| 15 Nov | One Harvesta, no copy; Combine Pro is the suite's name; Harvesta 2 on Combine Engine, Harvesta 3 with sessions | ROAD "Product by product" |
| 15 Nov | One install at a time; installing one replaces the other | ROAD |
| 15 Nov | A second developer; stage 1 at its re-sized length | ROAD; DA |
| 15 Nov | Best of breed for all code; ledger row for every vendor-derived piece | ROAD register; VCR |
| 15 Nov | Licensing is for the user and counsel; nothing changed on licence grounds | User |
| 15 Nov | Bench gate and hand-over to Harvesta 2 accepted as written | ROAD register |
| 15 Nov | Every product can run alone; nothing in v3 makes a product depend on a session | V3.0 planning, ROAD outcomes log |
| 15 Nov | Crate: one library per laptop, in `Documents\Music\Crate Library` | ROAD register |
| 16 Nov | **Order of work "A.":** 1.1 and 1.2 ship first; the bench opens after 1.2 and the gate pack; stage 1a stays on its branch and stops before slice 6 | User; ROAD register |
| 16 Nov | **No screen-crash gate** unless crash data supports it (Q5) | User; ROAD register, question 35 |
| 16 Nov | **The updater stays** in the App; no update code in the shared crates | 1A 1.2, W12; G8; S1 revision log item 14 (d), U10: "the updater stays for good, DECIDED 16 Nov" (main chat review notes) |
| 16 Nov | **Luau stays** for scripting (M6 passed on the Yoga) | EXP; ROAD outcomes log |
| 16 Nov | **CLAP is decided** as the block contract: E1 closed on the Yoga with an independent plug-in; item 6 moves to the stage 5 checks (Q6) | Main chat, Q6, 16 Nov |
| 16 Nov | **Decision 4 stands:** message boundary and second-process Console (E2 passed on the Yoga, real DB2 ASIO, DJ power mode) | ROAD outcomes log |
| 16 Nov | Bench-gate decisions 1 to 5 (user: "i agree with 1, 2 and 3", "agree with 4", "i accept (a), (b) and (c)"): the visual-design pause lifted for tokens, fonts and components; Harvesta 1.x does not read 2.x files (forward only); Ableton Link in stage 2; perform mode and gig lock are one switch ("Gig mode"); Assist limits (a) to (c) | ROAD register; PR; design-system-note |
| 16 Nov | Performance capture, two approaches (full mixed audio file, and re-mixable replay with editing): V2-110 is v2 (Q4, below) | User; ROAD register |
| 16 Nov | Hybrid key detector primary in v1; Signalsmith stays; Rubber Band behind a switch | User; ROAD register |
| 16 Nov | Vendor agreements: five more passed, six pending; send-back terms accepted | User; ROAD register |
| 16 Nov | **Q8:** Crate and the synthesizer each get their own repository on Combine Pro's shared, versioned parts; Crate first, ahead of the synthesizer and the other tools | User, via main chat |

**The eight open decisions of specs/architecture-rewrite-needs.md, as answered by the main chat on 16 Nov.** They are written into the text above; each line here can be changed alone if the user overrules.

| # | Question | Answer | Where used |
|---|---|---|---|
| Q1 | A second process (Console) against "one program" | DECIDED 16 Nov (main chat), Q1: one install, several processes Harvesta starts | 8.2, 13 |
| Q2 | Replay promise for V2-110 | DECIDED 16 Nov (main chat), Q2: bit-exact on the same build and machine; -120 dB tolerance across builds; live stems replayed from the recorded stem cache | 10.1 |
| Q3 | serde in `combine-api` | DECIDED 16 Nov (main chat), Q3: no serde in 1a; added in the first 1b slice | 2.1, 9 |
| Q4 | Performance capture placement | DECIDED 16 Nov (main chat), Q4, neither option as written: the user put capture, replay and editing in v2; V2-110 is v2; only multi-laptop capture (V3-002) stays v3. No "performance capture is v3" statement is carried forward | 10.1, 17 |
| Q5 | Screen-crash trigger | DECIDED 16 Nov (main chat), Q5, neither option as written: no automatic trigger and no X1 or MIDI threading tie; when HV-080 crash reports show a screen panic or hang in a gig or soak run, the main chat brings SC back to the user, who decides | 9 |
| Q6 | Close E1 without item 6 | DECIDED 16 Nov (main chat), Q6: E1 closes; CLAP decided; item 6 moves to the stage 5 checks | 6, 14 |
| Q7 | Review of this revision | DECIDED 16 Nov (main chat), Q7: an independent review by a Sonnet reviewer plus a Dev read, arranged by the main chat after this revision. **This revision is to be independently reviewed.** | Top note |
| Q8 | Crate and synthesizer repositories | DECIDED 16 Nov (user, via main chat), Q8: each in its own repository on Combine Pro's shared, versioned parts; Crate comes first, ahead of the synthesizer and the other tools (user: "Crate is more urgent than the other tools to follow") | 12 |

---

## 16. Limits and open questions

**Where mastering can act.** Mastering only reaches sound that passes through Harvesta.
- Internal mixing: the whole master output, the recording and the headphone cue.
- External mixer with a channel per deck (the DB2): each deck before the mixer, and the recording (the DB2 returns its master on USB 1/2). Not the room sound.
- Sending the DB2's master back out through Harvesta works, but adds a round trip (about 20 to 30 ms, to be measured). Not recommended live.
- Offline: any recording or track, with no speed limit.

**Hardware.** No new hardware (the user's standing rule). A second sound card (stage 10) and a stage switch with cables (v3) would go against it. Exceptions are the user's call. One exception exists already: one NFC reader for Vinyl mode (HV-108). The DB2's standard position (faders and EQs fully open, trim set not to clip the master) is the basis for all practice, gigs and tests (user, 16 Nov).

**Processor.** The Yoga is the minimum machine. Eight decks, instruments and stems have no measured budget yet beyond M3.

**Open questions.** Items closed since 15 Nov have moved to section 15: Link stage (stage 2), one Gig mode switch, Combine Assist's limits, user and machine fields in the command source (O16, decided by the main chat from V3.0 planning's answer; PR 2.8), the carry-forward order (DA 2B), E2 on the Yoga and E1.

| # | Question | Who | Recommendation |
|---|---|---|---|
| 1 | Which playhead position a handler uses (O1) | Dev; the user hears it | The audio thread's own, except an absolute seek, which carries its target |
| 2 | Several producer threads (O2) | Dev, now that E2 has passed on the Yoga | A short lock among producers first; rings per client later |
| 3 | API 0.1 preview at stage 1, 1.0 at stage 2 (O5) | Team | Yes |
| 4 | One beat tick for the whole API (O6) | Dev | 1/960 beat, as Trellis uses |
| 5 | The v2 screen toolkit | Main chat, with Dev | Keep egui for Harvesta 2 (stage 1 must not change the screen); decide for the Console in the stage 2 spec |
| 6 | VST3 adapter design and the worker's audio path (O10) | Dev | Design it with stage 8; measure the worker path with E2 variant C's method first |
| 7 | ROADMAP still carries text that contradicts decisions: the "Repository route: withdrawn" paragraph and the alignment-check history, the stage 7 note (line 323) and "Moved 13 Nov" paragraph (line 394) (performance capture is v3, against Q4: V2-110 is v2), and stale gate wording. Also: ROADMAP gate item 2 and its progress lines (lines 145, 146, 150) still say E1 item 6 needs the user, and technology-choices.md's CLAP row (line 28) still says "agreed direction" until E1 closes, while the main chat closed E1 without item 6 (Q6, 16 Nov), so both need an update; the ROADMAP lane table (lines 22 and 23) gives Crate's and the synthesizer's repository as "to be decided", against Q8. (A register row "V2-065 stays in v3" was looked for and not found; only the two paragraphs above say it) | Main chat | Mark as replaced; fix before the bench (gate item 6 list in DA section 12) |
| 8 | S1 and 1A are older than the 16 Nov decisions in places. S1 is older than 1A (its stems placement, the `Paths` object, the Link task). S1 4.1 (line 225) and D6 give `combine-api` serde, and the technology-choices.md serde row (line 50) says the same ("proposed"), against Q3 (no serde in 1a). S1 puts the Link clock (T11) in 1b-ii (0.1 table, line 59; U4, line 620), but Link is stage 2 (decided 16 Nov, U3). stage1a-plan.md says the bench opens "at the later of 1.0 shipped and the gate pack accepted" (line 17), against "after 1.2" here (section 12), and its summary table (lines 215 and 216) says slices 1 and 2 start "after the bench opens", though both are already built on `stage1a` | Main chat, Dev | Refresh S1 and 1A against the 16 Nov decisions before 1b starts |
| 9 | Pointers in MODULES-v2.md to this file's old sections 13a, 15, 17 and "5 step 7" | MODULES-v2 owner | Map: old 13a is now section 13; old 15 (clip slots) is the appendix; old 17 is section 17; old 5 step 7 is seam 2 (section 6) and stage 8. This revision closes item 12 of MODULES-v2 only once the pointers are fixed there, which this revision does not do |
| 10 | TS section numbers cited here. (The script limits are checked: 2 ms per call and 4 MB per state, both "Built (K1)" in P4 section 5.5, protocols-v2.md lines 668 and 669.) | Dev | Check the TS numbers against TS [unverified] |
| 11 | Where X1 and MIDI translation runs in 1b (S1 5.5), and whether they submit from their own threads | Dev, V1+ requirements | A separate 1.x hardening candidate; not part of Q5 |
| 12 | The VST3 licence terms for the adapter | User and counsel | Not for this document |
| 13 | Stage 2 questions (second monitor, splitting 2a and 2b) and v3 P1 to P3 | User, when those stages start | Deferred 16 Nov ("we will decide when we get to it") |

---

## 17. What v2 must not break for v3, and the appendix

v3 adds sessions over Combine Link. If v2 keeps these rules, v3 adds a transport, not a rewrite. None of them shows on screen in v2.

1. **Every screen is a client,** even on the same laptop. It talks to the engine only through the command list.
2. **A user exists from day one,** and so does the origin machine. Single-user is one user.
3. **Inputs are sources in the graph.** A deck, a sound-card input and a stream from another laptop all feed a strip.
4. **Commands carry time,** even locally. "Now" is a form of time.
5. **The clock is Link-compatible** from the start.

The full list, with where each is honoured, is P7's constraints L1 to L18 (protocols spec, section "Constraints v2 must not break"). Also: Combine Link and sessions live in the platform's shared parts, not in Harvesta's own code, and a product never needs a session to work. Applications we don't control come last (V3-007).

### Appendix: v3 and later ideas

Kept from the 13 Nov document so they are not lost. Each is v3 or later unless marked; none is a v2 promise. Backlogs: [BACKLOG-v2.md](BACKLOG-v2.md), [BACKLOG-v3.md](BACKLOG-v3.md). Friend and user conversations behind them are quoted in those rows.

| Idea | Summary | Stage |
|---|---|---|
| The engine as a network service | The engine keeps playing if a screen closes; clients on other machines (V2-061, V3-008) | 11 (v3) |
| Two halves of every module | The sound half runs in the engine; the control half (screen and mapping) runs anywhere. Only commands and state cross the network, so no added delay in the sound | 11, 12 (v3) |
| Data streams | Two connections per module: a reliable one for what exists and its state, and a fast lossy one for what is happening now. Timestamp everything; buffer a little ahead. Lighting by sACN or Art-Net; live audio between machines on wired networks only (P7 "What is already said") | 11 and later |
| The latency challenge | Two problems: playing in sync (a shared clock and buffering; well understood) and reacting at once (short paths; the network sets a floor). The two-halves design moves most cases to the first kind. E3 and M2 measure it | E3 before stage 11 |
| Phone or tablet as a control surface; multi-room playback | V3-005, V3-006 | Later |
| Users on one laptop | Two people, each with screens, controllers and a cue output; one engine (V3-001) | 10 (v3) |
| Combine Pro on several laptops; three DJs (UC-1) | A module on another laptop against the host's engine; sessions, roles, master controls (V3-002 to V3-004; MODULES-v2.md) | 11, 12 (v3) |
| The stage: one host, many performers | Other apps' audio over a wired network, drift correction, one fixed stage delay; needs a switch and cables, so it is the user's call against the no-new-hardware rule (V2-067, V3-007) | Last |
| Performance capture across several laptops | Capture, replay and editing of a single laptop's set is **V2-110, in v2** (section 10.1). What stays in v3 is capture across several laptops (V3-002). Design note: always record through the command list; choose the scope when replaying | v3 for the multi-laptop part |
| Crate across machines | Two-way sync between the user's laptops, with a conflict rule confirmed at spec time (V3-010) | v3 |
| Clip slots | A home for Remix Decks, samples and performance capture under the Console, if wanted | Not placed |

---

## What this revision did not check

- The code. Code facts come from 1A, S1, S1R, SC, DET, TK and the dry run; the weld script and the test census were not rerun on the real branch head.
- Whether slices 1 to 5 are complete as the plan describes: only the commit titles were read.
- The rough delays in section 16 and the appendix. They say "to be measured".
- The Crate spike results other than C1, BACKLOG-v2.md and BACKLOG-v3.md row by row.
- The protocols spec was being edited while this was written; section names are cited instead of numbers where they may move.
- The 16 Nov changes since the sources were read, including the rc.57 soak result.
