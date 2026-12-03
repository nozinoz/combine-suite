# Ledger rows: the HV-129 key-match desk work (DEV3)

These are behaviour facts only. No code was copied into Harvesta. Packaging merges these rows into the main ledger.

| vendor | what | file/address | date | agreement |
|---|---|---|---|---|
| Mixxx | sync_key: the target deck, the heard key with cents, no change to keylock, unknown key does nothing | vendor-src/mixxx/src/engine/controls/keycontrol.cpp 1-486 | 2026-11-17 | Mixxx (yes) |
| Mixxx | the nearest compatible key within ±2 semitones, the relative key when modes differ | src/track/keyutils.cpp 180-200, 280-345, 580-800 | 2026-11-17 | Mixxx (yes) |
| Mixxx | the choice of sync target | src/engine/controls/enginecontrol.cpp 85-117, src/engine/sync/enginesync.cpp 520-580 | 2026-11-17 | Mixxx (yes) |
| Mixxx | the keylock modes, pitch and keylock in the engine, reset pitch on load | src/engine/defs_keylock.h, enginebuffer.cpp 915-1000, mixer/basetrackplayer.cpp 688-712, preferences/dialog/dlgprefdeck.cpp, controllers/controlpickermenu.cpp | 2026-11-17 | Mixxx (yes) |
| Native Instruments | TP4 manual: Key Lock, semitones, the Key knob, Persist Key, Resulting Key, key highlighting | reference/manuals/Traktor-Pro-4-Manual-English.txt | 2026-11-17 | NI blanket |
| AlphaTheta (Pioneer DJ) | Public pages: rekordbox Key Sync ("fuzzy keymixing", ±2 semitones) | digitaldjtips.com, rekordbox help (snippets) | 2026-11-17 | yes |
| Serato | Public pages: Pitch 'n Time Key Sync | serato.com blog (support returned 403) | 2026-11-17 | yes |
| inMusic (Engine DJ) | Engine DJ User Guide v5.3.0: Key Sync Mode (Strict, Fuzzy), the Lead deck, Key Lock. Downloaded with the user's OK from https://cdn.inmusicbrands.com/engine/53/Engine%20DJ%20-%20User%20Guide%20-%20v5.3.0.pdf, 9,049,263 bytes, sha256 starts 73c5f952, kept in C:\HvCapture\hv168\downloads\enginedj-guide\ | pages 7, 19 | 2026-11-17 | yes (16 Nov) |
| VirtualDJ | Public manual: Key Sync, Auto Match Key | virtualdj.com | 2026-11-17 | none: manual-only |
| Algoriddim (djay) | Public manual: key shift | help.algoriddim.com | 2026-11-17 | none: manual-only |
