# Stage 1a: the sliced build plan (four crates, no change in behaviour)

Draft, 16 Nov 2026; STATUS [rev 16 Nov, later]: slices 1 to 5 are built and committed on the branch `stage1a` (a worktree cut from origin/main at rc.61; slice 5 is afd03fc8); the plan below was written before that and is kept as the plan of record. Slice 6 and every file move wait for the bench, which opens after 1.2 and the gate pack (user decision "A", 16 Nov). Written for Dev and Packaging. Owner: main chat (V2.0 REQ).

**Sources.** specs/stage1-engine-and-api.md (S1, as cleaned 15 Nov), specs/stage1-review.md (S1R), ARCHITECTURE-platform.md (section 1.1 crate rules, section 2 repositories), specs/protocols-v2.md (section 1, shared types), specs/delivery-approach.md (DA), ROADMAP.md (stage table, "Main chat and the bench gate", decisions register). Code: read-only, branch v0.5, `app/src` as it is today (85 files, 90,524 lines, version 0.5.0-rc.49).

**Marks.** [read] = checked in today's code. [proposal] = my design, for Dev to confirm. [decided] = the user's decision, with its source. Sizes: S = about 3 days, M = 1 to 1.5 weeks, L = about 2 weeks. These are 1a slice sizes, not the roadmap's stage scale. Dev has not sized anything.

---

## 0. What 1a is, in eight lines

1. Same app, same sound, same load. Four crates: `combine-api`, `combine-engine`, `combine-io`, `harvesta`. All inside Harvesta's own repository [decided 15 Nov, ROADMAP "Product by product"].
2. The old mirror stays. The old three command vocabularies stay. `Arc<Mutex<Engine>>` stays. Every handler stays where it runs today. Nothing from stage 1b (registry, dispatcher, replica, scheduler, manifest) is built.
3. Only the dependencies that cross a crate boundary are cut (S1R section 3, "stage 1a"). The tidy-ups between two files that both stay in the app wait.
4. Side-by-side renames (S1 section 2.5) are **not needed**. "Installing two replaces one" [decided 15 Nov, DA section 6]. It is one product. The exe stays `harvesta_pro.exe` and the data folder, mutex, window title and install paths do not change. See risk R3.
5. The bench opens at the later of 1.2 shipped and the gate pack accepted [ROADMAP; user decision "A", 16 Nov: 1.1 and 1.2 ship first as 1.x feature releases]. Slices 1 to 5 change no file location (welds are cut in place) and were built on the branch ahead of the bench; slice 6 (the first file move) and later start only at the bench.
6. When gate 1a passes, `combine-api`, `combine-engine` and `combine-io` move to the Combine Pro repository, with the user's OK at that time. That move is not part of 1a (section 6).
7. `orig_dsp.rs` moves unchanged. HV-092 is a 1.x row, not part of this [S1, "Removed from stage 1"].
8. Estimate: about 8 weeks on one critical path, inside the 6 to 9 weeks the user accepted [DA section 1]. A second developer works beside it.

---

## 1. Today's map

### 1.1 Which file goes where [read]

Line counts are today's. `Eng` = `combine-engine`, `IO` = `combine-io`, `App` = `harvesta`, `API` = `combine-api`.

| Crate | Files that move there (lines) | About |
|---|---|---|
| **API** | Nothing moves in. New: the version constant and the time and id types from protocols-v2 section 1 (`ClockDomain`, `Epoch`, `Frame`, `EngineTime`, `Beats`). No `serde` yet. | 100 new lines |
| **Eng** | engine (2,978), fx (3,589), mixer (595), pattern (882), looprec (363), stretch (429), grid (582), autogrid (358), transport (1,776), outputs (1,068), workpool (276), rt (1,702), orig_dsp (410), stemdeck (1,277), nistem (712), remix (732), track (1,629). Tests that test engine behaviour: sync_tests (677), sync_real (505), keylock_tests (736), grid_exp (243), grid_verify (473), fx_fit (533). New small modules: `diag`, `paths`, `rgb`, `hooks`, `testkit` (section 1.2). | about 22,500 lines |
| **IO** | audio (5,324), sys (1,742), db2 (246), power (504), crash (279), witness (262), health (580, the file writer half), recorder (741, the device half), stems (1,611), stemjobs (449), stemmask (288), livestems (843). Native code `native/hv_asio.cpp`, the `asio` feature, and the `stems` feature (`ort`, `flacenc`). | about 12,900 lines |
| **App** | Everything else: app, main, the ui_ files, widgets, wave, layouts, gpu, winstate, frameprof, cruise, soak, testrun, session_end, splash, single, setup, install, syscheck, update, library, tags, collection, browser_logic, dropin, datafolder, djmode, keyboard, controllers, traktor_commands, midi, x1, rig, pregig, devprobe, tsi_export, plus the tests that need the screen (visual_tests, rig_tests, rig_rehearsal). The app crate stays at `app/`. | about 55,000 lines |

Why `stems`, `stemjobs`, `livestems` and `stemmask` go to IO and not to Eng [proposal, a change from S1 section 4.2; settles S1 D9]. `stems.rs` calls `sys`, `crash`, `library` and `health` (stems.rs lines 111, 542, 1028, 1109; S1R M2). Nothing in the engine files names `stems`. IO may depend on Eng, so `livestems` can still use `stemdeck` and `track`. This keeps `ort` out of the engine crate and needs no hooks. If Dev prefers the S1 layout, the cost is a hook per call. Decide in slice 3.

Why `library.rs` stays whole in the App. S1 split its analysis half into the engine (S1 W9). That is a stage 1b tidy-up. The engine needs only four things from it: the data folder, a file path, a hash and an entry type. Section 1.2 gives each of them a small home.

### 1.2 The cross-dependencies that must be cut [read]

Found by listing every `crate::` name in product code (not test code) of each file that moves. Today's lines. "S1 W" and "S1R M" point to the earlier lists.

**Group A: the two hubs that almost every file uses.**

| ID | Where | Depends on | Cut | Slice |
|---|---|---|---|---|
| A1 | The event log. `health::event` is called from about 180 places: audio 44, power 13, witness 10, fx 3, livestems 3, stems 2, recorder 2, track 1, pattern 1, crash 1. `rt.rs:28` takes `health::Stats`. | health.rs, which also writes files and calls `library`, `crash`, `witness` (health.rs 244, 251, 255, 432, 451) | New `diag` module in Eng: `event(kind, detail)`, `Stats`, `take_events`. It forwards to a sink that IO installs at start-up (health's file writer). Same strings, same lock, same behaviour. A codemod rewrites the call paths. (S1 4.4, S1R M5.) | 3 |
| A2 | The data folder. `library::data_dir()` is `datafolder::current()` (library.rs 293). Used by track (321), stems (542, 1109, 1216), crash (23), health (244), audio (213, 237 through `data_file` and `write_data`), power, recorder. `hash_str` is used by track (352). `user_music_folder` by sys (1462, 1467). | library.rs, datafolder.rs (which reads `collection`) | New `paths` module in Eng. It holds the data folder, set once by the App at start-up (datafolder.rs already uses a `OnceLock`, line 36), and `data_file`, `write_data` (with `safe_write.rs`, 160 lines, which moves in), `hash_str`, `user_music_folder`. `library.rs` keeps the same function names by re-exporting them, so no App call site changes. `local_now` (library.rs 497) uses Windows calls, so it goes to IO. This is a global with a setter, not the `Paths` object of S1 4.4. It keeps the call sites as they are; the object form is a 1b tidy-up. (S1 W15, S1R M3, M4.) | 3 |

**Group B: engine files that reach into the App or into Windows.**

| ID | Where | Depends on | Cut | Slice |
|---|---|---|---|---|
| B1 | engine.rs 1719 | `recorder::set_lr_on` (a process-wide flag, recorder.rs 362, read by the input callback in audio.rs 689 to 695) | The flag moves to Eng (`engine::io_flags`) as the same static with the same setter. IO's recorder reads it. S1's "engine sets a field" fix does not work, as S1R notes under W13. (S1 W13.) | 4 |
| B2 | transport.rs 879 | `store_edits(&self, e: &mut library::Entry)`. Tests at 1302 to 1332 use `library::Entry`, `entry_line`, `parse_entry_line`. | A plain `CueEdits` struct in Eng that `store_edits` fills. `library.rs` copies it into the `Entry`. The three tests move to the App, where `Entry` lives. (S1R M1.) | 4 |
| B3 | stemdeck.rs 19, 44, 73, 82, 94, 366 to 372; nistem.rs (egui) | `egui::Color32` in the stem colours and in `StemAudio.color` | A plain `Rgb(u8, u8, u8)` in Eng. The App converts at the point of drawing (wave.rs, ui_deck.rs, ui_browser.rs). (S1 W10.) | 4 |
| B4 | workpool.rs 54 to 56, 184 to 216 | `sys::boost_audio_thread`, `BOOST_MMCSS`, `BOOST_NO_THROTTLE`, `BOOST_CPUS`, `cpu_list`, `audio_cpus_now`, `follow_audio_cpus`, `audio_physical_cores`. This is more than S1 W14 listed. | A `ThreadHooks` trait in Eng with those calls. IO supplies the Windows version at start-up. The pool is otherwise untouched (R5 in S1). | 4 |
| B5 | remix.rs 440 | `collection::parse_trak` (collection.rs 1473). **New since S1.** | `load_set` takes the parsed file list from its caller. The App passes `collection::parse_trak(&text)`. | 4 |
| B6 | rt.rs, engine.rs, fx.rs, pattern.rs, track.rs | `health::event`, `health::Stats` | Covered by A1. | 3 |

**Group C: sound-card files that reach into the App.**

| ID | Where | Depends on | Cut | Slice |
|---|---|---|---|---|
| C1 | audio.rs 3030, 3051, 3073 | `install::db2_reset_installed`, `install::reset_db2` (Windows set-up code in the App) | `audio::set_reset_hook(..)`, called by the App at start-up. `db2.rs` stays in IO. (S1 W11.) | 5 |
| C2 | health.rs 244, 251, 255, 432, 451 | `library::data_dir`, `library::local_now`, `crash`, `witness` | After A1 and A2, health is IO's writer. `local_now` and `crash` are in IO. No cut left. | 5 |
| C3 | recorder.rs 544, 607 and its `music_folders`, `refusal`, `default_folder` | `library::Entry` | Split at the library boundary. The capture and left-right rings (`capture_ring`, `lr_ring`, `capture_block`, `lr_block`, `capture_input`, `set_capture_status`) go to IO. The folder logic that needs `Entry` stays in the App. Test at outputs.rs 692 uses `recorder::lr_ring` and moves with the rings. (S1 4.2.) | 5 |
| C4 | sys.rs 1462, 1467 | `library::user_music_folder` | Covered by A2. | 3 |
| C5 | crash.rs 23, 39, 46, 101; health.rs 258 | `library`, and the App's `version()` (main.rs 6) | Covered by A2. The version string is passed in at start-up. (S1R M4.) | 5 |
| C6 | stems.rs 111, 428, 542, 934, 1028, 1109 | `sys`, `health`, `library`, `crash` | All inside IO or covered by A1 and A2. No cut left once stems is in IO. | 5 |

**Group D: tests that cross a boundary [read].** These stop the split compiling only in test builds, but gate G1 needs every test to run.

| Where | Reaches | Fix |
|---|---|---|
| audio.rs 3225 to 3231 and 4758 to 4763 | `engine::Engine`, `rt::tests::alloc` (the counting allocator, rt.rs about 1212 to 1389, with a `cfg(windows)` part at 1635); `ui_settings::latency_columns`, `reported_text` | A `testkit` module in Eng behind a `testkit` feature (the allocator, `clicks`, the render helpers). IO and the App list it as a dev-dependency. The two pure `ui_settings` helpers move into IO. (S1R M7, M8.) |
| sync_tests.rs (about 438 to 658), outputs.rs 1051 to 1065 | `ui_master::mixer_kv`, `load_mixer_kv` | These test the App's settings text. Move the affected tests into the App. Nothing else changes. |
| engine.rs 2150, 2220, 2229 | `library::DEMOS`, `sys::audio_cores_in`, `visual_tests::render_lock` | Move the tests that need them into the App or IO, or copy the small constants. Each moved test goes on the census list (G1). |
| pattern.rs 780 to 810 | `health::take_events` (covered by A1), `x1::{Act, FxAct, apply}` | The X1 test moves into the App (x1.rs). |
| track.rs 1136, 1152, 1215, 1259, 1360, 1462, 1572 | `app::Settings`, `tags::read`, `collection::parse_nml_collection`, `sys::process_rss_bytes`, `library::result_of` | Move these tests into the App. |
| stems.rs 1216, 1224; livestems.rs 731, 773, 793 to 796 | `track::load_file_quiet`, `stemdeck` | None needed: IO may depend on Eng. |
| stemdeck.rs 1256 | `sys::process_rss_bytes` | Move the test into IO or the App. |

**Group E: build plumbing that breaks without a cut [read; S1R M9, M11].**

| Item | Today | Fix |
|---|---|---|
| `build.rs` does four jobs | Signalsmith stretcher; the `asio` native code (`native/hv_asio.cpp`, needs `CPAL_ASIO_DIR`); the exe icon (`assets/harvesta.ico`, windres); the commit stamp (`HARVESTA_COMMIT`) | Signalsmith (`third_party/signalsmith`, `cc`) goes to Eng. ASIO goes to IO. Icon and commit stamp stay in the App. Three small `build.rs` files. |
| `.cargo/config.toml` | Static libstdc++ flags for `x86_64-pc-windows-gnu`, and `CXXSTDLIB = ""` | Moves to the workspace root. |
| `[patch.crates-io] asio-sys = { path = "../vendor/asio-sys" }`, `[profile.dev]`, `[profile.dev.package."*"]` | In `app/Cargo.toml` | Move to the workspace root. The path becomes `vendor/asio-sys`. Note: `package."*"` does not cover workspace members, so Eng and IO build at the dev profile's `opt-level = 2`, as the App does today. |
| `include_str!` and `include_bytes!` reaching other files | fx.rs 2841 (`reference/parity/fx-defaults.md`); stems.rs 1400, 1404 (`.gitignore`, `tools/release.ps1`); pattern.rs 28 to 35 (`app/assets/kits/tr808/*.wav`). The App's own reads (collection.rs, midi.rs, library.rs, x1.rs, testrun.rs) stay valid because `app/` does not move. | Fix the relative path in each moved file (crates sit one level deeper). Move the eight kit WAVs into the engine crate. Decide the `release.ps1` test: keep it, as a check in IO that reads the path from the workspace root. |
| Features | `asio` and `stems` are on the one package | `asio` moves to IO, `stems` to IO. The App forwards both (`asio = ["combine-io/asio"]`). Packaging's build commands do not change. |
| Output names | Package `harvesta_pro`, exe `harvesta_pro.exe`. Setup finds old copies by the strings "Harvesta PRO" and "harvesta_pro" (install.rs 508 to 513). Scripts name `app/target/...` (tools/laptop-run.ps1, tools/stems/*.py). | Keep `[[bin]] name = "harvesta_pro"`. Rename the package to `harvesta` only if the exe name is explicit. Set `target-dir` so `app/target` is still where the exe lands, or update the three scripts in slice 1. |

**What does not need a cut in 1a** (written down so nobody does it early): W1 to W8 (device hub, `tsi` module, `Act` and `apply` in `x1.rs`), W12 (the updater), W16 (the settings text `ui_master::mixer_kv`), W17 (`lib_idx` renamed `source`). All of these are App to App. W9 (the analysis half of `library.rs`) waits for 1b.

### 1.3 The seams at the end of 1a

Writes still go through the mirror. The App reaches the engine through `rt::Link` and `Arc<Mutex<Engine>>` as today. `Engine` fields stay `pub`. Items marked `pub(crate)` that cross a crate become `pub` (engine.rs 11, stemdeck.rs 6, track.rs 4, fx.rs 2, looprec 1, autogrid 1, rt 1). The only new interfaces are the six small ones in section 1.2: the diag sink, the data folder, the LR flag, the thread hooks, the reset hook, the colour type.

---

## 2. The slices, in order

Each slice is one branch of work off `stage1a`, merged only when its own "done" and the common checks pass.

### Common checks, "C" (run on the mini PC at every slice)

| ID | Check |
|---|---|
| C1 | `cargo build` and `cargo test` pass for the whole workspace. The test census (list of test names, taken in slice 2) shows no test lost. A moved test is listed with its new path. |
| C2 | The 20 picture tests pass. From slice 2 on, the six full-window captures are identical to the baseline, tolerance zero. |
| C3 | The golden renders (from slice 2) give the same hashes, three runs each. |
| C4 | The weld script (slice 1) shows the count the slice promises. The count never goes up. |
| C5 | One `--soak` smoke run of 75 seconds with 4 stem decks and the effects on, on the mini PC. It must start, play and end with no new late callbacks against the baseline. The full G6 run is at slices 6, 7 and 9. |

C1 to C5 are the "level 1" and "level 2" checks of DA section 3. A red check stops the next slice (DA section 10, stop rule).

### Slice 1. The workspace shell and CI (S, Developer A)

- **Goal.** Prove the workspace, the build flags and the push check, before any file moves.
- **Moves.** No `.rs` file moves. A root `Cargo.toml` with `[workspace]`, members `app` and `crates/combine-api`. The `.cargo/config.toml`, `[patch.crates-io]` and the profiles move to the root. `target-dir` is set so the exe still lands where the scripts expect it.
- **New.** `crates/combine-api`: version constant, the time and id types from protocols-v2 section 1 (no `serde`), one unit test. `app` depends on it, which proves a cross-crate edge. The weld script `tools/stage1a/welds.ps1` (the S1 appendix method, rerunnable: every `crate::` name per file, product code and test code apart, plus `egui`). It prints the current count and the list. The push check `tools/stage1a/push-check.ps1` on the mini PC: build, test, census compare, the weld count, the `cargo tree` test (rules empty for now). Same script on `main`, `v1-x-fixes` and `stage1a` (DA section 3).
- **Seam.** Workspace root and one extra crate. Nothing else.
- **Done.** The exe built from the workspace passes C1 and C2 (picture tests only; no baseline yet). `cargo build --features asio` and `--features stems` build as before (Packaging confirms). The weld script and push check run and print today's numbers. The release flow (tools/release.ps1, laptop-run.ps1) still finds the exe.
- **Size.** S.
- **Risks.** (a) The `windows-gnu` static-link flags only apply if `.cargo/config.toml` is at the workspace root (S1 4.1). Test a full link early. (b) `cargo build` for `main` also changes if the root manifest is on `main`. Keep the root manifest on `stage1a` until the gate, so 1.x builds are untouched. (c) The `--features asio` build needs `CPAL_ASIO_DIR` and the Steinberg SDK; run it once here, not first in slice 7.

### Slice 2. Baselines (M, Developer B, beside slice 1)

- **Goal.** Numbers to compare against, taken before any code moves (DA section 3).
- **Moves.** None. Edits only new files and a `probe` feature.
- **Work.**
  1. Tag the last 1.x release; open `stage1a` and `v1-x-fixes` (DA section 2).
  2. Test census: all test names, per file, today 681 or 679 (S1 and S1R disagree; this settles it). Also list every test that reads a file outside its crate (section 1.2 group E) and every `#[ignore]` test.
  3. Golden renders: three or four scripted sessions through `Engine::render` offline (engine.rs, the 40-block multi-core test already does this), hashed. Cover transport, loops, sync, key lock, stem decks, the effect units, the External mixing mode. S1R T2 note: the test script cannot express every action, so write them against the engine, not the script language.
  4. Six full-window screen captures at six layouts.
  5. Load baseline: the M3 method (`--soak`, 75 s, from 25 s, three runs) with HV-094's workers on and off, on the Yoga with DJ power mode on (DA section 4).
  6. Delay sanity probe, behind `probe` (S1 G5 level A in a light form). Full E2 stays a 1b task.
  7. Three runs of each give identical hashes. Record the scatter of the load numbers; it sets the G6 tolerance.
- **Seam.** None.
- **Done.** Baselines saved in `reference/handoff/stage1a-baseline/`. Three repeat runs agree. B's work is reviewed by A.
- **Size.** M. The Yoga window is booked by Packaging; a v1 window has priority (DA section 3).
- **Risks.** (a) The goldens are offline, so they cannot see a stale screen position (S1R verdict 5). In 1a no handler moves, so this does not matter now; the injected-lag test is a 1b task. (b) Baselines taken on rc.49 become old if 1.x changes the audio path. Each new 1.x tag that touches audio code needs a one-day re-baseline. Say so to V1+ requirements. (c) The load baseline must use the same profile and flags the final build will use (see R1).

### Slice 3. Cut the two hubs, in place (M, Developer A)

- **Goal.** Remove group A. After this slice no engine-side or sound-card-side file calls `health` or `library` by name.
- **Moves.** No file leaves the crate. New files inside `app/src`, to become crate files later: `diag.rs` (from health.rs: `event`, `Stats`, `take_events`, the sink), `paths.rs` (data folder, `data_file`, `write_data`, `hash_str`, `user_music_folder`; `safe_write.rs` joins it). `health.rs` keeps the file writer and installs the sink. `library.rs` re-exports the path functions. `datafolder.rs` calls `paths::set_data_dir` once.
- **Seam.** `diag::event` and `paths::data_dir`. The codemod `tools/stage1a/rewrite-diag.ps1` changes `crate::health::event` to `crate::diag::event` and `library::data_dir` and friends to `paths::` in the files that will move. It is rerunnable (section 4).
- **Done.** C1 to C5. The weld script shows A1 and A2 at zero. The event log file and the crash report are byte-for-byte the same format (diff of one soak's health log against baseline, apart from times).
- **Size.** M. Mostly mechanical (about 180 call sites and 30 path uses).
- **Risks.** (a) `diag::event` still takes a lock and builds strings (S1R M10). That is today's behaviour and it stays in 1a. Do not "fix" it here; a real-time safe version is 1b. (b) Start-up order: the data folder and the sink must be set before the first `event` call, or early events are lost. Add a test that sends an event before set-up and checks it is kept or queued. (c) `audio.rs` and `sys.rs` are among the most edited files (34 and 20 commits in the last 10 days); see section 4.

### Slice 4. Cut the engine-side welds, in place (M, Developer A)

- **Goal.** Remove groups B and the engine part of D. After it, no Eng-bound file names an App file, `egui`, or a Windows-only call.
- **Moves.** In place. New `rgb.rs`, `hooks.rs` (the `ThreadHooks` trait), `io_flags.rs` (the LR flag), `testkit.rs` (the allocator and render helpers from rt.rs tests, plus the cross-crate test helpers). Tests listed in 1.2 group D move into the App files that own what they test.
- **Seam.** B1 to B5 as in 1.2. `Rgb` replaces `Color32` in `StemAudio` and `STEM_COLORS`; the App converts in `wave.rs`, `ui_deck.rs`, `ui_browser.rs`, `library.rs`. `workpool` takes hooks. `remix::load_set` takes the file list. `transport::store_edits` fills `CueEdits`.
- **Done.** C1 to C5. The weld script shows no `egui`, no `library`, no `sys`, no `collection`, no `x1`, no `ui_*` and no `install` in any Eng-bound file's product code, and in tests only the ones moved. `multicore_renders_the_same_as_one_core` passes. Golden hashes identical with the pool on and off.
- **Size.** M.
- **Risks.** (a) The pool passes raw pointers between threads (workpool.rs 28 to 75, S1 R5). Do not touch it beyond the hooks. (b) The thread-start hook runs on each worker at start; confirm the same boost bits are logged (workpool.rs 54 to 56 builds that log line). (c) `Rgb` must give the same pixels: the picture tests and the six captures are the proof.

### Slice 5. Cut the sound-card-side welds, in place (S, Developer A)

- **Goal.** Remove group C and the IO part of D.
- **Moves.** In place. `health.rs` is split into the writer (stays) and `diag` (done in slice 3). `recorder.rs` is split into the device half and the folder half. `audio::set_reset_hook` is added. The version string is passed to crash and health at start-up.
- **Seam.** The reset hook, the version argument, the recorder split.
- **Done.** C1 to C5. No IO-bound file's product code names `library`, `install`, `collection`, `x1`, `ui_*` or `app`. The DB2 reset path still works on the mini PC: unplug-and-reset test, or the `db2` module's tests (db2.rs has 3) plus the reset ladder run.
- **Size.** S.
- **Risks.** (a) The DB2 reset task is the one step that cannot be proved by unit tests. Run it once on real hardware. (b) `audio.rs` is the largest file (5,324 lines) and the most edited. Keep the commit to the three call sites and the hook, nothing else.

**After slice 5 the weld script must report an empty list for Eng-bound and IO-bound files.** That is gate G8's inventory, passed early.

### Slice 6. Move `combine-engine` (L, Developer A)

- **Goal.** The engine is a crate.
- **Moves.** All Eng files in section 1.1 and the new modules from slices 3 and 4, into `crates/combine-engine/src`. Dependencies move with them: symphonia, rustfft, rtrb, triple_buffer, `cc` (Signalsmith build). Assets: the tr808 kit. `lib.rs` re-exports the modules.
- **Seam.** The crate boundary. `pub(crate)` items that the App or IO use become `pub`.
- **How, in two commits per file group.** First a commit that only renames (`git mv`), so git follows the file through later merges. Then a commit that fixes paths and visibility. In the App, `main.rs` gets re-export lines such as `pub use combine_engine::engine;`, so every `crate::engine::..` in the App still compiles. This keeps the App diff tiny and makes carried fixes apply unchanged (section 4). The shims are deleted after the gate.
- **Done.** C1 to C5, and the full load check G6 (section 5) because inlining across crates can change speed (R1). The `cargo tree` rule: `combine-engine` has no egui, eframe, cpal or windows-sys in its tree and no `cfg(windows)` in its product code (the allocator helper's `cfg(windows)` at rt.rs 1635 stays in the test-only `testkit`).
- **Size.** L.
- **Risks.** (a) R1: speed. (b) Tests that read files outside the crate (fx.rs 2841) fail on a wrong path; the census catches it. (c) `engine.rs` and `rt.rs` and `stemdeck.rs` are hot (19, 11, 14 commits in 10 days). Use a short move day with `v1-x-fixes` merged before and after (section 4). (d) The `synced!` macro (rt.rs 42) and the `Link` stay in `rt.rs` and move with it. Do not split `Link` from `RtEngine` in 1a. (e) The facts in S1R 1.7: only synced values flow back to the screen. Nothing here changes that.

### Slice 7. Move `combine-io` (M to L, Developer B, with A freeing the files)

- **Goal.** Everything that touches the operating system for the engine is a crate.
- **Moves.** All IO files in 1.1 into `crates/combine-io/src`. Dependencies: cpal, windows-sys, `cc` for ASIO. `native/hv_asio.cpp` and the `asio` feature. The `stems` feature (`ort`, `flacenc`). `vendor/asio-sys` stays at the root; the `[patch]` is already at the root from slice 1.
- **Seam.** The crate boundary, and the three start-up calls the App makes: install the diag sink, install the thread hooks, install the reset hook.
- **Done.** C1 to C5 and G6. `cargo build --features asio` and `--features stems` build as before. The ASIO path opens the DB2 on the mini PC. The `cargo tree` rule: `combine-io` has no egui. Only `combine-io` and `harvesta` hold `cfg(windows)` code.
- **Size.** M to L. It starts when A has finished slice 5 and has stopped editing the IO files.
- **Risks.** (a) The `asio` build is the fragile one (`CPAL_ASIO_DIR`, libclang, the vendored patch); run it at the start of the slice, not the end. (b) The `stems` feature and ONNX Runtime: weights and `onnxruntime.dll` still load from the data folder at run time and nothing is added to git (the check script's no-weights rule must still pass). (c) `audio.rs` is the file most likely to take a 1.x fix mid-move.

### Slice 8. The rules as tests (S, Developer B)

- **Goal.** The compiler and a test keep the welds from growing back.
- **Work.** The `cargo tree` test (S1 4.1): `combine-api` depends on nothing of ours; `combine-engine` has no egui, eframe, cpal or windows-sys; `combine-io` has no egui; only IO and the App hold `cfg(windows)`. The weld script becomes a test. A check that no weights, no `.onnx`, no `release.ps1`-publishing step and no network code leaked into the three crates. Decide whether to keep or delete the App's re-export shims (my recommendation: delete them in one mechanical commit just after the gate, so the 1.x carry-forward is finished with them).
- **Done.** The tests pass and fail when a bad dependency is planted.
- **Size.** S.
- **Risks.** (a) A 1.x fix that adds a new cross-boundary name turns this red on `stage1a`. That is the point; see section 4.

### Slice 9. Gate run (S, Packaging, with A and B)

- **Goal.** Run the 1a gate (section 5) and write the result.
- **Work.** The checks in section 5 on the Yoga with DJ power mode on, one program at a time. A result file with raw numbers.
- **Done.** Every gate row passes. Then, with the user's OK, the move of the three crates to the Combine Pro repository (section 6).
- **Size.** S, plus the soak time.

### Summary

| Slice | What | Size | Writer | Starts after |
|---|---|---|---|---|
| 1 | Workspace shell, `combine-api`, weld script, push check | S | A | DONE on the branch (16 Nov) |
| 2 | Baselines | M | B | DONE on the branch except the Yoga load baseline and the delay probe, which wait for a Packaging window (the other baselines were taken on rc.61 and are retaken at each 1.x release tag) |
| 3 | Cut the two hubs (diag, paths) | M | A | DONE on the branch (16 Nov) |
| 4 | Cut the engine-side welds | M | A | DONE on the branch (16 Nov) |
| 5 | Cut the sound-card-side welds | S | A | DONE on the branch (16 Nov, afd03fc8) |
| 6 | Move `combine-engine` | L | A | the bench (after 1.2 and the gate pack) |
| 7 | Move `combine-io` | M to L | B | the bench (after 1.2 and the gate pack; beside 6) |
| 8 | The rules as tests | S | B | 6, 7 |
| 9 | Gate run | S | Packaging | 8 |

Critical path for A: 1, 3, 4, 5, 6 = about 0.6 + 1.5 + 1.5 + 0.6 + 2 = 6 weeks. B's slice 7 runs beside slice 6, then 8 and 9 add about 1.5 weeks. About 8 weeks in all. Guess, not a Dev estimate.

---

## 3. Two developers, one writer per crate

This follows DA section 1 and the one-writer rule (S1 section 9). "Writer" means the only person who edits that crate's files at a given time. A change in the other's files is a small request, as in BL 6b.

### 3.1 Before slice 6 (there is still one crate, `app`)

The weld cuts (slices 3 to 5) edit existing files in the one `harvesta_pro` crate. The rule is applied by file group, not by crate:

| File group | Writer |
|---|---|
| The Eng-bound files (section 1.1) and the App files that must change with them (library.rs, datafolder.rs, wave.rs, ui_deck.rs, ui_browser.rs, main.rs) | A |
| The IO-bound files (audio, sys, db2, power, crash, witness, health, recorder, stems, stemjobs, stemmask, livestems) | A in slices 3 to 5 (the cuts), then B from the start of slice 7 |
| New files: `crates/combine-api`, `tools/stage1a/*`, the baselines, `testkit` design, the golden harness | B |

B does not edit an existing file in slices 1 to 5. B's work in that time: slice 2, the check scripts, the offline-render helper for the goldens (T10's first version), `combine-api`, and reading A's merges.

### 3.2 After slice 6

| Crate | Writer | Work |
|---|---|---|
| `combine-engine` | A | Slice 6, fixes found by the gate. No one else edits it. |
| `harvesta` (the App) | A | The shims, the start-up calls (sink, hooks, reset hook), moved tests. |
| `combine-io` | B | Slice 7 on. A stops editing IO files at the start of slice 7 and hands over a clean `stage1a` head. |
| `combine-api` | B | The types. |
| Workspace root, `tools/stage1a/`, push check | B | Slices 1 and 8. |

B's new engine files (the offline host helper, `testkit`) are listed apart from A's, so the one-writer rule holds inside the engine crate. Each developer reviews the other's merges (DA section 1).

### 3.3 Rules

- A file list names the owner of every file. B keeps it in `reference/handoff/stage1a-owners.md`.
- No developer edits a file the other owns. A request goes through Packaging, as in DA section 8.
- The two never work on the same slice's files in the same week, except the slice 5 to 7 handover, which is a day with no edits.
- Every slice ends with Packaging's level 2 run on the Yoga. A v1 window has priority over any 1a measurement (DA section 3).

---

## 4. Carrying 1.x fixes forward without conflicts

The load is heavy. In the last 10 days there were 276 commits to `app/src`. The hottest files that move are `audio.rs` (34), `sys.rs` (20), `engine.rs` (19), `stems.rs` (14), `stemdeck.rs` (14), `rt.rs` (11) and `track.rs` (9). The App files that do not move (`app.rs` 69, `ui_controller.rs` 33, `ui_settings.rs` 32 and the other `ui_` files) are the most edited and stay at `app/src`, so most fixes apply as they are.

The rule is DA section 2: each fix goes from `v1-x-fixes` to `main` the same week, and then onto `stage1a`. What follows makes that cheap.

### 4.1 Keep the diff small

1. **Pure move commits.** A file move is its own commit with no edit in it. Git then follows the file through later merges and cherry-picks (rename detection). The fix-ups go in the next commit.
2. **Re-export shims in the App** (`pub use combine_engine::engine;` and the like, slice 6 and 7). A 1.x fix that edits an App file and says `crate::engine::...` or `crate::audio::...` applies unchanged. The shims go after the gate.
3. **Same names.** The slice 3 re-exports keep `library::data_dir()` and `health::event` callable. Slices 3 to 5 add new names beside the old ones, and the codemod moves call sites. A fix that still uses an old name compiles until the codemod runs.
4. **No cosmetic edits.** No formatting, reordering or renaming in moved files. Only visibility, paths and the listed cuts.

### 4.2 The rerunnable codemods

`tools/stage1a/rewrite-diag.ps1` and `rewrite-paths.ps1` (slice 3) and `rewrite-shims.ps1` (slice 6) apply the mechanical rewrites. After a fix is merged into `stage1a`, run them again. A new `health::event(...)` call in a 1.x fix becomes `diag::event(...)` with no hand work. The scripts are committed and tested (a run on a planted sample).

### 4.3 The weekly rhythm

| When | What | Who |
|---|---|---|
| Each fix | The author names the commit, says whether it touches a file that `stage1a` has moved or cut (DA section 2, step 1), and appends one line to `reference/handoff/stage1a-v1-fixes.md` | The fix author, then V1+ requirements |
| Within 2 working days of a fix reaching `main` | `main` is merged into `stage1a`, then the codemods are rerun, then C1 to C4 run | The writer of the files touched |
| Move days (slices 6 and 7) | A short freeze on the files that move. The day before, `v1-x-fixes` is merged into `stage1a`. After the move commit, `main` is merged again. Fixes that arrive during the freeze wait one day and are ported by hand by the new owner | Packaging calls it; A or B |
| Friday | Packaging reports to the main chat: fixes carried, fixes not carried, branches open (DA section 2, step 5) | Packaging |

### 4.4 Rules for the 1.x side

- Announce the move-day files one week ahead. V1+ requirements plans fixes to those files before or after, not on the day.
- The weld script runs on `main` in report mode from slice 1. A 1.x fix that adds a new `crate::health`, `crate::library` or `crate::sys` call to an Eng-bound file shows up in the report. It is not blocked, but it is listed, so the cut grows by one line, not by a surprise.
- If a fix cannot be applied cleanly, the owner of the file ports it by hand the same week (DA section 2, step 3). Nobody waits silently.
- A 1.x fix that changes sound or load (an audio-path fix) triggers a re-baseline of slice 2's numbers for the affected session (slice 2 risk b).

### 4.5 What does not carry

Changes to `Cargo.toml`, `build.rs` or `.cargo/config.toml` on `main` are rare. Each is ported by hand to the right crate manifest. The list is in `stage1a-v1-fixes.md` too.

---

## 5. The gate: stage 1 checks mapped to slices

The 1a gate is the one in ROADMAP and S1R section 3: tests census, pixel-identical screens, load, `cargo tree` rules, one-hour soak. S1's G1 to G12 are listed below with their 1a form. G4 is removed from stage 1. G5 (delay), G7 (the API is real), G10 and G11 and the command-list parts are 1b.

| S1 gate | In 1a | Taken at | Pass |
|---|---|---|---|
| **G1** all existing tests pass | The census from slice 2 against the final run. Every baseline test exists and passes in its new crate, or is on the retired-or-moved list with a reason. None marked ignored that was not. | Every slice (C1); the final compare in 9 | Same as S1 G1 |
| **G2** the screen is unchanged | 20 picture tests and the six full-window captures against the slice 2 captures | Every slice from 2 (C2); final in 9 | Tolerance zero |
| **G3** the sound is unchanged | The golden renders from slice 2, three runs each, with the multi-core pool on and off | Every slice from 2 (C3); final in 9 | Hashes identical |
| **G5** no added delay | A **sanity check only** in 1a: the `probe` run from slice 2 repeated at slices 6 and 7 and in 9. The full test (E2 criteria, S1 G5) is a 1b gate | Slices 6, 7, 9 | p50, p99 and maximum within the baseline scatter. Not a blocker alone, but a jump stops the merge |
| **G6** same processor load | M3 method, three runs of each row: 4 plain decks, 2, 3 and 4 stem decks with key lock and deck A at +4 percent, effects on and off, multi-core on and off. Yoga, DJ power mode on, release build, same flags as the baseline | Slices 6 and 7 (the moves); the full set in 9 | Mean callback, worst 1-second mean, worst callback each no more than 3 percent (or 0.05 ms) above baseline; late callbacks no higher, and zero for 2 and 3 stem decks; memory within 5 percent; screen never under 30 frames a second. Same numbers as S1 G6 |
| **G7** the API is real | Not in 1a. `combine-api` only holds types | n/a (1b) | n/a |
| **G8** the rules hold | `cargo tree` test; the weld inventory empty for Eng and IO; a search shows no update network code added, no committed weights, no release script in the crates; `cfg(windows)` only in IO and the App | Weld inventory empty after slice 5; `cargo tree` after 7; the test form in 8 | All pass |
| **G9** it keeps going | A one-hour `--soak` on the Yoga with the G6 script plus loads and effect changes | End of slices 6 and 7 (a short form); the full hour in 9 | Zero late callbacks, no memory growth over 5 percent after the first ten minutes, no crash report |
| **G10** it feels the same | The user plays 15 minutes with the X1 and the DB2. This is one short sitting at the gate, not at every slice | 9 | The user says it feels the same |
| **G11** the clock | Not in 1a (T11 is a separate task) | n/a | n/a |
| **G12** written down | A result file `reference/handoff/stage1a-result.md`: raw numbers, baseline and final side by side, the moved-and-retired test list, the final weld inventory (empty), the final `cargo tree` | 9 | Present and checked in |
| 1a extra: one at a time | The installer says "replaces Harvesta X.Y with Z.W"; settings and library files are backed up before an upgrade or downgrade; the version at the start and end of a test run is logged (DA section 6). This replaces the old "side-by-side safety" item. | 9 | Same data folder, mutex, title, install path and exe name as 1.x; nothing is removed that should stay |

The gate also needs the **3-hour gig test** twice in a row before Harvesta 2 replaces 1.x (DA section 5). That is the bar for the whole bench, not the 1a merge. At 1a the bar is the hour-long soak plus the rows above.

---

## 6. After the gate

1. With the user's OK, create the Combine Pro repository and move `combine-api`, `combine-engine` and `combine-io` there as versioned parts. Harvesta uses them through a path or git dependency pinned to a tag. This is a separate small job (S) after the gate [ROADMAP; ARCHITECTURE-platform section 2]. It needs no code change except the dependency lines and the `include_str!` paths that reach `reference/` (which then need a local copy).
2. Delete the re-export shims (section 4.1) in one mechanical commit.
3. Stage 1b starts from the registry, dispatcher and replica on transport and loops (S1R "stage 1b"), after E2 has passed on the Yoga.

---

## 7. Risks, in order

| ID | Risk | Shows up as | What reduces it |
|---|---|---|---|
| R1 | **Speed changes across a crate boundary.** Small functions that were inlined inside one crate are not, unless marked `#[inline]` or the build uses LTO. The sound cannot change (Rust does not reorder floating-point maths), but the load can. | G6 at slices 6 and 7: callback time or late callbacks up | Run G6 at the move slices, not only at the end. If it rises, add `#[inline]` to the few hot small functions, or set `lto = "thin"` or `codegen-units = 1` in the release profile **and** rebuild the baseline with the same setting. Record the choice. |
| R2 | **A 1.x fix lands in a moved file mid-move.** | A merge conflict in `audio.rs`, `engine.rs`, `stemdeck.rs` or `rt.rs` | Section 4: pure move commits, move days, announced a week ahead, the codemods. |
| R3 | **The exe name or install markers change by accident.** Setup finds and removes older copies by the strings "Harvesta PRO" and "harvesta_pro" (install.rs 508 to 513). A package renamed `harvesta` could rename the binary. | The installed exe is not found; Setup removes the wrong file | `[[bin]] name = "harvesta_pro"` explicit; a check in the push check that the exe name and the product strings are unchanged. |
| R4 | **Tests lost or silently ignored** because of a wrong path or a missing helper (S1R M7, M9). | The census count falls | The census is a check at every slice, with a "moved" list. |
| R5 | **The asio build breaks** when its `build.rs` and feature move. | `--features asio` does not build or does not open the DB2 | Run it in slice 1 and again at the start of slice 7. Packaging confirms on the mini PC. |
| R6 | **HV-094's pool** passes raw pointers between worker threads (workpool.rs 28 to 75). | `multicore_renders_the_same_as_one_core` fails; a crash under load | Treat it as a black box: only the thread-start hook changes. Run pool on and off at every slice from 4. |
| R7 | **Start-up order of the new hooks.** The sink, thread hooks, reset hook and data folder must be installed before first use. | Lost early log lines; a worker without priority boost; no DB2 reset | A start-up function in the App that installs all four in one place, with a test that each is set before the audio stream opens. |
| R8 | **The baselines drift** because 1.x changes the audio path during 1a. | Golden hashes differ with no 1a change | Re-baseline on each audio-path fix (section 4.4). Record each in `stage1a-v1-fixes.md`. |
| R9 | **A 1a edit slips into behaviour** (a "tidy-up" in a moved file). | A golden or picture test differs | Move commits carry no edits; review by the other developer; no fix to M10 (event log on the audio thread) or other 1b items inside 1a. |
| R10 | **The estimate is wrong.** Dev has not sized this. | A slice runs past its week | The stop rule (DA section 10): a red week starts with the fix. Re-size after slice 3, when the real count of the 180-call-site rewrite and the test moves is known. |

---

## 8. Questions for Dev, to settle in slices 1 to 3

| ID | Question | My suggestion |
|---|---|---|
| Q1 | Stems in IO (this plan) or in Eng with hooks (S1 4.2)? | IO. No hooks, no `ort` in the engine. |
| Q2 | A data-folder global with a setter, or the `Paths` object? | The global for 1a (no call site changes). The object in 1b. |
| Q3 | `lto` and `codegen-units` for release: keep today's, or change both baseline and build? | Keep today's. Change only if G6 says so. |
| Q4 | Where does the weld script run: PowerShell, as the other tools, or a Rust test? | PowerShell first (quick), a Rust test in slice 8. |
| Q5 | The `release.ps1` test in stems.rs 1404: keep it as a check, or drop it? | Keep it as a push check at the workspace root, not as a unit test in IO. |
| Q6 | Delete the shims at once after the gate, or keep them until the crates move to the Combine Pro repository? | Delete after the gate. |
| Q7 | Does `target-dir` stay `app/target`, or do the three scripts change? | Keep `app/target`. Fewer edits to Packaging's scripts. |

## 9. What this plan did not check

- Dev has not read or sized any of it.
- I did not build anything. Whether the workspace builds with the `windows-gnu` static flags at the root, and whether cross-crate inlining changes the load, are both untested.
- The weld list comes from a scan of `crate::` names, not a compile. A few welds may show only when slice 6 compiles. Slice 3's first task is to rerun the scan (section 1.2 method) on the real branch head and correct this list.
- Test counts (681 against 679) are not settled until the census.
- Lines and counts are from today's `app/src`. A new 1.x file or fix before the bench opens moves them.

## Dev's answers and checks (16 Nov, Harvesta DEV, on rc.56: 94 files and 96.8k lines in app/src)

**Answers:** all seven proposals are accepted, with these conditions.
- **Q1, stems in IO.** The soak and benchmark harness in rt.rs (about lines 1759 to 1830) calls livestems, stems and sys. It must move out of rt.rs, into IO or the App's soak.rs. IO must export the `asio` and `stems` feature booleans as a const, and build_info.rs must read those, because `cfg!` in the App no longer sees IO's features.
- **Q2, a global with a setter.** `cfg(test)` does not reach dependency crates. The test data-folder isolation (c3fd82db) and the other cfg(test) hooks (stretch::with_engine, TEST_STALL_MS) must become runtime calls: `testkit::isolate()` calling `paths::set_data_dir(temp)`, or the HARVESTA_DATA_DIR environment variable.
- **Q3, keep today's lto and codegen-units.** Run `--keylock-bench` before and after slice 6, as an early speed signal ahead of the Yoga G6 run.
- **Q4, PowerShell first, a Rust test in slice 8.** Fine.
- **Q5, keep the release.ps1 test as a push check.** Yes. release.ps1 now builds with asio and stems.
- **Q6, delete the shims right after the gate.** Yes.
- **Q7, keep app/target.** Yes, via `[build] target-dir = "app/target"` in the root .cargo/config.toml (not yet tested).

**Welds missing from the plan:**
1. rt.rs to livestems, stems and sys: the harness above.
2. Modules added since rc.49:
   - clean_dsp, dsp_pick and truepeak: the engine;
   - keydetect: the engine or the App;
   - safe_write: paths;
   - djmode: IO or the App;
   - keylock_bench and build_info: the App.
3. track.rs reaches library (the data folder, hash_str) and keydetect in product code.
4. build.rs now has five jobs: Signalsmith, Rubber Band R3 (third_party/rubberband, GPL, C++17), ASIO, the icon and the commit stamp. Both stretch engines belong in the engine crate. A library crate's `cargo:rustc-link-arg` doesn't reach the exe, so -lmingwex stays in the App's build.rs or the root config.
5. The engine's tests (keylock_tests, the stem tests, rt's test allocator) use cfg(test) helpers inside the crate. They go to the engine crate, with testkit.

**Checked:** the workspace build with the static-link flags. In a scratch workspace with the root config copied, a C++17 library crate built with `cc`, linked into a bin named harvesta_pro, ran with no libstdc++, libgcc or winpthread DLL imports. Not yet tested: the ASIO build and the real split.

**Estimate, revised:** 9 to 10 weeks for one developer on the critical path, up from 8. There are more welds than first listed, slice 6 touches every test that reaches into engine internals, and the 1.x carry-forward load is high: audio, engine, rt and stemdeck changed 11 to 34 times in 10 days. Re-size after slice 3.

## Slice 0 dry run, V2-S1a0 (16 Nov, DEV5; scratch worktree, deleted)

Results: [v2-s1a0-results.md](v2-s1a0-results.md). Slice 0 holds.
- **Workspace:** the workspace root and three empty crates link into the app.
- **Static linking:** the static-link flags work from the root .cargo/config.toml, with no libstdc++, libgcc or winpthread DLLs.
- **Q7:** `target-dir = "app/target"` works.
- **Builds:** the ASIO build works from the root (4 min 36 s), the stems build works, and `cargo test --workspace` passes 774 tests.
- **Timings:** a clean build takes 6 min 23 s; an incremental one 18 s.
- **Disk:** the target dir grows to 8.2 GB after tests.
- **Not tested yet:** the release and sign build, release.ps1 and laptop-run.ps1, and opening the DB2 through the new exe.
