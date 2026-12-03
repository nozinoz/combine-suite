# Traktor Pro 4 stem separator: efficiency facts (REA, static only)

Source: static analysis of `Traktor Pro 4.exe` (image base 0x140000000, 4.4.1) and `Resources64\iZMLSSTDSP.dll` (iZotope, 197 MB, image base 0x180000000, sha256 c8ace8cf...0a5f), plus `Resources64\onnxruntime.dll` (strings only). Covered by the NI blanket agreement. Traktor was not run. Facts, not code; everything below is our own words.

Method note: the `mcp__rea__*` server was unavailable (no GHIDRA_INSTALL_DIR), so Ghidra 12.1.4 headless was run directly (the exe from the saved project, the DLL freshly imported and analysed). The embedded ONNX model was read with a small protobuf walk of the bytes. Confidence: high = read from code or data; medium = inferred from code shape; low = guess. Builds on `keylock-stems.md` (not repeated).

## 1. Which model set: the single 4-source htdemucs_cac (high)

- The exe's default parameter table (std::map filled at start by 0x1404be6a0, at 0x161d34bc0) has 7 entries, applied by 0x141c6b980 from the loader 0x140da1420. Ids 0 to 5 are floats, all 5.0; id 6 is a non-float (bool/int) set to 0.
- Mapping to names comes from the DLL's parameter builder (0x1806f3000, array order): 0 to 3 = Voice/Bass/Drums/Other Sensitivity, 4 = Separation Strength, 5 = Overlap %, 6 = Phase-inversion Augmentation. So Traktor's defaults: sensitivities 5, strength 5 (range 0 to 10), **overlap 5 %** (DLL's own default 10, range 0 to 50), **phase-inversion off**. The four Gains are not in the table (DLL defaults).
- The model is not a parameter. The DLL registers exactly two selectable instances (0x1806daa60): "htdemucs" and "MusicRebalanceDemucs", and both are built on the single-model processor (`HTDemucsModelProcessor`). The fine-tuned processor class (`HTDemucsFTModelProcessor`) exists in the code and names the four `demucs4_htdemucs_ft_cac_*.onnx` files (refs at 0x1807708c0, 0x1807675b0), but it is never registered, and **those four files are not embedded**: the DLL's single embedded resource blob ("IZRESEMBED", file offset 0xe06900, ~182 MB) holds only `demucs4_htdemucs_cac.onnx`. No .onnx file exists on disk under the NI folders either. So Traktor 4.4.1 ships and uses one net, 4 sources in one pass.

## 2. Inference settings (high unless noted)

- Model (parsed from the embedded file; PyTorch 2.1.2 export, ONNX IR 8, opset 17): inputs `timeInput` [1, 2, 344064] and `zInput` [1, 4, 2048, 336]; outputs `timeOutput` [1, 4, 2, 344064] and `zOutput` [1, 4, 4, 2048, 336]. Batch is fixed at 1. 344064 samples = 7.80 s at 44.1 kHz. The spectrogram input (4 = complex-as-channels, 2048 bins, 336 frames: nfft 4096, hop 1024) is computed **outside** the net, in the DLL (Intel IPP FFT, RTTI `FFTImpl...IPP`), and the net returns both branches; the inverse transform is also in the DLL.
- 41,984,456 weights, all fp32 (168 MB), 2676 nodes, no fp16, no quantisation.
- Sample rate: internal 44100 (0xac44). Other host rates are resampled in and out in the DLL (0x1807690e0, 0x1807769b0). The segment in host rate is round(rate/44100 x 344064).
- Overlap: Overlap % is a fraction of the segment (helpers 0x180770650 and 0x1807706c0: samples = segment x pct/100, zero if under 128). With Traktor's 5 %, the hop is about 95 % of 7.8 s (about 7.4 s, 17.2k samples shared). Exact crossfade shape not read (medium).
- Shifts: none. "Phase-inversion Augmentation" is the only augmentation; Traktor leaves it off, so one network run per segment (on would double it; medium).
- Batch 1, one `Run` per segment. Chunked, not whole-file: the exe job loop (0x140c1c420) reads one block, separates it, writes it, reports progress = blocks done / total, and checks the cancel callback each block.
- Threads: no thread code of our own in the DLL path; the pool is ORT's (see 3).

## 3. Runtime (high)

- ONNX Runtime **1.16.3**, loaded dynamically (LoadLibraryExW of `Resources64\onnxruntime.dll`, then OrtGetApiBase, in 0x18075ecb0; the exe feeds the path through the exported `iZMLSS_SetOrtDLLPath`). The DLL is a plain 10.9 MB Microsoft CPU build: it imports no DirectML/D3D12/OpenVINO/CUDA libraries and no provider DLLs ship. **CPU execution provider only.** (Provider names appear in its strings, but only as generic enum text.)
- Env: CreateEnv at warning level, log id "DemucsModel", created once per DLL load.
- Session (0x18075ee50): session options are created and passed straight to CreateSessionFromArray with **no changes**. So: ORT defaults: intra-op threads = number of physical cores (ORT's own choice), inter-op sequential, graph optimisation ORT_ENABLE_ALL, CPU arena on, memory pattern on, no spinning or affinity settings. The model bytes come from memory (embedded blob or a resolver list), not from a file path.
- I/O is bound with IoBinding over caller-owned buffers (CreateIoBinding, BindInput "timeInput"/"zInput", BindOutput "timeOutput"/"zOutput", tensors made with CreateTensorWithDataAsOrtValue in 0x18075f920); inference is RunWithBinding (0x1807690e0). Zero-copy in and out, no per-run allocation of the I/O tensors.
- fp32 throughout.

## 4. Memory (high for pool and lifetime, medium for totals)

- `ProcessingMemoryPool`: each processor creates its own `SimpleProcessingMemoryPool` (0x18075baa0 / 0x18075c440) and reserves a fixed size computed by 0x180764c60: **0x421d5c0 = 69,326,272 bytes (66 MiB)** at 44.1 kHz; at other host rates it is 0x421d60c + 32 bytes x (rate-scaled count), plus 32 bytes x 344064 (+0x4c) when the host rate is below 44.1 kHz (about +11 MB). This holds the segment buffers, resampler and spectrogram work arrays. It is a fixed reservation, not grown during the job.
- Model memory: 168 MB weights from the in-memory blob, plus ORT's own copy and prepacked weights. ORT activations for a 7.8 s segment are the big transient (not measured; ORT 1.16 CPU, our estimate is hundreds of MB to over 1 GB, low confidence).
- Lifetime: **per job, then destroyed.** The exe job (0x140c1c420) builds the module at job start (0x140da1420), and on every exit path (done, cancel, error) calls FreeLibrary on the separator DLL handle. So the session, its arena and the 66 MiB pool die with each job. `onnxruntime.dll` itself is not freed by the exe path (medium; it stays mapped but with no live session).
- No cap or arena-shrink setting is applied (no session config entries are set).

## 5. Output and playback (writer high; playback medium or low)

- Writer (0x140c196e0): Windows Media Foundation SinkWriter on an MP4 byte stream, container type MP4, content "audio/aac", throttling disabled, with an async callback. **Five AAC streams** in one file (the stem file's mix plus four stems), each 16-bit stereo, **average 24,000 bytes/s = 192 kbit/s per stream** (about 960 kbit/s in total), sample rate = track rate capped at 48 kHz (above that, "downsampling" warning). Each stream is primed with one zero-filled 0x2100-byte sample before the first block. Written as it goes, block by block, not buffered whole.
- Stem deck stream (`StemMixdownStream`, constructor 0x14063fc20): a stream object over the per-stem decoded streams; its working buffers are sized from block-size parameters (float x channels x (block + extra)), small and fixed. This suggests playback decodes the AAC on the fly rather than holding whole decoded stems in RAM, but the actual read-ahead/ring sizes were not traced (low to medium).

## 6. Scheduling (medium)

- Separation is a Scheduler job type ("Stem separation", executeStemSeparation, progress and cancel callbacks), run on scheduler worker threads created with `_beginthreadex` in the main scheduler loop (0x140854f30). Worker count was not read.
- In the job loop itself there is **no** pause, sleep, deck-playing check or priority change: it runs flat out between cancel checks. `SetThreadPriority` is imported and used elsewhere (audio, decoding), but no call was tied to the separation path (low).
- A feature flag `ENABLE_STEM_SEP_BATCH_PROCESSING` (read at 0x140bf19a0) controls queued bulk runs. One module per job; whether two jobs may overlap was not traced.

## 7. Tricks compared with Harvesta (our HT-Demucs on ORT + OpenVINO, fp32, 7.8 s, overlap 0.10, Rust STFT, live mode, stems in RAM as 16-bit)

Nothing exotic in Traktor; it is a plain, lean pipeline. Differences worth knowing:
- Overlap 5 % against our 10 %, and no shift or augmentation: about 5 % fewer segments for the same track.
- IoBinding with caller-owned tensors (no copy), batch 1, ORT defaults, and a fixed 66 MiB preallocated work pool.
- The whole engine (session, arena, pool) is created and destroyed per job, so nothing stays resident between tracks.
- It is purely offline: separate once to disk (5 x AAC 192 kbit/s), then play from the file. There is no live separation while a deck plays, so the deck itself costs only AAC decoding.
- They are slower per track on CPU than OpenVINO probably (plain MLAS CPU EP, no accelerator): the heavy ML itself is not where the saving lies.

## Takeaways for Harvesta

1. Free the engine between jobs: release the ORT session after each separation (or at least set `enable_cpu_mem_arena` off / use arena shrinkage after each Run and disable memory pattern), and keep one fixed pre-sized work pool. Traktor drops everything per job; our ORT arena plus OpenVINO compiled model staying resident is the most likely big part of the 1.9 GB RSS (activations for one 7.8 s segment dominate; weights are only 168 MB).
2. Cut work, not quality: overlap 5 %, no shifts, batch 1, IoBinding for zero-copy tensors, and use all physical cores (not logical) for intra-op threads. Test overlap 0.05 against 0.10 for audible seams before switching.
3. For the 4-Stem Deck memory, follow Traktor's file model: separate to a cache file once (stems as compressed AAC/Opus or 16-bit on disk) and play by streaming with a small read-ahead window per stem, instead of holding whole stems in RAM or separating live while the deck plays. Four stems at 16-bit stereo 44.1 kHz for a 6 min track are only about 250 MB, so the 1.9 GB is ORT/OpenVINO, not the stems.

## Open items (not traced)

Crossfade shape inside the overlap; the number of scheduler worker threads and whether jobs can overlap; read-ahead and ring sizes of the stem deck stream; the exact AAC encoder settings beyond the 24,000 bytes/s attribute (MF's AAC MFT, profile defaults).
