# Crate, stage 4: sliced build plan

Paper only. V2 planning, 15 Nov 2026. Written so the work can start the day Harvesta 2 goes on the bench (ROADMAP "Main chat and the bench gate"). No code was changed, no music file was opened, nothing was built or run to write it.

Inputs: [crate-record.md](crate-record.md) (sections 7 and 8, the C1 to C7 results, "Best-of-breed candidates" and "Format facts from the Mixxx sweep (15 Nov)"), ROADMAP stage 4 and its decisions register, BACKLOG-v2.md rows named in stage 4, [nml-import.md](../../parity/nml-import.md), [protocols-v2.md](protocols-v2.md) section 7 (P6), and the Mixxx sweep report. Task ids T1 to T24 are crate-record.md 8.1. Format fact ids F1 to F14 are in crate-record.md.

**Stage 4 gate (ROADMAP):** import, then export, then import again gives the same library; 100,000 tracks stay fast.

## 0. What is already true when stage 4 starts

Stage 3 is the starting point and its tasks are assumed passed at the gate: T1 spike, T3 schema and migration framework, T4 identity, T6 facts and FTS, T7 shared performance data with cp1, T8 sections, T9 backups, T12 and T13 Harvesta 1 migration. Built and measured so far (crate-record.md, "Built" sections): C1 storage spike, C2 Harvesta 1 reader, C4 schema, C5 identity, C6 search grammar and nested smart playlists, C7 performance data. C3 and C8 and C9 results are not in the file as sections; slice 0 checks that they are done.

Not yet built that stage 4 needs: the library service thread (T2) with the performance-mode signal, relink steps 3 to 5 and a live folder watcher (C5 "still to do"), the adapter framework (T14), every importer and exporter, the Crate window.

Rules that hold in every slice: music files are opened read-only through the one code path; exports go only into packs of copies; Crate is read-only while the gig app is performing; the gig app has priority; a backup comes before every import (D10); Dev proposes, the user's real library is only ever read as a copy.

## 1. Slices

Size: S is days, M is 1 to 2 weeks, L is several weeks (the planning guess; Dev sizes them). Order is the build order. A slice may start when its dependencies are done; slices with no arrow between them can run in parallel, two writers on different files.

### Slice 0. Check what stage 3 left open (S)

| | |
|---|---|
| Goal | Confirm the foundation under stage 4 before anything is built on it: T2's service thread and performance-mode signal exist, the Yoga run of the storage spike and the cold-disk identity run are done, C3, C8 and C9 results are filed. |
| V2 rows | V2-017, V2-021 (verification only) |
| Done looks like | A short checklist in the results folder, every line ticked with a result file; the 100,000-song synthetic library (T22) opens on the Yoga with the C1 targets met; a kill test of the library service leaves a library that opens. |
| Dependencies | Stage 3 gate |
| Risks | The Yoga numbers differ from the mini PC's (R1: antivirus, indexing). If T2 is not built, slice 1 builds it first and grows by about a week. |

### Slice 1. The usable vertical slice: open, import Traktor, browse, search (L)

| | |
|---|---|
| Goal | The user opens Crate, creates or opens a library, brings in their Traktor collection, sees every song in a fast table and finds songs with the search box. Read-only on Traktor. No editing yet. |
| Contents | Crate window shell on the shared library (Tracks shelf, wide column table, keyset paging, column choice, sort); library create, open and switch (Q1, Q2); adapter framework with staging, matching on the song's identity (T14); Traktor reader on a streaming XML parser (T16 import side, crate-record.md 7.4) with the raw entry kept per song; the backup before import (T9, D10) and the dry-run report; import progress; the search box wired to the C6 grammar with chips and the canonical text; path mapping ("Traktor's `E:\Music` is my `D:\Music`"); the T22 harness running nightly. |
| V2 rows | V2-001 (first form), V2-074 (Tracks shelf), V2-010 (screen for the C6 grammar), V2-019 (Traktor NML), V2-075 (import side, Traktor first) |
| Done looks like | (1) Import of the user's real collection copy (267 songs, 3.11.1) and of a 100,000-entry synthetic NML: no entry lost, `collection::tests::nml_*` field for field equal to the Crate result, every Traktor field of 7.4 present, raw attributes kept. (2) The Traktor reader reads every field Mixxx's reader reads, identically (F12). (3) Crate shows the first page in under 50 ms and a search of 3 or more characters in under 100 ms at 100,000 songs on the Yoga. (4) Originals check: size, modified time and `audio_hash` of every music file unchanged. (5) Fuzzed NML copies (truncated, deep nesting, huge) produce a report, never a panic. |
| Dependencies | Slice 0; T2, T3, T4, T6, T7, T9 (all stage 3); Q1, Q2 answered; Q5 for fidelity (see section 3). |
| Bench-off | **Traktor NML reader: ours stays** (best-of-breed rule, F12). Not a bench against Mixxx, which reads a strict subset. A correctness test only: the new streaming reader against v1's `parse_nml_collection` on the 267-song file, 100 percent of fields equal, plus a speed and memory check on a 300 MB synthetic file. Ties and wins go to ours. |
| Risks | Traktor facts are community-only until the calibration export exists (R3: the `LEN` unit, slot base, colours); mitigate by importing with those fields marked `unverified` and keeping raw text. The streaming parser must match v1's path and `/:` handling exactly. Slow table scrolling at 100,000 songs on the Yoga's integrated GPU; measure early. Q1 and Q2 change the open dialog if answered late. |

### Slice 2. Edit, playlists, smart playlists, MyTag (M)

| | |
|---|---|
| Goal | Curate the library: tag edits that never touch the file, playlists with folders, nested smart playlists, MyTag groups. |
| Contents | Inline tag, rating and colour edit with the "edited in Crate only" mark (3.3); playlist and folder tree with drag and drop; smart playlist editor on the C6 grammar; MyTag groups with the filter panel; Traktor playlists and smartlist nodes imported into the tree (smart ones as a static list plus the kept expression); live update of the table when another window writes (data_version). |
| V2 rows | V2-001, V2-011, V2-012, V2-010 (harmonic and pitch-window filters on screen) |
| Done looks like | Smart playlists of 4 nested levels refresh within one second of an edit at 20,000 songs; a tag edit leaves the file bytes unchanged and survives a restart, backup and restore; the Traktor playlist tree imports with folders; MyTag filter follows a value typed in; cycle check refuses a smart playlist that contains itself. |
| Dependencies | Slice 1, T6, T10; Q12 answered (CLOSED 27 Nov). |
| Risks | Injection through smart-playlist text (R14: C6 already tests it, repeat on the screen path). |

### Slice 3. Missing files, relink, inbox for new arrivals (M)

| | |
|---|---|
| Goal | A moved, renamed or re-encoded file is found again with its cues kept; new files in watched folders land in an inbox, not in the library by themselves. |
| Contents | T5: relink steps 1 to 5 of 2.4, bulk re-point, folder re-point, ambiguity list, reversible hide, purge that removes only the record, start-up notice when many files are missing; the live folder watcher; the inbox of new arrivals (rows to accept or ignore); V2-058 step 1 (the inbox accepts what SoulseekQt downloaded, by watching its folder; no Soulseek protocol code). |
| V2 rows | V2-015, V2-058 (step 1), V2-017 (relink part) |
| Done looks like | The relink test of 8.3: move 1,000 files, rename 1,000, re-encode 100, copy 100 to a second folder; each found by the right step, ambiguous ones listed, nothing taken silently; a file changed in place asks only when the audio hash differs (Q11); the originals check passes. |
| Dependencies | Slice 1, T4, T5; Q11; Q7 for step 4 only (fuzzy fingerprint), which can ship disabled. |
| Risks | The fuzzy fingerprint licence (Q7, R11) and its cost on 100,000 files (D-11); ship steps 1 to 3 and 5 first, step 4 behind a switch. A re-encode at another sample rate must convert through seconds. A false match silently moving cues is the worst outcome, so step 4 always asks. |

### Slice 4. Traktor export pack and the first round trip (M)

| | |
|---|---|
| Goal | Leave with the library: a Traktor pack of copies, and the stage 4 round-trip test passes for Traktor. |
| Contents | T17 export engine and the Traktor writer (7.4 export side) with report and read-back verify; T18 MP3 profile system and the MP3 test set; T23 file form (`.cprec`, `.cplist`, `.cplib`) with the published JSON schema; the offset tool wired to an import (V2-082 core exists from C7); pack folders, `REPORT.txt`, the "how to use" text. |
| V2 rows | V2-075 (export side), V2-077, V2-019, V2-082 |
| Done looks like | Round trip per 8.3: import the fixture, export a pack, import the pack: per song the same identity, tags, cues (kind, slot, name, position within the profile rounding), grid, playlists, ratings and play counts, with differences only those the report listed. Traktor golden fixture diffed attribute by attribute. A value imported from Traktor and exported unedited is identical to the source text. The 25-song pack opens correctly in Traktor 4.4.1. |
| Dependencies | Slice 1 (and slice 2 for playlists), T9, T17, T18, T23; Q5 (the calibration export) is required here, not optional. |
| Risks | The NML version Traktor 4.4.1 expects and the colour field are unknown until the calibration fixture exists (R3). MP3 offsets for apps other than Traktor are unverified (R4). Copies must be real copies, never links (a tag written to one would reach the original). |

### Slice 5. rekordbox XML and the playlist-file family (M)

| | |
|---|---|
| Goal | Second and third formats through the adapter framework, and a proof the framework holds: rekordbox XML both ways, M3U, M3U8, PLS, TXT and CSV both ways. |
| V2 rows | V2-075, V2-019 |
| Contents | rekordbox XML adapter per 7.3 (seconds, float, Num 0 up, `TEMPO` list, memory cue is Num -1); the playlist-file adapters; per-app profile files as data. |
| Done looks like | Round trip per adapter (8.3). A rekordbox XML export by the user's own rekordbox (competitor-app rules: a research window, a test folder, the user deletes the app after) is read, then written, then compared. |
| Dependencies | Slice 4's framework; a rekordbox window scheduled through V2.0 REQ. |
| Risks | The user has no Pioneer equipment, so a hardware check is not possible; only the file round trip and rekordbox's own import are available. rekordbox offsets stay `published` until measured (F7). |

### Slice 6. rekordbox USB: export.pdb and ANLZ (L, bench first)

| | |
|---|---|
| Goal | Read a rekordbox USB export (tracks, keys, genres, artists, albums, playlist tree and entries, beat grids, memory and hot cues, loops, colours and comments). Read only; writing is V2-069 at stage 9. |
| V2 rows | V2-019, V2-075 |
| **Bench-off** | **rekordbox PDB and ANLZ: Mixxx's `.ksy` walk against rekordcrate** (and ours written from the `.ksy`, the third candidate). Mixxx's `.ksy` files are the format map in any case. Test set: real exports from a rekordbox test window (a 25-song and a 3,000-song folder, playlists three deep, a truncated copy, a zero-byte page), ANLZ for 200 songs including 30 MP3s of each timing class, 20 fuzzed copies. Metric: exact match of track id, path, title, artist, album, genre, key text, BPM times 100, duration, rating, comment, and playlist membership and order against the XML export of the same tracks; ANLZ positions median error under 1 ms and no cue more than 2 ms off after the MP3 offset; zero panics or hangs on fuzzed files; speed within 2 times is a tie and a tie goes to ours. Mixxx defects to test for: the mistyped red constant and the grid skipped when no `.EXT` exists (F2, F3). |
| Done looks like | The bench result filed, a winner chosen by measurement, then the reader built to the pass margins above, with F1 to F6 as its rules. |
| Dependencies | Slice 5 (adapter framework proven); a rekordbox test window; REA allowed on rekordbox for V2.0 questions only; the send-back ledger row for any vendor-derived piece (vendor-code-review.md). |
| Risks | No real USB stick is known to exist, so the test set depends on one rekordbox window. rekordcrate 0.3.0 does not read newer encrypted exports or the desktop `master.db`, which stays untouched (use XML). The size estimate is 5 days if Mixxx's walk wins, more if ours is written. |

### Slice 7. Serato: database, crates and file tags (L, bench first)

| | |
|---|---|
| Goal | Read a Serato library (database V2, crates, smart crates) and the three file tags; later, write the tags into export-pack copies only (stage 9). |
| V2 rows | V2-019, V2-075 |
| **Bench-off** | **Serato tag codec: Mixxx's codec against ours** (and any second open reader found). Test set: Mixxx's fixtures for four containers (mp3, mp4, flac, ogg), plus 40 tracks tagged by the user's own Serato test window (mp3, m4a, flac) and a hand-corrupted copy of each. Metrics: (a) read: every cue (index, position, colour, name), loop, track colour, BPM lock and grid marker equals Serato's screen values; (b) round trip: parse then dump gives identical bytes for untouched files; (c) write into a copy, read back by our reader, and open it in Serato: same cue count and positions within 1 ms and no corrupt-file warning. Pass: 100 percent on (a) and (b), (c) as stated, no panic on corrupted copies. Mixxx writes into original files, so only its codec, never its write path, is a candidate (hard rule 3). |
| Contents | Serato database field list as in the sweep (the container is trivial); crates and smart crates (`.scrate` is ours: Mixxx does not read it); the three tags with the unknown-entry passthrough; `Markers_` over `Markers2` (F10, F11); sample-rate-specific offsets (F9). |
| Done looks like | Bench filed; reader passes (a) and (b) on the fixtures and the user's test-window tracks; the database reader matches all 20 fields and survives a truncated file. |
| Dependencies | Slice 5; a Serato test window; the send-back ledger row. |
| Risks | R5: base64 and length quirks, `Markers_` precedence, the Serato-only tags (Overview, Autotags) must be preserved as bytes. Offsets other than 44.1 and 48 kHz do not exist. |

### Slice 8. Gig library copy and performance mode (M)

| | |
|---|---|
| Goal | The gig app gets a frozen read-only copy of the library, writes only a session journal, and Crate folds it in afterwards with a conflict list. |
| V2 rows | V2-085, V2-021 (backup of the gig copy), IR-052 |
| Contents | T19: the copy by SQLite's backup function, `session.db`, folding in, conflict list; Crate refuses every write while the performance flag is on; the gig lock hook (Q4). |
| Done looks like | The "performance mode" and "gig priority" tests of 8.3: with the flag set every Crate write is refused and Harvesta writes only `session.db`; folding in twice adds nothing twice; a gig-role write waits at most 50 ms at the 99th percentile during a large import and the audio thread makes zero database calls. |
| Dependencies | Slice 1, T2, T9; Q4 (when the copy is made) and Q6 (are Trellis moves recorded live kept); Q10 for what the gig library is until v2 passes. |
| Risks | The gig app's own safety: a bug here is a gig-night bug. No idle-priority writers (C1 found one held a commit 3.6 s). |

### Slice 9. Prep tools: mix points, copy cues, the research items (M)

| | |
|---|---|
| Goal | The smaller stage 4 items that sit on the finished library. |
| V2 rows | V2-033 (mix-in and mix-out points and countdown), V2-036 (grid research only), V2-037 (step 0, the tempo-stability scan), V2-086 (copy cues between songs; spec T20) |
| Done looks like | Four markers per track stored as shared data and shown in Crate; the research notes filed, with the scan run on the user's copy and reporting how many songs need beat normalisation; copy cues between two encodes of one song lands within 5 ms on a test pair (the fuzzy part waits for Q7). |
| Dependencies | Slice 2; T7, T20; Q7 for the fuzzy fingerprint. |
| Risks | Scope creep: V2-036 and V2-037 are research and a scan here, not the editor or the renderer (stage 6 and later). |

### Slice 10. The stage 4 gate (S)

| | |
|---|---|
| Goal | Prove the gate, once, on the Yoga. |
| Done looks like | (1) Import, export, import again is the same library for each adapter that is built; (2) 100,000 songs on the Yoga meet every target of 1.2 (first page, paging, search, one record, import rate); (3) a night-long soak with kills at random points leaves a library that opens and passes the integrity check; (4) the originals check across everything stage 4 did; (5) the open adapters (Engine DJ, the desktop rekordbox database) are written down as not done. |
| Dependencies | Slices 1 to 9 as far as they exist. A slice not finished is named as not done, not hidden. |
| Risks | The Yoga's thermal limit during the soak; run in DJ power mode as stage rules require. |

### Slice 1a. Setup guide and curated-library migration (L)

| | |
|---|---|
| Goal | First run: scan the drives, report what's found, pick the library location, pick a folder template, dry-run and copy-and-verify in the background, offer updated Traktor/rekordbox collection files, then an explicitly confirmed clean-up of the originals (option B — Crate takes control of the device's audio and folders once installed). |
| Contents | The 8-step wizard (crate-window-brief.md section 8.1): quick-scan of known places plus manual add/deep-scan; read-only stats report with dedup folded in (fingerprint-based, best copy kept, merge playlists/cues/history onto it, Recycle Bin with Undo and a Review step showing which copy is healthy — never automatic, always ask-first); library-location picker (`C:\CrateLibrary` default, cloud-synced paths refused outright — supersedes crate-record.md Q2's `Documents\Music\CrateLibrary`); folder-template picker (Artist-then-file default) with a live preview; the from/to plan table and totals; background copy-and-verify pausing for Harvesta/unplugged drives; the Traktor/rekordbox updated-collection-file writers; the clean-up step (ticked by default, skippable, extra confirmation for USB/network/cloud). Self-update and "Harvesta is playing" back-seat behaviour (crate-window-brief.md, still to work out in detail) also lands here, since the setup guide is the first place that behaviour is visible. |
| V2 rows | V2-127, V2-016 (dedup), V2-075 (collection files), V2-021 (backup) |
| Done looks like | The wizard runs end to end on a seeded multi-source test fixture (several drives, a duplicate pair, a cloud-marked path, poor-tag files) and produces the library, report and plan exactly as crate-window-brief.md section 8.1 describes; a kill mid-copy resumes cleanly; the clean-up step only acts on what was explicitly confirmed. |
| Dependencies | Slice 1 (adapter framework, Traktor reader, backup-before-import); V2-016's dedup rule un-parked. Can start once slice 1's import plumbing exists; does not block slice 1 itself. |
| Risks | Option B's "Crate takes control of the folders" needs reconciling against crate-record.md Q2's narrower guard ("only that subfolder is ever written; songs anywhere in Music are never written, moved, renamed or deleted") — see section 4, question 1, below. Dedup's merge-onto-the-kept-copy has no existing operation in crate-record.md's identity/relink model (section 2); it is new, not a variant of relink. |

### Slice 2a. Editor modes: Track info, Format, Edit audio, Spectral (M-L)

| | |
|---|---|
| Goal | The floating grid/cue editor's full tab and mode set, beyond slice 2's plain tag/playlist editing: Track info (all fields, image, online lookup), Cue points' per-app limit warning, Format conversion, and the dedicated Edit audio mode with Spectral as a view switch. |
| Contents | Track info tab (crate-window-brief.md, full field list, image add/remove/drag-drop, "edited in Crate only" marking, separate explicit file-tag-write button, "Look up online" strip against Discogs/Beatport/MusicBrainz with per-field accept and "Accept all empty fields", V2-120); Cue points tab's cue-limit warning (Traktor/Serato/Engine 8 hot cues, crate-record.md 7.3), loop-in-a-hot-cue-slot note, sort-by-time (V2-134), and the new "loop, starts on arrival" cue type (V2-141, Crate side only — Harvesta's playback behaviour is V1+ REQ's); Format tab as preset cards (Club/CDJ, Compact, Archive, Apple, Custom) doing in-house conversion with tag/cue/grid carry-over and MP3-delay correction (V2-074 item 9); the "Edit audio" mode (full-window switch, icon toolbar, grouped effects panel, selection bar, history list, Spectral as a view switch, Save/Discard/Back-to-grid-and-cues on exit, V2-074 item 11). |
| V2 rows | V2-074, V2-077, V2-120 |
| Done looks like | Each tab/mode is reachable and does what section 8 of the brief describes on a seeded multi-field test fixture; a Format conversion round-trips tags/cues/grid onto the converted file with corrected MP3 cue times; Edit audio's Save/Discard/Back-to-grid-and-cues all leave the record and the music file in the state the brief describes. |
| Dependencies | Slice 2 (the editor shell and "edited in Crate only" marking already exist there); V2-120's online lookup design; the stem editing tools (14 tools, three waves) are a separate slice (2b) since they depend on stems existing at all. |
| Risks | Online lookup needs each source's API terms/rate limits settled (V2-120's own open items) before it can be built, not just designed. |

### Slice 2b. Stem editing tools and storage governance (L, after stems exist)

| | |
|---|---|
| Goal | The 14 accepted stem editing tools in their three waves, plus the storage-limit/unused-finder/move tooling that keeps stems from filling the drive. |
| Contents | Stems tab layout (channel strips, M/S, HP/LP/Gate/Level, "Applies to" merged into Clean up, subtext separation details); wave 1 (per-stem filter/EQ, gate, mute/cut, bleed meter, A/B+sum check, versions); wave 2 (de-bleed, re-separate, vocal pitch/key with formants, tune-to-key, de-reverb/de-noise) and wave 3 (spectral paint-out, move-between-stems, finer split) behind heavy-jobs-off-by-default; the never-automatic rule (right-click/multi-select only); the storage-limit setting (example 60 GB, 80% warning, stop at the limit or 20 GB free on `C:`), an unused-stems finder, and a move-to-another-drive tool. |
| V2 rows | V2-074 |
| Done looks like | Each wave-1 tool works on a stem copy, never the music file; wave 2/3 tools are gated behind the heavy-jobs warning; the storage limit fires its warning and stop exactly at the configured thresholds on a seeded near-full test volume; the unused-stems finder and move tool both leave the record's stem reference correct afterward. |
| Dependencies | Stem separation itself (crate-record.md's stems analysis kind, already in 3.4); slice 2a's Edit audio mode for the tool chrome. |
| Risks | Wave 2/3's heavier tools (re-separation, de-noise) need their own engine choice benched (Photon vs. HT-Demucs, per [[stems-photon-two-engines]]) before sizing is real. |

### Slice 11. Preferences (M)

| | |
|---|---|
| Goal | The Preferences screen in full: Harvesta/one-library section, Other devices, Audio editor, Library, Pre-listen audio, Soulseek account. |
| Contents | As crate-window-brief.md section 8.2: the one-library statement and Open Harvesta/Open Crate buttons; the "while Harvesta is playing" checklist; the Other-devices list and Synced-playlists list (V2-125, look-and-copy only plus the separate sync mechanism); the external-editor preset list and after-editing choice (V2-074); the Library summary and its two action buttons; Pre-listen audio (output device, volume, test sound, kept separate from Harvesta's outputs, blocked outright during gig lock); the Soulseek account page (sign in once, Windows-kept password, Inbox-only downloads, nothing shared back by default, paused while Harvesta plays, V2-058). |
| V2 rows | V2-125, V2-074, V2-058, V2-126 |
| Done looks like | Each section matches crate-window-brief.md section 8.2 exactly; a change in one section (for example the pre-listen device) never touches Harvesta's own output routing, confirmed by a routing-isolation test. |
| Dependencies | Slice 1a (library/setup state to show); V2-125's multi-device stage 1 (to show real devices, not placeholders). |
| Risks | "Back seat while Harvesta plays," beyond pausing background jobs, is still to be worked out with the user (noted at V2-127) — Preferences' checklist may need another row once that's settled. |

### Slice 12. Get music (M-L)

| | |
|---|---|
| Goal | Search Soulseek, Want list, Wanted register and the Streaming placeholder, as one tabbed screen. |
| Contents | As crate-window-brief.md section 8.3: the Search Soulseek tab (this is V2-058 step 2, the search panel over a Soulseek client — still a candidate, not chosen, per V2-058's own status) with filters, a results table and a quality-check column; Want list (import from pasted text/CSV/Discogs-Beatport export/another DJ's tracklist, per-row state, "Search all missing"); Wanted register (guest requests and gig-noted missing songs, V2-117); Streaming service cards, all "Connect (later)" placeholders (V2-118, not now). |
| V2 rows | V2-058 (step 2, still candidate), V2-117, V2-118 (placeholder only) |
| Done looks like | Want list and Wanted register work against V2-058's step-1 inbox alone (no Soulseek client needed yet); the Search Soulseek tab is held back if V2-058 step 2 is not chosen by the time this slice starts — the tab shows a "not yet available" state rather than blocking the rest of the screen. |
| Dependencies | Slice 3 (the inbox); V2-058 step 2's own chosen/candidate decision, still open. |
| Risks | This slice should not force V2-058 step 2 to be chosen just to ship the rest of the screen — Done-looks-like above is written to avoid that. |

### Slice 13. Gig preparation (L)

| | |
|---|---|
| Goal | The full gig-plan screen: event timeline, per-slot cards with "Fill from rules," the Gig check panel and the Gig library copy panel. |
| Contents | As crate-window-brief.md section 8.4: event start/end and time slots with planned moments/genres/energy/BPM target; the whole-event timeline (bands, moment markers, dashed energy line); per-slot track lists, collapsible, with "Fill from rules" (slot-prefilled rules on V2-011's smart-playlist engine, match count, key/BPM-flow picks, Fill-and-freeze, +From-rules); the Gig check panel (slot-fill, genre fit, BPM jumps at moments, missing files, no-track-twice); the Gig library copy panel (network-first transfer, USB fallback, carries every track list). |
| V2 rows | V2-116, V2-078 (gig-check variant), V2-085, V2-011 |
| Done looks like | A seeded multi-slot gig fixture renders the timeline and per-slot cards correctly; "Fill from rules" produces a match count and a filled list matching V2-011's own smart-playlist engine's output for the same rule set; the gig check flags a seeded short slot, a seeded missing file and a seeded BPM jump; "Make gig copy" produces a copy carrying every slot's lists. |
| Dependencies | Slice 2 (smart playlists, V2-011); slice 1a (the library to copy from); V2-085's network-first transfer method. |
| Risks | The timeline's moment markers and energy line are new rendering, not reused from elsewhere — sizing is a planning guess until a prototype exists. |

### Slice 14. Export (M)

| | |
|---|---|
| Goal | The single-screen export flow: target, scope, how, and a pre-export report. |
| Contents | As crate-window-brief.md section 8.5: target cards (Traktor, rekordbox, Serato, Engine DJ, CDJ USB, Folder+M3U — reusing slices 4-7's adapters); the what-to-export checklist; copy-files-in vs. point-at-files-in-place, convert-unsupported-formats (reusing the Format tab's preset cards), cues/loops/grids/colours/ratings inclusion, MP3 cue-time correction, include-stems, destination picker; the pre-export report (ready-as-is, conversion notes, over-the-target's-hot-cue-limit notes, a missing file flagged and skipped); the summary rail and "Save as a preset." |
| V2 rows | V2-075, V2-077, V2-074 (format presets reused) |
| Done looks like | Exporting the same seeded playlist to each of the six targets produces a pack matching that target's own round-trip test in slices 4-7; the pre-export report's counts match what the export itself actually does (no silent extra conversions or skips). |
| Dependencies | Slices 4-7 (each target's adapter must exist before its card here does anything); slice 2a's Format presets. |
| Risks | This screen is a front end on slices 4-7's adapters, not a new adapter — if a target's adapter isn't built yet, its card here should say so rather than silently failing. |

### Slice 15. Organise (L)

| | |
|---|---|
| Goal | The four-pane Organise screen: smart playlist editor, MyTag, Related tracks, Palettes/"To play" — kept as its own screen, not folded into the main window (confirmed 27 Nov). |
| Contents | As crate-window-brief.md section 8.6: the smart playlist editor (AND rules plus a nested "Any of" OR-group, live C6-grammar preview, Update-live, Save) reusing slice 2's smart-playlist engine; MyTag grouped chips (tap to tag, Alt-click to filter, +Tag group); Related tracks (BPM/key header, why-filters — Mixes well, Same key, Sounds like, Played together — each result's reason spelled out, pre-listen, "To play"); Palettes (colour-coded digging buckets) and a reorderable "To play" queue shared with Harvesta. |
| V2 rows | V2-011, V2-012, V2-013 (Related Tracks' ranked-condition model) |
| Done looks like | The smart playlist editor's live count matches slice 2's engine exactly; MyTag tagging/filtering round-trips through the same groups shown in the main table's MyTag filter panel (slice 2); Related tracks' reasons are computed, not placeholder text, against a seeded library; "To play" is genuinely shared state with Harvesta, not a Crate-only copy. |
| Dependencies | Slice 2 (smart playlists, MyTag); V2-013 (Related Tracks' own condition-builder design, chosen but not yet built). |
| Risks | "To play" being "shared with Harvesta" needs the same one-library reconciliation as V2-126 generally — if Harvesta and Crate don't yet share process/IPC for this, "shared" may mean "same table, each app polls it" rather than live-pushed, which changes the done-looks-like test. |

### Slice 16. Recordings and Sounds shelves (M)

| | |
|---|---|
| Goal | The shelf-switcher view for Recordings (mixes, sessions) and Sounds (samples, loops, one-shots, stems saved, bounces), per crate-record.md 3.10, now mocked in full. |
| Contents | As crate-window-brief.md section 8.7: Recordings list (name/date-venue, length, track count, waveform thumbnail, size) with a tracklist detail rail and actions (Open in editor, Save .cue sheet, Export as MP3, Make a playlist from it); Sounds grid with a kind filter and per-card waveform/meta; the worked example that a Harvesta mix recording lands straight in `C:\CrateLibrary\Recordings\` and shows here with no import step (V2-126). |
| V2 rows | V2-074, V2-126 |
| Done looks like | A Harvesta-recorded mix (seeded or real, on a test device) appears in the Recordings shelf without any Crate-side import action; the tracklist detail rail matches the recording's actual played history; Sounds' drag-to-Remix-Deck/Forage note is validated against whatever those targets currently accept (or flagged as not yet built if they don't). |
| Dependencies | V2-126's shared-library reconciliation (the mix recording has to land in the shared library's folder structure, which depends on that reconciliation being real, not just a worked example). |
| Risks | This slice's "done" depends on V2-126 being built, which this plan has not yet sized — see section 4, question 2. |

### Order at a glance

```
S0 -> S1 -> S2 ----------------------+
        |    \-> S2a -> S2b          |
        |\-> S3 ---------------------+
        |\-> S4 (needs Q5) -> S5 -> S6 (bench) ---+
        |                      \-> S7 (bench) ---+--> S10
        \-> S8 (needs T19 pieces) ---------------+
        S1 -> S1a -> S11 -------------------------+
        S2 -> S9 --------------------------------+
        S1a -> S12 (needs V2-058 step 2 decision) +
        S2 -> S1a -> S13 -------------------------+
        S4+S5+S6+S7 -> S2a -> S14 -----------------+
        S2 -> S15 --------------------------------+
        S1a -> S16 (needs V2-126) -----------------+
```

Slices 6 and 7 can run in parallel with each other and with 3 and 8 because they touch separate adapter files. The critical path is still S0, S1, S4, S5, S10; the 27-Nov screens (1a, 2a, 2b, 11-16) extend the plan but none of them sit on that critical path except where noted above (14 needs 4-7's adapters; 16 needs V2-126).

## 2. Bench-offs required by best of breed

Rule (vendor-code-review.md, decisions register 15 Nov): the best measured result wins, a tie goes to in-house, and slow ports go on the pipeline. Licensing is handled by the user and counsel; this plan makes no licence recommendation. Every vendor-derived piece still gets a send-back ledger row naming its agreement, or "unclear".

| Bench | Slice | Candidates | Test and pass margin | Likely result and notes |
|---|---|---|---|---|
| Traktor NML reader | 1 | Ours (v1, then the streaming version) against Mixxx's field list | Field-for-field equal on the 267-song file, 100 percent; no panic on fuzzed copies | Ours stays. Mixxx reads a strict subset (F12) |
| rekordbox PDB and ANLZ | 6 | Mixxx's `.ksy` walk, rekordcrate 0.3.0, ours written from the `.ksy` | As in slice 6: 100 percent on clean files, median ANLZ error under 1 ms, no panics on fuzz; ties go to ours | Undecided. The `.ksy` is the format map either way; test Mixxx's colour constant and skipped grid |
| Serato tag codec | 7 | Mixxx's codec (fixtures for 4 containers), ours | As in slice 7: 100 percent on read and byte-identical round trip; written copies open in Serato | Mixxx is the only complete open reader and writer found; bench to confirm. Only the codec, never the write-into-originals path |
| Serato database and crates | 7 | Mixxx's field list, ours | 100 percent of the 20 fields, no panic on a truncated file | Take the field list; ours adds `.scrate` |
| Engine DJ export | later | Mixxx through an external library | A real device is needed; the user will not buy one | Not in stage 4 |

## 3. Open questions for the user

These are crate-record.md section 9.3 Q1 to Q12. Per the 15 Nov rule they go to V2.0 REQ, which asks the user once and sends each answer back in the user's words. "Blocks" is the first slice that cannot be finished without the answer.

| Q | Question in short | Blocks | Recommendation |
|---|---|---|---|
| Q1 | One library per laptop, or several (gig and prep)? | **ANSWERED, 15 Nov** (ROADMAP decisions register): user, verbatim: "The crate should be handling one library per laptop... one set of audio files indexed under one library." Also ARCHITECTURE-platform.md 7.1. | — |
| Q2 | Where the library lives: `%LOCALAPPDATA%` or beside the user's other data | **CLOSED, 15 Nov, folder name corrected 27 Nov** (same register row, then user 27 Nov): `Documents\Music\CrateLibrary` (no space), after the OneDrive-sync and no-write-to-music-folder conflicts were shown. ARCHITECTURE-platform.md 7.1. | — |
| Q3 | A second backup place on another drive | None hard; the setting appears in slice 1 and is needed by slice 10's soak | Offer it, off until chosen |
| Q4 | Gig copy made automatically when the gig lock goes on, or only by a button | Slice 8 | Automatic, plus the button, with an obvious "copy is current" mark |
| Q5 | Can the user do the Traktor calibration export (about 10 minutes in Traktor 4.4.1)? | **ANSWERED, 15 Nov** (same register row): "I'll take your recommendation too." Needed before slice 4 (export), not before slice 1. | — |
| Q6 | Is a Trellis move recorded live at a gig kept afterwards | Slice 8 | Yes, through the session journal, with the conflict list |
| Q7 | Chromaprint is LGPL: accept for private use and list it, or find another fuzzy method | Slice 3 step 4 and slice 9 copy cues (not slice 1) | Accept and list it, per the standing rule that licences are handled by the user and counsel, not by changing the build |
| Q8 | Identity by the audio-payload hash instead of the hash of decoded audio | **ANSWERED, 15 Nov** (same register row): "I'll take your recommendation." Payload hash; matches C5's build and the FLAC checksum decision. | — |
| Q9 | Leave Harvesta 1's demo tracks behind | None (decided in the stage 3 migration) | Leave them; confirm it was applied |
| Q10 | Which one is the gig library while v1 and v2 both run | Slice 8 | v1 until v2 passes its gate; the re-runnable migration keeps v2 current |
| Q11 | Ask on every replaced file, or only when the audio hash differs | Slice 3 | Only when the audio hash differs |
| Q12 | Is "edited in Crate only" the right wording and behaviour for edited tags | Slice 2 (first editing) | **CLOSED 27 Nov (user):** yes, the mark and the one-click "revert to the file's value" (approved 27 Nov). As in 3.3. |

**Correction, 25 Nov (V2.0 REQ):** Q1, Q2, Q5 and Q8 above were answered on 15 Nov (the same ROADMAP register row this plan already cites) but this table's "Blocks" column was never updated after the fact. Nothing blocks slice 1 from this list any more. The code-home blocker (below) is also now resolved.

**Code home, resolved 25 Nov (user: "q2. yes. two private repos."; ROADMAP register):** Strategy created `nozinoz/combine` (private; first commit cb5d7a3 moves the trial crates c1, c2, c4, c5, c6, c7, c10, c11 into `trials/library`, source and result notes only, build output/databases/third-party binaries/every data folder left out of git) and `nozinoz/crate` (private, README only), local at `C:\Claude\Combine\code\combine` and `\crate`. `v2-measure` is untouched. Slice 1 work lands in `nozinoz/crate`, built against `nozinoz/combine`'s shared parts once those are proven (see "Harvesta 1.2 critical path" below).

**Blocking the first slice:** nothing from Q1-Q12 (see the correction above) and the code-home decision is resolved (two private repos, above). Slice 1 can now start on T2, T9 and the shared file format (P8) as soon as Dev is assigned.

**Scheduled with the user, 25 Nov (ROADMAP register, "* don't forget"), both to be raised the day Harvesta 1.1 is published:**
1. **A rekordbox research window, about 1 hour, on the Carbon with the user.** About 25 test songs with cues, colours and loops, exported as rekordbox XML and to a USB folder; also the column picker, the Intelligent Playlist dialog, the Related Tracks criteria dialog and the MyTag panels read on screen. This is the test set for slices 5 and 6 (rekordbox XML, then PDB/ANLZ) and replaces most of the scan-string queries Feature review would otherwise have to run one at a time.
2. **The Traktor calibration export (T15, Q5), about 10 minutes.** Required before slice 4 (the Traktor export pack), not before slice 1.

**Note on CraftAnything's look-alike builds:** these are facts only, never code — a look-alike build's own scan is never an input to Crate. Its rekordbox scan is used only for string queries that the research window above does not answer (e.g. field names not visible on screen); anything the window settles takes priority over a scan query.

**Harvesta 1.2 critical path (25 Nov, user: HV-226 "Harvesta adopts the shared library" lands in 1.2, the last 1.2 row to start):** this makes three Crate-foundation pieces the gating path for a Harvesta release, not just for Crate's own slices, so each needs a named "proven" gate Harvesta can rely on before its adopting row starts:
- **T2 library service (P6 contract):** proven when (a) a kill test — the process killed at a random point mid-write, repeated at least 50 times — always leaves a library that opens and passes the integrity check (same method as the T22 100,000-song harness and C1's kill test); (b) two roles (reader and writer) hitting the service at once produce no deadlock and no stale read over a sustained run; (c) the performance-mode signal is measured, not just asserted: with the flag on, a logged run shows zero writes landing in `crate.db` and every write landing in `session.db` under load; (d) results filed the way C1/C4/C5/C6/C7 were (a dated results.md with the numbers), not just "tests pass."
- **T9 backups (D10 contract):** proven when (a) a restore from a deliberately corrupted library succeeds and the undo-backup path also restores cleanly; (b) the manifest and retention policy are exercised, not just coded — an automated run that ages out old backups to the policy and verifies what's left; (c) the free-space check refuses a backup cleanly (no crash, no half-written backup) when disk is low, tested with a throttled or small test volume; (d) backup-before-import is proven to run on every import path, including the Traktor streaming import once it exists.
- **Shared file format (P8 contract, ties to HV-226/V2-123):** proven when (a) a round trip (write, then read) is byte-identical for both library files and the shared mapping/profile files; (b) the forward-only rule is tested both ways — a newer-major file is refused by an older build with the plain message, not a crash, and a current build reads every 1.x-era file without loss; (c) the common header (kind + major.minor) is present and checked on every file type that uses it, not assumed.
Until all three have a filed results doc meeting the above, "Harvesta adopts the shared library" has nothing finished to adopt — the 1.2 row should not start building against them before then, whatever else in 1.2 is ready to go.

## 3a. The 14 sweep gaps (27 Nov picks), placed in slices

User picks from ROADMAP 2ebce1b, quoted in full at BACKLOG-v2 V2-128 to V2-141.

| V2 row | Item | Slice |
|---|---|---|
| V2-128 | Bulk tag clean-up | Slice 2 (editing) |
| V2-129 | Audio quality check (real scan, never trusting the tag) | Slice 9 (prep tools / research-shaped scans) |
| V2-130 | Fill tags from file name, scanned info wins | Slice 1a (setup's poor-tags handling) |
| V2-131 | Pin favourite playlists in the left tree | Slice 2 (editing; the left tree exists from slice 1) |
| V2-132 | Safe eject of USB drives | Slice 11 (Preferences / device handling) |
| V2-133 | Set BPM by dragging the waveform | Slice 2a (Beat grid tab) |
| V2-134 | Sort hot cues by time | Slice 2a (Cue points tab) |
| V2-135 | Energy shown along the track | Slice 2a (waveform/table overlay) |
| V2-136 | Library on the phone | LATER — not in any stage-4 slice |
| V2-137 | Artist/album browser | REJECTED — no slice |
| V2-138 | Artwork grid (as a browsing mode) | REJECTED as a browsing mode — no slice; artwork display itself is already in slice 2a's Track info tab |
| V2-139 | Ongoing two-way sync with Traktor/rekordbox | REJECTED — no slice; import-once/export-once (slices 1 and 4) stays the model |
| V2-140 | Lyrics: metadata only | Slice 1/2 (an ordinary tag field, no new slice needed) |
| V2-141 | Self-starting loop cue (Crate side: the cue type and its storage) | Slice 2a (Cue points tab) |

## 4. Where the 27 Nov designs conflict with crate-record.md or the library-service design — questions for the user, no verdicts

Found while re-slicing the plan against crate-window-brief.md's approved screens. Presented neutrally; none of these has been decided here.

1. **RESOLVED 27 Nov (user, via Strategy):** Q2's guard is rewritten (crate-record.md 928) to match the 27 Nov decisions. Crate may copy, move and clean up music on the device, but only through the setup guide and clean-up flows the user starts and confirms himself (Recycle Bin, separate confirmation for USB/network/cloud). Agents never touch the user's own songs without his named yes. Option B is not narrowed.
2. **For the developers (Strategy, 27 Nov) — not a user question:** Harvesta becomes a second client of the T2 library service, through the Kit's seam (V2-070). **Dev to confirm in a design note.**
3. **For the developers (Strategy, 27 Nov) — not a user question:** multi-device stays look-and-copy, so copying reuses the export-pack and import paths (slices 4-7). Synced playlists are a new small piece built on the same paths. **Dev to confirm.**
4. **For the developers (Strategy, 27 Nov) — not a user question:** a merge is a new operation that reuses relink's identity matching. **Dev to confirm.**
5. **RESOLVED 27 Nov (user, via Strategy):** pre-listen is blocked while Harvesta is playing a gig (gig lock) — this replaces the earlier proposed default of allowing it at low priority.
6. **RESOLVED 27 Nov (user, via Strategy):** during gig lock, heavy jobs are suspended, including the unused-stems finder and any stem-making. The storage-limit check is a light read and keeps running, so it can still warn. Nothing is deleted during a gig.
