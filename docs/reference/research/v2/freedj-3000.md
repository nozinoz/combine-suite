# FreeDJ-3000 review: time-stretch and rekordbox reader

> Validated 2026-11-13: see the last section ("Validation pass"). Corrections are marked **CORRECTED** inline and the original wording is kept in the table there. Since this report was written the project accepts GPL code in its private builds; items affected are marked **UPDATE**.

Repo: https://github.com/audiodestrukt/freedj-3000 (Rust DJ player, workspace licence GPL-2.0-or-later (set in Cargo.toml and README; the repo has no LICENSE file at its root, so GitHub shows no licence); crate names are `opendeck-*`, README calls it "freedj"). Reviewed 2026-11-12 by reading files over the GitHub API only. Nothing was cloned, built or run. Numbers below are the author's own, not ours.

## 1. Verdict table

| Component | Licence | v1 / v2 / neither | Fit | Effort to adopt |
|---|---|---|---|---|
| `crates/timestretch` glue (`Stretcher` enum, `TimestretechStage`, `BungeeStage`, build.rs, FFI, perf tests) | GPL-2.0-or-later (`license.workspace`) | v2 only as code. Design is free to copy. | High as a blueprint; the wrapper is small (~800 lines incl. tests) | Low (clean-room rewrite for v1: 1 to 2 days) |
| `third_party/rubberband` (Rubber Band R3 "Finer", single-file build) | GPL-2.0-or-later, or a paid commercial licence from Breakfast Quay (its README says so). (c) 2007-2024 Particular Programs Ltd | v2 only (v1 only with a commercial licence). **UPDATE 2026-11-13: GPL is now acceptable for private builds, so Rubber Band R3 can be used now in any private build; only the public v1 release is blocked.** | Best quality, heaviest CPU (see 2.5) | Low in v2 (vendored `RubberBandSingle.cpp` + `cc` crate; MSVC handled) |
| `third_party/bungee` (Bungee "Basic", upstream kupix/bungee, commit 052451e, 2026-09-27) | MPL-2.0 | **v1 OK** (file-level copyleft: keep notices, publish any changes to Bungee's own files; Harvesta itself stays closed) | Good: about 1/6 of R3 CPU, native reverse and zero speed | Medium (C++20 via `cc`, plus a push adapter; FreeDJ already builds it on Windows CI) |
| Bungee dep: pffft (`third_party/bungee/pffft`) | BSD-like (its own README) | v1 OK | n/a | Comes with Bungee |
| Bungee dep: Eigen headers (pruned) | MPL-2.0 (`eigen/COPYING.MPL2`) | v1 OK | n/a | Comes with Bungee |
| `csrc/bungee_shim.cpp`, `bungee_sys.rs` (push adapter) | GPL-2.0-or-later (FreeDJ's own) | v2 only as code; design reusable | The clever bit; ~230 lines | Low to rewrite |
| `src/wsola.rs` | GPL-2.0-or-later (own pure-Rust WSOLA, 288 lines) | v2 only as code | Low quality; only for very weak CPUs | Low |
| `rubato` (non-keylock resample, upstream crate) | MIT | v1 OK | n/a | n/a |
| `crates/rekordbox` (adapter over rekordcrate) | GPL-2.0-or-later (362 lines) | v2 only as code (since 2026-11-13: usable in private builds; still not in the public v1) | Reads PDB tables and ANLZ beats/cues/preview; no colours, comments, phrases | Low |
| `third_party/rekordcrate` (vendored Holzhaus/rekordcrate 0.3.0) | MPL-2.0 (`COPYING`, Cargo.toml) | **v1 OK** | The real reader: PDB, ANLZ DAT/EXT/2EX incl. colours, comments, PSSI; plus rekordbox XML and settings files | Very low: depend on upstream crates.io `rekordcrate` |
| `third_party/rekordcrate/data/*` fixtures | Same repo (MPL-2.0); contents are Pioneer demo data, check provenance before redistributing | Tests only | Useful | Low |
| `crates/app/examples/stretch_ab.rs` | GPL-2.0-or-later | v2 only as code; technique is free | Directly relevant to offline render | Trivial |
| `crates/analysis`, `crates/minibpm-sys` | Not reviewed (out of scope) | n/a | n/a | n/a |

Only three directories live under `third_party/`: `bungee`, `rubberband`, `rekordcrate`. No Signalsmith, no SoundTouch, no other vendored code.

Licence flag: FreeDJ's own PLAN.md (line 264) calls system `librubberband-dev` "LGPL 2.1+". For Rubber Band 3.x that is wrong: its vendored README says GPL v2 or later, or commercial. Do not rely on that claim.

## 2. Time-stretch detail

### 2.1 Interface design
- One trait, `opendeck_types::PipelineStage`: `process(&mut self, input: &[f32] /*interleaved*/, output: &mut Vec<f32>)`, `set_speed(f32)`, `set_pitch_semitones(f32)`, `latency_frames() -> usize`, `reset()`. Push model: feed interleaved frames, the stage appends whatever is ready to `output`.
- `Stretcher` is an enum (`RubberBand(TimestretechStage)`, `Bungee(BungeeStage)` behind feature `bungee`, `Wsola(WsolaStage)`) implementing `PipelineStage` by delegation. `Engine::from_env()` reads `OPENDECK_STRETCH=rubberband|bungee|wsola` (default Rubber Band; unknown values fall back with a warning).
- `ResampleStage` (rubato) is for no-keylock; per the design doc it is still a passthrough stub, and the WSOLA engine currently holds the working varispeed path (pitch = speed, Hermite read).
- Shared contract: after `reset()`, `latency_frames()` of input must go in before real output appears; the deck pre-rolls silence for that amount (`audio.rs` ~lines 851-862). For Rubber Band, `arm_start()` uses `get_preferred_start_pad` and `get_start_delay` so a cue on a kick keeps its first ~29 ms.

### 2.2 How each backend is built
- **Rubber Band R3:** hand-written C FFI (`rubberband_sys.rs`, 80 lines) against `rubberband-c.h`. `build.rs` tries system `librubberband` via pkg-config (>= 3.0.0), else compiles the vendored `single/RubberBandSingle.cpp` (one translation unit, C++14, no threading, built-in resampler, vDSP FFT on Apple) with the `cc` crate. Windows handled (`\\?\` prefix strip, `NOMINMAX`). Options constant `REALTIME_R3_OPTIONS` = REAL_TIME | TRANSIENTS_CRISP | PHASE_LAMINAR | THREADING_NEVER | PITCH_HIGH_CONSISTENCY | CHANNELS_TOGETHER | ENGINE_FINER.
- **Bungee Basic:** vendored C++20 source built by `cc` into `opendeck_bungee`; pffft built as C; Eigen headers only. A 231-line C++ shim (`csrc/bungee_shim.cpp`) exposes a C API (`od_bungee_create/process/latency/reset/destroy/version`) that turns Bungee's pull/granular API into a push API. Bungee natively takes the input position, speed and pitch of every grain (~100 grains/s), so reverse and zero speed are native. The shim keeps an input history and runs whole grains (specify, analyse, synthesise) per push; it avoids `Bungee::Stream` because that leaves a grain half-done and a reset aborts inside the library. No source changes to Bungee (VENDORED.md).
- **WSOLA:** pure Rust. 40 ms sequence, 15 ms seek, 8 ms overlap, correlation search on a mono downmix (coarse step 4, then fine), linear crossfade, Hermite resampler for pitch. Latency ~55 ms. No FFT.
- **Signalsmith Stretch: not implemented.** It appears only as prose: BENCHMARKS.md and raspberry-pi.md name "signalsmith-stretch (MIT, lighter)" as the documented fallback if R3 cannot keep up on a Pi 4. The author later chose Bungee and WSOLA instead. No code, no measurements.

### 2.3 Real-time behaviour
- Block size: `BLOCK_FRAMES = 512` input frames per push (~11.6 ms at 44.1 kHz); larger inputs are chunked. Rubber Band is told `set_max_process_size(512)`.
- Latency: Rubber Band R3 reported through `rubberband_get_latency`, documented as "~100 ms" (PLAN/AUDIO_ENGINE), handled by pre-roll; a stem mute was heard ~70 to 120 ms after the command with R3 (includes ~93 ms output buffer). Bungee "about 186 ms" (stems-overcue.md; a prose figure, the doc says it still needs measuring). WSOLA ~55 ms. `stretch_ab` prints exact latency per engine in frames and ms when run.
- Steady-state allocation: mostly pre-sized (per-channel deinterleave buffers, Bungee output buffer sized for 0.25x speed). Weak spots: output goes to a caller `Vec<f32>` via `resize` per push (fine if the caller keeps capacity; `audio.rs` pre-allocates `ts_out` at 8 blocks), the Rubber Band start-pad path allocates a silence `vec!` after each reset, and Bungee buffers grow once if speed goes below 0.25. All of this runs on a dedicated `audio-proc` thread feeding an `rtrb` lock-free ring; the cpal callback only drains the ring, so none of it runs inside the audio callback. Adequate, not hard-real-time clean.
- Live changes: `set_speed()` is called before every block. Rubber Band: `set_time_ratio(1/speed)` only when the change exceeds 1e-5; `set_pitch_scale(2^(st/12))` when pitch changes by more than 1e-4. Bungee: speed and pitch scale are arguments to every `od_bungee_process` call, so changes are instantaneous per grain. Master Tempo off = pitch tracks speed (`12*log2(speed)` semitones); WSOLA turns that into a plain varispeed read.
- R3 cost rises off 1.0x (heaviest near 0.5x since it emits 2x the frames).

### 2.4 Multi-channel and stems
- Channels are a constructor argument; Rubber Band uses CHANNELS_TOGETHER; the deck passes the file's channel count (stereo in practice). No per-stem stretching.
- Stems (`docs/design/stems-overcue.md`, `crates/app/src/stems.rs`): the stem mixer applies gains and sums before the single stretcher, so still **one stretcher per deck**, mix costs three multiply-adds per sample. Consequence: a stem mute is heard only after stretcher latency (~186 ms with Bungee). Fallback in the doc is stretching stems separately, at 3x the cost.

### 2.5 Reported CPU numbers (author's, not verified by us)
| Item | R3 | Bungee | WSOLA |
|---|---|---|---|
| Desktop (RTX 4070 box) real-time factor at 1.0x | 0.034 (perf test) / 0.045 (Pi Zero doc) | 0.005 | 0.004 (a copy) |
| Desktop RTF at 0.5x / 2.0x | 0.062 / 0.027 | n/a | n/a |
| Normalised to an FFT calibration, at 0.92x | 2.5 | 0.40 | 0.07 |
| 527 s track at 0.92x, offline render time | 25.7 s | 2.9 s | 0.48 s |
| Raspberry Pi 4 (A72) at 1.0x | **~0.72 of one core** | ~0.08 core (scaled estimate) | n/a |
| Raspberry Pi 5 | whole app 0.58 core; stretcher not isolated | n/a | n/a |
| Pi Zero W (ARM11, 1 core), key-lock on, -6% | n/a | 58 to 65 % of the core; 4.6 s underrun in 60 s | **3.6 %**, no underrun |
| iPad (Xcode gauge, whole app, R3 at 1.0x) | ~26 % of a core (likely Debug) | n/a | n/a |
| Zero 2 W (estimate) | 2.2 cores, not real-time | ~0.25 core | n/a |

Reading for a low-spec Windows laptop: on x86 desktop R3 is ~3 to 6 % of a core, so one deck is fine on any recent laptop. The Pi 4 figure (0.72 core R3, ~0.08 Bungee) is the weak-CPU data point and it is ARM, not x86. Two decks plus stems on the Yoga is the open risk; measure there.

### 2.6 Quality notes
- No objective quality data in the repo. Quality is judged by blind listening using `stretch_ab` (it renders each engine at each speed to WAV; the README suggests hash-renaming files). No recorded listening results are in the repo. Author statements only: R3 "reference quality"/"best-sounding open-source stretcher"; Bungee "adaptive phase vocoder"; WSOLA "transients can double at large ratios", SoundTouch-like sound. PLAN.md first rejected WSOLA ("good only for +-8%") then shipped it for one-core boards.
- Test `rubberband_keeps_the_transient_at_a_cue` checks R3 attack peak > 0.6 of input and onset within 2 ms at several speeds.

### 2.7 Test coverage
- In `crates/timestretch/src/lib.rs` (about 190 lines of tests): R3 real-time-factor regression guard (two checks per speed: ratio normalised against an in-test rustfft calibration, and absolute RTF ceilings; `OPENDECK_RTF_CEIL` rescales), RTF checks for Bungee and WSOLA (absolute ceilings only), frame-accounting and signal-sanity tests for Bungee and WSOLA (output length ~ input/speed after latency, RMS and peak bounds, strong start after reset), the R3 cue-transient test. `wsola.rs` has unit tests (unity is a pure delay; varispeed reads at rate).
- Gaps: no pitch-accuracy test, no spectral or transient metrics for Bungee, no live speed-ramp test, no reverse or zero-speed test, no end-of-stream flush (see 2.8).

### 2.8 Fit to our needs
- (a) **Keylock quality and CPU on a low-spec Windows laptop.** For v1 the only permissive engine here is Bungee (MPL-2.0): cheap, builds with MSVC (the repo has `windows.yml`). Its ~186 ms latency matters for stem mutes and cue-start feel, not for sync playback with pre-roll. Bungee-versus-R3 quality is not independently measured; run blind `stretch_ab`-style tests on our tracks. Rubber Band is v2 only.
- (b) **Beat normalisation (offline steady-tempo render from a warp map).** The model fits. `stretch_ab.rs` is already an offline loop: decode, pre-roll with `latency_frames()` of silence, 512-frame blocks, `set_speed` then `process`, write float WAV. A warp map means calling `set_speed(local_ratio)` per block (or per grain) from the map; both engines accept per-call speed changes, and Bungee is the better match because speed is a per-grain argument. What `stretch_ab` does not do and we would write: flush the tail (no final-block call, so up to `latency_frames` of end audio is lost), compensate start latency, and map source time to output time. The push shim's input position is implicit (running push position), so non-monotonic or jumping warp maps need Bungee's native grain API directly.
- Neither engine does beat-grid sync itself; that logic is ours.

## 3. Rekordbox reader detail

### 3.1 Structure and provenance
- `third_party/rekordcrate` is upstream https://github.com/Holzhaus/rekordcrate v0.3.0 (from crates.io), **MPL-2.0**, author Jan Holthuis. Upstream repo licence is MPL-2.0 (confirmed through the GitHub API; last push 2026-11-02; tags v0.1.0, v0.2.0, v0.2.1, v0.3.0).
- FreeDJ's modifications (per its `VENDOR.md`) are minimal: (1) `src/pdb/mod.rs` struct fields made `pub` by a sed pattern so Track/Artist/PlaylistEntry rows are readable; (2) `src/lib.rs` gets `#![allow(warnings)]` and loses crate-level lint denies; (3) build artefacts removed. `src/anlz.rs` and `src/pdb/string.rs` are untouched. Wired in via `[patch.crates-io]` in the workspace root. VENDOR.md says upstreaming the visibility change is the intended end state (not checked whether upstream main has since done it).
- `crates/rekordbox` (`opendeck-rekordbox`) depends on `rekordcrate 0.3` with `default-features = false`, plus binrw 0.14, anyhow, log. GPL, 362 lines, a thin adapter.

### 3.2 What it reads
Through the FreeDJ adapter (`crates/rekordbox/src/lib.rs`):
- `read_export(usb_root)` / `read_export_from(reader, root)`: `export.pdb` rows Track, Artist, Album, Key, Artwork, PlaylistTreeNode, PlaylistEntry, HistoryPlaylist, HistoryEntry. Result `RbExport` with `RbTrack` (id, title, artist, album, key name, date added, artwork path, bpm, duration, sample rate, file path, ANLZ path) and the playlist tree (folders and playlists), playlist and history track lists. Colour, Genre and Label rows are parsed by rekordcrate but ignored by the adapter. Takes any `Read + Seek` (they use it over NFS).
- `read_anlz(path)` / `read_anlz_from`: `.DAT` only: beat grid (`RbBeat`: time ms, bpm, beat in bar), memory and hot cues (`RbCue`: time ms, loop flag, loop length, hot cue number), 400-column blue preview waveform. **Dropped by the adapter:** cue colours, cue comments, all `.EXT`/`.2EX` content, detailed/colour/3-band waveforms, phrase data.

What rekordcrate itself models in ANLZ (`src/anlz.rs`, 978 lines):
- Section kinds: BeatGrid, CueList (memory and hot cues, loop flag, hot-cue number), **ExtendedCueList** (per-cue `color: ColorIndex`, UTF-16BE `comment`, loop numerator/denominator), Path, VBR, WaveformPreview, TinyWaveformPreview, WaveformDetail, WaveformColorPreview, WaveformColorDetail (**CORRECTED 2026-11-13: the original wording "3-band data" was wrong for released 0.3.0. These are the colour waveforms PWV4/PWV5. The real 3-band waveforms (PWV6/PWV7/PWVC in `.2EX`) are only on upstream `main`, not in 0.3.0 on crates.io; in 0.3.0 they land in `Unknown`**), **SongStructure (PSSI, phrase analysis)** with `Mood`, `Bank`, `end_beat`, and `Phrase` entries, and an `Unknown` fallback so unknown tags do not fail the file. PSSI handles the RB6+ XOR-encrypted form (key derived from entry count; `xor.rs`) and can write it back.
- Hot-cue colour index table (0x01.. palette) is documented in the source. The legacy `Cue` struct has no colour; read the extended list.
- Beat entries carry time, tempo (x100 bpm) and beat number.
- Also in rekordcrate but unused by FreeDJ: the four `*SETTING.DAT` parsers and an **XML parser/serialiser** (`xml.rs`, 454 lines, serde + quick-xml) for the rekordbox "DJ_PLAYLISTS" XML (`Document`, `Collection`, `Playlists`). Several `Document` fields are private in the vendored file; check upstream for accessors before relying on it. (xml.rs exists in released 0.3.0; XML support was the headline feature of 0.3.0.)

### 3.3 Write support
- The crate has some: `BinWrite` derives on ANLZ items, an encrypted-PSSI writer, `BinWrite for Track`, and `Serialize` on XML structs. FreeDJ uses none of it; its adapter is read-only. For us read-only is a matter of what we call.

### 3.4 Robustness, tests, fixtures
- An ANLZ parse error fails the whole file (binrw error mapped to `anyhow`); only unknown section tags are tolerated. The PDB reader returns `Result`. Treat any real library as untrusted input: add size limits and `catch_unwind`, since count-driven binrw reads can allocate large vectors on corrupt data (recommendation, not verified).
- rekordcrate tests: the four setting families, a loader test, a PDB row-count test, and macro-generated fixture round-trip tests (`tests_anlz.rs.in`, `tests_pdb.rs.in`, `tests_setting.rs.in`, `tests_xml.rs.in`). Fixtures in `data/`: `complete_export/demo_tracks` (two real tracks with `ANLZ0000.DAT/.EXT/.2EX`, `export.pdb`, `exportExt.pdb`), `complete_export/empty`, `pdb/num_rows/export.pdb`, `xml/database.xml`, about 40 setting variants.
- FreeDJ adapter tests: one fixture test on the demo export (key, date, 400-column preview) and one hardware-gated test (`OPENDECK_TEST_RB`, 125 BPM, 480 ms beat gap). The `analysis_vs_rekordbox` example compares their BPM/grid analyser to rekordbox grids on a real stick.
- Scope: all of this is the **device-export** format (`PIONEER/rekordbox/export.pdb`, `PIONEER/USBANLZ/...`), what CDJs read. Not the desktop library.

### 3.5 Rekordbox 6/7 desktop library (`master.db`)
- **No support.** FreeDJ has no `master.db`, SQLCipher, rekordbox-XML import, Traktor NML or Serato code (repo search for `master.db` and `sqlcipher` found nothing; NML/Serato appear only in HID-emulation notes). rekordcrate has no `master.db` support either.
- **ADDED 2026-11-13:** newer Pioneer hardware and rekordbox 6/7 can also write a SQLCipher-encrypted "Device Library Plus" export (`exportLibrary.db`) instead of or beside `export.pdb`. rekordcrate 0.3.0 cannot read it. A pull request (#269, open, not merged, read-only, feature-gated, bundles SQLCipher with rekordbox's default key) and an issue (#172) exist upstream. pyrekordbox (MIT) already reads `master.db` and Device Library Plus.
- So V2-019 for rekordbox needs one of: (1) the user exports a device export or rekordbox XML, read with rekordcrate (permissive); or (2) a `master.db` reader that opens the SQLCipher database with the community-documented key (as pyrekordbox does), which needs a SQLCipher-capable SQLite build. Do a legal check before shipping a key in v1.

### 3.6 Fit to our needs
- (c) **V2-019 import.** Rekordbox: use rekordcrate (ANLZ + PDB + XML, MPL-2.0, v1-safe). FreeDJ's adapter shows the mapping but drops colours and comments, so write our own from `ExtendedCueList`. Traktor NML and Serato: nothing here or in rekordcrate; separate work (NML is plain XML; Serato data lives in file-tag GEOB frames and `_Serato_` crate files).
- (d) **Phrase data.** Present in the crate (`SongStructure`, PSSI in `.EXT`), not exposed by FreeDJ's adapter. Only exists for tracks analysed in rekordbox 6+.

## 4. Recommendations

1. **v1 (public): take no FreeDJ code.** All of its own code is GPL. Reuse design only. **UPDATE 2026-11-13:** for private builds GPL code is now acceptable, so FreeDJ's own GPL-2.0-or-later code (shim, wrapper, adapter) and Rubber Band (R2 and R3) can be used in private builds. Keep them out of `release.ps1` and the public repo. Check: FreeDJ's GPL is "2.0 or later"; fine for a private build, but do not mix into anything published.
2. **Key-lock for v1: Bungee Basic (MPL-2.0).** Study `crates/timestretch/build.rs` (`build_bungee()` flags: C++20, `eigen_assert`, `EIGEN_DONT_PARALLELIZE`, `BUNGEE_SELF_TEST=0`, `-fwrapv`, MSVC `NOMINMAX`), `csrc/bungee_shim.cpp` (push adapter pattern, history buffer, grain loop, reset behaviour), `src/lib.rs` (`BungeeStage`, `MIN_SPEED_PREALLOC`), `third_party/bungee/VENDORED.md` (how Eigen was pruned). Rewrite shim and wrapper ourselves; vendor Bungee from https://github.com/kupix/bungee at a pinned commit; ship the MPL, pffft and Eigen licence texts.
3. **Key-lock for v2:** Rubber Band R3 (GPL, fine in private v2) and Bungee behind a `PipelineStage`-style trait with a runtime switch. Study `Stretcher`/`Engine::from_env` in `src/lib.rs`, `TimestretechStage::arm_start` (start pad/trim), and `rubberband_sys.rs`/`REALTIME_R3_OPTIONS`. Keep this code out of `release.ps1` and the public repo.
4. **Permissive alternatives where GPL blocks v1:** Bungee (MPL-2.0, above); Signalsmith Stretch (MIT, header-only C++, https://github.com/Signalsmith-Audio/signalsmith-stretch; FreeDJ only names it as an untried fallback, so no data from this repo); `rubato` (MIT) for plain resampling. Rubber Band R2 is still GPL (R2 and R3 are one library, same licence). SoundTouch is LGPL-2.1 (weakest in quality: author opinion, unverified). Note Signalsmith's own README says stretching sounds best between 0.75x and 1.5x, which covers DJ pitch-fader ranges. Verify each licence against its upstream before adopting.
5. **Offline beat normalisation (b):** model on `crates/app/examples/stretch_ab.rs`; add a tail flush, start-latency compensation, and per-block `set_speed(ratio_from_warp_map)`. Use Bungee's native grain API if the warp map jumps or is non-monotonic.
6. **CPU plan for the Yoga:** copy the idea of the `perf` test (normalise against an FFT calibration, assert an RTF ceiling). Measure R3 and Bungee at 0.92x, 1.08x and 0.5x with two decks, stems on and off. FreeDJ's numbers are x86 desktop and Pi, not low-spec Windows.
7. **Rekordbox import (V2-019):** depend on upstream `rekordcrate` from crates.io (0.3.0, Jan 2025, still the latest release) or, if 3-band waveforms or `exportExt.pdb` are needed, on a pinned git commit of upstream `main` (346+ commits ahead of 0.3.0; MPL-2.0; no release yet). **CORRECTED:** on `main` many `pdb` row fields are still private (Track `tempo`, `sample_rate`, `bitrate`, and Album/Genre/Key/Label fields), so FreeDJ's public-field patch is still needed; if not, carry FreeDJ's tiny public-field patch (sed in `VENDOR.md`; MPL-2.0 so publish the modified file) or upstream it. Use `anlz::Content::{BeatGrid, CueList, ExtendedCueList, SongStructure}`, `pdb::Row::{Track, Artist, Album, Key, Color, PlaylistTreeNode, PlaylistEntry}` and `xml::Document`. Use `crates/rekordbox/src/lib.rs` only to study how IDs resolve and playlist trees are built.
8. **Gaps for V2-019:** Traktor NML, Serato and rekordbox 6/7 `master.db` are not in this repo or in rekordcrate; they need separate work (see 3.5).
9. **Fixtures:** rekordcrate's `data/complete_export/demo_tracks` is the only real ANLZ sample with `.EXT`/`.2EX`; for phrase tests we need a rekordbox 6/7-analysed file of our own.

## 5. Sources

Base: https://github.com/audiodestrukt/freedj-3000 (default branch HEAD at review time, read via `gh api`).
- Workspace: `Cargo.toml` (licence, `[patch.crates-io]`), `README.md`, `CHANGELOG.md`, `PLAN.md`, `AUDIO_ENGINE.md`
- Time-stretch: `crates/timestretch/Cargo.toml`, `build.rs`, `src/lib.rs`, `src/wsola.rs`, `src/rubberband_sys.rs`, `src/bungee_sys.rs`, `csrc/bungee_shim.cpp`; `crates/app/examples/stretch_ab.rs`; `crates/app/src/audio.rs` (lines ~848-1114); `crates/app/src/stems.rs` (listed, not read)
- Licences: `third_party/bungee/LICENSE`, `third_party/bungee/VENDORED.md`; `third_party/rubberband/README.md`, `COPYING`; `third_party/rekordcrate/COPYING`, `Cargo.toml`, `VENDOR.md`
- Docs and benchmarks: `docs/BENCHMARKS.md`, `PERFORMANCE.md`, `docs/PERFORMANCE.md`, `docs/reference/pi-zero-2-feasibility.md`, `docs/reference/raspberry-pi.md`, `docs/design/varispeed-engine.md`, `docs/design/stems-overcue.md`, `docs/WORKSTREAMS.md` (rekordbox ANLZ plan, ~line 454)
- Rekordbox: `crates/rekordbox/Cargo.toml`, `crates/rekordbox/src/lib.rs`, `crates/app/examples/analysis_vs_rekordbox.rs`; `third_party/rekordcrate/src/{anlz,xml,lib}.rs`, `src/pdb/mod.rs`, `README.md`, `tests/`, `data/`
- Upstream checks: https://github.com/Holzhaus/rekordcrate (MPL-2.0, last push 2026-11-02, latest tag v0.3.0); https://github.com/kupix/bungee (MPL-2.0); Rubber Band licensing: https://breakfastquay.com/rubberband/
- Format reference cited by rekordcrate: https://djl-analysis.deepsymmetry.org/rekordbox-export-analysis/exports.html

Not verified (original list, updated): any figure marked "estimate"; Rubber Band latency in frames (only the "~100 ms" prose; official docs give no figure); Bungee latency (the 186 ms is an unmeasured estimate in FreeDJ's own doc; upstream gives no figure); any Windows laptop behaviour (nothing in the repo). Settled in the validation pass: upstream `main` still has many private PDB fields.

## Validation pass (2026-11-13)

Checked from primary sources only (GitHub API, repo files, crates.io, docs.rs, official docs). Confidence: H = seen in a primary source; M = inferred from primary sources; L = not seen.

| Claim (original wording kept) | Verdict | Source URL | Note |
|---|---|---|---|
| "Repo: audiodestrukt/freedj-3000 ... Rust DJ player" exists | confirmed (H) | https://github.com/audiodestrukt/freedj-3000 | Real. Described as "open-hardware DJ deck", a clean-room XDJ-1000MK2 in Rust. Created 2026-03-23, pushed 2026-11-13, not archived, 441 commits, 44 stars. |
| "workspace licence GPL-2.0-or-later" | confirmed with a note (H) | https://raw.githubusercontent.com/audiodestrukt/freedj-3000/main/Cargo.toml | Cargo.toml and README say GPL-2.0-or-later. No LICENSE or COPYING file at repo root, and GitHub lists no licence. Weak legal footing; fine for ideas, check before copying. |
| "crate names are `opendeck-*`, README calls it freedj" | confirmed (H) | https://raw.githubusercontent.com/audiodestrukt/freedj-3000/main/Cargo.toml | Workspace has 18 crates incl. `timestretch`, `rekordbox`, `stems`. App is also "OpenDeck DJ" on the App Store. |
| Bungee "MPL-2.0, upstream kupix/bungee, commit 052451e, 2026-09-27" | confirmed (H) | https://api.github.com/repos/kupix/bungee/commits/052451e | Commit exists; authored 2025-10-16, committed 2026-09-27. Repo pushed 2026-10-30, active, not archived. |
| "Bungee Basic" meaning | corrected (clarified) (H) | https://raw.githubusercontent.com/kupix/bungee/main/bungee/Bungee.h | Basic = the open-source MPL-2.0 edition in the repo. Pro = a separate commercial edition: proprietary algorithms, SIMD/NEON optimisations, Web Audio build, support; "at least as fast". Not needed for us. |
| Bungee "native reverse and zero speed" | confirmed with a limit (H) | https://github.com/kupix/bungee | Granular API supports reverse, zero, negative speed. The `Stream` and `Push` adapters are forward-only. |
| "A 231-line shim turns Bungee's pull/granular API into a push API" | corrected (H) | https://raw.githubusercontent.com/kupix/bungee/main/bungee/Push.h | Upstream now ships an optional forward-only `Push::InputBuffer` adapter. FreeDJ's shim may still be needed for reverse/jumps; check Push.h before writing our own. |
| Bungee latency "about 186 ms" | still unverified (L) | https://raw.githubusercontent.com/audiodestrukt/freedj-3000/main/docs/design/stems-overcue.md | Source found: FreeDJ's stems doc states it with no measurement and says it still needs measuring. Upstream gives no figure; latency depends on grain size (about 100 grains/s) and the `log2SynthesisHopAdjust` setting (-1 lowers latency, may cost quality). 186 ms is about 8192 frames at 44.1 kHz (M, our arithmetic, not stated anywhere). Measure it. |
| Rubber Band "GPL-2.0-or-later, or commercial" | confirmed (H) | https://raw.githubusercontent.com/breakfastquay/rubberband/default/README.md | GPL v2 or later, or commercial licence from Breakfast Quay. Copyright 2007-2024. App Store needs a commercial licence. |
| Rubber Band version / state (not in report) | added (H) | https://breakfastquay.com/rubberband/ | Latest v4.0.0, 25 Oct 2024. Last repo push 2025-03-03. Not archived; slow cadence. |
| "R3 Finer, R2 Faster" | confirmed (H) | https://breakfastquay.com/rubberband/code-doc/classRubberBand_1_1RubberBandStretcher.html | R3 introduced in v3.0; R2 is the default engine for the CLI; R3 gives better quality for most material at much higher CPU. Both are in the same library and same licence. Unknown options are silently ignored, so check `getEngineVersion()`. |
| Rubber Band R3 latency "~100 ms" | still unverified (L) | https://breakfastquay.com/rubberband/code-doc/classRubberBand_1_1RubberBandStretcher.html | Official docs give no figure. Docs say `getLatency()` is deprecated (use `getStartDelay()` + `getPreferredStartPad()`). FreeDJ's `get_latency` wording in the report is the old name. Measure. |
| "Rubber Band is GPL or paid, so later only" (v2 only) | changed by new decision | https://raw.githubusercontent.com/breakfastquay/rubberband/default/README.md | GPL is now accepted in private builds, so R3 (best quality) can be used now in private builds. Still not for the public repo or `release.ps1`. |
| FreeDJ PLAN.md calls system librubberband "LGPL 2.1+" is wrong | confirmed (H) | https://raw.githubusercontent.com/breakfastquay/rubberband/default/README.md | Rubber Band is GPL, not LGPL. (The PLAN.md line itself was not re-read; the licence fact is confirmed.) |
| Signalsmith Stretch "MIT, header-only C++" | confirmed (H) | https://github.com/Signalsmith-Audio/signalsmith-stretch | MIT, C++11 header-only, bundled DSP library also MIT. Tags 1.0.0 to 1.4.0 (no GitHub releases). Pushed 2026-10-22, not archived. Rust wrapper `signalsmith-stretch` crate 0.1.3 (MIT, Sep 2025, third-party repo colinmarc/signalsmith-stretch-rs). Best quality range 0.75x to 1.5x (author). Mostly tested with Clang; MSVC not confirmed (L). |
| Signalsmith latency (not in report) | added (M) | https://raw.githubusercontent.com/Signalsmith-Audio/signalsmith-stretch/main/signalsmith-stretch.h | Default preset: 120 ms block, 30 ms interval; "cheaper" preset 100 ms / 40 ms. Latency is reported as `inputLatency()` + `outputLatency()` in samples; ms not stated by the author. Likely about half a block each way (inference). Measure. |
| FreeDJ does not implement Signalsmith | not re-checked (L) | https://github.com/audiodestrukt/freedj-3000 | Not independently re-read. |
| rekordcrate "MPL-2.0" | confirmed (H) | https://crates.io/api/v1/crates/rekordcrate | MPL-2.0 on every version. Author Holzhaus; repo https://github.com/Holzhaus/rekordcrate. |
| rekordcrate "v0.3.0", tags v0.1.0..v0.3.0, last push 2026-11-02 | corrected (H) | https://crates.io/api/v1/crates/rekordcrate | 0.3.0 (2025-01-23) is the latest release. Last push per API is 2026-11-02; latest commits seen 2026-10-24. `main` is 346 commits ahead of 0.3.0 and unreleased. README says "still under heavy development", breaking changes possible. |
| rekordcrate reads export.pdb | confirmed (H) | https://raw.githubusercontent.com/Holzhaus/rekordcrate/main/src/pdb/mod.rs | Tables: tracks, genres, artists, albums, labels, keys, colours, playlist tree, playlist entries, history, artwork, columns, menu. `exportExt.pdb` is parsed on `main` only (not 0.3.0). |
| ANLZ sections: beat grid, cue lists, waveforms, PSSI | confirmed (H) | https://docs.rs/rekordcrate/0.3.0/rekordcrate/anlz/enum.Content.html | 0.3.0 has: BeatGrid, CueList, ExtendedCueList, Path, VBR, WaveformPreview, TinyWaveformPreview, WaveformDetail, WaveformColorPreview, WaveformColorDetail, SongStructure, Unknown. |
| "WaveformColorDetail (3-band data)" | corrected (H) | https://raw.githubusercontent.com/Holzhaus/rekordcrate/v0.3.0/src/anlz.rs | 0.3.0 stops at PWV5 (colour). 3-band PWV6/PWV7/PWVC (`.2EX`) are only on `main` (changelog "Unreleased"). |
| Cue colours and comments | confirmed (H) | https://raw.githubusercontent.com/Holzhaus/rekordcrate/v0.3.0/src/anlz.rs | `ExtendedCue`: colour index (memory cues), hot-cue colour index (0x00 to 0x3e, about 63 entries) and an RGB value, UTF-16BE comment. Plain `Cue` has no colour. On `main`, PR #278 (open) relaxes parsing of cues without a colour block. |
| PSSI phrases and encrypted PSSI (rekordbox 6+) | confirmed (H) | https://raw.githubusercontent.com/Holzhaus/rekordcrate/v0.3.0/src/anlz.rs | XOR de/encryption is implemented in 0.3.0 (issue #13 closed as completed). Detection is heuristic: the code tries the mood field with a key from a fixed table plus phrase count and treats the section as encrypted if it parses. No other newer obfuscation is mentioned. Real-file test still needed. |
| Write support | corrected (clarified) (H) | https://raw.githubusercontent.com/Holzhaus/rekordcrate/main/CHANGELOG.md | ANLZ and PDB structs mostly derive both read and write (binrw), PSSI re-encrypts on write, PDB table serialisation since 0.2.1, XML has serde. Header size fields are not recalculated on write, so it is not a safe full exporter. Settings files read-only parsers plus roundtrip tests. |
| XML support | confirmed (H) | https://docs.rs/rekordcrate/0.3.0/rekordcrate/ | `xml` module (rekordbox XML for playlists) added in 0.3.0. Fixture-tested; real-library behaviour not verified (L). |
| Reads rekordbox 6/7 desktop `master.db` | confirmed: no (H) | https://github.com/Holzhaus/rekordcrate/issues/141 | Not supported; issue #141 open, unanswered. |
| Device Library Plus (`exportLibrary.db`, SQLCipher) | added gap (H) | https://github.com/Holzhaus/rekordcrate/pull/269 | Not in 0.3.0. PR #269 open (read-only, feature-gated, bundled SQLCipher with default key). Issue #172 open. |
| `master.db` route via pyrekordbox | confirmed (H) | https://pyrekordbox.readthedocs.io/en/latest/ | MIT; reads `master.db`, ANLZ; tested with rekordbox 5.8.6, 6.7.7, 7.0.9. Python, not Rust. Key legality not assessed here (out of scope). |
| "FreeDJ vendors rekordcrate 0.3.0 with minimal edits (pub fields, warnings)" | confirmed (H) | https://raw.githubusercontent.com/audiodestrukt/freedj-3000/main/third_party/rekordcrate/VENDOR.md | Matches. |
| "Check whether upstream main exposes pdb row fields" | settled: not fully (H) | https://raw.githubusercontent.com/Holzhaus/rekordcrate/main/src/pdb/mod.rs | On `main` only some fields are public (Track id/rating/artist_id/offsets; PlaylistEntry, PlaylistTreeNode mostly). Track tempo, sample rate, bitrate and Album/Genre/Key/Label fields are private. Patch still needed. |
| SoundTouch "LGPL-2.1" | confirmed (H) | https://codeberg.org/soundtouch/soundtouch | LGPL v2.1, commercial option; latest stable 2.4.1. "Weakest quality" is opinion, unverified. |
| `rubato` "MIT" | corrected (H) | https://crates.io/api/v1/crates/rubato | MIT OR Apache-2.0, version 5.1.0, updated 2026-11-12. |
| Pi / x86 CPU figures, RTF numbers, 55 ms WSOLA latency | still unverified (L) | n/a | Author's own numbers; we did not run or read the benchmark files. Settle by running `stretch_ab`-style tests on the Yoga. |
| FreeDJ internals (line counts, enum names, block size 512, stems design) | still unverified in this pass (L) | n/a | Not re-read; scope here was external claims. Spot-checked only: Cargo.toml, VENDOR.md, stems-overcue.md, rubberband README. |

### What the validation changes
- Licence rule change (GPL OK in private builds): Rubber Band R2/R3 and FreeDJ's GPL glue are usable in private builds now. Recommendation 3 ("R3 in v2 only") becomes "R3 can be the private default; Bungee stays the only choice for anything public".
- rekordcrate: 3-band waveforms are not in the crates.io release. Use a pinned `main` commit if needed.
- Rekordbox 7 / newer hardware exports may use `exportLibrary.db`, which rekordcrate 0.3.0 cannot read.
- Latency figures for Bungee and R3 are unmeasured: plan a measuring step before any design relies on them.
- Bungee upstream now has its own push adapter (forward-only): look at it before writing the shim.
