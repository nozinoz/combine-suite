# Combine:Forage — Spec Verification Ledger (`apps/synth/spec/STATUS.md`)

> Per `AGENTS.md`, no row may be marked `PASS` or `DONE` without a verified commit hash and observed screenshot/test evidence from an independent verifier.

## Verification Metadata

- **Verifiers:** `forage-verifier` (baseline `39/39`) + `wave2-verifier` (`54dddd6` / `aae9e7e`) + `parity-verifier` (Maschine 3 `3.4.1` Wave A/B/C parity audit & fix verification at `1dca025`; zero source edits to `apps/synth/src/`)
- **Verified Commit:** `1dca025` (including `bc39bce` and `e6241ac` parity fixes over `54dddd6` / `aae9e7e`)
- **Automated Tests (`with-build-slot.ps1`):** `cargo test --release --offline -p combine-synth` → **51 lib tests + 25 bin tests = 76/76 passed (`0` failed, `0` warnings)** (`fx_dsp` EQ/FreqShifter/Reflex/Transient/PerformFX DSP, `engines_dsp` DrumSynth/BassSynth/AudioLoop, `sample_bank` `symphonia` WAV decode/edit/slice/zone, `forage_audio` Sampler + Aux1/2 sends + choke groups + swing + WAV mixdown bounce + clock-lock, `model` transactional Undo/Redo + Group/Scene sync + `.forage` save/open + library indexer/favorites + strictly read-only scratch Crate DB, `theme` NWL tokens, `sync` `SO_REUSEADDR`/fallback + `AudioLink` bundle, `sequencer`, `groovebox`, `ui` widgets/header/browser/arranger/pattern/mixer/dialogs/shot-states).
- **Suite & Harness Gates (`1dca025`):** `ui-ux-harness.ps1 -Component all` → **45/45 PASS (`failures=0`)**; `suite-integration-test.ps1` → **PASS (`exit 0`)**; `yoga-hardware-gate.ps1 -Run100kMeasure` → **PASS (`failures=0`, `yoga-ssh-reachability=REACHABLE`, `crate-library-untouched=PASS`)**; `build-installer.ps1 -DryRun` → **9/9 binaries (`exit 0`)**; `audit-legacy-cleanup.ps1` → **exit 0**.
- **CLI & Harness Compatibility:**
  - `target/release/synth.exe --build-info` → `app=combine-synth version=0.5.0 scope=standalone name=Combine:Forage transport=cpal+wav+cscript` (`exit=0`)
  - `target/release/synth.exe --demo --screenshot <png>` → `exit=0`, `1500x930` PNG (`375,936` B, `>= 800x500`)
  - `target/release/synth.exe --view mixer --demo --screenshot <png>` → `exit=0`, `1500x930` PNG (`354,527` B, `>= 800x500`)
- **Clean-Room Audit:** `0` NI binaries, `.png`, `.webp`, or `.ttf` files in `apps/synth/` or `apps/package-manager/`; `brand/` untouched (`git status -s -- brand` clean); `C:\CrateLibrary` untouched.
- **Inspected Independent Screenshots (Maschine 3 Parity Pass @ `1dca025`):**
  - `C:\Users\nosta\.gemini\antigravity\brain\2e6dfb18-cceb-43ff-9f68-eea7246bf3ea\forage_1909x1035_workspace.png` (`1909x1035`, `508,592` B — Workspace parity vs NI `1909x1035`)
  - `C:\Users\nosta\.gemini\antigravity\brain\2e6dfb18-cceb-43ff-9f68-eea7246bf3ea\forage_1913x1019_mixer.png` (`1913x1019`, `393,923` B — Mixer + FX Rack parity vs NI `1913x1019`)
  - `C:\Users\nosta\.gemini\antigravity\brain\2e6dfb18-cceb-43ff-9f68-eea7246bf3ea\forage_1913x1019_mixer_files.png` (`1913x1019`, `373,675` B — Mixer + Files tab parity)
  - `C:\Users\nosta\.gemini\antigravity\brain\2e6dfb18-cceb-43ff-9f68-eea7246bf3ea\forage_1500x930_workspace.png` (`1500x930`, `375,936` B — Workspace preset, white `Sound 5` header, 3 slots + `+`, `Invert` toggle cell)
  - `C:\Users\nosta\.gemini\antigravity\brain\2e6dfb18-cceb-43ff-9f68-eea7246bf3ea\forage_1500x930_mixer.png` (`1500x930`, `354,527` B — Mixer preset with overflow horizontal scrollbar)
  - `C:\Users\nosta\.gemini\antigravity\brain\2e6dfb18-cceb-43ff-9f68-eea7246bf3ea\forage_1210x758_workspace.png` (`1210x758`, `257,168` B — Compact `CF` header + Workspace preset)
  - `C:\Users\nosta\.gemini\antigravity\brain\2e6dfb18-cceb-43ff-9f68-eea7246bf3ea\forage_1210x758_mixer.png` (`1210x758`, `268,754` B — Compact Mixer preset with overflow horizontal scrollbar)
  - `C:\Users\nosta\.gemini\antigravity\brain\2e6dfb18-cceb-43ff-9f68-eea7246bf3ea\forage_1129x631_mixer_nobrowser.png` (`1129x631`, `219,128` B — Min-width Mixer without Browser)
  - `C:\Users\nosta\.gemini\antigravity\brain\2e6dfb18-cceb-43ff-9f68-eea7246bf3ea\forage_1500x930_arranger.png` (`1500x930`, `414,631` B — Song Arranger mode)
  - `C:\Users\nosta\.gemini\antigravity\brain\2e6dfb18-cceb-43ff-9f68-eea7246bf3ea\forage_1500x930_pad_matrix.png` (`1500x930`, `386,518` B — 4x4 Pad Matrix with width-aware `Sound 1..16` labels)
  - `C:\Users\nosta\.gemini\antigravity\brain\2e6dfb18-cceb-43ff-9f68-eea7246bf3ea\forage_1500x930_sampling_edit.png` (`1500x930`, `225,820` B — Sampling Edit waveform & non-destructive tools)
  - `C:\Users\nosta\.gemini\antigravity\brain\2e6dfb18-cceb-43ff-9f68-eea7246bf3ea\forage_1500x930_sampling_slice.png` (`1500x930`, `237,880` B — Sampling Slice transients & Apply to Group)
  - `C:\Users\nosta\.gemini\antigravity\brain\2e6dfb18-cceb-43ff-9f68-eea7246bf3ea\forage_1500x930_sampling_zone.png` (`1500x930`, `579,684` B — Sampling Zone map with `C2..C6` piano alignment to `Z1 (C2-B3)` / `Root: C3`)
  - `C:\Users\nosta\.gemini\antigravity\brain\2e6dfb18-cceb-43ff-9f68-eea7246bf3ea\forage_1500x930_bank_drawer.png` (`1500x930`, `375,105` B — Browser Bank Cards drawer)
  - `C:\Users\nosta\.gemini\antigravity\brain\2e6dfb18-cceb-43ff-9f68-eea7246bf3ea\forage_1500x930_preferences.png` (`1500x930`, `379,222` B — Preferences vertical top-down stacking across tabs)
  - `C:\Users\nosta\.gemini\antigravity\brain\2e6dfb18-cceb-43ff-9f68-eea7246bf3ea\forage_1500x930_export_audio.png` (`1500x930`, `381,608` B — Export Audio modal)
  - `C:\Users\nosta\.gemini\antigravity\brain\2e6dfb18-cceb-43ff-9f68-eea7246bf3ea\forage_1500x930_floating_plugin.png` (`1500x930`, `373,056` B — Floating plugin editor window)
  - `C:\Users\nosta\.gemini\antigravity\brain\2e6dfb18-cceb-43ff-9f68-eea7246bf3ea\forage_1500x930_param_expanded.png` (`1500x930`, `365,293` B — `192px` expanded Parameter Area with interactive `Macro | MIDI CC | Host Auto` strip)

## Summary

| Screen / Spec | Prefix | Rows | PASS | TODO | FAIL |
|---|---|---:|---:|---:|---:|
| [ShellAndHeader](ShellAndHeader/checklist.md) | `SHL` | 9 | 9 | 0 | 0 |
| [Browser](Browser/checklist.md) | `BRW` | 9 | 9 | 0 | 0 |
| [ArrangerAndPattern](ArrangerAndPattern/checklist.md) | `ARR` / `PAT` | 12 | 12 | 0 | 0 |
| [MixerAndFxRack](MixerAndFxRack/checklist.md) | `MIX` / `FXR` | 9 | 9 | 0 | 0 |
| **Total** | | **39** | **39** | **0** | **0** |

## Verified Row Ledger (`39 / 39 PASS`)

| IDs | Status | Observed Evidence |
|---|---|---|
| `SHL-001..005` | `PASS` | Presets `1129x631`, `1194x631`, `1210x758`, `1500x930` rendered and inspected; `3 px` `#000000` outer margin, `1 px` splitters, `#181818..#4A4A4A` surface ramp, opacity hierarchy, and 16-color + white palette verified in `theme.rs` & screenshots. |
| `SHL-006..009` | `PASS` | Adaptive `FORAGE` / `CF` mark (`1299 px` threshold), `...` menu dropdown, Browser/Mixer toggles, 5-button transport (`Rewind`, `Play`, `Restart`, `Record`, `Loop`), `LINK`, Metronome, `BPM`/`SWING`/`SIG`, `Scene 3`, `Follow`, `1/16 SYNC`, MIDI keyboard, Master meter/CPU/Power/badge, and flat `File Edit View Controller Help` menu bar verified in `verify2_workspace_*.png` & `header.rs`. |
| `BRW-001..009` | `PASS` | Collapsible `324 px` `#181818` Browser, `Library | Files` tabs (`32 px`), 7 category icons + User toggle, `All Groups` + Eye drawer toggle, `TYPES` chips (`Kits`, `Loops`, `MIDI Ext.`, `Multi FX`), Search + `x` + Favorites star, result list with bottom shadow overlay, live `Files` breadcrumb + directory list (`verify2_mixer_1500x930.png`), and footer controls verified in `browser.rs` & screenshots. |
| `ARR-001..005` | `PASS` | Resizable Song/Ideas panel (`147..600 px`, `167`/`210`/`343` presets + drag splitter), left vertical `Ideas`/`Arranger` rail, `Scene 1..3` + `+` header, `A1..D1` Group columns & color footers, `Pattern 1` pill, and `18 px` Arranger bar/beat ruler with `1 px` white playhead & loop region verified in `arranger.rs`, `mod.rs`, & `verify2_workspace_*.png`. |
| `PAT-001..007` | `PASS` | `MASTER | GROUP | SOUND` rack + `Sound 5` + FX chips, `163 px` Sound column + `1..16` Sounds fitting cleanly at `1500x930`, `1210x758`, and `1194x631`, Group dropdown + prehear speaker + Pad/Keyboard toggles, `C1..C5` (`1..5`) piano-key strip, `Pattern 1` header (`Start: 1:1:1`, `Length: Auto`), bar/beat grid, dashed white playhead, `7 px` splitter, and draggable `Velocity` lane (`127..0`, `# 1/16`, pencil toggle) verified in `pattern.rs` & `verify2_workspace_*.png`. |
| `MIX-001..004` | `PASS` | `A1..D1 +` Group bar + `Master` cue toggle, `32 px` Expand/`IO`/`=`/`Aux` rail, `71 px` `Sound 1..16` strips and right-hand `A1 Group A1` summary strip with `-inf` meter readout, `10..0..∞` scale aligned with `0.0 dB` white fader thumbs + `0 dB` tick mark, and unclipped `Mute/Solo/GROUP/AUX 1/AUX 2/MIDI OUT` at `1500x930`, `1210x758`, and `1129x631` verified in `mixer.rs` & `verify2_mixer_*.png`. |
| `FXR-001..005` | `PASS` | `200 px` horizontal FX rack with always-visible horizontal scrollbar, interactive `<noname>` preset/bypass menu + `+` slot button, exact `FREQ SHIFTER` (`316 px`), `REFLEX` (`316 px`), and `EQ` (`633 px`, separators `89, 192, 351, 480`) layouts, `270°` rotary arc knobs, and passing `fx_dsp` unit tests (`EqProcessor`, `FreqShifterProcessor`, `ReflexProcessor`) verified in `mixer.rs`, `fx_dsp.rs`, & `verify2_mixer_*.png`. |
