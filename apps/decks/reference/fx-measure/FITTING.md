# HV-059 fitting harness (app/src/fx_fit.rs, test-only)

Renders Harvesta's effect offline with the capture's input and settings and compares it with the Traktor capture: level (noise, tone, burst windows), third-octave band response (noise window; sweep window coarsely), RT60 after the burst, and the D/W law (the tone level at each D/W of the same effect and knobs). Target: band RMS <= 1 dB, levels within 1 dB.

## Capture folder (what DEV3 delivers)
- `input.wav`: the test signal as played (any rate; resampled to the captures' rate).
- one WAV per pass (Traktor loopback, 16/24/32-bit or float), trimmed so its sample 0 is the input's sample 0, or give `offset_s`.
- `manifest.csv`, header required: `file,effect,k1,k2,k3,dw,b1,b2,b3,bpm,offset_s,beat0`
  - `effect`: FxKind in lower case: delay, reverb, reverbt3, iceverb, phaser, tapedelay, rampdelay, bouncer, filterlfo ...
  - knobs and D/W as 0..1, buttons 0/1, `beat0` = the master-clock beat at input sample 0 (LFO phase; 0 if not controlled, then use SCAN).
  - one `dry` row = the same input captured with the unit off (the reference; without it `input.wav` is used, which hides Traktor's headroom/limiter gain).
- `windows.txt` (optional): `noise 4 8`, `burst 8 8.25`, `tone 12 20`, `sweep 20 28` (seconds; defaults are the 8 Nov test file).

## Run (release; MinGW on PATH)
```
set HV_FXFIT_DIR=C:\HvCapture\cap1115
cd app && cargo test --release fxfit_report -- --ignored --nocapture
```
Options: `HV_FXFIT_OUT=report.csv`, `HV_FXFIT_BANDS=1` (per-band Traktor vs Harvesta), `HV_FXFIT_SCAN=1` (search the LFO beat offset 0..4 beats for modulated effects).
`fxfit_harness_reads_a_folder_and_matches_itself` checks the tool on every `cargo test`.

## By-ear switches (HV-059 part 6)
The Ramp Delay and Tape Delay ports of fx-algorithms.md are built but off by default. To hear them,
start Harvesta with `HARVESTA_FX_RAMP_TR=1` and/or `HARVESTA_FX_TAPE_TR=1` (0 = off); read when the
effect is created, so reselect the effect after changing it. Neither is checked against a Traktor capture.
