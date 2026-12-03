# asio-probe

Standalone Rust probe (not part of `app/`) that answers one question for Harvesta's External Mixer mode:
**can a program built with cpal 0.18.2 open all 8 output channels of the Allen & Heath Xone:DB2 through ASIO?**
The DB2's normal Windows (WDM/WASAPI) endpoints are stereo only, so 4 decks on 4 stereo pairs needs ASIO.

Results from the last run are in `reference/parity/asio-probe.md`.

## What the build needs

`cpal` with the `asio` feature pulls in `asio-sys 0.4.0`, whose `build.rs` does three things on Windows:

| Need | How `build.rs` finds it | Notes |
|---|---|---|
| **Steinberg ASIO SDK** (C++ sources + headers) | env var `CPAL_ASIO_DIR`. The directory must directly contain `common\`, `host\` and `host\pc\`. | **If `CPAL_ASIO_DIR` is unset, `build.rs` silently downloads the SDK from `https://www.steinberg.net/asiosdk` into `%TEMP%\asio_sdk`.** That skips the licence acceptance. Always set the variable. |
| **libclang** (for `bindgen`) | env var `LIBCLANG_PATH` (folder containing `libclang.dll`), or LLVM on `PATH` | LLVM 23.1.5 from winget puts it in `C:\Program Files\LLVM\bin`. Only libclang is used; the LLVM `clang` compiler is not. |
| **C++ compiler** (compiles the SDK into `libasio.a`) | the `cc` crate: `g++` for `windows-gnu`, `cl.exe` for `windows-msvc` | Both are supported by `asio-sys`. On MSVC it auto-runs `vcvarsall.bat` from a Visual Studio install. On `windows-gnu` it needs `g++` on `PATH` (WinLibs MinGW is enough). **MSVC Build Tools are not required** with the gnu toolchain. |

Also: the ASIO driver must be 64-bit to load into an x86_64 process. The DB2 driver (`xone_db2_x64.dll`) is.

Rust: any recent stable with a `windows-gnu` or `windows-msvc` target. The laptop uses `stable-x86_64-pc-windows-gnu`.

## Where to put the SDK

Download it yourself (Steinberg requires you to accept its licence): <https://www.steinberg.net/developers/> then "ASIO SDK" (direct link used by `asio-sys`: <https://www.steinberg.net/asiosdk>). It is a zip named like `asiosdk_2.3.3_2019-06-14.zip`.

Recommended location: **`C:\SDKs\asiosdk`**. The zip contains one top-level folder; unzip it so that these paths exist:

```
C:\SDKs\asiosdk\common\asio.h
C:\SDKs\asiosdk\common\asiosys.h
C:\SDKs\asiosdk\host\asiodrivers.h
C:\SDKs\asiosdk\host\pc\asiolist.h
```

If the zip extracted to `C:\SDKs\asiosdk_2.3.3_2019-06-14\`, rename that folder to `asiosdk` (or point `CPAL_ASIO_DIR` at it).

## Build (PowerShell)

```powershell
$env:CPAL_ASIO_DIR  = 'C:\SDKs\asiosdk'
$env:LIBCLANG_PATH  = 'C:\Program Files\LLVM\bin'
cd C:\Claude\ArtCraft\harvesta-asio\tools\asio-probe      # or your checkout of branch asio-probe
cargo build --release
```

First build compiles the SDK sources and runs bindgen; expect a minute or two.

If bindgen cannot find `windows.h` on the gnu toolchain, point it at the MinGW headers, for example:
`$env:BINDGEN_EXTRA_CLANG_ARGS = '-IC:\path\to\mingw64\x86_64-w64-mingw32\include'`.

### Build without ASIO (sanity check, no SDK needed)

```powershell
cargo build --no-default-features      # WASAPI only
cargo run --no-default-features -- --host wasapi --device Realtek --open 2 48000
```

## Run

Always run from a shell where the DB2 is connected and powered. Close Traktor, Harvesta and anything else that holds the DB2's ASIO driver first (ASIO drivers are usually single-client).

```powershell
# 1. List every cpal host and device; ASIO devices get default + all supported configs.
cargo run --release
cargo run --release -- --json asio-probe.json       # same, and write JSON

# 2. Open an output stream of SILENCE for 3 s and report buffer size + callback timing.
cargo run --release -- --open 8 48000
cargo run --release -- --open 8 48000 --buffer 256  # request a specific buffer
cargo run --release -- --open 8 48000 --device db2  # pick the ASIO device by name substring

# 3. Quiet test tone. PLAYS SOUND. Run it yourself, with the PA/monitors turned down.
cargo run --release -- --tone 0     # pair 0 = outputs 1/2
cargo run --release -- --tone 3     # pair 3 = outputs 7/8
```

`--tone <pair>`: opens all of the device's output channels at its default rate and format, writes a
-30 dBFS 1 kHz sine (10 ms fades) to outputs `2*pair+1` and `2*pair+2` only, everything else silent, for 2 s.
Check on the DB2 that the tone appears on the channel you expect.

`--open` and `--tone` default to the first ASIO device whose name contains `xone` or `db2`.
Exit code is 0 on success.

## Notes on cpal's ASIO backend (0.18.2)

- ASIO has no "default device": cpal uses the first driver that loads.
- Enumeration loads every registered ASIO driver in turn (the laptop also has Traktor drivers registered); drivers that fail to load are skipped silently, and a driver cannot be loaded while another process holds it.
- Supported configs are derived from the driver's current sample rate / channel count: one entry per (sample rate the driver accepts, channel count 1..N).
