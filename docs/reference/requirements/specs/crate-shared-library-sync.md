# Crate and Harvesta on one library: the 0.0.2 sync spec

V2.0 REQ, 29 Nov 2026. Desk spec for Dev; nothing built. Serves V2-126 (one shared library, two applications, no modes) and the agreed 0.0.2 step. Scope, order and release are Strategy's.

## 1. What exists today (verified in `combine-library`, branch `crate-0-0-1`)
- The service is **in-process**: one owner thread, two readers, queues ranked by `Role` (Gig, Prep, Background), a `rev` counter, `Status { rev, data_version, performance_mode }` (lib.rs 33, 109).
- `performance_mode` is an **in-process atomic** (`shared.perf`). A second process cannot see it. In that mode gig writes go to `session.db`.
- No `busy_timeout` and no `subscribe()` exist; `data_version` is only returned by `status()`.

So today two applications opening `crate.db` would collide on writes, and Crate could not know Harvesta is playing. This spec closes that.

## 2. Rules (settled, not reopened)
- One library per machine, `C:\CrateLibrary`. Two applications, no modes. Separate installers.
- Harvesta never waits on Crate. Crate pre-listen is blocked during a gig. Heavy Crate jobs suspend while Harvesta plays.
- Duplicates are flagged and the user is asked first, never removed automatically.
- The Yoga is the minimum spec: all numbers are tested there.

## 3. Busy handler per role
SQLite WAL allows many readers and one writer; a second process writing waits. `busy_timeout` per connection, by role:

| Role | Writes | Wait on a locked writer | On timeout |
|---|---|---|---|
| Gig (Harvesta) | tiny rows: play, cue, section | 50 ms | write goes to the session journal (`session.db`), folded into `crate.db` when free; never blocks audio or UI |
| Prep (Crate) | edits, imports | 5 s | "Library busy" shown, retry offered; nothing lost (batch stays queued) |
| Background (either) | jobs, scans | 250 ms, then yield | job retries on its next batch; never holds the writer over 25 ms (existing backup rule) |
| Reader (either) | none | none needed (WAL snapshot) | n/a |

The numbers are proposals for Dev to confirm in the concurrency run (section 8).

## 4. The live flag (advisory)
- One file per application: `C:\CrateLibrary\live\<app>.json` (`harvesta`, `crate`), holding `{ pid, app, version, state: "idle"|"playing"|"gig", started, beat }`.
- Written at start, rewritten every **1 s** (heartbeat), removed on clean exit.
- **Stale after 3 s** without a rewrite, or when the pid is not running: treated as absent. Advisory only: it never grants or denies database access. The busy handler (section 3) keeps data safe.
- `playing` / `gig` in `harvesta.json` is what Crate reads for: pre-listen blocked in a gig, heavy jobs suspended while playing, self-update waiting (V2-127 back seat). This replaces reading the in-process atomic and answers service-design open item 2 (where `performance.flag` lives).
- Crate refuses all `crate.db` writes while a fresh `harvesta.json` says `gig` (the slice 14 rule, now across processes).
- Stale `gig` flag (Harvesta stopped mid-gig): Crate waits the 3 s, shows "Harvesta stopped unexpectedly", offers to fold `session.db` back in on the user's click, then unlocks writes.

## 5. subscribe()
- `subscribe()` on the handle: a background thread polls `PRAGMA data_version` on a read connection every **250 ms** (proposal; 1 s when the window is not focused). A change emits `Changed { rev }`.
- Subscribers re-query only what is on screen (visible rows, open playlist, open editor), keyed by `rev`; no full reload.
- A connection's own commits do not change its own `data_version`, so a writer does not wake itself.
- Idle cost: one cheap pragma per poll; no timers when nothing subscribes (existing design rule).

## 6. Edge cases to cover
1. Both apps start at once: whichever is first creates `live\`; schema migration runs once, under the write lock.
2. Different library versions after an update: an older app refuses a newer schema ("update <app>"); no downgrade, no write.
3. Process killed mid-write: WAL recovery on next open (the 50-kill harness already proves it); the flag goes stale in 3 s.
4. Clock changes: staleness uses a monotonic `beat` counter in the file plus file time, so a clock jump never makes a live app look stale for more than one cycle.
5. Antivirus or cloud sync locks `live\*.json`: the write failure is logged and the app keeps running. The other side treats "unknown" as playing for Crate's heavy jobs (safe side).
6. Library on a network or cloud path: refused for the shared live library (local disk only). V2-125's other-device library is read-only, with no flag and no write path.

## 7. What changes in code (for Dev to size)
- `combine-library`: per-role `busy_timeout`; flag writer and reader; `subscribe()`; mode readable from the flag. The in-process atomic stays for the app that owns the mode.
- Crate: read the flag; gate pre-listen and heavy jobs; the "Harvesta live" sign (already designed); busy and refused-write messages.
- Harvesta: write its flag and open the library as role Gig. That Harvesta change is V1+ REQ's to schedule.

## 8. Acceptance
1. **Two-process concurrency run, mini PC, 30 min:** a Harvesta stand-in (role Gig) writes at 5 Hz while Crate imports 10,000 records and a reader queries at 20 Hz. No deadlock, no lost acknowledged write, no gig write waits more than 50 ms.
2. **Kill harness:** 50 kills of each process in turn: the library opens, the flag goes stale within 3 s, no corruption.
3. **Gig lock:** with `harvesta.json` at `gig`, Crate pre-listen and every Crate write are refused; clean again 3 s after the flag goes silent.
4. **subscribe():** an edit in one app shows in the other within 500 ms (window focused).
5. Repeat 1 and 3 on the Yoga; report the CPU of the two pollers (target: negligible, no wake-ups beyond the two timers when idle).

## 9. Developer questions, answered (29 Nov, re-read as the DEV)
1. **Where is the library folder?** Default `C:\CrateLibrary` (ROADMAP 27 Nov, user confirmed). crate-record.md Q2 still says `Documents\Music\Crate Library\` (15 Nov); the 27 Nov decision wins and crate-record Q2 needs a note. Never hard-code either: every path below is the configured library folder.
2. **One connection or several?** The service owner holds one write connection, so one `busy_timeout` cannot serve every role. Answer: the owner sets the timeout per transaction (`PRAGMA busy_timeout` before each batch): Gig batches 50 ms, Prep 5 s, Background 250 ms. On a Gig timeout the rows go to `session.db` (section 3).
3. **Who writes `harvesta.json`?** Harvesta (V1+ REQ schedules it). Its `state` follows Harvesta's own performance mode: `gig` when performance mode is on, `playing` while any deck plays, `idle` otherwise. Crate only reads it.
4. **Is the live flag a lock?** No. It is advisory (section 4). Data safety comes only from SQLite locking and the busy handler.
5. **How does Crate know performance mode today?** It can't: `performance_mode` is an in-process atomic. Until the flag exists, Crate treats a missing or stale flag as `idle`, and the gig guard is not yet live across processes. This must be stated in the 0.0.2 release notes.
6. **subscribe() connection:** a dedicated read-only connection per subscriber, kept open (`data_version` is per connection, and a closed connection resets it). It is not one of the two service readers.
7. **Polling and idle cost:** the poller runs only while a window is open with a subscriber. Closing all windows stops the thread.
8. **Writes from one app seen by itself:** not a problem; the app re-queries its own edits by `rev`, so no echo loop.
9. **Stale-flag timing:** 3 s staleness is checked by the reader at each use, not by a timer. Clock source: the `beat` counter, with file time as a fallback only (section 6.4).
10. **Schema mismatch:** an app that finds a newer schema refuses to open and says so; it never migrates down (section 6.2).
11. **Tests:** the mini PC for concurrency and kill runs, through the build-slot wrapper; the Yoga for the timing numbers (section 8). Dev sizes; no test runs on a laptop the user did not assign.
12. **Not decided here:** how many subscribers a window may hold, and whether the poll is 250 ms or 1 s when unfocused. Both stay proposals until the Yoga numbers come back.
