# Crate: the song record and its database

Design and build specification for Combine Pro 2. V2 planning, 14 Nov 2026. Draft for Dev to review and size. Nothing here is built. No code was changed to write it.

Names as in [NAMES-v2.md](../NAMES-v2.md). Order of work: [ROADMAP.md](../ROADMAP.md), stages 3 and 4. Source items: V2-001, V2-015, V2-017, V2-019, V2-021, V2-074, V2-075, V2-077, V2-082, V2-085, V2-086 in [BACKLOG-v2.md](../BACKLOG-v2.md), with the ideas of [IDEAS-REGISTER.md](../IDEAS-REGISTER.md) section 3 (IR numbers in brackets). Facts about other apps: [dj-cue-storage.md](../../research/v2/dj-cue-storage.md) including its validation pass. Facts about Harvesta 1 were read from branch `rc37-integration` (`library.rs`, `collection.rs`, `grid.rs`, `track.rs`, `stems.rs`, `safe_write.rs`, `datafolder.rs`).

**Not yet written:** `specs/trellis-v1.md`. This spec reserves a place for Trellis (section 3.7) and states what Crate promises it. The Trellis spec fills in the contents.

## Hard rules (they hold in every section below)

1. Music files are never changed, moved, renamed or deleted by anything in this spec. Nothing is written into their tags. Music files are opened read-only, in one small code path, so a reviewer can check it. **Scope corrected 27 Nov (user):** this rule binds the AGENTS building Crate during development — it never applies to the software Crate itself ships. As a product, Crate may curate, copy and move the user's own files into its library when the user chooses it ("they are allowed to make those changes using our toolset"; "the first step is to build a curated library") — see the library setup/migration flow (BACKLOG-v2 V2-127) for how that is gated: dry-run, background copy-and-verify, originals kept until a separate confirmed clean-up, and the user's own library moves only on his own named yes. Tests still use copied test folders only, never his real library.
2. Everything Crate knows lives in Crate's own data. Harvesta data may be deleted freely (user rule). Stems and analysis are derived data and may be deleted, but they cost time to make, so Crate never deletes them by itself.
3. Cues, grids and other data go into other apps' formats only inside an export pack: real copies of the songs, in a folder outside the library. Never into the originals. Never into another app's live library (user, 13 Nov).
4. Crate never deletes a user's work on its own: no automatic cleanup of recordings, sounds or records.
5. The gig app has priority over Crate, always.

## 0. Decisions at a glance

| # | Decision | Section |
|---|---|---|
| D1 | One SQLite file per library, WAL mode, plus a content-addressed folder for big data | 1 |
| D2 | All database access goes through one library service thread. The audio thread never touches the database | 1.3 |
| D3 | During a performance Crate is read-only and Harvesta writes only to a small session journal | 1.4 |
| D4 | The gig library copy (V2-085) is a frozen, read-only copy made with SQLite's backup function | 1.5 |
| D5 | A song's identity is a stable random id. Its fingerprint and paths are attributes that can change | 2 |
| D6 | Three levels of fingerprint: quick sample, audio-payload hash, acoustic (fuzzy) | 2.2 |
| D7 | Master position for every cue is an integer sample frame, at a declared rate, from a declared time origin | 3.5 |
| D8 | Every imported value keeps its source unit, rounding, slot number and a raw copy | 3.8 |
| D9 | Three version levels: database schema, the standard, and each section. Unknown sections are kept byte for byte | 4 |
| D10 | Backup before every import, migration and batch job. One-click restore | 5 |
| D11 | Harvesta 1 is migrated read-only. Its files are never touched. A dry run comes first. Proof of no loss: Crate can write Harvesta 1's collection file back and it matches | 6 |
| D12 | One adapter per outside format, with an import side and an export side. Traktor is built first and in full | 7 |

---

## 1. Storage

### 1.1 What Harvesta 1 does today (the starting point)

| What | Where (in the data folder) | Format | Problem for v2 |
|---|---|---|---|
| Tracks, cues, grids, playlists, smartlists | `collection.txt` | One text file. Version 2 has an `END <n>` trailer. Rewritten whole on every save, atomically, with a `.bak`; the newest 20 copies are kept in `Backup\Collection` | Whole file rewritten each save. One writer. No indexes. Cannot be shared between two programs |
| Analysis result per file | `Analysis\<hash of path>.analysis` | Small text, keyed by a hash of the path, checked by size and modified time | Lost when a file moves. No identity |
| Overview waveform | `Stripes\<hash of path>.stripe` | 400 columns of 4 bytes | Same |
| Stems | `Stems\<content key>-<mode>\` with four FLAC files and `stems.txt` | Keyed by a content key (a 64-bit hash of the whole file's bytes plus its length). Portable between folders | A tag edit changes the key. Reads the whole file |
| History | `History\history_*.m3u`, `history_live.part` | M3U with a `#HARVESTA-HISTORY` line per play | Not queryable |
| Covers | `Covers\` | Image files named in the collection | Path-based |
| Old formats | `playlist.txt`, `analysis.tsv`, `music_folder.txt` | Read by v1 only when the collection is missing | Legacy |

### 1.2 The choice

| Option | For | Against | Verdict |
|---|---|---|---|
| Keep the text file | Simple, readable | Cannot be shared safely. Slow at 100,000 tracks. No search index | No |
| One SQLite file per library, WAL mode | Transactions, crash safety, indexes, many readers and one writer at once, one file to back up, runs inside our program, public domain | A binary file (we add an export to a readable form, section 4.5). Needs care on network drives | **Yes** |
| A database server | Strong concurrency | Another program to install and keep running on a gig laptop | No |
| A key-value store | Fast | Weak for the queries smart playlists need | No |

**Layout of one library** (a folder, default `%LOCALAPPDATA%\Combine Pro\Libraries\<name>\`; the user may choose another local folder):

| Item | What it is |
|---|---|
| `crate.db` (+ `-wal`, `-shm`) | The database. Everything relational |
| `blobs\ab\cd\<hash>` | Content-addressed blobs: immutable, named by their hash, written to a temp name then renamed. Waveforms, grid anchor lists, raw source data of imports, fuzzy fingerprints, large section data |
| `art\` | Cover art cache (never written into music folders) (IR-054) |
| `stems\` | Stem cache: `<audio hash>-<mode>-<model version>\` with four FLAC files. Costly to remake, so never cleaned up automatically |
| `backups\` | Section 5 |
| `session.db` | The performance journal, section 1.4. Empty outside a performance |
| `performance.flag` | Exists while the engine is in performance mode. A cross-process signal |

**Why a folder of blobs next to the database.** Large or rarely queried data (a waveform is about 100 KB; a rekordbox per-beat grid has thousands of anchors; a raw Serato tag is a few KB) would make the database file large and slow to back up. A blob is referenced by hash from a `blob` table (hash, kind, size, first seen). The same raw data is stored once.

**Settings of the database** (to be confirmed by the spike, task T1):

| Setting | Value | Reason |
|---|---|---|
| journal mode | WAL | Readers never block the writer and the writer never blocks readers. The gig app can always read |
| synchronous | NORMAL | Survives a program crash. A power cut can lose the last few commits but never corrupts. Section 5 covers the rest |
| foreign keys | on | Integrity |
| application id and user version | set | Tell a Crate library from any other SQLite file; hold the schema number |
| auto checkpoint | passive, about 1000 pages. Full checkpoint only when idle or at close, never in performance mode | The writer must never stall during a gig |
| text search | FTS5 index over title, artist, album, label, genre, comment, tags (trigram tokenizer for "contains" search) | Search as you type on 100,000 tracks |
| library on a local drive only | Crate warns if the folder is on a network share or a cloud-synced folder | WAL does not work safely there |

**Targets** (proposals, to be measured on the Yoga, the low-spec machine):

| Case | Target |
|---|---|
| Open a 100,000-track library to a first screen | under 1 s |
| One page of 50 rows sorted by any indexed column | under 20 ms |
| Search as you type, 100,000 tracks | under 50 ms |
| Load one song's whole record (all parts) for a deck | under 5 ms |
| Import write speed, database part only | at least 2,000 records a second |
| Crate write batch | under 25 ms of work each |
| Library file size at 100,000 tracks, without blobs | under 500 MB (a guess: to be measured) |

### 1.3 Who touches the database

- **One library service** (a thread, or later its own process) owns all connections. Everything else sends it messages: "give me the record for this id", "save this cue", "run this query". This is the Kit's library access (V2-070) in its first form. It matches backbone decision 4 (parts talk by messages).
- **The audio thread never calls the database.** A deck loads its song's data on a loading thread, before play. Saving a take or a play count is queued and written off the audio thread.
- **Modules never open the file.** They get a song's shared data and their own section through the service. A module may write only its own section (section 3.6).
- **Each connection has a role:**

| Role | Used by | Busy wait | Write batches |
|---|---|---|---|
| gig | Harvesta | short (250 ms), retries on its own thread | tiny, rare (a play row, a section save) |
| prep | Crate | long (2 s) | under 25 ms each, then a pause of a few ms; the pause grows when the gig connection is active |
| background | analysis, hashing, relink scans | long | same as prep, lowest priority |

- **Change detection.** Other windows learn that something changed from SQLite's `data_version` pragma (cheap to poll) and a `rev` counter, then refresh the part they show.
- **Analysis never starves the audio** (IR-028): the analysis queue pauses while any deck plays, or runs at lowest priority on one thread, shows progress, and never touches the audio thread.

### 1.4 Performance mode: how Crate and the gig app share safely

| Rule | Detail |
|---|---|
| Signal | The engine creates `performance.flag` and sends a message when performance mode starts. Crate checks both (the file works even if Crate is a separate process) |
| Crate in performance mode | Read-only. Browsing and searching work. Every write button is off with a plain message. Queued background jobs pause |
| Harvesta in performance mode | Writes only to `session.db` (plays, Trellis takes, deck memory). Never to `crate.db`. So there is no writer contention at all during a gig |
| After the gig | "Fold in the gig session": the journal is merged into the library as a normal batch job with a backup first (section 5). Plays are added (each has a unique id, so merging twice is safe). Sections written during the gig replace the library's version only if the library's version has not changed since the gig started; if it has, both are kept and shown as a conflict for the user |
| Crash during a gig | The journal is a separate small file, so a crash cannot damage `crate.db`. At the next start the journal is offered for folding in |

### 1.5 The gig library copy (V2-085, IR-052)

| Step | Detail |
|---|---|
| Make | Crate makes the copy with SQLite's online backup (or `VACUUM INTO`), into a new library folder named `<library>-gig-<date>`. It is verified (integrity check and a record count) |
| Kind | `library_meta.kind = gig_copy`, with the source library id, the time and the source `rev` |
| Opening | Harvesta opens it with the database set to read-only, and `session.db` writable. Blobs are shared with the source library: they are immutable, so this is safe. While a gig copy exists, the blob store's tidy-up is switched off (the copy lists the blobs it needs) |
| What it protects | A prep experiment, a Crate bug, a library file synced from another laptop, or a half-finished import cannot reach the gig |
| Merge | As in 1.4, against the working library. Prep edits made after the copy was taken stay in the working library |
| When | By the user's button, and automatically when the Package Manager's gig lock is switched on, if the user chooses that (open question Q4) |

### 1.6 Failure behaviour

| Failure | Behaviour |
|---|---|
| Program killed during a write | SQLite recovers from the WAL at the next open. Integrity check on start after an unclean stop; if it fails, offer the newest backup |
| Library file missing or unreadable | Offer restore (section 5). Never create an empty library silently over a damaged one |
| Disk full | Writes fail with a plain message. A batch rolls back whole. Backups check free space first and refuse to start a job they cannot protect |
| Newer library than this build | Refuse to open it for writing (section 4.3). The message names the matching backup |
| Blob missing | The record stays. The part that needs it is marked "to be made again" and is queued for the analysis queue. Raw source blobs that go missing are reported, not remade |

---

## 2. Track identity (V2-017)

### 2.1 What a record is

Every record has a **stable id** (`uid`: 128 random bits, time-ordered so ids sort by creation). It appears in playlists, backups, export packs, gig copies and the file form. Fingerprints and paths are attributes of the record and can change. The fingerprint is not the primary key because a file can legitimately change (a re-encode kept as "the same song").

### 2.2 What is hashed

| Level | Name | What is hashed | Cost | Used for |
|---|---|---|---|---|
| 0 | Stat key | File size and modified time (nanoseconds) | none | "Has this file changed since I looked?" (what v1's analysis cache does) |
| 1 | `quick_id` | The audio payload's size plus three samples of 64 KiB each (start, middle, end of the payload) with BLAKE3 | about 192 KB read per file | Fast candidate matching on a big folder scan. Not proof |
| 2 | `audio_hash` | BLAKE3 over the whole **audio payload**: the compressed audio frames only, without tags | one read of the file, no decoding. I/O bound | Exact identity. Duplicates. Proof of a move |
| 3 | `fuzzy` | An acoustic fingerprint (Chromaprint-style) plus duration, stored as a blob | needs a decode of part or all of the file; computed only when asked | A re-encoded or remastered copy (IR-075). Works out the time offset |

**What "audio payload" means, per format** (so a tag edit never changes the identity):

| Format | Payload |
|---|---|
| MP3 | The frames from the end of the ID3v2 tag to the start of any ID3v1 or APE tag. The Xing/Info frame is inside the payload (it is part of the file's audio stream); it is also recorded separately (section 3.3) |
| FLAC | The frames after the metadata blocks. The STREAMINFO block already holds an MD5 of the decoded audio: store it as `pcm_md5` for free |
| WAV | The `data` chunk |
| AIFF | The `SSND` chunk |
| M4A / AAC | The `mdat` box |
| Ogg and others | The audio packets (same idea; to be filled in when the format is added) |

**A difference from IR-075, for Dev and the user to confirm (Q8).** IR-075 says "hash of the decoded audio plus duration". Hashing the payload instead is far cheaper (no decoding of 100,000 files), and it survives tag edits just as well. It does not match the same audio in two different containers (a WAV and a FLAC of one rip). For that case `pcm_md5` (FLAC has it already) or a decoded-audio hash can be added later without changing anything else, because the record keeps each hash with its kind.

**Cost.** Level 1 is done at scan time so a 100,000-file folder is usable at once. Level 2 runs in the background at lowest priority, resumes after a restart, and shows progress. A record with no level 2 yet is fully usable. Reading 100,000 files of about 8 MB is about 800 GB: that is hours on a hard disk, so level 2 is never a blocking step.

### 2.3 Paths

| Table | Field | Meaning |
|---|---|---|
| `root` | id, label, volume serial, last known path, hidden | A music folder or drive the library watches. If the drive letter changes, one change re-points every track under it |
| `record_path` | record, root, relative path, path key (case-folded, normalised), size, modified time, status (ok, missing, moved, changed), last seen | A record may have several paths (the same file in two folders). One is `primary` |

Windows long and network spellings of one folder (`\\?\` forms) are normalised before comparing (v1 already has a test for this).

### 2.4 How a moved or renamed file is found again

Start-up check, per record: does the primary path exist, and is its stat key unchanged? Almost always yes, and that costs one stat call. If not, the record is marked `missing`. It keeps all its cues, grids and sections (IR-038). Then, in this order (IR-075, IR-014):

| Step | Match | Action |
|---|---|---|
| 1 | Another record path or a file in a watched root has the same `audio_hash` | Re-point automatically. Report it |
| 2 | A file not in the library has the same `quick_id` and size | Verify with `audio_hash`, then as step 1 |
| 3 | Same file name and duration (within 1 s), different folder | Candidate only. Never automatic |
| 4 | Fuzzy fingerprint matches | Candidate with a computed time offset. The user confirms. Cues and Trellis are shifted by the offset (V2-086's tool) |
| 5 | Nothing found | Stay missing. The user can point at a folder. Relink lists every ambiguous match for the user to choose; it never takes the first (IR-014) |

- **Folder moves.** When many missing tracks match files that share one old-to-new prefix, offer "re-point this whole folder" once.
- **Bulk.** The missing-file manager re-points many tracks at once, shows a percentage while it works, lists files found on disk that are not in the library, and shows a notice at start when many files are missing (IR-014, IR-038). "Hide" sets the record's one `hidden` state (3.2), reversible; this is the same state the user's own reversible Hide uses elsewhere, not a workflow-specific one. "Purge" removes only the record, never a file.
- **A file changed in place** (same path, new `audio_hash`): the record is marked `changed`. The user chooses: same song, keep the cues (the new hash is stored, the old kept in `identity_history`), or new song. Never silent.
- **A re-encode with a different sample rate:** positions are converted through seconds, not copied as frames.

### 2.4a Removing a record ("removed" state)

A proper record state, distinct from `hidden` and from Purge (which deletes the record outright). `hidden` is one state throughout this document — the user's reversible Hide — which the missing-file manager (2.4) also uses for its own list; `removed` is a separate, general soft removal. The default view excludes both `hidden` and `removed`; a Visibility filter (Hidden / Removed / All) shows either and lets the user restore them. `removed`:

- **Reversible.** Setting a record to `removed` is a soft removal: the record, its cues, grids, tags and history are all kept exactly as they were.
- **Hidden from every list by default.** A `removed` record is excluded from the main table, search, playlists, smart playlists and any count unless the Visibility filter is set to show it (Hidden / Removed / All) — same rule as `hidden`.
- **Restorable.** Setting the state back to `ok`, from the Visibility filter's Hidden/Removed/All view, restores it fully, with nothing lost; this is the only way out of `removed` short of Purge.
- **Never touches the file.** Exactly like Hide and Purge, `removed` is a record-table change only. The music file on disk is never moved, renamed or deleted.
- **Purge stays a separate, later item,** behind its own named-yes gate (the user confirming an irreversible deletion by name) — `removed` is not a step toward Purge and does not imply it; a `removed` record can sit removed indefinitely with no further action required.

### 2.5 Duplicates

- Same `audio_hash`, several paths: one record with several paths. Not a duplicate.
- Different hashes, same fuzzy fingerprint: "likely duplicates". Listed only, never merged automatically. The duplicate finder (V2-016) is parked; the data to build it is here.
- Two records that turn out to be one song: a merge action (user's choice) moves sections, cues and tags into one record, keeps the other's uid as an alias in `identity_history`, and is covered by a backup.

---

## 3. The record

### 3.1 Overview

One **record** per audio item. The standard has these parts (MODULES-v2.md, "The Combine Pro track standard"):

| Part | Where it lives | Who writes it |
|---|---|---|
| Identity | `record`, `record_path`, `identity_history` | Crate |
| Facts as read | `tags_read` (JSON), file facts columns | Crate (read-only from the file) |
| User data | columns on `record` (rating, colour, comment, edited tags) | The user, through Crate or Harvesta |
| Our analysis | `analysis` rows and blobs | The analysis queue |
| Shared performance data | `cue`, `grid`, `grid_anchor` blob | The user, imports, any module through the service |
| Module sections | `section` rows | The owning module only |
| Trellis | one `section` row (owner `trellis`) | Harvesta |
| Origins | `origin`, `import_run`, raw blobs | Importers |
| History | `play`, `gig` | Harvesta |

Types used below: **uid** (128-bit id), **int**, **real**, **text**, **bool**, **ts** (UTC time, milliseconds), **hash** (BLAKE3, 32 bytes), **blobref** (hash of a blob), **json**, **enum** (text from a list; an unknown value is kept as `x:<text>` and never rejected).

Every table has `rev` (a library-wide counter, bumped on every change) and `modified_at`. They make backups, gig-copy merges and, in v3, sync possible.

### 3.2 Identity: `record`

| Field | Type | Meaning |
|---|---|---|
| uid | uid | Stable id |
| shelf | enum | `tracks`, `recordings`, `sounds` (section 3.10) |
| storage | enum | `file` (an audio file) or `pointer` (a clip: a region of another record, section 3.11) |
| state | enum | `ok`, `missing`, `hidden` (the user's reversible Hide; excluded from the default view, shown/restored via the Visibility filter — see 2.4a), `changed`, `unreadable` (v1's "failed": Cruise skips it), `removed` (a separate soft removal, same default-view exclusion and Visibility filter — see 2.4a) |
| quick_id | hash | Level 1 fingerprint |
| audio_hash | hash, null | Level 2, filled in by the background job |
| pcm_md5 | bytes, null | FLAC's own checksum of the decoded audio, if present |
| fuzzy_fp | blobref, null | Level 3 |
| format, codec | text | `mp3`, `flac`, `wav`, `aiff`, `m4a`, ... |
| duration_frames | int | Length in sample frames |
| sample_rate | int | Hz. Every frame position in the record is at this rate |
| channels, bit_depth | int | |
| bitrate_kbps | int | |
| file_size | int | |
| time_origin | text | The id of the time origin the frame positions use (section 3.5) |
| created_at, modified_at, rev | ts, ts, int | |

`identity_history` (record, kind, old value, new value, at, why): old hashes after a "changed" decision, aliases after a merge.

### 3.3 Facts as read (never written back)

**Tags.** The values read from the file are kept as they were, in `tags_read` (json, keyed by field name, with the tag format they came from). The columns on `record` hold the **effective** value (what the user sees). If the user edits a title, the column changes and the field name is added to `edited_fields`. The file is not touched. A re-read of the file never overwrites an edited field. **CLOSED 27 Nov (user, Q12):** Crate marks an edited cell with a small mark labelled "edited in Crate only" so the user knows the file's own tag is different, with a one-click "revert to the file's value" (approved 27 Nov, user: "it sounds okay to revert to original, so that's a yes").

| Group | Fields (all text unless noted) |
|---|---|
| Names | title, artist, album, label, genre, remixer, producer, mix, catalog_no, release (album-level name), lyrics |
| Numbers and dates | track_no (int), release_date, year (int) |
| Comments | comment (from the file), key_text (the key as the file's tag says it) |
| Art | has_embedded_cover (bool). Art itself comes from the file, read-only, into `art\` |

**File facts** (about the file, read once, refreshed when the stat key changes):

| Field | Type | Meaning |
|---|---|---|
| mp3_class | enum, null | MP3 only. `a`: no info frame. `b`: info frame with a valid LAME tag. `c`: info frame without a valid LAME tag, or a lavc/lavf tag, or a bad checksum (IR-078) |
| mp3_info_frame | bool | Is there a Xing/Info frame |
| mp3_lame | json, null | Encoder string, encoder delay and end padding from the LAME tag, tag checksum valid or not |
| decoder_id | text | The decoder name and version that made the frame positions (our own) |
| container_notes | json | Anything else a format needs (AAC priming samples, for example) |

### 3.4 Our analysis

One row per kind of analysis, so one kind can be remade without touching the others, and so user edits and locks are respected per kind (IR-010, IR-026).

| Field (`analysis` table) | Type | Meaning |
|---|---|---|
| record | uid | |
| kind | enum | `tempo`, `grid_auto`, `key`, `loudness`, `gain`, `waveform_overview`, `waveform_3band`, `energy`, `phrases`, `vocal_regions`, `stems`, `fuzzy` |
| algorithm | text | Name and version of what made it (replaces v1's single `ANALYSIS_VERSION`) |
| params | json | For example the tempo range used (a per-track range lock stops a dubstep track flipping to half time) |
| source | enum | `computed`, `imported:<app>` |
| result | json or blobref | The value, or a blob for big data |
| edited | bool | The user changed it. Re-analysis never overwrites it |
| locked | bool | The user locked it (v1's BPM lock) |
| made_at | ts | |

Summary columns on `record` for fast sorting and smart playlists: `bpm`, `key_index` (0 to 23: 12 major keys, then 12 minor), `loudness_lufs`, `gain_db`, `analyzed` (bool). A user edit writes both the summary and the analysis row (`edited = true`).

The grid detected by analysis is kept in `analysis` (`grid_auto`) so "Reset grid" can go back to it. The grid the user sees and edits is shared performance data (3.5).

The stem cache is not a column: `stem_cache` (record, mode, model version, folder, size, made_at) points to `stems\`.

### 3.5 Shared performance data: a superset of every app

This is the part other apps will read through export packs, so it is the richest. It follows the research's neutral cue model (dj-cue-storage.md A12 and its validation pass).

**Positions.** The master value is `pos_frames`: an integer sample frame at the record's `sample_rate`, counted from the record's **time origin**. The origin is a named convention (`time_origin`). Our own origin, `cp1`, is: decode with our decoder, skip the Xing/Info frame always, trim the encoder delay and end padding the LAME tag reports. Every value written by our own tools uses `cp1`, so our own data never carries the 26 ms ambiguity. The exact definition of `cp1` is fixed by a measurement in task T7 (it can be changed later by a migration, because the origin id is stored with the data).

**A cue** (`cue` table, one row per marker):

| Field | Type | Meaning |
|---|---|---|
| id | uid | |
| record | uid | |
| kind | enum | `cue` (plain or memory), `hot`, `load`, `fade_in`, `fade_out`, `loop`, `main`, `intro`, `outro`, `jump`, `action`, `remix`, `automix`, `beat_marker` (only if an app keeps one as a cue), plus `x:<app>.<name>` for kinds we keep but do not act on |
| bank | enum, null | `hot` or `loop`. Serato keeps hot cues and saved loops in two banks of 8. Traktor puts everything in one bank. Both are representable |
| slot | int, null | Our canonical slot number, counted from 0. The source app's own numbering is in the origin (3.8). There is no upper limit in the standard |
| pos_frames | int, null | Master position. Null only while `pending` (the file is missing so its rate is unknown; section 6) |
| end_frames | int, null | End, for loops and ranges |
| loop_beats | int pair, null | Loop length as a fraction of a beat, for example 4/1 or 1/2 (rekordbox) |
| name | text | UTF-8, up to 255 bytes |
| colour_rgb | int, null | 24-bit colour |
| colour_palette | text, null | The source app's palette id, if it had one |
| order | int | Display order |
| locked | bool | |
| active | bool | The active loop (rekordbox and others) |
| auto_trigger | bool | Saved loop with auto-trigger (VirtualDJ) |
| enabled | bool | |
| subtype | text, null | For automix points: tempo, cut, fade, full; and the point name (realStart, fadeStart, cutStart, cutEnd, fadeEnd, realEnd) |
| action | text, null | For `action` kinds: the script text |
| created_by | enum | `user`, `import:<app>`, `analysis` |
| pending | bool | Position not converted yet |
| extra | json | Anything the source had that has no field yet. Kept, never dropped |

**Flip-like jumps** (Serato Flip: up to 6 per track, each a list of jump and censor steps in seconds): `flip` rows (record, name, enabled, steps json). Kept for round trips; only Serato uses them.

**The grid** (`grid`, one current row per record):

| Field | Type | Meaning |
|---|---|---|
| record | uid | |
| kind | enum | `constant` (one anchor plus a tempo) or `variable` |
| bpm | real | The first segment's tempo (summary) |
| anchor_count | int | |
| anchors | blobref | Packed list. Each anchor: `frame` (int), `beat_number` (int, may be negative for lead-in beats), `bpm` (real, the tempo from this anchor to the next), `beat_in_bar` (1 to 4, or none). A blob, not rows, because a per-beat grid has thousands of anchors per song |
| locked | bool | v1's BPM lock: analysis keeps tempo and grid |
| source | enum | `analysis`, `user`, `import:<app>` |
| precision_note | text | For example "float32 in the source: late positions are coarse" (Serato) |
| grid_rev | int | Bumped on every change. Trellis and other beat-based sections record which revision they were made against |

**Other shared values on `record`:** `key_index` (user edit in `analysis`), `rating` (0 to 5; halves allowed later), `colour` (0 to 7 plus an RGB value), `comment2` (the user's own comment), `gain_trim_db`, `track_colour_rgb`.

**Rules.**
1. The standard does not assume 8 slots. Each export profile has its own limits (section 7).
2. A grid change never silently moves cues. Cues are in frames. An offset tool (V2-082) shifts cues and grid together, with a preview, by plus or minus 1 or 10 ms, and can apply one offset to a whole import.
3. Copying cues from one song to another (V2-086) uses the fuzzy offset from 2.4 step 4.

### 3.6 Module sections

A **section** is one module's or block's memory for one song (Harvesta's deck settings, a sampler's slices, a drum machine's pattern for the song).

| Field (`section` table) | Type | Meaning |
|---|---|---|
| record | uid | |
| owner | text | The module or block id: `harvesta`, `trellis`, `block:<id>` |
| section_version | int | Owned and migrated by the owner |
| schema_id | text | For example `harvesta.deck/1` |
| payload | json (text) | Soft limit 256 KB, hard limit 4 MB. Bigger data goes to blobs and is referenced from the payload |
| summary | json | At most 1 KB, written by the owner, for the browser and for smart playlists (for example `{"badge": true}`). Crate can show and search it without understanding the payload |
| time_mode | enum | `none`, `beats`, `frames`. Tells Crate's offset tool whether this section's positions move when the cues move |
| state | enum | `ok`, `newer_than_build` (read-only here), `owner_missing` (the module is not installed), `migrating` |
| modified_by | text | Build id of the writer |
| modified_at, rev | ts, int | |

`section_registry` (owner, display name, current section version, capabilities: `export_hint`, `time_refs`). A module registers itself when it is installed.

**Rules** (from the standard):
1. A module reads and writes only its own section. The service refuses anything else.
2. A section the running build does not understand is kept untouched: its payload is returned and stored byte for byte, including inside known sections (unknown keys are carried along in an `extra` map by every section reader).
3. Loading a song into a module loads the shared data plus that module's section, nothing else.
4. Sections never go to other apps' formats. The export report always says so. A section owner may offer an `export_hint` (for example Trellis offering "memory cue here: filter sweep", V2-079); the exporter asks for it.

### 3.7 Trellis: the section placeholder

Trellis (controller cues, V2-076) is one section with owner `trellis`. [specs/trellis-v1.md] defines its contents. What Crate promises Trellis, and what Trellis must give Crate:

| Crate provides | Trellis provides |
|---|---|
| A `section` row with versioning, unknown-field preservation, backup and merge | Its payload and its own schema and migrations |
| Up to 4 MB of payload plus blob references for lane data | Lane data in beats against a grid, with the grid's `grid_rev`, an `anchor_frame` and the `time_origin` it was made against (research C2), so a grid correction or a relink offset can be applied |
| The `summary` field for the browser: layers present, overlay present (the gentle badge), lane count | A summary kept up to date |
| A "grid changed" and "time offset changed" message to the owner, with old and new values. Crate never edits the payload itself | A handler that decides what the change means for its lanes |
| Following the song when it moves, is renamed or is relinked by fuzzy match (identity is the uid) | |
| "Not carried" in every export report, unless the section offers an `export_hint` | The optional `export_hint` |
| A gig-session merge rule (1.4): replaced only if the library's version has not changed since the gig | Treating a take recorded at a gig as a normal section write |

Placeholder fields in the summary: `layers` (int), `has_overlay` (bool), `lanes` (int), `grid_rev_made_against` (int). Everything else is Trellis's.

### 3.8 Origins of imported values (D8)

Every value that came from another app has an **origin** row. This is what lets an export put a value back exactly as that app expects (IR-076).

| Field (`origin` table) | Type | Meaning |
|---|---|---|
| id | uid | |
| record | uid | |
| target | text | What it describes: `cue:<id>`, `grid`, `field:<name>`, `playlist_item:<id>` |
| import_run | uid | Which import (section 3.9) |
| source_app, source_version | text | `traktor` 4.4.1, `rekordbox`, `serato`, `virtualdj`, `mixxx`, `engine`, `ableton`, `harvesta1` |
| source_unit | enum | `ms`, `seconds`, `samples`, `samples_stereo_doubled` (Mixxx's database), `frames_1_150` (rekordbox), `beats`, `float32_seconds` |
| source_value | text | The number exactly as read (text, so no rounding is added) |
| source_rounding | text | `whole_ms` (Serato, rekordbox ANLZ), `float64`, `float32` (Serato grid) |
| source_slot, slot_base | int, int | The app's own slot number and whether it counts from 0 or 1 |
| source_type | text | The app's own type code or string |
| source_colour | text | The raw colour |
| mp3_class | enum | The class of the file when imported (a, b or c) |
| mp3_profile | text | The import profile used (for example `traktor-4`) |
| mp3_offset_frames | int | The offset applied to reach `cp1`. Shown to the user in ms |
| decoder | text | The decoder the source app is believed to use |
| raw | blobref | A raw copy of the source data (the NML entry text, the Serato tag bytes, the XML element). Never edited |
| edited_since | bool | The user changed the value after import |

**Use on export.** To the same app and the same profile, with `edited_since = false`, the exporter writes `raw` back. Otherwise it converts from the master value with the profile's unit, rounding and offset.

`import_run` (id, source app and version, source path or checksum, started, finished, counts, report blobref, profile id, backup id). It is also the record of "where this came from" for the user.

### 3.9 History

| Table | Fields | Meaning |
|---|---|---|
| `play` | id (uid, so merging is safe), record, played_at, duration, deck, gig, module | One play |
| `gig` | id, name, started, ended, notes, library copy id | A gig or session |

Summary columns on `record`, kept by the service so smart playlists stay fast: `play_count`, `last_played`, `first_imported`, `played_mark` (v1's check mark kept until reset), `rating`.

### 3.10 Playlists, smart playlists, MyTag, the three shelves

**Playlists** (`playlist`): id, parent (folders nest without limit), name, kind (`folder`, `list`, `smart`), sort order, colour, `is_prep` (v1's Preparation list), rule (json, smart lists only). `playlist_item` (playlist, position, record, added_at, note). A list may hold the same song twice (v1 allows it). Items point at records, so a moved or missing file does not break a playlist. Positions leave gaps so a reorder does not rewrite thousands of rows.

**Smart playlists with nested rules.** The rule is a tree:

| Node | Fields |
|---|---|
| group | `op` (`all`, `any`, `none`), `children` (groups or rules). Depth limit 8 |
| rule | `field`, `op`, `value` (one or two values), `unit` (for ranges and "in the last N days") |

- **Fields:** all 31 of Harvesta 1's smartlist fields (analysis lock, analyzed, artist, BPM, bitrate, catalog no, colour, comment, comment 2, content type, file availability, file name, file path, genre, import date, key, key text, label, last played, lyrics, media source, mix, play count, played this session, producer, rating, release, release date, remixer, time, title) and new ones: shelf, in playlist, has tag, tag in group, cue count, has hot cue, has Trellis, has stems, missing, duplicate likely, loudness, edited.
- **Operators:** v1's 14 (contains, does not contain, is, is not, starts with, ends with, less, greater, in range, yes, no, before, after, in the last N days) and: is empty, is not empty, in set.
- **Evaluation:** a rule compiles to a parameterised query (field names come from a fixed list, values are always bound, never pasted). Fields that are not columns (for example a section summary) use a fallback path. A rule that names another playlist is checked for cycles. v1's flat list ("match all or any, then rules") is a group with leaf children, so it maps with no loss.

**MyTag groups.** `tag_group` (id, name, `exclusive` (pick one, like a mood) or multi, sort order, shelf scope). `tag` (id, group, name, colour, order). `record_tag` (record, tag, added_at). One tagging system for all three shelves. Tags are searchable and in smart rules.

**The three shelves.** One `record` table, with `shelf` and a small extension table each:

| Shelf | Extension | Fields |
|---|---|---|
| Tracks | none (everything above) | |
| Recordings | `recording_info` | session id, source module, source (`master`, `deck`, `player`, `capture`), started, `made_by` module, loudness; `recording_track` (recording, track record, start, end, deck): the track list, as pointers to records |
| Sounds | `sound_info` | kind (`one_shot`, `loop`, `kit_piece`, `sample`), category, kit id, root note, tempo (loops), bars, key, licence or source note, `clip_of` (a clip's source record, or null) |

Rules for the shelves: a recording or sound made by Combine is the user's work and is never cleaned up automatically (rule 4). Every item knows where it came from: session, tracks, date, module (MODULES-v2.md, "Crate's wider role"). Edits to audio (trim, fade, level, split) make a new file in Crate's own data folder, or are stored as an edit list applied on playback; never a change to the original. One search, one tagging system and one preview across the shelves.

### 3.11 Clips as pointers to track regions

A clip (a sample cut from a track, for a sampler, drum machine or Harvesta) is a `record` with `shelf = sounds` and `storage = pointer`, plus a `clip` row:

| Field | Type | Meaning |
|---|---|---|
| record | uid | The clip's own record (so it can be tagged, searched and put in lists like any sound) |
| source | uid | The source record. If the source file moves, the clip follows (identity) |
| start_frames, end_frames | int | The region, at the source's rate, in the source's `time_origin` |
| fade_in_frames, fade_out_frames | int | |
| gain_db | real | |
| pitch / stretch | json | Root note, warp mode, key-lock |
| loop | bool | |
| slices | json | Slice points for a sampler |
| rendered | uid, null | When the user asks for a real file, a Sounds record made in Crate's folder. Until then no copy exists and the original is untouched |

Tempo, key, grid and stems come from the source record when the clip is used ("the analysis comes with the file"). If the source is relinked with a time offset, the clip's region moves with it. If the source is missing, the clip shows as missing, and keeps its settings.

---

## 4. Versioning and migration

### 4.1 Three version levels

| Level | Where it is stored | Meaning | Changed by |
|---|---|---|---|
| Database schema | The `user_version` pragma and `library_meta.schema` (an integer) | The tables and columns | Crate, forward-only numbered migrations compiled into the build |
| The standard | `library_meta.standard` (`major.minor`) | The record format as published. Minor: only additions. Major: something old changes | The standard's owner, with the JSON Schema (IR-087) |
| Each section | `section.section_version` and `schema_id` | One module's payload | That module's migrations, registered in `section_registry` |

`library_meta` also holds `writer_min` and `reader_min`: the oldest build that may write, and the oldest that may even read. A newer build raises them only when it must.

### 4.2 Rules

1. **Backup first, always** (section 5). A migration with no backup does not start.
2. **Dry run.** Every migration can be asked for a report first: what changes, how many rows, how long, how much space.
3. **One transaction where possible** (SQLite schema changes are transactional). A long data migration runs in batches under a resumable marker (`migration_state`), so a stop in the middle can continue or be rolled back to the backup.
4. **Verify before commit:** foreign key check, integrity check, row counts match the plan, and for a data migration a sample of records re-read and compared. If any check fails, roll back and restore the backup, and say so in plain words.
5. **No downgrade.** "Go back" restores the matching backup, or refuses with a plain message (IR-129). A rolled-back app version may not be able to read a newer database; the Package Manager uses the backup's recorded schema number to decide.
6. **Additive changes first.** A new column, table, enum value or section is a minor change and older builds keep working on the parts they know.
7. **Journal.** `migration_log` (id, kind, from, to, started, finished, result, backup id).

### 4.3 What an older build does with a newer library

| Library is... | Older build does |
|---|---|
| Same schema, newer minor standard | Opens and works. Unknown columns are ignored. Unknown enum values are shown as `x:<text>`. Nothing it does damages what it does not know |
| Higher `reader_min` than the build | Refuses to open. Message names the build needed and the matching backup |
| Higher `writer_min` than the build | Opens read-only. Says why |
| A section newer than the build | Section state `newer_than_build`: read, shown, never edited, kept byte for byte |
| A section from a module that is not installed | State `owner_missing`: kept untouched, listed in the library page |

### 4.4 Section migrations

The owner registers `migrate(from, to)` for its sections. Crate runs them: at library open for Crate's own tables; for module sections, when the owner first loads the section (lazily, one song at a time), and in bulk on request. The gig app never migrates a section in performance mode. It reads a section at its own version or treats it as `newer_than_build`. A section migration writes the old payload to the backup trail (an entry in `section_history`: record, owner, old payload blobref, at), so one song's section can be put back without restoring the whole library.

### 4.5 Written down, and a file form (V2-077)

- The standard is a document, with a **JSON Schema** published with it (IR-087).
- **File form** (for backup, for moving between laptops, and as the public format if Combine Pro goes public): one JSON file per song (`.cprec`) and one per playlist (`.cplist`), or a zipped package of many (`.cplib`) with its blobs. Each song file holds: standard version, uid, fingerprints and path hints, facts, user data, analysis, cues, grid, sections (each with owner and version, payload untouched), origins (with raw blobs), history. Import matches by fingerprint, so the file form works across laptops. It is also the readable fallback for the binary database.
- Interchange later (not designed here): OpenTimelineIO for edit lists, Standard MIDI Files for lanes, DAWproject for automation (research C5).

---

## 5. Backups (V2-021)

### 5.1 Where

| What | Where |
|---|---|
| Backups | `<library folder>\backups\`, one file per backup: `<date>-<time>-<reason>-s<schema>.cpbak`, with a small manifest (`.json`): reason, app version, schema and standard versions, record count, size, hash of the file, the run it protected |
| A second location | A setting: a folder on another drive. When set, every backup is also copied there. Crate shows a plain warning if no second location is set and the library is large |
| What a backup holds | A consistent copy of `crate.db` made with SQLite's backup function while the library is in use (compressed). Blobs are not copied: they are immutable and named by hash, and the tidy-up of blobs is user-started only, with a warning that backups need them |

### 5.2 When (all automatic)

| Before... | Label |
|---|---|
| Every import (V2-019, V2-075) | `import` |
| Every schema or section migration | `migration` |
| Every batch job: relocate, re-analysis of many songs, auto-cue run, batch edit of more than a set number of records, merge of a gig session, purge, record merge | `batch` |
| A restore (so a restore can itself be undone) | `restore` |
| Making a gig copy | `gigcopy` |
| First open after a Harvesta 1 migration | `first` |
| At close, if the library changed (like v1's last 20 copies) | `rolling` |

Not in performance mode: no backup, no batch job, no migration.

### 5.3 How long they are kept

| Kind | Kept |
|---|---|
| `migration` | The newest for each schema version, until the user deletes it |
| `import`, `batch`, `restore`, `gigcopy` | Newest 30, and anything under 60 days old |
| `rolling` | Newest 20, plus one a day for 14 days, plus one a week for 8 weeks |
| Deleting | Always the user's action, with the size shown. Crate checks free space before it makes a backup and refuses a job it cannot protect |

A backup of 100,000 records is expected to be 100 to 200 MB compressed (a guess: to be measured).

### 5.4 One-click restore

"Library > Backups" lists backups with date, reason, size and record count. **Restore** does this:

1. Refuses if the gig app or any other connection is open. Says "close Harvesta first".
2. Makes a `restore` backup of the current state.
3. Verifies the chosen backup (hash and quick check).
4. Swaps the files atomically, then runs the integrity check and the foreign key check.
5. Reports what changed (record count and the number of changes since the backup).

Later and small: **restore one song's data** from a backup (cues, grid, sections) without touching the rest. This is the answer to "my batch edit went wrong on 40 songs".

---

## 6. Migration of the Harvesta 1 library

### 6.1 Principles

- **Read-only.** Harvesta 1's data folder is never changed, locked or deleted. Harvesta 1 can keep running at gigs while v2 is built.
- **Dry run first.** No library is made until the user has read the report and said go.
- **Nothing lost, proved.** Crate keeps the original `collection.txt` as a raw blob, and can write Harvesta 1's collection format back out (the `harvesta1` export adapter). The test: migrate, export, compare line by line with the original. They must match for every field v1 writes.
- **Can run again** (task T13): Harvesta 1 stays in use at gigs, so a second run picks up changes made in v1 since. It matches by path and identity and never overwrites a value the user has edited in Crate since (`edited_since`); conflicts are listed.

### 6.2 What is read

| File or folder | What it gives | Notes |
|---|---|---|
| `collection.txt` | Tracks, playlists, smartlists, the Preparation list | Same recovery as v1 (the file, then a finished temp file with a valid trailer, then `.bak`). Versions 1 and 2 are read. A later version number is refused with a message. Lines of an unknown kind are not dropped: they are listed in the report and kept in the raw blob |
| `Analysis\*.analysis` | The auto tempo, grid and key (what analysis found, as opposed to what the user edited) | Keyed by a hash of the path, so each file holds its own path to match back |
| `Stripes\*.stripe` | Overview waveform (400 columns of low, mid, high, peak) | Keyed by the same path hash. Imported as a blob (`waveform_overview`, algorithm `v1-stripe`) |
| `Stems\<key>-<mode>\` | Stem caches | Left where they are and registered in `stem_cache` as external. A "move into the library" action comes later. The report gives the size. Matching is by the `path` and `key` inside each `stems.txt` |
| `History\history_*.m3u`, `history_live.part` | Plays | One gig per file. A leftover live part file is read as a gig that ended in a crash |
| `Covers\` | Imported covers | Copied into `art\` |
| `playlist.txt`, `analysis.tsv`, `music_folder.txt` | Old formats | Used only if the collection is missing, as v1 does |
| `browser.txt`, `settings.txt`, `window.txt`, `wave_look.txt`, `Rigs\` | Screen layout, settings, rigs | Not library data. Not migrated here. Listed in the report as "carried by the settings migration" (not specified here) |

### 6.3 How fields map

**Track line** (`T` line of `collection.txt`; every field v1 writes):

| v1 field | Goes to | Note |
|---|---|---|
| ref | `record_path` (path) | Path form `demo:<n>` is a built-in demo: not migrated (the app makes them itself). Listed in the report. Playlist items that point at demos are listed |
| title, artist, album, label, genre, comment, remixer, producer, mix, catno, date, lyrics, keytext, trackno, bitrate | tags (effective), `tags_read` is refilled from the file when it can be read | v1 holds these as last read or edited in v1. Where a value differs from the file's tag, it is marked edited |
| comment2 | `comment2` | The user's own comment |
| rating (0 to 5), color (1 to 7) | `rating`, `colour` | v1's seven-colour table is stored with its RGB |
| imported, lastplayed, plays | `first_imported`, `last_played`, `play_count` | |
| bpm, key, gain, secs | analysis summary columns, `duration` | `secs` is seconds; frames are made when the rate is known (below) |
| grid, gridm | `grid` and its anchors | `grid` is one anchor, `gridm` is a list of `seconds@bpm` anchors |
| cues | `cue` rows | Below |
| cover, flags `x` | art and `cover_removed` | |
| flags `p`, `l`, `a`, `c`, `f` | `played_mark`, grid and analysis lock, `analyzed`, has cover, `state = unreadable` | |

**Cues.** v1's cue is: type (0 cue, 1 fade-in, 2 fade-out, 3 load, 4 grid, 5 loop), position in seconds, loop length in seconds, a hotcue slot 0 to 7 or none, and a name.

| v1 | Crate |
|---|---|
| type 0 with a slot | `hot`, `bank = hot`, `slot` = the slot |
| type 0 without a slot | `cue` (memory) |
| type 1, 2, 3 | `fade_in`, `fade_out`, `load` |
| type 4 (grid marker) | A grid anchor if the grid does not already hold it (v1 stores grid markers both ways; they are de-duplicated within 1 ms and the original is kept in the origin) |
| type 5 (loop) | `loop`: `end = position + length`. A loop that has a slot keeps `bank = hot` (Traktor has one bank) |
| name | name |

**Positions and the time origin.** This is the one place where care is needed.

1. v1 stores cue and grid positions in **seconds**, and v1 decodes MP3s with its `Traktor` timeline (the encoder delay left in and the Xing/Info frame as one frame of silence in front, measured against Traktor in `reference/parity/grid-sync-verify.md`). Positions imported from Traktor were stored as milliseconds divided by 1000 with no change. So every v1 position is in "Traktor's timeline" and the origin of every migrated value is `harvesta1-traktor`.
2. To get `pos_frames` in `cp1`, the migration needs two things: the file's sample rate and the difference between the two timelines for that file. Both come from reading the head of the file once (v1's decoder already has both timelines; the difference is a few thousand frames at most and depends on the MP3 class).
3. The migration therefore stores, per value: the raw seconds (`source_value`, unit `seconds`), the converted `pos_frames`, and `mp3_offset_frames`. The report counts files by class and shows the largest offset.
4. **If the file is missing** the rate and the class are unknown. Positions are kept as raw seconds with `pending = true` and converted when the file is found (relink or drive plugged in). Nothing is guessed.

**Playlists.**

| v1 | Crate |
|---|---|
| Node kinds F, P, S with ids and parents | `playlist` kind `folder`, `list`, `smart`, same tree |
| Items (path strings, in order, repeats allowed) | `playlist_item` by record. A path with no record gets a placeholder record in state `missing`, listed in the report |
| Smartlist: match all or any, flat rule list (field name, operator name, value) | One group (`all` or `any`) with rule children. Field and operator names map one to one. A rule whose field or operator is unknown is kept as raw text in `extra` and reported |
| PREP | `is_prep` on that playlist |
| History m3u | `play` and `gig` rows |

### 6.4 What can be lost

The aim is nothing. The honest list of what is not carried as data, each shown in the report:

| Item | Why | Safe because |
|---|---|---|
| Built-in demo tracks and playlist items pointing at them | The app generates them | Harvesta 2 ships its own demos. Listed |
| In-memory states (`played_session`, stripe present flag) | Never saved by v1 | Recomputed |
| Settings, layouts, rigs, browser columns | Not library data | Stay in v1's folder. Settings migration is separate |
| Collection backups in `Backup\Collection` | Old copies | Stay where they are. A second run can read any one of them |
| Lines of an unknown kind | Written by a newer v1 than this reader | Kept in the raw collection blob and listed |

### 6.5 The dry-run report

Written to a report file and shown on screen, before anything is made:

| Section | Content |
|---|---|
| Source | Folder, collection version, file size, whether it was whole or recovered from `.bak` |
| Counts | Tracks, in collection, missing, with grid, with cues by type, hot cues, loops, playlists, folders, smartlists, rules by field, plays, gigs, covers, stems entries and bytes, stripes |
| Files | How many files were readable now, how many missing, unreadable headers, by format. MP3 count by class (a, b, c), with the offset range and how many positions will move |
| Warnings | Duplicate paths (same file written two ways), items with no track, hot cue slots out of range, unknown lines, unmatched analysis and stripe files, smartlist rules that do not map |
| Not carried | The table in 6.4 with counts |
| Cost | Estimated time, library size, space for the backup and for the stem links |
| Verdict | "Safe to migrate", or what to look at first |

### 6.6 Proof of no loss

1. Re-read every migrated track from the new library and compare with the v1 line (all fields v1 writes, positions converted back to seconds through the stored offset must equal the original to the precision v1 wrote, 6 decimals).
2. Run the `harvesta1` exporter and diff its output against the original `collection.txt` (order and escaping normalised). The diff must be empty except the lines listed in 6.4.
3. Compare every playlist's item list and every smartlist's results (evaluate each rule set on both sides on the same tracks).
4. The report from step 1 to 3 is stored with the import run.

---

## 7. Importer and exporter

### 7.1 Adapter interface (V2-075, V2-077)

One adapter per outside format. Crate's own model is the hub. Adding a format never touches another adapter.

| Part | What it does | Promise |
|---|---|---|
| `describe` | Name, versions of the format it knows, what it can do: import, export, both; reads live data or files; writes into copies | Used by the screens and the report |
| `profile` | The format's limits and conventions as **data**, not code (7.3) | Shown to the user. Changeable without a new build (the MP3 offset values especially) |
| `find` | Where this app's library lives on this machine, or ask for a file | Finds a likely default folder. Never opens it |
| `open` | Makes a **copy** of the source and opens the copy read-only | The source is never locked or changed. Size limits. Parser panics are caught |
| `scan` | A dry run: counts, warnings, what would be skipped | Writes nothing |
| `read` | Streams `ImportedRecord`s: identity hints (path, size, duration, hash if the format has one), tags, cues, loops, grid, ratings, play counts, playlists, folders, extras, and the raw data of each | One bad song is skipped and reported; the import carries on (IR-040) |
| `plan_export` | Given a selection and a destination profile, lists for every song what is carried, changed (demoted, cut, flattened) and dropped, and the copies needed | A dry run. The user sees it before anything is written |
| `write_export` | Builds the pack folder | Section 7.5 |
| `verify` | Reads the pack back with the same adapter and compares | The round-trip test, in the product |

**Import pipeline.**

1. Backup (section 5).
2. `scan` and show the report.
3. `read` into a staging area (memory and a temp file), not the library.
4. **Match** each imported song to an existing record: path, then `audio_hash` or `quick_id` (when the app gives a path we can read), then file name plus duration, then unmatched means new. Ambiguous matches are listed for the user, not guessed.
5. **Merge by field, add-only by default:** fill what is empty; never overwrite a value the user edited or locked; where both have a value and they differ, keep ours and list it. The user may choose "take theirs" per import.
6. Write in batches of short transactions (section 1.3). Each value gets its origin and raw blob.
7. Apply the app's MP3 offset profile (7.3) and show the offset used.
8. Save the report (`import_run`). Analysis can be switched on for new songs, per data type, never overwriting edited values (IR-010, IR-026).

### 7.2 Export packs (V2-077)

Choose playlists and a destination profile. Crate builds a **pack**: a folder outside the library, with copies of the songs and the data in the destination's format, plus a report. The user moves it.

| Rule | Detail |
|---|---|
| Copies only | The songs in a pack are real copies (never hard links or shared-data copies: a tag written into one would change the original). Tags and cues are written into the copies only |
| Originals checked | Before and after every export, the size, modified time and `audio_hash` of each original are compared. A difference stops the export |
| Never into another app's live library | The user takes the pack there |
| Writes only what the destination can hold | Its units, its rounding, its slot limits, its MP3 offset profile |
| Overflow and limits (IR-077) | Extra hot cues become memory cues or are dropped; long names are cut; a variable grid is flattened to one anchor with a warning; each change is in the report |
| Report | What was carried exactly, changed, and could not be carried. Sections, Trellis and module data are always "not carried" unless the owner offers an `export_hint` |
| Disposable | A pack can be rebuilt at any time |
| Target path | The pack asks where the files will be on the target machine (for formats that store paths), default the pack folder |
| Playlist formats | M3U, M3U8, PLS, TXT and CSV also (IR-057) |

### 7.3 Per-app profile: slot limits, units and MP3 offset

A profile is a data file. "Status" says how sure the numbers are: **C** confirmed from a source, **U** unverified (a forum or a search summary), **M** measured by us. Numbers marked U are settled by the test in the last column of 7.7 before the adapter writes.

| App / format | Hot cues | Loops | Memory cues | Names | Position unit and rounding | Slot base | Grid model | Status |
|---|---|---|---|---|---|---|---|---|
| Traktor (collection NML) | 8 (`HOTCUE` 0 to 7, assumed zero-based; v1 reads it this way) | Type 5, may sit in a hot cue slot | Cues without a hot cue slot | None known | `START` milliseconds (decimal, whole or fractional). `LEN` unit unconfirmed (v1 reads ms) | 0 (U: sources disagree) | One grid cue (type 4) plus `TEMPO BPM`. Variable grids not in the format | Type values and ms: C (community). LEN, slot base: U |
| rekordbox XML | Num 0 up (0 is A) | Type 4 with Start and End | Num -1 | Name attribute | Seconds, float | 0 | `TEMPO` elements, several allowed | C |
| rekordbox desktop database | 16 (U) | many | 10 (U) | | ms, plus 1/150 s frames | | Grid is in analysis files | Encrypted; not touched. Use XML |
| Pioneer USB (export.pdb + ANLZ) | 8 on CDJ-3000; read 1 up | loop-out ms, fractions | memory = 0 | comment | ms | 1 | Per-beat list, BPM x 100 | Read through rekordcrate. Write is V2-069 (stage 9) |
| Serato (tags in files; crates) | 8 | 8 saved loops | n/a | cue 1 to 51 bytes, Flip 1 to 11 | ms whole (cues), float32 (grid), seconds double (Flip) | 0 | Anchors plus a terminal BPM | C. Written into copies only. Both `Markers_` (14 entries, 5 cues) and `Markers2` kept consistent, because Serato prefers `Markers_` |
| VirtualDJ | about 99 (U, forum) | saved loops with slot | Points without a number | | Seconds float in v8 (U, unofficial) | 1 in one example | `Scan` BPM as seconds per beat, `beatgrid` POIs | Mostly U. Type values are strings |
| Mixxx | many (U) | type 4 | main cue | | Engine samples, doubled for stereo | 0 | `beats` blob | Export waits (Mixxx has no Traktor import). Imports Serato tags and rekordbox USB |
| Engine DJ | 8 | 8 | | 1 to 255 bytes | Samples | | Default and adjusted marker lists | 1.x layout confirmed; 2.x layout unverified: **no export until one real exported drive is inspected** (IR-070) |
| Ableton (.asd sidecar) | n/a | n/a | n/a | | Seconds and beats per warp marker | | At least two warp markers | Trellis only (V2-080), stage 9 |
| Harvesta 1 collection | 8 | yes | yes | | Seconds, 6 decimals | 0 | Anchors `seconds@bpm` | C. Used for migration proof and a way back |
| Combine Pro file form | unlimited | | | | Frames | | | The standard itself |

**MP3 offset profile.** One MP3 shift between apps comes from whether an app counts the file's info frame as audio. That shift is one frame: 1152 samples (26.1 ms at 44.1 kHz and 24 ms at 48 kHz). So a profile stores the offset in **frames**, per file class, and the screens show it in ms:

| Profile field | Meaning |
|---|---|
| `id`, `app`, `versions` | For example `traktor-4`, `serato-mad-ffmpeg-v1` |
| `counts_info_frame[class]` | For classes a, b and c: does this app's timeline include the info frame as audio (true means positions are 1152 frames later than ours) |
| `extra_offset_frames[class]` | Any other known constant (CoreAudio class offsets for Serato: -12, -40 or -60 ms) |
| `confidence` | `measured`, `published` (the Mixxx constants), `unverified` |
| `test_set` | Which files of the MP3 test set it was checked with |

Starting values: Traktor's profile is **measured** (v1's `Traktor` timeline against 216 files of the user's own collection). The Serato profile starts from the values Mixxx publishes for its decoders (minus 26 ms at 44.1 kHz, minus 24 ms at 48 kHz). rekordbox, VirtualDJ and the others start `unverified`: no offset is applied and the report says so. A small **test set** holds one MP3 of each class, each loaded in each app (IR-078). The user's own "late cue" report is answered by the cue offset tool (V2-082).

### 7.4 Traktor adapter, in full (built first)

**Why first:** the user's own library is Traktor's, and v1 already reads and writes parts of an NML. The calibration step also settles the open points in the research.

**Step 0: the calibration export (IR-065).** Before any code: in Traktor 4.4.1 make one track with one hot cue at slot 1 only, then one with a 4-beat loop at a known BPM, one fade-in, one fade-out, one load marker, one grid marker. Export. Read `collection.nml` (and, on one MP3 with tag writing on, the private `TRAKTOR4` tag). This settles: the type values, the `START` unit, the `LEN` unit, whether hot cue 1 is stored as 0 or 1, and what a colour looks like if Traktor 4 stores one. The files become the golden fixtures of the tests. This is a 10-minute job for the user and it must happen first (open question Q5).

**Import side.**

| Item | Detail |
|---|---|
| Find | v1's `find_traktor_setup` already finds the newest `Traktor <version>` folder and its `collection.nml` |
| Open | Copy the NML to a temp file. Read the copy. Do not touch `collection.nml` or the `.tsi` |
| Parse | A streaming XML reader, not v1's text splitting, for a 100,000-entry file (an NML can be hundreds of MB). Size limit, depth limit, catches panics (IR-040) |
| Path | `VOLUME` + `DIR` + `FILE`, where `/:` is the folder separator (v1 does this). Volume names map to drive letters. On the source being on another machine, a root-mapping step lets the user say "Traktor's `E:\Music` is my `D:\Music`" |
| Fields read | ENTRY (TITLE, ARTIST, LOCK), LOCATION, ALBUM (TITLE), INFO (GENRE, LABEL, COMMENT, REMIXER, PRODUCER, KEY_LYRICS, KEY, RANKING or RATING, PLAYCOUNT, LAST_PLAYED, IMPORT_DATE, RELEASE_DATE, PLAYTIME_FLOAT or PLAYTIME, BITRATE), TEMPO (BPM), LOUDNESS (PERCEIVED_DB, ANALYZED_DB), MUSICAL_KEY (VALUE 0 to 23), CUE_V2 (NAME, TYPE, START, LEN, HOTCUE). All of these v1 reads today. Anything else (colours, display order, `REPEATS`, stems entries, unknown attributes) is **kept** in `extra` and in the raw blob, not dropped |
| Mapping | TYPE 0 with HOTCUE >= 0: `hot`. TYPE 0 with HOTCUE -1: `cue`. 1: `fade_in`. 2: `fade_out`. 3: `load`. 4: grid anchor (and the BPM from TEMPO). 5: `loop` (end = START + LEN). Rating: RANKING in steps of 51 gives stars, as v1 does |
| Positions | `START` read as text, kept in `source_value` (unit ms, float). `pos_frames = round(START x rate / 1000)` minus the offset of the `traktor-4` profile for this file's class |
| Grid | One grid cue plus BPM gives a constant grid. Several grid cues give a variable grid |
| Playlists | Folder and playlist nodes keep their tree (v1 flattens to playlists; Crate keeps folders). Entries are `PRIMARYKEY` paths, matched to records. Smartlist nodes: the stored result list is imported as a static list and the search expression is kept as raw text |
| Stems and the TRAKTOR4 file tag | Not read in the first version. The file tag is optional, later, read-only (the same facts are in the NML) |
| Round trip | The raw `ENTRY` text is kept per song (blob), so a Traktor-to-Traktor export can put untouched values back exactly |

**Export side (a Traktor pack).**

| Item | Detail |
|---|---|
| Output | `<pack>\collection.nml` (`NML VERSION="19"` as v1 writes; the version Traktor 4.4.1 expects is checked against the calibration fixture) and `<pack>\Music\...` with copies of the songs, and `REPORT.txt` |
| Never | The user's live `collection.nml`, or any file in a Traktor folder |
| Entries | Same fields as the import side, written from the master values. For songs whose `edited_since` is false and whose origin is Traktor, the raw attributes are written back |
| Cues | `hot` to `CUE_V2` TYPE 0 with HOTCUE = slot. At most 8 hot cues: more become memory cues (HOTCUE -1) named with their old slot, and are reported. `cue` to TYPE 0, HOTCUE -1. `fade_in`, `fade_out` to TYPE 1 and 2. `load` to TYPE 3 (only one load per track is assumed; extras become cues, reported). `loop` to TYPE 5 with START and LEN. Other kinds (intro, outro, jump, action, remix, automix, flip) have no place: dropped and reported, or turned into a memory cue with a prefixed name if the user chooses |
| Grid | A constant grid: one grid cue (TYPE 4) at the anchor and `TEMPO BPM`. A variable grid is flattened to the first anchor, with a warning, and the user may pick the anchor ("export from the point you choose") |
| Positions | `START` in ms from the master frames, with the `traktor-4` offset put back. Rounding to the precision the profile gives (3 decimals); the report says when a value moved by more than 1 ms |
| Not carried | Sections and Trellis, MyTag groups (unless the user picks "write as comment"), analysis blobs, history beyond play count and last played, colours until the calibration says where they go |
| Playlists | Folders and lists as `NODE` entries with `PRIMARYKEY`. Smart playlists are written as the static result at export time (reported) |
| Paths | `LOCATION` is written for the target path root the user gave |
| Verify | The pack is read back with the Traktor import side and compared with what was planned; the original songs are checked unchanged |
| Report | Per song: exact, changed (what and why), dropped. Totals at the top. Saved in the pack and in Crate |
| How to use | A short text in the pack with Traktor's own steps for importing a collection or a folder (to be written from Traktor's manual by Dev) |

### 7.5 Other adapters (listed, not specified here)

| Adapter | Import | Export | When | Notes |
|---|---|---|---|---|
| Harvesta 1 collection | yes | yes | Stage 3 (migration) | Section 6. The way back |
| Combine Pro file form | yes | yes | Stage 3 | Section 4.5 |
| Traktor NML | yes | yes | Stage 4, first | 7.4 |
| rekordbox XML | yes | yes | Stage 4, second | Seconds float; `TEMPO` list; Num 0 up |
| rekordbox USB (export.pdb, ANLZ) | yes, through rekordcrate (MPL-2.0) | later | Read stage 4. Write V2-069, stage 9 | rekordcrate 0.3.0 does not read newer encrypted exports or the desktop database, and its writer does not recalculate header sizes |
| rekordbox desktop database | no | no | | Encrypted. Use the XML. pyrekordbox as a second opinion in tests (IR-146) |
| Serato crates and tags | yes (tags read from files, crates) | pack with tags written into copies; crate files | Stage 4 read, stage 9 export | Preference of `Markers_` over `Markers2` |
| VirtualDJ | yes (`database.xml`) | pack | After the above | Never write its live database |
| Mixxx | yes (read a copy of `mixxxdb.sqlite`) | pack through formats it reads | Later | |
| Engine DJ | yes (1.x layout) | wait for one real drive | Later | IR-070 |
| Ableton `.asd` | no | Trellis hints only (V2-080) | Stage 9 | |
| M3U, M3U8, PLS, TXT, CSV | yes | yes | Stage 4 | IR-057 |

---

## 8. Work breakdown

Sizes: S is days, M is 1 to 2 weeks, L is several weeks. These are the planning guess; Dev sizes them. "Stage" is the ROADMAP stage that needs it.

### 8.1 Tasks

| ID | Task | Size | Stage | Needs | Notes |
|---|---|---|---|---|---|
| T1 | Spike: SQLite in WAL, a 100,000-song synthetic library, the targets of 1.2, two processes writing at once, a gig-priority test, the Yoga | S | 3 | none | Settles the settings and the targets before any schema work. Chooses the SQLite binding and the FTS5 trigram option |
| T2 | Library service: thread, message API, connection roles, change detection, performance-mode signal | M | 3 | T1, stage 1 messages | The first form of the Kit's library access |
| T3 | Schema v1, migration framework (numbered scripts, `user_version`, `library_meta`, `reader_min` and `writer_min`, journal, verify step) | M | 3 | T1 | Everything else builds on it |
| T4 | Identity: payload readers per format (MP3, FLAC, WAV, AIFF, M4A), `quick_id`, `audio_hash`, MP3 classifier, background hasher, stat watcher | M | 3 | T3 | MP3 classifier also needs the LAME tag checksum |
| T5 | Paths, roots, relink engine and the missing-file manager (steps 1 to 5 of 2.4, bulk re-point, folder re-point, ambiguity list) | M | 3 and 4 | T4 | V2-015 |
| T6 | Facts and user data: tag reader (read-only), effective values and edit tracking, analysis table and blob store, summary columns, FTS index | M | 3 | T3 | |
| T7 | Shared performance data: cues, grid, origin, raw blobs, `cp1` time origin (the measurement that fixes it), conversion between origins, offset tool core (V2-082) | M | 3 | T3, T4 | The core of the standard |
| T8 | Sections: registry, envelope, unknown preservation, summaries, state handling, `section_history`; the Trellis placeholder | S | 3 | T3 | Trellis spec fills in |
| T9 | Backups and restore (V2-021): online backup, manifest, retention, second location, restore with an undo backup, free-space check; per-song restore as a later part | M | 3 | T3 | First, because T12 and T14 depend on it |
| T10 | Playlists, folders, MyTag, smart-playlist compiler with nested rules, cycle check | M | 4 | T3, T6 | |
| T11 | Shelves and clips: extension tables and the clip pointer; the Recordings and Sounds screens are stage 6 | S | 4 (tables), 6 (screens) | T3, T7 | |
| T12 | Harvesta 1 reader and dry-run report | M | 3 | T3 (can start the reader before) | Includes the stem, stripe, history and cover readers |
| T13 | Harvesta 1 migration commit, re-run merge, the `harvesta1` exporter, and the no-loss verification | M | 3 | T7, T9, T12 | |
| T14 | Adapter framework and import pipeline: staging, matching, field merge policy, reports, untrusted-input guards | M | 4 | T5, T7, T9 | |
| T15 | Traktor calibration export and fixtures | S | 4 (do early) | the user | 10 minutes of the user's time, a day of Dev's |
| T16 | Traktor importer (7.4) | M | 4 | T14, T15 | |
| T17 | Export engine and Traktor pack: copies, originals check, report, verify | M | 4 (Traktor first), 9 (the others) | T16 | |
| T18 | MP3 profile system and the MP3 test set (one of each class, checked in each app) | S | 4 | T4, T7 | |
| T19 | Gig library copy, `session.db`, folding in, conflict list (V2-085, section 1.4 and 1.5) | M | 4 | T2, T9 | |
| T20 | Copy cues between songs (V2-086): fuzzy fingerprint and offset by cross-correlation | M | 4 | T4, T7 | The fuzzy fingerprint licence is open question Q7 |
| T21 | Library access for modules (the Kit's surface): read shared data and own section, write own section only, permissions | M | 5 | T2, T8 | Stage 5 with the Kit |
| T22 | Scale and soak harness: 100,000 songs, gig-priority, crash and kill tests | S | 3 and 4 | T1, then grows | Runs in the build every night once it exists |
| T23 | File form (`.cprec`, `.cplist`, `.cplib`) and the published JSON Schema | M | 4 | T7, T8 | |
| T24 | rekordbox XML, Serato (tags read, crates), M3U family adapters | M each; Serato M to L | 4 and 9 | T14 | Not detailed here |

### 8.2 Order and what runs in parallel

```
T1 -> T3 -> +-> T4 -> T5
             |       \-> T7 -> T13
             +-> T6   (T7 needs T4)
             +-> T8
             +-> T9  --------> T13
T12 (reader) starts with T1; its commit part waits for T3, T7, T9
T2 starts after T1 (and the stage 1 message boundary)
T10, T11 after T3, T6, T7
T14 after T5, T7, T9;  T15 now;  T16 -> T17 after T14 and T15;  T18, T19, T20, T23 in parallel after T7 and T9
T21 with the Kit (stage 5);  T24 after T14
```

| Group | Tasks | Can run in parallel with |
|---|---|---|
| Foundation | T1, T3 | T12's reader, T15 |
| Record | T4, T6, T7, T8, T9 | Each other after T3 (T7 waits for T4's hashing and MP3 classifier) |
| Harvesta 1 migration (stage 3 gate) | T12, T13 | The record group |
| Crate library (stage 4) | T5, T10, T11, T14, T16, T17, T18, T19, T20, T23 | In pairs, two writers on different files |
| Later | T21, T24 | |

**Critical path to the stage 3 gate:** T1, T3, T4, T7, T9, T13. Stage 3's gate is "a recorded move plays back to the beat after a restart and after the file is moved" (needs T4, T5 in part, T7, T8). **Critical path to the stage 4 gate:** add T14, T16, T17, T18 and T22.

### 8.3 Tests

| Test | What it proves | Stage |
|---|---|---|
| **Round trip, per adapter** | Import a fixture library, export a pack, import the pack: the same library (the stage 4 gate). Compare per song: identity, tags, cues (kind, slot, name, position within the profile's rounding), grid, playlists, ratings, play counts. Differences must be exactly the ones the report listed | 4 |
| Traktor golden fixture | The real calibration export read by our importer, written by our exporter, diffed attribute by attribute against the original | 4 |
| Origin exactness | A value imported from app X and exported back to X unedited is identical to the source text. Edited values convert with the profile's unit and rounding | 4 |
| **100,000 songs stay fast** | A synthetic library of 100,000 songs (realistic: 3 to 6 cues each, 10 percent with variable grids, 200 playlists, a smart playlist with 4 levels). All targets of 1.2, on the Yoga. Repeated after every schema change | 3 and 4 |
| Gig priority | A loop of gig-role writes while Crate runs a large import: the gig write waits at most 50 ms at the 99th percentile; the audio thread makes zero database calls (a counter on the audio thread, asserted in a stress run) | 3 and 4 |
| Performance mode | With the flag set, Crate refuses every write; Harvesta writes only to `session.db`; folding in twice adds nothing twice | 4 |
| Crash and kill | Kill the program at random points during writes, migrations, backups and restores, 1,000 times: the library opens, the integrity check passes, no song's data is half written | 3 |
| **Migration with no loss** | The Harvesta 1 test: 6.6 steps 1 to 3 on the user's real library (copied) and on a synthetic one with every field and edge case: missing files, duplicates, demos, every cue type, empty smartlist, unknown lines, a truncated file recovered from `.bak` | 3 |
| Migration framework | Every schema step run on a library from the previous release, with an injected failure at each step: the backup is restored and the library is as before | 3 |
| Unknown sections | A library with a section from an unknown owner and a known section with unknown keys goes through a migration, a backup and a restore, a gig copy and a file-form round trip: byte for byte the same | 3 and 4 |
| Originals never change | Hash, size and modified time of every music file before and after an import, an export, a relink, a backup and a migration. A code check that only the read-only opener touches music paths | 3 and 4 |
| Relink | Move 1,000 files, rename 1,000, re-encode 100, copy 100 to a second folder: found by the right step, ambiguous ones listed, nothing taken silently | 4 |
| MP3 classes | The test set: a file of class a, b and c, in each app that is available, offsets match the profile | 4 |
| 25-song export pack (V2-077's gate) | The pack opens correctly in each destination that is available | 4 and 9 |

---

## 9. Risks and open questions

### 9.1 Risks

| # | Risk | What to do |
|---|---|---|
| R1 | SQLite WAL on Windows with antivirus, indexing or a synced folder can lock or stall the file | Library on a local drive, exclude it from indexing, warn on a cloud or network folder. T1 tests it on the Yoga |
| R2 | The time origin `cp1` is wrong or changes. Every position depends on it | Origin id is stored with every value. A change is a migration. Fix the definition by measurement in T7 |
| R3 | Traktor facts are community-only: LEN unit, hot cue base, colours, the NML version Traktor 4.4.1 expects | T15 calibration first |
| R4 | rekordbox, VirtualDJ and other MP3 offsets are unverified | Profiles ship as `unverified` and apply no offset; the report says so; the offset tool (V2-082) is the user's fix. The test set grows with use |
| R5 | Serato tag writing into copies can corrupt a copy (base64 quirks, length rules, `Markers_` versus `Markers2` precedence) | Write both tags, read the copy back with our reader, verify; test with Mixxx's reader as a second opinion. Never on originals |
| R6 | Engine DJ 2.x layout is unknown | No export until one real drive has been inspected |
| R7 | Harvesta 1 stays in use at gigs while v2 is built, so the two libraries drift | Re-runnable migration (T13); the user chooses which is the gig library until v2 passes its gate |
| R8 | Hashing 100,000 files is slow on hard disks | Background, resumable, lowest priority; the library is usable at once on quick ids |
| R9 | A very large library or many sections make the database large | Blobs outside; section size limits; measure in T22 |
| R10 | The standard grows too fast and the record becomes a trap | Open-ended by design, but each new field needs a reader and a test; unknown parts are kept so nothing blocks |
| R11 | Chromaprint is LGPL-2.1: a licence to review before anything is public | Add to the to-remedy list (TECH-STRATEGY.md section 7). Private use now |
| R12 | An unreadable `%APPDATA%\Harvesta` that is redirected to a network profile (Roaming) | The v2 library goes in `%LOCALAPPDATA%` by default |
| R13 | The user edits a tag in Crate and later expects the file to show it | The "edited in Crate only" mark; the rule of never writing tags is already the user's |
| R14 | Smart playlists compiled to queries: a bug could expose a wrong result or an injection | Field names from a fixed list, values always bound, tests with hostile values |
| R15 | Trellis lanes depend on grid revisions; a re-analysis could break them | Re-analysis never replaces an edited or locked grid; grid change messages to the owner (3.7) |

### 9.2 Open questions for Dev

| # | Question |
|---|---|
| D-1 | Which SQLite binding, bundled or system, and is FTS5 with the trigram tokenizer available and fast enough on the Yoga |
| D-2 | Library service as a thread of the Combine Engine's process, or its own process from the start (affects the flag file versus messages) |
| D-3 | uid form: UUID version 7 or a 128-bit random plus time |
| D-4 | Payload readers per format: use the existing symphonia crate, or small readers of our own; and the exact MP3 payload range (is the Xing/Info frame inside or outside the hashed payload) |
| D-5 | The exact definition of `cp1` and how to measure it against Traktor's timeline (v1's `Timeline::Traktor` and `grid-sync-verify` already have most of the data) |
| D-6 | Section payload as JSON text or a binary form (CBOR); the standard says JSON for the file form, the database could store either |
| D-7 | Should `grid` anchors be rows when there are few, and a blob only above a limit |
| D-8 | Stem cache: leave v1 stems where they are (this spec's choice) or hard-link them into the library |
| D-9 | Per-song restore from a backup: in the first version or later |
| D-10 | Whether the Kit's library access is the same message API as T2 from the start, so the Kit does not have to be redone |
| D-11 | Does the fuzzy fingerprint need a decode of the whole file for a good time offset, or can the first 30 seconds do. Needs a test on real re-encodes |

### 9.3 Open questions for the user

| # | Question | The spec's default |
|---|---|---|
| Q1 | One library per laptop, or several (for example a gig library and a prep library)? | **Decided 15 Nov: one library per laptop** (user: "one set of audio files indexed under one library") |
| Q2 | The library's folder: `%LOCALAPPDATA%` (safe for the database) or beside the user's other data | **Current default, 29 Nov (Strategy, per the user's 27 Nov decision ROADMAP row 449): `C:\CrateLibrary`, one library per machine; the `Documents\Music\...` folder below is withdrawn.** History: **Decided 15 Nov (user): `Documents\Music\Crate Library\`**, the user's preference after the risks were shown. **Folder name corrected 27 Nov (user): `Documents\Music\CrateLibrary\`** (no space). **SUPERSEDED 27 Nov (user, the setup guide, V2-127):** the library location is now `C:\CrateLibrary`, or the internal non-cloud drive with the most room, chosen in the setup guide; any folder synced by OneDrive, Dropbox, Google Drive or iCloud (including a OneDrive-redirected Documents) is refused outright, not just warned about. **Guards rewritten 27 Nov (user, via Strategy) to match the 27 Nov decisions — does not narrow option B (V2-127):** (1) Crate may copy, move and clean up music anywhere on the device, but only through the setup guide and its clean-up flow — steps the user starts and confirms himself, never silent and never automatic; clean-up sends originals to the Recycle Bin, with a separate confirmation for USB, network and cloud locations; (2) if the chosen library folder is under OneDrive or another sync client, Crate warns once at first open, offers to mark it "always keep on this device", and never opens the database while a sync conflict copy exists; (3) the automatic backups also go to a local folder outside sync (`%LOCALAPPDATA%\Combine Pro\Backups\`); (4) outside the setup guide's own confirmed flows, the earlier promise still holds: nothing outside the chosen library folder is written, moved, renamed or deleted by Crate acting on its own. See V2-127 for the full setup/clean-up flow. |
| Q3 | A second backup location on another drive: yes or no, and where | Offered as a setting, off until chosen |
| Q4 | Should the gig copy be made automatically when the Package Manager's gig lock goes on, or only by a button | Automatic if the user agrees; otherwise a button |
| Q5 | Can the user do the Traktor calibration export (about 10 minutes in Traktor 4.4.1) before the importer is built | **Decided 15 Nov: needed before the export pack (slice S4), not before slice S1** (user took the recommendation) |
| Q6 | Should a Trellis move recorded live at a gig be kept in the library afterwards | Yes, through the session journal, with the conflict list |
| Q7 | Chromaprint is LGPL. Accept it for private use now and put it on the to-remedy list, or look for another fuzzy method first | Accept, and list it |
| Q8 | Identity by hash of the audio payload (fast, this spec) instead of "hash of the decoded audio" (IR-075's words) | **Decided 15 Nov: payload hash**, with `pcm_md5` and a decoded hash added later where needed (user took the recommendation) |
| Q9 | The built-in demo tracks of Harvesta 1: leave them behind | Leave them. Harvesta 2 makes its own |
| Q10 | When v1 and v2 both run for a while, which one is the gig library | v1 until v2 passes its gate; the re-runnable migration keeps v2 up to date |
| Q11 | If a file is replaced in place by a different file with the same name, ask every time or only when the audio hash differs | Ask only when the audio hash differs (a tag edit never asks) |
| Q12 | Edited tag values shown as "edited in Crate only": is that wording and behaviour what the user wants | **CLOSED 27 Nov (user):** yes — a small mark labelled "edited in Crate only" on the cell, with a one-click "revert to the file's value" (approved 27 Nov). As described in 3.3. |

## Measured: storage spike V2-C1 (14 Nov, DEV2, mini PC; Yoga run still to do)

Full results: [crate-storage-spike-results.md](crate-storage-spike-results.md). SQLite in WAL mode (rusqlite, bundled SQLite) met every target with 100,000 records: first page 2 ms; a page of 50 under 0.2 ms; search of 3+ characters p99 28 ms on dense synthetic text; one record 0.3 ms; import about 4,500 records a second; file 195 MB; killed writers always reopened clean in 9 to 37 ms. Decisions it settles for the build:
- Binding: rusqlite with its bundled SQLite (answers D-1); FTS5 trigram is fast enough for 3+ characters; 1-2 character search goes through a range on the NOCASE indexes, never LIKE '%x%'.
- Checkpoints inside the writer's own commits (wal_autocheckpoint 1000), never a separate checkpointer; journal_size_limit 64 MB.
- Writers commit in batches of about 50 records.
- Keyset paging for the track list, not OFFSET.
- Confirms section 1.4: no writes to the library in performance mode, the library thread above background jobs, no idle-priority writers (a pre-empted idle writer held a commit 3.6 s).
Still to measure: the same run on the Yoga (about 10 minutes, including an open straight after a restart) and a reader at normal priority.

## Measured: Harvesta 1 library reader V2-C2 (14 Nov, DEV2, mini PC)

Full results: [crate-v1-reader-results.md](crate-v1-reader-results.md). A stand-alone reader of a copied Harvesta 1 data folder, with a dry-run report, ran on the mini PC's real library (20 songs, 4 demos: all files present, no warnings, verdict safe to migrate) and on two synthetic folders that use every v1 record type and plant every fault; every planted fault was reported. Decisions taken by V2.0 REQ from its findings:
- Orphan caches (118 of 120 analysis files and 29 of 38 waveform stripes belong to no song) are counted in one report line and not imported.
- Songs analysed before the rc.41 cache have tempo and key but no saved automatic grid: their automatic grid is marked unknown and re-analysed in the background; the user's own grid is never copied into it.
- A hot cue in slot 8 or above is imported as a memory cue, as Harvesta 1 itself treats it, with a warning line.
- A library header newer than the reader knows is refused, not guessed.
- The reader seeks past ID3 tags of any size (tags with cover art exceed 256 KB).
- Large libraries show progress: probing file headers dominates the time (about 8 ms per file).
Still to do: T13 (the real migration and the no-loss proof), a larger real library (the Yoga's or the Carbon's, with the user's OK), AIFF and M4A sample rates, copying cover art.

## Built: schema 1 and the migration framework, C4 / T3 (14 Nov, DEV2; [crate-schema-t3-results.md](crate-schema-t3-results.md))

29 tables, the search index and 30 indexes; every table carries a revision and a modified time; numbered forward-only migrations with a verified backup first, a dry-run plan, transactional schema steps, resumable data steps, and a journal of every run. All 11 tests pass. Decisions taken by V2.0 REQ on its findings:
1. A data step that reads a column added by an earlier step is shown in the dry run as "counted when it runs". For a large library the dry run can instead run against a scratch copy; that is an option, not the default.
2. The row-count check skips the framework's own tables.
3. A resumed migration keeps its first backup as the safe copy. Accepted.
4. Read-only is enforced by SQLite itself, not only by the screen. Accepted.
5. No value checks on enumerations, so an older build can open a newer minor version of the standard. Accepted.

## Built: track identity, C5 / T4 (14 Nov, DEV2; [crate-identity-t4-results.md](crate-identity-t4-results.md))

Readers of the audio payload for MP3, FLAC, WAV, AIFF and M4A; the quick candidate id, the BLAKE3 audio hash and the MP3 class; a background hasher. All 10 tests pass: tag edits of every kind keep the identity, one changed audio byte changes it. A read-only run over 299 of the 714 songs in the mini PC's music copy (nothing written, size and time unchanged on all) measured about 10 ms per song to hash (about 7 minutes for 100,000 songs on an SSD) and found one real duplicate: two FLAC files differing only in tags got the same identity. Decisions taken by V2.0 REQ:
1. The library shows at once; identity fills in behind it (about 2.5 minutes of quick checks per 100,000 songs).
2. FLAC's built-in audio checksum is used for cross-format matching (Q8); only WAV needs a decoded checksum.
3. The journal fix for a line cut short by a crash is kept.
4. The spec reads "the mdat boxes" for M4A (files can hold more than one).
Still to do: the Yoga run with a cold disk after a restart, the relink steps 3 to 5, and a live folder watcher.

## Built: search grammar and nested smart playlists, C6 (14 Nov, DEV2; [crate-query-c6-results.md](crate-query-c6-results.md))

One parser for the search box, the browser and smart playlists (nested all/any/none up to 8 deep, chips, a canonical text that parses back to the same tree), compiled to one parameterised query. 69 fixed queries and 300 random nested trees return exactly the rows of an independent evaluator; injection attempts match nothing; every query under 5 ms at 20,000 songs; a 14-rule Harvesta 1 smart list maps (2 of v1's 31 fields have no library meaning and are reported). Decisions taken by V2.0 REQ:
1. A smart playlist's rule is stored as its canonical search text, not JSON (section 3.10 changes accordingly).
2. Missing values count as empty, so "-genre:house" keeps songs with no genre.
3. "bpm:124" means 124.00 to 124.99; the same for duration and loudness.
4. Harvesta 1's two session-only fields are reported on import, not mapped.
5. "Harmonic" uses the common Camelot rule, kept in one function so it can be widened.
6. A Unicode-aware lower-case function is registered on every connection, so field search and word search treat accented letters the same.
Still to do: live updating in the screen, "played in the last N gigs" (needs play history), the likely-duplicate field.

## Built: shared performance data and the cp1 measurement, C7 / T7 (15 Nov, DEV2; [crate-perfdata-c7-results.md](crate-perfdata-c7-results.md))

Cues, grids and origins on the C4 schema, raw copies kept, conversion between seven units with each app's rounding, eight per-app profiles as data files, and the core of the cue offset tool (V2-082: preview, apply, ±1 and ±10 ms, one offset for a whole import, undo). All 11 tests pass. The time origin was settled by measurement: 27 synthetic MP3s of every class at three sample rates, decoded by two independent decoders and located by cross-correlation. Decisions taken by V2.0 REQ:
1. **cp1** is the plain decode with Crate's own cut, trusting the LAME, Lavc or Lavf delay whatever the tag's checksum says (the rule ffmpeg uses). Exact on every fixture and independent of decoder version.
2. Section 7.3's per-class "counts the info frame" flag becomes a per-profile **timeline** (cp1, plain, all frames, gapless), with the per-class extra offset kept; the offset is per file (Traktor: +2257 frames for a 44.1 kHz LAME file, +1681 for MPEG 2, +1152 for an info frame without LAME, 0 with no info frame). A read-only census of the 213 Traktor test MP3s matches the measured 50.9 ms of grid-sync-verify.md.
3. "Edited since import" is derived (the value no longer equals what its origin converts to), so undoing an offset exports the original text again.
4. Loop ends get their own origin.
5. For the Harvesta 1 migration (C9): data from before Harvesta 1's Traktor timeline is on the gapless timeline, data after it (and anything imported from Traktor) on the all-frames timeline; two profiles.
6. Serato's starting offset and the rekordbox, VirtualDJ and Mixxx profiles stay unverified against cp1 until the MP3 test set is run through each app.
A fix to C5 came with it: the LAME checksum covers a different length for MPEG-2 and mono files, which had been wrongly classed. Open, on Packaging's OK: a header-only re-read of 4 "bad checksum" files in the music copy.

## Best-of-breed candidates from the Mixxx sweep (15 Nov)

Source: reference/parity/rea/mixxx-sweep-library-controllers.md. It was read only; nothing from Mixxx was built or run. Under the user's best-of-breed rule (specs/vendor-code-review.md), each candidate gets a bench-off or correctness test before it's chosen.

| Item | Candidates | Verdict | Estimate |
|---|---|---|---|
| Serato file tags (Markers_, Markers2, BeatGrid) | Mixxx's codec, with test fixtures for 4 containers; Overview and Autotags not covered | Port candidate, test on its fixtures and on the user's files (read only) | 5 to 6 d |
| rekordbox export.pdb and ANLZ | Mixxx's .ksy walk, rekordcrate | Bench-off. Watch Mixxx's mistyped red colour constant and the skipped grid when no .EXT file exists | 5 d (read) |
| rekordbox master.db | none found | Our own (stage 4, later stage 9) | open |
| Serato database V2 and crates | Mixxx's field list (.scrate not read) | Take the field list | small |
| Traktor NML | Harvesta (Mixxx has no cues, grid or loops) | Harvesta stays | none |
| Engine DJ export | Mixxx via libdjinterop | Candidate for export packs; needs a device to test | open |

The 14 format facts missing from this spec are listed in the sweep report. They include rekordbox paths, the DAT/EXT split, published rekordbox MP3 offsets, mp3guessenc cases A to D, and Serato GEOB and MP4 atom names. They are now folded in below, in "Format facts from the Mixxx sweep (15 Nov)".

Scripting (V2-087): Luau (K1) stays and Mixxx's JavaScript engine is rejected. Two additions:
- a "value changed" event for LEDs, which K1 lacks;
- Mixxx's Components design is worth copying.

## Format facts from the Mixxx sweep (15 Nov)

Source: [mixxx-sweep-library-controllers.md](../../parity/rea/mixxx-sweep-library-controllers.md), section 1.8, read-only pass over the Mixxx 2.7-alpha clone in `vendor-src\mixxx`. Every fact is restated here in our own words; nothing was run and no code was copied. Paths below are relative to the Mixxx clone. "Published" means a value Mixxx states for its own decoders. It is not checked against cp1 and keeps the profile status `published` (7.3), which is a step above `unverified` and a step below `measured`. The build plan that uses these facts is [crate-stage4-plan.md](crate-stage4-plan.md).

| # | Fact | Where it comes from in Mixxx | What it changes here |
|---|---|---|---|
| F1 | A Pioneer USB stick keeps its database at `PIONEER/rekordbox/export.pdb`, or at `.PIONEER/rekordbox/export.pdb` when the stick is formatted HFS+. The reader tries the first, then the second. | `src/library/rekordbox/rekordboxfeature.cpp` (path finder) | 7.5: the rekordbox USB reader looks in both places |
| F2 | Each track points to an analysis folder. When a `.EXT` file sits beside the `.DAT`, the `.DAT` is the one to trust for the beat grid (the older file keeps the correct grid) and the `.EXT` is the one for cues, because it adds colour and comment. With no `.EXT`, the `.DAT` gives both. A reader that takes the grid from `.EXT` can get it wrong. | `rekordboxfeature.cpp` (analysis reader and its source comment) | Reader rule for the rekordbox USB adapter; a test with a stick that has both files |
| F3 | rekordbox cue model: memory cues carry no slot number, loops share the cue list with them, and a hot cue's colour is a full RGB triple in the extended section while memory cues and loops use a palette id (1 to 8: pink, red, orange, yellow, green, aqua, blue, purple). Mixxx clamps cue and loop times to at least 1 ms; whether rekordbox does is untested. Mixxx's own red constant has seven hex digits, a probable typo, so the palette must come from measured rekordbox output, not from Mixxx's constants. | `rekordboxfeature.cpp`; `lib/rekordbox-metadata/rekordbox_anlz.ksy` | Adds to the 7.3 row for Pioneer USB: the palette is data in the profile, filled by measurement |
| F4 | Text fields inside PDB rows can hold stray NUL characters. They are removed when the text is read. | `rekordboxfeature.cpp` | Rule for the PDB reader: strip NULs, then trim |
| F5 | PDB numbers: tempo is stored times 100, ratings are 0 to 5, and the other track fields Mixxx uses are id, title, artist, album, genre and key ids, year, bit rate, duration, comment, track number, file path, analysis path and colour id. | `rekordboxfeature.cpp`; `lib/rekordbox-metadata/rekordbox_pdb.ksy` | Field map for the rekordbox USB adapter; BPM is divided by 100 on read |
| F6 | The PDB tables must be walked in an order where the lookup tables come first: keys, genres, artists, albums, then playlist entries, tracks, the playlist tree, and last history. Track rows hold ids into the first four. Mixxx does not read the history table because its rows did not look valid when tried. | `rekordboxfeature.cpp` (table walk and its history comment) | Order rule for the PDB reader. History rows are out of scope for the first reader |
| F7 | The rekordbox MP3 offsets are published, so the profile starts `published`, not `unverified`. Mixxx subtracts from the ANLZ millisecond times: with its MAD decoder, 26 ms for mp3guessenc cases A and D; with FFmpeg, 26 ms for case D; with CoreAudio, 12, 13, 26 and 50 ms for A, B, C and D; 48 ms for M4A on CoreAudio. They are relative to Mixxx's decoders, not to cp1. | `rekordboxfeature.cpp` (timing offset) | Replaces "rekordbox starts `unverified`" in 7.3 and R4. It still needs the MP3 test set before the adapter writes |
| F8 | mp3guessenc cases. A: no Xing, Info or VBRI frame. B: a tag frame whose encoder string is empty or "LAVC". C: a tag frame whose LAME tag fails its checksum. D: a verified LAME tag or a VBRI frame. Our classes a, b and c (3.3) are a different split, built on info-frame and LAME-tag presence. A mapping between the two is needed before any published offset above is applied to our classes. mp3guessenc itself is a separate library inside Mixxx with its own licence note in the sweep report. | `lib/mp3guessenc-0.27.4/tags.c`, `lib/mp3guessenc-0.27.4/mp3guessenc.c` | A mapping table, written once measured, goes in the MP3 profile (7.3) |
| F9 | Serato's MP3 start offset depends on the sample rate: about 26 ms at 44.1 kHz and 24 ms at 48 kHz with MAD or FFmpeg, "an estimate, tracks vary within about 1 ms", and no value at any other rate (Mixxx warns). With CoreAudio it uses 12, 40 or 60 ms by case (A, B, and C or D). | `src/track/serato/tags.cpp` (offset guess) | The Serato profile has no offset at other sample rates and says so in the report |
| F10 | Serato tag placement. In ID3v2 files each tag is a GEOB frame whose description is `Serato Markers_`, `Serato Markers2` or `Serato BeatGrid`. In MP4 files they are the free-form atoms `----:com.serato.dj:markers`, `:markersv2` and `:beatgrid`. FLAC and Ogg carry a base64 text variant in Xiph comments. `Markers2` holds typed entries (colour, cue, loop, BPM lock); entries it does not understand must be kept as raw bytes so a rewrite does not lose them. Where the two tags disagree, `Markers_` wins, and a cue present in `Markers2` but missing from `Markers_` is treated as deleted. `Markers_` always lists five cue slots. | `src/track/taglib/trackmetadata_id3v2.cpp`, `trackmetadata_mp4.cpp`, `trackmetadata_xiph.cpp`; `src/track/serato/markers2.cpp`, `markers.cpp`, `tags.cpp` | 7.3 and R5: names for the Serato adapter, and the unknown-entry rule. Mixxx does not touch the Overview, Autotags, Analysis or VidAssoc tags; they stay as bytes in our copy |
| F11 | Serato grid: a version word, then non-terminal markers (position as a 32-bit float in seconds, plus the number of beats to the next marker as an unsigned 32-bit integer) and one terminal marker (position and BPM, both float). The beat count on non-terminal markers is what carries tempo changes. | `src/track/serato/beatgrid.cpp` | Grid model for Serato in 7.3: anchors plus beats-to-next, plus the terminal BPM |
| F12 | Mixxx's Traktor import reads tags, rating, key, BPM and the playlist tree, but no cues, grids, loops, gain or lock. The 7.3 row for Mixxx that says it has no Traktor import is true for performance data and false for the library, and should read that way. Harvesta's own reader covers everything Mixxx reads and more, so it stays. | `src/library/traktor/traktorfeature.cpp` | Wording fix to 7.3; the Traktor reader needs no bench against Mixxx, only a field-for-field test (plan, slice 1) |
| F13 | Engine DJ is a writer in Mixxx, through an external library. It writes a normalised beat grid, 8 hot cues, 8 loops, a main cue, the key, a waveform and crates, and deliberately writes no loudness to avoid a hidden waveform. Engine DJ is missing from the 7.3 profile rows for Mixxx. The test needs a real device; the user will not buy one. | `src/library/export/engineprimeexportjob.cpp` | Stays "no export until one real drive has been inspected" (R6); the field list is a checklist for that day |
| F14 | Mixxx stores cue positions as engine samples counted over both channels, which matches the 7.3 row ("doubled for stereo"). The sweep report did not open the cue source file, so this is unchecked. | `src/track/cue.cpp` (not opened) | Keep the 7.3 row as is and mark it unchecked until someone opens the file |

Also taken from the sweep, for the Serato database reader (V2-019): the database is a flat run of fields, each a four-letter id, a 32-bit big-endian length and data, with text as UTF-16BE. A track record (`otrk`) holds the nested fields for file type, path, title, artist, album, genre, comment, grouping, label, year, length, bit rate, sample rate, BPM, key, grid-locked flag, missing flag, file time and date added. A crate lists its tracks as `ptrk` paths after a `vrsn` version field. Unknown ids are skipped. Smart crates (`.scrate`) are not read by Mixxx, so that part is ours to build (source: `src/library/serato/seratofeature.cpp`).

## Vinyl mode discs (user, 15 Nov, via V1+ requirements; HV-108)

The user, verbatim: "harvesta handles basic functions for attributing songs to discs, Crate has all the mature features for printing". Crate adds a disc record type. A disc points to one exact file, with artist and title as the fallback. Crate also gets the mature disc features: printing disc labels and covers, sets of discs from a playlist, and reprints. Harvesta 1.1 keeps only the basic link between a song and a disc.

## Decided: Serato tag reader, bench-off V2-C10 (16 Nov, DEV2)

Results: [v2-c10-results.md](v2-c10-results.md).
- **What was compared:** Mixxx's Markers_, Markers2 and BeatGrid readers, ported to Rust, against a clean-room reader. The clean-room reader was written without reading Mixxx's Serato code, using only format facts F10 and F11 and the fixture bytes.
- **Result:** both accept all 41 of Mixxx's fixtures. 37 are identical field by field; the other 4 differ only in how an unset position is shown. Speed is a tie (594 µs against 624 µs per track). Neither panics on 65,260 malformed inputs.
- **Decision under best of breed:** a tie goes to the in-house version, so the **clean-room reader is the S7 candidate**.
- **Still needed:**
  - a Serato-written file with real cues and loops (the user's copies have none; only 1 of 714 files has Serato tags);
  - AIFF;
  - a strictness rule for malformed tags (the two readers disagree on 19 %).
- **Not covered by either reader, kept as raw bytes:** Overview, Analysis, Autotags, Offsets_.

## Decided: rekordbox reader, bench-off V2-C11 (16 Nov, DEV2)

Results: [v2-c11-results.md](v2-c11-results.md).
- **What was compared:** Mixxx's .ksy-generated parsers against rekordcrate 0.3.0, on rekordcrate's real 3,886-track export.pdb and demo ANLZ files.
- **Result:**
  - Tracks, artists, albums, genres, keys and the playlist tree are identical.
  - **Playlist entries differ:** Mixxx's walk finds 7,440 and rekordcrate 6,637. The 803 extras are real, so rekordcrate drops rows.
  - ANLZ beat grids are identical.
  - Mixxx's parser is 16 to 290 times faster.
  - On damaged input rekordcrate never crashed; Mixxx's C++ crashed once.
- **Decision under best of breed:** the .ksy description wins on correctness. It becomes the basis of a clean-room Rust reader for slice S6, which also has to be hardened against damaged input.
- **Watch items, confirmed:** Mixxx's red constant has seven hex digits (0xF870900), so red becomes dark brown. A track with only a .DAT file (no .EXT) imports with no grid. Our reader must handle both correctly.
- **Still needed:** ANLZ files with real cues, colours and loops. The user's music has no rekordbox export, so a test export would come from a rekordbox research window on a laptop.
- **Addendum (16 Nov, DEV4's notes, through DEV2).** Two more defects in Mixxx's walk, which our clean-room reader must avoid:
  - the playlist tree uses sort_order as a dense index, so gaps drop playlists;
  - the page walk has no cycle check, so a damaged PDB could loop forever.

  The ANLZ cue-type value also differs: Mixxx's .ksy uses 1 = memory cue, rekordcrate uses Point = 0. It's untested, because no fixture has cues.

  The fixtures are Pioneer and Deep Symmetry demo data shipped inside rekordcrate.

## Measured: storage spike V2-C1 on the Yoga (16 Nov)

Results: [crate-storage-spike-results.md](crate-storage-spike-results.md), section 7.
- **All the section 1.2 targets are met on the minimum laptop.** Page p99 is 0.04 to 3.2 ms, FTS trigram (50 rows) p99 1.5 ms, open 2 ms, and there were 0 busy failures with one or two writers.
- **The writer is slower than on the mini PC.** Commit p95 is 85 ms and p99 96 to 120 ms, so the 25 ms batch target holds at the median only.
- **One reader search took 376 ms during a writer run.** That confirms "no library writes in performance mode", now Gig mode.
- **Still to do:** the open straight after a restart, because the Yoga hasn't been restarted.
