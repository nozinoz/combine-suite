# V2-C7: Crate shared performance data, results

This is task T7 of [crate-record.md](crate-record.md): cues, grid and origins (3.5, 3.8), raw copies, the `cp1` time origin and **the measurement that fixes it**, conversion between origins, the MP3 offset profiles (7.3) and the core of the cue offset tool (V2-082).
- **Who and where:** DEV2, 15 Nov 2026, on the mini PC, at below-normal priority (a Traktor capture was running).
- **What it is:** a standalone Rust crate, `crate_perfdata`, on the C4 schema (`crate_schema`) and the C5 classifier (`crate_identity`); about 1,900 lines with the tests and two measurement programs.
- **Where it is:** outside the repo, in `C:\Claude\ArtCraft\v2-measure\c7-crate-perfdata\` (`src\`, `profiles\`, `results\`, `SOURCES.txt`).
- **Tests:** 11, all passing. C5's 10 tests still pass after the fix in finding 2.

## 1. The measurement that fixes cp1

**Method.** A synthetic stereo signal was used, with three noise bursts at known frames (300, 1.5 s and 3.2 s). ffmpeg's libmp3lame encoded it at 44.1, 48 and 22.05 kHz (MPEG 1 and MPEG 2) in every class:
- CBR, with an Info frame and a Lavc tag;
- VBR, with a Xing frame and a Lavc tag;
- no tag frame at all;
- patched copies of the CBR file: a `LAME3.100` tag with a good CRC, the same with a bad CRC, the same with a CRC of 0, the Lavc tag with a bad CRC, the delay field plus 100, and an Info frame with no LAME extension.

Each of the 27 files was decoded four ways: by symphonia 0.6.1 with gapless on, by symphonia with it off ("plain"), by ffmpeg, and by our cp1 rule. For each decode the bursts were found by cross-correlation (correlation 0.5 to 0.9). The result is where they land against where they were, and how much longer the decode is than the source. Program: `bin/cp1_measure.rs`; raw table: `results/cp1-table.md`, `results/cp1-fixtures/cp1.csv`.

**Result:** the lag of the bursts in frames. It is the same at all three bursts and all three rates.

| File | Class | symphonia gapless | ffmpeg | plain decode | cp1 (our rule) |
|---|---|---|---|---|---|
| LAME tag, good CRC | b | 0 | 0 | +1105 | 0 |
| Lavc tag (ffmpeg's own; CBR and VBR) | c | 0 | 0 | +1105 | 0 |
| Lavc tag, bad CRC | c | 0 | 0 | +1105 | 0 |
| LAME tag, CRC 0 | c | 0 | 0 | +1105 | 0 |
| **LAME tag, bad CRC** | c | **+1105** | **0** | +1105 | **0** |
| LAME delay field + 100 | b | -100 | -100 | +1105 | -100 |
| Info frame, no LAME extension | c | +1105 | +1105 | +1105 | +1105 |
| No tag frame | a | +1105 | +1105 | +1105 | +1105 |

Length against the source: 0 frames for every file where the start is exact (the padding is cut too), in all three decoders that cut.

**What it shows**
1. The tag frame is never in any decode. Where a delay is known, the cut is the LAME delay plus 529, and both decoders read the field itself (the "+100" file moves by exactly 100). The end cut is the padding less 529.
2. With no delay to read (class a, or an Info frame without the extension), nobody cuts: the encoder's 576 and the decoder's 529 frames stay in.
3. **symphonia and ffmpeg disagree on one case: a `LAME` tag whose CRC is wrong.** symphonia's demuxer then drops the whole tag. ffmpeg uses it. symphonia checks the CRC only for the `LAME` encoder string (or a frame with the protection bit set), never for Lavc or Lavf. It accepts a CRC of 0.

**The definition (`src/cp1.rs`)**, proposed for crate-record.md 3.5:
- cp1 = the plain decode, with **our own cut**: the LAME delay plus 529 at the start and the padding less 529 at the end, whenever the LAME extension's encoder string starts `LAME`, `Lavc` or `Lavf`, **whatever its CRC says**. Otherwise nothing is cut.
- This is ffmpeg's behaviour, and it is exact on every fixture.
- Because it is our rule, not a decoder's setting, cp1 does not move when symphonia is upgraded or replaced. It can also be worked out from the file's head bytes alone: `plain_to_cp1`, `all_frames_to_cp1`.

**On the user's files (read-only, head bytes only).** I ran a census of the 213 MP3s of the Traktor test copy (`C:\Users\nosta\HarvestaTestAudio`):

| Class | Files | Cut | Traktor offset |
|---|---|---|---|
| b, LAME | 202 | 1105 | +2257 frames |
| c, Lavc | 5 | 1105 | +2257 frames |
| a, no tag frame | 6 | 0 | 0 |

- The size and modified time were unchanged on all 213 files.
- These counts are exactly those in reference/parity/grid-sync-verify.md. So the Traktor profile below covers every class that was measured there: a median of 50.9 ms, against the 51.18 ms the model predicts.

## 2. The MP3 offset is per file, not per class

- **Spec 7.3 models the MP3 offset as one frame (1152) per class.** The measurement and Traktor's numbers show that it is the sum of two things:
  - the tag frame (1152, or 576 for MPEG 2), if the app counts it;
  - the file's own codec cut (its LAME delay plus 529, usually 1105), if the app keeps it.
- Traktor does both: +2257 frames for a 44.1 kHz class b file, +1681 for MPEG 2, +1152 for an Info frame with no extension, and 0 for class a.
- So a profile names its app's **timeline** instead of a `counts_info_frame` flag: `cp1`, `plain`, `all_frames` (Traktor) or `symphonia_gapless`. The file's head gives the lengths. `extra_offset_frames.<class>` keeps the spec's per-class constant for anything else, such as Serato's.
- The relation is `app frames = cp1 frames + offset(file)`.
- The facts it needs are kept on the record: `mp3_class`, `mp3_info_frame`, and `mp3_lame` as JSON with the encoder, delay, padding, CRC and protection bit. So export never needs the file.

**Profiles** (data files in `profiles/`):

| Profile | Timeline | Unit / rounding | Confidence |
|---|---|---|---|
| `traktor-4` | all frames | ms, 6 decimals | measured (grid-sync-verify.md, 198 tagged and 9 untagged files) |
| `harvesta1` | all frames | seconds, 6 decimals | measured (Harvesta 1 decodes as Traktor plays since `Timeline::Traktor`) |
| `harvesta1-gapless` | symphonia gapless | seconds, 6 decimals | measured (here). For libraries written before `Timeline::Traktor` |
| `serato-published` | cp1, minus 1152 for b and c | ms, whole | published (Mixxx's constant, relative to Mixxx's decoder, **not checked against cp1**) |
| `rekordbox-xml`, `virtualdj`, `mixxx` | cp1 (no offset) | seconds / seconds / doubled samples | unverified: the report must say so |
| `combine` | cp1 | samples | the standard itself |

## 3. What the crate does

| Part | What |
|---|---|
| `units` | An app's number as text, to and from frames on that app's timeline. Units: ms, seconds, samples, Mixxx's doubled samples, 1/150 s, float32 seconds and beats (on the grid). Roundings: whole ms, six decimals, float32 and integer. Six decimals of ms or seconds round-trip every frame exactly at 44.1 and 48 kHz, up to an hour |
| `grid` | Anchors (frame, beat that may be negative, bpm, beat in bar), packed into a 21-byte-per-anchor blob (`CPG1`). Beat-to-frame and frame-to-beat. Order and tempo checks. A constant grid is stored inline (`first_frame`) |
| `blobs` | A hash-named, immutable store beside the library (`blobs/ab/abcd...`). It writes to a temporary name and renames, stores identical bytes once, and rejects a damaged blob on read |
| `store` | Import of a cue or a grid. The text is converted with the profile's unit and this file's offset; the origin row keeps the text exactly, with the slot base, class, profile, offset and decoder, and a raw copy as a blob. Export to the same profile writes the kept text and raw bytes back while the value is unedited; otherwise it converts, with the destination's rounding, offset and slot base. Changing the grid never moves cues; it raises `grid_rev`. A missing file's cues are kept `pending` with their text and converted by `resolve_pending` once the file is found |
| `offset` | The V2-082 core. A preview of every change (cues, loop ends, grid) that writes nothing. Apply shifts cues and grid together in one transaction. Steps of ±1 and ±10 ms in frames at the song's own rate. One offset in ms for a whole import, each song at its own rate. Undo is the opposite shift |

## 4. Tests

| Test | What it proves |
|---|---|
| `units_round_trip_and_round_as_the_app_does` | Exact round trips for ms and seconds at six decimals, samples and doubled samples, at 44.1 and 48 kHz up to an hour. Whole ms, 1/150 s and float32 stay within their rounding. Beats need the grid. NaN is refused |
| `mp3_heads_classes_and_the_offset_of_each_timeline` | Synthetic heads of every class, MPEG 1 and 2: the class, the cp1 cut (all LAME/Lavc tags whatever the CRC; not `L3.9`; none without a tag), symphonia's rule, and every profile's offset (Traktor 2257, 2257, 1681, 1152, 0) |
| `every_profile_file_loads` | All 8 profiles parse. A bad unit or confidence is refused |
| `the_cp1_decode_starts_and_ends_where_the_measurement_says` | The 27 fixtures decoded on cp1: lag 0 and the source's exact length for every tagged file (bad CRCs included), -100 for the patched delay, +1105 without a delay |
| `a_traktor_cue_comes_back_exactly_and_an_edited_one_converts` | `61234.567891` ms and its raw NML element come back unchanged. Moved 10 ms, it exports converted. Moved back, it is unedited again and its kept text goes out |
| `origins_keep_each_apps_text_exactly` | rekordbox, Serato, Mixxx, Harvesta 1 and VirtualDJ (slot base 1): each value back exactly, the slot counted from 0 in the record, and each converted to Serato's whole ms, with both offsets, within half a millisecond |
| `a_grid_packs_counts_beats_and_never_moves_the_cues` | A per-beat grid of 10,000 anchors round-trips (210,008 bytes). Beats and frames are inverse. Setting a grid raises `grid_rev` and leaves the cue where it was. A Traktor grid comes back exactly and converts once edited |
| `the_offset_tool_previews_applies_and_undoes` | The preview lists 4 changes and writes nothing. Apply moves cues, loop end and grid by 441 frames (10 ms), raises `grid_rev` and marks 4 origins edited. Undo restores everything, marks none edited, and exports the kept text again |
| `one_offset_for_a_whole_import` | -10 ms on one import: its 44.1 kHz song moves -441 frames and its 48 kHz song -480. A song of another import is untouched |
| `cues_of_a_missing_file_wait_for_it` | Pending with no position. Back to Traktor from the kept text; to another app refused; the offset tool refused. Once found, the cue is converted with its own offset (2257) |
| `blobs_are_kept_once_and_checked` | Identical bytes make one blob. A changed file is reported as damaged. A missing one is an error |

## 5. Findings for crate-record.md

1. **cp1 is our rule, not a decoder setting** (section 1). Proposal: replace the cp1 sentence in 3.5 with the definition above, and store `decoder_id` as `symphonia-0.6.1` for the plain decode. The only file kind where Harvesta 1's older gapless decode and cp1 differ is a `LAME` tag with a bad CRC (25 ms).
2. **C5's LAME CRC check was wrong outside MPEG 1 stereo.** The tag CRC covers the frame from its first byte up to the CRC field. That is 190 bytes only for MPEG 1 stereo with every Xing field. C5 assumed 190 always, so a genuine LAME file in MPEG 2, or in mono, was classed c. Fixed in C5, whose tests pass.
   - **Open:** 4 of the 134 MP3s in C5's sample of the music copy were class c "bad CRC". Some may be mono files that are really class b. Telling which needs a head-bytes-only re-read of those files in carbon-music-stage, which is beyond the "hashes only" rule there. It is Packaging's call.
3. **The MP3 offset is per file** (section 2). Proposal: in 7.3, replace `counts_info_frame[class]` with `timeline` (cp1, plain, all frames, symphonia gapless) and keep `extra_offset_frames[class]`.
4. **`edited_since` should be derived, not stored as a flag that only goes on.** A value is edited when it no longer equals what its origin converts to. Then undoing an offset, or moving a cue back, makes it export its kept text again with no extra bookkeeping. The column stays as a cache, refreshed on every change.
5. **Loop ends need an origin row of their own** (`cue_end:<uid>`), because 3.8's `target` names one value. Proposal: add that target kind to 3.8.
6. **Harvesta 1 has two timelines for C9.** Cues set in builds before `Timeline::Traktor` are on the gapless timeline (51 ms early on tagged MP3s). Cues imported from Traktor, and everything since, are on Traktor's. C9 must know which build wrote each value, or else treat Harvesta 1's own cues as `harvesta1` and report the risk.
7. **The Serato and other starting values are unverified against cp1.** The Mixxx constant is relative to Mixxx's decoder. The MP3 test set (8.3, "MP3 classes") is the only way to settle them. The adapters' reports must carry the confidence.

## 6. Not built here

- Variable-grid import from apps that have one, Serato's float32 grid read path, and Flip rows. Only the units are ready.
- The file form (T23), the screen for the offset tool, and the copy-cues-between-songs offset (T20).
- A grid of a missing file (only cues wait as pending here).
