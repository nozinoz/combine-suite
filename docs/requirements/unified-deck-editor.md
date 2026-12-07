# Requirement Spec: Unified Deck Visuals & Crate Super-Editor

**Status:** Draft  
**Date:** 2026-12-07  
**Scope:** `crates/combine-wave`, `crates/combine-deck-ui` (proposed), `apps/decks`, `apps/crate`

---

## 1. Vision & Principles

> "the Crate edit view, has alot more space to work with and will be driven by mouse and keyboard. so a unified Shared Deck Engine & Visuals would be a start. then we take those design elements and language and we launch into the Crate edit super features, with detailed Stems development, tuning and curation. audio track file trimming (start and end) etc."  
> — User direction (2026-12-07)

1. **One Visual & Interaction Language**: Crate's Edit View and DECKS's Advanced Deck must look, scroll, zoom, and behave identically for core DJ operations (zoom buttons, playback glide, playhead, Floating Cue, grid markers, cue marks, and `CUE | MOVE | GRID` controls).
2. **Mouse & Keyboard First in Crate**: Crate has a larger canvas and is mouse/keyboard driven, allowing richer precision editing without sacrificing DECKS muscle memory.
3. **Crate Prep Super-Features on Top**: Built cleanly around/below the unified Advanced Deck core rather than inventing a separate UI grammar.

---

## 2. Phase 1 — Unified Shared Deck Engine & Visuals

Extract or share common deck primitives (in `crates/combine-wave` / `crates/combine-deck-ui`) used by both **DECKS** and **Crate**:
- **Zoom Controls & Scaling**:
  - Hover-revealed `+` / `=` (reset to default) / `-` column on the right edge of the zoomed waveform.
  - Smooth continuous scaling (`2^(3 * (zoom + 0.75))` px/sec across `-1..+1`) plus keyboard zoom shortcuts and beat-snap readout.
- **Waveform & Overview Rendering**:
  - Shared Spectrum RGB colorizer (`lo`/`mid`/`hi` RMS smooth gradient) + track-time-locked column rendering + sub-bin PCM peak sampling when zoomed in (`fpp_px < WAVE_HOP`).
  - Overview stripe with played-region dimming, minute markers, grid triangles, cue ticks, and active loop fill.
- **Playback & Playhead Mechanics**:
  - `glide()` smoothing (`GLIDE_GAIN` / `GLIDE_SNAP`) between audio callback position updates.
  - 1 px orange playhead with top cap; `CUE`/`CUP` Floating Cue (white line + top white triangle); hold-to-play preview on `Cue` and hotcues when stopped; click-drag waveform scrubbing.
- **Grid Markers & Cue Flags**:
  - **Grid markers**: White bottom triangles on both zoomed waveform and overview stripe, plus **Grid Edit Contrast** dimming outside the active tempo zone.
  - **Cue & loop flags**: Colored vertical line + numbered top pentagon flag (`Cue`, `Load`, `Grid`, `Loop`, `Fade-In/Out`) and loop bar.
- **Unified DECKS Transport & `CUE | GRID | TRIM` Advanced Bar (no `MOVE` tab)**:
  - **Transport**: `Play`, `CUE`, `CUP`, `FLX`, `REV`, beat-size selector (`< | 1 | 2 | 4 | 8 | 16 | 32 | 64 | >`), and `IN`, `OUT`, `Loop Active (⟳)`.
  - **CUE**: 8-cell hotcue bar + `Prev/Next Cue`, Cue List dropdown, `mm:ss:ms` readout, inline click-to-rename, `Type` selector, `‹ Store ›`, `Trash`, and `MAP`.
  - **GRID** (exact DECKS layout): Left 2×3 icon cluster (`Move Marker BWD/FWD`, `Analysis Lock`, `Move Grid L/R`, `BPM -/+` 4x on right-click, `Beat Tick`), center wide BPM display (`124.000`), and right controls (`Set Downbeat`, `< Set Marker >`, `Reset Grid`, `×2/3`, `Delete`, `/2`, `×2`, `Reset BPM`, `TAP`).
  - **TRIM** (in the same compact panel format as `CUE` & `GRID`): `Set Start @ Head`, `Trim Start`, `Set End @ Head`, `Trim End`, `Fade In/Out`, `Zero-Crossing Snap`, `Quick Save`, `Apply Trim to Copy…`, `Undo`, and `Clear`, with stacked `CUE / GRID / TRIM` switcher on the right.

---

## 3. Phase 2 — Crate Edit Super-Features

Extending the shared Advanced Deck inside Crate's larger mouse-and-keyboard workspace:
- **Detailed Stems Development, Fidelity Tuning & Bleed Removal**:
  - Dedicated multi-lane stem waveforms (Vocals, Drums, Bass, Other) aligned to the shared zoom/playhead/grid timeline, per-stem Solo/Mute/Gain, **De-bleed / isolation tuning** (bleed suppression % + frequency focus / Vocal Focus preset + separation model selector like `htdemucs_ft` / `mdx_extra`), and stem export.
- **Gain & 10-Band Equaliser (Single Shared Save)**:
  - **Auto-Gain & Loudness Normalization** with live stereo `L/R` clipping/volume meter (`-24..0 dB CLIP` + clip LEDs) side-by-side with a **10-Band Equaliser** (`31 Hz–16 kHz`, presets + Flat), committed through one shared **Save Gain & EQ** (+ Undo) bar.
- **Extended Prep, Metadata & Format Tools**:
  - **Live Stereo Peak / Clipping Meter** in Auto-Gain & Loudness Normalization (`L/R` bars, `-24..0 dB CLIP` scale, redline clip LEDs + Clear Clip) updating live during playback while adjusting gain.
  - Full **Track Info & Tags** grid (`Title`, `Artist`, `Remixer`, `Mix`, `Album`, `Label`, `Catalog no.`, `Producer`, `Genre`, `Release`, `Track no.`, `Composer`, `Key`, `BPM`, `Rating`, `Colour`, `Comment`, `Comment 2`, `Grouping`, `Tags`, plus artwork drop/lookup).
  - **Unified `Look up online` (Tags + Album Art)**: Clicking **Look up online** searches both metadata and cover art together (with preview and `Accept Tags & Art` / `Art Only`).
  - **Global Metadata & Album Art Hunt (Library View)**: Separate Crate-wide batch action placed in the general **Library** view (not inside Edit view) to hunt and auto-accept metadata and download album art across all songs in the library.
  - Full **Format & Write-Back** panel (source codec/sample rate/bit depth/bitrate/channels/size specs, target conversion options: `AIFF 16/24-bit`, `WAV 16/24-bit`, `FLAC`, `MP3 320 / V0`, `AAC`, sample rate selector, `Save Copy…`, and atomic tag/artwork write-back).
