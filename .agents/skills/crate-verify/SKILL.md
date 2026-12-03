---
name: crate-verify
description: Build, test, capture CRATE_SHOT_* screenshots, and independently verify Crate screens against spec/STATUS.md and reference-boards/.
---

# Crate Build & Independent Verification

## Safety Rules
- **Music files are read-only:** Never move, rename, or edit `.wav`, `.flac`, `.mp3`, or `_Serato_`.
- **Never touch `C:\CrateLibrary`:** Always point tests and screenshot captures at a scratch copy of `.db` files.

## Build & Test
Run through the build-slot wrapper with the MinGW/ASIO environment:

```powershell
powershell -NoProfile -File C:\HvCapture\tools\with-build-slot.ps1 -Label "crate-test" -Run "powershell -NoProfile -File <asio-probe>\build-asio.ps1 -AsioSdk C:\SDK\ASIOSDK test --release"
```

## Independent Spec Audit (`STATUS.md`)
- Use `spec/HOOKS.md` (`--screenshot` and `CRATE_SHOT_*` variables) to capture screen states.
- Judge each row strictly from the captured screenshot against `spec/<Screen>/` and `reference-boards/`.
- Record `PASS`, `FAIL (what was seen)`, `DIMMED-OK`, `HELD-OK`, or `NOT-CHECKABLE-YET`, and cite the exact binary/commit hash tested.
