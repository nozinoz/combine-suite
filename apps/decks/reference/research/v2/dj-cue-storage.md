# DJ cue storage and per-track automation: prior art and recommendations

Research date: 2026-11-13. Facts and documented formats only. No code copied; no reverse engineering of any commercial product suggested.

Evidence labels used below:
- **[C]** confirmed in a source fetched or searched in this session (see Sources).
- **[U]** unverified: from general knowledge, a single forum post, a vendor marketing page, or a search summary I could not check against the primary document. Treat as a lead, not a fact.
- **[V]** added or changed by the validation pass of 2026-11-13 (see the last section). Where [V] text differs from the first draft, the first-draft wording is kept in the validation table at the end.

## Summary (10 lines)

1. Cues live in four places: inside audio-file tags (Serato, Traktor partly, VirtualDJ no), an app database (rekordbox, Traktor NML, VirtualDJ, Mixxx, Engine), a USB export tree (CDJ export.pdb + ANLZ), or a sidecar (Ableton .asd).
2. Position units differ: milliseconds (Serato cues, rekordbox ANLZ and master.db, Traktor START [V]), seconds as doubles (Serato Flip, rekordbox XML, VirtualDJ v8 POI [V]), samples (Engine; Mixxx database column, in stereo-doubled engine samples [V]; VirtualDJ v6 Cue element [V]). Expect to convert and round.
3. Beat grids range from one anchor plus BPM (Serato terminal marker, VirtualDJ) to many markers (rekordbox TEMPO list, Serato multi-marker, Engine markers, Traktor GRID cue).
4. Hot cue slots are fixed per app: Serato 8 hot cues + 8 loops (Mixxx import code uses indices 0 to 7 for both; legacy Markers_ has 14 entries, 5 of them cues) [V, C], Engine 8 + 8 loops [C], rekordbox desktop 16 hot cues (Pioneer manual, via search summary; CDJ-3000 hardware 8) [V], VirtualDJ about 99 (forum only) [V], Mixxx many (count not verified) [V]. The first draft said rekordbox "A to H" (8): that is wrong for current rekordbox desktop.
5. MP3 timing offset is real and documented: cues shift by a constant amount depending on how an app's decoder treats the Xing/Info/LAME frame [C]. The commonly seen error is about 26 ms, which is one MPEG-1 Layer III frame (1152 samples at 44.1 kHz; my arithmetic) [V], not the 1105-sample encoder-plus-decoder delay. No official correction rule exists, but Mixxx's source holds per-decoder constants for Serato MP3 files (for example minus 26 ms at 44.1 kHz and minus 24 ms at 48 kHz for its MP3 decoders) [V, C]. The first draft's default of 1105 samples for files without a LAME tag was wrong [V].
6. Per-track automation prior art is thin. Serato Flip stores discrete jumps/censor in the file tag, in seconds, six per track [C]. VirtualDJ action POIs run a script at a position [C]. Mixxx Macros were a prototype of jumps/censors, bound to one track, in a protobuf/DB table; the Macros pull request was closed unmerged in 2021 and no macro controls appear in the 2.5 controls manual or the 2.5 and 2.6 beta announcements I could read [V, C; not proof about every nightly build].
7. No live-performance DJ app (rekordbox, Serato, Traktor, VirtualDJ, Engine, djay, Mixxx) was found that stores continuous effect/EQ/filter curves per track. DJ.Studio does: its automation editor works per track inside a timeline project (volume, EQ, filter, noise, pitch, effect parameters, per its own help page) [V, vendor]. It lives in the project, and I found no portable per-track format [V]. Ableton and DAWs store curves per project [partly U].
8. Recommended: database keyed by content fingerprint as primary store, plus an optional sidecar file next to the song as export/backup/sharing, never audio-file tags for automation.
9. Recommended time base: beats against a grid anchored to audio content, with a stored absolute-seconds shadow for re-anchoring when the grid is corrected. Breakpoint curves for continuous moves; discrete actions as events. Effects recorded by stable ID plus version plus parameter IDs.
10. On export to other apps: write only what that app can hold (cues, loops, grid). Automation goes out as a lossy hint (memory cue or comment marker) or not at all, with the full data kept in our sidecar.

## What I could not verify (after the validation pass)

The first draft listed 12 gaps. The validation pass closed most of them (see the last section). Still open:

- Traktor: unit of LEN; whether HOTCUE slots are zero-based (sources conflict); frame layout of the cue data inside the TRAKTOR4 private tag. Settle by exporting one track with known cues and inspecting collection.nml and the file tag.
- rekordbox: the 16 hot cue and 10 memory cue limits come from search summaries of Pioneer pages, not a page I read in full. Settle by creating 17 hot cues in the app.
- rekordbox master.db: where the beat grid sits (the analysis file holds it).
- VirtualDJ: an official hot cue limit and an official Pos unit (the unit is inferred from forum posts and a database example); a database example of a variable grid.
- Engine DJ 2.0 and later: the Database2 layout. The Mixxx wiki documents the older Engine Prime 1.x layout from one device.
- Serato: whether any non-Serato app reads or writes FLIP; contents of Offsets_; the WAV tag container; database V2 internals.
- Mixxx: the maximum hot cue count; the protobuf encoding of the beats blob (blob and version columns confirmed).
- MP3 offset: no official vendor statement of correction values for rekordbox, Traktor or VirtualDJ; the 50 ms VirtualDJ figure is a third-party claim.
- djay Pro, Cross DJ and DJ.Studio internals (.djs file); Mixed In Key tag writes; Ableton clip envelope location and "Collect All and Save" behaviour.
- OSC timetag, SMF, CLAP, AAF/OTIO and XMP details (general knowledge, not fetched, not needed for the decision).

---

# PART A: How DJ tools store cues per song

## A1. rekordbox (Pioneer DJ / AlphaTheta)

**Where.** Three separate places:
1. Desktop database: an SQLite file (master.db, encrypted in recent versions) in the user's rekordbox data folder. One row set per track, keyed by internal track ID, so one set of cues per track regardless of playlist [C for "SQLite, one set per track" via a Pioneer community post, which is user-written]. [V] The database is SQLCipher-encrypted and is read by pyrekordbox (MIT licence confirmed) [C]. The cue table `djmdCue` holds memory and hot cues: start and end in milliseconds (end = -1 when not a loop), the same positions in frames of 1/150 s, MPEG frame and byte-offset fields for seeking in VBR MP3, `Kind` (0 = memory cue, otherwise the hot cue number), a colour id, an `ActiveLoop` flag, and the comment text as the name [C, pyrekordbox docs].
2. rekordbox XML: an export/interchange file (DJ_PLAYLISTS root). Documented by Pioneer in "xml_format_list.pdf" (not retrieved) and by pyrekordbox docs [C].
3. CDJ/XDJ USB export: `/PIONEER/rekordbox/export.pdb` (DeviceSQL, little-endian page database) plus `/PIONEER/USBANLZ/.../ANLZ0000.DAT`, `.EXT`, `.2EX` analysis files (big-endian tagged sections) [C].

**Format and documentation.**
- XML: plain XML, publicly documented by Pioneer and community [C].
- export.pdb and ANLZ: reverse-engineered public documentation by Deep Symmetry ("DJ Link Ecosystem Analysis"; Crate Digger and Beat Link parsers; the site says UI source is MPL-2.0, documentation licence not stated) [C]. pyrekordbox also parses ANLZ [C].

**What is stored per cue.**
- XML `POSITION_MARK`: Name, Type (0 cue, 1 fade-in, 2 fade-out, 3 load, 4 loop), Start (seconds, float), End (seconds, float, loops), Num (hot cue slot 0 = A, 1 = B, ...; -1 = memory cue), optional Red/Green/Blue [C].
- ANLZ `PCOB` (original cue list) and `PCO2` (extended, Nexus 2+): cue times and loop-out in milliseconds; hot cue number 1 upwards, memory point = 0; loops can carry a numerator/denominator beat length (e.g. 4/1, 1/2); PCO2 has comment text and colour (color code byte plus RGB; 0 = default green) [C]. Memory points and loops reference a colour table id [C].
- export.pdb track row: no cues. Only `autoload_hotcues` ("ON" or empty), and a path string to the ANLZ file [C].
- The file also records `file_type` (MP3 0x01, M4A 0x04, FLAC 0x05, WAV 0x0b, AIFF 0x0c) [C].

**Beat grid.**
- XML `TEMPO` elements: Inizio (start, seconds), Bpm, Metro, Battito (beat in bar). More than one TEMPO per track allowed, so a dynamic grid is possible [C].
- ANLZ `PQTZ`: one entry per beat, with beat-in-bar (1 to 4), tempo (BPM x 100) and time in ms [C]. `PQT2` is the extended grid: two header entries in the PQTZ format plus an entry count and 2-byte entries whose format is not decoded [V, C].

**Limits.** [V] Desktop rekordbox: up to 16 hot cues per track (Pioneer controller manual, via search summary); CDJ-3000 hardware: 8 [C]. A secondary article gives 10 memory cues [U]. The ANLZ docs do not state a maximum [C]. Active loop: one stored loop can be flagged as the active loop [C via XDJ-RX2 manual]. The flag exists in both places: `ActiveLoop` in master.db and `status` = 4 in the ANLZ PCPT entry [V, C]. (First draft: "eight A to H ... [U]" and "flag location not established".)

**What breaks on move/rename/re-encode.**
- Desktop DB and XML key on file path (Location). Moving a file breaks the link until the user relocates it [U, standard behaviour].
- USB export stores the path in `file_path` and ANLZ `PPTH` (UTF-16BE) [C]. Rekordbox rebuilds the export from the desktop library, so the desktop library is the master.
- Re-encoding changes sample timing for MP3 (see A10). Changing format changes `file_type`.

**Related per-track extras.** `PSSI` song structure (phrases, mood, lighting bank) is analysed data, XOR-masked in rekordbox 6 exports [C]. Mix Point Link (6.7.0+, paid plan) relies on hot cues or memory cues that the user has placed at the MIX POINT position beforehand; it adds no separate per-track automation record [C].

## A2. Serato DJ Pro

**Where.** Two stores:
1. **Tags inside the audio file** (the main per-song store). In MP3 these are ID3v2 `GEOB` frames [C]. [V] Other containers [C, Holthuis fileformats.md]: AIFF uses the same ID3 GEOB frames; MP4/M4A uses `----` atoms with mean `com.serato.dj` (names such as markers and markersv2); FLAC uses Vorbis comments such as `SERATO_MARKERS_V2` and `SERATO_BEATGRID`; Ogg Vorbis uses lower-case comment names. WAV is listed as supported but its container is not described.
2. **`_Serato_` folder** at the root of each drive: `database V2` (library index), `Subcrates/*.crate` (crates), plus other files [C for crates; database V2 internals not retrieved, U].

**Format and documentation.** Binary, with base64 inside one tag. Reverse-engineered and publicly written up by Jan Holthuis ("Reversing Serato's GEOB tags", and the `serato-tags` docs repository) [C]. Mixxx also has Serato tag import code [C]. [V] Mixxx is GPLv2 [C]. The serato-tags docs repository: scripts MIT, everything else CC BY-SA 4.0 [C]. Describing the facts is fine; copying the doc text would carry share-alike terms.

**Tags.**
- `Serato Markers_` (legacy): header, then 14 fixed entries of 22 bytes: first 5 cues and 9 loops, with start-set flag, start (ms, "serato32" 4-byte encoding), end-set flag, end, colour, type (1 = cue, 3 = loop), locked flag; a footer carries the track colour. Names are not stored here. Serato prefers this tag when both exist [C].
- `Serato Markers2`: a base64 text wrapper (line feed every 72 bytes; some files have a base64 string one byte too long; minimum 470 bytes, null padded) containing entries, each with ASCII type, uint32 length, then data. Entry types: `COLOR` (track colour), `CUE` (index uint8, position uint32 ms, RGB, UTF-8 name), `LOOP` (index, start, end in ms, ARGB colour, locked flag, name), `BPMLOCK` (grid locked), `FLIP` (see Part B) [C].
- `Serato BeatGrid`: header, count, markers. Each marker has a 32-bit float position. Non-terminal markers carry a uint32 "beats until next marker"; the last (terminal) marker carries a float BPM. A footer byte of unknown meaning [C].
- [V] Limits from the Markers2 document [C]: names are UTF-8 and null-terminated; stated length ranges are 1 to 51 bytes for a cue name, 1 to 11 bytes for a Flip name, and a very large range for loop names. Colours: Markers_ stores 3-byte RGB in the 7-bit "serato32" form; Markers2 CUE has 3-byte RGB; Markers2 LOOP has 4-byte ARGB. Indices are one byte; Mixxx's import accepts hot cue indices 0 to 7 and loop indices 0 to 7 (loops are kept at 8 to 15 inside Mixxx) [C, Mixxx source].
- [V] Precedence: Mixxx's import reads Markers2 first, then Markers_ overwrites it, and a cue in the first five slots that is empty in Markers_ is removed even if Markers2 has it. Mixxx says this mirrors Serato [C, Mixxx source].
- `Serato Autotags`: 22 bytes with BPM and two unidentified ASCII values (e.g. gain) [C for BPM, rest U].
- `Serato Overview`: about 3.8 KB waveform overview, structure not decoded in what I read [C].
- Also `Serato Analysis` (2 bytes, version-like) and `Serato Offsets_` (MP3 only; the documentation project lists it as "not started", so its contents are unknown) [C that they exist; contents U].

**Units and precision.** Cue and loop positions: whole milliseconds (so at best 1 ms precision) [C]. Flip positions: doubles in seconds [C]. Beat grid positions: float (about 7 significant digits, so precision drops late in a long track) [U on consequence, C on 32-bit float].

**Limits.** [V] 8 hot cues and 8 saved loops: Mixxx's import accepts 8 of each (source), and Serato's own pages say up to 8 saved loops per track (search summary of Serato support text) [C]. Legacy Markers_ holds 14 entries, 5 of them cues [C]. Flip: 6 saved per track per Serato's product page, one active per track [C, vendor].

**Breakage.** Tags travel with the file, so moving or renaming is safe. Re-encoding, converting format, or any tag-stripping (many tag editors, some sync tools, cloud services) loses the data [U but widely reported]. [V] Positions are also decoder-relative for MP3 (see A10): Mixxx applies a per-decoder offset when it reads Serato MP3 cues [C]. Serato database V2 and crates reference paths relative to the drive root (crate `ptrk` path is relative to the drive root, UTF-16BE) [C].

**Crates.** `.crate` files: records with a 4-char tag and 4-byte big-endian length; `otrk` holds a track, `ptrk` the path; type letters in the tag name give the data type (`o` nested, `t` UTF-16BE text, `p` path, `u`/`s` ints, `b` byte); crate name is the filename [C].

## A3. Native Instruments Traktor Pro

**Where.** `collection.nml`, an XML file in the user's Traktor folder; each `ENTRY` has a `CUE_V2` list [C]. [V] Traktor also writes a private ID3 field named TRAKTOR4 into files when tag writing is on. A community decode says it is a binary tree holding the cue points and grid [C, community]; NI's manual confirms "Traktor specific tags" exist and can be removed, but does not list their content [C]. A trade article says most Traktor data, including cues and grids, goes to both the collection and the files [C, secondary]. Forum reports conflict on whether cues survive a library rebuild from files [U]. Settle by tagging one track with tag writing on and reading the file.

**Format.** XML. No official public spec; community docs (Mixxx wiki "Traktor cue storage format", gists) [C that the wiki page exists; it says metadata is XML].

**Per cue.** `CUE_V2` attributes: NAME, TYPE, START, LEN, REPEATS, HOTCUE (slot index; -1 for non-hot cue) and in newer versions display order/colour [C].
[V] TYPE values: 0 = cue, 1 = fade-in, 2 = fade-out, 3 = load, 4 = grid, 5 = loop. Two independent community sources give this list (a decode of the TRAKTOR4 tag and a controller-mapping list), and Mixxx's Traktor import PR uses 0 for cues and 4 for the auto grid [C, community; no official NI document]. START is in milliseconds (the author of the Mixxx PR confirmed it) [C]. LEN unit not confirmed; sample files show 0.0 for plain cues [U]. HOTCUE: sample files show -1 for the grid cue and 1, 2, ... for cues; one forum thread says the stored value is one below the displayed number, and a sample shows a load cue with HOTCUE 0. Treat the numbering as unresolved [U]. A grid is written as a TYPE 4 CUE_V2 with a GRID child holding the BPM [C, from an export PR].

**Beat grid.** A cue entry of grid type ("GRID" sub-element) [C that grid markers live inside CUE_V2]. Usually a single anchor plus the entry's BPM [U].

**Breakage.** Path-based (volume + directory + file) [U]. Collection NML must be rewritten on moves; Traktor offers relocate tools [U].

## A4. Mixxx

**Where.** `mixxxdb.sqlite` in the user's Mixxx folder. [V] Cues are in a `cues` table [C, schema.xml in the Mixxx repository]: `id`, `track_id` (to `library.id`), `type` (integer), `position` (integer), `length` (integer), `hotcue` (integer, -1 = none), `label` (text), and `color` (integer, added in schema revision 27; revision 32 converted old palette ids to RGB). Units [C, DAO source]: `position` and `length` are stored in engine samples, which count each channel (a stereo frame is 2 samples). In memory and in the API Mixxx uses frame positions, and milliseconds in the CueInfo import/export structure. The `Locked` flag from Serato loops is not saved to the database [C].

**Per cue.** [V] Cue types [C, cueinfo.h]: 0 invalid, 1 hot cue, 2 main cue, 3 beat (marked unused), 4 loop, 5 jump, 6 intro, 7 outro, 8 audible-sound range (hidden). Hot cue index starts at 0. Mixxx has controls to shift all cues by 10 ms or 1 ms, earlier or later, added in 2.3.0 [C, 2.5 controls manual]; the manual says they are for decoder changes, for example after moving a library to another computer or OS [C].

**Beat grid.** [V] The `library` table has a `beats` blob with `beats_version` and `beats_sub_version` text columns, plus `bpm` (float) and `bpm_lock` [C, schema.xml]. The protobuf encoding of the blob I did not verify [U].

**Serato tag support.** Mixxx can import cues, loops and colours from Serato tags in MP3 and other tagged files, and can write some back [C, source shows both import and export code; Serato import shipped in 2.3]. Mixxx also reads cues and grids from rekordbox USB exports (2.3) [C]. Mixxx does not import Traktor cues: the Traktor cue PR (#1411) was closed unmerged on 2026-04-19, and the wiki says only filenames are imported [C]. [V] Mixxx source also holds the MP3 offset constants (A10).

**Documentation.** Mixxx is GPLv2 [C]. Code is public; the wiki has "Other Programs Cue Storage Formats" with pages for Traktor, Serato, rekordbox, Engine, VirtualDJ [C]. [V] The wiki is now read-only and the index page was last edited in 2018; the Traktor page does not name CUE_V2 fields, so it is not a format source [C].

**Macros.** See Part B.

## A5. VirtualDJ

**Where.** `database.xml`, XML, UTF-8 since v6 [C]. [V] Per-drive databases: forum reports say each drive with media has its own database in a `VirtualDJ` folder at its root, with the system drive using the home-folder database; details differ by version [C as forum, conflicting]. Cues are `Poi` elements inside each `Song` element; `Song` is keyed by `FilePath` and `FileSize` [C].

**Per POI.** Attributes: Pos, Type, Point, Name, Num, Bpm, Size, Color, Slot [C]. Position unit [V]: a forum comparison shows the old VirtualDJ 6 `Cue` element with integer sample counts and the v8 `Poi` element with a float time value (seconds); the poster calls it "nothing official" [C as forum report; the seconds reading also fits a database example whose Pos values stay under the track's SongLength]. Official wiki: unit not stated [C].
POI types (from the POI editor manual): HotCue, Saved Loop (with Slot, optional Auto-Trigger), **Action** (runs a VirtualDJ script action when playback reaches the point, e.g. "goto +32"), Remix Point, Automix Point (up to 8 per track: Tempo, Cut, Fade, Full, each with start and exit), Load Point (one per file), plus automatically created Beat Anchor (First Beat) and Mix Point [C]. A forum example shows `Type="action"` with an `Action` attribute (e.g. reverse) and Num -1 [C as forum report]. [V] Type values are strings, not numbers: `automix` (with a `Point` attribute: realStart, fadeStart, cutStart, cutEnd, fadeEnd, realEnd), `beatgrid`, `action`, `remix`; plain hot cues carry only Name and Num and no Type; Num -1 marks an invisible/marker-only point [C, forum examples and manual summary].

**Beat grid.** Scan element stores BPM as seconds per beat (60 / value = BPM) [C, official wiki]; a `beatgrid` POI marks the first beat. [V] The POI manual (via search summary) also describes extra anchors for variable-BPM tracks, so a dynamic grid is possible; the first draft's "no dynamic grid" is not supported.

**Limits.** Remix points unlimited, automix points up to 8, load point 1 per file [C]. [V] Hot cue count: the official POI page gives no maximum; VirtualDJ forum posts say 99 per track [C as forum]; the first draft's "100+" is not supported.

**Breakage.** Keyed on file path and size; the manual says POIs save automatically when edited but not where [C]. VirtualDJ can also write cue points into tags for MP3, FLAC, M4A and AIFF (option; secondary source) [C, secondary]. The wiki warns against writing the database from external tools [C].

## A6. Engine DJ (Denon DJ / inMusic)

**Where.** `Engine Library` folder on the drive (USB/SD) or desktop Engine library. Four SQLite databases: `m.db` (metadata), `p.db` (performance data), plus `sm.db` and `sp.db` for sample media [C]. [V] This is the Engine Prime 1.x layout, documented from one SC5000 (schema 1.6.0). Engine DJ 2.0 and later keep the library in `Engine Library/Database2/`; a forum list of its files names hm.db, m.db, sm.db, stm.db and no p.db, so the layout changed and where performance data lives now is not verified [C, forum; U].

**Format.** SQLite. `PerformanceData` table with blobs `trackData`, `beatData`, `quickCues`, `loops`, waveforms. All blobs except `loops` are zlib-compressed using Qt `qCompress` layout (4-byte length prefix then zlib); some doubles are little-endian inside otherwise big-endian blobs [C]. Documentation: Mixxx wiki "Engine Library Format", from one SC5000 (schema v1.6.0); many fields marked TBC [C]. Other open-source readers exist (e.g. Go and Python libraries) [U, no names verified].

**Per cue.** `quickCues`: eight hot cues, each label (1 to 255 bytes, no terminator), position in samples or -1 if unset, RGB colour; plus main cue position, override flag, auto-detected cue. `loops`: eight, each label, start, end (samples or -1), set flags, colour [C]. Positions in samples [C].

**Beat grid.** `beatData`: a default and an adjusted grid, each a list of markers (first is beat -4, last is beat N+1); BPM derived from marker spacing. So multi-marker, can be dynamic [C].

**Breakage.** Library is path-based per drive; no tags in the audio file [U].

## A7. Algoriddim djay Pro

**Where.** [V] djay's own library database on the device, not the audio files; a forum staffer says it takes priority over embedded Serato-style Markers2 cues, and a trade article says cues and loops are not embedded in files [C]. Community reports describe a proprietary binary `MediaLibrary.db` format (older versions: a plist) [C, community]. The first draft's "Core Data/SQLite-style" is not supported. djay also reads Serato tags and crates and can import from other libraries [C via community threads, which also report refresh problems]. Internal format not publicly documented [C]. Cue points are per track; copy-paste of cue sets between tracks is a requested feature [C as forum thread]. Beat grid and cue positions precision: unknown [U].

## A8. DJ.Studio

**Where.** A project file with the `.djs` extension (Backup option) that stores the mix setup and can be shared with other DJ.Studio users [C via vendor help page]. Internal structure not publicly documented [C]. Transitions are editable timeline sections with length, mix points, EQ, effects, stems and an automation editor [C, vendor marketing]. Exports mixes to rekordbox (cues/playlists), and to Ableton Live as a project folder with audio and volume/EQ/effect automation [C as vendor claims; independent check U]. [V] DJ.Studio's help confirms the library files it reads: master.db, collection.nml, `_Serato_`, database.xml, m.db and Mixed In Key's database [C]. Its `.djs` project format is still not confirmed by any page I could read [U].

## A9. Other notable tools

- **Cross DJ (Mixvibes):** cue/loop storage and format not found in public docs [U].
- **Rekordbuddy, DJCU, dj-data-converter, Lexicon:** commercial/open converters between libraries. dj-data-converter is an open-source Clojure tool linked from Mixxx discussions [C that it exists; MIT licence confirmed, and it has a 26 ms MP3 grid correction feature, V]. Rekordbuddy2 and DJCU correct the MP3 cue shift during conversion [C].
- **Ableton Live** (reference): per-audio-file `.asd` analysis sidecar stored in the same folder as the sample; holds warp markers, tempo, clip settings. If the sidecar is not beside the sample Live makes a new one, and users report lost warp edits [C]. Warp data is largely in beats; always at least two warp markers which implicitly define BPM (statement by a parser author, not Ableton) [C as stated]. Live 11.3.2 changed analysis and needs new .asd files [C]. Open parser: AbletonParsing (Python, DBraun; MIT, tested on Ableton 9 and 10 files, Live 12 format not supported; its warp markers hold seconds and beats) [V, C]. Clip envelopes and the clip's own warp markers live in the Live Set (.als) not in the .asd [U; search did not confirm]. Whether "Collect All and Save" copies .asd files [U].

## A10. The MP3 timing offset problem

What is documented:
- LAME writes encoder delay and end padding into the first frame (Xing/Info/LAME tag). A decoder that reads it skips the same number of samples [C].
- Decoders differ: one test found LAME's decoder skipped 529 samples for CBR but 1105 for a VBR file with a LAME header (a 576-sample difference, about 13 ms at 44.1 kHz). Some decoders skip nothing; some add their own delay; encoder delay differs by encoder (FhG example 1160 samples) [C].
- In DJ software this shows up as "all cues shifted by a constant number of samples" in some MP3s depending on how the decoder defines time zero. The Mixxx wiki notes it may correlate with a specific LAME version (unconfirmed) and that Rekordbuddy2 and DJCU correct the shift on conversion [C].
- A VirtualDJ forum user attributes Serato cues arriving about 26 ms late to Serato treating the "Zero LAME CRC" and LAVC/LAVF info frames as audio [C as a user claim; U as fact].
- Mixxx had a related bug: with an older MP3 decoder, waveform, beat grid and cues drifted depending on seek order; fixed by decoder change [C]. FFmpeg 4.4 dropped samples (possible 64-sample shift) [C as bug report].
- Mixxx has controls to shift cues by 10 ms or 1 ms since 2.3.0 [C; V: first draft said 2.4].

**Constants found in sources [V, C].**
- Mixxx source, Serato MP3 import (values are literals in the code, not named constants): decoded by CoreAudio, the offset depends on an mp3guessenc file class: minus 12 ms, minus 40 ms, or minus 60 ms. Decoded by MAD or FFmpeg: minus 26 ms at 44.1 kHz, minus 24 ms at 48 kHz (a code comment calls the 44.1 kHz value an estimate that varies by about 1 ms between tracks); other rates get no correction. The code has a TODO for missing cases.
- dj-kb converter documentation: about 6 percent of MP3s show a 26 ms shift between Traktor and rekordbox. Cases: no Xing/Info frame, 0 ms; Xing/Info without a LAME tag, or with a reduced lavc/lavf tag, 26 ms; a LAME tag with zero or invalid CRC, 26 ms; a valid LAME CRC, 0 ms. Reason given: one app treats the info frame as audio, the other skips it. Rekord Cloud extends this to VirtualDJ with a 50 ms value (third-party claim).
- Arithmetic (mine): one MPEG-1 Layer III frame is 1152 samples, 26.1 ms at 44.1 kHz and 24 ms at 48 kHz, which matches the Mixxx constants. So the app-to-app shift is "an info frame counted as audio", not the encoder delay.
- LAME delay figures: a decoder test skipped 529 samples for a file without a LAME header and 1105 with one; the 576 difference is the LAME encoder delay; FhG delay 1160 [C]. Whether the decoder part is 528 or 529 is stated both ways in sources [C, conflicting].

Correction rule candidates (all U, to be tested with our own files):
1. Decode with a decoder that honours LAME gapless info and treat sample 0 as the first sample after the encoder delay. Record this convention (`mp3_origin = lame_skip | frame0`) in the cue data.
2. When importing from an app with a known quirk, apply a per-app/per-version offset constant stored in the import profile, not hard-coded, and show it to the user.
3. Detect [V, replaces the first draft]: classify the file as the converters do: (a) no Xing/Info frame; (b) Xing/Info frame with a valid LAME tag (check the tag CRC); (c) Xing/Info frame with no LAME tag, a lavc/lavf tag, or an invalid CRC. Record the class and the decoder in the cue data. Do not assume 1105: that is LAME's encoder plus decoder delay for files with a LAME header, and it is not the cause of the 26 ms app-to-app shift. First draft text: "if not, assume 1105 (decoder-dependent, 529 + 576) [U]".
4. Avoid the problem for new data: store positions for our own cues against a content-anchored time base (see Part C).

Non-MP3 formats (FLAC, WAV, AIFF, AAC/M4A with edit lists) have fewer problems; AAC has priming samples too [U].

## A11. Comparison table

| Tool | Where | Format | Documentation | Position unit | Cue types | Hot cue slots | Loops | Grid | File move / re-encode |
|---|---|---|---|---|---|---|---|---|---|
| rekordbox desktop | SQLite master.db | SQLite, SQLCipher [V] | pyrekordbox (MIT, community) | ms, plus 1/150 s frames [V] | hot (Kind above 0), memory (Kind 0), loop, active loop flag [V] | 16 (8 on CDJ-3000) [V] | many; 10 memory cues [U] | grid in analysis file; XML TEMPO list | path-based, relink |
| rekordbox XML | XML file | XML | Pioneer PDF + pyrekordbox | seconds (float) | cue, fade-in, fade-out, load, loop | A..; Num 0.., -1 memory | Type 4, Start/End | TEMPO list (several allowed) | Location path |
| rekordbox USB | export.pdb + ANLZ | DeviceSQL + tagged binary | Deep Symmetry (reverse-engineered) | ms | hot, memory, loop (PCOB/PCO2) | >3 in PCO2 | loop-out ms, beat fractions | PQTZ per beat, BPM x 100 | path strings; rebuilt from desktop |
| Serato | GEOB tags (MP3, AIFF), MP4 atoms, FLAC/Ogg comments + _Serato_ [V] | binary, base64 | Holthuis docs (CC BY-SA) | ms (cues), s (Flip), float32 (grid) | cue, loop, Flip, colour, BPMLOCK | 8 [V] (legacy Markers_: 5 cue entries) | 8 [V] | anchors + terminal BPM | tags travel; lost if stripped; MP3 offset per decoder |
| Traktor | collection.nml + TRAKTOR4 private tag in files [V] | XML (+ binary tag) | community only | ms (START) [V] | TYPE 0 cue, 1 fade-in, 2 fade-out, 3 load, 4 grid, 5 loop [V] | 8 (slot numbering unresolved) [V] | TYPE 5 | GRID cue (TYPE 4) + BPM | path-based; tags travel if written |
| Mixxx | SQLite mixxxdb.sqlite, `cues` table | SQLite + beats blob [V] | source (GPLv2), schema.xml | engine samples (stereo-doubled) in DB [V] | 1 hot, 2 main, 4 loop, 5 jump, 6 intro, 7 outro [V] | many (count not verified) | yes (type 4) | beats blob + version | path-based |
| VirtualDJ | database.xml (per drive plus home folder) [V] | XML | wiki partial | s (v8 float), samples (v6) [V] | hotcue (no Type), action, remix, automix, beatgrid POIs [V] | about 99 (forum) [V] | saved loops (beat length, slot) | beatgrid POI(s) + Scan Bpm [V] | path + size |
| Engine DJ | SQLite blobs; p.db in Prime 1.x, Database2 in 2.0+ [V] | zlib blobs | Mixxx wiki (Prime 1.x only) | samples | quick cue, loop, main cue | 8 | 8 | multi-marker, default and adjusted | path per drive |
| djay Pro | own library DB (MediaLibrary.db, proprietary) [V] | not documented | none (community decodes) | unknown | cues, loops | not verified | not verified | not verified | reads Serato tags; own DB wins [V] |
| DJ.Studio | .djs project [U] | not documented | none | unknown | transitions; per-track automation lanes (vendor help) [V] | n/a | n/a | n/a | project-level; reads rekordbox, Traktor, Serato, VDJ, Engine libraries [V] |
| Ableton | .asd sidecar + .als | binary / XML-gz | AbletonParsing (MIT, v9/10 only) | seconds and beats per warp marker [V] | warp markers, clips | n/a | clip loops | warp markers (>= 2) | sidecar must stay beside file |

## A12. Lowest common denominator vs richest model

**Lowest common denominator (what every app can hold):**
- A list of points, each a time position, with an optional name and colour.
- Types: cue (hot or memory), loop (start and end).
- One beat anchor plus constant BPM.
- Up to 8 numbered hot cues.

**Richest model (union of all):**
- Time stored in more than one unit (ms, seconds, samples, beats) with the sample rate and decoder convention recorded.
- Types: hot cue (slot), memory cue, load, fade-in, fade-out, loop with beat-length fraction, saved loop with auto-trigger, active loop flag, remix points, automix points (tempo/cut/fade/full, in/out), action POI (script), Flip (jumps, censor with speed factor, loop flag, enabled flag).
- Multi-marker dynamic grid with beat-in-bar, BPM per segment, lock flag.
- Colour as RGB or palette id; name up to 255 bytes UTF-8; comment; display order; track colour; rating/other metadata kept separately.
- Per-source provenance: app, version, original unit, original values (so we can write back exactly).

**A neutral cue model must therefore have:**
1. `position_frames` (integer sample frame at a declared sample rate and declared decoder origin) as the master value, plus the original numeric value and unit for lossless round trip.
2. `kind` enum covering the union above, with an `extra` map for app-specific kinds that we keep but do not act on.
3. `slot` (nullable), `name`, `colour` (RGB plus optional source palette id), `end_frame` (nullable), `loop_beats` (nullable rational), flags: locked, active, auto-trigger, enabled.
4. A grid object: list of anchors (frame, beat_index, bpm, beat_in_bar), lock flag, and a `source_precision` note.
5. A `time_origin` field for MP3 and AAC (e.g. `decoded_lame`, `decoded_frame0`, offset samples).
6. A track identity block: content fingerprint, path hints, size, duration, format.
7. For round trip, a `raw` blob per source app that we never edit.
8. A separate extensible `events` list for our automation (Part C).
9. [V] `source_unit` per value with its own rounding rule: Serato cues are whole ms; rekordbox ANLZ whole ms (master.db also has 1/150 s frames); Traktor ms as doubles; VirtualDJ v8 seconds as float; Engine and Mixxx samples; Serato grid float32. A position written to Serato or rekordbox can only be as exact as 1 ms.
10. [V] Slot numbering per app kept in the raw blob: Serato 0 to 7, rekordbox XML 0 = A but ANLZ 1 = A, Traktor unresolved, Mixxx 0 first, VirtualDJ Num starting at 1 in the v8 example.
11. [V] MP3 `time_origin` must hold the offset class (A10 case a, b or c), the decoder used and the constant applied, not a single default.

---

# PART B: Prior art for per-track automation stored beside a song

## B1. Serato Flip

- **Recorded:** discrete events only. Subentries are either a jump (source and target positions, doubles in seconds) or a playback/censor event (start, end, speed factor; -1.0 means reverse/censor, followed by a jump back to where the track would have been). The last event is always a jump (the stop moment, target = first event if looping). An entry also has an index, an enabled flag, a name and a loop flag [C].
- **Time base:** seconds as 64-bit doubles [C].
- **Stored:** as a `FLIP` entry inside the `Serato Markers2` GEOB tag in the audio file itself [C]. Serato support says Flip info is saved in the song's metadata and creates no separate file [C].
- **Follows file:** yes, as long as the tags are kept. Lost on tag strip or re-encode [U].
- **Sharing:** only by sharing the file (with tags). No separate export [partly U]. Reading by other apps unconfirmed [U]; the Mixxx import code I read handles cues, loops and colours from Markers2 and shows no Flip handling [V, C].
- **Complaints / limits:** a paid add-on [C]; 6 Flips per track, confirmed on Serato's own product page (via search summary), one active at a time [V, C]; Flip name field is 1 to 11 bytes [V, C]; small silent gaps on some cue jumps reported once [C as one forum thread]; no effects or parameter curves; time in seconds means a later grid correction does not move the Flip [U inference].

## B2. VirtualDJ

- **Action POIs:** a script action runs when the playhead reaches a point (e.g. "goto +32") [C]. This is discrete, can call any VDJscript command, so in principle effect on/off, effect parameter set, or filter set, at a position [U on what is practical; VDJscript can set parameters].
- **Time base:** POI position is seconds in v8 (float) and samples in the old v6 element [V]; script text may use beats relative [U].
- **Stored:** `Poi` in database.xml, keyed by file path/size [C]; not in the audio file.
- **Follow file:** path-based; moving breaks the link unless the user uses relocation tools; the database is XML and users edit it by hand with risk (database "picky") [C].
- **Share:** only by copying database entries or by tools; no first-class export [U].
- **Other:** Automix POIs (per-track mix in/out points), Remix points [C]. "Sandbox" and "automation" per-track features: I found nothing documented [U]. VirtualDJ also has per-track OS2L "show per track" lighting integration (a wiki page title exists) [C that the page exists, content not read].
- **Complaints:** lost cue points threads exist; backups of POIs requested [C that threads exist].

## B3. rekordbox

- Per-track: cues, memory cues, loops, active loop flag, hot-cue auto-load (hardware setting), phrase/lighting analysis (`PSSI`) [C].
- Mix Point Link relies on user-placed hot or memory cues; the FAQ does not say where the link itself is saved [V, C]. Related Tracks, not automation [C].
- Per-track FX memory: none documented [U; I found none].
- Continuous curves: none [U].
- Sharing: via XML (cues, grid) and USB export [C]; phrase/lighting data is analysed, not user-authored.
- Complaints: one set of cues per track regardless of playlist (users ask for playlist-specific cues) [C].

## B4. Traktor

- Per-track beyond cues: grid, loops, load/fade markers, stems "stem" settings per track in Traktor 3+ (stem on/off states are a deck state, not stored per track) [U].
- Remix decks / Sample sets store step patterns (discrete triggers) in separate .trak/.rem files [U].
- No per-track automation found [U].

## B5. Mixxx

- **Macros (Janek Fischer, GSoC 2020):** records cue jumps and censor actions, modelled on Serato Flip; loop mode was undecided. Macros are bound to a single track; stored as a database table (name, id, track link, array of actions) with a protobuf serialization. Time base left open: hotcue-relative (movable) versus timestamp (persistent but breaks if track offset changes). Status in log ended Aug 2020 with recording and playback working; no visual feedback apart from controllers [C]. An older experimental branch stored macros as XML and Lua and could record crossfader, channel volumes, filters, master volume, balance and rates, with automatic simplification so recordings can be hand-edited [C]. [V] Status: the GSoC pull request ("GSoC 2020: Mixxx Macros [Moved]", #2989) was closed on 2021-11-18 as a draft; the wiki page has no release statement; the Mixxx 2.5 controls manual has no macro control in the 380 KB I could read; the 2.5.x and 2.6 beta announcements do not mention macros [C]. Conclusion: not shipped in 2.5 stable, as far as public documents show. Source paths I guessed for macro files returned 404, which is weak evidence [U]. A feature request for Serato-style flips exists (Launchpad bug 1768113, wishlist) [C].
- Per-track effect state: none known [U].
- Value to us: the two time-base options and the "simplify on record" idea.

## B6. Engine DJ

- Quick cues, loops, grid only [C]. No automation found [U].

## B7. djay Pro

- Automix (transition styles, including Neural Mix based transitions) are generated at play time; per-track transition points exist as "start/end" settings [U]. Neural Mix stem separation is applied live; per-track presets are not documented [U]. Nothing portable found.

## B8. DJ.Studio and timeline tools

- A project (`.djs`) holds the tracks on a timeline, transitions with automation lanes (EQ, volume, filter, delay, reverb, stems) [C as vendor claim]. [V] DJ.Studio's help page says automation is set per track or sample: volume, EQ high/mid/low, filter, noise, pitch, plus effect parameters (up to 5 effects per project; VST/AU supported), with points added by shortcut and drag, and a "Reset All Track Automations" command. It says automation on a copied section does not carry over, and describes presets for effect blocks but no export of curves [C, vendor]. Time base inside: unknown [U]. So it is per track inside a project, and not portable; reusing a track in a second mix does not carry it (inference from the copy note, U).
- Export: Ableton Live project folder with volume, EQ and effect automation, audio files included; rekordbox export for cues/playlists [C as vendor claim].
- Limitation stated by a vendor guide: complex effects, stem edits or automation survive only in rendered audio or a DAW project [C as vendor text].

## B9. Ableton Live

- Clip envelopes: automation drawn per clip, stored in the Set (.als), time in beats relative to the clip [U]. Warp markers: beats against audio time, stored in the Set and mirrored in the `.asd` sidecar beside the audio file [C for .asd; U for envelope location].
- Follows file: Set references the audio by path; "Collect All and Save" copies audio into the project folder (behaviour of .asd copy U).
- Sharing: whole project folder.
- Complaints: warp markers lost when the .asd is not beside the sample [C].

## B10. Native Instruments Stems / Maschine patterns

- Stems: a file format (MP4 with 4 stems + master) with metadata for stem names/colours; no automation [U].
- Maschine patterns: discrete note events in beats within a project [U].

## B11. Mixed In Key, Platinum Notes (destructive counter-examples)

- Mixed In Key writes key (and energy) into file tags and cue points into Serato/Traktor/rekordbox formats; it also writes into the audio file's tags [U on exact tags]. Platinum Notes rewrites the audio (level, pitch correction) producing a new file [U]. Both show the cost of in-file/destructive approaches: tag loss on convert, re-encode, user trust. No automation.

## B12. DAW projects and non-destructive editing patterns

- **DAWproject (Bitwig + PreSonus):** open XML container. Automation covers tempo, signature, MIDI, volume, pan, mute, sends, plugin and built-in device parameters; time unit can be seconds or beats and mixed [C]. [V] The unit is a `timeUnit` on the timeline (Points are a timeline type), inherited from the enclosing scope, default beats; it is not set per point [C]. DAWproject is MIT licensed [C].
- **XMP sidecar (photo editors):** edits stored as XML next to the raw file; Lightroom and Camera Raw write `.xmp` next to the image, and there is a standard (ISO 16684) for embedded and sidecar XMP [U for specifics, well-established]. Lost when files move without the sidecar; widely accepted because it is human-readable and portable.
- **Video edit decision lists:** CMX3600 EDL (timecode in/out), AAF, OpenTimelineIO (OTIO; JSON, rational time = value / rate, references media by URL plus optional checksum-like metadata) [U, from knowledge].
- **Pattern:** project references media by path plus checks; edits are a list of events or lanes; relink workflow exists.

## B13. Summary of prior art

| Feature | Discrete only? | Time base | Stored | Follows file | Share/export |
|---|---|---|---|---|---|
| Serato Flip | yes (jump, censor) | seconds (double) | tag in file | yes if tags kept | file only |
| VirtualDJ action POI | yes (script at point) | seconds/samples (version) | database.xml | path/size | database copy |
| Mixxx Macros | yes (jump, censor); older branch had continuous controls; never shipped [V] | open (hotcue or timestamp) | DB table, protobuf (prototype) | track ID | none |
| rekordbox Mix Point Link / phrases | n/a | ms | DB + ANLZ | path | XML/USB |
| DJ.Studio | continuous lanes per track inside a project (vendor help) [V] | unknown | .djs project | per project | .djs, Ableton export (vendor claim) |
| Ableton clip envelope | continuous | beats | Set | per Set | project folder |
| DAWproject | continuous | seconds or beats (timeline unit, default beats) [V] | XML zip | per project | open standard (MIT) |
| XMP / EDL / OTIO | n/a / discrete / discrete | n/a / timecode / rational | sidecar / file | sidecar needed | yes |

**Gap found:** [V] no live DJ app stores continuous effect/filter/EQ/stem moves per track; DJ.Studio stores per-track curves inside a project, but not as portable data. No tool stores them as portable, shareable per-track data. Serato Flip is the closest precedent for "per-track, in the file, discrete". DAWs have the curve model but are per project. This supports "controller cues" being a real gap, and also means no standard to copy.

---

# PART C: Recommendations

## C1. Storage approach

Recommended: **combination, database primary, sidecar secondary, no audio-tag writes for automation.**

| Option | Pros | Cons |
|---|---|---|
| App database keyed by content fingerprint | Survives rename and move (match by fingerprint, not path); fast; atomic; handles huge libraries; versioned schema | Not portable by itself; lost if DB lost; fingerprint must survive re-tagging |
| Sidecar file beside song (e.g. `song.mp3.cc.json`) | Easy to copy with the song; human readable; user can back up; shareable by sending two files | Gets orphaned when the song is moved without it (Ableton .asd lesson [C]); clutter; sync tools may skip it |
| Tags in audio file | Travels with the file (Serato model) | Lost on strip/convert [U]; size limits per frame; other apps and tag editors may corrupt; cloud/streaming files cannot be written; violates "never written into audio" requirement |

Fingerprint design (U, my proposal): hash of decoded audio (e.g. SHA-256 of the first N seconds of PCM after fixed decode, plus duration) for exact identity; an acoustic fingerprint (e.g. Chromaprint) as fuzzy fallback for re-encodes. Keep path hints as a cache only. Store both: the DB looks up by hash, then by path, then asks the user to relink.

Sharing between machines: export a package of sidecars (zip) with fingerprints; import matches by fingerprint. Re-encoded copies on another machine can match on acoustic fingerprint with a computed time offset (cross-correlation) applied to the events.

## C2. Time base

Recommended: **store both, with beats as the authoring base and a frame-accurate anchor.**
- Author in beats against the track's beat grid (moves follow the music; fits DJ thinking; Ableton and DAWs do this [C for warp in beats]).
- Also store `anchor_frame` (sample frame at declared sample rate and decoder origin) and the grid revision id the beats were authored against.
- When the grid is later corrected: the events keep their musical meaning (bar/beat) by default, because the DJ chose "at the drop" not "at 61.2 s". Offer an option to "keep absolute time" instead. This is the Mixxx macro dilemma (hotcue-relative vs timestamp) [C]. Keep a per-event or per-track flag; default beat-relative, with an audit list of events whose time moved more than a threshold.
- For events that must hit a transient (a cut at a snare), store a `snap` hint in addition.
- Always store `origin_convention` for MP3 (see A10) so frames are reproducible. [V] Make it a record: offset class (no info frame, valid LAME tag, or invalid/absent LAME tag), decoder name and version, and the offset in frames. Our own decoder should skip the Xing/Info frame always, so our own events never carry the 26 ms ambiguity.

## C3. Continuous moves and discrete actions

- Continuous: breakpoint curves per parameter: list of (t, value, curve shape) with shape in {step, linear, ease/bezier-like, exponential}. Values in normalised 0 to 1 plus a stored parameter range and unit so the meaning survives a plug-in change. Simplify on record (drop points within tolerance), as the old Mixxx branch did [C]. Alternatives: store sampled arrays at fixed rate (bigger, no editing).
- Discrete: typed events with beat time and payload: jump (source, target), loop on/off, effect on/off, stem mute/solo, layer trigger, cue trigger, tempo bend. Reuse the Flip pairing idea: a reverse/censor event always followed by a "resume" jump [C].
- Layout: `lanes: [{target, kind: curve|events, points|events}]` in a JSON (human-readable, easy to diff) or CBOR/protobuf for compactness; JSON with a schema version is fine at this size (tens of KB per track) [U].

## C4. Effect identity and versions

Record per lane: `effect_id` (stable string, e.g. `ns:vendor.name`), `effect_version` (semver of our DSP implementation), `param_id` (stable string, never an index), `param_range`, `unit`, and a `fallback` hint (nearest generic equivalent: filter, EQ band). On load, if the effect version differs: run a registered migration; if missing: bypass that lane and flag it. Keep a rendered "golden" test for each version so playback stays repeatable [U]. Do not store plug-in state blobs from third parties unless the plug-in format is licensed for it.

## C5. Open standards worth reusing

All from general knowledge [U] unless noted.
- **Open Sound Control timetags:** NTP-style 64-bit time; good for event timestamps in messages, poor for a stored beats model. Reuse the message addressing idea for `target` paths.
- **Standard MIDI File with tempo map:** a time base of ticks (PPQ) with a tempo track. Good precedent for "beats plus tempo map". Can carry CC automation as continuous events. Usable as an interchange for lanes that map to CC.
- **CLAP parameter events:** per-parameter events with sample-accurate time, stable parameter IDs, value and modulation. Very good model for effect param identity (stable IDs, ranges) and for playback in a host.
- **AAF / OpenTimelineIO:** edit lists with rational time and media references; useful for the jump-list part (Flip-like edits) and for exchanging with video/DAW tools.
- **DAWproject:** open XML container; automation of parameters in seconds or beats; Bitwig and PreSonus support [C]. Best candidate for exporting a track's automation to a DAW.
- **XMP (ISO 16684):** a sidecar convention and namespace; could carry a pointer (the fingerprint and our package id) but not the curves.
- **JSON Schema** for our own sidecar, versioned.

Do not adopt: proprietary formats (.asd, .als, .djs) for our primary store.

## C6. Export to other DJ apps

- Export only what the target app can represent. Cues, loops, colours, names and grid: write in the target's native format; use the per-app MP3 offset profile (A10; built from the file class and the decoder, not a single constant) and show the user the offset applied.
- Hot cue count overflow: demote extras to memory cues or drop with a report. Names longer than limits: truncate and report.
- Beat grid: if target supports only single anchor plus BPM, flatten a dynamic grid (warn; offer "export from the point you choose").
- Controller cues (automation): no target app has a place for them [C from B13]. Options: (1) omit; (2) emit a memory cue per automation event cluster named like "CC: filter sweep" so the DJ sees where moves happen; (3) for Serato, emit Flip-compatible entries only for the pure jump/censor subset [U on practicality; do not claim exact fidelity]. Always keep the full data in our sidecar and tell the user it is not exported.
- Never write into the audio file for our own data. For Serato/Mixxx-style interchange that must go into tags, write only the target's cue and grid tags, after a backup option, since tag writes are destructive to the user's file tags [inference].
- Round trip: keep the `raw` source blob and original unit so re-import of our own export is lossless.

---

## Sources (accessed 2026-11-13)

Fetched pages:
- https://github.com/Holzhaus/serato-tags/blob/main/docs/serato_markers2.md (Markers2 and FLIP)
- https://github.com/Holzhaus/serato-tags/blob/main/docs/serato_markers_.md (Markers_)
- https://github.com/Holzhaus/serato-tags/blob/main/docs/serato_beatgrid.md (BeatGrid)
- https://homepages.rub.de/jan.holthuis/reversing-seratos-geob-tags.html (Serato GEOB frames, Markers2 hot cue ms)
- https://github.com/mixxxdj/mixxx/wiki/Serato-Database-Format (crate format)
- https://github.com/mixxxdj/mixxx/wiki/Engine-Library-Format (Engine DJ SQLite and blobs)
- https://github.com/mixxxdj/mixxx/wiki/Traktor%20cue%20storage%20format (Traktor; MP3 offset note)
- https://github.com/mixxxdj/mixxx/wiki/Macros-Project (Mixxx macros)
- https://github.com/mixxxdj/mixxx/wiki/Other-Programs-Cue-Storage-Formats (index only)
- https://djl-analysis.deepsymmetry.org/rekordbox-export-analysis/anlz.html (ANLZ)
- https://djl-analysis.deepsymmetry.org/rekordbox-export-analysis/exports.html (export.pdb)
- https://virtualdj.com/wiki/VDJ_database.html (VirtualDJ database)
- https://virtualdj.com/manuals/virtualdj/editors/poieditor.html (POI types)

Search results used (summaries only, not read in full):
- https://pyrekordbox.readthedocs.io/en/stable/formats/xml.html (rekordbox XML)
- https://community.enginedj.com/t/rekordbox-import-hotcue-offset/46395/ (hot cue offset thread)
- https://rekordbox.com/en/support/faq/mixpoint-link-6 (Mix Point Link)
- https://community.native-instruments.com/discussion/comment/210604 (TYPE 0 vs 3 tip)
- https://www.virtualdj.com/forums/237683/VirtualDJ_Technical_Support/Cues_from_mp3s_in_Serato_are_slightly_too_late.html (26 ms claim)
- https://github.com/mixxxdj/mixxx/pull/2119 (cue shift converter discussion)
- https://bugs.launchpad.net/bugs/1666275 (Mixxx offset bug)
- https://bugs.launchpad.net/mixxx/+bug/1934785 (FFmpeg 4.4 missing samples)
- https://bugs.openmpt.org/view.php?id=725 (529 vs 1105 sample skip)
- https://libmp3lame.web.app/article/how-libmp3lame-achieves-gapless-mp3-playback (LAME gapless)
- https://bugs.launchpad.net/mixxx/+bug/1768113 (Serato-style flips request)
- https://bazaar.launchpad.net/~daschuer/mixxx/features_banshee/view/head:/mixxx/README.macro (old macro prototype)
- https://support.serato.com/hc/en-us/articles/203157550 (Serato support, Flip metadata)
- https://www.digitaldjtips.com/how-to-make-dj-short-edits-dj-intro-edits-with-serato-flip/ (Flip, no separate file)
- https://djtechtools.com/2014/08/03/serato-flip/ (6 Flips per track)
- https://github.com/DBraun/AbletonParsing (.asd parser)
- https://forum.djtechtools.com/t/the-ableton-asd-file/37784 (asd location)
- https://help.ableton.com/hc/en-us/articles/9230108251164 (Auto-Warp, analysis files)
- https://github.com/bitwig/dawproject (DAWproject)
- https://support.presonus.com/hc/en-us/articles/19743606863629-Introducing-DAW-Project (DAWproject scope)
- https://help.dj.studio/en/articles/8842722-export-mix-to-rekordbox (DJ.Studio export)
- https://dj.studio/export (DJ.Studio export, vendor)
- https://community.pioneerdj.com/hc/en-us/community/posts/46494936012441-Feature-Request-Playlist-Specific-Memory-Hot-Cues (one cue set per track)

Added by the validation pass (2026-11-13):
- https://raw.githubusercontent.com/mixxxdj/mixxx/main/res/schema.xml (cues and library columns)
- https://raw.githubusercontent.com/mixxxdj/mixxx/main/src/track/cueinfo.h (cue types)
- https://raw.githubusercontent.com/mixxxdj/mixxx/main/src/track/cue.h (frame positions)
- https://raw.githubusercontent.com/mixxxdj/mixxx/main/src/library/dao/cuedao.cpp (engine-sample units)
- https://raw.githubusercontent.com/mixxxdj/mixxx/main/src/track/serato/tags.cpp (Serato import, offsets, limits)
- https://manual.mixxx.org/2.5/en/chapters/appendix/mixxx_controls (shift_cues controls)
- https://github.com/mixxxdj/mixxx/pull/1411 and /pull/2119 (Traktor and rekordbox cue import discussions)
- https://pyrekordbox.readthedocs.io/en/stable/formats/db6.html and https://github.com/dylanljones/pyrekordbox (master.db, licence)
- https://djl-analysis.deepsymmetry.org/rekordbox-export-analysis/anlz.html (PCPT, PCO2, PQT2)
- https://raw.githubusercontent.com/Holzhaus/serato-tags/main/docs/fileformats.md and the repository README (containers, licence)
- https://community.enginedj.com/t/bug-engine-dj-4-0-0-puts-all-traktor-hotcues-at-the-beginning-of-the-track/57113 (NML sample)
- https://hellricer.github.io/2021/05/05/decoding-traktor4-field.html (TRAKTOR4 tag, type list)
- https://dj-kb.readthedocs.io/dj_collection_converters/ (26 ms cases)
- https://github.com/digital-dj-tools/dj-data-converter (MIT, 26 ms feature)
- https://virtualdj.com/forums/228599/VirtualDJ_Technical_Support/POI_Backup%3F.html and https://virtualdj.com/forums/243632/General_Discussion/Cue_vs_POI.html (POI examples and units)
- https://virtualdj.com/wiki/VDJ_database.html and https://virtualdj.com/manuals/virtualdj/editors/poieditor.html (official)
- https://help.dj.studio/en/articles/8213331-automation-editor and https://help.dj.studio/en/articles/8365382-locating-integration-folders
- https://www.digitaldjtips.com/dj-software-secrets/ (where each app keeps data; secondary)
- https://rekordbox.com/en/support/faq/mixpoint-link-6/ (Mix Point Link)
- https://community.enginedj.com/t/maximum-number-of-memory-cues/44089 (Engine 8 hot cues)
- https://github.com/bitwig/dawproject and https://github.com/DBraun/AbletonParsing (licences, units)
- https://github.com/Deep-Symmetry/beat-link and https://github.com/Deep-Symmetry/crate-digger (EPL-2.0 licences)

Not retrieved but referenced as primary sources worth reading next: Pioneer "xml_format_list.pdf"; pyrekordbox ANLZ page https://pyrekordbox.readthedocs.io/en/stable/formats/anlz.html; Mixxx source `src/library/schema.xml` and `src/library/cue.*`; OpenTimelineIO docs; CLAP spec (github.com/free-audio/clap); OSC 1.0 spec; ISO 16684 (XMP).

## What I could not verify (first-draft detail, superseded)

[V] This is the first-draft list, kept for the record. The current list is near the top of the report and the status of each item is in the validation table.

1. Mixxx `cues` table: columns and units (page 404; recollection only).
2. Traktor TYPE numbers 1, 2, 4, 5, START/LEN units, tag writes into audio files.
3. VirtualDJ: POI Num/Type values, v8 position unit, per-drive database files, any "sandbox" or "automation" feature.
4. rekordbox: master.db schema and encryption, hot cue maximum, active-loop storage field, any per-track FX memory.
5. Serato: whether non-Serato apps read Flip; Offsets_ and Overview contents; FLAC/MP4/AIFF/WAV tag containers; licence of the serato-tags docs repo; 8 hot cue limit; Serato database V2 internals.
6. MP3 offset: official correction constants for Serato, rekordbox, Traktor, VirtualDJ; the "26 ms" claim is a forum claim; the 1105-sample default is my inference.
7. djay Pro, Cross DJ, DJ.Studio internals; DJ.Studio claims come from vendor pages.
8. Ableton clip envelope storage location and "Collect All and Save" and .asd behaviour.
9. Mixed In Key / Platinum Notes behaviours (from general knowledge).
10. DAWproject per-point time unit; OSC timetag, SMF, CLAP, AAF/OTIO, XMP details (general knowledge, not fetched).
11. Whether Mixxx macros are available in current stable releases (docs dated 2020).
12. Open-source parser licences: pyrekordbox, AbletonParsing, dj-data-converter, Crate Digger/Beat Link (only the MPL-2.0 statement for Deep Symmetry UI source was seen).


---

## Validation pass (2026-11-13)

Checker: an independent second researcher. Rule used: nothing in the first draft counted as right until I saw a source. Where a source was a forum or a search summary, the note says so. The Pioneer "xml_format_list.pdf" returned HTTP 403, so the rekordbox XML facts below come from the pyrekordbox format page, which reproduces the same fields. Several vendor pages (Serato support, rekordbox manual PDFs) returned 403 or redirects; in those cases the claim rests on a search summary and says so.

Verdict words: **confirmed** (source agrees with the draft), **corrected** (draft changed or completed; the draft wording is quoted), **wrong** (draft claim is contradicted), **still unverified** (real attempt made, no source; the note says what would settle it).

| # | Claim (first-draft wording) | Verdict | Source URL | Note |
|---|---|---|---|---|
| 1 | Mixxx `cues` columns "roughly id, track_id, type, position, length, hotcue, label, color; position in sample frames times 2" | confirmed | https://raw.githubusercontent.com/mixxxdj/mixxx/main/res/schema.xml ; https://raw.githubusercontent.com/mixxxdj/mixxx/main/src/library/dao/cuedao.cpp | Columns exact. `color` added in schema revision 27. DB position and length are engine samples (per channel, so stereo frames x 2). In memory Mixxx uses frames. |
| 2 | Mixxx cue types "cue, hot cue, loop, intro/outro markers, main cue" | corrected | https://raw.githubusercontent.com/mixxxdj/mixxx/main/src/track/cueinfo.h | Numeric: 0 invalid, 1 hot cue, 2 main cue, 3 beat (unused), 4 loop, 5 jump, 6 intro, 7 outro, 8 audible-sound range (hidden). Jump type was missing from the draft. |
| 3 | Mixxx beat grid "protobuf blob in the track row" | still unverified | https://raw.githubusercontent.com/mixxxdj/mixxx/main/res/schema.xml | Blob confirmed (`beats`, plus `beats_version`, `beats_sub_version`, `bpm`, `bpm_lock`). Protobuf encoding not seen. Settle by reading the beats code in src/track. |
| 4 | "Mixxx 2.4 has a control to shift cues" | corrected | https://manual.mixxx.org/2.5/en/chapters/appendix/mixxx_controls | `shift_cues_earlier`, `shift_cues_later` (10 ms) and the `_small` variants (1 ms), added in 2.3.0. PR #2737 merged May 2020. |
| 5 | Mixxx imports Serato tags and can write some back | confirmed | https://raw.githubusercontent.com/mixxxdj/mixxx/main/src/track/serato/tags.cpp | Source has import and export. Imports 8 hot cues and loops, ignores black cues at 0, applies the MP3 offset. |
| 6 | "Mixxx is GPL" | confirmed | https://github.com/mixxxdj/mixxx | GPLv2 per the README. |
| 7 | Mixxx Macros: bound to one track, DB table, protobuf, jump and censor | confirmed | https://github.com/mixxxdj/mixxx/wiki/Macros-Project | Wiki last edited 2020-08-31. Time base left open (hotcue vs timestamp). |
| 8 | Macros "never a finished feature [C, status of current builds U]" | confirmed | https://github.com/mixxxdj/mixxx/issues?q=macros+gsoc+2020 ; https://manual.mixxx.org/2.5/en/chapters/appendix/mixxx_controls ; https://mixxx.org/news/2026-03-27-mixxx-2_5_6-released/ | PR #2989 "GSoC 2020: Mixxx Macros [Moved]" closed 2021-11-18 as draft. No macro control in the 2.5 controls manual text I could read (about 250 KB, read in three parts, the last part only partly). No mention in 2.5.x or 2.6 beta posts. Status now settled as "not shipped in 2.5 stable" with the stated limits. |
| 9 | Traktor TYPE 0 = cue, 3 = load [forum tip] | confirmed | https://hellricer.github.io/2021/05/05/decoding-traktor4-field.html ; https://community.enginedj.com/t/bug-engine-dj-4-0-0-puts-all-traktor-hotcues-at-the-beginning-of-the-track/57113 | Community only. No official NI spec exists. |
| 10 | Traktor TYPE "likely 1 fade-in, 2 fade-out, 4 grid, 5 loop [U]" | confirmed | https://hellricer.github.io/2021/05/05/decoding-traktor4-field.html ; https://github.com/mixxxdj/mixxx/pull/1411 | Two independent community lists give 0 cue, 1 in, 2 out, 3 load, 4 grid, 5 loop. Mixxx PR uses 0 and 4. Still community, so settle by exporting a track with one of each. |
| 11 | Traktor START and LEN "in milliseconds [U]" | corrected | https://github.com/mixxxdj/mixxx/pull/1411 | START is ms (PR author says so). LEN unit not stated anywhere I found. |
| 12 | Traktor LEN unit | still unverified | same | Samples show LEN 0.0 for plain cues. Settle by saving a 4-beat loop at a known BPM and reading LEN. |
| 13 | Traktor HOTCUE "slot index; -1 for non-hot" | still unverified | https://community.enginedj.com/t/bug-engine-dj-4-0-0-puts-all-traktor-hotcues-at-the-beginning-of-the-track/57113 | -1 confirmed. Whether slot 1 is stored as 0 or 1 is contested: one sample shows hot cues 1, 2 and a load cue with 0; a forum thread claims off by one. Settle by setting hot cue 1 only. |
| 14 | Traktor tag writing "limited PRIV/TRAK3 tags; unconfirmed" | corrected | https://hellricer.github.io/2021/05/05/decoding-traktor4-field.html ; https://docs.native-instruments.com/online-guides/traktor-pro-manual/en/managing-your-track-collection | The field is TRAKTOR4 (private ID3), holds cues and grid per the community decode. NI manual confirms "Traktor specific tags" exist but not their content. Frame layout and WAV behaviour not verified. |
| 15 | Traktor grid is a CUE_V2 with a GRID tag, one anchor plus BPM | confirmed | https://github.com/lvndry/euphoria/pull/71 (via search) ; https://github.com/mixxxdj/mixxx/pull/1411 | TYPE 4 with a GRID child holding BPM. Single anchor assumption not contradicted. |
| 16 | rekordbox XML POSITION_MARK Type 0 to 4, Num 0 = A, -1 memory, Start/End seconds | confirmed | https://pyrekordbox.readthedocs.io/en/stable/formats/xml.html | Types: cue 0, fade-in 1, fade-out 2, load 3, loop 4. Pioneer PDF not retrieved (403). |
| 17 | XML TEMPO: Inizio seconds, Bpm, Metro, Battito; several allowed | confirmed | same | Page says Bpm unit is listed as seconds, which looks like a typo in the source. |
| 18 | ANLZ cue entries: ms times, hot cue 1 up, memory 0, loop-out ms | confirmed | https://djl-analysis.deepsymmetry.org/rekordbox-export-analysis/anlz.html | PCPT (older) and PCP2 (extended). PCPT `status` 4 = active loop. |
| 19 | PCO2 colour, comment, loop beat fractions (4/1, 1/2) | confirmed | same | Colour code 0 = default green; palette 1 to 0x3e; RGB bytes; memory/loop colour is a colour-table id. |
| 20 | PQTZ per beat, BPM x 100, ms | confirmed | same | |
| 21 | PQT2 "extended grid (page did not cover it) [U]" | corrected | same | Two header entries in PQTZ format, an entry count, then 2-byte entries of undecoded meaning. |
| 22 | master.db "encrypted in recent versions; schema U" | corrected | https://pyrekordbox.readthedocs.io/en/stable/formats/db6.html | SQLCipher. `djmdCue`: InMsec, OutMsec (-1 if not loop), InFrame/OutFrame (1/150 s), MPEG frame and byte-offset fields, Kind (0 memory, else hot cue number), Color, ActiveLoop, Comment. Key handling intentionally not recorded here. |
| 23 | rekordbox hot cues "A to H" (8) | wrong | https://docs.pioneerdj.com/manuals/DDJ_FLX2_DRI1917A_manual/?Page=82 (via search summary) | Desktop stores up to 16 hot cues per track; CDJ-3000 hardware 8. Direct manual page not read (redirect, then 404). Settle by creating 17 hot cues in rekordbox. |
| 24 | rekordbox memory cues "many [U]" | still unverified | https://www.digitaldjtips.com/rekordbox-trick-cues-same-track/ (search) | Secondary article says 10. Pioneer FAQ mentions an "upper limit" setting without values. |
| 25 | Active-loop flag location "not established" | confirmed | https://pyrekordbox.readthedocs.io/en/stable/formats/db6.html ; ANLZ page above | Present in master.db (`ActiveLoop`) and in ANLZ (`status` 4). Resolved. |
| 26 | pyrekordbox licence "MIT [U]" | confirmed | https://github.com/dylanljones/pyrekordbox | MIT. Tested on rekordbox 5.8.6, 6.7.7, 7.0.9. |
| 27 | Mix Point Link relies on user-placed hot or memory cues | confirmed | https://rekordbox.com/en/support/faq/mixpoint-link-6/ | FAQ does not say where the link is stored. |
| 28 | Serato Markers_: 14 entries x 22 bytes, ms in serato32, type 1 cue / 3 loop | confirmed | https://github.com/Holzhaus/serato-tags/blob/main/docs/serato_markers_.md | Positions are 3-byte values in a 4-byte 7-bit-per-byte form. Unset = 7f 7f 7f 7f. |
| 29 | Serato Markers_ "5 cues and 9 loops" | corrected | https://raw.githubusercontent.com/mixxxdj/mixxx/main/src/track/serato/tags.cpp | 14 entries and 5 cue slots confirmed (Mixxx constant). The other 9 entries are loop-type in the legacy tag, but Serato offers 8 loops, and Mixxx imports loop indices 0 to 7. |
| 30 | Serato Markers2 types COLOR, CUE, LOOP, BPMLOCK, FLIP and fields | confirmed | https://github.com/Holzhaus/serato-tags/blob/main/docs/serato_markers2.md | Added limits: cue name 1 to 51 bytes, Flip name 1 to 11 bytes. LOOP colour is ARGB. |
| 31 | Serato "8 hot cues in current Serato [U]" | confirmed | tags.cpp (above); https://support.serato.com/hc/en-us/articles/10173685541775 (403, via search) | Mixxx accepts indices 0 to 7. Serato's own "up to 8 saved loops" seen via search summary. The "8 cue points" statement itself is from third-party guides, so the code is the better evidence. |
| 32 | Serato BeatGrid: 32-bit float positions, terminal marker BPM | confirmed | https://github.com/Holzhaus/serato-tags/blob/main/docs/serato_beatgrid.md (as cited in draft) | Not re-fetched in full; the repository README lists it as "mostly done". |
| 33 | Serato prefers Markers_ over Markers2 when both exist | confirmed | tags.cpp (above) | Mixxx reads Markers2 first then lets Markers_ overwrite, and says this mirrors Serato. |
| 34 | Serato other containers "FLAC, MP4, AIFF, WAV [partly U]" | corrected | https://raw.githubusercontent.com/Holzhaus/serato-tags/main/docs/fileformats.md | AIFF: ID3 GEOB. MP4/M4A: `----:com.serato.dj:*` atoms. FLAC: Vorbis comments (SERATO_MARKERS_V2, SERATO_BEATGRID, ...). Ogg: comment fields. FLAC has no legacy markers field listed. |
| 35 | Serato WAV container | still unverified | same | Listed as supported, not described. Settle by tagging a WAV in Serato and dumping its chunks. |
| 36 | Serato docs licence "not confirmed" | confirmed | https://github.com/Holzhaus/serato-tags | Scripts MIT; everything else CC BY-SA 4.0. Repository LICENSE file is MIT (copyright J. Holthuis). Do not copy the prose into our docs without share-alike terms; facts are fine. |
| 37 | Serato Flip: jump and censor subentries, doubles in seconds, last is a jump | confirmed | https://github.com/Holzhaus/serato-tags/blob/main/docs/serato_markers2.md | Type 0 jump (16 bytes), type 1 playback/censor (24 bytes, speed -1.0 censor). |
| 38 | Flip stored as FLIP entry in the audio file's Markers2 | confirmed | same; https://support.serato.com/hc/en-us/articles/203157550 (403; via search) | Serato support text, seen in a search snippet, says Flip info is saved to the song file metadata. |
| 39 | Serato Flip "6 per track in older write-ups" | confirmed | https://serato.com/dj/pro/expansions/flip (via search summary) | Vendor page gives six saved Flips per track; one active at a time. |
| 40 | Serato Flip readable by other apps | still unverified | https://raw.githubusercontent.com/mixxxdj/mixxx/main/src/track/serato/tags.cpp | Mixxx's import shows no Flip handling. Settle by checking Lexicon or rekordbuddy output, or test-load a Flipped file in Mixxx. |
| 41 | Serato Offsets_ contents; database V2 internals | still unverified | https://github.com/Holzhaus/serato-tags | Offsets_ listed "not started" by the docs project; MP3 only. |
| 42 | VirtualDJ Poi attributes Pos, Type, Point, Name, Num, Bpm, Size, Color, Slot | confirmed | https://virtualdj.com/wiki/VDJ_database.html | Wiki lists them without meanings. Scan Bpm = seconds per beat, confirmed. |
| 43 | VirtualDJ POI unit "seconds in v8, samples v7-era" | still unverified | https://virtualdj.com/forums/243632/General_Discussion/Cue_vs_POI.html ; https://virtualdj.com/forums/228599/VirtualDJ_Technical_Support/POI_Backup%3F.html | Forum: v6 `Cue` element integer samples, v8 `Poi` float time; poster says "nothing official". Official wiki is silent. Settle by adding a cue at a known time and reading Pos. Note: the old integer-sample element was v6, not v7. |
| 44 | VirtualDJ numeric POI Type values | corrected | same forum threads | Types are strings: automix (+ Point: realStart, fadeStart, cutStart, cutEnd, fadeEnd, realEnd), beatgrid, action (+ Action), remix. Hot cues have no Type, only Name and Num. |
| 45 | VirtualDJ action POIs run a script action at a point | confirmed | https://virtualdj.com/manuals/virtualdj/editors/poieditor.html | Example "goto +32". Remix up to unlimited, automix up to 8, load point 1 per file. |
| 46 | VirtualDJ "no dynamic grid [U]" | corrected | https://it.virtualdj.com/manuals/virtualdj/editors/poieditor/ (via search summary) | Manual describes extra beatgrid anchors for variable-BPM tracks. No database example seen. |
| 47 | VirtualDJ hot cue count "100+ in newer versions [U]" | corrected | https://virtualdj.com/forums/215743/VirtualDJ_Technical_Support/99_Cue_Points.html (via search) | Forum posts say 99 per track. Official POI page gives no maximum. Treat 99 as an unofficial figure. |
| 48 | VirtualDJ per-drive database files | confirmed | https://virtualdj.com/forums/247364/General_Discussion/Where_is_the_database.xml_file_gone..html (via search) | Community reports conflict by version and home-folder setting. |
| 49 | VirtualDJ can write cue points into file tags | still unverified | https://www.digitaldjtips.com/dj-software-secrets/ | Only a secondary article (MP3, FLAC, M4A, AIFF). No VirtualDJ page. |
| 50 | Engine layout m.db, p.db, sm.db, sp.db; zlib blobs, 8 + 8, samples | corrected | https://github.com/mixxxdj/mixxx/wiki/Engine-Library-Format ; https://community.enginedj.com/t/engine-upgrade-database-to-2-0-issues/35440/8 (via search) | All confirmed for Engine Prime 1.x (SC5000, schema 1.6.0, one device). Engine DJ 2.0 and later use `Engine Library/Database2/`, and a forum list of its files shows no p.db. Current layout unverified. |
| 51 | Engine 8 hot cues, 8 loops, main cue | confirmed | https://github.com/mixxxdj/mixxx/wiki/Engine-Library-Format ; https://community.enginedj.com/t/maximum-number-of-memory-cues/44089 | Community answer: "eight is maximum". |
| 52 | Engine `beatData` default and adjusted grids, markers, beat -4 to N+1 | confirmed | https://github.com/mixxxdj/mixxx/wiki/Engine-Library-Format | |
| 53 | djay Pro "app database (Core Data/SQLite-style)" | corrected | https://www.digitaldjtips.com/dj-software-secrets/ ; community threads via search | Own library database, not file tags; community describes a proprietary binary `MediaLibrary.db` (older: plist). "SQLite-style" not supported. A staffer says the djay DB overrides embedded Markers2 cues. |
| 54 | DJ.Studio `.djs` project file | still unverified | https://help.dj.studio/en/articles/8365382-locating-integration-folders | Page confirms libraries it reads (master.db, collection.nml, `_Serato_`, database.xml, m.db) but not .djs. Settle by saving a project and looking at the file. |
| 55 | DJ.Studio automation is "per project, not per track" | corrected | https://help.dj.studio/en/articles/8213331-automation-editor | It is per track inside a project: volume, EQ, filter, noise, pitch and effect parameters; "Reset All Track Automations". Not portable. Draft summary item 7 changed. |
| 56 | DJ.Studio exports to Ableton with automation | still unverified | https://dj.studio/export | Vendor claim only. Settle by exporting a short mix and opening the .als. |
| 57 | Ableton `.asd` sits beside the audio; holds warp markers; loss means re-warp | confirmed | https://forum.djtechtools.com/t/the-ableton-asd-file/37784 ; https://github.com/DBraun/AbletonParsing | Forum plus parser README. |
| 58 | Ableton clip envelopes live in the .als, not the .asd | still unverified | https://github.com/DBraun/AbletonParsing | Parser README does not mention envelopes. Settle by saving a clip with an envelope and comparing .als and .asd. |
| 59 | Ableton "Collect All and Save" and .asd files | still unverified | https://www.ableton.com/en/manual/managing-files-and-sets/ (403/summary only) | Settle by collecting a project and listing the folder. |
| 60 | AbletonParsing licence "U" | confirmed | https://github.com/DBraun/AbletonParsing | MIT. Tested on Live 9 and 10 files; Live 12 format not supported. Warp marker = seconds + beats. |
| 61 | DAWproject "unit per point not confirmed" | corrected | https://github.com/bitwig/dawproject | Unit is a `timeUnit` (beats or seconds) on the timeline, inherited from scope, default beats. Not per point. MIT licence. Point/interpolation details not read (reference page truncated). |
| 62 | MP3: LAME decoders skip 529 (no header) vs 1105 (LAME header); FhG 1160 | confirmed | https://bugs.openmpt.org/view.php?id=725 | 576 difference is LAME encoder delay. 528 vs 529 decoder delay is stated both ways in sources. |
| 63 | MP3 rule 3: "no LAME tag: assume 1105" | wrong | https://dj-kb.readthedocs.io/dj_collection_converters/ ; https://github.com/mixxxdj/mixxx/pull/2119 | The 1105 figure applies to files with a LAME header. The app-to-app shift is about 26 ms (one frame, 1152 samples at 44.1 kHz) caused by whether the Xing/Info frame is counted as audio. Rule replaced with a three-class check (see A10). Recommendation changed. |
| 64 | MP3 offsets: "no official correction rule; converters apply per-app constants [U on values]" | corrected | https://raw.githubusercontent.com/mixxxdj/mixxx/main/src/track/serato/tags.cpp ; https://dj-kb.readthedocs.io/dj_collection_converters/ | Found: Mixxx Serato-MP3 offsets (CoreAudio -12/-40/-60 ms by class; MAD or FFmpeg -26 ms at 44.1 kHz, -24 ms at 48 kHz) and the converter case table (0 or 26 ms). No vendor statement for rekordbox, Traktor or VirtualDJ. |
| 65 | "26 ms" Serato late-cue claim is "a forum claim" | confirmed | https://www.virtualdj.com/forums/237683/VirtualDJ_Technical_Support/Cues_from_mp3s_in_Serato_are_slightly_too_late.html (via search) ; dj-kb page above | Now supported by Mixxx's -26 ms constant and the converter docs. Official vendor statement still absent. |
| 66 | Rekordbuddy2 and DJCU correct the MP3 shift | still unverified | https://github.com/mixxxdj/mixxx/wiki/Traktor-cue-storage-format | Wiki mentions converters generally; I did not see the product names. dj-data-converter (MIT) does have a 26 ms correction feature. |
| 67 | VirtualDJ 50 ms | still unverified | https://dj-kb.readthedocs.io/dj_collection_converters/ | One third-party claim (Rekord Cloud). Settle by comparing one MP3 with an info frame in VirtualDJ and rekordbox. |
| 68 | Open-source parser licences (Crate Digger/Beat Link) | corrected | https://github.com/Deep-Symmetry/beat-link ; https://github.com/Deep-Symmetry/crate-digger | Both EPL-2.0 (crate-digger also offers MPL-2.0 or LGPL v3 secondary). Draft had only the MPL-2.0 UI statement. Documentation text licence still not stated on the Deep Symmetry page. dj-data-converter MIT confirmed. |
| 69 | Summary 2 position units list | corrected | rows 1, 11, 22, 43 above | Traktor ms (START); VirtualDJ v8 seconds (unofficial); Mixxx DB engine samples; rekordbox master.db ms and 1/150 s frames. |
| 70 | Summary 7 "nobody stores continuous per-track curves" | corrected | row 55 | No live DJ app found; DJ.Studio does, per project. |
| 71 | Mixed In Key and Platinum Notes behaviours | still unverified | https://help.dj.studio/en/articles/8365382-locating-integration-folders | Only the MIK database file names were seen. Settle by writing a track with MIK and dumping its tags. |
| 72 | Mixxx hot cue maximum | still unverified | https://manual.mixxx.org/2.5/en/chapters/appendix/mixxx_controls | Not stated in the part I read. Settle by reading the hotcue constant in src/engine/controls/cuecontrol.cpp. |

### Counts

Counting the 72 numbered rows of the table above (computed from it): confirmed 34, corrected 19, wrong 2, still unverified 17.

### Corrections that change the recommendations

1. **MP3 offset rule (A10 rule 3, C2, C6).** Do not default to 1105 samples. Classify each MP3 as (a) no Xing/Info frame, (b) valid LAME tag, (c) info frame without a valid LAME tag, and store class, decoder and offset in `time_origin`. Our own decoder should always skip the info frame, so our own events never carry the 26 ms ambiguity. Per-app constants for import: use Mixxx's published Serato values as a starting profile and treat rekordbox and Traktor values as case-based (0 or about 26 ms) until tested.
2. **Prior-art gap (Summary 7, B13).** DJ.Studio already stores per-track continuous automation, but inside its project. The gap statement changes from "nobody" to "no live DJ app, and nothing portable". The controller-cue design is still new for live DJ use, and DJ.Studio is the closest model for lanes per track.
3. **Hot cue slots (Summary 4, A12).** rekordbox desktop has 16 hot cues, not 8, and VirtualDJ about 99. The neutral model must not assume 8 slots; the export step (C6) needs a per-target slot limit table (Serato 8, Engine 8, CDJ hardware 8, rekordbox 16, VirtualDJ 99) and the overflow rule already in C6 applies.
4. **Neutral cue model additions (A12).** Items 9 to 11: per-value source unit and rounding, per-app slot numbering kept in the raw blob, and a structured MP3 origin record.
5. **Engine export target (C6).** Engine's layout changed in 2.0 (Database2). Do not write the Engine library from the Prime 1.x documentation.

### Still unverified: what would settle each

- Traktor LEN unit and HOTCUE numbering: export one track with one hot cue, one 4-beat loop, one fade-in and one load marker; read collection.nml.
- Traktor TRAKTOR4 tag layout: write tags on one MP3, read the private frame.
- rekordbox hot cue (16) and memory cue (10) limits: create 17 hot cues and 11 memory cues in the app.
- VirtualDJ Pos unit and variable grids: add a cue at a known time and a second beatgrid anchor, read database.xml.
- VirtualDJ writing tags: change a cue, check the MP3 tags.
- Engine DJ 2.x Database2 layout: copy one exported USB library and inspect it.
- Serato Flip readability by other apps, Offsets_ contents, WAV container, database V2: tag one WAV and one Flip track in Serato and read the files.
- Mixxx hot cue maximum and beats blob encoding: read cuecontrol and beats source files.
- MP3 offset: no vendor statement for rekordbox, Traktor, VirtualDJ; compare one MP3 of each class in each app.
- Rekordbuddy2 and DJCU behaviour; Mixed In Key tag writes.
- DJ.Studio `.djs` and Ableton export; Ableton clip envelope storage and Collect All and Save: save a project and inspect the files.
