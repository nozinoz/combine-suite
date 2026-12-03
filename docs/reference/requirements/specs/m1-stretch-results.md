### M1 three time-stretch engines, delay and processor cost   (run 2026-11-14, 10:43-11:40, mini PC; Yoga run still to come)

Result in one line:  partial (mini PC only). For one stretcher, Bungee's p99 is 0.39x Signalsmith's, at 163-275 ms delay; Rubber Band R3's p99 is 4.65x, at 72-97 ms; Signalsmith's p99 is 0.43 ms, at 79-108 ms. Default stays Signalsmith.

Decision it feeds:
- Fit for decks: Bungee fits on cost (p99 within 1.5x at every speed). Rubber Band R3 does not fit: its p99 is 4.65x, and its delay is only 11 ms lower, short of the 30 ms the rule needs, so it is a "quality option".
- Stem mutes live: the best engine under architecture A (mix, then one stretcher) is Rubber Band at 75-103 ms; Signalsmith is 83-106 ms and Bungee 166-276 ms. That lands in the 30-100 ms band (Signalsmith just over it at -30 %). So use architecture B (one stretcher per stem; mute heard within the output block, 0 ms at 1 ms resolution) for the stems Trellis mutes.
- Default engine: Signalsmith, because the listening round has not happened. Bungee is the cheapest engine that passes the fit rule and the scored checks.

Stage affected:  5 (block budget), 3 (Trellis stem mutes), 6 (sampler).

Run details
- Laptop / role:         mini PC (MINIPC, AMD Ryzen 9 8945HS, 16 logical processors), AC power. Not the Yoga: these are the build machine's numbers, ahead of the Yoga window.
- Audio:                 none, a timing loop: 48 kHz, 512-frame blocks, stereo, key lock on (pitch 1.0)
- Other hardware:        none
- Program and version:   C:\Claude\ArtCraft\v2-measure\m1-stretch\m1b.cpp (new, written to the plan's method; replaces m1.cpp of 13 Nov), build-m1b.sh. g++ 16.2.0 (WinLibs), -O2 -DNDEBUG, no -march, static. Hashes in m1b-build.txt (cost run: m1b.exe 72e2d137...; delay/quality run after the two fixes below: b85df1d7...)
- Libraries and versions: Signalsmith Stretch 88061fd (2026-10-22) + linear 0.6.6, configured as Harvesta 1 does (block 4320, interval 1080); Bungee Basic v2.4.39 61f52bf via Bungee::Stream (maxInput 8192); Rubber Band e4296ac (4.0.0 dev), single-file build with its built-in FFT and resampler, OptionProcessRealTime | OptionEngineFiner, setMaxProcessSize(512); after a reset it gets its preferred start pad and its start delay is trimmed, as its docs say. Sources and licences in ../dl-*/SOURCES.txt. Rubber Band is GPL, so all of this is private.
- Background load at start: wmiprvse 6 %, m6_lua 6 % (another v2 test), svchost 1 %; the PC was also building and testing for other sessions during the run (about 34 % total CPU at one check)
- Harvesta 1 state:      not running (checked before each run); installed build untouched; nothing of Harvesta 1's data opened
- Anything unusual:      below-normal priority (Packaging's rule), pinned to logical processor 2. On a busy machine the maxima include preemption by other processes: Rubber Band's 816-2339 ms maxima and Signalsmith's 42.6 ms are the machine, not the engines. Trust p99 and p99.9 here; take the maxima from the Yoga run.

Numbers. Delay in ms, the median over clicks every 0.5 s of input after a 5 s warm-up. "Measured" runs from when the input frame is handed to the engine to the click's onset (-20 dB) in the output.

| What | Signalsmith -30/-10/+10/+30 % | Bungee | Rubber Band R3 |
|---|---|---|---|
| reported | 109.3 / 95.0 / 85.9 / 79.6 | 275.8 / 221.6 / 187.2 / 163.3 | 42.7 (getStartDelay, every speed) |
| measured, steady | 108 / 94 / 85 / 79 | 275 / 221 / 187 / 163 | 97 / 86 / 78 / 72 |
| measured, after a speed change (1.0 to this) | 109 / 94 / 85 / 79 | 275 / 221 / 187 / 163 | 100 / 87 / 78 / 72 |
| after reset, starting on a click (no pre-roll) | 108 / 94 / 85 / 79 | 275 / 221 / 187 / 163 | 0 / 0 / 0 / 0 (start pad + trim) |
| stem mute A (mix, one stretcher): command to level under half | 106 / 93 / 88 / 83 | 276 / 222 / 190 / 166 | 103 / 86 / 80 / 75 |
| stem mute B (stretcher per stem) | 0 at every speed (within the 1 ms measuring step; the command takes effect at the next block, so up to 10.67 ms in a real deck) | 0 | 0 |

Processor cost per 512-frame block (10.67 ms of audio), music stems of two NI demo Stems files, 60 s measured after 5 s warm-up, 3 runs x 4 speeds; medians over the 12 runs (per-run rows in summary.md):

| What | n per run | mean | p99 | p99.9 | max (busy machine) | unit |
|---|---|---|---|---|---|---|
| Signalsmith x1 | 5625 | 0.169 | 0.425 | 0.506 | 3.1 | ms |
| Signalsmith x4 (a stem deck) | 5625 | 0.606 | 1.506 | 1.712 | 7.4 | ms |
| Signalsmith x8 | 5625 | 1.016 | 2.488 | 2.938 | 42.6 | ms |
| Bungee x1 | 5625 | 0.143 | 0.163 | 0.247 | 2.4 | ms |
| Bungee x4 | 5625 | 0.571 | 0.654 | 0.967 | 5.3 | ms |
| Bungee x8 | 5625 | 1.070 | 1.269 | 1.652 | 20.3 | ms |
| Rubber Band R3 x1 | 5625 | 1.139 | 1.901 | 2.634 | 816 | ms |
| Rubber Band R3 x4 | 5625 | 4.603 | 7.073 | 10.691 | 2339 | ms |
| Rubber Band R3 x8 | 5625 | 8.940 | 14.666 | 23.444 | 1518 | ms |

Real-time factor (mean / 10.67 ms): Signalsmith 0.016 / 0.057 / 0.095, Bungee 0.013 / 0.054 / 0.100, Rubber Band 0.107 / 0.43 / 0.84 for 1 / 4 / 8 stretchers. Signalsmith's work is bursty (median 0.005 ms, the FFT falls in some blocks only); Bungee's is even (median about equal to its mean). Memory per stretcher (private bytes): Signalsmith about 0.6-0.9 MB, Bungee 0.3-0.6 MB, Rubber Band 3-6 MB.

Pass/fail checks
| Check | Threshold | Measured | Pass |
|---|---|---|---|
| Pitch held (440 Hz sine, key lock) | 0 cents | 0.00 cents, all engines and speeds | yes |
| Transient after a reset (cue on kick), peak | >= 0.6 of the input | Signalsmith 0.91-1.13, Bungee 0.92-1.03, Rubber Band 0.60-0.78 | yes (Rubber Band at the edge at -10 % and +30 %) |
| Output level on music | (not set; logged) | Signalsmith -0.17 to -0.32 dB, Bungee -0.09 to -0.67, Rubber Band -0.17 to -0.41 | - |
| Fit for decks (p99 x1 within 1.5x Signalsmith, or delay 30 ms lower) | rule | Bungee 0.39x; Rubber Band 4.65x and -11 ms | Bungee yes, Rubber Band no |
| Suspect runs (one p99 > 20 % from both others) | flag | 7, all Rubber Band (busy machine); listed in summary.md | flagged |

What was not measured, and why:
- The Yoga run, which is the one that counts for the budget: it waits for Packaging's window. The exe copies across as it is.
- Onset after a reset "within 2 ms": a reset without pre-roll makes Signalsmith and Bungee wait out their whole delay, so I report the delay instead. Harvesta 1 primes Signalsmith with history (Stretcher::history, seek), which this test does not do. Signalsmith and Bungee with a pre-roll are still to measure.
- The listening round (optional, needs the user). The 12 WAV files (20 s of AA_ArtificialIntelligence per engine and speed) are in out-minipc-1114 under hashed names; listening-key.csv says which is which (keep it from the listener).
- The cost run was made before the Rubber Band start-pad fix and the level-metric fix. Neither changes steady per-block cost; the delay, mute and quality rows come from the second run.

Compared with anchors: FreeDJ's 70-120 ms for architecture A with Rubber Band R3 (output buffer included) agrees with 75-103 ms here. Their unmeasured 186 ms estimate for Bungee is in the range measured here (166-276 ms, longer when slowed). M3's 0.26 ms per plain key-locked deck in Harvesta 1's callback compares with Signalsmith x1 here at 0.169 mean / 0.425 p99 (mini PC, not the laptop).

Surprises and risks found:
- Rubber Band reports 42.7 ms (getStartDelay) but its sound arrives 72-97 ms after the input goes in, because it takes input in uneven chunks. The documented pad-and-trim start removes the delay at a cue, but not the steady read-ahead.
- Bungee's delay grows when slowed (275 ms at -30 %). It is compensable for a deck playing a file (read ahead), but not for live input or for architecture A mutes.
- Rubber Band at 8 stretchers uses 84 % of real time on one mini PC core, so 4 stem decks (16 stretchers) cannot run on one core.

What to do next:  Run on the Yoga in Packaging's window (exe, data and runner as they are, about 1 hour at below-normal priority). Add the pre-roll reset case for Signalsmith and Bungee. Then the listening round, if the user wants it.

Files:  C:\Claude\ArtCraft\v2-measure\m1-stretch\out-minipc-1114\m1b-minipc-1114.csv (cost, run 1), ...\out-minipc-1114b\m1b-minipc-1114b.csv (delay, mute, quality, run 2), ...\out-minipc-1114b\m1b-combined.csv, ...\out-minipc-1114b\summary.md (every run's row), ...\out-minipc-1114\background-at-start.txt, ...\out-minipc-1114\*.wav + listening-key.csv (and the same in out-minipc-1114b), m1b-build.txt, SOURCES.txt.

Checks done after the run:  no m1b process left; no scheduled task made; no keep-awake used; Harvesta 1 not started and its settings and data folder not opened; no music touched (the stems are decoded copies of NI demo Stems files in data\).

#### Addendum (14 Nov, for V2.0 REQ): pre-roll cue, and reported against measured delay   (mini PC, m1b.exe 6a6f2286, delay part only; out-minipc-1114c)

| Engine | speed -30 / -10 / +10 / +30 % | reported | measured, steady (median) | measured minus reported | cue, no pre-roll | cue with pre-roll |
|---|---|---|---|---|---|---|
| Signalsmith | | 109.3 / 95.0 / 85.9 / 79.6 | 108.0 / 94.0 / 85.0 / 79.0 | -1.3 / -1.0 / -0.9 / -0.6 | 108 / 94 / 85 / 79 | 108 / 94 / 85 / 79 |
| Bungee | | 275.8 / 221.6 / 187.2 / 163.3 | 275.0 / 221.0 / 187.0 / 163.0 | -0.8 / -0.6 / -0.2 / -0.3 | 275 / 221 / 187 / 163 | 275 / 221 / 187 / 163 |
| Rubber Band R3 | | 42.7 (getStartDelay) | 97.0 / 86.0 / 78.0 / 72.0 | +54 / +43 / +35 / +29 | 0 (pad + trim) | 0 |

All in ms; onsets at -20 dB on a 1 ms grid, so "measured minus reported" carries about +-1 ms of measuring step.
- **Signalsmith and Bungee report their delay right** (within about 1 ms, at every speed and after a speed change). Early scheduling by the reported delay works for them. Pre-roll (Signalsmith's seek with seekLength() frames, as Harvesta 1 primes it; Bungee fed the 0.35 s before the cue, output thrown away) does not shorten the delay: it fills the engine so the first grains are whole, but the cue's sound still comes a full delay later. Only reading ahead by the reported delay hides it, which is what Harvesta 1's key lock does.
- **Rubber Band's reported figure is not its delay.** getStartDelay() (42.7 ms at every speed) is what to trim after the start pad. With pad and trim, the output lines up with the input from the cue (a cue sounds at once, with or without real audio as the pad). But it then reads 72-97 ms of input ahead of what it plays, and that is the delay an input-side change (a mute under architecture A, live input) takes to be heard. It fits getStartDelay/speed + about 38 ms (36-39 ms over the four speeds), but that is a fit to these runs, not a figure the library gives. **Early scheduling for Rubber Band would need that figure measured per speed (or the fit checked on the Yoga), not getStartDelay.**
