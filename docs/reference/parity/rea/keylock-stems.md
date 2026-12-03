# Traktor Pro 4: key lock, time-stretch and stems (sweep S3, S4)

Source: static analysis of `C:\Program Files\Native Instruments\Traktor Pro 4\Traktor Pro 4.exe` (sha256 004adb3f...7333, image base 0x140000000), plus string reads of `Resources64\iZMLSSTDSP.dll`. Native Instruments, covered by the NI blanket agreement; zplane code inside the exe is a third party and is marked "unclear (zplane)". Done 2026-11-15 under a hard 21:50 deadline. Traktor was not run.

Method: same as `fx-algorithms.md`. A read-only copy of the saved Ghidra 12.1.4 project was decompiled headless (`-readOnly -noanalysis`). Classes were found from MSVC RTTI names and their vftables. Pseudo-code is our own words and structure, not decompiler output.

Confidence: **high** = read directly from code; **medium** = inferred from code shape; **low** = a guess. "Not traced" = not read in this pass.

## Class map (high, from RTTI)

| Class | vftable | Role |
|---|---|---|
| `TimeStretchingModule` | (bound via boost::function, string at 0x143184710) | NI per-deck time-stretch module; `staticInit` allocates |
| `ElastiqueProxy` / `Elastique3Proxy` | 0x143184750 (Elastique3Proxy) | NI wrapper over zplane |
| `ElastiqueProxyImpl<CElastiqueProV3DirectIf>` | RTTI 0x161bbbc80 | template that owns the zplane instance |
| `CElastiqueProV3DirectIf` / `CElastiqueProV3Direct` / `CElastiqueProCore` / `CElastiqueCoreBase` | 0x1610e1260 / 0x1610e1328 / 0x1610e1528 / 0x1610e1ff0 | zplane elastique Pro V3 (third party) |
| `CElastiqueEffV3Core`, `CElastiqueEffV3mobileCore`, `CElastiqueV3Direct(If)` | 0x1610e1c38, 0x1610e1a18, 0x1610e1f30 | zplane elastique Efficient V3 (lower CPU) |
| `PSOLASynthForElastiqueProV3::CPSOLASynthesis(If)` | 0x1610e1878 | zplane PSOLA synthesis (formant/pitch) |
| `NI::FX4::StemChain` | 0x143ff41d8 | per-stem FX send unit |
| `NI::DSP::StemComp` | 0x15ffa62f8 | per-stem gain/filter/mute |
| `NI::DSP::StemMasterChain` | 0x15ffa63c0 | sum of the four stems |
| `StemMixdownStream` | 0x143182f30 | stem file -> mixdown stream |
| `izotope::tdsp::module::iZMLSSTDSP::DemucsV4` | 0x143ff22f8 | TDSP module handle for the separator DLL |
| `StemSeparation::Job`, `StemSeparation::StemFileWriterImpl`, `StemSeparation::Analysis` | lambdas 0x143219250.. | offline separation job, .stem.mp4 writer |

## S4 Stems

### Separation: how the model is called (high for the interface, model internals not read)

Traktor does not talk to ONNX Runtime itself. It loads `Resources64\iZMLSSTDSP.dll` as an iZotope **TDSP module** (`izotope::tdsp::lib::iZMLSSTDSPDescriptor`, vftable 0x160f4b760; module class `izotope::tdsp::module::iZMLSSTDSP::DemucsV4`, vftable 0x143ff22f8). The DLL owns ONNX Runtime and the networks.

Loader, 0x140da1420 (high):
1. Create a generic TDSP module object (0x141c6ae90), install the `DemucsV4` descriptor carrying the **sample rate** (0x141c6b090).
2. Check it loaded (0x1406607b0). On failure throw "Cannot load stem separator module with sample rate of {}".
3. Write a default parameter set (table at 0x161d34bc0, applied by 0x141c6b980). If fewer were set than the table holds, throw "Failure when setting the default parameters for stem separator. Only {} out of {} parameters were set".

The `DemucsV4` vftable slot [3] (0x140da1580) formats the sample rate as decimal text and hands it to the module as a string field: the module is told its rate as text.

TDSP parameter names exposed by the DLL (strings, high; ordering in the DLL list):

| Parameter | Meaning (medium, from name) |
|---|---|
| Separation Strength | global mask/blend strength |
| Overlap % | overlap between analysis segments (chunking) |
| Phase-inversion Augmentation | Demucs "shift"-style test-time augmentation (run on x and -x, average) |
| Voice Gain, Bass Gain, Drums Gain, Other Gain | per-stem output gain inside the separator |
| Voice Sensitivity, Bass Sensitivity, Drums Sensitivity, Other Sensitivity | per-stem mask sensitivity |

Other DLL facts (strings, high): models `demucs4_htdemucs_cac.onnx` (one 4-source net) and `demucs4_htdemucs_ft_cac_{voice,drums,bass,other}.onnx` (fine-tuned one-stem nets: HT-Demucs-FT, "cac" = complex-as-channels spectrogram branch); ONNX tensor names `timeInput` / `timeOutput`; module family name `MusicRebalanceDemucs` (iZotope Music Rebalance lineage); a `ProcessingMemoryPool`; pdb path `DSP_Integrations_iZMLSSTDSP_main`. Stem order inside the separator is Voice, Bass, Drums, Other; the stem file order in Traktor is Drums, Bass, Other, Vocals (NI Stem format), so there is a remap. Which model set Traktor picks (single vs. four fine-tuned) is set by the default parameter table, **not traced** in value.

Chunking and overlap: the DLL does the segmenting itself, driven by "Overlap %". Traktor only streams audio in and reads stems out. The segment length lives in the DLL (HT-Demucs default is 7.8 s at 44.1 kHz) and was **not traced** in this pass.

### Offline job and file (high for structure)

- `Scheduler::executeStemSeparation(ContentEntryTrack&, bool volatile* cancel)` (lambdas 0x1431b7a98/0x1431b7ad0, used from 0x140839d90 "Source separating" progress UI and 0x140820d90). Progress callback `void(float)`, cancel callback `bool()`.
- `StemSeparation::Job::run(ContentEntryTrack&, function<void(float)> progress, function<bool()> cancel)` = 0x140c1e9a0.
- `StemSeparation::Analysis::findApproximateDownbeat(AudioStream&, optional<pair<float,float>>)` returns microseconds: the job finds a downbeat on the stems.
- `StemSeparation::StemFileWriterImpl::SinkWriterCallback` (vftable 0x143218d08): the writer is a Windows Media Foundation **SinkWriter**, so the cache file is an MP4 written by MF (AAC per the NI Stem format).
- Extension: `.stem.mp4` (0x1431729c0), set up by 0x14054cc30 as the default suffix for separated files.
- Cache location: Preferences page `StemFilesLocation`; settings keys `Stems.DefaultLoad.Stems`, feature flags `ENABLE_STEM_SEP_BATCH_PROCESSING`, `ENABLE_STEM_ANALYSIS`. The collection keeps a link from track to stem file (`ContentCollectionMgr::removeStemFileLinkForTrack`, `setTrackAssociatedStemFileIsReadable`, `stem_info_exists`).
- Stem metadata is read and written through `StemMetadataReader/Writer` and NML SAX wrappers (`NmlSax::StemMetadataReadWrapper`, 0x1431ba358).

### Stem master chain: the file's mastering DSP (high for shape)

`NI::DSP::StemMasterChain` (vftable 0x15ffa63c0, object 0x1100 bytes) holds two child DSPs at +0x80 and +0x340, each prepared with (sample rate, block size). `NI::DSP::StemComp` (vftable 0x15ffa62f8, object 0x2c0 bytes) is a stereo **compressor**. This matches the NI Stem format's `mastering_dsp` block (compressor + limiter applied to the sum of the four stems so the stem mix sounds like the stereo master).

StemComp process, 0x140f2e890 (medium; our pseudo-code):
```
prepare(sr, block):                     // 0x140f2d6f0
  n = max(1, round(sr * K / block))     // control-rate decimation; K at 0x143ff3508
  ramp_step[0..3] = 1 / (n * block)
per sample i:
  advance 4 parameter ramps (SIMD x4): cur = start + t*step*delta
  g_in  = ramp[0]                        // input gain
  l = g_in * L[i];  r = g_in * R[i]
  if sidechain_hp_on: l', r' = HP(l), HP(r) for detection only
  peak = max(|l'|, |r'|)
  lvl_db = (env > 2^K0) ? log2(env) * 6.0206 : floor   // dB from log2
  over = clamp((threshold - lvl_db) * ratio_term, 0, 1)
  env_gr = one-pole(over, attack if rising else release)
  gr = exp2(min(0, env_gr * K1))
  out_gain = gr * makeup + offset
  outL = out_gain * L[i]; outR = out_gain * R[i]
  meters: gain, gr, input peak, output peak
```
Porting: Harvesta only needs this if it plays NI `.stem.mp4` files and wants the "mastered" sum to match Traktor. Read `mastering_dsp` from the file and apply comp + limiter to the stem sum. Constants were not read in value.

Separation caller, 0x140c1c420 (high for these points): it builds the `DemucsV4` module through 0x140da1420 at the track's rate, and warns "Sample rates over 48 kHz are not supported by the encoder. Proceeding with downsampling!": tracks above 48 kHz are downsampled before the `.stem.mp4` is encoded. The default parameter table at 0x161d34bc0 is a `std::map<int,...>` filled at start-up (zero in the file). Its values were **not traced**.

### Stem deck controls (high for names, laws not traced)

Per-stem properties (mapping adapter 0x1407682c0, path `app.traktor.decks.%d.stems.%d.`): `volume`, `muted`, `filter_on`, `filter_value`, `fx_send`, `fx_send_on`, `color_id`. So each of the four stems has its own volume, mute, an on/off filter with one value (a DJ-style one-knob filter), and an on/off FX send with an amount. Mapping settings include `stem_select_hold`, `stem_reset_on_load`, `stems_mode_push_action`. Auto-on/off helpers (`StemAutoOnOffTurn`) turn the filter or FX on when the knob leaves centre/zero (medium, from the name).

`NI::FX4::StemChain` (vftable 0x143ff41d8) is an FX4 effect with id **0x69 (105)**. It wraps a `StemMasterChain` at +0x60. Its setParam (0x140df7590) passes parameter 0 as an on/off that clears all comp/limiter state when off; parameters 1 and 2 are clamped to [0x1431cf330, 0x143174e74] and handed to the compressor child. So StemChain is the **mastering chain as an effect slot**, not the per-stem send.

The audio-side laws for `volume`, `filter_value` and `fx_send` (curve, filter type, send tap point) were **not traced** before the deadline. Open question for the next pass: follow writers of these properties into the deck's stem mixer.

Porting notes (stems):
- Harvesta's HV-081 runs HT-Demucs itself. Traktor's facts worth copying: an "Overlap %" knob, phase-inversion averaging as an option (better quality at 2x cost), per-stem output gain and sensitivity, and a hard cap of 48 kHz for the encoded cache (downsample above).
- Cache: one `.stem.mp4` per track via the OS encoder, a user-set folder, and a link from the library row to the file. Harvesta can cache in its own format, but keep the "linked file, readable flag" model so a moved cache is detected.
- If Harvesta later plays NI stem files, apply the file's mastering comp + limiter on the stem sum (StemMasterChain) to match Traktor.

## S3 Key lock and time-stretch

### Engine creation (high for NI side; zplane meaning unclear (zplane))

`TimeStretchingModule::staticInit` (0x1406830d0) allocates one global 0x50-byte object (0x161cf4f40) that holds a mutex (first word 0x102 = MSVC mutex type). Every deck creates and destroys its stretcher under this one lock; 0x140683060 frees it at shutdown.

Per-deck (re)create, 0x14067a200 (high):
```
recreate_stretcher(deck):
  if !deck.built || deck.built_rate != deck.sample_rate
     || deck.proxy == null || deck.proxy.kind() != deck.kind:
    deck.built_rate = deck.sample_rate; deck.built = true
    lock(global)
    if deck.proxy: deck.refcount -= 1; delete deck.proxy
    if deck.kind == 0:
      p = new Elastique3Proxy
      zplane_create(&p.impl, channels = 2, rate = (float)deck.sample_rate,
                    mode = 1, min_combined_factor = 0.1)   // 0x1421f5e90, 0.1 at 0x1431793ac
    else: p = null                                           // other kind: no zplane instance
    deck.proxy = p; deck.refcount += 1
    unlock(global)
  else:
    deck.dirty = true
```
- Stereo, one instance per deck, rebuilt only when the sample rate changes.
- `mode = 1` and the 0.1 floor are arguments to zplane's create call. The 0.1 matches the clamp of the pitch factor below. What mode 1 selects inside zplane is **unclear (zplane)**. The exe also links the Efficient V3 cores (`CElastiqueEffV3Core`, `...mobileCore`); the Pro V3 interface is the one the proxy template is built on.

`Elastique3Proxy` (vftable 0x143184750) only forwards to the zplane interface object at +8. Proxy slot -> zplane vftable byte offset: [2]->0x70, [3]->0x68 (two args: a value from a pointer and an int), [4]->0x48, [5]->0x50, [6]->0x18, [7]->0x20, [8]->0x28, [9]->0x38, [10]->0x30, [11]->0x78. Matching these to zplane API names (process, frames-needed, set-factors, reset, flush, latency) is **unclear (zplane)** and was not attempted.

Shutdown per deck (0x140672260): signal the deck's worker event, wait while its job count > 0 (polls every 100 ms), then delete the proxy under the global lock. Time-stretch runs off the audio thread in a worker per deck (medium).

### Key lock law: pitch factor from speed (high)

0x1406747a0, called from 0x14067d240 once per block. Inputs: `speed` (tempo ratio, 1.0 = original), the deck's key factor `K` (+0x60; 1.0 = original key, transposition makes it 2^(st/12), medium), key-lock active flag (+0x90). Outputs: `pitch` (factor handed to the stretcher) and `combined` = `pitch * speed`, with a reverse flag (+0x38) when negative.

```
keylock_factors(speed, K, active, scratch_mode, mirror_reverse):
  if speed_in == 0: s = base - 1.0 else: s = speed_in * base     // base at +0x68
  if !active: pitch = 1.0
  else:
    neg = (s < 0 && mirror_reverse); if neg: s = -s
    if !scratch_mode:                         // Key Lock Mode "Normal"
      if s < 2.0:          pitch = K / s
      elif s <= 3.0:       pitch = K / (4.0 - s)   // fade out the correction
      else:                pitch = 1.0; active = false; field_5c = 100.0
    else:                                     // Key Lock Mode "Scratch"
      if 0.7 <= s <= 1.5:  pitch = K / s
      elif 1.5 < s <= 2.0: pitch = K / (3.0 - s)
      elif 0.4 <= s < 0.7: pitch = K / (1.4 - s)
      else:                pitch = 1.0; if s != 0: active = false; field_5c = 100.0
    if neg: s = -s
  pitch = clamp(pitch, 0.1, 10.0)
  combined = pitch * s;  reverse = combined < 0;  combined = |combined|
```
Constants (doubles, high): 1.0 @0x143172068, 0.1 @0x143179400, 2.0 @0x143179410, 3.0 @0x143179418, 4.0 @0x14317b760, 0.4 @0x143184b80, 0.7 @0x143184b88, 1.4 @0x143184ba8, 1.5 @0x143184bb0, 10.0 @0x14317edc8.

What this means:
- **Scratch mode**: full key lock from 0.7x to 1.5x speed, i.e. -30 % to +50 %, which matches the manual. Between 0.4x-0.7x and 1.5x-2.0x the correction fades out linearly in the divisor, so the heard pitch slides back to the natural pitch with no jump: at the window edge `pitch = K/s`, at the outer edge `pitch = K` (no compensation of speed). Beyond that the stretcher is bypassed (`pitch = 1`).
- **Normal mode**: full key lock below 2.0x (any slow speed down to stop, clamped at pitch 10), fade from 2.0x to 3.0x, bypass above 3.0x.
- Leaving the window clears the active flag (+0x90) and sets +0x5c to 100.0f. Whether this is the user's Key Lock button or an engine-side "engaged" latch is **medium** (the pref text says key lock "will be disabled", which suggests a latch that must be re-armed).
- The `TimeStretch.KeyLockRange` setting is applied in 0x140514590: global 0x161999c60 = (value == 1). So **1 = Scratch, 0 = Normal** (high). 0x161999c61 is a second global: mirror negative speed before the law (reverse playback keeps key lock) (medium, name not found).

### Per-block driver and latency (medium; latency value not traced)

0x14067d240 runs once per audio block per deck:
```
block(deck, out):
  if deck.countdown > 0: deck.countdown -= 1
  (pitch, combined) = keylock_factors(...)            // 0x1406747a0
  if reverse flag changed: push it to every voice (+0xb4)
  if pending_seek: prefetch source from pos to pos + lookahead*dir   // 0x140679370
  need_reset = forced || mode changed (+0x94) || reverse changed
            || (countdown == 0 && armed)
            || (pitch == 0 or old_pitch == 0) && pitch != old_pitch   // start/stop
  if need_reset && !pending_seek:
    re-prime the stretcher at the current position (0x14067e140 with the old factors,
    0x14067fc90, 0x140681f40(pos), 0x140678f60(pos + 0.5)); countdown = 16 blocks
  if running and pitch*combined != 0: smooth factors over the block (0x140674a30)
  process the block through the stretcher (0x14067e140), then mix out (0x140673d70)
  source frames consumed = k*block*combined / (pitch*rate_ratio)   // = k*block*speed
```
So the deck re-primes (flushes and refills) the stretcher on start, stop, reverse and mode change, and then waits 16 blocks before it may re-prime again. The playhead is set to the re-prime position, so the stretcher's own delay is hidden by priming from the playhead rather than by shifting the read position later. That matches Harvesta's "feed from ahead of the playhead" (MECHANICS.md). Which zplane slot reports the delay, and its value, is **unclear (zplane)** and not traced.

### Porting notes (key lock)

- Harvesta uses Signalsmith Stretch, so zplane mode/quality can't be copied, and needn't be. The **NI law above is engine-agnostic** and is the part to port: compute `pitch = K / speed` inside the window, fade the correction with the divisor ramps (`K/(4-s)`, `K/(3-s)`, `K/(1.4-s)`) outside it, bypass beyond, clamp pitch to [0.1, 10].
- Map `KeyLockRange` 0 = Normal (0..2x full, 2..3x fade), 1 = Scratch (0.7..1.5x full, 0.4..0.7 and 1.5..2.0 fade).
- Rebuild the stretcher only on sample-rate change, one stereo instance per deck, created under one global lock (NI does this to keep zplane init off parallel threads).
- Bench-off: feed the same speed sweep (0.3x..3.5x) through Harvesta's `src/stretch.rs` with and without this law and listen for the jump at the window edge. Harvesta today has no fade, so it will jump where NI glides.

### Stem mastering constants read since (high)

StemComp (0x140f2d6f0 / 0x140f2e890): control period 0.02 s (@0x143ff3508), so `n = max(1, int(sr*0.02/block + 0.5))` blocks per control update; ramp unity 1.0 (@0x143172058); detector floor 2^-24 (@0x15ffa6488 = -24.0 as double, used as `exp2(-24)`); level below the floor reads as -24 (@0x143219c10); gain-reduction exponent limited to >= -32 (@0x15ffa6490) before `exp2`; scale 0.03125 (@0x143184b38) on the log2 level; output meter scale 0.0078125 (@0x14318371c). StemChain params 1 and 2 are clamped to -12..+12 (@0x1431cf330, @0x143174e74), i.e. dB gains.

