# iZotope Photon (Boris FX): research for stems

Added 20 Nov 2026. The user said Photon is a stem tool, that it is installed (they installed it themselves), and that the public page may be read. Sources: web search results (Boris FX's launch post, MusicRadar, DJ Mag, Mix, audioXpress and others, all dated mid-November 2026, some details differ between them) and a read-only look at the installed folder (file names, sizes and the installer's signature). Nothing was run, no account used, nothing decompiled. "Not stated" means the sources are silent. Nothing here is chosen: the user vets the ideas (IDEAS-REGISTER.md, "Added 20 Nov: iZotope Photon").

## What it is (from the launch coverage)
- Photon is the first product iZotope has made since Boris FX bought it (July 2026, per the coverage). A standalone app and an ARA2 plugin for stem separation and audio cleanup. It continues Boris FX's earlier SoundApp. Boris FX presents it as a companion to RX, not a replacement; RX 12 and Ozone 12 already carry some stem separation.
- 12 custom-trained models, run on the local GPU, with no upload to a cloud. One review says the models are downloaded at install or first use.
- Music separation: 4 stems (vocals, bass, drums, other). Drum separation: kick, hi-hat, snare, toms and cymbals as separate files (sources differ on whether that is five files or more). Also dialogue separation for several speakers, and denoising (wind, traffic, room).
- Access: free for active CrumplePop, Boris FX Suite or Vegas Pro Ultimate subscribers; price otherwise not stated here.

## What is installed here (read-only look)
Folder `C:\Program Files\BorisFX\iZotope\Photon` (391 MB, 491 files): the app `iZotope Photon 2027.exe`, a Python runtime (about 370 .py files), FFmpeg libraries, and GPU runtimes: DirectML, CUDA 12 and TensorRT-RTX (`tensorrt_rtx_1_1.dll`, 157 MB). Plus a VST3/ARA2 plugin (`Photon ARA2.vst3`) and a Boris FX licence tool. No model files are on disk yet (no .onnx, .pt or .bin), which fits models downloaded on first use. The installer is signed by Artel Software Inc. (Boris FX), product "Boris FX Hub".

## How it compares with ours
| | Harvesta today | Photon |
|---|---|---|
| Stems | 4 (HT-Demucs v4) | 4, plus a drum split into kit pieces |
| Hardware | CPU (OpenVINO), iGPU only as a bench switch | GPU first (DirectML, CUDA, TensorRT-RTX) |
| Models | one network, an optional vocal pass | 12 purpose-trained models |
| Where it runs | on the DJ's laptop, offline | on the local GPU, offline |
| Fits a live DJ app | Yes (child process, low priority) | A studio tool; no live use stated |

## Notes for us
- The GPU route is the same question as the iGPU bench already on the HV-142 list. Photon shows a shipping product relying on DirectML and TensorRT; the Yoga is DirectX 12 only and has no NVIDIA GPU, so TensorRT and CUDA would not help there.
- Agreement: SETTLED. The user (20 Nov, verbatim): "this was issued to me by product management team at Boris to see what we can do with it.   and they confirmed that our original open agreement carries over for this project.  they have signed on for this project to uncover emerging  market  ideation". So Photon was issued to the user by Boris FX's product management team, the original open agreement carries over, and Boris FX has signed on to the project. Study, testing and reverse engineering of Photon are covered, with the usual send-back at milestones through the commercial manager (specs/send-back-ledger.md).
- Not stated anywhere I read: model names, architecture, accuracy figures, speed per minute of song.

## Models found, 20 Nov (the user pointed at `C:\Program Files\iZotope`)
That folder is **Ozone 12** (installed 13 Nov; 3 GB, about 1,500 files, the main plug-in plus about 20 module plug-ins), not Photon. It holds three stem models, read-only look: `vocals-small_sanitized.npz`, `drums-small_sanitized.npz` and `bass-small_sanitized.npz` in `Ozone 12\Resources` (26,261,516 bytes each, repeated in the Master Rebalance, Bass Control and Clarity module folders). Each is a NumPy archive of 27 arrays that include `FFT_SIZE`, `STFT_MASK_EPSILON` and `SIR_REGULARIZER`, which reads as a small spectral mask network per stem; "other" would be what is left. The engine is the 579 MB `iZOzone12Core.dll`. These are Ozone's built-in separators (Master Rebalance, Stem EQ); they are not Photon's 12 models. Photon's own model files are still not found on this PC.
Unmeasured: speed and quality. At 26 MB per stem they are far smaller than HT-Demucs (about 300 MB), so they are a candidate for the FAST live tool (the user's gig goal), to be benched, not assumed.

## Status, 24 Nov (V2.0 REQ, before a context clear)
- Photon itself: installed on the mini PC only as of the last confirmation this chat had (20-23 Nov); per Strategy's 24 Nov handoff message, Photon is now also installed on the Yoga, which was the blocker for Yoga-comparable bench numbers. This chat has not itself re-verified that install or run a Yoga bench on it — the next session (or Packaging) should confirm the install and run the black-box app bench (approved) for Yoga-comparable numbers, same methodology as reference/research/stems/photon-bench-harness-2026-11-23.md (prep/scoring scripts, not yet run).
- Ozone MLP re-implementation vs rough-Instant like-for-like bench (HV-190, owned on BACKLOG.md by V1+ REQ; see reference/research/stems/ozone-small-bench-2026-11-23.md and ozone-bench/ scripts): first 14 of 50 MUSDB18-HQ tracks scored and pushed (commit 9b96a21); DEV4 (Packaging's branch claude/hv059-fx-fit-eb27a4) was continuing to score the remaining 36 in the background as of this chat's last status check — status not re-confirmed by this chat since.
- StemWave 33-catalogue-model bench on the Carbon: PARKED per the user's "drop it for now" (23 Nov). Work was mid-setup: a 6-model shortlist (htdemucs_6s, model_bs_roformer_ep_368, UVR-MDX-NET-Voc_FT, UVR_MDXNET_KARA_2, UVR-DeEcho-DeReverb, UVR-DeNoise-Lite; MDX23C optional 7th) was downloaded/checksum-matched to C:\HvTest\stemwave-test and loaded OK (9 models total with 3 copied from the mini PC), but work\registry.json was never fully written and no separation/scoring/listening ran. No further action unless the user (via Strategy) re-authorizes it.
- Owner going forward: stems engine selection (which engine ships as the fast-live vs highest-quality-prep choice in Settings) is V2.0 REQ's/suite-spec remit; the physical bench runs themselves are Packaging/DEV4's, steered by Strategy for priority and timing.
