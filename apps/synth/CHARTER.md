# Combine:Forage — Product Charter (`apps/synth/`)

> **Origin:** Merges the `Forage` (`V2-122` / `V2-097`) and `Synth` (`apps/synth`) lines of activity into one initiative labelled **`Combine:Forage`** per user decision (`2026-12-22`). `Bloom` (`V2-096`) is parked.

---

## 1. Mission & Scope

1. **Replace the unusable `apps/synth` `v0.5.0` prototype** with **`Combine:Forage`**: a clean-room, like-for-like / pixel-for-pixel Maschine 3 style beat-making & performance studio in native Rust.
2. **Integrate `Combine:Forage` into the Combine Suite** (clock/sync, library interoperability with `Crate`, `AudioLink`, `Console`, and `Package Manager` — exact shared-crate refactoring decisions deferred to Step 3).

### Clean-Room Asset & Binary Rule
- Study and match Maschine 3 (`3.4.1`) layout geometry, color/surface tokens, typography metrics, signal routing, and DSP algorithms using clean-room Rust code and original/permissively licensed fonts and vector-rendered controls.
- **Do not** copy or bundle Native Instruments `.exe`/`.dll` binaries, proprietary `.png`/`.webp` assets, or proprietary `.ttf` fonts into `c:\DEV\COMBINE`. Keep `brand/` read-only per [AGENTS.md](../../AGENTS.md).

---

## 2. Target Architecture (From Maschine 3.4.1 Parity Baseline)

### A. Core Data & Transactional Engine
- **Hierarchy:** `Project` → `Song` (Arranger Sections / Idea Space Scenes) → `Group` (`A1..H1`) → `Sound` (`1..16`) → `Slot` insert chain.
- **Transactional state:** Undoable parameter/pattern/clip transactions with parameter snapshots and pattern/clip event containers (`NoteEvent`, modulation automation lanes, `Velocity`).

### B. Audio, Routing & DSP
- **Signal graph:** `Sound` audio/MIDI inputs → per-Sound `Slot` chain → `SoundMixer` (`Gain`, `Pan`, `Mute/Solo`, `AUX 1`, `AUX 2`, `MIDI OUT`) → `Group` bus → `Master` bus.
- **Internal FX & Generators:**
  - Core FX parity: 4-band TDF2 `EQ` (`Low`, `Low-Mid`, `High-Mid`, `High`, `OutputGain`), 12-pole quadrature Hilbert `FreqShifter` (`Coarse`, `Fine`, `Feedback`, `Stereo`, `Mix`, `Invert`), Schroeder diffusion `Reflex` (`Color`, `Smooth`, `Size`, `Mix`), plus compressor, gate, saturator, delays, reverbs, and performance FX.
  - Samplers, time-stretching, slicing (`REX`/transient), drum synths, and stem separation integration (leveraging Combine Suite's existing stem pipeline rather than duplicating ONNX runtimes until Step 3 decides shared boundaries).
- **Clock & Sync:** Ableton Link / Combine `MasterClockReceiver` tempo & bar/beat sync.

### C. UI / Visual Parity Targets
- **Palette & Tokens (Maschine dark hierarchy):** Surface ramp (`#181818`, `#262626`, `#323232`, `#3C3C3C`, `#4A4A4A`), crisp 1 px dividers, high/medium/low/sub content opacities, semantic blue/red/orange/green accents, and the 16/17-color Sound/Group/Scene label palette.
- **Primary Views:**
  1. **Workspace / Arranger View:** Top transport/BPM/swing/sig/Link/CPU header; left `Library | Files` browser (`All Groups`, `Kits`, `Loops`, `MIDI Ext.`, `Multi FX`, search, favorites, footer controls); top `Scene` / `Group` pattern matrix; middle `MASTER | GROUP | SOUND` slot rack; bottom `Pattern` / `Keyboard` / `Velocity` timeline editor.
  2. **Mixer & FX Rack View:** Channel strips (`1..16` Sounds + `Group` + `Master`) with `IO / Aux` views, faders, meters, `Mute/Solo`, `AUX 1`/`AUX 2`, `MIDI OUT`; bottom horizontal FX module rack (`200 px` height, modular widths, rotary arc knobs + toggle controls).

---

## 3. Packaging & Naming Note
- Workspace path remains `apps/synth/` (`combine-synth` `v0.5.0`) during Step 1 to avoid breaking `Cargo.toml`, CI, and `apps/package-manager/` manifests prematurely. Any package/binary rename (`synth` → `forage`) will be scheduled explicitly alongside Step 3 integration.
