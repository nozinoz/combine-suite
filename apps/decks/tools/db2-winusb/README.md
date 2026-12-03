# db2-winusb: the HV-036 P1 WinUSB harness for the Xone:DB2

A standalone Rust tool (not part of `app/`, std only, no crates) that talks to the DB2 directly
over WinUSB, in user mode, with no kernel code of ours. It holds the P1 probe and the three
experiments from the HV-036 row in `reference/requirements/BACKLOG.md`:

| Command | What it answers |
|---|---|
| `probe` | P1 acceptance: handshake with SET_CUR sent 2x, GET_CUR reads 48000 Hz on 0x86 and 0x05, `'V'` reads 1.2.0 (`33 01 14`), a silent 3-minute stream (240 frames x 4 in flight) with every IN completion within one packet (8 frames, about 0.17 ms) of 5.00 ms. |
| `sweep` | Experiment 1: starve IN only, then OUT only, for 30/50/65/70/100/200 ms (time the ring stands empty after it drained) and find the starvation that halts the device. Stops at the first halt. |
| `deep` | Experiment 2: freeze the host for 100 and 200 ms with rings 16, 8 and 4 deep (80/40/20 ms of cover). Does a deep ring keep the device fed through a pause that halts it at depth 4? |
| `recover` | Experiment 3: induce a halt (default: 200 ms of IN starvation), confirm it with the IN watchdog, then try in-place recovery in order: abort and resubmit; SET_INTERFACE alt 0/1 on both interfaces + handshake; SET_CONFIGURATION 0/1 + handshake; `'r'` (only if `'V'` answers) + reopen + handshake. Stops at the first rung that brings IN completions back. If none does, the fallback is the port cycle (a cable pull), which WinUSB cannot send. |

`sweep --then-recover` goes straight from the halt the sweep found into the recovery ladder.

**Nothing in this folder has been run on hardware.** It was built and tested against the fake
device only (8 Nov 2026 sprint, stream W8). No driver was installed, no INF written, nothing bound.

## Where the protocol comes from

Only from the repo's own notes, in our own words: `reference/handoff/db2-driver-plan.md`
("Protocol facts to implement"), `reference/parity/db2-root-cause.md` (sections 2, 4 and 5) and
the start sequence Dev traced on 6 Nov (HV-032 row). No code from any driver (Ploytec, A&H, or
the open-source DB2 project) was copied or consulted for this crate, and the decompiled vendor
material in `C:\Claude\ArtCraft\db2-rea\` must never come into the repo.

| Fact | Status |
|---|---|
| VID 0A4A / PID FFD2, interface 0 alt 1 = PCM OUT EP 0x05, interface 1 alt 1 = PCM IN EP 0x86, both interrupt 512 B on 1.2.0; EP 0x02/0x83/0x04 never opened | observed (usb-desc.ps1, traces) |
| Start sequence: alt 1 on both interfaces, `'V'`, `'I'` read, GET_CUR, SET_CUR 48000 (80 BB 00) alternating 0x86/0x05, GET_CUR verify, `'I'` write 0x0032, 500 ms, clear halt 0x86 then 0x05; no start request | observed (trace, 1.0.2 and 1.2.0) |
| 240 frames per transfer: IN 30 packets = 15,360 B, OUT 24 packets = 12,288 B, 4 in flight | observed (stock driver on 1.2.0) |
| Stall signature: IN completions stop with no error, OUT keeps completing | observed |
| Stall retries (10 x, 20 ms apart), 120 ms quiet before a control request after a stop, no SET_CUR while streaming | from the notes; the harness keeps them and the tests check it |
| Frame codec bit order (see `src/codec.rs`) | **our reading of the notes, not verified**. P1 streams silence, so it does not matter yet; check it against a capture before P2 plays audio. |
| SET_CUR "2x": the harness counts total SET_CUR requests (2 = one to 0x86, one to 0x05; `--set-cur 5` reproduces the stock driver's 5) | interpretation |

## Building and the dry run (safe anywhere)

```powershell
cd tools\db2-winusb
cargo test --release          # 43 unit tests, all on the fake device
cargo build --release
.\target\release\db2-winusb.exe dry-run all
.\target\release\db2-winusb.exe dry-run sweep --halt-in-ms none --halt-out-ms 90 --then-recover --revive never
```

The fake DB2 (`src/fake.rs`) runs on a virtual clock (a "3-minute" probe takes under a second).
What it does on starvation is a setting, because that is exactly what the experiments are meant
to find out on the real device: `--halt-in-ms N|none`, `--halt-out-ms N`, `--revive
never|abort|alt|config|reset`, `--refuse-set-config` (WinUSB refusing SET_CONFIGURATION),
`--version 1.0.2`. It also records any protocol rule the harness breaks; a dry run prints
`PROTOCOL RULE BROKEN` and exits 1 if one happens.

`db2-winusb list` enumerates the DB2's interfaces and prints the bound service. It only reads
SetupAPI; it opens nothing. `db2-winusb run ...` refuses without `--armed`, and refuses unless
exactly one DB2 is present and its bound service is `WinUSB`. While the Ploytec driver owns the
DB2 it opens nothing.

## What a real run would need (the user decides; none of this is done)

1. **The user's go-ahead, on a day that is not a gig day and not before one.** HV-036 P1 is gated
   on the 1.2.0 soak and the Traktor run on the stock stack being done.
2. **Bind WinUSB to the whole device `USB\VID_0A4A&PID_FFD2`** (device level, not `&MI_00`,
   because the harness reaches interface 1 through `WinUsb_GetAssociatedInterface`). That needs an
   INF that uses Windows' own WinUSB (`Include=winusb.inf`, `Needs=WINUSB.NT`) plus a catalog
   signed by a locally trusted certificate (what Zadig/libwdi automate). Secure Boot stays on and
   Test Mode stays off: the only kernel binary is Microsoft's `winusb.sys`. Getting Zadig or the
   WDK's `Inf2Cat` would be a download; this sprint had no network, so none of it exists yet.
   The INF should set `DeviceIdleEnabled=0` (no selective suspend). The harness finds the device
   through the generic USB device interface class by default; if the INF registers its own
   `DeviceInterfaceGUIDs`, pass it with `--guid`.
3. **Keep the Ploytec package installed** (it stays in the driver store) and **prove the rollback
   first, twice**, before any experiment: remove the WinUSB binding (`pnputil /enum-drivers` to
   find its `oemNN.inf`, `pnputil /delete-driver oemNN.inf /uninstall`, then replug or
   `pnputil /scan-devices`), confirm Device Manager shows the Ploytec driver again, and Traktor
   plays through the DB2. P1 acceptance requires this twice.
4. **Close Traktor and Harvesta** first. Then, from the tool folder on the laptop:

   ```powershell
   .\target\release\db2-winusb.exe list
   .\target\release\db2-winusb.exe run probe --armed            > probe.txt
   .\target\release\db2-winusb.exe run sweep --armed --then-recover > sweep.txt
   .\target\release\db2-winusb.exe run deep  --armed            > deep.txt
   .\target\release\db2-winusb.exe run recover --armed          > recover.txt
   ```

   DB2 master and speakers down (the harness only sends silence, but a halted or resetting
   device can click). Have the USB cable within reach: a guard expiry or a halt nothing revives
   ends with "pull the DB2's USB cable for 2 s".
5. **Roll back** to the Ploytec driver afterwards (step 3) and check Traktor plays.

## Risks

- **Traktor and Harvesta lose the DB2 while WinUSB owns it.** Both need the Ploytec driver and its
  ASIO DLL; nothing else can use the mixer until the binding is rolled back. Never leave it bound
  overnight before a gig.
- **Binding a composite device with a locally signed INF is untested on this laptop.** If the
  rollback fails, the mixer is unusable from this PC until the Ploytec driver is bound again
  (from its package in the driver store, or by rerunning the A&H installer). That is why the rollback is proven before anything else.
- **The experiments halt the device on purpose.** Some halts may need a power-cycle of the DB2 (the
  HV-032 stalls did); a cable pull is the first thing to try.
- **WinUSB may refuse SET_CONFIGURATION.** The ladder records `Refused` and moves on to `'r'`.
- **`'r'` makes the device re-enumerate.** The harness waits up to 5 s for it to come back; if it
  does not, the run ends with "device gone".
- **Assumptions to confirm on the first real run:** that synchronous `WinUsb_ControlTransfer` on
  the overlapped device handle is bounded by the pipe-0 timeout as expected (the harness refuses to
  run if that timeout cannot be set); that RAW_IO is accepted on the interrupt IN pipe (a refusal
  is printed as a note); that `WinUsb_Initialize` works on the generic USB-device interface path.
- **Timing is measured when the harness thread dequeues a completion** (MMCSS "Pro Audio",
  TIME_CRITICAL, best effort), so a busy laptop adds jitter that is not the device's. Run the
  probe on mains, Best performance, nothing else open.

## Files

- `src/protocol.rs`: endpoints, requests, firmware parse, transfer geometry.
- `src/codec.rs`: 512-byte packet layouts (our reading; unverified).
- `src/usb.rs`: the transport trait shared by the real device and the fake.
- `src/fake.rs`: the simulated DB2.
- `src/handshake.rs`, `src/stream.rs`: start sequence; streaming engine with the IN-only watchdog
  (100 ms warn, 500 ms halt).
- `src/experiments.rs`: probe, sweep, deep rings, recovery ladder, reports.
- `src/winusb.rs`: WinUSB/SetupAPI/AVRT through raw Win32, loaded at run time.
- `src/main.rs`: the command line.
