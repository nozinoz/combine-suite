# Review triage, 2026-11-08 (on v0.5)

| # | Suspicion | Verdict | Reason |
|---|-----------|---------|--------|
| 4 | audio.rs `close()` engine_lost | CONFIRMED, fixed | When the callback held the engine past TAKE_WAIT (500 ms), `rt` stayed None and the callback later stored the engine back into a slot nobody read. Every later open then failed with "the engine is not here" until restart (no audio after a device change). Fix: `close()` keeps the slot (`lost_slot`); the next open fetches the engine back from it. Test: `an_engine_a_slow_callback_held_at_close_is_fetched_back_at_the_next_open`. |
| 5 | `supported_rates`/`probe_rate` open devices during play | DISCARDED | `probe_rate` runs once at startup; `supported_rates` only from the cached Audio Setup screen; both only query formats, no stream is opened. |
| 6 | device watcher race (list vs stream open) | DISCARDED | ASIO listing and open are serialised by ASIO_LOCK/asio_turn; the WASAPI format query is read-only and benign beside an open. |
| 7 | handle leak in `NiBus::open` | DISCARDED | Leaks one handle only if `Io::new` (event/alloc) fails; negligible, no effect on a set. |
| 8 | `identical()` reads whole large files | DISCARDED | datafolder.rs reads content only up to VERIFY_BYTES (4 MiB); larger files are compared by size only. |
| 9 | `close_main_window` wrong window | DISCARDED | Used only by Uninstall; matches another process's visible window titled "Harvesta PRO v", splash class excluded. |
