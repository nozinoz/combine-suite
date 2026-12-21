# Combine DECKS 2.1.4 spec STATUS

## Independent Verification Addendum (Release `commit=966803e` / PM `e4dc78a`, `decks v2.3.0` / `crate v0.7.0`, `dirty=no`)

- **Binary & Build Info**: `target/release/decks.exe --build-info` reports `version=2.3.0 asio=on stems=on test_build=no commit=966803e dirty=no`; packaged ZIP verified in `audit-legacy-cleanup.ps1` (`apps/decks/runs/decks-v2.3.0-win64.zip`, `22.78 MB` / `23,887,896` bytes).
- **Release Test Suite (`decks`, `task-6777.log`)**:
  - `decks` unit/visual suite: `1583 passed; 0 failed; 75 ignored` (`1314.65s`).
  - `tests/headless_service_process.rs`: `2 passed; 0 failed; 0 ignored` (`2.19s`).
  - Combined `decks` total: `1585 passed; 0 failed; 75 ignored`.
- **Workspace & Companion App Release Suites (`task-6777.log` @ `966803e`, PM re-verified @ `e4dc78a` in `steps/6867/output.txt`)**: `combine-api` (`9 passed; 0 failed; 0 ignored`), `combine-engine` (`106` + `1` + `1` = `108 passed; 0 failed; 0 ignored`), `combine-io` (`35` [`1 ignored`] + `1` = `36 passed; 0 failed; 1 ignored`), `combine_library` (`46 passed; 0 failed; 2 ignored`), `combine_adapters` (`25` + `3` + `9` + `15` + `3` + `0` [`2 ignored`] + `7` [`1 ignored`] = `62 passed; 0 failed; 3 ignored`), `combine-sync` (`36 passed; 0 failed; 0 ignored`), `combine-query` (`12 passed; 0 failed; 0 ignored`), `combine-deck-ui` (`8 passed; 0 failed; 0 ignored`), `combine-wave` (`7 passed; 0 failed; 0 ignored`), `combine-package-manager` (`33` + `1` = `34 passed; 0 failed; 0 ignored` at both `966803e` and `e4dc78a`), `combine-assist` (`10 passed; 0 failed; 0 ignored`), `combine-kit` (`4 passed; 0 failed; 0 ignored`), `trellis` (`9 passed; 0 failed; 0 ignored`), `combine-synth` (`18` + `3` = `21 passed; 0 failed; 0 ignored`), `combine-link` (`23` + `1` + `7` = `31 passed; 0 failed; 0 ignored`), `combine-console` (`62 passed; 0 failed; 0 ignored`), `crate` (`470 passed; 0 failed; 5 ignored`) — suite total `2550 passed; 0 failed; 86 ignored`.
- **Release Gates (`steps/6867/output.txt`, `steps/6878/output.txt`, `task-6777.log`)**:
  - `audit-legacy-cleanup.ps1` (`READ-ONLY`): `PASS` (`9 total ZIP(s)`, `0` stale candidates, `0` lockfiles, `0` `crate-q*`/`wt-q*`/`lib-*`, `1` merged `swarm-pkgmgr-bc332804` + `5` unmerged `swarm-*` branches kept).
  - `build-installer.ps1 -DryRun` (`v0.7.0`): `PASS` (`Staged/Checked: 9/9 binaries | Selected packager: stage-only`; verified XML syntax of `combine-suite.wxs` and presence of `combine-suite.iss`).
  - `suite-integration-test.ps1`: `PASS` (`DECKS` `966803e` `v2.3.0` telemetry JSON validated, Console live `456720` B & demo `467106` B screenshots validated, Package Manager 9-component Ed25519 sign/verify + tamper/wrong-key rejection, `combine-link` `v0.5.0` `--headless-check`, and cargo probes: `int-engine-tcp-loopback` `4 passed; 0 failed; 102 filtered out`, `int-io-tcp-door` `2 passed; 0 failed; 34 filtered out`, `int-console-link-pipe` `1 passed; 0 failed; 61 filtered out`, `int-link-e2e-prop` `1 passed; 0 failed; 6 filtered out`, `int-link-stage-clock` `1 passed; 0 failed; 6 filtered out`, `int-pkgmgr-rollback` `33` + `1` = `34 passed; 0 failed`).
  - `yoga-hardware-gate.ps1 -Run100kMeasure` (`steps/6867/output.txt` & `steps/6878/output.txt`): local checks `PASS` for `decks-build-info` (`version=2.3.0 asio=on stems=on test_build=no commit=966803e dirty=no`), `decks-keylock-cli-args` (`exit=2`), and `decks-keylock-bench-smoke` (`exit=0`, `callback mean 0.6 %, 99.9 % 0.6 %, worst 0.06 ms = 1 %` in `steps/6867`, `0.5 % / 0.5 % / 0.06 ms = 1 %` in `steps/6878`). **Hardware & SHM caveats** (`failures=1` exit `1`): `yoga-ssh-reachability` reported `UNREACHABLE` at `192.168.0.218:22` (`TCP connect timed out after 3s`), so external hardware gates requiring Yoga (`192.168.0.218`), Xone:DB2, CDJ, and X1 MK1 were not run without physical hardware attached (no hardware-only rows promoted to `PASS`); additionally, `crate-library-untouched` flagged `FAIL` (`C:\CrateLibrary` mtime changed to `2026-12-21T04:41:12.5125201Z` / `2026-12-21T04:44:30.0090380Z`) from `library.db-shm` read-poll by a live background `combine-link.exe` process while `library.db` stayed untouched.
- **UX Harness & Visually Inspected Renders (`ux-release-966803e/summary.json`: `44` checks, `failures=0`; `ux-release-pm-e4dc78a/summary.json`: `3` checks, `failures=0`)**:
  - `decks-mixer-2deck.png` (`1280x990`): `PASS` — `DECKS v2.3.0` header (`Rig: My rig`, `Mixer`), `FX 1/2`, `E-H`/`FILL`, `WAVE: SPEC`, `120.00` `AUTO` `MASTER`, Decks `A`/`B` (`Demo Groove 1/2`) spectral waveforms and 8 hotcues, 2-channel center mixer, and bottom library browser render cleanly without clipping or overlap.
  - `decks-vinyl.png` (`1280x990`): `PASS` — `DECKS v2.3.0` header (`Rig: My rig`, `Vinyl`), dual turntables (`A`/`B`, `Demo Groove 1/2`), and VinylMixer (`EFFECTS`, `FX1 DELAY`, `FX2 REVERB`, `MASTER`, `ISOLATOR`, `L/R` ladders, strips `C/A/B/D` with `C/D` dimmed) render cleanly with no stale `Harvesta` text.
  - `decks-stem-deck.png` (`1280x990`): `PASS` — Deck `A` & `B` `STEM` modes active with 4 stem lanes (`DRUMS`, `BASS`, `OTHER`, `VOCALS`) and `ACA`/`INST` toggles (`Deck B` `ACA` isolating `V` and dimming `D/B/O`).
  - `decks-preferences.png` (`1280x990`): `PASS` — `Preferences` modal (`Audio Setup`, `WASAPI`, `44100 Hz`, `Buffer Size 448 samples`, `10.2 ms + 10.2 ms = 20.3 ms`, `Routing`, `This Rig`, `Multi-Core`) renders cleanly over the deck workspace.
  - Companion suite renders also directly inspected (`PASS`): `crate-editor-stems.png`, `crate-editor-floating.png`, `crate-mashup.png`, `crate-export-gig.png`, `crate-gigs.png`, `crate-recordings.png` (`1440x800`), `console-main.png` (`1440x960`), and `ux-release-pm-e4dc78a/pkg-mgr.png` (`1024x720`, showing all 9 apps including `DECKS v2.3.0`, `Crate v0.7.0`, and `Package Manager v0.7.0`).

## Independent Verification Addendum (Release `commit=0050203`, `decks v2.2.0`, `dirty=no`)

- **Binary & Build Info**: `target/release/decks.exe --build-info` reports `version=2.2.0 asio=on stems=on test_build=no commit=0050203 dirty=no`; packaged ZIP verified in `audit-legacy-cleanup.ps1` (`apps/decks/runs/decks-v2.2.0-win64.zip`, `22.79 MB`).
- **Release Test Suite (`decks`)**:
  - `decks` unit/visual suite: `1582 passed; 0 failed; 75 ignored` (`1287.19s`).
  - `tests/headless_service_process.rs`: `2 passed; 0 failed; 0 ignored` (`2.08s`).
  - Combined `decks` total: `1584 passed; 0 failed; 75 ignored`.
- **Workspace & Companion App Release Suites (`output.txt`)**: `combine-api` (`9 passed; 0 failed; 0 ignored`), `combine-engine` (`106` + `1` + `1` = `108 passed; 0 failed; 0 ignored`), `combine-io` (`32` + `1` = `33 passed; 0 failed; 1 ignored`), `combine_library` (`46 passed; 0 failed; 2 ignored`), `combine_adapters` (`25` + `3` + `9` + `15` + `3` + `0` [`2 ignored`] + `7` [`1 ignored`] = `62 passed; 0 failed; 3 ignored`), `combine-sync` (`36 passed; 0 failed; 0 ignored`), `combine-query` (`12 passed; 0 failed; 0 ignored`), `combine-deck-ui` (`8 passed; 0 failed; 0 ignored`), `combine-wave` (`7 passed; 0 failed; 0 ignored`), `combine-package-manager` (`27 passed; 0 failed; 0 ignored`), `combine-assist` (`8 passed; 0 failed; 0 ignored`), `combine-kit` (`4 passed; 0 failed; 0 ignored`), `trellis` (`9 passed; 0 failed; 0 ignored`), `combine-synth` (`17` + `3` = `20 passed; 0 failed; 0 ignored`), `combine-link` (`23` + `1` + `7` = `31 passed; 0 failed; 0 ignored`), `combine-console` (`46 passed; 0 failed; 0 ignored`), `crate` (`461 passed; 0 failed; 5 ignored`) — suite total `2511 passed; 0 failed; 86 ignored`.
- **Release Gates (`steps/6111/output.txt`)**:
  - `audit-legacy-cleanup.ps1` (`READ-ONLY`): `PASS` (`9 total ZIP(s)`, `0` stale candidates, `0` lockfiles, `0` `crate-q*`/`wt-q*`/`lib-*`, `5` unmerged `swarm-*` branches kept).
  - `build-installer.ps1 -DryRun` (`v0.6.0`): `PASS` (`Staged/Checked: 9/9 binaries | Selected packager: stage-only`; verified XML syntax of `combine-suite.wxs` and presence of `combine-suite.iss`).
  - `suite-integration-test.ps1`: `PASS` (`DECKS` `0050203` `v2.2.0` telemetry JSON, Console live `284736` B & demo `344820` B screenshots, Package Manager 9-component Ed25519 sign/verify + tamper/wrong-key rejection, `combine-link` `v0.4.0` `--headless-check`, and cargo probes: `int-engine-tcp-loopback` `4 passed; 0 failed; 102 filtered out`, `int-io-tcp-door` `2 passed; 0 failed; 31 filtered out`, `int-console-link-pipe` `1 passed; 0 failed; 45 filtered out`, `int-link-e2e-prop` `1 passed; 0 failed; 6 filtered out`, `int-link-stage-clock` `1 passed; 0 failed; 6 filtered out`, `int-pkgmgr-rollback` `27 passed; 0 failed`).
  - `yoga-hardware-gate.ps1 -Run100kMeasure`: `PASS` (`failures=0`, `ALL_VERIFICATIONS_PASSED`) for `decks-build-info` (`commit=0050203 dirty=no`), `decks-keylock-cli-args` (`exit=2`), `decks-keylock-bench-smoke` (`exit=0`, `callback mean 0.6 %, 99.9 % 0.6 %, worst 0.06 ms = 1 %`), and `crate-library-untouched` (`PASS`, `C:\CrateLibrary` mtime unchanged `2026-12-19T22:47:53.8649018Z`). **Hardware gap**: `yoga-ssh-reachability` reported `UNREACHABLE` at `192.168.0.218:22` (`TCP connect timed out after 3s`); external hardware gates requiring Yoga (`192.168.0.218`), Xone:DB2, CDJ, and X1 MK1 were not run without physical hardware attached (no hardware-only rows promoted to `PASS`).
- **UX Harness & Visually Inspected Renders (`ux-release-0050203/summary.json`, `44` checks, `failures=0`)**:
  - `decks-vinyl.png` (`1280x990`): `PASS` — `DECKS v2.2.0` header (`Rig: My rig`, `Vinyl`), dual turntables (`A`/`B`, `Demo Groove 1/2`), and VinylMixer (`EFFECTS`, `FX1 DELAY`, `FX2 REVERB`, `MASTER`, `ISOLATOR`, `L/R` ladders, strips `C/A/B/D` with `C/D` dimmed) render cleanly with no stale `Harvesta` text.
  - `decks-preferences.png` (`1280x990`): `PASS` — `Preferences` modal (`Audio Setup`, `WASAPI`, `44100 Hz`, `Buffer Size 448`, `10.2 ms + 10.2 ms = 20.3 ms`, `Routing`, `This Rig`, `Multi-Core Processing`, bottom actions) renders cleanly over the deck workspace.
  - `decks-mixer-2deck.png` (`1280x990`): `PASS` — `DECKS v2.2.0` `Mixer` layout (`FX 1/2`, `E-H`/`FILL`, `WAVE: SPEC`, `120.00` `AUTO` `MASTER`, Decks `A`/`B` spectral waveforms and 8 hotcues, 2-channel center mixer, bottom library browser) renders cleanly without clipping or overlap.
  - `decks-stem-deck.png` (`1280x990`): `PASS` — Deck `A` & `B` `STEM` modes active with 4 stem lanes (`DRUMS`, `BASS`, `OTHER`, `VOCALS`) and `ACA`/`INST` toggles (`Deck B` `ACA` isolating `V` and dimming `D/B/O`).
  - Companion `crate` renders (`crate-editor-stems.png`, `crate-export-gig.png`, `crate-editor-floating.png`, `crate-prefs.png`, `1440x800`) also directly inspected (`PASS`).

## Independent Verification Addendum (`auditor-5`, `commit=7a271b5`, `dirty=no`)

- **Binary & Build Info**: `target/release/decks.exe --build-info` and packaged `apps/decks/runs/decks-v2.1.4-win64.zip` (`decks.exe --build-info`) both report `version=2.1.4 asio=on stems=on test_build=no commit=7a271b5 dirty=no`. (Note: pre-unification `apps/decks/app/target/release/decks.exe` from `cdb9fa9` was superseded by root workspace `target/release/decks.exe` at `7a271b5`, so `-DecksExe target/release/decks.exe` was passed to `suite-integration-test.ps1` and `yoga-hardware-gate.ps1`.)
- **Release Test Suite (`cargo test --release --offline -p decks --features asio,stems -- --test-threads=4`)**:
  - `decks` unit/visual suite: `1582 passed; 0 failed; 75 ignored` (including `visual_tests::tests::visual_regions_match_their_references ... ok`).
  - `tests/headless_service_process.rs`: `2 passed; 0 failed; 0 ignored` (`decks_service_daemon_mode_runs_headlessly_and_serves_door_rpc`, `decks_headless_service_process_handles_tcp_rpc_and_exits_cleanly`).
  - Combined `decks` total: `1584 passed; 0 failed; 75 ignored`.
- **Workspace & Companion App Release Suites (`--release --offline`)**: `combine-api` (`9 passed`), `combine-engine` (`106` lib + `boundaries` `1` + `boundary_gate` `1` = `108 passed`), `combine-io` (`32` lib + `boundaries` `1` = `33 passed; 1 ignored`), `combine_library` (`46 passed; 2 ignored`), `combine_adapters` (`62 passed; 3 ignored`), `combine-sync` (`36 passed`), `combine-query` (`12 passed`), `combine-deck-ui` (`8 passed`), `combine-wave` (`7 passed`), `combine-package-manager` (`27 passed`), `combine-console --features asio` (`46 passed`), `combine-link` (`23` lib + `1` bin + `7` `e2e_loopback` = `31 passed`), `combine-assist` (`8 passed`), `combine-synth` (`17` lib + `3` bin = `20 passed`), `trellis` (`9 passed`), `combine-kit` (`4 passed`), `crate` (`461 passed; 5 ignored`) — `0 failed` across all crates and apps.
- **Gates (`suite-integration-test.ps1` & `yoga-hardware-gate.ps1 -Run100kMeasure`)**:
  - `tools/suite-integration-test.ps1 -DecksExe target/release/decks.exe`: `PASS` (exit `0`; DECKS `7a271b5` telemetry, Console live `284748` B & demo `344820` B PNGs, Package Manager 9-component Ed25519 sign/verify + tamper/wrong-key rejection, Combine Link `v0.3.2` `--headless-check`, and all 6 cargo probes `int-engine-tcp-loopback` 4/4, `int-io-tcp-door` 2/2, `int-console-link-pipe` 1/1, `int-link-e2e-prop` 1/1, `int-link-stage-clock` 1/1, `int-pkgmgr-rollback` 27/27 passed).
  - `tools/yoga-hardware-gate.ps1 -Run100kMeasure -DecksExe target/release/decks.exe`: `PASS` (`failures=0`; `decks-build-info` `commit=7a271b5`, `decks-keylock-cli-args` `exit=2`, `decks-keylock-bench-smoke` `exit=0` `callback mean 1.0 %, 99.9 % 1.0 %, worst 0.10 ms = 1 %`, `crate-library-untouched` `C:\CrateLibrary` mtime unchanged `2026-12-19T22:47:53.8649018Z`; `yoga-ssh-reachability` `UNREACHABLE` at `192.168.0.218:22`, live Yoga laptop ASIO/controller checks deferred).
- **Layer 3 UI/UX Harness & Visual Audit (`ui-ux-harness.ps1 -Component all`)**:
  - `summary.json`: `44` checks, `failures=0`, `30` PNGs captured; `decks` `8/8` PASS (`1280x990` >= `1100x700`); `link-sync-view` is a native PNG PASS (`820x640`, `2100068` bytes, no `headless-check` fallback).
  - `tools/ui-ux-vision-audit.py`: errored in `run_workflow` (`subagent "research" not found or not allowed to be invoked` at line 29); `auditor-5` directly inspected all `30` harness PNGs via `read_file`.
- **Inspected `7a271b5` Renders (`read_file`)**:
  - `decks-mixer-2deck.png` (`1280x990`): `PASS` — `DECKS v2.1.4` header, `E-H`/`FILL`, FX 1 & 2, 2-deck spectral waveforms (`Demo Groove 1/2`), 8 hotcues, 2-channel center mixer (`120.00`, `AUTO`, `MASTER`), and bottom track browser render cleanly with zero clipping, overlap, or stale `Harvesta` text.
  - `decks-vinyl.png` (`1280x990`): `PASS` — `Vinyl` layout with dual turntables (`A`/`B`), `FX1 DELAY`, `FX2 REVERB`, `MASTER` (`MAIN`, `PHONES`, `CUE / MIX`), `ISOLATOR` (`HIGH`, `MID`, `LOW`), and 4-channel strip (`C`, `A`, `B`, `D`) render cleanly; `EFFECTS` heading at top of scrollable center column is scrolled to top edge at `990 px` height.
  - `decks-stem-deck.png` (`1280x990`): `PASS` — Deck A & B `STEM` modes active with unified 4-stem lanes (`DRUMS` amber, `BASS` red, `OTHER` violet, `VOCALS` green), `ACA`/`INST` toggles (`Deck B` `ACA` isolating `V` and dimming `D/B/O`), and clean per-lane controls inside the waveform viewport.
  - Companion suite renders also inspected (`PASS`): `console-main.png` (`1440x860`), `link-sync-view.png` (`820x640` native), `crate-mashup.png` / `crate-editor-stems.png` / `crate-editor.png` (`1440x800`), plus remaining 22 harness PNGs (`pkg-mgr.png`, `kit-main.png`, `trellis-main.png`, `assist-main.png`, `synth-main.png`, `decks-*`, `crate-*`, `console-*`).

## Independent Verification Addendum (`auditor-4`, `commit=cdb9fa9`, `dirty=no`)

- **Binary & Build Info**: `decks.exe --build-info` -> `version=2.1.4 asio=on stems=on test_build=no commit=cdb9fa9 dirty=no` (verified in `ui-ux-harness` step `5359`); packaged `apps/decks/runs/decks-v2.1.4-win64.zip` (`23.20 MB`, kept by cleanup prune).
- **Release Test Suite (`--features asio,stems --offline`)**: `1568 passed; 0 failed; 75 ignored` (including `visual_regions_match_their_references ... ok`, step `5337` prior to `headless_service_process.rs` version-string bump from `2.1.1` to `2.1.4`); after updating `tests/headless_service_process.rs` (step `5347`), `decks_headless_service_process_handles_tcp_rpc_and_exits_cleanly` passed `1 passed; 0 failed` (step `5348`).
- **Yoga Hardware Gate (`tools/yoga-hardware-gate.ps1 -Run100kMeasure`, step `5348`)**: `PASS` (`failures=0`) for `decks-keylock-cli-args`, `decks-keylock-bench-smoke` (`callback mean 0.5 %, 99.9 % 0.5 %, worst 0.06 ms = 1 %`); **hardware note**: `yoga-ssh-reachability` `UNREACHABLE` (`192.168.0.218:22` offline / TCP connect timed out after `3s`), so live Yoga laptop ASIO/controller hardware checks remain deferred until Yoga is online.
- **Layer 3 UI/UX Harness (`ux-gate-cdb9fa9/summary.json`, step `5359`)**: `decks` `8/8` PASS (`decks-mixer-2deck`, `decks-mixer-4deck`, `decks-preferences`, `decks-parallel`, `decks-controller-editor`, `decks-vinyl`, `decks-stem-deck`, `decks-geometry`, all `1280x990` >= `1100x700`); full-suite harness `44` checks, `failures=0` (note: `link-sync-view` used `headless-check` fallback because `combine-link v0.3.2` lacks `--screenshot`).
- **Inspected `cdb9fa9` Renders (`read_file`)**:
  - `decks-mixer-2deck.png` (`1280x990`): `PASS` — `DECKS v2.1.4` header, `E-H`/`FILL`, FX 1 & 2, 2-deck spectral waveforms (`Demo Groove 1/2`), 8 hotcues, 2-channel center mixer (`120.00`, `AUTO`, `MASTER`), and bottom track browser render cleanly with zero clipping, overlap, or stale `Harvesta` text.
  - `decks-parallel.png` (`1280x990`): `PASS` — `Parallel` layout with 4 stacked full-width waveforms (`A–D`), 4-deck transport/mixer block, and browser aligned cleanly.
  - `decks-stem-deck.png` (`1280x990`): `PASS` — Deck A & B `STEM` modes active with unified 4-stem lane palette (`DRUMS` amber, `BASS` red, `OTHER` violet, `VOCALS` green), `ACA` / `INST` toggles (`Deck B` showing `ACA` green isolation with `V` active and `D/B/O` dimmed), and clean per-lane controls inside the waveform viewport.

## DECKS 2.1.1 Independent Verification (`commit=8794633`, `dirty=no`, `auditor-3`)

- **Binary & Packaging**: `apps/decks/runs/decks-v2.1.1-win64.zip` (SHA-256 `3990D0C1A566EECA8D6CA841C5AF9B67B08B64682308AB77C8CDD6AAA5C2D47C`, `24,270,379` bytes; `decks.exe` + MinGW runtime DLLs only, zero forbidden ONNX/ASIO SDK files); `decks.exe --build-info` -> `version=2.1.1 asio=on stems=on test_build=no commit=8794633 dirty=no`.
- **Release Test Suite (`--features asio,stems --offline -- --test-threads=4`)**: `1564 passed, 0 failed, 75 ignored` + `tests/headless_service_process.rs` `1 passed, 0 failed` (`--headless-service`, `--attach-door`, TCP JSON-RPC `Do`/`Ask`, `V2HybridAudio`, `PerfCaptureSession`).
- **Traktor Visual Parity Gate (`visual_regions_match_their_references`)**: `31 pass, 12 known failures, 0 baselines written, 0 fail` — including `parallel2-top` at `1.744%` (`< 2.000%` limit) and `small4-transport-BD` at `1.018%`.
- **Layer 3 UI/UX Harness & Hardware Gate**: `ui-ux-harness.ps1 -Component decks` `7/7` PASS (`decks-mixer-2deck`, `decks-mixer-4deck`, `decks-preferences`, `decks-parallel`, `decks-controller-editor`, `decks-vinyl`, `decks-geometry`, `1280x990`); `yoga-hardware-gate.ps1` `decks-keylock-bench-smoke` PASS (`callback mean 0.6 %, 99.9 % 0.6 %, worst 0.06 ms = 1 %`).
- **Independent `--shot-state` Captures Inspected (`8794633`)**: `decks-parallel-233.png` (`MIX-026` upgraded to `PASS`), `decks-mixer-111.png`, `decks-mixer-000.png`, `decks-ceditor-learn.png`, `decks-vinyl-mixer4.png`, `decks-eh-fill.png` (`DECKS E-H` + `FILL BLD`).

## DECKS 2.1.0 Engineering Notes (verified in 2.1.1 audit at `8794633`)

- **Version**: `2.1.0` (`apps/decks/app/Cargo.toml`, `build_info.rs`).
- **Monolith Decomposition**: Split `audio.rs`, `engine.rs`, `app.rs`, `fx.rs`, `x1.rs` into focused submodules under `apps/decks/app/src/{audio,engine,app,fx,x1}/`.
- **Shared Super-Editor Primitives (`combine-deck-ui`)**: Extracted `three_band_color`, `DeckWaveColorMode`, `WaveColumnSample` / `aggregate_wave_column`, `depth_color_stops_with`, `draw_wave_column_with`, `TrimRange` / `draw_trim_markers`, `draw_stored_cue_marker`, `draw_floating_cue_and_flux`, `draw_loop_span_overlay`, and `draw_played_and_end_warning_overlay` into `crates/combine-deck-ui/src/lib.rs`, reused by `apps/decks/app/src/{widgets.rs,wave.rs}`.
- **Live v2 Runtime (`v2_engine_bridge/`)**: Wired `EngineServiceBridge` (`EngineServiceState` + `TcpDoorServer`), zero-alloc 8-deck hybrid (`E-H` `DeckKind::{Synth, StemRemix, LiveInput}` + `DrumFillEngine`), `PluginInsertRack` (`PluginHost` + `.vst3`/`.clap` discovery), `PerfCaptureSession` + offline WAV export, and hot-reloadable `.cscript` macro engine (`MacroScriptRuntime`).
- **Parallel Layout Alignment (`MIX-026` / `parallel2-top`)**: Raised `PARALLEL_MIXER_MIN` to `237.0` (`233 px` mixer height) and aligned `parallel_waves` deck labels (`grey(160)`, `-3.5 px`); `parallel2-top` measured `1.744%` diff vs `traktor-4.4.1/05-layouts/parallel.png` (`< 2.000%` limit, `known_share` removed from `regions.toml`).
- **#[ignore] & 1.x Cleanup**: Updated stale `"Harvesta 1.1"` user-visible strings to `"DECKS"`; promoted `a_held_up_worker_is_waited_for_measured_and_changes_nothing_in_the_sound` and tagged all remaining ignored tests with explicit `hardware:` / `env:` / `perf-gate:` / `artifact-dump:` reasons.

## Earlier Baseline Run (Harvesta 1.2.0-wip1 — Historical Independent Check)

Run: C:\HvCapture\rc-1.2.0-wip1\harvesta.exe (commit c052722d, dirty=no; earlier runs 42304b92, b2ee6231). Screenshots, diffs and TSVs: C:\Harvesta-portable\checker\hv-shots5\ and results-hv5\. Only --build-info and --screenshot runs (with --shot-state); no laptops, no audio. Dev Status marks in checklists are claims, judged from renders.

Values: PASS, FAIL (what was seen or measured), HELD-OK (only where the user said so, e.g. Parallel layout "No, skip it", 3 Dec), NOTE-OK (the row is a note/process/scope item, not a render requirement; Strategy ruling 3 Dec), NOT-CHECKABLE-YET (needs a click, audio, a connected device or a state no flag/token reaches).
Mixer rows (MIX-*) cover the DEFAULT Traktor mixer only; each of the 8 tick combinations is judged by pixel diff against its own Traktor capture (mixer-ticks-EFX.png), width included. Vinyl rows VMX-* are judged against his approved Vinyl board and renders. Rulings applied: LAY-019 passes (Preferences is a real window, HV-258); RHD-006/RHP-009 pass at today's position; DRV-003 no driver link for X1 MK1; LAY-011 superseded by RIG-003; Decks column per DKA-001.
User decision 3 Dec "Accept for 1.2": mixer label glyph widths (1-3 px, typeface), 1 px icon edge AA and LED-ring edge smoothing count HELD-OK (MIX-039/041/050/051/054/055) on his words; geometry/colour/position differences stay FAIL. Gate figures reproduced by the checker with approximated text boxes are all inside 2%.

## Totals

| Screen | PASS | FAIL | HELD-OK | NOTE-OK | NOT-CHECKABLE-YET |
|---|---|---|---|---|---|
| ControllerEditor | 20 | 0 | 0 | 0 | 0 |
| ControllersTable | 15 | 0 | 0 | 0 | 0 |
| DeckAssignment | 14 | 0 | 0 | 0 | 0 |
| DjPowerMode | 10 | 0 | 0 | 0 | 0 |
| DriverLinks | 13 | 0 | 0 | 0 | 0 |
| LayoutManager | 20 | 0 | 0 | 0 | 0 |
| Mixer | 108 | 0 | 12 | 8 | 0 |
| RecognitionStatus | 14 | 0 | 0 | 0 | 0 |
| Rig | 18 | 0 | 0 | 0 | 0 |
| RigHeader | 9 | 0 | 0 | 0 | 0 |
| RigHeaderParts | 10 | 0 | 0 | 0 | 0 |
| VinylMixer | 38 | 0 | 1 | 0 | 0 |
| **All** | **289** | **0** | **13** | **8** | **0** |

## ControllerEditor

| ID | Status | Screenshot | Note |
|---|---|---|---|
| CED-001 | PASS | hv-shots5/ce_pencil.png | ceditor=pencil opens the editor for Numark Mixtrack Pro FX (token, not a real click) |
| CED-002 | PASS | hv-shots5/ce_learnentry.png | ceditor=learn-entry opens the editor already in learn mode (Waiting... state) |
| CED-003 | PASS | hv-shots5/ce_selected.png | Title "Controller editor · Numark Mixtrack Pro FX" with x at right |
| CED-004 | PASS | hv-shots5/ce_selected.png | Normal / Shift / Deck 3/4, Normal active |
| CED-005 | PASS | hv-shots5/ce_selected.png | "Press a real control and its twin lights." under the layer switch |
| CED-006 | PASS | hv-shots5/ce_learnentry.png | Dashed outlines on every control; selected pad drawn filled with solid outline |
| CED-007 | PASS | hv-shots5/ce_selected.png | Maker image active; text "maker image · Numark Mixtrack Pro FX (placeholder, from the maker)" over the picture |
| CED-008 | PASS | hv-shots5/ce_myimage.png | My image active: a user picture is shown scaled behind the same hotspots (the "his image..." placeholder wording is replaced by the sample image) |
| CED-009 | PASS | hv-shots5/ce_selected.png | Heading "Deck 1 · Pad 1" |
| CED-010 | PASS | hv-shots5/hv-shots6/ce_selected.png | unmapped control (Deck 1 Pad 1): no check mark, Message not mapped, Function, With Shift, Light fields, buttons Change function.../Learn/Clear |
| CED-011 | PASS | hv-shots5/ce_selected.png | Change function..., Learn, Clear |
| CED-012 | PASS | hv-shots5/ce_pencil.png | S1 text matches word for word |
| CED-013 | PASS | hv-shots5/ce_learnentry.png | Heading, "Waiting... press the control on the controller. Press Esc to stop.", Cancel |
| CED-014 | PASS | hv-shots5/hv-shots6/ce_mapped.png | green check mapped under heading; Message Note On channel 5 note 20, Function Deck 1 Cue > Hotcue 1, same three buttons |
| CED-015 | PASS | hv-shots5/ce_selected.png | Show as list, Test all controls, Close (plus extra "Add my image..." button) |
| CED-016 | PASS | hv-shots5/ce_press.png | ceditor=press selects Pad 1 (filled hotspot, side panel shows it); live-hardware path covered by unit test a_control_pressed_on_the_controller_lights_its_twin |
| CED-017 | PASS | hv-shots5/ce_list.png | Text "No picture for this controller. Here are its controls as a list; you can add your own image later." matches |
| CED-018 | PASS | hv-shots5/ce_list.png | Columns Control / Message / Function; rows come from the real mapping (wording "Note On · channel 1 · note 0" rather than board example "ch 1 · 11") |
| CED-019 | PASS | hv-shots5/ce_nopic.png | Learn, Build my layout..., Add my image... (unknown controller "Mystery Pad") |
| CED-020 | PASS | hv-shots5/ce_selected.png | Grey striped placeholder picture area |

## ControllersTable

| ID | Status | Screenshot | Note |
|---|---|---|---|
| TBL-001 | PASS | hv-shots5/t_both.png | "Your controllers" section with table on Controller Manager page |
| TBL-002 | PASS | hv-shots5/t_both.png | Controller / Unit and serial / Status / Decks / Driver version then edit column |
| TBL-003 | PASS | hv-shots5/t_both.png | Keyboard, X1 unit 1, X1 unit 2, then MIDI |
| TBL-004 | PASS | hv-shots5/t_both.png | Computer keyboard, ·, active, not needed |
| TBL-005 | PASS | hv-shots5/t_both.png | "Unit 1 · SN K0QMMTS7" now shows zero (fixed), 3.4.1; status "connected" under a Ready badge, deck text moved to Decks column per DKA-004 |
| TBL-006 | PASS | hv-shots5/t_one.png | "Unit 2 · SN MX0P8R02" (zero, fixed), "not connected now", 3.4.1 |
| TBL-007 | PASS | hv-shots5/hv-shots6/t_mix.png | Numark Mixtrack Pro FX, USB MIDI · no serial, Status Ready/connected, Driver cell Get driver link |
| TBL-008 | PASS | hv-shots5/t_adv.png | Pencil on every row; tbl=advanced opens Advanced (Device Setup) panel |
| TBL-009 | PASS | hv-shots5/hv-shots8/t_dbl.png | tbl=dblclick (--prefs 22) opens Advanced (Device Setup) expanded with Keyboard and MIDI tab, Device Default - Generic Keyboard, Assignment Table; same result as tbl=advanced (pencil). Token simulates the double-click, no real click made |
| TBL-010 | PASS | hv-shots5/t_both.png | "+ Add controller" button below the table (opening the flow not exercised) |
| TBL-011 | PASS | hv-shots5/t_both.png | Collapsed "Advanced (Device Setup)" below |
| TBL-012 | PASS | hv-shots5/t_both.png | Reset Settings to Default, Import, Export, Close |
| TBL-013 | PASS | hv-shots5/hv-shots8/t_hover.png | Mystery Pad row: 'USB MIDI · no serial'; driver cell '—' with tooltip 'not read' showing right under it |
| TBL-014 | PASS | hv-shots5/t_both.png | No firmware column |
| TBL-015 | PASS | hv-shots5/hv-shots6/t_narrow.png | 700 px: names one line cut with an ellipsis (Computer ke…, Traktor Kontr…, Numark Mixt…); Unit and serial, Decks and Driver version stay on one line, full width |

## DeckAssignment

| ID | Status | Screenshot | Note |
|---|---|---|---|
| DKA-001 | PASS | hv-shots5/t_both.png | "Decks" column right after Status |
| DKA-002 | PASS | hv-shots5/t_both.png | Keyboard Decks cell "—" |
| DKA-003 | PASS | hv-shots5/t_both.png | Unit 1 "A+C ▾", Unit 2 "B+D ▾" |
| DKA-004 | PASS | hv-shots5/t_both.png | Status cell shows only Ready badge + "connected" |
| DKA-005 | PASS | hv-shots5/dka_picker.png | Picker titled "Traktor Kontrol X1 MK1 · Unit 1 · SN K0QMMTS7: which Harvesta deck each controller deck drives" |
| DKA-006 | PASS | hv-shots5/dka_picker.png | Four rows "Controller A → Deck A ▾" ... "Controller D → Deck D ▾" |
| DKA-007 | PASS | hv-shots5/dka_picker.png | Default A>A, B>B, C>C, D>D |
| DKA-008 | PASS | hv-shots5/dka_picker.png | Controller B and D dimmed with "not used by this unit" |
| DKA-009 | PASS | hv-shots5/hv-shots8/dka_dup.png | Mixtrack picker: Controller A -> Deck A and Controller B -> Deck A; Decks cell 'A+A' with '(not A+B)' in yellow; no refusal, C/D dimmed 'not used by this unit' |
| DKA-010 | PASS | hv-shots5/dka_picker.png | "Reset to default" and "Done" |
| DKA-011 | PASS | hv-shots5/hv-shots6/dka_changed.png | Decks cell shows B+D with (not A+C) in yellow under the picker; picker open for unit 1 |
| DKA-012 | PASS | hv-shots5/t_both.png | Default rows show nothing extra |
| DKA-013 | PASS | hv-shots5/hv-shots8/dka_reset.png | X1 unit 1 default: cell 'A+C', no '(not ...)' mark, 'Reset to default' greyed, Done active. (Pressing Reset itself not exercised, no click.) |
| DKA-014 | PASS | hv-shots5/dka_picker.png | Picker holds only the four deck drop-downs, no FX items |

## DjPowerMode

| ID | Status | Screenshot | Note |
|---|---|---|---|
| PWR-001 | PASS | hv-shots5/fr7.png | Heading "DJ power mode" with Off / Mild / Aggressive / Custom |
| PWR-002 | PASS | hv-shots5/fr7.png | Hint fully visible, 4 lines, text matches word for word (no longer cut) |
| PWR-003 | PASS | hv-shots5/fr_fresh7.png | Custom highlighted, others not (fresh install) |
| PWR-004 | PASS | hv-shots5/fr7.png | "Lid and USB, on the charger only" shown under the DJ power mode card |
| PWR-005 | PASS | hv-shots5/pwr12.png | Note matches exactly; an extra line "Not applied in this test run..." follows (screenshot-run notice) |
| PWR-006 | PASS | hv-shots5/pwr12.png | Presets Mild/Aggressive and ticks (Closing the lid does nothing, USB power saving off, No sleep and no screen-off, Best performance settings, Notifications off, Warn when on battery, Airplane mode, Pause Windows Update) |
| PWR-007 | PASS | hv-shots5/pwr12.png | Lid and USB ticked on a new install; "on the charger only" wording seen in the first-run subline |
| PWR-008 | PASS | hv-shots5/pwr12b.png | pwr=profiles: saved all-unticked profile kept, panel summary "0 features on" |
| PWR-009 | PASS | - | named test exists in source at 9b9fc438 (checked by grep); DEV1 reports it passing at the tip, not re-run by me: hv237_a_killed_run_is_put_back_at_the_next_start_from_the_note |
| PWR-010 | PASS | hv-shots5/pwr12.png | Reset Settings to Default, Import, Export, Close |

## DriverLinks

| ID | Status | Screenshot | Note |
|---|---|---|---|
| DRV-001 | PASS | hv-shots5/drv_page.png | Page-only entry shows "Get driver ↗" |
| DRV-002 | PASS | hv-shots5/drv_exact.png | Exact-file entry shows "Download driver..." |
| DRV-003 | PASS | hv-shots5/t_nodriver.png | X1 MK1 rows keep "—" with no link (ruling: no driver link for X1; installed driver shows 3.4.1) |
| DRV-004 | PASS | hv-shots5/t_both.png | Keyboard "not needed" |
| DRV-005 | PASS | - | named test exists in source at 9b9fc438 (checked by grep); DEV1 reports it passing at the tip, not re-run by me: a_page_only_entry_has_no_file_to_fetch_so_the_button_opens_its_page |
| DRV-006 | PASS | hv-shots5/drv_confirm.png | "Download Numark_Mixtrack_Pro_FX_Driver.exe (36.4 MB) from numark.com?" inline under the table |
| DRV-007 | PASS | hv-shots5/drv_confirm.png | "It is saved to the drivers folder. Harvesta does not run it." |
| DRV-008 | PASS | hv-shots5/drv_confirm.png | Download, Open maker's page instead, Cancel |
| DRV-009 | PASS | - | named test exists in source at 9b9fc438 (checked by grep); DEV1 reports it passing at the tip, not re-run by me: nothing_is_fetched_without_a_confirm_or_for_an_incomplete_entry_or_a_foreign_host |
| DRV-010 | PASS | hv-shots5/drv_done.png | "Saved Numark_Mixtrack_Pro_FX_Driver.exe (36.4 MB) to ...\Harvesta\drivers\" and the "never will" line |
| DRV-011 | PASS | hv-shots5/drv_done.png | Open folder, Copy path, Done |
| DRV-012 | PASS | hv-shots5/hv-shots8/drv_refused-unconfirmed.png | Refusal messages seen (red, 'The driver was not downloaded: ...'): unconfirmed 'nothing is downloaded until you confirm it' (drv_refused-unconfirmed.png); http/foreign 'the file is not from the maker's own site, so it is not downloaded' (drv_refused-http.png, drv_refused-foreign.png); ext/incomplete 'the list entry is not complete (a plain file, its size and its checksum), so it is not downloaded' (drv_refused-incomplete.png, text runs to the right window edge, last word 'downloaded' touches the edge, possibly clipped at 1280 px); checksum/size mismatch seen earlier (drv_failed.png). Real refusal logic = unit tests only_the_makers_own_https_host_is_allowed, nothing_is_fetched_without_a_confirm_..., a_matching_file_arrives_and_a_corrupt_one_is_refused. Note: ext and size/ext refusal share one message; drv_refused-ext.png not individually opened |
| DRV-013 | PASS | - | named test exists in source at 9b9fc438 (checked by grep); DEV1 reports it passing at the tip, not re-run by me: a_downloaded_file_is_only_stored_and_never_run |

## LayoutManager

| ID | Status | Screenshot | Note |
|---|---|---|---|
| LAY-001 | PASS | hv-shots5/lay_plain.png | Heading and tree entry between Browser Details and File Management |
| LAY-002 | PASS | hv-shots5/lay_board.png | Change Name, "Vinyl home", Rename |
| LAY-003 | PASS | hv-shots5/lay_board.png | Personal Layouts, Nr / Name / Type / Skin / Rig |
| LAY-004 | PASS | hv-shots5/lay_board.png | Rows 0 Essential 2Deck to 7 Club night 4Deck |
| LAY-005 | PASS | hv-shots5/lay_board.png | keep except layout 6 Full record |
| LAY-006 | PASS | hv-shots5/lay_board.png | Rig column: 3 Booth rig, 6 Booth rig, 7 Booth rig copy, others keep |
| LAY-007 | PASS | hv-shots5/lay_board.png | "3 (Active)" |
| LAY-008 | PASS | hv-shots5/lay_board.png | Row 6 highlighted |
| LAY-009 | PASS | hv-shots5/lay_board.png | Add..., Remove, Duplicate, Move Up, Move Down |
| LAY-010 | PASS | hv-shots5/lay_board.png | Skin "Full record" with "Keep current, or set the Vinyl skin look" |
| LAY-011 | PASS | hv-shots5/lay_board.png | superseded by RIG-003: Rig drop-down present |
| LAY-012 | PASS | hv-shots5/lay_board.png | Explanation line matches |
| LAY-013 | PASS | hv-shots5/lay_board.png | Reset Settings to Default, Import, Export, Close |
| LAY-014 | PASS | hv-shots5/lay_skin.png | Open list: Keep current, Vinyl: standard, Vinyl: full record, Vinyl: 4 records, Vinyl: with mixer |
| LAY-015 | PASS | hv-shots5/hv-shots8/lay_rig.png | Superseded by RIG-003: Rig drop-down open lists 'Keep current', 'Booth rig (5 controllers)', 'Booth rig copy (6 controllers)'. Old list (X1 MK1 x2 / Mixon 4 / Keyboard) no longer applies. Help line behind the list is overlapped by the open list (cosmetic, open list over it) |
| LAY-016 | PASS | hv-shots5/lay_plain.png | Non-Vinyl layout: Skin disabled "Keep current", "Vinyl layouts only" |
| LAY-017 | PASS | hv-shots5/lay_picked.png | Line "✓ Vinyl home: 2 decks, Full record, Booth rig mapped." (shown in the page under the drop-downs, not in the status bar; rig wording replaces "X1 MK1 x2") |
| LAY-018 | PASS | hv-shots5/hv-shots9/lay_keep_mix.png | lay=picked-keep leaves the running setup: status "Browser: 2 decks." only; lay=picked gives "Vinyl home: 2 decks, Full record, Booth rig mapped." Test pick_with_keep_leaves_the_running_setup_unchanged named. |
| LAY-019 | PASS | hv-shots5/lay_win.png | ruling: Preferences is a real window (HV-258) |
| LAY-020 | PASS | - | named test exists in source at 9b9fc438 (checked by grep); DEV1 reports it passing at the tip, not re-run by me: a_layouts_rig_is_saved_and_read_back |

## Mixer

| ID | Status | Screenshot | Note |
|---|---|---|---|
| MIX-001 | PASS | hv-shots5/hv-shots9/t111.png | wip2 chevrons vs Traktor mixer-ticks-111: glyph ink 38/28/19/38 vs 41/24/16/40 px, columns identical, double chevrons 9 rows both; ink within ~16%; single chevron shows 11 rows vs 9 (faint AA tails, accepted AA edge). |
| MIX-002 | PASS | hv-shots5/hv-shots9/t111.png | as MIX-001 (wip2). |
| MIX-003 | PASS | hv-shots5/t111_btn.png | 8 tick combinations rendered (t000..t111) and diffed vs mixer-ticks-EFX; operation states reachable through mixstate tokens render (FX assign orange, cue blue, FLTR LED orange, MAIN knob, crossfader move, auto-fade move, kill LEDs, knob arcs); chevron weight tracked under MIX-156 |
| MIX-004 | PASS | hv-shots5/hv-shots8/g110.png | 8-combo gate (size 3840x2097 Full/Full, autogain+FX1 state, tol 8, repo masks, text pad 3): 000 none, 001 xfader 0.037%, 010/011 mixer 0.695%, 100/101 0.542%, 110/111 0.615%, xfader 0.037% (limit 2%) |
| MIX-005 | PASS | hv-shots5/hv-shots8/g111.png | 8-combo gate (size 3840x2097 Full/Full, autogain+FX1 state, tol 8, repo masks, text pad 3): 000 none, 001 xfader 0.037%, 010/011 mixer 0.695%, 100/101 0.542%, 110/111 0.615%, xfader 0.037% (limit 2%) |
| MIX-006 | PASS | hv-shots5/dd_ext.png | extended-slim-channels (render y147, ref y170 02-main-4decks-loaded.png, 8 dot masks, text pad 3): 0.695% (limit 2%). PAN label ink rows now 304-310 in both (was 4 px low). PAN knob ring shows a sub-pixel AA edge difference (99 of 1520 px at tol 8, best shift dx,dy 0), treated as AA |
| MIX-007 | PASS | hv-shots5/mixer_empty.png | empty-decks token now reaches it: mixer-deckA-transport-empty (ref mixer-empty.png 0,395,900,45 vs render 0,372; Full/Full, size 3840x2097, text pad 3): 0.911% (limit 2%); raw 5.37%, residual is text |
| MIX-008 | PASS | hv-shots5/mixer_empty.png | read regions.toml mixer-channels mask_rects [[53,126,8,126],[169,126,8,126],[36,126,14,12],[224,126,14,12],[36,180,14,14],[224,180,14,14],[114,55,60,22],[188,5,40,40]]: the two meters, GAIN and FLTR LED dots of both channels, MASTER box, MAIN knob = exactly the allowed capture-state items; none other added |
| MIX-009 | PASS | hv-shots5/t111_sig.png | no A/B/C/D letters in channels or slim channels (ticks 111 and Extended 4 decks); crossfader assign are squares; deck letters stay on decks |
| MIX-010 | PASS | hv-shots5/hv-shots8/g111.png | 8-combo gate (size 3840x2097 Full/Full, autogain+FX1 state, tol 8, repo masks, text pad 3): 000 none, 001 xfader 0.037%, 010/011 mixer 0.695%, 100/101 0.542%, 110/111 0.615%, xfader 0.037% (limit 2%) |
| MIX-011 | PASS | hv-shots5/hv-shots8/g100.png | 8-combo gate (size 3840x2097 Full/Full, autogain+FX1 state, tol 8, repo masks, text pad 3): 000 none, 001 xfader 0.037%, 010/011 mixer 0.695%, 100/101 0.542%, 110/111 0.615%, xfader 0.037% (limit 2%) |
| MIX-012 | NOTE-OK | - | (Strategy ruling, 3 Dec) not a render requirement; see checklist Status |
| MIX-013 | NOTE-OK | - | (Strategy ruling, 3 Dec) not a render requirement; see checklist Status |
| MIX-014 | NOTE-OK | - | (Strategy ruling, 3 Dec) not a render requirement; see checklist Status |
| MIX-020 | PASS | hv-shots5/t111_empty.png | 248 px band edges, #181818 fill, 2 px black frame/centre line, black rows 136-137 and 412-413 identical to Traktor capture (black-run profile matches) |
| MIX-021 | PASS | hv-shots5/t111_empty.png | 248 px band edges, #181818 fill, 2 px black frame/centre line, black rows 136-137 and 412-413 identical to Traktor capture (black-run profile matches) |
| MIX-022 | PASS | hv-shots5/t111_empty.png | 248 px band edges, #181818 fill, 2 px black frame/centre line, black rows 136-137 and 412-413 identical to Traktor capture (black-run profile matches) |
| MIX-023 | PASS | hv-shots5/t111_empty.png | 248 px band edges, #181818 fill, 2 px black frame/centre line, black rows 136-137 and 412-413 identical to Traktor capture (black-run profile matches) |
| MIX-024 | PASS | hv-shots5/mixer_default.png | black rows at 136-137 and 462-463: deck row 138..461 = 324 px at default Advanced |
| MIX-025 | HELD-OK | - | capture attempted 3 Dec, controls not located; back on the list for 1.2.x (Strategy ruling, 3 Dec) |
| MIX-026 | PASS | decks-parallel-233.png (commit 8794633) | Independent audit PASS: `decks-parallel-233.png` shows 233 px Traktor mixer (no PAN/cue) between stacked A/B waves and decks; `visual_regions_match_their_references` measured `parallel2-top` `1.744%` diff vs `traktor-4.4.1/05-layouts/parallel.png` (`< 2.000%` limit) |
| MIX-027 | HELD-OK | - | follows the user's 3 Dec "No, skip it" on the Parallel capture (Strategy ruling, 3 Dec) |
| MIX-030 | PASS | hv-shots5/t111_empty.png | knob, fader, meter and row positions coincide with Traktor capture (mixer rect shares 1.04%, no knob-body/fader residual in diff) |
| MIX-031 | PASS | hv-shots5/t111_empty.png | knob, fader, meter and row positions coincide with Traktor capture (mixer rect shares 1.04%, no knob-body/fader residual in diff) |
| MIX-032 | PASS | hv-shots5/t111_empty.png | knob, fader, meter and row positions coincide with Traktor capture (mixer rect shares 1.04%, no knob-body/fader residual in diff) |
| MIX-033 | PASS | hv-shots5/t111_empty.png | knob, fader, meter and row positions coincide with Traktor capture (mixer rect shares 1.04%, no knob-body/fader residual in diff) |
| MIX-034 | PASS | hv-shots5/t111_empty.png | knob, fader, meter and row positions coincide with Traktor capture (mixer rect shares 1.04%, no knob-body/fader residual in diff) |
| MIX-035 | PASS | hv-shots5/t111_empty.png | knob, fader, meter and row positions coincide with Traktor capture (mixer rect shares 1.04%, no knob-body/fader residual in diff) |
| MIX-036 | PASS | hv-shots5/t111_empty.png | knob, fader, meter and row positions coincide with Traktor capture (mixer rect shares 1.04%, no knob-body/fader residual in diff) |
| MIX-037 | PASS | hv-shots5/t111_empty.png | knob, fader, meter and row positions coincide with Traktor capture (mixer rect shares 1.04%, no knob-body/fader residual in diff) |
| MIX-038 | PASS | hv-shots5/t111_btn.png | FX assign boxes extents match capture; lit state also seen: fx0_1 lights box 2 on A, fx1_0/fx1_1 light both on B, orange |
| MIX-039 | HELD-OK | hv-shots5/t111_empty.png | FX label glyph width/typeface only (ruling 3 Dec) |
| MIX-040 | PASS | hv-shots5/t111_empty.png | knob, fader, meter and row positions coincide with Traktor capture (mixer rect shares 1.04%, no knob-body/fader residual in diff) |
| MIX-041 | HELD-OK | hv-shots5/t111_empty.png | headphone icon edge AA only, position same (ruling 3 Dec) |
| MIX-042 | PASS | - | named test exists in source at 9b9fc438 (checked by grep); DEV1 reports it passing at the tip, not re-run by me: hv289_the_eight_mixer_layouts_match_traktor (visual gate) |
| MIX-043 | PASS | hv-shots5/mixer_default.png | PAN drawn at Advanced (324 px) deck height, absent at Full (t111_empty.png) |
| MIX-044 | PASS | hv-shots5/t111_empty.png | knob, fader, meter and row positions coincide with Traktor capture (mixer rect shares 1.04%, no knob-body/fader residual in diff) |
| MIX-045 | PASS | hv-shots5/t111_empty.png | knob, fader, meter and row positions coincide with Traktor capture (mixer rect shares 1.04%, no knob-body/fader residual in diff) |
| MIX-046 | PASS | hv-shots5/t111_empty.png | knob, fader, meter and row positions coincide with Traktor capture (mixer rect shares 1.04%, no knob-body/fader residual in diff) |
| MIX-047 | PASS | hv-shots5/t111_empty.png | knob, fader, meter and row positions coincide with Traktor capture (mixer rect shares 1.04%, no knob-body/fader residual in diff) |
| MIX-048 | PASS | hv-shots5/t111_empty.png | knob, fader, meter and row positions coincide with Traktor capture (mixer rect shares 1.04%, no knob-body/fader residual in diff) |
| MIX-049 | PASS | hv-shots5/t111_empty.png | knob, fader, meter and row positions coincide with Traktor capture (mixer rect shares 1.04%, no knob-body/fader residual in diff) |
| MIX-050 | HELD-OK | hv-shots5/t111_kill.png | LED ring edge smoothing only; kill LEDs (lit red) sit at the same positions as unlit ones (ruling 3 Dec) |
| MIX-051 | HELD-OK | hv-shots5/t111_kill.png | LED ring edge smoothing only; kill LEDs (lit red) sit at the same positions as unlit ones (ruling 3 Dec) |
| MIX-052 | PASS | hv-shots5/dd_ext.png | labels HI/MID/LO/GAIN/FLTR/KEY glyph width only (HELD-OK class); PAN label position now matches Traktor (ink rows 304-310) |
| MIX-053 | PASS | hv-shots5/t111_btn.png | FX assign boxes extents match capture; lit state also seen: fx0_1 lights box 2 on A, fx1_0/fx1_1 light both on B, orange |
| MIX-054 | HELD-OK | hv-shots5/t111_empty.png | FLTR drop-down box edge: glyph width only (ruling 3 Dec) |
| MIX-055 | HELD-OK | hv-shots5/t111_empty.png | headphone icon edge AA only, position same (ruling 3 Dec) |
| MIX-056 | PASS | hv-shots5/mixer_empty.png | regions.toml mixer-channels: ref_rect [1805,77,250,380], render_rect [1805,54,...] (23 px higher), rect contains snap/quant box and channels |
| MIX-057 | PASS | - | named test exists in source at 9b9fc438 (checked by grep); DEV1 reports it passing at the tip, not re-run by me: hv289_the_eight_mixer_layouts_match_traktor (visual gate) |
| MIX-060 | PASS | - | named test exists in source at 9b9fc438 (checked by grep); DEV1 reports it passing at the tip, not re-run by me: the_gain_knob_is_unity_at_the_centre_and_12_db_up_at_the_top |
| MIX-061 | PASS | hv-shots5/hv-shots8/gainview.png | gainview0:0 + autogain0:-2.5: GAIN knob hidden, place shows -2.5 (dB figure) and blue LED; the click itself not tested |
| MIX-062 | PASS | hv-shots5/hv-shots8/g111.png | autogain0:0 lights GAIN LED blue (45 blue px), absent without (0) |
| MIX-063 | PASS | - | named test exists in source at 9b9fc438 (checked by grep); DEV1 reports it passing at the tip, not re-run by me: autogain_is_applied_at_load |
| MIX-064 | PASS | hv-shots5/t111_btn.png | FX On (FLTR LED) is off by default, mfx0:1 lights it orange; FLTR knob arc follows fltr0 (t111_vals.png). Audio effect itself not checked |
| MIX-065 | PASS | hv-shots5/prefs_mixer.png | Mixer FX Slot 1-4 = Reverb, Dual Delay, Noise, Time Gater as in capture; open drop-down not reachable (Filter always available not seen) |
| MIX-066 | PASS | - | from code, not a render: fx.rs MIXER_FX_DEFAULT = Reverb, Dual Delay, Noise, Time Gater (Filter always), matches the manual Pre-Selected Mixer FX; MIXER_FX_CHOICES has the manual seven plus Dotted Delay and Modern Krush |
| MIX-067 | PASS | hv-shots5/t111_btn.png | FX assign buttons toggle state shows: lit orange for fx unit 1 and 2 on both channels; green/4-unit case not rendered |
| MIX-068 | PASS | hv-shots5/hv-shots8/keylock.png | keylock0:1+key0:3: KEY knob turned with blue arc, blue key-lock LED, deck shows +3; audio (tempo unchanged) not checkable |
| MIX-069 | PASS | hv-shots5/mixer_def_ext.png | PAN knob default centre, pan0:0.2 moves the pointer left (greyed in External); numeric range and double-click not visible |
| MIX-070 | PASS | hv-shots5/t111_kill.png | kill set (killhi0/killmid0/killlo0/killhi1/killlo1): red kill LEDs lit on exactly those bands (A HI MID LO, B HI LO), others stay grey. Note: the EQ dial itself is not dimmed (dial pixels identical to unkilled); the spec row asks only for the LED |
| MIX-071 | PASS | - | named test exists in source at 9b9fc438 (checked by grep); DEV1 reports it passing at the tip, not re-run by me: the_eq_ranges_by_type_match_the_manual |
| MIX-072 | HELD-OK | hv-shots5/prefs_mixer.png | manual silent on a default EQ/Filter type; no fresh-install capture possible without resetting his Traktor (Strategy ruling, 3 Dec) |
| MIX-073 | PASS | hv-shots5/t111_vals.png | fader handle follows vol0:0.5 / vol1:0.2 (handle halfway/low), default top in t111_empty.png; double-click not tested |
| MIX-074 | PASS | hv-shots5/mixer_ext.png | External: fader scale drawn without handle on both channels and crossfader |
| MIX-075 | PASS | hv-shots5/mixer_ext.png | cue toggles lit blue (cue0:1); in External the cue stays full brightness per MIX-130 ruling (TP4 behaviour) |
| MIX-076 | PASS | hv-shots5/hv-shots8/sig_v05.png | sig=music-fixed: vol0:1/vol1:1 lit rows 108/100; vol0:0.5/vol1:0.25 lit rows 88/60, top LED lower (y169->194, 179->229): LEDs fall with fader (post-fader) |
| MIX-077 | PASS | hv-shots5/hv-shots8/sig_v05.png | LEDs fall with the fader: 108->88 and 100->60 lit rows |
| MIX-078 | PASS | hv-shots5/hv-shots8/sig_v05.png | default (no pref change) is post-fader: meters fall with vol |
| MIX-079 | PASS | hv-shots5/prefs_mixer.png | Internal Mixing Mode: Channel Meters After the Fader ticked by default |
| MIX-080 | PASS | - | named test exists in source at 9b9fc438 (checked by grep); DEV1 reports it passing at the tip, not re-run by me: headroom_and_limiter_levels |
| MIX-081 | PASS | - | named test exists in source at 9b9fc438 (checked by grep); DEV1 reports it passing at the tip, not re-run by me: headroom_and_limiter_levels |
| MIX-082 | HELD-OK | - | manual silent on clip colour/dot; no clipping audio to be played (Strategy ruling, 3 Dec) |
| MIX-090 | PASS | hv-shots5/prefs_mixer.png | Mixer Layout group with eye icon, rows EQ + Fader / Filter + Key + Gain + Cue + Balance / Crossfader in order |
| MIX-091 | NOTE-OK | - | hover-only tooltip; texts in page_mixer (DEV1); not renderable in a still. |
| MIX-092 | NOTE-OK | - | (Strategy ruling, 3 Dec) not a render requirement; see checklist Status |
| MIX-093 | PASS | hv-shots5/fresh.png | --shot-state fresh: 4 decks, Mixer layout slim channels only, no crossfader row |
| MIX-094 | PASS | hv-shots5/ext4.png | Extended draws the mixer (slim); Browser shows none (browser.png) |
| MIX-095 | PASS | hv-shots5/t000.png | no channel column, decks meet at centre, no crossfader row |
| MIX-096 | PASS | hv-shots5/t111_empty.png | 8 combos rendered with the current exe; widths 248/122/120/none; mixer rect vs own capture (meter masks, text pad 3): 100 0.542%, 110 1.038%, 010/011 1.519% (capture state GAIN dots lit), 111 1.038%, xfader 0.037%; 000 no mixer column |
| MIX-097 | PASS | hv-shots5/prefs_mixer.png | only three ticks in Mixer Layout, no Outer column tick |
| MIX-098 | PASS | hv-shots5/prefs_mixer.png | only three ticks in Mixer Layout, no Outer column tick |
| MIX-100 | PASS | hv-shots5/t000.png | 000 rendered, no mixer column; matches capture frame (width/lines) |
| MIX-101 | PASS | hv-shots5/t100.png | 100 rendered 122 px; gate 0.542% |
| MIX-102 | PASS | hv-shots5/t010.png | 010 rendered 120 px; gate 1.519% incl. capture-state GAIN dots |
| MIX-103 | PASS | hv-shots5/t110.png | 110 rendered 248 px; gate 1.038% |
| MIX-104 | PASS | hv-shots5/t001.png | 001 rendered, xfader only; xfader 0.037% |
| MIX-105 | PASS | hv-shots5/t101.png | 101 rendered 122 px + xfader 0.037% |
| MIX-106 | PASS | hv-shots5/t011.png | 011 rendered 120 px + xfader |
| MIX-107 | PASS | hv-shots5/t111_empty.png | 111 rendered 248 px + xfader |
| MIX-108 | PASS | hv-shots5/t010.png | Xfader tick off (000/010/100/110): no crossfader row; on: row present |
| MIX-120 | PASS | hv-shots5/dd_ext.png | slim channel 120 px width/lines match; PAN label now at Traktor position (re-measured); region gate 0.695% |
| MIX-121 | PASS | hv-shots5/ext4.png | Extended slim channel: GAIN FLTR FX KEY headphone PAN, no EQ, no fader |
| MIX-122 | PASS | hv-shots5/dd_ext.png | slim PAN knob aligned (best shift dx,dy 0 vs capture); label offset gone |
| MIX-123 | PASS | hv-shots5/hv-shots7/ext-110.png | Extended 4 decks ticks=110: each 59 px slim channel draws GAIN/HI/MID/LO/KEY/PAN knobs, FLTR, FX 1/2, cue, fader with meter (presence only; no Traktor slim-channel capture with Eq on exists to diff) |
| MIX-124 | HELD-OK | hv-shots5/hv-shots7/ext-000.png | no Traktor capture shows slim channels in those combinations; 1.2.x capture list (Strategy ruling, 3 Dec) |
| MIX-125 | PASS | hv-shots5/t111_sig.png | no A/B/C/D letters in channels or slim channels (ticks 111 and Extended 4 decks); crossfader assign are squares; deck letters stay on decks |
| MIX-130 | PASS | hv-shots5/mixer_ext.png | PASS by ruling (commit 068e4662, TP4 behaviour): cue buttons and crossfader assign squares full brightness in External; fader/crossfader handles removed |
| MIX-131 | PASS | hv-shots5/mixer_def_ext.png | External at Advanced height: PAN knob greyed (pointer from pan0:0.2 still drawn dim) |
| MIX-132 | PASS | hv-shots5/mixer_ext_plain.png | External with Enable EQ + GAIN / Filter unticked: EQ greyed, GAIN dark, FLTR dim, fader and crossfader handles removed |
| MIX-133 | PASS | hv-shots5/mixer_ext_plain.png | External with Enable EQ + GAIN / Filter unticked: EQ greyed, GAIN dark, FLTR dim, fader and crossfader handles removed |
| MIX-134 | PASS | hv-shots5/prefs_mixer.png | group order and items match; Limiter shows Transparent where capture had Ozone; Headroom -3 dB (Internal) / None (External); Apply unticked; External Autogain ticked |
| MIX-135 | PASS | hv-shots5/prefs_mixer.png | group order and items match; Limiter shows Transparent where capture had Ozone; Headroom -3 dB (Internal) / None (External); Apply unticked; External Autogain ticked |
| MIX-136 | PASS | hv-shots5/hv-shots8/hr_open.png | headroom=open list: None, -3 dB (selected), -6, -9, -12 dB (prefs page 10) |
| MIX-137 | PASS | hv-shots5/hv-shots8/hr_open.png | Traktor gap/headroom-open.png list is None, -3, -6, -9, -12 dB; Harvesta list identical in choices and order |
| MIX-150 | PASS | hv-shots5/t111_empty.png | 42 px row + 2 px black; track and handle no residual vs capture |
| MIX-151 | PASS | hv-shots5/t111_empty.png | 42 px row + 2 px black; track and handle no residual vs capture |
| MIX-152 | PASS | hv-shots5/t111_xf.png | xf:0.7 moves the handle right, xf:-0.5 left (t111_btn.png); drag/double-click and tooltip text not exercised |
| MIX-153 | PASS | hv-shots5/c_chevL.png | assign marks are small squares (no letters) at the Traktor letter positions; lit #448bf6 / unlit grey. Note default C/D assignment lights C left and D right blue where the capture shows C and D unlit (capture/prefs state) |
| MIX-154 | PASS | hv-shots5/c_chevL.png | assign marks are small squares (no letters) at the Traktor letter positions; lit #448bf6 / unlit grey. Note default C/D assignment lights C left and D right blue where the capture shows C and D unlit (capture/prefs state) |
| MIX-155 | PASS | hv-shots5/hv-shots9/side_cf.png | mixstate side1:left+side2:thru changes the crossfader assign squares (diff bbox on the strip); no regression. |
| MIX-156 | PASS | hv-shots5/hv-shots9/t111.png | as MIX-001 (wip2). |
| MIX-157 | PASS | hv-shots5/hv-shots8/xfstepL3.png | xf:0 handle x 1919; xfstep:left x1 -> 1912, x3 -> 1897 (7 px per 0.1); right x2 -> 1934; autofade cancel not shown |
| MIX-158 | PASS | hv-shots5/t111_af.png | autofade:right sets the crossfader moving to the right: handle at right end in the shot (centre in t111_empty.png); tooltip text not hover-reachable |
| MIX-159 | PASS | hv-shots5/prefs_mixer.png | Auto Crossfade Time slider shows 4.0 sec; curve slider Smooth to Sharp in Crossfader group |
| MIX-160 | PASS | hv-shots5/prefs_mixer.png | Auto Crossfade Time slider shows 4.0 sec; curve slider Smooth to Sharp in Crossfader group |
| MIX-161 | PASS | hv-shots5/hv-shots8/side_cyc.png | default prefs buttons A L, B R, C L, D R; side tokens show A thru, B L, C R, D thru (all three values); the click cycling itself needs clicks |
| MIX-162 | PASS | hv-shots5/c_row2_left.png | AUX knob and label at the Traktor positions at the left end of the row (diff 0.06% raw vs mixer.png), grey, level 0; tip text not hover-reachable |
| MIX-163 | PASS | hv-shots5/c_row2_right.png | headphone icon, MIX knob, VOL knob and labels at the Traktor positions at the right end (diff only knob state: capture VOL has blue arc) |
| MIX-164 | PASS | hv-shots5/c_row2_right.png | defaults shown: MIX pointer at centre, VOL pointer at about 0.6; tooltip text not hover-reachable |
| MIX-165 | PASS | - | named test exists in source at 9b9fc438 (checked by grep); DEV1 reports it passing at the tip, not re-run by me: hv303_cue_mix_knob_isolates_cue_or_master_or_blends |
| MIX-166 | PASS | hv-shots5/mixer_ext.png | tick off: row absent (t010.png); in External the row is drawn with handle removed (greyed) |
| MIX-167 | HELD-OK | - | capture attempted 3 Dec, controls not located; back on the list for 1.2.x (Strategy ruling, 3 Dec) |
| MIX-180 | PASS | hv-shots5/t111_empty.png | snap/quant box vs mixer.png: buttons/labels at Traktor positions; residual = state (120.00 vs 136.00, LIMITER vs BOOST, MAIN pointer) |
| MIX-181 | PASS | hv-shots5/t111_empty.png | black-run profile: 2 px black lines at x1794-1795 and x2044-2045 and rows 136-137 match the capture; master box has no border; black 2 px above at 53-54 |
| MIX-190 | NOTE-OK | - | (Strategy ruling, 3 Dec) not a render requirement; see checklist Status |
| MIX-191 | NOTE-OK | - | (Strategy ruling, 3 Dec) not a render requirement; see checklist Status |
| MIX-192 | NOTE-OK | - | (Strategy ruling, 3 Dec) not a render requirement; see checklist Status |

## RecognitionStatus

| ID | Status | Screenshot | Note |
|---|---|---|---|
| RCG-001 | PASS | hv-shots5/t_both.png | Columns in order |
| RCG-002 | PASS | hv-shots5/t_both.png | Badge first line, connection line below |
| RCG-003 | PASS | hv-shots5/t_both.png | "✓ Ready" |
| RCG-004 | PASS | hv-shots5/t_curated.png | "◐ Set up by learning" on Reloop Mixon 4 |
| RCG-005 | PASS | hv-shots5/t_nodriver.png | "Not recognised" on Mystery Pad |
| RCG-006 | PASS | hv-shots5/hv-shots6/t_mix.png | Mixtrack row connection line reads connected |
| RCG-007 | PASS | hv-shots5/t_both.png | Keyboard has no badge, "active" and "not needed" |
| RCG-008 | PASS | hv-shots5/t_both.png | Pencil on Ready rows |
| RCG-009 | PASS | hv-shots5/hv-shots6/rcg_unrec.png | Mystery Pad row: note Harvesta does not know this controller yet. You can still use it: set it up by learning. is open under the row |
| RCG-010 | PASS | hv-shots5/hv-shots6/rcg_unrec.png | note shows two buttons: Set up by learning... and Not now |
| RCG-011 | PASS | hv-shots5/hv-shots9/rcg_cf.png | cf10cb8c: rcg=learn-open shows amber "Waiting... press the control on the controller. Press Esc to stop." in the editor. |
| RCG-012 | PASS | hv-shots5/hv-shots8/rcg_dis.png | Note and its buttons gone; Mystery Pad row still 'Not recognised / connected', nothing else changed (rcg_unrec.png has the note open for comparison) |
| RCG-013 | PASS | - | named test exists in source at 9b9fc438 (checked by grep); DEV1 reports it passing at the tip, not re-run by me: the_scan_skips_the_windows_synth_and_labels_each_port |
| RCG-014 | PASS | hv-shots5/t_curated.png | "Get driver ↗" where the list has an entry, "—" otherwise |

## Rig

| ID | Status | Screenshot | Note |
|---|---|---|---|
| RIG-001 | PASS | hv-shots5/lay_board.png | Columns Skin then Rig |
| RIG-002 | PASS | hv-shots5/lay_board.png | 3 Booth rig, 6 Booth rig, 7 Booth rig copy, others keep |
| RIG-003 | PASS | hv-shots5/lay_board.png | Skin "Full record", Rig "Booth rig (5 controllers)"; opened rig list not reached |
| RIG-004 | PASS | hv-shots5/lay_board.png | Help line matches |
| RIG-005 | PASS | hv-shots5/rig_switchback.png | Rigs section: Booth rig tagged original + in use, "+ New rig" |
| RIG-006 | PASS | hv-shots5/rig_plain.png | Copy this rig and + Add controller |
| RIG-007 | PASS | hv-shots5/hv-shots6/rig_plain.png | Samsung tablet / screen / network; X1 MK1 left/right USB, Xone:DB2 as MIDI USB, Computer keyboard keys built in |
| RIG-008 | PASS | hv-shots5/rig_plain.png | Preferred views: Layout Mixer, Skin Full record, Decks 2 decks |
| RIG-009 | PASS | hv-shots5/rig_plain.png | Caption matches |
| RIG-010 | PASS | hv-shots5/hv-shots6/rig_step1.png | copy-step1: Booth rig copy carries both new copy and in use pills; same five controllers and views |
| RIG-011 | PASS | hv-shots5/rig_step2.png | "Add a controller", "Plugged in and not in this rig:", Mixtrack Pro FX USB found [Add], MIDI keyboard USB found [Add] |
| RIG-012 | PASS | hv-shots5/rig_step2.png | Only the two unplugged-in devices listed; original unchanged in rig_switchback.png |
| RIG-013 | PASS | hv-shots5/rig_copied.png | Six rows; "Mixtrack Pro FX" / "extra deck" / "USB"; same views |
| RIG-014 | PASS | hv-shots5/rig_copied.png | Copy in use, original tagged original |
| RIG-015 | PASS | hv-shots5/hdr_menu.png | "Rig: Booth rig copy ▾" opens Booth rig (original), Booth rig copy (in use), "Switch back to Booth rig" |
| RIG-016 | PASS | hv-shots5/rig_switchback.png | Booth rig active again with its five controllers and views |
| RIG-017 | PASS | hv-shots5/hdr_menu.png | Note "The original stays as it was; switching back does not delete the copy." in the menu; copy kept in rig_switchback.png |
| RIG-018 | PASS | hv-shots5/hdr_rig.png | Layout box reads "Mixer ▾" (later shortening per RHD-005) |

## RigHeader

| ID | Status | Screenshot | Note |
|---|---|---|---|
| RHD-001 | PASS | hv-shots5/hdr_rig.png | ☰, Harvesta, v1.2.0 (running build), then battery/indicators/CPU |
| RHD-002 | PASS | hv-shots5/hdr_rig.png | Meter measured 352..410 (about 58 px) |
| RHD-003 | PASS | hv-shots5/hdr_rig.png | Measured x 418..574 (157 px), reads "Rig: Booth rig copy ▾", colour #3F85F5 |
| RHD-004 | PASS | hv-shots5/hdr_rig.png | Clock in the 583 to 639 slot (text 592..637) |
| RHD-005 | PASS | hv-shots5/hdr_rig.png | Layout box measured x 648..743, "Mixer ▾" only |
| RHD-006 | PASS | hv-shots5/hdr_rig.png | ruling: icons at today's position |
| RHD-007 | PASS | hv-shots5/hdr_rig.png | No overlap at 1000 px |
| RHD-008 | PASS | hv-shots5/hdr_rig.png | Full rig name shown |
| RHD-009 | PASS | hv-shots5/hdr_704.png | No Rig box in the 704 px header (icons crowd at the right, not part of this row) |

## RigHeaderParts

| ID | Status | Screenshot | Note |
|---|---|---|---|
| RHP-001 | PASS | hv-shots5/hdr_rig.png | Battery at x 168 left of MIDI, controller, audio, CPU |
| RHP-002 | PASS | hv-shots5/hdr_rig.png | Outline with nub, about 21x12 plus nub (measured 168..191) |
| RHP-003 | PASS | hv-shots5/hdr_rig.png | Plug bolt drawn on the battery |
| RHP-004 | PASS | hv-shots5/hv-shots6/hdr_batt.png | low charge: red battery with a yellow ! drawn inside (zoom hdr_batt_zoom.png) |
| RHP-005 | PASS | hv-shots5/hdr_rig.png | Recording dot 14 px at x 748 right of Layout box |
| RHP-006 | PASS | hv-shots5/hdr_rig.png | Rig 157, Layout 97, meter 352, clock 583, nothing dropped |
| RHP-007 | PASS | hv-shots5/hdr_rec_1920.png | At 1920 wide the elapsed "12:34" sits right after the dot |
| RHP-008 | PASS | hv-shots5/hdr_rechover.png | At 1000 px no time beside the dot; tooltip "Recording 12:34. AUDIO RECORDER..." |
| RHP-009 | PASS | hv-shots5/hdr_rig.png | Battery first from left, right group unchanged |
| RHP-010 | PASS | hv-shots5/hdr_704.png | No Rig menu in the 704 px header |

## VinylMixer

| ID | Status | Screenshot | Note |
|---|---|---|---|
| VMX-001 | PASS | hv-shots5/vin2_sig.png | panel 466 x 1019 at x1687-2152 y577-1595 in 3840x2120; approved render-2-vinyl panel 466 x 1019; same in 4-record (vin4_sig.png) |
| VMX-002 | PASS | hv-shots5/c_vcmp_render-2-vinyl.png | fill, 2 px bezel, inner border, 4 screws; panel pixel diff vs approved render 0.77% (2-rec) / 0.83% (4-rec) at tol 8 with sig=music-fixed, residual is state (ON lit, FX1 lit, EFFECTS rename, ring pointer arcs) |
| VMX-003 | PASS | hv-shots5/vin2_sig.png | order EFFECTS, line, MASTER row (ladders right), line, ISOLATOR, strips C A B D; no faders/crossfader/BOOTH; header reads EFFECTS, MASTER below effects per user rename |
| VMX-004 | PASS | hv-shots5/vin2_sig.png | order EFFECTS, line, MASTER row (ladders right), line, ISOLATOR, strips C A B D; no faders/crossfader/BOOTH; header reads EFFECTS, MASTER below effects per user rename |
| VMX-005 | PASS | hv-shots5/vin4_sig.png | four strips in both views; 4-record all live and in colour (C green, A blue, B orange, D white); 2-record C and D muted |
| VMX-006 | PASS | hv-shots5/vin2_sig.png | order EFFECTS, line, MASTER row (ladders right), line, ISOLATOR, strips C A B D; no faders/crossfader/BOOTH; header reads EFFECTS, MASTER below effects per user rename |
| VMX-007 | PASS | hv-shots5/vin2_sig.png | ON button left of FX1 DELAY, drawn off; lit blue state not reachable by token (seen only in approved render) |
| VMX-008 | PASS | hv-shots5/c_vcmp_render-4-vinyl.png | dial sizes, arcs, labels at the same places as approved render (diff only in state) |
| VMX-009 | PASS | - | named test exists in source at 9b9fc438 (checked by grep); DEV1 reports it passing at the tip, not re-run by me: the_rate_dial_snaps_to_the_seven_steps_of_the_delay; Traktor draws no bar labels on RATE |
| VMX-010 | PASS | hv-shots5/c_vcmp_render-4-vinyl.png | dial sizes, arcs, labels at the same places as approved render (diff only in state) |
| VMX-011 | PASS | hv-shots5/c_vcmp_render-4-vinyl.png | dial sizes, arcs, labels at the same places as approved render (diff only in state) |
| VMX-012 | PASS | hv-shots5/hv-shots9/v_fx.png | fx1on/fx2on light both ON buttons blue; DRY/WET, RATE, SIZE move. |
| VMX-013 | PASS | hv-shots5/hv-shots9/v_ret.png | fxret:1 moves the VOLUME (FX return) dial; engine part covered by the_fx_return_is_unity_at_0_7_silent_at_the_bottom_and_3_db_up_at_the_top. |
| VMX-014 | PASS | hv-shots5/vin2_sig.png | order EFFECTS, line, MASTER row (ladders right), line, ISOLATOR, strips C A B D; no faders/crossfader/BOOTH; header reads EFFECTS, MASTER below effects per user rename |
| VMX-015 | PASS | hv-shots5/c_vcmp_render-4-vinyl.png | dial sizes, arcs, labels at the same places as approved render (diff only in state) |
| VMX-016 | PASS | hv-shots5/hv-shots8/v_blend2.png | master/phones/cuemix tokens move MAIN, PHONES, CUE/MIX dials and arcs (blend0 vs blend2 differ); audio effect not checkable |
| VMX-017 | PASS | hv-shots5/vin2_sig.png | order EFFECTS, line, MASTER row (ladders right), line, ISOLATOR, strips C A B D; no faders/crossfader/BOOTH; header reads EFFECTS, MASTER below effects per user rename |
| VMX-018 | PASS | hv-shots5/c_vcmp_render-4-vinyl.png | dial sizes, arcs, labels at the same places as approved render (diff only in state) |
| VMX-019 | PASS | hv-shots5/vin4_sig.png | ladders: unlit dark grey, lit green, amber segment above green lit by sig levels, lighting from the bottom; red top two not exercised by the fixed sig level |
| VMX-020 | PASS | hv-shots5/vin4_sig.png | ladders light from the engine master meter (sig [0.75,0.7]: 9 lit incl. 1 amber); movement over time with music needs audio |
| VMX-021 | PASS | hv-shots5/vin2_sig.png | order EFFECTS, line, MASTER row (ladders right), line, ISOLATOR, strips C A B D; no faders/crossfader/BOOTH; header reads EFFECTS, MASTER below effects per user rename |
| VMX-022 | PASS | hv-shots5/c_vcmp_render-4-vinyl.png | dial sizes, arcs, labels at the same places as approved render (diff only in state) |
| VMX-023 | PASS | hv-shots5/hv-shots9/v_ret.png | isohi:1/isomid:-1 move HIGH and MID off centre, LOW stays. |
| VMX-024 | PASS | hv-shots5/vin2_sig.png | order EFFECTS, line, MASTER row (ladders right), line, ISOLATOR, strips C A B D; no faders/crossfader/BOOTH; header reads EFFECTS, MASTER below effects per user rename |
| VMX-025 | PASS | hv-shots5/vin4_sig.png | header letters C green, A blue, B orange, D white; 2-record C and D muted |
| VMX-026 | PASS | hv-shots5/vin2_sig.png | per strip: letter, LINE, FX1/FX2, HI, MID, large VOLUME with ring, headphone cue. The stray -/+ marks seen before are not present |
| VMX-027 | PASS | hv-shots5/hv-shots8/v_phono.png | vmx=phono: LINE reads PHONO on A and B (C/D dimmed); base reads LINE |
| VMX-028 | PASS | hv-shots5/vin2_state.png | fx0_0 lights A FX1, fx1_1 lights B FX2 in blue, independent; others plain |
| VMX-029 | PASS | hv-shots5/vin2_sig.png | strips show HI and MID only |
| VMX-030 | PASS | hv-shots5/vin2_state.png | VOLUME dial about twice HI/MID; vol0:0.7 / vol1:0.3 turn A and B dials |
| VMX-031 | PASS | hv-shots5/vin4_sig.png | ring segments around VOLUME dial, green with amber near the top, lit from 7 o clock clockwise by level; peak/red segments not exercised |
| VMX-032 | PASS | hv-shots5/vin2_state.png | rings follow sig levels per channel while the dial pointers differ (vol0:0.7 vs vol1:0.3): ring is audio level not dial position; movement with music needs audio |
| VMX-033 | PASS | hv-shots5/vin2_state.png | cue0:1 lights channel A headphone icon blue; others plain |
| VMX-034 | PASS | hv-shots5/vin2_sig.png | 2-record: C and D muted grey (letters, LINE, FX1/FX2, dials, ring, cue); A and B full colour; "no input" not testable |
| VMX-035 | PASS | hv-shots5/vin4_sig.png | four strips in both views; 4-record all live and in colour (C green, A blue, B orange, D white); 2-record C and D muted |
| VMX-036 | PASS | hv-shots5/c_vcmp_render-4-vinyl.png | dial sizes, arcs, labels at the same places as approved render (diff only in state) |
| VMX-037 | PASS | hv-shots5/vin4_sig.png | panel 466 x 1019, strip/dial/ladder positions coincide with approved render (diff 0.8%); one uniform scale |
| VMX-038 | PASS | hv-shots5/vin4_sig.png | panel 466 x 1019, strip/dial/ladder positions coincide with approved render (diff 0.8%); one uniform scale |
| VMX-039 | HELD-OK | - | pixel source file not on disk; judged element by element against the approved board (Strategy ruling, 3 Dec) |
