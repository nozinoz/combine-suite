# Execution brief: Xone:DB2 "rock solid" plan (for the Harvesta-dev session)

From the DB2 research session, 2026-11-06. The research and evidence are in
`reference/parity/db2-root-cause.md` (read it first; this brief only tells you what to build, in
what order, and how each step is judged). This session does not write code; Harvesta-dev is the
only writer in `app/`.

**Revision 2026-11-06 (afternoon), after HV-035:** the mixer is on audio firmware **1.2.0**; Tier 0
is done. The 1.0.2 trace soak caught the stall and showed it is a device-side hang with a clean bus
(root-cause doc §4). Changes to this brief are marked **[rev 1.2.0]**; the backlog (BACKLOG.md,
owned by Harvesta-Reqs) is the authority for what is in progress: HV-032 (cause notes), HV-035
(firmware, done; 3-hour soak open), HV-036 (this plan), HV-037 (interim port-cycle recovery on the
stock stack), HV-038 (cable-pull handling on the stock stack).

## What was established

- **[rev 1.2.0]** The mixer's Ploytec USB audio firmware **was 1.0.2** (bulk-endpoint generation)
  and is **1.2.0 since 2026-11-06 ~14:20** (interrupt endpoints, no keep-alive). A&H's 2018 driver
  bundle requires 1.2.0. The mixer's own "Code Version 2.2.2 / BL 1.00" is a different firmware
  and is current.
- **[rev 1.2.0]** Observed 1.2.0 baseline on the stock stack (preset 5 ms × 4, 512 forced): PCM
  IN EP 0x86 interrupt, 15,360 B (30 packets = 240 frames) per transfer every 5.00 ms, 4 in
  flight, TransferFlags 3; PCM OUT EP 0x05 interrupt, 12,288 B (24 packets = 240 frames) every
  5.00 ms, 4 in flight; EP 0x02 unused. This is the geometry our engine should start from.
- **[rev 1.2.0]** The failure that was actually caught (1.0.2, 13:23:55): the device stopped
  committing IN packets and slowed OUT to 40 % with no error on the bus; the stock driver has no
  time-based trigger, so nothing happened until a device restart. The watchdog below is therefore
  not optional and must judge the **IN pipe only**.
- The stock Windows stack (Ploytec 2.9.91: `xone_db2.sys` + `xone_db2_x64.dll` ASIO) cannot
  recover from a failed transfer, never tells the ASIO host, has no watchdog and no idle/power
  handling. The laptop (Modern Standby, xHCI) keeps trying to power the DB2 down when idle.
- The wire protocol is fully known (Ozzy, MIT, matches the decompiled driver). A user-mode driver
  on WinUSB is feasible and has a working reference (Ozzy's `tools/winusb-harness`, DB4-tested).

## Decisions already taken by the user

- Keep the stock stack for any gig until the replacement has passed the soak test. **No WinUSB
  swap before a gig.** Rollback to the Ploytec driver must be verified in P1 before anything else.
- Direct USB (WinUSB + our engine) is the chosen permanent fix; ASIO for Traktor is kept.
- DB2 MIDI is not needed (controllers are the two X1s); it is optional phase P5.

## Tier 0: audio firmware 1.0.2 → 1.2.0 (the USER does this at the mixer; you prepare it)

**[rev 1.2.0] Done.** The user ran the updater on 2026-11-06 with Harvesta-dev guiding ("1.0.2(k3)"
→ "1.2.0(k3)", no errors, no USB 2.0 message); `db2-fwver.ps1` = `33 01 14`, `usb-desc.ps1` = EP
0x05/0x86 interrupt. Steps 1–3 below are history; step 4 is done by the observed baseline above
(LEN/NUM are live: 5 ms transfers × 4). The paragraph after step 4 about the keep-alive risk no
longer applies.

Prepare, don't run:
1. Stage `FWUpdater_XONE_DB2_v1.2.0.exe` on the laptop (source:
   `C:\Claude\ArtCraft\db2-rea\downloads\XDB2_29910\x\fw\`, from the A&H zip SHA-256
   `4d291f14be015f93beb9a33d0fb119c03f01f64f79c1cfadf5e18cb58c43a7d0`). Put it in
   `C:\Claude\ArtCraft\harvesta-db2\runs\fw\` on the laptop.
2. Write `reference/handoff/db2-fw-update-checklist.md` for the user: close Traktor/Harvesta,
   mixer off and unplugged, run the updater as admin, "Device not detected" → plug in, power on,
   confirm it reads **1.0.2**, click *write firmware*, follow the unplug/replug prompts, never cut
   power. No hub, adapter or special cable: use the USB-B cable and laptop port already used for
   Traktor. The updater's "must be connected to a USB 2.0 port" message is dead code in this build
   (its timer is never armed); its real gates are driver version ≥ 2.9.12.0 and the `'V'` read,
   which both pass on the laptop. Fallback only if it still refuses: the Mac `.app` from
   `DB2_V3.49-AFW_V1.20.zip` or another Windows PC with the 2.9.91 driver.
3. Verification commands (already in the repo): `tools\db2\db2-fwver.ps1` must show `01 14`
   (1.2.0); `tools\db2\usb-desc.ps1` must show `EP 0x05 interrupt` and `EP 0x86 interrupt`; then
   the silent probe `asio-probe --open 8 48000` and a short Traktor check.
4. After Tier 0, note in `db2-hardening.md` that the stock driver's `PerformanceMode_USB_LEN/NUM`
   are now live (interrupt path) and that the registry currently holds the "relaxed" preset
   (5 ms × 4, 512 forced).

~~Tier 1 P1 assumes 1.2.0. If the user cannot complete Tier 0, P2 must add the isochronous
keep-alive on EP 0x02 (9 URBs of 40 × 4-byte packets, staggered 5 frames) — the one part of the
protocol nobody has exercised outside the stock driver — so flag that as a risk before starting.~~
**[rev 1.2.0]** Tier 0 is complete and the stock driver sends no EP 0x02 traffic on 1.2.0
(observed: 0 isochronous transfers in the 4-minute trace), so the keep-alive risk is dropped. The
engine never opens EP 0x02.

## Tier 1: WinUSB + our own engine + ASIO DLL

Repository layout suggestion (your call): a new crate `db2usb/` (engine, codec, WinUSB bus,
watchdog) used by `app/` through the existing `Backend` trait, and `db2asio/` for the ASIO COM
DLL. Keep the Ploytec package installed throughout; switch the binding with `pnputil` and keep
a one-command rollback script.

### Protocol facts to implement (see root-cause doc §2 and `C:\Claude\ArtCraft\db2-rea\ozzy-notes\`)

| Item | Value |
|---|---|
| Device | `USB\VID_0A4A&PID_FFD2`, bcdDevice 0x0200, high-speed, iSerial "no serial number", composite (2 vendor-class interfaces) |
| Interfaces | **[rev 1.2.0]** 0 alt 1: PCM OUT EP 0x05 **interrupt** (512 B, bInterval 1), MIDI IN EP 0x83 bulk, EP 0x04 bulk OUT, EP 0x02 isoc OUT (unused on 1.2.0); 1 alt 1: PCM IN EP 0x86 **interrupt** (512 B, bInterval 1). On 1.0.2 the PCM endpoints were bulk [history]. |
| Handshake (EP0, retry stalls ≤10×, 20 ms apart) | `'V'` 0xC0/0x56 wLength 15 (fw: byte1.byte2/10.byte2%10); `'I'` 0xC0/0x49 len 1; `GET_CUR` 0xA2/0x81 wValue 0x0100 len 3; `SET_CUR` 0x22/0x01 wValue 0x0100 wIndex 0x86 then 0x05, data `80 BB 00` (send 2×, the stock driver sends 7×); verify with GET_CUR; `'I'` write 0x40/0x49 wValue 0x0032; sleep 500 ms; CLEAR_FEATURE(ENDPOINT_HALT) 0x86 then 0x05. |
| Streaming | No start/stop request. Submit transfers = streaming. Whole packets only: OUT 10 frames per 512 B, IN 8 frames per 512 B. **[rev 1.2.0]** Start from the stock driver's observed 1.2.0 geometry: 240 frames per transfer (IN 30 packets = 15,360 B, OUT 24 packets = 12,288 B), 4 in flight each way; Ozzy's 80-frame default is the smaller alternative to try for latency. Interrupt pipes on WinUSB are plain `WinUsb_ReadPipe`/`WritePipe` (overlapped); `RAW_IO` on the IN pipe. IN/OUT free-running; device clock = cadence of OUT completions. |
| Frame codec | OUT 48 B/frame bit-sliced: bytes 0..23 = odd channels, 24..47 = even channels, MSB first, bit k = channel pair k, upper nibble 0; MIDI slot byte 480 (0xFD idle), control byte 481 (0xFF), 30 B pad. IN 64 B/frame: odd channels bytes 0..23, even 32..55, bits 0-3, MSB first. Reference: Ozzy `common/devices/ploytec/ploytec_codec.c`. Unit-test against known frames. |
| Soft reset | vendor `'r'` 0x40/0x72 no data (stock driver's last resort). Use before a port cycle. |
| Quiet rules | ≥120 ms with no PCM transfers before any control request after a stop; no SET_CUR while streaming. |
| Rate | 48 kHz only. |

### Reliability requirements (each maps to a stock-stack failure)

- Engine thread: MMCSS "Pro Audio", TIME_CRITICAL, one completion port, no sleeps in the path.
- Watchdog **[rev 1.2.0, from the traced stall]**: the deadline is on **IN completions only**
  (OUT and isochronous completions keep succeeding while the device is dead; the 1.0.2 trace
  showed OUT at 40 % and the keep-alive unbroken for 21 s). 100 ms without an IN completion →
  log; 500 ms → recovery ladder in this order: abort and resubmit the IN pipe → `'r'` soft reset
  (only if a `'V'` read answers first; one attempt, bounded) → port reset
  (`IOCTL_INTERNAL_USB_RESET_PORT` is kernel-only, so from user mode this is a PnP
  disable/enable of the device node) → port cycle (hub IOCTL `IOCTL_USB_HUB_CYCLE_PORT`, or the
  stock driver's `PGIOCTL_CYCLE_PORT` 0x22001c while the Ploytec stack is still the one bound) →
  re-open on arrival. One recovery per 10 s max; every wait bounded. Expected stall signature to
  test against: IN completions stop abruptly at full cadence, OUT keeps completing slowly, no
  error status anywhere.
- Arrival/removal via `CM_Register_Notification`; auto re-open; Harvesta's supervisor already
  handles the application side (`stream_stalled`, `device_returned` events).
- Power: `WinUsb_SetPowerPolicy(AUTO_SUSPEND, FALSE)`; `PowerSetRequest(PowerRequestSystemRequired)`
  while a deck plays; INF `DeviceIdleEnabled=0`.
- Health: every stall, recovery step, late completion and handshake result as an event line in
  the existing health log so the soak report (`tools/soak_report.py` on main; this brief
  originally said `tools\soak-report.ps1`) judges it unchanged.

### Phases and acceptance

| Phase | Build | Done when |
|---|---|---|
| **P1 Probe** | Bind WinUSB on the laptop with a libwdi-style self-signed INF (Secure Boot stays on; Ploytec package kept). Rust probe: handshake, print `'V'`/`'I'`, stream silence 8/8 @ 48 kHz for 3 min on the interrupt pipes with the 240-frame × 4 geometry, log completion intervals. Rollback script to Ploytec. **[rev 1.2.0]** Not before the 1.2.0 3-hour soak and the Traktor run on the stock stack are done, and never on a gig day. | Clean 3-min stream, IN cadence 5.00 ms ± 1 packet, `'V'` = `33 01 14`, rollback verified twice. |
| **P2 Engine + Harvesta backend** | `db2usb` crate: codec with unit tests, bus, watchdog, power, health events; `Backend` impl in `app/src/audio.rs`; Output Routing A 1/2, C 3/4, B 5/6, D 7/8 unchanged. Launch only via `tools\laptop-run.ps1`. **[rev 1.2.0]** Reuse HV-038's cable-pull behaviour (no reset while absent, "disconnected, waiting" state, sound back ≤ 2 s after return, silence counted from the last callback) as the specification for the engine's arrival/removal handling. | 3-hour soak passes the soak report; cable-pull drill 2 s and 30 s recovers without a power cycle; forced stall (hold IN completions) recovers through the ladder. |
| **P3 ASIO DLL** | `db2asio` COM DLL registered under `HKLM\SOFTWARE\ASIO`; buffer sizes = multiples of 40 frames (default 240); `bufferSwitch` from IN completions; `kAsioResetRequest` on device loss, `kAsioOverload` on late host; Int32LSB. | Traktor 3.11.1 passes the same soak and drill on the new ASIO driver; latency reported and compared with the Ploytec 512 figure. |
| **P4 Package** | INF + cat signed with a locally trusted cert, install/uninstall/rollback scripts, `gig-check.ps1` check for which driver is bound. | Fresh install from the package on the laptop; no Test Mode; rollback works. |
| **P5 MIDI (optional)** | MIDI IN EP 0x83 (9-byte reads, drop 0xFD), MIDI OUT (open question: bulk EP 0x04 per the decompile vs. PCM-slot per Ozzy — settle with a USBPcap capture of Traktor sending MIDI), exposed via a virtual MIDI port. | Only if the user asks for DB2 MIDI in Traktor. |

### Standing constraints (from memory / project notes)

- Never two writers in `app/`; this session will not touch it.
- Launch any GUI/audio app on the laptop via `tools\laptop-run.ps1`, never directly over SSH.
- `cargo --features asio` only through `tools\asio-probe\build-asio.ps1` (sets `CPAL_ASIO_DIR`).
- Don't change system settings yourself; print the fix for the user. Driver binding changes in
  P1 need the user's go-ahead and a date that is not before a gig.
- Commit/push only when asked.

## Evidence and reference material

- `reference/parity/db2-root-cause.md` — findings, tagged observed/reported/inferred.
- `tools/db2/usb-desc.ps1`, `tools/db2/db2-fwver.ps1` — laptop probes (read-only).
- `C:\Claude\ArtCraft\db2-rea\` (outside the repo, not to be committed: decompiled vendor code):
  `decompile/*.c` and `*.strings.txt` (Ghidra dumps of `XONE_DB2.sys`, `XONEDB2W.sys`,
  `XONE_DB2_x64.dll`, `FWUpdater_XONE_DB2_v1.2.0.exe`), `downloads/` (A&H packages, extracted),
  `ozzy-notes/` (Ozzy's `.claude/re/*.md` protocol notes + README), `db2-ledger.md` (session
  ledger with hashes, registry dump summary, event-log findings), `db2-about-screen.jpg`.
- Ozzy source (MIT): `git clone https://github.com/mischa85/Ozzy` — `common/devices/ploytec/`,
  `tools/winusb-harness/`, `windows/driver/kmdf_bus.c` (watchdog constants).
- Laptop: `ssh carbon-nos`; worktree `C:\Claude\ArtCraft\harvesta-db2` (branch `db2-hardening`);
  USBPcap is installed there for captures; the Ploytec device-interface GUID is
  `{02B63B79-8974-4752-9F02-9CD7D07DF581}` (IOCTL 0x220008 = raw control request pass-through).
