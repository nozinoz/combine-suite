# HV-169 notes: what is known of Traktor's first grid marker and beat 1

Kept for HV-169 (a reliable first downbeat; release not yet chosen) from the HV-166 and HV-168 work. There is no HV-169 work beyond these notes until its release is chosen. DEV3 adds each new Traktor finding here as it arrives, from V2.0 REQ's desk REA (questions B1 to B4) and from any watch-it run.

## Known now

| Finding | Source | Confidence |
|---|---|---|
| On tracks with a hard kick at the start, Traktor's first AutoGrid marker sits about 0.5 to 1.5 ms after the start of the first hit. On tagged MP3s, Traktor's timeline also starts about 51 ms before the gapless decode, so allow for that offset when comparing. | `reference/parity/grid-sync-verify.md` (85 tagged MP3s; 217 analysed tracks, one AutoGrid marker each) | high, measured |
| AutoGrid writes one marker per track. Harvesta's import reads exactly one. | grid-sync-verify.md, `parse_nml_collection` | high |
| Strings in Traktor 4.4.1 that point at the code: `onTrackAutoGrid` (the handler run on AutoGrid), `Browser.BPM.AutoGrid`, `Loading.Advanced.CueToMarker` ("Initially cue to Load Marker"), `AVTransportLoadMarker` | `Traktor Pro 4.exe`, strings only (file offsets in `reference/parity/rea/ledger-rows-hv168.md`) | high that they exist; behaviour unknown |
| The manual ties "Initially cue to Load Marker" only to an existing Load marker. It says nothing about where AutoGrid puts beat 1 when a song has a pickup or a silent intro. | TP4 manual, about lines 2529-2533 and 6738 | medium |

From V2.0 REQ's desk REA (dd4de7b8 on branch v0.5, `reference/parity/rea/hv166-168-traktor-cue-load.md`), high confidence:
- `Loading.Advanced.CueToMarker` is a plain boolean (loader `FUN_1405367f0`, byte 6; registry `FUN_140c04fe0`).
- `TraktorApp::onTrackAutoGrid` exists, but its code was not reached, so how AutoGrid picks beat 1 is still unknown.
- `AVTransportLoadMarker` is only a preference-page name.
The Carbon run (Block 1, HV-169 row) is now the main source.

## Not known yet (needed for HV-169)

- How AutoGrid chooses beat 1 when a song has a **pickup** (sound ¼ to ¾ beat before the downbeat): is the first marker on the first sound or on the downbeat? (HV-166 B3)
- With a **silent intro**, does the first marker skip the silence? (B2)
- Whether AutoGrid looks for the **bar phase** (the downbeat) at all, or only for the first beat.

Sources that would answer these:
- V2.0 REQ's desk REA of `onTrackAutoGrid` and its callers;
- the watch-it run, which loads the synthetic P¼, P½, P¾, SIL and HARD tracks and reads the first marker.

## The Carbon window, 2026-11-17 (observed)

Traktor 4.4.1's AutoGrid markers, from its `collection.nml` after analysis. The times are in ms, and the true beats of the synthetic tracks are known:

| Track | True downbeat | Traktor marker | Where the marker is | Bar phase |
|---|---|---|---|---|
| HARD (kick at 0) | 0 | 1404.8 | 3 beats in | wrong |
| P25 (pickup ¼ beat before) | 2000 | 124.3 | 4 beats before the downbeat, in silence | right |
| P50 (pickup ½ beat before) | 2000 | 593.1 | 3 beats before, in silence | wrong |
| P75 (pickup ¾ beat before) | 2000 | 124.5 | 4 beats before, in silence | right |
| SIL (8 s silence) | 8000 | 967.9 | 15 beats before, in silence | wrong |
| I20 (20 s beatless intro) | 20000 | 1249.3 | 40 beats before | right |
| I40 (40 s beatless intro) | 40000 | 1092.8 | 83 beats before | wrong |

- Traktor's marker is a grid position within the first ~1.5 s of the file, extrapolated back. It is **not** the first sound and **not** a detected downbeat; it is right on the bar in 3 of 7 cases.
- On load (Initially cue to Load Marker on, no Load marker), Traktor and rekordbox both put the playhead at **0:00**.
- rekordbox puts bar 1 on the true downbeat for all three pickups, and extends the grid back through the intros.
- **For HV-169's "never worse than Traktor":** on this set, Traktor's bar phase is right 3 times in 7.

## The user's HV-166 decisions (2026-11-17, relayed by Packaging)

- **Q1 = B:** cue to the nearest grid beat to the first sound. A pickup under ½ beat is accepted as skipped.
- **Q2 = A:** with SNAP off, a song loads at its first sound.

For HV-169, this means the load position follows the grid. A wrong first downbeat would therefore show up as a wrong load position too.
