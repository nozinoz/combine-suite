# Rubber Band Library (HV-103 key-lock bench build)

Source: https://github.com/breakfastquay/rubberband, commit e4296ac80b1170018a110bc326fd0d45a0eb27d6 (meson.build says 4.0.0, a development commit of 2025-02-27). Copied 15 Nov 2026 from the V2-M1 download folder: `single/`, `src/`, `rubberband/` (headers) and `COPYING`, unchanged.
Licence: GNU GPL v2 or later (COPYING). The user decided on 15 Nov 2026 that GPL candidates for HV-101..103 may be used in the repository; licensing is handled by the user and their counsel.
Use: built by build.rs from `single/RubberBandSingle.cpp` (its built-in FFT and resampler) behind the C interface in `hv_rb.cpp`; engine R3 (`OptionEngineFiner`), real-time mode. Chosen at run time (Preferences > Key lock engine) against Signalsmith Stretch.
