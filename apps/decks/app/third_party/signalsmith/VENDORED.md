# Signalsmith Stretch, vendored for key lock

- **What:** the C++ headers of Signalsmith Stretch 1.3.1 (`signalsmith-stretch.h`) and the Signalsmith Linear headers it includes (`signalsmith-linear/fft.h`, `linear.h`, `stft.h`). Copied unchanged from the `signalsmith-stretch` 0.1.3 crate on crates.io (which carries the upstream sources), with their licence files.
- **Licence:** MIT for both (`LICENSE-signalsmith-stretch.txt`, `LICENSE-signalsmith-linear.txt`). Copyright Signalsmith Audio Ltd.
- **Our code:** `hv_stretch.cpp` is a small C interface over the stretcher (interleaved stereo in and out), plus a count of C++ allocations on one watched thread for the allocation tests. `build.rs` compiles it with the `cc` crate; `src/stretch.rs` wraps it.
- **Why not a crate:** the wrapper crates on crates.io (`signalsmith-stretch` 0.1.3 needs bindgen and libclang; `ssstretch` 0.1.0 needs cxx) add build tools, and neither lets us count or control what the audio thread allocates. Vendoring keeps the build to g++ (already needed for the ASIO crate on windows-gnu).
- **Needs:** a C++14 compiler on `PATH` (`g++` from WinLibs on windows-gnu).
