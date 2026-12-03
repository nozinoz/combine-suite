# Traktor NML import

Reads a Traktor `collection.nml` (checked against Pro 3.11.1, NML VERSION 19; the 4.0.0 file has the
same layout). Code: `parse_nml_collection` and `merge_nml_entry` in `app/src/collection.rs`.
The old `parse_nml` wraps it. One way only: nothing is written back to NML.
Entry point: Browser > Import Playlist with an `.nml` file. Every `<ENTRY>` becomes a collection track.

## Mapping

| NML | Harvesta (`library::Entry`) | Note |
|---|---|---|
| LOCATION VOLUME + DIR + FILE | `path` | `/:` becomes `\`, e.g. `C:\Users\nosta\Music\1\x.mp3`; UTF-8 kept |
| ENTRY TITLE, ARTIST; ALBUM TITLE | `title`, `artist`, `album` | empty title falls back to the file name |
| INFO GENRE LABEL COMMENT REMIXER PRODUCER | same names | `&#xA;` line breaks decoded |
| INFO KEY_LYRICS | `lyrics` | assumed from the name, not checked in Traktor |
| INFO KEY | `key_text` | the file's own key tag, can differ from the analysed key |
| INFO RANKING (0-255) / RATING (0-5) | `rating` 0-5 | RANKING / 51, rounded |
| INFO PLAYCOUNT, LAST_PLAYED, IMPORT_DATE, RELEASE_DATE | `play_count`, `last_played`, `import_date`, `release_date` | `2026/10/19` becomes `2026-10-19` |
| INFO PLAYTIME_FLOAT / PLAYTIME, BITRATE | `seconds`, `bitrate` | bits/s divided by 1000 |
| ENTRY LOCK=1 | `bpm_locked` | |
| TEMPO BPM | `bpm` | 0 means none |
| MUSICAL_KEY VALUE 0-23 | `key` | same order as `track::KEY_NAMES` (C, Db ... B, Cm ... Bm), stored as is; shown by `track::key_label` in the chosen notation (Open Key by default). Falls back to INFO KEY |
| LOUDNESS PERCEIVED_DB (else ANALYZED_DB) | `gain_db` | the gain Traktor applies on load; mixer autogain uses it |
| CUE_V2 TYPE 0 cue, 1 fade-in, 2 fade-out, 3 load, 5 loop | `cues` (`grid::CuePoint`) | `kind`, `name`, `pos`, `len` in seconds (NML ms / 1000), `hotcue` = HOTCUE 0-7 (-1 = none) |
| CUE_V2 TYPE 4 (grid marker) | `cues` as `CueType::Grid`, plus `grid_secs` and `grid_markers` | first marker = `grid_secs`; every marker is `(start, TEMPO BPM)` |

HOTCUE is Traktor's 0-based button (0 = button 1). Traktor files its AutoGrid grid marker on button 1,
so it is kept as a Grid cue on slot 0, as Traktor shows it.

## Loading a track

No engine change: `browser_logic::prepare_loaded` and `after_deck_load` already take BPM, key, grid markers,
cues and gain from the entry. Analysed imports carry `grid_markers`, so the Traktor beatgrid wins over
re-analysis, and hot-cue buttons, loops, Load/Fade markers and autogain use the imported values.

## Where sample 0 of an MP3 is

Traktor's positions (grid markers, cues, loops) count from Traktor's own start of the file. For an MP3
with a Xing/Info tag frame (207 of the 213 MP3s here, all LAME) that start is 51.2 ms (1105 + 1152 samples)
before where a gapless decoder (ffmpeg, the symphonia default Harvesta used before) puts the first
sample of the music. `track::load_file` therefore decodes MP3s the Traktor way (`track::Timeline::Traktor`:
no gapless cut, the tag frame in front as silence), so imported markers land on the audio where Traktor
hears them. MP3s without a tag frame and every other format are unchanged. Measured in
`grid-sync-verify.md`. Positions Harvesta stored itself before this change, on tagged MP3s, are 51 ms
early against the audio now.

## Missing files

The entry keeps its tags, cues, loops and grid; `missing` is set when the path does not exist (all 267
here: the audio is on the laptop) and the import message counts them. Relocate (existing) matches by file
name under a folder and only changes `path`. Importing again onto an entry with its own grid, cues or BPM
Lock keeps the local data and only fills empty tags.

## Skipped

- Colour and cover art (`COLOR` is not in this collection; `COVERARTID`, `AUDIO_ID` are Traktor caches).
- DISPL_ORDER, REPEATS (always -1), MODIFIED_*, VOLUMEID, FLAGS, FILESIZE: no equivalent.
- SETS, INDEXING, sorting, smartlists and the folder tree: playlists stay flat, as before.
- Tempo changes: NML holds one BPM, so extra grid markers get the track BPM (none in this collection).

## Counts, Traktor 3.11.1 collection (267 tracks, 6 playlists)

- 217 analysed tracks: BPM, key, gain and one grid marker each; 50 not analysed (14 are recordings).
- 217 tracks with a hot-cue button used (the AutoGrid on button 1); 19 with real cues or loops.
- 244 cue points: 217 grid, 11 cues, 16 loops, no fade or load markers; 244 on a hot-cue button.
- 41 tracks with a play count, 34 rated, 7 file names with non-ASCII characters, 36 junk key tags.
- 15 tracks have PERCEIVED_DB 0 but another ANALYZED_DB; their imported gain is 0.
- Playlists: _LOOPS 0, _RECORDINGS 14, afro 143, beaport22 deep 97, legacy mixtape 13, Preparation 0; all resolve to entries.
- Check track: Fred again.., The Blessed Madonna - Marea: 123.000031 BPM, grid 1.005496 s, key 17 (Fm, 9m), 6 hotcues + AutoGrid.
- 4.0.0 file (older): 240 tracks, parses without errors. Tests: `collection::tests::nml_*` (real 3.11.1 file embedded with `include_str!`).
