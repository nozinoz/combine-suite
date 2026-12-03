# Mixxx best-of-breed sweep: S10 library formats, S11 controllers

Date 2026-11-15. Read-only pass over `C:\Claude\ArtCraft\vendor-src\mixxx` (Mixxx 2.7-alpha shallow clone) against Harvesta (`app/src/collection.rs`, `library.rs`, `nistem.rs`, `tags.rs`, `controllers.rs`, `midi.rs`, `keyboard.rs`, `reference/parity/nml-import.md`, `x1mk1-*.md`, the Crate and script-host specs). Nothing was built, run or copied. Pseudo-code below is mine. Rule applied: the best measured result wins; effort never rules a candidate out.

## 0. Licence facts (all Mixxx paths relative to the clone root)

- **No file in `src/`, `res/controllers/` or `lib/rekordbox-metadata/*.cpp` carries a licence header or an SPDX line.** I checked the ones named below. The only licence statement is project-level: `LICENSE` says GPL, "version 2 of the License, or (at your option) any later version", while `COPYING` and `README.md` say "version 2" / "GPLv2". So the per-file answer is: **GPL-2.0-or-later by `LICENSE` wording, ambiguous against `COPYING`; nothing is "GPL-2.0-only" by header.** The contract manager should settle which wording the agreement uses. Third-party test file `src/test/stems/.../trance_AAC_256kbps_VBR.stem.mp4` mentions "spdx" in its metadata only.
- **Exceptions that are not GPL:**
  - `lib/rekordbox-metadata/rekordbox_pdb.ksy` and `rekordbox_anlz.ksy`: `license: EPL-1.0` (declared inside the file). The generated `.cpp/.h` say only "generated file".
  - `lib/kaitai`: MIT.
  - `lib/mp3guessenc-0.27.4`: LGPL-2.1-or-later (file header).
  - `res/controllers/lodash.mixxx.js`: not checked (lodash is MIT upstream).
  - libdjinterop (Engine DJ writer) is **not in the tree**: `CMakeLists.txt` line about 3310 fetches tag 0.27.1 from GitHub. Its licence was not verified.
- Mapping files (`*.midi.xml`, `*-scripts.js`) have an author line in the XML `<info>` block and no licence.

## 1. S10: library formats

### 1.1 Summary table

| Format | Mixxx files | Direction | Fields | Harvesta today | Likely best |
|---|---|---|---|---|---|
| Traktor NML | `src/library/traktor/traktorfeature.cpp` (727 lines): `importLibrary`, `parseTrack`, `parsePlaylists`, `parsePlaylistEntries` | read only | track tags, key, rating, BPM, location, playlists. **No cues, grids, loops, gain, lock** | `collection.rs::parse_nml_collection` (+ `nml_text` writer) | **Harvesta** |
| rekordbox USB `export.pdb` | `src/library/rekordbox/rekordboxfeature.cpp` (1647): `findRekordboxPdbPath`, `parseDeviceDB`, `findRekordboxDevices`; generated `lib/rekordbox-metadata/rekordbox_pdb.{ksy,cpp,h}` | read only | tracks, keys, genres, artists, albums, playlist tree, playlist entries. **History rows not read, colours/labels/artwork tables not read** | nothing (spec plans rekordcrate, MPL-2.0) | needs a bench (Mixxx/ksy vs rekordcrate vs ours) |
| rekordbox ANLZ `.DAT/.EXT` | same file: `readAnalyze`; `lib/rekordbox-metadata/rekordbox_anlz.{ksy,cpp,h}` | read only | beat grid, memory cues, hot cues, loops, cue colour and comment (PCP2/extended tag). **No waveforms, no `.2EX`** | nothing | bench |
| rekordbox `master.db` | none | none | none | spec: encrypted, not touched, use XML | nobody has it; no Mixxx help |
| Serato `database V2` + crates | `src/library/serato/seratofeature.cpp` (1133): `parseTrack`, `parseCrate`, `parseCrateTrackPath`, `parseDatabase`; `seratoplaylistmodel.cpp` | read only | 20 track fields (below). `.scrate` filter constant exists but is **not read** | nothing | bench |
| Serato file tags (GEOB / MP4 atoms / Xiph) | `src/track/serato/{tags,markers,markers2,beatgrid,color,cueinfoimporter,beatsimporter}.cpp` (3291 lines) + glue in `src/track/taglib/trackmetadata_{id3v2,mp4,xiph}.cpp` | **read and write** | `Serato Markers_`, `Serato Markers2`, `Serato BeatGrid`. **No Overview, no Autotags, no Analysis, no VidAssoc** | nothing | **Mixxx** (only complete open reader/writer I found; bench to confirm) |
| Engine DJ / Engine Prime | `src/library/export/engineprimeexportjob.cpp` (829) over libdjinterop | **write** | beat grid, hot cues (8), loops (8), main cue, key, waveform, crates | nothing | ours does not exist; Mixxx is the only candidate. Needs libdjinterop (external) |
| M3U/PLS/CSV | `parserm3u/pls/csv.cpp` | read, and write for playlists | paths | `collection.rs::m3u_text`, `parse_m3u` | tie; not worth a bench |
| rekordbox XML, Traktor NML playlist export | none in Mixxx | n/a | n/a | `collection.rs::rekordbox_xml`, `nml_text` (writers) | **Harvesta** (Mixxx has no equivalent) |

### 1.2 Traktor NML (S10-a)

**Mixxx.** `parseTrack` reads: ENTRY TITLE, ARTIST; ALBUM TITLE and TRACK; LOCATION VOLUME/DIR/FILE (Traktor `/:` separators converted, drive letter or `/Volumes/` prefix); INFO KEY, BITRATE (divided by 1000), PLAYTIME, GENRE, RELEASE_DATE, COMMENT, RANKING (divided by 51, same as ours); TEMPO BPM; MUSICAL_KEY VALUE (0-23, same numbering as ours). `parsePlaylists` walks NODE TYPE FOLDER/PLAYLIST and `parsePlaylistEntries` PRIMARYKEY TYPE TRACK. It writes the result into temporary SQL tables each session. Mixxx's own bug tracker has Traktor cue and grid import as an open wishlist item (ref in `reference/research/v2/mixxx.md`).

**Harvesta.** `nml-import.md` and `parse_nml_collection` cover everything Mixxx does plus: CUE_V2 types 0-5 with hotcue slot, loops, grid markers with BPM, LOCK, PERCEIVED_DB / ANALYZED_DB gain, play count, last played, import date, lyrics, remixer, producer, and the Traktor MP3 start-of-file timeline (51.2 ms) that decides where imported markers land. 267-track real collection, 244 cue points, tests `collection::tests::nml_*`.

**Verdict.** Harvesta wins on every field. Mixxx adds nothing to reading. One detail worth checking, not copying: Mixxx's `/:` and macOS volume handling; ours already handles Windows. **Skip.** Port estimate 0 days. A bench is pointless because Mixxx reads a strict subset; a correctness test is only "ours reads all Mixxx's fields identically" on the 267-track file: pass margin 100% of fields equal, which the existing tests already imply.

### 1.3 rekordbox USB export (S10-b)

**Mixxx functions.**
- `findRekordboxPdbPath`: tries `PIONEER/rekordbox/export.pdb` (FAT32/exFAT) then `.PIONEER/rekordbox/export.pdb` (HFS+).
- `parseDeviceDB`: opens the PDB with a Kaitai parser and walks tables in a fixed order: KEYS, GENRES, ARTISTS, ALBUMS, PLAYLIST_ENTRIES, TRACKS, PLAYLIST_TREE, HISTORY. Within each table it follows page refs from `first_page` to `last_page`, takes data pages, then row groups, then rows whose `present()` flag is set. This is the part to bench.
- Track row fields used: id, title, artist_id, album_id, genre_id, key_id, year, tempo (divided by 100), bitrate, duration, rating, comment, track_number, file_path (device root + path), analyze_path, color_id.
- Playlist tree rows: id, parent_id, sort_order, is_folder, name. Playlist entry rows: playlist_id, track_id, entry_index.
- Source comment: HISTORY playlists were tried and "did not appear to contain valid row_ref_t structures"; that table is not read.

**Completeness.** Read only. Export mode drives only (not drives moved by rekordbox database management). Strings contain stray NUL characters, which Mixxx strips (a fact the Crate spec lacks).

**Harvesta.** No reader. Spec 7.3 plans rekordcrate 0.3.0 (MPL-2.0), noting it does not read newer encrypted exports and its writer does not fix header sizes.

**Best of breed.** Undecided. Three candidates: (1) Mixxx's walk over the EPL-1.0 `.ksy` structures (Kaitai, generated C++); (2) rekordcrate 0.3.0 (Rust, MPL-2.0); (3) ours written from the ksy. Mixxx's reader has years of corrupt-PDB crash fixes (changelog mentions a corrupt-PDB crash fixed in 2.4.0, per the research note); rekordcrate is Rust already. The `.ksy` files describe the format and are the real asset here, since they are EPL-1.0 and can seed either reader.

**Bench-off.**
- Test set: real exports from the user's own USB sticks if any exist (none known), plus whatever PDBs the user's rekordbox test window (competitor-apps rules apply) produces for a 25-song and a 3,000-song folder, one with playlists nested three deep, one with a deliberately truncated copy, one with a zero-byte page.
- Metric: exact match of (track id, path, title, artist, album, genre, key text, BPM x100, duration, rating, comment, playlist membership and order) against the export from rekordbox's own XML for the same tracks; plus crash/hang count on 20 fuzzed copies (bit flips in 1% of bytes).
- Pass margin: 100% of fields equal on clean files, 0 panics or hangs on fuzzed files, and the winner must be at least as fast on the 3,000-song file (within 2x is a tie; ours wins ties per the user's tree).

**Port estimate.** If Mixxx's ksy-driven walk wins: translate `.ksy` to a Rust parser (hand or via a Kaitai Rust generator) plus the table walk, about 3 days; write-back (V2-069) not covered by Mixxx and costs rekordcrate-style work, about 5 more days. Verdict: **bench against rekordcrate; keep the `.ksy` as the format reference either way.**

### 1.4 rekordbox ANLZ (.DAT / .EXT / .2EX) (S10-b)

**Mixxx function.** `readAnalyze(track, sampleRate, timingOffset, ignoreCues, anlzPath)`:
- Section `SECTION_TAGS_BEAT_GRID`: list of beats with time in ms. Positions are converted to frames as `rate/1000 * (time_ms - timingOffset)`, each clamped to at least 1 ms. A `Beats` object is built from the beat positions (sub-version string "Rekordbox USB drive"). The code only takes the grid when `ignoreCues` is true.
- Section `SECTION_TAGS_CUES` (PCOB-style, no colour): memory cues, loops, hot cues; time and loop_time in ms.
- Section `SECTION_TAGS_CUES_2` (extended, PCP2-style): adds comment (UTF-16BE), colour id for memory cues and loops, and an RGB triple for hot cues.
- Memory cues are sorted by position; the first plain memory cue becomes Mixxx's main cue; the rest, and all loops, become hot cues numbered after the last real hot cue.
- Colour ids 1-8 map to a fixed palette (pink, red, orange, yellow, green, aqua, blue, purple).

**How the files are chosen.** Per track, if `.EXT` exists beside the `.DAT`, the `.DAT` is read for the **grid only** ("Beatgrids appear to be only correct in legacy ANLZ file", a source comment) and the `.EXT` for **cues**; otherwise the `.DAT` gives both.

**Completeness.** Read only. Beat grid, memory and hot cues, loops, cue colours and comments. No waveform (PWAV/PWV2/PWV3/PWV5/PPTH), no phrase analysis, no `.2EX`. Positions only as whole ms, as the format stores.

**Defect found (do not copy).** The red palette constant is written `0xF870900`, seven hex digits (a likely typo for `0xF87090`, 6 digits). The bench on cue colours would catch this; a Rust port must take the palette from measured rekordbox output, not from Mixxx's constants.

**Harvesta.** Nothing. Spec 7.3 profile row for "Pioneer USB": 8 hot cues on CDJ-3000, memory = 0, loop-out ms, comment, ms precision, "Per-beat list, BPM x 100".

**Bench-off.** Test set: the same PDB sticks, ANLZ for 200 songs including 30 MP3s of each timing class (below). Metric: positions of grid anchors and cues in ms against what rekordbox's own XML export reports (`Position_Mark`, `Tempo`); pass margin: median absolute error under 1 ms, no cue off by more than 2 ms after the MP3 offset is applied. Port estimate: 2 days for the DAT/EXT reader once the PDB reader exists (the ksy already lists the section layouts). Verdict: **Mixxx's ksy is the best map; the reader itself is a small port. Bench rekordcrate against it.**

### 1.5 Serato database V2 and crates (S10-c)

**Mixxx functions.**
- Container: `_Serato_/database V2`, crates in `_Serato_/Subcrates/*.crate`, smart crates `*.scrate` (constant declared, files never read).
- Format: a flat sequence of fields, each a 4-ASCII-character id plus a 32-bit big-endian length plus data (text is UTF-16BE). `otrk` is a track record containing nested fields; `ptrk` is a track path inside a crate; `vrsn` is a version.
- `parseTrack` fields: ttyp (file type), pfil (path), tsng (title), tart (artist), talb (album), tgen (genre), tcom (comment), tgrp (grouping), tlbl (label), ttyr (year), tlen (length), tbit (bitrate), tsmp (sample rate), tbpm (BPM), tkey (key), bbgl (beatgrid locked), bmis (missing), utme (file time), uadd (date added). `parseCrate` reads `vrsn` then `ptrk` entries. Unknown fields are skipped and logged.
- Library columns UI fields (ovct, tvcn, tvcw, osrt, brev) are known constants but ignored.

**Completeness.** Read only, crates only, no smart crates, no waveforms, no gain, no flips (per Mixxx's own manual and code). Serato's `Overview`, `Autotags` and `Analysis` GEOB frames are not touched by Mixxx at all (grep over `src` finds no other use).

**Harvesta.** Nothing. Spec 7.3 wants Serato crates and tags read at stage 4 and written (into copies only) at stage 9.

**Bench-off.** Test set: a Serato `_Serato_` folder produced by the user's own Serato test window (competitor-app rules), 100 tracks, 12 crates including nested names and a smart crate. Metric: field-by-field equality with Serato's own library export (or its on-screen columns), crate membership and order; pass margin: 100% of the 20 fields above on clean data, no panic on a truncated file. Port: 1.5 days (the container is trivial). Verdict: **port Mixxx's field list into our reader (facts, no code needed); ours will win on `.scrate` and Autotags by adding them.**

### 1.6 Serato tags in files (GEOB, atoms) (S10-c, the richest part)

**Mixxx functions.**
- `SeratoMarkers2::parse/dump(fileType)`: base64-encoded container with an outer version (0x0101) and typed entries. Entry types seen in the code: `COLOR` (track colour), `CUE`, `LOOP`, `BPMLOCK`; unknown entries kept as raw `SeratoMarkers2UnknownEntry` so they round trip. Loop entries carry fields Mixxx checks against expected constants (0xFFFFFFFF and zeros), i.e. Mixxx documents which bytes are always fixed.
- `SeratoMarkers::parse/dump`: the older, fixed-size `Serato Markers_` (always carries the first five cues, plus loops and track colour). `dumpID3` and `dumpMP4` exist.
- `SeratoBeatGrid::parse/dump`: version 0x0100; a list of non-terminal markers (position in seconds as float32, beats-to-next as uint32) and one terminal marker (position float32, BPM float32).
- `SeratoTags` merges them: "Import `Markers2` first, then overwrite from `Markers_`... this is what Serato does too" (source comment). The `Markers_` tag always holds entries for 5 cues; a cue set in `Markers2` but absent in `Markers_` is treated as deleted.
- Placement: ID3v2 GEOB with frame descriptions `Serato Markers_`, `Serato Markers2`, `Serato BeatGrid` (mime `application/octet-stream`, `trackmetadata_id3v2.cpp`); MP4 atoms `----:com.serato.dj:markers`, `:markersv2`, `:beatgrid` (`trackmetadata_mp4.cpp`); Xiph/FLAC variant (`dumpFLAC`, base64). Test fixtures exist for mp3, mp4, flac and ogg in `src/test/serato/data/`; tests `seratomarkers2test.cpp` (482 lines), `seratobeatgridtest.cpp` (306), `seratomarkerstest.cpp` (202), `seratotagstest.cpp` (343).
- `SeratoTags::guessTimingOffsetMillis`: for MP3 only. MAD or FFmpeg decoder: -24 ms at 48 kHz, -26 ms at 44.1 kHz ("an estimate, tracks vary within about 1 ms"); other rates: unknown, warning. CoreAudio via mp3guessenc: case A -12 ms, B -40 ms, C and D -60 ms.

**Completeness.** Read and write of three tags. Missing: `Serato Overview` (waveform overview), `Serato Autotags` (BPM, gain), `Serato Analysis`, `Serato VidAssoc`, Flip entries are not parsed into a model (kept as unknown bytes). Mixxx writes these tags into the **original files** when the user saves metadata, which conflicts with the Crate rule (export packs and copies only), so only the codec, not the write path, is useful.

**Harvesta.** Nothing. Crate spec 7.3 (row Serato) and risk R5 already name the two traps Mixxx documents: `Markers_` precedence and base64/length quirks. The spec's row says `Markers_` has "14 entries, 5 cues"; Mixxx's code is the place to confirm the layout.

**Best of breed.** Mixxx, unless a bench shows otherwise: it is the only open implementation I found with a write path, tested on four container types. Spec R5 already plans "test with Mixxx's reader as a second opinion".

**Bench-off.**
- Test set: the 4 container fixtures in `src/test/serato/data`, plus 40 tracks tagged by the user's own Serato test window (mp3, m4a, flac), plus a hand-corrupted copy of each (truncated base64, wrong version, extra unknown entry).
- Metric: (a) read: every cue (index, position ms, colour, name), loop, track colour, BPM lock and grid marker equal to Serato's screen values; (b) round trip: parse, dump, compare bytes: pass is byte-identical for untouched files; (c) write then read back in Serato itself: cue count and positions equal.
- Pass margin: 100% on (a) and (b); on (c) cue positions within 1 ms (the format is whole ms) and Serato opens the file without a "corrupt" warning; 0 panics on corrupted copies.
- Port: 5-6 days (markers2 incl. unknown-entry passthrough 2, markers_ 1.5, beatgrid 1, ID3/MP4/FLAC placement 1.5). Overview/Autotags are not in Mixxx; add 2 more days each only if the bench says Serato needs them.

### 1.7 Writers and exporters

- Engine DJ: `EnginePrimeExportJob` (829 lines) writes beat grid (normalised), 8 hot cues, 8 loops, main cue, key, waveform and crates through libdjinterop, with "no loudness exported, to avoid a hidden waveform" (a source comment worth a fact note). It is the only open Engine writer found. Port: if libdjinterop's licence allows linking, 2 days of glue; if rewritten, 8-10 days (SQLite schema versions, waveform extents). **Bench:** open a 25-song export in a real Engine DJ device or software: pass is every cue, loop and grid correct on 25 songs. Verdict: **candidate only if an Engine device exists; no hardware may be bought (user rule), so do it only if one is available for the test.**
- Serato tag writer: see 1.6.
- Mixxx has no rekordbox or Traktor writer. Harvesta already has `rekordbox_xml` and `nml_text` playlist writers: nothing to compare.

### 1.8 Format facts the Crate spec is missing (`crate-record.md`, `crate-perfdata-c7-results.md`)

1. **PDB location variants:** `PIONEER/rekordbox/export.pdb` (FAT) and `.PIONEER/rekordbox/export.pdb` (HFS+). The spec names neither.
2. **ANLZ file choice:** the `.DAT` is the reliable source for the beat grid; the `.EXT` for cues with colour and comment. A reader that takes both from `.EXT` risks a wrong grid (Mixxx's comment).
3. **rekordbox cue model:** memory cues have no slot number (Mixxx turns the first into a main cue); loops live in the same list; hot cue colour is RGB in the extended tag but a palette id for memory cues and loops. Cue and loop times clamp at 1 ms minimum in Mixxx; whether rekordbox does is untested.
4. **PDB text:** rows contain stray NUL characters; strip them.
5. **PDB tempo and BPM:** stored x100. Ratings are 0-5 in the PDB.
6. **PDB walk order matters** (keys, genres, artists, albums before tracks and playlists), because track rows hold ids into those tables.
7. **rekordbox MP3 offsets are published, not "unverified".** Mixxx's rekordbox reader applies, to ANLZ ms values: MAD decoder, cases A and D: +26 ms (subtracted from the stored time); FFmpeg case D: 26 ms; CoreAudio A 12, B 13, C 26, D 50 ms; M4A on CoreAudio 48 ms. Spec 7.3 says rekordbox profiles start `unverified`; these are *published* values with the same status as the Serato ones (relative to Mixxx's decoders, not checked against cp1).
8. **mp3guessenc case definitions** (from `lib/mp3guessenc-0.27.4/tags.c` and `mp3guessenc.c`): A = no Xing/Info/VBRI tag frame found; B = tag present with LAME string empty or "LAVC"; C = tag present, LAME tag not CRC-verified; D = verified LAME tag or VBRI. The spec's classes a/b/c are Harvesta's own taxonomy (info-frame and LAME presence). A mapping table between the two taxonomies is missing. mp3guessenc is LGPL-2.1+, a different licence from the rest of Mixxx.
9. **Serato offsets by sample rate:** the 44.1 and 48 kHz offsets differ (-26 and -24 ms), and other rates have none. The spec says "minus 26 ms at 44.1 kHz and minus 24 ms at 48 kHz", which matches; add "no value for other rates" and the CoreAudio table (-12/-40/-60 ms, already in the spec).
10. **Serato GEOB names and MP4 atom names** as in 1.6. The spec does not list them. Also `Serato Markers2` entries `COLOR`, `CUE`, `LOOP`, `BPMLOCK`, plus unknown ones to preserve; `Markers_` wins over `Markers2` on conflict; Serato DB field ids (1.5).
11. **Serato grid precision:** positions are float32 seconds; spec already says so. Mixxx also shows the grid has non-terminal markers carrying "beats until the next marker" as uint32, which matters for tempo changes.
12. **Mixxx's Traktor import** reads tags and playlists only; the spec's "Mixxx has no Traktor import" row is true for cues and grids, false for the library. Wording fix.
13. **Engine DJ** is a writer in Mixxx (not in the spec's profile table row for Mixxx or at all): grid normalisation, 8 hot cues, 8 loops, no loudness.
14. **Mixxx cue storage unit** (spec has "samples doubled for stereo"): confirmed by Mixxx's use of frame positions for rekordbox and Serato imports; I did not open `src/track/cue.cpp`, so treat the spec row as unchecked by me.

## 2. S11: controllers

### 2.1 Summary table

| Item | Mixxx files | Harvesta today | Likely best |
|---|---|---|---|
| MIDI engine + mapping XML | `src/controllers/midi/{midicontroller,midiutils,legacymidicontrollermappingfilehandler,midioutputhandler,portmidicontroller}.cpp`, schema options below; 144 `*.midi.xml` in `res/controllers` | `midi.rs` (winmm, 1290 lines), `keyboard.rs` (assignment table), TSI import | Harvesta on structure; Mixxx on option coverage |
| HID layer | `src/controllers/hid/*` (hidapi, report descriptor parser, usage tables), 18 `*.hid.xml` | none (X1 MK1 is not HID) | Mixxx for class-compliant HID controllers only |
| Soft takeover | `src/controllers/softtakeover.cpp` (88 lines), `src/test/SoftTakeoverTruthTable.csv` (30 rows), `SoftTakeoverTestCaseMatrix.csv` (51 rows), `softtakeover_test.cpp` (412) | none found (grep for takeover/pickup in controller code) | **Mixxx** (the truth table is a ready bench) |
| JS scripting engine | `src/controllers/scripting/legacy/controllerscriptenginelegacy.cpp` (831), `controllerscriptinterfacelegacy.cpp` (1170), `scriptconnection.cpp`; QJSEngine | K1: Luau host, 890 lines, 11 tests | **Harvesta K1** as the engine; Mixxx as the API/test corpus |
| JS helper libraries | `res/controllers/midi-components-0.0.js` (1321), `common-controller-scripts.js` (696) | K1 `components` mini-library | Mixxx's Components is richer; port the ideas |
| Controller mappings | 328 files in `res/controllers` | 4 built-in (Mixtrack Pro FX, DDJ-400, FLX4, FLX6) | Mixxx is a large untapped source |
| X1 MK1 mapping | `Traktor Kontrol X1.midi.xml` (111 lines), `Traktor-Kontrol-X1.js` (371) | native USB reader plus editor (`x1`, `ui_x1map.rs`) | **Harvesta**; Mixxx's is MIDI-mode only |
| Scratch/brake/spinback | `controllerscriptinterfacelegacy.cpp`: `scratchEnable/Tick/Process/Disable`, `brake`, `spinback`, `softStart` | `controllers.rs::jog_action` | bench |
| Screens, QML, bulk | `src/controllers/rendering`, `bulk` | n/a (X1 MK1 has no screen) | skip |

### 2.2 MIDI mapping XML and MIDI engine

**Mixxx.** A mapping is XML: `<info>` (name, author, description, forum, manual), a `<controller id>` with `<scriptfiles>` (file plus `functionprefix`) and a list of `<control>` rows (group, key, status byte, midino, `<options>`) and `<output>` rows (group, key, status, midino, on, off, min, max). Input options handled in `legacymidicontrollermappingfilehandler.cpp`: `invert`, `rot64`, `rot64inv`, `rot64fast`, `diff`, `button`, `switch`, `hercjog`, `hercjogfast`, `spread64`, `selectknob`, `soft-takeover`, `script-binding`, `fourteen-bit-msb`, `fourteen-bit-lsb`. The same file also writes mappings back (`<invert/>` etc. elements). `midicontroller.cpp` (684 lines) applies the options, handles 14-bit pairs, SysEx, and feeds script bindings. `hss1394` (FireWire) is dead weight.

**Harvesta.** `midi.rs` has two relative-encoder modes (`7Fh/01h`, `3Fh/41h`), which cover `rot64` and the two's-complement style; `keyboard.rs` has button modes Toggle/Hold/Direct and modifiers M1-M8, learn, mapping files, TSI import (`import_tsi_midi`). Missing against Mixxx's option list: 14-bit (MSB/LSB), `diff` mode, `hercjog`, `spread64`, per-binding soft takeover, `selectknob` acceleration. Harvesta's Traktor parity does not need most (Traktor lacks them), but 14-bit and soft takeover are real controller needs (Xone:DB2 is not MIDI controller hardware for these).

**Bench / correctness test.** Test set: `src/test/midicontrollertest.cpp` (692 lines) is a ready scenario list (feed MIDI, assert control values) and `controller_mapping_validation_test.cpp`; hand-pick 60 scenarios across the options above. Metric: for each scripted input sequence, output control values equal Mixxx's expected values. Pass margin: 100% on the options Harvesta decides to support; 0 differences on `rot64`, `diff`, 14-bit. Port: soft takeover 1 day; 14-bit, diff, spread64, hercjog: 1.5 days total in `midi.rs`/`keyboard.rs`; the XML loader as a mapping import (translate Mixxx XML into `keyboard::Mapping`): 3 days. Verdict: **port the option semantics (they are small and Mixxx's tests define them); keep our own table and learn UI.**

### 2.3 Soft takeover

**Mixxx.** `SoftTakeover::willIgnore`/`ignore`: ignore a controller value when it is far from the current engine value and either (a) it is on the opposite side of the current value from the previous value and arrives "a while" after the previous one, or (b) same side and either the previous value was also far or the new one arrives late; never ignore inside a short override window after a non-ignored value; the first value is always ignored. Distance threshold and time constants are parameters. In my reading of the 88-line file the whole truth table is in the header comment (and in the CSV).

**Harvesta.** No MIDI soft takeover found in `midi.rs`, `keyboard.rs`, `ui_controller.rs` (grep for takeover, catch-up, jump, absolute returned only unrelated hits; `outputs.rs::Pickup` is audio-device pickup). If Traktor's Controller Manager has a soft-takeover option for absolute knobs it is a parity gap (not checked in the manual by me).

**Bench-off.** The Mixxx truth table: 30 rows (sides, prev distance, new distance, arrival) and the 51-case matrix. Pass margin: 100% of rows give the same ignore decision, with thresholds equal to the test file's. Port: 1 day (Rust, 60 lines plus tests). **Verdict: take the algorithm; it is the best-defined open behaviour and the CSV is a ready test.**

### 2.4 Scripting: Mixxx JavaScript against Harvesta's Luau design

**Mixxx's script API (`controllerscriptinterfacelegacy.cpp`).** The `engine` object offers: `getValue/setValue`, `getParameter/setParameter` (normalised 0..1), `getParameterForValue`, `reset`, `getDefaultValue/Parameter`, `makeConnection`, `makeUnbufferedConnection`, `connectControl` (older), `trigger`, `softTakeover`, `softTakeoverIgnoreNextValue`, `softTakeoverWillIgnore`, `beginTimer/stopTimer`, `getSetting`, `log`; deck helpers `getDeckRate`, `isDeckPlaying`, `stopDeck`, `isTrackLoaded`; DJ effects `scratchEnable/Tick/Process/Disable/isScratching`, `spinback`, `brake`, `softStart`. A second, newer entry point is `controllerscriptmoduleengine.cpp` (modular scripts). Scripts talk to the engine through "control objects" addressed as group + item strings (`[Channel1]`, `hotcue_3_activate`).

**Compared with `script-host-k1-results.md` (Luau):**
- K1 offers `cmd.send`, `state.get`, `settings.declare/get`, `log`, `components.Button/Pot`, and handlers `on_control`, `on_beat`, `on_bar`, `on_load`, `on_cue`, `on_button`. Sandboxed, time budget 2 ms, 4 MB memory, per-script state, failed handler sends nothing, replay of recorded input, measured 7.8 us per event.
- Mixxx JS runs inside QJSEngine on the controller thread with no sandbox, no per-call budget beyond a "event loop took too long" log, and global access to every control; K1 has stronger guarantees on every axis that matters at a gig (isolation, deterministic cost, no half-applied handlers).
- Mixxx has things K1 does not: a clock-free `beginTimer`, 14-bit helpers, `script.absoluteNonLin`, scratch/brake/spinback built in the engine, `Component` classes with output connections that drive LEDs automatically, and 144 existing mappings.
- Design verdict: **keep Luau (K1) as the host; do not adopt QJSEngine.** `scripting-language.md` already says import mapping data, treat Mixxx JS as a manual port. This sweep agrees, with one addition: Mixxx's `scriptconnection` model (a script registers a callback on a control and gets calls on change) is what K1's `state.get` polling lacks. K1's "on_control for inputs" has no equivalent for "a value changed, update the LED". Mixxx's Components library does this with `output` connections; K1 will need an `on_state(path, value)` event or a declarative LED binding.

**Bench / correctness.** Use `src/test/controllerscriptenginelegacy_test.cpp` (1640 lines) as a scenario source: port 40 scripts (timer, connection, soft takeover, scratch) to Luau and compare engine-side effects. Metric: command sequence equal for the same input recording. Pass margin: 100% of deterministic cases; timer cases within one tick. Port estimate: K1 additions (`on_state`, timers, soft takeover binding): 3-4 days; a Mixxx-XML-to-K1 importer: 3 days; a JS-to-Luau helper layer: skip (manual port, per `scripting-language.md`).

### 2.5 The Components library

`res/controllers/midi-components-0.0.js` (1321 lines): `Component` base (inKey/outKey, `input`, `output`, shift handling), `Button`, `PlayButton`, `CueButton`, `SyncButton`, `HotcueButton`, `SamplerButton`, `Pot`, `Encoder`, `ComponentContainer` with `reconnectComponents`, `Deck` (groups components per deck and shifts layers), `EqualizerUnit`, `EffectUnit`. These are the ready-made pieces for any mapping: **take the design for K1's `components`**, not the code. Verdict: **steal the structure** (shift layers, per-component connect and disconnect on deck change). Port: 3 days to extend K1's mini-library with Deck, HotcueButton, EffectUnit and output connections.

### 2.6 HID layer

`src/controllers/hid/`: hidapi wrapper, report descriptor parser (`hidreportdescriptor.cpp`, tested by `controller_hid_reportdescriptor_test.cpp`), usage-table names, output-report FIFO, `legacyhidcontrollermapping*` (HID mapping XML plus JS with a packet parser). Harvesta needs this only for class-compliant HID controllers the user does not own. The X1 MK1 is not HID (bulk, caiaq-style, per `x1mk1-usb.md`), so none of it applies to the gig gear. **Skip for v1; reconsider only with a v2 controller-support goal.** Port: 4-5 days if the descriptor parser is used on `hidapi` through the `hidapi` Rust crate.

### 2.7 The X1 MK1 mapping in Mixxx

- `Traktor Kontrol X1.midi.xml` plus `Traktor-Kontrol-X1.js` (371 lines, header "Ilkka Tuohela", XML `mixxxVersion 1.10.0+`, 88 `<control>` rows, no `<output>` rows because LEDs are driven from script).
- It is a **MIDI-mode** mapping: it assumes the NI driver, NI Controller Editor and a matching template that sends channel 1 CC numbers 0x00-0x4f, with shifted versions at 0x2c and up (`control >= 0x2c` means shift). LEDs are written back as `midi.sendShortMsg(0xb0, index, 0 or 0x7f)`.
- Mapped: EQ high/mid/low knobs and volume, EQ kill buttons and PFL (these are the mixer-style mapping of the MIDI template, not the physical FX knobs' Traktor roles), browse encoders (SelectPlaylistKnob, SelectTrackKnob, load into first stopped deck), jog encoders via `engine.setValue(group, 'jog', 3 * value)`, rate reset, quantize, keylock, `beats_translate_curpos`, slip, loop in/out, loop size. Shifted knobs and buttons are declared as "unmapped".
- It does not use the X1's native 12-bit knobs, the 31-LED layout, hotcue pages, FX units, or two-unit serial binding, all of which Harvesta's direct USB driver and `x1mk1-map.json` (46 entries, 7 layers) cover. Harvesta has already chosen direct USB (`x1mk1-usb.md`, 4 Nov).
- **Verdict: skip.** At most, the jog scaling constant (3) and `rate_reset`/`loop_size` encoder behaviour are curiosities. The file is 15 years old, depends on a template we cannot see (Controller Editor, installed on the user's PC but template not read here), and the MIDI mode is the one Harvesta decided not to use.

### 2.8 Correctness bench for the controller engine overall

Run a **record-and-replay bench**: the K1 `replay` format exists. Record 5 minutes of the user's two X1s plus the Xone:DB2 MIDI during a normal set (user must do this, laptop window), replay through Harvesta's mapping and through a Mixxx-semantics model of the same mapping, compare every outgoing command. Pass: zero differences on knobs and transport, jog within one tick, LED frames identical. This answers both the soft-takeover and the option questions on real gear.

## 3. Verdicts per item

| Item | Verdict |
|---|---|
| Traktor NML read | Harvesta wins; skip Mixxx |
| rekordbox PDB read | Bench Mixxx/ksy vs rekordcrate vs ours; keep ksy as reference |
| rekordbox ANLZ read | Port the DAT-for-grid, EXT-for-cues logic and offsets; bench |
| rekordbox `master.db` | No candidate anywhere |
| Serato database V2 + crates | Port the field list; add `.scrate` ourselves |
| Serato tags read/write | Mixxx likely best; bench with the 4-container fixtures and real Serato |
| Serato Overview/Autotags/Analysis | Nobody has it; our job if needed |
| Engine DJ export | Mixxx only candidate; needs a device to bench |
| MIDI mapping options | Port `rot64`, `diff`, 14-bit, `spread64`, `hercjog` semantics |
| Soft takeover | Take Mixxx's algorithm and CSV |
| JS engine | Reject; Luau K1 stays |
| Components library | Take the design |
| HID layer | Skip for v1 |
| X1 MK1 mapping | Skip (MIDI-mode, 2011) |
| Other 300+ mappings | Candidate source for v2 controller packs; each needs its own hardware to test, which the user does not own |

## 4. Top three candidates

1. **Serato tag codec (Markers2, Markers_, BeatGrid, with the 4-container fixtures and round-trip tests).** Only open reader/writer; closes spec risk R5; 5-6 days; bench is concrete.
2. **Soft takeover with the truth table and test matrix.** Smallest, best-defined, clear gap; 1 day.
3. **rekordbox PDB + ANLZ via the EPL-1.0 `.ksy` files, bench-off against rekordcrate,** plus the published MP3 offsets and DAT/EXT split; 5 days to read, 5 more to write.

## 5. Caveats

- I did not read `src/track/cue.cpp`, the engine's Cues storage, or the Mixxx manual; the unit claims about Mixxx's database are unchecked here.
- I did not open `res/controllers/lodash.mixxx.js` or any mapping other than the X1 and the S4 file list names.
- Whether Traktor has a soft-takeover option for absolute knobs was not checked against the Traktor manual.
- The ANLZ `beats` branch is gated on `ignoreCues` in the code I read; I did not run it, so the exact behaviour for a missing `.EXT` (grid taken from the `.DAT` under `ignoreCues=false`?) is inferred from the call site: with no `.EXT` the code calls `readAnalyze(..., false, dat)`, which would **skip the grid**. If real, that is a Mixxx bug and a good reason to bench rather than port.
- Licence conclusions are file observations, not legal advice; the user and counsel decide.
