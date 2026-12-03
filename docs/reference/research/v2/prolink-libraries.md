# Pro DJ Link open-source libraries: survey and hands-on test

Date: 2026-11-16. Feeds V2-098 (CDJ <-> engine bridge), V2-100 (Crate serves tracks/metadata to CDJs), V2-099 (CDJs as controllers).
Clones live in `...\scratchpad\prolink\<name>` (outside the repo). Licences are recorded as facts only; per the standing rule no licence-driven advice is given.

## 1. Test environment and what could / could not be run

Installed: node 24.18, npm 11.16, Python 3.13, cargo 1.99.1 (windows-gnu), git. NOT installed: java, go, clojure, maven. So **Java (beat-link, beat-link-trigger, dysentery, crate-digger) and Go (prolink-go, EngineX-OS, OpenProLink) projects were read, not built**.

Rust builds needed WinLibs `dlltool` first on PATH (the `~/.cargo/bin/dlltool` shim is broken). Anything depending on vendored OpenSSL/SQLCipher (alphatheta-connect-rs, rbl-link) fails in `openssl-sys` here because of the msys perl `Configure` step (environment issue, not a code defect).

Side effect to know about: the first `cargo test` in usr-ein/prolink honoured its `rust-toolchain.toml` and rustup downloaded toolchain `1.97.1-x86_64-pc-windows-gnu` into `~/.rustup` (user-level, not system-wide; I then forced `RUSTUP_TOOLCHAIN=stable`). Delete it with `rustup toolchain uninstall 1.97.1-x86_64-pc-windows-gnu` if unwanted.

Network safety: nothing was broadcast, no virtual CDJ or announce was started. Only offline unit tests, corpus replays and loopback client-vs-server tests ran. Harvesta repo untouched except this file.

## 2. Summary table

| Library | Lang | Licence | Stars | Last real commit | CDJ-3000 | Role | Built/tested here |
|---|---|---|---|---|---|---|---|
| Deep-Symmetry/beat-link | Java | EPL-2.0 | 302 | 2026-10-27 (v8.0.0 2025-07; 8.1.0-SNAPSHOT) | Yes (abs pos, 3-band wf, loops, no-analysis tracks), Opus Quad, XDJ-AZ, DJM-V10 6ch | Consumer + virtual CDJ + control | No (no JDK) |
| Deep-Symmetry/dysentery (djl-analysis) | Clojure + AsciiDoc | EPL-1.0 | 271 | 2026-10-26 | Documented (0x0b abs pos, CDJ-3000 quirks) | THE protocol spec (274 KB docs) | docs read |
| Deep-Symmetry/beat-link-trigger | Clojure | EPL-2.0 | 735 | 2026-11-02 | Yes, via beat-link | App, not a library | No |
| evanpurkhiser/prolink-connect | TypeScript | MIT | 118 | code 2022-10 (v0.11.0), CI-only since | No abs pos, no tempo master | Consumer + dbserver/NFS client | npm install OK, 56/56 vitest pass |
| evanpurkhiser/prolink-go | Go | MIT | 87 | code 2022; CI only 2026 | No | Consumer, status + artwork only | No (no Go) |
| flesniak/python-prodj-link | Python | Apache-2.0 | 224 | 2025-05-11 | Abs pos packet type parsed | Consumer + vCDJ + dbserver/NFS client + fader-start/load | 4/7 tests pass |
| chrisle/alphatheta-connect-rs | Rust | MIT | 1 | 2026-09-12 | Yes (abs pos 30 ms, 6ch on-air, Stagehand, OneLibrary) | Consumer (port of TS lib) | Build failed (OpenSSL), not tested |
| Compellerai/prodjlink-rs | Rust | MIT | 7 | 2026-05-16 (6 commits) | Beat/status only | Small consumer + vCDJ + basic dbserver | 2/2 tests pass |
| usr-ein/prolink (crates.io `prolink` 0.5.0) | Rust | GPL-3.0-only | 6 | 2026-10-15 | Spec-aware (names 0x0b, coexistence); hardware-verified only on 2x CDJ-2000NXS | Consumer AND server (serves media to CDJs) | Core fails to compile on Windows (volumes.rs, 2 fns); with a 12-line patch 382 tests pass |
| k3lb-808/prolink | Rust | GPL-3.0 | 0 | 2026-10-31 | Fork of usr-ein; adds XDJ-AZ/OneLibrary generation, cue write-back; hardware-tested on XDJ-AZ | Same as above + | Not separately built (same code base) |
| chrisle/rbxport | Rust+TS (Tauri) | GPL-2.0-or-later | 386 | 2026-11-07 (v1.10.0, daily activity) | Yes: serving measured against a real CDJ-3000 and rekordbox 7.2.11 | Library manager that SERVES to CDJs (rbl-link/-dbserver/-nfs/-prolink) | rbl-prolink 39, rbl-dbserver 43, rbl-fakecdj 8 pass; rbl-nfs 63 pass / 3 fail (Windows path tests); rbl-link not built (OpenSSL) |
| Cd1s/EngineX-OS `pkg/prolink` | Go | MIT | 88 | 2026-11-14 | Beta; never on a real CDJ-3000 | Consumer + serve + tempo master + mixer link, 11.6k lines | No (no Go) |
| Cd1s/OpenProLink | Go | MIT | 3 | 2026-11-06 | Simulated CDJ-3000 + hardware capture probe | Virtual CDJ-3000 simulator + packet probe | No (no Go) |
| kyleawayan/opus-quad-pro-dj-link-analysis | JS | MIT | 19 | 2025-05-10 | Opus Quad only | 371-line Node demo + notes | Not run (needs Opus Quad) |

"OpenProLink from the EngineX-OS author" = Cd1s/OpenProLink (found via EngineX docs). Other Rust crates on crates.io: `prodjlink-rs` 0.2.0, `prolink*` 0.5.0 (usr-ein, 6 sub-crates), `rekordbox-pdb` 0.1.0. No other independent Rust Pro DJ Link crate exists. eira-fransham/djtools (Rust, port of dysentery, 2024, no licence) is abandoned.

## 3. Per-library detail

### 3.1 beat-link (Java) + dysentery (docs) + crate-digger + beat-link-trigger
- Reference implementation and the only one with full control coverage. 85 files, 30.3k lines. Maintainer (James Elliott / Deep Symmetry) active for ~10 years; beat-link last tagged 8.0.0 (2025-07-21), unreleased work adds Beatport streaming metadata, XDJ-AZ channels-on-air detection, emergency-loop status.
- Coverage (from source tree and CHANGELOG): `DeviceFinder` (announce/keepalive, 50000), `VirtualCdj` (joins as player 1-4 or 5+, status packets 50002), `BeatFinder` (50001 beats, on-air, fader start, master handoff, sync), `PrecisePosition` (CDJ-3000 0x0b), `MixerStatus`, `CdjStatus`; VirtualCdj methods `sendSyncModeCommand`, `appointTempoMaster`, `becomeTempoMaster`, `sendFaderStartCommand`, `sendOnAirCommand`, `sendLoadTrackCommand`. Data layer: `MetadataFinder`, `ArtFinder`, `WaveformFinder` (preview, detail, 3-band), `BeatGridFinder`, cue lists, `SignatureFinder`, `TimeFinder` (interpolates position from beats + abs pos), `OpusProvider` (Opus Quad proxy via USB archive), Ableton Link bridge. dbserver client in `dbserver/` (Client, ConnectionManager, Message); NFS file fetch and database export parsing via separate Crate Digger (Kaitai-generated parsers, 240 stars).
- Hardware: CDJ-2000NXS2, CDJ-3000 (loops, 3-band, unanalysed-track timing), DJM-V10 channels 5-6, Opus Quad (limited: no beat packets, ~200 ms status granularity), XDJ-AZ partially, Kuvo gateway noise suppression.
- Not supported: serving (it is a client; it never exposes a dbserver or NFS to CDJs).
- Doc facts (dysentery `beats.adoc`): ABS_POS = type 0x0b on UDP 50001, **every 30 ms**, sent whenever a track is loaded, even paused; fields TrackLength, Playhead (ms), Pitch, BPM. Cross-check vs cdj3k-emu: our note "about every 3 ms" disagrees with the published 30 ms; treat 3 ms as the emulator's internal tick or a typo and verify with one real capture (OpenProLink's `prolink-probe` reports measured send rate per packet kind and is built for exactly that).
- Doc topics useful per V2 item: startup (V2-098), sync/tempo master (V2-098), track_metadata + menus + media + loading_tracks (V2-100), mixer_integration/stagehand/touch_audio (V2-099).
- Performance: JVM, listener threads, daemon-style; adequate for lighting. Not embeddable in Rust without JNI/IPC; port the logic, not the code.
- Not tested (no JDK; installing one was out of scope).

### 3.2 prolink-connect (TypeScript, MIT)
- 6,964 lines in `src`, clean TS. Modules: devices, status (CDJ state), remotedb (dbserver client), nfs, localdb (rekordbox export parsing), mixstatus, control (fader/on-air only), virtualcdj.
- No ABS_POS, no tempo master/sync control, no CDJ-3000-specific handling. Abandoned: last substantive release v0.11.0 (2022-10-24); only dependency bumps since. Its active successor is chrisle/alphatheta-connect (33 stars, MIT, pushed 2026-10-04) with CDJ-3000 absolute position, 6-channel on-air, Stagehand, OneLibrary, Opus Quad passive mode.
- Test: `npm install --force` (devEngines wants pnpm), then vitest: **6 files, 56 tests, all pass, 0.42 s**.
- Value for us: readable reference for dbserver query sequence and ANLZ/waveform extraction; do not depend on it.

### 3.3 prolink-go (Go, MIT)
- 2,726 lines. Status monitor, device manager, mixer-less. No dbserver, NFS, waveform, beat-grid, control. Frozen since 2022. Skip.

### 3.4 python-prodj-link (Python, Apache-2.0)
- 5.9k lines; construct-based packet definitions (`prodj/network/packets.py`, `packets_nfs.py`), vCDJ, dbserver client, NFS client, PDB parsing, MIDI clock out, Qt/curses monitors; fader-start and load-track commands; parses absolute position (rename commit April 2025). Magic "Qspt1WmJOL" confirmed in source.
- Test: venv + `construct==2.10.70`; `test_runner.py`: 7 tests, **4 pass, 3 error** (2 construct API breakages in test code, 1 NFS download test needing a device). Last commit 2025-05-11; slow-moving but maintained.
- Useful as the most compact readable reference for the dbserver and NFS wire formats (declarative construct structs map well to Rust `binrw`/`nom`).

### 3.5 prodjlink-rs (Rust, MIT)
- 2,199 lines, 6 commits, one week of effort (REACT visuals project). Beats on 50001, status on 50002, keepalive, master/play/loop flags, BPM, rekordbox id, minimal dbserver metadata. No ABS_POS, tempo handoff, sync, artwork, NFS, mixer. Tests: **2 pass** (beat packet decode). Dependency-light, good as a skeleton, too thin to depend on.

### 3.6 usr-ein/prolink (Rust workspace, GPL-3.0-only) - the key find for V2-100
- 60k lines Rust in 6 crates (`prolink-proto` 17.1k pure wire codecs; `prolink` 26.6k consume + serve; `prolink-rekordbox` 5.8k; `prolink-capture`; `prolink-cli`; `prolink-cxx` C++ bridge). 50 commits, one author (Oct 2026). 37 pcapng captures of two CDJ-2000NXS (fw 1.44) in the repo, 805 tests, corpus replay, 34 numbered work-logs recording each hardware-found bug, strict clippy/deny config, `docs/PROTOCOL.md`.
- Features:
  - Consume: discovery/keepalive, virtual CDJ (device number outside 1-6 for passive, 1-4 contended for dbserver), beat/status decode (ABS_POS 0x0b named in `BeatKind`, content not decoded), tempo/phase, tempo master + handoff packets 0x26/0x27 and sync flag semantics (work_log 026, decoded from unicast captures), media slots query, dbserver browse/search/track metadata, NFS client (`pull-db`), analysis (ANLZ) wire.
  - **Serve**: an NFS server (portmapper UDP 111, mountd, nfsd) and a dbserver server answering menu/metadata/analysis/search/sort requests so real CDJs browse, load and play from a local rekordbox export or a plain folder of music files, plus eject/unmount handling. Both USB and SD slots. One known gap: key-matching indicator does not light.
  - Not covered: waveform rendering, sync *command* sending (0x2a named only), fader-start send is minimal, no CDJ-3000 hardware verification.
- Tests: full workspace fails to compile on Windows at `crates/prolink/src/volumes.rs` (unix-only `MetadataExt::dev` and `rustix::fs::statvfs`; volume enumeration convenience only). Without patch: `prolink-proto` 263 pass, `prolink-rekordbox` 76 pass, `prolink-capture` 47 pass. After my 12-line `#[cfg(not(unix))]` stubs in the clone: `prolink` lib **336 pass / 3 fail** (all Windows-specific: interface-pinned listener test, volume size test, dropped NFS server test), `loopback` 21 pass, `nfs_corpus` 3 pass (18 s), `progressive` 22 pass, doc-tests 2 pass. Total about 640 tests green on Windows after the stub.
- Windows reality: serving requires UDP 111 (admin) and `SO_BINDTODEVICE`-style pinning is Linux-only (Windows needs bind-to-interface-IP).
- Quality: excellent engineering discipline, evidence-driven. Risk: single maintainer, 2 months old, GPL-3.0-only, verified on NXS not NXS2/3000.
- k3lb-808/prolink is a fork that adds the AZ-generation (portmapper on 50111, source-status body, two-player serving), and cue write-back (0x2705: hot cues, loops, memory cues written into served ANLZ). Hardware-verified on a real XDJ-AZ. Also GPL-3.0, 0 stars, 50 commits. Interesting for V2-099/V2-100 write-back.

### 3.7 chrisle/rbxport (Rust + Tauri, GPL-2.0-or-later, v1.10.0)
- A rekordbox-like library manager, 160k lines, 19 Rust crates, very active (daily CI commits, 386 stars). "Link export" serves the library to players as rekordbox does: `rbl-link` (join + beacon + status), `rbl-dbserver` (RemoteDB menu/metadata/art/waveform/beatgrid/cue replies, 8.6k lines), `rbl-nfs` (read-only audio delivery, 3.8k), `rbl-prolink` (announce/status codecs, 2.2k), `rbl-fakecdj` (socket-level client for tests). Measured against **rekordbox 7.2.11 and a real CDJ-3000** (design notes in `docs/pre-release/`). Includes ANLZ authoring (`rbl-anlz`), PDB writing, OneLibrary, USB export, an audio deck (Rubber Band) and analysis. It consumes the alphatheta-connect-rs library for the player side.
- Also depends on Rubber Band (GPL) and is a whole-GPL work.
- Tests run: rbl-prolink 39, rbl-dbserver 7+3+9+24 = 43, rbl-fakecdj 8 pass; rbl-nfs 63 pass, 3 fail (`tests/protocol.rs` allowed-folder tests, Windows path/Unicode-normalisation assumptions); rbl-link not built (OpenSSL via alphatheta-connect-rs).
- Closest functional match to V2-100 on current hardware (CDJ-3000), written in the language we use, same stack family as Harvesta (Rust, own DJ deck, own analysis). Crate structure is clean and independent of Tauri (workspace lint: no unwrap/expect/panic).

### 3.8 alphatheta-connect-rs (Rust, MIT)
- 18.3k lines, mirrors the TS upstream file by file, auto-synced by an agent. Features: virtual CDJ with autoconfig, remotedb client (metadata, artwork, waveform all formats PWAV..PWV7, beat grids, cues with colours and comments PCO2, song structure PSSI), NFS client (artwork/metadata off media), mixstatus, CDJ-3000 ABS_POS (docs/ABSOLUTE_POSITION.md), 6-channel on-air, Stagehand mode (mixer telemetry plus remote control of CDJs), passive pcap for Opus Quad/XDJ-RX/XZ, OneLibrary via SQLCipher. 1 star, not on crates.io, 2 weeks of history in this port. No sync/tempo-master command surface and no serving.
- Windows build blocked by vendored OpenSSL/perl; would likely build with Strawberry Perl.

### 3.9 EngineX-OS `pkg/prolink` and OpenProLink (Go, MIT)
- EngineX (Denon firmware mod, 285 commits, 88 stars, very active): `pkg/prolink` 11.6k lines: dbserver, NFS server, export, tempo master/handoff, mixer link, ABS_POS (`0x0b` jump detection used for shadow decks), `Qspt1WmJOL` constants and wire tests; tested only against OpenProLink's *simulated* CDJ-3000 (the author says he owns no Pioneer hardware). PRIME 4 <-> CDJ-3000 hardware test is an open call for testers.
- OpenProLink: `prolink-probe` (passive/active capture tool that reports per-packet-kind send rate, changed-byte map and full dbserver transcripts; prebuilt Windows zip exists) and `cdj3000-sim` (virtual CDJ-3000 serving a rekordbox stick). Valuable as a **tool**: running `prolink-probe` against the user's real CDJs would settle ABS_POS rate, firmware fields and DJM/CDJ-3000 differences. Needs a LAN with real devices; no loopback use. 8 commits, 3 stars.
- Not built (no Go). Trust level: low until verified on hardware.

### 3.10 opus-quad-pro-dj-link-analysis (JS, MIT)
- Small (371 lines of JS). Notes show the Opus Quad does not speak full Pro DJ Link (no beats, status only, metadata via USB export and lighting mode). Beat Link Trigger >= 8.0 supports it. Only relevant if Harvesta must follow an Opus Quad.

## 4. Feature coverage matrix (Y = implemented, p = partial/passive, - = none, ? = not verified)

| Feature | beat-link | prolink-connect | prodj-link (py) | alphatheta-connect-rs | prodjlink-rs | usr-ein/prolink | rbxport | EngineX (Go) |
|---|---|---|---|---|---|---|---|---|
| Announce/keepalive (50000) | Y | Y | Y | Y | Y | Y | Y | Y |
| Virtual CDJ | Y | Y | Y | Y | Y | Y | Y (as "rekordbox") | Y |
| Beat packets (50001) | Y | p | Y | Y | Y | Y | - | Y |
| ABS_POS 0x0b | Y | - | p (parse) | Y | - | named only | - | Y |
| Player status | Y | Y | Y | Y | Y | Y | Y (serve) | Y |
| Tempo master handoff | Y | - | p | p | - | Y (decoded from captures) | - | Y |
| Sync control (0x2a) | Y | - | - | - | - | named only | - | ? |
| Fader start/on-air/load track | Y | - | Y | on-air Y | - | p | - | ? |
| dbserver client: track meta | Y | Y | Y | Y | p | Y | - | Y |
| Artwork / waveform / beat grid / cues | Y | Y | Y | Y (all formats) | - | Y (analysis wire) | Y (server side) | Y |
| NFS client | Y (crate-digger) | Y | Y | Y | - | Y | - | Y |
| **dbserver server** (serve metadata to CDJs) | - | - | - | - | - | **Y** | **Y** | Y (unverified) |
| **NFS server** (serve audio to CDJs) | - | - | - | - | - | **Y** | **Y** | Y (unverified) |
| Mixer status (DJM) | Y | Y | p | Y (Stagehand) | - | p | - | Y |
| CDJ-3000 hardware-verified | Y | - | - | ? | - | - (NXS only) | **Y** | - |

## 5. Code quality and portability to Rust

- beat-link / dysentery: best-documented protocol knowledge anywhere; Java OO with heavy listener plumbing. Port by transcribing the AsciiDoc packet tables, not the class tree.
- usr-ein/prolink: already Rust, layered (proto codecs separate from I/O, loopback and corpus tests). Highest code quality of the Rust field. The `prolink-proto` crate is I/O-free and compiled and passed on Windows unmodified.
- rbxport crates: Rust, `unsafe_code = deny`, clippy pedantic, no unwrap/panic, performance budgets enforced in CI; per-crate READMEs with code maps. Individual crates (`rbl-prolink`, `rbl-dbserver`, `rbl-nfs`, `rbl-fakecdj`) are small and self-contained.
- alphatheta-connect-rs: straight port of TS (Emitter model, tokio); readable, but OpenSSL/SQLCipher is a hard build dependency even when OneLibrary is unused.
- Python/TS/Go: only as readable references.
- Threading/performance: UDP traffic is low rate (ABS_POS 33 pkt/s per player, status ~300 ms, beats per beat); all decode comfortably in a single async task. Real cost is dbserver/NFS serving latency, which both Rust servers handle in tokio/std threads with no special tuning. The 3 ms vs 30 ms question matters for the phase-lock design: with 30 ms packets, interpolate position from beat packets + pitch between updates (beat-link `TimeFinder` approach).

## 6. Recommendation

1. **Protocol reference: Deep Symmetry's djl-analysis (dysentery docs) + beat-link source.** Most complete, hardware-verified on CDJ-3000, covers sync, handoff, fader start, load track, mixer, Opus/AZ quirks. Pair with usr-ein/prolink's `docs/PROTOCOL.md` and work_log (capture-evidenced corrections of the published docs) and rbxport's `docs/pre-release/design-notes/link-export-capture.md` (CDJ-3000 serving captures).
2. **V2-098 (bridge, consume + beat clock + master handoff):** no Rust crate covers beat/ABS_POS/status/handoff/sync together on a 3000. Write our own thin crate on top of `prolink-proto` ideas, using beat-link for field maps. If a dependency is wanted, `prolink-proto` (pure codecs, 263 tests pass on Windows) is the least risky; alphatheta-connect-rs is the fallback for the dbserver client if the OpenSSL requirement is dropped (feature-gate OneLibrary).
3. **V2-100 (Crate serving CDJs):** the two real starting points are **rbxport (`rbl-link/-dbserver/-nfs/-prolink`, measured on CDJ-3000)** and **usr-ein/prolink (`serve`, NXS-verified; k3lb fork adds AZ + cue write-back)**. Both are Rust; both are GPL (usr-ein GPL-3.0-only, rbxport GPL-2.0-or-later); licence handling is for you and counsel. Technically: use rbxport as the behavioural reference for 3000-class firmware, usr-ein for protocol docs/captures/test corpus. Depending on either as a crate is feasible for `prolink-proto` (no OS code); the serving layer should be taken after one real-CDJ test on your gear. Windows needs UDP/111 admin binding and a Windows interface-binding path (the only Unix-only code in usr-ein is volume enumeration and `SO_BINDTODEVICE` pinning).
4. **V2-099 (CDJs as controllers):** only beat-link (+ BLT) has the full set (status, pad/loop/cue state, on-air, sync, tempo master). Pull button/jog state only from status/ABS_POS; true controller-style input (jog wheel, pads) is not exposed on Pro DJ Link and is missing everywhere (see 7).
5. Do not depend on prolink-connect, prolink-go, prodjlink-rs, or python-prodj-link; read them only as cross-checks.
6. Cheap high-value next step: run OpenProLink's prebuilt `prolink-probe` Windows package against the real CDJs for 45 s (passive mode `-passive` sends nothing) to measure ABS_POS rate and capture a corpus for our own replay tests. This needs the CDJs on the LAN, so it is a user-scheduled window.

## 7. Missing everywhere

- A Rust crate that does **both** CDJ-3000 timing (ABS_POS + beats + master/sync) and track serving. Nothing combines them.
- **Sync command (0x2a) and CDJ-3000 sync-mode handshake** beyond beat-link (Java); no Rust implementation.
- Hardware verification of serving on **CDJ-3000X / 3000 / DJM-A9 / DJM-V10** other than rbxport (3000 only); the Opus Quad cannot be a Link peer at all.
- Windows-first support: usr-ein is Unix-only in two spots, rbxport's tests assume POSIX paths, OpenSSL/perl blocks two Rust crates on this machine.
- A fine-grained **controller feed** (jog position at audio rate, pad presses, knob/fader of the player): ABS_POS gives 30 ms playhead only; no library exposes more. Likely requires the CDJ's MIDI/HID-over-USB mode rather than Pro DJ Link.
- Real-time ABS_POS to audio-clock phase-lock design (`slaves phase-lock on packet arrival` in cdj3k-emu): nobody documents jitter or clock-drift handling; we must measure our own.
- Sustained-load or soak tests of dbserver/NFS serving to several players for 3 hours.

## 8. Stray files and cleanup

- Clones and build output are under `...\scratchpad\prolink` (large `target/` folders in usr-ein, rbxport, alphatheta-connect-rs, prodjlink-rs; `.venv` in python-prodj-link; `node_modules` in prolink-connect). Safe to delete at any time.
- Local modification: `usr-ein_prolink/crates/prolink/src/volumes.rs` (non-unix stubs for `is_mount_point` and `size_of`), clone only.
- rustup toolchain 1.97.1 installed (see section 1).
