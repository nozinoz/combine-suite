# Endorsed Performance- & Latency-First Plan (`C:\Dev\Combine`)

Endorsed by user on 2026-12-03.

## Core Architecture

- **Real-Time Core (100% Rust + C/C++ DSP):** `combine-api`, `combine-engine`, `combine-io`, `combine-library`, `combine-wave`. Zero locks, zero heap allocations, zero disk I/O, and zero `serde` on the audio callback thread.
- **Performance UI (`apps/decks`):** Native Rust GPU rendering (`egui` / `eframe` reading `triple_buffer` snapshots) for 60+ fps waveforms with zero WebView/IPC hop.
- **Suite & Tooling UI:** Keep `apps/crate` on `egui` for now (preserving 401 `PASS` rows; re-evaluate only if layout velocity stalls); use **Tauri v2** (Rust backend + HTML/CSS UI) for `apps/package-manager` and future management dashboards.

## Execution Phases

1. **Phase 1 — Cutover & Baseline:**
   - Once DEV1 commits `wt-hv281`, import `harvesta` → `apps/decks` and `combine` → `crates/combine-*`.
   - Record Yoga baselines (128-sample ASIO p99 <= 1.13 ms with 0 overruns, 512-sample 4-deck + stems + FX < 50% callback CPU, `--keylock-bench`, >= 60 fps / <= 16.6 ms frame time).
2. **Phase 2 — Stage 1a Crate Split:**
   - Split `combine-api`, `combine-engine`, `combine-io`, `apps/decks`, enforced by automated `cargo tree` boundary tests (`combine-engine` has zero `egui`, `cpal`, `windows-sys`, or `ort`).
3. **Phase 3 — Audio & Controller Latency:**
   - Route X1 MK1, MIDI, and keyboard inputs straight to lock-free `rtrb` command rings (bypassing the screen-thread hop).
   - Keep HT-Demucs (`ort`) separation isolated in the `stemjobs` below-normal-priority child process with watchdog timeout, pre-buffer decoded stem audio before deck play, and apply 7 ms linear `GainRamp` + slewed filter coefficients on stem mutes.
4. **Phase 4 — Visual Latency & DECKS 1.2 Close-Out:**
   - Keep waveform pyramid generation, track analysis, and SQLite off the render thread.
   - Close DEV1's open list (15.85% Parallel layout Traktor gap, 20 failing checker items, 190 unchecked items) using `--shot-state` hooks.
   - Apply the `Harvesta` → `DECKS` rename (`TA-01`) while preserving XML/config compatibility aliases.
5. **Phase 5 — Crate & Package Manager:**
   - Cut over `crate-0-0-1` + `wt-inbox` to `crates/combine-*` (removing `../combine-lib-8135762` hash snapshots), clear remaining `spec/STATUS.md` fails, and build `apps/package-manager` (Tauri v2 + Rust core).

## Hard Gates (Every Phase)

- All builds & tests pass via `C:\HvCapture\tools\with-build-slot.ps1` (`panic = "unwind"`, no `testkit` in release).
- Zero regression against Phase 1 Yoga baselines (0 audio gaps, < 50% callback budget, <= 1 block + 2 ms control delay, >= 60 fps).
- Music files and `C:\CrateLibrary` remain strictly untouched.
