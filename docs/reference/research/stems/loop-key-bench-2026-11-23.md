# Loop key bench (HV-156 follow-up, 23 Nov 2026)

Question: how well does our key detector name the key of a loop-length clip, and which thresholds keep wrong keys off the screen. Mini PC only; MUSDB18-HQ test set (50 mixtures), no library files, nothing downloaded.

## Method
- Clips: 1, 2, 4, 8 bars (4 beats each) at 90, 110, 125, 140, 160, 175 BPM, at 3 places per track (25 %, 50 %, 75 %, moved on by whole seconds while the clip is quieter than -45 dBFS, so silence is skipped): 3,600 clips, 1 bar = 1.4-2.7 s up to 8 bars = 10.9-21.3 s.
- Detector: the shipped hybrid detector (keyhybrid.rs) in Rust, plus a SCRATCH copy of it (analyse_n, classify_scored: best score, second-best score, flatness; patch in key-bench/keyhybrid_scored_scratch.patch; scratch worktree, never in the code repo's main). Check against the shipped detector: on all 1,349 clips long enough for it without any change (7.6 s or longer) the scratch version gave the identical key as the untouched `keyhybrid::detect` (1349 of 1349).
- Ground truth: the key of the WHOLE song by the shipped detector, so every figure is "agrees with the song-level key" (there is no hand-labelled key; that detector is itself about 75 % exact against Traktor). Extra rates: same-or-relative (the highlight rule treats a relative major/minor as compatible) and compatible (same, relative, a fifth up or down).
- Variants for clips under 7.4 s (the shipped detector returns nothing under 7.4 s): v16 = repeat the clip until 7.6 s long then the shipped 16384 frame; v8 = repeat to 3.9 s and a frame of 8192 (the "lower minimum"); v4 = repeat to 2 s and a frame of 4096.
- Files in key-bench/: bench.csv (all clips and scores), key_analyse.py. The Rust test is in the patch.

## Results
Every clip showing its best guess (no thresholds), exact match with the song key: v16: 1 bar 33 %, 2 bars 34 %, 4 bars 39 %, 8 bars 53 %; compatible 73 / 73 / 75 / 80 %. Wrong and right answers have the same best score (about 0.86), so the best score cannot tell them apart: the floor does almost nothing (0.6 only removes 1 %, 0.8 removes 10-35 %, with no gain in correctness). What does tell them apart is the margin between the best and second best key.

At floor 0.60 and margin 0.02, v16 (shown keys only): 
| bars | NO key | exact | same/relative | compatible |
|---|---|---|---|---|
| 1 | 84 % | 48 % | 58 % | 89 % |
| 2 | 83 % | 49 % | 57 % | 89 % |
| 4 | 85 % | 64 % | 73 % | 91 % |
| 8 | 89 % | 93 % | 94 % | 98 % |
Margin 0.015: NO key 74 / 72 / 76 / 81 %, exact 44 / 44 / 58 / 85 %. Margin 0.03: NO key 96 / 95 / 96 / 97 %, exact 57 / 59 / 80 / 96 % (very few keys). Per tempo band (floor .6, margin .02; NO key / exact / same-or-relative): 90-110 BPM 8 bars 88 / 97 / 100; 125-140 BPM 89 / 91 / 91; 160-175 BPM 91 / 89 / 89; 4 bars 89 / 81 / 84, 86 / 56 / 60, 80 / 61 / 76. By clip length (margin .02): under 2 s exact 45 %, 2-4 s 49 %, 4-7.4 s 59 %, 7.4-12 s 70 %, 12 s or more 94 % (NO key 84-89 % throughout).
Fallback comparison at margin 0.02: repeat to the shipped frame (v16) vs lower minimum (v8, v4): 8 bars 93 / 94 / 96 % exact; 4 bars 64 / 67 / 75 %; 2 bars 49 / 45 / 57 %; 1 bar 48 / 39 / 49 %, all with the same NO-key share (82-90 %). The lower minimum is not clearly better under 4 bars, and under 4 bars no variant gets near 90 %.

## Recommendation
- Floor 0.60 (a safety net only), margin 0.02, minimum loop length 12 s of audio (about 6 bars at 120 BPM; so mostly 8-bar loops, and 4-bar loops at 90 BPM or slower do not qualify at 10.7 s: 4 bars at 80 BPM is 12 s). At that setting a shown key agrees with the song key about 94 % of the time, and the key is shown for about 11 % of the loops that long (88-89 % show "-").
- Fallback: none needed for these loops (12 s is above the shipped detector's 7.4 s limit, so no repeating and no new frame size); do not use repeat or a smaller frame to give 1-4 bar loops a key: under 8 s the best setting still gets only about half of its shown keys exactly right (57-64 % compatible-or-better 73-89 %).
- Trade-off: lower the margin to 0.015 and about 25 % of loops show a key but 15 % of those are wrong at 8 bars (85 % exact) and 40-55 % wrong at 1-4 bars; raise it to 0.03 and almost no key shows. A key that is only "compatible" (a fifth away or relative) is right 89-98 % of the time at 0.02, which is what the highlight needs; the exact key is wrong half the time for short loops.
- The point of a loop key is mixing, so a better source exists for most loops: a loop recorded from a deck's own sound (Lane `src_deck`) can inherit that song's known key (the key it was heard in, `keymatch::heard`) at no cost and with the song's accuracy; the detector would then be needed only for loops from the main mix or the Ext input. Not benched here; proposed for the key step.
