# Crate T2: the shared library service, design note (25 Nov 2026)

DEV3, desk only. No code, no build, no run. Written to the P6 contract ([protocols-v2.md](protocols-v2.md) section 7, including 7.3a performance mode and 7.4 message shapes) and the "proven" gate in [crate-stage4-plan.md](crate-stage4-plan.md) ("Harvesta 1.2 critical path", planning eb04adf / 2826d2b). Storage rules are from [crate-record.md](crate-record.md) 1.2 to 1.6 and the C1 results. The T2 gate is: (a) kill test, 50 or more kills, always opens and passes the integrity check; (b) reader and writer roles at once, no deadlock and no stale read over a sustained run; (c) performance mode measured: zero writes to `crate.db`, every write in `session.db`, under load; (d) a dated results.md with the numbers. This is the first thing the Crate lane builds on publish day, and it is what HV-228 (Harvesta adopts the shared library, 1.2) waits for.

Code lands in `nozinoz/combine` (shared parts), as a new crate `combine-library` next to the proven trial crates (`trials/library` c4, c5, c6, c7), not in `nozinoz/crate` and not in the Harvesta repo.

## 1. What already exists and is reused
| Piece | Where | Reused as |
|---|---|---|
| Schema 1 (29 tables), numbered migrations, backup first, journal, dry run | trials c4 (11 tests pass, 25 Nov) | the service's open and migrate path, unchanged |
| WAL settings, writer batches of about 50 rows, keyset paging, kill method, gig-priority test | trials c1 results | the pragmas, the batch size and the kill harness |
| Identity (quick_id, audio_hash, MP3 class), background hasher | trials c5 (10 tests) | background-role jobs |
| Search grammar and compiler, nested smart playlists | trials c6 (11 tests) | `Query` requests |
| Cues, grids, origins, offset core | trials c7 (11 tests) | `SaveCue` and cue rows |
| NOT built: the service itself, the mode signal, `session.db`, FoldIn, backup scheduling beyond the migration backup | none | this note |

## 2. Shape: one owner thread, readers beside it
- **One `LibraryService`** per open library. It owns every SQLite connection (P6 7.2). Everybody else holds a cloneable `LibraryHandle` that only sends messages.
- **The owner thread** holds the single read-write connection and runs all writes, migrations, backups and the write steps of jobs, one request at a time. It reads from three bounded queues in strict order **gig, then prep, then background**, and only between batches: a write batch is at most 25 ms (about 50 rows), then it checks the queues again (the "pause grows while the gig connection is active" rule, CR 1.3).
- **Two reader threads** hold read-only connections (`query_only`, WAL snapshot reads) for `GetRecord`, `Query` and paging, so a large search never waits behind a write batch and a write never waits behind a search. They belong to the service; nothing outside it opens the file. (Proposed: 2 readers; the gig-priority test sets the number.)
- **The audio thread never calls the service** (backbone rule, P6). A deck's data arrives on a loading thread before play; plays and saves are queued fire-and-forget (`AddPlay`, `SaveCue` with no wait) and written off the audio thread.
- Thread priority: owner and readers at normal, never idle (C1: an idle-priority writer held a commit 3.6 s). Background jobs run as yielding batches sent to the owner at background rank.
- A later move to its own process (V3-010) changes only the transport under `LibraryHandle`; the request and reply types stay.

## 3. Message API
Request and reply types are the P6 7.4 shapes plus lifecycle, mode and hook messages. Replies arrive on a one-shot channel given with each request; the handle offers a **blocking call** (for loader and UI-side threads, never the audio thread) and a **callback form**.

```rust
pub enum LibraryRequest {
  // P6 7.4, unchanged
  GetRecord{uid, with_sections}, Query{smart, limit}, SaveCue{record, cue, if_rev},
  SaveSection{record, owner, section_version, schema_id, payload, summary, if_rev},
  AddPlay{record, at_ms, deck}, StartJob{kind, scope},
  // lifecycle and paging
  Open{path, role: Gig|Prep|Background}, Close, Status,       // Status: kind, rev, mode, data_version, backups
  Page{query, after: Cursor, limit}, Subscribe{from_rev},     // replies Changed{rev, tables}
  // mode and hooks
  SetPerformanceMode{on: bool, gig_copy: Option<Path>},
  Backup{why: BackupWhy}, Restore{from: BackupId, make_undo: bool},
}
pub enum LibraryReply { /* P6 7.4 replies, plus */ Page{rows, next: Option<Cursor>}, Changed{rev}, Status(..),
                        Refused{code, plain: String} }
```
- Every write carries its origin (user, machine, time; P6 addendum L16) and may carry `if_rev`; a stale one answers `Conflict{current_rev}`.
- Refusals use the one error list (CR 1.3) with a plain sentence. "Performance mode, the library is read-only" is a refusal for `prep` writes, never a wait.
- Change detection: a 1 Hz `PRAGMA data_version` check on the owner while at least one `Subscribe` exists, plus an immediate `Changed` after the service's own commits; no polling when nobody subscribes.
- No request touches a music file (hard rule; no such message exists).

## 4. WAL and backup hooks
- **Pragmas** as C1 settled: WAL; checkpoints inside the writer's own commits (`wal_autocheckpoint` 1000, no separate checkpointer); `journal_size_limit` 64 MB; batches of about 50; foreign keys on; readers `query_only`; a gig copy opened read-only (CR 1.5).
- **Backup hooks** (T9 contract, D10). The service calls T9 at fixed points and does not proceed if the backup does not verify: (1) before a migration (exists in c4: `backup`, `newest_backup_at_most`); (2) before every import job, on every adapter path including the streaming Traktor import; (3) before `FoldIn`; (4) before `Restore` (the undo backup); (5) on the user's schedule (Q3), never in performance mode.
- **Online backup** runs through SQLite's backup API on the owner, a bounded number of pages per step, yielding to the gig and prep queues between steps, so it never holds the writer longer than a batch. A free-space check comes first (CR 1.6): a backup it cannot finish is refused cleanly; it writes to `.part` and renames on verify, so nothing half-written is left.
- **Restore** needs the library closed in the service: it closes its connections, swaps files, reopens and runs the integrity check. It never creates an empty library over a damaged one (CR 1.6).
- On open after an unclean stop: the quick integrity check first, the full one if it fails, then offer the newest backup.

## 5. The gig-mode write split
- **Signal:** `SetPerformanceMode{on}` from the engine, and the `performance.flag` file (CR 1.4) so a separate Crate process sees it too. The service checks both before every write.
- **Routing is the service's, not the caller's** (P6 7.3a): in performance mode `SaveCue`, `SaveSection` and `AddPlay` from role `gig` go to `session.db` (Harvesta's own file, one writer, no contention) and reply `Saved{to: SessionJournal}`. Every write from `prep` or `background` is refused; queued background jobs pause.
- **Reads in performance mode** come from the frozen gig copy (read-only) with the journal laid on top; a journal row for the same key wins. The overlay is a small in-memory map built when the mode starts and updated as journal rows are written (the journal is tiny: plays, takes, deck memory).
- **`session.db`:** its own file beside the library; the section, cue and play tables reduced to what a gig writes, plus `session_meta` (session id, source library id, source `rev` at start). Each row has a unique id so folding twice adds nothing twice.
- **After the gig:** `StartJob FoldIn{session}`: backup first, then merge as normal yielding batches. Plays are added; a section or cue replaces the library's row only if that row's `rev` has not changed since the session's start rev; otherwise `FoldInConflicts` lists both values for Crate to show (P6 7.3a, CR 3.7).
- **Crash during a gig:** `session.db` is a separate small file, so `crate.db` cannot be damaged by it; the next start offers the journal for folding in.
- **Gig copy:** made by the online backup API into `<library>-gig-<date>`, verified (integrity check and record count), `library_meta.kind = gig_copy` (CR 1.5). It is a Prep action taken outside performance mode.

## 6. The kill test, and how it is run
A harness binary `combine-library-killtest` in `nozinoz/combine`, same method as C1's `crashwrite` and T22. **Not run in this task.**
1. The parent builds a synthetic library (T22 generator: 100,000 records on the mini PC, 20,000 for the quick form) and starts a **child** that opens the service and runs a mixed load: a Prep import stream, a Background hasher writing `audio_hash`, and a Gig role doing `AddPlay` and `SaveCue` once a second. The child appends each acknowledged write id and `rev` to a side file, `fsync`ed after the reply.
2. The parent **kills the child** (TerminateProcess) at a random moment from a seeded RNG (0.2 to 30 s), **at least 50 times**, including kills inside a batch, a checkpoint, a backup step and a `FoldIn`.
3. After each kill the parent reopens through the service and checks: it opens; `integrity_check` is `ok`; every acknowledged write id in the side file is present; no partial batch (each batch writes a batch id and row count; present means whole); `session.db` opens and folding twice adds rows once; the reopen time is recorded (C1 saw 9 to 37 ms).
4. **Concurrency run (gate b):** a Reader role issues `Query` and `Page` at 20 Hz and a Gig role writes while Prep imports, for 30 minutes on the mini PC. Checks: no deadlock (a watchdog on the owner heartbeat, 2 s); no stale read (each read's `rev` is at or past the committed `rev` at request time); gig write wait p99 under 50 ms during the import (plan slice 8); an audio-thread stand-in makes zero service calls (a counting wrapper).
5. **Performance-mode run (gate c):** set the mode and run the load for 10 minutes. `crate.db` bytes, `data_version` and `rev` unchanged; `session.db` row count equals the gig writes sent; every prep write refused. Counted from the harness, not asserted.
6. **Where and how long:** mini PC first (build-slot rules), then the Yoga for the C1-style numbers. The 50 kills take about 10 to 15 minutes, the concurrency run 30 minutes, inside the soak caps. No DJ power mode unless the brief says so in words. Results filed as `crate-library-service-t2-results.md` (dated: kills, reopen times, acknowledged-write misses (must be 0), wait percentiles, mode counts).

## 7. What Harvesta calls unchanged (HV-228)
Harvesta's screens and gig behaviour do not change; only the data access behind them moves, through a small Harvesta-side adapter `library_client.rs` that returns data in the shapes Harvesta already uses.
- **Stays as it is in Harvesta:** the `Entry` struct and everything the screen does with it (`cell_text`, `set_cell`, `sort_rows`, `matches_search`, colours, `Col`), `ui_browser.rs`, table behaviour and sort order (HV-228 (4): pixel- and sound-identical).
- **Moves behind the adapter** (the data half of `library.rs`, about 1,600 lines of flat-file storage): load the collection (the `Entry` list built from `Page` results on a loader thread at start); save an entry's changed fields (`SaveSection` owner `harvesta`, cues via `SaveCue`); the analysis store; the stripe store (`load_stripe`, `save_stripe`); play counts and history (`AddPlay`); `scan` results (`StartJob`); the data-file layout; and the one-time migration of playlists, analysis and stripes (T12/T13, backup first).
- **Adapter rules:** no call from the audio callback; calls block only on loader or UI threads and the UI path uses the callback form and shows what it has; in performance mode Harvesta calls the same methods and the service routes the write to the journal, so callers do not branch; an old build's files go through the migration path and nothing is lost.
- **Not needed from the service for 1.2:** the four-part engine split (HV-228 (6)).

## 8. Sizes and an efficiency line per part
Sizes are the planning guess (S days, M 1 to 2 weeks), one developer.

| Part | Size | Efficiency line |
|---|---|---|
| A. Service core: owner thread, three queues, handle, request/reply, 2 readers, errors | M | Idle CPU zero (blocked on channels); 3 threads, no timers when nothing subscribes; memory is the SQLite cache (8 MB cap each, 24 MB for 3 connections), never the whole library; GetRecord p99 under 1 ms, a page of 50 under 1 ms, open under 50 ms at 100,000 songs (the C1 numbers are the budget) |
| B. Change detection and `Subscribe` | S | 1 Hz `data_version` only while subscribed; no wakeups otherwise |
| C. WAL settings, integrity on start, migrate hook (reuses c4) | S | No checkpointer thread; WAL capped at 64 MB; the start check is the quick form, the full check only after an unclean stop |
| D. Backup hooks and stepped online backup (with T9, its own gate) | M | Yields to gig and prep every step; never holds the writer longer than 25 ms; written once (`.part`, rename); refused cleanly when space is short |
| E. Performance-mode routing, `session.db`, read overlay, gig copy | M | A gig write never waits on `crate.db`; the overlay is journal-sized (kilobytes); no extra reads on the audio path; the mode check is one atomic load, plus a file stat only when the flag could have changed |
| F. FoldIn and conflict list | S | A yielding batch job after the gig, backup first; idempotent, so a repeat costs only the comparison |
| G. Kill, concurrency and mode harness plus the results doc | M | Runs on request, not nightly, except the 20,000-record quick form (about 2 minutes); the nightly T22 harness stays as planned |
| H. Harvesta adapter `library_client.rs` (HV-228's part, not Crate's) | L (HV-228) | Loader-thread paging at start; start-up and browse-speed budgets set in HV-228; no database call on the audio or screen thread |

Crate side (A to G): about 6 to 8 weeks for one developer. A and C first, then B and E, with D (T9) in parallel on different files; the gate harness G can start once A and E exist.

## 9. Open points (for V2.0 REQ)
1. Readers: 2 proposed; the gig-priority test fixes the number.
2. Where `session.db` and `performance.flag` live (proposed: in the library folder beside `crate.db`; a gig copy keeps its own).
3. Whether a blocking handle call is allowed on the UI thread for single-record gets (proposed: yes under a 5 ms deadline, otherwise the callback form).
4. Thread or process: thread now (P6 7.7); the handle type hides the change.
