# Traktor Pro 4 and the Kontrol X1 MK1: what the exe shows

Source: Ghidra analysis of `Traktor Pro 4.exe` (image base 0x140000000), read-only copy of the project. Facts only: strings, GUIDs, IOCTL codes, sizes, addresses. Inferred roles are marked and carry a confidence level.

## Verdict (questions 1 and 2)

Traktor reaches the X1 MK1 through **NI's own kernel driver, directly from the exe**. The exe opens the driver's per-product device interface with `CreateFileW` and talks to it with custom `DeviceIoControl` codes. It does not use WinUSB pipe I/O for this device, and an NI user-mode service is not on the data path.

Evidence:
- The device table entry for the X1 MK1 is the NI-USB type (type 1). It carries a device-interface GUID (below), not a WinUSB or HID class. See "Device table".
- The code that scans for NI-USB devices calls `SetupDiGetClassDevsW` with that GUID. It enumerates present interfaces, reads their paths, and opens one with `CreateFileW`.
- The handle is then driven by IOCTLs of device type 0x8089, a vendor type that is not a Microsoft one. These are NI's driver.
- The exe imports only four WinUSB functions: `WinUsb_Initialize`, `WinUsb_GetDescriptor`, `WinUsb_AbortPipe`, `WinUsb_Free`. It has no `WinUsb_ReadPipe`, `WinUsb_WritePipe` or `WinUsb_ControlTransfer`. WinUSB is only a generic "USB bulk device" fallback (type 0, debug tag `USBBulkDevice`) and is not used for the X1 MK1.
- `NIHardwareService` is a separate service. The exe can start it (`OpenSCManagerW`/`OpenServiceW`/`StartServiceW`, function 0x140ecf650) and talk to it over `\\.\pipe\<port>` (function 0x140ecea70 sends with `CallNamedPipeW`, 2000 ms timeout; function 0x140ec6be0 creates the pipe server side). Its log tag is `IPC`. That is the NI hardware IPC, used for the connection port `NIHWMainHandler`. No X1 command bytes pass through it in the code I saw. Confidence it is not the X1 data path: medium.

Confidence: high that the X1 is reached via an NI kernel driver interface with custom IOCTLs. Medium on the exact role of each IOCTL (inferred from buffer sizes and call sites).

## Device table (function 0x1404c6960)

A large initialiser builds the device database. Each entry holds display names, a USB product ID, and a matcher struct.

| Item | Value |
|---|---|
| Entry display name | `Traktor Kontrol X1 MK1` (string at 0x15fee5eb8), short names `kx1m1` and `KX1-MK1` |
| Product ID passed to the entry constructor (0x140eb3250) | 0x2305 |
| Init-script string | none (null). The S8 and keyboard entries carry HID init scripts such as `I-1 n6 bB0 W6 ...`. The X1 MK1 has none. |
| Matcher struct at 0x161a27800 | bytes: `01 00 00 00` (type 1 = NI USB), `CC 17` (VID 0x17CC), `05 23` (PID 0x2305), then a length-prefixed (0x26) GUID string |
| Class-name string in the same struct | `com_caiaq_driver_TraktorKontrolX1_NIUSBAudioDevice` (length 0x32). This is a macOS IOKit service name carried over; Windows uses the GUID instead. |
| Static initialiser that fills the struct | code at 0x1404c5f60 to 0x1404c6000, copying from the string table at 0x15fee3f70 |

Matcher types seen: type 0 = generic USB (group "USB Devices"/"NI USB Devices", VID 0x17CC, any PID); type 1 = NI USB with PID and GUID (the X1 MK1); type 2 = HID (VID 0x17CC; the X1 MK2 is `02 00 00 00 CC 17 20 12` = HID, PID 0x1220).

String table at 0x15fee3980 (`IOHIDDevice`, then one record per product: class-name string followed by four GUID strings, 0x28 bytes apart). For the X1 MK1 the four GUID strings are:
1. `{612601DB-4776-4127-BAB5-D84B8644E530}` at 0x15fee3fa8 (the one copied into the matcher struct)
2. `{D18B6F23-0B79-448C-9739-29A03843D660}`
3. `{CD79F608-0EEC-4e8b-A8A3-98A9CB723702}`
4. `{938FA945-D818-48a1-BE66-6921B0D649CF}`

Only the first is shown to be used (copied into the matcher). The other three are unused in the code I traced; they may be variant or legacy interface GUIDs (open question).

## How the device is found and opened

1. Function 0x140ecaaa0 (called through 0x140ecaf00) takes a matcher. For a type-1 matcher it runs `CLSIDFromString` on the stored GUID string and writes the GUID into the device-class object at offset +0x78.
2. It calls `SetupDiGetClassDevsW(guid, NULL, NULL, flags 0x12)`. That is `DIGCF_PRESENT | DIGCF_DEVICEINTERFACE`. It then calls `SetupDiEnumDeviceInterfaces` and `SetupDiGetDeviceInterfaceDetailW`, and records each device-interface path.
3. VID, PID and revision are read back out of the path text: function 0x140ec9bd0 searches for the wide strings `#vid_`, `&pid_` and `&rev_`.
4. Function 0x140ec9cb0 opens a path with `CreateFileW(path, 0xC0000000, share 3, NULL, OPEN_EXISTING, 0x40000000, NULL)`. That is GENERIC_READ|GENERIC_WRITE, share read|write, `FILE_FLAG_OVERLAPPED`. Device-interface path pattern: `\\?\usb#vid_17cc&pid_2305#<instance/serial>#{612601DB-4776-4127-BAB5-D84B8644E530}`. The pattern is inferred from the standard Windows format plus the `#vid_`/`&pid_` parsing. I did not see a literal path.
5. A second scan, function 0x140e9cb30, enumerates audio endpoints with two fixed GUIDs and reads a string-list device property (DEVPROPKEY fmtid `{4340A6C5-93FA-4706-972C-7B648008A5A7}` pid 10, type 0x2012). The GUIDs are `{E6327CAD-DCEC-4949-AE8A-991E976A79D2}` and `{2EEF81BE-33FA-4800-9670-1CD474972C3F}`, which look like the Windows audio capture and render endpoint interfaces. This is the audio side, not the X1.
6. Function 0x1408cc170 enumerates USB hubs (GUID `{F18A0E88-C30C-11D0-8815-00A0C906BED8}`) and issues the standard Windows hub IOCTLs 0x220408 (76-byte in/out) and 0x22040C (0x23-byte in/out), opening each hub with `CreateFileW(read, share 1, OPEN_EXISTING, overlapped)`. This is topology enumeration, not X1 traffic. Medium confidence on the IOCTL names.
7. Hotplug: `RegisterDeviceNotificationW` is called from functions 0x1412a94d0 and 0x142006b00. I did not trace which notification filters they register.

## IOCTLs on the NI driver handle (all device type 0x8089, buffered, any access)

All go through one wrapper, function 0x140ec74b0: overlapped `DeviceIoControl`, 500 ms timeout, then `CancelIo` (log text "deviceIoControl timed out after 500 ms", debug tag `USBDevice`).

| Code | Function field | Buffers observed | Inferred role (confidence) |
|---|---|---|---|
| 0x80892004 | 0x801 | in 8 B; out 0x12 B (18) or 0x102 B (258) | USB descriptor query: device descriptor / string descriptors, which would include the serial (medium). Functions 0x140ec9d50, 0x140eca950. |
| 0x80892008 | 0x802 | in 4 B, value 10 seen | Mode/start request, sent before a reader thread starts (low) |
| 0x8089200C | 0x803 | no input; out 0x400 B | Read one pending input message (medium) |
| 0x80892044 | 0x811 | no input; out 0x400 B | Read a batch of messages: a u32 count, then records with a header and length (medium). Used for the first read, then 0x8089200C. |
| 0x80892010 | 0x804 | none | Stop or flush reads, used at shutdown (low) |
| 0x80892048 | 0x812 | none | Same family as 0x80892010 (low) |
| 0x80892014 | 0x805 | 16-byte header + optional data | USB control transfer: header holds a direction bit (bit 7), a type (bits 5-6), a recipient (bits 0-1), a request byte, three 16-bit fields (value, index, length). The data length is the header's length field (medium). |
| 0x80892018 | 0x806 | in/out buffer up to 0x200 B: byte 0 = command, rest payload | Caiaq-style EP1 command channel (medium) |
| 0x80892020 | 0x808 | in 5 B: 1 byte + 4 byte value | Per-channel audio parameter (low) |
| 0x80892880 | 0xA20 | caller buffer and size | Raw write to the device's data OUT pipe; mutex held; on error 0x79 waits about 100 ms and retries once (low) |
| 0x80892804 | 0xA01 | out 12 B | Driver or firmware version read (low) |
| 0x80892884 | 0xA21 | out 4 B | Single status value (low) |

Input reader thread (function 0x140eccfd0): log name `NI::NHL (<device name>)`. It sets thread priority to `THREAD_PRIORITY_HIGHEST`, loops on the read IOCTLs, and stops when a flag at object offset +0x158 is set. It retries after a 500 ms wait on error 0x16 or 0x3E3. It takes a `QueryPerformanceCounter` timestamp on single-message reads. Each message is dispatched by function 0x140ecc020 on its first byte: 0x02, 0x03, 0x04, 0x06, 0x07, and 0xE0 (accepted only when length is 0x45). Types 0x06 and 0x07 go to a MIDI-style handler. These first-byte values match the caiaq EP1 reply IDs (read ERP 0x02, analog 0x03, IO 0x04, MIDI 0x06 and 0x07). Whether the X1's 24-byte control report arrives as a type-0x04 message is not confirmed.

## X1-like command constants (question 3)

The command bytes written with IOCTL 0x80892018 in functions I traced:
- **0x01**, total length 2 (function 0x140ec6310): device info. The reply fills capability bytes on the device object.
- **0x05**, variable length up to 0x1FF payload bytes (function 0x140ecff80): write IO.
- **0x0B**, total length 4: bytes `0B FF xx yy`, where xx defaults to 2 and yy defaults to 5 unless the device object overrides them (function 0x140ecfa10). It is sent right after IOCTL 0x80892008 with value 10, and the reader thread starts after it succeeds. This is the auto-message command. These traced functions belong to the shared NI audio-device layer, so the byte values may be audio defaults, not X1 values. Not confirmed for the X1.
- **0x0C** (LED dimming): not found in the code I traced. The 31-byte LED buffer and the 24-byte report parse live in the X1 controller class and I did not reach them (see open questions).

Timers and keep-alive: no periodic X1 keep-alive was found. The only timer-like behaviour seen is the 500 ms IOCTL timeout and the 500 ms retry wait in the reader. `timeSetEvent` is imported (caller 0x1412806b0) and waitable timers are used elsewhere; I did not link them to the X1.

## Telling units apart (question 4)

- The device-interface path is unique per plugged-in unit. Windows builds the instance part from the USB serial number when the device has one, so the path can tell two X1s apart. Confidence: medium (standard Windows behaviour, not seen as a literal in this exe).
- For generic USB devices the exe reads manufacturer, product and serial strings with `WinUsb_GetDescriptor` (function 0x140ec9740 and helper 0x140ecc270, language ID 0x409). For HID devices it uses `HidD_GetSerialNumberString`, `HidD_GetProductString` and `HidD_GetManufacturerString` (function 0x140eca3c0). The NI-USB path probably gets its serial through IOCTL 0x80892004 (string descriptor, 0x102-byte output), which I have not confirmed.
- The exe separates paired decks by naming, not by serial: the strings `Kontrol X1 - AB`, `- CD`, `- AC`, `- BD`, `- CDSmp` (function 0x14096d3c0) and `Traktor.Kontrol X1` (function 0x14096a310) are mapping and preset names. How a unit is assigned to deck pair AB or CD was not traced. Confidence: low.

## Settings keys (question 5)

Found (strings in the 0x143170120 to 0x1431cbea0 range):
- `DeviceIO.KontrolX1.ModMode.Shift`
- `DeviceIO.KontrolX1.ModMode.Hotcue`
- `DeviceIO.KontrolX1.Midi.Disable`
- `DeviceIO.KontrolX1.DefaultMapping`, `.DefaultMapping.1st`, `.DefaultMapping.2nd`
- `DeviceIO.KontrolX1.LED.Brightness.Off`
- `DeviceIO.KontrolX1.LED.Brightness`

They are read in function 0x140b08cf0 and registered in function 0x140958a90, which also builds the X1 object. Defaults were not determined. The settings getter starts from a sentinel of -1.

X1 object layering (from RTTI names): `DeviceIO_NHLBase<DeviceIO::Devices::TraktorKontrol::X1, PortNHLWithSubscription<PortNHL<PortClassX1, NI::NHL2::Traktor::KontrolX1MK1::Controller, ...>>>`. The MK1 interface is `LEDsImplClient<InterfaceImpl<Controller>> ... KontrolX1MK1::Controller`,. The X1 MK2 uses `PortClassX1MK2` and MK3 has its own `X1MK3PortDescriptor`.

## What I could not determine

- The X1 controller class: how it parses a report (24 bytes?), how it builds the LED buffer (31 or 32 bytes), and which `0x80892018` or `0x80892880` call carries the LED command. Start from the RTTI names above and the vtable of `Controller@KontrolX1MK1` near 0x161c97bd0.
- The meaning of the other three GUIDs in the X1 MK1 string record.
- Whether the type-0x04 message (or another) carries the button/knob report, and its exact framing. This needs a USB capture or a runtime trace of `DeviceIoControl` on the NI handle.
- Default values of the `DeviceIO.KontrolX1.*` keys.
- Whether the NI driver exposes other interfaces for the X1 besides the one GUID.

## Practical consequence for Harvesta

The X1 MK1 stays under NI's driver for Traktor. For Harvesta there are two routes:
1. Replace the NI driver with WinUSB on one unit (interface 0, alt setting 1, bulk EP1 OUT for commands, EP4 IN for reports, per the public caiaq protocol) and use the commands above only as a cross-check.
2. Open the NI device interface `{612601DB-4776-4127-BAB5-D84B8644E530}` the way Traktor does and speak the 0x8089xxxx IOCTLs. This avoids swapping drivers but depends on undocumented behaviour; confirm at runtime with the NI driver installed before relying on it.

Scripts and raw output: `C:\Users\nosta\AppData\Local\Temp\claude\C--Claude-ArtCraft-Harvesta\819acb52-b10d-4019-bb95-92c48e7a5ca2\scratchpad\x1trace\`.
