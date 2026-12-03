# X1 MK1: direct USB support in Harvesta

Decision (4 Nov 2026): Harvesta talks to the two Kontrol X1 MK1 units directly over USB, the way Traktor does. MIDI mode via Controller Editor was not chosen.

## What is known before any hardware capture

These facts come from the open-source Linux driver for NI's "caiaq" devices (`sound/usb/caiaq/` in the Linux kernel), whose X1 support dates from 2011. They are protocol facts restated in our own words. No driver code is copied.

| Item | Value |
|---|---|
| USB IDs | vendor 0x17CC (Native Instruments), product 0x2305 |
| Interface | interface 0, alternate setting 1 |
| Commands | bulk OUT on endpoint 1. Each message is a 1-byte command ID plus a payload, 64-byte buffer. Replies arrive on bulk IN endpoint 1. |
| Command IDs | 0x01 get device info, 0x04 read IO, 0x05 write IO, 0x0B auto message (starts automatic reports), 0x0C dim LEDs |
| Control reports | bulk IN on endpoint 4, at least 24 bytes |
| Report byte 0 | flags. Bits 0–1 mean bytes 1–7 (buttons and encoders) are valid; bit 2 means bytes 8–23 (knobs) are valid. |
| Buttons | 40 buttons in bytes 1–5, least significant bit first (input 0 = byte 1 bit 0). 1 = pressed. Every report carries the full state. |
| Encoders | 4 encoders as 4-bit absolute counters (0–15): byte 6 low/high nibble, byte 7 low/high nibble. Direction and step come from the change modulo 16. |
| Knobs | 8 knobs as 16-bit big-endian words in bytes 8–23, range 0–4096 (12-bit) |
| LEDs | command 0x0C followed by one brightness byte per LED (0–127), 31 LEDs at indices 0–30 |
| LED index map | 0–3 FX B (3, 2, 1, ON), 4–7 FX A (3, 2, 1, ON), 8–15 Deck B (SYNC, PLAY, CUP/REL, CUE/ABS, BEAT>, <BEAT, OUT, IN), 16–23 Deck A (OUT, IN, BEAT>, <BEAT, CUP/REL, CUE/ABS, SYNC, PLAY), 24–27 Deck A FX1, FX2 and Deck B FX1, FX2, 28 HOTCUE, 29 SHIFT white, 30 SHIFT green |
| Startup | select alt setting 1, start reading endpoint 1, send get device info, then auto message to start reports on endpoint 4 |

**Still unknown:**
- Which of the 40 button bits and 8 knob words belongs to which physical control.
- The exact auto-message flag bytes.
- Whether the unit needs a keep-alive.

The capture below answers these.

**How Traktor reaches it** (traced 4 Nov from CA's saved Ghidra analysis; details and addresses in `x1mk1-traktor-trace.md`):
- Traktor talks to **NI's kernel driver directly** from the exe. WinUSB isn't used for the X1: only WinUSB's setup functions are imported, not its read/write functions. NI Hardware Service doesn't appear to be on the X1 data path (medium confidence).
- **Finding the device:** it enumerates the device interface GUID `{612601DB-4776-4127-BAB5-D84B8644E530}` with SetupDi, then checks `#vid_17cc&pid_2305` in the interface path.
- **Opening it:** CreateFileW, read/write, overlapped I/O.
- **I/O:** DeviceIoControl with device type 0x8089 and a 500 ms timeout.
  - 0x80892018 carries commands: byte 0 is the command ID, buffer up to 512 bytes.
  - 0x8089200C / 0x80892044 read input.
  - 0x80892014 is a USB control transfer.
  - 0x80892004 queries descriptors.
  - Others are seen but their purpose is unknown.
- **Matches the Linux facts:** command IDs 0x01, 0x05 and 0x0B (sent as `0B FF 02 05`) appear in NI's shared audio-device code.
- **Not found yet:**
  - the X1-specific LED frame (0x0C) and the 24-byte report parsing
  - a keep-alive (none seen)
  - how serial numbers are read: probably through 0x80892004, unconfirmed. For now each unit's interface path is unique.
- **Settings keys:**
  - `DeviceIO.KontrolX1.ModMode.Shift` and `.Hotcue`
  - `Midi.Disable`
  - `DefaultMapping.1st` and `.2nd`
  - `LED.Brightness` and `.Off`

## How Harvesta gets at the device on Windows

Only one driver can own a USB device at a time.

1. **WinUSB on the unit (development first).** Bind WinUSB to one X1, using Zadig or our own INF file. Harvesta then uses the `nusb` crate (pure Rust, WinUSB backend, works with the GNU toolchain).
   - Trade-off: Traktor can't see that unit until NI's driver is put back.
2. **libusb with UsbDk.** A filter driver lets Harvesta borrow the X1 while NI's driver stays installed. Traktor and Harvesta could each use it in turn without swapping drivers.
   - Trade-off: an extra system driver, and UsbDk is barely maintained.
3. **NI's driver interface.** Talk to the device through NI's driver, the same way Traktor does. No extra drivers.
   - Trade-off: undocumented. The route is now known (interface GUID, IOCTL family 0x8089, command IOCTL 0x80892018), but what each IOCTL's buffer contains still needs a DeviceIoControl capture of Traktor, for example with API Monitor.
   - Benefit: both units stay on NI's driver, and Traktor and Harvesta can swap without driver changes. This is now the strongest option for the final setup.

**Decision (5 Nov 2026, the user via Harvesta-Reqs, HV-008):** option 3, "as close to how Traktor does it as possible".
- Harvesta opens NI's interface `{612601DB-…}` and speaks the 0x8089 IOCTLs, with each unit keyed by its serial number.
- NI's driver stays installed on both units, so Traktor and Harvesta both work.
- No Zadig or WinUSB swap on the laptop. A WinUSB development fallback needs Reqs' OK first.
- The capture (`tools/x1-capture/CAPTURE.md`) therefore has two parts: the USB recording (USBPcap) and a `DeviceIoControl` recording of Traktor (API Monitor).

## Proven on the laptop (5 Nov 2026, `tools/x1-capture/x1probe.ps1`, Traktor closed)

Route 3 works: Harvesta can drive both units through NI's own driver, with no driver change.
- **Finding the units:** SetupDi on `{612601DB-4776-4127-BAB5-D84B8644E530}` lists one interface per unit. The path carries the serial: `\\?\usb#vid_17cc&pid_2305#sn-koqmmts7_____#{612601db-…}`. Open with CreateFileW (read/write, share read/write, overlapped).
- **Start, on the handle that reads:** IOCTL `0x80892008` with the u32 value 10, then IOCTL `0x80892018` with `0B FF 02 05`. Both return no data. Without them, reads return nothing.
- **Reading:** the first read uses `0x80892044` (a batch: u32 count, then per record a u32 length, a u64 timestamp and the message). After that, `0x8089200C` returns one message per call (out buffer 0x400; wait up to 500 ms, then CancelIo). The messages are the 24-byte USB report split in two:
  - `04` + 7 bytes: report bytes 1–7. That is the 40 buttons (5 bytes, least significant bit first), then the 4 encoder nibbles.
  - `03` + 16 bytes: report bytes 8–23, the 8 knobs as 16-bit big-endian values from 0 to about 4095.

  Checked: LEFT PLAY = bit 0 (6 presses), LEFT DRY/WET = word 4 (0 to 4053). Both match the guided capture map.
- **Lights:** IOCTL `0x80892018` with `0C` followed by 31 brightness values (the same 32 bytes Traktor sends over USB). Writing all values at 127 turned the unit's lights on. No reply data.
- **Device info:** command `01 00` replies `01 08 00 00 00 08 22 23 00…`. Driver version IOCTL `0x80892804` replies `02 00 03 00 01 00`.
- **Not needed:** the descriptor query `0x80892004`, which rejects an 8-byte setup packet (error 87), because the path already gives the serial.

## Traktor 3.11.1's "Traktor X1" Preferences page (the user's screenshot, 5 Nov 2026)

Harvesta's Kontrol X1 page copies this:
- **Effect Knobs:** Calibration, with a **Recalibrate** button.
- **LEDs:** On-State Brightness 100 %; Off-State Brightness 10 % (sliders).
- **Page/Layer Switches:** Shift is **Hold (Gate)** or Toggle (the user has Hold). Hotcue is Hold (Gate) or **Toggle** (the user has Toggle).
- **MIDI Mode:** "Enable MIDI mode via Shift+Hotcue" (on). Harvesta has no MIDI mode for the X1, so this stays greyed with a tooltip.
- **Default Setups:** Mapping, 1st X1 **A+C**, 2nd X1 **B+D** (lists), with a **Restore** button. Swap Sides, with a **Swap** button.

The user's two units: KOQMMTS7 is the 1st (A+C), MX0P8RO2 the 2nd (B+D).

## Harvesta design (Phase 4)

**Module:** `app/src/x1.rs` with three parts.
- **Discovery:** find VID/PID 0x17CC:0x2305 and key each unit on its USB serial number, so each deck pair stays with its physical unit. Your setup: KOQMMTS7 on A+C and MX0P8RO2 on B+D.
- **A reader thread per unit:**
  - Read endpoint 4, turn report differences into control events, and push them into the engine command queue from Phase 2.
  - Handle unplug and replug, with a reconnect loop.
- **An LED writer per unit:**
  - Build the 31-byte LED frame from engine state.
  - Send it only when it changes, at most 60 times a second.

**Driven by data:** `reference/parity/x1mk1-map.json` becomes a shipped mapping. It maps each button bit, encoder and knob word to a control ID, and each control ID to an action per layer (normal, SHIFT, HOTCUE, …).
- SHIFT and HOTCUE are software layers, kept separately per unit.
- Knobs get soft takeover. Encoders turn counter changes into relative steps.

**Settings**, like Traktor's `KontrolX1.*` settings:
- deck focus per unit (A+B, C+D, A+C, B+D)
- LED brightness
- how SHIFT and HOTCUE behave (hold or toggle)

**Tests:**
- Parse captured report fixtures and assert the resulting events.
- Check the LED frame against state.
- Replay a recorded hour of controller traffic against the engine.

## Capture plan for tonight (in order)

1. **You:**
   - Install NI's X1 MK1 driver.
   - Connect both X1s.
   - Confirm in Traktor that both work with your live setup: KOQMMTS7 on A+C, MX0P8RO2 on B+D.
2. **Claude (read-only):**
   - List the USB devices (`pnputil /enum-devices /connected`) to see which driver owns each X1.
   - Read the USB descriptors and both serial numbers.
3. **You:**
   - Install USBPcap and Wireshark, from desowin.org and wireshark.org. I'll ask before downloading anything.
   - Capture while Traktor starts, then press each control once in a fixed order that I'll give you.
   - Turn each knob end to end, turn each encoder a full turn both ways, and toggle SHIFT and HOTCUE.

   This one file confirms the startup sequence, the bit map and Traktor's LED behaviour.

   Then the driver-call recording (CAPTURE.md Part 6): Traktor started under API Monitor, logging its `DeviceIoControl` calls, with USBPcap running alongside. That shows how NI's driver frames commands and reports.
4. **Claude:** decode both recordings into button-bit and knob-word mappings and the IOCTL buffer layouts, and add them to `x1mk1-map.json`.
5. **Claude:** a small `x1probe` test tool opens NI's interface (Traktor closed), reads live reports through the read IOCTLs and flashes each LED, to confirm the map before the real integration. No driver change.
