# Stem separation: models and runtimes (research, 16 Nov 2026)

Status legend: [V] verified in a fetched source, [U] unverified or from memory, [E] my estimate.
No licensing opinions here. Nothing in app/ was touched.

## 0. How Harvesta runs it today (app/src/stems.rs)

- HT-Demucs v4 (CAC), `htdemucs.onnx` (vocals optionally `htdemucs_ft-3.onnx`), ONNX Runtime via the `ort` crate.
- Runtime: OpenVINO EP (`models\openvino`, device CPU; "GPU" only as a bench switch), CPU EP fallback. Arena off, memory pattern on, spinning off. [V, code]
- Segment 7.8 s at 44.1 kHz, overlap 0.25 default (0.10 accepted, set by bench env), triangular blend, whole-song normalisation. STFT/iSTFT done in Rust (rustfft, NFFT 4096, hop 1024), network takes waveform plus CAC spectrogram. [V, code]
- Precision: fp32 (no fp16 setting in code). int8 already rejected on quality.
- Live path (livestems.rs) is a separate cheap "rough" split in 8 s chunks, not the network.

## 1. Models: published quality (MUSDB18-HQ, mean SDR over 4 stems, dB)

Caution: numbers come from different papers and training data. "Extra data" means extra training songs. The public HT-Demucs weights are the 800-extra-song kind.

| Model | Params | SDR | Source / note |
|---|---|---|---|
| HT-Demucs, MUSDB only | ~42M [V, Moises-Light table] | 7.52 | SCNet paper table [V] |
| HT-Demucs, +800 songs (released weights) | ~42M | 9.00 | SCNet paper [V]; 7.68 cSDR in Moises-Light table |
| HT-Demucs-ft (4 specialist models) | 4x ~42M, ~4 GB ONNX, ~2.6x slower [V, StemSplit] | ~+0.3 to 0.7 on vocals/drums [V, StemSplit medians: vocals 8.8 to 9.19, drums 9.5 to 10.11] | quality up, cost up 4x |
| BSRNN | ~? | 8.24 (no extra), 8.97 (1750 extra) | SCNet table [V] |
| SCNet (small) | 10.08M [V] | 9.00 (no extra), 9.25 (235 extra) | CPU time 48% of HT-Demucs, single thread Xeon (0.669 s vs 1.38 s per RTF unit as stated) [V, SCNet paper] |
| SCNet-large | 41.2M [V] | 9.69 / 9.92 | roughly HT-Demucs size, so no speed gain [E] |
| BS-RoFormer (4-stem, per-stem models) | ~72M per stem [V, Moises-Light] | 9.80 cSDR (best vocals 10.66, bass 11.31) | transformer, heavy; 4x72M for 4 stems |
| Mel-Band RoFormer | ~82 to 84M [V, paper snippet] | similar to BS-RoFormer; vocal checkpoints widely used | no public 4-stem ONNX found |
| Moises-Light (2025) | ~5M per stem [V] | 9.96 cSDR; "-S" 2M/stem 8.65 | arXiv 2510.06785; no public weights found [U] |
| MDX23C (TFC-TDF v3) | ~? | 7.15 on MUSDB test (ZFTurbo MUSDB-only weights) [V] | older, below HT-Demucs |
| DTTNet | small | 7.83 [V, ZFTurbo list] | basis of the real-time models below |
| Open-Unmix | 8.9M [U] | ~6.3 [U] | baseline |
| Spleeter | ~20M [U] | 5.91 (2500 extra) [V, SCNet table] | baseline |
| Band-SCNet (Interspeech 2025, causal) | 2.59M [V] | 7.79, 92 ms latency [V] | no code or ONNX found |
| RT-STT (arXiv 2511.13146, causal) | 0.38M [V] | 5.17, 23 ms latency; fp16 PTQ 5.8 ms to 1.0 ms per frame with negligible loss, int8 worse [V] | for live use only |

ZFTurbo's repo (Music-Source-Separation-Training) lists pretrained MUSDB-only 4-stem checkpoints with MUSDB test SDR: SCNet small 9.03, SCNet Large 9.32 to 9.70, SCNet XL 9.80, SCNet XL IHF 10.08, BS-RoFormer 9.65, MDX23C 7.15, DTTNet 7.83; HTDemucs4 (full data) multisong 9.16 [V, docs/pretrained_models.md]. Different eval sets, so compare only roughly. The repo supports model types: htdemucs, mdx23c, bs_roformer, mel_band_roformer, scnet (and variants), bandit, apollo, bs_mamba2, dttnet, others [V].

Read: SCNet small (10M) matches HT-Demucs-released quality on paper at about a quarter of the parameters and about half the CPU time. This is the one candidate that plausibly meets "same quality, 2x faster" with an existing 4-stem checkpoint. RoFormers beat HT-Demucs on quality but are slower, not faster. No 2025/26 model I found has a public, ready 4-stem ONNX that is both better and cheaper [U: searched, not exhaustive].

## 2. Runtimes and implementations

- ORT + OpenVINO EP: what we use. Docs: device_type CPU/GPU/NPU/AUTO/HETERO; precision FP32/FP16 (GPU), NPU is FP16; the built-in EP's options are deprecated in favour of `load_config` (INFERENCE_PRECISION_HINT, CACHE_DIR, NUM_STREAMS, PERFORMANCE_HINT); unsupported ops fall back to CPU; compiled-model caching cuts load time [V, onnxruntime.ai OpenVINO page]. Note: the built-in OpenVINO EP is flagged deprecated; check the `ort` crate version against the plugin EP [V/U].
- OpenVINO directly: Intel publishes IR conversions of Demucs v4 (htdemucs, ft per stem, 6s) with STFT/iSTFT stripped, used by their Audacity plugins; no precision or speed stated [V, huggingface.co/Intel/demucs-openvino]. Same split as our design.
- NPU (Core Ultra): no published Demucs NPU benchmark found [V: none]. Transformer + dynamic shape + STFT-in-graph models are risky on NPU; static 7.8 s shape helps. Yoga-class (likely pre-Core-Ultra) has no NPU [U: confirm the model].
- DirectML: Microsoft calls it sustained engineering; new work goes to Windows ML [V]. python-audio-separator: DirectML speeds MDX/VR, RoFormer stays on CPU unless forced, Demucs unsupported [V]. Not a good bet for a transformer with weird ops.
- QNN: Qualcomm only; irrelevant to an Intel Yoga.
- fp16/bf16: StemSplit's fp16-weights export is half the file (166 vs 316 MB) but the same speed and RAM on CPU; fp16 only pays on iGPU (OpenVINO GPU, native FP16) [V]. CPUs without AVX512-BF16/AMX gain nothing from bf16 [U].
- demucs.cpp (sevagh): ggml file format with Eigen compute, f16 weights ~81 MB per model, "designed for low memory, sacrificing speed vs Torch" [V]. Not a speed option.
- Rust: demucs-rs (Burn, wgpu: Metal/Vulkan/WebGPU, Apache-2.0, 4/6-stem and ft) [V, github.com/nikhilunni/demucs-rs]. Vulkan on an Intel iGPU is a real option worth one bench. stem-splitter-core runs `.ort` HTDemucs through ORT [V]. No candle port found.
- Mixxx GSoC 2025 export (self-contained STFT as conv1d): C++ ONNX CPU 21.2 s per minute of audio vs PyTorch 25.9 (18% faster), SDR parity 7.43 vs 7.44 [V]. Gives a CPU baseline of RTF ~0.35 on their machine.
- python-audio-separator defaults: Demucs overlap 0.25 with 2 shifts; MDX segment 256 overlap 0.25; RoFormer overlap from YAML (4 to 8 passes can be 4 to 6x slower; overlap=2 trades seam quality for speed); `--chunk_duration` for memory [V]. UVR-style: fewer overlaps and no shifts for speed.
- Ready ONNX exports: StemSplit (htdemucs, ft per stem, fp16 weights; 1.6 s per 7.8 s segment on M4 Pro CPU, 1.1 GB RAM; ft bag 6.4 s, 4 GB) [V]; kickvn/htdemucs-onnx, gridshiftstudio/htdemucs-ort [V exists]; audiojs/mel-roformer (vocals only, fp16 GPU, 464 MB) [V]. No public SCNet ONNX found [U]; export is plausible (conv + band-split + dual-path RNN; RNN export can be awkward) [E].

Benchmark data points: i7-12800H, OpenVINO INT8, 4 threads: ~1.22 s per 7.8 s segment, ~1 GB (vendor-ish personal repo, int8) [V, cited by search]; M4 Pro ORT CPU ~1.6 s fp32 [V].

## 3. Reading list

- SCNet paper https://arxiv.org/abs/2401.13276 ; code https://github.com/starrytong/SCNet
- Moises-Light https://arxiv.org/abs/2510.06785
- Real-time DTTNet derivative https://arxiv.org/abs/2511.13146 ; Band-SCNet https://www.isca-archive.org/interspeech_2025/yang25d_interspeech.pdf
- ZFTurbo training/inference repo (configs, chunk/overlap, weights list) https://github.com/ZFTurbo/Music-Source-Separation-Training
- Mixxx Demucs to ONNX (conv STFT, tests) https://mixxx.org/news/2025-10-27-gsoc2025-demucs-to-onnx-dhunstack/
- demucs-rs (Burn) https://github.com/nikhilunni/demucs-rs ; demucs.cpp https://github.com/sevagh/demucs.cpp
- Intel OpenVINO Demucs https://huggingface.co/Intel/demucs-openvino
- ORT OpenVINO EP https://onnxruntime.ai/docs/execution-providers/OpenVINO-ExecutionProvider.html
- python-audio-separator https://github.com/nomadkaraoke/python-audio-separator
- StemSplit ONNX card https://huggingface.co/StemSplitio/htdemucs-onnx

## 4. Candidate estimates vs HT-Demucs today (Yoga CPU, fp32, 1.0x song length baseline)

| Candidate | Speed vs today [E] | Memory [E] | Basis |
|---|---|---|---|
| A. SCNet small (10M) on ORT+OpenVINO CPU | 1.8 to 2.5x faster | under 1 GB (vs ~2.9 GB) | paper: 48% CPU time of HT-Demucs; fewer params |
| B. HT-Demucs on OpenVINO GPU (iGPU) fp16 | 0.8 to 2x, uncertain | ~1.5 GB | no measured iGPU data; "ov-gpu" switch already exists in code |
| C. Same HT-Demucs, overlap 0.10 plus tuned OpenVINO (LATENCY hint, cache, static shape, 8 vs 4 threads) | 1.1 to 1.3x | same | already partly done; small headroom |
| D. Moises-Light (5M/stem x4) | 2 to 4x if weights obtainable | low | no public weights found |
| E. BS-RoFormer / Mel-RoFormer 4-stem | 0.2 to 0.5x (slower) | 3 to 6 GB | 72M x4; best quality but fails the speed bar |
| F. HT-Demucs-ft | 0.25x | 4 GB | quality only |

## 5. Ranked shortlist ("quality >= HT-Demucs, >= 2x faster on Yoga")

1. SCNet small, then SCNet-large only if small is under quality. Existing checkpoints (starrytong via ZFTurbo, MUSDB-only 9.03 on MUSDB test). ONNX export needed.
2. HT-Demucs on iGPU via OpenVINO GPU fp16 (same weights, same STFT code), with tuned hints and caching. Cheap to test; speed unknown.
3. Moises-Light, if weights exist or can be trained/obtained; otherwise a SCNet-small + OpenVINO tuning combo. (RoFormer fails the speed criterion.)

## 6. Bench-off on the Yoga

- Contenders: HT-Demucs today (baseline, overlap 0.10); HT-Demucs OpenVINO GPU fp16; SCNet small and SCNet-large exported to ONNX; Moises-Light if available.
- Runtimes: ORT+OpenVINO CPU (hint LATENCY, cached) and OpenVINO GPU; ORT CPU as control. Optionally demucs-rs on Vulkan.
- Fixed protocol: same 7.8 s segments and overlap 0.10 across models; 2 warm-ups discarded; 3 runs; DJ power mode on; decks idle and then a "half cores" run; report wall time per 7.8 s segment, whole-song RTF on a 4-min song, peak RAM, first-load time.
- Quality: SDR (museval, per stem) on 10 MUSDB18-HQ test tracks, first 30 s each, with bit-for-bit identical chunking; flag SDR deltas of 0.2 dB or more as real.
- Listening pair: 3 own tracks (dense house, vocal-led, bass-heavy), A/B blind against current output; check drums bleed into vocals, bass clarity, transients at segment seams.
- Pass: SDR within 0.2 dB of baseline (or better), listening not worse, RTF at most 0.5 of today's.
