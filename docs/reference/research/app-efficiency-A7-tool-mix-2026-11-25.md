# A7: is this the right mix of tools? (DEV4, 25 Nov 2026; reading and measuring only)
Numbers are from the mini PC and the build logs of tonight (int.48 work). No rewrite is proposed.

## 1. The screen: is egui immediate mode the right way to drive it?
Facts: the app is ONE binary crate of 131,342 lines in 134 files; the screen code (ui_*.rs, wave.rs, stripe.rs, app.rs) is about 29,750 lines; the audio and engine side (engine, audio, rt, loopdeck, looprec, mixer, workpool) about 16,560. The old load was the screen alone: 15.8 % of a core and 6 % of the GPU for an unchanged window, and it was the repaint policy, not the toolkit: with the policy changed (HV-214 step 1) the same toolkit idles at 3.4 % (not in front). So **the toolkit is not the cause**; what remains is the cost of each frame that does happen, about 1.8 ms of UI-thread CPU, from rebuilding every shape of the frame (egui has no retained layers or partial redraw).

| Option | What it would save | What it would cost | Risk to function | Verdict |
|---|---|---|---|---|
| egui as it is + repaint rate (step 1) + repaint on change and cached waveform shapes (step 2) | idle to well under 1 % in front once step 2 stops the 30 fps frames; most of the stopped-deck drawing | step 2, about M | stale pixels if a cache key is missed | **do first; measure before anything else** |
| egui for panels, a separate wgpu pass for the waveforms (prepared textures scrolled by offset, `egui_wgpu` callback) | the biggest remaining per-frame block while decks play (thousands of columns per deck per frame; not measured separately) | M to L; a shader for the HV-070 brightness look; tiling for long tracks | the playhead look; GPU driver differences (DX12 only on the Yoga) | only if, after step 2, a 4-deck playing run still shows the waveforms as the largest frame share: measure then (frameprof marks per panel; not done yet) |
| Retained-mode toolkit (Slint, Iced, Qt, a web view) | partial redraw and layers for free | a rewrite of about 30,000 lines of screen code, every panel keyed to egui, the X1 mirror; weeks | everything on the screen | **not justified by any measured gain**: the measured waste was policy, now fixed |
| The engine in another language | none measured: the audio side is cheap (no audio thread shows time with no song; 0 allocations) | a rewrite | audio safety | **no** |

## 2. Build and suite time, by cause (from the logs of tonight)
- A change to any file recompiles the whole 131k-line crate: 1 m 25 s (a build) to 2 m 20 s (the build after an app.rs edit) on the mini PC with dependencies built. A fresh target built all dependencies and the crate in under 3 minutes, so the dependencies are NOT the cost: the app crate is. There is no `[profile.release]` tuning in `Cargo.toml` (defaults: 16 code units, no LTO).
- The full suite: 13.4 min for 1238 tests = a test compile (the crate again, because tests compile separately: about 2 to 3 min) plus 10.4 min of execution (`finished in 624.71 s`). Execution dominates (about 78 %). Tests that call `rt.process` or the engine take `STALL_LOCK` (13 uses in `engine.rs`, `rt.rs`, `workpool.rs`) and run one at a time: the likely long pole, but **per-test timings do not exist** (libtest does not print them on stable): this needs one run with per-test times; not done (no installs tonight).
- Toolchain: Rust 1.99.1 on the `x86_64-pc-windows-gnu` target (MinGW linker). Cheaper tooling, each unmeasured and each only a candidate: `cargo nextest` (not installed; separate processes with per-test times, so the STALL_LOCK tests stop blocking each other: M, and the lock must keep its meaning inside one process); a faster linker (lld) for the link step of the 1.5 to 2 minute build (the link share is not measured); splitting the crate into a screen crate and an engine crate so an engine-only change does not recompile the screen (L; gain not measured); `sccache` would not help one big crate.
- The fast subset (per change) already cuts the per-commit cost; its guard filters need the `--` fix (a runner problem seen tonight).

## 3. What to measure next, in order
1. After step 2: a 4-deck playing run with per-panel frame marks, to see whether the waveforms are the largest block (this decides the wgpu pass).
2. One suite run with per-test times, to learn which 20 tests take most of the 10.4 minutes.
3. The link time of the build alone (a `cargo build --timings` run).
