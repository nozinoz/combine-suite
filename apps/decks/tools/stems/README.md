# HV-081 stems: HT-Demucs for private use

The user's OK (9 Nov 2026, relayed by Reqs): "Use HT-Demucs for better quality. I accept the
unclear weights licence for my own private use; never put it in a public release. OK to download
what it needs on the mini PC."

## Rules

- The model files (`*.onnx`), Meta's checkpoints (`*.th`) and `onnxruntime.dll` live only in
  `%APPDATA%\Harvesta\models`. They never go in git (.gitignore), app assets, the exe, the
  installer or a harvesta-releases upload. `tools/release.ps1` refuses any of them, and any exe
  over 100 MB.
- Harvesta runs without them: stems are then unavailable. The code is behind the `stems` cargo
  feature (`app/src/stems.rs`).
- They may be copied to the research laptop (the Carbon). The offline gig laptop is never
  touched by Dev; the user copies the folder by hand.
- The conversion is our own, from Meta's official checkpoint. No Mixxx (GPL) code or files.

## Files

| File in `%APPDATA%\Harvesta\models` | From | Size |
|---|---|---|
| `htdemucs.onnx` | Meta's htdemucs (`955717e8-8726e21a.th`), exported by `export_htdemucs.py` | 174 MB |
| `htdemucs_ft-3.onnx` | htdemucs_ft's vocal specialist (`04573f0d-f3cf25b2.th`), the same export | 174 MB |
| `onnxruntime.dll` | Microsoft's ONNX Runtime 1.31.1, taken from the `onnxruntime` pip wheel | 19 MB |
| `openvino\` (22 DLLs) | OpenVINO's ONNX Runtime 1.24.1 and the OpenVINO 2025.4.1 runtime, from the `onnxruntime-openvino` and `openvino` pip wheels (HV-084: about 60 % faster on the mini PC's CPU) | 123 MB |
| `msvcp140.dll`, `msvcp140_1.dll`, `vcruntime140.dll`, `vcruntime140_1.dll`, in `models` and again in `models\openvino` | Microsoft's Visual C++ runtime 14.51, copied from the mini PC's Windows (HV-086: the Yoga's own 14.29 made ONNX Runtime crash). The user's OK: "Yes, ship them". Private like the rest of the folder | 1 MB |

To make them again (needs the conversion tools below):

```
python export_htdemucs.py %APPDATA%\Harvesta\models htdemucs
python export_htdemucs.py %APPDATA%\Harvesta\models htdemucs_ft 3
python check_onnx.py %APPDATA%\Harvesta\models\htdemucs.onnx
```

`check_onnx.py` runs one segment through the ONNX core with the STFT done in NumPy (the reference
for `stems.rs`) and compares it with Demucs itself. On 9 Nov the RMS difference was 6e-5 relative,
and the stems summed to the mix within 0.02 dB.

## Download log (mini PC, 9 Nov 2026)

| What | Source | Size |
|---|---|---|
| torch 2.15.0+cpu and its deps (sympy, networkx, jinja2, mpmath, setuptools, markupsafe, filelock, fsspec) | download.pytorch.org/whl/cpu, pypi.org | 126.6 MB + ~10 MB |
| numpy, einops, julius, pyyaml, onnx 1.23.2, onnxruntime 1.31.1, onnxscript, onnx_ir, ml_dtypes, protobuf, flatbuffers, packaging, tqdm, colorama | pypi.org | ~40 MB |
| demucs 4.1.0, openunmix 1.3.0 (code only, `--no-deps`) | pypi.org | 0.14 MB |
| htdemucs checkpoint `955717e8-8726e21a.th` | dl.fbaipublicfiles.com (Meta) | 80.2 MB |
| htdemucs_ft checkpoints `f7e0c4bc`, `d12395a8`, `92cfc3b6`, `04573f0d` (4 specialists) | dl.fbaipublicfiles.com (Meta) | 4 × 80.2 MB |
| Rust crates `ort` 2.0.0-rc.15, `ort-sys`, `ndarray` 0.17, `matrixmultiply`, `rawpointer` | crates.io | < 2 MB |
| Rust crate `flacenc` 0.5.1 and its deps (seq-macro, generic-array, md-5, hash32, crc, crc-catalog, heapless, built, block-buffer, digest, crossbeam-channel, crypto-common, byteorder) | crates.io | < 1 MB |

The tools are in a throwaway venv, `C:\HvTools\stems-venv`, with the checkpoints in
`C:\HvTools\torch-home`. Both are removed once the export is settled.

## Step 2 (9 Nov 2026): the job and the store

`app/src/stems.rs`, feature `stems`:
- `prepare` loads the song as a deck does, takes it to 44.1 kHz, separates it, and brings the
  stems back to the song's rate.
- **Modes:** "standard" is HT-Demucs alone. "vocal-model" adds a second pass with the vocal
  model, and its vocals replace HT-Demucs'. One model is in memory at a time.
- **Other:** in both modes it is the mix less drums, bass and vocals, so the four stems add up
  to the song.
- **A failed segment** is logged and run once more; a second failure ends the job with the
  message.
- **The store:** `%APPDATA%\Harvesta\Stems\<path hash>-<mode>\` holds four 16-bit FLACs and
  `stems.txt` (the song's path, size, modified time, the mode, the model version and the
  length). An entry is written in a `.part-<pid>` folder and renamed into place when complete.
- **ONNX Runtime's memory arena is off:** with it, a 2:21 song peaked at 8.4 GB of memory, and
  one run failed for want of memory; without it, 2.9 GB.

| Bumpy (141 s), mini PC, 16 threads | Time | × real time | Peak memory | Stems summed vs song |
|---|---|---|---|---|
| standard | 43.6 s | 0.31 | 2.93 GB | 0.000 dB, residual -81.8 dB (16-bit) |
| vocal-model | 85.7 s | 0.61 | 3.13 GB | 0.000 dB, residual -81.8 dB |

A store entry for 141 s is 41-42 MB, about 105 MB for 6 minutes.
