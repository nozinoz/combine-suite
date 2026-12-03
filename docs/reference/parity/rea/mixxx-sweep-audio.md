# Mixxx vs Harvesta: audio subsystems sweep (15 Nov 2026)

Best-of-breed sweep, audio side. Mixxx source: shallow clone at `C:\Claude\ArtCraft\vendor-src\mixxx` (2.7-alpha, dc4bf99), read only, nothing built or run. Harvesta: `app/src` on branch v0.5.

**Licence facts.** These are facts only. Licensing is for the user and counsel.
- Mixxx's own files under `src/` have no per-file licence header (0 SPDX lines). They fall under the top-level `LICENSE`: GPL-2.0-or-later ("version 2 ... or (at your option) any later version").
- The bundled libraries carry their own headers:
  - `lib/qm-dsp/*` (Queen Mary): GPL-2.0-or-later.
  - `lib/replaygain` (ReplayGain 1): LGPL-2.1-or-later.
  - `lib/fidlib`: LGPL-2.1.
  - `lib/reverb` (Tim Goetze, CAPS): GPL, v2 or later.
- Rubber Band, SoundTouch, libebur128, libKeyFinder, libmad and FFmpeg are external dependencies. They are not in the clone, so their licences are not verified here.
  - libKeyFinder is fetched at build time from `mixxxdj/libkeyfinder` 2.2.8 (`CMakeLists.txt` lines 3510-3609).
  - Whether the Mixxx agreement covers these external libraries is a question for the contract owner.

**Ranking rule.** The goal is Traktor Pro 4 parity, so for analysis subsystems the main metric is **agreement with Traktor's own result** on the user's 216-track Traktor collection (`HARVESTA_AUDIO`, see `reference/parity/grid-sync-verify.md`). Quality against ground truth comes second.

---

## S5 Beat, tempo and grid detection

**Mixxx**
- `src/analyzer/plugins/analyzerqueenmarybeats.cpp`, `AnalyzerQueenMaryBeats::initialize/finalize`.
  - The onset detection function is QM `DetectionFunction`, complex spectral difference (`DF_COMPLEXSD`). It uses an 11.61 ms step (512 frames at 44.1 kHz) and a 1024-sample window. Adaptive whitening is off.
  - The tempo is QM `TempoTrackV2::calculateBeatPeriod`: comb-filtered autocorrelation with a Rayleigh tempo prior, then a Viterbi path over the beat period, so the tempo can vary.
  - The beats are placed by `TempoTrackV2::calculateBeats`, a dynamic-programming beat tracker (Davies and Plumbley / Ellis style).
  - Each beat is placed half a step after its ODF bin.
  - Source: `lib/qm-dsp/dsp/tempotracking/TempoTrackV2.cpp`, `dsp/onsets/DetectionFunction.cpp`.
- `src/track/beatutils.cpp`: post-processing to a grid.
  - `BeatUtils::retrieveConstRegions` splits the beats into constant-tempo regions: at most 25 ms phase error per beat and 100 ms summed, one outlier allowed, at least 16 beats per region.
  - `makeConstBpm` takes the longest region and extends it over the regions that agree. Its precision is about 25 ms divided by the number of beats.
  - `roundBpmWithinRange` and `trySnap` snap the tempo to whole or half BPM when the snap still fits.
  - `adjustPhase` moves the first beat to the phase that fits best.
  - Result: a constant grid (`Beats::fromConstTempo`) or, with "fixed tempo" off, a beat map.
- Alternative: `analyzersoundtouchbeats.cpp` uses SoundTouch's BPMDetect. It gives a tempo only, no phase, and is weaker.
- Mixxx has no downbeat or bar detection.

**Harvesta**
- `track.rs::detect` finds a rough tempo: a 5-lag comb autocorrelation of the onset envelope (512-frame hop), in 0.05 BPM steps. Automatic range then picks the octave with a log-normal prior at 125 BPM.
- `autogrid.rs` then fits the grid:
  - `onset_function`: a 0.7 ms (32-frame) onset function, log rise of the 250-1500 Hz band plus the rise of the band above 1.5 kHz. Kicks are told from hats with the band below 150 Hz.
  - `comb` sweeps the tempo by ±0.4 BPM. `kick_score` resolves half-beat ambiguity.
  - `refine` fits a least-squares line through every beat. `GRID_BIAS_S` is 1.6 ms.
- Measured against Traktor (grid-sync-verify.md, bpm-automatic.md):
  - 207 of 216 tracks within 2 % of Traktor's tempo, and 206 within 0.01 BPM.
  - First beat within 5 ms of Traktor's marker on 91 % of tracks; median absolute error 0.6 ms.
- Constant tempo only. There is no automatic detection of drifting tempo.

**View.** On phase, Harvesta is clearly better.
- QM's 11.6 ms step limits the beat position to about ±6 ms before `adjustPhase`. Mixxx places the beat at the peak of the complex-difference ODF, which lags the attack in the same way as Harvesta's old low-band function, which was 55 ms late.
- Harvesta's 0.7 ms function, fitted to Traktor, will win on Traktor agreement.

On tempo, QM may win where Harvesta fails.
- The Viterbi period tracker with a prior is more robust on sparse intros, breakbeats and swung or syncopated material, which are exactly the 9 of 216 tracks where Harvesta's autocorrelation misses.
- `retrieveConstRegions` is a ready-made detector of tempo drift, for live-drummed or vinyl rips. Harvesta has nothing equivalent; tempo zones are only set by hand.

**Bench-off**
- Contenders:
  - **A**: Harvesta as it is.
  - **B**: QM `TempoTrackV2` as the rough-tempo stage, feeding `autogrid::fit_grid`, which keeps Harvesta's phase.
  - **C**: full Mixxx (QM plus `makeConstBpm` plus `adjustPhase`) as a control.
- Test set:
  - the 216 Traktor tracks;
  - the 9 current misses listed separately;
  - 20 synthetic drift tracks (`autogrid::test_kicks` with ramp at 0.5-3 %).
- Metrics:
  - tempo within 2 % and within 0.01 BPM of Traktor;
  - octave errors;
  - first-beat error against Traktor's marker (median and within 5 ms);
  - for C, drift-region detection rate on the synthetic set;
  - analysis time per track on the Yoga.
- Pass margins:
  - **B** must recover at least 3 of the 9 misses with **zero** new misses on the other 207, keep first-beat within 5 ms at 91 % or better, and add at most 30 % analysis time.
  - **C**'s drift detector is a separate pass/fail: at least 90 % of the synthetic drifts flagged and at most 2 % false flags on the 216.
- Port estimate:
  - FFI bench harness: 1-2 days. qm-dsp is plain C++ with no external dependencies.
  - Rust port of DetectionFunction, TempoTrackV2 and the needed maths, about 1.5k lines: 4-5 days.
  - `retrieveConstRegions` / `makeConstBpm`: 1 day.
- **Verdict: bench-off candidate**, for the rough tempo and drift regions only. The Harvesta phase fit stays either way.

## S6 Key detection

**Mixxx** (`src/analyzer/analyzerkey.cpp` picks the plugin)
- **QM key** (`analyzer/plugins/analyzerqueenmarykey.cpp`, `lib/qm-dsp/dsp/keydetection/GetKeyMode.cpp`, `dsp/chromagram/Chromagram.cpp`, `ConstantQ.cpp`):
  - The audio is decimated by 8 and analysed with a constant-Q transform at 36 bins per octave, tuned to 440 Hz.
  - Each frame's 36-bin chroma is correlated with 36-bin major and minor profiles (`krumCorr`).
  - The key is median-filtered over time (`m_medianFilterBuffer`), which gives key changes over time.
  - Mixxx stores the key changes and reports the dominant key.
- **KeyFinder** (`analyzer/plugins/analyzerkeyfinder.cpp`, external libKeyFinder 2.2.8; needs FFTW):
  - libKeyFinder is Shaath's KeyFinder: a spectral-kernel chromagram over 6 octaves with tuning and tone-profile correlation.
  - It is widely regarded as the strongest free key detector for dance music.
  - It is the Mixxx default in recent versions.

**Harvesta** (`track.rs::detect_key`)
- 60 Hann frames of 8192 samples, spread over the track. That is only about 11 s of audio in total.
- Goertzel filters on MIDI notes 36-95, one per semitone, without tuning estimation or harmonic suppression.
- The summed chroma is correlated with Krumhansl-Kessler profiles; one key comes out.
- There is no Traktor agreement figure yet.
- At 8192 samples the bins are 5.4 Hz wide against 3.9 Hz semitone spacing at C2, so the bass notes that carry the key in house and techno leak into their neighbours.
- `MUSICAL_KEY` from the Traktor NML is already imported (`collection.rs`), so a reference exists.

**View.** Harvesta's detector is the weakest component in this sweep.
- Sparse sampling, no tuning, low-note leakage, and Krumhansl profiles, which are known to do poorly on EDM.
- Both QM (36-bin CQT with tuning) and KeyFinder should beat it clearly.
- The likely ranking is KeyFinder ≥ QM > Harvesta.
- Traktor's own analyser is a separate candidate: there is no decompile result for it yet.

**Bench-off**
- Contenders:
  - **A**: Harvesta.
  - **A2**: Harvesta improved in-house. Every 2nd frame of the track, a 16384-sample window below 260 Hz, tuning estimate, EDM or Temperley profiles. About 1 day of work, so the in-house option gets a fair chance.
  - **B**: QM `GetKeyMode` through FFI.
  - **C**: libKeyFinder through FFI. This needs the library source and FFTW, so it goes on the pipeline until those are available locally. No downloads were made in this sweep.
- Test set:
  - the 216 tracks with Traktor's `MUSICAL_KEY`;
  - 24 synthetic chord-progression files, one per key, as a sanity check.
- Metrics:
  - exact agreement with Traktor;
  - the MIREX weighted score against Traktor (same key 1, perfect fifth 0.5, relative 0.3, parallel 0.2);
  - time per track.
- Pass margin: the winner must beat the next contender by at least **5 points of exact agreement** and must not be lower on the MIREX weighted score. A tie goes in-house (A2).
- Port estimate:
  - QM chromagram, CQT, decimator and GetKeyMode in Rust, about 1.2k lines: 4 days. FFI bench: 1 day.
  - KeyFinder port, about 3k lines; rustfft replaces FFTW: 6-8 days.
- **Verdict: bench-off candidate, high priority.**

## S8 Loudness and auto-gain

**Mixxx**
- `src/analyzer/analyzerebur128.cpp`: libebur128 `EBUR128_MODE_I`, integrated (gated) loudness, gain = −18 LUFS minus loudness (`kReplayGain2ReferenceLUFS`). This is ReplayGain 2.
- `src/analyzer/analyzergain.cpp`: ReplayGain 1 (`lib/replaygain`, Robinson's equal-loudness filter, 95th percentile of 50 ms RMS).
- The gain is applied as a pre-gain ratio in `engine/enginepregain.cpp`.
- `effects/backends/builtin/autogaincontroleffect.cpp` is a live AGC effect, not a track gain.

**Harvesta** (`library::traktor_loudness`, `mixer::on_load` / `autogain_loaded`; reference/parity/autogain/hv016-autogain-2026-11-12.md)
- This is a model of Traktor's own analysis, fitted to 37 synthetic files measured in Traktor 4.4.1:
  - Traktor's measured frequency weighting;
  - 200 ms blocks;
  - a −70 dB gate;
  - the mean of the blocks at or above the 94th percentile;
  - gain −6.965 dB minus loudness.
- Results:
  - RMS error 0.21 dB on the synthetic files.
  - On 120 real tracks, the average error is 0.32 dB against Traktor's stored gain, and 96 % are within 0.6 dB.

**View.** Mixxx measures standards-correct loudness, not Traktor's gain. EBU R128 integrated loudness gates differently (relative −10 LU) and uses K-weighting. Harvesta's earlier K-weighted fit already lost to the current model: 1.50 dB against 0.32 dB.

- **Verdict: Harvesta already better.** No bench-off needed. To bring home: libebur128's **true-peak** measurement (4x oversampled) as an input to the Maximizer and Transparent limiters, which are estimated parts. That would be an in-house build, about 1 day.

## S3 Key lock and time-stretch

**Mixxx** (`src/engine/bufferscalers/`)
- `enginebufferscalerubberband.cpp` with `rubberbandwrapper.cpp`, `rubberbandworkerpool.cpp` and `rubberbandtask.cpp` drives Rubber Band in `OptionProcessRealTime`.
  - R2 by default.
  - R3 with `OptionEngineFiner` and `OptionChannelsTogether`; `OptionWindowShort` is an option.
  - With the multithreading preference, one worker thread per channel.
  - Start-up is handled with `getPreferredStartPad` and `getStartDelay`: Mixxx feeds silence padding and drops it from the output.
- `enginebufferscalest.cpp` drives SoundTouch (WSOLA, `SETTING_USE_QUICKSEEK`).
- `enginebufferscalelinear.cpp` is plain resampling, used when key lock is off.

**Harvesta** (`stretch.rs`)
- Signalsmith Stretch (MIT) through `third_party/signalsmith` and a C shim (`hv_stretch_*`), with a 90 ms block and a 22.5 ms hop.
- It **reads ahead** of the playhead so the output is exactly at the playhead, with zero latency correction.
- `prime` with history, then a cross-fade on jumps.
- Tested in `keylock_tests.rs`:
  - pitch within tolerance at ±8 %;
  - heard sound within 1 ms of the playhead;
  - no allocation on the audio thread;
  - no clicks entering or leaving key lock.

**View.** On sound quality Rubber Band R3 (Finer) is the reference among real-time stretchers. It handles transients and tonal material better than WSOLA (SoundTouch) and is usually equal to or better than Signalsmith at large ratios. At DJ ratios (±8 %) the gap to Signalsmith is small. R3 costs several times more CPU per deck, which matters on the Yoga, the minimum spec, with 4 decks and stems.

Harvesta's read-ahead alignment is better engineered than Mixxx's padding approach, and it must be kept whichever engine wins. SoundTouch is not a contender.

**Bench-off**
- Contenders:
  - **A**: Signalsmith at the current settings.
  - **A2**: Signalsmith with a longer block or split computation; tuning only.
  - **B**: Rubber Band R3 Finer, real-time, inside the same read-ahead wrapper.
  - **B2**: Rubber Band R2.
- Test set:
  - 12 excerpts of 30 s from the user's tracks, decoded read-only: kick-heavy techno, vocal house, piano, pads, breakbeat, sub bass;
  - ratios 0.92, 0.96, 1.04, 1.08, 1.16 and 0.5/1.5 as a stress test.
- Metrics:
  - transient smearing: onset rise time and pre-echo energy at the `autogrid::onset_function` peaks;
  - pitch error in cents (keylock_tests);
  - log-spectral distance to a reference made offline with Rubber Band R3 at its best settings;
  - **blind ABX/preference by the user** on the Yoga output;
  - CPU per deck on the Yoga in DJ power mode;
  - playhead alignment within 1 ms (the existing tests must pass).
- Pass margin: B must be preferred in **at least 70 %** of the blind trials at ±8 %, with at most **1.5x** A's CPU per deck. 4 decks with key lock plus stems must stay under the Yoga's xrun-free budget. Otherwise A or A2 stays.
- Port estimate: Rubber Band is an external C++ library, so it is FFI, not a port.
  - Bench harness: 2-3 days, once the library source is available locally; it is not in the clone.
  - Integration behind `Stretcher`: 3-4 days.
- **Verdict: bench-off candidate**, mainly a listening test. A CPU risk on the Yoga could kill it.

## S7 Sync, master clock and phase

**Mixxx** (`src/engine/sync/enginesync.cpp`, `synccontrol.cpp`, `internalclock.cpp`, `src/engine/controls/bpmcontrol.cpp`)
- Leader and follower model: `EngineSync::pickLeader`, soft or explicit leader, `findBpmMatchTarget`, `InternalClock`.
- Followers copy the tempo, with half or double matching through `SyncControl::determineBpmMultiplier`.
- The phase is held by a **proportional rate nudge**, `BpmControl::calcSyncAdjustment` (line 598 onward):
  - gain 0.7;
  - error threshold 0.01 beat;
  - 5 % cap;
  - 2 % per-step change cap;
  - a "train wreck" threshold at 0.2 beat;
  - a user tweak offset is kept when the user nudges.
- The phase therefore drifts and is pulled back, which is soft locking.

**Harvesta** (`engine.rs::sync_deck`, `follow_tempo`, `align_phase`, `lock_deck`, `update_master`; tests in `sync_real.rs`, `sync_tests.rs`)
- Traktor's model: Master Clock or master deck, Tempo Sync or Beat Sync, with the phase set exactly from the grid zone at the playhead.
- Measured on 24 real-audio pairs over 5 minutes with tempo steps, ramps, loops and jumps:
  - engine grid-phase gap **0.0000 ms** in every block;
  - kick residual median 0.13 ms, p95 0.50 ms.

**View.** Harvesta is exact and Traktor-faithful. Mixxx's controller is a workaround for floating-point position drift, and it adds audible phase wobble while it settles.

Ideas to check against Traktor, not to port:
- half and double tempo matching (`determineBpmMultiplier`), if Traktor does it;
- keeping the user's nudge offset while synced. Traktor's Beat Sync ignores the bend, which Harvesta already does.

- **Verdict: Harvesta already better.** Not a bench-off.

## S2 and S1: EQs, filters and effects (brief)

**Mixxx** (`src/effects/backends/builtin/`, `src/engine/filters/`)
- EQs:
  - Bessel4 and Bessel8 LV-mix (`bessel4lvmixeqeffect.cpp`, `lvmixeqbase.h`; phase-coherent band-split);
  - Linkwitz-Riley 8 (48 dB/oct);
  - Biquad full-kill;
  - 3-band biquad;
  - parametric and graphic EQs.
- Filters: Moog ladder 4 (`enginefiltermoogladder4.h`, Huovilainen non-linear model v2 with a tanh-style thermal voltage of 1.2) and biquad filters.
- Effects:
  - echo; reverb (`lib/reverb`, CAPS Plate/JVRev, GPL);
  - flanger, phaser, bitcrusher, autopan, tremolo, glitch;
  - compressor, distortion, loudness contour;
  - pitch shift (through Rubber Band).
- The filter designer is fidlib (LGPL-2.1).

**Harvesta** (`orig_dsp.rs`, `mixer.rs`, `fx.rs`)
- Decompiled from Traktor: Classic EQ, ZFilter, the dry/wet law and the Classic limiter.
- **Estimated**: P600, NUO, Xone, Z ISO and P800 (Linkwitz-Riley 24 dB/oct band-split), the Ladder filter (zero-delay 4-pole, `LADDER_RESONANCE` 2.9), the Xone SVF filter, and the Transparent and Maximizer limiters.
- `fx.rs` holds the full Traktor effect list.

**View.** No Mixxx EQ or effect is a Traktor model, so none can beat a decompile on parity.
- The only place Mixxx could help is as a better-sounding stand-in while an estimated part has no Traktor reference. Huovilainen's ladder is a reasonable reference for the Ladder filter's non-linearity.
- The Traktor effects agent's results take priority.

- **Verdict: not relevant**, beyond using the Moog ladder as an optional A/B reference for the estimated Ladder filter, about 1 day if wanted.

## S12 Audio decoding: MP3 start offset and gapless handling

**Mixxx**
- `src/sources/soundsourcemp3.cpp` (libmad):
  - It **always skips the first MP3 frame** on the assumption that it is the LAME/Xing info frame. Mixxx's own comment admits that files without that frame lose 1152 real samples, and that fixing it would invalidate stored cues.
  - The LAME encoder delay and padding are not applied.
  - A seek pre-rolls 29 frames (`mp3decoding.h`).
- `src/sources/soundsourceffmpeg.cpp`:
  - It uses the stream `start_time`. For AAC without a start time it falls back to 2112 samples (`kavStreamDecoderFrameDelayAAC`, Apple TN2258).
  - MP3 seek pre-roll is 9 frames.
- `soundsourcemediafoundation.cpp` is the Windows decoder, used for AAC.

**Harvesta** (`track.rs::decode_file`, `decode_file_on`, `decode_run`, `Timeline::{Gapless, Raw, Traktor}`; symphonia 0.6.1)
- Harvesta measured Traktor's timeline: Traktor = gapless decode shifted by 1105 + 1152 = 2257 samples on tagged MP3, with a median residual of 0.3 ms over 198 tracks.
- Untagged MP3 and FLAC get shift 0.
- Whole tracks are decoded into memory in parallel, so seek pre-roll does not apply.

**View.** Harvesta is better. It reproduces Traktor's timeline to under a millisecond, and Mixxx's timeline is neither gapless nor Traktor's.

Gap to check on Harvesta's side: **AAC/M4A**. The 216-track set has no M4A, so Traktor's AAC timeline was never measured. Check whether symphonia's isomp4 honours the edit list or `iTunSMPB`, and apply Mixxx's 2112-sample fallback rule if the measurement shows it. This is an in-house measurement, about 0.5 day plus a Traktor window.

- **Verdict: Harvesta already better.** Not a bench-off; one follow-up measurement.

---

## Summary

| Subsystem | Verdict | Port or bench cost |
|---|---|---|
| S5 beat/tempo/grid | Bench-off candidate (QM TempoTrackV2 rough tempo plus `retrieveConstRegions` drift); keep Harvesta's phase fit | bench 1-2 d, port 5-6 d |
| S6 key | **Bench-off candidate, top priority** (QM GetKeyMode; KeyFinder on the pipeline; in-house A2 as well) | bench 1 d, port 4 d (QM) / 6-8 d (KF) |
| S8 loudness/auto-gain | Harvesta already better (Traktor-fitted, 0.32 dB); bring home true-peak | – |
| S3 key lock | Bench-off candidate (Rubber Band R3 against Signalsmith; blind listening plus Yoga CPU) | bench 2-3 d, integrate 3-4 d |
| S7 sync | Harvesta already better (0.0000 ms engine gap) | – |
| S1/S2 EQ/filters/FX | Not relevant (Traktor decompile wins; Moog ladder only as an A/B reference) | – |
| S12 decoding | Harvesta already better (Traktor timeline to 0.3 ms); measure the AAC/M4A start offset | 0.5 d check |

Top three bench-off candidates:
1. S6 key (QM, KeyFinder);
2. S5 rough tempo and drift (QM TempoTrackV2, BeatUtils const regions);
3. S3 Rubber Band R3.
