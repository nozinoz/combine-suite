# Stage 1a: test welds and `combine_engine::testkit`

Read-only analysis, branch stage1a, 16 Nov 2026. Source: `welds.ps1 -Report` (52 [test] lines: Eng->App 24, Eng->IO 23, IO->App 5) plus a grep of `cfg(test)`. All 52 lines are in the 22 test rows and the 4 fallback rows below (`diag::version` has one line). Fixes: (a) move to App, (b) move to IO, (c) helper in `testkit`, (d) copy. "Split" means only the welded lines move.

## Table (file lines; test; reaches; crate of the file after the split; fix)

| # | File(lines) | Test | Reaches | File's crate | Fix |
|---|---|---|---|---|---|
| 1 | engine.rs(2260) | helper `demo()`, about 11 tests | `library::DEMOS` | Eng | (d) `testkit::DEMOS` copy of the 4 rows (title, bpm, bars, root, style); an App test asserts it equals `library::DEMOS` |
| 2 | engine.rs(2343) | a_held_up_worker... (ignored) | `visual_tests::render_lock` | Eng | (c) `testkit::render_lock()`; `visual_tests::render_lock` delegates to it |
| 3 | keydetect.rs(267) | key_bench (ignored) | `tags::read` | Eng | (a) App `keylock_bench.rs` |
| 4 | outputs.rs(1051,1054,1065) | mixing_settings_round_trip | `ui_master::mixer_kv`, `load_mixer_kv` | Eng | (a) App `ui_master.rs` tests; body is `Engine` fields only |
| 5 | pattern.rs(810) | generic_fx_controls_drive_a_pattern_player_unit | `x1::{Act,apply,fx_value}` | Eng | (a) App `x1.rs` tests |
| 6 | remix.rs(1711,1712) | a_repository_pak_round_trips... (last 4 lines) | `collection::Playlists` | Eng | (a) split: tail becomes an App `collection.rs` test of `remix_set_name` |
| 7 | sync_tests.rs(438,441) | the_clock_tempo_survives_a_save_and_load (helper `settings_round_trip`) | `ui_master::mixer_kv` | Eng | (a) split: App test sets `clock_bpm` directly and round-trips it |
| 8 | sync_tests.rs(441,651) | the_clock_follows_a_deck_master... | `load_mixer_kv` | Eng | (a) split: engine half stays, settings half to App |
| 9 | sync_tests.rs(658) | the_clock_memo_saves_a_settled_tempo_once | `ui_master::ClockMemo` | Eng | (a) whole test to App `ui_master.rs` |
| 10 | track.rs(1645) | old_preset_names_map_to_the_70_140_preset | `app::Settings` | Eng | (a) split: last 2 lines to App |
| 11 | track.rs(1661) | decodes_a_wav_file | `tags::read` | Eng | (a) split: tag line to App `tags.rs` tests |
| 12 | track.rs(1724) | load_timing (ignored) | `collection::parse_nml_collection` | Eng | (a) App bench file |
| 13 | track.rs(1942) | decodes_file_from_env | `tags::read` (print only) | Eng | (a) App bench file |
| 14 | track.rs(2044 x2) | a_reused_analysis_gives_the_same_track... | `library::result_of` | Eng | (a) to App `library.rs` tests; needs `testkit::{scratch, song}` (moved out of track tests) |
| 15 | transport.rs(1342,1345 x2) | cues_and_grid_survive_the_collection_file | `library::Entry`, `entry_line`, `parse_entry_line` | Eng | (a) App `library.rs` tests, with `Engine::new` in place of the local `engine()` |
| 16 | engine.rs(2331,2332) | the_workers_leave_the_audio_thread_its_own_core | `sys::audio_cores_in` | Eng | (b) split: 2 asserts to IO `sys.rs` tests; `workers_for` asserts stay |
| 17 | outputs.rs(692) | the_loop_recorder_records_the_external_input... | `recorder::lr_ring` | Eng | (d) inline `rtrb::RingBuffer::<f32>::new(96000)` (lr_ring is that one line) |
| 18 | rt.rs(1883-1950, 8 lines) | loads_while_four_decks_play... (ignored) | `livestems`, `stems`, `sys` | Eng | (b) IO `bench_tests.rs`; Dev also wants the product harness (rt.rs 1759-1830) out of rt.rs |
| 19 | stemdeck.rs(1194) | measure_silent_stem_memory (ignored) | `sys::process_rss_bytes` | Eng | (b) IO `bench_tests.rs` |
| 20 | stemdeck.rs(1379) | four_stem_decks_memory (ignored) | same | Eng | (b) same |
| 21 | track.rs(1768,1778) | decode_memory (ignored) | same | Eng | (b) same |
| 22 | audio.rs(4783,4786,4788) | the_latency_the_driver_reports_reaches_audio_setup | `ui_settings::latency_columns`, `reported_text` | IO | (a) split: last 3 asserts to App `ui_settings.rs` tests (plan said move helpers into IO; splitting needs no API move) |
| F1 | paths.rs(31) | fallback | `datafolder::current` | Eng | (c) `testkit::data_base()` |
| F2 | workpool.rs(59-66) | fallback | 8 `sys::` hook items | Eng | (c) drop the arm; no-op hooks are the default |
| F3 | audio.rs(122 x2) | fallback `reset_hook` | `install::{db2_reset_installed, reset_db2}` | IO | (c) drop the arm; tests use `set_reset_hook` with a fake |
| F4 | diag.rs(187) | fallback `version` | `crate::version()` | Eng | (c) drop the arm; `testkit::init()` sets "test" |

Counts, by fix kind (22 test rows, 4 fallback rows; 9 of the test rows are `#[ignore]`d or return early): **(a) 14 tests** (rows 3-15, 22; 6 are splits); **(b) 5 tests** (16, 18-21; 1 split); **(c) 1 test + 4 fallbacks** (row 2; F1-F4); **(d) 2 sites** (rows 1 and 17, serving about 12 tests).

## Not welds, but they break in the split

`cfg(test)` does not reach other crates. These items are `cfg(test)`-only in Eng and used by IO or App tests, so they become `cfg(any(test, feature = "testkit"))`: `diag::take_events` and the `SEEN` log (audio about 30 tests, djmode 2, power 2, stemjobs 1, App pregig and visual_tests), `rt::Link::peek` (audio, 2 uses), `rt::tests::{clicks, alloc, phase_gap}` (audio 9, App testrun), `Engine::fx_prepare` (App golden_tests).

## Design: `combine_engine::testkit`

Feature `testkit` (off by default) in combine-engine; `#[cfg(any(test, feature = "testkit"))] pub mod testkit`. IO and App list `combine-engine = { path, features = ["testkit"] }` under `[dev-dependencies]`. Contents:

- `alloc` (counting `#[global_allocator]`, `watch_lock`, `count_on_this_thread`; the `cfg(windows)` thread id stays here, as the plan allows), `clicks(secs, bpm)`, `phase_gap`, `render_lock()`, `DEMOS` and `demo(i)`, `scratch`, `song`.
- `data_base() -> PathBuf`: `HARVESTA_DATA_DIR`, else `temp/harvesta-test-data-<pid>`, created once (today's datafolder.rs logic). `datafolder.rs` `cfg(test)` calls it, so there is one definition.
- `init()`: `Once`; idempotent; `diag::set_version("test")`; asserts `paths::data_dir()` is under the temp folder.

**Data folder (the safety-critical one).** `paths::fallback_dir()` gets `#[cfg(any(test, feature = "testkit"))] return testkit::data_base();` ahead of the product fallback. No test can reach the real `%APPDATA%\Harvesta`, whether or not it calls `init()`. This is lazy and needs no ctor, and works in the App's tests, where `main()` never installs `datafolder::current`.

**Hooks.** workpool's default is the no-op set (already the product fallback). Real hooks are installed only by IO tests, through a `combine_io` installer called from a `Once` in IO's test builders. `OnceLock` is first-wins per binary, so the Eng binary never installs real hooks and no test installs both. Effect: Eng and App tests lose the real core counts, so the pool size follows processors. The goldens do not depend on pool size.

**Version, reset hook.** `diag::version()` returns "" until set; crash's test compares against `diag::version()`, so it still holds. IO tests that need a reset fake call `set_reset_hook`.

## Risks

1. Tests lost: 6 of the 14 App moves are splits, so the census lists the same test name in two crates. The `a_reused_analysis...` and `decodes_*` moves need a rule: census key is crate plus name.
2. Silent passes: `decodes_a_wav_file` (needs a Windows media file) and `decodes_file_from_env` return early; 7 moved tests are `#[ignore]` (they stay ignored but now sit in IO or App, where `--ignored` runs must be repointed).
3. `testkit` on in `cargo test --workspace` unifies onto the exe built in the same run (global allocator, `SEEN` growth). Not shipped; add a push check that `cargo tree -e features` for the release build shows no `testkit`.
4. The census (774 tests in the dry run) is taken before slice 4. Rows 6-8, 10, 11 and 22 change test bodies, so a passing count does not prove their coverage. Diff the assertions.
