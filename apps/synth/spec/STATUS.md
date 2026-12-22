# Combine:Forage — Spec Verification Ledger (`apps/synth/spec/STATUS.md`)

> Per `AGENTS.md`, no row may be marked `PASS` or `DONE` without a verified commit hash and observed screenshot/test evidence from an independent verifier.

## Verification Metadata

- **Verifiers:** `forage-verifier` (baseline `39/39`) + `wave2-verifier` (Wave 2 + Suite integration; zero source edits to `apps/synth/src/`)
- **Verified Commit:** `54dddd6` (`apps/synth/` Wave 2) at Suite `HEAD` `aae9e7e` (`dc65260`, `ffac3e8`, `54dddd6`, `47e4ffb`, `aae9e7e`)
- **Automated Tests (`with-build-slot.ps1`):** `cargo test --release --offline -p combine-synth` → **31 lib tests + 5 bin tests passed (`0` failed, `0` warnings)** (`fx_dsp` EQ/FreqShifter/Reflex DSP, `sample_bank` `symphonia` WAV decode/cache, `forage_audio` Sampler + WAV mixdown bounce + clock-lock, `model` transactional Undo/Redo + Group/Scene sync + `.forage` save/open + library indexer/favorites + strictly read-only scratch Crate DB, `sync` `SO_REUSEADDR`/fallback + `AudioLink` bundle, `sequencer`, `groovebox`, `ui` QWERTY pads & safe Audio Settings modal).
- **Suite & Harness Gates (`aae9e7e`):** `ui-ux-harness.ps1 -Component all` → **45/45 PASS (`failures=0`)**; `suite-integration-test.ps1` → **PASS (`exit 0`)**; `yoga-hardware-gate.ps1 -Run100kMeasure` → **PASS (`failures=0`, `yoga-ssh-reachability=REACHABLE`, `crate-library-untouched=PASS`)**; `build-installer.ps1 -DryRun` → **9/9 binaries**; `audit-legacy-cleanup.ps1` → **exit 0**.
- **CLI & Harness Compatibility:**
  - `target/release/synth.exe --build-info` → `app=combine-synth version=0.5.0 scope=standalone name=Combine:Forage transport=cpal+wav+cscript` (`exit=0`)
  - `target/release/synth.exe --demo --screenshot <png>` → `exit=0`, `1500x930` PNG (`191,176` B, `>= 800x500`)
  - `target/release/synth.exe --view mixer --demo --screenshot <png>` → `exit=0`, `1500x930` PNG (`297,262` B, `>= 800x500`)
- **Clean-Room Audit:** `0` NI binaries, `.png`, `.webp`, or `.ttf` files in `apps/synth/` or `apps/package-manager/`; `brand/` untouched (`git status -s -- brand` clean); `C:\CrateLibrary` untouched.
- **Inspected Independent Screenshots (Wave 2 @ `aae9e7e` + Baseline):**
  - `C:\Users\nosta\.gemini\antigravity\brain\8d6e7bc3-040d-48eb-89b9-234735a90616\scratch\ui-ux-run\synth-main.png` (`1500x930`, Wave 2 Workspace)
  - `C:\Users\nosta\.gemini\antigravity\brain\8d6e7bc3-040d-48eb-89b9-234735a90616\scratch\ui-ux-run\synth-mixer.png` (`1500x930`, Wave 2 Mixer + FX Rack)
  - `C:\Users\nosta\.gemini\antigravity\brain\4ae4f7c0-6d3b-43a8-8e1d-3849511065d4\verify3_workspace_1500x930.png` (`1500x930`, Step 3 `Library | Files | Crate` tabs)
  - `C:\Users\nosta\.gemini\antigravity\brain\4ae4f7c0-6d3b-43a8-8e1d-3849511065d4\verify3_crate_1500x930.png` (`1500x930`, Step 3 read-only `Crate` tab via scratch `COMBINE_CRATE_DB_PATH`)
  - `C:\Users\nosta\.gemini\antigravity\brain\4ae4f7c0-6d3b-43a8-8e1d-3849511065d4\verify3_mixer_1500x930.png` (`1500x930`, Step 3 Mixer + FX Rack)
  - `C:\Users\nosta\.gemini\antigravity\brain\4ae4f7c0-6d3b-43a8-8e1d-3849511065d4\verify2_demo_default.png` (`1500x930`)
  - `C:\Users\nosta\.gemini\antigravity\brain\4ae4f7c0-6d3b-43a8-8e1d-3849511065d4\verify2_workspace_1500x930.png` (`1500x930`)
  - `C:\Users\nosta\.gemini\antigravity\brain\4ae4f7c0-6d3b-43a8-8e1d-3849511065d4\verify2_workspace_1210x758.png` (`1210x758`)
  - `C:\Users\nosta\.gemini\antigravity\brain\4ae4f7c0-6d3b-43a8-8e1d-3849511065d4\verify2_workspace_1194x631.png` (`1194x631`)
  - `C:\Users\nosta\.gemini\antigravity\brain\4ae4f7c0-6d3b-43a8-8e1d-3849511065d4\verify2_mixer_1500x930.png` (`1500x930`)
  - `C:\Users\nosta\.gemini\antigravity\brain\4ae4f7c0-6d3b-43a8-8e1d-3849511065d4\verify2_mixer_1210x758.png` (`1210x758`)
  - `C:\Users\nosta\.gemini\antigravity\brain\4ae4f7c0-6d3b-43a8-8e1d-3849511065d4\verify2_mixer_nobrowser_1129x631.png` (`1129x631`)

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
