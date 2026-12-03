# DB2 probes (read-only)

Two PowerShell scripts that answer "what state is the Xone:DB2 in" without touching the mixer.
Both were written from the decompiled Allen & Heath / Ploytec tools and are documented in
`reference/parity/db2-root-cause.md`.

- `usb-desc.ps1` reads the device and configuration descriptors and the currently open pipes
  through the parent hub (the same IOCTLs USBView uses). It tells you whether the PCM endpoints
  are **bulk** (audio firmware 1.0.x) or **interrupt** (audio firmware 1.2.0). Defaults are the
  laptop's root hub and port 9; pass `-Hub` / `-Port` for another machine.
- `db2-fwver.ps1` sends the vendor request `'V'` through the installed Ploytec driver's
  `\CONTROL` interface, exactly as `FWUpdater_XONE_DB2` does at start-up, and prints the audio
  firmware version (e.g. `33 01 02` = 1.0.2). Needs the Ploytec driver installed; harmless while
  Traktor or Harvesta is running.

Run from an SSH session on the laptop:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File tools\db2\usb-desc.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File tools\db2\db2-fwver.ps1
```

## Not read-only

- `db2-portcycle.ps1` (HV-037 trial) cycles the DB2's USB port once through the Ploytec driver
  (IOCTL `0x22001c` on `\CONTROL`): the effect of a quick cable pull. Without `-Yes` it only says
  what it would do. With `-Yes` it does it once, and prints when the call returned, when the DB2
  left USB and when it was back. Run it only with the user's OK, not on a gig day, and never twice
  within 10 s. Harvesta uses the same cycle for its DB2 reset by default from v0.4.2 (the trial passed on 6 Nov; `HARVESTA_DB2_PORT_CYCLE=0` switches it off);
  Windows' restart (pnputil) stays the fallback.
- **Rule 8:** the cycle waits on the same driver lock as every other request, so it must never be
  sent while a `db2-fwver.ps1` read (or any other request to `\CONTROL`) is still running. The
  script reads fwver only after the cycle has returned. Don't use `usbtrace.ps1 -FwVer` on a run
  where the port cycle is on (from v0.4.2, unless `HARVESTA_DB2_PORT_CYCLE=0`): its read at a stall
  overlaps Harvesta's cycle 1 s later.
- **Rule 7 (amended 6 Nov):** no vendor request of any kind while audio plays on the DB2. The
  stock driver handles each `0x220008` request by stopping the audio pipes, sending the request,
  replaying its start handshake and resubmitting. That is a dropout (seen at the stall of 6 Nov,
  16:39).
  - `db2-fwver.ps1` and `db2-getcur.ps1` are for trials and stalls only.
  - `db2-portcycle.ps1` refuses to cycle while Traktor runs or Harvesta has the DB2 open. It skips
    its fwver read if playback has started meanwhile.
  - Harvesta itself sends no vendor request. Its stall detection is passive (callback timing, and
    whether the device is on USB), and its only request to the driver is the port cycle, sent with
    its stream closed.
  - `usbtrace.ps1 -FwVer` belongs only on a diagnostic soak with a long ride-out
    (`HARVESTA_RIDE_OUT_MS`), never with the port cycle on.
- `db2-getcur.ps1` (HV-032, **a draft, never run**): at a stall, it reads back the controls the
  driver sets at the stream start (GET_CUR of the sampling frequency on 0x86, 0x05 and 0x00, and the
  'I' read), one at a time, each with a 500 ms guard. It writes nothing to the device. It refuses
  unless Harvesta's health log says the DB2 is silent now, and whenever the port cycle may run
  (rule 8). Running it needs the user's OK. The driver is likely to stop and restart the audio
  pipes around it, as it did around db2-fwver at 16:39.
