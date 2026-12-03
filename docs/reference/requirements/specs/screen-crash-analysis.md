# Does sound survive a screen crash? (B9, question 35)

16 Nov 2026. A read-only code analysis made for the main chat (V2.0 REQ) on branch `stage1a` (rc.61), by a subagent, with file and line evidence. **Nothing was run.** Treat it as a careful reading, not a test. Lines are today's (stage1a head, rc.61).

## Answer

**No.** Sound does not survive a crash of the screen today. Stage 1a does not change that, and stage 1b as planned does not either. The audio callback itself is already isolated from the screen. What kills the sound is that the screen *is* the process's main thread and owns the audio system.

| Case | Today (rc.61) | After 1a | After 1b as planned |
|---|---|---|---|
| Panic on the screen thread | sound stops (process ends) | same | same (the screen is still the main thread) |
| GPU device lost | probably the panic path (not verified) | same | same |
| Native crash (driver access violation) | report written, process ends | same | same |
| Hung screen (loop, not a panic) | audio keeps playing; no fader, X1 or MIDI reaches the engine; Windows shows "Not responding" | same | could improve if X1 and MIDI submit from their own threads (spec 5.3 "any thread may call"; 5.5 does not say where the X1 translation runs) |
| Closing the window | stops audio on purpose | same | same |

Stage 1a keeps the mirror, `Link` and `AudioSystem` inside `App` (stage1a-plan.md 0.2, 1.3, slice 6 (d)), so it changes nothing here. **Gate G6 must not claim this property.**

## Evidence

- **The screen is the main thread and owns audio.** `eframe::run_native` runs inside `main` (app/src/main.rs:338). `App` owns `audio_sys: AudioSystem` (app.rs:197, started at 410).
- **Other threads:** the audio supervisor (audio.rs:3131, own COM apartment and message pump 3134-3137); the health log (health.rs:259); the deck worker pool (workpool.rs:180); the X1 threads (x1.rs:2494, 2508); the MIDI thread (midi.rs:248); the driver's own callback thread.
- **The audio callback takes no lock.** `EngineSlot::render` works on atomics and wraps the engine in `catch_unwind` (rt.rs:594-621). An engine panic plays silence and the supervisor logs it (audio.rs:2423-2427).
- **Locks.** The screen holds the mirror `Arc<Mutex<Engine>>` for the whole frame (app.rs:2597-2598) with `.lock().unwrap()` (also 608, 659, 671). The audio side never takes that lock, so a screen dying while holding it poisons only the mirror. The health log lock skips quietly when poisoned (health.rs:222); the supervisor's status lock uses `if let Ok` (audio.rs:1825, 1951).
- **Controllers go through the screen.** The X1 and MIDI threads only send messages to the screen thread (x1.rs:2501, midi.rs:245). Only the screen sends changes to the audio side, through `Link::push` (app.rs:666, 2571).
- **Panic setting:** default unwind (no `panic` key in the root Cargo.toml lines 11-15 or in app/Cargo.toml). **Panic hook:** crash.rs:143-157 writes a report for named threads ("main" included), then calls the previous hook; it does not abort.
- **What a screen panic does:** winit catches it, drops the event handler and re-raises it (winit-0.30.13 event_loop.rs:423-425, runner.rs:122); `App` is dropped, so `AudioSystem::drop` runs `shutdown` and the supervisor stops (audio.rs:3208-3218) and closes the card (3148-3158); `main` unwinds and the process ends (`clean_exit` at main.rs:413 is skipped). Even without that, the process ending stops every thread.
- **A hang:** the callback and supervisor are independent of the screen and the watchdog watches only callback counts (audio.rs:2052-2064), so audio plays on. A full trash queue leaks rather than blocks (rt.rs:459-463). Nothing watches the screen's frames.
- **GPU device lost:** egui-wgpu 0.37 installs no device-lost handler; wgpu's default error handler is expected to panic on the screen thread (not verified).
- **Native crashes** go to `SetUnhandledExceptionFilter` (crash.rs:160-185), which writes a report and lets the process end.

## What it would take to give the property

**Option B: catch the panic inside the one process.** Size L before 1b, M after 1b.
- `AudioSystem`, the host and `Link`, and the controller threads move out of `App` to `main` or a static. A second thread runs the screen (winit `with_any_thread`) under `catch_unwind` and creates a new window after a panic.
- The mirror is rebuilt from the snapshot after a panic; 1b's replica does this naturally. Every `lock().unwrap()` on the mirror must stop re-panicking.
- Controllers must reach the engine without the screen thread.
- Limits: Rust panics only. It does nothing for native crashes or driver access violations. For a hang it can only abandon the stuck thread: its window ghosts and it keeps any lock it holds, so the audio side and controllers must take no lock the screen may hold.

**Option A: the screen in a second process.** Several L, after 1b. The only option that covers native crashes and hangs (the stuck screen is killed and restarted).
- Engine process: supervisor, audio, dispatcher, replica, controllers, track loading, the single-instance mutex and the crash reporter. Screen process: connects over shared-memory rings.
- What crosses: commands going down (needs `serde`; `combine-api` has none in 1a), snapshots up at frame rate, a full resync when the screen restarts, waveform and track data through shared memory or loaded again.
- Order: 1b's registry and replica as the only read model, then the wire protocol, then the split.
- Risks: about 1,600 screen reads of `&Engine`; session end (session_end.rs) and single.rs move to the engine process; one extra hop from mouse to sound.

## Proposed gate and test

**Gate (proposal):** "With N decks and effects playing, ending the screen (panic, hang, or killing the screen) leaves the audio callback running for 60 s. There are zero new late callbacks or callback gaps against the C5 baseline, and the controllers still change the sound."

**Test:** a `probe`-gated `--kill-ui-after S` with three variants:
- `panic`: a panic inside `ui()` while the mirror lock is held;
- `hang`: an endless loop holding the lock;
- `gpu`: a forced wgpu error.

During the run: the health log keeps showing callback counts rising; the `callback_gap` and `slow_callback` events stay empty (health.rs:298-299); the sound captured from a loopback output is continuous; a scripted X1 or MIDI fader move after the kill changes the level. Under Option A add a variant that kills the screen process and checks that it is relaunched and resyncs.

## Open question for Dev

Where the X1 and MIDI translation runs in 1b (spec 5.3 says any thread may call `submit`; 5.5 does not say). It decides whether the hang case improves in 1b.
