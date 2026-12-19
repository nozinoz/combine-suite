# Changelog

## `Combine Package Manager v0.5.5`
- **Binary Delta-Patch Verification & Auto-Rollback:** Added `delta.rs` supporting verified copy/insert `.cdelta` patch bundles with SHA-256 + Ed25519 signature checks, automatic pre-update `.rollback` snapshots, and post-update health-check verification (using `--build-info` for `DECKS`) that automatically rolls back on failure.
- **Sanitized Flight-Recorder Diagnostic Exporter:** Added one-click `export_diagnostic_bundle` (`diagnostics.rs` + topbar/Settings UI + `--export-diagnostics` CLI) collecting `console-telemetry.json`, `flight-dumps/*.json`, `health-*.jsonl`, and config/state while redacting OS usernames, user paths, stream keys, passwords/tokens, and track paths, and excluding `.db`/`.key`/`soulseek.json`/audio files.
- **Community Registry Tab:** Added `registry.rs` and the `COMMUNITY` tab in `ui/index.html` for browsing, SHA-256/Ed25519-verifying, importing, and installing Presets, Controller Maps (including Mixxx-derived mappings labeled unverified on hardware), and UI Themes.
- **Unified Suite Installer Recipes:** Added WiX v4 MSI (`combine-suite.wxs`), Inno Setup 6 (`combine-suite.iss`), and `build-installer.ps1` staging/packaging script under `apps/package-manager/installer/`.
- **Suite Version Alignment & Stems/Photon Probe:** Synced default manifest across all 9 components (`decks v2.1.4`, `crate v0.5.4`, `console v0.5.2`, `link v0.3.2`, `assist v0.3.1`, `synth v0.3.1`, `trellis v0.3.1`, `kit v0.3.1`, `package-manager v0.5.5`) and non-intrusive Photon runtime probing.

## `DECKS v2.1.4`
- **ASIO Self-Contained Build & Stems UI (`v2.1.3`–`v2.1.4`):** Static `CXXSTDLIB` ASIO linking on `windows-gnu`, unified stem palette + `ACA`/`INST` toggles, and `--shot-state stem` visual verification hook (verified by independent auditor-4 at `cdb9fa9`).
- **Headless Service & Named-Pipe Door (`v2.1.1`):** Added `EngineService` daemon (`--headless-service`, `--headless-ticks`, `--attach-door`), JSON-RPC 2.0 `SnapshotHub`, and live PCM tap `\\.\pipe\combine-pcm-tap`.

## `Combine Crate v0.5.4`
- **UI & Inspector Polish (`v0.5.1`–`v0.5.4`):** Integrated shared `combine-deck-ui` primitives into Editor & TrackPanel, aligned stem palette across Editor Stems & Mashup, tightened 132px Gain & EQ modal fit, and rendered opaque cue pills above playhead (verified by independent auditor-4 at `57d7c18`).

## `Combine Console v0.5.2`
- **ASIO, Cue Pills & Vision Polish (`v0.5.0`–`v0.5.2`):** Enabled native ASIO build support, rendered opaque cue pills above playhead, cleared UI vision audit warnings, and expanded FOH monitor / Show Control / Broadcast capabilities.

## `Combine Link v0.3.2`
- **Pro DJ Link & Suite Connectivity (`v0.3.1`–`v0.3.2`):** Added clean-room Pro DJ Link codec/follower, LAN library/gig sync, Stage Link clock/audio, and Combine Assist bridge.

## `Combine Assist / Synth / Trellis / Kit v0.3.1`
- **Suite Expansion:** Added 16-pad Groovebox & FM poly synth in `Combine Synth`, BeatTick controller automation in `Trellis`, local MCP set-prep co-pilot in `Combine Assist`, and clean-room DSP/Stage Link verification bench in `Combine Kit`.

---

## Earlier Releases

### `Combine Package Manager v0.3.4`
- **Unified Install Locations (`%LOCALAPPDATA%\Combine\bin\<slug>`):** Self-healing `resolve_install_root` across config load/save, installs, rollbacks, and offline bundles; auto-bootstraps into `bin\package-manager` when launched from Downloads/Desktop and registers Start Menu shortcuts.
- **Verified On-Disk State:** `build_component_views` verifies binaries actually exist on disk before reporting `INSTALLED`, wires 1-click Rollback snapshots, and shows release dates & sizes.
- **Zero-Popup Silent Background Operation:** All background PowerShell/cmd calls run with `CREATE_NO_WINDOW`, `--minimized` tray startup avoids boot popups, and running DJ apps are never interrupted by background updates.

### `DECKS v2.0.0`
- **Engine Cutover:** Wired `apps/decks` to `combine-engine` (`EngineGraph`, `MasterBus`, `master_tap_ring`, `MasterControlCmd`) in-process while keeping standalone `DECKS` self-contained.
- **Live Master PCM Tap & Native Crate SQLite Reader:** Streams conditioned stereo `f32` PCM frames off the audio thread and reads `combine_library` SQLite collections read-only.

### `Combine Console v0.3.0`
- **FOH Soundbooth I/O, Lighting & Stage 2 Monitor:** Consumes `\\.\pipe\combine-pcm-tap` for 24-bit WAV + `.cue` recording, TCP broadcast offload, UDP OSC / Art-Net DMX output, and overload flight-dump inspection.

### `Combine Crate v0.4.1`
- **UX Hardening:** Cleared `crate-prefs` scrollbar/padding, `crate-mashup` `0 dB` volume curve label clearance, `crate-recordings` populated sample layout, and `crate-import` scrollbar visibility.

### `Combine Package Manager v0.3.1`
- **Combine Console Live & Ed25519 Signing CLI:** Promoted Combine Console to `INSTALL` / `OPEN` and added `--keygen`, `--sign-manifest`, and `--verify-manifest`.
