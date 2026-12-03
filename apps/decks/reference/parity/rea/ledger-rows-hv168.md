# Ledger rows: the HV-168 cue-stab study, Phase 1 (DEV3)

One row per source read. These are behaviour facts only: no code was copied into Harvesta. Agreements are from reference/requirements/specs/vendor-code-review.md (on branch v0.5) and send-back-ledger.md. Packaging merges these rows into the main ledger together with the study.

| vendor | what | file/address | date | agreement |
|---|---|---|---|---|
| Mixxx | Phase seek at play start, the beat-match position, the sync rate trim (±5 % cap, 1 %-of-a-beat dead zone, the 20 % threshold, the slew limit) | vendor-src/mixxx/src/engine/controls/bpmcontrol.cpp | 2026-11-17 | Mixxx (yes) |
| Mixxx | Cue modes (CDJ, Denon, CUP), the cue and hot-cue preview, release back to the cue | engine/controls/cuecontrol.cpp | 2026-11-17 | Mixxx (yes) |
| Mixxx | Rate path and its range (sync not capped by the slider) | engine/controls/ratecontrol.cpp | 2026-11-17 | Mixxx (yes) |
| Mixxx | Synced start kept inside a loop, loop turned off on a seek out of it | engine/controls/loopingcontrol.cpp | 2026-11-17 | Mixxx (yes) |
| Mixxx | Choice of the sync target | engine/controls/enginecontrol.cpp | 2026-11-17 | Mixxx (yes) |
| Mixxx | Per-deck Quantize (default on) | engine/controls/quantizecontrol.cpp | 2026-11-17 | Mixxx (yes) |
| Mixxx | When Key Lock applies | engine/controls/keycontrol.cpp | 2026-11-17 | Mixxx (yes) |
| Mixxx | Seek queue, phase seek only when not paused, keylock rules | engine/enginebuffer.cpp | 2026-11-17 | Mixxx (yes) |
| Mixxx | Leader and follower choice, phase request on sync and scratch release, half/double BPM | engine/sync/enginesync.cpp, synccontrol.cpp, enginesync.h, syncable.h | 2026-11-17 | Mixxx (yes) |
| Mixxx | Cue mode and sync-lock algorithm preferences | preferences/dialog/dlgprefdeck.cpp | 2026-11-17 | Mixxx (yes) |
| Native Instruments | Strings only, no code read: Loading.Advanced.CueToMarker, Transport.Synchronize.Start, Transport.Loops.PhaseSyncOnExit, Transport.SyncMode, Transport.MasterQualified, Transport.OnAirDecksMaster, AVCupMode, AVSyncMode, QuantizeControl, onTrackAutoGrid, the class names CueControl, CueQuant, QuantizedActionWrapper | Traktor Pro 4.exe 4.4.1, file offsets 51831272, 51831400, 51831952, 51833504, 51833640, 51833672, 566407050, 566418538, 52064496, 565261859 | 2026-11-17 | NI blanket |
| Native Instruments | TP4 manual: BeatSync and TempoSync, CUP, QUANT, Load markers | reference/manuals/Traktor-Pro-4-Manual-English.txt (about lines 762, 1130, 1714-1728, 2529-2533, 6738, 6794-6805, 6879) | 2026-11-17 | NI blanket |
| AlphaTheta (Pioneer DJ) | Public pages: rekordbox Beat Sync and Quantize, CDJ-3000 forum reports | rekordbox manual (search snippets), community.pioneerdj.com posts | 2026-11-17 | yes |
| Serato | Public pages: Smart and Simple Sync on CUE, Quantize, Snap to Beatgrid | support.serato.com (snippets), djtechtools.com (2014) | 2026-11-17 | yes |
| inMusic (Engine DJ) | Public forum: CUE not quantized, sync on CUE | community.enginedj.com posts | 2026-11-17 | yes (16 Nov) |
| Deep Symmetry | beat-link source, read only: play states, sync, master and BPM-only flags, master handoff, the virtual CDJ's sync (README, CHANGELOG, CdjStatus.java, VirtualCdj.java, Beat.java, BeatFinder.java, DeviceUpdate.java). Downloaded with the user's OK: https://github.com/Deep-Symmetry/beat-link, a shallow clone at commit 1483c00, 3.4 MB, in C:\HvCapture\hv168\downloads\beat-link-src\ | github.com/Deep-Symmetry/beat-link @1483c00 | 2026-11-17 | Deep Symmetry (cleared 16 Nov) |
| inMusic (Engine DJ) | The Engine DJ User Guide v5.3.0: Sync Mode, Cue/Loop Quantization, Paused Hot Cue Behavior, Key Sync Mode (Strict and Fuzzy), Key Lock. Downloaded with the user's OK: https://cdn.inmusicbrands.com/engine/53/Engine%20DJ%20-%20User%20Guide%20-%20v5.3.0.pdf, 9,049,263 bytes, sha256 starts 73c5f952, in C:\HvCapture\hv168\downloads\enginedj-guide\ | pages 7, 13, 19, 40-41 | 2026-11-17 | yes (16 Nov) |
| VirtualDJ | Public manual and forum: Smart Play, Sync, CUE | virtualdj.com manuals and forums | 2026-11-17 | none: manual-only |
| Algoriddim (djay) | Public manual and forum: Quantize on cues, keep sync | help.algoriddim.com, community.algoriddim.com | 2026-11-17 | none: manual-only |

## HV-126 (recording tracklist), desk

| vendor | what | file/address | date | agreement |
|---|---|---|---|---|
| Mixxx | The CUE file next to a recording: format, the loudest-audible-deck rule polled every 2 s, naming, split files | vendor-src/mixxx/src/engine/sidechain/enginerecord.cpp 1-436, recording/defs_recording.h, recording/recordingmanager.cpp, preferences/dialog/dlgprefrecord.cpp 1-125, mixer/playerinfo.cpp 15-40, engine/sidechain/enginesidechain.h (grep) | 2026-11-17 | Mixxx (yes) |
