---
name: harvesta-gig-goal
description: "Acceptance test for Harvesta - a 3-hour DJ mix with Xone:DB2 (external mixer mode) and two Kontrol X1 MK1, parity with Traktor Pro 4"
metadata:
  node_type: memory
  type: project
  originSessionId: 819acb52-b10d-4019-bb95-92c48e7a5ca2
  modified: 2026-11-04T14:01:42.164Z
---

The goal is a like-for-like Traktor Pro 4 clone. The acceptance test: run Harvesta Pro and Traktor Pro 4 on the user's laptop with an Allen & Heath Xone:DB2 and two Traktor Kontrol X1 **MK1**, and perform a 3-hour DJ mix with no lost functionality or performance.

- **The user plays Traktor Pro 3.11.1 on the laptop**, not 4. They said so on 2026-11-04.
  - **Reference layout = the live 3.11.1 settings** (the user confirmed on 2026-11-04): Deck A to 1/2, C to 3/4, B to 5/6, D to 7/8. The X1s are KOQMMTS7 = A+C and MX0P8RO2 = B+D (DefaultMapping 2/3). The older `042025-Settings.tsi` and the live settings are both copied to reference/baseline/laptop/traktor-3.11.1/, and the facts are in reference/baseline/laptop/traktor-setup.md.
  - Audio: ASIO with the "Xone:DB2 USB ASIO driver", 48 kHz, 512-sample buffer, External mode.
  - 042025 (older, not the reference) has A to 3/4 and C to 1/2, with X1s on A+B and C+D.
  - Only the two X1s are in the Controller Manager; no DB2 MIDI. The 1st is KOQMMTS7, the 2nd MX0P8RO2.
  - **The DB2 exposes 8 in / 8 out only via ASIO.** Its WDM endpoints are stereo, so External mode needs cpal ASIO.
  - **ASIO build** (tools/asio-probe, 2026-11-04):
    - It needs `CPAL_ASIO_DIR` = the Steinberg SDK folder, which the user downloads to C:\SDKs\asiosdk.
    - **Always set `CPAL_ASIO_DIR`.** If it is unset, asio-sys silently downloads the SDK, which would sidestep the user's licence acceptance.
    - It also needs `LIBCLANG_PATH` = C:\Program Files\LLVM\bin. LLVM 23.1.5 is installed on the laptop.
    - It should work with the GNU toolchain (g++), but that's not proven yet.
- **Progress 2026-11-04 evening.** Merged to main via agent branches: x1-capture-kit, nml-import, asio-probe, and phase2-engine (86 tests).
  - The ASIO probe builds on the laptop's GNU toolchain via vendor/asio-sys (AsioDrivers made opaque) and tools/asio-probe/build-asio.ps1. The ASIO SDK is at C:\SDK\ASIOSDK.
  - The DB2 over ASIO offers 8 out / 8 in, 48 kHz only, i32, and a fixed 512-frame buffer.
  - **Silent `--open 8 48000` passed on 2026-11-04** (run twice in session 1 via a one-off scheduled task, since laptop-run.ps1 only launches harvesta/traktor): 8 ch @ 48 kHz i32, 512 frames, stream built in 35 ms, 281 callbacks in 3 s, interval avg 10.66 / p99 15.3 / max 15.5 ms (Harvesta counts a gap only above 21.3 ms), no stream errors, and the immediate reopen also worked. Log: laptop C:\Claude\ArtCraft\harvesta-db2\runs\probe-silent\probe.log. Still to do: Harvesta itself opening the DB2 over ASIO.
  - **Later the same evening, merged to main:**
    - keylock-sync: Signalsmith Stretch keylock; BeatSync follows the master tempo in f64 and nudges the rate for phase.
    - phase3-external (dcf5acd): ASIO as cargo feature `asio`, External mode, per-device Output Routing defaulting to A 1/2, C 3/4, B 5/6, D 7/8, a device watcher, 114 tests.
    - My review change: the watcher lists ASIO only at start and when the WASAPI list changes, never on a timer. Loading ASIO drivers could disturb Traktor on the same card.
  - The laptop's release exe is built with `--features asio` via build-asio.ps1. **Next is the live check with the user at the laptop.**
  - The X1 USB capture session (tools/x1-capture/CAPTURE.md) awaits the user at the laptop.
- **DB2 facts from the user (2026-11-04):** firmware Code Version 2.2.2, BL 1.00. Home use only, only on the laptop, only with Traktor (never Serato). Dropouts have not been tested much yet. A&H's 2.9.91 driver (Ploytec-based, 2018) is the last official one. An open-source reverse-engineered driver exists (github.com/mischa85/snd-xonedb4, "Ozzy", MIT), but its Windows build needs test signing and Secure Boot off. The user chose to keep the stock driver and harden Harvesta around it (branch db2-hardening); direct USB is a later experiment.
- **Late 2026-11-04, merged to main:**
  - **Fixes:**
    - External-mode on-air fix: the cause of the beat sync failure.
    - The audio watchdog: the DB2 stalls silently on power-off.
    - Fix wave 1 (B1 deck, B3 mixer, B4 browser) from reference/visual/fix-plan.md.
    - grid-sync-verify: the MP3 decoder now matches Traktor's timeline. Symphonia's gapless decode had shifted Traktor grids 51 ms. The autogrid was also fixed.
  - main is at f2b673e, with 148 tests.
  - **Laptop git:** git over SSH from inside an SSH session hangs or fails, so code reaches the laptop by `git bundle` plus scp.
  - **Pending with the user at the laptop:** the DB2 power-off retest (watchdog build, 22:04), a beat sync retest, and an ear check of the 14 odd-grid tracks listed in grid-sync-verify.md.
  - Review pass 2 (with audio) was running on the mini PC.
- **Night of 4–5 Nov 2026: all visual-review fix batches merged to main.**
  - B1–B20 except the review passes, plus 1.V19 SYNC/MASTER. Main is at edecc66 with 204 tests.
  - The review sources are reference/visual/review.md and fix-plan.md.
  - B13 builds a self-contained exe via app/.cargo/config.toml (static libstdc++).
  - B12: audio retries forever and opens the specific device rather than the default (the RPC_E_CHANGED_MODE fix).
  - **Not yet seen on screen:** any of it. The mini PC was PIN-locked and the laptop asleep.
  - **Next:**
    1. Rebuild and do a visual check against reference/visual crops (review pass 3, B21).
    2. Update the laptop by bundle and do the power-off and beat-sync retests.
    3. X1 capture session, then Phase 4 X1 support.
    4. MIDI input (none exists yet; the B2 MIDI light has a hook).
    5. 2.F5 "Ozone" limiter rename.
- DB2 is used in **External Mixer mode** (decks go to separate DB2 USB channels; DB2 does EQ/faders/crossfader/cue). So Traktor's internal-mixer parity is not critical for this test.
- Traktor Pro 4.4.1 runs as a **Demo**; the user said Demo is fine for comparisons.
- **Two machines.** The user DJs only on a Lenovo ThinkPad X1 Carbon. It already has Traktor Pro 4, the DB2 driver and the X1 MK1 driver, and since 2026-11-04 it is the research and test machine. Setup guide: reference/handoff/LAPTOP-SETUP.md.
  - The mini PC (hostname "minipc", where this started) has only Traktor Demo, no hardware drivers, and CA's Ghidra cache. The Traktor settings in reference/baseline/ came from the mini PC's Demo; replace them with the laptop's.
  - Code moves via git. The repo was initialised 2026-11-04 with baseline commit 7d1f078. Remote: private https://github.com/nozinoz/harvesta.
  - **Control model** (the user's choice, 2026-11-04): the mini PC's Claude app runs Code sessions on the laptop over SSH (OpenSSH Server, key auth; Tailscale optional).
  - On the laptop, launch any GUI or audio app with `tools\laptop-run.ps1`, never directly over SSH. It starts the app via a scheduled task in the signed-in session and logs to `runs\`. Tested on the mini PC with charmap.
  - No Remote Desktop for audio tests.
  - **SSH works** (2026-11-04): `ssh carbon-nos` (192.168.0.121, user nosta, key ~/.ssh/id_ed25519, PowerShell shell).
  - The laptop has **Traktor 4.0.0**, not the 4.4.1 on the mini PC.
  - Both X1 MK1 are on NI driver 3.0.1.648, serials KOQMMTS7 and MX0P8RO2, readable from the instance IDs.
  - DB2 driver 2.9.91.0 is installed: USB 0A4A:FFD2. It was unplugged at the survey.
  - Survey: reference/baseline/laptop/devices.md.
  - **Laptop dev tools** (installed 2026-11-04 via winget over SSH): Git, rustup with stable-x86_64-pc-windows-gnu (rustc 1.99.1), and WinLibs MinGW (needed for dlltool).
    - The repo is at C:\Claude\ArtCraft\Harvesta, with core.autocrlf=false set locally.
    - 69 tests pass and the release build works.
    - laptop-run.ps1 was verified there: Harvesta ran in session 1, about 495 MB, and closed cleanly.
  - **Laptop gaps** as of 2026-11-04:
    - sshd needs a restart by the user before SSH sessions see the new PATH. Until then, prefix commands with an env:Path refresh.
  - **GitHub on the laptop** (the user approved 2026-11-04): a read-write deploy key for nozinoz/harvesta only, at ~/.ssh/harvesta_deploy.
    - The laptop's ~/.ssh/config maps github.com to that key, and origin is git@github.com:nozinoz/harvesta.git.
    - Pull and push both work there, so no more bundle copying.
  - On the gig laptop, prefer the NI-driver route for the X1: no WinUSB swaps before a gig.
- The user approved downloading NI manuals; manuals live in reference/manuals/, parity work in reference/parity/ (features-*.json, x1mk1-map.json).
- REA is for observing/measuring Traktor's behaviour, not translating decompiled code into Harvesta (copyright risk; orig_dsp.rs already does this).

- Phase 1 parity review done 2026-11-04: reference/parity/features.json (986 rows, 287 set-critical: 152 done/84 partial/51 missing) and gap report artifact https://claude.ai/artifact/VtDYHJ7DkLDaK8iTB89pi7.
- With Traktor the X1 MK1 uses NI's proprietary USB protocol (NHL) via NI's driver, not MIDI; units are told apart by serial number. User decided 2026-11-04: **direct USB** (not MIDI mode). Design + capture plan in reference/parity/x1mk1-usb.md. Ghidra 12.1.4 + JDK 21 are under C:\Users\nosta\AppData\Roaming\craft-anything\engines\ (CA's). A fresh `rea search` on the 570 MB Traktor exe timed out even at 90 min, but CA left a fully analysed Ghidra project of it at engines\ghidra-cache\004adb3f0cc5112f-f2dfab6faedc84f0 (project craft-anything-project, program /target-004adb3f0cc5): use analyzeHeadless -process -noanalysis -readOnly with a postScript instead of REA.

Related: [[harvesta-built-by-craft-anything]]
