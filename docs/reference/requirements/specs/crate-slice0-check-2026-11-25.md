# Crate stage 4, slice 0: what stage 3 left open (check of 25 Nov 2026)

DEV3, desk and mini PC only. Read: crate-stage4-plan.md s1, crate-record.md 8.1 and the Built/Measured sections. Tests run through the build slot (`cargo test --release --offline`, Crate crates only, no app suite, no build ordered). Synthetic data only; no music or user library opened. No Crate code written, no code branch touched.

**Where the code is:** standalone crates in `C:\Claude\ArtCraft\v2-measure\<crate>\` (c1, c2, c4, c5, c6, c7, c10, c11). That folder is NOT a git repo: there is no branch or commit for any item. It is also not in the Harvesta repo.

**Code home, resolved 25 Nov (user: "q2. yes. two private repos."):** `nozinoz/combine` (private, shared parts; first commit cb5d7a3 moves these trial crates into `trials/library`, source and result notes only — build output, databases, third-party binaries and every data/input folder left out of git) and `nozinoz/crate` (private, README only), local at `C:\Claude\Combine\code\combine` and `\crate`. `v2-measure` stays untouched. Slice 1's own proving and build move into these repos; `nozinoz/crate` depends on `nozinoz/combine`'s shared parts once they are proven (crate-stage4-plan.md, "Harvesta 1.2 critical path").

## Checklist

| Task | Code exists | Where / commit | Tests today | Results file | Missing (size) |
|---|---|---|---|---|---|
| T1 storage spike (C1) | yes | v2-measure\c1-crate-storage, no commit | no unit tests; it is a measurement program (not re-run) | crate-storage-spike-results.md (+ Yoga section 7, 16 Nov) | Yoga open straight after a restart (Yoga not restarted; waiting on the user). S |
| T2 library service thread, message API, roles, change detection, performance-mode signal | **no** | none | none | none | Whole task. M (plan: slice 1 grows ~1 week if not built first) |
| T3 schema 1 + migration framework (C4) | yes | c4-crate-schema, no commit | **11 pass / 0 fail** | crate-schema-t3-results.md | none for the gate |
| T4 identity (C5) | yes | c5-crate-identity, no commit | **10 pass / 0 fail** | crate-identity-t4-results.md | Yoga cold-disk run after a restart (waiting); relink steps 3 to 5 and live folder watcher (that is T5, slice 3; `watch.rs` is 25 lines, a stat helper only). S for the Yoga run |
| T6 facts, search, FTS (C6 covers the query grammar and nested smart playlists) | partly | c6-crate-query, no commit | **11 pass / 0 fail** | crate-query-c6-results.md | Tag reader, effective values and edit tracking, analysis blob store, summary columns not built (only query side). M |
| T7 shared performance data, cp1 (C7) | yes | c7-crate-perfdata, no commit | **11 pass / 0 fail** | crate-perfdata-c7-results.md | rekordbox/Serato/VirtualDJ/Mixxx offsets stay unverified; MP3 test set per app. S, later |
| T8 sections | **tables only** | section, section_registry, section_history tables in c4 schema | covered by the c4 schema test | in the T3 results | Registry logic, envelope, unknown-preservation, summaries, state handling. S |
| T9 backups and restore | **partly** | c4 `backup()` / `newest_backup_at_most()` (migration backup only) | covered by c4 tests | in the T3 results | Online backup, manifest, retention, second location, restore with undo backup, free-space check. M |
| T12 Harvesta 1 reader + dry run (C2) | yes | c2-library-reader (one 910-line main.rs), no commit | no unit tests; run logs in out-*.log (not re-run: it reads a real data folder) | crate-v1-reader-results.md | Larger real library, AIFF/M4A sample rates, covers. S |
| T13 Harvesta 1 migration commit, re-run merge, harvesta1 exporter, no-loss proof (C9) | **no** | none | none | none (C9 is only a decision line in crate-record.md) | Whole task. M |
| T22 scale and soak harness | partly | c1 spike (100,000 synthetic songs, kill tests, priority test) | not re-run | crate-storage-spike-results.md (kill.txt, prio.txt in results) | Not wired as a nightly build job; no 100,000-song run on the Yoga with library service kill test. S |

Test totals today: c4 11/0, c5 10/0, c6 11/0, c7 11/0 (all pass, release). c1, c2 have no unit tests.

## C results (C1 to C9)

C1 filed. C2 filed. C4, C5, C6, C7 filed. **C3, C8 and C9 have no results file and no definition in the planning docs under those names** (the ROADMAP C3 is an unrelated rejected feature). By the plan's own mapping they are: C3 probably T2 or T3-adjacent (not built), C8 unknown (T8 sections?), C9 = T13 (not built). Strategy or V2.0 REQ should say what C3 and C8 were meant to be. C10 (Serato bench) and C11 (rekordbox bench) are filed (v2-c10-results.md, v2-c11-results.md) and belong to slices 6 and 7, not slice 0.

## Waiting on the Yoga / the user (not done here)

1. C1 open straight after a restart (needs a Yoga restart; Yoga rule: no restart without the user's word).
2. C5 cold-disk identity run after a restart.
3. 100,000-song library open on the Yoga with a kill test of the library service (needs T2).
4. ~~Q1, Q2, Q5, Q8 answers (block slice 1 per the plan).~~ **Correction, 25 Nov (V2.0 REQ):** all four were already answered 15 Nov (ROADMAP register, "Crate questions" row) — Q1 one library per laptop, Q2 Documents\Music\Crate Library, Q5 needed before slice 4 not slice 1, Q8 payload-hash identity. Nothing here blocks slice 1; crate-stage4-plan.md section 3 corrected to match (commit eb04adf). The code home is the only open item.

## Slice 1 would need first

1. ~~**A home for the code** (S, 0.5 day): a Crate repo or a folder in the planning/code repo; the c4, c5, c6, c7 crates moved into one workspace with a commit history. Today they have none.~~ **Resolved 25 Nov:** `nozinoz/combine` and `nozinoz/crate` (private repos, see the correction above).
2. **T2 library service** (M, plan says about 1 week): thread, message API, reader/writer roles, data_version change detection, performance-mode signal. Blocks slice 1 and slice 8.
3. **T9 full backups** (M): D10 requires a backup before every import.
4. **T6 remainder** (tag reader, summary columns, FTS filled) (M).
5. **T8 section logic** (S) and **T4 background hasher wiring** (S).
6. ~~Q1, Q2, Q8 answered; Q5 (Traktor calibration export) for fidelity.~~ All four answered 15 Nov; nothing left to ask on this list (see item 4 above).

Rough cost before the slice's own L: about 3 to 4 weeks of the plan's sizing (T2 + T9 + T6 rest + T8 + home), parallelisable in pairs (T2 and T9 touch different files). The Traktor streaming reader, window shell and adapter framework are the slice itself.
