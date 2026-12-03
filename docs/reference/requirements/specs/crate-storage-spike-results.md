# Crate T1: SQLite storage spike results (V2-C1)

**What this is.** The results of task T1 in [crate-record.md](crate-record.md) (section 1.2, "Settings of the database" and "Targets"). DEV2 ran it on 14 Nov 2026.

**What was run.**
- A Rust program using rusqlite 0.32.1 with its bundled SQLite (public domain, FTS5 included).
- A synthetic library of 100,000 records. Each record has a path, 8 cues, 3 analysis rows, a Trellis section and a tags JSON.
- The indexes and the FTS5 trigram index the spec describes.
- The code and the raw output are outside the repo, in `C:\Claude\ArtCraft\v2-measure\c1-crate-storage\` (`src\main.rs`, `results\*.txt`, `SOURCES.txt`).

**Where.** On the mini PC (Ryzen 9 8945HS, 28 GB, NVMe SSD). Every process ran at below-normal priority or lower. No Harvesta 1 was running and no music files were read.

**Not yet measured.** The spec asks for the targets on the Yoga, the low-spec machine. That run is still to do (section 6). It is the same program and the same commands.

## 1. Verdict

| Question | Answer |
|---|---|
| SQLite in WAL as the library store | **Yes.** Every 1.2 target is met, with large margins, on this machine. |
| The settings in 1.2 | **Confirmed**, with two additions: `journal_size_limit` and keyset paging (section 5). |
| Auto checkpoint "about 1000 pages" | **Confirmed. Keep it in the writer's own commits.** A separate PASSIVE checkpointer cannot keep up with a busy writer: the WAL grew to 1–1.4 GB and reads stalled for 130–280 ms. 250 pages makes every commit about 28 ms. 4000 pages makes rarer but bigger checkpoints that stall readers for up to 865 ms. |
| The 25 ms write batch target | **Met at about 50 rows a batch**: median 10 ms. A commit that runs the auto checkpoint takes 55–70 ms (p95 63 ms). The library service should treat about 50 changed records as one batch and accept that one commit in roughly ten is slower. |
| Two processes writing at once | **Works.** No BUSY failures in any run. Lock wait is p50 1.8 ms, p99 22–51 ms. Readers stay fast: worst page 30 ms with two 50-row writers. |
| Killed in the middle of a write | **Safe**, as SQLite promises. After a kill inside an uncommitted transaction (52 MB of WAL) and five kills mid-commit, every reopen gave `quick_check` ok, all 100,000 records, and no uncommitted rows. Recovery opens took 9–37 ms. A quick check of the whole 195 MB file takes about 1 s, so it is fine at start after an unclean stop. |
| Gig priority | **The rule in 1.4 is right and necessary.** In performance mode, nothing writes to `crate.db`. Under full CPU load, read tails are set by CPU scheduling more than by the database: with no writer at all, a search took up to 417 ms. A writer at idle priority that is pre-empted mid-checkpoint held its commit for up to 3.6 s. So the gig app's library thread must run above every background job, and background writes must stop in performance mode, as the spec says. |
| SQLite binding | **rusqlite** with `bundled`. It gives the same SQLite on every machine, FTS5 trigram works out of the box, it is MIT, and it needs no system SQLite. |
| FTS5 trigram option | **Yes**, for 3 or more characters. For 1–2 characters, search a title and artist prefix through the indexes (trigram cannot index them; a LIKE contains scan reached 88–116 ms at p99). |

## 2. Targets of 1.2

Warm cache, one process, below-normal priority. Times are in ms. Raw output is in `results\targets.txt`, `gen.txt` and `cold.txt`.

| Case | Target | Measured | Met |
|---|---|---|---|
| Open a 100,000-track library to a first screen | under 1 s | 2.1 ms: open 1.4, count 1.9, first page 2.1. OS file cache was warm; see section 4. | yes |
| One page of 50, sorted by any indexed column, from the top | under 20 ms | p99 0.09–0.18, max 0.6 (7 sort columns) | yes |
| The same page at a random depth with OFFSET | under 20 ms | p50 0.8–1.3, p99 2.2–3.8, max 6.3 | yes, but use keyset paging (below) |
| The same page with keyset paging (WHERE title > last) | under 20 ms | p99 0.08 | yes |
| Search as you type, 3+ characters, FTS5 trigram, first 50 of all matches by title | under 50 ms | p50 8.6, p95 17.6, p99 28.5, max 48 | yes, tight on very common words |
| Search, 3+ characters, the first matches only (no full sort) | | p99 2.6 | |
| Search, count of all matches ("N results") | | p99 6.8, max 10.6 | |
| Search, 1–2 characters, index prefix on title and artist | under 50 ms | p99 0.6, max 0.9 | yes |
| Search, 1–2 characters, LIKE contains (table scan) | under 50 ms | p99 88, max 132 | **no**: don't do this |
| Load one song's whole record (record, path, 8 cues, 3 analysis, section) | under 5 ms | p50 0.09, p99 0.33, max 1.2 | yes |
| Import write speed, database part only | at least 2,000 a second | **4,467 records a second**: 14 rows each, 1000-record transactions of p50 223 ms, with FTS | yes |
| Library file size at 100,000 tracks, without blobs | under 500 MB | **195 MB**, indexes and FTS included | yes |

**About the search figures.** The synthetic titles use a 50-word vocabulary, so a common word such as "house" matches about a third of the library. That is much denser than a real collection, so the full-sort search figure is a worst case.

## 3. Reads while writing

Below-normal priority, with the WAL truncated before each run. Each run is 30 s. The reader loops without pause: a page, a typed search one character at a time, then a record load. A writer batch updates N records (rating, comment, a cue, an energy analysis row) every 100 ms. Raw output is in `results\clean-matrix.txt`, `prio.txt` and `kill.txt`.

| Run | Reader: page p99 / max | Reader: search p99 / max | Writer: batch work p50 / p95 | Commit p50 / p95 | WAL file max |
|---|---|---|---|---|---|
| No writer | 0.15 / 0.6 | 1.1 / 2.1 | | | 0 |
| 1 writer, 200 rows, auto checkpoint 1000 | 3.0 / 9.0 | 3.3 / 19.8 | 90 / 154 | 70 / 122 | 29 MB |
| 1 writer, 50 rows, auto checkpoint 1000 | 2.7 / 3.3 | 2.6 / 6.1 | 10.5 / 63 | 5.6 / 58 | 10 MB |
| 2 writers, 50 rows each, auto checkpoint 1000 | 2.7 / 30 | 3.4 / 43 | 15 / 70 | 8 / 52 | 52 MB |
| 1 writer, 50 rows, auto checkpoint 250 | 2.9 / 3.4 | 2.4 / 5.7 | 32 / 52 | 28 / 45 | 9 MB |
| 1 writer, 50 rows, auto checkpoint 4000 | 6.0 / **865** | 9.2 / **877** | 10 / 149 | 3.7 / 118 | 19 MB |
| 1 writer, 200 rows, no auto checkpoint, a PASSIVE checkpointer every 1 s | 2.4 / **270** | 2.6 / 134 | 31 / 58 | 13 / 18 | **1,440 MB** |
| 2 writers, 50 rows, no auto checkpoint, a checkpointer every 1 s | 2.7 / 147 | 3.7 / 277 | 10 / 17 | 3.6 / 4.6 | **966 MB** |
| Reader below-normal, 16 CPU burners below-normal, no writer | 2.9 / 13 | 23 / **417** | | | |
| Same, plus a writer at idle priority (50 rows) | 8.5 / **646** | 20 / 141 | 12 / 152, max **3,655** | | 11 MB |
| Same, plus a writer at below-normal (50 rows) | 52 / 144 | 25 / 396 | 20 / 97 | 8 / 88 | 15 MB |

**Text edits cost.** An edit to an indexed text field re-indexes the FTS trigram rows. A 200-record batch took about 82 ms with text edits and about 62 ms without (rating and cue edits only). FTS adds about a quarter. Most of each commit is the checkpoint.

**The pattern behind every big stall: a large WAL.** Every long read stall in these runs came with a WAL of hundreds of MB. Two things made the WAL grow:
- checkpoints taken out of the writer's commits (rows 7 and 8);
- two writers with **200-row** batches. In the first run of all, the WAL reached 436 MB, a page read took up to 4.8 s, and one batch took 8.3 s (`results\concurrency.txt`).

With 50-row batches, two writers stayed at 52 MB. Keep batches small when more than one writer can run.

The WAL file also never shrinks by itself. A run with checkpoints off left a 1.4 GB WAL behind, and the runs after it inherited it (`results\causes.txt` and `checkpointer.txt` are affected; the table above is from clean runs). Set `journal_size_limit` (64 MB here) so the file is cut back at each reset. A TRUNCATE checkpoint when Crate is idle or closes keeps it small too.

## 4. Limits of this spike

- **Warm cache.** The OS file cache held the database. A first open after a reboot reads from the SSD; at 195 MB, that is still well under 1 s. Clearing the cache needs admin rights, which this spike did not use. The Yoga run should include one open right after a restart.
- **Priority.** Everything ran at below-normal or lower, as the spike's rules required. A gig library thread at normal or above was not measured. The result above (scheduling sets the tails under load) is the reason to put it there.
- **Background scanning.** Some single stalls may come from Windows Defender scanning the growing WAL file. That was not checked, because no settings could be changed.
- **Synthetic data.** The data is synthetic: dense text, uniform BPM and key, fixed cue counts. Real libraries have longer comments, more varied text and sparser matches.

## 5. Settings for T2 and T3 (what the spike adds to 1.2)

| Setting | Value |
|---|---|
| journal mode | WAL |
| synchronous | NORMAL |
| foreign keys | on |
| wal_autocheckpoint | **1000** (keep it in the writer's commits; no separate checkpointer) |
| journal_size_limit | **64 MB** (new) |
| Full or TRUNCATE checkpoint | only when idle or at close; never in performance mode (as 1.2) |
| busy_timeout | 5 s on every connection; writers use BEGIN IMMEDIATE |
| cache_size | 64 MB per connection (`-65536`) |
| mmap_size | 256 MB (used throughout; not compared with off) |
| Write batches | about 50 changed records each (median 10 ms), 1000 for an import |
| List paging | keyset (`WHERE sortkey > last ORDER BY sortkey, id LIMIT 50`), not OFFSET |
| Search | FTS5 trigram for 3+ characters; an index prefix on title and artist for 1–2 characters; never LIKE '%x%' |
| Sort indexes | `(column COLLATE NOCASE, id)` per sortable column. A prefix search must use a range on the NOCASE index (`>= q AND < q||U+10FFFF`): plain LIKE 'q%' does not use it, because the columns themselves are not NOCASE |
| Gig | no writes to crate.db in performance mode (1.4); the library thread runs above background jobs; background writers never at idle priority |

## 6. Still to do

- **The Yoga run.** Copy the folder, run `gen`, `targets`, `cold` (including once right after a restart) and the 50-row one-writer and two-writer runs. It should take about 10 minutes, at below-normal priority, when Harvesta-test does not need the Yoga.
- **A gig-priority run with the reader at normal priority** (not measured here; see section 4).
- **Optional.** Measure the cost of `PRAGMA optimize` at close, and an FTS `merge` after a big import.

## 7. Yoga run (X1 Yoga i7-8550U, 16 Nov 2026 15:43 to 15:45, V2-C1, run by the E1/E2 experiments chat)

Same program and commands as section 6 asked for (rusqlite 0.32.1 bundled, `C:\v2-measure\c1` on the Yoga, below-normal priority, 100,000-record library, 195 MB). Raw files: `v2-measure\c1-crate-storage\results\yoga`. Not done: an open right after a restart (the Yoga was not to be restarted); the two cold opens are in fresh processes, warm cache.
- **Verdict: every 1.2 target is met on the Yoga, at the same or similar numbers as the mini PC.** Library build: 100,000 records in 31.8 s.
- Page of 50 (any of 7 sorts): first page p99 0.04 to 0.06 ms; random offset page p99 2.4 to 3.2 ms; keyset page p99 0.12 ms. Load one record: p99 0.13 ms.
- Search: FTS5 trigram, 50 rows by title p99 1.47 ms; all matches sorted p99 27.5 ms (max 32 ms); count of all matches p99 6.8 ms. One or two characters by LIKE contains: p99 67.7 ms (as in section 3, avoid); through title and artist prefix indexes: p99 0.30 ms.
- Open: 1.9 and 2.3 ms to a first page, 100,000 records counted. Quick check of the whole file 1.4 s.
- One writer (50 rows every 100 ms) with a reader, 30 s: 0 busy failures, WAL end 12 MB; commit p50 6.6 ms, p95 85 ms (includes the auto checkpoint), p99 96 ms. Reader: page p99 4.1 ms, search p99 4.7 ms with a single 376 ms worst read, load record p99 2.7 ms.
- Two writers at once (50 rows each), 30 s: 0 busy failures, WAL end 72 MB; lock wait p50 2.3 ms, p99 22 to 41 ms, max 61 ms; commit p50 13 to 16 ms, p99 117 to 120 ms. Reader: page p99 4.6 ms (max 71 ms), search p99 6.6 ms (max 90 ms), load p99 4.5 ms. `quick_check` ok after the runs, 100,000 records.
- Compared with the mini PC, the writer batch costs about 1.5 to 2 times as much (commit p95 85 ms against 63), and one reader search once took 376 ms during the one-writer run; the 25 ms write batch target holds at the median (batch work p50 21 ms, commit p50 6.6 ms) but not at p95 on this machine, so keep batches small and the rule "no writes in performance mode" stands.
