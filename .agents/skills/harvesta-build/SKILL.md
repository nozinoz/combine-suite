---
name: harvesta-build
description: Build, test, and visually verify DECKS (formerly Harvesta) using the mini PC build-slot wrapper, MinGW/ASIO environment, and Traktor visual parity baselines.
---

# DECKS (Harvesta) Build & Verification

## Build & Test Commands
All `cargo` commands must go through `C:\HvCapture\tools\with-build-slot.ps1`:

```powershell
powershell -NoProfile -File C:\HvCapture\tools\with-build-slot.ps1 -Label "decks-test" -Run "powershell -NoProfile -File tools\asio-probe\build-asio.ps1 -AsioSdk C:\SDK\ASIOSDK test --release"
```

- Release builds with hardware/stems support use `--features asio,stems` (never build `asio` without `build-asio.ps1 -AsioSdk C:\SDK\ASIOSDK`).
- Never run `cargo update` blindly (`Cargo.lock` pins `jobserver 0.1.32`).

## Safety & Verification
- **Never run `--help` or `-h` on `harvesta_pro.exe` / `decks.exe`**; use `--build-info`.
- Compare mixer/layout screenshots against Traktor baselines in `design/` (`traktor-4.4.1/`) and update `spec/STATUS.md` only from observed renders tied to the tested commit hash.
- Do not write to `C:\Claude\ArtCraft\wt-hv281` or `wt-integ-12` unless explicitly performing a cutover step.
