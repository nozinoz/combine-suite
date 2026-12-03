# HV-084: stems speed trial (mini PC, 11 Nov 2026)

How it was run:
- **Machine:** the mini PC (AMD Ryzen 9 8945HS: 8 cores, 16 threads, all the same kind). No downloads; the existing ONNX Runtime and HT-Demucs files only.
- **Code:** branch `hv084-stems-bench`. The settings are switched by `HARVESTA_BENCH_*` variables that exist only on this branch. The gig build (v0.5, rc.32) is untouched.
- **Speed test material:** Bumpy (2:21, an NI demo test copy), Standard mode. Speed is given as × real time: 3.5× means a 3-minute song takes about 51 s.
- **Quality checks:**
  - every setting's stems are compared with the current setting's stems (at 170 dB or more they are the same stems);
  - the overlap settings are also scored against the true stems of the MUSDB test clips (see "Overlap").
- **Run-to-run noise:** about ±4% (the current setting four times: 3.26×, 3.36×, 3.51×, 3.48×).

## Results

| Setting | × real time | Stems vs today's |
|---|---|---|
| **Today's setting** (14 threads, below-normal priority) | 3.26–3.51 | – |
| Normal priority, EcoQoS off | 3.51 | identical |
| Below-normal priority, EcoQoS off | 3.50 | identical |
| EcoQoS on (below or normal) | 3.31–3.32 | identical (about 6% slower) |
| 16 / 12 / 8 / 6 threads | 3.50 / 3.45 / 3.53 / 3.48 | identical |
| 4 threads | 3.26 | identical |
| 2 / 1 threads | 2.35 / 1.48 | identical |
| Inter-op threads 2 or 4 | 1.85–1.87 | identical (**about half the speed**) |
| Thread spinning off | 3.74 | identical (**about 7% faster**) |
| **Spinning off + 8 threads** | **3.70–3.78** | identical |
| Spinning off + 4 threads | 3.27 | identical |
| 8 physical cores only (8 threads) | 3.73 | identical |
| 6 physical cores (6 threads) | 3.34 | identical |
| 4 physical cores (4 threads) | 2.91 | identical |
| **4 cores with their second threads (4C/8T proxy), 8 threads, spinning off** | **3.06** | identical |
| 4C/8T proxy, 6 threads | 2.83 | identical |
| Overlap 0.15 / 0.1 / 0 | 3.90 / 4.09 / 4.47 | **different stems** (see below) |

### Overlap

The MUSDB test clips are 7 s long, shorter than one model segment (7.8 s), so they never get split into chunks and cannot show what overlap does. Their scores did not move (mean of the medians 8.146 → 8.154–8.156 dB).

For a fair test, 48 clips were joined into six 56-second pieces, with their true stems joined the same way:

| Overlap | Median SDR (drums / bass / other / vocals) | Mean | Time |
|---|---|---|---|
| **0.25 (today)** | 9.62 / 6.28 / 4.54 / 7.90 | 7.08 | 99.5 s |
| 0.2 | 9.38 / 6.26 / 4.81 / 7.99 | 7.11 | 91.1 s |
| 0.15 | 9.40 / 6.50 / 4.63 / 8.03 | 7.14 | 91.3 s |
| 0.1 | 9.36 / 6.30 / 4.43 / 7.84 | 6.98 | 82.9 s |
| 0 | 8.98 / 6.18 / 4.32 / 7.80 | 6.82 | 74.4 s |

Each stem moves by up to ±0.25 dB with no consistent winner (drums lose 0.2 dB at 0.15–0.2), so **every lower overlap fails the 0.05 dB bar.** It stays at 0.25.

### Not tried

- **Batch size:** the exported model takes one segment at a time. A batched model needs a fresh export, which the local tools can do with no download. On a CPU, batching usually gains little, so it was left out.
- **P-cores against E-cores:** this mini PC has only one kind of core. Limiting the work to fewer cores (the table) is the nearest stand-in.

## Proposal (no default changed)

1. **Turn ONNX Runtime's thread spinning off.** Identical stems and about 7% faster. The waiting threads also stop burning CPU, which is kinder to the decks.
2. **Threads = the number of physical cores** (8 here), not logical processors minus 2 (14 here). The same speed, and the second threads stay free for the audio and the screen.
3. **Keep below-normal priority** (costs about 2% at most when idle, protects the decks) and **EcoQoS off** (on costs about 6%).
4. **Keep overlap at 0.25.** Never use inter-op threads.

Together: about **3.7× real time instead of 3.4×** on the mini PC, with the same stems.

## Predictions (to confirm with the user's OK)

- **Carbon** (i7-1260P, 4P+8E): measured 282 s for Bumpy (0.50× real time) on 9 Nov. With the proposal, expect about **0.53–0.55× real time**, so a 3-minute song takes about 5½ minutes. The gain is small because the laptop's cores, not the settings, are the limit.
- **4-core / 8-thread laptop (HV-086 minimum spec):** on the mini PC, 4 cores with their second threads run at 3.06× against 3.5× for all 16. Fewer cores costs only about 12%; the speed of each core decides. A 2018 i5-8250U-class laptop is roughly 1.5–2× slower per core than the Carbon. So expect about **0.25–0.35× real time**: a 3-minute song takes 9–12 minutes.
  - On such a laptop, make the stems on a faster machine and carry them over with Export Stems / Import Stems.

## Why the adopted defaults measured 3.29× (11 Nov, evening)

Nothing in the code. The adopted defaults use 8 threads (one per physical core), with spinning off and EcoQoS off, as intended. In back-to-back runs this evening, the identical setting ran at anything from 3.10× to 3.63×. The trial's best setting itself ran at 3.24× and then 3.63×. The stems were identical every time. The mini PC was noisier this evening than during the trial (other sessions were running, and a Citrix installer ran at 18:12), so the 3.29× was one run on a slower moment, not a regression. `tools/stems/why329.py` reruns the check.

## GPU runtimes: OpenVINO stays, DirectML is removed (11 Nov, evening)

The user's OK: "both , compare them then remove the one thats not required". Downloaded to the mini PC only, in `C:\HvTools\gpu-rt`, outside the repo:

| What | Source | Size |
|---|---|---|
| `onnxruntime-directml` 1.24.4 (cp313, win_amd64) | pypi.org, sha256 2f1031cb… | 25.1 MB |
| `onnxruntime-openvino` 1.24.1 (cp313, win_amd64) | pypi.org, sha256 434bf49a… | 13.7 MB |
| `openvino` 2025.4.1 runtime (the version the OpenVINO wheel needs on Windows) | pypi.org, sha256 a28eef35… | 41.8 MB |

Only the DLLs were taken from the wheels; nothing was installed. On the bench branch, `HARVESTA_BENCH_ORT` names the runtime's folder and `HARVESTA_BENCH_EP` picks the runtime.

| Runtime | × real time (Bumpy, 2 runs) | Stems vs the CPU's | MUSDB-7 median SDR (drums / bass / other / vocals), mean |
|---|---|---|---|
| CPU, adopted defaults | 3.30 / 3.57 | identical | 9.457 / 9.086 / 5.179 / 8.863, 8.146 |
| **OpenVINO on the CPU** | **5.64 / 5.53** | 77–83 dB (the same to the ear and the score) | **9.457 / 9.086 / 5.179 / 8.863, 8.146** |
| DirectML on the Radeon 780M | 6.04 / 6.02 | −17 to −23 dB: **wrong stems** | −23.3 |
| OpenVINO on the GPU | — | — | not available: OpenVINO's GPU mode works on Intel graphics only |

- **OpenVINO passes the 0.05 dB bar** (each MUSDB median is the same to 3 decimals) and is about **60 % faster**: a 3-minute song takes about 33 s instead of about 52 s.
- **DirectML fails**: its stems are not the song's stems. It was removed: its files are deleted and its switch is gone from the code. A fix was not attempted, because OpenVINO already wins on quality and works on any laptop's processor without a graphics chip.
- `tools/release.ps1` now also refuses DirectML, OpenVINO and TBB DLLs, alongside the models and onnxruntime.dll.

**Not done (needs the user's OK):** making OpenVINO Harvesta's default runtime. That means shipping 22 DLLs (about 90 MB) privately next to the models and adding a CPU fallback when they're missing. The low-spec Yoga (Intel) is where it would matter most, and should be measured there.

## OpenVINO adopted (11 Nov, late evening)

The user's OK, relayed by Reqs: "Yes, adopt it".

How it works:
- The stems separation now uses OpenVINO's ONNX Runtime from `%APPDATA%\Harvesta\models\openvino` (22 DLLs, 123 MB, private like the models).
- When that folder is missing, or the runtime won't load or start, it uses the plain runtime in `models` instead.
- `.gitignore` keeps the OpenVINO, TBB and DirectML DLLs out of git, and `tools/release.ps1` refuses them. Both are checked by tests.
- DirectML stays removed. The gig build (v0.5) is unchanged.

Checked on the mini PC (Bumpy, `tools/stems/adopt_check.py`):

| Run | Runtime used | × real time | Stems vs the CPU's |
|---|---|---|---|
| Default | openvino | 4.74 / 5.53 | 77–83 dB (as in the trial) |
| `HARVESTA_BENCH_EP=cpu` | cpu | 3.27 | identical |
| `models\openvino` holding a broken onnxruntime.dll | cpu (fallback) | 3.65 | identical |
