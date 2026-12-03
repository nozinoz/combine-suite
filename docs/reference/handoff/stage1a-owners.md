# Stage 1a file owners

Every file in app/src with its line count, the crate it goes to after the split, and its owner before slice 6 (plan section 3.1: Eng and App files are Developer A; IO files are A until slice 7, then B). Source: reference/requirements/specs/stage1a-plan.md sections 1.1 and 3, plus the extra mapping from the task.

| File | Lines | Crate | Owner before slice 6 | Basis |
|---|---:|---|---|---|
| `app/src/autogrid.rs` | 595 | combine-engine (Eng) | A | plan 1.1 |
| `app/src/clean_dsp.rs` | 854 | combine-engine (Eng) | A | your list (small Eng module) |
| `app/src/diag.rs` | 190 | combine-engine (Eng) | A | your list (small Eng module) |
| `app/src/dsp_pick.rs` | 81 | combine-engine (Eng) | A | your list (small Eng module) |
| `app/src/engine.rs` | 3136 | combine-engine (Eng) | A | plan 1.1 |
| `app/src/fx.rs` | 4765 | combine-engine (Eng) | A | plan 1.1 |
| `app/src/fx_fit.rs` | 786 | combine-engine (Eng) | A | plan 1.1 |
| `app/src/grid.rs` | 582 | combine-engine (Eng) | A | plan 1.1 |
| `app/src/grid_exp.rs` | 243 | combine-engine (Eng) | A | plan 1.1 |
| `app/src/grid_verify.rs` | 473 | combine-engine (Eng) | A | plan 1.1 |
| `app/src/io_flags.rs` | 19 | combine-engine (Eng) | A | your list (small Eng module) |
| `app/src/keydetect.rs` | 363 | combine-engine (Eng) | A | your list (small Eng module) |
| `app/src/keyhybrid.rs` | 232 | combine-engine (Eng) | A | your list (small Eng module) |
| `app/src/keylock_tests.rs` | 939 | combine-engine (Eng) | A | plan 1.1 |
| `app/src/looprec.rs` | 1390 | combine-engine (Eng) | A | plan 1.1 |
| `app/src/mixer.rs` | 705 | combine-engine (Eng) | A | plan 1.1 |
| `app/src/nistem.rs` | 712 | combine-engine (Eng) | A | plan 1.1 |
| `app/src/orig_dsp.rs` | 417 | combine-engine (Eng) | A | plan 1.1 |
| `app/src/outputs.rs` | 1068 | combine-engine (Eng) | A | plan 1.1 |
| `app/src/paths.rs` | 65 | combine-engine (Eng) | A | your list (small Eng module) |
| `app/src/pattern.rs` | 882 | combine-engine (Eng) | A | plan 1.1 |
| `app/src/remix.rs` | 1780 | combine-engine (Eng) | A | plan 1.1 |
| `app/src/rgb.rs` | 21 | combine-engine (Eng) | A | your list (small Eng module) |
| `app/src/rt.rs` | 1990 | combine-engine (Eng) | A | plan 1.1 |
| `app/src/safe_write.rs` | 160 | combine-engine (Eng) | A | your list (small Eng module) |
| `app/src/stemdeck.rs` | 1443 | combine-engine (Eng) | A | plan 1.1 |
| `app/src/stretch.rs` | 598 | combine-engine (Eng) | A | plan 1.1 |
| `app/src/sync_real.rs` | 505 | combine-engine (Eng) | A | plan 1.1 |
| `app/src/sync_tests.rs` | 677 | combine-engine (Eng) | A | plan 1.1 |
| `app/src/track.rs` | 2358 | combine-engine (Eng) | A | plan 1.1 |
| `app/src/transport.rs` | 1789 | combine-engine (Eng) | A | plan 1.1 |
| `app/src/truepeak.rs` | 157 | combine-engine (Eng) | A | your list (small Eng module) |
| `app/src/workpool.rs` | 327 | combine-engine (Eng) | A | plan 1.1 |
| `app/src/audio.rs` | 5349 | combine-io (IO) | A (B from slice 7) | plan 1.1 |
| `app/src/crash.rs` | 279 | combine-io (IO) | A (B from slice 7) | plan 1.1 |
| `app/src/db2.rs` | 246 | combine-io (IO) | A (B from slice 7) | plan 1.1 |
| `app/src/djmode.rs` | 1870 | combine-io (IO) | A (B from slice 7) | your list (plan 1.1 had App) |
| `app/src/health.rs` | 441 | combine-io (IO) | A (B from slice 7) | plan 1.1 |
| `app/src/livestems.rs` | 946 | combine-io (IO) | A (B from slice 7) | plan 1.1 |
| `app/src/power.rs` | 504 | combine-io (IO) | A (B from slice 7) | plan 1.1 |
| `app/src/recorder.rs` | 553 | combine-io (IO) | A (B from slice 7) | plan 1.1 |
| `app/src/stemjobs.rs` | 679 | combine-io (IO) | A (B from slice 7) | plan 1.1 |
| `app/src/stemmask.rs` | 288 | combine-io (IO) | A (B from slice 7) | plan 1.1 |
| `app/src/stems.rs` | 1871 | combine-io (IO) | A (B from slice 7) | plan 1.1 |
| `app/src/sys.rs` | 1827 | combine-io (IO) | A (B from slice 7) | plan 1.1 |
| `app/src/witness.rs` | 262 | combine-io (IO) | A (B from slice 7) | plan 1.1 |
| `app/src/app.rs` | 3506 | harvesta (App) | A | plan 1.1 |
| `app/src/browser_logic.rs` | 2082 | harvesta (App) | A | plan 1.1 |
| `app/src/build_info.rs` | 64 | harvesta (App) | A | your list |
| `app/src/capture.rs` | 245 | harvesta (App) | A | not in plan, App by default |
| `app/src/collection.rs` | 3732 | harvesta (App) | A | plan 1.1 |
| `app/src/controllers.rs` | 656 | harvesta (App) | A | plan 1.1 |
| `app/src/cruise.rs` | 251 | harvesta (App) | A | plan 1.1 |
| `app/src/datafolder.rs` | 912 | harvesta (App) | A | plan 1.1 |
| `app/src/devprobe.rs` | 437 | harvesta (App) | A | plan 1.1 |
| `app/src/dropin.rs` | 372 | harvesta (App) | A | plan 1.1 |
| `app/src/dsp_bench.rs` | 613 | harvesta (App) | A | not in plan, App by default |
| `app/src/frameprof.rs` | 228 | harvesta (App) | A | plan 1.1 |
| `app/src/golden_tests.rs` | 455 | harvesta (App) | A | your list |
| `app/src/gpu.rs` | 326 | harvesta (App) | A | plan 1.1 |
| `app/src/gridprobe.rs` | 176 | harvesta (App) | A | not in plan, App by default |
| `app/src/install.rs` | 1120 | harvesta (App) | A | plan 1.1 |
| `app/src/keyboard.rs` | 1798 | harvesta (App) | A | plan 1.1 |
| `app/src/keylock_bench.rs` | 124 | harvesta (App) | A | your list |
| `app/src/layouts.rs` | 572 | harvesta (App) | A | plan 1.1 |
| `app/src/library.rs` | 1582 | harvesta (App) | A | plan 1.1 |
| `app/src/loadcost.rs` | 32 | harvesta (App) | A | not in plan, App by default |
| `app/src/loop_store.rs` | 835 | harvesta (App) | A | not in plan, App by default |
| `app/src/main.rs` | 483 | harvesta (App) | A | plan 1.1 |
| `app/src/midi.rs` | 1305 | harvesta (App) | A | plan 1.1 |
| `app/src/pregig.rs` | 1592 | harvesta (App) | A | plan 1.1 |
| `app/src/rec_folders.rs` | 193 | harvesta (App) | A | your list |
| `app/src/rig.rs` | 1043 | harvesta (App) | A | plan 1.1 |
| `app/src/rig_rehearsal.rs` | 21 | harvesta (App) | A | plan 1.1 |
| `app/src/rig_tests.rs` | 334 | harvesta (App) | A | plan 1.1 |
| `app/src/session_end.rs` | 206 | harvesta (App) | A | plan 1.1 |
| `app/src/setup.rs` | 667 | harvesta (App) | A | plan 1.1 |
| `app/src/single.rs` | 311 | harvesta (App) | A | plan 1.1 |
| `app/src/soak.rs` | 391 | harvesta (App) | A | plan 1.1 |
| `app/src/splash.rs` | 344 | harvesta (App) | A | plan 1.1 |
| `app/src/stripe.rs` | 330 | harvesta (App) | A | not in plan, App by default |
| `app/src/syscheck.rs` | 254 | harvesta (App) | A | plan 1.1 |
| `app/src/tags.rs` | 148 | harvesta (App) | A | plan 1.1 |
| `app/src/testrun.rs` | 1332 | harvesta (App) | A | plan 1.1 |
| `app/src/traktor_commands.rs` | 685 | harvesta (App) | A | plan 1.1 |
| `app/src/tsi_export.rs` | 628 | harvesta (App) | A | plan 1.1 |
| `app/src/ui_browser.rs` | 3068 | harvesta (App) | A | plan 1.1 |
| `app/src/ui_controller.rs` | 3018 | harvesta (App) | A | plan 1.1 |
| `app/src/ui_deck.rs` | 2320 | harvesta (App) | A | plan 1.1 |
| `app/src/ui_devices.rs` | 426 | harvesta (App) | A | plan 1.1 |
| `app/src/ui_dialogs.rs` | 1835 | harvesta (App) | A | plan 1.1 |
| `app/src/ui_loop_list.rs` | 285 | harvesta (App) | A | plan 1.1 |
| `app/src/ui_main.rs` | 1246 | harvesta (App) | A | plan 1.1 |
| `app/src/ui_master.rs` | 1394 | harvesta (App) | A | plan 1.1 |
| `app/src/ui_prefs2.rs` | 1473 | harvesta (App) | A | plan 1.1 |
| `app/src/ui_remix.rs` | 586 | harvesta (App) | A | plan 1.1 |
| `app/src/ui_rig.rs` | 926 | harvesta (App) | A | plan 1.1 |
| `app/src/ui_settings.rs` | 2316 | harvesta (App) | A | plan 1.1 |
| `app/src/ui_x1map.rs` | 446 | harvesta (App) | A | plan 1.1 |
| `app/src/update.rs` | 658 | harvesta (App) | A | plan 1.1 |
| `app/src/visual_tests.rs` | 1657 | harvesta (App) | A | plan 1.1 |
| `app/src/wave.rs` | 1265 | harvesta (App) | A | plan 1.1 |
| `app/src/widgets.rs` | 1322 | harvesta (App) | A | plan 1.1 |
| `app/src/winstate.rs` | 327 | harvesta (App) | A | plan 1.1 |
| `app/src/x1.rs` | 4089 | harvesta (App) | A | plan 1.1 |

Non-source files that move or are new (paths as they are in this worktree):

| Path | Goes to | Owner before slice 6 | Note |
|---|---|---|---|
| `app/native/hv_asio.cpp` | combine-io (IO) | A (B from slice 7) | ASIO native code, 14 lines; needs the asio feature |
| `app/third_party/signalsmith` | combine-engine (Eng) | A | Signalsmith stretcher, built by build.rs with cc |
| `app/third_party/rubberband` | not in the plan's table | A | Present in the tree; plan 1.1 does not name it, so decide in slice 3 |
| `app/assets/kits/tr808` | combine-engine (Eng) | A | Eight kit WAVs move into the engine crate (plan 1.2, group E) |
| `app/build.rs` (81 lines) | split into three small build.rs files | A | Signalsmith to Eng, ASIO to IO, icon and commit stamp stay in the App |
| `tools/stage1a/*` (captures.ps1, push-check.ps1, rewrite-hubs.ps1, welds.ps1) | not a crate (workspace tooling) | B | New tooling, B's per plan 3.1 and 3.2 |
| `reference/handoff/stage1a-baseline` | not a crate (baselines) | B | New files, B's per plan 3.1 |

## Count per crate (app/src files)

| Crate | Files | Lines |
|---|---:|---:|
| combine-engine (Eng) | 33 | 30302 |
| combine-io (IO) | 13 | 15115 |
| harvesta (App) | 59 | 59042 |
