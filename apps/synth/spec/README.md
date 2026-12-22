# Combine:Forage — Pixel-Parity & Engine Spec (`apps/synth/spec/`)

**Scope:** Clean-room, like-for-like / pixel-for-pixel Maschine 3 (`3.4.1`) implementation in Rust (`Combine:Forage`, per [CHARTER.md](../CHARTER.md) and [docs/ROADMAP.md](../../../docs/ROADMAP.md)).

## Clean-Room & Verification Rules
- **Reference only:** Measurements, colors, coordinates, and DSP topologies below are derived from our reverse-engineering dossier of NI Maschine `3.4.1` (`Maschine 3.exe` NWL stylesheets, `LumenDarkTheme`, Ghidra DSP decompilation, and user-provided Maschine 3 screenshots). Do not copy or embed NI proprietary binaries, PNGs, or fonts.
- **Verification rule (`AGENTS.md`):** Every checklist row starts at `TODO` in [STATUS.md](STATUS.md) and stays `TODO` until implemented, screenshotted/tested, and verified by an independent verifier with a commit hash.

## Folders & ID Prefixes

| Folder | Prefix | Covers |
|---|---|---|
| [ShellAndHeader](ShellAndHeader/checklist.md) | `SHL` | Window presets, splitters, dark palette tokens, top transport/clock/CPU bar |
| [Browser](Browser/checklist.md) | `BRW` | `324 px` left Library/Files browser, category tabs, type chips, search, result list, footer |
| [ArrangerAndPattern](ArrangerAndPattern/checklist.md) | `ARR`, `PAT` | Ideas/Arranger scene matrix, `MASTER \| GROUP \| SOUND` rack, Pattern/Keyboard/Velocity editor |
| [MixerAndFxRack](MixerAndFxRack/checklist.md) | `MIX`, `FXR` | `32 px` IO/Aux strip, `71 px` channel strips, `200 px` horizontal FX modules (`EQ`, `FreqShifter`, `Reflex`) |
