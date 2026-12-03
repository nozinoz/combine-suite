# Xone:DB2 audio firmware 1.0.2 → 1.2.0: checklist for the user (Tier 0)

## Done 6 Nov 2026, about 14:20, by the user at the laptop, Harvesta-dev guiding

- **Before:**
  - db2-fwver: `V 33 01 02`, firmware 1.0.2 (k3).
  - usb-desc: EP 0x05 and 0x86 bulk, plus 0x02 isoc, 0x83 bulk and 0x04 bulk.
  - Laptop on mains. Harvesta was quit after the cable-pull drill; Traktor was not running.
- **The updater:** hash checked on the laptop again. It read "Current firmware version is 1.0.2(k3)" before the write, and "Current firmware version is 1.2.0(k3)" after it. It gave no errors and no USB 2.0 message. The DB2 was then switched off and on.
- **After:**
  1. db2-fwver: `V 33 01 14`, firmware 1.2.0 (k3). Pass.
  2. usb-desc: **EP 0x05 interrupt and EP 0x86 interrupt**, all 512 bytes with bInterval 1. Pass. EP 0x02 isoc, 0x83 bulk and 0x04 bulk are unchanged.
  3. Windows still lists `USB\VID_0A4A&PID_FFD2`. The revision is unchanged (REV_0200, bcdDevice 0200), so Harvesta's restart task still matches. Pass.
  4. **The 4-minute soak with the trace, 14:31–14:36: pass.**
     - **How it ran:** the trace started at 14:31:20, the DB2 was power-cycled 14:31:35–14:31:47, and the soak played 14:32:14–14:36. Still v0.4.0, Balanced, preset 5 ms × 4 with 512 forced.
     - **No isochronous transfers at all:** the EP 0x02 keep-alive is gone.
     - **PCM IN (0x86, interrupt, TransferFlags 3):** 15,360 bytes every 5.00 ms (200 a second, single gaps from 0.9 to 8.8 ms), with 4 requests in flight. That is 3.07 MB/s, the same rate as the 128 KiB every 42.67 ms on 1.0.2. The size follows the preset: 5 ms × 4 now takes effect.
     - **PCM OUT (0x05, interrupt, TransferFlags 2):** 12,288 bytes every 5.00 ms, 4 in flight, 2.46 MB/s (as on 1.0.2).
     - **Every transfer succeeded.**
     - **Harvesta:**
       - the first open called back at once, with no silent open;
       - 0 stalls and 0 device events;
       - callbacks averaged 0.60 ms, and the slowest took 4.05 ms;
       - no interval over 2 periods. 149 intervals went over 1.5 periods, the longest 19.4 ms. That is more than the 46 in 100 min on 1.0.2, because callbacks now follow the 5 ms transfers. It is not a dropout, but watch it in the 3-hour soak.
     - **Not verified:** which pipe is which endpoint, from UCX's own setup events. Their pipe handles didn't line up in either trace. The endpoints above come from the transfer flags and sizes, and from the endpoint list of the DB2 just before it was switched off.
     - **Files:** `runs\usbtrace-fw120-check\usb.etl` and `runs\fw120-check-4min\` on the laptop.
  5. **The Traktor check: pass, the user's report.** Traktor Pro 3.11, the user's gig setup: ASIO, 512 buffer, External mode. Played 14:42–14:52, about 10 min. The user: "sound seems clean. no warnings".
  6. Next, with the user's OK: the traced 3-hour soak on v0.4.0 (`usbtrace.ps1 watch -FwVer`).

Prepared 6 Nov 2026 by Harvesta-dev from the DB2 research session's brief
(`reference/handoff/db2-driver-plan.md` and `reference/parity/db2-root-cause.md` on branch
`db2-hardening`). **Nothing here has been run.** The update is yours to run, at the laptop, on a
day that is not just before a gig. It is one-way: A&H publish no 1.0.2 image to go back to.

## Why

- The DB2's USB audio board answers firmware **1.0.2**. A&H's driver bundle (2.9.91, the one
  installed) says **1.2.0 is required** and ships this updater with it.
- 1.0.2 streams over bulk endpoints and needs an isochronous "keep-alive" stream. The decompiled
  driver resubmits audio only when that keep-alive completes, and cannot recover from one failed
  or cancelled transfer.
- Our own 60 s USB trace on 6 Nov shows the mixer in that mode:
  - endpoint 0x02 is isochronous, with 9 requests of 40 packets in flight, 200 a second;
  - the PCM endpoints 0x04/0x05 and 0x83/0x86 are bulk.
- With 1.2.0 the PCM endpoints become interrupt endpoints, and the keep-alive is no longer used.

## The file

- **The updater:** `FWUpdater_XONE_DB2_v1.2.0.exe`, 1,794,048 bytes.
  - SHA-256 `6f97e665f1d58b83e3bbdf07ec947da41f0cb449b46383bb48b06566741e0f6c`.
  - It comes from A&H's `XDB2_29910.zip`, SHA-256 `4d291f14be015f93beb9a33d0fb119c03f01f64f79c1cfadf5e18cb58c43a7d0`. Both hashes were checked on the mini PC; the zip's matches the brief.
- **On the mini PC:** `C:\Claude\ArtCraft\db2-rea\downloads\XDB2_29910\x\fw\`.
- **On the laptop:** to be copied to `C:\Claude\ArtCraft\harvesta-db2\runs\fw\` only after your OK, and checked against the same hash there.

## Before

1. No gig in the next few days. Allow an hour.
2. Laptop on mains power, and don't let it sleep while the updater runs.
3. Quit Traktor and Harvesta PRO, and any other audio or MIDI program.
4. Harvesta-dev records the "before" state with two read-only commands in an elevated PowerShell in the repo folder, so we can compare after:
   - `tools\db2\db2-fwver.ps1` should show `V ... 33 01 02` (1.0.2);
   - `tools\db2\usb-desc.ps1` should show `EP 0x05` and `EP 0x86` as bulk.

## The update (you, at the laptop)

1. Switch the DB2 off and unplug its USB cable.
2. Right-click `FWUpdater_XONE_DB2_v1.2.0.exe` and choose *Run as administrator*. It shows "Device not detected".
3. Plug in the same USB-B cable, into the same laptop port you use for Traktor. No hub or adapter is needed. Switch the DB2 on.
4. The updater should read **Current firmware version is 1.0.2**. If it shows anything else, stop and tell me.
5. Click **write firmware**. Follow its unplug/replug prompts exactly.
   - Don't switch off the mixer or the laptop while it writes.
   - Don't close the updater while it writes.
6. When it reports done, close it. Switch the DB2 off and on once.

**If the updater refuses:**
- The "must be connected to a USB 2.0 port" message is not expected. The brief found that this check is never reached in this build.
- For any refusal, stop and tell me. The fallbacks are the Mac updater in `DB2_V3.49-AFW_V1.20.zip`, or another Windows PC with the 2.9.91 driver.

## After (Harvesta-dev, read-only, then a short play test with your OK)

1. `tools\db2\db2-fwver.ps1` must show `01 14`, which is **1.2.0**.
2. `tools\db2\usb-desc.ps1` must show `EP 0x05 interrupt` and `EP 0x86 interrupt`.
3. Check that Windows still lists the DB2 as `USB\VID_0A4A&PID_FFD2`. Harvesta's DB2 restart task names only that id, with no revision, so it keeps working if the revision changes.
4. A 4-minute Harvesta soak (`tools\laptop-run.ps1`), with the 60 s USB trace. Start the trace first, then switch the DB2 off and on, so the trace records which pipe is which endpoint (it missed this on 1.0.2):
   - the isochronous keep-alive on 0x02 should be gone;
   - the PCM should run on the interrupt endpoints.
5. You: a short Traktor check, playing two tracks.
6. Then the 3-hour soak on 1.2.0 shows whether the stalls are gone.
7. Note for `db2-hardening.md`: with 1.2.0 the driver's `PerformanceMode_USB_LEN/NUM` registry values take effect. They are now the "relaxed" preset: 5 ms × 4, with the buffer forced to 512.
