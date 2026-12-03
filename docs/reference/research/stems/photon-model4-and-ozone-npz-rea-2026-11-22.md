# Stems REA: Photon .model4 files and Ozone 12 npz models (22 Nov 2026)

Scope: facts only, read-only (file sizes, 64 KiB entropy sample, the model manager's own sqlite metadata, npy headers). No code, no weights copied, nothing downloaded, nothing in the code repo. Covered by the vendor alliance. Scripts: C:\HvCapture\stems-diag\scripts\rea_izotope2.py (reads only).

## 1. Photon models (C:\Users\Public\Documents\BorisFX\iZotope\models)

The folder holds 9 `.model4` files (the job said 11; 9 are present, 3 more are listed in the manager but not installed: indoor, outdoor, indoor-noisy, outdoor-traffic, outdoor-wind "not_present"). Sizes (bytes):

| file | size | package (model manager) | algorithm | what it does |
|---|---|---|---|---|
| music4stemhq_fp16c_t2 | 264,464,487 | "Music - 4 Stems Ultra" (music4hq 1.1, 27-08-2026) | stem5 | drums, bass, vocals, other, high quality |
| musicnew4stem_fp16c_t2 | 280,013,687 | "Music - 4 Stems" (music-4-stems 1.1, 03-03-2026) | stem1 | "quickly" 4 stems: drums, bass, voice, other |
| cinema4stem_fp16c_t2 | 159,749,233 | Cinema - 4 Stems (1.1) | stem3 | dialogue, music, effects, other |
| voice2stem_v03_fp16c_t2 | 332,553,282 | Voice - 2 Stems (1.1) | stem2 | voice vs everything else |
| voicesep2stem_fp16c_t2 | 496,433,935 | Voice Separator (1.2) | stem6 | speakers 1..n + other (with speaker_activity 2,422,543 and redimnet_ptn_activity 187,016,486) |
| drumsep_1.3 | 315,450,314 | Drums - 5 Stems (1.3) | stem4 | kick, snare, toms, hi-hat, cymbals; the package also pulls music4stemhq (drums are first split from the mix with the HQ model, then split again) |
| voice_restore_adaptive_fp16 | 847,375,035 | Voice Restore (1.2) | vehq | denoise/dereverb, not stems |

Header / format: NO readable header. The first 96 bytes of every file are random-looking and the first 64 KiB have 7.96-7.98 bits/byte entropy for all nine (encrypted or compressed-and-obfuscated; no ONNX, no protobuf, no magic number). The file name suffix `fp16c` suggests fp16 weights (c = compressed?, unverified); `t2` unknown. The manager stores each file as "components" keyed by a sha256-style id, so the files are content-addressed and checked by hash.
Runtime: they are loaded by iZotope's own Photon engine (the manager, `photon-models-translations.json`, `photon.lock`, the `preferredBackend` field in each package, null = chosen automatically). We cannot load them with ONNX Runtime/OpenVINO as they are. A way to use them would need that engine; not assessed here (decision for the user/lawyers, not a technical finding).

## 2. Ozone 12 npz models (C:\Program Files\iZotope\Ozone 12\Resources, same files in the Bass Control and Master Rebalance folders)

Three files: bass-small_sanitized.npz, drums-small_sanitized.npz, vocals-small_sanitized.npz, 26,261,516 bytes each (stored uncompressed npy arrays). Each has 22 float32 weight arrays + 5 constants, 6,563,847 parameters (25 MB fp32):
- constants: FFT_SIZE 2048, FFT_STRIDE 512 (hop), SAMPLING_RATE 44100, STFT_MASK_EPSILON 1e-10, SIR_REGULARIZER 1e-3.
- layers (a plain MLP, no convolution, no recurrence): input 2050 -> 512 (arr_0 2050x512 and arr_3/arr_6 2050x512 side branches), nine 512x512 hidden layers with 512 biases and two (1,512) vectors (likely norm or gain), output 512 -> 2050 (arr_20 512x2050, bias arr_21 2050).
- input: 2050 = 2 x 1025 STFT bins (FFT 2048 -> 1025 bins; two channels, or real+imag, or a mix + a context frame: not determinable from shapes alone). Output: 2050 values per frame = a mask per bin (per channel), applied to the STFT with the epsilon/SIR regularizer (Wiener-style soft mask). One model per stem (bass, drums, vocals); "other" is presumably the remainder. 44.1 kHz.
- cost: ~6.6 M multiply-adds per frame x 86 frames/s per channel = ~0.6 GFLOP/s of audio per stem: real-time on one CPU core easily; a 4-minute song is a few seconds per stem on the Yoga. Quality is expected to be well below HT-Demucs (small MLP mask, like a classic fast splitter); not measured.

## 3. Comparison with HT-Demucs (ours: htdemucs ONNX/OpenVINO, Yoga)

| | Ozone 12 small npz | Photon music4stemhq | Photon musicnew4stem | HT-Demucs (ours) |
|---|---|---|---|---|
| sample rate | 44.1 kHz | unknown (encrypted) | unknown | 44.1 kHz |
| channels | stereo (2 x 1025 bins in) | unknown | unknown | stereo |
| stems | 1 per model (bass/drums/vocals) | 4 | 4 | 4 (drums, bass, other, vocals) |
| size | 25 MB each (6.6 M params) | 264 MB (fp16 -> ~130 M params if all weights) | 280 MB (~140 M) | ~170 MB fp32 (~42 M params) |
| speed, Yoga | est. seconds per song per stem (CPU, trivial) | ESTIMATE ONLY: 3x the weights of HT-Demucs; if the cost scales with weights and DirectML runs it at all, 2-3x slower than our measured HT-Demucs path (47-52 s per minute of song, FLAC, OpenVINO CPU/GPU), i.e. 2-3 min per minute. Unmeasured | similar to the HQ one; "quick" by the vendor's label, so possibly less compute per weight than the HQ model; unmeasured | measured 47-52 s per minute of song |

DirectML is the Yoga's runtime in the task text; HT-Demucs here currently runs through OpenVINO on that laptop (the measurements above). No Photon model can be run on DirectML without the Photon runtime, so any Photon speed is an estimate until the bench.

## 4. HV-190 bench plan (not run)

Quality: run the 50-clip set (MUSDB18-HQ test, the same scoring as the vocal diagnostic: museval framewise median SDR per stem, whole-clip beside it) for HT-Demucs standard (reference, already scored on part of the set), Ozone small x3 (needs a small numpy/onnx re-implementation of the MLP and the mask application, which is a code question to settle first; or the Ozone host), and, only if the user/lawyers allow loading Photon in its own engine, music4stemhq and musicnew4stem through that engine; label every figure with the set and the metric. Speed: on the Yoga, time each model on 3 songs (2:30, 3:15, 6:15 as in the Instant runs) in seconds per minute of song, DJ power mode on, with the callback cost (median/99th/worst) while a deck plays, and memory; report ratio against HT-Demucs. Decision for the user before the bench: whether Photon's engine may be used on the Yoga at all (the models cannot be loaded without it).
