# V2-C10 results: the Serato tag codec bench-off (Crate plan slice S7)

Measured 16 Nov 2026 on the mini PC by DEV2, from `C:\Claude\ArtCraft\v2-measure\c10\` (a standalone crate with no dependencies, outside the repo; `SOURCES.txt` there lists what each file was written from). Nothing in `app/`, nothing merged into main or v1.1, nothing through release.ps1. No tag was written and no music file was touched.

## Candidates

| | What it is | Written from |
|---|---|---|
| **port** | Mixxx's Serato readers (`Markers_`, `Markers2`, `BeatGrid`) ported to Rust, keeping Mixxx's strictness and magic-value checks | Mixxx `src/track/serato/{markers,markers2,beatgrid,tags}.cpp` and the container glue (GPL-2.0-or-later). Done by a Sonnet subagent that read that code |
| **clean** | A clean-room reader | A separate subagent that was **forbidden** to read anything under `vendor-src`, except the fixture bytes. It used the format facts F10/F11 in `crate-record.md`, the fixtures, and its own knowledge of the public Serato tag notes. Its header lists what it used |

Note on "clean": the subagent never saw Mixxx's code or tests, but the **fixtures are Mixxx's** (it read their bytes). That is clean enough for a measurement; whether it is clean enough in the legal sense is counsel's call.

## 1. Mixxx's own fixtures (41 files: mp3, flac, mp4, ogg × markers2, markers_, beatgrid)

- Both candidates accept **all 41**.
- **37 of 41 give identical results**, field by field (track colour, BPM lock, every cue's index, position, colour and label, every loop's start, end, colour, lock and label, the raw bytes of unknown entries such as FLIP, every `Markers_` slot, every grid marker and the footer byte).
- The other 4 (`mp4/markers_/*`) differ in one representation only: the port keeps the stored sentinel `0xFFFFFFFF` as `Some(4294967295)` for an unset position; the clean reader returns `None`. Both decode the same bytes.
- The port's own tests check values taken from Mixxx's tests (cue index 1 at 4096 ms colour cc0000 "Test"; loop 33752069 to 101124105 locked; Markers_ positions 218456 and 60004; BPM lock; FLIP kept). The clean reader gets the same values.
- Container layouts found: MP3 `Markers2` is `01 01` plus LF-wrapped base64; FLAC and MP4 wrap the base64 of `application/octet-stream\0\0<name>\0` plus the GEOB-style data; Ogg is the inner base64 alone. `Markers_` has two entry layouts: 22-byte (7-bit packed positions) in MP3 and 19-byte (plain big-endian, `0xFFFFFFFF` unset) in MP4.

## 2. Speed (3000 parses of each fixture, release build)

| | all 41 fixtures, one pass | largest case (93 KB `Markers2` with very long names) | a typical 470-byte `Markers2` |
|---|---|---|---|
| port | 594 µs | 220 to 284 µs | about 1.4 µs |
| clean | 624 µs | 29 to 502 µs | about 1.3 µs |

A tie: both read a track's three tags in a few microseconds, so speed does not decide this (a 3000-track library is about 10 ms).

## 3. Malformed input (65,260 inputs: every truncation and 3 single-byte changes at every position of the small fixtures)

- **No panic** in either candidate.
- They disagree about accept or reject on 12,404 of them (19 %), in both directions (truncated: the port accepts and clean rejects 731, the reverse 464; one byte changed: 6,317 and 4,892). Mixxx's parser leans on Qt's lenient base64 and accepts some truncated tags; the clean reader returns an error for a truncated entry. For a library tool that rewrites tags, rejecting a truncated entry is the safer side, but neither is "right": Serato's own behaviour on damaged tags is unknown.

## 4. The user's own files (read only)

Of the 714 music files in `carbon-music-stage` (327 FLAC, 321 MP3, 57 WAV, 9 M4A; `carbon-music-1115` holds 326 files and none with Serato tags) **one** carries Serato tags: `legacy mixtape/09. Miguel Migs - Lionels Jam23.mp3`. Both candidates parse its tags and give identical results: `Markers_` 14 slots (all identical), `Markers2` with no cues and no loops, track colour ffffff, BPM lock off, and a `BeatGrid` with one terminal marker at 0.2214 s, 124.01 BPM. So the real-file check confirms the readers on one plain file, not on cues or loops, which the user's copies do not contain.

Not covered by Mixxx or by either reader: `Serato Overview` (3,842 bytes here), `Analysis`, `Autotags`, `Offsets_` (27,499 bytes) and `VidAssoc`. They stay as raw bytes.

## Result and recommendation

- Correctness: equal on every Mixxx fixture and on the one real file; the clean reader has the better unset-position representation.
- Speed: equal.
- Licence: the clean reader carries no Mixxx code; the port is GPL-2.0-or-later code.
- Under the best-of-breed rule (ties go to in-house) **the clean-room reader is the S7 candidate**. Before it is adopted the following are still needed: a Serato-written file with real cues and loops from the user's own Serato (the user has none in these copies), AIFF, and a decision on strictness for damaged tags.
- Caveat: both candidates agree on Mixxx's fixtures, which Mixxx itself wrote tests for; no Serato-made ground truth exists here.

## Ledger flag

| vendor | what | file | date | agreement |
|---|---|---|---|---|
| Mixxx | Serato tag codec read and ported (`Markers_`, `Markers2`, `BeatGrid`, container glue), in `c10/src/port.rs`, standalone, never in a Harvesta build | `src/track/serato/{markers,markers2,beatgrid,tags}.cpp`, `src/track/taglib/trackmetadata_{id3v2,mp4,xiph}.cpp` | 2026-11-16 | Mixxx (as reported by the user); GPL-2.0-or-later |
| Mixxx | Test fixtures read (bytes only) by the clean-room candidate | `src/test/serato/data/**` | 2026-11-16 | Mixxx; GPL-2.0-or-later |
