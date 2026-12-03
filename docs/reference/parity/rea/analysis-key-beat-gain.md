# Traktor Pro 4 analysis: key, beat and grid, auto-gain (S5, S6, S8)

A static read of Traktor Pro 4.exe (image base 0x140000000), covered by the NI blanket agreement, on 15 Nov 2026. A private copy of the Ghidra project was decompiled headless with -readOnly -noanalysis, and the constants were read from the PE file. The pseudo-code is in our own words.

Confidence: high = read from code or data; medium = inferred; low = a guess. Result: partial. (The main chat saved this from the agent's report.)

## 0 Where analysis lives (high)

- The main routine is ContentEntryTrackAnalyzer at 0x140825890 (source path string 0x1431b6500). It does no DSP itself.
- Job flags (param_6) choose what it redoes: BPM and grid, key, or gain.
  - bit 1 = no grid
  - bit 2 = no key
  - bits 3 and 4 = gain needed
  - 0x220 = forced
  - On a locked track (+0x674==1 or +0x2f8 bit 4), mask 0xffffb91f drops the grid bits. (medium)
- It posts a job, with a progress callback, `ContentEntryTrackAnalyzer::*(float)` at 0x140845db0.
- AnalyzeDialog (0x140abfad0) has overwrite switches for BPM, KEY and GAIN, plus BEAT_GRID, REPLACE_VALUES, PARALLEL_PROCESSING and a BPM-range menu.
- Settings:
  - Browser.BPMRange.Mode (0x143170478). Readers: 0x140ac46b0, 0x140ac6870, 0x140ad1290, 0x140c5ec00.
  - Browser.KeyNotation.Displayed, .Exported and .Exported.ByPass (0x143170490, 0x1431704b0, 0x143218258).
  - Browser.BPM.AutoGrid and Browser.BPM.AutomaticMarkers.

## 1 Key (HV-101)

**Found (high)**
- The key is stored as an integer from 0 to 23. 0x14082c3e0 checks `keyIndex1 > KeyConstant::highestMusicalKey`, and the NML field is MUSICAL_KEY VALUE.
- Four notations, in this order:
  - sharps (G#m B C#m)
  - flats (Abm B Dbm)
  - Camelot-style (1A 1B 12A)
  - Open Key (9m 9d 8m)
- Display notation and export notation are separate settings. Key Text ($KEYTEXT) uses the export notation.
- The deck shows "Precise" and "Quantized" resulting keys: the stored key plus the pitch shift, then rounded.
- importLegacyMusicalKeysForCollection converts older collections.

**Not found: the chroma DSP**
- A scan of the whole exe for the Krumhansl-Kessler and Temperley profiles, as float and double, found nothing.
- 2^(1/12) isn't stored as a constant either.
- So Traktor either has its own profiles, builds them at run time, or uses a model.
- Next step: follow the job from 0x140825890 (it calls 0x140846200, 0x140850fa0 and 0x14082fc80) to its worker. About 1 hour.

**Bench-off**
- Score Harvesta, Queen Mary and KeyFinder against the NML key index: exact, relative or fifth, or other.
- Copy Traktor's output side: index storage, the two notation settings, and the same four notations.

## 2 Beat, tempo and grid (HV-102)

**The detector**
- BeatDetector is held by a shared_ptr (vftable 0x143184800).
- It is created at 0x14066fce0, initialised at 44100 Hz by 0x140679e20, and reset at 0x14067fa70.

**Init constants** (the values are high confidence; their meaning is medium), with k = 1/fs:
- low-pass filters at 2π·140 Hz and 2π·300 Hz;
- envelope coefficients 1-30k, 1-40k, 1-0.9k and 1-2.4k;
- a decay of 0.997331;
- thresholds of 0.5 and 0.4;
- gaps of 60fs/800 (75 ms, the refractory gap) and 60fs/6400 (9.4 ms, the window);
- two 2048-entry history arrays.

Constant pool 0x143184b28 to 0x143184c0c: 0.006, 0.0015, 1.5e-5, 0.125, 0.3, 1/3, 0.6, 0.7, 0.96, 1.003, 1.01, 1.34, 1.5, 1.667, 5, 5.5, 8, 16.67, 62.83, 127, 8192, 32767.

**Tempo pick** (0x140676130, medium to high):
```
lag = best autocorrelation peak over the history
if lag < 60fs/200: lag *= 2                # above 200 BPM, halve the tempo
if 60fs/200 <= lag <= 60fs/4:
    bpm  = 60*fs/lag * 1.003
    conf = (peak/n) / (10*peak/x + 1), capped at 0.99 (0x3f7d70a4)
    keep the bpm with the highest conf
```

**Beat placement** (low): 0x140678fc0 places beats with a binary search over onset times. It falls back to the period fs·c unless conf is above the threshold, and decays a weight by 0.96 each step.

**Range** (medium): when the track holds no range, the orchestrator falls back to 110 to 220 (0x161a298c0). This is probably the octave tempos are folded into. Check it against the menu presets.

**Grid**
- Analysis writes one marker and a constant BPM, with no beat map.
- So drift detection (HV-102) is a Harvesta extra, not parity.
- How the downbeat is chosen wasn't traced.

**Bench-off**
- Traktor's detector is the same family as Harvesta's: a low-band onset function plus a lag search.
- The 9 tracks we miss out of 216 are more likely down to candidate folding than to the onset function: ×2 above 200 BPM, the 110 to 220 fold, and the 1.34, 1.5 and 1.667 ratios.
- Test: add the ×1.003 factor and the same fold, then rerun grid-sync-verify.
- Reference values for a new onset front end: 140 Hz, and a 75 ms refractory gap.

## 3 Auto-gain (S8)

**Found (high)**
- The NML LOUDNESS fields are PEAK_DB, PERCEIVED_DB and ANALYZED_DB. They're handled by the NmlSax wrappers at 0x14044f5de and 0x14044f660, and the dialog labels the analysis "Analyzed (Peak, Perceived)".
- The mixer uses one float per track, set by `MainCollection::setTrackAutoGain(key, float)` and stored at track +0x2ec.
- -1.0e8 (0x1431720d8) means "not analysed". While a track holds it, gain analysis is queued again.
- Settings: Mixer.Intern/Extern.Autogain, Headroom.Value, Headroom.ApplyOnChannelMeters, RemixDeck AutoGainLoadingSamples, and the Restore AutoGain menu item.

**Not traced:** the loudness measurement's weighting, window and target. Keep the model in reference/parity/autogain for now.

**Bench-off:** compare ANALYZED_DB with Harvesta's value, per track. It passes if the median error is within 0.5 dB; report the 95th percentile too.

## Open

1. The key worker: follow the job from 0x140825890.
2. The onset rule: read 0x14067a060 onwards. The 204 functions in 0x140676000 to 0x140684000 are already decompiled in the main chat's scratchpad, gout\q5.txt.
3. The loudness DSP: find whatever writes +0x2ec, or ANALYZED_DB.

## 4 Key Text written to file tags: which notation (HV-077, read 2026-11-16, NI blanket)

**Answer: Key Text in Written to File Tags follows `Browser.KeyNotation.Exported`; it is not fixed.** (high)

- `Browser.KeyNotation.Exported` (0x1431704b0) is read into global 0x161cf8894 by the settings applier 0x140514590 (write at 0x140515ece). `Browser.KeyNotation.Displayed` goes to the separate global 0x161cf8898 (browser display).
- The tag writer class is `EntryTrackTagWriter` (vftable 0x1431b8580). Its key-text getter is 0x140858d10 (slot at 0x1431b86a8) and its "has value" check is 0x140859190 (slot 0x1431b86a0). Both read 0x161cf8894, never the Displayed global.
- Pseudo-code (my words):
```
keyText(entry):
    if entry.keyIndex >= 0 and exportedNotation != 5:
        return keyName(entry.keyIndex, exportedNotation)      // 0x14083f490 -> 0x140d7e2f0
    if entry.rawKeyText exists (+0x630):  return entry.rawKeyText   // the text that was in the file tag
    return ""
hasKeyText(entry) = (keyIndex >= 0 and exported != 5) or rawKeyText exists
```
- Exported value **5 = "Key Text"** (menu label "Key Text", 0x1619b0210, built in 0x140c73420): write back the original key text unchanged (bypass). The setting `Browser.KeyNotation.Exported.ByPass` (0x143218258) exists beside it (registered 0x140c0dad7; not read further).
- `keyName` = 0x140d7e2f0(index 0..23, notation): notation 0 -> table 0x1619b7b70, 1 -> 0x1619b7e70, 3 -> 0x1619b8170, 2 -> 0x1619b8470 (24 strings of 0x20 bytes; 12 majors then 12 minors). Anything else gives "None".
- Table contents (read from the file): 0 = sharps (C C# D D# E ... Cm), 1 = flats (C Db D Eb ... Cm), 2 = Open Key (1d 8d 3d ...), 3 = Camelot-style (8B 3B ...). Menu ids in the Preferences list (0x140c73170): 0 "Musical (all sharps)" (0x14321e5c0), 1 "Musical", 2 "Open Key"; the Exported list adds 5 "Key Text". Camelot (3) is a table but has no menu entry in this list (not traced further).
- Browser display (`Displayed`) uses 0x14083f460 with the same formatter. Keys outside 0..23 print "None".
- For Harvesta: Key Text export = formatter(exportNotation, keyIndex); if the export option is "Key Text" keep the file's original text. Default value of `Exported` was not read (registered in 0x140c04fe0, 0x140c06e82).

## 5 Tempo candidates and beat phase (HV-012, read 2026-11-16, NI blanket)

**Correction first (high).** The BeatDetector in section 2 (0x140676130 tempo pick, x1.003, the 1.34/1.5/1.667 pool, 0.96 decay, 0x140678fc0 phase) is the real-time tracker inside the per-deck TimeStretchingModule (created by 0x14066fce0; its phase is read by 0x1405fac90 for live beat position). It is not on the library-analysis path, so adding x1.003 or its fold to Harvesta could not fix these tracks. Library analysis is the `ni::mir` code in 0x140ef.... to 0x140f2....: `ContentEntryTrackAnalyzer` 0x140825890 -> `ni::mir::analyse` driver 0x140597a30 (transients, loudness, key) -> BPM job 0x140833bc0 -> 0x140827770 (range and call) -> 0x140f04b00 / 0x140f04c40 (tempo and first beat). I did not find a call from the analyzer chain into the BeatDetector (medium-high).

### 5.1 Pipeline (high for the structure)

```
analyse()  0x140597a30  -> vector<Transient>, each 16 bytes: double time(s), float w1, float w2 (bass)
BPM job    0x140833bc0  (needs transients, else "Cannot execute BPM-detection due to missing transients")
  range  = track range (+0x2c8, +0x2cc) if both > 0, else global range (0x161a298c0/c4)       0x140827770
  (bpm, firstBeat) = detect(range, transients, duration, hasLoop = (+0x508 != -1))             0x140f04b00 -> 0x140f04c40
  if range is exactly preset 9 (110..220)  [flag from 0x140826051 / 0x140826060, ecx = 9]:     param_9 of 0x140833bc0
      bpm       = classifier(bpm, ...)          0x140f1a160 -> 0x140f18d70   (may HALVE the tempo)
      firstBeat = barShift(bpm, firstBeat)      0x140f09d90 -> 0x140f09de0   (whole beats only)
  write one "AutoGrid" cue (type 4) at firstBeat * 1000 ms, constant bpm
```

### 5.2 Transients (medium to low; the front end is not fully decoded)
- Block FFT, fast log2 of the magnitude (polynomial 0x15ff40b58, 0x15ff40b4c, 0x143ff371c), an 80-band flux (0x140f10ae0 calls 0x140f25650 with 0x50), frame hop constant 0x15ff40b44, plus one extra curve = sum of the three lowest bins (bin1 + bin0 + bin2, array +0x1d8).
- 0x140f0b3c0 peak-picks the flux: the centre frame must exceed 2 earlier and 3 later frames (+0x200..+0x214); time = (frame - k) * 0x15ff40b44; w1 = the flux value. 0x140f0d170 then snaps to the local flux maximum (0x2b-frame blocks, 0x158 frames).
- 0x140f087a0 finalises: w1 /= max w1 (+0x2c), so w1 is 0..1. w2 (bass) = sum over +-68 frames of sign(k) * bassCurve[t+k], clipped at 0 (an antisymmetric step: "bass energy rose after this point").
- There is no 75 ms refractory gap and no 140 Hz low-pass in this path. Those belong to the live BeatDetector.

### 5.3 Tempo detector, exact (0x140f04c40; high for the logic, medium for what the constants mean)

```
detect(lo, hi, T[], dur, loopFlag):
  if dur <= 0.005: return (0, 0)
  if n(T) < 4 or dur < 20 s or loopFlag == 1:                // short sample or loop
        x = 60/dur ; fold by x2 or x0.5 into [lo, hi] ; return (x, 0)
  windows: length 8.0 s (0x143184be0), overlap 0.75 (state +0xc = 0x3f400000) -> hop 2 s
        count = floor((lastT - 8) / (1 - 0.75) + 1)            // about 4x too many; the extra windows are empty
  carry = 0                                                    // previous window tempo, kept between windows
  for each window k (start = 2k s):
        P = transients in (start, start + 8] as (round((t - start) * 44100) samples, w1)
        if |P| < 2: tempo_k = 0 ; carry = 0                    // flag byte +8 stays 0
        else        tempo_k = windowTempo(P, carry) ; carry = tempo_k
  overall = most populated cluster of tempo_k                  0x140f02fb0
            (seed * 0.98 < t < seed * 1.02, count windows, mean of members, the first maximum wins)
  if overall > 0:
        x = overall ; while x * 0.5 >= lo: x *= 0.5            // lowest octave >= lo (below 2 lo)
        for c in x, 2x, 4x ... while c <= hi (do-while: x itself is always tried):
              err(c) = | modeBarSum(T, c, minW = 0.2, weighted) - 2.7 |        0x140f07740
        best = argmin err                                      // first on ties
        (bpm, firstBeat) = refine(T, best, halfWidth = 1.0)    0x140f0c510
  return (bpm, firstBeat)
```

`modeBarSum(T, c)` (0x140f07740, high): cut the track into bars of 240/c seconds (four beats), sum the w1 of transients with w1 >= 0.2 in each bar (or 1 each when the flag is 0), build a 256-bin histogram of the per-bar sums with a triangular kernel (1 - |d|/33, d = -32..32), and return the bar sum at the histogram peak. Target 2.7 (0x15ff40b80). So the octave test is "the modal weighted transient count per four-beat bar is closest to 2.7".

**It only matters when hi >= 2 lo.** Presets 0 to 8 have hi/lo = 1.98 and preset 9 has 2.0, so normally there is exactly one candidate and the range alone fixes the octave (x in [lo, 2 lo)). The scoring decides only for custom or per-track ranges with hi >= 2 lo (the out-of-table fallback range is 40..300).

`windowTempo(P, carry)` (0x140f02af0 -> 0x140f04270 -> 0x140f037f0 -> 0x140f03380; high for the flow, medium for the numbers):
```
1. lags: for each transient i, for j = i+1 .. i+4 (four followers):  d = pos[j] - pos[i]
        keep if 11001 <= d < 55000 samples          (0.2494 .. 1.2472 s = 240.5 .. 48.1 BPM)
        against every existing cluster seed c:  if 0.987486*d < c < 1.012514*d: votes[c] += 1 (every match counts)
        no match: new cluster (seed = d, votes 1). Seeds are never averaged.
   Saved anchors: s0 = pos[0] + 1, s1 = pos[1] + 1.
2. if carry != 0: append lag = int(2646000/carry), then int(lag*0.5), then 2*lag,
        each with votes = max(votes). The window is seeded by the previous one (hysteresis).
3. for each cluster with votes >= 0.5 * max(votes), in creation order  (lag <= 117600, lag != 0):
        slots k = 0..3 (slot 4 only if carry != 0, start = 1):
              gridFit(start = {s0, s0, s1, s1}[k], lag) -> tempoEst_k, coverage_k, weightSum_k
        first qualifying cluster: out = tempoEst[argmax coverage] ; bestW = max weightSum ; bestC = max coverage
        later clusters:  if maxW > bestW:  out = tempoEst[argmax weightSum] ; bestW = maxW
                         if maxC > 90 and maxC > bestC and tempoEst[argmax coverage] < out:
                               out = that tempo ; bestC = maxC            (the lower tempo wins)
4. fold out into [lo, hi]: x2 while out < lo (stops when out >= lo);
   or x0.5 while out > hi (stops as soon as out <= hi, with no lo check).
```
`gridFit(start, lag)` (0x140f03380, medium): the window is 352800 samples (8 s). With b = 2646000/lag: if b*0.5 > 260 then lag *= 2; else if b < 140 then lag = floor(lag/2). So any tempo below 140 BPM is tested on a grid at twice the tempo. Walk g = start + lag, then +lag again: look for the transient nearest to g within +-(0.051 * lag) (0x143174e70); a match moves the grid onto it (the next step starts from that transient); with no match the expected g is kept. weightSum = sum of w1 of matched transients; coverage = 100 * hits / gridPoints (0x143174320 = 100); tempoEst = 2646000 / mean(interval between grid points).

### 5.4 Fine tempo and phase (0x140f0c510, high)
```
refine(T, c, halfWidth = 1.0):
   levels = int(log10(1.0)) + 4 = 4 ; step starts at halfWidth * 0.1 ; range [c - 1, c + 1]
   each level: n = round(width / step) = 20 tempi ; for tempo t in the range:
        P = 60/t ; fold every transient time mod P into a circular histogram
            (128 bins at level 1, doubling each level, 1024 at the end), adding w1 * kernel
            kernel: 1.0 at the bin, 1 - 0.2|k| around it (0.2, 0.4, 0.6, 0.8, 1, 0.8, 0.6, 0.4, 0.2)    0x140f0cce0
        score(t) = variance of the histogram = sum((mean - h)^2) / N
     best tempo -> new range best +- step ; step *= 0.1 ; the best histogram is added into a 1024-bin master histogram
   result tempo = the last range's upper edge (best + 0.0001)
   peak   = argmax of the master histogram -> phase0 = peak / 1024 * 60 / midTempo
   first  = barPhase(T, tempo, phase0)
```
`barPhase` 0x140f067e0, default branch (no hint beats), high:
```
t0 = centroid(T, tempo, phase0)             0x140f0d530: p = fmod(t, Y)/Y - phase0/Y wrapped to -0.5..0.5, Y = 60/bpm;
                                            weight (1 - min(1, |p| * 64))^2 over ALL transients; t0 = phase0 + weighted mean offset
b[i] = w2 of transient i, kept only if it is a local maximum of w2 (greater than both neighbours)
env  = decaying envelope: env = env_prev * exp(dt * -0.02) (0x143179488); b[i] = max(0, b[i] - env); env = max(b[i] raw, env)
keep only the transients that equal the global maximum of b (the rest become 0)
for i in 0..3:  cand = t0 + i*Y ; score_i = sum_k b_k * max(0, 1 - |d_k|/Y)^2,
                d_k = fmod(t_k, 4Y) - cand, wrapped into (-2Y, 2Y]
first = cand of argmax score ; while first < 0: first += 4Y
return centroid(T, tempo, first)            // the same 0x140f0d530 refinement again
```
**The phase inside a beat comes only from t0**: the peak of the w1-weighted, triangle-smoothed fold histogram, then a +-1/64-beat centroid. The bass step w2 only chooses which of the four beats of a bar becomes the first marker. All four candidates are multiples of Y from t0, so an offbeat t0 gives an offbeat grid.

Hint branch (a non-empty beat-hint vector): phase = mean of hint offsets, scored over 128 bins; not used by library analysis (hints are empty).

### 5.5 Range and the default (0x140c28210, 0x140c281e0, 0x140f10300; high)
`Browser.BPMRange.Mode` (0x143170478) is an index into a table of 10 presets built at 0x14049e960 (objects at 0x161d0e8f0, stride 0x28, lo then hi as float):

| mode | 0 | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 |
|---|---|---|---|---|---|---|---|---|---|---|
| lo..hi | 48..95 | 58..115 | 68..135 | 78..155 | 88..175 | 98..195 | 108..215 | 118..235 | 128..255 | 110..220 |

(mode n in 0..8 = 48+10n .. 95+20n.) An index above 9 returns 40..300 (0x1431720a0, 0x1431720a4).
- **The default is 9 (110..220).** The setting is registered at 0x140c06dbc with default value 9 (`mov edx, 9` at 0x140c06daa), and the static range at 0x161a298c0/c4 is 110.0 / 220.0.
- The settings applier 0x140515dd7 reads the mode and calls 0x140f10300(lo, hi), which writes 0x161a298c0/c4. Per track, +0x2c8 / +0x2cc hold lo and hi; the browser action at 0x140a5a228..0x140a5a273 copies the preset lo/hi into the selected tracks (change ids 0x30 and 0x31). Analysis uses the track range when both are above 0, else the global one.
- Presets 0..8 give one octave candidate, so the tempo is the detected tempo folded into [lo, 2 lo). Mode 9 also switches on the classifier (5.6).

### 5.6 Octave classifier in the default range (medium for the role, low for the internals)
Only when the effective range is exactly mode 9 (110..220) is 0x140833bc0 param_9 true; then module A runs (0x140f17200, 0x80 bytes; seed 0x140f1a160, model 0x140f18d70). A gets the transient tempo and first beat plus two float vectors from `analyse` (activation curves at 86.13 frames/s, 0x15ff40bc8), builds a feature vector, normalises it with stored mean and std (0x161d49378, 0x161d49390), and evaluates an RBF sum `sum_i alpha_i * exp(-gamma * d_i)` (alpha 0x161d493a8, support vectors 0x161d493d0 stride 0x58, count at 0x161d493b0, gamma 0x161d493c8, bias 0x161d493c0). Decision: `flag = (score - bias) > 0`. **If flag == 0 the tempo is multiplied by 0.5**; flag -1 (feature length mismatch) leaves it. So in the default range the stored tempo can fall below 110 (a 124 BPM detection becomes 62). The model arrays are filled by static initialisers (0x143043ec0..0x143044440, rdata 0x15ff9f4f8, 0x15ff40a78) and were not extracted.
Module B (0x140efe2a0 -> 0x140f09de0) then moves the first beat by whole beats: `first = fmod(first + argmax_phase * step / bpm, 240 / bpm)` (the bar position comes from a beat-synchronous feature, 0x140f051a0).

### 5.7 What this says about the four failing tracks
1. **124 vs 62.** Either the Traktor install is not on mode 9 (modes 0 to 4 fold 124 down to 62 by the range alone), or it is on 9 and the classifier halved it. Check Browser.BPMRange.Mode in the user's settings and the track's range fields (+0x2c8 / +0x2cc) before copying anything. On mode 9 the rule needs the classifier model (5.6) or a Harvesta approximation.
2. **166.667 vs 125 (4:3).** No ratio table exists on the library path. The pick comes from step 3 of `windowTempo`: grids are scored on matched w1 weight, tempos under 140 are tested at 2x (125 is judged as 250), the lowest tempo with coverage above 90 wins, and each window is seeded with the previous window's tempo at x1, x0.5 and x2 lag. Dotted-eighth lags (0.36 s at 125 BPM) are ordinary clusters.
3. **Half-beat phase (223 to 241 ms).** The phase is the peak of the w1-weighted fold histogram (all transients, no band split, 4-level tempo search to 0.0001 BPM), then a +-1/64-beat centroid. The only bass step chooses the beat within a bar, so it cannot move the grid by half a beat. To match: use normalised flux-peak weights as w1, the 0.2-per-bin triangle on a 1024-bin fold, the variance score across tempo, and take the histogram argmax as the phase. Do not pick the phase from the low band alone.

### 5.8 Confidence and open items
- High: pipeline and call chain; 8 s windows with 2 s hop; lag range 11001..54999 samples; cluster tolerances 1.25 % and 2 %; vote threshold 0.5; the 140 / 260 grid rules; the coverage > 90 rule; the 4-level refinement (steps 0.1, 0.01, 0.001, 0.0001); the 4-position bar choice; the preset table and default 9.
- Medium: slot start anchors (s0, s0, s1, s1; the duplicates may differ for other callers), the exact roles of weightSum and coverage, the transient front end.
- Low: classifier internals and feature definition (0x140f18430, 0x140f18d70, helpers 0x140f11990 to 0x140f15f50); the flux front end constants.
- Next: (a) read 0x140f18430 and 0x140f18d70 to name the classifier features; (b) dump the model arrays (0x161d493d0 stride 0x58, count 0x161d493b0, means and stds) and port the RBF sum; (c) replay the four tracks through a Python port of 5.3 and 5.4 using Harvesta's own transient list.

## 6 Tempo halving classifier and windowed candidates (HV-012, part 2, read 2026-11-16, NI blanket)

Static read of the same image (base 0x140000000), private project copy, headless, read-only. Constants and tables were read from the PE file. The model tables are in `tempo-rbf-model.csv` (same folder, 3737 rows). The pseudo-code is in our own words.

### 6.1 What the classifier is (high)
Module A is a dlib `normalized_function<decision_function<radial_basis_kernel<matrix<double,11,1>>>>` (type names are in the RTTI of the static initialiser 0x143044270) behind a small feature extractor. It answers one question: is the detected tempo right (flag 1) or should it be halved (flag 0)? Entry points: constructor 0x140f17200 (copies the two 16-float vectors and the 16x11 matrix), input setter 0x140f1a160, bar-matrix builder 0x140f18430, classifier 0x140f18d70. Object fields (qword index): [0] W data, [1]=16, [2]=11; [3] v1 (16 floats); [5] v2 (16 floats); [7],[8] activation A; [9],[10] activation B; [0xb] bar matrix data, [0xc] bars NB, [0xd] rows = 32; +0x70 tempo in, +0x74 tempo out, +0x78 flag.

### 6.2 Feature pipeline, in order (high for 6.2.2 to 6.2.6, low for 6.2.1)
**6.2.1 Inputs A and B (NOT decoded).** `0x140f1a160(self, A, B, tempo, firstBeatSec)` is given two equal-length float vectors at 86.1328125 frames/s (= 22050/256). They are the two `std::vector<float>&` outputs of `ni::mir::analyse`, produced by the object created at 0x140f16f30 (ctor 0x140f16f70, 0x1390 bytes), fed by 0x140f1e050 with 80-wide frames (0x50 floats per frame) and finished by 0x140f1a4d0 (needs at least 5 frames) -> 0x140f1d960 and 0x140f1b940 (about 1000 lines of decompile each, many Eigen helpers 0x140f15xxx to 0x140f1fxxx, constants 0x15ff40c50 to 0x15ff40e40). I did not read that stage, so how A and B are computed from the audio is still open. Everything after it is exact. If Harvesta cannot reproduce A and B, it cannot reproduce this classifier exactly.

**6.2.2 Crop (0x140f1a160).** `start = roundf(firstBeatSec * 86.1328125)`; copy A[start..] and B[start..] (same length required, else nothing runs). tempo is stored at +0x70 and +0x74 first. If the cropped length gives fewer than 2 bar columns, the classifier does not run and the tempo stays as given.

**6.2.3 Bar matrix (0x140f18430).**
```
period = 60 / tempo                       (seconds per beat; 60.0 at 0x14317c228)
F      = round(period * 344.53125)        (frames per 4-beat bar; 344.53125 = 4 * 86.1328125, at 0x15ff9fe44)
NB     = floor(len(A) / F)                (bars; float divide then truncate)
M      = zeros(32 rows x NB cols), row-major, M[r][b] at index NB*r + b
for X in (A, B):                          (A fills rows 0..15, B fills rows 16..31)
    peaks = peakPick(X, thr = 0.35 (0x143313f44), w = 3)
    for each peak (value v, position p in frames):
        if p != 0 and p != len-1:                     # parabolic refinement
            a = X[p-1]; b0 = X[p]; c = X[p+1]
            d = a - 2*b0 + c
            if |d| > 1e-6 (0x14317938c): p += ((a - c) * 0.5) / d
        s   = roundf(p * (0.04643990844 / period))     # 0.0464399 = 16/344.53125 (0x15ff9f538): sixteenth-note slot, 16 per bar
        bar = floor(float(s) * 0.0625)                 # 0x1431793a4
        row = s - 16*bar
        if bar < NB: M[row (+16 for B)][bar] = v       # later peaks overwrite earlier ones
```
`peakPick(x, thr, w)` (0x140f14160): index i is a peak when x[i] equals the maximum of x[i-w .. i+w] (window clipped at both ends), x[i] != x[i-1] (on a plateau only the first sample qualifies; i = 0 is allowed), and `x[i] > sum(window) / (5.0 * w) + thr` (5.0 at 0x143184bd0, so the divisor is 15 for w = 3, also at clipped edges). Output: pairs (value, index as float), ascending.

**6.2.4 Per-block features (0x140f18d70 + 0x140f1f610).** Blocks are non-overlapping pairs of bars: `N = floor(NB * 0.5)`, block b uses columns 2b and 2b+1 of M. Build a 32 x 2 patch P (index 2*row + col):
- column 0 = [ A of bar 2b (16 rows) ; A of bar 2b+1 (16 rows) ]  (M rows 0..15)
- column 1 = [ B of bar 2b ; B of bar 2b+1 ]                      (M rows 16..31)
(the four calls to 0x140f00600 copy M[0..15][2b] to P[0..15][0], M[0..15][2b+1] to P[16..31][0], M[16..31][2b] to P[0..15][1], M[16..31][2b+1] to P[16..31][1].)

Eight templates T_k (32 x 2 floats) are built by code at 0x140f1e550 (CSV rows `template_ones_*`): zeros, set the listed cells to 1.0, then subtract the template's own mean (sum / 64). Cells (row, col):
```
T0: (0,0) (4,1) (8,0) (12,1)
T1: (0,0) (8,1) (16,0) (24,1)
T2: (0,0) (4,0) (4,1) (8,0) (12,0) (12,1)
T3: (0,0) (8,0) (8,1) (16,0) (24,0) (24,1)
T4: (0,0) (4,1) (10,0) (12,1)
T5: (0,0) (8,1) (20,0) (24,1)
T6: (0,0) (4,1) (6,0) (12,1)
T7: (0,0) (8,1) (12,0) (24,1)
```
Feature k of block b = max over circular row shifts s = 0..31 of `sum over i = 0..31, j = 0..1 of T_k[i][j] * P[(i+s) mod 32][j]` (the patch is doubled to 64 rows and a 32-row window slides; strict > keeps the first maximum). So F is an 8 x N matrix.

**6.2.5 Statistics.** For each k: `m_k = sum_b F[k][b] / N`; `sd_k = sqrt( sum_b (F[k][b] - m_k)^2 / (N - 1) )`. Vector x (16 floats) = [ m_0..m_7, sd_0..sd_7 ] (mean then std: medium, from the two append helpers 0x140f11990 and 0x140f12050). N must be at least 2.

**6.2.6 Standardise, project, normalise, score.**
```
x[i]  = (x[i] - v1[i]) / v2[i]                 i = 0..15      v1, v2 in the CSV (0x161d49440, 0x161d492b8)
y[j]  = sum_i W[j][i] * x[i]                   j = 0..10      W = 11 rows of 16 floats (176 floats, 0x161d49328)
y[j]  = (y[j] - mean[j]) / std[j]                              11 floats each (0x161d49378, 0x161d49390)
convert y to double
f     = sum_{i=0..288} alpha[i] * exp(-gamma * sum_j (y[j] - sv[i][j])^2)  -  b
flag  = (f > 0)      stored at +0x78 (1 = keep, 0 = halve); if len(y) != 11 flag = -1 and the tempo is kept
tempoOut = tempo * 0.5 if flag == 0 else tempo         (0.5 at 0x143172040; stored at +0x74)
```
Model: radial basis kernel, **gamma = 2.0** (double at 0x143179410), **b = 0.146206** (double at 0x15ff9f598), 289 support vectors of 11 doubles (stride 0x58, base 0x161d493d0), 289 alphas (double, 0x161d493a8; 144 positive, 145 negative, range -1 to 1, 117 at exactly 1.0), sum of alphas 5e-12 (the SVM equality constraint: a strong check that the tables were read correctly). Self-check: f at the 289 support vectors has the same sign as their alpha in 227 of 289 cases (bounded SVs sit inside the margin), so alphas and SVs are aligned. SV values lie in 0..1. No confidence gating: the decision is a plain sign test. W, v1, v2, mean, std are float32; SVs and alphas are double.

### 6.3 Where the halving is applied (medium-high)
Only range mode 9 (110..220) calls module A (5.1, 5.6). Flag and tempo come back in +0x78 / +0x74; flag 0 gives tempo/2 (124 becomes 62), flag 1 or -1 leaves it. There is no doubling and no other threshold in 0x140f18d70. The classifier sees the tempo after the detector folded it into 110..220 (5.3), so 124 is halved only when f <= 0.

### 6.4 Windowed tempo candidates (unchanged from 5.3; not re-read in this pass)
Section 5.3 is the exact rule (8 s windows, 2 s hop, carry-seeded cluster vote with 1.25 % tolerance and the 0.5 vote ratio, `gridFit` with the 5.1 % snap and the double-speed test below 140 BPM, the coverage > 90 lowest-tempo rule, window clusters at +-2 %, fold into the range). Nothing in this pass changes it.

### 6.5 Transient front end (task 5; structure high, marked items medium)
Object ctor 0x140efef30 (0x19e8 bytes), per-sample feed 0x140f0b7c0, per 32-sample step 0x140f10ae0, block peak pick 0x140f0b3c0, snap 0x140f0d170, finalise 0x140f087a0.
```
input    stereo float -> mono m = (L + R) * 0.5   (0x140597a30, 0x143172040)
         resampled to 22050.0 Hz (target 0x143179480, resampler 0x141ea4e80 / 0x141ea1720; filter not decoded: low)
window   512 floats: w[i] = 0.5 * (0.5 - 0.5*cos(i * 2pi / (512-1)))   (cosf, 2pi = 0x1431a6b78; extra 0.5 from 0x14320f160): Hann times 0.5
hop      one analysis per 32 new samples (ring of 512 = 480 old + 32 new) = 32/22050 = 1.4512 ms: a "fine" frame
FFT      512-point real FFT (0x141e60900 given 0x200, flag 8 = unscaled: medium), re/im then mag[k] = sqrt(re^2 + im^2), k = 0..255 (bin 43.066 Hz)
         mag *= 2.0 (0x14317edc0)
log      logmag = log10(1 + mag) approximated:  t = mag + 1.0 ; e = (bits(t) >> 23 & 0xff) ; f = float(bits(t) with exponent set to 127) - 1.0
         y = (0.40526167 - 0.10423073 * f) * f + (e - 127) * 0.30103       (0x15ff40b58, 0x15ff40b4c, 0x143ff371c)
bands    no band groups: the 80 lowest bins k = 0..79 (0 to 3.4 kHz), each on its own (argument 0x50 to 0x140f25650)
bass     bassCurve[fine frame] = logmag[1] + logmag[0] + logmag[2]           (vector at +0x1d8, used for w2 in 5.2)
fine     fine[f]  = sum_{k<80} max(0, logmag_f[k] - logmag_{f-1}[k])         half-wave rectified, no band weights
coarse   every 8th fine frame (256 samples = 11.61 ms = 0x15ff40b44 = 0.01160998 s):
            c_raw = sum_{k<80} max(0, logmag[k] - logmag_8_fine_frames_earlier[k])
            coarse[n % 43] = (c_raw + previous c_raw) * 0.5 ; blockSum += coarse
block    every 344 fine frames (0x158) = 43 coarse frames (0x2b):
            coarse[i] = max(0, coarse[i] - 1.25 * blockSum / 43)             (-1.25 at 0x15ff40c08)
peak     7-value shift register of thresholded coarse values (it carries across blocks, starts at 0). Centre c has 3 older and 3 newer values.
         Transient when c is strictly greater than all six (+-3 coarse frames = +-34.8 ms). No refractory gap. No separate level threshold.
         nc  = 43*b + i - 4              global coarse index of the centre (i = loop index inside the block, b = block number)
         x1, x2, x3 = the coarse values at nc-1, nc-2, nc-3
         d = x1 - x2 ; r = max(0, c - x1) ; m = max(d, r) ; u = (r < d) ? 1 : 0 ; if (m < x2 - x3) u = 2        (decompile reading: medium)
         time0 = (nc - 1 - u) * 0.01160998 (double) ; weight = c ; global max of the weights tracked at +0x2c
snap     0x140f0d170 refines time0 with the block's fine flux:
         idx = round_half_away(time0 * 86.1328125) ; slot = idx % 43 ; centre = slot * 8
         search fine[max(0, centre - 12) .. min(343, centre + 12)) for the first strict maximum (running max starts at 0; 12.0 at 0x14317e108); no maximum > 0: argmax = centre
         time = (argmax - centre - 3) * 32 * (1/22050) + idx * 0.01160998 ; clamp at 0       (1/22050 = 0x143ff34b0)
         Quirk: the fine array is the CURRENT block's, so transients whose centre belongs to the previous block (i < 4) are snapped against the wrong 344 values. Reproduce as is.
output   (time, w1) 16 bytes each; w1 divided by the global maximum (5.2)
```
Constants for DEV2: analysis rate 22050 Hz mono; FFT 512, Hann x0.5; fine hop 32 samples, coarse hop 256 samples (0.0116099773 s); 80 individual bins 0..79; log10 by the polynomial above; onset = sum of positive log-magnitude differences against 8 fine frames earlier, averaged with the previous such value; threshold 1.25 x the 43-frame block mean; peak = strict maximum over +-3 coarse frames; no refractory gap; the time shifts -4 (centre), -1, -u, then a fine-frame snap of +-12 fine frames with offset -3.

### 6.6 Beat phase constants confirmed (5.4; high)
0x140f0c510, 0x140f0cce0, 0x140f0d530 read again. levels = int(log10f(halfWidth)) + 4 = 4 for halfWidth 1.0; step starts at halfWidth * 0.1 (0x1431793ac); each level n = round(width/step) = 20 and evaluates tempi `lower + k*width/n` for k = 1..n+1 (21 tempi; the first strict improvement wins); next range = best +- step, step *= 0.1; histogram bins 128 at level 1, doubling per level; each level histogram is added into a 1024-bin master by `master[i] += level[i >> shift]`. Fold kernel (added as `w1 * tap` to bins -4..+4 of floor(fmod(t, P) / P * bins), P = 60/tempo): 0.2, 0.4, 0.6, 0.8, 1.0, 0.8, 0.6, 0.4, 0.2 (0x143ff374c, 0x15ff40b54, 0x143184b48, 0x1431d3950, then 1 - |d| * 0.2 with 0x14317203c). Score = variance = sum((mean - h)^2) / bins. Centroid: p = fmod(t, P)/P - phase/P wrapped to [-0.5, 0.5); weight (1 - min(1, |p| * 64))^2 (64.0 at 0x1431cf320); new phase = phase + weighted mean offset when the weight sum > 0.

### 6.7 Open items
1. Classifier inputs A and B (6.2.1) are not decoded. Next read: 0x140f16f70, 0x140f1e050, 0x140f1b940, 0x140f1d960.
2. The resampler filter to 22050 Hz (0x141ea5200 and siblings).
3. FFT scaling (flag 8 = none) is inferred from an argument, not from the library code.
4. Order of mean and std inside the 16-vector (6.2.5) and the back-track expression (6.5) are medium.

## 7 Classifier inputs, resampler and window rule (HV-012, part 3, read 2026-11-16, NI blanket)

Static read of the same image (base 0x140000000), private project copy, headless, read-only. Tables were read from the PE file and saved in `tempo-cnn/` (11 raw little-endian float32 files). The pseudo-code is in our own words. Three small Python reference ports sit next to the tables (`tempo-cnn/cnnport.py`, `classifier.py`, `windowrule.py`). They are the check on this section: run on 19 real tracks from the user's collection they reproduce Traktor's tempo (7.4).

**Answers in one line each.**
- **A** = "kick" activation: class 1 of a 4-class softmax from a small CNN on an 80-value log spectrum at 86.13 frames/s, max'd with class 3, Hamming(10)-smoothed, mean-removed, rectified, max-normalised. **B** = "snare" activation: the same with class 2, and also multiplied by the frame's log-loudness (7.1). Neither is an onset or flux curve from the section 6.5 front end.
- **Resampler**: mono = (L+R)/2 first, then a Kaiser(beta 8)-windowed sinc polyphase resampler; 44.1 kHz input uses an exact half-band 2:1 decimator (7.2).
- **Window rule**: 8 s windows every 2 s, each window seeded with the previous window's tempo, lag clusters scored by a transient grid fit (coverage and matched weight); the track tempo is the most populated cluster of window tempos (7.3).

### 7.1 Curves A and B (high for the structure and every constant; medium for the class names)

Object: constructor 0x140f16f70 (allocated by 0x140f16f30, 0x1390 bytes), weight set-up 0x140f16b00 (calls 0x140f17ed0, 0x140f17ca0), filterbank set-up 0x140f1d2b0, feed 0x140f1e050 (one call per decoded chunk of 22050 Hz mono samples), finish 0x140f1a4d0 (needs at least 5 frames). Callers: the analyse driver 0x140597a30 (after the resampler) and 0x140c1cfd0. It runs only when the caller's flag (param_18) is set, i.e. for library analysis with the tempo classifier.

```
# --- front end (0x140f1e050) ---
ring of 2048 floats, starts as zeros with the write position at 1024 (so frame 0 is centred on sample 0)
every 256 new samples (write position reset to 1792, ring rotated left by 256):
    w[i]  = 0.54 + 0.46 * cos(pi * (-1 + 2*i/2047))                 i = 0..2047   Hamming, symmetric   0x140f18330, 0x140f26640
    S[k]  = sqrt(re^2 + im^2) of the 2048-point real FFT of ring*w   k = 0..1024    linear magnitude; scale irrelevant (global max-normalise below)   0x140f21350
    feat[0..39]  = S[0..39]                                          bins 0..839 Hz, one value each
    feat[40..79] = F * S[39..1024]                                   F = 40 x 986 float32 table (0x15ff78cb0, column-major; every row sums to 1.0; band averages that widen with frequency)
    frames[n] = feat                                                 time of frame n = 256*n/22050 s = n/86.1328125 s
NF = floor((Nsamples - 1024)/256) + 1; no tail flush.  If max(frames) < 1e-6 the finish step returns zero curves of length NF.

# --- normalisation (0x140f1a4d0 -> 0x140f1d960) ---
M = [ zeros(80,7) | frames (80 x NF) | zeros(80,7) ]                 zero padding in the linear domain; T = NF + 14 columns
M = M / max(max(M), 1e-6)                                            global maximum
t = 1000*M + 1;  e = exponent(t);  f = mantissa(t) - 1;  M = ((1.34625 - 0.346247*f)*f + e) * 0.30103      = log10(t), quadratic mantissa approximation   0x143ff3720, 0x143ff4080, 0x143ff371c
loud[c] = sum over the 80 rows of M[:,c]                             frame log-loudness, kept for later (padded columns give 0)
M[i,c] = (M[i,c] - mu[i]) / sd[i]                                    mu 0x15ff78a30, sd 0x15ff78b70 (80 float32 each; mu 0.38..1.95, sd 0.31..0.74); padded columns become -mu/sd

# --- network (0x140f1b940); output n is centred on frame n (it sees columns n..n+14 of M) ---
conv1: 5 filters, each 3 (rows = feature axis) x 7 (columns = time), valid correlation, + b1[k]; output 78 x (T-6)
       K1[k][a][b] = W1[b*15 + 3*k + a]    W1 = 15x7 column-major at 0x15ff40e70 (105 floats), b1 = 5 floats at 0x15ff40e58
pool1: max over groups of 3 rows (no overlap, 78 -> 26 rows), then ReLU            0x140f1d500
conv2: 10 filters, each = sum over the 5 input maps of a 3x3 valid correlation, + b2[o]; output 24 x (T-8)
       K2[o][c][a][b] = W2[b*150 + 3*(5*o + c) + a]    W2 = 150x3 column-major at 0x15ff41040 (450 floats), b2 = 10 floats at 0x15ff41018
pool2: max over groups of 3 rows (24 -> 8), then ReLU
for n = 0 .. NF-2:                                                   7-column windows over the T-8 columns; the last window is dropped, so NF-1 outputs
    x[(ch*8 + row)*7 + j] = pool2[ch][row][n + j]      ch 0..9, row 0..7, j 0..6      560 values
    h = sigmoid( 0.5 * (W3 x) + b3 )     W3 = 100x560 column-major (W3[r][c] = file[c*100 + r]) at 0x15ff418e0 (56000 floats), b3 = 100 floats at 0x15ff41750
    z = 0.5 * (W4 h) + b4                W4 = 4x100 column-major at 0x15ff783f0 (400 floats), b4 = 4 floats at 0x15ff783e0
    p[n] = softmax(z)                    max subtracted               0x140f1f090
    # the 0.5 is the dropout scale on both dense layers; the conv layers have none
all float32.  Layers: 15x80 input window -> 5 x (3x7) -> pool 3 -> 10 x (5x3x3) -> pool 3 -> 560 -> 100 -> 4.

# --- curves (rest of 0x140f1a4d0) ---
a[n] = max(p1[n], p3[n])
b[n] = max(p2[n], p3[n]) * loud[n + 9] / max(max(loud), 1e-6)         loud is the padded vector; offset 9 columns = 0x24 bytes
k    = hamming(10), symmetric: 0.54 - 0.46*cos(2*pi*i/9), divided by its sum     0x140f13f50
a, b = same-size convolution with k, out[n] = full[n+5], zero edges               0x140f28f70
a, b = a - mean(a), b - mean(b)
a, b = max(0, a), max(0, b)
A = a / max(max(a), 1e-6)    B = b / max(max(b), 1e-6)               length NF-1, 86.1328125 frames/s, frame n = time n/86.1328125 s
```
Notes. (1) Classes 1 and 2 behave as kick-like and snare-like: a synthetic 120 BPM loop (kick on beats 1 and 3, snare on 2 and 4) gives A about 1.0 and B about 0.0 on kick beats, A 0.17 and B 0.92 on snare beats. That matches the classifier templates (T0 puts A on slots 0 and 8 and B on 4 and 12). The names are my reading; the code only shows class indices (medium). (2) Class 0 is never used. (3) Only `b` carries the loudness weight (medium-high; read from the decompile and from the register trace at 0x140f1ae60, whose second operand is the class-2 vector). (4) Entry into the bar matrix is exactly 6.2.2 and 6.2.3: A and B are used as they leave this step, peak-picked at 0.35 with w = 3.

### 7.2 Resampler to 22050 Hz mono (high for the 44.1 kHz path, medium for the others)

Driver 0x140597a30: per decoded block the stereo pair is mixed in place, `m = (L + R) * 0.5` (0x143172040), then resampled as one channel from the file rate to 22050.0 (0x143179480). Set-up 0x141ea4e80(self, inRate, 22050.0, channels = 1, quality = 2); filter design 0x141ea5a70 and 0x141ea5200; process 0x141ea1720. The mode comes from the rate ratio:

| mode | when | process |
|---|---|---|
| 2 | in = out | copy |
| 6 | in/out = 2 exactly (**44.1 kHz**) | half-band decimator 0x141ea6cb0 |
| 4 | in/out = another integer (88.2 kHz is 4) | integer decimator 0x141ea68f0, same tap function on N phases (low) |
| 3, 5 | out/in integer (not used here) | 0x141ea6fa0, 0x141ea65e0 |
| 1 | anything else (**48 kHz**, 96 kHz...) | polyphase table with polynomial interpolation between phases; quality 2 gives 8 zero crossings and order 5 (0x141ea5200, process 0x141ea6260); table internals not decoded (low) |

Mode 6, exact (44.1 kHz):
```
f(x) = sinc(x) * I0(beta*sqrt(1 - (2x/16)^2)) / I0(beta),   sinc(x) = sin(pi x)/(pi x),  beta = 8.0, 16 taps       0x141ea5f30
       (I0 by the Abramowitz-Stegun polynomials: 3.5156229, 3.0899424, 1.2067492, 0.2659732, 0.0360768, 0.0045813 below 3.75; 0.39894228 series above)
taps = f(+-0.5), f(+-1.5) ... f(+-7.5)                               table at self+0x50, 16 floats built by 0x141ea5a70 at offsets fVar19 + k, fVar19 = 0.5
y[m] = 0.5 * ( x[c] + sum_{k=0..7} f(k+0.5) * (x[c-1-2k] + x[c+1+2k]) ),   c = 2m - 15
       (odd-numbered input samples are the centre path, delayed 8 steps; even-numbered ones feed the FIR; the 0.5 is out/in, self+0x88)
```
f(0.5 .. 7.5) = 0.627376132, -0.185852253, 0.087595221, -0.042913055, 0.019536721, -0.007650872, 0.002313422, -0.000407423 (exact I0; the binary uses the polynomial, differences about 1e-7). DC gain 0.999998. So it is an ordinary 31-tap half-band low-pass (cutoff 5512.5 Hz). Latency 15 input samples (0.34 ms); the first output sample is an extra 0. Neither matters for tempo (a frame is 11.6 ms): the ports in 7.4 were run on ffmpeg's resampler and still match Traktor. For other input rates any good resampler will do; only 1 of 216 files in the user's collection is not 44.1 kHz.

### 7.3 Windowed tempo rule (0x140f04c40, 0x140f02af0, 0x140f04270, 0x140f037f0, 0x140f03380, 0x140f02fb0; high, validated in 7.4)

This restates 5.3 with corrections found in this pass. (a) Each window's list starts with the last transient before the window start (negative position) when there is one. (b) Seeds after the first qualifying one need votes strictly above half the maximum. (c) When no seed qualifies the carry stays as it was (tempo_k = old carry). (d) The grid-fit mean step divides the step sum by the number of steps. (e) The three outputs of the grid fit are tempo, coverage, weight sum.

```
detect(lo, hi, T[] = (time s, w1, w2), dur):               preset 9: lo = 110, hi = 220
  if dur <= 0.005: return 0
  if len(T) < 4 or dur < 20 s or hasLoop: x = 60/dur ; fold by 2 / 0.5 into [lo, hi] ; return x
  count = floor((T.last - 8) / (1 - 0.75) + 1)             about 4*(last-8)+1; only windows with start + 8 < T.last are non-empty
  carry = 0 ; d0 = 0
  for k = 0 .. count-1:                                     window start s = 2k s (hop = floor(0.25 * 8) = 2 s)
      P = []                                                transients from index d0 while T[idx].time < s + 8 (only if s + 8 < T.last)
          P += (int(round((T[idx].time - s) * 44100)), T[idx].w1)
          d0 for the next window = first idx with T[idx+1].time >= s + 2; stop at idx >= n - 2
      if len(P) < 2: carry = 0 ; tempo_k = 0
      else:          carry = windowTempo(P, carry) ; tempo_k = carry
  overall = cluster(tempo_k)
  then octave pick and refine exactly as in 5.3 / 5.4 (for 110..220 there is one candidate: x is lowered to below 220 and 2x is above 220 unless x is exactly 110)
```
```
cluster(tempos):  for each unvisited t (zeros are clusters of their own and absorb nothing):
                      members = t and every later unvisited u with 0.98 t < u < 1.02 t      seed t, not a running mean
                      value = mean(members), count
                  return the value of the cluster with the largest count, the first on ties; 0 if none      0x140f02fb0

windowTempo(P, W, carry, lo, hi):                           0x140f02af0 ; positions are samples at 44100 ; window = 352800 = 8 s
  lags: for i, for j = i+1 .. min(n-1, i+4):  d = P[j] - P[i];  if 11001 <= d < 55000:      (0.2494 .. 1.2472 s)     0x140f04270
          every existing seed c with 0.987486 d < c < 1.012514 d gets +1 vote (all matches count)
          no match: new seed d with 1 vote
  s0 = P[0] + 1, s1 = P[1] + 1  (0 and 0 when n <= 2)
  if carry != 0:  L = floor(2646000/carry);  append L, floor(0.5 L), floor(2 L), each with votes = max(votes)      (2646000 = 60*44100)
  starts = [s0, s0, s1, s1] (+ [1] when carry != 0)
  thr = 0.5 * max(votes)
  for each seed lag in creation order with votes >= thr (first) / votes > thr (later), lag <= 117600 (= 352800/3), lag != 0:     0x140f037f0
      for each start: (tempo, coverage, wsum) = gridFit(P, W, start, lag, tol = 0.051)      (all 0 when start + lag >= 352800)
      first qualifying seed:  out = tempo[argmax coverage] ; bestC = max coverage ; bestW = max wsum
      later seeds:  if max wsum > bestW:  out = tempo[argmax wsum] ; bestW = max wsum
                    if max coverage > 90 and max coverage > bestC and tempo[argmax coverage] < out:  out = that tempo ; bestC = max coverage
  if out == 0: return carry                                 unchanged
  while out < lo: out *= 2 ;  while out > hi: out *= 0.5   (x2 stops at >= lo; x0.5 stops at <= hi)
  return out                                                also the new carry

gridFit(P, W, start, lag, tol):                             0x140f03380 ; first-maximum wins on every argmax
  b = 2646000 / lag
  if 0.5*b > 260: lag = 2*lag
  elif b < 140:   lag = floor(lag / 2)                      "below 140 BPM is tested at double speed"
  half = floor(lag * tol)
  grid = [start]; steps = [0]; hits = 0; wsum = 0; g = start + lag; cur = 0
  while g < 352800:
      best = lag ; sel = none
      for idx from cur: p = P[idx]
          if g - half < p < g + half and |p - g| < best: best = |p - g| ; sel = idx
          elif p > g + half: break
      if sel: grid += P[sel]; cur = sel; hits += 1; wsum += W[sel]; base = P[sel]      re-anchor on the transient
      else:   grid += g;                                          base = g              keep the expected position
      steps += grid[-1] - grid[-2];  g = base + lag
  tempo    = 2646000 / (sum(steps) / (len(steps) - 1))  if len(steps) > 2, else the caller's 0
  coverage = 100 / len(grid) * hits                         len(grid) counts the start point
  wsum     = sum of W of the matched transients
```
Why Moromiwa and Soul Makossa end at 3/4. This rule gives 177.96 BPM for Moromiwa (128 windows in that cluster against 48 windows at 118.5, where our 118.68 sits) and 172.36 BPM for Soul Makossa (111 windows against 72 at 115.1). Traktor's values are 178.02 and 172.5 before the octave classifier. The classifier (section 6, fed with the curves of 7.1) then says "halve" (f = -0.22 and -0.80), giving 89.01 and 86.25. Our tempo is the 2/3 relative of Traktor's pre-classifier tempo (the dotted-eighth lag against the beat lag), so after the halving Traktor ends at 3/4 of ours. Two things make the 3/2 relative win in Traktor: the carry seeding (each window starts from the previous window's tempo, so a tempo that wins early stays) and the weight-sum and coverage choice between seeds in `windowTempo`. There is no ratio table; follow this selection.

### 7.4 Check against the user's real tracks (static ports run on decoded audio; Traktor not run)

Audio: 19 files of the grid-sync collection (`grid-sync-verify-manifest.tsv`, copies in HarvestaTestAudio), decoded by ffmpeg to 22050 Hz mono. `windowrule.py` (transient front end of 6.5 with the magnitude polynomial, without the fine-frame snap and the u shift) gave, before the classifier:

| track | Traktor BPM | port |
|---|---|---|
| Moromiwa | 89.01 | 177.96 |
| Soul Makossa | 86.25 | 172.36 |
| uYanginika | 61.00 | 122.02 |
| Semphete (Reprise) | 62.00 | 123.89 |
| Wena | 56.50 | 113.01 |
| Love Life | 106.00 | 212.04 |
| Clap Your Hands | 110.00 | 219.74 |
| 8 tracks at 120 to 128 | 120.01 to 128.00 | within 0.1 BPM each |
| Mabyala, Movi M, iLizwe | 186.00, 166.00, 187.50 | 185.76, 166.10, 187.54 |
| Hypnosis | 236.00 | 177.05 (outside the default range; the track probably carries its own range, not checked) |

Window part: 18 of 19 tracks within 0.2 % of Traktor (or of twice Traktor where the classifier halved). Classifier part (`cnnport.py` + `classifier.py`, given Traktor's own tempo, or twice it where Traktor is below 110, and the AutoGrid marker as first beat): keep or halve is right on 16 of 19. Moromiwa, Soul Makossa, Semphete, Wena and Love Life are halved; all eight 120 to 128 tracks, Clap Your Hands, Mabyala and Movi M are kept. Wrong: uYanginika (kept, Traktor halved), iLizwe (halved, Traktor kept), Hypnosis (out of range). The marker is the final first beat (after the whole-beat shift of 5.6), not the value the classifier saw, which may explain the two. The feature order in the 16-vector is mean first, then std: the reverse order also gets Moromiwa, Soul Makossa and one 128 BPM track wrong, so 6.2.5 is now high.

### 7.5 Confidence and open items
- High: 7.1 layer list, all table addresses, activation functions, dropout scale 0.5, padding, normalisation order, class combination, smoothing, mean removal, rectification, max normalisation; 7.3 every constant (0.5 vote ratio, 11001..54999, 0.987486 and 1.012514, 0.051, 140 and 260, 90, 117600, 0.98 and 1.02, 352800, 2646000).
- Medium: class names kick and snare; the loudness weight on B only; the dropped last window; tempo mode 1 and 4 tables.
- Low: mode 1 and mode 4 resampler internals (not needed for 44.1 kHz).
- Classifier agreement of 16 of 19 is a plausibility check, not an equality proof; the last 3 (two real) mismatches are open.
- For Harvesta (HV-012): port `windowrule.py` (7.3) first. It alone moves Moromiwa and Soul Makossa from 118.7 and 115 to 178 and 172.4. The classifier then needs `cnnport.py` and `classifier.py`: a small CNN whose tables are 390 KB in `tempo-cnn/` (W3 224 KB, filterbank 158 KB). Per frame at 86 frames/s: filterbank 39 K, conv1 8.2 K, conv2 10.8 K and dense 56 K multiply-adds.
