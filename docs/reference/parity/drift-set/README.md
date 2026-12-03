# Drift set: test tracks for the dynamic grid (HV-123)

Built 16 Nov 2026 for section 4 of `reference/requirements/specs/dynamic-grid-1.2.md`. The music was only read.

## Files
- `drift_scan.py`: the scan and the selection. `python -I drift_scan.py` takes about 2 minutes (8 workers). `--reclassify` redoes the class and the selection from `drift-raw.json` without decoding.
- `drift-raw.json`: the measured beat-offset series of every track (time in s, offset in ms).
- `drift-scan.csv`: all 216 tracks, with the class and the numbers.
- `test-set.tsv`: the chosen tracks (6 drifting or probably drifting, 40 steady controls), with the reason for each.

## Inputs
- The manifest `reference/parity/grid-sync-verify-manifest.tsv` has 217 rows. Row 206 (Truant, Song Of A City) is not on disk, so **216 tracks** were scanned.
- The manifest's paths are the laptop's. This PC holds byte-identical copies in `C:\Users\nosta\HarvestaTestAudio\NNN.ext` (the size of each was checked against the manifest). The scan reads those. `test-set.tsv` gives both the manifest path and the local copy.
- Traktor's constant grid is its BPM and first marker. The audio is put on Traktor's timeline with the same decode shift as `rea/tempo-cnn/phase_ref.py`.

## Method
1. Decode with ffmpeg to mono 22.05 kHz.
2. Onset envelope: log-magnitude spectral flux on the kick band only (43 to 170 Hz; 1024 FFT, hop 5.8 ms). The full band was tried first and failed, because off-beat hats pulled the phase half a beat away.
3. Windows of 16 s every 8 s. In each, fold the envelope by position in Traktor's beat (2.5 ms bins) and keep the peaks. A peak's position is the offset of the real beats from Traktor's grid. A window counts only if the fold peak is 2.5 times the fold mean.
4. Track one peak through the windows (Viterbi: a drifting kick moves slowly, a bass swell is another peak). The result is the grid error over time, in ms.
5. Read the error as a **creep**: the running sum of the small steps between windows (under 1 ms per second of gap). A big step is a **phase jump** (breakdown, a section where another layer carries the beat, an edit). Jumps are counted but never summed, so they can't pass as drift. Plain peak-to-peak was tried first and called far too many tracks drifting, because kick and bass sections sit 20 to 130 ms apart.
6. Local tempo: the creep over 5 windows turned into BPM. Min, median and max are in the CSV.

Grid error at the start, middle and end (`err_start`, `err_mid`, `err_end`) is the median of the first, middle and last three windows, in ms. It is not zero at the start because the detected kick sits some ms after the beat Traktor placed. Only the change matters.

## Thresholds (top of `drift_scan.py`)
| Class | Rule |
|---|---|
| DRIFTS | net creep of 20 ms or more, at most 2 phase jumps, and no jumps that undo the creep (a sawtooth) |
| UNSURE | weak or irregular beat (under 50 % usable windows); or 12 to 20 ms net creep; or 25 ms or more going up and back; or net creep of 20 ms or more with jumps that undo it or more than 2 jumps ("probable drift"); or phase jumps and the error ends 20 ms or more from the start |
| STEADY | everything else |

The drift score is the spread of the creep, in ms. Local tempo (min, median, max) is reported but doesn't decide a class: a 0.3 BPM change would be 140 ms a minute, far above anything measured.

## Results (216 tracks)
- **2 DRIFTS, 178 STEADY, 36 UNSURE.**
- DRIFTS: idx 212 Comin' 2 Get You (161 ms, 19 ms a minute) and idx 66 Black Afrikan Rythem, Deeper Thoughts (34 ms, about 5 ms a minute, a clean ramp with no jump).
- Four more look like drifts but can't be called: idx 64 (47 ms), 127 (26), 139 (24), 142 (22). Each has phase jumps in the series, and in 64, 127 and 142 the jumps undo much of the creep. They are in the test set as UNSURE.
- The other 32 UNSURE are mostly 12 to 20 ms of creep (inside the noise of this method) or have a beat that changes layer in the middle. They are not in the test set.
- **Only 2 tracks truly drift in this library, fewer than 5.** The set is not padded to 20. The target of 20 drifting tracks can't be met from these 216 files; it needs a source of live drums, disco and funk (the spec's own examples), which this house-heavy library doesn't have.
- 126 of the 178 STEADY tracks have no phase jump at all. The 40 chosen have no jump, a creep under 8 ms and a clean kick. They are spread over the three source folders and tempos from 110 to 135 BPM (the library is nearly all house and deep house, so genre can't be spread more). Tracks counted at half or double speed (Traktor under 80 or over 180 BPM) and duplicate files were left out.

## Validation on Comin' 2 Get You (idx 212)
- Class **DRIFTS**, as required. Grid error moves from -71 ms (start) to +76 ms (middle) to +94 ms (end). The error grows as a smooth ramp: about 46 ms a minute in the first 2.5 minutes, 23 ms a minute to 5 minutes, 7 ms a minute to 6.7 minutes, then it eases back at 8 ms a minute. Two phase jumps of 16 ms or less sit inside it. Local tempo runs 120.01 to 120.12 BPM against Traktor's 120.110.
- Two independent readings agree: a direct pick of the strongest kick peak near each grid beat (median of 16 beats at a time) gives -99 ms at 10 s, +58 ms at 250 s and +84 ms at 390 s.
- **The size does not match the brief.** The average growth is about 19 ms a minute over the track (161 ms in 8.6 minutes), not about 5 ms a minute. The 5 ms a minute is closer to idx 66. If "5 ms a minute" came from a section of the song or from a different measurement, the shape here (fast early, flat at the end) may be why. Either way, the track drifts and the method sees it.

## Doubtful
- Creep of 12 to 20 ms can't be told apart from noise in this method, so only 20 ms or more is claimed as drift. A tracked kick can also change layer at a breakdown, which shows as a phase jump.
- The hand-checked beats the spec asks for (bar part 1) don't exist yet. This scan finds where to look, and its offsets are measured from a kick peak, which may be a few ms off the beat the ear hears.
- The 2 sure and 4 probable drifters should get an ear check before they become the proof set.
