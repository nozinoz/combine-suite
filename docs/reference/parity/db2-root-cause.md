# Xone:DB2 on Windows: the actual problem, and the fix that removes it for good

**Status 2026-11-06 (afternoon):** the mixer's audio firmware is now **1.2.0** (HV-035; `'V'` =
`33 01 14`, EP 0x05 and 0x86 are interrupt type, bInterval 1). Sections 1 and 2 were written
while it was on 1.0.2 and are kept as the record of that state; where a statement no longer
holds on 1.2.0 it is marked **[1.0.2 history]**. Section 4 holds what the traced stall on 1.0.2
taught us and the corrections that follow from it; section 5 is the 1.2.0 state.

Written 2026-11-06 from the vendor downloads at
<https://www.allen-heath.com/hardware/legacy-products/xonedb2/resources/>, Ghidra decompiles of the
Windows driver stack and firmware updater, the open-source Ozzy driver's protocol notes (MIT), and
read-only probes of the mixer on the laptop. Every claim below is tagged **[observed]** (seen in
code, a descriptor, a log or a document), **[reported]** (users or vendors said so) or
**[inferred]** (my conclusion from the above).

The laptop probes are reproducible: `tools\db2\usb-desc.ps1` (descriptors and open pipes through
the hub) and `tools\db2\db2-fwver.ps1` (audio-firmware version through the installed driver).
Neither writes to the mixer.

---

## 1. The actual problem

### 1.1 One sentence

**[1.0.2 history; the firmware is 1.2.0 since 2026-11-06 ~14:20]** Your mixer is running the
**first-generation Ploytec audio firmware (1.0.2)**, and the only
Windows driver that exists for it (Ploytec 2.9.91, built February 2018, written 2016) streams
audio through a design that **cannot recover from a single failed USB transfer**, while the
user-mode ASIO layer on top of it **never tells the DJ app that the stream has died**. The DJ app
keeps running, the decks keep moving, and the sound is gone until the mixer is power-cycled. That
is exactly the symptom reported by DB2 owners on Windows 11 in 2025 [reported: A&H forum, Feb and
Sep 2025].

### 1.2 The four layers, and what is wrong in each

**Layer 1: the mixer's USB audio firmware (Ploytec board inside the DB2).**

- The DB2 has two firmwares. "Code Version 2.2.2 / BL 1.00" on the About screen is the mixer's
  own operating firmware (DSP, effects, MIDI, X:Link), updated over MIDI SysEx by `DB2Update.exe`.
  It is current (December 2015 is the last release) and is **not** involved in the USB audio path
  [observed: release notes, updater strings].
- The USB audio board has its own firmware, read with vendor request `'V'` (0xC0/0x56). On your
  mixer it answers `33 01 02`, which the A&H updater formats as **1.0.2 (chip "3")** [observed:
  `db2-fwver.ps1`, formula from the decompiled `FWUpdater_XONE_DB2_v1.2.0.exe`].
- A&H's 2018 driver bundle says, in capitals, that audio firmware **1.2.0 is required**, that you
  must "check the mixer's Audio Firmware is up to date before opening your DJ software", and ships
  the updater in the same zip [observed: `READ ME 1st_XDB2_29910_SRN_iss3.pdf`]. Serato's
  known-issue note for "DB4/DB2 connects but won't play audio on Windows" has the same fix
  [reported].
- The firmware generations differ on the wire. 1.0.x exposes the PCM endpoints as **bulk** plus an
  isochronous "keep-alive" endpoint; 1.2.0 exposes them as **interrupt** endpoints and needs no
  keep-alive [reported: Ozzy's notes from USB captures of both]. Your mixer shows the bulk layout:
  `EP 0x05 bulk OUT 512`, `EP 0x86 bulk IN 512`, `EP 0x02 isoc OUT 4` [observed: `usb-desc.ps1`].
- On the sister product (DB4) the same firmware generation gap produced BSODs naming the Ploytec
  driver, application crashes and "not recognised" failures at gigs; the fixes that worked were
  audio-firmware updates [reported: A&H forum "Xone:DB4 issue", 2021-22].

**Layer 2: the kernel driver `XONE_DB2.sys` (Ploytec "UsbDriver", one code base for ~40 products).**
Decompiled with Ghidra. The bulk path, which is what your firmware uses, has these properties:

- Transfers are fixed: **7 IN and 7 OUT URBs of 128 KiB each** (256 × 512-byte packets), plus 9
  keep-alive isoc URBs. The control panel's "USB buffer length / number of buffers" settings
  (`PerformanceMode_USB_LEN/NUM`) only affect the interrupt and isochronous paths; they do nothing
  for bulk [observed: `FUN_f1022ad0`, `FUN_f1023a80`].
- The driver has **no timers at all**: no watchdog, no per-transfer timeout, no "no completions
  for N ms" detector [observed: no `KeSetTimer`/work items in the binary].
- Bulk completions do not wake the worker thread that resubmits transfers. **Only the keep-alive
  completions do.** If the keep-alive chain stops, audio stops [observed: wake sources of
  `FUN_f10292a0`].
- A completion with `STATUS_DEVICE_NOT_CONNECTED` or `STATUS_CANCELLED` is **silently discarded**:
  it is not counted, not reported, and the transfer slot is never released for reuse. The
  processing routine always waits on the oldest slot, so one such completion starves every later
  one and the stream goes quiet with `bStreamingStarted` still set [observed: `FUN_f1023e40`,
  `FUN_f1024620`, `FUN_f103c160`; the consequence is inferred]. *Section 4: the traced stall did
  not go through this path; no completion failed at all.*
- Any other failure runs one "stream broken" recovery. A second failure while that recovery is
  running is dropped ("already queued or currently processing"), leaving streaming stopped with
  nothing queued [observed: `FUN_f1029080`].
- A `mbDeviceHardwareFailure` flag, once set (by a failed control request after retries, a
  `QueryBusTime` error, or a "device gone" check), is **never cleared for the life of the device
  object**. With it set, every submit path returns early, restart is skipped, and the WDM audio
  devices refuse to attach [observed: `FUN_f1039180`, constructor is the only clear].
- The recovery path contains **unbounded waits** (loop until every slot is free; wait forever on
  cancel and port IOCTLs) on the same single thread that resubmits audio, so a hung cancel hangs
  the sound [observed: `FUN_f10244d0`, `FUN_f1053d90`].
- Power: the driver does **not** implement USB selective suspend or idle (no idle IRP, no
  `PoSetDeviceBusy`). On D3 it tears everything down; on return to D0 it **cycles the USB port**
  and relies on re-enumeration and a user-mode re-open [observed: `FUN_f104fac0`, `FUN_f1053d90`].

**Layer 3: the ASIO driver `XONE_DB2_x64.dll` (what Traktor and Harvesta talk to).**

- The audio thread does `WaitForSingleObjectEx(event, INFINITE)` on an event the kernel signals
  once per USB period. **No timeout, no watchdog.** When the kernel stops signalling, `bufferSwitch`
  simply stops being called [observed: `FUN_180012f20`].
- The host is **never told**. `kAsioResetRequest` is only sent on a format or latency change; on
  device loss or a dead stream nothing is sent, and no `ASE_NotPresent`/`kAsioOverload`/
  `kAsioResyncRequest` ever reaches the app [observed: all `asioMessage` call sites].
- Device removal is noticed only by a 100 ms poll and `WM_DEVICECHANGE` posted to a hidden window
  on whichever thread created the driver; if that thread does not pump messages, removal is never
  processed [observed: notify thread, `PGDeviceManagerWnd`].
- The buffer size is pinned: the registry holds `DefBufferSize=512, DefBufferSize_Force=1`, which
  makes `getBufferSize` return min = max = 512 (the control panel's "most relaxed" preset 6, which
  also wrote `PerformanceMode_USB_LEN=5, _NUM=4`). The driver would otherwise offer 32..4096
  [observed: registry + `FUN_18000b810`].
- No MMCSS ("Pro Audio") registration; thread priority only [observed: imports].
- Minor: `stop()` from inside `bufferSwitch` deadlocks; a failed `CreateThread` on start leaves a
  "running" stream with no callbacks; `start()` is not idempotent [observed].

**Layer 4: the host (ThinkPad X1 Carbon, Windows 11, Intel xHCI).**

- The laptop is Modern-Standby only (`powercfg /a`: S0 Low Power Idle). The System log shows
  Windows repeatedly deciding the DB2 is "draining system power when system is idle" and trying to
  remove it (`USBHUB3` event 196, VID 0A4A PID FFD2; each attempt failed only because I/O was
  observed at that moment) [observed: event log 2026-11-05]. A driver with no idle support on a
  Modern Standby host is exactly the combination that produces a D3/D0 cycle at the wrong time.
- The Ploytec driver predates xHCI-only machines; the DB4 reports cluster on newer chipsets
  [reported]. The keep-alive scheduler assumes bus-frame timing with a 45 ms lookahead; a longer
  scheduling hiccup triggers a full stream restart with a 300 ms sleep [observed: `FUN_f1035b40`].
- A&H's own install notes require a High Performance power plan and USB selective suspend
  disabled [observed: release notes]; `tools\gig-check.ps1` already checks these.

### 1.3 How the layers combine into the symptom

Any transient on the bus (a port power event, a host scheduling stall longer than the keep-alive
window, a device-side endpoint hiccup, one cancelled URB during a power transition) reaches
layer 2, which either drops it silently or latches a flag that disables recovery. Layer 3 then
waits forever and says nothing to Traktor. The only thing that resets layer 2's latched state is
a new device object, i.e. re-enumeration, i.e. the power cycle you have to do by hand. Harvesta's
new supervisor (branch `db2-hardening`) can detect the silence and reopen the ASIO stream, but it
cannot clear a latched kernel flag, so it does not fix this either.

What is **not** the problem: the mixer's operating firmware (2.2.2 is current), the mixer's
hardware (the silent 3-second probe streamed cleanly twice at 512 frames with no errors), the
cable or port by itself, and Harvesta's engine.

What I had **not** done when this was written: reproduced the cut-out on this laptop. That changed
the same day: the 1.0.2 trace soak caught two stalls, one of them fully traced. Section 4 is the
record. In short, the traced stall was **not** a bus disturbance reaching layer 2; it was the
device itself going quiet while the bus stayed clean, and layers 2 and 3 having no deadline with
which to notice.

---

## 2. The complete solution

Three tiers. Tier 0 is a prerequisite and is cheap. Tier 1 is the permanent fix and is the
substantial work. Tier 2 is host hygiene that applies either way.

### Tier 0: put the mixer on audio firmware 1.2.0 (prerequisite, ~1 hour)

**Done 2026-11-06 ~14:20** (the user ran the updater with Harvesta-dev guiding; it read
"1.0.2(k3)" before and "1.2.0(k3)" after, no errors, no USB 2.0 message; verified by
`db2-fwver.ps1` = `33 01 14` and `usb-desc.ps1` = EP 0x05 / 0x86 interrupt, 512 B, bInterval 1;
EP 0x02 isoc, 0x83 and 0x04 bulk unchanged; still `VID_0A4A PID_FFD2 REV_0200`). The steps below
are kept as the record of how it was done.

This is the step A&H mandated in 2018 and that fixed the related DB4 crashes. It moves the mixer to
the interrupt-endpoint generation that every driver written since (A&H's 2.9.91 design target,
Ozzy's tested DB2 support) is built against, and it removes the keep-alive dependency that makes
the bulk path so brittle.

1. Backup nothing is needed on the mixer side; the updater writes only the USB board.
2. Close every audio and MIDI application. Disconnect the mixer, power it off.
3. Run `FWUpdater_XONE_DB2_v1.2.0.exe` (from `XDB2_29910.zip`, SHA-256 of the zip
   `4d291f14…c43a7d0`; the embedded image is identical to the Mac updater's `ahdb2_v120.bin`,
   SHA-256 `6c158cc5…979d0b2`) as administrator. It shows "Device not detected".
4. Connect and power on the mixer. It should show "Current firmware version is 1.0.2". Click
   "write firmware". Follow the unplug/replug prompts exactly; do not interrupt power.
5. No special port, hub or cable is needed. The updater contains the message "the device to
   update must be connected to a USB 2.0 port", but in this build it sits on a timer handler
   (timer id 1) that no code ever arms; the only timers it starts are 0x7b, 0x7c and the 500 ms
   device poll 0x1267 [observed: decompile, every `SetTimer` call]. Its real gates are the
   installed driver version (must be at least 2.9.12.0; the laptop has 2.9.91.0) and the `'V'`
   read, both of which already succeed on the laptop's xHCI port, where the mixer enumerates at
   high speed [observed: `usb-desc.ps1`]. Use the same USB-B cable and port you use for Traktor.
   Only if the updater still refuses: the Mac `.app` in `DB2_V3.49-AFW_V1.20.zip` or any other
   Windows PC with the 2.9.91 driver installed. (One Windows 11 + AMD user reported the update
   failing outright [reported]; this laptop is Intel.)
6. Verify: `tools\db2\db2-fwver.ps1` must print `01 14` → 1.2.0, and `tools\db2\usb-desc.ps1` must
   show `EP 0x05 interrupt` and `EP 0x86 interrupt`.
7. Re-run the silent ASIO probe (`asio-probe --open 8 48000`) and a Traktor sanity check.

Risk: low but not zero (a firmware write). Rollback: the 1.0.2 image is not published, so there is
no official way back; this is a one-way step, which is why it is listed with its verification.

### Tier 1: replace the Ploytec stack with our own user-mode driver (the permanent fix)

**Why this shape.** The goal is "no kernel code of ours, no test signing, Secure Boot stays on,
and every failure mode above has an owner":

- **WinUSB** (Microsoft-signed, in every Windows) becomes the kernel driver for `USB\VID_0A4A&PID_FFD2`.
  Binding it needs only an INF + catalog signed by a locally trusted certificate (what Zadig/libwdi
  automates); the binary that runs in the kernel is Microsoft's. The mixer is composite (two
  vendor-class interfaces), so WinUSB is bound at the device level and interface 1 is reached with
  `WinUsb_GetAssociatedInterface`, as Ozzy's WinUSB harness does on the DB4 [observed: Ozzy
  `tools/winusb-harness`].
- **A user-mode engine** (Rust, in this repo) implements the Ploytec protocol. Everything needed is
  documented in Ozzy's notes and code (MIT) and matches what the decompiled Ploytec driver does:
  - Handshake on EP0: `'V'` read; `'I'` read (DB2 answers 0x12); `GET_CUR` rate; `SET_CUR 48000`
    to `wIndex 0x86` then `0x05` (A&H's Windows driver sends it 7×; 2× is known to work); verify;
    `'I'` confirm write (`wValue 0x32`); 500 ms; clear halt on 0x86 and 0x05. There is no
    start/stop request: streaming is "transfers in flight".
  - Framing (512-byte layout, 48 kHz, 8/8): OUT packet = 10 frames × 48 B bit-interleaved PCM +
    MIDI slot + control byte + 30 B pad; IN packet = 8 frames × 64 B. Transfers must be whole
    packets. Codec reference: Ozzy `ploytec_codec.c`.
  - Clocking: no feedback endpoint; the device NAKs OUT until it has room, so the device clock is
    the cadence of OUT completions. IN and OUT are free-running, completion-driven.
  - Extra facts from the decompiled Ploytec driver that Ozzy does not use [observed]: a vendor
    **soft-reset request `'r'` (0x40/0x72, no data)**, which the driver sends as its last resort
    ("RESET REQUEST TO DEVICE") and which our recovery ladder can try *before* a port cycle; the
    `'I'` byte's bits 0x10 (always set) and 0x20 (selects the 8-channel IN packing; your mixer
    reads 0x32 = both set plus bit 0x02 = internal clock); MIDI OUT as plain bytes padded with
    0xFD on bulk EP 0x04 and MIDI IN as 9-byte reads on EP 0x83 (Ozzy says MIDI OUT rides in
    the PCM packets instead; both are in evidence, so MIDI is left for phase P5 to settle with a
    USBPcap capture); and, after Tier 0, the registry `PerformanceMode_USB_LEN/NUM` become live
    (interrupt path: URB = LEN ms of whole 512-byte packets, NUM in flight), so your current
    `5 ms × 4` setting is the "relaxed" preset, not a fixed property of the bulk path.
- **Two front-ends on the engine:**
  1. A native Harvesta backend (`Backend` trait in `app/src/audio.rs`) that bypasses ASIO
     entirely: lower latency, one fewer layer, and the health log sees the USB layer directly.
  2. A user-mode **ASIO COM DLL** for Traktor (registered under `HKLM\SOFTWARE\ASIO`; user-mode
     DLLs need no driver signing). It drives `bufferSwitch` from IN completions, offers whole-packet
     buffer sizes (multiples of 40 frames; 240 = 5 ms is a good default), and implements the
     messages the Ploytec DLL never sends: `kAsioResetRequest` on device loss, `kAsioOverload` on
     a late host.
- **Reliability design, each item mapped to a failure found above:**
  - 4 OUT + 4 IN transfers in flight, whole-packet sizes, `RAW_IO` on the IN pipe (WinUSB
    otherwise hands the controller one read at a time and the device overflows) [observed: Ozzy].
  - Engine thread on MMCSS "Pro Audio" at TIME_CRITICAL; completion port, no sleeps in the path.
  - Watchdog: no completion on a pipe for 100 ms → log; 500 ms with the other pipe alive → recover:
    abort pipes, 120 ms quiet, re-select alternate settings, re-handshake, clear halts; if the IN
    pipe stays dead, cycle the port (hub IOCTL `IOCTL_USB_HUB_CYCLE_PORT`, or a PnP
    disable/enable of the device node) and re-open on arrival. At most one recovery per 10 s,
    every step bounded by a timeout. This replaces the Ploytec driver's dropped statuses, latched
    flag and unbounded waits.
  - Device arrival/removal via `CM_Register_Notification`, not a hidden window; automatic re-open
    within seconds of a replug (Harvesta's supervisor already handles the application side).
  - Power: `WinUsb_SetPowerPolicy(AUTO_SUSPEND=false)` on the handle, a `PowerSetRequest`
    (system-required) while streaming, and the device's "allow the computer to turn off this
    device" cleared in the INF. This is the layer-4 fix the Ploytec driver never had.
  - The isoc keep-alive is not implemented; Tier 0 makes it unnecessary (interrupt firmware). If
    Tier 0 cannot be completed, the engine must add the EP 0x02 keep-alive (WinUSB supports
    isochronous on Windows 8.1+), which is the one part of the protocol Ozzy has not exercised.
  - Health: every recovery, stall, late completion and handshake result goes to the existing
    `%APPDATA%\Harvesta\logs\health-*.jsonl` so `tools\soak-report.ps1` judges it.
- **MIDI**: your Traktor setup uses only the two X1s as controllers, so DB2 MIDI is optional. It
  can be added later (MIDI in on EP 0x83, MIDI out in the OUT packet slots, exposed through a
  virtual MIDI port or Windows MIDI Services).

**Phases and what "done" looks like** (sequential; each ends with a measurement on the laptop):

| Phase | Work | Done when |
|---|---|---|
| P1 Probe (1-2 days) | Bind WinUSB on the laptop (keep the Ploytec package installed for rollback via `pnputil`). Rust probe: handshake, `'V'`, stream silence 8/8 @ 48 kHz, log completion timing. | Clean 3-minute stream, timing jitter ≤ one packet, `'V'` = 1.2.0, rollback to Ploytec verified. |
| P2 Engine + Harvesta backend (about a week) | Engine crate (`app/` or a sibling crate), codec with unit tests against Ozzy's known-good frames, watchdog, power policy, health log. Harvesta `Backend` impl. | 3-hour soak passes `soak-report.ps1`; cable-pull drill (2 s and 30 s) recovers without a power cycle; port-cycle recovery tested by forcing a stall. |
| P3 ASIO DLL (about a week) | COM DLL (Rust `windows` crate or C++), registration, buffer sizes, reset/overload messages, control panel optional. | Traktor 3.11.1 runs the same 3-hour soak and drill on the new ASIO driver. |
| P4 Package (1-2 days) | INF + catalog signed with a locally trusted certificate, install/uninstall scripts, `gig-check.ps1` checks for the binding. | Fresh install on the laptop from the package; Secure Boot on; no Test Mode. |
| P5 MIDI (optional) | As above. | Only if you ever want DB2 MIDI in Traktor. |

**Alternatives considered and why not:**

- *Ozzy's Windows driver as-is*: kernel (KMDF/ACX), test-signed (Secure Boot off, "Test Mode"), no
  ASIO, tested only on the DB4. Its engine and notes are the right reference; its packaging is not
  gig-safe.
- *Our own kernel driver*: attestation signing needs an EV certificate and Partner Center; no
  benefit over WinUSB for one device on one laptop.
- *Stay on Ploytec and script a USB port cycle from Harvesta's watchdog*: workable as a stop-gap
  (and cheap: ~1 day on `db2-hardening`), but it is a reset after the sound has already gone, it
  cannot help Traktor, and it keeps all of layers 2-3. Worth doing only if Tier 1 is postponed.
  *Adopted as the interim measure on 2026-11-06 (HV-037), using the stock driver's own
  `PGIOCTL_CYCLE_PORT`; see section 4.4.*

### Tier 2: host hygiene (applies to both stacks; mostly already in `tools\gig-check.ps1`)

- High Performance plan; USB selective suspend disabled; for the DB2's hub, "Allow the computer
  to turn off this device" off; Wi-Fi/Bluetooth off during a set.
- Modern Standby: keep the laptop on mains and awake (Harvesta should hold a system-required
  power request while a deck is playing; Tier 1 includes it, and it is a one-line addition to
  `db2-hardening` for the ASIO path too).
- Direct port, no hub, the short USB-B cable already in use.
- The 3-hour soak and the cable-pull drill in `reference/parity/db2-hardening.md` remain the
  acceptance test for whichever stack is in use.

---

## 3. Evidence index

- Downloads (SHA-256 recorded in the session ledger): `XDB2_29910.zip`, `DB2_V3.49-AFW_V1.20.zip`,
  `XONE_DB2_222_Pc.zip`, `Xone-DB2_2.2.2_Mac.zip`, release notes and user guide.
- Installed stack on the laptop (hash-identical to the download, x64_Win10 variant):
  `xone_db2.sys` 2.9.91.0, `XONEDB2W.sys`, `XONEDB2M.sys`, `xone_db2_x64.dll` (ASIO CLSID
  `{4DA93B10-BAEB-4F1E-9A87-3671FC08B5B9}`), device-interface GUID
  `{02B63B79-8974-4752-9F02-9CD7D07DF581}`.
- Decompiles: Ghidra 12.1.4 headless, full C + string dumps of the three binaries and the updater
  (session scratchpad `ghidra/out`). Function addresses cited above refer to those dumps.
- Laptop probes: `usb-desc.ps1` (descriptors, 5 open pipes), `db2-fwver.ps1` (`'V'` = `33 01 02`,
  `'I'` = `0x32`, driver 2.9.91.0), System event log (USBHUB3 196), `powercfg /a`, registry
  `Services\XONE_DB2_USB\Parameters*`.
- Ozzy (MIT): `common/ozzy_devices.def`, `common/devices/ploytec/*`, `.claude/re/*.md`,
  `tools/winusb-harness/`, `windows/driver/kmdf_bus.c` (watchdog constants).
- Community: A&H forum threads 14417 (DB2 Win11 cut-outs), 10739 (DB4 BSOD/firmware), 15024
  (Ozzy announcement; "bulk vs interrupt" firmware statement), 12553; Serato KB 115000287933.

---

## 4. What the traced 1.0.2 stall taught us (2026-11-06)

Source: Harvesta-dev's ETW trace of the 1.0.2 soak (`runs\usbtrace-soak-20261106\usb-stall-132355.etl`
on the laptop, 3.68 M events, none lost), reported through Harvesta-Reqs; checked here against the
decompile. Run: v0.4.0, Balanced power, preset 5 ms × 4 with 512 forced. Two firmware stalls in
146 min (13:23:55 traced; 14:01:44 not traced, 25 s of silence).

### 4.1 What the trace shows [observed]

- 13:23:54.81, 100 min in. **EP 0x86 (PCM IN, bulk, TransferFlags 1, 128 KiB URBs):** one
  completion every 42.6 ms, then none. All 7 pending URBs stayed pending, with no error, until the
  `pnputil` restart cancelled them 21 s later (0xC0010000).
- **EP 0x05 (PCM OUT, bulk):** completions continued, but at 7–8/s instead of 18–19/s.
- **EP 0x02 (isoc keep-alive):** 20 per 100 ms throughout, unbroken.
- **EP 0x83 (MIDI IN):** 5 idle reads pending, TransferFlags 3, cancelled at the restart.
- No failed transfer, no port reset, no hub event before the stall; no USBHUB3 event 196 that day.
- Harvesta's four ASIO reopens changed nothing; only the device restart cleared it.

### 4.2 Reading, with the arithmetic

- **42.6 ms is exactly the sample clock.** One IN URB = 128 KiB = 256 packets × 8 frames = 2048
  frames = 42.67 ms at 48 kHz. IN was device-paced at full rate up to the last completion, then
  zero. An abrupt state change in the device, not a drift and not a buffer-full condition.
- **OUT did not "keep working".** One OUT URB = 256 packets × 10 frames = 2560 frames = 53.3 ms =
  18.75/s, which is the pre-stall rate. 7–8/s is 40 % of that: the device accepted OUT data at
  about 0.4× real time, i.e. it NAKed most OUT tokens. So the device's audio-rate engine (the part
  that commits one IN packet and releases one OUT packet per sample-clock step) stopped for **both**
  directions; the OUT FIFO still drained slowly by some other path. [inferred] The mixer's audio
  from the laptop was therefore also broken from that moment, not only the recording path.
- **The keep-alive proves nothing.** EP 0x02 is isochronous OUT; isochronous transfers have no
  handshake, so the host completes them on schedule whether or not the device listens. "Keep-alive
  unbroken" is expected with the device fully dead.
- **Not a host polling gap.** With 7 IN URBs pending the xHCI issues IN tokens continuously, so
  Ozzy's DB4 observation ("bulk IN dies if the host stops polling for a few ms") cannot be the
  trigger here. The trigger was inside the device.
- **Why the host saw nothing.** A device that NAKs forever is indistinguishable, at the host, from
  a slow device: no error, no completion, no STALL PID. The stock driver's only recovery triggers
  are a STALL/halt completion (`PGDevice::onAjInPipeHalted`, `FUN_f1037e60`), a failure status in
  a completion (`dispatchHandleStreamBroken`) and streaming stop. **There is no time-based
  trigger.** [observed] So this stall is the "unbounded waits, no watchdog" layer of section 1.2
  exactly, and *not* the "dropped DEVICE_NOT_CONNECTED/CANCELLED completion" layer: no completion
  failed.
- **The stuck pipe is EP 0x86** [observed, two ways]: the only URB builders with
  `TransferBufferLength = 0x20000` are the two PCM builders (`FUN_f1022a90` IN, `FUN_f1022cc0`
  OUT); the MIDI/aux reads go through `FUN_f1024b50`, capped at the object's construction size
  (0x200 or 0x400) and flagged `SHORT_TRANSFER_OK` (TransferFlags 3). The trace shows exactly that
  split (128 KiB / flags 1 vs. small / flags 3).

### 4.3 Corrections to sections 1–2

1. Section 1.3's "any transient on the bus reaches layer 2" is one failure class; the one that was
   actually caught is a **device-side hang with a clean bus**. Both are covered by the same fix (a
   deadline on IN completions plus a recovery ladder), but the watchdog must be on **IN
   completions only**: OUT and isochronous completions would have reported "alive" for 21 s.
2. The "slot starvation from silently dropped completions" mechanism remains [observed] in the
   code but is **not** what happened; keep it as a secondary risk.
3. Modern Standby (layer 4) was not involved in this instance (no event 196).
4. The next-stall checklist (now in HV-032): run `tools\db2\db2-fwver.ps1` **once** before any
   restart. If `'V'` answers, EP0 is alive in the wedged state and the vendor `'r'` soft reset is
   a candidate recovery step; if it does not, only a host-side port cycle works. Try it once:
   `deviceRequest` (`FUN_f10532a0`) latches `mbDeviceHardwareFailure` after 5 failed retries and
   then refuses every later request. Also note what the user heard.

### 4.4 Recovery paths the stock driver exposes to user mode [observed]

The IOCTL dispatcher (`FUN_f104d940`, cases 0x220000–0x220100) offers no per-pipe abort or reset.
The raw control-request pass-through (0x220008 → `deviceRequest`) accepts only vendor (0x40) and
class (0x20) request types and rejects standard requests, so `CLEAR_FEATURE(ENDPOINT_HALT)` cannot
be sent from outside (it would only reset the device-side data toggle anyway). What is reachable:

- **`PGIOCTL_CYCLE_PORT`, IOCTL 0x22001c on the `\CONTROL` interface**, no input or output buffer,
  no gating beyond the device being present: logs, calls `FUN_f1059b20` (stops streaming,
  unconfigures) and `FUN_f1053d90`, which sends `IOCTL_INTERNAL_USB_CYCLE_PORT` (0x22001f) down the
  stack. The hub drops and re-enumerates the port: the same effect as a cable pull, from user mode,
  no administrator rights, no `pnputil`. **Adopted as HV-037** (Harvesta's supervisor issues it on
  `stream_stalled`, `pnputil` kept as fallback; opt-in trial first). Safe-use notes: section 4.5.
- **Vendor `'r'` soft reset** through 0x220008 (setup `40 72 0000 0000 0000`): the driver's own
  `WORK_CALL_REPLUG` ("RESET REQUEST TO DEVICE") sends exactly this and the device re-enumerates
  itself. Works only if EP0 still answers in the wedged state (unknown; see 4.3 item 4).
- The driver's internal ladder, never reached without an error completion:
  `DO_WORK_RESTART_STREAM` → if the device is present, `FUN_f1057ec0` =
  `IOCTL_INTERNAL_USB_GET_PORT_STATUS` then `IOCTL_INTERNAL_USB_RESET_PORT` (0x220007) and
  re-init; otherwise the port cycle above. Our own ladder (HV-036) mirrors it: abort + resubmit
  EP 0x86 → `'r'` (only if EP0 answers) → port reset → port cycle, at most one recovery per 10 s.

### 4.5 Port-cycle safe-use notes (HV-037) [observed unless marked]

What IOCTL 0x22001c does, in order, all synchronously inside the call: `stopStream` (clears
streaming-started, `IoCancelIrp` on every audio IRP, polls 1 ms/10 ms **without an upper bound**
until the in-flight counters are zero, up to 1 s each for the MIDI engine and the async port) →
unconfigure (`SELECT_CONFIGURATION` with a NULL configuration, 2 × 1 s waits then an infinite one)
→ `IOCTL_INTERNAL_USB_CYCLE_PORT` to the hub, **waited for without a timeout**. It returns the
hub's status (0 on success), with no output. The hub then drops the port and re-enumerates; PnP
surprise-removes the old device stack (`+0x3d8` = 1, every later IOCTL on any old handle fails
with `STATUS_DELETE_PENDING` 0xC0000056 = Win32 303) and a new stack is created from scratch: a
fresh `PGDevice`, so the hardware-failure latch, the fw-update flag and the client counters all die
with the old object. The new stack does **not** stream on START; streaming begins when a client
attaches (ASIO open / WDM attach), so the ASIO side must reopen.

Rules for the tool:
1. Open `\CONTROL` (at most 4 such handles may exist; a 5th fails), call
   `DeviceIoControl(h, 0x22001c, NULL, 0, NULL, 0, &n, NULL)`, **close the handle as soon as it
   returns**. Windows cannot finish removing the old devnode while any handle is open, so the
   re-arrival waits for it; the ASIO DLL's `\IO_ASIO` handle must be closed too.
2. Run the call on a thread you can abandon, with your own overall timeout; `CancelIoEx` will not
   shorten it. A healthy case is tens of ms to a few seconds.
3. **Never issue it twice.** All IOCTLs, creates and closes on the device serialise on one kernel
   mutex: a second call blocks for the whole first cycle and then either fails with 303 (if the
   surprise removal has landed) or runs a full second cycle. The same mutex means an ASIO close
   issued during the cycle hangs until the cycle completes: order the sequence *cycle → wait for
   removal → close ASIO → wait for arrival → reopen*, not the reverse.
4. Not when the device is absent: the call fails with 303 (or the path no longer opens). HV-038's
   "disconnected, waiting" state must gate it.
5. Not combined with the fw-update IOCTLs 0x220094/0x2200a0, and not inside the driver's own
   D0 power transition (it runs the same cycle there).
6. Wait for the device-interface arrival notification, not a fixed sleep; the IOCTL gate opens
   only after the new stack's START completes (which includes a 50 ms sleep after
   `SELECT_CONFIGURATION`). [inferred] Windows delivers the arrival after START.
7. Verification: the driver writes `LAST_CONFIG_RESULT` and `LAST_CONFIG_RESULT_USBD` under
   `Services\XONE_DB2_USB` on every configuration; `db2-fwver.ps1` answering afterwards is the
   simplest check. A Windows MIDI client sees the DB2 MIDI port vanish and reappear.

Alternatives inside the stock driver, for the record: the driver's **own** recovery for the DB2
family is the gentler port reset (`FUN_f1057ec0`: `IOCTL_INTERNAL_USB_RESET_PORT`, no PnP removal,
handles survive), but no IOCTL triggers it directly; 0x220024 (set channels) and 0x220064 (set
selectors) end with it only when their settings actually change, which is not a clean lever. The
vendor `'r'` through 0x220008 is recognised by the driver as "RESET REQUEST TO DEVICE - from ASIO"
and makes the device re-enumerate itself (same PnP consequences as the cycle); it needs EP0 alive.

## 5. The 1.2.0 state (from 2026-11-06 ~14:20)

- Firmware `'V'` = `33 01 14` → 1.2.0 (k3). EP 0x05 OUT and EP 0x86 IN are **interrupt**, 512 B,
  bInterval 1; EP 0x02 isoc OUT, EP 0x83 bulk IN and EP 0x04 bulk OUT unchanged; same VID/PID/REV.
- **Observed baseline** (Harvesta-dev's 4-minute traced check, v0.4.0, Balanced, preset 5 ms × 4,
  512 forced, trace started before a power cycle): EP 0x02 **0 transfers** (no keep-alive on this
  firmware). PCM IN EP 0x86: interrupt, TransferFlags 3, **15,360 B per URB every 5.00 ms**, 4 in
  flight, 3.07 MB/s. PCM OUT EP 0x05: interrupt, TransferFlags 2, **12,288 B per URB every
  5.00 ms**, 4 in flight, 2.46 MB/s. All completions succeeded; 0 stalls; Harvesta callbacks
  0.60 ms average, 4.05 ms worst.
- The arithmetic matches the registry preset: 5 ms = 240 frames; 240 / 8 = 30 IN packets × 512 =
  15,360 B; 240 / 10 = 24 OUT packets × 512 = 12,288 B; NUM = 4 in flight. So on this firmware the
  stock driver's `PerformanceMode_USB_LEN/NUM` are live (section 2's statement holds), the
  128 KiB bulk geometry of section 4 is **[1.0.2 history]**, and the keep-alive dependency of
  section 1.2 is gone.
- Side effect seen by Harvesta: bufferSwitch now follows the 5 ms transfer grid while the forced
  512-frame ASIO buffer is 10.67 ms, giving 149 intervals > 1.5 periods in 4 min (longest 19.4 ms)
  against 46 in 100 min on 1.0.2. Whether a 480-frame buffer (two transfers) evens this out is an
  open analysis item (question G from Harvesta-Reqs), not a change for the 3-hour soak.
### 5.1 How the stock driver streams on 1.2.0 [observed, decompile]

- Pipe choice is by endpoint type from the configuration descriptor: no bulk IN pipe → the
  interrupt-IN bank; for PID 0xFFD2 an interrupt OUT with wMaxPacketSize 0x200 replaces the bulk
  OUT ("IntEP found"). `resumeStreaming` then runs `PGDevice::interruptAudioRun`
  (`FUN_f1025ce0`), not `bulkAudioRun`. (The macOS driver differs: there the Xones stay on the
  bulk run function; that note does not apply to Windows.)
- Geometry: URB bytes = floor(48000 × LEN ms / 1000 / framesPerPacket) × 512, framesPerPacket
  = 8 IN / 10 OUT. LEN=5 → 30 and 24 packets. **IN depth is hard-coded at 4**; NUM (2..4) sets
  only the OUT depth. LEN=5 is the only value where IN and OUT URBs have equal duration (OUT is
  floor(48·LEN/10) packets: 4, 9, 14, 19, 24). Flags: IN 3 (`SHORT_TRANSFER_OK`: a short
  completion is a success; whole 512-B packets are decoded, a trailing partial packet is
  dropped), OUT 2. Both pipes get `ABORT_PIPE` + `SYNC_RESET_PIPE_AND_CLEAR_STALL` at run start.
- No keep-alive: the EP 0x02 chain is started only from `bulkAudioRun`. Resubmission is
  one-for-one from the completion routine (DPC); there is no other scheduler, no timer and no
  deadline anywhere in the driver (every wait is infinite or a poll of an already-cancelled IRP).
- Error handling in the completion routines: status 0 → decode and resubmit; `CANCELLED` /
  `DEVICE_NOT_CONNECTED` / missing URB → logged and dropped, no recovery; any other non-zero
  status → `irqlOnStreamBroken` (stop stream, cancel + drain with an **unbounded** poll,
  reconfigure, resume; the 11th attempt queues `WORK_CALL_REPLUG`). LEN/NUM are re-read on every
  IN completion, so a live change via IOCTL 0x2200d0 applies at the next submit.
- **The section 4 stall would look identical here:** 4 IN URBs pending forever, no error, no
  log line, OUT resubmitting silence as long as the device ACKs, until something external cancels.

### 5.2 Stock ASIO DLL facts that HV-037/HV-038 depend on [observed, decompile]

- `init()` always returns ASIOTrue; `getErrorMessage` is "USB hardware not found." with or without
  a device. With no device: `getSampleRate` = 44100 (a hard-coded default, kept at the last value
  after a removal), `getChannels` = registry `LastInputs/LastOutputs`, `getBufferSize` from the
  registry, `createBuffers` and `start` succeed silently, no callback ever comes.
  **Deterministic absent signals:** `canSampleRate(48000)` ≠ 0 / `setSampleRate(48000)` = −995
  (`ASE_NoClock`), valid at cold start and after a removal; before `init`, the DLL's own test:
  `SetupDiGetClassDevs(GUID, DIGCF_PRESENT|DIGCF_DEVICEINTERFACE)` finds no interface; deepest:
  open the interface path and `DeviceIoControl(0x22004c)` → 0x20079c.
- Hotplug in the DLL is a hidden window (created on the thread that called `init`) receiving
  `WM_DEVICECHANGE`; the DLL never calls `RegisterDeviceNotification` and has no message pump of
  its own. **If the init thread does not pump messages, the DLL never sees a removal or an
  arrival**, never closes its handles and never reopens. (The cable-pull drill shows Harvesta's
  instance *did* receive a `kAsioResetRequest` at re-arrival, so in Harvesta's thread model the
  hidden window is served and the DLL's removal/arrival handling is live there.) On a seen
  arrival it reopens; if rate or
  channel count differs from its cache (always the case on the first arrival after a cold start)
  it stops and sends `asioMessage(kAsioResetRequest)`; otherwise it restarts by itself. On a
  removal it stops the audio thread and closes handles without telling the host.
- bufferSwitch pacing: the kernel sets the client event once per completed IN transfer (every
  LEN ms); the DLL's audio thread then calls bufferSwitch once per full ASIO buffer available
  (several per wake if needed; beyond a 64-buffer backlog it drops buffers silently). With 240-frame
  transfers and a 512-frame buffer the callback grid is bimodal 10 / 15 ms (13 % of intervals are
  15 ms; the 19.4 ms worst case is 15 ms plus wake latency). A 480-frame buffer would fire on
  every second wake, a flat 10 ms grid. `getBufferSize`/`createBuffers` accept any value in
  32..4096 with `DefBufferSize_Force=1` (no power-of-two check in DLL or kernel; only the control
  panel's list is powers of two), the ring code uses modulo not masks, so 480 is admissible from
  the registry (device absent, or pushed live with IOCTL 0x2200d0 id 0x31). Whether Traktor
  accepts a non-power-of-two forced size is untested.

- Open until the 1.2.0 soak: whether the device-side hang of section 4 recurs on this firmware.
  The decompile cannot tell; the interrupt-endpoint change alone does not address a firmware
  engine that stops committing packets, but 1.2.0 is a different build with field reports of
  ending lockups. Either way the stock stack still has no deadline on either firmware, so HV-036
  stays the permanent fix and HV-037 the interim one.
