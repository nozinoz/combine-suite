# How other DJ systems separate and play stems, and what it costs

Research date 2026-11-16. Web research plus our own repo (keylock-stems.md, yoga-v2-measurements.md). Nothing in app/ was touched. Evidence grade: **A** = vendor or project primary source; **B** = trade press or reviewer measurement; **C** = forum or user claim; **V** = vendor-of-competing-service blog (promotional, weak). Almost no vendor publishes model size, memory or SDR; gaps are marked "not published".

Our own baseline (repo): Harvesta runs HT-Demucs through ONNX Runtime + OpenVINO (CPU fallback); about 1.0x real time on the Yoga (266 s for one song); 115-150 MB per loaded Stem Deck (yoga-v2-measurements.md); 3-hour soak with 4 Stem Decks and live separation reached about 1.9 GB RSS against a 1.5 GB budget. Traktor's stems, by our REA (keylock-stems.md): an iZotope TDSP DLL wrapping ONNX Runtime, models `demucs4_htdemucs_cac.onnx` and the four `htdemucs_ft_cac_*` one-stem nets, knobs "Overlap %" and "Phase-inversion Augmentation", offline job writes `.stem.mp4` via Media Foundation (AAC), downsample above 48 kHz.

## 1. Per product

### Traktor Pro 4 (NI)
- **When:** ahead of time (offline job per track, batch from the library), then play the `.stem.mp4`. Not real time. Reviewer measured "30-40 seconds of processing per minute of song" on his machine (B): https://djtechtools.com/2024/07/17/traktor-pro-4-generate-stem-separated-tracks-from-your-library-in-this-new-update/ . Users report 2-4 minutes per track on older Intel laptops, about a minute on Apple Silicon (C): https://community.native-instruments.com/discussion/comment/165962 and https://community.native-instruments.com/discussion/comment/218380 .
- **Model:** NI says "iZotope's powerful RX technology" (A/B, same DJ TechTools URL). Our REA names HT-Demucs v4 (single and fine-tuned, "cac") inside `iZMLSSTDSP.dll` (A, own evidence, keylock-stems.md). Size in MB not published; 4 stems; sample rate = track rate, encoder capped at 48 kHz.
- **Hardware:** CPU only, "optimized for CPU rather than GPU" (B, same DJ TechTools URL). No minimum spec for stems published there.
- **Playback/storage:** AAC `.stem.mp4`, five streams (4 stems + master) (B): https://www.ismir2015.uma.es/LBD/LBD39.pdf (NI paper) and https://djworx.com/native-instruments-stems-some-clarification . Default 256 kbps VBR AAC (B, https://cdm.link/stems-djs-heres-new-format-will-work/ ). Playing four stem decks = decoding 16 AAC streams; no memory figure published.
- **Quality:** no SDR published. Traktor's own cache is lossy AAC, so there is a second quality loss after separation.
- **Efficiency tricks:** overlap and test-time augmentation exposed as parameters (our REA); cache to disk; batch queue.

### rekordbox (AlphaTheta)
- **When:** the official FAQ confirms the feature exists and points to buffer size and multi-thread settings plus the system requirements when noise occurs (A): https://rekordbox.com/pl/support/faq/trackseperation-6/ . Whether it is real time or analysed first is not stated by AlphaTheta in what I could read. Third parties describe real-time on the deck, with load delay of several seconds and stutter on weak machines (V/C): https://stemsplit.io/blog/rekordbox-stem-separation and https://dj.studio/blog/customer-backed-shortlist-dj-software-stem-separation . One source says analysis is required. **Treat as unresolved.**
- **Model, GPU, spec, memory, storage, SDR:** not published. No evidence of GPU use found.
- **Quality:** no measured data found.

### Serato DJ Pro (Stems 1.0 and the 3.x Stems)
- **When:** the article says Serato "creates four stem versions of each track" on load/analysis (a crate of analysed tracks appears), which reduces real-time processing so it runs on less powerful hardware; costs disk space; analysed tracks can be deleted and re-analysed (B): https://www.digitaldjtips.com/real-time-stems-separation-comes-to-serato-dj-software/ . The launch headline says "real time", the mechanism is pre-analysis on load. (No product called "Stems 2.0" for DJ Pro found; "Sample 2.0" and "Studio 2.0" are separate products.)
- **Model:** "in-house algorithms" per the same article (B); size and architecture not published. 4 stems (vocal, melody, bass, drums).
- **Spec:** Serato's page for DJ Pro 3.x lists requirements, but the capture only gave a third-party listing (C): high performance Windows spec = 8th-gen Core i9 or Ryzen 7 5000 or better, 16 GB+ RAM. Verify at https://serato.com/dj/pro/downloads/3.1.2 .
- **Storage:** separate stem files per track (format not published).
- **Quality:** reviewer: "good but not perfect", artifacts, bleed, "underwater" on busy tracks (B, same URL).

### Algoriddim djay (Neural Mix)
- **When:** real time while playing, on device, including phones and tablets. Launched on Apple Core ML + Neural Engine (A/B): https://www.engadget.com/djay-pro-ai-machine-learning-neural-mix-isolate-audio-elements-on-the-fly-130014409.html and https://appleinsider.com/articles/20/06/18/apples-neural-engine-tapped-in-new-djay-pro-to-reinvent-live-mixing/ . Early lineage claimed to include Spleeter (C): https://cdm.link/djay-pro-ai-stem-separation/ ; later versions credit AudioShake's technology (A): https://www.audioshake.ai/post/algoriddim-djaypro-neural-mix . Model/size/stem count: 3 at launch, 4 later; size not published.
- **Hardware:** Neural Engine (A12 and up) on Apple devices; Windows path not documented in what I found.
- **Memory/storage:** not published; no persistent stem files are described.
- **Quality:** no SDR; "Neural Mix" is widely reviewed as good, but I found no measured comparison.
- **Trick:** moves the network onto a dedicated NPU rather than the CPU; the streaming (frame-by-frame, low look-ahead) design is implied by real-time use but not documented.

### VirtualDJ (Stems 2.0)
- **When:** both. Real time while playing, or "prepared" in advance. Staff say Stems 2.0 engine needs about 3.5 GB VRAM to initialise on RTX cards and a 4 GB RTX 3050 Ti is unreliable for real-time; with minimum spec you should pre-process (C, staff statement): https://virtualdj.com/forums/251268/VirtualDJ_Technical_Support/STEMS_not_using_GPU.html .
- **Speed:** RTX 3080 Ti, about 7 s for a 3-minute track (about 30x real time); RTX 3050 Ti about 15 s; CPU-only about 1 minute of track in 15 s (4x real time) (C, same URL and https://virtualdj.com/forums/257511/VirtualDJ_Technical_Support/External_GPU_for_Stems_2.0%3F.html ).
- **Model:** not published; 4 stems plus (earlier 2021 engine had 5: vocals, instruments, bass, kick, hihat) (B): https://djtechtools.com/2020/08/25/review-virtualdj-2021s-real-time-5-stem-track-separation .
- **Storage:** prepared stems cost "3.3-3.7x" the original file size (C): https://virtualdj.com/forums/251389/General_Discussion/What_is_benefit_of_prepared_stems.html ; one user saw about 70 GB on a 256 GB drive. Quality said identical between real-time and prepared (C, same URL). Real-time is "energy intensive" (C, same URL).
- **Quality:** launched as "unrivalled" (vendor claim, B): https://www.musictech.com/news/gear/virtualdj-2023-software-stem-separation-stems-2-0/ ; no SDR.

### Engine DJ (Denon / Numark standalone)
- **When:** ahead of time only. Stems are rendered in Engine DJ Desktop 4.2 and later and cannot be rendered on the hardware; the hardware plays prepared stems (A): https://support.enginedj.com/support/solutions/articles/69000862792-engine-dj-4-2-stems-faq . Recommends the High Performance desktop spec and 5 GB free space. Time per track depends on the computer (not published).
- **Model/format/size:** not published. 4 stems (vocals, melody, bass, drums).
- **Note:** the 2023 Prime 4+ launch was marketed as on-device stem separation (B): https://musictech.net/news/gear/denon-dj-prime-4-plus-stem-separation-system/ ; the 2024 workflow moved separation to the desktop. This is the strongest "standalone hardware cannot do it live" data point.

### Mixxx
- **Playback only.** Reads NI `.stem.mp4` plus extended codecs (AIFF, MP3, Opus, WAV, WavPack); stems all share one codec, rate and stereo. Mixxx says "stem mixing is still very resource-greedy"; multithreaded scaling listed for 2.6 (A): https://mixxx.org/news/2024-08-26-STEM-Mixing and https://mixxx.org/news/2025-05-11-mixxx-2_6_beta-released .
- **Separation:** none in the app; community tool `stemgen` uses Demucs; GSoC 2025 exported HT-Demucs to ONNX by rewriting STFT/ISTFT as real-valued convolutions (A): https://mixxx.org/news/2025-10-27-gsoc2025-demucs-to-onnx-dhunstack/ . Numbers there (50 MUSDB tracks): CPU PyTorch 25.9 s per minute of audio, C++ ONNX 21.2 s per minute (about 18% faster), GPU 1.7 to 1.9 s per minute; SI-SDR 7.44 dB PyTorch vs 7.43 dB ONNX (no quality loss). Their CPU is not named, so compare to the Yoga only loosely.

### NI Stems format (.stem.mp4)
- MP4 container (ISO/IEC 14496-12/-14) with 4 stems + stereo master as a fifth stream; AAC (256 kbps VBR default) or ALAC (B/C): https://www.ismir2015.uma.es/LBD/LBD39.pdf , https://cdm.link/stems-djs-heres-new-format-will-work/ , https://community.native-instruments.com/discussion/comment/168620 . Metadata includes a mastering DSP block (our REA matches this to `StemMasterChain`; I found no public text confirming the field name). The format is a mask-free, fully separated, compressed-stem design: no original-plus-masks.

## 2. Memory, storage and compute: what the evidence says
- **Nobody publishes memory per stem deck.** The only measured peers: Mixxx calls stem mixing "resource-greedy"; rekordbox and VirtualDJ users report stutter and load delay on weak machines.
- **Storage models in the field:** compressed stem files on disk (Traktor AAC, Mixxx, NI), larger prepared files (VirtualDJ 3.3-3.7x, a lossless-or-high-bitrate class), device-rendered files (Engine). **None of the vendors documents a masks-only approach**; djay may keep nothing on disk (unconfirmed).
- **Separation memory:** ONNX HT-Demucs one 7.8 s segment on an M4 Pro peaks about 1.1 GB with single model; the 4-model `ft` bag about 4 GB (C): https://huggingface.co/adowu/htdemucs-onnx . That is the same order as our 1.9 GB RSS and says the model session, not the decks, dominates a separation job.

## 3. Efficiency tricks seen
- Pre-analysis and caching to disk (Serato, Traktor, Engine, VirtualDJ prepared).
- Moving to a dedicated accelerator (djay NPU; VirtualDJ GPU; Traktor stays on CPU).
- Exposed overlap and test-time augmentation controls (Traktor DLL) so quality can be traded for time.
- Rewriting complex STFT as conv (Mixxx GSoC) to enable ONNX; about 18% faster on CPU, no SDR loss (A, URL above).
- FP16-weight ONNX halves disk and keeps speed; dynamic INT8 gave no real speedup when only MatMul was quantised and broke the model with Conv included (C): https://stemsplit.github.io/demucs-onnx/export-your-own/ . A personal selective static INT8 build (transformer only, FP32 spectral branch and decoder) claims about 0.98 GB RAM and 1.22 s per segment on OpenVINO vs 2.6-3.9 GB and 1.67-1.89 s for ORT (C, **unverified, no eval data**): https://huggingface.co/itamiArika/htdemucs-int8-memory .

## (a) Comparison table

| Product | Separation timing | Model (published) | Compute | Stem storage | Speed / cost evidence | Quality note | Evidence |
|---|---|---|---|---|---|---|---|
| Traktor Pro 4 | Offline job per track | iZotope RX tech; HT-Demucs per our REA; 4 stems | CPU | AAC `.stem.mp4`, 5 streams | 30-40 s per audio minute (reviewer); 2-4 min per track old Intel | Lossy AAC after separation | B, C, own REA |
| rekordbox | Unresolved (real-time per third parties) | Not published | Not published | Not published | Load delay, stutter on weak PCs (blogs) | Not measured | A (FAQ only), V/C |
| Serato DJ Pro | Pre-analysed on load | "In-house algorithms"; 4 stems | CPU (Win spec i9/Ryzen 7, 16 GB, C) | Extra stem files | Disk cost; less runtime load | "Good but not perfect" | B, C |
| djay Neural Mix | Real time, on device | AudioShake (earlier Spleeter claim); 3 then 4 stems | Apple Neural Engine | None described | Runs on phones | Well regarded, no SDR | A, B, C |
| VirtualDJ Stems 2.0 | Real time or prepared | Not published; 4 stems | GPU (about 3.5 GB VRAM) or CPU | Prepared = 3.3-3.7x original | 3-min track in 7 s (3080 Ti), 15 s (3050 Ti), 4x RT CPU-only | Real time = prepared | C (staff statement) |
| Engine DJ | Offline in desktop only | Not published; 4 stems | Desktop CPU/GPU; hardware plays back | Extra files, 5 GB recommended | Not published | Not measured | A |
| Mixxx | None (playback only) | Demucs via ONNX in GSoC work | CPU 21 s/min, GPU 1.7 s/min (lab) | Stem files (AAC, Opus, WAV...) | "Resource-greedy" mixing | SI-SDR 7.43 dB (ONNX) | A |
| NI Stems format | n/a | n/a | n/a | MP4: 4 stems + master, AAC 256 kbps VBR or ALAC | n/a | Lossy by default | B, C |
| Harvesta (ours) | Live separation on the deck | HT-Demucs, ORT + OpenVINO | CPU/iGPU | 115-150 MB per Stem Deck; about 1.9 GB RSS in soak | about 1.0x RT on Yoga | Not measured | repo |

## (b) Five techniques most likely to cut separation time and 4-deck memory without losing quality

1. **Separate ahead, not live; unload the model afterwards.** Every product that works on weak hardware pre-separates (Serato, Engine, Traktor, VirtualDJ's own advice). Queue one job at a time in the background at low priority while a previous track plays, then destroy the ORT session and shrink its arena. The 1.1 GB per-segment ORT footprint is the likeliest cause of our 1.9 GB RSS, not the four decks. Cuts RSS back toward the 1.5 GB budget; zero quality change.
2. **Keep the cache compressed and stream-decode it.** Traktor and Mixxx play AAC/Opus stems from disk. Hold only a few seconds of decoded float32 per stem as ring buffer instead of whole decoded songs. One 4-minute stem set decoded as float32 is about 340 MB, so a Stem Deck's 115-150 MB suggests something already smaller; confirm with the code (not checked).
3. **Cut test-time work before touching the model.** Use the single `htdemucs` (not the 4-model `ft` bag, about 4x cost), no phase-inversion/shift averaging, overlap around 0.1-0.25. Traktor exposes these as knobs, which is evidence they are the main time/quality dial. Measure SI-SDR on a handful of tracks before and after.
4. **FP16 weights, and test selective static INT8 on the transformer only through OpenVINO.** FP16 weights halve the file and keep speed (C). Generic dynamic INT8 does not help and breaks quality (C). The selective-INT8 OpenVINO claim (about 0.98 GB, 1.22 s per segment) is unverified; try it on the Yoga and gate it on SDR within a small tolerance (for example 0.1 dB) against FP32.
5. **Use the rewritten-STFT ONNX graph and keep the whole graph in one runtime.** Mixxx's GSoC export (STFT/ISTFT as convolutions) ran 18% faster on CPU than PyTorch with identical SDR; avoiding a CPU-side STFT/iSTFT round trip also helps OpenVINO keep the graph on one device. Add progressive output: separate from the cue or current position outward so a deck becomes playable before the full song finishes (my suggestion, no peer documents it).

## (c) Most efficient for its quality

**djay Neural Mix** looks the most efficient for the quality, because it separates in real time on a phone-class chip by running a model on a dedicated NPU, with no stem files on disk. Caveat: no vendor publishes a figure, so this rests on press and on the real-time behaviour, not on measured SDR or watts. Among laptop-class products, **VirtualDJ Stems 2.0** is the best documented per-track speed (about 30x real time on a good GPU, 4x on CPU only), but needs VRAM and has a large disk footprint. For a CPU-only Yoga, **Serato-style pre-analysis plus compressed cache** is the best-evidenced recipe.

## Gaps
rekordbox timing and requirements, every vendor's model size, per-deck memory, SDR for all commercial products, Serato's official requirement page content, VirtualDJ manual page (URL guess 404). A fair test would run each app on the Yoga with a profiler; not done here.
