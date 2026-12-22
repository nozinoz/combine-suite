# Changelog

## `Combine Suite — Combine:Forage Maschine 3 Parity & Suite Wiring` (`Console v0.7.2`, `Package Manager v0.7.1`, `Combine:Forage (Synth) v0.5.1`, `Link v0.5.1`)
- **Combine:Forage Maschine 3 (`3.4.1`) Parity (`Synth v0.5.1`, `apps/synth/`):** Clean-room pixel & functional parity across NWL dark surfaces/palettes, `50px`/`34px` knobs, grooved mixer fader caps, `33px` Header, `Library | Files | Crate` Browser, `99px` IdeaSpace & Song Arranger, `140px`/`192px` Workspace Parameter Area with toggle pills & interactive `Macro | MIDI CC | Host Auto` strip, `4x4` Pad Matrix, `Sampling` Record/Edit/Slice/Zone (`C2..C6` keyboard alignment), overflow-aware `72px` Mixer + full synth/FX cards, `symphonia` WAV playback, non-destructive edits/chokes/aux sends/swing, `.forage` save/open, and WAV bounce.
- **Stems & Packs Forage Library & ForageSync (`Package Manager v0.7.1`, `Console v0.7.2`, `Link v0.5.1`):** Added `Combine:Forage Sound & Sample Library` card + `library-paths.json` contract (`47e4ffb`), deferred Console ASIO COM probing + `AppAudioKind::ForageSynth` loopback (`ffac3e8`), and non-mutating `?immutable=1` SQLite polling in `combine-sync` / `combine-link` (`dc65260`).

## `Combine Suite — Pro-DJ Polish, FOH Desk & Wiring Wave` (`DECKS v2.3.1`, `Crate v0.7.1`, `Console v0.7.1`, `Link v0.5.0`, `Package Manager v0.7.0`, `Synth/Trellis/Assist v0.5.0`, `Kit v0.3.3`)
- **Day-1 Install, Pagination & Honest Capabilities (`Package Manager v0.7.0`, `combine-io`):** Full GitHub release pagination (`list_component_releases` + signed `release_dates`/`release_sizes`), installer/offline `installed.json` tracking, chunked streaming downloads with SHA-256 verification, 3-file Stems status + Photon Stems Runtime (`OPEN MODELS` & `RE-SCAN`), honest `TrustTier::BuiltIn` community badges + `rfd` picker, opt-in Windows autostart, WebView2 check, **Gig Mode** update pause toggle, `--build-info` CLI flag, and removal of silent `ClapGainBlock` fallback on unbacked `.vst3` worker DSP.
- **Combine Console Session View FOH Desk, Loopback Router & Multi-Bus Tap (`Console v0.7.1`, `DECKS v2.3.1`, `combine-io`, `combine-api`, `combine-sync`):** Added Ableton-proportioned `Console Mix` Session View FOH desk (`console_mix.rs`, `ui_console_mix.rs`), driverless whole-system & per-app WASAPI loopback (`wasapi_loopback.rs`), `0–1000 ms` delay alignment & 24 dB/oct Linkwitz-Riley PA crossover (`bus_dsp.rs`, `audio_router.rs`), out-of-process VST3 & CLAP insert rack (`plugin_rack.rs`, `--plugin-worker`), `CMBZN1` LAN Zone streaming (`--zone-receiver`), QR multi-stem web player (`qr_web_stream.rs`, `combine-api::qr`), and real-time multi-bus Win32 shared-memory PCM tap (`decks_audio_tap.rs`) from `DECKS`.
- **Booth Export Safety, Setup, Stems, Mashup & Loopback (`Combine Crate v0.7.1`):** `find_decks_exe()` checks `%LOCALAPPDATA%\Combine\bin\decks\decks.exe` first with TTL refresh; safe setup skip CTA & unconditional Step 7 confirmations; opt-in Soulseek connect + DPAPI-encrypted streaming tokens; auto-enabled Pioneer CDJ pack (`PIONEER/` + `Contents/`), USB NVMe `DRIVE_FIXED` detection + NTFS warnings, `Reset choices` clarity, DeviceSQL bounds guards, and bitrate/cue/playlist duplicate safety checks; `I32`/`I24`/`F64`/`U16` prelisten + Bluetooth/HDMI warnings; `>256 KB` ID3v2 LAME lead scanning; wired external audio editor launcher, always-visible Stems tab with units & stderr capture, synced Mashup playhead + solo dimming + split curve retention, WAV/MP3 Recordings export, clamped right-panel compatibility badges, and loopback-only discovery/Soulseek listeners in tests and screenshots.
- **Dark-Booth Chrome, Stems Honesty & Layout Polish (`DECKS v2.3.1`):** Dark-booth menu bar eliminating white glare, `combine-suite-releases` updater/model URLs, honest Photon missing-model fallback + accurate `~475 MB` size copy, Bluetooth/HDMI/sample-rate audio warnings, footer `LOAD A`/`LOAD B`/`CRUISE` controls, 4-deck browser height + `Parallel` `PAN`/title clarity, dimmed-booth `Vinyl` contrast + transport strip, non-overlapping `Stem Deck` controls, `Controller Editor` copy cleanup, recorder error surfacing, and live `PerfCapture` snapshot/JSON export.
- **FOH Honesty, Real-Time Synth & Studio Tools (`Console v0.7.1`, `Link v0.5.0`, `Assist/Trellis/Synth v0.5.0`, `Kit v0.3.3`):** WinMM 24-PPQN MIDI Clock output + port presence honesty, live audio unplug detection, unified demo telemetry, `dBFS`/`LUFS`/`dB`/`Hz` units, Monitor read-only `Ack` guard & ch 1–24 scrollbar; masked Link pairing PIN + conflict copy polish; explicit non-demo Assist/Trellis banners, ascending Assist arc & UDP `20808` conflict warning; wait-free SPSC `Synth` audio callback + error surfacing; full `Kit` probe scrolling & `< 0.1 ms` formatting.

## `Combine Suite — Part 1 & Part 2 Wave` (`DECKS v2.2.0`, `Crate v0.6.0`, `Console v0.6.0`, `Link v0.4.0`, `Package Manager v0.6.0`, `Synth/Trellis/Assist v0.4.0`, `Kit v0.3.2`)
- **Live Plugin Hosting & Lookahead Stems (`DECKS v2.2.0`, `combine-io`, `combine-engine`):** Added SHM/`rtrb` subprocess `.vst3`/`.clap` ring audio streaming, Win64 `IPlugView`/`clap_gui` `HWND` popout editors (`--plugin-worker`, `Plugin Rack`), `RollingLookaheadBarScheduler` + `PhotonStreamSession` lookahead separation, 5-part `DrumSep` 4-lane mapping, DVS quadrature vinyl tracking (`DvsDecoder`), `--service-daemon`, Trellis E–H beat quantization, `TA-01` sweep, `VMX-039` coverage, `75` `#[ignore]` triage, and responsive `decks-vinyl` scaling.
- **Phrase Cues, Clash Harmonics & Prolink Inspect (`Combine Crate v0.6.0`):** Added automated `PhraseKind` cue detection, Vocal/Bass clash badges in `Mashup` & inspector, Pro DJ Link `dbserver` CDJ metadata inspector, `Assist` Smart Set/Mashup JSON draft import, Win32 DPAPI Soulseek credentials, `Vocals tune` pill spacing & overview `end` badge contrast fixes, and `"DECKS live"` cleanup.
- **FOH Calibration, `VoiceEnhance` & Video Broadcast (`Combine Console v0.6.0`):** Unified `DualSpectrumRta`, `suggest_room_eq`, `FeedbackNotchBank`, `Bs1770GatedLufsMeter`, and `TruePeakLimiterHelper` on `combine-engine`; wired Photon `VoiceEnhance` live mic talkback + Virtual Soundcheck A/B sync; added OBS-free `BroadcastCompositor` video overlay + dual-disk VOD failover; protected `stream_key` in Win32 DPAPI/CredMan.
- **Cloudless LAN Mesh, Mobile Web Companion & Native Capture (`Combine Link v0.4.0`):** Added bidirectional Pro DJ Link leader/follower + `dbserver` codec, RFC 6762/6763 `_combine-sync._tcp.local.` discovery, interactive delta receiver UI, HTML5 `/mobile`/`/foh` web endpoints, and deterministic offscreen `--screenshot` PNG capture.
- **Smart Planner, E–H Sync, Workspace & Installers (`Assist/Synth/Trellis v0.4.0`, `Kit v0.3.2`, `Package Manager v0.6.0`):** Added read-only Smart Set/Mashup planner, `MasterClockReceiver` + E–H `.cscript`/preset exports, unified root Cargo workspace including `apps/decks/app` with static GNU linkage, expanded CI, `.cdelta` auto-rollback, sanitized diagnostic ZIP export, `COMMUNITY` tab, and WiX/Inno installers.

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
