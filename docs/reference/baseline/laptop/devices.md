# Laptop (test machine) survey, 4 Nov 2026

Read over SSH from the mini PC (`ssh carbon-nos`, key auth, PowerShell 5.1 shell).

| Item | Value |
|---|---|
| Machine | Lenovo X1 Carbon, hostname Carbon-Nos, 192.168.0.121, user carbon-nos\nosta |
| OS | Windows 11 Pro |
| CPU / RAM | Intel Core i7-1260P (12th gen), 31.7 GB |
| Free on C: | 204 GB |
| Traktor | **Traktor Pro 4.0.0 (build 135)**. The mini PC has 4.4.1, which the parity review and the REA trace used. Traktor Pro 3 is also installed. |
| Traktor settings | `C:\Users\nosta\Documents\Native Instruments\Traktor 4.0.0\` (also `Traktor 3.11.1\`). Not OneDrive, unlike the mini PC. |
| NI software | Native Access, Controller Editor, NTKDaemon, and drivers for many Traktor devices |
| Dev tools | winget present. **Git and Rust not installed yet.** |

## Kontrol X1 MK1, both connected, on NI's driver
| Unit | Serial | Device instance |
|---|---|---|
| X1 A | KOQMMTS7 | `USB\VID_17CC&PID_2305\SN-KOQMMTS7_____` |
| X1 B | MX0P8RO2 | `USB\VID_17CC&PID_2305\SN-MX0P8RO2_____` |

- Driver: Native Instruments 3.0.1.648. Each unit also has a child "Traktor Kontrol X1 Midi" device (`NIUSB_ENUM\NIKX1_AVS\...`), which is MIDI mode.
- **The USB serial number is part of the Windows instance ID**, so Harvesta can tell the units apart without any driver call. Which unit is "#1" (A+B) in Traktor is still to be confirmed.

## Xone:DB2: driver installed, not plugged in at survey time
- Driver: "Xone:DB2 USB ASIO driver", WDM audio and MIDI **2.9.91.0**
- USB ID: **VID 0x0A4A, PID 0xFFD2**, no serial number
- Windows has seen it before: "Speakers (Xone:DB2 WDM Audio)", "Line In (Xone:DB2 WDM Audio)", "Xone:DB2 Midi". The channel count needs the unit connected.

## Other audio on the laptop
Realtek onboard, a Realtek USB2.0 audio dongle, and Bluetooth devices (headphones and phones). None are relevant to the set; Harvesta's device list should still handle them.
