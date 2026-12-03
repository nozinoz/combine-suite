# A3: audio and memory (DEV4, 25 Nov 2026; reading and arithmetic from the code, plus tonight's measurements; no product change)
Not measured: a loaded deck's resident memory. The soak run with `--load` on the mini PC showed the same 223 MB working set with and without a song, and the log has no load line, so I could not confirm the load happened; I do not report that figure. The numbers below are computed from the types in the code (bytes per frame) and are labelled so.

## What a deck holds (computed)
| Item | Where | Size | Note |
|---|---|---|---|
| The decoded song, interleaved stereo f32 | `Track.data`, `track.rs:151` | 8 bytes per frame: 5 min at 44.1 kHz = 106 MB; 10 min = 212 MB (48 kHz: 230 MB) | the whole song, at the file's own rate (no resample copy kept) |
| Songs over 10 minutes | `STREAM_OVER_SECS = 600`, `stream.rs:22`, `Track.stream` | a window of 45 to 120 s in memory, the rest read from the file | HV-144: bounded per deck (about 60 to 120 MB at 44.1 kHz) |
| So four decks | | at most 4 x 212 MB = 850 MB (all four songs just under 10 min) | the worst case for plain decks; typical 4 x 5 min = 425 MB |
| Waveform and stripe | `Track.wave` (6 f32 per hop), `stripe::of` | small next to the audio (a few MB); not sized | cached per track |
| Stem deck | 4 stems per song | about 4 x the song (424 MB for 5 min) | by the same arithmetic, if the stems are decoded whole (not read in this pass) |
| A Loop Deck lane's recording | `looprec.rs:371`: three buffers (record, undo, redo), `capacity_for` = beats at the tempo plus 1/8, 8 bytes a frame | 8 beats at 120 BPM, 48 kHz: 192,000 frames, 1.5 MB per buffer, 4.6 MB per loop; 32 beats at 80 BPM: 27.6 MB per loop; 8 lanes worst case about 220 MB | made at the Record press on the UI thread, not on the audio thread; kept after a clear |
| Per-lane key-lock engine, block buffer | `LoopRec::clocked_for`, `looprec.rs:349` | a block buffer (`MAX_BLOCK`) and a `Keylock` per lane | not sized |

## The separation child holds over 3 GB for a 5-minute song (measured tonight, both thread counts)
Reading of the code (`stems.rs:1524` to `1565`): the song (106 MB), the model-rate input copy (about 106 MB, dropped after the separation), the four model-rate stems (4 x 106 MB = 424 MB) kept whole in memory, the model session (dropped before the store phase, `stems.rs:1524` block), then in `store_stems`: four resampled copies back to the song rate (another 424 MB, `back`), the "other" stem built from the song (`stems.rs:1561`, another 106 MB), and the FLAC write of each stem. At the first segment the child held 1.1 GB; at the peak over 3.1 GB. Which phase holds the peak was not sampled (it needs a third run with phase marks; the rough sum fits the store phase plus FLAC working buffers, but that is arithmetic, not a reading).
- Lever: write each stem as soon as it is resampled and then free it (resample one, FLAC it, drop it), so the store phase holds one stem at a time instead of four plus four. Saving: estimated 0.8 to 1.3 GB at the peak (about 424 MB of resampled copies and the model-rate stems, held in turn). Cost S to M (`store_stems`, `write_cache`, the "other" stem is built from the other three, so it must go last or be computed in chunks). Risk: the cache entry must stay all-or-nothing (a half-written set must not look complete: `cached()` (`stems.rs:804`) requires `stems.txt`, so it must stay the last file written; whether it is today was not checked). Function touched: the separation store only; the sound is unchanged.
- Lever: do not hold the model-rate stems whole: resample each window as it is made (a streaming resample per window). Saving: the other 424 MB. Cost M (windows overlap, `stems.rs separate`). Risk: the resampler's edges between windows.
- A 10-minute song roughly doubles all of it (about 6 GB): on the Yoga's RAM this decides whether a long song can be separated at all while decks play. Not measured; it is arithmetic on the above.

## Copies on load
`deck.track` is an `Arc<Track>` (`engine.rs:128`): the UI, the engine and the stripe share one buffer; no per-thread copy of the audio was found in the load path I read. The loop store and the loop recorder keep their own buffers (above). Not read in this pass: the library's analysis cache, the stripe cache's total size on a big library (A4), and the decode path's temporary buffers while loading (track.rs `load_file_quiet`).

## Budgets this suggests (proposal, with the table in the CPU note)
Memory per plain deck at most 8 bytes x frames of the song, plus 5 % (tests: `Engine::footprint`-style accounting for a synthetic 5-minute track); the separation child at most 2 GB for a 5-minute song once the store phase works one stem at a time (measured at the candidate gate by the working set, sampled every second).
