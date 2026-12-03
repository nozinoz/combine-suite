# Stage 1a: determinism audit for V2-110 (re-mixable session)

Read-only audit of branch `stage1a` (rc.61). No code changed, nothing built. 16 Nov 2026.

## Verdict

**Proven:** `Engine::render`, driven directly, is bit-identical for the 6 golden sessions (`golden_tests.rs`): 3 repeats, pool on = off, dev = release. Conditions: fixed 512-frame blocks, synthetic audio, one machine (mini PC).

**Not proven:** other block sizes or callback partitions; the real path (UI, mirror, `Link`, rtrb, `RtEngine`); other machines; the ASIO thread; decoded files; the stem model; Pattern Player, Remix, Loop Recorder, 25 effects, stem mastering, Rubber Band.

The render path uses no time of day and no unseeded randomness. Replay can therefore be **bit-exact on the same build and machine**, under three conditions:

- commands are recorded where the audio thread applies them;
- replay uses the same callback frame counts;
- stem and analysis results are recorded, not made again.

## Findings

| # | Finding | Evidence | Golden? | Severity | Remedy |
|---|---|---|---|---|---|
| 1 | Commands apply at callback start only, with no time stamp. EQ, filter, gain and pan coefficients are set per block. Sync phase-lock trim is added per block. Key-lock feed (floor and carry) and Signalsmith calls follow the block | rt.rs:409-440; engine.rs:1503-1509, 1630-1733; stretch.rs:545-565 | Hidden (fixed 512) | Breaks bit-exactness if the partition differs | Record each callback's frames. Stamp commands with `RtEngine.frames`. Replay the same partition |
| 2 | Live stems are written by the HT-Demucs child while the deck plays and read with Relaxed atomics, so what is heard depends on its speed | livestems.rs:1-20; stemdeck.rs:148-223 | No | Breaks | Capture with finished stems only, or record the heard stem audio |
| 3 | Stem model: ORT rc.15, OpenVINO CPU then plain CPU, `ov-gpu` bench, intra threads. Output depends on CPU features | stems.rs:96-197 | No | Breaks across machines | Record the output: the 16-bit cache entry (`write_cache`, stems.rs:836) plus its hash. Never separate again on replay |
| 4 | Mirror lag: `Link::push` sends changes once per UI frame, so the callback that gets a command depends on UI timing | rt.rs:866 | No (goldens bypass Link) | Breaks if MIDI is re-fed through the UI. Timing only, ±1 frame | Capture (engine frame, Cmd) at `RtEngine::apply`. Keep MIDI for editing |
| 5 | Decode runs on up to 4 threads (by core count), warm-started 8 packets early. Equality is tested on sample files only. symphonia 0.6.1 | track.rs:676-761 | No | May break across machines or versions | Hash the decoded PCM at load |
| 6 | Analysis: rustfft picks AVX or SSE at run time. Waveform split depends on core count. Grid and auto gain feed sync, QUANT and gain | autogrid.rs:463; keydetect.rs:56; track.rs:969 | No | Breaks if re-analysed | Record grid, cues and gain as used |
| 7 | External audio (Input Aux, Live Input, Loop Recorder External), with drift skipping | engine.rs:1797-1858 | No | Not replayable | Record the consumed input samples |
| 8 | Globals read at creation: key-lock engine and its env, `PORT_RAMP`/`PORT_TAPE`, `HARVESTA_FX_*_TR`, DSP picks, EQ/filter/limiter type | stretch.rs:49-59; fx.rs:1057-1067; engine.rs:1637-1646 | Defaults only | Breaks if they differ | Settings and env snapshot |
| 9 | FX state persists: fixed-seed noise per instance, and `start()` keeps delay, reverb, rng and LFO state. Instances come from the UI (`Cmd::FxProc`) | fx.rs:1830, 3533, 1860-1870; rt.rs:518 | Yes (7 effects) | Harmless from session start. Breaks mid-session | Replay from start, or snapshot. Record installs as (kind, rate, frame) |
| 10 | Pool: one job per deck, summed afterwards in fixed order. `Instant` used for wait statistics only | engine.rs:1827-1880; workpool.rs:292-310 | Proven | Harmless (a worker panic diverges) | None |
| 11 | Nothing sets MXCSR. ASIO drivers may set FTZ/DAZ on their thread; workers keep the default | grep: no hits | No | May break (subnormals, reverb tails); live pool on ≠ off | Set MXCSR at callback entry, in workers and in the offline renderer |
| 12 | Build: C++ -O3/-O2 with no fast-math and no `-march`. Rust with no target-cpu. `powf`/`sin`/`exp` from the MinGW/msvcrt runtime | build.rs:6-28; .cargo/config.toml | Same exe | Same exe gives the same output. Another toolchain may differ in the last bit | Store the build id. Keep builds. Later: pure-Rust libm |
| 13 | A rate change rebuilds the FX and stem stretchers | engine.rs:1300-1316; fx.rs:3251 | No | Breaks if unrecorded | Record as an event |
| 14 | Harmless: callback `Instant` used for stats (audio.rs:2957); HashMap sorted on save (fx.rs:3899); ASIO `try_lock` on the control path (audio.rs:382); seeds in mixer.rs:644, stemdeck.rs:830/1105, looprec.rs:1261, transport.rs:1555 are test-only | as listed | n/a | Harmless | None |

## Record at gig time

1. The commands at `RtEngine::apply` as (engine frame, Cmd). Objects as recipes: track by PCM hash, FX by (kind, rate), loop by hash.
2. The frames of each callback, the channel count, rate changes and device gaps.
3. The sample rate and the output map.
4. File and PCM hashes, plus grid, cues and auto gain.
5. The stem cache entries and their hashes (no live stems).
6. External input samples.
7. A settings snapshot (Preferences, DSP picks, FX snapshots) and the `HARVESTA_*` env.
8. Build id (version, git hash, rustc, g++) and the CPU model.

## Golden additions for V2-110

- **Partition:** a session at 64, 256, 1024 and a varying sequence. Document the difference; prove that a recorded-partition replay is equal.
- **Link path:** the session through `Link`/`RtEngine`, recorded and replayed. Hashes must be equal.
- **Coverage:** Pattern Player, Remix, Loop Recorder (main mix), all 32 effects, stem mastering, Rubber Band.
- **Decode:** WAV, MP3, AAC, FLAC and NI stem fixtures on 1 and 4 threads. PCM hashes must be equal.
- **Cross-machine:** goldens on the Yoga and the Carbon.
- **FTZ on/off** (reverb tail), and **a rate change mid-session**.

## Open questions

1. Bit-exact, or within a tolerance (for example −120 dB)? A tolerance allows other machines and builds.
2. Must replay work on another machine or a later build?
3. Live stems in a captured gig: allowed, or are finished stems required?
4. Record at engine level, controller level, or both? Exact replay needs engine level.
5. After an edit: replay from the start, or keep state snapshots?
6. Should the gig use a fixed device buffer (ASIO 512)?
