# Architecture Note: Combine Virtual Audio Driver (`SysVAD` / `WaveRT`)

This document specifies how **Combine : Console** handles physical & virtual Windows audio routing across two tiers:

## Tier 1 — Implemented Now (Zero Kernel Signing Prerequisite)
1. **Driverless System & App Capture (`wasapi_loopback.rs`):**
   - **Whole-System WASAPI Loopback (`ExcludeSelfTree`):** Uses Windows 10 20348+ `ActivateAudioInterfaceAsync(VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK)` excluding `console.exe`'s own PID tree so Console captures all desktop audio, applies per-device EQ, and plays out to speakers feedback-free. Falls back cleanly to `cpal` default-output loopback on older OS builds.
   - **Per-App Process Loopback (`IncludeTargetTree(pid)`):** Isolates individual running processes (`Game.exe`, `Spotify.exe`, `chrome.exe`, `Discord.exe`) enumerated via Win32 Toolhelp32 onto independent Console channels.
2. **Parallel Multi-Device Sinks + Drift ASRC (`audio_router.rs`):**
   - `ConsoleMixRouter` runs one `48 kHz` master mix clock reusing `combine_engine::clean_dsp::Biquad` (HPF + 3-Band EQ), `BusDelayLine` (`0–1000 ms` Bluetooth & room alignment), and `PaCrossoverFilter` (24 dB/oct Linkwitz-Riley).
   - `MultiSinkOutput` + `DriftResampler` (cubic Hermite `±5000 ppm` PI clock-drift tracker) bridge independent WASAPI endpoints simultaneously (Speakers + Bluetooth + external virtual cables like `VB-Cable` / `CABLE Input`).
3. **Network & Mobile Streaming (`lan_zone.rs`, `qr_web_stream.rs`):**
   - Native `CMBZN1` LAN Zone UDP TX/RX (`--zone-receiver`) and embedded LAN QR Multi-Stem Web Player (`~150–400 ms` Wi-Fi latency banner, independent stem mute/volume).

## Tier 2 — Branded Combine Virtual Audio Driver (`Virtual-Audio-Driver` / MIT `SysVAD` Fork)
To expose native **`Combine Studio Mic (Out to Discord/Zoom/OBS)`** and **`Combine Stream Mix`** endpoints without third-party VB-Audio licensing or manual installs:
1. **Driver Base:** Strip & rebrand Microsoft's official WDK `SysVAD` / MIT-licensed `VirtualDrivers/Virtual-Audio-Driver` (`WaveRT` audio port driver) under vendor **`Combine Audio`**, exposing named mono/stereo capture + render pairs locked to `48,000 Hz / 32-bit float`.
2. **Shared-Memory Bridge:** Pair the WaveRT DMA cyclic buffer directly (or via `audiodg.exe` shared WASAPI + `DriftResampler`) with `ConsoleMixRouter` buses targeting `BusOutputTarget::VirtualMicCable`.
3. **Signing Pipeline:** Build `.sys/.inf/.cat` with WDK (`x64`/`ARM64`), sign package `.cab` with an EV Code Signing certificate, and obtain **Microsoft Partner Center Attestation Signing** (or full HLK/WHQL for Windows Update).
4. **Optional Companion User-Mode APO:** Bundle a COM `IMFX` / `IEFX` Audio Processing Object (`.dll`) for persistent speaker calibration even when `Console` window is minimized.
