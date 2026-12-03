# Laptop Traktor and hardware setup, 4 Nov 2026

Two read-only surveys over SSH on Carbon-Nos. Nothing was installed or changed, and neither Traktor nor Harvesta was started.
- **The laptop session** covered the DB2, the X1 ports and the Traktor 4.0.0 files.
- **The mini PC session** covered the Traktor 3.11.1 files.

Earlier survey: [devices.md](devices.md).

## Which Traktor is the reference
- **You play Traktor Pro 3.11.1.** Its live settings were last saved 22 Oct 2026. Traktor 4.0.0 was last used on 10 Apr 2025.
- **The reference layout is the live T3 `Traktor Settings.tsi`** (you confirmed on 4 Nov 2026):
  - Deck A → 1/2, C → 3/4, B → 5/6, D → 7/8
  - X1 KOQMMTS7 on A+C, X1 MX0P8RO2 on B+D

  `042025-Settings.tsi` (10 Apr 2025) is an older layout, kept for comparison. The same file sits in both versions' folders.
- **Copied into the repo:**
  - `traktor-3.11.1/`: `042025-Settings.tsi`, `Traktor Settings.tsi` (live) and `collection.nml`
  - `traktor-4.0.0/`: the same three files from the Traktor 4 folder. That collection has 240 entries, NML version 19.
- The parity review and the X1 trace used Traktor 4. For an External-mixer + X1 MK1 set, the features involved are essentially the same in both versions.
- No separate mapping `.tsi` files exist. The X1 mappings live inside the settings files.

## Xone:DB2 (connected during the laptop survey)
- **Device:** USB `VID_0A4A&PID_FFD2\NO_SERIAL_NUMBER`, "Allen & Heath Xone:DB2 2.9.91.0".
  - Driver service `XONE_DB2_USB` (`xone_db2.sys`), by usb-audio.de, dated 2018-02-07.
  - There is also a "Xone:DB2 WDM Midi" device.
- **ASIO:** `HKLM\SOFTWARE\ASIO\Xone:DB2 USB ASIO driver`, CLSID `{4DA93B10-BAEB-4F1E-9A87-3671FC08B5B9}`.
  - Nine NI ASIO drivers are also registered.
- **Driver stream config**, under `HKLM\SYSTEM\CurrentControlSet\Services\XONE_DB2_USB\Parameters_0A4A_FFD2_0000000000000000`:
  - 48 000 Hz
  - **8 output and 8 input channels**, 24-bit
  - ClockSource 0, identity routing
- **Driver buffer:** default 512 (forced). USB_NUM 4, USB_LEN 5.
- **The Windows (WDM/WASAPI) endpoints are stereo only:** "Speakers (Xone:DB2 WDM Audio)" and "Line In (Xone:DB2 WDM Audio)", 2 channels at 48 kHz.
  - **The 4 deck pairs can only be reached through ASIO.**
  - Other sample rates weren't probed, since that needs opening the device.

## Audio settings (the same in every file)
| Setting | Value |
|---|---|
| Driver / device | **ASIO**, "Xone:DB2 USB ASIO driver" |
| Sample rate / buffer | 48 000 Hz / 512 samples (about 10.7 ms) |
| Mixing mode | **External** (`Routing.Mixer.External = 1`) |
| External-mode extras | autogain on, limiter on (type 1), headroom 0 dB. Traktor doesn't control EQ, FX or master volume. |
| `Audio.Mode` | 1 in the Traktor 3 files, 0 in the Traktor 4 files (meaning unconfirmed) |

## Deck outputs to the DB2 (`Routing.Out.External.*`, 1-based USB channels)
| Deck | T3 042025 | **T3 live (22 Oct 2026), the reference** | T4 `Traktor Settings.tsi` |
|---|---|---|---|
| A | 3/4 | 1/2 | 3/4 |
| B | 5/6 | 5/6 | 5/6 |
| C | 1/2 | 3/4 | 1/2 |
| D | 7/8 | 7/8 | 7/8 |

- **In the live settings, DB2 mixer channels 1–4 carry decks A, C, B, D** from left to right. 042025 and T4 use Traktor's usual C, A, B, D.
- **Routing.FS keys:** in both T3 files they match the `Routing.Out` values. In the T4 file they hold the other layout.
- Preview, Send and Record are off. Inputs mirror outputs.
- The Internal-mode Master (1/2) and Monitor (3/4) are set but unused.

## Kontrol X1 MK1
- **Both units are present** on NI driver 3.0.1.648: `SN-KOQMMTS7` and `SN-MX0P8RO2`, each with a "Traktor Kontrol X1 Midi" child device.
- **Controller Manager:** exactly two "Traktor.Kontrol X1" devices, mapping version "1.2.0 Dev", and no Generic MIDI.
  - **1st:** port SN-koqmmts7
  - **2nd:** port SN-mx0p8ro2
  - The DB2 isn't MIDI-mapped, so Harvesta doesn't need DB2 MIDI.

| `DeviceIO.KontrolX1.*` | T3 042025 | T3 live, T4 |
|---|---|---|
| DefaultMapping.1st (KOQMMTS7) | 0 = **A+B** | 2, probably **A+C** |
| DefaultMapping.2nd (MX0P8RO2) | 1 = **C+D** | 3, probably **B+D** |
| ModMode.Shift / .Hotcue | 0 / 1 (probably hold / toggle) | same |
| LED.Brightness / .Off | 100 / 10 | same |
| Midi.Disable | 0 (MIDI mode available) | same |

- **The "A+C / B+D" reading for values 2 and 3 is backed twice:**
  - The live mapping's deck-assignment records hold deck index 0/2 for KOQMMTS7 and 1/3 for MX0P8RO2.
  - The live routing puts A and C on DB2 mixer channels 1–2 (USB 1/2 and 3/4) and B and D on channels 3–4 (USB 5/6 and 7/8), so each X1 controls one side of the mixer.
  - **You confirmed this layout on 4 Nov 2026.**

## Deck behaviour worth matching (Traktor 3 files)
- **Sync:** sync mode 1 (BeatSync), clock source internal. Masters automatically go to decks that are on air.
- **Quantize and snap:** quantize on for all 4 decks; snap on.
- **Tempo range: ±8% on every deck.** `Status.Tempo Range = 3;3;3;3` is a 0-based index into the manual's list (2, 4, 6, 8, 10, 12, 14, 16, 18, 20, 25, 35, 50, 100 %). That is also Traktor's default, and Harvesta's `DEFAULT_TEMPO_RANGE` already matches. Confirmed with you on 4 Nov 2026.
- **Keylock range:** 0.
- **Loops:** phase sync on exit.
- **Beatgrids:** auto-grid on, and grid markers act as hot cues.
- **Loading:** cue to marker on load; loading a track doesn't reset the mixer.

## Open
- **What `Audio.Mode` means.** It doesn't block Harvesta: the driver, device, rate, buffer and mixing mode all have their own keys.
  - **Leads:**
    - In the Traktor 3 exe, `Audio.Mode` sits in the audio-config key table next to `DriverName`, `SampleRate`, `Latency` and their `.FS` twins, followed by the string "Traktor Scratch". "FS" is probably Final Scratch, so `Audio.Mode` may choose between the normal settings set and the Scratch (`.FS`) set.
    - It isn't multi-core: render-thread counts in Traktor's logs don't track it.
  - **Next:** a Ghidra lookup on the mini PC (you chose this, 4 Nov 2026), using CA's analysed Traktor 4 project.
