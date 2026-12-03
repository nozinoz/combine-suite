# Crate T12: Harvesta 1 library reader and dry-run report (V2-C2)

This is task T12 of [crate-record.md](crate-record.md), built against sections 6.2–6.5.
- Built and run by DEV2 on 14 Nov 2026, on the mini PC.
- Reader: an independent Rust program with no crates, written from the format, not from Harvesta 1's code. Code, fixtures and full outputs are outside the repo, in `C:\Claude\ArtCraft\v2-measure\c2-library-reader\` (`src\main.rs`, `make_fixture.py`, `out\*\dry-run-report.md` and `dry-run-detail.tsv`).
- How it ran: below-normal priority, with no Harvesta 1 running.
- What it wrote: only its report.

## 1. What was read

| Input | What it is |
|---|---|
| `input\minipc-appdata` | A copy of the mini PC's own Harvesta 1 data folder (`%APPDATA%\Harvesta`). The copy is hash-checked: `collection.txt` sha256 `4dc9b8e1…`. The copy took `collection.txt` and `.bak`, `analysis.tsv`, `browser.txt`, `settings.txt`, `History\`, `Backup\`, `Stripes\`, `Analysis\`. The live folder was only read. |
| Audio files the collection points at | Opened read-only to read their header: sample rate, MP3 Info frame and LAME tag. Nothing in them was changed. |
| `input\synthetic-full` | A made-up v1 folder that uses every record type and field v1 writes, plus the faults the report must catch (section 3). Synthetic data only. |
| `input\synthetic-recover` | A truncated `collection.txt` (no `END` line) next to a whole `.bak`. |

The format was taken from the v1 code, through a written description (writer and parser line numbers). The reader is independent of that code. Two checks show it agrees with v1:
- On the real copy, all 120 `.analysis` file names equal 64-bit FNV-1a of the path written inside them.
- The cue, gridm and escaping rules round-trip the v1 test lines.

## 2. The real library (mini PC copy)

| Item | Count |
|---|---|
| Track lines | 24 |
| Songs | 20 (4 built-in demos are not carried) |
| Songs' files present now | 20 of 20: 15 MP3, 3 WAV, 2 FLAC |
| MP3 by class | a 4, b 9, c 2. LAME encoder delay 576 on every LAME file |
| Grids | 2 single anchors (`grid`); no `gridm`, no cues, no loops |
| Positions to convert | 2. All convert: each file's rate was read |
| Playlists | 1, the Preparation list (`PREP`), empty. No folders or smartlists |
| History | 1 gig, 2 plays. One play is of a demo, so it is not carried |
| Flags | a (analysed) 10, c (has cover) 11, p (played) 1 |
| Analysis files | 120: 2 match a song, 118 are orphans |
| Stripes | 38: 9 match a song |
| Stems | none |
| Collection backups | 1 |
| Read time | 168 ms, mostly the audio headers |
| Warnings | none |
| Verdict | Safe to migrate |

**Per item.** `dry-run-detail.tsv` has one row per song field, flag, grid anchor, cue, playlist, playlist item, rule, play, gig, analysis file, stripe, stem cache and other file. Each row gives where it goes in Crate and its outcome: **map**, **convert** (seconds to frames at the file's rate), **pending** (file or rate not known: kept in seconds), **not carried**, or **warn**. It stays in the private folder because it lists the user's own file names.

## 3. The synthetic library: every case

| Case planted | Reported as |
|---|---|
| 9 cue items of all 6 types, hot cues 1–3, a loop on hot slot 3, a named cue with a percent-encoded comma | Cue 4, Fade-In 1, Fade-Out 1, Load 1, Grid 1, Loop 1. Hot cues 3, loops 1. Names decoded ("Drop, big") |
| A grid-type cue at the same place as the grid anchor | De-duplicated within 1 ms; the original is kept in the origin (6.3) |
| `gridm` with 2 markers (124 → 126 BPM) | 2 anchors, converted at 44.1 kHz (the file exists) |
| A hot cue in slot 9 | Warning. It maps as a memory cue, because v1 itself reads slots outside 0–7 as none |
| A cue item of type 7 | Warning: unreadable item (v1 skips it too); kept in the raw origin |
| An unknown track field (`mystery=1`) and an unknown line kind (`Z`) | Warnings: kept in the raw collection blob |
| The same file written twice (`D:\Gone\…` and `d:\gone\…` in other case) | Warning: duplicate path |
| Songs whose files are missing | Their 2 positions are pending, kept as seconds (6.3 point 4) |
| Folder, playlist, smartlist (match all, 3 rules), Preparation, a node whose parent doesn't exist | 1 folder, 3 playlists, 1 smartlist. The orphan node is placed at the root (as v1). Preparation is marked |
| Playlist items: a repeat, a demo, a path with no track line | A repeat is kept. The demo is not carried. The path with no track line gets a placeholder record in state missing (warning) |
| A smartlist rule on an unknown field ("Mood") | Warning: kept as raw text in `extra` (v1 drops it) |
| A history file and a leftover `history_live.part` | 2 gigs, 3 plays. The live part is read as a gig that ended in a crash. The demo play is not carried |
| An analysis file whose name isn't its path's hash; one not whole; one for a path not in the collection | 3 warnings; the good one maps |
| A stripe of 1601 bytes; a stripe matching no song | Warnings |
| A stem cache with `stems.txt` | Registered as external, left in place, with its size |
| A `cover=` that points nowhere; flags `x` and `f` | The cover is a warning. `x` maps to cover removed, `f` to state unreadable |
| A truncated `collection.txt` and a whole `.bak` | The `.bak` is used, and the report says why ("version 2 file has no END line"). This is v1's own recovery order (6.2) |

## 4. Findings for the spec

1. **Orphan caches are the norm, not an exception.**
   - What was found: 118 of 120 analysis files and 29 of 38 stripes on the mini PC belong to no song in the collection. They are temp files from test runs and songs browsed but never added.
   - Proposal: the report counts them in one line and does not list each one on screen (the detail file still lists them). The migration does not import them; analysis for those paths is made again if the song is added.
2. **Most analysed songs have no `.analysis` file.** 8 of the 10 songs flagged `a` have none, because they were analysed before that cache existed (rc.41).
   - Their BPM and key come from the track line: the value the user saw, which is right.
   - But `grid_auto`, the analysis's own grid that Reset Grid goes back to, is not known for them.
   - Proposal: record `grid_auto` as "not known" and fill it by re-analysis in the background, never by copying the user's grid.
3. **The hot slot out of range.** v1 reads a slot outside 0–7 as none, so such a cue is a memory cue in v1 too. Mapping it as a memory cue, with a warning, keeps what the user sees. This is a small decision for the spec: 6.5 lists it as a warning, and this report does that.
4. **MP3 classes.** The real library has all three classes (a 4, b 9, c 2). Every LAME tag had delay 576.
   - The reader now has what 6.3 needs per file: the rate, the class and the LAME delay and padding.
   - The final cp1 offset per class is not computed here. It must be the number `reference/parity/grid-sync-verify.md` measured, and checking that against a real cue needs T13's no-loss test.
5. **ID3 tags with cover art can be over 256 KB.** A first version that read only the first 256 KB missed the first frame of 3 MP3s. The reader seeks past the ID3 tag; T12's real code must do the same.
6. **Newer versions.** v1 itself parses a header number above 2 as version 2. The reader follows 6.2 instead: it reads a newer file for the report, but says the migration refuses it.
7. **Speed.** The collection parse is under 5 ms. The header probe of 20 files took most of the 168 ms. A 10,000-song library would be dominated by probing, about 1–2 minutes on a slow disk; show progress.

## 5. Not done here

- **The migration commit (T13).** No Crate library is made, and there is no proof of no loss yet (6.6: export, diff, smartlist evaluation).
- **A bigger real collection.** The mini PC's has 20 songs and no cues. A copy of the gig laptop's collection would exercise cues, loops, playlists and smartlists at scale. The user's OK is needed to copy it, so that was not done here.
- **Rates for AIFF and M4A** are not read yet (none are in this library); such songs would show as pending.
- **Covers** are only checked for presence, not copied (they would go to `art\`).
