# Ledger rows: Traktor Pro 4 effects (HV-059)

One row per finding. Agreement: "NI blanket" unless the code may be another company's library ("unclear", with the reason).

| vendor | what | file/address | date | agreement |
|---|---|---|---|---|
| Native Instruments | Delay effect vtable, param names/buttons/defaults | 140d938a0 (vft), 140d96790, 140d95bf0, 140d95ee0 | 2026-11-15 | NI blanket |
| Native Instruments | Delay DSP process loop (taps, Hermite, filters, ramps) | 140d98110 | 2026-11-15 | NI blanket |
| Native Instruments | RATE step law + display strings | 140dbc9d0, 140dbbcb0, table 143ff2a10 | 2026-11-15 | NI blanket |
| Native Instruments | D/W law, L/R offset | 140dbc4b0 | 2026-11-15 | NI blanket |
| Native Instruments | FEEDB law, input/feedback gain targets | 140dbc6c0, 140dbbe50, 140dbbe00 | 2026-11-15 | NI blanket |
| Native Instruments | FILTER law (HP/LP note tables) | 140dbc770, tables 143ff2950/143ff29b0 | 2026-11-15 | NI blanket |
| Native Instruments | Tempo sync unit, smoothing, sample-rate setup | 140dbcad0, 140dbca30 | 2026-11-15 | NI blanket |
| Native Instruments | Buttons ON/SPR/FRZ, freeze latch, group mode | 140dbc210, 140dbbfc0, 140dbc360, 140dbc120, 140dbc370, 140dbc5b0 | 2026-11-15 | NI blanket |
| Native Instruments | Pitch/frequency table builder (2^(k/60-20)), shared | 1404de380 | 2026-11-15 | NI blanket |
| Native Instruments | Init/reset, delay buffer alloc (262144 + 3 floats) | 140dbb8f0, 140dbbae0, 140dbbed0 | 2026-11-15 | NI blanket |
| Native Instruments | Reverb effect class vftable / dispatch (Metaverb<3>) | 0x140d93ef0..0x140d96fe0 | 2026-11-15 | NI blanket |
| Native Instruments | Reverb process loop (allpass/delay tank, shelves, LFO, Hermite) | 0x140d9d070 | 2026-11-15 | NI blanket |
| Native Instruments | SIZE mapping (lengths, T60, k, input scale) | 0x140dd7370 | 2026-11-15 | NI blanket |
| Native Instruments | LP / HP shelf mapping | 0x140dd7220, 0x140dd70c0 | 2026-11-15 | NI blanket |
| Native Instruments | D/W, freeze, gate logic | 0x140dd6ef0, 0x140dd6d90, 0x140dd7010, 0x140dd6ed0, 0x140dd6eb0, 0x140dd6ee0 | 2026-11-15 | NI blanket |
| Native Instruments | Group mode and idx 0 | 0x140dd6fb0, 0x140dd7060 | 2026-11-15 | NI blanket |
| Native Instruments | Sample-rate setup, smoothing constants | 0x140dd7610 | 2026-11-15 | NI blanket |
| Native Instruments | State init / reset / buffers | 0x140dd66c0, 0x140dd6c40, 0x140dd6af0, 0x140dd6b90 | 2026-11-15 | NI blanket |
| Native Instruments | Defaults, names, button names | 0x140d95f50, 0x140d96890, 0x140d978f0, 0x140d95cb0 | 2026-11-15 | NI blanket |
| Native Instruments | Shared exp table lookup (consumer side) | 0x161dbf640 / 0x161dc4140 | 2026-11-15 | NI blanket (builder traced since: sub_1404de380 fills 2^(i/60-20)) |
| Native Instruments | Filter ladder: 4x bilinear one-pole, tan-series coefficients | 0x140dd1460, 0x140d9c3d0 | 2026-11-15 | NI blanket |
| Native Instruments | Filter exact-solve soft-clip feedback (quadratic) | 0x140d9c3d0 | 2026-11-15 | NI blanket |
| Native Instruments | Filter resonance/make-up laws | 0x140dd16c0, 0x140dd1910 | 2026-11-15 | NI blanket |
| Native Instruments | Filter cutoff/DJ/BRJ mapping and gain routing | 0x140dd0fa0, 0x140dd19e0, 0x140dd1280, 0x140dd0ee0, 0x140dd1350, 0x1619c3ec0 | 2026-11-15 | NI blanket |
| Native Instruments | Filter group-knob taper map | 0x1404bea.. init, 0x140dd09c0 | 2026-11-15 | NI blanket |
| Native Instruments | Filter parameter ramps (128-sample blocks, 20 ms) | 0x140dd1b40 | 2026-11-15 | NI blanket |
| Native Instruments | Filter LFO ladder step, cutoff modulation, wet crossfade | 0x140dd33e0, 0x140dd1d60 | 2026-11-15 | NI blanket |
| Native Instruments | Filter LFO parameters, buttons, group mode | 0x140dd2fa0, 0x140dd2df0, 0x140dd4170 | 2026-11-15 | NI blanket |
| Native Instruments | Filter LFO rate table (16 bars .. 1/32) and initialiser | 0x1619c60f0, 0x1404bef00 | 2026-11-15 | NI blanket |
| Native Instruments | Pitch table lookup (note -> Hz) | 0x161dbf640 | 2026-11-15 | NI blanket |
| Native Instruments | Flanger parameter laws (depth, feedback, saturator, mix) | 0x140dc50c0, 0x140dc4160, 0x140dc4f10, 0x140dc4040 | 2026-11-15 | NI blanket |
| Native Instruments | Flanger process (delay lines, Hermite read, feedback gate) | 0x140dc56b0, 0x140dc54d0 | 2026-11-15 | NI blanket |
| Native Instruments | Shared LFO helper and rate table (sync/free-run) | 0x140e29130, 0x140e29050, 0x140e28fb0, 0x140e28e30, 0x140da1190, 0x140da11f0, table 0x1619c1940 / 0x1619c6b30 | 2026-11-15 | NI blanket |
| Native Instruments | Phaser parameter laws (k, qq table, mix, sweep range) | 0x140deaee0, 0x140dead00, 0x140dec500, 0x140deb2e0, table 0x1619c6af8 | 2026-11-15 | NI blanket |
| Native Instruments | Phaser process (4 all-pass biquads, ZDF feedback, filter) | 0x140deb530, 0x140de9630 | 2026-11-15 | NI blanket |
| Native Instruments | Smoothing constants (0.01^(1/N) one-pole, 50 ms ramps) and exp2/log2 tables | @1619c0930, @1619bf920 | 2026-11-15 | NI blanket |
| Native Instruments | Hermite 4-point interpolation and polynomial sin/cos/exp2 approximations (textbook algorithms written in NI code; no IPP or zplane calls) | 0x140dc56b0, 0x140de9630 | 2026-11-15 | NI blanket |
| Native Instruments | Gater setParam, SHAPE/RATE/NOISE/D-W laws | 140dcbfb0 | 2026-11-15 | NI blanket |
| Native Instruments | Gater setButton (ON/STT/MTE) | 140dcbd60 | 2026-11-15 | NI blanket |
| Native Instruments | Gater per-sample DSP (noise, 7 ms ring, mix) | 140dcc880 | 2026-11-15 | NI blanket |
| Native Instruments | Gater process / tempo alignment | 140dcc770, 140e29bb0 | 2026-11-15 | NI blanket |
| Native Instruments | Gate envelope scheduler (voices) | 140dcc510, 140e29d40, 140e29e50 | 2026-11-15 | NI blanket |
| Native Instruments | Tempo-grid rate change and resync | 140e298d0, 140e29610, 140e29af0 | 2026-11-15 | NI blanket |
| Native Instruments | Rate table (Off,1/4,1/8,1/16,1/32) init | 1404be9a0 (data 1619c1d00) | 2026-11-15 | NI blanket |
| Native Instruments | Ramp snap / reset, group-mode recompute | 140dcb460, 140dccd00, 140dccfb0 | 2026-11-15 | NI blanket |
| Native Instruments | Beatmasher 2 param table, defaults, names | 140da7d20, 140da9790, 140da9c50, 140da9730 | 2026-11-15 | NI blanket |
| Native Instruments | Beatmasher 2 setParam/setButton laws | 140da99e0, 140da9890, 140dab770, 140dabdc0, 140dac410 | 2026-11-15 | NI blanket |
| Native Instruments | Beatmasher 2 LEN/step tables | 1619b9ce0, 1619b9d08, 1619b9a60, 1619b9a10 | 2026-11-15 | NI blanket |
| Native Instruments | Beatmasher 2 per-sample DSP (ring buffers, gate, crossfades, mix) | 140daa010, 140da7e80 | 2026-11-15 | NI blanket |
| Native Instruments | Beatmasher 2 process/clock handling, startup fade | 140da9d60, 140da29c0 | 2026-11-15 | NI blanket |
| Native Instruments | Beatmasher 2 constants (0.45, 0.525, -0.35, 1.11111, 0.9, 10, 0.008, 0.156) | 143ff2634, 143ff263c, 143ff264c, 143ff2644, 143184b50, 143172098, 1431a6b50, 143ff2648 | 2026-11-15 | NI blanket |
| Native Instruments | Static pow2 table init, 2^(i/60-20), 2401 entries with deltas (shared by T3 and others) | 0x1404de380 | 2026-11-15 | NI blanket |
| Native Instruments | Delay T3 effect object ctor/factory (state size 0x2e0) | 0x140d94f60 | 2026-11-15 | NI blanket |
| Native Instruments | Delay T3 StaticProperties defaults | 0x140d95f90 | 2026-11-15 | NI blanket |
| Native Instruments | Delay T3 process loop (loop filters, hermite read, feedback, freeze) | 0x140d9dcf0 | 2026-11-15 | NI blanket |
| Native Instruments | Delay T3 tempo to 1/32-note length | 0x140df8b50 | 2026-11-15 | NI blanket |
| Native Instruments | Delay T3 RATE / FR.R / FEEDB / FILTER / D/W handlers | 0x140df8990, 0x140df8110, 0x140df8710, 0x140df8790, 0x140df85b0 | 2026-11-15 | NI blanket |
| Native Instruments | Delay T3 input gain law | 0x140df7f40 | 2026-11-15 | NI blanket |
| Native Instruments | Delay T3 group-mode switch | 0x140df8340 | 2026-11-15 | NI blanket |
| Native Instruments | Delay T3 FRZ / ON / group-ON handlers | 0x140df8140, 0x140df8240, 0x140df8000 | 2026-11-15 | NI blanket |
| Native Instruments | Delay T3 prepare (ramp lengths 50 ms / 1 s / 100 ms) | 0x140df8a40 | 2026-11-15 | NI blanket |
| Native Instruments | Delay T3 rate text / display | 0x140df7d80 | 2026-11-15 | NI blanket |
| Native Instruments | Reverb T3 effect object ctor/factory (state size 0x2f0) | 0x140d95020 | 2026-11-15 | NI blanket |
| Native Instruments | Reverb T3 StaticProperties defaults | 0x140d95fe0 | 2026-11-15 | NI blanket |
| Native Instruments | Reverb T3 process (3 all-pass, 2 shelves, modulated cross feedback) | 0x140d9e820 | 2026-11-15 | NI blanket |
| Native Instruments | Reverb T3 SIZE / delay table / RT60 gain law | 0x140df97e0, 0x140df93c0 | 2026-11-15 | NI blanket |
| Native Instruments | Reverb T3 LP and HP shelf laws (polynomial tan) | 0x140df94e0, 0x140df9260, 0x140df93e0, 0x140df9400 | 2026-11-15 | NI blanket |
| Native Instruments | Reverb T3 D/W, freeze, ON handlers | 0x140df9420, 0x140df9040, 0x140df9650, 0x140df8f00, 0x140df9020, 0x140df9000, 0x140df8fe0 | 2026-11-15 | NI blanket |
| Native Instruments | Reverb T3 group-mode switch and amount handler | 0x140df90b0, 0x140df9440 | 2026-11-15 | NI blanket |
| Native Instruments | Reverb T3 prepare (ramp lengths 25 ms / 60 ms, LFO 0.5 Hz) | 0x140df96a0 | 2026-11-15 | NI blanket |
| Native Instruments | Tape Delay vtable, names, buttons, defaults, dispatcher | 143ff1be8 (vft), 140d96a30, 140d95db0, 140d96010, 140da0ea0 | 2026-11-15 | NI blanket |
| Native Instruments | Tape Delay DSP main loop (tape read, loss LP, saturator, record filters, output shelves, limiter) | 140d9f250 | 2026-11-15 | NI blanket |
| Native Instruments | Tape Delay SPEED law, SyncHelper exponential mapping | 140dfafe0, 140dfb850, 140f30ec0, 140f32770, 140f327b0 | 2026-11-15 | NI blanket |
| Native Instruments | Tape Delay ACCL (tape speed slew), FBK, FILT, D/W, ON, FRZ, group mode | 140dfa6c0, 140dfb000, 140dfb060, 140dfa880, 140dfba50, 140dfb210, 140dfa810, 140dfadd0, 140dfaad0 | 2026-11-15 | NI blanket |
| Native Instruments | Tape saturation table (RE201 class, 256 entries) and builder | 143ff4330, 140f32ab0, 140dfa5a0 | 2026-11-15 | NI blanket |
| Native Instruments | Tape Delay sample-rate setup, buffer allocation, coefficient constants, reset, limiter parameters | 140dfb340, 140dfa5b0, 140dfb0e0, 140dfb180, 140dfb8d0, 140dfb9d0 | 2026-11-15 | NI blanket |
| Native Instruments | Tape Delay dormant hiss / flutter / dropout generators (constructor only) | 140df9cb0, 140dfb2c0, 140dfbb30, 140dfa9c0 | 2026-11-15 | NI blanket |
| Native Instruments | Ramp Delay vtable, names, buttons, defaults, setParam/setButton | 143ff3ed8 (vft), 140dedfc0, 140dedf50, 140dec8d0, 140dee260, 140dee0d0 | 2026-11-15 | NI blanket |
| Native Instruments | Ramp Delay DSP per-sample loop and start/reset | 140dee7d0, 140deca20, 140dee700 | 2026-11-15 | NI blanket |
| Native Instruments | Ramp Delay RATE / DURATION tables, FILTER note tables, FB+ and FRZ logic, group mode | 1619c6d68, 1619c6d48, 1619c6da0, 1619c6d88, 140df04d0, 140defcb0, 140def8e0, 140defaa0, 140defeb0 | 2026-11-15 | NI blanket |
| Native Instruments | Pitch table (shared) used for frequency laws | 161dbf640 (built by 1404de380) | 2026-11-15 | NI blanket |
| Native Instruments | TurntableFX param laws (B.SPD ramp N=(1-x)^2*200000+5000, a=x^2*0.0003+1e-6; R.SPD table; AMNT 8000x+3000) | 0x140e011e0 | 2026-11-15 | NI blanket |
| Native Instruments | TurntableFX per-sample engine (brake, rewind v-=(v/16+1)a, rock parabolic sine, bar-aligned spin-up, DC blocker 5 Hz) | 0x140e01680 | 2026-11-15 | NI blanket |
| Native Instruments | TurntableFX button handlers (BRK/REW/RCK/ON) | 0x140e04360, 0x140e03760, 0x140e03d30, 0x140e04910 | 2026-11-15 | NI blanket |
| Native Instruments | TurntableFX init / tempo constants (10-beat gate, 4-beat bar) | 0x140dfec10 | 2026-11-15 | NI blanket |
| Native Instruments | Bouncer param laws (SPEED dead zone and rate, FILTER 8.1774*2^((92v+40)/12), TRANSP +/-36 semitone) | 0x140db7500 | 2026-11-15 | NI blanket |
| Native Instruments | Bouncer SPEED recompute and rate formula (T/2, 2T/4T, 142 Hz) | 0x140dba780, 0x140dbb550 | 2026-11-15 | NI blanket |
| Native Instruments | Bouncer engine (Hermite voices, SVF lowpass, mix) | 0x140db7a20 | 2026-11-15 | NI blanket |
| Native Instruments | Bouncer init and constants (7 ms glides, 0.6 q) | 0x140db5890 | 2026-11-15 | NI blanket |
| Native Instruments | Bouncer bypass crossfade wrapper (512-sample raised cosine) | 0x140da29c0 | 2026-11-15 | NI blanket |
| Native Instruments | shared 4-point Hermite interpolator, dry/wet law d(2-d) and 1-d^2 | inlined in 0x140e01680, 0x140db7a20 | 2026-11-15 | NI blanket |
| Agreement | What | Address | Date | Basis |
| Native Instruments | Iceverb vftable and class layout | 0x140e28420..0x140e282e0 | 2026-11-15 | NI blanket |
| Native Instruments | Iceverb param names, defaults, factory | 0x140e280f0, 0x140e28140, 0x140e283e0, 0x140e28330 | 2026-11-15 | NI blanket |
| Native Instruments | Iceverb setters SIZE/COLOR/ICING/D-W/group | 0x140e2d510, 0x140e2d590, 0x140e2d0e0, 0x140e2d5b0, 0x140e2d490, 0x140e2d5d0, 0x140e2d1b0, 0x140e2d5f0 | 2026-11-15 | NI blanket |
| Native Instruments | Iceverb freeze/ON state logic, group mode | 0x140e2cf70, 0x140e2d2d0, 0x140e2d080, 0x140e2d0a0, 0x140e2d0c0 | 2026-11-15 | NI blanket |
| Native Instruments | Iceverb process loop (bandpass x2, 6 allpass + delay loop, ramps) | 0x140e2c570 | 2026-11-15 | NI blanket |
| Native Instruments | Iceverb prepare/ctor/reset | 0x140e2d640, 0x140e2c2a0, 0x140e2ce40 | 2026-11-15 | NI blanket |
| Native Instruments | Color Hz table builder (2^(k/60-20)) and wet comp table | 0x1404de380, 0x161dbf640, 0x161a20d30 | 2026-11-15 | NI blanket |
| Native Instruments | Iceverb constants pool | 0x15fed5e88..0x15fed6ae0 | 2026-11-15 | NI blanket |
| Native Instruments | ContentEntryTrackAnalyzer orchestrator (BPM/key/gain job flags, lock mask) | 0x140825890 | 2026-11-15 | NI blanket |
| Native Instruments | Key index 0..23 check (KeyConstant::highestMusicalKey); key notation settings | 0x14082c3e0, 0x143170490, 0x1431704b0 | 2026-11-15 | NI blanket |
| Native Instruments | BeatDetector create/reset/init (fs 44100, 140/300 Hz LPs, envelopes, 2048 history) | 0x14066fce0, 0x14067fa70, 0x140679e20 | 2026-11-15 | NI blanket |
| Native Instruments | BeatDetector constants pool | 0x143184b28..0x143184c0c | 2026-11-15 | NI blanket |
| Native Instruments | BPM range fallback 110/220; autogain "unset" sentinel -1e8 | 0x161a298c0, 0x1431720d8 | 2026-11-15 | NI blanket |
| Native Instruments | NML LOUDNESS PEAK_DB/PERCEIVED_DB/ANALYZED_DB read/write | 0x14044f5de, 0x14044f660 | 2026-11-15 | NI blanket |
| Native Instruments | FXUnit class (vftable, ctor, layout) | 0x1431757e0, 0x140580e40 | 2026-11-15 | NI blanket |
| Native Instruments | FXUnit::process: serial 3-slot chain, dry tap, unit wet/dry mix, 32-sample crossfade | 0x1405afe40, 0x1406772e0, 0x1406770c0, 0x1406702d0 | 2026-11-15 | NI blanket |
| Native Instruments | FXSlot::processAudio (in-place effect process, effect swap, bypass crossfade, always-process registry) | 0x1405b18f0, 0x14059cda0, 0x1405a5b00, 0x140580c10 | 2026-11-15 | NI blanket |
| Native Instruments | Unit D/W law (dry 1-w, wet w, 64-sample linear ramp) and ramp helpers | 0x1405b4d40, 0x1405976c0, 0x140597680, consts 0x143172058, 0x143179398 | 2026-11-15 | NI blanket |
| Native Instruments | Single/Group decision: own-D/W test, slot-1 D/W forwarder, effect vft[6] built-in flag | 0x1405ba0c0, 0x1405b5030, 0x1404ea000, 0x140527040 | 2026-11-15 | NI blanket |
| Native Instruments | Mode setter, mode-change handler, param/button re-push, button gating | 0x14059df30, 0x1405aa290, 0x1405a29e0, 0x1405b4e60, 0x1405b4f70 | 2026-11-15 | NI blanket |

## Ledger rows: key lock, time-stretch, stems (S3, S4), 2026-11-15

| vendor | what | file/address | date | agreement |
|---|---|---|---|---|
| Native Instruments | TimeStretchingModule global lock (staticInit / free) | 0x1406830d0, 0x140683060, obj 0x161cf4f40 | 2026-11-15 | NI blanket |
| Native Instruments | Per-deck stretcher (re)create, rebuild on sample-rate change | 0x14067a200 | 2026-11-15 | NI blanket |
| Native Instruments | Elastique3Proxy forwarding vftable | 0x143184750, 0x1406729b0..0x140672a50 | 2026-11-15 | NI blanket |
| zplane | elastique Pro V3 create call (2 ch, rate, mode 1, min factor 0.1) | 0x1421f5e90, const 0x1431793ac | 2026-11-15 | unclear (zplane) |
| zplane | elastique Pro V3 / Eff V3 / PSOLA class vftables | 0x1610e1260, 0x1610e1328, 0x1610e1528, 0x1610e1c38, 0x1610e1a18, 0x1610e1878 | 2026-11-15 | unclear (zplane) |
| zplane | meaning of the ten forwarded interface slots (0x18..0x78) | via 0x143184750 | 2026-11-15 | unclear (zplane) |
| Native Instruments | Key lock law: pitch from speed, Normal/Scratch windows, fades, clamp 0.1..10 | 0x1406747a0, consts 0x143172068, 0x143179400..0x143179418, 0x14317b760, 0x143184b80..0x143184bb0, 0x14317edc8 | 2026-11-15 | NI blanket |
| Native Instruments | KeyLockRange setting -> global flag (1 = Scratch) | 0x140514590, 0x161999c60 | 2026-11-15 | NI blanket |
| Native Instruments | Deck stretcher shutdown (worker event, wait, delete) | 0x140672260 | 2026-11-15 | NI blanket |
| Native Instruments | Per-block stretch driver (re-prime on start/stop/reverse/mode, 16-block holdoff) | 0x14067d240 | 2026-11-15 | NI blanket |
| Native Instruments | Stem separator TDSP loader, DemucsV4 descriptor (rate as text) | 0x140da1420, 0x140da1580, vft 0x143ff22f8 | 2026-11-15 | NI blanket |
| Native Instruments | Separation caller, >48 kHz downsample before encode | 0x140c1c420 | 2026-11-15 | NI blanket |
| Native Instruments (iZotope) | iZMLSSTDSP.dll TDSP parameter names (Separation Strength, Overlap %, Phase-inversion Augmentation, per-stem Gain/Sensitivity), model file names, tensor names | Resources64\iZMLSSTDSP.dll strings | 2026-11-15 | NI group (iZotope) |
| Meta AI Research | HT-Demucs / HT-Demucs-FT model identity (file names only, model not read) | Resources64\iZMLSSTDSP.dll strings | 2026-11-15 | Other: unclear (model weights) |
| Native Instruments | StemSeparation Job::run, Scheduler::executeStemSeparation, downbeat finder | 0x140c1e9a0, lambdas 0x143219250, 0x1431b7a98, 0x1432191a8 | 2026-11-15 | NI blanket |
| Native Instruments | .stem.mp4 suffix, MF SinkWriter stem file writer | 0x14054cc30, 0x1431729c0, vft 0x143218d08 | 2026-11-15 | NI blanket |
| Native Instruments | Stem deck property names (volume, muted, filter_on, filter_value, fx_send, fx_send_on, color_id) | 0x1407682c0 | 2026-11-15 | NI blanket |
| Native Instruments | StemChain FX4 effect id 0x69, setParam (on/off, +-12 dB clamps) | vft 0x143ff41d8, 0x140df7590, 0x140df77c0 | 2026-11-15 | NI blanket |
| Native Instruments | StemMasterChain (comp + limiter for stem-file mastering) | vft 0x15ffa63c0, 0x140f2d990 | 2026-11-15 | NI blanket |
| Native Instruments | StemComp compressor prepare/process and constants | vft 0x15ffa62f8, 0x140f2d6f0, 0x140f2e890, consts 0x143ff3508, 0x15ffa6488, 0x15ffa6490, 0x143184b38, 0x143219c10 | 2026-11-15 | NI blanket |
| Native Instruments | Loop Recorder overdub mix (stream = stream x (1 - decay) + new input) | 0x1405d3a40 | 2026-11-15 | NI blanket |
| Native Instruments | Loop Recorder settings read (OverdubDecay x 0.01 into +0x18c, Latency into +0x154) and defaults (both float 0.0) | 0x1405d48c0, 0x140c09e32, 0x140c09e93, strings 0x14317be08/0x14317be20 | 2026-11-15 | NI blanket |
| Native Instruments | Mix Recorder settings defaults (Splitsize 2048, Source -1, Prefix) | 0x140c09d0b, 0x140c09d6e, 0x140c09dd1 | 2026-11-15 | NI blanket |
| Native Instruments | StorageAudioRecorder flush (float ring 131072 frames, 4096-frame blocks to encoder) | 0x14067e510 | 2026-11-15 | NI blanket |
| Native Instruments | Waveform data generator: push, block loop and summation pyramid, column rasteriser, resize | 0x140c465b0, 0x140c47040, 0x140c46ad0, 0x140c45400, 0x140c44f60, 0x140c45e70 | 2026-11-15 | NI blanket |
| Native Instruments | Waveform band-split filter (150 / 670.8 / 3000 Hz) and envelope times, init and step | 0x140c46ee0, 0x140c47470; constants 0x14321b058..0x14321b064, 0x143172038, 0x1431793ac, 0x1431a6b4c, 0x14321b054, 0x14321b050, 0x143183bf8 | 2026-11-15 | NI blanket |
| Native Instruments | Stripe builder (150 columns/s, peak follower, band means, normalisers, HSV floors, height x31) | 0x140c3f590; constants 0x14321acf0..0x14321ad50 | 2026-11-15 | NI blanket |
| Native Instruments | Stripe colour modes (four colour functions) and RGB/HSV helpers | 0x140c40380, 0x140c40440, 0x140c402a0, 0x140c3ec30, 0x141ebc050, 0x141ebbef0 | 2026-11-15 | NI blanket |
| Native Instruments | Wavedisplay.ColorMode index to name (0 Ultraviolet, 1 Infrared, 2 X-Ray, 3 Spectrum), prefs list and stripe lambda mapping | 0x140c46170, 0x140c71960, 0x1404ab71e, 0x1404abba0, 0x140570cd0, 0x140c3f590 lambdas 0x140c3eba0/0x140c3ec00/0x140c3ebd0/0x140c3ec30, vftables 0x14321ac18..0x14321acc0 | 2026-11-16 | NI blanket |
| Native Instruments | Stripe colour matrices corrected (clamp 0.01..1, out = B,G,R, 3 bits per channel, 5-bit height) | 0x140c40380, 0x140c402a0, 0x140c40440, 0x140c3ec30, consts 0x14321acf4..0x14321ad38, 0x143184be0 | 2026-11-16 | NI blanket |
| Native Instruments | Key Text tag export follows Browser.KeyNotation.Exported (5 = original text); key name tables | 0x140858d10, 0x140859190, 0x14083f490, 0x140d7e2f0, tables 0x1619b7b70/7e70/8170/8470, global 0x161cf8894, vft 0x1431b8580 | 2026-11-16 | NI blanket |
| Native Instruments | Device waveform Entry-to-colour lambdas (createColorFunctionByMode) and ByColorId table | 0x140c44a90, 0x140c44ad0, 0x140c44b20, 0x140c44b80, 0x140c46340, vft 0x14321aed8..0x14321afb8 | 2026-11-16 | NI blanket |
| Native Instruments | S8/S4MK3 screen waveform colour matrix QML (low1/low2 .. high2 per deck colour) | Resources64\qml\Screens\S4MK3\Views\Colors.qml, S8\Views\Waveform\SingleWaveform.qml | 2026-11-16 | NI blanket |
| Native Instruments | NI::SOUND AudioSampleItem storage: u32 rate, u32 samples, u32 channels, float32 planar (type id 0x70) | 0x140f60d70, 0x140f694f0, 0x141eafe90, 0x141eb0020, 0x141eaffb0, vft 0x160058da8 | 2026-11-16 | NI blanket |
| Native Instruments | NI::SOUND ExternalFileReference (0x6e) and EncryptionItem (0x74, flag only) bodies, derived-item matchers | 0x140f61680, 0x140f6a0f0, 0x140f5ce00, 0x140f615b0, 0x140f69fa0, 0x140f61ea0, 0x140f4dad0, 0x140f5a9f0, 0x140f5aad0, 0x140f5aaf0 | 2026-11-16 | NI blanket |
| Native Instruments | Stripe reduce = float max-reduction (norm = max of three weighted band maxima); per-chunk band mean of abs enveloped values | 0x142a0e400, 0x140c3f590; consts 0x14321ad3c, 0x14321ad40, 0x14321ad08 | 2026-11-16 | NI blanket |
| Native Instruments | Stripe: HSL forward (L floor 0.4, S floor 0.3) then HSV rebuild with V = L, x2, before the colour-mode lambdas | 0x141ebc050, 0x141ebbef0, 0x140c3f590; consts 0x1431a6b64, 0x143184b40, 0x14317edc0, 0x143179390 | 2026-11-16 | NI blanket |
| Native Instruments | Waveform band filter details: state-variable stages (damping 2.0), per-sample attack/release envelopes before chunk mean, sr<44000 high-band path scaled by sr/44100 | 0x140c46ee0, 0x140c47470; consts 0x14321b04c, 0x14321b060, 0x14321b460 | 2026-11-16 | NI blanket |
| Native Instruments | Waveform band filter exact topology: four parallel Chamberlin state-variable lanes (f = 2pi x 150/670.8/3000/670.8 Hz / sr, damping 2.0) all fed the same raw sample; low = abs(lp lane 0 after update), mid = abs(bp lane 3 after update; lane 3 is re-seeded from lane 1 and is identical to it), high = hp lane 2 before update (sr >= 44000); no f or q scaling on outputs | 0x140c47470 (step), 0x140c46ee0 (init), 0x140c3f8c3 (call site) | 2026-11-16 | NI blanket |
| Native Instruments | Waveform filter object layout: f vector +0x00, damping vector +0x10, bp states +0x20, lp states +0x30, sr +0x48, envelope coefficients +0x4c..+0x60, envelope states +0x64/+0x68/+0x6c; MXCSR 0x9f80 (FTZ/DAZ) | 0x140c46ee0, 0x140c47470 | 2026-11-16 | NI blanket |
| Native Instruments | Waveform filter output vector (1.0, 0.6 x low env, mid env, 1.2 x high env); envelope env = c*env + (1-c)*abs with attack coefficient chosen when abs > env | 0x140c475c7..0x140c475f5 | 2026-11-16 | NI blanket |
| Native Instruments | Loop Recorder state field +0x160 (0 empty, 1 stopped, 2 playing, 3 first pass, 4 overdub); Record/Play/Undo/Del/Size/Source handlers | 0x1405d51f0, 0x1405d5190, 0x1405d56f0, 0x1405d38e0, 0x1405d5110, 0x1405d54e0, 0x1405d5520, 0x1405d4ad0 | 2026-11-16 | NI blanket |
| Native Instruments | Loop Recorder start quantisation: nearest master beat from Master Clock Phase (id 0x3f, -0.5..+0.5) and Master Tempo (id 0x40); positive = back-date from pre-loop buffer, negative = wait | 0x140598ec0, 0x1405d5960, 0x1405d57a0, registration 0x140583e40 | 2026-11-16 | NI blanket |
| Native Instruments | Loop Recorder per-block record/overdub loop: first pass auto-stops and plays; overdub wraps until stopped; loop frames + 0x40 per pass | 0x1405d4c80, 0x1405d3a40 | 2026-11-16 | NI blanket |
| Native Instruments | Loop Recorder Ext latency: ms x 0.001 x sr, source index 2 only, added to the skip counter after the playback countdown; SIZE table 4/8/16/32 | 0x1405d57a0, 0x1405d5110 (table 0x1619994c0), 0x1405d54e0 | 2026-11-16 | NI blanket |
| Native Instruments | Loop Recorder Undo/Redo = one-level buffer swap (+0x164 1 <-> 2); Record on a loop copies the loop to the backup first; Record pressed during the first pass cancels to empty | 0x1405d56f0, 0x1405d51f0, 0x1405d5520 | 2026-11-16 | NI blanket |
| Native Instruments | Loop Recorder inner LoopPlayer deck (tempo set to master at record, position/tempo read from deck for progress); Dry/Wet stored as 2x^2; streaming-track record restriction | 0x1405d3740, 0x1405d3e70, 0x1405d5140, 0x1405aacf0, 0x1405b7fe0 | 2026-11-16 | NI blanket |

## Ledger rows: tempo candidates and beat phase (HV-012), 2026-11-16

| vendor | what | file/address | date | agreement |
|---|---|---|---|---|
| Native Instruments | Library BPM job: transients required, range from track (+0x2c8/+0x2cc) else global, detect -> (bpm, firstBeat), AutoGrid cue at firstBeat*1000 ms | 0x140833bc0, 0x140827770, 0x140f04b00 | 2026-11-16 | NI blanket |
| Native Instruments | Tempo detector: 8 s windows hop 2 s, per-window tempo carried into the next window, cluster vote of window tempos (+-2 %), octave candidates in [lo, 2lo) scored by modal bar-sum vs 2.7 | 0x140f04c40, 0x140f02fb0, 0x140f07740 | 2026-11-16 | NI blanket |
| Native Instruments | Window tempo candidates: IOI lags to 4 followers, 11001..54999 samples, cluster +-1.25 %, vote >= 0.5 max, carry seeded at x1/x0.5/x2 | 0x140f02af0, 0x140f04270 | 2026-11-16 | NI blanket |
| Native Instruments | Candidate scoring: grid fit with 5.1 % snap, tempo < 140 judged at 2x, weightSum / coverage > 90 / lowest tempo rule | 0x140f037f0, 0x140f03380 | 2026-11-16 | NI blanket |
| Native Instruments | Tempo refinement: 4 levels of 20 tempi (step 0.1 to 0.0001), fold histogram variance, triangle kernel 0.2 per bin, 128 to 1024 bins | 0x140f0c510, 0x140f0cce0 | 2026-11-16 | NI blanket |
| Native Instruments | Beat phase: histogram argmax + 1/64 beat centroid, bar position from filtered bass w2 over 4 beat candidates | 0x140f067e0, 0x140f0d530 | 2026-11-16 | NI blanket |
| Native Instruments | Transient weights: w1 flux peak normalised by max, w2 bass step sum over +-68 frames; peak pick and snap | 0x140f087a0, 0x140f0b3c0, 0x140f0d170, 0x140f10ae0 | 2026-11-16 | NI blanket |
| Native Instruments | BPM range presets (10 objects, 48..95 to 128..255, 110..220), default Mode 9, global write, track range copy | 0x14049e960, 0x161d0e8f0, 0x140c28210, 0x140c281e0, 0x140515dd7, 0x140f10300, 0x140c06dbc, 0x140a5a228 | 2026-11-16 | NI blanket |
| Native Instruments | Default-range octave classifier (RBF decision, halves tempo when flag 0) and downbeat shift module | 0x140f17200, 0x140f1a160, 0x140f18d70, 0x140f09de0, 0x140f051a0, model 0x161d49370..0x161d493d0 | 2026-11-16 | NI blanket |
| Native Instruments | Correction: BeatDetector (0x140676130 etc.) is the live deck tracker, not library analysis | 0x14066fce0, 0x1405fac90 | 2026-11-16 | NI blanket |

## Ledger rows: tempo halving classifier, transient front end (HV-012 part 2), 2026-11-16

| vendor | what | file/address | date | agreement |
|---|---|---|---|---|
| Native Instruments | Tempo-octave classifier: dlib normalised RBF decision function (289 SVs x 11, gamma 2.0, b 0.146206), 16x11 projection, v1/v2 standardisation; tables dumped to tempo-rbf-model.csv | 0x140f18d70, 0x140f17200, 0x1404ce400, 0x1404ce1f0, 0x1404d9610, 0x1404ce130, 0x1404ce2d0, 0x1404d9000, 0x1404ce720, 0x140f163b0, 0x161d49328..0x161d493d0 | 2026-11-16 | NI blanket |
| Native Instruments | Classifier features: bar matrix from peak-picked activation curves (16 slots per bar, 2 channels), 8 circular-correlation templates over 2-bar blocks, mean and std over blocks | 0x140f18430, 0x140f14160, 0x140f1e550, 0x140f1f610, 0x140f00600, 0x140f150d0 | 2026-11-16 | NI blanket |
| Native Instruments | Transient front end: 22050 Hz mono, 512 FFT, Hann x0.5, hop 32, 80 log10 bins, flux, 8-frame coarse flux, 1.25 x block mean threshold, +-3 strict peak, fine-frame snap | 0x140efef30, 0x140f0b7c0, 0x140f10ae0, 0x140f0b3c0, 0x140f0d170, 0x140f072f0, 0x141e60900 | 2026-11-16 | NI blanket |
| Native Instruments | log10 polynomial approximation (coefficients 0.40526167, 0.10423073, 0.30103) | 0x140f0b7c0, 0x15ff40b58, 0x15ff40b4c, 0x143ff371c | 2026-11-16 | NI blanket |
| Native Instruments | Beat-phase fold histogram constants confirmed: 4 levels, 0.2-per-bin triangle, variance score, 1/64-beat centroid | 0x140f0c510, 0x140f0cce0, 0x140f0d530 | 2026-11-16 | NI blanket |
| Native Instruments | Beat-curve CNN (kick/snare activations A and B): 15x80 window, conv 3x7 x5, pool 3, conv 3x3 x10, pool 3, dense 560-100 sigmoid, 100-4 softmax, dropout scale 0.5; weight tables dumped to tempo-cnn/ | 0x140f16f70, 0x140f16b00, 0x140f17ed0, 0x140f17ca0, 0x140f1b940, 0x140f19e60, 0x140f1d500, 0x140f1f090, tables 0x15ff40e58..0x15ff78a30 | 2026-11-16 | NI blanket |
| Native Instruments | CNN front end: Hamming 2048 FFT at hop 256 (22050 Hz), 80 features (40 raw bins + 40x986 filterbank), zero padding, global max, log10 polynomial (1.34625, 0.346247), mean/std standardisation; filterbank and mean/std tables dumped | 0x140f1e050, 0x140f1d2b0, 0x140f1d960, 0x140f18330, 0x140f26640, 0x140f21350, 0x15ff78cb0, 0x15ff78a30, 0x15ff78b70 | 2026-11-16 | NI blanket |
| Native Instruments | Curves A and B post-processing: max(class 1 or 2, class 3), loudness weight on B, Hamming(10) smoothing, mean removal, rectify, max normalise | 0x140f1a4d0, 0x140f13f50, 0x140f28f70, 0x140f1d4d0 | 2026-11-16 | NI blanket |
| Native Instruments | Resampler to 22050 Hz mono: (L+R)/2 mix, Kaiser beta 8 sinc 16-tap half-band 2:1 decimator for 44.1 kHz, polyphase modes for other rates | 0x140597a30, 0x141ea4e80, 0x141ea5a70, 0x141ea5f30, 0x141ea6cb0, 0x141ea5200, 0x141ea1720 | 2026-11-16 | NI blanket |
| Native Instruments | Windowed tempo rule: 8 s windows every 2 s, carry seeding, lag clusters (1.25 %), 4 or 5 grid fits per seed with coverage and weight-sum choice, double-speed test below 140 BPM, window clusters (2 %) | 0x140f04c40, 0x140f02af0, 0x140f04270, 0x140f037f0, 0x140f03380, 0x140f02fb0 | 2026-11-16 | NI blanket |
| Native Instruments | Python reference ports of the above (curves, classifier, window rule) checked on 19 real tracks | reference/parity/rea/tempo-cnn/ | 2026-11-16 | NI blanket |
