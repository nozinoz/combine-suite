# M6: scripting cost, Luau against Lua 5.4 — mini PC results (V2-M6)

This is measurement M6 of [experiments-and-measurements.md](experiments-and-measurements.md) (section 4).
- **Who and where:** DEV2, 14 Nov 2026, on the mini PC: Ryzen 9 8945HS, 28 GB, Windows 11, rustc stable windows-gnu, WinLibs g++ 16.2.0, no MSVC.
- **Status:** these numbers count only as step 0 (W0). The Yoga runs come later, in a window Packaging gives.
- **The program:** one Rust program built twice, `--features luau` and `--features lua54`, with mlua 0.10.5 (luau0-src 0.12.3, Luau 0.663; lua-src 547.0.0, Lua 5.4.7).
- **Code, raw output and versions:** outside the repo, in `C:\Claude\ArtCraft\v2-measure\m6-lua\` (`src\main.rs`, `results\*.txt`, `SOURCES.txt`).
- **How it ran:** every run at below-normal priority, with three runs per setting for the quick tests and one 10-minute load run per engine.

## 1. Verdict on the mini PC

**Luau passes every check.** Lua 5.4 passes every speed and cost check too. Its sandbox is the weak point, as the report expected: the hand-built one had three holes, and only the probes found them (section 3). **Keep Luau.** Two things to confirm on the Yoga: the load test on an idle machine, and the build with the Yoga's own toolchain, if it has one.

| Check (proposed pass) | Luau | Lua 5.4 |
|---|---|---|
| **Build** from clean (under 10 min) | **pass**: 48 s, including the Luau C++ VM, built with WinLibs g++ (no MSVC needed) | **pass**: 19 s |
| **Handler** at 1,000 events/s (p99 under 0.2 ms, max under 2 ms, under 2% of a core) | **pass**: own CPU p99 4.2 µs, max 121 µs; 0.8% of a core | **pass**: p99 4.1 µs, max 421 µs; 1.05% of a core |
| **Start-up** (under 5 ms per script at p99) | **pass**: p99 0.18–0.29 ms (x50) | **pass**: p99 0.16–0.21 ms |
| **Memory** (under 2 MB per state; no growth in 10 min) | **pass**: 476 KB per state (used_memory); about 400–480 KB private bytes each; no growth in 10 min | **pass**: 40 KB per state; about 45–55 KB private; +2 KB in 10 min (8 states) |
| **Runaway script** (stopped within 10 ms of the budget) | **pass**: stopped 0.01–0.13 ms after the 10 ms budget (interrupt) | **pass**: 0.01–0.05 ms after it (hook every 1,000 instructions) |
| **Sandbox** (all probes fail on Luau) | **pass**: all 22 probes blocked. `getfenv` and `setfenv` exist, but only reach the script's own environment, and nothing is reached through them | 22 of 22 blocked, but only after three fixes to the hand-built sandbox (section 3) |
| **Panic** (does not take down the audio engine) | **pass with the default `panic = "unwind"`**: a panic in a Rust callback comes back to the caller, `catch_unwind` holds it, and the state still works. **With `panic = "abort"` it ends the whole process** | same as Luau |

## 2. The numbers

All times are min / median / p99 / max over the runs.

| Measure | Luau | Lua 5.4 |
|---|---|---|
| Start-up, one state + sandbox + compile + run of a 48-line mapping script, x50 | 0.113 / 0.14–0.16 / 0.18–0.28 / 0.28 ms | 0.114 / 0.134–0.137 / 0.16–0.21 / 0.21 ms |
| Rust to script, `add(a, b)`, 1,000,000 calls | 33–40 ns per call | 34–35 ns per call |
| Script to Rust, `send(cmd, value)` | 23–25 ns per call (20–22 over an empty loop step) | 30–38 ns (26–34) |
| Load: 1,000 events/s for 10 min, each to all 8 scripts (8,000 handler calls/s; each reads state twice and sends 1–2 commands) | Handler own CPU: 0.30 / 0.81 / 4.2 / 121 µs. Wall clock p99 4.8 µs, max 642 ms (OS pre-emption, see 4) | Own CPU: 0.30 / 1.10 / 4.1 / 421 µs. Wall p99 4.7 µs, max 0.77 ms |
| Load: CPU of one core, handlers only | 0.8% (own CPU) | 1.05% |
| Memory per state | 476 KB used; 400–480 KB private | 40 KB used; 45–55 KB private |
| Memory growth in 10 min (8 states) | none (3,936 KB used, start and end) | 323 KB to 325 KB used |
| Allocation-heavy call (600 tables, 200 strings), GC included, 5,000 calls | 0.009 / 0.011 / 0.033 / 0.11–0.53 ms | 0.038 / 0.065–0.070 / 0.10–0.14 / 0.46–0.64 ms |
| A full collection | 0.016–0.027 ms | 0.020–0.025 ms |
| Runaway `while true do end`: how long after the 10 ms budget it was stopped | 0.008 / 0.014–0.024 / 0.11–0.13 / 0.13 ms | 0.008 / 0.016–0.021 / 0.04–0.05 / 0.05 ms |

**Luau's state is about 12 times bigger.** It is about 476 KB against 40 KB, almost all of it in what `sandbox(true)` sets up. It is still a quarter of the 2 MB limit. At 50 scripts it is about 24 MB in total; that's fine on the Yoga, but worth knowing if every controller and module gets its own state.

## 3. Sandbox: what the probes found

The probes: `io`, reading a file, `os.execute`, `os.remove`, `require`, `package.loadlib`, `dofile`, `loadfile`, `string.dump`, loading bytecode, `debug`, replacing a built-in function, changing a library, changing `math`, `getfenv`, `setfenv`, `getfenv` reaching `io`, `getfenv` changing a library, `setfenv` escaping to a new environment, strings' shared metatable, the string library through a string, `collectgarbage("stop")`, and a raw global write.

- **Luau** (`lua.sandbox(true)`): every probe is blocked. Libraries and built-ins are read-only, there are no io, os.execute, debug or bytecode loaders, and the strings' metatable is read-only. `getfenv` and `setfenv` are present (Luau keeps them, deprecated), but they reach only the script's own sandboxed environment: neither reaches `io`, and neither can change a library.
- **Lua 5.4, hand-built sandbox.** Removing `io`, `os` (except clock, time and date), `package`, `require`, `dofile`, `loadfile`, `debug` and `string.dump` was not enough. Three holes were found, and each was fixed and probed again:
  1. **A built-in could be replaced** (`print = nil`). A metatable's `__newindex` on `_G` only fires for names that are absent. Fix: `_G` becomes an empty table over a locked base.
  2. **`rawset(_G, ...)` wrote past the lock.** Fix: remove `rawset`.
  3. **Strings' shared metatable was writable.** `getmetatable('').__index` is the real string library, so one script could change every script's string methods. Fix: point it at the locked copy and hide the metatable.

  With these fixes all 22 probes are blocked. But this sandbox is code of our own, so every Lua upgrade or new probe can open another hole. That is the report's reason for Luau, now shown.

## 4. Why the wall-clock maximum is not the script

- **What happened.** In the first 10-minute runs, the handler's wall-clock maximum reached 0.8–2.6 s, and tens of thousands of events started late. The mini PC was not idle: about 20–30% CPU, from other sessions' compiles. The test runs at below-normal priority, as the rules require, so Windows simply did not run it for long stretches.
- **What was added.** The program now also records each handler's own CPU time (the thread's cycle count). In the second runs, the handler's own CPU maximum was 121 µs (Luau) and 421 µs (Lua 5.4), while its wall-clock maximum was 642 ms in one run: 258 handlers were pre-empted for more than 1 ms.
- **What it means.** The engine cost is small. The tail is scheduling. On the Yoga the run must be at a normal priority with nothing else running, or the same thing will be measured. It also confirms the design point: **scripts never run on the audio thread.** They run on a thread whose priority is chosen for them.

## 5. What the build needs

- **Luau builds with MinGW g++ on Windows.** This was the report's biggest named risk. mlua's `luau` feature compiles Luau's C++ with the `cc` crate and the toolchain on the PATH (WinLibs g++ 16.2.0 here), in 48 s from clean, with no MSVC. It is the same toolchain Harvesta 1 already uses.
- **Panic setting.** Keep `panic = "unwind"` in the release profile of any program that hosts scripts, and wrap each script call so a panic is caught (mlua hands a callback's panic back to the caller). With `panic = "abort"`, a bug in one Rust callback ends the whole process, audio included. Harvesta 1's release profile is the default (unwind) today. If stage 1 chooses abort for the engine, scripts must run in a separate process.

## 6. Still to do

- **The Yoga run**, about 1.5 h, unattended (Y1 window):
  - the two 10-minute load runs, at normal priority with nothing else running;
  - the quick tests, three times each;
  - the build, if the Yoga has a toolchain (otherwise the mini PC's exe is copied, which is not installing anything).
  - The program and the commands are the same as here.
- **The command list's real shape.** The handler here does two state reads and one or two sends. Once stage 1's command list exists, run M6 again with real commands, for the true cost of a send.

## 7. Yoga run (X1 Yoga i7-8550U, 16 Nov 2026 16:02 to 16:23, run by the E1/E2 experiments chat)

Same exes as section 1, copied (not built) to `C:\v2-measure\m6` on the Yoga; the Luau exe also needs three MinGW runtime DLLs (libstdc++-6, libgcc_s_seh-1, libwinpthread-1), copied beside it, nothing installed. The program sets itself to below normal; the runner set each process to **Normal priority** a moment after start, with nothing else running (Harvesta closed). Quick tests three times each; one 10-minute load run per engine. Raw files: `v2-measure\m6-lua\results\yoga`.
- **Verdict: Luau and Lua 5.4 both pass every check on the Yoga; "keep Luau" stands, and the load-test caveat is closed.**
- Load, 1,000 events/s to 8 scripts each (4.8 million handler calls), 10 minutes: handler wall clock **Luau median 0.5 µs, p99 1.8 µs, max 1.0 ms**; Lua 5.4 median 0.7, p99 2.4, max 0.62 ms. Own CPU p99 1.7 and 2.2 µs. 0 handlers pre-empted by more than 1 ms. Handler work 0.8 % of one core for both. Events started more than 1 ms late: Luau 31 of 600,000 (worst 15.9 ms), Lua 5.4 53 (worst 21.6 ms): this is OS scheduling of the spinning wait loop, not script cost. Memory flat (Luau 8 states 3,936 KB start and end; Lua 5.4 320 KB).
- Quick tests (three runs, all steady): start-up of one state + sandbox + compile + run x50: Luau 0.29 ms each (total 14.6 to 20.0 ms), Lua 5.4 0.26 ms (13.0 ms). Rust to script call 59 to 61 ns (Luau) against 54 to 57 ns (Lua 5.4); script to Rust send 52 to 55 ns against 54 ns. State memory 476 KB (Luau) against 40 KB (Lua 5.4); 50 states add about 24 MB private bytes (Luau) against 2.4 MB. GC: allocation-heavy call mean 0.027 ms (Luau) against 0.12 ms (Lua 5.4); full collection 0.04 to 0.09 ms against 0.07 to 0.18 ms; a runaway script is stopped within 0.2 ms of its 10 ms budget (both).
- Sandbox: all 23 probes the same as on the mini PC for Luau (`getfenv` and `setfenv` present but contained); the panic test again shows a callback panic is caught and the state stays usable.
- Not done: a build with the Yoga's own toolchain (the Yoga has none; the mini PC exes were copied); the run with real stage 1 commands.
