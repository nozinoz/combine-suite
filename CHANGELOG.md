# Changelog

## `Combine Package Manager v0.3.4`
- **Unified Install Locations (`%LOCALAPPDATA%\Combine\bin\<slug>`):** Self-healing `resolve_install_root` across config load/save, installs, rollbacks, and offline bundles; auto-bootstraps into `bin\package-manager` when launched from Downloads/Desktop and registers Start Menu shortcuts.
- **Verified On-Disk State:** `build_component_views` verifies binaries actually exist on disk before reporting `INSTALLED`, wires 1-click Rollback snapshots, and shows release dates & sizes.
- **Zero-Popup Silent Background Operation:** All background PowerShell/cmd calls run with `CREATE_NO_WINDOW`, `--minimized` tray startup avoids boot popups, and running DJ apps are never interrupted by background updates.

## `DECKS v2.0.0`
- **Engine Cutover:** Wired `apps/decks` to `combine-engine` (`EngineGraph`, `MasterBus`, `master_tap_ring`, `MasterControlCmd`) in-process while keeping standalone `DECKS` self-contained.
- **Live Master PCM Tap:** Streams conditioned stereo `f32` PCM frames off the audio thread to `\\.\pipe\combine-pcm-tap` (`COMBINE_PCM_TAP_PIPE`).
- **Named-Pipe Local Door (`\\.\pipe\combine-engine`):** JSON-RPC 2.0 `SnapshotHub` fan-out (`Hello`, `Manifest`, `Ask`, `Watch`, `Unwatch`, `Do`) with `Scope::Observe` / `Scope::Control` enforcement.
- **Native Crate SQLite Reader:** Read-only `combine_library` loader for tracks, DJ crates/playlists, tags, BPM, and key.
- **Test Suite:** Resolved legacy Harvesta test failures (`1,541 passed; 0 failed` in `--release --features asio,stems`).

## `Combine Console v0.3.0`
- **FOH Soundbooth I/O:** Consumes live PCM frames from `\\.\pipe\combine-pcm-tap` into `FohWorker` for 24-bit WAV + `.cue` recording and TCP broadcast offload.
- **Lighting & Show Sync:** Non-RT `LightingEngine` with live UDP **OSC** and **Art-Net DMX** output + 24 PPQN MIDI clock (off by default).
- **Interactive FOH Control (`Scope::Control`):** `FOH CONTROL` tab (gated by `Gig Mode`) sending master EQ/comp/limiter conditioning over `\\.\pipe\combine-engine`, plus `A`–`H` and `AudioLink` strips.
- **Stage 2 Watch-Only Monitor:** `Scope::Observe` telemetry, 60s callback busy-ratio history, `LUFS` loudness, `LINK · N` status, and overload flight-dump JSON inspector.

## `Combine Crate v0.4.1`
- **UX Hardening:** Cleared `crate-prefs` scrollbar/padding, `crate-mashup` `0 dB` volume curve label clearance, `crate-recordings` populated sample layout, and `crate-import` scrollbar visibility.
- **Hygiene:** Reduced compiler warnings from ~227 to 9 (`361 passed; 0 failed`).

## `Combine Package Manager v0.3.1`
- **Combine Console Live:** Promoted Combine Console from `SOON` to `INSTALL` / `OPEN`.
- **Ed25519 Signing CLI:** Added `--keygen`, `--sign-manifest`, and `--verify-manifest` with release signing hook.
