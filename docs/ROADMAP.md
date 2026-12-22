# Combine Suite — Active Roadmap

> **Maintained under `planning-scribe` (`TA-17..TA-21`) and `AGENTS.md`:** Verbatim user quotes are tagged with source and date; paraphrases are labeled as summaries. Historical Nov 2026 planning artifacts remain preserved under [docs/reference/requirements/](reference/requirements/).

---

## 1. Current Verified Baseline (`HEAD aae9e7e`)

Per [CHANGELOG.md](../CHANGELOG.md) and [Cargo.toml](../Cargo.toml):

| Component | Workspace Path | Current Version | Status / Notes |
|---|---|---|---|
| **DECKS** | `apps/decks/` | `v2.3.1` | 4/8-deck live DJ performance, stems, ASIO, VST3/CLAP rack, SHM tap; `75` `#[ignore]` tests triaged (`42` `env`, `23` `perf-gate`, `5` `artifact-dump`, `5` `hardware`) |
| **Combine Crate** | `apps/crate/` | `v0.7.1` | Library prep, mashup, gigs, export (`470` tests at `966803e`; `yoga-hardware-gate.ps1 -Run100kMeasure` `PASS` at `aae9e7e`) |
| **Combine Console** | `apps/console/` | `v0.7.1` | Session View FOH desk, WASAPI loopback, bus DSP, VST3/CLAP rack, broadcast (`ffac3e8`: deferred ASIO COM probing + `AppAudioKind::ForageSynth`; `65` tests pass) |
| **Combine Package Manager** | `apps/package-manager/` | `v0.7.0` | Unified installer, Ed25519 signing, `.cdelta` rollback, Photon probe, Stems & Packs Forage library manager (`47e4ffb`; `39+1` tests pass) |
| **Combine Link** | `apps/combine-link/` | `v0.5.0` | LAN sync, Pro DJ Link, Stage Link clock/audio, Assist bridge (`dc65260`: `?immutable=1` read-only poll + file-stamp cache in `crates/combine-sync` / `apps/combine-link`; `37` + `23+1+7` tests pass) |
| **Combine Assist** | `apps/assist/` | `v0.5.0` | Local MCP co-pilot (read-only SQLite) |
| **Trellis** | `apps/trellis/` | `v0.5.0` | Controller cue & BeatTick automation |
| **Combine:Forage** *(was `Combine Synth`)* | `apps/synth/` | `v0.5.0` | Clean-room Maschine 3 (`3.4.1`) UI, `symphonia` sampler, DSP, `.forage` save/open, WAV mixdown, read-only Crate browser & Link sync (`1dca025`; `39/39 PASS` in [apps/synth/spec/STATUS.md](../apps/synth/spec/STATUS.md); `51+25` = `76/76` tests) |
| **Combine Kit** | `apps/kit/` | `v0.3.3` | Clean-room DSP & Stage Link verification bench |
| **Bloom (`V2-096`)** | — | *Parked* | Standalone synthesizer + plugin host; parked per 2026-11-19 and 2026-12-22 decisions |

---

## 2. Strategic Realignment Decisions (`2026-12-22`)

- **User decision (`2026-12-22`, user chat, verbatim):**
  - "for the plan, Step 1 -  apps/synth becomes Forage.    the current version is terrible and unusable. so i want the following (1) merge the 'Forage' and 'Synth' lines of activity, they are now one initiative it will be labelled 'Combine:Forage'  (2) create a like-for-like / pixel-=for-pixel instance of Machine 3.  (3) develop/integrate that instance into the 'Combine suite'.   Step (2)  agree.    Step (3)  loosely agree, but perhaps we make these decisions after we finish with the other two steps.   yes, park'Bloom'  for now."
- **Summary of locked rulings (not verbatim):**
  1. **`Combine:Forage` (`apps/synth/`):** Merges the `Forage` (`V2-122` / `V2-097`) and `Synth` (`apps/synth`) initiatives into one product line labelled **`Combine:Forage`**. See [apps/synth/CHARTER.md](../apps/synth/CHARTER.md).
  2. **Maschine 3 parity target:** Build a clean-room, like-for-like / pixel-for-pixel Maschine 3 instance in Rust (informed by static/Ghidra reverse engineering of NI Maschine `3.4.1`, without redistributing proprietary NI binaries, PNGs, or fonts), then integrate it into the Combine Suite.
  3. **`Bloom` (`V2-096`) remains parked:** Preserves the 2026-11-19 separation ([BACKLOG-v2.md](reference/requirements/BACKLOG-v2.md#L126), [NAMES-v2.md](reference/requirements/NAMES-v2.md#L9)).
  4. **Step 3 architecture deferred:** Decisions on shared `crates/combine-*` extraction and cross-module `DECKS` deck-block integration wait until Steps 1 and 2 are complete.

---

## 3. Ordered Execution Plan

### Step 1 — Reconcile Charters & Build `Combine:Forage` *(Verified Complete at `54dddd6`)*
- [x] Establish single active `docs/ROADMAP.md` and sync [docs/README.md](README.md).
- [x] Lock `Combine:Forage` charter in [apps/synth/CHARTER.md](../apps/synth/CHARTER.md) and park `Bloom` (`V2-096`).
- [x] Define and independently verify all `39` clean-room Maschine 3 parity rows across `SHL`, `BRW`, `ARR`, `PAT`, `MIX`, `FXR` in [apps/synth/spec/STATUS.md](../apps/synth/spec/STATUS.md) (`39/39 PASS`; `31` lib + `5` bin tests pass at `54dddd6`; `tools/ui-ux-harness.ps1 -Component synth` `3/3 PASS`).

### Step 2 — Harden & Hardware-Verify Shipped Core Suite *(Verified Complete at `dc65260`, `ffac3e8`, `aae9e7e`)*
- [x] Fix background `combine-link.exe` touching `C:\CrateLibrary\library.db-shm` mtime during read-only gate checks (observed in [apps/crate/spec/STATUS.md](file:///c:/DEV/COMBINE/apps/crate/spec/STATUS.md#L9)): committed at `dc65260` in `crates/combine-sync/src/{lib.rs,sqlite_import.rs}` + `apps/combine-link/src/connectivity.rs` (`37/37` `combine-sync` + `23+1+7` `combine-link`; `crate-library-untouched` `PASS`).
- [x] Fix `tools/suite-integration-test.ps1` step 3 failure: `ffac3e8` (`apps/console/src/{audio_io.rs,main.rs,ui_workspaces.rs}`) deferred ASIO COM device probing until open and skipped startup hardware scans during `--screenshot`, resolving the NI `nimc3asio64.dll` shutdown crash (`-1073741819`); verified `tools/suite-integration-test.ps1` `exit 0` across all steps.
- [x] Verify live Yoga (`nozzi@192.168.0.218`) hardware gate and bench (`aae9e7e`): bumped `tools/yoga-hardware-gate.ps1` default `$SshTimeoutSec` (`3` → `10`), fixed `tools/yoga-100k-bench/run-yoga-100k.ps1` (`BatchMode=yes` + stream sync wait), and ran `yoga-hardware-gate.ps1 -Run100kMeasure` (`REACHABLE`, `failures=0`, `crate-library-untouched` `PASS`) + live Yoga `measure_the_100k_import` (`180.64s`, all 8 searches `<100ms`, `105 MB` peak RSS) + interactive `SessionId=2` Yoga desktop probe (`rig_rehearsal_times_each_step` `PASS` with Xone:DB2 + 2x Kontrol X1; `x1::` `42+2` tests `PASS`; DB2 WDM/WASAPI reopen `PASS` `10/10` callbacks; ASIO `Xone:DB2 USB ASIO driver` opened with `0` handle/MMCSS leak and `0/10` callbacks even in `SessionId=2`).
- [x] Triage the `75` `#[ignore]` tests in `apps/decks/` (`42` `env`, `23` `perf-gate`, `5` `artifact-dump`, `5` `hardware`; `0` untagged) and confirm `0` `Crate` (`104` `DIMMED-OK`/`HELD-OK`) or `DECKS` (`13` Traktor `HELD-OK`) deferred rows are blocked by Yoga hardware checks.

### Step 3 — Combine Suite Integration & Wave 2 (`Combine:Forage` + Stems & Packs, *Verified Complete at `54dddd6`, `47e4ffb`, `aae9e7e`*)
- [x] Wire Forage Stage Clock (`SO_REUSEADDR` + `combine-link-status.json` fallback + `SampleClockLock` phase lock), read-only `Crate` Browser tab (`combine-sync`, scratch-safe), `AudioLink` bundle / `.cscript` export, `symphonia` sample playback (`SampleBank` + `SampleVoice` + `PrehearVoice`), runtime local/Maschine sample library indexer, `.forage` Save/Open, `bounce_project_wav` WAV mixdown, QWERTY pad triggers, `SAMPLER` FX rack card, and safe `Audio & MIDI Settings` modal in `apps/synth/` (`54dddd6`, `31+5` = `36/36` tests pass).
- [x] Keep release slug `"synth"` / `synth.exe` and update display branding to `"Combine:Forage"`, plus deliver `STEMS & PACKS` `Combine:Forage Sound & Sample Library` card + `%LOCALAPPDATA%\Combine\packs\library-paths.json` contract (`ForageLibraryPathsConfig`) in `apps/package-manager/` (`47e4ffb`; `39+1` = `40/40` tests pass), add `AppAudioKind::ForageSynth` in `apps/console/` (`ffac3e8`; `65` tests pass), and extend `tools/ui-ux-harness.ps1` (`aae9e7e`).
- [x] Refresh modified release ZIPs (`synth`, `console`, `link`, `combine-package-manager`) and pass full release gates at `aae9e7e` (`ui-ux-harness.ps1 -Component all` `45/45` `failures=0`, `suite-integration-test.ps1` `exit 0`, `yoga-hardware-gate.ps1 -Run100kMeasure` `failures=0`, `build-installer.ps1 -DryRun` `9/9`, `audit-legacy-cleanup.ps1` `exit 0`).

### Step 4 — Maschine 3 (`3.4.1`) Clean-Room Parity Waves A–C *(Verified Complete at `1dca025`)*
- [x] Complete Wave A/B/C clean-room Maschine 3 visual & functional parity in `apps/synth/` (`1dca025`, including `bc39bce` and `e6241ac`): NWL surface/stroke/state tokens, `50px`/`34px` knobs, `16x7px` grooved fader thumb, etched separators, `#2B2B2B` card preset bar, `140px`/`192px` Parameter Area with toggle cells & interactive `Macro`/`MIDI CC`/`Host Auto` strip, `Sampling` Edit/Slice/Zone (`C2..C6` piano alignment), width-aware `4x4` Pad Matrix labels, vertical `Preferences`/`Export Audio`/`About` dialogs, and overflow-aware Mixer horizontal scrollbar (`76/76` `combine-synth` tests `0` warnings; `18` parity PNGs verified with `0` defects; `ui-ux-harness.ps1` `45/45`, `suite-integration-test.ps1` `exit 0`, `yoga-hardware-gate.ps1 -Run100kMeasure` `failures=0`, `build-installer.ps1 -DryRun` `9/9`, `audit-legacy-cleanup.ps1` `exit 0`).
