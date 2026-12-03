# Traktor Pak and LINK playlists (HV-058)

Date 2026-11-15. Source: static analysis of `Traktor Pro 4.exe` 4.4.1.22 (SHA-256 004adb3f...7333) in Ghidra 12.1 (headless, read-only copy of the saved project). Nothing run, nothing changed. Addresses are image VAs (base 0x140000000). Basis: NI blanket. Confidence: H high, M medium, L low.

## 1. Traktor Pak

### What it is
- UI strings: "Add to Collection as Traktor Pak" (0x1431df4e8, command 0xd94, built in 0x140a4a4e0 at 0x140a4b267; enable state in 0x140a47ae0), "Import Traktor Pak" (0x1431dfb60), "Export Remix Set" (0x1431dfd10). H.
- A Pak is a **Remix Set package** (TraktorSet with its slots, cells, samples). Import runs through `SampleSetImportDialog` (vft 0x1431e75c8, ctor 0x140ab95d0). If the set name already exists the dialog says: "The Traktor Pak you are trying to import contains a Remix Set that already exists in your Collection. Please provide a new name for the imported Remix Set..." (0x1431e76a0). H.
- A Pak cannot be loaded straight to a deck. Message at 0x143208650 (used in 0x140b787e0, a drag-and-drop handler): "This Traktor Pak file must first be imported into the Collection before its contents can be used. Please drag the file into the Collection to import the content". Entry points: Collection drag-and-drop and the Explorer tree menu item. H.
- Not found: any file extension string (no ".pak", ".tpak", ".trpak" in the exe, ASCII or UTF-16). The extension is not recoverable from the exe; either the importer sniffs content or the extension is built at run time. L. Harvesta should sniff the magic below, not rely on an extension.
- Not found: any NML inside a Pak. A Pak carries NI Sound items (below), not NML. The NML side of Remix Sets is `<SETS>` / `<SET>` / `<SLOT>` / `<CELL>` (NmlSax::SetsWrapper, SetReadWrapper, SetWriteWrapper, SlotWrapper, vft 0x1431babb8..0x1431baf50), which nml-import.md lists as skipped. The imported set shows up under "All Remix Sets" ($COLLECTIONSET). M.

### Container: NI Sound repository ("NISD" frames)
Class family `NI::SOUND::*`: Repository, RepositoryRoot, Item, ItemFactory, ItemFrameWriter, GenericItem<T>, AudioSampleItem, ExternalFileReference, SoundInfoItem, PictureItem, EncryptionItem, SubtreeItem, AppSpecific. Traktor adds `TraktorFactory` (vft 0x1431af6d0), `TraktorRepository` (vft 0x1431af718, constructed in 0x1407d7770, 0x1407d77a0, 0x1407d7d00, 0x1407d8550) and four item classes: `TraktorSet` (vft 0x1431af3c8), `TraktorSlot` (0x1431af480), `TraktorCell` (0x1431af208), `TraktorOrphan` (0x1431af2c0), with handles `HTraktorSet/Slot/Cell/Orphan`. H.

File open: `Repository::read(path)` 0x140f62840 opens the file read-only (`NI::GP::FileStream`, helper 0x141fea010) and calls the stream reader (vtable +8, 0x140f62580). H.

Stream primitives (NI::GP::Stream): a flag at stream+0x10 selects byte order: value 1 = no swap (little endian on this PC), otherwise byte-swapped. Read u32 0x141feeb50, read u64 0x141feed30, write u32 0x141ff4200, write u64 0x141ff4370. Strings: u32 length plus bytes (reader 0x141feec10 / 0x141feede0; writer 0x141ff43b0). H for integers, M for strings.

Item frame (reader base 0x140f61820, writer base 0x140f6a3e0, matcher 0x140f5ab30, factory 0x140f4d2e0): H

| offset | size | field |
|---|---|---|
| 0 | u64 | frame length in bytes, counted from this field, patched after the body is written |
| 8 | u32 | magic 0x4e495344 (on disk, little endian: `44 53 49 4e`, "DSIN") |
| 12 | u32 | item type id (generic Item = 1; RepositoryRoot = 0x76) |
| 16 | u32 | item version (1 for all seen) |
| 20 | u32 | must be 1 (reader sets error 6 otherwise) |
| 24 | ... | item body, may contain child frames |

The factory only creates an item when magic == 0x4e495344 and version == 1 (0x140f4d2e0, 0x140f5ab30); other ids fall back to a GenericItem (0x140f4c020), so unknown items are tolerated. M.

RepositoryRoot (reader 0x140f61cc0, writer 0x140f6ae10, type 0x76): after the 24-byte header, u32 1, u32 writer version (packed `(a<<8|b)<<12|c`), u32 at +0x3c, u32 at +0x44, u32 1, u32 at +0x58, two strings (+0x60, +0x80), a block at +0x5c, then a record `u32, u16, u16, u8[8]` (a GUID; writer 0x140f63430, reader 0x140f5d350) and the item tree (0x140f5ce00). Field meanings after the header: M/L.

### Traktor items (property blobs)
Each Traktor item body = frame header, a small header (reader 0x140f3f7b0: u64, u32, u32, u32), then one **property blob**. Readers: 0x1407dd6d0 TraktorSet, 0x1407dc700 TraktorCell, 0x1407dd500 TraktorOrphan, 0x1407de450 TraktorSlot; writers: 0x1407dff90, 0x1407defe0, 0x1407dfd00, 0x1407e0f40. Key names H; meaning in the UI M.

Property blob reader 0x1407d6a30: H
```
u32 version      == 1 (else blob ignored)
u32 format       passed to the parser 0x140c32fc0 (1 = one boost::property_tree syntax, other = another; not resolved which is XML)
u32 storage      0 = plain, 1 = zlib
u32 size         uncompressed size
if storage == 0: string (u32 length + bytes)
if storage == 1: u32 compressedSize; zlib stream (NI::GP::ZLibStorage, inflateInit_ zlib 1.2.13, normal zlib header) inflating to `size` bytes; stream then seeks to start + compressedSize
```
The text is parsed into a boost property_tree; typed getters 0x1407d5370 (u32), 0x1407d5ce0 (bool), 0x1407d5860 (string), 0x1407d54d0 (float).

- TraktorSet keys: QuantValue, QuantState, Title, BPM, Artist, Album, Label, Comment, Comment2, Genre, Key, KeyLyrics, ITunesUUID, Remixer, Producer, Mix, CatalogNo, MusicalKey, LastPlayedYear/Month/Day, ReleaseDateYear/Month/Day, ImportDateYear/Month/Day, TrackNum, CoverArtID, CoverArtRawData, CoverArtWidth, CoverArtHeight.
- TraktorSlot keys: FxEnable, Keylock, PunchEnable.
- TraktorCell keys: RelativeFilename, Name, Color, TriggerType, PlayType, Gain, Offset, Speed, Pitch, StartMarker, EndMarker, BPM, BeatGridOffset, Reverse, Synced, Active.
- TraktorOrphan key: FileName (a sample in the Pak that no cell uses).
- Audio: cells point by `RelativeFilename` to sample files, which sit in the same repository as AudioSampleItem / ExternalFileReference items. The audio encoding inside AudioSampleItem was not decoded: L. EncryptionItem exists in the family; whether Traktor Paks use it was not checked: L.

### Reader outline (own pseudo-code)
```
open file; read u64 len, u32 magic, u32 id, u32 ver, u32 one
require magic == 0x4e495344 && ver == 1 && one == 1
if id == 0x76: parse RepositoryRoot, then loop over child frames
frame(len, id, ver): body = len - 24 bytes; dispatch by id to Traktor* / AudioSample / Picture / Generic; skip unknown by len
Traktor* item: read u64,u32,u32,u32 header, then the property blob above
Remix Set = TraktorSet + TraktorSlot (4) + TraktorCell (up to 16 per slot) + samples + orphans
```
Writer is the mirror: write 0 placeholder, magic, id, ver, 1, body, seek back and patch the length (0x140f6a3e0).

Compression: zlib per property blob (H). No whole-file compression seen (M). Audio compression unknown (L).

### Harvesta take
- A Pak holds Remix Set data only: no playlist, no track list. Harvesta has no Remix Deck, so a Pak import is out of scope unless Remix Sets are added. The playlist export ("Export Playlist as nml/m3u", 0x1431dfc88) is a separate path.
- If needed later: parse frames, inflate property blobs, read the key lists. One real sample is needed to settle the tree syntax (format 0 or 1), the extension and the audio encoding.

## 2. LINK playlists

### Result
**There is no LINK playlist type in Traktor Pro 4's NML or browser tree code.**
- The only "LINK" strings are Ableton Link (master clock, "Link Phase", "AbletonLinkPeers") and "Remove Link" (0x1431e0038), a button in the "delete associated stems" dialog IDS_CANT_DELETE_ASSOCIATED_STEMS (function 0x140a51450): it removes the link between a track and its stem file, not a playlist. H.
- NML `NODE` TYPE values (reader 0x14087fc20, writer 0x140887110): `FOLDER` = 1, `PLAYLIST` = 2, `SMARTLIST` = 3, `SEARCH RESULTS` = 4; anything else = 0. NAME is the node name. H.
- What the user may call "LINK" is **streaming** (Beatport LINK, Beatsource LINK). Those playlists are not stored in collection.nml. They are live browser tree nodes: `$BEATPORT`, `$BEATPORTGUESTMODE`, `$BEATSOURCE`, `$BEATSOURCEGUESTMODE` (BrowserStdTree.cpp id table near 0x1431e0b88), shown as "Beatport (Streaming)" / "Beatsource (Streaming)" and "(Preview)" variants, with lists "Curated Playlists" (/curation/playlists/) and "My Playlists" (/my/playlists/, /my/playlists/:id/tracks/), loaded by BeatportClientJob. Menu items: "Upload Playlist to Beatport/Beatsource", "Manage My Playlists on Beatport.com/Beatsource.com", "Refresh Playlists". Names H, exact tree layout M.
- Streaming tracks inside a normal local playlist are marked at track level, not playlist level:
  - `LOCATION` is either the file form (DIR, FILE, VOLUME, VOLUMEID) or a web form with one `WEBADDRESS` attribute (writer 0x140888b50). M.
  - `INFO` carries `BEATPORT_ID` (string pool 0x1431b9a80). M.
  - Playlist ENTRY child `PRIMARYKEY` has TYPE (accepted: TRACK, one more not resolved, SET; reader 0x14087f650; strings 0x1431b9bc0 "TRACK", 0x1431b9eb8 "SET") and KEY. A bad key is dropped with "Ignoring playlist entry due to invalid primary key". An ENTRY may also have an `EXTENDEDDATA` child (reader 0x14087ef30; writer 0x140886a70 writes every key/value of a string map as attributes). M.
- Behaviour: exporting a playlist with streaming songs warns that those songs will not be copied (IDS_PLAYLIST_EXPORT_STREAMING_RESTRICTION). Recording a streaming track is blocked (IDS_STREAMING_RECORD_RESTRICTION_*). Loading one into the Remix Deck is blocked (IDS_STREAMING_SOURCE_REMIX_RESTRICTION_*). H (strings).

### NML playlist structure (for comparison with nml-import.md)
nml-import.md reads only COLLECTION ENTRY data. From the NmlSax classes (vft 0x1431ba880..0x1431baac8) and the string pool at 0x1431b9a80, the expected shape is (order and nesting L, names H):
```
<NML VERSION=..>                      missing version -> error "missing nml version"
  <HEAD COMPANY PROGRAM/>
  <COLLECTION ENTRIES=n><ENTRY ...>...</ENTRY></COLLECTION>
  <SETS ENTRIES=n><SET UNIQUE_SET_NAME ...><SLOT ...><CELL ...></SET></SETS>
  <PLAYLISTS>
    <NODE TYPE="FOLDER" NAME="$ROOT">
      <SUBNODES COUNT=n>
        <NODE TYPE="PLAYLIST" NAME=..>
          <PLAYLIST ENTRIES=n TYPE=.. UUID=..>
            <ENTRY><PRIMARYKEY TYPE="TRACK" KEY="vol/:dir/:file"/><EXTENDEDDATA .../></ENTRY>
        <NODE TYPE="SMARTLIST" NAME=..><SMARTLIST ...><SEARCH_EXPRESSION .../><SORTING_INFO .../>
  <INDEXING>...
```
Names present in the exe: HEAD, COLLECTION, ENTRIES, ENTRY, PRIMARYKEY, KEY, PLAYLIST, PLAYLISTS, NODE, SUBNODES, TYPE, NAME, COUNT, UUID, MODE, BASE_DIR, SMARTLIST, SEARCH_EXPRESSION, SORTING_INFO, ATTRIBUTE, DIRECTION, EXTENDEDDATA, EXTENDEDTYPE, HistoryData, INDEXING, SET, LOOPENTRY, STEMS.

### Gap list vs Harvesta (HV-058)
1. Playlists are flattened: FOLDER nesting (SUBNODES) and SMARTLIST (SEARCH_EXPRESSION) are not read. A streaming ENTRY (LOCATION WEBADDRESS, INFO BEATPORT_ID) should become "streaming, no local file" and be skipped on export, not counted as "missing".
2. There is no LINK playlist type to map. If the requirement means Ableton Link, that is a master-clock feature, not a playlist.
3. SEARCH RESULTS (type 4) and the `$` tree ids ($ITUNES, $HISTORY, $FAVORITES, $EXPLORER, $RECORDER, $LOOP_POOL, $RADIO, $COLLECTIONSET, $DYNAMICPLAYLISTTRACKS/LOOPS, Archive, Music Folders, Demo Content) are built-in browser nodes, not file content.

## 3. Sample audio inside a Traktor Pak (HV-058 follow-up, read 2026-11-16, NI blanket)

Result: **AudioSampleItem stores uncompressed 32-bit float PCM, planar by channel, with the sample rate in the item. No codec, no WAV wrapper. EncryptionItem is a flag only; no cipher code was found.** Confidence in each line is given.

Item type ids (frame field "item type id", matchers 0x140f5a9f0, 0x140f5aad0, 0x140f5aaf0): AudioSampleItem = **0x70**, ExternalFileReference = **0x6e**, EncryptionItem = **0x74** (0x73 also accepted by its matcher), generic Item = 1, RepositoryRoot = 0x76. Each accepts id 1 so a derived item can be read as a generic one. (high)

Frame layout of a derived item (readers 0x140f60d70 audio, 0x140f61680 external ref, 0x140f615b0 encryption; writers 0x140f694f0, 0x140f6a0f0, 0x140f69fa0). All integers 32 bit through the NI::GP stream (little endian here, byte swap if the stream flag at +0x10 is not 1). (high)

```
outer frame header: u64 length, u32 magic 0x4e495344, u32 id (0x70 / 0x6e / 0x74), u32 version 1
inner base frame:   u64 length, u32 magic,            u32 id = 1,                   u32 version 1, u32 1
...base body (flags, child frames / deferred payload, see below)...
then the derived body.
```

**AudioSampleItem (0x70) derived body** (writer 0x140f694f0, buffer writer 0x141eb0020, reader 0x141eafe90):
```
u32 1                 item body version
u32 sample_rate       Hz (field this+0x28; the item's property table lists "sample-rate", "num-samples", "num-channels", "authorization-level")
u32 1                 buffer version
u32 num_samples       frames per channel (buffer +0x2864)
u32 num_channels      (buffer +0x08)
float32 data[num_channels][num_samples]     // channel 0 all samples, then channel 1, ...; each value is one 4-byte word
```
Channel layout is just the channel count; no channel mask. Typical Pak samples are therefore stereo planar float; the Harvesta decoder reads `rate`, `n`, `ch`, then `ch*n` floats and interleaves. The word is written as raw 32 bits and held in a float array, so I read it as IEEE float (high for storage, medium that the scale is plain -1..1; no scale constant appears in the reader). The audio buffer object is 0x2900 bytes, built by 0x140e7ffa0, and holds up to a fixed channel count (0x1010..0x2810 area; not needed).

**ExternalFileReference (0x6e) derived body** (writer 0x140f6a0f0, reader 0x140f61680 then 0x140f5ce00): not audio. `u32 1, u32 1, u32 kind(+0x28), string name/path (+0x30), string second path (+0x50), string file-type code (+0x2c, converted to a u32 by 0x141eb9280)`. Strings are u32 length plus bytes. It points to a file outside the Pak; the Pak does not embed it. (high for layout, low for which string is absolute vs relative)

**EncryptionItem (0x74) derived body** (reader 0x140f615b0, writer 0x140f69fa0): `u32 1, u8 flag (this+0xa0)`. The base reader 0x140f61ea0 handles a payload stored as an opaque blob (`u8` flag at +0x30, `u32 size`, `u32 storedSize`, then bytes; the children are parsed from that blob by 0x140f4dad0 through a virtual read at vtable +0xd0). In the EncryptionItem reader the children are parsed only when `flag == 0`; when the flag is 1 the blob is left unparsed. There are no AES/cipher calls or key material anywhere in this path, and the exe has no string for it other than the class name (0x1600594c0). The item also reports "num-hidden-items" (0x140f4e680) and the audio item has an "authorization-level" property. So: a Pak whose items sit under an EncryptionItem with flag 1 cannot be read by Traktor's own code path shown here (medium). Whether real Traktor Paks use flag 1 is unknown (no sample file available): **low**. Harvesta should parse the flag and refuse (or skip) flagged subtrees.

Property blobs for TraktorCell etc. are unchanged from section 1 (zlib optional). A cell's `RelativeFilename` names the AudioSampleItem (or ExternalFileReference) by its item name in the repository tree; the item-name field sits in the base body (not decoded: **not traced**).

Not traced: the base body between the inner header and the derived body (name, child list, deferred-payload flag layout beyond 0x140f61ea0), how an item name maps to RelativeFilename, and whether Traktor ever writes sample rates other than the file's own.
