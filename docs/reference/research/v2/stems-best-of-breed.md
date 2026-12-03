# Stem separation: best of breed (research, 17 Nov 2026)

Facts and options only. No keep or drop verdicts: the user vets the choices. Licences appear only as plain facts. Nothing in app/ was touched, nothing was downloaded or installed.

Marks: [P] primary source (paper, model card, vendor page, official repo); [S] secondary (press, forum, leaderboard of a hosting service); [R] our own repo or REA; [E] my estimate; [U] not found or not checked.

Not repeated here (read these first): `stems-models-runtimes.md` (model and runtime survey, 16 Nov), `stems-dj-apps-load.md` (how other DJ apps load and store stems), `parity/rea/stems-separator-efficiency.md` (Traktor REA), `djtoolbox-rea.md` (The DJ Toolbox stems). The vocal-model discrepancy in our own tests (HV-081) is being diagnosed by another team; this note only quotes published numbers.

## 1. Where Harvesta is today [R]

- HT-Demucs v4 (htdemucs, 4 stems, one network) on ONNX Runtime with OpenVINO, child process, 5 % overlap, whole song normalised; stems cached as 16-bit FLAC with TPDF dither (user decision); "Compact" mask format is the small alternative (about 16x smaller, about 1.7 dB less separation).
- Experimental "Vocal model": htdemucs_ft vocals specialist as a second pass; other = mix - drums - bass - vocals.
- Our numbers (HV-081): MUSDB 50 clips, Standard 8.15 dB mean (vocals 8.86); Vocal model 8.01 (vocals 8.40). Against Traktor 4 on 6 NI demo tracks: Standard 14.0, Traktor 12.4 (as given in the task; Traktor = the same htdemucs family per our REA).
- Stem Deck: per-stem volume, mute, filter, FX send, X1 mapping, NI `.stem.mp4` files (nistem.rs). Live "rough" split for instant use. Background jobs pause while a deck plays. Compiled-model cache shipped for 1.0.1.
- Not in the app (grep of app/src, 17 Nov): any acapella or instrumental shortcut.

## 2. DJ tools: what each does with stems

| Tool | Model (published) | Where / when | Stems | Quality controls | Storage | Evidence |
|---|---|---|---|---|---|---|
| Traktor Pro 4 | Our REA: htdemucs_cac, ORT 1.16.3 CPU, overlap 5 %, no shifts. NI says iZotope tech | Offline job per track, on the machine, CPU only | 4 (drums, bass, other, vocals) | Settings not exposed to the user; NI said a speed/quality control could come later | `.stem.mp4`, AAC | [R] [P] DJ TechTools |
| rekordbox 7.2.x | Not published | On the machine; analysis settings suggest an analysis pass plus real-time play; AlphaTheta does not use either word | 3 (vocal, inst, drums) or 4 (vocal, inst, bass, drums), chosen in Preferences | "STEMS Analysis Process: Prioritize sound quality" (needs a strong CPU; official list names i7 13th gen, Ryzen 7 5000 for 2 decks; i9 9th gen, Ryzen 7 7000 for 4 decks); multithread and "more memory" options for analysis | Not published | [P] rekordbox FAQ stems-7 |
| Serato DJ Pro 3.x | "In-house", not published | On the machine; "Analyze Stems" on load fills a Stems crate so play costs less CPU | 4 (vocal, melody, bass, drums) | Prepared stems advised below spec; min spec 6th-gen i5 / Ryzen 5 3000 with AVX | Extra files, format not published | [S] Digital DJ Tips; [S] Serato support snippets |
| VirtualDJ Stems 2.0 | Not published; neural net | On the machine. Setting `stemsRealtimeSeparation`: Always, On-Demand, Prepared, Reduced quality, Disabled. Real-time wants Nvidia RTX/high-end GTX, AMD RX, Intel Arc or Apple M1+; otherwise falls back to a fast lower-quality "stems 1.0" | 4 (vocals, melody/instruments, bass, drums); earlier engine 5 (kick, hi-hat) | The five-way setting above | Prepared files, about 4x the original size | [P] VirtualDJ manual; forum numbers in `stems-dj-apps-load.md` |
| djay Pro / Neural Mix | Built with AudioShake from Neural Mix 2.0 (djay Pro 5.0); earlier Core ML | Real time, on device; Apple Neural Engine on Apple hardware; Windows path not documented | 3, later 4 (vocals, harmonic, bass, drums) | Not published | None described | [S] DJ TechTools, Digital DJ Tips; [U] Windows detail |
| Engine DJ 4.2+ | Not published | Desktop only; hardware plays prepared stems (cannot render on the unit) | 4 (vocals, melody, bass, drums) | None published | Extra stem files; 5 GB free advised; Prime 4+ free, other units a one-time stems licence | [P] Engine DJ stems FAQ |
| Mixxx | None in the app | Playback of `.stem.mp4`, plus AIFF/MP3/Opus/WAV/WV stems; all stems must share codec, rate, stereo | 4 | "Still very resource-greedy"; real-time separation needs hardware acceleration and is only under discussion | NI format | [P] mixxx.org 2024-08-26 |
| The DJ Toolbox | HTDemucs ONNX (timcsy export, MIT per its code) in the browser, WebGPU or WASM; FAST = Spleeter 2-stem ONNX | In the user's browser; nothing uploaded (claim) | BEST 4 parts, FAST vocals + music | Self-check: parts must sum to the input, else redo on CPU | Opus 160 kbps in browser storage | [R] `djtoolbox-rea.md` |

## 3. Functions around the stems, by tool

All functions the sources describe, so the user can see more than model quality.

| Function | Who has it | Harvesta |
|---|---|---|
| Per-stem volume, filter, FX send on the deck | Traktor 4 [P] | Yes |
| Per-stem mute/solo pads on a controller (ACTIVE STEM mute or solo) | rekordbox, Serato, Engine, VirtualDJ [P] | Mute yes; solo mode not checked |
| STEM ISO: a mixer knob per stem volume | rekordbox [P] | Per-stem volume on screen and X1 |
| Per-stem effects as ready pads (STEM FX; Stems Echo pad FX; Vocal Echo, Vocal Reverb, Instrument Echo, Instrument Beat Grid) | rekordbox, Serato DJ Pro only, VirtualDJ [P] | FX send per stem only; no stem-specific pad FX |
| One-press acapella and instrumental | VirtualDJ pads, Serato (vocal pad plus instrumental button on hardware), Engine Prime 4+ [P] | None |
| Stem EQ modes on the mixer EQ (EZRemix, ModernEQ, Stems) | VirtualDJ [P] | None |
| 3 or 4 stem mode choice | rekordbox [P] | 4 only |
| 5 stems with kick and hi-hat | VirtualDJ earlier engine [S] | No |
| Auto-mute of the matching stem under a sample (StemSwap, 2025) | VirtualDJ [S] Digital DJ Tips | No |
| Stems into the sampler (single stem or set) | Mixxx 2.6 plan [P] | No |
| Prepared stems crate, batch prepare, pause/resume preparing | Serato, VirtualDJ, Engine, Traktor [P] | Background jobs and Preparation list (HV-084, HV-112); library-wide off by default |
| Quality tiers (fast fallback, normal, "prioritize quality") | VirtualDJ, rekordbox [P] | Planned: Instant / Live / Wait for full (HV-145); upgrade later (HV-173) |
| Real-time separation on weak hardware | None reliably; vendors advise preparing | Live rough split plus Live window mode |
| Dedicated accelerator | djay (Neural Engine), VirtualDJ (GPU) [S] | CPU via OpenVINO; iGPU not shipped |
| Remove stems from the collection / drive | Engine [P] | Planned in the track menu (HV-084) |
| Export stems (NI file) | Traktor files are NI format; Mixxx reads them [P] | NI `.stem.mp4` read and written |
| Sum-to-input safety check after a GPU run | The DJ Toolbox [R] | Not seen |
| Stem preview before loading (headphone cue) | Not found in any source read [U] | Not applicable |
| Vocal-clash flag from stems | Not in any tool read | Planned (V2-084, feature sweep 17) |

## 4. Open models: published numbers

MUSDB18-HQ test, SDR in dB. Paper numbers use the median-of-medians museval method. MVSep "Multisong" is a different, harder set that MVSep runs itself. Do not compare across columns. "Extra" = extra training songs.

### 4.1 Per-stem, from the SCNet paper table (arXiv 2401.13276) [P]

| Model | Extra | Mean | Drums | Bass | Other | Vocals |
|---|---|---|---|---|---|---|
| HT Demucs | none | 7.52 | 7.94 | 8.48 | 5.72 | 7.93 |
| HT Demucs (the released kind, 800 extra) | 800 | 9.00 | 10.08 | 10.39 | 6.32 | 9.20 |
| BSRNN | 1750 | 8.97 | 10.15 | 8.16 | 7.08 | 10.47 |
| SCNet (10.08 M params) | none | 9.00 | 10.51 | 8.82 | 6.76 | 9.89 |
| SCNet-large | none | 9.69 | 10.98 | 9.49 | 7.44 | 10.86 |
| SCNet | 235 | 9.25 | 10.78 | 9.21 | 6.84 | 10.17 |
| SCNet-large | 235 | 9.92 | 11.23 | 9.86 | 7.51 | 11.10 |
| Spleeter (baseline) | 2500 | 5.91 | 6.71 | 5.51 | 4.55 | 6.86 |

The HT-Demucs paper (arXiv 2211.08553) gives the 800-extra fine-tuned model 9.00 mean, vocals 9.20, and a sparse fine-tuned variant 9.20 mean, vocals 9.37 (that variant is not the public weights as far as I can tell [U]). SCNet paper: CPU inference 48 % of HT Demucs, single thread; SCNet trained only on MUSDB then tested on MoisesDB scored 10.33 mean, vocals 10.74, against HT Demucs 9.91 and 10.05.

Our 8.86 vocals sits below the paper's 9.20 for the same family; the other team's diagnostic covers why. Differences in clip choice and method are the first thing to check, not a model fault.

### 4.2 Vocals, from ZFTurbo's training repo (weights trained on MUSDB18-HQ only unless noted) [P]

| Model | Vocals MUSDB test | Vocals Multisong | Mean MUSDB test |
|---|---|---|---|
| MDX23C | 9.23 | 7.36 | 7.15 |
| DTTNet | 10.31 | 8.78 | 7.83 |
| SCNet Small | 9.90 | 8.27 | 9.03 |
| SCNet Large (starrytong) | 10.94 | 9.05 | 9.70 |
| SCNet XL IHF | 11.42 | 9.68 | 10.08 |
| BS Roformer | 11.08 | 9.19 | 9.65 |
| BS Conformer (medium) | 10.63 | 8.75 | 9.18 |

### 4.3 Vocals, MVSep leaderboard (Multisong, vocals SDR) [S, a hosting service's own list]

| Model | Vocals SDR |
|---|---|
| htdemucs | 8.18 |
| htdemucs_ft | 8.33 |
| htdemucs_6s | 8.17 |
| UVR-MDX-NET Voc_FT | 9.64 |
| SCNet / Large / XL IHF | 10.25 / 10.74 / 11.11 |
| MelBand Roformer (Kimberley Jensen; later community versions) | 11.01; 11.17 to 11.35 |
| BS Roformer (viperx; 2024.04; 2025.07) | 10.87; 11.24; 11.89 |
| BS Roformer 124 bands (2026.07) | 12.33 |
| Best ensemble (2025.06) | 11.93 |

Reading the two columns together, the same site puts htdemucs_ft about 0.15 dB above htdemucs on vocals, and the best RoFormer vocal models about 3 dB above both. Model sizes and times are not stated by MVSep. These are vocals-only specialist models; they do not give four stems.

Mel-Band RoFormer paper (arXiv 2310.01809, MUSDB18-HQ, no extra data) [P via search snippet]: vocals 11.21 (L=6) and 11.60 (L=9) against BS-RoFormer 10.78 and 11.02; its mean is lower than BS-RoFormer (9.64 vs 9.92 at L=6) because bass is weaker. It won the SDX'23 music-separation track as a system.

### 4.4 Model facts

| Model | Params / size | Speed and runtime facts | ONNX | Licence (plain fact) |
|---|---|---|---|---|
| htdemucs (4 stems) | about 42 M; ONNX 316 MB fp32, 166 MB fp16-weights | StemSplit card: 1.6 s per 7.8 s segment, 1.1 GB RAM on an M4 Pro CPU; Demucs README: CPU about 1.5x song length with defaults | Yes (StemSplit, kickvn, Intel OpenVINO IR) | Code MIT; repo archived 1 Jan 2025, fork at adefossez |
| htdemucs_ft | 4 networks, 1.26 GB ONNX | About 4x slower and 4 GB RAM (same card); README says 4x time | Yes (same card) | MIT |
| htdemucs_6s | 6 sources (adds piano, guitar) | Not given | Intel IR lists it | MIT; README says piano "not working great", guitar "okay" |
| SCNet small / large | 10.08 M / about 41 M (paper) | 48 % of HT-Demucs CPU time for small (paper); large near HT-Demucs size [E] | No public ONNX found [U]; export plausible, RNN may be awkward [E] | Code MIT (starrytong repo); weights: repo page states no weight licence |
| BS-RoFormer | About 72 M per stem (Moises-Light table) | Heavy; high overlap multiplies time (MVSep warns on overlap cost) | Not found for 4-stem; community vocal exports exist [U] | lucidrains code MIT; ZFTurbo training repo MIT; weight licences not stated on pages read |
| Mel-Band RoFormer | About 82 to 84 M | Kimberley Jensen README: chunk 8 s, num_overlap up to 8 suggested; training used about 40 GB VRAM | audiojs/mel-roformer, fp16 for GPU, 464 MB, vocals only (earlier note) | Kim's repo page shows no licence file; code paper MIT via lucidrains |
| MDX23C / UVR MDX-Net | Not checked | Older, below htdemucs on 4 stems; MDX vocal models near 9.6 on Multisong | ONNX is the native UVR format | UVR community weights: licence not read [U] |
| Spleeter | About 20 M | Fast, low quality | Yes (sherpa-onnx 2-stem) | MIT [U, not re-fetched] |
| Moises-Light (arXiv 2510.06785) | About 5 M per stem; "-S" 2 M | Claims parity with models up to 13x larger; MUSDB-HQ | No public weights found [U] | Paper CC BY-NC-SA 4.0; no code licence seen |
| Band-SCNet, RT-STT (causal) | 2.6 M, 0.38 M | 92 ms and 23 ms latency, mean SDR 7.79 and 5.17 | None found | Not checked |

Runtime facts that matter for the target laptop (from `stems-models-runtimes.md`, restated briefly): OpenVINO GPU runs FP16 on an Intel iGPU; DirectML does not support Demucs and leaves RoFormers on CPU in python-audio-separator; fp16 weights halve the file and do not change CPU speed or RAM; the sum of parts can be forced by "other = mix minus the rest".

## 5. Gap table

Size: S = days, M = 1 to 2 weeks, L = several weeks. "Depends on" names plan items.

| Function or quality item | Best tool or model | What Harvesta has | Gap | Size | Depends on |
|---|---|---|---|---|---|
| Vocal quality | RoFormer vocal models (Multisong 11 to 12.3) and SCNet (10.3 to 11.1) against htdemucs 8.2 to 8.3 | htdemucs, 8.86 vocals on our clips; ft pass tested as lower | About 2 to 4 dB published, on the vocals stem only | L | ONNX export and bench (HV-142 item 2); a vocal-only second-pass slot (HV-145 Experimental line) |
| Four-stem quality at lower cost | SCNet small: same mean SDR as htdemucs, 48 % CPU time (paper) | htdemucs | Possibly 2x faster, same quality; unmeasured on the Yoga | M to L | ONNX export; HV-142 gate (SDR within 0.2 dB) |
| Re-separation upgrade | rekordbox "Prioritize sound quality"; VirtualDJ five-way mode | HV-145 and HV-173 planned | Not built | M | HV-173 |
| Acapella / instrumental one press | VirtualDJ, Serato, Engine | None | Missing function | S | Stem Deck controls exist |
| Stem EQ modes on the mixer | VirtualDJ | None | Missing | S | X1 mapping |
| Stem-specific effect pads | VirtualDJ, Serato, rekordbox | FX send per stem only | Missing presets | S to M | Deck FX |
| 3-stem mode | rekordbox | 4 only | Small | S | Stem Deck |
| StemSwap under samples | VirtualDJ 2025 | None | Missing | M | Sampler (V2-097 area) |
| GPU or NPU use | VirtualDJ GPU; djay Neural Engine | CPU; "ov-gpu" bench switch exists | Not shipped; speed unknown | M | HV-142 item 1 |
| Memory for 4 Stem Decks | Traktor and Mixxx stream compressed files | Whole stems decoded at load; chunked decode in 1.0.1; streaming planned 1.1 | Partly closed | M | HV-142 item 4, HV-153 |
| Sum-to-input check for a new device or model | The DJ Toolbox | None seen | Missing guard | S | Any iGPU or new-model work |
| Number of stems | VirtualDJ earlier engine 5 (kick, hi-hat); Demucs 6-source | 4 | Option only | M | New model |
| Mask-free lossless cache | None documents one | 16-bit FLAC | Ahead of peers | none | - |

## 6. Options for the vocal quality question

No verdict. Speed and memory are for the Yoga class (Intel iGPU, 8 GB RAM, CPU path), all [E] unless stated; the Yoga has not run any of them.

| # | Option | Expected gain (published) | Speed / memory on the Yoga [E] | Risk | Evidence strongest for |
|---|---|---|---|---|---|
| A | Keep htdemucs; tune only: overlap, optional shifts or Traktor's phase-inversion knob | None to small; Demucs README warns shifts multiply time | Shifts 2x time per shift; same memory | Low | Published: shifts are a known quality-for-time dial; our own number not measured |
| B | htdemucs_ft vocals specialist (what the Vocal model does) | +0.15 (MVSep) to +0.4 (StemSplit median 8.8 to 9.19) published | Second pass: about +1 network run per segment; model 316 MB | Our test showed -0.46 dB; diagnostic pending | Published gain is small; our result is the opposite |
| C | SCNet small or large as the 4-stem engine, replacing htdemucs | Vocals 9.89 to 10.86 (paper, no extra data) against htdemucs 9.20; Multisong 10.25 to 10.74 against 8.18; mean equal or higher | Small about half the CPU time (paper), under 1 GB; large near htdemucs cost | Needs ONNX export; no public ONNX; MUSDB-only weights are public; weaker on training data breadth (paper's MoisesDB test favours it) | Paper with a full per-stem table, MVSep and ZFTurbo repeat the ranking |
| D | SCNet or RoFormer only for vocals, as a second pass; others from htdemucs | Vocals 10.2 to 12.3 (Multisong) against 8.2 | RoFormer: 72 to 84 M parameters, 8 s chunks, several overlaps; likely several times slower than htdemucs on CPU, 1 to 2 GB while running; runs as a background or "upgrade later" job only | Export and CPU speed unknown; bass/drum bleed after "other = mix - rest" must be checked | Leaderboards show the largest vocal gains here; fits HV-173 ("redo at Full when idle") and HV-145's Experimental slot |
| E | Mix of models in one job (htdemucs plus a vocal specialist, ensemble) | MVSep best ensemble 11.9 on Multisong, little over the best single model | Sum of both | Highest | Gains over the best single are small on the same board |
| F | Wait for a small modern model (Moises-Light, Band-SCNet) | 9.96 mean at about 5 M per stem (paper claim) | Lowest | No public weights found | Paper only |

## 7. What would be measured next (suggestion only)

Same protocol as `stems-models-runtimes.md` section 6, with vocals-only SDR reported next to the mean, and the output summed check from section 5. Run C and D on the Yoga with decks idle and with half the cores, DJ power mode on.

## Sources

- Demucs README (licence MIT, archived, CPU 1.5x, ft 4x): https://github.com/facebookresearch/demucs
- HT Demucs paper: https://arxiv.org/abs/2211.08553
- SCNet paper (tables read from the PDF): https://arxiv.org/abs/2401.13276 ; code https://github.com/starrytong/SCNet
- Mel-Band RoFormer: https://arxiv.org/abs/2310.01809 ; BS-RoFormer: https://arxiv.org/abs/2309.02612 ; https://github.com/lucidrains/BS-RoFormer
- Kimberley Jensen Mel-Band vocal model: https://github.com/KimberleyJensen/Mel-Band-Roformer-Vocal-Model
- ZFTurbo training repo and pretrained list: https://github.com/ZFTurbo/Music-Source-Separation-Training and https://github.com/ZFTurbo/Music-Source-Separation-Training/blob/main/docs/pretrained_models.md
- MVSep algorithms and leaderboards: https://mvsep.com/en/algorithms
- Moises-Light: https://arxiv.org/abs/2510.06785
- StemSplit htdemucs ONNX card (MIT; sizes, speed, RAM, vocals 8.8 and 9.19): https://huggingface.co/StemSplitio/htdemucs-onnx
- rekordbox stems FAQ: https://rekordbox.com/en/support/faq/stems-7/ ; Digital DJ Tips: https://www.digitaldjtips.com/rekordbox-v7-2-8-adds-4-stem-separation-new-cloud-setup-wizard/
- Serato: https://support.serato.com/hc/en-us/articles/5700968326927-Stems-Overview ; https://www.digitaldjtips.com/real-time-stems-separation-comes-to-serato-dj-software/
- VirtualDJ manual: https://virtualdj.com/manuals/virtualdj/interface/stems2.html ; StemSwap: https://www.digitaldjtips.com/virtualdj-2025-stemswap-sampler/ ; https://virtualdj.com/stems
- djay: https://djtechtools.com/2023/12/06/algoriddims-djay-pro-5-0-is-here-hyper-fast-stem-separation-flexible-beat-grids ; https://www.audioshake.ai/post/algoriddim-djaypro-neural-mix
- Engine DJ stems FAQ: https://support.enginedj.com/support/solutions/articles/69000862792-engine-dj-4-2-stems-faq
- Mixxx stem mixing: https://mixxx.org/news/2024-08-26-STEM-Mixing
- Traktor Pro 4: https://djtechtools.com/2024/07/17/traktor-pro-4-generate-stem-separated-tracks-from-your-library-in-this-new-update/
- Our files: `stems-models-runtimes.md`, `stems-dj-apps-load.md`, `parity/rea/stems-separator-efficiency.md`, `djtoolbox-rea.md`, BACKLOG HV-081, HV-142, HV-144, HV-145, HV-173.

Gaps: no rekordbox, Serato or Engine model detail; no per-stem SDR for HT-Demucs ft or htdemucs_6s from a primary source; no speed measurement of any model on the Yoga; UVR and Spleeter licences not re-fetched; some leaderboard rows are a hosting service's own models trained on unstated data.
