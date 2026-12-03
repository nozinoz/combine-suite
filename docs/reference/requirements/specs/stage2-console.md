# Stage 2: the first Combine Console window, the overload meter and the flight recorder

Build specification, draft, 16 Nov 2026. Paper only: no code changed, nothing run, nothing committed. Written for Dev and Packaging, so that stage 2 can start the day stage 1 passes its gate. Owner: main chat (V2.0 REQ). Names as in [NAMES-v2.md](../NAMES-v2.md).

**The stage, from ROADMAP.md (stage table, tranche v2):** "A second screen that only watches: the first Combine Console window. An overload meter and a flight recorder (the last minute of commands and timings kept on any glitch)." Items V2-066 (start) and V2-053. You end up with "the engine visible on a second monitor". Gate: "Both screens agree for an hour". Size in the roadmap: M.

**Sources (short names).** ROADMAP = ROADMAP.md (stage table, "Main chat and the bench gate", decisions register, "Placed 13 Nov: the Combine API and Combine Assist"). ARCH = ARCHITECTURE-platform.md (rewritten 15 Nov). PR = specs/protocols-v2.md (P1, P2, P3 4.4a, P5, P8 7A, constraints L1 to L18). S1 = specs/stage1-engine-and-api.md. S1A = specs/stage1a-plan.md. S1R = specs/stage1-review.md. DA = specs/delivery-approach.md. DS = specs/design-system-note.md. EXP = specs/experiments-results.md. BL2 = BACKLOG-v2.md (V2-053, V2-066, V2-090, V2-091, V2-093). MOD = MODULES-v2.md. IR = IDEAS-REGISTER.md. Sketch = reference/design/console.png. Code: read-only, branch v0.5, `app/src` as today (health.rs, frameprof.rs, crash.rs, soak.rs, rt.rs, workpool.rs, witness.rs).

**Marks.** **Decided** = the user's decision or a result accepted by the main chat, with the source. **Proposed** = my design here, or an earlier proposal not yet accepted; Dev has not confirmed it. **Open** = needs an answer; section 8 gives a recommendation for each. Everything in a Rust-like block is proposed; field names are illustrative. Sizes: S = about 3 days, M = 1 to 2 weeks, L = several weeks. Dev has not sized anything.

---

## 0. The stage in ten lines

1. Stage 2 adds one new window, the **Combine Console**, that shows the engine's state on a second monitor. It **watches only**. Nothing on it changes the sound.
2. It adds an **overload meter**: a live flag, a count and a busy figure for the audio callback, shown in Harvesta and in the Console.
3. It adds a **flight recorder**: fixed rings, written without allocating, that hold the last minute of commands, block timings, memory and device events. On any glitch, the rings are written to a file.
4. The Console is an **ordinary client** of the engine. It talks through the first local door (a named pipe), with the `observe` scope only (PR P2 3.3, P5; L1).
5. That means stage 2 also builds the minimum of V2-090 and V2-091: the pipe door, pairing, scopes, the Gig mode policy and the audit log. The roadmap places them in stage 2 (ROADMAP, "Placed 13 Nov").
6. Ableton Link (task T11) also lands in stage 2, with its 3 ms test in the stage 2 gate. **Decided 16 Nov (user), U3.**
7. Proposed process model: the Console is its **own small program**, linked only to `combine-api`, in a second process (section 5).
8. Most of what the flight recorder needs exists today in `health.rs` (per-second counters, gap and slow-callback records), `frameprof.rs` (slow screen frames) and `crash.rs` (offline crash reports). Stage 2 adds the per-block detail and the dump.
9. The gate "both screens agree for an hour" becomes a measured comparison of what each screen drew against what the engine held at that sample (section 7).
10. My slice sizes add up to about **L, not M**: about 7 to 9 weeks on the critical path with two developers (section 6). Dev should re-size before stage 2 is promised.

---

## 1. Goal and scope

### 1.1 Goal

Make the engine's health visible while it plays, and keep the evidence when it goes wrong. A DJ sees at a glance whether the laptop is coping. After a glitch, Dev and Packaging can see exactly what ran, what arrived and how long each block took in the minute before it.

It is also the first proof of three backbone promises, long before v3 needs them (ROADMAP, "What this order is betting on", item 4):
- every screen is a client (L1);
- several readers can watch one engine (PR O7, a v3 dependency);
- a door adds framing only, never meaning (L7), and pairing and scopes exist before any network door (L8).

### 1.2 In scope

| Item | What stage 2 builds | Source | Status |
|---|---|---|---|
| V2-066 (start) | The first Console window: one strip per deck, the main channel, a top bar, a health panel. Watch-only | ROADMAP stage 2; ARCH seam 3 ("watch-only second screen (stage 2)") | Scope decided by the roadmap; layout proposed |
| V2-053 | The overload meter and the flight recorder | ROADMAP stage 2; PR 3.8 ("Decided: the overload meter and flight recorder belong to stage 2") | Decided placement; design proposed |
| V2-090 (the part the Console needs) | The named pipe door, JSON-RPC 2.0, `Hello`, `Manifest`, `Ask`, `Watch`, pairing | ROADMAP "Placed 13 Nov"; PR 6.2 | Proposed |
| V2-091 (the part stage 2 needs) | Scopes enforced, the Gig mode policy in the dispatcher, the audit log | ROADMAP "Placed 13 Nov"; S1 7.7 ("stage 2 only has to replace it") | Proposed. One switch, "Gig mode": **decided 16 Nov (user), U4** |
| Snapshot fan-out | A second stage on the host that gives every reader the newest snapshot | PR 3.3 and O7; S1R D2 note | Proposed |
| Link clock (T11) | `rusty_link` with a shim, switchable, off by default; the 3 ms alignment test | PR 2.5; S1 6.3 and T11; IR-089, IR-090 | Stage: **decided 16 Nov (user), U3**. Design proposed |
| API 1.0 | The manifest marked 1.0 and "stable" at the stage 2 gate | PR 1.4 and O5 | Proposed, team decision (recommended as written) |

### 1.3 Out of scope

- **Any control from the Console.** No faders, knobs, mute, solo or cue buttons that act, no insert editing, no routing. That is the full desk, stage 7 (ROADMAP; ARCH seam 3).
- Sends, return channels and buses. They need the block graph (stage 5).
- The mastering chain, loudness metering and offline mastering (stage 7, HV-090).
- Strips for the drum machine, sampler and decks E to H (stage 5). The strip list is built to hold them.
- Per-block budgets, the parameter-storm throttle and bypass or mute of a slow block (stage 5, PR 4.4a). Stage 2 reserves the fields only.
- The localhost WebSocket door, loopback OSC and script bindings (proposed: later, see section 8 item 5; OSC is stage 5).
- Combine Assist (after stage 4, V2-093). Stage 2 fixes the dump format so Assist can read it later.
- Anything over the network (v3, P7). No network door opens. Link code runs only when switched on (L17).
- A dump viewer beyond a list of dumps. Replaying a dump through the offline host is a later tool (section 8 item 17).
- Any change to Harvesta 1.x. Stage 2 is built on the Harvesta 2 line only (ROADMAP "How the bench works").
- Sending a dump anywhere. Nothing leaves the laptop (section 4.8).

---

## 2. The Console window

### 2.1 What it shows

The layout follows the 13 Nov sketch (reference/design/console.png), cut down to what the engine has in stage 2. Screen design is still paused until build time; tokens and components are not (DS, U1 decided 16 Nov). So the layout below is **proposed**, and the user looks at it at the start of slice 7 before it is built.

**Top bar** (left to right, as in the sketch):

| Field | From | Note |
|---|---|---|
| Title "Combine Console", and "watching" | Fixed | Makes the watch-only state plain |
| Tempo, bar and beat | Snapshot `clock` | |
| Clock | Snapshot `clock` | Which deck or the Master Clock leads. With T11 on: Link peers and phase |
| Gig mode | Policy state | On or off. The Console shows it; it cannot change it |
| Record | Recorder status | On or off, elapsed time |
| Cores | Health | The audio callback's busy ratio, and each HV-094 worker's state (proposed fields, 4.3) |
| Sound card | Snapshot `devices`, `outputs` | Name, host (ASIO or WASAPI), rate, buffer, each output's delay in frames |
| Connection | The door | Connected, API version, how old the newest snapshot is (ms) |

**Strips.** One per deck, from the snapshot's deck list (4 in v2's first stages; the list holds 8, PR 3.4). Each strip shows, read-only:
- the deck letter and deck type (track, stems, Remix, live input), coloured from the tokens;
- what is loaded (title only; never a file path), playing or stopped, position, beat and bar, BPM, key lock, sync;
- an "inserts" list as plain labels: the effect units assigned to the deck, stems on, filter on;
- gain, EQ and filter positions as read-only knobs; the channel fader position;
- the deck's level meter (`lv`, from the snapshot), cue on or off, crossfader side;
- the output route: "Main" in internal mixing, "DB2 ch N" in external mixing.

**Main channel:** master volume, the master meter, the limiter's gain reduction (`lim_min_gain` today), the recorder, and the mixing mode. In external mode it shows the sketch's note: the room sound is mixed on the DB2.

**Health panel** (new; not in the sketch): the overload meter (section 3), the counts (late, gaps, stalls, stream errors, caught panics, dropped samples, leaked objects), a 60-second graph of the busy ratio, memory (section 4.3), the frame rates of Harvesta's screen and the Console, the command rate, and the list of flight recorder dumps (time, trigger, size).

**Not shown** (they belong to later stages): sends, returns, the mastering chain, LUFS, the "+ add" slots, M, S and CUE as working buttons, "Master a recording offline". The sketch's strips for deck E, the sampler and the returns are left out until their stage.

**Strips draw themselves** (ARCH seam 3, proposed). Each strip is built from manifest state paths (`deck.*`, `engine.*`), not hand-placed fields. A new state path with a known unit shows up as a read-only row without Console code changes. This is the seed of stage 5's "panels drawn from a block's control list".

### 2.2 The look

Proposed. Every element is a component from DS, built from the token table and nothing else:
- panels square, PANEL fill, DIVIDER lines, 2 px gaps;
- the strip header colours from the tokens (ACCENT for track decks, STEM for stems, GOLD for deck letters);
- meters in the meter pattern (green, then yellow; REC lit while the overload flag is set, DS "Overload meter");
- knobs and faders drawn in their normal look but in a read-only state: no hover change, no cursor change, no drag;
- text in Segoe UI Semibold at the 0.93 scale, the same nominal sizes as Harvesta (DS "Type tokens").

The tokens come from `tokens.json` once it exists (DS, P8 kind `harvesta.tokens`). Until then the Console reads the same constants Harvesta uses, through `combine-api` or a small shared crate, never a copy (proposed).

### 2.3 Second-monitor behaviour (proposed)

| Situation | Behaviour |
|---|---|
| Two monitors at start | The Console opens on the monitor that is not Harvesta's, at the last size and place used on that monitor arrangement. A setting picks a plain window or borderless full screen |
| One monitor | It opens as a normal window. It never covers Harvesta on first open and never starts full screen |
| Focus | The Console never takes keyboard focus on its own: it opens without activating and never brings itself forward on an update. The X1, MIDI and keyboard stay with Harvesta |
| The second monitor is unplugged | Windows moves the window. The Console then puts itself on the main monitor behind Harvesta, not on top, and goes back when the monitor returns |
| Different display scale per monitor | Per-monitor DPI awareness; sizes follow the token sizes at that scale |
| Harvesta not running | The Console shows "waiting for the engine" and tries again every second |
| Harvesta closes or restarts | The Console shows "engine gone", greys its strips (no stale values shown as live), and reconnects when the engine is back |
| The Console closes or crashes | Nothing happens to the sound or to Harvesta. The engine drops the subscription |
| How it starts | From Harvesta (a menu entry, and a setting "open the Console with Harvesta"), or on its own |
| Frame rate | Capped at 30 frames a second (proposed), half of Harvesta's, to spare the Yoga |

Window place and size are saved in the Console's own settings file (proposed new P8 kind `combine.console`, written by the Console only; section 8 item 13).

### 2.4 Watches only

The Console has no control in stage 2. Three layers make that true, not just likely (proposed):
1. **Scope.** The Console asks for and holds `observe` only. The engine refuses any `do` from an `observe` client with `NotPermitted` (PR 1.3, 6.3).
2. **Code.** The Console's client type has `ask`, `watch` and `unwatch`, and no `do` method. A test checks the Console binary links no command-submitting call.
3. **Screen.** Controls are drawn as displays. Clicking them does nothing and shows nothing.

Window actions (move, resize, full screen, scroll the dump list) are not engine control and are allowed. A "mark this moment" button is left off the Console in stage 2 (section 8 item 12).

---

## 3. The overload meter

### 3.1 What is measured

Today's code already counts most of it. `health::Stats` is updated by the audio callback with atomics only (health.rs). `EngineSlot` counts caught panics (rt.rs 596 to 601). `workpool` keeps the audio thread's waits for worker jobs. Stage 1a moves the counters into the engine's `diag` module and the log thread into `combine-io` (S1 4.2; S1A). Stage 2 puts them into the snapshot's `Health` (PR 3.4) and draws them.

| Measure | Definition | Today |
|---|---|---|
| Busy ratio | Callback time divided by the block period. Shown two ways: smoothed (about 300 ms) and the worst block in the last second | `busy_sum_ns`, `busy_max_ns` per second |
| Late callback | A callback that ran longer than its block period | `late` |
| Gap | A callback that started more than 1.5 periods after the one before. This is the count the 3-hour soak is judged on | `gaps_short` ("gaps_15") |
| Long gap, slow callback | Over 30 ms between starts; over 20 ms inside one callback. Logged with processors, cycles and priority (HV-032) | `long_gaps`, `slow_callbacks` |
| Device trouble | Stream error, xrun, a stall found by the supervisor's watchdog, a reopen | `stream_errors`, `xruns`, `stalls` |
| Caught panic | A callback that panicked, played silence and carried on (PR 2.7 panic rule) | `EngineSlot::panics` |
| Data loss | Samples that did not fit a ring; replaced objects leaked because the trash queue was full; a command refused with `Busy` | `dropped`, `leaked`; `Busy` from stage 1 |
| Worker waits | The audio thread's longest wait for a worker job already running, and waits over 5 ms | `workpool::take_waits` |
| Screen | Harvesta's frame rate; frames whose code took over 80 ms; waits over 250 ms between frames | frameprof `slow_frame`, `frame_gap` |

### 3.2 Thresholds (proposed)

| State | Rule | Shown as |
|---|---|---|
| OK | Busy ratio under 50 % of the period | Green bar |
| Busy | Busy ratio at or over 50 %. This is the Yoga budget: "audio callback under 50 % of its budget" (decided, HV-086; DA 4) | Yellow bar (the meter's own yellow, not amber, so it is never confused with a block's amber "parameter storm" dot) |
| Overload | Any late callback, gap, device trouble, caught panic or data loss | The flag: REC lit (DS). It clears **500 ms** after the last overload (IR-048; PR 3.4) |

- The count goes up once per overload block and never resets during a run. The Console also shows "last overload N s ago", so a 500 ms flag cannot be missed on a second monitor.
- The long-gap (30 ms) and slow-callback (20 ms) lines stay in the health log as today. They are not separate meter states.
- The thresholds are the same in and out of Gig mode, so a gig run and a soak are comparable.
- Busy alone never writes a dump. Overload does (section 4.5).

### 3.3 Storm or too slow (from P3)

P3's rule 5 tells a **parameter storm** (an overrun in a block that carried parameter events, while the same block without events is within budget) from a **block too slow** (overruns without parameter events, in 3 of the last 8 blocks). A storm only throttles that block's parameters; a slow block is bypassed or muted (PR 4.4a).

Stage 2 has no blocks yet, so it does not act on either. It does two things now (proposed):
1. **Reserve the fields.** `Health.block_budget` exists, with `BudgetState` (Ok, ParamStorm, TooSlow), and stays an empty list until stage 5. The Console's strip has a place for the block dot (amber FILTER for a storm, REC for too slow, DS).
2. **Apply the same test to the whole engine, as a report only.** Each block's timing record says how many commands and prepared payloads (a new track, a cue list, an effect instance) the audio thread applied in that block. A late block is then labelled:
   - **"late with a burst"**: it applied commands or a payload, and the 8 blocks before it without any were within budget;
   - **"late, too slow"**: late in at least 3 of the last 8 blocks with no commands applied.

   The label goes into the dump and the Console's health panel. It takes no action. It answers the question HV-086's failed hour raised: were the late callbacks at track loads (a burst) or steady (too slow)? (ROADMAP outcomes, 15 Nov: "79 late, worst 26.6 ms ... mostly at track loads".)

In stage 5 the same test runs per block instance and drives P3's throttle and bypass. Stage 2's whole-engine label stays as a summary.

### 3.4 Gig mode and the meter

Gig mode is one switch: perform mode and the gig lock are the same (**decided 16 Nov (user), U4**). In Gig mode the engine refuses every non-`gig_safe` command and all `library` and `admin` commands, from every client (PR 6.6). For the meter and the recorder (proposed):

| Point | In Gig mode |
|---|---|
| The meter | Always on. It cannot be switched off in Gig mode |
| Alerts | No dialogs, banners or sounds. The flag and the count only, so nothing interrupts a set |
| Thresholds | Unchanged |
| Flight recorder dumps | Still written: the evidence matters most at a gig. Written at idle priority (4.6) |
| Old dumps | Never deleted during Gig mode. Clean-up waits for Gig mode off (4.7) |
| The Console | Allowed: `observe` is gig-safe. But a new client cannot be paired in Gig mode (pairing is `admin`), so the Console must be paired before |
| Combine Assist | Refused in Gig mode (decided 16 Nov, U5 (a); BL2 V2-093). Not built in stage 2 |
| Manual mark | Allowed. It writes a diagnostic file and changes no engine state |

---

## 4. The flight recorder

### 4.1 What exists today, and what is missing

| Today (read in the code) | What it gives | What it lacks |
|---|---|---|
| health.rs: one JSON line a second to `logs/health-*.jsonl`, plus event lines | Per-second counts, the worst callback each second, and the context of the worst gap or slow callback (processors, cycles, priority, QPC) | No per-block record. No command contents. One second is about 94 blocks, so the minute before a glitch is a blur |
| health.rs `event()` | Free-text events from about 180 call sites (device_watch, stream_gap, reopen_failed, asio_driver, track_load_failed ...) | Takes a lock, builds strings and sends on a channel, so it is not safe on the audio thread (S1R M10). Some details include file paths |
| crash.rs: offline crash reports, each ending with the last 200 health-log lines | A record of panics, Windows exceptions and unclean exits | Nothing about the blocks or commands before the crash |
| frameprof.rs: `slow_frame` (code over 80 ms) and `frame_gap` (over 250 ms) | Where a slow screen frame spent its time | Logged only; not tied to the audio record |
| rt.rs: commands applied counter, queue backlog, `dropped`, `leaked`, caught panics | Totals | No record of which command arrived when |
| workpool.rs: waits for jobs | Longest wait and waits over 5 ms | Not per block |
| soak.rs, witness.rs | The 3-hour set and the HV-032 witnesses | Soak-only tools |

The flight recorder builds on these, keeps them as they are (S1 5.8: "the health log fields are kept"), and adds fixed rings and a dump.

### 4.2 The rings (proposed)

All rings are allocated once, before the sound card opens, and never grow. The audio thread writes its rings with plain stores and one index; it never allocates, locks or touches a file (PR 2.5, "Audio thread never waits"). Other threads write their own rings.

| Ring | Written by | Entry | Slots | Memory |
|---|---|---|---|---|
| Blocks | Audio thread, once per callback | `BlockTiming` (below) | 65,536 | about 2 MB |
| Commands applied | Audio thread, once per command applied | `RtCmd` as applied, with its block index (PR 2.4; review F3) | 65,536 | about 3 MB |
| Dispatcher log | Dispatcher, off the audio thread | `Stamped`, including refused commands with their `Ack` | 65,536, or a 16 MB cap if smaller | up to 16 MB |
| Diagnostic events | Any thread; the audio thread only with fixed kinds and numbers | `DiagEvent` (below) | 4,096 | about 128 KB |
| Memory | Host, once a second | `MemSample` | 128 | under 8 KB |
| Screen frames | Each screen thread (Harvesta, and the Console in its own process) | frame start, code time, gap | 4,096 | under 64 KB |

**Why 65,536 slots holds "the last minute".** At 48 kHz and 512 frames there are 93.75 blocks a second, so a minute is 5,625 blocks; the ring holds about 11.6 minutes. It still holds 60 seconds down to a 44-frame buffer at 48 kHz (1,092 blocks a second). For commands, it holds 60 seconds at up to 1,092 applied commands a second. E2 drove 1,000 a second (EXP). If more arrive, the dump says how far back the commands reach rather than pretending to a full minute.

```rust
/// Proposed, stage 2 form. One per audio callback. 32 bytes; no heap.
#[derive(Clone, Copy)]
struct BlockTiming {
    block: u64,            // block index since the run began; gaps in it show lost entries
    frame: u32,            // low 32 bits of EngineTime.frame (the full value is in the header and every 2^20 blocks)
    busy_ns: u32,          // callback time
    interval_ns: u32,      // start to start
    cmds: u16,             // commands applied in this block
    queue_left: u16,       // commands left in the ring after the drain
    prepared: u8,          // prepared payloads applied (track, cue list, effect instance, buffers)
    cpu_start: u8, cpu_end: u8,
    flags: u8,             // late, gap, panic caught, worker wait over 5 ms, epoch changed, Link on
    worker_wait_us: u16,   // the audio thread's longest wait for a worker job in this block
    _pad: [u8; 2],
}

/// Proposed. Fixed kind and plain numbers: safe on the audio thread (fixes S1R M10).
/// Text is made from it later, off the audio thread.
#[derive(Clone, Copy)]
struct DiagEvent { at_block: u64, qpc: u64, kind: DiagKind, a: u32, b: u32, c: u32 }

enum DiagKind {
    // device events, from combine-io's supervisor
    StreamOpened, StreamClosed, StreamError, Xrun, StallFound, Reopened, ReopenFailed,
    DeviceLost, DeviceBack, EpochRaised, ResetAsked, OutputDelayChanged,
    // engine
    PanicCaught, QueueFull, TrashFull, SamplesDropped, GigModeOn, GigModeOff,
    LinkOn, LinkOff, LinkPeers,
    // screens and diagnostics
    SlowFrame, FrameGap, ManualMark, DumpWritten,
}

struct MemSample { at_block: u64, rss_mb: u32, private_mb: u32, tracks_mb: u32, stems_child_mb: u32, free_system_mb: u32 }
```

Notes:
- PR 3.4's `BlockTiming` carries `node_ns: [u32; MAX_NODES]` "from stage 5". That would make each entry several hundred bytes. Proposed instead: stage 5 adds a separate per-node ring, and `BlockTiming` stays at 32 bytes.
- The HV-032 fields kept in `health::Stats` today (cycles, priority, QPC of the worst gap) stay in the health log. The block ring keeps processors and flags; the QPC of each block can be rebuilt from the block index and the device-time mapping (PR 1.1).
- The commands ring joins the dispatcher log by `Seq` when a dump is written, off the audio thread (PR 2.4). A command the dispatcher refused never reaches the audio ring, but it is in the dispatcher log, so the dump shows it.
- The existing free-text `health::event()` stays for threads that are not the audio thread. Its events are copied into the diagnostic ring as a kind plus numbers where a kind exists. Text with file paths never enters the ring.

### 4.3 What is kept, by the user's list

| Asked for | Where it is kept |
|---|---|
| Commands | The commands-applied ring (what the audio thread did, at which block) and the dispatcher log (what was sent, by whom, when, and refusals) |
| Timings | The block ring: callback time, start-to-start interval, queue left, processors, flags, worker waits |
| Callback durations | `BlockTiming.busy_ns` for every block; the busy ratio is derived from it |
| Memory | `MemSample` once a second: working set, private bytes, track sample bytes (`tracks_bytes` today), the stems child process, free system memory |
| Device events | `DiagEvent` device kinds from `combine-io`'s audio supervisor: open, close, error, xrun, stall, reopen, device lost and back, epoch raised, output delay changed |

Plus, because they explain glitches: screen frames (Harvesta's track-load frames of 120 to 225 ms were the first rc.40 clue), Gig mode changes, Link on and off, and every manual mark.

### 4.4 Ring safety (proposed)

- One writer per ring. The audio thread's rings have exactly one writer, so a plain store plus a release-ordered index is enough.
- The dump thread copies a window without stopping the writer. It reads the write index, copies the window, reads the index again, and drops any entry the writer may have overwritten meanwhile. At 512 frames the window (65 s) is far from the ring's end (11.6 minutes), so in practice nothing is dropped. The `block` index makes any loss visible.
- The rings live in the engine crate's `diag` module. Only `combine-io`'s dump thread reads them.

### 4.5 Trigger rules (proposed)

PR 3.4's `DumpTrigger` is `Overload | ManualMark | Crash | SlowUiLoop`. Stage 2 keeps those four and adds a `cause` to `Overload`.

| Trigger | Cause | Fires when |
|---|---|---|
| Overload | Late | A callback runs longer than its period |
| Overload | Gap | A callback starts more than 1.5 periods after the one before |
| Overload | Device | A stream error, xrun, stall, reopen or device loss |
| Overload | DataLoss | Samples dropped, an object leaked, a command refused with `Busy` |
| Crash | Panic | The audio callback caught a panic (PR 2.7 rule 3: `combine-io` sees the flag and writes the dump; the audio thread never does) |
| Crash | AppPanic | A panic on one of the app's named threads (crash.rs panic hook): best effort, after the crash report is written |
| SlowUiLoop | Screen | A Harvesta screen frame gap or frame code over 250 ms. Not the 80 ms `slow_frame` line: track loads cause those (rc.40) and would fill the disk |
| ManualMark | Mark | The user presses the mark key or menu item in Harvesta, or a test script asks for a mark |
| (stage 5) Overload | ParamStorm, TooSlow | Reserved for P3's per-block states |

**How often** (proposed; PR 3.7 proposed "at most one dump a minute"):
1. **Post-roll.** A trigger opens a dump. It is written 5 seconds later, so the dump holds 60 s before the trigger and 5 s after.
2. **Join.** Any trigger during those 5 s joins the same dump as an extra trigger line.
3. **Hold.** After a dump, automatic triggers wait out a 60-second hold. Triggers in the hold are counted. At the end of the hold, if any came, one dump covers the last 60 s, so every trigger falls inside at least one dump.
4. **Always written.** `Crash` and `ManualMark` ignore the hold.
5. **Cap.** At most 30 automatic dumps in one run. After that, triggers are only counted, and the run's last dump at close says so.

### 4.6 Writing a dump (proposed)

- Written by one `combine-io` thread at idle priority, never by the audio thread (PR 2.7).
- It copies the window from the rings, joins commands to the dispatcher log by `Seq`, turns event kinds into text, and writes in chunks with short pauses, so the disk work stays away from the audio cores.
- It writes to a temporary name and renames when complete (the same safe-write pattern as `safe_write.rs`). A half-written file never looks like a dump.
- A `DumpWritten` event goes into the diagnostic ring and to watchers. The crash report (crash.rs) gets a line naming the newest dump.
- Typical size: 5,625 block lines at about 80 bytes is about 450 KB; a gig's command rate (tens a second) adds a few hundred KB. A command storm at 1,000 a second could reach about 12 MB. These are estimates; slice 3 measures them.

### 4.7 The file format, through P8 (proposed)

A new P8 kind, `combine.flight`. The format is JSON lines, one record per line, the first line the header (PR 3.6). The header carries the P8 common fields (PR 7A.3) as its first keys.

```json
{"kind":"combine.flight","format_version":"1.0","min_reader":"1.0","written_by":"Harvesta 2.0.0 (commit 1a2b3c4)","id":"20261116-221503-0003",
 "api":"1.0","trigger":"Overload","cause":"Gap","trigger_block":3374112,"window_s":60,"post_s":5,
 "rate":48000,"buffer":512,"domain":0,"epoch":2,"frame_at_first_block":1724006400,
 "machine":{"cpu":"i7-8550U","cores":8,"power":"DJ power mode","os":"Windows 11 10.0.26300"},
 "device":{"name":"Xone:DB2","host":"ASIO","channels":8},
 "gig_mode":true,"link":false,"commands_from_block":3368487,"lost_entries":0,"privacy":"local"}
{"r":"block","b":3368487,"f":1723..,"busy_ns":1240000,"int_ns":10667000,"cmds":0,"q":0,"prep":0,"cpu":[3,3],"flags":0,"ww_us":0}
{"r":"cmd","seq":88123,"b":3368490,"name":"deck.transport.play","params":{"deck":"A"},"when":"Now","class":"Hand","client":1,"control":17,"sent_ms":1763327703121,"outcome":"Applied"}
{"r":"event","b":3370001,"kind":"Reopened","a":48000,"b2":512,"c":2,"text":"stream reopened"}
{"r":"mem","b":3370020,"rss_mb":1180,"private_mb":1302,"tracks_mb":612,"stems_child_mb":0,"free_mb":5210}
{"r":"frame","screen":"harvesta","b":3371200,"code_ms":14.2,"gap_ms":16.6}
{"r":"trigger","b":3374112,"trigger":"Overload","cause":"Gap","detail":{"interval_ns":17800000}}
{"r":"names","tracks":{"u:01HF...":"Title only"}}
```

Rules (proposed, from P8):
- File name `flight <date>-<time> <trigger>.jsonl`, in `logs\flight` in the data folder.
- Minor versions add record types or fields only. A reader ignores record types and fields it does not know, and reads the rest (PR 7A.4).
- A JSON Schema per format version, kept with this format. A small checker (`tools/flight-check`, PowerShell or Rust) validates a dump and is used by the gate.
- One writer: `combine-io`'s dump thread. Readers: the Console (the list only, in stage 2), Packaging's tools, the crash report, later Combine Assist.
- Retention: keep the newest 50 dumps or 500 MB, whichever is smaller. Older ones are deleted at start-up, never during Gig mode. Dumps are Harvesta data, which may be deleted; no music file is ever touched.
- Forward only, as for every P8 file (**decided 16 Nov (user), U2**): Harvesta 1.x never reads them. 1.x has no flight recorder.

### 4.8 Privacy (proposed, inside the decided limits)

- **Nothing leaves the laptop.** Dumps are local files. Stage 2 has no network code. On the gig laptop the user copies a dump by hand, as with crash reports today (crash.rs). On the research laptops, Packaging's existing LAN pull (tools/crash-pull.ps1) may be extended to `logs\flight`; that is a tools change, by the user's OK, not a product feature.
- **No file paths.** Tracks are named by their opaque source id (from stage 1; a record `Uid` from stage 4). The data folder never appears; where a path is unavoidable it is written as `%DATA%\...`.
- **Titles are separate.** Track titles go only into the `names` record at the end, so a privacy setting can strip one record.
- **No audio.** The recorder never puts sound into a dump.
- **Device and machine names** are kept as hardware facts (the DB2, the processor). The Windows user name and computer name are not written.
- **The free-text health log is unchanged** and stays outside the dump. Some of its lines hold paths (for example `track_load_failed`). That is today's behaviour and not this stage's to change.

### 4.9 How Combine Assist may read it (later; the rules are fixed now)

Combine Assist arrives after stage 4 (V2-093). Stage 2 makes the dumps readable to it on these terms:
- **Read-only.** Assist reads dumps through the door with the `observe` scope: an `ask` path that lists dumps (`diag.flight.list`) and one that returns a dump (`diag.flight.read`), shown to MCP as resources (PR 6.3, "flight recorder dump"). No tool writes, deletes or edits a dump.
- **Not in Gig mode.** The engine refuses Assist under Gig mode (decided 16 Nov, U5 (a); V2-093).
- **Nothing leaves without a yes.** Before any part of a dump goes to an AI application off the laptop, the user says yes, per assistant and per query (**decided 16 Nov (user), U5 (b)**). The privacy setting strips paths and personal fields: the `names` record, device serials, and any free text.
- **Data, not instructions.** Dump text comes back in marked data fields; nothing in a dump is treated as a command (PR 6.6).
- **No control.** Assist has no `control` scope in v2 (**decided 16 Nov (user), U5 (c)**). Reading a dump is not an analysis job and starts nothing.

---

## 5. Seams with stage 1, and the process model

### 5.1 What stage 2 needs from stage 1

| Stage 1 output | Task | How stage 2 uses it |
|---|---|---|
| Four crates; `diag` split from health.rs (counters to the engine, log thread to IO) | 1a, S1 4.2 | The rings live in `combine-engine`'s `diag`; the dump thread in `combine-io` |
| `combine-api` types: `EngineTime`, `Seq`, `Source`, `ErrorCode`, `Scope`, versions | T5 | `Health`, `BlockTiming`, the dump header and the door messages use them |
| The dispatcher, its command log and the policy hook | T5 | The command log becomes the dispatcher ring. The allow-all policy is replaced by scopes and Gig mode (S1 7.7) |
| The internal `RtCmd` form | 1b (PR 2.4, review F3) | Kept in the commands-applied ring |
| The timeline: epochs, frames | T7 | Block records and dumps carry engine time |
| The manifest | T8 | The door's `Manifest` method; the Console builds strips from state paths |
| `ask` and `watch` with rate caps; the stage 1 event set including `engine.overload` | T9 | The door exposes them; the fan-out serves several readers |
| The offline host | T10 | Tests of the recorder: render a scripted session with injected late blocks; replay of command logs |
| The real-time-safe event call (S1R M10) | 1b, if done there | If 1b did not do it, slice 1 here does |

If stage 1 ends without one of these, the matching slice here grows. Slice 0 checks.

### 5.2 Where the new code goes (proposed)

| Crate | Writer (DA one-writer rule) | New in stage 2 |
|---|---|---|
| `combine-api` | Developer B | `Health` (filled), `BlockTiming`, `DiagKind`, `DumpTrigger` with `cause`, dump header type, the door's `Method` and `Welcome`, the `ObserveClient` trait |
| `combine-engine` | Developer A | Rings in `diag`; `Health` computed each block; the burst or too-slow label; the snapshot fan-out in the host; the real scope and Gig mode policy in the dispatcher; the audit-log feed |
| `combine-io` | Developer B | The dump thread and trigger rules; device events from the supervisor into the ring; the memory sampler; the named pipe door server and pairing tokens; the Link clock (T11) |
| `harvesta` (app) | Developer A | The overload indicator; the Gig mode switch; the mark key; the pairing dialog (admin, screen only); "open the Console" |
| New: `combine-console` | Developer B | The Console program. **Depends on `combine-api` only**, plus the screen toolkit. Never links the engine (S1 4.1: "a Console process ... will depend on this and nothing bigger") |

The `cargo tree` rule test (S1 G8) gains one line: `combine-console` has no `combine-engine` or `combine-io` in its tree.

Where `combine-console` lives: the Combine Pro repository, as its own product line (Console versions from 1.0), once stage 1a's move of the shared crates has happened. Until then, in Harvesta's workspace. Open, section 8 item 18.

### 5.3 Process model: same process or a second one

**The options.**

| | A. Same process | B. Second process, named pipe door | C. Second process, shared-memory snapshot |
|---|---|---|---|
| How | A second egui viewport inside Harvesta, reading the fan-out directly | The Console as its own program, a client of the door with `observe` | The Console maps the snapshot directly |
| Fits "every screen is a client" (L1) and "the Console is an ordinary client of the local door" (PR 3.3; V2-090) | Partly: it skips the door | Yes | No: it skips the door, scopes and pairing (L7, L8) |
| A Console fault or hang | Can stall Harvesta's screen thread or end the process | Cannot touch the engine or Harvesta | Cannot touch the engine; a shared mapping can be corrupted |
| Cost on the Yoga | One process; one more window on the same screen thread or a second one | Serialising state at 30 Hz on a door thread, plus a second process drawing | Lowest transport cost |
| Proves stage 2's backbone promises | Fan-out only | Fan-out, door, scopes, pairing, a second process | Fan-out only |

**What E2 tells us** (EXP, Yoga run 16 Nov). E2 measured the command path into the engine, not a reader. Still:
- Crossing a process boundary is cheap: the shared-memory queue to a second process (variant C) added +0.02 to +0.03 ms at the median, the same as the in-process queue (B), with callback p99 within 0.2 ms of direct (A) in the short runs. Nothing dropped or reordered.
- One result is not explained: in C's 10-minute run at 1,000 commands a second, callback p99 was **4.6 ms against A's 1.2 ms** (max 7.8 ms, still under the 10.7 ms block). The cause was not found: host noise, or the second process.

For option B the Console never touches the audio thread or its ring. The door thread reads the host's fan-out. So the measured boundary cost does not apply directly. What does apply is the open question behind the 4.6 ms: does a second busy process on the Yoga's 4 cores disturb the audio callback? That is exactly what a Console drawing at 30 Hz is.

**Proposed: B, a second process over the named pipe door.**
- It is what the protocols already say (PR 3.3, P5; L1, L7, L8), and it proves the door, scopes and pairing that V2-091 needs before any network door.
- A Console crash cannot stop the sound. Harvesta's screen thread does not carry its drawing.
- JSON is enough: a stage 2 snapshot of four decks, the main channel and health is a few kilobytes, so 30 Hz is tens to a few hundred kilobytes a second. MessagePack only if measurement asks (V2-090).
- Conditions:
  1. Before slice 7's no-harm measurement, repeat E2's variant C 10-minute run on the Yoga, ideally with the real ASIO device (the open item already in EXP and PR O3). If the 4.6 ms p99 comes back, find out why before the Console is judged.
  2. The gate's no-harm item (G2-7) measures the audio callback with and without the Console running.
- **Fallback: A.** If B's second process costs the audio callback more than the E2 limit (p99 more than 0.2 ms above baseline) and lowering the Console's frame rate and priority does not cure it, the Console becomes a second viewport in Harvesta's process, reading the same fan-out. The Console code is written against the `ObserveClient` trait so either transport plugs in.

The Console process runs at below-normal priority and is kept off the audio processors where Windows allows (proposed; the same processor choice HV-094's workers use, in reverse).

### 5.4 The door, in stage 2 (proposed)

- One named pipe, `\\.\pipe\combine-engine`, with an access list for the current user only. JSON-RPC 2.0, one message per line (PR 6.3).
- Methods in stage 2: `Hello`, `Manifest`, `Ask`, `Watch`, `Unwatch`. `Do` exists, but every client from the door holds `observe` only in stage 2, so it is always refused (`NotPermitted`). `JobCancel` waits for a client with `control`.
- Pairing: the first `Hello` without a token shows a pairing dialog in Harvesta (`admin` only from the screen, PR 6.3), with the client's name and the scopes asked for (DS "Pairing screen"). The token is stored with user-only file permissions and never returned by any query. Refused in Gig mode.
- Must-arrive events for a watcher (PR O8, proposed list): `engine.overload`, `diag.dump_written`, `deck.loaded`, device events, Gig mode changes, Link on and off. Everything else is latest-value and may skip.
- Each reader has a bounded queue of must-arrive events. If a stalled reader overflows it, the door sends one "events lost, N" notice and the newest state; the engine never waits.
- The audit log (V2-091): every command that changes state, with who, when (engine and wall time), what, result and undo group. Proposed for stage 2: full detail for commands from doors and scripts; for the screen and hand input, a count per command name per second, because a fader alone sends dozens a second and the flight recorder already keeps the detail for the last minute. Open, section 8 item 6.

---

## 6. Slices

Each slice is one branch off the stage 2 line, merged only when its own done-test and the common checks pass. Common checks at every slice (as S1A "C"): the whole workspace builds and its tests pass; the test census loses nothing; the picture tests pass; golden renders are unchanged; a 75-second `--soak` smoke run with 4 stem decks shows no new late callbacks. Sizes are mine; Dev has not sized them.

### Slice 0. Ready check (S, Packaging)

- **Goal:** start from a known state.
- **Done when:** the stage 1 gate has passed; E2 variant C's 10-minute run is repeated on the Yoga (with ASIO if the program has the device path by then) and the 4.6 ms p99 is explained or gone; a baseline 60-minute `--soak` health log of the stage 1 final build is kept; the second-monitor question (section 8 item 4) is answered.
- **Risks:** E2 C repeats its 4.6 ms. Then the process model waits on the cause.

### Slice 1. Health in the snapshot (S to M, Developer A)

- **Goal:** the overload meter's numbers exist in the engine's snapshot and as events.
- **Work:** `Health` filled each block from the `diag` counters; the overload flag with its 500 ms clear counted in frames; the busy ratio (smoothed and worst-per-second); caught panics from `EngineSlot`; the real-time-safe `DiagEvent` call (if 1b did not do it); `engine.overload` through `watch`.
- **Done when:** unit tests with synthetic callbacks (as health.rs's tests do today) give the right flag, clear time, counts and ratio; the allocation-watching test passes over the publish step; the health log's lines are unchanged byte for byte in field names; the load probe (S1 G6 method, mini PC) shows callback p99 no more than 0.05 ms above slice 0's.
- **Risks:** adding work to every publish. Measured at once.

### Slice 2. The rings (M, Developer A; device events by B as a small request)

- **Goal:** the last minute is held in memory, all the time.
- **Work:** the block, commands-applied, dispatcher, event, memory and screen-frame rings (4.2); the burst or too-slow label (3.3); device events from the supervisor; the memory sampler; frameprof writing into the screen-frame ring.
- **Done when:** an offline-host test renders a 10-minute scripted session and the block ring holds exactly the blocks rendered, in order, with no gaps in `block`; every applied `Seq` in the window is in the commands ring; wrap-around is correct after 65,536 entries; zero allocations on the audio thread (the allocation test); a test with an injected 15 ms stall (the existing `TEST_STALL_MS` hook) labels it correctly; callback cost on the mini PC no more than 0.05 ms above slice 1 at p99.
- **Risks:** cache pressure from 5 MB of rings written by the audio thread. If the cost shows, shrink `BlockTiming` or write the commands ring from the dispatcher side instead.

### Slice 3. Dumps (M, Developer B)

- **Goal:** a glitch leaves a file.
- **Work:** the trigger rules (4.5); the dump thread (4.6); the `combine.flight` format, schema and `tools/flight-check` (4.7); retention; the crash report line; `diag.flight.list` and `diag.flight.read`.
- **Done when:** each trigger kind, injected in a test (late, gap, device, data loss, panic, slow screen, mark), gives the expected dumps under the post-roll, join, hold and cap rules; every dump passes the checker; a dump written during a 4-deck stem soak on the mini PC adds no late callback in the 10 seconds around it; a killed process mid-write leaves no file that looks complete.
- **Risks:** disk work during a set. Dumps far larger than estimated under a command storm (then: cap the commands section and say so in the header).

### Slice 4. Harvesta's side: indicator, Gig mode, mark (S to M, Developer A)

- **Goal:** the DJ sees the meter on the main screen, and Gig mode exists.
- **Work:** a small overload indicator in Harvesta's screen, from the DS meter component, in a place the user agrees; the Gig mode switch and the dispatcher's real policy (refuse non-`gig_safe`, `library`, `admin` from every client); the mark key and menu item.
- **Done when:** picture tests of the indicator in its three states; all other picture tests unchanged; a policy test sends every registry command from every source class in and out of Gig mode and checks each result; the switch is built so stage 9's Package Manager lock binds to it (one switch, U4).
- **Risks:** screen design is still paused; the indicator's place needs the user's OK. Gig mode's policy refusing a command the gig needs (a `gig_safe` flag set wrong in the registry). The policy test catches the second.

### Slice 5. Several readers (S to M, Developer A)

- **Goal:** many readers, one engine, no effect on the audio thread (PR O7).
- **Work:** a second stage on the host that publishes each new snapshot to any number of readers (proposed: one shared, reference-counted copy per screen frame, swapped atomically); per-reader `watch` rate caps; per-reader bounded must-arrive queues.
- **Done when:** a test with three in-process readers at 60, 30 and 1 Hz and one reader stalled for 10 seconds: Harvesta's frame rate and the callback numbers are unchanged; the stalled reader resumes with the newest snapshot and either every must-arrive event or one "events lost" notice; no reader ever sees a snapshot mixed from two blocks.
- **Risks:** the replica's lock (S1 D4). The fan-out must not take it.

### Slice 6. The door (M to L, Developer B)

- **Goal:** a program outside Harvesta can watch the engine, safely.
- **Work:** the named pipe server (5.4); `Hello`, `Manifest`, `Ask`, `Watch`, `Unwatch`; pairing and tokens; the dialog request to Harvesta; the audit log; JSON-RPC error mapping (PR 1.3).
- **Done when:** a test client passes a conformance list: version mismatch refused with a clear reply; `-32601` for an unknown method; `Do` from `observe` refused `NotPermitted`; the token never returned; rate caps hold; two clients at once; pairing refused in Gig mode; the pipe refuses another Windows user. A 10-minute framing fuzz gives no crash and no late callback. Door threads are checked never to be the audio thread.
- **Risks:** this is where V2-090's M to L lives. Security mistakes in the pipe's access list.

### Slice 7. The Console (M to L, Developer B)

- **Goal:** the engine visible on a second monitor.
- **Work:** the `combine-console` program (2.1 to 2.4) on the screen toolkit (proposed egui, section 8 item 3); strips from manifest paths; the health panel and dump list; monitor behaviour; reconnects; its settings file.
- **Start:** the user looks at the proposed layout (2.1) before it is built; screens are still paused until build time.
- **Done when:** picture tests of the Console fed by a recorded watch stream (a replay client, so the pictures are repeatable); the one-monitor, two-monitor and unplug cases checked by hand on the Yoga; the "no `do` in the Console" test; killing the Console mid-run on the Yoga gives no late callback and no Harvesta frame drop.
- **Risks:** a second drawing process on the Yoga's 4 cores (section 5.3). egui on two monitors with different scales. Pressure to add "just one button": refused; that is stage 7.

### Slice 8. The agreement probe (S to M, Developer B, with Packaging)

- **Goal:** the gate can be measured, not eyeballed.
- **Work:** a `probe` feature (S1 T2 already adds one) that makes each screen log, per drawn frame, the snapshot frame it drew from and the agreement fields (7.2); the host logs the truth for the same fields for every snapshot; an offline checker compares them.
- **Done when:** a 10-minute dry run on the mini PC produces a checker report; a planted fault (the Console shown one deck shifted) is caught.
- **Risks:** the probe changes timing. It runs in the gate build and in the no-harm baseline alike, so both carry it.

### Slice 9. Link clock, T11 (M, Developer A or B, beside slices 1 to 8)

- **Goal:** the Link-compatible clock (**decided 16 Nov (user), U3**: stage 2).
- **Work:** as S1 T11: `rusty_link` and a shim, follow Link's clock, report beat and phase, handle an output-latency change. Off by default.
- **Done when:** Ableton's alignment test passes: clicks within 3 ms between peers, still within 3 ms after an output-latency change (IR-089); with the switch off, golden renders are identical and no Link socket is open (L17).
- **Risks:** the C++ build step with the static-link flags (S1 R10). A network socket on a laptop that must stay offline at gigs: off by default, and Link off is checked by the gate.

### Slice 10. Gate run (S, Packaging with A and B)

- **Goal:** run section 7 on the Yoga and write the result file with raw numbers.

### Summary

| Slice | Size | Writer | After | Beside |
|---|---|---|---|---|
| 0 Ready check | S | Packaging | stage 1 gate | |
| 1 Health in the snapshot | S to M | A | 0 | 6 (start), 9 |
| 2 Rings | M | A | 1 | 6, 9 |
| 3 Dumps | M | B | 2 | 4, 5 |
| 4 Harvesta indicator, Gig mode, mark | S to M | A | 1 | 3, 6 |
| 5 Several readers | S to M | A | 1 | 3, 6 |
| 6 Door | M to L | B | stage 1 T9 (in-process watch) | 1 to 5 |
| 7 Console | M to L | B | 5, 6 | 9 |
| 8 Agreement probe | S to M | B | 7 | |
| 9 Link (T11) | M | A or B | 0 | 1 to 8 |
| 10 Gate | S | Packaging | all | |

Critical path, one writer per crate: 0, 1, 2, 3, then 7 (which also waits on 5 and 6), 8, 10. With S = 3 days, M = 1.5 weeks and L = 3 weeks, that is about **7 to 9 weeks**, and about **13 to 16 weeks of effort** across two developers. The roadmap's "M" is too small. A split into 2a (slices 1 to 4: meter and recorder inside Harvesta) and 2b (slices 5 to 8: readers, door, Console) would give the recorder's value early (section 8 item 14).

---

## 7. The gate: "both screens agree for an hour", made measurable

### 7.1 The setup

- The Yoga, DJ power mode on, ASIO on the Xone:DB2, both X1 MK1 attached, 48 kHz and 512 frames, release build with the `probe` feature, same flags as the baseline (S1 section 10 conditions; DA section 4).
- Harvesta on the Yoga's screen; the Console on a second monitor if one is available without buying anything (section 8 item 4), otherwise both on the Yoga's screen, the Console beside Harvesta.
- Link off for the hour (Link has its own item, G2-9).
- 60 minutes, unattended: the four-deck soak script, plus a scripted list of actions at fixed times: 12 track loads, cue, loops, sync, FX on and off, Gig mode on at minute 10 and off at minute 50, and these planned glitches:
  - an injected 15 ms stall in one callback at minute 15 (the existing `TEST_STALL_MS` hook);
  - a caught panic in one callback at minute 25 (a probe-build hook);
  - a manual mark at minute 35;
  - the Console killed at minute 45 and restarted 10 seconds later.
- A baseline run the same day: the same hour with the Console not running (for G2-7).

### 7.2 What is compared

**The agreement fields.** Per deck: what is loaded, playing, position (frames), BPM, key lock, sync, loop on, fader, filter, effect units on, cue, crossfader side, output route. Main: master volume, limiter gain reduction, recorder on. Clock: tempo, beat and bar. Health: overload flag, overload count, late, gaps, dumps written. Gig mode.

**The truth.** The host logs the agreement fields of every snapshot it publishes, with its frame (93.75 a second, about 337,500 in the hour).

**What each screen drew.** Each screen logs, per drawn frame, the frame of the snapshot it drew from and the values it showed.

### 7.3 Pass criteria (proposed)

| ID | Check | Pass |
|---|---|---|
| G2-1 | **Each screen matches the engine.** Every value each screen drew equals the truth at the frame it says it drew from. Harvesta's own in-flight changes (its replica, PR 2.2) are exempt only while its own command is still in flight, and must match within one screen frame plus one block after | 0 mismatches |
| G2-2 | **Both tell the same story.** For each on/off or choice field, the sequence of values the Console showed is the engine's sequence. It may skip only a value that lasted under 2 Console frames (66 ms). It never shows a value the engine never had | 0 differences |
| G2-3 | **Fresh enough.** Age of what is drawn: newest published frame minus the frame drawn, at draw time | Harvesta: p99 within one screen frame plus one block (PR 3.5 target). Console: p99 ≤ 100 ms, max ≤ 250 ms, outside the 10 s after its planned restart |
| G2-4 | **Same counts at the end.** Overload count, late, gaps, dumps written | Equal on Harvesta's indicator, the Console, the health log and the dump folder |
| G2-5 | **Both saw each glitch.** For each of the 2 injected overloads | Both screens show the flag: Harvesta within 100 ms, the Console within 250 ms |
| G2-6 | **Watch only.** | The audit log shows 0 commands from the Console's client id; a probe `do` from an `observe` client is refused `NotPermitted` |
| G2-7 | **No harm.** With the Console against the baseline hour without it | 0 late callbacks and 0 gaps over 1.5 periods except the 2 injected; callback p99 no more than 0.2 ms above baseline (the E2 limit); Harvesta never under 30 frames a second, its frame-code average no more than 1 ms above baseline; memory growth of each process within 5 % after the first 10 minutes |
| G2-8 | **The flight recorder works.** For each of the 3 planned triggers (stall, panic, mark) | One dump each, within 10 s, valid by `tools/flight-check`; at least 60 s of block records before the trigger with no missing block index; every `Seq` in the window present; its late and gap counts equal the health log's seconds; no late callback while it was written |
| G2-9 | **The clock** (separate run; decided 16 Nov, U3) | Ableton's alignment test: within 3 ms, including after an output-latency change. With Link off: golden renders identical, no Link socket open |
| G2-10 | **Gig mode** (in the hour, plus a short door test) | In Gig mode every non-`gig_safe`, `library` and `admin` command is refused from every client; the Console still watches; pairing is refused; the meter and dumps still work |
| G2-11 | **The kill test** (minute 45) | No late callback in the 10 s after the kill; Harvesta's frame rate unchanged; the Console reconnects within 2 s of restarting and passes G2-1 to G2-3 again from then |
| G2-12 | **Nothing broke.** | Stage 1's checks still pass: tests, census, picture tests, golden renders, `cargo tree` rules including the new `combine-console` line |
| G2-13 | **Written down.** | A result file with the raw numbers, the checker report, the dumps, the baseline beside the run, and the manifest with its hash marked API 1.0 (PR O5) |

Any failure means a fix and a new full hour, not a re-run of the failed part. One clean hour passes the gate. The 3-hour gig test stays the release bar for replacing 1.x on a laptop (DA section 5); it is not this gate.

---

## 8. Open items, with recommendations

| # | Question | Who | Recommendation |
|---|---|---|---|
| 1 | Same process or a second one for the Console | Main chat, with Dev | **Second process over the named pipe door** (5.3), after E2 C's repeat; fallback to a second viewport in Harvesta's process |
| 2 | Its own program, or Harvesta's exe started with `--console` | Dev | **Its own small program**, depending on `combine-api` only (S1 4.1), installed by Harvesta's installer |
| 3 | The screen toolkit for the Console (ARCH open item 7) | Main chat, with Dev | **egui through eframe**, as Harvesta: the same font setup means the nominal sizes match (DS); no second toolkit to learn |
| 4 | Is a second monitor available for the Yoga without buying anything? | User | Ask. If not, the gate runs with both windows on the Yoga's screen; the monitor cases are checked later on any monitor the user already has |
| 5 | The localhost WebSocket door: stage 2 or later | Main chat | **Later**, when a client needs it. The Console and Combine Assist both use the pipe (PR 6.2) |
| 6 | Audit log detail for hand and screen input | Main chat | Full detail for door and script commands; per-second counts per command for the screen and hand input; the flight recorder keeps the last minute in full |
| 7 | Keep the rings across a hard crash (a memory-mapped file the next start reads) | Dev | **Start with memory only.** Try a mapped file as a measured spike on the Yoga; adopt only if callback cost is unchanged |
| 8 | The overload flag's 500 ms clear time (PR O8) | Team | **Keep 500 ms** (IR-048, Mixxx), and show "last overload N s ago" beside it |
| 9 | Dump retention | Team | Newest 50 or 500 MB, deleted at start-up only, never in Gig mode |
| 10 | Dump rate | Team | 5 s post-roll, joins within it, 60 s hold, crash and mark always written, 30 per run |
| 11 | Which events must arrive (PR O8) | Team | `engine.overload`, `diag.dump_written`, `deck.loaded`, device events, Gig mode and Link changes |
| 12 | A "mark" button on the Console | Main chat | **No in stage 2.** Keep the Console strictly watch-only; mark from Harvesta |
| 13 | Where the Console's settings live | Main chat | A new P8 kind `combine.console`, written by the Console only (one writer per kind, PR 7A.2) |
| 14 | Stage 2 is L, not M | User, after Dev re-sizes | Accept after Dev's sizing. Consider **2a** (slices 1 to 4, gate: a 3-hour soak with injected glitches, every dump correct) then **2b** (slices 5 to 8, gate: section 7) |
| 15 | Pairing the Console: ordinary pairing or trusted as built-in | Main chat | **Ordinary pairing**, once, outside Gig mode. It proves pairing works |
| 16 | Track titles in dumps | Main chat | In the separate `names` record only, stripped by the privacy setting; never paths |
| 17 | Replay a dump's commands through the offline host | Dev | Later, as a tool. Timing cannot be replayed, but the command order can |
| 18 | Where `combine-console` lives | Main chat | The Combine Pro repository, once 1a's move is done; Harvesta's workspace until then |
| 19 | `BlockTiming.node_ns` in PR 3.4 | Team | A separate per-node ring from stage 5; keep `BlockTiming` at 32 bytes. Update PR 3.4 when accepted |
| 20 | PR P8's kind table | Main chat | Add `combine.flight` and `combine.console` when this spec is accepted |
| 21 | Per-worker load for the "Cores" field | Dev | Add each HV-094 worker's busy time per block, if the pool can report it without a lock; otherwise show the audio thread and the wait figure only |

---

## What this spec did not check

- Dev has not read or sized any of it.
- Nothing was built or run. Ring costs, dump sizes and the second process's effect on the Yoga are estimates until slices 2, 3 and 7 measure them.
- Code facts are from today's `app/src` on branch v0.5 (health.rs, frameprof.rs, crash.rs, soak.rs, rt.rs, workpool.rs, witness.rs). Stage 1 will move and change these files before stage 2 starts; slice 0 re-checks.
- I did not check whether Harvesta 1's screen has room for the overload indicator. It has none today.
- The Console layout is proposed against a planning sketch; screens are still paused until build time.
- The E2 numbers have no real audio device. The ASIO case is still open (EXP).

## Update 16 Nov: E2 C repeats on the Yoga

Both 10-minute runs were clean: 0 dropped, exact landing, 0 overruns. But C's callback p99 reproduces at 4.2 ms, against 1.2 ms for direct and for the queue. DPC averages 2.2 % and interrupts stay under 0.5 %, so it isn't interrupt load. That's well inside the 10.67 ms block, so the gate doesn't fail, but the cause is open.

Consequence for this spec: the second-process Console stays the proposal, with a new slice-0 task. Before the Console's process model is fixed, find the cause of C's p99. Suspects are page faults on the shared mapping, cross-process cache traffic, and the timer or wake path. Try pre-faulting and locking the shared pages, and a busy-poll reader. If it can't be brought near direct, the Console reads through a same-process observer thread instead, and only a non-audio consumer crosses the process boundary.

**Update 16 Nov (later), E2 through the real DB2 ASIO driver:** a pass, with 0 dropped across 900,000 commands.
- **Buffer 256 (10 min):** 0 overruns, command delay median 2.7 ms and max 7.6 ms.
- **Buffer 128 (5 min):** 3.8 % of callbacks overran. The cause was the stand-in work itself taking about 4.3 ms in a few percent of callbacks, the same mode as C's 4.2 ms p99 and also seen with direct ASIO. So it is likely the CPU clock ramping on the Balanced power plan, not the queue.
- **Consequence for slice 0:** first re-run C, and the 128 buffer, under Harvesta's DJ power mode (aggressive). If the p99 drops to the direct figure, the second-process Console stands with no change.

**Closed 16 Nov: the C p99 was the CPU clock ramp.** Re-runs under Harvesta rc.60's aggressive DJ mode:
- C 10 minutes: callback p99 1.55 ms (was 4.2), 0 dropped, exact landing.
- ASIO through the DB2 at buffer 128 for 5 minutes: p99 1.13 ms, 0 overruns (was 3.8 %), command delay median 1.4 ms and max 3.8 ms.

So the second-process Console stands as proposed, with one condition: it runs under DJ power mode, and so does Gig mode. Note that the plan GUID still reads "Balanced" during DJ mode, so powercfg alone doesn't show the mode; Harvesta's own state must be the source of truth.
