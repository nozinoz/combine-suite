# FX knob defaults (HV-059 part 1)

Sources, all from what Traktor shows and stores, none from its code:
- User's Traktor 3.11.1 settings: `reference/baseline/laptop/traktor-3.11.1/Traktor Settings.tsi`, entries `DEFAULT_PARAM_FX<id>` (line 115-170, five floats per effect) and `DEFAULT_BUTTON_FX<id>` (line 59-114, five 0/1 values per effect). The 4.0.0 settings file holds the same values. `<id>` is the effect id in `Audio.FX.Selection` (line 14), the same ids as `FxKind::id()`.
- Manual (`reference/manuals/Traktor-Pro-4-Manual-English.txt`): RST button resets all settings of the effect (line 2836); double-click on a knob resets that knob (line 2863); preference "Restore parameters when switching FX" returns parameters to their defaults when the effect is changed (line 7262; the user's file has it at 1, line 426 of the .tsi). The manual's Effect Reference (7652-8544) gives knob names and what they do, but no numbers.
- Status line 404 of the .tsi (`Status.Fx Dry/Wet Adjust` 0.5;0.5355;0.5;0.4478) is the user's current D/W per unit, not a default. All FX knobs, D/W and buttons are normalised 0..1 (buttons 0/1); the unit D/W has no separate default in the file.

## Open question: layout of the five stored values

The .tsi stores five floats per effect and does not say which is which. Two readings fit parts of the data and neither fits all of it:
- A: values 1-3 are knob 1-3 (Gater 0 / 0.70 / 0.498 gives NOISE 0, RATE at the middle step; Turntable FX and Reverse Grain match the estimated defaults).
- B: value 1 is D/W, 2-4 are knob 1-3 (Delay gives D/W 0.5 and a centred FILTER; Reverse Grain gets PITCH centred).
Buttons read as value 1 = button 1, value 2 = button 2, value 3 = button 3 (Phaser Pulse and Phaser Flux have 8PL and SPR on, Bouncer has X2 on) with value 0 unexplained.
Until one effect is checked in Traktor (select it, press RST, read the three knob positions and the D/W), the code defaults below stay the earlier estimates; only a check can say whether A or B is right. Suggested effects: Gater, Delay, Reverse Grain.

## Table

"Harvesta default" is `FxKind::info().defaults` (knob 1, 2, 3, normalised) and is what the tests in fx.rs lock; "Stored" columns are the raw .tsi values.

| Effect | Id | Knobs | Harvesta K1 | Harvesta K2 | Harvesta K3 | Stored PARAM (5 floats) | Stored BUTTON (5) |
|---|---|---|---|---|---|---|---|
| Delay | 13 | FILTER/FEEDB/RATE | 0 | 0.5 | 0.6429 | 0.501961;0.49975;0.5;0.5;0.5 | 0;0;0;0;0 |
| Reverb | 19 | HP/LP/SIZE | 0 | 1 | 0.5 | 0;0.501961;0.898039;0.498039;0.501961 | 0;0;0;0;0 |
| Flanger | 1 | SPRD/FEEDB/RATE | 0 | 0.5 | 0.5909 | 0;0.372549;0.498039;0.501961;0.501961 | 0;0;0;0;0 |
| Flanger Pulse | 2 | SHAPE/FEEDB/AMNT | 0.5 | 0.5 | 0.75 | 0.501961;0.501961;0.501961;0.505882;1 | 0;1;0;0;0 |
| Flanger Flux | 3 | FEEDB/PITCH/- | 0.5 | 0.5 | 0 | 0.498039;0.498039;1;0;1 | 0;1;0;0;0 |
| Gater | 17 | NOISE/SHAPE/RATE | 0 | 0.5 | 0.5 | 0;0.701961;0.498039;0.498039;0.501961 | 0;0;0;0;0 |
| Beatmasher 2 | 14 | GATE/ROT/LEN | 0.5 | 0 | 0.5833 | 0;0.490196;0.498039;0.501961;1 | 0;0;0;0;0 |
| Delay T3 | 29 | FILTER/FEEDB/RATE | 0.5 | 0.5 | 0.3571 | 0.698039;0.541176;0.498039;0.498039;0.501961 | 0;0;0;0;0 |
| Filter LFO | 7 | SHAPE/RES/RATE | 0 | 0.5 | 0.3182 | 0.498039;0.635294;0.501961;0.501961;0.498039 | 0;0;0;0;0 |
| Filter Pulse | 8 | SOFTEN/RES/AMT | 0.5 | 0.5 | 0.75 | 0;1;0.6;0.509804;1 | 0;0;0;0;0 |
| Filter | 9 | HP/RES/LP | 0 | 0.3 | 1 | 0;1;0.498039;0;1 | 0;0;0;0;0 |
| Filter:92 LFO | 10 | SHAPE/RES/RATE | 0 | 0.5 | 0.3182 | 0.501961;0.619608;0.745098;0.498039;0.505882 | 0;0;0;0;0 |
| Filter:92 Pulse | 11 | SOFTEN/RES/AMT | 0.5 | 0.5 | 0.75 | 0;1;0.501961;0.501961;1 | 0;0;0;0;0 |
| Filter:92 | 12 | HP/RES/LP | 0 | 0.3 | 1 | 0.501961;1;0.501961;0;1 | 0;0;0;0;0 |
| Phaser | 4 | SPRD/FEEDB/RATE | 0 | 0.5 | 0.6818 | 0.498039;0.341176;0;0.498039;1 | 0;0;0;0;0 |
| Phaser Pulse | 5 | SHAPE/FEEDB/AMNT | 0.5 | 0.5 | 0.75 | 0.501961;0.698039;0.501961;0.501961;1 | 0;1;1;0;0 |
| Phaser Flux | 6 | FEEDB/PITCH/- | 0.5 | 0.5 | 0 | 0.501961;0.498039;0.501961;0;1 | 0;1;1;0;0 |
| Reverse Grain | 15 | PITCH/GRAIN/SPEED | 1 | 0.5 | 1 | 1;0.498039;1;0.501961;1 | 0;1;0;0;0 |
| Turntable FX | 16 | AMNT/R.SPD/B.SPD | 0.5 | 0.5 | 0.5 | 0.501961;0.498039;0.498039;0.498039;1 | 0;0;0;0;0 |
| Iceverb | 18 | ICING/COLOR/SIZE | 0.5 | 0.5 | 0.5 | 0.501961;0.498039;0.752941;0.498039;0.501961 | 0;0;0;0;0 |
| Reverb T3 | 28 | LP/HP/SIZE | 0 | 1 | 0.5 | 0;0.498039;0.541176;0.498039;0.498039 | 0;0;0;0;0 |
| Ringmodulator | 25 | AM-RM/RAW/PITCH | 0.5 | 0 | 0.5 | 0;0.498039;0.498039;1;0.501961 | 0;0;0;0;0 |
| Digital LoFi | 24 | BIT/SMTH/SRTE | 0.5 | 0 | 0.5 | 0;0;0.498039;0;1 | 0;1;0;0;0 |
| Mulholland Drive | 26 | TONE/FEEDB/DRIVE | 0.5 | 0 | 0.5 | 0;0.501961;0.501961;0.498039;0 | 0;0;0;0;0 |
| Transpose Stretch | 27 | STRCH/GRNSZ/KEY | 0 | 0.5 | 0.5 | 0.501961;0.498039;1;0;1 | 0;0;0;0;0 |
| BeatSlicer | 31 | BUZZ/STYLE/PAT | 0 | 0.1 | 0.375 | 0;0;0;0;1 | 0;0;0;0;0 |
| Formant Filter | 32 | SHARP/TALK/- | 0.5 | 0.5 | 0 | 0;0.501961;0.498039;0.501961;1 | 0;0;0;0;0 |
| Peak Filter | 33 | PUMP/EDGE/FREQ | 0 | 0.5 | 0.5 | 0;0.498039;0;0;0.501961 | 0;0;0;0;0 |
| Tape Delay | 34 | FILT/FBK/SPEED | 0 | 0.5 | 0.3571 | 0;0.498039;0.501961;0.501961;0.498039 | 0;0;0;0;0 |
| Ramp Delay | 35 | FILTER/DURATION/RATE | 0.5 | 0.5 | 0.3571 | 0;0.505882;0.690196;0.501961;0.501961 | 0;0;0;0;0 |
| Auto Bouncer | 36 | TRANS/BEND/PATTERN | 0.5 | 0.5 | 0.1 | 0;0;0.501961;0.501961;1 | 0;0;0;0;0 |
| Bouncer | 37 | TRANS/FILTER/SPEED | 0.5 | 1 | 0.5 | 0;0.498039;1;0.501961;1 | 0;0;1;0;0 |

## Ranges and units

All knobs run 0..1 and are drawn bipolar (centre 0.5) where `FxInfo::bipolar` says so. Stepped knobs, from the Effect Reference: Delay/Delay T3/Tape Delay/Ramp Delay rate 7 steps (1/32 .. 1 bar family, `DELAY_RATES`, `T3_RATES`); Flanger/Phaser/Filter LFO rate 11 steps (`LFO_RATES`) or free 1/30 s .. 30 s with FR.R; Gater rate Off + 4 steps; Beatmasher length 6 steps; Bouncer speed 5 steps; Ring Modulator pitch up to 8371 Hz; Transpose Stretch key -60 .. +12 semitones. These are unchanged by this item.

## Manual facts per effect (HV-059 spare-time pass)

What the Effect Reference (manual lines 7652-8545) and the FX chapters state outright about controls, with the line range each entry sits at; wording is a summary, not the manual's. Bullets rather than a table so the `defaults_match_parity_table` test, which reads the table rows above, is not disturbed. "ok" = Harvesta already matches, locked by `panel_labels_match_manual`, `bipolar_knobs_follow_manual`, `filter_djm_is_one_knob` and `stated_ranges_show_as_units` in fx.rs. "changed" = this pass.

General
- RST resets every setting of the selected effect (2836, 838-840); the manual says it is not available for every effect, without naming which. Double-click on an effect knob resets that knob (2863). "Restore parameters when switching FX" returns parameters to defaults on an effect change (7263); the manual gives no default for the option. Single mode has a D/W knob, three parameter knobs and three buttons (810-840). ok.
- Stepped knobs list their values, equally spread over the knob; everything else is continuous. ok.

Per effect (knobs / buttons / stated range)
- Delay (7656-7694): FILTER open at full left, closes towards the right; FEEDB; RATE 7 steps 1/32, 1/16, 1/8, 3/16, 1/4, 3/8, 4/4 from min to max; FRZ and SPRD buttons; SPRD times L 1/32 .. 4/4 and R 1/32, 1/8, 3/16, 3/8, 3/8, 2/4, 4/4; group = RATE at medium feedback. ok.
- Reverb (7695-7712): HP open at full left, LP open at full right, SIZE small to vast, FRZ; group = SIZE. Reverb T3 (8232-8247): LP open at full left, HP open at full right (the other way round), SIZE, FRZ. ok.
- Flanger (7713-7745) / Phaser (8067-8101): SPRD from 0 to half a period, FEEDB, RATE 11 steps 1/16 .. 16 bars (min to max), UP, FR.R (continuous, 1/30 s at min to 30 s at max); Phaser has its own LFO RST push button, the Flanger's LFO RESET is in the Master panel; group = RATE with FR.R on. ok.
- Flanger Pulse (7746-7777) / Phaser Pulse (8102-8131): SHAPE, FEEDB, AMNT with two zones either side of centre; buttons FB- / SPR (Flanger) and 8PL / SPRD (Phaser); group = AMNT. ok.
- Flanger Flux (7778-7800) / Phaser Flux (8132-8155): FEEDB, PITCH neutral at centre; FB- / SPR and 8PL / SPR; group = PITCH. ok.
- Gater (7801-7830): NOISE, SHAPE, RATE 5 values Off, 1/4, 1/8, 1/16, 1/32 (min to max); MTE, STT (3/16 gating, takes RATE out of action); group = RATE. ok.
- Beatmasher 2 (7831-7860): GATE centre = plain buffer, left bypass, right gates; ROT in 1/8-note steps, continuous at minimum LEN; LEN; WRP, REV; group = LEN. Number of LEN steps not stated (code: 6, estimated).
- Delay T3 (7861-7904): FILTER open at centre (high-pass to the right, low-pass to the left); RATE 7 steps 4/4, 3/8, 1/4, 3/16, 1/8, 1/16, 1/32 from min to max (opposite to Delay); FRZ, FR.R (unquantised times); group = RATE at medium feedback. ok.
- Filter LFO (7905-7943) / Filter:92 LFO (8010-8041): D/RNG replaces D/W (bypassed at full left, then full effect with growing range); SHAPE triangle to saw; RES; RATE 11 steps as the Flanger; UP, FR.R, LFO RST; group = RATE with FR.R. ok.
- Filter Pulse (7944-7972) / Filter:92 Pulse (8042-8066): SOFTEN, RES, AMT neutral at centre; P.SN raises the peak threshold from 50 % to 80 %, P.MD enables the peak mode; group = AMT. ok.
- Filter (7973-8009) / Filter:92: HP bypassed at full left, LP bypassed at full right, RES, BRJ band reject, DJM one-knob mode: the LP knob becomes a bipolar LP/HP that passes everything at centre (7996-8003); group = the knob in DJ mode (8008). changed: in DJM the HP knob is hidden (`knob_label` returns ""), the LP/HP knob is drawn from its centre (`knob_bipolar`), and the Group amount knob is drawn from its centre (`group_bipolar`) with default 0.5 instead of 1.0 (`Snapshot::factory`), so a freshly loaded Group chain does not start on a heavy high-pass. The single-mode knob defaults in the table above are unchanged.
- Reverse Grain (8156-8182): ON samples, PITCH "0 to 100", normal at full right; GRAIN size; SPEED normal at full right; INV, FWD; group = GRAIN. changed: PITCH now shows 0..100 (was a percentage with a % sign).
- Turntable FX (8183-8212): BRK, AMNT, R.SPD, B.SPD, RCK, REW; B.SPD also sets wind-down / spin-up time and the rewind acceleration; group = ON acts as BRK, the knob as B.SPD. ok. The manual does not say whether BRK / RCK / REW are toggles or momentary; they stay toggles.
- Iceverb (8213-8231): ICING, COLOR, SIZE, FRZ (SIZE stays live while frozen); group = SIZE. ok.
- Ring Modulator (8248-8269): AM-RM, RAW, PITCH 100 Hz .. 8371 Hz; group = RAW and PITCH together. ok.
- Digital LoFi (8270-8293): BIT full depth to just above one bit, SMTH, SRTE no reduction to 100 Hz, SPREAD (button); group = SRTE and BIT together. ok.
- Mulholland Drive (8294-8323): TONE, FEEDB 0..100 % (the panel shows the percentage), DRIVE morphs between two overdrive units, FB-; group = DRIVE. ok.
- Transpose Stretch (8324-8361): STRCH (away from left it records 1 bar, 2 with ST.2, loops it and slows to a stop), GRNSZ 333 ms (left) .. 5 ms (right) only with GRN on, KEY centre neutral, +1 octave right, -5 octaves left; group = KEY. changed: GRNSZ shows its value in ms when GRN is on (`grain_ms`, which the DSP now also uses; the curve between the stated ends is Harvesta's exponential guess).
- BeatSlicer Buffer (8362-8389): BUZZ, STYLE (5 groups), PAT (patterns per group, 20 in all, the first of each group neutral), GO, 2 BAR; group = PAT. ok. (The text says both that ON samples 2 bars and that GO buffers 1 bar; the code follows the 2-bar wording, unverified.)
- Formant Filter (8390-8408): SHARP, TALK, TYP (off German, on English vowels); group = TALK. ok.
- Peak Filter (8409-8430): D/W also raises the peak frequency, PUMP (brickwall limit), EDGE, FREQ, KILL (notch); group = FREQ. ok.
- Tape Delay (8431-8460): FILT open at full left, FBK, SPEED, FRZ, ACCL; the group wording says the knob works like ACCL (odd; the code drives SPEED with ACCL on). SPEED values not stated (code reuses the 7 Delay T3 steps, estimated).
- Ramp Delay (8461-8500): FILTER bipolar (centre passes all), DURATION 7 steps 1/4, 2/4, 4/4, 2, 4, 8, 16 bars, RATE 7 steps 4/4 .. 1/32, FRZ, FB+ (feedback 90 %); group = RATE with a fixed 2-bar duration. ok.
- Auto Bouncer (8501-8523): TRANS and BEND neutral at centre, PATTERN 0-4, X2, ALT (alternative patterns 0-4); group = BEND. ok.
- Bouncer (8524-8545): TRANS neutral at centre, FILTER low-pass open at full right, SPEED, AUT (re-samples every 2 beats), X2; group = SPEED. ok. Number of SPEED steps not stated (code: 5, estimated).

Not stated by the manual (left as is)
- Which buttons are momentary beyond LFO RST; what RST does to D/W; the default of "Restore parameters when switching FX"; D/W curves; the knob curves of continuous ranges (cutoffs, GRNSZ, SRTE, B.SPD, the Reverse Grain PITCH ratio); step counts for Beatmasher LEN, Bouncer SPEED and Tape Delay SPEED; whether the Mulholland DRIVE centre is special (drawn bipolar today); the Group-mode defaults of the other effects.
