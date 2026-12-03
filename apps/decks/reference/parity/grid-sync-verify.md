# Beatgrids and Beat Sync on real audio: measured against Traktor

Branch `grid-sync-verify`. Measured 4 Nov 2026 on the mini PC with the user's real Traktor 3.11.1 collection
(`reference/baseline/laptop/traktor-3.11.1/collection.nml`) and its audio files. The question: do Harvesta's
beatgrids and BeatSync line real tracks' beats up as well as Traktor does?

## Result in one table

| | before | after |
|---|---|---|
| Imported Traktor grid against the audio, MP3 with a tag frame (198 of 207 comparable tracks; Harvesta's own first beat minus Traktor's marker, median) | Traktor's grid 50.9 ms late on the audio (Harvesta's decode starts 51.2 ms after Traktor's) | 0.2 ms |
| Harvesta's own tempo against Traktor's, worst of 207 | 0.30 BPM (17 tracks drift more than 20 ms by the end, worst 1.09 s) | 0.010 BPM (rms 0.0009; 2 tracks drift more than 20 ms, worst 36 ms) |
| Harvesta's own first beat against Traktor's marker as Traktor hears it, median of absolute difference | 57 ms (4 of 207 within 5 ms) | 0.6 ms (189 of 207 = 91 % within 5 ms, 199 within 10 ms) |
| BeatSync grid-phase error of the engine, 24 pairs x 5 minutes | 0.0000 ms | 0.0000 ms (nothing to fix) |
| BeatSync, audio path (resampling and key lock) | 0.4 ms typical, 1.3 ms p95, 3.2 ms worst window | same (nothing changed) |
| Kick offset between two decks synced with Harvesta's own grids, median of 8 s windows | 9.1 ms (p95 23.3 ms) | 1.4 ms (p95 7.6 ms; 0.9 ms typical and 3.8 ms worst in clean windows) |

## What was measured, and how

**Data.** `parse_nml_collection` finds 217 analysed tracks (one Traktor BPM and one AutoGrid marker each). One file
(`03. Truant - Song Of A City (Reset Dub).mp3`) is not on the laptop any more, so **216 files** were copied with
`scp` into `C:\Users\nosta\HarvestaTestAudio\` on the mini PC, named `NNN.ext` in collection order: 213 MP3
and 3 FLAC, 3,384,807,457 bytes (3.15 GiB, under the 15 GB limit, so no sampling). Traktor BPM 56.5 to 236, median 124
(109 tracks 120-125, 58 at 125-130, 33 at 110-120). 215 files at 44.1 kHz, one at 48 kHz. MP3 tags: 202 Xing/Info + LAME,
5 Xing/Info + Lavc, 6 with no tag frame. The audio is not committed. Path, size, format, Traktor BPM and marker of every
file are in `reference/parity/grid-sync-verify-manifest.tsv`; the per-track results are in
`reference/parity/grid-sync-verify/*.csv`.

**Tools** (all `#[ignore]` tests, `cargo test` never needs the files; `app/src/grid_verify.rs`, `grid_exp.rs`, `sync_real.rs`):

```
set HARVESTA_AUDIO=C:\Users\nosta\HarvestaTestAudio      (manifest.tsv: idx, file, format, Traktor BPM, marker ms, original path)
set HARVESTA_OUT=C:\Users\nosta\HarvestaTestAudio\out
cargo test --release grid_verify::measure_grids  -- --ignored --nocapture   # measurements 1 and 2   -> grids.csv
cargo test --release grid_verify::measure_starts -- --ignored --nocapture   # first sound vs marker  -> starts.csv
cargo test --release grid_exp -- --ignored --nocapture                       # onset function search
HARVESTA_GRID=traktor|harvesta|old HARVESTA_KEYLOCK=1|0 HARVESTA_PAIRS=24 cargo test --release sync_real::beat_sync_on_real_audio -- --ignored --nocapture
```

## 1. Harvesta's autogrid against Traktor's, per track

The Traktor marker is read in the same timeline as the audio (see section 2). The phase difference is Harvesta's first
beat minus Traktor's marker, modulo one beat, in ms. Nine tracks have a Traktor tempo that is a simple ratio of Harvesta's
(Traktor 61 and 62 against Harvesta's 122 and 124; 56.5 against 113; 236 against 118; 186 and 187.5 against 124 and 125; 89.01
against 118.68; 86.25 against 115; 125 against 166.67): the beat is counted differently, no phase comparison is possible and
those are left out below (207 comparable tracks). Which count is right is for the ears: indices 4, 8, 10, 14, 18, 19, 26, 70, 159.

| 207 comparable tracks | before (old analysis) | after |
|---|---|---|
| Tempo difference, worst / rms | 0.299 / 0.037 BPM | 0.010 / 0.0009 BPM |
| within 0.01 BPM | 191 | 206 |
| tempo error that puts the end of the track off the grid by more than 20 ms | 17 tracks, worst 1093 ms | 2 tracks, worst 36 ms |
| first-beat difference to Traktor's marker as imported (the marker value, in the decode the app used), within 2 / 5 / 10 / 20 ms | 9 / 34 / 56 / 96 | **177 / 189 / 199 / 202** (86 / 91 / 96 / 98 %) |
| first-beat difference to Traktor's marker as Traktor hears it (marker moved by the decode difference of section 2), within 2 / 5 / 10 / 20 ms | 1 / 4 / 10 / 31 | the same as the row above (the timelines now agree) |
| median, median of absolute value | +55.4 ms, 57.0 ms (as heard) | +0.26 ms, 0.6 ms |
| tracks over 20 ms off (worst about 240 ms) | 111 | 5: 66, 69, 99, 180 and 212 (below) |

Distribution after the fix, by class: tagged MP3 (198) median +0.22 ms, 91 % within 5 ms; untagged MP3 and FLAC (9)
median +0.44 ms, 89 % within 5 ms. The same constants hold on both halves of the collection (even index: median +0.17 ms,
90 % within 5 ms; odd: +0.39 ms, 92 %).

The five over 20 ms after the fix (all with the same tempo as Traktor): four with the grid about half a beat from Traktor's (223-263 ms) and
Daniel Ibbotson (212) 108 ms away, whose Traktor tempo is itself slightly off (its marker drifts 5 ms per minute against the kicks): Black Afrikan
Rythem - Deeper Thoughts (66), Bless/Master Fale - Turnt Up (69), Coco Cool - The Player Jam (99), Rob Marion - Jus Livin (180), Comin' 2 Get You (212).
Before the kick tie-break (step 4) there were eight tracks over 20 ms. In the half-beat cases the waveform has a loud hit at both places; which one is the beat is for the ears.

### Why the old analysis was 50 ms late (cause and fix)

The old grid was placed where the **low band (below 200 Hz) energy rose fastest**. The kicks of this collection (deep and
afro house) build their sub tone over 30-60 ms behind a click at the start, so the grid landed 20-70 ms after the click that
Traktor, and a DJ, take as the beat (median +55 ms, spread +-16 ms from track to track; a synthetic 60 ms sub with a click: the old
placement sat 55.6 ms after the click). It also rounded every tempo within 0.25 BPM to a whole number (127.35 became 127;
120.11 became 120), which moves the end of a 6 minute track 0.3 s off the grid.

New: `app/src/autogrid.rs`.

1. a 0.7 ms onset function that rises at the **start** of a hit: log rise of the 250-1500 Hz band over +-5.8 ms plus the rise of
   the band above 1.5 kHz over +-1.5 ms;
2. a sweep of the tempo around the rough one (+-0.4 BPM) for the beat comb that collects most strength;
3. a least-squares line through the strongest onset near every beat (exact tempo and phase; a tempo within 0.005 of a whole
   number becomes it, as Traktor's 126.000130);
4. a tie-break against the off beat: if the half-beat shift has 1.3 times the low-band rise (a kick, not a hat) it wins;
5. 1.6 ms added so the line falls where Traktor's marker does.

How the onset function was chosen: about 60 variants (band x linear or log rise x window) were scored by how often the comb phase
falls within 5 ms of Traktor's marker (at Traktor's tempo, over the 216 tracks). Low band alone (the old choice): 1-5 of 216;
mid band log rise (+-5.8 ms): 189; high band linear rise (+-1.5 ms): 175; mid log + high linear: **192** (`grid_exp::exp_onset_functions` and `exp_combinations`). The choice is fitted
on the same tracks it is scored on (one constant, the 1.6 ms, and a handful of structural choices); the two halves of the
collection agree, but no other collection was available, so expect the 91 % to be a little optimistic.

Regression tests (synthetic, no files): `autogrid::tests` (tempo 127.35 found to 0.01 BPM and the click found within 3 ms;
124 stays 124; a sub that builds up over 60 ms does not pull the grid off the click; 120.11 is not rounded) and
`grid_exp::old_placement_fails_the_synthetic_cases`, which keeps the old placement as a baseline and asserts that it misses the
slow-sub case by more than 30 ms and rounds 127.35 to 127.

## 2. The grid against the audio, and the decoder offset

For each track the beat grid (Traktor's and Harvesta's) was compared with where the kicks start in Harvesta's own decode of the file.
Three decodes of every MP3 were compared (`track::Timeline`): **Gapless** (symphonia 0.6.1 default, what the app used), **Raw**
(no gapless cut) and **Traktor** (introduced here).

**Symphonia 0.6.1 mechanism.** `AudioDecoderOptions::default()` has `gapless: true`. For an MP3 with a LAME tag the demuxer reads
the encoder delay (576) and adds the decoder delay (528 + 1): the first 1105 decoded samples are cut (`symphonia-bundle-mp3` `demuxer.rs`, `delay = 528 + 1 + (trim >> 12)`).
The Xing/Info frame is read and dropped. That equals what ffmpeg outputs (checked on five files: the first loud sample is at the same
sample, e.g. 0.794 ms, 1.156 ms, 1.837 ms, 4.376 ms, 0.204 ms from both). In 207 of the 213 MP3s the cut is 1105 samples (all of them LAME or Lavc tagged).

**What Traktor does, from its markers.** 85 tagged MP3s start with a hard kick at sample 0 in the gapless decode. Traktor's first marker
(START in ms) on them:

| decode | marker minus first loud sample, ms (85 tracks) |
|---|---|
| Gapless (what the app used) | median **51.67**, sd 3.0 (min 37.6, max 57.6) |
| Raw (1105 samples kept) | median 26.62 |
| Traktor timeline | median **0.50**, sd 3.0 (1.7 without the 5 tracks more than 6 ms off) |

For the files with nothing to cut (FLAC 138, MP3 with no tag 144 and 210) the same difference is 0.62, 1.51 and 0.35 ms: Traktor's marker
sits about 0.5-1.5 ms after the start of the first hit. So for tagged MP3s Traktor's timeline starts about 51 ms before the gapless
one: 1105 samples (the codec delay that gapless cuts) plus **1152 samples = the Xing/Info tag frame, which a decoder that does not know it
plays as a frame of silence**. 1105 + 1152 = 2257 samples = 51.18 ms at 44.1 kHz; measured 50.9 ms (median over all 198 tagged tracks that
agree on tempo, 91 % within +-5 ms of that; the 0.3 ms difference is below the noise). The same cut with 2 x 1105 samples (50.1 ms) cannot be
excluded by the data; either is within 1.1 ms of the other. Files with no tag frame (6 MP3, 3 FLAC): shift 0 (2 usable control tracks).
MP3s with a Xing frame without LAME extension or with a VBRI frame follow the same rule in the code but none was in this collection to check.

Whole-collection check: Harvesta's grid minus Traktor's marker on the gapless decode, 198 tagged tracks: median **-50.91 ms**, 91 % within
+-5 ms of it; 9 untagged/FLAC: +0.44 ms. On the Traktor timeline both are +0.2/+0.4 ms.

**Fix** (`app/src/track.rs`): `load_file` now decodes with `Timeline::Traktor`: MP3s without the gapless cut, with the tag frame's samples
(`mp3_tag_frame`: 1152 for MPEG 1, 576 for MPEG 2/2.5; detects Xing, Info and VBRI the way symphonia's demuxer does) as silence in front; other formats as
before. Imported markers, cues and loops then land where Traktor puts them, and Harvesta's own analysis and cues use the same timeline.
Regression tests: `track::tests::traktor_timeline_of_an_mp3_with_a_tag_frame` (a synthetic MPEG-1 file with an Info/LAME tag frame, one with
Xing and one with no tag: raw is every music frame, Traktor is tag frame plus raw, gapless cuts 1105) and `finds_the_tag_frame_of_an_mp3`.

**Cost.** MP3s with a tag frame play 51 ms later from position 0, their reported length is 26 ms longer, and anything Harvesta itself stored
for such a file before this change (hot cues, loops, grids from its own analysis) is 51 ms early against the audio now. Markers imported
from Traktor are correct. Re-analyse, or re-set cues made in Harvesta on tagged MP3s.

A first detector (steepest rise of the 120 Hz band, `onset_slope`) was used for the first look and put Traktor's markers 55 ms before the strongest
rise in the median (and Harvesta's old grid on it, +5 ms): it shares the old analysis's blind spot for the sub build-up, which is how the 50 ms bias of the old
analysis showed up. The per-beat scatter of kicks around a constant grid is 3.2 ms (median of the per-track sd) for Traktor's grid and for Harvesta's new one (old: 3.7 ms),
measured with that detector: the groove of the tracks, not a grid error.

## 3. BeatSync on real audio

`sync_real::beat_sync_on_real_audio`: 24 random pairs (deterministic seed) of tracks longer than 390 s, 100-135 BPM, tempos 2 BPM to 8 % apart,
loaded through the normal path (`track::load_file`, then Traktor's BPM and marker as `prepare_loaded`/`after_deck_load` set them). `Engine::render`
in External mixing, deck A on outputs 1/2, deck B on 3/4, limiter and autogain off, 48 kHz, 512 frame blocks, **key lock on** (the default).
Deck A plays; 2 s later B starts with SYNC at a random place (6-30 s) in its track; then 300 s with, in seconds after B started:
A tempo +3 % (40), a ramp +3 % to -2 % (60-80), pitch bend +4 % for 1.5 s (100), a 4 beat loop on B (120-128, resync on exit), beat jump +16 (150), -8 (170),
A tempo -4 % (200), B beat jump +4 (230), A back to 0 (250), an 8 beat loop on B (270-285).

Three things are read:

1. **the engine's grid-phase gap** between the decks after every block (`Deck::phase`);
2. **the audio path**: the kicks of each rendered output (peaks of the onset function) against the kicks of the original track at the position the playhead
   was at: how much later than the playhead says a kick is heard (resampling, key lock);
3. **the audible kick offset** between decks in 8 s windows (4 s hop, 72 per pair): each kick of A paired with the nearest of B within 30 ms, median of the pairs. `resid` is that offset minus what the two tracks' own
   grid-to-kick offsets predict, i.e. the error the engine and audio path add. Windows with fewer than 25 pairs or pair scatter of 4 ms or more are marked low quality ("clean" = the rest).

### Engine and audio path (Traktor's grids, 1727 windows, 24 pairs)

| | key lock on | key lock off |
|---|---|---|
| grid-phase gap of the engine, all blocks after the first 4 s, including every event | **0.0000 ms** (median, p99, worst in every pair) | 0.0000 ms |
| audio path delay of a deck's kicks, median / p95 / worst window | 0.38 / 1.31 / 3.24 ms | 0.07 / 0.20 / 0.44 ms |
| `resid`, median / p95 / worst, all windows | 0.56 / 3.13 / 15.0 ms | 0.13 / 0.50 / 8.3 ms |
| `resid`, clean windows only (398 / 371) | 0.30 / 1.86 / 6.4 ms | 0.10 / 0.35 / 1.75 ms |

The engine has nothing to fix: SYNC puts the beats exactly on each other at the start, and the lock follows tempo steps, the ramp, the bend, loops (resync on exit) and beat jumps with
no measurable error. The audio path is the whole error: key lock delays the kicks by 0.4 ms typical, 3.2 ms in the worst window (the ten worst windows all have pair scatter above 5 ms, so the number is less certain there);
without key lock it is 0.07 ms. Within the targets (under 2 ms typical, 5 ms worst). A synthetic version of this run is a normal test:
`sync_real::synthetic_kicks_land_together_through_the_engine` (two click-and-sub tracks at 124 and 128 BPM, kicks of the two outputs 0.145 ms apart with key lock off, 0.205 ms on; asserts under 0.6 and 1.5 ms).

### Audible kick offset, by whose grid

| grids on the decks | |offset| median | p95 | worst | clean windows: median / p95 / worst |
|---|---|---|---|---|
| Traktor's (imported), key lock on | 2.33 ms | 8.55 | 16.6 | 2.20 / 6.16 / 13.7 |
| Traktor's, key lock off | 2.01 | 8.34 | 16.3 | 2.38 / 5.73 / 11.4 |
| Harvesta's new autogrid | 1.40 | 7.63 | 18.9 | 0.92 / 2.70 / 3.82 |
| Harvesta's old autogrid and decode | 9.05 | 23.3 | 29.7 | 21.6 / 26.4 / 29.0 |

With Traktor's grids the offset between two decks is **2.3 ms typical (median per pair 2.45), 6-8 ms at the 95th percentile**, and it is not the engine: what the two tracks' own
grid-to-kick offsets predict is 2.18 ms median and 8.25 ms p95, the measured numbers are the same, and the engine plus audio path add 0.56 ms (0.13 ms without key lock). It is how far Traktor's
markers sit from the kick of each track, minus the other track's. Traktor would put the same two tracks the same distance apart. The typical-under-2-ms / worst-under-5-ms target is
therefore met by Harvesta's contribution (0.56 and 3.1 ms) but not by the offset heard with Traktor's grids on these 24 pairs (2.3 and 8.6 ms); the clean-window worst of 13.7 ms (and the next nine, 9-11 ms) is the pair of the FLAC 138 with
Black Afrikan Rythem (66), one of the five half-beat tracks, and the predicted offset from the tracks' own grid-to-kick offsets is 12.7 ms there, so it is the grid, not the engine
(resid 1.0 ms); the pair 9 + 175 gives 11.7 ms with a predicted 11.7.

With Harvesta's own new grids the offset is 1.4 ms typical (clean: 0.9 ms typical, 3.8 ms worst) against 9 ms (clean 21.6) with the old ones. Caveat: the kick detector here is the family the new
analysis uses, so this column flatters the new grids; the independent comparison is section 1 (Traktor's own markers). Time to settle: none, the first snap is exact.

## 4. Fixes in this branch

| | change | test |
|---|---|---|
| MP3 timeline (51.2 ms) | `track::Timeline`, `decode_file`, `mp3_tag_frame`; `load_file` uses `Timeline::Traktor` | `track::tests` (2) |
| tempo rounded to whole numbers, grid on the low band 20-70 ms late, half-beat lock | `app/src/autogrid.rs`, used by `track::analyse` | `autogrid::tests` (4), `grid_exp::old_placement_fails_the_synthetic_cases` |
| nothing in the sync engine | none | `sync_real::synthetic_kicks_land_together_through_the_engine` guards it |

`cargo test` in `app/`: 123 passed, 0 failed, 7 ignored (the real-audio tools); the 115 tests that existed before are unchanged and green. Analysis time for a 6:50 track (decode
plus all analysis) is 1.4 s on the mini PC in a release build.

## 5. What is not proved, what needs ears

- Whether Traktor's 51 ms is 2257 or 2210 samples (1.1 ms apart) and whether it applies to Xing frames without LAME extension and to VBRI (none in this collection).
  M4A/AAC and other formats were not in the collection; they keep the gapless decode.
- The nine tempo-ratio tracks and the five half-beat tracks: listen with the grid on, and compare with Traktor.
- Three imported MP3s by ear: any with a kick at the very start (000, 002, 021, 024, 050) with the Beat Tick on; the click should be on the kick.
- Key lock on costs 0.4 ms (3 ms in the worst window): inaudible alone, but not zero; `stretch.rs` is outside this task.
- Kick offsets between two decks with Traktor's grids are 2-8 ms by the measure above because Traktor's markers are that far from the kicks on some tracks; BeatSync cannot fix that, a nudge can.
- Re-set hot cues and loops made in Harvesta (not imported from Traktor) on tagged MP3s; they are 51 ms early.
- 24 pairs and one collection (afro, deep house, 110-130 BPM): other genres are not covered.
