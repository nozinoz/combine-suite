# Vendored asio-sys 0.4.0

Copied unchanged from crates.io (`asio-sys` 0.4.0, the version cpal 0.18.2 uses; see `Cargo.toml` for its licence and repository), except for one patch in `build.rs`:

- `.opaque_type("AsioDrivers")`: with the windows-gnu toolchain, g++ (the Itanium C++ ABI) places `AsioDrivers::connID` in its base class's tail padding. A Rust struct can't express that, so bindgen's generated layout assertions fail to compile. The Rust code in this crate never reads `AsioDrivers` fields, so the type is made opaque and keeps its correct size and alignment.

And one in `src/bindings/mod.rs` (Harvesta HV-034/HV-060, 7 Nov 2026):

- The `ASIODriverInfo` given to `ASIOInit` is zeroed (`MaybeUninit::zeroed`, in `load_driver` and in `set_sample_rate`'s reload) instead of left uninitialised. `ASIOInit` hands its `sysRef` to the driver's `init`, which on Windows takes it as the host's window (the parent of the driver's control panel, where some drivers post their messages); upstream passed whatever was on the stack there. NULL is the ASIO SDK's "no window".

And one more in `build.rs` (Harvesta, 12 Nov 2026): when `ASIO_SYS_BINDINGS` names a file, the bindings are copied from it instead of being made by bindgen. That lets a PC without LLVM build with ASIO. The file is the one bindgen made from the same SDK on another PC, and it lives next to the SDK, outside the repo, because it is derived from the SDK's headers.

Used through `[patch.crates-io]` by `tools/asio-probe` (and later by `app/`). Remove the vendored copy once upstream handles this.

The build still needs `CPAL_ASIO_DIR` set to the Steinberg ASIO SDK. Without it, `build.rs` downloads the SDK itself, which bypasses the user's licence acceptance. See `tools/asio-probe/build-asio.ps1`.
