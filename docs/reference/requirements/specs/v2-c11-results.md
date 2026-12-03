# V2-C11 results: the rekordbox PDB and ANLZ bench-off (Crate plan slice S8)

Measured 16 Nov 2026 on the mini PC. The harness and runs are DEV4's (started, then handed over); the checks of the watch items, the playlist-entry finding and this write-up are DEV2's. Code and raw output: `C:\Claude\ArtCraft\v2-measure\c11\` (`compare.py`, `rc_bench`, `mx_bench`, `c11_results.json`), outside the repo. Nothing in `app/`, nothing merged, nothing through release.ps1; no file was written.

## Candidates and fixtures

| | What it is |
|---|---|
| **mixxx** | Mixxx's Kaitai Struct descriptions `lib/rekordbox-metadata/rekordbox_pdb.ksy` and `rekordbox_anlz.ksy`, their generated C++ parsers compiled alone into `mx_dump.exe` (a dumper), and the field walk Mixxx does on top (`src/library/rekordbox/rekordboxfeature.cpp`, read for the findings below). Mixxx is not built or run |
| **rekordcrate** | rekordcrate 0.3.0 (Rust, MPL-2.0), as a dumper |

Fixtures: **Mixxx ships none for rekordbox**, so both ran on the real rekordbox exports shipped with rekordcrate 0.3.0: a 2-track demo export, an empty export, a **3886-track `export.pdb`** (2.9 MB, the `num_rows` fixture) and the ANLZ files of the two demo tracks (`.DAT`, `.EXT`, `.2EX`). The user's copies contain no rekordbox export (their `rekordbox` folder holds sampler WAVs), so no file of the user's was read.

## 1. PDB (`export.pdb`, three files)

| Field | Result |
|---|---|
| Track rows (every field of all 3886 + 2 + 0 tracks) | **identical**, no field differs |
| Artists 2216, albums 2226, genres 315, keys 67, playlist tree 104 | identical |
| **Playlist entries** | **differ: Mixxx's walk finds 7440, rekordcrate 6637. Mixxx has every one of rekordcrate's, plus 803 more** |
| `exportExt.pdb` (73,728 bytes) | both give an error: neither reads it |

The playlist-entry difference was checked: for playlist 31 Mixxx returns 244 entries, indices 1 to 244 with no gap, where rekordcrate returns 24, with gaps (4 to 15 and on missing); the 803 extras are spread over many playlists (31: 220, 91: 85, 54: 81, 47: 76, 82: 73 ...). A playlist whose entries run without a gap is complete, so **rekordcrate 0.3.0 drops rows in the entry table (about 12 %) and Mixxx's walk does not**. Why rekordcrate drops them was not run to ground (it reads the rows of each page group by their presence flags; the cause is probably there). A reader built on rekordcrate 0.3.0 would lose playlist contents on a large export.

## 2. ANLZ (6 files)

Both parse all 6 (`.DAT`, `.EXT`, `.2EX` of two tracks). Beat grids: **identical** (368 and 257 beats). Cue lists: identical, but **the demo files contain no cues**, so cue positions, hot-cue numbers, colours, comments and loops are untested on real data. The stored path (`/Contents/Loopmasters/UnknownAlbum/Demo Track 1.mp3`) is the same in both (the harness's `paths_equal 0` is its own comparator not reading rekordcrate's text form, not a codec difference).

## 3. Speed (release builds, per parse)

| Input | mixxx | rekordcrate | |
|---|---|---|---|
| `export.pdb` 2.9 MB, 3886 tracks | 21.8 ms | 1311 ms | 60x |
| `export.pdb` 172 KB, 2 tracks | 0.18 ms | 3.6 ms | 20x |
| `.DAT` 5 KB | 0.13 ms | 2.1 ms | 16x |
| `.EXT` 86 KB | 0.23 ms | 66 ms | 290x |

Mixxx's generated parser is far faster, but both are fast enough for a library import (the big export in 1.3 s at worst).

## 4. Damaged input (40 or 20 mutated copies each; no hangs)

| Input | rekordcrate ok / error / crash | mixxx ok / error / crash |
|---|---|---|
| PDB small | 16 / 24 / 0 | 21 / 19 / 0 |
| PDB big | 5 / 15 / 0 | 7 / 12 / **1** |
| ANLZ `.DAT` | 21 / 19 / 0 | 20 / 20 / 0 |
| ANLZ `.EXT` | 21 / 19 / 0 | 21 / 19 / 0 |

Rekordcrate never crashes (a Rust error each time); the Mixxx C++ walk **crashed once** on a damaged large PDB. A native reader of untrusted files needs bounds checks either way.

## 5. The two watch items (found in Mixxx's code, `rekordboxfeature.cpp`)

1. **The red colour constant is mistyped.** `kColorForIDRed(0xF870900)` has seven hex digits (28 bits) where the others (`0xF870F8`, `0xF8A030`, `0xF8E331`, `0x1EE000`, `0x16C0F8`, `0x0150F8`, `0x9808F8`) have six. Red imports as a dark red/brown (`0x870900` once the high bits fall away) instead of a red like its neighbours. Anything we take from Mixxx's colour table must not copy it; the real rekordbox red is not recorded in this repo.
2. **The beat grid is skipped when the `.EXT` file is missing.** Mixxx reads the grid only from the `.DAT` with `ignoreCues = true` (the grid branch does `if (!ignoreCues) break;`), and only calls that when the `.EXT` exists ("beatgrids appear to be only correct in legacy ANLZ file"). With no `.EXT` it reads the `.DAT` with `ignoreCues = false`, which imports cues and skips the grid, so a track exported without an `.EXT` imports with no grid. Our reader must read the grid from the `.DAT` whether or not an `.EXT` exists.

## Result and recommendation

- Correctness: identical on every track field, key, artist, album, genre and tree row, and on the ANLZ beat grids. **Mixxx's walk is right and rekordcrate 0.3.0 is wrong on playlist entries** (803 of 7440 lost).
- Speed: Mixxx's generated parser wins by 16x to 290x; both are fast enough.
- Robustness: rekordcrate's Rust errors beat one C++ crash.
- Licence: Mixxx's `.ksy` files and generated code are GPL; rekordcrate is MPL-2.0 (file-level copyleft).
- Under best of breed: for the PDB the clear winner on correctness is the **Mixxx `.ksy` description** (it can be turned into a clean-room Rust reader from the `.ksy` as a format description, with the playlist-entry rows as the test); for the ANLZ both are equal on the demo files, so the choice needs files with real cues. Open: ANLZ cue, colour and loop fields (no fixture with cues); the cause of rekordcrate's row loss; our own reader, taking the grid from `.DAT`, keeping its own colour table and bounds checks.

## Ledger flags

| vendor | what | file | date | agreement |
|---|---|---|---|---|
| Mixxx | rekordbox `.ksy` descriptions and their generated C++ parsers, compiled standalone for the bench, never in a build | `lib/rekordbox-metadata/rekordbox_{pdb,anlz}.{ksy,cpp,h}` | 2026-11-16 | Mixxx (as reported by the user); GPL-2.0-or-later (the `.ksy` originate in the Deep Symmetry crate-digger documentation: licence unclear, flag) |
| Mixxx | the rekordbox import walk, read only | `src/library/rekordbox/rekordboxfeature.cpp` | 2026-11-16 | Mixxx; GPL-2.0-or-later |
| rekordcrate | rekordcrate 0.3.0 and its test fixtures (real rekordbox exports), bench only | crates.io `rekordcrate-0.3.0` | 2026-11-16 | MPL-2.0; fixture provenance unclear |

## Addendum: DEV4's notes from before the hand-over (read after the write-up)

- Two more defects in Mixxx's walk, found by DEV4 in `rekordboxfeature.cpp`: the playlist tree uses `sort_order` as a dense index, so a gap in the numbering drops playlists; and its page walk has no cycle check, so a damaged PDB whose pages point back at each other can loop (a possible cause of the one crash above; not tested).
- The ANLZ cue-type enum differs between the two descriptions (Mixxx's `.ksy`: 1 is a memory cue; rekordcrate: `Point` is 0). No fixture has cues, so it is untested, and it is the first thing a file with real cues must settle.
- The red constant would be `0xF87090` if it followed its neighbours' six digits (DEV4's reading; the real rekordbox red is not recorded here).
- The fixtures are Pioneer / Deep Symmetry demo data shipped inside rekordcrate (84 `.DAT` files counted in the data folder; the harness's glob read 6 ANLZ files, the demo export's, which is what the ANLZ results above cover).
