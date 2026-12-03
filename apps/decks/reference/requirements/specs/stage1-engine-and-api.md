> **Changed 15 Nov:** the user chose one Harvesta with no second copy, 2.x private (see ROADMAP.md, "Repository route decided"). Section 2's copy step and task T1 are replaced as described there; the rest of this spec stands, with stage 1a/1b as in stage1-review.md.

# Combine Pro 2, stage 1: the repository, the Combine Engine and the Combine API

Build specification, 14 Nov 2026. A document only: no code was changed, nothing was run. Written for Dev (who builds it) and the V2.0 Planning session (who owns the plan). Names as in [NAMES-v2.md](../NAMES-v2.md).

**Sources.** ROADMAP.md (stage 1 and 2 rows, the Combine API placement); TECH-STRATEGY.md section 2 (the five backbone rules) and section 8 (measurements, the M3 result); ARCHITECTURE-platform.md sections 2, 4 and 5; BACKLOG-v2.md rows V2-060, V2-063, V2-064, V2-088, V2-089, V2-090, V2-091; reference/research/v2/api-and-mcp-design.md; specs/experiments-and-measurements.md (E2 and M2). Code: read-only, from branch rc37-integration. Its head is commit 0519b64 ("Merge branch 'rc37-integration' into v0.5"), the same commit as the head of v0.5, version 0.5.0-rc.43. It includes HV-094 (the multi-core worker pool, commit f2632c2). Every "line" number below is a line in that commit.

**Marks.** [read] = checked in the code at 0519b64. [proposal] = my design, for Dev to confirm. [decision] = the user's words, recorded elsewhere. [open] = needs an answer (section 12). Sizes use the roadmap scale: S = days, M = 1 to 2 weeks, L = several weeks. They are guesses; Dev has not reviewed them.

---

## 0. The stage in ten lines

1. Stage 1 turns a copy of Harvesta 1 into three things: a clean **Combine Engine** library, a **Harvesta** app that sits on top of it, and the first version of the **Combine API**.
2. Nothing new shows on screen. The screen looks the same, the sound is the same, and every old test still passes. That is the gate.
3. What changes is underneath. Today the screen edits a private copy of the engine (the "mirror") and a diff-and-send routine copies the changes to the audio thread. After stage 1 the screen, the X1, MIDI, the keyboard and test scripts all send **commands**, and only commands change state (backbone rules 1 and 4).
4. Every command carries a time (rule 2). "Now" means the start of the next audio block, as today. A command can also say "at this sample", "at this beat" or "at the next bar".
5. The engine publishes a **manifest**: a generated, machine-readable list of every command, state path and event. Docs, test tools and later the Console, scripts, OSC and Combine Assist are generated from it.
6. Stage 1 stays inside one program. The API has three verbs (do, ask, watch) and no network or pipe door yet. Doors, pairing and permissions are stage 2 (V2-090, V2-091). The record of every command that stage 2 needs is kept from the start.
7. The code is split into four crates: `combine-api`, `combine-engine`, `combine-io` and the app `harvesta`. The engine crate has no screen code, no sound-card code and no Windows-only code.
8. The decompiled DSP (`orig_dsp.rs`) is replaced by our own, fitted to measurements. It is the last task, so the proof that the restructure changed no sound is not mixed up with a change of sound.
9. The three gate tests the roadmap names are made concrete in section 10: all existing tests pass, no added delay, the same processor load on the Yoga. Section 10 adds the checks that make them honest.
10. My sizing of the tasks adds up to more than the roadmap's single "L" (section 9). Dev should re-size before this is promised.

**Not in stage 1:** the block graph and delay compensation (stage 5), the Console (stage 2), local pipe and WebSocket doors (stage 2), permissions and the audit log (stage 2), Crate (stage 4), Trellis (stage 3), the network (stages 10 to 12). Harvesta 1 stays the gig program until Combine Pro passes its own gates.

---

## 1. What the code is today [read]

| Fact | Value |
|---|---|
| Crate | One binary crate, `harvesta_pro`, in `app/`. No library, no workspace. 79 source files, 83,834 lines. |
| Engine side (engine, fx, mixer, pattern, looprec, stretch, stemdeck, grid, track, autogrid, transport, outputs, workpool, rt, orig_dsp) | About 16,800 lines. |
| Screen side (app, the ui_ files, widgets, wave, browser_logic, visual_tests) | About 26,400 lines. |
| Tests | 681 test functions (the earlier review counted 664): audio 49, collection 35, x1 32, fx 24, djmode 22, engine 21, and many smaller groups. Plus 20 picture tests in `visual_tests.rs` that compare the screen with reference images. |
| The real-time link (`rt.rs`, 1,625 lines) | The audio thread owns the engine (`RtEngine`). The screen owns a copy, the mirror (`Engine`, behind a mutex). Once per frame `Link::push` compares the mirror with what the audio side is known to hold and sends the differences through a lock-free queue (4,096 slots). `Link::pull` brings the audio thread's newest status back and puts the screen's unfinished changes on top. |
| How the mirror is written | A macro (`synced!`) lists the plain fields: 57 deck fields, 54 engine fields, 13 loop recorder fields, 12 effect-unit fields, 2 effect-rack fields. For each it makes a copy struct, a "changed field" enum and the compare code. Big things (tracks, stems, cues, grids, effect instances, loop buffers, rings) go as 10 hand-written message kinds. |
| Who writes the mirror | The screen and controllers write fields directly, or call methods such as "toggle play" on the mirror. About 120 functions take `&mut Engine` or `&mut Deck`. About 1,600 lines in the screen files read or write engine state. |
| The command vocabularies | Three, side by side. (1) `Ctl` and `Effect` in `keyboard.rs`: about 130 Traktor-style controls (many with a number: hotcue 1 to 8, FX 1 to 4) and eight ways to act on one (set, toggle, press, release, trigger, value, step, reset). Keyboard and MIDI mappings produce these. (2) `Act` in `x1.rs`: the X1's own list (`Key(Effect)`, `Fx(..)`, `Deck(..)`) with `apply()` for the last two. (3) `Action` in `testrun.rs`: the timed test script (`--script`). |
| Where commands are carried out | `ui_controller.rs` (2,935 lines): `apply_key` and its helpers `key_state`, `key_momentary`, `key_trigger`, `key_value`, `key_step` (lines 447 to 1500). They mix engine changes with screen changes (preferences, fullscreen, the library selection, recording). |
| Audio thread | `audio.rs` (5,324 lines): cpal and ASIO, a supervisor that reopens a failed card, Windows priority and keep-awake calls, 21 process-wide statics. HV-094's pool (`workpool.rs`, 179 lines) hands one deck's block to each worker thread; the audio thread takes jobs itself if a worker is late. |
| Decompiled code | `orig_dsp.rs`, 410 lines (section 8). |

---

## 2. Starting point: the Combine Pro repository

### 2.1 What the user decided

- [decision, 13 Nov] "yes, own repository": Combine Pro gets its own repository, started as a copy of Harvesta 1's code (not an empty folder). Step 1 there splits out the engine library and replaces `orig_dsp.rs`. Harvesta 1 then gets fixes only.
- [decision, 13 Nov] Closed and private for now. GPL code may be built in. The user remedies public-release issues on the way to going public (about November 2028); TECH-STRATEGY.md section 7 keeps the list.
- Stem weights are private use only (HV-081): never in the repository, the exe or any release.

### 2.2 Which commit

The user names the commit. Until then, plan against **0519b64** (v0.5.0-rc.43). The copy should be the commit that passes the v1 gate (stage 0, the 3-hour gig), tagged. T1 re-runs the weld inventory (section 3) on the real commit; the lists in this document may shift.

### 2.3 How the copy is made [proposal]

| Step | What |
|---|---|
| 1 | Export the tree of the named commit (an archive, not a clone). Make a new private repository with that tree as one "import" commit. The commit message and a `PROVENANCE.md` name the source repository and commit. |
| 2 | Why not keep the history: the old history holds 85 MB of packed reference pictures and captures, the Craft Anything working files, the release script and the public-release plumbing. A fresh start leaves them behind. The cost is losing `git blame` for old lines; the Harvesta repository stays as the archive for that. |
| 3 | Planning documents stay in the Harvesta repository (reference/requirements) until the user says otherwise. The new repository links to them by path and commit. |

### 2.4 Keep, drop, change

| Item | Decision |
|---|---|
| `app/src` (all 79 files), `build.rs`, `native/hv_asio.cpp`, `third_party/signalsmith` (MIT, its licence files), `vendor/asio-sys` (the patch) | Keep. They are re-homed in section 4. |
| `tools/release.ps1`, and any step that tags, uploads or pushes to `nozinoz/harvesta-releases` | **Drop.** No path from this repository to the public release channel exists. |
| `app/src/update.rs` (self-update, `RELEASES_PAGE`, `LATEST_URL`) and its uses in `install.rs` (lines 157, 282, 743) and `syscheck.rs` (line 215, a network request to the public releases page) | **Remove the network code.** No updater until the Package Manager (stage 9). `install.rs` keeps the setup wizard but loses the "swap in an update" step. |
| Stem weights, ONNX Runtime | Never committed. Keep the `.gitignore` rules (`*.onnx`, `*.ort`, `*.th`, `onnxruntime*.dll`). Add a check script (T1) that fails if such a file is tracked. `stems.rs` keeps loading from the data folder at run time. |
| The ASIO SDK and the bindings made from it | Never committed. Keep the rule and `tools/asio-probe/build-asio.ps1`. |
| `MECHANICS.md` and `mechanics.json` | Copy without the decompiled-address sections for the EQ, the channel filter, the limiter and the dry/wet law. Those sections are the evidence `orig_dsp.rs` was written from; the new code must not be written from them (section 8). Dev decides the cut line; the user's OK is needed to keep the cut sections in a private archive outside the repository. |
| `reference/visual` (regions.toml, golden images, Traktor captures; 233 files) | Keep. The picture tests need them. |
| `reference/fx-measure` (Traktor effect measurements) | Keep. It is the model for the DSP fit (section 8). |
| Craft Anything files in the root (craft.json, feed.json, questions.json, usage.json, build-activity.log, investigation.cany), `reference/handoff`, `reference/brand`, `reference pics`, `pinned`, `capture`, `checks`, `docs` | Not copied by default. T1 looks at each of `pinned`, `capture`, `checks`, `docs` once and keeps only what a test reads. |
| Licence registry | New: `THIRD-PARTY.md` listing each outside source, its version and licence, and for any Mixxx file its licence header (TECH-STRATEGY.md section 8: Mixxx is GPL 2 only and cannot be combined with GPL 3 only or Apache 2.0 code in one program). Stage 1 adds no GPL code except Ableton Link if T11 runs (GPL 2 or later, which combines either way). |
| Private marker | A file `COMBINE-PRO-PRIVATE.md` in the root, and a check (in T1) that the repository's remotes are private and none points at the public releases repository. Harvesta 1's `release.ps1` gets a one-line refusal if it finds that marker (the earlier memo: "add a v2 marker + refusal in release.ps1 when v2 starts"). |

### 2.5 Side-by-side safety (found in the code, must be done before the first run on any laptop)

Combine Pro must be able to sit on the Yoga beside Harvesta 1 without touching it. As copied, it would not. [read]

| Where | What the copy would do | Change |
|---|---|---|
| `install.rs` line 427 | After an install, Setup removes every other copy of "Harvesta PRO" so exactly one remains. It would delete the v1 install. | New product name, install folder, exe name and markers. |
| `datafolder.rs` line 26 (`DATA_DIR`), line 42 (env var `HARVESTA_DATA_DIR`) | Uses `%APPDATA%\Harvesta` and migrates the older folder name. It would read and write the v1 settings and collection. | New data folder (proposal: `%APPDATA%\CombinePro`), new env var, migration code removed. An import of v1 settings is a user action later, never automatic. |
| `install.rs` lines 12, 13, 173, 276, 369 | `C:\Program Files\Harvesta`, `harvesta_pro.exe`, the scheduled task `\Harvesta PRO\Reset Xone DB2`, the Settings > Apps entry, `%LOCALAPPDATA%\Harvesta` | New names throughout. |
| `single.rs` lines 117, 119 | The single-instance mutex and the window title prefix "Harvesta PRO v". The two programs would refuse to run together, or one would close the other. | New mutex, window class and title. |
| `Cargo.toml` | Package `harvesta_pro` | New package names (section 4). |

Proposed names: product "Combine Pro", exe `combine_pro.exe`, install folder `C:\Program Files\Combine Pro`. The user decides (section 12, U3).

---

## 3. The welds to cut

A weld is a place where engine-side code depends on screen code, on app settings, on a Windows-only module, or on egui. I rebuilt the dependency map from the code (every `crate::` reference in the 79 files, separating test code from product code).

### 3.1 The earlier review, checked

The earlier count of "about 8 welds" was the right size but three of its four named examples are now test code only. [read]

| Earlier claim | Today |
|---|---|
| `outputs.rs` calls `ui_master` | Only in tests: `outputs.rs` lines 1051, 1054, 1065 (the test of the saved mixer settings uses `ui_master::mixer_kv` and `load_mixer_kv`). The real weld behind it: the engine's own settings (de)serialiser lives in the screen file `ui_master.rs` (lines 98 to 170). See W16. |
| `pattern.rs` uses X1 code | Only in one test, line 810 (`crate::x1::{Act, FxAct, FxParam, apply, fx_value}`). The real issue: `Act` and `apply` live in the X1 hardware file. See section 5. |
| `track.rs` uses app settings | Only in one test, line 1136 (`crate::app::Settings::from_text`). The real weld in `track.rs` is its use of the library's data folder and hash (W15). |
| `wave.rs` uses deck-screen constants | True (lines 427, 429 use `ui_deck::ZOOM_STEP`) but both files are screen code. The weld that matters is the other way round: `library.rs` calls `wave.rs` (W9). |
| `egui` in `library.rs`, `stemdeck.rs`, `nistem.rs`, `wave.rs` | True, plus `keyboard.rs` and `tags.rs` (W10). |

### 3.2 The welds (product code)

| ID | File and line | Depends on | Fix | Task |
|---|---|---|---|---|
| W1 | `midi.rs` 311 | `ui_controller::Hub::global().midi_ping()` | The device hub (`Hub`, `learn_into`, the status structs) leaves `ui_controller.rs` and becomes a `devices` module in the app. `midi.rs` reports activity through a callback it is given. | T3 |
| W2 | `rig.rs` 654, 662 | `ui_controller::learn_into` | Same move as W1. | T3 |
| W3 | `pregig.rs` 799 | `ui_controller::Hub::global().status().x1.detail` | Same move; `pregig` is given the status by the caller. | T3 |
| W4 | `syscheck.rs` 189, 215 | `ui_controller::{X1_PID, X1_VID}`; `update::LATEST_URL` | X1 ids move to the X1 module. The update request is deleted (section 2.4). | T1, T3 |
| W5 | `collection.rs` 1629, 2261 | `x1::import_tsi`; `app::saving_allowed` | The Traktor mapping-file reader (`tsi_*` functions, `base64_decode`, `be32`) becomes a `tsi` module used by `x1`, `midi` and `collection` (see W8). "Saving allowed" becomes a flag passed to the code that saves. | T3 |
| W6 | `dropin.rs` 33 | `app::deck_name` | Deck names (A to D) move to a small shared function in the engine crate (`Deck::letter`). | T3 |
| W7 | `x1.rs` 2033 | `app::Settings::file()` | The data folder is passed in (W15). | T3 |
| W8 | `midi.rs` 536 | `x1::{base64_decode, be32, tsi_chunks, tsi_string, tsi_value}` | The same `tsi` module as W5. | T3 |
| W9 | `library.rs` 725, 1227 | `wave::column` (the overview stripe), `wave::fmt_time` | `Col`, `column` and the stripe maths move to `track` (engine crate). `fmt_time` moves to a plain text-format helper. | T3 |
| W10 | `library.rs` 9, 34 to 36, 199, 945; `stemdeck.rs` 17, 34, 52, 260 to 271; `nistem.rs` 21; `tags.rs` 139 to 143; `keyboard.rs` 7, 738 | `egui` (`Color32`, `Context`, `ColorImage`, `Key`, `Modifiers`) | A plain `Rgb` colour type replaces `Color32` in the engine side. Scan and analysis jobs take a "repaint" callback instead of an `egui::Context`. `tags::decode_image` returns plain RGBA bytes. `Combo::from_event` (keyboard shortcuts from egui events) moves into the app. | T3 |
| W11 | `audio.rs` 3030, 3051, 3073 | `install::db2_reset_installed`, `install::reset_db2` (Windows setup code) | The audio supervisor is given the reset hook when it starts. | T3 |
| W12 | `install.rs` 157, 282, 743 | `update` | Removed with the updater (section 2.4). | T1 |
| W13 | `engine.rs` 1608 | `recorder::set_lr_on` (a process-wide flag set from inside the engine's render) | The engine sets a field; the audio side reads it. No call from the engine into the recorder. | T3 |
| W14 | `workpool.rs` 113 | `sys::boost_audio_thread` (Windows priority calls) | The pool is given a "thread start" hook; `combine-io` supplies the Windows one. | T3 |
| W15 | `track.rs` 244, 321, 352 | `health::event`; `library::data_dir()`; `library::hash_str` | The data folder and a "paths" object are passed in. `hash_str` moves to the engine crate. The event log is a small interface the app installs (section 4.4). | T3 |
| W16 | `ui_master.rs` 98 to 170 (`mixer_kv`, `load_mixer_kv`, `apply_audio_kv`); `app.rs` 1131 (`apply_settings`), 1645 (`Settings`) | The engine's own preferences are saved and loaded by screen code. `apply_audio_kv` sets the audio module's process-wide statics (`set_preferred_rate`, `set_driver`, `set_preferred_buffer`, `set_fallback`). | An `EngineConfig` with its own text form lives in the engine crate and is the only place engine preferences are (de)serialised. The audio settings become a struct handed to the audio system. | T3 |
| W17 | `engine.rs` 119, 457, 484, 498; `rt.rs` 83 | `Deck.lib_idx`: an index into the screen's track list, kept inside the engine and synced to the audio thread | An opaque `source` number the engine stores and never interprets; the app maps it. | T3 |

### 3.3 Test-only welds (move with the tests, section 4.5)

`audio.rs` 4758 to 4763 (`ui_settings::latency_columns`, `reported_text`: pure helper functions, move them to `combine-io`); `outputs.rs` 1051 to 1065; `pattern.rs` 810; `track.rs` 1136; `sync_tests.rs` 438 to 658 (`ui_master`); `rig_tests.rs` and `rig_rehearsal.rs` (`ui_rig`, `ui_prefs2`, `visual_tests`: these stay in the app).

### 3.4 Other things that stand in the way

| Item | Why it matters | Task |
|---|---|---|
| Process-wide state: `audio.rs` 21 statics, `recorder.rs` 9, `track.rs` 9, `sys.rs` 8, `rt.rs` 6, `health.rs` 4, `witness.rs` 4 | "One state" and two engines in one process (an offline host next to the live one, tests, later a Console process) do not go together. Keep statics only for true singletons: the device registry, the audio-thread slot, the event log. Turn settings-like statics into fields of a config struct. | T3 |
| Windows-only code in engine-side files | `audio.rs` (12 `cfg` blocks), `sys.rs` (47), `recorder.rs`, `db2.rs`, `power.rs`, `stemjobs.rs`, `crash.rs`, `witness.rs`, `devprobe.rs`. Good news: nearly all already have a `cfg(not(windows))` fallback. The engine crate itself needs none. | T4 |
| Engine behaviour that lives in the app | `cruise.rs` (Cruise mode) drives faders from the screen frame. It stays in the app as a client that sends commands (section 5). | T6 |
| `Engine` fields are all `pub`, and `Arc<Mutex<Engine>>` is locked once per frame in `app.rs` (7 places), `ui_controller.rs`, `ui_rig.rs` and 25 times in `visual_tests.rs` | Nothing stops a screen function writing engine state. Section 5.6 uses the compiler to find every write. | T6 |

---

## 4. The target layout

### 4.1 The crates [proposal]

| Crate | What it is | May depend on | Must not contain |
|---|---|---|---|
| `combine-api` | The contract: command envelope, time types, ids, scopes, error codes, the manifest structures, the API version. Small. The Combine Kit, a Console process and scripts will depend on this and nothing bigger. | `serde` (and `serde_json`) only | Any sound, device, screen or file code |
| `combine-engine` | The Combine Engine: decks, mixer, effects, stretch, stems playback, track loading and analysis, the command registry and dispatcher, the host (real-time link, state snapshots, scheduler), the replacement DSP. Runs headless; an offline host renders without a sound card. | `combine-api`, symphonia, rustfft, rtrb, triple_buffer, the Signalsmith C++ (build script); `ort` and `flacenc` behind the `stems` feature | egui, eframe, cpal, windows-sys, any `cfg(windows)` |
| `combine-io` | Everything that touches the operating system on behalf of the engine: the sound card (cpal, ASIO), the audio supervisor, thread priority and keep-awake, the recorder's writer, the stem child process, the log-file writer, crash and witness tools. Windows code lives here and in the app. | `combine-engine`, `combine-api`, cpal, windows-sys | egui, screen code |
| `harvesta` | The app: the screen, the browser, preferences, the X1, MIDI and keyboard controllers, the library (until Crate, stage 4), setup and install, the splash, the test runs. In the roadmap this is Harvesta 1's screen running on the new engine; it becomes Harvesta 2 as later stages add to it. | all of the above, eframe, rfd, image, ureq, windows-sys | Direct writes to engine state |

Rules, checked by an automated test that reads `cargo tree` (a gate item, section 10): `combine-api` has no dependency on the others; `combine-engine` has no egui, eframe, cpal or windows-sys anywhere in its tree; `combine-io` has no egui; only `combine-io` and `harvesta` have `cfg(windows)` code. A non-Windows `cargo check` of `combine-api` and `combine-engine` is a free extra, not a gate (the user's decision 3 in TECH-STRATEGY.md section 6: no clean-up for portability yet).

One workspace at the repository root. The `.cargo/config.toml` (static libstdc++ for the windows-gnu build) moves to the workspace root. The `build.rs` for Signalsmith goes with `combine-engine`; the ASIO native code (`hv_asio.cpp`, `asio` feature) goes with `combine-io`.

### 4.2 Where every file goes

`Eng` = `combine-engine`, `IO` = `combine-io`, `App` = `harvesta`, `API` = `combine-api`.

| File (lines) | To | What changes |
|---|---|---|
| engine.rs (2,792) | Eng | `lib_idx` becomes an opaque `source` (W17). `set_lr_on` call removed (W13). Fields stay readable; writes only through commands (section 5.6). |
| fx.rs (3,589) | Eng | Uses the replacement DSP (T12). Nothing else. |
| pattern.rs (882) | Eng | Test at 810 moves to use the engine's command list instead of `x1::apply`. |
| mixer.rs (595) | Eng | Uses the replacement DSP (T12). |
| looprec.rs (356), stretch.rs (429), grid.rs (582), autogrid.rs (358), transport.rs (1,390), outputs.rs (1,068), workpool.rs (179) | Eng | W14 (pool hook). `outputs.rs` tests change (section 3.3). `transport.rs` is the deck's CUE, loop and MOVE logic: it is where most command handlers will live. |
| stemdeck.rs (911), nistem.rs (712) | Eng | `Color32` becomes `Rgb` (W10). |
| track.rs (1,629) | Eng | Paths and event log passed in (W15). Takes the overview stripe maths from `wave.rs` and the analysis functions from `library.rs`. |
| stems.rs (1,189) | Eng, behind the `stems` feature | The HT-Demucs job. Loads weights from the data folder at run time; nothing committed. |
| rt.rs (1,625) | Eng | Becomes the host: queue, scheduler, snapshots, replica (section 5). The `synced!` macro is replaced (section 5.7). |
| orig_dsp.rs (410) | Eng, then deleted | Replaced in T12 (section 8). |
| New: `analysis` | Eng | From `library.rs`: stripe, auto gain, loudness, `AnalysisResult`, `result_of`, `analyse_all` (lines about 700 to 1000). Jobs take a repaint callback. |
| New: `diag` | Eng | From `health.rs`: the event function, `Stats` (the audio thread's counters) and `take_events`. The file-writing thread goes to IO. |
| New: `config` | Eng | The engine preferences and their text form (W16). |
| New: `host`, `registry`, `dispatch`, `timeline` | Eng | Sections 5 to 7. |
| audio.rs (5,324) | IO | W11 (reset hook). Settings struct instead of statics (W16). Test helpers from `ui_settings` move in (section 3.3). |
| sys.rs (1,694), db2.rs (246), power.rs (504), stemjobs.rs (338), crash.rs (279), witness.rs (262) | IO | As is. |
| recorder.rs (737) | IO (writer, capture rings) and App (`music_folders`, `refusal`, `default_folder`: they need the library's `Entry`) | Split at the library boundary. |
| health.rs (580) | IO (log-file thread) and Eng (`diag`) | Split. |
| library.rs (1,616) | App (the track list, `Entry`, scanning, data-file helpers) | The analysis half leaves for Eng; egui colour goes (W9, W10). It stays in the app until Crate replaces it (stage 4). |
| collection.rs (3,168), browser_logic.rs (1,644), dropin.rs (372), tags.rs (148), datafolder.rs (897), safe_write.rs (160) | App | W5, W6, W10. |
| keyboard.rs (1,554), traktor_commands.rs (685), midi.rs (1,207), x1.rs (4,057), rig.rs (1,005), pregig.rs (1,591), devprobe.rs (437), tsi_export.rs (536) | App (a `controllers` and `devices` area) | `Act` and `Effect` stop being the command layer (section 5.5). `tsi` module split out (W5, W8). X1 hardware code stays Windows-gated in the app. |
| app.rs, ui_browser.rs, ui_controller.rs, ui_deck.rs, ui_devices.rs, ui_dialogs.rs, ui_main.rs, ui_master.rs, ui_prefs2.rs, ui_rig.rs, ui_settings.rs, ui_x1map.rs, widgets.rs, wave.rs, layouts.rs, gpu.rs, winstate.rs, frameprof.rs, cruise.rs, soak.rs, testrun.rs, session_end.rs, splash.rs, single.rs, setup.rs, install.rs, syscheck.rs, djmode.rs, update.rs (removed) | App | The screen and its helpers. They send commands and read state; W1 to W16 done. `testrun.rs` becomes the first in-process API client (section 5.8). |
| Tests: sync_tests, sync_real, keylock_tests, grid_exp, grid_verify | Eng | They test engine behaviour. `sync_tests` loses its `ui_master` helper use. |
| Tests: visual_tests, rig_tests, rig_rehearsal | App | Need the screen. |

### 4.3 Dependencies move with their users

Each outside dependency in `Cargo.toml` goes to the crate that uses it: cpal, windows-sys and `cc` for ASIO to IO; symphonia, rustfft, rtrb, triple_buffer and the Signalsmith build to Eng; eframe, rfd, image, ureq to App (sha2 is used only by `update.rs`, so it goes with the updater); `ort` and `flacenc` to Eng behind `stems`.

### 4.4 How the engine reaches the outside [proposal]

| Need | How the engine crate gets it |
|---|---|
| Data folder and file paths | A `Paths` object passed when the engine host is made. No hidden global. |
| The event log (`health::event` is called from about 180 places) | `diag::event` writes into a lock-free ring owned by the engine crate; the app or IO crate drains it into the log file. Same calls, no dependency on the app. |
| Audio-thread priority (workpool) | A `ThreadHooks` interface the app hands in; IO provides the Windows version. |
| "Repaint the screen" after a scan or analysis | A callback. |

### 4.5 Order of the moves

First cut the welds inside the single crate (T3), because the compiler then proves each cut. Then split the crates (T4), which becomes mostly moving files and fixing visibility. Never do both in one commit. After each of T3 and T4 the full test suite, the picture tests and the golden renders (section 10) must be unchanged.

---

## 5. The command list and the state

### 5.1 The rule (TECH-STRATEGY.md section 2, rules 1, 2 and 4)

One state. It changes only by commands. Every command says when. Engine, screens, controllers and scripts talk by messages, even inside one program. [decision]

### 5.2 What exists today and what is missing

| Today | Gap |
|---|---|
| The audio thread owns the true engine; the screen's mirror is a predicted copy; changes travel as field differences once per frame. | The screen changes the mirror by writing fields. The differences carry values, not intent ("playing is now true", not "toggle play"), so the audio thread cannot refuse, log or time them. Positions are patched with a `catch_up` rule because the screen's copy is up to a frame stale. |
| X1, keyboard and MIDI already produce `Effect` and `Act` values. | They are applied by screen code that also changes screen state (section 1). The screen's own widgets bypass them and write fields. |
| The test script (`--script`) applies its own `Action`s to the app. | A third vocabulary. |
| Big objects are made off the audio thread and handed in inside messages; replaced objects come back on a second queue. | Good. Keep it (rule: the audio thread never locks, allocates or reads files). |

### 5.3 The design [proposal]

| Part | Job |
|---|---|
| **Client** | Anything that wants a change: the screen, the X1, MIDI, keyboard, the test script, later the Console, scripts, OSC, Combine Assist. A client submits a **command**. It reads **state**. |
| **Registry** | The one table of commands, state paths and events. Each entry is declared once (section 5.7) and carries its name, parameter types, units, ranges, help text, timing class, scope, and flags. The manifest (section 7) is generated from it. |
| **Dispatcher** | One entry point, `submit`, that any thread may call. It checks the command (known, parameters in range, time sensible), stamps it with a sequence number and the send time, writes it to the **command log** (a ring of the last N commands with their times: the seed of stage 2's flight recorder and audit log), and passes it on. It has one place for the gig-lock and scope check (stage 1: allow everything, but the hook is in place and tested). |
| **Host** | Owns the real-time link: the lock-free queue to the audio thread, the snapshot coming back, the trash queue, the scheduler's input. Replaces most of `rt.rs`. |
| **Audio thread** | Owns the true state (`RtEngine`). At the start of each block it takes the queue, applies each command with the same handler functions the predicted copy uses, renders, and publishes a snapshot. |
| **Replica** | The non-real-time copy the screen reads, kept inside the host, not in the app. A command submitted by the screen is applied to it at once, so the screen sees its own change in the same frame (as the mirror does today). Each frame the audio thread's snapshot overwrites the status fields and the commands still in flight are applied on top (as `Link::pull` does today). |

Three rules keep it honest:

1. **A handler either runs in real time or is prepared.** A real-time handler runs unchanged on both the replica and the audio thread, and must not lock, allocate or read files. A prepared command is one where the host first makes a big object off the audio thread (decode a track, build an effect instance, make loop buffers, make the stems' stretchers) and then sends it inside an internal message, exactly as `Cmd::Track`, `Cmd::FxProc`, `Cmd::LoopBufs` do now. The registry marks which each command is. The existing allocation-watching test tools in `rt.rs` tests are run over every real-time handler to prove it.
2. **Clients never hold a mutable engine.** The screen is given `&Engine` for reading and a command submitter for writing. See 5.6.
3. **Continuous controls are latest-value-wins.** A fader dragged by the mouse sends many values per frame. The submitter keeps only the newest per target per block (rate class "continuous" in the registry), so the 4,096-slot queue cannot be flooded. This matches the field differences, which already coalesce to one per frame. Discrete commands (a button press) are never dropped or merged.

### 5.4 The command envelope [proposal]

| Field | Meaning | Stage 1 |
|---|---|---|
| name | The registered command, `namespace.noun.verb` | Yes |
| parameters | Typed, with units; the target (deck, effect unit) is a parameter | Yes |
| when | now; at frame (sample); at beat; next boundary (beat, bar, phrase, "in N beats") | All four |
| deadline and late policy | If the engine cannot apply it in time: apply late, drop, or refuse. Default for musical actions: drop. The result says which happened. | Yes |
| source | Client id and class (hand, Trellis, script, other client, assistant). The priority order from the API design: hand, then Trellis, then script, then other, then assistant. | Field present; screen and controllers are "hand" |
| group | An undo group id | Field present, unused until later |
| sequence, send time | Added by the dispatcher | Yes |

"Now" means the start of the next audio block, as today. That keeps the sound and the delay as they are for everything that exists now.

### 5.5 What happens to `Ctl`, `Effect`, `Act` and `Action`

| Today | Becomes |
|---|---|
| `Ctl` + `Effect` (keyboard.rs) | The **mapping vocabulary** of the Harvesta app: what a key or a MIDI control means in Traktor terms. It stays in the app. A thin translator turns each `(Ctl, deck, Effect)` into one registered command (for example "play, toggle" becomes the deck transport command with the deck as parameter). Controls that are screen-only (fullscreen, tooltips, show values, browser maximise) become `harvesta.*` commands registered by the app. The translator is one table, so a test can check that every `Ctl` maps to a command or is marked screen-only. |
| `Act` + `apply` (x1.rs) | The X1's `Mapper` keeps producing its own events, then translates the same way. `Act::Fx` and `Act::Deck` stop having their own `apply` against the engine. |
| `Action` (testrun.rs) | Becomes a thin parser from script lines to commands. It is the first in-process API client and the template for scripts (V2-087). |
| `key_state`, `key_momentary`, `key_trigger`, `key_value`, `key_step` (ui_controller.rs 509 to about 1500) | Split. The engine part (most of it: `deck.toggle_play()`, `sync_deck`, `set_flux`, kill switches, FX unit changes, loop and hotcue calls) moves into command handlers in `combine-engine`. The screen part (preferences, the library selection, fullscreen, recording) stays in the app as `harvesta.*` handlers. |
| `cruise.rs` | Stays in the app as a client. Each frame it submits commands (crossfader and fader moves) instead of writing fields. |

### 5.6 Moving the writes: the compiler finds them [proposal]

The plan keeps the screen's roughly 1,600 reads untouched and changes only the writes.

1. Change screen functions from `&mut Engine` and `&mut Deck` to `&Engine` and `&Deck`, plus a handle to the command submitter. Rust then refuses every direct write. The compiler's error list is the work list (about 120 functions to start with). No grep is needed and nothing can be missed.
2. For each error, replace the write with a command submission. Where the screen called a method that changed state (`toggle_play`, `cue_down`, `sync_deck`, `load`), the method becomes the handler of a command and the screen submits the command.
3. Do it one command family at a time (5.9) so every merge keeps the app working and looking the same.

### 5.7 The hand-written mirror is replaced [proposal]

Today the `synced!` macro lists 138 plain fields and produces the copy struct, the changed-field enum and the compare code; ten more message kinds are written by hand. After stage 1 there is one declaration per field and per command, in one table per namespace, and the table produces everything:

| Produced from one declaration | Used by |
|---|---|
| The state path and its getter (for ask and watch) | The API, tests |
| The setter command, for fields clients may set | Screen, controllers, scripts |
| The status copy for the snapshot, for fields only the engine sets (play position, meters, the dropped-frame counter, recorder frames) | The audio thread's publish step |
| The manifest entry: type, unit, range, help text, access class, rate class | Docs, tests, later OSC and Combine Assist |
| The reconcile rule: how an in-flight command is applied on top of a fresh snapshot | The replica |

Each field gets one **access class**, which the current code leaves implicit: `config` (a preference a client sets, saved), `control` (a live control a client sets), `status` (set only by the engine). Today any field in `DeckVals` can be written by both sides; the status class removes that. The play position becomes status plus the commands that seek.

Whether the table is a declarative macro (as `synced!` is) or a derive is Dev's call; the constraint is one declaration site per command. About 130 plain fields generate their setters; about 60 to 80 actions (play, cue, loops, beat jump, sync, load, eject, hotcue set and delete, grid edits, loop recorder buttons, FX unit moves, master set) are written by hand. The true count is a T5 deliverable, from the 130-odd `Ctl` entries plus the field tables.

### 5.8 The test script and the soak runs

`--soak` and `--script` must keep working (the M3 method and every Harvesta 1 test window rely on them). They keep their command-line form and log lines; only their inside changes to submit commands. The `script_state` log lines and the health log fields (`busy_sum_ns`, `busy_max_ns`, `late`) are kept as they are.

### 5.9 Order of the migration: command families (T6 steps)

Each step: declare the commands, move the handler code into the engine crate, make the screen and controllers submit, delete the matching field-difference code, then run the checks in section 10.

| Step | Family | Includes |
|---|---|---|
| 6a | Deck transport | play, cue, CUP, reverse, flux, seek (a seek carries the target and a "keep beat phase" flag, replacing the `catch_up` rule), tempo, range, bend, sync, master, key lock and key shift, beat jump, tick |
| 6b | Loops, hotcues, cues, grid | loop set, in, out, size, move, active; hotcue set, delete, trigger; cue and grid edits (these are prepared commands: the cue list and grid are handed in whole) |
| 6c | Mixer | deck gain, EQ, kills, filter, volume, pan, phones cue, crossfader side, mixer FX; crossfader, curve, auto fade; master volume, limiter, headroom, Maximizer, routing, mixing mode, output map, EQ and filter type |
| 6d | Effects | unit mode, routing, on, dry/wet, effect selection (prepared: the effect instance is made off the audio thread), knobs, buttons, slot on, Pattern Player controls, deck assignment |
| 6e | Loop recorder, clock, stems | loop recorder buttons and values, Master Clock bpm and bend, stem mutes, stem filter and FX send, stem deck on and off |
| 6f | Loading | `deck.load` and eject (prepared: decode, key-lock stretchers, stems), preview player. This is the first command with a job (section 7.5). |
| 6g | Configuration | the `config` fields (preferences the engine holds), recorder and aux ring plumbing as internal messages |

After 6g the field-difference code (`Link::push`, `DeckVals::diff`, `Edit`) is deleted. Until then both run side by side, with the old path switched off one family at a time.

### 5.10 Two points for Dev to settle (T5)

- **Which position does a handler use?** Today the screen computes a jump from its own stale position and the `catch_up` rule fixes it. In the new design a handler running on the audio thread uses the audio thread's own, current position. That is more correct but is a change in behaviour for cue, loops, beat jump with QUANT, SYNC and Flux hand-back, which are the gig-critical actions. Proposal: audio-thread position everywhere except an absolute seek (a drag on the waveform), which carries its target. The golden renders and the sync tests (`sync_tests`, `sync_real`, `keylock_tests`) are the safety net. See risk R1.
- **How do other threads submit?** `rtrb` is one-producer. Several threads (screen, X1 thread, MIDI thread, script) must submit. Options: a short lock among producers only (never the audio thread), or a many-producer queue. In stage 1 controller input still arrives on the screen's thread (as now), so the choice does not change the delay. E2 (specs/experiments-and-measurements.md, variant B) was meant to measure this and has no result yet.

---

## 6. One timeline

### 6.1 What exists

The engine has a frame counter (`RtEngine.frames`, `Snap.frames`), the Master Clock (`clock_bpm`, `clock_bend`, `fx_clock` in beats) and each deck's own beat grid. Time stamps exist only as the frame count a screen position was based on (`Cmd::Pos(.., Some(at))`).

### 6.2 What stage 1 adds [proposal]

| Item | Content |
|---|---|
| Engine time | A frame counter in output samples, monotonic for a run. When the sound card is reopened (the supervisor does this) the counter continues; the stream's sample rate may change, so the count carries an **epoch** that increases at each reopen. Commands name an epoch; one that names an old epoch is dropped. [open for Dev: whether to count in a rate-independent tick instead] |
| Tempo map | One tempo and a beat origin (the Master Clock). The structure is a list so later stages can add changes, but stage 1 uses one entry. |
| Scheduler | A fixed-size, pre-allocated sorted list of future commands inside the audio thread. A block is split at the frame of each due command, so a command with an exact frame takes effect on that frame. When no command is scheduled inside a block, nothing is split and the output is bit-identical to today's. |
| Conversions | Frame to beat and beat to frame through the tempo map; "next bar" is resolved at block start. |
| Reporting | Each output reports its delay (the audio system already reads driver latencies: HV-060). The snapshot carries them. |
| Clock compatible with Ableton Link | T11, see below. |

### 6.3 Ableton Link (V2-063, v2 part) [proposal]

The roadmap puts a Link-compatible clock into stage 1 and adds, as a refinement, the gate "the clock passes Ableton's 3 ms alignment test, including a change of output latency" (IR-089). IR-090 names `rusty_link` (GPL 2 or later) with a small shim of our own for Link Audio. The cost is a C++ build step on the windows-gnu toolchain. T11 does it, separately from the rest, with a single switch. If it is not finished the other gates still stand (section 12, U4).

---

## 7. The Combine API for stage 1 (V2-088, V2-089)

In process only. No pipe, no WebSocket, no pairing: those are V2-090 and V2-091 at stage 2.

### 7.1 Three verbs

| Verb | Meaning | Stage 1 form |
|---|---|---|
| **do** | Send a command | `submit(command)`. Returns an acknowledgement: accepted, refused (with a reason code), or later "applied" / "dropped" with the frame it took effect. |
| **ask** | Read state | `ask(path)` returns a value from the newest consistent snapshot. `ask` of a list prefix returns a subtree. Cheap: a copy of what the host already holds. |
| **watch** | Be told | `watch(pattern, max_rate)` gives a stream of events. Stage 1 events: state changes (found by comparing successive snapshots, at most 60 a second for positions and 30 for meters, and asked for by name), `deck.loaded`, `deck.ended`, `engine.beat`, `engine.overload` (a late callback), `job.progress`, `job.done`. |

### 7.2 Names

| Thing | Rule | Stage 1 examples (in words) |
|---|---|---|
| Namespace | Lower case, one word, owned by one module | `engine`, `deck`, `fx`, `looprec`, `harvesta`, `system` |
| Command | `namespace.noun.verb`; the target is a parameter | "deck, play, toggle" with deck = 2 |
| State path | Reads like a path: namespace, thing, property | "deck 1 position", "engine clock tempo" |
| Event | `namespace.noun.happened` | "deck 1 loaded" |
| Parameter | Typed; unit and range in the manifest; times always say samples, beats or seconds | filter amount 0 to 1; position in samples |
| Stability | A name never changes meaning; a changed meaning gets a new name and the old one is marked deprecated | |

Stage 1 namespaces: `engine` (clock, mixer, master, limiter, routing, preview, recorder feed), `deck` (the four decks: transport, cues, loops, mixer strip, stems), `fx` (units, effects, Pattern Player), `looprec`, `system` (version, manifest, mode, command log), and `harvesta` (the screen-only controls). Decks and effects are registered by the engine crate for now, because they are still inside the engine; stage 5 moves deck and effect commands to the blocks that own them, which is why names carry the namespace and the targets are parameters. `crate`, `trellis`, `script`, `block.*` and `hub` appear in later stages.

### 7.3 Versions

| Level | Rule |
|---|---|
| API version | Major.minor. Stage 1 publishes **0.1, every command "preview"**. The Console (stage 2) is the first outside client and will find mistakes; 1.0 and "stable" are set at the stage 2 gate. [open, U5] |
| Per command | `since`, `deprecated` (with replacement), `stability`. Additions only inside a major version. |
| Unknown | Unknown fields ignored; unknown command is a clear error; a client built for a newer API gets a clear refusal, not a guess. |
| Manifest | Has a content hash, so a client can cache it and ask "has it changed". |

### 7.4 Time, deadlines, rates, undo

As in 5.4. Rate classes: **continuous** (latest value wins, one per block), **discrete** (token bucket per client; stage 1 uses a very high limit so nothing is throttled, the mechanism is tested), **job** (returns a job id). Undo groups: the field exists; undo itself is not built in stage 1.

### 7.5 Jobs

A long task returns a job id at once; progress and completion arrive as events; the client can cancel. Stage 1 implements it for `deck.load` (decode and stem preparation) only, because it is needed now. Analysis and exports follow with Crate.

### 7.6 The never-exposed list is enforced where it can be

| Never | How stage 1 makes it true |
|---|---|
| The audio thread, its buffers, its locks | Clients hold no reference to it. The only way in is `submit`. |
| A command that deletes, moves, renames or writes into a music file | No such command exists. A test lists the registry and fails if a command name or a parameter looks like a free file path for writing. |
| Free file paths | `deck.load` takes a track reference, not a path the client may write to. The recorder start takes a folder the user chose in the app. |
| Install, update, remove modules; pairing; scope grants; turning the gig lock off | Not in the registry. |
| Secrets | None exist yet. |
| Block internals not in a declared control list | Applies from stage 5. |

### 7.7 Scopes and the gig lock: hooks only

The registry carries `scope` (observe, control, library, admin), `gig_safe` and `writes_library` on every command. The dispatcher calls one policy function for every command. In stage 1 the policy allows everything; a test proves the function is called for every command that passes through, so stage 2 only has to replace it (V2-091).

### 7.8 The manifest (V2-089)

| Part | Content |
|---|---|
| Per command | name, namespace, owner, help text (plain sentences), parameter list with types (JSON Schema), units and ranges, result type, scope, timing class, `gig_safe`, `writes_library`, undoable, rate class, real-time or prepared, `since`, `deprecated`, `stability` |
| Per state path | path, type, unit, range, access class, update rate class |
| Per event | name, payload type, maximum rate |
| Whole | API version, engine version, content hash |

**How it is generated.** From the registry, not written beside it. A command-line step (a `cargo xtask`, so the engine crate itself needs no serde) loads the registry and writes `manifest.json`. Generated from the manifest in stage 1: reference docs (Markdown and a web page), the per-command property tests (every command rejects an out-of-range value), and a coverage report. Generated in later stages: script bindings and type hints (V2-087), the OSC address list (V2-092), MCP tools (V2-093), pairing text, the Package Manager's compatibility report.

**Checks that run on every build (the V2-088 rule, made automatic):**

| Check | Fails when |
|---|---|
| Screen coverage | Any command the screen, X1, MIDI, keyboard or script can submit is missing from the manifest, or any `Ctl` has no command and is not marked screen-only |
| No back door | Any file in the app crate calls a state-changing engine method directly (the compiler already refuses this after 5.6; the test also scans for it) |
| Stability | A command's meaning changed without a new name (compare with the last released manifest) |
| Help text | A command or state path has no help text |

---

## 8. The decompiled DSP: replace `orig_dsp.rs`

### 8.1 What it covers today [read]

| Item (orig_dsp.rs) | Used by | Role |
|---|---|---|
| `table_gain`: a gain table, 60 steps per octave over 2,400 steps | everything below | Maps a position to a gain |
| `ClassicEq` and `classic_eq_gain`: the three-band EQ, two cascaded filter stages, gains from -24 to +12 dB, gains glide over 128 samples | `engine.rs` (two instances per deck: `classic`, `classic_dry`; lines 234, 251, 352, 360, 1462) and `eq_db` (line 80) | The Classic EQ type |
| `ZFilter`, `zfilter_coef` and the `ZF_*` constants: the channel filter's knob law and filter | `engine.rs` 1464, 1503; `fx.rs` 2348, 2376 (mixer effect Z filter) | The Z channel filter. **Also the knob law of the Ladder and Xone filters**: `mixer.rs` `filter_coef` (line 241) reuses the `ZF_*` constants and `table_gain`, so the whole channel filter family follows it. |
| `dry_wet`: dry = cos squared, wet = cos squared (the effects' mix law) | `fx.rs` 2227 | The effect dry/wet law. `fx.rs` also has `fx_dry_wet`, and the test `dry_wet_follows_measured_law` (line 3215) already pins a measured law. |
| `OrigLimiter`: look-ahead limiter, threshold 0 dBFS, release 0.2 s, look-ahead 0.7 ms | `mixer.rs` 367 to 378 (the Classic limiter type, three instances: master, monitor, record) | The Classic limiter |

Tests that pin it: five in `orig_dsp.rs` (gain range, EQ flat at centre, filter cutoffs, dry/wet law, limiter ceiling), the check at `engine.rs` 2767, and the EQ and limiter tests in `mixer.rs` and `engine.rs`. The Transparent and Maximizer limiters and the P600, NUO, Xone, Z ISO and P800 EQ types are already our own estimates (`mixer.rs`).

### 8.2 The approach [decision: user, for the v2 repository]

An own implementation, fitted by measurement. The method is the one the project already uses for auto gain (`tools/autogain/fit.py`) and for the effects (`reference/fx-measure`): play known test signals through the reference product, record the result, and fit our own model to the recording. The reference is Traktor Pro 4.4.1, used only as the product the sound is matched against.

| Step | What |
|---|---|
| 1 | **Clean-room line.** Whoever writes the new DSP does not work from `orig_dsp.rs`, the decompiled-address parts of MECHANICS.md, or the constants in them. They work from measurements and from public filter literature (state-variable and biquad filters, look-ahead limiter design). Behaviour facts that come out of a measurement are fine; a constant lifted from the old file is not. Where a person has read the old file, a second person writes the fit. (With a Claude-led Dev this means separate sessions and a rule that the new module's task does not open the old file.) |
| 2 | **Measure** on the machine with the reference product, with the user's OK for the window: for the EQ, sweeps and impulses at the knob positions (0, 25, 50, 75, 100 percent and the kill) for each band, recording magnitude and phase and the gain-change time; for the channel filter, sweeps at knob positions across both halves, the cutoff and resonance at each, and the wet fade near centre; for the limiter, steps and tone bursts at several levels to get the threshold, the attack (look-ahead), the release shape and the overshoot; for dry/wet, a tone at ten knob positions. Raw recordings are kept in `reference/dsp-measure` in the new repository, in the format of `reference/fx-measure`. |
| 3 | **Fit** own implementations: the EQ as a crossover or shelf structure with a smoothed gain; the channel filter as our own state-variable filter with a fitted cutoff law and resonance; the limiter as a look-ahead peak limiter with a fitted release; dry/wet as the fitted law. |
| 4 | **Acceptance** tests built from the measurements, with tolerances written down before the fit (proposal): EQ and filter magnitude within 0.3 dB over 20 Hz to 16 kHz at the measured positions; kill depth within 3 dB of the measured depth; limiter ceiling within 0.1 dB; release time within 10 percent; no overshoot above the measured one; dry/wet within 0.1 dB at each measured position. A listening A/B by the user is a check, not a test. |
| 5 | **Replace.** `dsp/` modules with the same function boundaries as `orig_dsp.rs`, so `engine.rs`, `fx.rs` and `mixer.rs` change by renaming a path. Delete `orig_dsp.rs` in the same merge. Rewrite the six tests that pinned the old numbers so they pin the measurements. |

### 8.3 Order

The fit can run any time in a separate folder. **The swap lands last** (T12), after the restructure is proved bit-identical with the old DSP in place (gate G3). This way a failed or contested fit never blocks the proof that stage 1 changed no sound.

### 8.4 If the fit does not meet tolerance

The old file stays out of the tree anyway. Options for the user: loosen a tolerance after listening; take more measurements; or hold the gate (section 10). The old DSP is not kept as a hidden fallback in the new repository.

---

## 9. The work breakdown

Sizes: S = days (about 3), M = 1 to 2 weeks, L = several weeks. "Writer" rule: one writer per crate at a time (the lesson of Harvesta 1: never two writers in the same files). Every task's definition of done includes: the screen is unchanged (picture tests pass and the full-window captures are pixel-identical), the golden renders are identical (before T12), the test census shows no lost test, and the delay and load probes (section 10) show no change.

| ID | Task | What it changes | How it is tested | Size | After | Parallel with |
|---|---|---|---|---|---|---|
| T1 | **Create the repository and its guard rails.** Export the commit; keep and drop list (2.4); side-by-side renames (2.5); remove the updater network code; `PROVENANCE.md`, `COMBINE-PRO-PRIVATE.md`, `THIRD-PARTY.md`; check script (no `.onnx` or similar tracked, no public release remote, no `update` URL, side-by-side names); a one-line refusal in Harvesta 1's `release.ps1`. | New repository only. One small edit in the Harvesta repository (the refusal), by the user's OK. | The copy builds and its tests pass as in v1; the check script passes and fails on a planted bad file | S | The user names the commit | |
| T2 | **Baselines on the copy.** (a) Test census: the list of all 681 test names. (b) Golden audio: 8 to 10 scripted sessions (the soak script and variants: transport, loops, sync, key lock, stems, FX units, the loop recorder, External mixing), rendered offline through the engine and hashed. (c) Full-window screenshots at six layouts, saved. (d) Delay baseline: the E2 variant A and the in-program command-latency probe, and M2 if it can run. (e) M3 load baseline re-run on the copy **with HV-094's workers**, because the old M3 numbers (42 percent, 38 late) were taken before HV-094. Probes are added to the copy behind a `probe` feature. | Adds a `probe` feature and a golden-render harness. | The baselines repeat: three runs each give the same hashes, and delay and load scatter is recorded (it sets the tolerances in section 10) | M | T1 | T12 (measurement part) |
| T3 | **Cut the welds, in place, one crate.** W1 to W17 and section 3.4: the `devices` hub, the `tsi` module, the analysis split, `Rgb` and callbacks for egui, `EngineConfig`, `Paths`, the event-log interface, hooks for the reset task and thread priority, statics turned into config structs. | Mostly moves and signatures. No behaviour change. | Whole test suite; picture tests; golden renders identical; a script check that no engine-side file names a screen module or egui (the weld inventory, rerun, must be empty) | M | T2 | T10, T12 |
| T4 | **Split into crates.** Section 4: workspace, four crates, dependency moves, `build.rs` and `.cargo/config.toml`, tests moved, `cargo tree` rules checked. | Files move; `pub(crate)` becomes `pub` where crossing a crate. | As T3, plus the `cargo tree` check; the exe starts and plays on the mini PC | M | T3 | T10, T12 |
| T5 | **Design note, registry, envelope, dispatcher skeleton.** Settle 5.10 and the open questions for Dev (section 12); read the E2 result if it exists, or run E2 first; write the command declaration table and the dispatcher with the command log, the policy hook and the continuous-control coalescing; the `combine-api` types. No command moved yet. | New code in `combine-api` and `combine-engine`; the old path is untouched. | Unit tests for the dispatcher (ordering, coalescing, queue full, policy hook called for every command); the E2 pass criteria (callback cost p99 within 0.2 ms, no dropped or reordered commands) | M | T4 | T8 (starts), T10 |
| T6 | **Commands in families.** Steps 6a to 6g (5.9): handlers into the engine, the replica, the screen and controllers submit, the field-difference code deleted at the end. `Ctl`-to-command translator; the test script as a client. | The core of the stage. Screen functions take `&Engine`. | Per step: replica-equality property test (random command sequences give the same state on the replica and the audio side); zero-allocation test on every real-time handler; golden renders identical; sync, key-lock and picture tests; the delay and load probes | L | T5 | T8, T9 (after 6a), T10, T12 |
| T7 | **Timeline.** Epochs, tempo map, scheduler with block splitting, frame and beat conversion, output delay reporting. | `timeline` module; the audio render loop splits a block only when a scheduled command is due. | A command "at frame N" takes effect at frame N (exact); a block with no scheduled command renders bit-identically to before; commands naming an old epoch are dropped; the scheduler's list never allocates | M | T6 step 6a | T8, T9 |
| T8 | **Manifest generator, docs and checks** (V2-089). The `xtask`, the JSON, the Markdown and web reference, the property tests, the four automatic checks (7.8). | New tools; no engine change. | The checks themselves are tested by planting a missing command, a missing help text and a changed meaning | M | T5 (grows with T6) | T6, T9 |
| T9 | **ask and watch** (7.1). Snapshots with a consistent view, path lookup, subscriptions with rate caps, the stage 1 event set, the job mechanism for `deck.load`. | `host` module. | A test client in the same process watches a scripted session and its event list is the expected one; rate caps hold; a job can be cancelled | M | T6 step 6a | T7, T8 |
| T10 | **Offline host and replay.** An engine host with no sound card that takes a list of time-stamped commands and renders to memory or a file; used by T2's golden renders (first version) and by every later test; replay of the command log. | `combine-engine` offline host. | The same script renders to the same bytes twice, and in a test on a loaded machine | S | T4 (first version in T2 as a test helper) | T6 |
| T11 | **Link-compatible clock** (6.3). Add `rusty_link` and the shim, follow Link's clock, report beat and phase, handle an output-latency change. | New clock source; a switch to turn it off. | Ableton's own alignment test (clicks within 3 ms between peers, still within 3 ms after an output latency change), as IR-089 asks; the engine runs identically with the switch off | M | T7 | T8, T9 |
| T12 | **Replace `orig_dsp.rs`** (section 8). Measure, fit, acceptance tests, swap, delete the old file. | `dsp/`; `engine.rs`, `fx.rs` and `mixer.rs` paths. | The measurement-based acceptance tests (8.2 step 4); the golden renders re-baselined once, with the difference reported; the user's listening check | L | Measurement can start after T1. The swap lands after T6 step 6c and G3 (bit-identity) has passed | everything else |
| T13 | **Gate run and report.** Run every item in section 10 on the Yoga and the mini PC; write the stage 1 result file with the raw numbers. | A result file only. | Section 10 | S | T6, T7, T9, T12 (T11 if included) | |

**Critical path (one writer in the main crates):** T1, T2, T3, T4, T5, T6, T7, T13. With S = 3 days, M = 1.5 weeks and L = 5 weeks that is about 13 weeks. T8, T9, T10, T11 and T12 run beside it, on different files, by a second worker, and add about 9 more weeks of effort; so the calendar time is about 13 to 15 weeks with two workers and the effort is about 22 weeks. The roadmap's stage 1 size is a single "L". **My sum is closer to L to XL. Dev should re-size before stage 1 is promised.**

**What can start early (before the user says "go on v2", on the user's say-so only):** nothing in the Harvesta repository changes. The measurement part of T2 and T12 needs the Yoga and the machine with the reference product, in windows Packaging schedules, never in a v1 test window.

---

## 10. The stage 1 gate

All items must hold. "Baseline" means the copy built at the end of T2, before T3. Measurements run on the Yoga (ASIO, DB2, 48 kHz, 512 frames, a 10.667 ms period, the same settings as the M3 run), release build, same flags as the baseline, one program at a time, with the rules of specs/experiments-and-measurements.md section 2. Every timing result reports n, mean, median, p99 and maximum (IR-176), and raw numbers are kept.

| ID | Gate item | How it is measured | Pass |
|---|---|---|---|
| G1 | **All existing tests pass** | The test census (list of test names) taken in T2 is compared with the final run. | Every baseline test exists and passes in its new crate, or appears on a list of retired tests with a reason (expected: the five in `orig_dsp.rs` and the pinned numbers, replaced by the T12 acceptance tests). No test is marked ignored that was not. |
| G2 | **The screen is unchanged** | The 20 picture tests; the six full-window captures compared with the T2 captures. | Picture tests pass at their existing tolerances; captures identical to tolerance zero. |
| G3 | **The sound is unchanged by the restructure** | The golden sessions from T2 rendered offline by the final build with the old DSP still in place (the build just before T12 lands). | Output hash identical for every session. Where a session uses a scheduled command, it is compared with the same session run with "now" timing. |
| G4 | **The sound is acceptable after the DSP swap** | T12 acceptance tests; golden sessions re-rendered. | All acceptance tolerances (8.2) met; the difference from the G3 renders is reported per session; the user listens and agrees. |
| G5 | **No added delay** | Level A, in the program: the probe stamps each command when it is submitted (or, for controllers, when the device event arrives) and when the audio block that applies it starts; 10,000 commands at random times plus 1,000 a second for 10 minutes, with a second program loading another core to about 70 percent, as E2 does. Level B, if the DB2's USB return carries the signal: M2's method, 200 or more X1 presses, press to click in the return. | **p50, p99 and maximum are each no higher than the baseline's, plus the scatter seen between the three baseline runs.** In addition, the E2 criteria hold: no dropped or reordered commands in any run; callback cost p99 no more than 0.2 ms (2 percent of the period) above the baseline; a command "at frame N" lands on frame N. The new path is expected to be better, not just equal: the per-frame batch wait is gone. |
| G6 | **Same processor load** | M3's method: `--soak` with the test script, 75 seconds, samples from 25 seconds, three runs of each row: 4 plain decks, 2, 3 and 4 stem decks with key lock and deck A at +4 percent, with and without the effects on, and with the multi-core setting on and off. | Mean callback, worst 1-second mean and worst single callback each no more than 3 percent above the baseline (or 0.05 ms, whichever is larger); late callbacks no higher than the baseline and zero for 2 and 3 stem decks; memory no more than 5 percent above; screen never below 30 frames per second (the frame profiler's slow-frame log). The extra thread work of the host is reported separately. |
| G7 | **The API is real** | The four automatic checks in 7.8. Replica-equality property test. Zero-allocation test over every real-time handler. `submit` called with an unknown or out-of-range command is refused with a reason and changes nothing. | All pass. |
| G8 | **The rules hold** | The `cargo tree` test of section 4.1. A search shows no `orig_dsp`, no update network code, no committed weights, no release script; the check script from T1. | All pass. |
| G9 | **It keeps going** | A one-hour `--soak` on the Yoga with the script from G6 plus loads and effect changes. | Zero late callbacks, no memory growth beyond 5 percent after the first ten minutes, no crash report. |
| G10 | **It feels the same** | The user plays 15 minutes with the X1 and DB2 (cues, loops, sync, filters, an effect, a stem deck). Not a pass or fail number; a person says whether anything feels different. | The user says it feels the same or better. |
| G11 | **The clock** (only if T11 is in the stage) | Ableton's alignment test, as in T11. | Within 3 ms, including after an output latency change. If T11 is moved to stage 2, this item moves with it. |
| G12 | **Written down** | The result file (T13): all raw numbers, the baseline and final values side by side, the retired-test list, the final weld inventory (empty), the final manifest with its hash. | Present and checked in. |

Harvesta 1 stays the gig program until all of this holds and the user says so. Combine Pro is never used at a gig in stage 1.

---

## 11. Risks

| ID | Risk | What would show it | What reduces it |
|---|---|---|---|
| R1 | **Behaviour drifts** when handlers run on the audio thread against its own position instead of the screen's older one (cue, loops, QUANT jumps, SYNC, Flux hand-back). These are the gig-critical actions. | Golden renders differ; `sync_tests`, `sync_real` or `keylock_tests` fail; the user's hands feel it (G10). | One command family per step; the old path stays until the family's checks pass; the golden sessions cover every family; handlers share code with the replica. |
| R2 | **Added delay or load.** A dispatcher, a log write and a scheduler add work. | G5 and G6. | The dispatcher does no allocation on the audio side; the command log is a ring; probes run after every T6 step, not only at the end. |
| R3 | **The size is under-estimated.** About 120 functions take `&mut Engine`; 130 `Ctl` entries; 1,600 engine reads. | The compiler's error list after 5.6 step 1 is longer than expected. | Count the errors at the start of T6 and re-size then; the work is mechanical and can be split by family. |
| R4 | **Harvesta 1 keeps changing** (fixes only, but they come). The copy then drifts. | A v1 fix touches a file Combine Pro has moved. | Decide per fix whether to port it; record each v1 fix commit that touches engine files; T1 sets a list file for this (section 12, U6). |
| R5 | **HV-094's worker pool** passes raw pointers to each deck between threads and relies on "decks share nothing while they render". Restructuring the deck and the host could break that quietly. | `multicore_renders_the_same_as_one_core` fails; a crash under load. | Treat the pool as a black box in stage 1: keep it, give it the thread-start hook, keep its test, run G6 with the pool on and off. Stage 5 replaces it with the block graph's scheduler. |
| R6 | **The DSP fit does not meet tolerance**, or the machine with the reference product is not free. | T12 measurements missing; acceptance tests failing. | Start the measurements early (T12 runs beside the rest); tolerances written before the fit; the swap is last so nothing else waits on it. |
| R7 | **A clean-room line is hard to keep** when Dev has already read `orig_dsp.rs`. | A new module that matches the old structure or constants without a measurement behind it. | The fit task works only from measurements; a reviewer checks every constant in `dsp/` has a measurement id next to it. |
| R8 | **The command table is too heavy to write** (about 200 to 300 declarations). | T5's macro or derive grows complicated. | Generate the plain-field setters; hand-write only the 60 to 80 actions. Decide macro or derive in T5 on a small family (6a) first. |
| R9 | **Side-by-side accident.** The new build runs on the Yoga and removes or overwrites Harvesta 1's install or data. | Section 2.5 not done first. | T1 does it before any run; the check script tests the names; the first run is on the mini PC. |
| R10 | **Link brings a C++ build and a licence mix.** `rusty_link` needs a C++ toolchain on windows-gnu and is GPL 2 or later. | T11 does not build with the static-link flags. | T11 is separate and switchable (6.3, section 12 U4). |
| R11 | **Process-wide statics hide shared state** that tests and the offline host trip over. | Tests that pass alone and fail together; two engines in one process interfere. | T3 turns settings-like statics into fields; only true singletons stay. |
| R12 | **Epochs and device reopen** break the "time in samples" idea when the sample rate changes. | A scheduled command lands at the wrong time after a reopen. | The epoch rule (6.2) and a test that forces a reopen mid-script. |
| R13 | **Two screens of work in one repository.** If later stages start while stage 1 is open, the engine moves under them. | | One stage at a time (roadmap rule). |

---

## 12. Open questions

### For Dev (to answer in T5, or earlier if they change a size)

| ID | Question |
|---|---|
| D1 | Does "the same handler on the replica and the audio thread" hold for every deck function, in particular the ones that read the playhead (cue, loops, QUANT jump, Flux hand-back, SYNC)? Which, if any, need the screen's predicted position? (5.10) |
| D2 | How do several threads submit: a short lock among producers, or a many-producer queue? Is E2 variant B's result available, and does it pass? |
| D3 | Macro table or derive for the command declarations? A trial on family 6a decides. |
| D4 | Is the replica inside the host (my proposal, so the Console can read the same view in stage 2) acceptable, given the screen holds its lock for a whole frame today? The proposal makes `submit` independent of that lock (the audio queue first, the replica when the screen next ticks). |
| D5 | Where does the screen's "pending edit" overlay (the `Edit` list that keeps a moving fader in step with the screen) go: kept inside the replica, keyed by command sequence number? |
| D6 | `serde` use: only in `combine-api` and the `xtask`, never on the audio side. Any objection? |
| D7 | Is a rate-independent tick better than frames plus an epoch (6.2)? |
| D8 | Which `Ctl` entries are really screen-only? The translator table in T6 is where this is decided; a first list is needed in T5. |
| D9 | The two stem paths: `stemdeck.rs` plays stems in the engine, `stems.rs` makes them in a child process (`stemjobs.rs`). Is the child-process job a `deck.load`-style job in the manifest, or an app job? Proposal: an app job at stage 1. |
| D10 | Which machine has the reference product for the DSP measurements, and can Dev run them unattended? |
| D11 | Can the first run on a test laptop wait for T1's renames? (R9) Is there anything else installed beside Harvesta 1 that the copy would touch (the DB2 reset task, shortcuts)? |
| D12 | The picture tests and `visual_tests` lock the engine 25 times directly. They need a read-only view from the host; confirm the shape of that call. |

### For the user (decisions)

| ID | Decision | My recommendation |
|---|---|---|
| U1 | **Which commit** is copied? | The tagged commit that passes the v1 gate. Until then, 0519b64. |
| U2 | **Fresh history or keep the old one**, repository name and location. | Fresh, one import commit, with the old repository kept as the archive. Private only. |
| U3 | **Names to install under**: product, exe, data folder, install folder (2.5). | "Combine Pro", `combine_pro.exe`, `%APPDATA%\CombinePro`. Never share the Harvesta 1 data folder. |
| U4 | **Ableton Link in stage 1 or stage 2?** | Stage 1 as its own task (T11), switchable, not blocking the rest. If it slips, the 3 ms test moves to the stage 2 gate. |
| U5 | **API version at the end of stage 1**: 0.1 preview, 1.0 at stage 2. | 0.1 preview. |
| U6 | **How Harvesta 1 fixes reach Combine Pro**: automatic, case by case, or never. | Case by case, decided by Reqs and Dev; record every v1 fix that touches engine files. |
| U7 | **The DSP tolerances and the listening check** (8.2): are those acceptable, and will you do the listening A/B? | Yes to both; listen after T12 lands. |
| U8 | **Sizing:** accept that stage 1 is L to XL, with a second worker on the parallel tasks? | Yes, after Dev's re-size. |
| U9 | **The cut of `MECHANICS.md`**: its decompiled sections go to a private archive outside the repository. OK? | Yes. |
| U10 | **May the new repository's tools talk to the network at all?** (Stage 1 removes the update request and keeps none.) | No network code in stage 1. |

### Later, not stage 1 (kept here so they are not lost)

- Pipe and WebSocket doors, pairing, scopes, the audit log, the gig lock enforced by the engine, the Console as the first outside client: stage 2 (V2-090, V2-091, V2-066, V2-053).
- Script bindings and OSC generated from the manifest: stage 5 (V2-092). Combine Assist, read-only: after stage 4 (V2-093).
- Moving deck and effect commands to the blocks that own them, and the block graph: stage 5.
- The network version of the API: stage 11 (V3-008).

---

## Appendix: how the weld inventory was made, so T1 can repeat it

For each source file, list every `crate::<module>` it names, split into product code and the test module at the end of the file; classify each module as screen (app, ui_*, widgets, wave, visual_tests, browser_logic, layouts, setup, splash, winstate, gpu, update, session_end, soak, testrun, tsi_export), then report every engine-side file that names a screen module or egui. A gate item (G8) reruns this list on the final code and expects it to be empty for `combine-engine` and `combine-io`. The numbers above come from commit 0519b64; a different copy commit may move a line or add a weld, which is why T1 repeats the count.
