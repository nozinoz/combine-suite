# Crate T3: schema v1 and the migration framework (V2-C4), results

This is task T3 of [crate-record.md](crate-record.md), built against sections 2–4 and the database settings V2-C1 confirmed.
- **Who and where:** DEV2, 14 Nov 2026, on the mini PC.
- **What it is:** a standalone Rust crate, `crate_schema`: rusqlite 0.32.1 with its bundled SQLite, about 1,230 lines with the schema and the tests.
- **Where it is:** outside the repo, in `C:\Claude\ArtCraft\v2-measure\c4-crate-schema\` (`src\schema_v1.sql`, `src\lib.rs`, `src\tests.rs`, `SOURCES.txt`).
- **Tests:** 11, all passing (`cargo test --release`, 0.25 s).

## 1. What is built

**Schema 1** (`schema_v1.sql`): 29 tables, the trigram search index and 30 indexes.

| Group | Tables |
|---|---|
| The library | `library_meta` (library id, created, schema, standard, writer_min, reader_min, kind library or gig_copy, rev, last build), `migration_log`, `migration_state`, `blob` |
| Identity (2) | `record` (uid, shelf, storage, state, quick_id, audio_hash, pcm_md5, fuzzy_fp, file facts, time_origin, tags_read, MP3 facts, effective tags and edited_fields, user data, analysis and history summaries), `identity_history`, `root`, `record_path` (one primary path per record, enforced) |
| Analysis (3.4) | `analysis` (one row per kind, edited and locked), `stem_cache` |
| Shared performance data (3.5) | `cue` (every field of the table, including pending, extra and the 255-byte name limit), `flip`, `grid` (constant inline, or a variable anchor blob, grid_rev) |
| Sections (3.6) | `section` (4 MB payload and 1 KB summary limits enforced), `section_registry`, `section_history` |
| Origins (3.8) | `origin`, `import_run` |
| History (3.9) | `play` (its own uid, so a merge twice is safe), `gig` |
| Lists and tags (3.10) | `playlist` (nested, is_prep, rule json), `playlist_item` (positions with gaps; repeats allowed), `tag_group`, `tag`, `record_tag` |
| Shelves and clips (3.10, 3.11) | `recording_info`, `recording_track`, `sound_info`, `clip` |
| Search (C1) | `record_fts`: FTS5 trigram over title, artist, album, label, genre, comment and remixer, kept by triggers |

Conventions:
- uid is 16 bytes, time-ordered; times are UTC milliseconds; hashes and blob references are 32 bytes; json is text.
- Every table has `rev` and `modified_at`.
- Enums are plain text with no SQL check, so a value this build doesn't know is stored as `x:<text>` and never rejected (`enum_value`).
- Deleting a record removes its own rows (cues, paths, grid, sections, plays, playlist items, tags) and never another record's.

**Settings on every connection** (C1): WAL, synchronous NORMAL, foreign keys on, wal_autocheckpoint 1000, journal_size_limit 64 MB, busy_timeout 5 s, a 64 MB cache, 256 MB mmap, and `application_id` "CRTE".

**The migration framework** (section 4):

| Rule (4.1–4.3) | How |
|---|---|
| Numbered, forward-only migrations compiled into the build | `migrations()`: each has the schema number it leads to, a name, a step (`Sql`, or `Data` with a row count, a batch function and an optional sample check), the tables whose row count it may change, and optional `writer_min` and `reader_min` raises |
| Schema number in `user_version` and `library_meta.schema` | Both set in the same transaction as the step |
| Backup first, always | `backup()`: `VACUUM INTO backups\<library>-schema<N>-<time>-<why>.db`, then verified (quick check, and the same record count). No verified backup, no migration ("no migration without a backup") |
| Dry run | `plan()`: the steps, their kinds, the rows each data step touches, every table's row count, the file size and the backup space. A data step that reads something an earlier step of the same run creates says "counted when it runs" (-1) |
| One transaction where possible | Each schema step runs in one `BEGIN IMMEDIATE` with its version update and its verify. A failure leaves the library exactly as it was |
| Long data migrations in resumable batches | Each batch is its own transaction, which also moves the `migration_state` marker. A stop (crash) leaves the batches done, and the next open continues from the marker with the same backup |
| Verify before commit | Foreign key check, quick check, row counts against the plan (except tables the migration names), and the data step's own sample check. A failed schema step rolls back; a failed data step restores the backup |
| Journal | `migration_log`: kind, name, from, to, started, finished, result (ok / failed: why / rolled_back: why / stopped / ok (resumed)), backup |
| No downgrade | A library newer than the build is never migrated ("no downgrade") |
| An older build and a newer library (4.3) | `reader_min` above the build: refused, naming the build needed and the newest backup it can open. `writer_min` above the build: opened read-only (`query_only`), saying why. A newer schema that still allows the build to write: opened read-write, and the older build simply doesn't ask for the columns it doesn't know |
| Not a Crate library | `application_id` checked; any other SQLite file is refused and left untouched |

## 2. Tests

| Test | What it proves |
|---|---|
| `a_new_library_has_schema_1_the_settings_and_its_meta` | Every C1 setting, the application id, user_version 1, every library_meta key, all 29 tables, the creation journaled; a second open runs nothing |
| `the_schema_holds_a_song_and_its_parts_and_deleting_it_cascades` | Two songs with paths, cues, grid, analysis, a section, a playlist entry and a play; trigram search finds one; a second primary path, a cue with no position that isn't pending, a 256-byte cue name and a 4 MB+ section are refused; deleting a record removes its own parts only; the foreign key check stays clean |
| `unknown_enum_values_are_kept_as_x` | An unknown cue kind is stored as `x:automix` |
| `migrating_takes_a_backup_journals_and_verifies` | 1 → 3 (an additive schema step, then a data step in 4 batches of 7): backup made and verified as schema 1, the data complete, writer_min raised to 3 by migration 3 and reader_min left, the journal reads ok, user_version 3 |
| `a_step_that_breaks_the_plan_is_rolled_back` | A step that deletes cues without saying so is stopped by the row-count check and rolled back: cues, schema and the new column are all as before, and the journal says "failed" |
| `a_data_step_whose_check_fails_restores_the_backup` | A data step whose sample check fails puts the backup back; the journal says "rolled_back" |
| `a_data_step_stopped_in_the_middle_continues_at_the_next_open` | A crash after 2 of 4 batches: the 10 rows done stay, the schema step stays in, the plan shows 10 left, the next open finishes with the same backup and journals "ok (resumed)" |
| `no_migration_without_a_backup` | When the backup cannot be made, the library is untouched |
| `an_older_build_reads_writes_or_refuses_as_the_library_says` | writer_min 3 means read-only for a schema-1 build (reads work, writes are refused); a migrate from it says "no downgrade"; reader_min 3 means refused, naming a backup it can open; a newer additive schema still lets the older build write |
| `a_file_that_is_not_a_crate_library_is_refused` | Another SQLite file is refused and untouched |
| `uids_are_unique_and_sort_by_time` | 10,000 unique ids; later ids sort after earlier ones |

## 3. Findings for the spec

1. **A plan cannot always count a data step in advance.** A data step that reads a column an earlier step of the same run adds can't be counted before that step runs. The plan now says "counted when it runs" for it, instead of failing. Proposal for 4.2 rule 2: the dry-run report gives exact counts for steps that read today's schema and "after step N" for the rest. The alternative would be a scratch copy of the library for the dry run, which is slower but exact.
2. **The verify step must ignore the framework's own tables.** `migration_state`, `migration_log` and `library_meta` change during every migration; the row-count check skips them. The same must apply to any table a later task adds for bookkeeping.
3. **A resumed migration keeps its first backup.** The marker stores the backup's path, so a run stopped at batch 2 and finished later can still be restored to the state before batch 1. A new backup at the resume would only capture a half-migrated library. The backup's file name carries the schema it holds, which is how `reader_min` refusals name "a backup this build can open".
4. **Read-only is enforced by SQLite itself** (`PRAGMA query_only`), not only by the app's buttons, so no code path can write by mistake.
5. **Enum checks are deliberately not in SQL.** CHECK constraints on enums would reject a newer build's values, breaking rule 4.3 row 1. They are kept only where a limit is part of the standard: the cue name's 255 bytes, the section's 4 MB payload and 1 KB summary, a clip's end after its start, and a cue's position unless pending.

## 4. Not in T3 (later tasks)

- **Identity hashing and the stat watcher** (T4, next).
- **Section envelopes and unknown-field preservation inside payloads** (T8).
- **Backups beyond the migration one** (T9): schedule, retention, second location, restore with an undo backup, free-space check. Only the migration's own backup and restore are here.
- **The JSON Schema and the `.cprec` file form** (4.5).
