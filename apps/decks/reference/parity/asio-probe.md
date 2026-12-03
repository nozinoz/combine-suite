# ASIO probe: can cpal open the Xone:DB2's 8 output channels?

Branch `asio-probe`, tool in `tools/asio-probe/` (see its README for build and run steps). Run on the laptop (CARBON-NOS, Windows 11) on 2026-11-04.

## Status (4 Nov, evening): builds on windows-gnu; the DB2 lists 8 out / 8 in over ASIO. The open test is still to run.

The user installed ASIO SDK 2.3.4 at **`C:\SDK\ASIOSDK`**, not the `C:\SDKs\asiosdk` suggested below.

Two fixes were needed for the GNU toolchain:
- **bindgen needs explicit include paths:** clang's builtin headers (`x86intrin.h`) and MinGW's Windows headers.
- **One bindgen layout check fails:** g++ puts `AsioDrivers::connID` in its base class's tail padding. This is fixed by a patched copy at `vendor/asio-sys` that makes the type opaque; see `vendor/asio-sys/VENDORED.md`.

`tools/asio-probe/build-asio.ps1` sets all of it up. Run `.\build-asio.ps1 build --release` from `tools\asio-probe`.

The sections below record the state before the SDK was installed.

### What blocked, exactly

Build with `CPAL_ASIO_DIR=C:\SDKs\asiosdk` (missing), `LIBCLANG_PATH` set, toolchain `stable-x86_64-pc-windows-gnu`:

```
asio-sys: asio-link/helpers.hpp:2:10: fatal error: asiodrivers.h: No such file or directory
error: failed to run custom build command for `asio-sys v0.4.0`
```

That is the first point where the SDK is read. All build dependencies before it compiled (cpal, windows crates, `asio-sys`'s own build-script deps including bindgen/clang-sys), and `g++` was found by the `cc` crate. No SDK download happened (`%TEMP%\asio_sdk` does not exist).

SDK search on the laptop found nothing: no `C:\SDKs`, no `asiosdk*` anywhere under `C:\Users\nosta`, nothing in `%TEMP%`, no `iasiodrv.h` on `C:\`.

### Not yet verified (needs the SDK)

- That bindgen generates the bindings with the MinGW headers on the gnu toolchain. Partial check done: libclang's `clang.exe --target=x86_64-pc-windows-gnu -x c++ -std=c++14` resolves `<windows.h>`, `<string.h>`, `<stdio.h>`, `<stdlib.h>` with no extra flags, so this should work. If it does not, set `BINDGEN_EXTRA_CLANG_ARGS` (README).
- That MinGW `g++` compiles the Steinberg sources (`asiolist.cpp`, `asiodrivers.cpp`, `asio.cpp`, `combase.cpp`, `dllentry.cpp`, `register.cpp`). `asio-sys` documents MinGW support, but I have not seen it compile here. If it fails, the fallback is the installed `stable-x86_64-pc-windows-msvc` toolchain, which needs MSVC Build Tools (not installed, not installed by this run).

## Laptop state after this run

| Item | State |
|---|---|
| Rust | `stable-x86_64-pc-windows-gnu` (default), `stable-x86_64-pc-windows-msvc` also present |
| g++ / gcc | WinLibs MinGW on PATH (`g++` found by `cc`) |
| libclang | **Installed this run** via winget: LLVM 23.1.5, `C:\Program Files\LLVM\bin\libclang.dll`. Set `LIBCLANG_PATH` to that folder. |
| MSVC Build Tools | not present, not needed unless the gnu build of the SDK fails |
| ASIO SDK | **missing** |
| Worktree | `C:\Claude\ArtCraft\harvesta-asio` on branch `asio-probe` (main checkout untouched) |

## DB2 state on the laptop

- **The DB2 was plugged in** during the run: `USB\VID_0A4A&PID_FFD2` "Allen & Heath Xone:DB2 2.9.91.0", status OK, present.
- ASIO driver registered at `HKLM\SOFTWARE\ASIO\Xone:DB2 USB ASIO driver`, CLSID `{4DA93B10-BAEB-4F1E-9A87-3671FC08B5B9}`.
  - 64-bit server: `c:\windows\usb-audio.dexone_db2\xone_db2_x64.dll` (PE machine 0x8664, 863,328 bytes, dated 2018-02-08). A 64-bit Rust process can load it.
  - 32-bit server `xone_db2_x86.dll` is also registered.
- Windows driver package version 2.9.91.0 (`XONEDB2M.sys`, `XONEDB2W.sys`, `xone_db2.sys`).
- Other ASIO drivers registered on this machine: Traktor Audio 10, Traktor Audio 2 MK2, Traktor Audio 6, Traktor Kontrol S2 MK2 / S4 MK2 / S5 / S8 / Z1 / Z2. cpal enumeration will try to load each; the ones without hardware attached simply fail to load and are skipped.
- The driver config (48 kHz, 8 in / 8 out, 24-bit, buffer 512) was given in the brief and has not been confirmed through ASIO yet.

### What the Windows (non-ASIO) side reports

Run with the ASIO feature off (`--no-default-features`), real hardware, listing mode:

| WASAPI endpoint | Direction | Channels | Rate | Format | Buffer |
|---|---|---|---|---|---|
| Speakers (Xone:DB2 WDM Audio 2.9.91.0) | output | **2** | 48000 | f32 | 480 frames |
| Line In (Xone:DB2 WDM Audio 2.9.91.0) | input | 2 | 48000 | f32 | 480 frames |

This confirms the premise: the DB2's Windows endpoints are stereo only.

One oddity: a silent WASAPI shared-mode stream on the DB2 "Speakers" endpoint built and started fine but delivered **1 callback in 3 s**, while the laptop's Realtek speakers delivered the expected 300 callbacks (10 ms cadence, no errors). Not understood. It may be a quirk of the DB2's WDM endpoint, or of its state when idle (for example the mixer is not clocking the endpoint). It does not affect the ASIO path but is worth keeping in mind if the ASIO open also shows few callbacks.

## Tool validation done without the SDK

The probe's listing and silent-open code was exercised against WASAPI on the laptop:

- Listing mode and JSON output worked on 8 real endpoints.
- `--open 2 48000` on the Realtek speakers: built in 691 ms, buffer 480 frames, 300 callbacks in 3 s, intervals min 6.4 / avg 9.99 / p99 10.4 / max 10.4 ms, no stream errors, exit 0.
- `--tone` was never run (it plays through the PA).

## Results to fill in after the SDK is installed

Run these on the laptop and paste the output here:

```powershell
cd C:\Claude\ArtCraft\harvesta-asio\tools\asio-probe
.\build-asio.ps1 build --release
.\target\release\asio-probe.exe --json asio-probe.json
.\target\release\asio-probe.exe --open 8 48000   # only with Traktor closed
```

| Item | Result (4 Nov) |
|---|---|
| Build on windows-gnu | **OK** (48 s), with the vendored asio-sys and `build-asio.ps1` |
| DB2 listed as ASIO device | **Yes:** "Xone:DB2 USB ASIO driver", alongside WASAPI |
| Output channels / input channels | **8 / 8** |
| Sample rates accepted | **48 000 Hz only** |
| Sample format | **i32**: the driver presents 24-bit as 32-bit integers |
| Buffer range / default | **512..=512 frames**, fixed by the driver (≈10.7 ms) |
| `--open 8 48000` | not run: Traktor was open on the laptop, and ASIO allows one client at a time |
| Callback interval vs buffer/rate | pending, with the open test |

The full listing is in `reference/parity/asio-list-laptop.json`. It was listed over SSH while Traktor was running; enumerating devices doesn't open them.

**For Harvesta:**
- Use 8 output channels at 48 kHz, i32.
- Deck pair N goes to channels 2N−1/2N.
- The buffer size comes from the DB2's own ASIO control panel. A Harvesta latency setting can't change it.
