# Open-source libraries for the rekordbox USB export format

Date: 2026-11-16. Scope: pick a basis for Crate (V2-100 USB writer), plus V2-019 (rekordbox import) and V2-030 (PSSI phrase labels). Target player: CDJ-3000, firmware 3.x.

All clones sit under `<scratchpad>\rbformat\<name>\r` (scratchpad = `C:\Users\nosta\AppData\Local\Temp\claude\dcef0d079ac3827f\e13b35e0-1478-467d-80f8-187535dee927\scratchpad`). Only files the repos ship were used. Nothing in the Harvesta tree was changed except this report. Test helpers I wrote (not part of the repos): `rbformat\xtest` (cross-library test crate), `rekordcrate\r\examples\bench.rs` and `anlzbench.rs`, `rbpdb-rs\r\examples\bench.rs`, `pyrekordbox\test_anlz.py`.

## 0. What Harvesta has today

Grep of `app/src` for rekordbox, pdb, anlz, nml: the only rekordbox code is the rekordbox **XML export** in `app/src/collection.rs` (`rekordbox_location`, `rekordbox_xml`, around lines 1154-1210, used by the playlist export at line 1637). The other hits are UI strings. There is no PDB or ANLZ code and no import code.

## 1. Candidates, licence and activity

| Library | Lang | Licence | Last push | Size / maturity | Notes |
|---|---|---|---|---|---|
| Holzhaus/rekordcrate | Rust | MPL-2.0 | 2026-10-24 (main) | 256 commits, 220 stars, 47 open issues | **crates.io has only 0.3.0 (2025-01-23).** Git main is far ahead: the changelog "unreleased" section holds the whole PDB write work. Depend on git, not crates.io. README still says "heavy development". |
| dylanljones/rbox (rbox-devlib, rbox-anlz, rbox-onelib, etc.) | Rust (+Py/JS bindings) | GPL-3.0-only | 2026-11-13 | v0.3.1, 132 commits, 13 stars, very young but very active | Independent re-implementation (not built on rekordcrate). Same author as pyrekordbox. Marked "experimental" in its own READMEs. |
| dylanljones/pyrekordbox | Python | MIT | 2026-11-13 | v0.5.0 (2026-10-14), 516 stars, 8 open issues | Most mature. ANLZ, master.db, XML, MySetting, and since 0.5.0 OneLibrary read/write. **No export.pdb support.** |
| Deep-Symmetry/crate-digger | Java + Kaitai .ksy specs | EPL-2.0 (secondary MPL-2.0 / LGPL-3 option; the licence was clarified 2026-09-11 to cover generated parsers) | 2026-10-07 | 76 commits, 240 stars | Read only. The .ksy files are the reference spec (anlz 673 lines, pdb 1171 lines). |
| fragmede/rekordbox-pdb-rs (+ Python twin rekordbox-pdb) | Rust / Python | MIT | 2026-07-06 | 2 commits, 3 stars. crates.io 0.1.0 | Dependency-free PDB read/write only. FORMAT.md documents the layout. Not tested on hardware (FORMAT.md line 336). |
| kimtore/rex | Go | none declared | 2025-08-13 | 12 commits, 72 stars | Mixxx-to-PDB exporter. README: "do not use on a live gig... tested on a few Pioneer devices, usable to varying degrees". Not run (no Go installed). Not a reusable library. |
| rb2engine, REX forks, rekordbox-library-repair | various | - | - | - | Converters or repair scripts, not format libraries. Not evaluated. |

Search found no other writer of export.pdb or ANLZ. "rekordbox-exporter" and "pdb writer" gave nothing beyond the above.

Toolchain facts (this machine): cargo 1.99.1 (stable, GNU target, WinLibs gcc); Python 3.13; **no Java, Go, make or MSVC**.
- rekordcrate pins Rust 1.98 in `rust-toolchain.toml`. I overrode with `RUSTUP_TOOLCHAIN=stable` to avoid a toolchain install.
- `~/.cargo/bin/dlltool.exe` is a broken proxy. Put the WinLibs `mingw64\bin` first in PATH.
- **rekordcrate's test build is broken on Windows.** `build.rs` writes `canonicalize()` paths (`\\?\C:\...`) into generated test source as string literals. I patched the clone (replace `\` with `/`). Harmless to us as a dependency, but worth an upstream fix.
- **crate-digger could not be run** (no JDK). I judged it from its .ksy files and README only.
- rbox `-p rbox-devlib` and `-p rbox-onelib` tests, and the OneLibrary build, fail here because `openssl-sys` needs `make` (SQLCipher vendored build). rbox-devlib and rbox-anlz build fine as libraries without it (`--no-default-features`-style path dependencies, 2 min). OneLibrary in Rust is therefore unverified on this machine.

## 2. Read and write coverage

R = reads, W = writes, RW = both, - = absent. "rc" = rekordcrate git main, "rbox" = rbox 0.3.1, "pyrb" = pyrekordbox 0.5, "cd" = crate-digger specs, "frag" = fragmede rekordbox-pdb-rs.

### export.pdb and exportExt.pdb

| Table / file | rc | rbox-devlib | pyrb | cd | frag |
|---|---|---|---|---|---|
| Tracks | RW (row level) | RW (models) | - | R | RW |
| Artists, Albums, Genres, Keys, Colors, Labels | RW (row) | RW | - | R | RW (artist/album/genre/key auto-created on add_track) |
| Artwork | RW (row) | RW | - | R | R, partial |
| Playlist tree and playlist entries | RW (row) | RW (create_playlist, create_playlist_content, folders) | - | R | RW |
| History playlists / entries | RW (row) | RW | - | R | R |
| Columns, browse/sort tables | RW (row) | RW (updates) | - | R | R |
| exportExt.pdb (My Tag) | R, plus the Ext row types | RW (created from scratch) | - | R | R |
| Create new file from scratch | no high-level API (only low-level `allocate_row` page allocator) | **yes** (`DeviceLibrary::create`) | - | - | no, edits an existing file |
| Page allocation, row groups, bitmasks | yes (tested) | yes | - | - | yes |

### ANLZ (.DAT / .EXT / .2EX)

| Tag | rc | rbox-anlz | pyrb | cd |
|---|---|---|---|---|
| PPTH path | RW | RW | RW | R |
| PVBR | RW | RW | RW | R |
| PVB2 (FLAC seek index) | no (Unknown) | RW (SeekIndex) | RW (new in 0.5.0) | no |
| PQTZ beat grid | RW | RW | RW | R |
| PQT2 extended beat grid | no (Unknown blob) | RW (ExtendedBeatGrid) | RW | no |
| PCOB cue list | RW | RW | RW | R |
| PCO2 extended cues (colour, comment) | RW | RW | RW | R |
| PWAV preview waveform | RW | RW | RW | R |
| PWV2 tiny preview | RW | RW | RW | R |
| PWV3 detail waveform | RW | RW | RW | R |
| PWV4 colour preview | RW | RW | RW | R |
| PWV5 colour detail | RW | RW | RW | R |
| PWV6 3-band preview | RW | RW | RW | R |
| PWV7 3-band detail | RW | RW | RW | R |
| PWVC 3-band calibration | RW | RW | RW | no |
| PSSI song structure (phrases) | RW (Phrase, Mood, Bank, with the XOR mask) | RW | RW | R |
| Vocal detection tag | no | RW | no | no |

"RW" means the section parses and serialises. Only byte round-trip on the shipped files was tested; none of the libraries was hardware-tested for ANLZ. No library computes waveforms, beat grids or phrases from audio. They only serialise values you give them, so the analysis stays our job (Harvesta already has beat grids and cues).

### Settings and others

MySetting/DEVSETTING/DJMMYSETTING: rc RW (many fixtures, all pass), rbox RW, pyrb RW. rekordbox XML: rc R/W, rbox RW, pyrb RW. master.db (rekordbox 6/7 local DB): pyrb RW (SQLCipher), rbox RW, rc none.

## 3. Device Library Plus and OneLibrary

- OneLibrary is the new name of Device Library Plus. The file is `PIONEER/rekordbox/exportLibrary.db`, an SQLCipher-encrypted SQLite database. The key is a fixed, obfuscated constant that pyrekordbox ships and deobfuscates at load time (`deobfuscate(BLOB)` in `onelibrary/database.py`). I did not copy or record the key. The pyrekordbox docs page for the format returned 404 when fetched.
- AlphaTheta's notice ("Important Notice for Customers Using USB Devices", fetched 2026-11-16): the compatibility table lists **CDJ-3000 under Device Library only**, and **CDJ-3000X and XDJ-AZ under OneLibrary only**. For CDJ-3000 firmware, 3.22 reads Device Library and 3.30 says "OneLibrary is prioritized during loading". The page does not say whether 3.30 still falls back to Device Library. The search results add that rekordbox 7.2.11 writes both libraries on every USB export.
- Consequence for us: to be safe on a CDJ-3000 with firmware 3.x, the stick needs **both** `export.pdb` (plus ANLZ) and `exportLibrary.db`, as rekordbox itself writes. The ANLZ files are shared by both.
- Which libraries handle it:
  - pyrekordbox 0.5.0: read and write (`OneLibrary` class, `add_content`, `add_playlist`, and so on). I opened rbox's sample `exportLibrary.db` (RBv7 demo) with it: 2 contents, 136 ms, works with `sqlcipher3-wheels` (a wheel, no compiler needed).
  - rbox-onelib: read, update, create (schema.sql included). Not built here (see section 1).
  - rekordcrate: none. crate-digger: none. fragmede: none.
- The OneLibrary schema is a plain relational schema (content, artist, album, playlist, cue, image and similar tables). rbox-onelib's `schema.rs` and `schema.sql` plus pyrekordbox's `models.py` are the best written reference for it.

## 4. Test numbers

Test files, all shipped by the repos: rekordcrate `data/pdb/num_rows/export.pdb` (2.95 MB, 3886 tracks, 2216 artists, 2226 albums, 7440 playlist entries, 104 tree nodes, 315 genres), `data/complete_export/demo_tracks` (2 tracks), and the ANLZ sets `demo_tracks/.../P016/0000875E`, `P053/0001D21F`, and `data/anlz/sweep`.

### rekordcrate (release build, 26 s clean; tests after the Windows patch)

- Tests: 65 unit + 6+24+17+33+15 setting/loader + 14 pdb num_rows + 3 pdb write + 3 doctests, **all pass, 0 failures**. The generated ANLZ tests assert **byte-identical re-serialisation** of every shipped ANLZ file.
- PDB parse (open + iterate Track, Artist, Album, PlaylistEntry, PlaylistTreeNode, Genre): 2.95 MB export in **27 ms**; demo export (172 KB) in 0.04 ms. Counts match the known values above.
- ANLZ parse: DAT 0.01-0.02 ms, EXT 0.6-0.7 ms (65-86 KB), 2EX 0.25-0.64 ms (61-81 KB).
- Sections recognised in EXT: Path, WaveformDetail, 2x CueList, 2x ExtendedCueList, Unknown (this is PQT2), WaveformColorDetail, WaveformColorPreview, SongStructure. 2EX: Path, Waveform3BandDetail, Waveform3BandPreview, Waveform3BandCalibration.

### rbox (devlib + anlz, release)

- rbox-anlz tests: all passed (16+5+4+2+39+2 in the groups that ran). My own test: 4 shipped files (DAT, EXT, 2EX, sweep EXT), **all re-serialise byte-identical**. Parse 0.1 ms DAT, 0.2-0.44 ms EXT/2EX. It names PQT2 as ExtendedBeatGrid, which rekordcrate does not.
- rbox-devlib read of the 2.95 MB export: all 3886 tracks as full models in 370-417 ms (about 15x slower than rekordcrate, since it builds complete models).
- **From-scratch write test:** `DeviceLibrary::create` plus 200 artists, 2000 tracks (title, artist, bpm, length, bitrate, size, year, analysis path), 10 playlists of 200 entries, `save()`: **5.4 s**, 913 KB `export.pdb`, plus a freshly built `exportExt.pdb` (73 KB). I then re-read that file with **rekordcrate** (an independent parser): 2000 tracks, 200 artists, 2000 playlist entries, 10 tree nodes, re-read in 12 ms, field values as inserted (tempo 12000, duration 240, bitrate 320, year 2020, file_size 9000000). exportExt.pdb also opens in rekordcrate. This shows the structure is self-consistent for two implementations. **It is not proof that a CDJ accepts it.**
- Hardware: the rbox-devlib README ticks only CDJ-2000NXS as tested. CDJ-3000 is unticked ("see firmware note", pointing at Pioneer's CDJ-3000 3.30 notice).

### pyrekordbox (venv in clone folder)

- ANLZ parse: DAT 3.6-4.0 ms, EXT 40-69 ms, 2EX 0.4-0.5 ms (probably lazy parsing for 2EX). Tags found match rbox, including PQT2 and PVB2.
- Save round trip: DAT identical, 2EX identical, **EXT not byte-identical**: the last 206 bytes differ, starting at the PSSI tag (offset 75568 of the sweep file). The PSSI is re-encoded differently from the original. For writing phrases this needs a proper check against a real player or rekordbox.
- OneLibrary: opens and reads the RBv7 sample (see section 3). Does not read export.pdb at all.
- Speed: roughly 100x slower than the Rust libraries on EXT files. Fine for scripts, not for a 2000-track export loop.

### fragmede rekordbox-pdb-rs

- 22 tests pass. Reads the 3886-track export in 6.4 ms (Python twin: 62 ms).
- Write test: opened the 3886-track export, added 2000 tracks with artists plus a playlist and 2000 playlist entries, saved: **58 s** (clearly quadratic behaviour), but the result re-reads correctly in rekordcrate: 5886 tracks, 2316 artists, 9440 playlist entries, 105 tree nodes. It edits an existing file incrementally, as rekordbox does, and cannot create a file from scratch. It says itself that it creates no ANLZ files.

### crate-digger, rex

Not run (no Java, no Go). crate-digger .ksy files name PQTZ, PCOB, PCO2, PWAV, PWV2-PWV7, PSSI, PVBR, PPTH and have no PQT2, PWVC or PVB2. Its Kaitai specs are Read-only by design, and the Java project is the reference for the Beat Link ecosystem, not a writer.

## 5. Efficiency summary

| | PDB 3886 tracks read | ANLZ EXT parse | Notes |
|---|---|---|---|
| rekordcrate | 27 ms | 0.7 ms | Lazy page iterator, streaming. Best for import (V2-019) and for scanning big sticks. |
| rbox-devlib | 370-417 ms | 0.24-0.44 ms | Full models with relations. Creation 5.4 s for 2000 tracks (2.7 ms/track). |
| frag rbpdb-rs | 6.4 ms | n/a | Edit path is quadratic: 29 ms per added track on a 3886-track base. |
| pyrekordbox | n/a | 40-69 ms | |

For a 3-hour-set USB export (a few hundred tracks) every option is fast enough. For exporting a whole library (tens of thousands of tracks) the rbox 2.7 ms/track and the fragmede 29 ms/track curves would matter; rekordcrate's allocator avoids both if we drive it directly.

## 6. Recommendation

1. **Reading (V2-019 import, V2-030 phrase labels): depend on rekordcrate, pinned to a git commit** (MPL-2.0, fast, PDB, Ext, ANLZ incl. PSSI, settings, XML; ANLZ round trip byte-exact; 100+ tests). Not the crates.io 0.3.0 release, which lacks the write work and much more. The gaps for us: PQT2 comes back as an opaque `Unknown` blob, and PVB2 is missing (add those two tag structs ourselves, they are small; rbox-anlz and pyrekordbox show the layouts). The Windows test-build bug is a one-line upstream fix.
2. **ANLZ writing (V2-100): use rekordcrate's ANLZ types and `write`.** It covers every tag we need (PQTZ, PCOB, PCO2, PWAV, PWV2-PWV7, PWVC, PSSI) and re-serialises byte-identically. Crate must supply the data: waveforms in the right resolutions and colour modes, beat grid, cues, phrases. Nothing in any library generates those.
3. **export.pdb writing: do not take a library whole.** Options, in order of fit:
   - Build a thin Crate-owned writer over rekordcrate's row types and page allocator (`allocate_row`, `Database::open` + `close`). Start from an empty template (rekordcrate ships `complete_export/empty`) as the base. This keeps one dependency, is fast, and matches the format as rekordcrate reads it. Cost: we write the track/artist/album/playlist insertion logic ourselves (rbox-devlib's `database.rs` and `models/*.rs` and fragmede's FORMAT.md and `edit.rs` are readable worked examples).
   - Or take rbox-devlib as the PDB creator. It is the only library with a working high-level "create a whole export from nothing" API, and I confirmed its output reads back in rekordcrate. Its README calls it experimental, it is GPL-3.0-only (a fact for the licence track, not a technical objection) and 9x slower to build tracks than a direct approach would be. If the decision is "ship fastest", vendor/fork it and swap its binary layer for rekordcrate's types over time.
   - fragmede's crate is useful as a second independent implementation to diff against, not as a base (2 commits, quadratic edit path, no from-scratch create).
4. **exportLibrary.db (OneLibrary): write our own with `rusqlite` + bundled SQLCipher**, using rbox-onelib's `schema.sql` / `schema.rs` and pyrekordbox's `onelibrary/models.py` as the schema spec. pyrekordbox is the practical tool for a quick prototype or for generating reference files (MIT, pure Python wheel, works here). Plan the SQLCipher build early: the vendored OpenSSL path failed on this machine for want of `make`.
5. **Spec of record:** the Deep Symmetry analysis (djl-analysis.deepsymmetry.org) plus the crate-digger `.ksy` files for PDB and ANLZ, with fragmede's FORMAT.md as the best plain-English PDB layout. Where they differ, trust a diff against a real rekordbox 7 export.
6. **Always write both** export.pdb (+ ANLZ) and exportLibrary.db, to cover CDJ-3000 on firmware before and after 3.30 and CDJ-3000X.

## 7. Gaps and risks

- **No library is verified on a CDJ-3000.** The only hardware tick anywhere is CDJ-2000NXS for rbox-devlib. A real stick test on the user's CDJ-3000 (firmware 3.x, ideally 3.22 and 3.30) is the true acceptance test and must be a scheduled item. Until then, "reads back in a second parser" is the best proof we have.
- The "reference" for correctness is real rekordbox output. We have the shipped demo exports (RBv6, RBv7, plus rbox's `.testdata/export` copies) but nothing from a CDJ-3000-era rekordbox 7.2.x export of a real library. A rekordbox export of a few tracks would be the best fixture to diff against.
- No library analyses audio. Waveform generation (PWAV, PWV3-PWV7 resolutions and value scaling), beat grid, and PSSI phrase generation are Crate/Harvesta work. Harvesta's own beat grids and cues convert directly; phrase data and 3-band waveforms need new analysis.
- pyrekordbox's PSSI round trip is not byte-exact (rekordcrate and rbox are). Do not use pyrekordbox to write PSSI until that is understood.
- Unknown fields: rekordcrate rows keep `unknownN` fields, and rbox-devlib "preserves unknown fields" and applies "reserved authoring defaults". Fresh rows from a template will carry defaults that a CDJ may or may not require. Only hardware tests settle that.
- Not tested: file-system layout checks (`PIONEER/USBANLZ/Pxxx/xxxxxxxx` naming and hashes), audio copy/transcode, artwork (`Artwork` rows plus JPEGs in `PIONEER/Artwork`), `djprofile.nxs`, `DEVSETTING.DAT` generation. rekordcrate round-trips the settings files.
- Delete/rewrite performance: rbox-devlib saves are not atomic across the file pair; fragmede 58 s/2000 adds. For Crate, build the whole stick in one pass into a fresh directory, then verify.
- Licence summary (facts only): rekordcrate MPL-2.0; pyrekordbox MIT; fragmede MIT; crate-digger EPL-2.0 (+ MPL/LGPL secondary); rbox GPL-3.0-only; rex no licence file.
- Java and Go tooling are not installed, so crate-digger and rex are judged by reading, not running.
