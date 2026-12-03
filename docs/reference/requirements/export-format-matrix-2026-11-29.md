# Export format capability matrix for Crate (29 Nov 2026)

Feature Lab, for Strategy and the user. Public sources only; nothing downloaded, installed or run; paraphrased, no code. The aim: what each target can hold, so Crate's export knows what is safe to write.

**Cell marks.** **V** = verified at a named public source (key at the end). **V-L** = verified earlier in Crate's own research ([dj-cue-storage.md](../research/v2/dj-cue-storage.md) validation pass, [crate-record.md](specs/crate-record.md) section 7.3, the Mixxx source sweep); not re-read today. **U** = unverified (forum, search snippet, inference, or not found). "n/a" = the format has no such thing.

Scope: Traktor (NML and stem files), rekordbox (XML and the Pioneer USB device library), Serato (tags and crates), VirtualDJ, Mixxx. Engine DJ and others are out of scope here (see crate-record.md 7.3).

---

## 1. Cues, loops and grid

| | Traktor NML | rekordbox XML | rekordbox USB / device library | Serato (file tags) | VirtualDJ | Mixxx |
|---|---|---|---|---|---|---|
| **Hot cues: count** | 8 (U: community answer, not Traktor 4 specific) | no limit stated (U); Num 0 up, examples A, B, C (V, PYR-xml) | desktop 16 (U: blog citing a manual; rekordbox FAQ confirms a configurable limit but gives no number, V rbFAQ); CDJ-3000 8 (U, from our notes); extended hot cues in PCO2 (V, PYR-anlz) | 8 hot cues; legacy Markers_ lists 5 cue entries (V-L) | about 99 (U, forum) | 38 hot cues (V, Mixxx manual) |
| **Hot cue colours** | fixed by type, not free per cue (U, one blog) | not documented (U) | colour id per cue in master.db; custom colours in PCO2 (V, PYR-db6, PYR-anlz); palette ids 1 to 8 for memory cues and loops (V-L) | RGB stored, UI shows a transformed palette value (V, Holt) | Poi has a Color attribute (V, VDJwiki) | RGB, 9-colour palette plus auto-colour by number (V, Mixxx news) |
| **Hot cue names** | yes, in the cue entry (V, hellricer) | yes, Name attribute (V, PYR-xml) | PCO2 comments (V, PYR-anlz); name field in master.db (U) | yes, UTF-8, 1 to 51 bytes (V, Holt; V-L) | yes, Name attribute (V, VDJwiki) | yes, label (V, Mixxx schema) |
| **Memory cues** | a cue of type 0 with no hot cue number (V, community); no separate type | Num = -1 (V, PYR-xml) | Kind 0 in master.db; type 0 in ANLZ (V, PYR-db6, PYR-anlz); 10 limit U | n/a (Serato has no memory cues) | cue points without a number (V-L) | one main cue, plus Intro and Outro cues (V, Mixxx schema) |
| **Saved loops** | type 5, start and length (V, hellricer) | Type 4 with Start and End, seconds (V, PYR-xml) | loop entries (type 2 in ANLZ; In/Out ms in master.db) (V, PYR-anlz, PYR-db6) | 8 (V-L); legacy Markers_ 9 loops (V, docs.rs via snippet) | Poi entries; which Type is a loop: U | type 4 row; only one dedicated loop, extras become hot cues on rekordbox import (V, Mixxx manual) |
| **Beat grid: constant** | one grid cue (type 4) plus BPM (V, hellricer; V-L) | TEMPO element (V, PYR-xml) | PQTZ per-beat list with BPM x100 (V, PYR-anlz) | BeatGrid tag: anchors plus terminal BPM (V-L) | Scan Bpm as seconds per beat (V, VDJwiki) | beats blob, grid kind (V, Mixxx schema) |
| **Beat grid: variable tempo** | Traktor 4 has flexible gridding; how it is stored: U | yes: several TEMPO elements (V, PYR-xml) | yes: per-beat list can carry tempo changes (V, PYR-anlz) | yes: non-terminal markers carry beats-to-next (V-L) | U | yes: beat map (V, Mixxx schema); current serialisation U |
| **Position unit** | ms, LEN unit U (V-L, U) | seconds, float (V, PYR-xml) | ms (V, PYR-db6, PYR-anlz) | ms for cues, float32 for grid (V-L) | seconds float in v8, U | engine frames (V, Mixxx schema) |

## 2. Track fields

| | Traktor NML | rekordbox XML | rekordbox USB / device library | Serato | VirtualDJ | Mixxx |
|---|---|---|---|---|---|---|
| **Track colour** | U (no attribute source found; Traktor 4 colour writing U) | Colour RGB; page lists 8 group colours (V, PYR-xml) | ids 0 to 8: none, pink, red, orange, yellow, green, aqua, blue, purple (V, DS) | in Markers2 COLOR entry (V, Holt) | Infos Color and UserColor (V, VDJwiki) | library.color, integer (V, Mixxx schema) |
| **Rating** | RANKING in steps of 51 (V-L, our v1 reader) | 0 to 255 in steps of 51 = 0 to 5 stars (V, PYR-xml) | 0 to 5 stars (V, DS) | not covered (U) | Stars (V, VDJwiki) | library.rating; scale U (probably 0 to 5) |
| **Comment** | INFO COMMENT (V-L) | Comments, UTF-8 (V, PYR-xml) | DeviceSQL string (V, DS) | standard file tag (U) | Comment element (V, VDJwiki) | library.comment, up to 256 characters (V, Mixxx schema) |

## 3. Playlists and folders

| | Traktor NML | rekordbox XML | rekordbox USB / device library | Serato crates | VirtualDJ | Mixxx |
|---|---|---|---|---|---|---|
| **Nested folders** | folders exist (V, NI manual); depth U | yes, arbitrary: NODE Type 0 = folder, Type 1 = playlist (V, PYR-xml) | master.db: ParentID gives nesting (V, PYR-db6); USB export: playlist_tree has parent_id and is_folder (V, DS); **whether the export keeps nesting: U, forum reports a playlist from deep folders lands at the root** | yes: nesting is in the file name with "%%" between levels (V, third-party parsers via snippets) | "list folders" nest; cannot nest inside filter folders or playlists (V, VDJ manual) | **no:** crates and playlists are flat (V, Mixxx schema) |
| **Playlist order preserved** | playlist ENTRY list in order (V, gist); whether Traktor keeps it on import: U | written in element order (V, PYR-xml); kept on import: U | master.db TrackNo and Seq (V, PYR-db6); USB entry_index, sort_order meaning U (V, DS) | record order in the crate file (V, third-party parsers) | playlists saved as .m3u (V, snippet); order handling U | Playlists: stored by position (V, Mixxx schema); crates: no stored order (V, Mixxx schema) |
| **Written by an external tool** | yes, a community script rewrites playlists (V, gist); Traktor must be closed (V-L) | that is the format's purpose; Location mandatory (V, PYR-xml) | USB library is rebuilt by rekordbox; third-party writers exist for the older format (V-L); device library plus is encrypted SQLite (V, rbFAQ); write support U | libraries exist; **whether Serato accepts a hand-written crate: U** | wiki: reading by other apps fine, writing "not much recommended" (V, VDJwiki) | U (no source on safe external writes to the database) |
| **Smart playlists** | Smartlists exist (V, NI manual); stored as rules or results, importable: U | not covered on the format page (U) | rules stored as XML in djmdPlaylist.SmartList (V, PYR-db6); whether the export carries them: U | smart crates are .scrate files (V, third-party parsers); rule encoding and external write: U | filter folders: rules with any/all, nestable inside normal folders (V, VDJ manual); file format U | **none in the schema; Serato smart crates not imported** (V, Mixxx manual) |

## 4. Stems (ready-made)

| | Traktor | rekordbox | Serato | VirtualDJ | Mixxx |
|---|---|---|---|---|---|
| **Own format** | **NI stem file `.stem.mp4`**: one MP4 holding four stem tracks plus a stereo mixdown; generated stems are drums, bass, other, vocals; stems are AAC (original spec allows AAC and ALAC); plays as a normal track elsewhere (V, NI Play guide; V, 2015 coverage) | none: 3 or 4 parts separated on load (V, rekordbox site) | separation on load, own `.serato-stems` file and a Stems crate (V, Serato support) | `.vdjstems`, MP4 with 5 streams, must sit beside the audio (U, forum) | reads NI `.stem.mp4` only; no built-in separation (V, Mixxx news) |
| **Imports a ready-made stem file** | yes: drop on a deck for a Stem Deck; Shift loads it as a plain track (V, NI Play guide) | U (only a forum claim) | U (forum posts conflict: re-separated vs plays) | U (a forum thread suggests partial detection) | yes: one `.stem.mp4`; all stems share codec and rate; extends codecs to AIFF, MP3, Opus, WAV, WV (V, Mixxx news) |
| **Stream order in the NI file** | U: order of the four stems and the mixdown not stated in any source read | | | | |
| **Separate named per-stem files** | U: no source found for any app | U | U | U | no: packaged in one file (V, Mixxx news) |

## 5. Where each is stored

| Target | Cues, grid | Playlists | Notes |
|---|---|---|---|
| **Traktor** | collection.nml **and** a TRAKTOR4 private tag written into the file (ID3 PRIV in MP3, a field in FLAC); the two can drift apart (V, NI manual; V, community) | collection.nml | Tag is a binary tree with a checksum header; one changed byte makes Traktor Scratch ignore it (V, hellricer). **A file-tag write is a music-file edit (RULE).** |
| **rekordbox** | desktop: encrypted master.db; USB: export.pdb plus ANLZ analysis files on the stick; XML: exchange file only (V, PYR) | same | rekordbox can also write some tags to files (U) |
| **Serato** | in the file's tags (Markers2, Markers_, BeatGrid) (V, Holt; V-L) | `_Serato_` folder (Subcrates, SmartCrates, database) in the music folder (V, third-party parsers) | **Tag and `_Serato_` writes touch the music folder (RULE).** |
| **VirtualDJ** | database.xml (per drive plus the home folder); some tag writing U | .m3u files; folders in the database (V, VDJwiki; V, VDJ manual) | |
| **Mixxx** | mixxxdb.sqlite; can read Serato tags and rekordbox USB exports (V, Mixxx manual) | same database | no Traktor cue import (V-L) |

---

## 6. Against the plan (gig = a folder of numbered playlists plus a gig sheet; stem files to Traktor only)

Findings only; what to do is the user's and Strategy's decision.

1. **Mixxx has no folders.** A folder of numbered playlists cannot be exported there as a folder; names with a prefix (for example "Gig 2: 01 Warm-up") are the only way (Mixxx crates and playlists are flat, V).
2. **Order and nesting on import are unverified for Traktor, rekordbox (XML and USB) and VirtualDJ.** Writing order is documented in all three; whether the receiving app keeps it is not. Forum reports say rekordbox's USB export flattens a deeply nested playlist to the root. **Number prefixes in playlist names survive any app that sorts by name**, but that is a property of the names, not a verified behaviour.
3. **Serato and VirtualDJ accept external writes only on their terms.** Serato: whether it accepts a hand-written crate is unverified. VirtualDJ's own wiki discourages writing database.xml. The plan's export to these two is not proven.
4. **The gig sheet has no home in any format.** None of the targets has a place for a sheet; the comment field is the only per-track text (Mixxx caps it at 256 characters).
5. **Stem files: "Traktor only" holds in the sense that only Traktor and Mixxx read the NI file as stems** (V). One of the two things that would settle the plan is unverified: **the order of the four stems and the mixdown inside the file** (no source found). A real NI-made file from the user's own Traktor, inspected read-only, would settle it. The NI spec names AAC and ALAC; whether Traktor plays ALAC stems is unverified, so a lossless Crate stem set may have to be converted to AAC for Traktor.
6. **Cue colours and counts differ.** Traktor appears to colour cues by type, not freely (U); rekordbox desktop allows 16 hot cues and Serato and Mixxx 8 and 38, so Crate's per-target overflow rule (crate-record.md 7.3) is needed; rekordbox XML colour is undocumented.
7. **Rule flags.** Writing the Traktor TRAKTOR4 tag, Serato tags or the `_Serato_` folder changes music files or the music folder: Harvesta never does it, Crate only on his explicit choice. A `.stem.mp4` written beside the original is a new file in the music folder; one written in Crate's own folder is not.

## 7. Still unverified, in order of effect on the plan

1. Whether rekordbox (XML, USB, device library plus) keeps playlist order and nesting on export (forum says nesting flattens).
2. The stem order inside a `.stem.mp4`, and whether Traktor reads ALAC stems.
3. Traktor NML: attribute names for rating, colour and comment; folder depth; order storage; smart-list rules; variable-grid storage; cue colours; HOTCUE base and LEN unit.
4. Whether Serato accepts external crate and smart-crate files, and their rule layout; Serato rating and stem storage.
5. VirtualDJ Poi type values, variable grid, folder file format, `.vdjstems` internals.
6. Whether Serato, rekordbox or VirtualDJ read NI `.stem.mp4` as stems.
7. All numeric limits except where marked V (16/10 for rekordbox, 99 for VirtualDJ, Traktor 8).
8. Mixxx: rating scale, current beat serialisation, safe external writes.

## Source key

- **PYR** = pyrekordbox docs: xml.html, db6.html, anlz.html, devicelib_plus.html (pyrekordbox.readthedocs.io/en/latest/formats/); secondary, not Pioneer's own PDF (not read).
- **DS** = Deep Symmetry analysis of rekordbox exports (djl-analysis.deepsymmetry.org/rekordbox-export-analysis/exports.html).
- **rbFAQ** = rekordbox.com support FAQ pages (operation-hints-7, devicelibraryplus-6).
- **Holt** = Holthuis, reversing Serato's GEOB tags (homepages.rub.de/jan.holthuis/reversing-seratos-geob-tags.html).
- **VDJwiki** = virtualdj.com/wiki/VDJ_database.html; **VDJ manual** = virtualdj.com/manuals/virtualdj/interface/database/smartfolders/.
- **NI manual** = docs.native-instruments.com Traktor Pro manual, managing your track collection; **NI Play guide** = docs.native-instruments.com Traktor Play guide, working with stems; **hellricer** = hellricer.github.io, decoding the TRAKTOR4 field; **gist** = a community NML script (haileys); community threads on community.native-instruments.com (exact threads unconfirmed).
- **Mixxx schema** = Mixxx res/schema.xml and cue source files on GitHub; **Mixxx manual** = Mixxx 2.4/2.5 manuals; **Mixxx news** = mixxx.org news (2020-08-25 hotcue colours; 2024-08-26 stem mixing; 2.6 beta).
- Serato third-party parsers (pyserato, serato-tools, triseratops) were read through search snippets, not pages. Several vendor pages (Serato support, VirtualDJ browser-folders manual, the Holzhaus serato-tags docs) returned errors.

---

# Part 2. READ direction: what Crate Import can read (added 29 Nov)

Same marks: **V** = stated on a public page read (URL in the cell or key below), **V-L** = verified earlier in Crate's research (dj-cue-storage.md, rekordbox-usb-libraries.md), **U** = unverified (forum, snippet, inference, not found). Nothing downloaded or run. Part 1 (write direction) is above; where Part 1 already holds a cell, it is not repeated here.

## 8. What can be read, per source

| | rekordbox XML | rekordbox master.db (desktop) | Pioneer USB: export.pdb + ANLZ | Pioneer USB: OneLibrary / Device Library Plus | Serato (tags + `_Serato_`) | Traktor collection.nml | VirtualDJ database.xml | Mixxx mixxxdb.sqlite | Engine DJ |
|---|---|---|---|---|---|---|---|---|---|
| **Hot cues** | V: POSITION_MARK Num 0 up (pyrekordbox xml) | V: djmdCue, Kind above 0 (pyrekordbox db6) | V: ANLZ PCOB/PCO2, hot_cue A = 1 (Deep Symmetry, pyrekordbox anlz); not in the PDB (V) | V: `cue` table (pyrekordbox onelibrary); field detail U | V: Markers2 CUE (Holzhaus serato-tags) | U: CUE_V2 with HOTCUE (NI community, search); slot base unresolved | V: Poi with Num, Pos in seconds (VDJwiki); Type values U | V: `cues` table, hotcue index (Mixxx schema) | V: PerformanceData quickCues, 8 (Mixxx wiki) |
| **Memory cues** | V: Num = -1 | V: Kind 0 | V: PCOB type 0 | U | n/a (V-L) | U: cue with no hot number (V-L) | U | V: main cue, intro, outro (V-L) | V: main cue (Mixxx wiki) |
| **Loops** | V: Type 4, Start/End | V: OutMsec not -1 | V: ANLZ loop type 2; quantised loops in PCO2 | V: loop settings in `cue` | V: Markers2 LOOP; Markers_ legacy | U: TYPE 5 (decoder of the tag, not NML) | U: loops are Poi entries | V: type 4 row | V: loops, 8 |
| **Beat grid** | V: TEMPO list, several = variable | V (negative): grid is in ANLZ, not in the tables | V: PQTZ per beat, PQT2 extended | U: grid location not stated; ANLZ still used (U) | V: BeatGrid tag, several markers = variable | U: grid = TYPE 4 cue; variable not documented | V: Scan Bpm = seconds per beat; extra anchors U | V: beats blob + version; encoding U | V: beatData, two grids, markers |
| **Track colour** | V: Colour RGB, 8 group colours | V: djmdContent.ColorID, djmdColor | V: PDB color_id | V: `color` table | V: Markers2 COLOR; Database V2 colour (serato-tools) | U | V: Infos Color / UserColor | V: library.color | U |
| **Cue colours** | U | V-L: colour id per cue | V: PCO2 colour (pyrekordbox anlz) | U | V: RGB (Markers2) | U | V: Poi Color | V: cues.color | V: RGB per quick cue |
| **Comments** | V: Comments | V: Commnt | V: PDB comment; cue comments in PCO2 | U | U: file tag and Database V2, not confirmed | U | V: Comment element | V: library.comment, 256 chars (V-L) | U |
| **Rating** | V: 0 to 255 steps of 51 | V: djmdContent rating | V: PDB rating 0 to 5 | U | U | U (V-L: RANKING steps of 51) | U: Stars scale | V: library.rating, scale U | V: MetaData rating |
| **Playlists** | V: NODE Type 1 | V: djmdPlaylist Attribute 0, tracks in djmdSongPlaylist | V: playlist_tree + playlist_entries (Deep Symmetry) | V: `playlist`, `playlist_content` | V: `.crate` files, otrk/ptrk path records (pyserato via search) | U: PLAYLISTS > NODE > ENTRY > PRIMARYKEY (gist) | V: Lists XML in "My Lists" (VDJ wiki lists); `.vdjfolder` U; legacy `.m3u` | V: Playlists + PlaylistTracks; crates + crate_tracks | V: Playlist (ordered), Crate, History |
| **Folders (nesting)** | V: NODE Type 0 | V: Attribute 1 folder, ParentID | V: parent_id, raw_is_folder | U | U: "Parent%%Child.crate" naming (not confirmed) | V: folders exist (NI manual); depth U | V: list folders (VDJ manual); storage U | **V: none** (flat) | V: CrateHierarchy |
| **Smart playlists** | V: absent from the format page | **V: Attribute 4; rules as an XML string in djmdPlaylist.SmartList** | U: not mentioned | U: page silent | V (API): `.scrate` rules readable as field/comparison/value (serato-tools); byte layout U | U: SEARCH_EXPRESSION with a QUERY string; structure undocumented | U: filter folders; rule storage not found | **V: none; Serato smart crates not imported** | V (feature): from Engine DJ 3.1; rule storage U |
| **Stem files** | n/a | n/a | n/a | n/a | `.serato-stems` U | NI `.stem.mp4` is an ordinary MP4 (V, Part 1) | `.vdjstems` U | NI `.stem.mp4` (V, Part 1) | U |

Cue **position units** (each must be converted on import): see Part 1 and dj-cue-storage.md A11 (V-L). MP3 offset correction applies to Serato MP3 cues (26 ms class; V-L, dj-cue-storage A10).

## 9. How each source is detected on a stick or disk

| Source | Signature | Where | Mark |
|---|---|---|---|
| rekordbox XML | a user-chosen `.xml` file with root element DJ_PLAYLISTS; no fixed location; `Location` is a file:// URL to decode | anywhere | V (format page); root name U |
| rekordbox desktop | `master.db` | Windows: `%APPDATA%\Pioneer\rekordbox\master.db`; a custom path can be set in `rekordbox3.settings` | V (pyrekordbox config page, rekordbox FAQ); custom path U |
| Pioneer USB (legacy) | folder `PIONEER` at the stick's root with `rekordbox\export.pdb` (plus `exportExt.pdb`); analysis file path stored per track in the PDB row (`analyze_path`); `*SETTING.DAT` files in PIONEER | stick root | V (Deep Symmetry, pyrekordbox quickstart); the folder name `USBANLZ` is V-L, not on the pages read today |
| Pioneer USB (OneLibrary, was Device Library Plus) | `exportLibrary.db` (encrypted SQLite) beside or instead of `export.pdb`; a stick written by rekordbox 7.2.11 or later carries both (V-L) | stick root, PIONEER tree; exact folder U | V (file name, pyrekordbox); path U |
| Serato | a `_Serato_` folder: in the Music folder, and at the root of each external drive that holds music; `Subcrates` (current), `Crates` (legacy), `SmartCrates`, `database V2` | per drive | V-L (folder, crates); per-drive rule U (Serato support returned 403) |
| Traktor | `collection.nml`; Windows `Documents\Native Instruments\Traktor <version>\`; saved on exit | per version folder | U (community; no official spec) |
| VirtualDJ | `VirtualDJ\database.xml` at the root of each drive it has seen; the internal drive's database sits in the Home folder (moved for 2023+ installs; older upgrades `Documents\VirtualDJ`) | per drive plus home | U (forum, snippets) |
| Mixxx | `mixxxdb.sqlite`; Windows `%LOCALAPPDATA%\Mixxx` | per user | V (Mixxx manual, settings directory) |
| Engine DJ | folder `Engine Library` at the drive root; Prime-era: `m.db` + `p.db` directly inside; Engine 2.x/3.x+: `Database2\m.db`, schema 3.x; desktop copy `Music\Engine Library` | per drive | V (Denon/Engine DJ support, Mixxx wiki); telling the two layouts apart by folder is inference U |
| iTunes / Apple Music XML | a plist export with Tracks and Playlists; folders by Parent Persistent ID; smart playlist rules are opaque base64 (no cues, no grid) | user-chosen | U (parser docs, snippets) |

The root names (PIONEER, `_Serato_`, `Engine Library`, `VirtualDJ`) do not overlap, so a stick can be classified by them; a drive can hold several.

## 10. Does reading need more than read-only file access?

| Source | Beyond read-only | Mark |
|---|---|---|
| rekordbox XML | no; plain file read | V |
| **rekordbox master.db** | **yes: SQLCipher support and the database key.** One shared constant, not tied to licence or machine; since rekordbox 6.6.5 it is obfuscated in the app, so pyrekordbox needs a cached or supplied key. Whether rekordbox must be closed for a read: not stated | V (pyrekordbox db6, release notes); closing U |
| Pioneer USB (PDB + ANLZ) | no; plain binary files. Reading PCOB/PCO2/PSSI/PWV6/7/C needs our own parser (pyrekordbox does not parse them; rekordcrate does, V-L) | V |
| **OneLibrary** `exportLibrary.db` | **yes: SQLCipher and the same shared key**; no app needs to be closed on a stick | V (pyrekordbox) |
| Serato | no; plain file reads of tags, `.crate` files, `database V2`. Serato should be closed (it rewrites tags and the database) | V (read); closing U |
| Traktor | no; plain XML. Traktor writes it on exit, so read when closed | closing U |
| VirtualDJ | no; plain XML. VDJ rewrites it; read when closed (its wiki discourages external writes) | V (wiki), closing U |
| Mixxx | no; plain SQLite. Copy first (and any `-wal`/`-journal` file), read when closed | copy rule U |
| Engine DJ | no key; SQLite. Engine's own guidance opens `m.db` read-only (`mode=ro`); third-party tools must not run while Engine DJ is open (corruption risk); drive corruption is a known issue | V (Denon/Engine DJ support) |

Common pattern (inference, U): for any live app database, copy the file and its sidecars to a temp folder and read the copy; open nothing with write intent. No source needs network, drivers or elevated rights for reading.

**Flags for the user (facts, not advice):**
- **Key for master.db and OneLibrary.** Crate cannot read these two without the shared SQLCipher key. How Crate obtains it is for the user and his lawyer to settle; this note takes no position.
- **For rekordbox the beat grid and (on a stick) all cues sit in ANLZ files, not in the database.** An import that reads only master.db or export.pdb gets playlists, colours, comments and ratings but no cues and no grid.
- **Smart lists:** Mixxx has none; Traktor's rule structure is undocumented; rekordbox desktop is the one source with readable rules (XML in djmdPlaylist.SmartList).
- **Folders:** Mixxx has none to read; Serato nesting naming and OneLibrary folders are unverified.

## 11. Still unverified (read direction)

1. Whether rekordbox, Engine DJ or Mixxx must be closed to read their databases (WAL and lock behaviour).
2. Exact USB path of `exportLibrary.db`, the ANLZ folder name today, OneLibrary folders, smart playlists, grid location. A real stick from the user's own rekordbox 7, read-only, settles all five.
3. Traktor NML: official spec, cue TYPE 1/2/5, colour, rating and comment attributes, SMARTLIST structure, variable grid.
4. VirtualDJ: Poi Type values from a primary page, `.vdjfolder`/filter-folder file content, Home folder path on 2023+ installs.
5. Serato: `.scrate` byte layout, subcrate nesting naming, per-drive rule from a Serato page, rating and comment location.
6. Engine DJ: smartlist rule storage; Prime vs 2.x layout from a primary source.
7. iTunes plist key list from Apple; Lexicon, Mixed In Key and djay Pro library formats (Lexicon claims to import all performance data, U; a cue re-import into Engine DJ was reported unreliable, U).

Sources added (Part 2): pyrekordbox docs (formats xml, db6, anlz, onelibrary; configuration; installation; quickstart; PyPI release notes 0.1.7); Holzhaus/serato-tags docs (serato_markers2, serato_beatgrid, fileformats); serato-tools and pyserato (PyPI, via search); VDJ wiki VDJ_database and lists; Mixxx manual settings directory, Mixxx schema.xml, Mixxx wiki Engine-Library-Format; Denon DJ / Engine DJ support articles (Database2, Engine Library location, smartlists); rekordbox FAQ installation-5; NI community threads and hellricer (Traktor, search); Algoriddim help (OneLibrary support: CDJ-3000X, XDJ-AZ, OPUS-QUAD, OMNIS-DUO).
