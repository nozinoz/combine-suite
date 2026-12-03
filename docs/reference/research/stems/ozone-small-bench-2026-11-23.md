# HV-190: Ozone 12 small stem models, re-implemented and benched (23 Nov 2026)

Facts only. Mini PC, numpy, 2 threads, below-normal. Weights are read at run time from the installed Ozone 12 files (never copied). Scripts in `ozone-bench/` (planning repo only). Photon not run (waits for the Yoga).

## 1. Architecture found (from weight shapes plus a fit; not from vendor code)
Each model = 2-layer GRU (hidden 512) + linear to a per-bin mask, causal (no look-ahead), initial states stored (arr_9, arr_19).
- Input per frame: STFT magnitudes of left and right, 2 x 1025 = 2050 (Hann 2048, hop 512, 44.1 kHz), plain magnitude (log, log1p, sqrt all worse by 6+ dB).
- Layer 1: three gates with 2050x512 input weights and 512x512 recurrent weights, layer 2 the same with 512 inputs; arr_15/arr_5 (biases near 1) are the reset gate.
- Gate roles found by search over all 6 orders x 2 reset styles x 2 update conventions x 4 input scalings on a 12 s clip: arr_3-5 = reset, arr_0-2 = update, arr_6-8 = candidate; candidate = tanh(Wx + r*(Uh)) (reset after the matrix product); h = (1-z)h + z n.
- Output: 512 -> 2050, sigmoid, applied to the complex STFT of each channel; ISTFT with Hann overlap-add. "other" = mix - drums - bass - vocals (Ozone has no "other" model).
- NOT verified against Ozone's own output (no host run). Constants SIR_REGULARIZER/STFT_MASK_EPSILON unused here; a different post-mask step could add quality.
- 6.56 M parameters per stem; about 25 MB fp32.

## 2. Quality: MUSDB18-HQ test, all 50 tracks, our scoring (museval, 1 s windows, per-track nan-median; whole-clip beside)
dB, order drums / bass / other / vocals:
- whole-clip median 4.02 / 1.28 / 1.63 / 4.74 (mean 4.44 / 1.50 / 1.16 / 4.71)
- framewise median-of-medians 3.95 / 0.88 / 0.87 / 3.81 (mean 4.32 / 1.16 / 0.65 / 3.73)
Reference, our HT-Demucs Standard (HV-081, 50 clips, other aggregate, so only indicative): mean 8.15 dB, vocals 8.86. Ozone-small mean over 4 stems is about 2.9 dB (framewise), about 4 dB below, vocals about 5 dB below. Bass and other are weak (about 1 dB).

## 3. Speed (numpy reference code, not optimised)
50 tracks, 12,471 s of audio, 762 s for all 3 models: 3.7 s per minute of song for 3 stems, about 0.94 s per minute per stem; HT-Demucs is 47-52 s per minute. About 13x faster, with a 6.6 M-parameter causal GRU that is stream-capable (frame-by-frame, 11.6 ms hop), so a live per-deck mask is possible in principle. Cost per stem about 13 M multiply-adds per frame x 86 frames/s x 2 = about 2 GFLOP/s of audio.

## 4. Reading
Fast and live-capable but far below HT-Demucs; as a "fast live pass" it competes with our rough pass (not benched against it here). As a prep engine it is not an option on quality. Open: verify the reimplementation against Ozone's real output; check the rough-pass quality number for a like-for-like speed/quality comparison; Yoga timing (waits).

## 5. Like-for-like against our rough (Instant) pass (23 Nov, mini PC)
Rough pass = `livestems::instant` (harmonic/percussive split + centre-image vocals), run over each whole song through a scratch ignored test (never committed; built from v1.1-hv145-test, release, asio+stems). "other" = mix minus the three, as for Ozone. Same museval scoring and same tracks. Scoring of the 50 is slow; the first 14 tracks (alphabetical) are scored for both, so the table is those 14 (Ozone's 50-track figures are in section 2):
- framewise mean d/b/o/v: rough 1.67 / 0.60 / 0.85 / 1.50; Ozone-small 4.37 / 0.60 / 1.07 / 4.06 (dB)
- whole-clip median d/b/o/v: rough 1.67 / 1.49 / 1.05 / 1.81; Ozone-small 3.68 / 0.98 / 1.69 / 5.21
Speed on the 50 tracks (12,471 s of audio): rough 117 s in Rust (0.56 s per minute of song, whole song, one thread); Ozone-small numpy 3.7 s per minute for 3 stems (unoptimised; a Rust port would be nearer the rough pass).
Reading: Ozone-small beats the rough pass by about 2.7 dB on drums and 2.5 dB on vocals; bass is equal; the cost is a trained 6.6 M-parameter GRU per stem (3 x 25 MB of weights, vendor files) against no weights at all. Quality metric is the same, speed not yet like-for-like (numpy vs Rust). Remaining 36 tracks to be added when scoring finishes.
